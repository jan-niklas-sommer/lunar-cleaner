//! Exact shared E281 vegetation snow-cap geometry. No scene/gameplay state.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::{borrow::Cow, collections::{BTreeMap, BTreeSet, HashMap}};
#[path = "object_frost_marks.rs"]
mod object_frost_marks;
use object_frost_marks::coat_radius;
#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub(crate) p: [Vec3; 3],
    pub(crate) normal: Vec3,
    pub(crate) area: f32,
}
impl Face {
    pub(crate) fn new(p: [Vec3; 3]) -> Option<Self> {
        let v = (p[1] - p[0]).cross(p[2] - p[0]);
        let length = v.length();
        if !length.is_finite() || length < 0.000002 {
            return None;
        }
        Some(Self {
            p,
            normal: v / length,
            area: length * 0.5,
        })
    }
    pub(crate) fn centre(self) -> Vec3 {
        (self.p[0] + self.p[1] + self.p[2]) / 3.
    }
}
#[derive(Clone, Copy)]
pub(crate) struct SnowStyle {
    pub(crate) tree: bool,
    pub(crate) grid: f32,
    pub(crate) cap: usize,
    pub(crate) depth: f32,
}
/// Caps get finer with the level: a cushion per leaf near the camera, closed
/// deposits on the large faces far away.
pub(crate) fn style(stem: &str, tree: bool, lod: usize) -> SnowStyle {
    let short = ["grass", "tuft", "lichen", "moss_patch"]
        .iter()
        .any(|k| stem.contains(k));
    let hard = [
        "dead_tree",
        "fallen_log",
        "root_stump",
        "stone",
        "boulder",
        "basalt",
    ]
    .iter()
    .any(|k| stem.contains(k));
    if tree {
        SnowStyle {
            tree,
            grid: 0.32,
            cap: [4400, 1100, 170][lod],
            depth: if hard {
                [0.05, 0.055, 0.06][lod]
            } else {
                [0.030, 0.042, 0.07][lod]
            },
        }
    } else {
        SnowStyle {
            tree,
            grid: if short { 0.075 } else { 0.13 },
            cap: if short {
                [220, 60, 14][lod]
            } else {
                [1400, 320, 40][lod]
            },
            depth: if short {
                [0.010, 0.014, 0.022][lod]
            } else if hard {
                [0.045, 0.05, 0.055][lod]
            } else {
                [0.016, 0.024, 0.04][lod]
            },
        }
    }
}
fn cell(p: Vec3, origin: Vec3, step: f32) -> (i32, i32) {
    (
        ((p.x - origin.x) / step).floor() as i32,
        ((p.z - origin.z) / step).floor() as i32,
    )
}
fn drift(p: Vec3) -> f32 {
    // Smooth nonperiodic-looking deposits, continuous across adjoining faces.
    ((p.x * 2.7 + p.z * 1.9 + p.y * 3.1).sin() * 0.49
        + (p.x * 4.3 - p.z * 3.7 + p.y * 2.2).cos() * 0.31
        + (p.x * 0.43 + p.z * 0.83 - p.y * 5.7).sin() * 0.20)
        .clamp(-1., 1.)
}
/// Upward faces of one level in plant space, without those buried in the crown.
/// Plants only turn around Y and scale evenly, so every instance shares them.
/// The second value is how far the face lies below the local crown surface.
pub(crate) fn exposed_faces(faces: Vec<Face>, style: SnowStyle) -> Vec<(Face, f32)> {
    // A height field of actual upward source triangle samples rejects internal
    // faces inside dense crowns. It is local to each plant and never world voxels.
    let mut ceiling = HashMap::<(i32, i32), f32>::new();
    for f in &faces {
        for p in f.p.into_iter().chain([f.centre()]) {
            ceiling
                .entry(cell(p, Vec3::ZERO, style.grid))
                .and_modify(|h| *h = h.max(p.y))
                .or_insert(p.y);
        }
    }
    let tolerance = if style.tree { 0.46 } else { 0.19 };
    faces
        .into_iter()
        .filter_map(|f| {
            let p = f.centre();
            let top = *ceiling
                .get(&cell(p, Vec3::ZERO, style.grid))
                .unwrap_or(&p.y);
            (top - p.y <= tolerance).then_some((f, top - p.y))
        })
        .collect()
}
pub(crate) fn choose_faces(
    shared: &[(Face, f32)],
    at: &GlobalTransform,
    style: SnowStyle,
) -> Vec<Face> {
    let mut exposed: Vec<(f32, usize, Face)> = shared
        .iter()
        .enumerate()
        .filter_map(|(index, (f, below))| {
            let d = drift(at.transform_point(f.centre()));
            if d < -0.48 {
                return None;
            }
            let f = Face::new(f.p.map(|p| at.transform_point(p)))?;
            // Coherent snowdrift preference + actual slope/exposure. Tiny birch
            // triangles are retained; selecting connected deposits matters more than
            // an arbitrary min-size threshold.
            let score =
                d * 0.52 + f.normal.y * 0.48 + (f.area.sqrt().min(0.5)) * 0.16 - below * 0.42;
            Some((score, index, f))
        })
        .collect();
    // Same deterministic stable score ordering (source index breaks ties), but
    // only sort the selected top K instead of every exposed source face.
    let order = |a: &(f32, usize, Face), b: &(f32, usize, Face)|
        b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
    if exposed.len() > style.cap {
        exposed.select_nth_unstable_by(style.cap, order);
        exposed.truncate(style.cap);
    }
    exposed.sort_unstable_by(order);
    exposed.into_iter().map(|(_, _, f)| f).collect()
}

pub(crate) fn extract(mesh: &Mesh, transform: &Affine3A, style: SnowStyle, result: &mut Vec<Face>) {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    // Transform each shared source vertex only once, into plant space.
    let world: Vec<_> = positions
        .iter()
        .map(|p| transform.transform_point3(Vec3::from_array(*p)))
        .collect();
    let indices: Vec<_> = mesh
        .indices()
        .map_or_else(|| (0..world.len()).collect(), |i| i.iter().collect());
    for idx in indices.chunks_exact(3) {
        if idx.iter().any(|&i| i >= world.len()) {
            continue;
        }
        let Some(f) = Face::new([world[idx[0]], world[idx[1]], world[idx[2]]]) else {
            continue;
        };
        let p = f.centre();
        if f.normal.y >= if style.tree { 0.36 } else { 0.25 }
            && p.y >= if style.tree { 0.26 } else { 0.025 }
            && f.area >= 0.000006
        {
            result.push(f);
        }
    }
}

// Retain the established cap texture density. The original source PNGs
// are shared with other snow surfaces; no second texture set is generated.
const CAP_UV_SCALE: f32 = 1.8;

fn cap_top_tangent(normal: Vec3) -> Vec4 {
    // U = model X, V = model Z. n x Z is dP/dU at fixed Z for the
    // upward cap chart. The existing top normals are finite and upward.
    let t = normal.cross(Vec3::Z).try_normalize()
        .or_else(|| normal.cross(Vec3::X).try_normalize()).unwrap_or(Vec3::X);
    t.extend(-1.) // n x tangent points opposite increasing model Z
}

#[derive(Clone, Copy)]
pub(crate) struct Anchor {
    pub(crate) base: Vec3,
    pub(crate) direction: Vec3,
    pub(crate) depth: f32,
    pub(crate) normal: Vec3,
    // Immutable render chart: the animated melt never regenerates UVs or
    // tangents from flattened (and potentially degenerate) triangles.
    uv: Vec2,
    tangent: Vec4,
    skirt: bool,
    pub(crate) color: [f32; 3],
    pub(crate) shown: f32,
    pub(crate) target: f32,
}
impl Anchor {
    pub(crate) fn covering(self) -> bool { self.shown > 0.0001 }
    pub(crate) fn position(self) -> [f32; 3] {
        (self.base + self.direction * (self.depth * self.shown)).to_array()
    }
    pub(crate) fn rgba(self) -> [f32; 4] {
        [
            self.color[0],
            self.color[1],
            self.color[2],
            if self.covering() { 1. } else { 0. },
        ]
    }
}
#[derive(Default)]
pub(crate) struct Surface {
    pub(crate) owner: Option<u64>,
    pub(crate) anchors: Vec<Anchor>,
    pub(crate) indices: Vec<u32>,
}
#[derive(Clone, Copy)]
struct SupportVertex {
    pub(crate) p: Vec3,
    n: Vec3,
}
fn point_key(p: Vec3) -> (i32, i32, i32) {
    let p = (p * 10_000.).round().as_ivec3();
    (p.x, p.y, p.z)
}
pub(crate) fn anchor(
    p: Vec3,
    n: Vec3,
    normal: Vec3,
    depth: f32,
    frost: impl Fn(f32, f32) -> f32,
) -> Anchor {
    // Cool shadow blue to warmer creamy snow; source texture supplies fine
    // snowgrain. Spatial drift changes thickness and colour, not opacity.
    let d = drift(p);
    let shown = frost(p.x, p.z).clamp(0., 1.);
    Anchor {
        base: p,
        direction: n,
        depth: depth * (0.78 + 0.22 * d),
        normal,
        uv: p.xz() * CAP_UV_SCALE,
        tangent: cap_top_tangent(normal),
        skirt: false,
        color: [0.91 + 0.045 * d, 0.945 + 0.025 * d, 0.985 - 0.02 * d],
        shown,
        target: shown,
    }
}
pub(crate) fn surface(
    faces: &[Face],
    depth: f32,
    frost: impl Fn(f32, f32) -> f32 + Copy,
) -> Surface {
    // Weld the actual adjoining triangles before extruding: continuous snow on
    // a leaf clump rather than hundreds of disconnected triangular sprinkles.
    let mut points = Vec::<SupportVertex>::new();
    let mut keys = HashMap::<(i32, i32, i32), u32>::new();
    let mut indices = Vec::new();
    let mut edges = BTreeMap::<(u32, u32), (u32, u32, u32)>::new();
    for f in faces {
        let mut tri = [0u32; 3];
        for (i, p) in f.p.into_iter().enumerate() {
            let k = point_key(p);
            let ix = *keys.entry(k).or_insert_with(|| {
                points.push(SupportVertex { p, n: Vec3::ZERO });
                (points.len() - 1) as u32
            });
            points[ix as usize].n += f.normal * f.area.sqrt();
            tri[i] = ix;
        }
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
            continue;
        }
        indices.extend(tri);
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let edge = edges.entry((a.min(b), a.max(b))).or_insert((0, a, b));
            edge.0 += 1;
        }
    }
    for p in &mut points {
        p.n = p.n.normalize_or_zero();
        if p.n.y < 0.1 {
            p.n = Vec3::Y
        }
    }
    let mut anchors: Vec<_> = points
        .iter()
        .map(|p| anchor(p.p, p.n, p.n, depth, frost))
        .collect();
    // Only the outside boundary needs a skirt. Base vertices are on the
    // actual leaf support, never hovering. The cap collapses to zero thickness.
    for (_, (count, a, b)) in edges {
        if count != 1 {
            continue;
        }
        let a = points[a as usize];
        let b = points[b as usize];
        let normal = (b.p - a.p).cross((a.n + b.n) * 0.5).normalize_or_zero();
        if normal.length_squared() < 0.5 {
            continue;
        }
        let j = anchors.len() as u32;
        let mut quad = [
            anchor(a.p, a.n, normal, depth, frost),
            anchor(b.p, b.n, normal, depth, frost),
            anchor(a.p, a.n, normal, 0., frost),
            anchor(b.p, b.n, normal, 0., frost),
        ];
        // Preserve the exact top-rim UV on the duplicated skirt vertices.
        // Continue down the real full-depth edge on the outside of that UV
        // chart, rather than giving top/bottom the same projected XZ UV.
        // normal = edge x average extrusion, so B = normal x edge points
        // along extrusion. The top's UV winding is mirrored (w=-1); carry
        // that same winding into the skirt chart, without Mikk generation on
        // the zero-thickness runtime melt or on the duplicate rim vertices.
        let edge = b.p - a.p;
        let along = edge.normalize(); // existing nonzero cross above guarantees it
        let across = normal.cross(along).normalize();
        let xz = edge.xz();
        let (exterior, tangent, top_a, top_b) = if xz.length_squared() > 1e-12 {
            let eu = xz.normalize();
            let extrusion_uv = Vec2::new(eu.y, -eu.x);
            let t = (along * (edge.length() / xz.length()) * eu.x
                + across * extrusion_uv.x).normalize_or(along);
            (-extrusion_uv, t, quad[0].uv, quad[1].uv)
        } else {
            // Valid upward support normally prevents a vertical edge. Keep
            // even an exceptional nearly vertical rim chart nondegenerate:
            // metric edge-local U, mirrored V; no geometry/alpha changes.
            (Vec2::Y, along,
                Vec2::new(a.p.dot(along), -a.p.dot(across)) * CAP_UV_SCALE,
                Vec2::new(b.p.dot(along), -b.p.dot(across)) * CAP_UV_SCALE)
        };
        quad[0].uv = top_a;
        quad[1].uv = top_b;
        quad[2].uv = top_a + exterior * (quad[0].depth * CAP_UV_SCALE);
        quad[3].uv = top_b + exterior * (quad[1].depth * CAP_UV_SCALE);
        for v in &mut quad {
            v.skirt = true;
            v.tangent = tangent.extend(-1.);
        }
        anchors.extend(quad);
        indices.extend([j, j + 2, j + 1, j + 1, j + 2, j + 3]);
    }
    Surface {
        anchors,
        indices,
        owner: None,
    }
}

// Skirt vertices deliberately have different normals but coincide with the
// top rim. Group a shared edge by its immutable base and full extrusion, not
// by its current animated position or just its render-vertex indices.
fn geometry_key(a: Anchor) -> [u32; 6] {
    let p = a.base.to_array();
    let e = (a.direction * a.depth).to_array();
    [p[0], p[1], p[2], e[0], e[1], e[2]].map(|x| if x == 0. { 0 } else { x.to_bits() })
}
fn geometry_vertex(aliases: &mut HashMap<[u32; 6], u32>, a: Anchor) -> u32 {
    let next = aliases.len() as u32;
    *aliases.entry(geometry_key(a)).or_insert(next)
}
type EdgeKey = (u32, u32);
type EdgeUsers = HashMap<EdgeKey, BTreeSet<(usize, usize)>>;
fn edge_key(a: u32, b: u32) -> EdgeKey {
    (a.min(b), a.max(b))
}
fn shared_edge(ids: [u32; 3], k: usize, logical: &[u32]) -> EdgeKey {
    edge_key(logical[ids[k] as usize], logical[ids[(k + 1) % 3] as usize])
}
fn register_triangle(users: &mut EdgeUsers, logical: &[u32], i: usize, ids: [u32; 3]) {
    for k in 0..3 {
        users.entry(shared_edge(ids, k, logical)).or_default().insert((i, k));
    }
}
fn unregister_triangle(users: &mut EdgeUsers, logical: &[u32], i: usize, ids: [u32; 3]) {
    for k in 0..3 {
        let key = shared_edge(ids, k, logical);
        if let Some(incident) = users.get_mut(&key) {
            incident.remove(&(i, k));
            if incident.is_empty() {
                users.remove(&key);
            }
        }
    }
}
fn midpoint(l: Anchor, r: Anchor) -> Anchor {
    let offset = (l.direction * l.depth + r.direction * r.depth) * 0.5;
    let normal = (l.normal + r.normal).normalize_or(l.normal);
    // Render-index edges stay within a single chart even when the geometric
    // fan also contains the separate skirt rim. Interpolate UV exactly; the
    // second render chart keeps its own normal/tangent, no topology aliasing.
    debug_assert_eq!(l.skirt, r.skirt);
    let tangent = if l.skirt {
        let t = l.tangent.truncate() + r.tangent.truncate();
        (t - normal * normal.dot(t)).normalize_or(l.tangent.truncate()).extend(-1.)
    } else {cap_top_tangent(normal)};
    Anchor {
        base: (l.base + r.base) * 0.5,
        normal,
        uv: (l.uv + r.uv) * 0.5,
        tangent,
        skirt: l.skirt,
        depth: offset.length(),
        direction: offset.normalize_or(l.direction),
        color: std::array::from_fn(|i| (l.color[i] + r.color[i]) * 0.5),
        shown: (l.shown + r.shown) * 0.5,
        target: (l.target + r.target) * 0.5,
    }
}

// Only the visual transition needs smaller triangles. If a single confirmed
// mark contains all three support vertices in its zero-coverage core, convexity
// proves every interpolated base sample is also zero. The same test applies to
// the full-depth surface. Keep a conservative floating-point margin at 0.65.
// This is an optimization of presentation geometry, not a coverage mutation.
fn refinement_edge(anchors: &[Anchor], ids: [u32; 3], marks: &[(Vec3, f32)]) -> Option<usize> {
    let vertices = ids.map(|i| anchors[i as usize]);
    let [a, b, c] = vertices.map(|v| v.base);
    let lo = a.min(b).min(c);
    let hi = a.max(b).max(c);
    let edge = [a.distance_squared(b), b.distance_squared(c), c.distance_squared(a)];
    let k = if edge[0] >= edge[1] && edge[0] >= edge[2] { 0 }
        else if edge[1] >= edge[2] { 1 } else { 2 };
    let mut needed = false;
    for &(p, r) in marks {
        let radius = coat_radius(r);
        if radius.min_element() <= 0. || !radius.is_finite() || !p.is_finite() { continue; }
        let core = 0.6499f32 * 0.6499f32;
        let contains = |q: Vec3| ((q - p) / radius).length_squared() <= core;
        if vertices.iter().all(|v| contains(v.base))
            || vertices.iter().all(|v| contains(v.base + v.direction * v.depth)) {
            return None;
        }
        let step = (r * 0.46).min(0.20);
        needed |= edge[k] > step * step
            && ((p - p.clamp(lo, hi)) / (radius + Vec3::splat(0.075))).length_squared() < 1.;
    }
    needed.then_some(k)
}

impl Surface {
    pub(crate) fn visible_indices(&self) -> Cow<'_, [u32]> {
        // Every vertex uses binary alpha and the material/picker use the same
        // positive mask threshold. A completely masked triangle contributes
        // no pixel or contact. Keep all mixed triangles and their exact chart.
        // CPU surface topology/anchors remain intact for confirmed restore.
        let covering = |tri: &[u32]| tri.iter().any(|&i| self.anchors[i as usize].covering());
        let Some(first_hidden) = self.indices.chunks_exact(3).position(|tri| !covering(tri)) else {
            return Cow::Borrowed(&self.indices);
        };
        let before = first_hidden * 3;
        let mut visible = self.indices[..before].to_vec();
        for tri in self.indices[before + 3..].chunks_exact(3) {
            if covering(tri) { visible.extend_from_slice(tri); }
        }
        // A completely clear object is already hidden at entity level. Keep
        // a valid non-empty GPU mesh buffer for a later same-entity refresh.
        if visible.is_empty() { return Cow::Borrowed(&self.indices); }
        Cow::Owned(visible)
    }

    // Refine only where a real hit crosses a coarse cap. The centre of a
    // large triangle can thaw even if none of its original corners did.
    // Midpoints retain the same leaf support and interpolated extrusion.
    pub(crate) fn refine(&mut self, marks: &[(Vec3, f32)], allowance: usize) -> usize {
        self.refine_progress(marks, allowance).0
    }

    /// Report whether eligible triangles still need refinement. A caller with
    /// a temporary zero budget must retain the work without scanning geometry.
    pub(crate) fn refine_progress(&mut self, marks: &[(Vec3, f32)], allowance: usize) -> (usize, bool) {
        let start = self.anchors.len();
        if marks.is_empty() || allowance == 0 {
            return (0, !marks.is_empty());
        }
        // A settled mark, or one entirely inside the already-dry core, does
        // not need a new topology table or a full index-buffer rewrite.
        if !self.indices.chunks_exact(3).any(|t| {
            refinement_edge(&self.anchors, [t[0], t[1], t[2]], marks).is_some()
        }) {
            return (0, false);
        }
        // Each split is a topology transaction: its entire edge fan (including
        // duplicated rim vertices) is replaced together, or not at all. The
        // next frame therefore cannot see an old unsplit edge beside a midpoint.
        // Build incidence once per call, then update only affected triangles.
        let mut aliases = HashMap::new();
        let mut logical: Vec<u32> = self.anchors.iter().map(|&a| geometry_vertex(&mut aliases, a)).collect();
        let mut triangles: Vec<Option<[u32; 3]>> = self.indices.chunks_exact(3)
            .map(|t| Some([t[0], t[1], t[2]])).collect();
        let mut users = EdgeUsers::new();
        for (i, t) in triangles.iter().enumerate() {
            register_triangle(&mut users, &logical, i, t.unwrap());
        }
        let mut pending = false;
        let mut cursor = 0;
        while cursor < triangles.len() {
            let active = triangles[cursor];
            cursor += 1;
            let Some(ids) = active else { continue };
            let Some(k) = refinement_edge(&self.anchors, ids, marks) else { continue };
            let remaining = allowance - (self.anchors.len() - start);
            if remaining == 0 { pending = true; break; }
            let key = shared_edge(ids, k, &logical);
            let fan: Vec<_> = users[&key].iter().copied().collect();
            // A redundant edge in a degenerate triangle cannot be split as a
            // normal manifold fan. Keep that geometry unchanged rather than
            // applying a partial transaction.
            if fan.windows(2).any(|p| p[0].0 == p[1].0) {
                pending = true;
                continue;
            }
            // Separate normals/UV attributes of a skirt are retained: each
            // distinct render-index edge needs one midpoint. Every incident
            // triangle on that exact edge shares the very same new index.
            let mut mids = BTreeMap::<EdgeKey, u32>::new();
            for &(i, j) in &fan {
                let t = triangles[i].unwrap();
                mids.entry(edge_key(t[j], t[(j + 1) % 3])).or_insert(0);
            }
            if mids.len() > remaining {
                // Defer this complete fan in deterministic refinement order.
                // Do not spend the leftover budget on a later skirt edge
                // while the earlier paired top/rim edge cannot be split.
                pending = true;
                break;
            }
            for (&(u, v), mid) in &mut mids {
                let a = midpoint(self.anchors[u as usize], self.anchors[v as usize]);
                *mid = self.anchors.len() as u32;
                self.anchors.push(a);
                logical.push(geometry_vertex(&mut aliases, a));
            }
            for (i, j) in fan {
                let t = triangles[i].take().unwrap();
                unregister_triangle(&mut users, &logical, i, t);
                let (u, v, w) = (t[j], t[(j + 1) % 3], t[(j + 2) % 3]);
                let mid = mids[&edge_key(u, v)];
                // Preserve winding. Both children are checked again by the
                // deterministic forward cursor; retired triangles are skipped.
                for child in [[u, mid, w], [mid, v, w]] {
                    register_triangle(&mut users, &logical, triangles.len(), child);
                    triangles.push(Some(child));
                }
            }
        }
        self.indices.clear();
        for t in triangles.into_iter().flatten() {
            self.indices.extend(t);
        }
        (self.anchors.len() - start, pending)
    }
}

pub(crate) fn mesh_from_anchors(anchors: &[Anchor], indices: &[u32]) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        anchors.iter().map(|a| a.position()).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        anchors
            .iter()
            .map(|a| a.normal.to_array())
            .collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        anchors
            .iter()
            .map(|a| a.uv.to_array())
            .collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_TANGENT,
        anchors.iter().map(|a| a.tangent.to_array()).collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        anchors.iter().map(|a| a.rgba()).collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(indices.to_vec()))
}

/// Replace only the two animated streams. The immutable UV, tangent, normal
/// and triangle buffers are not reallocated unless actual topology changes.
/// Mesh asset extraction may still upload its buffer; this is a CPU allocation
/// reduction, not a claim of partial GPU upload. Validate both layouts before
/// touching either stream, allowing a full rebuild on malformed/missing mesh.
pub(crate) fn update_animated_mesh(mesh: &mut Mesh, anchors: &[Anchor]) -> bool {
    if !matches!(mesh.attribute(Mesh::ATTRIBUTE_POSITION), Some(VertexAttributeValues::Float32x3(v)) if v.len() == anchors.len())
        || !matches!(mesh.attribute(Mesh::ATTRIBUTE_COLOR), Some(VertexAttributeValues::Float32x4(v)) if v.len() == anchors.len()) {
        return false;
    }
    if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for (p, a) in v.iter_mut().zip(anchors) { *p = a.position(); }
    }
    if let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) {
        for (p, a) in v.iter_mut().zip(anchors) { *p = a.rgba(); }
    }
    true
}

#[cfg(test)]
mod refinement_tests {
    use super::*;

    fn count_edge(cap: &Surface, a: u32, b: u32) -> usize {
        cap.indices.chunks_exact(3).filter(|t| {
            (0..3).any(|k| edge_key(t[k], t[(k + 1) % 3]) == edge_key(a, b))
        }).count()
    }

    fn count_geometric_edge(cap: &Surface, a: [u32; 6], b: [u32; 6]) -> usize {
        cap.indices.chunks_exact(3).filter(|t| {
            (0..3).any(|k| {
                let u = geometry_key(cap.anchors[t[k] as usize]);
                let v = geometry_key(cap.anchors[t[(k + 1) % 3] as usize]);
                (u == a && v == b) || (u == b && v == a)
            })
        }).count()
    }
    #[test]
    fn cap_pbr_chart_stays_finite_on_slope_skirt_and_zero_thickness() {
        let face = Face::new([Vec3::ZERO, Vec3::new(0., 0.4, 2.), Vec3::new(2., 0.3, 0.)]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        assert_eq!(cap.anchors.len(), 15); // unchanged: 3 top vertices + 3 quads
        assert_eq!(cap.indices.len(), 21);
        let assert_charts = |surface: &Surface| {
            for a in &surface.anchors {
                assert!(a.uv.is_finite() && a.tangent.is_finite());
                assert!((a.tangent.truncate().length_squared() - 1.).abs() < 1e-5);
                assert!(a.tangent.truncate().dot(a.normal).abs() < 1e-5);
                assert_eq!(a.tangent.w, -1.);
                if a.skirt && a.depth > 0. {
                    // Separate render vertices at the physical rim maintain
                    // exactly the same texture coordinates as their top.
                    let top = surface.anchors.iter().find(|&&v| !v.skirt && geometry_key(v) == geometry_key(*a));
                    if let Some(top) = top {assert_eq!(a.uv, top.uv);}
                }
            }
            for tri in surface.indices.chunks_exact(3) {
                let a = surface.anchors[tri[0] as usize];
                let b = surface.anchors[tri[1] as usize];
                let c = surface.anchors[tri[2] as usize];
                assert_eq!(a.skirt,b.skirt);assert_eq!(b.skirt,c.skirt);
                let du = b.uv - a.uv;
                let dv = c.uv - a.uv;
                // Every chart retains its actual nondegenerate UV winding;
                // unlike the old XZ-only skirt, top/bottom are distinct.
                assert!(du.x * dv.y - du.y * dv.x < -1e-9);
            }
        };
        assert_charts(&cap);
        assert!(cap.refine(&[(Vec3::new(0.5, 0.1, 0.5), 0.1)], 4096) > 0);
        assert_charts(&cap);
        let uv: Vec<_> = cap.anchors.iter().map(|a| a.uv.to_array()).collect();
        let tangents: Vec<_> = cap.anchors.iter().map(|a| a.tangent.to_array()).collect();
        let indices = cap.indices.clone();
        for a in &mut cap.anchors {a.shown = 0.;}
        let mesh = mesh_from_anchors(&cap.anchors, &cap.indices);
        assert_eq!(cap.indices, indices);
        let Some(VertexAttributeValues::Float32x2(actual_uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {panic!("cap UV");};
        let Some(VertexAttributeValues::Float32x4(actual_tangents)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT) else {panic!("cap tangent");};
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {panic!("cap color");};
        assert_eq!(actual_uv, &uv);assert_eq!(actual_tangents, &tangents);
        assert!(colors.iter().all(|c| c[3] == 0.));
    }

    #[test]
    fn partial_face_ranking_keeps_the_exact_original_sorted_prefix() {
        let source: Vec<_> = (0..64).map(|i| {
            let p = Vec3::new(i as f32 * 0.13, 0.4, 0.15);
            let f = Face::new([p, p + Vec3::Z * 0.2, p + Vec3::X * 0.2]).unwrap();
            (f, (i % 5) as f32 * 0.01)
        }).collect();
        let at = GlobalTransform::from(Transform::from_scale(Vec3::splat(1.05)));
        let mut st = style("pine_a", true, 0);
        let mut original: Vec<_> = source.iter().filter_map(|(f, below)| {
            let d = drift(at.transform_point(f.centre()));
            if d < -0.48 { return None; }
            let f = Face::new(f.p.map(|p| at.transform_point(p)))?;
            let score = d * 0.52 + f.normal.y * 0.48 + f.area.sqrt().min(0.5) * 0.16 - below * 0.42;
            Some((score, f))
        }).collect();
        original.sort_by(|a, b| b.0.total_cmp(&a.0));
        for count in [0, 1, 7, 35, 100] {
            st.cap = count;
            let expected: Vec<_> = original.iter().take(count).map(|(_, f)| f.p).collect();
            let actual: Vec<_> = choose_faces(&source, &at, st).iter().map(|f| f.p).collect();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn completely_dry_interior_does_not_create_transition_geometry() {
        let face = Face::new([Vec3::ZERO, Vec3::Z * 0.4, Vec3::X * 0.4]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        // This would meet the previous longest-edge criterion (0.32 > 0.04)
        // despite every original base vertex lying in the confirmed dry core.
        let marks = [(Vec3::new(0.15, 0., 0.15), 0.7)];
        let before = cap.indices.clone();
        let count = cap.anchors.len();
        assert_eq!(cap.refine_progress(&marks, 4096), (0, false));
        assert_eq!(cap.anchors.len(), count);
        assert_eq!(cap.indices, before);
        // A distinct mark whose transition crosses the cap still needs detail.
        let mut boundary = surface(&[face], 0.06, |_, _| 1.);
        assert!(boundary.refine_progress(&[(Vec3::new(0.15, 0., 0.15), 0.10)], 4096).0 > 0);
    }

    #[test]
    fn mask_culling_omits_only_fully_clear_faces_and_is_reversible() {
        let face = Face::new([Vec3::ZERO, Vec3::Z, Vec3::X]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        assert_eq!(cap.visible_indices().as_ref(), cap.indices.as_slice());
        // Clear all except an anchor: any face with the still-frosty point
        // contributes visible masked fragments, so keep its original indices.
        for a in &mut cap.anchors { a.shown = 0.; }
        cap.anchors[0].shown = 0.5;
        let visible = cap.visible_indices();
        assert!(!visible.is_empty());
        assert!(visible.len() < cap.indices.len());
        assert_eq!(visible.len(), cap.indices.chunks_exact(3).filter(|t| t.contains(&0)).count() * 3);
        assert!(visible.chunks_exact(3).all(|t| t.contains(&0)));
        drop(visible);
        for a in &mut cap.anchors { a.shown = 1.; }
        assert_eq!(cap.visible_indices().as_ref(), cap.indices.as_slice());
    }

    #[test]
    fn updating_animated_streams_matches_full_rebuild_without_reallocation() {
        let face = Face::new([Vec3::ZERO, Vec3::Z, Vec3::X]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        let mut mesh = mesh_from_anchors(&cap.anchors, &cap.indices);
        let position_ptr = match mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(v) => v.as_ptr(), _ => unreachable!(),
        };
        for (i, a) in cap.anchors.iter_mut().enumerate() {
            a.shown = if i % 2 == 0 { 0. } else { 0.5 };
        }
        assert!(update_animated_mesh(&mut mesh, &cap.anchors));
        let rebuilt = mesh_from_anchors(&cap.anchors, &cap.indices);
        for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0,
            Mesh::ATTRIBUTE_TANGENT, Mesh::ATTRIBUTE_COLOR] {
            assert_eq!(mesh.attribute(attribute), rebuilt.attribute(attribute));
        }
        assert_eq!(mesh.indices(), rebuilt.indices());
        let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() else { unreachable!() };
        assert_eq!(positions.as_ptr(), position_ptr);
        assert!(!update_animated_mesh(&mut mesh, &[]));
    }

    #[test]
    fn split_shared_diagonal_on_both_faces_before_budget_stops() {
        let a = Face::new([Vec3::ZERO, Vec3::Z * 2., Vec3::X * 2.]).unwrap();
        let b = Face::new([Vec3::X * 2., Vec3::Z * 2., (Vec3::X + Vec3::Z) * 2.]).unwrap();
        let mut cap = surface(&[a, b], 0.06, |_, _| 1.);
        let (u, v) = (cap.indices[1], cap.indices[2]);
        let marks = [(Vec3::new(1., 0.02, 1.), 0.1)];
        let mid = cap.anchors.len() as u32;
        assert_eq!(count_edge(&cap, u, v), 2);
        assert_eq!(cap.refine_progress(&marks, 1), (1, true));
        assert_eq!(cap.anchors[mid as usize].base, Vec3::new(1., 0., 1.));
        assert_eq!(count_edge(&cap, u, v), 0);
        assert_eq!(count_edge(&cap, u, mid), 2);
        assert_eq!(count_edge(&cap, mid, v), 2);
        // A later frame may refine the halves, but cannot recreate the old edge
        // or a second coincident midpoint of the retired full-length diagonal.
        let (_, pending) = cap.refine_progress(&marks, 4096);
        assert!(!pending);
        assert_eq!(count_edge(&cap, u, v), 0);
        let key = geometry_key(cap.anchors[mid as usize]);
        assert_eq!(cap.anchors.iter().filter(|&&a| geometry_key(a) == key).count(), 1);
        assert_eq!(cap.refine_progress(&marks, 4096), (0, false));
    }

    #[test]
    fn deferred_cap_refines_after_budget_returns() {
        let face = Face::new([Vec3::ZERO, Vec3::Z * 2., Vec3::X * 2.]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        let marks = [(Vec3::new(0.5, 0.02, 0.5), 0.1)];
        let count = cap.anchors.len();
        let initial_indices = cap.indices.clone();
        let u = geometry_key(cap.anchors[cap.indices[1] as usize]);
        let v = geometry_key(cap.anchors[cap.indices[2] as usize]);
        assert_eq!(count_geometric_edge(&cap, u, v), 2);
        assert_eq!(cap.refine_progress(&[], 0), (0, false));
        assert_eq!(cap.refine_progress(&marks, 0), (0, true));
        assert_eq!(cap.anchors.len(), count);
        // The rim and its separate-normal skirt both need a midpoint.
        // With only one vertex left there must be no partial split.
        assert_eq!(cap.refine_progress(&marks, 1), (0, true));
        assert_eq!(cap.anchors.len(), count);
        assert_eq!(cap.indices, initial_indices);
        assert_eq!(cap.refine_progress(&marks, 2), (2, true));
        let middle = geometry_key(cap.anchors[count]);
        assert_eq!(middle, geometry_key(cap.anchors[count + 1]));
        assert_ne!(cap.anchors[count].normal, cap.anchors[count + 1].normal);
        assert_eq!(count_geometric_edge(&cap, u, v), 0);
        assert_eq!(count_geometric_edge(&cap, u, middle), 2);
        assert_eq!(count_geometric_edge(&cap, middle, v), 2);
        let (added, pending) = cap.refine_progress(&marks, 4096);
        assert!(added > 0 && !pending);
        assert!(cap.anchors.iter().any(|a| a.base.distance(marks[0].0) < 0.06));
        assert_eq!(cap.refine_progress(&marks, 4096), (0, false));
    }
}

pub(crate) fn snow_material(
    assets: &AssetServer,
    mats: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    let map = |name: &'static str, color: bool| -> Handle<Image> {
        assets.load_builder().with_settings(move |s: &mut ImageLoaderSettings| {
            // Original authored manifest: basecolor sRGB, normal and ORM
            // linear. CozyTextureMipsPlugin owns each existing map's chain.
            s.is_srgb = color;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        }).load(name)
    };
    let orm = map("forest/claude/texturen/schnee_orm.png", false);
    mats.add(StandardMaterial {
        base_color_texture: Some(map("forest/claude/texturen/schnee_basecolor.png", true)),
        normal_map_texture: Some(map("forest/claude/texturen/schnee_normal.png", false)),
        occlusion_texture: Some(orm.clone()),
        metallic_roughness_texture: Some(orm),
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Mask(crate::preview_snow_coverage::SNOW_DISCARD_ALPHA),
        // ORM carries authored roughness. Preserve its absolute response,
        // existing matte nonmetallic snow and restrained dielectric sheen.
        perceptual_roughness: 1.,
        reflectance: 0.18,
        metallic: 0.,
        ..default()
    })
}
