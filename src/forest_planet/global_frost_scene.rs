//! E245 scene adapter: one existing decor owner, one authoritative object-mark
//! ledger and one existing vegetation-cap renderer. Building frost mesh reads
//! are passed to the actual normal-shrink presentation owner; no second model,
//! texture, ledger, local Patch or alternate global renderer is installed.
#[path = "global_decor_cosmetics.rs"]
pub mod cosmetics;
use crate::{
    global_decor_render::DecorScene,
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::{DecorId, DecorLod},
    global_object_frost::{
        ConfirmedObjectFrostRead, MAX_OBJECT_VERTEX_SAMPLES, ObjectFrostError,
        ObjectSurface, ObjectVisualRead, active_geometry, read_visual_mesh,
        revoke_building_frost_contacts,
    },
    global_vegetation_caps::{CapStats, GlobalVegetationCaps},
    preview_scene_contact::SceneContactTag,
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{HashMap, HashSet};

const MAX_SCENES: usize = 4096;
const MAX_BUILDING_NODES: usize = 8192;
const MAX_BUILDING_READS: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct FrostSceneInput {
    pub frame: LocalFrame,
    pub observer_body: DVec3,
    pub dt_s: f32,
    /// Caller may request a smaller per-frame budget; always capped by the
    /// existing canonical mesh-read limit, not a second unbounded scan.
    pub building_vertex_budget: usize,
}

#[derive(Debug)]
pub struct FrostSceneTick {
    pub marks_revision: u64,
    pub caps: CapStats,
    pub building_reads: Vec<ObjectVisualRead>,
    pub building_vertices: usize,
    pub building_meshes: usize,
    pub pending_buildings: usize,
    pub deferred_reads: usize,
    pub unavailable_meshes: usize,
    pub registered_tags: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrostSceneError {
    UnconfirmedAuthority,
    InvalidInput,
    MissingAssets,
    ForeignDecorScene,
    MalformedHierarchy,
    WorkLimit,
}

fn visible(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok()
        && !world
            .get::<Visibility>(e)
            .is_some_and(|v| *v == Visibility::Hidden)
        && !world
            .get::<InheritedVisibility>(e)
            .is_some_and(|v| !v.get())
}

/// Strict mode for actual authored opaque StandardMaterial shell. A custom
/// normal-shrink/shader presenter supplies its own inspected coverage mode,
/// e.g. ShaderVertexAlpha only when the actual mesh/shader uses that coverage.
pub fn opaque_building_coverage(world: &World, mesh: Entity) -> Option<SnowCoverageMode> {
    let h = world.get::<MeshMaterial3d<StandardMaterial>>(mesh)?;
    let material = world
        .get_resource::<Assets<StandardMaterial>>()?
        .get(&h.0)?;
    matches!(material.alpha_mode, AlphaMode::Opaque).then_some(SnowCoverageMode::Opaque)
}

#[derive(Clone, Copy)]
struct SceneOwner {
    id: DecorId,
    root: Entity,
    lod: DecorLod,
    frost: bool,
    active: bool,
}

/// Preflight the actual runtime's published scene ownership. Old active LOD
/// remains valid during a pending replacement. Hidden pending is never read.
/// No duplicate/non-published visible scene is admitted to the cap collector.
fn published_scenes(
    world: &mut World,
    decor: &GlobalDecorRuntime,
) -> Result<(Vec<(DecorId, Entity)>, usize), FrostSceneError> {
    let mut owners = HashMap::<Entity, SceneOwner>::new();
    let mut buildings = Vec::new();
    let mut pending = 0;
    for resident in decor.residents() {
        let id = resident.id();
        if matches!(id, DecorId::Road(_)) {
            continue;
        }
        let p = decor
            .presence(id)
            .ok_or(FrostSceneError::ForeignDecorScene)?;
        if decor.root(id) != Some(p.root) {
            return Err(FrostSceneError::ForeignDecorScene);
        }
        for (scene, frost, active) in [
            (p.active_main, false, true),
            (p.active_frost, true, true),
            (p.pending_main, false, false),
            (p.pending_frost, true, false),
        ] {
            if let Some(scene) = scene {
                let lod = if active {
                    p.visible.ok_or(FrostSceneError::ForeignDecorScene)?
                } else {
                    p.requested
                };
                if owners.len() == MAX_SCENES
                    || owners
                        .insert(
                            scene,
                            SceneOwner {
                                id,
                                root: p.root,
                                lod,
                                frost,
                                active,
                            },
                        )
                        .is_some()
                {
                    return Err(FrostSceneError::WorkLimit);
                }
            }
        }
        if matches!(id, DecorId::Building(_)) {
            if let Some(scene) = p.active_frost {
                if visible(world, scene) && visible(world, p.root) {
                    buildings.push((id, scene));
                } else {
                    pending += 1;
                }
            } else {
                pending += 1;
            }
        }
    }
    let mut q = world.query::<(Entity, &DecorScene)>();
    let mut seen = 0;
    for (scene, desc) in q.iter(world) {
        seen += 1;
        if seen > MAX_SCENES {
            return Err(FrostSceneError::WorkLimit);
        }
        let Some(owner) = owners.get(&scene) else {
            return Err(FrostSceneError::ForeignDecorScene);
        };
        if desc.id != owner.id || desc.lod != owner.lod || desc.frost != owner.frost {
            return Err(FrostSceneError::ForeignDecorScene);
        }
        let slot = world
            .get::<ChildOf>(scene)
            .ok_or(FrostSceneError::MalformedHierarchy)?
            .parent();
        if world.get::<ChildOf>(slot).map(ChildOf::parent) != Some(owner.root) {
            return Err(FrostSceneError::MalformedHierarchy);
        }
        if !owner.active && visible(world, scene) {
            return Err(FrostSceneError::ForeignDecorScene);
        }
    }
    if seen != owners.len() {
        return Err(FrostSceneError::ForeignDecorScene);
    }
    buildings.sort_unstable_by_key(|(id, _)| *id);
    Ok((buildings, pending))
}

fn building_meshes(world: &World, scene: Entity) -> Result<Vec<Entity>, FrostSceneError> {
    let mut nodes = vec![scene];
    let mut visited = HashSet::new();
    let mut meshes = Vec::new();
    while let Some(e) = nodes.pop() {
        if !visited.insert(e) || visited.len() > MAX_BUILDING_NODES {
            return Err(FrostSceneError::WorkLimit);
        }
        if !visible(world, e) {
            continue;
        }
        if world.get::<Mesh3d>(e).is_some() && !cosmetics::is_smoke_primitive(world, e) {
            meshes.push(e);
        }
        if let Some(children) = world.get::<Children>(e) {
            nodes.extend(children.iter());
        }
    }
    meshes.sort_unstable_by_key(|e| e.to_bits());
    Ok(meshes)
}

/// Invoke once after the single decor runtime's tick and transform/visibility
/// propagation, before the next scene pick. The caller owns both the existing
/// cap resource and its presentation-only material. No new resource/renderer
/// is installed here. Invalid/foreign scene ownership clears only that cap
/// presenter's derived cache so stale cap hits cannot survive an entry reset.
///
/// Building requests select dirty active GLB source primitives using identity,
/// entity and current mark revision. Pass false for unchanged primitives to
/// avoid repeated vertex reads. Deferred/failed reads must remain pending at
/// the caller; never mark an entire building complete from a partial batch.
/// A renderer that deforms meshes must preserve immutable source anchors; do
/// not use samples from a previously deformed mesh as original snow thickness.
///
/// Coverage is the caller's actual material/mesh coverage policy. None means
/// not prepared, no snow tag is invented. Existing base/solid preparation and
/// hidden pending scene gate remain the decor entry's responsibility.
pub fn sync_frost_scene(
    world: &mut World,
    decor: &GlobalDecorRuntime,
    caps: &mut GlobalVegetationCaps,
    marks: &dyn ConfirmedObjectFrostRead,
    input: FrostSceneInput,
    snow_material: &Handle<StandardMaterial>,
    mut wants_building_read: impl FnMut(DecorId, Entity, u64) -> bool,
    coverage: impl Fn(&World, Entity) -> Option<SnowCoverageMode>,
) -> Result<FrostSceneTick, FrostSceneError> {
    #[cfg(feature = "perf-chrome-trace")]
    let preflight_span = bevy::log::info_span!("forest_frost_scene_preflight").entered();
    let Some(stamp) = marks.presentation_stamp() else {
        caps.clear(world);
        revoke_building_frost_contacts(world);
        return Err(FrostSceneError::UnconfirmedAuthority);
    };
    let preflight = if !input.observer_body.is_finite()
        || input.observer_body.length_squared() <= 0.
        || !input.dt_s.is_finite()
        || input.dt_s < 0.
    {
        Err(FrostSceneError::InvalidInput)
    } else if !world.contains_resource::<Assets<Mesh>>()
        || !world
            .get_resource::<Assets<StandardMaterial>>()
            .is_some_and(|m| m.get(snow_material).is_some())
    {
        Err(FrostSceneError::MissingAssets)
    } else {
        published_scenes(world, decor)
    };
    let (buildings, pending_buildings) = match preflight {
        Ok(v) => v,
        Err(e) => {
            caps.clear(world);
            return Err(e);
        }
    };
    #[cfg(feature = "perf-chrome-trace")]
    drop(preflight_span);
    let revision = stamp.revision;
    #[cfg(feature = "perf-chrome-trace")]
    let caps_span = bevy::log::info_span!("forest_frost_scene_caps").entered();
    let mut out = FrostSceneTick {
        marks_revision: revision,
        caps: caps.sync(
            world,
            input.frame,
            marks,
            input.observer_body,
            input.dt_s,
            snow_material,
        ),
        building_reads: Vec::new(),
        building_vertices: 0,
        building_meshes: 0,
        pending_buildings,
        deferred_reads: 0,
        unavailable_meshes: 0,
        registered_tags: 0,
    };
    #[cfg(feature = "perf-chrome-trace")]
    drop(caps_span);
    if !out.caps.authority_available || marks.presentation_stamp() != Some(stamp) {
        caps.clear(world);
        revoke_building_frost_contacts(world);
        return Err(FrostSceneError::UnconfirmedAuthority);
    }
    let max = input.building_vertex_budget.min(MAX_OBJECT_VERTEX_SAMPLES);
    let mut budget = max;
    #[cfg(feature = "perf-chrome-trace")]
    let building_read_span = bevy::log::info_span!("forest_frost_scene_building_reads").entered();
    for (id, scene) in buildings {
        let meshes = building_meshes(world, scene)?;
        for mesh in meshes {
            out.building_meshes += 1;
            let Ok(g) = active_geometry(world, mesh) else {
                out.unavailable_meshes += 1;
                continue;
            };
            if g.id != id || g.scene != scene || g.surface != ObjectSurface::BuildingShell {
                out.unavailable_meshes += 1;
                continue;
            }
            // Never install a snow contact tag before its renderer has
            // declared actual current mesh coverage. Source material fallback
            // stays a blocker, not projected ground/fake object mark.
            // The immutable World already passed active_geometry above (and
            // is still borrowed immutably by the coverage policy). Reuse that
            // exact proof instead of rebuilding its parent chain a second
            // time. The tag is the same existing entity-bit contact identity.
            let tag = coverage(world, mesh).map(|mode| match mode {
                SnowCoverageMode::Opaque => SceneContactTag::SnowSurface(mesh.to_bits()),
                SnowCoverageMode::ShaderVertexAlpha => SceneContactTag::ShaderVertexAlpha(mesh.to_bits()),
            });
            if let Some(tag) = tag {
                if world.get::<SceneContactTag>(mesh) != Some(&tag) {
                    world.entity_mut(mesh).insert(tag);
                    out.registered_tags += 1;
                }
            } else {
                // A stale tag from an earlier material revision cannot grant
                // object contact through currently unprepared coverage.
                if world.get::<SceneContactTag>(mesh) != Some(&SceneContactTag::SolidBlocker) {
                    world.entity_mut(mesh).insert(SceneContactTag::SolidBlocker);
                }
            }
            if !wants_building_read(id, mesh, revision) {
                continue;
            }
            if out.building_reads.len() >= MAX_BUILDING_READS || budget == 0 {
                out.deferred_reads += 1;
                continue;
            }
            match read_visual_mesh(world, mesh, input.frame, Some(marks), &mut budget) {
                Ok(read)
                    if read.revision == Some(revision)
                        && read.presentation_stamp == Some(stamp)
                        && read.samples.iter().all(Option::is_some) =>
                {
                    out.building_reads.push(read);
                }
                Err(ObjectFrostError::WorkLimit) => out.deferred_reads += 1,
                _ => out.unavailable_meshes += 1,
            }
        }
    }
    #[cfg(feature = "perf-chrome-trace")]
    drop(building_read_span);
    out.building_vertices = max - budget;
    Ok(out)
}
