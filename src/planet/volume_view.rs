//! E99 volume mesh and material. Existing flat-world renderer remains the
//! only renderer for legacy saves. A volume round must use one background
//! mesh per field with fine-owned rectangles omitted, plus exact patch meshes.
//! Query geometry through E95/E96/E97, never derive thickness from a color.
use super::{
    depth_store::{Baseline, Column, DepthCell, Layer},
    excavation::ExcavationWorld,
    grid::PlanetGrid,
    patch::{CELL_M, PATCH_CELLS, PATCH_M, PatchKey, cell_center},
    relief::ReliefWorld,
    smooth_surface::{self, ColumnPoint, FanCell},
    strata::StrataWorld,
};
use crate::session::types::HexId;
use bevy::{
    asset::RenderAssetUsages,
    math::{DVec2, DVec3},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
};
use std::collections::{BTreeSet, HashMap};

pub const BED_MATERIAL: u8 = 8;
const GROUP_PATCHES: i32 = 4;
// Refine a bounded subset of non-exact changed patches in each near field.
// A 0.2m/0.4m grid is far cheaper than a full 2.5cm mesh; preserve actual
// sub-patch cut silhouettes instead of painting a whole 6.4m group bare.
const MAX_COARSE_CHANGED: usize = 64;
const EDGE_STEPS: usize = 16;
const EPS: f64 = 1e-10;
const SKIRT_M: f64 = 0.15;

pub type VolumeMaterial = ExtendedMaterial<StandardMaterial, VolumeExtension>;
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct VolumeExtension {
    /// rich shader [0/1], aimed HexId (-1 none), frozen tint limit metres,
    /// E226 local art review weight [0/1] (not terrain or depth state).
    #[uniform(100)]
    pub params: Vec4,
    #[storage(101, read_only, visibility(fragment))]
    pub tint_fields: Handle<ShaderBuffer>,
    #[storage(102, read_only, visibility(fragment))]
    pub tint_data: Handle<ShaderBuffer>,
    /// Near metres, detail tier, optics enable, maximum uploaded covered height.
    #[uniform(103)]
    pub ice_optics: Vec4,
    // Optional real E200 near markers and static authored alpha atlas. A
    // sentinel header leaves all historical material output unchanged.
    #[storage(104, read_only, visibility(fragment))]
    pub discovery_records: Handle<ShaderBuffer>,
    #[storage(105, read_only, visibility(fragment))]
    pub discovery_alpha: Handle<ShaderBuffer>,
}
impl MaterialExtension for VolumeExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/ice_layers.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
pub fn volume_material(
    rich: bool,
    aimed: Option<HexId>,
    tint_limit: f32,
    ice_optics: Vec4,
    tint_fields: Handle<ShaderBuffer>,
    tint_data: Handle<ShaderBuffer>,
    discovery_records: Handle<ShaderBuffer>,
    discovery_alpha: Handle<ShaderBuffer>,
) -> VolumeMaterial {
    VolumeMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            metallic: 0.0,
            perceptual_roughness: 0.4,
            ..default()
        },
        extension: VolumeExtension {
            params: Vec4::new(
                if rich { 1.0 } else { 0.0 },
                aimed.map_or(-1., |h| h.0 as f32),
                tint_limit,
                crate::palette::e226_weight(),
            ),
            tint_fields,
            tint_data,
            ice_optics,
            discovery_records,
            discovery_alpha,
        },
    }
}

/// Actual remaining quantized layers, not a visual cross-section estimate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisualColumn {
    pub layers: Vec<Layer>,
    pub edited: bool,
    pub total_mm: u32,
    /// Original immutable generator depth; raw remaining layers stay exact.
    pub initial_mm: u32,
}
impl VisualColumn {
    pub fn from_state(column: &Column, state: DepthCell) -> Self {
        Self {
            layers: column.remaining_layers(state),
            edited: state.removed_mm != 0,
            total_mm: column.remaining_mm(state),
            initial_mm: column.total_depth_mm(),
        }
    }
    fn top(&self) -> (u8, u32) {
        self.layers
            .last()
            .map_or((BED_MATERIAL, 0), |l| (l.material, l.depth_mm))
    }
}
/// Pure mesh source: uses exactly the frozen round's own baseline and edits.
/// The trait also allows mesh regressions with a small deterministic fixture.
pub trait MeshSource {
    fn grid(&self) -> &PlanetGrid;
    fn bed(&self, dir: DVec3) -> (f64, DVec3);
    /// A source with a continuous radial substrate can provide its exact
    /// radius without separately evaluating an entire finite-difference normal.
    /// Other sources retain their original per-point `bed` implementation.
    fn bed_radius(&self, _dir: DVec3) -> Option<f64> {
        None
    }
    fn at(&self, dir: DVec3) -> Result<VisualColumn, String>;
    fn cell_at(&self, hex: HexId, x: i32, y: i32) -> Result<VisualColumn, String>;
    fn changed_patches(&self, _hex: HexId) -> BTreeSet<PatchKey> {
        BTreeSet::new()
    }
    fn contact_depth_stamp(&self, _key: PatchKey) -> Option<u64> {
        None
    }
    /// Preview only; generic test/source geometry remains the old exact
    /// column contract. Production uses the same switch as SurfaceQuery.
    fn continuous_fan(&self) -> bool {
        false
    }
    /// Derived E227 radial depth for this real source column at a direction.
    /// Never change actual wetness/material/paid volume. Generic fixtures and
    /// legacy rendering remain byte-for-byte on the old column heights.
    fn shape_depth_m(&self, _dir: DVec3, column: &VisualColumn) -> f64 {
        f64::from(column.total_mm) / 1000.
    }
    /// Optional near-only shared R9 edit geometry. Generic/far source keeps
    /// exactly the old R8 natural shape; actual near source overrides it.
    fn edit_shoulder(&self) -> bool {
        false
    }
    fn local_shape_depth_m(&self, dir: DVec3, column: &VisualColumn) -> f64 {
        self.shape_depth_m(dir, column)
    }
    fn center_shape_depth_m(
        &self,
        _hex: HexId,
        _x: i32,
        _y: i32,
        dir: DVec3,
        column: &VisualColumn,
    ) -> f64 {
        self.local_shape_depth_m(dir, column)
    }

    // E96 natural baseline uses global Cartesian macro columns. Generic
    // fixtures, edited cells, and the smooth starter corridor have no such
    // contour contract; their actual local rectangular geometry is unchanged.
    fn natural_macro_key(&self, _hex: HexId, _p: DVec2) -> Option<[i64; 3]> {
        None
    }
    fn natural_macro_column(&self, _key: [i64; 3]) -> Option<VisualColumn> {
        None
    }
}
pub struct ExcavationSource<'a> {
    pub grid: &'a PlanetGrid,
    pub relief: &'a ReliefWorld,
    pub strata: &'a StrataWorld,
    pub excavation: &'a ExcavationWorld,
}
impl MeshSource for ExcavationSource<'_> {
    fn grid(&self) -> &PlanetGrid {
        self.grid
    }
    fn bed(&self, dir: DVec3) -> (f64, DVec3) {
        let s = self.relief.sample(dir).expect("unit mesh direction");
        (s.ground_radius_m, s.normal)
    }
    fn bed_radius(&self, dir: DVec3) -> Option<f64> {
        self.relief.ground_radius(dir)
    }
    fn at(&self, dir: DVec3) -> Result<VisualColumn, String> {
        let b = self.strata.baseline(self.grid, self.relief);
        let sample = self.excavation.sample_at(self.grid, &b, dir)?;
        Ok(VisualColumn::from_state(&sample.baseline, sample.cell))
    }
    fn cell_at(&self, hex: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
        let dir = self.grid.from_local(hex, cell_center(x, y));
        if self.grid.hex_at_from(hex, dir) != hex {
            return self.at(dir);
        }
        let key = PatchKey {
            hex,
            x: i16::try_from(x.div_euclid(PATCH_CELLS as i32)).map_err(|_| "mesh patch x")?,
            y: i16::try_from(y.div_euclid(PATCH_CELLS as i32)).map_err(|_| "mesh patch y")?,
        };
        let (x, y) = (
            x.rem_euclid(PATCH_CELLS as i32) as u8,
            y.rem_euclid(PATCH_CELLS as i32) as u8,
        );
        let b = self.strata.baseline(self.grid, self.relief);
        let (column, cell) = if self.excavation.is_complete(hex) {
            (b.column(key, x, y), DepthCell::FINISHED)
        } else {
            self.excavation
                .depth()
                .sample_column(key, x, y, &b)
                .map_err(|e| e.to_string())?
        };
        Ok(VisualColumn::from_state(&column, cell))
    }
    fn natural_macro_key(&self, hex: HexId, p: DVec2) -> Option<[i64; 3]> {
        let xy = (p / CELL_M).floor();
        let d = self
            .grid
            .from_local(hex, cell_center(xy.x as i32, xy.y as i32));
        let r = self.grid.radius();
        if d.distance(self.relief.start_direction()) * r <= self.relief.start_radius_m() {
            return None;
        }
        Some(
            ((d * r + DVec3::splat(1e-9)) / super::strata::BASELINE_BLOCK_M)
                .floor()
                .to_array()
                .map(|x| x as i64),
        )
    }
    fn natural_macro_column(&self, key: [i64; 3]) -> Option<VisualColumn> {
        Some(VisualColumn::from_state(
            &self.strata.macro_column(self.relief, key),
            DepthCell::UNCHANGED,
        ))
    }
    fn continuous_fan(&self) -> bool {
        smooth_surface::enabled()
    }
    fn shape_depth_m(&self, dir: DVec3, column: &VisualColumn) -> f64 {
        // Call sites gate this on continuous_fan(); explicit CPU fixtures can
        // invoke exactly this immutable implementation independently of env.
        smooth_surface::macro_rounding_depth(
            self.strata,
            self.relief,
            dir,
            column.initial_mm,
            column.total_mm,
        )
    }

    fn edit_shoulder(&self) -> bool {
        self.continuous_fan() && super::smooth_edit::enabled()
    }
    fn local_shape_depth_m(&self, dir: DVec3, column: &VisualColumn) -> f64 {
        if self.edit_shoulder() {
            if let Some(p) = smooth_surface::reconstruct_edited_with(
                self.grid,
                self.relief,
                self.strata,
                self.excavation,
                dir,
            ) {
                return (p.outer_radius_m - p.ground_radius_m).max(0.);
            }
        }
        self.shape_depth_m(dir, column)
    }
    fn center_shape_depth_m(
        &self,
        hex: HexId,
        x: i32,
        y: i32,
        dir: DVec3,
        column: &VisualColumn,
    ) -> f64 {
        let base = self.shape_depth_m(dir, column);
        if self.edit_shoulder() && base > 0. {
            if let Some(delta) = super::smooth_edit::center_delta_for_cell(
                self.grid,
                self.relief,
                self.strata,
                self.excavation,
                hex,
                x,
                y,
                dir,
            ) {
                return super::smooth_edit::apply_center_delta(base, delta);
            }
        }
        base
    }
    fn contact_depth_stamp(&self, key: PatchKey) -> Option<u64> {
        if self.excavation.is_complete(key.hex) {
            return Some(u64::MAX);
        }
        // Removal is monotone within a snapshot epoch; the exact summed
        // removed millimetres detect a geometry change irrespective of the
        // adaptive node split/coalesce or residual heat. Not an estimate.
        let mut removed = 0u64;
        self.excavation
            .depth()
            .visit_changed_regions(key, |region, cell| {
                removed += u64::from(region.cells()) * u64::from(cell.removed_mm)
            });
        Some(removed)
    }
    fn changed_patches(&self, hex: HexId) -> BTreeSet<PatchKey> {
        if self.excavation.is_complete(hex) {
            BTreeSet::new()
        } else {
            self.excavation.depth().changed_keys_in_hex(hex).collect()
        }
    }
}

/// A wall segment originates only from the high column. Depths are relative
/// to the common continuous substrate on either side of the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallSegment {
    pub material: u8,
    pub lower_mm: u32,
    pub upper_mm: u32,
    pub layer_upper_mm: u32,
    pub layer_thickness_mm: u32,
}
pub fn wall_segments(high: &VisualColumn, low_mm: u32) -> Vec<WallSegment> {
    if low_mm >= high.total_mm {
        return vec![];
    }
    let mut bottom = 0;
    let mut out = Vec::new();
    for layer in &high.layers {
        let upper = bottom + layer.depth_mm;
        let lower = bottom.max(low_mm);
        if upper > lower {
            out.push(WallSegment {
                material: layer.material,
                lower_mm: lower,
                upper_mm: upper,
                layer_upper_mm: upper,
                layer_thickness_mm: layer.depth_mm,
            });
        }
        bottom = upper;
    }
    out
}

#[derive(Default, Debug, Clone, Copy)]
pub struct MeshStats {
    pub top_triangles: usize,
    pub wall_triangles: usize,
    pub skirt_triangles: usize,
    /// Interior macro polygon edge without two published owners after
    /// collinear T-junction matching. Never counted as legitimate fine/chart seam.
    pub macro_open_edges: usize,
    pub macro_open_length_m: f64,
    pub macro_max_open_m: f64,
    pub macro_unmatched_segments: usize,
    pub macro_overlaps: usize,
    pub macro_fallbacks: usize,
    pub vertices: usize,
}
pub struct RenderedMesh {
    pub anchor: DVec3,
    pub mesh: Mesh,
    pub stats: MeshStats,
}
#[derive(Clone, Copy)]
struct SurfacePoint {
    dir: DVec3,
    ground: f64,
    normal: DVec3,
    border: f64,
}
impl SurfacePoint {
    fn at_mm(self, mm: u32) -> DVec3 {
        self.dir * (self.ground + f64::from(mm) / 1000.)
    }
}
#[derive(Clone, Copy)]
struct Vertex {
    body: DVec3,
    normal: DVec3,
    border: f64,
    depth_m: f64,
}
/// Keep shallow critical contact geometry within the old sub-mm envelope.
const MAX_MELT_LIP_M: f64 = 0.00070;
/// For taller cliffs, visual bevel displacement is smaller than the physical
/// 2.5cm lattice. A coarse contour may move at most the ordinary 5cm support
/// tolerance; exact sample centers and every ownership boundary stay fixed.
const DEEP_RIM_MM: u32 = 250;
#[derive(Clone, Copy)]
struct MeltLip {
    floor_mm: u32,
    span_mm: u32,
    max_drop_m: f64,
    normal: DVec3,
    /// Real local bed samples at the shared contour and shoulder.
    contour: Option<SurfacePoint>,
    shoulder: Option<SurfacePoint>,
}
impl MeltLip {
    fn weight(self, mm: u32) -> f64 {
        (f64::from(mm.saturating_sub(self.floor_mm)) / f64::from(self.span_mm)).min(1.)
    }
    fn knots(self) -> [u32; 3] {
        let width = (self.span_mm / 8).clamp(1, 120);
        let high = self.floor_mm + self.span_mm;
        [high - width, high - width * 2 / 3, high - width / 3]
    }
    fn body(self, p: SurfacePoint, mm: u32) -> DVec3 {
        // Piecewise-linear in absolute millimetres. Every incident wall
        // samples these SAME knots, even with different material sections or
        // shorter neighboring walls. A T subdivision lies on precisely
        // the adjacent segment, not off a differently sampled curved edge.
        let q = self.contour.unwrap_or(p);
        let high = self.floor_mm + self.span_mm;
        let [a, b, c] = self.knots();
        let phase = if mm <= a {
            0.
        } else if mm <= b {
            0.20 * f64::from(mm - a) / f64::from((b - a).max(1))
        } else if mm <= c {
            0.20 + 0.60 * f64::from(mm - b) / f64::from((c - b).max(1))
        } else {
            0.80 + 0.20 * f64::from(mm.min(high) - c) / f64::from((high - c).max(1))
        };
        let at = self.floor_mm;
        let delta = q.at_mm(at) - p.at_mm(at);
        let shoulder = self.shoulder.unwrap_or(q).at_mm(at) - q.at_mm(at);
        p.at_mm(mm) + delta + shoulder * phase - p.dir * (self.max_drop_m * self.weight(mm))
    }
}
/// Four incident *actual* column heights, same integer corner for every face.
/// At a one-vs-three turn move the shared contour towards the minority cell,
/// collapsing the sawtooth instead of marching up each cardinal voxel edge.
/// A level-dependent second shoulder curves the actual top of a tall wall.
/// Never change cell identity, sampled collision or accounted volume.
fn prepare_melt_lip<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    at: DVec2,
    h: [u32; 4],
    g: DVec2,
    cell_m: f64,
    pin: bool,
) {
    let floor = *h.iter().min().unwrap();
    let span = *h.iter().max().unwrap() - floor;
    if span == 0 {
        return;
    }
    let p = ctx.local_point(at);
    let [sw, se, ne, nw] = h.map(f64::from);
    let slope_xy = DVec2::new(sw + nw - se - ne, sw + se - nw - ne) / (2. * 1000. * cell_m);
    let (axis, _) = ctx.source.grid().basis(ctx.hex);
    let tx = (axis - p.dir * axis.dot(p.dir)).normalize_or(p.dir.any_orthonormal_vector());
    let ty = p.dir.cross(tx);
    let local_normal = (p.normal + tx * slope_xy.x + ty * slope_xy.y).normalize_or(p.normal);
    let wide = wall_gradient_world(ctx, p, g).unwrap_or(p.normal);
    let normal = local_normal.lerp(wide, 0.38).normalize_or(p.normal);
    let mut contour = None;
    let mut shoulder = None;
    let deep = span >= DEEP_RIM_MM;
    if deep && !pin {
        let upper = h.map(|v| v - floor > span / 2);
        let count = upper.iter().filter(|v| **v).count();
        let dirs = [
            DVec2::NEG_ONE,
            DVec2::new(1., -1.),
            DVec2::ONE,
            DVec2::new(-1., 1.),
        ];
        let corner = if count == 1 || count == 3 {
            upper
                .iter()
                .position(|v| *v == (count == 1))
                .map(|i| dirs[i])
                .unwrap_or(DVec2::ZERO)
        } else {
            DVec2::ZERO
        };
        // Total movement is bounded *including* the rounded shoulder.
        // Fine contour <=0.35 cell; coarse <=0.040m.
        let limit = (cell_m * 0.42).min(0.040);
        let turn = corner.normalize_or_zero() * (limit * 0.76);
        let gradient = if g.length_squared() > 1e-8 {
            g
        } else {
            slope_xy
        };
        let lip = -gradient.normalize_or_zero() * (limit * 0.24);
        if turn.length_squared() > 0. {
            contour = Some(ctx.local_point(at + turn));
        }
        if lip.length_squared() > 0. {
            shoulder = Some(ctx.local_point(at + turn + lip));
        }
    }
    let deep_drop = if deep {
        (f64::from(span - DEEP_RIM_MM) * 0.00012).min(0.017)
    } else {
        0.
    };
    let max_drop_m = if pin {
        0.
    } else {
        MAX_MELT_LIP_M.min(f64::from(span) * 0.00018) + deep_drop
    };
    ctx.melt_lips.insert(
        local_node(at),
        MeltLip {
            floor_mm: floor,
            span_mm: span,
            max_drop_m,
            normal,
            contour,
            shoulder,
        },
    );
}
fn lip_vertex<S: MeshSource>(ctx: &mut FieldContext<S>, at: DVec2, c: &VisualColumn) -> Vertex {
    let p = ctx.local_point(at);
    let mut v = shaped_top_vertex(ctx.source, p, c);
    if let Some(l) = ctx.melt_lips.get(&local_node(at)) {
        v.body = l.body(p, c.total_mm);
        v.normal = p
            .normal
            .lerp(l.normal, l.weight(c.total_mm))
            .normalize_or(p.normal);
    }
    v
}
/// Canonical old geodesic boundary stays unchanged; only radial profile
/// samples along the already shared segment can be refined near real edits.
/// Keep a bounded number of extra segments, no planet-wide fine grid.
struct BoundaryProfile {
    a: DVec2,
    b: DVec2,
    body: Vec<DVec3>,
}
const R4_EDGE_REFINED_INTERVALS: usize = 4;
const R4_EDGE_SUBDIVISIONS: usize = 64;
fn refined_edge_intervals(
    source: &impl MeshSource,
    hex: HexId,
    a: DVec3,
    b: DVec3,
) -> BTreeSet<usize> {
    if !source.continuous_fan() {
        return BTreeSet::new();
    }
    let grid = source.grid();
    let same = |d: DVec3, q: DVec3| d.distance_squared(q) < 1e-18;
    let other = grid.neighbors(hex).iter().copied().find(|&h| {
        grid.corners(h).iter().any(|&d| same(d, a)) && grid.corners(h).iter().any(|&d| same(d, b))
    });
    let changed = source
        .changed_patches(hex)
        .into_iter()
        .chain(other.into_iter().flat_map(|h| source.changed_patches(h)))
        .collect::<BTreeSet<_>>();
    if changed.is_empty() {
        return BTreeSet::new();
    }
    let reversed =
        a.x.total_cmp(&b.x)
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.z.total_cmp(&b.z))
            .is_gt();
    let (ca, cb) = if reversed { (b, a) } else { (a, b) };
    let centres = changed
        .into_iter()
        .map(|k| patch_centre(grid, k))
        .collect::<Vec<_>>();
    let mut ranked = Vec::new();
    for i in 0..EDGE_STEPS {
        let p = edge_direction(ca, cb, i, EDGE_STEPS) * grid.radius();
        let q = edge_direction(ca, cb, i + 1, EDGE_STEPS) * grid.radius();
        let v = q - p;
        let d = centres
            .iter()
            .map(|&c| {
                let t = ((c - p).dot(v) / v.length_squared()).clamp(0., 1.);
                c.distance_squared(p + v * t)
            })
            .fold(f64::INFINITY, f64::min);
        if d < (PATCH_M * 1.65).powi(2) {
            ranked.push((d, i));
        }
    }
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    ranked
        .into_iter()
        .take(R4_EDGE_REFINED_INTERVALS)
        .map(|(_, i)| if reversed { EDGE_STEPS - 1 - i } else { i })
        .collect()
}

/// R5: an edited shared edge already pays for a few fine contour intervals.
/// Natural macro terraces may cross elsewhere on the same edge. An old long
/// chord across one real E96 step wrongly stretches the transition for metres.
/// Refine at most four additional such intervals by actual radial depth spread.
/// Do not sample every untouched/far planetary edge.
const R5_NATURAL_EDGE_EXTRA: usize = 4;
fn canonical_boundary_refinements(
    source: &impl MeshSource,
    hex: HexId,
    a: DVec3,
    b: DVec3,
) -> BTreeSet<usize> {
    let mut selected = refined_edge_intervals(source, hex, a, b);
    if selected.is_empty() {
        return selected;
    }
    let reversed =
        a.x.total_cmp(&b.x)
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.z.total_cmp(&b.z))
            .is_gt();
    let (ca, cb) = if reversed { (b, a) } else { (a, b) };
    let orient = |i| if reversed { EDGE_STEPS - 1 - i } else { i };
    let mut natural = Vec::new();
    for i in 0..EDGE_STEPS {
        if selected.contains(&orient(i)) {
            continue;
        }
        let c = [2 * i, 2 * i + 1, 2 * i + 2]
            .map(|j| source.at(edge_direction(ca, cb, j, 2 * EDGE_STEPS)));
        let [Ok(a), Ok(m), Ok(b)] = c else {
            continue;
        };
        let values = [a.total_mm, m.total_mm, b.total_mm];
        let spread = values.iter().max().unwrap() - values.iter().min().unwrap();
        if spread >= DEEP_RIM_MM && (!a.edited || !m.edited || !b.edited) {
            natural.push((spread, i));
        }
    }
    natural.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    selected.extend(
        natural
            .into_iter()
            .take(R5_NATURAL_EDGE_EXTRA)
            .map(|(_, i)| orient(i)),
    );
    selected
}

struct FieldContext<'a, S: MeshSource> {
    source: &'a S,
    hex: HexId,
    edges: Vec<DVec3>,
    /// memoized physical coordinates for a single mesh build.
    points: HashMap<[u64; 2], SurfacePoint>,
    directions: HashMap<[u64; 3], (SurfacePoint, VisualColumn)>,
    boundary: Vec<BoundaryProfile>,
    melt_lips: HashMap<(i64, i64), MeltLip>,
    // Actual E97 occupied-cell fan only. No added volume or second top.
    fan_cells: HashMap<(i32, i32), FanCell>,
    wall_depths: HashMap<(i32, i32), u32>,
    wall_gradients: HashMap<(i32, i32), DVec2>,
}
impl<'a, S: MeshSource> FieldContext<'a, S> {
    fn new(source: &'a S, hex: HexId) -> Self {
        let corners = source.grid().corners(hex);
        let edges = (0..corners.len())
            .map(|i| {
                corners[i]
                    .cross(corners[(i + 1) % corners.len()])
                    .normalize()
            })
            .collect();
        Self {
            source,
            hex,
            edges,
            points: HashMap::new(),
            directions: HashMap::new(),
            boundary: Vec::new(),
            melt_lips: HashMap::new(),
            fan_cells: HashMap::new(),
            wall_depths: HashMap::new(),
            wall_gradients: HashMap::new(),
        }
    }
    fn direction_point(&self, dir: DVec3) -> SurfacePoint {
        let (ground, normal) = self.source.bed(dir);
        self.direction_point_with_bed(dir, ground, normal)
    }
    fn direction_point_with_bed(&self, dir: DVec3, ground: f64, normal: DVec3) -> SurfacePoint {
        let border = self
            .edges
            .iter()
            .map(|n| dir.dot(*n) * self.source.grid().radius())
            .fold(f64::INFINITY, f64::min)
            .max(0.);
        SurfacePoint {
            dir,
            ground,
            normal,
            border,
        }
    }
    fn vertex_sample(&mut self, dir: DVec3) -> Result<(SurfacePoint, VisualColumn), String> {
        let key = dir.to_array().map(f64::to_bits);
        if let Some((p, c)) = self.directions.get(&key) {
            return Ok((*p, c.clone()));
        }
        let result = (self.direction_point(dir), self.source.at(dir)?);
        self.directions.insert(key, result.clone());
        Ok(result)
    }
    fn prepare_boundary(&mut self) -> Result<(), String> {
        let g = self.source.grid();
        let c = g.corners(self.hex);
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            // Exactly the same set and reversed order on the other chart.
            let refined = canonical_boundary_refinements(self.source, self.hex, a, b);
            for j in 0..EDGE_STEPS {
                let sub = if refined.contains(&j) {
                    R4_EDGE_SUBDIVISIONS
                } else {
                    1
                };
                let da = edge_direction(a, b, j, EDGE_STEPS);
                let db = edge_direction(a, b, j + 1, EDGE_STEPS);
                let xy = [g.to_local(self.hex, da), g.to_local(self.hex, db)];
                let mut body = Vec::with_capacity(sub + 1);
                for k in 0..=sub {
                    let d = edge_direction(a, b, j * sub + k, EDGE_STEPS * sub);
                    let (p, column) = self.vertex_sample(d)?;
                    body.push(shaped_top_vertex(self.source, p, &column).body);
                }
                self.boundary.push(BoundaryProfile {
                    a: xy[0],
                    b: xy[1],
                    body,
                });
            }
        }
        Ok(())
    }
    /// Both charts independently sample the identical canonical body-space
    /// chord. Find one OLD boundary segment first so refinement never turns
    /// every interior top lookup into a scan of all subcell seam vertices.
    fn boundary_body(&self, local: DVec2) -> Option<DVec3> {
        for profile in &self.boundary {
            let e = profile.b - profile.a;
            let t = (local - profile.a).dot(e) / e.length_squared();
            if (-1e-7..=1. + 1e-7).contains(&t)
                && cross(e, local - profile.a).abs() / e.length() < 1e-7
            {
                let n = profile.body.len() - 1;
                let at = t.clamp(0., 1.) * n as f64;
                let i = (at.floor() as usize).min(n - 1);
                return Some(
                    profile.body[i].lerp(profile.body[i + 1], (at - i as f64).clamp(0., 1.)),
                );
            }
        }
        None
    }
    /// Add only actual refined canonical profile knots on this existing
    /// outline edge. No changes to the polygon clip/authoritative cell mask.
    fn boundary_split_points(&self, a: DVec2, b: DVec2) -> Vec<DVec2> {
        let d = b - a;
        if d.length_squared() < 1e-18 {
            return vec![a, b];
        }
        let mut points = vec![(0., a), (1., b)];
        for profile in &self.boundary {
            if profile.body.len() <= 2 {
                continue;
            }
            let e = profile.b - profile.a;
            if cross(d, profile.a - a).abs() / d.length() > 1e-7
                || cross(d, profile.b - a).abs() / d.length() > 1e-7
            {
                continue;
            }
            let n = profile.body.len() - 1;
            for i in 1..n {
                let p = profile.a + e * (i as f64 / n as f64);
                let t = (p - a).dot(d) / d.length_squared();
                if t > 1e-8 && t < 1. - 1e-8 {
                    points.push((t, p));
                }
            }
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-8);
        points.into_iter().map(|(_, p)| p).collect()
    }
    fn local_sample(&mut self, local: DVec2) -> Result<(SurfacePoint, VisualColumn), String> {
        // Coarse subtiles reuse exact vertex samples across adjacent faces.
        let d = self.source.grid().from_local(self.hex, local);
        let result = self.vertex_sample(d)?;
        self.points
            .insert(local.to_array().map(f64::to_bits), result.0);
        Ok(result)
    }
    fn local_point(&mut self, local: DVec2) -> SurfacePoint {
        let key = local.to_array().map(f64::to_bits);
        if let Some(s) = self.points.get(&key) {
            return *s;
        }
        let p = self.direction_point(self.source.grid().from_local(self.hex, local));
        self.points.insert(key, p);
        p
    }
    /// Coarse walls and their seam vertices use the same physical cell
    /// stencil as exact walls. Memoize samples across adjacent coarse faces;
    /// no work is done for uncut background terrain.
    fn wall_gradient_vertex(&mut self, x: i32, y: i32) -> Result<DVec2, String> {
        if let Some(&v) = self.wall_gradients.get(&(x, y)) {
            return Ok(v);
        }
        let r = WALL_NORMAL_HALO;
        let mut g = DVec2::ZERO;
        for dy in -r..r {
            for dx in -r..r {
                let key = (x + dx, y + dy);
                let depth = if let Some(&mm) = self.wall_depths.get(&key) {
                    mm
                } else {
                    let mm = self.source.cell_at(self.hex, key.0, key.1)?.total_mm;
                    self.wall_depths.insert(key, mm);
                    mm
                };
                let mm = f64::from(depth);
                g.x += if dx < 0 { mm } else { -mm };
                g.y += if dy < 0 { mm } else { -mm };
            }
        }
        self.wall_gradients.insert((x, y), g);
        Ok(g)
    }
    fn wall_gradient(&mut self, p: DVec2) -> Result<DVec2, String> {
        let q = p / CELL_M;
        let rounded = q.round();
        let q = DVec2::new(
            if (q.x - rounded.x).abs() < 1e-8 {
                rounded.x
            } else {
                q.x
            },
            if (q.y - rounded.y).abs() < 1e-8 {
                rounded.y
            } else {
                q.y
            },
        );
        let a = q.floor();
        let t = q - a;
        let (x, y) = (a.x as i32, a.y as i32);
        let g = self.wall_gradient_vertex(x, y)?;
        // Lattice vertices are the common case for coarse subtiles. No
        // needless neighboring stencil for integral coordinates.
        if t.x < 1e-8 && t.y < 1e-8 {
            return Ok(g);
        }
        Ok(g.lerp(self.wall_gradient_vertex(x + 1, y)?, t.x).lerp(
            self.wall_gradient_vertex(x, y + 1)?
                .lerp(self.wall_gradient_vertex(x + 1, y + 1)?, t.x),
            t.y,
        ))
    }
    /// Compute the same continuous substrate radius once per regular corner
    /// (plus a 0.25m normal stencil halo). Unlike per-corner `bed()` sampling,
    /// every neighboring normal reuses the already evaluated ground heights.
    /// The actual top/wall vertex positions never use interpolated heights.
    /// The outer ring keeps the canonical source normal and clipped field
    /// boundaries never use this path, so adjacent patches/charts share the
    /// original normal exactly as before.
    fn cache_interior_lattice(&mut self, gx: i32, gy: i32) {
        const NORMAL_CELLS: i32 = 10; // 0.25m, like ReliefWorld::sample
        let g = self.source.grid();
        let n = PATCH_CELLS as i32;
        let halo = NORMAL_CELLS;
        let side = (n + 2 * halo + 1) as usize;
        let mut lattice = Vec::with_capacity(side * side);
        for y in -halo..=n + halo {
            for x in -halo..=n + halo {
                let local = lattice_corner(gx + x, gy + y);
                let dir = g.from_local(self.hex, local);
                let Some(ground) = self.source.bed_radius(dir) else {
                    return; // arbitrary pure test/alternate sources
                };
                lattice.push((dir, ground));
            }
        }
        let at = |x: i32, y: i32| lattice[(y + halo) as usize * side + (x + halo) as usize];
        let body = |x: i32, y: i32| {
            let (d, r) = at(x, y);
            d * r
        };
        self.points.reserve((n as usize + 1).pow(2));
        for y in 1..n {
            for x in 1..n {
                let (dir, ground) = at(x, y);
                let dx = body(x + halo, y) - body(x - halo, y);
                let dy = body(x, y + halo) - body(x, y - halo);
                let mut normal = dx.cross(dy).normalize_or(dir);
                if normal.dot(dir) < 0.0 {
                    normal = -normal;
                }
                let point = self.direction_point_with_bed(dir, ground, normal);
                let key = lattice_corner(gx + x, gy + y).to_array().map(f64::to_bits);
                self.points.insert(key, point);
            }
        }
    }
}
#[derive(Default)]
struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    a: Vec<[f32; 2]>,
    b: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
    stats: MeshStats,
}
#[derive(Clone, Copy)]
enum Face {
    Top,
    Wall,
    Skirt,
}
fn pack_wet_depth(wet: f32, total_mm: u32) -> f32 {
    // At most a visual kilometre of ice is relevant for optical suppression.
    // MM and wetness packed in one scalar (all gameplay depth remains u32).
    total_mm.min(1_000_000) as f32 + wet.clamp(0., 1.) * 0.45
}
impl MeshBuilder {
    fn for_exact_patch() -> Self {
        // Four *real* top vertices per cell (layer ID is flat per face),
        // plus walls/stitches as needed. Reserve once rather than repeatedly
        // reallocating and copying all five vertex channels.
        let cells = PATCH_CELLS * PATCH_CELLS;
        Self {
            positions: Vec::with_capacity(cells * 4),
            normals: Vec::with_capacity(cells * 4),
            a: Vec::with_capacity(cells * 4),
            b: Vec::with_capacity(cells * 4),
            colors: Vec::with_capacity(cells * 4),
            indices: Vec::with_capacity(cells * 6),
            stats: MeshStats::default(),
        }
    }
    fn face(
        &mut self,
        hex: HexId,
        anchor: DVec3,
        vertices: &[Vertex],
        material: u8,
        wet: f32,
        thickness_mm: u32,
        total_mm: u32,
        face: Face,
    ) {
        self.face_oriented(
            hex,
            anchor,
            vertices,
            material,
            wet,
            thickness_mm,
            total_mm,
            face,
            None,
        );
    }
    #[allow(clippy::too_many_arguments)]
    fn face_oriented(
        &mut self,
        hex: HexId,
        anchor: DVec3,
        vertices: &[Vertex],
        material: u8,
        wet: f32,
        thickness_mm: u32,
        total_mm: u32,
        face: Face,
        wall_front: Option<DVec3>,
    ) {
        if vertices.len() < 3 {
            return;
        }
        // Every face has one actual material ID. Do not interpolate IDs
        // through a mixed triangle. Body-space texture coordinates remain
        // independent of floating origin and the mesh's local anchor.
        let first = self.positions.len() as u32;
        let packed = (hex.0 * 16 + u32::from(material)) as f32;
        for v in vertices {
            self.positions.push((v.body - anchor).as_vec3().to_array());
            self.normals.push(v.normal.as_vec3().to_array());
            self.a.push([packed, pack_wet_depth(wet, total_mm)]);
            self.b.push([thickness_mm as f32 / 1000., v.depth_m as f32]);
            self.colors.push([
                v.body.x as f32,
                v.body.y as f32,
                v.body.z as f32,
                v.border as f32,
            ]);
        }
        for i in 1..vertices.len() - 1 {
            let a = vertices[i].body - vertices[0].body;
            let b = vertices[i + 1].body - vertices[0].body;
            if a.cross(b).length_squared() < 1e-18 {
                continue;
            }
            // Winding is geometric ownership, NOT a material/shading
            // normal. A taper from a real high column to a coarse shared
            // edge can be almost vertical; its analytic bed normal may
            // tilt the wrong direction and invert a top face. The radial
            // projection of each top triangle is unambiguous. Wall/skirt
            // normals separately point from their higher column to air.
            let front = match face {
                Face::Top => (vertices[0].body + vertices[i].body + vertices[i + 1].body)
                    .normalize_or(vertices[0].normal),
                Face::Wall | Face::Skirt => wall_front.unwrap_or(vertices[0].normal),
            };
            let indices = if a.cross(b).dot(front) >= 0.0 {
                [first, first + i as u32, first + i as u32 + 1]
            } else {
                [first, first + i as u32 + 1, first + i as u32]
            };
            self.indices.extend(indices);
            match face {
                Face::Top => self.stats.top_triangles += 1,
                Face::Wall => self.stats.wall_triangles += 1,
                Face::Skirt => self.stats.skirt_triangles += 1,
            }
        }
    }
    fn finish(mut self, anchor: DVec3) -> RenderedMesh {
        self.stats.vertices = self.positions.len();
        RenderedMesh {
            anchor,
            stats: self.stats,
            mesh: Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.a)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.b)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices)),
        }
    }
}

// The shared E98 fan uses depth differences at real canonical E97 cell
// centres. Ground radius here is a neutral exact body radius (the physical
// bed is evaluated at every rendered vertex); no arbitrary depth samples.
fn fan_column_point<S: MeshSource>(
    source: &S,
    hex: HexId,
    x: i32,
    y: i32,
    c: &VisualColumn,
) -> ColumnPoint {
    let radius = source.grid().radius();
    let dir = source.grid().from_local(hex, cell_center(x, y));
    let raw = f64::from(c.total_mm) / 1000.;
    let depth = if source.continuous_fan() {
        source.center_shape_depth_m(hex, x, y, dir, c)
    } else {
        raw
    };
    ColumnPoint {
        ground_radius_m: radius,
        outer_radius_m: radius + depth,
        raw_outer_radius_m: radius + raw,
        material: crate::balancing::strata::MaterialId::ALL
            .get(c.top().0 as usize)
            .copied(),
        edited: c.edited,
        macro_rounded: (raw - depth).abs() > 1e-8,
    }
}
const FAN_UV: [DVec2; 9] = [
    DVec2::new(0.5, 0.5),
    DVec2::ZERO,
    DVec2::new(0.5, 0.),
    DVec2::X,
    DVec2::new(1., 0.5),
    DVec2::ONE,
    DVec2::new(0.5, 1.),
    DVec2::Y,
    DVec2::new(0., 0.5),
];
fn fan_key(p: DVec2) -> (i32, i32) {
    let q = (p / CELL_M).floor();
    (q.x as i32, q.y as i32)
}
fn fan_depth<S: MeshSource>(
    ctx: &FieldContext<S>,
    key: (i32, i32),
    p: DVec2,
    col: &VisualColumn,
) -> f64 {
    ctx.fan_cells
        .get(&key)
        .and_then(|fan| {
            let uv = (p - lattice_corner(key.0, key.1)) / CELL_M;
            fan.depth_at(uv.clamp(DVec2::ZERO, DVec2::ONE))
        })
        .unwrap_or_else(|| {
            if ctx.source.continuous_fan() {
                ctx.source
                    .local_shape_depth_m(ctx.source.grid().from_local(ctx.hex, p), col)
            } else {
                f64::from(col.total_mm) / 1000.
            }
        })
}
fn fan_body<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    key: (i32, i32),
    p: DVec2,
    col: &VisualColumn,
) -> DVec3 {
    let depth = fan_depth(ctx, key, p, col);
    let at = ctx.local_point(p);
    at.dir * (at.ground + depth)
}
#[derive(Clone, Copy)]
struct FanVertex {
    p: DVec2,
    depth_m: f64,
}
/// Clip the reconstructed triangle by the same real remaining material
/// layers. Vertices stay on the identical linear depth fan; no interpolation
/// of material IDs, false snow covering a bed or disconnected wall strips.
fn fan_clip(poly: &[FanVertex], height: f64, upper: bool) -> Vec<FanVertex> {
    if poly.is_empty() {
        return Vec::new();
    }
    let keep = |z: f64| {
        if upper {
            z <= height + 1e-10
        } else {
            z >= height - 1e-10
        }
    };
    let mut out = Vec::new();
    let mut a = *poly.last().unwrap();
    for &b in poly {
        if keep(a.depth_m) != keep(b.depth_m) {
            let t = ((height - a.depth_m) / (b.depth_m - a.depth_m)).clamp(0., 1.);
            out.push(FanVertex {
                p: a.p.lerp(b.p, t),
                depth_m: height,
            });
        }
        if keep(b.depth_m) {
            out.push(b);
        }
        a = b;
    }
    out
}
fn fan_emit_triangle<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    points: &[DVec2],
    key: (i32, i32),
    col: &VisualColumn,
    wet: f32,
) -> Result<(), String> {
    let tri = points
        .iter()
        .map(|&p| FanVertex {
            p,
            depth_m: fan_depth(ctx, key, p, col),
        })
        .collect::<Vec<_>>();
    let min = tri.iter().map(|v| v.depth_m).fold(f64::INFINITY, f64::min);
    let max = tri
        .iter()
        .map(|v| v.depth_m)
        .fold(f64::NEG_INFINITY, f64::max);
    let natural = ctx.fan_cells.get(&key).is_some_and(|f| f.macro_rounded);
    let mut normal = DVec3::ZERO;
    if tri.len() >= 3 {
        let body = |ctx: &mut FieldContext<S>, v: FanVertex| {
            let p = ctx.local_point(v.p);
            p.dir * (p.ground + v.depth_m)
        };
        let [a, b, c] = [body(ctx, tri[0]), body(ctx, tri[1]), body(ctx, tri[2])];
        normal = (b - a).cross(c - a).normalize_or_zero();
        if normal.dot(a) < 0. {
            normal = -normal;
        }
    }
    // Same broad actual-depth halo as E229 shading. For the tiny continuous
    // shoulder blend slope normal with the real shared gradient, not a
    // cardinal-rib approximation or a transparent overlay.
    let mut emit = |ctx: &mut FieldContext<S>,
                    mesh: &mut MeshBuilder,
                    poly: &[FanVertex],
                    material: u8,
                    thick: u32,
                    hi: f64|
     -> Result<(), String> {
        if poly.len() < 3 {
            return Ok(());
        }
        let verts = poly
            .iter()
            .map(|v| {
                let p = ctx.local_point(v.p);
                let shade = if natural {
                    // Real R7 slope: do not darken it with the old vertical
                    // discontinuity from the raw macro cube lattice.
                    normal.normalize_or(p.normal)
                } else if max - min > 0.001 {
                    let g = ctx.wall_gradient(v.p)?;
                    let n = wall_gradient_world(ctx, p, g).unwrap_or(p.normal);
                    normal
                        .normalize_or(p.normal)
                        .lerp(n, 0.80)
                        .normalize_or(p.normal)
                } else {
                    p.normal
                };
                Ok(Vertex {
                    body: p.dir * (p.ground + v.depth_m),
                    normal: shade,
                    border: p.border,
                    depth_m: (hi - v.depth_m).max(0.),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        mesh.face(
            ctx.hex,
            anchor,
            &verts,
            material,
            wet,
            thick,
            col.total_mm,
            Face::Top,
        );
        Ok(())
    };
    if max <= 1e-10 {
        return emit(ctx, mesh, &tri, BED_MATERIAL, 0, 0.);
    }
    // Flat patch uses the upper actual material once (also exact layer
    // boundary). Non-flat bands are disjoint except shared zero-area edges.
    if max - min < 1e-10 || natural {
        // The natural shoulder scales the whole actual remaining fraction,
        // not an excavation into lower material. Preserve the real top skin;
        // zero raw corners still render real bed. Outside this collar the
        // existing fine layered cut remains unchanged.
        let (mat, thick) = col.top();
        return emit(ctx, mesh, &tri, mat, thick, max);
    }
    for seg in wall_segments(col, 0) {
        let lo = f64::from(seg.lower_mm) / 1000.;
        let hi = f64::from(seg.upper_mm) / 1000.;
        if max < lo - 1e-10 || min > hi + 1e-10 {
            continue;
        }
        let band = fan_clip(&fan_clip(&tri, lo, false), hi, true);
        emit(
            ctx,
            mesh,
            &band,
            seg.material,
            seg.layer_thickness_mm,
            f64::from(seg.layer_upper_mm) / 1000.,
        )?;
    }
    Ok(())
}
/// Same eight subcell facets as SurfaceQuery. A truly empty high corner
/// flips its diagonal inward and produces a real triangular bed wedge;
/// no merely radial bevel that leaves a square-plan ice footprint.
fn fan_triangles(fan: &FanCell) -> [[usize; 3]; 8] {
    let mut out = [[0; 3]; 8];
    for (q, corner) in [1, 3, 5, 7].into_iter().enumerate() {
        let prev = if corner == 1 { 8 } else { corner - 1 };
        let next = corner + 1;
        let tris = if fan.is_cut_corner(corner) {
            [[0, prev, next], [prev, corner, next]]
        } else {
            [[0, prev, corner], [0, corner, next]]
        };
        out[q * 2] = tris[0];
        out[q * 2 + 1] = tris[1];
    }
    out
}
fn fan_render_cell<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    key: (i32, i32),
    col: &VisualColumn,
    wet: f32,
) -> Result<(), String> {
    let p = FAN_UV.map(|uv| lattice_corner(key.0, key.1) + uv * CELL_M);
    let triangles = fan_triangles(&ctx.fan_cells[&key]);
    for tri in triangles {
        fan_emit_triangle(ctx, mesh, anchor, &tri.map(|i| p[i]), key, col, wet)?;
    }
    Ok(())
}
/// Join real fan edge profiles at identical subcell nodes. Most are equal and
/// emit no triangles; fallback owners receive the single existing layered
/// stitch. The old visible owner is never overlaid with another cap.
fn fan_stitch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    edge: [DVec2; 2],
    own: ((i32, i32), &VisualColumn),
    other: ((i32, i32), &VisualColumn),
) -> Result<(), String> {
    let [a, b] = edge;
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let own_body = [
        fan_body(ctx, own.0, a, own.1),
        fan_body(ctx, own.0, b, own.1),
    ];
    let other_body = [
        fan_body(ctx, other.0, a, other.1),
        fan_body(ctx, other.0, b, other.1),
    ];
    if own_body[0]
        .distance(other_body[0])
        .max(own_body[1].distance(other_body[1]))
        < 0.00005
    {
        return Ok(());
    }
    let ga = ctx.wall_gradient(a)?;
    let gb = ctx.wall_gradient(b)?;
    let shades = [
        wall_gradient_world(ctx, pa, ga),
        wall_gradient_world(ctx, pb, gb),
    ];
    stitch_profiles(
        mesh,
        ctx.hex,
        anchor,
        pa,
        pb,
        own_body,
        other_body,
        own.1,
        Some(other.1),
        shades,
        true,
    );
    Ok(())
}

fn top_vertex(p: SurfacePoint, column: &VisualColumn) -> Vertex {
    Vertex {
        body: p.at_mm(column.total_mm),
        normal: p.normal,
        border: p.border,
        depth_m: 0.,
    }
}
fn shaped_top_vertex<S: MeshSource>(source: &S, p: SurfacePoint, column: &VisualColumn) -> Vertex {
    let mut v = top_vertex(p, column);
    if source.continuous_fan() {
        v.body = p.dir * (p.ground + source.local_shape_depth_m(p.dir, column));
    }
    v
}
fn top_polygon<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    poly: &[DVec2],
    column: &VisualColumn,
    wet: f32,
) {
    // Replace, rather than overlay, the flat cap. All adjoining strata use
    // the same corner map. Keep each physical sample centre at true height.
    if !ctx.melt_lips.is_empty()
        && poly.iter().any(|at| {
            ctx.melt_lips
                .get(&local_node(*at))
                .is_some_and(|l| l.weight(column.total_mm) > 0.)
        })
    {
        let centre = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
        let middle = shaped_top_vertex(ctx.source, ctx.local_point(centre), column);
        let (mat, t) = column.top();
        let first = lip_vertex(ctx, poly[0], column);
        let mut last = first;
        for i in 1..=poly.len() {
            let next = if i == poly.len() {
                first
            } else {
                lip_vertex(ctx, poly[i], column)
            };
            mesh.face(
                ctx.hex,
                anchor,
                &[middle, last, next],
                mat,
                wet,
                t,
                column.total_mm,
                Face::Top,
            );
            last = next;
        }
        return;
    }
    let quad: [Vertex; 4];
    let clipped;
    let v: &[Vertex] = if poly.len() == 4 {
        quad = std::array::from_fn(|i| lip_vertex(ctx, poly[i], column));
        &quad
    } else {
        clipped = poly
            .iter()
            .map(|&p| lip_vertex(ctx, p, column))
            .collect::<Vec<_>>();
        &clipped
    };
    let (material, thickness) = column.top();
    mesh.face(
        ctx.hex,
        anchor,
        v,
        material,
        wet,
        thickness,
        column.total_mm,
        Face::Top,
    );
}
fn coarse_triangle<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    dirs: [DVec3; 3],
) -> Result<(), String> {
    let centre = (dirs[0] + dirs[1] + dirs[2]).normalize();
    let c = ctx.source.at(centre)?;
    let (m, t) = c.top();
    let vertices: Vec<_> = dirs
        .into_iter()
        .map(|dir| {
            let (p, col) = ctx.vertex_sample(dir)?;
            let mut v = top_vertex(p, &col);
            if ctx.source.continuous_fan() {
                v.body = p.dir * (p.ground + ctx.source.shape_depth_m(p.dir, &col));
            }
            Ok::<Vertex, String>(v)
        })
        .collect::<Result<_, _>>()?;
    mesh.face(
        ctx.hex,
        anchor,
        &vertices,
        m,
        if c.edited { 0.15 } else { 0.0 },
        t,
        c.total_mm,
        Face::Top,
    );
    Ok(())
}
/// Far field, shared edge subdivisions across ALL hexes. Exactly one
/// surface entity for this field; height samples include real excavation.
pub fn far_field_mesh(
    source: &impl MeshSource,
    hex: HexId,
    steps: usize,
) -> Result<RenderedMesh, String> {
    let g = source.grid();
    let center = g.center(hex);
    let anchor = center * g.radius();
    let corners = g.corners(hex);
    let mut ctx = FieldContext::new(source, hex);
    let mut mesh = MeshBuilder::default();
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        // Always identical edge profile. A far wedge uses a small interior
        // fan, not the much more expensive full 16x16 triangular raster.
        let focus = if steps <= 1 {
            center
        } else {
            (center * 2.0 + a + b).normalize()
        };
        if steps > 1 {
            coarse_triangle(&mut ctx, &mut mesh, anchor, [center, a, focus])?;
        }
        let refined = canonical_boundary_refinements(source, hex, a, b);
        for k in 0..EDGE_STEPS {
            let sub = if refined.contains(&k) {
                R4_EDGE_SUBDIVISIONS
            } else {
                1
            };
            for j in 0..sub {
                let da = edge_direction(a, b, k * sub + j, EDGE_STEPS * sub);
                let db = edge_direction(a, b, k * sub + j + 1, EDGE_STEPS * sub);
                coarse_triangle(&mut ctx, &mut mesh, anchor, [focus, da, db])?;
            }
        }
        if steps > 1 {
            coarse_triangle(&mut ctx, &mut mesh, anchor, [center, focus, b])?;
        }
    }
    Ok(mesh.finish(anchor))
}

/// Evaluate every shared edge in one canonical endpoint order. Adjacent hexes
/// traverse it in opposite directions, but here do IDENTICAL float operations.
fn edge_direction(a: DVec3, b: DVec3, step: usize, count: usize) -> DVec3 {
    let order =
        a.x.total_cmp(&b.x)
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.z.total_cmp(&b.z));
    if order.is_gt() {
        (b * step as f64 + a * (count - step) as f64).normalize()
    } else {
        (a * (count - step) as f64 + b * step as f64).normalize()
    }
}
fn field_outline(grid: &PlanetGrid, hex: HexId) -> Vec<DVec2> {
    let c = grid.corners(hex);
    (0..c.len())
        .flat_map(|i| {
            (0..EDGE_STEPS).map(move |j| {
                grid.to_local(
                    hex,
                    edge_direction(c[i], c[(i + 1) % c.len()], j, EDGE_STEPS),
                )
            })
        })
        .collect()
}
/// One globally indexed corner calculation in a field. In particular do
/// not compute `lo + CELL_M`: that creates different f64 cache keys and
/// coordinates for the same shared corner when traversed from another cell.
fn lattice_corner(x: i32, y: i32) -> DVec2 {
    DVec2::new(f64::from(x), f64::from(y)) * CELL_M
}
fn rectangle(lo: DVec2, hi: DVec2) -> [DVec2; 4] {
    [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]
}
fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}
fn inside(poly: &[DVec2], point: DVec2) -> bool {
    poly.iter()
        .enumerate()
        .all(|(i, &a)| cross(poly[(i + 1) % poly.len()] - a, point - a) >= -EPS)
}
/// Clip a rectangle against the one shared geodesic-vertex outline. The
/// sampled curved edges use the same normalized directions between charts.
/// Exact heat accounting remains the authoritative centre-cell mask.
fn clipped_rect(outline: &[DVec2], lo: DVec2, hi: DVec2) -> Vec<DVec2> {
    let rect = rectangle(lo, hi);
    if rect.iter().all(|&p| inside(outline, p)) {
        return rect.to_vec();
    }
    let mut poly = rect.to_vec();
    for (i, &a) in outline.iter().enumerate() {
        if poly.is_empty() {
            break;
        }
        let e = outline[(i + 1) % outline.len()] - a;
        let mut next = Vec::with_capacity(poly.len() + 1);
        let mut prev = *poly.last().unwrap();
        let mut dp = cross(e, prev - a);
        for &p in &poly {
            let d = cross(e, p - a);
            if (dp >= -EPS) != (d >= -EPS) {
                let t = (dp / (dp - d)).clamp(0., 1.);
                next.push(prev + (p - prev) * t);
            }
            if d >= -EPS {
                next.push(p);
            }
            prev = p;
            dp = d;
        }
        poly = next;
    }
    poly.dedup_by(|a, b| a.distance_squared(*b) < 1e-18);
    if poly.len() > 1 && poly[0].distance_squared(*poly.last().unwrap()) < 1e-18 {
        poly.pop();
    }
    poly
}
fn boundary_skirt<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    ca: &VisualColumn,
    cb: &VisualColumn,
    shared: bool,
) {
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    // Only actually shared field boundary; never put a second top surface
    // over a fine-owned trench. Skirt protects against sub-mm projection/LOD gaps.
    if pa.border > 0.015 || pb.border > 0.015 {
        return;
    }
    // Both charts already use the identical canonical top chord. An
    // additional 15cm strip on each side duplicates physical geometry at
    // that edge and can expose bright back-to-back faces. Keep the true
    // shared profile itself; retain only the noncanonical clipping fallback.
    if shared && ctx.boundary_body(a).is_some() && ctx.boundary_body(b).is_some() {
        return;
    }
    let n = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    let da = ca.total_mm;
    let db = cb.total_mm;
    let ta = if shared {
        ctx.boundary_body(a).unwrap_or(pa.at_mm(da))
    } else {
        pa.at_mm(da)
    };
    let tb = if shared {
        ctx.boundary_body(b).unwrap_or(pb.at_mm(db))
    } else {
        pb.at_mm(db)
    };
    let (m, t) = ca.top();
    let v = [
        Vertex {
            body: ta,
            normal: n,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: tb,
            normal: n,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: tb - pb.dir * SKIRT_M,
            normal: n,
            border: 0.,
            depth_m: SKIRT_M,
        },
        Vertex {
            body: ta - pa.dir * SKIRT_M,
            normal: n,
            border: 0.,
            depth_m: SKIRT_M,
        },
    ];
    mesh.face(ctx.hex, anchor, &v, m, 0., t, 1_000_000, Face::Skirt);
}
/// A shared physical edge segment clipped to the actual field outline.
/// Full group/patch corners can lie well outside a hex; interpolating their
/// heights instead of the real clipped endpoints caused long snow slits.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EdgeChord {
    xy: [DVec2; 2],
    body: [DVec3; 2],
}
impl EdgeChord {
    fn at(&self, p: DVec2) -> Option<DVec3> {
        let e = self.xy[1] - self.xy[0];
        let q = p - self.xy[0];
        let t = q.dot(e) / e.length_squared();
        if (-1e-8..=1.0 + 1e-8).contains(&t) && cross(e, q).abs() / e.length() < 1e-8 {
            Some(self.body[0].lerp(self.body[1], t.clamp(0., 1.)))
        } else {
            None
        }
    }
}
struct CoarsePatchEdge {
    edges: [Option<EdgeChord>; 4],
}
impl CoarsePatchEdge {
    fn at(&self, p: DVec2) -> Option<DVec3> {
        self.edges.iter().flatten().find_map(|e| e.at(p))
    }
}
fn clipped_edge(poly: &[DVec2], a: DVec2, b: DVec2) -> Option<[DVec2; 2]> {
    let e = b - a;
    if e.length_squared() < 1e-18 {
        return None;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &p in poly {
        let q = p - a;
        let t = q.dot(e) / e.length_squared();
        if (-1e-7..=1. + 1e-7).contains(&t) && cross(e, q).abs() / e.length() < 1e-7 {
            lo = lo.min(t);
            hi = hi.max(t);
        }
    }
    if hi - lo < 1e-9 || !lo.is_finite() || !hi.is_finite() {
        None
    } else {
        Some([a + e * lo.clamp(0., 1.), a + e * hi.clamp(0., 1.)])
    }
}
fn coarse_rect<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    lo: DVec2,
    hi: DVec2,
) -> Result<(), String> {
    coarse_rect_with_edge(ctx, mesh, anchor, outline, lo, hi, None)
}
fn coarse_rect_with_edge<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    lo: DVec2,
    hi: DVec2,
    edge: Option<&CoarsePatchEdge>,
) -> Result<(), String> {
    let poly = clipped_rect(outline, lo, hi);
    if poly.len() < 3 {
        return Ok(());
    }
    let centre = poly.iter().fold(DVec2::ZERO, |s, p| s + *p) / poly.len() as f64;
    let (p, c) = ctx.local_sample(centre)?;
    let (m, t) = c.top();
    let mut vertices = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (pa, ca) = ctx.local_sample(a)?;
        let (pb, cb) = ctx.local_sample(b)?;
        vertices.clear();
        vertices.push(shaped_top_vertex(ctx.source, p, &c));
        let mut va = shaped_top_vertex(ctx.source, pa, &ca);
        if let Some(body) = ctx.boundary_body(a) {
            va.body = body;
            va.border = 0.;
        } else if let Some(body) = edge.and_then(|e| e.at(a)) {
            va.body = body;
        }
        vertices.push(va);
        let mut vb = shaped_top_vertex(ctx.source, pb, &cb);
        if let Some(body) = ctx.boundary_body(b) {
            vb.body = body;
            vb.border = 0.;
        } else if let Some(body) = edge.and_then(|e| e.at(b)) {
            vb.body = body;
        }
        vertices.push(vb);
        mesh.face(
            ctx.hex,
            anchor,
            &vertices,
            m,
            if c.edited { 0.15 } else { 0. },
            t,
            c.total_mm,
            Face::Top,
        );
        boundary_skirt(ctx, mesh, anchor, a, b, &ca, &cb, true);
    }
    Ok(())
}

fn sampled_chord<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    xy: [DVec2; 2],
    parent: Option<&CoarsePatchEdge>,
) -> Result<EdgeChord, String> {
    let mut body = [DVec3::ZERO; 2];
    for (i, &p) in xy.iter().enumerate() {
        let (at, c) = ctx.local_sample(p)?;
        body[i] = ctx
            .boundary_body(p)
            .or_else(|| parent.and_then(|e| e.at(p)))
            .unwrap_or(shaped_top_vertex(ctx.source, at, &c).body);
    }
    Ok(EdgeChord { xy, body })
}
fn coarse_edge<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    rect: [DVec2; 4],
    active: [bool; 4],
    parent: Option<&CoarsePatchEdge>,
) -> Result<CoarsePatchEdge, String> {
    let poly = clipped_rect(outline, rect[0], rect[2]);
    let mut edges = [None; 4];
    for i in 0..4 {
        if active[i] {
            if let Some(xy) = clipped_edge(&poly, rect[i], rect[(i + 1) % 4]) {
                edges[i] = Some(sampled_chord(ctx, xy, parent)?);
            }
        }
    }
    Ok(CoarsePatchEdge { edges })
}
/// Same clipped polygon edge used by the unrefined patch's own surface.
/// At a field boundary, return None if that patch has no owned polygon.
fn group_split(hex: HexId, gx: i32, gy: i32, fine: &BTreeSet<PatchKey>, plan: &CoarsePlan) -> bool {
    let px = gx * GROUP_PATCHES;
    let py = gy * GROUP_PATCHES;
    (py - 1..py + GROUP_PATCHES + 1).any(|y| {
        (px - 1..px + GROUP_PATCHES + 1).any(|x| {
            let (Ok(x), Ok(y)) = (i16::try_from(x), i16::try_from(y)) else {
                return false;
            };
            let k = PatchKey { hex, x, y };
            fine.contains(&k) || plan.keys.contains(&k)
        })
    })
}
fn group_constraint<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    gx: i32,
    gy: i32,
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
) -> Result<CoarsePatchEdge, String> {
    let step = PATCH_M * f64::from(GROUP_PATCHES);
    let rect = rectangle(
        DVec2::new(f64::from(gx), f64::from(gy)) * step,
        DVec2::new(f64::from(gx + 1), f64::from(gy + 1)) * step,
    );
    let split = |x, y| group_split(ctx.hex, x, y, fine, plan);
    let active = [
        !split(gx, gy - 1),
        !split(gx + 1, gy),
        !split(gx, gy + 1),
        !split(gx - 1, gy),
    ];
    coarse_edge(ctx, outline, rect, active, None)
}
fn unrefined_chord<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    neighbor: PatchKey,
    side: usize,
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
) -> Result<Option<EdgeChord>, String> {
    let gx = i32::from(neighbor.x) * PATCH_CELLS as i32;
    let gy = i32::from(neighbor.y) * PATCH_CELLS as i32;
    let n = PATCH_CELLS as i32;
    let rect = rectangle(lattice_corner(gx, gy), lattice_corner(gx + n, gy + n));
    let poly = clipped_rect(outline, rect[0], rect[2]);
    let i = (side + 2) % 4;
    let Some(xy) = clipped_edge(&poly, rect[i], rect[(i + 1) % 4]) else {
        return Ok(None);
    };
    let group_x = i32::from(neighbor.x).div_euclid(GROUP_PATCHES);
    let group_y = i32::from(neighbor.y).div_euclid(GROUP_PATCHES);
    // Same corner constraint as the actual neighbor's coarse_rect, including
    // a perpendicular 6.4m unsplit group edge at the shared corner.
    let parent = group_constraint(ctx, outline, group_x, group_y, fine, plan)?;
    Ok(Some(sampled_chord(ctx, xy, Some(&parent))?))
}
/// The only legal edge projection of a stepped block top is the *true
/// hex boundary* shared by both charts. Never drag a bare/top-snow vertex
/// up or down a full 1.6m patch chord: that produces metre-high wedges of
/// floor/snow pigment in a crater wall.
fn coarse_boundary<S: MeshSource>(ctx: &FieldContext<S>, p: DVec2) -> Option<DVec3> {
    ctx.boundary_body(p)
}
const SIDES: [(i16, i16); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn patch_neighbor(key: PatchKey, side: usize) -> Option<PatchKey> {
    let (dx, dy) = SIDES[side];
    Some(PatchKey {
        hex: key.hex,
        x: key.x.checked_add(dx)?,
        y: key.y.checked_add(dy)?,
    })
}
#[derive(Clone, Debug, PartialEq)]
enum CoarseInterface {
    Stepped(BTreeMap<(i32, i32), CoarseBlock>),
    Unrefined(EdgeChord),
}
#[derive(Clone, Debug)]
struct CoarsePlan {
    keys: BTreeSet<PatchKey>,
    divisions: i32,
    // Frozen source columns/chords of actual displayed coarse neighbors of
    // exact patches. Arc allows a cheap active/staged plan reference; no
    // new persistent gameplay state and no duplicate render surfaces.
    interfaces: std::sync::Arc<BTreeMap<(PatchKey, usize), CoarseInterface>>,
    // Real piecewise representative columns for the published background.
    // Frozen once with interfaces, not recomputed across an upload swap.
    tiles: std::sync::Arc<Vec<CoarseTile>>,
    // Exact removal revision of every refined coarse patch at the snapshot
    // used to build this mesh. Staging keeps its old stamp until publish.
    contact_stamps: std::sync::Arc<BTreeMap<PatchKey, u64>>,
}
impl PartialEq for CoarsePlan {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys && self.divisions == other.divisions
    }
}
impl Default for CoarsePlan {
    fn default() -> Self {
        Self {
            keys: BTreeSet::new(),
            divisions: 8,
            interfaces: Default::default(),
            tiles: Default::default(),
            contact_stamps: Default::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
struct CoarseBlock {
    lo: DVec2,
    hi: DVec2,
    poly: Vec<DVec2>,
    column: VisualColumn,
    fan: Option<FanCell>,
    // Only the interface clone: immutable three actual displayed R9 edge
    // knots. A subsequent staged fine build must not sample a newer shoulder
    // while the matching coarse background still owns the older edge.
    frozen_edit_edge: Option<(DVec2, DVec2, [DVec3; 3])>,
}
fn block_at<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    lo: DVec2,
    hi: DVec2,
) -> Result<Option<CoarseBlock>, String> {
    let poly = clipped_rect(outline, lo, hi);
    if poly.len() < 3 {
        return Ok(None);
    }
    let centre = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
    let dir = ctx.source.grid().from_local(ctx.hex, centre);
    let column = ctx.source.at(dir)?;
    let fan = if ctx.source.continuous_fan()
        && column.total_mm > 0
        && (hi - lo - DVec2::splat(CELL_M)).length_squared() < 1e-14
    {
        let xy = (lo / CELL_M).round();
        smooth_surface::fan_cell_with(
            ctx.source.grid(),
            ctx.hex,
            xy.x as i32,
            xy.y as i32,
            |x, y| {
                ctx.source
                    .cell_at(ctx.hex, x, y)
                    .ok()
                    .map(|c| fan_column_point(ctx.source, ctx.hex, x, y, &c))
            },
        )
        .filter(|f| f.smoothed)
    } else {
        None
    };
    Ok(Some(CoarseBlock {
        lo,
        hi,
        poly,
        column,
        fan,
        frozen_edit_edge: None,
    }))
}
/// Bounded near background tiles. Integer reference-cell bounds make a
/// large uniform group and its small physical neighbor share exact edges.
#[derive(Clone, Debug)]
struct CoarseTile {
    gx: i32,
    gy: i32,
    size: i32,
    block: CoarseBlock,
}
const MAX_NATURAL_COARSE_TILES: usize = 3072;
const MIN_NATURAL_COARSE_CELLS: i32 = 16; // 0.4m technical visual discretization.
// E227 R3: only the true edited discontinuity is adaptively refined.
// Keep the original coarse/base leaf count and enforce a bounded additional
// allowance per near field. No exact patch slots or global raster allocated.
const MAX_EXTRA_RIM_LEAVES: usize = 3072;
const MAX_EXTRA_R4_FAN_LEAVES: usize = 6144;
const MIN_RIM_CELLS: i32 = 2; // 5cm, eight times finer than the old 40cm step.

struct TileLookup {
    step: i32,
    rows: BTreeMap<i32, Vec<(i32, i32, usize)>>,
}
impl TileLookup {
    fn new(tiles: &[CoarseTile], step: i32) -> Self {
        let mut rows = BTreeMap::<i32, Vec<(i32, i32, usize)>>::new();
        for (i, t) in tiles.iter().enumerate() {
            let x = t.gx.div_euclid(step);
            let y = t.gy.div_euclid(step);
            let n = t.size / step;
            for yy in y..y + n {
                rows.entry(yy).or_default().push((x, x + n, i));
            }
        }
        for row in rows.values_mut() {
            row.sort_by_key(|r| r.0);
        }
        Self { step, rows }
    }
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let row = self.rows.get(&y.div_euclid(self.step))?;
        let xx = x.div_euclid(self.step);
        let i = row.partition_point(|r| r.0 <= xx).checked_sub(1)?;
        (xx < row[i].1).then_some(row[i].2)
    }
}
fn tile_at<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    gx: i32,
    gy: i32,
    size: i32,
) -> Result<Option<CoarseTile>, String> {
    Ok(block_at(
        ctx,
        outline,
        lattice_corner(gx, gy),
        lattice_corner(gx + size, gy + size),
    )?
    .map(|block| CoarseTile {
        gx,
        gy,
        size,
        block,
    }))
}
/// A large natural tile is retained only when actual reference columns at
/// its representative and sampled interior agree in depth/pigment. Split
/// mixed 8m macro strata adaptively; do not generate a snow triangle from
/// mismatched low/high sampled vertices (coast ray +1.45m false ramp).
fn tile_varies<S: MeshSource>(
    ctx: &FieldContext<S>,
    outline: &[DVec2],
    t: &CoarseTile,
) -> Result<bool, String> {
    let c = &t.block.column;
    let d = ctx.source.grid().from_local(
        ctx.hex,
        t.block.poly.iter().copied().sum::<DVec2>() / t.block.poly.len() as f64,
    );
    let center_depth = if ctx.source.continuous_fan() {
        ctx.source.shape_depth_m(d, c)
    } else {
        f64::from(c.total_mm) / 1000.
    };
    for dy in [0, t.size / 2, t.size - 1] {
        for dx in [0, t.size / 2, t.size - 1] {
            let p = cell_center(t.gx + dx, t.gy + dy);
            if !inside(outline, p) {
                continue;
            }
            let v = ctx.source.cell_at(ctx.hex, t.gx + dx, t.gy + dy)?;
            if (ctx.source.continuous_fan()
                && (ctx
                    .source
                    .shape_depth_m(ctx.source.grid().from_local(ctx.hex, p), &v)
                    - center_depth)
                    .abs()
                    >= 2. * CELL_M)
                || v.total_mm.abs_diff(c.total_mm) >= (2. * CELL_M * 1000.) as u32
                || v.top().0 != c.top().0
                || v.edited != c.edited
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
fn background_tiles<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
) -> Result<Vec<CoarseTile>, String> {
    background_tiles_impl(ctx, outline, fine, plan, e227_enabled())
}
fn background_tiles_impl<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
    refine_rims: bool,
) -> Result<Vec<CoarseTile>, String> {
    let n = PATCH_CELLS as i32;
    let group = n * GROUP_PATCHES;
    let lo = outline
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |s, &p| s.min(p));
    let hi = outline
        .iter()
        .fold(DVec2::splat(f64::NEG_INFINITY), |s, &p| s.max(p));
    let lower = (lo / (group as f64 * CELL_M)).floor();
    let upper = (hi / (group as f64 * CELL_M)).ceil();
    let mut mandatory = Vec::new();
    let mut natural = Vec::new();
    let cells = n / plan.divisions;
    let hex = ctx.hex;
    let key = |x: i32, y: i32| -> Option<PatchKey> {
        Some(PatchKey {
            hex,
            x: i16::try_from(x).ok()?,
            y: i16::try_from(y).ok()?,
        })
    };
    for gy in lower.y as i32..upper.y as i32 {
        for gx in lower.x as i32..upper.x as i32 {
            if !group_split(hex, gx, gy, fine, plan) {
                if let Some(t) = tile_at(ctx, outline, gx * group, gy * group, group)? {
                    natural.push(t);
                }
                continue;
            }
            for py in gy * GROUP_PATCHES..(gy + 1) * GROUP_PATCHES {
                for px in gx * GROUP_PATCHES..(gx + 1) * GROUP_PATCHES {
                    let Some(k) = key(px, py) else {
                        continue;
                    };
                    if fine.contains(&k) {
                        continue;
                    }
                    if plan.keys.contains(&k) {
                        for y in 0..plan.divisions {
                            for x in 0..plan.divisions {
                                if let Some(t) = tile_at(
                                    ctx,
                                    outline,
                                    px * n + x * cells,
                                    py * n + y * cells,
                                    cells,
                                )? {
                                    mandatory.push(t);
                                }
                            }
                        }
                    } else if let Some(t) = tile_at(ctx, outline, px * n, py * n, n)? {
                        natural.push(t);
                    }
                }
            }
        }
    }
    if refine_rims {
        mandatory = refine_actual_rim_leaves(ctx, outline, mandatory, plan)?;
    }
    // First refine actual material discontinuities nearest the excavation.
    // Budget counts leaves, never drops an initial tile or increases the
    // exact-patch cap. A huge uniform field retains its inexpensive groups.
    let distance = |t: &CoarseTile| {
        let x = f64::from(t.gx + t.size / 2) * CELL_M;
        let y = f64::from(t.gy + t.size / 2) * CELL_M;
        let p = DVec2::new(x, y);
        fine.iter()
            .chain(plan.keys.iter())
            .filter(|k| k.hex == hex)
            .map(|k| {
                p.distance_squared(
                    (DVec2::new(f64::from(k.x), f64::from(k.y)) + DVec2::splat(0.5)) * PATCH_M,
                )
            })
            .fold(p.length_squared() + 1_000_000., f64::min)
    };
    natural.sort_by(|a, b| {
        distance(a)
            .total_cmp(&distance(b))
            .then_with(|| (a.gx, a.gy).cmp(&(b.gx, b.gy)))
    });
    let mut leaves = natural.len();
    let cap = MAX_NATURAL_COARSE_TILES.max(leaves);
    let mut pending = VecDeque::from(natural);
    while let Some(t) = pending.pop_front() {
        if t.size > MIN_NATURAL_COARSE_CELLS && leaves + 3 <= cap && tile_varies(ctx, outline, &t)?
        {
            let half = t.size / 2;
            let mut children = Vec::new();
            for dy in [0, half] {
                for dx in [0, half] {
                    if let Some(c) = tile_at(ctx, outline, t.gx + dx, t.gy + dy, half)? {
                        children.push(c);
                    }
                }
            }
            if !children.is_empty() {
                leaves = leaves - 1 + children.len();
                for c in children.into_iter().rev() {
                    pending.push_front(c);
                }
                continue;
            }
        }
        mandatory.push(t);
    }
    Ok(mandatory)
}
/// Tiered breadth-first refinement of genuine depth changes, not all
/// edited flat floor tiles. A 40cm representative block can accidentally
/// cut an 8m wall half a metre away from its real contour. The same genuine
/// reference source supplies every child; do not interpolate artificial mass.
fn refine_actual_rim_leaves<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    tiles: Vec<CoarseTile>,
    plan: &CoarsePlan,
) -> Result<Vec<CoarseTile>, String> {
    let changed = ctx.source.changed_patches(ctx.hex);
    if changed.is_empty() {
        return Ok(tiles);
    }
    let mut leaves = tiles.len();
    let cap = leaves
        + if ctx.source.continuous_fan() {
            MAX_EXTRA_R4_FAN_LEAVES
        } else {
            MAX_EXTRA_RIM_LEAVES
        };
    let min_size = if ctx.source.continuous_fan() {
        1
    } else {
        MIN_RIM_CELLS
    };
    let n = PATCH_CELLS as i32;
    // Existing cap is unchanged. At most one eighth of the same extra
    // budget can be consumed by the newly eligible fine chart shoulder;
    // all earlier genuine edited-rim tests and priorities remain in force.
    let mut seam_extra = 0usize;
    let mut edit_extra = 0usize;
    let mut out = Vec::new();
    let mut pending = VecDeque::from(tiles);
    while let Some(t) = pending.pop_front() {
        let key = PatchKey {
            hex: ctx.hex,
            x: t.gx.div_euclid(n) as i16,
            y: t.gy.div_euclid(n) as i16,
        };
        let near_changed = changed.contains(&key)
            || ctx.source.continuous_fan()
                && (0..4)
                    .any(|side| patch_neighbor(key, side).is_some_and(|n| changed.contains(&n)))
            || ctx.source.edit_shoulder()
                && super::smooth_edit::dependency_patches(key)
                    .into_iter()
                    .any(|k| changed.contains(&k));
        let centre = t.block.poly.iter().copied().sum::<DVec2>() / t.block.poly.len() as f64;
        let near_chart = ctx.source.continuous_fan()
            && ctx.local_point(centre).border <= 0.5 + f64::from(t.size) * CELL_M * 0.71;
        if t.size <= min_size || leaves + 3 > cap || !near_changed || !plan.keys.contains(&key) {
            out.push(t);
            continue;
        }
        let mut min = t.block.column.total_mm;
        let mut max = min;
        let mut edited = t.block.column.edited;
        let mut shape_min = f64::INFINITY;
        let mut shape_max = f64::NEG_INFINITY;
        let mut natural = false;
        let mut local_min = f64::INFINITY;
        let mut local_max = f64::NEG_INFINITY;
        let mut edit_curved = false;
        // For each level, sample corners and center on the *true reference
        // cell lattice*. Include one cell on either side of the block's
        // closed edge to refine a contour which lands exactly at that edge.
        let offsets = [0, t.size / 2, t.size - 1];
        for (dx, dy) in offsets
            .into_iter()
            .flat_map(|x| offsets.into_iter().map(move |y| (x, y)))
            .chain([
                (-1, t.size / 2),
                (t.size, t.size / 2),
                (t.size / 2, -1),
                (t.size / 2, t.size),
            ])
        {
            let at = cell_center(t.gx + dx, t.gy + dy);
            if !inside(outline, at) {
                continue;
            }
            let c = ctx.source.cell_at(ctx.hex, t.gx + dx, t.gy + dy)?;
            min = min.min(c.total_mm);
            max = max.max(c.total_mm);
            edited |= c.edited;
            if ctx.source.continuous_fan()
                && (t.size > 4 || near_chart || ctx.source.edit_shoulder())
            {
                let m = ctx
                    .source
                    .shape_depth_m(ctx.source.grid().from_local(ctx.hex, at), &c);
                shape_min = shape_min.min(m);
                shape_max = shape_max.max(m);
                natural |= (m - f64::from(c.total_mm) / 1000.).abs() > 1e-8;
                if ctx.source.edit_shoulder() {
                    let local = ctx
                        .source
                        .local_shape_depth_m(ctx.source.grid().from_local(ctx.hex, at), &c);
                    local_min = local_min.min(local);
                    local_max = local_max.max(local);
                    edit_curved |= (local - m).abs() > 1e-7;
                }
            }
        }
        // Existing fine budget and real edited-rim precedence stay intact;
        // a genuinely curved macro shoulder gets <=10cm coarse sampling
        // only when its measured span merits it, no global full raster.
        let ordinary = (edited && max - min >= DEEP_RIM_MM)
            || (natural && t.size > 4 && shape_max - shape_min > 0.08);
        // Actual chart-collar residual variation on real selected near
        // leaves only. Refining smaller 2.5/5cm shapes avoids a false
        // representative block wall across gentle rounded slopes.
        let seam = near_chart
            && natural
            && seam_extra + 3 <= MAX_EXTRA_R4_FAN_LEAVES / 8
            && (shape_max - shape_min > 0.025 || (edited && max - min >= 50));
        // Preserve actual R4/R7 deep-boundary precedence; cap new broad
        // shoulder leaves to one quarter of existing additional allowance.
        let edit = ctx.source.edit_shoulder()
            && edit_curved
            && t.size > 1
            && local_max - local_min > 0.025
            && edit_extra + 3 <= MAX_EXTRA_R4_FAN_LEAVES / 4;
        if ordinary || seam || edit {
            let half = t.size / 2;
            let mut children = Vec::new();
            for dy in [0, half] {
                for dx in [0, half] {
                    if let Some(c) = tile_at(ctx, outline, t.gx + dx, t.gy + dy, half)? {
                        children.push(c);
                    }
                }
            }
            if !children.is_empty() {
                leaves = leaves - 1 + children.len();
                if !ordinary && seam {
                    seam_extra += children.len().saturating_sub(1);
                } else if !ordinary {
                    edit_extra += children.len().saturating_sub(1);
                }
                // Breadth first so a single front cannot consume the entire
                // allowance before the remaining actual ring is represented.
                pending.extend(children);
                continue;
            }
        }
        out.push(t);
    }
    debug_assert!(out.len() <= cap);
    Ok(out)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileNeighbor {
    Tile(usize),
    Fine(PatchKey),
    Boundary,
}
fn tile_neighbor(
    lookup: &TileLookup,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
    p: DVec2,
    side: usize,
) -> TileNeighbor {
    let outward = [DVec2::NEG_Y, DVec2::X, DVec2::Y, DVec2::NEG_X][side];
    let xy = ((p + outward * (CELL_M * 0.25)) / CELL_M).floor();
    let (x, y) = (xy.x as i32, xy.y as i32);
    if let Some(i) = lookup.at(x, y) {
        return TileNeighbor::Tile(i);
    }
    let n = PATCH_CELLS as i32;
    let k = i16::try_from(x.div_euclid(n))
        .ok()
        .zip(i16::try_from(y.div_euclid(n)).ok())
        .map(|(x, y)| PatchKey { hex, x, y });
    if let Some(k) = k.filter(|k| fine.contains(k)) {
        TileNeighbor::Fine(k)
    } else {
        TileNeighbor::Boundary
    }
}
fn tile_edge_runs(
    lookup: &TileLookup,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
    a: DVec2,
    b: DVec2,
    side: usize,
) -> Vec<(DVec2, DVec2, TileNeighbor)> {
    let axis = side % 2;
    let qa = a[axis];
    let qb = b[axis];
    let lo = qa.min(qb);
    let hi = qa.max(qb);
    let step = f64::from(lookup.step) * CELL_M;
    let mut points = vec![a];
    let mut inner = Vec::new();
    for i in ((lo / step).floor() as i32 + 1)..((hi / step).ceil() as i32) {
        let x = f64::from(i * lookup.step) * CELL_M;
        if x > lo + 1e-9 && x < hi - 1e-9 {
            let mut p = a;
            p[axis] = x;
            inner.push(p);
        }
    }
    if qb < qa {
        inner.reverse();
    }
    points.extend(inner);
    points.push(b);
    let mut runs = Vec::<(DVec2, DVec2, TileNeighbor)>::new();
    for p in points.windows(2) {
        let n = tile_neighbor(lookup, hex, fine, (p[0] + p[1]) * 0.5, side);
        if let Some(last) = runs.last_mut()
            && last.2 == n
        {
            last.1 = p[1];
        } else {
            runs.push((p[0], p[1], n));
        }
    }
    let mut out = Vec::new();
    for (a, b, n) in runs {
        if matches!(n, TileNeighbor::Fine(_)) {
            let p = fine_edge_points(a, b, side);
            out.extend(p.windows(2).map(|p| (p[0], p[1], n)));
        } else {
            out.push((a, b, n));
        }
    }
    out
}
/// Clip an actual immutable E96 natural column boundary inside coarse
/// tiles rather than moving its entire wall to the nearest 0.4m grid edge.
/// The 2.5cm reference-cell ownership determines each intersection;
/// both sides use exactly the same polygon edge. No extra top shell.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct NaturalPlane {
    axis: usize,
    upper_key: i64,
}
#[derive(Clone, Debug)]
struct MacroVertex {
    p: DVec2,
    on: BTreeSet<NaturalPlane>,
}
impl MacroVertex {
    fn new(p: DVec2) -> Self {
        Self {
            p,
            on: BTreeSet::new(),
        }
    }
}
fn local_node(p: DVec2) -> (i64, i64) {
    ((p.x * 1e7).round() as i64, (p.y * 1e7).round() as i64)
}
fn macro_side<S: MeshSource>(ctx: &FieldContext<S>, v: &MacroVertex, plane: NaturalPlane) -> i8 {
    if v.on.contains(&plane) {
        0
    } else if ctx
        .source
        .natural_macro_key(ctx.hex, v.p)
        .is_some_and(|k| k[plane.axis] >= plane.upper_key)
    {
        1
    } else {
        -1
    }
}
/// Symmetric root on a reference-cell ownership edge. Both charts inside
/// one field and both tiles use the same local normalized segment.
fn macro_cross<S: MeshSource>(
    ctx: &FieldContext<S>,
    a: &MacroVertex,
    b: &MacroVertex,
    plane: NaturalPlane,
) -> MacroVertex {
    let (a, b) = if local_node(a.p) <= local_node(b.p) {
        (a, b)
    } else {
        (b, a)
    };
    if a.on.contains(&plane) {
        return a.clone();
    }
    if b.on.contains(&plane) {
        return b.clone();
    }
    let sign = macro_side(ctx, a, plane);
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..28 {
        let t = (lo + hi) * 0.5;
        let p = a.p.lerp(b.p, t);
        let same = ctx
            .source
            .natural_macro_key(ctx.hex, p)
            .is_some_and(|k| k[plane.axis] >= plane.upper_key)
            == (sign > 0);
        if same {
            lo = t;
        } else {
            hi = t;
        }
    }
    let mut on = a.on.intersection(&b.on).copied().collect::<BTreeSet<_>>();
    on.insert(plane);
    MacroVertex {
        p: a.p.lerp(b.p, (lo + hi) * 0.5),
        on,
    }
}
fn push_macro_vertex(out: &mut Vec<MacroVertex>, v: MacroVertex) {
    if let Some(last) = out
        .last_mut()
        .filter(|last| last.p.distance_squared(v.p) < 1e-14)
    {
        last.on.extend(v.on);
    } else {
        out.push(v);
    }
}
fn clean_macro_poly(mut p: Vec<MacroVertex>) -> Vec<MacroVertex> {
    if p.len() > 1 && p[0].p.distance_squared(p.last().unwrap().p) < 1e-14 {
        let last = p.pop().unwrap();
        p[0].on.extend(last.on);
    }
    p
}
fn macro_clip<S: MeshSource>(
    ctx: &FieldContext<S>,
    poly: &[MacroVertex],
    plane: NaturalPlane,
    side: i8,
) -> Vec<MacroVertex> {
    let mut out = Vec::new();
    if poly.len() < 3 {
        return out;
    }
    let mut a = poly.last().unwrap();
    let mut sa = macro_side(ctx, a, plane);
    for b in poly {
        let sb = macro_side(ctx, b, plane);
        if sa * sb < 0 {
            push_macro_vertex(&mut out, macro_cross(ctx, a, b, plane));
        }
        if sb * side >= 0 {
            push_macro_vertex(&mut out, b.clone());
        }
        a = b;
        sa = sb;
    }
    clean_macro_poly(out)
}
fn macro_poly_area(poly: &[MacroVertex]) -> f64 {
    if poly.len() < 3 {
        return 0.;
    }
    let anchor = poly[0].p;
    poly.windows(2)
        .map(|p| cross(p[0].p - anchor, p[1].p - anchor))
        .sum::<f64>()
        * 0.5
}
fn macro_convex(poly: &[MacroVertex]) -> bool {
    poly.len() >= 3
        && (0..poly.len()).all(|i| {
            let a = poly[i].p;
            let b = poly[(i + 1) % poly.len()].p;
            let c = poly[(i + 2) % poly.len()].p;
            cross(b - a, c - b) >= -1e-10
        })
}
fn natural_tile_planes<S: MeshSource>(
    ctx: &FieldContext<S>,
    tile: &CoarseTile,
    changed: &BTreeSet<PatchKey>,
    touches_fine: bool,
) -> Option<BTreeSet<NaturalPlane>> {
    if touches_fine || tile.block.column.edited {
        return None;
    }
    let n = PATCH_CELLS as i32;
    for y in tile.gy.div_euclid(n)..=(tile.gy + tile.size - 1).div_euclid(n) {
        for x in tile.gx.div_euclid(n)..=(tile.gx + tile.size - 1).div_euclid(n) {
            let k = PatchKey {
                hex: ctx.hex,
                x: i16::try_from(x).ok()?,
                y: i16::try_from(y).ok()?,
            };
            if changed.contains(&k) {
                return None;
            }
        }
    }
    let centre = tile.block.poly.iter().copied().sum::<DVec2>() / tile.block.poly.len() as f64;
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for p in tile
        .block
        .poly
        .iter()
        .copied()
        .chain(std::iter::once(centre))
    {
        let key = ctx.source.natural_macro_key(ctx.hex, p)?;
        for axis in 0..3 {
            lo[axis] = lo[axis].min(key[axis]);
            hi[axis] = hi[axis].max(key[axis]);
        }
    }
    let mut planes = BTreeSet::new();
    for axis in 0..3 {
        // A 6.4m tile cannot span more than a few global 8m cells.
        if hi[axis] - lo[axis] > 3 {
            return None;
        }
        for upper_key in lo[axis] + 1..=hi[axis] {
            planes.insert(NaturalPlane { axis, upper_key });
        }
    }
    Some(planes)
}
type TileEdge = (DVec2, DVec2, Option<usize>, TileNeighbor);
#[derive(Clone)]
struct NaturalPiece {
    poly: Vec<MacroVertex>,
    column: VisualColumn,
}
/// A triangle is split by a chord spanning its actual macro crossings.
/// Its two children cover exactly the same area even when the true
/// quantized contour is slightly stepped. Keep bounds per plane so a
/// very small polygon's centroid cannot select the opposite material.
fn natural_triangle<S: MeshSource>(
    ctx: &FieldContext<S>,
    tri: Vec<MacroVertex>,
    planes: &BTreeSet<NaturalPlane>,
    columns: &mut BTreeMap<[i64; 3], VisualColumn>,
) -> Vec<NaturalPiece> {
    let mut pending = vec![(tri, [i64::MIN; 3], [i64::MAX; 3])];
    for &plane in planes {
        let mut next = Vec::new();
        for (poly, lo, hi) in pending {
            let signs = poly
                .iter()
                .map(|p| macro_side(ctx, p, plane))
                .collect::<Vec<_>>();
            // Each triangle and its split polygons keep one shared contour.
            // An all-on-plane zero-area child cannot own a separate top.
            let positive = signs.iter().any(|&s| s > 0);
            let negative = signs.iter().any(|&s| s < 0);
            if !positive && !negative {
                // Preserve topology in the rare quantized corner case; the
                // centre key still deterministically selects a real column.
                next.push((poly, lo, hi));
                continue;
            }
            if positive && negative {
                for side in [-1, 1] {
                    let clipped = macro_clip(ctx, &poly, plane, side);
                    if macro_poly_area(&clipped) > 1e-12 {
                        let (mut l, mut h) = (lo, hi);
                        if side < 0 {
                            h[plane.axis] = h[plane.axis].min(plane.upper_key - 1);
                        } else {
                            l[plane.axis] = l[plane.axis].max(plane.upper_key);
                        }
                        if l[plane.axis] <= h[plane.axis] {
                            next.push((clipped, l, h));
                        }
                    }
                }
            } else {
                let (mut l, mut h) = (lo, hi);
                if positive {
                    l[plane.axis] = l[plane.axis].max(plane.upper_key);
                } else {
                    h[plane.axis] = h[plane.axis].min(plane.upper_key - 1);
                }
                if l[plane.axis] <= h[plane.axis] {
                    next.push((poly, l, h));
                }
            }
        }
        pending = next;
    }
    pending
        .into_iter()
        .filter_map(|(poly, lo, hi)| {
            let centre = poly.iter().map(|v| v.p).sum::<DVec2>() / poly.len() as f64;
            let mut key = ctx.source.natural_macro_key(ctx.hex, centre)?;
            for axis in 0..3 {
                key[axis] = key[axis].clamp(lo[axis], hi[axis]);
            }
            let column = if let Some(c) = columns.get(&key) {
                c.clone()
            } else {
                let c = ctx.source.natural_macro_column(key)?;
                columns.insert(key, c.clone());
                c
            };
            Some(NaturalPiece { poly, column })
        })
        .collect()
}
/// Shared rectangle edges are first segmented at all real macro crossings
/// relevant to either adjacent tile. This also splits the unedited/edited
/// tile seam; the subsequent polygon graph has two owners per interior edge.
fn macro_boundary_vertices<S: MeshSource>(
    ctx: &FieldContext<S>,
    a: DVec2,
    b: DVec2,
    planes: &BTreeSet<NaturalPlane>,
) -> Vec<MacroVertex> {
    let mut pts = vec![MacroVertex::new(a), MacroVertex::new(b)];
    for &plane in planes {
        let mut next = Vec::new();
        for v in pts.windows(2) {
            push_macro_vertex(&mut next, v[0].clone());
            if macro_side(ctx, &v[0], plane) * macro_side(ctx, &v[1], plane) < 0 {
                push_macro_vertex(&mut next, macro_cross(ctx, &v[0], &v[1], plane));
            }
        }
        push_macro_vertex(&mut next, pts.last().unwrap().clone());
        pts = next;
    }
    pts
}
/// R5: the original boundary vertices must meet the canonical near/far/exact
/// profile, but that projection can be metres away from the adjacent real
/// column at an E96 terrace crossing. Partition the existing polygons into a
/// half-cell collar and intact interiors. Every inner wall vertex then keeps
/// its correct real layer height; only the narrow, closed seam collar tapers
/// to the common chart profile. No changes to depth, ownership, hit query,
/// field outline or top area; no second shell and no overlap.
const R5_CHART_COLLAR_M: f64 = CELL_M * 0.5;
fn split_chart_collar(
    poly: &[MacroVertex],
    a: DVec2,
    b: DVec2,
) -> Option<(Vec<MacroVertex>, Vec<MacroVertex>)> {
    let e = b - a;
    let len = e.length();
    if len < 1e-10 || poly.len() < 3 {
        return None;
    }
    let distance = |v: &MacroVertex| cross(e, v.p - a) / len - R5_CHART_COLLAR_M;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in poly {
        let d = distance(v);
        lo = lo.min(d);
        hi = hi.max(d);
    }
    if lo >= -1e-9 || hi <= 1e-9 {
        return None;
    }
    let mut inside = Vec::with_capacity(poly.len() + 1);
    let mut strip = Vec::with_capacity(poly.len() + 1);
    let mut prev = poly.last().unwrap();
    let mut dprev = distance(prev);
    for at in poly {
        let d = distance(at);
        if (dprev < 0. && d > 0.) || (dprev > 0. && d < 0.) {
            // Opposite walks of a shared edge evaluate identical cut points.
            let ord = prev
                .p
                .x
                .total_cmp(&at.p.x)
                .then_with(|| prev.p.y.total_cmp(&at.p.y));
            let (v0, v1, d0, d1) = if ord.is_gt() {
                (at, prev, d, dprev)
            } else {
                (prev, at, dprev, d)
            };
            let cut = MacroVertex {
                p: v0.p.lerp(v1.p, (d0 / (d0 - d1)).clamp(0., 1.)),
                on: v0.on.intersection(&v1.on).copied().collect(),
            };
            push_macro_vertex(&mut inside, cut.clone());
            push_macro_vertex(&mut strip, cut);
        }
        if d >= 0. {
            push_macro_vertex(&mut inside, at.clone());
        }
        if d <= 0. {
            push_macro_vertex(&mut strip, at.clone());
        }
        prev = at;
        dprev = d;
    }
    let inside = clean_macro_poly(inside);
    let strip = clean_macro_poly(strip);
    let original = macro_poly_area(poly);
    let a = macro_poly_area(&inside);
    let b = macro_poly_area(&strip);
    if a <= 1e-12
        || b <= 1e-12
        || (original - a - b).abs() > 1e-9 * original.max(1.)
        || !macro_convex(&inside)
        || !macro_convex(&strip)
    {
        return None;
    }
    Some((inside, strip))
}
fn chart_collar_pieces<S: MeshSource>(
    ctx: &FieldContext<S>,
    pieces: Vec<NaturalPiece>,
) -> Vec<NaturalPiece> {
    if !ctx.source.continuous_fan() {
        return pieces;
    }
    let mut result = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let lo = piece
            .poly
            .iter()
            .map(|v| v.p)
            .fold(DVec2::splat(f64::INFINITY), DVec2::min);
        let hi = piece
            .poly
            .iter()
            .map(|v| v.p)
            .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max);
        // Real fan cells are strictly within one chart: do not split their
        // actual shared query triangulation and material intersection.
        let key = fan_key(piece.poly.iter().map(|v| v.p).sum::<DVec2>() / piece.poly.len() as f64);
        if ctx.fan_cells.contains_key(&key) {
            result.push(piece);
            continue;
        }
        let expand = DVec2::splat(R5_CHART_COLLAR_M + 1e-7);
        let mut pending = vec![piece];
        // All pieces near an edge use the same local planes, including a
        // neighbor not touching the outline. Residual collinear interval
        // junctions use the existing polygon graph, never a new mesh owner.
        for profile in &ctx.boundary {
            let pmin = profile.a.min(profile.b) - expand;
            let pmax = profile.a.max(profile.b) + expand;
            if lo.x > pmax.x || lo.y > pmax.y || hi.x < pmin.x || hi.y < pmin.y {
                continue;
            }
            let mut next = Vec::with_capacity(pending.len() + 1);
            for piece in pending {
                if let Some((inside, strip)) = split_chart_collar(&piece.poly, profile.a, profile.b)
                {
                    next.push(NaturalPiece {
                        poly: inside,
                        column: piece.column.clone(),
                    });
                    next.push(NaturalPiece {
                        poly: strip,
                        column: piece.column,
                    });
                } else {
                    next.push(piece);
                }
            }
            pending = next;
        }
        result.extend(pending);
    }
    result
}

fn render_natural_pieces<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    tiles: &[CoarseTile],
    fine: &BTreeSet<PatchKey>,
    edges: &[Vec<TileEdge>],
    planes: &[Option<BTreeSet<NaturalPlane>>],
) -> Result<(), String> {
    let mut columns = BTreeMap::new();
    let mut pieces = Vec::new();
    for (i, tile) in tiles.iter().enumerate() {
        let b = &tile.block;
        if let Some(fan) = ctx.fan_cells.get(&(tile.gx, tile.gy)) {
            // Actual one-cell near-rim leaf. Use the same optionally flipped
            // quadrant facets as exact patches and the physical query. Their
            // perimeter has the existing shared half-cell nodes; residual
            // T-junctions use the existing graph's collinear interval weld.
            let p = FAN_UV.map(|uv| lattice_corner(tile.gx, tile.gy) + uv * CELL_M);
            for tri in fan_triangles(fan) {
                pieces.push(NaturalPiece {
                    poly: tri.into_iter().map(|j| MacroVertex::new(p[j])).collect(),
                    column: b.column.clone(),
                });
            }
            continue;
        }
        let centre = b.poly.iter().copied().sum::<DVec2>() / b.poly.len() as f64;
        for &(a, q, _, neighbour) in &edges[i] {
            let mut segment_planes = planes[i].clone().unwrap_or_default();
            if let TileNeighbor::Tile(j) = neighbour {
                if let Some(p) = &planes[j] {
                    segment_planes.extend(p);
                }
            }
            let boundary = macro_boundary_vertices(ctx, a, q, &segment_planes);
            for v in boundary.windows(2) {
                let tri = vec![MacroVertex::new(centre), v[0].clone(), v[1].clone()];
                if macro_poly_area(&tri) <= 1e-12 {
                    continue;
                }
                if let Some(planes) = &planes[i] {
                    let cut = natural_triangle(ctx, tri.clone(), planes, &mut columns);
                    let area = macro_poly_area(&tri);
                    let child_area = cut.iter().map(|p| macro_poly_area(&p.poly)).sum::<f64>();
                    // Do not publish an open top if a numerical corner case
                    // lost a split child. Preserve the measured representative
                    // as the bounded LOD fallback and expose the defect count.
                    if cut.is_empty()
                        || cut.iter().any(|p| !macro_convex(&p.poly))
                        || (area - child_area).abs() > 1e-7 * area.max(1.)
                    {
                        mesh.stats.macro_fallbacks += 1;
                        pieces.push(NaturalPiece {
                            poly: tri,
                            column: b.column.clone(),
                        });
                    } else {
                        pieces.extend(cut);
                    }
                } else {
                    pieces.push(NaturalPiece {
                        poly: tri,
                        column: b.column.clone(),
                    });
                }
            }
        }
    }
    // Restrict canonical projection to actual subcell closure strip.
    let pieces = chart_collar_pieces(ctx, pieces);
    // Each triangle/polygon contributes an actual directed edge. Matching
    // two pieces by canonical local endpoints yields an exactly shared
    // profile and one high-column wall. No duplicate top triangles.
    let mut graph = BTreeMap::<((i64, i64), (i64, i64)), Vec<(usize, DVec2, DVec2)>>::new();
    for (i, piece) in pieces.iter().enumerate() {
        let col = &piece.column;
        let (mat, thickness) = col.top();
        let key = fan_key(piece.poly.iter().map(|v| v.p).sum::<DVec2>() / piece.poly.len() as f64);
        if ctx.fan_cells.contains_key(&key) {
            let poly = piece.poly.iter().map(|v| v.p).collect::<Vec<_>>();
            for j in 1..poly.len() - 1 {
                fan_emit_triangle(
                    ctx,
                    mesh,
                    anchor,
                    &[poly[0], poly[j], poly[j + 1]],
                    key,
                    col,
                    if col.edited { 1. } else { 0.15 },
                )?;
            }
        } else {
            let mut natural = false;
            let mut vertices = piece
                .poly
                .iter()
                .map(|v| {
                    let at = ctx.local_point(v.p);
                    let mut p = lip_vertex(ctx, v.p, col);
                    p.body = block_top(ctx, v.p, col);
                    natural |= ctx.source.continuous_fan()
                        && (ctx.source.local_shape_depth_m(at.dir, col)
                            - f64::from(col.total_mm) / 1000.)
                            .abs()
                            > 1e-8;
                    p
                })
                .collect::<Vec<_>>();
            if natural && vertices.len() >= 3 {
                let a = vertices[0].body;
                let mut n = vertices[1..]
                    .windows(2)
                    .map(|p| (p[0].body - a).cross(p[1].body - a))
                    .sum::<DVec3>()
                    .normalize_or(vertices[0].normal);
                if n.dot(a) < 0. {
                    n = -n;
                }
                for v in &mut vertices {
                    v.normal = n;
                }
            }
            mesh.face(
                ctx.hex,
                anchor,
                &vertices,
                mat,
                if col.edited { 0.15 } else { 0. },
                thickness,
                col.total_mm,
                Face::Top,
            );
        }
        for (j, a) in piece.poly.iter().enumerate() {
            let b = &piece.poly[(j + 1) % piece.poly.len()];
            let (ka, kb) = (local_node(a.p), local_node(b.p));
            if ka != kb {
                graph
                    .entry((ka.min(kb), ka.max(kb)))
                    .or_default()
                    .push((i, a.p, b.p));
            }
        }
    }
    type EdgeRef = (usize, DVec2, DVec2);
    let mut unmatched = Vec::<EdgeRef>::new();
    let pair = |ctx: &mut FieldContext<S>,
                mesh: &mut MeshBuilder,
                one: EdgeRef,
                two: EdgeRef|
     -> Result<(), String> {
        let (i, a, b) = one;
        let (j, c, d) = two;
        if i == j || (b - a).dot(d - c) >= 0. {
            mesh.stats.macro_overlaps += 1;
            return Ok(());
        }
        let key = |i: usize| {
            fan_key(pieces[i].poly.iter().map(|v| v.p).sum::<DVec2>() / pieces[i].poly.len() as f64)
        };
        let (ik, jk) = (key(i), key(j));
        if ctx.fan_cells.contains_key(&ik) || ctx.fan_cells.contains_key(&jk) {
            // Same physical shared edge, one pair. Includes handled mixed
            // coarse resolution and no seam wall for matching fan nodes.
            fan_stitch(
                ctx,
                mesh,
                anchor,
                [a, b],
                (ik, &pieces[i].column),
                (jk, &pieces[j].column),
            )?;
            return Ok(());
        }
        let (high, low, a, b) = if pieces[i].column.total_mm >= pieces[j].column.total_mm {
            (&pieces[i].column, &pieces[j].column, a, b)
        } else {
            (&pieces[j].column, &pieces[i].column, c, d)
        };
        if high.total_mm > low.total_mm
            || (ctx.source.continuous_fan() && high.initial_mm != low.initial_mm)
        {
            let edge = b - a;
            coarse_block_wall_outward(
                ctx,
                mesh,
                anchor,
                a,
                b,
                high,
                low,
                DVec2::new(edge.y, -edge.x).normalize(),
            )?;
        }
        Ok(())
    };
    for refs in graph.into_values() {
        match refs.as_slice() {
            &[one, two] => pair(ctx, mesh, one, two)?,
            &[(i, a, b)] => {
                let c = &pieces[i].column;
                let edge = b - a;
                let outward = DVec2::new(edge.y, -edge.x).normalize_or_zero();
                let midpoint = (a + b) * 0.5;
                if ctx.boundary_body(midpoint).is_some() {
                    boundary_skirt(ctx, mesh, anchor, a, b, c, c, true);
                } else if owner_patch(
                    ctx.source.grid(),
                    ctx.source
                        .grid()
                        .from_local(ctx.hex, midpoint + outward * (CELL_M * 0.1)),
                )
                .is_some_and(|k| fine.contains(&k))
                {
                } else {
                    unmatched.push((i, a, b));
                }
            }
            _ => mesh.stats.macro_overlaps += 1,
        }
    }
    // Exact endpoint equality handles almost every edge. For the residual
    // T junctions, compare actual collinear intervals instead of rounding
    // the direction/intercept into a single hash bucket. Two very small
    // differences in independently clipped endpoints must not separate an
    // otherwise identical physical edge merely at a bucket boundary.
    mesh.stats.macro_unmatched_segments += unmatched.len();
    const WELD_EPS: f64 = 2e-6; // < local render precision, < CELL_M/10,000.
    // Sparse broad phase for the rare unmatched segments. A real overlap
    // must share an AABB bin; no global quadratic comparison of all tiles.
    let bins = |a: DVec2, b: DVec2| {
        let lo = ((a.min(b) - DVec2::splat(WELD_EPS)) / PATCH_M).floor();
        let hi = ((a.max(b) + DVec2::splat(WELD_EPS)) / PATCH_M).floor();
        (lo.x as i32..=hi.x as i32)
            .flat_map(move |x| (lo.y as i32..=hi.y as i32).map(move |y| (x, y)))
    };
    let mut spatial = BTreeMap::<(i32, i32), Vec<usize>>::new();
    for (i, &(_, a, b)) in unmatched.iter().enumerate() {
        for k in bins(a, b) {
            spatial.entry(k).or_default().push(i);
        }
    }
    for (index, &(i, a, b)) in unmatched.iter().enumerate() {
        let len = a.distance(b);
        if len <= 1e-10 {
            continue;
        }
        let dir = (b - a) / len;
        let mut cuts = vec![0., len];
        let mut neighbours = Vec::new();
        let candidates = bins(a, b)
            .filter_map(|k| spatial.get(&k))
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        for other in candidates {
            let (j, c, d) = unmatched[other];
            if index == other || i == j {
                continue;
            }
            let segment = d - c;
            if segment.dot(dir) >= 0.
                || cross(dir, c - a).abs() > WELD_EPS
                || cross(dir, d - a).abs() > WELD_EPS
            {
                continue;
            }
            let (s, t) = ((c - a).dot(dir), (d - a).dot(dir));
            // Every other edge is oppositely directed, so t <= s.
            let lo = t.max(0.);
            let hi = s.min(len);
            if hi - lo > 1e-10 {
                cuts.extend([lo, hi]);
                neighbours.push((other, j, c, d, s, t, lo, hi));
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        for p in cuts.windows(2) {
            let width = p[1] - p[0];
            if width < 1e-9 {
                continue;
            }
            let mid = (p[0] + p[1]) * 0.5;
            let neighbours = neighbours
                .iter()
                .filter(|n| mid >= n.6 - 1e-9 && mid <= n.7 + 1e-9)
                .collect::<Vec<_>>();
            match neighbours.as_slice() {
                [other] => {
                    let &(other, j, c, d, s, t, _, _) = *other;
                    if index < other {
                        let point = |u: f64| a + dir * u;
                        let opposite = |u: f64| c.lerp(d, ((u - s) / (t - s)).clamp(0., 1.));
                        pair(
                            ctx,
                            mesh,
                            (i, point(p[0]), point(p[1])),
                            (j, opposite(p[1]), opposite(p[0])),
                        )?;
                    }
                }
                [] => {
                    mesh.stats.macro_open_edges += 1;
                    mesh.stats.macro_open_length_m += width;
                    mesh.stats.macro_max_open_m = mesh.stats.macro_max_open_m.max(width);
                    #[cfg(test)]
                    if width > 1e-6 {
                        eprintln!(
                            "E99 macro unmatched field={:?} width={width:.9} endpoints={:?} {:?} depth_mm={}",
                            ctx.hex,
                            a + dir * p[0],
                            a + dir * p[1],
                            pieces[i].column.total_mm
                        );
                    }
                }
                _ => mesh.stats.macro_overlaps += 1,
            }
        }
    }
    Ok(())
}
/// Each real tile has a constant representative *physical* layer depth.
/// Both adjacent tiles tessellate at the same ownership run endpoints;
/// only the high column emits its actual layered vertical face. This is
/// coherent across 6.4/1.6/0.4m and exact 2.5cm levels, with no sloped
/// top triangle crossing different layer depths or full-parent curtain.
/// The actual production background path includes natural macro polygons
/// and mixed-size tiles. Warp only four genuine equal-size incident coarse
/// blocks whose corners exactly coincide, never a fine/hex/T seam. Every
/// touched top and layer wall uses the same keyed corner. Unlike the old
/// coarse_edited_patch helper, this is called by the published mesh path.
fn prepare_background_lips<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    tiles: &[CoarseTile],
    lookup: &TileLookup,
    planes: &[Option<BTreeSet<NaturalPlane>>],
) -> Result<(), String> {
    if !e227_enabled() {
        return Ok(());
    }
    let n = PATCH_CELLS as i32;
    let mut nodes = BTreeSet::new();
    for t in tiles
        .iter()
        .filter(|t| t.block.column.edited && t.size <= 16)
    {
        for (x, y) in [
            (t.gx, t.gy),
            (t.gx + t.size, t.gy),
            (t.gx + t.size, t.gy + t.size),
            (t.gx, t.gy + t.size),
        ] {
            nodes.insert((x, y));
        }
    }
    for (x, y) in nodes {
        if x.rem_euclid(n) == 0 || y.rem_euclid(n) == 0 {
            continue;
        } // publish boundary fixed
        let [Some(sw), Some(se), Some(ne), Some(nw)] = [
            lookup.at(x - 1, y - 1),
            lookup.at(x, y - 1),
            lookup.at(x, y),
            lookup.at(x - 1, y),
        ] else {
            continue;
        };
        let ids = [sw, se, ne, nw];
        if ids.into_iter().collect::<BTreeSet<_>>().len() != 4 {
            continue;
        }
        let size = tiles[sw].size;
        if size > 16
            || ids
                .iter()
                .any(|&i| tiles[i].size != size || planes[i].is_some())
        {
            continue;
        }
        if x.rem_euclid(size) != 0 || y.rem_euclid(size) != 0 {
            continue;
        }
        let at = lattice_corner(x, y);
        if ctx.local_point(at).border < 2. * CELL_M {
            continue;
        }
        let h = ids.map(|i| tiles[i].block.column.total_mm);
        if h.iter().max().unwrap() - h.iter().min().unwrap() < DEEP_RIM_MM {
            continue;
        }
        let gradient = ctx.wall_gradient(at)?;
        prepare_melt_lip(ctx, at, h, gradient, f64::from(size) * CELL_M, false);
    }
    Ok(())
}
fn render_background_tiles<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    tiles: &[CoarseTile],
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
) -> Result<(), String> {
    let step = tiles
        .iter()
        .map(|t| t.size)
        .min()
        .unwrap_or(MIN_NATURAL_COARSE_CELLS);
    let lookup = TileLookup::new(tiles, step);
    let mut all_edges = tiles
        .iter()
        .map(|tile| {
            let b = &tile.block;
            let mut edges = Vec::new();
            for (j, &a) in b.poly.iter().enumerate() {
                let q = b.poly[(j + 1) % b.poly.len()];
                if let Some(side) = rect_edge_side(a, q, b.lo, b.hi) {
                    edges.extend(
                        tile_edge_runs(&lookup, ctx.hex, fine, a, q, side)
                            .into_iter()
                            .map(|(a, b, n)| (a, b, Some(side), n)),
                    );
                } else {
                    edges.push((a, q, None, TileNeighbor::Boundary));
                }
            }
            edges
        })
        .collect::<Vec<_>>();
    let changed = ctx.source.changed_patches(ctx.hex);
    let planes = tiles
        .iter()
        .zip(&all_edges)
        .map(|(t, e)| {
            natural_tile_planes(
                ctx,
                t,
                &changed,
                e.iter().any(|e| matches!(e.3, TileNeighbor::Fine(_))),
            )
        })
        .collect::<Vec<_>>();
    if ctx.source.continuous_fan() {
        for (i, t) in tiles.iter().enumerate() {
            if planes[i].is_none() {
                if let Some(fan) = t.block.fan.as_ref() {
                    ctx.fan_cells.insert((t.gx, t.gy), fan.clone());
                }
            }
        }
        for (i, edges) in all_edges.iter_mut().enumerate() {
            let shaped = ctx.fan_cells.contains_key(&(tiles[i].gx, tiles[i].gy));
            let mut split = Vec::new();
            for (a, b, side, n) in std::mem::take(edges) {
                if matches!(n, TileNeighbor::Boundary) && ctx.boundary_body((a + b) * 0.5).is_some()
                {
                    let points = ctx.boundary_split_points(a, b);
                    split.extend(points.windows(2).map(|p| (p[0], p[1], side, n)));
                    continue;
                }
                let neighbour = match n {
                    TileNeighbor::Tile(j) => {
                        ctx.fan_cells.contains_key(&(tiles[j].gx, tiles[j].gy))
                    }
                    TileNeighbor::Fine(_) => true,
                    _ => false,
                };
                if (shaped || neighbour) && (b - a).length() <= CELL_M * 1.001 {
                    let mid = (a + b) * 0.5;
                    split.extend([(a, mid, side, n), (mid, b, side, n)]);
                } else {
                    split.push((a, b, side, n));
                }
            }
            *edges = split;
        }
    } else {
        prepare_background_lips(ctx, tiles, &lookup, &planes)?;
    }
    if planes.iter().any(Option::is_some) || !ctx.fan_cells.is_empty() {
        return render_natural_pieces(ctx, mesh, anchor, tiles, fine, &all_edges, &planes);
    }
    for (i, (tile, edges)) in tiles.iter().zip(all_edges).enumerate() {
        let b = &tile.block;
        let c = &b.column;
        let centre = b.poly.iter().copied().sum::<DVec2>() / b.poly.len() as f64;
        let middle = shaped_top_vertex(ctx.source, ctx.local_point(centre), c);
        let (m, thickness) = c.top();
        let wet = if c.edited { 0.15 } else { 0. };
        for (a, q, side, neighbor) in edges {
            let mut va = lip_vertex(ctx, a, c);
            let mut vb = lip_vertex(ctx, q, c);
            va.body = block_top(ctx, a, c);
            vb.body = block_top(ctx, q, c);
            mesh.face(
                ctx.hex,
                anchor,
                &[middle, va, vb],
                m,
                wet,
                thickness,
                c.total_mm,
                Face::Top,
            );
            match (side, neighbor) {
                (Some(side), TileNeighbor::Tile(j)) if j != i => {
                    coarse_block_wall(ctx, mesh, anchor, a, q, c, &tiles[j].block.column, side)?
                }
                (_, TileNeighbor::Fine(_)) => {}
                (_, TileNeighbor::Boundary) => boundary_skirt(ctx, mesh, anchor, a, q, c, c, true),
                _ => {}
            }
        }
    }
    Ok(())
}
/// A neighbor block is selected by its reference-cell indices, identical
/// whether requested by an exact patch or the background builder. Cell
/// coordinates may be negative (Euclidean division is essential here).
fn block_containing<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    outline: &[DVec2],
    gx: i32,
    gy: i32,
    divisions: i32,
) -> Result<Option<CoarseBlock>, String> {
    let cells = PATCH_CELLS as i32 / divisions;
    let x = gx.div_euclid(cells) * cells;
    let y = gy.div_euclid(cells) * cells;
    block_at(
        ctx,
        outline,
        lattice_corner(x, y),
        lattice_corner(x + cells, y + cells),
    )
}
fn block_top<S: MeshSource>(ctx: &mut FieldContext<S>, p: DVec2, column: &VisualColumn) -> DVec3 {
    let physical = lip_vertex(ctx, p, column).body;
    coarse_boundary(ctx, p).unwrap_or(physical)
}
/// Actual representative block column at the same 2.5cm edge vertices
/// emitted by its fine-adjacent background top. A real depth transition
/// retains a vertical layered wall; identical depth needs no curvature skirt.
fn block_profile<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    block: &CoarseBlock,
    side: usize,
    a: DVec2,
    b: DVec2,
) -> Option<[DVec3; 2]> {
    let corners = rectangle(block.lo, block.hi);
    let i = (side + 2) % 4;
    let xy = clipped_edge(&block.poly, corners[i], corners[(i + 1) % 4])?;
    let edge = xy[1] - xy[0];
    let on = |p: DVec2| {
        let t = (p - xy[0]).dot(edge) / edge.length_squared();
        (-1e-8..=1.0 + 1e-8).contains(&t) && cross(edge, p - xy[0]).abs() / edge.length() < 1e-8
    };
    if on(a) && on(b) {
        if let Some((x, y, body)) = block.frozen_edit_edge {
            let edge = y - x;
            let get = |p: DVec2| {
                let t = (p - x).dot(edge) / edge.length_squared();
                if t < -1e-8 || t > 1. + 1e-8 || cross(edge, p - x).abs() / edge.length() > 1e-8 {
                    return None;
                }
                let k = t.clamp(0., 1.) * 2.;
                let i = (k.floor() as usize).min(1);
                Some(body[i].lerp(body[i + 1], (k - i as f64).clamp(0., 1.)))
            };
            return Some([get(a)?, get(b)?]);
        }
        if let Some(fan) = block.fan.as_ref() {
            let get = |ctx: &mut FieldContext<S>, p: DVec2| {
                let uv = ((p - block.lo) / CELL_M).clamp(DVec2::ZERO, DVec2::ONE);
                let depth = fan
                    .depth_at(uv)
                    .unwrap_or(f64::from(block.column.total_mm) / 1000.);
                let at = ctx.local_point(p);
                at.dir * (at.ground + depth)
            };
            Some([get(ctx, a), get(ctx, b)])
        } else {
            Some([
                block_top(ctx, a, &block.column),
                block_top(ctx, b, &block.column),
            ])
        }
    } else {
        None
    }
}
/// Subdivide only an actual shared rectilinear edge. Integer reference-cell
/// coordinates (also negative) agree exactly with the fine cell lattice.
fn fine_edge_points(a: DVec2, b: DVec2, side: usize) -> Vec<DVec2> {
    let axis = side % 2;
    let qa = a[axis];
    let qb = b[axis];
    let lo = qa.min(qb);
    let hi = qa.max(qb);
    let first = (lo / CELL_M).floor() as i32 + 1;
    let last = (hi / CELL_M).ceil() as i32;
    let mut interior = (first..last)
        .filter_map(|i| {
            let t = f64::from(i) * CELL_M;
            if t <= lo + 1e-9 || t >= hi - 1e-9 {
                return None;
            }
            let mut p = a;
            p[axis] = t;
            Some(p)
        })
        .collect::<Vec<_>>();
    if qb < qa {
        interior.reverse();
    }
    let mut out = Vec::with_capacity(interior.len() + 2);
    out.push(a);
    out.extend(interior);
    out.push(b);
    out
}
fn rect_edge_side(a: DVec2, b: DVec2, lo: DVec2, hi: DVec2) -> Option<usize> {
    let near = |p: f64, v: f64| (p - v).abs() < 1e-8;
    if near(a.y, lo.y) && near(b.y, lo.y) {
        Some(0)
    } else if near(a.x, hi.x) && near(b.x, hi.x) {
        Some(1)
    } else if near(a.y, hi.y) && near(b.y, hi.y) {
        Some(2)
    } else if near(a.x, lo.x) && near(b.x, lo.x) {
        Some(3)
    } else {
        None
    }
}
/// Edited coarse patches retain actual representative column tops and real
/// vertical layer walls. All same-resolution and mixed fine/coarse edges
/// have one owner. Only a transition to a genuinely unrefined neighbor uses
/// the existing shared parent chord, bridged with layered wall geometry
/// rather than stretching the top material to the other height.
#[allow(clippy::too_many_arguments)]
fn coarse_edited_patch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    key: PatchKey,
    plan: &CoarsePlan,
    fine: &BTreeSet<PatchKey>,
) -> Result<(), String> {
    let gx = i32::from(key.x) * PATCH_CELLS as i32;
    let gy = i32::from(key.y) * PATCH_CELLS as i32;
    let n = PATCH_CELLS as i32;
    let divisions = plan.divisions;
    let cells = n / divisions;
    let mut chords = [None; 4];
    for side in 0..4 {
        if let Some(k) = patch_neighbor(key, side) {
            if !fine.contains(&k) && !plan.keys.contains(&k) {
                chords[side] = unrefined_chord(ctx, outline, k, side, fine, plan)?;
            }
        }
    }
    let mut blocks = Vec::<Option<CoarseBlock>>::with_capacity((divisions * divisions) as usize);
    for y in 0..divisions {
        for x in 0..divisions {
            blocks.push(block_at(
                ctx,
                outline,
                lattice_corner(gx + x * cells, gy + y * cells),
                lattice_corner(gx + (x + 1) * cells, gy + (y + 1) * cells),
            )?);
        }
    }
    let block = |x: i32, y: i32| -> Option<&CoarseBlock> {
        if x < 0 || y < 0 || x >= divisions || y >= divisions {
            return None;
        }
        blocks[(y * divisions + x) as usize].as_ref()
    };
    if e227_enabled() {
        for y in 1..divisions {
            for x in 1..divisions {
                let [Some(sw), Some(se), Some(ne), Some(nw)] = [
                    block(x - 1, y - 1),
                    block(x, y - 1),
                    block(x, y),
                    block(x - 1, y),
                ] else {
                    continue;
                };
                let cols = [&sw.column, &se.column, &ne.column, &nw.column];
                if !cols.iter().any(|c| c.edited) {
                    continue;
                }
                let at = lattice_corner(gx + x * cells, gy + y * cells);
                if ctx.local_point(at).border < 2. * CELL_M {
                    continue;
                }
                let h = cols.map(|c| c.total_mm);
                if h.iter().min() == h.iter().max() {
                    continue;
                }
                let gradient = ctx.wall_gradient(at)?;
                prepare_melt_lip(ctx, at, h, gradient, f64::from(cells) * CELL_M, false);
            }
        }
    }
    for y in 0..divisions {
        for x in 0..divisions {
            let Some(b) = block(x, y) else {
                continue;
            };
            let c = &b.column;
            let at_outer = |side| match side {
                0 => y == 0,
                1 => x == divisions - 1,
                2 => y == divisions - 1,
                _ => x == 0,
            };
            let mut top_edge = Vec::with_capacity(b.poly.len());
            for (i, &a) in b.poly.iter().enumerate() {
                let q = b.poly[(i + 1) % b.poly.len()];
                if let Some(side) = rect_edge_side(a, q, b.lo, b.hi)
                    && at_outer(side)
                    && patch_neighbor(key, side).is_some_and(|k| fine.contains(&k))
                {
                    let mut edge = fine_edge_points(a, q, side);
                    edge.pop();
                    top_edge.extend(edge);
                } else {
                    top_edge.push(a);
                }
            }
            let mut verts = Vec::with_capacity(top_edge.len());
            for &p in &top_edge {
                let mut v = lip_vertex(ctx, p, c);
                if let Some(at) = coarse_boundary(ctx, p) {
                    v.body = at;
                }
                verts.push(v);
            }
            let (m, t) = c.top();
            let wet = if c.edited { 0.15 } else { 0. };
            if top_edge.len() > b.poly.len()
                || top_edge
                    .iter()
                    .any(|p| ctx.melt_lips.contains_key(&local_node(*p)))
            {
                // Fan from actual block interior so all fine-edge segments
                // survive triangulation even on nearly planar terrain.
                let centre = b.poly.iter().copied().sum::<DVec2>() / b.poly.len() as f64;
                let middle = shaped_top_vertex(ctx.source, ctx.local_point(centre), c);
                for i in 0..verts.len() {
                    let v = [middle, verts[i], verts[(i + 1) % verts.len()]];
                    mesh.face(ctx.hex, anchor, &v, m, wet, t, c.total_mm, Face::Top);
                }
            } else {
                mesh.face(ctx.hex, anchor, &verts, m, wet, t, c.total_mm, Face::Top);
            }
            let ns = [
                block(x, y - 1),
                block(x + 1, y),
                block(x, y + 1),
                block(x - 1, y),
            ];
            for (i, &a) in b.poly.iter().enumerate() {
                let q = b.poly[(i + 1) % b.poly.len()];
                let side = rect_edge_side(a, q, b.lo, b.hi);
                let Some(side) = side else {
                    boundary_skirt(ctx, mesh, anchor, a, q, c, c, true);
                    continue;
                };
                if let Some(low) = ns[side] {
                    coarse_block_wall(ctx, mesh, anchor, a, q, c, &low.column, side)?;
                    continue;
                }
                if !at_outer(side) {
                    continue;
                } // clipped field boundary already shares canonical edge
                let Some(k) = patch_neighbor(key, side) else {
                    continue;
                };
                if fine.contains(&k) {
                    continue;
                } // exact neighbor owns mixed edge
                let (dx, dy) = SIDES[side];
                if plan.keys.contains(&k) {
                    // Same LOD, same cell lattice. Only the higher block emits
                    // material slices on this shared edge; no duplicate wall.
                    let nx = gx + (x + i32::from(dx)) * cells;
                    let ny = gy + (y + i32::from(dy)) * cells;
                    if let Some(low) = block_containing(ctx, outline, nx, ny, divisions)? {
                        coarse_block_wall(ctx, mesh, anchor, a, q, c, &low.column, side)?;
                    }
                    continue;
                }
                // Genuine unrefined neighbor: close the real stepped top to
                // its existing parent-edge profile. The halo keeps such edges
                // away from actual changes whenever the bounded budget allows.
                let Some(chord) = chords[side] else {
                    continue;
                };
                let (Some(ca), Some(cb)) = (chord.at(a), chord.at(q)) else {
                    continue;
                };
                let pa = ctx.local_point(a);
                let pb = ctx.local_point(q);
                let fa = block_top(ctx, a, c);
                let fb = block_top(ctx, q, c);
                let out = DVec2::new(f64::from(dx), f64::from(dy));
                let dir = ctx
                    .source
                    .grid()
                    .from_local(ctx.hex, (a + q) * 0.5 + out * CELL_M);
                let neighbor = ctx.source.at(dir)?;
                let shades = if c.total_mm != neighbor.total_mm {
                    let gradients = [ctx.wall_gradient(a)?, ctx.wall_gradient(q)?];
                    [
                        wall_gradient_world(ctx, pa, gradients[0]),
                        wall_gradient_world(ctx, pb, gradients[1]),
                    ]
                } else {
                    // Curvature-only closure has no physical depth wall.
                    [None; 2]
                };
                stitch_profiles(
                    mesh,
                    ctx.hex,
                    anchor,
                    pa,
                    pb,
                    [fa, fb],
                    [ca, cb],
                    c,
                    Some(&neighbor),
                    shades,
                    false,
                );
            }
        }
    }
    Ok(())
}
fn coarse_block_wall<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    high: &VisualColumn,
    low: &VisualColumn,
    side: usize,
) -> Result<(), String> {
    coarse_block_wall_outward(
        ctx,
        mesh,
        anchor,
        a,
        b,
        high,
        low,
        [DVec2::NEG_Y, DVec2::X, DVec2::Y, DVec2::NEG_X][side],
    )
}
fn coarse_block_wall_outward<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    high: &VisualColumn,
    low: &VisualColumn,
    outward: DVec2,
) -> Result<(), String> {
    if a.distance_squared(b) < 1e-18
        || (high.total_mm <= low.total_mm && !ctx.source.continuous_fan())
    {
        return Ok(());
    }
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    if ctx.source.continuous_fan()
        && [pa, pb].into_iter().any(|p| {
            [high, low].into_iter().any(|col| {
                (ctx.source.local_shape_depth_m(p.dir, col) - f64::from(col.total_mm) / 1000.).abs()
                    > 1e-8
            })
        })
    {
        let f = [block_top(ctx, a, high), block_top(ctx, b, high)];
        let c = [block_top(ctx, a, low), block_top(ctx, b, low)];
        stitch_profiles(
            mesh,
            ctx.hex,
            anchor,
            pa,
            pb,
            f,
            c,
            high,
            Some(low),
            [Some(pa.normal), Some(pb.normal)],
            true,
        );
        return Ok(());
    }
    if high.total_mm <= low.total_mm {
        return Ok(());
    }
    let la = ctx.melt_lips.get(&local_node(a)).copied();
    let lb = ctx.melt_lips.get(&local_node(b)).copied();
    let ea = coarse_boundary(ctx, a);
    let eb = coarse_boundary(ctx, b);
    let mut n = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    let mid = (a + b) * 0.5;
    let grid = ctx.source.grid();
    let toward_low =
        grid.from_local(ctx.hex, mid + outward * CELL_M) - grid.from_local(ctx.hex, mid);
    if n.dot(toward_low) < 0.0 {
        n = -n;
    }
    let (na, nb) = if high.edited || low.edited {
        let shades = [ctx.wall_gradient(a)?, ctx.wall_gradient(b)?];
        (
            wall_appearance(ctx, pa, n, Some(shades[0]), la, high, low),
            wall_appearance(ctx, pb, n, Some(shades[1]), lb, high, low),
        )
    } else {
        // Coarse natural step geometry is a genuine representative column,
        // not 2.5cm staircase. Approximate diffuse slope from its actual
        // height difference, preserving a near-vertical multi-metre cliff.
        let slope = f64::from(high.total_mm - low.total_mm)
            / 1000.
            / (2. * f64::from(WALL_NORMAL_HALO) * CELL_M);
        // The global E96 field is genuinely quantized. Before any removal a
        // natural ice blanket still scatters light around its large offsets;
        // it must not look like black separated, machined blocks. Keep the
        // actual layer-wall positions and smoothly saturate this optical
        // slope instead of replacing its height with an invented one.
        let slope = if e227_enabled() {
            0.85 * slope / (0.85 + slope)
        } else {
            slope
        };
        (
            (pa.normal + n * slope).normalize(),
            (pb.normal + n * slope).normalize(),
        )
    };
    let vertex = |p: SurfacePoint,
                  e: Option<DVec3>,
                  l: Option<MeltLip>,
                  normal: DVec3,
                  mm: u32,
                  upper: u32| Vertex {
        body: e.unwrap_or_else(|| l.map_or_else(|| p.at_mm(mm), |l| l.body(p, mm))),
        normal: wall_band_normal(normal, p, high, low, mm),
        border: p.border,
        depth_m: f64::from(upper - mm) / 1000.,
    };
    for seg in wall_segments(high, low.total_mm) {
        let na = snow_crust_normal(pa, na, seg, high, low);
        let nb = snow_crust_normal(pb, nb, seg, high, low);
        for band in wall_bands(seg, high, low, la, lb).windows(2) {
            if band[0] == band[1] {
                continue;
            }
            let v = [
                vertex(pa, ea, la, na, band[0], seg.layer_upper_mm),
                vertex(pb, eb, lb, nb, band[0], seg.layer_upper_mm),
                vertex(pb, eb, lb, nb, band[1], seg.layer_upper_mm),
                vertex(pa, ea, la, na, band[1], seg.layer_upper_mm),
            ];
            mesh.face_oriented(
                ctx.hex,
                anchor,
                &v,
                seg.material,
                if high.edited || low.edited { 1. } else { 0. },
                seg.layer_thickness_mm,
                high.total_mm,
                Face::Wall,
                Some(n),
            );
        }
    }
    Ok(())
}
fn coarse_refinements(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
) -> CoarsePlan {
    coarse_refinements_prioritized(source, hex, fine, &BTreeSet::new())
}
fn coarse_refinements_prioritized(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
    contact: &BTreeSet<PatchKey>,
) -> CoarsePlan {
    let mut changed: Vec<_> = source
        .changed_patches(hex)
        .into_iter()
        .filter(|k| !fine.contains(k))
        .collect();
    // Favor the neighborhood of exact/near geometry. If no exact patches
    // fit the present budget, use stable field-centre ordering. The cap
    // prevents a massively excavated field from generating unbounded meshes.
    let dist = |k: PatchKey| {
        let squared = |x: i16, y: i16| {
            let dx = i64::from(k.x) - i64::from(x);
            let dy = i64::from(k.y) - i64::from(y);
            dx * dx + dy * dy
        };
        fine.iter()
            .filter(|f| f.hex == hex)
            .map(|p| squared(p.x, p.y))
            .min()
            .unwrap_or_else(|| squared(0, 0))
    };
    changed.sort_by_key(|&k| (dist(k), k));
    let mut keys = contact
        .iter()
        .copied()
        .filter(|k| k.hex == hex && !fine.contains(k) && intersects_field(source.grid(), *k))
        .take(MAX_COARSE_CHANGED)
        .collect::<BTreeSet<_>>();
    let additional = changed
        .iter()
        .copied()
        .filter(|k| !keys.contains(k))
        .take(MAX_COARSE_CHANGED - keys.len())
        .collect::<Vec<_>>();
    keys.extend(additional);
    // Every visible exact patch may meet an untouched natural stratum
    // boundary. A coarse parent chord crossing that boundary used to draw
    // a fake 428mm mixed-snow curtain at scanner x=27.2m. Reserve bounded
    // stepped neighbors first, ahead of the generic changed-patch halo.
    let mut perimeter = BTreeMap::<PatchKey, bool>::new();
    let n = PATCH_CELLS as i32;
    for &k in fine.iter().filter(|k| k.hex == hex) {
        let gx = i32::from(k.x) * n;
        let gy = i32::from(k.y) * n;
        for side in 0..4 {
            let Some(other) = patch_neighbor(k, side) else {
                continue;
            };
            if fine.contains(&other)
                || keys.contains(&other)
                || !intersects_field(source.grid(), other)
            {
                continue;
            }
            let mut prior = None;
            let mut varied = false;
            for i in (0..n).step_by(8).chain(std::iter::once(n - 1)) {
                let (x, y) = match side {
                    0 => (gx + i, gy - 1),
                    1 => (gx + n, gy + i),
                    2 => (gx + i, gy + n),
                    _ => (gx - 1, gy + i),
                };
                let (dx, dy) = SIDES[side];
                let Ok(outside) = source.cell_at(hex, x, y) else {
                    varied = true;
                    break;
                };
                let Ok(inside) = source.cell_at(hex, x - i32::from(dx), y - i32::from(dy)) else {
                    varied = true;
                    break;
                };
                let signature = (outside.total_mm, outside.top());
                if signature != (inside.total_mm, inside.top())
                    || prior.is_some_and(|p| p != signature)
                {
                    varied = true;
                    break;
                }
                prior = Some(signature);
            }
            perimeter
                .entry(other)
                .and_modify(|v| *v |= varied)
                .or_insert(varied);
        }
    }
    let mut near = perimeter.into_iter().collect::<Vec<_>>();
    near.sort_by_key(|&(k, varied)| (!varied, dist(k), k));
    keys.extend(
        near.into_iter()
            .take(MAX_COARSE_CHANGED - keys.len())
            .map(|(k, _)| k),
    );
    // One bounded same-chart coarse halo moves any remaining parent chord
    // away from an actually excavated edge. Preserve edited/perimeter first.
    let mut halos = BTreeSet::new();
    for &k in &keys {
        for side in 0..4 {
            if let Some(n) = patch_neighbor(k, side) {
                if !fine.contains(&n) && !keys.contains(&n) && intersects_field(source.grid(), n) {
                    halos.insert(n);
                }
            }
        }
    }
    let mut halos = halos.into_iter().collect::<Vec<_>>();
    halos.sort_by_key(|&k| (dist(k), k));
    let remaining = MAX_COARSE_CHANGED - keys.len();
    keys.extend(halos.into_iter().take(remaining));
    let divisions = if keys.len() <= 32 { 8 } else { 4 }; // bounded ≤2048 small tiles per near field
    CoarsePlan {
        keys,
        divisions,
        interfaces: Default::default(),
        tiles: Default::default(),
        contact_stamps: Default::default(),
    }
}
/// Capture the *same* displayed neighboring profiles in the immutable
/// background build and each exact patch staged over following frames.
/// Continuous real heat can make a later swap dirty; it cannot change the
/// interface of an already staged background midway through its upload.
fn freeze_coarse_interfaces(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
    mut plan: CoarsePlan,
) -> Result<CoarsePlan, String> {
    let outline = field_outline(source.grid(), hex);
    let mut ctx = FieldContext::new(source, hex);
    ctx.prepare_boundary()?;
    let tiles = background_tiles(&mut ctx, &outline, fine, &plan)?;
    let step = tiles
        .iter()
        .map(|t| t.size)
        .min()
        .unwrap_or(MIN_NATURAL_COARSE_CELLS);
    let lookup = TileLookup::new(&tiles, step);
    let mut interfaces = BTreeMap::new();
    let n = PATCH_CELLS as i32;
    for &k in fine.iter().filter(|k| k.hex == hex) {
        let gx = i32::from(k.x) * n;
        let gy = i32::from(k.y) * n;
        for side in 0..4 {
            let Some(other) = patch_neighbor(k, side) else {
                continue;
            };
            if fine.contains(&other) {
                continue;
            }
            let mut blocks = BTreeMap::new();
            // Every exact cell edge gets the actual displayed neighboring
            // tile, even when that tile is adapted to a different size.
            for i in 0..n {
                let (x, y) = match side {
                    0 => (gx + i, gy - 1),
                    1 => (gx + n, gy + i),
                    2 => (gx + i, gy + n),
                    _ => (gx - 1, gy + i),
                };
                if let Some(j) = lookup.at(x, y) {
                    let mut block = tiles[j].block.clone();
                    if source.edit_shoulder() && block.fan.is_none() {
                        let rect = rectangle(lattice_corner(x, y), lattice_corner(x + 1, y + 1));
                        let e = (side + 2) % 4;
                        let a = rect[e];
                        let b = rect[(e + 1) % 4];
                        let m = (a + b) * 0.5;
                        // Full interior reference-cell edge: actual coarse
                        // background tessellates every such fine-adjacent
                        // endpoint/midpoint. Chart clipping stays old R8.
                        if let (Some([aa, mm]), Some([_, bb])) = (
                            block_profile(&mut ctx, &block, side, a, m),
                            block_profile(&mut ctx, &block, side, m, b),
                        ) {
                            block.frozen_edit_edge = Some((a, b, [aa, mm, bb]));
                        }
                    }
                    blocks.insert((x, y), block);
                }
            }
            if !blocks.is_empty() {
                interfaces.insert((k, side), CoarseInterface::Stepped(blocks));
            }
        }
    }
    plan.tiles = std::sync::Arc::new(tiles);
    plan.interfaces = std::sync::Arc::new(interfaces);
    let stamp_keys = if source.edit_shoulder() {
        plan.keys
            .iter()
            .flat_map(|&k| super::smooth_edit::dependency_patches(k))
            .collect::<BTreeSet<_>>()
    } else {
        plan.keys.clone()
    };
    plan.contact_stamps = std::sync::Arc::new(
        stamp_keys
            .iter()
            .filter_map(|&k| source.contact_depth_stamp(k).map(|rev| (k, rev)))
            .collect(),
    );
    Ok(plan)
}
/// Coarse ownership mesh for a field with fine patches. Each 6.4m group is
/// one coarse tile except those touching a fine-owned 1.6m patch. Those
/// groups split into patch rectangles, omitting the owned rectangles exactly.
/// Installation must atomically replace old field mesh and patch set.
pub fn partitioned_field_mesh(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
) -> Result<RenderedMesh, String> {
    let plan = coarse_refinements(source, hex, fine);
    partitioned_field_mesh_with_plan(source, hex, fine, &plan)
}
fn partitioned_field_mesh_with_plan(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
) -> Result<RenderedMesh, String> {
    let g = source.grid();
    let anchor = g.center(hex) * g.radius();
    let outline = field_outline(g, hex);
    let mut ctx = FieldContext::new(source, hex);
    ctx.prepare_boundary()?;
    let mut mesh = MeshBuilder::default();
    let temporary;
    let tiles = if plan.tiles.is_empty() {
        temporary = background_tiles(&mut ctx, &outline, fine, plan)?;
        &temporary[..]
    } else {
        &plan.tiles[..]
    };
    render_background_tiles(&mut ctx, &mut mesh, anchor, tiles, fine, plan)?;
    Ok(mesh.finish(anchor))
}

/// Small shared physical-depth stencil for wall LIGHTING, not geometry.
/// Smooth a staircase's alternating 2.5cm face normals using the actual
/// high→low depth field around each shared vertex. A summed-area table
/// makes each 40cm-wide box gradient O(1), regardless of wall height/layers.
/// The half-width also covers the coarsest 0.4m representative wall.
const WALL_NORMAL_HALO: i32 = 8;
struct WallGradients {
    prefix: Vec<u64>,
    stride: usize,
    gx: i32,
    gy: i32,
}
impl WallGradients {
    fn new(cols: &[VisualColumn], n: usize, gx: i32, gy: i32) -> Self {
        let stride = n + 1;
        let mut prefix = vec![0u64; stride * stride];
        for y in 0..n {
            let mut row = 0u64;
            for x in 0..n {
                row += u64::from(cols[y * n + x].total_mm);
                prefix[(y + 1) * stride + x + 1] = prefix[y * stride + x + 1] + row;
            }
        }
        Self {
            prefix,
            stride,
            gx,
            gy,
        }
    }
    fn sum(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> f64 {
        let a = |x: i32, y: i32| {
            self.prefix
                [(y + WALL_NORMAL_HALO) as usize * self.stride + (x + WALL_NORMAL_HALO) as usize]
        };
        (a(x1, y1) + a(x0, y0) - a(x0, y1) - a(x1, y0)) as f64
    }
    fn vertex(&self, x: i32, y: i32) -> DVec2 {
        let r = WALL_NORMAL_HALO;
        let left = self.sum(x - r, y - r, x, y + r);
        let right = self.sum(x, y - r, x + r, y + r);
        let down = self.sum(x - r, y - r, x + r, y);
        let up = self.sum(x - r, y, x + r, y + r);
        DVec2::new(left - right, down - up)
    }
    fn at(&self, p: DVec2) -> DVec2 {
        // Same integer stencil at every vertex; linear interpolation is only
        // for field clipping intersections. Adjacent exact patches use the
        // same real neighboring columns, including outside their own patch.
        let q = (p / CELL_M - DVec2::new(f64::from(self.gx), f64::from(self.gy)))
            .clamp(DVec2::ZERO, DVec2::splat(PATCH_CELLS as f64));
        let a = q.floor();
        let b = (a + DVec2::ONE).min(DVec2::splat(PATCH_CELLS as f64));
        let t = q - a;
        let x = a.x as i32;
        let y = a.y as i32;
        let xx = b.x as i32;
        let yy = b.y as i32;
        self.vertex(x, y)
            .lerp(self.vertex(xx, y), t.x)
            .lerp(self.vertex(x, yy).lerp(self.vertex(xx, yy), t.x), t.y)
    }
}
fn wall_gradient_world<S: MeshSource>(
    ctx: &FieldContext<S>,
    p: SurfacePoint,
    g: DVec2,
) -> Option<DVec3> {
    if g.length_squared() <= 1e-8 {
        return None;
    }
    let (x, _) = ctx.source.grid().basis(ctx.hex);
    let tx = (x - p.dir * x.dot(p.dir)).normalize_or(p.dir.any_orthonormal_vector());
    let ty = p.dir.cross(tx).normalize();
    // Each half-box has 2*r*r physical cells; their centers are r cells
    // apart. Convert mean millimetre difference to an actual unitless
    // slope instead of turning every 2cm/428mm step into a vertical mirror.
    // A multi-metre cut has a very large slope and remains nearly vertical.
    let r = f64::from(WALL_NORMAL_HALO);
    let slope_scale = 1.0 / (2.0 * r * r * 1000.0 * r * CELL_M);
    (p.normal + (tx * g.x + ty * g.y) * slope_scale).try_normalize()
}
/// A visual normal can be nearly tangent to a narrow real stair riser. Do
/// not switch it abruptly back to the cardinal geometric normal when the
/// shared gradient crosses a fixed dot-product threshold. Project only an
/// inward component out, preserving the smoothed contour at grazing angles.
/// Geometric orientation/culling always uses the unchanged actual front.
fn wall_shade_in_hemisphere(front: DVec3, shade: Option<DVec3>) -> DVec3 {
    let Some(shade) = shade else {
        return front;
    };
    let facing = shade.dot(front).clamp(-1., 1.);
    if facing >= 0.0 {
        return shade;
    }
    // Opposite-facing physical notches have no reliable common tangent at
    // exactly 180 degrees. A continuous front-facing reserve there prevents
    // singular normalization without creating another threshold at 0.2.
    let opposite = ((-facing - 0.90) / 0.10).clamp(0., 1.);
    (shade - front * facing + front * opposite * opposite).normalize_or(front)
}
fn wall_lighting_normal<S: MeshSource>(
    ctx: &FieldContext<S>,
    p: SurfacePoint,
    front: DVec3,
    gradient: Option<DVec2>,
) -> DVec3 {
    wall_shade_in_hemisphere(front, gradient.and_then(|g| wall_gradient_world(ctx, p, g)))
}
/// Thin unedited snow scatters light around the top lip. Approximate a
/// soft crust across its actual thickness instead of bright mirror-like
/// cardinal risers at every quantized 2.5cm stair. Real exposed ice and all
/// excavated wall layers keep their physical contour lighting.
fn deep_contour_shade(front: DVec3, shared: DVec3, radial: DVec3) -> DVec3 {
    // Do not clamp a slightly concave tiny voxel facet independently: that
    // creates a high-contrast bright column over the full 8m wall. Actual
    // geometric winding still uses front. Reserve a local outward component
    // only for severe opposing notches; blend continuously, not categorically.
    let bad = ((-shared.dot(front) - 0.58) / 0.42).clamp(0., 1.);
    shared
        .lerp((front + radial * 0.3).normalize_or(front), bad * bad)
        .normalize_or(front)
}
fn wall_appearance<S: MeshSource>(
    ctx: &FieldContext<S>,
    p: SurfacePoint,
    front: DVec3,
    gradient: Option<DVec2>,
    lip: Option<MeltLip>,
    high: &VisualColumn,
    low: &VisualColumn,
) -> DVec3 {
    if e227_enabled() && high.total_mm - low.total_mm >= DEEP_RIM_MM && (high.edited || low.edited)
    {
        if let Some(shared) = gradient
            .and_then(|g| wall_gradient_world(ctx, p, g))
            .or(lip.map(|l| l.normal))
        {
            return deep_contour_shade(front, shared, p.dir);
        }
    }
    let normal = wall_lighting_normal(ctx, p, front, gradient);
    if e227_enabled() && !high.edited && !low.edited {
        // Do not smooth away an authoritative natural stratum position,
        // but approximate the soft intact snow/ice diffuse lobe as above.
        return p.normal.lerp(normal, 0.44).normalize_or(p.normal);
    }
    normal
}
fn wall_bands(
    seg: WallSegment,
    high: &VisualColumn,
    low: &VisualColumn,
    a: Option<MeltLip>,
    b: Option<MeltLip>,
) -> [u32; 10] {
    // Bounded stack, not a heap allocation per one-cell wall face.
    let mut levels = [seg.lower_mm; 10];
    levels[1] = seg.upper_mm;
    let mut cursor = 2;
    if e227_enabled() && high.total_mm - low.total_mm >= DEEP_RIM_MM && (high.edited || low.edited)
    {
        let span = high.total_mm - low.total_mm;
        let width = (span / 8).clamp(1, 120);
        levels[cursor] = (low.total_mm + width).clamp(seg.lower_mm, seg.upper_mm);
        cursor += 1;
        levels[cursor] = (high.total_mm - width).clamp(seg.lower_mm, seg.upper_mm);
        cursor += 1;
    }
    for l in [a, b]
        .into_iter()
        .flatten()
        .filter(|l| l.shoulder.is_some())
    {
        for knot in l.knots() {
            levels[cursor] = knot.clamp(seg.lower_mm, seg.upper_mm);
            cursor += 1;
        }
    }
    levels.sort_unstable();
    levels
}
fn wall_band_normal(
    shade: DVec3,
    p: SurfacePoint,
    high: &VisualColumn,
    low: &VisualColumn,
    mm: u32,
) -> DVec3 {
    let span = high.total_mm - low.total_mm;
    if !e227_enabled() || span < DEEP_RIM_MM || !(high.edited || low.edited) {
        return shade;
    }
    let width = f64::from((span / 8).clamp(1, 120));
    let ramp = (1. - f64::from((mm - low.total_mm).min(high.total_mm - mm)) / width).clamp(0., 1.);
    shade.lerp(p.normal, 0.32 * ramp * ramp).normalize_or(shade)
}
fn snow_crust_normal(
    p: SurfacePoint,
    shade: DVec3,
    seg: WallSegment,
    high: &VisualColumn,
    low: &VisualColumn,
) -> DVec3 {
    if seg.material != 0 || high.edited || low.edited {
        return shade;
    }
    let optical_width = 2.0 * f64::from(WALL_NORMAL_HALO) * CELL_M;
    let relative = (f64::from(seg.layer_thickness_mm) / 1000. / optical_width).clamp(0., 1.);
    p.normal
        .lerp(shade, relative * relative)
        .normalize_or(shade)
}
fn wall<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    high: &VisualColumn,
    low: &VisualColumn,
    gradients: Option<[DVec2; 2]>,
) {
    if a.distance_squared(b) < 1e-18 || high.total_mm <= low.total_mm {
        return;
    }
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    if ctx.source.continuous_fan()
        && [pa, pb].into_iter().any(|p| {
            [high, low].into_iter().any(|col| {
                (ctx.source.local_shape_depth_m(p.dir, col) - f64::from(col.total_mm) / 1000.).abs()
                    > 1e-8
            })
        })
    {
        let f = [
            shaped_top_vertex(ctx.source, pa, high).body,
            shaped_top_vertex(ctx.source, pb, high).body,
        ];
        let c = [
            shaped_top_vertex(ctx.source, pa, low).body,
            shaped_top_vertex(ctx.source, pb, low).body,
        ];
        let normals = gradients.map_or([None, None], |g| {
            [
                wall_gradient_world(ctx, pa, g[0]),
                wall_gradient_world(ctx, pb, g[1]),
            ]
        });
        stitch_profiles(
            mesh,
            ctx.hex,
            anchor,
            pa,
            pb,
            f,
            c,
            high,
            Some(low),
            normals,
            true,
        );
        return;
    }
    let la = ctx.melt_lips.get(&local_node(a)).copied();
    let lb = ctx.melt_lips.get(&local_node(b)).copied();
    let body =
        |p: SurfacePoint, l: Option<MeltLip>, mm| l.map_or_else(|| p.at_mm(mm), |l| l.body(p, mm));
    let normal = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    let na = wall_appearance(ctx, pa, normal, gradients.map(|g| g[0]), la, high, low);
    let nb = wall_appearance(ctx, pb, normal, gradients.map(|g| g[1]), lb, high, low);
    let wet = if high.edited || low.edited { 1.0 } else { 0.0 };
    for seg in wall_segments(high, low.total_mm) {
        let na = snow_crust_normal(pa, na, seg, high, low);
        let nb = snow_crust_normal(pb, nb, seg, high, low);
        for band in wall_bands(seg, high, low, la, lb).windows(2) {
            if band[0] == band[1] {
                continue;
            }
            let lo = band[0];
            let hi = band[1];
            let v = [
                Vertex {
                    body: body(pa, la, lo),
                    normal: wall_band_normal(na, pa, high, low, lo),
                    border: pa.border,
                    depth_m: f64::from(seg.layer_upper_mm - lo) / 1000.,
                },
                Vertex {
                    body: body(pb, lb, lo),
                    normal: wall_band_normal(nb, pb, high, low, lo),
                    border: pb.border,
                    depth_m: f64::from(seg.layer_upper_mm - lo) / 1000.,
                },
                Vertex {
                    body: body(pb, lb, hi),
                    normal: wall_band_normal(nb, pb, high, low, hi),
                    border: pb.border,
                    depth_m: f64::from(seg.layer_upper_mm - hi) / 1000.,
                },
                Vertex {
                    body: body(pa, la, hi),
                    normal: wall_band_normal(na, pa, high, low, hi),
                    border: pa.border,
                    depth_m: f64::from(seg.layer_upper_mm - hi) / 1000.,
                },
            ];
            mesh.face_oriented(
                ctx.hex,
                anchor,
                &v,
                seg.material,
                wet,
                seg.layer_thickness_mm,
                high.total_mm,
                Face::Wall,
                Some(normal),
            );
        }
    }
}
/// Bridge a fine top to its actual neighboring coarse edge. The two linear
/// profiles may cross; split at that crossing before triangulation rather
/// than emitting a self-intersecting quad with one normal for both sides.
/// When crossing covers an actual depth discontinuity, use the high column's
/// real layer order on the bridge rather than an entire snow-colored curtain.
#[allow(clippy::too_many_arguments)]
fn stitch_profiles(
    mesh: &mut MeshBuilder,
    hex: HexId,
    anchor: DVec3,
    pa: SurfacePoint,
    pb: SurfacePoint,
    f: [DVec3; 2],
    c: [DVec3; 2],
    own: &VisualColumn,
    neighbor: Option<&VisualColumn>,
    shades: [Option<DVec3>; 2],
    physical_step: bool,
) {
    if f[0].distance(c[0]) < 0.00005 && f[1].distance(c[1]) < 0.00005 {
        return;
    }
    let normal = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    let a = (f[0] - c[0]).dot(pa.dir);
    let b = (f[1] - c[1]).dot(pb.dir);
    let cross_at = if a * b < 0.0 {
        Some((a / (a - b)).clamp(0.0, 1.0))
    } else {
        None
    };
    let pieces = if let Some(t) = cross_at {
        [(0., t), (t, 1.)]
    } else {
        [(0., 1.), (1., 1.)]
    };
    let other = neighbor.unwrap_or(own);
    for (t0, t1) in pieces {
        if t1 - t0 < 1e-10 {
            continue;
        }
        let fine_higher = a + (b - a) * ((t0 + t1) * 0.5) >= 0.0;
        let fp = [f[0].lerp(f[1], t0), f[0].lerp(f[1], t1)];
        let cp = [c[0].lerp(c[1], t0), c[0].lerp(c[1], t1)];
        let (hi, lo, n, h, l) = if fine_higher {
            (fp, cp, normal, own, other)
        } else {
            (cp, fp, -normal, other, own)
        };
        let border = [
            pa.border + (pb.border - pa.border) * t0,
            pa.border + (pb.border - pa.border) * t1,
        ];
        let shade_at = |t: f64| match shades {
            [Some(a), Some(b)] => a.lerp(b, t).try_normalize(),
            [Some(a), None] if t <= 1e-8 => Some(a),
            [None, Some(b)] if t >= 1.0 - 1e-8 => Some(b),
            _ => None,
        };
        let tiny_equal_depth =
            h.total_mm == l.total_mm && hi[0].distance(lo[0]).max(hi[1].distance(lo[1])) < 0.005;
        let shading = if tiny_equal_depth {
            // Sub-millimetre/curvature-only seams on the same real layer
            // have the host surface's optical normal, not cardinal glare.
            [
                pa.normal.lerp(pb.normal, t0).normalize(),
                pa.normal.lerp(pb.normal, t1).normalize(),
            ]
        } else {
            let shade = |t: f64| {
                let v = shade_at(t);
                if e227_enabled()
                    && h.total_mm.saturating_sub(l.total_mm) >= DEEP_RIM_MM
                    && (h.edited || l.edited)
                {
                    if let Some(shared) = v {
                        return deep_contour_shade(
                            n,
                            shared,
                            pa.dir.lerp(pb.dir, t).normalize_or(pa.dir),
                        );
                    }
                }
                wall_shade_in_hemisphere(n, v)
            };
            [shade(t0), shade(t1)]
        };
        let vertex = |i: usize, t: f64, depth: f64| Vertex {
            body: lo[i].lerp(hi[i], t),
            normal: shading[i],
            border: border[i],
            depth_m: depth,
        };
        let segments = wall_segments(h, l.total_mm);
        if segments.is_empty() {
            // Curvature-only LOD bridge or equal depth. Its thickness is
            // technical, but pigment remains that of its upper real column.
            let (m, t) = h.top();
            let v = [
                vertex(0, 0., 0.),
                vertex(1, 0., 0.),
                vertex(1, 1., 0.),
                vertex(0, 1., 0.),
            ];
            mesh.face_oriented(hex, anchor, &v, m, 0., t, 1_000_000, Face::Skirt, Some(n));
        } else {
            let base = l.total_mm;
            let span = f64::from(h.total_mm - base);
            for seg in segments {
                let a = f64::from(seg.lower_mm - base) / span;
                let b = f64::from(seg.upper_mm - base) / span;
                let low_d = f64::from(seg.layer_upper_mm - seg.lower_mm) / 1000.;
                let high_d = f64::from(seg.layer_upper_mm - seg.upper_mm) / 1000.;
                let mut v = [
                    vertex(0, a, low_d),
                    vertex(1, a, low_d),
                    vertex(1, b, high_d),
                    vertex(0, b, high_d),
                ];
                if physical_step {
                    let crust_a = SurfacePoint {
                        normal: pa.normal.lerp(pb.normal, t0).normalize(),
                        ..pa
                    };
                    let crust_b = SurfacePoint {
                        normal: pa.normal.lerp(pb.normal, t1).normalize(),
                        ..pb
                    };
                    for i in [0, 3] {
                        v[i].normal = snow_crust_normal(crust_a, v[i].normal, seg, h, l);
                    }
                    for i in [1, 2] {
                        v[i].normal = snow_crust_normal(crust_b, v[i].normal, seg, h, l);
                    }
                }
                mesh.face_oriented(
                    hex,
                    anchor,
                    &v,
                    seg.material,
                    if h.edited || l.edited { 1. } else { 0. },
                    seg.layer_thickness_mm,
                    if physical_step { h.total_mm } else { 1_000_000 },
                    if physical_step {
                        Face::Wall
                    } else {
                        Face::Skirt
                    },
                    Some(n),
                );
            }
        }
    }
}
fn stitch_edge<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    own: &VisualColumn,
    neighbor: Option<&VisualColumn>,
    coarse: [DVec3; 2],
    gradients: [DVec2; 2],
    physical_step: bool,
) {
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let fine = [pa.at_mm(own.total_mm), pb.at_mm(own.total_mm)];
    let shades = [
        wall_gradient_world(ctx, pa, gradients[0]),
        wall_gradient_world(ctx, pb, gradients[1]),
    ];
    stitch_profiles(
        mesh,
        ctx.hex,
        anchor,
        pa,
        pb,
        fine,
        coarse,
        own,
        neighbor,
        shades,
        physical_step,
    );
}
fn shared_edge_stitch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    c: &VisualColumn,
    gradients: [DVec2; 2],
) -> bool {
    let (Some(ca), Some(cb)) = (ctx.boundary_body(a), ctx.boundary_body(b)) else {
        return false;
    };
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let fa = pa.at_mm(c.total_mm);
    let fb = pb.at_mm(c.total_mm);
    let shades = [
        wall_gradient_world(ctx, pa, gradients[0]),
        wall_gradient_world(ctx, pb, gradients[1]),
    ];
    stitch_profiles(
        mesh,
        ctx.hex,
        anchor,
        pa,
        pb,
        [fa, fb],
        [ca, cb],
        c,
        None,
        shades,
        false,
    );
    true
}
fn owner_patch(grid: &PlanetGrid, d: DVec3) -> Option<PatchKey> {
    let hex = grid.hex_at(d);
    let p = (grid.to_local(hex, d) / PATCH_M).floor();
    Some(PatchKey {
        hex,
        x: i16::try_from(p.x as i32).ok()?,
        y: i16::try_from(p.y as i32).ok()?,
    })
}
/// A complete exact patch from the same reference cells E97 edits. Include
/// the one-cell geometric neighbor and eight-cell wall-lighting halo from
/// REAL neighbor samples, but emit only owned top faces and walls where our
/// column is the taller one. All layer boundaries come
/// from the high column's remaining quantized millimetres.
pub fn exact_patch_mesh(source: &impl MeshSource, key: PatchKey) -> Result<RenderedMesh, String> {
    exact_patch_mesh_owned(source, key, &BTreeSet::from([key]))
}
pub fn exact_patch_mesh_owned(
    source: &impl MeshSource,
    key: PatchKey,
    owned: &BTreeSet<PatchKey>,
) -> Result<RenderedMesh, String> {
    exact_patch_mesh_impl(source, key, owned, true)
}
fn exact_patch_mesh_impl(
    source: &impl MeshSource,
    key: PatchKey,
    owned: &BTreeSet<PatchKey>,
    cache_lattice: bool,
) -> Result<RenderedMesh, String> {
    let plan = freeze_coarse_interfaces(
        source,
        key.hex,
        owned,
        coarse_refinements(source, key.hex, owned),
    )?;
    exact_patch_mesh_with_plan(source, key, owned, &plan, cache_lattice)
}
fn exact_patch_mesh_with_plan(
    source: &impl MeshSource,
    key: PatchKey,
    owned: &BTreeSet<PatchKey>,
    plan: &CoarsePlan,
    cache_lattice: bool,
) -> Result<RenderedMesh, String> {
    let g = source.grid();
    let hex = key.hex;
    let outline = field_outline(g, hex);
    let gx = i32::from(key.x) * PATCH_CELLS as i32;
    let gy = i32::from(key.y) * PATCH_CELLS as i32;
    let patch_lo = lattice_corner(gx, gy);
    let patch_hi = lattice_corner(gx + PATCH_CELLS as i32, gy + PATCH_CELLS as i32);
    let anchor = g.from_local(hex, (patch_lo + patch_hi) * 0.5) * g.radius();
    if clipped_rect(&outline, patch_lo, patch_hi).len() < 3 {
        return Ok(MeshBuilder::default().finish(anchor));
    }
    let mut mesh = MeshBuilder::for_exact_patch();
    let interior = rectangle(patch_lo, patch_hi)
        .iter()
        .all(|&p| inside(&outline, p));
    let mut ctx = FieldContext::new(source, hex);
    if !interior {
        ctx.prepare_boundary()?;
    } else if cache_lattice {
        ctx.cache_interior_lattice(gx, gy);
    }
    let neighbors = std::array::from_fn::<_, 4, _>(|side| patch_neighbor(key, side));
    let adjacent_owned = neighbors.map(|k| k.is_some_and(|k| owned.contains(&k)));
    let halo = WALL_NORMAL_HALO;
    let n = PATCH_CELLS + 2 * halo as usize;
    let mut cols = Vec::with_capacity(n * n);
    for y in -halo..PATCH_CELLS as i32 + halo {
        for x in -halo..PATCH_CELLS as i32 + halo {
            cols.push(source.cell_at(hex, gx + x, gy + y)?);
        }
    }
    let col = |x: i32, y: i32| &cols[(y + halo) as usize * n + (x + halo) as usize];
    let gradients = WallGradients::new(&cols, n, gx, gy);
    if source.continuous_fan() {
        // Cache the shared derived natural shoulder once over the existing
        // small exact patch halo; no world-scale raster or repeated per-node
        // macro generation. Source depth and layer identities stay untouched.
        let points = (-halo..PATCH_CELLS as i32 + halo)
            .flat_map(|y| (-halo..PATCH_CELLS as i32 + halo).map(move |x| (x, y)))
            .map(|(x, y)| fan_column_point(source, hex, gx + x, gy + y, col(x, y)))
            .collect::<Vec<_>>();
        let shaped_col = |x: i32, y: i32| points[(y + halo) as usize * n + (x + halo) as usize];
        for y in -1..=PATCH_CELLS as i32 {
            for x in -1..=PATCH_CELLS as i32 {
                let c = col(x, y);
                let lower =
                    (-1..=1).any(|dy| (-1..=1).any(|dx| col(x + dx, y + dy).total_mm < c.total_mm));
                let touched = (-1..=1).any(|dy| (-1..=1).any(|dx| col(x + dx, y + dy).edited));
                let natural =
                    (-1..=1).any(|dy| (-1..=1).any(|dx| shaped_col(x + dx, y + dy).macro_rounded));
                if c.total_mm == 0 || (!natural && (!lower || !touched)) {
                    continue;
                }
                if let Some(fan) =
                    smooth_surface::fan_cell_with(g, hex, gx + x, gy + y, |xx, yy| {
                        Some(shaped_col(xx - gx, yy - gy))
                    })
                    .filter(|f| f.smoothed)
                {
                    ctx.fan_cells.insert((gx + x, gy + y), fan);
                    for dy in 0..=1 {
                        for dx in 0..=1 {
                            if (0..=PATCH_CELLS as i32).contains(&(x + dx))
                                && (0..=PATCH_CELLS as i32).contains(&(y + dy))
                            {
                                ctx.wall_gradients.insert(
                                    (gx + x + dx, gy + y + dy),
                                    gradients.vertex(x + dx, y + dy),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    // Geometry belongs to the existing owner. The 4 true, incident columns
    // already live in its halo. No foreign mesh jobs or reads of distant ice.
    if e227_enabled() && !source.continuous_fan() && cols.iter().any(|c| c.edited) {
        let size = PATCH_CELLS as i32;
        for y in 0..=size {
            for x in 0..=size {
                let ns = [col(x - 1, y - 1), col(x, y - 1), col(x, y), col(x - 1, y)];
                if !ns.iter().any(|c| c.edited) {
                    continue;
                }
                let h = ns.map(|c| c.total_mm);
                if h.iter().min() == h.iter().max() {
                    continue;
                }
                if (y == 0 && !adjacent_owned[0])
                    || (x == size && !adjacent_owned[1])
                    || (y == size && !adjacent_owned[2])
                    || (x == 0 && !adjacent_owned[3])
                {
                    continue;
                }
                let local = lattice_corner(gx + x, gy + y);
                if !interior && ctx.local_point(local).border < 2. * CELL_M {
                    continue;
                }
                let pin = x == 0 || y == 0 || x == size || y == size;
                prepare_melt_lip(&mut ctx, local, h, gradients.vertex(x, y), CELL_M, pin);
            }
        }
    }
    for y in 0..PATCH_CELLS as i32 {
        for x in 0..PATCH_CELLS as i32 {
            let c = col(x, y);
            let lo = lattice_corner(gx + x, gy + y);
            let hi = lattice_corner(gx + x + 1, gy + y + 1);
            let rect: [DVec2; 4];
            let clipped;
            let poly: &[DVec2] = if interior {
                rect = rectangle(lo, hi);
                &rect
            } else {
                clipped = clipped_rect(&outline, lo, hi);
                &clipped
            };
            if poly.len() < 3 {
                continue;
            }
            let neighbours = [col(x, y - 1), col(x + 1, y), col(x, y + 1), col(x - 1, y)];
            let wet = if neighbours
                .iter()
                .any(|n| n.total_mm != c.total_mm && (n.edited || c.edited))
            {
                1.
            } else {
                0.
            };
            let cell_key = (gx + x, gy + y);
            let shaped = ctx.fan_cells.contains_key(&cell_key)
                && poly.len() == 4
                && poly.iter().all(|p| {
                    [lo.x, hi.x].iter().any(|v| (p.x - v).abs() < 1e-8)
                        && [lo.y, hi.y].iter().any(|v| (p.y - v).abs() < 1e-8)
                });
            if shaped {
                fan_render_cell(&mut ctx, &mut mesh, anchor, cell_key, c, wet)?;
            } else {
                top_polygon(&mut ctx, &mut mesh, anchor, poly, c, wet);
            }
            for (i, &a) in poly.iter().enumerate() {
                let b = poly[(i + 1) % poly.len()];
                let near = |p: f64, q: f64| (p - q).abs() < 1e-8;
                let neighbour = if near(a.y, lo.y) && near(b.y, lo.y) {
                    Some(neighbours[0])
                } else if near(a.x, hi.x) && near(b.x, hi.x) {
                    Some(neighbours[1])
                } else if near(a.y, hi.y) && near(b.y, hi.y) {
                    Some(neighbours[2])
                } else if near(a.x, lo.x) && near(b.x, lo.x) {
                    Some(neighbours[3])
                } else {
                    None
                };
                let patch_side = if near(a.y, patch_lo.y) && near(b.y, patch_lo.y) {
                    Some(0)
                } else if near(a.x, patch_hi.x) && near(b.x, patch_hi.x) {
                    Some(1)
                } else if near(a.y, patch_hi.y) && near(b.y, patch_hi.y) {
                    Some(2)
                } else if near(a.x, patch_lo.x) && near(b.x, patch_lo.x) {
                    Some(3)
                } else {
                    None
                };
                if source.continuous_fan() {
                    let side = rect_edge_side(a, b, lo, hi);
                    if let (Some(side), Some(low)) = (side, neighbour) {
                        let (dx, dy) = SIDES[side];
                        let nk = (cell_key.0 + i32::from(dx), cell_key.1 + i32::from(dy));
                        let neighbour_shaped = ctx.fan_cells.contains_key(&nk);
                        let exact_neighbor = patch_side.is_none_or(|s| adjacent_owned[s]);
                        if exact_neighbor && (shaped || neighbour_shaped) {
                            // Both owners see the same shared half-cell
                            // nodes; only canonical owner emits a fallback
                            // stitch (if the query retains a real wall).
                            if cell_key < nk {
                                for ab in [[a, (a + b) * 0.5], [(a + b) * 0.5, b]] {
                                    fan_stitch(
                                        &mut ctx,
                                        &mut mesh,
                                        anchor,
                                        ab,
                                        (cell_key, c),
                                        (nk, low),
                                    )?;
                                }
                            }
                            continue;
                        }
                    }
                }
                if let Some(side) = patch_side {
                    if !adjacent_owned[side] {
                        match plan.interfaces.get(&(key, side)) {
                            Some(CoarseInterface::Stepped(blocks)) => {
                                let (dx, dy) = SIDES[side];
                                let nx = gx + x + i32::from(dx);
                                let ny = gy + y + i32::from(dy);
                                if let Some(block) = blocks.get(&(nx, ny)) {
                                    if let Some(profile) =
                                        block_profile(&mut ctx, block, side, a, b)
                                    {
                                        if shaped || block.fan.is_some() {
                                            let mid = (a + b) * 0.5;
                                            for ab in [[a, mid], [mid, b]] {
                                                let cb = block_profile(
                                                    &mut ctx, block, side, ab[0], ab[1],
                                                )
                                                .unwrap_or(profile);
                                                let [pa, pb] = [
                                                    ctx.local_point(ab[0]),
                                                    ctx.local_point(ab[1]),
                                                ];
                                                let fa = fan_body(&mut ctx, cell_key, ab[0], c);
                                                let fb = fan_body(&mut ctx, cell_key, ab[1], c);
                                                let shades = [
                                                    wall_gradient_world(
                                                        &ctx,
                                                        pa,
                                                        gradients.at(ab[0]),
                                                    ),
                                                    wall_gradient_world(
                                                        &ctx,
                                                        pb,
                                                        gradients.at(ab[1]),
                                                    ),
                                                ];
                                                stitch_profiles(
                                                    &mut mesh,
                                                    hex,
                                                    anchor,
                                                    pa,
                                                    pb,
                                                    [fa, fb],
                                                    cb,
                                                    c,
                                                    Some(&block.column),
                                                    shades,
                                                    true,
                                                );
                                            }
                                        } else {
                                            stitch_edge(
                                                &mut ctx,
                                                &mut mesh,
                                                anchor,
                                                a,
                                                b,
                                                c,
                                                Some(&block.column),
                                                profile,
                                                [gradients.at(a), gradients.at(b)],
                                                true,
                                            );
                                        }
                                        continue;
                                    }
                                }
                            }
                            Some(CoarseInterface::Unrefined(chord)) => {
                                if let (Some(ca), Some(cb)) = (chord.at(a), chord.at(b)) {
                                    if shaped {
                                        let mid = (a + b) * 0.5;
                                        for (ab, co) in [
                                            ([a, mid], [ca, ca.lerp(cb, 0.5)]),
                                            ([mid, b], [ca.lerp(cb, 0.5), cb]),
                                        ] {
                                            let [pa, pb] =
                                                [ctx.local_point(ab[0]), ctx.local_point(ab[1])];
                                            let fa = fan_body(&mut ctx, cell_key, ab[0], c);
                                            let fb = fan_body(&mut ctx, cell_key, ab[1], c);
                                            let shades = [
                                                wall_gradient_world(&ctx, pa, gradients.at(ab[0])),
                                                wall_gradient_world(&ctx, pb, gradients.at(ab[1])),
                                            ];
                                            stitch_profiles(
                                                &mut mesh,
                                                hex,
                                                anchor,
                                                pa,
                                                pb,
                                                [fa, fb],
                                                co,
                                                c,
                                                neighbour,
                                                shades,
                                                false,
                                            );
                                        }
                                    } else {
                                        stitch_edge(
                                            &mut ctx,
                                            &mut mesh,
                                            anchor,
                                            a,
                                            b,
                                            c,
                                            neighbour,
                                            [ca, cb],
                                            [gradients.at(a), gradients.at(b)],
                                            false,
                                        );
                                    }
                                    continue;
                                }
                            }
                            None => {}
                        }
                    }
                }
                if let Some(low) = neighbour {
                    if c.total_mm > low.total_mm {
                        wall(
                            &mut ctx,
                            &mut mesh,
                            anchor,
                            a,
                            b,
                            c,
                            low,
                            Some([gradients.at(a), gradients.at(b)]),
                        );
                    }
                } else {
                    // On a shared chart edge, stitch to the same canonical
                    // coarse profile only when the true neighbor is not exact.
                    // Otherwise show the actual radial layer difference.
                    let e = b - a;
                    if e.length_squared() > 1e-18 {
                        let outward = DVec2::new(e.y, -e.x).normalize();
                        let d = g.from_local(hex, (a + b) * 0.5 + outward * (CELL_M * 0.51));
                        let fine_neighbour = owner_patch(g, d).is_some_and(|k| owned.contains(&k));
                        if !fine_neighbour {
                            if source.continuous_fan()
                                && ctx.boundary_body(a).is_some()
                                && ctx.boundary_body(b).is_some()
                            {
                                let points = ctx.boundary_split_points(a, b);
                                if points.windows(2).all(|p| {
                                    shared_edge_stitch(
                                        &mut ctx,
                                        &mut mesh,
                                        anchor,
                                        p[0],
                                        p[1],
                                        c,
                                        [gradients.at(p[0]), gradients.at(p[1])],
                                    )
                                }) {
                                    continue;
                                }
                            } else if shared_edge_stitch(
                                &mut ctx,
                                &mut mesh,
                                anchor,
                                a,
                                b,
                                c,
                                [gradients.at(a), gradients.at(b)],
                            ) {
                                continue;
                            }
                        }
                        let low = source.at(d)?;
                        if c.total_mm > low.total_mm {
                            wall(
                                &mut ctx,
                                &mut mesh,
                                anchor,
                                a,
                                b,
                                c,
                                &low,
                                Some([gradients.at(a), gradients.at(b)]),
                            );
                        }
                        if !fine_neighbour {
                            boundary_skirt(&mut ctx, &mut mesh, anchor, a, b, c, c, false);
                        }
                    }
                }
            }
        }
    }
    Ok(mesh.finish(anchor))
}

/// The changed patch plus adjacent patches. Same-chart cardinal neighbours
/// always included. At a field edge map corner/side samples to correct
/// adjacent charts too, so both sides of any newly exposed wall can refresh.
pub fn affected_patch_keys(grid: &PlanetGrid, key: PatchKey) -> BTreeSet<PatchKey> {
    let mut out = BTreeSet::from([key]);
    for (dx, dy) in [(1i16, 0i16), (-1, 0), (0, 1), (0, -1)] {
        if let (Some(x), Some(y)) = (key.x.checked_add(dx), key.y.checked_add(dy)) {
            out.insert(PatchKey { hex: key.hex, x, y });
        }
    }
    for i in -1..=3 {
        for j in -1..=3 {
            let p = (DVec2::new(f64::from(key.x), f64::from(key.y))
                + DVec2::new(i as f64 * 0.5, j as f64 * 0.5))
                * PATCH_M;
            let d = grid.from_local(key.hex, p);
            let h = grid.hex_at(d);
            if h != key.hex {
                let q = (grid.to_local(h, d) / PATCH_M).floor();
                if let (Ok(x), Ok(y)) = (i16::try_from(q.x as i32), i16::try_from(q.y as i32)) {
                    out.insert(PatchKey { hex: h, x, y });
                }
            }
        }
    }
    out
}

/// Geometry and ownership selection use the cardinal neighborhood above.
/// A changed depth column additionally influences the square 8-cell normal
/// stencil of a diagonal exact patch. Keep this invalidation-only expansion
/// separate: selecting more fine slots would steal E109 contact coverage.
fn affected_depth_patch_keys(grid: &PlanetGrid, key: PatchKey) -> BTreeSet<PatchKey> {
    let mut out = affected_patch_keys(grid, key);
    debug_assert!((WALL_NORMAL_HALO as usize) < PATCH_CELLS);
    for dx in [-1i16, 1] {
        for dy in [-1i16, 1] {
            if let (Some(x), Some(y)) = (key.x.checked_add(dx), key.y.checked_add(dy)) {
                out.insert(PatchKey { hex: key.hex, x, y });
            }
        }
    }
    out
}

/// Exact cross-chart read set of the regular depth/normal lattice. The
/// source in `ExcavationSource::cell_at` resolves out-of-chart cell centers
/// against the physical owner, not a continuation of this chart's data.
/// Sample that same stencil only for edge patches; the reverse dependency
/// makes rotated/corner chart boundaries independent of the sparse geometric
/// owner samples in `affected_patch_keys`.
fn foreign_halo_sources(source: &ExcavationSource, key: PatchKey) -> BTreeSet<PatchKey> {
    let grid = source.grid;
    let n = PATCH_CELLS as i32;
    let gx = i32::from(key.x) * n;
    let gy = i32::from(key.y) * n;
    let halo = WALL_NORMAL_HALO;
    let mid = (DVec2::new(f64::from(key.x), f64::from(key.y)) + DVec2::splat(0.5)) * PATCH_M;
    let half_diagonal = (PATCH_M * 0.5 + f64::from(halo) * CELL_M) * 2.0_f64.sqrt();
    let radius = grid.radius();
    // Lambert inverse's largest singular value is 1/(R*sqrt(1-r²/4R²)).
    // Bound the chord distance from the patch center over the entire expanded
    // rectangle. If farther than that from every exact Voronoi plane, none
    // of its lattice samples crosses a chart edge. Near the antipode or a
    // boundary always fall back to the exact samples (no heuristic skip).
    let farthest = (mid.length() + half_diagonal) / (2. * radius);
    if farthest < 1. {
        let max_delta = half_diagonal / (radius * (1. - farthest * farthest).sqrt()) + 1e-12;
        let dir = grid.from_local(key.hex, mid);
        let center = grid.center(key.hex);
        if grid
            .neighbors(key.hex)
            .iter()
            .all(|&h| dir.dot((center - grid.center(h)).normalize()) > max_delta)
        {
            return BTreeSet::new();
        }
    }
    let mut sources = BTreeSet::new();
    let baseline = source.strata.baseline(grid, source.relief);
    for y in -halo..n + halo {
        for x in -halo..n + halo {
            let dir = grid.from_local(key.hex, cell_center(gx + x, gy + y));
            if grid.hex_at_from(key.hex, dir) != key.hex {
                // The authoritative point sample can snap an invalid cell
                // center to an adjacent valid cell at the clipped chart
                // edge. Its *returned* key, not the geometric patch floor,
                // is the actual dependency of ExcavationSource::cell_at.
                if let Ok(sample) = source.excavation.sample_at(grid, &baseline, dir) {
                    sources.insert(sample.key);
                }
            }
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e227_optics_records_are_bounded_and_stable_across_profiles() {
        use super::super::{
            biomes::Biome,
            nature_view::{NatureTint, NatureTints},
            regrowth::{CandidateId, GrowthKind, GrowthStage},
        };
        let grid = PlanetGrid::new(2000., 10000.);
        let make = |height, stage| NatureTint {
            id: CandidateId {
                face: 0,
                x: 0,
                y: 0,
            },
            direction: DVec3::Z,
            ground_pos: DVec3::Z * 2000.,
            ground_normal: DVec3::Z,
            clearance_radius_m: 0.6,
            footprint_radius_m: 0.4,
            model_height_m: height,
            yaw_rad: std::f64::consts::FRAC_PI_2,
            biome: Biome::Conifer,
            kind: GrowthKind::Tree,
            mask_slot: Some(2), // actual birch_a atlas slot
            stage,
        };
        let mut t = NatureTints::default();
        t.fields.insert(
            HexId(0),
            vec![
                make(3.0, GrowthStage::Released),
                make(1.0, GrowthStage::Tint),
            ],
        );
        t.fields
            .insert(HexId(1), vec![make(2.0, GrowthStage::Tint)]);
        let (fields, data, max_height) = tint_buffers(&grid, Some(&t));
        assert_eq!(&fields[0..4], &[0, 2, 2, 1]);
        assert_eq!(data.len(), 3 * TINT_STRIDE);
        assert_eq!(data[2][0..3], [27., 0.4, 1.]);
        assert!(data[2][3].abs() < 1e-6);
        assert_eq!(data[3], [0., 0., 1., 1.]);
        assert_eq!(max_height, 2.);
        // The same authored object straddles the actual first edge of the
        // pentagon. Both fields receive identical optics, with no second ID.
        let h = HexId(0);
        let adjacent = grid.neighbors(h)[0];
        let edge = grid.corners(h)[0] + grid.corners(h)[1];
        let d = edge.normalize().lerp(grid.center(h), 0.0001).normalize();
        let mut crossing = make(2.0, GrowthStage::Tint);
        crossing.direction = d;
        crossing.ground_pos = d * grid.radius();
        crossing.ground_normal = d;
        let mut across = NatureTints::default();
        across.fields.insert(h, vec![crossing]);
        let (f, packed, _) = tint_buffers(&grid, Some(&across));
        let record = |k: HexId| {
            let off = f[2 * k.0 as usize] as usize * TINT_STRIDE;
            assert_eq!(f[2 * k.0 as usize + 1], 1);
            &packed[off..off + TINT_STRIDE]
        };
        assert_eq!(record(h), record(adjacent));
        assert_eq!(packed.len(), 2 * TINT_STRIDE);

        let (fields, blank, empty) = tint_buffers(&grid, None);
        assert!(fields.iter().all(|n| *n == 0));
        assert_eq!(blank.len(), TINT_STRIDE);
        assert_eq!(empty, 0.);
        for (sight, rich, expect) in [
            (0, true, (0., 0.)),
            (35, true, (8., 0.)),
            (70, true, (16., 1.)),
            (120, true, (26., 2.)),
            (120, false, (8., 0.)),
        ] {
            let p = ice_optics(sight, rich, true, max_height);
            assert_eq!((p.x, p.y), (expect.0, expect.1));
            assert_eq!((p.z, p.w), (1., 2.));
        }
    }
    fn col(layers: &[(u8, u32)], edited: bool) -> VisualColumn {
        VisualColumn {
            layers: layers
                .iter()
                .map(|&(material, depth_mm)| Layer { material, depth_mm })
                .collect(),
            edited,
            total_mm: layers.iter().map(|p| p.1).sum(),
            initial_mm: layers.iter().map(|p| p.1).sum(),
        }
    }
    #[test]
    fn canonical_shared_edge_profiles_are_equal_from_both_charts() {
        let grid = PlanetGrid::new(2000., 10000.);
        let h = HexId(20);
        let corners = grid.corners(h);
        let a = corners[0];
        let b = corners[1];
        for i in 0..=EDGE_STEPS {
            assert_eq!(
                edge_direction(a, b, i, EDGE_STEPS)
                    .to_array()
                    .map(f64::to_bits),
                edge_direction(b, a, EDGE_STEPS - i, EDGE_STEPS)
                    .to_array()
                    .map(f64::to_bits)
            );
        }
        let other = grid.neighbors(h)[0];
        let f = Flat { grid, hex: h };
        let mut x = FieldContext::new(&f, h);
        x.prepare_boundary().unwrap();
        let mut y = FieldContext::new(&f, other);
        y.prepare_boundary().unwrap();
        for i in 0..EDGE_STEPS {
            let d = edge_direction(a, b, i, EDGE_STEPS);
            let one = x.boundary_body(f.grid.to_local(h, d)).unwrap();
            let two = y.boundary_body(f.grid.to_local(other, d)).unwrap();
            assert!(one.distance(two) < 1e-8);
        }
    }
    #[test]
    fn canonical_background_chord_has_no_redundant_vertical_skirt() {
        let source = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let h = source.hex;
        let other = source.grid.neighbors(h)[0];
        let mut a = FieldContext::new(&source, h);
        let mut b = FieldContext::new(&source, other);
        a.prepare_boundary().unwrap();
        b.prepare_boundary().unwrap();
        let corners = source.grid.corners(h);
        // Every chart edge segment already joins the common canonical
        // profile, independent of how each near field subdivides its top.
        for (i, &one) in corners.iter().enumerate() {
            let two = corners[(i + 1) % corners.len()];
            for k in 0..EDGE_STEPS {
                let q = edge_direction(one, two, k, EDGE_STEPS);
                let r = edge_direction(one, two, k + 1, EDGE_STEPS);
                let qa = source.grid.to_local(h, q);
                let ra = source.grid.to_local(h, r);
                let c = source.at(q).unwrap();
                let d = source.at(r).unwrap();
                assert!(a.boundary_body(qa).is_some() && a.boundary_body(ra).is_some());
                let mut m = MeshBuilder::default();
                boundary_skirt(
                    &mut a,
                    &mut m,
                    source.grid.center(h) * source.grid.radius(),
                    qa,
                    ra,
                    &c,
                    &d,
                    true,
                );
                assert_eq!(
                    m.stats.skirt_triangles, 0,
                    "canonical edge must have no duplicated wall strips"
                );
            }
        }
        // The genuinely noncanonical exact-side fallback remains available
        // where a physical column has no matching published shared profile.
        let q = corners[0];
        let r = edge_direction(corners[0], corners[1], 1, EDGE_STEPS);
        let qa = source.grid.to_local(h, q);
        let ra = source.grid.to_local(h, r);
        let c = source.at(q).unwrap();
        let d = source.at(r).unwrap();
        let mut m = MeshBuilder::default();
        boundary_skirt(
            &mut a,
            &mut m,
            source.grid.center(h) * source.grid.radius(),
            qa,
            ra,
            &c,
            &d,
            false,
        );
        assert_eq!(m.stats.skirt_triangles, 2);
    }
    #[test]
    fn low_camera_relocation_prioritizes_own_missing_or_far_field() {
        let source = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let h = HexId(42);
        let eye = source.grid.center(h) * (source.grid.radius() + 1.76);
        let mut state = VolumeViewState::default();
        let old = FieldVisual {
            entity: Entity::PLACEHOLDER,
            detail: true,
            owned: BTreeSet::new(),
            coarse: CoarsePlan::default(),
            complete: false,
        };
        state.fields.insert(source.hex, old);
        assert_eq!(urgent_ground_field(&source, eye, &state), Some(h));
        state.fields.insert(
            h,
            FieldVisual {
                entity: Entity::PLACEHOLDER,
                detail: false,
                owned: BTreeSet::new(),
                coarse: CoarsePlan::default(),
                complete: false,
            },
        );
        assert_eq!(urgent_ground_field(&source, eye, &state), Some(h));
        assert!(
            urgent_ground_field(
                &source,
                source.grid.center(h) * (source.grid.radius() + 25.),
                &state
            )
            .is_none(),
            "ordinary high flight must not preempt the far budget"
        );
        state.fields.get_mut(&h).unwrap().detail = true;
        assert!(urgent_ground_field(&source, eye, &state).is_none());
    }
    #[test]
    fn e116_actual_background_queue_preserves_shell_and_cancels_only_hidden_prefetch() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerPose, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let dir = grid.center(HexId(899));
        let forward = dir.any_orthonormal_vector();
        let eye = dir * (grid.radius() + 18.);
        let remote = grid.hex_at(-dir);
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: eye,
                look: forward,
            },
        );
        players.join(
            PlayerId::GUEST,
            PlayerPose {
                pos: grid.center(remote) * grid.radius(),
                look: -forward,
            },
        );
        let mut state = VolumeViewState::default();
        let mut previous = None;
        for speed in [
            values.jetpack.lufttempo_m_pro_s,
            values.fahrzeuge["raumschiff"].flugtempo_m_pro_s.unwrap(),
        ] {
            for sign in [1., -1.] {
                players.get_mut(PlayerId::HOST).unwrap().motion.velocity = forward * speed * sign;
                let views = live_view_demands(eye, PlayerId::HOST, Some(&players), None, 120.);
                assert!(
                    state
                        .stream
                        .refresh(&grid, 17, &views, StreamLimits::default())
                );
                state.prefetch = prefetch_detail_fields(&grid, eye, &state.stream);
                state.missing = grid.ids().collect();
                stream_missing(&mut state, &grid, eye);
                let unique = state.missing.iter().copied().collect::<BTreeSet<_>>();
                assert_eq!(unique, grid.ids().collect());
                assert_eq!(state.missing.len(), grid.len());
                assert!(state.missing.iter().take(2).any(|&h| h == remote));
                assert!(state.prefetch.len() <= MAX_PREFETCH_DETAIL_FIELDS);
                if speed == values.fahrzeuge["raumschiff"].flugtempo_m_pro_s.unwrap() {
                    let leading = state.missing.iter().take(12).copied().collect::<Vec<_>>();
                    if let Some(old) = previous.replace(leading.clone()) {
                        assert_ne!(
                            old, leading,
                            "actual missing shell order must change at flight reversal"
                        );
                    }
                }
            }
        }
        let h = *state
            .prefetch
            .iter()
            .next()
            .expect("actual second peer coarse preview");
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let material = Handle::<VolumeMaterial>::default();
        let origin = WorldOrigin(DVec3::ZERO);
        let empty = BTreeSet::new();
        let (old, staged, coarse) = {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            let old = spawn_mesh(
                &mut world.commands(),
                &mut meshes,
                &material,
                far_field_mesh(&source, h, 2).unwrap(),
                &origin,
                "canonical field".into(),
                false,
            );
            let coarse = coarse_refinements(&source, h, &empty);
            let data = partitioned_field_mesh_with_plan(&source, h, &empty, &coarse).unwrap();
            let staged = spawn_mesh(
                &mut world.commands(),
                &mut meshes,
                &material,
                data,
                &origin,
                "speculative detailed field".into(),
                true,
            );
            (old, staged, coarse)
        };
        world.flush();
        state.fields.insert(
            h,
            FieldVisual {
                entity: old,
                detail: false,
                owned: empty.clone(),
                coarse: CoarsePlan::default(),
                complete: false,
            },
        );
        state.field_swap = Some(FieldSwap {
            hex: h,
            target_detail: true,
            target: empty,
            coarse,
            complete: false,
            background: staged,
            pending: VecDeque::new(),
            new_patches: BTreeMap::new(),
            ready_at: Some(3),
        });
        state.prefetch_swap = Some((h, staged));
        let mut ledger = Ledger::default();
        let center = grid.center(h);
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        assert!(
            volume
                .process(
                    &grid,
                    &values,
                    &mut ledger,
                    &[VolumeHit {
                        surface: SurfaceHit {
                            cause: Cause::Player(PlayerId::GUEST),
                            shape: HitShape::Disc {
                                center,
                                radius_m: 0.03
                            },
                            max_area_m2: None,
                            thermal: Some(thermal)
                        },
                        thermal
                    }]
                )
                .unwrap()
                .1
                .is_some()
        );
        let before = (
            volume.simulation_tick,
            volume.removed_m3(),
            ledger.earned,
            volume.net_dirty.clone(),
            volume.regrowth_dirty_fields.clone(),
        );
        let source = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        invalidate_depth_meshes(&source, &mut state, &volume.render_dirty);
        assert!(state.dirty_fields.contains(&h));
        cancel_stale_prefetch_swap(&mut world.commands(), &mut state, &grid, eye);
        world.flush();
        assert!(world.get_entity(staged).is_err());
        assert_eq!(world.get::<Visibility>(old), Some(&Visibility::Inherited));
        assert_eq!(state.fields[&h].entity, old);
        assert!(
            state.field_swap.is_none()
                && state.prefetch_swap.is_none()
                && state.patches.len() <= MAX_FINE_PATCHES
                && state.dirty_fields.contains(&h)
        );
        let after = (
            volume.simulation_tick,
            volume.removed_m3(),
            ledger.earned,
            volume.net_dirty.clone(),
            volume.regrowth_dirty_fields.clone(),
        );
        assert_eq!(before, after);
    }
    #[test]
    fn moving_ground_support_reserves_real_wheel_patches_under_hard_cap() {
        use crate::balancing::{Balancing, strata::WorldSeed};
        use crate::game::home_base::HomeBase;
        use crate::session::types::{PlayerId, VehicleId};
        use crate::vehicles::fleet::{Driver, Vehicle, VehicleKind};
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = super::super::volume_round::VolumeRound::new(profile, &grid, &home).unwrap();
        // Actual rear E109 tire positions from the failing coarse unowned
        // frame 184. Reconstruct the wheel rectangle without fake terrain.
        let rear_r =
            DVec3::new(0.02749499166999446, 0.5342557804974368, 0.8448756041205957) * grid.radius();
        let rear_l = DVec3::new(0.026499681999542484, 0.5336082873421572, 0.8453164866094196)
            * grid.radius();
        let rear = (rear_r + rear_l) * 0.5;
        let right = (rear_r - rear_l).normalize();
        let up = rear.normalize();
        let forward = up.cross(right).normalize();
        let pos = (rear + forward * 1.55).normalize() * grid.radius();
        let id = VehicleId(0);
        let v = Vehicle {
            id,
            kind: VehicleKind::Unimog,
            pos,
            last_pos: pos - forward * 0.1,
            forward,
            speed: 5.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: Some(Driver::Player(PlayerId::HOST)),
            intent: Default::default(),
            energy: 20.,
            working: true,
            flying: false,
        };
        let eye = pos + up * 2.;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let support = ground_contact_targets(&grid, &volume, eye, Some(&fleet), None);
        let wanted = support.keys;
        assert!(wanted.len() <= MAX_CONTACT_PATCHES);
        for rear in [rear_r, rear_l] {
            let k = owner_patch(&grid, rear.normalize()).unwrap();
            assert!(
                wanted.contains(&k),
                "actual tire patch {k:?} must have exact support priority"
            );
        }
        let selected = target_patches_guarded(
            &grid,
            &volume.excavation,
            eye,
            &BTreeMap::new(),
            None,
            &wanted,
        );
        assert!(
            wanted
                .iter()
                .all(|k| selected.get(&k.hex).is_some_and(|set| set.contains(k)))
        );
        assert!(selected.values().map(BTreeSet::len).sum::<usize>() <= MAX_FINE_PATCHES);
        fleet.all.get_mut(&id).unwrap().flying = true;
        assert!(
            ground_contact_targets(&grid, &volume, eye, Some(&fleet), None)
                .keys
                .is_empty()
        );
        let mut state = VolumeViewState::default();
        let keys = (0..MAX_FINE_PATCHES)
            .map(|i| PatchKey {
                hex: HexId(1),
                x: i as i16,
                y: 0,
            })
            .collect::<BTreeSet<_>>();
        for k in &keys {
            state.patches.insert(*k, Entity::PLACEHOLDER);
        }
        state.fields.insert(
            HexId(1),
            FieldVisual {
                entity: Entity::PLACEHOLDER,
                detail: true,
                owned: keys,
                coarse: CoarsePlan::default(),
                complete: false,
            },
        );
        assert!(!field_target_fits(
            &state,
            HexId(0),
            &BTreeSet::from([PatchKey {
                hex: HexId(0),
                x: 34,
                y: 12
            }])
        ));
        assert!(field_target_fits(&state, HexId(1), &BTreeSet::new()));
    }
    #[test]
    fn actual_rear_contact_refresh_publishes_zero_depth_during_secondary_hidden_swap() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        // Actual worst rear tire probe (769cc64 frame131) and the other
        // rear tire from the same real moving host. These are chart0 keys.
        let dirs = [
            DVec3::new(0.027552885156395826, 0.534052098639744, 0.8450024819241915),
            DVec3::new(0.026516661976941063, 0.5337820904620652, 0.8452062153933491),
        ]
        .map(DVec3::normalize);
        let keys = dirs.map(|d| owner_patch(&grid, d).unwrap());
        assert_eq!(
            keys,
            [
                PatchKey {
                    hex: HexId(0),
                    x: 34,
                    y: 12
                },
                PatchKey {
                    hex: HexId(0),
                    x: 33,
                    y: 12
                }
            ]
        );
        let h = HexId(0);
        let empty = BTreeSet::new();
        let (old_coarse, old_data) = {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            assert!(dirs.iter().all(|d| source.at(*d).unwrap().total_mm == 60));
            let coarse = freeze_coarse_interfaces(
                &source,
                h,
                &empty,
                coarse_refinements(&source, h, &empty),
            )
            .unwrap();
            let data = partitioned_field_mesh_with_plan(&source, h, &empty, &coarse).unwrap();
            (coarse, data)
        };
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let material = Handle::<VolumeMaterial>::default();
        let origin = WorldOrigin(DVec3::ZERO);
        let old = spawn_mesh(
            &mut world.commands(),
            &mut meshes,
            &material,
            old_data,
            &origin,
            "old actual field0".into(),
            false,
        );
        world.flush();
        world.entity_mut(old).insert(VolumeFieldVisible {
            hex: h,
            complete: false,
        });
        let probe_mesh = |world: &World, meshes: &Assets<Mesh>, e: Entity| {
            let mesh = meshes
                .get(&world.get::<Mesh3d>(e).unwrap().0)
                .unwrap()
                .clone();
            let anchor = world.get::<AbsolutePosition>(e).unwrap().0;
            ProbeMesh::new(RenderedMesh {
                anchor,
                mesh,
                stats: MeshStats::default(),
            })
        };
        let eye = dirs[0] * (grid.radius() + 5.);
        let before = dirs
            .map(|d| probe_mesh(&world, &meshes, old).first_hit(d * (grid.radius() + 5.), -d, 10.));
        assert!(
            before.iter().all(|d| (*d - 5.).abs() < 0.004),
            "actual old snow shell: {before:?}"
        );
        let secondary = PatchKey {
            hex: HexId(12),
            x: -5,
            y: -34,
        };
        let hidden = world
            .spawn((
                VolumeFieldVisible {
                    hex: secondary.hex,
                    complete: false,
                },
                Visibility::Hidden,
            ))
            .id();
        let mut state = VolumeViewState::default();
        state.frame = 131;
        state.fields.insert(
            h,
            FieldVisual {
                entity: old,
                detail: true,
                owned: empty.clone(),
                coarse: old_coarse,
                complete: false,
            },
        );
        state.primary_contact_targets = keys.into_iter().collect();
        state.primary_current_targets = state.primary_contact_targets.clone();
        state.contact_targets = keys.into_iter().chain([secondary]).collect();
        state.field_swap = Some(FieldSwap {
            hex: secondary.hex,
            target_detail: true,
            target: BTreeSet::from([secondary]),
            coarse: CoarsePlan::default(),
            complete: false,
            background: hidden,
            pending: VecDeque::from([secondary]),
            new_patches: BTreeMap::new(),
            ready_at: None,
        });
        // Real E97 heat over the two logged tire contacts, not an amended
        // vehicle or synthetic mesh. Ledger/volume result is authoritative.
        let heat = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        let center = (dirs[0] + dirs[1]).normalize();
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center,
                    radius_m: 3.0,
                },
                max_area_m2: None,
                thermal: Some(heat),
            },
            thermal: heat,
        };
        let (_, receipt) = volume
            .process(&grid, &values, &mut Ledger::default(), &[hit])
            .unwrap();
        assert!(receipt.is_some());
        let source = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        assert!(dirs.iter().all(|d| source.at(*d).unwrap().total_mm == 0));
        state.dirty_fields.insert(h);
        // Both actual host patches are wanted, but an unrelated *secondary*
        // helper owns hidden staged work. Production policy may abort only it.
        assert!(unrelated_swap_blocks_contact(&state));
        // The independent same-mask case need not even cancel helper work:
        // its hidden swap remains staged while primary field0 refreshes.
        assert!(world.get_entity(hidden).is_ok());
        assert!(world.get_entity(old).is_ok());
        assert_eq!(primary_coarse_refresh_field(&source, &state, eye), Some(h));
        let (data, coarse, rebuild) = prepare_contact_coarse_refresh(&source, &state, h).unwrap();
        assert!(rebuild.is_empty());
        let new = spawn_mesh(
            &mut world.commands(),
            &mut meshes,
            &material,
            data,
            &origin,
            "new current field0".into(),
            true,
        );
        world.flush();
        world.entity_mut(new).insert(VolumeFieldVisible {
            hex: h,
            complete: false,
        });
        assert_eq!(
            *world.get::<Visibility>(old).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(*world.get::<Visibility>(new).unwrap(), Visibility::Hidden);
        let refreshed = dirs
            .map(|d| probe_mesh(&world, &meshes, new).first_hit(d * (grid.radius() + 5.), -d, 10.));
        let physical = dirs.map(|d| grid.radius() + 5. - volume.outer_radius(&grid, d).unwrap());
        for i in 0..2 {
            assert!(
                (refreshed[i] - physical[i]).abs() < 0.004,
                "current ground contact {i}: old={} new={} physical={}",
                before[i],
                refreshed[i],
                physical[i]
            );
            assert!(refreshed[i] - before[i] > 0.055);
        }
        let refresh = FieldSwap {
            hex: h,
            target_detail: true,
            target: empty,
            coarse,
            complete: false,
            background: new,
            pending: VecDeque::new(),
            new_patches: BTreeMap::new(),
            ready_at: Some(state.frame + STAGE_FRAMES),
        };
        state.contact_coarse_swap = Some(refresh);
        state.frame += STAGE_FRAMES;
        let ready = state
            .contact_coarse_swap
            .as_ref()
            .and_then(|s| s.ready_at)
            .unwrap();
        assert!(ready <= state.frame);
        let swap = state.contact_coarse_swap.take().unwrap();
        commit_field_swap(&mut world.commands(), &mut state, &grid, swap);
        world.flush();
        assert!(world.get_entity(old).is_err());
        assert_eq!(
            *world.get::<Visibility>(new).unwrap(),
            Visibility::Inherited
        );
        assert_eq!(state.fields[&h].entity, new);
        assert!(state.fields[&h].owned.is_empty());
        assert_eq!(state.field_swap.as_ref().unwrap().hex, secondary.hex);
        assert_eq!(
            *world.get::<Visibility>(hidden).unwrap(),
            Visibility::Hidden
        );
        let mut q = world.query::<(&VolumeFieldVisible, &Visibility)>();
        assert_eq!(
            q.iter(&world)
                .filter(|(f, v)| f.hex == h && **v != Visibility::Hidden)
                .count(),
            1
        );
        eprintln!(
            "E109 actual rear stale-coarse publication before={before:?} refreshed={refreshed:?} physical={physical:?} no duplicate ownership actual_m3={}",
            volume.removed_m3()
        );
    }
    #[test]
    fn actual_moving_rear_support_sweep_refreshes_new_dirty_patch_before_crossing() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let h = HexId(0);
        let dt = 0.23;
        let speed = 6.43;
        let travel = speed * dt;
        // Actual dfd7769 native rear probes, now in y12/y11. Translate along
        // the observed chart-y advance for 0.23s at the measured 6.43m/s.
        let end = [
            DVec3::new(0.027667290795478746, 0.5340801829479217, 0.8449809933971018),
            DVec3::new(0.026509384069924577, 0.5335830985583818, 0.8453320823729983),
        ]
        .map(DVec3::normalize);
        let ends = end.map(|d| grid.to_local(h, d));
        let starts = ends.map(|p| p + DVec2::Y * travel);
        let at = |wheel: usize, m: f64| grid.from_local(h, starts[wheel] - DVec2::Y * m);
        let end_keys = end.map(|d| owner_patch(&grid, d).unwrap());
        assert_eq!(
            end_keys,
            [
                PatchKey {
                    hex: h,
                    x: 34,
                    y: 12
                },
                PatchKey {
                    hex: h,
                    x: 33,
                    y: 11
                }
            ]
        );
        let start_keys = [
            owner_patch(&grid, at(0, 0.)).unwrap(),
            owner_patch(&grid, at(1, 0.)).unwrap(),
        ];
        assert_ne!(start_keys, end_keys);
        let mut envelope = BTreeMap::new();
        for wheel in 0..2 {
            let start = at(wheel, 0.);
            let forward = (at(wheel, travel) - start).normalize();
            let forward = crate::vehicles::fleet::tangent(forward, start);
            contact_patch_samples(
                &grid,
                start * grid.radius(),
                forward,
                forward.cross(start),
                &[[0., 0.]],
                speed * 0.75,
                &mut envelope,
            );
        }
        assert!(
            end_keys.iter().all(|k| envelope.contains_key(k)),
            "swept support must include actual upcoming patches"
        );
        let envelope = envelope.into_iter().collect::<Vec<_>>();
        let mut envelope = envelope;
        envelope.sort_by_key(|(k, r)| (*r, *k));
        let primary = envelope
            .iter()
            .take(16)
            .map(|(k, _)| *k)
            .collect::<BTreeSet<_>>();
        assert!(end_keys.iter().all(|k| primary.contains(k)));
        let empty = BTreeSet::new();
        let (old_coarse, old_mesh) = {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            let coarse = freeze_coarse_interfaces(
                &source,
                h,
                &empty,
                coarse_refinements(&source, h, &empty),
            )
            .unwrap();
            let mesh = partitioned_field_mesh_with_plan(&source, h, &empty, &coarse).unwrap();
            (coarse, mesh)
        };
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let material = Handle::<VolumeMaterial>::default();
        let origin = WorldOrigin(DVec3::ZERO);
        let old = spawn_mesh(
            &mut world.commands(),
            &mut meshes,
            &material,
            old_mesh,
            &origin,
            "old actual field0".into(),
            false,
        );
        world.flush();
        world.entity_mut(old).insert(VolumeFieldVisible {
            hex: h,
            complete: false,
        });
        let mut state = VolumeViewState::default();
        state.frame = 100;
        state.fields.insert(
            h,
            FieldVisual {
                entity: old,
                detail: true,
                owned: empty.clone(),
                coarse: old_coarse,
                complete: false,
            },
        );
        state.primary_contact_targets = primary.clone();
        state.primary_current_targets = start_keys.into_iter().collect();
        state.contact_targets = primary.iter().copied().collect();
        let sec = PatchKey {
            hex: HexId(12),
            x: -5,
            y: -34,
        };
        let hidden = world
            .spawn((
                VolumeFieldVisible {
                    hex: sec.hex,
                    complete: false,
                },
                Visibility::Hidden,
            ))
            .id();
        state.field_swap = Some(FieldSwap {
            hex: sec.hex,
            target_detail: true,
            target: BTreeSet::from([sec]),
            coarse: CoarsePlan::default(),
            complete: false,
            background: hidden,
            pending: VecDeque::from([sec]),
            new_patches: BTreeMap::new(),
            ready_at: None,
        });
        let hot = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        let mut ledger = Ledger::default();
        let lane = |from: f64, to: f64| {
            (0..2)
                .map(|i| VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Lane {
                            from: at(i, from),
                            to: at(i, to),
                            width_m: 1.0,
                        },
                        max_area_m2: None,
                        thermal: Some(hot),
                    },
                    thermal: hot,
                })
                .collect::<Vec<_>>()
        };
        // The front working tool has already cleared the support lane ahead
        // by 0.9m. The upcoming rear endpoint still has its genuine 60mm.
        volume
            .process(&grid, &values, &mut ledger, &lane(-0.4, 0.9))
            .unwrap();
        let publish_ready = |world: &mut World, state: &mut VolumeViewState, grid: &PlanetGrid| {
            let swap = state.contact_coarse_swap.take().unwrap();
            assert!(swap.ready_at.is_some_and(|t| t <= state.frame));
            commit_field_swap(&mut world.commands(), state, grid, swap);
            world.flush();
        };
        let stage_current = |volume: &VolumeRound,
                             world: &mut World,
                             meshes: &mut Assets<Mesh>,
                             state: &mut VolumeViewState| {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            assert_eq!(
                primary_coarse_refresh_field(&source, state, at(0, 0.) * (grid.radius() + 2.)),
                Some(h)
            );
            let (data, coarse, rebuild) =
                prepare_contact_coarse_refresh(&source, state, h).unwrap();
            assert!(rebuild.is_empty());
            let entity = spawn_mesh(
                &mut world.commands(),
                meshes,
                &material,
                data,
                &origin,
                "actual staged contact field".into(),
                true,
            );
            world.flush();
            world.entity_mut(entity).insert(VolumeFieldVisible {
                hex: h,
                complete: false,
            });
            state.contact_coarse_swap = Some(FieldSwap {
                hex: h,
                target_detail: true,
                target: empty.clone(),
                coarse,
                complete: false,
                background: entity,
                pending: VecDeque::new(),
                new_patches: BTreeMap::new(),
                ready_at: Some(state.frame + STAGE_FRAMES),
            });
        };
        stage_current(&volume, &mut world, &mut meshes, &mut state);
        state.frame += STAGE_FRAMES;
        publish_ready(&mut world, &mut state, &grid);
        let start_frame = state.frame;
        let old_revisions = state.fields[&h].coarse.contact_stamps.clone();
        {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            assert!(end.iter().all(|d| source.at(*d).unwrap().total_mm == 60));
            assert!(pending_contact_stamps(&source, &state, h).is_empty());
        }
        let mut max_error = 0.0f64;
        let mut probes = 0;
        let mut active_probe: Option<(Entity, ProbeMesh)> = None;
        // New actual lane becomes available ahead of moving rear contacts.
        // Frames 0..4 retain the existing safe old lane; frame5 atomically
        // publishes latest actual background before crossing the new patch.
        for step in 0..=14u64 {
            state.frame = start_frame + step;
            if step == 2 {
                volume
                    .process(&grid, &values, &mut ledger, &lane(0.5, travel + 0.4))
                    .unwrap();
                let source = ExcavationSource {
                    grid: &grid,
                    relief: &volume.relief,
                    strata: &volume.strata,
                    excavation: &volume.excavation,
                };
                assert!(end.iter().all(|d| source.at(*d).unwrap().total_mm == 0));
                assert!(
                    end_keys
                        .iter()
                        .any(|k| source.contact_depth_stamp(*k) != old_revisions.get(k).copied())
                );
                assert!(
                    pending_contact_stamps(&source, &state, h)
                        .keys()
                        .any(|k| end_keys.contains(k)),
                    "new dirty lookahead triggers immediately, not after 30-frame cooldown"
                );
                stage_current(&volume, &mut world, &mut meshes, &mut state);
            }
            if step == 5 {
                publish_ready(&mut world, &mut state, &grid);
            }
            let m = (speed * step as f64 / 60.).min(travel);
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            let e = state.fields[&h].entity;
            assert_eq!(*world.get::<Visibility>(e).unwrap(), Visibility::Inherited);
            if active_probe.as_ref().is_none_or(|(owner, _)| *owner != e) {
                let mesh = meshes
                    .get(&world.get::<Mesh3d>(e).unwrap().0)
                    .unwrap()
                    .clone();
                let anchor = world.get::<AbsolutePosition>(e).unwrap().0;
                active_probe = Some((
                    e,
                    ProbeMesh::new(RenderedMesh {
                        anchor,
                        mesh,
                        stats: MeshStats::default(),
                    }),
                ));
            }
            let probe = &active_probe.as_ref().unwrap().1;
            for i in 0..2 {
                let d = at(i, m);
                assert_eq!(
                    source.at(d).unwrap().total_mm,
                    0,
                    "actual cleared support frame{step} wheel{i}"
                );
                let actual = grid.radius() + 5. - volume.outer_radius(&grid, d).unwrap();
                let rendered = probe.first_hit(d * (grid.radius() + 5.), -d, 10.);
                let error = (actual - rendered).abs();
                max_error = max_error.max(error);
                probes += 1;
                assert!(
                    error < 0.004,
                    "no stale60mm or missing ground at frame{step} wheel{i}: mesh={rendered} actual={actual}"
                );
            }
            assert_eq!(state.field_swap.as_ref().unwrap().hex, sec.hex);
            assert_eq!(
                *world.get::<Visibility>(hidden).unwrap(),
                Visibility::Hidden
            );
        }
        {
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            assert!(pending_contact_stamps(&source, &state, h).is_empty());
            state.dirty_fields.insert(h);
            assert!(
                primary_coarse_refresh_field(&source, &state, at(0, travel) * grid.radius())
                    .is_none(),
                "unchanged removal geometry never blindly refreshes"
            );
        }
        state.field_swap = None;
        state.primary_current_targets = end_keys.into_iter().collect();
        state.wanted.insert(h, primary);
        assert!(
            primary_ownership_urgent(&state),
            "continuous secondary dirty work may not consume the next primary field ownership turn"
        );
        assert!(state.patches.len() <= MAX_FINE_PATCHES);
        let mut q = world.query::<(&VolumeFieldVisible, &Visibility)>();
        assert_eq!(
            q.iter(&world)
                .filter(|(f, v)| f.hex == h && **v != Visibility::Hidden)
                .count(),
            1
        );
        eprintln!(
            "E109 actual moving rear contact {speed:.2}m/s {dt:.2}s travel={travel:.4}m frames=15 probes={probes} max_gap_error_m={max_error:.9} actual_m3={}",
            volume.removed_m3()
        );
    }
    #[test]
    fn wall_slices_follow_remaining_material_interfaces() {
        let c = col(&[(2, 400), (5, 100), (1, 50), (0, 20)], true);
        let w = wall_segments(&c, 430);
        assert_eq!(
            w.iter()
                .map(|s| (s.material, s.lower_mm, s.upper_mm))
                .collect::<Vec<_>>(),
            vec![(5, 430, 500), (1, 500, 550), (0, 550, 570)]
        );
        assert_eq!(
            w.iter().map(|s| s.upper_mm - s.lower_mm).sum::<u32>(),
            570 - 430
        );
        assert!(wall_segments(&c, 570).is_empty());
        assert!(wall_segments(&c, 1000).is_empty());
    }
    struct Flat {
        grid: PlanetGrid,
        hex: HexId,
    }
    impl MeshSource for Flat {
        fn grid(&self) -> &PlanetGrid {
            &self.grid
        }
        fn bed(&self, dir: DVec3) -> (f64, DVec3) {
            (self.grid.radius(), dir)
        }
        fn at(&self, dir: DVec3) -> Result<VisualColumn, String> {
            let hex = self.grid.hex_at(dir);
            let xy = (self.grid.to_local(hex, dir) / CELL_M).floor();
            self.cell_at(hex, xy.x as i32, xy.y as i32)
        }
        fn cell_at(&self, hex: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
            if hex == self.hex && x == 30 && y == 30 {
                Ok(col(&[(1, 10)], true))
            } else {
                Ok(col(&[(1, 40), (0, 20)], false))
            }
        }
    }
    #[test]
    fn dense_exact_ground_cache_preserves_real_mesh_and_materials() {
        use crate::{
            balancing::{Balancing, strata::WorldSeed},
            game::home_base::HomeBase,
        };
        use bevy::mesh::VertexAttributeValues;
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let relief = ReliefWorld::new(&profile, &grid, &home).unwrap();
        let strata = StrataWorld::new(&profile).unwrap();
        let mut excavation = ExcavationWorld::new(profile.abschluss_prozent).unwrap();
        // Test a real non-flat natural field, not the spherical starter cap.
        let hex = grid
            .ids()
            .find(|&h| grid.center(h).distance(home.anchor) * grid.radius() > 300.0)
            .unwrap();
        let key = PatchKey { hex, x: 0, y: 0 };
        let baseline = strata.baseline(&grid, &relief);
        let mut mask = [0u64; PATCH_CELLS];
        for row in &mut mask[25..40] {
            *row = ((1u64 << 15) - 1) << 25;
        }
        excavation
            .depth_mut()
            .edit_mask(key, &mask, &baseline, |_, _, _| DepthCell::FINISHED)
            .unwrap();
        let source = ExcavationSource {
            grid: &grid,
            relief: &relief,
            strata: &strata,
            excavation: &excavation,
        };
        let owned = BTreeSet::from([key]);
        let start = Instant::now();
        let reference = exact_patch_mesh_impl(&source, key, &owned, false).unwrap();
        let reference_ms = start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let fast = exact_patch_mesh_impl(&source, key, &owned, true).unwrap();
        let fast_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(fast.anchor, reference.anchor);
        assert_eq!(fast.stats.top_triangles, reference.stats.top_triangles);
        assert_eq!(fast.stats.wall_triangles, reference.stats.wall_triangles);
        assert_eq!(fast.stats.skirt_triangles, reference.stats.skirt_triangles);
        // A 15x15 fully cleared square has exactly one one-cell shoulder
        // ring (17x17 minus 15x15). The untouched ring columns are high,
        // and only those top quads become 4-triangle fans. No extra plane
        // inside the clear square, no changes to owners or skirt topology.
        for y in 24..41 {
            for x in 24..41 {
                let c = source.cell_at(hex, x, y).unwrap();
                if (25..40).contains(&x) && (25..40).contains(&y) {
                    assert_eq!(c.total_mm, 0);
                } else {
                    assert!(c.total_mm > 0 && !c.edited);
                }
            }
        }
        let added = if e227_enabled() {
            2 * (17 * 17 - 15 * 15)
        } else {
            0
        };
        assert_eq!(fast.stats.top_triangles, 2 * 64 * 64 + added);
        assert!(fast.stats.wall_triangles > 0);
        assert!(
            fast.mesh
                .indices()
                .unwrap()
                .iter()
                .eq(reference.mesh.indices().unwrap().iter())
        );
        // Every radial vertex, including real layer walls and stitches, and
        // every encoded material/depth/border channel must be bit-identical.
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_COLOR,
            Mesh::ATTRIBUTE_UV_0,
            Mesh::ATTRIBUTE_UV_1,
        ] {
            let a = fast.mesh.attribute(attribute).unwrap();
            let b = reference.mesh.attribute(attribute).unwrap();
            match (a, b) {
                (VertexAttributeValues::Float32x2(a), VertexAttributeValues::Float32x2(b)) => {
                    assert_eq!(a, b)
                }
                (VertexAttributeValues::Float32x3(a), VertexAttributeValues::Float32x3(b)) => {
                    assert_eq!(a, b)
                }
                (VertexAttributeValues::Float32x4(a), VertexAttributeValues::Float32x4(b)) => {
                    assert_eq!(a, b)
                }
                _ => panic!("unexpected vertex channel"),
            }
        }
        let normals = |m: &RenderedMesh| match m.mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap() {
            VertexAttributeValues::Float32x3(n) => n.clone(),
            _ => panic!("normals"),
        };
        let max_normal_delta = normals(&fast)
            .into_iter()
            .zip(normals(&reference))
            .map(|(a, b)| Vec3::from_array(a).distance(Vec3::from_array(b)))
            .fold(0.0f32, f32::max);
        // Same 0.25m derivative scale, only the direction frame differs.
        assert!(max_normal_delta < 0.01, "normal delta {max_normal_delta}");
        // A 30m radial flight is beyond the former raw 24m cutoff. It
        // must retain actual changed geometry under its projected footprint.
        let eye = patch_centre(&grid, key).normalize() * (grid.radius() + 30.0);
        assert!(patch_centre(&grid, key).distance(eye) > FINE_PATCH_ENTER);
        let wanted = target_patches(&grid, &excavation, eye, &BTreeMap::new(), None);
        assert!(wanted.get(&hex).is_some_and(|keys| keys.contains(&key)));
        assert!(wanted.values().map(BTreeSet::len).sum::<usize>() <= MAX_FINE_PATCHES);
        // Beyond the exact set, a real cut must produce *both* retained ice
        // and bare ground INSIDE its parent patch, never a solid square.
        let coarse = partitioned_field_mesh(&source, hex, &BTreeSet::new()).unwrap();
        let pos = match coarse.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(v) => v,
            _ => panic!(),
        };
        let uv = match coarse.mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap() {
            VertexAttributeValues::Float32x2(v) => v,
            _ => panic!(),
        };
        let mut inside_materials = BTreeSet::new();
        for (p, uv) in pos.iter().zip(uv) {
            let xy = grid.to_local(hex, DVec3::from_array(p.map(f64::from)) + coarse.anchor);
            if xy.x > 0.02 && xy.y > 0.02 && xy.x < PATCH_M - 0.02 && xy.y < PATCH_M - 0.02 {
                inside_materials.insert((uv[0].round() as u32 & 15) as u8);
            }
        }
        assert!(inside_materials.contains(&BED_MATERIAL));
        assert!(inside_materials.iter().any(|&m| m != BED_MATERIAL));
        eprintln!(
            "E99 exact R{} seed42 hex={} vertices={} wall_triangles={} reference_ms={reference_ms:.3} cached_ms={fast_ms:.3} max_normal_delta={max_normal_delta:.7}",
            grid.radius(),
            hex.0,
            fast.stats.vertices,
            fast.stats.wall_triangles
        );
    }
    /// Triangle probes use the *actual* emitted f32 vertex buffer and mesh
    /// anchor. Respect front-face winding like Bevy's normal opaque pipeline;
    /// alpha/sky/background cannot make a missing triangle pass this test.
    struct ProbeMesh {
        lo: DVec3,
        hi: DVec3,
        tris: Vec<[DVec3; 3]>,
        uv: Vec<[f32; 2]>,
    }
    impl ProbeMesh {
        fn new(data: RenderedMesh) -> Self {
            use bevy::mesh::VertexAttributeValues;
            let vertices = match data.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
                VertexAttributeValues::Float32x3(p) => p
                    .iter()
                    .map(|p| DVec3::from_array(p.map(f64::from)) + data.anchor)
                    .collect::<Vec<_>>(),
                _ => panic!("positions"),
            };
            let lo = vertices
                .iter()
                .copied()
                .fold(DVec3::splat(f64::INFINITY), DVec3::min);
            let hi = vertices
                .iter()
                .copied()
                .fold(DVec3::splat(f64::NEG_INFINITY), DVec3::max);
            let ids = data.mesh.indices().unwrap().iter().collect::<Vec<_>>();
            let tris = ids
                .chunks_exact(3)
                .map(|t| [vertices[t[0]], vertices[t[1]], vertices[t[2]]])
                .collect();
            let VertexAttributeValues::Float32x2(uv) =
                data.mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap()
            else {
                panic!("uv")
            };
            let uv = ids.chunks_exact(3).map(|t| uv[t[0]]).collect();
            Self { lo, hi, tris, uv }
        }
        fn first_hit(&self, eye: DVec3, ray: DVec3, limit: f64) -> f64 {
            self.hit(eye, ray, limit, true)
        }
        fn hit(&self, eye: DVec3, ray: DVec3, limit: f64, front_only: bool) -> f64 {
            self.hit_index(eye, ray, limit, front_only).0
        }
        fn hit_index(
            &self,
            eye: DVec3,
            ray: DVec3,
            limit: f64,
            front_only: bool,
        ) -> (f64, Option<usize>) {
            let mut first = 0.0f64;
            let mut last = limit;
            for i in 0..3 {
                if ray[i].abs() < 1e-12 {
                    if eye[i] < self.lo[i] - 1e-4 || eye[i] > self.hi[i] + 1e-4 {
                        return (f64::INFINITY, None);
                    }
                } else {
                    let a = (self.lo[i] - 1e-4 - eye[i]) / ray[i];
                    let b = (self.hi[i] + 1e-4 - eye[i]) / ray[i];
                    first = first.max(a.min(b));
                    last = last.min(a.max(b));
                }
            }
            if first > last {
                return (f64::INFINITY, None);
            }
            let mut best = f64::INFINITY;
            let mut index = None;
            for (i, &[a, b, c]) in self.tris.iter().enumerate() {
                let e = b - a;
                let f = c - a;
                let p = ray.cross(f);
                let det = e.dot(p);
                if det.abs() <= 1e-12 || (front_only && det < 0.) {
                    continue;
                } // actual assertion remains front-facing only
                let d = eye - a;
                let u = d.dot(p) / det;
                if !(-1e-8..=1.0 + 1e-8).contains(&u) {
                    continue;
                }
                let q = d.cross(e);
                let v = ray.dot(q) / det;
                if v < -1e-8 || u + v > 1.0 + 1e-8 {
                    continue;
                }
                let t = f.dot(q) / det;
                if t > 1e-5 && t < limit {
                    if t < best {
                        best = t;
                        index = Some(i);
                    }
                }
            }
            (best, index)
        }
    }
    #[test]
    fn e227_basin_actual_published_rim_lod_refines_visible_native_contour() {
        use super::super::{
            excavation::{VolumeHit, melt_cell},
            volume_round::VolumeRound,
        };
        use crate::{
            balancing::{
                Balancing,
                strata::{GeneratorVersion, ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        // Recreate the genuine R2 Seed42 V1 72574f4 basin geometry. A future
        // new-shell default may not silently change this comparison fixture.
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut wallet = Ledger::default();
        let center =
            DVec3::new(0.20172624326661615, 0.859455942222168, 0.4697254582801995).normalize();
        let roots = [
            DVec3::new(402.39000552662384, 1723.3990306578335, 939.6234793595262).normalize(),
            DVec3::new(405.9529280500445, 1720.5526031103816, 942.6271052646626).normalize(),
        ];
        let eye = DVec3::new(406.5282912672072, 1735.1696633463912, 949.1879147402093);
        let radius = 7.245405;
        let mut hit = |v: &mut VolumeRound, r: f64, energy_uj: u64| {
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj,
            };
            let (_, receipt) = v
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
                                radius_m: r,
                            },
                            max_area_m2: None,
                            thermal: Some(thermal),
                        },
                    }],
                )
                .unwrap();
            assert!(receipt.is_some());
        };
        // Same confirmed broad E97 steps as prepare_basin() from the native
        // log: 10.245m, 8.845m, 7.395m discs, dose found from actual two
        // root columns and original archived canopy target. The optional
        // later smaller cap shots are inside the final fully-cleared disc.
        for (r, goal) in [
            (radius + 3., 7125u32),
            (radius + 1.6, 6325),
            (radius + 0.15, 5675),
        ] {
            let baseline = v.strata.baseline(&grid, &v.relief);
            let mut energy = u64::MAX;
            for d in roots {
                let c = v.excavation.sample_at(&grid, &baseline, d).unwrap();
                if c.baseline.remaining_mm(c.cell) <= goal {
                    energy = 0;
                    break;
                }
                let area = v
                    .excavation
                    .field(c.key.hex)
                    .map_or(CELL_M.powi(2), |f| f.reference_cell_area_m2);
                let rules = v.rules.for_cell_area(area).unwrap();
                let needed = |e| {
                    c.baseline.remaining_mm(
                        melt_cell(&c.baseline, c.cell, ToolFamily::Plasma, e, &rules)
                            .unwrap()
                            .next,
                    ) <= goal
                };
                let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
                assert!(needed(hi));
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if needed(mid) {
                        hi = mid;
                    } else {
                        lo = mid + 1;
                    }
                }
                energy = energy
                    .min((lo as f64 / area * std::f64::consts::PI * r * r * 0.80).ceil() as u64);
            }
            if energy > 0 {
                hit(&mut v, r, energy);
            }
        }
        hit(&mut v, radius, 267171544945);
        assert!(
            roots
                .into_iter()
                .all(|d| v.sample(&grid, d).unwrap().remaining_m == 0.)
        );
        let stamp = (v.removed_m3(), wallet.earned, v.net_dirty.clone());
        let src = ExcavationSource {
            grid: &grid,
            relief: &v.relief,
            strata: &v.strata,
            excavation: &v.excavation,
        };
        let selection = |on| {
            target_patches_guarded_impl(
                &grid,
                &v.excavation,
                eye,
                &BTreeMap::new(),
                Some(&src),
                &[],
                on,
            )
            .values()
            .flat_map(|p| p.iter().copied())
            .collect::<BTreeSet<_>>()
        };
        let old = selection(false);
        let new = selection(true);
        assert!(old.len() <= MAX_FINE_PATCHES && new.len() <= MAX_FINE_PATCHES);
        let fields = v
            .excavation
            .depth()
            .changed_keys()
            .map(|k| k.hex)
            .collect::<BTreeSet<_>>();
        let mut before = BTreeMap::new();
        let mut after = BTreeMap::new();
        for h in fields {
            let mut ctx = FieldContext::new(&src, h);
            ctx.prepare_boundary().unwrap();
            let outline = field_outline(&grid, h);
            let old_plan = coarse_refinements(&src, h, &old);
            before.insert(
                h,
                background_tiles_impl(&mut ctx, &outline, &old, &old_plan, false).unwrap(),
            );
            let plan = coarse_refinements(&src, h, &new);
            let base_count = background_tiles_impl(&mut ctx, &outline, &new, &plan, false)
                .unwrap()
                .len();
            let plan = freeze_coarse_interfaces(&src, h, &new, plan).unwrap();
            assert!(plan.tiles.len() <= base_count + MAX_EXTRA_RIM_LEAVES);
            let data = partitioned_field_mesh_with_plan(&src, h, &new, &plan).unwrap();
            assert!(data.stats.top_triangles > 0 && data.stats.wall_triangles > 0);
            assert!(
                data.stats.macro_max_open_m < 1e-4 && data.stats.macro_overlaps == 0,
                "adaptive ownership left actual openings/overlaps: {:?}, {}",
                data.stats.macro_max_open_m,
                data.stats.macro_overlaps
            );
            after.insert(h, plan.tiles.as_ref().clone());
        }
        let lookups = |tiles: &BTreeMap<HexId, Vec<CoarseTile>>| {
            tiles
                .iter()
                .map(|(&h, t)| {
                    let step = t
                        .iter()
                        .map(|t| t.size)
                        .min()
                        .unwrap_or(MIN_NATURAL_COARSE_CELLS);
                    (h, TileLookup::new(t, step))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let old_lookup = lookups(&before);
        let new_lookup = lookups(&after);
        let leaf_size = |d: DVec3,
                         owners: &BTreeSet<PatchKey>,
                         tiles: &BTreeMap<HexId, Vec<CoarseTile>>,
                         lookup: &BTreeMap<HexId, TileLookup>| {
            let h = grid.hex_at(d);
            let k = owner_patch(&grid, d)?;
            if owners.contains(&k) {
                return Some(1);
            }
            let p = (grid.to_local(h, d) / CELL_M).floor();
            let table = lookup.get(&h)?;
            Some(tiles.get(&h)?[table.at(p.x as i32, p.y as i32)?].size)
        };
        let axis = center.any_orthonormal_vector();
        let normal = center.cross(axis).normalize();
        let mut counts = [0usize; 3];
        let mut summed = [0usize; 2];
        for r in [radius, radius + 1.6, radius + 3.] {
            for i in 0..96 {
                let a = f64::from(i) * std::f64::consts::TAU / 96.;
                let t = axis * a.cos() + normal * a.sin();
                let dir = |r: f64| {
                    (center * (r / grid.radius()).cos() + t * (r / grid.radius()).sin()).normalize()
                };
                let depths = [
                    v.sample(&grid, dir(r - 0.10)).unwrap().remaining_m,
                    v.sample(&grid, dir(r + 0.10)).unwrap().remaining_m,
                ];
                if (depths[0] - depths[1]).abs() < 0.25 {
                    continue;
                }
                let d = dir(r);
                if let (Some(a), Some(b)) = (
                    leaf_size(d, &old, &before, &old_lookup),
                    leaf_size(d, &new, &after, &new_lookup),
                ) {
                    counts[0] += 1;
                    counts[1] += usize::from(a <= 4);
                    counts[2] += usize::from(b <= 4);
                    summed[0] += a as usize;
                    summed[1] += b as usize;
                }
            }
        }
        assert!(counts[0] > 100, "actual ring samples missing");
        if e227_enabled() {
            assert!(
                counts[2] > counts[1] + 12,
                "real <=10cm rim coverage did not materially improve: {counts:?}"
            );
            assert!(
                summed[1] < summed[0] * 9 / 10,
                "real sampled contour still coarse: {summed:?}"
            );
        }
        assert_eq!((v.removed_m3(), wallet.earned, v.net_dirty.clone()), stamp);
        eprintln!(
            "E227 R3 actual native-basin ring probes={}, <=10cm leaves R2={} R3={}, mean reference cells old={:.3} new={:.3}, exact owners {}→{}, unchanged removed_m3={:.6}",
            counts[0],
            counts[1],
            counts[2],
            summed[0] as f64 / counts[0] as f64,
            summed[1] as f64 / counts[0] as f64,
            old.len(),
            new.len(),
            stamp.0
        );
    }

    /// Real immutable source, with the explicit R4 preview forced locally
    /// for tests instead of mutating the process-wide environment.
    struct R4Source<'a>(ExcavationSource<'a>, bool); // explicit R7 natural-shape toggle
    impl MeshSource for R4Source<'_> {
        fn grid(&self) -> &PlanetGrid {
            self.0.grid()
        }
        fn bed(&self, d: DVec3) -> (f64, DVec3) {
            self.0.bed(d)
        }
        fn bed_radius(&self, d: DVec3) -> Option<f64> {
            self.0.bed_radius(d)
        }
        fn at(&self, d: DVec3) -> Result<VisualColumn, String> {
            self.0.at(d)
        }
        fn cell_at(&self, h: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
            self.0.cell_at(h, x, y)
        }
        fn changed_patches(&self, h: HexId) -> BTreeSet<PatchKey> {
            self.0.changed_patches(h)
        }
        fn natural_macro_key(&self, h: HexId, p: DVec2) -> Option<[i64; 3]> {
            self.0.natural_macro_key(h, p)
        }
        fn natural_macro_column(&self, k: [i64; 3]) -> Option<VisualColumn> {
            self.0.natural_macro_column(k)
        }
        fn contact_depth_stamp(&self, k: PatchKey) -> Option<u64> {
            self.0.contact_depth_stamp(k)
        }
        fn continuous_fan(&self) -> bool {
            true
        }
        fn shape_depth_m(&self, d: DVec3, c: &VisualColumn) -> f64 {
            if self.1 {
                self.0.shape_depth_m(d, c)
            } else {
                f64::from(c.total_mm) / 1000.
            }
        }
    }
    struct R9Source<'a>(R4Source<'a>);
    impl MeshSource for R9Source<'_> {
        fn grid(&self) -> &PlanetGrid {
            self.0.grid()
        }
        fn bed(&self, d: DVec3) -> (f64, DVec3) {
            self.0.bed(d)
        }
        fn bed_radius(&self, d: DVec3) -> Option<f64> {
            self.0.bed_radius(d)
        }
        fn at(&self, d: DVec3) -> Result<VisualColumn, String> {
            self.0.at(d)
        }
        fn cell_at(&self, h: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
            self.0.cell_at(h, x, y)
        }
        fn changed_patches(&self, h: HexId) -> BTreeSet<PatchKey> {
            self.0.changed_patches(h)
        }
        fn natural_macro_key(&self, h: HexId, p: DVec2) -> Option<[i64; 3]> {
            self.0.natural_macro_key(h, p)
        }
        fn natural_macro_column(&self, k: [i64; 3]) -> Option<VisualColumn> {
            self.0.natural_macro_column(k)
        }
        fn contact_depth_stamp(&self, k: PatchKey) -> Option<u64> {
            self.0.contact_depth_stamp(k)
        }
        fn continuous_fan(&self) -> bool {
            true
        }
        fn edit_shoulder(&self) -> bool {
            true
        }
        fn shape_depth_m(&self, d: DVec3, c: &VisualColumn) -> f64 {
            self.0.shape_depth_m(d, c)
        }
        fn local_shape_depth_m(&self, d: DVec3, c: &VisualColumn) -> f64 {
            let src = &self.0.0;
            smooth_surface::reconstruct_edited_with(
                src.grid,
                src.relief,
                src.strata,
                src.excavation,
                d,
            )
            .map_or_else(
                || self.shape_depth_m(d, c),
                |p| p.outer_radius_m - p.ground_radius_m,
            )
        }
        fn center_shape_depth_m(
            &self,
            hex: HexId,
            x: i32,
            y: i32,
            dir: DVec3,
            c: &VisualColumn,
        ) -> f64 {
            let src = &self.0.0;
            let base = self.shape_depth_m(dir, c);
            if let Some(delta) = super::super::smooth_edit::center_delta_for_cell(
                src.grid,
                src.relief,
                src.strata,
                src.excavation,
                hex,
                x,
                y,
                dir,
            ) {
                return super::super::smooth_edit::apply_center_delta(base, delta);
            }
            base
        }
    }
    #[test]
    fn e227_r9_actual_partial_ring_local_mesh_and_exact_surface_share_shoulder() {
        use super::super::{
            excavation::{VolumeHit, melt_cell},
            patch::fixture_cell_area,
            surface_query::{DepthSurface, RadialSurface},
            volume_round::VolumeRound,
        };
        use crate::{
            balancing::{
                Balancing,
                strata::{GeneratorVersion, ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let h = HexId(881);
        let key = PatchKey { hex: h, x: 0, y: 0 };
        let centre = DVec2::splat(PATCH_M * 0.5);
        let d = grid.from_local(h, centre);
        let radius = 0.36;
        let col = v
            .excavation
            .sample_at(&grid, &v.strata.baseline(&grid, &v.relief), d)
            .unwrap();
        let initial = col.baseline.total_depth_mm();
        assert!(initial > 1500);
        let area = fixture_cell_area(&grid, h);
        let rules = v.rules.for_cell_area(area).unwrap();
        let target = initial - 800;
        let mut lo = 0u64;
        let mut hi = 1_000_000_000u64;
        while lo < hi {
            let e = lo + (hi - lo) / 2;
            let r = melt_cell(&col.baseline, col.cell, ToolFamily::Plasma, e, &rules).unwrap();
            if col.baseline.remaining_mm(r.next) <= target {
                hi = e;
            } else {
                lo = e + 1;
            }
        }
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: lo * ((std::f64::consts::PI * radius * radius / area).round() as u64),
        };
        let mut ledger = Ledger::default();
        assert!(
            v.process(
                &grid,
                &values,
                &mut ledger,
                &[VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: d,
                            radius_m: radius
                        },
                        max_area_m2: None,
                        thermal: Some(thermal)
                    },
                    thermal
                }]
            )
            .unwrap()
            .1
            .is_some()
        );
        let removed = v.sample(&grid, d).unwrap().removed_m;
        assert!(
            (0.4..1.2).contains(&removed),
            "actual partial E97 ring {removed}m"
        );
        let stamp = (
            v.simulation_tick,
            v.removed_m3(),
            ledger.earned,
            v.net_dirty.clone(),
            v.render_dirty.clone(),
        );
        let source = R9Source(R4Source(
            ExcavationSource {
                grid: &grid,
                relief: &v.relief,
                strata: &v.strata,
                excavation: &v.excavation,
            },
            true,
        ));
        let old = DepthSurface::with_smoothing(&grid, &v, true);
        let new = DepthSurface::with_edit_shoulder(&grid, &v);
        let fine =
            ProbeMesh::new(exact_patch_mesh_owned(&source, key, &BTreeSet::from([key])).unwrap());
        let coarse_data = partitioned_field_mesh(&source, h, &BTreeSet::new()).unwrap();
        assert!(coarse_data.stats.macro_max_open_m < 1e-4 && coarse_data.stats.macro_overlaps == 0);
        let coarse = ProbeMesh::new(coarse_data);
        let mut samples = 0;
        let mut max_fine = 0_f64;
        let mut max_coarse = 0_f64;
        let mut previous = None::<(f64, f64)>;
        let (mut jump_old, mut jump_new) = (0_f64, 0_f64);
        for i in -12..=20 {
            let q = grid.from_local(h, centre + DVec2::X * (radius + i as f64 * 0.01));
            let a = old.outer_radius_m(q).unwrap();
            let b = new.outer_radius_m(q).unwrap();
            let raw = v.sample(&grid, q).unwrap();
            assert!(b <= raw.outer_radius_m + 1e-7 && b > raw.ground_radius_m);
            if let Some((x, y)) = previous {
                jump_old = jump_old.max((x - a).abs());
                jump_new = jump_new.max((y - b).abs());
            }
            previous = Some((a, b));
            if a - b < 0.015 {
                continue;
            }
            let eye = q * (raw.outer_radius_m + 1.);
            let wanted = eye.length() - b;
            max_fine = max_fine.max((fine.first_hit(eye, -q, wanted + 1.) - wanted).abs());
            max_coarse = max_coarse.max((coarse.first_hit(eye, -q, wanted + 1.) - wanted).abs());
            samples += 1;
        }
        assert!(
            samples >= 4 && jump_new < jump_old * 0.8,
            "actual shoulder must reduce real ring jump {jump_old:.5}→{jump_new:.5}m, {samples} changed rays"
        );
        assert!(
            max_fine < 0.004 && max_coarse < 0.004,
            "same actual R9 ray tolerance as prior R4: fine {max_fine} coarse {max_coarse}m"
        );
        assert_eq!(
            (
                v.simulation_tick,
                v.removed_m3(),
                ledger.earned,
                v.net_dirty.clone(),
                v.render_dirty.clone()
            ),
            stamp
        );
        eprintln!(
            "E227-R9 actual partial ring {removed:.3}m, {samples} actual changed mesh/physics rays, fine {max_fine:.6} coarse {max_coarse:.6}m; neighbour jump {jump_old:.4}→{jump_new:.4}m; mass unchanged"
        );
    }
    #[test]
    fn e227_r4_actual_deep_rim_zero_corner_matches_shared_fan_and_both_lods() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{GeneratorVersion, ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let h = HexId(881);
        let key = PatchKey { hex: h, x: 0, y: 0 };
        let center = grid.from_local(h, DVec2::splat(PATCH_M * 0.5));
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000_000,
        };
        let mut ledger = Ledger::default();
        assert!(
            v.process(
                &grid,
                &values,
                &mut ledger,
                &[VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center,
                            radius_m: 0.19
                        },
                        max_area_m2: None,
                        thermal: Some(thermal)
                    },
                    thermal
                }]
            )
            .unwrap()
            .1
            .is_some()
        );
        let stamp = (
            v.simulation_tick,
            v.removed_m3(),
            ledger.earned,
            v.net_dirty.clone(),
            v.render_dirty.clone(),
        );
        let src = R4Source(
            ExcavationSource {
                grid: &grid,
                relief: &v.relief,
                strata: &v.strata,
                excavation: &v.excavation,
            },
            true,
        );
        let mut found = None;
        'search: for y in 1..63 {
            for x in 1..63 {
                let f = smooth_surface::fan_cell_with(&grid, h, x, y, |a, b| {
                    src.cell_at(h, a, b)
                        .ok()
                        .map(|c| fan_column_point(&src, h, a, b, &c))
                })
                .unwrap();
                if f.depths_m[0] > 0.25 {
                    if let Some(i) = [1, 3, 5, 7].into_iter().find(|&i| f.is_cut_corner(i)) {
                        found = Some((x, y, i, f));
                        break 'search;
                    }
                }
            }
        }
        let (x, y, corner, fan) =
            found.expect("actual seed42 circular cut contains 1-vs-empty corner");
        assert!(fan.depth_at(FAN_UV[corner].lerp(FAN_UV[0], 0.2)).unwrap() < 1e-8);
        assert!(fan.depth_at(FAN_UV[0]).unwrap() > 0.25);
        let fine =
            ProbeMesh::new(exact_patch_mesh_owned(&src, key, &BTreeSet::from([key])).unwrap());
        let coarse_data = partitioned_field_mesh(&src, h, &BTreeSet::new()).unwrap();
        assert!(coarse_data.stats.macro_max_open_m < 1e-4 && coarse_data.stats.macro_overlaps == 0);
        let coarse = ProbeMesh::new(coarse_data);
        // Sample actual shared diagonal footprint, including exact center,
        // interior zero wedge, and intermediate occupied material bands. A
        // smooth query can differ vertically from the old discrete cell but
        // only within this true 2.5cm footprint, never added material.
        for t in [0.10, 0.20, 0.35, 0.48, 0.55, 0.70, 0.85, 1.0] {
            let uv = FAN_UV[corner].lerp(FAN_UV[0], t);
            let d = grid.from_local(h, lattice_corner(x, y) + uv * CELL_M);
            let exact = v.sample(&grid, d).unwrap();
            let smooth = smooth_surface::reconstruct(&grid, &v, d).unwrap();
            assert!(
                smooth.outer_radius_m <= exact.outer_radius_m + 1e-7
                    && smooth.outer_radius_m >= exact.ground_radius_m - 1e-8
            );
            assert!(
                (smooth.outer_radius_m - exact.ground_radius_m - fan.depth_at(uv).unwrap()).abs()
                    < 1e-6
            );
            let eye = d * (exact.outer_radius_m + 1.);
            let wanted = eye.length() - smooth.outer_radius_m;
            for (name, mesh) in [("fine", &fine), ("coarse-rim", &coarse)] {
                let ray = mesh.first_hit(eye, -d, wanted + 1.);
                assert!(
                    (ray - wanted).abs() < 0.004,
                    "{name} R4 shared query at {uv:?}: ray={ray}, expected={wanted}"
                );
            }
        }
        assert_eq!(
            (
                v.simulation_tick,
                v.removed_m3(),
                ledger.earned,
                v.net_dirty.clone(),
                v.render_dirty.clone()
            ),
            stamp
        );
        eprintln!(
            "E227 R4 actual Hex881 corner {x},{y} index{corner}: diagonal exposed bed, occupied centre, exact/coarse R4 rays <4mm; same volume and ledger"
        );
    }
    #[test]
    fn e227_r4_edited_shared_hex_profile_refines_both_charts_identically() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{GeneratorVersion, ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let h = HexId(881);
        let n = HexId(899);
        assert!(grid.neighbors(h).contains(&n));
        let corner = grid.corners(h);
        let other = grid.corners(n);
        let (a, b) = (0..corner.len())
            .find_map(|i| {
                let a = corner[i];
                let b = corner[(i + 1) % corner.len()];
                (other.iter().any(|d| d.distance_squared(a) < 1e-18)
                    && other.iter().any(|d| d.distance_squared(b) < 1e-18))
                .then_some((a, b))
            })
            .unwrap();
        let center = edge_direction(a, b, EDGE_STEPS / 2, EDGE_STEPS);
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000_000,
        };
        let mut ledger = Ledger::default();
        assert!(
            v.process(
                &grid,
                &values,
                &mut ledger,
                &[VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center,
                            radius_m: 0.6
                        },
                        max_area_m2: None,
                        thermal: Some(thermal)
                    },
                    thermal
                }]
            )
            .unwrap()
            .1
            .is_some()
        );
        let src = R4Source(
            ExcavationSource {
                grid: &grid,
                relief: &v.relief,
                strata: &v.strata,
                excavation: &v.excavation,
            },
            true,
        );
        let left = refined_edge_intervals(&src, h, a, b);
        let right = refined_edge_intervals(&src, n, b, a);
        let combined_left = canonical_boundary_refinements(&src, h, a, b);
        let combined_right = canonical_boundary_refinements(&src, n, b, a);
        assert!(combined_left.is_superset(&left));
        assert!(combined_left.len() <= R4_EDGE_REFINED_INTERVALS + R5_NATURAL_EDGE_EXTRA);
        assert_eq!(
            combined_left,
            combined_right.iter().map(|i| EDGE_STEPS - 1 - i).collect()
        );
        assert!(!left.is_empty() && left.len() <= R4_EDGE_REFINED_INTERVALS);
        assert_eq!(left, right.iter().map(|i| EDGE_STEPS - 1 - i).collect());
        // Preserve the original raw-R4 exact seam regression and test the
        // actual new R7 physics profile independently. A/B identity is not
        // conflated with the intended raw-to-reconstructed geometric change.
        use super::super::surface_query::{DepthSurface, RadialSurface};
        let smooth = DepthSurface::with_smoothing(&grid, &v, true);
        let mut changed_samples = 0;
        for natural in [false, true] {
            let src = R4Source(
                ExcavationSource {
                    grid: &grid,
                    relief: &v.relief,
                    strata: &v.strata,
                    excavation: &v.excavation,
                },
                natural,
            );
            let mut ca = FieldContext::new(&src, h);
            let mut cb = FieldContext::new(&src, n);
            ca.prepare_boundary().unwrap();
            cb.prepare_boundary().unwrap();
            let mut samples = 0;
            let mut max_seam: f64 = 0.;
            let mut max_query: f64 = 0.;
            let mut max_raw_delta: f64 = 0.;
            for &j in &left {
                let da = edge_direction(a, b, j, EDGE_STEPS);
                let db = edge_direction(a, b, j + 1, EDGE_STEPS);
                let ax = [grid.to_local(h, da), grid.to_local(h, db)];
                let bx = [grid.to_local(n, da), grid.to_local(n, db)];
                for i in 0..=R4_EDGE_SUBDIVISIONS {
                    let t = i as f64 / R4_EDGE_SUBDIVISIONS as f64;
                    let p = ca.boundary_body(ax[0].lerp(ax[1], t)).unwrap();
                    let q = cb.boundary_body(bx[0].lerp(bx[1], t)).unwrap();
                    let d = edge_direction(
                        a,
                        b,
                        j * R4_EDGE_SUBDIVISIONS + i,
                        EDGE_STEPS * R4_EDGE_SUBDIVISIONS,
                    );
                    let raw = v.outer_radius(&grid, d).unwrap();
                    let expected = if natural {
                        smooth.outer_radius_m(d).unwrap()
                    } else {
                        raw
                    };
                    let bed = v.relief.ground_radius(d).unwrap();
                    assert!(p.length() <= raw + 0.0001 && q.length() <= raw + 0.0001);
                    assert!(p.length() >= bed - 0.0001 && q.length() >= bed - 0.0001);
                    if raw - bed > 0.01 {
                        assert!(expected > bed);
                    }
                    if natural && (raw - expected).abs() > 0.001 {
                        changed_samples += 1;
                    }
                    max_seam = max_seam.max(p.distance(q));
                    max_query = max_query
                        .max((p.length() - expected).abs())
                        .max((q.length() - expected).abs());
                    max_raw_delta = max_raw_delta.max((raw - expected).abs());
                    samples += 1;
                }
            }
            assert!(
                samples >= R4_EDGE_SUBDIVISIONS + 1 && max_seam < 0.0001 && max_query < 0.0001,
                "R7={natural} {samples} samples seam {max_seam}m, actual query {max_query}m, intended raw displacement {max_raw_delta}m"
            );
            eprintln!(
                "E227 R4/R7 H881/899 chart seam: R7={natural} {samples} real samples, A/B {max_seam:.9}m, matching actual physical radius {max_query:.9}m, raw displacement {max_raw_delta:.6}m"
            );
        }
        assert!(
            changed_samples > 0,
            "real R7 seam must exercise changed physical contour"
        );
    }
    #[test]
    fn e227_r5_seed42_actual_macro_wall_reaches_chart_in_half_cell_collar() {
        use super::super::volume_round::VolumeRound;
        use crate::{
            balancing::{
                Balancing,
                strata::{GeneratorVersion, WorldSeed},
            },
            game::home_base::HomeBase,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let v = VolumeRound::new(profile, &grid, &home).unwrap();
        let src = R4Source(
            ExcavationSource {
                grid: &grid,
                relief: &v.relief,
                strata: &v.strata,
                excavation: &v.excavation,
            },
            false,
        );
        let h = HexId(881);
        let n = HexId(899);
        let before = (v.removed_m3(), v.net_dirty.clone(), v.simulation_tick);
        let mut ctx = FieldContext::new(&src, h);
        ctx.prepare_boundary().unwrap();
        // Genuine high/low E96 macro pair at a native basin chart seam, not
        // fabricated heights. Prefer the actual H881/899 edge; both fields
        // have other true macro crossings in the selected native view.
        let mut found = None;
        for desired in [Some(n), None] {
            for p in &ctx.boundary {
                let mid = (p.a + p.b) * 0.5;
                let e = p.b - p.a;
                let inward = DVec2::new(-e.y, e.x).normalize();
                if desired
                    .is_some_and(|n| grid.hex_at(grid.from_local(h, mid - inward * CELL_M)) != n)
                {
                    continue;
                }
                let a = src
                    .at(grid.from_local(h, p.a.lerp(p.b, 0.03) + inward * CELL_M))
                    .unwrap();
                let b = src
                    .at(grid.from_local(h, p.a.lerp(p.b, 0.97) + inward * CELL_M))
                    .unwrap();
                if a.total_mm.abs_diff(b.total_mm) >= DEEP_RIM_MM {
                    let (high, low) = if a.total_mm > b.total_mm {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    found = Some((p.a, p.b, mid + inward * 0.60, high, low));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (a, b, c, high, low) =
            found.expect("native basin field has actual macro step at its chart boundary");
        let original = vec![
            MacroVertex::new(a),
            MacroVertex::new(b),
            MacroVertex::new(c),
        ];
        let area = macro_poly_area(&original);
        assert!(area > 0.);
        let parts = chart_collar_pieces(
            &ctx,
            vec![NaturalPiece {
                poly: original.clone(),
                column: high.clone(),
            }],
        );
        assert!(parts.len() >= 2);
        let sum = parts.iter().map(|p| macro_poly_area(&p.poly)).sum::<f64>();
        assert!((sum - area).abs() < 1e-9 && parts.iter().all(|p| p.column == high));
        let distance = |p: DVec2| cross(b - a, p - a) / a.distance(b);
        let mut strips = 0;
        for p in &parts {
            if p.poly.iter().any(|v| distance(v.p).abs() < 1e-8) {
                strips += 1;
                assert!(
                    p.poly
                        .iter()
                        .all(|v| distance(v.p) <= R5_CHART_COLLAR_M + 1e-7),
                    "projection would still reach into physical terrace interior"
                );
            }
        }
        assert!(strips > 0);
        let (inner, _) = split_chart_collar(&original, a, b).unwrap();
        let cut = inner
            .iter()
            .filter(|v| (distance(v.p) - R5_CHART_COLLAR_M).abs() < 1e-8)
            .min_by(|x, y| x.p.distance_squared(a).total_cmp(&y.p.distance_squared(a)))
            .unwrap()
            .p;
        let anchor = grid.center(h) * grid.radius();
        let outward = DVec2::new((c - a).y, -(c - a).x).normalize();
        let mut old = MeshBuilder::default();
        coarse_block_wall_outward(&mut ctx, &mut old, anchor, a, c, &high, &low, outward).unwrap();
        let mut now = MeshBuilder::default();
        coarse_block_wall_outward(&mut ctx, &mut now, anchor, cut, c, &high, &low, outward)
            .unwrap();
        let endpoint_span = |mesh: &MeshBuilder, p: DVec2| {
            let mut radial = Vec::new();
            for xyz in &mesh.positions {
                let body = anchor + Vec3::from_array(*xyz).as_dvec3();
                let x = grid.to_local(h, body.normalize());
                if x.distance(p) < 0.00015 {
                    radial.push(body.length());
                }
            }
            assert!(radial.len() >= 2, "wall endpoint missing");
            radial.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - radial.iter().copied().fold(f64::INFINITY, f64::min)
        };
        let old_span = endpoint_span(&old, a);
        let new_span = endpoint_span(&now, cut);
        let physical = f64::from(high.total_mm - low.total_mm) / 1000.;
        assert!(
            old_span < 0.00015,
            "old canonical endpoint not the known pinched wall"
        );
        assert!(
            (new_span - physical).abs() < 0.00015,
            "new wall must preserve actual complete height"
        );
        // R7 geometrically rounds real retained material, so a rendered
        // wall span is the difference of the two shared derived profiles,
        // not an additional raw wall behind that shoulder. Keep original
        // raw R5 assertion above, with its original tolerance, and require
        // the rounded endpoint to agree equally tightly with both profiles.
        let rounded = R4Source(
            ExcavationSource {
                grid: &grid,
                relief: &v.relief,
                strata: &v.strata,
                excavation: &v.excavation,
            },
            true,
        );
        let mut rounded_ctx = FieldContext::new(&rounded, h);
        rounded_ctx.prepare_boundary().unwrap();
        let dir = grid.from_local(h, cut);
        let high_shape = rounded.shape_depth_m(dir, &high);
        let low_shape = rounded.shape_depth_m(dir, &low);
        assert!(high_shape > 0. && high_shape <= f64::from(high.total_mm) / 1000. + 1e-10);
        assert!(low_shape >= 0. && low_shape <= f64::from(low.total_mm) / 1000. + 1e-10);
        if low.total_mm > 0 {
            assert!(low_shape > 0.);
        }
        let expected_span = (high_shape - low_shape).abs();
        let mut curved = MeshBuilder::default();
        coarse_block_wall_outward(
            &mut rounded_ctx,
            &mut curved,
            anchor,
            cut,
            c,
            &high,
            &low,
            outward,
        )
        .unwrap();
        // When the two physical sides meet at the rounded edge there must be
        // no duplicate raw wall (the degenerate endpoint can be omitted).
        let at_cut = curved
            .positions
            .iter()
            .filter(|xyz| {
                let body = anchor + Vec3::from_array(**xyz).as_dvec3();
                grid.to_local(h, body.normalize()).distance(cut) < 0.00015
            })
            .count();
        let curved_span = if at_cut < 2 {
            0.
        } else {
            endpoint_span(&curved, cut)
        };
        assert!(
            (curved_span - expected_span).abs() < 0.00015,
            "R7 endpoint {curved_span}m must match actual retained-profile separation {expected_span}m (original raw wall {physical}m)"
        );
        eprintln!(
            "R7 same actual H881 chart-collar pair: raw wall {physical:.5}m, derived endpoints {high_shape:.5}/{low_shape:.5}m, mesh/physical span {curved_span:.7}/{expected_span:.7}m"
        );
        assert_eq!(
            before,
            (v.removed_m3(), v.net_dirty.clone(), v.simulation_tick)
        );
        eprintln!(
            "E227 R5 actual native H881 macro: old endpoint {old_span:.7}m, new physical {new_span:.5}m ({physical:.5}m actual), only {:.5}m chart closure; area preserved {area:.7}m2",
            R5_CHART_COLLAR_M
        );
        for source in [&src, &rounded] {
            for field in [h, n] {
                let m = partitioned_field_mesh(source, field, &BTreeSet::new()).unwrap();
                assert!(
                    m.stats.macro_max_open_m < 1e-4 && m.stats.macro_overlaps == 0,
                    "R7={} actual published graph {:?}",
                    source.1,
                    m.stats
                );
            }
        }
    }
    #[test]
    fn e227_deep_real_rim_shared_knots_preserve_contacts_and_geometry() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        // This is the actual Hex881 from the native E227 before/release
        // comparison. A field-center patch has generous room around the
        // small cut, so its physical perimeter is not mixed-LOD fallback.
        let h = HexId(881);
        let key = PatchKey { hex: h, x: 0, y: 0 };
        let corner = |x, y| lattice_corner(x, y);
        let dir = grid.from_local(h, DVec2::splat(PATCH_M * 0.5));
        assert!(volume.sample(&grid, dir).unwrap().remaining_m > 0.25);
        let heat = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000_000,
        };
        let hit = VolumeHit {
            thermal: heat,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.19,
                },
                max_area_m2: None,
                thermal: Some(heat),
            },
        };
        let mut ledger = Ledger::default();
        let (_, receipt) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(receipt.is_some());
        assert_eq!(volume.sample(&grid, dir).unwrap().remaining_m, 0.);
        let stamp = (volume.removed_m3(), ledger.earned, volume.net_dirty.clone());
        let src = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        let mut selected = None;
        'nodes: for y in 1..64 {
            for x in 1..64 {
                let ids = [(x - 1, y - 1), (x, y - 1), (x, y), (x - 1, y)];
                let heights = ids.map(|(i, j)| src.cell_at(h, i, j).unwrap().total_mm);
                let floor = *heights.iter().min().unwrap();
                let span = *heights.iter().max().unwrap() - floor;
                let minority = heights.iter().filter(|v| **v - floor > span / 2).count();
                if floor == 0 && span > 1000 && matches!(minority, 1 | 3) {
                    selected = Some((corner(x, y), ids, heights));
                    break 'nodes;
                }
            }
        }
        let (at, ids, heights) = selected.expect("actual deep concave or convex contour corner");
        let mut ctx = FieldContext::new(&src, h);
        let gradient = ctx.wall_gradient(at).unwrap();
        prepare_melt_lip(&mut ctx, at, heights, gradient, CELL_M, false);
        let lip = *ctx.melt_lips.get(&local_node(at)).unwrap();
        let p = ctx.local_point(at);
        let mm = *heights.iter().max().unwrap();
        let high = lip.body(p, mm);
        let moved = high.distance(p.at_mm(mm));
        assert!(
            moved > 0.010 && moved < 0.040,
            "actual high shoulder displacement {moved}"
        );
        assert!((lip.body(p, 0) - p.at_mm(0)).length() < 0.015);
        let [a, b, c] = lip.knots();
        assert!(a < b && b < c && c < mm);
        for (lo, hi) in [(0, a), (a, b), (b, c), (c, mm)] {
            let mid = (lo + hi) / 2;
            let want = lip
                .body(p, lo)
                .lerp(lip.body(p, hi), f64::from(mid - lo) / f64::from(hi - lo));
            assert!(
                lip.body(p, mid).distance(want) < 1e-10,
                "different layers must T-subdivide the same geometric segment"
            );
        }
        let owned = BTreeSet::from([key]);
        let mesh = ProbeMesh::new(exact_patch_mesh_owned(&src, key, &owned).unwrap());
        if e227_enabled() {
            for mm in [0, a, b, c, mm] {
                let want = lip.body(p, mm);
                let distance = mesh
                    .tris
                    .iter()
                    .flat_map(|t| t.iter())
                    .map(|v| v.distance(want))
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    distance < 1e-4,
                    "real published mesh is missing a shared wall/bed/shoulder knot at {mm}mm: {distance}"
                );
            }
        }
        // Every *authoritative sampled center* of the four incident cells
        // remains clear or solid at the same actual radius; the local bevel
        // is not a second mass or collider. Includes high and cleared floor.
        for (x, y) in ids {
            let d = grid.from_local(h, cell_center(x, y));
            let outer = volume.outer_radius(&grid, d).unwrap();
            let hit = mesh.first_hit(d * (outer + 1.), -d, 2.);
            assert!(
                (hit - 1.).abs() < 0.002,
                "true cell center changed {x},{y}: {hit}"
            );
        }
        assert_eq!(
            (volume.removed_m3(), ledger.earned, volume.net_dirty.clone()),
            stamp
        );
        eprintln!(
            "E227 deep actual Hex881 rim movement {moved:.6} m; four center rays <2mm, shared wall knots T-linear, unchanged paid volume"
        );
    }

    #[test]
    fn diagonal_cut_shared_vertex_uses_same_actual_lighting_gradient() {
        let flat = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let halo = WALL_NORMAL_HALO;
        let n = PATCH_CELLS + 2 * halo as usize;
        let mut cols = Vec::new();
        for y in -halo..PATCH_CELLS as i32 + halo {
            for x in -halo..PATCH_CELLS as i32 + halo {
                cols.push(if x + y < 64 {
                    col(&[(2, 5000)], false)
                } else {
                    col(&[], true)
                });
            }
        }
        let gradients = WallGradients::new(&cols, n, 0, 0);
        let g = gradients.at(DVec2::splat(32. * CELL_M));
        assert!(g.x > 0. && g.y > 0.);
        assert!((g.normalize().x - g.normalize().y).abs() < 1e-10);
        let mut ctx = FieldContext::new(&flat, flat.hex);
        let p = ctx.local_point(DVec2::splat(32. * CELL_M));
        let (x, _) = flat.grid.basis(flat.hex);
        let tx = (x - p.dir * x.dot(p.dir)).normalize();
        let ty = p.dir.cross(tx).normalize();
        let na = wall_lighting_normal(&ctx, p, tx, Some(g));
        let nb = wall_lighting_normal(&ctx, p, ty, Some(g));
        assert!(
            na.distance(nb) < 1e-10,
            "adjacent real step walls must share lighting normal"
        );
        assert!(
            na.dot(tx) > 0.5 && nb.dot(ty) > 0.5,
            "lighting stays toward exposed air"
        );
    }
    #[test]
    fn e229_real_incremental_corner_normal_halo_matches_full_rebuild() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        use bevy::mesh::VertexAttributeValues;
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ledger = Ledger::default();
        // Same known 60mm real E109 starter chart as the actual ground-contact
        // regressions. All four owners meet at the corner (34,12).
        let h = HexId(0);
        let sw = PatchKey {
            hex: h,
            x: 33,
            y: 11,
        };
        let nw = PatchKey {
            hex: h,
            x: 33,
            y: 12,
        };
        let se = PatchKey {
            hex: h,
            x: 34,
            y: 11,
        };
        let ne = PatchKey {
            hex: h,
            x: 34,
            y: 12,
        };
        let owned = BTreeSet::from([sw, nw, se, ne]);
        let gx = i32::from(ne.x) * PATCH_CELLS as i32;
        let gy = i32::from(ne.y) * PATCH_CELLS as i32;
        let center = |x, y| grid.from_local(h, cell_center(x, y));
        let heat = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        let hit = |dir| VolumeHit {
            thermal: heat,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.010,
                },
                max_area_m2: None,
                thermal: Some(heat),
            },
        };
        let sw_cell = center(gx - 1, gy - 1);
        let ne_cell = center(gx, gy);
        assert_eq!(owner_patch(&grid, sw_cell), Some(sw));
        assert_eq!(owner_patch(&grid, ne_cell), Some(ne));
        assert!((volume.sample(&grid, sw_cell).unwrap().remaining_m - 0.06).abs() < 1e-12);
        assert!((volume.sample(&grid, ne_cell).unwrap().remaining_m - 0.06).abs() < 1e-12);
        // Persistent real wall in NE; the next SW corner cell is diagonal,
        // not cardinal to it, so topology in NE remains unchanged while its
        // sampled depth gradient changes. Do not edit the renderer fixture.
        let (_, receipt) = volume
            .process(&grid, &values, &mut ledger, &[hit(ne_cell)])
            .unwrap();
        assert!(receipt.is_some());
        assert_eq!(volume.render_dirty, BTreeSet::from([ne]));
        assert_eq!(volume.sample(&grid, ne_cell).unwrap().remaining_m, 0.);
        assert!(!volume.excavation.is_complete(h));
        volume.render_dirty.clear();
        volume.render_dirty_fields.clear();
        volume.net_dirty.clear();
        volume.net_dirty_fields.clear();

        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut state = VolumeViewState::default();
        let origin = WorldOrigin(DVec3::ZERO);
        let material = Handle::<VolumeMaterial>::default();
        let plan = {
            let src = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            let plan =
                freeze_coarse_interfaces(&src, h, &owned, coarse_refinements(&src, h, &owned))
                    .unwrap();
            for k in &owned {
                let data = exact_patch_mesh_with_plan(&src, *k, &owned, &plan, true).unwrap();
                assert!(data.stats.top_triangles > 0);
                if *k == ne {
                    assert!(data.stats.wall_triangles > 0);
                }
                let entity = spawn_mesh(
                    &mut world.commands(),
                    &mut meshes,
                    &material,
                    data,
                    &origin,
                    format!("E229 old {k:?}"),
                    false,
                );
                world
                    .commands()
                    .entity(entity)
                    .insert(VolumeFineVisible { key: *k });
                state.patches.insert(*k, entity);
            }
            world.flush();
            plan
        };
        let background = world
            .spawn((
                VolumeFieldVisible {
                    hex: h,
                    complete: false,
                },
                Visibility::Inherited,
            ))
            .id();
        state.fields.insert(
            h,
            FieldVisual {
                entity: background,
                detail: true,
                owned: owned.clone(),
                coarse: plan.clone(),
                complete: false,
            },
        );
        let old_entities = state.patches.clone();
        let old_ne = meshes
            .get(&world.get::<Mesh3d>(old_entities[&ne]).unwrap().0)
            .unwrap()
            .clone();
        let before_volume = volume.removed_m3();
        let before_money = ledger.earned;
        let (_, receipt) = volume
            .process(&grid, &values, &mut ledger, &[hit(sw_cell)])
            .unwrap();
        assert!(receipt.is_some());
        assert_eq!(volume.render_dirty, BTreeSet::from([sw]));
        assert_eq!(volume.net_dirty, BTreeSet::from([sw]));
        assert_eq!(volume.sample(&grid, sw_cell).unwrap().remaining_m, 0.);
        assert_eq!(volume.sample(&grid, ne_cell).unwrap().remaining_m, 0.);
        assert!(volume.removed_m3() > before_volume && ledger.earned > before_money);
        let stamp = (volume.removed_m3(), ledger.earned);
        let dirty = std::mem::take(&mut volume.render_dirty);
        // Negative control: previous cardinal invalidation omitted NE.
        assert!(!affected_patch_keys(&grid, sw).contains(&ne));
        let src = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        invalidate_depth_meshes(&src, &mut state, &dirty);
        assert_eq!(state.dirty_patches, owned);
        assert!(state.dirty_fields.is_empty());
        assert_eq!(volume.net_dirty, BTreeSet::from([sw]));
        let full_plan =
            freeze_coarse_interfaces(&src, h, &owned, coarse_refinements(&src, h, &owned)).unwrap();
        let full = owned
            .iter()
            .map(|&k| {
                (
                    k,
                    exact_patch_mesh_with_plan(&src, k, &owned, &full_plan, true).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let want = &full[&ne].mesh;
        assert_eq!(
            old_ne.attribute(Mesh::ATTRIBUTE_POSITION),
            want.attribute(Mesh::ATTRIBUTE_POSITION),
            "diagonal edit must not change NE geometry"
        );
        let normals = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap() {
            VertexAttributeValues::Float32x3(v) => v.clone(),
            _ => panic!("expected actual mesh normals"),
        };
        let old_normals = normals(&old_ne);
        let new_normals = normals(want);
        assert_eq!(old_normals.len(), new_normals.len());
        let changed = old_normals
            .iter()
            .zip(&new_normals)
            .filter(|(a, b)| a != b)
            .count();
        let max_change = old_normals
            .iter()
            .zip(&new_normals)
            .map(|(a, b)| Vec3::from_array(*a).distance(Vec3::from_array(*b)))
            .fold(0., f32::max);
        assert!(
            changed > 0 && max_change > 1e-4,
            "old diagonal lighting must actually differ"
        );
        // Same incremental mesh builder, old published mask and coarse plan,
        // real hidden replacement dwell, then production publication helper.
        for (i, k) in std::mem::take(&mut state.dirty_patches)
            .into_iter()
            .enumerate()
        {
            let data = exact_patch_mesh_with_plan(&src, k, &owned, &plan, true).unwrap();
            let entity = spawn_mesh(
                &mut world.commands(),
                &mut meshes,
                &material,
                data,
                &origin,
                format!("E229 current {k:?}"),
                true,
            );
            world
                .commands()
                .entity(entity)
                .insert(VolumeFineVisible { key: k });
            state.patch_swaps.insert(
                k,
                PatchSwap {
                    entity,
                    ready_at: i as u64 + STAGE_FRAMES,
                },
            );
        }
        world.flush();
        publish_ready_patch_swaps(&mut world.commands(), &mut state, STAGE_FRAMES - 1);
        world.flush();
        assert_eq!(state.patches, old_entities);
        assert!(
            state
                .patch_swaps
                .values()
                .all(|p| *world.get::<Visibility>(p.entity).unwrap() == Visibility::Hidden)
        );
        for frame in STAGE_FRAMES..STAGE_FRAMES + owned.len() as u64 {
            publish_ready_patch_swaps(&mut world.commands(), &mut state, frame);
            world.flush();
            let mut query = world.query::<(&VolumeFineVisible, &Visibility)>();
            let visible = query
                .iter(&world)
                .filter(|(_, v)| **v != Visibility::Hidden)
                .map(|(p, _)| p.key)
                .collect::<Vec<_>>();
            assert_eq!(visible.len(), owned.len());
            assert_eq!(visible.into_iter().collect::<BTreeSet<_>>(), owned);
            assert!(state.patches.len() <= MAX_FINE_PATCHES);
        }
        assert!(state.patch_swaps.is_empty());
        for (key, expected) in &full {
            let entity = state.patches[key];
            let mesh = meshes.get(&world.get::<Mesh3d>(entity).unwrap().0).unwrap();
            for attr in [
                Mesh::ATTRIBUTE_POSITION,
                Mesh::ATTRIBUTE_NORMAL,
                Mesh::ATTRIBUTE_UV_0,
                Mesh::ATTRIBUTE_UV_1,
                Mesh::ATTRIBUTE_COLOR,
            ] {
                assert_eq!(
                    mesh.attribute(attr),
                    expected.mesh.attribute(attr),
                    "incremental {key:?} differs from full attribute {}",
                    attr.name
                );
            }
            assert_eq!(mesh.indices(), expected.mesh.indices());
            assert_eq!(
                world.get::<AbsolutePosition>(entity).unwrap().0,
                expected.anchor
            );
        }
        // A radial tool/ground ray must encounter the actual reference body
        // at each of the four corner-adjacent cells; no artificial cap or
        // open path across the patched corner. Use only visible ECS meshes.
        let probes = state
            .patches
            .values()
            .map(|&entity| {
                ProbeMesh::new(RenderedMesh {
                    anchor: world.get::<AbsolutePosition>(entity).unwrap().0,
                    mesh: meshes
                        .get(&world.get::<Mesh3d>(entity).unwrap().0)
                        .unwrap()
                        .clone(),
                    stats: MeshStats::default(),
                })
            })
            .collect::<Vec<_>>();
        let mut max_ray_error = 0.0_f64;
        for dir in [sw_cell, ne_cell, center(gx - 1, gy), center(gx, gy - 1)] {
            let outer = volume.outer_radius(&grid, dir).unwrap();
            let eye = dir * (outer + 1.0);
            let hit = probes
                .iter()
                .map(|m| m.first_hit(eye, -dir, 2.))
                .fold(f64::INFINITY, f64::min);
            let err = (hit - 1.).abs();
            assert!(
                err < 0.001,
                "actual E97 surface ray across corner has {err}m error"
            );
            max_ray_error = max_ray_error.max(err);
        }
        // A high, diagonally adjacent cell owns the upper shoulder. Both
        // samples are on its actual ice, not on the discontinuity where a
        // nearest-cell query has two legitimate one-sided limits.
        let mut measured = [0.0; 2];
        for (i, t) in [0.06, 0.5].into_iter().enumerate() {
            let at = (DVec2::new(f64::from(gx + 1), f64::from(gy + 1)) + DVec2::splat(t)) * CELL_M;
            let d = grid.from_local(h, at);
            let outer = volume.outer_radius(&grid, d).unwrap();
            let hit = probes
                .iter()
                .map(|m| m.first_hit(d * (outer + 1.), -d, 2.))
                .fold(f64::INFINITY, f64::min);
            measured[i] = hit - 1.;
            assert!(measured[i].abs() < 0.001, "rim exceeds 1mm: {:?}", measured);
        }
        if e227_enabled() {
            assert!(
                measured[0] - measured[1] > 0.00020,
                "rim must actually recede vs the same cell's authoritative centre: {:?}",
                measured
            );
        }
        eprintln!(
            "E227 real seed42 staged corner: shoulder and centre radial offsets (m) {measured:?}"
        );
        assert_eq!((volume.removed_m3(), ledger.earned), stamp);
        eprintln!(
            "E229 real seed42 corner: 4/4 incremental meshes equal full positions/normals/material/index; old diagonal normals changed={changed} max_delta={max_change:.9}; removed_m3={:.9} earned={:.9}; 4 active owners, no stale/duplicate owner; 4 actual corner rays max_error_m={max_ray_error:.9}",
            stamp.0, stamp.1
        );
    }

    #[test]
    fn e229_rotated_chart_halo_uses_actual_foreign_cell_owners_and_bounded_cache() {
        use crate::{
            balancing::{Balancing, strata::WorldSeed},
            game::home_base::HomeBase,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = super::super::volume_round::VolumeRound::new(profile, &grid, &home).unwrap();
        let src = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        let baseline = volume.strata.baseline(&grid, &volume.relief);
        let h = HexId(20);
        let interior = PatchKey { hex: h, x: 0, y: 0 };
        // Independent, full real read set without the analytical interior
        // cull. This checks that the optimization cannot hide a foreign cell.
        let full_reads = |key: PatchKey| {
            let n = PATCH_CELLS as i32;
            let r = WALL_NORMAL_HALO;
            let (gx, gy) = (i32::from(key.x) * n, i32::from(key.y) * n);
            let mut keys = BTreeSet::new();
            for y in -r..n + r {
                for x in -r..n + r {
                    let d = grid.from_local(key.hex, cell_center(gx + x, gy + y));
                    if grid.hex_at_from(key.hex, d) != key.hex {
                        let actual = volume.excavation.sample_at(&grid, &baseline, d).unwrap();
                        assert_ne!(actual.key.hex, key.hex);
                        keys.insert(actual.key);
                    }
                }
            }
            keys
        };
        assert_eq!(foreign_halo_sources(&src, interior), full_reads(interior));
        assert!(foreign_halo_sources(&src, interior).is_empty());
        let corners = grid.corners(h);
        let mut state = VolumeViewState::default();
        let mut dependencies = 0;
        let mut reverse_only = 0;
        let unrelated = PatchKey {
            hex: HexId(1000),
            x: 0,
            y: 0,
        };
        for i in 0..corners.len() {
            // Actual canonical edges and three-chart vertices. Locate a
            // clipped, visible patch whose own fixed halo queries foreign
            // owner cells (not fake neighboring coordinate offsets).
            for d in [
                corners[i],
                edge_direction(corners[i], corners[(i + 1) % corners.len()], 7, EDGE_STEPS),
            ] {
                let p = (grid.to_local(h, d) / PATCH_M).floor();
                let k = PatchKey {
                    hex: h,
                    x: p.x as i16,
                    y: p.y as i16,
                };
                if !intersects_field(&grid, k) {
                    continue;
                }
                let actual = full_reads(k);
                assert_eq!(foreign_halo_sources(&src, k), actual);
                if actual.is_empty() {
                    continue;
                }
                // Test not-yet-active but genuinely staged owner too; no
                // dependency may dirty a remote unrelated published patch.
                state.patches.clear();
                state.patches.insert(unrelated, Entity::PLACEHOLDER);
                state.field_swap = Some(FieldSwap {
                    hex: k.hex,
                    target_detail: true,
                    target: BTreeSet::from([k]),
                    coarse: CoarsePlan::default(),
                    complete: false,
                    background: Entity::PLACEHOLDER,
                    pending: VecDeque::from([k]),
                    new_patches: BTreeMap::new(),
                    ready_at: None,
                });
                state.dirty_patches.clear();
                for source in &actual {
                    if !affected_depth_patch_keys(&grid, *source).contains(&k) {
                        reverse_only += 1;
                    }
                    invalidate_depth_meshes(&src, &mut state, &BTreeSet::from([*source]));
                    assert_eq!(
                        state.dirty_patches,
                        BTreeSet::from([k]),
                        "read-set foreign source {source:?} omitted actual dependent {k:?} or dirtied unrelated owner"
                    );
                    state.dirty_patches.clear();
                    dependencies += 1;
                }
                assert!(state.foreign_halos.len() <= 2);
            }
        }
        assert!(
            dependencies > 0,
            "fixture must exercise rotated actual chart reads"
        );
        eprintln!(
            "E229 rotated chart real stencil: {dependencies} foreign patch dependencies invalidated ({reverse_only} missed by sparse owner mapping); cache bounded by active/staged owners"
        );
    }
    #[test]
    fn equal_depth_curved_shared_fine_edge_needs_no_artificial_curtain() {
        struct Curved {
            grid: PlanetGrid,
            hex: HexId,
        }
        impl MeshSource for Curved {
            fn grid(&self) -> &PlanetGrid {
                &self.grid
            }
            fn bed(&self, d: DVec3) -> (f64, DVec3) {
                let p = self.grid.to_local(self.hex, d);
                (self.grid.radius() + 0.070 * (p.y * 9.0).sin(), d)
            }
            fn at(&self, _d: DVec3) -> Result<VisualColumn, String> {
                Ok(col(&[(2, 4984), (0, 428)], false))
            }
            fn cell_at(&self, _h: HexId, _x: i32, _y: i32) -> Result<VisualColumn, String> {
                self.at(DVec3::Y)
            }
        }
        let source = Curved {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let key = PatchKey {
            hex: source.hex,
            x: 0,
            y: 0,
        };
        let neighbor = PatchKey {
            hex: source.hex,
            x: 1,
            y: 0,
        };
        let fine = BTreeSet::from([key]);
        let plan = freeze_coarse_interfaces(
            &source,
            source.hex,
            &fine,
            coarse_refinements(&source, source.hex, &fine),
        )
        .unwrap();
        assert!(plan.keys.contains(&neighbor));
        assert!(plan.keys.len() <= MAX_COARSE_CHANGED);
        let exact = exact_patch_mesh_with_plan(&source, key, &fine, &plan, true).unwrap();
        let coarse = partitioned_field_mesh_with_plan(&source, source.hex, &fine, &plan).unwrap();
        assert_eq!(exact.stats.wall_triangles, 0);
        assert_eq!(
            exact.stats.skirt_triangles, 0,
            "equal physical depth at refined shared edge should meet exactly, not draw a vertical glare strip"
        );
        let vertex_positions = |m: &RenderedMesh| {
            let bevy::mesh::VertexAttributeValues::Float32x3(p) =
                m.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("positions")
            };
            p.iter()
                .map(|p| m.anchor + DVec3::from_array(p.map(f64::from)))
                .collect::<Vec<_>>()
        };
        let exact_vertices = vertex_positions(&exact);
        let coarse_vertices = vertex_positions(&coarse);
        for i in 0..=PATCH_CELLS {
            let dir = source
                .grid
                .from_local(source.hex, DVec2::new(PATCH_M, i as f64 * CELL_M));
            let body = dir * (source.bed(dir).0 + 5.412);
            let near = |points: &[DVec3]| {
                points
                    .iter()
                    .map(|p| p.distance(body))
                    .fold(f64::INFINITY, f64::min)
            };
            assert!(
                near(&exact_vertices) < 1e-4 && near(&coarse_vertices) < 1e-4,
                "actual edge vertex {i} missing from one owner: {} / {}",
                near(&exact_vertices),
                near(&coarse_vertices)
            );
        }
        println!(
            "E99 equal-depth curved fine/coarse boundary exact shared vertices={} technical curtains={}",
            PATCH_CELLS + 1,
            exact.stats.skirt_triangles
        );
    }
    #[test]
    fn thin_natural_snow_crust_preserves_layer_but_softens_actual_riser_glare() {
        let p = SurfacePoint {
            dir: DVec3::Z,
            ground: 2000.,
            normal: DVec3::Z,
            border: 1.,
        };
        let high = col(&[(2, 5257), (0, 155)], false);
        let low = col(&[(2, 4829), (0, 155)], false);
        let shade = DVec3::new(0.8, 0., 0.6);
        let segments = wall_segments(&high, low.total_mm);
        let snow = segments.iter().find(|s| s.material == 0).copied().unwrap();
        let ice = segments.iter().find(|s| s.material == 2).copied().unwrap();
        assert!(snow_crust_normal(p, shade, snow, &high, &low).dot(p.normal) > 0.98);
        assert_eq!(snow_crust_normal(p, shade, ice, &high, &low), shade);
        let edited = VisualColumn {
            edited: true,
            ..low.clone()
        };
        assert_eq!(snow_crust_normal(p, shade, snow, &high, &edited), shade);
    }
    #[test]
    fn physical_slope_normal_keeps_shallow_riser_soft_and_deep_wall_vertical() {
        let source = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let mut ctx = FieldContext::new(&source, source.hex);
        let p = ctx.local_point(DVec2::ZERO);
        let r = f64::from(WALL_NORMAL_HALO);
        let g = |step_mm| DVec2::new(step_mm * 2. * r * r, 0.);
        let shallow = wall_gradient_world(&ctx, p, g(428.)).unwrap();
        let deep = wall_gradient_world(&ctx, p, g(6000.)).unwrap();
        assert!(
            (shallow.dot(p.dir) - 1. / (1. + (0.428 / (r * CELL_M)).powi(2)).sqrt()).abs() < 1e-9
        );
        assert!(shallow.dot(p.dir) > 0.4 && deep.dot(p.dir) < 0.04);
    }
    #[test]
    fn grazing_riser_uses_continuous_shade_not_cardinal_fallback() {
        // A 1:12 staircase produces many x-facing strips and occasional
        // short y-facing risers. Their shared gradient is nearly x-facing.
        // The old dot > .2 gate abruptly gave those risers Y normals.
        let shade = DVec3::new(1.0, 1.0 / 12.0, 0.0).normalize();
        let wide = wall_shade_in_hemisphere(DVec3::X, Some(shade));
        let narrow = wall_shade_in_hemisphere(DVec3::Y, Some(shade));
        assert!(wide.distance(narrow) < 1e-12);
        assert!(narrow.dot(DVec3::Y) > 0. && narrow.dot(DVec3::Y) < 0.2);
        let slightly_inward = DVec3::new(1., -0.001, 0.).normalize();
        let tangent = wall_shade_in_hemisphere(DVec3::Y, Some(slightly_inward));
        assert!(tangent.dot(DVec3::Y).abs() < 1e-12);
        assert!(tangent.distance(DVec3::X) < 1e-12);
        let opposite = wall_shade_in_hemisphere(DVec3::Y, Some(DVec3::NEG_Y));
        assert_eq!(opposite, DVec3::Y);
    }
    #[test]
    fn coarse_and_exact_share_real_gradient_at_clipped_and_lattice_vertices() {
        struct Contour {
            grid: PlanetGrid,
            hex: HexId,
        }
        impl MeshSource for Contour {
            fn grid(&self) -> &PlanetGrid {
                &self.grid
            }
            fn bed(&self, d: DVec3) -> (f64, DVec3) {
                (self.grid.radius(), d)
            }
            fn at(&self, d: DVec3) -> Result<VisualColumn, String> {
                let h = self.grid.hex_at(d);
                let q = (self.grid.to_local(h, d) / CELL_M).floor();
                self.cell_at(h, q.x as i32, q.y as i32)
            }
            fn cell_at(&self, h: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
                Ok(if h == self.hex && x * 12 + y >= 780 {
                    col(&[], true)
                } else {
                    col(&[(2, 5000), (0, 100)], false)
                })
            }
        }
        let source = Contour {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let halo = WALL_NORMAL_HALO;
        let n = PATCH_CELLS + 2 * halo as usize;
        let mut cols = Vec::new();
        for y in -halo..PATCH_CELLS as i32 + halo {
            for x in -halo..PATCH_CELLS as i32 + halo {
                cols.push(source.cell_at(source.hex, x, y).unwrap());
            }
        }
        let exact = WallGradients::new(&cols, n, 0, 0);
        let mut coarse = FieldContext::new(&source, source.hex);
        let mut comparisons = 0;
        for y in [0., 1.5, 8., 16., 24.75, 32., 48.25, 56., 64.] {
            for x in [56., 60.5, 62., 63.75, 64.] {
                let p = DVec2::new(x, y) * CELL_M;
                let ga = exact.at(p);
                let gb = coarse.wall_gradient(p).unwrap();
                assert!(
                    ga.distance(gb) < 1e-6,
                    "gradient mismatch {p:?}: {ga:?}/{gb:?}"
                );
                comparisons += 1;
            }
        }
        assert!(exact.at(DVec2::new(62., 32.) * CELL_M).x > 0.0);
        println!(
            "E99 mixed-LOD shared physical gradient comparisons={comparisons} cached_cells={} cached_vertices={}",
            coarse.wall_depths.len(),
            coarse.wall_gradients.len()
        );
    }
    #[test]
    fn steep_top_taper_winding_is_radial_not_tilted_bed_normal() {
        let flat = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let mut ctx = FieldContext::new(&flat, flat.hex);
        let pa = ctx.local_point(DVec2::ZERO);
        let pb = ctx.local_point(DVec2::new(0.2, 0.));
        let pc = ctx.local_point(DVec2::new(0., 0.2));
        let body = [pa.at_mm(0), pb.at_mm(5000), pc.at_mm(0)];
        let geometric = (body[1] - body[0]).cross(body[2] - body[0]).normalize();
        let radial = (body[0] + body[1] + body[2]).normalize();
        // A plausible tilted substrate normal differs from the nearly
        // vertical top taper. Old winding by this shading normal culled it.
        let tilt = (pb.dir - pa.dir).normalize();
        let shade = (radial + tilt * 0.4).normalize();
        assert!(geometric.dot(radial) > 0.0 && geometric.dot(shade) < 0.0);
        let v = body.map(|body| Vertex {
            body,
            normal: shade,
            border: 1.,
            depth_m: 0.,
        });
        let anchor = pa.at_mm(0);
        let mut mesh = MeshBuilder::default();
        mesh.face(flat.hex, anchor, &v, 0, 0., 150, 5000, Face::Top);
        let probe = ProbeMesh::new(mesh.finish(anchor));
        let mid = (body[0] + body[1] + body[2]) / 3.;
        let hit = probe.first_hit(mid + geometric, -geometric, 2.0);
        assert!(
            (hit - 1.).abs() < 1e-4,
            "steep opaque top face must face air; hit={hit}"
        );
    }
    #[test]
    fn coarse_parent_chords_and_crossing_stitches_are_closed() {
        let flat = Flat {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let mut ctx = FieldContext::new(&flat, flat.hex);
        let outline = field_outline(&flat.grid, flat.hex);
        let parent = coarse_edge(
            &mut ctx,
            &outline,
            rectangle(DVec2::ZERO, DVec2::splat(PATCH_M * 4.)),
            [true; 4],
            None,
        )
        .unwrap();
        let inner = coarse_edge(
            &mut ctx,
            &outline,
            rectangle(DVec2::new(PATCH_M, 0.), DVec2::new(2. * PATCH_M, PATCH_M)),
            [true; 4],
            Some(&parent),
        )
        .unwrap();
        for i in 0..=64 {
            let local = DVec2::new(PATCH_M + i as f64 * CELL_M, 0.);
            assert!(
                inner.at(local).unwrap().distance(parent.at(local).unwrap()) < 1e-8,
                "split/unsplit group edge"
            );
        }
        let pa = ctx.local_point(DVec2::ZERO);
        let pb = ctx.local_point(DVec2::new(CELL_M, 0.));
        let own = col(&[(2, 500), (1, 500)], true);
        let neighbor = col(&[(2, 500), (1, 1000)], false);
        let f = [pa.at_mm(1000), pb.at_mm(1000)];
        let c = [pa.at_mm(1500), pb.at_mm(500)];
        let anchor = pa.at_mm(0);
        let mut mesh = MeshBuilder::default();
        stitch_profiles(
            &mut mesh,
            flat.hex,
            anchor,
            pa,
            pb,
            f,
            c,
            &own,
            Some(&neighbor),
            [None; 2],
            false,
        );
        let data = mesh.finish(anchor);
        assert!(data.stats.skirt_triangles >= 2);
        let probe = ProbeMesh::new(data);
        let outward = (pb.dir - pa.dir)
            .cross((pa.dir + pb.dir).normalize())
            .normalize();
        // Both independently exposed halves of the crossing must be closed
        // to front-facing rays, not a single self-crossing culled quad.
        for (t, normal) in [(0.25, -outward), (0.75, outward)] {
            let mid = (f[0].lerp(f[1], t) + c[0].lerp(c[1], t)) * 0.5;
            let hit = probe.first_hit(mid + normal, -normal, 2.0);
            assert!((hit - 1.).abs() < 1e-4, "crossing seam t={t} hit={hit}");
        }
    }
    #[test]
    fn mixed_resolution_real_layer_interface_has_no_stretched_bed_top() {
        struct Step {
            grid: PlanetGrid,
            hex: HexId,
        }
        impl MeshSource for Step {
            fn grid(&self) -> &PlanetGrid {
                &self.grid
            }
            fn bed(&self, d: DVec3) -> (f64, DVec3) {
                (self.grid.radius(), d)
            }
            fn at(&self, d: DVec3) -> Result<VisualColumn, String> {
                let h = self.grid.hex_at(d);
                let xy = (self.grid.to_local(h, d) / CELL_M).floor();
                self.cell_at(h, xy.x as i32, xy.y as i32)
            }
            fn cell_at(&self, h: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
                let clear = h == self.hex
                    && ((0..64).contains(&x) && (0..64).contains(&y)
                        || (64..128).contains(&x) && (32..64).contains(&y));
                Ok(if clear {
                    col(&[], true)
                } else {
                    col(&[(2, 2500), (1, 1000), (0, 500)], false)
                })
            }
            fn changed_patches(&self, h: HexId) -> BTreeSet<PatchKey> {
                if h == self.hex {
                    BTreeSet::from([
                        PatchKey { hex: h, x: 0, y: 0 },
                        PatchKey { hex: h, x: 1, y: 0 },
                    ])
                } else {
                    BTreeSet::new()
                }
            }
        }
        let source = Step {
            grid: PlanetGrid::new(2000., 10000.),
            hex: HexId(20),
        };
        let h = source.hex;
        let key = PatchKey { hex: h, x: 0, y: 0 };
        let other = PatchKey { hex: h, x: 1, y: 0 };
        let owned = BTreeSet::from([key]);
        let plan =
            freeze_coarse_interfaces(&source, h, &owned, coarse_refinements(&source, h, &owned))
                .unwrap();
        assert!(plan.keys.contains(&other));
        let coarse = partitioned_field_mesh_with_plan(&source, h, &owned, &plan).unwrap();
        let fine = exact_patch_mesh_with_plan(&source, key, &owned, &plan, true).unwrap();
        use bevy::mesh::VertexAttributeValues;
        let positions = match coarse.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(p) => p,
            _ => panic!(),
        };
        let uv = match coarse.mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap() {
            VertexAttributeValues::Float32x2(u) => u,
            _ => panic!(),
        };
        let mut bare = 0;
        for (p, u) in positions.iter().zip(uv) {
            let body = DVec3::from_array(p.map(f64::from)) + coarse.anchor;
            let xy = source.grid.to_local(h, body);
            // Top bed of the actual mixed coarse patch, not a technical
            // wall bridge (its reserved total depth is one million mm).
            if xy.x > PATCH_M - 1e-4
                && xy.x < 2. * PATCH_M + 1e-4
                && xy.y > 0.0
                && xy.y < PATCH_M
                && (u[0].round() as u32 & 15) == u32::from(BED_MATERIAL)
                && u[1] < 1.0
            {
                assert!(
                    (body.length() - source.grid.radius()).abs() < 0.001,
                    "bare coarse top stretched vertically: {:?}",
                    xy
                );
                bare += 1;
            }
        }
        assert!(bare > 0);
        assert!(coarse.stats.wall_triangles > 0 && fine.stats.wall_triangles > 0);
        let meshes = [ProbeMesh::new(coarse), ProbeMesh::new(fine)];
        let point = |xy: DVec2| source.grid.from_local(h, xy) * (source.grid.radius() + 1.5);
        // Actual fine air meets coarse retained ice at x=1.6m. No stretched
        // triangular ramp: first front-side hit must be the shared vertical
        // edge within a centimetre of its true geometric position.
        for y in [0.20, 0.35, 0.62] {
            let eye = point(DVec2::new(1.2, y));
            let edge = point(DVec2::new(1.6, y));
            let ray = (edge - eye).normalize();
            let rendered = meshes
                .iter()
                .map(|p| p.first_hit(eye, ray, 2.))
                .fold(f64::INFINITY, f64::min);
            assert!(
                (rendered - edge.distance(eye)).abs() < 0.01,
                "mixed layer edge y={y} hit={rendered}"
            );
        }
        // The other half has no wall; a ray through genuine cleared air
        // must not see a made-up closure cap at the patch edge.
        let eye = point(DVec2::new(1.2, 1.3));
        let ray = (point(DVec2::new(2.0, 1.3)) - eye).normalize();
        assert!(
            meshes
                .iter()
                .all(|p| !p.first_hit(eye, ray, 0.7).is_finite())
        );
    }
    #[test]
    fn clipped_actual_group_chords_match_untouched_neighbor_on_field_seven() {
        // Recreate actual 2km coastal field 7; both group polygons must
        // share the *clipped* profile, even where one full corner lies
        // outside the chart, instead of leaving a thin snow slit.
        use crate::{
            balancing::{Balancing, strata::WorldSeed},
            game::home_base::HomeBase,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let relief = ReliefWorld::new(&profile, &grid, &home).unwrap();
        let strata = StrataWorld::new(&profile).unwrap();
        let excavation = ExcavationWorld::new(profile.abschluss_prozent).unwrap();
        let source = ExcavationSource {
            grid: &grid,
            relief: &relief,
            strata: &strata,
            excavation: &excavation,
        };
        let h = HexId(7);
        let outline = field_outline(&grid, h);
        let mut ctx = FieldContext::new(&source, h);
        ctx.prepare_boundary().unwrap();
        let step = PATCH_M * f64::from(GROUP_PATCHES);
        let lo = outline
            .iter()
            .fold(DVec2::splat(f64::INFINITY), |a, &b| a.min(b));
        let hi = outline
            .iter()
            .fold(DVec2::splat(f64::NEG_INFINITY), |a, &b| a.max(b));
        let mut probes = 0;
        for y in (lo.y / step).floor() as i32..(hi.y / step).ceil() as i32 {
            for x in (lo.x / step).floor() as i32..(hi.x / step).ceil() as i32 {
                let a = DVec2::new(f64::from(x), f64::from(y)) * step;
                let rect = rectangle(a, a + DVec2::splat(step));
                let poly = clipped_rect(&outline, rect[0], rect[2]);
                for side in [1, 2] {
                    let (dx, dy) = SIDES[side];
                    let b = a + DVec2::new(f64::from(dx), f64::from(dy)) * step;
                    let other = clipped_rect(&outline, b, b + DVec2::splat(step));
                    let Some(xy) = clipped_edge(&poly, rect[side], rect[(side + 1) % 4]) else {
                        continue;
                    };
                    if xy[0].distance(xy[1]) >= step - 1e-6 {
                        continue;
                    }
                    let Some(other_xy) = clipped_edge(&other, rect[side], rect[(side + 1) % 4])
                    else {
                        continue;
                    };
                    let left = sampled_chord(&mut ctx, xy, None).unwrap();
                    let right = sampled_chord(&mut ctx, other_xy, None).unwrap();
                    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                        let p = xy[0].lerp(xy[1], t);
                        assert!(
                            left.at(p).unwrap().distance(right.at(p).unwrap()) < 1e-7,
                            "clipped group shared actual chord divergence"
                        );
                        probes += 1;
                    }
                }
            }
        }
        assert!(probes >= 10, "real clipped group evidence");
        eprintln!("E99 actual field7 clipped shared edge probes={probes}");
    }
    /// Real logged flight rays reproduce the dominant coastal false top
    /// ramp and the missing Nadelwald chart/LOD slit (bbfb512). Actual
    /// seed42 thermal offers, reference columns and no drawn fixture mesh.
    #[test]
    fn real_coast_grove_background_rays_follow_physical_stratum_steps() {
        use super::super::{
            excavation::VolumeHit,
            surface_query::{DepthSurface, raycast},
            volume_round::VolumeRound,
        };
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        for (case, center, clear_radius, energy, eye, ray, limit) in [
            (
                "coast1192",
                DVec3::new(0.3704864391728973, -0.2539882619732203, 0.8934370493598359),
                5.8,
                171206746525u64,
                DVec3::new(746.4050230010512, -496.0986805168359, 1797.6036005771005),
                DVec3::new(
                    -0.09193693846464157,
                    -0.829304575920105,
                    -0.5511818528175354,
                ),
                0.95,
            ),
            (
                "grove852",
                DVec3::new(0.0015689092890986518, 0.592613692335071, 0.805485288618381),
                6.133404841525909,
                191455633848u64,
                DVec3::new(10.235908508300781, 1203.714370727539, 1614.5476036071777),
                DVec3::new(-0.758583664894104, -0.6054664254188538, 0.24075143039226532),
                2.0,
            ),
        ] {
            let mut volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
            let mut ledger = Ledger::default();
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: energy,
            };
            let hit = VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center,
                        radius_m: clear_radius,
                    },
                    max_area_m2: None,
                    thermal: Some(thermal),
                },
                thermal,
            };
            let (_, receipt) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
            assert!(receipt.is_some());
            let source = ExcavationSource {
                grid: &grid,
                relief: &volume.relief,
                strata: &volume.strata,
                excavation: &volume.excavation,
            };
            let ray = ray.normalize();
            let physical = raycast(&DepthSurface::new(&grid, &volume), eye, ray, 110.)
                .unwrap()
                .unwrap();
            let wanted = target_patches(
                &grid,
                &volume.excavation,
                eye,
                &BTreeMap::new(),
                Some(&source),
            );
            let owned = wanted
                .values()
                .flat_map(|k| k.iter().copied())
                .collect::<BTreeSet<_>>();
            let mut fields = (0..=((physical.distance_m + 6.) / 2.).ceil() as i32)
                .map(|i| grid.hex_at(eye + ray * (f64::from(i) * 2.)))
                .collect::<BTreeSet<_>>();
            // Include the authoritative hit chart and its actual neighbors
            // even if the ray clips a very narrow corner between probes.
            let hit_hex = grid.hex_at(physical.point);
            fields.insert(hit_hex);
            fields.extend(grid.neighbors(hit_hex).iter().copied());
            let mut nearest = f64::INFINITY;
            let mut tile_count = 0;
            let mut coarse_triangles = 0;
            let mut open = 0;
            let mut open_length = 0.;
            let mut max_open = 0.0f64;
            let mut unmatched = 0;
            let mut overlaps = 0;
            let mut fallback = 0;
            for h in fields {
                let keys = wanted.get(&h).cloned().unwrap_or_default();
                let plan = freeze_coarse_interfaces(
                    &source,
                    h,
                    &keys,
                    coarse_refinements(&source, h, &keys),
                )
                .unwrap();
                tile_count += plan.tiles.len();
                let background = if desired_detail(&grid, h, eye, false, !keys.is_empty()) {
                    partitioned_field_mesh_with_plan(&source, h, &keys, &plan).unwrap()
                } else {
                    far_field_mesh(&source, h, 2).unwrap()
                };
                coarse_triangles +=
                    background.stats.top_triangles + background.stats.wall_triangles;
                open += background.stats.macro_open_edges;
                open_length += background.stats.macro_open_length_m;
                max_open = max_open.max(background.stats.macro_max_open_m);
                unmatched += background.stats.macro_unmatched_segments;
                overlaps += background.stats.macro_overlaps;
                fallback += background.stats.macro_fallbacks;
                if background.stats.macro_open_edges
                    + background.stats.macro_overlaps
                    + background.stats.macro_fallbacks
                    > 0
                {
                    eprintln!(
                        "E99 {case} graph field={h:?} open={} overlaps={} fallback={}",
                        background.stats.macro_open_edges,
                        background.stats.macro_overlaps,
                        background.stats.macro_fallbacks
                    );
                }
                let mut inspect = |mesh: ProbeMesh, key: Option<PatchKey>| {
                    let (t, index) = mesh.hit_index(eye, ray, physical.distance_m + 6., true);
                    if let Some(i) = index.filter(|_| t < nearest) {
                        nearest = t;
                        let point = eye + ray * t;
                        let local = grid.to_local(h, point.normalize());
                        let actual = source.at(point.normalize()).unwrap();
                        let actual_radius = source.bed_radius(point.normalize()).unwrap()
                            + f64::from(actual.total_mm) * 0.001;
                        let tri = mesh.tris[i];
                        eprintln!(
                            "E99 {case} first field={h:?} exact={key:?} t={t:.6} uv={:?} point={point:?} local={local:?} actual_mm={} radial_error={} tri_local_radius={:?} physical={physical:?}",
                            mesh.uv[i],
                            actual.total_mm,
                            point.length() - actual_radius,
                            tri.map(|p| (grid.to_local(h, p.normalize()), p.length())),
                        );
                    }
                };
                inspect(ProbeMesh::new(background), None);
                for k in keys {
                    inspect(
                        ProbeMesh::new(
                            exact_patch_mesh_with_plan(&source, k, &owned, &plan, true).unwrap(),
                        ),
                        Some(k),
                    );
                }
            }
            let error = (nearest - physical.distance_m).abs();
            eprintln!(
                "E99 actual {case} physical={:.6} rendered={nearest:.6} ray_error_m={error:.6} bounded_tiles={tile_count} coarse_tris={coarse_triangles} macro_open_edges={open} macro_open_length={open_length:.9} macro_max_open={max_open:.9} macro_unmatched_input={unmatched} macro_overlaps={overlaps} macro_fallbacks={fallback} removed_m3={:.6}",
                physical.distance_m,
                volume.removed_m3()
            );
            assert!(nearest.is_finite(), "{case} real surface ray still missing");
            assert!(
                error < limit,
                "{case} actual background first contact error {error:.4}m, physical {:.4} vs render {nearest:.4}",
                physical.distance_m
            );
        }
    }
    #[test]
    fn real_seed42_crater_rays_meet_opaque_mixed_lod_walls() {
        use super::super::{excavation::VolumeHit, volume_round::VolumeRound};
        use crate::{
            balancing::{
                Balancing,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ledger = Ledger::default();
        // Actual native 26-Dec ad88767 E105 scene, logged seed, centre and
        // thermal offers. Use the same authoritative heat, not pre-drawn holes.
        let center =
            DVec3::new(0.0880918530412218, 0.5435704105421305, 0.8347281199353616).normalize();
        let r = grid.radius();
        let travel = |d: DVec3, t: DVec3, m: f64| {
            let v = (t - d * d.dot(t)).normalize();
            (d * (m / r).cos() + v * (m / r).sin()).normalize()
        };
        let u = center.any_orthonormal_vector();
        let w = center.cross(u).normalize();
        let mut choices = Vec::new();
        let baseline = volume.strata.baseline(&grid, &volume.relief);
        for i in 0..16 {
            let a = f64::from(i) * std::f64::consts::TAU / 16.;
            let f = u * a.cos() + w * a.sin();
            let col = volume
                .excavation
                .sample_at(&grid, &baseline, travel(center, f, 9.))
                .unwrap();
            let rare = col
                .baseline
                .layers()
                .iter()
                .filter(|l| l.material >= 3)
                .count() as f64;
            choices.push((rare * 3. + col.remaining_m().min(5.), i, f));
        }
        choices.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let heading = choices[0].2;
        // Exact scanner camera in the native b5208d7 fixture; pose sampled
        // before any heat, just like review_volume::choose_plan.
        let scanner_side = center.cross(heading).normalize();
        let focus = travel(center, heading, 8.5);
        let scanner_dir = (focus + scanner_side * (4.0 / r)).normalize();
        let scanner_feet = scanner_dir * volume.outer_radius(&grid, scanner_dir).unwrap();
        let scanner_eye = scanner_feet + scanner_dir * values.bewegung.augenhoehe_m;
        let focus_sample = volume.sample(&grid, focus).unwrap();
        let scanner_target =
            focus * (focus_sample.ground_radius_m + focus_sample.remaining_m * 0.30);
        let scanner_look = (scanner_target - scanner_eye).normalize();
        for (shape, energy) in [
            (
                HitShape::Disc {
                    center,
                    radius_m: 5.8,
                },
                171206746525u64,
            ),
            (
                HitShape::Lane {
                    from: travel(center, heading, 3.8),
                    to: travel(center, heading, 11.8),
                    width_m: 1.8,
                },
                23328000000u64,
            ),
        ] {
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: energy,
            };
            let hit = VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape,
                    max_area_m2: None,
                    thermal: Some(thermal),
                },
                thermal,
            };
            let (_, receipt) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
            assert!(receipt.is_some());
        }
        assert!(volume.sample(&grid, center).unwrap().remaining_m == 0.0);
        let changed = volume
            .excavation
            .depth()
            .changed_keys()
            .collect::<BTreeSet<_>>();
        assert!(changed.len() > 30 && volume.removed_m3() > 500.);
        let side = center.cross(heading).normalize();
        let approach = (-heading * 0.62 + side * 0.78).normalize();
        let cam = travel(center, approach, 6.14);
        let cam_r = volume.outer_radius(&grid, cam).unwrap();
        let outer_eye = cam * (cam_r + values.bewegung.augenhoehe_m);
        let inner_eye =
            center * (volume.outer_radius(&grid, center).unwrap() + values.bewegung.augenhoehe_m);
        let source = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
        let wanted = target_patches(
            &grid,
            &volume.excavation,
            outer_eye,
            &BTreeMap::new(),
            Some(&source),
        );
        let all_owned = wanted
            .values()
            .flat_map(|keys| keys.iter().copied())
            .collect::<BTreeSet<_>>();
        assert!(all_owned.len() <= MAX_FINE_PATCHES && !all_owned.is_empty());
        let mut fields = changed.iter().map(|k| k.hex).collect::<BTreeSet<_>>();
        fields.extend(all_owned.iter().map(|k| k.hex));
        // A ray just outside a boundary-crossing excavation can meet an
        // untouched neighbor, whose ordinary background exists in the real
        // game too. Include that actual renderer field, not a fake sky cap.
        let neighbors = fields
            .iter()
            .flat_map(|&h| grid.neighbors(h).iter().copied())
            .collect::<Vec<_>>();
        fields.extend(neighbors);
        let mut probes = Vec::new();
        let mut coarse_wall_triangles = 0usize;
        for &h in &fields {
            let keys = wanted.get(&h).cloned().unwrap_or_default();
            let plan =
                freeze_coarse_interfaces(&source, h, &keys, coarse_refinements(&source, h, &keys))
                    .unwrap();
            let background = if desired_detail(&grid, h, outer_eye, false, !keys.is_empty()) {
                partitioned_field_mesh_with_plan(&source, h, &keys, &plan).unwrap()
            } else {
                far_field_mesh(&source, h, 2).unwrap()
            };
            coarse_wall_triangles += background.stats.wall_triangles;
            probes.push((h, None, ProbeMesh::new(background)));
            for k in keys {
                probes.push((
                    h,
                    Some(k),
                    ProbeMesh::new(
                        exact_patch_mesh_with_plan(&source, k, &all_owned, &plan, true).unwrap(),
                    ),
                ));
            }
        }
        assert!(
            coarse_wall_triangles > 0,
            "non-owned cut must retain true coarse depth walls"
        );
        let mut checks = 0usize;
        let mut worst = 0.0f64;
        let physical_hit = |eye: DVec3, ray: DVec3| -> Option<f64> {
            for i in 1..=2400 {
                let t = i as f64 * 0.0125;
                let p = eye + ray * t;
                if p.length() <= volume.outer_radius(&grid, p)? {
                    return Some(t);
                }
            }
            None
        };
        // From inside the real cut probe in all azimuths. From the rim probe
        // the far wall (not the lip immediately under the camera). All targets
        // are now truly ice-covered beyond the cleared perimeter, at several
        // actual layer-height fractions, excluding the cut lane opening.
        for (eye, azimuths) in [(inner_eye, 12), (outer_eye, 6)] {
            for i in 0..azimuths {
                let (tangent, angle) = if azimuths == 12 {
                    (u, f64::from(i) * std::f64::consts::TAU / 12.)
                } else {
                    (-approach, (f64::from(i) - 2.5) * 0.13)
                };
                let dir = (tangent * angle.cos() + center.cross(tangent) * angle.sin()).normalize();
                let target = travel(center, dir, 6.65);
                let sample = volume.sample(&grid, target).unwrap();
                if sample.remaining_m < 1.0 {
                    continue;
                }
                for fraction in [0.20, 0.52, 0.84] {
                    let point = target * (sample.ground_radius_m + sample.remaining_m * fraction);
                    let ray = (point - eye).normalize();
                    let Some(physical) = physical_hit(eye, ray) else {
                        panic!("fixture target should be solid")
                    };
                    let at = eye + ray * physical;
                    let h = grid.hex_at(at);
                    assert!(
                        fields.contains(&h),
                        "actual physical hit field {h:?} absent from test renderer set"
                    );
                    let patch = owner_patch(&grid, at.normalize()).unwrap();
                    let rendered = probes
                        .iter()
                        .map(|(_, _, p)| p.first_hit(eye, ray, physical + 3.))
                        .fold(f64::INFINITY, f64::min);
                    if !rendered.is_finite() {
                        // Collect diagnostics on a failure; two-sided output
                        // never counts as passing the front-facing assertion.
                        let nearest = |front| {
                            probes
                                .iter()
                                .map(|(h, k, p)| (*h, *k, p.hit(eye, ray, 30., front)))
                                .min_by(|a, b| a.2.total_cmp(&b.2))
                                .unwrap()
                        };
                        let local = grid.to_local(h, at);
                        let xy = (local / CELL_M).floor();
                        let mut depth_grid = [[0u32; 5]; 5];
                        for dy in -2..=2 {
                            for dx in -2..=2 {
                                depth_grid[(dy + 2) as usize][(dx + 2) as usize] = source
                                    .cell_at(h, xy.x as i32 + dx, xy.y as i32 + dy)
                                    .unwrap()
                                    .total_mm;
                            }
                        }
                        eprintln!(
                            "E99 missing front face: physical={physical:.3} eye={eye:?} ray={ray:?} hit={at:?} hex={h:?} patch={patch:?} owned={} changed={} local={local:?} depth_grid={depth_grid:?} nearest_front={:?} nearest_two_sided={:?}",
                            all_owned.contains(&patch),
                            changed.contains(&patch),
                            nearest(true),
                            nearest(false)
                        );
                    }
                    assert!(
                        rendered.is_finite(),
                        "open sky path through real crater wall az={i}/{azimuths} fraction={fraction}, physical={physical:.3}, hit_patch={patch:?}, exact={}",
                        all_owned.contains(&patch)
                    );
                    let error = (rendered - physical).abs();
                    // The sub-patch LOD is intentionally 0.2/0.4m instead of
                    // exact 2.5cm. Keep a material/geometry bound while
                    // treating *any* sky path as failure, not a visual budget.
                    assert!(
                        error < 1.5,
                        "mixed LOD wall at {rendered:.3}m vs true radial hit {physical:.3}m ({error:.3}m), az={i}/{azimuths} fraction={fraction}"
                    );
                    worst = worst.max(error);
                    checks += 1;
                }
            }
        }
        assert!(checks >= 36, "both rim/inside views must be covered");
        eprintln!(
            "E99 real seed42 crater rays={checks} max_hit_delta_m={worst:.4} volume_m3={:.6} changed={} owned={} exact_changed={} coarse_wall_tris={coarse_wall_triangles}",
            volume.removed_m3(),
            changed.len(),
            all_owned.len(),
            all_owned.intersection(&changed).count()
        );
        // Recreate the visible scanner-specific mixed ownership, not the rim
        // camera's different exact patch selection. Sample the actual pixels
        // along b5208d7 zipper and slit from a 60-degree 1280x720 perspective.
        let scanner_wanted = target_patches(
            &grid,
            &volume.excavation,
            scanner_eye,
            &BTreeMap::new(),
            Some(&source),
        );
        let scanner_owned = scanner_wanted
            .values()
            .flat_map(|k| k.iter().copied())
            .collect::<BTreeSet<_>>();
        assert!(
            scanner_owned.contains(&PatchKey {
                hex: HexId(642),
                x: 17,
                y: -7
            }),
            "near varying actual scanner patch must be exact, not a 0.4m representative"
        );
        assert!(scanner_owned.len() <= MAX_FINE_PATCHES);
        eprintln!(
            "E99 scanner probe eye={scanner_eye:?} feet={scanner_feet:?} look={scanner_look:?} pitch={:.3} owned={} changed_owned={}",
            scanner_look.dot(scanner_dir).asin().to_degrees(),
            scanner_owned.len(),
            scanner_owned.intersection(&changed).count()
        );
        let mut scanner_meshes = Vec::new();
        for &h in &fields {
            let keys = scanner_wanted.get(&h).cloned().unwrap_or_default();
            let plan =
                freeze_coarse_interfaces(&source, h, &keys, coarse_refinements(&source, h, &keys))
                    .unwrap();
            if h == HexId(642) {
                for y in [-7, -8] {
                    let k = PatchKey { hex: h, x: 17, y };
                    assert!(
                        keys.contains(&k) || plan.keys.contains(&k),
                        "actual scanner x27.2m neighbor {k:?} must have represented physical stepped profile"
                    );
                }
            }
            let background = if desired_detail(&grid, h, scanner_eye, false, !keys.is_empty()) {
                partitioned_field_mesh_with_plan(&source, h, &keys, &plan).unwrap()
            } else {
                far_field_mesh(&source, h, 2).unwrap()
            };
            scanner_meshes.push((h, None, ProbeMesh::new(background)));
            for k in keys {
                scanner_meshes.push((
                    h,
                    Some(k),
                    ProbeMesh::new(
                        exact_patch_mesh_with_plan(&source, k, &scanner_owned, &plan, true)
                            .unwrap(),
                    ),
                ));
            }
        }
        // Actual native 50b13d4 screen pixel869/593 hit a relocated
        // representative wall at x27.2m. Use camera's measured ray, not
        // the nominal lens estimate, to assert the real closest surface.
        let ray = DVec3::new(
            -0.39784881472587585,
            -0.22086387872695923,
            -0.8904691934585571,
        )
        .normalize();
        let physical = physical_hit(scanner_eye, ray).unwrap();
        let rendered = scanner_meshes
            .iter()
            .map(|(_, _, p)| p.first_hit(scanner_eye, ray, physical + 2.))
            .fold(f64::INFINITY, f64::min);
        assert!(
            rendered.is_finite() && (rendered - physical).abs() < 0.05,
            "actual scanner near macro edge hit={rendered:.4}, physical={physical:.4}"
        );
        eprintln!(
            "E99 scanner actual measured ray macro_edge_hit_delta_m={:.5}",
            (rendered - physical).abs()
        );
        let right = scanner_look.cross(scanner_dir).normalize();
        let up = right.cross(scanner_look).normalize();
        let scale = (30f64.to_radians()).tan();
        let mut pixels = vec![
            (290., 376.),
            (310., 382.),
            (840., 575.),
            (850., 580.),
            (870., 583.),
            (640., 360.),
        ];
        for (x, y) in [
            (1054., 88.),
            (1027., 175.),
            (1001., 251.),
            (982., 312.),
            (960., 372.),
            (937., 435.),
            (916., 496.),
            (899., 546.),
        ] {
            for dx in [-3., 0., 3.] {
                pixels.push((x + dx, y));
            }
        }
        for (x, y) in pixels {
            let ray = (scanner_look
                + right * ((x + 0.5 - 640.) / 360. * scale)
                + up * ((360. - y - 0.5) / 360. * scale))
                .normalize();
            let nearest = scanner_meshes
                .iter()
                .filter_map(|(h, k, m)| {
                    let (t, i) = m.hit_index(scanner_eye, ray, 20., true);
                    i.map(|i| (*h, *k, m, t, i))
                })
                .min_by(|a, b| a.3.total_cmp(&b.3));
            let Some((h, owner, m, t, i)) = nearest else {
                eprintln!(
                    "E99 scanner pixel {x},{y}: no front mesh; true hit={:?}",
                    physical_hit(scanner_eye, ray)
                );
                continue;
            };
            let p = scanner_eye + ray * t;
            let expected = volume.sample(&grid, p).unwrap();
            let [a, b, c] = m.tris[i];
            let n = (b - a).cross(c - a).normalize();
            let xy = grid.to_local(h, p);
            let key = owner_patch(&grid, p).unwrap();
            let cm = source.at(p).unwrap();
            eprintln!(
                "E99 scanner pixel {x},{y}: t={t:.4} phys={:?} err_r={:.5} face_radial={:.5} uv={:?} hex={h:?} owner={owner:?} actual={key:?} local={xy:?} actual_mm={} actual_top={:?}",
                physical_hit(scanner_eye, ray),
                p.length() - expected.outer_radius_m,
                n.dot(p.normalize()),
                m.uv[i],
                cm.total_mm,
                cm.top()
            );
        }
    }
    #[test]
    fn exact_one_cell_hole_has_four_real_walls_and_background_skips_owned_patch() {
        let f = Flat {
            grid: PlanetGrid::new(100., 1000.),
            hex: HexId(20),
        };
        let key = PatchKey {
            hex: f.hex,
            x: 0,
            y: 0,
        };
        let mesh = exact_patch_mesh(&f, key).unwrap();
        // A single true lower cell influences exactly its 8 high cardinal
        // and diagonal neighbors. Each replaces its existing two-triangle
        // cap with four, not an overlapping extra face. The hole itself
        // and all other cells remain exactly two triangles.
        assert_eq!(
            mesh.stats.top_triangles,
            2 * 64 * 64 + if e227_enabled() { 8 * 2 } else { 0 }
        );
        // high cell's actual remaining 30mm ice + 20mm snow, 2 tris per
        // physical layer slice, one wall at each of four boundaries.
        assert_eq!(mesh.stats.wall_triangles, 4 * 2 * 2);
        let all = partitioned_field_mesh(&f, f.hex, &BTreeSet::new()).unwrap();
        let owned = partitioned_field_mesh(&f, f.hex, &BTreeSet::from([key])).unwrap();
        assert!(all.stats.top_triangles > 0 && owned.stats.top_triangles > 0);
        // Mesh positions inside owned patch are not part of coarse geometry
        // except the exact shared boundary. Verify triangle centroids by
        // converting the actual positions back to field local metres.
        let ids = owned.mesh.indices().unwrap().iter().collect::<Vec<_>>();
        let positions = match owned.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            bevy::mesh::VertexAttributeValues::Float32x3(p) => p,
            _ => panic!("positions"),
        };
        // Verify all projected triangle footprints, not a triangle budget
        // or a centroid that could miss a thin overlapping triangle.
        let inner = rectangle(DVec2::splat(1e-4), DVec2::splat(PATCH_M - 1e-4));
        for tri in ids.chunks_exact(3) {
            let mut poly: Vec<_> = tri
                .iter()
                .map(|&i| {
                    f.grid.to_local(
                        f.hex,
                        DVec3::from_array(positions[i].map(f64::from)) + owned.anchor,
                    )
                })
                .collect();
            for (i, &a) in inner.iter().enumerate() {
                if poly.is_empty() {
                    break;
                }
                let edge = inner[(i + 1) % inner.len()] - a;
                let mut next = Vec::new();
                let mut prev = *poly.last().unwrap();
                let mut dp = cross(edge, prev - a);
                for &p in &poly {
                    let d = cross(edge, p - a);
                    if (dp >= 0.) != (d >= 0.) {
                        next.push(prev + (p - prev) * (dp / (dp - d)));
                    }
                    if d >= 0. {
                        next.push(p);
                    }
                    prev = p;
                    dp = d;
                }
                poly = next;
            }
            let overlap = poly
                .iter()
                .enumerate()
                .map(|(i, &a)| cross(a, poly[(i + 1) % poly.len()]))
                .sum::<f64>()
                .abs()
                * 0.5;
            assert!(
                overlap < 1e-10,
                "coarse triangle overlaps fine-owned patch by {overlap} square metres"
            );
        }
    }
}

// -------------------------- native render ownership ---------------------
// Keep legacy rendering unchanged and isolated. The volume scheduler consumes
// only its independent dirty queue; net/save keep their own authoritative data.
// Hidden staging gives the GPU time to upload new meshes, then swaps a field's
// ownership atomically: never another globe or overlay over excavated cells.
use super::{
    ice::IceWorld,
    overlay::AimedHex,
    streaming::{LiveStreamPlan, StreamKind, StreamLimits, live_view_demands},
};
use crate::{
    session::{GameState, LocalPlayer, Players, SnapshotEpoch, types::PlayerId},
    vehicles::{
        drive::{DriveCameraSet, SmoothFleet},
        fleet::Fleet,
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{light::NotShadowCaster, pbr::MaterialPlugin};
use std::{
    collections::{BTreeMap, VecDeque},
    time::Instant,
};

const NEAR_FIELD_ENTER: f64 = 165.0;
const NEAR_FIELD_EXIT: f64 = 215.0;
const FINE_PATCH_ENTER: f64 = 24.0;
const FINE_PATCH_EXIT: f64 = 32.0;
const MAX_FINE_PATCHES: usize = 64;
// Part of the existing exact cap, not an additional set. A working ground
// vehicle's actually contacting wheels matter more than a distant cut rim.
const MAX_CONTACT_PATCHES: usize = 20;
const STAGE_FRAMES: u64 = 3;
const MAX_FAR_FIELDS_PER_FRAME: usize = 32;
const FRAME_MESH_BUDGET_MS: f64 = 5.0;
// Additional optional *coarse* detail fields only. Fine owners and E109
// current/next support retain their old 64/20 limits and priority.
const MAX_PREFETCH_DETAIL_FIELDS: usize = 2;

pub struct VolumeViewPlugin;
impl Plugin for VolumeViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<VolumeMaterial>::default())
            .init_resource::<VolumeViewState>()
            .init_resource::<DiscoveryMaskAtlas>()
            .init_resource::<DiscoveryMaskRenderStatus>()
            .add_systems(
                Update,
                prepare_discovery_atlas
                    .before(update_volume_view)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                update_volume_view
                    .after(DriveCameraSet)
                    .after(super::strategy_camera_runtime::StrategyCameraSet)
                    .after(super::overlay::aim)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), reset_volume_view_state);
    }
}
#[derive(Component)]
struct VolumeMesh;
/// Exact patch mesh key for independently clipped local water/render effects.
/// Consumers must ignore Visibility::Hidden staging entities.
#[derive(Component, Clone, Copy, Debug)]
pub struct VolumeFineVisible {
    pub key: PatchKey,
}
/// Background field mesh and authoritative completion represented by THIS mesh.
/// Ignore hidden staging; eventual publication changes ownership atomically.
#[derive(Component, Clone, Copy, Debug)]
pub struct VolumeFieldVisible {
    pub hex: HexId,
    pub complete: bool,
}
struct FieldVisual {
    entity: Entity,
    detail: bool,
    owned: BTreeSet<PatchKey>,
    coarse: CoarsePlan,
    complete: bool,
}
struct FieldSwap {
    hex: HexId,
    target_detail: bool,
    target: BTreeSet<PatchKey>,
    // Freeze the exact same coarse owner/resolution plan for every staged
    // exact neighbor and its background; heat may continue while uploading.
    coarse: CoarsePlan,
    complete: bool,
    background: Entity,
    pending: VecDeque<PatchKey>,
    new_patches: BTreeMap<PatchKey, Entity>,
    ready_at: Option<u64>,
}
struct PatchSwap {
    entity: Entity,
    ready_at: u64,
}
#[derive(Resource, Default)]
struct VolumeViewState {
    epoch: Option<u64>,
    frame: u64,
    material: Option<Handle<VolumeMaterial>>,
    tint_fields: Option<Handle<ShaderBuffer>>,
    tint_data: Option<Handle<ShaderBuffer>>,
    tint_ready: bool,
    covered_tint_height: f32,
    discovery_data: Option<Handle<ShaderBuffer>>,
    discovery_key: Option<DiscoveryMaskKey>,
    discovery_words: Vec<u32>,
    discovery_count: usize,
    rich: bool,
    fields: BTreeMap<HexId, FieldVisual>,
    patches: BTreeMap<PatchKey, Entity>,
    wanted: BTreeMap<HexId, BTreeSet<PatchKey>>,
    contact_targets: Vec<PatchKey>,
    primary_contact_targets: BTreeSet<PatchKey>,
    primary_current_targets: BTreeSet<PatchKey>,
    // Only failed/blocked staging attempts are memoized; a fresh actual
    // removal or changed support coverage is always eligible immediately.
    blocked_contact_refresh: Option<(HexId, Option<Entity>, BTreeMap<PatchKey, u64>)>,
    // Coalesced current coarse update must hand a turn back to exact
    // ownership; continuous real heat must not starve that handover.
    contact_ownership_due: BTreeSet<HexId>,
    missing: VecDeque<HexId>,
    dirty_fields: BTreeSet<HexId>,
    dirty_patches: BTreeSet<PatchKey>,
    // Static read sets only for currently active/staged exact patch owners.
    // Reset on SnapshotEpoch; never accumulate departed terrain or affect
    // the existing geometry-selection/contact budget.
    foreign_halos: BTreeMap<PatchKey, BTreeSet<PatchKey>>,
    field_swap: Option<FieldSwap>,
    // Independent one-background refresh, same exact mask and identical
    // frozen exact interfaces. No additional active owners or fine meshes.
    contact_coarse_swap: Option<FieldSwap>,
    patch_swaps: BTreeMap<PatchKey, PatchSwap>,
    focus: Option<DVec3>,
    missing_focus: Option<DVec3>,
    stream: LiveStreamPlan,
    prefetch: BTreeSet<HexId>,
    // Only a speculative LOD upgrade can be canceled on direction/dirty
    // changes. Never cancel current support nor a required exact owner.
    prefetch_swap: Option<(HexId, Entity)>,
}
/// Read-only native-review gate for machine/ground screenshots. A staged
/// replacement is irrelevant until the active detailed field mesh is visible.
/// No request, render-state mutation or change to normal scheduling.
pub(crate) fn review_volume_surface_ready(world: &World, hex: HexId) -> bool {
    let Some(state) = world.get_resource::<VolumeViewState>() else {
        return false;
    };
    let Some(field) = state.fields.get(&hex) else {
        return false;
    };
    field.detail
        && world.get::<Mesh3d>(field.entity).is_some()
        && world
            .get::<Visibility>(field.entity)
            .is_some_and(|v| *v != Visibility::Hidden)
}
/// Opt-in actual runtime probe for the native scanner screenshot. Unlike
/// the CPU fixture it reads the currently published ECS mesh, camera's own
/// computed projection, inherited visibility, and f32 GlobalTransform that
/// Bevy submits to rendering. Also inspect other visible meshes for overlap.
/// No production use, asset mutation or GPU readback.
pub(crate) fn review_scanner_meshes(world: &mut World, frame: u32) {
    use bevy::mesh::VertexAttributeValues;
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_none() {
        return;
    }
    let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
    let scanner = case == "volume:scanner";
    let limit = if scanner { 12.0 } else { 110.0 };
    // Native d0aaec9 captured feature pixels, not a synthetic shape; probe
    // both disconnected plates and genuine wall / ordinary snow controls.
    let flight_pixels: Vec<(f32, f32)> = match case.as_str() {
        "volume:grove:flight" | "volume:biome:nadelwald:flight" => vec![
            (982., 433.),
            (965., 438.),
            (872., 426.),
            (842., 282.),
            (455., 300.),
            (578., 541.),
            (602., 600.),
            (658., 646.),
            (309., 545.),
            (829., 203.),
            (960., 600.),
            (640., 360.),
        ],
        "volume:biome:kuesteninseln:flight" => vec![
            (470., 320.),
            (515., 339.),
            (550., 276.),
            (853., 400.),
            (770., 280.),
            (937., 551.),
            (959., 669.),
            (754., 341.),
            (1089., 501.),
            (451., 575.),
            (915., 234.),
            (494., 407.),
            (640., 360.),
        ],
        "volume:biome:trockenland:flight" => vec![
            (443., 170.),
            (450., 185.),
            (550., 170.),
            (620., 220.),
            (859., 204.),
            (630., 555.),
            (680., 575.),
            (230., 515.),
            (865., 287.),
            (1000., 500.),
            (640., 360.),
        ],
        "volume:biome:pilzwald:flight" => vec![
            (840., 302.),
            (863., 317.),
            (790., 284.),
            (497., 277.),
            (400., 366.),
            (968., 433.),
            (764., 359.),
            (799., 640.),
            (730., 593.),
            (940., 570.),
            (640., 360.),
        ],
        "volume:biome:hochgebirge:flight" | "volume:biome:vulkanregion:flight" => vec![
            (400., 300.),
            (480., 380.),
            (600., 450.),
            (800., 380.),
            (880., 450.),
            (1000., 550.),
            (640., 360.),
        ],
        _ => Vec::new(),
    };
    if !scanner && flight_pixels.is_empty() {
        return;
    }
    let (active_fields, active_patches, staging, dirty) = {
        let state = world.resource::<VolumeViewState>();
        (
            state.fields.len(),
            state.patches.len(),
            state.field_swap.is_some(),
            state.dirty_fields.len() + state.dirty_patches.len(),
        )
    };
    let mut camera_query =
        world.query_filtered::<(&Camera, &GlobalTransform, &Transform), With<MainCamera>>();
    let Ok((camera, camera_global, camera_local)) = camera_query.single(world) else {
        return;
    };
    let Some(size) = camera.logical_viewport_size() else {
        return;
    };
    let origin = world.resource::<WorldOrigin>().0;
    let camera_global = *camera_global;
    let eye = camera_global.translation().as_dvec3() + origin;
    let local_eye = camera_local.translation.as_dvec3() + origin;
    let pixels: Vec<(f32, f32)> = if scanner {
        vec![
            (1057., 90.),
            (1054., 99.),
            (1029., 172.),
            (1021., 210.),
            (1003., 254.),
            (996., 273.),
            (981., 322.),
            (968., 355.),
            (961., 376.),
            (954., 404.),
            (936., 440.),
            (904., 544.),
            (310., 382.),
            (305., 381.),
            (815., 573.),
            (817., 573.),
            (869., 593.),
            (640., 360.),
        ]
    } else {
        flight_pixels
    };
    let rays = pixels
        .into_iter()
        .filter_map(|(x, y)| {
            let pos = Vec2::new((x + 0.5) * size.x / 1280., (y + 0.5) * size.y / 720.);
            camera
                .viewport_to_world(&camera_global, pos)
                .ok()
                .map(|r| ((x, y), r.origin.as_dvec3(), (*r.direction).as_dvec3()))
        })
        .collect::<Vec<_>>();
    // Use actual mesh-relative f32 coordinates to match CPU-side submission.
    let mut q = world.query::<(
        Entity,
        &Mesh3d,
        &GlobalTransform,
        &Visibility,
        Option<&InheritedVisibility>,
        Option<&Name>,
        Has<VolumeMesh>,
        Option<&VolumeFineVisible>,
        Option<&VolumeFieldVisible>,
        Option<&AbsolutePosition>,
    )>();
    let mut counts = BTreeMap::<PatchKey, usize>::new();
    let mut field_counts = BTreeMap::<HexId, usize>::new();
    let mut raw = Vec::new();
    let mut hidden = 0usize;
    let mut max_anchor_error = 0f64;
    for (e, m, t, v, inherited, name, volume, patch, field, absolute) in q.iter(world) {
        let visible = *v != Visibility::Hidden && inherited.is_none_or(|v| v.get());
        if !visible {
            if volume {
                hidden += 1;
            }
            continue;
        }
        if let Some(p) = patch {
            *counts.entry(p.key).or_default() += 1;
        }
        if let Some(f) = field {
            *field_counts.entry(f.hex).or_default() += 1;
        }
        if let Some(p) = absolute {
            if volume {
                max_anchor_error =
                    max_anchor_error.max((t.translation().as_dvec3() + origin - p.0).length());
            }
        }
        // Planet field anchors beyond 120m have no geometry in these 12m
        // scanner rays. Other geometry is included regardless of anchor.
        if volume
            && t.translation()
                .as_dvec3()
                .distance(camera_global.translation().as_dvec3())
                > limit + 100.0
        {
            continue;
        }
        raw.push((
            e,
            m.0.clone(),
            *t,
            name.map(|n| n.as_str().to_string()).unwrap_or_default(),
            volume,
            patch.map(|p| p.key),
            field.map(|f| f.hex),
        ));
    }
    let duplicate_patches = counts.values().filter(|&&n| n != 1).count();
    let duplicate_fields = field_counts.values().filter(|&&n| n != 1).count();
    info!(
        "REVIEW E99 LIVE scene={case} frame={frame} eye={eye:?} local_eye={local_eye:?} viewport={size:?} origin={origin:?} active_fields={active_fields} active_patches={active_patches} visible_unique_fields={} visible_unique_patches={} duplicate_fields={duplicate_fields} duplicate_patches={duplicate_patches} hidden={hidden} staging={staging} dirty={dirty} max_anchor_error_m={max_anchor_error:.7} other_mesh_candidates={}",
        field_counts.len(),
        counts.len(),
        raw.iter().filter(|r| !r.4).count()
    );
    let assets = world.resource::<Assets<Mesh>>();
    let grid = world.resource::<PlanetGrid>();
    let volume = world.resource::<IceWorld>().volume().unwrap();
    let physical_surface = super::surface_query::DepthSurface::new(grid, volume);
    #[derive(Debug)]
    struct Hit {
        t: f64,
        e: Entity,
        name: String,
        volume: bool,
        patch: Option<PatchKey>,
        field: Option<HexId>,
        uv: Option<[f32; 2]>,
        normal: DVec3,
        shade: Option<DVec3>,
    }
    let mut hits = (0..rays.len())
        .map(|_| Vec::<Hit>::new())
        .collect::<Vec<_>>();
    for (e, handle, gt, name, is_volume, patch, field) in raw {
        let Some(mesh) = assets.get(&handle) else {
            continue;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let a = gt.affine();
        let points = positions
            .iter()
            .map(|p| a.transform_point3(Vec3::from_array(*p)).as_dvec3())
            .collect::<Vec<_>>();
        let lo = points
            .iter()
            .copied()
            .fold(DVec3::splat(f64::INFINITY), DVec3::min);
        let hi = points
            .iter()
            .copied()
            .fold(DVec3::splat(f64::NEG_INFINITY), DVec3::max);
        let ids = mesh.indices().map_or_else(
            || (0..points.len()).collect::<Vec<_>>(),
            |i| i.iter().collect(),
        );
        let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(x)) => Some(x),
            _ => None,
        };
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(x)) => Some(x),
            _ => None,
        };
        for (i, (_, from, ray)) in rays.iter().enumerate() {
            // Quick real transformed bounding-box rejection.
            let end = *from + *ray * limit;
            let rlo = from.min(end);
            let rhi = from.max(end);
            if (rhi.cmplt(lo)).any() || (rlo.cmpgt(hi)).any() {
                continue;
            }
            let mut best = None;
            for tri in ids.chunks_exact(3) {
                let a = points[tri[0]];
                let b = points[tri[1]];
                let c = points[tri[2]];
                let e1 = b - a;
                let e2 = c - a;
                let p = ray.cross(e2);
                let det = e1.dot(p);
                if det <= 1e-12 {
                    continue;
                }
                let off = *from - a;
                let u = off.dot(p) / det;
                if !(-1e-8..=1. + 1e-8).contains(&u) {
                    continue;
                }
                let q = off.cross(e1);
                let v = ray.dot(q) / det;
                if v < -1e-8 || u + v > 1. + 1e-8 {
                    continue;
                }
                let t = e2.dot(q) / det;
                if t <= 1e-6 || t > limit || best.as_ref().is_some_and(|h: &Hit| h.t <= t) {
                    continue;
                }
                let shade = normals.map(|n| {
                    let one = DVec3::from_array(n[tri[0]].map(f64::from));
                    let two = DVec3::from_array(n[tri[1]].map(f64::from));
                    let three = DVec3::from_array(n[tri[2]].map(f64::from));
                    gt.rotation()
                        .as_dquat()
                        .mul_vec3(one * (1. - u - v) + two * u + three * v)
                        .normalize_or_zero()
                });
                best = Some(Hit {
                    t,
                    e,
                    name: name.clone(),
                    volume: is_volume,
                    patch,
                    field,
                    uv: uv.map(|x| x[tri[0]]),
                    normal: e1.cross(e2).normalize(),
                    shade,
                });
            }
            if let Some(hit) = best {
                hits[i].push(hit);
            }
        }
    }
    for ((pixel, from, ray), mut h) in rays.into_iter().zip(hits) {
        h.sort_by(|a, b| a.t.total_cmp(&b.t));
        let best = h.iter().find(|h| h.volume);
        let detail = best.map(|b| {
            let p = origin + from + ray * b.t;
            let physical = volume.sample(grid, p).ok();
            let xy = grid.to_local(grid.hex_at(p), p);
            (
                b.t,
                p,
                xy,
                physical.map(|s| (p.length() - s.outer_radius_m, s.remaining_m, s.material)),
                b.normal.dot(p.normalize()),
                b.shade.map(|n| n.dot(p.normalize())),
            )
        });
        let actual = super::surface_query::raycast(&physical_surface, origin + from, ray, limit);
        let error = match (&actual, best) {
            (Ok(Some(real)), Some(rendered)) => Some(rendered.t - real.distance_m),
            _ => None,
        };
        info!(
            "REVIEW E99 LIVE scene={case} pixel={pixel:?} ray={ray:?} terrain={detail:?} actual_contact={actual:?} rendered_minus_physical_m={error:?} nearest={:?}",
            h.iter().take(3).collect::<Vec<_>>()
        );
    }
}
/// Read-only snapshot of the exact location's active render ownership and
/// upload queues. Used by the E109 real tire-shell ray diagnostics to tell
/// coarse geometry from a freshly heated but not yet published exact patch.
#[derive(Debug)]
pub(crate) struct ReviewPatchPublication {
    pub key: PatchKey,
    pub frame: u64,
    pub field: Option<Entity>,
    pub field_detail: bool,
    pub field_owned: bool,
    pub active_patch: Option<Entity>,
    pub patch_visible: bool,
    pub wanted: bool,
    pub dirty_patch: bool,
    pub dirty_field: bool,
    pub patch_stage_ready_at: Option<u64>,
    pub contact_coarse_stage: Option<(HexId, Option<u64>)>,
    pub field_stage: Option<(HexId, usize, Option<u64>, bool, bool)>,
    pub actual_remaining_mm: Option<u32>,
}
pub(crate) fn review_patch_publication(
    world: &World,
    dir: DVec3,
) -> Option<ReviewPatchPublication> {
    let grid = world.get_resource::<PlanetGrid>()?;
    let state = world.get_resource::<VolumeViewState>()?;
    let key = owner_patch(grid, dir.try_normalize()?)?;
    let field = state.fields.get(&key.hex);
    let patch = state.patches.get(&key).copied();
    let actual_remaining_mm = world
        .get_resource::<IceWorld>()
        .and_then(IceWorld::volume)
        .and_then(|v| v.sample(grid, dir).ok())
        .map(|s| (s.remaining_m * 1000.).round() as u32);
    Some(ReviewPatchPublication {
        key,
        frame: state.frame,
        field: field.map(|f| f.entity),
        field_detail: field.is_some_and(|f| f.detail),
        field_owned: field.is_some_and(|f| f.owned.contains(&key)),
        active_patch: patch,
        patch_visible: patch
            .and_then(|e| world.get::<Visibility>(e))
            .is_some_and(|v| *v != Visibility::Hidden),
        wanted: state
            .wanted
            .get(&key.hex)
            .is_some_and(|keys| keys.contains(&key)),
        dirty_patch: state.dirty_patches.contains(&key),
        dirty_field: state.dirty_fields.contains(&key.hex),
        patch_stage_ready_at: state.patch_swaps.get(&key).map(|p| p.ready_at),
        contact_coarse_stage: state
            .contact_coarse_swap
            .as_ref()
            .map(|s| (s.hex, s.ready_at)),
        field_stage: state.field_swap.as_ref().map(|s| {
            (
                s.hex,
                s.pending.len(),
                s.ready_at,
                s.target.contains(&key),
                s.new_patches.contains_key(&key),
            )
        }),
        actual_remaining_mm,
    })
}
/// Rejoin/teleport can move a low camera into a field whose ordinary far
/// mesh is still missing or even above the real ground. Prioritize a
/// single actual detailed background here, rather than queueing it behind
/// unrelated far streaming or a lengthy exact-depth ownership exchange.
fn urgent_ground_field(
    source: &dyn MeshSource,
    eye: DVec3,
    state: &VolumeViewState,
) -> Option<HexId> {
    let grid = source.grid();
    let dir = eye.try_normalize()?;
    let h = grid.hex_at(dir);
    if state.fields.get(&h).is_some_and(|f| f.detail) {
        return None;
    }
    let c = source.at(dir).ok()?;
    let bed = source.bed_radius(dir).unwrap_or_else(|| source.bed(dir).0);
    let actual = bed + f64::from(c.total_mm) / 1000.;
    ((eye.length() - actual).abs() <= 10.0).then_some(h)
}
fn reset_volume_view_state(
    mut state: ResMut<VolumeViewState>,
    mut masks: ResMut<DiscoveryMaskRenderStatus>,
) {
    *state = VolumeViewState::default();
    *masks = DiscoveryMaskRenderStatus::default();
}
fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<VolumeMaterial>,
    data: RenderedMesh,
    origin: &WorldOrigin,
    name: String,
    hidden: bool,
) -> Entity {
    let v = if hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    commands
        .spawn((
            Name::new(name),
            VolumeMesh,
            Mesh3d(meshes.add(data.mesh)),
            MeshMaterial3d(material.clone()),
            AbsolutePosition(data.anchor),
            Transform::from_translation(render_translation(data.anchor, origin.0)),
            v,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ))
        .id()
}
fn publish(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).insert(Visibility::Inherited);
}
fn remove_entity(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).despawn();
}
fn patch_centre(grid: &PlanetGrid, k: PatchKey) -> DVec3 {
    grid.from_local(
        k.hex,
        (DVec2::new(f64::from(k.x), f64::from(k.y)) + DVec2::splat(0.5)) * PATCH_M,
    ) * grid.radius()
}
fn intersects_field(grid: &PlanetGrid, key: PatchKey) -> bool {
    let lo = DVec2::new(f64::from(key.x), f64::from(key.y)) * PATCH_M;
    clipped_rect(
        &field_outline(grid, key.hex),
        lo,
        lo + DVec2::splat(PATCH_M),
    )
    .len()
        >= 3
}
fn sorted_fields(
    grid: &PlanetGrid,
    eye: DVec3,
    ids: impl IntoIterator<Item = HexId>,
) -> Vec<HexId> {
    let up = eye.normalize_or(DVec3::Y);
    let mut ids = ids.into_iter().collect::<Vec<_>>();
    ids.sort_by(|a, b| {
        grid.center(*b)
            .dot(up)
            .total_cmp(&grid.center(*a).dot(up))
            .then_with(|| a.cmp(b))
    });
    ids
}
/// Conservative projected detail metric. A flight camera directly above
/// a cut still sees its footprint; measuring raw distance to the reference
/// sphere lost all fine geometry at 24m, including thick elevated natural
/// ice. Compress radial distance only for LOD selection, not physical range
/// or position. The unchanged hard patch cap and radial term retire these
/// meshes when zoomed high/far enough, with the usual hysteresis.
fn fine_detail_distance(grid: &PlanetGrid, eye: DVec3, target: DVec3) -> f64 {
    let projected = eye.normalize_or(DVec3::Y) * grid.radius();
    let radial = (eye.length() - grid.radius()).abs();
    projected.distance(target).hypot(radial * 0.30)
}
fn patch_fully_cleared(excavation: &ExcavationWorld, key: PatchKey) -> bool {
    excavation.is_complete(key.hex) || excavation.depth().patch_is_fully_finished(key)
}
fn is_cleared_interior(grid: &PlanetGrid, excavation: &ExcavationWorld, key: PatchKey) -> bool {
    patch_fully_cleared(excavation, key)
        && affected_patch_keys(grid, key)
            .into_iter()
            .all(|k| patch_fully_cleared(excavation, k))
}
/// A bounded collision-readable near ring. Eight exact slots at most,
/// with 3.2m enter/4.8m retain hysteresis. Sample real reference columns
/// sparsely, selecting only meaningful physical depth/material changes;
/// there is no invented surface or increase in MAX_FINE_PATCHES.
fn near_physical_guards(
    source: &dyn MeshSource,
    eye: DVec3,
    current: &BTreeMap<PatchKey, Entity>,
) -> Vec<PatchKey> {
    const MAX_GUARD: usize = 8;
    let grid = source.grid();
    let dir = eye.normalize_or(DVec3::Y);
    let Ok(column) = source.at(dir) else {
        return Vec::new();
    };
    let ground = source.bed_radius(dir).unwrap_or_else(|| source.bed(dir).0);
    if (eye.length() - ground - f64::from(column.total_mm) / 1000.).abs() > 5.0 {
        return Vec::new();
    }
    let h = grid.hex_at(dir);
    let local = (grid.to_local(h, dir) / PATCH_M).floor();
    let mut candidates = BTreeSet::new();
    // Across chart boundaries, recover actual neighbor owner instead of
    // assuming the current chart's planar lattice extends indefinitely.
    for dy in -3..=3 {
        for dx in -3..=3 {
            let p = (local + DVec2::new(f64::from(dx) + 0.5, f64::from(dy) + 0.5)) * PATCH_M;
            if let Some(k) = owner_patch(grid, grid.from_local(h, p)) {
                candidates.insert(k);
            }
        }
    }
    let projected = dir * grid.radius();
    let mut guards = Vec::new();
    let n = PATCH_CELLS as i32;
    for k in candidates {
        let distance = projected.distance(patch_centre(grid, k));
        let limit = if current.contains_key(&k) {
            3.0 * PATCH_M
        } else {
            2.0 * PATCH_M
        };
        if distance > limit || !intersects_field(grid, k) {
            continue;
        }
        let gx = i32::from(k.x) * n;
        let gy = i32::from(k.y) * n;
        let mut min = u32::MAX;
        let mut max = 0;
        let mut first = None;
        let mut varies = false;
        'samples: for dy in (0..n).step_by(8).chain(std::iter::once(n - 1)) {
            for dx in (0..n).step_by(8).chain(std::iter::once(n - 1)) {
                let d = grid.from_local(k.hex, cell_center(gx + dx, gy + dy));
                if grid.hex_at_from(k.hex, d) != k.hex {
                    continue;
                }
                let Ok(c) = source.cell_at(k.hex, gx + dx, gy + dy) else {
                    continue;
                };
                min = min.min(c.total_mm);
                max = max.max(c.total_mm);
                let material = c.top().0;
                if max.saturating_sub(min) >= (2. * CELL_M * 1000.) as u32
                    || first.is_some_and(|p| p != material)
                {
                    varies = true;
                    break 'samples;
                }
                first = Some(material);
            }
        }
        if varies {
            guards.push((distance, k));
        }
    }
    guards.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    guards.into_iter().take(MAX_GUARD).map(|(_, k)| k).collect()
}
/// Sample actual support points and a short swept support envelope, not
/// synthetic heat or an adjusted vehicle height. Prewarming near/forward
/// support avoids selecting only the edge of a long freshly cleared lane.
/// Priority 0 is the support centre itself; priority 1 its small footprint;
/// priority 2 is the approaching patch. Actual and shown pose both matter.
fn contact_patch_samples(
    grid: &PlanetGrid,
    pos: DVec3,
    forward: DVec3,
    right: DVec3,
    supports: &[[f64; 2]],
    advance_m: f64,
    out: &mut BTreeMap<PatchKey, u8>,
) {
    for &[x, z] in supports {
        let origin = pos + right * x + forward * z;
        let mut sample = |point: DVec3, rank: u8| {
            if let Some(key) = owner_patch(grid, point.normalize()) {
                out.entry(key)
                    .and_modify(|r| *r = (*r).min(rank))
                    .or_insert(rank);
            }
        };
        sample(origin, 0);
        // Probe a conservative 0.8m-wide contact area, matching the order
        // of a tire footprint; this is only an LOD selection, not physics.
        for dx in [-0.4, 0.4] {
            for dz in [-0.4, 0.4] {
                sample(origin + right * dx + forward * dz, 1);
            }
        }
        if advance_m.abs() > 0.1 {
            let steps = (advance_m.abs() / (PATCH_M * 0.5)).ceil().max(1.) as usize;
            for i in 1..=steps {
                let offset = advance_m * i as f64 / steps as f64;
                sample(origin + forward * offset, 2);
                for dx in [-0.4, 0.4] {
                    sample(origin + forward * offset + right * dx, 3);
                }
            }
        }
    }
}
#[derive(Default)]
struct ContactSelection {
    keys: Vec<PatchKey>,
    primary: BTreeSet<PatchKey>,
    current: BTreeSet<PatchKey>,
}
fn ground_contact_targets(
    grid: &PlanetGrid,
    volume: &super::volume_round::VolumeRound,
    eye: DVec3,
    fleet: Option<&Fleet>,
    smooth: Option<&SmoothFleet>,
) -> ContactSelection {
    let Some(fleet) = fleet else {
        return ContactSelection::default();
    };
    // Only nearby occupied/working real ground machines. A parked fleet or
    // distant machine across the planet must not consume foreground detail.
    let mut nearby = fleet
        .all
        .values()
        .filter_map(|v| {
            let spec = volume.profile.strata.fahrwerk.vehicle(v.kind);
            let distance = v.pos.distance(eye);
            (!v.flying
                && !spec.schwebend
                && (v.working || v.driver.is_some())
                && distance <= FINE_PATCH_EXIT + v.kind.hull_radius_m())
            .then_some((v, spec, distance))
        })
        .collect::<Vec<_>>();
    nearby.sort_by(|(a, _, da), (b, _, db)| {
        da.total_cmp(db)
            .then_with(|| (!a.working).cmp(&(!b.working)))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut targets = BTreeMap::<PatchKey, (u8, usize)>::new();
    let mut primary_raw = BTreeSet::new();
    let mut primary_current = BTreeSet::new();
    for (priority, (v, spec, _)) in nearby.into_iter().take(2).enumerate() {
        let up = v.pos.normalize();
        let forward = crate::vehicles::fleet::tangent(v.forward, up);
        let right = forward.cross(up);
        // At most a few metres/0.75 s beyond actual support, including reverse.
        let advance = (v.speed * 0.75).clamp(-4.8, 4.8);
        let mut candidates = BTreeMap::new();
        contact_patch_samples(
            grid,
            v.pos,
            forward,
            right,
            &spec.aufstand_m,
            advance,
            &mut candidates,
        );
        if let Some(shown) = smooth.and_then(|s| s.0.get(&v.id)) {
            let rotation = shown.rotation();
            contact_patch_samples(
                grid,
                shown.pos,
                (rotation * Vec3::NEG_Z).as_dvec3(),
                (rotation * Vec3::X).as_dvec3(),
                &spec.aufstand_m,
                advance,
                &mut candidates,
            );
        }
        for (k, rank) in candidates {
            if !volume.excavation.is_complete(k.hex) && intersects_field(grid, k) {
                if priority == 0 {
                    primary_raw.insert(k);
                    if rank <= 1 {
                        primary_current.insert(k);
                    }
                }
                let score = (rank, priority);
                targets
                    .entry(k)
                    .and_modify(|r| *r = (*r).min(score))
                    .or_insert(score);
            }
        }
    }
    let mut targets = targets.into_iter().collect::<Vec<_>>();
    targets.sort_by(|(a, ra), (b, rb)| {
        ra.cmp(rb)
            .then_with(|| {
                patch_centre(grid, *a)
                    .distance_squared(eye)
                    .total_cmp(&patch_centre(grid, *b).distance_squared(eye))
            })
            .then_with(|| a.cmp(b))
    });
    // Current physical supports of the closest visible machine and its
    // swept next few metres own most of this existing 20-slot reservation.
    // Do not let a secondary helper consume the lookahead before the
    // visible vehicle reaches the next patch at working velocity.
    let mut selected = targets
        .iter()
        .filter(|(k, _)| primary_raw.contains(k))
        .take(16)
        .map(|(k, _)| *k)
        .collect::<Vec<_>>();
    let extra = targets
        .iter()
        .filter(|(k, _)| !selected.contains(k))
        .take(MAX_CONTACT_PATCHES - selected.len())
        .map(|(k, _)| *k)
        .collect::<Vec<_>>();
    selected.extend(extra);
    let primary = selected
        .iter()
        .filter(|k| primary_raw.contains(k))
        .copied()
        .collect();
    let current = selected
        .iter()
        .filter(|k| primary_current.contains(k))
        .copied()
        .collect();
    ContactSelection {
        keys: selected,
        primary,
        current,
    }
}
/// Separate CPU-tested selection input; production uses actual Fleet poses.
fn target_patches(
    grid: &PlanetGrid,
    excavation: &ExcavationWorld,
    eye: DVec3,
    current: &BTreeMap<PatchKey, Entity>,
    source: Option<&dyn MeshSource>,
) -> BTreeMap<HexId, BTreeSet<PatchKey>> {
    target_patches_guarded(grid, excavation, eye, current, source, &[])
}
/// Sparse *priority* probe, not physical collision or a new raster; only
/// elevated views use it. Four interior corner/edge cuts and the actual
/// neighboring cell expose a deep rim even at a patch boundary.
fn actual_patch_depth_span(source: &dyn MeshSource, key: PatchKey) -> u32 {
    let n = PATCH_CELLS as i32;
    let gx = i32::from(key.x) * n;
    let gy = i32::from(key.y) * n;
    let mut lo = u32::MAX;
    let mut hi = 0;
    let mut edited = false;
    for y in [-1, 0, n / 4, n / 2, 3 * n / 4, n - 1, n] {
        for x in [-1, 0, n / 4, n / 2, 3 * n / 4, n - 1, n] {
            // 5x5 interior samples plus actual outside edge centers; skip
            // redundant full halo scan on a main-thread priority pass.
            if (x == -1 || x == n) && (y != n / 2) || (y == -1 || y == n) && (x != n / 2) {
                continue;
            }
            if let Ok(c) = source.cell_at(key.hex, gx + x, gy + y) {
                lo = lo.min(c.total_mm);
                hi = hi.max(c.total_mm);
                edited |= c.edited;
            }
        }
    }
    if edited { hi.saturating_sub(lo) } else { 0 }
}
fn target_patches_guarded(
    grid: &PlanetGrid,
    excavation: &ExcavationWorld,
    eye: DVec3,
    current: &BTreeMap<PatchKey, Entity>,
    source: Option<&dyn MeshSource>,
    contact_targets: &[PatchKey],
) -> BTreeMap<HexId, BTreeSet<PatchKey>> {
    target_patches_guarded_impl(
        grid,
        excavation,
        eye,
        current,
        source,
        contact_targets,
        e227_enabled(),
    )
}
fn target_patches_guarded_impl(
    grid: &PlanetGrid,
    excavation: &ExcavationWorld,
    eye: DVec3,
    current: &BTreeMap<PatchKey, Entity>,
    source: Option<&dyn MeshSource>,
    contact_targets: &[PatchKey],
    prefer_rim: bool,
) -> BTreeMap<HexId, BTreeSet<PatchKey>> {
    let mut changed = Vec::new();
    for hex in grid.ids() {
        // Field centres outside the near shell cannot contain a close patch.
        // Add actual max field corner distance for large custom hexes.
        let centre = grid.center(hex);
        let half = grid
            .corners(hex)
            .iter()
            .map(|p| p.distance(centre) * grid.radius())
            .fold(0., f64::max);
        if fine_detail_distance(grid, eye, centre * grid.radius())
            > FINE_PATCH_EXIT + half + PATCH_M * 2.
        {
            continue;
        }
        if excavation.is_complete(hex) {
            continue;
        }
        for k in excavation.depth().changed_keys_in_hex(hex) {
            let distance = fine_detail_distance(grid, eye, patch_centre(grid, k));
            let limit = if current.contains_key(&k) {
                FINE_PATCH_EXIT
            } else {
                FINE_PATCH_ENTER
            };
            if distance <= limit {
                // Spend the scarce exact mesh budget on actual cut edges
                // before homogeneous bare interior. Coarse bare bed already
                // uses true generated relief and has no vertical layer wall.
                let rank = if !patch_fully_cleared(excavation, k) {
                    0
                } else if !is_cleared_interior(grid, excavation, k) {
                    1
                } else {
                    2
                };
                changed.push((rank, distance, k));
            }
        }
    }
    changed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let mut selected = contact_targets
        .iter()
        .copied()
        .filter(|&k| !excavation.is_complete(k.hex) && intersects_field(grid, k))
        .take(MAX_CONTACT_PATCHES)
        .collect::<BTreeSet<_>>();
    // Reserve a small part of the existing exact cap for genuinely varying
    // natural columns near the player's eyes/feet, only when we already
    // render a nearby excavation. A 0.4m representative edge is not enough
    // around a real 428mm near-camera stratum discontinuity. A flat patch
    // has no need for this extra detail; remote/flight coverage is unchanged.
    if !changed.is_empty()
        && let Some(source) = source
    {
        selected.extend(
            near_physical_guards(source, eye, current)
                .into_iter()
                .filter(|k| !excavation.is_complete(k.hex)),
        );
    }
    // E227 R3: from a true elevated view the nearest partially melted
    // basin floor used to spend all 64 exact slots (and their halo) before
    // the visibly exposed, metre-deep ring. Preserve E109 contact/guards
    // above, reserve priority for actual steep contour owners first. The
    // frozen mixed-resolution edge machinery already closes their perimeter.
    if prefer_rim && let Some(src) = source {
        let d = eye.normalize_or(DVec3::Y);
        if let Ok(c) = src.at(d) {
            let outer =
                src.bed_radius(d).unwrap_or_else(|| src.bed(d).0) + f64::from(c.total_mm) / 1000.;
            if eye.length() - outer > 5.0 {
                let mut rims = changed
                    .iter()
                    .filter_map(|&(_, dist, k)| {
                        let span = actual_patch_depth_span(src, k);
                        (span >= DEEP_RIM_MM).then_some((std::cmp::Reverse(span / 500), dist, k))
                    })
                    .collect::<Vec<_>>();
                rims.sort_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
                // Reserve at most two thirds of the same cap; keep space for
                // closure halos, naturally varying near guards and contacts.
                let cap = MAX_FINE_PATCHES.min(selected.len() + MAX_FINE_PATCHES * 2 / 3);
                for (_, _, k) in rims {
                    if selected.len() >= cap {
                        break;
                    }
                    selected.insert(k);
                }
            }
        }
    }
    for (_, _, k) in changed {
        // Keep real changed patch + adjacent halo together in the desired
        // set. This leaves any exact/coarse stitching outside the changed
        // region and bounds the sustained GPU mesh footprint.
        let group: Vec<_> = affected_patch_keys(grid, k)
            .into_iter()
            .filter(|&p| !excavation.is_complete(p.hex) && intersects_field(grid, p))
            .collect();
        let extra = group.iter().filter(|p| !selected.contains(*p)).count();
        if selected.len() + extra > MAX_FINE_PATCHES {
            continue;
        }
        selected.extend(group);
    }
    let mut result = BTreeMap::<HexId, BTreeSet<PatchKey>>::new();
    for k in selected {
        result.entry(k.hex).or_default().insert(k);
    }
    result
}
fn desired_detail(grid: &PlanetGrid, hex: HexId, eye: DVec3, old: bool, wanted: bool) -> bool {
    wanted
        || (grid.center(hex) * grid.radius()).distance(eye)
            <= if old {
                NEAR_FIELD_EXIT
            } else {
                NEAR_FIELD_ENTER
            }
}
/// Existing detail eligibility is authoritative for local coverage and exact
/// ownership. Only two extra coarse backgrounds can be prewarmed by flight
/// direction or the second connected player. No second renderer/owner.
fn prefetch_detail_fields(
    grid: &PlanetGrid,
    eye: DVec3,
    stream: &LiveStreamPlan,
) -> BTreeSet<HexId> {
    if !stream.has_movement_or_peer() {
        return BTreeSet::new();
    }
    stream
        .get()
        .into_iter()
        .flat_map(|p| p.order(StreamKind::TerrainDetail).iter().copied())
        .filter(|&h| !desired_detail(grid, h, eye, false, false))
        .take(MAX_PREFETCH_DETAIL_FIELDS)
        .collect()
}
fn stream_detail(
    state: &VolumeViewState,
    grid: &PlanetGrid,
    h: HexId,
    eye: DVec3,
    old: bool,
    wanted: bool,
) -> bool {
    desired_detail(grid, h, eye, old, wanted) || state.prefetch.contains(&h)
}
fn stream_missing(state: &mut VolumeViewState, grid: &PlanetGrid, eye: DVec3) {
    let missing = std::mem::take(&mut state.missing);
    state.missing = if let Some(plan) = state.stream.get() {
        plan.order_missing_background(grid, missing)
    } else {
        sorted_fields(grid, eye, missing)
    }
    .into();
    state.missing_focus = Some(eye);
}
fn stream_rank(state: &VolumeViewState, hex: HexId) -> usize {
    state
        .stream
        .get()
        .and_then(|p| {
            p.order(StreamKind::TerrainDetail)
                .iter()
                .position(|&h| h == hex)
        })
        .unwrap_or(usize::MAX)
}

/// Cancellation is only of a hidden, optional, not-yet-published coarse
/// upgrade. Authoritative dirty notifications (including a depth revision)
/// remain queued. Old active owner/shell is never removed in this helper.
fn cancel_stale_prefetch_swap(
    commands: &mut Commands,
    state: &mut VolumeViewState,
    grid: &PlanetGrid,
    eye: DVec3,
) {
    let Some((hex, entity)) = state.prefetch_swap else {
        return;
    };
    if state
        .field_swap
        .as_ref()
        .is_none_or(|s| s.background != entity || s.hex != hex)
    {
        state.prefetch_swap = None;
        return;
    }
    let old = &state.fields[&hex];
    let wanted = state.wanted.get(&hex).is_some_and(|p| !p.is_empty());
    if !stream_detail(state, grid, hex, eye, old.detail, wanted)
        || state.dirty_fields.contains(&hex)
    {
        let swap = state.field_swap.take().unwrap();
        // A prefetch begins only without fine owners. The existing active
        // coarse owner continues to receive every authoritative dirty field.
        debug_assert!(swap.target.is_empty() && old.owned.is_empty());
        discard_field_swap(commands, swap);
        state.prefetch_swap = None;
    }
}

/// A field exchange publishes all its exact owners together. Never add
/// foreground support slots before excess old slots in other fields retire.
fn field_target_fits(state: &VolumeViewState, hex: HexId, target: &BTreeSet<PatchKey>) -> bool {
    let previous = state.fields.get(&hex).map_or(0, |f| f.owned.len());
    let active = state.patches.len();
    active.saturating_sub(previous) + target.len() <= MAX_FINE_PATCHES.max(active)
}
/// A newly relevant contacting field shouldn't wait behind a distant
/// optional hidden swap. Do not interrupt publication-ready work, another
/// real support field, or a retirement necessary for the hard active cap.
fn unrelated_swap_blocks_contact(state: &VolumeViewState) -> bool {
    let Some(swap) = state.field_swap.as_ref() else {
        return false;
    };
    if swap.ready_at.is_some()
        || swap
            .target
            .iter()
            .any(|k| state.primary_current_targets.contains(k))
    {
        return false;
    }
    let previous = state.fields.get(&swap.hex).map_or(0, |f| f.owned.len());
    if swap.target.len() < previous {
        return false;
    }
    state.primary_current_targets.iter().any(|k| {
        k.hex != swap.hex
            && state
                .fields
                .get(&k.hex)
                .is_some_and(|f| !f.owned.contains(k))
    })
}
/// Current changed unowned support and swept lookahead against the *visible*
/// coarse snapshot, not against a last-refresh wall clock. New real removal
/// or a newly relevant already-changed patch is immediately eligible. A
/// staged background's stamps are only installed when it actually publishes.
fn pending_contact_stamps(
    source: &impl MeshSource,
    state: &VolumeViewState,
    h: HexId,
) -> BTreeMap<PatchKey, u64> {
    let Some(field) = state.fields.get(&h) else {
        return BTreeMap::new();
    };
    if !field.detail || field.complete {
        return BTreeMap::new();
    }
    state
        .primary_contact_targets
        .iter()
        .copied()
        .filter(|k| k.hex == h && !field.owned.contains(k))
        .flat_map(|k| {
            if source.edit_shoulder() {
                super::smooth_edit::dependency_patches(k)
            } else {
                vec![k]
            }
        })
        .filter_map(|k| {
            let rev = source.contact_depth_stamp(k)?;
            (rev != 0 && field.coarse.contact_stamps.get(&k) != Some(&rev)).then_some((k, rev))
        })
        .collect()
}
fn primary_coarse_refresh_field(
    source: &impl MeshSource,
    state: &VolumeViewState,
    eye: DVec3,
) -> Option<HexId> {
    let fields = state
        .primary_contact_targets
        .iter()
        .map(|k| k.hex)
        .collect::<BTreeSet<_>>();
    fields
        .into_iter()
        .filter(|h| state.field_swap.as_ref().is_none_or(|s| s.hex != *h))
        .filter(|h| state.field_swap.is_some() || !state.contact_ownership_due.contains(h))
        .filter(|&h| {
            let pending = pending_contact_stamps(source, state, h);
            if pending.is_empty() {
                return false;
            }
            let blocking = state.field_swap.as_ref().map(|s| s.background);
            !state
                .blocked_contact_refresh
                .as_ref()
                .is_some_and(|(blocked, owner, stamps)| {
                    *blocked == h && *owner == blocking && *stamps == pending
                })
        })
        .min_by(|a, b| {
            let score = |h| {
                let pending = pending_contact_stamps(source, state, h);
                let current = pending
                    .keys()
                    .any(|k| state.primary_current_targets.contains(k));
                let distance = pending
                    .keys()
                    .map(|k| patch_centre(source.grid(), *k).distance_squared(eye))
                    .fold(f64::INFINITY, f64::min);
                (!current, distance)
            };
            let (ar, ad) = score(*a);
            let (br, bd) = score(*b);
            ar.cmp(&br)
                .then_with(|| ad.total_cmp(&bd))
                .then_with(|| a.cmp(b))
        })
}
/// A reserved scheduling turn when the observed actual tyres need an
/// exact owner. Secondary dirty meshes and optional far streaming must
/// not repeatedly consume the one available field-build turn.
fn primary_ownership_urgent(state: &VolumeViewState) -> bool {
    state.field_swap.is_none()
        && state.contact_coarse_swap.is_none()
        && state.primary_current_targets.iter().any(|k| {
            state
                .fields
                .get(&k.hex)
                .is_some_and(|f| !f.complete && !f.owned.contains(k))
                && state
                    .wanted
                    .get(&k.hex)
                    .is_some_and(|keys| keys.contains(k))
        })
}
/// Current authoritative columns, identical old ownership mask. Rebuild
/// only exact patches whose actual frozen coarse interface changed. This
/// is a normal field swap, not an overlapping contact decal.
fn prepare_contact_coarse_refresh(
    source: &impl MeshSource,
    state: &VolumeViewState,
    h: HexId,
) -> Result<(RenderedMesh, CoarsePlan, BTreeSet<PatchKey>), String> {
    let old = &state.fields[&h];
    let coarse = freeze_coarse_interfaces(
        source,
        h,
        &old.owned,
        coarse_refinements_prioritized(source, h, &old.owned, &state.primary_contact_targets),
    )?;
    let rebuild = old
        .owned
        .iter()
        .copied()
        .filter(|&k| {
            (0..4).any(|side| {
                old.coarse.interfaces.get(&(k, side)) != coarse.interfaces.get(&(k, side))
            })
        })
        .collect();
    let data = partitioned_field_mesh_with_plan(source, h, &old.owned, &coarse)?;
    Ok((data, coarse, rebuild))
}
fn discard_field_swap(commands: &mut Commands, swap: FieldSwap) {
    remove_entity(commands, swap.background);
    for (_, e) in swap.new_patches {
        remove_entity(commands, e);
    }
}
fn commit_field_swap(
    commands: &mut Commands,
    state: &mut VolumeViewState,
    grid: &PlanetGrid,
    swap: FieldSwap,
) {
    let h = swap.hex;
    let changed_owned: Vec<_> = state.fields.get(&h).map_or_else(
        || swap.target.iter().copied().collect(),
        |old| {
            old.owned
                .symmetric_difference(&swap.target)
                .copied()
                .collect()
        },
    );
    if let Some(old) = state.fields.remove(&h) {
        remove_entity(commands, old.entity);
        for k in old.owned.difference(&swap.target) {
            if let Some(e) = state.patches.remove(k) {
                remove_entity(commands, e);
            }
            state.dirty_patches.remove(k);
        }
    }
    for (k, e) in swap.new_patches {
        if let Some(old) = state.patches.insert(k, e) {
            remove_entity(commands, old);
        }
        publish(commands, e);
    }
    publish(commands, swap.background);
    state.fields.insert(
        h,
        FieldVisual {
            entity: swap.background,
            detail: swap.target_detail,
            owned: swap.target,
            coarse: swap.coarse,
            complete: swap.complete,
        },
    );
    for k in changed_owned {
        for n in affected_patch_keys(grid, k) {
            if n.hex != h && state.patches.contains_key(&n) {
                state.dirty_patches.insert(n);
            }
        }
    }
}

const TINT_STRIDE: usize = 4;
fn e227_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("EISPLANET_E227_LEGACY").ok().as_deref() != Some("1"))
}
fn ice_optics(sight_m: u16, rich: bool, enabled: bool, max_height: f32) -> Vec4 {
    // All settings local; share the existing persisted graphics sight budget.
    // 0 near metres explicitly disables the feature; cheap caps the optics.
    let (near, tier) = if sight_m == 0 {
        (0., 0.)
    } else if !rich || sight_m <= 35 {
        (8., 0.)
    } else if sight_m <= 70 {
        (16., 1.)
    } else {
        (26., 2.)
    };
    Vec4::new(near, tier, if enabled { 1. } else { 0. }, max_height)
}
const MAX_TINTS_PER_FIELD: usize = 32;
const MAX_TINTS_TOTAL: usize = 4096;
fn nature_tint_rgb(index: usize) -> [f32; 3] {
    if crate::palette::e226_preview_enabled() {
        // Blended on only the same actual E104/E107 tint footprint.
        // No wider radius, new candidates, or altered release/visibility.
        return match index {
            0 => [0.105, 0.295, 0.115], // warm pine meadow
            1 => [0.135, 0.365, 0.19],  // sea-side sage
            2 => [0.40, 0.265, 0.105],  // golden dry soil
            3 => [0.22, 0.28, 0.34],    // cool heather
            4 => [0.13, 0.085, 0.10],   // warm basalt
            _ => [0.22, 0.17, 0.32],    // fungal lilac
        };
    }
    // E92 muted nature palette, linear RGB. Under thin ice this is a subtle
    // tint from an actual near-bare candidate, not an oversized foliage tile.
    match index {
        0 => [0.098, 0.171, 0.138], // sage forest
        1 => [0.165, 0.258, 0.227], // coast
        2 => [0.376, 0.300, 0.168], // ochre dryland
        3 => [0.168, 0.234, 0.287], // highland
        4 => [0.058, 0.078, 0.100], // charcoal volcanic
        _ => [0.119, 0.187, 0.216], // blue fungal loam
    }
}
fn tint_buffers(
    grid: &PlanetGrid,
    tints: Option<&super::nature_view::NatureTints>,
) -> (Vec<u32>, Vec<[f32; 4]>, f32) {
    use super::regrowth::GrowthStage;
    // A native marker owns one gameplay object. Adjacent polygons may need
    // the same optical descriptor, never a second object or rendered mesh.
    // Allocate every native record first so shadows on an adjacent field can
    // never evict a real candidate from the global GPU budget.
    let mut grouped: BTreeMap<HexId, Vec<&super::nature_view::NatureTint>> = BTreeMap::new();
    let mut overflow = Vec::new();
    let mut occupied = 0usize;
    let mut max_height = 0.0_f32;
    let mut fields = vec![0u32; grid.len() * 2];
    let mut data = Vec::new();
    if let Some(tints) = tints {
        for (&hex, entries) in &tints.fields {
            if hex.0 as usize >= grid.len() || occupied >= MAX_TINTS_TOTAL {
                continue;
            }
            let limit = MAX_TINTS_PER_FIELD.min(MAX_TINTS_TOTAL - occupied);
            // Stable presentation order. Prioritize still-covered changes;
            // released GLBs already carry their own authored colors.
            let candidates = entries
                .iter()
                .filter(|e| e.stage == GrowthStage::Tint)
                .chain(entries.iter().filter(|e| e.stage == GrowthStage::Released));
            let records = grouped.entry(hex).or_default();
            for e in candidates {
                if records.len() >= limit {
                    break;
                }
                if !e.ground_pos.is_finite()
                    || !e.ground_normal.is_finite()
                    || e.ground_normal.length_squared() < 1e-12
                    || !e.yaw_rad.is_finite()
                    || !e.footprint_radius_m.is_finite()
                    || e.footprint_radius_m <= 0.
                    || !e.model_height_m.is_finite()
                    || e.model_height_m <= 0.
                    || !e.clearance_radius_m.is_finite()
                    || e.clearance_radius_m <= 0.
                {
                    continue;
                }
                records.push(e);
                occupied += 1;
                // Ground ring plus the lateral component of a leaning object.
                // Conservative even for a warped terrain normal. The nearest
                // point must lie on the finite great-circle edge, not just
                // anywhere on its extended plane.
                let dir = e.ground_pos.normalize_or(e.direction);
                let normal = e.ground_normal.normalize();
                let reach = (e.footprint_radius_m.max(e.clearance_radius_m)
                    + e.model_height_m * normal.cross(dir).length())
                    / e.ground_pos.length().max(1.);
                let corners = grid.corners(hex);
                for (i, &neighbor) in grid.neighbors(hex).iter().enumerate() {
                    let a = corners[i];
                    let b = corners[(i + 1) % corners.len()];
                    let n = a.cross(b).normalize();
                    let signed = dir.dot(n);
                    if signed.abs() > reach {
                        continue;
                    }
                    // Chord bound is conservative (d_chord <= d_arc).
                    let proj = (dir - n * signed).normalize_or(dir);
                    if (a.cross(proj).dot(n) >= 0. && proj.cross(b).dot(n) >= 0.)
                        || dir.distance_squared(a).min(dir.distance_squared(b)) <= reach * reach
                    {
                        overflow.push((neighbor, e));
                    }
                }
            }
        }
        for (h, e) in overflow {
            if occupied == MAX_TINTS_TOTAL {
                break;
            }
            let out = grouped.entry(h).or_default();
            if out.len() < MAX_TINTS_PER_FIELD && !out.iter().any(|old| old.id == e.id) {
                out.push(e);
                occupied += 1;
            }
        }
        for (hex, records) in grouped {
            let start = data.len() / TINT_STRIDE;
            for e in records {
                let color = nature_tint_rgb(e.biome.index());
                data.push([
                    e.ground_pos.x as f32,
                    e.ground_pos.y as f32,
                    e.ground_pos.z as f32,
                    e.clearance_radius_m as f32,
                ]);
                data.push([
                    color[0],
                    color[1],
                    color[2],
                    if e.stage == GrowthStage::Tint {
                        0.48
                    } else {
                        0.67
                    },
                ]);
                let (sin, cos) = e.yaw_rad.sin_cos();
                let n = e.ground_normal.normalize().as_vec3();
                data.push([
                    super::nature_view::nature_masks::packed_kind(e.kind.index(), e.mask_slot),
                    e.footprint_radius_m as f32,
                    e.model_height_m as f32,
                    cos as f32,
                ]);
                data.push([n.x, n.y, n.z, sin as f32]);
                if e.stage == GrowthStage::Tint {
                    max_height = max_height.max(e.model_height_m as f32);
                }
            }
            fields[hex.0 as usize * 2] = start as u32;
            fields[hex.0 as usize * 2 + 1] = (data.len() / TINT_STRIDE - start) as u32;
        }
    }
    if data.is_empty() {
        data = vec![[0.; 4]; TINT_STRIDE];
    }
    (fields, data, max_height)
}

// E200 authored-mask rendering work limits; this is presentation storage,
// not a new game rarity, terrain ownership, or hit/depth setting.
const DISC_MASK_SIDE: usize = 256;
const DISC_MASK_WORDS: usize = DISC_MASK_SIDE * DISC_MASK_SIDE / 4;
const DISC_MASK_COUNT: usize = 7;
const DISC_RECORD_WORDS: usize = 24;
const DISC_COVER_SIDE: usize = 16;
const DISC_COVER_WORDS: usize = 8;
const DISC_HEADER_WORDS: usize = 4;
const MAX_DISC_MASKS: usize = 8;
const MAX_DISC_MASKS_PER_FIELD: usize = 4;
const MAX_DISC_MASK_RECORDS: usize = 128;

#[derive(Resource, Default)]
struct DiscoveryMaskAtlas {
    handles: [Option<Handle<Image>>; DISC_MASK_COUNT],
    words: Vec<u32>,
    buffer: Option<Handle<ShaderBuffer>>,
    ready_bits: u32,
    tile_bits: [[u32; DISC_COVER_WORDS]; DISC_MASK_COUNT],
    revision: u64,
    nature_ready: bool,
}
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryMaskRenderStatus {
    pub world: Option<u64>,
    pub ready_bits: u32,
    pub published_markers: usize,
}
#[derive(Clone, Debug, PartialEq)]
struct DiscoveryMaskKey {
    world: Option<u64>,
    revisions: Vec<(HexId, Option<u128>, bool)>,
    ready_bits: u32,
    atlas_revision: u64,
    near_bits: u32,
    requests: Vec<crate::models::discoveries::DiscoveryProxy>,
}
pub(super) fn authored_alpha_words(image: &Image) -> Result<Vec<u32>, String> {
    use bevy::render::render_resource::TextureFormat;
    let size = image.texture_descriptor.size;
    if size.width != DISC_MASK_SIDE as u32
        || size.height != DISC_MASK_SIDE as u32
        || size.depth_or_array_layers != 1
        || !matches!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        )
    {
        return Err("E200 mask must be the authored 256x256 RGBA image".into());
    }
    let bytes = image
        .data
        .as_ref()
        .filter(|b| b.len() == DISC_MASK_SIDE * DISC_MASK_SIDE * 4)
        .ok_or("E200 actual authored mask CPU pixels missing")?;
    let mut nonzero = 0usize;
    let mut transparent = 0usize;
    for rgba in bytes.chunks_exact(4) {
        if rgba[..3] != [255, 255, 255] {
            return Err("E200 mask RGB not authored white alpha silhouette".into());
        }
        nonzero += usize::from(rgba[3] > 0);
        transparent += usize::from(rgba[3] == 0);
    }
    if nonzero == 0 || transparent == 0 {
        return Err("E200 empty/solid replacement mask rejected".into());
    }
    Ok(bytes
        .chunks_exact(16)
        .map(|p| u32::from_le_bytes([p[3], p[7], p[11], p[15]]))
        .collect())
}
/// Static tile admission covers actual source alpha plus one tile of room
/// for bounded frost blur. Unrelated transparent regions need no E97 query.
pub(super) fn alpha_tile_bits(words: &[u32]) -> [u32; DISC_COVER_WORDS] {
    let mut raw = [0u32; DISC_COVER_WORDS];
    for pixel in 0..DISC_MASK_SIDE * DISC_MASK_SIDE {
        if words
            .get(pixel / 4)
            .is_some_and(|&w| ((w >> ((pixel % 4) * 8)) & 255) > 0)
        {
            let x = (pixel % DISC_MASK_SIDE) * DISC_COVER_SIDE / DISC_MASK_SIDE;
            let y = (pixel / DISC_MASK_SIDE) * DISC_COVER_SIDE / DISC_MASK_SIDE;
            let bit = y * DISC_COVER_SIDE + x;
            raw[bit / 32] |= 1u32 << (bit % 32);
        }
    }
    let mut result = raw;
    for y in 0..DISC_COVER_SIDE {
        for x in 0..DISC_COVER_SIDE {
            let bit = y * DISC_COVER_SIDE + x;
            if raw[bit / 32] & (1u32 << (bit % 32)) == 0 {
                continue;
            }
            for yy in y.saturating_sub(1)..=(y + 1).min(DISC_COVER_SIDE - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(DISC_COVER_SIDE - 1) {
                    let b = yy * DISC_COVER_SIDE + xx;
                    result[b / 32] |= 1u32 << (b % 32);
                }
            }
        }
    }
    result
}
fn prepare_discovery_atlas(
    mut atlas: ResMut<DiscoveryMaskAtlas>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    runtime: Option<Res<super::discovery_runtime::DiscoveryRuntime>>,
    nature: Option<Res<super::nature_view::NatureTints>>,
    server: Option<Res<AssetServer>>,
    images: Option<Res<Assets<Image>>>,
    events: Option<Res<bevy::ecs::message::Messages<AssetEvent<Image>>>>,
    mut cursor: Local<bevy::ecs::message::MessageCursor<AssetEvent<Image>>>,
) {
    // Before any actual covered NatureTint or discovery, bind only a
    // four-byte sentinel. Seven original discovery masks keep fixed offsets.
    if atlas.buffer.is_none() {
        atlas.buffer =
            Some(buffers.add(ShaderBuffer::new(vec![0u32], RenderAssetUsages::default())));
    }
    let altered = events.map_or_else(Vec::new, |ev| {
        cursor
            .read(&ev)
            .filter_map(|e| match *e {
                AssetEvent::Modified { id }
                | AssetEvent::Removed { id }
                | AssetEvent::LoadedWithDependencies { id } => Some(id),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    // Invalidate only actual mask handles, not the many unrelated local
    // terrain/portrait UI assets which may stream during every melt frame.
    for i in 0..DISC_MASK_COUNT {
        if atlas.handles[i]
            .as_ref()
            .is_some_and(|h| altered.contains(&h.id()))
        {
            atlas.ready_bits &= !(1u32 << i);
        }
    }
    let mut changed = false;
    // One static per-model tail, only after the actual covered, authored
    // marker producer has something to show. Preserve all seven original
    // discovery offsets and readiness bits. No second storage bind/pass.
    if !atlas.nature_ready
        && e227_enabled()
        && nature.as_ref().is_some_and(|t| {
            t.fields.values().flatten().any(|e| {
                e.stage == super::regrowth::GrowthStage::Tint && e.mask_slot.is_some()
            })
        })
    {
        if atlas.words.is_empty() {
            atlas.words.resize(DISC_MASK_COUNT * DISC_MASK_WORDS, 0);
        }
        super::nature_view::nature_masks::append_words(&mut atlas.words);
        atlas.nature_ready = true;
        changed = true;
        info!("E227_NATURE_ORIGINAL_MASKS_LOADED immutable_words={} exact_sources=23", super::nature_view::nature_masks::WORDS);
    }
    if runtime.is_none_or(|r| !r.active()) || server.is_none() || images.is_none() {
        if changed { publish_mask_atlas(&mut atlas, &mut buffers); }
        return;
    }
    let (Some(server), Some(images)) = (server, images) else { unreachable!() };
    if atlas.words.is_empty() {
        atlas.words.resize(DISC_MASK_COUNT * DISC_MASK_WORDS, 0);
        changed = true;
    }
    for (i, spec) in crate::models::discoveries::DISCOVERY_ASSETS
        .iter()
        .enumerate()
    {
        let handle = atlas.handles[i]
            .get_or_insert_with(|| {
                server
                    .load_builder()
                    .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
                        s.asset_usage = RenderAssetUsages::MAIN_WORLD;
                        s.is_srgb = false;
                    })
                    .load(spec.mask)
            })
            .clone();
        if !server.is_loaded_with_dependencies(handle.id()) {
            atlas.ready_bits &= !(1u32 << i);
            continue;
        }
        if atlas.ready_bits & (1u32 << i) != 0 {
            continue;
        }
        let Some(image) = images.get(&handle) else {
            continue;
        };
        let Ok(words) = authored_alpha_words(image) else {
            continue;
        };
        atlas.tile_bits[i] = alpha_tile_bits(&words);
        let range = i * DISC_MASK_WORDS..(i + 1) * DISC_MASK_WORDS;
        if atlas.words[range.clone()] != words[..] {
            atlas.words[range].copy_from_slice(&words);
            changed = true;
        }
        atlas.ready_bits |= 1u32 << i;
        info!(
            "DISCOVERY_MASK_LOADED actual_authored_alpha={} words={} slot={i}",
            spec.mask,
            words.len()
        );
    }
    if changed { publish_mask_atlas(&mut atlas, &mut buffers); }
}
fn publish_mask_atlas(atlas: &mut DiscoveryMaskAtlas, buffers: &mut Assets<ShaderBuffer>) {
    atlas.revision = atlas.revision.wrapping_add(1);
    if let Some(mut buf) = atlas.buffer.as_ref().and_then(|h| buffers.get_mut(h)) {
        *buf = ShaderBuffer::new(atlas.words.clone(), RenderAssetUsages::default());
    }
}
/// Exact wetness on E99 top geometry is a boundary/material tag, NOT an
/// "edited column" certificate: a uniformly thinned cap can have wet=0.
/// Sample real quantized E97 columns across each projected tile's corners
/// and centre at the same frozen, ground-relative optical plane used below
/// by the shader. That plane must genuinely lie between real bed and ice
/// top at every sampled ray. The actual rendered fragment also gates cover.
/// No fake edited regions or stale receipt-only surface assumptions.
fn actual_discovery_cover(
    grid: &PlanetGrid,
    round: &super::volume_round::VolumeRound,
    place: &crate::models::discoveries::DiscoveryPlacement,
    cap_m: f64,
    plane_m: f64,
    allow_tiles: &[u32; DISC_COVER_WORDS],
) -> [u32; DISC_COVER_WORDS] {
    let mut result = [0u32; DISC_COVER_WORDS];
    let baseline = round.strata.baseline(grid, &round.relief);
    let valid = |u: f64, v: f64| {
        let p = place.ground
            + (place.rotation
                * Vec3::new(
                    ((u - 0.5) * 2. * place.radius_m) as f32,
                    plane_m as f32,
                    ((v - 0.5) * 2. * place.radius_m) as f32,
                ))
            .as_dvec3();
        let Some(dir) = p.try_normalize() else {
            return false;
        };
        let Ok(col) = round.excavation.sample_at(grid, &baseline, dir) else {
            return false;
        };
        let Some(bed) = round.relief.ground_radius(dir) else {
            return false;
        };
        let remaining = f64::from(col.baseline.remaining_mm(col.cell)) * 0.001;
        let radius = p.length();
        col.removed_m() > 0.
            && remaining > 0.010
            && remaining < cap_m
            && radius > bed + 0.003
            && radius < bed + remaining - 0.003
    };
    for y in 0..DISC_COVER_SIDE {
        for x in 0..DISC_COVER_SIDE {
            let bit = y * DISC_COVER_SIDE + x;
            if allow_tiles[bit / 32] & (1u32 << (bit % 32)) == 0 {
                continue;
            }
            let lo_x = x as f64 / DISC_COVER_SIDE as f64;
            let lo_y = y as f64 / DISC_COVER_SIDE as f64;
            let hi_x = (x + 1) as f64 / DISC_COVER_SIDE as f64;
            let hi_y = (y + 1) as f64 / DISC_COVER_SIDE as f64;
            let points = [
                (lo_x, lo_y),
                (hi_x, lo_y),
                (lo_x, hi_y),
                (hi_x, hi_y),
                ((lo_x + hi_x) * 0.5, (lo_y + hi_y) * 0.5),
            ];
            if points.into_iter().all(|(u, v)| valid(u, v)) {
                let bit = y * DISC_COVER_SIDE + x;
                result[bit / 32] |= 1u32 << (bit % 32);
            }
        }
    }
    result
}
/// Stable structural header: field count, absolute record base, ready bits,
/// total packed record count. Grid pairs are start,count; each is 24 words:
/// 16 actual anchor/radius/quaternion/family words, eight conservative
/// authoritative local cover bitmap words. None of these are new mesh data.

pub(super) fn pack_discovery_masks(
    grid: &PlanetGrid,
    round: &super::volume_round::VolumeRound,
    runtime: &super::discovery_runtime::DiscoveryRuntime,
    layout: &super::discoveries::DiscoveryLayout,
    journal: &super::discoveries::DiscoveryJournal,
    requests: &[crate::models::discoveries::DiscoveryProxy],
    ready_bits: u32,
    tile_bits: &[[u32; DISC_COVER_WORDS]; DISC_MASK_COUNT],
    eye: DVec3,
    near: f64,
) -> (Vec<u32>, usize) {
    use crate::models::discoveries::{DiscoveryPlacement, asset_spec};
    if requests.is_empty()
        || ready_bits == 0
        || !runtime.active()
        || !layout.same_world(round, grid)
        || journal.last_seen_seq() != round.accounting.last_seq()
        || !near.is_finite()
        || near <= 0.
        || !eye.is_finite()
    {
        return (vec![0, 4, 0, 0], 0);
    }
    let mut grouped: BTreeMap<HexId, Vec<[u32; DISC_RECORD_WORDS]>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut unique = 0usize;
    let mut total = 0usize;
    for req in requests.iter().take(MAX_DISC_MASKS) {
        let id = req.placement.id;
        let spec = asset_spec(id.family);
        let slot = id.family as u32;
        if slot >= DISC_MASK_COUNT as u32
            || ready_bits & (1 << slot) == 0
            || req.mask != spec.mask
            || !seen.insert(id)
            || journal.entry(id).is_some()
        {
            continue;
        }
        let Some(site) = layout.site(id) else {
            continue;
        };
        let Ok(place) = DiscoveryPlacement::at(site) else {
            continue;
        };
        if place != req.placement || !site.outline_at(round, grid, eye, near).unwrap_or(false) {
            continue;
        }
        // The shader may only see through the actual locally thin cap, not
        // all of a larger discovery's world-defined detection allowance.
        let Some(margin) = runtime
            .outline_cover_for(id.family)
            .filter(|m| m.is_finite() && *m > 0.)
        else {
            continue;
        };
        // A site starts with a measured minimum actual buried cover. Never
        // approve even a naturally thin, untouched initial envelope.
        let margin = margin
            .min(0.8)
            .min(site.initial_sample_min_m - place.height_m - 0.012);
        if margin <= 0. {
            continue;
        }
        // A single actual ground-relative plane per marker keeps the
        // footprint coherent over all fragments. As real cover is removed,
        // select a bounded inner slice; a ring can remain covered even when
        // the root is bare, but its plane must still pass actual per-tile
        // bed/ice bounds. This is an optical approximation, never geometry.
        let Ok(root) = round.sample(grid, site.direction) else {
            continue;
        };
        let root_up = site.direction.dot(place.normal).max(0.);
        let plane =
            (place.height_m * 0.56).min((root.remaining_m * root_up * 0.55).max(0.012)) as f32;
        let coverage = actual_discovery_cover(
            grid,
            round,
            &place,
            place.height_m + margin,
            f64::from(plane),
            &tile_bits[slot as usize],
        );
        if coverage.iter().all(|&bits| bits == 0) {
            continue;
        }
        let q = place.rotation.inverse().to_array();
        let mut words = [0u32; DISC_RECORD_WORDS];
        let f = [
            place.ground.x as f32,
            place.ground.y as f32,
            place.ground.z as f32,
            place.radius_m as f32,
            place.normal.x as f32,
            place.normal.y as f32,
            place.normal.z as f32,
            place.height_m as f32,
            q[0],
            q[1],
            q[2],
            q[3],
            margin as f32,
        ];
        if f.iter().any(|v| !v.is_finite()) || place.radius_m <= 0. || place.height_m <= 0. {
            continue;
        }
        for (i, v) in f.into_iter().enumerate() {
            words[i] = v.to_bits();
        }
        words[13] = slot;
        words[14] = plane.to_bits();
        words[16..24].copy_from_slice(&coverage);
        let mut emitted = false;
        // E199's actual tilted reference footprint defines the overlapped
        // fields. Chart ownership changes do not create a second object.
        for &hex in &site.fields {
            if hex.0 as usize >= grid.len() || total >= MAX_DISC_MASK_RECORDS {
                continue;
            }
            let out = grouped.entry(hex).or_default();
            if out.len() >= MAX_DISC_MASKS_PER_FIELD {
                continue;
            }
            out.push(words);
            total += 1;
            emitted = true;
        }
        unique += usize::from(emitted);
    }
    if unique == 0 {
        return (vec![0, 4, 0, 0], 0);
    }
    let base = DISC_HEADER_WORDS + grid.len() * 2;
    let mut data = vec![0u32; base];
    data[..DISC_HEADER_WORDS].copy_from_slice(&[
        grid.len() as u32,
        base as u32,
        ready_bits,
        total as u32,
    ]);
    let mut index = 0usize;
    for (hex, records) in grouped {
        let at = DISC_HEADER_WORDS + hex.0 as usize * 2;
        data[at] = index as u32;
        data[at + 1] = records.len() as u32;
        for r in records {
            data.extend(r);
            index += 1;
        }
    }
    (data, unique)
}

/// The renderer's own dirty stream, shared by actual host edits and guest
/// updates. Keep the existing coarse/ownership invalidation unchanged; add
/// the dependent normal halo only for exact owners which can be published.
fn invalidate_depth_meshes(
    source: &ExcavationSource,
    state: &mut VolumeViewState,
    dirty: &BTreeSet<PatchKey>,
) {
    let grid = source.grid;
    if dirty.is_empty() {
        return;
    }
    let active_or_staged = state
        .patches
        .keys()
        .copied()
        .chain(
            state
                .field_swap
                .iter()
                .flat_map(|s| s.target.iter().copied()),
        )
        .chain(
            state
                .contact_coarse_swap
                .iter()
                .flat_map(|s| s.target.iter().copied()),
        )
        .collect::<BTreeSet<_>>();
    state
        .foreign_halos
        .retain(|key, _| active_or_staged.contains(key));
    for &key in dirty {
        if source.continuous_fan() {
            for neighbor in affected_patch_keys(grid, key)
                .into_iter()
                .filter(|n| n.hex != key.hex)
            {
                if state.fields.contains_key(&neighbor.hex) {
                    state.dirty_fields.insert(neighbor.hex);
                }
            }
        }
        let own = state
            .fields
            .get(&key.hex)
            .is_some_and(|f| f.owned.contains(&key));
        if !own
            || (source.edit_shoulder()
                && state.fields.get(&key.hex).is_some_and(|f| {
                    super::smooth_edit::dependency_patches(key)
                        .into_iter()
                        .any(|k| !f.owned.contains(&k))
                }))
        {
            state.dirty_fields.insert(key.hex);
        }
        state.dirty_patches.extend(
            affected_depth_patch_keys(grid, key)
                .into_iter()
                .filter(|neighbor| active_or_staged.contains(neighbor)),
        );
    }
    // For a rotated chart edge the dependency is not necessarily a simple
    // offset in the changed chart. Read the actual fixed stencil once per
    // active/staged patch, and queue only candidates that really read an
    // affected foreign key; no new visible/hidden meshes or mesh jobs here.
    for key in active_or_staged {
        if !dirty.iter().any(|d| d.hex != key.hex) || state.dirty_patches.contains(&key) {
            continue;
        }
        let sources = state
            .foreign_halos
            .entry(key)
            .or_insert_with(|| foreign_halo_sources(source, key));
        if !sources.is_disjoint(dirty) {
            state.dirty_patches.insert(key);
        }
    }
}

/// Every staged exact replacement preserves the previous visible owner
/// until the existing upload dwell expires. The normal halo uses this
/// same publication path (including actual E109 support priorities).
fn publish_ready_patch_swaps(commands: &mut Commands, state: &mut VolumeViewState, frame: u64) {
    let ready: Vec<_> = state
        .patch_swaps
        .iter()
        .filter(|(_, s)| s.ready_at <= frame)
        .map(|(&k, _)| k)
        .collect();
    for k in ready {
        let s = state.patch_swaps.remove(&k).unwrap();
        let still_owned = state
            .fields
            .get(&k.hex)
            .is_some_and(|f| f.owned.contains(&k));
        if still_owned {
            if let Some(old) = state.patches.insert(k, s.entity) {
                remove_entity(commands, old);
            }
            publish(commands, s.entity);
        } else {
            remove_entity(commands, s.entity);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_volume_view(
    mut commands: Commands,
    grid: Option<Res<PlanetGrid>>,
    mut ice: Option<ResMut<IceWorld>>,
    epoch: Res<SnapshotEpoch>,
    aimed: Res<AimedHex>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    existing: Query<Entity, With<VolumeMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<VolumeMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    nature_tints: Option<Res<super::nature_view::NatureTints>>,
    fleet: Option<Res<Fleet>>,
    smooth: Option<Res<SmoothFleet>>,
    mut state: ResMut<VolumeViewState>,
    stream_inputs: (
        Option<Res<crate::preferences::Preferences>>,
        Option<Res<LocalPlayer>>,
        Option<Res<Players>>,
        Option<Res<super::strategy_camera_runtime::StrategyCameraRuntime>>,
        Option<Res<super::discovery_runtime::DiscoveryRuntime>>,
        Option<Res<super::discoveries::DiscoveryLayout>>,
        Option<Res<super::discoveries::DiscoveryJournal>>,
        Option<Res<crate::models::discoveries::DiscoveryVisualState>>,
        Res<DiscoveryMaskAtlas>,
        ResMut<DiscoveryMaskRenderStatus>,
    ),
) {
    let (
        prefs,
        local,
        players,
        strategy,
        discovery_runtime,
        discovery_layout,
        discovery_journal,
        discovery_visual,
        atlas,
        mut mask_status,
    ) = stream_inputs;
    let sight = prefs.as_ref().map_or(35, |p| p.graphics.sight_m);
    let (Some(grid), Some(ice)) = (grid, ice.as_deref_mut()) else {
        return;
    };
    let Some(volume) = ice.volume_mut() else {
        if state.epoch.is_some() {
            for e in &existing {
                remove_entity(&mut commands, e);
            }
            *state = VolumeViewState::default();
        }
        return;
    };
    let Ok(cam) = camera.single() else {
        return;
    };
    let eye = origin.absolute(cam.translation);
    let frame_start = Instant::now();
    if state.epoch != Some(epoch.0) {
        for e in &existing {
            remove_entity(&mut commands, e);
        }
        *state = VolumeViewState::default();
        state.epoch = Some(epoch.0);
        let rich = std::env::var("EISPLANET_E99_CHEAP").ok().as_deref() != Some("1");
        let (field_data, tint_data, max_height) = tint_buffers(&grid, nature_tints.as_deref());
        let field_buffer = buffers.add(ShaderBuffer::new(field_data, RenderAssetUsages::default()));
        let data_buffer = buffers.add(ShaderBuffer::new(tint_data, RenderAssetUsages::default()));
        let discovery_words = vec![0u32, 4, 0, 0];
        let discovery_buffer = buffers.add(ShaderBuffer::new(
            discovery_words.clone(),
            RenderAssetUsages::default(),
        ));
        let Some(alpha_buffer) = atlas.buffer.clone() else {
            return;
        };
        state.discovery_data = Some(discovery_buffer.clone());
        state.discovery_words = discovery_words;
        state.material = Some(materials.add(volume_material(
            rich,
            aimed.0,
            volume.profile.strata.bewuchs.toenung_rest_m as f32,
            ice_optics(sight, rich, e227_enabled(), max_height),
            field_buffer.clone(),
            data_buffer.clone(),
            discovery_buffer,
            alpha_buffer,
        )));
        state.covered_tint_height = max_height;
        state.rich = rich;
        state.tint_fields = Some(field_buffer);
        state.tint_data = Some(data_buffer);
        state.tint_ready = true;
        state.missing = sorted_fields(&grid, eye, grid.ids()).into();
        state.missing_focus = Some(eye);
    }
    let views = super::streaming::live_view_demands_with_strategy(
        eye,
        local.as_deref().map_or(PlayerId::HOST, |p| p.0),
        players.as_deref(),
        fleet.as_deref(),
        f64::from(sight.max(35)),
        epoch.0,
        strategy.as_deref(),
    );
    let stream_changed = state
        .stream
        .refresh(&grid, epoch.0, &views, StreamLimits::default());
    if stream_changed {
        state.prefetch = prefetch_detail_fields(&grid, eye, &state.stream);
    }
    state.frame = state.frame.wrapping_add(1);
    let frame = state.frame;
    let material = state.material.as_ref().unwrap().clone();

    if !state.tint_ready || nature_tints.as_ref().is_some_and(|t| t.is_changed()) {
        let (fields, data, max_height) = tint_buffers(&grid, nature_tints.as_deref());
        if let (Some(f), Some(d)) = (state.tint_fields.as_ref(), state.tint_data.as_ref()) {
            if let Some(mut buf) = buffers.get_mut(f) {
                *buf = ShaderBuffer::new(fields, RenderAssetUsages::default());
            }
            if let Some(mut buf) = buffers.get_mut(d) {
                *buf = ShaderBuffer::new(data, RenderAssetUsages::default());
            }
            state.tint_ready = true;
            state.covered_tint_height = max_height;
        }
    }
    let optics = ice_optics(sight, state.rich, e227_enabled(), state.covered_tint_height);
    let discovery_world = discovery_layout
        .as_ref()
        .filter(|l| {
            l.same_world(volume, &grid) && discovery_runtime.as_ref().is_some_and(|r| r.active())
        })
        .map(|l| l.world);
    let confirmed = discovery_journal
        .as_ref()
        .is_some_and(|j| j.last_seen_seq() == volume.accounting.last_seq());
    let requests =
        if e227_enabled() && atlas.ready_bits != 0 && discovery_world.is_some() && confirmed {
            discovery_visual.as_ref().map_or_else(Vec::new, |v| {
                v.near_mask_requests
                    .iter()
                    .copied()
                    .take(MAX_DISC_MASKS)
                    .collect()
            })
        } else {
            Vec::new()
        };
    // Actual monotonic per-field removed material totals are the local
    // geometry revision; unrelated heat/receipts never re-sample masks.
    let mut relevant = BTreeSet::new();
    if let Some(layout) = discovery_layout.as_ref() {
        for req in &requests {
            if let Some(site) = layout.site(req.placement.id) {
                relevant.extend(site.fields.iter().copied());
            }
        }
    }
    let revisions = relevant
        .into_iter()
        .map(|h| {
            (
                h,
                volume
                    .excavation
                    .field(h)
                    .map(|f| f.removed_mm_cells.iter().map(|&v| u128::from(v)).sum()),
                volume.excavation.is_complete(h),
            )
        })
        .collect();
    let key = DiscoveryMaskKey {
        world: discovery_world,
        revisions,
        ready_bits: if requests.is_empty() {
            0
        } else {
            atlas.ready_bits
        },
        atlas_revision: if requests.is_empty() {
            0
        } else {
            atlas.revision
        },
        near_bits: optics.x.to_bits(),
        requests,
    };
    if state.discovery_key.as_ref() != Some(&key) {
        let (words, count) = match (
            discovery_runtime.as_deref(),
            discovery_layout.as_deref(),
            discovery_journal.as_deref(),
        ) {
            (Some(rt), Some(layout), Some(journal)) => pack_discovery_masks(
                &grid,
                volume,
                rt,
                layout,
                journal,
                &key.requests,
                key.ready_bits,
                &atlas.tile_bits,
                eye,
                f64::from(optics.x),
            ),
            _ => (vec![0, 4, 0, 0], 0),
        };
        if state.discovery_words != words {
            if let Some(mut buf) = state
                .discovery_data
                .as_ref()
                .and_then(|h| buffers.get_mut(h))
            {
                *buf = ShaderBuffer::new(words.clone(), RenderAssetUsages::default());
                state.discovery_words = words;
            }
        }
        state.discovery_count = count;
        state.discovery_key = Some(key);
    }
    let status = DiscoveryMaskRenderStatus {
        world: discovery_world,
        ready_bits: atlas.ready_bits,
        published_markers: state.discovery_count,
    };
    if *mask_status != status {
        *mask_status = status;
    }
    let aim = aimed.0.map_or(-1., |h| h.0 as f32);
    if materials
        .get(&material)
        .is_some_and(|m| m.extension.params.y != aim || m.extension.ice_optics != optics)
    {
        if let Some(mut m) = materials.get_mut(&material) {
            m.extension.params.y = aim;
            m.extension.ice_optics = optics;
        }
    }
    // Rendering receives its own independent set; it may never drain net_dirty.
    let dirty = std::mem::take(&mut volume.render_dirty);
    let fields = std::mem::take(&mut volume.render_dirty_fields);
    let source = ExcavationSource {
        grid: &grid,
        relief: &volume.relief,
        strata: &volume.strata,
        excavation: &volume.excavation,
    };
    let changed = !dirty.is_empty() || !fields.is_empty();
    invalidate_depth_meshes(&source, &mut state, &dirty);
    for h in fields {
        // An ordinary exact patch update needs no far mesh rebuild. A field
        // completion or an edit not yet fine-owned does.
        if state
            .fields
            .get(&h)
            .is_none_or(|f| f.complete != volume.excavation.is_complete(h) || f.owned.is_empty())
        {
            state.dirty_fields.insert(h);
        }
    }
    let contact_selection =
        ground_contact_targets(&grid, volume, eye, fleet.as_deref(), smooth.as_deref());
    let contact_targets = contact_selection.keys;
    state.primary_contact_targets = contact_selection.primary;
    state.primary_current_targets = contact_selection.current;
    {
        let current_fields = state
            .primary_current_targets
            .iter()
            .map(|k| k.hex)
            .collect::<BTreeSet<_>>();
        state
            .contact_ownership_due
            .retain(|h| current_fields.contains(h));
    }
    let contacts_changed = state.contact_targets.len() != contact_targets.len()
        || contact_targets
            .iter()
            .any(|k| !state.contact_targets.contains(k));
    if changed || contacts_changed || state.focus.is_none_or(|p| p.distance(eye) > 1.0) {
        state.wanted = target_patches_guarded(
            &grid,
            &volume.excavation,
            eye,
            &state.patches,
            Some(&source),
            &contact_targets,
        );
        state.focus = Some(eye);
    }
    // Priority order can change without altering ownership; do not rebuild
    // the whole selection just because two nearby tires swap distance order.
    state.contact_targets = contact_targets;
    if stream_changed || state.missing_focus.is_none_or(|p| p.distance(eye) > 25.0) {
        stream_missing(&mut state, &grid, eye);
    }
    // Actual field dirty notifications above invalidate speculative staged
    // results BEFORE the ordinary dwell/publication below.
    cancel_stale_prefetch_swap(&mut commands, &mut state, &grid, eye);
    if state
        .contact_coarse_swap
        .as_ref()
        .and_then(|s| s.ready_at)
        .is_some_and(|t| t <= frame)
    {
        let refresh = state.contact_coarse_swap.take().unwrap();
        let valid = state.fields.get(&refresh.hex).is_some_and(|f| {
            f.owned == refresh.target
                && volume.excavation.is_complete(refresh.hex) == refresh.complete
        }) && state
            .field_swap
            .as_ref()
            .is_none_or(|s| s.hex != refresh.hex);
        if valid {
            let h = refresh.hex;
            if state
                .primary_current_targets
                .iter()
                .any(|k| k.hex == h && !refresh.target.contains(k))
            {
                state.contact_ownership_due.insert(h);
            }
            commit_field_swap(&mut commands, &mut state, &grid, refresh);
        } else {
            state.dirty_fields.insert(refresh.hex);
            discard_field_swap(&mut commands, refresh);
        }
    }
    // Atomic publish after hidden GPU upload dwell. No z-fighting or
    // missing hole shell introduced by an in-between ownership frame.
    if state
        .field_swap
        .as_ref()
        .and_then(|s| s.ready_at)
        .is_some_and(|t| t <= frame)
    {
        let swap = state.field_swap.take().unwrap();
        commit_field_swap(&mut commands, &mut state, &grid, swap);
    }
    publish_ready_patch_swaps(&mut commands, &mut state, frame);

    // Low-altitude rejoin/large movement: never leave the camera's own
    // physical field behind the generic far-mesh queue. The original boot
    // case built detail only when the entire map was empty; a late target
    // could remain a coarse plane above the player for seconds. Build at
    // most ONE actual background now, and skip optional work this frame.
    if let Some(h) = urgent_ground_field(&source, eye, &state) {
        if state.field_swap.as_ref().is_some_and(|s| {
            s.hex == h && s.target_detail && s.target.is_empty() && s.pending.is_empty()
        }) {
            // Old far entity remains visible until normal atomic publish.
            return;
        }
        if state.fields.get(&h).is_none_or(|f| f.owned.is_empty()) {
            if let Some(swap) = state.field_swap.take() {
                // Only discard the hidden staging entities. All active
                // owners stay visible. Preserve dirtiness of the aborted
                // target including exact patches built before interruption.
                let other = swap.hex;
                let old_owned = state
                    .fields
                    .get(&other)
                    .map(|f| f.owned.clone())
                    .unwrap_or_default();
                state.dirty_fields.insert(other);
                state.dirty_patches.extend(old_owned);
                discard_field_swap(&mut commands, swap);
            }
            let no_fine = BTreeSet::new();
            let coarse = coarse_refinements(&source, h, &no_fine);
            match partitioned_field_mesh_with_plan(&source, h, &no_fine, &coarse) {
                Ok(data) => {
                    let old_exists = state.fields.contains_key(&h);
                    let complete = volume.excavation.is_complete(h);
                    let entity = spawn_mesh(
                        &mut commands,
                        &mut meshes,
                        &material,
                        data,
                        &origin,
                        format!("Volumenfeld {}", h.0),
                        old_exists,
                    );
                    commands
                        .entity(entity)
                        .insert(VolumeFieldVisible { hex: h, complete });
                    state.missing.retain(|&k| k != h);
                    state.dirty_fields.remove(&h);
                    if old_exists {
                        state.field_swap = Some(FieldSwap {
                            hex: h,
                            target_detail: true,
                            target: no_fine,
                            coarse,
                            complete,
                            background: entity,
                            pending: VecDeque::new(),
                            new_patches: BTreeMap::new(),
                            ready_at: Some(frame + STAGE_FRAMES),
                        });
                    } else {
                        state.fields.insert(
                            h,
                            FieldVisual {
                                entity,
                                detail: true,
                                owned: no_fine,
                                coarse,
                                complete,
                            },
                        );
                    }
                    if std::env::var_os("EISPLANET_REVIEW_PNG").is_some() {
                        info!(
                            "REVIEW E99 urgent ground field={} old_far={} staged={} active_fields={}",
                            h.0,
                            old_exists,
                            old_exists,
                            state.fields.len()
                        );
                    }
                }
                Err(error) => warn!("E99 Lokales Volumenfeld {}: {error}", h.0),
            }
            // Existing target exact ownership follows the usual staged
            // scheduler as soon as the real local background is usable.
            return;
        }
    }

    // Current primary support coarse refresh can run independently of a
    // field12/helper reownership if its actual exact interface is unchanged.
    // It is one hidden replacement background, published atomically under its
    // existing mask; retained fine geometry remains the same.
    if state.contact_coarse_swap.is_none() {
        if let Some(h) = primary_coarse_refresh_field(&source, &state, eye) {
            match prepare_contact_coarse_refresh(&source, &state, h) {
                Ok((data, coarse, mut rebuild)) => {
                    let independent = rebuild.is_empty();
                    let can_start = independent
                        || state.field_swap.is_none()
                        || unrelated_swap_blocks_contact(&state);
                    if can_start {
                        if !independent {
                            if let Some(swap) = state.field_swap.take() {
                                let old_owned = state
                                    .fields
                                    .get(&swap.hex)
                                    .map(|f| f.owned.clone())
                                    .unwrap_or_default();
                                state.dirty_fields.insert(swap.hex);
                                state.dirty_patches.extend(old_owned);
                                discard_field_swap(&mut commands, swap);
                            }
                        }
                        let old_owned = state.fields[&h].owned.clone();
                        let complete = volume.excavation.is_complete(h);
                        // A pending exact patch with a changed coarse seam must
                        // be replaced with this same frozen interface.
                        let cancelled = state
                            .patch_swaps
                            .keys()
                            .filter(|k| k.hex == h && rebuild.contains(k))
                            .copied()
                            .collect::<Vec<_>>();
                        for k in cancelled {
                            let p = state.patch_swaps.remove(&k).unwrap();
                            remove_entity(&mut commands, p.entity);
                            rebuild.insert(k);
                        }
                        let bg = spawn_mesh(
                            &mut commands,
                            &mut meshes,
                            &material,
                            data,
                            &origin,
                            format!("Volumenfeld {}", h.0),
                            true,
                        );
                        commands
                            .entity(bg)
                            .insert(VolumeFieldVisible { hex: h, complete });
                        state.blocked_contact_refresh = None;
                        state.dirty_fields.remove(&h);
                        let mut pending = rebuild.into_iter().collect::<Vec<_>>();
                        pending.sort_by(|a, b| {
                            patch_centre(&grid, *a)
                                .distance_squared(eye)
                                .total_cmp(&patch_centre(&grid, *b).distance_squared(eye))
                        });
                        let ready_at = pending.is_empty().then_some(frame + STAGE_FRAMES);
                        if std::env::var_os("EISPLANET_REVIEW_PNG").is_some() {
                            info!(
                                "REVIEW E109 contact coarse refresh field={} owned={} independent={} interface_rebuild={} primary={:?}",
                                h.0,
                                old_owned.len(),
                                independent,
                                pending.len(),
                                state.primary_contact_targets
                            );
                        }
                        let swap = FieldSwap {
                            hex: h,
                            target_detail: true,
                            target: old_owned,
                            coarse,
                            complete,
                            background: bg,
                            pending: pending.into(),
                            new_patches: BTreeMap::new(),
                            ready_at,
                        };
                        if independent {
                            state.contact_coarse_swap = Some(swap);
                        } else {
                            if state
                                .primary_current_targets
                                .iter()
                                .any(|k| k.hex == h && !swap.target.contains(k))
                            {
                                state.contact_ownership_due.insert(h);
                            }
                            state.field_swap = Some(swap);
                        }
                        return;
                    }
                    // A non-independent seam rebuild may wait for a primary
                    // exchange already in progress. Do not rebuild its full
                    // candidate every frame while that legal owner finishes.
                    state.blocked_contact_refresh = Some((
                        h,
                        state.field_swap.as_ref().map(|s| s.background),
                        pending_contact_stamps(&source, &state, h),
                    ));
                }
                Err(error) => {
                    state.blocked_contact_refresh = Some((
                        h,
                        state.field_swap.as_ref().map(|s| s.background),
                        pending_contact_stamps(&source, &state, h),
                    ));
                    warn!("E109 Kontaktfeld {}: {error}", h.0);
                }
            }
        }
    }
    if state.contact_coarse_swap.is_none() && unrelated_swap_blocks_contact(&state) {
        let swap = state.field_swap.take().unwrap();
        let old_owned = state
            .fields
            .get(&swap.hex)
            .map(|f| f.owned.clone())
            .unwrap_or_default();
        state.dirty_fields.insert(swap.hex);
        state.dirty_patches.extend(old_owned);
        discard_field_swap(&mut commands, swap);
    }

    // First visible field immediately has a fine-enough body mesh beneath
    // the user; expand the far planet outward in a strict frame budget.
    // The full global batch is never allocated or built at once.
    let near_upgrade = state
        .fields
        .iter()
        .any(|(&h, f)| !f.detail && desired_detail(&grid, h, eye, false, false));
    let critical_ownership = primary_ownership_urgent(&state);
    let far_limit = if critical_ownership {
        0
    } else if near_upgrade || state.field_swap.is_some() || !state.wanted.is_empty() {
        2
    } else {
        MAX_FAR_FIELDS_PER_FRAME
    };
    let mut made_far = 0;
    while made_far < far_limit
        && (made_far == 0 || frame_start.elapsed().as_secs_f64() * 1000. < FRAME_MESH_BUDGET_MS)
    {
        let Some(h) = state.missing.pop_front() else {
            break;
        };
        let detail = state.fields.is_empty() && desired_detail(&grid, h, eye, false, false);
        let no_fine = BTreeSet::new();
        let coarse = if detail {
            coarse_refinements(&source, h, &no_fine)
        } else {
            CoarsePlan::default()
        };
        let result = if detail {
            partitioned_field_mesh_with_plan(&source, h, &no_fine, &coarse)
        } else {
            far_field_mesh(&source, h, 2)
        };
        match result {
            Ok(data) => {
                let entity = spawn_mesh(
                    &mut commands,
                    &mut meshes,
                    &material,
                    data,
                    &origin,
                    format!("Volumenfeld {}", h.0),
                    false,
                );
                commands.entity(entity).insert(VolumeFieldVisible {
                    hex: h,
                    complete: volume.excavation.is_complete(h),
                });
                state.fields.insert(
                    h,
                    FieldVisual {
                        entity,
                        detail,
                        owned: BTreeSet::new(),
                        coarse,
                        complete: volume.excavation.is_complete(h),
                    },
                );
                state.dirty_fields.remove(&h);
            }
            Err(error) => {
                warn!("E99 Feld {} konnte nicht gebaut werden: {error}", h.0);
                state.missing.push_back(h);
                break;
            }
        }
        made_far += 1;
        // Don't additionally build a detailed foreground field or exact patch
        // in the same frame as the expensive initial foreground mesh.
        if detail {
            return;
        }
        if !state.wanted.is_empty() {
            break;
        } // exact active patches take priority
    }

    let mut built_exact = false;
    // Already-visible dirty cells have highest priority. Stage only one
    // exact mesh per frame and never rebuild an unrelated field.
    let mut exact_candidates = state
        .dirty_patches
        .iter()
        .copied()
        .filter(|k| {
            state.patches.contains_key(k)
                && !state.patch_swaps.contains_key(k)
                && state.field_swap.as_ref().is_none_or(|s| s.hex != k.hex)
                && !(state.dirty_fields.contains(&k.hex)
                    && state.fields.get(&k.hex).is_some_and(|f| {
                        // Outer seam may touch any unowned coarse patch; stage
                        // changed field and actual exact boundary together.
                        (0..4).any(|side| {
                            patch_neighbor(*k, side).is_some_and(|n| !f.owned.contains(&n))
                        })
                    }))
        })
        .collect::<Vec<_>>();
    exact_candidates.sort_by(|a, b| {
        let support_rank = |k| {
            state
                .contact_targets
                .iter()
                .position(|p| p == k)
                .unwrap_or(usize::MAX)
        };
        support_rank(a).cmp(&support_rank(b)).then_with(|| {
            patch_centre(&grid, *a)
                .distance_squared(eye)
                .total_cmp(&patch_centre(&grid, *b).distance_squared(eye))
        })
    });
    if let Some(k) = exact_candidates.first().copied().filter(|k| {
        !critical_ownership
            && (state.field_swap.is_none() || frame % 2 == 0)
            && state.field_swap.as_ref().is_none_or(|s| {
                !s.target
                    .iter()
                    .any(|p| state.primary_current_targets.contains(p))
                    || state.primary_current_targets.contains(k)
            })
    }) {
        // No point updating patches whose field was completed in this tick;
        // publish the whole exposed bed first.
        if !volume.excavation.is_complete(k.hex) {
            let owned = state.patches.keys().copied().collect::<BTreeSet<_>>();
            let coarse = state
                .fields
                .get(&k.hex)
                .map(|f| f.coarse.clone())
                .unwrap_or_default();
            match exact_patch_mesh_with_plan(&source, k, &owned, &coarse, true) {
                Ok(data) => {
                    let e = spawn_mesh(
                        &mut commands,
                        &mut meshes,
                        &material,
                        data,
                        &origin,
                        format!("Volumenkachel {} {} {}", k.hex.0, k.x, k.y),
                        true,
                    );
                    commands.entity(e).insert(VolumeFineVisible { key: k });
                    state.patch_swaps.insert(
                        k,
                        PatchSwap {
                            entity: e,
                            ready_at: frame + STAGE_FRAMES,
                        },
                    );
                    state.dirty_patches.remove(&k);
                    built_exact = true;
                }
                Err(error) => {
                    warn!("E99 genaue Kachel {k:?}: {error}");
                    state.dirty_patches.remove(&k);
                }
            }
        }
    }

    // Advance a field ownership swap incrementally. Its old complete mesh
    // remains visible until every new owned rectangle is GPU-ready.
    if let Some(mut swap) = state.field_swap.take() {
        if volume.excavation.is_complete(swap.hex) != swap.complete {
            state.dirty_fields.insert(swap.hex);
            discard_field_swap(&mut commands, swap);
            return;
        }
        if !built_exact && swap.ready_at.is_none() {
            if let Some(k) = swap.pending.pop_front() {
                let owned = state
                    .patches
                    .keys()
                    .filter(|k| k.hex != swap.hex)
                    .copied()
                    .chain(swap.target.iter().copied())
                    .collect::<BTreeSet<_>>();
                match exact_patch_mesh_with_plan(&source, k, &owned, &swap.coarse, true) {
                    Ok(data) => {
                        let e = spawn_mesh(
                            &mut commands,
                            &mut meshes,
                            &material,
                            data,
                            &origin,
                            format!("Volumenkachel {} {} {}", k.hex.0, k.x, k.y),
                            true,
                        );
                        commands.entity(e).insert(VolumeFineVisible { key: k });
                        swap.new_patches.insert(k, e);
                        state.dirty_patches.remove(&k);
                    }
                    Err(error) => {
                        warn!("E99 Kachel {k:?} Eigentumswechsel abgebrochen: {error}");
                        discard_field_swap(&mut commands, swap);
                        return;
                    }
                }
            }
            if swap.pending.is_empty() {
                swap.ready_at = Some(frame + STAGE_FRAMES);
            }
        }
        state.field_swap = Some(swap);
        return;
    }
    if built_exact
        || (!critical_ownership
            && frame_start.elapsed().as_secs_f64() * 1000. > FRAME_MESH_BUDGET_MS * 1.5)
    {
        return;
    }

    // Pick exactly one changed ownership or changed far field; near real
    // depth beats optional LOD upgrades. Ownership stays valid even when
    // moving quickly or another heat tick arrives during staging.
    let mut decisions = Vec::<(u8, f64, HexId, bool, BTreeSet<PatchKey>)>::new();
    for (&h, f) in &state.fields {
        if state
            .contact_coarse_swap
            .as_ref()
            .is_some_and(|s| s.hex == h)
        {
            continue;
        }
        let target = state.wanted.get(&h).cloned().unwrap_or_default();
        let detail = stream_detail(&state, &grid, h, eye, f.detail, !target.is_empty());
        let complete = volume.excavation.is_complete(h);
        if f.owned != target
            || f.detail != detail
            || f.complete != complete
            || state.dirty_fields.contains(&h)
        {
            if !field_target_fits(&state, h, &target) {
                continue;
            }
            let primary_missing = state
                .primary_current_targets
                .iter()
                .any(|k| k.hex == h && !f.owned.contains(k));
            let support_missing = state
                .contact_targets
                .iter()
                .any(|k| k.hex == h && !f.owned.contains(k));
            let releases_slots = target.len() < f.owned.len();
            let priority = if releases_slots && state.patches.len() >= MAX_FINE_PATCHES {
                0
            } else if primary_missing || f.complete != complete {
                1
            } else if support_missing {
                2
            } else if f.owned != target {
                3
            } else if detail && state.dirty_fields.contains(&h) {
                4
            } else if f.detail != detail {
                5
            } else {
                6
            };
            let contact_dist = state
                .contact_targets
                .iter()
                .filter(|k| k.hex == h && !f.owned.contains(k))
                .map(|k| patch_centre(&grid, *k).distance_squared(eye))
                .fold(f64::INFINITY, f64::min);
            decisions.push((
                priority,
                if contact_dist.is_finite() {
                    contact_dist
                } else {
                    (grid.center(h) * grid.radius()).distance_squared(eye)
                },
                h,
                detail,
                target,
            ));
        }
    }
    decisions.sort_by(|a, b| {
        a.0.cmp(&b.0)
            // Contact, actual depth revisions and exact ownership MUST use
            // the old physical ordering; forecast only optional/background.
            .then_with(|| {
                if a.0 >= 5 && b.0 >= 5 {
                    stream_rank(&state, a.2).cmp(&stream_rank(&state, b.2))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    if let Some((priority, _, h, detail, target)) = decisions.into_iter().next() {
        let old = &state.fields[&h];
        let speculative = priority == 5
            && detail
            && !old.detail
            && old.owned.is_empty()
            && target.is_empty()
            && state.prefetch.contains(&h)
            && !desired_detail(&grid, h, eye, false, false)
            && !state.dirty_fields.contains(&h);
        let coarse = if detail {
            match freeze_coarse_interfaces(
                &source,
                h,
                &target,
                coarse_refinements_prioritized(&source, h, &target, &state.primary_contact_targets),
            ) {
                Ok(plan) => plan,
                Err(error) => {
                    warn!("E99 Feld {} Grenzprofil: {error}", h.0);
                    return;
                }
            }
        } else {
            CoarsePlan::default()
        };
        let mut rebuild: BTreeSet<_> = target.difference(&old.owned).copied().collect();
        // Frozen actual coarse blocks already encode the full local
        // interface positions and layer depths. Retain unaffected exact
        // perimeter patches rather than restaging every distant boundary
        // when a moving vehicle enters only one new support patch. Actual
        // neighbor ownership and real interface differences still rebuild.

        for &k in &target {
            if (0..4).any(|side| {
                old.coarse.interfaces.get(&(k, side)) != coarse.interfaces.get(&(k, side))
            }) {
                rebuild.insert(k);
            }
        }
        // Neighbor stitches must switch to the exact shared boundary on both
        // sides at the same time as an added/removed owned rectangle.
        for k in old.owned.symmetric_difference(&target) {
            for n in affected_patch_keys(&grid, *k) {
                if target.contains(&n) {
                    rebuild.insert(n);
                }
            }
        }
        rebuild.extend(
            state
                .dirty_patches
                .iter()
                .filter(|k| target.contains(k))
                .copied(),
        );
        let mut pending = rebuild.into_iter().collect::<Vec<_>>();
        pending.sort_by(|a, b| {
            let support_rank = |k| {
                state
                    .contact_targets
                    .iter()
                    .position(|p| p == k)
                    .unwrap_or(usize::MAX)
            };
            support_rank(a).cmp(&support_rank(b)).then_with(|| {
                patch_centre(&grid, *a)
                    .distance_squared(eye)
                    .total_cmp(&patch_centre(&grid, *b).distance_squared(eye))
            })
        });
        let result = if detail {
            partitioned_field_mesh_with_plan(&source, h, &target, &coarse)
        } else {
            far_field_mesh(&source, h, 2)
        };
        match result {
            Ok(data) => {
                let bg = spawn_mesh(
                    &mut commands,
                    &mut meshes,
                    &material,
                    data,
                    &origin,
                    format!("Volumenfeld {}", h.0),
                    true,
                );
                commands.entity(bg).insert(VolumeFieldVisible {
                    hex: h,
                    complete: volume.excavation.is_complete(h),
                });
                // Cancel old patch swaps in this field: their stitch ownership
                // would be stale after the field swap.
                let cancelled = state
                    .patch_swaps
                    .keys()
                    .filter(|k| k.hex == h)
                    .copied()
                    .collect::<Vec<_>>();
                for k in cancelled {
                    let p = state.patch_swaps.remove(&k).unwrap();
                    remove_entity(&mut commands, p.entity);
                    if target.contains(&k) && !pending.contains(&k) {
                        pending.push(k);
                    }
                }
                state.dirty_fields.remove(&h);
                state.contact_ownership_due.remove(&h);
                let ready_at = if pending.is_empty() {
                    Some(frame + STAGE_FRAMES)
                } else {
                    None
                };
                if speculative {
                    state.prefetch_swap = Some((h, bg));
                }
                state.field_swap = Some(FieldSwap {
                    hex: h,
                    target_detail: detail,
                    target,
                    coarse,
                    complete: volume.excavation.is_complete(h),
                    background: bg,
                    pending: pending.into(),
                    new_patches: BTreeMap::new(),
                    ready_at,
                });
            }
            Err(error) => {
                warn!("E99 Volumenfeld {} Austausch: {error}", h.0);
                state.dirty_fields.remove(&h);
            }
        }
    }
}

#[cfg(test)]
mod discovery_mask_cpu_tests {
    use super::*;
    #[test]
    fn e200_e227_seven_actual_png_alpha_masks_pack_without_replacement() {
        use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
        let files: [&[u8]; 7] = [
            include_bytes!("../../assets/models/discoveries/fossil_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/dinosaur_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/giant_creature_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/treasure_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/wreck_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/research_station_silhouette.png"),
            include_bytes!("../../assets/models/discoveries/alien_technology_silhouette.png"),
        ];
        let mut hashes = BTreeSet::new();
        let mut atlas = Vec::new();
        for (i, png) in files.into_iter().enumerate() {
            let image = Image::from_buffer(
                png,
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                false,
                ImageSampler::Default,
                RenderAssetUsages::MAIN_WORLD,
            )
            .unwrap();
            let words = authored_alpha_words(&image).unwrap();
            let bytes = image.data.as_ref().unwrap();
            assert_eq!(words.len(), DISC_MASK_WORDS);
            // Shader byte extraction exactly matches all 65,536 real alpha
            // values, including the authored antialiased boundary pixels.
            for pixel in 0..DISC_MASK_SIDE * DISC_MASK_SIDE {
                let decoded = (words[pixel / 4] >> ((pixel % 4) * 8)) & 255;
                assert_eq!(decoded, u32::from(bytes[pixel * 4 + 3]));
            }
            assert!(bytes.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255));
            let hash = words.iter().fold(0xcbf29ce484222325u64, |h, p| {
                (h ^ u64::from(*p)).wrapping_mul(0x100000001b3)
            });
            assert!(
                hashes.insert(hash),
                "distinct authored model silhouette for slot {i}"
            );
            atlas.extend(words);
        }
        assert_eq!(atlas.len() * 4, 7 * 256 * 256);
        // The rejected image is a test-only byte mutation, never an asset.
        let mut invalid = Image::from_buffer(
            files[0],
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            false,
            ImageSampler::Default,
            RenderAssetUsages::MAIN_WORLD,
        )
        .unwrap();
        for p in invalid.data.as_mut().unwrap().chunks_exact_mut(4) {
            p[3] = 255;
        }
        assert!(authored_alpha_words(&invalid).is_err());
    }
}
