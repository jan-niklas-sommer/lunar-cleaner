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
    asset::AssetId,
    camera::primitives::Aabb,
    light::NotShadowCaster,
    math::{Affine3A, DVec3},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use geometry::{Face, Surface};
use std::{borrow::Cow, collections::{BTreeMap, BTreeSet, HashMap}};

const MAX_CAPS: usize = 512;
const MAX_SCENES: usize = 4096;
const MAX_SOURCE_NODES: usize = 8192;
const MAX_SOURCE_VERTICES: usize = 262_144;
const MAX_SOURCE_INDICES: usize = 786_432;
const MAX_VERTICES: usize = 900_000;
const MAX_CAP_VERTICES: usize = 80_000;
const FRAME_BUILD_WORK: usize = 16;
// Only unscaled source exposure is retained. The bound includes exact original
// extraction-input snapshots, retained face-vector capacities and key rows.
// A source exceeding a bound still runs unchanged, without caching.
const MAX_EXPOSURE_CACHE_ENTRIES: usize = 64;
const MAX_EXPOSURE_CACHE_FACES: usize = 240_000;
const MAX_EXPOSURE_CACHE_PRIMITIVES: usize = 4096;
const MAX_EXPOSURE_CACHE_WORDS: usize = 4_000_000;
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
    source_bounds: Aabb,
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
    exposure_cache: ExposureCache,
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
    pub source_cache_hits: usize,
    pub source_cache_misses: usize,
    pub source_cache_bypassed: usize,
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
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _source_span = bevy::log::info_span!("forest_vegetation_cap_sources").entered();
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
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct ExposurePrimitive {
    mesh: AssetId<Mesh>,
    relative: [u32; 12],
}
impl ExposurePrimitive {
    fn new(mesh: AssetId<Mesh>, relative: Affine3A) -> Self {
        Self { mesh, relative: relative.to_cols_array().map(f32::to_bits) }
    }
}
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct ExposureKey {
    // The full authored style, before the per-instance allowance restricts
    // top-K. Root scale is deliberately not included: extraction and the
    // height field are in unscaled plant space, exactly as before.
    lod: usize,
    tree: bool,
    grid: u32,
    cap: usize,
    depth: u32,
    primitives: Vec<ExposurePrimitive>,
}
impl ExposureKey {
    fn new(lod: usize, style: geometry::SnowStyle, primitives: Vec<ExposurePrimitive>) -> Self {
        Self { lod, tree: style.tree, grid: style.grid.to_bits(), cap: style.cap,
            depth: style.depth.to_bits(), primitives }
    }
}
// Exact inputs to geometry::extract, not an asset event or probabilistic
// digest. An in-place Mesh modification can occur before AssetEvent delivery.
// Compare current bytes at every reuse, including float signed zero/NaN bits.
// UVs, colors, normals and material are not read by geometry::extract.
enum MeshSnapshot {
    Empty, // non-triangle or unsupported/missing position format contributes none
    Triangles { positions: Box<[[u32;3]]>, indices: IndexSnapshot },
}
enum IndexSnapshot { Implicit, U16(Box<[u16]>), U32(Box<[u32]>) }
impl MeshSnapshot {
    fn positions(mesh: &Mesh) -> Option<&[[f32;3]]> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList { return None; }
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(p)) => Some(p),
            _ => None,
        }
    }
    // Conservative 32-bit-word count even for u16 indices. Boxed slices have
    // exact lengths; no hidden Vec spare capacity for source input payloads.
    fn words(mesh: &Mesh) -> usize {
        Self::positions(mesh).map_or(0, |p| p.len().saturating_mul(3)
            .saturating_add(mesh.indices().map_or(0, Indices::len)))
    }
    fn capture(mesh: &Mesh) -> Self {
        let Some(p) = Self::positions(mesh) else { return Self::Empty; };
        let positions = p.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>().into_boxed_slice();
        let indices = match mesh.indices() {
            None => IndexSnapshot::Implicit,
            Some(Indices::U16(i)) => IndexSnapshot::U16(i.clone().into_boxed_slice()),
            Some(Indices::U32(i)) => IndexSnapshot::U32(i.clone().into_boxed_slice()),
        };
        Self::Triangles { positions, indices }
    }
    fn matches(&self, mesh: &Mesh) -> bool {
        match (self, Self::positions(mesh)) {
            (Self::Empty, None) => true,
            (Self::Triangles { positions, indices }, Some(current)) => {
                positions.len() == current.len() && positions.iter().zip(current)
                    .all(|(a,b)| *a == b.map(f32::to_bits))
                    && match (indices, mesh.indices()) {
                        (IndexSnapshot::Implicit, None) => true,
                        (IndexSnapshot::U16(a), Some(Indices::U16(b))) => a.as_ref() == b.as_slice(),
                        (IndexSnapshot::U32(a), Some(Indices::U32(b))) => a.as_ref() == b.as_slice(),
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}
struct ExposureEntry {
    faces: Vec<(Face, f32)>,
    meshes: Box<[MeshSnapshot]>,
    words: usize,
    last_used: u64,
}
struct ExposureCache {
    entries: HashMap<ExposureKey, ExposureEntry>,
    retained_faces: usize,
    retained_primitives: usize,
    retained_words: usize,
    max_faces: usize,
    clock: u64,
    hits: usize,
    misses: usize,
    bypassed: usize,
}
impl Default for ExposureCache {
    fn default() -> Self {
        Self::new(MAX_EXPOSURE_CACHE_FACES)
    }
}
impl ExposureCache {
    fn new(max_faces: usize) -> Self {
        Self { entries: HashMap::new(), retained_faces: 0, retained_primitives: 0,
            retained_words: 0, max_faces, clock: 0, hits: 0, misses: 0, bypassed: 0 }
    }
    fn begin_sync(&mut self) {
        self.hits = 0;
        self.misses = 0;
        self.bypassed = 0;
    }
    fn remove(&mut self, key: &ExposureKey) {
        if let Some((key, entry)) = self.entries.remove_entry(key) {
            self.retained_faces -= entry.faces.capacity();
            self.retained_primitives -= key.primitives.capacity();
            self.retained_words -= entry.words;
        }
    }
    fn read<'a>(&'a mut self, key: ExposureKey, inputs: &[(&Mesh, Affine3A)],
        build: impl FnOnce() -> Vec<(Face, f32)>) -> Cow<'a, [(Face, f32)]> {
        self.clock = self.clock.saturating_add(1);
        let exact = self.entries.get(&key).is_some_and(|entry| {
            entry.meshes.len() == inputs.len() && entry.meshes.iter().zip(inputs)
                .all(|(snapshot, (mesh, _))| snapshot.matches(mesh))
        });
        if exact {
            self.hits += 1;
            let entry = self.entries.get_mut(&key).expect("validated exposure key");
            entry.last_used = self.clock;
            return Cow::Borrowed(&entry.faces);
        }
        // Same handle, new source bytes: invalidate first, never return stale
        // geometry. Current immutable mesh borrows remain valid for this call.
        self.remove(&key);
        self.misses += 1;
        let exposed = build();
        let faces = exposed.capacity();
        let primitives = key.primitives.capacity();
        let words = inputs.iter().fold(0usize, |n,(mesh,_)| n.saturating_add(MeshSnapshot::words(mesh)));
        if faces > self.max_faces || primitives > MAX_EXPOSURE_CACHE_PRIMITIVES
            || words > MAX_EXPOSURE_CACHE_WORDS {
            self.bypassed += 1;
            return Cow::Owned(exposed);
        }
        // LRU is bounded by 64 rows and only traversed on a cache miss. Cache
        // eviction can affect cost, never order or geometry of source faces.
        while self.entries.len() >= MAX_EXPOSURE_CACHE_ENTRIES
            || faces > self.max_faces.saturating_sub(self.retained_faces)
            || primitives > MAX_EXPOSURE_CACHE_PRIMITIVES.saturating_sub(self.retained_primitives)
            || words > MAX_EXPOSURE_CACHE_WORDS.saturating_sub(self.retained_words) {
            let Some(victim) = self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
                .map(|(key,_)| key.clone()) else { break; };
            self.remove(&victim);
        }
        let meshes = inputs.iter().map(|(mesh,_)| MeshSnapshot::capture(mesh)).collect::<Vec<_>>().into_boxed_slice();
        self.retained_faces += faces;
        self.retained_primitives += primitives;
        self.retained_words += words;
        Cow::Borrowed(&self.entries.entry(key).or_insert(ExposureEntry {
            faces: exposed, meshes, words, last_used: self.clock,
        }).faces)
    }
}
fn derive(
    world: &World,
    source: &Source,
    frame: LocalFrame,
    allowance: usize,
    cache: &mut ExposureCache,
) -> Result<Surface, BuildError> {
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _derive_span = bevy::log::info_span!("forest_vegetation_cap_derive").entered();
    let path = world.get::<Name>(source.scene).ok_or(BuildError::Pending)?.as_str();
    let tree = path.contains("/trees/") || path.contains("/conifers/");
    let authored_style = geometry::style(path, tree, source.level());
    let mut st = authored_style;
    // The existing conservative 15 vertices/face allowance is applied before
    // the partial top-K face ranking instead of sorting then discarding rows.
    st.cap = st.cap.min(allowance.min(MAX_CAP_VERTICES) / 15);
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return Err(BuildError::Pending);
    };
    let mut nodes = vec![source.scene];
    let mut visited = BTreeSet::new();
    let mut primitives = Vec::new();
    let mut inputs = Vec::<(&Mesh, Affine3A)>::new();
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
        // Preserve the original hierarchy traversal order, including repeated
        // primitives. Collect only after the actual source/pose/asset proof.
        primitives.push(ExposurePrimitive::new(handle.0.id(), relative));
        inputs.push((mesh, relative));
        found = true;
    }
    if !found {
        return Err(BuildError::Pending);
    }
    let key = ExposureKey::new(source.level(), authored_style, primitives);
    // Cache only original source exposure. Always validate current Mesh
    // bytes and source pose; no asset notification or frost state is cached.
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let exposure_span = bevy::log::info_span!("forest_vegetation_cap_source_exposure").entered();
    let exposed = cache.read(key, &inputs, || {
        let mut faces = Vec::<Face>::new();
        for &(mesh, relative) in &inputs {
            geometry::extract(mesh, &relative, st, &mut faces);
        }
        geometry::exposed_faces(faces, st)
    });
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    drop(exposure_span);
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _instance_span = bevy::log::info_span!("forest_vegetation_cap_instance_surface").entered();
    // Stable object-oriented metre space; origin and planet frame no longer
    // influence drift, tessellation or mark radius. Same shared geometry.
    let at = GlobalTransform::from(Transform::from_scale(source.pose.scale));
    let chosen = geometry::choose_faces(exposed.as_ref(), &at, st);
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
    apply_targets_local(s,source,marks,immediate,has_marks,None,0)
}
fn apply_targets_local(
    s:&mut Surface,source:&Source,marks:&dyn ConfirmedObjectFrostRead,immediate:bool,has_marks:bool,
    local:Option<crate::global_object_frost::presentation_cache::LocalChange>,old_vertices:usize,
)->(bool,bool,bool,bool) {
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
    for (i,a) in s.anchors.iter_mut().enumerate() {
        let full = a.base + a.direction * a.depth;
        if !immediate && i<old_vertices && local.is_some_and(|c|!c.touches(a.base.min(full),a.base.max(full))) {
            animating |= a.shown!=a.target;
            targets_clear &= a.target==0.;
            continue;
        }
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
        if topology_changed { cap.source_bounds=bounds(&cap.surface); entity.insert(cap.source_bounds); }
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
            &&cap.applied==crate::global_object_frost::presentation_cache::native_rows(world,stamp)
                .as_ref().map_or(&self.versions,|v|&v.versions).get(&id).copied()
            &&world.get::<VegetationFrostAttachment>(cap.entity)==Some(&expected)
            &&world.get::<Mesh3d>(cap.entity).is_some_and(|m|m.0.id()==cap.mesh.id())
            &&world.get_resource::<Assets<Mesh>>().is_some_and(|meshes|meshes.get(&cap.mesh).is_some())
            &&world.get::<Visibility>(cap.entity)==Some(&Visibility::Hidden)
            &&world.get::<InheritedVisibility>(cap.entity).is_some_and(|v|!v.get())
    }
    pub fn clear(&mut self, world: &mut World) {
        self.exposure_cache = ExposureCache::default();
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
        #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
        let _sync_span = bevy::log::info_span!("forest_vegetation_cap_sync").entered();
        let mut stats = CapStats::default();
        let Some(stamp) = marks.presentation_stamp() else {
            self.clear(world);
            return stats;
        };
        if self.revision.is_some_and(|previous| stamp.replaces(previous)) {
            self.clear(world);
        }
        let indexed=crate::global_object_frost::presentation_cache::native_rows(world,stamp);
        if self.revision != Some(stamp) {
            if indexed.is_none() && !crate::global_object_frost::presentation_cache::update_rows(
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
        // Persist only content-validated original exposure. Stats are per-call,
        // and all per-instance marks, ownership and generated geometry stay live.
        self.exposure_cache.begin_sync();
        self.elapsed += dt_s.min(0.1);
        let step = self.elapsed >= RATE;
        let dt = self.elapsed;
        if step {
            self.elapsed = 0.;
        }
        for source in current {
            let id = source.id;
            let version = indexed.as_ref().map_or(&self.versions,|v|&v.versions).get(&id).copied();
            let mark_slice = indexed.as_ref().map_or(&self.mark_cache,|v|&v.vegetation).get(&id).map_or(&[][..], Vec::as_slice);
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
                let local=(!cap.refresh && cap.applied!=version).then(||
                    indexed.as_ref()?.changed_from(id,cap.applied)).flatten();
                // The authored cap refinement radius adds 7.5 cm beyond the physical
                // mark at a triangle edge. Include that ring (plus rounding padding).
                if !cap.refine_pending && local.is_some_and(|c|{
                    let b=cap.source_bounds;
                    let lo=Vec3::from(b.center-b.half_extents)-Vec3::splat(0.08);
                    let hi=Vec3::from(b.center+b.half_extents)+Vec3::splat(0.08);
                    !c.touches(lo,hi)
                }) {
                    cap.applied=version;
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
                        let old_vertices=cap.surface.anchors.len();
                        let (added, pending) = cap.surface.refine_progress(mark_slice, allowance);
                        topology_changed = added > 0;
                        vertices += added;
                        cap.refine_pending = pending;
                        let (animating,targets_clear,changed,mask)=apply_targets_local(&mut cap.surface,&source,marks,cap.refresh,!mark_slice.is_empty(),local,old_vertices);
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
            let mut s = match derive(world, &source, frame, MAX_VERTICES - vertices, &mut self.exposure_cache) {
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
            let source_bounds=bounds(&s);
            let entity = world
                .spawn((
                    Name::new("E245 global vegetation snow cap"),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    tr,
                    GlobalTransform::from(tr),
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                    source_bounds,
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
                        visible_triangles,source_bounds,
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
        stats.source_cache_hits = self.exposure_cache.hits;
        stats.source_cache_misses = self.exposure_cache.misses;
        stats.source_cache_bypassed = self.exposure_cache.bypassed;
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
    fn repeated_original_mesh_exposure_is_exact_and_cache_is_bounded() {
        use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
        let mut assets = Assets::<Mesh>::default();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![
                [0., 0.6, 0.], [0., 0.6, 0.4], [0.4, 0.6, 0.],
                [0.5, 0.65, 0.5], [0.5, 0.65, 0.9], [0.9, 0.65, 0.5],
            ]);
        let alternate = assets.add(mesh.clone());
        let handle = assets.add(mesh);
        let mesh = assets.get(&handle).unwrap();
        let style = geometry::style("forest/nature/trees/broadleaf_canopy_lod0.glb", true, 0);
        let relative = Affine3A::IDENTITY;
        let key = || ExposureKey::new(0, style, vec![ExposurePrimitive::new(handle.id(), relative)]);
        let uncached = || {
            let mut faces = Vec::new();
            geometry::extract(mesh, &relative, style, &mut faces);
            geometry::exposed_faces(faces, style)
        };
        let expected = uncached();
        assert_eq!(expected.len(), 2);
        let builds = Cell::new(0);
        let mut cache = ExposureCache::default();
        for scale in [0.8, 1.0, 1.25] {
            let result = cache.read(key(), &[(mesh, relative)], || { builds.set(builds.get() + 1); uncached() });
            assert_eq!(result.len(), expected.len());
            for ((a, da), (b, db)) in result.iter().zip(&expected) {
                assert_eq!(a.p.map(|p| p.to_array().map(f32::to_bits)), b.p.map(|p| p.to_array().map(f32::to_bits)));
                assert_eq!(a.normal.to_array().map(f32::to_bits), b.normal.to_array().map(f32::to_bits));
                assert_eq!(a.area.to_bits(), b.area.to_bits());
                assert_eq!(da.to_bits(), db.to_bits());
            }
            // Exactly the same post-cache per-instance scale/ranking and cap
            // geometry: do not accidentally reuse a differently scaled cap.
            let at = GlobalTransform::from(Transform::from_scale(Vec3::splat(scale)));
            let a = geometry::choose_faces(result.as_ref(), &at, style);
            let b = geometry::choose_faces(&expected, &at, style);
            let a = geometry::surface(&a, style.depth, |_, _| 1.);
            let b = geometry::surface(&b, style.depth, |_, _| 1.);
            assert!(!a.anchors.is_empty());
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.anchors.len(), b.anchors.len());
            for (a, b) in a.anchors.iter().zip(&b.anchors) {
                assert_eq!(a.position().map(f32::to_bits), b.position().map(f32::to_bits));
                assert_eq!(a.rgba().map(f32::to_bits), b.rgba().map(f32::to_bits));
            }
            let a = geometry::mesh_from_anchors(&a.anchors, &a.indices);
            let b = geometry::mesh_from_anchors(&b.anchors, &b.indices);
            for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0,
                Mesh::ATTRIBUTE_TANGENT, Mesh::ATTRIBUTE_COLOR] {
                assert_eq!(a.attribute(attribute), b.attribute(attribute));
            }
            assert!(a.indices().unwrap().iter().eq(b.indices().unwrap().iter()));
        }
        assert_eq!((builds.get(), cache.hits, cache.misses, cache.bypassed), (1, 2, 1, 0));
        // Exact full identity: source handle, relative affine bits, style/LOD,
        // and ordered primitive list all belong to the key.
        let moved = ExposureKey::new(0, style, vec![ExposurePrimitive::new(handle.id(), Affine3A::from_translation(Vec3::X))]);
        assert_ne!(key(), moved);
        let other_lod = ExposureKey::new(1, style, vec![ExposurePrimitive::new(handle.id(), relative)]);
        assert_ne!(key(), other_lod);
        assert_ne!(key(), ExposureKey::new(0, style, vec![ExposurePrimitive::new(alternate.id(), relative)]));
        let mut other_style = style;
        other_style.grid = style.grid.next_up();
        assert_ne!(key(), ExposureKey::new(0, other_style, vec![ExposurePrimitive::new(handle.id(), relative)]));
        let other = ExposurePrimitive::new(handle.id(), Affine3A::from_translation(Vec3::X));
        let first = ExposurePrimitive::new(handle.id(), relative);
        assert_ne!(ExposureKey::new(0, style, vec![first.clone(), other.clone()]), ExposureKey::new(0, style, vec![other, first]));
        let mut full = ExposureCache::new(1);
        assert!(matches!(full.read(key(), &[(mesh, relative)], uncached), Cow::Owned(_)));
        assert!(matches!(full.read(key(), &[(mesh, relative)], uncached), Cow::Owned(_)));
        assert_eq!((full.hits, full.misses, full.bypassed, full.retained_faces), (0, 2, 2, 0));
        let mut bounded = ExposureCache::default();
        for i in 0..=MAX_EXPOSURE_CACHE_ENTRIES {
            let key = ExposureKey::new(0, style, vec![ExposurePrimitive::new(handle.id(),
                Affine3A::from_translation(Vec3::X * i as f32))]);
            let result = bounded.read(key, &[(mesh, relative)], uncached);
            assert_eq!(result.len(), expected.len());
            assert!(matches!(result, Cow::Borrowed(_)));
        }
        assert_eq!(bounded.entries.len(), MAX_EXPOSURE_CACHE_ENTRIES);
        assert_eq!(bounded.bypassed, 0);
        assert!(!bounded.entries.contains_key(&key())); // least recently used evicted
        assert!(bounded.retained_words <= MAX_EXPOSURE_CACHE_WORDS);
        assert!(bounded.retained_primitives <= MAX_EXPOSURE_CACHE_PRIMITIVES);
        assert!(bounded.retained_faces <= MAX_EXPOSURE_CACHE_FACES);
    }
    #[test]
    fn cross_frame_source_mutation_never_reuses_stale_exposure() {
        use bevy::asset::RenderAssetUsages;
        let mut assets = Assets::<Mesh>::default();
        let handle = assets.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.,0.6,0.],[0.,0.6,0.4],[0.4,0.6,0.]])
            .with_inserted_indices(Indices::U16(vec![0,1,2])));
        let relative = Affine3A::IDENTITY;
        let style = geometry::style("forest/nature/trees/broadleaf_canopy_lod0.glb", true, 0);
        let key = || ExposureKey::new(0, style, vec![ExposurePrimitive::new(handle.id(), relative)]);
        let extract = |mesh: &Mesh| {
            let mut faces = Vec::new();
            geometry::extract(mesh,&relative,style,&mut faces);
            geometry::exposed_faces(faces,style)
        };
        let mut cache = ExposureCache::default();
        let read = |cache: &mut ExposureCache, assets: &Assets<Mesh>| {
            cache.begin_sync();
            let mesh = assets.get(&handle).unwrap();
            let expected = extract(mesh);
            let got = cache.read(key(), &[(mesh,relative)], || extract(mesh));
            assert_eq!(got.len(),expected.len());
            for ((a,da),(b,db)) in got.iter().zip(&expected) {
                assert_eq!(a.p.map(|p| p.to_array().map(f32::to_bits)),b.p.map(|p| p.to_array().map(f32::to_bits)));
                assert_eq!(a.normal.to_array().map(f32::to_bits),b.normal.to_array().map(f32::to_bits));
                assert_eq!(a.area.to_bits(),b.area.to_bits());
                assert_eq!(da.to_bits(),db.to_bits());
            }
        };
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(1,0));
        // Direct same-handle edit BEFORE any AssetEvent can be delivered.
        assets.get_mut(&handle).unwrap().insert_attribute(Mesh::ATTRIBUTE_POSITION,
            vec![[0.,0.7,0.],[0.,0.7,0.4],[0.4,0.7,0.]]);
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        // Unused attributes have no effect on the actual extraction inputs.
        assets.get_mut(&handle).unwrap().insert_attribute(Mesh::ATTRIBUTE_NORMAL,vec![[0.,1.,0.];3]);
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(1,0));
        assets.get_mut(&handle).unwrap().insert_indices(Indices::U16(vec![0,2,1]));
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        assets.get_mut(&handle).unwrap().insert_indices(Indices::U32(vec![0,1,2]));
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        assets.get_mut(&handle).unwrap().remove_indices();
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(1,0));
        assets.get_mut(&handle).unwrap().remove_attribute(Mesh::ATTRIBUTE_POSITION);
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(0,1));
        read(&mut cache,&assets); assert_eq!((cache.hits,cache.misses),(1,0));
        assert_eq!(cache.entries.len(),1);
        assert_eq!(cache.retained_words,0);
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
