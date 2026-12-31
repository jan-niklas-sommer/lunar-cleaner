//! Camera-driven detail levels for the 44 cozy nature families.
//!
//! A plant is one stable root carrying name, placement and icicles. Its GLB
//! scene hangs below it as a child, so changing detail never touches layout,
//! collision or the deterministic random stream. The next level is loaded and
//! classified while hidden and only then swapped in, without an empty frame.
use crate::preview_scene_contact::{SceneContactTag, TreeSurface};
use bevy::{
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

/// Small and quick to load, so the whole forest stands before detail arrives.
const FIRST_LOD: usize = 2;
/// Farthest camera distance in metres for LOD0 and LOD1 at plant size 1.
const TREE_RANGE: [f32; 2] = [15., 42.];
const PLANT_RANGE: [f32; 2] = [8., 24.];
/// A level is kept until the camera is this much farther than its range.
const HYSTERESIS: f32 = 1.12;
const SWITCHES_PER_FRAME: usize = 6;

/// Set by the snow collector once the caps sit on the active level and removed
/// on every switch, so snow always follows the leaves actually on screen.
#[derive(Component)]
pub struct SnowDerived;

/// Rebuild switched caps ahead of new arrivals, in the same PostUpdate.
#[derive(Component)]
pub struct SnowSwap;

#[derive(Component)]
pub struct NaturePlant {
    pub stem: &'static str,
    pub tree: bool,
    pub frost_id: Option<u64>,
    /// Level on screen and its scene entity.
    pub active: (usize, Entity),
    pending: Option<(usize, Entity)>,
}
#[derive(Component)]
struct NatureScene;

// Millimetre-quantized placement, independent of Entity generations,
// loading order, LOD and orientation. Includes saplings in the understory.
fn frost_id(stem: &str, position: Vec3) -> Option<u64> {
    if !stem.starts_with("trees/") && !stem.starts_with("conifers/") {
        return None;
    }
    let p = (position.xz() * 1000.).round().as_ivec2();
    Some(0xE281_0000_0000_0000 | (((p.x as u64) & 0xFF_FFFF) << 24) | (p.y as u64 & 0xFF_FFFF))
}

fn bind_tree(
    ready: On<WorldInstanceReady>,
    parents: Query<&ChildOf, With<NatureScene>>,
    plants: Query<&NaturePlant>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
    mut commands: Commands,
) {
    let Ok(parent) = parents.get(ready.entity) else {
        return;
    };
    let Ok(plant) = plants.get(parent.parent()) else {
        return;
    };
    let Some(id) = plant.frost_id else { return };
    for e in children.iter_descendants(ready.entity) {
        if meshes.contains(e) {
            commands
                .entity(e)
                .insert((SceneContactTag::SolidBlocker, TreeSurface::Branch(id)));
        }
    }
}

pub fn path(stem: &str, lod: usize) -> String {
    format!("forest/nature/{stem}_lod{lod}.glb")
}

fn wanted(distance: f32, range: [f32; 2], current: usize) -> usize {
    let limit = |lod: usize| range[lod] * if current <= lod { HYSTERESIS } else { 1. };
    (0..2).find(|&lod| distance <= limit(lod)).unwrap_or(2)
}

fn scene(
    commands: &mut Commands,
    assets: &AssetServer,
    root: Entity,
    stem: &str,
    lod: usize,
    visibility: Visibility,
) -> Entity {
    commands
        .spawn((
            Name::new(format!("Nature scene LOD{lod}")),
            NatureScene,
            super::model_root(assets, path(stem, lod)),
            Transform::IDENTITY,
            visibility,
            ChildOf(root),
        ))
        .id()
}

pub fn spawn(
    commands: &mut Commands,
    assets: &AssetServer,
    name: String,
    stem: &'static str,
    tree: bool,
    transform: Transform,
) -> Entity {
    let root = commands
        .spawn((Name::new(name), transform, Visibility::Inherited))
        .id();
    let first = scene(
        commands,
        assets,
        root,
        stem,
        FIRST_LOD,
        Visibility::Inherited,
    );
    commands.entity(root).insert(NaturePlant {
        frost_id: frost_id(stem, transform.translation),
        stem,
        tree,
        active: (FIRST_LOD, first),
        pending: None,
    });
    root
}

/// The level is on screen only after its meshes exist and carry the local
/// frost material; a plain StandardMaterial would flash up unfrosted.
fn ready(
    scene: Entity,
    children: &Query<&Children>,
    meshes: &Query<Has<MeshMaterial3d<StandardMaterial>>, With<Mesh3d>>,
) -> bool {
    let mut any = false;
    for e in children.iter_descendants(scene) {
        match meshes.get(e) {
            Ok(true) => return false,
            Ok(false) => any = true,
            Err(_) => {}
        }
    }
    any
}

fn reassess_lod(reconsider_all:bool, transform_changed:bool, plant_changed:bool,
    new_snow:bool, pending:bool)->bool {
    reconsider_all || transform_changed || plant_changed || new_snow || pending
}

fn select(
    mut commands: Commands,
    assets: Res<AssetServer>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    mut plants: Query<(Entity, Ref<GlobalTransform>, &mut NaturePlant, Ref<SnowDerived>)>,
    children: Query<&Children>,
    meshes: Query<Has<MeshMaterial3d<StandardMaterial>>, With<Mesh3d>>,
    mut visible: Query<&mut Visibility, With<NatureScene>>,
    mut last_eye: Local<Option<Vec3>>,
    mut queued: Local<bool>,
) {
    let Some(eye) = camera.iter().next().map(GlobalTransform::translation) else {
        *last_eye = None;
        *queued = true;
        return;
    };
    // If neither camera position nor input components changed, a settled LOD
    // produces the same exact choice. Pending loads and work-budget backlog
    // must continue progressing even with a perfectly stationary camera.
    let reconsider_all = *last_eye != Some(eye) || *queued;
    *last_eye = Some(eye);
    *queued = false;
    let mut started = 0;
    let mut remaining = crate::preview_vegetation_snow::WORK_PER_FRAME;
    for (root, at, mut plant, derived) in &mut plants {
        if !reassess_lod(reconsider_all,at.is_changed(),plant.is_changed(),derived.is_added(),plant.pending.is_some()) { continue; }
        let size = at.scale().x.max(0.01);
        let distance = at.translation().distance(eye) / size;
        let range = if plant.tree { TREE_RANGE } else { PLANT_RANGE };
        let lod = wanted(distance, range, plant.active.0);
        if let Some((next, entity)) = plant.pending {
            if next != lod {
                // The camera turned back before the level was needed.
                commands.entity(entity).despawn();
                plant.pending = None;
                // The old request was canceled, but the currently wanted
                // third level may still need a new request next frame.
                *queued |= lod != plant.active.0;
            } else if remaining >= crate::preview_vegetation_snow::LOD_WORK[next]
                && ready(entity, &children, &meshes)
            {
                remaining -= crate::preview_vegetation_snow::LOD_WORK[next];
                if let Ok(mut v) = visible.get_mut(entity) {
                    *v = Visibility::Inherited;
                }
                commands.entity(plant.active.1).despawn();
                commands
                    .entity(root)
                    .remove::<SnowDerived>()
                    .insert(SnowSwap);
                plant.active = (next, entity);
                plant.pending = None;
            }
        } else if lod != plant.active.0 {
            if started >= SWITCHES_PER_FRAME { *queued = true; continue; }
            started += 1;
            let entity = scene(
                &mut commands,
                &assets,
                root,
                plant.stem,
                lod,
                Visibility::Hidden,
            );
            plant.pending = Some((lod, entity));
        }
    }
}

/// One line whenever the distribution settles, as evidence for proof runs.
fn report(plants: Query<&NaturePlant>, mut last: Local<[usize; 3]>, mut quiet: Local<bool>) {
    let mut counts = [0usize; 3];
    for p in &plants {
        if p.pending.is_some() {
            *quiet = false;
            return;
        }
        counts[p.active.0] += 1;
    }
    if !*quiet && counts != *last && counts.iter().sum::<usize>() > 0 {
        info!(
            "FOREST_NATURE_LODS active_lod0={} lod1={} lod2={}",
            counts[0], counts[1], counts[2]
        );
        *last = counts;
    }
    *quiet = true;
}

pub struct NatureLodPlugin;
impl Plugin for NatureLodPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(bind_tree).add_systems(
            PostUpdate,
            (select, report)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approved_original_lod_path_never_uses_claude_alias() {
        for stem in [
            "trees/birch_a",
            "conifers/pine_b",
            "groundcover/models/grass_a",
        ] {
            for lod in 0..3 {
                assert_eq!(
                    path(stem, lod),
                    format!("forest/nature/{stem}_lod{lod}.glb")
                );
            }
        }
    }

    #[test]
    fn tree_key_is_placement_based_for_both_families() {
        let p = Vec3::new(-8., 3., 5.);
        for stem in ["trees/birch_a", "conifers/pine_b", "conifers/pine_sapling"] {
            let id = frost_id(stem, p).unwrap();
            assert!(crate::preview_vegetation_snow::is_tree(id));
            assert_eq!(Some(id), frost_id(stem, p + Vec3::Y));
            assert_ne!(Some(id), frost_id(stem, p + Vec3::Z));
        }
        assert_eq!(None, frost_id("rocks-deadwood/stone_a", p));
    }

    #[test]
    fn settled_lod_skips_only_when_every_trigger_is_absent() {
        assert!(!reassess_lod(false,false,false,false,false));
        for mask in 1u8..32 {
            assert!(reassess_lod(mask&1!=0,mask&2!=0,mask&4!=0,mask&8!=0,mask&16!=0));
        }
    }

    #[test]
    fn detail_follows_distance_with_hysteresis() {
        assert_eq!(wanted(3., TREE_RANGE, 2), 0);
        assert_eq!(wanted(30., TREE_RANGE, 2), 1);
        assert_eq!(wanted(90., TREE_RANGE, 0), 2);
        // Just outside the range: approaching stays coarse, leaving stays fine.
        assert_eq!(wanted(15.5, TREE_RANGE, 1), 1);
        assert_eq!(wanted(15.5, TREE_RANGE, 0), 0);
        assert_eq!(wanted(43., TREE_RANGE, 2), 2);
        assert_eq!(wanted(43., TREE_RANGE, 1), 1);
        // A jump from full detail past both limits lands on the coarse level.
        assert_eq!(wanted(200., PLANT_RANGE, 0), 2);
    }
}
