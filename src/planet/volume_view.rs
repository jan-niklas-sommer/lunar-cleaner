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
    /// rich shader [0/1], aimed HexId (-1 none), frozen tint limit metres, reserved.
    #[uniform(100)]
    pub params: Vec4,
    #[storage(101, read_only, visibility(fragment))]
    pub tint_fields: Handle<ShaderBuffer>,
    #[storage(102, read_only, visibility(fragment))]
    pub tint_data: Handle<ShaderBuffer>,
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
    tint_fields: Handle<ShaderBuffer>,
    tint_data: Handle<ShaderBuffer>,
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
                0.,
            ),
            tint_fields,
            tint_data,
        },
    }
}

/// Actual remaining quantized layers, not a visual cross-section estimate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisualColumn {
    pub layers: Vec<Layer>,
    pub edited: bool,
    pub total_mm: u32,
}
impl VisualColumn {
    pub fn from_state(column: &Column, state: DepthCell) -> Self {
        Self {
            layers: column.remaining_layers(state),
            edited: state.removed_mm != 0,
            total_mm: column.remaining_mm(state),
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
struct Vertex {
    body: DVec3,
    normal: DVec3,
    border: f64,
    depth_m: f64,
}
struct FieldContext<'a, S: MeshSource> {
    source: &'a S,
    hex: HexId,
    edges: Vec<DVec3>,
    /// memoized physical coordinates for a single mesh build.
    points: HashMap<[u64; 2], SurfacePoint>,
    directions: HashMap<[u64; 3], (SurfacePoint, VisualColumn)>,
    boundary: Vec<(DVec2, DVec3)>,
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
        let dirs: Vec<_> = (0..c.len())
            .flat_map(|i| {
                (0..EDGE_STEPS)
                    .map(move |j| edge_direction(c[i], c[(i + 1) % c.len()], j, EDGE_STEPS))
            })
            .collect();
        for dir in dirs {
            let local = self.source.grid().to_local(self.hex, dir);
            let (p, column) = self.vertex_sample(dir)?;
            self.boundary.push((local, p.at_mm(column.total_mm)));
        }
        Ok(())
    }
    /// Any subdivided vertex on a shared edge lies on the exact same
    /// piecewise body-space chord used by the far mesh and adjacent chart.
    fn boundary_body(&self, local: DVec2) -> Option<DVec3> {
        for (i, &(a, pa)) in self.boundary.iter().enumerate() {
            let (b, pb) = self.boundary[(i + 1) % self.boundary.len()];
            let e = b - a;
            let t = (local - a).dot(e) / e.length_squared();
            if (-1e-7..=1.0 + 1e-7).contains(&t) && cross(e, local - a).abs() / e.length() < 1e-7 {
                return Some(pa.lerp(pb, t.clamp(0., 1.)));
            }
        }
        None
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
            let indices = if a.cross(b).dot(vertices[0].normal) >= 0.0 {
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

fn top_vertex(p: SurfacePoint, column: &VisualColumn) -> Vertex {
    Vertex {
        body: p.at_mm(column.total_mm),
        normal: p.normal,
        border: p.border,
        depth_m: 0.,
    }
}
fn top_polygon<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    poly: &[DVec2],
    column: &VisualColumn,
    wet: f32,
) {
    let quad: [Vertex; 4];
    let clipped;
    let v: &[Vertex] = if poly.len() == 4 {
        quad = std::array::from_fn(|i| top_vertex(ctx.local_point(poly[i]), column));
        &quad
    } else {
        clipped = poly
            .iter()
            .map(|&p| top_vertex(ctx.local_point(p), column))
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
            Ok::<Vertex, String>(top_vertex(p, &col))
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
        for k in 0..EDGE_STEPS {
            let da = edge_direction(a, b, k, EDGE_STEPS);
            let db = edge_direction(a, b, k + 1, EDGE_STEPS);
            coarse_triangle(&mut ctx, &mut mesh, anchor, [focus, da, db])?;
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
/// Refined coarse tiles must meet the SAME parent patch edge chord as an
/// unrefined neighbor or a fine patch's existing halo stitch. This retains
/// contact along every internal T-junction; only the tiny edge strip is
/// simplified, not the whole formerly circular or narrow excavation.
struct CoarsePatchEdge {
    xy: [DVec2; 4],
    body: [DVec3; 4],
}
impl CoarsePatchEdge {
    fn at(&self, p: DVec2) -> Option<DVec3> {
        for i in 0..4 {
            let j = (i + 1) % 4;
            let e = self.xy[j] - self.xy[i];
            let q = p - self.xy[i];
            let t = q.dot(e) / e.length_squared();
            if (-1e-8..=1.0 + 1e-8).contains(&t) && cross(e, q).abs() / e.length() < 1e-8 {
                return Some(self.body[i].lerp(self.body[j], t.clamp(0., 1.)));
            }
        }
        None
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
        vertices.push(top_vertex(p, &c));
        let mut va = top_vertex(pa, &ca);
        if let Some(body) = ctx.boundary_body(a) {
            va.body = body;
            va.border = 0.;
        } else if let Some(body) = edge.and_then(|e| e.at(a)) {
            va.body = body;
        }
        vertices.push(va);
        let mut vb = top_vertex(pb, &cb);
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

fn coarse_edited_patch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    key: PatchKey,
    divisions: i32,
) -> Result<(), String> {
    let gx = i32::from(key.x) * PATCH_CELLS as i32;
    let gy = i32::from(key.y) * PATCH_CELLS as i32;
    let n = PATCH_CELLS as i32;
    let rect = rectangle(lattice_corner(gx, gy), lattice_corner(gx + n, gy + n));
    let mut body = [DVec3::ZERO; 4];
    for (i, &p) in rect.iter().enumerate() {
        let (at, c) = ctx.local_sample(p)?;
        body[i] = ctx.boundary_body(p).unwrap_or(at.at_mm(c.total_mm));
    }
    let edge = CoarsePatchEdge { xy: rect, body };
    let cells = n / divisions;
    for y in 0..divisions {
        for x in 0..divisions {
            coarse_rect_with_edge(
                ctx,
                mesh,
                anchor,
                outline,
                lattice_corner(gx + x * cells, gy + y * cells),
                lattice_corner(gx + (x + 1) * cells, gy + (y + 1) * cells),
                Some(&edge),
            )?;
        }
    }
    Ok(())
}
fn coarse_refinements(
    source: &impl MeshSource,
    hex: HexId,
    fine: &BTreeSet<PatchKey>,
) -> BTreeSet<PatchKey> {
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
    changed.into_iter().take(MAX_COARSE_CHANGED).collect()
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
    let g = source.grid();
    let anchor = g.center(hex) * g.radius();
    let outline = field_outline(g, hex);
    let lo = outline
        .iter()
        .fold(DVec2::splat(f64::INFINITY), |s, &p| s.min(p));
    let hi = outline
        .iter()
        .fold(DVec2::splat(f64::NEG_INFINITY), |s, &p| s.max(p));
    let step = PATCH_M * f64::from(GROUP_PATCHES);
    let lo = (lo / step).floor();
    let hi = (hi / step).ceil();
    let mut ctx = FieldContext::new(source, hex);
    ctx.prepare_boundary()?;
    let mut mesh = MeshBuilder::default();
    let refined = coarse_refinements(source, hex, fine);
    let divisions = if refined.len() <= 32 { 8 } else { 4 }; // at most 2048 small tiles per field
    for gy in lo.y as i32..hi.y as i32 {
        for gx in lo.x as i32..hi.x as i32 {
            let px = gx * GROUP_PATCHES;
            let py = gy * GROUP_PATCHES;
            let key = |x: i32, y: i32| -> Option<PatchKey> {
                Some(PatchKey {
                    hex,
                    x: i16::try_from(x).ok()?,
                    y: i16::try_from(y).ok()?,
                })
            };
            let any = (py - 1..py + GROUP_PATCHES + 1).any(|y| {
                (px - 1..px + GROUP_PATCHES + 1)
                    .any(|x| key(x, y).is_some_and(|k| fine.contains(&k) || refined.contains(&k)))
            });
            if !any {
                let a = DVec2::new(gx as f64, gy as f64) * step;
                coarse_rect(
                    &mut ctx,
                    &mut mesh,
                    anchor,
                    &outline,
                    a,
                    a + DVec2::splat(step),
                )?;
            } else {
                for y in py..py + GROUP_PATCHES {
                    for x in px..px + GROUP_PATCHES {
                        if let Some(k) = key(x, y) {
                            if fine.contains(&k) {
                                continue;
                            }
                            if refined.contains(&k) {
                                coarse_edited_patch(
                                    &mut ctx, &mut mesh, anchor, &outline, k, divisions,
                                )?;
                                continue;
                            }
                        }
                        let a = DVec2::new(x as f64, y as f64) * PATCH_M;
                        coarse_rect(
                            &mut ctx,
                            &mut mesh,
                            anchor,
                            &outline,
                            a,
                            a + DVec2::splat(PATCH_M),
                        )?;
                    }
                }
            }
        }
    }
    Ok(mesh.finish(anchor))
}

fn wall<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    high: &VisualColumn,
    low: &VisualColumn,
) {
    if a.distance_squared(b) < 1e-18 || high.total_mm <= low.total_mm {
        return;
    }
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let normal = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    let wet = if high.edited || low.edited { 1.0 } else { 0.0 };
    for seg in wall_segments(high, low.total_mm) {
        let v = [
            Vertex {
                body: pa.at_mm(seg.lower_mm),
                normal,
                border: pa.border,
                depth_m: f64::from(seg.layer_upper_mm - seg.lower_mm) / 1000.,
            },
            Vertex {
                body: pb.at_mm(seg.lower_mm),
                normal,
                border: pb.border,
                depth_m: f64::from(seg.layer_upper_mm - seg.lower_mm) / 1000.,
            },
            Vertex {
                body: pb.at_mm(seg.upper_mm),
                normal,
                border: pb.border,
                depth_m: f64::from(seg.layer_upper_mm - seg.upper_mm) / 1000.,
            },
            Vertex {
                body: pa.at_mm(seg.upper_mm),
                normal,
                border: pa.border,
                depth_m: f64::from(seg.layer_upper_mm - seg.upper_mm) / 1000.,
            },
        ];
        mesh.face(
            ctx.hex,
            anchor,
            &v,
            seg.material,
            wet,
            seg.layer_thickness_mm,
            high.total_mm,
            Face::Wall,
        );
    }
}
fn stitch_edge<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    rectangle: [DVec2; 4],
    side: usize,
    high: &VisualColumn,
    coarse_corners: &[DVec3; 4],
    outline: &[DVec2],
) -> bool {
    let edge_start = rectangle[side];
    let edge_end = rectangle[(side + 1) % 4];
    // Clipped cross-chart edge is handled by the real adjacent-column wall;
    // a simple full-edge interpolation is only valid for a full patch edge.
    if !inside(outline, edge_start) || !inside(outline, edge_end) {
        return false;
    }
    let edge = edge_end - edge_start;
    let t = |p: DVec2| ((p - edge_start).dot(edge) / edge.length_squared()).clamp(0., 1.);
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let fa = pa.at_mm(high.total_mm);
    let fb = pb.at_mm(high.total_mm);
    let ca = coarse_corners[side].lerp(coarse_corners[(side + 1) % 4], t(a));
    let cb = coarse_corners[side].lerp(coarse_corners[(side + 1) % 4], t(b));
    if fa.distance(ca) < 0.00005 && fb.distance(cb) < 0.00005 {
        return true;
    }
    let mut normal = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    if fa.length() + fb.length() < ca.length() + cb.length() {
        normal = -normal;
    }
    let (m, t) = high.top();
    let v = [
        Vertex {
            body: fa,
            normal,
            border: pa.border,
            depth_m: 0.,
        },
        Vertex {
            body: fb,
            normal,
            border: pb.border,
            depth_m: 0.,
        },
        Vertex {
            body: cb,
            normal,
            border: pb.border,
            depth_m: fb.distance(cb),
        },
        Vertex {
            body: ca,
            normal,
            border: pa.border,
            depth_m: fa.distance(ca),
        },
    ];
    // Stitch only the unedited halo's LOD boundary; real changed patches and
    // their direct neighbors retain the exact material sliced walls.
    mesh.face(ctx.hex, anchor, &v, m, 0., t, 1_000_000, Face::Skirt);
    true
}

fn shared_edge_stitch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    a: DVec2,
    b: DVec2,
    c: &VisualColumn,
) -> bool {
    let (Some(ca), Some(cb)) = (ctx.boundary_body(a), ctx.boundary_body(b)) else {
        return false;
    };
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let fa = pa.at_mm(c.total_mm);
    let fb = pb.at_mm(c.total_mm);
    if fa.distance(ca) < 0.00005 && fb.distance(cb) < 0.00005 {
        return true;
    }
    let mut normal = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    if fa.length() + fb.length() < ca.length() + cb.length() {
        normal = -normal;
    }
    let (m, t) = c.top();
    let v = [
        Vertex {
            body: fa,
            normal,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: fb,
            normal,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: cb,
            normal,
            border: 0.,
            depth_m: fb.distance(cb),
        },
        Vertex {
            body: ca,
            normal,
            border: 0.,
            depth_m: fa.distance(ca),
        },
    ];
    mesh.face(ctx.hex, anchor, &v, m, 0., t, 1_000_000, Face::Skirt);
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
/// a one-cell halo of REAL neighbor samples, but emit only owned top faces
/// and walls where our column is the taller one. All layer boundaries come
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
    let patch_rect = rectangle(patch_lo, patch_hi);
    let mut coarse_corners = [DVec3::ZERO; 4];
    for (i, &local) in patch_rect.iter().enumerate() {
        let p = ctx.local_point(local);
        let c = source.at(p.dir)?;
        coarse_corners[i] = p.at_mm(c.total_mm);
    }
    let offsets = [(0i16, -1i16), (1, 0), (0, 1), (-1, 0)];
    let adjacent_owned =
        offsets.map(
            |(dx, dy)| match (key.x.checked_add(dx), key.y.checked_add(dy)) {
                (Some(x), Some(y)) => owned.contains(&PatchKey { hex, x, y }),
                _ => false,
            },
        );
    let n = PATCH_CELLS + 2;
    let mut cols = Vec::with_capacity(n * n);
    for y in -1..=PATCH_CELLS as i32 {
        for x in -1..=PATCH_CELLS as i32 {
            cols.push(source.cell_at(hex, gx + x, gy + y)?);
        }
    }
    let col = |x: i32, y: i32| &cols[(y + 1) as usize * n + (x + 1) as usize];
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
            top_polygon(&mut ctx, &mut mesh, anchor, poly, c, wet);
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
                if let Some(side) = patch_side {
                    if !adjacent_owned[side]
                        && stitch_edge(
                            &mut ctx,
                            &mut mesh,
                            anchor,
                            a,
                            b,
                            patch_rect,
                            side,
                            c,
                            &coarse_corners,
                            &outline,
                        )
                    {
                        continue;
                    }
                }
                if let Some(low) = neighbour {
                    wall(&mut ctx, &mut mesh, anchor, a, b, c, low);
                } else {
                    // On a shared chart edge, stitch to the same canonical
                    // coarse profile only when the true neighbor is not exact.
                    // Otherwise show the actual radial layer difference.
                    let e = b - a;
                    if e.length_squared() > 1e-18 {
                        let outward = DVec2::new(e.y, -e.x).normalize();
                        let d = g.from_local(hex, (a + b) * 0.5 + outward * (CELL_M * 0.51));
                        let fine_neighbour = owner_patch(g, d).is_some_and(|k| owned.contains(&k));
                        if !fine_neighbour
                            && shared_edge_stitch(&mut ctx, &mut mesh, anchor, a, b, c)
                        {
                            continue;
                        }
                        let low = source.at(d)?;
                        wall(&mut ctx, &mut mesh, anchor, a, b, c, &low);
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

#[cfg(test)]
mod tests {
    use super::*;
    fn col(layers: &[(u8, u32)], edited: bool) -> VisualColumn {
        VisualColumn {
            layers: layers
                .iter()
                .map(|&(material, depth_mm)| Layer { material, depth_mm })
                .collect(),
            edited,
            total_mm: layers.iter().map(|p| p.1).sum(),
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
        assert!(fast.stats.wall_triangles > 0 && fast.stats.top_triangles == 2 * 64 * 64);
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
        let wanted = target_patches(&grid, &excavation, eye, &BTreeMap::new());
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
        assert_eq!(mesh.stats.top_triangles, 2 * 64 * 64);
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
use super::{ice::IceWorld, overlay::AimedHex};
use crate::{
    session::{GameState, SnapshotEpoch},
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
const STAGE_FRAMES: u64 = 3;
const MAX_FAR_FIELDS_PER_FRAME: usize = 32;
const FRAME_MESH_BUDGET_MS: f64 = 5.0;

pub struct VolumeViewPlugin;
impl Plugin for VolumeViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<VolumeMaterial>::default())
            .init_resource::<VolumeViewState>()
            .add_systems(
                Update,
                update_volume_view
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
    complete: bool,
}
struct FieldSwap {
    hex: HexId,
    target_detail: bool,
    target: BTreeSet<PatchKey>,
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
    fields: BTreeMap<HexId, FieldVisual>,
    patches: BTreeMap<PatchKey, Entity>,
    wanted: BTreeMap<HexId, BTreeSet<PatchKey>>,
    missing: VecDeque<HexId>,
    dirty_fields: BTreeSet<HexId>,
    dirty_patches: BTreeSet<PatchKey>,
    field_swap: Option<FieldSwap>,
    patch_swaps: BTreeMap<PatchKey, PatchSwap>,
    focus: Option<DVec3>,
    missing_focus: Option<DVec3>,
}
fn reset_volume_view_state(mut state: ResMut<VolumeViewState>) {
    *state = VolumeViewState::default();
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
fn target_patches(
    grid: &PlanetGrid,
    excavation: &ExcavationWorld,
    eye: DVec3,
    current: &BTreeMap<PatchKey, Entity>,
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
                changed.push((distance, k));
            }
        }
    }
    changed.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut selected = BTreeSet::new();
    for (_, k) in changed {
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

const MAX_TINTS_PER_FIELD: usize = 32;
const MAX_TINTS_TOTAL: usize = 4096;
fn nature_tint_rgb(index: usize) -> [f32; 3] {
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
) -> (Vec<u32>, Vec<[f32; 4]>) {
    use super::regrowth::GrowthStage;
    let mut fields = vec![0u32; grid.len() * 2];
    let mut data = Vec::new();
    if let Some(tints) = tints {
        for (&hex, entries) in &tints.fields {
            if hex.0 as usize >= grid.len() || data.len() / 2 >= MAX_TINTS_TOTAL {
                continue;
            }
            let start = data.len() / 2;
            let limit = MAX_TINTS_PER_FIELD.min(MAX_TINTS_TOTAL - start);
            // Stable presentation order. Prioritize still-covered changes;
            // released GLBs already carry their own authored colors.
            let candidates = entries
                .iter()
                .filter(|e| e.stage == GrowthStage::Tint)
                .chain(entries.iter().filter(|e| e.stage == GrowthStage::Released));
            for e in candidates.take(limit) {
                if !e.ground_pos.is_finite()
                    || !e.clearance_radius_m.is_finite()
                    || e.clearance_radius_m <= 0.
                {
                    continue;
                }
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
            }
            fields[hex.0 as usize * 2] = start as u32;
            fields[hex.0 as usize * 2 + 1] = (data.len() / 2 - start) as u32;
        }
    }
    if data.is_empty() {
        data = vec![[0.; 4]; 2];
    }
    (fields, data)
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
    mut state: ResMut<VolumeViewState>,
) {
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
        let (field_data, tint_data) = tint_buffers(&grid, nature_tints.as_deref());
        let field_buffer = buffers.add(ShaderBuffer::new(field_data, RenderAssetUsages::default()));
        let data_buffer = buffers.add(ShaderBuffer::new(tint_data, RenderAssetUsages::default()));
        state.material = Some(materials.add(volume_material(
            rich,
            aimed.0,
            volume.profile.strata.bewuchs.toenung_rest_m as f32,
            field_buffer.clone(),
            data_buffer.clone(),
        )));
        state.tint_fields = Some(field_buffer);
        state.tint_data = Some(data_buffer);
        state.tint_ready = true;
        state.missing = sorted_fields(&grid, eye, grid.ids()).into();
        state.missing_focus = Some(eye);
    }
    state.frame = state.frame.wrapping_add(1);
    let frame = state.frame;
    let material = state.material.as_ref().unwrap().clone();
    if aimed.is_changed() {
        if let Some(mut m) = materials.get_mut(&material) {
            m.extension.params.y = aimed.0.map_or(-1., |h| h.0 as f32);
        }
    }
    if !state.tint_ready || nature_tints.as_ref().is_some_and(|t| t.is_changed()) {
        let (fields, data) = tint_buffers(&grid, nature_tints.as_deref());
        if let (Some(f), Some(d)) = (state.tint_fields.as_ref(), state.tint_data.as_ref()) {
            if let Some(mut buf) = buffers.get_mut(f) {
                *buf = ShaderBuffer::new(fields, RenderAssetUsages::default());
            }
            if let Some(mut buf) = buffers.get_mut(d) {
                *buf = ShaderBuffer::new(data, RenderAssetUsages::default());
            }
            state.tint_ready = true;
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
    for key in dirty {
        let own = state
            .fields
            .get(&key.hex)
            .is_some_and(|f| f.owned.contains(&key));
        if !own {
            state.dirty_fields.insert(key.hex);
        }
        for neighbor in affected_patch_keys(&grid, key) {
            if state.patches.contains_key(&neighbor)
                || state
                    .field_swap
                    .as_ref()
                    .is_some_and(|s| s.target.contains(&neighbor))
            {
                state.dirty_patches.insert(neighbor);
            }
        }
    }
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
    if changed || state.focus.is_none_or(|p| p.distance(eye) > 1.0) {
        state.wanted = target_patches(&grid, &volume.excavation, eye, &state.patches);
        state.focus = Some(eye);
    }
    if state.missing_focus.is_none_or(|p| p.distance(eye) > 25.0) {
        let missing = std::mem::take(&mut state.missing);
        state.missing = sorted_fields(&grid, eye, missing).into();
        state.missing_focus = Some(eye);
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
                remove_entity(&mut commands, old);
            }
            publish(&mut commands, s.entity);
        } else {
            remove_entity(&mut commands, s.entity);
        }
    }

    // First visible field immediately has a fine-enough body mesh beneath
    // the user; expand the far planet outward in a strict frame budget.
    // The full global batch is never allocated or built at once.
    let near_upgrade = state
        .fields
        .iter()
        .any(|(&h, f)| !f.detail && desired_detail(&grid, h, eye, false, false));
    let far_limit = if near_upgrade || state.field_swap.is_some() || !state.wanted.is_empty() {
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
        let result = if detail {
            partitioned_field_mesh(&source, h, &BTreeSet::new())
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
        })
        .collect::<Vec<_>>();
    exact_candidates.sort_by(|a, b| {
        patch_centre(&grid, *a)
            .distance_squared(eye)
            .total_cmp(&patch_centre(&grid, *b).distance_squared(eye))
    });
    if let Some(k) = exact_candidates
        .first()
        .copied()
        .filter(|_| state.field_swap.is_none() || frame % 2 == 0)
    {
        // No point updating patches whose field was completed in this tick;
        // publish the whole exposed bed first.
        if !volume.excavation.is_complete(k.hex) {
            let owned = state.patches.keys().copied().collect::<BTreeSet<_>>();
            match exact_patch_mesh_owned(&source, k, &owned) {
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
                match exact_patch_mesh_owned(&source, k, &owned) {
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
    if built_exact || frame_start.elapsed().as_secs_f64() * 1000. > FRAME_MESH_BUDGET_MS * 1.5 {
        return;
    }

    // Pick exactly one changed ownership or changed far field; near real
    // depth beats optional LOD upgrades. Ownership stays valid even when
    // moving quickly or another heat tick arrives during staging.
    let mut decisions = Vec::<(u8, f64, HexId, bool, BTreeSet<PatchKey>)>::new();
    for (&h, f) in &state.fields {
        let target = state.wanted.get(&h).cloned().unwrap_or_default();
        let detail = desired_detail(&grid, h, eye, f.detail, !target.is_empty());
        let complete = volume.excavation.is_complete(h);
        if f.owned != target
            || f.detail != detail
            || f.complete != complete
            || state.dirty_fields.contains(&h)
        {
            let priority = if f.owned != target || f.complete != complete {
                0
            } else if detail && state.dirty_fields.contains(&h) {
                1
            } else if f.detail != detail {
                2
            } else {
                3
            };
            decisions.push((
                priority,
                (grid.center(h) * grid.radius()).distance_squared(eye),
                h,
                detail,
                target,
            ));
        }
    }
    decisions.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    if let Some((_, _, h, detail, target)) = decisions.into_iter().next() {
        let old = &state.fields[&h];
        let mut rebuild: BTreeSet<_> = target.difference(&old.owned).copied().collect();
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
            patch_centre(&grid, *a)
                .distance_squared(eye)
                .total_cmp(&patch_centre(&grid, *b).distance_squared(eye))
        });
        let result = if detail {
            partitioned_field_mesh(&source, h, &target)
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
                let ready_at = if pending.is_empty() {
                    Some(frame + STAGE_FRAMES)
                } else {
                    None
                };
                state.field_swap = Some(FieldSwap {
                    hex: h,
                    target_detail: detail,
                    target,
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
