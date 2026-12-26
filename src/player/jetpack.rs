//! E83: rein fiktionale Schubreserve für kurze Ortswechsel.
//! Teamkauf und pro Spieler getrennte Reserve bleiben beim Host; keine
//! Treffer, keine Auszahlung und keine schreibbare Client-Position.

use crate::{
    balancing::{Balancing, JetpackSettings},
    economy::ledger::{BuyError, Ledger},
    input::HudLines,
    session::{GameState, LocalPlayer, Players, SimSet, TickActions, types::*},
    shop::{Inventory, PurchaseFeedback},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const KEY: &str = "jetpack";
const HUD_KEY: &str = "jetpack";

/// Persistenter gemeinsamer Kauf; die Reserve jedes Spielers wird nicht beim
/// erneuten Betreten aufgefüllt. Der Schubanteil ist bestätigte Spielleistung.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Jetpacks {
    pub unlocked: bool,
    pub players: BTreeMap<PlayerId, JetpackState>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JetpackState {
    /// Verbleibende Schubsekunden, nicht eine Client-gewählte Befüllung.
    pub reserve_s: f64,
    /// Tatsächlich eingesetzte Schubleistung 0..=1 für Ton, FX und HUD.
    pub thrust: f32,
    /// Monotoner Startzähler; neue Snapshots sind keine neue Zündung.
    pub ignition_seq: u32,
}

impl Jetpacks {
    pub fn state(&self, player: PlayerId) -> Option<&JetpackState> {
        self.unlocked.then(|| self.players.get(&player)).flatten()
    }

    /// Neue Teammitglieder erhalten genau einmal ihre eigene volle Reserve.
    pub(crate) fn player_mut(
        &mut self,
        player: PlayerId,
        settings: &JetpackSettings,
    ) -> Option<&mut JetpackState> {
        if !self.unlocked {
            return None;
        }
        Some(
            self.players
                .entry(player)
                .or_insert_with(|| JetpackState::full(settings)),
        )
    }

    pub fn validate(&self, settings: &JetpackSettings) -> Result<(), String> {
        if !self.unlocked && !self.players.is_empty() {
            return Err("Jetpackreserve ohne Teamfreischaltung".into());
        }
        for (&id, state) in &self.players {
            if !matches!(id, PlayerId::HOST | PlayerId::GUEST)
                || !state.reserve_s.is_finite()
                || state.reserve_s < 0.0
                || state.reserve_s > settings.reserve_s + 1e-9
                || !state.thrust.is_finite()
                || !(0.0..=1.0).contains(&state.thrust)
            {
                return Err("Ungültiger Jetpack-Spielerzustand".into());
            }
        }
        Ok(())
    }

    /// Verbindungen und lokale Spielstände übernehmen keine laufende Düse.
    pub fn stop_player(&mut self, player: PlayerId) {
        if let Some(state) = self.players.get_mut(&player) {
            state.thrust = 0.0;
        }
    }

    pub fn stop_all(&mut self) {
        for state in self.players.values_mut() {
            state.thrust = 0.0;
        }
    }
}

impl JetpackState {
    pub(crate) fn full(settings: &JetpackSettings) -> Self {
        Self {
            reserve_s: settings.reserve_s,
            ..default()
        }
    }

    /// Ein autoritativer Spieltick. Nur am Boden lädt die Reserve; in der Luft
    /// braucht Schub einen gültigen Haltewunsch und verbraucht seine eigene Zeit.
    /// Bei einer Restreserve unter Ticklänge wirkt nur der verfügbare Anteil.
    pub(crate) fn advance(
        &mut self,
        settings: &JetpackSettings,
        grounded: bool,
        fire: bool,
        vertical_m_s: f64,
        gravity: f64,
        dt: f64,
    ) -> f64 {
        let previously_firing = self.thrust > 0.0;
        self.thrust = 0.0;
        if grounded {
            self.reserve_s =
                (self.reserve_s + dt * settings.regeneration_s_pro_s).min(settings.reserve_s);
            return 0.0;
        }
        if !fire || self.reserve_s <= 0.0 || dt <= 0.0 {
            return 0.0;
        }
        let burn_s = dt.min(self.reserve_s);
        let available = settings.schub_m_pro_s2 * burn_s / dt;
        // Begrenzte Vertikalgeschwindigkeit: kein beliebig hoher Aufstieg
        // durch dauerhaftes Halten, auch wenn alte Flugimpulse vorhanden sind.
        let boost = available
            .min(((settings.max_steigrate_m_pro_s - vertical_m_s) / dt + gravity).max(0.0));
        if boost <= 0.0 {
            return 0.0;
        }
        self.reserve_s = (self.reserve_s - burn_s).max(0.0);
        self.thrust = (boost / settings.schub_m_pro_s2).clamp(0.0, 1.0) as f32;
        if !previously_firing {
            self.ignition_seq = self.ignition_seq.wrapping_add(1);
        }
        boost
    }

    pub fn reserve_fraction(&self, settings: &JetpackSettings) -> f32 {
        (self.reserve_s / settings.reserve_s).clamp(0.0, 1.0) as f32
    }
}

/// Save-v3 lädt die gespeicherte Reserve, niemals einen alten Haltewunsch.
pub(crate) fn prepare_loaded(states: &mut World, values: &Balancing) -> Result<(), String> {
    let mut packs = states
        .get_resource_mut::<Jetpacks>()
        .ok_or("Spielstand ohne Jetpackzustand")?;
    packs.validate(&values.jetpack)?;
    packs.stop_all();
    Ok(())
}

pub fn can_unlock(inventory: &Inventory) -> bool {
    inventory.tools.iter().any(|key| key != "atem" && crate::ui::ice_scanner::key_level(key).is_none())
}

pub struct JetpackPlugin;
impl Plugin for JetpackPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, buy_jetpack.in_set(SimSet::Systems))
            .add_systems(Update, hud.run_if(in_state(GameState::Playing)))
            .add_systems(OnExit(GameState::Playing), clear_hud);
    }
}

fn buy_jetpack(
    actions: Res<TickActions>,
    values: Res<Balancing>,
    inventory: Res<Inventory>,
    players: Res<Players>,
    mut ledger: ResMut<Ledger>,
    mut packs: ResMut<Jetpacks>,
    mut feedback: Option<ResMut<PurchaseFeedback>>,
) {
    for action in &actions.0 {
        let ActionKind::Buy { item, .. } = &action.kind else {
            continue;
        };
        if item.category != Category::Ausruestung || crate::ui::ice_scanner::key_level(&item.key).is_some() {
            continue;
        }
        let result = if item.key != KEY {
            Err("Unbekannte Ausrüstung".to_owned())
        } else if !players.get(action.player).is_some_and(|p| p.connected) {
            Err("Spieler nicht verbunden".to_owned())
        } else if packs.unlocked {
            Ok(()) // Zeitgleicher Kauf: gemeinsames Eigentum ohne zweite Abbuchung.
        } else if !can_unlock(&inventory) {
            Err("Erst ein anderes Werkzeug als Atem freischalten".to_owned())
        } else {
            match ledger
                .bypass_change_detection()
                .buy(action.order(), values.jetpack.preis)
            {
                Ok(()) => {
                    ledger.set_changed();
                    packs.unlocked = true;
                    for p in &players.0 {
                        packs
                            .players
                            .insert(p.id, JetpackState::full(&values.jetpack));
                    }
                    Ok(())
                }
                Err(error) => Err(match error {
                    BuyError::Duplicate => "Kaufauftrag bereits verbucht.",
                    BuyError::NotEnoughMoney => "Nicht genug Teamgeld.",
                    BuyError::InvalidPrice => "Ungültiger Preis.",
                }
                .to_owned()),
            }
        };
        if let Some(feedback) = feedback.as_deref_mut() {
            feedback.record(action, &result);
        }
    }
}

fn hud(
    mut lines: Option<ResMut<HudLines>>,
    values: Res<Balancing>,
    packs: Res<Jetpacks>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
) {
    let Some(lines) = lines.as_deref_mut() else {
        return;
    };
    let Some(p) = players
        .get(local.0)
        .filter(|p| p.connected && p.vehicle.is_none())
    else {
        lines.clear(HUD_KEY);
        return;
    };
    let Some(pack) = packs.state(local.0) else {
        lines.clear(HUD_KEY);
        return;
    };
    let status = if pack.thrust > 0.0 {
        "Schub"
    } else if p.motion.grounded && pack.reserve_s + 0.001 < values.jetpack.reserve_s {
        "Regeneriert am Boden"
    } else if pack.reserve_s <= 0.001 {
        "Leer · landen"
    } else {
        "Leertaste halten"
    };
    lines.set(
        HUD_KEY,
        format!(
            "Jetpack {:.0}% · {status}",
            pack.reserve_fraction(&values.jetpack) * 100.0
        ),
    );
}

fn clear_hud(mut lines: Option<ResMut<HudLines>>) {
    if let Some(lines) = lines.as_deref_mut() {
        lines.clear(HUD_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        economy::ledger::LedgerPlugin,
        planet::grid::PlanetGrid,
        session::{Inbox, Replication, Role, SessionPlugin, TickHits, begin_session},
        shop::ShopPlugin,
    };
    use bevy::{math::DVec3, state::app::StatesPlugin};
    use std::time::Duration;

    struct Round {
        app: App,
        seq: [u32; 2],
        radius: f64,
    }

    impl Round {
        fn new(role: Role) -> Self {
            let b = Balancing::try_load().unwrap();
            let radius = f64::from(b.welt.radius_m);
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                StatesPlugin,
                SessionPlugin,
                LedgerPlugin,
                ShopPlugin,
                JetpackPlugin,
            ));
            app.finish();
            app.cleanup();
            let local = if role == Role::Guest {
                PlayerId::GUEST
            } else {
                PlayerId::HOST
            };
            begin_session(app.world_mut(), role, local, b, 42);
            app.world_mut()
                .insert_resource(State::new(GameState::Playing));
            for (p, up) in [(PlayerId::HOST, DVec3::Y), (PlayerId::GUEST, DVec3::Z)] {
                app.world_mut().resource_mut::<Players>().join(
                    p,
                    PlayerPose {
                        pos: up * radius,
                        look: DVec3::X,
                    },
                );
            }
            // Gezielte Abnahme-Fixture: genug reguläres Teamgeld, echte Ledger-
            // und Shop-Buchung bleiben unverändert.
            app.world_mut().resource_mut::<Ledger>().money = 100.0;
            Self {
                app,
                seq: [0; 2],
                radius,
            }
        }
        fn get<T: Resource>(&self) -> &T {
            self.app.world().resource::<T>()
        }
        fn send(&mut self, p: PlayerId, kind: ActionKind) {
            self.seq[p.0 as usize] += 1;
            self.app.world_mut().resource_mut::<Inbox>().0.push(Action {
                player: p,
                seq: self.seq[p.0 as usize],
                kind,
            });
        }
        fn tick(&mut self) {
            let world = self.app.world_mut();
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 30.0));
            world.run_schedule(FixedUpdate);
        }
        fn buy(&mut self, p: PlayerId, category: Category, key: &str) {
            self.send(
                p,
                ActionKind::Buy {
                    item: ItemKey {
                        category,
                        key: key.into(),
                    },
                    at: DVec3::Y,
                },
            );
        }
        fn unlock(&mut self) {
            self.buy(PlayerId::HOST, Category::Werkzeug, "feuerstock");
            self.tick();
            self.buy(PlayerId::HOST, Category::Ausruestung, KEY);
            self.tick();
            assert!(self.get::<Jetpacks>().unlocked);
        }
        fn frame(&mut self, p: PlayerId, enabled: bool, held: bool, jump: bool, forward: f32) {
            // Blick bleibt tangential zum bestätigten Standort.
            let look = self.get::<Players>().get(p).unwrap().pose.look;
            self.send(
                p,
                ActionKind::Walk(WalkIntent {
                    enabled,
                    look,
                    forward,
                    ..default()
                }),
            );
            self.send(p, ActionKind::JetpackHeld(held));
            if jump {
                self.send(p, ActionKind::Jump);
            }
            self.tick();
        }
        fn pack(&self, p: PlayerId) -> JetpackState {
            *self.get::<Jetpacks>().state(p).unwrap()
        }
        fn p(&self, p: PlayerId) -> &crate::session::PlayerState {
            self.get::<Players>().get(p).unwrap()
        }
        fn height(&self, p: PlayerId) -> f64 {
            (self.p(p).pose.pos.length() - self.radius).max(0.0)
        }
    }

    fn eq(a: f64, b: f64) {
        assert!(
            (a - b).abs() < 1e-8 * a.abs().max(b.abs()).max(1.0),
            "{a} != {b}"
        );
    }

    #[test]
    fn teamkauf_nur_nach_werkzeug_und_einmalige_buchung() {
        let mut game = Round::new(Role::Host);
        game.buy(PlayerId::HOST, Category::Ausruestung, KEY);
        game.tick();
        assert!(!game.get::<Jetpacks>().unlocked);
        eq(game.get::<Ledger>().money, 100.0);
        game.buy(PlayerId::HOST, Category::Werkzeug, "feuerstock");
        game.tick();
        let before = game.get::<Ledger>().money;
        game.buy(PlayerId::HOST, Category::Ausruestung, KEY);
        game.buy(PlayerId::GUEST, Category::Ausruestung, KEY);
        game.tick();
        assert!(game.get::<Jetpacks>().unlocked);
        eq(
            game.get::<Ledger>().money,
            before - game.get::<Balancing>().jetpack.preis,
        );
        eq(
            game.pack(PlayerId::HOST).reserve_s,
            game.get::<Balancing>().jetpack.reserve_s,
        );
        eq(
            game.pack(PlayerId::GUEST).reserve_s,
            game.get::<Balancing>().jetpack.reserve_s,
        );
        let before = game.get::<Ledger>().money;
        game.buy(PlayerId::HOST, Category::Ausruestung, KEY);
        game.tick();
        eq(game.get::<Ledger>().money, before);
    }

    #[test]
    fn kurzer_tipp_bleibt_sprung_und_halten_verbraucht_individuell() {
        let mut game = Round::new(Role::Host);
        game.unlock();
        let max = game.get::<Balancing>().jetpack.reserve_s;
        let normal = game.get::<Balancing>().bewegung.sprung_hoehe_m;
        game.frame(PlayerId::HOST, true, true, true, 0.0);
        let mut max_height = game.height(PlayerId::HOST);
        for _ in 0..50 {
            game.frame(PlayerId::HOST, true, false, false, 0.0);
            max_height = max_height.max(game.height(PlayerId::HOST));
        }
        assert!((max_height - normal).abs() < 0.015);
        assert!(game.p(PlayerId::HOST).motion.grounded);
        eq(game.pack(PlayerId::HOST).reserve_s, max);
        assert_eq!(game.pack(PlayerId::HOST).ignition_seq, 0);

        game.frame(PlayerId::HOST, true, true, true, 1.0);
        assert_eq!(game.pack(PlayerId::HOST).thrust, 0.0);
        for _ in 0..30 {
            game.frame(PlayerId::HOST, true, true, false, 1.0);
        }
        assert!(game.pack(PlayerId::HOST).thrust > 0.0);
        assert!(game.height(PlayerId::HOST) > normal);
        assert_eq!(game.pack(PlayerId::HOST).ignition_seq, 1);
        assert!(game.pack(PlayerId::HOST).reserve_s < max);
        eq(game.pack(PlayerId::GUEST).reserve_s, max);
        let fuel = game.pack(PlayerId::HOST).reserve_s;
        game.frame(PlayerId::HOST, true, false, false, 0.0);
        assert_eq!(game.pack(PlayerId::HOST).thrust, 0.0);
        eq(game.pack(PlayerId::HOST).reserve_s, fuel);
    }

    #[test]
    fn volle_reserve_endet_landung_und_keine_auszahlung() {
        let mut game = Round::new(Role::Host);
        game.unlock();
        let max = game.get::<Balancing>().jetpack.reserve_s;
        let max_speed = game.get::<Balancing>().jetpack.max_steigrate_m_pro_s;
        let start = game.p(PlayerId::HOST).pose.pos.normalize();
        let before = game.get::<Ledger>().money;
        let mut altitude: f64 = 0.0;
        let mut elapsed = 0.0;
        let mut zero = false;
        for i in 0..600 {
            game.frame(PlayerId::HOST, true, true, i == 0, 1.0);
            elapsed += 1.0 / 30.0;
            altitude = altitude.max(game.height(PlayerId::HOST));
            let pack = game.pack(PlayerId::HOST);
            assert!(pack.reserve_s >= 0.0 && pack.reserve_s <= max + 1e-9);
            assert!(game.p(PlayerId::HOST).motion.vertical_m_s <= max_speed + 1e-6);
            zero |= pack.reserve_s <= 1e-10;
            assert!(
                game.get::<TickHits>().0.is_empty(),
                "Schub erzeugt keine Treffer"
            );
            if i > 0 && game.p(PlayerId::HOST).motion.grounded {
                break;
            }
        }
        assert!(game.p(PlayerId::HOST).motion.grounded, "Endliche Landung");
        assert!(zero, "Reserve muss erschöpft sein");
        assert!(altitude.is_finite() && altitude > game.get::<Balancing>().bewegung.sprung_hoehe_m);
        assert_eq!(game.pack(PlayerId::HOST).thrust, 0.0);
        let arc = start.angle_between(game.p(PlayerId::HOST).pose.pos.normalize()) * game.radius;
        let walk = elapsed * game.get::<Balancing>().bewegung.gehtempo_m_pro_s;
        let car = elapsed * game.get::<Balancing>().fahrzeuge["g_klasse"].tempo_m_pro_s[0];
        println!(
            "Gameplay-Simulation: {:.1}s Flug, {:.1}m Höhe, {:.1}m Weg; Gehen {:.1}m vs G-Klasse {:.1}m im selben Zeitraum",
            elapsed, altitude, arc, walk, car
        );
        assert!(
            arc > walk && arc < car,
            "Jetpack kurzer Ortswechsel zwischen Fuß und Fahrzeug"
        );
        let landed_fuel = game.pack(PlayerId::HOST).reserve_s;
        let jump_seq = game.p(PlayerId::HOST).motion.jump_seq;
        for _ in 0..30 {
            game.frame(PlayerId::HOST, true, true, false, 0.0);
        }
        assert!(game.p(PlayerId::HOST).motion.grounded);
        assert_eq!(
            game.p(PlayerId::HOST).motion.jump_seq,
            jump_seq,
            "Halten darf am Boden keinen neuen Sprung auslösen"
        );
        assert!(game.pack(PlayerId::HOST).reserve_s > landed_fuel);
        eq(game.get::<Ledger>().money, before);
    }

    #[test]
    fn menue_sitz_und_rejoin_stoppen_ohne_reserve_reset() {
        let mut host = Round::new(Role::Host);
        host.unlock();
        host.frame(PlayerId::GUEST, true, true, true, 1.0);
        for _ in 0..30 {
            host.frame(PlayerId::GUEST, true, true, false, 1.0);
        }
        let before = host.pack(PlayerId::GUEST).reserve_s;
        assert!(host.pack(PlayerId::GUEST).thrust > 0.0);

        // Menu-/Fokusverlust: selbst verspätetes Held(true) ignorieren.
        host.frame(PlayerId::GUEST, false, true, false, 0.0);
        assert_eq!(host.pack(PlayerId::GUEST).thrust, 0.0);
        eq(host.pack(PlayerId::GUEST).reserve_s, before);

        // Sitzübergang: kein Schub und keine Bodenerholung im Fahrzeug.
        host.app
            .world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .vehicle = Some(VehicleId(1));
        host.frame(PlayerId::GUEST, true, true, true, 1.0);
        assert_eq!(host.pack(PlayerId::GUEST).thrust, 0.0);
        eq(host.pack(PlayerId::GUEST).reserve_s, before);

        // Abmeldung und erneuter Beitritt (Host-Reserve bleibt dieselbe).
        {
            let mut players = host.app.world_mut().resource_mut::<Players>();
            let p = players.get_mut(PlayerId::GUEST).unwrap();
            p.vehicle = None;
            p.connected = false;
        }
        host.tick();
        eq(host.pack(PlayerId::GUEST).reserve_s, before);
        let spawn = PlayerPose {
            pos: DVec3::Z * host.radius,
            look: DVec3::X,
        };
        host.app
            .world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::GUEST, spawn);
        let mut guest = Round::new(Role::Guest);
        let states = Replication::encode_all(host.app.world());
        Replication::apply(guest.app.world_mut(), &states).unwrap();
        assert_eq!(guest.get::<Jetpacks>(), host.get::<Jetpacks>());
        eq(guest.pack(PlayerId::GUEST).reserve_s, before);
        assert_eq!(guest.pack(PlayerId::GUEST).thrust, 0.0);
        guest.frame(PlayerId::GUEST, true, true, true, 1.0);
        eq(guest.pack(PlayerId::GUEST).reserve_s, before);
    }
}
