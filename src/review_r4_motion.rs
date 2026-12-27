//! Explicit E227 R4 isolated movement witness. The two independent prepared
//! lanes use real volume receipts. Once a take starts, only ordinary host
//! Walk/Drive actions may move the participant (no per-frame pose edits).
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    models::{registry::ModelReady, transport::VehicleModel},
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        smooth_surface,
        surface_query::{DepthSurface, support_radius},
        volume_round::VolumeRound,
        volume_view::review_volume_surface_ready,
    },
    player::{controller::LocalBody, locomotion::WalkInputs},
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch, types::*,
    },
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::travel,
    },
    vehicles::{
        drive::SmoothFleet,
        fleet::{Driver, Fleet, VehicleKind, tangent},
        terrain_contact::{
            BlockReason, ContactFrame, ContactSurface, VolumeContact, review_tire_points,
            traverse_vehicle_ground, vehicle_parking_pose, vehicle_support_frame,
        },
    },
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::{DQuat, DVec2, DVec3},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    transform::TransformSystems,
};
use std::path::PathBuf;

pub(super) const CASE: &str = "volume:r4-motion";

#[derive(Clone, Copy, Debug)]
struct Lane {
    center: DVec3,
    heading: DVec3,
    rim: f64,
    delta_m: f64,
    // Only the drive-wall take may choose another supported starting point.
    start_m: f64,
}
impl Lane {
    fn direction(self, meters: f64, radius: f64) -> DVec3 {
        travel(self.center, self.heading, meters, radius)
    }
    fn progress(self, dir: DVec3, radius: f64) -> f64 {
        dir.dot(self.heading).atan2(dir.dot(self.center)) * radius
    }
    fn lateral(self, dir: DVec3, radius: f64) -> f64 {
        dir.dot(self.center.cross(self.heading).normalize())
            .clamp(-1., 1.)
            .asin()
            * radius
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Take {
    WalkLip,
    DriveLip,
    WalkWall,
    DriveWall,
}
impl Take {
    fn at(i: usize) -> Self {
        [
            Self::WalkLip,
            Self::DriveLip,
            Self::WalkWall,
            Self::DriveWall,
        ][i]
    }
    fn driving(self) -> bool {
        matches!(self, Self::DriveLip | Self::DriveWall)
    }
    fn wall(self) -> bool {
        matches!(self, Self::WalkWall | Self::DriveWall)
    }
    fn key(self) -> &'static str {
        match self {
            Self::WalkLip => "walk-lip",
            Self::DriveLip => "drive-lip",
            Self::WalkWall => "walk-wall",
            Self::DriveWall => "drive-wall",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Prepare,
    Place,
    Seat,
    Warm,
    Run,
    Hold,
    Final,
    Done,
    Failed,
}
// R4 native witness uses the real E109 support + tyre shell, not a guessed
// bumper distance or the nominal centre of the spherical excavation.
const MIN_WALL_TRAVEL_M: f64 = 0.65;
const WALL_SWEEP_M: f64 = 4. * crate::planet::patch::CELL_M;
#[derive(Clone, Copy, Debug)]
struct WallWitness {
    reason: BlockReason,
    wheel: usize,
    centre_progress_m: f64,
    accepted_sweep_m: f64,
    offending_sweep_m: f64,
    leading_progress_m: f64,
    remaining_m: f64,
    intrusion_m: f64,
    physical_ice_height_m: f64,
}
fn hard_wall(reason: BlockReason) -> bool {
    matches!(
        reason,
        BlockReason::Step | BlockReason::Slope | BlockReason::Rough
    )
}
/// Read-only collision micro-sweep at the *actual* valid resting vehicle pose.
/// Confirm that the first refused progression is a genuine tall retained-ice
/// front-tire obstacle, not drivetrain delay, a distant rim, water or rough bed.
fn front_wall(
    c: &VolumeContact<'_>,
    lane: Lane,
    pos: DVec3,
    forward: DVec3,
    steer: f64,
    frame: ContactFrame,
) -> Option<WallWitness> {
    let kind = VehicleKind::GKlasse;
    let settings = &c.profile().strata.fahrwerk;
    let spec = settings.vehicle(kind);
    let up = pos.try_normalize()?;
    let forward = tangent(forward, up);
    let r = c.grid.radius();
    if steer.abs() > 1e-4
        || forward.dot(tangent(lane.heading, up)) < 0.995
        || frame.obstruction(spec).is_some()
        || (pos.length() - frame.radius_m - spec.abstand_m).abs() > 1e-4
    {
        return None;
    }
    let wanted = travel(up, forward, WALL_SWEEP_M, r);
    let sweep = traverse_vehicle_ground(
        c,
        spec,
        kind,
        0.,
        pos,
        forward,
        wanted * pos.length(),
        tangent(forward, wanted),
        1. / 30.,
        settings.absinken_m_pro_s,
    );
    let reason = sweep.blocked.filter(|x| hard_wall(*x))?;
    if !sweep.supported {
        return None;
    }
    let accepted = WALL_SWEEP_M * sweep.fraction;
    if !accepted.is_finite() || accepted > 2. * crate::planet::patch::CELL_M {
        return None;
    }
    // E109 advances in CELL_M*0.49 samples. Inspect its actual first refused
    // substep, then at most two chart cells farther to catch the shared
    // continuous-to-raw boundary. These are hypothetical shell points, never
    // a mutated physics pose. Preserve the actual fitted chassis normal.
    let count = (WALL_SWEEP_M / c.sample_step_m()).ceil().max(1.);
    let first = (accepted + WALL_SWEEP_M / count).min(WALL_SWEEP_M);
    let physical_min = spec.stufe_m + c.step_assist_m(spec.stufe_m);
    let mut best: Option<WallWitness> = None;
    for i in 0..=4 {
        let ahead =
            (first + (2. * crate::planet::patch::CELL_M) * f64::from(i) / 4.).min(WALL_SWEEP_M);
        let dir = travel(up, forward, ahead, r);
        let rotate = DQuat::from_rotation_arc(up, dir);
        let normal = (rotate * frame.normal).try_normalize()?;
        let f = tangent(rotate * forward, normal);
        let right = f.cross(normal).try_normalize()?;
        let origin = dir * pos.length();
        for (wheel, point) in review_tire_points(spec, kind, origin, right, f, normal, 0.) {
            let axle = spec.aufstand_m.get(wheel)?;
            // True authored FRONT wheels and the leading half of their real
            // cylindrical shell (including both lateral tread edges).
            if axle[1] <= 0. || (point - origin).dot(f) <= axle[1] + 1e-5 {
                continue;
            }
            let d = point.try_normalize()?;
            let column = c.volume.sample(c.grid, d).ok()?;
            let smooth = c.sample(d)?;
            let bed = c.volume.relief.ground_radius(d)?;
            let intrusion = smooth.terrain_radius_m - point.length();
            let ice_height = smooth.terrain_radius_m - bed;
            // Need genuine surviving high ice at this exact tyre-shell ray,
            // and matching physical continuous obstruction beyond class step.
            // A mere bare-relief/geometry slope or thin icy discoloration fails.
            if smooth.cleared
                || smooth.water_radius_m.is_some()
                || column.remaining_m < 1.2
                || ice_height < physical_min
                || intrusion < spec.unebenheit_m
            {
                continue;
            }
            let hit = WallWitness {
                reason,
                wheel,
                centre_progress_m: lane.progress(up, r),
                accepted_sweep_m: accepted,
                offending_sweep_m: ahead,
                leading_progress_m: lane.progress(d, r),
                remaining_m: column.remaining_m,
                intrusion_m: intrusion,
                physical_ice_height_m: ice_height,
            };
            if hit.leading_progress_m <= hit.centre_progress_m {
                continue;
            }
            if best.is_none_or(|old| {
                hit.offending_sweep_m < old.offending_sweep_m - 1e-6
                    || (hit.offending_sweep_m - old.offending_sweep_m).abs() < 1e-6
                        && hit.intrusion_m > old.intrusion_m
            }) {
                best = Some(hit)
            }
        }
        if best.is_some() {
            break;
        }
    }
    best
}
/// In the exact existing excavated high disc, use the same production swept
/// solver to select a real lane before the take. The previous direction may
/// stop on uneven exposed bed well before reaching wall ice; do not lower the
/// threshold until it passes. Keep the two original E97 mass receipts and use
/// only read-only alternative heading/start checks.
fn select_drive_wall(world: &World, original: Lane) -> Result<Lane, String> {
    let grid = world.resource::<PlanetGrid>();
    let c = VolumeContact::new(grid, Some(world.resource::<IceWorld>()))
        .ok_or("missing actual volume contact")?;
    let kind = VehicleKind::GKlasse;
    let settings = &c.profile().strata.fahrwerk;
    let spec = settings.vehicle(kind);
    let r = grid.radius();
    let side = original.heading.cross(original.center).normalize();
    let mut attempts = 0;
    // First the unchanged centre/heading, then directions up to 180 deg.
    // If the original floor is locally uneven, only a independently supported
    // initial point is allowed, and at least 0.65m subsequent actual movement.
    for start_m in [0., 0.55, -0.55, 0.95] {
        for step in 0usize..12 {
            let signed = if step == 0 {
                0.
            } else if step % 2 == 1 {
                step.div_ceil(2) as f64
            } else {
                -(step.div_ceil(2) as f64)
            };
            let a = signed * std::f64::consts::TAU / 12.;
            let heading = (original.heading * a.cos() + side * a.sin()).normalize();
            let lane = Lane {
                heading,
                start_m,
                ..original
            };
            let start = lane.direction(start_m, r);
            let f = tangent(heading, start);
            let Some(pos) = vehicle_parking_pose(&c, kind, start, f) else {
                continue;
            };
            let end = lane.direction(lane.rim + 0.25, r);
            let wanted = end * pos.length();
            attempts += 1;
            let swept = traverse_vehicle_ground(
                &c,
                spec,
                kind,
                0.,
                pos,
                f,
                wanted,
                tangent(heading, end),
                1. / 30.,
                settings.absinken_m_pro_s,
            );
            let centre = lane.progress(swept.pos.normalize(), r);
            if !swept.supported
                || !swept.blocked.is_some_and(hard_wall)
                || centre - start_m < MIN_WALL_TRAVEL_M
                || centre >= lane.rim
                || swept.pos.length() - pos.length() > lane.delta_m * 0.55
            {
                continue;
            }
            let Some(frame) = vehicle_support_frame(&c, spec, kind, swept.pos, swept.forward, 0.)
            else {
                continue;
            };
            let Some(hit) = front_wall(&c, lane, swept.pos, swept.forward, 0., frame) else {
                continue;
            };
            info!(
                "REVIEW R4 MOTION WALL_PREFLIGHT attempts={attempts} origin_heading_step={signed} start_m={start_m:.4} accepted_centre_m={centre:.4} physical={hit:?} read_only=true"
            );
            return Ok(lane);
        }
    }
    Err(format!(
        "drive-wall actual front tire could not reach genuine retained high wall on any supported lane ({attempts} read-only E109 preflights); retained-bed obstruction not accepted"
    ))
}

#[derive(Clone, Copy, Debug)]
struct Probe {
    take: Take,
    lane: Lane,
    start: DVec3,
    last: DVec3,
    ticks: u32,
    quiet: u32,
    peak_progress_m: f64,
    peak_lateral_m: f64,
    max_tick_move_m: f64,
    min_support_gap_m: f64,
    max_support_gap_m: f64,
    peak_rise_m: f64,
    actual_supported_ticks: u32,
    jump_seq: u32,
    jumped: bool,
    teleported: bool,
    missing_contact: u32,
    front_wall_quiet: u32,
    front_wall: Option<WallWitness>,
}
impl Probe {
    fn new(take: Take, lane: Lane, pos: DVec3, jump_seq: u32) -> Self {
        Self {
            take,
            lane,
            start: pos,
            last: pos,
            ticks: 0,
            quiet: 0,
            peak_progress_m: 0.,
            peak_lateral_m: 0.,
            max_tick_move_m: 0.,
            min_support_gap_m: f64::INFINITY,
            max_support_gap_m: f64::NEG_INFINITY,
            peak_rise_m: 0.,
            actual_supported_ticks: 0,
            jump_seq,
            jumped: false,
            teleported: false,
            missing_contact: 0,
            front_wall_quiet: 0,
            front_wall: None,
        }
    }
    fn crossed(self) -> bool {
        self.peak_progress_m > self.lane.rim + if self.take.driving() { 2.1 } else { 0.65 }
    }
    fn blocked(self) -> bool {
        let approached = match self.take {
            // Fixed movement in metres from the actual initial point (not a
            // fudge-factor against nominal excavation radius). The front shell,
            // swept collision and retained ice must all agree while stopped.
            Take::DriveWall => {
                self.front_wall_quiet >= 24
                    && self.front_wall.is_some()
                    && self.peak_progress_m - self.lane.start_m >= MIN_WALL_TRAVEL_M
            }
            Take::WalkWall => self.peak_progress_m > self.lane.rim - 0.95,
            _ => false,
        };
        self.take.wall()
            && approached
            && self.peak_progress_m < self.lane.rim + 0.12
            && self.quiet >= 24
            && self.ticks >= 38
    }
    fn good(self) -> bool {
        !self.jumped
            && !self.teleported
            && self.missing_contact == 0
            && self.peak_lateral_m < 0.7
            && self.actual_supported_ticks >= 5
            && self.min_support_gap_m >= -0.025
            && self.max_support_gap_m <= 0.22
            && if self.take.wall() {
                self.blocked() && self.peak_rise_m < self.lane.delta_m * 0.55
            } else {
                self.crossed() && self.peak_rise_m >= self.lane.delta_m * 0.45
            }
    }
}
#[derive(Resource)]
struct MotionReview {
    phase: Phase,
    seed_ready: bool,
    lanes: Option<[Lane; 2]>,
    drive_wall_lane: Option<Lane>,
    index: usize,
    global_ticks: u64,
    since: u64,
    buy_sent: bool,
    exit_sent: bool,
    car: Option<VehicleId>,
    probe: Option<Probe>,
    passed: [bool; 4],
    captures: Vec<PathBuf>,
    wall_after_saved: bool,
}
impl Default for MotionReview {
    fn default() -> Self {
        Self {
            phase: Phase::Prepare,
            seed_ready: false,
            lanes: None,
            drive_wall_lane: None,
            index: 0,
            global_ticks: 0,
            since: 0,
            buy_sent: false,
            exit_sent: false,
            car: None,
            probe: None,
            passed: [false; 4],
            captures: Vec::new(),
            wall_after_saved: false,
        }
    }
}
impl MotionReview {
    fn take(&self) -> Take {
        Take::at(self.index.min(3))
    }
    fn lane(&self) -> Lane {
        if self.take() == Take::DriveWall {
            self.drive_wall_lane.expect("preflight drive-wall lane")
        } else {
            self.lanes.unwrap()[usize::from(self.take().wall())]
        }
    }
    fn next(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = self.global_ticks;
    }
    fn age(&self) -> u64 {
        self.global_ticks.saturating_sub(self.since)
    }
}
pub(super) fn install(app: &mut App) {
    app.init_resource::<MotionReview>()
        .add_systems(
            FixedUpdate,
            observe
                .in_set(SimSet::Output)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            PostUpdate,
            witness_camera
                .after(crate::review_ui::fixture_actions)
                .before(TransformSystems::Propagate)
                .run_if(in_state(GameState::Playing)),
        );
}

/// Find the independent dry natural lane using actual generated columns and
/// a relatively level bed. Do not edit the profile or the starting plateau.
fn find_wall(
    grid: &PlanetGrid,
    v: &VolumeRound,
    base: &HomeBase,
    rim: f64,
) -> Result<Lane, String> {
    let cutoff = v.profile.strata.relief.start_korridor_radius_m
        + v.profile.strata.relief.start_uebergang_m
        + rim
        + 4.;
    for hex in grid.ids() {
        for xy in [
            DVec2::ZERO,
            DVec2::new(8., 0.),
            DVec2::new(-8., 0.),
            DVec2::new(0., 8.),
            DVec2::new(0., -8.),
        ] {
            let center = grid.from_local(hex, xy);
            if center.distance(base.anchor) * grid.radius() < cutoff {
                continue;
            }
            let Some(bed) = v.relief.ground_radius(center) else {
                continue;
            };
            if bed < grid.radius() + v.profile.strata.relief.kueste_hoehe_m + 0.55 {
                continue;
            }
            let Ok(col) = v.sample(grid, center) else {
                continue;
            };
            if !(1.6..=5.5).contains(&col.remaining_m) || col.normal.dot(center) < 0.992 {
                continue;
            }
            let (a, b) = grid.basis(hex);
            for heading in [a, -a, b, -b] {
                let f = tangent(heading, center);
                let side = f.cross(center).normalize();
                let end = travel(center, f, rim + 0.5, grid.radius());
                if grid.hex_at(end) != hex {
                    continue;
                }
                let Some(outer) = v.outer_radius(grid, end) else {
                    continue;
                };
                if outer - bed < 1.6 {
                    continue;
                }
                let ok = [-2., 0., 2.].into_iter().all(|lateral| {
                    [-1.6, 0., 1.4, 2.7].into_iter().all(|dist| {
                        let d = travel(
                            travel(center, f, dist, grid.radius()),
                            side,
                            lateral,
                            grid.radius(),
                        );
                        grid.hex_at(d) == hex
                            && v.relief
                                .ground_radius(d)
                                .is_some_and(|h| (h - bed).abs() < 0.20)
                    })
                });
                if ok {
                    return Ok(Lane {
                        center,
                        heading: f,
                        rim,
                        delta_m: outer - bed,
                        start_m: 0.,
                    });
                }
            }
        }
    }
    Err("No dry supported natural lane with measured tall real rim".into())
}
fn prepare_lanes(world: &mut World) -> Result<[Lane; 2], String> {
    let (mut low, mut high) = {
        let grid = world.resource::<PlanetGrid>();
        let base = world.resource::<HomeBase>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?;
        let rim = 3.5;
        let distance = v.profile.strata.relief.start_korridor_radius_m - rim - 3.;
        if distance <= base.spec.deck_length_m * 0.5 + base.spec.ramp_length_m + rim + 1. {
            return Err("starter route outside actual station unavailable".into());
        }
        let center = travel(base.anchor, base.forward, distance, grid.radius());
        // Tangential across the starter corridor, not toward the mountain.
        let heading = tangent(base.forward, center).cross(center).normalize();
        let low = Lane {
            center,
            heading,
            rim,
            delta_m: f64::from(v.profile.starter_total_mm()) * 0.001,
            start_m: 0.,
        };
        if !(0.025..=0.15).contains(&low.delta_m) {
            return Err("starter depth is not a genuine small lip".into());
        }
        let high = find_wall(grid, v, base, 4.4)?;
        (low, high)
    };
    let id = world.resource::<LocalPlayer>().0;
    // E125 only records actual confirmed fixed-tick campaign history. These
    // two explicit E97 prep receipts bypass that stream; preserve them, but
    // do not let the isolated synthetic Review masquerade as campaign history.
    crate::victory::timelapse::HistoryRuntime::suspend_synthetic_review(world)?;
    for (name, lane) in [("lip", &mut low), ("wall", &mut high)] {
        let hit = {
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("volume missing")?;
            // Existing E98 accelerated developer preparation, not a tool-power
            // claim; the ordinary movement begins only after the actual receipt.
            let worst = MaterialId::ALL
                .into_iter()
                .map(|m| {
                    let p = v.profile.material(m);
                    p.waerme_pro_m3 / p.efficiency(ToolFamily::Plasma)
                })
                .fold(0., f64::max);
            let budget = 2.
                * std::f64::consts::PI
                * (lane.rim + 0.1).powi(2)
                * v.profile.strata.verteilung.max_saeule_m
                * worst
                * MICRO_HEAT_PER_UNIT as f64;
            if !budget.is_finite() || budget <= 0. || budget >= u64::MAX as f64 {
                return Err("review volume dose not representable".into());
            }
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: budget.ceil() as u64,
            };
            VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(id),
                    shape: HitShape::Disc {
                        center: lane.center,
                        radius_m: lane.rim,
                    },
                    max_area_m2: None,
                    thermal: Some(thermal),
                },
                thermal,
            }
        };
        let (report, receipt) = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
            world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                ice.volume_mut().ok_or("volume missing")?.process(
                    world.resource::<PlanetGrid>(),
                    world.resource::<Balancing>(),
                    &mut ledger,
                    &[hit],
                )
            })
        })?;
        let Some(receipt) = receipt else {
            return Err(format!("missing real {name} volume receipt"));
        };
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let low_pos = v.sample(grid, lane.center)?;
        let opposite = lane.direction(lane.rim + 0.55, grid.radius());
        let high_pos = v.sample(grid, opposite)?;
        lane.delta_m = high_pos.outer_radius_m - low_pos.outer_radius_m;
        // The entire start parking pad must be cleared; the far side must
        // still be actual surviving ice and measured up from the exposed bed.
        if low_pos.remaining_m != 0.
            || high_pos.remaining_m <= 0.
            || report.deltas.is_empty()
            || if name == "lip" {
                !(0.025..=0.15).contains(&lane.delta_m)
            } else {
                lane.delta_m < 1.2
            }
        {
            return Err(format!(
                "real {name} geometry unsupported: remaining={}/{} delta={}",
                low_pos.remaining_m, high_pos.remaining_m, lane.delta_m
            ));
        }
        let surface = DepthSurface::new(grid, v);
        let c = VolumeContact { grid, volume: v };
        let _floor = support_radius(
            &surface,
            lane.center,
            world.resource::<Balancing>().homebase.collision_radius_m,
        )
        .map_err(|e| format!("{e:?}"))?;
        let _car = vehicle_parking_pose(&c, VehicleKind::GKlasse, lane.center, lane.heading)
            .ok_or("actual vehicle cannot stand on prepared lane")?;
        info!(
            "REVIEW R4 MOTION RECEIPT lane={name} seq={} deltas={} center={:?} rim_m={:.3} actual_rise_m={:.4} center_remaining_m={:.4} outside_remaining_m={:.4} total_removed_m3={:.6}",
            receipt.seq,
            report.deltas.len(),
            lane.center,
            lane.rim,
            lane.delta_m,
            low_pos.remaining_m,
            high_pos.remaining_m,
            v.removed_m3()
        );
    }
    Ok([low, high])
}

fn queue(world: &mut World, action: ActionKind) {
    world.resource_mut::<Outbox>().push(action);
}
fn stop(world: &mut World, look: DVec3) {
    queue(
        world,
        ActionKind::Walk(WalkIntent {
            enabled: true,
            look,
            ..default()
        }),
    );
    queue(world, ActionKind::Drive(DriveIntent::default()));
}
/// Exactly one initial placement per independent marked take; never called
/// during the actual sampled movement window.
fn place_actor(world: &mut World, id: PlayerId, at: DVec3, heading: DVec3) -> Result<(), String> {
    let position = {
        let grid = world.resource::<PlanetGrid>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?;
        let surface = DepthSurface::new(grid, v);
        at * support_radius(
            &surface,
            at,
            world.resource::<Balancing>().homebase.collision_radius_m,
        )
        .map_err(|e| format!("{e:?}"))?
    };
    let look = (tangent(heading, at) - at * 0.19).normalize();
    let pose = PlayerPose {
        pos: position,
        look,
    };
    {
        let mut players = world.resource_mut::<Players>();
        let p = players.get_mut(id).ok_or("review local player missing")?;
        if p.vehicle.is_some() {
            return Err("normal exit has not completed".into());
        }
        p.pose = pose;
        p.motion = MotionState::default();
        p.using_tool = false;
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    crate::victory::timelapse::HistoryRuntime::suspend_synthetic_review(world)?;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world.resource_mut::<WalkInputs>().remove(id);
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    *world.resource_mut::<InputMode>() = InputMode::Play;
    Ok(())
}
fn setup_take(world: &mut World, r: &mut MotionReview, id: PlayerId) -> Result<(), String> {
    let lane = r.lane();
    let take = r.take();
    if take.driving() {
        let car = r.car.ok_or("confirmed normal car purchase missing")?;
        let start = lane.direction(lane.start_m, world.resource::<PlanetGrid>().radius());
        let heading = tangent(lane.heading, start);
        let pos = {
            let grid = world.resource::<PlanetGrid>();
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("volume missing")?;
            vehicle_parking_pose(
                &VolumeContact { grid, volume: v },
                VehicleKind::GKlasse,
                start,
                heading,
            )
            .ok_or("supported car start unavailable")?
        };
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&car).ok_or("car missing")?;
            if v.driver.is_some() {
                return Err("normal seat exit missing".into());
            }
            // A new independent test setup, never a successful traversal step.
            v.pos = pos;
            v.last_pos = pos;
            v.forward = heading;
            v.speed = 0.;
            v.intent = DriveIntent::default();
            v.flying = false;
            v.working = false;
        }
        let side = heading.cross(start).normalize();
        let door = travel(start, side, 2.85, world.resource::<PlanetGrid>().radius());
        place_actor(world, id, door, heading)?;
        queue(world, ActionKind::EnterVehicle(car));
        r.next(Phase::Seat);
    } else {
        place_actor(world, id, lane.center, lane.heading)?;
        r.next(Phase::Warm);
    }
    info!(
        "REVIEW R4 MOTION TAKE_START name={} independent_setup=true center={:?} heading={:?} start_m={:.4} actual_rim_m={:.3} actual_rise_m={:.4}",
        take.key(),
        lane.center,
        lane.heading,
        lane.start_m,
        lane.rim,
        lane.delta_m
    );
    Ok(())
}
/// Corrected photographic witness only: the production chase camera of the
/// historic run was physically behind/inside the 3m ice pit rim, hiding the
/// entire car. For the fourth BEFORE/AFTER photos, look down at the already
/// loaded actual model and the real obstacle. During EVERY sampled movement
/// tick the ordinary gameplay camera/pose/physics are left alone.
fn witness_camera(
    r: Res<MotionReview>,
    smooth: Res<SmoothFleet>,
    origin: Res<WorldOrigin>,
    fleet: Res<Fleet>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
    if r.take() != Take::DriveWall || r.drive_wall_lane.is_none() {
        return;
    }
    let still_photo = matches!(r.phase, Phase::Warm | Phase::Hold | Phase::Final)
        || (r.phase == Phase::Run && r.probe.is_some_and(|q| q.ticks == 0));
    if !still_photo {
        return;
    }
    let Some(id) = r.car else { return };
    let (Some(v), Some(shown)) = (fleet.all.get(&id), smooth.0.get(&id)) else {
        return;
    };
    if shown.pos.distance(v.pos) > 0.1 {
        return;
    }
    let Some(up) = shown.pos.try_normalize() else {
        return;
    };
    let forward = tangent(shown.forward, up);
    let side = forward.cross(up);
    // High enough above the measured wall, broad enough to see the whole
    // authentic car/front tyres and the ice rim in one frame. Not a new
    // camera, no altered gameplay position or contact point.
    let height = (r.lane().delta_m + 6.0).max(9.5);
    let eye = shown.pos + up * height + side * 2.4 - forward * 1.9;
    let target = shown.pos + forward * 1.5 + up * 0.65;
    if let Ok(mut cam) = camera.single_mut() {
        *cam = Transform::from_translation(render_translation(eye, origin.0))
            .looking_to((target - eye).as_vec3(), up.as_vec3());
    }
}
fn car_image_ready(world: &mut World, id: Option<VehicleId>) -> bool {
    let Some(id) = id else { return false };
    let Some(vehicle) = world.resource::<Fleet>().all.get(&id) else {
        return false;
    };
    let Some(shown) = world.resource::<SmoothFleet>().0.get(&id) else {
        return false;
    };
    if shown.pos.distance(vehicle.pos) > 0.1 {
        return false;
    }
    let mut roots = world.query_filtered::<(Entity, &VehicleModel), With<ModelReady>>();
    let Some(root) = roots
        .iter(world)
        .find_map(|(e, m)| (m.0 == id).then_some(e))
    else {
        return false;
    };
    let mut stack = vec![root];
    let mut budget = 20000;
    while let Some(e) = stack.pop() {
        if budget == 0 {
            return false;
        }
        budget -= 1;
        if world
            .get::<InheritedVisibility>(e)
            .is_some_and(|v| !v.get())
            || world.get::<Visibility>(e) == Some(&Visibility::Hidden)
        {
            continue;
        }
        if world.get::<Mesh3d>(e).is_some() {
            return true;
        }
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    false
}

fn capture_path(world: &World, suffix: Option<&str>) -> Result<PathBuf, String> {
    let requested =
        PathBuf::from(std::env::var_os("EISPLANET_REVIEW_PNG").ok_or("marked review PNG missing")?);
    let parent = requested
        .parent()
        .ok_or("review output parent missing")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let root = crate::test_world::for_world(world)
        .root()
        .ok_or("marked root missing")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !parent.starts_with(&root) {
        return Err("review capture outside marked root".into());
    }
    let path = if let Some(s) = suffix {
        parent.join(format!("r4-{s}.png"))
    } else {
        requested
    };
    if path.exists() {
        return Err("review capture path must be fresh".into());
    }
    Ok(path)
}
fn capture(world: &mut World, r: &mut MotionReview, suffix: Option<&str>) -> Result<(), String> {
    let path = capture_path(world, suffix)?;
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.clone()));
    r.captures.push(path);
    Ok(())
}

fn observe(
    mut r: ResMut<MotionReview>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    values: Res<Balancing>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    local: Res<LocalPlayer>,
    time: Res<Time>,
) {
    r.global_ticks += 1;
    if r.phase != Phase::Run {
        return;
    }
    let car = r.car;
    let Some(q) = r.probe.as_mut() else {
        return;
    };
    let Some(player) = players.get(local.0) else {
        q.missing_contact += 1;
        return;
    };
    let Some(v) = ice.volume() else {
        q.missing_contact += 1;
        return;
    };
    let c = VolumeContact {
        grid: &grid,
        volume: v,
    };
    let surface = DepthSurface::new(&grid, v);
    let (pos, gap, supported, speed_bound, step) = if q.take.driving() {
        let Some(vehicle) = car.and_then(|id| fleet.all.get(&id)) else {
            q.missing_contact += 1;
            return;
        };
        if player.vehicle != Some(vehicle.id)
            || vehicle.driver != Some(Driver::Player(local.0))
            || vehicle.flying
        {
            q.missing_contact += 1;
            return;
        }
        let spec = c.profile().strata.fahrwerk.vehicle(vehicle.kind);
        let Some(frame) = vehicle_support_frame(
            &c,
            spec,
            vehicle.kind,
            vehicle.pos,
            vehicle.forward,
            f64::from(vehicle.intent.steer),
        ) else {
            q.missing_contact += 1;
            return;
        };
        // This is a second, read-only physical witness only when the actual
        // confirmed drive has stopped with the ordinary accelerator held.
        // Initial idle gearbox ticks cannot count and no geometry is changed.
        if q.take == Take::DriveWall {
            let hit = if vehicle.intent.throttle >= 0.5
                && vehicle.speed.abs() < 0.08
                && vehicle.pos.distance(q.last) < 0.004
                && q.peak_progress_m - q.lane.start_m >= MIN_WALL_TRAVEL_M
            {
                front_wall(
                    &c,
                    q.lane,
                    vehicle.pos,
                    vehicle.forward,
                    f64::from(vehicle.intent.steer),
                    frame,
                )
            } else {
                None
            };
            if let Some(w) = hit {
                q.front_wall = Some(w);
                q.front_wall_quiet += 1;
            } else {
                q.front_wall = None;
                q.front_wall_quiet = 0;
            }
        }
        (
            vehicle.pos,
            vehicle.pos.length() - frame.radius_m - spec.abstand_m,
            frame.obstruction(spec).is_none(),
            vehicle.max_speed(&values),
            spec.stufe_m,
        )
    } else {
        let Ok(floor) = support_radius(
            &surface,
            player.pose.pos.normalize(),
            values.homebase.collision_radius_m,
        ) else {
            q.missing_contact += 1;
            return;
        };
        (
            player.pose.pos,
            player.pose.pos.length() - floor,
            player.motion.grounded,
            values.bewegung.gehtempo_m_pro_s,
            values.homebase.step_height_m,
        )
    };
    if !pos.is_finite() || !gap.is_finite() {
        q.missing_contact += 1;
        return;
    }
    q.ticks += 1;
    if player.motion.jump_seq != q.jump_seq {
        q.jumped = true;
    }
    q.peak_progress_m = q
        .peak_progress_m
        .max(q.lane.progress(pos.normalize(), grid.radius()));
    q.peak_lateral_m = q
        .peak_lateral_m
        .max(q.lane.lateral(pos.normalize(), grid.radius()).abs());
    q.peak_rise_m = q.peak_rise_m.max(pos.length() - q.start.length());
    let movement = pos.distance(q.last);
    q.max_tick_move_m = q.max_tick_move_m.max(movement);
    q.teleported |= movement > speed_bound * time.delta_secs_f64().clamp(0., 0.1) + step + 0.02;
    if movement < 0.004 {
        q.quiet += 1;
    } else {
        q.quiet = 0;
    }
    if supported {
        q.actual_supported_ticks += 1;
    }
    q.min_support_gap_m = q.min_support_gap_m.min(gap);
    q.max_support_gap_m = q.max_support_gap_m.max(gap);
    q.last = pos;
    if q.ticks % 12 == 0 {
        info!(
            "REVIEW R4 MOTION SAMPLE name={} fixed_tick={} progress_m={:.4} lateral_m={:.4} rise_m={:.4} support_gap_m={gap:.4} step_move_m={movement:.4} quiet={} grounded={supported}",
            q.take.key(),
            q.ticks,
            q.lane.progress(pos.normalize(), grid.radius()),
            q.lane.lateral(pos.normalize(), grid.radius()),
            pos.length() - q.start.length(),
            q.quiet
        );
    }
}
fn run_frame(world: &mut World, r: &mut MotionReview, frame: u32) -> Result<(), String> {
    let id = world.resource::<LocalPlayer>().0;
    match r.phase {
        Phase::Prepare => {
            if frame < 30 {
                return Ok(());
            }
            if !r.seed_ready {
                let seed = std::env::var("EISPLANET_REVIEW_SEED")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(42u64);
                if seed != 42 {
                    return Err("R4 motion requires the tested seed 42".into());
                }
                if world.resource::<RoundInfo>().seed != seed {
                    crate::session::begin_new_solo(world, seed)?;
                }
                r.seed_ready = true;
                return Ok(());
            }
            if r.lanes.is_none() {
                if world.resource::<Players>().get(id).is_none() {
                    return Ok(());
                }
                r.lanes = Some(prepare_lanes(world)?);
            }
            r.next(Phase::Place);
        }
        Phase::Place => {
            let p = world
                .resource::<Players>()
                .get(id)
                .ok_or("local player missing")?;
            let look = p.pose.look;
            let seated = p.vehicle.is_some();
            let at = p.pose.pos.normalize();
            stop(world, look);
            if seated {
                if !r.exit_sent {
                    queue(world, ActionKind::ExitVehicle);
                    r.exit_sent = true;
                }
                if r.age() > 150 {
                    return Err("ordinary exit timed out".into());
                }
                return Ok(());
            }
            r.exit_sent = false;
            if r.take().driving() && r.car.is_none() {
                let found = world
                    .resource::<Fleet>()
                    .all
                    .values()
                    .find(|v| v.kind == VehicleKind::GKlasse)
                    .map(|v| v.id);
                if let Some(car) = found {
                    r.car = Some(car);
                    let balance = world.resource::<Ledger>().money;
                    info!(
                        "REVIEW R4 MOTION ordinary purchase confirmed car={car:?} balance={balance:.6}"
                    );
                } else if !r.buy_sent {
                    let price =
                        world.resource::<Balancing>().fahrzeuge[VehicleKind::GKlasse.key()].preis;
                    if world.resource::<Ledger>().money < price {
                        return Err("real fixture receipt money insufficient for actual car".into());
                    }
                    queue(
                        world,
                        ActionKind::Buy {
                            item: ItemKey {
                                category: Category::Fahrzeug,
                                key: VehicleKind::GKlasse.key().into(),
                            },
                            at,
                        },
                    );
                    r.buy_sent = true;
                    return Ok(());
                } else {
                    if r.age() > 150 {
                        return Err("ordinary car purchase timed out".into());
                    }
                    return Ok(());
                }
            }
            if r.take() == Take::DriveWall && r.drive_wall_lane.is_none() {
                // The first three genuine takes stay unchanged even if every
                // possible fourth lane is obstructed before touching real ice.
                r.drive_wall_lane = Some(select_drive_wall(
                    world,
                    r.lanes.ok_or("prepared wall missing")?[1],
                )?);
            }
            setup_take(world, r, id)?;
        }
        Phase::Seat => {
            let car = r.car.ok_or("car missing")?;
            let player = world
                .resource::<Players>()
                .get(id)
                .ok_or("local player missing")?;
            if player.vehicle == Some(car)
                && world
                    .resource::<Fleet>()
                    .all
                    .get(&car)
                    .is_some_and(|v| v.driver == Some(Driver::Player(id)))
            {
                r.next(Phase::Warm);
            } else if r.age() > 150 {
                return Err("normal host boarding timed out".into());
            }
        }
        Phase::Warm => {
            let p = world
                .resource::<Players>()
                .get(id)
                .ok_or("player missing")?;
            let look = p.pose.look;
            let lane = r.lane();
            stop(world, look);
            let hex = world.resource::<PlanetGrid>().hex_at(lane.center);
            if r.age() >= 12
                && review_volume_surface_ready(world, hex)
                && (r.take() != Take::DriveWall || car_image_ready(world, r.car))
            {
                let take = r.take();
                let p = world
                    .resource::<Players>()
                    .get(id)
                    .ok_or("player missing")?;
                let pos = if take.driving() {
                    world
                        .resource::<Fleet>()
                        .all
                        .get(&r.car.unwrap())
                        .ok_or("vehicle missing")?
                        .pos
                } else {
                    p.pose.pos
                };
                r.probe = Some(Probe::new(take, lane, pos, p.motion.jump_seq));
                capture(world, r, Some(&format!("{}-before", take.key())))?;
                r.next(Phase::Run);
            } else if r.age() > 300 {
                return Err("actual volume renderer detail did not become ready".into());
            }
        }
        Phase::Run => {
            let q = *r.probe.as_ref().ok_or("probe missing")?;
            let p = world
                .resource::<Players>()
                .get(id)
                .ok_or("player missing")?;
            let look = p.pose.look;
            let finished = if q.take.wall() {
                q.blocked()
            } else {
                q.crossed()
            };
            if finished || q.ticks > 240 || q.jumped || q.teleported || q.missing_contact > 0 {
                stop(world, look);
                let pass = q.good();
                if q.take == Take::DriveWall {
                    if let Some(w) = q.front_wall {
                        info!(
                            "REVIEW R4 MOTION FRONT_CONTACT wheel={} centre_progress_m={:.4} accepted_micro_sweep_m={:.4} offending_shell_sweep_m={:.4} leading_progress_m={:.4} retained_ice_m={:.4} penetration_if_moved_m={:.4} physical_ice_height_m={:.4} blocked={:?} confirmed_quiet_ticks={}",
                            w.wheel,
                            w.centre_progress_m,
                            w.accepted_sweep_m,
                            w.offending_sweep_m,
                            w.leading_progress_m,
                            w.remaining_m,
                            w.intrusion_m,
                            w.physical_ice_height_m,
                            w.reason,
                            q.front_wall_quiet
                        );
                    } else {
                        error!(
                            "REVIEW R4 MOTION FRONT_CONTACT absent: actual cliff not established; no false pass"
                        );
                    }
                }
                info!(
                    "REVIEW R4 MOTION RESULT name={} pass={pass} fixed_ticks={} actual_rise_m={:.4} peak_progress_m={:.4} peak_rise_m={:.4} min_ground_gap_m={:.4} max_ground_gap_m={:.4} max_tick_move_m={:.4} peak_lateral_m={:.4} quiet_ticks={} supported_ticks={} jumped={} teleport={} missing_contact={}",
                    q.take.key(),
                    q.ticks,
                    q.lane.delta_m,
                    q.peak_progress_m,
                    q.peak_rise_m,
                    q.min_support_gap_m,
                    q.max_support_gap_m,
                    q.max_tick_move_m,
                    q.peak_lateral_m,
                    q.quiet,
                    q.actual_supported_ticks,
                    q.jumped,
                    q.teleported,
                    q.missing_contact
                );
                r.passed[r.index] = pass;
                if q.take != Take::DriveWall {
                    capture(world, r, Some(&format!("{}-after", q.take.key())))?;
                }
                r.next(Phase::Hold);
            } else if q.take.driving() {
                // Existing host drive wish; normal ground mover performs all
                // actual acceleration, steering/contact and blocked response.
                queue(
                    world,
                    ActionKind::Drive(DriveIntent {
                        throttle: 0.55,
                        ..default()
                    }),
                );
            } else {
                let up = p.pose.pos.normalize();
                let look = (tangent(q.lane.heading, up) - up * 0.19).normalize();
                queue(
                    world,
                    ActionKind::Walk(WalkIntent {
                        enabled: true,
                        forward: 1.,
                        look,
                        ..default()
                    }),
                );
            }
        }
        Phase::Hold => {
            let look = world
                .resource::<Players>()
                .get(id)
                .ok_or("local player missing")?
                .pose
                .look;
            stop(world, look);
            if r.take() == Take::DriveWall && !r.wall_after_saved {
                if r.age() >= 6 && car_image_ready(world, r.car) {
                    capture(world, r, Some("drive-wall-after"))?;
                    r.wall_after_saved = true;
                } else if r.age() > 180 {
                    return Err("actual drive-wall imported vehicle image did not settle".into());
                }
                return Ok(());
            }
            if r.age() >= 15 {
                if r.index == 3 {
                    info!(
                        "REVIEW R4 MOTION COMPLETE walk_lip={} drive_lip={} walk_wall={} drive_wall={} all_pass={}",
                        r.passed[0],
                        r.passed[1],
                        r.passed[2],
                        r.passed[3],
                        r.passed.iter().all(|&b| b)
                    );
                    capture(world, r, None)?;
                    r.next(Phase::Final);
                } else {
                    r.index += 1;
                    r.probe = None;
                    r.next(Phase::Place);
                }
            }
        }
        Phase::Final => {
            if r.captures.iter().all(|p| p.is_file()) {
                let pass = r.passed.iter().all(|&b| b);
                r.next(Phase::Done);
                world.write_message(if pass {
                    AppExit::Success
                } else {
                    AppExit::error()
                });
            } else if r.age() > 300 {
                return Err("native capture not actually persisted".into());
            }
        }
        Phase::Done | Phase::Failed => {}
    }
    Ok(())
}
pub(super) fn frame(world: &mut World, frame: u32) {
    let marked = crate::test_world::for_world(world).mode() == crate::test_world::Mode::Review;
    if !marked || !crate::session::volume_requested() || !smooth_surface::enabled() {
        if frame == 30 {
            error!("REVIEW R4 MOTION requires marked Solo volume R4 opt-in");
            world.write_message(AppExit::error());
        }
        return;
    }
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
    {
        return;
    }
    let Some(mut r) = world.remove_resource::<MotionReview>() else {
        return;
    };
    if let Err(e) = run_frame(world, &mut r, frame) {
        error!("REVIEW R4 MOTION FAIL phase={:?} reason={e}", r.phase);
        if let Some(p) = world
            .resource::<Players>()
            .get(world.resource::<LocalPlayer>().0)
        {
            let look = p.pose.look;
            stop(world, look);
        }
        r.next(Phase::Failed);
        world.write_message(AppExit::error());
    }
    world.insert_resource(r);
}
