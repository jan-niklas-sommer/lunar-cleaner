//! E13: echte lokale Host-/Gast-Verbindung mit den Spiellogiksystemen.
//! Keine Renderer oder GUI-Eingabe nötig, beide Bevy-Welten laufen im Testprozess.

use crate::{
    balancing::Balancing,
    economy::ledger::{Ledger, LedgerPlugin},
    game::round::RoundPlugin,
    input::InputPlugin,
    net::sync::{HostInfo, NetRequest, NetRequests, NetStatus, SyncPlugin},
    planet::{
        grid::PlanetGrid,
        ice::{IcePlugin, IceWorld},
        patch::{CELL_M, CELLS_PER_M2},
    },
    session::{types::*, *},
    tools::breath::BreathPlugin,
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
    state::app::StatesPlugin,
};
use std::time::{Duration, Instant};

/// Nur im Test: dieselbe Gasteingabe im selben Tick auch für den Host auslösen.
/// Der Gast schickt seine tatsächliche Action über den normalen WebSocket.
#[derive(Resource, Default)]
struct Mirror(bool);
fn mirror_guest(
    mut mirror: ResMut<Mirror>,
    mut actions: ResMut<TickActions>,
    mut players: ResMut<Players>,
) {
    let mut own = Vec::new();
    for a in &actions.0 {
        if !mirror.0 || a.player != PlayerId::GUEST {
            continue;
        }
        match a.kind {
            ActionKind::Pose(_) | ActionKind::UseTool { .. } => {
                let mut host = a.clone();
                host.player = PlayerId::HOST;
                own.push(host);
                if matches!(a.kind, ActionKind::UseTool { active: true, .. }) {
                    mirror.0 = false;
                }
            }
            _ => (),
        }
    }
    actions.0.extend(own);
    // Ausschließlich in diesem Testsystem werden Pose-Fixtures eingesetzt.
    // Die produktive Sitzungslogik nimmt keine Client-Positionen an.
    for a in &actions.0 {
        if let ActionKind::Pose(pose) = a.kind
            && let Some(p) = players.get_mut(a.player)
            && p.vehicle.is_none()
        {
            p.pose = pose;
        }
    }
}

/// Nur im Test: Vorzustand über normale geometrische Treffer herstellen, damit
/// eine Feldabnahme Minuten statt Stunden oder Tage dauert.
#[derive(Resource, Default)]
struct Fixture(Vec<SurfaceHit>);
fn fixture_hits(mut fixture: ResMut<Fixture>, mut hits: ResMut<TickHits>) {
    hits.0.append(&mut fixture.0);
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        SessionPlugin,
        InputPlugin,
        RoundPlugin,
        LedgerPlugin,
        IcePlugin,
        BreathPlugin,
        SyncPlugin,
    ));
    // E103 validates cross-resource snapshot/delta consistency even in
    // this minimal area-only fixture. Keep actual shared core invariants:
    // one unlocked starting tool and empty registered fleet. The omitted
    // shop UI and vehicle simulation do not need to be attached.
    app.replicate::<crate::shop::Inventory>("bestand")
        .replicate::<crate::vehicles::fleet::Fleet>("flotte")
        .add_systems(
            RoundSetup,
            |mut inventory: ResMut<crate::shop::Inventory>| {
                inventory.tools.insert("atem".into());
            },
        );
    // BreathPlugin nutzt diese Assets beim Eintritt in Playing; kein Renderer.
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Mirror>()
        .init_resource::<Fixture>()
        .add_systems(
            FixedUpdate,
            mirror_guest.in_set(SimSet::Input).after(begin_tick),
        )
        .add_systems(FixedUpdate, fixture_hits.in_set(SimSet::Tools));
    app.finish();
    app.cleanup();
    app
}

fn step(app: &mut App) {
    let world = app.world_mut();
    world.run_schedule(Update);
    world.run_schedule(StateTransition);
    if *world.resource::<State<GameState>>().get() == GameState::Playing {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / TICK_HZ));
        world.run_schedule(FixedUpdate);
    }
}
fn pair_step(host: &mut App, guest: &mut App) {
    step(host);
    step(guest);
    std::thread::sleep(Duration::from_millis(2));
}
fn wait_pair(
    host: &mut App,
    guest: &mut App,
    what: &str,
    mut done: impl FnMut(&App, &App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !done(host, guest) {
        assert!(
            Instant::now() < deadline,
            "Timeout {what}: Host {:?}, Gast {:?}",
            host.world().resource::<NetStatus>(),
            guest.world().resource::<NetStatus>()
        );
        pair_step(host, guest);
    }
}
fn net(app: &mut App, request: NetRequest) {
    app.world_mut()
        .resource_mut::<NetRequests>()
        .0
        .push(request);
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}
fn same_world(host: &App, guest: &App) -> bool {
    let h = host.world();
    let g = guest.world();
    if !g.contains_resource::<IceWorld>() {
        return false;
    }
    h.resource::<IceWorld>().encode() == g.resource::<IceWorld>().encode()
        && postcard::to_stdvec(h.resource::<Ledger>()).unwrap()
            == postcard::to_stdvec(g.resource::<Ledger>()).unwrap()
}
fn synchronize(host: &mut App, guest: &mut App) {
    wait_pair(host, guest, "Eis und Kontostand replizieren", same_world);
    let hi = host.world().resource::<IceWorld>();
    let gi = guest.world().resource::<IceWorld>();
    close(hi.total_thawed_m2(), gi.total_thawed_m2());
    assert_eq!(hi.completed_count(), gi.completed_count());
}
fn set_aim(app: &mut App, dir: DVec3, active: bool) {
    let world = app.world_mut();
    let radius = world.resource::<PlanetGrid>().radius();
    let eye = world.resource::<Balancing>().bewegung.augenhoehe_m;
    let mut out = world.resource_mut::<Outbox>();
    out.push(ActionKind::Pose(PlayerPose {
        pos: dir * radius,
        look: -dir,
    }));
    out.push(ActionKind::UseTool {
        active,
        from: dir * (radius + eye),
        aim: -dir,
    });
}
fn stop(host: &mut App, guest: &mut App, dir: DVec3) {
    set_aim(host, dir, false);
    set_aim(guest, dir, false);
    // Vollständiger Atem-Cooldown nach beiden Aktionen (Standardintervall 1 s).
    for _ in 0..45 {
        pair_step(host, guest);
    }
    assert!(
        !host
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap()
            .using_tool
    );
}
fn mirrored_breath(host: &mut App, guest: &mut App, target: DVec3) -> (SurfaceHit, Vec<ThawDelta>) {
    host.world_mut().resource_mut::<Mirror>().0 = true;
    set_aim(guest, target, true);
    wait_pair(host, guest, "simultaner Atemzug", |h, _| {
        h.world()
            .resource::<TickHits>()
            .0
            .iter()
            .any(|hit| hit.cause == Cause::Player(PlayerId::GUEST))
    });
    let hits = &host.world().resource::<TickHits>().0;
    assert_eq!(hits.len(), 2, "beide Atemzüge im selben Tick");
    let a = hits[0];
    let b = hits[1];
    assert_ne!(a.cause, b.cause);
    assert_eq!(a.shape, b.shape);
    assert_eq!(a.max_area_m2, b.max_area_m2);
    (a, host.world().resource::<TickThaw>().0.clone())
}

#[test]
fn erster_koop_feldabschluss_und_wiedereinstieg() {
    let mut host = app();
    let mut guest = app();
    net(&mut host, NetRequest::Host { port: 0 });
    // HandleRequests benutzt die echten Standardwerte, die unverändert auf der Platte
    // bleiben. Vor dem ersten Netzsnapshot verkleinern wir ausschließlich diese Runde.
    host.world_mut().run_schedule(Update);
    assert_eq!(*host.world().resource::<NetStatus>(), NetStatus::Waiting);
    let info = host.world().resource::<HostInfo>().clone();
    let address = format!("127.0.0.1:{}", info.port.unwrap());
    let code = info.code.unwrap();
    let mut values = Balancing::try_load().unwrap();
    values.welt.radius_m = 0.5;
    values.welt.hex_ziel_m2 = 0.25;
    values.validate().unwrap();
    begin_session(
        host.world_mut(),
        Role::Host,
        PlayerId::HOST,
        values.clone(),
        13,
    );
    net(
        &mut guest,
        NetRequest::Join {
            address: address.clone(),
            code: code.clone(),
        },
    );
    wait_pair(&mut host, &mut guest, "Beitritt mit Einladung", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Connected
            && *g.world().resource::<NetStatus>() == NetStatus::Connected
    });
    synchronize(&mut host, &mut guest);
    let grid = host.world().resource::<PlanetGrid>().clone();
    let a = HexId(0);
    let b = grid.neighbors(a)[0];
    let left = grid.from_local(a, DVec2::splat(CELL_M / 2.0));
    let right = grid.from_local(b, DVec2::splat(CELL_M / 2.0));

    // Regulärer erster Atemzug: Host-Outbox -> Zielstrahl -> E08 -> E06 -> E07 -> Delta.
    let before = host.world().resource::<Ledger>().money;
    set_aim(&mut host, right, true);
    step(&mut host);
    assert_eq!(
        host.world().resource::<TickHits>().0[0].cause,
        Cause::Player(PlayerId::HOST)
    );
    let area = host.world().resource::<IceWorld>().thawed_m2(b);
    assert!(area > 0.0 && !host.world().resource::<IceWorld>().is_ice(&grid, right));
    close(
        host.world().resource::<Ledger>().money - before,
        area * values.wirtschaft.geld_pro_m2,
    );
    synchronize(&mut host, &mut guest);
    assert!(!guest.world().resource::<IceWorld>().is_ice(&grid, right));
    stop(&mut host, &mut guest, right);

    // Beide treffen exakt dieselbe Stelle. Ohne Leistungsgrenze ist die Rastermaske
    // ein unabhängiger Vergleich für die geometrische Vereinigungsfläche.
    let before = host.world().resource::<Ledger>().money;
    let (mut cap_hit, deltas) = mirrored_breath(&mut host, &mut guest, left);
    cap_hit.max_area_m2 = None;
    let mut reference = IceWorld::new(&grid, 98.0);
    reference.apply(&grid, &[cap_hit]);
    let expected = reference.thawed_m2(a);
    assert!(expected > 0.0 && expected < grid.area_m2(a));
    let gained = host.world().resource::<IceWorld>().thawed_m2(a);
    let paid = deltas.iter().map(|d| d.direct_m2).sum::<f64>();
    close(gained, expected);
    close(paid, gained);
    close(
        host.world().resource::<Ledger>().money - before,
        gained * values.wirtschaft.geld_pro_m2,
    );
    stop(&mut host, &mut guest, left);
    let before = host.world().resource::<Ledger>().money;
    let (_, repeat) = mirrored_breath(&mut host, &mut guest, left);
    assert!(
        repeat.is_empty(),
        "freier Hauchfleck darf nicht erneut abgerechnet werden"
    );
    close(host.world().resource::<Ledger>().money, before);
    stop(&mut host, &mut guest, left);
    synchronize(&mut host, &mut guest);

    // Echter Vorzustand knapp unter 98 %, sämtliche Vorbereitung über dieselben
    // SimSet::Tools/Thaw/Ledger-Systeme, keine manipulierten Abschlusszähler.
    let finish = grid.from_local(a, DVec2::new(4.5 * CELL_M, CELL_M / 2.0));
    let ice = host.world().resource::<IceWorld>();
    let target = (grid.area_m2(a) * 0.98 * CELLS_PER_M2).floor() as usize - 10;
    let current = (ice.thawed_m2(a) * CELLS_PER_M2).round() as usize;
    let mut points = ice.remaining_ice(&grid, a, CELL_M);
    points.sort_by(|x, y| x.dot(finish).total_cmp(&y.dot(finish)));
    let prep: Vec<_> = points
        .into_iter()
        .take(target - current)
        .map(|p| SurfaceHit {
            cause: Cause::Dev,
            shape: HitShape::Disc {
                center: p,
                radius_m: CELL_M * 0.2,
            },
            thermal: None,
            max_area_m2: Some(1.0 / CELLS_PER_M2),
        })
        .collect();
    host.world_mut().resource_mut::<Fixture>().0 = prep;
    step(&mut host);
    let ice = host.world().resource::<IceWorld>();
    assert!(
        ice.progress(a) >= 0.90 && ice.progress(a) < 0.98,
        "Vorzustand {}",
        ice.progress(a)
    );
    assert!(!ice.is_complete(a));
    assert!(!ice.is_complete(b));
    let a_before = ice.thawed_m2(a);
    let b_before = ice.thawed_m2(b);
    let money_before = host.world().resource::<Ledger>().money;
    let bonus = host.world().resource::<Ledger>().next_bonus(&values);
    synchronize(&mut host, &mut guest);

    let (_, deltas) = mirrored_breath(&mut host, &mut guest, finish);
    let complete: Vec<_> = deltas.iter().filter(|d| d.completed).collect();
    assert_eq!(complete.len(), 1, "genau ein Abschluss: {deltas:?}");
    assert_eq!(complete[0].hex, a);
    let ice = host.world().resource::<IceWorld>();
    assert!(ice.is_complete(a));
    assert!(!ice.is_complete(b));
    close(ice.progress(a), 1.0);
    close(ice.thawed_m2(b), b_before);
    let ledger = host.world().resource::<Ledger>();
    assert_eq!(ledger.completed, 1);
    assert_eq!(ledger.last_bonus, Some((a, bonus)));
    close(
        ledger.next_bonus(&values),
        bonus + values.wirtschaft.bonus_anstieg,
    );
    close(
        ledger.money - money_before,
        bonus + (grid.area_m2(a) - a_before) * values.wirtschaft.geld_pro_m2,
    );
    let after = ledger.money;
    stop(&mut host, &mut guest, finish);
    let (_, repeat) = mirrored_breath(&mut host, &mut guest, finish);
    assert!(
        repeat.is_empty(),
        "fertiges Feld darf nicht erneut abgerechnet werden"
    );
    close(host.world().resource::<Ledger>().money, after);
    stop(&mut host, &mut guest, finish);
    synchronize(&mut host, &mut guest);
    assert!(guest.world().resource::<IceWorld>().is_complete(a));

    // Gast verlässt die Spielverbindung; währenddessen bleibt das Spiel des Hosts
    // aktiv und hat neue Einkommen. Wiedereintritt läuft über einen echten Snapshot.
    net(&mut guest, NetRequest::Leave);
    wait_pair(&mut host, &mut guest, "Gast trennt Verbindung", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Waiting
            && *g.world().resource::<NetStatus>() == NetStatus::Offline
    });
    let next = grid.from_local(b, DVec2::new(-4.5 * CELL_M, CELL_M / 2.0));
    set_aim(&mut host, next, true);
    step(&mut host);
    assert!(
        host.world().resource::<Ledger>().money > after,
        "Host arbeitet allein weiter"
    );
    set_aim(&mut host, next, false);
    step(&mut host);
    let reconnect_money = host.world().resource::<Ledger>().money;
    net(&mut guest, NetRequest::Join { address, code });
    wait_pair(
        &mut host,
        &mut guest,
        "Wiedereintritt mit Einladung",
        |h, g| {
            *h.world().resource::<NetStatus>() == NetStatus::Connected
                && *g.world().resource::<NetStatus>() == NetStatus::Connected
        },
    );
    synchronize(&mut host, &mut guest);
    close(guest.world().resource::<Ledger>().money, reconnect_money);
    assert_eq!(guest.world().resource::<Ledger>().completed, 1);
    assert!(guest.world().resource::<IceWorld>().is_complete(a));
    assert!(!guest.world().resource::<IceWorld>().is_ice(&grid, next));
    close(host.world().resource::<Ledger>().money, reconnect_money);
    net(&mut guest, NetRequest::Leave);
    net(&mut host, NetRequest::Leave);
    pair_step(&mut host, &mut guest);
}

#[test]
fn gast_springt_hostbestaetigt_und_wiedereintritt_ohne_schwebeeffekt() {
    let mut host = app();
    let mut guest = app();
    net(&mut host, NetRequest::Host { port: 0 });
    step(&mut host);
    let info = host.world().resource::<HostInfo>().clone();
    let address = format!("127.0.0.1:{}", info.port.unwrap());
    let code = info.code.unwrap();
    net(
        &mut guest,
        NetRequest::Join {
            address: address.clone(),
            code: code.clone(),
        },
    );
    wait_pair(&mut host, &mut guest, "Beitritt vor Sprung", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Connected
            && *g.world().resource::<NetStatus>() == NetStatus::Connected
    });
    let radius = host.world().resource::<PlanetGrid>().radius();
    let start = host
        .world()
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .unwrap()
        .pose;
    {
        let mut out = guest.world_mut().resource_mut::<Outbox>();
        out.push(ActionKind::Walk(WalkIntent {
            look: start.look,
            forward: 1.0,
            strafe: 0.0,
            sprint: true,
            enabled: true,
        }));
        out.push(ActionKind::Jump);
    }
    wait_pair(
        &mut host,
        &mut guest,
        "Host und Gast zeigen bestätigten Sprung",
        |h, g| {
            [h, g].iter().all(|world| {
                let p = world
                    .world()
                    .resource::<Players>()
                    .get(PlayerId::GUEST)
                    .unwrap();
                p.motion.jump_seq == 1
                    && !p.motion.grounded
                    && p.pose.pos.length() > start.pos.length() + 0.12
            })
        },
    );
    assert!(
        host.world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap()
            .pose
            .pos
            .distance(start.pos)
            > 0.12
    );
    net(&mut guest, NetRequest::Leave);
    wait_pair(&mut host, &mut guest, "Abbruch während Sprung", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Waiting
            && *g.world().resource::<NetStatus>() == NetStatus::Offline
    });
    let p = host
        .world()
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .unwrap();
    assert!(p.motion.grounded);
    let base = host.world().resource::<crate::game::home_base::HomeBase>();
    let dir = p.pose.pos.normalize();
    let floor = base.support_floor(dir, dir, p.pose.pos.length() - radius);
    close(p.pose.pos.length(), radius + floor);
    assert!(
        floor > 0.0,
        "Gast bleibt auf dem Deck statt darunter zu schweben"
    );
    assert_eq!(p.motion.velocity, DVec3::ZERO);
    let seq = p.motion.jump_seq;
    net(&mut guest, NetRequest::Join { address, code });
    wait_pair(
        &mut host,
        &mut guest,
        "Wiedereintritt nach Sprung",
        |h, g| {
            *h.world().resource::<NetStatus>() == NetStatus::Connected
                && *g.world().resource::<NetStatus>() == NetStatus::Connected
        },
    );
    for _ in 0..45 {
        pair_step(&mut host, &mut guest);
    }
    for world in [&host, &guest] {
        let p = world
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap();
        assert!(p.motion.grounded);
        let base = world.world().resource::<crate::game::home_base::HomeBase>();
        let dir = p.pose.pos.normalize();
        let floor = base.support_floor(dir, dir, p.pose.pos.length() - radius);
        close(p.pose.pos.length(), radius + floor);
        assert!(
            floor > 0.0,
            "Gast bleibt auf dem Deck statt darunter zu schweben"
        );
        assert_eq!(p.motion.jump_seq, seq, "kein gespeicherter zweiter Sprung");
    }
}

/// Reale WebSocket-Verbindung auf dem neuen Raster. Nur das Erzeugen eines
/// vorbereiteten Felds ist ein Testfixture; die Treffer, Auszahlung, Snapshot,
/// Replay und der zweite Beitritt laufen in den produktiven Systemen.
#[test]
fn e90_gast_uebernimmt_hostgeometrie_abschluss_und_rejoin() {
    let mut host = app();
    let mut guest = app();
    let mut local = Balancing::load();
    local.welt.radius_m = 1000.0;
    local.welt.hex_ziel_m2 = 20_000.0;
    guest.world_mut().insert_resource(local);
    net(&mut host, NetRequest::Host { port: 0 });
    step(&mut host);
    let info = host.world().resource::<HostInfo>().clone();
    let address = format!("127.0.0.1:{}", info.port.unwrap());
    let code = info.code.unwrap();
    let first_join = Instant::now();
    net(
        &mut guest,
        NetRequest::Join {
            address: address.clone(),
            code: code.clone(),
        },
    );
    wait_pair(&mut host, &mut guest, "E90 erster Snapshot", |h, g| {
        [h, g]
            .iter()
            .all(|world| *world.world().resource::<NetStatus>() == NetStatus::Connected)
    });
    let grid = host.world().resource::<PlanetGrid>().clone();
    assert_eq!(grid.len(), 4842);
    assert_eq!(grid.radius(), 2000.0);
    for instance in [&host, &guest] {
        let w = instance.world();
        let geometry = w.resource::<PlanetGrid>();
        assert_eq!((geometry.len(), geometry.radius()), (4842, 2000.0));
        assert_eq!(w.resource::<Balancing>().welt.hex_ziel_m2, 10_000.0);
        for id in grid.ids() {
            assert_eq!(geometry.center(id), grid.center(id));
            assert_eq!(geometry.area_m2(id).to_bits(), grid.area_m2(id).to_bits());
        }
    }
    let first_join_ms = first_join.elapsed().as_secs_f64() * 1000.0;
    let values = host.world().resource::<Balancing>().clone();
    let a = grid.hex_at(super::spawn_pose(&grid, PlayerId::HOST).pos);
    let b = grid.neighbors(a)[0];
    let start = Instant::now();
    let mut rounds = 0;
    for _ in 0..180 {
        let hits = super::demo_hits(&grid, host.world().resource::<IceWorld>(), &values);
        if hits.is_empty() {
            break;
        }
        host.world_mut().resource_mut::<Fixture>().0 = hits;
        pair_step(&mut host, &mut guest);
        rounds += 1;
    }
    synchronize(&mut host, &mut guest);
    let ice = host.world().resource::<IceWorld>();
    assert!(ice.progress(a) > 0.97 && ice.progress(a) < 0.98);
    assert_eq!(ice.thawed_m2(b), 0.0);
    assert_eq!(ice.completed_count(), 0);
    let before = ice.thawed_m2(a);
    let money = host.world().resource::<Ledger>().money;
    let bonus = host.world().resource::<Ledger>().next_bonus(&values);
    let aim = super::demo_aim(&grid, &values);
    let advanced = ice.encode();
    let prep_ms = start.elapsed().as_secs_f64() * 1000.0;
    // Wiedereintritt mit fortgeschrittener, noch teilweiser Maske.
    net(&mut guest, NetRequest::Leave);
    wait_pair(&mut host, &mut guest, "E90 Abbruch", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Waiting
            && *g.world().resource::<NetStatus>() == NetStatus::Offline
    });
    let rejoin = Instant::now();
    net(
        &mut guest,
        NetRequest::Join {
            address: address.clone(),
            code: code.clone(),
        },
    );
    wait_pair(
        &mut host,
        &mut guest,
        "E90 Wiedereintritt Teilmaske",
        |h, g| {
            [h, g]
                .iter()
                .all(|world| *world.world().resource::<NetStatus>() == NetStatus::Connected)
        },
    );
    synchronize(&mut host, &mut guest);
    assert_eq!(guest.world().resource::<IceWorld>().encode(), advanced);
    let rejoin_ms = rejoin.elapsed().as_secs_f64() * 1000.0;
    let (_, deltas) = mirrored_breath(&mut host, &mut guest, aim);
    assert_eq!(
        deltas
            .iter()
            .filter(|d| d.completed)
            .map(|d| d.hex)
            .collect::<Vec<_>>(),
        vec![a]
    );
    let ice = host.world().resource::<IceWorld>();
    assert_eq!(ice.completed_count(), 1);
    assert!(ice.is_complete(a));
    assert_eq!(ice.thawed_m2(b), 0.0);
    assert!(!ice.all_complete());
    let ledger = host.world().resource::<Ledger>();
    assert_eq!(ledger.completed, 1);
    assert_eq!(ledger.last_bonus, Some((a, bonus)));
    let paid: f64 = deltas
        .iter()
        .map(|d| {
            d.direct_m2
                + if values.wirtschaft.restflaeche_bezahlen {
                    d.auto_m2
                } else {
                    0.0
                }
        })
        .sum();
    close(
        ledger.money - money,
        bonus + paid * values.wirtschaft.geld_pro_m2,
    );
    assert!(ice.thawed_m2(a) > before);
    let after = ledger.money;
    stop(&mut host, &mut guest, aim);
    let (_, repeat) = mirrored_breath(&mut host, &mut guest, aim);
    assert!(repeat.is_empty());
    close(host.world().resource::<Ledger>().money, after);
    stop(&mut host, &mut guest, aim);
    synchronize(&mut host, &mut guest);
    // Gleiche Geometrie, Geld und bereits bezahlter Bonus auch nach zweitem Rejoin.
    net(&mut guest, NetRequest::Leave);
    wait_pair(&mut host, &mut guest, "E90 zweiter Abbruch", |h, g| {
        *h.world().resource::<NetStatus>() == NetStatus::Waiting
            && *g.world().resource::<NetStatus>() == NetStatus::Offline
    });
    net(&mut guest, NetRequest::Join { address, code });
    wait_pair(
        &mut host,
        &mut guest,
        "E90 Wiedereintritt nach Abschluss",
        |h, g| {
            [h, g]
                .iter()
                .all(|world| *world.world().resource::<NetStatus>() == NetStatus::Connected)
        },
    );
    synchronize(&mut host, &mut guest);
    assert_eq!(
        guest.world().resource::<Ledger>().last_bonus,
        Some((a, bonus))
    );
    close(guest.world().resource::<Ledger>().money, after);
    println!(
        "E90 localhost: erster Join {first_join_ms:.3} ms; {rounds} Vorbereitungsticks {prep_ms:.3} ms; Teilmaske {} bytes, Rejoin {rejoin_ms:.3} ms; Abschluss & zweiter Rejoin exakt einmal",
        advanced.len()
    );
    net(&mut guest, NetRequest::Leave);
    net(&mut host, NetRequest::Leave);
    pair_step(&mut host, &mut guest);
}
