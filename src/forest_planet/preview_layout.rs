//! Local native E247 forest slice: real authored art, fixed-earth placement,
//! road corridor shared with the ground renderer, and local cosmetic melt.
//! Not a production spherical layout or a replacement for the game collision stack.
use crate::Patch;
use bevy::{
    asset::AssetId, gltf::GltfAssetLabel, light::NotShadowCaster, prelude::*,
    world_serialization::WorldAssetRoot,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::{collections::HashMap, sync::OnceLock};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrostKind {
    Overlay,
    Tint,
    Ice,
}
#[derive(Component)]
pub struct FrostRoot {
    x: f32,
    z: f32,
    kind: FrostKind,
    initialized: bool,
    revision: u64,
    shown: f32,
    target: f32,
    band: u8,
    scale_nodes: Vec<(Entity, Vec3)>,
    tint_nodes: Vec<(Entity, Handle<StandardMaterial>)>,
}
impl FrostRoot {
    fn new(x: f32, z: f32, kind: FrostKind) -> Self {
        Self {
            x,
            z,
            kind,
            initialized: false,
            revision: u64::MAX,
            shown: 1.,
            target: 1.,
            band: 255,
            scale_nodes: Vec::new(),
            tint_nodes: Vec::new(),
        }
    }
}
fn authored(
    assets: &AssetServer,
    stem: &str,
    lod: usize,
    frost: bool,
    claude: bool,
) -> WorldAssetRoot {
    let prefix = if claude
        && (stem.starts_with("conifers/")
            || stem.starts_with("trees/")
            || stem.starts_with("rocks-deadwood/"))
    {
        "forest/claude/vegetation"
    } else if claude && (stem.starts_with("supply/") || stem.starts_with("robots/")) {
        "forest/claude/infrastructure"
    } else if claude {
        "forest/claude"
    } else {
        "forest/nature"
    };
    let suffix = if frost { "_frost" } else { "" };
    let path = format!("{prefix}/{stem}{suffix}_lod{lod}.glb");
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}
fn spawn_pair(
    commands: &mut Commands,
    assets: &AssetServer,
    stem: &str,
    lod: usize,
    x: f32,
    z: f32,
    tr: Transform,
) {
    commands.spawn((
        Name::new(format!("Village {stem}")),
        authored(assets, stem, lod, false, true),
        tr,
        Visibility::Inherited,
    ));
    commands.spawn((
        Name::new(format!("Village frost {stem}")),
        authored(assets, stem, lod, true, true),
        tr,
        Visibility::Inherited,
        FrostRoot::new(x, z, FrostKind::Overlay),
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

// LOD1 canopy vertices measured directly from the authored GLBs (same root frame).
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
// These are measured points from the corresponding textured LOD0 foliage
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

const UNDERSTORY_CLAUDE: &[&str] = &[
    "conifers/pine_sapling",
    "conifers/creeping_mountain_pine",
    "trees/frost_willow_a",
    "trees/frost_willow_b",
    "trees/frost_willow_c",
    "trees/mountain_birch",
    "rocks-deadwood/fallen_log",
    "rocks-deadwood/root_stump",
];
const UNDERSTORY_ORIGINAL: &[&str] = &[
    "rocks-deadwood/mossy_glacial_boulder",
    "rocks-deadwood/stone_a",
    "rocks-deadwood/stone_b",
    "rocks-deadwood/stone_cluster",
    "rocks-deadwood/stone_tall",
    "rocks-deadwood/basalt_cluster",
    "rocks-deadwood/basalt_spire",
    "rocks-deadwood/twig_pebble_group",
    "groundcover/models/grass_a",
    "groundcover/models/grass_sparse",
    "groundcover/models/moss_patch_a",
    "groundcover/models/lichen_mat_a",
    "groundcover/models/alpine_cushion_a",
    "groundcover/models/dry_tuft",
    "groundcover/models/succulent_rosette_a",
    "groundcover/models/marsh_plant_low_a",
    "groundcover/models/coastal_reed",
    "shrub-flower/bush_a",
    "shrub-flower/berry_bush",
    "shrub-flower/bush_flowering",
    "shrub-flower/fern",
    "shrub-flower/plant_flowering",
    "shrub-flower/alpine_flower_carpet",
    "fungi/fungus_cluster",
    "fungi/fungus_low_mat",
    "fungi/fungus_coral_cluster",
    "fungi/fungus_canopy",
    "fungi/fungus_spire",
    "fungi/fungus_luminous_group",
];

pub fn spawn_layout(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    patch: &Patch,
) {
    let mut blocks = Vec::new();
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
                authored(assets, b.model, 0, false, true),
                tr,
                Visibility::Inherited,
                FrostRoot::new(b.x, b.z, FrostKind::Tint),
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
            authored(assets, stem, 1, false, true),
            yaw_transform(x, y, z, yaw, 1.),
            Visibility::Inherited,
            FrostRoot::new(x, z, FrostKind::Tint),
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
                dock_count += 1;
            }
            break;
        }
    }

    // Jittered deterministic planting on earth with broad density fields and
    // open areas around both villages. Every tree uses Claudes textured GLBs,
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
                    Name::new(format!("Woodland {stem} (Claude PBR LOD{lod})")),
                    authored(assets, stem, lod, false, true),
                    tr,
                    Visibility::Inherited,
                    FrostRoot::new(x, z, FrostKind::Tint),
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
                            FrostRoot::new(x, z, FrostKind::Ice),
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
            trees += 1;
        }
    }
    // Understory in irregular small groups, with all approved categories
    // represented in the native scene rather than a separate art gallery.
    let mut under = 0;
    let mut understory_lods = [0usize; 3];
    let mut understory_claude = 0usize;
    let mut plants: Vec<Vec2> = Vec::new();
    let mut model = 0usize;
    for _i in 0..1100 {
        if under >= 130 {
            break;
        }
        let x = (next_random(&mut random) * 2. - 1.) * (crate::HALF - 5.);
        let z = (next_random(&mut random) * 2. - 1.) * (crate::HALF - 5.);
        let edge = path_distance(x, z) - path_width(x, z);
        if edge < 0.7 || edge > 32. || !can_place(patch, x, z, 0.85) {
            continue;
        }
        if blocks
            .iter()
            .any(|(p, r)| p.distance(Vec2::new(x, z)) < r + 0.82)
            || plants.iter().any(|p| p.distance(Vec2::new(x, z)) < 1.6)
        {
            continue;
        }
        let (stem, claude) = if model % 3 == 0 {
            (
                UNDERSTORY_CLAUDE[(model / 3) % UNDERSTORY_CLAUDE.len()],
                true,
            )
        } else {
            (
                UNDERSTORY_ORIGINAL[(model - model / 3 - 1) % UNDERSTORY_ORIGINAL.len()],
                false,
            )
        };
        let scale = 0.80 + next_random(&mut random) * 0.65;
        let lod = vegetation_lod(x, z, edge);
        understory_lods[lod] += 1;
        understory_claude += usize::from(claude);
        let source = if claude {
            "Claude PBR"
        } else {
            "approved nature"
        };
        commands.spawn((
            Name::new(format!("Understory {stem} ({source} LOD{lod})")),
            authored(assets, stem, lod, false, claude),
            yaw_transform(
                x,
                patch.height(x, z) - 0.015,
                z,
                next_random(&mut random) * TAU,
                scale,
            ),
            Visibility::Inherited,
            FrostRoot::new(x, z, FrostKind::Tint),
        ));
        plants.push(Vec2::new(x, z));
        if stem.contains("stone_tall") || stem.contains("basalt_spire") || stem.contains("boulder")
        {
            blocks.push((Vec2::new(x, z), 0.38));
        }
        under += 1;
        model += 1;
    }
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
        "FOREST_NATURE_LODS trees_claude_lod0={} lod1={} lod2={} understory_claude={} approved={} lod0={} lod1={} lod2={}",
        tree_lods[0],
        tree_lods[1],
        tree_lods[2],
        understory_claude,
        under - understory_claude,
        understory_lods[0],
        understory_lods[1],
        understory_lods[2]
    );
}

#[derive(Default)]
pub struct FrostPalette(HashMap<(AssetId<StandardMaterial>, u8), Handle<StandardMaterial>>);

/// Cosmetic-only animation. Frost is sampled from the authoritative sparse
/// scalar surface. Authored frost nodes keep their original local X/Z and
/// attachment translation; only their melt axis local Y is reduced.
pub fn animate_frost(
    time: Res<Time>,
    patch: Res<Patch>,
    mut roots: Query<(Entity, &mut FrostRoot)>,
    children: Query<&Children>,
    mut named: Query<(&Name, &mut Transform, &mut Visibility)>,
    mut primitive_mats: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut palette: Local<FrostPalette>,
) {
    for (root, mut frost) in &mut roots {
        if !frost.initialized {
            match frost.kind {
                FrostKind::Ice => {
                    if let Ok((_, tr, _)) = named.get(root) {
                        frost.scale_nodes.push((root, tr.scale));
                    }
                }
                FrostKind::Overlay => {
                    for e in children.iter_descendants(root) {
                        if let Ok((name, tr, _)) = named.get(e) {
                            let s = name.as_str();
                            if s.contains("Frost_") || s.contains("Eiszapfen_") {
                                frost.scale_nodes.push((e, tr.scale));
                            }
                        }
                    }
                }
                FrostKind::Tint => {
                    for e in children.iter_descendants(root) {
                        if let Ok(mat) = primitive_mats.get(e) {
                            frost.tint_nodes.push((e, mat.0.clone()));
                        }
                    }
                }
            }
            frost.initialized = !frost.scale_nodes.is_empty()
                || !frost.tint_nodes.is_empty()
                || (frost.kind == FrostKind::Overlay && children.get(root).is_ok());
            if !frost.initialized {
                continue;
            }
        }
        if frost.revision != patch.revision {
            frost.revision = patch.revision;
            frost.target = patch.frost(frost.x, frost.z).clamp(0., 1.);
        }
        let previous = frost.shown;
        let delta = frost.target - frost.shown;
        if delta.abs() > 0.0001 {
            frost.shown += delta.signum() * (time.delta_secs().min(0.08) * 1.8).min(delta.abs());
        }
        let shown = frost.shown;
        // First pass must run even for initially fully frozen roots.
        if frost.band != 255 && (previous - shown).abs() < 0.0001 {
            continue;
        }
        if frost.kind == FrostKind::Tint {
            // Shared quantized palette preserves exact authored PBR textures and
            // material handles on complete melt; not one new material per tree.
            let band = (shown * 7.).round().clamp(0., 7.) as u8;
            if frost.band != band {
                for (e, original) in &frost.tint_nodes {
                    let Ok(mut mat) = primitive_mats.get_mut(*e) else {
                        continue;
                    };
                    if band == 0 {
                        mat.0 = original.clone();
                        continue;
                    }
                    let key = (original.id(), band);
                    let handle = if let Some(h) = palette.0.get(&key) {
                        h.clone()
                    } else {
                        let Some(mut authored) = materials.get(original).cloned() else {
                            continue;
                        };
                        let c = authored.base_color.to_srgba();
                        let t = (band as f32 / 7.) * 0.66;
                        authored.base_color = Color::srgba(
                            c.red + (0.76 - c.red) * t,
                            c.green + (0.88 - c.green) * t,
                            c.blue + (0.92 - c.blue) * t,
                            c.alpha,
                        );
                        let h = materials.add(authored);
                        palette.0.insert(key, h.clone());
                        h
                    };
                    mat.0 = handle;
                }
                frost.band = band;
            }
        } else {
            for (e, base) in &frost.scale_nodes {
                if let Ok((_, mut tr, mut visibility)) = named.get_mut(*e) {
                    tr.scale = Vec3::new(base.x, base.y * shown.max(0.001), base.z);
                    *visibility = if shown < 0.012 {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                }
            }
            if frost.kind == FrostKind::Overlay {
                if let Ok((_, _, mut visible)) = named.get_mut(root) {
                    *visible = if shown < 0.012 {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                }
            }
            frost.band = 0;
        }
    }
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
    fn positive_roads_and_meandering_corridors() {
        assert!(path_distance(-100., 100.) > path_width(-100., 100.));
        assert!(path_width(0., 20.) > path_width(-25., -58.));
    }
}
