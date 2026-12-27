//! E202 native local presentation of actual frozen source art. No independent
//! excavation, money, identity or thermal update. One existing ModelSlot per
//! nearby stable source, loaded while frozen and shown only on confirmed cover.
use super::{
    reaction_runtime::{GuestReactionView, NaturalSourceArtSpec, ReactionRuntime, source_art_spec},
    reactions::{SourceId, SourceKind, SourceState, SourceStatus},
};
use crate::{
    models::registry::{ModelReady, ModelRegistry, ModelSlot},
    session::{GameState, Role, SnapshotEpoch},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::Asset,
    ecs::message::{MessageCursor, Messages},
    math::DVec3,
    prelude::*,
    world_serialization::WorldAsset,
};
use std::collections::{BTreeMap, BTreeSet};

// Presentation-only limits for a small half-metre object, not simulation.
const DRAW_M: f64 = 48.;
const MAX_ROOTS: usize = 24;
const MOVE_REFRESH_M: f64 = 1.;
const HYSTERESIS: f64 = 1.12;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NaturalSourceVisualRoot {
    pub source: SourceId,
    pub epoch: u64,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NaturalSourceVisualStatus(pub SourceStatus);
#[derive(Resource, Default, Clone, Debug)]
pub struct NaturalSourceVisualStats {
    pub authored_imports_verified: usize,
    pub source_roots: usize,
    pub imported_roots: usize,
    pub physically_exposed_roots: usize,
    pub frozen_hidden_roots: usize,
    pub active_roots: usize,
}
#[derive(Clone)]
struct ImportRecord {
    scene: AssetId<WorldAsset>,
    meshes: Vec<AssetId<Mesh>>,
    materials: Vec<AssetId<StandardMaterial>>,
    valid: bool,
}
#[derive(Resource, Default)]
struct ImportAudit {
    checked: BTreeMap<&'static str, ImportRecord>,
    revision: u64,
}
#[derive(Resource, Default)]
struct LocalSelection {
    stamp: Option<(u64, u64, u64)>,
    eye: Option<DVec3>,
}

fn changed_ids<T: Asset>(
    events: Option<Res<Messages<AssetEvent<T>>>>,
    cursor: &mut MessageCursor<AssetEvent<T>>,
) -> BTreeSet<AssetId<T>> {
    events.as_deref().map_or_else(BTreeSet::new, |events| {
        cursor
            .read(events)
            .filter_map(|e| match *e {
                AssetEvent::Modified { id }
                | AssetEvent::Removed { id }
                | AssetEvent::LoadedWithDependencies { id } => Some(id),
                _ => None,
            })
            .collect()
    })
}
fn matrix(world: &World, mut e: Entity, ground: Entity) -> Option<(Mat4, bool)> {
    let mut m = Mat4::IDENTITY;
    let mut under = false;
    let mut seen = BTreeSet::new();
    for _ in 0..64 {
        if !seen.insert(e) {
            return None;
        }
        under |= e == ground;
        if let Some(t) = world.get::<Transform>(e) {
            m = t.to_matrix() * m;
        } else if e == ground || world.get::<Mesh3d>(e).is_some() {
            return None;
        }
        if let Some(p) = world.get::<ChildOf>(e) {
            e = p.parent();
        } else {
            return m
                .to_cols_array()
                .iter()
                .all(|v| v.is_finite())
                .then_some((m, under));
        }
    }
    None
}
fn validate_import(
    scene: &WorldAsset,
    meshes: &Assets<Mesh>,
    materials: &Assets<StandardMaterial>,
    spec: &NaturalSourceArtSpec,
) -> Result<(), String> {
    let w = &scene.world;
    let mut q = w
        .try_query::<(Entity, &Name)>()
        .ok_or("E202 scene has no named anchors")?;
    let names = q.iter(w).map(|(e, n)| (e, n.as_str())).collect::<Vec<_>>();
    let unique = |name: &str| -> Result<Entity, String> {
        let v = names
            .iter()
            .filter(|(_, n)| *n == name)
            .map(|(e, _)| *e)
            .collect::<Vec<_>>();
        if v.len() != 1 {
            Err(format!("E202 {name} must be unique"))
        } else {
            Ok(v[0])
        }
    };
    let ground = unique("GroundAnchor")?;
    let source = unique("EnvironmentSource")?;
    let (base, _) = matrix(w, ground, ground).ok_or("E202 invalid actual GroundAnchor")?;
    if base
        .to_cols_array()
        .into_iter()
        .zip(Mat4::IDENTITY.to_cols_array())
        .any(|(a, b)| (a - b).abs() > 1e-4)
    {
        return Err("E202 imported GroundAnchor scale/pose changed".into());
    }
    let (source_m, under) =
        matrix(w, source, ground).ok_or("E202 invalid actual EnvironmentSource")?;
    if !under
        || source_m
            .transform_point3(Vec3::ZERO)
            .distance(Vec3::Y * spec.visible_source_height_m)
            > 1e-4
    {
        return Err("E202 imported EnvironmentSource moved".into());
    }
    let mut draw = w
        .try_query::<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
        .ok_or("E202 no drawable real scene")?;
    let mut count = 0usize;
    let mut max_r = 0f32;
    let mut top = 0f32;
    let mut min_y = 0f32;
    let mut emission = false;
    for (e, mesh, mat) in draw.iter(w) {
        let material = materials
            .get(&mat.0)
            .ok_or("E202 imported material not ready")?;
        emission |= material.emissive.red > 0.
            || material.emissive.green > 0.
            || material.emissive.blue > 0.;
        let (m, inside) = matrix(w, e, ground).ok_or("E202 actual drawable invalid transform")?;
        if !inside {
            return Err("E202 unrelated drawable outside original anchor".into());
        }
        let geom = meshes.get(&mesh.0).ok_or("E202 actual mesh missing")?;
        if geom.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
            return Err("E202 authored vertex pigment missing".into());
        }
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            geom.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("E202 imported vertices missing".into());
        };
        for p in pos {
            let v = m.transform_point3(Vec3::from_array(*p));
            if !v.is_finite() {
                return Err("E202 nonfinite actual vertex".into());
            }
            count += 1;
            max_r = max_r.max(v.x.hypot(v.z));
            top = top.max(v.y);
            min_y = min_y.min(v.y);
        }
    }
    if count == 0
        || !emission
        || min_y >= -0.01
        || min_y < -0.025
        || (max_r * 1000.).ceil() as u32 != spec.footprint_mm
        || (top * 1000.).ceil() as u32 != spec.height_mm
    {
        return Err(format!(
            "E202 actual imported bounds/colour changed: radius={} height={} sole={} vertices={count}",
            max_r, top, min_y
        ));
    }
    Ok(())
}

fn verify_imports(
    server: Option<Res<AssetServer>>,
    scenes: Option<Res<Assets<WorldAsset>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
    registry: Option<ResMut<ModelRegistry>>,
    mut audit: ResMut<ImportAudit>,
    host: Option<Res<ReactionRuntime>>,
    guest: Option<Res<GuestReactionView>>,
    scene_events: Option<Res<Messages<AssetEvent<WorldAsset>>>>,
    mesh_events: Option<Res<Messages<AssetEvent<Mesh>>>>,
    material_events: Option<Res<Messages<AssetEvent<StandardMaterial>>>>,
    mut sc: Local<MessageCursor<AssetEvent<WorldAsset>>>,
    mut mc: Local<MessageCursor<AssetEvent<Mesh>>>,
    mut pc: Local<MessageCursor<AssetEvent<StandardMaterial>>>,
) {
    let s = changed_ids(scene_events, &mut sc);
    let m = changed_ids(mesh_events, &mut mc);
    let p = changed_ids(material_events, &mut pc);
    let before = audit.checked.len();
    audit.checked.retain(|_, r| {
        !s.contains(&r.scene)
            && !r.meshes.iter().any(|id| m.contains(id))
            && !r.materials.iter().any(|id| p.contains(id))
    });
    if audit.checked.len() != before {
        audit.revision = audit.revision.wrapping_add(1);
    }
    if host.is_none() && guest.is_none() {
        return;
    }
    let (Some(server), Some(scenes), Some(meshes), Some(materials), Some(mut registry)) =
        (server, scenes, meshes, materials, registry)
    else {
        return;
    };
    for kind in [SourceKind::Geothermal, SourceKind::BuriedLava] {
        let spec = source_art_spec(kind);
        let h = registry.scene(&server, spec.path);
        if !server.is_loaded_with_dependencies(h.id()) {
            if audit.checked.remove(spec.family_key).is_some() {
                audit.revision = audit.revision.wrapping_add(1);
            }
            continue;
        }
        if audit
            .checked
            .get(spec.family_key)
            .is_some_and(|r| r.scene == h.id())
        {
            continue;
        }
        let Some(scene) = scenes.get(&h) else {
            continue;
        };
        let result = validate_import(scene, &meshes, &materials, spec);
        let mut r = ImportRecord {
            scene: h.id(),
            meshes: Vec::new(),
            materials: Vec::new(),
            valid: result.is_ok(),
        };
        if let Some(mut q) = scene
            .world
            .try_query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
        {
            for (m, p) in q.iter(&scene.world) {
                r.meshes.push(m.0.id());
                r.materials.push(p.0.id());
            }
        }
        match result {
            Ok(()) => info!(
                "E202_NATURAL_ART_IMPORTED family={} actual_ground_envelope=true model={}",
                spec.family_key, spec.path
            ),
            Err(e) => error!("E202 natural asset rejected {}: {e}", spec.path),
        }
        audit.checked.insert(spec.family_key, r);
        audit.revision = audit.revision.wrapping_add(1);
    }
}
fn clear_roots(world: &mut World) {
    if world.resource::<LocalSelection>().stamp.is_none()
        && world.resource::<NaturalSourceVisualStats>().source_roots == 0
    {
        return;
    }
    let entities = {
        let mut q = world.query_filtered::<Entity, With<NaturalSourceVisualRoot>>();
        q.iter(world).collect::<Vec<_>>()
    };
    for e in entities {
        world.despawn(e);
    }
    world.insert_resource(LocalSelection::default());
    world.insert_resource(NaturalSourceVisualStats::default());
}
fn refresh_stats(world: &mut World) {
    let mut stats = NaturalSourceVisualStats::default();
    stats.authored_imports_verified = world
        .resource::<ImportAudit>()
        .checked
        .values()
        .filter(|r| r.valid)
        .count();
    let mut q = world.query::<(
        &NaturalSourceVisualRoot,
        &NaturalSourceVisualStatus,
        &Visibility,
        Option<&ModelReady>,
    )>();
    for (_, status, vis, ready) in q.iter(world) {
        stats.source_roots += 1;
        stats.imported_roots += usize::from(ready.is_some());
        if *vis == Visibility::Hidden {
            stats.frozen_hidden_roots += 1;
        } else {
            stats.physically_exposed_roots += 1;
            stats.active_roots += usize::from(status.0 == SourceStatus::Active);
        }
    }
    world.insert_resource(stats);
}
fn sync_roots(world: &mut World) {
    let Some(origin) = world.get_resource::<WorldOrigin>().copied() else {
        clear_roots(world);
        return;
    };
    let eye = {
        let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
        q.iter(world).next().map(|t| origin.absolute(t.translation))
    };
    let Some(eye) = eye.filter(|d| d.is_finite()) else {
        clear_roots(world);
        return;
    };
    let Some(epoch) = world.get_resource::<SnapshotEpoch>().map(|e| e.0) else {
        clear_roots(world);
        return;
    };
    let guest = *world.resource::<Role>() == Role::Guest;
    let revision = if guest {
        world
            .get_resource::<GuestReactionView>()
            .filter(|v| v.confirmed(epoch).is_some())
            .map(|v| v.witness_identity().1)
    } else {
        world
            .get_resource::<ReactionRuntime>()
            .and_then(|r| r.revision(epoch))
    };
    let Some(revision) = revision else {
        clear_roots(world);
        return;
    };
    let stamp = (epoch, revision, world.resource::<ImportAudit>().revision);
    let previous = world.resource::<LocalSelection>();
    if previous.stamp == Some(stamp)
        && previous
            .eye
            .is_some_and(|p| p.distance_squared(eye) < MOVE_REFRESH_M * MOVE_REFRESH_M)
    {
        refresh_stats(world);
        return;
    }
    let existing = {
        let mut q = world.query::<(Entity, &NaturalSourceVisualRoot)>();
        q.iter(world).map(|(e, r)| (e, *r)).collect::<Vec<_>>()
    };
    let existing_ids = existing
        .iter()
        .filter(|(_, r)| r.epoch == epoch)
        .map(|(_, r)| r.source)
        .collect::<BTreeSet<_>>();
    let approved = world
        .resource::<ImportAudit>()
        .checked
        .iter()
        .filter(|(_, r)| r.valid)
        .map(|(&k, _)| k)
        .collect::<BTreeSet<_>>();
    let records = if guest {
        world
            .get_resource::<GuestReactionView>()
            .and_then(|v| v.confirmed(epoch))
            .map(|(r, s)| (r.to_vec(), s.to_vec()))
    } else {
        world
            .get_resource::<ReactionRuntime>()
            .and_then(|v| v.confirmed_rows(epoch))
            .map(|(r, s)| (r.to_vec(), s))
    };
    let Some((records, rows)) = records else {
        clear_roots(world);
        return;
    };
    let mut wanted = records
        .iter()
        .zip(&rows)
        .filter_map(|(r, row)| {
            let art = source_art_spec(r.kind);
            if r.source != row.source || !approved.contains(art.family_key) {
                return None;
            }
            let absolute = r.direction * (r.ground_mm as f64 / 1000.);
            let d = absolute.distance_squared(eye);
            let range = DRAW_M
                * if existing_ids.contains(&r.source) {
                    HYSTERESIS
                } else {
                    1.
                };
            if d > range * range || !d.is_finite() {
                return None;
            }
            Some((
                d,
                r.source,
                absolute,
                Quat::from_rotation_arc(Vec3::Y, r.normal.as_vec3()),
                art.model_slot(),
                row.observed_cover_mm == 0,
                row.status,
            ))
        })
        .collect::<Vec<_>>();
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    wanted.truncate(MAX_ROOTS);
    let mut desired = wanted
        .into_iter()
        .map(|(_, id, pos, rot, slot, exposed, status)| (id, (pos, rot, slot, exposed, status)))
        .collect::<BTreeMap<_, _>>();
    for (e, root) in existing {
        if root.epoch != epoch {
            world.despawn(e);
            continue;
        }
        let Some((pos, rot, slot, exposed, status)) = desired.remove(&root.source) else {
            world.despawn(e);
            continue;
        };
        if world.get::<ModelSlot>(e).copied() != Some(slot) {
            world.despawn(e);
            desired.insert(root.source, (pos, rot, slot, exposed, status));
            continue;
        }
        world.entity_mut(e).insert((
            if exposed {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
            NaturalSourceVisualStatus(status),
        ));
    }
    for (id, (pos, rot, slot, exposed, status)) in desired {
        world.spawn((
            NaturalSourceVisualRoot { source: id, epoch },
            AbsolutePosition(pos),
            Transform::from_translation(render_translation(pos, origin.0)).with_rotation(rot),
            slot,
            if exposed {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
            NaturalSourceVisualStatus(status),
        ));
    }
    world.insert_resource(LocalSelection {
        stamp: Some(stamp),
        eye: Some(eye),
    });
    refresh_stats(world);
}

pub struct ReactionVisualPlugin;
impl Plugin for ReactionVisualPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ImportAudit>()
            .init_resource::<LocalSelection>()
            .init_resource::<NaturalSourceVisualStats>()
            .add_systems(
                Update,
                (verify_imports, sync_roots)
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), clear_roots);
    }
}
