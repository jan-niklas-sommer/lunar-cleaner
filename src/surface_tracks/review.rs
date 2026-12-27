//! E178 native review: actual authoritative walking/sprint/jump, real buy,
//! entry/drive/exit and real handheld thaw. Only seeded scene placement and
//! separately booked accelerated *funding* are fixture preparation. Marks are
//! observed from the production adapter, never inserted by this fixture.
use super::{SurfaceTrackStats, SurfaceTracks};
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{registry::ModelReady, transport::VehicleModel},
    planet::{
        excavation::VolumeHit, grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound,
        volume_view::review_volume_surface_ready,
    },
    player::controller::LocalBody,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch,
        TickVolume, types::*,
    },
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::{ToolFrame, travel},
    },
    vehicles::{
        fleet::{Driver, Fleet, VehicleKind, tangent},
        terrain_contact::{VolumeContact, vehicle_parking_pose},
    },
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::{
    collections::BTreeSet,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

const SEED: u64 = 42;
// Test geometry only: the existing 34m / 7m centre-line gate left too little
// room beyond the jump, vehicle placement, curve and braking. Reserve a real
// 48m / 12m snow corridor; never substitute a height or material.
const ROUTE_LENGTH_M: f64 = 48.;
const ROUTE_HALF_WIDTH_M: f64 = 6.;
const FUND_RADIUS_M: f64 = 4.5;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RouteKind {
    Natural,
    Starter,
}
#[derive(Clone, Copy, Debug)]
struct Site {
    start: DVec3,
    heading: DVec3,
    fund: DVec3,
    route: RouteKind,
}
#[derive(Clone, Copy)]
struct Shot {
    eye: DVec3,
    target: DVec3,
    up: DVec3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Setup,
    Ready,
    Walk,
    WalkStop,
    Sprint,
    SprintStop,
    Jump,
    JumpStop,
    WalkPicture,
    Buy,
    Enter,
    DriveReady,
    Drive,
    Brake,
    DrivePicture,
    Exit,
    MeltBuy,
    Approach,
    MeltStop,
    MeltBefore,
    Melt,
    MeltAfter,
    Finish,
}
#[derive(Resource)]
struct Review {
    phase: Phase,
    boot: Instant,
    frames: u32,
    since: f64,
    path: PathBuf,
    site: Option<Site>,
    start: DVec3,
    walk_end: DVec3,
    sprint_end: DVec3,
    car: Option<VehicleId>,
    car_start: DVec3,
    car_forward: DVec3,
    walk_marks: u64,
    sprint_marks: u64,
    air_marks: u64,
    air_start: Option<DVec3>,
    air_distance: f64,
    air_frames: u32,
    saw_sprint: bool,
    drive_marks: u64,
    drive_m: f64,
    last_car_pos: DVec3,
    drive_png: bool,
    requested: bool,
    melt_target: Option<DVec3>,
    shot: Option<Shot>,
    melt_before: f64,
    melt_direct: f64,
    melt_active: usize,
    melt_invalidated: u64,
    prepared_m3: f64,
    prepared_earned: f64,
    prepared_money: f64,
}
impl Review {
    fn next(&mut self, phase: Phase, now: f64) {
        self.phase = phase;
        self.since = now;
        self.requested = false;
        info!("E178_NATIVE_STAGE {phase:?}");
    }
}
/// True current E97 snow surface, including the naturally generated starter
/// snow when explicitly selected. The latter is not a fabricated ice slab:
/// the immutable starter profile itself must still exist at each query.
fn route_snow(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    home: &HomeBase,
    dir: DVec3,
    kind: RouteKind,
) -> Option<f64> {
    let sample = volume.sample(grid, dir).ok()?;
    let depth_ok = match kind {
        RouteKind::Natural => sample.remaining_m > 0.06,
        RouteKind::Starter => {
            volume.relief.start_weight(dir) == Some(1.)
                && sample.removed_m == 0.
                && (sample.remaining_m - volume.profile.starter_total_mm() as f64 / 1000.).abs()
                    < 1e-9
        }
    };
    (depth_ok
        && sample.material == Some(MaterialId::Snow)
        && sample.normal.dot(dir) > 0.98
        && !home.reserves_surface(dir * sample.outer_radius_m, 0.3))
    .then_some(sample.outer_radius_m)
}

/// Recheck all real corridor probes and the actual finite-wheel support —
/// not a smooth bed-only normal, visual mesh or the old reference sphere.
fn route_valid(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    home: &HomeBase,
    start: DVec3,
    heading: DVec3,
    kind: RouteKind,
) -> bool {
    let radius = grid.radius();
    let snow = |dir| route_snow(grid, volume, home, dir, kind);
    // Cheap far-end/middle rejection before the detailed corridor sweep.
    if [0., ROUTE_LENGTH_M / 2., ROUTE_LENGTH_M]
        .into_iter()
        .any(|m| snow(travel(start, heading, m, radius)).is_none())
    {
        return false;
    }
    let offsets = [-ROUTE_HALF_WIDTH_M, -3., 0., 3., ROUTE_HALF_WIDTH_M];
    let mut previous: Option<[f64; 5]> = None;
    // Twice the old longitudinal resolution and five transverse samples,
    // retaining the original maximum radial change limits.
    for k in 0..=ROUTE_LENGTH_M as usize {
        let d = travel(start, heading, k as f64, radius);
        let side = tangent(heading, d).cross(d).normalize();
        let Some(center) = snow(d) else { return false };
        let mut row = [0.; 5];
        for (i, offset) in offsets.into_iter().enumerate() {
            let Some(y) = snow(travel(d, side, offset, radius)) else {
                return false;
            };
            if (y - center).abs() > 0.45 || previous.is_some_and(|last| (last[i] - y).abs() > 0.38)
            {
                return false;
            }
            row[i] = y;
        }
        previous = Some(row);
    }
    let contact = VolumeContact { grid, volume };
    // Candidate purchase begins near the actual walk/sprint/jump endpoint;
    // sample potential parking/curve support in the latter half as well.
    // This does not claim that a drive passed: its real native gates remain.
    for m in [18., 22., 28., 34., 40., 44.] {
        let center = travel(start, heading, m, radius);
        let side = tangent(heading, center).cross(center).normalize();
        for offset in [-2.5, 0., 2.5] {
            let d = travel(center, side, offset, radius);
            let Some(pos) =
                vehicle_parking_pose(&contact, VehicleKind::GKlasse, d, tangent(heading, d))
            else {
                return false;
            };
            if home.reserves_surface(pos, VehicleKind::GKlasse.hull_radius_m()) {
                return false;
            }
        }
    }
    true
}

/// A separate real funding disc, safely outside the whole measured route.
/// Choose a conservatively thick footprint from the exact profile, not an
/// invented wallet. `fund` still requires actual E97 receipt and catalogue
/// money before running any movement.
fn find_fund(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    home: &HomeBase,
    values: &Balancing,
    start: DVec3,
    heading: DVec3,
) -> Option<DVec3> {
    let r = grid.radius();
    let price = values.fahrzeuge["g_klasse"].preis + values.werkzeuge["sturmfeuerzeug"].preis;
    let min_credit = MaterialId::ALL
        .into_iter()
        .map(|m| volume.profile.material(m).erloes_pro_m3)
        .fold(f64::INFINITY, f64::min);
    let depth_min =
        (price * 2. / (std::f64::consts::PI * FUND_RADIUS_M.powi(2) * min_credit)).max(0.16);
    let side = heading.cross(start).normalize();
    for distance in [80., 120., 200., 300.] {
        for i in 0..8 {
            let angle = f64::from(i) * std::f64::consts::TAU / 8.;
            let d = travel(
                start,
                -heading * angle.cos() + side * angle.sin(),
                distance,
                r,
            );
            if d.distance(start) * r <= ROUTE_LENGTH_M + ROUTE_HALF_WIDTH_M + 2. * FUND_RADIUS_M {
                continue;
            }
            let a = d.any_orthonormal_vector();
            let b = d.cross(a).normalize();
            if [
                d,
                travel(d, a, FUND_RADIUS_M, r),
                travel(d, -a, FUND_RADIUS_M, r),
                travel(d, b, FUND_RADIUS_M, r),
                travel(d, -b, FUND_RADIUS_M, r),
            ]
            .into_iter()
            .all(|probe| {
                volume.sample(grid, probe).is_ok_and(|sample| {
                    sample.remaining_m > depth_min
                        && !home.reserves_surface(probe * sample.outer_radius_m, FUND_RADIUS_M + 1.)
                })
            }) {
                return Some(d);
            }
        }
    }
    None
}

fn choose_site(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    home: &HomeBase,
    values: &Balancing,
) -> Result<Site, String> {
    let radius = grid.radius();
    let mut tries = 0usize;
    let mut candidate = |center: DVec3, forward: DVec3, route| {
        tries += 1;
        let forward = tangent(forward, center);
        let start = travel(center, -forward, ROUTE_LENGTH_M / 2., radius);
        let heading = tangent(forward, start);
        if !route_valid(grid, volume, home, start, heading, route) {
            return None;
        }
        let fund = find_fund(grid, volume, home, values, start, heading)?;
        let site = Site {
            start,
            heading,
            fund,
            route,
        };
        info!(
            "E178_NATIVE_SITE kind={route:?} candidates={tries} corridor={}x{}m fund_distance_m={:.3}",
            ROUTE_LENGTH_M,
            ROUTE_HALF_WIDTH_M * 2.,
            start.distance(fund) * radius
        );
        Some(site)
    };

    // Historical 70 nearby hex centroids did not represent the real 8m E96
    // Cartesian deposition cells. Probe a deterministic broad mix of nearby
    // and low-latitude fields, then off-centre routes independent of charts.
    // No unbounded search: at most (96+96)*8 + 48*4*8 natural headings.
    let mut fields = grid
        .ids()
        .filter_map(|h| {
            let d = grid.center(h);
            let distance = d.distance(home.anchor) * radius;
            (distance
                > volume.relief.start_radius_m()
                    + volume.profile.strata.relief.start_uebergang_m
                    + ROUTE_LENGTH_M / 2.
                    + ROUTE_HALF_WIDTH_M)
                .then_some((distance, d.y.abs(), h))
        })
        .collect::<Vec<_>>();
    fields.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let mut field_ids = fields.iter().take(96).map(|p| p.2).collect::<Vec<_>>();
    let mut seen: BTreeSet<_> = field_ids.iter().copied().collect();
    fields.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then(a.0.total_cmp(&b.0))
            .then(a.2.cmp(&b.2))
    });
    for (_, _, h) in fields.into_iter().take(96) {
        if seen.insert(h) {
            field_ids.push(h);
        }
    }
    for h in field_ids.iter().copied() {
        let center = grid.center(h);
        let a = center.any_orthonormal_vector();
        let b = center.cross(a).normalize();
        for i in 0..8 {
            let angle = f64::from(i) * std::f64::consts::TAU / 8.;
            if let Some(site) = candidate(
                center,
                a * angle.cos() + b * angle.sin(),
                RouteKind::Natural,
            ) {
                return Ok(site);
            }
        }
    }
    // Offset from the field centre by genuine metric distances; macro strata
    // are not aligned to the Voronoi centres or neighbouring chart axes.
    for h in field_ids.iter().step_by(4).take(48).copied() {
        let center = grid.center(h);
        let a = center.any_orthonormal_vector();
        let b = center.cross(a).normalize();
        for offset in [a, -a, b, -b] {
            let c = travel(center, offset, 12., radius);
            let x = c.any_orthonormal_vector();
            let y = c.cross(x).normalize();
            for i in 0..8 {
                let angle = f64::from(i) * std::f64::consts::TAU / 8.;
                if let Some(site) =
                    candidate(c, x * angle.cos() + y * angle.sin(), RouteKind::Natural)
                {
                    return Ok(site);
                }
            }
        }
    }
    // A genuine alternative: the actual game's untouched snow-coated starter
    // cap (20mm Snow + 40mm Ice in the shipped profile) is still curved snow
    // supported by E97. Move well to the side of the reserved station so all
    // wheel, walk, jump, entry, exit and real thaw phases remain applicable.
    // The full unchanged route_valid gate applies; any previously melted
    // starter or a smaller custom cap rejects the candidate instead.
    for side in [home.right(), -home.right()] {
        let offset = home.deck_half_width() + ROUTE_HALF_WIDTH_M + 6.;
        let center = travel(home.anchor, side, offset, radius);
        for forward in [home.forward, -home.forward] {
            if let Some(site) = candidate(center, forward, RouteKind::Starter) {
                return Ok(site);
            }
        }
    }
    drop(candidate);
    Err(format!(
        "no real wide snow route in seed42 after {tries} bounded candidates (natural/starter); snow/support/funding gates unchanged"
    ))
}

fn choose(world: &World) -> Result<Site, String> {
    choose_site(
        world.resource::<PlanetGrid>(),
        world
            .resource::<IceWorld>()
            .volume()
            .ok_or("missing volume")?,
        world.resource::<HomeBase>(),
        world.resource::<Balancing>(),
    )
}

fn fund(world: &mut World, site: Site) -> Result<(), String> {
    // Test-only accelerated, separately booked real volume outside the route.
    // No fabricated balance. All measured later movement/melt is ordinary.
    let before = world.resource::<Ledger>().earned;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
        let grid=world.resource::<PlanetGrid>();let values=world.resource::<Balancing>();let v=ice.volume_mut().ok_or("no volume")?;
        let radius=FUND_RADIUS_M;let worst=|f|MaterialId::ALL.into_iter().map(|m|{let p=v.profile.material(m);p.waerme_pro_m3/p.efficiency(f)}).fold(0.,f64::max);
        let family=ToolFamily::ALL.into_iter().filter(|&f|MaterialId::ALL.into_iter().all(|m|v.profile.material(m).efficiency(f)>0.))
            .min_by(|&a,&b|worst(a).total_cmp(&worst(b))).ok_or("no common heat family")?;
        let raw=(std::f64::consts::PI*radius*radius*v.profile.strata.verteilung.max_saeule_m*worst(family)*1.35*MICRO_HEAT_PER_UNIT as f64).ceil();
        if !(raw.is_finite()&&raw>0.&&raw<u64::MAX as f64){return Err("fund energy invalid".to_owned());}
        let thermal=ThermalHit{family,energy_uj:raw as u64};
        let hit=VolumeHit{surface:SurfaceHit{cause:Cause::Dev,shape:HitShape::Disc{center:site.fund,radius_m:radius},max_area_m2:None,thermal:Some(thermal)},thermal};
        let (report,receipt)=v.process(grid,values,&mut ledger,&[hit])?;
        if receipt.is_none()||report.deltas.is_empty(){return Err("funding absent".to_owned());}
        let price=values.fahrzeuge["g_klasse"].preis+values.werkzeuge["sturmfeuerzeug"].preis;
        if ledger.money<price||ledger.earned<=before{return Err("real preparation funding below catalog price".to_owned());}
        info!("E178_NATIVE_FUND actual_earned_delta={:.6} real_removed_m3={:.6} required_price={price:.2}",ledger.earned-before,v.removed_m3());Ok(())
    }))
}
fn player(world: &World) -> Result<crate::session::PlayerState, String> {
    world
        .resource::<Players>()
        .get(world.resource::<LocalPlayer>().0)
        .cloned()
        .ok_or("local player missing".into())
}
fn place(world: &mut World, site: Site) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let radius = world
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .outer_radius(grid, site.start)
        .ok_or("actual start support missing")?;
    let pose = PlayerPose {
        pos: site.start * radius,
        look: site.heading,
    };
    let id = world.resource::<LocalPlayer>().0;
    let mut players = world.resource_mut::<Players>();
    let p = players.get_mut(id).ok_or("local player missing")?;
    p.pose = pose;
    p.reset_motion(radius);
    p.using_tool = false;
    p.vehicle = None;
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    Ok(())
}
fn walk(world: &mut World, direction: DVec3, amount: f32, sprint: bool) {
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            forward: amount,
            sprint,
            look: direction,
            enabled: true,
            ..default()
        }));
}
fn stop_walk(world: &mut World) {
    let look = player(world).map_or(DVec3::Z, |p| p.pose.look);
    walk(world, look, 0., false);
}
fn drive(world: &mut World, throttle: f32, steer: f32) {
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Drive(DriveIntent {
            throttle,
            steer,
            ..default()
        }));
}
fn ready(world: &World, at: DVec3) -> bool {
    review_volume_surface_ready(world, world.resource::<PlanetGrid>().hex_at(at))
}
fn picture(world: &mut World, path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err("nonfresh E178 picture".into());
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.to_owned()));
    Ok(())
}
fn written(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() > 1024)
}
fn view(world: &mut World, shot: Shot) {
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut cam) = q.single_mut(world) {
        *cam = Transform::from_translation(render_translation(shot.eye, origin))
            .looking_at(render_translation(shot.target, origin), shot.up.as_vec3());
    }
}
fn overview(a: DVec3, b: DVec3, height: f64, side_m: f64) -> Shot {
    let target = (a + b) * 0.5;
    let up = target.normalize();
    let axis = tangent(b - a, up);
    let side = axis.cross(up).normalize();
    Shot {
        eye: target + up * height + side * side_m - axis * 3.,
        target,
        up,
    }
}
fn walk_view(world: &mut World) -> Result<(), String> {
    let p = player(world)?;
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(p.pose, epoch);
    Ok(())
}
fn stats(world: &World) -> (u64, u64, usize, u64) {
    let s = world.resource::<SurfaceTrackStats>();
    (
        s.foot_marks,
        s.tire_marks,
        s.pool.active,
        s.pool.invalidated,
    )
}
fn select_melt_target(world: &World, near: DVec3) -> Option<DVec3> {
    let state = world.resource::<SurfaceTracks>();
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume()?;
    state
        .pool
        .centers()
        .filter_map(|(_, c)| {
            let p = state.anchor + c.position.as_dvec3();
            let d = p.distance(near);
            (d < 8. && v.sample(grid, p.normalize()).ok()?.material == Some(MaterialId::Snow))
                .then_some((d, p))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}
fn actual_melt(world: &mut World, p: DVec3, active: bool) -> Result<(), String> {
    let actor = player(world)?;
    let eye = actor.pose.pos
        + actor.pose.pos.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let grid = world.resource::<PlanetGrid>();
    let target = p.normalize()
        * world
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .outer_radius(grid, p.normalize())
            .ok_or("actual marking top missing")?;
    let aim = (target - eye).normalize();
    walk(world, aim, 0., false);
    world.resource_mut::<Outbox>().push(ActionKind::UseTool {
        active,
        from: eye,
        aim,
    });
    Ok(())
}
fn confirm(mut r: ResMut<Review>, tick: Res<TickVolume>, local: Res<LocalPlayer>) {
    if r.phase != Phase::Melt {
        return;
    }
    for d in &tick.deltas {
        if d.cause == Cause::Player(local.0) {
            r.melt_direct += d.direct_m3(MaterialId::Snow);
        }
    }
}

pub(super) fn install(app: &mut App) {
    if std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("tracks:native") {
        return;
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let path = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from);
    let valid = args.iter().any(|s| s == "--solo")
        && args.iter().any(|s| s == "--volume")
        && args.iter().all(|s| s == "--solo" || s == "--volume")
        && std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() == Ok("6000")
        && path.as_ref().is_some_and(|p| {
            p.parent().is_some_and(|d| d.is_dir())
                && !p.exists()
                && [
                    "view-walk.png",
                    "view-drive-active.png",
                    "view-drive.png",
                    "view-melt-before.png",
                ]
                .iter()
                .all(|n| !p.with_file_name(n).exists())
        });
    if !valid {
        app.add_systems(Startup, || {
            fail_review("unsafe nonfresh review args");
        });
        return;
    }
    app.insert_resource(Review {
        phase: Phase::Setup,
        boot: Instant::now(),
        frames: 0,
        since: 0.,
        path: path.unwrap(),
        site: None,
        start: DVec3::ZERO,
        walk_end: DVec3::ZERO,
        sprint_end: DVec3::ZERO,
        car: None,
        car_start: DVec3::ZERO,
        car_forward: DVec3::ZERO,
        walk_marks: 0,
        sprint_marks: 0,
        air_marks: 0,
        air_start: None,
        air_distance: 0.,
        air_frames: 0,
        saw_sprint: false,
        drive_marks: 0,
        drive_m: 0.,
        last_car_pos: DVec3::ZERO,
        drive_png: false,
        requested: false,
        melt_target: None,
        shot: None,
        melt_before: 0.,
        melt_direct: 0.,
        melt_active: 0,
        melt_invalidated: 0,
        prepared_m3: 0.,
        prepared_earned: 0.,
        prepared_money: 0.,
    })
    .add_systems(
        FixedUpdate,
        confirm
            .after(SimSet::Output)
            .run_if(in_state(GameState::Playing)),
    )
    .add_systems(PostUpdate, frame.after(ToolFrame::Input));
}
fn step(world: &mut World, r: &mut Review, now: f64) -> Result<(), String> {
    let age = now - r.since;
    if r.phase == Phase::Setup {
        if world.resource::<RoundInfo>().seed != SEED {
            crate::session::begin_new_solo(world, SEED)?;
            return Ok(());
        }
        if age < 0.7 {
            return Ok(());
        }
        let site = choose(world)?;
        fund(world, site)?;
        place(world, site)?;
        r.site = Some(site);
        r.start = player(world)?.pose.pos;
        r.prepared_m3 = world.resource::<IceWorld>().volume().unwrap().removed_m3();
        r.prepared_earned = world.resource::<Ledger>().earned;
        r.prepared_money = world.resource::<Ledger>().money;
        info!(
            "E178_NATIVE_PLAN actual_snow_route kind={:?} start={:?} heading={:?}",
            site.route, site.start, site.heading
        );
        r.next(Phase::Ready, now);
        return Ok(());
    }
    let site = r.site.ok_or("missing site")?;
    let p = player(world)?;
    let (feet, tyres, active, invalidated) = stats(world);
    let heading = tangent(site.heading, p.pose.pos.normalize());
    let slow = p.motion.velocity.length() < 0.12;
    match r.phase {
        Phase::Ready => {
            stop_walk(world);
            if p.motion.grounded && ready(world, p.pose.pos) && age >= 1.2 {
                r.next(Phase::Walk, now);
            }
        }
        Phase::Walk => {
            walk(world, heading, 1., false);
            if age >= 1.8 {
                stop_walk(world);
                r.next(Phase::WalkStop, now);
            }
        }
        Phase::WalkStop => {
            stop_walk(world);
            if slow && p.motion.grounded {
                r.walk_marks = feet;
                r.walk_end = p.pose.pos;
                if feet < 2 || p.pose.pos.distance(r.start) < 4. {
                    return Err(format!(
                        "actual grounded walk insufficient tracks={feet} distance={}",
                        p.pose.pos.distance(r.start)
                    ));
                }
                info!(
                    "E178_NATIVE_WALK real_distance_m={:.4} actual_foot_marks={feet} step_seq={}",
                    p.pose.pos.distance(r.start),
                    p.motion.step_seq
                );
                r.next(Phase::Sprint, now);
            }
        }
        Phase::Sprint => {
            walk(world, heading, 1., true);
            r.saw_sprint |= p.motion.sprinting;
            if age >= 1.1 {
                stop_walk(world);
                r.next(Phase::SprintStop, now);
            }
        }
        Phase::SprintStop => {
            stop_walk(world);
            if slow && p.motion.grounded {
                r.sprint_marks = feet.saturating_sub(r.walk_marks);
                r.sprint_end = p.pose.pos;
                if !r.saw_sprint || r.sprint_marks < 2 || p.pose.pos.distance(r.walk_end) < 4. {
                    return Err(format!(
                        "actual sprint insufficient tracks={} distance={}",
                        r.sprint_marks,
                        p.pose.pos.distance(r.walk_end)
                    ));
                }
                info!(
                    "E178_NATIVE_SPRINT actual_sprinting=true real_distance_m={:.4} new_foot_marks={}",
                    p.pose.pos.distance(r.walk_end),
                    r.sprint_marks
                );
                r.next(Phase::Jump, now);
            }
        }
        Phase::Jump => {
            if !r.requested {
                r.requested = true;
                world.resource_mut::<Outbox>().push(ActionKind::Jump);
            }
            walk(world, heading, 0.6, false);
            if !p.motion.grounded {
                if r.air_start.is_none() {
                    r.air_start = Some(p.pose.pos);
                    r.air_marks = feet;
                }
                r.air_frames += 1;
                r.air_distance = r
                    .air_distance
                    .max(p.pose.pos.distance(r.air_start.unwrap()));
                if feet != r.air_marks {
                    return Err("foot impression added in actual jump air interval".into());
                }
            } else if r.air_frames > 0 {
                stop_walk(world);
                r.next(Phase::JumpStop, now);
            } else if age > 2. {
                return Err("real jump never airborne".into());
            }
        }
        Phase::JumpStop => {
            stop_walk(world);
            if p.motion.grounded && slow {
                if r.air_frames < 3 || r.air_distance < 0.35 {
                    return Err("airborne path not demonstrated".into());
                }
                info!(
                    "E178_NATIVE_JUMP actual_air_frames={} real_air_distance_m={:.3} no_air_marks=true",
                    r.air_frames, r.air_distance
                );
                r.shot = Some(overview(r.start, p.pose.pos, 11., 10.));
                r.next(Phase::WalkPicture, now);
            }
        }
        Phase::WalkPicture => {
            let shot = r.shot.unwrap();
            view(world, shot);
            stop_walk(world);
            let png = r.path.with_file_name("view-walk.png");
            if age > 1.0 && ready(world, shot.target) && active >= 4 && !r.requested {
                picture(world, &png)?;
                r.requested = true;
            }
            if written(&png) {
                walk_view(world)?;
                r.next(Phase::Buy, now);
            }
        }
        Phase::Buy => {
            stop_walk(world);
            if !r.requested {
                r.requested = true;
                world.resource_mut::<Outbox>().push(ActionKind::Buy {
                    item: ItemKey {
                        category: Category::Fahrzeug,
                        key: "g_klasse".into(),
                    },
                    at: p.pose.pos,
                });
            }
            if let Some(car) = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| v.kind == VehicleKind::GKlasse)
            {
                r.car = Some(car.id);
                r.next(Phase::Enter, now);
            } else if age > 4. {
                return Err("actual G-Klasse buy did not complete".into());
            }
        }
        Phase::Enter => {
            let id = r.car.unwrap();
            if !r.requested {
                r.requested = true;
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::EnterVehicle(id));
            }
            if p.vehicle == Some(id) {
                r.next(Phase::DriveReady, now);
            } else if age > 4. {
                return Err("actual G-Klasse entry failed".into());
            }
        }
        Phase::DriveReady => {
            drive(world, 0., 0.);
            let id = r.car.unwrap();
            let car = world
                .resource::<Fleet>()
                .all
                .get(&id)
                .ok_or("car missing")?;
            let pos = car.pos;
            let forward = car.forward;
            let driver = car.driver;
            let mut models = world.query_filtered::<&VehicleModel, With<ModelReady>>();
            let loaded = models.iter(world).any(|m| m.0 == id);
            if age > 1.3
                && ready(world, pos)
                && loaded
                && driver == Some(Driver::Player(p.id))
                && p.vehicle == Some(id)
            {
                r.car_start = pos;
                r.car_forward = forward;
                r.last_car_pos = pos;
                r.drive_marks = tyres;
                r.next(Phase::Drive, now);
            }
        }
        Phase::Drive => {
            let id = r.car.unwrap();
            let v = world
                .resource::<Fleet>()
                .all
                .get(&id)
                .ok_or("car missing during drive")?;
            let pos = v.pos;
            let speed = v.speed.abs();
            let flying = v.flying;
            r.drive_m += pos.distance(r.last_car_pos);
            r.last_car_pos = pos;
            if flying {
                return Err("road vehicle unexpectedly flying".into());
            }
            drive(world, 0.62, 0.18);
            if !r.drive_png
                && age >= 1.0
                && tyres.saturating_sub(r.drive_marks) >= 8
                && speed > 0.5
                && ready(world, pos)
            {
                picture(world, &r.path.with_file_name("view-drive-active.png"))?;
                r.drive_png = true;
            }
            if age >= 3.0 {
                drive(world, 0., 0.);
                r.next(Phase::Brake, now);
            }
        }
        Phase::Brake => {
            drive(world, 0., 0.);
            let v = world
                .resource::<Fleet>()
                .all
                .get(&r.car.unwrap())
                .ok_or("car missing")?;
            r.drive_m += v.pos.distance(r.last_car_pos);
            r.last_car_pos = v.pos;
            if v.speed.abs() < 0.1 && age > 0.3 {
                let turn = r.car_forward.angle_between(v.forward).abs();
                if !r.drive_png
                    || !written(&r.path.with_file_name("view-drive-active.png"))
                    || tyres.saturating_sub(r.drive_marks) < 8
                    || r.drive_m < 3.
                    || turn < 0.04
                {
                    return Err(format!(
                        "actual curved ride insufficient marks={} distance={} turn={turn}",
                        tyres.saturating_sub(r.drive_marks),
                        r.drive_m
                    ));
                }
                info!(
                    "E178_NATIVE_DRIVE actual_distance_m={:.4} actual_turn_rad={turn:.4} new_tyre_marks={} capacity={} active={active}",
                    r.drive_m,
                    tyres.saturating_sub(r.drive_marks),
                    world.resource::<SurfaceTrackStats>().pool.capacity
                );
                r.shot = Some(overview(r.car_start, v.pos, 10., 7.));
                r.next(Phase::DrivePicture, now);
            }
        }
        Phase::DrivePicture => {
            let shot = r.shot.unwrap();
            view(world, shot);
            drive(world, 0., 0.);
            let png = r.path.with_file_name("view-drive.png");
            if age > 1.0 && ready(world, shot.target) && !r.requested {
                picture(world, &png)?;
                r.requested = true;
            }
            if written(&png) {
                *world.resource_mut::<CameraMode>() = CameraMode::Vehicle(r.car.unwrap());
                r.next(Phase::Exit, now);
            }
        }
        Phase::Exit => {
            drive(world, 0., 0.);
            if !r.requested {
                r.requested = true;
                world.resource_mut::<Outbox>().push(ActionKind::ExitVehicle);
            }
            if p.vehicle.is_none() && p.motion.grounded {
                walk_view(world)?;
                r.next(Phase::MeltBuy, now);
            } else if age > 4. {
                return Err("actual exit failed".into());
            }
        }
        Phase::MeltBuy => {
            stop_walk(world);
            if !r.requested {
                r.requested = true;
                world.resource_mut::<Outbox>().push(ActionKind::Buy {
                    item: ItemKey {
                        category: Category::Werkzeug,
                        key: "sturmfeuerzeug".into(),
                    },
                    at: p.pose.pos,
                });
            }
            if p.tool == "sturmfeuerzeug" {
                let before = world.resource::<IceWorld>().volume().unwrap().removed_m3();
                let ledger = world.resource::<Ledger>();
                let costs = world.resource::<Balancing>().fahrzeuge["g_klasse"].preis
                    + world.resource::<Balancing>().werkzeuge["sturmfeuerzeug"].preis;
                if (before - r.prepared_m3).abs() > 1e-9
                    || (ledger.earned - r.prepared_earned).abs() > 1e-9
                    || (ledger.money - (r.prepared_money - costs)).abs() > 0.001
                {
                    return Err(
                        "passive tracks altered mass or wallet beyond actual catalog buys".into(),
                    );
                }
                r.melt_target = Some(
                    select_melt_target(world, p.pose.pos)
                        .ok_or("no nearby actual mark for normal thaw")?,
                );
                r.next(Phase::Approach, now);
            } else if age > 4. {
                return Err("actual thaw tool buy failed".into());
            }
        }
        Phase::Approach => {
            let target = r.melt_target.unwrap();
            let d = p.pose.pos.distance(target);
            let direction = tangent(target - p.pose.pos, p.pose.pos.normalize());
            if d < 0.75 {
                stop_walk(world);
                r.next(Phase::MeltStop, now);
            } else {
                walk(world, direction, if d > 2. { 0.7 } else { 0.25 }, false);
            }
            if age > 6. {
                return Err("actual walk to mark failed".into());
            }
        }
        Phase::MeltStop => {
            stop_walk(world);
            if slow && p.motion.grounded {
                let t = r.melt_target.unwrap();
                if p.pose.pos.distance(t) > 1.0 {
                    return Err("actual thaw mark outside tool reach".into());
                }
                r.shot = Some(overview(
                    t - p.pose.look * 0.4,
                    t + p.pose.look * 0.4,
                    4.,
                    3.,
                ));
                r.next(Phase::MeltBefore, now);
            }
        }
        Phase::MeltBefore => {
            let shot = r.shot.unwrap();
            view(world, shot);
            stop_walk(world);
            let png = r.path.with_file_name("view-melt-before.png");
            if age > 1.0 && ready(world, shot.target) && active > 0 && !r.requested {
                picture(world, &png)?;
                r.requested = true;
            }
            if written(&png) {
                walk_view(world)?;
                r.melt_before = world.resource::<IceWorld>().volume().unwrap().removed_m3();
                r.melt_active = active;
                r.melt_invalidated = invalidated;
                r.next(Phase::Melt, now);
            }
        }
        Phase::Melt => {
            let target = r.melt_target.unwrap();
            actual_melt(world, target, true)?;
            if age >= 1.5
                && r.melt_direct > 0.
                && invalidated > r.melt_invalidated
                && active < r.melt_active
            {
                actual_melt(world, target, false)?;
                info!(
                    "E178_NATIVE_MELT real_player_snow_m3={:.9} actual_mass_delta={:.9} prior_marks={} remaining_marks={active} invalidated_delta={} no_fake_track_mass=true",
                    r.melt_direct,
                    world.resource::<IceWorld>().volume().unwrap().removed_m3() - r.melt_before,
                    r.melt_active,
                    invalidated - r.melt_invalidated
                );
                r.next(Phase::MeltAfter, now);
            } else if age > 5. {
                actual_melt(world, target, false)?;
                return Err(format!(
                    "actual melt/invalidation insufficient direct={} active={active} invalidated={invalidated}",
                    r.melt_direct
                ));
            }
        }
        Phase::MeltAfter => {
            let shot = r.shot.unwrap();
            view(world, shot);
            stop_walk(world);
            if age > 1.0 && ready(world, shot.target) && !p.using_tool && !r.requested {
                picture(world, &r.path)?;
                r.next(Phase::Finish, now);
            }
        }
        Phase::Finish => {
            if written(&r.path) {
                let s = world.resource::<SurfaceTrackStats>();
                info!(
                    "E178_NATIVE_COMPLETE foot_marks={} tyre_marks={} active={} capacity={} invalidated={} retained_bytes={} real_solo=true",
                    s.foot_marks,
                    s.tire_marks,
                    s.pool.active,
                    s.pool.capacity,
                    s.pool.invalidated,
                    s.pool.retained_bytes
                );
                world.write_message(AppExit::Success);
            } else if age > 5. {
                return Err("final image failed".into());
            }
        }
        Phase::Setup => unreachable!(),
    }
    Ok(())
}
/// The application's existing main ignores the AppExit return code. For this
/// explicit, isolated review only, fail the process with a flushed terminal
/// marker. Ordinary game sessions never install this review system.
fn fail_review(message: &str) -> ! {
    eprintln!("E178_NATIVE_FAILED {message}");
    let _ = std::io::stderr().flush();
    std::process::exit(1)
}
fn frame(world: &mut World) {
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    world.resource_scope(|world, mut r: Mut<Review>| {
        r.frames += 1;
        // The separate generic screenshot hook targets frame 6000. Never
        // let that unrelated fallback image/exit masquerade as E178 success.
        if r.boot.elapsed().as_secs_f64() > 75. || r.frames >= 5900 {
            fail_review(&format!(
                "track native timeout in {:?}, frames={}",
                r.phase, r.frames
            ));
        }
        if *world.resource::<Role>() != Role::Solo
            || *world.resource::<State<GameState>>().get() != GameState::Playing
        {
            return;
        }
        if let Err(e) = step(world, &mut r, now) {
            fail_review(&e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancing::strata::WorldSeed;

    fn genuine_world() -> World {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(SEED), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let mut world = World::new();
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(home);
        world.insert_resource(ice);
        world.insert_resource(Ledger::default());
        world
    }

    #[test]
    fn native_seed42_genuine_route_parking_funding_and_real_melt_rejection() {
        let mut world = genuine_world();
        let site = choose(&world).expect("bounded search must find actual current seed42 snow");
        {
            let grid = world.resource::<PlanetGrid>();
            let volume = world.resource::<IceWorld>().volume().unwrap();
            let home = world.resource::<HomeBase>();
            assert_eq!(grid.radius(), 2000.);
            assert_eq!(volume.profile.seed, WorldSeed(SEED));
            assert!(route_valid(
                grid,
                volume,
                home,
                site.start,
                site.heading,
                site.route
            ));
            assert!(
                site.start.distance(site.fund) * grid.radius()
                    > ROUTE_LENGTH_M + ROUTE_HALF_WIDTH_M + 2. * FUND_RADIUS_M
            );
            // Independently verify the untouched real starter alternative,
            // regardless of whether the broader natural search found a match.
            let center = travel(
                home.anchor,
                home.right(),
                home.deck_half_width() + ROUTE_HALF_WIDTH_M + 6.,
                grid.radius(),
            );
            let forward = tangent(home.forward, center);
            let start = travel(center, -forward, ROUTE_LENGTH_M / 2., grid.radius());
            let heading = tangent(forward, start);
            assert!(route_valid(
                grid,
                volume,
                home,
                start,
                heading,
                RouteKind::Starter
            ));
            assert!(
                !route_valid(
                    grid,
                    volume,
                    home,
                    home.anchor,
                    home.forward,
                    RouteKind::Starter
                ),
                "the genuinely snow-covered station footprint is not an allowed route"
            );
            eprintln!(
                "E178 CPU actual_seed42 radius={} route={:?} support_and_snow=true corridor={}x{} fund_distance={:.3}",
                grid.radius(),
                site.route,
                ROUTE_LENGTH_M,
                ROUTE_HALF_WIDTH_M * 2.,
                site.start.distance(site.fund) * grid.radius()
            );
        }
        // Existing accelerated but genuine preparation funding; no fixture
        // cash injection. It must not change the separate measured corridor.
        fund(&mut world, site).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let values = world.resource::<Balancing>();
        let home = world.resource::<HomeBase>();
        let volume = world.resource::<IceWorld>().volume().unwrap();
        assert!(world.resource::<Ledger>().earned > 0.);
        assert!(
            world.resource::<Ledger>().money
                >= values.fahrzeuge["g_klasse"].preis + values.werkzeuge["sturmfeuerzeug"].preis
        );
        assert!(route_valid(
            grid,
            volume,
            home,
            site.start,
            site.heading,
            site.route
        ));
        // Genuine E97 removal at the first corridor sample, using the existing
        // isolated review thermal fixture style. Source Snow must be gone and
        // no route can be accepted by pretending the original surface exists.
        world.resource_scope(|world, mut ice: Mut<IceWorld>| {
            world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                let grid = world.resource::<PlanetGrid>();
                let values = world.resource::<Balancing>();
                let volume = ice.volume_mut().unwrap();
                let heat = ThermalHit {
                    family: ToolFamily::Plasma,
                    energy_uj: 100_000_000_000,
                };
                let hit = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Dev,
                        shape: HitShape::Disc {
                            center: site.start,
                            radius_m: 0.3,
                        },
                        max_area_m2: None,
                        thermal: Some(heat),
                    },
                    thermal: heat,
                };
                let (report, receipt) = volume.process(grid, values, &mut ledger, &[hit]).unwrap();
                assert!(!report.deltas.is_empty() && receipt.is_some());
                assert_ne!(
                    volume.sample(grid, site.start).unwrap().material,
                    Some(MaterialId::Snow)
                );
                let home = world.resource::<HomeBase>();
                assert!(!route_valid(
                    grid,
                    volume,
                    home,
                    site.start,
                    site.heading,
                    site.route
                ));
            })
        });
    }
}
