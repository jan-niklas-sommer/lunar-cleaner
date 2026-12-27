//! E227-R4 shared, conservative reconstruction of actual quantized radial ice.
//! No field/store/mass/melt/payment mutation. A local 8-triangle fan rounds
//! the old cardinal step *inside* the occupied high column. An empty column
//! remains bed, a center keeps its exact stored depth, shared edited nodes
//! are identical for the adjacent cells, and no new ice appears in a hole.
//! The operator is bounded and deterministic; no screen LOD or camera enters.
use super::{
    grid::PlanetGrid,
    patch::{CELL_M, PATCH_CELLS, PatchKey, cell_center},
    volume_round::VolumeRound,
};
use crate::{balancing::strata::MaterialId, session::types::HexId};
use bevy::math::{DVec2, DVec3};
use std::sync::OnceLock;

/// Review-only gate. Both actual mesh and physical query use this exact flag.
/// Keep the accepted default until the combined native/contact QA is green.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("EISPLANET_E227_SMOOTH").is_ok_and(|v| v == "1"))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnPoint {
    pub ground_radius_m: f64,
    pub outer_radius_m: f64,
    pub material: Option<MaterialId>,
    pub edited: bool,
}
impl ColumnPoint {
    fn depth_m(self) -> Option<f64> {
        if !self.ground_radius_m.is_finite()
            || !self.outer_radius_m.is_finite()
            || self.ground_radius_m <= 0.
            || self.outer_radius_m + 1e-8 < self.ground_radius_m
        {
            return None;
        }
        // Both MeshSource and exact volume sample obtain an integer depth
        // above the actual bed. Canonicalize the floating subtraction so
        // physically identical adjoining node radii cannot differ in ulps.
        let mm = ((self.outer_radius_m - self.ground_radius_m) * 1000.).round();
        (mm.is_finite() && mm >= 0. && mm <= f64::from(u32::MAX)).then_some(mm / 1000.)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothColumn {
    pub ground_radius_m: f64,
    pub outer_radius_m: f64,
    pub material: Option<MaterialId>,
    pub smoothed: bool,
}
impl SmoothColumn {
    fn exact(p: ColumnPoint) -> Option<Self> {
        p.depth_m()?;
        Some(Self {
            ground_radius_m: p.ground_radius_m,
            outer_radius_m: p.outer_radius_m,
            material: p.material,
            smoothed: false,
        })
    }
}
/// Center, SW, S, SE, E, NE, N, NW, W. Every 45-degree triangle has
/// one center, one cardinal edge-midpoint and one corner. Query `depth_at`
/// is the exact piecewise-linear interpolation of this same fan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanCell {
    pub depths_m: [f64; 9],
    pub smoothed: bool,
    /// SW, SE, NE, NW. True switches the two triangles' diagonal from
    /// center-corner to edge-midpoint/edge-midpoint: the outer wedge is
    /// exactly bed on a genuine convex zero-depth outline.
    pub cut_corners: [bool; 4],
}
impl FanCell {
    pub fn depth_at(&self, uv: DVec2) -> Option<f64> {
        let (corner, edge, a, b) = fan_weights(uv)?;
        Some(if self.is_cut_corner(corner) {
            cut_blend(self.depths_m[0], a, b)
        } else {
            blend(
                self.depths_m[0],
                self.depths_m[edge],
                self.depths_m[corner],
                a,
                b,
            )
        })
    }
    pub fn is_cut_corner(&self, corner_index: usize) -> bool {
        match corner_index {
            1 | 3 | 5 | 7 => self.cut_corners[corner_index / 2],
            _ => false,
        }
    }
}
// Do not invent a chart outside its real editable cell: near a clipped
// pentagon/hex seam the original exact step/wall remains a shared fallback.
pub fn is_fan_cell(grid: &PlanetGrid, hex: HexId, x: i32, y: i32) -> bool {
    if hex.0 as usize >= grid.len()
        || x == i32::MIN
        || x == i32::MAX
        || y == i32::MIN
        || y == i32::MAX
    {
        return false;
    }
    (-1..=1).all(|dy| {
        (-1..=1).all(|dx| {
            grid.hex_at_from(hex, grid.from_local(hex, cell_center(x + dx, y + dy))) == hex
        })
    })
}
const OFFSETS: [(i32, i32); 9] = [
    (0, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
];
fn fan_weights(uv: DVec2) -> Option<(usize, usize, f64, f64)> {
    if !uv.is_finite() || uv.x < -1e-8 || uv.y < -1e-8 || uv.x > 1. + 1e-8 || uv.y > 1. + 1e-8 {
        return None;
    }
    let p = uv.clamp(DVec2::ZERO, DVec2::ONE) * 2. - DVec2::ONE;
    let (corner, edge) = match (p.x >= 0., p.y >= 0., p.x.abs() >= p.y.abs()) {
        (false, false, true) => (1, 8),
        (false, false, false) => (1, 2),
        (true, false, true) => (3, 4),
        (true, false, false) => (3, 2),
        (true, true, true) => (5, 4),
        (true, true, false) => (5, 6),
        (false, true, true) => (7, 8),
        (false, true, false) => (7, 6),
    };
    let u = p.x.abs();
    let v = p.y.abs();
    Some((corner, edge, u.max(v), u.min(v)))
}
fn blend(c: f64, e: f64, h: f64, a: f64, b: f64) -> f64 {
    // Difference form preserves a flat center exactly and never goes below
    // the lowest real contributor or above the actual occupied center.
    (c + (e - c) * (a - b) + (h - c) * b).clamp(c.min(e).min(h), c)
}
fn cut_blend(c: f64, a: f64, b: f64) -> f64 {
    (c * (1. - a - b).max(0.)).clamp(0., c)
}
fn min_edited(own: f64, others: &[(f64, bool)], own_edited: bool) -> f64 {
    if own_edited || others.iter().any(|a| a.1) {
        others.iter().fold(own, |depth, p| depth.min(p.0))
    } else {
        own
    }
}
/// Cached mesh path: the sampler owns exact (hex,x,y) columns. Only a fixed
/// 3×3 real stencil is read; the returned fan never contains virtual ice.
pub fn fan_cell_with(
    grid: &PlanetGrid,
    hex: HexId,
    x: i32,
    y: i32,
    mut sample: impl FnMut(i32, i32) -> Option<ColumnPoint>,
) -> Option<FanCell> {
    let p = sample(x, y)?;
    let c = p.depth_m()?;
    if c == 0. || !is_fan_cell(grid, hex, x, y) {
        return Some(FanCell {
            depths_m: [c; 9],
            smoothed: false,
            cut_corners: [false; 4],
        });
    }
    let mut q = [(c, p.edited); 9];
    for (i, (dx, dy)) in OFFSETS.into_iter().enumerate().skip(1) {
        let v = sample(x.checked_add(dx)?, y.checked_add(dy)?)?;
        q[i] = (v.depth_m()?, v.edited);
    }
    let mut nodes = [c; 9];
    for i in [2, 4, 6, 8] {
        nodes[i] = min_edited(c, &[q[i]], p.edited);
    }
    for (i, a, b) in [(1, 8, 2), (3, 2, 4), (5, 4, 6), (7, 6, 8)] {
        nodes[i] = min_edited(c, &[q[i], q[a], q[b]], p.edited);
    }
    let cut_corners = [(1, 8, 2), (3, 2, 4), (5, 4, 6), (7, 6, 8)]
        .map(|(i, a, b)| c > 0. && nodes[i] == 0. && nodes[a] == 0. && nodes[b] == 0.);
    Some(FanCell {
        smoothed: nodes.iter().any(|&v| v != c),
        depths_m: nodes,
        cut_corners,
    })
}
/// Explicit cell/UV path, also useful to a mesh at an exact shared lattice
/// vertex whose owning cell would otherwise be numerically ambiguous. Only
/// four center samples (one quadrant) plus the real bed at the query are
/// used; the exact same `blend` and incident-min rules as `fan_cell_with`.
pub fn reconstruct_cell_with(
    grid: &PlanetGrid,
    hex: HexId,
    x: i32,
    y: i32,
    uv: DVec2,
    mut sample: impl FnMut(DVec3) -> Option<ColumnPoint>,
) -> Option<SmoothColumn> {
    let (corner, edge, a, b) = fan_weights(uv)?;
    let queried = grid.from_local(
        hex,
        (DVec2::new(f64::from(x), f64::from(y)) + uv.clamp(DVec2::ZERO, DVec2::ONE)) * CELL_M,
    );
    let actual = sample(queried)?;
    // Exact fallback never evaluates an invalid neighbor chart. In this
    // deliberate case the old column step is shared with the fallback mesh.
    if !is_fan_cell(grid, hex, x, y) {
        return SmoothColumn::exact(actual);
    }
    eligible_with(grid, hex, x, y, corner, edge, a, b, actual, sample)
}
fn eligible_with(
    grid: &PlanetGrid,
    hex: HexId,
    x: i32,
    y: i32,
    corner: usize,
    edge: usize,
    a: f64,
    b: f64,
    actual: ColumnPoint,
    mut sample: impl FnMut(DVec3) -> Option<ColumnPoint>,
) -> Option<SmoothColumn> {
    let mut point = |i: usize| {
        let (dx, dy) = OFFSETS[i];
        let p = sample(grid.from_local(hex, cell_center(x.checked_add(dx)?, y.checked_add(dy)?)))?;
        Some((p.depth_m()?, p.edited, p.material))
    };
    let (c, changed, material) = point(0)?;
    if c == 0. || a == 0. {
        return Some(SmoothColumn {
            ground_radius_m: actual.ground_radius_m,
            outer_radius_m: actual.ground_radius_m + c,
            material,
            smoothed: false,
        });
    }
    let (ex, ey) = OFFSETS[edge];
    let (cx, cy) = OFFSETS[corner];
    let opposite = OFFSETS
        .iter()
        .position(|&(dx, dy)| dx == cx - ex && dy == cy - ey)?;
    let e = point(edge)?;
    let o = point(opposite)?;
    let h = point(corner)?;
    let edge_depth = min_edited(c, &[(e.0, e.1)], changed);
    let opposite_depth = min_edited(c, &[(o.0, o.1)], changed);
    let corner_depth = min_edited(c, &[(e.0, e.1), (o.0, o.1), (h.0, h.1)], changed);
    let depth = if edge_depth == 0. && opposite_depth == 0. && corner_depth == 0. {
        cut_blend(c, a, b)
    } else {
        blend(c, edge_depth, corner_depth, a, b)
    };
    Some(SmoothColumn {
        ground_radius_m: actual.ground_radius_m,
        outer_radius_m: actual.ground_radius_m + depth,
        material,
        smoothed: depth != c,
    })
}
/// Direction owner is selected by the actual world grid, not the visible
/// patch owner. The shared fan is independent of render resolution/streaming.
pub fn reconstruct_with(
    grid: &PlanetGrid,
    dir: DVec3,
    mut sample: impl FnMut(DVec3) -> Option<ColumnPoint>,
) -> Option<SmoothColumn> {
    let dir = dir.try_normalize()?;
    let hex = grid.hex_at(dir);
    let xy = grid.to_local(hex, dir) / CELL_M;
    if !xy.is_finite() || xy.abs().max_element() > f64::from(i32::MAX - 2) {
        return None;
    }
    let base = xy.floor();
    let (x, y) = (base.x as i32, base.y as i32);
    // The true `sample_at` chooses a nearest valid clipped center, not an
    // invented grid cell. Preserve that exact fallback at the chart border.
    let actual = sample(dir)?;
    if !is_fan_cell(grid, hex, x, y) {
        return SmoothColumn::exact(actual);
    }
    let (corner, edge, a, b) = fan_weights(xy - base)?;
    eligible_with(grid, hex, x, y, corner, edge, a, b, actual, sample)
}
/// Potential actual E97 samples of the selected fan quadrant. Even if the
/// current quadrant is still flat and the sparse fast path skipped sampling,
/// a future edit to one of these exact cells can change its support. A traced
/// parked-contact cache records these local stamps, not an entire field.
pub(crate) fn fan_dependency_directions(grid: &PlanetGrid, dir: DVec3) -> Option<[DVec3; 4]> {
    let dir = dir.try_normalize()?;
    let hex = grid.hex_at(dir);
    let xy = grid.to_local(hex, dir) / CELL_M;
    if !xy.is_finite() || xy.abs().max_element() > f64::from(i32::MAX - 2) {
        return None;
    }
    let base = xy.floor();
    let (x, y) = (base.x as i32, base.y as i32);
    if !is_fan_cell(grid, hex, x, y) {
        return None;
    }
    let (corner, edge, a, _) = fan_weights(xy - base)?;
    if a == 0. {
        return None;
    }
    let (ex, ey) = OFFSETS[edge];
    let (cx, cy) = OFFSETS[corner];
    let opposite = OFFSETS
        .iter()
        .position(|&(dx, dy)| dx == cx - ex && dy == cy - ey)?;
    Some([0, edge, opposite, corner].map(|i| {
        let (dx, dy) = OFFSETS[i];
        grid.from_local(hex, cell_center(x + dx, y + dy))
    }))
}

fn actual_point(grid: &PlanetGrid, volume: &VolumeRound, dir: DVec3) -> Option<ColumnPoint> {
    let bed = volume.relief.ground_radius(dir)?;
    let base = volume.strata.baseline(grid, &volume.relief);
    let c = volume.excavation.sample_at(grid, &base, dir).ok()?;
    Some(ColumnPoint {
        ground_radius_m: bed,
        outer_radius_m: bed + c.remaining_m(),
        material: c.exposed(),
        edited: c.cell.removed_mm != 0,
    })
}
/// Pure real E97 source, independent of review environment. Callers select
/// whether to use the result using `enabled()` or an explicit test policy.
pub fn reconstruct(grid: &PlanetGrid, volume: &VolumeRound, dir: DVec3) -> Option<SmoothColumn> {
    let dir = dir.try_normalize()?;
    let actual = actual_point(grid, volume, dir)?;
    // Empty cells can never gain ice. Unchanged neighborhoods cannot be
    // affected by the fan, even if a distant patch of the field was melted.
    // Only up to four sparse patch-presence checks for this true 3x3 stencil.
    if actual.depth_m()? == 0. {
        return SmoothColumn::exact(actual);
    }
    let hex = grid.hex_at(dir);
    let xy = grid.to_local(hex, dir) / CELL_M;
    if !xy.is_finite() || xy.abs().max_element() > f64::from(i32::MAX - 2) {
        return None;
    }
    let base = xy.floor();
    let (x, y) = (base.x as i32, base.y as i32);
    if !actual.edited {
        let n = PATCH_CELLS as i32;
        let corners = [
            ((x - 1).div_euclid(n), (y - 1).div_euclid(n)),
            ((x - 1).div_euclid(n), (y + 1).div_euclid(n)),
            ((x + 1).div_euclid(n), (y - 1).div_euclid(n)),
            ((x + 1).div_euclid(n), (y + 1).div_euclid(n)),
        ];
        let changed = corners.into_iter().any(|(px, py)| {
            i16::try_from(px)
                .ok()
                .zip(i16::try_from(py).ok())
                .is_some_and(|(x, y)| {
                    volume
                        .excavation
                        .depth()
                        .patch_has_changes(PatchKey { hex, x, y })
                })
        });
        if !changed {
            return SmoothColumn::exact(actual);
        }
    }
    if !is_fan_cell(grid, hex, x, y) {
        return SmoothColumn::exact(actual);
    }
    let (corner, edge, a, b) = fan_weights(xy - base)?;
    eligible_with(grid, hex, x, y, corner, edge, a, b, actual, |d| {
        actual_point(grid, volume, d)
    })
}
/// A tiny numeric/subcell assist only for an already-supported class. Never
/// a climb beyond the authored step scale, and zero when no step is allowed.
pub fn step_assist_m(class_step_m: f64) -> f64 {
    if class_step_m.is_finite() && class_step_m > 0. {
        (CELL_M * 0.25).min(class_step_m * 0.025)
    } else {
        0.
    }
}
/// Same radial height operator at four nearby physical samples, for finite
/// outward contour normals at true fan interiors or edited irregularities.
/// Unit, outward, no screen-space gradient or fake wall direction.
pub fn normal_with(
    grid: &PlanetGrid,
    dir: DVec3,
    mut sample: impl FnMut(DVec3) -> Option<SmoothColumn>,
) -> Option<DVec3> {
    let dir = dir.try_normalize()?;
    let u = dir.any_orthonormal_vector();
    let v = dir.cross(u);
    let (s, c) = (CELL_M * 0.1 / grid.radius()).sin_cos();
    let mut body = |axis: DVec3| -> Option<DVec3> {
        let d = (dir * c + axis * s).normalize();
        Some(d * sample(d)?.outer_radius_m)
    };
    let x = body(u)? - body(-u)?;
    let y = body(v)? - body(-v)?;
    let n = x.cross(y).try_normalize()?;
    Some(if n.dot(dir) >= 0. { n } else { -n })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{GeneratorVersion, ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{
            excavation::VolumeHit,
            surface_query::{
                ContactKind, DepthSurface, RadialSurface, raycast, segment_cast, walk_support,
            },
        },
        save::format_v4::VolumeSave,
        session::types::{Cause, HitShape, PlayerId, SurfaceHit},
        tools::thermal::ThermalHit,
    };
    fn point(ground: f64, depth: f64, edited: bool) -> ColumnPoint {
        ColumnPoint {
            ground_radius_m: ground,
            outer_radius_m: ground + depth,
            material: (depth > 0.).then_some(MaterialId::Ice),
            edited,
        }
    }
    #[test]
    fn e227_r4_fan_has_shared_edited_edges_and_corners_no_virtual_fill() {
        let grid = PlanetGrid::new(2000., 10000.);
        let hex = HexId(0);
        assert!(is_fan_cell(&grid, hex, 0, 0));
        let get = |x: i32, y: i32| {
            Some(if (x, y) == (1, 0) {
                point(2000., 0., true)
            } else if (x, y) == (0, 1) {
                point(2000., 2., true)
            } else {
                point(2000., 4., false)
            })
        };
        let a = fan_cell_with(&grid, hex, 0, 0, get).unwrap();
        let b = fan_cell_with(&grid, hex, 1, 0, get).unwrap();
        let c = fan_cell_with(&grid, hex, 0, 1, get).unwrap();
        assert_eq!(a.depths_m[0], 4.);
        assert_eq!(a.depths_m[4], 0.);
        assert_eq!(a.depths_m[5], 0.);
        assert_eq!(a.depths_m[6], 2.);
        assert_eq!(b.depths_m, [0.; 9]);
        assert_eq!(a.depths_m[6], c.depths_m[2]);
        assert_eq!(a.depths_m[5], c.depths_m[3]);
        for n in 0..=32 {
            let t = f64::from(n) / 32.;
            assert_eq!(a.depth_at(DVec2::new(1., t)), b.depth_at(DVec2::new(0., t)));
            for m in 0..=32 {
                let v = a.depth_at(DVec2::new(t, f64::from(m) / 32.)).unwrap();
                assert!((0.0..=4.0).contains(&v));
            }
        }
        let legacy = fan_cell_with(&grid, hex, 0, 0, |x, _| {
            Some(point(2000., if x > 0 { 1. } else { 4. }, false))
        })
        .unwrap();
        assert!(!legacy.smoothed);
        assert_eq!(legacy.depths_m, [4.; 9]);
        let cut = fan_cell_with(&grid, hex, 0, 0, |x, y| {
            Some(if (x, y) == (1, 0) || (x, y) == (0, 1) {
                point(2000., 0., true)
            } else {
                point(2000., 4., false)
            })
        })
        .unwrap();
        assert!(cut.is_cut_corner(5));
        assert_eq!(cut.depth_at(DVec2::new(0.9, 0.9)), Some(0.));
        assert!(cut.depth_at(DVec2::new(0.55, 0.55)).unwrap() > 0.);
        assert_eq!(step_assist_m(0.), 0.);
        assert!(step_assist_m(0.35) <= CELL_M * 0.25);
    }
    #[test]
    fn e227_r4_real_seed42_basin_rim_patch_fan_queries_preserve_exact_paid_mass() {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let base = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &base).unwrap();
        let mut wallet = Ledger::default();
        // Bounded real cut at the accepted R3 native basin's same seed and
        // rim neighborhood, aligned to a real 64-cell patch seam. The full
        // multi-meter basin has its own existing native/mesh witness; this
        // keeps the extra physics test local, not another wide render case.
        let basin =
            DVec3::new(0.20172624326661615, 0.859455942222168, 0.4697254582801995).normalize();
        let rim = crate::tools::use_tool::travel(
            basin,
            basin.any_orthonormal_vector(),
            7.245405,
            grid.radius(),
        );
        let h = grid.hex_at(rim);
        let p = grid.to_local(h, rim) / CELL_M;
        let px = (p.x / 64.).round() as i32 * 64;
        let py = p.y.round() as i32;
        let (x, y) = (-128..=128)
            .step_by(4)
            .flat_map(|dy| [-64, 0, 64].map(move |dx| (px + dx, py + dy)))
            .find(|&(x, y)| {
                is_fan_cell(&grid, h, x, y)
                    && is_fan_cell(&grid, h, x - 4, y)
                    && is_fan_cell(&grid, h, x + 4, y)
            })
            .expect("local real interior patch-seam on basin chart");
        let center = grid.from_local(h, cell_center(x, y));
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 8_000_000_000,
        };
        let (_, receipt) = volume
            .process(
                &grid,
                &values,
                &mut wallet,
                &[VolumeHit {
                    thermal,
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center,
                            radius_m: CELL_M * 2.7,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                }],
            )
            .unwrap();
        assert!(receipt.is_some());
        assert!(
            volume.excavation.depth().changed_keys_in_hex(h).count() >= 2,
            "actual cut crosses patch seam"
        );
        let exact = DepthSurface::with_smoothing(&grid, &volume, false);
        let smooth = DepthSurface::with_smoothing(&grid, &volume, true);
        let vehicle = crate::vehicles::terrain_contact::VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let saved = VolumeSave::from_excavation(
            &volume.profile,
            &volume.excavation,
            &volume.accounting,
            volume.simulation_tick,
        )
        .unwrap();
        let money = wallet.earned.to_bits();
        let dirty = volume.net_dirty.clone();
        let removed = volume.removed_m3().to_bits();
        let mut adjusted = 0usize;
        let mut zero_cuts = 0usize;
        let mut pairs = Vec::new();
        let sample = |d| actual_point(&grid, &volume, d);
        for cy in y - 5..=y + 5 {
            for cx in x - 5..=x + 5 {
                if !is_fan_cell(&grid, h, cx, cy) {
                    continue;
                }
                let fan = fan_cell_with(&grid, h, cx, cy, |a, b| {
                    sample(grid.from_local(h, cell_center(a, b)))
                })
                .unwrap();
                adjusted += usize::from(fan.smoothed);
                zero_cuts += fan.cut_corners.into_iter().filter(|v| *v).count();
                for (dx, dy) in [(0, 1), (1, 0)] {
                    let n = fan_cell_with(&grid, h, cx + dx, cy + dy, |a, b| {
                        sample(grid.from_local(h, cell_center(a, b)))
                    })
                    .unwrap();
                    if fan.depths_m[0] == 0. && n.depths_m[0] > 0.3 && n.smoothed {
                        pairs.push((cx, cy, cx + dx, cy + dy));
                    }
                }
                for iy in 0..=4 {
                    for ix in 0..=4 {
                        let uv = DVec2::new(f64::from(ix) / 4., f64::from(iy) / 4.);
                        let q = reconstruct_cell_with(&grid, h, cx, cy, uv, sample).unwrap();
                        let f = fan.depth_at(uv).unwrap();
                        assert!(
                            (q.outer_radius_m - q.ground_radius_m - f).abs() < 2e-9,
                            "renderer/query fan drift"
                        );
                        assert!(f <= fan.depths_m[0] + 1e-12, "cannot invent ice");
                        if ix > 0 && ix < 4 && iy > 0 && iy < 4 {
                            let dir = grid.from_local(
                                h,
                                (DVec2::new(f64::from(cx), f64::from(cy)) + uv) * CELL_M,
                            );
                            let real = reconstruct(&grid, &volume, dir).unwrap();
                            assert!((real.outer_radius_m - q.outer_radius_m).abs() < 2e-7);
                            assert!(
                                real.outer_radius_m <= exact.outer_radius_m(dir).unwrap() + 2e-9
                            );
                            assert_eq!(
                                smooth.outer_radius_m(dir).unwrap().to_bits(),
                                real.outer_radius_m.to_bits()
                            );
                            let support = vehicle.sample_continuous(dir).unwrap();
                            assert_eq!(
                                support.terrain_radius_m.to_bits(),
                                real.outer_radius_m.to_bits()
                            );
                            assert_eq!(
                                support.cleared,
                                actual_point(&grid, &volume, dir)
                                    .unwrap()
                                    .material
                                    .is_none()
                            );
                        }
                    }
                }
            }
        }
        assert!(
            adjusted > 0,
            "actual changed contour needs reconstructed fans"
        );
        assert!(
            zero_cuts > 0,
            "actual circular cut needs a conservative zero-depth corner wedge"
        );
        let (lx, ly, hx, hy) = pairs
            .into_iter()
            .next()
            .expect("actual exposed low-high deep rim pair");
        let low = grid.from_local(h, cell_center(lx, ly));
        let high = grid.from_local(h, cell_center(hx, hy));
        let lo = exact.outer_radius_m(low).unwrap();
        let hi = exact.outer_radius_m(high).unwrap();
        let middle = (lo + hi) * 0.5;
        let start = low * middle;
        let end = high * middle;
        let old = segment_cast(&exact, start, end)
            .unwrap()
            .expect("legacy cardinal wall");
        assert_eq!(old.kind, ContactKind::Wall);
        let hit = segment_cast(&smooth, start, end)
            .unwrap()
            .expect("true shared smooth wall");
        assert!(
            (hit.point.length() - smooth.outer_radius_m(hit.direction).unwrap()).abs() < 0.002,
            "finite physical ray must meet shared fan not fake plane"
        );
        assert!(hit.distance_m > 0. && hit.distance_m < start.distance(end));
        let upper = raycast(&smooth, high * (hi + 1.), -high, 2.)
            .unwrap()
            .unwrap();
        assert_eq!(upper.kind, ContactKind::Surface);
        assert!((upper.point.length() - hi).abs() < 1e-6);
        let normal = normal_with(&grid, hit.direction, |d| reconstruct(&grid, &volume, d)).unwrap();
        assert!((normal.length() - 1.).abs() < 1e-8 && normal.dot(hit.direction) >= 0.);
        assert!(
            walk_support(&smooth, low * lo, high, true, 0.25, 0., 0.05)
                .unwrap()
                .blocked,
            "actual deep wall must remain impassable"
        );
        // True hex boundary is the deliberate unchanged fallback, not an
        // invalid mixed-chart interpolation; check both sides of one edge.
        let corners = grid.corners(h);
        let seam = (corners[0] + corners[1]).normalize();
        let tangent = (grid.center(h) - seam * grid.center(h).dot(seam)).normalize();
        for m in [-0.001_f64, 0.001_f64] {
            let (s, c) = (m / grid.radius()).sin_cos();
            let dir = (seam * c + tangent * s).normalize();
            let owner = grid.hex_at(dir);
            let xy = (grid.to_local(owner, dir) / CELL_M).floor();
            assert!(!is_fan_cell(&grid, owner, xy.x as i32, xy.y as i32));
            assert!(
                (smooth.outer_radius_m(dir).unwrap() - exact.outer_radius_m(dir).unwrap()).abs()
                    < 2e-9
            );
        }
        let after = VolumeSave::from_excavation(
            &volume.profile,
            &volume.excavation,
            &volume.accounting,
            volume.simulation_tick,
        )
        .unwrap();
        assert_eq!(after, saved);
        assert_eq!(wallet.earned.to_bits(), money);
        assert_eq!(volume.removed_m3().to_bits(), removed);
        assert_eq!(volume.net_dirty, dirty);
        println!(
            "E227-R4 seed42 bounded real basin rim: {adjusted} altered fan cells, old wall {:.9}m -> shared contact {:.9}m; exact changed mass/paid masks and hex fallback",
            old.distance_m, hit.distance_m
        );
    }
}
