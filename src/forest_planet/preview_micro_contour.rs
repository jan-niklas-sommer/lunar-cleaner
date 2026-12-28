//! Exact local opaque frost tessellation for the native preview.
//!
//! The canonical cube-cell raster is authoritative. Do not infer clear area from
//! vertex alpha or interpolate a binary mask across a triangle: instead project
//! the actual canonical cell edges into the local tangent chart. Equal adjacent
//! displayed depths are merged into rectangles before clipping to the two
//! immutable earth triangles. Only certified zero-depth polygons are omitted.
//! This is an optional bounded presentation helper, not a second frost store.
use crate::thaw::{FrostCell, FrostFace, FrostSurface};
use bevy::math::{DVec2, DVec3, Vec3, Vec4};
use std::collections::BTreeMap;

const MAX_SCANNED_CELLS: usize = 65_536;
const MAX_VERTICES: usize = 262_144;
const EPS: f64 = 1e-10;

#[derive(Clone, Copy)]
pub struct ContourChart {
    pub up: DVec3,
    pub east: DVec3,
    pub south: DVec3,
    pub radius: f64,
}
impl ContourChart {
    fn ray(self, p: DVec2) -> DVec3 {
        self.up * self.radius + self.east * p.x + self.south * p.y
    }
    fn project(self, d: DVec3) -> Option<DVec2> {
        let denom = d.dot(self.up);
        (denom > EPS)
            .then(|| DVec2::new(d.dot(self.east), d.dot(self.south)) * (self.radius / denom))
    }
}
#[derive(Clone, Copy)]
pub struct ContourCorner {
    pub base: Vec3,
    pub normal: Vec3,
    pub colour: Vec4,
    /// Existing coarse displaced shell position, used only at an unrefined seam.
    pub coarse_top: Vec3,
}
pub struct ContourSupport {
    pub min: DVec2,
    pub side: f64,
    pub corners: [ContourCorner; 4], // lower left, lower right, upper left, upper right
    pub coarse_edges: [bool; 4],     // left, right, back, front
    pub nominal_depth: f32,
}
#[derive(Default)]
pub struct ContourMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    // Area is in the preview tangent plane, not economy/reference-sphere area.
    pub clear_planar_m2: f64,
    pub covered_planar_m2: f64,
    pub scanned_cells: usize,
    pub rectangles: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum ContourError {
    InvalidInput,
    WorkLimit,
    /// Do not replace coarse geometry until the touching neighbor is refined.
    NeedRefinedNeighbor,
}
#[derive(Clone, Copy)]
struct Rect {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    depth: u8,
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b)
}
fn signed_area(p: &[DVec2]) -> f64 {
    if p.len() < 3 {
        return 0.;
    }
    let origin = p[0];
    p[1..]
        .windows(2)
        .map(|w| cross(w[0] - origin, w[1] - origin))
        .sum::<f64>()
        * 0.5
}
fn clip(p: &[DVec2], value: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
    let mut result = Vec::new();
    if p.is_empty() {
        return result;
    }
    let mut prev = *p.last().unwrap();
    let mut a = value(prev);
    for &next in p {
        let b = value(next);
        if (a >= 0.) != (b >= 0.) {
            result.push(prev.lerp(next, (a / (a - b)).clamp(0., 1.)));
        }
        if b >= 0. {
            result.push(next);
        }
        prev = next;
        a = b;
    }
    result
}
fn face_basis(face: FrostFace) -> [DVec3; 3] {
    let f = face.direction(0., 0.);
    let u = (face.direction(1., 0.) - f * 2f64.sqrt().recip()).normalize();
    let v = (face.direction(0., 1.) - f * 2f64.sqrt().recip()).normalize();
    [f, u, v]
}
fn square(s: &ContourSupport) -> [DVec2; 4] {
    let min = s.min;
    [
        min,
        min + DVec2::new(s.side, 0.),
        min + DVec2::splat(s.side),
        min + DVec2::new(0., s.side),
    ]
}
fn face_rectangles(
    surface: &FrostSurface,
    chart: ContourChart,
    support: &ContourSupport,
    face: FrostFace,
    shown: &mut impl FnMut(FrostCell, u8) -> u8,
    scanned: &mut usize,
) -> Result<Vec<Rect>, ContourError> {
    let [f, u, v] = face_basis(face);
    let mut p = square(support).to_vec();
    for axis in [f - u, f + u, f - v, f + v] {
        p = clip(&p, |q| chart.ray(q).dot(axis));
    }
    if signed_area(&p).abs() <= EPS {
        return Ok(Vec::new());
    }
    let n = surface.face_resolution();
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for q in p {
        let d = chart.ray(q);
        let denom = d.dot(f);
        if denom <= EPS {
            return Err(ContourError::InvalidInput);
        }
        let uv = DVec2::new(d.dot(u), d.dot(v)) / denom;
        let g = (uv + DVec2::ONE) * (0.5 * n as f64);
        lo = lo.min(g);
        hi = hi.max(g);
    }
    // A one-cell numerical margin is deliberately scanned but clipping removes it.
    let x0 = (lo.x.floor() - 1.).clamp(0., n as f64) as u32;
    let x1 = (hi.x.ceil() + 1.).clamp(0., n as f64) as u32;
    let y0 = (lo.y.floor() - 1.).clamp(0., n as f64) as u32;
    let y1 = (hi.y.ceil() + 1.).clamp(0., n as f64) as u32;
    let count = (x1 - x0) as usize * (y1 - y0) as usize;
    *scanned = scanned.checked_add(count).ok_or(ContourError::WorkLimit)?;
    if *scanned > MAX_SCANNED_CELLS {
        return Err(ContourError::WorkLimit);
    }
    // Stable row runs then exact vertical merge. A fully frozen meter therefore
    // produces one rectangle rather than thousands of tiny GPU triangles.
    let mut active: BTreeMap<(u32, u32, u8), Rect> = BTreeMap::new();
    let mut done = Vec::new();
    for y in y0..y1 {
        let mut next = BTreeMap::new();
        let mut from = x0;
        let mut depth = None;
        for x in x0..=x1 {
            let d = if x == x1 {
                None
            } else {
                let cell = FrostCell { face, x, y };
                let canonical = surface.frost_cell(cell).ok_or(ContourError::InvalidInput)?;
                // Animation can lag the canonical state but must never expose
                // earth ahead of it. (Monotonic heat, plus safe load/reset.)
                Some(shown(cell, canonical).max(canonical))
            };
            if d != depth {
                if let Some(depth) = depth {
                    let key = (from, x, depth);
                    let mut r = active.remove(&key).unwrap_or(Rect {
                        x0: from,
                        x1: x,
                        y0: y,
                        y1: y,
                        depth,
                    });
                    r.y1 = y + 1;
                    next.insert(key, r);
                }
                depth = d;
                from = x;
            }
        }
        done.extend(active.into_values());
        active = next;
    }
    done.extend(active.into_values());
    Ok(done)
}
fn rect_polygon(
    face: FrostFace,
    r: Rect,
    n: u32,
    chart: ContourChart,
) -> Result<Vec<DVec2>, ContourError> {
    let uv = |x: u32| -1. + 2. * x as f64 / n as f64;
    let coords = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    let mut p = Vec::with_capacity(4);
    for (x, y) in coords {
        p.push(
            chart
                .project(face.direction(uv(x), uv(y)))
                .ok_or(ContourError::InvalidInput)?,
        );
    }
    if signed_area(&p) < 0. {
        p.reverse();
    }
    Ok(p)
}
fn clip_to_support(mut p: Vec<DVec2>, s: &ContourSupport) -> Vec<DVec2> {
    let lo = s.min;
    let hi = lo + DVec2::splat(s.side);
    for (axis, limit, sign) in [(0, lo.x, 1.), (0, hi.x, -1.), (1, lo.y, 1.), (1, hi.y, -1.)] {
        p = clip(&p, |q| sign * (q[axis] - limit));
    }
    p
}
fn weights(s: &ContourSupport, p: DVec2, first: bool) -> [f32; 4] {
    let q = ((p - s.min) / s.side).clamp(DVec2::ZERO, DVec2::ONE);
    let (u, v) = (q.x as f32, q.y as f32);
    if first {
        [1. - u - v, u, v, 0.]
    } else {
        [0., 1. - v, 1. - u, u + v - 1.]
    }
}
fn coarse_edge(s: &ContourSupport, p: DVec2) -> bool {
    let q = (p - s.min) / s.side;
    (s.coarse_edges[0] && q.x.abs() < EPS)
        || (s.coarse_edges[1] && (q.x - 1.).abs() < EPS)
        || (s.coarse_edges[2] && q.y.abs() < EPS)
        || (s.coarse_edges[3] && (q.y - 1.).abs() < EPS)
}
fn sample(s: &ContourSupport, p: DVec2, first: bool, depth: u8) -> (Vec3, Vec3, Vec4, Vec3) {
    let w = weights(s, p, first);
    let blend = |a: [Vec3; 4]| a.into_iter().zip(w).map(|(v, t)| v * t).sum::<Vec3>();
    let base = blend(s.corners.map(|c| c.base));
    let normal = blend(s.corners.map(|c| c.normal)).normalize_or_zero();
    let colour = s
        .corners
        .iter()
        .zip(w)
        .map(|(c, t)| c.colour * t)
        .sum::<Vec4>()
        .with_w(1.);
    let top = if coarse_edge(s, p) {
        blend(s.corners.map(|c| c.coarse_top))
    } else {
        base + normal * (s.nominal_depth * depth as f32 / 255.)
    };
    (base, normal, colour, top)
}
fn push_vertex(
    mesh: &mut ContourMesh,
    p: DVec2,
    position: Vec3,
    normal: Vec3,
    colour: Vec4,
) -> Result<u32, ContourError> {
    if mesh.positions.len() >= MAX_VERTICES {
        return Err(ContourError::WorkLimit);
    }
    let i = mesh.positions.len() as u32;
    mesh.positions.push(position.to_array());
    mesh.normals.push(normal.to_array());
    mesh.colours.push(colour.with_w(1.).to_array());
    mesh.uv.push([(p.x * 0.25) as f32, (p.y * 0.25) as f32]);
    Ok(i)
}
fn emit(
    mesh: &mut ContourMesh,
    s: &ContourSupport,
    p: &[DVec2],
    first: bool,
    depth: u8,
    geometry: bool,
) -> Result<(), ContourError> {
    let area = signed_area(p).abs();
    if area <= EPS {
        return Ok(());
    }
    if depth == 0 {
        // Do not open an actual seam against an unchanged coarse shell.
        for &q in p {
            if coarse_edge(s, q) {
                let (base, _, _, top) = sample(s, q, first, depth);
                if (top - base).length() > 1e-6 {
                    return Err(ContourError::NeedRefinedNeighbor);
                }
            }
        }
        mesh.clear_planar_m2 += area;
        return Ok(());
    }
    mesh.covered_planar_m2 += area;
    if !geometry {
        // The native rounder needs the same area proof and guard as the
        // exact reference, but not a second set of top and skirt vertices.
        for &q in p {
            if coarse_edge(s, q) {
                let (base, _, _, top) = sample(s, q, first, depth);
                if (top - base).length() <= 1e-6 {
                    return Err(ContourError::NeedRefinedNeighbor);
                }
            }
        }
        return Ok(());
    }
    let mut ids = Vec::with_capacity(p.len());
    let mut values = Vec::with_capacity(p.len());
    for &q in p {
        let (base, n, c, top) = sample(s, q, first, depth);
        // A nonzero frost cell must not be forced flush to a clear coarse
        // neighbor; let caller refine the neighbor instead.
        if coarse_edge(s, q) && (top - base).length() <= 1e-6 {
            return Err(ContourError::NeedRefinedNeighbor);
        }
        ids.push(push_vertex(mesh, q, top, n, c)?);
        values.push((base, n, c, top));
    }
    for i in 1..ids.len() - 1 {
        // Positive signed x/z winding faces down in Bevy's Y-up convention.
        mesh.indices.extend([ids[0], ids[i + 1], ids[i]]);
    }
    // Close each opaque top polygon down to its exact earth support. Internal
    // equal-depth walls are concealed; exposed height steps cannot leak light.
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        if (p[j] - p[i]).length_squared() <= EPS * EPS {
            continue;
        }
        let (a, _, ca, ta) = values[i];
        let (b, _, cb, tb) = values[j];
        let side = (tb - ta).cross(a - ta).normalize_or_zero();
        let ai = push_vertex(mesh, p[i], a, side, ca)?;
        let bi = push_vertex(mesh, p[j], b, side, cb)?;
        let ti = push_vertex(mesh, p[i], ta, side, ca)?;
        let tj = push_vertex(mesh, p[j], tb, side, cb)?;
        mesh.indices.extend([ti, tj, ai, tj, bi, ai]);
    }
    Ok(())
}
/// Build only one caller-owned local micro cell. No global scanning or cache.
/// `shown` is the current interpolated byte for each exact canonical cell; pass
/// `|_, canonical| canonical` for settled state. Keep output material Opaque.
/// An error means retain the old opaque mesh and/or refine the touching neighbor.
pub fn build_micro_contour(
    surface: &FrostSurface,
    chart: ContourChart,
    support: &ContourSupport,
    shown: impl FnMut(FrostCell, u8) -> u8,
) -> Result<ContourMesh, ContourError> {
    visit(surface, chart, support, shown, true)
}

/// Collect canonical cells, clipping and neighbour validation only. The local
/// opaque shell reconstructs its rounded silhouette directly on the support.
pub fn inspect_micro_contour(
    surface: &FrostSurface,
    chart: ContourChart,
    support: &ContourSupport,
    shown: impl FnMut(FrostCell, u8) -> u8,
) -> Result<ContourMesh, ContourError> {
    visit(surface, chart, support, shown, false)
}

fn visit(
    surface: &FrostSurface,
    chart: ContourChart,
    support: &ContourSupport,
    mut shown: impl FnMut(FrostCell, u8) -> u8,
    geometry: bool,
) -> Result<ContourMesh, ContourError> {
    if !(support.side.is_finite()
        && support.side > 0.
        && support.min.is_finite()
        && support.nominal_depth.is_finite()
        && support.nominal_depth > 0.
        && chart.radius.is_finite()
        && chart.radius > 0.)
    {
        return Err(ContourError::InvalidInput);
    }
    let mut mesh = ContourMesh::default();
    for face in FrostFace::ALL {
        let rects = face_rectangles(
            surface,
            chart,
            support,
            face,
            &mut shown,
            &mut mesh.scanned_cells,
        )?;
        mesh.rectangles += rects.len();
        for r in rects {
            let p = clip_to_support(
                rect_polygon(face, r, surface.face_resolution(), chart)?,
                support,
            );
            if signed_area(&p).abs() <= EPS {
                continue;
            }
            let diagonal = |q: DVec2| support.side - (q - support.min).element_sum();
            let first = clip(&p, diagonal);
            let second = clip(&p, |q| -diagonal(q));
            emit(&mut mesh, support, &first, true, r.depth, geometry)?;
            emit(&mut mesh, support, &second, false, r.depth, geometry)?;
        }
    }
    let total = mesh.clear_planar_m2 + mesh.covered_planar_m2;
    if (total - support.side * support.side).abs() > 1e-6 * support.side * support.side {
        return Err(ContourError::InvalidInput);
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thaw::FINE_FACE_RESOLUTION;

    fn chart(up: DVec3) -> ContourChart {
        let east = if up.dot(DVec3::X).abs() > 0.99 {
            DVec3::Y
        } else {
            DVec3::X
        };
        let east = (east - up * east.dot(up)).normalize();
        ContourChart {
            up,
            east,
            south: east.cross(up).normalize(),
            radius: 2000.,
        }
    }
    fn support(min: DVec2, side: f64, slope: f32, edges: [bool; 4]) -> ContourSupport {
        let normal = Vec3::new(-slope, 1., 0.).normalize();
        let corners = [
            min,
            min + DVec2::new(side, 0.),
            min + DVec2::new(0., side),
            min + DVec2::splat(side),
        ]
        .map(|p| {
            let base = Vec3::new(p.x as f32, p.x as f32 * slope, p.y as f32);
            ContourCorner {
                base,
                normal,
                colour: Vec4::ONE,
                coarse_top: base + normal * 0.15,
            }
        });
        ContourSupport {
            min,
            side,
            corners,
            coarse_edges: edges,
            nominal_depth: 0.15,
        }
    }
    fn expected_clear(surface: &FrostSurface) -> f64 {
        // At face center the chart is identical to canonical gnomonic axes.
        let n = surface.face_resolution();
        let mid = n / 2;
        let zeros = (mid - 32..mid + 32)
            .flat_map(|y| {
                (mid - 32..mid + 32).map(move |x| FrostCell {
                    face: FrostFace::PosY,
                    x,
                    y,
                })
            })
            .filter(|&cell| surface.frost_cell(cell) == Some(0))
            .count();
        zeros as f64 * (4000. / n as f64).powi(2)
    }
    #[test]
    fn actual_breath_geometry_exact_clear_and_bounded() {
        let chart = chart(DVec3::Y);
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let radius = (0.01 / std::f64::consts::PI).sqrt();
        let delta = s
            .apply_budgeted_disc(chart.ray(DVec2::ZERO), radius, 0.01)
            .unwrap();
        let support = support(DVec2::splat(-0.5), 1., 0., [true; 4]);
        let mesh = build_micro_contour(&s, chart, &support, |_, f| f).unwrap();
        let exact = expected_clear(&s);
        assert!(delta.newly_thawed_m2 > 0.0099 && delta.newly_thawed_m2 <= 0.01);
        assert!((mesh.clear_planar_m2 - exact).abs() < 1e-8);
        assert!(mesh.clear_planar_m2 > 0.004 && mesh.clear_planar_m2 <= 0.010001);
        assert!(mesh.positions.len() < 5000 && mesh.scanned_cells < 6000);
        assert!(mesh.colours.iter().all(|c| c[3] == 1.));
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len())
        );
        // At full displayed frost the geometry lags correctly with no hole;
        // zero reported for every sample cannot reveal unsupported area.
        let delayed = build_micro_contour(&s, chart, &support, |_, _| 255).unwrap();
        assert_eq!(delayed.clear_planar_m2, 0.);
        let prematurely_zero = build_micro_contour(&s, chart, &support, |_, _| 0).unwrap();
        assert!((prematurely_zero.clear_planar_m2 - exact).abs() < 1e-8);
        println!(
            "BREATH actual={:.9} fully_clear={:.9} positions={} canonical_scans={} merged_rectangles={}",
            delta.newly_thawed_m2,
            exact,
            mesh.positions.len(),
            mesh.scanned_cells,
            mesh.rectangles
        );
    }

    #[test]
    fn overlapping_breath_and_slope_preserve_support() {
        let chart = chart(DVec3::Y);
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let r = (0.01 / std::f64::consts::PI).sqrt();
        s.apply_budgeted_disc(chart.ray(DVec2::ZERO), r, 0.01)
            .unwrap();
        let p = support(DVec2::splat(-0.5), 1., 0.4, [true; 4]);
        let before = build_micro_contour(&s, chart, &p, |_, f| f).unwrap();
        s.apply_budgeted_disc(chart.ray(DVec2::new(0.06, 0.)), r, 0.01)
            .unwrap();
        let after = build_micro_contour(&s, chart, &p, |_, f| f).unwrap();
        assert!(after.clear_planar_m2 > before.clear_planar_m2);
        assert!((after.clear_planar_m2 - expected_clear(&s)).abs() < 1e-8);
        let n = p.corners[0].normal;
        for xyz in after.positions {
            let v = Vec3::from_array(xyz);
            let d = n.dot(v);
            assert!(d >= -2e-6 && d <= 0.150002);
        }
        let untouched = build_micro_contour(
            &s,
            chart,
            &support(DVec2::new(2., 2.), 1., 0.4, [true; 4]),
            |_, f| f,
        )
        .unwrap();
        assert!(untouched.clear_planar_m2 == 0. && untouched.rectangles == 1);
        assert!(untouched.positions.len() < 40);
    }

    #[test]
    fn seam_shared_area_and_coarse_guard() {
        let chart = chart(DVec3::Y);
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let r = (0.01 / std::f64::consts::PI).sqrt();
        s.apply_budgeted_disc(chart.ray(DVec2::ZERO), r, 0.01)
            .unwrap();
        let left = support(DVec2::new(-1., -0.5), 1., 0., [true, false, true, true]);
        let right = support(DVec2::new(0., -0.5), 1., 0., [false, true, true, true]);
        let l = build_micro_contour(&s, chart, &left, |_, f| f).unwrap();
        let r = build_micro_contour(&s, chart, &right, |_, f| f).unwrap();
        assert!((l.clear_planar_m2 + r.clear_planar_m2 - expected_clear(&s)).abs() < 1e-8);
        let bad = support(DVec2::new(0., -0.5), 1., 0., [true, true, true, true]);
        assert!(matches!(
            build_micro_contour(&s, chart, &bad, |_, f| f),
            Err(ContourError::NeedRefinedNeighbor)
        ));
        // A shared ordinary coarse edge lies on the exact line between existing
        // displaced endpoints, including varying coarse height.
        let mut frozen = support(DVec2::new(2., 2.), 1., 0.4, [true; 4]);
        frozen.corners[2].coarse_top = frozen.corners[2].base + Vec3::Y * 0.09;
        let m = build_micro_contour(&s, chart, &frozen, |_, f| f).unwrap();
        for corner in frozen.corners {
            assert!(
                m.positions
                    .iter()
                    .any(|&v| Vec3::from_array(v).distance(corner.coarse_top) < 2e-6)
            );
        }
    }

    #[test]
    fn face_seam_and_work_cap() {
        let ch = chart(DVec3::new(1., 1., 0.).normalize());
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        s.apply_budgeted_disc(ch.ray(DVec2::ZERO), 0.056418958, 0.01)
            .unwrap();
        let p = support(DVec2::splat(-0.5), 1., 0., [true; 4]);
        let m = build_micro_contour(&s, ch, &p, |_, f| f).unwrap();
        assert!((m.clear_planar_m2 + m.covered_planar_m2 - 1.).abs() < 1e-8);
        assert!(m.clear_planar_m2 > 0.004 && m.clear_planar_m2 <= 0.010001);
        let too_large = support(DVec2::ZERO, 20., 0., [false; 4]);
        assert!(matches!(
            build_micro_contour(&s, ch, &too_large, |_, f| f),
            Err(ContourError::WorkLimit)
        ));
    }
}
