//! Kopflose Abnahme des integrierten Fachsystempfads. Keine Render-/Fenster-
//! oder Netzwerkprozesse; dieselben Plugins, Actions und Zustandsblobs.
use crate::{
    automation::{AutomationPlugins, drivers::Helpers, robots::Robots},
    balancing::{Balancing, catalog},
    economy::{EconomyPlugins, ledger::Ledger},
    game::GamePlugins,
    input::InputPlugin,
    net::systems::StateSender,
    planet::{
        grid::PlanetGrid,
        ice::{IcePlugin, IceWorld},
    },
    planet_map::PlanetMapPlugin,
    projectiles::ProjectilesPlugin,
    session::{
        GameState, Inbox, Players, Replication, Role, SessionPlugin, SimSet, TickHits, TickThaw,
        begin_session, types::*,
    },
    shop::ShopPlugin,
    supply::{
        SupplyPlugins,
        gas::GasNetwork,
        placement::{Buildings, surface_distance},
        solar::PowerNetwork,
    },
    vehicles::{
        VehiclePlugins,
        fleet::{Driver, Fleet, VehicleKind},
    },
    victory::{Victory, VictoryPlugin},
};
use bevy::{math::DVec3, prelude::*, state::app::StatesPlugin};
use std::time::Duration;

#[derive(Resource, Default)]
struct FixtureHits(Vec<SurfaceHit>);
fn inject_fixture_pose(actions: Res<crate::session::TickActions>, mut players: ResMut<Players>) {
    // Teleports gehören nur zur Abnahme-Fixture, nicht zum Netzwerkcode.
    for a in &actions.0 {
        if let ActionKind::Pose(pose) = a.kind
            && let Some(p) = players.get_mut(a.player)
        {
            if p.vehicle.is_none() {
                p.pose.pos = pose.pos;
            }
            p.pose.look = pose.look;
        }
    }
}
fn inject_fixture_hits(mut pending: ResMut<FixtureHits>, mut hits: ResMut<TickHits>) {
    hits.0.append(&mut pending.0);
}

struct Round {
    app: App,
    seq: [u32; 2],
}
impl Round {
    fn new(b: Balancing, role: Role) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            // CPU-Assets genügen für die Startup-Systeme der echten Plugins.
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Font>>()
            .add_plugins((InputPlugin, SessionPlugin))
            .add_plugins((
                IcePlugin,
                EconomyPlugins,
                ProjectilesPlugin,
                ShopPlugin,
                PlanetMapPlugin,
                VictoryPlugin,
                SupplyPlugins,
                VehiclePlugins,
                AutomationPlugins,
                GamePlugins,
            ))
            .init_resource::<FixtureHits>()
            .add_systems(
                FixedUpdate,
                inject_fixture_pose
                    .in_set(SimSet::Input)
                    .after(crate::session::begin_tick),
            )
            .add_systems(FixedUpdate, inject_fixture_hits.in_set(SimSet::Tools));
        app.finish();
        app.cleanup();
        app.world_mut().run_schedule(Startup);
        begin_session(
            app.world_mut(),
            role,
            if role == Role::Guest {
                PlayerId::GUEST
            } else {
                PlayerId::HOST
            },
            b,
            42,
        );
        // Zustandswechsel ohne visuelle OnEnter-/Update-Systeme.
        app.world_mut()
            .insert_resource(State::new(GameState::Playing));
        Self { app, seq: [0; 2] }
    }
    fn world(&self) -> &World {
        self.app.world()
    }
    fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }
    fn r<T: Resource>(&self) -> &T {
        self.world().resource::<T>()
    }
    fn m<T: Resource<Mutability = bevy::ecs::component::Mutable>>(&mut self) -> Mut<'_, T> {
        self.world_mut().resource_mut::<T>()
    }
    fn tick(&mut self) {
        self.m::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 30.0));
        self.world_mut().run_schedule(FixedUpdate);
    }
    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.tick()
        }
    }
    fn send(&mut self, player: PlayerId, kind: ActionKind) -> Action {
        self.seq[player.0 as usize] += 1;
        let action = Action {
            player,
            seq: self.seq[player.0 as usize],
            kind,
        };
        self.m::<Inbox>().0.push(action.clone());
        action
    }
    fn pose(&mut self, player: PlayerId, pos: DVec3) {
        self.send(player, ActionKind::Pose(pose(pos)));
    }
    fn buy(&mut self, player: PlayerId, category: Category, key: &str, at: DVec3) -> Action {
        self.send(
            player,
            ActionKind::Buy {
                item: ItemKey {
                    category,
                    key: key.into(),
                },
                at,
            },
        )
    }
    fn place(&mut self, player: PlayerId, kind: BuildKind, at: DVec3) -> Action {
        self.send(
            player,
            ActionKind::Place {
                kind,
                at,
                heading: at.normalize().any_orthonormal_vector(),
            },
        )
    }
    fn vehicle(&self, kind: VehicleKind) -> VehicleId {
        self.r::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == kind)
            .expect("Fahrzeug fehlt")
            .id
    }
    fn building(&self, kind: fn(&BuildKind) -> bool) -> BuildingId {
        self.r::<Buildings>()
            .all
            .values()
            .find(|b| kind(&b.kind))
            .expect("Bau fehlt")
            .id
    }
    fn replay_snapshot(&mut self, states: &[StateBlob], ice: &[u8]) {
        self.world_mut()
            .resource_scope(|w, mut i: Mut<IceWorld>| i.decode(w.resource::<PlanetGrid>(), ice))
            .unwrap();
        Replication::apply(self.world_mut(), states).unwrap();
    }
    fn replay_tick(&mut self, host: &Round, sender: &mut StateSender) {
        self.world_mut()
            .resource_scope(|w, mut ice: Mut<IceWorld>| {
                ice.replay(
                    w.resource::<PlanetGrid>(),
                    &host.r::<TickHits>().0,
                    &host.r::<TickThaw>().0,
                );
            });
        let delta = WorldDelta {
            seq: 0,
            hits: host.r::<TickHits>().0.clone(),
            thaw: host.r::<TickThaw>().0.clone(),
            states: sender.changes(host.world()),
        };
        // Derselbe Codec wie im Transport, nicht bloß ein lokaler Clone des Zustands.
        let delta: WorldDelta =
            postcard::from_bytes(&postcard::to_stdvec(&delta).unwrap()).unwrap();
        Replication::apply(self.world_mut(), &delta.states).unwrap();
    }
}
fn pose(pos: DVec3) -> PlayerPose {
    let up = pos.normalize();
    PlayerPose {
        pos,
        look: up.any_orthonormal_vector(),
    }
}
fn offset(pos: DVec3, m: f64) -> DVec3 {
    let radius = pos.length();
    let up = pos / radius;
    let (sin, cos) = (m / radius).sin_cos();
    (up * cos + up.any_orthonormal_vector() * sin).normalize() * radius
}
fn nearly(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-6 * a.abs().max(b.abs()).max(1.0),
        "{a} != {b}"
    );
}
fn fixture_values() -> Balancing {
    let mut b = Balancing::load();
    // Kleinere echte Welt mit identischen Maschinenwerten; nur die wirtschaftliche
    // Wartezeit wird übersprungen (Werkzeugökonomie hat eigene Tests).
    b.welt.radius_m = 100.0;
    b.welt.hex_ziel_m2 = 800.0;
    b.welt.gasfeld_chance_pro_hex = 0.0;
    b.wirtschaft.startgeld = 1_000_000.0;
    b
}
fn equal_state(a: &Round, b: &Round) {
    assert_eq!(
        Replication::encode_all(a.world()),
        Replication::encode_all(b.world())
    );
    assert_eq!(a.r::<IceWorld>().encode(), b.r::<IceWorld>().encode());
}

#[test]
fn team_kauft_baut_arbeitet_und_repliziert_maschinen() {
    let b = fixture_values();
    let mut host = Round::new(b.clone(), Role::Host);
    let at = host
        .r::<GasNetwork>()
        .fields
        .iter()
        .find(|f| f.revealed)
        .unwrap()
        .pos;
    let other = -at;
    host.m::<Players>().join(PlayerId::GUEST, pose(other));
    host.pose(PlayerId::HOST, at);
    host.tick();
    let initial = host.r::<Ledger>().money;
    let mut price = 0.0;
    // Unabhängige Werkzeugwahl, gemeinsam nur einmal bezahlt.
    host.buy(PlayerId::HOST, Category::Werkzeug, "feuerstock", at);
    host.buy(PlayerId::GUEST, Category::Werkzeug, "feuerstock", other);
    host.buy(PlayerId::GUEST, Category::Werkzeug, "feuerzeug", other);
    price += b.werkzeuge["feuerstock"].preis + b.werkzeuge["feuerzeug"].preis;
    host.tick();
    assert_eq!(
        host.r::<Players>().get(PlayerId::HOST).unwrap().tool,
        "feuerstock"
    );
    assert_eq!(
        host.r::<Players>().get(PlayerId::GUEST).unwrap().tool,
        "feuerzeug"
    );
    // Jede Fahrzeugrolle und die drei Automatisierungsartikel einmal kaufen.
    // Unimog zuerst nahe dem Gas, Raumschiff zuerst nahe dem geplanten Speicher.
    for (category, key, player, pos) in [
        (Category::Fahrzeug, "unimog", PlayerId::HOST, at),
        (Category::Fahrzeug, "raumschiff", PlayerId::GUEST, other),
        (Category::Fahrzeug, "g_klasse", PlayerId::HOST, at),
        (Category::Fahrzeug, "cessna", PlayerId::GUEST, other),
        (Category::Fahrzeug, "hovercraft", PlayerId::HOST, at),
        (Category::Roboter, "kleiner_roboter", PlayerId::HOST, at),
        (Category::Roboter, "grosser_roboter", PlayerId::GUEST, other),
        (Category::Helfer, "fahrzeughelfer", PlayerId::GUEST, other),
    ] {
        let act = host.buy(player, category, key, pos);
        price += catalog::price(
            &b,
            &ItemKey {
                category,
                key: key.into(),
            },
        )
        .unwrap();
        // Doppelt empfangener Einzelauftrag darf nie nochmals abbuchen.
        host.m::<Inbox>().0.push(act);
        host.tick();
    }
    assert_eq!(host.r::<Fleet>().all.len(), 5);
    assert_eq!(host.r::<Robots>().all.len(), 2);
    assert_eq!(host.r::<Helpers>().owned, 1);
    nearly(host.r::<Ledger>().money, initial - price);

    let gas_id = host.r::<GasNetwork>().fields[0].id;
    let act = host.place(
        PlayerId::HOST,
        BuildKind::Gasanschluss { field: gas_id },
        at,
    );
    host.m::<Inbox>().0.push(act);
    host.place(PlayerId::GUEST, BuildKind::Speicher, other);
    host.tick();
    price += b.versorgung.gasanschluss_preis + b.versorgung.speicher_preis;
    assert_eq!(host.r::<Buildings>().all.len(), 2);
    let tap = host.building(|k| matches!(k, BuildKind::Gasanschluss { .. }));
    let store = host.building(|k| matches!(k, BuildKind::Speicher));
    let pipeline = offset(at, 12.0);
    let solar = offset(other, 12.0);
    host.place(PlayerId::HOST, BuildKind::Pipeline { from: tap }, pipeline);
    host.place(
        PlayerId::GUEST,
        BuildKind::Solarzelle { speicher: store },
        solar,
    );
    host.tick();
    price += b.versorgung.pipeline_preis_pro_m * surface_distance(at, pipeline, at.length())
        + b.versorgung.solarzelle_preis;
    assert_eq!(host.r::<Buildings>().all.len(), 4);
    nearly(host.r::<Ledger>().money, initial - price);

    let truck = host.vehicle(VehicleKind::Unimog);
    let ship = host.vehicle(VehicleKind::Raumschiff);
    let car = host.vehicle(VehicleKind::GKlasse);
    let hover = host.vehicle(VehicleKind::Hovercraft);
    // Entleerter Vorrat ist eine Fixture; danach laden/tanken die echten Systeme.
    host.m::<Fleet>().all.get_mut(&truck).unwrap().energy = 0.0;
    host.m::<Fleet>().all.get_mut(&ship).unwrap().energy = 0.0;
    host.ticks(30);
    assert!(
        host.r::<Fleet>().all[&truck].energy > 0.0,
        "Gas erreicht den Unimog nicht"
    );
    assert!(
        host.r::<Fleet>().all[&ship].energy > 0.0,
        "Solar erreicht das Raumschiff nicht"
    );
    // Es wurde Energie geliefert oder ein Rest liegt im Speicher.
    let network = host.r::<PowerNetwork>();
    assert!(
        network.delivered_kwh.values().any(|&a| a > 0.0)
            || network.stored_kwh.values().any(|&a| a > 0.0)
    );

    // Ein voller Tank als Fixture isoliert die anschließende Routenabnahme vom Nachfüllen.
    host.m::<Fleet>().all.get_mut(&truck).unwrap().energy = b.fahrzeuge["unimog"].tank_l.unwrap();
    let hhex = host.r::<PlanetGrid>().hex_at(at);
    let ghex = host.r::<PlanetGrid>().hex_at(other);
    let robots: Vec<_> = host.r::<Robots>().all.keys().copied().collect();
    host.send(
        PlayerId::HOST,
        ActionKind::AssignRobot {
            robot: robots[0],
            hex: Some(hhex),
        },
    );
    host.send(
        PlayerId::GUEST,
        ActionKind::AssignRobot {
            robot: robots[1],
            hex: Some(ghex),
        },
    );
    host.send(
        PlayerId::HOST,
        ActionKind::AssignDriver {
            vehicle: car,
            hex: Some(hhex),
        },
    );
    host.tick();
    assert!(
        host.r::<Helpers>().assigned.is_empty(),
        "Transportfahrzeug darf kein Helferziel sein"
    );
    assert_eq!(host.r::<Robots>().all[&robots[0]].hex, Some(hhex));
    assert_eq!(host.r::<Robots>().all[&robots[1]].hex, Some(ghex));
    // Erst leere Bestellung am Fahrersitz, dann das freie Arbeitsfahrzeug.
    let hover_pos = host.r::<Fleet>().all[&hover].pos;
    // Hovercraft origin floats above the ice. The fixture puts feet beside it
    // on actual ground, never at the unsupported vehicle's origin.
    let radius = host.r::<PlanetGrid>().radius();
    host.pose(PlayerId::HOST, hover_pos.normalize() * radius);
    host.tick();
    host.send(PlayerId::HOST, ActionKind::EnterVehicle(hover));
    host.tick();
    assert_eq!(
        host.r::<Fleet>().all[&hover].driver,
        Some(Driver::Player(PlayerId::HOST))
    );
    let seated_hex = host
        .r::<PlanetGrid>()
        .hex_at(host.r::<Players>().get(PlayerId::HOST).unwrap().pose.pos);
    host.send(
        PlayerId::HOST,
        ActionKind::AssignDriver {
            vehicle: hover,
            hex: Some(seated_hex),
        },
    );
    host.tick();
    assert!(
        host.r::<Helpers>().assigned.is_empty(),
        "besetzter Fahrersitz wurde überschrieben"
    );
    host.send(PlayerId::HOST, ActionKind::ExitVehicle);
    host.tick();
    host.pose(PlayerId::HOST, at);
    host.tick();
    host.send(
        PlayerId::HOST,
        ActionKind::AssignDriver {
            vehicle: truck,
            hex: Some(hhex),
        },
    );
    host.tick();
    assert_eq!(host.r::<Helpers>().assigned.get(&truck), Some(&hhex));
    assert_eq!(host.r::<Fleet>().all[&truck].driver, Some(Driver::Helper));
    // Zweite Maschine kann den einzigen Helfer nicht auch bekommen.
    host.send(
        PlayerId::GUEST,
        ActionKind::AssignDriver {
            vehicle: ship,
            hex: Some(ghex),
        },
    );
    host.tick();
    assert_eq!(host.r::<Helpers>().assigned.len(), 1);

    // Reconnect mit laufenden Aufträgen: echte Raumsnapshotdaten inkl. Eis und
    // aller replizierten Ressourcen serialisieren und auf ein frisches Gast-App anwenden.
    let mut sender = StateSender::default();
    let snapshot = GameSnapshot {
        protocol: crate::session::PROTOCOL,
        seq: 1,
        you: PlayerId::GUEST,
        balancing: b.clone(),
        ice: host.r::<IceWorld>().encode(),
        states: sender.snapshot(host.world()),
    };
    let snapshot: GameSnapshot =
        postcard::from_bytes(&postcard::to_stdvec(&snapshot).unwrap()).unwrap();
    let mut guest = Round::new(snapshot.balancing, Role::Guest);
    guest.replay_snapshot(&snapshot.states, &snapshot.ice);
    equal_state(&host, &guest);
    let money_before = host.r::<Ledger>().money;
    let mut robot_hit = false;
    let mut helper_moved = false;
    let mut helper_hit = false;
    let mut last_pos = host.r::<Fleet>().all[&truck].pos;
    for _ in 0..900 {
        host.tick();
        robot_hit |= host
            .r::<TickThaw>()
            .0
            .iter()
            .any(|d| matches!(d.cause, Cause::Robot(_)) && d.direct_m2 > 0.0);
        helper_hit |= host
            .r::<TickThaw>()
            .0
            .iter()
            .any(|d| d.cause == Cause::Vehicle(truck) && d.direct_m2 > 0.0);
        let pos = host.r::<Fleet>().all[&truck].pos;
        helper_moved |= pos.distance(last_pos) > 0.00001;
        last_pos = pos;
        guest.replay_tick(&host, &mut sender);
        if robot_hit && helper_moved && helper_hit {
            break;
        }
    }
    assert!(robot_hit, "kein Roboter hat eine neue Fläche freigelegt");
    assert!(helper_moved, "Helfer bewegt den Unimog nicht");
    assert!(helper_hit, "Helfer nutzt den Brenner nicht auf neuem Eis");
    assert!(host.r::<Ledger>().money > money_before);
    // Positionszustände sind auf 15 Hz gedrosselt; ohne weitere Hostsimulation
    // ausstehende gemeldete Werte auch auf dem Gast anwenden.
    let pending = sender.changes(host.world());
    Replication::apply(guest.world_mut(), &pending).unwrap();
    equal_state(&host, &guest);

    // Fehlende Versorgung: Position außerhalb des Gasnetzes als Fixture.
    // Der Auftrag bleibt reserviert, die Maschine pausiert ohne Gas.
    {
        let mut fleet = host.m::<Fleet>();
        let v = fleet.all.get_mut(&truck).unwrap();
        v.energy = 0.0;
        v.pos = other;
        v.last_pos = other;
        v.forward = other.normalize().any_orthonormal_vector();
        v.speed = 0.0;
        v.intent = DriveIntent::default();
    }
    host.ticks(3);
    assert!((host.r::<Fleet>().all[&truck].pos - other).length() < 1e-8);
    assert_eq!(host.r::<Fleet>().all[&truck].energy, 0.0);
    assert_eq!(host.r::<Fleet>().all[&truck].intent, DriveIntent::default());
    assert_eq!(host.r::<Fleet>().all[&truck].driver, Some(Driver::Helper));
    assert!(!host.r::<Fleet>().all[&truck].working);
    assert_eq!(host.r::<Helpers>().assigned.get(&truck), Some(&hhex));

    host.send(
        PlayerId::GUEST,
        ActionKind::AssignDriver {
            vehicle: truck,
            hex: None,
        },
    );
    host.send(
        PlayerId::HOST,
        ActionKind::AssignRobot {
            robot: robots[0],
            hex: None,
        },
    );
    host.tick();
    assert_eq!(host.r::<Fleet>().all[&truck].driver, None);
    assert_eq!(host.r::<Fleet>().all[&truck].intent, DriveIntent::default());
    assert!(host.r::<Helpers>().assigned.is_empty());
    assert_eq!(host.r::<Robots>().all[&robots[0]].hex, None);
}

#[test]
fn letzter_abschluss_eine_auszahlung_ein_sieg_in_beiden_welten() {
    let mut b = fixture_values();
    // Kleiner echter Planet für den letzten Abschluss, nicht der lange Spieltest.
    b.welt.radius_m = 5.0;
    b.welt.hex_ziel_m2 = 1000.0;
    b.wirtschaft.startgeld = b.werkzeuge["atem"].preis;
    let mut host = Round::new(b.clone(), Role::Host);
    let total = host.r::<PlanetGrid>().len() as u32;
    let centers: Vec<_> = host
        .r::<PlanetGrid>()
        .ids()
        .map(|id| host.r::<PlanetGrid>().center(id))
        .collect();
    let mut sender = StateSender::default();
    let initial = sender.snapshot(host.world());
    let mut guest = Round::new(b, Role::Guest);
    guest.replay_snapshot(&initial, &host.r::<IceWorld>().encode());
    let mut did_win = false;
    for (i, &center) in centers.iter().enumerate() {
        assert!(!host.r::<Victory>().won);
        host.m::<FixtureHits>().0.push(SurfaceHit {
            cause: Cause::Player(if i % 2 == 0 {
                PlayerId::HOST
            } else {
                PlayerId::GUEST
            }),
            shape: HitShape::Disc {
                center,
                radius_m: 5.0,
            },
            thermal: None,
            max_area_m2: None,
        });
        host.tick();
        guest.replay_tick(&host, &mut sender);
        if host.r::<Victory>().won {
            assert!(host.r::<TickThaw>().0.iter().any(|d| d.completed));
            did_win = true;
            break;
        }
        assert!(!guest.r::<Victory>().won);
    }
    assert!(
        did_win,
        "Testplanet bleibt nach allen Treffern unvollständig"
    );
    assert_eq!(host.r::<Ledger>().completed, total);
    assert_eq!(guest.r::<Ledger>().completed, total);
    assert!(guest.r::<Victory>().won);
    nearly(host.r::<Victory>().final_money, host.r::<Ledger>().money);
    nearly(
        guest.r::<Victory>().final_money,
        host.r::<Victory>().final_money,
    );
    let after = host.r::<Ledger>().money;
    // Wiederholung am schon freien Feld: keine zweite Zahlung.
    host.m::<FixtureHits>().0.push(SurfaceHit {
        cause: Cause::Player(PlayerId::GUEST),
        shape: HitShape::Disc {
            center: centers[0],
            radius_m: 5.0,
        },
        thermal: None,
        max_area_m2: None,
    });
    host.tick();
    guest.replay_tick(&host, &mut sender);
    assert!(host.r::<TickThaw>().0.is_empty());
    nearly(after, host.r::<Ledger>().money);
    nearly(after, guest.r::<Ledger>().money);
    let pending = sender.changes(host.world());
    Replication::apply(guest.world_mut(), &pending).unwrap();
    equal_state(&host, &guest);
}

#[test]
fn helfer_verlegt_raumschiff_im_flug_und_taut_nur_schwebend() {
    let mut b = fixture_values();
    b.welt.radius_m = 1_000.0;
    b.welt.hex_ziel_m2 = 20_000.0;
    let mut host = Round::new(b, Role::Host);
    let at = host.r::<Players>().get(PlayerId::HOST).unwrap().pose.pos;
    host.buy(PlayerId::HOST, Category::Fahrzeug, "raumschiff", at);
    host.buy(PlayerId::HOST, Category::Helfer, "fahrzeughelfer", at);
    host.tick();
    let ship = host.vehicle(VehicleKind::Raumschiff);
    let pos = host.r::<Fleet>().all[&ship].pos.normalize() * 1_000.;
    let target = offset(pos, 650.0);
    let hex = host.r::<PlanetGrid>().hex_at(target);
    let center = host.r::<PlanetGrid>().center(hex);
    // Auf die Fernstrecke ausgerichtete Maschine isoliert Flug-/Schwebeübergang.
    host.m::<Fleet>().all.get_mut(&ship).unwrap().forward =
        center.reject_from_normalized(pos.normalize()).normalize();
    host.m::<Players>().join(PlayerId::GUEST, pose(target));
    host.send(
        PlayerId::GUEST,
        ActionKind::AssignDriver {
            vehicle: ship,
            hex: Some(hex),
        },
    );
    host.tick();
    assert!(host.r::<Fleet>().all[&ship].intent.fly);
    let mut flight = false;
    let mut hover = false;
    let mut work = false;
    for _ in 0..1_800 {
        host.tick();
        let v = &host.r::<Fleet>().all[&ship];
        let thaw = host
            .r::<TickThaw>()
            .0
            .iter()
            .any(|d| d.cause == Cause::Vehicle(ship) && d.direct_m2 > 0.0);
        if v.flying || v.intent.fly {
            flight = true;
            assert!(!v.working && !thaw, "Auftauen im Flug");
        } else if flight {
            hover = true;
            if thaw {
                work = true;
                break;
            }
        }
    }
    assert!(flight, "Raumschiff hat Flugmodus nicht genutzt");
    assert!(
        hover,
        "Raumschiff ist nicht in den Schwebemodus zurückgekehrt"
    );
    assert!(
        work,
        "Fahrzeughelfer hat nach der Fernfahrt kein Eis aufgetaut"
    );
}
