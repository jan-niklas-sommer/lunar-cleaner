//! Snow on the actual approved native vegetation meshes. Snow caps are derived
//! from exposed, upward-facing source triangles, never detached proxy spheres.
//! World-root batched tiles are presentation-only: no new collision or frost state.
use crate::Patch;
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    transform::TransformSystems,
};
use std::collections::{BTreeMap, HashMap};

const TILE_M: f32 = 24.0;
const ROOTS_PER_FRAME: usize = 16;
const MAX_VERTICES: usize = 560_000;
// Keep the last 40k vertices available for small deposits on late-loaded roots.
const DETAIL_BUDGET: usize = 520_000;
const RATE: f32 = 1.0 / 30.0;
const THAW_SECONDS: f32 = 0.34;

pub struct VegetationSnowPlugin;
impl Plugin for VegetationSnowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SnowTiles>()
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
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.95,
        reflectance: 0.18,
        metallic: 0.,
        ..default()
    })));
}

#[derive(Component)]
struct Scanned;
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
fn style(name: &str) -> Option<SnowStyle> {
    let tree = name.starts_with("Woodland ");
    if !tree && !name.starts_with("Understory ") {
        return None;
    }
    let lod = if name.contains("LOD0") {
        0
    } else if name.contains("LOD1") {
        1
    } else {
        2
    };
    let short = name.contains("grass")
        || name.contains("tuft")
        || name.contains("lichen")
        || name.contains("moss_patch");
    let wood =
        name.contains("dead_tree") || name.contains("fallen_log") || name.contains("root_stump");
    let stone = name.contains("stone") || name.contains("boulder") || name.contains("basalt");
    Some(if tree {
        SnowStyle {
            tree,
            grid: 0.32,
            cap: [320, 205, 76][lod],
            depth: if wood { 0.064 } else { 0.082 },
        }
    } else {
        SnowStyle {
            tree,
            grid: if short { 0.075 } else { 0.13 },
            cap: if short {
                [18, 14, 8][lod]
            } else {
                [84, 55, 22][lod]
            },
            depth: if short {
                0.027
            } else if wood || stone {
                0.055
            } else {
                0.042
            },
        }
    })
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
fn choose_faces(faces: Vec<Face>, origin: Vec3, style: SnowStyle) -> Vec<Face> {
    // A height field of actual upward source triangle samples rejects internal
    // faces inside dense crowns. It is local to each plant and never world voxels.
    let mut ceiling = HashMap::<(i32, i32), f32>::new();
    for f in &faces {
        for p in f.p.into_iter().chain([f.centre()]) {
            ceiling
                .entry(cell(p, origin, style.grid))
                .and_modify(|h| *h = h.max(p.y))
                .or_insert(p.y);
        }
    }
    let mut exposed: Vec<(f32, Face)> = faces
        .into_iter()
        .filter_map(|f| {
            let p = f.centre();
            let top = *ceiling.get(&cell(p, origin, style.grid)).unwrap_or(&p.y);
            let tolerance = if style.tree { 0.46 } else { 0.19 };
            if top - p.y > tolerance || drift(p) < -0.48 {
                return None;
            }
            // Coherent snowdrift preference + actual slope/exposure. Tiny birch
            // triangles are retained; selecting connected deposits matters more than
            // an arbitrary min-size threshold.
            let score = drift(p) * 0.52 + f.normal.y * 0.48 + (f.area.sqrt().min(0.5)) * 0.16
                - (top - p.y) * 0.42;
            Some((score, f))
        })
        .collect();
    exposed.sort_by(|a, b| b.0.total_cmp(&a.0));
    exposed.truncate(style.cap);
    exposed.into_iter().map(|(_, f)| f).collect()
}

fn extract(
    mesh: &Mesh,
    transform: &GlobalTransform,
    origin: Vec3,
    style: SnowStyle,
    result: &mut Vec<Face>,
) {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    // Transform each shared source vertex only once.
    let world: Vec<_> = positions
        .iter()
        .map(|p| transform.transform_point(Vec3::from_array(*p)))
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
            && p.y - origin.y >= if style.tree { 0.26 } else { 0.025 }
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
    Surface { anchors, indices }
}

#[derive(Default)]
struct Tile {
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
    fn append(&mut self, s: Surface) {
        let offset = self.anchors.len() as u32;
        if offset == 0 {
            self.min = Vec2::splat(f32::INFINITY);
            self.max = Vec2::splat(f32::NEG_INFINITY);
        }
        for a in &s.anchors {
            self.min = self.min.min(a.base.xz());
            self.max = self.max.max(a.base.xz());
        }
        self.anchors.extend(s.anchors);
        self.indices
            .extend(s.indices.into_iter().map(|i| i + offset));
        self.rebuild = true;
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
#[derive(Resource, Default)]
struct SnowTiles {
    tiles: BTreeMap<(i32, i32), Tile>,
    vertices: usize,
    triangles: usize,
    trees: usize,
    plants: usize,
    revision: u64,
    elapsed: f32,
    reported: usize,
    ineligible_trees: usize,
    ineligible_plants: usize,
    budget_skipped: usize,
    budget_reduced: usize,
}

fn collect_snow(
    mut commands: Commands,
    patch: Res<Patch>,
    roots: Query<(Entity, &Name, &GlobalTransform), Without<Scanned>>,
    children: Query<&Children>,
    names: Query<&Name>,
    source: Query<(&Mesh3d, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    mut snow: ResMut<SnowTiles>,
) {
    let mut completed = 0;
    for (root, name, global) in &roots {
        let Some(st) = style(name.as_str()) else {
            continue;
        };
        if completed >= ROOTS_PER_FRAME {
            break;
        }
        let mut stack = vec![root];
        let mut found = false;
        let mut pending = false;
        let mut faces = Vec::new();
        let origin = global.translation();
        while let Some(e) = stack.pop() {
            if names
                .get(e)
                .is_ok_and(|n| n.as_str().starts_with("Canopy icicle"))
            {
                continue;
            }
            if let Ok((handle, g)) = source.get(e) {
                found = true;
                if let Some(mesh) = meshes.get(&handle.0) {
                    extract(mesh, g, origin, st, &mut faces)
                } else {
                    pending = true;
                    break;
                }
            }
            if let Ok(c) = children.get(e) {
                stack.extend(c.iter())
            }
        }
        if pending || !found {
            continue;
        }
        completed += 1;
        commands.entity(root).insert(Scanned);
        let faces = choose_faces(faces, origin, st);
        if faces.is_empty() {
            if st.tree {
                snow.ineligible_trees += 1
            } else {
                snow.ineligible_plants += 1
            }
            continue;
        }
        let mut s = surface(&faces, st.depth, |x, z| patch.frost(x, z));
        if s.anchors.is_empty() {
            if st.tree {
                snow.ineligible_trees += 1
            } else {
                snow.ineligible_plants += 1
            }
            continue;
        }
        // Detail allowance can fill quickly when many near assets arrive first.
        // Fall back to a small actual supported snow patch rather than deprive
        // later eligible trees/plants of snow. Never fabricate a proxy surface.
        if snow.vertices + s.anchors.len() > DETAIL_BUDGET {
            snow.budget_reduced += 1;
            let fit = ((MAX_VERTICES.saturating_sub(snow.vertices)) / 15)
                .min(3)
                .min(faces.len());
            if fit == 0 {
                snow.budget_skipped += 1;
                continue;
            }
            s = surface(&faces[..fit], st.depth, |x, z| patch.frost(x, z));
        }
        if s.anchors.is_empty() || snow.vertices + s.anchors.len() > MAX_VERTICES {
            snow.budget_skipped += 1;
            continue;
        }
        snow.vertices += s.anchors.len();
        snow.triangles += s.indices.len() / 3;
        if st.tree {
            snow.trees += 1
        } else {
            snow.plants += 1
        }
        let key = (
            (origin.x / TILE_M).floor() as i32,
            (origin.z / TILE_M).floor() as i32,
        );
        snow.tiles.entry(key).or_default().append(s);
    }
    let scanned = snow.trees
        + snow.plants
        + snow.ineligible_trees
        + snow.ineligible_plants
        + snow.budget_skipped;
    if scanned >= snow.reported + 100 || (completed == 0 && snow.reported != scanned) {
        snow.reported = scanned;
        info!(
            "FOREST_VEGETATION_SNOW trees={} plants={} vertices={} triangles={} batches={} no_exposed_trees={} no_exposed_plants={} budget_reduced={} budget_skipped={} max_vertices={MAX_VERTICES}",
            snow.trees,
            snow.plants,
            snow.vertices,
            snow.triangles,
            snow.tiles.len(),
            snow.ineligible_trees,
            snow.ineligible_plants,
            snow.budget_reduced,
            snow.budget_skipped
        );
    }
}

fn update_snow(
    time: Res<Time>,
    patch: Res<Patch>,
    mut snow: ResMut<SnowTiles>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<SnowMaterial>,
    mut commands: Commands,
) {
    if patch.revision != snow.revision {
        let bounds = if patch.revision == snow.revision + 1 {
            patch.changed
        } else {
            None
        };
        for tile in snow.tiles.values_mut() {
            if bounds.is_some_and(|(lo, hi)| {
                tile.max.x < lo.x || tile.min.x > hi.x || tile.max.y < lo.y || tile.min.y > hi.y
            }) {
                continue;
            }
            for a in &mut tile.anchors {
                a.target = patch.frost(a.base.x, a.base.z).clamp(0., 1.);
            }
            tile.animating = true;
        }
        snow.revision = patch.revision;
    }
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
                    commands.entity(e).insert((aabb, visibility));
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
                        Mesh3d(handle.clone()),
                        MeshMaterial3d(material.0.clone()),
                        Transform::IDENTITY,
                        visibility,
                        aabb,
                        NotShadowCaster,
                    ))
                    .id();
                tile.handle = Some(handle);
                tile.entity = Some(entity);
            }
            tile.rebuild = false;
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
