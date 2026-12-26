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
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::{BTreeSet, HashMap};

pub const BED_MATERIAL: u8 = 8;
const GROUP_PATCHES: i32 = 4;
const EDGE_STEPS: usize = 16;
const EPS: f64 = 1e-10;
const SKIRT_M: f64 = 0.15;

pub type VolumeMaterial = ExtendedMaterial<StandardMaterial, VolumeExtension>;
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct VolumeExtension {
    /// rich shader [0/1], aimed HexId (-1 none), reserved.
    #[uniform(100)]
    pub params: Vec4,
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
pub fn volume_material(rich: bool, aimed: Option<HexId>) -> VolumeMaterial {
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
                0.,
                0.,
            ),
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
    fn at(&self, dir: DVec3) -> Result<VisualColumn, String>;
    fn cell_at(&self, hex: HexId, x: i32, y: i32) -> Result<VisualColumn, String>;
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
    fn at(&self, dir: DVec3) -> Result<VisualColumn, String> {
        let b = self.strata.baseline(self.grid, self.relief);
        let sample = self.excavation.sample_at(self.grid, &b, dir)?;
        Ok(VisualColumn::from_state(&sample.baseline, sample.cell))
    }
    fn cell_at(&self, hex: HexId, x: i32, y: i32) -> Result<VisualColumn, String> {
        let dir = self.grid.from_local(hex, cell_center(x, y));
        if self.grid.hex_at(dir) != hex {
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
        }
    }
    fn direction_point(&self, dir: DVec3) -> SurfacePoint {
        let (ground, normal) = self.source.bed(dir);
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
    fn local_point(&mut self, local: DVec2) -> SurfacePoint {
        let key = local.to_array().map(f64::to_bits);
        if let Some(s) = self.points.get(&key) {
            return *s;
        }
        let p = self.direction_point(self.source.grid().from_local(self.hex, local));
        self.points.insert(key, p);
        p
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
impl MeshBuilder {
    fn face(
        &mut self,
        hex: HexId,
        anchor: DVec3,
        vertices: &[Vertex],
        material: u8,
        wet: f32,
        thickness_mm: u32,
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
            self.a.push([packed, wet]);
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
    let v: Vec<_> = poly
        .iter()
        .map(|&p| top_vertex(ctx.local_point(p), column))
        .collect();
    let (material, thickness) = column.top();
    mesh.face(ctx.hex, anchor, &v, material, wet, thickness, Face::Top);
}
fn coarse_triangle<S: MeshSource>(
    ctx: &FieldContext<S>,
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
            let col = ctx.source.at(dir)?;
            Ok::<Vertex, String>(top_vertex(ctx.direction_point(dir), &col))
        })
        .collect::<Result<_, _>>()?;
    mesh.face(
        ctx.hex,
        anchor,
        &vertices,
        m,
        if c.edited { 0.15 } else { 0.0 },
        t,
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
    let ctx = FieldContext::new(source, hex);
    let mut mesh = MeshBuilder::default();
    let steps = steps.clamp(1, 32);
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let at = |j: usize, k: usize| {
            (center * (steps - j) as f64 + a * (j - k) as f64 + b * k as f64).normalize()
        };
        for j in 1..=steps {
            for k in 0..j {
                coarse_triangle(
                    &ctx,
                    &mut mesh,
                    anchor,
                    [at(j - 1, k), at(j, k), at(j, k + 1)],
                )?;
                if k + 1 < j {
                    coarse_triangle(
                        &ctx,
                        &mut mesh,
                        anchor,
                        [at(j - 1, k), at(j, k + 1), at(j - 1, k + 1)],
                    )?;
                }
            }
        }
    }
    Ok(mesh.finish(anchor))
}

fn field_outline(grid: &PlanetGrid, hex: HexId) -> Vec<DVec2> {
    let c = grid.corners(hex);
    (0..c.len())
        .flat_map(|i| {
            (0..EDGE_STEPS).map(move |j| {
                grid.to_local(
                    hex,
                    c[i].lerp(c[(i + 1) % c.len()], j as f64 / EDGE_STEPS as f64),
                )
            })
        })
        .collect()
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
    column: &VisualColumn,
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
    let depth = column.total_mm;
    let (m, t) = column.top();
    let v = [
        Vertex {
            body: pa.at_mm(depth),
            normal: n,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: pb.at_mm(depth),
            normal: n,
            border: 0.,
            depth_m: 0.,
        },
        Vertex {
            body: pb.at_mm(depth) - pb.dir * SKIRT_M,
            normal: n,
            border: 0.,
            depth_m: SKIRT_M,
        },
        Vertex {
            body: pa.at_mm(depth) - pa.dir * SKIRT_M,
            normal: n,
            border: 0.,
            depth_m: SKIRT_M,
        },
    ];
    mesh.face(ctx.hex, anchor, &v, m, 0., t, Face::Skirt);
}
fn coarse_rect<S: MeshSource>(
    ctx: &mut FieldContext<S>,
    mesh: &mut MeshBuilder,
    anchor: DVec3,
    outline: &[DVec2],
    lo: DVec2,
    hi: DVec2,
) -> Result<(), String> {
    let poly = clipped_rect(outline, lo, hi);
    if poly.len() < 3 {
        return Ok(());
    }
    let centre = poly.iter().fold(DVec2::ZERO, |s, p| s + *p) / poly.len() as f64;
    let c = ctx
        .source
        .at(ctx.source.grid().from_local(ctx.hex, centre))?;
    let (m, t) = c.top();
    let p = ctx.local_point(centre);
    let mut vertices = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let pa = ctx.local_point(a);
        let pb = ctx.local_point(b);
        let ca = ctx.source.at(pa.dir)?;
        let cb = ctx.source.at(pb.dir)?;
        vertices.clear();
        vertices.push(top_vertex(p, &c));
        vertices.push(top_vertex(pa, &ca));
        vertices.push(top_vertex(pb, &cb));
        mesh.face(
            ctx.hex,
            anchor,
            &vertices,
            m,
            if c.edited { 0.15 } else { 0. },
            t,
            Face::Top,
        );
        boundary_skirt(ctx, mesh, anchor, a, b, &c);
    }
    Ok(())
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
    let mut mesh = MeshBuilder::default();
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
            let any = (py..py + GROUP_PATCHES).any(|y| {
                (px..px + GROUP_PATCHES).any(|x| key(x, y).is_some_and(|k| fine.contains(&k)))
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
                        if key(x, y).is_some_and(|k| fine.contains(&k)) {
                            continue;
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
            Face::Wall,
        );
    }
}
/// A complete exact patch from the same reference cells E97 edits. Include
/// a one-cell halo of REAL neighbor samples, but emit only owned top faces
/// and walls where our column is the taller one. All layer boundaries come
/// from the high column's remaining quantized millimetres.
pub fn exact_patch_mesh(source: &impl MeshSource, key: PatchKey) -> Result<RenderedMesh, String> {
    let g = source.grid();
    let hex = key.hex;
    let outline = field_outline(g, hex);
    let gx = i32::from(key.x) * PATCH_CELLS as i32;
    let gy = i32::from(key.y) * PATCH_CELLS as i32;
    let patch_lo = DVec2::new(gx as f64, gy as f64) * CELL_M;
    let patch_hi = patch_lo + DVec2::splat(PATCH_M);
    let anchor = g.from_local(hex, (patch_lo + patch_hi) * 0.5) * g.radius();
    let mut mesh = MeshBuilder::default();
    if clipped_rect(&outline, patch_lo, patch_hi).len() < 3 {
        return Ok(mesh.finish(anchor));
    }
    let interior = rectangle(patch_lo, patch_hi)
        .iter()
        .all(|&p| inside(&outline, p));
    let mut ctx = FieldContext::new(source, hex);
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
            let lo = DVec2::new(f64::from(gx + x), f64::from(gy + y)) * CELL_M;
            let hi = lo + DVec2::splat(CELL_M);
            let poly = if interior {
                rectangle(lo, hi).to_vec()
            } else {
                clipped_rect(&outline, lo, hi)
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
            top_polygon(&mut ctx, &mut mesh, anchor, &poly, c, wet);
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
                if let Some(low) = neighbour {
                    wall(&mut ctx, &mut mesh, anchor, a, b, c, low);
                } else {
                    // The clipped segment lies on the shared field edge. The
                    // other chart may have a different underlying reference cell.
                    let e = b - a;
                    if e.length_squared() > 1e-18 {
                        let outward = DVec2::new(e.y, -e.x).normalize();
                        let d = g.from_local(hex, (a + b) * 0.5 + outward * (CELL_M * 0.51));
                        let low = source.at(d)?;
                        wall(&mut ctx, &mut mesh, anchor, a, b, c, &low);
                    }
                    boundary_skirt(&mut ctx, &mut mesh, anchor, a, b, c);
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
        assert!(owned.stats.top_triangles < all.stats.top_triangles + 16 * 4);
        // Mesh positions inside owned patch are not part of coarse geometry
        // except the exact shared boundary. Verify triangle centroids by
        // converting the actual positions back to field local metres.
        let ids = owned.mesh.indices().unwrap().iter().collect::<Vec<_>>();
        let positions = match owned.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            bevy::mesh::VertexAttributeValues::Float32x3(p) => p,
            _ => panic!("positions"),
        };
        for tri in ids.chunks_exact(3) {
            let p = tri.iter().fold(DVec3::ZERO, |p, &i| {
                p + DVec3::from_array(positions[i].map(f64::from))
            }) / 3.
                + owned.anchor;
            let local = f.grid.to_local(f.hex, p);
            assert!(
                !(local.x > 1e-4
                    && local.x < PATCH_M - 1e-4
                    && local.y > 1e-4
                    && local.y < PATCH_M - 1e-4),
                "background covers fine patch {local:?}"
            );
        }
    }
}
