//! Native structure LOD fade, driven only by a real atomic publication of an already
//! loaded base/frost pair. Outgoing render-only primitives have no DecorScene, frost,
//! animation, physics, payout or light components. Never retain a second house.
use super::*;
use bevy::{
    camera::visibility::{RenderLayers, VisibilityRange, VisibilitySystems},
    diagnostic::FrameCount,
    light::{NotShadowCaster, SimulationLightSystems},
    mesh::{PrimitiveTopology, skinning::SkinnedMesh},
    transform::TransformSystems,
};
use global_decor_render::{DecorCurrentLod, DecorIdentity, DecorPresence, DecorScene};
use global_decor_stream::DecorLod;
#[derive(Clone, Copy, PartialEq, Eq)]
struct StructureLodSwap {
    id: DecorId,
    root: Entity,
    old_base: Entity,
    old_frost: Entity,
    new_base: Entity,
    new_frost: Entity,
    old_lod: DecorLod,
    new_lod: DecorLod,
}
fn staged_pair(id: DecorId, p: DecorPresence) -> Option<StructureLodSwap> {
    if !matches!(id, DecorId::Building(_)) || p.visible == Some(p.requested) {
        return None;
    }
    Some(StructureLodSwap {
        id,
        root: p.root,
        old_base: p.active_main?,
        old_frost: p.active_frost?,
        new_base: p.pending_main?,
        new_frost: p.pending_frost?,
        old_lod: p.visible?,
        new_lod: p.requested,
    })
}
fn presence(w: &World, id: DecorId) -> Option<DecorPresence> {
    w.get_resource::<GlobalDecorBridge>()?.decor().presence(id)
}
use global_decor_stream::DecorId;
use global_object_frost::ObjectPresentationStamp;
use preview_scene_contact::SceneContactTag;
use std::collections::BTreeSet;

const MAX_PAIRS: usize = 3;
// Upper bounds apply to actual draw entities, NOT distinct material/range handles.
// Largest original house: 283 base+frost draws across adjacent LODs (baker).
const MAX_DRAWS: usize = 320;
const MAX_NODES: usize = 768;

#[derive(Clone)]
struct Draw {
    mesh: Mesh3d,
    mat: MeshMaterial3d<StandardMaterial>,
    local: Transform,
    source: Entity,
}
struct Pending {
    swap: StructureLodSwap,
    old: Vec<Draw>,
    submitted: u32,
    marks: ObjectPresentationStamp,
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct Lease {
    root: Entity,
    scene: Entity,
    old: bool,
    slot: u16,
}
struct Leased {
    entity: Entity,
    tag: Lease,
    mesh: Mesh3d,
    mat: MeshMaterial3d<StandardMaterial>,
    range: VisibilityRange,
}
struct Active {
    swap: StructureLodSwap,
    started: f64,
    camera: Entity,
    marks: ObjectPresentationStamp,
    rows: Vec<Leased>,
}
#[derive(Resource, Default)]
struct Presenter {
    staged: BTreeSet<DecorId>,
    pending: Vec<Pending>,
    active: Vec<Active>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Presenter>()
        .add_observer(staged)
        .add_systems(
            PostUpdate,
            present
                .after(native_object_scene)
                .after(native_book::NativeBookVisibilityReady)
                .after(TransformSystems::Propagate)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(bevy::asset::AssetEventSystems)
                .before(VisibilitySystems::CheckVisibility)
                .before(SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(SimulationLightSystems::CheckLightVisibility),
        );
}
fn staged(add: On<Add<DecorScene>>, scenes: Query<&DecorScene>, mut p: ResMut<Presenter>) {
    let Ok(s) = scenes.get(add.entity) else {
        return;
    };
    if !s.frost && matches!(s.id, DecorId::Building(_)) && p.staged.len() < 32 {
        p.staged.insert(s.id);
    }
}
fn same_transform(a: GlobalTransform, b: GlobalTransform) -> bool {
    let a = a.affine();
    let b = b.affine();
    let d = a.matrix3 - b.matrix3;
    a.is_finite()
        && b.is_finite()
        && a.translation.distance_squared(b.translation) < 0.000001
        && [d.x_axis, d.y_axis, d.z_axis]
            .iter()
            .all(|v| v.abs().max_element() < 0.00001)
}
fn static_pass(w: &World, e: Entity) -> Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> {
    let mesh = w.get::<Mesh3d>(e)?.clone();
    let mat = w.get::<MeshMaterial3d<StandardMaterial>>(e)?.clone();
    let m = w.get_resource::<Assets<StandardMaterial>>()?.get(&mat.0)?;
    let g = w.get_resource::<Assets<Mesh>>()?.get(&mesh.0)?;
    if !matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
        || m.unlit
        || m.opaque_render_method == bevy::material::OpaqueRendererMethod::Deferred
        || m.diffuse_transmission != 0.
        || m.specular_transmission != 0.
        || g.primitive_topology() != PrimitiveTopology::TriangleList
        || g.count_vertices() == 0
        || w.get::<bevy::light::NotShadowReceiver>(e).is_some()
        || w.get::<SkinnedMesh>(e).is_some()
        || g.morph_targets().is_some()
        || w.get::<global_object_frost::DeformedObjectMesh>(e)
            .is_some()
        || w.get::<RenderLayers>(e)
            .is_some_and(|v| v != &RenderLayers::layer(0))
    {
        return None;
    }
    Some((mesh, mat))
}
fn scenes(s: StructureLodSwap, old: bool) -> [(Entity, bool); 2] {
    if old {
        [(s.old_base, false), (s.old_frost, true)]
    } else {
        [(s.new_base, false), (s.new_frost, true)]
    }
}
// Old baked and published geometry has already gone through visibility propagation.
// New capture is taken AFTER propagation/open_doors, never from the hidden staging root.
fn read(w: &World, s: StructureLodSwap, old: bool) -> Option<(Vec<Draw>, bool)> {
    let mut draws = Vec::new();
    let mut seen = BTreeSet::new();
    let mut saw_visible = false;
    let base = w.get::<GlobalTransform>(s.root)?;
    if w.get::<DecorIdentity>(s.root)?.0 != s.id || !w.get::<InheritedVisibility>(s.root)?.get() {
        return None;
    }
    for (scene, frost) in scenes(s, old) {
        let marker = w.get::<DecorScene>(scene)?;
        let slot = w.get::<ChildOf>(scene)?.parent();
        if marker.id != s.id
            || marker.frost != frost
            || marker.lod != if old { s.old_lod } else { s.new_lod }
            || if frost {
                w.get::<global_decor_render::DecorFrostSlot>(slot)
                    .is_none_or(|v| v.0 != s.id)
            } else {
                w.get::<global_decor_render::DecorBaseSlot>(slot)
                    .is_none_or(|v| v.0 != s.id)
            }
            || w.get::<ChildOf>(slot)?.parent() != s.root
        {
            return None;
        }
        let mut stack = vec![scene];
        while let Some(e) = stack.pop() {
            if !seen.insert(e)
                || seen.len() > MAX_NODES
                || w.get::<bevy::animation::AnimationPlayer>(e)
                    .is_some_and(|p| p.playing_animations().next().is_some())
            {
                return None;
            }
            if let Some(ch) = w.get::<Children>(e) {
                if seen.len() + stack.len() + ch.len() > MAX_NODES {
                    return None;
                }
                stack.extend(ch.iter());
            }
            if w.get::<Mesh3d>(e).is_none() {
                continue;
            }
            if !w.get::<InheritedVisibility>(e)?.get() {
                continue;
            }
            if draws.len() >= MAX_DRAWS || w.get::<VisibilityRange>(e).is_some() {
                return None;
            }
            let (mesh, mat) = static_pass(w, e)?;
            let gt = *w.get::<GlobalTransform>(e)?;
            let local = gt.reparented_to(base);
            if !same_transform(gt, base.mul_transform(local)) {
                return None;
            }
            saw_visible |= w.get::<ViewVisibility>(e).is_some_and(|v| v.get());
            draws.push(Draw {
                mesh,
                mat,
                local,
                source: e,
            });
        }
    }
    (!draws.is_empty()).then_some((draws, saw_visible))
}
fn eligibility(w: &World, s: StructureLodSwap) -> bool {
    matches!(s.id, DecorId::Building(_))
        && s.old_lod != s.new_lod
        && w.get_resource::<NativeSessionPlay>()
            .is_some_and(|p| p.bridge.role() == SessionRole::Solo && !p.fatal_visual && !p.shop)
        && w.get_resource::<NativeVisualSession>()
            .is_some_and(|state| state.active)
        && w.get_resource::<NativeVisualRig>()
            .is_some_and(|r| r.options.quality != CozyQuality::Low)
        && w.get_resource::<NativeObjectVisuals>()
            .is_some_and(|v| v.last_error.is_none())
}
fn marks(w: &World) -> Option<ObjectPresentationStamp> {
    w.get_resource::<NativeSessionPlay>()?
        .bridge
        .confirmed_object_read()?
        .presentation_stamp()
}
fn capture(w: &World, s: StructureLodSwap, frame: u32) -> Option<Pending> {
    if !eligibility(w, s) {
        return None;
    }
    let (old, true) = read(w, s, true)? else {
        return None;
    };
    Some(Pending {
        swap: s,
        old,
        submitted: frame,
        marks: marks(w)?,
    })
}
fn camera(w: &mut World) -> Option<(Entity, Vec3)> {
    let mut cameras = w.query_filtered::<(
        Entity,
        &Camera,
        &GlobalTransform,
        Has<GlobalCamera>,
        &Projection,
        Option<&RenderLayers>,
        Has<bevy::core_pipeline::prepass::DeferredPrepass>,
    ), With<Camera3d>>();
    let mut on = cameras.iter(w).filter(|(_, c, ..)| c.is_active);
    let (e, c, t, true, Projection::Perspective(_), layers, false) = on.next()? else {
        return None;
    };
    (on.next().is_none()
        && layers.is_none_or(|v| v.intersects(&RenderLayers::layer(0)))
        && c.physical_viewport_size()
            .is_some_and(|s| s.min_element() > 0)
        && t.translation().is_finite())
    .then_some((e, t.translation()))
}
fn current(w: &World, s: StructureLodSwap) -> bool {
    eligibility(w, s)
        && presence(w, s.id).is_some_and(|p| {
            p.root == s.root
                && p.visible == Some(s.new_lod)
                && p.requested == s.new_lod
                && p.active_main == Some(s.new_base)
                && p.active_frost == Some(s.new_frost)
                && p.pending_main.is_none()
                && p.pending_frost.is_none()
        })
        && w.get_entity(s.old_base).is_err()
        && w.get_entity(s.old_frost).is_err()
        && w.get::<DecorIdentity>(s.root).is_some_and(|v| v.0 == s.id)
        && w.get::<DecorCurrentLod>(s.root)
            .is_some_and(|v| v.0 == s.new_lod)
        && scenes(s, false).into_iter().all(|(e, f)| {
            w.get::<DecorScene>(e)
                .is_some_and(|m| m.id == s.id && m.frost == f && m.lod == s.new_lod)
                && w.get::<ChildOf>(e)
                    .and_then(|a| w.get::<ChildOf>(a.parent()))
                    .is_some_and(|a| a.parent() == s.root)
                && w.get::<InheritedVisibility>(e).is_some_and(|v| v.get())
        })
}
fn exact(w: &World, l: &Leased) -> bool {
    w.get::<Lease>(l.entity) == Some(&l.tag)
        && w.get::<VisibilityRange>(l.entity) == Some(&l.range)
        && w.get::<Mesh3d>(l.entity).is_some_and(|h| h.0 == l.mesh.0)
        && w.get::<MeshMaterial3d<StandardMaterial>>(l.entity)
            .is_some_and(|h| h.0 == l.mat.0)
}
pub(crate) fn owns_range(w: &World, e: Entity, r: &VisibilityRange) -> bool {
    let Some(tag) = w.get::<Lease>(e) else {
        return false;
    };
    w.get_resource::<Presenter>().is_some_and(|p| {
        p.active.iter().any(|a| {
            a.swap.root == tag.root
                && a.swap.new_base == tag.scene
                && current(w, a.swap)
                && a.rows.get(usize::from(tag.slot)).is_some_and(|l| {
                    l.entity == e
                        && &l.range == r
                        && exact(w, l)
                        && matches_scene_parent(w, a.swap, l)
                })
        })
    })
}
fn stop(w: &mut World, a: Active) {
    for l in a.rows {
        if w.get::<Lease>(l.entity) != Some(&l.tag) {
            continue;
        }
        if l.tag.old {
            w.despawn(l.entity);
            continue;
        }
        let ours = w.get::<VisibilityRange>(l.entity) == Some(&l.range);
        if let Ok(mut e) = w.get_entity_mut(l.entity) {
            e.remove::<Lease>();
            if ours {
                e.remove::<VisibilityRange>();
                if let Some(mut m) = e.get_mut::<MeshMaterial3d<StandardMaterial>>() {
                    m.set_changed();
                }
            }
        }
    }
}
fn start(
    w: &mut World,
    p: Pending,
    cam: Entity,
    eye: Vec3,
    now: f64,
    frame: u32,
    budget: usize,
) -> Option<Active> {
    let s = p.swap;
    if frame.wrapping_sub(p.submitted) != 1 || marks(w) != Some(p.marks) || !current(w, s) {
        return None;
    }
    let (new, _) = read(w, s, false)?;
    if new.len() + p.old.len() > budget {
        return None;
    }
    let gt = *w.get::<GlobalTransform>(s.root)?;
    let phase = fade_palette::clock::sample(now, now)?;
    // Preflight every row before the first entity mutation. Spawning copies references
    // immutable active meshes/materials, not collider roots, skins, lights or GLBs.
    let mut plan = Vec::new();
    for (old, rows) in [(true, p.old), (false, new)] {
        for d in rows {
            let t = gt.mul_transform(d.local);
            let ranges = fade_palette::pair(t.translation().distance(eye), phase)?;
            if w.get_resource::<Assets<Mesh>>()?.get(&d.mesh.0).is_none()
                || w.get_resource::<Assets<StandardMaterial>>()?
                    .get(&d.mat.0)
                    .is_none()
            {
                return None;
            }
            plan.push((old, d, t, if old { ranges.0 } else { ranges.1 }));
        }
    }
    let mut rows = Vec::with_capacity(plan.len());
    for (old, d, t, range) in plan {
        let tag = Lease {
            root: s.root,
            scene: s.new_base,
            old,
            slot: rows.len() as u16,
        };
        let entity = if old {
            w.spawn((
                d.mesh.clone(),
                d.mat.clone(),
                d.local,
                t,
                ChildOf(s.root),
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                NotShadowCaster,
                SceneContactTag::Ignore,
                tag,
                range.clone(),
            ))
            .id()
        } else {
            let mut e = w.entity_mut(d.source);
            e.insert((tag, range.clone()));
            if let Some(mut m) = e.get_mut::<MeshMaterial3d<StandardMaterial>>() {
                m.set_changed();
            }
            d.source
        };
        rows.push(Leased {
            entity,
            tag,
            mesh: d.mesh,
            mat: d.mat,
            range,
        });
    }
    Some(Active {
        swap: s,
        started: now,
        camera: cam,
        marks: p.marks,
        rows,
    })
}
fn matches_scene_parent(w: &World, s: StructureLodSwap, l: &Leased) -> bool {
    if l.tag.old {
        return w
            .get::<ChildOf>(l.entity)
            .is_some_and(|p| p.parent() == s.root);
    }
    let mut node = l.entity;
    for _ in 0..64 {
        if node == s.new_base || node == s.new_frost {
            return true;
        }
        let Some(p) = w.get::<ChildOf>(node) else {
            return false;
        };
        node = p.parent();
    }
    false
}
fn advance(w: &mut World, a: &mut Active, cam: Entity, eye: Vec3, now: f64) -> bool {
    if a.camera != cam || marks(w) != Some(a.marks) || !current(w, a.swap) {
        return false;
    }
    let Some(phase) = fade_palette::clock::sample(a.started, now) else {
        return false;
    };
    for l in &mut a.rows {
        if !exact(w, l)
            || !matches_scene_parent(w, a.swap, l)
            || !w
                .get::<InheritedVisibility>(l.entity)
                .is_some_and(|v| v.get())
        {
            return false;
        }
        let Some(gt) = w.get::<GlobalTransform>(l.entity) else {
            return false;
        };
        let Some((old, new)) = fade_palette::pair(gt.translation().distance(eye), phase) else {
            return false;
        };
        let r = if l.tag.old { old } else { new };
        if r != l.range {
            w.entity_mut(l.entity).insert(r.clone());
            l.range = r;
        }
    }
    true
}
pub(super) fn clear(w: &mut World) {
    if let Some(mut p) = w.get_resource_mut::<Presenter>() {
        p.pending.clear();
        p.staged.clear();
        let active = std::mem::take(&mut p.active);
        for a in active {
            stop(w, a);
        }
    }
}
fn present(w: &mut World) {
    let p = w.resource::<Presenter>();
    if p.staged.is_empty() && p.pending.is_empty() && p.active.is_empty() {
        return;
    }
    // Unknown range owners must not exhaust the pinned renderer's fallback table.
    // In particular, never accept an overwritten marker through another owner.
    let known = {
        let mut q = w.query::<(Entity, &VisibilityRange)>();
        q.iter(w).all(|(e, r)| {
            if w.get::<Lease>(e).is_some() {
                owns_range(w, e, r)
            } else {
                fade_palette::other_known_range(w, e, r)
            }
        })
    };
    if !known {
        clear(w);
        return;
    }
    let (Some((cam, eye)), Some(now), Some(frame)) = (
        camera(w),
        w.get_resource::<Time>().map(|t| t.elapsed_secs_f64()),
        w.get_resource::<FrameCount>().map(|f| f.0),
    ) else {
        clear(w);
        return;
    };
    let mut p = w.resource_mut::<Presenter>();
    let pending = std::mem::take(&mut p.pending);
    let active = std::mem::take(&mut p.active);
    let staged = std::mem::take(&mut p.staged);
    // Inspect only the optical owner's sparse near-pass component when actual
    // transitions are queued; far shares its mesh. No copying or overriding
    // either optical pass, even if it is masked or currently out of range.
    let mut ids: BTreeSet<_> = staged
        .iter()
        .copied()
        .chain(pending.iter().map(|p| p.swap.id))
        .chain(active.iter().map(|p| p.swap.id))
        .collect();
    {
        let mut q = w.query::<&global_object_frost::IceFrostAttachment>();
        for ice in q.iter(w) {
            ids.remove(&ice.id);
        }
    }
    let mut again = Vec::new();
    let mut next = Vec::new();
    let mut used = 0;
    for mut a in active {
        if ids.contains(&a.swap.id) && advance(w, &mut a, cam, eye, now) {
            used += a.rows.len();
            next.push(a);
        } else {
            stop(w, a);
        }
    }
    for p in pending {
        let s = p.swap;
        if !ids.contains(&s.id) {
            continue;
        }
        if presence(w, s.id).and_then(|row| staged_pair(s.id, row)) == Some(s) {
            // Refresh the actual old published art, never a snapshot older than one frame.
            if let Some(p) = capture(w, s, frame) {
                again.push(p);
            }
        } else if let Some(a) = start(w, p, cam, eye, now, frame, MAX_DRAWS.saturating_sub(used)) {
            used += a.rows.len();
            next.push(a);
        }
    }
    for id in staged {
        if next.len() + again.len() >= MAX_PAIRS {
            break;
        }
        if !ids.contains(&id)
            || next.iter().any(|a| a.swap.id == id)
            || again.iter().any(|p| p.swap.id == id)
        {
            continue;
        }
        if let Some(p) = presence(w, id)
            .and_then(|row| staged_pair(id, row))
            .and_then(|s| capture(w, s, frame))
        {
            again.push(p);
        }
    }
    let mut p = w.resource_mut::<Presenter>();
    p.pending = again;
    p.active = next;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_decor_stream::DecorLod, layout::VillageId, preview_world_placements::PlacementId,
    };
    #[test]
    fn only_a_complete_same_root_pair_can_supply_static_primitives() {
        let mut w = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mesh = meshes.add(Cuboid::new(1., 1., 1.));
        w.insert_resource(meshes);
        let mut mats = Assets::<StandardMaterial>::default();
        let mat = mats.add(StandardMaterial::default());
        w.insert_resource(mats);
        let id = DecorId::Building(PlacementId {
            seed: 42,
            village: VillageId(5),
            slot: 128,
        });
        let root = w
            .spawn((
                DecorIdentity(id),
                Transform::IDENTITY,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let base = w
            .spawn((global_decor_render::DecorBaseSlot(id), ChildOf(root)))
            .id();
        let frost = w
            .spawn((global_decor_render::DecorFrostSlot(id), ChildOf(root)))
            .id();
        let mut spawn = |f: bool, lod: DecorLod| {
            let e = w
                .spawn((
                    DecorScene { id, lod, frost: f },
                    ChildOf(if f { frost } else { base }),
                ))
                .id();
            let m = w
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::IDENTITY,
                    InheritedVisibility::VISIBLE,
                    ViewVisibility::VISIBLE,
                    ChildOf(e),
                ))
                .id();
            (e, m)
        };
        let (a, _) = spawn(false, DecorLod::Lod0);
        let (b, _) = spawn(true, DecorLod::Lod0);
        let (c, _) = spawn(false, DecorLod::Lod1);
        let (d, m) = spawn(true, DecorLod::Lod1);
        let s = StructureLodSwap {
            id,
            root,
            old_base: a,
            old_frost: b,
            new_base: c,
            new_frost: d,
            old_lod: DecorLod::Lod0,
            new_lod: DecorLod::Lod1,
        };
        let (old, visible) = read(&w, s, true).unwrap();
        assert_eq!(old.len(), 2);
        assert!(visible);
        assert!(read(&w, StructureLodSwap { new_frost: a, ..s }, false).is_none());
        let foreign = fade_palette::pair(16., 0.5).unwrap().0;
        w.entity_mut(m).insert(foreign.clone());
        assert!(read(&w, s, false).is_none());
        assert_eq!(w.get::<VisibilityRange>(m), Some(&foreign));
        for v in old {
            assert_eq!(v.mesh.0, mesh);
            assert_eq!(v.mat.0, mat);
        }
    }
}
