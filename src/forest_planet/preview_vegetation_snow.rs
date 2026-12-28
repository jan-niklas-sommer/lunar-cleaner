//! Snow on the actual approved native vegetation meshes. Snow caps are derived
//! from exposed, upward-facing source triangles, never detached proxy spheres.
//! World-root batches share the displayed geometry with picking. Tree marks
//! only control paint and shell thickness; they own no gameplay area or heat.
use crate::{
    Patch,
    preview_layout::nature_lod::{NaturePlant, SnowDerived, SnowSwap},
    preview_scene_contact::{SceneContactTag, TreeSurface},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    transform::TransformSystems,
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

const TILE_M: f32 = 24.0;
/// Work per frame in units of a distant plant. Near levels carry far more faces.
pub(crate) const WORK_PER_FRAME: usize = 16;
pub(crate) const LOD_WORK: [usize; 3] = [8, 3, 1];
const MAX_VERTICES: usize = 900_000;
// Keep the last 40k vertices available for small deposits on late-loaded roots.
const DETAIL_BUDGET: usize = 860_000;
const RATE: f32 = 1.0 / 30.0;
const THAW_SECONDS: f32 = 0.34;

/// Local display marks attached to the stable planting, never an area or
/// currency source. The height bound separates overlapping branches and
/// does not change ray reach, the heat budget, or the reference sphere.
#[derive(Resource, Default)]
pub struct TreeMelt {
    marks: BTreeMap<u64, Vec<(Vec3, f32)>>,
    revision: u64,
    changed: BTreeMap<u64, u64>,
    dirty_tiles: BTreeMap<(i32, i32), u64>,
    restored: u64,
}

pub fn is_tree(id: u64) -> bool {
    id >> 48 == 0xE281
}

fn coat_radius(r: f32) -> Vec3 {
    Vec3::new(r, r.min(0.42), r)
}

impl TreeMelt {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn marks(&self) -> impl Iterator<Item = (u64, Vec3, f32)> + '_ {
        self.marks
            .iter()
            .flat_map(|(&id, marks)| marks.iter().map(move |&(p, r)| (id, p, r)))
    }

    pub fn restore(&mut self, marks: impl IntoIterator<Item = (u64, Vec3, f32)>) {
        self.marks.clear();
        self.changed.clear();
        self.dirty_tiles.clear();
        self.revision += 1;
        self.restored = self.revision;
        for (id, p, r) in marks {
            if is_tree(id) && p.is_finite() && r.is_finite() && r > 0. {
                self.marks.entry(id).or_default().push((p, r));
            }
        }
    }

    pub fn coverage(&self, id: u64, point: Vec3) -> f32 {
        let Some(marks) = self.marks.get(&id) else {
            return 1.;
        };
        let mut amount = 1f32;
        for &(p, r) in marks {
            let d = ((point - p) / coat_radius(r)).length();
            let t = ((d - 0.65) / 0.35).clamp(0., 1.);
            amount = amount.min(t * t * (3. - 2. * t));
            if amount == 0. {
                break;
            }
        }
        amount
    }

    pub fn can_heat(&self, id: u64, point: Vec3, radius: f32) -> bool {
        if !is_tree(id) || !radius.is_finite() || radius <= 0. || !point.is_finite() {
            return false;
        }
        // The visible skin can retreat by the thickness of a cap. Keep
        // repeated hits on its exposed support from starting over.
        let limit = radius.max(0.10);
        !self.marks.get(&id).is_some_and(|marks| {
            marks.iter().any(|&(p, r)| {
                r >= limit && ((point - p) / coat_radius(r)).length_squared() <= 0.65 * 0.65
            })
        })
    }

    /// Call once per accepted tool pulse, including a real hit above an
    /// already paid XZ cell. This may change paint only, never the ledger.
    pub fn confirm(&mut self, id: u64, point: Vec3, radius: f32, area: f64) -> bool {
        if !self.can_heat(id, point, radius) || !area.is_finite() || area < 0. {
            return false;
        }
        let limit = radius.max(0.10);
        let marks = self.marks.entry(id).or_default();
        let same = marks
            .iter()
            .position(|&(p, _)| p.distance_squared(point) < 0.065 * 0.065);
        let old = same.map_or(0., |i| marks[i].1);
        let radius = if area == 0. {
            limit
        } else {
            (old * old + (area / std::f64::consts::PI) as f32)
                .sqrt()
                .clamp(0.10, limit)
        };
        if radius <= old {
            return false;
        }
        if let Some(i) = same {
            marks[i].1 = radius;
        } else {
            marks.push((point, radius));
        }
        self.revision += 1;
        self.changed.insert(id, self.revision);
        // Planting identity encodes signed 24-bit millimetres. Include
        // both possible tiles at a rounded boundary.
        let root_x = (((id >> 24) as i32) << 8) >> 8;
        let root_z = ((id as i32) << 8) >> 8;
        let side = (TILE_M * 1000.) as i32;
        for x in [root_x - 1, root_x + 1] {
            for z in [root_z - 1, root_z + 1] {
                self.dirty_tiles
                    .insert((x.div_euclid(side), z.div_euclid(side)), self.revision);
            }
        }
        true
    }
}

pub struct VegetationSnowPlugin;
impl Plugin for VegetationSnowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SnowTiles>()
            .init_resource::<TreeMelt>()
            .add_systems(Startup, setup)
            .add_systems(
                PostUpdate,
                (collect_snow, update_snow)
                    .chain()
                    .after(TransformSystems::Propagate),
            );
    }
}

#[derive(Resource)]
struct SnowMaterial(Handle<StandardMaterial>);
fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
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
    commands.insert_resource(SnowMaterial(mats.add(StandardMaterial {
        base_color_texture: Some(texture),
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Mask(crate::preview_snow_coverage::SNOW_DISCARD_ALPHA),
        perceptual_roughness: 0.95,
        reflectance: 0.18,
        metallic: 0.,
        ..default()
    })));
}

#[derive(Clone, Copy)]
struct Face {
    p: [Vec3; 3],
    normal: Vec3,
    area: f32,
}
impl Face {
    fn new(p: [Vec3; 3]) -> Option<Self> {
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
    fn centre(self) -> Vec3 {
        (self.p[0] + self.p[1] + self.p[2]) / 3.
    }
}
#[derive(Clone, Copy)]
struct SnowStyle {
    tree: bool,
    grid: f32,
    cap: usize,
    depth: f32,
}
/// Caps get finer with the level: a cushion per leaf near the camera, closed
/// deposits on the large faces far away.
fn style(stem: &str, tree: bool, lod: usize) -> SnowStyle {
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
fn exposed_faces(faces: Vec<Face>, style: SnowStyle) -> Vec<(Face, f32)> {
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
fn choose_faces(shared: &[(Face, f32)], at: &GlobalTransform, style: SnowStyle) -> Vec<Face> {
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

fn extract(mesh: &Mesh, transform: &Affine3A, style: SnowStyle, result: &mut Vec<Face>) {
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
struct Anchor {
    base: Vec3,
    direction: Vec3,
    depth: f32,
    normal: Vec3,
    color: [f32; 3],
    shown: f32,
    target: f32,
}
impl Anchor {
    fn position(self) -> [f32; 3] {
        (self.base + self.direction * (self.depth * self.shown)).to_array()
    }
    fn rgba(self) -> [f32; 4] {
        [
            self.color[0],
            self.color[1],
            self.color[2],
            if self.shown > 0.0001 { 1. } else { 0. },
        ]
    }
}
#[derive(Default)]
struct Surface {
    owner: Option<u64>,
    anchors: Vec<Anchor>,
    indices: Vec<u32>,
}
#[derive(Clone, Copy)]
struct SupportVertex {
    p: Vec3,
    n: Vec3,
}
fn point_key(p: Vec3) -> (i32, i32, i32) {
    let p = (p * 10_000.).round().as_ivec3();
    (p.x, p.y, p.z)
}
fn anchor(p: Vec3, n: Vec3, normal: Vec3, depth: f32, frost: impl Fn(f32, f32) -> f32) -> Anchor {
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
fn surface(faces: &[Face], depth: f32, frost: impl Fn(f32, f32) -> f32 + Copy) -> Surface {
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
    fn refine(&mut self, marks: &[(Vec3, f32)], allowance: usize) -> usize {
        let start = self.anchors.len();
        if marks.is_empty() || allowance == 0 {
            return 0;
        }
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
        self.anchors.len() - start
    }
}

#[derive(Default)]
struct Tile {
    /// Caps per plant, so a detail switch replaces only its own snow.
    plants: BTreeMap<Entity, Surface>,
    anchors: Vec<Anchor>,
    indices: Vec<u32>,
    handle: Option<Handle<Mesh>>,
    entity: Option<Entity>,
    min: Vec2,
    max: Vec2,
    animating: bool,
    rebuild: bool,
}
impl Tile {
    fn owners(&self) -> TreeSurface {
        let mut end = 0;
        TreeSurface::Caps(
            self.plants
                .values()
                .map(|s| {
                    end += s.indices.len() / 3;
                    (end, s.owner)
                })
                .collect(),
        )
    }

    fn compose(&mut self, frost: impl Fn(f32, f32) -> f32) {
        self.anchors.clear();
        self.indices.clear();
        self.min = Vec2::splat(f32::INFINITY);
        self.max = Vec2::splat(f32::NEG_INFINITY);
        for s in self.plants.values() {
            let offset = self.anchors.len() as u32;
            for a in &s.anchors {
                self.min = self.min.min(a.base.xz());
                self.max = self.max.max(a.base.xz());
            }
            self.anchors.extend(&s.anchors);
            if s.owner.is_none() {
                for a in &mut self.anchors[offset as usize..] {
                    a.target = frost(a.base.x, a.base.z).clamp(0., 1.);
                    a.shown = a.target;
                }
            }
            self.indices.extend(s.indices.iter().map(|i| i + offset));
        }
        self.animating = self.anchors.iter().any(|a| a.shown != a.target);
        self.rebuild = false;
    }
    fn make_mesh(&self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            self.anchors
                .iter()
                .map(|a| a.position())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            self.anchors
                .iter()
                .map(|a| a.normal.to_array())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            self.anchors
                .iter()
                .map(|a| [a.base.x * 1.8, a.base.z * 1.8])
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            self.anchors.iter().map(|a| a.rgba()).collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32(self.indices.clone()))
    }
}
type SharedFaces = Arc<Vec<(Face, f32)>>;
#[derive(Resource, Default)]
struct SnowTiles {
    tiles: BTreeMap<(i32, i32), Tile>,
    faces: HashMap<(&'static str, usize), SharedFaces>,
    vertices: usize,
    revision: u64,
    tree_revision: u64,
    elapsed: f32,
    settled: bool,
    bare: usize,
    budget_reduced: usize,
}

fn collect_snow(
    mut commands: Commands,
    patch: Res<Patch>,
    plants: Query<(Entity, &GlobalTransform, &NaturePlant), Without<SnowDerived>>,
    swapped: Query<Entity, With<SnowSwap>>,
    children: Query<&Children>,
    source: Query<(&Mesh3d, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    mut snow: ResMut<SnowTiles>,
) {
    let snow = &mut *snow;
    let mut work = 0;
    let urgent = swapped.iter().filter_map(|root| plants.get(root).ok());
    let arrivals = plants
        .iter()
        .filter(|(root, _, _)| !swapped.contains(*root));
    for (root, global, plant) in urgent.chain(arrivals) {
        let (lod, scene) = plant.active;
        if work >= WORK_PER_FRAME {
            break;
        }
        let st = style(plant.stem, plant.tree, lod);
        let shared = if let Some(shared) = snow.faces.get(&(plant.stem, lod)) {
            shared.clone()
        } else {
            let from_world = global.affine().inverse();
            let mut found = false;
            let mut faces = Vec::new();
            let mut pending = false;
            for e in children.iter_descendants(scene) {
                if let Ok((handle, g)) = source.get(e) {
                    found = true;
                    let Some(mesh) = meshes.get(&handle.0) else {
                        pending = true;
                        break;
                    };
                    extract(mesh, &(from_world * g.affine()), st, &mut faces);
                }
            }
            if pending || !found {
                continue;
            }
            let shared = Arc::new(exposed_faces(faces, st));
            snow.faces.insert((plant.stem, lod), shared.clone());
            shared
        };
        work += LOD_WORK[lod];
        snow.settled = false;
        commands
            .entity(root)
            .insert(SnowDerived)
            .remove::<SnowSwap>();
        let origin = global.translation();
        let key = (
            (origin.x / TILE_M).floor() as i32,
            (origin.z / TILE_M).floor() as i32,
        );
        let tile = snow.tiles.entry(key).or_default();
        if let Some(old) = tile.plants.remove(&root) {
            snow.vertices -= old.anchors.len();
        }
        tile.rebuild = true;
        let faces = choose_faces(&shared, global, st);
        let mut s = surface(&faces, st.depth, |x, z| patch.frost(x, z));
        // Detail allowance can fill quickly when many near assets arrive first.
        // Fall back to a small actual supported snow patch rather than deprive
        // later eligible trees/plants of snow. Never fabricate a proxy surface.
        if snow.vertices + s.anchors.len() > DETAIL_BUDGET {
            snow.budget_reduced += 1;
            let fit = ((MAX_VERTICES.saturating_sub(snow.vertices)) / 15)
                .min(3)
                .min(faces.len());
            s = surface(&faces[..fit], st.depth, |x, z| patch.frost(x, z));
        }
        if s.anchors.is_empty() {
            snow.bare += 1;
            continue;
        }
        s.owner = plant.frost_id;
        snow.vertices += s.anchors.len();
        tile.plants.insert(root, s);
    }
    if work == 0 && !snow.settled {
        snow.settled = true;
        info!(
            "FOREST_VEGETATION_SNOW plants={} vertices={} batches={} without_exposed_faces={} budget_reduced={} max_vertices={MAX_VERTICES}",
            snow.tiles.values().map(|t| t.plants.len()).sum::<usize>(),
            snow.vertices,
            snow.tiles.len(),
            snow.bare,
            snow.budget_reduced
        );
    }
}

fn update_snow(
    time: Res<Time>,
    patch: Res<Patch>,
    mut snow: ResMut<SnowTiles>,
    mut meshes: ResMut<Assets<Mesh>>,
    trees: Res<TreeMelt>,
    material: Res<SnowMaterial>,
    mut commands: Commands,
) {
    if patch.revision != snow.revision {
        // Patch::begin_heat_batch unions all pulses from this frame.
        // On restore changed is None, so the existing full refresh still runs.
        let bounds = patch.changed;
        for tile in snow.tiles.values_mut() {
            if bounds.is_some_and(|(lo, hi)| {
                tile.max.x < lo.x || tile.min.x > hi.x || tile.max.y < lo.y || tile.min.y > hi.y
            }) {
                continue;
            }
            let mut offset = 0;
            for surface in tile.plants.values() {
                let end = offset + surface.anchors.len();
                if surface.owner.is_none() && !tile.rebuild {
                    for a in &mut tile.anchors[offset..end] {
                        a.target = patch.frost(a.base.x, a.base.z).clamp(0., 1.);
                        tile.animating |= a.target != a.shown;
                    }
                }
                offset = end;
            }
        }
        snow.revision = patch.revision;
    }
    let previous = snow.tree_revision;
    let mut vertices = snow.vertices;
    for (key, tile) in &mut snow.tiles {
        if !tile.rebuild
            && (previous == trees.revision()
                || (trees.restored <= previous
                    && !trees
                        .dirty_tiles
                        .get(key)
                        .is_some_and(|&rev| rev > previous)))
        {
            continue;
        }
        let rebuilding = tile.rebuild;
        let mut offset = 0;
        for surface in tile.plants.values_mut() {
            let first = offset;
            offset += surface.anchors.len();
            let Some(id) = surface.owner else { continue };
            let fresh = trees.changed.get(&id).is_some_and(|&rev| rev > previous);
            if !rebuilding && !fresh && trees.restored <= previous {
                continue;
            }
            if !rebuilding {
                surface
                    .anchors
                    .copy_from_slice(&tile.anchors[first..offset]);
            }
            if let Some(marks) = trees.marks.get(&id) {
                let added = surface.refine(marks, MAX_VERTICES.saturating_sub(vertices));
                vertices += added;
                tile.rebuild |= added > 0;
            }
            for a in &mut surface.anchors {
                let full = a.base + a.direction * a.depth;
                a.target = trees.coverage(id, full).min(trees.coverage(id, a.base));
                if !fresh {
                    a.shown = a.target;
                }
                tile.animating |= a.target != a.shown;
            }
            if !tile.rebuild {
                tile.anchors[first..offset].copy_from_slice(&surface.anchors);
            }
            if trees.restored > previous {
                tile.rebuild = true;
            }
        }
    }
    snow.vertices = vertices;
    snow.tree_revision = trees.revision();
    snow.elapsed += time.delta_secs().min(0.1);
    let dt = snow.elapsed;
    let step = dt >= RATE;
    if step {
        snow.elapsed = 0.
    }
    let mut touched = 0;
    for tile in snow.tiles.values_mut() {
        let mut changed = false;
        if step && tile.animating {
            let amount = dt / THAW_SECONDS;
            let mut active = false;
            for a in &mut tile.anchors {
                let old = a.shown;
                a.shown += (a.target - a.shown).clamp(-amount, amount);
                if (a.target - a.shown).abs() < 0.0001 {
                    a.shown = a.target
                }
                changed |= old != a.shown;
                active |= a.shown != a.target;
            }
            tile.animating = active;
        }
        if tile.rebuild {
            tile.compose(|x, z| patch.frost(x, z));
            if tile.anchors.is_empty() {
                if let Some(e) = tile.entity {
                    commands.entity(e).insert(Visibility::Hidden);
                }
                continue;
            }
            let mesh = tile.make_mesh();
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            for a in &tile.anchors {
                min = min.min(a.base).min(a.base + a.direction * a.depth);
                max = max.max(a.base).max(a.base + a.direction * a.depth);
            }
            let aabb = Aabb::from_min_max(min - Vec3::splat(0.01), max + Vec3::splat(0.01));
            let visibility = if tile.anchors.iter().all(|a| a.shown == 0.) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            if let Some(handle) = &tile.handle {
                if let Some(e) = tile.entity {
                    commands.entity(e).insert((aabb, visibility, tile.owners()));
                }
                if let Some(mut dst) = meshes.get_mut(handle) {
                    *dst = mesh
                }
            } else {
                let handle = meshes.add(mesh);
                // World-root so LocalTintPlugin never reclassifies the snow.
                let entity = commands
                    .spawn((
                        Name::new("Vegetation snow surface batch"),
                        tile.owners(),
                        Mesh3d(handle.clone()),
                        MeshMaterial3d(material.0.clone()),
                        Transform::IDENTITY,
                        visibility,
                        aabb,
                        NotShadowCaster,
                    ))
                    .id();
                commands
                    .entity(entity)
                    .insert(SceneContactTag::SnowSurface(entity.to_bits()));
                tile.handle = Some(handle);
                tile.entity = Some(entity);
            }
        } else if changed {
            if let Some(mut mesh) = tile.handle.as_ref().and_then(|h| meshes.get_mut(h)) {
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_POSITION,
                    tile.anchors
                        .iter()
                        .map(|a| a.position())
                        .collect::<Vec<_>>(),
                );
                mesh.insert_attribute(
                    Mesh::ATTRIBUTE_COLOR,
                    tile.anchors.iter().map(|a| a.rgba()).collect::<Vec<_>>(),
                );
            }
            touched += 1;
        }
        if changed || tile.handle.is_some() && tile.animating {
            if let Some(e) = tile.entity {
                commands
                    .entity(e)
                    .insert(if tile.anchors.iter().all(|a| a.shown == 0.) {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
            }
        }
    }
    if touched > 0 {
        trace!("FOREST_VEGETATION_SNOW updated_batches={touched}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_branches_share_no_paint_or_second_payout() {
        let id = 0xe281_0000_0000_0001;
        let p = Vec3::new(0.1, 2.1, 0.);
        let mut trees = TreeMelt::default();
        assert!(!trees.confirm(47, p, 0.2, 0.10));
        assert!(trees.confirm(id, p, 0.2, 0.2));
        let revision = trees.revision();
        assert!(!trees.confirm(id, p, 0.2, 0.));
        assert_eq!(revision, trees.revision());
        assert_eq!(trees.coverage(id, p), 0.);
        assert_eq!(trees.coverage(id + 1, p), 1.);
        assert_eq!(trees.coverage(id, p + Vec3::Y), 1.);
        // Same XZ, already paid, but another layer can still shed its frost.
        assert!(trees.confirm(id, p + Vec3::Y, 0.2, 0.));
        let mut restored = TreeMelt::default();
        restored.restore(trees.marks());
        assert_eq!(restored.coverage(id, p + Vec3::Y), 0.);
        assert_eq!(restored.coverage(id, p), 0.);
        assert_eq!(restored.coverage(id, p + Vec3::Y * 0.5), 1.);
        assert!(!restored.can_heat(id, p, 0.2));
    }

    #[test]
    fn small_hit_inside_a_coarse_leaf_survives_reconstruction() {
        let face = Face::new([Vec3::ZERO, Vec3::Z, Vec3::X]).unwrap();
        let mut trees = TreeMelt::default();
        let id = 0xe281_0000_0000_0001;
        let point = Vec3::new(0.25, 0.03, 0.25);
        assert!(trees.confirm(id, point, 0.06, 0.01));
        for depth in [0.03, 0.07] {
            let mut s = surface(&[face], depth, |_, _| 1.);
            assert!(s.anchors.iter().all(|a| trees.coverage(id, a.base) == 1.));
            assert!(s.refine(&trees.marks[&id], 512) > 0);
            assert!(s.anchors.iter().any(|a| trees.coverage(id, a.base) == 0.));
            assert!(s.indices.iter().all(|&i| (i as usize) < s.anchors.len()));
            assert_eq!(s.refine(&trees.marks[&id], 512), 0);
        }
    }

    #[test]
    fn actual_slope_thickness_is_local_and_opaque() {
        let p = Vec3::new(12., 4., 8.);
        let n = Vec3::new(0.37, 0.81, -0.45).normalize();
        let mut a = anchor(p, n, n, 0.08, |_, _| 1.);
        let full = Vec3::from_array(a.position()) - p;
        assert!(full.length() > 0.03 && full.length() <= 0.081);
        a.shown = 0.5;
        let half = Vec3::from_array(a.position()) - p;
        assert!((half.length() - full.length() * 0.5).abs() < 0.00001);
        assert!(full.cross(n).length() < 0.00001 && half.cross(n).length() < 0.00001);
        assert_eq!(a.rgba()[3], 1.);
        a.shown = 0.;
        assert_eq!(a.position(), p.to_array());
        assert_eq!(a.rgba()[3], 0.);
        let far = anchor(p + Vec3::X * 7., n, n, 0.08, |_, _| 1.);
        assert_eq!(far.shown, 1.);
    }
    #[test]
    fn replacing_one_plant_keeps_melted_neighbours_bare() {
        let face = |x: f32| {
            Face::new([
                Vec3::new(x, 1., 0.),
                Vec3::new(x, 1., 1.),
                Vec3::new(x + 1., 1., 0.),
            ])
            .unwrap()
        };
        let mut world = World::new();
        let (left, right) = (world.spawn_empty().id(), world.spawn_empty().id());
        let mut tile = Tile::default();
        for (e, x) in [(left, 0.), (right, 10.)] {
            tile.plants.insert(e, surface(&[face(x)], 0.08, |_, _| 1.));
        }
        tile.compose(|_, _| 1.);
        let full = (tile.anchors.len(), tile.indices.len());
        assert!(tile.anchors.iter().all(|a| a.shown == 1.));
        // The left plant melts, then the right one changes its detail level.
        tile.plants
            .insert(right, surface(&[face(10.)], 0.03, |_, _| 1.));
        tile.compose(|x, _| if x < 5. { 0. } else { 1. });
        assert_eq!((tile.anchors.len(), tile.indices.len()), full);
        assert!(
            tile.anchors
                .iter()
                .all(|a| a.shown == if a.base.x < 5. { 0. } else { 1. })
        );
    }
    #[test]
    fn faces_buried_in_the_crown_carry_no_snow() {
        let at = |y: f32| {
            Face::new([
                Vec3::new(0.05, y, 0.05),
                Vec3::new(0.05, y, 0.25),
                Vec3::new(0.25, y, 0.05),
            ])
            .unwrap()
        };
        let st = style("trees/birch_a", true, 0);
        let kept = exposed_faces(vec![at(1.), at(2.9), at(3.)], st);
        assert_eq!(kept.len(), 2);
        assert!(
            kept.iter()
                .all(|(f, below)| f.centre().y > 2.8 && *below < 0.11)
        );
    }
    #[test]
    fn connected_faces_weld_and_bound_skirts() {
        let a = Vec3::ZERO;
        let b = Vec3::Z;
        let c = Vec3::X;
        let d = Vec3::X + Vec3::Z;
        let f = [Face::new([a, b, c]).unwrap(), Face::new([b, d, c]).unwrap()];
        let mesh = surface(&f, 0.08, |_, _| 1.);
        // 4 welded top vertices + 4 boundary skirts, no internal skirt.
        assert_eq!(mesh.anchors.len(), 20);
        assert_eq!(mesh.indices.len(), 30);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.anchors.len())
        );
    }
}
