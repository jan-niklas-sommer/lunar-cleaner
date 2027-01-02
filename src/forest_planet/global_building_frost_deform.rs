//! E245 authored building coating presentation. Existing GlobalObjectMarks is
//! the only authority; all state here is disposable immutable-source/animation
//! cache. The paired base GLB and shared source meshes are never modified.
use crate::{
    global_decor_render::DecorBodyPose,
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::DecorId,
    global_frost_scene::cosmetics,
    global_object_frost::{
        ActiveObjectGeometry, ConfirmedObjectFrostRead, DeformedObjectMesh, DeformedObjectRestMap,
        ObjectFrostSite, ObjectMarkEntry, ObjectPresentationStamp, ObjectSurface, ObjectVisualRead, ObjectWetChange,
        active_geometry, object_site_at_mesh_point, revoke_building_frost_contacts,
    },
    preview_scene_contact::{SceneContactTag, ContactGeometryEpoch, PublishedContactBounds},
    preview_streaming_mesh::LocalFrame,
};
use bevy::{
    asset::{AssetId,RenderAssetUsages},
    camera::primitives::Aabb,
    math::{Affine3A,DVec3},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[path = "ice_shell/mod.rs"]
mod ice_shell;
// Test the actual shared canonical coverage function, not a local imitation.
#[cfg(test)]
#[path = "object_frost_marks.rs"]
mod clear_core_reference;

const MAX_SOURCES: usize = 2048;
const MAX_VERTICES: usize = 40_000;
const MAX_TRIANGLES: usize = 80_000;
const MAX_TOTAL_VERTICES: usize = 500_000;
const MAX_FRAME_VERTICES: usize = 160_000;
const MAX_BASE_TRIANGLES: usize = 250_000;
const MAX_BIN_REFERENCES: usize = 1_000_000;
const CELL: f32 = 0.25;
const DETAIL_M: f32 = 0.10;
const THAW_SECONDS: f32 = 0.34;
const CLEAR: f32 = 0.0001;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Roof,
    Icicle,
    /// Small original Frost_* pieces, e.g. sill snow and window ice.
    /// Their local Y=0 is the plane of the support in the GLB.
    Deposit,
}
#[derive(Clone, Copy)]
struct Vertex {
    p: Vec3,
    n: Vec3,
    uv: Vec2,
    tangent: Vec4,
    site: ObjectFrostSite,
    support_y: f32,
    shown: f32,
    target: f32,
}
impl Vertex {
    fn midpoint(self, b: Self) -> Self {
        let a = self;
        Self {
            p: (a.p + b.p) * 0.5,
            n: (a.n + b.n).normalize_or_zero(),
            uv: (a.uv + b.uv) * 0.5,
            tangent: (a.tangent.truncate() + b.tangent.truncate())
                .normalize_or_zero()
                .extend(a.tangent.w),
            site: ObjectFrostSite {
                model_point: (a.site.model_point + b.site.model_point) * 0.5,
                object_point_m: (a.site.object_point_m + b.site.object_point_m) * 0.5,
                body_point: (a.site.body_point + b.site.body_point) * 0.5,
                ..a.site
            },
            support_y: 0.,
            shown: (a.shown + b.shown) * 0.5,
            target: 1.,
        }
    }
}
struct Support {
    // Read-only provenance for optional local water drops. The original
    // support height calculation and all published deformation stay intact.
    base: Entity,
    sources: Vec<(Entity,AssetId<Mesh>)>,
    witnesses: Vec<(u16,u32)>,
    triangles: Vec<[Vec3; 3]>,
    bins: BTreeMap<(i32, i32), Vec<usize>>,
    ylo: f32,
    yhi: f32,
}
fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}
fn triangle_y(t: [Vec3; 3], p: Vec2) -> Option<f32> {
    let a = t[0].xz();
    let b = t[1].xz();
    let c = t[2].xz();
    let v = b - a;
    let w = c - a;
    let q = p - a;
    let d = v.perp_dot(w);
    if d.abs() < 1e-9 {
        return None;
    }
    let i = q.perp_dot(w) / d;
    let j = v.perp_dot(q) / d;
    (i >= -1e-5 && j >= -1e-5 && i + j <= 1. + 1e-5)
        .then_some(t[0].y + (t[1].y - t[0].y) * i + (t[2].y - t[0].y) * j)
}
impl Support {
    fn height(&self, p: Vec3) -> Option<f32> {
        self.bins
            .get(&cell(p.xz()))?
            .iter()
            .filter_map(|&i| triangle_y(self.triangles[i], p.xz()))
            .filter(|&y| y >= self.ylo && y <= self.yhi)
            .max_by(f32::total_cmp)
    }
}
struct Source {
    id: DecorId,
    root: Entity,
    scene: Entity,
    geometry: ActiveObjectGeometry,
    original: Handle<Mesh>,
    original_tag: Option<SceneContactTag>,
    original_visibility: Option<Visibility>,
    original_aabb: Option<Aabb>,
    fresh: bool,
    owned: Option<Handle<Mesh>>,
    kind: Kind,
    label: String,
    mesh_to_plane: Affine3A,
    root_to_plane: Affine3A,
    plane_to_mesh: Affine3A,
    /// Original source shape and site coordinates; refinements interpolate
    /// these immutable fields only, never a previously deformed position.
    vertices: Vec<Vertex>,
    // Immutable union of original object-space sites. Every conforming
    // midpoint lies inside it, so it remains exact for the source lifetime.
    site_bounds: MarkBox,
    tris: Vec<[u32; 3]>,
    // Lazily rebuilt only after topology changes, never for undeformed meshes.
    rest_face_normals: Vec<Vec3>,
    support: Option<Support>,
    authored_fallback_vertices: usize,
    paired_vertices: usize,
    applied_version: Option<ObjectPresentationStamp>,
    animating: bool,
    hidden_by_us: bool,
    bounds_generation:u64,
    refinement_settled:bool,
}
#[derive(Resource, Default)]
pub struct GlobalBuildingFrostDeform {
    coatings: ice_shell::Coatings,
    sources: BTreeMap<Entity, Source>,
    ignored: BTreeSet<Entity>,
    mark_revision: Option<ObjectPresentationStamp>,
    mark_cache: BTreeMap<DecorId, Vec<ObjectMarkEntry>>,
    versions: crate::global_object_frost::presentation_cache::Versions,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct BuildingDeformStats {
    pub authority_available: bool,
    pub known: usize,
    pub roofs: usize,
    pub icicles: usize,
    pub owned_meshes: usize,
    pub registered: usize,
    pub unsupported: usize,
    pub updated: usize,
    pub deferred: usize,
    pub vertices: usize,
    pub paired_support_vertices: usize,
    pub authored_datum_vertices: usize,
    pub removed_triangles: usize,
    pub refined_vertices: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PrepareError {
    Unsupported,
    Pending,
    Limit,
}

fn positions(mesh: &Mesh) -> Option<&[[f32; 3]]> {
    match mesh.attribute(Mesh::ATTRIBUTE_POSITION)? {
        VertexAttributeValues::Float32x3(v) => Some(v),
        _ => None,
    }
}
fn triangles(mesh: &Mesh, n: usize) -> Option<Vec<[u32; 3]>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let idx: Vec<usize> = mesh
        .indices()
        .map_or_else(|| (0..n).collect(), |v| v.iter().collect());
    if idx.len() % 3 != 0 || idx.iter().any(|&i| i >= n) {
        return None;
    }
    Some(
        idx.chunks_exact(3)
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .collect(),
    )
}
fn visible_node(w: &World, e: Entity) -> bool {
    w.get_entity(e).is_ok()
        && !w
            .get::<Visibility>(e)
            .is_some_and(|v| *v == Visibility::Hidden)
}
fn authored_node(w: &World, mesh: Entity, scene: Entity) -> Option<(Entity, Kind, String)> {
    let mut node = mesh;
    for _ in 0..64 {
        if node == scene {
            return None;
        }
        if let Some(name) = w.get::<Name>(node).map(Name::as_str) {
            let kind = if name.starts_with("Eiszapfen_") {
                Some(Kind::Icicle)
            } else if name.starts_with("Frost_")
                && (name.contains("Dach") || name.contains("First"))
            {
                Some(Kind::Roof)
            } else if cosmetics::authored_chimney(w, scene, node, mesh, name) {
                // The four real authored chimney-rim snow pieces have the
                // same normal-shrink datum. Keep the existing paired base
                // support/extent/vertex checks, not a second fake melt mesh.
                Some(Kind::Roof)
            } else if ice_shell::authored_deposit(w, mesh, name) {
                Some(Kind::Deposit)
            } else {
                None
            };
            if let Some(kind) = kind {
                return Some((node, kind, name.to_owned()));
            }
        }
        node = w.get::<ChildOf>(node)?.parent();
    }
    None
}
// Stable authored model coordinates. A floating-origin change never enters
// this relative hierarchy product, unlike inverting f32 GlobalTransforms.
fn relative_transform(w: &World, mut e: Entity, ancestor: Entity) -> Option<Affine3A> {
    let mut result = Affine3A::IDENTITY;
    for _ in 0..64 {
        if e == ancestor {
            return Some(result);
        }
        result = w.get::<Transform>(e)?.compute_affine() * result;
        e = w.get::<ChildOf>(e)?.parent();
    }
    None
}
/// Reproduce the per-vertex cross-check against the already validated,
/// immutable current render transform. The caller has performed the complete
/// shared active-geometry/pose/hierarchy validation once for this mesh.
fn checked_rest_site(
    witness: ObjectFrostSite, pose: DecorBodyPose, frame: LocalFrame,
    global: &GlobalTransform, root_from_mesh: Affine3A, pos: Vec3,
) -> Result<ObjectFrostSite, PrepareError> {
    let read_local = global.transform_point(pos);
    let read_body = frame.local_to_body(read_local.as_dvec3());
    let d = read_body - pose.origin;
    let read_model = DVec3::new(d.dot(pose.x), d.dot(pose.y), d.dot(pose.z)) / pose.scale.as_dvec3();
    if !read_local.is_finite() || !read_body.is_finite() || !read_model.is_finite() {
        return Err(PrepareError::Pending);
    }
    let model_point = root_from_mesh.transform_point3(pos).as_dvec3();
    let metre = model_point * pose.scale.as_dvec3();
    let body_point = pose.origin + pose.x * metre.x + pose.y * metre.y + pose.z * metre.z;
    if !model_point.is_finite() || !body_point.is_finite() || !metre.as_vec3().is_finite()
        || body_point.distance(read_body) > 0.001 {
        return Err(PrepareError::Pending);
    }
    Ok(ObjectFrostSite { model_point, object_point_m: metre.as_vec3(), body_point, ..witness })
}

fn prepare(
    w: &World,
    d: &GlobalDecorRuntime,
    frame: LocalFrame,
    read: &ObjectVisualRead,
) -> Result<Source, PrepareError> {
    let g = active_geometry(w, read.geometry.mesh).map_err(|_| PrepareError::Pending)?;
    if g != read.geometry || g.surface != ObjectSurface::BuildingShell {
        return Err(PrepareError::Unsupported);
    }
    let p = d.presence(g.id).ok_or(PrepareError::Pending)?;
    if p.root != g.root || p.active_frost != Some(g.scene) || p.active_main.is_none() {
        return Err(PrepareError::Pending);
    }
    let (anchor, kind, label) =
        authored_node(w, g.mesh, g.scene).ok_or(PrepareError::Unsupported)?;
    if cosmetics::chimney_index(&label).is_some() {
        let (Some(base),Some(lod)) = (p.active_main,p.visible) else { return Err(PrepareError::Pending); };
        if !cosmetics::paired_cabin(w,base,g.scene,g.id,lod) {
            // Historic or still-unprepared base scenes do not certify smoke
            // exclusion/support. Retry only after the actual paired gate.
            return Err(PrepareError::Pending);
        }
    }
    let handle = w
        .get::<Mesh3d>(g.mesh)
        .ok_or(PrepareError::Pending)?
        .0
        .clone();
    let meshes = w
        .get_resource::<Assets<Mesh>>()
        .ok_or(PrepareError::Pending)?;
    let mesh = meshes.get(&handle).ok_or(PrepareError::Pending)?;
    let mat = w
        .get::<MeshMaterial3d<StandardMaterial>>(g.mesh)
        .and_then(|h| w.get_resource::<Assets<StandardMaterial>>()?.get(&h.0))
        .ok_or(PrepareError::Pending)?;
    if !matches!(mat.alpha_mode, AlphaMode::Opaque) {
        return Err(PrepareError::Unsupported);
    }
    let v = positions(mesh).ok_or(PrepareError::Unsupported)?;
    let n = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(v)) => v,
        _ => return Err(PrepareError::Unsupported),
    };
    let u = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(v)) => v,
        _ => return Err(PrepareError::Unsupported),
    };
    let tan = match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
        Some(VertexAttributeValues::Float32x4(v)) => v,
        _ => return Err(PrepareError::Unsupported),
    };
    if v.is_empty()
        || v.len() > MAX_VERTICES
        || v.len() != n.len()
        || v.len() != u.len()
        || v.len() != tan.len()
        || read.samples.len() != v.len()
        || read.samples.iter().any(Option::is_none)
    {
        return Err(PrepareError::Limit);
    }
    let tris = triangles(mesh, v.len()).ok_or(PrepareError::Unsupported)?;
    if tris.is_empty() || tris.len() > MAX_TRIANGLES {
        return Err(PrepareError::Limit);
    }
    // No invented orientation. Authored Frost_* local Y is the support normal;
    // authored Eiszapfen_* local Y is the retraction axis from the actual origin.
    let root_from_plane = relative_transform(w, anchor, g.root).ok_or(PrepareError::Pending)?;
    let root_from_mesh = relative_transform(w, g.mesh, g.root).ok_or(PrepareError::Pending)?;
    let pose = *w
        .get::<DecorBodyPose>(g.root)
        .ok_or(PrepareError::Pending)?;
    let axes = [
        Vec3::from(root_from_plane.matrix3.x_axis) * pose.scale,
        Vec3::from(root_from_plane.matrix3.y_axis) * pose.scale,
        Vec3::from(root_from_plane.matrix3.z_axis) * pose.scale,
    ];
    if axes.iter().any(|a| !a.is_finite() || a.length() < 1e-6)
        || axes[0].normalize().dot(axes[1].normalize()).abs() > 1e-4
        || axes[2].normalize().dot(axes[1].normalize()).abs() > 1e-4
    {
        return Err(PrepareError::Unsupported);
    }
    // Full shared active geometry, current origin and parent/child transform
    // validation is independent of the sampled vertex. It is safe to do once
    // because this entire source preparation borrows an immutable World.
    let read_witness = object_site_at_mesh_point(w, g.mesh, frame, Vec3::ZERO)
        .map_err(|_| PrepareError::Pending)?;
    let global = w.get::<GlobalTransform>(g.mesh).ok_or(PrepareError::Pending)?;
    let mesh_to_plane = relative_transform(w, g.mesh, anchor).ok_or(PrepareError::Pending)?;
    let plane_to_mesh = mesh_to_plane.inverse();
    let root_to_plane = root_from_plane.inverse();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut vertices = Vec::with_capacity(v.len());
    let mut site_lo=Vec3::splat(f32::INFINITY);
    let mut site_hi=Vec3::splat(f32::NEG_INFINITY);
    for i in 0..v.len() {
        let pos = Vec3::from_array(v[i]);
        let q = mesh_to_plane.transform_point3(pos);
        if !q.is_finite() {
            return Err(PrepareError::Unsupported);
        }
        lo = lo.min(q);
        hi = hi.max(q);
        let site = checked_rest_site(read_witness, pose, frame, global, root_from_mesh, pos)?;
        site_lo=site_lo.min(site.object_point_m);
        site_hi=site_hi.max(site.object_point_m);
        vertices.push(Vertex {
            p: pos,
            n: Vec3::from_array(n[i]),
            uv: Vec2::from_array(u[i]),
            tangent: Vec4::from_array(tan[i]),
            site,
            support_y: 0.,
            shown: 1.,
            target: 1.,
        });
    }
    // Explicit authored datum is verified against actual exported extent;
    // reject a mislabeled arbitrary mesh or wrong local axis.
    let valid = match kind {
        Kind::Roof | Kind::Deposit => lo.y <= 0.015 && lo.y >= -0.15 && hi.y > 0.015 && hi.y < 1.5,
        Kind::Icicle => lo.y < -0.5 && hi.y >= -0.02 && hi.y < 0.2,
    };
    if !valid {
        return Err(PrepareError::Unsupported);
    }
    Ok(Source {
        id: g.id,
        root: g.root,
        scene: g.scene,
        geometry: g,
        original: handle,
        original_tag: w.get::<SceneContactTag>(g.mesh).copied(),
        original_visibility: w.get::<Visibility>(g.mesh).copied(),
        original_aabb: w.get::<Aabb>(g.mesh).cloned(),
        fresh: true,
        owned: None,
        kind,
        label,
        mesh_to_plane,
        root_to_plane,
        plane_to_mesh,
        vertices,
        site_bounds: MarkBox {lo:site_lo,hi:site_hi,detail:f32::INFINITY,clear:None},
        tris,
        rest_face_normals: Vec::new(),
        support: None,
        authored_fallback_vertices: 0,
        paired_vertices: 0,
        applied_version: None,
        animating: false,
        hidden_by_us: false,
        bounds_generation:0,refinement_settled:true,
    })
}

// Derive actual top support heights from paired, immutable base GLB triangles
// in the Frost_* plane. Exact x/z intersections, not a roof-centroid offset.
fn build_support(
    w: &World,
    d: &GlobalDecorRuntime,
    e: Entity,
    s: &Source,
) -> Result<Support, PrepareError> {
    let g = active_geometry(w, e).map_err(|_| PrepareError::Pending)?;
    let p = d.presence(s.id).ok_or(PrepareError::Pending)?;
    let base = p.active_main.ok_or(PrepareError::Pending)?;
    if p.active_frost != Some(s.scene) || g.root != s.root {
        return Err(PrepareError::Pending);
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for v in &s.vertices {
        let p = s.mesh_to_plane.transform_point3(v.p);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let ylo = lo.y - 0.06;
    let yhi = hi.y + 0.02;
    let mut support = Support {
        base,
        sources: Vec::new(),
        witnesses: Vec::new(),
        triangles: Vec::new(),
        bins: BTreeMap::new(),
        ylo,
        yhi,
    };
    let meshes = w
        .get_resource::<Assets<Mesh>>()
        .ok_or(PrepareError::Pending)?;
    let mut stack = vec![base];
    let mut visited = BTreeSet::new();
    let mut scanned = 0;
    let mut references = 0;
    while let Some(node) = stack.pop() {
        if !visited.insert(node) || visited.len() > 8192 {
            return Err(PrepareError::Limit);
        }
        if !visible_node(w, node) {
            continue;
        }
        if let Some(children) = w.get::<Children>(node) {
            stack.extend(children.iter());
        }
        let Some(h) = w.get::<Mesh3d>(node) else {
            continue;
        };
        if cosmetics::is_smoke_primitive(w, node) {
            continue;
        }
        let m = meshes.get(&h.0).ok_or(PrepareError::Pending)?;
        let Some(v) = positions(m) else {
            continue;
        };
        let Some(t) = triangles(m, v.len()) else {
            continue;
        };
        scanned += t.len();
        if scanned > MAX_BASE_TRIANGLES {
            return Err(PrepareError::Limit);
        }
        let tr =
            s.root_to_plane * relative_transform(w, node, s.root).ok_or(PrepareError::Pending)?;
        let data = v
            .iter()
            .map(|&v| tr.transform_point3(Vec3::from_array(v)))
            .collect::<Vec<_>>();
        let source_index=support.sources.len() as u16;
        let mut source_added=false;
        for (tri_index,i) in t.into_iter().enumerate() {
            let tri = i.map(|i| data[i as usize]);
            let a = tri[0].min(tri[1]).min(tri[2]);
            let b = tri[0].max(tri[1]).max(tri[2]);
            if a.x > hi.x || b.x < lo.x || a.z > hi.z || b.z < lo.z || a.y > yhi || b.y < ylo {
                continue;
            }
            if (tri[1] - tri[0])
                .cross(tri[2] - tri[0])
                .normalize_or_zero()
                .y
                .abs()
                < 0.35
            {
                continue;
            }
            let j = support.triangles.len();
            if !source_added {support.sources.push((node,h.0.id()));source_added=true;}
            support.witnesses.push((source_index,tri_index as u32));
            support.triangles.push(tri);
            let (x0, z0) = cell(a.xz().max(lo.xz()));
            let (x1, z1) = cell(b.xz().min(hi.xz()));
            for x in x0..=x1 {
                for z in z0..=z1 {
                    references += 1;
                    if references > MAX_BIN_REFERENCES {
                        return Err(PrepareError::Limit);
                    }
                    support.bins.entry((x, z)).or_default().push(j);
                }
            }
        }
    }
    // An authored support plane may overhang its actual roof at curved rims.
    // Permit its explicit y=0 datum only once a substantial fraction of real
    // original anchors independently intersects this paired base surface.
    let hits = s
        .vertices
        .iter()
        .filter(|v| {
            support
                .height(s.mesh_to_plane.transform_point3(v.p))
                .is_some()
        })
        .count();
    if hits < 3 || hits * 4 < s.vertices.len() {
        return Err(PrepareError::Unsupported);
    }
    Ok(support)
}
fn resolve_support_vertices(support: &Support, mesh_to_plane: Affine3A, vertices: &mut [Vertex]) -> (usize,usize) {
    let mut paired = 0;
    let mut fallback = 0;
    for v in vertices {
        let p = mesh_to_plane.transform_point3(v.p);
        if let Some(h) = support.height(p) {
            v.support_y = h;
            paired += 1;
        } else {
            v.support_y = 0.;
            fallback += 1;
        }
    }
    (paired, fallback)
}

fn support_vertices(s: &mut Source, start: usize) {
    let Some(support) = s.support.as_ref() else { return; };
    // The paired support and authored rest positions are immutable. Midpoint
    // refinement appends new vertices, so only those need height intersections.
    // Initial support construction still populates and counts every vertex.
    if start == 0 {
        s.paired_vertices = 0;
        s.authored_fallback_vertices = 0;
    }
    let (paired,fallback)=resolve_support_vertices(support,s.mesh_to_plane,&mut s.vertices[start..]);
    s.paired_vertices+=paired;
    s.authored_fallback_vertices+=fallback;
}

type PointKey = (i64, i64, i64);
type Edge = (PointKey, PointKey);
fn point_key(p: Vec3) -> PointKey {
    (
        (p.x as f64 * 1e5).round() as i64,
        (p.y as f64 * 1e5).round() as i64,
        (p.z as f64 * 1e5).round() as i64,
    )
}
fn edge_key(a: Vec3, b: Vec3) -> Edge {
    let a = point_key(a);
    let b = point_key(b);
    if a <= b { (a, b) } else { (b, a) }
}
// Cached per dirty object for this update, shared by its roof, wall, and trim
// meshes. Bounds are the exact inclusive boxes used by the original predicate;
// node pruning changes candidate traversal, never which triangles are refined.
// The canonical coating has an exactly zero convex ellipsoidal core at
// normalized distance <=0.65. Keep a conservative interior certificate at
// 0.60, using the original mark center/extent rather than rounded AABB
// endpoints. For valid |object coordinate| <=4096 and mark radii >=0.10,
// seven midpoint levels can add at most 7*2^-12 m/component of f32
// interpolation roundoff (normalized Euclidean error <0.030); the extra
// 0.05 slack also covers the canonical f32 subtract/divide/length. Reject
// anything outside that domain and retain the original local refinement.
// Checking the SAME convex mark at every corner proves the whole triangle;
// a union of unrelated corner marks can never certify an unmarked interior.
#[derive(Clone, Copy)]
struct ClearCore { center: Vec3, extent: Vec3 }
impl ClearCore {
    fn new(center:Vec3, extent:Vec3)->Option<Self>{
        (center.is_finite()&&center.abs().max_element()<=4096.
            &&extent.is_finite()&&extent.min_element()>=0.10&&extent.max_element()<=128.)
            .then_some(Self{center,extent})
    }
    fn covers(self, points:&[Vec3])->bool{
        !points.is_empty()&&points.iter().all(|p|{
            p.is_finite()&&p.abs().max_element()<=4096.
                &&((p.as_dvec3()-self.center.as_dvec3())/self.extent.as_dvec3()).length_squared()<=0.60_f64.powi(2)
        })
    }
}
#[derive(Clone, Copy)]
struct MarkBox { lo: Vec3, hi: Vec3, detail:f32, clear:Option<ClearCore> }
impl MarkBox {
    fn from_mark(m: &ObjectMarkEntry) -> Self {
        let r = Vec3::new(m.radius_m, m.radius_m.min(0.42), m.radius_m);
        Self { lo:m.point_m-r, hi:m.point_m+r, detail:(m.radius_m*0.25).min(DETAIL_M),
            clear:ClearCore::new(m.point_m,r) }
    }
    fn touches(self, other: Self) -> bool {
        (self.lo.cmple(other.hi) & self.hi.cmpge(other.lo)).all()
    }
    fn contains(self, other:Self)->bool {
        (self.lo.cmple(other.lo)&self.hi.cmpge(other.hi)).all()
    }
    fn from_tri(v: [Vec3;3]) -> Self {
        Self { lo:v[0].min(v[1]).min(v[2]), hi:v[0].max(v[1]).max(v[2]), detail:f32::INFINITY,clear:None }
    }
    fn join(self, b:Self) -> Self { Self {lo:self.lo.min(b.lo),hi:self.hi.max(b.hi),detail:self.detail.min(b.detail),clear:None} }
}
// Shared exact broad-phase predicate for the transparent ice-shell skin.
fn overlaps(v: [Vec3; 3], m: &ObjectMarkEntry) -> bool {
    MarkBox::from_tri(v).touches(MarkBox::from_mark(m))
}
struct MarkNode { bounds: MarkBox, start:usize, end:usize, children:Option<(usize,usize)> }
struct MarkTree { boxes:Vec<MarkBox>, nodes:Vec<MarkNode> }
impl MarkTree {
    fn new(rows:&[ObjectMarkEntry]) -> Self {
        Self::from_marks(rows.iter())
    }
    fn from_marks<'a>(rows:impl IntoIterator<Item=&'a ObjectMarkEntry>)->Self {
        let mut tree=Self{boxes:rows.into_iter().map(MarkBox::from_mark).collect(),nodes:Vec::new()};
        if !tree.boxes.is_empty(){tree.build(0,tree.boxes.len());}
        tree
    }
    fn build(&mut self,start:usize,end:usize)->usize {
        let bounds=self.boxes[start+1..end].iter().copied().fold(self.boxes[start],MarkBox::join);
        let id=self.nodes.len();
        self.nodes.push(MarkNode{bounds,start,end,children:None});
        if end-start>8 {
            let span=bounds.hi-bounds.lo;
            let axis=if span.x>=span.y&&span.x>=span.z {0} else if span.y>=span.z {1} else {2};
            let mid=(end-start)/2;
            self.boxes[start..end].select_nth_unstable_by(mid,|a,b|
                (a.lo[axis]+a.hi[axis]).total_cmp(&(b.lo[axis]+b.hi[axis])));
            let left=self.build(start,start+mid);
            let right=self.build(start+mid,end);
            self.nodes[id].children=Some((left,right));
        }
        id
    }
    fn touches_bounds(&self, bounds: MarkBox)->bool {
        !self.nodes.is_empty() && self.query(0,bounds)
    }
    fn touches(&self,v:[Vec3;3])->bool {
        self.touches_bounds(MarkBox::from_tri(v))
    }
    fn clears_triangle(&self,v:[Vec3;3])->bool {
        !self.nodes.is_empty()&&self.query_clear(0,MarkBox::from_tri(v),&v)
    }
    fn clears_bounds(&self,bounds:MarkBox)->bool {
        let [a,b]=[bounds.lo,bounds.hi];
        let corners=[
            a,Vec3::new(a.x,a.y,b.z),Vec3::new(a.x,b.y,a.z),Vec3::new(a.x,b.y,b.z),
            Vec3::new(b.x,a.y,a.z),Vec3::new(b.x,a.y,b.z),Vec3::new(b.x,b.y,a.z),b,
        ];
        !self.nodes.is_empty()&&self.query_clear(0,bounds,&corners)
    }
    fn query_clear(&self,id:usize,bounds:MarkBox,points:&[Vec3])->bool{
        let n=&self.nodes[id];
        // No mark inside this subtree can contain the primitive unless the
        // subtree's original inclusive union contains it. No approximate
        // boundary classifier, and no inferred union of multiple cores.
        if !n.bounds.contains(bounds){return false;}
        if let Some((a,b))=n.children{return self.query_clear(a,bounds,points)||self.query_clear(b,bounds,points);}
        self.boxes[n.start..n.end].iter().any(|b|b.contains(bounds)&&b.clear.is_some_and(|core|core.covers(points)))
    }
    /// Smallest original refinement radius of all intersecting marks.
    /// The branch minimum can prune only when it cannot improve the answer.
    fn min_detail(&self,v:[Vec3;3])->f32 {
        if self.nodes.is_empty(){return f32::INFINITY;}
        self.query_detail(0,MarkBox::from_tri(v),f32::INFINITY)
    }
    fn query_detail(&self,id:usize,tri:MarkBox,mut best:f32)->f32 {
        let n=&self.nodes[id];
        if n.bounds.detail>=best||!n.bounds.touches(tri){return best;}
        if let Some((a,b))=n.children {
            best=self.query_detail(a,tri,best);
            return self.query_detail(b,tri,best);
        }
        self.boxes[n.start..n.end].iter().filter(|b|b.touches(tri))
            .fold(best,|best,b|best.min(b.detail))
    }
    fn query(&self,id:usize,tri:MarkBox)->bool {
        let n=&self.nodes[id];
        if !n.bounds.touches(tri){return false;}
        if let Some((a,b))=n.children{return self.query(a,tri)||self.query(b,tri);}
        self.boxes[n.start..n.end].iter().any(|b|b.touches(tri))
    }
}
fn push_split(out: &mut Vec<[u32; 3]>, t: [u32; 3], mid: [Option<u32>; 3]) {
    match mid.iter().filter(|m| m.is_some()).count() {
        0 => out.push(t),
        1 => {
            let k = mid.iter().position(Option::is_some).unwrap();
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            let m = mid[k].unwrap();
            out.extend([[a, m, c], [m, b, c]]);
        }
        2 => {
            let k = (mid.iter().position(Option::is_none).unwrap() + 1) % 3;
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            let m = mid[k].unwrap();
            let n = mid[(k + 1) % 3].unwrap();
            out.extend([[b, n, m], [a, m, c], [m, n, c]]);
        }
        _ => {
            let [a, b, c] = t;
            let [m, n, o] = mid.map(Option::unwrap);
            out.extend([[a, m, o], [m, b, n], [o, n, c], [m, n, o]]);
        }
    }
}
// Local adaptive midpoint split. Split *shared geometric edges* on both
// incident triangles, including duplicated authored UV seams. No hanging
// T-junctions or random alpha holes; untouched triangles remain identical.
fn refine(s: &mut Source, marks: &MarkTree) -> usize {
    let before = s.vertices.len();
    // Hitting depth/cap stops early: the next real dirty revision must retain
    // the original opportunity to refine, even when its own patch is elsewhere.
    s.refinement_settled=false;
    for _ in 0..7 {
        // Membership only; triangle iteration and render-index order stay
        // deterministic. Hashing avoids repeated ordered-map comparisons.
        let mut edges = HashSet::new();
        for tri in &s.tris {
            let v = tri.map(|i| s.vertices[i as usize]);
            let sites=v.map(|v|v.site.object_point_m);
            if !marks.touches(sites) {
                continue;
            }
            // Uniform target-zero roof interiors need no new tessellation.
            // Their existing immutable authored/rest vertices still animate
            // along the exact paired normal support; only mixed boundaries
            // need new local samples. A neighbour's edge can still split this
            // triangle in the conforming pass below, preserving all seams.
            let long_edges:[bool;3]=std::array::from_fn(|k|sites[k].distance(sites[(k+1)%3])>DETAIL_M);
            if !long_edges.iter().any(|&long|long){continue;}
            if s.kind==Kind::Roof&&marks.clears_triangle(sites){continue;}
            for k in 0..3 {
                if long_edges[k] {
                    edges.insert(edge_key(v[k].p,v[(k+1)%3].p));
                }
            }
        }
        if edges.is_empty() {
            s.refinement_settled=true;
            break;
        }
        let split_count = s
            .tris
            .iter()
            .map(|t| {
                (0..3)
                    .filter(|&k| {
                        edges.contains(&edge_key(
                            s.vertices[t[k] as usize].p,
                            s.vertices[t[(k + 1) % 3] as usize].p,
                        ))
                    })
                    .count()
            })
            .sum::<usize>();
        if s.vertices.len() + split_count > MAX_VERTICES
            || s.tris.len() + split_count > MAX_TRIANGLES
        {
            break;
        }
        let mut mids = std::collections::HashMap::new();
        let mut out = Vec::with_capacity(s.tris.len() + split_count);
        for &t in &s.tris {
            let mut mid = [None; 3];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if !edges.contains(&edge_key(
                    s.vertices[a as usize].p,
                    s.vertices[b as usize].p,
                )) {
                    continue;
                }
                let key = (a.min(b), a.max(b));
                let i = *mids.entry(key).or_insert_with(|| {
                    let v = s.vertices[a as usize].midpoint(s.vertices[b as usize]);
                    let i = s.vertices.len() as u32;
                    s.vertices.push(v);
                    i
                });
                mid[k] = Some(i);
            }
            push_split(&mut out, t, mid);
        }
        s.tris = out;
    }
    support_vertices(s, before);
    s.vertices.len() - before
}
fn update_targets(s: &mut Source, marks: &dyn ConfirmedObjectFrostRead,
    local:Option<crate::global_object_frost::presentation_cache::LocalChange>,old_vertices:usize) {
    let mut min = 1f32;
    for (i,v) in s.vertices.iter_mut().enumerate() {
        // Old vertices keep exactly the previous authoritative target outside the
        // certified change support. New conforming midpoints never inherit that shortcut.
        if s.kind!=Kind::Icicle && i<old_vertices
            && local.is_some_and(|c|!c.touches(v.site.object_point_m,v.site.object_point_m)) {continue;}
        v.target = marks.scalar_at(&v.site).map_or(1., |v| f32::from(v) / 255.);
        min = min.min(v.target);
    }
    // Each individual ice hanging element retracts toward its authored origin
    // as one solid body; any genuinely marked part of this tiny element may
    // shorten it, but never a neighboring unmarked icicle.
    if s.kind == Kind::Icicle {
        for v in &mut s.vertices {
            v.target = min;
        }
    }
    s.animating = s.vertices.iter().any(|v| (v.target - v.shown).abs() > 1e-6);
}
fn projected(s: &Source, v: &Vertex) -> Vec3 {
    if v.shown >= 1. {
        return v.p;
    }
    let mut p = s.mesh_to_plane.transform_point3(v.p);
    let h = if s.kind == Kind::Icicle {
        0.
    } else {
        v.support_y
    };
    p.y = h + (p.y - h) * v.shown;
    s.plane_to_mesh.transform_point3(p)
}
/// Update only the per-instance mesh; keep its allocations (and unchanged UVs)
/// across interpolation frames. Hit-map and visibility are published from these
/// exact resulting buffers. No approximate collision or alternate topology.
fn mesh_for(s: &mut Source, mesh: &mut Mesh) -> (usize, Option<Aabb>) {
    fn vec3(v:Option<VertexAttributeValues>)->Vec<[f32;3]> {
        match v {Some(VertexAttributeValues::Float32x3(v))=>v,_=>Vec::new()}
    }
    let mut pos=vec3(mesh.remove_attribute(Mesh::ATTRIBUTE_POSITION));
    let mut normals=vec3(mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL));
    let mut tangents=match mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT) {
        Some(VertexAttributeValues::Float32x4(v))=>v,_=>Vec::new(),
    };
    let mut idx=match mesh.remove_indices() {Some(Indices::U32(v))=>v,_=>Vec::new()};
    pos.clear(); pos.reserve(s.vertices.len());
    normals.clear(); normals.resize(s.vertices.len(),[0.;3]);
    tangents.clear(); tangents.reserve(s.vertices.len());
    idx.clear(); idx.reserve(s.tris.len()*3);
    let mut lo=Vec3::splat(f32::INFINITY);
    let mut hi=Vec3::splat(f32::NEG_INFINITY);
    for v in &s.vertices {
        let p=projected(s,v);
        lo=lo.min(p); hi=hi.max(p);
        pos.push(p.to_array());
    }
    // A completely settled clear shell is invisible and its original
    // vertex/map data still belong to the genuine paired support and drip
    // witnesses. The old loop would omit every triangle, so no face normal
    // or quaternion could contribute: skip that work, not the vertex data.
    let all_clear=s.vertices.iter().all(|v|v.shown<=CLEAR);
    // Topology only grows via conforming splits. Original positions never move.
    if !all_clear&&s.rest_face_normals.len()!=s.tris.len() {
        s.rest_face_normals.clear();
        let vertices=&s.vertices;
        s.rest_face_normals.extend(s.tris.iter().map(|tri|{
            let [a,b,c]=tri.map(|i|vertices[i as usize].p);
            (b-a).cross(c-a).normalize_or_zero()
        }));
    }
    let mut removed=if all_clear{s.tris.len()}else{0};
    if !all_clear {
    for (&tri,&old) in s.tris.iter().zip(&s.rest_face_normals) {
        let [a,b,c]=tri.map(|i|i as usize);
        if [a,b,c].iter().all(|&i|s.vertices[i].shown<=CLEAR){removed+=1;continue;}
        // Unaffected triangles have bit-identical projected/rest positions.
        // Their cached original normal is already the exact same cross result.
        // Keep the existing quaternion and accumulation order thereafter.
        let new=if [a,b,c].iter().all(|&i|s.vertices[i].shown>=1.) { old } else {
            let [pa,pb,pc]=[a,b,c].map(|i|Vec3::from_array(pos[i]));
            (pb-pa).cross(pc-pa).normalize_or_zero()
        };
        let q=if old.length_squared()>0.5&&new.length_squared()>0.5{Quat::from_rotation_arc(old,new)}else{Quat::IDENTITY};
        for i in [a,b,c] {
            normals[i]=(Vec3::from_array(normals[i])+q*s.vertices[i].n).to_array();
        }
        idx.extend(tri);
    }
    }
    for (out,v) in normals.iter_mut().zip(&s.vertices) {
        let n=Vec3::from_array(*out).try_normalize().unwrap_or(v.n);
        *out=n.to_array();
        let q=if n.length_squared()>0.5&&v.n.length_squared()>0.5{Quat::from_rotation_arc(v.n.normalize(),n.normalize())}else{Quat::IDENTITY};
        tangents.push((q*v.tangent.truncate()).normalize_or_zero().extend(v.tangent.w).to_array());
    }
    let bounds=(!pos.is_empty()).then(||Aabb::from_min_max(lo-Vec3::splat(1e-5),hi+Vec3::splat(1e-5)));
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION,pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL,normals);
    // Refine only appends vertices. Immutable original UVs are untouched
    // between topology changes; a new source always gets a new owned handle.
    if !matches!(mesh.attribute(Mesh::ATTRIBUTE_UV_0),Some(VertexAttributeValues::Float32x2(uv)) if uv.len()==s.vertices.len()) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0,s.vertices.iter().map(|v|v.uv.to_array()).collect::<Vec<_>>());
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT,tangents);
    mesh.insert_indices(Indices::U32(idx));
    (removed,bounds)
}
fn current(w: &World, d: &GlobalDecorRuntime, e: Entity, s: &Source) -> bool {
    w.get::<Mesh3d>(e)
        .is_some_and(|h| &h.0 == s.owned.as_ref().unwrap_or(&s.original))
        && d.presence(s.id)
            .is_some_and(|p| p.root == s.root && p.active_frost == Some(s.scene))
}
/// Debug/CPU evidence of one immutable authored anchor and its current
/// deformed position; actual renderer still uses the per-instance Mesh3d.
#[derive(Clone, Copy, Debug)]
pub struct BuildingVertexWitness {
    pub rest_mesh: Vec3,
    pub current_mesh: Vec3,
    pub rest_plane: Vec3,
    pub current_plane: Vec3,
    pub support_y: f32,
    pub shown: f32,
}

/// Disposable rendering witness; no mark, hit or resource can be committed
/// from this read. Exact source/triangle handles invalidate on a pair/LOD swap.
#[derive(Clone, Copy)]
pub struct RoofDripWitness {
    source:Entity,base:Entity,frost:Entity,root:Entity,
    tri_index:usize,triangle:[u32;3],support_index:usize,stamp:ObjectPresentationStamp,
    start_m:Vec3,end_m:Vec3,normal_m:Vec3,scale:Vec3,
}
#[derive(Clone,Copy)]
pub struct RoofDripPath {
    pub receiver:Entity,
    pub start_body:DVec3,pub end_body:DVec3,pub normal_body:DVec3,
}
fn drip_visible(w:&World,e:Entity)->bool {
    visible_node(w,e)&&w.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn drip_affine_close(a:Affine3A,b:Affine3A)->bool {
    a.is_finite()&&b.is_finite()&&a.translation.distance_squared(b.translation)<=1e-6
        &&(a.matrix3.x_axis-b.matrix3.x_axis).abs().max_element()<=1e-4
        &&(a.matrix3.y_axis-b.matrix3.y_axis).abs().max_element()<=1e-4
        &&(a.matrix3.z_axis-b.matrix3.z_axis).abs().max_element()<=1e-4
}
fn drip_positions(mesh:&Mesh)->Option<&[[f32;3]]>{
    match mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?{
        VertexAttributeValues::Float32x3(p)=>Some(p),
        _=>None,
    }
}
fn drip_indices(mesh:&Mesh,at:usize)->Option<[usize;3]>{
    let i=at.checked_mul(3)?;
    let end=i.checked_add(3)?;
    match mesh.try_indices_option().ok()?{
        Some(Indices::U16(rows))=>Some(rows.get(i..end)?.try_into().ok().map(|r:[u16;3]|r.map(usize::from))?),
        Some(Indices::U32(rows))=>Some(rows.get(i..end)?.try_into().ok().map(|r:[u32;3]|r.map(|v|v as usize))?),
        None=>Some([i,i+1,i+2]),
    }
}
fn drip_source_ready(w:&World,d:&GlobalDecorRuntime,s:&Source,e:Entity,base:Entity,
    frame:LocalFrame,version:ObjectPresentationStamp)->Option<DecorBodyPose>{
    if s.kind!=Kind::Roof||!s.label.contains("Dach")||s.fresh||s.animating||s.applied_version!=Some(version)
        ||!current(w,d,e,s)||s.support.as_ref()?.base!=base{return None;}
    let p=d.presence(s.id)?;
    if p.active_main!=Some(base)||p.active_frost!=Some(s.scene)||p.root!=s.root
        ||!cosmetics::paired_cabin(w,base,s.scene,s.id,p.visible?)
        ||!drip_visible(w,p.root)||!drip_visible(w,base)||!drip_visible(w,s.scene)
        ||w.get::<DeformedObjectRestMap>(e).is_none(){return None;}
    if s.hidden_by_us {
        if w.get::<Visibility>(e)!=Some(&Visibility::Hidden)
            ||w.get::<InheritedVisibility>(e).is_none_or(|v|v.get())
            ||w.get::<SceneContactTag>(e)!=Some(&SceneContactTag::Ignore){return None;}
    }else if !drip_visible(w,e)||active_geometry(w,e).ok()!=Some(s.geometry)
        ||w.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SnowSurface(e.to_bits())){
        return None;
    }
    let pose=*w.get::<DecorBodyPose>(p.root)?;
    if !pose.scale.is_finite()||pose.scale.min_element()<=0.
        ||LocalFrame::from_axes(pose.origin,pose.x,pose.y,pose.z).is_err(){return None;}
    let root=pose.transform(frame).compute_affine();
    if !drip_affine_close(w.get::<GlobalTransform>(p.root)?.affine(),root)
        ||!drip_affine_close(w.get::<GlobalTransform>(e)?.affine(),root*relative_transform(w,e,p.root)?){
        return None;
    }
    Some(pose)
}
fn drip_support(w:&World,s:&Source,pose:DecorBodyPose,frame:LocalFrame,index:usize)
    ->Option<(Entity,[Vec3;3])>{
    let support=s.support.as_ref()?;
    let (a,t)=*support.witnesses.get(index)?;
    let (entity,mesh_id)=*support.sources.get(usize::from(a))?;
    let mesh3d=w.get::<Mesh3d>(entity)?;
    if mesh3d.id()!=mesh_id||!drip_visible(w,entity)
        ||w.get::<SceneContactTag>(entity)!=Some(&SceneContactTag::SolidBlocker){return None;}
    // Reach exactly the paired base via the actual hierarchy and verify the
    // selected original cached support triangle against the live mesh.
    relative_transform(w,entity,support.base)?;
    let local=relative_transform(w,entity,s.root)?;
    if !drip_affine_close(w.get::<GlobalTransform>(entity)?.affine(),pose.transform(frame).compute_affine()*local){
        return None;
    }
    let meshes=w.get_resource::<Assets<Mesh>>()?;
    let mesh=meshes.get(mesh_id)?;
    if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
    let p=drip_positions(mesh)?;
    let ids=drip_indices(mesh,t as usize)?;
    let mut actual=[Vec3::ZERO;3];
    for (i,id) in ids.into_iter().enumerate(){
        actual[i]=(s.root_to_plane*local).transform_point3(Vec3::from_array(*p.get(id)?));
    }
    let prior=*support.triangles.get(index)?;
    if actual.iter().zip(prior).any(|(a,b)|!a.is_finite()||a.distance(b)>0.0001){return None;}
    Some((entity,actual))
}
fn drip_removed(w:&World,s:&Source,tri:[u32;3])->Option<[Vertex;3]>{
    let v=[*s.vertices.get(tri[0] as usize)?,*s.vertices.get(tri[1] as usize)?,*s.vertices.get(tri[2] as usize)?];
    if v.iter().any(|v|v.shown>CLEAR||v.target!=0.){return None;}
    let mesh=w.get_resource::<Assets<Mesh>>()?.get(s.owned.as_ref()?)?;
    let actual=drip_positions(mesh)?;
    for (i,v) in v.iter().enumerate(){
        let p=Vec3::from_array(*actual.get(tri[i] as usize)?);
        if !p.is_finite()||p.distance(projected(s,v))>0.0001{return None;}
    }
    Some(v)
}
fn drip_patch(s:&Source,pose:DecorBodyPose,verts:[Vertex;3],base:[Vec3;3],
    marks:&dyn ConfirmedObjectFrostRead,change:&ObjectWetChange,point_m:Vec3)->bool{
    let old=s.root_to_plane.transform_point3(point_m/pose.scale);
    let Some(y)=triangle_y(base,old.xz())else{return false;};
    if (y-old.y).abs()>0.0002{return false;}
    let floor=verts.map(|v|s.mesh_to_plane.transform_point3(v.p));
    let Some(y)=triangle_y(floor,old.xz())else{return false;};
    let root=s.root_to_plane.inverse().transform_point3(Vec3::new(old.x,y,old.z));
    let object=root*pose.scale;
    let site=ObjectFrostSite{model_point:root.as_dvec3(),object_point_m:object,
        body_point:pose.origin+pose.x*f64::from(object.x)+pose.y*f64::from(object.y)+pose.z*f64::from(object.z),
        ..verts[0].site};
    change.coverage_delta_at(object)>0.035&&marks.scalar_at(&site)==Some(0)
}
fn drip_path_valid(s:&Source,pose:DecorBodyPose,verts:[Vertex;3],base:[Vec3;3],
    marks:&dyn ConfirmedObjectFrostRead,change:&ObjectWetChange,start:Vec3,end:Vec3,normal:Vec3)->bool{
    let Some(tangent)=(end-start).try_normalize()else{return false;};
    let side=normal.cross(tangent).normalize_or_zero();
    if !normal.is_finite()||normal.y<=0.2||side.length_squared()<0.99
        ||!start.is_finite()||!end.is_finite(){return false;}
    // The entire small drop footprint must fit both the genuinely removed
    // original roof triangle and its actually loaded paired support triangle.
    for center in [start,(start+end)*0.5,end]{
        for offset in [Vec3::ZERO,side*0.006,-side*0.006,tangent*0.006,-tangent*0.006]{
            if !drip_patch(s,pose,verts,base,marks,change,center+offset){return false;}
        }
    }
    true
}
impl GlobalBuildingFrostDeform {
    /// Bounded read of this exact recent positive object change; no global
    /// source scan. Use the already populated support bins and stop at budget.
    pub fn roof_drip_witness(&self,w:&World,d:&GlobalDecorRuntime,marks:&dyn ConfirmedObjectFrostRead,
        frame:LocalFrame,change:&ObjectWetChange,base:Entity,allowed:&BTreeSet<Entity>,
        budget:&mut usize)->Option<RoofDripWitness>{
        let stamp=marks.presentation_stamp()?;
        if self.mark_revision!=Some(stamp)||change.revision>stamp.revision
            ||!matches!(change.id,DecorId::Building(_)){return None;}
        let p=d.presence(change.id)?;
        let frost=p.active_frost?;
        if p.active_main!=Some(base){return None;}
        let indexed=crate::global_object_frost::presentation_cache::native_rows(w,stamp);
        let version=*indexed.as_ref().map_or(&self.versions,|v|&v.versions).get(&change.id)?;
        let mut todo=vec![frost];let mut visited=BTreeSet::new();let mut proofs=0usize;
        while let Some(e)=todo.pop(){
            if !visited.insert(e)||visited.len()>256{return None;}
            if let Some(children)=w.get::<Children>(e){
                if visited.len()+todo.len()+children.len()>256{return None;}
                todo.extend(children.iter());
            }
            let Some(s)=self.sources.get(&e)else{continue;};
            let Some(pose)=drip_source_ready(w,d,s,e,base,frame,version)else{continue;};
            let support=s.support.as_ref()?;
            for (ti,&tri) in s.tris.iter().enumerate(){
                *budget=budget.checked_sub(1)?;
                let v=[s.vertices[tri[0] as usize],s.vertices[tri[1] as usize],s.vertices[tri[2] as usize]];
                if v.iter().any(|v|v.shown>CLEAR||v.target!=0.){continue;}
                let center=(v[0].site.object_point_m+v[1].site.object_point_m+v[2].site.object_point_m)/3.;
                if change.coverage_delta_at(center)<=0.035 {continue;}
                let at=(v[0].p+v[1].p+v[2].p)/3.;
                let plane=s.mesh_to_plane.transform_point3(at);
                let Some(bin)=support.bins.get(&cell(plane.xz()))else{continue;};
                if bin.len()>128{continue;}
                let mut top=None;
                for &j in bin{
                    *budget=budget.checked_sub(1)?;
                    let Some(y)=triangle_y(support.triangles[j],plane.xz())else{continue;};
                    if y>=support.ylo&&y<=support.yhi&&top.is_none_or(|(_,old)|y>old){top=Some((j,y));}
                }
                let Some((j,y))=top else{continue;};
                let Some((receiver,base_tri))=drip_support(w,s,pose,frame,j)else{continue;};
                if !allowed.contains(&receiver){continue;}
                let root=s.root_to_plane.inverse();
                let m=base_tri.map(|v|root.transform_point3(v)*pose.scale);
                let Some(mut n)=(m[1]-m[0]).cross(m[2]-m[0]).try_normalize()else{continue;};
                if n.y<0.{n=-n;} if n.y<=0.2{continue;}
                let down=-Vec3::Y+n*n.y;
                let Some(tangent)=down.try_normalize().filter(|_|down.length()>0.12)else{continue;};
                let middle=root.transform_point3(Vec3::new(plane.x,y,plane.z))*pose.scale;
                let start=middle-tangent*0.018;let end=middle+tangent*0.018;
                let Some(verts)=drip_removed(w,s,tri)else{continue;};
                if proofs>=8{return None;} proofs+=1;
                if drip_path_valid(s,pose,verts,base_tri,marks,change,start,end,n){
                    return Some(RoofDripWitness{source:e,base,frost,root:s.root,tri_index:ti,triangle:tri,
                        support_index:j,stamp,start_m:start,end_m:end,normal_m:n,scale:pose.scale});
                }
            }
        }
        None
    }
    /// Exact small-path replay at the same pair/current geometry. No triangle
    /// scan and no stale renderer frame; caller clears on any missing witness.
    pub fn roof_drip_path(&self,w:&World,d:&GlobalDecorRuntime,marks:&dyn ConfirmedObjectFrostRead,
        frame:LocalFrame,change:&ObjectWetChange,proof:&mut RoofDripWitness)->Option<RoofDripPath>{
        let stamp=marks.presentation_stamp()?;
        if self.mark_revision!=Some(stamp)||change.revision>stamp.revision{return None;}
        let s=self.sources.get(&proof.source)?;
        if s.id!=change.id||s.root!=proof.root||s.scene!=proof.frost
            ||s.tris.get(proof.tri_index)!=Some(&proof.triangle){return None;}
        let indexed=crate::global_object_frost::presentation_cache::native_rows(w,stamp);
        let version=*indexed.as_ref().map_or(&self.versions,|v|&v.versions).get(&change.id)?;
        let pose=drip_source_ready(w,d,s,proof.source,proof.base,frame,version)?;
        if pose.scale!=proof.scale{return None;}
        let verts=drip_removed(w,s,proof.triangle)?;
        let (receiver,base_tri)=drip_support(w,s,pose,frame,proof.support_index)?;
        if proof.stamp!=stamp {if !drip_path_valid(s,pose,verts,base_tri,marks,change,proof.start_m,proof.end_m,proof.normal_m){return None;} proof.stamp=stamp;}
        let vec_body=|v:Vec3|pose.x*f64::from(v.x)+pose.y*f64::from(v.y)+pose.z*f64::from(v.z);
        Some(RoofDripPath{receiver,start_body:pose.origin+vec_body(proof.start_m),end_body:pose.origin+vec_body(proof.end_m),
            normal_body:vec_body(proof.normal_m)})
    }
}
impl GlobalBuildingFrostDeform {
    /// Real published four-piece chimney witness for E255. A habitable
    /// village/clear ground is insufficient: each genuine chimney source must
    /// have received its actual mark revision, finished deforming, and be
    /// completely hidden by this owner. Pending LOD/mark updates fail closed.
    pub fn chimney_clear(&self, world: &World, decor: &GlobalDecorRuntime,
        marks: &dyn ConfirmedObjectFrostRead, id: DecorId) -> bool {
        if !matches!(id, DecorId::Building(_)) { return false; }
        let Some(stamp) = marks.presentation_stamp() else { return false; };
        if self.mark_revision != Some(stamp) { return false; }
        let Some(p) = decor.presence(id) else { return false; };
        let (Some(base),Some(frost),Some(lod)) = (p.active_main,p.active_frost,p.visible) else { return false; };
        if !cosmetics::paired_cabin(world,base,frost,id,lod) || !visible_node(world,base)
            || !visible_node(world,frost) || !visible_node(world,p.root) {
            return false;
        }
        let indexed=crate::global_object_frost::presentation_cache::native_rows(world,stamp);
        let Some(&version) = indexed.as_ref().map_or(&self.versions,|v|&v.versions).get(&id) else { return false; };
        let mut found = [false;4];
        for (&entity,source) in &self.sources {
            if source.id != id || source.root != p.root || source.scene != frost { continue; }
            let Some(i) = cosmetics::chimney_index(&source.label) else { continue; };
            if found[i] || source.kind != Kind::Roof || !current(world,decor,entity,source)
                || source.fresh || source.animating || source.support.is_none()
                || source.applied_version != Some(version)
                || source.owned.is_none() || !source.hidden_by_us
                || world.get::<Visibility>(entity) != Some(&Visibility::Hidden)
                || world.get::<SceneContactTag>(entity) != Some(&SceneContactTag::Ignore)
                || source.vertices.is_empty()
                || source.vertices.iter().any(|v| v.target != 0. || v.shown > CLEAR) {
                return false;
            }
            found[i] = true;
        }
        found.into_iter().all(|v| v) && marks.presentation_stamp() == Some(stamp)
    }

    pub fn vertex_witness(&self, mesh: Entity, vertex: usize) -> Option<BuildingVertexWitness> {
        let Some(s) = self.sources.get(&mesh) else {
            return self.coatings.witness(mesh, vertex);
        };
        let v = s.vertices.get(vertex)?;
        let p = projected(s, v);
        Some(BuildingVertexWitness {
            rest_mesh: v.p,
            current_mesh: p,
            rest_plane: s.mesh_to_plane.transform_point3(v.p),
            current_plane: s.mesh_to_plane.transform_point3(p),
            support_y: if s.kind == Kind::Icicle {
                0.
            } else {
                v.support_y
            },
            shown: v.shown,
        })
    }
    /// Pass to sync_frost_scene as its source-read predicate. Only never-read
    /// active source primitives are sampled by the scene adapter. All later
    /// confirmed revision reads use our immutable original anchors.
    pub fn wants_source_read(&self, _id: DecorId, mesh: Entity, _revision: u64) -> bool {
        !self.sources.contains_key(&mesh) && !self.ignored.contains(&mesh)
    }
    pub fn clear(&mut self, w: &mut World) {
        self.coatings.clear(w);
        for (e, s) in std::mem::take(&mut self.sources) {
            Self::release(w, e, s);
        }
        self.ignored.clear();
        self.mark_revision = None;
        self.mark_cache.clear();
        self.versions.clear();
    }
    fn release(w: &mut World, e: Entity, s: Source) {
        if let Some(owned) = s.owned {
            if let Ok(mut ent) = w.get_entity_mut(e) {
                ent.remove::<(DeformedObjectMesh, DeformedObjectRestMap, ContactGeometryEpoch, PublishedContactBounds)>();
            }
            if w.get::<Mesh3d>(e).is_some_and(|h| h.0 == owned) {
                let aabb = s.original_aabb;
                let mut ent = w.entity_mut(e);
                ent.insert(Mesh3d(s.original.clone()));
                if let Some(aabb) = aabb {
                    ent.insert(aabb);
                } else {
                    ent.remove::<Aabb>();
                }
                if let Some(v) = s.original_visibility {
                    ent.insert(v);
                } else {
                    ent.remove::<Visibility>();
                }
                if let Some(tag) = s.original_tag {
                    ent.insert(tag);
                } else {
                    ent.remove::<SceneContactTag>();
                }
            }
            if let Some(mut meshes) = w.get_resource_mut::<Assets<Mesh>>() {
                meshes.remove(owned.id());
            }
        }
    }
    /// Run after sync_frost_scene, after the current decor frame propagation.
    /// Source registration only uses confirmed canonical reads; no heat or
    /// economy mutation, no new ledger. Repeated frames only animate changed
    /// object sources, preserving original shared GLB handles until needed.
    pub fn sync(
        &mut self,
        w: &mut World,
        d: &GlobalDecorRuntime,
        marks: &dyn ConfirmedObjectFrostRead,
        frame: LocalFrame,
        reads: &[ObjectVisualRead],
        dt_s: f32,
    ) -> BuildingDeformStats {
        #[cfg(feature = "perf-chrome-trace")]
        let _sync_span = bevy::log::info_span!("forest_building_frost_sync").entered();
        #[cfg(feature = "perf-chrome-trace")]
        let authority_span = bevy::log::info_span!("forest_building_frost_authority_rows").entered();
        let mut out = BuildingDeformStats::default();
        let Some(stamp) = marks.presentation_stamp() else {
            self.clear(w);
            revoke_building_frost_contacts(w);
            return out;
        };
        if self.mark_revision.is_some_and(|previous| stamp.replaces(previous)) {
            // Callers should clear before requesting fresh source reads. This
            // also invalidates stale geometry if that boundary was missed.
            self.clear(w);
            revoke_building_frost_contacts(w);
        }
        if !dt_s.is_finite() || dt_s < 0. || !w.contains_resource::<Assets<Mesh>>() {
            return out;
        }
        let indexed=crate::global_object_frost::presentation_cache::native_rows(w,stamp);
        if self.mark_revision != Some(stamp) {
            if indexed.is_none() && !crate::global_object_frost::presentation_cache::update_rows(
                marks, self.mark_revision, stamp, &mut self.mark_cache, &mut self.versions,
                |_|true, |m|m,
            ) {
                self.clear(w);
                revoke_building_frost_contacts(w);
                return out;
            }
            self.mark_revision = Some(stamp);
        }
        out.authority_available = true;
        #[cfg(feature = "perf-chrome-trace")]
        drop(authority_span);
        #[cfg(feature = "perf-chrome-trace")]
        let coatings_span = bevy::log::info_span!("forest_building_frost_coatings").entered();
        let cache=indexed.as_ref().map_or(&self.mark_cache,|v|&v.rows);
        let versions=indexed.as_ref().map_or(&self.versions,|v|&v.versions);
        self.coatings.sync(w, d, marks, frame, cache, versions, dt_s);
        #[cfg(feature = "perf-chrome-trace")]
        drop(coatings_span);
        #[cfg(feature = "perf-chrome-trace")]
        let checks_span = bevy::log::info_span!("forest_building_frost_source_checks").entered();
        let dead = self
            .sources
            .iter()
            .filter(|&(&e, s)| !current(w, d, e, s))
            .map(|(&e, _)| e)
            .collect::<Vec<_>>();
        for e in dead {
            if let Some(s) = self.sources.remove(&e) {
                Self::release(w, e, s);
            }
        }
        self.ignored.retain(|e| w.get_entity(*e).is_ok());
        let mut total = self
            .sources
            .values()
            .map(|s| s.vertices.len())
            .sum::<usize>();
        #[cfg(feature = "perf-chrome-trace")]
        drop(checks_span);
        #[cfg(feature = "perf-chrome-trace")]
        let register_span = bevy::log::info_span!("forest_building_frost_source_registration").entered();
        for read in reads {
            let e = read.geometry.mesh;
            if read.revision != Some(stamp.revision)
                || read.presentation_stamp != Some(stamp)
                || !self.wants_source_read(read.geometry.id, e, stamp.revision)
            {
                continue;
            }
            if self.sources.len() >= MAX_SOURCES || total >= MAX_TOTAL_VERTICES {
                out.deferred += 1;
                continue;
            }
            match prepare(w, d, frame, read) {
                Ok(s) => {
                    if total + s.vertices.len() > MAX_TOTAL_VERTICES {
                        out.deferred += 1;
                        continue;
                    }
                    total += s.vertices.len();
                    self.sources.insert(e, s);
                    out.registered += 1;
                }
                Err(PrepareError::Unsupported) => {
                    self.ignored.insert(e);
                    out.unsupported += 1;
                }
                Err(_) => out.deferred += 1,
            }
        }
        #[cfg(feature = "perf-chrome-trace")]
        drop(register_span);
        #[cfg(feature = "perf-chrome-trace")]
        let animate_span = bevy::log::info_span!("forest_building_frost_deform_publish").entered();
        let mut frame_work = 0;
        let mut trees = BTreeMap::<DecorId,MarkTree>::new();
        for (&e, s) in &mut self.sources {
            let version = versions.get(&s.id).copied();
            let mut dirty = s.applied_version != version;
            let local = (!s.fresh && dirty).then(||indexed.as_ref()?.changed_from(s.id,s.applied_version)).flatten();
            if s.refinement_settled && local.is_some_and(|c|!c.touches(s.site_bounds.lo,s.site_bounds.hi)) {
                // A mark on the far wall of the same original house cannot change this
                // roof/trim. Preserve in-flight motion rather than settling or restarting.
                s.applied_version=version;
                dirty=false;
            }
            if !dirty && !s.animating {
                s.fresh = false;
                continue;
            }
            if frame_work + s.vertices.len() > MAX_FRAME_VERTICES {
                out.deferred += 1;
                continue;
            }
            if dirty {
                let old_vertices=s.vertices.len();
                // Any current object mark only applies if it intersects the
                // actual source geometry. For a wide triangle, retain local
                // interior detail via conforming shared-edge subdivision.
                let tree = if s.kind==Kind::Icicle {None} else {Some(
                    trees.entry(s.id).or_insert_with(||MarkTree::new(
                        cache.get(&s.id).map_or(&[][..], Vec::as_slice)))
                )};
                if let Some(tree)=tree.filter(|tree|tree.touches_bounds(s.site_bounds) && s.tris.iter().any(|t|
                    tree.touches(t.map(|i|s.vertices[i as usize].site.object_point_m)))) {
                    if s.kind == Kind::Roof && s.support.is_none() {
                        match build_support(w, d, e, s) {
                            Ok(support) => {
                                s.support = Some(support);
                                support_vertices(s, 0);
                            }
                            Err(PrepareError::Unsupported) => {
                                out.unsupported += 1;
                                continue;
                            }
                            Err(_) => {
                                out.deferred += 1;
                                continue;
                            }
                        }
                    }
                    // A convex clear core encompassing the entire actual
                    // immutable roof site AABB proves every triangle. No
                    // subdivision can improve that target; do not reserve
                    // its worst-case split budget just to discover no edges.
                    // Targets are still obtained from the confirmed reader
                    // and paired support still uses the original exact mesh.
                    if s.kind!=Kind::Roof||!tree.clears_bounds(s.site_bounds) {
                        if total + MAX_VERTICES <= MAX_TOTAL_VERTICES
                            && frame_work + MAX_VERTICES <= MAX_FRAME_VERTICES
                        {
                            let added = refine(s, tree);
                            out.refined_vertices += added;
                            total += added;
                        } else {
                            out.deferred += 1;
                            continue;
                        }
                    }
                }
                update_targets(s, marks, local,old_vertices);
                // On an LOD/revisit/restore the confirmed state is already
                // historical: install its settled shape without re-freezing
                // then replaying the old thaw animation.
                if s.fresh {
                    let changed = s.vertices.iter().any(|v| v.target != 1.);
                    for v in &mut s.vertices {
                        v.shown = v.target;
                    }
                    s.animating = changed;
                }
                s.fresh = false;
                s.applied_version = version;
            }
            if !s.animating {
                continue;
            }
            frame_work += s.vertices.len();
            let step = dt_s.min(0.1) / THAW_SECONDS;
            let mut moving = false;
            for v in &mut s.vertices {
                v.shown += (v.target - v.shown).clamp(-step, step);
                if (v.target - v.shown).abs() < 1e-6 {
                    v.shown = v.target;
                }
                moving |= v.shown != v.target;
            }
            let result = w.resource_scope(|world, mut assets: Mut<Assets<Mesh>>| {
                // This per-source generated Mesh belongs solely to this
                // owner. Revoke before any mutable access, including failure.
                world.entity_mut(e).remove::<(ContactGeometryEpoch,PublishedContactBounds)>();
                let generation=s.bounds_generation.checked_add(1);
                if let Some(g)=generation{s.bounds_generation=g;}
                let owned = match &s.owned {
                    Some(h) => h.clone(),
                    None => {
                        let h=assets.add(Mesh::new(PrimitiveTopology::TriangleList,
                            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD));
                        s.owned=Some(h.clone());
                        h
                    }
                };
                let mut asset=assets.get_mut(&owned)?;
                let (removed,aabb)=mesh_for(s,&mut asset);
                let live_positions=positions(&asset)?;
                let Some(Indices::U32(mesh_indices))=asset.indices() else { return None };
                let (mut rest,mut live,mut rendered_indices)=world.get_mut::<DeformedObjectRestMap>(e)
                    .map(|mut m|m.take_frame_buffers()).unwrap_or_default();
                rest.clear();rest.extend(s.vertices.iter().map(|v|v.site.model_point));
                live.clear();live.extend_from_slice(live_positions);
                rendered_indices.clear();rendered_indices.extend_from_slice(mesh_indices);
                let map=DeformedObjectRestMap::new(s.geometry,s.original.id(),owned.id(),rest,live,rendered_indices);
                let proof=if map.is_some(){
                    generation.zip(aabb).and_then(|(g,b)|PublishedContactBounds::capture(owned.id(),&asset,g,b))
                }else{None};
                Some((owned,removed,aabb,map,proof))
            });
            let Some((owned,removed,aabb,map,proof))=result else {
                out.deferred+=1;
                continue;
            };
            let all_clear=removed==s.tris.len();
            let mut ent = w.entity_mut(e);
            ent.insert((Mesh3d(owned), DeformedObjectMesh));
            let mapped = map.is_some();
            if let Some(map) = map {
                ent.insert(map);
            } else {
                ent.remove::<DeformedObjectRestMap>();
                out.deferred += 1;
            }
            if let Some(aabb) = aabb {
                ent.insert(aabb);
            } else {
                ent.remove::<Aabb>();
            }
            if let Some(proof)=proof{ent.insert(proof);}
            if all_clear {
                ent.insert((Visibility::Hidden, SceneContactTag::Ignore));
                s.hidden_by_us = true;
            } else {
                if s.hidden_by_us {
                    ent.insert(Visibility::Inherited);
                    s.hidden_by_us = false;
                }
                ent.insert(if mapped {
                    SceneContactTag::SnowSurface(e.to_bits())
                } else {
                    SceneContactTag::SolidBlocker
                });
            }
            s.animating = moving;
            out.updated += 1;
            out.removed_triangles += removed;
        }
        #[cfg(feature = "perf-chrome-trace")]
        drop(animate_span);
        out.known = self.sources.len();
        out.vertices = total;
        for s in self.sources.values() {
            match s.kind {
                Kind::Roof => out.roofs += 1,
                Kind::Icicle => out.icicles += 1,
                Kind::Deposit => {}
            }
            out.owned_meshes += usize::from(s.owned.is_some());
            out.paired_support_vertices += s.paired_vertices;
            out.authored_datum_vertices += s.authored_fallback_vertices;
        }
        out
    }
}

#[cfg(test)]
mod mark_bounds_tests {
    use super::*;
    #[test]
    fn mark_bvh_matches_original_aabb_including_exact_seams() {
        let rows: Vec<_>=(0..51).map(|i| ObjectMarkEntry{
            id:DecorId::Vegetation(crate::layout::VegetationId(1)),
            point_m:Vec3::new((i%5) as f32,(i%3) as f32,(i/5) as f32),radius_m:if i%3==0{0.8}else{0.12},
        }).collect();
        let tree=MarkTree::new(&rows);
        for m in &rows {
            let r=Vec3::new(m.radius_m,m.radius_m.min(0.42),m.radius_m);
            for p in [m.point_m-r,m.point_m+r,m.point_m+Vec3::splat(1.7),Vec3::splat(-99.)] {
                for tri in [[p;3],[p,p+Vec3::X*0.31,p+Vec3::Z*0.31]] {
                    let lo=tri[0].min(tri[1]).min(tri[2]); let hi=tri[0].max(tri[1]).max(tri[2]);
                    let reference=rows.iter().any(|m|{
                        let r=Vec3::new(m.radius_m,m.radius_m.min(0.42),m.radius_m);
                        (lo.cmple(m.point_m+r)&hi.cmpge(m.point_m-r)).all()
                    });
                    assert_eq!(tree.touches(tri),reference);
                    let detail=rows.iter().filter(|m|overlaps(tri,m))
                        .map(|m|(m.radius_m*0.25).min(DETAIL_M)).fold(f32::INFINITY,f32::min);
                    assert_eq!(tree.min_detail(tri),detail);
                }
            }
        }
        assert!(!MarkTree::new(&[]).touches([Vec3::ZERO;3]));
    }

    #[test]
    fn one_convex_clear_core_certifies_interior_but_not_union_of_corner_marks() {
        let id=DecorId::Vegetation(crate::layout::VegetationId(1));
        let tri=[Vec3::new(-0.44,0.,0.),Vec3::new(0.44,0.,0.),Vec3::new(0.,0.,0.39)];
        let m=ObjectMarkEntry{id,point_m:Vec3::ZERO,radius_m:1.};
        let mark=(m.point_m,m.radius_m);
        let tree=MarkTree::new(&[m]);
        assert!(tree.clears_triangle(tri));
        assert!(tree.clears_bounds(MarkBox::from_tri(tri)));
        for i in 0..=128{
            for j in 0..=128-i{
                let u=i as f32/128.;let v=j as f32/128.;
                let p=tri[0]*(1.-u-v)+tri[1]*u+tri[2]*v;
                assert_eq!(clear_core_reference::coverage(&[mark],p),0.);
            }
        }
        let corners=tri.map(|point_m|ObjectMarkEntry{id,point_m,radius_m:0.1});
        let corner_marks=corners.each_ref().map(|m|(m.point_m,m.radius_m));
        let union=MarkTree::new(&corners);
        assert!(tri.iter().all(|p|clear_core_reference::coverage(&corner_marks,*p)==0.));
        assert!(clear_core_reference::coverage(&corner_marks,(tri[0]+tri[1]+tri[2])/3.)>0.);
        assert!(!union.clears_triangle(tri));
        assert!(!union.clears_bounds(MarkBox::from_tri(tri)));
    }

    #[test]
    fn clear_core_margin_keeps_refining_mixed_boundary_and_handles_large_coordinates() {
        let id=DecorId::Vegetation(crate::layout::VegetationId(1));
        let center=Vec3::new(4095.,-4095.,4095.);
        let m=ObjectMarkEntry{id,point_m:center,radius_m:0.1};
        let mark=(m.point_m,m.radius_m);
        let tree=MarkTree::new(&[m]);
        let tri=[center+Vec3::new(-0.045,0.,0.),center+Vec3::new(0.044,0.,0.),
            center+Vec3::new(0.,0.03,0.)];
        assert!(tree.clears_triangle(tri));
        let mut tris=vec![tri];
        for _ in 0..7{
            tris=tris.into_iter().flat_map(|[a,b,c]|{
                let [ab,bc,ca]=[(a+b)*0.5,(b+c)*0.5,(c+a)*0.5];
                [[a,ab,ca],[ab,b,bc],[ca,bc,c],[ab,bc,ca]]
            }).collect();
        }
        assert!(tris.iter().flatten().all(|p|clear_core_reference::coverage(&[mark],*p)==0.));
        let mixed=[tri[0],tri[1],center+Vec3::new(0.095,0.,0.)];
        assert!(tree.touches(mixed));
        assert!(!tree.clears_triangle(mixed));
        assert!(clear_core_reference::coverage(&[mark],mixed[2])>0.);
    }
}

#[cfg(test)]
mod performance_tests {
    use super::*;

    fn fixture_site(p: Vec3) -> ObjectFrostSite {
        ObjectFrostSite {
            id: DecorId::Building(crate::preview_world_placements::PlacementId {
                seed: 1, village: crate::layout::VillageId(1), slot: 1,
            }),
            surface: ObjectSurface::BuildingShell,
            model_point: p.as_dvec3(), object_point_m: p, body_point: p.as_dvec3(),
        }
    }
    fn vertex(p:Vec3)->Vertex {
        Vertex { p, n:Vec3::Y, uv:p.xz(), tangent:Vec3::X.extend(-1.), site:fixture_site(p),
            support_y:0.,shown:1.,target:1. }
    }

    fn roof_fixture(points:&[Vec3],tris:Vec<[u32;3]>)->Source{
        let id=fixture_site(Vec3::ZERO).id;
        let entity=Entity::PLACEHOLDER;
        let lo=points.iter().copied().fold(Vec3::splat(f32::INFINITY),Vec3::min);
        let hi=points.iter().copied().fold(Vec3::splat(f32::NEG_INFINITY),Vec3::max);
        Source{id,root:entity,scene:entity,geometry:ActiveObjectGeometry{id,
            lod:crate::global_decor_stream::DecorLod::Lod0,surface:ObjectSurface::BuildingShell,
            root:entity,slot:entity,scene:entity,mesh:entity},original:Handle::default(),
            original_tag:None,original_visibility:None,original_aabb:None,fresh:false,owned:None,
            kind:Kind::Roof,label:"Frost_Dach_fixture".into(),mesh_to_plane:Affine3A::IDENTITY,
            root_to_plane:Affine3A::IDENTITY,plane_to_mesh:Affine3A::IDENTITY,
            vertices:points.iter().copied().map(vertex).collect(),
            site_bounds:MarkBox{lo,hi,detail:f32::INFINITY,clear:None},tris,rest_face_normals:Vec::new(),
            support:None,authored_fallback_vertices:0,paired_vertices:0,applied_version:None,
            animating:false,hidden_by_us:false,bounds_generation:0,refinement_settled:true}
    }

    #[test]
    fn wholly_clear_roof_stays_coarse_but_adjacent_mixed_edge_is_conforming(){
        let points=[Vec3::new(-0.4,0.15,0.),Vec3::new(0.4,0.15,0.),
            Vec3::new(0.,0.15,0.25),Vec3::new(0.,0.15,-0.9)];
        let marks=[ObjectMarkEntry{id:fixture_site(Vec3::ZERO).id,point_m:Vec3::new(0.,0.15,0.),radius_m:1.}];
        let tree=MarkTree::new(&marks);
        let mut coarse=roof_fixture(&points[..3],vec![[0,1,2]]);
        assert!(tree.clears_bounds(coarse.site_bounds));
        assert_eq!(refine(&mut coarse,&tree),0);
        assert_eq!(coarse.tris,vec![[0,1,2]]);
        let mut boundary=roof_fixture(&points,vec![[0,1,2],[1,0,3]]);
        assert!(!tree.clears_bounds(boundary.site_bounds));
        assert!(refine(&mut boundary,&tree)>0);
        // Every segment of the original shared geometric edge must still
        // have two incident triangles, even though only one side needs detail.
        let mut shared=BTreeMap::<Edge,usize>::new();
        for t in &boundary.tris{
            for k in 0..3{
                let [a,b]=[boundary.vertices[t[k]as usize].p,boundary.vertices[t[(k+1)%3]as usize].p];
                if a.z==0.&&b.z==0.{*shared.entry(edge_key(a,b)).or_default()+=1;}
            }
        }
        assert!(shared.len()>1&&shared.values().all(|&n|n==2));
        for v in &boundary.vertices{
            assert_eq!(v.uv,v.p.xz());assert_eq!(v.n,Vec3::Y);assert_eq!(v.tangent,Vec3::X.extend(-1.));
        }
    }

    #[test]
    fn fully_clear_mesh_keeps_actual_projected_vertex_buffers_without_face_work(){
        let points=[Vec3::new(-0.4,0.15,0.),Vec3::new(0.4,0.15,0.),Vec3::new(0.,0.15,0.25)];
        let mut source=roof_fixture(&points,vec![[0,1,2]]);
        for v in &mut source.vertices{v.shown=0.;v.target=0.;}
        let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::MAIN_WORLD);
        let (removed,bounds)=mesh_for(&mut source,&mut mesh);
        assert_eq!(removed,1);assert!(bounds.is_some());
        assert!(source.rest_face_normals.is_empty());
        assert!(mesh.indices().unwrap().iter().next().is_none());
        let expected=points.map(|p|Vec3::new(p.x,0.,p.z).to_array());
        assert_eq!(positions(&mesh).unwrap(),&expected);
        assert!(matches!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL),Some(VertexAttributeValues::Float32x3(v)) if v==&vec![Vec3::Y.to_array();3]));
        assert!(matches!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT),Some(VertexAttributeValues::Float32x4(v)) if v==&vec![Vec3::X.extend(-1.).to_array();3]));
        assert!(matches!(mesh.attribute(Mesh::ATTRIBUTE_UV_0),Some(VertexAttributeValues::Float32x2(v)) if v.as_slice()==&points.map(|p|p.xz().to_array())));
        // A later visible rebuild must recreate the rest-face cache instead
        // of retaining the clear fast path's omitted work.
        for v in &mut source.vertices{v.shown=1.;v.target=1.;}
        let(removed,_)=mesh_for(&mut source,&mut mesh);
        assert_eq!(removed,0);assert_eq!(source.rest_face_normals.len(),1);
        assert_eq!(mesh.indices().unwrap().iter().collect::<Vec<_>>(),vec![0,1,2]);
        assert_eq!(positions(&mesh).unwrap(),&points.map(|p|p.to_array()));
    }

    #[test]
    fn immutable_mesh_site_cross_check_keeps_original_local_anchor_and_rejects_stale_geometry() {
        let frame=LocalFrame::from_axes(DVec3::new(0.,2000.,0.),DVec3::X,DVec3::Y,DVec3::Z).unwrap();
        let mut pose=DecorBodyPose::from_frame(frame);
        pose.origin+=DVec3::new(2.,0.4,3.);
        pose.scale=Vec3::splat(1.2);
        let local=Transform::from_xyz(0.1,0.2,0.3);
        let root_from_mesh=local.compute_affine();
        let global=GlobalTransform::from(pose.transform(frame)).mul_transform(local);
        let witness=fixture_site(Vec3::ZERO);
        for p in [Vec3::ZERO,Vec3::new(2.4,0.1,-3.),Vec3::new(-1.,0.4,5.)] {
            let site=checked_rest_site(witness,pose,frame,&global,root_from_mesh,p).unwrap();
            let expected=root_from_mesh.transform_point3(p).as_dvec3();
            assert_eq!(site.model_point,expected);
            assert_eq!(site.object_point_m,(expected*pose.scale.as_dvec3()).as_vec3());
            assert!(site.body_point.distance(frame.local_to_body(global.transform_point(p).as_dvec3()))<=0.001);
            assert_eq!(site.id,witness.id);
            assert_eq!(site.surface,witness.surface);
        }
        let stale=GlobalTransform::from(pose.transform(frame)).mul_transform(Transform::from_xyz(0.11,0.2,0.3));
        assert_eq!(checked_rest_site(witness,pose,frame,&stale,root_from_mesh,Vec3::ZERO),Err(PrepareError::Pending));
        assert_eq!(checked_rest_site(witness,pose,frame,&global,root_from_mesh,Vec3::splat(f32::NAN)),Err(PrepareError::Pending));
    }

    #[test]
    fn new_midpoint_support_matches_full_rescan_without_retouching_existing_vertices() {
        let support=Support {
            base:Entity::PLACEHOLDER,sources:Vec::new(),witnesses:Vec::new(),
            triangles:vec![[Vec3::new(0.,0.2,0.),Vec3::new(0.,0.2,1.),Vec3::new(1.,0.2,0.)]],
            bins:[((0,0),vec![0]),((1,0),vec![0])].into_iter().collect(),ylo:0.,yhi:1.,
        };
        let mut incremental=vec![vertex(Vec3::new(0.1,0.3,0.1)),vertex(Vec3::new(0.3,0.3,0.1)),vertex(Vec3::new(2.,0.3,2.))];
        let (a,b)=resolve_support_vertices(&support,Affine3A::IDENTITY,&mut incremental);
        assert_eq!((a,b),(2,1));
        let middle=incremental[0].midpoint(incremental[1]);
        incremental.push(middle);
        let (c,d)=resolve_support_vertices(&support,Affine3A::IDENTITY,&mut incremental[3..]);
        let mut full=incremental.clone();
        let all=resolve_support_vertices(&support,Affine3A::IDENTITY,&mut full);
        assert_eq!((a+c,b+d),all);
        assert_eq!(all,(3,1));
        assert!(incremental.iter().zip(full.iter()).all(|(a,b)|a.support_y==b.support_y));
    }

    #[test]
    fn source_bounds_broadphase_keeps_inclusive_seams_but_rejects_distant_primitive() {
        let m=ObjectMarkEntry{id:fixture_site(Vec3::ZERO).id,point_m:Vec3::ZERO,radius_m:0.25};
        let tree=MarkTree::new(&[m]);
        assert!(!tree.touches_bounds(MarkBox{lo:Vec3::splat(1.),hi:Vec3::splat(2.),detail:f32::INFINITY,clear:None}));
        assert!(tree.touches_bounds(MarkBox{lo:Vec3::new(0.25,0.,0.),hi:Vec3::new(0.5,0.1,0.1),detail:f32::INFINITY,clear:None}));
    }
}
