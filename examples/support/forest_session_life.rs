//! E330-E339 the one native owner of returning village life and shy wildlife.
//! Presentation only: reads the confirmed frost, story, poses and clock of the
//! running session, never writes any of them and is never saved. Actors carry
//! `SceneContactTag::Ignore`, so tools, heat and movement do not see them.
use super::*;
use bevy::{
    animation::{AnimationPlayer, graph::AnimationNodeIndex},
    camera::visibility::{NoFrustumCulling, RenderLayers, VisibilityRange},
    gltf::{Gltf, GltfAssetLabel},
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
    world_serialization::{WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use global_decor_stream::DecorId;
use global_object_frost::{ObjectFrostSite, ObjectSurface};
use layout::VillageId;
use preview_scene_contact::SceneContactTag;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[path = "../../src/forest_planet/ambient_life/core.rs"]
mod ambient_life;
#[path = "forest_session_life_fx.rs"]
mod fx;
#[path = "forest_session_life_proof.rs"]
mod proof;
use ambient_life::{
    bvh::Bvh,
    cast::{self, Model, Part},
    flight,
    lifecycle::{Leave, LifeId, Lifecycle, Phase, Question, Reading, Step, Timing},
    places::{self, Frame, Place, Plot, Role},
    score::{Blend, Mix, stride},
    settings::LifeSettings,
    sight::{self, Hull, Observers, View},
    wildlife::{Animal, Cover, Ground},
};

#[derive(Component)]
struct LifeOwned;

struct Lod {
    root: Entity,
    gltf: Handle<Gltf>,
    bound: bool,
    players: Vec<Entity>,
    nodes: Vec<AnimationNodeIndex>,
}
struct HeldLive {
    /// One root per LOD of the person.
    roots: Vec<Entity>,
    during: Vec<usize>,
    window: Option<(f32, f32)>,
}
struct Live {
    part: Part,
    lods: Vec<Lod>,
    held: Vec<HeldLive>,
    shown_lod: usize,
}
struct Scene {
    place: Place,
    parts: Vec<Live>,
    shown: bool,
    animal: Option<(Animal, Blend)>,
    /// Up direction under the paws, follows the slope without jerks.
    lean: DVec3,
    fx: fx::SceneFx,
    fx_ready: bool,
    /// Time of the last pose, for authored moments such as an axe blow.
    clock: f64,
}

enum Triangles {
    Building(Task<Bvh>),
    Ready(Arc<Bvh>),
    Unusable,
}
/// Opaque triangles of loaded static meshes, one tree per mesh asset.
#[derive(Default)]
struct SolidBank(HashMap<(AssetId<Mesh>, bool), Triangles>);

struct Solid {
    tree: Arc<Bvh>,
    inverse: Affine3A,
    center: Vec3,
    radius: f32,
}

#[derive(Resource)]
pub(super) struct NativeLife {
    settings: Result<LifeSettings, String>,
    lifetime: Option<(u64, u64)>,
    cycle: Lifecycle,
    villages: BTreeMap<VillageId, CachedVillage>,
    wild: Vec<Place>,
    wild_from: Vec<DVec3>,
    places: BTreeMap<LifeId, Place>,
    thawed: BTreeMap<LifeId, bool>,
    thaw_cursor: usize,
    scenes: BTreeMap<LifeId, Scene>,
    bank: SolidBank,
    clock: f64,
    /// Chart in which the propagated GlobalTransforms of the last frame live.
    drawn_frame: Option<LocalFrame>,
    tick: u64,
    failed: BTreeSet<&'static str>,
}

/// Reused mark: one ordered layout pass replaces one linear layout scan per
/// already resident village. Does not assume IDs are dense or layout order is ID order.
struct CachedVillage {
    places: Vec<Place>,
    keep: bool,
}
impl<'a> IntoIterator for &'a CachedVillage {
    type Item = &'a Place;
    type IntoIter = std::slice::Iter<'a, Place>;
    fn into_iter(self) -> Self::IntoIter { self.places.iter() }
}
fn survey_villages<'a>(
    cached: &mut BTreeMap<VillageId, CachedVillage>,
    anchors: &'a [layout::VillageAnchor],
    unload: f64,
    mut near: impl FnMut(DVec3) -> f64,
    mut supported: impl FnMut(VillageId) -> bool,
) -> Option<&'a layout::VillageAnchor> {
    let mut unmarked = cached.len();
    for row in cached.values_mut() { row.keep = false; }
    let mut next = None;
    for anchor in anchors {
        if let Some(row) = cached.get_mut(&anchor.id) {
            if !row.keep && near(anchor.ground_position) < 2. * unload + anchor.clearing_radius_m {
                row.keep = true;
                unmarked -= 1;
            }
        } else if next.is_none() && near(anchor.ground_position) < unload + anchor.clearing_radius_m
            && supported(anchor.id) {
            next = Some(anchor);
        }
        // Unseen IDs after here can neither retire an existing village nor
        // change the first new village. Keep the common near-home path short.
        if next.is_some() && unmarked == 0 { break; }
    }
    cached.retain(|_, row| row.keep);
    next
}
/// Same sorted ordinal cursor and wrap as the original ID vector, without
/// allocating or looking the six selected entries up in the tree again.
fn visit_next_thaws<K: Ord, V>(
    places: &BTreeMap<K, V>, cursor: &mut usize, mut visit: impl FnMut(&K, &V),
) {
    let n = places.len();
    if n == 0 { return; }
    let first = (*cursor + 1) % n;
    let count = n.min(6);
    for (id, place) in places.iter().skip(first).chain(places.iter()).take(count) {
        visit(id, place);
    }
    *cursor = (first + count - 1) % n;
}

pub(super) fn install(app: &mut App, root: &Path) {
    let settings = LifeSettings::load(root);
    if let Err(e) = &settings {
        error!("E330_LIFE balance unusable, nobody returns: {e}");
    }
    if ambient_life::models::ENTWURF {
        error!("E331_LIFE draft model table: missing residents stay away");
    }
    app.insert_resource(NativeLife {
        settings,
        lifetime: None,
        cycle: Lifecycle::default(),
        villages: default(),
        wild: default(),
        wild_from: default(),
        places: default(),
        thawed: default(),
        thaw_cursor: 0,
        scenes: default(),
        bank: default(),
        clock: 0.,
        drawn_frame: None,
        tick: 0,
        failed: default(),
    });
    fx::install(app, root);
    app.add_systems(PostUpdate, tick.before(bevy::transform::TransformSystems::Propagate));
    proof::install(app);
}

pub(super) fn clear(world: &mut World) {
    let Some(mut life) = world.get_resource_mut::<NativeLife>() else { return };
    let scenes = std::mem::take(&mut life.scenes);
    life.cycle.clear();
    life.villages.clear();
    life.wild.clear();
    life.wild_from.clear();
    life.places.clear();
    life.thawed.clear();
    // BVHs and in-flight CPU tasks belong to the retired world lifetime.
    life.bank = SolidBank::default();
    life.lifetime = None;
    life.drawn_frame = None;
    for (_, scene) in scenes {
        despawn(world, scene);
    }
    fx::silence(world);
}
fn despawn(world: &mut World, scene: Scene) {
    let roots = scene.parts.iter().flat_map(|p| p.lods.iter().map(|l| l.root));
    for e in roots.chain(scene.fx.roots()).collect::<Vec<_>>() {
        if let Ok(e) = world.get_entity_mut(e) {
            e.despawn();
        }
    }
}

// --- who is watching -------------------------------------------------------

struct Watch {
    observers: Observers,
    /// Bodies that matter to shy animals and to streaming, confirmed only.
    bodies: Vec<DVec3>,
    eyes: Vec<DVec3>,
}
fn watch(world: &mut World, frame: LocalFrame, drawn: Option<LocalFrame>, s: &LifeSettings) -> Watch {
    let margin = s.sichtrand_grad.to_radians();
    let mut views = Vec::new();
    let mut known = true;
    let mut bodies = Vec::new();
    let mut split = false;
    {
        let mut cameras = world.query_filtered::<(
            &Camera, &Projection, &Transform, &GlobalTransform, Option<&RenderLayers>,
            Has<GlobalCamera>, Has<native_split_camera::SplitPartnerCamera>, Has<ChildOf>,
        ), With<Camera3d>>();
        for (camera, lens, local, drawn_at, layers, primary, partner, child) in cameras.iter(world) {
            if !camera.is_active || layers.is_some_and(|l| !l.intersects(&RenderLayers::layer(0))) {
                continue;
            }
            split |= partner;
            // Both player root cameras were already moved in Update; any
            // other camera is read as it was last drawn.
            let (pose, chart) = if (primary || partner) && !child {
                (*local, Some(frame))
            } else {
                (drawn_at.compute_transform(), drawn)
            };
            let (Some(chart), Projection::Perspective(lens)) = (chart, lens) else {
                known = false;
                continue;
            };
            let eye = chart.local_to_body(pose.translation.as_dvec3());
            let ahead = chart.local_to_body((pose.translation + *pose.forward()).as_dvec3()) - eye;
            // Split updates the root transform and viewport in this frame.
            // Projection's cached aspect may lag a viewport resize; use the
            // wider cone until Bevy has applied the new projection.
            let aspect = camera.viewport.as_ref().map_or(f64::from(lens.aspect_ratio), |v| {
                f64::from(lens.aspect_ratio).max(f64::from(v.physical_size.x) / f64::from(v.physical_size.y.max(1)))
            });
            match View::picture(eye, ahead, f64::from(lens.fov), aspect, margin) {
                Some(v) => views.push(v),
                None => known = false,
            }
            if primary || partner {
                bodies.push(eye);
            }
        }
    }
    let Some(play) = world.get_resource::<NativeSessionPlay>() else {
        return Watch { observers: Observers::Unknown, bodies, eyes: Vec::new() };
    };
    match play.controls.hud(&play.bridge) {
        Err(_) => known = false,
        Ok(hud) => {
            if let Some(p) = hud.confirmed_local_pose {
                bodies.push(DVec3::from_array(p.foot_body));
            }
            let peer = play.bridge.role() == SessionRole::Guest || hud.guest_session.is_some();
            if peer && !split {
                let wide = s.fremde_sicht_halbwinkel_grad.to_radians();
                if let Some(p) = hud.confirmed_remote_pose {
                    let (eye, forward) = (DVec3::from_array(p.camera_origin), DVec3::from_array(p.camera_forward));
                    bodies.push(DVec3::from_array(p.foot_body));
                    // Their picture format is not on the wire: a very wide
                    // cone, once more from a chase camera behind them.
                    for back in [0., 10.] {
                        match View::new(eye - forward * back, forward, wide) {
                            Some(v) => views.push(v),
                            None => known = false,
                        }
                    }
                } else if let Some(rig) = hud.confirmed_remote_fleet.and_then(|f| f.vehicle) {
                    // In a vehicle only the place is known, not the view.
                    let at = DVec3::from_array(rig.origin_body);
                    let up = at.normalize_or_zero();
                    bodies.push(at);
                    for high in [2., 8.] {
                        match View::new(at + up * high, up, std::f64::consts::PI) {
                            Some(v) => views.push(v),
                            None => known = false,
                        }
                    }
                } else {
                    known = false;
                }
            }
        }
    }
    let eyes = views.iter().map(|v| v.eye).collect();
    Watch { observers: if known { Observers::Known(views) } else { Observers::Unknown }, bodies, eyes }
}

// --- what blocks the view --------------------------------------------------

fn triangles(mesh: &Mesh) -> Option<Vec<[Vec3; 3]>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let VertexAttributeValues::Float32x3(p) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else { return None };
    let at = |i: usize| p.get(i).map(|p| Vec3::from_array(*p));
    let indices: Vec<usize> = match mesh.try_indices_option().ok()? {
        Some(Indices::U16(i)) => i.iter().map(|i| usize::from(*i)).collect(),
        Some(Indices::U32(i)) => i.iter().map(|i| *i as usize).collect(),
        None => (0..p.len()).collect(),
    };
    indices.chunks_exact(3).map(|t| Some([at(t[0])?, at(t[1])?, at(t[2])?])).collect()
}
impl SolidBank {
    /// Everything opaque and solid near the watched ground, in the chart of
    /// the last drawn frame. Whatever is not ready yet simply hides nothing.
    fn collect(&mut self, world: &mut World, near: &[Vec3], reach: f32) -> Vec<Solid> {
        let mut found = Vec::new();
        {
            let mut q = world.query_filtered::<(
                &Mesh3d, &MeshMaterial3d<StandardMaterial>, &GlobalTransform, &InheritedVisibility,
                &SceneContactTag, Option<&bevy::camera::primitives::Aabb>,
            ), Without<VisibilityRange>>();
            let materials = world.resource::<Assets<StandardMaterial>>();
            for (mesh, material, at, seen, tag, bounds) in q.iter(world) {
                if *tag != SceneContactTag::SolidBlocker || !seen.get() {
                    continue;
                }
                let Some(bounds) = bounds else { continue };
                let affine = at.affine();
                let center = affine.transform_point3a(bounds.center);
                let scale = affine.matrix3.x_axis.length().max(affine.matrix3.y_axis.length()).max(affine.matrix3.z_axis.length());
                let radius = bounds.half_extents.length() * scale;
                let center = Vec3::from(center);
                // Too small to hide a whole body, or far from any sight line.
                if radius < 0.25 || !near.iter().any(|n| n.distance(center) < reach + radius) {
                    continue;
                }
                let Some(m) = materials.get(&material.0) else { continue };
                if m.alpha_mode != AlphaMode::Opaque || affine.matrix3.determinant() <= 0. {
                    continue;
                }
                found.push((mesh.0.id(), m.double_sided || m.cull_mode.is_none(), affine, center, radius));
            }
        }
        let meshes = world.resource::<Assets<Mesh>>();
        // Generated approach-step meshes are removed when their residents
        // leave. Never retain their BVHs/tasks for the whole journey.
        self.0.retain(|(id, _), _| meshes.contains(*id));
        let mut started = 0;
        found.into_iter().filter_map(|(id, two_sided, affine, center, radius)| {
            let row = self.0.entry((id, two_sided)).or_insert_with(|| Triangles::Unusable);
            if let Triangles::Building(task) = row {
                if let Some(tree) = block_on(poll_once(task)) {
                    *row = Triangles::Ready(Arc::new(tree));
                }
            } else if matches!(row, Triangles::Unusable) && started < 2 {
                if let Some(list) = meshes.get(id).and_then(triangles) {
                    started += 1;
                    *row = Triangles::Building(AsyncComputeTaskPool::get().spawn(async move { Bvh::new(list, two_sided) }));
                }
            }
            let Triangles::Ready(tree) = row else { return None };
            Some(Solid { tree: Arc::clone(tree), inverse: affine.inverse(), center, radius })
        }).collect()
    }
}
fn terrain_blocks(terrain: &ForestTerrain, eye: DVec3, point: DVec3) -> bool {
    let d = point - eye;
    let length = d.length();
    if length < 6. {
        return false;
    }
    let steps = (length / 2.).ceil().clamp(3., 72.) as usize;
    (1..steps).any(|i| {
        let p = eye + d * (i as f64 / steps as f64);
        // The drawn mesh is coarser than the exact ground: demand real depth.
        terrain.ground_radius_m(p.normalize()).is_some_and(|r| p.length() < r - 0.35)
    })
}

// --- the frame -------------------------------------------------------------

fn frame_of(f: preview_world_support::BuildingFrame) -> Frame {
    Frame { origin: f.origin, right: f.right, up: f.up, back: f.back }
}
fn local(frame: LocalFrame, f: &Frame) -> Transform {
    let v = |d: DVec3| frame.vector_to_local(d).as_vec3();
    Transform {
        translation: frame.body_to_local(f.origin).as_vec3(),
        rotation: Quat::from_mat3(&Mat3::from_cols(v(f.right), v(f.up), v(f.back))).normalize(),
        scale: Vec3::ONE,
    }
}
fn hull_of(f: &Frame, b: [f64; 6]) -> Hull {
    Hull::from_aabb(f.origin, f.right, f.up, f.back, b, 0.06)
}

struct Meadow<'a> {
    terrain: &'a ForestTerrain,
    support: &'a preview_world_support::WorldSupport,
    trunks: &'a [Cover],
    frost: &'a thaw::FrostSurface,
}
impl Ground for Meadow<'_> {
    fn stand(&self, d: DVec3) -> Option<DVec3> {
        self.support.walkable_ground(self.terrain, d)
            .filter(|p| self.frost.frost_at(d).is_some_and(|f| f < 200) && p.is_finite())
    }
    fn free(&self, a: DVec3, b: DVec3, girth: f64) -> bool {
        let d = b - a;
        let l = d.length_squared().max(1e-9);
        !self.support.blocked(b) && self.trunks.iter().all(|t| {
            let k = ((t.at - a).dot(d) / l).clamp(0., 1.);
            let gap = (a + d * k).distance(t.at);
            // Somebody who already stands too close may still walk away.
            gap >= t.radius + girth || t.at.distance(b) > t.at.distance(a)
        })
    }
}

fn tick(world: &mut World) {
    if !world.contains_resource::<NativeSessionPlay>() || !world.contains_resource::<GlobalDecorBridge>()
        || !world.contains_resource::<WorldView>()
    {
        if world.get_resource::<NativeLife>().is_some_and(|l| l.lifetime.is_some()) {
            clear(world);
        }
        return;
    }
    crate::global_session_bridge::start_trace(33,"ambient tick entered with actual session");
    let generation = world.get_resource::<NativeVisualSession>().and_then(|s| s.fleet_visual_generation());
    let seed = world.resource::<NativeSessionPlay>().bridge.profile().identity().seed;
    let Some(lifetime) = generation.map(|g| (seed, g)) else { return clear(world) };
    if world.resource::<NativeLife>().lifetime.is_some_and(|l| l != lifetime) {
        clear(world);
    }
    crate::global_session_bridge::start_trace(34,"ambient before NativeLife scope");
    world.resource_scope(|world, mut life: Mut<NativeLife>| {
        crate::global_session_bridge::start_trace(35,"ambient inside NativeLife scope");
        let Ok(settings) = life.settings.clone() else { return };
        life.lifetime = Some(lifetime);
        life.tick = life.tick.wrapping_add(1);
        let dt = world.resource::<Time>().delta_secs_f64();
        let frame = world.resource::<Pilot>().frame;
        let watch = watch(world, frame, life.drawn_frame, &settings);
        life.advance_clock(world, dt);
        // Gates of the last complete scene. While it is being rebuilt nobody
        // arrives or leaves; whoever is there keeps living.
        let steady = world.get_resource::<NativeSessionPlay>().is_some_and(|p| {
            p.object_scene_frame == Some(frame) && p.object_stamp.is_some() && p.snow_ready && p.history_ready
                && !p.fatal_visual && p.bridge.fault().is_none()
        }) && life.drawn_frame == Some(frame);
        crate::global_session_bridge::start_trace(36,"ambient before play scope");
        world.resource_scope(|world, play: Mut<NativeSessionPlay>| {
            crate::global_session_bridge::start_trace(37,"ambient inside play scope");
            world.resource_scope(|world, view: Mut<WorldView>| {
                crate::global_session_bridge::start_trace(38,"ambient inside WorldView scope");
                world.resource_scope(|world, decor: Mut<GlobalDecorBridge>| {
                    crate::global_session_bridge::start_trace(39,"ambient inside GlobalDecorBridge scope before survey");
                    let life = &mut *life;
                    life.survey(&play, &view, &decor, &watch, &settings);
                    crate::global_session_bridge::start_trace(40,"ambient survey returned");
                    if proof::warm(world) {
                        life.thawed = life.places.keys().map(|id| (*id, true)).collect();
                    }
                    if let Some(frost) = play.bridge.surface() {
                        life.flee(&view, &decor, frost, &watch, &settings, dt);
                    }
                    life.bind(world);
                    let steps = life.decide(world, &play, &view, &decor, &watch, &settings, dt, steady);
                    crate::global_session_bridge::start_trace(41,"ambient decide returned");
                    for (id, step) in steps {
                        life.apply(world, &view, id, step, frame);
                    }
                });
            });
        });
        // Sound rules read the session, so it has to be back in the world.
        crate::global_session_bridge::start_trace(42,"ambient nested scopes returned; before pose");
        life.pose(world, frame, &watch, dt, &settings);
        life.drawn_frame = Some(frame);
        crate::global_session_bridge::start_trace(43,"ambient complete");
    });
}

/// A preload may use the bounded survey cache; a visibility-critical admission
/// rechecks this same authoritative reading in its own frame.
fn place_thawed(play: &NativeSessionPlay, decor: &GlobalDecorBridge, p: &Place) -> bool {
    let (Some(frost), Some(marks)) = (play.bridge.surface(), play.bridge.confirmed_object_read()) else { return false };
    let support = decor.support();
    // Require the heart of the place to be clear; a few crumbs on its rim
    // are not enough to delay the return.
    let ground = places::ground_ready(&p.thaw, |d| frost.frost_at(*d) == Some(0));
    let roof = p.roof.is_none_or(|(id, at)| {
        let Some(b) = p.village.and_then(|v| support.village(v)).and_then(|b| b.iter().find(|b| b.id == id)) else { return false };
        let clear = |model_point: DVec3| marks.coverage_at(&ObjectFrostSite {
            id: DecorId::Building(id), surface: ObjectSurface::BuildingShell, model_point,
            object_point_m: model_point.as_vec3(), body_point: b.frame.to_body(model_point),
        }) == Some(0.);
        // The modeled cat occupies a real area (not just one exact point).
        // Its generated seat frame follows the authored roof slope.
        clear(at) && match p.role {
            Role::RoofCat { .. } => [-0.16, 0.16].into_iter().all(|x|
                [-0.30, 0.30].into_iter().all(|z| clear(b.frame.to_local(p.frame.point(DVec3::new(x, 0., z)))))),
            _ => true,
        }
    });
    let warm = !p.needs_warm_village || p.village.and_then(|v| match play.bridge.role() {
        SessionRole::Guest => play.bridge.guest_story_view().and_then(|s| s.village(v.0)),
        _ => play.bridge.story().and_then(|s| s.village(v.0)),
    }).is_some_and(|v| v.warm_lights);
    ground && roof && warm
}

/// Local presentation dependency of an authored place. The center and every
/// existing thaw footprint sample select their actual stream chunks. A sample
/// close to an edge also needs the adjacent chunk: the renderer's geometric
/// shoulder may cross that edge. This never queries the entire planet.
fn life_snow_chunks(
    grid: crate::streaming::ChunkGrid,
    radius: f64,
    shoulder_margin_m: f64,
    directions: impl IntoIterator<Item = DVec3>,
) -> Option<BTreeSet<crate::streaming::ChunkId>> {
    use crate::streaming::ChunkEdge;
    if !radius.is_finite() || radius <= 0. || !shoulder_margin_m.is_finite() || shoulder_margin_m < 0. {
        return None;
    }
    let mut ids = BTreeSet::new();
    for q in directions {
        let q = q.try_normalize()?;
        let id = grid.cell_for(q)?;
        ids.insert(id);
        let c = grid.bounds(id)?.corners;
        for (edge, a, b) in [
            (ChunkEdge::UMin, 3, 0), (ChunkEdge::UMax, 1, 2),
            (ChunkEdge::VMin, 0, 1), (ChunkEdge::VMax, 2, 3),
        ] {
            // Distance to the edge's great circle (a conservative lower
            // bound on the actual finite edge). Cube seams and corner ties
            // use the stream grid's own reciprocal neighbor mapping.
            let normal = c[a].cross(c[b]).try_normalize()?;
            if q.dot(normal).abs().min(1.).asin() * radius <= shoulder_margin_m {
                ids.insert(grid.neighbor(id, edge)?);
            }
        }
        // At a shared corner the diagonally adjacent chunk may also own the
        // physical shoulder. Find only exact shared corners in the bounded
        // two-hop neighborhood, including corners at a cube-face seam.
        for corner in c {
            if q.angle_between(corner) * radius > shoulder_margin_m {
                continue;
            }
            for neighbor in grid.neighbors(id)? {
                for candidate in grid.neighbors(neighbor)? {
                    if grid.bounds(candidate)?.corners.iter().any(|d| d.distance_squared(corner) <= 1e-18) {
                        ids.insert(candidate);
                    }
                }
            }
        }
    }
    (!ids.is_empty()).then_some(ids)
}

/// This does not decide whether snow is clear. That remains place_thawed,
/// reading the canonical Frost. Only verify the existing resident visual
/// records are current and that the renderer owns their actual visible pair.
fn life_snow_presentation_current(world: &World, play: &NativeSessionPlay, p: &Place) -> bool {
    let (Some(stream), Some(snow), Some(frost), Some(meshes)) = (
        world.get_resource::<GlobalStreamRender>(), world.get_resource::<crate::GlobeSnow>(),
        play.bridge.surface(), world.get_resource::<Assets<Mesh>>(),
    ) else { return false };
    let owner = crate::SnowFrostOwner::Native {
        frontier: crate::SessionWetnessFrontier::from_session(&play.bridge),
        extended: play.bridge.scene_world_identity(),
    };
    if snow.frost_owner.is_none_or(|old| owner.replaces(old) || old.replaces(owner)) {
        return false;
    }
    let grid = stream.state().grid();
    let radius = frost.radius_m();
    // Same physical scale as the renderer's fourfold bevel-search margin,
    // plus two actual canonical cell widths. Conservative only for visual
    // dependency discovery, never changes heat or availability.
    let margin = 4. * play.bridge.profile().identity().nominal_frost_thickness_m
        + 4. * radius / f64::from(frost.face_resolution());
    let directions = std::iter::once(p.frame.origin).chain(p.thaw.iter().copied());
    let Some(required) = life_snow_chunks(grid, radius, margin, directions) else { return false };
    required.into_iter().all(|id| {
        if play.pending.contains(&id) || snow.staged_dirty.contains(&id)
            || snow.active_refinement.contains_key(&id) || snow.staged_refinement.contains_key(&id)
        {
            return false; // includes explicit same-frontier blocked retries
        }
        let (Some(center), Some(request), Some((parent, _)), Some(row)) =
            (grid.center(id), stream.active_request(id), stream.active_entities(id), snow.resident.get(&id))
        else { return false };
        if row.request != request || row.parent != parent || !stream.visible_earth_at(world, center) {
            return false;
        }
        // None is an actual completed empty shell in the existing renderer,
        // not an unstarted or missing job. Otherwise verify its actual asset,
        // parent and visibility instead of trusting a detached row.
        row.part.as_ref().is_none_or(|(e, handle)| {
            world.get::<ChildOf>(*e).is_some_and(|p| p.parent() == parent)
                && world.get::<Mesh3d>(*e).is_some_and(|m| m.0 == *handle)
                && world.get::<Visibility>(*e) == Some(&Visibility::Inherited)
                && meshes.get(handle).is_some()
        })
    })
}

#[cfg(test)]
mod life_snow_dependency_tests {
    use super::*;
    use crate::streaming::{ChunkEdge, ChunkGrid, ChunkId};

    #[test]
    fn interior_footprint_does_not_depend_on_distant_chunks() {
        let grid = ChunkGrid::new(12).unwrap();
        let id = ChunkId(45);
        let other = ChunkId(100);
        let center = grid.center(id).unwrap();
        let required = life_snow_chunks(grid, 2000., 0.8, [center]).unwrap();
        assert_eq!(required, BTreeSet::from([id]));
        assert!(!required.contains(&other));
    }

    #[test]
    fn footprint_samples_and_shared_edge_reserve_real_neighbors() {
        let grid = ChunkGrid::new(12).unwrap();
        let left = ChunkId(45);
        let right = grid.neighbor(left, ChunkEdge::UMax).unwrap();
        let edge = grid.edge_vertex(left, ChunkEdge::UMax, 1, 2).unwrap();
        let required = life_snow_chunks(grid, 2000., 0.8,
            [grid.center(left).unwrap(), edge, grid.center(right).unwrap()]).unwrap();
        assert_eq!(required, BTreeSet::from([left, right]));
        assert!(life_snow_chunks(grid, 2000., 0.8, [DVec3::ZERO]).is_none());
    }

    #[test]
    fn exact_corner_includes_diagonal_without_whole_neighborhood() {
        let grid = ChunkGrid::new(12).unwrap();
        let lower_left = ChunkId(45);
        let right = grid.neighbor(lower_left, ChunkEdge::UMax).unwrap();
        let top = grid.neighbor(lower_left, ChunkEdge::VMax).unwrap();
        let diagonal = grid.neighbor(right, ChunkEdge::VMax).unwrap();
        let corner = grid.vertex_direction(lower_left, 1, 1, 1).unwrap();
        let required = life_snow_chunks(grid, 2000., 0.8, [corner]).unwrap();
        assert_eq!(required, BTreeSet::from([lower_left, right, top, diagonal]));
    }
}

impl NativeLife {
    /// Follow the confirmed world clock softly, so both players see the same
    /// beat, and never jump while somebody is in sight.
    fn advance_clock(&mut self, world: &World, dt: f64) {
        self.clock += dt.clamp(0., 0.25);
        let Some(time) = world.resource::<NativeSessionPlay>().bridge.confirmed_world_time() else { return };
        let target = time.phase_tick as f64 / f64::from(global_world_time::WORLD_TICK_HZ);
        let off = target - self.clock;
        if off.abs() > 2. && !self.scenes.values().any(|s| s.shown) {
            self.clock = target;
        } else {
            self.clock += off.clamp(-0.05, 0.05) * dt.clamp(0., 0.25);
        }
    }

    fn survey(&mut self, play: &NativeSessionPlay, view: &WorldView, decor: &GlobalDecorBridge, watch: &Watch, s: &LifeSettings) {
        let support = decor.support();
        let near = |p: DVec3| watch.bodies.iter().map(|b| b.distance(p)).fold(f64::INFINITY, f64::min);
        // At most one village is laid out per frame (about five milliseconds, once).
        let next = survey_villages(&mut self.villages, view.layout.villages(), s.entladen_m, near,
            |id| support.village(id).is_some_and(|b| !b.is_empty()));
        if let Some(v) = next {
            let plots: Vec<Plot> = support.village(v.id).into_iter().flatten()
                .filter_map(|b| Plot::new(b.id, b.model, frame_of(b.frame), b.route.iter().filter_map(|p| p.try_normalize()).collect()))
                .collect();
            self.villages.insert(v.id, CachedVillage { places: places::village(&view.layout, &view.terrain, v, &plots), keep: true });
        }
        if ambient_life::wildlife::needs_resurvey(&self.wild_from, &watch.bodies, 12.) {
            self.wild_from.clone_from(&watch.bodies);
            self.wild = watch.bodies.iter().flat_map(|b| places::habitats(&view.layout, &view.terrain, *b, s.vorladen_m)).collect();
            self.wild.sort_by_key(|p| p.id);
            self.wild.dedup_by_key(|p| p.id);
        }
        let mut now = BTreeMap::new();
        for p in self.villages.values().flatten().chain(&self.wild) {
            let known = self.scenes.contains_key(&p.id);
            if near(p.frame.origin) < if known { s.entladen_m } else { s.vorladen_m } {
                now.insert(p.id, p.clone());
            }
        }
        self.places = now;
        self.thawed.retain(|id, _| self.places.contains_key(id));
        // A few places per frame; one round takes well below a second.
        if play.bridge.surface().is_none() || play.bridge.confirmed_object_read().is_none() {
            self.thawed.clear();
            return;
        }
        let thawed = &mut self.thawed;
        visit_next_thaws(&self.places, &mut self.thaw_cursor, |id, p| {
            thawed.insert(*id, place_thawed(play, decor, p));
        });
    }

    fn flee(&mut self, view: &WorldView, decor: &GlobalDecorBridge, frost: &thaw::FrostSurface, watch: &Watch, s: &LifeSettings, dt: f64) {
        let mut trunks: Option<Vec<Cover>> = None;
        for scene in self.scenes.values_mut() {
            let Some((animal, _)) = &mut scene.animal else { continue };
            if let Some(to) = Frame::looking(animal.foot, animal.foot, animal.heading)
                .and_then(|f| cast::lean(&f, 0.3, |d| view.terrain.ground_radius_m(d)))
            {
                let k = if scene.shown { 1. - (-8. * dt).exp() } else { 1. };
                scene.lean = scene.lean.lerp(to, k).normalize();
            }
            if !scene.shown {
                continue;
            }
            let shy = match animal.species {
                ambient_life::wildlife::Species::Fox => &s.fuchs,
                ambient_life::wildlife::Species::Hare => &s.hase,
                ambient_life::wildlife::Species::Deer => &s.reh,
            };
            let trunks = trunks.get_or_insert_with(|| {
                decor.decor().woody_directions().filter_map(|d| view.terrain.ground_position(d))
                    .filter(|p| watch.bodies.iter().any(|b| b.distance(*p) < s.entladen_m))
                    .map(|at| Cover { at, radius: 0.55 }).collect()
            });
            let close: Vec<Cover> = trunks.iter().filter(|t| t.at.distance(animal.foot) < 32.).copied().collect();
            let mut covers = close.clone();
            covers.extend(decor.support().buildings().filter(|b| b.frame.origin.distance(animal.foot) < 40.)
                .map(|b| Cover { at: b.frame.origin, radius: 3.2 }));
            let ground = Meadow { terrain: &view.terrain, support: decor.support(), trunks: &close, frost };
            animal.tick(dt.min(0.1), shy, &watch.bodies, &covers, &ground);
        }
    }

    fn decide(&mut self, world: &mut World, play: &NativeSessionPlay, view: &WorldView, decor: &GlobalDecorBridge, watch: &Watch, s: &LifeSettings, dt: f64, steady: bool) -> Vec<(LifeId, Step)> {
        // Nearest first, but nobody who is already there loses the seat.
        let near = |p: DVec3| watch.bodies.iter().map(|b| b.distance(p)).fold(f64::INFINITY, f64::min);
        let mut order: Vec<&Place> = self.places.values().filter(|p| self.thawed.get(&p.id) == Some(&true)).collect();
        order.sort_by(|a, b| {
            let key = |p: &Place| (!self.scenes.contains_key(&p.id), near(p.frame.origin));
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        let mut seats = [s.hoechstens_bewohner, s.hoechstens_wildtiere];
        let mut readings = BTreeMap::new();
        for p in order {
            let seat = &mut seats[usize::from(p.role.is_wild())];
            let resident = *seat > 0;
            *seat = seat.saturating_sub(1);
            let scene = self.scenes.get(&p.id);
            let fled = scene.and_then(|s| s.animal.as_ref()).is_some_and(|(a, _)| a.fled);
            readings.insert(p.id, Reading {
                thawed: true,
                resident,
                loaded: scene.is_some_and(Scene::loaded),
                leave: if fled { Leave::Fled } else { Leave::Stay },
            });
        }
        // Thaw lost or out of reach: goes home as soon as nobody looks.
        for (id, scene) in &self.scenes {
            let leave = if scene.animal.as_ref().is_some_and(|(a, _)| a.fled) { Leave::Fled } else { Leave::Streaming };
            readings.entry(*id).or_insert(Reading { thawed: false, resident: false, loaded: scene.loaded(), leave });
        }
        let timing = Timing {
            arrive_hidden_s: s.rueckkehr_unbeobachtet_s,
            flee_covered_s: s.flucht_verdeckt_s,
            flee_cooldown_s: s.flucht_pause_s,
            longest_frame_s: s.laengstes_bild_s,
        };
        let sun = {
            let mut q = world.query::<(&DirectionalLight, &GlobalTransform)>();
            q.iter(world).filter(|(l, _)| l.shadow_maps_enabled).max_by(|a, b| a.0.illuminance.total_cmp(&b.0.illuminance))
                .map(|(_, t)| t.forward().as_vec3())
        };
        let drawn = self.drawn_frame;
        let (scenes, bank, tick, clock) = (&self.scenes, &mut self.bank, self.tick, self.clock);
        let proof_warm = proof::warm(world);
        let mut solids: Option<Vec<Solid>> = None;
        self.cycle.tick(&readings, dt, timing, s.hoechstens_bewohner + s.hoechstens_wildtiere, s.pruefungen_pro_bild, |id, question| {
            let (true, Some(chart), Some(scene)) = (steady, drawn, scenes.get(&id)) else { return false };
            if !scene.shown {
                if !life_snow_presentation_current(world, play, &scene.place) {
                    return false;
                }
                if !proof_warm && !place_thawed(play, decor, &scene.place) {
                    return false;
                }
            }
            // Test the pose that will actually be drawn, not the last frame's
            // clock (boats, birds and loose wood can move between checks).
            // Include the previously drawn movement envelope as well.
            let mut hulls = scene.hulls(clock);
            if let Some(sun) = sun {
                let travel = chart.local_to_body(sun.as_dvec3()) - chart.origin_body();
                let shadows: Vec<_> = hulls.iter().filter_map(|h| h.shadow(travel, s.schatten_max_m)).collect();
                hulls.extend(shadows);
            }
            scene.effect_hulls(s, &mut hulls);
            let ask = |solids: &mut dyn FnMut(DVec3, DVec3) -> Option<bool>| {
                let mut solids = |a: DVec3, b: DVec3| solids(a, b);
                match question {
                    Question::Unseen => sight::unseen(&watch.observers, &hulls, tick, s.sichtraster, &mut solids),
                    Question::Covered => sight::covered(&watch.observers, &hulls, tick, s.sichtraster, &mut solids),
                }
            };
            ask(&mut |eye, point| {
                let solids = solids.get_or_insert_with(|| {
                    let near: Vec<Vec3> = watch.eyes.iter().copied().chain(hulls.iter().map(|h| h.center))
                        .map(|p| chart.body_to_local(p).as_vec3()).collect();
                    bank.collect(world, &near, 45.)
                });
                let (a, b) = (chart.body_to_local(eye).as_vec3(), chart.body_to_local(point).as_vec3());
                let d = b - a;
                let l = d.length_squared().max(1e-6);
                let hit = solids.iter().any(|x| {
                    let k = ((x.center - a).dot(d) / l).clamp(0., 1.);
                    (a + d * k).distance(x.center) <= x.radius
                        && x.tree.crosses(x.inverse.transform_point3(a), x.inverse.transform_point3(b))
                });
                Some(hit || terrain_blocks(&view.terrain, eye, point))
            })
        })
    }

    fn apply(&mut self, world: &mut World, view: &WorldView, id: LifeId, step: Step, frame: LocalFrame) {
        match step {
            Step::Nothing => {}
            Step::Load => {
                let Some(place) = self.places.get(&id).cloned() else { return };
                let Some(mut parts) = cast::cast(&place) else {
                    if self.failed.insert("cast") {
                        error!("E331_LIFE model table does not fit role {:?}", place.role);
                    }
                    return;
                };
                cast::settle(place.role, &mut parts, |d| view.terrain.ground_radius_m(d));
                let scene = Scene::spawn(world, place, parts, frame, self.clock);
                self.scenes.insert(id, scene);
            }
            Step::Admit => {
                if let Some(scene) = self.scenes.get_mut(&id) {
                    scene.shown = true;
                    if std::env::var_os("FOREST_LIFE_LOG").is_some() {
                        println!("E330_LIFE admit {:?} {id:?}", scene.place.role);
                    }
                }
            }
            Step::Retire | Step::Unload => {
                if let Some(scene) = self.scenes.remove(&id) {
                    if step == Step::Retire && std::env::var_os("FOREST_LIFE_LOG").is_some() {
                        println!("E330_LIFE retire {:?} {id:?}", scene.place.role);
                    }
                    despawn(world, scene);
                }
            }
        }
    }

    fn bind(&mut self, world: &mut World) {
        for scene in self.scenes.values_mut().filter(|s| !s.loaded()) {
            scene.fx_ready = scene.fx_ready || scene.fx.ready(world);
            for live in &mut scene.parts {
                for n in 0..live.lods.len() {
                    if !live.lods[n].bound && let Err(e) = bind(world, live, n)
                        && self.failed.insert(live.part.model.stem)
                    {
                        error!("E331_LIFE {}: {e}", live.part.model.stem);
                    }
                }
            }
        }
    }

    fn pose(&mut self, world: &mut World, frame: LocalFrame, watch: &Watch, dt: f64, s: &LifeSettings) {
        let clock = self.clock;
        let mut sounds = Vec::new();
        for scene in self.scenes.values_mut() {
            scene.pose(world, frame, watch, clock, dt, s, &mut sounds);
        }
        fx::present_sounds(world, frame, &watch.bodies, sounds, dt);
    }
}

fn model_asset(model: &Model, lod: usize) -> String {
    format!("{}_lod{}.glb", model.stem, lod.min(usize::from(model.lods).saturating_sub(1)))
}

/// Attach clips, held props and tags once a scene instance really exists.
fn bind(world: &mut World, live: &mut Live, n: usize) -> Result<(), String> {
    let root = live.lods[n].root;
    let ready = |world: &World, e: Entity| world.get::<WorldInstance>(e)
        .is_some_and(|i| world.resource::<WorldInstanceSpawner>().instance_is_ready(**i));
    let state = world.resource::<AssetServer>().get_load_state(live.lods[n].gltf.id());
    if let Some(bevy::asset::LoadState::Failed(e)) = state {
        return Err(e.to_string());
    }
    if !ready(world, root) {
        return Ok(());
    }
    let family = descendants(world, root);
    let graph = {
        let gltfs = world.resource::<Assets<Gltf>>();
        let Some(gltf) = gltfs.get(&live.lods[n].gltf) else { return Ok(()) };
        live.part.model.clips.iter()
            .map(|c| gltf.named_animations.get(c.name).cloned().ok_or(format!("clip {} missing", c.name)))
            .collect::<Result<Vec<_>, _>>()?
    };
    // Textures and meshes first: an actor is only ready when it can be drawn.
    let mut meshes = 0;
    for e in &family {
        let Some(mesh) = world.get::<Mesh3d>(*e) else { continue };
        meshes += 1;
        if !world.resource::<Assets<Mesh>>().contains(&mesh.0) {
            return Ok(());
        }
        if let Some(m) = world.get::<MeshMaterial3d<StandardMaterial>>(*e)
            && !world.resource::<AssetServer>().is_loaded_with_dependencies(&m.0)
        {
            return Ok(());
        }
    }
    if meshes == 0 {
        return Err("no mesh".into());
    }
    for held in 0..live.part.held.len() {
        let hand = &live.part.held[held];
        if live.held.len() <= held {
            live.held.push(HeldLive { roots: Vec::new(), during: hand.during.clone(), window: hand.window });
        }
        if live.held[held].roots.len() <= n {
            let node = family.iter().copied().find(|e| world.get::<Name>(*e).is_some_and(|x| x.as_str() == hand.node))
                .ok_or(format!("node {} missing", hand.node))?;
            let assets = world.resource::<AssetServer>();
            let scene = WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model_asset(hand.model, n))));
            let e = world.spawn((LifeOwned, scene, Transform::IDENTITY, Visibility::Hidden, ChildOf(node))).id();
            live.held[held].roots.push(e);
            return Ok(());
        }
        if !ready(world, live.held[held].roots[n]) {
            return Ok(());
        }
    }
    let family = descendants(world, root);
    let players: Vec<_> = family.iter().copied().filter(|e| world.get::<AnimationPlayer>(*e).is_some()).collect();
    if players.is_empty() && !graph.is_empty() {
        return Err("no animation player".into());
    }
    let (graph, nodes) = AnimationGraph::from_clips(graph);
    let graph = world.resource_mut::<Assets<AnimationGraph>>().add(graph);
    for e in &players {
        if let Some(mut player) = world.get_mut::<AnimationPlayer>(*e) {
            for node in &nodes {
                player.play(*node).pause().set_weight(0.);
            }
        }
        world.entity_mut(*e).insert(AnimationGraphHandle(graph.clone()));
    }
    for e in family {
        if world.get::<Mesh3d>(e).is_some() {
            // Skinned bodies leave the bounds of their bind pose.
            world.entity_mut(e).insert((SceneContactTag::Ignore, NoFrustumCulling));
        }
    }
    let lod = &mut live.lods[n];
    lod.players = players;
    lod.nodes = nodes;
    lod.bound = true;
    Ok(())
}
fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        if let Some(c) = world.get::<Children>(out[i]) {
            out.extend(c.iter());
        }
        i += 1;
    }
    out
}

impl Scene {
    fn spawn(world: &mut World, place: Place, parts: Vec<Part>, frame: LocalFrame, clock: f64) -> Self {
        let parts: Vec<Live> = parts.into_iter().map(|part| {
            let lods = (0..usize::from(part.model.lods)).map(|n| {
                let assets = world.resource::<AssetServer>();
                let path = model_asset(part.model, n);
                let gltf = assets.load(path.clone());
                let scene = WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)));
                let root = world.spawn((LifeOwned, Name::new(part.model.stem), scene, local(frame, &part.frame), Visibility::Hidden)).id();
                Lod { root, gltf, bound: false, players: Vec::new(), nodes: Vec::new() }
            }).collect();
            Live { part, lods, held: Vec::new(), shown_lod: usize::MAX }
        }).collect();
        let animal = match place.role {
            Role::Wild(species) => Animal::new(place.id, species, place.frame.origin, -place.frame.back)
                .map(|a| (a, Blend::new(cast::animal(species).clips.len() + 1, cast::animal(species).clips.len()))),
            _ => None,
        };
        let fx = fx::SceneFx::spawn(world, &place, frame);
        let lean = place.frame.up;
        Self { place, parts, shown: false, animal, lean, fx, fx_ready: false, clock }
    }
    fn loaded(&self) -> bool {
        self.parts.iter().all(|p| p.lods.iter().all(|l| l.bound)) && self.fx_ready
    }
    /// Envelopes of both the last drawn and upcoming pose in body space.
    /// Light and particles can be visible even when the actor itself isn't.
    fn hulls(&self, clock: f64) -> Vec<Hull> {
        let mut hulls = Vec::new();
        for t in [self.clock, clock] {
            let own = t + self.offset();
            for p in &self.parts {
                let piece = p.part.wood.map(|w| {
                    self.parts.iter().find(|p| p.part.score.is_some()).and_then(|p| cast::loose(&p.part, w, own))
                });
                let stand = piece.flatten().unwrap_or_else(|| self.stand(p, own));
                hulls.push(hull_of(&stand, p.part.hull()));
            }
        }
        hulls
    }
    fn effect_hulls(&self, settings: &LifeSettings, hulls: &mut Vec<Hull>) {
        let f = &self.place.frame;
        match self.place.role {
            Role::Fire => {
                let light = ambient_life::models::ANKER_FLAMME + DVec3::Y * 0.55;
                let r = settings.feuer_reichweite_m;
                // The influence volume of the point light, not only the flame.
                hulls.push(hull_of(f, [light.x-r, light.y-r, light.z-r, light.x+r, light.y+r, light.z+r]));
            }
            Role::Cook => {
                let steam = ambient_life::models::ANKER_TOPF;
                hulls.push(hull_of(f, [steam.x-0.3, steam.y-0.1, steam.z-0.3, steam.x+0.3, steam.y+0.8, steam.z+0.3]));
            }
            Role::BoatAngler | Role::ShoreAngler => {
                // Both the float thrown 3–4 m forward and the held line.
                hulls.push(hull_of(f, [-0.8, -1.5, -4.8, 0.8, 3.2, 0.8]));
            }
            _ => {}
        }
    }
    /// Animals move, boats rock, everybody else stays at the authored spot.
    fn stand(&self, live: &Live, clock: f64) -> Frame {
        if let Some((a, _)) = &self.animal {
            return Frame::looking(a.foot, self.lean, a.heading).unwrap_or(live.part.frame);
        }
        if self.place.role == Role::BoatAngler {
            return fx::rock(&self.place, &live.part.frame, clock);
        }
        if matches!(self.place.role, Role::Bird { .. }) && let Some(f) = flight::flight(&live.part.frame, self.place.id, clock) {
            return f.frame;
        }
        live.part.frame
    }
    /// Nobody in the world moves in step with somebody else.
    fn offset(&self) -> f64 {
        self.place.id.unit(60) * 900.
    }

    #[allow(clippy::too_many_arguments)]
    fn pose(&mut self, world: &mut World, frame: LocalFrame, watch: &Watch, clock: f64, dt: f64, s: &LifeSettings, sounds: &mut Vec<fx::Sound>) {
        let own = clock + self.offset();
        let far = watch.eyes.iter().chain(&watch.bodies).map(|e| {
            let at = self.animal.as_ref().map_or(self.place.frame.origin, |(a, _)| a.foot);
            e.distance(at)
        }).fold(f64::INFINITY, f64::min);
        let mut out = 0.;
        for i in 0..self.parts.len() {
            let piece = self.parts[i].part.wood.map(|w| {
                self.parts.iter().find(|p| p.part.score.is_some()).and_then(|p| cast::loose(&p.part, w, own))
            });
            let here = piece.is_none_or(|p| p.is_some());
            let stand = piece.flatten().unwrap_or_else(|| self.stand(&self.parts[i], own));
            let at = local(frame, &stand);
            let wild = self.animal.as_mut().map(|(a, blend)| (a, blend));
            let live = &mut self.parts[i];
            // A wide dead band: walking to and fro never flips the detail.
            let want = [(9., 0), (26., 1), (f64::INFINITY, 2)].iter().find(|(d, _)| far < *d).unwrap().1;
            let last = live.lods.len() - 1;
            let calm = [(11.5, 0), (31., 1), (f64::INFINITY, 2)].iter().find(|(d, _)| far < *d).unwrap().1;
            if live.shown_lod > last || want < live.shown_lod || calm > live.shown_lod {
                live.shown_lod = want.min(last);
            }
            // The first look must not find a stale pose: hidden, loaded actors
            // are posed as well.
            for (n, lod) in live.lods.iter().enumerate() {
                let seen = if self.shown && here && n == live.shown_lod { Visibility::Inherited } else { Visibility::Hidden };
                if let Some(mut v) = world.get_mut::<Visibility>(lod.root) {
                    v.set_if_neq(seen);
                }
                if let Some(mut t) = world.get_mut::<Transform>(lod.root) {
                    t.set_if_neq(at);
                }
            }
            let Some(score) = &live.part.score else { continue };
            let clips = live.part.model.clips;
            let mix: Mix = score.at(clips, own);
            let mut weights: Vec<(usize, f32, f32)> = mix.to_vec();
            if let Some((animal, blend)) = wild {
                // Last slot of the blend is the calm score itself.
                let reaction = cast::reaction(animal.species, animal.mood, animal.speed);
                blend.toward(reaction.unwrap_or(clips.len()), dt as f32, if animal.speed > 0.1 { 0.16 } else { 0.35 });
                let calm = blend.weights()[clips.len()];
                weights.iter_mut().for_each(|w| w.2 *= calm);
                for (c, w) in blend.weights()[..clips.len()].iter().enumerate().filter(|(_, w)| **w > 0.) {
                    let t = if clips[c].stride_m > 0. { stride(&clips[c], animal.way_m) } else { clips[c].seconds };
                    weights.push((c, t, *w));
                }
            } else if matches!(self.place.role, Role::Bird { .. })
                && let Some(f) = flight::flight(&live.part.frame, self.place.id, own)
            {
                weights = cast::wings(live.part.model, &f, mix);
            } else {
                out = cast::line_out(live.part.model, mix);
                if self.shown && let Some(hit) = score.struck(clips, self.clock + (own - clock), own) {
                    sounds.extend(fx::Sound::struck(clips[hit].name, &self.place, &live.part.frame, own));
                }
            }
            if live.shown_lod <= last {
                let lod = &live.lods[live.shown_lod];
                for e in &lod.players {
                    let Some(mut player) = world.get_mut::<AnimationPlayer>(*e) else { continue };
                    for (c, node) in lod.nodes.iter().enumerate() {
                        let Some(active) = player.animation_mut(*node) else { continue };
                        // The same clip may appear twice while a loop repeats.
                        let best = weights.iter().filter(|w| w.0 == c && w.2 > 0.).max_by(|a, b| a.2.total_cmp(&b.2));
                        active.set_weight(weights.iter().filter(|w| w.0 == c).map(|w| w.2).sum());
                        if let Some(w) = best {
                            active.set_seek_time(w.1);
                        }
                    }
                }
            }
            let lead = mix[usize::from(mix[1].2 > mix[0].2)];
            for held in &live.held {
                let seen = if held.during.is_empty() || held.during.contains(&lead.0) && held.window.is_none_or(|w| (w.0..w.1).contains(&lead.1)) { Visibility::Inherited } else { Visibility::Hidden };
                for e in &held.roots {
                    if let Some(mut v) = world.get_mut::<Visibility>(*e) {
                        v.set_if_neq(seen);
                    }
                }
            }
        }
        let rod = self.parts.last().and_then(|p| Some((p.held.first()?.roots.get(p.shown_lod).copied()?, p.part.frame)));
        self.fx.present(world, &self.place, frame, self.shown, own, out, rod, s);
        if self.shown {
            self.fx.sounds(&self.place, own, sounds);
        }
        self.clock = clock;
    }
}

#[cfg(test)]
mod survey_scan_tests {
    use super::*;
    #[test]
    fn survey_keeps_exact_hysteresis_and_rejects_missing_anchors() {
        let v = |id, x| layout::VillageAnchor {
            id: VillageId(id), node: layout::NodeId(id), direction: DVec3::Y,
            ground_position: DVec3::X * x, access_heading: DVec3::Z, is_homebase: false,
            clearing_radius_m: 1., sampled_max_slope_deg: 0., sampled_relief_m: 0.,
        };
        let anchors = [v(77, 11.), v(90, 2.), v(31, 20.999), v(7, 0.), v(12, 21.), v(1, 0.)];
        let mut cached = [31, 12, 404].into_iter()
            .map(|id| (VillageId(id), CachedVillage { places: vec![], keep: true })).collect();
        let selection = survey_villages(&mut cached, &anchors, 10., |p| p.x, |id| id != VillageId(90));
        assert_eq!(selection.map(|v| v.id), Some(VillageId(7)));
        assert_eq!(cached.keys().copied().collect::<Vec<_>>(), vec![VillageId(31)]);
    }
    #[test]
    fn six_thaw_samples_match_old_ordinals_across_shrinking_and_growing_sets() {
        let (mut expected, mut actual) = (0, 0);
        for n in [0, 1, 6, 7, 19, 19, 2, 0, 3, 10, 4] {
            let places: BTreeMap<_,_> = (0..n).rev().map(|i| (3*i+2, i)).collect();
            let keys: Vec<_> = places.keys().copied().collect();
            let mut reference = vec![];
            for _ in 0..n.min(6) {
                expected = (expected + 1) % n;
                reference.push((keys[expected], places[&keys[expected]]));
            }
            let mut visited = vec![];
            visit_next_thaws(&places, &mut actual, |k,v| visited.push((*k,*v)));
            assert_eq!(actual, expected);
            assert_eq!(visited, reference);
        }
    }
}
