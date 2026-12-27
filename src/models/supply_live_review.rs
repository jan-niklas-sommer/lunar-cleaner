//! Opt-in E74 work/charge acceptance. No production state or tuning changes.
//! Normal Outbox orders buy/assign/place/operate; only the fresh isolated
//! test wallet and local inspection position use the existing fixture helper.
//! Solar precharge fast-forwards the actual 30-Hz simulation, never kWh.
use super::{Layout, fresh, put, queue, safe_args, stand, store_at};
use crate::{
    automation::{
        robots::{Robot, Robots},
        routes::{SweepRoute, ground_distance, hex_reach_m},
    },
    balancing::Balancing,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{
        bots::RobotModelId, registry::ModelReady, supply::BuildingVisualId, transport::VehicleModel,
    },
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, LocalPlayer, Players, Role, SimSet, TickThaw, types::*},
    supply::{
        gas::GasNetwork,
        placement::Buildings,
        solar::{PowerNetwork, SolarFlow},
    },
    vehicles::fleet::{Fleet, VehicleKind},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    time::Virtual,
    transform::TransformSystems,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Instant,
};

const MAX_FRAME: u32 = 5700; // the generic review backstop is at 6000
const FAST_FORWARD: f32 = 32.;
const STORE_X: f64 = 0.;
const STORE_Z: f64 = 55.;
const CELLS: [(f64, f64); 10] = [
    (-12., 67.),
    (-6., 67.),
    (0., 67.),
    (6., 67.),
    (12., 67.),
    (-12., 73.),
    (-6., 73.),
    (0., 73.),
    (6., 73.),
    (12., 73.),
];
const SHIP_SITE: (f64, f64) = (18., 49.);
const SHIP_BUYER: (f64, f64) = (29., 49.);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Case {
    Robots,
    Battery,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Setup,
    BuySmall,
    BuyLarge,
    PrepareSmall,
    AssignSmall,
    PrepareLarge,
    AssignLarge,
    CaptureSmall,
    CaptureLarge,
    Storage,
    Cells,
    ChargeMedium,
    Medium,
    ChargeFull,
    Full,
    ShipBuy,
    ShipEntry,
    ShipWork,
    Complete,
    Failed,
}
#[derive(Clone, Copy, Debug)]
struct Site {
    hex: HexId,
    pos: DVec3,
    buyer: DVec3,
}
#[derive(Resource, Default)]
struct Evidence {
    robot_m2: BTreeMap<RobotId, f64>,
    delivered_kwh: BTreeMap<BuildingId, f64>,
    ticks: u64,
    charging_ticks: u64,
}
fn observe_tick(
    thaw: Res<TickThaw>,
    power: Res<PowerNetwork>,
    solar: Res<SolarFlow>,
    mut ev: ResMut<Evidence>,
) {
    ev.ticks += 1;
    if !solar.0.is_empty() {
        ev.charging_ticks += 1;
    }
    for d in &thaw.0 {
        if let Cause::Robot(id) = d.cause
            && d.direct_m2 > 0.
        {
            *ev.robot_m2.entry(id).or_default() += d.direct_m2;
        }
    }
    for (&id, &kwh) in &power.delivered_kwh {
        if kwh > 0. {
            *ev.delivered_kwh.entry(id).or_default() += kwh;
        }
    }
}

#[derive(Resource)]
struct Live {
    case: Case,
    step: Step,
    frame: u32,
    since: u32,
    start: Instant,
    step_started: Instant,
    path: PathBuf,
    pending: Option<(PathBuf, Step)>,
    layout: Option<Layout>,
    sites: Option<[Site; 2]>,
    storage: Option<BuildingId>,
    clock_speed: f32,
}
impl Live {
    fn next(&mut self, step: Step) {
        self.step = step;
        self.since = self.frame;
        self.step_started = Instant::now();
    }
    fn age(&self) -> u32 {
        self.frame.saturating_sub(self.since)
    }
    fn path_for(&self, suffix: &str) -> PathBuf {
        if suffix.is_empty() {
            return self.path.clone();
        }
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("e74");
        self.path.with_file_name(format!("{stem}-{suffix}.png"))
    }
}
pub(super) fn install(app: &mut App, case: &str) {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let path = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from);
    let case = if case == "machines:robots" {
        Case::Robots
    } else {
        Case::Battery
    };
    let allowed = safe_args(&args)
        && std::env::var("EISPLANET_DEMO").as_deref() != Ok("1")
        && std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() == Ok("6000")
        && path
            .as_ref()
            .is_some_and(|p| !p.exists() && p.parent().is_some_and(Path::is_dir));
    if !allowed {
        app.add_systems(Startup, |mut exit:MessageWriter<AppExit>| {
            error!("REVIEW E74 LIVE refused: requires fresh --solo, new PNG in directory, 6000-frame backstop, no demo.");
            exit.write(AppExit::error());
        });
        return;
    }
    let live = Live {
        case,
        step: Step::Setup,
        frame: 0,
        since: 0,
        start: Instant::now(),
        step_started: Instant::now(),
        path: path.unwrap(),
        pending: None,
        layout: None,
        sites: None,
        storage: None,
        clock_speed: 1.,
    };
    let children = if case == Case::Robots {
        vec![live.path_for("small"), live.path_for("large-idle")]
    } else {
        vec![live.path_for("medium"), live.path_for("full")]
    };
    if children.iter().any(|p| p.exists()) {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("REVIEW E74 LIVE refused: existing evidence screenshot.");
            exit.write(AppExit::error());
        });
        return;
    }
    app.insert_resource(live)
        .init_resource::<Evidence>()
        .add_systems(
            FixedUpdate,
            observe_tick
                .in_set(SimSet::Output)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(PostUpdate, review.before(TransformSystems::Propagate));
}
fn set_speed(world: &mut World, s: &mut Live, speed: f32) {
    if s.clock_speed != speed {
        s.clock_speed = speed;
        world
            .resource_mut::<Time<Virtual>>()
            .set_relative_speed(speed);
        info!("REVIEW E74 LIVE virtual speed={speed}x (fixed 30 Hz unchanged)");
    }
}
fn fail(world: &mut World, s: &mut Live, reason: &str) {
    set_speed(world, s, 1.);
    error!(
        "REVIEW E74 LIVE FAILED case={:?} step={:?}: {reason}",
        s.case, s.step
    );
    s.next(Step::Failed);
    world.write_message(AppExit::error());
}
fn shot(world: &mut World, s: &mut Live, suffix: &str, next: Step) {
    let path = s.path_for(suffix);
    if path.exists() {
        fail(world, s, "capture path already exists");
        return;
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.clone()));
    s.pending = Some((path, next));
    s.since = s.frame;
}
fn camera(world: &mut World, eye: DVec3, target: DVec3) {
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut t) = q.single_mut(world) {
        *t = Transform::from_translation(render_translation(eye, origin))
            .looking_to((target - eye).as_vec3(), eye.normalize().as_vec3());
    }
    world
        .resource_mut::<CameraMode>()
        .set_if_neq(CameraMode::Fly);
}
fn robot(world: &World, big: bool) -> Option<Robot> {
    let key = if big {
        "grosser_roboter"
    } else {
        "kleiner_roboter"
    };
    world
        .resource::<Robots>()
        .all
        .values()
        .find(|r| r.key == key)
        .cloned()
}
fn robot_ready(world: &mut World, id: RobotId) -> bool {
    let mut q = world.query_filtered::<&RobotModelId, With<ModelReady>>();
    q.iter(world).any(|r| r.0 == id)
}
fn robot_camera(world: &mut World, r: &Robot) {
    let up = r.pos.normalize();
    let right = r
        .forward
        .cross(up)
        .normalize_or(up.any_orthonormal_vector());
    let scale = if r.key == "grosser_roboter" {
        2.1
    } else {
        0.72
    };
    let eye = r.pos + r.forward * (4.0 * scale) + right * (3.1 * scale) + up * (2.45 * scale);
    camera(
        world,
        eye,
        r.pos + up * (0.62 * scale) + r.forward * (0.2 * scale),
    );
}
fn storage_ready(world: &mut World, id: BuildingId) -> bool {
    let mut q = world.query_filtered::<&BuildingVisualId, With<ModelReady>>();
    q.iter(world).any(|b| b.0 == id)
}
fn ship_ready(world: &mut World, id: VehicleId) -> bool {
    let mut q = world.query_filtered::<&VehicleModel, With<ModelReady>>();
    q.iter(world).any(|v| v.0 == id)
}
fn storage_camera(world: &mut World, l: Layout) {
    camera(
        world,
        l.point(2.1, 50.9, 2.4),
        l.point(STORE_X, STORE_Z, 1.35),
    );
}

// Query the actual sweep planner read-only to find a purchase position within
// a few metres of its genuine starting lane. No direct writes into its route,
// Robot.working, ice, TickHits, or positions. Pick different unfinished fields.
fn robot_site(world: &World, l: Layout, width: f64, excluded: Option<HexId>) -> Option<Site> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let base = world.resource::<HomeBase>();
    let r = grid.radius();
    let mut candidates = grid
        .ids()
        .filter(|h| Some(*h) != excluded && !ice.is_complete(*h))
        .map(|h| (grid.center(h).distance_squared(l.up), h))
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, hex) in candidates.into_iter().take(24) {
        let center = grid.center(hex);
        // Keep this test far from the station, not just the spawn points.
        if ground_distance(center, base.anchor, r) < hex_reach_m(grid, hex) + 30. {
            continue;
        }
        for corner in grid.corners(hex) {
            let from = (center * 0.08 + *corner * 0.92).normalize() * r;
            let mut probe = SweepRoute::new(hex, width);
            let Some((aim, _)) = probe.target(grid, ice, from) else {
                continue;
            };
            let inward = center.reject_from_normalized(aim).normalize_or_zero();
            if inward == DVec3::ZERO {
                continue;
            }
            for inset in [0.20, 0.65, 1.4, 2.6, 4.0] {
                let pos = (aim * r + inward * inset).normalize() * r;
                if grid.hex_at(pos) != hex || base.reserves_surface(pos, width + 1.) {
                    continue;
                }
                let toward = center
                    .reject_from_normalized(pos.normalize())
                    .normalize_or_zero();
                let buyer = (pos + toward * 2.7).normalize() * r;
                if grid.hex_at(buyer) != hex || base.reserves_surface(buyer, 1.) {
                    continue;
                }
                let mut recheck = SweepRoute::new(hex, width);
                if let Some((target, work)) = recheck.target(grid, ice, pos)
                    && (work || ground_distance(target, pos, r) < 4.0)
                {
                    return Some(Site { hex, pos, buyer });
                }
            }
        }
    }
    None
}
fn buy_bot(world: &mut World, l: Layout, site: Site, key: &str) {
    stand(world, l, site.buyer);
    queue(
        world,
        ActionKind::Buy {
            item: ItemKey {
                category: Category::Roboter,
                key: key.into(),
            },
            at: site.pos,
        },
    );
}
fn assign_bot(world: &mut World, l: Layout, site: Site, r: &Robot) {
    stand(world, l, site.buyer);
    queue(
        world,
        ActionKind::AssignRobot {
            robot: r.id,
            hex: Some(site.hex),
        },
    );
}
fn bot_status(world: &World) -> Option<(Robot, Robot, f64, f64)> {
    let a = robot(world, false)?;
    let b = robot(world, true)?;
    let ev = world.resource::<Evidence>();
    let aa = ev.robot_m2.get(&a.id).copied().unwrap_or(0.);
    let bb = ev.robot_m2.get(&b.id).copied().unwrap_or(0.);
    Some((a, b, aa, bb))
}
fn log_bots(world: &World, caption: &str) {
    if let Some((a, b, aa, bb)) = bot_status(world) {
        info!(
            "REVIEW E74 LIVE robots {caption} small={:?} field={:?} working={} direct_m2={aa:.6}; large={:?} field={:?} working={} direct_m2={bb:.6}",
            a.id, a.hex, a.working, b.id, b.hex, b.working
        );
    }
}
fn robot_view_ready(world: &mut World, viewed: &Robot) -> bool {
    robot_camera(world, viewed);
    let grid = world.resource::<PlanetGrid>();
    let hex = grid.hex_at(viewed.pos);
    let up = viewed.pos.normalize();
    let right = viewed
        .forward
        .cross(up)
        .normalize_or(up.any_orthonormal_vector());
    let scale = if viewed.key == "grosser_roboter" {
        2.1
    } else {
        0.72
    };
    let camera_hex = grid.hex_at(
        viewed.pos + viewed.forward * (4. * scale) + right * (3.1 * scale) + up * (2.45 * scale),
    );
    robot_ready(world, viewed.id)
        && crate::planet::view::review_near_surface_ready(world, hex)
        && crate::planet::view::review_near_surface_ready(world, camera_hex)
}

fn robots(world: &mut World, s: &mut Live, l: Layout) {
    let Some([small, big]) = s.sites else {
        fail(world, s, "robot sites missing");
        return;
    };
    match s.step {
        Step::BuySmall => {
            if robot(world, false).is_some() {
                buy_bot(world, l, big, "grosser_roboter");
                s.next(Step::BuyLarge);
            }
        }
        Step::BuyLarge => {
            if robot(world, false).is_some() && robot(world, true).is_some() {
                // Both were bought through real orders. Warm the camera and
                // visible terrain BEFORE assigning each separate real task.
                s.next(Step::PrepareSmall);
            }
        }
        Step::PrepareSmall => {
            if let Some(r) = robot(world, false) {
                if robot_view_ready(world, &r)
                    && r.hex.is_none()
                    && s.step_started.elapsed().as_secs_f64() >= 3.0
                {
                    info!("REVIEW E74 LIVE small ground/model ready before real assignment");
                    assign_bot(world, l, small, &r);
                    s.next(Step::AssignSmall);
                }
            }
        }
        Step::AssignSmall => {
            if let Some(r) = robot(world, false) {
                robot_camera(world, &r);
                if r.hex == Some(small.hex) {
                    log_bots(world, "small assigned (large idle)");
                    s.next(Step::CaptureSmall);
                }
            }
        }
        Step::PrepareLarge => {
            if let Some(r) = robot(world, true) {
                if robot_view_ready(world, &r)
                    && r.hex.is_none()
                    && !r.working
                    && s.step_started.elapsed().as_secs_f64() >= 3.0
                    && world
                        .resource::<Evidence>()
                        .robot_m2
                        .get(&r.id)
                        .copied()
                        .unwrap_or(0.0)
                        == 0.0
                {
                    // Same actual camera/robot before and after the assignment.
                    // Keep the unassigned state of the large robot as evidence.
                    log_bots(world, "large idle screenshot");
                    shot(world, s, "large-idle", Step::AssignLarge);
                }
            }
        }
        Step::AssignLarge => {
            if let Some(r) = robot(world, true) {
                robot_camera(world, &r);
                if s.age() == 1 && r.hex.is_none() {
                    assign_bot(world, l, big, &r);
                    info!(
                        "REVIEW E74 LIVE staggered large assignment after small/idle PNG persisted"
                    );
                } else if r.hex == Some(big.hex) {
                    log_bots(world, "large assigned");
                    s.next(Step::CaptureLarge);
                }
            }
        }
        Step::CaptureSmall | Step::CaptureLarge => {
            if let Some((a, b, aa, bb)) = bot_status(world) {
                let big_view = s.step == Step::CaptureLarge;
                let viewed = if big_view { &b } else { &a };
                let actual = if big_view { bb } else { aa };
                // The three-second render dwell has already happened on the
                // stationary, unassigned robot. Require current near terrain,
                // real work and direct removal again at the actual screenshot,
                // without missing the large robot's initial active segment.
                if robot_view_ready(world, viewed) && actual > 0.1 && viewed.working && s.age() >= 3
                {
                    let grid = world.resource::<PlanetGrid>();
                    info!(
                        "REVIEW E74 LIVE robot loaded, near terrain ready hex={:?} active_frames={}",
                        grid.hex_at(viewed.pos),
                        s.age()
                    );
                    log_bots(
                        world,
                        if big_view {
                            "large screenshot"
                        } else {
                            "small screenshot"
                        },
                    );
                    shot(
                        world,
                        s,
                        if big_view { "" } else { "small" },
                        if big_view {
                            Step::Complete
                        } else {
                            Step::PrepareLarge
                        },
                    );
                }
            }
        }
        _ => {}
    }
    if matches!(
        s.step,
        Step::BuySmall | Step::BuyLarge | Step::AssignSmall | Step::AssignLarge
    ) && s.age() > 240
    {
        fail(world, s, "real robot buy/assign did not confirm");
    }
}
fn layout_battery(world: &World) -> Option<Layout> {
    let grid = world.resource::<PlanetGrid>();
    let base = world.resource::<HomeBase>();
    let gas = world.resource::<GasNetwork>();
    let values = world.resource::<Balancing>();
    let r = grid.radius();
    let clearance = values.versorgung.bauabstand_m;
    for field in gas.fields.iter().filter(|f| f.revealed) {
        let up = field.pos.normalize();
        let outward = (up - base.anchor)
            .reject_from_normalized(up)
            .normalize_or(up.any_orthonormal_vector());
        for i in 0..16 {
            let angle = i as f64 * std::f64::consts::TAU / 16.;
            let f = (outward * angle.cos() + up.cross(outward) * angle.sin()).normalize();
            let l = Layout {
                field: field.id,
                up,
                right: f.cross(up).normalize(),
                forward: f,
                radius: r,
            };
            let sites = CELLS
                .iter()
                .copied()
                .chain([(STORE_X, STORE_Z), SHIP_SITE, SHIP_BUYER]);
            if sites.into_iter().all(|(x, z)| {
                let p = l.point(x, z, 0.);
                // One coherent open patch. Keep both short solar cables
                // and the much larger ship hull safely away from the station.
                !base.reserves_surface(p, clearance + 15.)
                    && gas
                        .fields
                        .iter()
                        .filter(|f| f.revealed)
                        .all(|f| f.pos.distance(p) > clearance + 1.)
            }) {
                return Some(l);
            }
        }
    }
    None
}
fn count_cells(world: &World, id: BuildingId) -> usize {
    world
        .resource::<Buildings>()
        .all
        .values()
        .filter(|b| b.kind == BuildKind::Solarzelle { speicher: id })
        .count()
}
fn battery_values(world: &World, id: BuildingId) -> (f64, f64, f64, usize) {
    let p = world.resource::<PowerNetwork>();
    let cap = world.resource::<Balancing>().versorgung.speicher_kwh;
    let stored = p.stored_kwh.get(&id).copied().unwrap_or(0.);
    let sent = p.delivered_kwh.get(&id).copied().unwrap_or(0.);
    let solar = world.resource::<SolarFlow>().0.len();
    (stored, cap, sent, solar)
}
fn log_battery(world: &World, id: BuildingId, caption: &str) {
    let (stored, cap, sent, solar) = battery_values(world, id);
    let e = world.resource::<Evidence>();
    let total = e.delivered_kwh.get(&id).copied().unwrap_or(0.);
    let vtime = world.resource::<Time<Virtual>>();
    let ship = world
        .resource::<Fleet>()
        .all
        .values()
        .find(|v| v.kind == VehicleKind::Raumschiff)
        .map(|v| (v.id, v.energy, v.working, v.speed, v.flying));
    info!(
        "REVIEW E74 LIVE battery {caption}: stored_kwh={stored:.6}/{cap:.3} delivered_tick={sent:.6} delivered_total={total:.6} active_solar={solar} cells={} fixed_ticks={} charge_ticks={} time_speed={} ship={ship:?}",
        count_cells(world, id),
        e.ticks,
        e.charging_ticks,
        vtime.relative_speed()
    );
}
fn ship(world: &World) -> Option<crate::vehicles::fleet::Vehicle> {
    world
        .resource::<Fleet>()
        .all
        .values()
        .find(|v| v.kind == VehicleKind::Raumschiff)
        .cloned()
}
fn do_ship_work(world: &mut World) {
    // Existing actual drive order; stationary hover consumes the real device
    // energy, and charge_ships draws from the real storage next fixed tick.
    queue(
        world,
        ActionKind::Drive(DriveIntent {
            work: true,
            ..default()
        }),
    );
}
fn battery(world: &mut World, s: &mut Live, l: Layout) {
    storage_camera(world, l);
    if s.step == Step::Storage {
        if let Some(id) = store_at(world, l, STORE_X, STORE_Z) {
            s.storage = Some(id);
            for (x, z) in CELLS {
                put(world, l, BuildKind::Solarzelle { speicher: id }, x, z);
            }
            s.next(Step::Cells);
        } else if s.age() > 240 {
            fail(world, s, "storage purchase rejected or missing");
        }
        return;
    }
    let Some(id) = s.storage else {
        fail(world, s, "storage missing");
        return;
    };
    let (stored, cap, sent, _solar) = battery_values(world, id);
    match s.step {
        Step::Cells => {
            if count_cells(world, id) == CELLS.len() && storage_ready(world, id) {
                log_battery(world, id, "real placements");
                set_speed(world, s, FAST_FORWARD);
                s.next(Step::ChargeMedium);
            } else if s.age() > 360 {
                fail(world, s, "ten real solar purchases or live model failed");
            }
        }
        Step::ChargeMedium => {
            if stored >= cap * 0.5 {
                set_speed(world, s, 1.);
                s.next(Step::Medium);
            }
        }
        Step::Medium => {
            if s.age() > 6 && stored >= cap * 0.49 && stored < cap * 0.55 {
                log_battery(world, id, "medium screenshot");
                shot(world, s, "medium", Step::ChargeFull);
            }
        }
        Step::ChargeFull => {
            set_speed(world, s, FAST_FORWARD);
            if stored >= cap - 0.00001 {
                set_speed(world, s, 1.);
                s.next(Step::Full);
            }
        }
        Step::Full => {
            if s.age() > 6 && stored >= cap - 0.00001 {
                log_battery(world, id, "full screenshot");
                shot(world, s, "full", Step::ShipBuy);
            }
        }
        Step::ShipBuy => {
            if s.age() == 1 {
                stand(world, l, l.point(SHIP_BUYER.0, SHIP_BUYER.1, 0.));
                super::buy(
                    world,
                    l,
                    Category::Fahrzeug,
                    "raumschiff",
                    SHIP_SITE.0,
                    SHIP_SITE.1,
                );
            }
            if let Some(v) = ship(world) {
                if (v.pos.length() - l.radius - 5.).abs() < 0.05 {
                    let pos = (v.pos.normalize() * l.radius + l.right * 10.).normalize() * l.radius;
                    stand(world, l, pos);
                    queue(world, ActionKind::EnterVehicle(v.id));
                    s.next(Step::ShipEntry);
                }
            } else if s.age() > 360 {
                fail(world, s, "ship purchase rejected or missing");
            }
        }
        Step::ShipEntry => {
            if world
                .resource::<Players>()
                .get(world.resource::<LocalPlayer>().0)
                .is_some_and(|p| p.vehicle.is_some())
            {
                do_ship_work(world);
                s.next(Step::ShipWork);
            } else if s.age() > 240 {
                fail(world, s, "normal ship entry rejected");
            }
        }
        Step::ShipWork => {
            do_ship_work(world);
            let total = world
                .resource::<Evidence>()
                .delivered_kwh
                .get(&id)
                .copied()
                .unwrap_or(0.);
            // Actual net loss, not merely an instantaneous simultaneous charge
            // and discharge. 10x 100 kW < actual 1.2 MW work-device draw.
            if let Some(v) = ship(world)
                && v.working
                && sent > 0.
                && total > 0.12
                && stored < cap - 0.02
                && ship_ready(world, v.id)
                && storage_ready(world, id)
            {
                log_battery(world, id, "discharge screenshot");
                shot(world, s, "", Step::Complete);
            }
        }
        _ => {}
    }
    if s.frame % 300 == 0 && s.clock_speed > 1. {
        log_battery(world, id, "solar fixed-tick precharge");
    }
}
fn review(world: &mut World) {
    world.resource_scope(|world, s: Mut<Live>| {
        let mut s = s;
        if matches!(s.step, Step::Complete | Step::Failed) {
            return;
        }
        s.frame += 1;
        let wall_limit = if s.case == Case::Battery { 85. } else { 32. };
        if s.frame >= MAX_FRAME || s.start.elapsed().as_secs_f64() > wall_limit {
            fail(
                world,
                &mut s,
                "bounded acceptance timeout, no successful evidence asserted",
            );
            return;
        }
        if *world.resource::<State<GameState>>().get() != GameState::Playing
            || *world.resource::<Role>() != Role::Solo
        {
            return;
        }
        if world
            .resource::<Players>()
            .get(world.resource::<LocalPlayer>().0)
            .is_none()
        {
            return;
        }
        if s.step == Step::Setup {
            if s.frame < 12 {
                return;
            }
            if !fresh(world) {
                fail(world, &mut s, "not a fresh isolated solo round");
                return;
            }
            let layout = if s.case == Case::Battery {
                layout_battery(world)
            } else {
                super::choose_layout(world)
            };
            let Some(l) = layout else {
                fail(world, &mut s, "no valid layout");
                return;
            };
            s.layout = Some(l);
            world.resource_mut::<Ledger>().money = 1_000_000_000.;
            info!(
                "REVIEW E74 LIVE fresh isolated budget case={:?} (ordinary purchases)",
                s.case
            );
            match s.case {
                Case::Robots => {
                    let (a, b) = {
                        let v = world.resource::<Balancing>();
                        (
                            v.automatisierung.kleiner_roboter.breite_m,
                            v.automatisierung.grosser_roboter.breite_m,
                        )
                    };
                    let Some(small) = robot_site(world, l, a, None) else {
                        fail(world, &mut s, "no small robot start near real lane");
                        return;
                    };
                    let Some(big) = robot_site(world, l, b, Some(small.hex)) else {
                        fail(world, &mut s, "no large robot start near real lane");
                        return;
                    };
                    s.sites = Some([small, big]);
                    buy_bot(world, l, small, "kleiner_roboter");
                    s.next(Step::BuySmall);
                }
                Case::Battery => {
                    stand(world, l, l.point(0., 49., 0.));
                    put(world, l, BuildKind::Speicher, STORE_X, STORE_Z);
                    s.next(Step::Storage);
                }
            }
            return;
        }
        let Some(l) = s.layout else {
            return;
        };
        if let Some((path, next)) = s.pending.clone() {
            if s.case == Case::Battery {
                storage_camera(world, l);
                if s.step == Step::ShipWork {
                    do_ship_work(world);
                }
            } else if let Some(r) = robot(
                world,
                matches!(s.step, Step::CaptureLarge | Step::PrepareLarge),
            ) {
                robot_camera(world, &r);
            }
            if path.metadata().is_ok_and(|m| m.len() > 1024) {
                s.pending = None;
                s.next(next);
                if next == Step::Complete {
                    set_speed(world, &mut s, 1.);
                    info!(
                        "REVIEW E74 LIVE PASSED {:?}: verified native capture(s), wall_s={:.3}",
                        s.case,
                        s.start.elapsed().as_secs_f64()
                    );
                    world.write_message(AppExit::Success);
                // Subsequent step gets its own fresh frame (e.g. ship purchase).
                } else {
                    s.since = s.frame;
                }
            } else if s.age() > 300 {
                fail(world, &mut s, "native capture timed out");
            }
            return;
        }
        match s.case {
            Case::Robots => robots(world, &mut s, l),
            Case::Battery => battery(world, &mut s, l),
        }
    });
}
