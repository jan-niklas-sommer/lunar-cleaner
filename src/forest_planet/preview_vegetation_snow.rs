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

#[path = "object_frost_marks.rs"]
mod object_frost_marks;
#[path = "vegetation_cap_geometry.rs"]
mod vegetation_cap_geometry;
use vegetation_cap_geometry::{
    Anchor, Face, Surface, anchor, choose_faces, exposed_faces, extract, mesh_from_anchors,
    snow_material, style, surface,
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
        object_frost_marks::coverage(marks, point)
    }

    pub fn can_heat(&self, id: u64, point: Vec3, radius: f32) -> bool {
        is_tree(id)
            && object_frost_marks::can_heat(
                self.marks.get(&id).map_or(&[], Vec::as_slice),
                point,
                radius,
            )
    }

    /// Call once per accepted tool pulse, including a real hit above an
    /// already paid XZ cell. This may change paint only, never the ledger.
    pub fn confirm(&mut self, id: u64, point: Vec3, radius: f32, area: f64) -> bool {
        if !is_tree(id) {
            return false;
        }
        let Some((same, radius)) = object_frost_marks::growth(
            self.marks.get(&id).map_or(&[], Vec::as_slice),
            point,
            radius,
            area,
        ) else {
            return false;
        };
        let marks = self.marks.entry(id).or_default();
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
    commands.insert_resource(SnowMaterial(snow_material(&assets, &mut mats)));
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
        mesh_from_anchors(&self.anchors, &self.indices)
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
