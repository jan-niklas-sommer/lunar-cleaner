//! E137 controlled headless core-loop evidence, not a human/renderer/remote
//! co-op playtest. No developer commands, wallet grants, artificial garage
//! proofs, vehicles or supply stocks. Stock prices/thermal settings remain.
//! Bulk funding uses actual owned E100 heat budget over represented work
//! intervals on real generated sites; comparative work/driving runs fixed ticks.

use crate::{
    balancing::{Balancing, campaign::CampaignSettings, strata::WorldSeed},
    economy::{
        ledger::{Ledger, LedgerPlugin},
        research::{ResearchNode, ResearchState, ResearchTrack},
    },
    game::{
        home_base::HomeBase,
        station_runtime::{self, Outcome, StationRuntimePlugin, StationView},
    },
    models::base_workshop::{StationStage, WorkshopState, WorkshopStatus},
    planet::{
        daylight::DaylightCycle,
        grid::PlanetGrid,
        ice::{IcePlugin, IceWorld},
    },
    session::{
        self, Inbox, Outbox, Players, Role, SessionPlugin, SimSet, TICK_HZ, TickHits, TickVolume,
        types::*,
    },
    shop::{Inventory, PurchaseFeedback, ShopPlugin},
    stats::production::{ProductionStats, ProductionStatsPlugin},
    supply::{
        gas::{GasNetwork, GasPlugin},
        placement::{Buildings, PlacementPlugin},
        solar::SolarPlugin,
        trailer::TrailerAssets,
    },
    tools::thermal::{self, ThermalHit, ToolEmission},
    vehicles::{
        flame::FlameVehiclesPlugin,
        fleet::{Driver, Fleet, FleetPlugin, VehicleKind},
        gearbox::GearboxPlugin,
        powertrain_parts::{Part, Target},
        recovery::{TowAnchorRegistry, TowPoint},
        transport::TransportPlugin,
        upgrade_runtime::{self, VehicleCustomizationCommand, VehicleUpgradeRuntimePlugin},
    },
};
use bevy::{math::DVec3, prelude::*, state::app::StatesPlugin};
use std::{path::Path, time::Duration};

#[derive(Resource, Default)]
struct ControlledOffers(Vec<SurfaceHit>);
fn emit_owned(
    mut queued: ResMut<ControlledOffers>,
    inventory: Res<Inventory>,
    players: Res<Players>,
    mut hits: ResMut<TickHits>,
) {
    // Offers prepared only using the actually currently owned/selected tool.
    // Real E100/E97/E101 performs heat/conservation/revenue; this is merely
    // the controlled target input instead of mouse or remote packet timing.
    for h in queued.0.drain(..) {
        let Cause::Player(p) = h.cause else {
            continue;
        };
        assert!(
            players
                .get(p)
                .is_some_and(|p| p.connected && inventory.tools.contains(&p.tool))
        );
        hits.0.push(h);
    }
}
fn new_app(ctx: &crate::test_world::Context, production: bool) -> App {
    let mut a = App::new();
    a.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        SessionPlugin,
        LedgerPlugin,
        IcePlugin,
        ShopPlugin,
        FleetPlugin,
        GearboxPlugin,
        TransportPlugin,
        FlameVehiclesPlugin,
        PlacementPlugin,
        GasPlugin,
        SolarPlugin,
        StationRuntimePlugin,
        VehicleUpgradeRuntimePlugin,
    ));
    a.add_plugins(crate::net::sync::SyncPlugin);
    a.init_resource::<crate::input::Toasts>()
        .init_resource::<crate::automation::robots::Robots>()
        .init_resource::<ControlledOffers>()
        .insert_resource(ctx.clone())
        .add_systems(FixedUpdate, emit_owned.in_set(SimSet::Tools));
    if production {
        a.add_plugins(ProductionStatsPlugin);
    }
    a
}
fn fresh(a: &mut App) -> CampaignSettings {
    let bundle =
        Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
    let cfg = bundle.require_campaign().unwrap().clone();
    let mut values = bundle.values;
    let strata = bundle.strata.unwrap();
    // Explicit small test-world geometry only. All economic and tool rates,
    // research prices and material values remain the actual stock settings.
    values.welt.radius_m = 128.;
    values.welt.hex_ziel_m2 = 100.;
    let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
    session::begin_campaign_volume_session(
        a.world_mut(),
        Role::Host,
        PlayerId::HOST,
        values,
        profile,
        cfg.clone(),
    )
    .unwrap();
    a.world_mut().run_schedule(StateTransition);
    for id in [PlayerId::HOST, PlayerId::GUEST] {
        let pose = crate::game::home_base::spawn_for(a.world(), id);
        a.world_mut().resource_mut::<Players>().join(id, pose);
    }
    station_runtime::install_stations(a.world_mut(), None).unwrap();
    assert!(a.world().resource::<Inventory>().tools.contains("atem"));
    assert_eq!(a.world().resource::<Ledger>().earned, 0.);
    assert_eq!(
        a.world().resource::<Ledger>().money,
        (a.world().resource::<Balancing>().wirtschaft.startgeld
            - a.world().resource::<Balancing>().werkzeuge["atem"].preis)
            .max(0.)
    );
    cfg
}
fn tick(a: &mut App) {
    a.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1. / TICK_HZ));
    a.world_mut().run_schedule(FixedUpdate);
}
fn action(a: &mut App, kind: ActionKind) {
    a.world_mut().resource_mut::<Outbox>().push(kind);
    tick(a);
}
fn select_both(a: &mut App, key: &str, guest_seq: &mut u32) {
    assert!(a.world().resource::<Inventory>().tools.contains(key));
    a.world_mut()
        .resource_mut::<Outbox>()
        .push(ActionKind::SelectTool(key.into()));
    *guest_seq += 1;
    a.world_mut().resource_mut::<Inbox>().0.push(Action {
        player: PlayerId::GUEST,
        seq: *guest_seq,
        kind: ActionKind::SelectTool(key.into()),
    });
    tick(a);
    for id in [PlayerId::HOST, PlayerId::GUEST] {
        assert_eq!(a.world().resource::<Players>().get(id).unwrap().tool, key);
    }
}
fn paid_tool(a: &mut App, key: &str) {
    let before = a.world().resource::<Ledger>().money;
    let cost = a.world().resource::<Balancing>().werkzeuge[key].preis;
    action(
        a,
        ActionKind::Buy {
            item: ItemKey {
                category: Category::Werkzeug,
                key: key.into(),
            },
            at: DVec3::Y,
        },
    );
    let w = a.world();
    assert!(
        w.resource::<Inventory>().tools.contains(key),
        "actual Shop owner: {:?}",
        w.resource::<PurchaseFeedback>().0.get(&PlayerId::HOST)
    );
    assert!((w.resource::<Ledger>().money - (before - cost)).abs() < 1e-8);
}
fn paid_research(a: &mut App, track: ResearchTrack) {
    let target = ResearchNode::new(track, 1);
    let w = a.world();
    let before = w.resource::<Ledger>().money;
    let price = w
        .resource::<ResearchState>()
        .quote(w.resource::<Ledger>(), target)
        .price
        .unwrap();
    assert!(before >= price);
    action(a, ActionKind::ResearchPurchase { target });
    let w = a.world();
    assert_eq!(w.resource::<ResearchState>().rank(track), 1);
    assert!((w.resource::<Ledger>().money - (before - price)).abs() < 1e-8);
}
fn dir_at(a: &App, m: f64) -> DVec3 {
    let w = a.world();
    let base = w.resource::<HomeBase>();
    crate::tools::use_tool::travel(
        base.anchor,
        base.forward,
        m,
        w.resource::<PlanetGrid>().radius(),
    )
}
/// Controlled heat-budget aggregation for setup only: the exact sum of
/// actual E100 emissions over the stated interval, no free energy. Grouped
/// batches deliberately omit navigation, aiming and per-tick scheduling;
/// represented work seconds are NOT player time or native throughput.
fn offer(
    a: &App,
    key: &str,
    p: PlayerId,
    center: DVec3,
    seconds: f64,
    radius: f64,
    start: u64,
) -> SurfaceHit {
    let w = a.world();
    let values = w.resource::<Balancing>();
    let v = w.resource::<IceWorld>().volume().unwrap();
    let mut energy = 0u64;
    let family = match thermal::tool_emission(values, &v.profile, key).unwrap() {
        ToolEmission::Pulse { hit, interval_s } => {
            let pulses = (seconds / interval_s).floor() as u64;
            assert!(pulses > 0);
            energy = hit.energy_uj.checked_mul(pulses).unwrap();
            hit.family
        }
        ToolEmission::Continuous(rate) => {
            let n = (seconds * TICK_HZ).round() as u64;
            assert!(n > 0);
            let first = rate.at_tick(start);
            for i in 0..n {
                energy = energy
                    .checked_add(rate.at_tick(start + i).energy_uj)
                    .unwrap();
            }
            first.family
        }
        ToolEmission::Projectile { .. } => panic!("E137 fixture is limited to hand heating tools"),
    };
    assert!(energy > 0);
    SurfaceHit {
        cause: Cause::Player(p),
        shape: HitShape::Disc {
            center,
            radius_m: radius,
        },
        max_area_m2: Some(values.werkzeuge[key].m2_pro_s.unwrap() * seconds),
        thermal: Some(ThermalHit {
            family,
            energy_uj: energy,
        }),
    }
}
fn work(a: &mut App, offers: Vec<SurfaceHit>) -> (f64, f64) {
    let w = a.world();
    let before = w.resource::<Ledger>().earned;
    let mass = w.resource::<IceWorld>().volume().unwrap().removed_m3();
    a.world_mut().resource_mut::<ControlledOffers>().0 = offers;
    tick(a);
    let w = a.world();
    let v = w.resource::<IceWorld>().volume().unwrap();
    let delta = v.removed_m3() - mass;
    let cash = w.resource::<Ledger>().earned - before;
    assert!(delta >= 0. && cash >= 0.);
    if let Some(r) = w.resource::<TickVolume>().receipt.as_ref() {
        assert!((cash - r.total_money()).abs() < 1e-8);
        assert!(
            (delta
                - r.materials
                    .iter()
                    .map(|m| m.direct_m3 + m.auto_m3)
                    .sum::<f64>())
            .abs()
                < 1e-8
        );
    }
    (delta, cash)
}
fn guard_assets(a: &App) {
    let w = a.world();
    assert!(w.get_resource::<upgrade_runtime::GarageProof>().is_none());
    let tow = w.get_resource::<TowAnchorRegistry>();
    assert!(tow.is_none_or(|a| !a.compatible(VehicleKind::GKlasse, TowPoint::Rear, true)));
    assert!(tow.is_none_or(|a| !a.compatible(VehicleKind::Unimog, TowPoint::Front, false)));
    assert!(
        w.get_resource::<TrailerAssets>()
            .is_none_or(|a| a.get().is_none())
    );
}

#[test]
fn e137_normal_stock_first_confirmed_work_and_blocked_station_no_grant() {
    let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
    let mut a = new_app(&f.context(), true);
    let cfg = fresh(&mut a);
    guard_assets(&a);
    let mut guest_seq = 0;
    select_both(&mut a, "atem", &mut guest_seq);
    // Real controlled first work; no synthetic money or price override.
    for i in 0..4 {
        let left = dir_at(&a, 24. + f64::from(i) * 0.25);
        let right = dir_at(&a, 27. + f64::from(i) * 0.25);
        let hits = vec![
            offer(&a, "atem", PlayerId::HOST, left, 1., 0.07, 0),
            offer(&a, "atem", PlayerId::GUEST, right, 1., 0.07, 0),
        ];
        work(&mut a, hits);
    }
    let w = a.world();
    let earned = w.resource::<Ledger>().earned;
    assert!(earned > 0.);
    let stats = w.resource::<ProductionStats>();
    assert!(stats.team.amounts.direct > 0.);
    assert_eq!(stats.rejected_ticks, 0);
    let before = w.resource::<Ledger>().money;
    action(
        &mut a,
        ActionKind::ResearchPurchase {
            target: ResearchNode::new(ResearchTrack::Engineering, 1),
        },
    );
    assert_eq!(
        a.world()
            .resource::<ResearchState>()
            .rank(ResearchTrack::Engineering),
        0
    );
    assert_eq!(a.world().resource::<Ledger>().money, before);
    action(
        &mut a,
        ActionKind::WorkshopPurchase {
            target: StationStage::Workshop,
        },
    );
    let w = a.world();
    assert_eq!(w.resource::<Ledger>().money, before);
    assert!(
        w.get_resource::<WorkshopState>()
            .is_none_or(|s| s.stage() == StationStage::Base)
    );
    assert!(!w.resource::<StationView>().workshop_enabled());
    println!(
        "E137 no grant normal-stock Review CPU: earned={earned:.9}, actual production={:.9} m3, engineering cost={}, station cost={}, garage not active; missing real artwork/tow/trailer remain gates",
        w.resource::<ProductionStats>().team.amounts.direct,
        cfg.forschung.maschinenbau.basis_preis,
        cfg.station.werkstatt_preis
    );
}

/// The controlled setup uses genuine paid progression and the real E97/E101
/// account, then CP02-clones exactly that save for the comparison. It is an
/// opt-in CPU benchmark (larger actual terrain work), not ordinary 1x play.
fn fund_to_industry(a: &mut App) -> f64 {
    let ladder = [
        "atem",
        "feuerstock",
        "feuerzeug",
        "sturmfeuerzeug",
        "bunsenbrenner",
        "unkrautbrenner",
        "doppel_unkrautbrenner",
    ];
    let mut stage = 0usize;
    let mut seq = 0;
    let mut represented = 0.;
    let mut idle = 0u64;
    let mut target = 0usize;
    select_both(a, ladder[0], &mut seq);
    let candidates = {
        let w = a.world();
        let g = w.resource::<PlanetGrid>();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let mut sites = g
            .ids()
            .map(|h| {
                let dir = g.center(h);
                let col = v.strata.column_at(&v.relief, dir);
                let value = col
                    .layers()
                    .iter()
                    .map(|l| {
                        f64::from(l.depth_mm)
                            * v.profile
                                .material(
                                    crate::balancing::strata::MaterialId::try_from(l.material)
                                        .unwrap(),
                                )
                                .erloes_pro_m3
                    })
                    .sum::<f64>();
                (value, dir)
            })
            .collect::<Vec<_>>();
        sites.sort_by(|x, y| y.0.total_cmp(&x.0));
        sites.into_iter().map(|(_, d)| d).collect::<Vec<_>>()
    };
    for batch in 0..220 {
        while stage + 1 < ladder.len()
            && a.world().resource::<Ledger>().money
                >= a.world().resource::<Balancing>().werkzeuge[ladder[stage + 1]].preis
        {
            stage += 1;
            paid_tool(a, ladder[stage]);
            select_both(a, ladder[stage], &mut seq);
            println!(
                "E137 paid tool {} after {:.1} controlled work seconds",
                ladder[stage], represented
            );
        }
        if a.world().resource::<Ledger>().money >= 4700. {
            println!(
                "E137 funded shared ledger after {represented:.1} controlled seconds; {idle} zero-removal batches"
            );
            return represented;
        }
        let key = ladder[stage];
        let seconds = 120.;
        let radius = if stage < 2 { 0.6 } else { 0.9 };
        let (left, right) = if stage < 2 {
            (
                dir_at(a, 18. + f64::from(batch) * 1.2),
                dir_at(a, 19.5 + f64::from(batch) * 1.2),
            )
        } else {
            let x = candidates[target % candidates.len()];
            let y = candidates[(target + 1) % candidates.len()];
            target += 2;
            (x, y)
        };
        let start = (represented * TICK_HZ).round() as u64;
        let offers = vec![
            offer(a, key, PlayerId::HOST, left, seconds, radius, start),
            offer(a, key, PlayerId::GUEST, right, seconds, radius, start),
        ];
        let (delta, _) = work(a, offers);
        if delta == 0. {
            idle += 1;
        }
        represented += seconds;
    }
    panic!(
        "E137 controlled bounded route did not reach actual industry funds; amount={} tool={} idle={idle}",
        a.world().resource::<Ledger>().money,
        ladder[stage]
    );
}
fn save_branch(a: &App, path: &Path) {
    let w = a.world();
    assert!(w.resource::<Ledger>().earned > 4700.);
    crate::save::save(w, path).unwrap();
}
fn restore_branch(ctx: &crate::test_world::Context, path: &Path) -> App {
    let mut a = new_app(ctx, true);
    let prepared = crate::save::load(a.world(), path).unwrap();
    prepared.install(a.world_mut(), Role::Host);
    a.world_mut().run_schedule(StateTransition);
    // Real restore disconnects guest; join anew explicitly in this CPU
    // authority fixture. No guest-side simulation or network claim.
    let pose = crate::game::home_base::spawn_for(a.world(), PlayerId::GUEST);
    a.world_mut()
        .resource_mut::<Players>()
        .join(PlayerId::GUEST, pose);
    a
}
fn compare_work(a: &mut App, track: ResearchTrack) -> (f64, f64) {
    paid_research(a, track);
    let key = "doppel_unkrautbrenner";
    assert!(a.world().resource::<Inventory>().tools.contains(key));
    let mut seq = 0;
    select_both(a, key, &mut seq);
    let left = dir_at(a, 28.);
    let right = dir_at(a, 30.);
    let mut mass = 0.;
    let mut cash = 0.;
    for i in 0..120 {
        let hits = vec![
            offer(a, key, PlayerId::HOST, left, 1. / TICK_HZ, 0.6, i),
            offer(a, key, PlayerId::GUEST, right, 1. / TICK_HZ, 0.6, i),
        ];
        let (d, c) = work(a, hits);
        mass += d;
        cash += c;
    }
    let seconds = 120. / TICK_HZ;
    println!(
        "E137 paid {track:?}: actual controlled fixed ticks, direct+rest m3/s={:.9}, earned/s={:.9}, account={:.9}",
        mass / seconds,
        cash / seconds,
        a.world().resource::<Ledger>().money
    );
    assert!(mass > 0. && cash > 0.);
    (mass / seconds, cash / seconds)
}

#[test]
#[ignore = "E137 deliberately bounded larger real E97 funding/CP02 comparison; run only as targeted CPU benchmark"]
fn e137_controlled_two_paid_research_paths_and_true_garage_night_supply_gates() {
    let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
    let mut base = new_app(&f.context(), false);
    let cfg = fresh(&mut base);
    let represented = fund_to_industry(&mut base);
    let path = f.root.join("industry-baseline.campaign.eis");
    save_branch(&base, &path);
    let mut thermo = restore_branch(&f.context(), &path);
    let mut geo = restore_branch(&f.context(), &path);
    assert_eq!(
        postcard::to_stdvec(thermo.world().resource::<Ledger>()).unwrap(),
        postcard::to_stdvec(geo.world().resource::<Ledger>()).unwrap()
    );
    assert_eq!(
        thermo
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .accounting,
        geo.world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .accounting
    );
    let t = compare_work(&mut thermo, ResearchTrack::Thermodynamics);
    let g = compare_work(&mut geo, ResearchTrack::Geology);
    println!(
        "E137 route comparison identical real paid baseline: represented funding seconds={represented:.1}, Thermo={t:?}, Geology={g:?}"
    );
    paid_research(&mut geo, ResearchTrack::Engineering);
    station_runtime::install_stations(geo.world_mut(), None).unwrap();
    guard_assets(&geo);
    let before = geo.world().resource::<Ledger>().money;
    assert!(before >= cfg.station.werkstatt_preis);
    action(
        &mut geo,
        ActionKind::WorkshopPurchase {
            target: StationStage::Workshop,
        },
    );
    let w = geo.world();
    assert_eq!(w.resource::<Ledger>().money, before);
    assert!(
        w.get_resource::<WorkshopState>()
            .is_none_or(|s| s.stage() == StationStage::Base)
    );
    if let Some(Outcome::Workshop(receipt)) =
        w.resource::<StationView>().receipts.get(&PlayerId::HOST)
    {
        assert_ne!(receipt.status, WorkshopStatus::Purchased);
        println!("E137 actual station outcome {:?}", receipt.status);
    }
    println!(
        "E137 paid research still cannot buy missing native Workshop; no debit. Recovery/trailer missing authored anchors/assets."
    );
    // Actual vehicle owner purchase, no fleet mutation. Position only the
    // CPU fixture actor for a genuine local-night test, no pretend travel.
    let night = {
        let w = geo.world();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let home = w.resource::<HomeBase>();
        let cycle = DaylightCycle::from_settings(&cfg.tag_nacht, home.anchor).unwrap();
        let sun = cycle.instant(v.simulation_tick);
        -sun.direction_to_sun
    };
    let pose = {
        let w = geo.world();
        let v = w.resource::<IceWorld>().volume().unwrap();
        PlayerPose {
            pos: night * v.outer_radius(w.resource::<PlanetGrid>(), night).unwrap(),
            look: night.any_orthonormal_vector(),
        }
    };
    geo.world_mut()
        .resource_mut::<Players>()
        .get_mut(PlayerId::HOST)
        .unwrap()
        .pose = pose;
    let before = geo.world().resource::<Ledger>().money;
    action(
        &mut geo,
        ActionKind::Buy {
            item: ItemKey {
                category: Category::Fahrzeug,
                key: "g_klasse".into(),
            },
            at: pose.pos,
        },
    );
    let w = geo.world();
    let car = w
        .resource::<Fleet>()
        .all
        .values()
        .find(|v| v.kind == VehicleKind::GKlasse)
        .expect("actual purchased G-Klasse");
    let id = car.id;
    assert!(
        (w.resource::<Ledger>().money
            - (before - w.resource::<Balancing>().fahrzeuge["g_klasse"].preis))
            .abs()
            < 1e-8
    );
    let gate = upgrade_runtime::garage_gate(w, id, PlayerId::HOST);
    assert_ne!(gate.block, upgrade_runtime::GarageBlock::Available);
    let before = w.resource::<Ledger>().money;
    action(
        &mut geo,
        ActionKind::VehicleCustomization {
            command: VehicleCustomizationCommand::BuyPart(Target {
                vehicle: id,
                part: Part::Motor,
                rank: 1,
            }),
        },
    );
    assert_eq!(geo.world().resource::<Ledger>().money, before);
    let start = geo.world().resource::<Fleet>().all[&id].pos;
    action(&mut geo, ActionKind::EnterVehicle(id));
    assert_eq!(
        geo.world().resource::<Fleet>().all[&id].driver,
        Some(Driver::Player(PlayerId::HOST))
    );
    action(
        &mut geo,
        ActionKind::Drive(DriveIntent {
            throttle: 0.6,
            ..default()
        }),
    );
    for _ in 0..45 {
        tick(&mut geo);
    }
    action(&mut geo, ActionKind::Drive(DriveIntent::default()));
    let w = geo.world();
    let car = &w.resource::<Fleet>().all[&id];
    let v = w.resource::<IceWorld>().volume().unwrap();
    let sun = DaylightCycle::from_settings(&cfg.tag_nacht, w.resource::<HomeBase>().anchor)
        .unwrap()
        .instant(v.simulation_tick);
    let elevation = sun.elevation_deg(car.pos).unwrap();
    assert!(elevation < 0.);
    let distance = start.distance(car.pos);
    println!(
        "E137 actual night driver: sun elevation={elevation:.2} deg displacement={distance:.6} m; no cockpit render claim"
    );
    assert!(distance > 0.);
    // Supply gate: actual revealed start source, actual placement owner and
    // no fabricated tap. Clear the foundation using paid real E100 budget.
    action(&mut geo, ActionKind::ExitVehicle);
    assert!(
        geo.world()
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .vehicle
            .is_none(),
        "actual night vehicle exit gate"
    );
    let field = geo
        .world()
        .resource::<GasNetwork>()
        .fields
        .first()
        .unwrap()
        .clone();
    // Volume starters begin as known but still physically ice-covered.
    // Their location is supplied by GasPlugin/RoundSetup, not a free tap.
    let before_field = {
        let w = geo.world();
        w.resource::<IceWorld>()
            .volume()
            .unwrap()
            .sample(w.resource::<PlanetGrid>(), field.pos.normalize())
            .unwrap()
    };
    assert_eq!(field.id.0, 0);
    assert!(!field.revealed && before_field.remaining_m > 0.);
    assert!((field.pos.length() - before_field.outer_radius_m).abs() < 1e-8);
    let p = {
        let w = geo.world();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let g = w.resource::<PlanetGrid>();
        let d = field.pos.normalize();
        PlayerPose {
            pos: d * v.outer_radius(g, d).unwrap(),
            look: d.any_orthonormal_vector(),
        }
    };
    geo.world_mut()
        .resource_mut::<Players>()
        .get_mut(PlayerId::HOST)
        .unwrap()
        .pose = p;
    let key = "doppel_unkrautbrenner";
    let mut seq = 10;
    select_both(&mut geo, key, &mut seq);
    let locked_money = geo.world().resource::<Ledger>().money;
    action(
        &mut geo,
        ActionKind::Place {
            kind: BuildKind::Gasanschluss { field: field.id },
            at: field.pos,
            heading: p.look,
        },
    );
    assert_eq!(geo.world().resource::<Ledger>().money, locked_money);
    assert!(geo.world().resource::<Buildings>().all.is_empty());

    // Real E97/E101 receipt drives GasPlugin::reveal_fields in AfterThaw.
    // Continue actual owned-tool work for the larger contact footprint too,
    // rather than mistaking a clear centre column for a clear foundation.
    let d = field.pos.normalize();
    let mut supplied_seconds = 0.;
    let mut confirmed_m3 = 0.;
    let mut foundation = None;
    for i in 0..16 {
        let hits = vec![offer(&geo, key, PlayerId::HOST, d, 120., 1.4, i * 3600)];
        supplied_seconds += 120.;
        confirmed_m3 += work(&mut geo, hits).0;
        let w = geo.world();
        let current = &w.resource::<GasNetwork>().fields[0];
        assert_eq!((current.id, current.hex), (field.id, field.hex));
        assert!(current.pos.normalize().distance(d) < 1e-8);
        let contact = crate::vehicles::terrain_contact::VolumeContact::new(
            w.resource::<PlanetGrid>(),
            Some(w.resource::<IceWorld>()),
        )
        .unwrap();
        let spec = &contact.profile().strata.fahrwerk.fundamente["gasanschluss"];
        foundation = crate::vehicles::terrain_contact::support_frame(&contact, spec, d, p.look);
        if current.revealed
            && foundation.is_some_and(|f| f.all_cleared && f.obstruction(spec).is_none())
        {
            break;
        }
    }
    let w = geo.world();
    let field = w.resource::<GasNetwork>().fields[0].clone();
    let after_field = w
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .sample(w.resource::<PlanetGrid>(), d)
        .unwrap();
    assert!(confirmed_m3 > 0.);
    assert!(
        field.revealed && after_field.remaining_m == 0.,
        "actual gas reveal after {supplied_seconds:.0} controlled E100 seconds; before={before_field:?} after={after_field:?} field={field:?}"
    );
    assert!((field.pos.length() - after_field.ground_radius_m).abs() < 1e-8);
    println!(
        "E137 actual locked-to-revealed starter gas: initial ice={:.6} m, final={:.6} m, E97 confirmed={confirmed_m3:.6} m3 / represented {supplied_seconds:.0} seconds, support={foundation:?}",
        before_field.remaining_m, after_field.remaining_m
    );
    // Controlled fixture positioning on the actual newly exposed floor avoids
    // claiming the keyboard walk from the preceding night-drive location.
    let actor = geo
        .world_mut()
        .resource_mut::<Players>()
        .into_inner()
        .get_mut(PlayerId::HOST)
        .unwrap();
    actor.pose.pos = field.pos;
    actor.reset_motion(field.pos.length());
    let money = geo.world().resource::<Ledger>().money;
    action(
        &mut geo,
        ActionKind::Place {
            kind: BuildKind::Gasanschluss { field: field.id },
            at: field.pos,
            heading: p.look,
        },
    );
    let w = geo.world();
    let installed = w
        .resource::<Buildings>()
        .all
        .values()
        .find(|b| b.kind == BuildKind::Gasanschluss { field: field.id });
    if let Some(tap) = installed {
        assert!(
            (w.resource::<Ledger>().money
                - (money - w.resource::<Balancing>().versorgung.gasanschluss_preis))
                .abs()
                < 1e-8
        );
        let pos = tap.pos;
        let rate = w.resource::<Balancing>().versorgung.gas_l_pro_s;
        let delivered = geo
            .world_mut()
            .resource_scope(|w, mut gas: Mut<GasNetwork>| {
                gas.request_at(
                    w.resource::<Buildings>(),
                    w.resource::<Balancing>(),
                    pos,
                    1.,
                    1. / TICK_HZ,
                    true,
                )
            });
        assert!(delivered > 0. && delivered <= rate / TICK_HZ + 1e-10);
        println!(
            "E137 paid real gas tap delivered {delivered:.9} L / confirmed tick budget {:.9}, no mobile trailer",
            rate / TICK_HZ
        );
        // Buy genuine working vehicle via the actual Fleet owner. Engineering
        // changes its available tank size; initial owner fill is deliberately
        // only base capacity. This provides a real refill demand without
        // draining or setting the tank in a fixture.
        let before = geo.world().resource::<Ledger>().money;
        let price = geo.world().resource::<Balancing>().fahrzeuge["unimog"].preis;
        assert!(before >= price);
        action(
            &mut geo,
            ActionKind::Buy {
                item: ItemKey {
                    category: Category::Fahrzeug,
                    key: "unimog".into(),
                },
                at: pos,
            },
        );
        let w = geo.world();
        let v = w
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind == VehicleKind::Unimog)
            .expect("actual purchased Unimog near real supply");
        let id = v.id;
        let base = v.capacity(w.resource::<Balancing>());
        let cap = v.capacity_researched(
            w.resource::<Balancing>(),
            Some(w.resource::<ResearchState>()),
        );
        let initial = v.energy;
        assert!((w.resource::<Ledger>().money - (before - price)).abs() < 1e-8);
        assert!(cap > base && initial >= base && initial <= cap);
        for _ in 0..30 {
            tick(&mut geo);
        }
        let w = geo.world();
        let final_l = w.resource::<Fleet>().all[&id].energy;
        assert!(
            final_l > initial && final_l <= cap && final_l - initial <= rate * 30. / TICK_HZ + 1e-8,
            "actual normal FlameVehicles refuel owner within shared source budget"
        );
        println!(
            "E137 purchased working vehicle actual E54 refill: {initial:.9} -> {final_l:.9} of {cap:.9} L; no inserted stock"
        );
    } else {
        assert_eq!(w.resource::<Ledger>().money, money);
        println!(
            "E137 real gas placement gate: {:?}, no false installed tap; mobile supply end-to-end remains blocked",
            w.resource::<PurchaseFeedback>().0.get(&PlayerId::HOST)
        );
    }
}
