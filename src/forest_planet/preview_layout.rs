//! Local native E247 forest slice: real authored art, fixed-earth placement,
//! road corridor shared with the ground renderer, and local cosmetic melt.
//! Not a production spherical layout or a replacement for the game collision stack.
use crate::Patch;
use bevy::{
    gltf::GltfAssetLabel, light::NotShadowCaster, prelude::*, world_serialization::WorldAssetRoot,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

#[path = "preview_homebase.rs"]
mod homebase;

#[path = "preview_building_data.rs"]
mod building_data;
use building_data::{BoxData, CABIN_DATA, CabinData, DoorData};
#[path = "preview_nature_lod.rs"]
pub mod nature_lod;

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

#[derive(Clone, Copy, Debug)]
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
        model: homebase::MODEL,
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
// Fixed E246 footprints from villages/details.py. Keep the larger vegetation
// spacing radii for layout generation, then replace them for walking only.
static SOLID_PROPS: OnceLock<Vec<Building>> = OnceLock::new();
const GATE: &str = "villages/details/gartentor";
fn solid_prop(name: &str, x: f32, z: f32, yaw: f32) -> Option<Building> {
    let (model, xmin, xmax, zmin, zmax) = match name {
        "zaun" => ("zaun", -1.06, 1., -0.07, 0.10),
        "zaun_pfosten" => ("zaun_pfosten", -0.09, 0.09, -0.05, 0.14),
        "gartentor" => (GATE, -0.88, 0.88, -0.10, 0.10),
        "bank" => ("bank", -0.80, 0.80, -0.26, 0.34),
        "hochbeet" => ("hochbeet", -0.92, 0.92, -0.50, 0.50),
        "holzlager" => ("holzlager", -1.20, 1.20, -0.42, 0.42),
        "handkarren" => ("handkarren", -0.70, 0.70, -0.84, 1.44),
        _ => return None,
    };
    Some(Building {
        model,
        x,
        z,
        yaw,
        xmin,
        xmax,
        zmin,
        zmax,
    })
}
fn solid_prop_blocks(b: &Building, x: f32, z: f32) -> bool {
    let p = b.local(x, z);
    if b.model == GATE {
        circle_rect(
            Vec2::new(p.x.abs(), p.y),
            0.68,
            0.88,
            -0.10,
            0.10,
            BODY_RADIUS,
        ) || blocked_local(cabin_data(GATE).unwrap(), p)
    } else {
        circle_rect(p, b.xmin, b.xmax, b.zmin, b.zmax, BODY_RADIUS)
    }
}
static BLOCKERS: OnceLock<Vec<(Vec2, f32)>> = OnceLock::new();
const BODY_RADIUS: f32 = 0.30;
const BODY_HEIGHT: f32 = 1.74;
const LOW_STEP: f32 = 0.20;

fn cabin_data(model: &str) -> Option<&'static CabinData> {
    static HOME: CabinData = CabinData {
        model: homebase::MODEL,
        boxes: &[],
        cylinders: &[],
        doors: homebase::DOORS,
        targets: &[("hinter_Haustuer", [0., homebase::DECK, -3.30])],
    };
    static GARDEN: CabinData = CabinData {
        model: GATE,
        boxes: &[],
        cylinders: &[],
        targets: &[],
        doors: &[DoorData {
            name: "Tor",
            hinge: [-0.61, 0.10, -0.02],
            closed_degrees: 0.,
            open_degrees: -86.,
            leaf: [0., 1.28, 0., 0.95],
            depth: [-0.095, 0.070],
        }],
    };
    if model == GATE {
        Some(&GARDEN)
    } else if model == homebase::MODEL {
        Some(&HOME)
    } else {
        CABIN_DATA.iter().find(|c| c.model == model)
    }
}
fn is_support(b: &BoxData) -> bool {
    b.name == "Boden"
        || b.name == "Fluegel_Boden"
        || b.name.starts_with("Veranda")
        || b.name.starts_with("Stufe")
        || b.name == "Kamin_Vorplatte"
}
fn in_rectangle(p: Vec2, bounds: [f32; 6]) -> bool {
    p.x >= bounds[0] - 0.001
        && p.x <= bounds[1] + 0.001
        && p.y >= bounds[4] - 0.001
        && p.y <= bounds[5] + 0.001
}
fn support_local(data: &CabinData, p: Vec2) -> Option<f32> {
    if data.model == homebase::MODEL {
        return homebase::support(p);
    }
    data.boxes
        .iter()
        .filter(|b| is_support(b) && in_rectangle(p, b.bounds))
        .map(|b| b.bounds[3])
        .reduce(f32::max)
}
// Body circle vs exact model-space rectangle. Rounded corners, not a fully
// padded rectangle; this preserves clear interior width at the real jambs.
fn circle_rect(p: Vec2, x0: f32, x1: f32, z0: f32, z1: f32, radius: f32) -> bool {
    let dx = (x0 - p.x).max(p.x - x1).max(0.);
    let dz = (z0 - p.y).max(p.y - z1).max(0.);
    dx * dx + dz * dz < radius * radius
}
// The preview has one fixed instance per building. Paired leaves share
// one bit, with a separate bit for the bedroom. Both model and collision
// sample the same pose, including when a GLB finishes loading late.
static CLOSED: AtomicU32 = AtomicU32::new(0);
fn door_bit(model: &str, door: &DoorData) -> u32 {
    let i = if model == GATE {
        BUILDINGS.len() + 1
    } else if door.name == "Schlafzimmertuer" {
        BUILDINGS.len()
    } else {
        BUILDINGS
            .iter()
            .position(|b| b.model == model)
            .expect("placed door")
    };
    1 << i
}
fn degrees(door: &DoorData, bit: u32) -> f32 {
    if CLOSED.load(Ordering::Relaxed) & bit == 0 {
        door.open_degrees
    } else {
        door.closed_degrees
    }
}
fn door_blocks_at(door: &DoorData, p: Vec2, foot: f32, angle: f32) -> bool {
    let h0 = door.hinge[1] + door.leaf[2];
    let h1 = door.hinge[1] + door.leaf[3];
    if h0 >= foot + BODY_HEIGHT || h1 <= foot + LOW_STEP {
        return false;
    }
    let local = p - Vec2::new(door.hinge[0], door.hinge[2]);
    let (sin, cos) = angle.to_radians().sin_cos();
    let q = Vec2::new(cos * local.x - sin * local.y, sin * local.x + cos * local.y);
    circle_rect(
        q,
        door.leaf[0],
        door.leaf[1],
        door.depth[0],
        door.depth[1],
        BODY_RADIUS,
    )
}
fn sweep_blocked(door: &DoorData, p: Vec2, foot: f32) -> bool {
    // At most a quarter of a body radius between successive leaf tips.
    let turn = door.open_degrees - door.closed_degrees;
    let radius = door.leaf[0].abs().max(door.leaf[1].abs());
    let samples = ((turn.to_radians().abs() * radius) / (BODY_RADIUS * 0.25))
        .ceil()
        .max(1.) as usize;
    (0..=samples).any(|i| {
        door_blocks_at(
            door,
            p,
            foot,
            door.closed_degrees + turn * i as f32 / samples as f32,
        )
    })
}

pub fn toggle_door(x: f32, z: f32) -> bool {
    let gates = SOLID_PROPS
        .get()
        .into_iter()
        .flatten()
        .filter(|b| b.model == GATE);
    for b in BUILDINGS.iter().chain(gates) {
        if !b.overlaps(x, z, BODY_HEIGHT) {
            continue;
        }
        let Some(data) = cabin_data(b.model) else {
            continue;
        };
        let p = b.local(x, z);
        let foot = support_local(data, p).unwrap_or(0.);
        for d in data.doors {
            let (s, c) = d.closed_degrees.to_radians().sin_cos();
            let center = Vec2::new(d.hinge[0], d.hinge[2])
                + Vec2::new(c, -s) * ((d.leaf[0] + d.leaf[1]) * 0.5);
            if p.distance_squared(center) > BODY_HEIGHT.powi(2) {
                continue;
            }
            let bit = door_bit(b.model, d);
            if data
                .doors
                .iter()
                .any(|other| door_bit(b.model, other) == bit && sweep_blocked(other, p, foot))
            {
                return false;
            }
            let was_closed = CLOSED.fetch_xor(bit, Ordering::Relaxed) & bit != 0;
            info!(
                "FOREST_DOOR model={} leaf={} open={}",
                b.model, d.name, was_closed
            );
            return true;
        }
    }
    false
}

fn blocked_local(data: &CabinData, p: Vec2) -> bool {
    if data.model == homebase::MODEL && homebase::blocked(p) {
        return true;
    }
    let foot = support_local(data, p).unwrap_or(0.);
    data.boxes.iter().any(|b| {
        let a = b.bounds;
        !is_support(b)
            && a[2] < foot + BODY_HEIGHT
            && a[3] > foot + LOW_STEP
            && circle_rect(p, a[0], a[1], a[4], a[5], BODY_RADIUS)
    }) || data.cylinders.iter().any(|c| {
        let [x, z, r, y0, y1] = c.bounds;
        y0 < foot + BODY_HEIGHT
            && y1 > foot + LOW_STEP
            && p.distance_squared(Vec2::new(x, z)) < (r + BODY_RADIUS).powi(2)
    }) || data
        .doors
        .iter()
        .any(|d| door_blocks_at(d, p, foot, degrees(d, door_bit(data.model, d))))
}

#[derive(Clone, Debug)]
struct PlacedCabin {
    building: Building,
    data: &'static CabinData,
    y: f32,
    // These are actual visible adaptors bridging terrain to the authored first
    // stair, not invisible collision ramps. Local x/z; absolute bottom/top y.
    approach: Vec<[f32; 6]>,
}
static PLACED_CABINS: OnceLock<Vec<PlacedCabin>> = OnceLock::new();

fn base_elevation(patch: &Patch, b: Building, data: &CabinData) -> f32 {
    let mut y = patch.height(b.x, b.z);
    // The stone base and inclined planks are one rigid original. Retain the
    // old anchor, bridging to the ramp toe with real steps if necessary.
    if data.model == homebase::MODEL {
        return y;
    }
    // Preserve the original placement first, then raise only where sampled
    // fixed-earth geometry would penetrate a walkable authored floor/step.
    for dx in [-0.70, 0., 0.70] {
        for dz in [-0.65, 0., 0.65] {
            let p = b.world(dx * b.xmax.abs().min(b.xmin.abs()), dz * 2.7);
            y = y.max(patch.height(p.x, p.y) - 0.18);
        }
    }
    for bx in data.boxes.iter().filter(|a| is_support(a)) {
        let a = bx.bounds;
        let nx = ((a[1] - a[0]) * 2.).ceil().max(1.) as usize;
        let nz = ((a[5] - a[4]) * 2.).ceil().max(1.) as usize;
        for ix in 0..=nx {
            for iz in 0..=nz {
                let p = b.world(
                    a[0] + (a[1] - a[0]) * ix as f32 / nx as f32,
                    a[4] + (a[5] - a[4]) * iz as f32 / nz as f32,
                );
                y = y.max(patch.height(p.x, p.y) - a[3] + 0.03);
            }
        }
    }
    y
}
fn entry_footprint(data: &CabinData) -> [f32; 6] {
    if data.model == homebase::MODEL {
        return homebase::ENTRY;
    }
    if let Some(step) = data.boxes.iter().find(|b| b.name == "Stufe") {
        return step.bounds;
    }
    let floor = data
        .boxes
        .iter()
        .find(|b| b.name == "Boden")
        .expect("authored ground floor")
        .bounds;
    // Both outbuildings have a low ground floor but no separately-modelled
    // entrance stair. Match the exact opening width rather than their entire façade.
    let half = if data.doors.len() == 2 { 1.38 } else { 0.56 };
    [-half, half, floor[2], floor[3], floor[4], floor[5]]
}
fn approach_steps(patch: &Patch, b: Building, data: &CabinData, y: f32) -> Vec<[f32; 6]> {
    let f = entry_footprint(data);
    let (x0, x1) = (f[0], f[1]);
    let center = (x0 + x1) * 0.5;
    let mut front = f[4];
    let mut current_top = y + f[3];
    let mut steps = Vec::new();
    for _ in 0..10 {
        let p = b.world(center, front - 0.085);
        // If the player can climb the authored step directly, no adaptor.
        if current_top - patch.height(p.x, p.y) <= 0.23 {
            break;
        }
        let top = current_top - 0.18;
        let new_front = front - 0.43;
        let mut bottom = f32::INFINITY;
        for x in [x0, center, x1] {
            for z in [new_front, (new_front + front) * 0.5, front] {
                let p = b.world(x, z);
                bottom = bottom.min(patch.height(p.x, p.y));
            }
        }
        // Each added step is buried enough across its actual support footprint.
        // Do not generate any unsupported floating collision surface.
        if top < bottom + 0.02 {
            break;
        }
        steps.push([
            x0,
            x1,
            (bottom - 0.06).min(top - 0.12),
            top,
            new_front,
            front,
        ]);
        front = new_front;
        current_top = top;
    }
    steps
}
fn place_cabin(patch: &Patch, b: Building, data: &'static CabinData) -> PlacedCabin {
    let y = base_elevation(patch, b, data);
    PlacedCabin {
        building: b,
        data,
        y,
        approach: approach_steps(patch, b, data, y),
    }
}
impl PlacedCabin {
    fn support_at(&self, p: Vec2) -> Option<f32> {
        let mut y = support_local(self.data, p).map(|h| self.y + h);
        for step in &self.approach {
            if in_rectangle(p, *step) {
                y = Some(y.map_or(step[3], |h| h.max(step[3])));
            }
        }
        y
    }
}
/// Exact ground-floor support sampled from the same world transform as GLB
/// rendering and real visible grade-bridging stair pieces. No high balcony or
/// model canopy can snap a walking player onto its roof.
pub fn support_height(x: f32, z: f32, terrain_y: f32) -> f32 {
    PLACED_CABINS.get().map_or(terrain_y, |cabins| {
        cabins
            .iter()
            .filter_map(|c| c.support_at(c.building.local(x, z)))
            .fold(terrain_y, f32::max)
    })
}
/// Native proof/interaction reference using actual authored local entrance
/// and interior navigation anchors. The outside endpoint is ahead of the
/// first visible approach stair and the interior target is just past the door.
pub fn cabin_route(model: &str) -> Option<(Vec2, Vec2)> {
    let c = PLACED_CABINS
        .get()?
        .iter()
        .find(|c| c.data.model == model)?;
    Some(route_endpoints(c))
}
fn route_endpoints(c: &PlacedCabin) -> (Vec2, Vec2) {
    let f = entry_footprint(c.data);
    let inside = c
        .data
        .targets
        .iter()
        .find(|(name, _)| matches!(*name, "hinter_Haustuer" | "Tenne" | "innen"))
        .map(|(_, xyz)| Vec2::new(xyz[0], xyz[2]))
        .unwrap_or(Vec2::ZERO);
    let front = c.approach.last().map_or(f[4], |a| a[4]);
    let x = (f[0] + f[1]) * 0.5;
    (
        c.building.world(x, front - 0.42),
        c.building.world(inside.x, inside.y),
    )
}

/// Horizontal walking collision: authored cabin walls, furniture, real open
/// rotating door leaves, the original homebase and solid outdoor props.
pub fn blocked(x: f32, z: f32) -> bool {
    BUILDINGS.iter().any(|b| {
        let p = b.local(x, z);
        let front = if b.model == homebase::MODEL {
            homebase::TOE - BODY_RADIUS
        } else {
            b.zmin - BODY_HEIGHT
        };
        p.x >= b.xmin - BODY_RADIUS
            && p.x <= b.xmax + BODY_RADIUS
            && p.y >= front - BODY_RADIUS
            && p.y <= b.zmax + BODY_RADIUS
            && cabin_data(b.model).is_some_and(|data| blocked_local(data, p))
    }) || SOLID_PROPS
        .get()
        .is_some_and(|props| props.iter().any(|b| solid_prop_blocks(b, x, z)))
        || BLOCKERS.get().is_some_and(|blocks| {
            blocks
                .iter()
                .any(|(p, r)| (*p - Vec2::new(x, z)).length_squared() < (r + BODY_RADIUS).powi(2))
        })
}

#[derive(Component)]
struct PreviewCabinArt {
    model: &'static str,
}
#[derive(Component)]
struct PreviewOpenDoor {
    leaf: &'static DoorData,
    bit: u32,
}
fn sync_door_poses(mut doors: Query<(&PreviewOpenDoor, &mut Transform)>) {
    for (door, mut tr) in &mut doors {
        let rotation = Quat::from_rotation_y(degrees(door.leaf, door.bit).to_radians());
        if tr.rotation != rotation {
            tr.rotation = rotation;
        }
    }
}
#[derive(Component)]
struct PreviewDoorsReady;
/// Native local preview doors start open, at exactly the angle from the final
/// authored animation metadata. The corresponding collision rotates by that
/// same angle. The source GLB and material remain untouched.
pub struct PreviewBuildingPlugin;
impl Plugin for PreviewBuildingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(nature_lod::NatureLodPlugin)
            .add_systems(Update, open_cabin_doors)
            .add_systems(
                PostUpdate,
                sync_door_poses.before(bevy::transform::TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                sync_canopy_ice_support
                    .after(bevy::transform::TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}
fn open_cabin_doors(
    mut commands: Commands,
    roots: Query<(Entity, &PreviewCabinArt), Without<PreviewDoorsReady>>,
    children: Query<&Children>,
    mut doors: Query<(&Name, &mut Transform), Without<PreviewOpenDoor>>,
    already: Query<&PreviewOpenDoor>,
) {
    for (root, art) in &roots {
        let Some(data) = cabin_data(art.model) else {
            continue;
        };
        let mut found = 0;
        for e in children.iter_descendants(root) {
            if already.get(e).is_ok() {
                found += 1;
                continue;
            }
            let Ok((name, mut tr)) = doors.get_mut(e) else {
                continue;
            };
            let Some(d) = data.doors.iter().find(|d| d.name == name.as_str()) else {
                continue;
            };
            if tr.translation.distance(Vec3::from_array(d.hinge)) > 0.005 {
                continue;
            }
            let bit = door_bit(data.model, d);
            tr.rotation = Quat::from_rotation_y(degrees(d, bit).to_radians());
            commands.entity(e).insert(PreviewOpenDoor { leaf: d, bit });
            found += 1;
            info!(
                "FOREST_CABIN_OPEN model={} door={} degrees={}",
                art.model,
                d.name,
                degrees(d, bit)
            );
        }
        if found == data.doors.len() {
            commands.entity(root).insert(PreviewDoorsReady);
        }
    }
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
fn model_root(assets: &AssetServer, path: String) -> WorldAssetRoot {
    if std::env::var_os("FOREST_PROOF").is_some() {
        static REPORTED: OnceLock<std::sync::Mutex<std::collections::BTreeSet<String>>> =
            OnceLock::new();
        if REPORTED
            .get_or_init(Default::default)
            .lock()
            .unwrap()
            .insert(path.clone())
        {
            println!("FOREST_MATERIAL_MODEL path={path}");
        }
    }
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}

fn authored(assets: &AssetServer, stem: &str, lod: usize, frost: bool) -> WorldAssetRoot {
    let prefix = if stem.starts_with("supply/") || stem.starts_with("robots/") {
        "forest/claude/infrastructure"
    } else {
        "forest/claude"
    };
    let suffix = if frost { "_frost" } else { "" };
    let path = format!("{prefix}/{stem}{suffix}_lod{lod}.glb");
    model_root(assets, path)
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
    let e = commands
        .spawn((
            Name::new(format!("Village {stem}")),
            authored(assets, stem, lod, false),
            tr,
            Visibility::Inherited,
        ))
        .id();
    if let Some(data) = cabin_data(stem) {
        commands
            .entity(e)
            .insert(PreviewCabinArt { model: data.model });
    }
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

// details.py::steg spans two metres along local Z. Use one chord of the
// projected water surface so both rope ends and the deck stay aligned.
fn dock_modules(x: f32, z: f32, water: f32, end_water: f32) -> [Transform; 3] {
    let anchor = Vec3::new(x, water + 0.12, z);
    let slope = (water - end_water).atan2(4.0);
    let rotation = Quat::from_rotation_z(slope) * Quat::from_rotation_y(FRAC_PI_2);
    [0., 2., 4.].map(|distance| {
        Transform::from_translation(anchor + rotation * (Vec3::NEG_Z * distance))
            .with_rotation(rotation)
    })
}

// Each module has only one pair of piles at its centre. Tie the four
// remaining rope ends to the existing village end posts. The centre of
// details.py::pf is 45 mm in front of its origin, under the rounded cap.
fn dock_posts(modules: &[Transform; 3]) -> [Transform; 4] {
    [(0, 1., -1.), (0, 1., 1.), (2, -1., -1.), (2, -1., 1.)].map(|(index, end, side)| {
        let module = modules[index];
        let p = module.transform_point(Vec3::new(side * 0.97, -0.12, end - 0.045));
        Transform::from_translation(p).with_rotation(module.rotation)
    })
}

fn next_random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 40) as f32) / (1u32 << 24) as f32
}

// Rooted woody trunk shell + nonsteppable buttress contacts measured directly
// from the approved original art/vegetation GLBs (all three LODs). Each
// ice entry is the measured base center XYZ and supported disk radius in m,
// including the small actual embed. Broadleaf contact exists only on LOD0;
// its lower-detail leaves are materially different. See tree-anchor CPU audit.
const TREES: &[(&str, f32, bool, &[[f32; 4]])] = &[
    (
        "conifers/pine_a",
        0.16,
        false,
        &[
            [1.575, 0.8992, -0.07, 0.039],
            [-0.525, 1.015, 1.295, 0.039],
            [-0.7, 0.8223, -1.015, 0.039],
        ],
    ),
    (
        "conifers/pine_b",
        0.24,
        false,
        &[
            [1.82, 3.015, 0.175, 0.039],
            [-0.945, 2.8688, 1.505, 0.039],
            [-0.735, 2.2373, -1.26, 0.039],
        ],
    ),
    (
        "conifers/pine_sparse",
        0.17,
        false,
        &[
            [1.085, 2.6629, 0.385, 0.039],
            [-0.63, 2.55, 0.665, 0.039],
            [-0.35, 2.4637, -1.015, 0.039],
        ],
    ),
    (
        "trees/birch_a",
        0.27,
        true,
        &[
            [0.84, 2.7595, 0., 0.03],
            [-0.735, 2.6445, 0.63, 0.039],
            [-1.085, 2.3053, -0.035, 0.039],
        ],
    ),
    (
        "trees/birch_b",
        0.41,
        true,
        &[
            [1.645, 3.3398, 0.525, 0.039],
            [-1.19, 3.1609, 1.015, 0.039],
            [0.28, 3.951, -1.68, 0.039],
        ],
    ),
    (
        "trees/broadleaf_canopy",
        0.53,
        true,
        &[
            [2.765, 2.9052, 0.455, 0.039],
            [-1.47, 2.7962, 1.61, 0.039],
            [-0.14, 3.379, -2.52, 0.039],
        ],
    ),
    ("trees/dead_tree", 0.44, false, &[]),
];

// This separate parent gate never writes the LocalIcicle anchor visibility:
// melting can hide the child permanently while LOD/view state changes.
#[derive(Component)]
struct CanopyIceSupport {
    lod0_only: bool,
}
fn sync_canopy_ice_support(
    trees: Query<&nature_lod::NaturePlant, With<nature_lod::SnowDerived>>,
    mut gates: Query<(&ChildOf, &CanopyIceSupport, &mut Visibility)>,
) {
    for (parent, support, mut visibility) in &mut gates {
        let supported = trees
            .get(parent.parent())
            .is_ok_and(|tree| !support.lod0_only || tree.active.0 == 0);
        let next = if supported {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
    }
}

// Each measured radius/height is a conservative bound from the approved
// original LOD0 mesh; the cozy models stay inside it. All LODs share the root frame. The arrays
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

#[path = "global_masonry.rs"]
mod global_masonry;
use global_masonry::{step_mesh as foundation_mesh, stone as foundation_material};

/// Actual habitat anchors for the earth material. No second placement pass.
pub struct GroundCover {
    pub trees: Vec<Vec2>,
    pub moss: Vec<Vec2>,
}

// Native LOD1 seated helper faces -Z. These are local contact points on
// the original boots, trouser seat and LOD0 bench, not collision extents.
fn service_seat(patch: &Patch, x: f32, z: f32, yaw: f32) -> (f32, Transform) {
    let rotate = Quat::from_rotation_y(yaw);
    let at = |side, back| Vec2::new(x, z) + (rotate * Vec3::new(side, 0., back)).xz();
    let seat = at(0., 0.17);
    let sole_y = [-0.125, 0.125]
        .map(|side| {
            let p = at(side, -0.38);
            patch.height(p.x, p.y)
        })
        .into_iter()
        .fold(f32::NEG_INFINITY, f32::max);
    let pelvis = sole_y + 0.583;
    // Front board top starts at local z = -0.222, hence -0.052 in
    // helper space. Both trouser legs reach y = -0.18923 there.
    let bench_y = pelvis - 0.18923 - 0.465;
    (pelvis, yaw_transform(seat.x, bench_y, seat.y, yaw, 1.))
}

pub fn spawn_layout(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    patch: &Patch,
) -> GroundCover {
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
    let pier_mat = materials.add(foundation_material(assets));
    let mut placed_cabins = Vec::new();
    for (i, b) in BUILDINGS.iter().copied().enumerate() {
        let placement = cabin_data(b.model).map(|data| place_cabin(patch, b, data));
        let y = placement
            .as_ref()
            .map_or_else(|| patch.height(b.x, b.z), |c| c.y);
        if let Some(c) = placement {
            for [x0, x1, y0, y1, z0, z1] in c.approach.iter().copied() {
                let p = b.world((x0 + x1) * 0.5, (z0 + z1) * 0.5);
                commands.spawn((
                    Name::new("Terraced cabin approach step"),
                    Mesh3d(meshes.add(foundation_mesh(
                        Vec3::new(x1 - x0, y1 - y0, z1 - z0),
                        Vec3::new(x0 + x1, y0 + y1, z0 + z1) * 0.5,
                    ))),
                    MeshMaterial3d(pier_mat.clone()),
                    Transform::from_xyz(p.x, (y0 + y1) * 0.5, p.y)
                        .with_rotation(Quat::from_rotation_y(b.yaw)),
                    Visibility::Inherited,
                ));
                habitat_decor.push((p, Vec2::new((x1 - x0) * 0.5, (z1 - z0) * 0.5).length()));
            }
            info!(
                "FOREST_CABIN_PLACED model={} y={:.3} approach_steps={}",
                b.model,
                y,
                c.approach.len()
            );
            placed_cabins.push(c);
        }
        let tr = yaw_transform(b.x, y, b.z, b.yaw, 1.);
        if i == 0 {
            commands.spawn((
                Name::new("Original Claude Homebase"),
                PreviewCabinArt { model: b.model },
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
                            Mesh3d(meshes.add(foundation_mesh(
                                Vec3::new(0.56, gap + 0.18, 0.56),
                                Vec3::new(p.x, ground + (gap - 0.18) * 0.5, p.y),
                            ))),
                            MeshMaterial3d(pier_mat.clone()),
                            Transform::from_xyz(p.x, ground + (gap - 0.18) * 0.5, p.y)
                                .with_rotation(Quat::from_rotation_y(b.yaw)),
                        ));
                    }
                }
            }
        }
    }

    info!(
        "FOREST_CABIN_COLLISION cabins={} boxes={} cylinders={} doors={} approach_steps={}",
        placed_cabins.len(),
        placed_cabins
            .iter()
            .map(|c| c.data.boxes.len())
            .sum::<usize>(),
        placed_cabins
            .iter()
            .map(|c| c.data.cylinders.len())
            .sum::<usize>(),
        placed_cabins
            .iter()
            .map(|c| c.data.doors.len())
            .sum::<usize>(),
        placed_cabins
            .iter()
            .map(|c| c.approach.len())
            .sum::<usize>()
    );
    let _ = PLACED_CABINS.set(placed_cabins);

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
        let y = if stem == "robots/helper" {
            let (y, seat) = service_seat(patch, x, z, yaw);
            // Reuse the already loaded village bench. The service layout is
            // visual only and keeps its existing footprint and terrain anchor.
            spawn_pair(
                commands,
                assets,
                "villages/details/bank",
                0,
                seat.translation.x,
                seat.translation.z,
                seat,
            );
            y
        } else {
            patch.height(x, z)
        };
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
    let mut solid_props = Vec::new();
    let mut spacing_only = Vec::new();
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
        if let Some(prop) = solid_prop(name, x, z, yaw) {
            solid_props.push(prop);
            if radius > 0. {
                spacing_only.push(blocks.len());
            }
        }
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
            let end_water = patch.water_height(x - 4., z).unwrap_or(w);
            let modules = dock_modules(x, z, w, end_water);
            for tr in modules {
                let p = tr.translation.xz();
                spawn_pair(commands, assets, "villages/details/steg", 0, p.x, p.y, tr);
                habitat_decor.push((p, 1.25));
                dock_count += 1;
            }
            for tr in dock_posts(&modules) {
                let p = tr.translation.xz();
                spawn_pair(
                    commands,
                    assets,
                    "villages/details/zaun_pfosten",
                    0,
                    p.x,
                    p.y,
                    tr,
                );
                habitat_decor.push((p, 0.15));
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
            let (stem, r, lod0_only, anchors) = TREES[idx];
            let scale = 0.90 + next_random(&mut random) * 0.60;
            let yaw = next_random(&mut random) * TAU;
            let near = (Vec2::new(x, z + 27.)).length() < 83. || edge < 12.;
            let tr = yaw_transform(x, patch.height(x, z) - 0.025, z, yaw, scale);
            let name = format!("Woodland {stem} (cozy nature)");
            let e = nature_lod::spawn(commands, assets, name, stem, true, tr);
            // Retain the existing icicle-length random draws. Measured trunk
            // clearance can change which subsequent nearby sites fit.
            if near && edge < 16. && !anchors.is_empty() {
                // The selected original GLB must be loaded and supported at
                // its active detail level before the attached ice can render.
                let ice_support = commands
                    .spawn((
                        Name::new("Canopy ice geometry support"),
                        CanopyIceSupport { lod0_only },
                        Transform::IDENTITY,
                        Visibility::Hidden,
                        ChildOf(e),
                    ))
                    .id();
                for a in anchors {
                    let length = 0.22 + next_random(&mut random) * 0.23;
                    let anchor = commands
                        .spawn((
                            Name::new("Canopy icicle anchor"),
                            Transform::from_xyz(a[0], a[1], a[2]),
                            Visibility::Inherited,
                            ChildOf(ice_support),
                        ))
                        .id();
                    commands.spawn((
                        Name::new("Canopy icicle"),
                        Mesh3d(ice_mesh.clone()),
                        MeshMaterial3d(ice_mat.clone()),
                        Transform::from_xyz(0., -length * 0.5, 0.)
                            .with_rotation(Quat::from_rotation_x(PI))
                            .with_scale(Vec3::new(a[3] / 0.060, length, a[3] / 0.060)),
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
        nature_lod::spawn(
            commands,
            assets,
            format!("Understory {} (cozy nature)", species.stem),
            species.stem,
            false,
            yaw_transform(p.x, patch.height(p.x, p.y) - 0.005, p.y, yaw, scale),
        );
        if species.habitat == Habitat::Grass {
            max_grass = max_grass.max(species.height * scale);
            grass_noncolliding += 1;
        }
        // Ground-space LOD0 short-axis radii, scaled just like the GLB.
        // Clusters, soft vegetation and stones below step height stay clear.
        let rock = match species.stem {
            "rocks-deadwood/stone_a" => 0.49,
            "rocks-deadwood/stone_b" => 0.59,
            "rocks-deadwood/stone_tall" => 0.46,
            "rocks-deadwood/basalt_spire" => 0.63,
            "rocks-deadwood/mossy_glacial_boulder" => 0.81,
            _ => continue,
        };
        if species.height * scale > LOW_STEP {
            blocks.push((p, rock * scale));
        }
    }
    info!(
        "FOREST_HABITAT grass={} shore={} moss={} flowers={} shrubs={} grove={} fungi={} rocks={} deadwood={} max_grass_m={:.3} grass_noncolliding={} shore_asserts={} road_asserts={}",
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
    for i in spacing_only.into_iter().rev() {
        blocks.swap_remove(i);
    }
    let _ = SOLID_PROPS.set(solid_props);
    let _ = BLOCKERS.set(blocks);
    info!(
        "FOREST_LAYOUT_SPAWNED buildings={} village_details={} shoreline_props={} trees={} understory={}",
        BUILDINGS.len(),
        detail_count,
        dock_count,
        trees,
        under
    );
    GroundCover {
        trees: tree_sites,
        moss: plants
            .iter()
            .filter(|s| s.species.habitat == Habitat::Moss)
            .map(|s| s.p)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_homebase_toe_through_front_doors_and_back() {
        let patch = crate::Patch::new(crate::default_up());
        let b = BUILDINGS[0];
        let c = place_cabin(&patch, b, cabin_data(b.model).unwrap());
        let (outside, inside) = route_endpoints(&c);
        let steps = (inside.distance(outside) / 0.10).ceil() as usize;
        let mut previous = patch.height(outside.x, outside.y);
        for i in (0..=steps).chain((0..steps).rev()) {
            let w = outside.lerp(inside, i as f32 / steps as f32);
            let p = b.local(w.x, w.y);
            let y = c
                .support_at(p)
                .unwrap_or(f32::NEG_INFINITY)
                .max(patch.height(w.x, w.y));
            assert!(patch.water_height(w.x, w.y).is_none());
            assert!(!blocked(w.x, w.y), "homebase obstruction at {w:?}");
            assert!(
                (y - previous).abs() <= 0.28,
                "step at {w:?} from {previous} to {y}"
            );
            previous = y;
        }
    }

    #[test]
    fn original_hinges_block_closed_open_and_swept_positions() {
        for (model, entry, safe) in [
            (homebase::MODEL, Vec2::new(0., -5.20), Vec2::new(0., -6.1)),
            (
                "villages/haeuser/huette_foerster",
                Vec2::new(-0.95, -2.255),
                Vec2::new(-0.95, -3.35),
            ),
            (GATE, Vec2::new(0., -0.02), Vec2::new(0., -0.9)),
        ] {
            let data = cabin_data(model).unwrap();
            let foot = support_local(data, entry).unwrap_or(0.);
            let d = &data.doors[0];
            assert!(door_blocks_at(d, entry, foot, d.closed_degrees));
            assert!(!door_blocks_at(d, entry, foot, d.open_degrees));
            assert!(sweep_blocked(d, entry, foot));
            assert!(!sweep_blocked(d, safe, foot));
            let (s, c) = d.open_degrees.to_radians().sin_cos();
            let edge = Vec2::new(d.hinge[0], d.hinge[2]) + Vec2::new(c, -s) * d.leaf[1];
            assert!(door_blocks_at(d, edge, foot, d.open_degrees));
        }
    }

    #[test]
    fn rotated_bench_corners_and_gate_posts() {
        let bench = solid_prop("bank", 1., 2., FRAC_PI_2).unwrap();
        assert!(solid_prop_blocks(&bench, 1., 1.14));
        assert!(!solid_prop_blocks(&bench, 1.68, 2.));
        let gate = solid_prop("gartentor", 0., 0., FRAC_PI_2).unwrap();
        assert!(!solid_prop_blocks(&gate, 0., 0.));
        assert!(solid_prop_blocks(&gate, 0., 0.78));
    }

    #[test]
    fn dock_ropes_and_deck_meet_on_projected_water() {
        let modules = dock_modules(-41., -60., 1., 0.915);
        assert_eq!(modules[0].translation, Vec3::new(-41., 1.12, -60.));
        assert!(
            modules[2]
                .translation
                .distance(Vec3::new(-45., 1.035, -60.))
                < 0.001
        );
        for pair in modules.windows(2) {
            for side in [-1., 1.] {
                for (x, y) in [(0.97, 0.78), (0.90, 0.30)] {
                    let a = pair[0].transform_point(Vec3::new(side * x, y, -1.));
                    let b = pair[1].transform_point(Vec3::new(side * x, y, 1.));
                    assert!(a.distance(b) < 1e-5);
                }
                // Each end plank is inset by 12 mm, matching the internal joints.
                let a = pair[0].transform_point(Vec3::new(side * 0.8, 0.30, -0.988));
                let b = pair[1].transform_point(Vec3::new(side * 0.8, 0.30, 0.988));
                assert!(((b - a).dot(pair[0].rotation * Vec3::NEG_Z) - 0.024).abs() < 1e-5);
            }
        }
        for (i, post) in dock_posts(&modules).iter().enumerate() {
            let (module, end) = if i < 2 {
                (modules[0], 1.)
            } else {
                (modules[2], -1.)
            };
            let side = if i % 2 == 0 { -1. } else { 1. };
            let knot = module.transform_point(Vec3::new(side * 0.97, 0.78, end));
            let tie = post.transform_point(Vec3::new(0., 0.90, 0.045));
            assert!(knot.distance(tie) < 1e-5);
        }
    }

    #[test]
    fn parked_helper_sits_on_bench_clear_of_backrest() {
        let patch = Patch::new(crate::default_up());
        let (y, seat) = service_seat(&patch, -27.7, 8., -0.5);
        let local = seat.rotation.inverse() * (Vec3::new(-27.7, y, 8.) - seat.translation);
        assert!((local.y - 0.18923 - 0.465).abs() < 1e-5);
        assert!(local.z.abs() < 0.243);
        assert!(local.z + 0.344 < 0.20);
        assert!(local.z - 0.30 < -0.243);
    }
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
        assert!(blocked(BUILDINGS[0].x, BUILDINGS[0].z - 1.25)); // globe
        assert!(!blocked(-20., 14.7)); // behind the main doors
        for b in &BUILDINGS[1..] {
            let c = cabin_data(b.model).unwrap();
            let wall = c
                .boxes
                .iter()
                .find(|x| x.name.starts_with("Wand_"))
                .unwrap()
                .bounds;
            let w = b.world((wall[0] + wall[1]) * 0.5, (wall[4] + wall[5]) * 0.5);
            assert!(blocked(w.x, w.y), "wall not blocked {}", b.model);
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
    fn authored_cabin_entries_and_ground_floor_support_seed42() {
        let patch = crate::Patch::new(crate::default_up());
        let mut routes = 0;
        let mut steps = 0;
        for b in BUILDINGS.iter().skip(1).copied() {
            let data = cabin_data(b.model).unwrap();
            let c = place_cabin(&patch, b, data);
            let (outside, inside) = route_endpoints(&c);
            let a = b.local(outside.x, outside.y);
            let goal = b.local(inside.x, inside.y);
            let ground_floor = data
                .boxes
                .iter()
                .find(|bx| bx.name == "Boden")
                .unwrap()
                .bounds;
            assert_eq!(support_local(data, Vec2::ZERO), Some(ground_floor[3]));
            assert!(c.support_at(Vec2::ZERO).unwrap() >= patch.height(b.x, b.z));
            let wall = data
                .boxes
                .iter()
                .find(|bx| bx.name.starts_with("Wand_"))
                .unwrap()
                .bounds;
            assert!(blocked_local(
                data,
                Vec2::new((wall[0] + wall[1]) * 0.5, (wall[4] + wall[5]) * 0.5)
            ));
            assert!(
                !blocked_local(data, goal),
                "interior anchor blocked: {} {:?}",
                b.model,
                goal
            );
            // Prove open leaves still collide at their true rotated midpoint;
            // no disappearing door or collision through an otherwise solid panel.
            for d in data.doors {
                let a = d.open_degrees.to_radians();
                let x = (d.leaf[0] + d.leaf[1]) * 0.5;
                let z = (d.depth[0] + d.depth[1]) * 0.5;
                let p = Vec2::new(
                    d.hinge[0] + a.cos() * x + a.sin() * z,
                    d.hinge[2] - a.sin() * x + a.cos() * z,
                );
                assert!(
                    door_blocks_at(d, p, 0.12, d.open_degrees),
                    "open leaf {} {}",
                    b.model,
                    d.name
                );
            }
            // Small 0.10m CPU flood-fill on the actual local positions and earth
            // height. The path must traverse the real entrance without walls,
            // above-grade levitation, steep jumps, or crossing the lake.
            let key = |p: Vec2| ((p.x * 10.).round() as i32, (p.y * 10.).round() as i32);
            let coord = |(x, z): (i32, i32)| Vec2::new(x as f32 * 0.1, z as f32 * 0.1);
            let feet = |p: Vec2| {
                let w = b.world(p.x, p.y);
                c.support_at(p)
                    .map_or_else(|| patch.height(w.x, w.y), |y| y.max(patch.height(w.x, w.y)))
            };
            let start = key(a);
            let goal_key = key(goal);
            let mut queue = std::collections::VecDeque::from([start]);
            let mut seen = std::collections::HashSet::from([start]);
            let mut reached = false;
            while let Some(k) = queue.pop_front() {
                if k == goal_key {
                    reached = true;
                    break;
                }
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = (k.0 + dx, k.1 + dz);
                    if seen.contains(&n) {
                        continue;
                    }
                    let p = coord(n);
                    if p.x.abs() > 7. || p.y < -10. || p.y > 6. || blocked_local(data, p) {
                        continue;
                    }
                    let w = b.world(p.x, p.y);
                    if patch.water_height(w.x, w.y).is_some()
                        || (feet(p) - feet(coord(k))).abs() > 0.28
                    {
                        continue;
                    }
                    seen.insert(n);
                    queue.push_back(n);
                }
            }
            assert!(
                reached,
                "authored cabin entrance inaccessible {} start={:?} goal={:?} visited={}",
                b.model,
                a,
                goal,
                seen.len()
            );
            for step in &c.approach {
                assert!(step[3] > step[2]);
                let p = Vec2::new((step[0] + step[1]) * 0.5, (step[4] + step[5]) * 0.5);
                assert_eq!(c.support_at(p).unwrap().to_bits(), step[3].to_bits());
                let w = b.world(p.x, p.y);
                assert!(
                    BUILDINGS
                        .iter()
                        .filter(|other| other.model != b.model)
                        .all(|other| !other.overlaps(w.x, w.y, 0.05))
                );
            }
            steps += c.approach.len();
            routes += 1;
            println!(
                "FOREST_CABIN_ROUTE model={} route=true approach_steps={} visited={}",
                b.model,
                c.approach.len(),
                seen.len()
            );
        }
        assert_eq!(routes, CABIN_DATA.len());
        println!("FOREST_CABIN_ROUTES_OK routes={routes} steps={steps}");
    }

    #[test]
    fn masonry_uvs_are_metric_on_steps_and_piers() {
        use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3};
        for size in [Vec3::new(0.56, 1.23, 0.56), Vec3::new(2., 0.14, 0.34)] {
            let mesh = foundation_mesh(size, Vec3::new(3., 1., -8.));
            assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
            let Some(Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!()
            };
            let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
                panic!()
            };
            for tri in mesh
                .indices()
                .unwrap()
                .iter()
                .collect::<Vec<_>>()
                .chunks_exact(3)
            {
                for i in 0..3 {
                    let (a, b) = (tri[i], tri[(i + 1) % 3]);
                    let metres = Vec3::from(p[a]).distance(Vec3::from(p[b]));
                    let period = Vec2::from(uv[a]).distance(Vec2::from(uv[b]));
                    assert!((metres - 1.5 * period).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn positive_roads_and_meandering_corridors() {
        assert!(path_distance(-100., 100.) > path_width(-100., 100.));
        assert!(path_width(0., 20.) > path_width(-25., -58.));
    }
}
