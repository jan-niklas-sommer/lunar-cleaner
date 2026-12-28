//! Local native E247 forest slice: real authored art, fixed-earth placement,
//! road corridor shared with the ground renderer, and local cosmetic melt.
//! Not a production spherical layout or a replacement for the game collision stack.
use crate::Patch;
use bevy::{
    gltf::GltfAssetLabel, light::NotShadowCaster, prelude::*, world_serialization::WorldAssetRoot,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::OnceLock;

// The main route sweeps between two hamlets instead of making a road grid.
// Widths are half-widths in m; constants describe the authored preview map.
const MAIN: &[(f32, f32)] = &[
    (3., 105.),
    (0., 50.),
    (0., 20.),
    (0., -5.),
    (-4., -12.),
    (-8., -22.),
    (-6., -28.),
    (1., -37.),
    (4., -44.),
    (6., -53.),
    (6., -63.),
    (3., -82.),
    (10., -101.),
    (20., -120.),
];
const EAST: &[(f32, f32)] = &[
    (0., -5.),
    (9., -7.),
    (20., -11.),
    (30., -16.),
    (40., -20.),
    (49., -20.),
    (62., -20.),
    (72., -27.),
    (83., -27.),
    (99., -23.),
    (124., -28.),
];
const BASE: &[(f32, f32)] = &[(0., -5.), (-8., -2.), (-15., 0.), (-20., 1.)];
const LAKE: &[(f32, f32)] = &[
    (6., -53.),
    (-2., -54.),
    (-12., -51.),
    (-20., -54.),
    (-28., -61.),
];
const BARN: &[(f32, f32)] = &[(62., -20.), (65., -26.), (66., -32.), (68., -34.)];
const WEST_COTTAGES: &[(f32, f32)] = &[(-2., -34.), (-4., -40.), (-4., -46.)];
const EAST_COTTAGES: &[(f32, f32)] = &[(4., -44.), (10., -42.), (12., -39.)];
const SOUTH_COTTAGES: &[(f32, f32)] = &[(6., -63.), (12., -63.)];
const SOUTH_WEST: &[(f32, f32)] = &[(6., -63.), (-2., -62.), (-4., -62.)];
const EAST_NORTH: &[(f32, f32)] = &[(49., -20.), (53., -18.)];
const ROUTES: &[(&[(f32, f32)], f32)] = &[
    (MAIN, 2.45),
    (EAST, 1.85),
    (BASE, 1.75),
    (LAKE, 1.1),
    (BARN, 1.1),
    (WEST_COTTAGES, 0.9),
    (EAST_COTTAGES, 0.95),
    (SOUTH_COTTAGES, 0.9),
    (SOUTH_WEST, 0.9),
    (EAST_NORTH, 0.9),
];

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let v = b - a;
    let t = ((p - a).dot(v) / v.length_squared().max(0.001)).clamp(0., 1.);
    (p - a - v * t).length()
}
fn nearest_path(x: f32, z: f32) -> (f32, f32) {
    let p = Vec2::new(x, z);
    let mut best = (f32::INFINITY, 0.);
    for &(route, width) in ROUTES {
        for pair in route.windows(2) {
            let d = segment_distance(p, Vec2::from(pair[0]), Vec2::from(pair[1]));
            // Min edge distance rather than center distance gives clean wide/narrow intersections.
            if d - width < best.0 - best.1 {
                best = (d, width);
            }
        }
    }
    best
}
pub fn path_distance(x: f32, z: f32) -> f32 {
    nearest_path(x, z).0
}
pub fn path_width(x: f32, z: f32) -> f32 {
    nearest_path(x, z).1
}

#[derive(Clone, Copy)]
struct Building {
    model: &'static str,
    x: f32,
    z: f32,
    yaw: f32,
    // Bounding rectangles from Claude's explicit model-space collision manifest.
    xmin: f32,
    xmax: f32,
    zmin: f32,
    zmax: f32,
}
impl Building {
    fn local(self, x: f32, z: f32) -> Vec2 {
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        let dx = x - self.x;
        let dz = z - self.z;
        Vec2::new(c * dx - s * dz, s * dx + c * dz)
    }
    fn world(self, x: f32, z: f32) -> Vec2 {
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        Vec2::new(self.x + c * x + s * z, self.z - s * x + c * z)
    }
    fn overlaps(self, x: f32, z: f32, pad: f32) -> bool {
        let p = self.local(x, z);
        p.x > self.xmin - pad
            && p.x < self.xmax + pad
            && p.y > self.zmin - pad
            && p.y < self.zmax + pad
    }
}
const BUILDINGS: &[Building] = &[
    Building {
        model: "infrastructure/base/models/homebase",
        x: -20.,
        z: 18.,
        yaw: 0.,
        xmin: -6.6,
        xmax: 6.6,
        zmin: -7.9,
        zmax: 7.8,
    },
    Building {
        model: "villages/haeuser/huette_foerster",
        x: -10.,
        z: -42.,
        yaw: -FRAC_PI_2,
        xmin: -2.72,
        xmax: 3.54,
        zmin: -4.96,
        zmax: 2.82,
    },
    Building {
        model: "villages/haeuser/huette_kraeuter",
        x: 18.,
        z: -39.,
        yaw: FRAC_PI_2,
        xmin: -3.74,
        xmax: 2.92,
        zmin: -4.61,
        zmax: 2.62,
    },
    Building {
        model: "villages/haeuser/huette_fischer",
        x: -10.,
        z: -62.,
        yaw: -FRAC_PI_2,
        xmin: -2.72,
        xmax: 4.1,
        zmin: -4.86,
        zmax: 3.64,
    },
    Building {
        model: "villages/haeuser/huette_weber",
        x: 18.,
        z: -63.,
        yaw: FRAC_PI_2,
        xmin: -3.52,
        xmax: 4.34,
        zmin: -4.72,
        zmax: 2.52,
    },
    Building {
        model: "villages/haeuser/huette_ausguck",
        x: 53.,
        z: -12.,
        yaw: PI,
        xmin: -3.6,
        xmax: 2.65,
        zmin: -4.46,
        zmax: 2.65,
    },
    Building {
        model: "villages/haeuser/huette_baecker",
        x: 73.,
        z: -20.,
        yaw: 0.,
        xmin: -5.81,
        xmax: 4.54,
        zmin: -4.71,
        zmax: 2.62,
    },
    Building {
        model: "villages/nebengebaeude/scheune",
        x: 68.,
        z: -41.,
        yaw: PI,
        xmin: -3.85,
        xmax: 3.85,
        zmin: -4.8,
        zmax: 4.8,
    },
    Building {
        model: "villages/nebengebaeude/schuppen",
        x: 51.,
        z: -29.,
        yaw: 0.,
        xmin: -1.55,
        xmax: 2.89,
        zmin: -1.55,
        zmax: 1.55,
    },
];
static BLOCKERS: OnceLock<Vec<(Vec2, f32)>> = OnceLock::new();
/// Coarse exterior preview collision. Full per-wall/door/interior physics is not
/// claimed by this slice. Trunks and fixed large props recorded at actual placement.
pub fn blocked(x: f32, z: f32) -> bool {
    BUILDINGS.iter().any(|b| b.overlaps(x, z, 0.38))
        || BLOCKERS.get().is_some_and(|blocks| {
            blocks
                .iter()
                .any(|(p, r)| (*p - Vec2::new(x, z)).length_squared() < (r + 0.35).powi(2))
        })
}
fn can_place(patch: &Patch, x: f32, z: f32, pad: f32) -> bool {
    patch.water_height(x, z).is_none()
        && !BUILDINGS.iter().any(|b| b.overlaps(x, z, pad))
        && ((x + 20.).abs() > 2.9 + pad || !(-0.5 - pad..=11. + pad).contains(&z)) // homebase ramp
}

// Two disjoint loaders: the author's approved overnight nature package is
// deliberately not the Claude-material overlay. Buildings and service art
// still use Claude's source, while every vegetation family uses its exact
// original GLB and materials. No fallback to a different material source.
fn authored(assets: &AssetServer, stem: &str, lod: usize, frost: bool) -> WorldAssetRoot {
    let prefix = if stem.starts_with("supply/") || stem.starts_with("robots/") {
        "forest/claude/infrastructure"
    } else {
        "forest/claude"
    };
    let suffix = if frost { "_frost" } else { "" };
    let path = format!("{prefix}/{stem}{suffix}_lod{lod}.glb");
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}
fn approved_nature(assets: &AssetServer, stem: &str, lod: usize) -> WorldAssetRoot {
    let path = format!("forest/nature/{stem}_lod{lod}.glb");
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}
fn spawn_pair(
    commands: &mut Commands,
    assets: &AssetServer,
    stem: &str,
    lod: usize,
    _x: f32,
    _z: f32,
    tr: Transform,
) {
    commands.spawn((
        Name::new(format!("Village {stem}")),
        authored(assets, stem, lod, false),
        tr,
        Visibility::Inherited,
    ));
    commands.spawn((
        Name::new(format!("Village frost {stem}")),
        authored(assets, stem, lod, true),
        tr,
        Visibility::Inherited,
    ));
}
fn yaw_transform(x: f32, y: f32, z: f32, yaw: f32, scale: f32) -> Transform {
    Transform::from_xyz(x, y, z)
        .with_rotation(Quat::from_rotation_y(yaw))
        .with_scale(Vec3::splat(scale))
}
fn next_random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 40) as f32) / (1u32 << 24) as f32
}

// LOD1 canopy vertices measured directly from the approved original GLBs (same root frame).
// Ice bases meet the canopy rather than hover around arbitrary primitive crowns.
const TREES: &[(&str, f32, &[[f32; 3]])] = &[
    (
        "conifers/pine_a",
        0.24,
        &[
            [1.183, 1.238, 0.254],
            [-0.699, 1.012, 1.0],
            [-0.447, 1.485, -1.128],
        ],
    ),
    (
        "conifers/pine_b",
        0.31,
        &[
            [1.099, 2.299, 0.745],
            [-0.929, 2.149, 0.952],
            [-0.563, 2.228, -1.222],
        ],
    ),
    (
        "conifers/pine_sparse",
        0.24,
        &[
            [1.008, 2.003, 0.596],
            [-0.616, 1.318, 0.998],
            [-0.38, 2.42, -1.112],
        ],
    ),
    (
        "trees/birch_a",
        0.22,
        &[
            [0.761, 3.011, 0.344],
            [-0.728, 2.45, 0.619],
            [-0.633, 2.65, -0.684],
        ],
    ),
    (
        "trees/birch_b",
        0.27,
        &[
            [1.155, 2.608, 0.739],
            [-0.962, 3.167, 0.989],
            [0.117, 4.014, -1.373],
        ],
    ),
    (
        "trees/broadleaf_canopy",
        0.38,
        &[
            [1.618, 1.737, 0.891],
            [-1.545, 3.376, 1.437],
            [-0.229, 3.046, -2.069],
        ],
    ),
    ("trees/dead_tree", 0.31, &[]),
];
// These are measured points from the corresponding approved LOD0 foliage
// meshes (nearest authored vertex to the LOD1 attachment). The full-detail
// crowns use their own positions rather than inheriting the coarse anchors.
const TREE_ANCHORS_LOD0: &[&[[f32; 3]]] = &[
    &[
        [1.286, 1.143, 0.206],
        [-0.604, 1.051, 1.006],
        [-0.456, 1.493, -1.126],
    ],
    &[
        [1.099, 2.281, 0.644],
        [-0.811, 2.138, 0.912],
        [-0.573, 2.261, -1.158],
    ],
    &[
        [0.975, 2.054, 0.592],
        [-0.530, 1.329, 0.972],
        [-0.386, 2.415, -1.107],
    ],
    &[
        [0.738, 3.007, 0.303],
        [-0.678, 2.500, 0.635],
        [-0.607, 2.596, -0.624],
    ],
    &[
        [1.234, 2.701, 0.760],
        [-1.072, 3.200, 0.948],
        [0.037, 4.025, -1.400],
    ],
    &[
        [1.562, 1.857, 0.735],
        [-1.544, 3.385, 1.512],
        [-0.299, 3.028, -2.002],
    ],
    &[],
];

// Full detail in the accessible path and village corridor; medium-detail
// beyond and distant detail in the outer forest. Static placement remains
// deterministic: changing LOD must not change forest IDs or the random stream.
fn vegetation_lod(x: f32, z: f32, edge: f32) -> usize {
    let distance = Vec2::new(x, z + 27.).length();
    let village =
        Vec2::new(x, z + 51.).length() < 24. || Vec2::new(x - 63., z + 25.).length() < 24.;
    if distance < 43. || edge < 13.5 || village {
        0
    } else if distance < 83. || edge < 22. {
        1
    } else {
        2
    }
}

// Each measured radius/height is a conservative bound from the approved
// original LOD0 mesh. All three LODs keep the authored root frame. The arrays
// are also the staging inventory, so no separate hidden asset catalog exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Habitat {
    Grass,
    Shore,
    Moss,
    Flower,
    Shrub,
    Grove,
    Fungi,
    Rock,
    Deadwood,
}
#[derive(Clone, Copy, Debug)]
struct PlantSpecies {
    stem: &'static str,
    habitat: Habitat,
    radius: f32,
    height: f32,
    max_height: f32,
    count: usize,
}
const fn plant(
    stem: &'static str,
    habitat: Habitat,
    radius: f32,
    height: f32,
    max_height: f32,
    count: usize,
) -> PlantSpecies {
    PlantSpecies {
        stem,
        habitat,
        radius,
        height,
        max_height,
        count,
    }
}
const UNDERSTORY_ACCENTS: &[PlantSpecies] = &[
    plant("conifers/pine_sapling", Habitat::Grove, 1.28, 2.35, 1.12, 4),
    plant(
        "conifers/creeping_mountain_pine",
        Habitat::Grove,
        1.89,
        0.79,
        0.52,
        4,
    ),
    plant("trees/frost_willow_a", Habitat::Grove, 1.34, 1.23, 0.76, 3),
    plant("trees/frost_willow_b", Habitat::Grove, 1.57, 1.77, 0.96, 3),
    plant("trees/frost_willow_c", Habitat::Grove, 1.91, 2.43, 1.16, 3),
    plant("trees/mountain_birch", Habitat::Grove, 1.75, 1.89, 1.05, 4),
    plant(
        "rocks-deadwood/fallen_log",
        Habitat::Deadwood,
        1.46,
        0.65,
        0.56,
        5,
    ),
    plant(
        "rocks-deadwood/root_stump",
        Habitat::Deadwood,
        1.00,
        0.83,
        0.62,
        5,
    ),
];
const UNDERSTORY_APPROVED: &[PlantSpecies] = &[
    plant(
        "rocks-deadwood/mossy_glacial_boulder",
        Habitat::Rock,
        1.15,
        0.62,
        0.65,
        5,
    ),
    plant("rocks-deadwood/stone_a", Habitat::Rock, 0.78, 0.98, 0.58, 4),
    plant("rocks-deadwood/stone_b", Habitat::Rock, 0.94, 1.01, 0.60, 4),
    plant(
        "rocks-deadwood/stone_cluster",
        Habitat::Rock,
        1.28,
        1.60,
        0.66,
        4,
    ),
    plant(
        "rocks-deadwood/stone_tall",
        Habitat::Rock,
        0.72,
        1.95,
        0.90,
        2,
    ),
    plant(
        "rocks-deadwood/basalt_cluster",
        Habitat::Rock,
        0.99,
        1.11,
        0.65,
        3,
    ),
    plant(
        "rocks-deadwood/basalt_spire",
        Habitat::Rock,
        1.04,
        2.16,
        0.92,
        2,
    ),
    plant(
        "rocks-deadwood/twig_pebble_group",
        Habitat::Rock,
        0.74,
        0.23,
        0.20,
        6,
    ),
    plant(
        "groundcover/models/grass_a",
        Habitat::Grass,
        0.59,
        0.51,
        0.36,
        0,
    ),
    plant(
        "groundcover/models/grass_sparse",
        Habitat::Grass,
        0.34,
        0.39,
        0.34,
        0,
    ),
    plant(
        "groundcover/models/moss_patch_a",
        Habitat::Moss,
        0.48,
        0.07,
        0.07,
        8,
    ),
    plant(
        "groundcover/models/lichen_mat_a",
        Habitat::Moss,
        0.42,
        0.05,
        0.05,
        6,
    ),
    plant(
        "groundcover/models/alpine_cushion_a",
        Habitat::Moss,
        0.36,
        0.21,
        0.22,
        6,
    ),
    plant(
        "groundcover/models/dry_tuft",
        Habitat::Grass,
        0.16,
        0.33,
        0.30,
        0,
    ),
    plant(
        "groundcover/models/succulent_rosette_a",
        Habitat::Moss,
        0.37,
        0.24,
        0.24,
        4,
    ),
    plant(
        "groundcover/models/marsh_plant_low_a",
        Habitat::Shore,
        0.30,
        0.30,
        0.35,
        18,
    ),
    plant(
        "groundcover/models/coastal_reed",
        Habitat::Shore,
        0.25,
        0.49,
        0.43,
        20,
    ),
    plant("shrub-flower/bush_a", Habitat::Shrub, 0.76, 0.62, 0.60, 9),
    plant(
        "shrub-flower/berry_bush",
        Habitat::Shrub,
        0.64,
        0.54,
        0.52,
        7,
    ),
    plant(
        "shrub-flower/bush_flowering",
        Habitat::Shrub,
        0.79,
        0.69,
        0.61,
        8,
    ),
    plant("shrub-flower/fern", Habitat::Grove, 0.91, 0.63, 0.44, 9),
    plant(
        "shrub-flower/plant_flowering",
        Habitat::Flower,
        0.87,
        0.58,
        0.40,
        10,
    ),
    plant(
        "shrub-flower/alpine_flower_carpet",
        Habitat::Flower,
        0.79,
        0.24,
        0.24,
        12,
    ),
    plant("fungi/fungus_cluster", Habitat::Fungi, 0.71, 0.91, 0.34, 5),
    plant("fungi/fungus_low_mat", Habitat::Fungi, 0.88, 0.39, 0.24, 5),
    plant(
        "fungi/fungus_coral_cluster",
        Habitat::Fungi,
        0.61,
        0.63,
        0.29,
        4,
    ),
    plant("fungi/fungus_canopy", Habitat::Fungi, 2.52, 3.18, 0.39, 2),
    plant("fungi/fungus_spire", Habitat::Fungi, 2.19, 3.84, 0.42, 2),
    plant(
        "fungi/fungus_luminous_group",
        Habitat::Fungi,
        0.60,
        0.59,
        0.27,
        3,
    ),
];
#[derive(Clone, Copy, Debug)]
struct PlantSite {
    species: PlantSpecies,
    p: Vec2,
    scale: f32,
    yaw: f32,
    radius: f32,
}
fn road_edge(p: Vec2) -> f32 {
    let (d, w) = nearest_path(p.x, p.y);
    d - w
}
fn random_index(random: &mut u64, len: usize) -> usize {
    ((next_random(random) * len as f32) as usize).min(len.saturating_sub(1))
}
fn around(random: &mut u64, p: Vec2, lo: f32, hi: f32) -> Vec2 {
    let ang = next_random(random) * TAU;
    p + Vec2::new(ang.cos(), ang.sin()) * (lo + next_random(random) * (hi - lo))
}
fn route_shoulder(random: &mut u64, lo: f32, hi: f32) -> Vec2 {
    let (route, width) = ROUTES[random_index(random, ROUTES.len())];
    let seg = random_index(random, route.len() - 1);
    let a = Vec2::from(route[seg]);
    let b = Vec2::from(route[seg + 1]);
    let v = (b - a).normalize_or_zero();
    let side = if next_random(random) < 0.5 { -1. } else { 1. };
    a.lerp(b, next_random(random))
        + Vec2::new(-v.y, v.x) * side * (width + lo + next_random(random) * (hi - lo))
}
fn cottage_margin(random: &mut u64) -> Vec2 {
    let b = BUILDINGS[random_index(random, BUILDINGS.len())];
    let x = if next_random(random) < 0.5 {
        b.xmin - 1.5
    } else {
        b.xmax + 1.5
    };
    b.world(x, b.zmin + next_random(random) * (b.zmax - b.zmin))
}
// Dry damp ground only immediately adjoining an actual sampled lake or water
// shallow enough for the plant roots. Never infer wetlands from road position.
fn shore_zone(patch: &Patch, p: Vec2) -> bool {
    let h = patch.height(p.x, p.y);
    if let Some(w) = patch.water_height(p.x, p.y) {
        return w - h <= 0.24;
    }
    for r in [0.8, 1.7, 2.6] {
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            let q = p + Vec2::new(a.cos(), a.sin()) * r;
            if patch
                .water_height(q.x, q.y)
                .is_some_and(|w| (h - w).abs() <= 0.70)
            {
                return true;
            }
        }
    }
    false
}
fn rocky_slope(patch: &Patch, p: Vec2) -> bool {
    let dx = patch.height(p.x + 1.4, p.y) - patch.height(p.x - 1.4, p.y);
    let dz = patch.height(p.x, p.y + 1.4) - patch.height(p.x, p.y - 1.4);
    Vec2::new(dx, dz).length() / 2.8 > 0.12
}
fn foundation_clear(p: Vec2, pad: f32) -> bool {
    !BUILDINGS.iter().any(|b| b.overlaps(p.x, p.y, pad))
        && ((p.x + 20.).abs() > 2.9 + pad || !(-0.5 - pad..=11. + pad).contains(&p.y))
}
fn clear_plant(
    patch: &Patch,
    p: Vec2,
    r: f32,
    habitat: Habitat,
    blocks: &[(Vec2, f32)],
    decor: &[(Vec2, f32)],
    plants: &[PlantSite],
) -> bool {
    if p.x.abs() > crate::HALF - 2.
        || p.y.abs() > crate::HALF - 2.
        || road_edge(p) < r + 0.25
        || !foundation_clear(p, r + 0.12)
    {
        return false;
    }
    if habitat == Habitat::Shore {
        if !shore_zone(patch, p) {
            return false;
        }
    } else if patch.water_height(p.x, p.y).is_some() {
        return false;
    }
    if blocks
        .iter()
        .chain(decor)
        .any(|(q, b)| p.distance_squared(*q) < (r + *b + 0.10).powi(2))
    {
        return false;
    }
    !plants.iter().any(|other| {
        let tight = if habitat == Habitat::Grass && other.species.habitat == Habitat::Grass {
            0.58
        } else {
            0.88
        };
        p.distance_squared(other.p) < (tight * (r + other.radius) + 0.05).powi(2)
    })
}
fn try_plant(
    patch: &Patch,
    p: Vec2,
    species: PlantSpecies,
    random: &mut u64,
    blocks: &[(Vec2, f32)],
    decor: &[(Vec2, f32)],
    plants: &mut Vec<PlantSite>,
) -> bool {
    // Uniform scale: original mesh proportions and material remain intact.
    let scale = (0.66 + next_random(random) * 0.34) * species.max_height / species.height;
    let radius = species.radius * scale;
    if !clear_plant(patch, p, radius, species.habitat, blocks, decor, plants) {
        return false;
    }
    plants.push(PlantSite {
        species,
        p,
        scale,
        yaw: next_random(random) * TAU,
        radius,
    });
    true
}
fn habitat_plan(
    patch: &Patch,
    trees: &[Vec2],
    blocks: &[(Vec2, f32)],
    decor: &[(Vec2, f32)],
) -> Vec<PlantSite> {
    // Separate stream: tree locations, canopy anchors, and all old building
    // placements remain bit-for-bit deterministic even when habitat changes.
    let mut random = 0xbd64_1a71_ff39_0d87u64;
    let mut plants = Vec::new();
    let mut shore_seeds = Vec::new();
    // Bounded 4m coarse scan, only wet samples near a dry neighbor used as
    // sampling anchors. Each final candidate independently proves its depth.
    for z in -34..=34 {
        for x in -34..=34 {
            let p = Vec2::new(x as f32 * 4., z as f32 * 4.);
            if patch.water_height(p.x, p.y).is_some()
                && [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                    .iter()
                    .any(|d| {
                        let q = p + *d * 3.;
                        patch.water_height(q.x, q.y).is_none()
                    })
            {
                shore_seeds.push(p);
            }
        }
    }
    // Larger features first, then meadow carpet. For each family, a bounded
    // budget of attempts and count; fungi stay under trees or by deadwood.
    for species in UNDERSTORY_ACCENTS
        .iter()
        .chain(UNDERSTORY_APPROVED)
        .copied()
    {
        if species.habitat == Habitat::Grass {
            continue;
        }
        let mut count = 0;
        for i in 0..(species.count * 42) {
            if count >= species.count {
                break;
            }
            let p = match species.habitat {
                Habitat::Shore => {
                    if shore_seeds.is_empty() {
                        break;
                    }
                    let center = shore_seeds[random_index(&mut random, shore_seeds.len())];
                    around(&mut random, center, 0.2, 5.0)
                }
                Habitat::Grove | Habitat::Deadwood | Habitat::Fungi => {
                    if trees.is_empty() {
                        break;
                    }
                    let center = trees[random_index(&mut random, trees.len())];
                    around(&mut random, center, 1.3, 5.2)
                }
                Habitat::Rock if i % 4 == 0 && !shore_seeds.is_empty() => {
                    let center = shore_seeds[random_index(&mut random, shore_seeds.len())];
                    around(&mut random, center, 2., 5.8)
                }
                Habitat::Moss if i % 2 == 0 && !trees.is_empty() => {
                    let center = trees[random_index(&mut random, trees.len())];
                    around(&mut random, center, 0.8, 3.8)
                }
                Habitat::Flower | Habitat::Shrub if i % 4 == 0 => cottage_margin(&mut random),
                _ => route_shoulder(&mut random, 1.7, 20.),
            };
            let edge = road_edge(p);
            if species.habitat != Habitat::Shore && edge > 36. {
                continue;
            }
            if species.habitat == Habitat::Grove && species.max_height > 0.75 && edge < 3.2 {
                continue;
            }
            if species.habitat == Habitat::Rock && !(rocky_slope(patch, p) || shore_zone(patch, p))
            {
                continue;
            }
            if try_plant(patch, p, species, &mut random, blocks, decor, &mut plants) {
                count += 1;
            }
        }
    }
    let grasses: Vec<_> = UNDERSTORY_APPROVED
        .iter()
        .copied()
        .filter(|s| s.habitat == Habitat::Grass)
        .collect();
    let mut grass_count = 0;
    // Patchy short grass in irregular pockets along the two main paths and
    // village/clearing margins rather than grid or continuous fence of plants.
    for i in 0..190 {
        if grass_count >= 420 {
            break;
        }
        let center = if i < 8 {
            Vec2::new(if i % 2 == 0 { -4.5 } else { 4.5 }, 29. - i as f32 * 3.1)
        } else if i % 7 == 0 {
            cottage_margin(&mut random)
        } else if i % 5 == 0 {
            route_shoulder(&mut random, 9., 25.)
        } else {
            route_shoulder(&mut random, 1.0, 7.8)
        };
        let mut group = 0;
        let limit = 4 + random_index(&mut random, 5);
        let radius = 1.35 + next_random(&mut random) * 1.1;
        for _ in 0..20 {
            if group >= limit || grass_count >= 420 {
                break;
            }
            let p = around(&mut random, center, 0., radius);
            let v = next_random(&mut random);
            let species = grasses[if v < 0.63 {
                0
            } else if v < 0.92 {
                1
            } else {
                2
            }];
            if try_plant(patch, p, species, &mut random, blocks, decor, &mut plants) {
                group += 1;
                grass_count += 1;
            }
        }
    }
    plants
}

pub fn spawn_layout(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    patch: &Patch,
) {
    let mut blocks = Vec::new();
    let mut habitat_decor = Vec::new();
    let mut tree_sites = Vec::new();
    let mut random = 0xf07e_574a_5350_5249u64;
    let ice_mesh = meshes.add(Cone::new(0.060, 1.0));
    let ice_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.67, 0.85, 0.94),
        perceptual_roughness: 0.31,
        metallic: 0.08,
        ..default()
    });
    let pier_mesh = meshes.add(Cuboid::new(0.56, 1., 0.56));
    let pier_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.34, 0.29, 0.24),
        perceptual_roughness: 0.98,
        ..default()
    });

    for (i, b) in BUILDINGS.iter().copied().enumerate() {
        let mut y = patch.height(b.x, b.z);
        // Keep authored floor above fixed terrain; model foundations are buried.
        // Small support piers span low corners, never shape/modify the earth.
        if i > 0 {
            for dx in [-0.70, 0., 0.70] {
                for dz in [-0.65, 0., 0.65] {
                    let p = b.world(dx * b.xmax.abs().min(b.xmin.abs()), dz * 2.7);
                    y = y.max(patch.height(p.x, p.y) - 0.18);
                }
            }
        }
        let tr = yaw_transform(b.x, y, b.z, b.yaw, 1.);
        if i == 0 {
            commands.spawn((
                Name::new("Original Claude Homebase"),
                authored(assets, b.model, 0, false),
                tr,
                Visibility::Inherited,
            ));
        } else {
            // LOD1 for east hamlet, full authored LOD0 near first village.
            spawn_pair(
                commands,
                assets,
                b.model,
                if i <= 4 { 0 } else { 1 },
                b.x,
                b.z,
                tr,
            );
            for dx in [-1., 1.] {
                for dz in [-1., 1.] {
                    let p = b.world(
                        dx * (b.xmax.abs().min(b.xmin.abs()) - 0.44).max(0.4),
                        dz * 1.65,
                    );
                    let ground = patch.height(p.x, p.y);
                    let gap = y - ground;
                    if gap > 0.16 {
                        commands.spawn((
                            Name::new("Masonry foundation support"),
                            Mesh3d(pier_mesh.clone()),
                            MeshMaterial3d(pier_mat.clone()),
                            Transform::from_xyz(p.x, ground + (gap - 0.18) * 0.5, p.y)
                                .with_scale(Vec3::new(1., gap + 0.18, 1.))
                                .with_rotation(Quat::from_rotation_y(b.yaw)),
                        ));
                    }
                }
            }
        }
    }

    // Existing authored supply and parked robots form a small homebase service
    // yard. These are currently visuals, not active automation or shop items.
    let service = [
        ("supply/solarzelle", -32., 12., 0.25, 1.45),
        ("supply/solarzelle", -32., 16., 0.25, 1.45),
        ("supply/speicher", -34.5, 14., 0.12, 1.3),
        ("supply/gasfeld", -38., 5., 0., 3.3),
        ("supply/gasanschluss", -34., 5., 0., 0.8),
        ("supply/pipeline", -33., 5., 0., 0.55),
        ("supply/pipe", -31.8, 5., 0., 0.76),
        ("supply/pipe_support", -30.4, 5., 0., 0.3),
        ("supply/coupling", -29.5, 5., 0., 1.0),
        ("robots/grosser_roboter", -29., 11., FRAC_PI_2, 1.6),
        ("robots/kleiner_roboter", -27.8, 5.5, 0.2, 0.55),
        ("robots/helper", -27.7, 8.0, -0.5, 0.4),
    ];
    for (stem, x, z, yaw, radius) in service {
        if !can_place(patch, x, z, 0.2) {
            continue;
        }
        let y = patch.height(x, z) + if stem.ends_with("/helper") { 0.60 } else { 0. };
        commands.spawn((
            Name::new(format!("Parked service art {stem}")),
            authored(assets, stem, 1, false),
            yaw_transform(x, y, z, yaw, 1.),
            Visibility::Inherited,
        ));
        blocks.push((Vec2::new(x, z), radius));
    }

    // Handmade outdoor details, not a row of catalog assets; small believable
    // clusters: wayfinding, garden, village well, picnic place, work yard.
    let details: &[(&str, f32, f32, f32, f32)] = &[
        ("wegweiser", 3., -4., 0., 0.18),
        ("dorfbogen", -6.8, -28.4, 0.30, 0.),
        ("laternenmast", 4.7, -35.3, 0., 0.18),
        ("laternenmast", -0.6, -50.3, 0., 0.18),
        ("briefkasten", -4.1, -40.2, -FRAC_PI_2, 0.20),
        ("bank", -0.2, -34.9, 0.2, 0.4),
        ("brunnen", 12., -49., 0.6, 1.03),
        ("hochbeet", 22., -34.4, 0., 0.8),
        ("gartentor", 24.2, -37.4, FRAC_PI_2, 0.),
        ("zaun", 24.2, -39.4, FRAC_PI_2, 0.),
        ("zaun_pfosten", 24.2, -40.4, 0., 0.15),
        ("zaun", 24.2, -41.4, FRAC_PI_2, 0.),
        ("holzlager", -15.8, -45., -0.1, 0.85),
        ("hackklotz", -15.5, -39., 0.5, 0.32),
        ("handkarren", 11.3, -57., -0.6, 0.6),
        ("waescheleine", 24., -63., 0.35, 0.),
        ("vogelhaus", -19.1, -55.2, 0.9, 0.13),
        ("bank", -24., -59., FRAC_PI_2, 0.4),
        ("wegweiser", 40.2, -17.2, 0.4, 0.15),
        ("laternenmast", 58., -23., 0., 0.2),
        ("brunnen", 59., -13., 0., 1.03),
        ("hochbeet", 78., -15., 0.25, 0.8),
        ("briefkasten", 65., -15., 1.8, 0.18),
        ("handkarren", 74., -34., 0.4, 0.55),
        ("hackklotz", 62.5, -40., 0., 0.33),
        ("holzlager", 47.3, -30., FRAC_PI_2, 0.85),
        ("veranda_modul", 18., -72., PI, 0.65),
    ];
    let mut detail_count = 0;
    for &(name, x, z, yaw, radius) in details {
        if !can_place(patch, x, z, 0.15) {
            continue;
        }
        let stem = format!("villages/details/{name}");
        let tr = yaw_transform(x, patch.height(x, z), z, yaw, 1.);
        spawn_pair(
            commands,
            assets,
            &stem,
            if x > 40. { 1 } else { 0 },
            x,
            z,
            tr,
        );
        if radius > 0. {
            blocks.push((Vec2::new(x, z), radius));
        }
        if name == "dorfbogen" {
            // Gate has an authored clear 4 m opening, block only poles.
            let rot = Quat::from_rotation_y(yaw);
            for dx in [-2.3, 2.3] {
                let v = rot * Vec3::new(dx, 0., 0.);
                blocks.push((Vec2::new(x + v.x, z + v.z), 0.38));
            }
        }
        habitat_decor.push((Vec2::new(x, z), radius.max(0.45)));
        detail_count += 1;
    }
    // Place dock and boat where the actual static sampler crosses into water.
    let mut dock_count = 0;
    for z in [-60., -66., -72., -78.] {
        let edge = (-100..=-29).rev().find_map(|x| {
            let xf = x as f32;
            patch
                .water_height(xf, z)
                .filter(|_| patch.water_height(xf + 2., z).is_none())
                .map(|w| (xf, w))
        });
        if let Some((x, w)) = edge {
            for i in [0., 1., 2.] {
                let px = x - 1.6 * i;
                let local_w = patch.water_height(px, z).unwrap_or(w);
                spawn_pair(
                    commands,
                    assets,
                    "villages/details/steg",
                    0,
                    px,
                    z,
                    yaw_transform(px, local_w + 0.12, z, FRAC_PI_2, 1.),
                );
                habitat_decor.push((Vec2::new(px, z), 1.25));
                dock_count += 1;
            }
            if let Some(w2) = patch.water_height(x - 3., z + 2.2) {
                spawn_pair(
                    commands,
                    assets,
                    "villages/details/ruderboot",
                    0,
                    x - 3.,
                    z + 2.2,
                    yaw_transform(x - 3., w2 - 0.08, z + 2.2, -FRAC_PI_2, 1.),
                );
                habitat_decor.push((Vec2::new(x - 3., z + 2.2), 1.85));
                dock_count += 1;
            }
            break;
        }
    }

    // Jittered deterministic planting on earth with broad density fields and
    // open areas around both villages. Every tree uses the approved original GLB,
    // LOD0 along the visible path, LOD1/2 away from the core play corridor.
    let mut trees = 0;
    let mut tree_lods = [0usize; 3];
    for iz in -16..=16 {
        for ix in -16..=16 {
            let x = ix as f32 * 8.15 + (next_random(&mut random) - 0.5) * 5.5;
            let z = iz as f32 * 8.15 + (next_random(&mut random) - 0.5) * 5.5;
            if x.abs() > crate::HALF - 3. || z.abs() > crate::HALF - 3. {
                continue;
            }
            let edge = path_distance(x, z) - path_width(x, z);
            if edge < 3.1 || !can_place(patch, x, z, 3.4) {
                continue;
            }
            let near_hamlet = (Vec2::new(x + 0., z + 51.)).length() < 20.
                || (Vec2::new(x - 63., z + 25.)).length() < 19.;
            if near_hamlet && next_random(&mut random) > 0.26 {
                continue;
            }
            let density =
                0.43 + 0.19 * (x * 0.049 + z * 0.035).sin() + 0.12 * (z * 0.072 - x * 0.021).cos();
            if next_random(&mut random) > density.clamp(0.14, 0.78) {
                continue;
            }
            if blocks
                .iter()
                .any(|(p, r)| p.distance(Vec2::new(x, z)) < r + 2.5)
            {
                continue;
            }
            let idx = (next_random(&mut random) * TREES.len() as f32) as usize;
            let idx = idx.min(TREES.len() - 1);
            let (stem, r, anchors) = TREES[idx];
            let scale = 0.90 + next_random(&mut random) * 0.60;
            let yaw = next_random(&mut random) * TAU;
            let near = (Vec2::new(x, z + 27.)).length() < 83. || edge < 12.;
            let lod = vegetation_lod(x, z, edge);
            tree_lods[lod] += 1;
            let anchors = if lod == 0 {
                TREE_ANCHORS_LOD0[idx]
            } else {
                anchors
            };
            let tr = yaw_transform(x, patch.height(x, z) - 0.025, z, yaw, scale);
            let e = commands
                .spawn((
                    Name::new(format!("Woodland {stem} (approved nature LOD{lod})")),
                    approved_nature(assets, stem, lod),
                    tr,
                    Visibility::Inherited,
                ))
                .id();
            // Retain the prior random decisions and exact deterministic placement.
            if near && edge < 16. {
                for a in anchors {
                    let length = 0.22 + next_random(&mut random) * 0.23;
                    let anchor = commands
                        .spawn((
                            Name::new("Canopy icicle anchor"),
                            Transform::from_translation(Vec3::from_array(*a) + Vec3::Y * 0.015),
                            Visibility::Inherited,
                            ChildOf(e),
                        ))
                        .id();
                    commands.spawn((
                        Name::new("Canopy icicle"),
                        Mesh3d(ice_mesh.clone()),
                        MeshMaterial3d(ice_mat.clone()),
                        Transform::from_xyz(0., -length * 0.5, 0.)
                            .with_rotation(Quat::from_rotation_x(PI))
                            .with_scale(Vec3::new(0.65, length, 0.65)),
                        Visibility::Inherited,
                        NotShadowCaster,
                        ChildOf(anchor),
                    ));
                }
            }
            blocks.push((Vec2::new(x, z), r * scale));
            tree_sites.push(Vec2::new(x, z));
            trees += 1;
        }
    }
    let plants = habitat_plan(patch, &tree_sites, &blocks, &habitat_decor);
    let mut habitat_counts = [0usize; 9];
    let mut understory_lods = [0usize; 3];
    let under = plants.len();
    let mut max_grass = 0f32;
    let mut grass_noncolliding = 0usize;
    for site in &plants {
        let PlantSite {
            species,
            p,
            scale,
            yaw,
            radius,
        } = *site;
        // These are actual placement assertions for the authoritative route,
        // foundations and lake surface, rather than a picture-only claim.
        assert!(road_edge(p) >= radius + 0.25 - 1e-4 && foundation_clear(p, radius + 0.12));
        if species.habitat == Habitat::Shore {
            assert!(shore_zone(patch, p));
        } else {
            assert!(patch.water_height(p.x, p.y).is_none());
        }
        habitat_counts[species.habitat as usize] += 1;
        let lod = vegetation_lod(p.x, p.y, road_edge(p));
        understory_lods[lod] += 1;
        commands.spawn((
            Name::new(format!(
                "Understory {} (approved nature LOD{lod})",
                species.stem
            )),
            approved_nature(assets, species.stem, lod),
            yaw_transform(p.x, patch.height(p.x, p.y) - 0.005, p.y, yaw, scale),
            Visibility::Inherited,
        ));
        if species.habitat == Habitat::Grass {
            max_grass = max_grass.max(species.height * scale);
            grass_noncolliding += 1;
        }
        // Retain coarse large-rock collisions; grass and all soft plants never
        // enter the player collision vector, so a meadow stays walkable.
        if species.stem.contains("stone_tall")
            || species.stem.contains("basalt_spire")
            || species.stem.contains("boulder")
        {
            blocks.push((p, radius.min(0.38)));
        }
    }
    info!(
        "FOREST_HABITAT grass={} shore={} moss={} flowers={} shrubs={} grove={} fungi={} rocks={} deadwood={} max_grass_m={:.3} grass_noncolliding={} shore_asserts={} road_asserts={} claude_nature=0",
        habitat_counts[0],
        habitat_counts[1],
        habitat_counts[2],
        habitat_counts[3],
        habitat_counts[4],
        habitat_counts[5],
        habitat_counts[6],
        habitat_counts[7],
        habitat_counts[8],
        max_grass,
        grass_noncolliding,
        habitat_counts[1],
        under
    );
    let _ = BLOCKERS.set(blocks);
    info!(
        "FOREST_LAYOUT_SPAWNED buildings={} village_details={} shoreline_props={} trees={} understory={}",
        BUILDINGS.len(),
        detail_count,
        dock_count,
        trees,
        under
    );
    info!(
        "FOREST_NATURE_LODS trees_approved_lod0={} lod1={} lod2={} understory_approved={} lod0={} lod1={} lod2={} claude_nature=0",
        tree_lods[0],
        tree_lods[1],
        tree_lods[2],
        under,
        understory_lods[0],
        understory_lods[1],
        understory_lods[2]
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spawn_and_village_road_clearance() {
        for (x, z) in [
            (0., 20.),
            (0., -5.),
            (-8., -22.),
            (1., -37.),
            (6., -53.),
            (62., -20.),
        ] {
            assert!(path_distance(x, z) <= 0.01);
            assert!(path_width(x, z) > 0.);
            assert!(!blocked(x, z), "road center obstructed at {x},{z}");
        }
        for b in BUILDINGS {
            assert!(blocked(b.x, b.z));
        }
    }
    #[test]
    fn dense_low_grass_and_shore_species_follow_real_seed42_habitat() {
        let patch = crate::Patch::new(crate::default_up());
        let mut trees = Vec::new();
        // Sample actual dry support points around the same route corridors.
        for z in -15..=15 {
            for x in -15..=15 {
                let p = Vec2::new(x as f32 * 8.15, z as f32 * 8.15);
                if road_edge(p) > 3.1 && road_edge(p) < 35. && can_place(&patch, p.x, p.y, 3.4) {
                    trees.push(p);
                }
            }
        }
        let blocks: Vec<_> = trees.iter().map(|p| (*p, 0.38)).collect();
        let plants = habitat_plan(&patch, &trees, &blocks, &[]);
        let same = habitat_plan(&patch, &trees, &blocks, &[]);
        assert_eq!(plants.len(), same.len());
        assert!(
            plants
                .iter()
                .zip(&same)
                .all(|(a, b)| a.species.stem == b.species.stem
                    && a.p == b.p
                    && a.scale.to_bits() == b.scale.to_bits())
        );
        let grass: Vec<_> = plants
            .iter()
            .filter(|s| s.species.habitat == Habitat::Grass)
            .collect();
        let reeds: Vec<_> = plants
            .iter()
            .filter(|s| s.species.habitat == Habitat::Shore)
            .collect();
        assert!(grass.len() >= 250 && grass.len() <= 420);
        assert!(!reeds.is_empty(), "actual lake should have wet margins");
        assert!(
            grass
                .iter()
                .all(|s| s.species.height * s.scale <= 0.36 + 1e-5)
        );
        assert!(reeds.iter().all(|s| shore_zone(&patch, s.p)));
        assert!(
            plants
                .iter()
                .all(|s| road_edge(s.p) >= s.radius + 0.25 - 1e-4
                    && foundation_clear(s.p, s.radius + 0.12))
        );
        println!(
            "FOREST_HABITAT_TEST actual_seed=42 grass={} reeds={} total={} deterministic=true",
            grass.len(),
            reeds.len(),
            plants.len()
        );
    }
    #[test]
    fn positive_roads_and_meandering_corridors() {
        assert!(path_distance(-100., 100.) > path_width(-100., 100.));
        assert!(path_width(0., 20.) > path_width(-25., -58.));
    }
}
