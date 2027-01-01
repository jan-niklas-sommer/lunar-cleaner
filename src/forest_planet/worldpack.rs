//! Offline immutable terrain page cache for the selected curated Atlas worlds.
//! This is a presentation cache, NOT a save, world generator, collision owner,
//! authoritative frost store, or a permission to activate a product route.
use crate::{
    planet_size::{PlanetSizeProfile, CURATED_PLANET_SIZE_PROFILE_VERSION},
    preview_streaming_mesh::{
        ChunkGeometry, ChunkMeshSpec, SurfaceVertex, build_chunk_mesh,
        build_chunk_mesh_from_samples, lattice_sample_direction, shore_vertex,
        worldpack_lattice_edges, FOREST_CHUNK_MESH_VERSION, SHORE_ENDPOINT_EPS_M,
    },
    streaming::{ChunkGrid, ChunkId, FOREST_STREAMING_VERSION},
    terrain::{
        ForestTerrain, ForestTerrainSettings, TerrainSample, WaterKind,
        FOREST_TERRAIN_VERSION, SELECTED_TERRAIN_RELIEF_VERSION,
    },
};
use bevy::math::DVec3;
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom, Write},
    sync::OnceLock,
};

pub const ATLAS_SEED: u64 = 42;
pub const WORLDPACK_VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"ALWPACK1";
const SEGMENTS: u16 = 32;
const SIDE: u16 = SEGMENTS + 1;
const SAMPLES: usize = SIDE as usize * SIDE as usize;
const SAMPLE_BYTES: usize = 41; // elevation, normal xyz, moisture (5 f64), kind u8
const SHORE_BYTES: usize = 49; // endpoints u16*2, direction f64*3, uv f32*2, elevation f64, moisture f32, kind u8
const PAGE_BASE_BYTES: usize = 4 + 24 + SAMPLES * SAMPLE_BYTES + 4;
const PAGE_MAX_BYTES: usize = 1024 * 1024;
const HEADER_FIXED_BYTES: u64 = 8 + 4 + 4 + 4;
const DIRECTORY_BYTES: u64 = 28;
const TERRAIN_SECTION: u16 = 1;

// Stable content checksum for accidental corruption and conservative build
// incompatibility. NOT a cryptographic signature/authentication boundary.
fn mix_hash(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
fn checksum(bytes: &[u8]) -> u64 {
    mix_hash(0xcbf29ce484222325, bytes)
}
/// Canonical source-text stamp: normalize CRLF to LF, preserve every other
/// byte (including lone CRs, trailing whitespace, BOMs and final newlines).
/// Prefix the normalized length, not the platform checkout's byte length.
pub(crate) fn mix_normalized_source(hash: u64, bytes: &[u8]) -> u64 {
    let count = bytes.windows(2).filter(|pair| *pair == b"\r\n").count();
    let mut hash = mix_hash(hash, &((bytes.len() - count) as u64).to_le_bytes());
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'\r' && bytes.get(i + 1) == Some(&b'\n') { continue; }
        hash = mix_hash(hash, &[byte]);
    }
    hash
}
fn source_stamp() -> u64 {
    static STAMP: OnceLock<u64> = OnceLock::new();
    *STAMP.get_or_init(|| {
        // Terrain-only scope: selected recipe fields and frozen actual asset
        // terms are encoded below. No GLB, road, shader or external manifest
        // is accepted or claimed verified by this stamp. Cargo.lock covers
        // the exact dependency resolution conservatively.
        let sources: &[&[u8]] = &[
            include_bytes!("terrain.rs"), include_bytes!("biome.rs"),
            include_bytes!("streaming.rs"), include_bytes!("preview_streaming_mesh.rs"),
            include_bytes!("planet_size.rs"), include_bytes!("worldpack.rs"),
            include_bytes!("../../Cargo.toml"), include_bytes!("../../Cargo.lock"),
            std::env::consts::ARCH.as_bytes(), std::env::consts::OS.as_bytes(),
        ];
        sources.iter().fold(0xcbf29ce484222325, |h, bytes| {
            mix_normalized_source(h, bytes)
        })
    })
}
fn io_error(e: std::io::Error) -> String { format!("worldpack I/O: {e}") }
fn bad(message: &str) -> String { format!("worldpack: {message}") }
fn put_u16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn put_u32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }
fn put_u64(out: &mut Vec<u8>, v: u64) { out.extend_from_slice(&v.to_le_bytes()); }
fn put_f64(out: &mut Vec<u8>, v: f64) { put_u64(out, v.to_bits()); }
fn put_f32(out: &mut Vec<u8>, v: f32) { put_u32(out, v.to_bits()); }
fn put_dir(out: &mut Vec<u8>, v: DVec3) {
    for f in v.to_array() { put_f64(out, f); }
}
fn kind_byte(kind: WaterKind) -> u8 {
    match kind { WaterKind::Dry => 0, WaterKind::Wetland => 1, WaterKind::Lake => 2 }
}
fn read_kind(v: u8) -> Result<WaterKind, String> {
    match v {
        0 => Ok(WaterKind::Dry), 1 => Ok(WaterKind::Wetland), 2 => Ok(WaterKind::Lake),
        _ => Err(bad("invalid water kind")),
    }
}

struct Bytes<'a> { rest: &'a [u8] }
impl<'a> Bytes<'a> {
    fn new(rest: &'a [u8]) -> Self { Self { rest } }
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        if self.rest.len() < N { return Err(bad("truncated record")); }
        let (head, rest) = self.rest.split_at(N);
        self.rest = rest;
        head.try_into().map_err(|_| bad("truncated record"))
    }
    fn u16(&mut self) -> Result<u16, String> { Ok(u16::from_le_bytes(self.take()?)) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take()?)) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take()?)) }
    fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_bits(self.u32()?)) }
    fn f64(&mut self) -> Result<f64, String> { Ok(f64::from_bits(self.u64()?)) }
    fn dir(&mut self) -> Result<DVec3, String> {
        Ok(DVec3::new(self.f64()?, self.f64()?, self.f64()?))
    }
    fn kind(&mut self) -> Result<WaterKind, String> { read_kind(self.take::<1>()?[0]) }
}
fn valid_unit(v: DVec3) -> bool {
    v.is_finite() && (v.length_squared() - 1.0).abs() <= 1e-8
}
fn bits_eq(a: DVec3, b: DVec3) -> bool {
    a.to_array().map(f64::to_bits) == b.to_array().map(f64::to_bits)
}

/// Minted only from an actual selected V2 terrain. Exact identity bytes are
/// compared against the caller's expected terrain on open, not deserialized
/// into a new terrain. Cross-target compiler/FP equivalence still needs parity
/// acceptance; this is not authenticated content.
#[derive(Clone, Debug)]
pub struct WorldpackIdentity {
    bytes: Vec<u8>,
    grid: ChunkGrid,
    radius_m: f64,
    settings: ForestTerrainSettings,
}
impl WorldpackIdentity {
    pub fn from_terrain(terrain: &ForestTerrain) -> Result<Self, String> {
        let p = PlanetSizeProfile::from_terrain(terrain)?
            .ok_or_else(|| bad("legacy terrain cannot use Atlas worldpack"))?;
        if p.version() != CURATED_PLANET_SIZE_PROFILE_VERSION || terrain.seed() != ATLAS_SEED {
            return Err(bad("only selected curated V2 seed 42 is supported"));
        }
        let recipe = terrain.selected_planet_recipe().ok_or_else(|| bad("missing selected recipe"))?;
        let settings = terrain.settings();
        settings.validate(terrain.radius_m()).map_err(bad)?;
        let grid = ChunkGrid::new(recipe.graph_face_side).map_err(bad)?;
        let mut bytes = Vec::new();
        put_u64(&mut bytes, source_stamp());
        for v in [FOREST_TERRAIN_VERSION, SELECTED_TERRAIN_RELIEF_VERSION,
                  FOREST_STREAMING_VERSION, FOREST_CHUNK_MESH_VERSION, recipe.version,
                  recipe.biome_version, recipe.face_resolution] {
            put_u32(&mut bytes, v);
        }
        bytes.push(recipe.size_id);
        bytes.push(recipe.vegetation_subdivisions);
        for v in [recipe.graph_face_side, recipe.village_count, recipe.additional_links, SEGMENTS] {
            put_u16(&mut bytes, v);
        }
        put_u64(&mut bytes, terrain.seed());
        for v in [terrain.radius_m(), settings.mean_elevation_m, settings.broad_wavelength_m,
                  settings.broad_amplitude_m, settings.hill_wavelength_m,
                  settings.hill_amplitude_m, settings.detail_wavelength_m,
                  settings.detail_amplitude_m, settings.moisture_wavelength_m,
                  settings.lake_level_m, settings.wetland_height_m,
                  settings.wetland_min_moisture, settings.normal_probe_step_m] {
            put_f64(&mut bytes, v);
        }
        Ok(Self { bytes, grid, radius_m: terrain.radius_m(), settings })
    }
    pub const fn grid(&self) -> ChunkGrid { self.grid }
    // The selected dune blend remains in the original elevation envelope
    // (terrain.rs elevation_unit_with_moisture clamps the detail field).
    // Permit only a conservative floating-point accumulation allowance.
    fn metric_tolerance(&self) -> f64 {
        let s = self.settings;
        let scale = self.radius_m.abs().max(s.mean_elevation_m.abs())
            .max(s.broad_amplitude_m).max(s.hill_amplitude_m)
            .max(s.detail_amplitude_m).max(1.0);
        (32.0 * f64::EPSILON) * scale
    }
    fn valid_elevation(&self, elevation: f64) -> bool {
        let (lo, hi) = self.settings.elevation_bounds_m();
        let tolerance = self.metric_tolerance();
        elevation.is_finite() && elevation >= lo - tolerance && elevation <= hi + tolerance
    }
    fn valid_origin(&self, origin: DVec3, center: DVec3) -> bool {
        let length = origin.length();
        let (lo, hi) = self.settings.elevation_bounds_m();
        let tolerance = self.metric_tolerance();
        origin.is_finite() && length.is_finite() && length > 0.0
            && length >= self.radius_m + lo - tolerance
            && length <= self.radius_m + hi + tolerance
            && origin.normalize().distance(center) <= 1e-8
    }
}

#[derive(Clone, Copy, Debug)]
struct SampleColumn {
    elevation_m: f64,
    normal: DVec3,
    moisture: f64,
    water: WaterKind,
}
impl SampleColumn {
    fn valid(self, world: &WorldpackIdentity) -> bool {
        let s = world.settings;
        let kind = if self.elevation_m < s.lake_level_m { WaterKind::Lake }
            else if self.elevation_m <= s.lake_level_m + s.wetland_height_m
                && self.moisture >= s.wetland_min_moisture { WaterKind::Wetland }
            else { WaterKind::Dry };
        world.valid_elevation(self.elevation_m) && (world.radius_m + self.elevation_m).is_finite()
            && world.radius_m + self.elevation_m > 0.0 && valid_unit(self.normal)
            && (0.0..=1.0).contains(&self.moisture) && self.water == kind
    }
    fn vertex(self, world: &WorldpackIdentity, id: ChunkId, index: u16)
        -> Result<SurfaceVertex, &'static str> {
        let p = [index % SIDE, index / SIDE];
        let direction = lattice_sample_direction(world.grid, id, p, SEGMENTS)
            .ok_or("invalid baked sample direction")?;
        let sample = TerrainSample {
            direction, elevation_m: self.elevation_m,
            ground_radius_m: world.radius_m + self.elevation_m,
            normal: self.normal, moisture: self.moisture, water: self.water,
            water_surface_radius_m: (self.water == WaterKind::Lake)
                .then_some(world.radius_m + world.settings.lake_level_m),
        };
        Ok(SurfaceVertex::earth(sample,
            [p[0] as f32 / SEGMENTS as f32, p[1] as f32 / SEGMENTS as f32]))
    }
    fn encode(self, out: &mut Vec<u8>) {
        put_f64(out, self.elevation_m);
        put_dir(out, self.normal);
        put_f64(out, self.moisture);
        out.push(kind_byte(self.water));
    }
    fn decode(b: &mut Bytes<'_>) -> Result<Self, String> {
        Ok(Self { elevation_m: b.f64()?, normal: b.dir()?, moisture: b.f64()?, water: b.kind()? })
    }
}

fn lattice_index(p: [u16; 2], segments: u16) -> u16 {
    (p[1] * SIDE + p[0]) * (SEGMENTS / segments)
}
fn key(a: u16, b: u16) -> (u16, u16) { (a.min(b), a.max(b)) }
fn crossings<'a>(samples: &'a [SampleColumn], level: f64)
    -> impl Iterator<Item = (u16, u16)> + 'a {
    worldpack_lattice_edges().iter().copied().filter(move |&(a, b)| {
        let a = samples[a as usize].elevation_m;
        let b = samples[b as usize].elevation_m;
        // The original clipper uses an EarthVertex (not a bisection) if
        // either endpoint is already at the shoreline within its tolerance.
        (a < level) != (b < level)
            && (a - level).abs() > SHORE_ENDPOINT_EPS_M
            && (b - level).abs() > SHORE_ENDPOINT_EPS_M
    })
}

/// A single validated immutable terrain page. Keep near/far variants in a
/// bounded residency cache if useful; the file stores one lattice and only
/// real shoreline bisections. The topology is never copied into the pack.
pub struct TerrainPage {
    world: WorldpackIdentity,
    id: ChunkId,
    origin: DVec3,
    samples: Vec<SampleColumn>,
    shore: BTreeMap<(u16, u16), SurfaceVertex>,
}
impl TerrainPage {
    pub fn chunk(&self) -> ChunkId { self.id }
    pub fn shoreline_crossings(&self) -> usize { self.shore.len() }

    fn bake(world: &WorldpackIdentity, terrain: &ForestTerrain, id: ChunkId)
        -> Result<Self, String> {
        let mut samples = Vec::with_capacity(SAMPLES);
        for index in 0..SAMPLES as u16 {
            let p = [index % SIDE, index / SIDE];
            let direction = world.grid.vertex_direction(id, p[0], p[1], SEGMENTS)
                .ok_or_else(|| bad("invalid bake chunk"))?;
            let g = terrain.sample(direction).ok_or_else(|| bad("terrain sample failed"))?;
            let exact = lattice_sample_direction(world.grid, id, p, SEGMENTS)
                .ok_or_else(|| bad("bake direction failed"))?;
            if !bits_eq(g.direction, exact)
                || g.ground_radius_m.to_bits() != (world.radius_m + g.elevation_m).to_bits() {
                return Err(bad("sampler direction/radius recipe changed"));
            }
            let column = SampleColumn {
                elevation_m: g.elevation_m, normal: g.normal, moisture: g.moisture, water: g.water,
            };
            if !column.valid(world) { return Err(bad("invalid terrain sample")); }
            samples.push(column);
        }
        let mut shore = BTreeMap::new();
        for (a, b) in crossings(&samples, world.settings.lake_level_m) {
            let va = samples[a as usize].vertex(world, id, a).map_err(bad)?;
            let vb = samples[b as usize].vertex(world, id, b).map_err(bad)?;
            // Original 42-step canonical body-ordered bisection. Never
            // replace it with an interpolated lake or an approximate mask.
            let v = shore_vertex(terrain, va, vb);
            if !valid_shore(world, v, va, vb) { return Err(bad("invalid shoreline sample")); }
            shore.insert((a, b), v);
        }
        let center = world.grid.center(id).ok_or_else(|| bad("invalid bake chunk center"))?;
        let origin = terrain.ground_position(center).ok_or_else(|| bad("invalid bake origin"))?;
        if !world.valid_origin(origin, center) { return Err(bad("invalid bake radial origin")); }
        Ok(Self { world: world.clone(), id, origin, samples, shore })
    }

    /// Reconstruct the original mesh for a current spec, including mixed
    /// neighbour subdivisions. Does not sample procedural terrain. The caller
    /// must still validate its ChunkMeshRequest ticket/epoch before publishing.
    pub fn geometry(&self, spec: ChunkMeshSpec) -> Result<ChunkGeometry, String> {
        if spec.id != self.id || ![8, 16, 32].contains(&spec.segments) {
            return Err(bad("foreign chunk or unsupported visual resolution"));
        }
        spec.validate(self.world.grid).map_err(bad)?;
        let index = |p| lattice_index(p, spec.segments);
        build_chunk_mesh_from_samples(
            self.world.grid, spec, self.world.radius_m, self.world.settings.lake_level_m,
            self.origin,
            |p| self.samples[index(p) as usize].vertex(&self.world, self.id, index(p)),
            |a, b, _, _| self.shore.get(&key(index(a), index(b))).copied()
                .ok_or("missing exact baked shoreline"),
        ).map_err(bad)
    }

    fn encode(&self) -> Result<Vec<u8>, String> {
        let cap = PAGE_BASE_BYTES + self.shore.len() * SHORE_BYTES;
        if cap > PAGE_MAX_BYTES { return Err(bad("page byte limit")); }
        let mut out = Vec::with_capacity(cap);
        put_u32(&mut out, self.id.0);
        put_dir(&mut out, self.origin);
        for sample in &self.samples { sample.encode(&mut out); }
        put_u32(&mut out, self.shore.len() as u32);
        for (&(a, b), v) in &self.shore {
            put_u16(&mut out, a);
            put_u16(&mut out, b);
            put_dir(&mut out, v.direction);
            for f in v.uv0 { put_f32(&mut out, f); }
            put_f64(&mut out, v.support_elevation_m);
            put_f32(&mut out, v.moisture);
            out.push(kind_byte(v.water_kind));
        }
        if out.len() != cap { return Err(bad("inconsistent page payload")); }
        Ok(out)
    }

    fn decode(world: &WorldpackIdentity, id: ChunkId, raw: &[u8]) -> Result<Self, String> {
        if !(PAGE_BASE_BYTES..=PAGE_MAX_BYTES).contains(&raw.len()) {
            return Err(bad("invalid page length"));
        }
        let mut r = Bytes::new(raw);
        if r.u32()? != id.0 { return Err(bad("foreign page chunk")); }
        let origin = r.dir()?;
        let center = world.grid.center(id).ok_or_else(|| bad("foreign page grid"))?;
        if !world.valid_origin(origin, center) { return Err(bad("invalid page origin")); }
        let mut samples = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let sample = SampleColumn::decode(&mut r)?;
            if !sample.valid(world) { return Err(bad("invalid baked terrain sample")); }
            samples.push(sample);
        }
        let count = usize::try_from(r.u32()?).map_err(|_| bad("shore count overflow"))?;
        let expected = crossings(&samples, world.settings.lake_level_m).collect::<Vec<_>>();
        if count != expected.len() || r.rest.len() != count * SHORE_BYTES {
            return Err(bad("incomplete or oversized crossing directory"));
        }
        let radius = world.radius_m + world.settings.lake_level_m;
        let mut shore = BTreeMap::new();
        for endpoints in expected {
            if (r.u16()?, r.u16()?) != endpoints {
                return Err(bad("foreign, duplicate or unsorted shore edge"));
            }
            let q = r.dir()?;
            let uv0 = [r.f32()?, r.f32()?];
            let v = SurfaceVertex {
                body_position: q * radius, body_normal: q, direction: q, uv0,
                support_elevation_m: r.f64()?, moisture: r.f32()?, water_kind: r.kind()?,
            };
            let (a, b) = endpoints;
            let va = samples[a as usize].vertex(world, id, a).map_err(bad)?;
            let vb = samples[b as usize].vertex(world, id, b).map_err(bad)?;
            if !valid_shore(world, v, va, vb) { return Err(bad("invalid baked shore vertex")); }
            shore.insert(endpoints, v);
        }
        if !r.rest.is_empty() { return Err(bad("trailing page data")); }
        Ok(Self { world: world.clone(), id, origin, samples, shore })
    }
}
fn valid_shore(world: &WorldpackIdentity, v: SurfaceVertex, a: SurfaceVertex, b: SurfaceVertex) -> bool {
    let radius = world.radius_m + world.settings.lake_level_m;
    let tolerance = world.metric_tolerance();
    let level = world.settings.lake_level_m;
    if !(valid_unit(v.direction) && bits_eq(v.body_normal, v.direction)
        && bits_eq(v.body_position, v.direction * radius)
        && v.body_position.is_finite() && world.valid_elevation(v.support_elevation_m)
        && v.support_elevation_m <= level + tolerance.max(1e-8)
        && (0.0..=1.0).contains(&v.moisture)
        && v.uv0.iter().all(|f| (0.0..=1.0).contains(f))
        && ((a.support_elevation_m < level) != (b.support_elevation_m < level))) {
        return false;
    }
    // The original bisection evaluates the normalized chord of the actual
    // endpoints. Solve the two coefficients by oriented cross products.
    // The resulting affine t is independent of endpoint ordering. Permit
    // both exact endpoints (including signed zero) and normal roundoff.
    let edge = a.direction.cross(b.direction);
    let len2 = edge.length_squared();
    if !len2.is_finite() || len2 <= 1e-18 { return false; }
    let ca = v.direction.cross(b.direction).dot(edge) / len2;
    let cb = a.direction.cross(v.direction).dot(edge) / len2;
    let sum = ca + cb;
    if !sum.is_finite() || sum <= 0.0 { return false; }
    let t = cb / sum;
    if !t.is_finite() || !(-1e-8..=1.0 + 1e-8).contains(&t) { return false; }
    let t = t.clamp(0.0, 1.0);
    let expected = (a.direction * (1.0 - t) + b.direction * t).normalize();
    if expected.distance(v.direction) > 1e-10 { return false; }
    // The original f32 expression may have been evaluated in reciprocal
    // body-endpoint order. Accept its ordinary rounding, not a different UV.
    (0..2).all(|i| {
        let expected = a.uv0[i] + (b.uv0[i] - a.uv0[i]) * t as f32;
        (v.uv0[i] - expected).abs() <= 8.0 * f32::EPSILON
    })
}

#[derive(Clone, Copy)]
struct DirectoryRow { id: ChunkId, offset: u64, len: u32, checksum: u64 }
impl DirectoryRow {
    fn write(self, w: &mut impl Write) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(DIRECTORY_BYTES as usize);
        put_u32(&mut bytes, self.id.0);
        put_u16(&mut bytes, TERRAIN_SECTION);
        put_u16(&mut bytes, 0); // reserved
        put_u64(&mut bytes, self.offset);
        put_u32(&mut bytes, self.len);
        put_u64(&mut bytes, self.checksum);
        w.write_all(&bytes).map_err(io_error)
    }
}

/// Write one bounded page at a time into a fresh seekable output. IDs must
/// be unique and valid; directory order is canonical regardless of request
/// order. A failed/interrupted write is not a valid pack (reader rejects it).
pub fn bake_worldpack(
    w: &mut (impl Write + Seek), terrain: &ForestTerrain, ids: &[ChunkId],
) -> Result<(), String> {
    let world = WorldpackIdentity::from_terrain(terrain)?;
    if ids.is_empty() || ids.len() > world.grid.chunk_count() {
        return Err(bad("invalid requested chunk count"));
    }
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    if ids.windows(2).any(|s| s[0] == s[1]) || ids.iter().any(|id| world.grid.cell_coords(*id).is_none()) {
        return Err(bad("duplicate or foreign requested chunk"));
    }
    if w.seek(SeekFrom::End(0)).map_err(io_error)? != 0 {
        return Err(bad("required fresh empty output"));
    }
    let mut header = Vec::new();
    header.extend_from_slice(MAGIC);
    put_u32(&mut header, WORLDPACK_VERSION);
    put_u32(&mut header, world.bytes.len() as u32);
    put_u32(&mut header, ids.len() as u32);
    header.extend_from_slice(&world.bytes);
    w.write_all(&header).map_err(io_error)?;
    let dir_start = header.len() as u64;
    let zero = [0; DIRECTORY_BYTES as usize];
    for _ in &ids { w.write_all(&zero).map_err(io_error)?; }
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        let raw = TerrainPage::bake(&world, terrain, id)?.encode()?;
        let offset = w.stream_position().map_err(io_error)?;
        w.write_all(&raw).map_err(io_error)?;
        rows.push(DirectoryRow { id, offset, len: raw.len() as u32, checksum: checksum(&raw) });
    }
    let end = w.stream_position().map_err(io_error)?;
    w.seek(SeekFrom::Start(dir_start)).map_err(io_error)?;
    for row in rows { row.write(w)?; }
    w.seek(SeekFrom::Start(end)).map_err(io_error)?;
    w.flush().map_err(io_error)
}

/// Only the bounded directory is resident on open; individual payloads are
/// verified on request. Unknown sections are rejected by V1 rather than
/// skipped. A later format version can add static road/decor section kinds.
pub struct WorldpackReader<R> {
    r: R,
    world: WorldpackIdentity,
    rows: Vec<DirectoryRow>,
}
impl<R: Read + Seek> WorldpackReader<R> {
    pub fn open(mut r: R, expected: &ForestTerrain) -> Result<Self, String> {
        let world = WorldpackIdentity::from_terrain(expected)?;
        let file_len = r.seek(SeekFrom::End(0)).map_err(io_error)?;
        r.seek(SeekFrom::Start(0)).map_err(io_error)?;
        let mut fixed = [0; HEADER_FIXED_BYTES as usize];
        r.read_exact(&mut fixed).map_err(io_error)?;
        let mut b = Bytes::new(&fixed);
        if &b.take::<8>()? != MAGIC || b.u32()? != WORLDPACK_VERSION {
            return Err(bad("unsupported magic/version"));
        }
        if usize::try_from(b.u32()?).map_err(|_| bad("identity length overflow"))? != world.bytes.len() {
            return Err(bad("foreign identity length"));
        }
        let count = usize::try_from(b.u32()?).map_err(|_| bad("directory count overflow"))?;
        if count == 0 || count > world.grid.chunk_count() { return Err(bad("directory count bound")); }
        let mut identity = vec![0; world.bytes.len()];
        r.read_exact(&mut identity).map_err(io_error)?;
        if identity != world.bytes { return Err(bad("foreign world/terrain/build identity")); }
        let mut next = HEADER_FIXED_BYTES + identity.len() as u64 + count as u64 * DIRECTORY_BYTES;
        if next > file_len { return Err(bad("truncated directory")); }
        let mut rows: Vec<DirectoryRow> = Vec::with_capacity(count);
        for _ in 0..count {
            let mut raw = [0; DIRECTORY_BYTES as usize];
            r.read_exact(&mut raw).map_err(io_error)?;
            let mut b = Bytes::new(&raw);
            let id = ChunkId(b.u32()?);
            if b.u16()? != TERRAIN_SECTION || b.u16()? != 0
                || world.grid.cell_coords(id).is_none() || rows.last().is_some_and(|p| p.id >= id) {
                return Err(bad("foreign, duplicate or unsorted directory entry"));
            }
            let offset = b.u64()?;
            let len = b.u32()?;
            let checksum = b.u64()?;
            if offset != next || !(PAGE_BASE_BYTES..=PAGE_MAX_BYTES).contains(&(len as usize)) {
                return Err(bad("overlapping or invalid page interval"));
            }
            next = next.checked_add(u64::from(len)).ok_or_else(|| bad("page interval overflow"))?;
            if next > file_len { return Err(bad("truncated page interval")); }
            rows.push(DirectoryRow { id, offset, len, checksum });
        }
        if next != file_len { return Err(bad("unindexed trailing bytes")); }
        Ok(Self { r, world, rows })
    }

    pub fn chunk_ids(&self) -> impl ExactSizeIterator<Item = ChunkId> + '_ {
        self.rows.iter().map(|r| r.id)
    }
    pub fn read_chunk(&mut self, id: ChunkId) -> Result<Option<TerrainPage>, String> {
        if self.world.grid.cell_coords(id).is_none() { return Err(bad("foreign requested chunk")); }
        let Ok(at) = self.rows.binary_search_by_key(&id, |r| r.id) else { return Ok(None); };
        let row = self.rows[at];
        self.r.seek(SeekFrom::Start(row.offset)).map_err(io_error)?;
        let mut raw = vec![0; row.len as usize]; // previously validated 1 MiB maximum
        self.r.read_exact(&mut raw).map_err(io_error)?;
        if checksum(&raw) != row.checksum { return Err(bad("payload checksum mismatch")); }
        TerrainPage::decode(&self.world, id, &raw).map(Some)
    }
}

/// Explicit offline/headless proof, NOT called by the production renderer.
/// Compare exact bit patterns, including signed zeros and all shared edges.
pub fn verify_geometry(
    page: &TerrainPage, terrain: &ForestTerrain, spec: ChunkMeshSpec,
) -> Result<(), String> {
    if WorldpackIdentity::from_terrain(terrain)?.bytes != page.world.bytes {
        return Err(bad("reference terrain identity mismatch"));
    }
    let baked = page.geometry(spec)?;
    let reference = build_chunk_mesh(terrain, page.world.grid, spec).map_err(bad)?;
    let same_vertex = |a: &SurfaceVertex, b: &SurfaceVertex| {
        bits_eq(a.body_position, b.body_position) && bits_eq(a.body_normal, b.body_normal)
            && bits_eq(a.direction, b.direction) && a.uv0.map(f32::to_bits) == b.uv0.map(f32::to_bits)
            && a.support_elevation_m.to_bits() == b.support_elevation_m.to_bits()
            && a.moisture.to_bits() == b.moisture.to_bits() && a.water_kind == b.water_kind
    };
    let same_mesh = |a: &crate::preview_streaming_mesh::SurfaceMeshData,
                     b: &crate::preview_streaming_mesh::SurfaceMeshData| {
        a.indices == b.indices && a.vertices.len() == b.vertices.len()
            && a.vertices.iter().zip(&b.vertices).all(|(a, b)| same_vertex(a, b))
    };
    if baked.spec != reference.spec || !bits_eq(baked.chunk_origin_body, reference.chunk_origin_body)
        || baked.earth_edges != reference.earth_edges || baked.earth_lattice != reference.earth_lattice
        || baked.water_sources != reference.water_sources
        || !same_mesh(&baked.earth, &reference.earth) || !same_mesh(&baked.water, &reference.water) {
        return Err(bad("bit-exact mesh parity failed"));
    }
    Ok(())
}
