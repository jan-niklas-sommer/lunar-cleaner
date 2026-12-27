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
            // Winding is geometric ownership, NOT a material/shading
            // normal. A taper from a real high column to a coarse shared
            // edge can be almost vertical; its analytic bed normal may
            // tilt the wrong direction and invert a top face. The radial
            // projection of each top triangle is unambiguous. Wall/skirt
            // normals separately point from their higher column to air.
            let front = match face {
                Face::Top => (vertices[0].body + vertices[i].body + vertices[i + 1].body)
                    .normalize_or(vertices[0].normal),
                Face::Wall | Face::Skirt => vertices[0].normal,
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
    active: [bool; 4],
}
impl CoarsePatchEdge {
    fn at(&self, p: DVec2) -> Option<DVec3> {
        for i in 0..4 {
            if !self.active[i] {
                continue;
            }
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

fn coarse_edge<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    rect: [DVec2; 4],
    active: [bool; 4],
    parent: Option<&CoarsePatchEdge>,
) -> Result<CoarsePatchEdge, String> {
    let mut body = [DVec3::ZERO; 4];
    for (i, &p) in rect.iter().enumerate() {
        let (at, c) = ctx.local_sample(p)?;
        body[i] = ctx
            .boundary_body(p)
            .or_else(|| parent.and_then(|e| e.at(p)))
            .unwrap_or(at.at_mm(c.total_mm));
    }
    Ok(CoarsePatchEdge {
        xy: rect,
        body,
        active,
    })
}
fn coarse_boundary<S: MeshSource>(
    ctx: &FieldContext<S>,
    edge: &CoarsePatchEdge,
    p: DVec2,
) -> Option<DVec3> {
    ctx.boundary_body(p).or_else(|| edge.at(p))
}
/// Render actual representative column heights rather than a fan interpolating
/// a five-metre cut to arbitrarily distant high corner samples. Within the
/// edited patch, adjacent coarse blocks have real vertical material layers.
/// Only their outermost parent/field edge vertices meet the canonical chord;
/// both top faces and each wall layer collapse to that SAME edge endpoint.
/// This closes T-junctions against exact or unrefined neighbors without a
/// second surface, fake cap or back-face-only snow ramps across the hole.
fn coarse_edited_patch<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    key: PatchKey,
    divisions: i32,
    parent: Option<&CoarsePatchEdge>,
) -> Result<(), String> {
    struct Block {
        lo: DVec2,
        hi: DVec2,
        poly: Vec<DVec2>,
        column: VisualColumn,
    }
    let gx = i32::from(key.x) * PATCH_CELLS as i32;
    let gy = i32::from(key.y) * PATCH_CELLS as i32;
    let n = PATCH_CELLS as i32;
    let rect = rectangle(lattice_corner(gx, gy), lattice_corner(gx + n, gy + n));
    let edge = coarse_edge(ctx, rect, [true; 4], parent)?;
    let cells = n / divisions;
    let mut blocks = Vec::<Option<Block>>::with_capacity((divisions * divisions) as usize);
    for y in 0..divisions {
        for x in 0..divisions {
            let lo = lattice_corner(gx + x * cells, gy + y * cells);
            let hi = lattice_corner(gx + (x + 1) * cells, gy + (y + 1) * cells);
            let poly = clipped_rect(outline, lo, hi);
            if poly.len() < 3 {
                blocks.push(None);
                continue;
            }
            let centre = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
            let (_, column) = ctx.local_sample(centre)?;
            blocks.push(Some(Block {
                lo,
                hi,
                poly,
                column,
            }));
        }
    }
    let block = |x: i32, y: i32| -> Option<&Block> {
        if x < 0 || y < 0 || x >= divisions || y >= divisions {
            return None;
        }
        blocks[(y * divisions + x) as usize].as_ref()
    };
    for y in 0..divisions {
        for x in 0..divisions {
            let Some(b) = block(x, y) else {
                continue;
            };
            let c = &b.column;
            let mut verts = Vec::with_capacity(b.poly.len());
            for &p in &b.poly {
                let mut v = top_vertex(ctx.local_point(p), c);
                if let Some(at) = coarse_boundary(ctx, &edge, p) {
                    v.body = at;
                }
                verts.push(v);
            }
            let (m, t) = c.top();
            mesh.face(
                ctx.hex,
                anchor,
                &verts,
                m,
                if c.edited { 0.15 } else { 0. },
                t,
                c.total_mm,
                Face::Top,
            );
            // Every block owns only its high side. Parent boundaries use
            // their shared top edge, never a conflicting second wall.
            let ns = [
                block(x, y - 1),
                block(x + 1, y),
                block(x, y + 1),
                block(x - 1, y),
            ];
            for (i, &a) in b.poly.iter().enumerate() {
                let q = b.poly[(i + 1) % b.poly.len()];
                let near = |p: f64, v: f64| (p - v).abs() < 1e-8;
                let side = if near(a.y, b.lo.y) && near(q.y, b.lo.y) {
                    Some(0)
                } else if near(a.x, b.hi.x) && near(q.x, b.hi.x) {
                    Some(1)
                } else if near(a.y, b.hi.y) && near(q.y, b.hi.y) {
                    Some(2)
                } else if near(a.x, b.lo.x) && near(q.x, b.lo.x) {
                    Some(3)
                } else {
                    None
                };
                if let Some((side, low)) = side.and_then(|i| ns[i].map(|low| (i, low))) {
                    coarse_block_wall(ctx, mesh, anchor, a, q, c, &low.column, &edge, side);
                } else if side.is_none() {
                    boundary_skirt(ctx, mesh, anchor, a, q, c, c, true);
                }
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
    edge: &CoarsePatchEdge,
    side: usize,
) {
    if high.total_mm <= low.total_mm || a.distance_squared(b) < 1e-18 {
        return;
    }
    let pa = ctx.local_point(a);
    let pb = ctx.local_point(b);
    let ea = coarse_boundary(ctx, edge, a);
    let eb = coarse_boundary(ctx, edge, b);
    let mut n = (pb.dir - pa.dir)
        .cross((pa.dir + pb.dir).normalize())
        .normalize_or(pa.normal);
    // Actual high block owns this interface. Verify its oriented wall
    // against the real neighbor on that side, independent of clipping or
    // tapered corner shape. A wall always faces the lower-height air.
    let outward = [DVec2::NEG_Y, DVec2::X, DVec2::Y, DVec2::NEG_X][side];
    let mid = (a + b) * 0.5;
    let grid = ctx.source.grid();
    let toward_low =
        grid.from_local(ctx.hex, mid + outward * CELL_M) - grid.from_local(ctx.hex, mid);
    if n.dot(toward_low) < 0.0 {
        n = -n;
    }
    let vertex = |p: SurfacePoint, e: Option<DVec3>, mm: u32, upper: u32| Vertex {
        body: e.unwrap_or(p.at_mm(mm)),
        normal: n,
        border: p.border,
        depth_m: f64::from(upper - mm) / 1000.,
    };
    for seg in wall_segments(high, low.total_mm) {
        let v = [
            vertex(pa, ea, seg.lower_mm, seg.layer_upper_mm),
            vertex(pb, eb, seg.lower_mm, seg.layer_upper_mm),
            vertex(pb, eb, seg.upper_mm, seg.layer_upper_mm),
            vertex(pa, ea, seg.upper_mm, seg.layer_upper_mm),
        ];
        mesh.face(
            ctx.hex,
            anchor,
            &v,
            seg.material,
            if high.edited || low.edited { 1. } else { 0. },
            seg.layer_thickness_mm,
            high.total_mm,
            Face::Wall,
        );
    }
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
    let key = |x: i32, y: i32| -> Option<PatchKey> {
        Some(PatchKey {
            hex,
            x: i16::try_from(x).ok()?,
            y: i16::try_from(y).ok()?,
        })
    };
    let split = |gx: i32, gy: i32| {
        let px = gx * GROUP_PATCHES;
        let py = gy * GROUP_PATCHES;
        (py - 1..py + GROUP_PATCHES + 1).any(|y| {
            (px - 1..px + GROUP_PATCHES + 1)
                .any(|x| key(x, y).is_some_and(|k| fine.contains(&k) || refined.contains(&k)))
        })
    };
    for gy in lo.y as i32..hi.y as i32 {
        for gx in lo.x as i32..hi.x as i32 {
            let px = gx * GROUP_PATCHES;
            let py = gy * GROUP_PATCHES;
            if !split(gx, gy) {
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
                // The neighboring group may remain one 6.4m rectangle.
                // Constrain the split group's extra edge vertices to its
                // exact same shared chord; no T-junction gap at a relief step.
                let xy = rectangle(
                    DVec2::new(gx as f64, gy as f64) * step,
                    DVec2::new((gx + 1) as f64, (gy + 1) as f64) * step,
                );
                let active = [
                    !split(gx, gy - 1),
                    !split(gx + 1, gy),
                    !split(gx, gy + 1),
                    !split(gx - 1, gy),
                ];
                let group_edge = coarse_edge(&mut ctx, xy, active, None)?;
                for y in py..py + GROUP_PATCHES {
                    for x in px..px + GROUP_PATCHES {
                        if let Some(k) = key(x, y) {
                            if fine.contains(&k) {
                                continue;
                            }
                            if refined.contains(&k) {
                                coarse_edited_patch(
                                    &mut ctx,
                                    &mut mesh,
                                    anchor,
                                    &outline,
                                    k,
                                    divisions,
                                    Some(&group_edge),
                                )?;
                                continue;
                            }
                        }
                        let a = DVec2::new(x as f64, y as f64) * PATCH_M;
                        coarse_rect_with_edge(
                            &mut ctx,
                            &mut mesh,
                            anchor,
                            &outline,
                            a,
                            a + DVec2::splat(PATCH_M),
                            Some(&group_edge),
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
        let vertex = |i: usize, t: f64, depth: f64| Vertex {
            body: lo[i].lerp(hi[i], t),
            normal: n,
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
            mesh.face(hex, anchor, &v, m, 0., t, 1_000_000, Face::Skirt);
        } else {
            let base = l.total_mm;
            let span = f64::from(h.total_mm - base);
            for seg in segments {
                let a = f64::from(seg.lower_mm - base) / span;
                let b = f64::from(seg.upper_mm - base) / span;
                let low_d = f64::from(seg.layer_upper_mm - seg.lower_mm) / 1000.;
                let high_d = f64::from(seg.layer_upper_mm - seg.upper_mm) / 1000.;
                let v = [
                    vertex(0, a, low_d),
                    vertex(1, a, low_d),
                    vertex(1, b, high_d),
                    vertex(0, b, high_d),
                ];
                mesh.face(
                    hex,
                    anchor,
                    &v,
                    seg.material,
                    if h.edited || l.edited { 1. } else { 0. },
                    seg.layer_thickness_mm,
                    1_000_000,
                    Face::Skirt,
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
    rectangle: [DVec2; 4],
    side: usize,
    high: &VisualColumn,
    neighbor: Option<&VisualColumn>,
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
    stitch_profiles(
        mesh,
        ctx.hex,
        anchor,
        pa,
        pb,
        [fa, fb],
        [ca, cb],
        high,
        neighbor,
    );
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
    stitch_profiles(mesh, ctx.hex, anchor, pa, pb, [fa, fb], [ca, cb], c, None);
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
                            neighbour,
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
    /// Triangle probes use the *actual* emitted f32 vertex buffer and mesh
    /// anchor. Respect front-face winding like Bevy's normal opaque pipeline;
    /// alpha/sky/background cannot make a missing triangle pass this test.
    struct ProbeMesh {
        lo: DVec3,
        hi: DVec3,
        tris: Vec<[DVec3; 3]>,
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
            Self { lo, hi, tris }
        }
        fn first_hit(&self, eye: DVec3, ray: DVec3, limit: f64) -> f64 {
            self.hit(eye, ray, limit, true)
        }
        fn hit(&self, eye: DVec3, ray: DVec3, limit: f64, front_only: bool) -> f64 {
            let mut first = 0.0f64;
            let mut last = limit;
            for i in 0..3 {
                if ray[i].abs() < 1e-12 {
                    if eye[i] < self.lo[i] - 1e-4 || eye[i] > self.hi[i] + 1e-4 {
                        return f64::INFINITY;
                    }
                } else {
                    let a = (self.lo[i] - 1e-4 - eye[i]) / ray[i];
                    let b = (self.hi[i] + 1e-4 - eye[i]) / ray[i];
                    first = first.max(a.min(b));
                    last = last.min(a.max(b));
                }
            }
            if first > last {
                return f64::INFINITY;
            }
            let mut best = f64::INFINITY;
            for &[a, b, c] in &self.tris {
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
                    best = best.min(t);
                }
            }
            best
        }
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
        let parent = coarse_edge(
            &mut ctx,
            rectangle(DVec2::ZERO, DVec2::splat(PATCH_M * 4.)),
            [true; 4],
            None,
        )
        .unwrap();
        let inner = coarse_edge(
            &mut ctx,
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
        let wanted = target_patches(&grid, &volume.excavation, outer_eye, &BTreeMap::new());
        let all_owned = wanted
            .values()
            .flat_map(|keys| keys.iter().copied())
            .collect::<BTreeSet<_>>();
        assert!(all_owned.len() <= MAX_FINE_PATCHES && !all_owned.is_empty());
        let source = ExcavationSource {
            grid: &grid,
            relief: &volume.relief,
            strata: &volume.strata,
            excavation: &volume.excavation,
        };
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
            let background = if desired_detail(&grid, h, outer_eye, false, !keys.is_empty()) {
                partitioned_field_mesh(&source, h, &keys).unwrap()
            } else {
                far_field_mesh(&source, h, 2).unwrap()
            };
            coarse_wall_triangles += background.stats.wall_triangles;
            probes.push((h, None, ProbeMesh::new(background)));
            for k in keys {
                probes.push((
                    h,
                    Some(k),
                    ProbeMesh::new(exact_patch_mesh_owned(&source, k, &all_owned).unwrap()),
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
fn patch_fully_cleared(excavation: &ExcavationWorld, key: PatchKey) -> bool {
    excavation.is_complete(key.hex) || excavation.depth().patch_is_fully_finished(key)
}
fn is_cleared_interior(grid: &PlanetGrid, excavation: &ExcavationWorld, key: PatchKey) -> bool {
    patch_fully_cleared(excavation, key)
        && affected_patch_keys(grid, key)
            .into_iter()
            .all(|k| patch_fully_cleared(excavation, k))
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
                // Spend the scarce exact mesh budget on actual cut edges
                // before homogeneous bare interior. Coarse bare bed already
                // uses true generated relief and has no vertical layer wall.
                changed.push((
                    u8::from(is_cleared_interior(grid, excavation, k)),
                    distance,
                    k,
                ));
            }
        }
    }
    changed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let mut selected = BTreeSet::new();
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
