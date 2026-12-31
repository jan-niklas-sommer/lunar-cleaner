//! E245 global adapter to the exact shared E281 geometry; stable per-plant
//! generated cap ownership. No heat/area ledger, mesh proxy or alternate art.
#[path = "vegetation_cap_geometry.rs"]
mod geometry;
use crate::{
    global_decor_render::{DecorBodyPose, DecorCurrentLod, DecorIdentity, DecorScene},
    global_decor_stream::{DecorId, DecorLod},
    global_object_frost::{
        ConfirmedObjectFrostRead, ObjectFrostSite, ObjectPresentationStamp, ObjectSurface,
        VegetationFrostAttachment, active_geometry, frost_contact_tag, object_site_at_mesh_point,
    },
    preview_scene_contact::{SceneContactTag, TreeSurface, set_component_if_changed},
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{
    camera::primitives::Aabb,
    light::NotShadowCaster,
    math::{Affine3A, DVec3},
    mesh::Indices,
    prelude::*,
};
use geometry::{Face, Surface};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_CAPS: usize = 512;
const MAX_SCENES: usize = 4096;
const MAX_SOURCE_NODES: usize = 8192;
const MAX_SOURCE_VERTICES: usize = 262_144;
const MAX_SOURCE_INDICES: usize = 786_432;
const MAX_VERTICES: usize = 900_000;
const MAX_CAP_VERTICES: usize = 80_000;
const FRAME_BUILD_WORK: usize = 16;
const FRAME_ANIMATION_VERTICES: usize = 160_000;
const LOD_WORK: [usize; 3] = [8, 3, 1];
const THAW_SECONDS: f32 = 0.34;
const RATE: f32 = 1. / 30.;

pub fn snow_material(
    assets: &AssetServer,
    mats: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    geometry::snow_material(assets, mats)
}
#[derive(Clone)]
struct Source {
    id: DecorId,
    scene: Entity,
    root: Entity,
    lod: DecorLod,
    pose: DecorBodyPose,
}
impl Source {
    fn level(&self) -> usize {
        match self.lod {
            DecorLod::Lod0 => 0,
            DecorLod::Lod1 => 1,
            DecorLod::Lod2 => 2,
        }
    }
    fn transform(&self, frame: LocalFrame) -> Transform {
        self.pose.transform(frame).with_scale(Vec3::ONE)
    }
    fn site(&self, p: Vec3) -> ObjectFrostSite {
        let d = p.as_dvec3();
        ObjectFrostSite {
            id: self.id,
            surface: ObjectSurface::VegetationSnow,
            model_point: d / self.pose.scale.as_dvec3(),
            object_point_m: p,
            body_point: self.pose.origin
                + self.pose.x * d.x
                + self.pose.y * d.y
                + self.pose.z * d.z,
        }
    }
}
struct Cap {
    source: Source,
    entity: Entity,
    mesh: Handle<Mesh>,
    surface: Surface,
    // Number of triangles in the actual render index buffer, independent of
    // the complete CPU support topology retained for canonical refresh.
    visible_triangles: usize,
    applied: Option<ObjectPresentationStamp>,
    animating: bool,
    refresh: bool,
    refine_pending: bool,
    // Only the existing complete target loop can attest exact zero. A
    // missing read must not masquerade as an exposed foliage witness.
    targets_clear: bool,
}
#[derive(Resource, Default)]
pub struct GlobalVegetationCaps {
    caps: BTreeMap<DecorId, Cap>,
    /// Derived presentation-only cache, never mutation authority.
    mark_cache: BTreeMap<DecorId, Vec<(Vec3, f32)>>,
    versions: crate::global_object_frost::presentation_cache::Versions,
    revision: Option<ObjectPresentationStamp>,
    empty: BTreeMap<DecorId, Entity>,
    replacement_waiting: BTreeSet<DecorId>,
    elapsed: f32,
    retry: BTreeMap<Entity, u64>,
    frame_index: u64,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct CapStats {
    pub authority_available: bool,
    pub resident: usize,
    pub vertices: usize,
    pub built: usize,
    pub removed: usize,
    pub deferred: usize,
    pub updated: usize,
    pub replacement_pending: usize,
    pub refinement_pending: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildError {
    Pending,
    Limit,
    Empty,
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
fn sources(world: &mut World, observer: DVec3) -> Result<Vec<Source>, BuildError> {
    let mut q = world.query::<(Entity, &DecorScene, &ChildOf, &Name)>();
    let mut result = Vec::new();
    // No intermediate vector or name copies for unrelated/inactive scenes.
    // Count every candidate as before so a malformed overflowing world still
    // fails closed and never yields a misleading partial resident prefix.
    for (index, (scene, s, parent, _name)) in q.iter(world).take(MAX_SCENES + 1).enumerate() {
        if index == MAX_SCENES { return Err(BuildError::Limit); }
        let slot = parent.parent();
        if s.frost
            || !matches!(s.id, DecorId::Vegetation(_))
            || !visible(world, scene)
            || !visible(world, slot)
        {
            continue;
        }
        let Some(root) = world.get::<ChildOf>(slot).map(ChildOf::parent) else {
            continue;
        };
        if !visible(world, root)
            || world.get::<DecorIdentity>(root).is_none_or(|i| i.0 != s.id)
            || world
                .get::<DecorCurrentLod>(root)
                .is_none_or(|l| l.0 != s.lod)
        {
            continue;
        }
        let Some(&pose) = world.get::<DecorBodyPose>(root) else {
            continue;
        };
        if !pose.origin.is_finite() || !pose.scale.is_finite() || pose.scale.min_element() <= 0. {
            continue;
        }
        result.push(Source {
            id: s.id,
            scene,
            root,
            lod: s.lod,
            pose,
        });
    }
    result.sort_by(|a, b| {
        a.pose
            .origin
            .distance_squared(observer)
            .total_cmp(&b.pose.origin.distance_squared(observer))
            .then(a.id.cmp(&b.id))
    });
    // Duplicate active scenes are malformed; neither may get a second cap.
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for s in &result {
        if !seen.insert(s.id) {
            duplicates.insert(s.id);
        }
    }
    result.retain(|s| !duplicates.contains(&s.id));
    result.truncate(MAX_CAPS);
    Ok(result)
}
fn relative_transform(world: &World, mut e: Entity, root: Entity) -> Option<Affine3A> {
    let mut result = Affine3A::IDENTITY;
    for _ in 0..64 {
        if e == root {
            return Some(result);
        }
        result = world.get::<Transform>(e)?.compute_affine() * result;
        e = world.get::<ChildOf>(e)?.parent();
    }
    None
}
fn derive(
    world: &World,
    source: &Source,
    frame: LocalFrame,
    allowance: usize,
) -> Result<Surface, BuildError> {
    let path = world.get::<Name>(source.scene).ok_or(BuildError::Pending)?.as_str();
    let tree = path.contains("/trees/") || path.contains("/conifers/");
    let mut st = geometry::style(path, tree, source.level());
    // The existing conservative 15 vertices/face allowance is applied before
    // the partial top-K face ranking instead of sorting then discarding rows.
    st.cap = st.cap.min(allowance.min(MAX_CAP_VERTICES) / 15);
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return Err(BuildError::Pending);
    };
    let mut nodes = vec![source.scene];
    let mut visited = BTreeSet::new();
    let mut faces = Vec::<Face>::new();
    let mut vertices = 0usize;
    let mut indices = 0usize;
    let mut found = false;
    while let Some(e) = nodes.pop() {
        if !visited.insert(e) || visited.len() > MAX_SOURCE_NODES {
            return Err(BuildError::Limit);
        }
        if !visible(world, e) {
            continue;
        }
        if let Some(children) = world.get::<Children>(e) {
            nodes.extend(children.iter());
        }
        let Some(handle) = world.get::<Mesh3d>(e) else {
            continue;
        };
        let g = active_geometry(world, e).map_err(|_| BuildError::Pending)?;
        if g.scene != source.scene
            || g.id != source.id
            || g.surface != ObjectSurface::VegetationSource
        {
            return Err(BuildError::Pending);
        }
        // Validates current root/child world transform after propagation.
        object_site_at_mesh_point(world, e, frame, Vec3::ZERO).map_err(|_| BuildError::Pending)?;
        let mesh = meshes.get(&handle.0).ok_or(BuildError::Pending)?;
        vertices = vertices.saturating_add(mesh.count_vertices());
        indices = indices.saturating_add(mesh.indices().map_or(mesh.count_vertices(), |i| i.len()));
        if vertices > MAX_SOURCE_VERTICES || indices > MAX_SOURCE_INDICES {
            return Err(BuildError::Limit);
        }
        let relative = relative_transform(world, e, source.root).ok_or(BuildError::Pending)?;
        geometry::extract(mesh, &relative, st, &mut faces);
        found = true;
    }
    if !found {
        return Err(BuildError::Pending);
    }
    let exposed = geometry::exposed_faces(faces, st);
    // Stable object-oriented metre space; origin and planet frame no longer
    // influence drift, tessellation or mark radius. Same shared geometry.
    let at = GlobalTransform::from(Transform::from_scale(source.pose.scale));
    let chosen = geometry::choose_faces(&exposed, &at, st);
    if chosen.is_empty() {
        return Err(if exposed.is_empty() {
            BuildError::Empty
        } else {
            BuildError::Limit
        });
    }
    let s = geometry::surface(&chosen, st.depth, |_, _| 1.);
    if s.anchors.is_empty() {
        return Err(BuildError::Empty);
    }
    if s.anchors.len() > allowance || s.anchors.len() > MAX_CAP_VERTICES {
        return Err(BuildError::Limit);
    }
    Ok(s)
}
fn apply_targets(
    s: &mut Surface,
    source: &Source,
    marks: &dyn ConfirmedObjectFrostRead,
    immediate: bool,
    has_marks: bool,
) -> (bool,bool,bool,bool) {
    // Second value is purely an optical consumer witness. The existing
    // animation/coverage actions, including incomplete-read behavior, are
    // unchanged and the additional bit is accumulated in this same loop.
    let mut animating = false;
    let mut targets_clear = !s.anchors.is_empty();
    let mut shown_changed = false;
    let mut mask_changed = false;
    // The top/rim charts duplicate immutable physical points intentionally.
    // With actual marks, reuse the exact same confirmed read at that point
    // for the duration of this call only. Unmarked objects avoid a map entirely.
    let mut samples = has_marks.then(HashMap::<[u32; 3], f32>::new);
    let mut sample = |point: Vec3| -> Option<f32> {
        let Some(samples) = &mut samples else { return marks.coverage_at(&source.site(point)); };
        let key = point.to_array().map(f32::to_bits);
        if let Some(&v) = samples.get(&key) { return Some(v); }
        let v = marks.coverage_at(&source.site(point))?;
        samples.insert(key, v);
        Some(v)
    };
    for a in &mut s.anchors {
        let full = a.base + a.direction * a.depth;
        let Some(a0) = sample(a.base) else {
            return (false,false,shown_changed,mask_changed);
        };
        let Some(a1) = (if full == a.base { Some(a0) } else { sample(full) }) else {
            return (false,false,shown_changed,mask_changed);
        };
        a.target = a0.min(a1);
        if immediate {
            let was_covering = a.covering();
            shown_changed |= a.shown != a.target;
            a.shown = a.target;
            mask_changed |= was_covering != a.covering();
        }
        animating |= a.shown != a.target;
        targets_clear &= a.target == 0.;
    }
    (animating,targets_clear,shown_changed,mask_changed)
}
fn bounds(s: &Surface) -> Aabb {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for a in &s.anchors {
        let full = a.base + a.direction * a.depth;
        lo = lo.min(a.base).min(full);
        hi = hi.max(a.base).max(full);
    }
    Aabb::from_min_max(lo - Vec3::splat(0.01), hi + Vec3::splat(0.01))
}
fn visibility(s: &Surface) -> Visibility {
    if s.anchors.iter().all(|a| a.shown <= 0.0001) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    }
}
fn publish_geometry(world: &mut World, cap: &mut Cap, topology_changed: bool, mask_changed: bool) {
    let mut update_triangles = false;
    if let Some(mut mesh) = world.resource_mut::<Assets<Mesh>>().get_mut(&cap.mesh) {
        if topology_changed || !geometry::update_animated_mesh(&mut mesh, &cap.surface.anchors) {
            let visible = cap.surface.visible_indices();
            cap.visible_triangles = visible.len() / 3;
            *mesh = geometry::mesh_from_anchors(&cap.surface.anchors, &visible);
            update_triangles = true;
        } else if mask_changed {
            let visible = cap.surface.visible_indices();
            cap.visible_triangles = visible.len() / 3;
            mesh.insert_indices(Indices::U32(visible.into_owned()));
            update_triangles = true;
        }
    }
    if world.get_entity(cap.entity).is_ok() {
        let mut entity = world.entity_mut(cap.entity);
        // Full-thickness conservative bounds stay unchanged during ordinary
        // melt; triangle-range metadata follows the actual render buffer.
        if topology_changed { entity.insert(bounds(&cap.surface)); }
        if update_triangles { entity.insert(TreeSurface::Caps(vec![(cap.visible_triangles, None)])); }
        set_component_if_changed(&mut entity, visibility(&cap.surface));
    }
}
impl GlobalVegetationCaps {
    pub fn entity(&self, id: DecorId) -> Option<Entity> {
        self.caps.get(&id).map(|c| c.entity)
    }
    /// Read-only current E255 original-foliage eligibility. No secondary
    /// mark, coverage, geometry or vertex scan. An explicitly completed
    /// empty source differs from missing/pending cap geometry.
    pub(crate) fn original_foliage_clear(&self,world:&World,id:DecorId,scene:Entity,
        frame:LocalFrame,stamp:ObjectPresentationStamp)->bool {
        if self.revision!=Some(stamp)||self.replacement_waiting.contains(&id)
            ||self.retry.get(&scene).is_some_and(|&n|n>self.frame_index){return false;}
        if self.empty.get(&id)==Some(&scene)&&!self.caps.contains_key(&id){
            return true; // actual derive completed with no cap, never absent-as-clear
        }
        let Some(cap)=self.caps.get(&id)else{return false;};
        let expected=VegetationFrostAttachment{id,source_scene:scene,produced_frame:frame};
        cap.source.scene==scene&&cap.targets_clear&&!cap.animating&&!cap.refresh&&!cap.refine_pending
            &&cap.applied==self.versions.get(&id).copied()
            &&world.get::<VegetationFrostAttachment>(cap.entity)==Some(&expected)
            &&world.get::<Mesh3d>(cap.entity).is_some_and(|m|m.0.id()==cap.mesh.id())
            &&world.get_resource::<Assets<Mesh>>().is_some_and(|meshes|meshes.get(&cap.mesh).is_some())
            &&world.get::<Visibility>(cap.entity)==Some(&Visibility::Hidden)
            &&world.get::<InheritedVisibility>(cap.entity).is_some_and(|v|!v.get())
    }
    pub fn clear(&mut self, world: &mut World) {
        let ids = self.caps.keys().copied().collect::<Vec<_>>();
        for id in ids {
            self.remove(world, id);
        }
        self.empty.clear();
        self.replacement_waiting.clear();
        self.retry.clear();
        self.revision = None;
        self.mark_cache.clear();
        self.versions.clear();
    }
    fn remove(&mut self, world: &mut World, id: DecorId) {
        if let Some(c) = self.caps.remove(&id) {
            if world.get_entity(c.entity).is_ok() {
                world.despawn(c.entity);
            }
            if let Some(mut meshes) = world.get_resource_mut::<Assets<Mesh>>() {
                meshes.remove(c.mesh.id());
            }
        }
    }
    /// On atomic checkpoint replacement call this even if its revision is
    /// equal; next synchronized pass resamples the same confirmed authority.
    pub fn invalidate_marks(&mut self) {
        self.revision = None;
        for cap in self.caps.values_mut() {
            cap.refresh = true;
        }
    }
    /// Call after source LOD readiness and transform propagation (or before
    /// frame's next picker after explicitly synchronizing these transforms).
    pub fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        marks: &dyn ConfirmedObjectFrostRead,
        observer_body: DVec3,
        dt_s: f32,
        material: &Handle<StandardMaterial>,
    ) -> CapStats {
        let mut stats = CapStats::default();
        let Some(stamp) = marks.presentation_stamp() else {
            self.clear(world);
            return stats;
        };
        if self.revision.is_some_and(|previous| stamp.replaces(previous)) {
            self.clear(world);
        }
        if self.revision != Some(stamp) {
            if !crate::global_object_frost::presentation_cache::update_rows(
                marks, self.revision, stamp, &mut self.mark_cache, &mut self.versions,
                |id|matches!(id, DecorId::Vegetation(_)), |m|(m.point_m,m.radius_m),
            ) {
                self.clear(world);
                return stats;
            }
            self.revision = Some(stamp);
        }
        stats.authority_available = true;
        self.frame_index = self.frame_index.saturating_add(1);
        if !observer_body.is_finite()
            || !dt_s.is_finite()
            || dt_s < 0.
            || !world.contains_resource::<Assets<Mesh>>()
        {
            self.clear(world);
            return stats;
        }
        let Ok(mut current) = sources(world, observer_body) else {
            self.clear(world);
            return stats;
        };
        let wanted = current
            .iter()
            .map(|s| (s.id, s.scene))
            .collect::<BTreeMap<_, _>>();
        let stale = self
            .caps
            .iter()
            .filter(|(id, c)| {
                wanted.get(id) != Some(&c.source.scene) || world.get_entity(c.entity).is_err()
            })
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        self.replacement_waiting.retain(|id| wanted.contains_key(id));
        for id in stale {
            if wanted.contains_key(&id) {
                self.replacement_waiting.insert(id);
            }
            // Never retain an old cap against a different active source LOD.
            self.remove(world, id);
            stats.removed += 1;
        }
        self.empty.retain(|id, scene| wanted.get(id) == Some(scene));
        self.retry
            .retain(|scene, _| world.get_entity(*scene).is_ok());
        // Promote just the nearest retry-eligible replacement. Its maximum
        // cost is half the build budget; the other candidates keep distance
        // order and fresh nearby arrivals cannot lose the entire budget.
        if let Some(i) = current.iter().position(|s| {
            self.replacement_waiting.contains(&s.id)
                && !self.retry.get(&s.scene).is_some_and(|&n| n > self.frame_index)
        }) {
            current[..=i].rotate_right(1);
        }
        let mut vertices = self
            .caps
            .values()
            .map(|c| c.surface.anchors.len())
            .sum::<usize>();
        let mut build_work = 0;
        let mut update_work = 0;
        self.elapsed += dt_s.min(0.1);
        let step = self.elapsed >= RATE;
        let dt = self.elapsed;
        if step {
            self.elapsed = 0.;
        }
        for source in current {
            let id = source.id;
            let version = self.versions.get(&id).copied();
            let mark_slice = self.mark_cache.get(&id).map_or(&[][..], Vec::as_slice);
            if let Some(cap) = self.caps.get_mut(&id) {
                // Mesh coordinates are object-aligned metres, no rebuilding on
                // pure origin changes; update exact current world provenance.
                let transform = source.transform(frame);
                {
                    let mut e=world.entity_mut(cap.entity);
                    set_component_if_changed(&mut e,transform);
                    set_component_if_changed(&mut e,GlobalTransform::from(transform));
                    set_component_if_changed(&mut e,VegetationFrostAttachment {
                        id,
                        source_scene: source.scene,
                        produced_frame: frame,
                    });
                }
                let dirty = cap.refresh || cap.applied != version;
                let allowance = MAX_VERTICES
                    .saturating_sub(vertices)
                    .min(MAX_CAP_VERTICES.saturating_sub(cap.surface.anchors.len()))
                    .min(
                        FRAME_ANIMATION_VERTICES
                            .saturating_sub(update_work + cap.surface.anchors.len()),
                    );
                // A mark may have arrived when there was no spare geometry
                // budget. Keep it pending independently of the applied mark
                // cache; do not retry against a full per-cap/global budget.
                let retry_refine = cap.refine_pending && allowance > 0;
                if (dirty || retry_refine || (step && cap.animating))
                    && update_work + cap.surface.anchors.len() <= FRAME_ANIMATION_VERTICES
                {
                    let mut topology_changed = false;
                    let mut shown_changed = false;
                    let mut mask_changed = false;
                    if dirty || retry_refine {
                        let (added, pending) = cap.surface.refine_progress(mark_slice, allowance);
                        topology_changed = added > 0;
                        vertices += added;
                        cap.refine_pending = pending;
                        let (animating,targets_clear,changed,mask)=apply_targets(&mut cap.surface, &source, marks, cap.refresh, !mark_slice.is_empty());
                        shown_changed |= changed;
                        mask_changed |= mask;
                        cap.animating=animating;
                        cap.targets_clear=targets_clear;
                        if dirty {
                            cap.refresh = false;
                            cap.applied = version;
                        }
                    }
                    if step && cap.animating {
                        let amount = dt / THAW_SECONDS;
                        cap.animating = false;
                        for a in &mut cap.surface.anchors {
                            let old = a.shown;
                            let was_covering = a.covering();
                            a.shown += (a.target - a.shown).clamp(-amount, amount);
                            if (a.target - a.shown).abs() < 0.0001 {
                                a.shown = a.target;
                            }
                            cap.animating |= a.shown != a.target;
                            shown_changed |= old != a.shown;
                            mask_changed |= was_covering != a.covering();
                        }
                    }
                    update_work += cap.surface.anchors.len();
                    if topology_changed || shown_changed {
                        publish_geometry(world, cap, topology_changed, mask_changed);
                        stats.updated += 1;
                    }
                } else if dirty || cap.animating || cap.refine_pending {
                    stats.deferred += 1;
                }
                continue;
            }
            if self.empty.contains_key(&id) {
                continue;
            }
            if self
                .retry
                .get(&source.scene)
                .is_some_and(|&n| n > self.frame_index)
            {
                stats.deferred += 1;
                continue;
            }
            let cost = LOD_WORK[source.level()];
            if build_work + cost > FRAME_BUILD_WORK || vertices + 15 > MAX_VERTICES {
                stats.deferred += 1;
                continue;
            }
            // Every attempted asset consumes its LOD cost, even if pending.
            build_work += cost;
            let mut s = match derive(world, &source, frame, MAX_VERTICES - vertices) {
                Ok(s) => s,
                Err(BuildError::Empty) => {
                    self.empty.insert(id, source.scene);
                    self.replacement_waiting.remove(&id);
                    continue;
                }
                Err(error) => {
                    let delay = if error == BuildError::Pending { 3 } else { 30 };
                    self.retry
                        .insert(source.scene, self.frame_index.saturating_add(delay));
                    stats.deferred += 1;
                    continue;
                }
            };
            let allowance = MAX_VERTICES
                .saturating_sub(vertices + s.anchors.len())
                .min(MAX_CAP_VERTICES.saturating_sub(s.anchors.len()));
            let (_, refine_pending) = s.refine_progress(mark_slice, allowance);
            let (_,targets_clear,_,_)=apply_targets(&mut s, &source, marks, true, !mark_slice.is_empty());
            vertices += s.anchors.len();
            let visible = s.visible_indices();
            let visible_triangles = visible.len() / 3;
            let mesh = world
                .resource_mut::<Assets<Mesh>>()
                .add(geometry::mesh_from_anchors(&s.anchors, &visible));
            let tr = source.transform(frame);
            let entity = world
                .spawn((
                    Name::new("E245 global vegetation snow cap"),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    tr,
                    GlobalTransform::from(tr),
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                    bounds(&s),
                    NotShadowCaster,
                    VegetationFrostAttachment {
                        id,
                        source_scene: source.scene,
                        produced_frame: frame,
                    },
                    TreeSurface::Caps(vec![(visible_triangles, None)]),
                ))
                .id();
            // Same shared picker and conservative cap AABB; owner=None
            // preserves this entity's global token (not a local tree u64).
            if let Ok(Some(tag)) =
                frost_contact_tag(world, entity, SnowCoverageMode::ShaderVertexAlpha)
            {
                world.entity_mut(entity).insert((tag, visibility(&s)));
                self.caps.insert(
                    id,
                    Cap {
                        source,
                        entity,
                        mesh,
                        surface: s,
                        visible_triangles,
                        applied: version,
                        animating: false,
                        refresh: false,
                        refine_pending,
                        targets_clear,
                    },
                );
                self.replacement_waiting.remove(&id);
                stats.built += 1;
            } else {
                world.despawn(entity);
                world.resource_mut::<Assets<Mesh>>().remove(mesh.id());
                vertices -= s.anchors.len();
                stats.deferred += 1;
            }
        }
        stats.resident = self.caps.len();
        stats.vertices = vertices;
        stats.replacement_pending = self.replacement_waiting.len();
        stats.refinement_pending = self.caps.values().filter(|c| c.refine_pending).count();
        stats
    }
}

#[cfg(test)]
mod performance_tests {
    use super::*;
    use std::cell::Cell;

    struct CountingReader(Cell<usize>);
    impl ConfirmedObjectFrostRead for CountingReader {
        fn revision(&self) -> u64 { 1 }
        fn scalar_at(&self, site: &ObjectFrostSite) -> Option<u8> {
            self.coverage_at(site).map(|v| (v * 255.).round() as u8)
        }
        fn coverage_at(&self, site: &ObjectFrostSite) -> Option<f32> {
            self.0.set(self.0.get() + 1);
            Some(site.object_point_m.x.clamp(0., 1.))
        }
    }

    #[test]
    fn same_confirmed_sample_is_reused_across_cap_rim_charts() {
        let source = Source {
            id: DecorId::Vegetation(crate::layout::VegetationId(1)),
            scene: Entity::PLACEHOLDER,
            root: Entity::PLACEHOLDER,
            lod: DecorLod::Lod0,
            pose: DecorBodyPose { origin: DVec3::ZERO, x: DVec3::X, y: DVec3::Y, z: DVec3::Z, scale: Vec3::ONE },
        };
        let face = Face::new([Vec3::ZERO, Vec3::Z, Vec3::X]).unwrap();
        let mut plain = geometry::surface(&[face], 0.06, |_, _| 1.);
        let mut cached = geometry::surface(&[face], 0.06, |_, _| 1.);
        assert_eq!(plain.anchors.len(), 15);
        let uncached = CountingReader(Cell::new(0));
        let shared = CountingReader(Cell::new(0));
        assert_eq!(apply_targets(&mut plain, &source, &uncached, true, false),
            apply_targets(&mut cached, &source, &shared, true, true));
        assert_eq!(uncached.0.get(), 24); // 9 full-depth + 6 zero-depth anchors
        assert_eq!(shared.0.get(), 6); // three physical base + three full-depth points
        assert_eq!(plain.indices, cached.indices);
        for (a,b) in plain.anchors.iter().zip(&cached.anchors) {
            assert_eq!(a.target, b.target);
            assert_eq!(a.position(), b.position());
            assert_eq!(a.rgba(), b.rgba());
        }
    }
}
