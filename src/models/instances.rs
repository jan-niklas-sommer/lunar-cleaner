//! E117: use the native Bevy 0.20 batching path, not a second renderer.
//!
//! The production cache supplies one mesh/material handle pair per imported
//! primitive and one root per stable nature ID. This review adapter observes
//! those exact existing ECS entities and renderer bins. It never spawns,
//! merges, re-materialises, recolours or hides instances. The optional
//! unbatched control only sets Bevy's own NoAutomaticBatching marker on the
//! observed loaded opaque/masked primitives; all visual/visibility state is
//! preserved. Without EISPLANET_E117_REVIEW the plugin schedules no work.
use super::{registry::ModelSlot, wear::WearMaterial};
use crate::{
    planet::{grid::PlanetGrid, regrowth::CandidateId},
    session::types::HexId,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    asset::{AssetId, RenderAssetUsages, UntypedAssetId},
    camera::visibility::{VisibilitySystems, VisibleEntities},
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d},
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshTag,
    pbr::Shadow,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        batching::NoAutomaticBatching,
        render_phase::{BinnedPhaseItem, ViewBinnedRenderPhases},
    },
    world_serialization::{WorldAsset, WorldAssetRoot},
};
use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
};

/// The exact E104 root ID and owner field; stable across loading, rebuilding,
/// view distance and floating-origin changes. No second placement cache.
/// Add this marker to the already-existing NatureVisual root, never its
/// primitive children. Machine slots are recognised via ModelSlot instead.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstanceSite {
    pub id: CandidateId,
    pub tile: HexId,
}
impl InstanceSite {
    pub const fn nature(id: CandidateId, tile: HexId) -> Self {
        Self { id, tile }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SurfaceClass {
    Opaque,
    Cutout,
    Sorted,
}
impl SurfaceClass {
    fn from_alpha(a: AlphaMode) -> Self {
        match a {
            AlphaMode::Opaque => Self::Opaque,
            AlphaMode::Mask(_) | AlphaMode::AlphaToCoverage => Self::Cutout,
            _ => Self::Sorted,
        }
    }
}
/// A conservative asset-handle equivalence class, NOT an assertion that
/// Bevy issues one draw call per key. Bevy may multi-draw different material
/// slots in a single bindless group, or split this group by pipeline/slab,
/// lightmap, visibility, skin, indirect count or backend constraints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BatchKey {
    pub mesh: AssetId<Mesh>,
    pub material: UntypedAssetId,
    pub lod_scene: Option<AssetId<WorldAsset>>,
    pub surface: SurfaceClass,
    pub casts_shadow: bool,
    pub receives_shadow: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileBatchKey {
    /// A plant uses the authoritative candidate hex, a moving machine the
    /// current body-space root hex (or None if not in a round).
    pub tile: Option<HexId>,
    pub batch: BatchKey,
}
#[derive(Clone, Debug, Default)]
pub struct BinCount {
    pub inherited_primitives: usize,
    pub any_view_candidates: usize,
    pub main_view_candidates: usize,
    pub auto_batch_candidates: usize,
    pub excluded_by_existing_marker: usize,
}
#[derive(Clone, Debug, Default)]
pub struct InstanceSnapshot {
    pub nature_roots: usize,
    pub model_slots: usize,
    pub hidden_primitives: usize,
    pub unknown_or_unloaded_primitives: usize,
    pub main_camera_lists: usize,
    pub inherited_primitives: usize,
    pub any_view_candidates: usize,
    pub main_view_candidates: usize,
    /// Reused actual asset IDs, not copied geometry byte buffers.
    pub unique_mesh_handles: usize,
    pub unique_material_handles: usize,
    /// Sum of retained main-world mesh vertex/index bytes once by handle.
    /// Missing CPU copies are counted separately; not allocated GPU memory.
    pub known_unique_geometry_bytes: u64,
    pub meshes_without_cpu_payload: usize,
    pub tagged_primitives: usize,
    pub preexisting_unbatchable: usize,
    pub comparison_unbatchable: usize,
    /// Multiple hierarchy-visible roots for the same stable released ID.
    /// Never hide the duplicate to manufacture a passing review.
    pub duplicate_nature_ids: Vec<CandidateId>,
    /// Group in two ways: by actual tile and across tiles. Bevy is allowed to
    /// batch across visible tiles; the tile report must not artificially split it.
    pub tile_bins: BTreeMap<TileBatchKey, BinCount>,
    pub global_bins: BTreeMap<BatchKey, BinCount>,
}
#[derive(Clone, Copy, Debug)]
struct Owner {
    root: Entity,
    candidate: Option<CandidateId>,
    tile: Option<HexId>,
    lod_scene: Option<AssetId<WorldAsset>>,
}
fn machine_tile(world: &World, root: Entity) -> Option<HexId> {
    let grid = world.get_resource::<PlanetGrid>()?;
    let pos = if let Some(pos) = world.get::<AbsolutePosition>(root) {
        pos.0
    } else {
        world
            .get_resource::<WorldOrigin>()?
            .absolute(world.get::<GlobalTransform>(root)?.translation())
    };
    if !pos.is_finite() || pos.length_squared() <= 0. {
        return None;
    }
    Some(grid.hex_at(pos.normalize()))
}
fn owner(world: &World, mut entity: Entity) -> Option<Owner> {
    let mut scene = None;
    // Registry scene roots are nested under ModelSlot, while NatureVisual
    // uses direct cached GLB primitives. Never depend on mutable labels.
    for _ in 0..64 {
        if scene.is_none() {
            scene = world.get::<WorldAssetRoot>(entity).map(|p| p.0.id());
        }
        if let Some(site) = world.get::<InstanceSite>(entity) {
            return Some(Owner {
                root: entity,
                candidate: Some(site.id),
                tile: Some(site.tile),
                lod_scene: None,
            });
        }
        if world.get::<ModelSlot>(entity).is_some() {
            return Some(Owner {
                root: entity,
                candidate: None,
                tile: machine_tile(world, entity),
                lod_scene: scene,
            });
        }
        entity = world.get::<ChildOf>(entity)?.parent();
    }
    None
}
fn material(world: &World, e: Entity) -> Option<(UntypedAssetId, SurfaceClass)> {
    let standard = world.get::<MeshMaterial3d<StandardMaterial>>(e);
    let wear = world.get::<MeshMaterial3d<WearMaterial>>(e);
    // E154 changes the entire effective material type. Never group a wear
    // variant with its source StandardMaterial or mutate its MeshTag.
    match (standard, wear) {
        (Some(m), None) => Some((
            m.0.id().untyped(),
            SurfaceClass::from_alpha(
                world
                    .get_resource::<Assets<StandardMaterial>>()?
                    .get(m.0.id())?
                    .alpha_mode,
            ),
        )),
        (None, Some(m)) => Some((
            m.0.id().untyped(),
            SurfaceClass::from_alpha(
                world
                    .get_resource::<Assets<WearMaterial>>()?
                    .get(m.0.id())?
                    .base
                    .alpha_mode,
            ),
        )),
        _ => None,
    }
}
#[derive(Component)]
struct ComparisonOwned;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Resource)]
pub enum ComparisonMode {
    Stock,
    Unbatched,
}
impl ComparisonMode {
    fn from_env() -> Option<Self> {
        match std::env::var("EISPLANET_E117_REVIEW").ok().as_deref() {
            Some("stock") => Some(Self::Stock),
            Some("unbatched") => Some(Self::Unbatched),
            _ => None,
        }
    }
}
#[derive(Clone, Copy)]
struct Part {
    entity: Entity,
    owner: Owner,
    batch: Option<BatchKey>,
    inherited: bool,
    any_view: bool,
    main_view: bool,
    preexisting: bool,
    comparison: bool,
    tagged: bool,
}
fn parts(world: &mut World) -> (Vec<Part>, usize) {
    let cameras = world
        .query_filtered::<&VisibleEntities, With<MainCamera>>()
        .iter(world)
        .collect::<Vec<_>>();
    let camera_lists = cameras.len();
    // This is the engine's CPU visibility list; GPU culling can reject more.
    let camera_entities = cameras
        .into_iter()
        .flat_map(|v| v.get(TypeId::of::<Mesh3d>()).iter().copied())
        .collect::<BTreeSet<_>>();
    let entities: Vec<_> = world
        .query::<(Entity, &Mesh3d)>()
        .iter(world)
        .map(|(e, m)| (e, m.0.id()))
        .collect();
    let mut result = Vec::new();
    for (entity, mesh) in entities {
        let Some(owner) = owner(world, entity) else {
            continue;
        };
        let ready = world
            .get_resource::<Assets<Mesh>>()
            .is_some_and(|a| a.get(mesh).is_some());
        let batch = ready
            .then(|| material(world, entity))
            .flatten()
            .map(|(material, surface)| BatchKey {
                mesh,
                material,
                lod_scene: owner.lod_scene,
                surface,
                casts_shadow: world.get::<NotShadowCaster>(entity).is_none(),
                receives_shadow: world.get::<NotShadowReceiver>(entity).is_none(),
            });
        let comparison = world.get::<ComparisonOwned>(entity).is_some();
        let inherited = world
            .get::<InheritedVisibility>(entity)
            .is_some_and(|v| v.get());
        result.push(Part {
            entity,
            owner,
            batch,
            inherited,
            any_view: inherited && world.get::<ViewVisibility>(entity).is_some_and(|v| v.get()),
            main_view: inherited && camera_entities.contains(&entity),
            preexisting: !comparison && world.get::<NoAutomaticBatching>(entity).is_some(),
            comparison,
            tagged: world.get::<MeshTag>(entity).is_some(),
        });
    }
    (result, camera_lists)
}
fn add_count(count: &mut BinCount, part: &Part, key: BatchKey) {
    count.inherited_primitives += 1;
    count.any_view_candidates += usize::from(part.any_view);
    count.main_view_candidates += usize::from(part.main_view);
    count.excluded_by_existing_marker += usize::from(part.preexisting && part.any_view);
    if part.any_view && !part.preexisting && !part.comparison && key.surface != SurfaceClass::Sorted
    {
        count.auto_batch_candidates += 1;
    }
}
fn summarize(world: &World, parts: &[Part], cameras: usize) -> InstanceSnapshot {
    let mut snapshot = InstanceSnapshot {
        main_camera_lists: cameras,
        ..default()
    };
    let mut roots = BTreeMap::<CandidateId, BTreeSet<Entity>>::new();
    let mut models = BTreeSet::new();
    let mut meshes = BTreeSet::new();
    let mut materials = BTreeSet::new();
    for part in parts {
        if !part.inherited {
            snapshot.hidden_primitives += 1;
            continue;
        }
        snapshot.inherited_primitives += 1;
        snapshot.any_view_candidates += usize::from(part.any_view);
        snapshot.main_view_candidates += usize::from(part.main_view);
        snapshot.tagged_primitives += usize::from(part.tagged);
        snapshot.preexisting_unbatchable += usize::from(part.preexisting);
        snapshot.comparison_unbatchable += usize::from(part.comparison);
        if let Some(id) = part.owner.candidate {
            roots.entry(id).or_default().insert(part.owner.root);
        } else {
            models.insert(part.owner.root);
        }
        let Some(batch) = part.batch else {
            snapshot.unknown_or_unloaded_primitives += 1;
            continue;
        };
        meshes.insert(batch.mesh);
        materials.insert(batch.material);
        add_count(snapshot.global_bins.entry(batch).or_default(), part, batch);
        add_count(
            snapshot
                .tile_bins
                .entry(TileBatchKey {
                    tile: part.owner.tile,
                    batch,
                })
                .or_default(),
            part,
            batch,
        );
    }
    snapshot.nature_roots = roots.values().map(BTreeSet::len).sum();
    snapshot.duplicate_nature_ids = roots
        .into_iter()
        .filter_map(|(id, r)| (r.len() > 1).then_some(id))
        .collect();
    snapshot.model_slots = models.len();
    snapshot.unique_mesh_handles = meshes.len();
    snapshot.unique_material_handles = materials.len();
    let assets = world.get_resource::<Assets<Mesh>>();
    for id in meshes {
        let Some(m) = assets.and_then(|a| a.get(id)) else {
            continue;
        };
        if m.asset_usage.contains(RenderAssetUsages::MAIN_WORLD) {
            snapshot.known_unique_geometry_bytes += m.get_vertex_buffer_size() as u64
                + m.get_index_buffer_bytes().map_or(0, |v| v.len() as u64);
        } else {
            snapshot.meshes_without_cpu_payload += 1;
        }
    }
    snapshot
}
/// Read-only ECS snapshot after hierarchy/visibility propagation, not a GPU
/// draw count. Useful for independent headless checks and native comparison.
pub fn capture(world: &mut World) -> InstanceSnapshot {
    let (parts, cameras) = parts(world);
    summarize(world, &parts, cameras)
}
fn apply_comparison(world: &mut World, observed: &mut [Part], mode: ComparisonMode) {
    for part in observed {
        let disable = mode == ComparisonMode::Unbatched
            && part
                .batch
                .is_some_and(|k| k.surface != SurfaceClass::Sorted)
            && !part.preexisting;
        if disable && !part.comparison {
            world
                .entity_mut(part.entity)
                .insert((NoAutomaticBatching, ComparisonOwned));
            part.comparison = true;
        } else if disable && world.get::<NoAutomaticBatching>(part.entity).is_none() {
            world.entity_mut(part.entity).insert(NoAutomaticBatching);
        } else if !disable && part.comparison {
            world
                .entity_mut(part.entity)
                .remove::<(NoAutomaticBatching, ComparisonOwned)>();
            part.comparison = false;
        }
    }
    // Stale roots/marker removal: remove ONLY our own marker. A live entity
    // can move outside the scoped hierarchy even when it wasn't despawned.
    let observed: BTreeSet<_> = observed_owned(world);
    let owned: Vec<_> = world
        .query_filtered::<Entity, With<ComparisonOwned>>()
        .iter(world)
        .collect();
    for entity in owned {
        if !observed.contains(&entity) {
            world
                .entity_mut(entity)
                .remove::<(NoAutomaticBatching, ComparisonOwned)>();
        }
    }
}
fn observed_owned(world: &mut World) -> BTreeSet<Entity> {
    let entities: Vec<_> = world
        .query_filtered::<Entity, With<ComparisonOwned>>()
        .iter(world)
        .collect();
    entities
        .into_iter()
        .filter(|e| owner(world, *e).is_some() && world.get::<Mesh3d>(*e).is_some())
        .collect()
}
#[derive(Resource, Default)]
struct ReviewFrames(u64);
fn inspect(world: &mut World) {
    let frame = {
        let mut n = world.resource_mut::<ReviewFrames>();
        n.0 += 1;
        n.0
    };
    let mode = *world.resource::<ComparisonMode>();
    // Both arms observe the same existing entities. No work in default game.
    let (mut parts, cameras) = parts(world);
    apply_comparison(world, &mut parts, mode);
    if frame % 120 != 0 {
        return;
    }
    let s = summarize(world, &parts, cameras);
    let repeated_view_bins = s
        .global_bins
        .values()
        .filter(|b| b.any_view_candidates > 1)
        .count();
    let auto_count: usize = s
        .global_bins
        .values()
        .map(|b| b.auto_batch_candidates)
        .sum();
    println!(
        "E117 ECS mode={mode:?} frame={frame} roots={} slots={} hidden={} inherited={} any_view={} main_view={} cameras={} unknown={} meshes={} materials={} tile_bins={} global_bins={} repeated_view_bins={} auto_candidates={} preexisting_unbatchable={} comparison_unbatchable={} tags={} cpu_payload_bytes={} cpu_payload_missing={} duplicate_nature_ids={:?}",
        s.nature_roots,
        s.model_slots,
        s.hidden_primitives,
        s.inherited_primitives,
        s.any_view_candidates,
        s.main_view_candidates,
        s.main_camera_lists,
        s.unknown_or_unloaded_primitives,
        s.unique_mesh_handles,
        s.unique_material_handles,
        s.tile_bins.len(),
        s.global_bins.len(),
        repeated_view_bins,
        auto_count,
        s.preexisting_unbatchable,
        s.comparison_unbatchable,
        s.tagged_primitives,
        s.known_unique_geometry_bytes,
        s.meshes_without_cpu_payload,
        s.duplicate_nature_ids
    );
}
#[derive(Default, Debug)]
struct PhaseBins {
    views: usize,
    multidraw_sets: usize,
    direct_bins: usize,
    direct_entities: usize,
    unbatched_entities: usize,
}
fn phase_bins<B: BinnedPhaseItem>(
    phases: Option<Res<ViewBinnedRenderPhases<B>>>,
) -> Option<PhaseBins> {
    let phases = phases?;
    let mut result = PhaseBins::default();
    for phase in phases.values() {
        result.views += 1;
        result.multidraw_sets += phase.multidrawable_meshes.len();
        result.direct_bins += phase.batchable_meshes.len();
        result.direct_entities += phase
            .batchable_meshes
            .values()
            .map(|b| b.entities().len())
            .sum::<usize>();
        result.unbatched_entities += phase
            .unbatchable_meshes
            .values()
            .map(|b| b.entities.len())
            .sum::<usize>();
    }
    Some(result)
}
fn inspect_render_bins(
    mode: Res<ComparisonMode>,
    opaque: Option<Res<ViewBinnedRenderPhases<Opaque3d>>>,
    mask: Option<Res<ViewBinnedRenderPhases<AlphaMask3d>>>,
    shadow: Option<Res<ViewBinnedRenderPhases<Shadow>>>,
    mut frames: Local<u64>,
) {
    *frames += 1;
    if *frames % 120 != 0 {
        return;
    }
    // Native Bevy phase bins for ALL objects (includes terrain etc.). GPU
    // rejection, indirect batch internals and actual API calls are NOT exposed
    // by this public API. Keep this line separate from the scoped ECS counts.
    println!(
        "E117 renderer bins mode={:?} render_frame={} opaque={:?} cutout={:?} shadow={:?}",
        *mode,
        *frames,
        phase_bins(opaque),
        phase_bins(mask),
        phase_bins(shadow)
    );
}
pub struct InstanceAuditPlugin;
impl Plugin for InstanceAuditPlugin {
    fn build(&self, app: &mut App) {
        let Some(mode) = ComparisonMode::from_env() else {
            return;
        };
        app.insert_resource(mode)
            .init_resource::<ReviewFrames>()
            .add_systems(
                PostUpdate,
                inspect.after(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
            );
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.insert_resource(mode).add_systems(
                Render,
                inspect_render_bins
                    .after(RenderSystems::QueueSweep)
                    .before(RenderSystems::PhaseSort),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::MeshTag;
    fn fixture() -> (World, Handle<Mesh>, Handle<StandardMaterial>) {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mesh = meshes.add(Mesh::from(Cuboid::new(1., 1., 1.)));
        let mut materials = Assets::<StandardMaterial>::default();
        let material = materials.add(StandardMaterial::default());
        world.insert_resource(meshes);
        world.insert_resource(materials);
        (world, mesh, material)
    }
    fn id(n: u32) -> CandidateId {
        CandidateId {
            face: 3,
            x: n,
            y: 4,
        }
    }
    fn plant(
        world: &mut World,
        id: CandidateId,
        tile: u32,
        mesh: &Handle<Mesh>,
        mat: &Handle<StandardMaterial>,
        visible: bool,
        tag: u32,
    ) -> (Entity, Entity) {
        let root = world
            .spawn((
                InstanceSite::nature(id, HexId(tile)),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let part = world
            .spawn((
                ChildOf(root),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(tag as f32, 0., 0.),
                MeshTag::new(tag),
                if visible {
                    InheritedVisibility::VISIBLE
                } else {
                    InheritedVisibility::HIDDEN
                },
                if visible {
                    ViewVisibility::VISIBLE
                } else {
                    ViewVisibility::HIDDEN
                },
            ))
            .id();
        (root, part)
    }
    #[test]
    fn e117_real_ecs_stable_ids_shared_handles_and_tile_grouping() {
        let (mut w, mesh, mat) = fixture();
        let (r1, p1) = plant(&mut w, id(1), 5, &mesh, &mat, true, 1);
        let (_, p2) = plant(&mut w, id(2), 5, &mesh, &mat, true, 2);
        let (_, p3) = plant(&mut w, id(3), 6, &mesh, &mat, true, 3);
        let (hidden, _) = plant(&mut w, id(4), 6, &mesh, &mat, false, 4);
        let mut viewport = VisibleEntities::default();
        viewport.get_mut(TypeId::of::<Mesh3d>()).extend([p1, p2]);
        w.spawn((MainCamera, viewport));
        let s = capture(&mut w);
        assert_eq!(
            (
                s.nature_roots,
                s.hidden_primitives,
                s.unique_mesh_handles,
                s.unique_material_handles
            ),
            (3, 1, 1, 1)
        );
        assert_eq!(
            (
                s.tile_bins.len(),
                s.global_bins.len(),
                s.main_view_candidates
            ),
            (2, 1, 2)
        );
        assert_eq!(
            s.global_bins.values().next().unwrap().auto_batch_candidates,
            3
        );
        assert!(s.duplicate_nature_ids.is_empty());
        assert!(s.known_unique_geometry_bytes > 0);
        let duplicate = plant(&mut w, id(1), 5, &mesh, &mat, true, 5).0;
        assert_eq!(capture(&mut w).duplicate_nature_ids, vec![id(1)]);
        w.despawn(duplicate);
        w.despawn(r1);
        w.despawn(hidden);
        // Actual Bevy linked hierarchy despawns the old primitive. New
        // release with same stable candidate ID binds the original handles.
        assert!(w.get_entity(p1).is_err());
        let (_, new) = plant(&mut w, id(1), 5, &mesh, &mat, true, 1);
        let after = capture(&mut w);
        assert_eq!(
            (
                after.nature_roots,
                after.unique_mesh_handles,
                after.unique_material_handles
            ),
            (3, 1, 1)
        );
        assert!(after.duplicate_nature_ids.is_empty());
        for entity in [new, p2, p3] {
            assert_eq!(w.get::<Mesh3d>(entity).unwrap().0.id(), mesh.id());
            assert_eq!(
                w.get::<MeshMaterial3d<StandardMaterial>>(entity)
                    .unwrap()
                    .0
                    .id(),
                mat.id()
            );
        }
    }
    #[test]
    fn e117_unbatched_control_never_modifies_wind_color_shadow_or_existing_exclusion() {
        let (mut w, mesh, mat) = fixture();
        let (r, p) = plant(&mut w, id(1), 5, &mesh, &mat, true, 42);
        let (_, excluded) = plant(&mut w, id(2), 5, &mesh, &mat, true, 19);
        w.entity_mut(excluded).insert(NoAutomaticBatching);
        w.entity_mut(p).insert(NotShadowCaster);
        let blend = w
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
        let (_, sorted) = plant(&mut w, id(3), 6, &mesh, &blend, true, 9);
        let before = capture(&mut w);
        let pose = *w.get::<Transform>(p).unwrap();
        let (mut observed, _) = parts(&mut w);
        apply_comparison(&mut w, &mut observed, ComparisonMode::Unbatched);
        assert!(w.get::<NoAutomaticBatching>(p).is_some());
        assert!(w.get::<ComparisonOwned>(p).is_some());
        assert!(w.get::<ComparisonOwned>(excluded).is_none());
        assert!(w.get::<NoAutomaticBatching>(sorted).is_none());
        let unbatched = capture(&mut w);
        assert_eq!(
            (
                unbatched.nature_roots,
                unbatched.unique_mesh_handles,
                unbatched.unique_material_handles,
                unbatched.known_unique_geometry_bytes
            ),
            (
                before.nature_roots,
                before.unique_mesh_handles,
                before.unique_material_handles,
                before.known_unique_geometry_bytes
            )
        );
        assert_eq!(unbatched.comparison_unbatchable, 1);
        assert_eq!(unbatched.preexisting_unbatchable, 1);
        assert_eq!(*w.get::<Transform>(p).unwrap(), pose);
        assert_eq!(w.get::<MeshTag>(p).unwrap().value, 42);
        assert!(w.get::<NotShadowCaster>(p).is_some());
        assert_eq!(
            w.get::<MeshMaterial3d<StandardMaterial>>(p).unwrap().0.id(),
            mat.id()
        );
        // Leaving the registered hierarchy must not leave the temporary
        // opt-out stuck on this still-live entity.
        w.entity_mut(r).remove::<InstanceSite>();
        let (mut observed, _) = parts(&mut w);
        apply_comparison(&mut w, &mut observed, ComparisonMode::Stock);
        assert!(w.get::<NoAutomaticBatching>(p).is_none());
        assert!(w.get::<NoAutomaticBatching>(excluded).is_some());
        assert!(w.get::<NotShadowCaster>(p).is_some());
    }
    #[test]
    fn e117_dense_ecs_keeps_six_thousand_instances_on_two_real_handle_pairs() {
        let (mut w, mesh, mat) = fixture();
        let mask = w
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                alpha_mode: AlphaMode::Mask(0.5),
                ..default()
            });
        for n in 0..6000 {
            plant(
                &mut w,
                id(n),
                n / 100,
                &mesh,
                if n % 2 == 0 { &mat } else { &mask },
                true,
                n,
            );
        }
        let stock = capture(&mut w);
        assert_eq!(
            (
                stock.nature_roots,
                stock.any_view_candidates,
                stock.unique_mesh_handles,
                stock.unique_material_handles
            ),
            (6000, 6000, 1, 2)
        );
        assert_eq!((stock.global_bins.len(), stock.tile_bins.len()), (2, 120));
        assert!(stock.duplicate_nature_ids.is_empty());
        assert_eq!(
            stock
                .global_bins
                .values()
                .map(|n| n.auto_batch_candidates)
                .sum::<usize>(),
            6000
        );
        let (mut observed, _) = parts(&mut w);
        apply_comparison(&mut w, &mut observed, ComparisonMode::Unbatched);
        let control = capture(&mut w);
        assert_eq!(control.comparison_unbatchable, 6000);
        assert_eq!(
            control
                .global_bins
                .values()
                .map(|n| n.auto_batch_candidates)
                .sum::<usize>(),
            0
        );
        assert_eq!(
            control.known_unique_geometry_bytes,
            stock.known_unique_geometry_bytes
        );
        assert_eq!(control.tile_bins.len(), stock.tile_bins.len());
        assert_eq!(control.tagged_primitives, 6000);
        let (mut parts, _) = super::parts(&mut w);
        apply_comparison(&mut w, &mut parts, ComparisonMode::Stock);
        let restored = capture(&mut w);
        assert_eq!(restored.comparison_unbatchable, 0);
        assert_eq!(
            restored
                .global_bins
                .values()
                .map(|n| n.auto_batch_candidates)
                .sum::<usize>(),
            6000
        );
        println!(
            "E117 ECS dense: roots={} tile bins={} global bins={} mesh={} materials={} vertex/index payload bytes={}",
            stock.nature_roots,
            stock.tile_bins.len(),
            stock.global_bins.len(),
            stock.unique_mesh_handles,
            stock.unique_material_handles,
            stock.known_unique_geometry_bytes
        );
    }
    #[test]
    fn e117_extended_wear_material_is_not_its_standard_source_and_tile_survives_rebase() {
        use crate::models::wear::WearExtension;
        let (mut w, mesh, mat) = fixture();
        let mut wear = Assets::<WearMaterial>::default();
        let weathered = wear.add(WearMaterial {
            base: StandardMaterial::default(),
            extension: WearExtension {
                parameters: Vec4::ZERO,
                masks: Handle::default(),
            },
        });
        w.insert_resource(wear);
        let grid = PlanetGrid::new(2000., 10000.);
        let position = bevy::math::DVec3::new(2000., 80., -35.);
        let expected = grid.hex_at(position.normalize());
        w.insert_resource(grid);
        w.insert_resource(WorldOrigin::default());
        let root = w
            .spawn((
                ModelSlot::new("probe", "test.glb"),
                GlobalTransform::from_translation(position.as_vec3()),
            ))
            .id();
        let p = w
            .spawn((
                ChildOf(root),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                InheritedVisibility::VISIBLE,
                ViewVisibility::VISIBLE,
            ))
            .id();
        let covered = w
            .spawn((
                ChildOf(root),
                Mesh3d(mesh),
                MeshMaterial3d(weathered),
                InheritedVisibility::VISIBLE,
                ViewVisibility::VISIBLE,
                MeshTag::new(77),
            ))
            .id();
        let first = capture(&mut w);
        assert_eq!(
            (
                first.model_slots,
                first.global_bins.len(),
                first.unique_material_handles
            ),
            (1, 2, 2)
        );
        assert!(first.tile_bins.keys().all(|k| k.tile == Some(expected)));
        let next_origin = bevy::math::DVec3::new(1990., 60., -20.);
        w.resource_mut::<WorldOrigin>().0 = next_origin;
        w.entity_mut(root).insert(GlobalTransform::from_translation(
            (position - next_origin).as_vec3(),
        ));
        let next = capture(&mut w);
        assert!(next.tile_bins.keys().all(|k| k.tile == Some(expected)));
        let (mut observed, _) = parts(&mut w);
        apply_comparison(&mut w, &mut observed, ComparisonMode::Unbatched);
        assert!(w.get::<NoAutomaticBatching>(covered).is_some());
        assert_eq!(w.get::<MeshTag>(covered).unwrap().value, 77);
        assert!(w.get::<MeshMaterial3d<WearMaterial>>(covered).is_some());
        assert_eq!(
            w.get::<MeshMaterial3d<StandardMaterial>>(p).unwrap().0.id(),
            mat.id()
        );
    }
    #[test]
    fn e117_registry_scene_lod_and_hidden_pending_are_not_mixed() {
        let (mut w, mesh, mat) = fixture();
        let mut scenes = Assets::<WorldAsset>::default();
        let close = scenes.add(WorldAsset::new(World::new()));
        let far = scenes.add(WorldAsset::new(World::new()));
        w.insert_resource(scenes);
        let slot = w.spawn(ModelSlot::new("probe", "test.glb")).id();
        let (close_root, far_root) = (
            w.spawn((WorldAssetRoot(close.clone()), ChildOf(slot))).id(),
            w.spawn((WorldAssetRoot(far.clone()), ChildOf(slot))).id(),
        );
        let mut primitive = |root, visible| {
            w.spawn((
                ChildOf(root),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                if visible {
                    InheritedVisibility::VISIBLE
                } else {
                    InheritedVisibility::HIDDEN
                },
                if visible {
                    ViewVisibility::VISIBLE
                } else {
                    ViewVisibility::HIDDEN
                },
            ))
            .id()
        };
        let (near_part, far_part) = (primitive(close_root, true), primitive(far_root, false));
        let before = capture(&mut w);
        assert_eq!(
            (
                before.model_slots,
                before.inherited_primitives,
                before.hidden_primitives
            ),
            (1, 1, 1)
        );
        assert_eq!(
            before.global_bins.keys().next().unwrap().lod_scene,
            Some(close.id())
        );
        // This is an ECS capture fixture, not a fake registry load. The real
        // importer has its own E40 atomic 150-frame native witness.
        w.entity_mut(near_part)
            .insert((InheritedVisibility::HIDDEN, ViewVisibility::HIDDEN));
        w.entity_mut(far_part)
            .insert((InheritedVisibility::VISIBLE, ViewVisibility::VISIBLE));
        let after = capture(&mut w);
        assert_eq!(
            (
                after.model_slots,
                after.inherited_primitives,
                after.hidden_primitives
            ),
            (1, 1, 1)
        );
        assert_eq!(
            after.global_bins.keys().next().unwrap().lod_scene,
            Some(far.id())
        );
        assert_eq!(after.unique_mesh_handles, 1);
        assert_eq!(after.unique_material_handles, 1);
    }
}
