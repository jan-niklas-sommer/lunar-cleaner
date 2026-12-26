//! E29: Headless-Abnahme von Ausrüstung, gemeinsamem Konto und Fortschritt.
//! Echte Kauf-/Eis-/Abrechnungssysteme, ohne Rendering oder Netzwerktransport.

use super::*;
use crate::{
    economy::ledger::LedgerPlugin,
    planet::{
        ice::{IcePlugin, IceWorld},
        patch::CELL_M,
    },
    session::{Replication, TickHits, TickThaw},
    tools::breath,
};
use bevy::math::DVec2;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-8 * b.abs().max(1.0), "{a} statt {b}");
}

fn values() -> Balancing {
    Balancing::parse(include_str!("../assets/balancing.toml")).unwrap()
}

/// Dieselben Fachsysteme und SimSets wie in der Host-Runde; die Tests
/// füllen nur die Eingangsressourcen, die der normale Tickbeginn liefert.
struct Harness(App);

impl Harness {
    fn new() -> Self {
        let values = values();
        let grid = PlanetGrid::new(f64::from(values.welt.radius_m), values.welt.hex_ziel_m2);
        let ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        let radius = grid.radius();
        let mut app = App::new();
        app.insert_resource(values)
            .insert_resource(grid)
            .insert_resource(ice)
            .init_resource::<TickActions>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_schedule(RoundSetup)
            .replicate::<Inventory>("bestand")
            .replicate::<Players>("spieler")
            .add_plugins((LedgerPlugin, IcePlugin))
            .add_systems(RoundSetup, setup_round)
            .add_systems(FixedUpdate, apply_tool_actions.in_set(SimSet::Systems))
            .configure_sets(
                FixedUpdate,
                (SimSet::Systems, SimSet::Thaw, SimSet::Ledger).chain(),
            );

        let world = app.world_mut();
        world.run_schedule(RoundSetup);
        let mut players = world.resource_mut::<Players>();
        for (player, direction) in [(PlayerId::HOST, DVec3::Y), (PlayerId::GUEST, DVec3::Z)] {
            players.join(
                player,
                PlayerPose {
                    pos: direction * radius,
                    look: -direction,
                },
            );
        }
        Self(app)
    }

    fn world(&self) -> &World {
        self.0.world()
    }

    fn tick(&mut self, actions: Vec<Action>, hits: Vec<SurfaceHit>, thaw: Vec<ThawDelta>) {
        let world = self.0.world_mut();
        world.resource_mut::<TickActions>().0 = actions;
        world.resource_mut::<TickHits>().0 = hits;
        world.resource_mut::<TickThaw>().0 = thaw;
        world.run_schedule(FixedUpdate);
    }

    fn buy(&mut self, actions: Vec<Action>) {
        self.tick(actions, Vec::new(), Vec::new());
    }

    fn money(&self) -> f64 {
        self.world().resource::<Ledger>().money
    }

    fn equipped(&self, player: PlayerId) -> &str {
        &self.world().resource::<Players>().get(player).unwrap().tool
    }

    fn owns(&self, key: &str) -> bool {
        self.world().resource::<Inventory>().tools.contains(key)
    }
}

fn buy(player: PlayerId, seq: u32, key: &str) -> Action {
    Action {
        player,
        seq,
        kind: ActionKind::Buy {
            item: ItemKey {
                category: Category::Werkzeug,
                key: key.to_owned(),
            },
            at: DVec3::Y,
        },
    }
}

fn select(player: PlayerId, seq: u32, key: &str) -> Action {
    Action {
        player,
        seq,
        kind: ActionKind::SelectTool(key.to_owned()),
    }
}

fn breath_hit(center: DVec3, settings: &ToolSettings, player: PlayerId) -> SurfaceHit {
    SurfaceHit {
        cause: Cause::Player(player),
        shape: HitShape::Disc {
            center,
            radius_m: breath::pulse_radius_m(settings) + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
        },
        thermal: None,
        max_area_m2: Some(breath::pulse_area_m2(settings)),
    }
}

#[test]
fn erster_kauf_aus_echten_atemtreffern_und_gemeinsamer_bestand() {
    let mut game = Harness::new();
    let values = values();
    let breath = &values.werkzeuge["atem"];
    let price = values.werkzeuge["feuerstock"].preis;
    assert!(game.owns("atem"));
    near(game.money(), values.wirtschaft.startgeld - breath.preis);
    assert_eq!(game.equipped(PlayerId::HOST), "atem");
    assert_eq!(game.equipped(PlayerId::GUEST), "atem");

    game.buy(vec![buy(PlayerId::HOST, 1, "feuerstock")]);
    assert!(!game.owns("feuerstock"));
    near(game.money(), 0.0);

    // Standard-Balancing und frisches, nicht überlappendes Eis im Startfeld.
    let pulses =
        (price / (breath::pulse_area_m2(breath) * values.wirtschaft.geld_pro_m2)).round() as usize;
    assert_eq!(pulses, 30);
    let spacing = 2.0 * (breath::pulse_radius_m(breath) + CELL_M);
    for i in 0..pulses {
        let center = game
            .world()
            .resource::<PlanetGrid>()
            .from_local(HexId(0), DVec2::new(i as f64 * spacing, 0.0));
        let player = if i % 2 == 0 {
            PlayerId::HOST
        } else {
            PlayerId::GUEST
        };
        game.tick(
            Vec::new(),
            vec![breath_hit(center, breath, player)],
            Vec::new(),
        );
    }
    near(game.money(), price);
    near(game.world().resource::<IceWorld>().total_thawed_m2(), 0.30);

    game.buy(vec![
        buy(PlayerId::HOST, 2, "feuerstock"),
        buy(PlayerId::GUEST, 1, "feuerstock"),
        buy(PlayerId::HOST, 2, "feuerstock"),
    ]);
    near(game.money(), 0.0);
    assert!(game.owns("feuerstock"));
    assert_eq!(game.equipped(PlayerId::HOST), "feuerstock");
    assert_eq!(game.equipped(PlayerId::GUEST), "feuerstock");

    game.buy(vec![
        select(PlayerId::HOST, 3, "atem"),
        select(PlayerId::GUEST, 2, "plasmawerfer"),
    ]);
    assert_eq!(game.equipped(PlayerId::HOST), "atem");
    assert_eq!(game.equipped(PlayerId::GUEST), "feuerstock");
    assert!(!game.owns("plasmawerfer"));
}

#[test]
fn ueberlappende_treffer_buchen_keine_flaeche_doppelt() {
    let mut solo = Harness::new();
    let mut duo = Harness::new();
    let values = values();
    let breath = &values.werkzeuge["atem"];
    let dir = duo.world().resource::<PlanetGrid>().center(HexId(0));
    // Gleiche Treffergeometrie (ohne Impulslimit): gesamter Kreis ist nach
    // dem ersten Treffer frei, zweiter Treffer erzeugt keine neue Fläche.
    let mut hit = breath_hit(dir, breath, PlayerId::HOST);
    hit.max_area_m2 = None;
    let guest = SurfaceHit {
        cause: Cause::Player(PlayerId::GUEST),
        ..hit
    };
    solo.tick(Vec::new(), vec![hit], Vec::new());
    duo.tick(Vec::new(), vec![hit, guest], Vec::new());
    assert!(solo.money() > 0.0);
    near(solo.money(), duo.money());
    near(
        duo.money(),
        duo.world().resource::<IceWorld>().total_thawed_m2() * values.wirtschaft.geld_pro_m2,
    );
    let before = duo.money();
    duo.tick(Vec::new(), vec![hit, guest], Vec::new());
    near(duo.money(), before);
}

/// Modell der frisch freigelegten Fläche; der echte Ledger verarbeitet alle
/// Deltas inkl. automatisch vergüteter Restfläche und steigender Boni.
/// Kein Test von Echtzeitsteuerung, Fahrzeugen oder tatsächlichen Trefferquoten.
struct FreshFields {
    areas: Vec<f64>,
    field: usize,
    free: f64,
    threshold: f64,
}

impl FreshFields {
    fn new(game: &Harness, values: &Balancing) -> Self {
        let grid = game.world().resource::<PlanetGrid>();
        Self {
            areas: grid.ids().map(|h| grid.area_m2(h)).collect(),
            field: 0,
            free: 0.0,
            threshold: values.welt.abschluss_prozent / 100.0,
        }
    }

    fn thaw(&mut self, mut m2: f64) -> Vec<ThawDelta> {
        let mut deltas = Vec::new();
        while m2 > 1e-9 {
            let area = self.areas[self.field];
            let finish = area * self.threshold;
            let missing = finish - self.free;
            let done = m2 >= missing;
            let direct = m2.min(missing);
            self.free += direct;
            m2 -= direct;
            deltas.push(ThawDelta {
                hex: HexId(self.field as u32),
                cause: Cause::Player(PlayerId::HOST),
                direct_m2: direct,
                auto_m2: if done { area - finish } else { 0.0 },
                completed: done,
                hex_thawed_m2: if done { area } else { self.free },
            });
            if done {
                self.field += 1;
                self.free = 0.0;
            }
        }
        deltas
    }
}

#[test]
fn auftragsduplikat_und_getrennter_spieler_sind_keine_kaufberechtigung() {
    let mut game = Harness::new();
    let values = values();
    let mut fields = FreshFields::new(&game, &values);
    game.tick(Vec::new(), Vec::new(), fields.thaw(30.0));
    let before = game.money();

    // Derselbe Auftrag mit zwei verschiedenen, bezahlbaren Artikeln.
    game.buy(vec![
        buy(PlayerId::HOST, 9, "feuerstock"),
        buy(PlayerId::HOST, 9, "feuerzeug"),
    ]);
    assert!(game.owns("feuerstock"));
    assert!(!game.owns("feuerzeug"));
    near(game.money(), before - values.werkzeuge["feuerstock"].preis);

    let before = game.money();
    game.0
        .world_mut()
        .resource_mut::<Players>()
        .get_mut(PlayerId::GUEST)
        .unwrap()
        .connected = false;
    game.buy(vec![
        buy(PlayerId::GUEST, 1, "feuerzeug"),
        select(PlayerId::GUEST, 2, "feuerstock"),
        buy(PlayerId(42), 1, "feuerzeug"),
    ]);
    assert!(!game.owns("feuerzeug"));
    near(game.money(), before);
    assert_eq!(game.equipped(PlayerId::GUEST), "atem");
}

#[test]
fn ausbaupfad_alle_14_werkzeuge_aus_regulaeren_einnahmen() {
    let mut game = Harness::new();
    let values = values();
    let tools = catalog::items(&values, Category::Werkzeug);
    assert_eq!(tools.len(), 14);
    assert_eq!(tools[0].key, "atem");

    let mut fields = FreshFields::new(&game, &values);
    let initial = game.money();
    let mut spent = 0.0;
    let mut seconds = 0.0;

    // Zwei Spieler, je 50 % effektive Nennleistung als bewusst vorsichtiges
    // Rechenmodell. Keine Entwicklerhilfe und keine Guthaben-Injektion.
    // Impuls/Geschoss: je konfiguriertes Intervall, sonst Sekundentakt.
    for (i, pair) in tools.windows(2).enumerate() {
        let prev = &pair[0].key;
        let next = &pair[1];
        let tool = &values.werkzeuge[prev];
        let rate = if let Some(projectile) = &tool.projektil {
            values.projektile[projectile].flaeche_m2 / tool.intervall_s.unwrap()
        } else {
            tool.m2_pro_s.unwrap()
        };
        let duration = tool.intervall_s.unwrap_or(1.0);
        let fresh_per_cycle = rate * duration * 2.0 * 0.5;
        let price = catalog::price(&values, next).unwrap();
        let shortfall = (price - game.money()).max(0.0);
        let cycles = (shortfall / (fresh_per_cycle * values.wirtschaft.geld_pro_m2)).ceil();
        if cycles > 0.0 {
            seconds += cycles * duration;
            game.tick(
                Vec::new(),
                Vec::new(),
                fields.thaw(cycles * fresh_per_cycle),
            );
        }
        assert!(
            game.money() + 1e-8 >= price,
            "{}: {}",
            next.key,
            game.money()
        );
        let before = game.money();
        let seq = i as u32 + 1;
        game.buy(vec![
            buy(PlayerId::HOST, seq, &next.key),
            buy(PlayerId::GUEST, seq, &next.key),
        ]);
        assert!(game.owns(&next.key), "Kauf fehlgeschlagen: {}", next.key);
        near(game.money(), before - price);
        spent += price;
        assert_eq!(game.equipped(PlayerId::HOST), next.key.as_str());
        assert_eq!(game.equipped(PlayerId::GUEST), next.key.as_str());
        println!(
            "{:22} | Preis {:9.2} | Modellzeit kumulativ {:7.1}s | Felder {}",
            next.key, price, seconds, fields.field
        );
    }

    let ledger = game.world().resource::<Ledger>();
    assert_eq!(game.world().resource::<Inventory>().tools.len(), 14);
    assert!(ledger.completed > 0, "Feldbonus muss im Modell vorkommen");
    assert_eq!(ledger.completed as usize, fields.field);
    let last_bonus = values.wirtschaft.bonus_grundwert
        + f64::from(ledger.completed - 1) * values.wirtschaft.bonus_anstieg;
    near(ledger.last_bonus.unwrap().1, last_bonus);
    near(ledger.money, initial + ledger.earned - spent);
    assert!(seconds.is_finite() && seconds > 0.0);
    println!(
        "Gesamtkosten ohne Atem: {spent:.2}; Zeitmodell: {seconds:.1}s; Guthaben: {:.2}",
        ledger.money
    );

    // Beide können unabhängig auswählen. Übertragung der realen registrierten
    // Zustände an eine neue Welt (Snapshot/Rejoin-Replikat).
    game.buy(vec![select(PlayerId::HOST, 100, "atem")]);
    assert_eq!(game.equipped(PlayerId::HOST), "atem");
    assert_eq!(game.equipped(PlayerId::GUEST), "plasmawerfer");
    let snapshot = Replication::encode_all(game.world());
    let mut guest = Harness::new();
    Replication::apply(guest.0.world_mut(), &snapshot).unwrap();
    near(guest.money(), game.money());
    assert_eq!(
        guest.world().resource::<Inventory>().tools,
        game.world().resource::<Inventory>().tools
    );
    assert_eq!(guest.equipped(PlayerId::HOST), "atem");
    assert_eq!(guest.equipped(PlayerId::GUEST), "plasmawerfer");
}
