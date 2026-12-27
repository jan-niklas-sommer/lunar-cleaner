//! Teamkonto: vergütet neue Fläche und Abschlüsse, bucht Käufe.

use crate::{
    balancing::{Balancing, EconomySettings},
    session::{ReplicateAppExt, RoundSetup, SimSet, TickThaw, types::*},
};
use bevy::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

/// So viele verbuchte Aufträge bleiben je Spieler einzeln gemerkt.
const MAX_ORDERS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyError {
    /// Auftrag wurde schon verbucht
    Duplicate,
    NotEnoughMoney,
    InvalidPrice,
}

/// Repliziert als "konto".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub money: f64,
    /// Zahl der vergüteten Abschlüsse
    pub completed: u32,
    /// Bisherige Einnahmen insgesamt
    pub earned: f64,
    /// Letzter ausgezahlter Abschluss: Feld, Bonus
    pub last_bonus: Option<(HexId, f64)>,
    orders: BookedOrders,
    /// Re-established only by the actual isolated sandbox owner after a
    /// confirmed world install. This never travels in old or new Ledger
    /// save/wire DTOs (including a normal guest Ledger replacement).
    #[serde(skip)]
    sandbox_unlimited: bool,
}

/// Verbuchte Aufträge je Spieler. Host-intern: überträgt sich als leerer Wert,
/// denn Eingabenummern gelten nur für die laufende Verbindung.
#[derive(Clone, Debug, Default)]
struct BookedOrders(BTreeMap<PlayerId, PlayerOrders>);

#[derive(Clone, Debug, Default)]
struct PlayerOrders {
    /// Bis einschließlich dieser Nummer gilt alles als verbucht.
    floor: u32,
    /// Verbuchte Nummern oberhalb von `floor`
    booked: BTreeSet<u32>,
}

impl BookedOrders {
    fn contains(&self, order: OrderId) -> bool {
        self.0
            .get(&order.player)
            .is_some_and(|o| order.seq <= o.floor || o.booked.contains(&order.seq))
    }

    fn insert(&mut self, order: OrderId) {
        let orders = self.0.entry(order.player).or_default();
        orders.booked.insert(order.seq);
        if orders.booked.len() > MAX_ORDERS
            && let Some(oldest) = orders.booked.pop_first()
        {
            orders.floor = oldest;
        }
    }
}

impl Serialize for BookedOrders {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BookedOrders {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <()>::deserialize(deserializer).map(|()| Self::default())
    }
}

/// Zu bezahlende Fläche einer Änderung.
fn paid_m2(delta: &ThawDelta, values: &EconomySettings) -> f64 {
    let auto = if values.restflaeche_bezahlen {
        delta.auto_m2
    } else {
        0.0
    };
    let area = delta.direct_m2 + auto;
    if area.is_finite() { area.max(0.0) } else { 0.0 }
}

impl Ledger {
    pub(crate) fn set_sandbox_policy(&mut self, policy: crate::game::sandbox::BudgetPolicy) {
        self.sandbox_unlimited = policy.unlimited();
    }
    pub fn sandbox_unlimited(&self) -> bool { self.sandbox_unlimited }
    pub fn next_bonus(&self, values: &Balancing) -> f64 {
        values.wirtschaft.bonus_grundwert + self.completed as f64 * values.wirtschaft.bonus_anstieg
    }
    /// Ein gemeinsamer Preisvergleich für autoritative Buchung und Shop.
    /// Die etablierte Host-Toleranz bleibt für gültige Werte exakt erhalten:
    /// Summen aus vielen Kleinbeträgen können minimal unter dem Preis liegen.
    /// Nichtfinite/negative Konten sind kein gültiges Zahlungsmittel.
    pub fn affordability(&self, price: f64) -> Result<(), BuyError> {
        if !price.is_finite() || price < 0.0 {
            return Err(BuyError::InvalidPrice);
        }
        let tolerance = (price * 1e-12).max(1e-9);
        if !self.money.is_finite() || self.money < 0.0
            || (!self.sandbox_unlimited && self.money + tolerance < price) {
            return Err(BuyError::NotEnoughMoney);
        }
        Ok(())
    }

    /// Bucht höchstens einmal je Auftrag. Bei Fehlern bleibt alles unverändert.
    /// Erst alle fachlichen Voraussetzungen prüfen, dann als letzten Schritt kaufen.
    pub fn buy(&mut self, order: OrderId, price: f64) -> Result<(), BuyError> {
        let affordability = self.affordability(price);
        // Behalte die bisherige Fehlerpriorität: ungültiger Preis, dann
        // Duplikat, erst danach Bezahlbarkeit. Die Anzeige bucht niemals.
        if affordability == Err(BuyError::InvalidPrice) {
            return affordability;
        }
        if self.orders.contains(order) {
            return Err(BuyError::Duplicate);
        }
        affordability?;
        if !self.sandbox_unlimited {
            self.money = (self.money - price).max(0.0);
        }
        // Even explicitly free sandbox purchases use the same once-per-order
        // book, never credit the wallet, and never bypass a nominal price check.
        self.orders.insert(order);
        Ok(())
    }

    /// Bei jedem neuen Beitritt aufrufen (E11): Die Eingabenummern des Spielers
    /// beginnen dann wieder bei 1. Noch wartende alte Actions vorher verwerfen.
    pub fn forget_orders(&mut self, player: PlayerId) {
        self.orders.0.remove(&player);
    }

    /// Vergütet alle Änderungen eines Ticks. Gleichzeitige Abschlüsse zählen
    /// nacheinander in Reihenfolge der Feldnummern.
    fn pay(&mut self, thaw: &[ThawDelta], values: &Balancing) {
        let area: f64 = thaw.iter().map(|d| paid_m2(d, &values.wirtschaft)).sum();
        let mut income = area * values.wirtschaft.geld_pro_m2;

        let completed: BTreeSet<HexId> =
            thaw.iter().filter(|d| d.completed).map(|d| d.hex).collect();
        for hex in completed {
            let bonus = self.next_bonus(values);
            income += bonus;
            self.completed += 1;
            self.last_bonus = Some((hex, bonus));
        }
        self.money += income;
        self.earned += income;
    }
}

/// Geldbetrag für die Anzeige, ohne Währung: `0,01`, `12,50`, `1.234.567`.
/// Unter 1 bleiben mindestens zwei geltende Ziffern sichtbar, ab 1000 entfallen
/// die Nachkommastellen.
pub fn format_money(value: f64) -> String {
    if !value.is_finite() {
        return "–".into();
    }
    let amount = value.abs();
    let decimals = if amount >= 999.995 {
        0
    } else if amount >= 0.1 || amount < 1e-9 {
        2
    } else {
        (1.0 - amount.log10().floor()) as usize
    };
    let mut text = format!("{amount:.decimals$}");
    // Überzählige Nullen weg, zwei Nachkommastellen bleiben.
    if let Some(point) = text.find('.') {
        while text.len() > point + 3 && text.ends_with('0') {
            text.pop();
        }
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    if value < 0.0 && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push(',');
        out.push_str(fraction);
    }
    out
}

pub struct LedgerPlugin;

impl Plugin for LedgerPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Ledger>("konto")
            .add_systems(RoundSetup, setup_ledger)
            .add_systems(FixedUpdate, pay_thaw.in_set(SimSet::Ledger));
    }
}

/// Der gemeinsame Atemkauf ist beim Start bereits verbucht.
fn setup_ledger(mut ledger: ResMut<Ledger>, values: Res<Balancing>) {
    let breath = match values.werkzeuge.get("atem") {
        Some(tool) => tool.preis,
        None => {
            error!("werkzeuge.atem fehlt, Atem wird nicht verbucht");
            0.0
        }
    };
    *ledger = Ledger {
        money: (values.wirtschaft.startgeld - breath).max(0.0),
        ..default()
    };
}

/// `TickThaw` wird zu Beginn jedes Ticks geleert, jede Änderung zählt also einmal.
fn pay_thaw(mut ledger: ResMut<Ledger>, thaw: Res<TickThaw>, values: Res<Balancing>, ice: Option<Res<crate::planet::ice::IceWorld>>) {
    if ice.as_ref().is_some_and(|ice|ice.volume().is_some()) { return; }
    if thaw
        .0
        .iter()
        .any(|d| d.completed || paid_m2(d, &values.wirtschaft) > 0.0)
    {
        ledger.pay(&thaw.0, &values);
    }
}

#[cfg(test)]
mod affordability_tests {
    use super::*;
    #[test]
    fn comparison_never_books_invalid_or_unaffordable_orders_and_preserves_duplicate_priority() {
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        let mut ledger = Ledger::default();
        ledger.money = 149999.99995;
        for price in [f64::NAN, f64::INFINITY, -1.] {
            assert_eq!(ledger.affordability(price), Err(BuyError::InvalidPrice));
            assert_eq!(ledger.buy(order, price), Err(BuyError::InvalidPrice));
            assert_eq!(ledger.money, 149999.99995);
        }
        for balance in [f64::NAN, f64::INFINITY, -1.] {
            ledger.money = balance;
            assert_eq!(ledger.affordability(150000.), Err(BuyError::NotEnoughMoney));
            assert_eq!(ledger.buy(order, 150000.), Err(BuyError::NotEnoughMoney));
            assert_eq!(ledger.money.to_bits(), balance.to_bits());
        }
        ledger.money = 149999.99995;
        assert_eq!(ledger.buy(order, 150000.), Err(BuyError::NotEnoughMoney));
        assert_eq!(ledger.money, 149999.99995);
        // Rejected order stays unbooked and later exact funds buy once.
        ledger.money = 150000.;
        assert_eq!(ledger.affordability(150000.), Ok(()));
        assert_eq!(ledger.buy(order, 150000.), Ok(()));
        assert_eq!(ledger.money, 0.);
        assert_eq!(ledger.buy(order, 150000.), Err(BuyError::Duplicate));
        assert_eq!(ledger.buy(order, f64::NAN), Err(BuyError::InvalidPrice));
        assert_eq!(ledger.money, 0.);
    }
}
