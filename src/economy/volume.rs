//! E101: Vergütung ausschließlich des vom Host bestätigten Volumenabtrags.
//! Das bestehende Ledger bleibt das einzige Teamkonto. Dies ist das
//! nachvollziehbare Material-/Buchungsjournal einer Volume-Welt; keine zweite
//! Geldbörse, kein erneutes Simulieren von Treffern und keine Gast-Auszahlung.
use crate::{
    balancing::{
        Balancing,
        strata::{DEPTH_UNITS_PER_M, MaterialId, WorldProfile},
    },
    economy::ledger::Ledger,
    planet::excavation::VolumeDelta,
    session::types::{Cause, HexId},
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MATERIALS: usize = MaterialId::ALL.len();
type MaterialQty = [u128; MATERIALS];

/// Neumaier-Kompensation. Keine Rundung auf Cent oder pro Zelle. Auch wenn
/// eine kleine Gutschrift viel kleiner als der bisherige Gesamtwert ist,
/// bleibt die Differenz bis zu einer darstellbaren Summe erhalten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct StableSum {
    sum: f64,
    correction: f64,
}

impl StableSum {
    fn add(&mut self, amount: f64) -> Result<(), String> {
        let next = self.sum + amount;
        let error = if self.sum.abs() >= amount.abs() {
            (self.sum - next) + amount
        } else {
            (amount - next) + self.sum
        };
        let correction = self.correction + error;
        if !amount.is_finite()
            || !next.is_finite()
            || !correction.is_finite()
            || !(next + correction).is_finite()
        {
            return Err("Volumenvergütung überläuft den Geldbereich".into());
        }
        *self = Self {
            sum: next,
            correction,
        };
        Ok(())
    }

    fn merge(&mut self, other: Self) -> Result<(), String> {
        // Auch die Korrektur des Teilbetrags übertragen, nicht vorher runden.
        self.add(other.sum)?;
        self.add(other.correction)
    }

    fn value(self) -> f64 {
        self.sum + self.correction
    }

    fn valid(self) -> bool {
        self.sum.is_finite() && self.correction.is_finite() && self.value().is_finite()
    }
}

/// Ledger.money/earned sind weiterhin f64 und werden auch vom vorhandenen
/// Shop benutzt. Rundungsrest getrennt aufbewahren. Nicht eine Gutschrift
/// aufwärts runden, bevor sie tatsächlich verdient wurde; `next_down` bucht
/// dann den unmittelbar kleineren darstellbaren Kontostand. Bei einem Kauf
/// bleibt der Rest erhalten und wird bei der nächsten Gutschrift nutzbar.
fn credit(base: f64, mut carry: StableSum, amount: StableSum) -> Result<(f64, StableSum), String> {
    if !(base.is_finite() && base >= 0.0 && carry.valid()) {
        return Err("Ungültiger Teamkonto-/Rundungsreststand".into());
    }
    carry.merge(amount)?;
    let available = carry.value();
    if available <= 0.0 {
        return Ok((base, carry));
    }
    let mut next = base + available;
    if !next.is_finite() {
        return Err("Teamkonto überläuft".into());
    }
    if next - base > available {
        next = next.next_down().max(base);
    }
    carry.add(-(next - base))?;
    Ok((next, carry))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MaterialReceipt {
    pub direct_m3: f64,
    pub auto_m3: f64,
    pub direct_money: f64,
    pub auto_money: f64,
}

/// Ein bestätigter autoritativer Batch. Automatische Restmenge wird auch
/// ausgewiesen, wenn sie nicht vergütet wird. Nur neue Bons erzeugen UI/Akustik.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VolumeReceipt {
    pub seq: u64,
    pub materials: [MaterialReceipt; MATERIALS],
    pub direct_money: f64,
    pub auto_money: f64,
    pub bonus_money: f64,
    /// Bonus in stabiler Hex-ID-Reihenfolge.
    pub completed: Vec<(HexId, f64)>,
}

impl VolumeReceipt {
    pub fn total_money(&self) -> f64 {
        self.direct_money + self.auto_money + self.bonus_money
    }
}

/// Ein kompakter Buchungsstand je tatsächlich verändertem Feld. Exakte
/// mm×Zellen-Mengen erkennen selbst einen versehentlich als neue Sequenz
/// etikettierten wiederholten Abtrag. Keine Allokation pro Weltzelle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaidField {
    pub initial_mm_cells: MaterialQty,
    pub paid_mm_cells: MaterialQty,
    pub reference_cell_area_m2: f64,
    pub completed: bool,
}

/// Nur im Volumenmodus benutzen. Für Save/Rejoin neben Ledger erhalten;
/// niemals über den generischen Ressourcen-Deltapfad die ganze Map 30x/s
/// verschicken. Netz/UI braucht den aktuellen kleinen VolumeReceipt, das
/// Teamguthaben bleibt das schon replizierte `Ledger`.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VolumeAccounting {
    last_seq: Option<u64>,
    fields: BTreeMap<HexId, PaidField>,
    total_direct: StableSum,
    total_auto: StableSum,
    total_bonus: StableSum,
    money_carry: StableSum,
    earned_carry: StableSum,
    pub last_receipt: Option<VolumeReceipt>,
}

#[derive(Clone)]
struct BatchField {
    state: PaidField,
    direct: MaterialQty,
    auto: MaterialQty,
    causes: BTreeSet<Cause>,
}

fn qty_add(a: u128, b: u128) -> Result<u128, String> {
    a.checked_add(b)
        .ok_or_else(|| "Materialmenge überläuft".into())
}

fn field_valid(state: &PaidField) -> bool {
    state.reference_cell_area_m2.is_finite()
        && state.reference_cell_area_m2 > 0.0
        && state.initial_mm_cells.iter().any(|&v| v > 0)
        && state
            .paid_mm_cells
            .iter()
            .zip(state.initial_mm_cells)
            .all(|(&paid, initial)| paid <= initial)
        && state.completed == (state.paid_mm_cells == state.initial_mm_cells)
}

fn close_money(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && (a - b).abs() <= 16.0 * f64::EPSILON * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}

fn total_income(direct: StableSum, auto: StableSum, bonus: StableSum) -> Result<StableSum, String> {
    let mut total = direct;
    total.merge(auto)?;
    total.merge(bonus)?;
    Ok(total)
}

fn sum_finite(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut total = StableSum::default();
    for value in values {
        total.add(value).ok()?;
    }
    Some(total.value())
}

fn receipt_valid(r: &VolumeReceipt) -> bool {
    [r.direct_money, r.auto_money, r.bonus_money, r.total_money()]
        .into_iter()
        .all(|v| v.is_finite() && v >= 0.0)
        && r.materials.iter().all(|m| {
            [m.direct_m3, m.auto_m3, m.direct_money, m.auto_money]
                .into_iter()
                .all(|v| v.is_finite() && v >= 0.0)
        })
        && r.completed.iter().all(|(_, v)| v.is_finite() && *v >= 0.0)
        && r.completed.windows(2).all(|w| w[0].0 < w[1].0)
        && close_money(
            r.direct_money,
            r.materials.iter().map(|m| m.direct_money).sum(),
        )
        && close_money(r.auto_money, r.materials.iter().map(|m| m.auto_money).sum())
        && close_money(
            r.bonus_money,
            sum_finite(r.completed.iter().map(|(_, value)| *value)).unwrap_or(f64::NAN),
        )
}

fn make_batch(deltas: &[VolumeDelta]) -> Result<BTreeMap<HexId, BatchField>, String> {
    let mut batch = BTreeMap::<HexId, BatchField>::new();
    for d in deltas {
        let state = PaidField {
            initial_mm_cells: d.initial_mm_cells,
            paid_mm_cells: d.hex_removed_mm_cells,
            reference_cell_area_m2: d.reference_cell_area_m2,
            // All rows for one field share its final cumulative state. The
            // explicit completion marker occurs only on the last row.
            completed: d.hex_removed_mm_cells == d.initial_mm_cells,
        };
        if !field_valid(&state)
            || (d.completed && !state.completed)
            || (!d.completed && d.auto_mm_cells.iter().any(|&v| v != 0))
            || (d.direct_mm_cells.iter().all(|&v| v == 0) && !d.completed)
        {
            return Err(format!("Ungültige Volumenänderung in Feld {}", d.hex.0));
        }
        let field = batch.entry(d.hex).or_insert_with(|| BatchField {
            state: PaidField {
                completed: false,
                ..state.clone()
            },
            direct: [0; MATERIALS],
            auto: [0; MATERIALS],
            causes: BTreeSet::new(),
        });
        if field.state.initial_mm_cells != state.initial_mm_cells
            || field.state.paid_mm_cells != state.paid_mm_cells
            || field.state.reference_cell_area_m2 != state.reference_cell_area_m2
            || !field.causes.insert(d.cause)
            || (field.state.completed && d.completed)
        {
            return Err(format!(
                "Widersprüchliche Volumenänderung in Feld {}",
                d.hex.0
            ));
        }
        field.state.completed |= d.completed;
        for i in 0..MATERIALS {
            field.direct[i] = qty_add(field.direct[i], d.direct_mm_cells[i])?;
            field.auto[i] = qty_add(field.auto[i], d.auto_mm_cells[i])?;
        }
    }
    for (hex, field) in &batch {
        if !field_valid(&field.state) {
            return Err(format!(
                "Feldabschluss {} fehlt oder ist widersprüchlich",
                hex.0
            ));
        }
    }
    Ok(batch)
}

#[derive(Clone, Copy, Default)]
struct MaterialSums {
    direct_m3: StableSum,
    auto_m3: StableSum,
    direct_money: StableSum,
    auto_money: StableSum,
}

impl MaterialSums {
    fn receipt(self) -> MaterialReceipt {
        MaterialReceipt {
            direct_m3: self.direct_m3.value(),
            auto_m3: self.auto_m3.value(),
            direct_money: self.direct_money.value(),
            auto_money: self.auto_money.value(),
        }
    }
}

fn material_m3(mm_cells: u128, cell_area: f64) -> f64 {
    mm_cells as f64 * cell_area / f64::from(DEPTH_UNITS_PER_M)
}

impl VolumeAccounting {
    pub const REPLICA_KEY: &'static str = "volumenabrechnung";
    pub fn last_seq(&self) -> Option<u64> {
        self.last_seq
    }
    pub fn fields(&self) -> &BTreeMap<HexId, PaidField> {
        &self.fields
    }
    pub fn income_totals(&self) -> (f64, f64, f64) {
        (
            self.total_direct.value(),
            self.total_auto.value(),
            self.total_bonus.value(),
        )
    }

    /// E102/E103: vor Installation gegen Eiszustand und Ledger prüfen. Die
    /// genauen Feldmengen liefert `fields()`. Lokale TOML hat keinen Einfluss.
    pub fn validate(&self, ledger: &Ledger, hex_count: usize) -> Result<(), String> {
        let valid_totals = [self.total_direct, self.total_auto, self.total_bonus]
            .into_iter()
            .all(|sum| sum.valid() && sum.value() >= 0.0);
        let expected_earned = total_income(self.total_direct, self.total_auto, self.total_bonus)?;
        let mut actual_earned = self.earned_carry;
        actual_earned.add(ledger.earned)?;
        let no_phantom_start = !self.fields.is_empty()
            || (expected_earned.value() == 0.0
                && self.money_carry.value() == 0.0
                && self.earned_carry.value() == 0.0);
        let valid_receipt = self.last_receipt.as_ref().is_none_or(|r| {
            receipt_valid(r)
                && self.last_seq.is_some_and(|seq| r.seq <= seq)
                && r.completed
                    .iter()
                    .all(|(hex, _)| self.fields.get(hex).is_some_and(|field| field.completed))
        });
        if !valid_totals
            || !close_money(expected_earned.value(), actual_earned.value())
            || !no_phantom_start
            || !valid_receipt
            || !self.money_carry.valid()
            || !self.earned_carry.valid()
            || !ledger.money.is_finite()
            || ledger.money < 0.0
            || !ledger.earned.is_finite()
            || ledger.earned < 0.0
            || self
                .fields
                .iter()
                .any(|(hex, state)| hex.0 as usize >= hex_count || !field_valid(state))
            || self.fields.values().filter(|s| s.completed).count() != ledger.completed as usize
            || (self.last_seq.is_none() && (!self.fields.is_empty() || self.last_receipt.is_some()))
        {
            return Err("Ungültige Volumenabrechnung".into());
        }
        Ok(())
    }

    /// Zusätzliche Wallet-Konsistenzprüfung beim Laden. Käufe verringern das
    /// Konto, aber niemals den gesamten bestätigten Ertrag. Der größte
    /// mögliche Kontostand ist deshalb Startgeld plus Einnahmen; der Rest
    /// darf lediglich innerhalb einer Rundungsbreite dieses Stands liegen.
    pub fn validate_wallet(&self, ledger: &Ledger, values: &Balancing) -> Result<(), String> {
        let starting = values.wirtschaft.startgeld;
        let earned = ledger.earned + self.earned_carry.value();
        let upper = starting + earned;
        let money = ledger.money + self.money_carry.value();
        let rounding_limit = upper.abs().max(1.0) * 4.0 * f64::EPSILON;
        if !starting.is_finite()
            || starting < 0.0
            || !upper.is_finite()
            || !money.is_finite()
            || money < -rounding_limit
            || money > upper + rounding_limit
            || self.money_carry.value().abs() > rounding_limit
            || self.earned_carry.value().abs() > earned.abs().max(1.0) * 4.0 * f64::EPSILON
        {
            return Err("Volumenabrechnung entspricht nicht dem Teamkonto".into());
        }
        Ok(())
    }

    /// Einmal je vom Host bestätigtem Abtragsbatch. Sequenzen dürfen Lücken
    /// haben (Ticks ohne Abtrag), aber niemals rückwärts buchen. Ein identischer
    /// oder alter Batch ist ein folgenloses `Ok(None)`. Fehler in einer neuen
    /// Sequenz ändern weder Konto noch Journal. Kein ResMut/Netz-Zustand und
    /// keine Auszahlung für unbestätigte/gerade gestartete Treffer.
    pub fn book(
        &mut self,
        ledger: &mut Ledger,
        seq: u64,
        deltas: &[VolumeDelta],
        values: &Balancing,
        profile: &WorldProfile,
    ) -> Result<Option<VolumeReceipt>, String> {
        if self.last_seq.is_some_and(|last| seq <= last) || deltas.is_empty() {
            return Ok(None);
        }
        if !ledger.money.is_finite()
            || ledger.money < 0.0
            || !ledger.earned.is_finite()
            || ledger.earned < 0.0
        {
            return Err("Ungültiges Teamkonto".into());
        }
        let batch = make_batch(deltas)?;
        let mut sums = [MaterialSums::default(); MATERIALS];
        let mut changed_completed = Vec::new();
        let mut completed = ledger.completed;
        let mut bonus_sum = StableSum::default();
        let rest_cap = profile.strata.rest_basis_erloes_pro_m3;
        if !rest_cap.is_finite() || rest_cap < 0.0 {
            return Err("Ungültiger Restmengen-Basistarif".into());
        }
        // Erst alle Feldmengen prüfen und separat berechnen. Die Map wird
        // nicht pro Tick kopiert; einzig betroffene Feldstände werden installiert.
        for (&hex, field) in &batch {
            let prior = self.fields.get(&hex);
            if prior.is_some_and(|p| {
                p.completed
                    || p.initial_mm_cells != field.state.initial_mm_cells
                    || p.reference_cell_area_m2 != field.state.reference_cell_area_m2
            }) {
                return Err(format!(
                    "Feld {} wurde bereits abgeschlossen oder geändert",
                    hex.0
                ));
            }
            for material in MaterialId::ALL {
                let i = material.index();
                let old = prior.map_or(0, |p| p.paid_mm_cells[i]);
                let change = qty_add(field.direct[i], field.auto[i])?;
                if qty_add(old, change)? != field.state.paid_mm_cells[i] {
                    return Err(format!(
                        "Nicht fortlaufende Materialmenge Feld {} / {}",
                        hex.0,
                        material.key()
                    ));
                }
                let m3_direct = material_m3(field.direct[i], field.state.reference_cell_area_m2);
                let m3_auto = material_m3(field.auto[i], field.state.reference_cell_area_m2);
                let rate = profile.material(material).erloes_pro_m3;
                if !rate.is_finite() || rate < 0.0 {
                    return Err(format!("Ungültiger Materialerlös {}", material.key()));
                }
                let direct_money = m3_direct * rate;
                let auto_money = if profile.strata.rest_bezahlen {
                    m3_auto * rate.min(rest_cap)
                } else {
                    0.0
                };
                sums[i].direct_m3.add(m3_direct)?;
                sums[i].auto_m3.add(m3_auto)?;
                sums[i].direct_money.add(direct_money)?;
                sums[i].auto_money.add(auto_money)?;
            }
            if field.state.completed {
                let bonus = values.wirtschaft.bonus_grundwert
                    + completed as f64 * values.wirtschaft.bonus_anstieg;
                if !bonus.is_finite() || bonus < 0.0 {
                    return Err("Ungültiger Feldbonus".into());
                }
                bonus_sum.add(bonus)?;
                changed_completed.push((hex, bonus));
                completed = completed.checked_add(1).ok_or("Feldzähler überläuft")?;
            }
        }
        let mut direct = StableSum::default();
        let mut auto = StableSum::default();
        for sum in sums {
            direct.merge(sum.direct_money)?;
            auto.merge(sum.auto_money)?;
        }
        let total = total_income(direct, auto, bonus_sum)?;
        let mut total_direct = self.total_direct;
        let mut total_auto = self.total_auto;
        let mut total_bonus = self.total_bonus;
        total_direct.merge(direct)?;
        total_auto.merge(auto)?;
        total_bonus.merge(bonus_sum)?;
        let (money, money_carry) = credit(ledger.money, self.money_carry, total)?;
        let (earned, earned_carry) = credit(ledger.earned, self.earned_carry, total)?;
        let receipt = VolumeReceipt {
            seq,
            materials: sums.map(MaterialSums::receipt),
            direct_money: direct.value(),
            auto_money: auto.value(),
            bonus_money: bonus_sum.value(),
            completed: changed_completed,
        };
        if !receipt_valid(&receipt) {
            return Err("Ungültiger Volumenbuchungsbon".into());
        }
        // Kein fallibler Schritt mehr. Nur das bewiesene Materialdelta bucht.
        self.last_seq = Some(seq);
        for (hex, field) in batch {
            self.fields.insert(hex, field.state);
        }
        self.total_direct = total_direct;
        self.total_auto = total_auto;
        self.total_bonus = total_bonus;
        self.money_carry = money_carry;
        self.earned_carry = earned_carry;
        if let Some(&last) = receipt.completed.last() {
            ledger.last_bonus = Some(last);
        }
        ledger.completed = completed;
        ledger.money = money;
        ledger.earned = earned;
        self.last_receipt = Some(receipt.clone());
        Ok(Some(receipt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, session::types::PlayerId};

    fn settings() -> (Balancing, WorldProfile) {
        let (values, Some(strata)) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap()
        else {
            panic!("E93-Profil fehlt")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        (values, profile)
    }
    fn quantity(material: MaterialId, mm_cells: u128) -> MaterialQty {
        let mut a = [0; MATERIALS];
        a[material.index()] = mm_cells;
        a
    }
    fn delta(
        hex: u32,
        player: PlayerId,
        material: MaterialId,
        initial: u128,
        removed: u128,
        direct: u128,
        auto: u128,
        complete: bool,
    ) -> VolumeDelta {
        VolumeDelta {
            hex: HexId(hex),
            cause: Cause::Player(player),
            initial_mm_cells: quantity(material, initial),
            hex_removed_mm_cells: quantity(material, removed),
            direct_mm_cells: quantity(material, direct),
            auto_mm_cells: quantity(material, auto),
            reference_cell_area_m2: 0.000625,
            completed: complete,
        }
    }
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-10 * b.abs().max(1.0), "{a} != {b}");
    }

    #[test]
    fn two_players_first_breath_and_repeated_message_credit_once() {
        let (values, profile) = settings();
        let mut ledger = Ledger::default();
        let mut account = VolumeAccounting::default();
        let host = delta(
            0,
            PlayerId::HOST,
            MaterialId::Snow,
            100000,
            320,
            160,
            0,
            false,
        );
        let guest = delta(
            0,
            PlayerId::GUEST,
            MaterialId::Snow,
            100000,
            320,
            160,
            0,
            false,
        );
        let r = account
            .book(
                &mut ledger,
                1,
                &[host.clone(), guest.clone()],
                &values,
                &profile,
            )
            .unwrap()
            .unwrap();
        close(r.materials[MaterialId::Snow.index()].direct_m3, 0.0002);
        close(
            ledger.money,
            0.0002 * profile.material(MaterialId::Snow).erloes_pro_m3,
        );
        close(ledger.earned, ledger.money);
        assert_eq!(r.auto_money, 0.0);
        assert_eq!(r.bonus_money, 0.0);
        assert!(
            account
                .book(
                    &mut ledger,
                    1,
                    &[host.clone(), guest.clone()],
                    &values,
                    &profile
                )
                .unwrap()
                .is_none()
        );
        // Selbst neue Seq mit alten kumulativen Mengen darf nicht erneut auszahlen.
        let before = postcard::to_stdvec(&account).unwrap();
        let money = ledger.money;
        assert!(
            account
                .book(&mut ledger, 2, &[host, guest], &values, &profile)
                .is_err()
        );
        assert_eq!(ledger.money, money);
        assert_eq!(postcard::to_stdvec(&account).unwrap(), before);
        account.validate(&ledger, 3).unwrap();
        account.validate_wallet(&ledger, &values).unwrap();
        let mut corrupt = ledger.clone();
        corrupt.earned += 1.0;
        assert!(account.validate(&corrupt, 3).is_err());
        let mut corrupt = ledger.clone();
        corrupt.money += 1_000.0;
        assert!(account.validate_wallet(&corrupt, &values).is_err());
    }

    #[test]
    fn rare_auto_rest_capped_and_can_be_disabled_bonus_once_in_hex_order() {
        for rest in [true, false] {
            let (values, mut profile) = settings();
            profile.strata.rest_bezahlen = rest;
            let mut account = VolumeAccounting::default();
            let mut ledger = Ledger::default();
            let rare = MaterialId::Crystal;
            // Modellierte bestätigte mm×Zellen-Deltas: vorher 97 %, dann 1 %
            // direkter Schnitt und die ausschließlich lokale 2-%-Automatik.
            let prior = delta(2, PlayerId::HOST, rare, 10000, 9700, 9700, 0, false);
            account
                .book(&mut ledger, 1, &[prior], &values, &profile)
                .unwrap();
            let finish = delta(2, PlayerId::GUEST, rare, 10000, 10000, 100, 200, true);
            let other = delta(
                1,
                PlayerId::HOST,
                MaterialId::Snow,
                1000,
                1000,
                1000,
                0,
                true,
            );
            let r = account
                .book(&mut ledger, 2, &[finish.clone(), other], &values, &profile)
                .unwrap()
                .unwrap();
            let direct = 100.0 * 0.000625 / 1000.0 * profile.material(rare).erloes_pro_m3;
            let auto_m3 = 200.0 * 0.000625 / 1000.0;
            let capped = auto_m3
                * profile
                    .material(rare)
                    .erloes_pro_m3
                    .min(profile.strata.rest_basis_erloes_pro_m3);
            close(r.materials[rare.index()].direct_money, direct);
            close(r.materials[rare.index()].auto_m3, auto_m3);
            close(
                r.materials[rare.index()].auto_money,
                if rest { capped } else { 0.0 },
            );
            assert_eq!(
                r.completed,
                vec![
                    (HexId(1), values.wirtschaft.bonus_grundwert),
                    (
                        HexId(2),
                        values.wirtschaft.bonus_grundwert + values.wirtschaft.bonus_anstieg
                    )
                ]
            );
            assert_eq!(ledger.completed, 2);
            close(
                r.bonus_money,
                2.0 * values.wirtschaft.bonus_grundwert + values.wirtschaft.bonus_anstieg,
            );
            account.validate(&ledger, 3).unwrap();
            let money = ledger.money;
            let encoded = postcard::to_stdvec(&account).unwrap();
            let mut joined: VolumeAccounting = postcard::from_bytes(&encoded).unwrap();
            assert_eq!(joined, account);
            assert!(
                joined
                    .book(&mut ledger, 2, &[finish.clone()], &values, &profile)
                    .unwrap()
                    .is_none()
            );
            assert!(
                joined
                    .book(&mut ledger, 3, &[finish], &values, &profile)
                    .is_err()
            );
            assert_eq!(ledger.money, money);
            assert_eq!(ledger.completed, 2);
        }
    }

    #[test]
    fn tiny_rewards_survive_wallet_precision_and_bad_batches_are_atomic() {
        let mut base = 1e15;
        let mut carry = StableSum::default();
        for _ in 0..10_000 {
            let mut income = StableSum::default();
            income.add(0.0001).unwrap();
            (base, carry) = credit(base, carry, income).unwrap();
        }
        close(base - 1e15 + carry.value(), 1.0);
        assert!(
            base > 1e15,
            "Kleinstbeträge dürfen nicht einzeln verschwinden"
        );
        let (values, profile) = settings();
        let mut account = VolumeAccounting::default();
        let mut ledger = Ledger::default();
        let valid = delta(
            0,
            PlayerId::HOST,
            MaterialId::Ice,
            10000,
            100,
            100,
            0,
            false,
        );
        let mut invalid = delta(
            1,
            PlayerId::GUEST,
            MaterialId::Ice,
            10000,
            100,
            100,
            0,
            false,
        );
        invalid.reference_cell_area_m2 = f64::NAN;
        assert!(
            account
                .book(&mut ledger, 1, &[valid.clone(), invalid], &values, &profile)
                .is_err()
        );
        assert_eq!(account, VolumeAccounting::default());
        assert_eq!(ledger.money, 0.0);
        assert!(
            account
                .book(&mut ledger, 1, &[valid.clone(), valid], &values, &profile)
                .is_err()
        );
        assert!(account.last_seq().is_none());
        assert_eq!(ledger.earned, 0.0);
    }
}
