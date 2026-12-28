//! E247 isolated native micro-snow visual fixture. Actual ForestSurfaceV1
//! terrain and balance, actual canonical FrostSurface receipts, exact opaque
//! contour helper. This is intentionally NOT the full playable game or Koop.
//! Requires FOREST_MICRO_PROOF: never opens a window accidentally.
#![allow(dead_code)]
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_micro_contour.rs"]
mod preview_micro_contour;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;

use bevy::{
    app::AppExit,
    asset::{AssetPlugin, RenderAssetUsages},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    math::{DVec2, DVec3},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PresentMode,
};
use preview_economy::ForestEconomy;
use preview_micro_contour::{
    ContourChart, ContourCorner, ContourError, ContourMesh, ContourSupport, build_micro_contour,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use terrain::{ForestTerrain, WaterKind};
use thaw::{FINE_FACE_RESOLUTION, FrostCell, FrostSurface, FrostTileSnapshot};

const RADIUS: f64 = 2000.;
const DEPTH: f32 = 0.15;
const MIN: DVec2 = DVec2::new(-0.5, -0.5);
const SHIFT: f64 = 0.060;
const SHOTS: [&str; 7] = [
    "01-flat-before.png",
    "02-flat-after.png",
    "03-flat-overlap.png",
    "04-slope-before.png",
    "05-slope-partial.png",
    "06-slope-after.png",
    "07-flat-return.png",
];

struct Site {
    label: &'static str,
    chart: ContourChart,
    elevation: f64,
    slope: f64,
    support: ContourSupport,
    earth_hash: u64,
    camera: Transform,
}
fn ray(chart: ContourChart, p: DVec2) -> DVec3 {
    (chart.up * chart.radius + chart.east * p.x + chart.south * p.y).normalize()
}
fn local_normal(chart: ContourChart, n: DVec3) -> Vec3 {
    Vec3::new(
        n.dot(chart.east) as f32,
        n.dot(chart.up) as f32,
        n.dot(chart.south) as f32,
    )
    .normalize()
}
fn candidate(terrain: &ForestTerrain, label: &'static str, up: DVec3) -> Option<Site> {
    let s = terrain.sample(up)?;
    let slope = s.slope_radians().to_degrees();
    if s.water != WaterKind::Dry
        || (label == "flat" && slope > 2.)
        || (label == "slope" && !(6.0..=18.).contains(&slope))
    {
        return None;
    }
    // Stay comfortably within one canonical cube chart. The independent
    // helper's actual cube-seam tests are separate from this visual fixture.
    let a = up.abs().to_array();
    let mut a = a;
    a.sort_by(|x, y| x.total_cmp(y));
    if a[2] - a[1] < 0.15 {
        return None;
    }
    let east = if up.cross(DVec3::Z).length_squared() < 0.0001 {
        up.cross(DVec3::Y).normalize()
    } else {
        up.cross(DVec3::Z).normalize()
    };
    let south = east.cross(up).normalize();
    let chart = ContourChart {
        up,
        east,
        south,
        radius: RADIUS,
    };
    let elevation = s.ground_position().dot(up);
    let mut corners = Vec::new();
    for p in [MIN, MIN + DVec2::X, MIN + DVec2::Y, MIN + DVec2::ONE] {
        let g = terrain.sample(ray(chart, p))?;
        if g.water != WaterKind::Dry {
            return None;
        }
        let base = Vec3::new(
            p.x as f32,
            (g.ground_position().dot(up) - elevation) as f32,
            p.y as f32,
        );
        let normal = local_normal(chart, g.normal);
        corners.push(ContourCorner {
            base,
            normal,
            colour: Vec4::ONE,
            coarse_top: base + normal * DEPTH,
        });
    }
    let support = ContourSupport {
        min: MIN,
        side: 1.,
        corners: corners.try_into().ok()?,
        coarse_edges: [true; 4],
        nominal_depth: DEPTH,
    };
    let (base, normal) = support_at(&support, DVec2::ZERO);
    let back = (Vec3::Z - normal * normal.dot(Vec3::Z)).normalize();
    // A real perspective camera inside the original crouched Atem reach,
    // almost orthogonal to the support so the 11cm hole is visible.
    let camera = Transform::from_translation(base + normal * 0.42 + back * 0.08)
        .looking_at(base + normal * 0.07, back);
    let earth_hash = earth_hash(&support);
    Some(Site {
        label,
        chart,
        elevation,
        slope,
        support,
        earth_hash,
        camera,
    })
}
fn find_sites(terrain: &ForestTerrain) -> [Site; 2] {
    let mut flat = None;
    let mut slope = None;
    for i in 0..4096 {
        let y = 1. - 2. * (i as f64 + 0.5) / 4096.;
        let phi = i as f64 * 2.399963229728653;
        let r = (1. - y * y).sqrt();
        let d = DVec3::new(r * phi.cos(), y, r * phi.sin());
        if flat.is_none() {
            flat = candidate(terrain, "flat", d);
        }
        if slope.is_none() && flat.as_ref().is_none_or(|f| f.chart.up.distance(d) > 0.1) {
            slope = candidate(terrain, "slope", d);
        }
        if flat.is_some() && slope.is_some() {
            break;
        }
    }
    [
        flat.expect("actual dry flat terrain sample"),
        slope.expect("actual dry sloped terrain sample"),
    ]
}
fn support_at(s: &ContourSupport, p: DVec2) -> (Vec3, Vec3) {
    let q = ((p - s.min) / s.side).clamp(DVec2::ZERO, DVec2::ONE);
    let (u, v) = (q.x as f32, q.y as f32);
    let w = if u + v <= 1. {
        [1. - u - v, u, v, 0.]
    } else {
        [0., 1. - v, 1. - u, u + v - 1.]
    };
    let base = s
        .corners
        .iter()
        .zip(w)
        .map(|(c, w)| c.base * w)
        .sum::<Vec3>();
    let normal = s
        .corners
        .iter()
        .zip(w)
        .map(|(c, w)| c.normal * w)
        .sum::<Vec3>()
        .normalize();
    (base, normal)
}
fn earth_hash(s: &ContourSupport) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for c in s.corners {
        for v in c.base.to_array().into_iter().chain(c.normal.to_array()) {
            for b in v.to_bits().to_le_bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}
fn validate_earth(terrain: &ForestTerrain, site: &Site) -> bool {
    candidate(terrain, site.label, site.chart.up).is_some_and(|s| {
        s.earth_hash == site.earth_hash
            && s.earth_hash == earth_hash(&site.support)
            && s.elevation.to_bits() == site.elevation.to_bits()
            && s.camera == site.camera
    })
}
// Fixture counterpart of the production bevel in preview_ground.rs (8a46465a).
// Replicate the same 15cm smooth distance field and 4.5cm adaptive top-edge
// subdivision on this isolated actual-seed patch. No production game adapter
// is claimed here; the native fixture proves geometry/receipt invariants while
// the playable entry point remains a separate visual acceptance gate.
const BEVEL_WIDTH: f32 = DEPTH;
const BEVEL_MAX_EDGE: f32 = 0.045;
struct BevelCell {
    quad: [Vec2; 4],
    depth: f32,
}
#[derive(Default)]
struct BevelField {
    cells: Vec<BevelCell>,
    bins: BTreeMap<(i32, i32), Vec<usize>>,
}
fn bevel_bin(p: Vec2) -> (i32, i32) {
    let q = (p / BEVEL_WIDTH).floor().as_ivec2();
    (q.x, q.y)
}
fn quad_distance(p: Vec2, q: &[Vec2; 4]) -> f32 {
    let mut positive = true;
    let mut negative = true;
    let mut distance = f32::INFINITY;
    for i in 0..4 {
        let a = q[i];
        let d = q[(i + 1) % 4] - a;
        let side = d.perp_dot(p - a);
        positive &= side >= -1e-8;
        negative &= side <= 1e-8;
        let t = ((p - a).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
        distance = distance.min(p.distance(a + d * t));
    }
    if positive || negative { 0. } else { distance }
}
impl BevelField {
    fn new(mask: &FrostSurface, chart: ContourChart, shown: &BTreeMap<FrostCell, u8>) -> Self {
        let mut result = Self::default();
        let n = mask.face_resolution();
        let uv = |x: u32| -1. + 2. * x as f64 / n as f64;
        for (&id, &depth) in shown {
            if depth == 255 {
                continue;
            }
            // Exactly as the production field, only a low cell with a boundary
            // (including chart edges) influences a bevel outside its own top.
            let interior = id.x > 0
                && id.y > 0
                && id.x + 1 < n
                && id.y + 1 < n
                && [
                    (id.x - 1, id.y),
                    (id.x + 1, id.y),
                    (id.x, id.y - 1),
                    (id.x, id.y + 1),
                ]
                .into_iter()
                .all(|(x, y)| {
                    shown.get(&FrostCell {
                        face: id.face,
                        x,
                        y,
                    }) == Some(&depth)
                });
            if interior {
                continue;
            }
            let quad = [
                (id.x, id.y),
                (id.x + 1, id.y),
                (id.x + 1, id.y + 1),
                (id.x, id.y + 1),
            ]
            .map(|(x, y)| {
                let d = id.face.direction(uv(x), uv(y));
                let f = chart.radius / d.dot(chart.up);
                Vec2::new(
                    (d.dot(chart.east) * f) as f32,
                    (d.dot(chart.south) * f) as f32,
                )
            });
            let lo = quad
                .iter()
                .fold(Vec2::splat(f32::INFINITY), |a, &p| a.min(p))
                - Vec2::splat(BEVEL_WIDTH);
            let hi = quad
                .iter()
                .fold(Vec2::splat(f32::NEG_INFINITY), |a, &p| a.max(p))
                + Vec2::splat(BEVEL_WIDTH);
            let (x0, y0) = bevel_bin(lo);
            let (x1, y1) = bevel_bin(hi);
            let i = result.cells.len();
            result.cells.push(BevelCell {
                quad,
                depth: depth as f32 / 255.,
            });
            for y in y0..=y1 {
                for x in x0..=x1 {
                    result.bins.entry((x, y)).or_default().push(i);
                }
            }
        }
        result
    }
    fn influenced(&self, points: [Vec2; 3]) -> bool {
        let lo = points
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |a, &p| a.min(p));
        let hi = points
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |a, &p| a.max(p));
        let (x0, y0) = bevel_bin(lo);
        let (x1, y1) = bevel_bin(hi);
        (y0..=y1).any(|y| (x0..=x1).any(|x| self.bins.contains_key(&(x, y))))
    }
    fn height(&self, p: Vec2, nominal: f32) -> f32 {
        let mut height = nominal;
        for &i in self.bins.get(&bevel_bin(p)).into_iter().flatten() {
            let c = &self.cells[i];
            if c.depth >= height {
                continue;
            }
            let d = quad_distance(p, &c.quad);
            let t = (d / BEVEL_WIDTH).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            height = height.min(c.depth + (1. - c.depth) * t);
        }
        height
    }
}
fn support_weights(s: &ContourSupport, p: Vec2) -> [f32; 4] {
    let q = ((p - s.min.as_vec2()) / s.side as f32).clamp(Vec2::ZERO, Vec2::ONE);
    if q.x + q.y <= 1. {
        [1. - q.x - q.y, q.x, q.y, 0.]
    } else {
        [0., 1. - q.y, 1. - q.x, q.x + q.y - 1.]
    }
}
fn legacy_bevel_contour(
    mask: &FrostSurface,
    site: &Site,
    shown: &BTreeMap<FrostCell, u8>,
    geometry: ContourMesh,
) -> ContourMesh {
    if geometry.indices.is_empty() {
        return geometry;
    }
    let field = BevelField::new(mask, site.chart, shown);
    let mut out = ContourMesh {
        clear_planar_m2: geometry.clear_planar_m2,
        covered_planar_m2: geometry.covered_planar_m2,
        scanned_cells: geometry.scanned_cells,
        rectangles: geometry.rectangles,
        ..Default::default()
    };
    let s = &site.support;
    let min = s.min.as_vec2();
    let side = s.side as f32;
    let xy = |i: u32| Vec2::from_array(geometry.uv[i as usize]) * 4.;
    let surface_normal = |p: Vec2| support_at(s, p.as_dvec2()).1;
    let coarse_edge = |p: Vec2| {
        let q = p - min;
        (s.coarse_edges[0] && q.x.abs() < 1e-5)
            || (s.coarse_edges[1] && (q.x - side).abs() < 1e-5)
            || (s.coarse_edges[2] && q.y.abs() < 1e-5)
            || (s.coarse_edges[3] && (q.y - side).abs() < 1e-5)
    };
    let mut emit = |points: [Vec2; 3], depth: f32| {
        // Exact clip/subdivide coordinates may collapse below float precision.
        // A zero-area top never renders; do not emit its degenerate vertices.
        let pp = points.map(|p| p.as_dvec2());
        if (pp[1] - pp[0]).perp_dot(pp[2] - pp[0]).abs() * 0.5 <= 1e-12 {
            return;
        }
        assert!(out.positions.len() <= 262_141, "bounded bevel work");
        let first = out.positions.len() as u32;
        let mut xyz = [Vec3::ZERO; 3];
        let mut base_normals = [Vec3::ZERO; 3];
        for (i, p) in points.into_iter().enumerate() {
            let w = support_weights(s, p);
            let (base, normal) = support_at(s, p.as_dvec2());
            base_normals[i] = normal;
            let pos = if coarse_edge(p) {
                s.corners.iter().zip(w).map(|(c, w)| c.coarse_top * w).sum()
            } else {
                base + normal * (DEPTH * field.height(p, depth))
            };
            xyz[i] = pos;
            out.positions.push(pos.to_array());
            out.colours.push(
                s.corners
                    .iter()
                    .zip(w)
                    .map(|(c, w)| c.colour * w)
                    .sum::<Vec4>()
                    .to_array(),
            );
            out.uv.push((p * 0.25).to_array());
        }
        let face = (xyz[1] - xyz[0]).cross(xyz[2] - xyz[0]).normalize_or_zero();
        for n in base_normals {
            out.normals.push((n + face).normalize_or_zero().to_array());
        }
        out.indices.extend([first, first + 1, first + 2]);
    };
    for tri in geometry.indices.chunks_exact(3) {
        let ps = [xy(tri[0]), xy(tri[1]), xy(tri[2])];
        // Never render the helper's vertical walls; only its exact certified
        // still-covered top polygons survive. The underlying earth is fixed.
        if tri.iter().any(|&i| {
            Vec3::from_array(geometry.normals[i as usize]).dot(surface_normal(xy(i))) < 0.7
        }) {
            continue;
        }
        let center = (ps[0] + ps[1] + ps[2]) / 3.;
        let id = mask.cell_at(ray(site.chart, center.as_dvec2())).unwrap();
        let depth = shown
            .get(&id)
            .copied()
            .unwrap_or_else(|| mask.frost_cell(id).unwrap_or(255)) as f32
            / 255.;
        let mut stack = vec![(ps, 0u8)];
        while let Some((p, level)) = stack.pop() {
            let lengths = [
                p[0].distance_squared(p[1]),
                p[1].distance_squared(p[2]),
                p[2].distance_squared(p[0]),
            ];
            let j = (0..3)
                .max_by(|&a, &b| lengths[a].total_cmp(&lengths[b]))
                .unwrap();
            if lengths[j] <= BEVEL_MAX_EDGE * BEVEL_MAX_EDGE || level >= 14 || !field.influenced(p)
            {
                emit(p, depth);
                continue;
            }
            let a = j;
            let b = (j + 1) % 3;
            let c = (j + 2) % 3;
            let m = (p[a] + p[b]) * 0.5;
            stack.push(([p[a], m, p[c]], level + 1));
            stack.push(([m, p[b], p[c]], level + 1));
        }
    }
    out
}
// Mirror the production f3a43d06 second pass in this independent fixture.
// A single support tile needs no cross-tile border union; the same index
// welds every projected point, including merged rectangle boundaries.
const CONFORM_BIN: f32 = 0.05;
const CONFORM_MAX_LEAVES: usize = 65_536;
const CONFORM_MAX_PROBES: usize = 8_000_000;
struct ContourPlan {
    metadata: ContourMesh,
    leaves: Vec<[Vec2; 3]>,
}
fn contour_bin(p: Vec2) -> (i32, i32) {
    let q = (p / CONFORM_BIN).floor().as_ivec2();
    (q.x, q.y)
}
fn point_key(p: Vec2) -> (u32, u32) {
    // Both signs of zero denote the identical chart location.
    let bits = |v: f32| if v == 0. { 0 } else { v.to_bits() };
    (bits(p.x), bits(p.y))
}
fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b.as_dvec2() - a.as_dvec2()).perp_dot(c.as_dvec2() - a.as_dvec2())
}
fn plan_contour(
    site: &Site,
    field: &BevelField,
    geometry: ContourMesh,
) -> Result<ContourPlan, ContourError> {
    let mut leaves = Vec::new();
    let xy = |i: u32| Vec2::from_array(geometry.uv[i as usize]) * 4.;
    let surface_normal = |p: Vec2| support_at(&site.support, p.as_dvec2()).1;
    for tri in geometry.indices.chunks_exact(3) {
        let ps = [xy(tri[0]), xy(tri[1]), xy(tri[2])];
        if tri.iter().any(|&i| {
            Vec3::from_array(geometry.normals[i as usize]).dot(surface_normal(xy(i))) < 0.7
        }) {
            continue;
        }
        let mut stack = vec![(ps, 0u8)];
        while let Some((p, level)) = stack.pop() {
            if leaves.len() + stack.len() >= CONFORM_MAX_LEAVES {
                return Err(ContourError::WorkLimit);
            }
            if orient(p[0], p[1], p[2]).abs() < 1e-12 {
                continue;
            }
            let lengths = [
                p[0].distance_squared(p[1]),
                p[1].distance_squared(p[2]),
                p[2].distance_squared(p[0]),
            ];
            let j = (0..3)
                .max_by(|&a, &b| lengths[a].total_cmp(&lengths[b]))
                .unwrap();
            if lengths[j] <= BEVEL_MAX_EDGE * BEVEL_MAX_EDGE || level >= 14 || !field.influenced(p)
            {
                leaves.push(p);
                continue;
            }
            let (a, b, c) = (j, (j + 1) % 3, (j + 2) % 3);
            let m = (p[a] + p[b]) * 0.5;
            if m == p[a] || m == p[b] {
                leaves.push(p);
                continue;
            }
            stack.push(([p[a], m, p[c]], level + 1));
            stack.push(([m, p[b], p[c]], level + 1));
        }
    }
    Ok(ContourPlan {
        metadata: ContourMesh {
            clear_planar_m2: geometry.clear_planar_m2,
            covered_planar_m2: geometry.covered_planar_m2,
            scanned_cells: geometry.scanned_cells,
            rectangles: geometry.rectangles,
            ..Default::default()
        },
        leaves,
    })
}
#[derive(Default)]
struct ConformIndex {
    bins: BTreeMap<(i32, i32), Vec<Vec2>>,
}
impl ConformIndex {
    fn new(points: impl Iterator<Item = Vec2>) -> Self {
        let mut result = Self::default();
        let mut unique = BTreeSet::new();
        for p in points {
            if unique.insert(point_key(p)) {
                result.bins.entry(contour_bin(p)).or_default().push(p);
            }
        }
        result
    }
    // Use F64 segment projection. The scale-adaptive tolerance accounts for
    // F32 UV quantization of exact projective cell boundaries and dyadic
    // midpoints, not a visual-width expansion. Return the original shared
    // point, never a separately projected/rounded copy on each side.
    fn edge_points(&self, a: Vec2, b: Vec2, probes: &mut usize) -> Result<Vec<Vec2>, ContourError> {
        let d = b.as_dvec2() - a.as_dvec2();
        let len = d.length();
        if len <= 1e-10 {
            return Ok(vec![a]);
        }
        let eps = (a.abs().max(b.abs()).max_element() * f32::EPSILON * 2.).max(2e-7) as f64;
        let lo = a.min(b) - Vec2::splat(eps as f32);
        let hi = a.max(b) + Vec2::splat(eps as f32);
        let (x0, y0) = contour_bin(lo);
        let (x1, y1) = contour_bin(hi);
        let mut on = vec![(0., a)];
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &p in self.bins.get(&(x, y)).into_iter().flatten() {
                    *probes += 1;
                    if *probes > CONFORM_MAX_PROBES {
                        return Err(ContourError::WorkLimit);
                    }
                    if p == a || p == b {
                        continue;
                    }
                    let from = p.as_dvec2() - a.as_dvec2();
                    let t = from.dot(d) / (len * len);
                    // Exclude points in the endpoint quantization envelope;
                    // their exact endpoint is already shared and prevents
                    // nearly coincident fan slivers.
                    if t * len > eps && (1. - t) * len > eps && d.perp_dot(from).abs() <= eps * len
                    {
                        on.push((t, p));
                    }
                }
            }
        }
        on.sort_unstable_by(|(a, pa), (b, pb)| {
            a.total_cmp(b)
                .then_with(|| point_key(*pa).cmp(&point_key(*pb)))
        });
        Ok(on.into_iter().map(|(_, p)| p).collect())
    }
}
fn conforming_bevel_contour(
    mask: &FrostSurface,
    site: &Site,
    shown: &BTreeMap<FrostCell, u8>,
    geometry: ContourMesh,
) -> Result<ContourMesh, ContourError> {
    let field = BevelField::new(mask, site.chart, shown);
    let plan = plan_contour(site, &field, geometry)?;
    publish_conforming_plan(mask, site, shown, &field, plan, &[])
}
fn publish_conforming_plan(
    mask: &FrostSurface,
    site: &Site,
    shown: &BTreeMap<FrostCell, u8>,
    field: &BevelField,
    plan: ContourPlan,
    borders: &[Vec2],
) -> Result<ContourMesh, ContourError> {
    let ContourPlan {
        metadata: mut out,
        leaves,
    } = plan;
    if leaves.is_empty() {
        return Ok(out);
    }
    let index = ConformIndex::new(
        leaves
            .iter()
            .flatten()
            .copied()
            .chain(borders.iter().copied()),
    );
    let s = &site.support;
    let min = s.min.as_vec2();
    let side = s.side as f32;
    let max = min + Vec2::splat(side);
    let surface_normal = |p: Vec2| support_at(s, p.as_dvec2()).1;
    let coarse_edge = |p: Vec2| {
        let q = p - min;
        (s.coarse_edges[0] && q.x.abs() < 1e-5)
            || (s.coarse_edges[1] && (q.x - side).abs() < 1e-5)
            || (s.coarse_edges[2] && q.y.abs() < 1e-5)
            || (s.coarse_edges[3] && (q.y - side).abs() < 1e-5)
    };
    let point_height = |p: Vec2| {
        let nominal = mask
            .cell_at(ray(site.chart, p.as_dvec2()))
            .map_or(255, |id| {
                shown
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| mask.frost_cell(id).unwrap_or(255))
            }) as f32
            / 255.;
        field.height(p, nominal)
    };
    let position_at = |p: Vec2| {
        let p = p.clamp(min, max);
        let w = support_weights(s, p);
        if coarse_edge(p) {
            s.corners.iter().zip(w).map(|(c, w)| c.coarse_top * w).sum()
        } else {
            let (base, normal) = support_at(s, p.as_dvec2());
            base + normal * (DEPTH * point_height(p))
        }
    };
    let lighting_normal = |p: Vec2| {
        let base = surface_normal(p);
        if coarse_edge(p) {
            return base;
        }
        // Production cosmetic light treatment (9fc21ec8): shared 1.8cm
        // derivative, attenuated tangent gradient and 16.7-degree cap. The
        // exact opaque geometry and authoritative clear area are unchanged.
        let e = 0.018;
        let dh = |axis: Vec2| {
            DEPTH * (point_height(p + axis * e) - point_height(p - axis * e)) / (2. * e)
        };
        let gradient = Vec3::new(dh(Vec2::X), 0., dh(Vec2::Y));
        let tangent = gradient - base * gradient.dot(base);
        let q = p - min;
        let distances = [q.x, side - q.x, q.y, side - q.y];
        let mut fade = 1f32;
        for (is_coarse, distance) in s.coarse_edges.into_iter().zip(distances) {
            if is_coarse {
                let t = (distance / 0.035).clamp(0., 1.);
                fade = fade.min(t * t * (3. - 2. * t));
            }
        }
        let tilt = (tangent * (0.38 * fade)).clamp_length_max(0.30);
        let n = (base - tilt).normalize_or_zero();
        if n.is_finite() && n != Vec3::ZERO {
            n
        } else {
            base
        }
    };
    let mut vertices = BTreeMap::<(u32, u32), u32>::new();
    let mut emit = |points: [Vec2; 3]| -> Result<(), ContourError> {
        if orient(points[0], points[1], points[2]).abs() < 1e-12 {
            return Ok(());
        }
        if out.indices.len() > 786_429 {
            return Err(ContourError::WorkLimit);
        }
        for p in points {
            let k = point_key(p);
            let id = if let Some(&v) = vertices.get(&k) {
                v
            } else {
                if out.positions.len() >= 262_144 {
                    return Err(ContourError::WorkLimit);
                }
                let v = out.positions.len() as u32;
                let w = support_weights(s, p);
                out.positions.push(position_at(p).to_array());
                out.normals.push(lighting_normal(p).to_array());
                out.colours.push(
                    s.corners
                        .iter()
                        .zip(w)
                        .map(|(c, w)| c.colour * w)
                        .sum::<Vec4>()
                        .to_array(),
                );
                out.uv.push((p * 0.25).to_array());
                vertices.insert(k, v);
                v
            };
            out.indices.push(id);
        }
        Ok(())
    };
    let mut probes = 0;
    for tri in leaves {
        let mut boundary = Vec::new();
        for i in 0..3 {
            boundary.extend(index.edge_points(tri[i], tri[(i + 1) % 3], &mut probes)?);
        }
        if boundary.len() == 3 {
            emit(tri)?;
            continue;
        }
        let center = (tri[0] + tri[1] + tri[2]) / 3.;
        for i in 0..boundary.len() {
            let p = [center, boundary[i], boundary[(i + 1) % boundary.len()]];
            if orient(p[0], p[1], p[2]) * orient(tri[0], tri[1], tri[2]) > 0. {
                emit(p)?;
            }
        }
    }
    Ok(out)
}
fn exact_geometry(
    mask: &FrostSurface,
    site: &Site,
    halfway: bool,
) -> (BTreeMap<FrostCell, u8>, ContourMesh) {
    let mut shown = BTreeMap::new();
    let g = build_micro_contour(mask, site.chart, &site.support, |id, canonical| {
        let depth = if halfway {
            ((canonical as u16 + 256) / 2) as u8
        } else {
            canonical
        };
        shown.insert(id, depth);
        depth
    })
    .expect("actual exact micro contour geometry");
    (shown, g)
}
fn contour_impl(mask: &FrostSurface, site: &Site, halfway: bool, legacy: bool) -> ContourMesh {
    let (shown, g) = exact_geometry(mask, site, halfway);
    if legacy {
        legacy_bevel_contour(mask, site, &shown, g)
    } else {
        conforming_bevel_contour(mask, site, &shown, g).expect("bounded conforming bevel geometry")
    }
}
fn contour(mask: &FrostSurface, site: &Site, halfway: bool) -> ContourMesh {
    contour_impl(mask, site, halfway, false)
}
#[derive(Debug)]
struct GeometryMetrics {
    min_depth: f32,
    max_depth: f32,
    max_tangent: f32,
    partial_vertices: usize,
    full_vertices: usize,
    opaque: bool,
}
fn measures(g: &ContourMesh, s: &ContourSupport) -> GeometryMetrics {
    let mut m = GeometryMetrics {
        min_depth: f32::INFINITY,
        max_depth: 0.,
        max_tangent: 0.,
        partial_vertices: 0,
        full_vertices: 0,
        opaque: g.colours.iter().all(|c| (c[3] - 1.).abs() <= 0.000001),
    };
    for (i, &pos) in g.positions.iter().enumerate() {
        // Contour UV stores the original undisplaced support coordinates.
        // All final vertices are tops; bevel shading normals may legitimately
        // turn away from the support normal, so measure every vertex.
        let uv = g.uv[i];
        let p = DVec2::new(uv[0] as f64 * 4., uv[1] as f64 * 4.);
        let (base, n) = support_at(s, p);
        let delta = Vec3::from_array(pos) - base;
        let d = delta.dot(n);
        m.min_depth = m.min_depth.min(d);
        m.max_depth = m.max_depth.max(d);
        m.max_tangent = m.max_tangent.max((delta - n * d).length());
        if d >= 0.00001 && d < DEPTH - 0.0002 {
            m.partial_vertices += 1;
        } else if d >= DEPTH - 0.0002 {
            m.full_vertices += 1;
        }
    }
    assert!(
        m.min_depth.is_finite()
            && m.min_depth >= -0.000003
            && m.max_depth <= DEPTH + 0.000003
            && m.max_tangent <= 0.00002
            && m.opaque
    );
    m
}
// A projected edge is watertight only when every other vertex that lies
// strictly on it has the same 3-D position as the edge interpolation. A
// different-height hanging midpoint is a real crack, even though its UV area
// sums correctly. Count coincident endpoints separately for the same reason.
#[derive(Default, Debug)]
struct TjunctionMetrics {
    hanging_candidates: usize,
    cracked_edges: usize,
    endpoint_mismatches: usize,
    max_gap_m: f32,
}
const T_JUNCTION_EPS: f64 = 0.0000003;
const CRACK_TOL_M: f32 = 0.00002;
fn tjunction_metrics(g: &ContourMesh) -> TjunctionMetrics {
    let mut m = TjunctionMetrics::default();
    let mut bins = BTreeMap::<(i32, i32), Vec<usize>>::new();
    let mut points = Vec::<(DVec2, Vec3)>::new();
    let mut keys = BTreeMap::<[u32; 2], Vec<Vec3>>::new();
    let bin = |p: DVec2| {
        let q = (p / BEVEL_MAX_EDGE as f64).floor().as_ivec2();
        (q.x, q.y)
    };
    for (uv, pos) in g.uv.iter().zip(&g.positions) {
        let key = uv.map(f32::to_bits);
        let p = DVec2::new(uv[0] as f64, uv[1] as f64) * 4.;
        let xyz = Vec3::from_array(*pos);
        let seen = keys.entry(key).or_default();
        if seen.iter().any(|v| *v == xyz) {
            continue;
        }
        for old in seen.iter() {
            let gap = old.distance(xyz);
            m.max_gap_m = m.max_gap_m.max(gap);
            if gap > CRACK_TOL_M {
                m.endpoint_mismatches += 1;
            }
        }
        seen.push(xyz);
        bins.entry(bin(p)).or_default().push(points.len());
        points.push((p, xyz));
    }
    let mut edges = std::collections::BTreeSet::<[[u32; 5]; 2]>::new();
    for tri in g.indices.chunks_exact(3) {
        for j in 0..3 {
            let a = tri[j] as usize;
            let b = tri[(j + 1) % 3] as usize;
            let mut key = [a, b].map(|i| {
                let uv = g.uv[i].map(f32::to_bits);
                let p = g.positions[i].map(f32::to_bits);
                [uv[0], uv[1], p[0], p[1], p[2]]
            });
            key.sort();
            if !edges.insert(key) {
                continue;
            }
            let [u, v] = [a, b].map(|i| DVec2::new(g.uv[i][0] as f64, g.uv[i][1] as f64) * 4.);
            let ab = v - u;
            let len = ab.length();
            if len < 4. * T_JUNCTION_EPS {
                continue;
            }
            let pa = Vec3::from_array(g.positions[a]);
            let pb = Vec3::from_array(g.positions[b]);
            let (x0, y0) = bin(u.min(v) - DVec2::splat(T_JUNCTION_EPS));
            let (x1, y1) = bin(u.max(v) + DVec2::splat(T_JUNCTION_EPS));
            let mut cracked = false;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    for &i in bins.get(&(x, y)).into_iter().flatten() {
                        let (p, xyz) = points[i];
                        let t = ((p - u).dot(ab)) / (len * len);
                        if t * len <= T_JUNCTION_EPS || (1. - t) * len <= T_JUNCTION_EPS {
                            continue;
                        }
                        if (p - u).perp_dot(ab).abs() / len > T_JUNCTION_EPS {
                            continue;
                        }
                        m.hanging_candidates += 1;
                        let gap = pa.lerp(pb, t as f32).distance(xyz);
                        m.max_gap_m = m.max_gap_m.max(gap);
                        cracked |= gap > CRACK_TOL_M;
                    }
                }
            }
            m.cracked_edges += usize::from(cracked);
        }
    }
    m
}
fn report_tjunction(site: &Site, g: &ContourMesh) -> TjunctionMetrics {
    let m = tjunction_metrics(g);
    println!(
        "MICRO_NATIVE_TJUNCTION site={} hanging_vertices={} cracked_edges={} endpoint_mismatches={} max_gap_m={:.9}",
        site.label, m.hanging_candidates, m.cracked_edges, m.endpoint_mismatches, m.max_gap_m
    );
    m
}
fn same_mesh(a: &ContourMesh, b: &ContourMesh) -> bool {
    a.positions == b.positions
        && a.normals == b.normals
        && a.colours == b.colours
        && a.uv == b.uv
        && a.indices == b.indices
        && a.clear_planar_m2.to_bits() == b.clear_planar_m2.to_bits()
        && a.covered_planar_m2.to_bits() == b.covered_planar_m2.to_bits()
}
fn local_snapshot(mask: &FrostSurface, site: &Site) -> Vec<FrostTileSnapshot> {
    let p = [MIN, MIN + DVec2::X, MIN + DVec2::Y, MIN + DVec2::ONE]
        .map(|p| mask.cell_at(ray(site.chart, p)).unwrap());
    assert!(p.iter().all(|c| c.face == p[0].face));
    let edge = mask.tile_edge();
    let (x0, x1, y0, y1) = (
        p.iter().map(|c| c.x / edge).min().unwrap(),
        p.iter().map(|c| c.x / edge).max().unwrap(),
        p.iter().map(|c| c.y / edge).min().unwrap(),
        p.iter().map(|c| c.y / edge).max().unwrap(),
    );
    mask.snapshot()
        .tiles
        .into_iter()
        .filter(|t| {
            t.key.face == p[0].face && (x0..=x1).contains(&t.key.x) && (y0..=y1).contains(&t.key.y)
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Receipt {
    budget: f64,
    gained: f64,
    radius: f32,
    reach: f32,
}
fn pulse(
    mask: &mut FrostSurface,
    economy: &mut ForestEconomy,
    site: &Site,
    target: DVec2,
) -> Receipt {
    assert!(!economy.sandbox() && economy.selected().id == "atem");
    let (base, _) = support_at(&site.support, target);
    let reach = site.camera.translation.distance(base);
    // Actual camera-to-support reach, not a bypassed test bool.
    let reach_ok = reach <= economy.selected().reach_m;
    assert!(reach_ok);
    let _ = economy.tick_heat(1., false, false);
    let pulses = economy.tick_heat(0.02, true, reach_ok);
    assert_eq!(pulses.len(), 1);
    let p = pulses[0];
    assert!((p.budget_m2 - 0.01).abs() < 1e-10);
    let delta = mask
        .apply_budgeted_disc(ray(site.chart, target), p.radius_m as f64, p.budget_m2)
        .unwrap();
    economy.record_area(delta.newly_thawed_m2);
    Receipt {
        budget: p.budget_m2,
        gained: delta.newly_thawed_m2,
        radius: p.radius_m,
        reach,
    }
}
fn report_site(site: &Site) {
    println!(
        "MICRO_NATIVE_SITE site={} seed=42 slope_deg={:.6} dry=true earth_hash={:016x}",
        site.label, site.slope, site.earth_hash
    );
}
fn report_breath(terrain: &ForestTerrain, site: &Site, r: Receipt, g: &ContourMesh) {
    let m = measures(g, &site.support);
    let unchanged = validate_earth(terrain, site);
    assert!(
        r.gained >= 0.0099
            && r.gained <= r.budget + 1e-10
            && g.clear_planar_m2 > 0.004
            && g.clear_planar_m2 <= r.gained + 0.0000015
            && m.partial_vertices > 0
            && unchanged
    );
    println!(
        "MICRO_NATIVE_BREATH site={} budget_m2={:.9} changed_m2={:.9} radius_m={:.9} reach_m={:.6} clear_m2={:.9} partial_vertices={} earth_unchanged={} opaque={}",
        site.label,
        r.budget,
        r.gained,
        r.radius,
        r.reach,
        g.clear_planar_m2,
        m.partial_vertices,
        unchanged,
        m.opaque
    );
    report_bevel(terrain, site, g);
    let junction = report_tjunction(site, g);
    assert!(
        junction.cracked_edges == 0
            && junction.endpoint_mismatches == 0
            && junction.max_gap_m <= CRACK_TOL_M,
        "nonconforming render contour {junction:?}"
    );
}
fn report_bevel(terrain: &ForestTerrain, site: &Site, g: &ContourMesh) {
    let m = measures(g, &site.support);
    let mut top_triangles = 0usize;
    let mut skirt_triangles = 0usize;
    let mut projected_m2 = 0.0f64;
    for tri in g.indices.chunks_exact(3) {
        let points = [tri[0], tri[1], tri[2]].map(|i| {
            let uv = g.uv[i as usize];
            DVec2::new(uv[0] as f64, uv[1] as f64) * 4.
        });
        let area = (points[1] - points[0])
            .perp_dot(points[2] - points[0])
            .abs()
            * 0.5;
        if area <= 1e-12 {
            skirt_triangles += 1;
        } else {
            top_triangles += 1;
            projected_m2 += area;
        }
    }
    let unchanged = validate_earth(terrain, site);
    assert!(
        top_triangles > 0
            && skirt_triangles == 0
            && m.partial_vertices > 0
            && m.full_vertices > 0
            && unchanged,
        "top={top_triangles} skirt={skirt_triangles} metrics={m:?} unchanged={unchanged}"
    );
    assert!(
        (projected_m2 - g.covered_planar_m2).abs() < 0.000003,
        "rendered bevel top area {projected_m2} differs from exact certificate {}",
        g.covered_planar_m2
    );
    let mut min_dot = 1f32;
    let mut max_len_error = 0f32;
    for (uv, n) in g.uv.iter().zip(&g.normals) {
        let p = DVec2::new(uv[0] as f64, uv[1] as f64) * 4.;
        let base = support_at(&site.support, p).1;
        let n = Vec3::from_array(*n);
        assert!(n.is_finite());
        max_len_error = max_len_error.max((n.length() - 1.).abs());
        min_dot = min_dot.min(n.dot(base));
    }
    let cap_dot = 1. / (1f32 + 0.30 * 0.30).sqrt();
    assert!(
        max_len_error < 1e-5 && min_dot >= cap_dot - 1e-5 && min_dot < 0.9995,
        "invalid cosmetic normal field: dot={min_dot} len error={max_len_error}"
    );
    println!(
        "MICRO_NATIVE_NORMALS site={} min_dot={min_dot:.9} max_tilt_deg={:.6} max_len_error={max_len_error:.9} finite=true",
        site.label,
        min_dot.clamp(-1., 1.).acos().to_degrees()
    );
    println!(
        "MICRO_NATIVE_BEVEL site={} top_triangles={top_triangles} skirt_triangles={skirt_triangles} tapered_vertices={} full_vertices={} clear_m2={:.9} max_tangent_m={:.9} opaque={} earth_unchanged={unchanged}",
        site.label, m.partial_vertices, m.full_vertices, g.clear_planar_m2, m.max_tangent, m.opaque
    );
}
fn report_partial(terrain: &ForestTerrain, site: &Site, g: &ContourMesh) {
    let m = measures(g, &site.support);
    let unchanged = validate_earth(terrain, site);
    assert!(
        g.clear_planar_m2 == 0.
            && m.min_depth < DEPTH - 0.001
            && m.partial_vertices > 0
            && unchanged
    );
    println!(
        "MICRO_NATIVE_PARTIAL site=slope full_depth_m={DEPTH:.6} min_depth_m={:.9} max_depth_m={:.9} clear_m2={:.9} max_tangent_m={:.9} opaque={} earth_unchanged={}",
        m.min_depth, m.max_depth, g.clear_planar_m2, m.max_tangent, m.opaque, unchanged
    );
}
fn report_overlap(before: f64, r: Receipt, g: &ContourMesh) {
    assert!(
        r.gained > 0.
            && r.gained < 0.01
            && g.clear_planar_m2 > before
            && g.clear_planar_m2 <= 0.010 + before + r.gained
    );
    println!(
        "MICRO_NATIVE_OVERLAP site=flat changed_m2={:.9} shift_m={SHIFT:.3} clear_before_m2={before:.9} clear_after_m2={:.9}",
        r.gained, g.clear_planar_m2
    );
}

fn mesh(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(Indices::U32(indices))
}
fn snow_mesh(g: &ContourMesh) -> Mesh {
    mesh(
        g.positions.clone(),
        g.normals.clone(),
        g.uv.clone(),
        g.colours.clone(),
        g.indices.clone(),
    )
}
fn earth_mesh(s: &ContourSupport) -> Mesh {
    mesh(
        s.corners.map(|c| c.base.to_array()).to_vec(),
        s.corners.map(|c| c.normal.to_array()).to_vec(),
        vec![[0., 0.], [1., 0.], [0., 1.], [1., 1.]],
        vec![[1.; 4]; 4],
        vec![0, 2, 1, 1, 2, 3],
    )
}
#[derive(Resource)]
struct FixtureMaterials {
    snow: Handle<StandardMaterial>,
    earth: Handle<StandardMaterial>,
    images: [Handle<Image>; 2],
}
struct Scene {
    entities: [Entity; 2],
    meshes: [Handle<Mesh>; 2],
}
#[derive(Component)]
struct FixtureCamera;
#[derive(Resource)]
struct Proof {
    out: PathBuf,
    terrain: ForestTerrain,
    economy: ForestEconomy,
    mask: FrostSurface,
    sites: [Site; 2],
    phase: u8,
    next: f64,
    scene: Option<Scene>,
    flat_after: f64,
    flat_saved: Option<(ContourMesh, Vec<FrostTileSnapshot>)>,
    pending: Option<PathBuf>,
    shots: usize,
}
fn change_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &FixtureMaterials,
    site: &Site,
    g: &ContourMesh,
    camera: &mut Transform,
    old: Option<Scene>,
) -> Scene {
    if let Some(old) = old {
        for e in old.entities {
            commands.entity(e).despawn();
        }
        for h in old.meshes {
            meshes.remove(h.id());
        }
    }
    *camera = site.camera;
    let earth = meshes.add(earth_mesh(&site.support));
    let snow = meshes.add(snow_mesh(g));
    let a = commands
        .spawn((
            Name::new("Actual immutable seed42 earth support"),
            Mesh3d(earth.clone()),
            MeshMaterial3d(materials.earth.clone()),
            Transform::IDENTITY,
        ))
        .id();
    let b = commands
        .spawn((
            Name::new("Exact opaque canonical frost polygons"),
            Mesh3d(snow.clone()),
            MeshMaterial3d(materials.snow.clone()),
            Transform::IDENTITY,
        ))
        .id();
    Scene {
        entities: [a, b],
        meshes: [earth, snow],
    }
}
fn replace_snow(meshes: &mut Assets<Mesh>, scene: &Scene, g: &ContourMesh) {
    *meshes
        .get_mut(&scene.meshes[1])
        .expect("existing snow mesh") = snow_mesh(g);
}
fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let texture = |path: &'static str| {
        assets
            .load_builder()
            .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..Default::default()
                });
            })
            .load(path)
    };
    let snow: Handle<Image> = texture("forest/claude/texturen/schnee_basecolor.png");
    let earth: Handle<Image> = texture("forest/claude/texturen/moos_basecolor.png");
    commands.insert_resource(FixtureMaterials {
        snow: materials.add(StandardMaterial {
            base_color_texture: Some(snow.clone()),
            alpha_mode: AlphaMode::Opaque,
            perceptual_roughness: 0.89,
            reflectance: 0.16,
            ..Default::default()
        }),
        earth: materials.add(StandardMaterial {
            base_color_texture: Some(earth.clone()),
            alpha_mode: AlphaMode::Opaque,
            perceptual_roughness: 0.95,
            reflectance: 0.16,
            ..Default::default()
        }),
        images: [snow, earth],
    });
    commands.spawn((
        Name::new("Actual native perspective micro camera"),
        FixtureCamera,
        Camera3d::default(),
        Transform::default(),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 11500.,
            shadow_maps_enabled: true,
            ..Default::default()
        },
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 1.5,
            maximum_distance: 6.0,
            ..Default::default()
        }
        .build(),
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.9, -0.5, 0.)),
    ));
}
fn shot(commands: &mut Commands, p: &mut Proof, n: usize) {
    let name = SHOTS[n];
    let path = p.out.join(name);
    assert!(
        !path.exists(),
        "proof directory must not contain stale screenshot {name}"
    );
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.clone()));
    p.pending = Some(path);
    p.shots += 1;
    println!("MICRO_NATIVE_SHOT file={name}");
}
fn run_proof(
    time: Res<Time>,
    mut commands: Commands,
    mut p: ResMut<Proof>,
    assets: Res<AssetServer>,
    materials: Res<FixtureMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut camera: Single<&mut Transform, With<FixtureCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs_f64();
    assert!(
        now < 90. || p.phase == 15,
        "micro native proof timed out phase {}",
        p.phase
    );
    if now < p.next {
        return;
    }
    if p.pending
        .as_ref()
        .is_some_and(|path| std::fs::metadata(path).map_or(true, |m| m.len() == 0))
    {
        return;
    }
    p.pending = None;
    // Explicit dereference enables disjoint resource field borrows.
    let p = &mut *p;
    match p.phase {
        0 => {
            if !materials
                .images
                .iter()
                .all(|h| assets.is_loaded_with_dependencies(h.id()))
            {
                return;
            }
            let site = &p.sites[0];
            report_site(site);
            let g = contour(&p.mask, site, false);
            assert_eq!(g.clear_planar_m2, 0.);
            p.scene = Some(change_scene(
                &mut commands,
                &mut meshes,
                &materials,
                site,
                &g,
                &mut camera,
                p.scene.take(),
            ));
        }
        1 => shot(&mut commands, p, 0),
        2 => {
            let site = &p.sites[0];
            let r = pulse(&mut p.mask, &mut p.economy, site, DVec2::ZERO);
            let g = contour(&p.mask, site, false);
            report_breath(&p.terrain, site, r, &g);
            p.flat_after = g.clear_planar_m2;
            replace_snow(&mut meshes, p.scene.as_ref().unwrap(), &g);
        }
        3 => shot(&mut commands, p, 1),
        4 => {
            let site = &p.sites[0];
            let repeat = pulse(&mut p.mask, &mut p.economy, site, DVec2::ZERO);
            assert!(repeat.gained <= 0.000000005, "repeat {}", repeat.gained);
            println!(
                "MICRO_NATIVE_REPEAT site=flat new_area={:.8}",
                repeat.gained
            );
            let r = pulse(&mut p.mask, &mut p.economy, site, DVec2::new(SHIFT, 0.));
            let g = contour(&p.mask, site, false);
            report_overlap(p.flat_after, r, &g);
            replace_snow(&mut meshes, p.scene.as_ref().unwrap(), &g);
            p.flat_saved = Some((g, local_snapshot(&p.mask, site)));
        }
        5 => shot(&mut commands, p, 2),
        6 => {
            let site = &p.sites[1];
            report_site(site);
            let g = contour(&p.mask, site, false);
            assert_eq!(g.clear_planar_m2, 0.);
            p.scene = Some(change_scene(
                &mut commands,
                &mut meshes,
                &materials,
                site,
                &g,
                &mut camera,
                p.scene.take(),
            ));
        }
        7 => shot(&mut commands, p, 3),
        8 => {
            let site = &p.sites[1];
            let r = pulse(&mut p.mask, &mut p.economy, site, DVec2::ZERO);
            report_breath(&p.terrain, site, r, &contour(&p.mask, site, false));
            let g = contour(&p.mask, site, true);
            report_partial(&p.terrain, site, &g);
            replace_snow(&mut meshes, p.scene.as_ref().unwrap(), &g);
        }
        9 => shot(&mut commands, p, 4),
        10 => {
            let g = contour(&p.mask, &p.sites[1], false);
            replace_snow(&mut meshes, p.scene.as_ref().unwrap(), &g);
        }
        11 => shot(&mut commands, p, 5),
        12 => {
            let site = &p.sites[0];
            let g = contour(&p.mask, site, false);
            let saved = p.flat_saved.as_ref().unwrap();
            let same = same_mesh(&g, &saved.0);
            let snapshot = local_snapshot(&p.mask, site) == saved.1;
            let unchanged = validate_earth(&p.terrain, site);
            assert!(same && snapshot && unchanged);
            println!(
                "MICRO_NATIVE_RETURN site=flat same_mesh={same} same_snapshot={snapshot} earth_unchanged={unchanged} clear_m2={:.9}",
                g.clear_planar_m2
            );
            p.scene = Some(change_scene(
                &mut commands,
                &mut meshes,
                &materials,
                site,
                &g,
                &mut camera,
                p.scene.take(),
            ));
        }
        13 => shot(&mut commands, p, 6),
        14 => {
            assert_eq!(p.shots, 7);
            assert!(
                SHOTS
                    .iter()
                    .all(|f| std::fs::metadata(p.out.join(f)).is_ok_and(|m| m.len() > 100))
            );
            assert!((p.economy.area() - p.mask.thawed_area_m2()).abs() < 1e-8);
            println!(
                "MICRO_NATIVE_COMPLETE area_m2={:.9} balance={:.9} shots=7",
                p.economy.area(),
                p.economy.balance()
            );
            exit.write(AppExit::Success);
        }
        _ => return,
    }
    p.phase += 1;
    p.next = now
        + if matches!(p.phase, 1 | 3 | 5 | 7 | 9 | 11 | 13) {
            1.5
        } else {
            0.8
        };
}
fn asset_root() -> PathBuf {
    std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"))
}
fn main() -> AppExit {
    let out = PathBuf::from(
        std::env::var_os("FOREST_MICRO_PROOF")
            .expect("set FOREST_MICRO_PROOF to a NEW proof directory for isolated native fixture"),
    );
    std::fs::create_dir_all(&out).expect("proof directory");
    assert!(
        SHOTS.iter().all(|s| !out.join(s).exists()),
        "stale proof screenshot"
    );
    let root = asset_root();
    let terrain = ForestTerrain::new(42, RADIUS).unwrap();
    let sites = find_sites(&terrain);
    let economy = ForestEconomy::load(&root, false).expect("actual tracked balancing");
    App::new()
        .insert_resource(Proof {
            out,
            terrain,
            economy,
            mask: FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap(),
            sites,
            phase: 0,
            next: 0.,
            scene: None,
            flat_after: 0.,
            flat_saved: None,
            pending: None,
            shots: 0,
        })
        .insert_resource(ClearColor(Color::srgb(0.68, 0.80, 0.88)))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 650.,
            ..Default::default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..Default::default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet - E247 native Mikro-Schneeprobe".into(),
                        resolution: (1440, 900).into(),
                        present_mode: PresentMode::AutoVsync,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
        )
        .add_systems(Startup, setup)
        .add_systems(Update, run_proof)
        .run()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tjunction_detector_distinguishes_coplanar_and_disagreeing_edges() {
        // Two triangles share a long horizontal edge in support charts. One
        // side places an extra vertex on that edge. Flat interpolation is
        // harmless; a raised hanging vertex creates a measured crack.
        let mesh = |raise: f32| {
            let p = [
                [0., 0., 0.],
                [1., 0., 0.],
                [0.5, 0., 1.],
                [0.5, raise, 0.],
                [0.5, 0., -1.],
            ];
            ContourMesh {
                positions: p.to_vec(),
                uv: p.iter().map(|p| [p[0] * 0.25, p[2] * 0.25]).collect(),
                indices: vec![0, 1, 2, 0, 4, 3, 3, 4, 1],
                ..Default::default()
            }
        };
        let flat = tjunction_metrics(&mesh(0.));
        assert!(
            flat.hanging_candidates > 0 && flat.cracked_edges == 0 && flat.max_gap_m <= CRACK_TOL_M
        );
        let raised = tjunction_metrics(&mesh(0.01));
        assert!(raised.cracked_edges > 0 && (raised.max_gap_m - 0.01).abs() <= CRACK_TOL_M);
        let mut endpoint = mesh(0.);
        endpoint.positions.push([0., 0.025, 0.]);
        endpoint.uv.push([0., 0.]);
        let same_uv = tjunction_metrics(&endpoint);
        assert!(same_uv.endpoint_mismatches > 0 && same_uv.max_gap_m >= 0.02499);
    }
    #[test]
    fn legacy_bevel_reproduces_measured_hanging_edge_crack() {
        let terrain = ForestTerrain::new(42, RADIUS).unwrap();
        let [flat, slope] = find_sites(&terrain);
        let mut economy = ForestEconomy::load(&asset_root(), false).unwrap();
        let mut mask = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        for site in [&flat, &slope] {
            pulse(&mut mask, &mut economy, site, DVec2::ZERO);
            let g = contour_impl(&mask, site, false, true);
            let m = report_tjunction(site, &g);
            assert!(
                m.cracked_edges > 0 && m.max_gap_m > CRACK_TOL_M,
                "expected known legacy crack witness, got {m:?}"
            );
        }
    }
    #[test]
    fn actual_neighbor_supports_share_conforming_boundary_after_second_heat() {
        let terrain = ForestTerrain::new(42, RADIUS).unwrap();
        let [mut left, _] = find_sites(&terrain);
        left.support.coarse_edges[1] = false;
        let min = MIN + DVec2::X;
        // Construct the neighboring real Earth support in exactly the *same*
        // chart/elevation; shared corner samples must be bit-identical.
        let corners = [min, min + DVec2::X, min + DVec2::Y, min + DVec2::ONE].map(|p| {
            let g = terrain.sample(ray(left.chart, p)).unwrap();
            assert_eq!(g.water, WaterKind::Dry);
            let base = Vec3::new(
                p.x as f32,
                (g.ground_position().dot(left.chart.up) - left.elevation) as f32,
                p.y as f32,
            );
            let normal = local_normal(left.chart, g.normal);
            ContourCorner {
                base,
                normal,
                colour: Vec4::ONE,
                coarse_top: base + normal * DEPTH,
            }
        });
        let support = ContourSupport {
            min,
            side: 1.,
            corners,
            coarse_edges: [false, true, true, true],
            nominal_depth: DEPTH,
        };
        assert_eq!(left.support.corners[1].base, support.corners[0].base);
        assert_eq!(left.support.corners[3].base, support.corners[2].base);
        let mut right = Site {
            label: "adjacent",
            chart: left.chart,
            elevation: left.elevation,
            slope: left.slope,
            earth_hash: earth_hash(&support),
            support,
            camera: left.camera,
        };
        // Real starting Atem quota and reach, now positioned beside the seam.
        left.camera.translation += Vec3::X * 0.5;
        right.camera.translation += Vec3::X * 0.5;
        let mut economy = ForestEconomy::load(&asset_root(), false).unwrap();
        let mut mask = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut prior_clear = 0.;
        for (stage, x) in [0.5, 0.56].into_iter().enumerate() {
            pulse(
                &mut mask,
                &mut economy,
                if x <= 0.5 { &left } else { &right },
                DVec2::new(x, 0.),
            );
            let (mut shown, ga) = exact_geometry(&mask, &left, false);
            let (b, gb) = exact_geometry(&mask, &right, false);
            for (id, v) in b {
                if let Some(old) = shown.insert(id, v) {
                    assert_eq!(old, v);
                }
            }
            let field = BevelField::new(&mask, left.chart, &shown);
            let a = plan_contour(&left, &field, ga).unwrap();
            let b = plan_contour(&right, &field, gb).unwrap();
            // Same shared edge union as ContourBorders, for the one common x=0.5 line.
            let border: Vec<_> = a
                .leaves
                .iter()
                .chain(&b.leaves)
                .flatten()
                .copied()
                .filter(|p| (p.x - 0.5).abs() < 1e-5)
                .collect();
            assert!(border.len() > 4);
            let mut ga = publish_conforming_plan(&mask, &left, &shown, &field, a, &border).unwrap();
            let gb = publish_conforming_plan(&mask, &right, &shown, &field, b, &border).unwrap();
            let area = ga.clear_planar_m2 + gb.clear_planar_m2;
            assert!(area > prior_clear);
            prior_clear = area;
            let offset = ga.positions.len() as u32;
            ga.positions.extend(gb.positions);
            ga.uv.extend(gb.uv);
            ga.indices
                .extend(gb.indices.into_iter().map(|i| i + offset));
            let junction = tjunction_metrics(&ga);
            println!(
                "MICRO_NATIVE_SHARED stage={stage} border_vertices={} clear_m2={area:.9} cracked_edges={} endpoint_mismatches={} max_gap_m={:.9}",
                border.len(),
                junction.cracked_edges,
                junction.endpoint_mismatches,
                junction.max_gap_m
            );
            assert!(
                junction.cracked_edges == 0
                    && junction.endpoint_mismatches == 0
                    && junction.max_gap_m <= CRACK_TOL_M,
                "cross-support gap {junction:?}"
            );
        }
        assert!((economy.area() - mask.thawed_area_m2()).abs() < 1e-8);
    }
    #[test]
    fn actual_seed_balance_contour_and_return() {
        let terrain = ForestTerrain::new(42, RADIUS).unwrap();
        let [flat, slope] = find_sites(&terrain);
        let mut economy = ForestEconomy::load(&asset_root(), false).unwrap();
        let mut mask = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        report_site(&flat);
        assert_eq!(contour(&mask, &flat, false).clear_planar_m2, 0.);
        let r = pulse(&mut mask, &mut economy, &flat, DVec2::ZERO);
        let first = contour(&mask, &flat, false);
        report_breath(&terrain, &flat, r, &first);
        let repeat = pulse(&mut mask, &mut economy, &flat, DVec2::ZERO);
        assert!(repeat.gained <= 0.000000005, "repeat {}", repeat.gained);
        let overlap = pulse(&mut mask, &mut economy, &flat, DVec2::new(SHIFT, 0.));
        let saved = contour(&mask, &flat, false);
        report_overlap(first.clear_planar_m2, overlap, &saved);
        let snapshot = local_snapshot(&mask, &flat);
        report_site(&slope);
        assert_eq!(contour(&mask, &slope, false).clear_planar_m2, 0.);
        let r = pulse(&mut mask, &mut economy, &slope, DVec2::ZERO);
        report_breath(&terrain, &slope, r, &contour(&mask, &slope, false));
        report_partial(&terrain, &slope, &contour(&mask, &slope, true));
        assert!(same_mesh(&saved, &contour(&mask, &flat, false)));
        assert_eq!(snapshot, local_snapshot(&mask, &flat));
        assert!(validate_earth(&terrain, &flat) && validate_earth(&terrain, &slope));
        assert!((economy.area() - mask.thawed_area_m2()).abs() < 1e-8);
    }
}
