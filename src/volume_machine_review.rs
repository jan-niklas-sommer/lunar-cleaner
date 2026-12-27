//! E109 opt-in native review, isolated fresh volume game only.
//! All excavation enters TickHits; all buys/place/assign/entry/drive enter
//! Outbox. Only test wallet, local viewpoint and the setup's aggregate heat
//! pulse are harness inputs. A solo guest Cause labels the setup trench;
//! it is NOT evidence of a separate connected second client.
use crate::{
    automation::drivers::Helpers,
    balancing::{Balancing, strata::MaterialId},
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    models::{registry::ModelReady, supply::BuildingVisualId, transport::VehicleModel},
    planet::{grid::PlanetGrid, ice::IceWorld, patch::PatchKey, volume_view::{VolumeFieldVisible, VolumeFineVisible}},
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
        drive::{SmoothFleet, VehicleVisual},
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        terrain_contact::{VolumeContact, review_tire_points, vehicle_support_frame, work_ready},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::DVec3,
    mesh::VertexAttributeValues,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    transform::TransformSystems,
};
use std::{collections::{BTreeMap, BTreeSet}, path::PathBuf, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Machines,
    Utility,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site {
    pub(crate) field: GasFieldId,
    pub(crate) from: DVec3,
    pub(crate) to: DVec3,
    pub(crate) store: DVec3,
    pub(crate) solar: DVec3,
    pub(crate) heading: DVec3,
    pub(crate) power_heading: DVec3,
    pub(crate) low: f64,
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
    budget_cuts: u8,
    utility_proof: Option<(usize, f64, f64)>,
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
        let suffix = if self.case == Case::Utility {
            "power"
        } else {
            "helper"
        };
        self.path.with_file_name(format!("{stem}-{suffix}.png"))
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
        budget_cuts: 0,
        utility_proof: None,
    };
    if review.secondary().exists() {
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
pub(crate) fn clear_disc(world: &World, dir: DVec3, r: f64, stress: f64) -> SurfaceHit {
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
// Signed tire-shell clearance at the exact screenshot frame. A negative
// value means the probe lies below the sampled outer surface. The actual
// terrain query and CPU mesh triangle ray are independent: an apparently
// buried tire can be a real wheel/pose issue OR a rendered terrain excess.
const TIRE_PROBE_HEIGHT: f64 = 6.0;
fn front_ray_triangle(eye: DVec3, ray: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let e = b - a;
    let f = c - a;
    let p = ray.cross(f);
    let det = e.dot(p);
    if det <= 1e-12 {
        return None;
    }
    let d = eye - a;
    let u = d.dot(p) / det;
    if !(-1e-8..=1.0 + 1e-8).contains(&u) {
        return None;
    }
    let q = d.cross(e);
    let v = ray.dot(q) / det;
    if v < -1e-8 || u + v > 1.0 + 1e-8 {
        return None;
    }
    let t = f.dot(q) / det;
    (t > 1e-5 && t < 2. * TIRE_PROBE_HEIGHT).then_some(t)
}

#[derive(Clone, Copy, Debug)]
struct RenderedTireHit {
    gap_m: f64,
    entity: Entity,
    field: Option<HexId>,
    patch: Option<PatchKey>,
    // E99 packs hex*16+material and total_mm+wet*.45 per face.
    // Retain original authored vertex values, not invented interpolation.
    uv0: Option<[[f32; 2]; 3]>,
}
/// Only published, visible field/patch meshes; never hidden staging or
/// invented analytical geometry. Sample the front face along each radial
/// ray, preserving misses rather than substituting the authoritative bed.
fn rendered_tire_gaps(
    world: &mut World,
    points: &[(usize, DVec3)],
) -> Vec<Option<RenderedTireHit>> {
    let mut best = vec![None; points.len()];
    let mut hexes = BTreeSet::new();
    let rays: Vec<_> = points
        .iter()
        .map(|(_, point)| {
            let dir = point.normalize();
            (*point + dir * TIRE_PROBE_HEIGHT, -dir)
        })
        .collect();
    let (lo, hi) = rays.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &(eye, ray)| {
            let end = eye + ray * (2. * TIRE_PROBE_HEIGHT);
            (lo.min(eye.min(end)), hi.max(eye.max(end)))
        },
    );
    {
        let grid = world.resource::<PlanetGrid>();
        for (_, point) in points {
            let h = grid.hex_at(point.normalize());
            hexes.insert(h);
            hexes.extend(grid.neighbors(h).iter().copied());
        }
    }
    let mut q = world.query::<(
        Entity,
        &Mesh3d,
        &AbsolutePosition,
        &Visibility,
        Option<&VolumeFieldVisible>,
        Option<&VolumeFineVisible>,
    )>();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut candidates = 0usize;
    let mut tested = 0usize;
    for (entity, handle, anchor, visible, field, patch) in q.iter(world) {
        if *visible == Visibility::Hidden
            || !field
                .map(|x| x.hex)
                .or_else(|| patch.map(|x| x.key.hex))
                .is_some_and(|h| hexes.contains(&h))
        {
            continue;
        }
        let Some(mesh) = meshes.get(&handle.0) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(indices) = mesh.indices() else {
            continue;
        };
        let uv0 = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(uv)) => Some(uv),
            _ => None,
        };
        candidates += 1;
        let ids: Vec<_> = indices.iter().collect();
        for tri in ids.chunks_exact(3) {
            let a = anchor.0 + DVec3::from_array(vertices[tri[0]].map(f64::from));
            let b = anchor.0 + DVec3::from_array(vertices[tri[1]].map(f64::from));
            let c = anchor.0 + DVec3::from_array(vertices[tri[2]].map(f64::from));
            let tri_lo = a.min(b).min(c);
            let tri_hi = a.max(b).max(c);
            if (0..3).any(|axis| tri_hi[axis] < lo[axis] - 1e-4 || tri_lo[axis] > hi[axis] + 1e-4) {
                continue;
            }
            tested += 1;
            for (i, &(eye, ray)) in rays.iter().enumerate() {
                if let Some(t) = front_ray_triangle(eye, ray, a, b, c) {
                    let gap = t - TIRE_PROBE_HEIGHT;
                    if best[i].is_none_or(|old: RenderedTireHit| gap < old.gap_m) {
                        best[i] = Some(RenderedTireHit {
                            gap_m: gap,
                            entity,
                            field: field.map(|x| x.hex),
                            patch: patch.map(|x| x.key),
                            uv0: uv0.map(|uv| [uv[tri[0]], uv[tri[1]], uv[tri[2]]]),
                        });
                    }
                }
            }
        }
    }
    info!(
        "REVIEW E109 TIRE visible_meshes={candidates} nearby_triangles={tested} radii_found={}/{}",
        best.iter().filter(|x| x.is_some()).count(),
        points.len()
    );
    best
}
fn tire_minima(
    points: &[(usize, DVec3)],
    values: &[Option<f64>],
    wheels: usize,
) -> Vec<(Option<f64>, usize)> {
    let mut result: Vec<(Option<f64>, usize)> = vec![(None, 0); wheels];
    for (&(wheel, _), &gap) in points.iter().zip(values) {
        if let Some(gap) = gap {
            let (low, count) = &mut result[wheel];
            *low = Some(low.map_or(gap, |old| old.min(gap)));
            *count += 1;
        }
    }
    result
}
fn tire_diagnostic(world: &mut World, v: &Vehicle, label: &str) {
    let Some(smooth) = world.resource::<SmoothFleet>().0.get(&v.id).copied() else {
        warn!("REVIEW E109 TIRE {label} no SmoothVehicle");
        return;
    };
    let mut q = world.query::<(&VehicleVisual, &AbsolutePosition, &Transform)>();
    let Some((root_pos, root_transform)) = q
        .iter(world)
        .find_map(|(id, pos, t)| (id.0 == v.id).then_some((pos.0, *t)))
    else {
        warn!("REVIEW E109 TIRE {label} no rendered vehicle root");
        return;
    };
    // Compare smooth resource to the actually drawn root; unlike a synthetic
    // collision frame the rendered quaternion/scale is the one used by art.
    let (authoritative, displayed, auth, shown, expected_radius, anchors) = {
        let Some(contact) = VolumeContact::new(
            world.resource::<PlanetGrid>(),
            Some(world.resource::<IceWorld>()),
        ) else {
            return;
        };
        let spec = contact.profile().strata.fahrwerk.vehicle(v.kind);
        let Some(frame) = vehicle_support_frame(
            &contact,
            spec,
            v.kind,
            v.pos,
            v.forward,
            f64::from(v.intent.steer),
        ) else {
            return;
        };
        let normal = frame.normal;
        let f = (v.forward - normal * v.forward.dot(normal)).normalize();
        let authority = review_tire_points(
            spec,
            v.kind,
            v.pos,
            f.cross(normal),
            f,
            normal,
            f64::from(v.intent.steer),
        );
        let rot = root_transform.rotation;
        let displayed = review_tire_points(
            spec,
            v.kind,
            root_pos,
            (rot * Vec3::X * root_transform.scale.x).as_dvec3(),
            (rot * Vec3::NEG_Z * root_transform.scale.z).as_dvec3(),
            (rot * Vec3::Y * root_transform.scale.y).as_dvec3(),
            f64::from(v.intent.steer),
        );
        let gaps = |points: &[(usize, DVec3)]| {
            points
                .iter()
                .map(|(_, p)| {
                    contact
                        .volume
                        .outer_radius(contact.grid, p.normalize())
                        .map(|r| p.length() - r)
                })
                .collect::<Vec<_>>()
        };
        let auth = gaps(&authority);
        let shown = gaps(&displayed);
        (
            authority,
            displayed,
            auth,
            shown,
            frame.radius_m + spec.abstand_m,
            spec.aufstand_m.clone(),
        )
    };
    let wheels = anchors.len();
    let hits = rendered_tire_gaps(world, &displayed);
    let mesh: Vec<_> = hits.iter().map(|h| h.map(|h| h.gap_m)).collect();
    // For each real wheel, record the exact point where the published
    // triangle is most over-high relative to actual terrain, even when the
    // apparent gap is tiny. Identify real owner, face and E99 staging state.
    for wheel in 0..wheels {
        let worst = displayed
            .iter()
            .enumerate()
            .filter(|(_, p)| p.0 == wheel)
            .filter_map(|(i, (_, p))| Some((i, *p, shown[i]?, hits[i]?)))
            .min_by(|a, b| (a.3.gap_m - a.2).total_cmp(&(b.3.gap_m - b.2)));
        if let Some((i, p, real, hit)) = worst {
            let normal = p.normalize();
            let mesh_name = world.get::<Name>(hit.entity).map(|name| name.as_str());
            let decoded = hit.uv0.map(|uv| {
                let a = uv[0];
                let packed = a[0].round() as u32;
                (packed >> 4, packed & 15, a[1].floor() as u32)
            });
            let publish = crate::planet::volume_view::review_patch_publication(world, normal);
            info!(
                "REVIEW E109 TIRE OWNER {label} wheel={wheel} probe={i} actual_gap_m={real:.9} mesh_gap_m={:.9} mesh_minus_actual_m={:.9} entity={:?} name={mesh_name:?} field={:?} patch={:?} uv0={:?} packed_hex_material_depth_mm={decoded:?} dir={normal:?} publication={publish:?}",
                hit.gap_m,
                hit.gap_m - real,
                hit.entity,
                hit.field,
                hit.patch,
                hit.uv0
            );
        }
    }
    let auth_min = tire_minima(&authoritative, &auth, wheels);
    let shown_min = tire_minima(&displayed, &shown, wheels);
    let mesh_min = tire_minima(&displayed, &mesh, wheels);
    let excess: Vec<_> = shown
        .iter()
        .zip(&mesh)
        .map(|(&actual, &rendered)| actual.zip(rendered).map(|(a, b)| b - a))
        .collect();
    let excess_min = tire_minima(&displayed, &excess, wheels);
    info!(
        "REVIEW E109 TIRE {label} id={} auth_radius={:.6} expected_radius={expected_radius:.6} root_radius={:.6} smooth_dist={:.6}m root_smooth={:.6}m root_rot_delta={:.6}rad scale={:?} steer={:.5} anchors_xz={anchors:?} wheels=(min_gap_m,probe_count) auth={auth_min:?} shown={shown_min:?} mesh={mesh_min:?} mesh_minus_actual_gap={excess_min:?}",
        v.id.0,
        v.pos.length(),
        root_pos.length(),
        smooth.pos.distance(v.pos),
        root_pos.distance(smooth.pos),
        root_transform.rotation.angle_between(smooth.rotation()),
        root_transform.scale,
        v.intent.steer
    );
}

#[cfg(test)]
#[test]
fn review_tire_radial_probe_respects_visible_front_and_gap() {
    let a = DVec3::new(-1., -1., 0.);
    let b = DVec3::new(1., -1., 0.);
    let c = DVec3::new(0., 1., 0.);
    let eye = DVec3::Z * TIRE_PROBE_HEIGHT;
    assert_eq!(
        front_ray_triangle(eye, DVec3::NEG_Z, a, b, c),
        Some(TIRE_PROBE_HEIGHT)
    );
    assert_eq!(front_ray_triangle(eye, DVec3::NEG_Z, c, b, a), None);
    let shifted = DVec3::Z * 0.25;
    assert_eq!(
        front_ray_triangle(eye, DVec3::NEG_Z, a + shifted, b + shifted, c + shifted),
        Some(TIRE_PROBE_HEIGHT - 0.25)
    );
    assert_eq!(
        front_ray_triangle(eye + DVec3::X * 3., DVec3::NEG_Z, a, b, c),
        None
    );
}

fn buildings_ready(world: &mut World, count: usize) -> bool {
    let mut q = world.query_filtered::<&BuildingVisualId, With<ModelReady>>();
    q.iter(world).count() >= count
}

/// Independent power site on actual generated dry starter bed. Do not
/// require it to share the same tiny, naturally sloping gas-field square;
/// both sites are bought through the ordinary host placement path.
fn power_site(world: &World, survey: &VolumeContact) -> Option<(DVec3, DVec3, DVec3)> {
    let r = survey.grid.radius();
    let home = world.resource::<HomeBase>();
    let gas = world.resource::<GasNetwork>();
    let values = world.resource::<Balancing>();
    let clearance = values.versorgung.bauabstand_m + 1.0;
    let safe = |d: DVec3| {
        !home.reserves_surface(d * r, clearance)
            && gas
                .fields
                .iter()
                .all(|f| surface_distance(f.pos, d, r) > clearance)
    };
    for distance in [18., 22., 26., 30.] {
        for k in 0..16 {
            let a = k as f64 * std::f64::consts::TAU / 16.;
            let heading = home.forward * a.cos() + home.right() * a.sin();
            let store = travel(home.anchor, heading, distance, r);
            if !safe(store) {
                continue;
            }
            let right = store.any_orthonormal_vector();
            let f = store.cross(right);
            for k in 0..16 {
                let a = k as f64 * std::f64::consts::TAU / 16.;
                let heading = f * a.cos() + right * a.sin();
                let solar = travel(store, heading, 6.0, r);
                if !safe(solar)
                    || (0..=12).any(|i| {
                        home.reserves_surface(great_circle(store, solar, i as f64 / 12.) * r, 0.5)
                    })
                {
                    continue;
                }
                if survey_connection(
                    survey,
                    store,
                    solar,
                    heading,
                    "speicher",
                    "solarzelle",
                    true,
                )
                .is_some()
                {
                    return Some((store, solar, heading));
                }
            }
        }
    }
    None
}

/// Pick a genuine hidden gas field and genuine generated depression. Search
/// a bounded range of headings and lengths, using the authoritative support
/// model for every candidate instead of imposing one arbitrary 12m layout.
/// Longitudinal prefilter is only to avoid expensive surveys where there is
/// no basin; no slope/roughness/water/placement production rule is relaxed.
pub(crate) fn utility_site(world: &World) -> Option<Site> {
    let grid = world.resource::<PlanetGrid>();
    let r = grid.radius();
    let ice = world.resource::<IceWorld>();
    let v = ice.volume()?;
    let survey = VolumeContact::new(grid, Some(ice))?;
    let (store, solar, power_heading) = power_site(world, &survey)?;
    let sea = r + v.profile.strata.relief.kueste_hoehe_m;
    let bed = |d: DVec3| v.relief.ground_radius(d);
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
    let mut surveyed = 0u32;
    for f in fields {
        let from = f.pos.normalize();
        let Some(first) = bed(from) else {
            continue;
        };
        if first <= sea + 0.4 || v.relief.start_weight(from).unwrap_or(1.) > 0.0 {
            continue;
        }
        let east = from.any_orthonormal_vector();
        let north = from.cross(east);
        for k in 0..32 {
            let a = k as f64 * std::f64::consts::TAU / 32.;
            let heading = east * a.cos() + north * a.sin();
            for length in [9., 12., 15., 18., 24., 30., 36.] {
                let to = travel(from, heading, length, r);
                let Some(last) = bed(to) else {
                    continue;
                };
                if last <= sea + 0.4 {
                    continue;
                }
                let heights = (1..8)
                    .filter_map(|i| bed(travel(from, heading, length * (i as f64 / 8.), r)))
                    .collect::<Vec<_>>();
                if heights.len() != 7
                    || heights.iter().any(|h| *h <= sea + 0.4)
                    || heights.iter().copied().fold(f64::INFINITY, f64::min) + 0.035
                        >= first.min(last)
                {
                    continue;
                }
                surveyed += 1;
                let Some(path) = survey_connection(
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
                let high = path[0].length().min(path.last()?.length());
                let low = path
                    .iter()
                    .map(|p| p.length())
                    .fold(f64::INFINITY, f64::min);
                if high - low <= 0.035 {
                    continue;
                }
                info!(
                    "REVIEW E109 surveyed genuine field={} pipe_length={length:.1}m predicted_supports={} natural_depression={:.5}m candidates={surveyed}",
                    f.id.0,
                    path.len(),
                    high - low
                );
                return Some(Site {
                    field: f.id,
                    from,
                    to,
                    store,
                    solar,
                    heading,
                    power_heading,
                    low,
                });
            }
        }
    }
    warn!(
        "REVIEW E109 no viable generated natural gas/depression after {surveyed} full support surveys"
    );
    None
}

fn utility_pipe_proof(world: &World, site: Site) -> Option<(usize, f64, f64)> {
    let ice = world.resource::<IceWorld>();
    let grid = world.resource::<PlanetGrid>();
    let contact = VolumeContact::new(grid, Some(ice))?;
    let buildings = world.resource::<Buildings>();
    let tap = buildings
        .all
        .values()
        .find(|b| b.kind == BuildKind::Gasanschluss { field: site.field })?;
    let pipe = buildings
        .all
        .values()
        .find(|b| b.kind == BuildKind::Pipeline { from: tap.id })?;
    let path = connection_ground_path(&contact, tap.pos, pipe.pos, false).ok()?;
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
}

pub(crate) fn utility_setup_hits(world: &World, site: Site) -> Vec<SurfaceHit> {
    vec![
        clear_disc(world, site.from, 2.1, 4096.),
        clear_lane(world, site.from, site.to, 3., 4096.),
        clear_disc(world, site.to, 2.1, 4096.),
        clear_disc(world, site.store, 2.5, 4096.),
        clear_lane(world, site.store, site.solar, 3., 4096.),
        clear_disc(world, site.solar, 2.5, 4096.),
    ]
}
fn utility_budget_needed(world: &World, site: Site) -> f64 {
    let v = &world.resource::<Balancing>().versorgung;
    v.gasanschluss_preis
        + v.pipeline_preis_pro_m
            * surface_distance(site.from, site.to, world.resource::<PlanetGrid>().radius())
        + v.speicher_preis
        + v.solarzelle_preis
}
fn utility_budget_hit(world: &World, site: Site, attempt: u8) -> SurfaceHit {
    let offset = 15. + 15. * f64::from(attempt);
    let cut = travel(
        site.from,
        site.heading.cross(site.from),
        offset,
        world.resource::<PlanetGrid>().radius(),
    );
    clear_disc(world, cut, 8., 4096.)
}

fn utility(world: &mut World, s: &mut Review) {
    if s.stage == 0 {
        let Some(site) = utility_site(world) else {
            fail(
                world,
                s,
                "no real dry gas/depression or independent power layout",
            );
            return;
        };
        s.site = Some(site);
        if !snap(world, site.from, site.heading) {
            fail(world, s, "cannot stand at selected surface");
            return;
        }
        // Bounded setup pulse aggregation, real generated material rules and
        // column store. Utility starts with ordinary team money; if the
        // cleared site does not earn enough, buy nothing until real extra
        // setup excavation earns the required budget.
        s.hits = utility_setup_hits(world, site);
        s.next(1);
        return;
    }
    let site = s.site.unwrap();
    let r = world.resource::<PlanetGrid>().radius();
    let locate = |w: &World, kind: BuildKind| {
        w.resource::<Buildings>()
            .all
            .values()
            .find(|b| b.kind == kind)
            .map(|b| b.id)
    };
    let source = BuildKind::Gasanschluss { field: site.field };
    let (a, b, heading) = if s.stage <= 4 {
        (site.from, site.to, site.heading)
    } else {
        (site.store, site.solar, site.power_heading)
    };
    let dir = great_circle(a, b, 0.5);
    if let Some(at) = sample(world, dir) {
        let center = dir * at.outer_radius_m;
        let extent = surface_distance(a, b, r) * 0.5;
        let up = center.normalize();
        camera(
            world,
            center + up * (extent * 0.75 + 5.) - heading * (extent * 0.8 + 3.)
                + heading.cross(up) * (extent * 1.35 + 5.),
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
            let price = utility_budget_needed(world, site);
            if world.resource::<Ledger>().money < price {
                if !s.hits.is_empty() {
                    return;
                }
                if s.budget_cuts >= 4 {
                    fail(
                        world,
                        s,
                        "real setup excavation did not earn full required utility budget",
                    );
                    return;
                }
                s.hits.push(utility_budget_hit(world, site, s.budget_cuts));
                s.budget_cuts += 1;
                info!(
                    "REVIEW E109 ordinary budget excavation #{}, actual funds {:.4} vs required {:.4}",
                    s.budget_cuts,
                    world.resource::<Ledger>().money,
                    price
                );
                return;
            }
            if !snap(world, site.from, site.heading) {
                fail(world, s, "cannot stand at exposed source");
                return;
            }
            info!(
                "REVIEW E109 local gas field={} revealed, partner direct {:.4}m3; depressed bed={:.4}m funds_earned={:.4} required={price:.4}",
                site.field.0,
                positive(world, Cause::Player(PlayerId::GUEST)),
                site.low,
                world.resource::<Ledger>().money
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
                if locate(world, BuildKind::Pipeline { from: source }).is_none()
                    || s.age() < 2.5
                    || !buildings_ready(world, 2)
                    || !ground_ready(world, site.from)
                    || !ground_ready(world, site.to)
                {
                    return;
                }
                let Some((supports, depression, max_gap)) = utility_pipe_proof(world, site) else {
                    fail(
                        world,
                        s,
                        "built pipe no longer has authoritative exposed support path",
                    );
                    return;
                };
                if supports < 3 || depression <= 0.025 || max_gap > 0.12 {
                    fail(
                        world,
                        s,
                        "actual pipe did not retain verified depression/support plane",
                    );
                    return;
                }
                s.utility_proof = Some((supports, depression, max_gap));
                info!(
                    "REVIEW E109 UTILITY pipe measured supports={supports} depression={depression:.5}m max_bed_gap={max_gap:.5}m"
                );
                shot(world, s.path.clone());
                s.next(4);
            }
        }
        4 => {
            if s.path.exists() {
                // Different legitimate site. Standing on the current actual
                // exposed bed preserves the ordinary 200m placement reach rule.
                if !snap(world, site.store, site.power_heading) {
                    fail(world, s, "cannot stand at exposed power site");
                    return;
                }
                place(world, BuildKind::Speicher, site.store, site.power_heading);
                s.next(5);
            }
        }
        5 => {
            if let Some(store) = locate(world, BuildKind::Speicher) {
                place(
                    world,
                    BuildKind::Solarzelle { speicher: store },
                    site.solar,
                    site.power_heading,
                );
                s.next(6);
            }
        }
        6 => {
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
                || !buildings_ready(world, 4)
                || !ground_ready(world, site.store)
                || !ground_ready(world, site.solar)
            {
                return;
            }
            let Some((supports, depression, max_gap)) = s.utility_proof else {
                fail(world, s, "pipe proof missing");
                return;
            };
            let heights = world
                .resource::<Buildings>()
                .all
                .values()
                .map(|b| (b.kind, b.pos.length()))
                .collect::<Vec<_>>();
            let dep = sample(world, great_circle(site.from, site.to, 0.5))
                .map_or(0., |p| p.ground_radius_m);
            info!(
                "REVIEW E109 UTILITY real buildings={building_count} storage_kWh={stores:.6} supports={supports} depression={depression:.5}m max_bed_gap={max_gap:.5}m heights={heights:?} midpoint={dep:.4}m ledger={:.2}",
                world.resource::<Ledger>().money
            );
            shot(world, s.secondary());
            s.next(7);
        }
        7 => {
            if s.secondary().exists() {
                info!(
                    "REVIEW E109 UTILITY success, ordinary Place actions and local reveal; utility funds earned by actual setup excavation"
                );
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
                tire_diagnostic(world, &v, "HOST");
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
                tire_diagnostic(world, &v, "HELPER");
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
            if s.case==Case::Machines {
                w.resource_mut::<Ledger>().money=1_000_000_000.;
                info!("REVIEW E109 isolated fresh machine test wallet; actual authority actions, guest cause is fixture only");
            } else {
                info!("REVIEW E109 ordinary utility start wallet={:.4}; all later funds actually earned",w.resource::<Ledger>().money);
            }
        }
        match s.case{Case::Machines=>machines(w,&mut s),Case::Utility=>utility(w,&mut s)}
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{planet::excavation::VolumeHit, vehicles::terrain_contact::support_frame};
    use bevy::ecs::system::RunSystemOnce;

    fn actually_heat_setup(w: &mut World, hits: Vec<SurfaceHit>) {
        let hits = hits
            .into_iter()
            .map(|surface| {
                let thermal = surface.thermal.unwrap();
                VolumeHit { surface, thermal }
            })
            .collect::<Vec<_>>();
        w.resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                ice.volume_mut()
                    .unwrap()
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &hits,
                    )
                    .unwrap();
            })
        });
    }
    #[test]
    fn utility_seed42_calibration_uses_real_deposits_dry_route_and_earned_funds() {
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ledger = Ledger::default();
        ledger.money = values.wirtschaft.startgeld;
        let mut w = World::new();
        w.insert_resource(values);
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(home);
        w.insert_resource(ledger);
        w.insert_resource(RoundInfo { seed: 42 });
        w.init_resource::<GasNetwork>();
        w.run_system_once(crate::supply::gas::place_fields).unwrap();
        crate::supply::gas::prepare_new_volume_fields(&mut w);
        let site = utility_site(&w).expect(
            "deterministic seed42 must choose actual viable source and independent dry power site",
        );
        let field = &w.resource::<GasNetwork>().fields[site.field.0 as usize];
        assert_eq!(field.id, site.field);
        assert!(!field.revealed);
        let hits = utility_setup_hits(&w, site);
        actually_heat_setup(&mut w, hits);
        let required = utility_budget_needed(&w, site);
        for attempt in 0..4 {
            if w.resource::<Ledger>().money >= required {
                break;
            }
            let hit = utility_budget_hit(&w, site, attempt);
            actually_heat_setup(&mut w, vec![hit]);
        }
        assert!(
            w.resource::<Ledger>().money >= required,
            "only real earned volume money may fund utility actions"
        );
        let ice = w.resource::<IceWorld>();
        let grid = w.resource::<PlanetGrid>();
        let c = VolumeContact::new(grid, Some(ice)).unwrap();
        let config = &c.profile().strata.fahrwerk;
        let pose = |key: &str, at: DVec3, heading: DVec3| {
            let spec = &config.fundamente[key];
            let f = support_frame(&c, spec, at, heading).unwrap();
            assert!(
                f.all_cleared && f.obstruction(spec).is_none(),
                "actual excavated {key} foundation must pass"
            );
            at.normalize() * f.radius_m
        };
        let a = pose("gasanschluss", site.from, site.heading);
        let b = pose("pipeline", site.to, site.heading);
        let path = connection_ground_path(&c, a, b, false).unwrap();
        let low = path
            .iter()
            .map(|p| p.length())
            .fold(f64::INFINITY, f64::min);
        assert!(a.length().min(b.length()) - low > 0.025);
        let store = pose("speicher", site.store, site.power_heading);
        let solar = pose("solarzelle", site.solar, site.power_heading);
        assert!(connection_ground_path(&c, store, solar, true).is_ok());
        println!(
            "E109 actual utility seed42 field={} supports={} depression={:.5}m earned={:.4} required={required:.4}",
            site.field.0,
            path.len(),
            a.length().min(b.length()) - low,
            w.resource::<Ledger>().money
        );
    }
}
