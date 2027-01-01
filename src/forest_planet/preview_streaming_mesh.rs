//! Native-facing static ForestSurfaceV1 chunk geometry. The exact immutable
//! terrain sampler owns earth heights/normals. Mesh LOD only changes sampled
//! vertices/connectivity; never use interpolated triangles as authoritative
//! collision or frost state. No global mesh or GPU resource is allocated here.
use crate::{
    streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod, ChunkTicket, StreamingState},
    terrain::{ForestTerrain, TerrainSample, WaterKind},
};
use bevy::{
    asset::RenderAssetUsages,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::Mesh,
};
use std::collections::BTreeMap;

pub const FOREST_CHUNK_MESH_VERSION: u32 = 1;
fn edge_slot(edge: ChunkEdge) -> usize {
    match edge {
        ChunkEdge::UMin => 0,
        ChunkEdge::UMax => 1,
        ChunkEdge::VMin => 2,
        ChunkEdge::VMax => 3,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkMeshSpec {
    pub id: ChunkId,
    pub grid_side: u16,
    pub lod: ChunkLod,
    pub segments: u16,
    /// Common subdivision counts in ChunkEdge::ALL order. These are the
    /// *actual indexed boundary* counts, not a cosmetic skirt or a moved vertex.
    pub edge_segments: [u16; 4],
}
impl ChunkMeshSpec {
    pub fn new(
        id: ChunkId,
        grid: ChunkGrid,
        lod: ChunkLod,
        segments: u16,
        edge_segments: [u16; 4],
    ) -> Result<Self, &'static str> {
        let spec = Self {
            id,
            grid_side: grid.side(),
            lod,
            segments,
            edge_segments,
        };
        spec.validate(grid)?;
        Ok(spec)
    }
    pub fn validate(self, grid: ChunkGrid) -> Result<(), &'static str> {
        if self.grid_side != grid.side() || grid.cell_coords(self.id).is_none() {
            return Err("chunk spec grid/id mismatch");
        }
        if !(2..=128).contains(&self.segments) || !self.segments.is_power_of_two() {
            return Err("invalid chunk subdivision");
        }
        if self
            .edge_segments
            .iter()
            .any(|&s| s < 2 || s > self.segments || !s.is_power_of_two() || self.segments % s != 0)
        {
            return Err("invalid common edge subdivisions");
        }
        Ok(())
    }
    pub fn edge_count(self, edge: ChunkEdge) -> u16 {
        self.edge_segments[edge_slot(edge)]
    }
}

/// An async mesh result is current only if both its logical reservation ticket
/// and its neighbor-edge geometry key remain current. A neighbor LOD change
/// can invalidate this chunk's mesh without changing its own ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkMeshRequest {
    pub ticket: ChunkTicket,
    pub spec: ChunkMeshSpec,
}
impl ChunkMeshRequest {
    pub fn from_streaming(state: &StreamingState, id: ChunkId) -> Option<Self> {
        let resident = state.resident(id)?;
        let segments = state.settings().segments(resident.lod);
        let edge_segments = std::array::from_fn(|i| {
            state
                .edge_stitch(id, ChunkEdge::ALL[i])
                .map_or(segments, |s| s.common_segments)
        });
        let spec =
            ChunkMeshSpec::new(id, state.grid(), resident.lod, segments, edge_segments).ok()?;
        Some(Self {
            ticket: resident.ticket,
            spec,
        })
    }
    pub fn is_current(self, state: &StreamingState) -> bool {
        state.accepts(self.ticket) && Self::from_streaming(state, self.spec.id) == Some(self)
    }
    /// Install adjacent replacement meshes as one compatible edge group; a
    /// reservation alone never certifies that old/new GPU meshes are compatible.
    pub fn compatible_edge(self, other: Self, grid: ChunkGrid, edge: ChunkEdge) -> bool {
        self.ticket.stream_epoch == other.ticket.stream_epoch
            && self.spec.validate(grid).is_ok()
            && other.spec.validate(grid).is_ok()
            && self.ticket.chunk == self.spec.id
            && other.ticket.chunk == other.spec.id
            && grid.neighbor(self.spec.id, edge) == Some(other.spec.id)
            && grid
                .reciprocal_edge(self.spec.id, other.spec.id)
                .is_some_and(|op| self.spec.edge_count(edge) == other.spec.edge_count(op))
    }
}

/// Stable double-precision body-space data. UV0 deliberately describes the
/// local grid only; production terrain shaders may use the body direction for
/// continuous world/triplanar textures rather than repeat a patch image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceVertex {
    pub body_position: DVec3,
    pub body_normal: DVec3,
    pub direction: DVec3,
    pub uv0: [f32; 2],
    pub support_elevation_m: f64,
    pub moisture: f32,
    pub water_kind: WaterKind,
}
impl SurfaceVertex {
    pub(crate) fn earth(g: TerrainSample, uv0: [f32; 2]) -> Self {
        Self {
            body_position: g.ground_position(),
            body_normal: g.normal,
            direction: g.direction,
            uv0,
            support_elevation_m: g.elevation_m,
            moisture: g.moisture as f32,
            water_kind: g.water,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceMeshData {
    pub vertices: Vec<SurfaceVertex>,
    /// Triangle list, counterclockwise as seen from outside the planet.
    pub indices: Vec<u32>,
}
impl SurfaceMeshData {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
    /// Native Bevy asset conversion through a double-precision floating frame.
    /// No camera-dependent change to body positions, support or topology.
    pub fn to_bevy_mesh(&self, frame: LocalFrame) -> Result<Mesh, &'static str> {
        let mut positions = Vec::with_capacity(self.vertices.len());
        let mut normals = Vec::with_capacity(self.vertices.len());
        let mut uv = Vec::with_capacity(self.vertices.len());
        for v in &self.vertices {
            let p = frame.body_to_local(v.body_position).as_vec3();
            let n = frame.vector_to_local(v.body_normal).as_vec3();
            if !p.is_finite() || !n.is_finite() {
                return Err("mesh local frame overflow");
            }
            positions.push(p.to_array());
            normals.push(n.to_array());
            uv.push(v.uv0);
        }
        Ok(Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(self.indices.clone())))
    }
}

/// Right-handed orthonormal local frame. A native camera can move/rebase by
/// changing the frame, while these body-space mesh arrays stay unchanged.
/// For a stable chunk-relative GPU mesh, use the same axes with chunk_origin_body
/// and place its entity by camera_frame.body_to_local(chunk_origin_body).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalFrame {
    origin_body: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
}
impl LocalFrame {
    pub fn from_axes(
        origin_body: DVec3,
        x: DVec3,
        y: DVec3,
        z: DVec3,
    ) -> Result<Self, &'static str> {
        if !origin_body.is_finite() || !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Err("nonfinite local frame");
        }
        let tol = 1e-10;
        if (x.length_squared() - 1.).abs() > tol
            || (y.length_squared() - 1.).abs() > tol
            || (z.length_squared() - 1.).abs() > tol
            || x.dot(y).abs() > tol
            || x.dot(z).abs() > tol
            || y.dot(z).abs() > tol
            || x.cross(y).dot(z) < 1. - tol
        {
            return Err("local frame not right-handed orthonormal");
        }
        Ok(Self {
            origin_body,
            x,
            y,
            z,
        })
    }
    /// Matches the existing E247 patch tangent frame, including poles.
    pub fn from_radial(origin_body: DVec3, up: DVec3) -> Result<Self, &'static str> {
        let up = unit(up).ok_or("invalid radial frame")?;
        let x = if up.cross(DVec3::Z).length_squared() < 0.0001 {
            up.cross(DVec3::Y).normalize()
        } else {
            up.cross(DVec3::Z).normalize()
        };
        let z = x.cross(up).normalize();
        Self::from_axes(origin_body, x, up, z)
    }
    pub fn with_origin(self, origin_body: DVec3) -> Result<Self, &'static str> {
        Self::from_axes(origin_body, self.x, self.y, self.z)
    }
    pub fn origin_body(self) -> DVec3 {
        self.origin_body
    }
    pub fn vector_to_local(self, v: DVec3) -> DVec3 {
        DVec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }
    pub fn body_to_local(self, p: DVec3) -> DVec3 {
        self.vector_to_local(p - self.origin_body)
    }
    pub fn local_to_body(self, p: DVec3) -> DVec3 {
        self.origin_body + self.x * p.x + self.y * p.y + self.z * p.z
    }
}

/// Provenance of each water vertex used to identify exact shared shoreline
/// points across chunk boundaries. Earth indices are local to ChunkGeometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaterSource {
    EarthVertex(u32),
    ShoreEdge { first: u32, second: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChunkGeometry {
    pub spec: ChunkMeshSpec,
    /// Stable independent of mesh LOD and edge neighbors.
    pub chunk_origin_body: DVec3,
    pub earth: SurfaceMeshData,
    pub water: SurfaceMeshData,
    pub water_sources: Vec<WaterSource>,
    /// Increasing grid-index orientation for each edge.
    pub earth_edges: [Vec<u32>; 4],
    /// Integer grid source coordinates of each actual indexed earth vertex.
    pub earth_lattice: Vec<[u16; 2]>,
}
impl ChunkGeometry {
    pub fn edge(&self, edge: ChunkEdge) -> &[u32] {
        &self.earth_edges[edge_slot(edge)]
    }
    pub fn earth_mesh(&self, frame: LocalFrame) -> Result<Mesh, &'static str> {
        self.earth.to_bevy_mesh(frame)
    }
    pub fn water_mesh(&self, frame: LocalFrame) -> Result<Option<Mesh>, &'static str> {
        if self.water.is_empty() {
            Ok(None)
        } else {
            self.water.to_bevy_mesh(frame).map(Some)
        }
    }
}

/// Produce static spherical earth/water geometry for exactly one chunk.
pub fn build_chunk_mesh(
    terrain: &ForestTerrain,
    grid: ChunkGrid,
    spec: ChunkMeshSpec,
) -> Result<ChunkGeometry, &'static str> {
    spec.validate(grid)?;
    let center = grid.center(spec.id).ok_or("invalid chunk center")?;
    let chunk_origin_body = terrain
        .ground_position(center)
        .ok_or("invalid chunk origin")?;
    build_chunk_mesh_from_samples(
        grid, spec, terrain.radius_m(), terrain.settings().lake_level_m,
        chunk_origin_body,
        |p| {
            let q = grid.vertex_direction(spec.id, p[0], p[1], spec.segments)
                .ok_or("invalid grid vertex")?;
            let g = terrain.sample(q).ok_or("invalid earth sample")?;
            let uv = [p[0] as f32 / spec.segments as f32, p[1] as f32 / spec.segments as f32];
            Ok(SurfaceVertex::earth(g, uv))
        },
        |_, _, a, b| Ok(shore_vertex(terrain, a, b)),
    )
}

/// Same topology and water clipping for a validated immutable sample source.
/// No second generator; the caller must supply exact samples/shore vertices.
pub(crate) fn build_chunk_mesh_from_samples(
    grid: ChunkGrid,
    spec: ChunkMeshSpec,
    radius_m: f64,
    lake_level_m: f64,
    chunk_origin_body: DVec3,
    mut earth_vertex: impl FnMut([u16; 2]) -> Result<SurfaceVertex, &'static str>,
    shore: impl FnMut([u16; 2], [u16; 2], SurfaceVertex, SurfaceVertex)
        -> Result<SurfaceVertex, &'static str>,
) -> Result<ChunkGeometry, &'static str> {
    spec.validate(grid)?;
    if !chunk_origin_body.is_finite() {
        return Err("invalid static chunk origin");
    }
    let topology = build_topology(spec);
    let mut earth = SurfaceMeshData {
        vertices: Vec::with_capacity(topology.points.len()),
        indices: topology.indices,
    };
    for &p in &topology.points {
        earth.vertices.push(earth_vertex(p)?);
    }
    // Preserve the original sampler's orientation and shoreline clipping.
    orient_outward(&earth.vertices, &mut earth.indices)?;
    let (water, water_sources) = build_water(
        radius_m, lake_level_m, &earth, &topology.points, shore,
    )?;
    Ok(ChunkGeometry {
        spec,
        chunk_origin_body,
        earth,
        water,
        water_sources,
        earth_edges: topology.edges,
        earth_lattice: topology.points,
    })
}

/// The terrain sampler normalizes an already grid-normalized direction once
/// more using this exact max-component recipe. Baking checks this equivalence.
pub(crate) fn lattice_sample_direction(
    grid: ChunkGrid, id: ChunkId, p: [u16; 2], n: u16,
) -> Option<DVec3> {
    unit(grid.vertex_direction(id, p[0], p[1], n)?)
}

fn unit(v: DVec3) -> Option<DVec3> {
    if !v.is_finite() {
        return None;
    }
    let largest = v.abs().max_element();
    if largest <= 0. {
        return None;
    }
    Some((v / largest).normalize())
}
fn radial_orientation(vertices: &[SurfaceVertex], a: u32, b: u32, c: u32) -> f64 {
    let p = vertices[a as usize].body_position;
    let q = vertices[b as usize].body_position;
    let r = vertices[c as usize].body_position;
    (q - p).cross(r - p).dot(p + q + r)
}
fn orient_outward(vertices: &[SurfaceVertex], indices: &mut [u32]) -> Result<(), &'static str> {
    for tri in indices.chunks_exact_mut(3) {
        let signed = radial_orientation(vertices, tri[0], tri[1], tri[2]);
        if !signed.is_finite() || signed == 0. {
            return Err("degenerate spherical earth triangle");
        }
        if signed < 0. {
            tri.swap(1, 2);
        }
    }
    Ok(())
}

struct Topology {
    points: Vec<[u16; 2]>,
    indices: Vec<u32>,
    edges: [Vec<u32>; 4],
}
struct TopologyBuilder {
    n: u16,
    points: Vec<[u16; 2]>,
    indices: Vec<u32>,
    lookup: Vec<u32>,
}
impl TopologyBuilder {
    fn new(n: u16) -> Self {
        let side = n as usize + 1;
        Self {
            n,
            points: Vec::with_capacity(side * side),
            indices: Vec::with_capacity(6 * n as usize * n as usize),
            lookup: vec![u32::MAX; side * side],
        }
    }
    fn lookup_index(&self, p: [u16; 2]) -> usize {
        p[1] as usize * (self.n as usize + 1) + p[0] as usize
    }
    fn vertex(&mut self, p: [u16; 2]) -> u32 {
        let i = self.lookup_index(p);
        if self.lookup[i] == u32::MAX {
            self.lookup[i] = self.points.len() as u32;
            self.points.push(p);
        }
        self.lookup[i]
    }
    fn triangle(&mut self, p: [u16; 2], q: [u16; 2], r: [u16; 2]) {
        debug_assert!(grid_area2(p, q, r) > 0);
        let a = self.vertex(p);
        let b = self.vertex(q);
        let c = self.vertex(r);
        self.indices.extend([a, b, c]);
    }
    fn finish(self, edge_segments: [u16; 4]) -> Topology {
        let edges = std::array::from_fn(|i| {
            let edge = ChunkEdge::ALL[i];
            let count = edge_segments[i];
            (0..=count)
                .map(|k| {
                    let t = k * (self.n / count);
                    let p = match edge {
                        ChunkEdge::UMin => [0, t],
                        ChunkEdge::UMax => [self.n, t],
                        ChunkEdge::VMin => [t, 0],
                        ChunkEdge::VMax => [t, self.n],
                    };
                    let idx = self.lookup[self.lookup_index(p)];
                    assert_ne!(idx, u32::MAX, "missing common boundary vertex");
                    idx
                })
                .collect()
        });
        Topology {
            points: self.points,
            indices: self.indices,
            edges,
        }
    }
}
fn grid_area2(a: [u16; 2], b: [u16; 2], c: [u16; 2]) -> i64 {
    let dx = b[0] as i64 - a[0] as i64;
    let dy = b[1] as i64 - a[1] as i64;
    let ex = c[0] as i64 - a[0] as i64;
    let ey = c[1] as i64 - a[1] as i64;
    dx * ey - dy * ex
}
// Parametric CCW edge travel and inward depth. The four trapezoids meet on
// corner diagonals, without crossing or laying duplicate triangles at corners.
fn strip_point(edge: ChunkEdge, t: u16, depth: u16, n: u16) -> [u16; 2] {
    match edge {
        ChunkEdge::VMin => [t, depth],
        ChunkEdge::UMax => [n - depth, t],
        ChunkEdge::VMax => [n - t, n - depth],
        ChunkEdge::UMin => [depth, n - t],
    }
}
fn build_topology(spec: ChunkMeshSpec) -> Topology {
    let n = spec.segments;
    let mut b = TopologyBuilder::new(n);
    // Leave one-cell-wide border. Interior cells never change for a different
    // adjacent LOD; their samples stay at exact original integer positions.
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            b.triangle([x, y], [x + 1, y], [x, y + 1]);
            b.triangle([x + 1, y], [x + 1, y + 1], [x, y + 1]);
        }
    }
    for edge in ChunkEdge::ALL {
        let outer_count = spec.edge_count(edge);
        let stride = n / outer_count;
        let outer = |i: u16| strip_point(edge, i * stride, 0, n);
        let inner = |i: u16| strip_point(edge, i, 1, n);
        let (mut o, mut i) = (0u16, 1u16);
        // Zipper triangulation between the shared coarse outer edge and the
        // intact fine inner row. Monotone advancement with stable ties.
        // Every triangle is positive parametric area; no collapsed/t-junction
        // vertices, and all common edge samples are exact ground samples.
        while o < outer_count || i < n - 1 {
            let next_outer = if o < outer_count {
                (o + 1) * stride
            } else {
                u16::MAX
            };
            let next_inner = if i < n - 1 { i + 1 } else { u16::MAX };
            if next_outer <= next_inner {
                b.triangle(outer(o), outer(o + 1), inner(i));
                o += 1;
            } else {
                b.triangle(outer(o), inner(i + 1), inner(i));
                i += 1;
            }
        }
    }
    b.finish(spec.edge_segments)
}

/// All edges that can occur in current 8/16/32 segment chunks, expressed
/// once in the highest 32-segment lattice (row-major). The topology builder
/// has one invariant interior and four independent zipper strips; the union
/// of the baseline and each single-strip variation is therefore complete,
/// including arbitrary combinations of four allowable edge subdivisions.
/// No per-variant meshes need to be stored by an offline cooker.
pub(crate) fn worldpack_lattice_edges() -> &'static [(u16, u16)] {
    use std::{collections::BTreeSet, sync::OnceLock};
    static EDGES: OnceLock<Vec<(u16, u16)>> = OnceLock::new();
    EDGES.get_or_init(|| {
        let grid = ChunkGrid::new(12).expect("constant valid grid");
        let mut edges = BTreeSet::new();
        for n in [8u16, 16, 32] {
            for strip in 0..4 {
                let mut edge_count = 2;
                while edge_count <= n {
                    let mut counts = [n; 4];
                    counts[strip] = edge_count;
                    let spec = ChunkMeshSpec::new(ChunkId(0), grid, ChunkLod::Near, n, counts)
                        .expect("constant valid edge recipe");
                    let topology = build_topology(spec);
                    let lattice = |i: u32| {
                        let p = topology.points[i as usize];
                        (p[1] * (32 / n)) * 33 + p[0] * (32 / n)
                    };
                    for t in topology.indices.chunks_exact(3) {
                        for i in 0..3 {
                            let a = lattice(t[i]);
                            let b = lattice(t[(i + 1) % 3]);
                            edges.insert((a.min(b), a.max(b)));
                        }
                    }
                    edge_count *= 2;
                }
            }
        }
        edges.into_iter().collect()
    })
}

#[cfg(test)]
pub(crate) fn worldpack_assert_union_contains_all_supported_mixed_zipper_edges() {
    // Independent exhaustive topology-only guard. If strip dependencies
    // change, the offline shoreline union must be expanded before baking.
    let g = ChunkGrid::new(12).unwrap();
    let union = worldpack_lattice_edges();
    for n in [8u16, 16, 32] {
        let options: Vec<u16> = [2, 4, 8, 16, 32].into_iter().filter(|v| *v <= n).collect();
        for &a in &options {
            for &b in &options {
                for &c in &options {
                    for &d in &options {
                        let spec = ChunkMeshSpec::new(ChunkId(0), g, ChunkLod::Near, n, [a,b,c,d]).unwrap();
                        let topology = build_topology(spec);
                        let lattice = |i: u32| {
                            let p=topology.points[i as usize];
                            (p[1] * 33 + p[0]) * (32 / n)
                        };
                        for t in topology.indices.chunks_exact(3) {
                            for i in 0..3 {
                                let a=lattice(t[i]);
                                let b=lattice(t[(i+1)%3]);
                                assert!(union.binary_search(&(a.min(b),a.max(b))).is_ok());
                            }
                        }
                    }
                }
            }
        }
    }
}

fn body_order(a: DVec3, b: DVec3) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x)
        .then_with(|| a.y.total_cmp(&b.y))
        .then_with(|| a.z.total_cmp(&b.z))
}
pub(crate) const SHORE_ENDPOINT_EPS_M: f64 = 1e-10;
fn water_source_for_crossing(earth: &SurfaceMeshData, a: u32, b: u32, level: f64) -> WaterSource {
    // Exact shoreline endpoint is a single shared source rather than a tiny
    // duplicate edge; the tolerance is sub-nanometre at metre scale.
    if (earth.vertices[a as usize].support_elevation_m - level).abs() <= SHORE_ENDPOINT_EPS_M {
        return WaterSource::EarthVertex(a);
    }
    if (earth.vertices[b as usize].support_elevation_m - level).abs() <= SHORE_ENDPOINT_EPS_M {
        return WaterSource::EarthVertex(b);
    }
    WaterSource::ShoreEdge {
        first: a.min(b),
        second: a.max(b),
    }
}
/// Bisection in canonical *body* endpoint order, not local triangle/index order.
/// Neighboring chunks share the same endpoints, so they reconstruct the same
/// shoreline even across cube seams and opposite edge orientation. The result
/// solves the actual immutable height sampler on the spherical edge, rather
/// than silently flattening earth or inventing a separate water collision mesh.
pub(crate) fn shore_vertex(terrain: &ForestTerrain, a: SurfaceVertex, b: SurfaceVertex) -> SurfaceVertex {
    let (mut a, mut b) = (a, b);
    if body_order(a.direction, b.direction).is_gt() {
        std::mem::swap(&mut a, &mut b);
    }
    let level = terrain.settings().lake_level_m;
    let radius = terrain.radius_m() + level;
    let wet_a = a.support_elevation_m < level;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..42 {
        let t = (lo + hi) * 0.5;
        let q = (a.direction * (1. - t) + b.direction * t).normalize();
        let wet = terrain.ground_radius_m(q).unwrap() < radius;
        if wet == wet_a {
            lo = t;
        } else {
            hi = t;
        }
    }
    // FastNoiseLite returns quantized f32 values even for f64 coordinates.
    // The true height sign may jump by a few micrometres instead of having
    // an exactly representable zero. Keep the final *wet* side of the bracket,
    // never add a dry elevated water vertex. Keep the actual queried direction
    // rather than normalizing it an extra time at the quantized boundary.
    let t = if wet_a { lo } else { hi };
    let q = (a.direction * (1. - t) + b.direction * t).normalize();
    let g = terrain.sample(q).unwrap();
    let uv = std::array::from_fn(|i| a.uv0[i] + (b.uv0[i] - a.uv0[i]) * t as f32);
    SurfaceVertex {
        body_position: q * radius,
        body_normal: q,
        direction: q,
        uv0: uv,
        support_elevation_m: g.elevation_m,
        moisture: g.moisture as f32,
        water_kind: g.water,
    }
}
struct WaterBuilder<'a, F> {
    radius_m: f64,
    lake_level_m: f64,
    earth: &'a SurfaceMeshData,
    lattice: &'a [[u16; 2]],
    shore: F,
    mesh: SurfaceMeshData,
    sources: Vec<WaterSource>,
    lookup: BTreeMap<WaterSource, u32>,
}
impl<F> WaterBuilder<'_, F>
where F: FnMut([u16; 2], [u16; 2], SurfaceVertex, SurfaceVertex) -> Result<SurfaceVertex, &'static str>,
{
    fn vertex(&mut self, source: WaterSource) -> Result<u32, &'static str> {
        if let Some(&id) = self.lookup.get(&source) {
            return Ok(id);
        }
        let v = match source {
            WaterSource::EarthVertex(i) => {
                let mut v = self.earth.vertices[i as usize];
                v.body_position =
                    v.direction * (self.radius_m + self.lake_level_m);
                v.body_normal = v.direction;
                v
            }
            WaterSource::ShoreEdge { first, second } => (self.shore)(
                self.lattice[first as usize], self.lattice[second as usize],
                self.earth.vertices[first as usize], self.earth.vertices[second as usize],
            )?,
        };
        let id = self.mesh.vertices.len() as u32;
        self.mesh.vertices.push(v);
        self.sources.push(source);
        self.lookup.insert(source, id);
        Ok(id)
    }
    fn clip_triangle(&mut self, tri: [u32; 3]) -> Result<(), &'static str> {
        let level = self.lake_level_m;
        let wet = tri.map(|a| self.earth.vertices[a as usize].support_elevation_m < level);
        if wet.iter().all(|&b| !b) {
            return Ok(());
        }
        let mut polygon = Vec::<u32>::with_capacity(4);
        for i in 0..3 {
            let prev = (i + 2) % 3;
            if wet[i] != wet[prev] {
                let source = water_source_for_crossing(self.earth, tri[prev], tri[i], level);
                let id = self.vertex(source)?;
                if polygon.last() != Some(&id) {
                    polygon.push(id);
                }
            }
            if wet[i] {
                let id = self.vertex(WaterSource::EarthVertex(tri[i]))?;
                if polygon.last() != Some(&id) {
                    polygon.push(id);
                }
            }
        }
        if polygon.len() > 1 && polygon.first() == polygon.last() {
            polygon.pop();
        }
        if polygon.len() < 3 {
            return Ok(());
        }
        for i in 1..polygon.len() - 1 {
            let mut ids = [polygon[0], polygon[i], polygon[i + 1]];
            let signed = radial_orientation(&self.mesh.vertices, ids[0], ids[1], ids[2]);
            if !signed.is_finite() || signed == 0. {
                continue;
            }
            if signed < 0. {
                ids.swap(1, 2);
            }
            self.mesh.indices.extend(ids);
        }
        Ok(())
    }
}
fn build_water(
    radius_m: f64,
    lake_level_m: f64,
    earth: &SurfaceMeshData,
    lattice: &[[u16; 2]],
    shore: impl FnMut([u16; 2], [u16; 2], SurfaceVertex, SurfaceVertex) -> Result<SurfaceVertex, &'static str>,
) -> Result<(SurfaceMeshData, Vec<WaterSource>), &'static str> {
    let mut b = WaterBuilder {
        radius_m, lake_level_m,
        earth, lattice, shore,
        mesh: SurfaceMeshData::default(),
        sources: Vec::new(),
        lookup: BTreeMap::new(),
    };
    for tri in earth.indices.chunks_exact(3) {
        b.clip_triangle([tri[0], tri[1], tri[2]])?;
    }
    // A sub-triangle zero-area shoreline touch can create a vertex without a
    // drawable triangle. Remove those references; never upload phantom water.
    let mut used = vec![false; b.mesh.vertices.len()];
    for &id in &b.mesh.indices {
        used[id as usize] = true;
    }
    if used.iter().any(|&v| !v) {
        let mut remap = vec![u32::MAX; used.len()];
        let mut kept = Vec::new();
        let mut sources = Vec::new();
        for (i, (v, source)) in b.mesh.vertices.into_iter().zip(b.sources).enumerate() {
            if used[i] {
                remap[i] = kept.len() as u32;
                kept.push(v);
                sources.push(source);
            }
        }
        for i in &mut b.mesh.indices {
            *i = remap[*i as usize];
        }
        b.mesh.vertices = kept;
        b.sources = sources;
    }
    Ok((b.mesh, b.sources))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streaming::{StreamingSettings, StreamingState};
    use bevy::mesh::VertexAttributeValues;
    use std::collections::BTreeSet;

    fn edge_indices_count(top: &Topology) -> BTreeMap<(u32, u32), u32> {
        let mut count = BTreeMap::new();
        for tri in top.indices.chunks_exact(3) {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        count
    }
    #[test]
    fn zipper_manifold_exact_area_all_mixed_edge_combinations() {
        let grid = ChunkGrid::new(56).unwrap();
        let mut checked = 0;
        for n in [8u16, 16, 32] {
            let choices = [n, n / 2, n / 4];
            for a in choices {
                for b in choices {
                    for c in choices {
                        for d in choices {
                            let spec = ChunkMeshSpec::new(
                                ChunkId(0),
                                grid,
                                ChunkLod::Near,
                                n,
                                [a, b, c, d],
                            )
                            .unwrap();
                            let top = build_topology(spec);
                            let mut area = 0i64;
                            let mut tri_keys = BTreeSet::new();
                            for tri in top.indices.chunks_exact(3) {
                                let points = [
                                    top.points[tri[0] as usize],
                                    top.points[tri[1] as usize],
                                    top.points[tri[2] as usize],
                                ];
                                let ar = grid_area2(points[0], points[1], points[2]);
                                assert!(ar > 0);
                                area += ar;
                                let mut key = [tri[0], tri[1], tri[2]];
                                key.sort_unstable();
                                assert!(tri_keys.insert(key));
                            }
                            assert_eq!(area, 2 * n as i64 * n as i64);
                            let counts = edge_indices_count(&top);
                            let mut expected = BTreeSet::new();
                            for edge in ChunkEdge::ALL {
                                let ids = &top.edges[edge_slot(edge)];
                                assert_eq!(ids.len(), spec.edge_count(edge) as usize + 1);
                                for pair in ids.windows(2) {
                                    expected.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
                                }
                            }
                            let actual: BTreeSet<_> = counts
                                .iter()
                                .filter_map(|(&k, &v)| (v == 1).then_some(k))
                                .collect();
                            assert_eq!(actual, expected, "internal gap or duplicate edge");
                            assert!(counts.values().all(|&v| v == 1 || v == 2));
                            assert_eq!(
                                top.indices.iter().copied().collect::<BTreeSet<_>>().len(),
                                top.points.len()
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
        for n in [2, 4] {
            let top = build_topology(
                ChunkMeshSpec::new(ChunkId(0), grid, ChunkLod::Far, n, [2; 4]).unwrap(),
            );
            assert_eq!(
                edge_indices_count(&top)
                    .values()
                    .filter(|&&v| v == 1)
                    .count(),
                8
            );
            assert!(top.indices.chunks_exact(3).all(|t| grid_area2(
                top.points[t[0] as usize],
                top.points[t[1] as usize],
                top.points[t[2] as usize]
            ) > 0));
        }
        println!("CHUNK_TOPOLOGY manifold_combinations={checked} plus_two_small_LODs");
    }

    fn assert_support(terrain: &ForestTerrain, g: &ChunkGeometry) -> f64 {
        let mut max_shore_error: f64 = 0.;
        for v in &g.earth.vertices {
            assert!(
                terrain
                    .ground_position(v.direction)
                    .unwrap()
                    .distance(v.body_position)
                    < 1e-8
            );
            let actual = terrain.sample(v.direction).unwrap();
            assert!(actual.normal.distance(v.body_normal) < 1e-9);
            assert!((actual.elevation_m - v.support_elevation_m).abs() < 1e-8);
            assert_eq!(actual.water, v.water_kind);
        }
        for t in g.earth.indices.chunks_exact(3) {
            assert!(radial_orientation(&g.earth.vertices, t[0], t[1], t[2]) > 0.);
        }
        let level = terrain.settings().lake_level_m;
        let radius = terrain.radius_m() + level;
        assert_eq!(g.water.vertices.len(), g.water_sources.len());
        let profile = terrain.settings();
        // Height comes from f32 noise output into f64. Bound the unavoidable
        // root quantisation by four f32 ulps at the sum of layer amplitudes.
        let root_tolerance = (4.
            * f32::EPSILON as f64
            * (profile.broad_amplitude_m + profile.hill_amplitude_m + profile.detail_amplitude_m))
            .max(1e-8);
        for (v, source) in g.water.vertices.iter().zip(&g.water_sources) {
            assert!((v.body_position.length() - radius).abs() < 1e-8);
            assert!(v.body_normal.distance(v.direction) < 1e-12);
            let ground = terrain.ground_radius_m(v.direction).unwrap() - terrain.radius_m();
            assert!(
                ground <= level + 1e-8,
                "water vertex on dry elevated earth: {} {:?}",
                ground - level,
                source
            );
            if matches!(source, WaterSource::ShoreEdge { .. }) {
                max_shore_error = max_shore_error.max((ground - level).abs());
                assert!(
                    (ground - level).abs() < root_tolerance,
                    "shore root residual {} exceeds quantized height bound {}",
                    ground - level,
                    root_tolerance
                );
            }
        }
        for t in g.water.indices.chunks_exact(3) {
            assert!(radial_orientation(&g.water.vertices, t[0], t[1], t[2]) > 0.);
        }
        max_shore_error
    }
    fn water_on_edge(g: &ChunkGeometry, edge: ChunkEdge) -> Vec<DVec3> {
        let ids: BTreeSet<_> = g.edge(edge).iter().copied().collect();
        g.water
            .vertices
            .iter()
            .zip(&g.water_sources)
            .filter_map(|(v, s)| {
                let boundary = match *s {
                    WaterSource::EarthVertex(i) => ids.contains(&i),
                    WaterSource::ShoreEdge { first, second } => {
                        ids.contains(&first) && ids.contains(&second)
                    }
                };
                boundary.then_some(v.body_position)
            })
            .collect()
    }
    fn compare_edge(
        terrain: &ForestTerrain,
        grid: ChunkGrid,
        id: ChunkId,
        edge: ChunkEdge,
        ratio: u16,
    ) -> (usize, usize) {
        let to = grid.neighbor(id, edge).unwrap();
        let op = grid.reciprocal_edge(id, to).unwrap();
        let common = 8;
        let fine = common * ratio;
        let mut fine_edges = [fine; 4];
        fine_edges[edge_slot(edge)] = common;
        // Also stitch the adjacent edge to exercise doubly-coarse corners.
        fine_edges[(edge_slot(edge) + 2) % 4] = common;
        let a = build_chunk_mesh(
            terrain,
            grid,
            ChunkMeshSpec::new(id, grid, ChunkLod::Near, fine, fine_edges).unwrap(),
        )
        .unwrap();
        let b = build_chunk_mesh(
            terrain,
            grid,
            ChunkMeshSpec::new(to, grid, ChunkLod::Far, common, [common; 4]).unwrap(),
        )
        .unwrap();
        assert_support(terrain, &a);
        assert_support(terrain, &b);
        let x = a.edge(edge);
        let y = b.edge(op);
        assert_eq!(x.len(), common as usize + 1);
        assert_eq!(x.len(), y.len());
        let p = a.earth.vertices[x[0] as usize].body_position;
        let q = b.earth.vertices[y[0] as usize].body_position;
        let reverse = p.distance_squared(q) > 1e-12;
        for i in 0..x.len() {
            let j = if reverse { x.len() - 1 - i } else { i };
            let av = a.earth.vertices[x[i] as usize];
            let bv = b.earth.vertices[y[j] as usize];
            assert!(av.body_position.distance(bv.body_position) < 1e-8);
            assert!(av.body_normal.distance(bv.body_normal) < 1e-9);
        }
        let w1 = water_on_edge(&a, edge);
        let w2 = water_on_edge(&b, op);
        assert_eq!(w1.len(), w2.len(), "shared clipped water edge");
        for p in &w1 {
            assert!(w2.iter().any(|q| p.distance(*q) < 1e-8), "water seam crack");
        }
        (x.len(), w1.len())
    }
    fn prove_seed(seed: u64) {
        let terrain = ForestTerrain::new(seed, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let n = grid.side() as u32;
        let mut earth_points = 0;
        let mut water_points = 0;
        let mut seam_pairs = 0;
        for face in 0..6u32 {
            for edge in ChunkEdge::ALL {
                // Opposite signs of the other coordinate, distinct cube seam sections.
                let k = if edge_slot(edge) % 2 == 0 { 7 } else { n - 8 };
                let (i, j) = match edge {
                    ChunkEdge::UMin => (0, k),
                    ChunkEdge::UMax => (n - 1, k),
                    ChunkEdge::VMin => (k, 0),
                    ChunkEdge::VMax => (k, n - 1),
                };
                let id = ChunkId(face * n * n + j * n + i);
                let (a, b) =
                    compare_edge(&terrain, grid, id, edge, if face % 2 == 0 { 4 } else { 2 });
                earth_points += a;
                water_points += b;
                seam_pairs += 1;
            }
        }
        // Actual pole chunks, including the tangent frame's Z-axis fallback.
        for q in [DVec3::Y, -DVec3::Y, DVec3::Z, -DVec3::Z] {
            let id = grid.cell_for(q).unwrap();
            let (a, b) = compare_edge(&terrain, grid, id, ChunkEdge::UMin, 4);
            earth_points += a;
            water_points += b;
        }
        // Find *real* water crossings on cube seams rather than claim a dry
        // seam was a water test. Check both land/water classification and
        // bisection-based shared roots at these same common edge samples.
        let mut shore_pairs = 0;
        'search: for face in 0..6u32 {
            for edge in ChunkEdge::ALL {
                for k in 0..n {
                    let (i, j) = match edge {
                        ChunkEdge::UMin => (0, k),
                        ChunkEdge::UMax => (n - 1, k),
                        ChunkEdge::VMin => (k, 0),
                        ChunkEdge::VMax => (k, n - 1),
                    };
                    let id = ChunkId(face * n * n + j * n + i);
                    let wet: Vec<bool> = (0..=8)
                        .map(|p| {
                            let q = grid.edge_vertex(id, edge, p, 8).unwrap();
                            terrain.ground_radius_m(q).unwrap()
                                < terrain.radius_m() + terrain.settings().lake_level_m
                        })
                        .collect();
                    if wet.iter().any(|&v| v) && wet.iter().any(|&v| !v) {
                        let (a, b) = compare_edge(&terrain, grid, id, edge, 4);
                        assert!(b > 0);
                        earth_points += a;
                        water_points += b;
                        shore_pairs += 1;
                        if shore_pairs >= 4 {
                            break 'search;
                        }
                    }
                }
            }
        }
        assert_eq!(shore_pairs, 4);
        println!(
            "CHUNK_MESH seed={seed} regular_seam_pairs={seam_pairs} shoreline_pairs={shore_pairs} earth_edge_samples={earth_points} water_edge_samples={water_points}"
        );
    }
    #[test]
    fn sphere_mesh_seed_42() {
        prove_seed(42);
    }
    #[test]
    fn sphere_mesh_seed_95() {
        prove_seed(95);
    }
    #[test]
    fn sphere_mesh_seed_237() {
        prove_seed(237);
    }

    #[test]
    fn native_bevy_mesh_adapter_keeps_exact_body_data_on_rebase() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let q = DVec3::new(1., 0.4, 1.).normalize();
        let id = grid.cell_for(q).unwrap();
        let spec = ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [8, 16, 32, 8]).unwrap();
        let g = build_chunk_mesh(&terrain, grid, spec).unwrap();
        assert_support(&terrain, &g);
        let identical = build_chunk_mesh(&terrain, grid, spec).unwrap();
        assert_eq!(g, identical);
        let chunk_frame = LocalFrame::from_radial(g.chunk_origin_body, q).unwrap();
        let camera = terrain
            .ground_position(DVec3::new(1., 0.45, 0.98).normalize())
            .unwrap();
        let camera_frame = chunk_frame.with_origin(camera).unwrap();
        let mesh = g.earth_mesh(chunk_frame).unwrap();
        assert_eq!(mesh.count_vertices(), g.earth.vertices.len());
        assert_eq!(mesh.indices().unwrap().len(), g.earth.indices.len());
        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("wrong native position layout");
        };
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!("wrong native normal layout");
        };
        let translation = camera_frame.body_to_local(g.chunk_origin_body).as_vec3();
        let mut max_error: f64 = 0.;
        for ((p, n), v) in positions.iter().zip(normals).zip(&g.earth.vertices) {
            let local = bevy::math::Vec3::from_array(*p) + translation;
            let reconstructed = camera_frame.local_to_body(local.as_dvec3());
            max_error = max_error.max(reconstructed.distance(v.body_position));
            assert!(reconstructed.distance(v.body_position) < 0.001);
            assert!(
                DVec3::from_array(n.map(f64::from))
                    .distance(camera_frame.vector_to_local(v.body_normal))
                    < 1e-6
            );
        }
        let lake_id = (0..grid.chunk_count())
            .map(|i| ChunkId(i as u32))
            .find(|&id| terrain.sample(grid.center(id).unwrap()).unwrap().water == WaterKind::Lake)
            .unwrap();
        let lake = build_chunk_mesh(
            &terrain,
            grid,
            ChunkMeshSpec::new(lake_id, grid, ChunkLod::Mid, 16, [16; 4]).unwrap(),
        )
        .unwrap();
        let lake_shore_error = assert_support(&terrain, &lake);
        let lake_frame =
            LocalFrame::from_radial(lake.chunk_origin_body, grid.center(lake_id).unwrap()).unwrap();
        let water = lake
            .water_mesh(lake_frame)
            .unwrap()
            .expect("actual nonempty lake mesh");
        assert_eq!(water.count_vertices(), lake.water.vertices.len());
        assert_eq!(water.indices().unwrap().len(), lake.water.indices.len());
        let mut max_facet_error: f64 = 0.;
        for tri in g.earth.indices.chunks_exact(3) {
            let p = (g.earth.vertices[tri[0] as usize].body_position
                + g.earth.vertices[tri[1] as usize].body_position
                + g.earth.vertices[tri[2] as usize].body_position)
                / 3.;
            max_facet_error =
                max_facet_error.max((terrain.ground_radius_m(p).unwrap() - p.length()).abs());
        }
        println!(
            "CHUNK_FACET max_near_visual_centroid_error_m={max_facet_error:.6} actual_lake_vertices={} lake_triangles={} shore_residual_m={lake_shore_error:.9}",
            water.count_vertices(),
            lake.water.triangle_count()
        );
        for axis in [DVec3::X, DVec3::Y, DVec3::Z, -DVec3::Z] {
            let f = LocalFrame::from_radial(axis * 2000., axis).unwrap();
            let p = axis * 2001. + DVec3::new(0.9, 1.8, 2.7);
            assert!(f.local_to_body(f.body_to_local(p)).distance(p) < 1e-10);
        }
        assert!(LocalFrame::from_axes(DVec3::ZERO, DVec3::X, DVec3::Y, -DVec3::Z).is_err());
        assert!(ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [3, 8, 16, 32]).is_err());
        println!(
            "CHUNK_NATIVE vertices={} triangles={} water_vertices={} max_rebase_error_m={max_error:.9}",
            g.earth.vertices.len(),
            g.earth.triangle_count(),
            g.water.vertices.len()
        );
    }

    #[test]
    fn neighbor_edge_signature_rejects_stale_mesh_even_if_own_ticket_matches() {
        let settings = StreamingSettings::default();
        let mut s = StreamingState::for_world(42, 2000., settings).unwrap();
        let direction = |i: usize| {
            let a = 0.60 + i as f64 * 0.004;
            DVec3::new(a.cos(), 0., a.sin())
        };
        for _ in 0..40 {
            s.update(&[direction(0)]).unwrap();
        }
        let mut changed_edges = 0;
        for i in 1..=90 {
            let old: Vec<_> = s
                .residents()
                .map(|r| ChunkMeshRequest::from_streaming(&s, r.id()).unwrap())
                .collect();
            s.update(&[direction(i)]).unwrap();
            for before in old {
                if s.accepts(before.ticket) {
                    let after = ChunkMeshRequest::from_streaming(&s, before.spec.id).unwrap();
                    if before.spec != after.spec {
                        assert!(!before.is_current(&s));
                        assert!(after.is_current(&s));
                        changed_edges += 1;
                    }
                }
            }
            for r in s.residents() {
                let a = ChunkMeshRequest::from_streaming(&s, r.id()).unwrap();
                assert!(a.is_current(&s));
                for edge in ChunkEdge::ALL {
                    let n = s.grid().neighbor(r.id(), edge).unwrap();
                    if let Some(other) = ChunkMeshRequest::from_streaming(&s, n) {
                        assert!(a.compatible_edge(other, s.grid(), edge));
                    }
                }
            }
        }
        assert!(changed_edges > 0);
        println!("CHUNK_SIGNATURE stale_neighbor_meshes_rejected={changed_edges}");
    }
}
