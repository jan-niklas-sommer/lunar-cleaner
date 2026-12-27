//! E112 bounded native R2000 midgame benchmark, isolated Solo teststand.
//! No fabricated wallet, ghost fleet, fake partner, model or network traffic.
//! E109's actual site survey+checked E97 funding precede ordinary paid Place,
//! Buy, Assign, Enter and Drive. Observe real resource/volume receipts and
//! native frame timing; actual local V4 write/load checked separately.
use crate::{
    automation::{drivers::Helpers, robots::Robots, routes::SweepRoute},
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    fx::machines::MachineSupply,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{registry::ModelReady, supply::BuildingVisualId, transport::VehicleModel},
    planet::{grid::PlanetGrid, ice::IceWorld, volume_view::review_volume_surface_ready},
    player::controller::LocalBody,
    session::{
        GameState, LocalPlayer, Outbox, Players, Replication, Role, RoundInfo, SimSet,
        SnapshotEpoch, TickHits, TickVolume, types::*,
    },
    supply::{
        gas::{GasFlow, GasNetwork},
        placement::{Buildings, surface_distance},
        solar::{PowerNetwork, SolarFlow},
    },
    tools::use_tool::{ToolFrame, travel},
    vehicles::{
        fleet::{Fleet, VehicleKind, tangent},
        terrain_contact::{VolumeContact, parking_pose, traverse_ground, vehicle_parking_pose},
    },
    volume_machine_review::{Site, clear_disc, utility_setup_hits, utility_site},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    diagnostic::{DiagnosticsStore, SystemInformationDiagnosticsPlugin as Sys},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Instant,
};
const SEED: u64 = 42;
const SAMPLE_S: f64 = 30.;
const MAX_FRAME_SAMPLES: usize = 6000;
#[derive(Clone, Copy, Debug)]
struct WorkSite {
    host: DVec3,
    helper: DVec3,
    small: DVec3,
    large: DVec3,
    heading: DVec3,
    gas: DVec3,
}
#[derive(Clone, Copy, Debug)]
struct Plan {
    utility: Site,
    work: WorkSite,
    view: Shot,
}
#[derive(Clone, Copy, Debug)]
struct Shot {
    eye: DVec3,
    target: DVec3,
    up: DVec3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Setup,
    StartBaseline,
    Prepare,
    PreparedBaseline,
    Build,
    Buy,
    Assign,
    Board,
    Warm,
    Measure,
    Brake,
    Save,
    Reload,
    Finish,
}
#[derive(Default, Debug)]
struct Frames {
    ms: Vec<f64>,
    ram_max_gib: Option<f64>,
    cpu_sum: f64,
    cpu_samples: u64,
    gpu_max_ms: Option<f64>,
    last_diag: f64,
}
impl Frames {
    fn sample(&mut self, world: &World, now: f64) {
        let dt = world.resource::<Time<Real>>().delta_secs_f64() * 1000.;
        if dt.is_finite() && dt > 0. && self.ms.len() < MAX_FRAME_SAMPLES {
            self.ms.push(dt);
        }
        if now - self.last_diag < 0.7 {
            return;
        }
        self.last_diag = now;
        if let Some(store) = world.get_resource::<DiagnosticsStore>() {
            let get = |key: &bevy::diagnostic::DiagnosticPath| {
                store
                    .get(key)
                    .and_then(|d| d.measurement())
                    .filter(|m| {
                        m.time.elapsed().as_secs_f64() <= 3. && m.value.is_finite() && m.value >= 0.
                    })
                    .map(|m| m.value)
            };
            if let Some(ram) = get(&Sys::PROCESS_MEM_USAGE).filter(|x| *x > 0.) {
                self.ram_max_gib = Some(self.ram_max_gib.map_or(ram, |m| m.max(ram)));
            }
            if let Some(cpu) = get(&Sys::PROCESS_CPU_USAGE) {
                self.cpu_sum += cpu;
                self.cpu_samples += 1;
            }
            if let Some(gpu) = store
                .iter()
                .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
                .and_then(|d| get(d.path()))
                .filter(|x| *x > 0.)
            {
                self.gpu_max_ms = Some(self.gpu_max_ms.map_or(gpu, |m| m.max(gpu)));
            }
        }
    }
    fn report(&self, label: &str, elapsed: f64) -> Result<(), String> {
        if self.ms.len() < 60 {
            return Err(format!("insufficient native frame samples {label}"));
        }
        let mut v = self.ms.clone();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let pct = |p: f64| {
            v[((p * n as f64).ceil() as usize)
                .saturating_sub(1)
                .min(n - 1)]
        };
        info!(
            "E112_MIDGAME_FRAMES phase={label} frames={n} elapsed_s={elapsed:.6} p50_ms={:.5} p95_ms={:.5} p99_ms={:.5} max_ms={:.5} mean_ms={:.5} sampled_peak_process_ram_gib={:?} sampled_process_cpu_mean_percent={:?} cpu_samples={} measured_gpu_graph_peak_ms={:?} network=None_local_solo",
            pct(0.5),
            pct(0.95),
            pct(0.99),
            v[n - 1],
            v.iter().sum::<f64>() / n as f64,
            self.ram_max_gib,
            (self.cpu_samples > 0).then(|| self.cpu_sum / self.cpu_samples as f64),
            self.cpu_samples,
            self.gpu_max_ms
        );
        Ok(())
    }
}
#[derive(Default, Debug)]
struct Worker {
    last: Option<DVec3>,
    travel_m: f64,
    moving_work_ticks: u64,
    direct: [f64; 8],
    positive_ticks: u64,
}
#[derive(Default, Debug)]
struct LoadEvidence {
    ticks: u64,
    positive_ticks: u64,
    workers: BTreeMap<Cause, Worker>,
    gas_flow_ticks: u64,
    solar_flow_ticks: u64,
    gas_l: f64,
    peak_patches: usize,
    peak_owned_bytes: usize,
}
#[derive(Resource)]
struct Review {
    phase: Phase,
    boot: Instant,
    since: f64,
    out: PathBuf,
    plan: Option<Plan>,
    stage: u8,
    sent: bool,
    frames: Frames,
    evidence: LoadEvidence,
    host: Option<VehicleId>,
    helper: Option<VehicleId>,
    small: Option<RobotId>,
    large: Option<RobotId>,
    start_mass: f64,
    start_earned: f64,
    start_storage: f64,
    start_pos: DVec3,
    start_forward: DVec3,
    travel_sign: f32,
    last_turn: f64,
    live_picture: bool,
    saved_mass: f64,
    saved_earned: f64,
    saved_seq: Option<u64>,
    prep_utility: Option<Site>,
    prep_gas: Option<DVec3>,
    setup_hits: Vec<SurfaceHit>,
    setup_pending: Option<String>,
    setup_count: usize,
    setup_mass: f64,
    setup_earned: f64,
    setup_since: f64,
    setup_receipt: Option<(u64, usize)>,
    funding_fields: BTreeSet<HexId>,
}
impl Review {
    fn new(out: PathBuf) -> Self {
        Self {
            phase: Phase::Setup,
            boot: Instant::now(),
            since: 0.,
            out,
            plan: None,
            stage: 0,
            sent: false,
            frames: default(),
            evidence: default(),
            host: None,
            helper: None,
            small: None,
            large: None,
            start_mass: 0.,
            start_earned: 0.,
            start_storage: 0.,
            start_pos: DVec3::ZERO,
            start_forward: DVec3::ZERO,
            travel_sign: 1.,
            last_turn: 0.,
            live_picture: false,
            saved_mass: 0.,
            saved_earned: 0.,
            saved_seq: None,
            prep_utility: None,
            prep_gas: None,
            setup_hits: vec![],
            setup_pending: None,
            setup_count: 0,
            setup_mass: 0.,
            setup_earned: 0.,
            setup_since: 0.,
            setup_receipt: None,
            funding_fields: BTreeSet::new(),
        }
    }
    fn next(&mut self, p: Phase, now: f64) {
        self.phase = p;
        self.since = now;
        self.stage = 0;
        self.sent = false;
        info!("E112_MIDGAME_STAGE {p:?}");
    }
}
fn player(world: &World) -> Result<crate::session::PlayerState, String> {
    world
        .resource::<Players>()
        .get(world.resource::<LocalPlayer>().0)
        .cloned()
        .ok_or("local player absent".into())
}
fn queue(world: &mut World, kind: ActionKind) {
    world.resource_mut::<Outbox>().push(kind);
}
fn snap(world: &mut World, dir: DVec3, heading: DVec3) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().ok_or("no volume")?;
    let radius = v.outer_radius(grid, dir).ok_or("no real staging surface")?;
    let pose = PlayerPose {
        pos: dir.normalize() * radius,
        look: tangent(heading, dir.normalize()),
    };
    let id = world.resource::<LocalPlayer>().0;
    let mut players = world.resource_mut::<Players>();
    let p = players.get_mut(id).ok_or("no player")?;
    if p.vehicle.is_some() {
        return Err("cannot relocate seated player".into());
    }
    p.pose = pose;
    p.reset_motion(radius);
    p.using_tool = false;
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    Ok(())
}
fn camera(world: &mut World, shot: Shot) {
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut t) = q.single_mut(world) {
        *t = Transform::from_translation(render_translation(shot.eye, origin))
            .looking_at(render_translation(shot.target, origin), shot.up.as_vec3());
    }
}
fn ready(world: &mut World, at: DVec3) -> bool {
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
    let Ok(t) = q.single(world) else {
        return false;
    };
    let eye = origin + t.translation.as_dvec3();
    let grid = world.resource::<PlanetGrid>();
    review_volume_surface_ready(world, grid.hex_at(at))
        && review_volume_surface_ready(world, grid.hex_at(eye))
}
fn picture(world: &mut World, path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err("nonfresh native picture".into());
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.to_owned()));
    Ok(())
}
fn written(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() > 1024)
}
/// A slow robot does not start heating immediately: its production SweepRoute
/// first drives to an outer field lane with heat off. A site cannot be chosen
/// solely because its parking support is valid. Preview the real first approach
/// and work leg read-only, before any paid purchase. No route, actor, terrain or
/// receipt is installed by this survey; the actual FixedUpdate proof is still
/// mandatory for all four workers.
fn survey_small_robot(
    world: &World,
    nominal: DVec3,
    host: DVec3,
    helper: DVec3,
    large: DVec3,
    heading: DVec3,
    has_room: impl Fn(DVec3, f64) -> bool,
) -> Option<DVec3> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let v = ice.volume()?;
    let contact = VolumeContact { grid, volume: v };
    let b = world.resource::<Balancing>();
    let s = &b.automatisierung.kleiner_roboter;
    let spec = v
        .profile
        .strata
        .fahrwerk
        .robot("kleiner_roboter", s.breite_m)?;
    let radius = grid.radius();
    let valid_site = |d: DVec3| {
        surface_distance(host, d, radius) <= 90.
            && [host, helper, large]
                .into_iter()
                .all(|other| surface_distance(other, d, radius) > 9.)
            && has_room(d, s.breite_m * 0.5 + 1.)
            && v.sample(grid, d).is_ok_and(|at| {
                at.remaining_m > 0.02
                    && at
                        .material
                        .is_some_and(|m| v.profile.material(m).efficiency(ToolFamily::Robot) > 0.)
            })
    };
    let mut seeds = vec![nominal];
    let east = heading
        .reject_from_normalized(host)
        .normalize_or(host.any_orthonormal_vector());
    let north = host.cross(east).normalize();
    for distance in [18., 30., 44., 60., 75.] {
        for k in 0..12 {
            let a = f64::from(k) * std::f64::consts::TAU / 12.;
            seeds.push(travel(
                host,
                east * a.cos() + north * a.sin(),
                distance,
                radius,
            ));
        }
    }
    let mut attempted = BTreeSet::new();
    for seed in seeds {
        let hex = grid.hex_at(seed);
        let local = grid.to_local(hex, seed);
        if !attempted.insert((hex, local.x >= 0., local.y >= 0.))
            || attempted.len() > 24
            || ice.is_complete(hex)
        {
            continue;
        }
        let mut plan = SweepRoute::new(hex, s.breite_m);
        plan.set_family(ToolFamily::Robot);
        let Some((aim, _)) = plan.target(grid, ice, seed * radius) else {
            continue;
        };
        // The lane's geometric endpoint may sit just outside its assigned hex
        // (part extension by spacing). Survey nearby in-field supports toward
        // the actual center and along the endpoint, not an arbitrary new route.
        let aim = aim.normalize();
        if surface_distance(host, aim, radius) > 95. {
            continue;
        }
        let inward = tangent(grid.center(hex), aim);
        let side = inward.cross(aim).normalize_or(aim.any_orthonormal_vector());
        let mut candidates = vec![seed, aim];
        for offset in [0.35, 0.75, 1.5, 2.5, 4., 6.] {
            for bias in [0., -0.55, 0.55] {
                let f = (inward + side * bias).normalize_or(inward);
                candidates.push(travel(aim, f, offset, radius));
            }
        }
        candidates.sort_by(|a, b| {
            surface_distance(*a, aim, radius).total_cmp(&surface_distance(*b, aim, radius))
        });
        for d in candidates {
            if grid.hex_at(d) != hex || !valid_site(d) {
                continue;
            }
            let mut f = tangent(heading, d);
            let Some(mut pos) = parking_pose(&contact, &spec, d, f) else {
                continue;
            };
            let mut route = SweepRoute::new(hex, s.breite_m);
            route.set_family(ToolFamily::Robot);
            let Some((start, _)) = route.target(grid, ice, pos) else {
                continue;
            };
            // Short viable approach and >=1 m of exposed, supported work over
            // the actual material. Forecast uses unchanged world/route and
            // existing movement support; only real later E97 work can pay.
            let approach = surface_distance(pos, start, radius);
            if approach > 4.5 {
                continue;
            }
            let mut work_m = 0.;
            for _ in 0..120 {
                let Some((target, work)) = route.target(grid, ice, pos) else {
                    break;
                };
                let up = pos.normalize();
                let length = surface_distance(pos, target, radius);
                let step = (s.tempo_m_pro_s / 30.).min(length);
                if step <= f64::EPSILON {
                    break;
                }
                let forward = tangent(target, up);
                let next = travel(up, forward, step, radius);
                let wanted_forward = tangent(forward, next);
                let accepted = traverse_ground(
                    &contact,
                    &spec,
                    pos,
                    f,
                    next * radius,
                    wanted_forward,
                    1. / 30.,
                    v.profile.strata.fahrwerk.absinken_m_pro_s,
                );
                if !accepted.supported || accepted.blocked.is_some() {
                    break;
                }
                let moved = surface_distance(pos, accepted.pos, radius);
                if moved <= 1e-5 {
                    break;
                }
                if work
                    && v.sample(grid, accepted.pos.normalize()).is_ok_and(|at| {
                        at.remaining_m > 0.02
                            && at.material.is_some_and(|m| {
                                v.profile.material(m).efficiency(ToolFamily::Robot) > 0.
                            })
                    })
                {
                    work_m += moved;
                }
                pos = accepted.pos;
                f = accepted.forward;
                if work_m >= 1. {
                    info!(
                        "E112_MIDGAME_SMALL_SURVEY hex={} park={d:?} preview_approach_m={approach:.4} preview_supported_work_m={work_m:.4} actual_proof_pending=true",
                        hex.0
                    );
                    #[cfg(test)]
                    println!(
                        "E112 functional small survey hex={} park={d:?} approach={approach:.4} preview_supported_work={work_m:.4}",
                        hex.0
                    );
                    return Some(d);
                }
            }
        }
    }
    None
}
fn work_site(world: &World, utility: Site, gas: DVec3) -> Result<WorkSite, String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let home = world.resource::<HomeBase>();
    let values = world.resource::<Balancing>();
    let r = grid.radius();
    let contact = VolumeContact { grid, volume: v };
    let room = |d: DVec3, m: f64| {
        !home.reserves_surface(d * r, m)
            && [gas, utility.store, utility.solar]
                .iter()
                .all(|&b| surface_distance(d, b, r) > m + 2.)
    };
    let shallow = |d: DVec3| {
        v.sample(grid, d)
            .is_ok_and(|s| s.remaining_m > 0.02 && s.remaining_m < 0.32 && s.normal.dot(d) > 0.98)
    };
    let valid_vehicle = |d: DVec3, f: DVec3| {
        room(d, VehicleKind::Unimog.hull_radius_m() + 1.)
            && shallow(d)
            && vehicle_parking_pose(&contact, VehicleKind::Unimog, d, f).is_some()
    };
    let valid_robot = |d: DVec3, f: DVec3, key: &str, w: f64| {
        room(d, w / 2. + 1.)
            && shallow(d)
            && v.profile
                .strata
                .fahrwerk
                .robot(key, w)
                .is_some_and(|s| parking_pose(&contact, &s, d, f).is_some())
    };
    let mut points = Vec::new();
    for length in [24., 22., 26., 28., 30., 32.] {
        for k in 0..24 {
            let a = f64::from(k) * std::f64::consts::TAU / 24.;
            let side = home.right() * a.cos() + home.forward * a.sin();
            let d = travel(home.anchor, side, length, r);
            points.push(d);
        }
    }
    points.sort_by(|a, b| surface_distance(*a, gas, r).total_cmp(&surface_distance(*b, gas, r)));
    for host in points {
        if surface_distance(host, gas, r) > values.versorgung.versorgungsradius_m - 5. {
            continue;
        }
        for k in 0..8 {
            let a = f64::from(k) * std::f64::consts::TAU / 8.;
            let forward = tangent(home.forward * a.cos() + home.right() * a.sin(), host);
            let right = forward.cross(host).normalize();
            // Buyer position and probable legal parking/continuous shallow lane.
            if !valid_vehicle(host, forward)
                || !(0..=4).all(|i| {
                    let d = travel(host, forward, 2.5 * f64::from(i), r);
                    valid_vehicle(d, tangent(forward, d))
                })
            {
                continue;
            }
            for sign in [-1., 1.] {
                let helper = travel(host, right * sign, 10., r);
                let small = travel(host, -forward, 6., r);
                let large = travel(helper, -forward, 6., r);
                if !valid_vehicle(helper, tangent(forward, helper))
                    || !valid_robot(
                        small,
                        tangent(forward, small),
                        "kleiner_roboter",
                        values.automatisierung.kleiner_roboter.breite_m,
                    )
                    || !valid_robot(
                        large,
                        tangent(forward, large),
                        "grosser_roboter",
                        values.automatisierung.grosser_roboter.breite_m,
                    )
                {
                    continue;
                }
                if surface_distance(helper, gas, r) > values.versorgung.versorgungsradius_m + 5. {
                    continue;
                }
                let Some(small) =
                    survey_small_robot(world, small, host, helper, large, forward, room)
                else {
                    return Err("no nearby real supported small robot work-leg approach after bounded survey".into());
                };
                return Ok(WorkSite {
                    host,
                    helper,
                    small,
                    large,
                    heading: forward,
                    gas,
                });
            }
        }
    }
    Err("no real shallow starter fleet site near actual gas/foundation".into())
}
fn queue_setup(
    world: &World,
    r: &mut Review,
    mut hits: Vec<SurfaceHit>,
    label: String,
    now: f64,
) -> Result<(), String> {
    if hits.is_empty() || hits.iter().any(|s| s.thermal.is_none()) || r.setup_pending.is_some() {
        return Err("invalid actual thermal setup queue".into());
    }
    // Normal TickHits -> E97 -> TickVolume -> E101 + E22 reveal/dirty. A Dev
    // source makes this explicitly accelerated local preparation, not a
    // fictitious connected guest and not a manufactured aftermath receipt.
    for h in &mut hits {
        h.cause = Cause::Dev;
    }
    r.setup_count = hits.len();
    r.setup_hits = hits;
    r.setup_mass = world.resource::<IceWorld>().volume().unwrap().removed_m3();
    r.setup_earned = world.resource::<Ledger>().earned;
    r.setup_since = now;
    r.setup_pending = Some(label);
    r.setup_receipt = None;
    Ok(())
}
fn seed_setup(role: Res<Role>, mut r: ResMut<Review>, mut hits: ResMut<TickHits>) {
    if *role == Role::Solo && r.phase == Phase::Prepare {
        hits.0.append(&mut r.setup_hits);
    }
}
fn prepare(world: &mut World, r: &mut Review, now: f64) -> Result<Option<Plan>, String> {
    if r.prep_utility.is_none() {
        let utility = utility_site(world).ok_or("no genuine E109 gas/power survey")?;
        let gas = world
            .resource::<GasNetwork>()
            .fields
            .first()
            .ok_or("no real starter gas")?
            .pos
            .normalize();
        let mut cuts = utility_setup_hits(world, utility);
        cuts.push(clear_disc(world, gas, 2.5, 4096.));
        r.prep_utility = Some(utility);
        r.prep_gas = Some(gas);
        queue_setup(
            world,
            r,
            cuts,
            "real surveyed pipe, separate solar + starter foundation".into(),
            now,
        )?;
        return Ok(None);
    }
    if let Some(label) = r.setup_pending.as_ref() {
        let Some((seq, deltas)) = r.setup_receipt else {
            if now - r.setup_since > 15. {
                return Err(format!("actual Dev prep receipt timed out {label}"));
            }
            return Ok(None);
        };
        let mass = world.resource::<IceWorld>().volume().unwrap().removed_m3() - r.setup_mass;
        let earned = world.resource::<Ledger>().earned - r.setup_earned;
        if mass <= 0. || earned <= 0. {
            return Err(format!(
                "actual checked prep yielded no volume/funds {label}"
            ));
        }
        info!(
            "E112_MIDGAME_PREP {label} actual_hits={} deltas={deltas} removed_delta_m3={mass:.6} earned_delta={earned:.6} receipt={seq}",
            r.setup_count
        );
        r.setup_pending = None;
        r.setup_receipt = None;
    }
    let utility = r.prep_utility.unwrap();
    let gas = r.prep_gas.unwrap();
    let cost = {
        let b = world.resource::<Balancing>();
        let s = &b.versorgung;
        2. * b.fahrzeuge["unimog"].preis
            + b.automatisierung.fahrzeughelfer.preis
            + b.automatisierung.kleiner_roboter.preis
            + b.automatisierung.grosser_roboter.preis
            + 2. * s.gasanschluss_preis
            + s.pipeline_preis_pro_m
                * surface_distance(
                    utility.from,
                    utility.to,
                    world.resource::<PlanetGrid>().radius(),
                )
            + s.speicher_preis
            + s.solarzelle_preis
    };

    if world.resource::<Ledger>().money < cost + 10. {
        if r.funding_fields.len() >= 4 {
            return Err(format!("real prep budget below paid fleet cost {cost:.2}"));
        }
        let grid = world.resource::<PlanetGrid>();
        let volume = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let radius = grid.radius();
        let mut fields = grid
            .ids()
            .filter(|h| {
                !r.funding_fields.contains(h)
                    && surface_distance(grid.center(*h), home.anchor, radius) > 150.
                    && surface_distance(grid.center(*h), utility.from, radius) > 18.
            })
            .collect::<Vec<_>>();
        fields.sort_by(|a, b| {
            surface_distance(grid.center(*a), utility.from, radius)
                .total_cmp(&surface_distance(grid.center(*b), utility.from, radius))
                .then(a.cmp(b))
        });
        let h = fields
            .into_iter()
            .take(100)
            .find(|h| {
                volume
                    .sample(grid, grid.center(*h))
                    .is_ok_and(|s| s.remaining_m > 0.7)
            })
            .ok_or("no genuine extra funding column")?;
        let dir = grid.center(h);
        r.funding_fields.insert(h);
        let hit = clear_disc(world, dir, 8., 4096.);
        let label = format!("scattered field {} attempt {}", h.0, r.funding_fields.len());
        queue_setup(world, r, vec![hit], label, now)?;
        return Ok(None);
    }
    if !world
        .resource::<GasNetwork>()
        .fields
        .iter()
        .any(|f| f.id == utility.field && f.revealed)
        || !world
            .resource::<GasNetwork>()
            .fields
            .first()
            .is_some_and(|f| f.revealed)
    {
        return Err("real E97 TickVolume did not reveal both actual gas sources".into());
    }
    let work = work_site(world, utility, gas)?;
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let center = (work.host + work.helper).normalize();
    let center = center * v.outer_radius(grid, center).ok_or("missing view ground")?;
    let up = center.normalize();
    let heading = tangent(work.heading, up);
    let view = Shot {
        eye: center + up * 23. + heading.cross(up) * 16. - heading * 10.,
        target: center,
        up,
    };
    info!(
        "E112_MIDGAME_PLAN real_required_cost={cost:.6} real_wallet={:.6} starter_gas={:?} work={work:?} natural_gas_field={} power_site={:?} grid_radius={} fields={}",
        world.resource::<Ledger>().money,
        work.gas,
        utility.field.0,
        utility.store,
        grid.radius(),
        grid.ids().count()
    );
    Ok(Some(Plan {
        utility,
        work,
        view,
    }))
}
fn locate(world: &World, kind: BuildKind) -> Option<BuildingId> {
    world
        .resource::<Buildings>()
        .all
        .values()
        .find(|b| b.kind == kind)
        .map(|b| b.id)
}
fn place_step(world: &mut World, r: &mut Review, p: Plan, now: f64) -> Result<(), String> {
    let s = p.utility;
    let (kind, at, heading) = match r.stage {
        0 => (
            BuildKind::Gasanschluss { field: s.field },
            s.from,
            s.heading,
        ),
        1 => (
            BuildKind::Pipeline {
                from: locate(world, BuildKind::Gasanschluss { field: s.field })
                    .ok_or("no paid natural source")?,
            },
            s.to,
            s.heading,
        ),
        2 => (BuildKind::Speicher, s.store, s.power_heading),
        3 => (
            BuildKind::Solarzelle {
                speicher: locate(world, BuildKind::Speicher).ok_or("no paid storage")?,
            },
            s.solar,
            s.power_heading,
        ),
        4 => (
            BuildKind::Gasanschluss {
                field: GasFieldId(0),
            },
            p.work.gas,
            p.work.heading,
        ),
        _ => {
            r.next(Phase::Buy, now);
            return Ok(());
        }
    };
    if locate(world, kind).is_some() {
        r.stage += 1;
        r.sent = false;
        r.since = now;
        return Ok(());
    }
    if !r.sent {
        if matches!(kind, BuildKind::Gasanschluss { .. }) {
            let BuildKind::Gasanschluss { field } = kind else {
                unreachable!()
            };
            if !world
                .resource::<GasNetwork>()
                .fields
                .iter()
                .any(|f| f.id == field && f.revealed)
            {
                return Ok(());
            }
        }
        snap(world, at, heading)?;
        let at = at * world.resource::<PlanetGrid>().radius();
        queue(world, ActionKind::Place { kind, at, heading });
        r.sent = true;
    } else if now - r.since > 5. {
        return Err(format!("ordinary building Place not confirmed {kind:?}"));
    }
    Ok(())
}
fn buy_step(world: &mut World, r: &mut Review, p: Plan, now: f64) -> Result<(), String> {
    let w = p.work;
    let (key, cat, at, done) = match r.stage {
        0 => (
            "unimog",
            Category::Fahrzeug,
            w.host,
            world.resource::<Fleet>().all.len() >= 1,
        ),
        1 => (
            "unimog",
            Category::Fahrzeug,
            w.helper,
            world.resource::<Fleet>().all.len() >= 2,
        ),
        2 => (
            "fahrzeughelfer",
            Category::Helfer,
            w.helper,
            world.resource::<Helpers>().owned >= 1,
        ),
        3 => (
            "kleiner_roboter",
            Category::Roboter,
            w.small,
            world
                .resource::<Robots>()
                .all
                .values()
                .any(|b| b.key == "kleiner_roboter"),
        ),
        4 => (
            "grosser_roboter",
            Category::Roboter,
            w.large,
            world
                .resource::<Robots>()
                .all
                .values()
                .any(|b| b.key == "grosser_roboter"),
        ),
        _ => {
            r.next(Phase::Assign, now);
            return Ok(());
        }
    };
    if done {
        if r.stage == 0 {
            r.host = world.resource::<Fleet>().all.keys().next().copied();
        }
        if r.stage == 1 {
            r.helper = world
                .resource::<Fleet>()
                .all
                .keys()
                .find(|&&id| Some(id) != r.host)
                .copied();
        }
        if r.stage == 3 {
            r.small = world
                .resource::<Robots>()
                .all
                .values()
                .find(|b| b.key == key)
                .map(|b| b.id);
        }
        if r.stage == 4 {
            r.large = world
                .resource::<Robots>()
                .all
                .values()
                .find(|b| b.key == key)
                .map(|b| b.id);
        }
        r.stage += 1;
        r.sent = false;
        r.since = now;
        return Ok(());
    }
    if !r.sent {
        let radius = world.resource::<PlanetGrid>().radius();
        // Request the surveyed site from outside the hull. The real purchase
        // chooses a legal parking spot; using the site as buyer feet would
        // instead push the vehicle ahead by its minimum stand-off.
        let buyer = if cat == Category::Fahrzeug {
            travel(
                at,
                -w.heading,
                VehicleKind::Unimog.hull_radius_m() + 1.2,
                radius,
            )
        } else {
            at
        };
        snap(world, buyer, w.heading)?;
        let at = at * radius;
        queue(
            world,
            ActionKind::Buy {
                item: ItemKey {
                    category: cat,
                    key: key.into(),
                },
                at,
            },
        );
        r.sent = true;
    } else if now - r.since > 5. {
        return Err(format!("ordinary catalog buy not confirmed {key}"));
    }
    Ok(())
}
fn assign_step(world: &mut World, r: &mut Review, now: f64) -> Result<(), String> {
    if r.stage >= 3 {
        r.next(Phase::Board, now);
        return Ok(());
    }
    let (at, heading, order, done) = if r.stage == 0 {
        let id = r.helper.ok_or("missing paid helper vehicle")?;
        let v = &world.resource::<Fleet>().all[&id];
        let hex = world.resource::<PlanetGrid>().hex_at(v.pos);
        (
            v.pos.normalize(),
            v.forward,
            ActionKind::AssignDriver {
                vehicle: id,
                hex: Some(hex),
            },
            world.resource::<Helpers>().assigned.get(&id) == Some(&hex),
        )
    } else {
        let id = (if r.stage == 1 { r.small } else { r.large }).ok_or("missing paid robot")?;
        let b = &world.resource::<Robots>().all[&id];
        let hex = world.resource::<PlanetGrid>().hex_at(b.pos);
        (
            b.pos.normalize(),
            b.forward,
            ActionKind::AssignRobot {
                robot: id,
                hex: Some(hex),
            },
            b.hex == Some(hex),
        )
    };
    if done {
        r.stage += 1;
        r.sent = false;
        r.since = now;
        return Ok(());
    }
    if !r.sent {
        snap(world, at, heading)?;
        queue(world, order);
        r.sent = true;
    } else if now - r.since > 5. {
        return Err("normal assignment was not accepted".into());
    }
    Ok(())
}
fn observe(
    mut r: ResMut<Review>,
    tick: Res<TickVolume>,
    fleet: Res<Fleet>,
    robots: Res<Robots>,
    supply: Res<MachineSupply>,
    gas: Res<GasFlow>,
    solar: Res<SolarFlow>,
    ice: Res<IceWorld>,
) {
    if r.phase == Phase::Prepare && r.setup_pending.is_some() && r.setup_receipt.is_none() {
        if let Some(receipt) = &tick.receipt {
            let n = tick
                .deltas
                .iter()
                .filter(|d| {
                    d.cause == Cause::Dev
                        && MaterialId::ALL.into_iter().any(|m| d.direct_m3(m) > 0.)
                })
                .count();
            if n > 0 {
                r.setup_receipt = Some((receipt.seq, n));
            }
        }
    }
    if r.phase != Phase::Measure {
        return;
    }
    let e = &mut r.evidence;
    e.ticks += 1;
    let mut positive = false;
    let mut paid = BTreeSet::new();
    for d in &tick.deltas {
        if !matches!(d.cause, Cause::Vehicle(_) | Cause::Robot(_)) {
            continue;
        }
        let w = e.workers.entry(d.cause).or_default();
        let mut any = false;
        for m in MaterialId::ALL {
            let x = d.direct_m3(m);
            w.direct[m.index()] += x;
            any |= x > 0.;
        }
        if any {
            paid.insert(d.cause);
            positive = true;
        }
    }
    for cause in paid {
        e.workers.entry(cause).or_default().positive_ticks += 1;
    }
    if positive {
        e.positive_ticks += 1;
    }
    for v in fleet.all.values() {
        let w = e.workers.entry(Cause::Vehicle(v.id)).or_default();
        let delta = w.last.map_or(0., |p| p.distance(v.pos));
        w.last = Some(v.pos);
        w.travel_m += delta;
        if delta > 1e-5 && v.working {
            w.moving_work_ticks += 1;
        }
    }
    for b in robots.all.values() {
        let w = e.workers.entry(Cause::Robot(b.id)).or_default();
        let delta = w.last.map_or(0., |p| p.distance(b.pos));
        w.last = Some(b.pos);
        w.travel_m += delta;
        if delta > 1e-5 && b.working {
            w.moving_work_ticks += 1;
        }
    }
    if !gas.0.is_empty() {
        e.gas_flow_ticks += 1;
    }
    if !solar.0.is_empty() {
        e.solar_flow_ticks += 1;
    }
    for (id, amount) in &supply.transferred {
        if fleet
            .all
            .get(id)
            .is_some_and(|v| v.kind == VehicleKind::Unimog)
            && amount.is_finite()
            && *amount > 0.
        {
            e.gas_l += amount;
        }
    }
    if e.ticks % 30 == 0 {
        if let Some(v) = ice.volume() {
            let stat = v.excavation.depth().stats();
            e.peak_patches = e.peak_patches.max(stat.patches);
            e.peak_owned_bytes = e.peak_owned_bytes.max(stat.owned_payload_bytes);
        }
    }
}
fn depth_fingerprint(world: &World) -> Result<(u64, usize, usize), String> {
    let v = world.resource::<IceWorld>().volume().ok_or("no volume")?;
    let depth = v.excavation.depth();
    let mut hash = 0xcbf29ce484222325u64;
    let mut count = 0;
    let mut bytes = 0;
    for k in depth.changed_keys() {
        let b = depth.snapshot_patch(k);
        count += 1;
        bytes += b.len();
        for x in k
            .hex
            .0
            .to_le_bytes()
            .into_iter()
            .chain(k.x.to_le_bytes())
            .chain(k.y.to_le_bytes())
            .chain(b)
        {
            hash = (hash ^ u64::from(x)).wrapping_mul(0x100000001b3);
        }
    }
    Ok((hash, count, bytes))
}
fn persistent(world: &World) -> BTreeMap<String, Vec<u8>> {
    Replication::encode_persistent(world)
        .into_iter()
        .filter(|s| s.key != "spieler")
        .map(|s| (s.key, s.data))
        .collect()
}
fn save_reload(world: &mut World, r: &mut Review) -> Result<(), String> {
    let path = r.out.join("midgame.eisplanet");
    if path.exists() {
        return Err("nonfresh save".into());
    }
    let before = depth_fingerprint(world)?;
    let resources = persistent(world);
    let v = world.resource::<IceWorld>().volume().unwrap();
    let profile = v.profile.clone();
    let seq = v.accounting.last_seq();
    let mass = v.removed_m3();
    let earned = world.resource::<Ledger>().earned;
    let money = world.resource::<Ledger>().money;
    let t = Instant::now();
    crate::save::save(world, &path)?;
    let save_s = t.elapsed().as_secs_f64();
    let size = path.metadata().map_err(|e| e.to_string())?.len();
    let t = Instant::now();
    let prepared = crate::save::load(world, &path)?;
    let validation_s = t.elapsed().as_secs_f64();
    let t = Instant::now();
    prepared.install(world, Role::Solo);
    let install_s = t.elapsed().as_secs_f64();
    let after = depth_fingerprint(world)?;
    let got = persistent(world);
    let v = world.resource::<IceWorld>().volume().unwrap();
    let changed = resources
        .iter()
        .filter(|(k, b)| got.get(*k) != Some(*b))
        .map(|(k, _)| k.clone())
        .collect::<Vec<_>>();
    if before != after
        || v.profile != profile
        || v.accounting.last_seq() != seq
        || (v.removed_m3() - mass).abs() > 1e-9
        || (world.resource::<Ledger>().earned - earned).abs() > 1e-9
        || (world.resource::<Ledger>().money - money).abs() > 1e-9
        || resources != got
        || world.resource::<TickVolume>().receipt.is_some()
    {
        return Err(format!(
            "actual save-install mismatch changed_persistent_resources={changed:?} depth_before={before:?} after={after:?}"
        ));
    }
    r.saved_mass = mass;
    r.saved_earned = earned;
    r.saved_seq = seq;
    info!(
        "E112_MIDGAME_SAVE actual_v4_bytes={size} save_s={save_s:.6} validate_load_s={validation_s:.6} install_s={install_s:.6} patch_count={} canonical_patch_bytes={} patch_fnv64={:016x} identical_persistent_states=true normalized_player_inputs_excluded=true profile_same=true receipt={seq:?} historic_tick_empty=true",
        before.1, before.2, before.0
    );
    Ok(())
}

pub(crate) fn install(app: &mut App) {
    if std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("volume:midgame") {
        return;
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let out = std::env::var_os("EISPLANET_MIDGAME_REVIEW_DIR").map(PathBuf::from);
    let allowed = args.iter().any(|a| a == "--solo")
        && args.iter().any(|a| a == "--volume")
        && args.iter().all(|a| a == "--solo" || a == "--volume")
        && std::env::var("EISPLANET_DEMO").as_deref() != Ok("1")
        && std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
        && out.as_ref().is_some_and(|p| {
            p.is_absolute() && p.is_dir() && p.read_dir().is_ok_and(|mut d| d.next().is_none())
        });
    if !allowed {
        app.add_systems(Startup,|mut exit:MessageWriter<AppExit>|{error!("E112_MIDGAME_FAILED explicit isolated solo/volume empty absolute output required, no generic PNG");exit.write(AppExit::error());});
        return;
    }
    if !app.is_plugin_added::<Sys>() {
        app.add_plugins(Sys);
    }
    app.insert_resource(Review::new(out.unwrap()))
        .add_systems(
            FixedUpdate,
            seed_setup
                .in_set(SimSet::Tools)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            FixedUpdate,
            observe
                .after(SimSet::Output)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(PostUpdate, frame.after(ToolFrame::Input));
}
fn drive(world: &mut World, sign: f32, work: bool) {
    queue(
        world,
        ActionKind::Drive(DriveIntent {
            throttle: sign,
            work,
            ..default()
        }),
    );
}
/// Releasing the pedal is coast/engine drag, not the service brake. Send
/// the same ordinary opposite-pedal request as a driver, taper near rest,
/// then require the actual authoritative neutral input before saving. No
/// direct mutation of speed, gearbox, movement or `working`.
fn brake_host(world: &mut World, host: VehicleId) -> Result<bool, String> {
    let v = world
        .resource::<Fleet>()
        .all
        .get(&host)
        .ok_or("paid host machine missing while braking")?;
    if !v.speed.is_finite() {
        return Err("nonfinite actual host brake speed".into());
    }
    let stopped = v.speed.abs() < 0.05;
    let accepted_neutral = stopped && !v.working && v.intent == DriveIntent::default();
    let pedal = if stopped {
        0.
    } else {
        (-v.speed / 0.8).clamp(-1., 1.) as f32
    };
    drive(world, pedal, false);
    Ok(accepted_neutral)
}
fn step(world: &mut World, r: &mut Review, now: f64) -> Result<(), String> {
    if r.boot.elapsed().as_secs_f64() > 140. {
        return Err(format!("wall timeout {:?}/{}", r.phase, r.stage));
    }
    let age = now - r.since;
    match r.phase {
        Phase::Setup => {
            if world.resource::<RoundInfo>().seed != SEED {
                crate::session::begin_new_solo(world, SEED)?;
                return Ok(());
            }
            let grid = world.resource::<PlanetGrid>();
            if (grid.radius() - 2000.).abs() > 1e-6 || grid.ids().count() != 4842 {
                return Err("requires actual frozen E90 R2000/4842 field profile".into());
            }
            let p = player(world)?;
            if age >= 1.5 && ready(world, p.pose.pos) {
                r.frames = default();
                r.next(Phase::StartBaseline, now);
            }
        }
        Phase::StartBaseline => {
            r.frames.sample(world, now);
            if age >= 6. {
                r.frames.report("pristine_idle_start", age)?;
                picture(world, &r.out.join("view-start.png"))?;
                r.next(Phase::Prepare, now);
            }
        }
        Phase::Prepare => {
            if written(&r.out.join("view-start.png")) {
                let Some(p) = prepare(world, r, now)? else {
                    return Ok(());
                };
                camera(world, p.view);
                r.plan = Some(p);
                r.next(Phase::PreparedBaseline, now);
                r.frames = default();
            }
        }
        Phase::PreparedBaseline => {
            let p = r.plan.unwrap();
            camera(world, p.view);
            if !ready(world, p.view.target) {
                r.since = now;
                r.frames = default();
                return Ok(());
            }
            if age > 1.5 {
                r.frames.sample(world, now);
            }
            if age >= 8.5 && !r.sent {
                r.frames.report("same_view_prepared_empty", age - 1.5)?;
                picture(world, &r.out.join("view-baseline.png"))?;
                r.sent = true;
            }
            if written(&r.out.join("view-baseline.png")) {
                r.next(Phase::Build, now);
            }
        }
        Phase::Build => {
            let p = r.plan.unwrap();
            place_step(world, r, p, now)?;
        }
        Phase::Buy => {
            let p = r.plan.unwrap();
            buy_step(world, r, p, now)?;
        }
        Phase::Assign => {
            assign_step(world, r, now)?;
        }
        Phase::Board => {
            let id = r.host.ok_or("paid host machine missing")?;
            if !r.sent {
                let v = world
                    .resource::<Fleet>()
                    .all
                    .get(&id)
                    .ok_or("host machine absent")?
                    .clone();
                let dir = travel(
                    v.pos.normalize(),
                    v.forward.cross(v.pos.normalize()),
                    3.,
                    world.resource::<PlanetGrid>().radius(),
                );
                snap(world, dir, v.forward)?;
                queue(world, ActionKind::EnterVehicle(id));
                r.sent = true;
            }
            if player(world)?.vehicle == Some(id) {
                r.next(Phase::Warm, now);
            } else if age > 5. {
                return Err("ordinary enter not accepted".into());
            }
        }
        Phase::Warm => {
            let p = r.plan.unwrap();
            camera(world, p.view);
            drive(world, 0., false);
            let count = world.resource::<Fleet>().all.len();
            let bots = world.resource::<Robots>().all.len();
            let buildings = world.resource::<Buildings>().all.len();
            let loaded_vehicles = {
                let mut q = world.query_filtered::<&VehicleModel, With<ModelReady>>();
                q.iter(world).count()
            };
            let visible_local_buildings = {
                let mut q = world.query_filtered::<&BuildingVisualId, With<ModelReady>>();
                q.iter(world).count()
            };
            if age >= 2.
                && ready(world, p.view.target)
                && count == 2
                && bots == 2
                && buildings == 5
                && loaded_vehicles >= 2
                && visible_local_buildings >= 3
                && world.resource::<Helpers>().owned == 1
                && world.resource::<Helpers>().assigned.len() == 1
                && world
                    .resource::<Robots>()
                    .all
                    .values()
                    .all(|r| r.hex.is_some())
            {
                let v = &world.resource::<Fleet>().all[&r.host.unwrap()];
                r.start_pos = v.pos;
                r.start_forward = v.forward;
                r.travel_sign = 1.;
                r.last_turn = now;
                r.start_mass = world.resource::<IceWorld>().volume().unwrap().removed_m3();
                r.start_earned = world.resource::<Ledger>().earned;
                r.start_storage = world.resource::<PowerNetwork>().stored_kwh.values().sum();
                r.frames = default();
                r.evidence = default();
                info!(
                    "E112_MIDGAME_WORK_BEGIN paid_vehicles={count} paid_robots={bots} paid_buildings={buildings} paid_helpers=1 mass={:.6} earned={:.6} stored_kwh={:.6}",
                    r.start_mass, r.start_earned, r.start_storage
                );
                r.next(Phase::Measure, now);
            }
        }
        Phase::Measure => {
            let p = r.plan.unwrap();
            camera(world, p.view);
            r.frames.sample(world, now);
            let host = r.host.unwrap();
            let v = &world.resource::<Fleet>().all[&host];
            let signed = (v.pos - r.start_pos).dot(r.start_forward);
            let dist_gas =
                surface_distance(v.pos, p.work.gas, world.resource::<PlanetGrid>().radius());
            // Real back/forth normal Drive actions around the shallow prepared work
            // region. A physically blocked or far position reverses normal intent;
            // no reset/relocation, no guaranteed work merely because input requested.
            if now - r.last_turn > 2.
                && ((r.travel_sign > 0. && (signed > 10. || dist_gas > 24.))
                    || (r.travel_sign < 0. && signed < -7.)
                    || (now - r.last_turn > 4. && v.speed.abs() < 0.1))
            {
                r.travel_sign = -r.travel_sign;
                r.last_turn = now;
            }
            let speed = v.speed.abs();
            let working = v.working;
            let pos = v.pos;
            drive(world, 0.48 * r.travel_sign, true);
            if !r.live_picture
                && age > 4.
                && speed > 0.3
                && working
                && r.evidence.positive_ticks > 0
                && ready(world, pos)
            {
                picture(world, &r.out.join("view-midgame.png"))?;
                r.live_picture = true;
            }
            if age >= SAMPLE_S {
                drive(world, 0., false);
                r.frames.report("same_view_actual_midgame", age)?;
                for (cause, w) in &r.evidence.workers {
                    info!(
                        "E112_MIDGAME_ACTOR cause={cause:?} travel_m={:.6} moving_work_ticks={} positive_ticks={} direct_by_material_m3={:?}",
                        w.travel_m, w.moving_work_ticks, w.positive_ticks, w.direct
                    );
                }
                let e = &r.evidence;
                let storage = world
                    .resource::<PowerNetwork>()
                    .stored_kwh
                    .values()
                    .sum::<f64>();
                let v = world.resource::<IceWorld>().volume().unwrap();
                let stat = v.excavation.depth().stats();
                let actors = [
                    Cause::Vehicle(r.host.unwrap()),
                    Cause::Vehicle(r.helper.unwrap()),
                    Cause::Robot(r.small.unwrap()),
                    Cause::Robot(r.large.unwrap()),
                ];
                let good = actors.iter().all(|id| {
                    e.workers.get(id).is_some_and(|w| {
                        w.travel_m > 0.5 && w.moving_work_ticks > 0 && w.positive_ticks > 0
                    })
                });
                let delta = v.removed_m3() - r.start_mass;
                let earned = world.resource::<Ledger>().earned - r.start_earned;
                info!(
                    "E112_MIDGAME_LOAD ticks={} positive_ticks={} mass_delta_m3={delta:.6} earned_delta={earned:.6} actual_refuel_l={:.9} gas_flow_ticks={} solar_flow_ticks={} storage_delta_kwh={:.9} peak_changed_patches={} peak_owned_depth_bytes={} end_patches={} end_tree_nodes={} all_four_workers_actual_motion_and_direct_heat={good}",
                    e.ticks,
                    e.positive_ticks,
                    e.gas_l,
                    e.gas_flow_ticks,
                    e.solar_flow_ticks,
                    storage - r.start_storage,
                    e.peak_patches,
                    e.peak_owned_bytes,
                    stat.patches,
                    stat.tree_nodes
                );
                if e.ticks < 600
                    || !r.live_picture
                    || !written(&r.out.join("view-midgame.png"))
                    || !good
                    || e.positive_ticks < 30
                    || delta <= 0.
                    || earned <= 0.
                    || e.gas_l <= 0.
                    || e.gas_flow_ticks == 0
                    || e.solar_flow_ticks == 0
                    || storage <= r.start_storage
                {
                    return Err("bounded midgame did not prove all real fleet motion/heat/resource transfer conditions".into());
                }
                r.next(Phase::Brake, now);
            }
        }
        Phase::Brake => {
            let host = r.host.unwrap();
            if brake_host(world, host)? && age > 0.45 {
                let v = &world.resource::<Fleet>().all[&host];
                info!(
                    "E112_MIDGAME_BRAKE actual_speed_m_s={:.7} actual_working={} actual_intent={:?} elapsed_s={age:.6}",
                    v.speed, v.working, v.intent
                );
                r.next(Phase::Save, now);
            } else if age > 8. {
                let v = &world.resource::<Fleet>().all[&host];
                return Err(format!(
                    "actual ordinary service-brake timeout: speed={} working={} intent={:?}",
                    v.speed, v.working, v.intent
                ));
            }
        }
        Phase::Save => {
            save_reload(world, r)?;
            r.next(Phase::Reload, now);
        }
        Phase::Reload => {
            let p = r.plan.unwrap();
            camera(world, p.view);
            let v = world.resource::<IceWorld>().volume().unwrap();
            let mass = v.removed_m3();
            let earned = world.resource::<Ledger>().earned;
            let seq = v.accounting.last_seq();
            if mass < r.saved_mass - 1e-9 || earned < r.saved_earned - 1e-9 {
                return Err("loaded midgame lost progress".into());
            }
            if age >= 4. && ready(world, p.view.target) && !r.sent {
                picture(world, &r.out.join("view-reloaded.png"))?;
                r.sent = true;
                info!(
                    "E112_MIDGAME_RELOAD actual_mass_after_resume={mass:.6} actual_earned_after_resume={earned:.6} new_receipt_after_resume={:?}",
                    seq
                );
            }
            if written(&r.out.join("view-reloaded.png")) {
                r.next(Phase::Finish, now);
            }
        }
        Phase::Finish => {
            info!(
                "E112_MIDGAME_NATIVE_COMPLETE actual_seed={SEED} local_solo=true actual_30s_window=true actual_save_reload=true external_network_not_sampled=true"
            );
            world.write_message(AppExit::Success);
        }
    }
    Ok(())
}
fn frame(world: &mut World) {
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
    {
        return;
    }
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    world.resource_scope(|world, mut r: Mut<Review>| {
        if let Err(e) = step(world, &mut r, now) {
            error!("E112_MIDGAME_FAILED {e}");
            world.write_message(AppExit::error());
        }
    });
}

#[cfg(test)]
mod headless {
    use super::*;
    use crate::{
        automation::AutomationPlugins,
        economy::ledger::LedgerPlugin,
        fx::machines::MachinesFxPlugin,
        game::round::RoundPlugin,
        input::Toasts,
        planet::ice::IcePlugin,
        session::{ReplicateAppExt, SessionPlugin},
        shop::{PurchaseFeedback, ShopPlugin},
        supply::{SupplyPlugins, placement::build_price},
        vehicles::{flame::FlameVehiclesPlugin, fleet::FleetPlugin, gearbox::GearboxPlugin},
    };
    use bevy::state::app::StatesPlugin;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };

    static TEST_DIR: AtomicU64 = AtomicU64::new(0);
    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "eisplanet-midgame-functional-{}-{}",
                std::process::id(),
                TEST_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).expect("new isolated functional review directory");
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("midgame.eisplanet"));
            let _ = fs::remove_dir(&self.0);
        }
    }
    const DT: f64 = 1. / 30.;
    fn tick(world: &mut World, t: &mut f64) {
        *t += DT;
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(DT));
        world.run_schedule(FixedUpdate);
    }
    fn action_step(world: &mut World, t: &mut f64, plan: Plan, phase: Phase) {
        for _ in 0..90 {
            let result = world.resource_scope(|w, mut r: Mut<Review>| match phase {
                Phase::Build => place_step(w, &mut r, plan, *t),
                Phase::Buy => buy_step(w, &mut r, plan, *t),
                Phase::Assign => assign_step(w, &mut r, *t),
                _ => unreachable!(),
            });
            assert!(
                result.is_ok(),
                "normal paid action failed: {result:?}; actual feedback={:?}",
                world.resource::<PurchaseFeedback>()
            );
            if world.resource::<Review>().phase != phase {
                return;
            }
            tick(world, t);
        }
        panic!(
            "normal paid phase {phase:?} timed out stage={}; actual feedback={:?}",
            world.resource::<Review>().stage,
            world.resource::<PurchaseFeedback>()
        );
    }

    // Explicit R2000 local functional fixture, not a graphics/performance test.
    // Uses the same installed production fixed systems as native gameplay, but
    // manually advances an exact bounded simulated tick count without Startup,
    // rendering, input polling, real-time capture or any fake incoming state.
    #[test]
    #[ignore = "targeted full-scale E112 functional gate; no GPU or performance claim"]
    fn actual_paid_midgame_fleet_automation_resources_v4() {
        let dir = TempDir::new();
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            SessionPlugin,
            IcePlugin,
            LedgerPlugin,
            ShopPlugin,
            RoundPlugin,
            FleetPlugin,
            GearboxPlugin,
            FlameVehiclesPlugin,
            SupplyPlugins,
            AutomationPlugins,
            MachinesFxPlugin,
        ))
        .init_resource::<Toasts>()
        .init_resource::<CameraMode>()
        .init_resource::<LocalBody>()
        .replicate::<crate::projectiles::Projectiles>("projektile")
        .add_systems(FixedUpdate, seed_setup.in_set(SimSet::Tools))
        .add_systems(FixedUpdate, observe.after(SimSet::Output));
        a.finish();
        a.cleanup();
        let w = a.world_mut();
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = strata
            .unwrap()
            .freeze(crate::balancing::strata::WorldSeed(SEED), &values.welt)
            .unwrap();
        crate::session::begin_volume_session(w, Role::Solo, PlayerId::HOST, values, profile)
            .unwrap();
        w.run_schedule(StateTransition);
        assert_eq!(w.resource::<PlanetGrid>().radius(), 2000.);
        assert_eq!(w.resource::<PlanetGrid>().len(), 4842);
        let initial_money = w.resource::<Ledger>().money;
        let mut r = Review::new(dir.0.clone());
        r.phase = Phase::Prepare;
        w.insert_resource(r);
        let mut t = 0.;
        let p = (0..10)
            .find_map(|_| {
                let p = w
                    .resource_scope(|w, mut r: Mut<Review>| prepare(w, &mut r, t))
                    .expect("actual prepared site/funds");
                if p.is_none() {
                    tick(w, &mut t);
                }
                p
            })
            .expect("bounded positive real E97 setup receipts");
        assert!(w.resource::<Ledger>().earned > 0.);
        w.resource_mut::<Review>().next(Phase::Build, t);
        action_step(w, &mut t, p, Phase::Build);
        action_step(w, &mut t, p, Phase::Buy);
        action_step(w, &mut t, p, Phase::Assign);
        let host = w.resource::<Review>().host.unwrap();
        let helper = w.resource::<Review>().helper.unwrap();
        let small = w.resource::<Review>().small.unwrap();
        let large = w.resource::<Review>().large.unwrap();
        let v = w.resource::<Fleet>().all[&host].clone();
        let boarding = travel(
            v.pos.normalize(),
            v.forward.cross(v.pos.normalize()),
            3.,
            w.resource::<PlanetGrid>().radius(),
        );
        snap(w, boarding, v.forward).unwrap();
        queue(w, ActionKind::EnterVehicle(host));
        tick(w, &mut t);
        assert_eq!(player(w).unwrap().vehicle, Some(host));
        assert_eq!(w.resource::<Fleet>().all.len(), 2);
        assert_eq!(w.resource::<Robots>().all.len(), 2);
        assert_eq!(w.resource::<Buildings>().all.len(), 5);
        assert_eq!(w.resource::<Helpers>().owned, 1);
        assert_eq!(
            w.resource::<Fleet>().all[&helper].driver,
            Some(crate::vehicles::fleet::Driver::Helper)
        );
        assert_eq!(w.resource::<Helpers>().assigned.len(), 1);
        assert!(w.resource::<Robots>().all.values().all(|b| b.hex.is_some()));
        let b = w.resource::<Balancing>();
        let buildings = w.resource::<Buildings>();
        let spent = 2. * b.fahrzeuge["unimog"].preis
            + b.automatisierung.fahrzeughelfer.preis
            + b.automatisierung.kleiner_roboter.preis
            + b.automatisierung.grosser_roboter.preis
            + buildings
                .all
                .values()
                .map(|building| {
                    build_price(
                        b,
                        buildings,
                        w.resource::<PlanetGrid>().radius(),
                        &building.kind,
                        building.pos,
                    )
                    .unwrap()
                })
                .sum::<f64>();
        let earned_before = w.resource::<Ledger>().earned;
        let mass_before = w.resource::<IceWorld>().volume().unwrap().removed_m3();
        let stored_before = w
            .resource::<PowerNetwork>()
            .stored_kwh
            .values()
            .sum::<f64>();
        let verify_wallet = |w: &World| {
            let l = w.resource::<Ledger>();
            assert!(
                (l.money - (initial_money + l.earned - spent)).abs() < 1e-6,
                "ordinary purchases not exactly reflected: money={} earned={} actual paid={spent}",
                l.money,
                l.earned
            );
        };
        verify_wallet(w);
        {
            let mut r = w.resource_mut::<Review>();
            r.evidence = default();
            r.phase = Phase::Measure;
        }
        let actors = [
            Cause::Vehicle(host),
            Cause::Vehicle(helper),
            Cause::Robot(small),
            Cause::Robot(large),
        ];
        let good = |e: &LoadEvidence| {
            actors.iter().all(|id| {
                e.workers.get(id).is_some_and(|x| {
                    x.travel_m > 0.5 && x.moving_work_ticks > 0 && x.positive_ticks > 0
                })
            })
        };
        let start = w.resource::<Fleet>().all[&host].pos;
        let forward = w.resource::<Fleet>().all[&host].forward;
        let mut sign = 1.;
        let mut since_turn = 0.;
        for _ in 0..480 {
            let v = &w.resource::<Fleet>().all[&host];
            let x = (v.pos - start).dot(forward);
            let dist = surface_distance(v.pos, p.work.gas, w.resource::<PlanetGrid>().radius());
            if t - since_turn > 2.
                && ((sign > 0. && (x > 10. || dist > 24.))
                    || (sign < 0. && x < -7.)
                    || (t - since_turn > 4. && v.speed.abs() < 0.1))
            {
                sign = -sign;
                since_turn = t;
            }
            drive(w, 0.48 * sign, true);
            tick(w, &mut t);
            let e = &w.resource::<Review>().evidence;
            if e.ticks >= 90
                && good(e)
                && e.gas_l > 0.
                && e.gas_flow_ticks > 0
                && e.solar_flow_ticks > 0
            {
                break;
            }
        }
        let e = &w.resource::<Review>().evidence;
        println!(
            "E112 functional real actors={:?}, ticks={}, positive_ticks={}, refuel_l={}, gas_ticks={}, solar_ticks={}",
            e.workers, e.ticks, e.positive_ticks, e.gas_l, e.gas_flow_ticks, e.solar_flow_ticks
        );
        assert!(
            good(e),
            "four real paid workers must actually move and excavate: {:?}",
            e.workers
        );
        assert!(e.gas_l > 0. && e.gas_flow_ticks > 0 && e.solar_flow_ticks > 0);
        assert!(w.resource::<IceWorld>().volume().unwrap().removed_m3() > mass_before);
        assert!(w.resource::<Ledger>().earned > earned_before);
        assert!(
            w.resource::<PowerNetwork>()
                .stored_kwh
                .values()
                .sum::<f64>()
                > stored_before
        );
        verify_wallet(w);
        w.resource_mut::<Review>().phase = Phase::Brake;
        let before_brake = w.resource::<Fleet>().all[&host].speed;
        let mut braked_ticks = 0;
        let mut accepted_neutral = false;
        for _ in 0..90 {
            if brake_host(w, host).unwrap() {
                accepted_neutral = true;
                break;
            }
            tick(w, &mut t);
            braked_ticks += 1;
        }
        let v = &w.resource::<Fleet>().all[&host];
        println!(
            "E112 functional real service brake initial_speed={before_brake:.7} final_speed={:.7} ticks={braked_ticks}, working={} intent={:?}",
            v.speed, v.working, v.intent
        );
        assert!(
            accepted_neutral
                && v.speed.abs() < 0.05
                && !v.working
                && v.intent == DriveIntent::default(),
            "actual service-brake/neutral confirmation failed: {v:?}"
        );
        verify_wallet(w);
        let old_mass = w.resource::<IceWorld>().volume().unwrap().removed_m3();
        let old_earned = w.resource::<Ledger>().earned;
        w.resource_scope(|w, mut r: Mut<Review>| save_reload(w, &mut r))
            .expect("actual validated V4 file and atomic install preserve midgame");
        assert_eq!(
            w.resource::<IceWorld>().volume().unwrap().removed_m3(),
            old_mass
        );
        assert_eq!(w.resource::<Ledger>().earned, old_earned);
        verify_wallet(w);
        assert!(w.resource::<TickVolume>().receipt.is_none());
        assert_eq!(w.resource::<Fleet>().all.len(), 2);
        assert_eq!(w.resource::<Robots>().all.len(), 2);
        assert_eq!(w.resource::<Buildings>().all.len(), 5);
        println!(
            "E112 functional V4 actual save bytes={}, actual earned={old_earned:.6}, actual paid={spent:.6}, actual removed_m3={old_mass:.6}",
            dir.0.join("midgame.eisplanet").metadata().unwrap().len()
        );
    }
}
