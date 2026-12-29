//! Exact shared E281 vegetation snow-cap geometry. No scene/gameplay state.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::collections::{BTreeMap, HashMap};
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
    let mut exposed: Vec<(f32, Face)> = shared
        .iter()
        .filter_map(|(f, below)| {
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
            Some((score, f))
        })
        .collect();
    exposed.sort_by(|a, b| b.0.total_cmp(&a.0));
    exposed.truncate(style.cap);
    exposed.into_iter().map(|(_, f)| f).collect()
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

#[derive(Clone, Copy)]
pub(crate) struct Anchor {
    pub(crate) base: Vec3,
    pub(crate) direction: Vec3,
    pub(crate) depth: f32,
    pub(crate) normal: Vec3,
    pub(crate) color: [f32; 3],
    pub(crate) shown: f32,
    pub(crate) target: f32,
}
impl Anchor {
    pub(crate) fn position(self) -> [f32; 3] {
        (self.base + self.direction * (self.depth * self.shown)).to_array()
    }
    pub(crate) fn rgba(self) -> [f32; 4] {
        [
            self.color[0],
            self.color[1],
            self.color[2],
            if self.shown > 0.0001 { 1. } else { 0. },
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
        anchors.extend([
            anchor(a.p, a.n, normal, depth, frost),
            anchor(b.p, b.n, normal, depth, frost),
            anchor(a.p, a.n, normal, 0., frost),
            anchor(b.p, b.n, normal, 0., frost),
        ]);
        indices.extend([j, j + 2, j + 1, j + 1, j + 2, j + 3]);
    }
    Surface {
        anchors,
        indices,
        owner: None,
    }
}

impl Surface {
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
        let mut pending = false;
        let mut split = HashMap::<(u32, u32), u32>::new();
        let triangles = std::mem::take(&mut self.indices);
        self.indices.reserve(triangles.len());
        let mut stack = Vec::new();
        for tri in triangles.chunks_exact(3) {
            stack.push([tri[0], tri[1], tri[2]]);
            while let Some(ids) = stack.pop() {
                let [a, b, c] = ids.map(|i| self.anchors[i as usize].base);
                let lo = a.min(b).min(c);
                let hi = a.max(b).max(c);
                let edge = [
                    a.distance_squared(b),
                    b.distance_squared(c),
                    c.distance_squared(a),
                ];
                let k = if edge[0] >= edge[1] && edge[0] >= edge[2] {
                    0
                } else if edge[1] >= edge[2] {
                    1
                } else {
                    2
                };
                let needed = marks.iter().any(|&(p, r)| {
                    let step = (r * 0.46).min(0.20);
                    edge[k] > step * step
                        && ((p - p.clamp(lo, hi)) / (coat_radius(r) + Vec3::splat(0.075)))
                            .length_squared()
                            < 1.
                });
                if !needed || self.anchors.len() - start >= allowance {
                    pending |= needed;
                    self.indices.extend(ids);
                    continue;
                }
                let (u, v, w) = (ids[k], ids[(k + 1) % 3], ids[(k + 2) % 3]);
                let mid = *split.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let l = self.anchors[u as usize];
                    let r = self.anchors[v as usize];
                    let offset = (l.direction * l.depth + r.direction * r.depth) * 0.5;
                    let anchor = Anchor {
                        base: (l.base + r.base) * 0.5,
                        normal: (l.normal + r.normal).normalize_or(l.normal),
                        depth: offset.length(),
                        direction: offset.normalize_or(l.direction),
                        color: std::array::from_fn(|i| (l.color[i] + r.color[i]) * 0.5),
                        shown: (l.shown + r.shown) * 0.5,
                        target: (l.target + r.target) * 0.5,
                    };
                    let idx = self.anchors.len() as u32;
                    self.anchors.push(anchor);
                    idx
                });
                stack.extend([[u, mid, w], [mid, v, w]]);
            }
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
            .map(|a| [a.base.x * 1.8, a.base.z * 1.8])
            .collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        anchors.iter().map(|a| a.rgba()).collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(indices.to_vec()))
}

#[cfg(test)]
mod refinement_tests {
    use super::*;

    #[test]
    fn deferred_cap_refines_after_budget_returns() {
        let face = Face::new([Vec3::ZERO, Vec3::Z * 2., Vec3::X * 2.]).unwrap();
        let mut cap = surface(&[face], 0.06, |_, _| 1.);
        let marks = [(Vec3::new(0.5, 0.02, 0.5), 0.1)];
        let count = cap.anchors.len();
        assert_eq!(cap.refine_progress(&[], 0), (0, false));
        assert_eq!(cap.refine_progress(&marks, 0), (0, true));
        assert_eq!(cap.anchors.len(), count);
        assert_eq!(cap.refine_progress(&marks, 1), (1, true));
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
    let texture = assets
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load("forest/claude/texturen/schnee_basecolor.png");
    mats.add(StandardMaterial {
        base_color_texture: Some(texture),
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Mask(crate::preview_snow_coverage::SNOW_DISCARD_ALPHA),
        perceptual_roughness: 0.95,
        reflectance: 0.18,
        metallic: 0.,
        ..default()
    })
}
