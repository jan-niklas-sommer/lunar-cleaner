//! E109 opt-in native review, isolated fresh volume game only.
//! All excavation enters TickHits; all buys/place/assign/entry/drive enter
//! Outbox. Only test wallet, local viewpoint and the setup's aggregate heat
//! pulse are harness inputs. A solo guest Cause labels the setup trench;
//! it is NOT evidence of a separate connected second client.
use crate::{
    automation::drivers::Helpers,
    balancing::strata::MaterialId,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{registry::ModelReady, supply::BuildingVisualId, transport::VehicleModel},
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::controller::LocalBody,
    session::{
        GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch, TickHits,
        TickVolume, types::*,
    },
    shop::PurchaseFeedback,
    supply::{
        gas::GasNetwork,
        placement::{
            Buildings, connection_ground_path, great_circle, surface_distance, survey_connection,
        },
        solar::PowerNetwork,
    },
    tools::{thermal, use_tool::travel},
    vehicles::{
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        terrain_contact::{VolumeContact, work_ready},
    },
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    transform::TransformSystems,
};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Machines,
    Utility,
}
#[derive(Clone, Copy, Debug)]
struct Site {
    field: GasFieldId,
    from: DVec3,
    to: DVec3,
    store: DVec3,
    solar: DVec3,
    heading: DVec3,
    low: f64,
}
#[derive(Clone, Copy, Default, Debug)]
struct MotionEvidence {
    travel_m: f64,
    move_ticks: u64,
    work_move_ticks: u64,
    last_move_tick: Option<u64>,
    last_paid_tick: Option<u64>,
    closest_trench_m: Option<f64>,
}
impl MotionEvidence {
    fn current(self, tick: u64) -> bool {
        self.travel_m > 0.15
            && self.work_move_ticks > 0
            && self
                .last_move_tick
                .is_some_and(|t| tick.saturating_sub(t) <= 2)
            && self
                .last_paid_tick
                .is_some_and(|t| tick.saturating_sub(t) <= 6)
    }
    fn paid_age(self, tick: u64) -> u64 {
        self.last_paid_tick
            .map_or(u64::MAX, |last| tick.saturating_sub(last))
    }
}
#[derive(Resource, Default)]
struct Observed {
    direct: BTreeMap<Cause, [f64; 8]>,
    motion: BTreeMap<VehicleId, MotionEvidence>,
    ticks: u64,
}
#[derive(Resource)]
struct Review {
    case: Case,
    stage: u8,
    from: Instant,
    since: Instant,
    frame: u32,
    seed: u64,
    seed_ready: bool,
    path: PathBuf,
    hits: Vec<SurfaceHit>,
    site: Option<Site>,
    scene_dir: DVec3,
    heading: DVec3,
    machine: Option<VehicleId>,
    helper: Option<VehicleId>,
    machine_start: DVec3,
    machine_forward: DVec3,
    trench: DVec3,
    fuel: f64,
}
impl Review {
    fn next(&mut self, stage: u8) {
        self.stage = stage;
        self.since = Instant::now();
        info!("REVIEW E109 {:?} stage={stage}", self.case);
    }
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
    fn secondary(&self) -> PathBuf {
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("e109");
        self.path.with_file_name(format!("{stem}-helper.png"))
    }
}

pub(crate) fn install(app: &mut App) {
    let case = match std::env::var("EISPLANET_REVIEW_CASE").as_deref() {
        Ok("volume:machines") => Case::Machines,
        Ok("volume:utility") => Case::Utility,
        _ => return,
    };
    let args: Vec<_> = std::env::args().skip(1).collect();
    let allowed = args.iter().any(|a| a == "--solo")
        && args.iter().all(|a| a == "--solo" || a == "--volume")
        && crate::session::volume_requested()
        && std::env::var("EISPLANET_DEMO").as_deref() != Ok("1")
        && std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() == Ok("6000");
    let path = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from);
    if !allowed
        || path
            .as_ref()
            .is_none_or(|p| p.exists() || !p.parent().is_some_and(|p| p.is_dir()))
    {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!(
                "REVIEW E109 refused: fresh --solo volume, new PNG, 6000 frame fallback required"
            );
            exit.write(AppExit::error());
        });
        return;
    }
    let review = Review {
        case,
        stage: 0,
        from: Instant::now(),
        since: Instant::now(),
        frame: 0,
        seed: std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(42),
        seed_ready: false,
        path: path.unwrap(),
        hits: Vec::new(),
        site: None,
        scene_dir: DVec3::Y,
        heading: DVec3::Z,
        machine: None,
        helper: None,
        machine_start: DVec3::ZERO,
        machine_forward: DVec3::ZERO,
        trench: DVec3::ZERO,
        fuel: 0.,
    };
    if case == Case::Machines && review.secondary().exists() {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("REVIEW E109 secondary output exists");
            exit.write(AppExit::error());
        });
        return;
    }
    app.insert_resource(review)
        .init_resource::<Observed>()
        .add_systems(
            FixedUpdate,
            seed.in_set(SimSet::Tools)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            FixedUpdate,
            observe
                .in_set(SimSet::Output)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(PostUpdate, review_main.before(TransformSystems::Propagate));
}
fn seed(role: Res<Role>, mut review: ResMut<Review>, mut hits: ResMut<TickHits>) {
    if *role == Role::Solo {
        hits.0.append(&mut review.hits);
    }
}
fn observe(
    tick: Res<TickVolume>,
    fleet: Res<Fleet>,
    grid: Res<PlanetGrid>,
    review: Res<Review>,
    mut ev: ResMut<Observed>,
) {
    ev.ticks += 1;
    let now = ev.ticks;
    let radius = grid.radius();
    for (&id, v) in &fleet.all {
        let entry = ev.motion.entry(id).or_default();
        let actual = surface_distance(v.last_pos, v.pos, radius);
        if actual.is_finite() && actual > 1e-4 {
            entry.travel_m += actual;
            entry.move_ticks += 1;
            entry.last_move_tick = Some(now);
            if v.working {
                entry.work_move_ticks += 1;
            }
        }
        if Some(id) == review.machine
            && review.trench != DVec3::ZERO
            && review.machine_start != DVec3::ZERO
        {
            let distance = surface_distance(v.pos, review.trench, radius);
            if distance.is_finite() {
                entry.closest_trench_m =
                    Some(entry.closest_trench_m.map_or(distance, |d| d.min(distance)));
            }
        }
    }
    for d in &tick.deltas {
        let entry = ev.direct.entry(d.cause).or_default();
        let mut direct = 0.;
        for (i, mat) in MaterialId::ALL.into_iter().enumerate() {
            let amount = d.direct_m3(mat);
            entry[i] += amount;
            direct += amount;
        }
        if direct > 0.0
            && let Cause::Vehicle(id) = d.cause
        {
            ev.motion.entry(id).or_default().last_paid_tick = Some(now);
        }
    }
}
fn motion(world: &World, id: VehicleId) -> (u64, MotionEvidence) {
    let e = world.resource::<Observed>();
    (e.ticks, e.motion.get(&id).copied().unwrap_or_default())
}

fn positive(world: &World, cause: Cause) -> f64 {
    world
        .resource::<Observed>()
        .direct
        .get(&cause)
        .map_or(0., |p| p.iter().sum())
}
fn queue(world: &mut World, kind: ActionKind) {
    world.resource_mut::<Outbox>().push(kind);
}
fn buy(world: &mut World, key: &str, category: Category, at: DVec3) {
    queue(
        world,
        ActionKind::Buy {
            item: ItemKey {
                category,
                key: key.into(),
            },
            at,
        },
    );
}
fn place(world: &mut World, kind: BuildKind, at: DVec3, heading: DVec3) {
    queue(world, ActionKind::Place { kind, at, heading });
}
fn sample(world: &World, dir: DVec3) -> Option<crate::planet::volume_round::VolumeSurfaceSample> {
    world
        .resource::<IceWorld>()
        .volume()?
        .sample(world.resource::<PlanetGrid>(), dir)
        .ok()
}
fn snap(world: &mut World, dir: DVec3, heading: DVec3) -> bool {
    let Some(s) = sample(world, dir) else {
        return false;
    };
    let pos = dir.normalize() * s.outer_radius_m;
    let look = (heading - dir.normalize() * heading.dot(dir.normalize()))
        .normalize_or(dir.any_orthonormal_vector());
    let local = world.resource::<LocalPlayer>().0;
    let pose = PlayerPose { pos, look };
    if let Some(p) = world.resource_mut::<Players>().get_mut(local) {
        if p.vehicle.is_some() {
            return false;
        }
        p.pose = pose;
        p.reset_motion(s.outer_radius_m);
    } else {
        return false;
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    true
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
fn machine_camera(world: &mut World, v: &Vehicle) {
    let up = v.pos.normalize();
    let right = v.forward.cross(up);
    camera(
        world,
        v.pos - v.forward * 10.0 + right * 8.0 + up * 5.0,
        v.pos + v.forward * 2.0 + up * 1.1,
    );
}
fn fail(world: &mut World, s: &Review, why: &str) {
    let receipt = world
        .get_resource::<PurchaseFeedback>()
        .and_then(|f| f.0.get(&PlayerId::HOST));
    error!(
        "REVIEW E109 {:?} stage={} FAILED: {why}; receipt={receipt:?}",
        s.case, s.stage
    );
    world.write_message(AppExit::error());
}
fn heat(world: &World, shape: HitShape, equivalent_area_m2: f64) -> SurfaceHit {
    let v = world.resource::<IceWorld>().volume().unwrap();
    let thermal = thermal::vehicle_hit(&v.profile, "raumschiff", equivalent_area_m2)
        .expect("valid fixture profile");
    SurfaceHit {
        cause: Cause::Player(PlayerId::GUEST),
        shape,
        max_area_m2: None,
        thermal: Some(thermal),
    }
}
fn clear_disc(world: &World, dir: DVec3, r: f64, stress: f64) -> SurfaceHit {
    heat(
        world,
        HitShape::Disc {
            center: dir.normalize(),
            radius_m: r,
        },
        std::f64::consts::PI * r * r * stress,
    )
}
fn clear_lane(world: &World, from: DVec3, to: DVec3, width: f64, stress: f64) -> SurfaceHit {
    heat(
        world,
        HitShape::Lane {
            from: from.normalize(),
            to: to.normalize(),
            width_m: width,
        },
        surface_distance(from, to, world.resource::<PlanetGrid>().radius()) * width * stress,
    )
}
fn shot(world: &mut World, path: PathBuf) {
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}
fn ready(world: &mut World, id: VehicleId) -> bool {
    let mut q = world.query_filtered::<&VehicleModel, With<ModelReady>>();
    q.iter(world).any(|v| v.0 == id)
}

/// Confirm the actively published detailed E99 ground at the capture target
/// and camera, rather than assuming a model in starfield proves contact.
fn ground_ready(world: &mut World, at: DVec3) -> bool {
    let origin = world.resource::<WorldOrigin>().0;
    let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
    let Ok(t) = q.single(world) else {
        return false;
    };
    let eye = origin + t.translation.as_dvec3();
    let grid = world.resource::<PlanetGrid>();
    crate::planet::volume_view::review_volume_surface_ready(world, grid.hex_at(at))
        && crate::planet::volume_view::review_volume_surface_ready(world, grid.hex_at(eye))
}
fn buildings_ready(world: &mut World) -> bool {
    let mut q = world.query_filtered::<&BuildingVisualId, With<ModelReady>>();
    q.iter(world).count() >= 4
}

/// Pick actual hidden gas at the end of a generated, dry depression. Confirm
/// potential bed normals first; no artificial field/source/geometry is added.
fn utility_site(world: &World) -> Option<Site> {
    let grid = world.resource::<PlanetGrid>();
    let r = grid.radius();
    let ice = world.resource::<IceWorld>();
    let v = ice.volume()?;
    let survey = VolumeContact::new(grid, Some(ice))?;
    let sea = r + v.profile.strata.relief.kueste_hoehe_m;
    let bed = |d: DVec3| v.relief.ground_radius(d);
    let safe = |d: DVec3, slope: f64| {
        v.relief.sample(d).is_some_and(|p| {
            p.ground_radius_m > sea + 0.4
                && p.normal.angle_between(d.normalize()).to_degrees() < slope
        })
    };
    let mut fields = world
        .resource::<GasNetwork>()
        .fields
        .iter()
        .filter(|f| f.id != GasFieldId(0) && !f.revealed)
        .collect::<Vec<_>>();
    fields.sort_by(|a, b| {
        a.pos
            .distance(v.relief.start_direction() * r)
            .total_cmp(&b.pos.distance(v.relief.start_direction() * r))
            .then(a.id.cmp(&b.id))
    });
    for f in fields {
        let from = f.pos.normalize();
        if !safe(from, 6.) || v.relief.start_weight(from).unwrap_or(1.) > 0.0 {
            continue;
        }
        let east = from.any_orthonormal_vector();
        let north = from.cross(east);
        for k in 0..16 {
            let a = k as f64 * std::f64::consts::TAU / 16.;
            let heading = east * a.cos() + north * a.sin();
            let to = travel(from, heading, 12., r);
            let heights = (0..=12)
                .filter_map(|m| bed(travel(from, heading, f64::from(m), r)))
                .collect::<Vec<_>>();
            if heights.len() != 13
                || heights.iter().any(|h| *h < sea + 0.4)
                || heights.windows(2).any(|p| (p[1] - p[0]).abs() > 0.09)
                || !safe(to, 12.)
            {
                continue;
            }
            let low = heights[3..10].iter().copied().fold(f64::INFINITY, f64::min);
            if low + 0.025 >= heights[0].min(heights[12]) {
                continue;
            }
            let Some(paths) = survey_connection(
                &survey,
                from,
                to,
                heading,
                "gasanschluss",
                "pipeline",
                false,
            ) else {
                continue;
            };
            if !paths
                .iter()
                .any(|p| p.length() + 0.025 < paths[0].length().min(paths.last().unwrap().length()))
            {
                continue;
            }
            let side = heading.cross(from);
            for sign in [1., -1.] {
                let store = travel(from, side * sign, 6.0, r);
                let solar = travel(store, heading, 7.0, r);
                if safe(store, 4.)
                    && safe(solar, 7.)
                    && (0..=7).all(|m| safe(great_circle(store, solar, f64::from(m) / 7.), 12.))
                    && survey_connection(
                        &survey,
                        store,
                        solar,
                        heading,
                        "speicher",
                        "solarzelle",
                        true,
                    )
                    .is_some()
                {
                    return Some(Site {
                        field: f.id,
                        from,
                        to,
                        store,
                        solar,
                        heading,
                        low,
                    });
                }
            }
        }
    }
    None
}
fn utility(world: &mut World, s: &mut Review) {
    if s.stage == 0 {
        let Some(site) = utility_site(world) else {
            fail(world, s, "no real dry gas/depression layout");
            return;
        };
        s.site = Some(site);
        let player = site.from;
        if !snap(world, player, site.heading) {
            fail(world, s, "cannot stand at selected surface");
            return;
        }
        // Bounded setup pulse aggregation, real material rules/column store.
        s.hits = vec![
            clear_disc(world, site.from, 2.1, 4096.),
            clear_lane(world, site.from, site.to, 3.0, 4096.),
            clear_disc(world, site.to, 2.1, 4096.),
            clear_disc(world, site.store, 2.5, 4096.),
            clear_lane(world, site.store, site.solar, 3.0, 4096.),
            clear_disc(world, site.solar, 2.5, 4096.),
        ];
        s.next(1);
        return;
    }
    let site = s.site.unwrap();
    let locate = |w: &World, kind: BuildKind| {
        w.resource::<Buildings>()
            .all
            .values()
            .find(|b| b.kind == kind)
            .map(|b| b.id)
    };
    let source = BuildKind::Gasanschluss { field: site.field };
    let center = sample(world, great_circle(site.from, site.to, 0.5))
        .map(|p| great_circle(site.from, site.to, 0.5) * p.outer_radius_m);
    if let Some(center) = center {
        let up = center.normalize();
        camera(
            world,
            center + up * 10.0 - site.heading * 11.0 + site.heading.cross(up) * 13.0,
            center,
        );
    }
    match s.stage {
        1 => {
            let field = world
                .resource::<GasNetwork>()
                .fields
                .iter()
                .find(|f| f.id == site.field)
                .unwrap();
            if !field.revealed {
                return;
            }
            if sample(world, site.from).is_none_or(|p| p.remaining_m > 0.0) {
                fail(world, s, "source revealed without local exposed bed");
                return;
            }
            // Re-stand on the current real bed after excavation, then native placement.
            if !snap(world, site.from, site.heading) {
                fail(world, s, "cannot stand at exposed source");
                return;
            }
            info!(
                "REVIEW E109 local gas field={} revealed, partner direct {:.4}m3; depressed bed={:.4}m",
                site.field.0,
                positive(world, Cause::Player(PlayerId::GUEST)),
                site.low
            );
            place(world, source, site.from, site.heading);
            s.next(2);
        }
        2 => {
            if let Some(source) = locate(world, source) {
                place(
                    world,
                    BuildKind::Pipeline { from: source },
                    site.to,
                    site.heading,
                );
                s.next(3);
            }
        }
        3 => {
            if let Some(source) = locate(world, source) {
                if locate(world, BuildKind::Pipeline { from: source }).is_some() {
                    place(world, BuildKind::Speicher, site.store, site.heading);
                    s.next(4);
                }
            }
        }
        4 => {
            if let Some(store) = locate(world, BuildKind::Speicher) {
                place(
                    world,
                    BuildKind::Solarzelle { speicher: store },
                    site.solar,
                    site.heading,
                );
                s.next(5);
            }
        }
        5 => {
            let building_count = world.resource::<Buildings>().all.len();
            if building_count != 4 || s.age() < 2.5 {
                return;
            }
            let stores = world
                .resource::<PowerNetwork>()
                .stored_kwh
                .values()
                .sum::<f64>();
            if stores <= 0.0
                || !buildings_ready(world)
                || !ground_ready(world, site.from)
                || !ground_ready(world, site.to)
                || !ground_ready(world, site.solar)
            {
                return;
            }
            let proof = {
                let ice = world.resource::<IceWorld>();
                let grid = world.resource::<PlanetGrid>();
                let contact = VolumeContact::new(grid, Some(ice)).unwrap();
                let buildings = world.resource::<Buildings>();
                let tap = buildings.all.values().find(|b| b.kind == source).unwrap();
                let pipe = buildings
                    .all
                    .values()
                    .find(|b| b.kind == BuildKind::Pipeline { from: tap.id })
                    .unwrap();
                connection_ground_path(&contact, tap.pos, pipe.pos, false)
                    .ok()
                    .and_then(|path| {
                        let high = path[0].length().min(path.last()?.length());
                        let low = path
                            .iter()
                            .map(|p| p.length())
                            .fold(f64::INFINITY, f64::min);
                        let mut gap = 0.0f64;
                        for p in &path {
                            let bed = contact.volume.sample(grid, p.normalize()).ok()?;
                            if bed.remaining_m > 0.0 {
                                return None;
                            }
                            gap = gap.max((p.length() - bed.ground_radius_m).abs());
                        }
                        Some((path.len(), high - low, gap))
                    })
            };
            let Some((supports, depression, max_gap)) = proof else {
                fail(
                    world,
                    s,
                    "built pipe no longer has the authoritative exposed support path",
                );
                return;
            };
            if supports < 3 || depression <= 0.025 || max_gap > 0.12 {
                fail(
                    world,
                    s,
                    "actual pipe did not retain the verified depression/support plane",
                );
                return;
            }
            let heights = world
                .resource::<Buildings>()
                .all
                .values()
                .map(|b| (b.kind, b.pos.length()))
                .collect::<Vec<_>>();
            let dep = sample(world, great_circle(site.from, site.to, 0.5))
                .map_or(0., |a| a.ground_radius_m);
            info!(
                "REVIEW E109 UTILITY real buildings={building_count} storage_kWh={stores:.6} supports={supports} depression={depression:.5}m max_bed_gap={max_gap:.5}m heights={heights:?} midpoint={dep:.4}m ledger={:.2}",
                world.resource::<Ledger>().money
            );
            shot(world, s.path.clone());
            s.next(6);
        }
        6 => {
            if s.path.exists() {
                info!("REVIEW E109 UTILITY success, ordinary Place actions and local reveal");
                world.write_message(AppExit::Success);
                s.next(99);
            }
        }
        _ => {}
    }
}
fn machines(world: &mut World, s: &mut Review) {
    let r = world.resource::<PlanetGrid>().radius();
    if s.stage == 0 {
        let home = world.resource::<HomeBase>();
        s.scene_dir = travel(home.anchor, home.right(), 24., r);
        s.heading = home.forward;
        if !snap(world, s.scene_dir, s.heading) {
            fail(world, s, "cannot stand at machine site");
            return;
        }
        buy(world, "unimog", Category::Fahrzeug, s.scene_dir * r);
        s.next(1);
        return;
    }
    match s.stage {
        1 => {
            let first = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| v.kind == VehicleKind::Unimog)
                .cloned();
            if let Some(v) = first {
                s.machine = Some(v.id);
                let up = v.pos.normalize();
                let right = v.forward.cross(up);
                let other = travel(up, -right, 10., r);
                if !snap(world, other, v.forward) {
                    fail(world, s, "cannot stand for helper vehicle");
                    return;
                }
                buy(world, "unimog", Category::Fahrzeug, other * r);
                s.next(2);
            }
        }
        2 => {
            let other = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| Some(v.id) != s.machine && v.kind == VehicleKind::Unimog)
                .cloned();
            if let Some(v) = other {
                s.helper = Some(v.id);
                buy(world, "fahrzeughelfer", Category::Helfer, v.pos);
                s.next(3);
            }
        }
        3 => {
            if world.resource::<Helpers>().owned == 1 {
                let id = s.helper.unwrap();
                let v = world.resource::<Fleet>().all[&id].clone();
                let spot = travel(
                    v.pos.normalize(),
                    v.forward.cross(v.pos.normalize()),
                    3.0,
                    r,
                );
                if !snap(world, spot, v.forward) {
                    fail(world, s, "cannot assign helper from current field");
                    return;
                }
                let hex = world.resource::<PlanetGrid>().hex_at(spot);
                queue(
                    world,
                    ActionKind::AssignDriver {
                        vehicle: id,
                        hex: Some(hex),
                    },
                );
                s.next(4);
            }
        }
        4 => {
            if world
                .resource::<Helpers>()
                .assigned
                .contains_key(&s.helper.unwrap())
            {
                let id = s.machine.unwrap();
                let v = world.resource::<Fleet>().all[&id].clone();
                let up = v.pos.normalize();
                s.trench = travel(up, v.forward, 9., r);
                let Some(sample) = sample(world, s.trench) else {
                    fail(world, s, "cannot sample partner trench");
                    return;
                };
                // Require a genuine shallow starter trench; don't pretend an
                // impassable natural cliff is a successful full-load crossing.
                if sample.remaining_m > 0.3 {
                    fail(
                        world,
                        s,
                        "planned lane leaves starter surface; choose next seed",
                    );
                    return;
                }
                s.hits.push(clear_disc(world, s.trench, 3.2, 1.0));
                info!(
                    "REVIEW E109 helper assigned vehicle={}, host vehicle={}, planned trench {:.4}m",
                    s.helper.unwrap().0,
                    id.0,
                    sample.remaining_m
                );
                s.next(5);
            }
        }
        5 => {
            if sample(world, s.trench).is_none_or(|p| p.remaining_m > 0.0) {
                return;
            }
            let id = s.machine.unwrap();
            let v = world.resource::<Fleet>().all[&id].clone();
            let spot = travel(
                v.pos.normalize(),
                v.forward.cross(v.pos.normalize()),
                2.8,
                r,
            );
            if !snap(world, spot, v.forward) {
                fail(world, s, "host entry pose unavailable");
                return;
            }
            s.machine_start = v.pos;
            s.machine_forward = v.forward;
            s.fuel = v.energy;
            queue(world, ActionKind::EnterVehicle(id));
            s.next(6);
        }
        6 => {
            let id = s.machine.unwrap();
            let v = world.resource::<Fleet>().all[&id].clone();
            machine_camera(world, &v);
            if v.driver == Some(Driver::Player(PlayerId::HOST)) {
                queue(
                    world,
                    ActionKind::Drive(DriveIntent {
                        throttle: 1.,
                        work: true,
                        ..default()
                    }),
                );
                s.next(7);
            }
        }
        7 => {
            let id = s.machine.unwrap();
            let v = world.resource::<Fleet>().all[&id].clone();
            // Native input sends neutral Drive every Update while the review
            // camera is in Fly. Re-send this ordinary confirmed intent in
            // PostUpdate so it is the last action at each authority tick.
            queue(
                world,
                ActionKind::Drive(DriveIntent {
                    throttle: 1.0,
                    work: true,
                    ..default()
                }),
            );
            machine_camera(world, &v);
            let moved = surface_distance(s.machine_start, v.pos, r);
            let signed = v
                .pos
                .normalize()
                .dot(s.machine_forward)
                .atan2(v.pos.normalize().dot(s.machine_start.normalize()))
                * r;
            let (tick, m) = motion(world, id);
            let closest = m.closest_trench_m.unwrap_or(f64::INFINITY);
            let ground = VolumeContact::new(
                world.resource::<PlanetGrid>(),
                Some(world.resource::<IceWorld>()),
            )
            .is_some_and(|t| work_ready(&t, &v));
            if moved > 12.0
                && signed > 12.0
                && closest < 1.0
                && v.speed > 0.3
                && v.intent.throttle > 0.99
                && m.current(tick)
                && ground
                && v.working
                && ready(world, id)
                && ground_ready(world, v.pos)
                && positive(world, Cause::Vehicle(id)) > 0.0
                && s.age() > 1.5
            {
                let e = world.resource::<Observed>();
                info!(
                    "REVIEW E109 HOST full-load speed={:.3}m/s moved={moved:.3}m signed={signed:.3}m closest_trench={closest:.3}m travel={:.3}m work_move_ticks={} paid_age_ticks={} fuel={:.5}L ground={} materials={:?} ticks={} partner_direct={:.4}m3",
                    v.speed,
                    m.travel_m,
                    m.work_move_ticks,
                    m.paid_age(tick),
                    s.fuel - v.energy,
                    ground,
                    e.direct.get(&Cause::Vehicle(id)),
                    e.ticks,
                    positive(world, Cause::Player(PlayerId::GUEST))
                );
                shot(world, s.path.clone());
                s.next(8);
            }
        }
        8 => {
            if s.path.exists() {
                queue(world, ActionKind::Drive(DriveIntent::default()));
                s.next(9);
            }
        }
        9 => {
            let id = s.helper.unwrap();
            let v = world.resource::<Fleet>().all[&id].clone();
            machine_camera(world, &v);
            let ground = VolumeContact::new(
                world.resource::<PlanetGrid>(),
                Some(world.resource::<IceWorld>()),
            )
            .is_some_and(|t| work_ready(&t, &v));
            let (tick, m) = motion(world, id);
            if s.age() > 2.5
                && v.speed.abs() > 0.3
                && m.current(tick)
                && ground
                && v.driver == Some(Driver::Helper)
                && v.working
                && ready(world, id)
                && ground_ready(world, v.pos)
                && positive(world, Cause::Vehicle(id)) > 0.0
            {
                info!(
                    "REVIEW E109 HELPER actual working speed={:.3}m/s travel={:.3}m work_move_ticks={} paid_age_ticks={} paid_direct={:.4}m3 energy={:.4}L grounded={ground}",
                    v.speed,
                    m.travel_m,
                    m.work_move_ticks,
                    m.paid_age(tick),
                    positive(world, Cause::Vehicle(id)),
                    v.energy
                );
                shot(world, s.secondary());
                s.next(10);
            }
        }
        10 => {
            if s.secondary().exists() {
                info!("REVIEW E109 MACHINES success");
                world.write_message(AppExit::Success);
                s.next(99);
            }
        }
        _ => {}
    }
}
fn review_main(world: &mut World) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    if world.resource::<IceWorld>().volume().is_none() {
        return;
    }
    world.resource_scope(|w,mut s:Mut<Review>|{
        // This special machine fixture owns its seed, camera and heat. The
        // generic volume-model review must NOT run for these two cases.
        if !s.seed_ready {
            if w.resource::<RoundInfo>().seed!=s.seed {
                if let Err(e)=crate::session::begin_new_solo(w,s.seed) {
                    fail(w,&s,&format!("fixed-seed isolated start failed: {e}"));return;
                }
            }
            w.insert_resource(Observed::default());
            s.seed_ready=true;s.frame=0;s.from=Instant::now();s.since=s.from;
            info!("REVIEW E109 explicit isolated seed={}",s.seed);
            return;
        }
        s.frame+=1;
        if s.stage==99{return;}
        if s.from.elapsed().as_secs_f64()>95.0 || s.frame>5700 || s.age()>35.0{fail(w,&s,"condition timeout");return;}
        if s.frame<30{return;}
        if s.stage==0 {
            if !w.resource::<Fleet>().all.is_empty() || !w.resource::<Buildings>().all.is_empty() || w.resource::<IceWorld>().volume().unwrap().accounting.last_seq().is_some(){fail(w,&s,"not a fresh volume fixture");return;}
            w.resource_mut::<Ledger>().money=1_000_000_000.;
            info!("REVIEW E109 isolated fresh test wallet; actual authority actions, guest cause is fixture only");
        }
        match s.case{Case::Machines=>machines(w,&mut s),Case::Utility=>utility(w,&mut s)}
    });
}
