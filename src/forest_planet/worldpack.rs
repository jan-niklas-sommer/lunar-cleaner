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
    sync::{Arc,OnceLock},
};

pub const ATLAS_SEED: u64 = 42;
pub const WORLDPACK_VERSION: u32 = 1;
/// Explicit additive terrain+vegetation container. Never read as V1.
pub const WORLDPACK_PLACEMENT_VERSION: u32 = 2;
/// V3 adds only an offline opt-in road-graph fixture section, not a shipping profile.
pub const WORLDPACK_ROAD_FIXTURE_VERSION: u32 = 3;
/// Original village and selected V2 composition fixture, not a shipping profile.
pub const WORLDPACK_VILLAGE_FIXTURE_VERSION: u32 = 4;
/// Complete original planning graph/settlements; explicit nonshipping snapshot V5.
pub const WORLDPACK_LAYOUT_SNAPSHOT_VERSION:u32 = 5;
#[path = "worldpack_layout.rs"]
pub mod road_graph;
use road_graph::{RoadFixture, RoadLookup, RoadManifest, RoadPage, VillageFixture, VillageManifest, VillagePage,
    CompleteLayoutRows, LayoutSnapshot, SnapshotFixture, SnapshotManifest, SNAPSHOT_CELL};
#[path = "worldpack_placement.rs"]
pub mod placement;
use placement::{PlacementIdentity, PlacementWorld, VegetationPage};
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
// Keep index I/O in whole-row blocks; payload I/O stays independent.
const DIRECTORY_BLOCK_ROWS: usize = 2048;
const DIRECTORY_ROW_BYTES: usize = DIRECTORY_BYTES as usize;
const TERRAIN_SECTION: u16 = 1;
const VEGETATION_SECTION: u16 = 2;
const ROAD_SECTION: u16 = 3;
const VILLAGE_SECTION:u16 = 4;
const SNAPSHOT_SECTION:u16 = 5;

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
struct DirectoryRow { id: ChunkId, kind: u16, offset: u64, len: u32, checksum: u64 }
impl DirectoryRow {
    fn key(&self) -> (u16,ChunkId) { (self.kind,self.id) }
    fn encode(self, bytes: &mut Vec<u8>) {
        put_u32(bytes, self.id.0);
        put_u16(bytes, self.kind);
        put_u16(bytes, 0); // reserved
        put_u64(bytes, self.offset);
        put_u32(bytes, self.len);
        put_u64(bytes, self.checksum);
    }
}
fn write_directory_padding(w: &mut impl Write, count: usize) -> Result<(),String> {
    let zero = vec![0; count.min(DIRECTORY_BLOCK_ROWS) * DIRECTORY_ROW_BYTES];
    let mut remaining = count;
    while remaining > 0 {
        let n = remaining.min(DIRECTORY_BLOCK_ROWS);
        w.write_all(&zero[..n * DIRECTORY_ROW_BYTES]).map_err(io_error)?;
        remaining -= n;
    }
    Ok(())
}
fn write_directory_rows(w: &mut impl Write, rows: &[DirectoryRow]) -> Result<(),String> {
    let mut bytes = Vec::with_capacity(rows.len().min(DIRECTORY_BLOCK_ROWS) * DIRECTORY_ROW_BYTES);
    for block in rows.chunks(DIRECTORY_BLOCK_ROWS) {
        bytes.clear();
        for row in block { row.encode(&mut bytes); }
        w.write_all(&bytes).map_err(io_error)?;
    }
    Ok(())
}
fn pack_identity_bytes(world:&WorldpackIdentity,placement:Option<&PlacementIdentity>)->Vec<u8>{
    let mut bytes=world.bytes.clone();
    if let Some(p)=placement{
        put_u32(&mut bytes,p.bytes.len() as u32);
        bytes.extend_from_slice(&p.bytes);
    }
    bytes
}
fn extend_road_identity(identity:&mut Vec<u8>,road:Option<&RoadManifest>){
    if let Some(r)=road { put_u32(identity,r.key.len() as u32); identity.extend_from_slice(&r.key); }
}
fn extend_village_identity(identity:&mut Vec<u8>,v:Option<&VillageManifest>){
    if let Some(v)=v{put_u32(identity,v.key.len() as u32);identity.extend_from_slice(&v.key);}
}
fn extend_snapshot_identity(identity:&mut Vec<u8>,v:Option<&SnapshotManifest>){
    if let Some(v)=v{put_u32(identity,v.key.len() as u32);identity.extend_from_slice(&v.key);}
}
fn sorted_section(
    world:&WorldpackIdentity,kind:u16,ids:&[ChunkId],
)->Result<Vec<(u16,ChunkId)>,String>{
    if ids.is_empty() || ids.len() > world.grid.chunk_count() {
        return Err(bad("invalid requested chunk count"));
    }
    let mut ids=ids.to_vec();
    ids.sort_unstable();
    if ids.windows(2).any(|s|s[0]==s[1]) || ids.iter().any(|id|world.grid.cell_coords(*id).is_none()){
        return Err(bad("duplicate or foreign requested chunk"));
    }
    Ok(ids.into_iter().map(|id|(kind,id)).collect())
}

/// Original V1 terrain-only writer; no placement identity or format guessing.
pub fn bake_worldpack(
    w: &mut (impl Write + Seek), terrain: &ForestTerrain, ids: &[ChunkId],
) -> Result<(), String> {
    let world=WorldpackIdentity::from_terrain(terrain)?;
    write_sections(w,terrain,&world,ids,None,&[],None,&[],None,&[],None)
}

/// Same directory, same terrain payload, explicit V2 placement identity.
/// Independent selected cell sets for both sections; each must be nonempty.
/// The binding holds the actual immutable layout and validated recipe witness.
pub fn bake_worldpack_with_vegetation(
    w:&mut (impl Write+Seek),binding:&PlacementWorld<'_>,
    terrain_ids:&[ChunkId],vegetation_ids:&[ChunkId],
)->Result<(),String>{
    write_sections(w,binding.terrain,&binding.world,terrain_ids,Some(binding),vegetation_ids,None,&[],None,&[],None)
}

/// Exact road owner rows and endpoint references in the original container.
#[cfg(not(feature="shipping"))]
pub fn bake_road_fixture(
    w:&mut(impl Write+Seek), fixture:&RoadFixture<'_>, terrain_ids:&[ChunkId],
    vegetation_ids:&[ChunkId], road_ids:&[ChunkId],
)->Result<(),String>{
    let b=&fixture.binding;
    write_sections(w,b.terrain,&b.world,terrain_ids,Some(b),vegetation_ids,Some(fixture),road_ids,None,&[],None)
}

/// V4 shares the exact V2/V3 sources and makes an additional village directory range mandatory.
#[cfg(not(feature="shipping"))]
pub fn bake_village_fixture(
    w:&mut(impl Write+Seek),fixture:&VillageFixture<'_>,terrain_ids:&[ChunkId],
    vegetation_ids:&[ChunkId],road_ids:&[ChunkId],village_ids:&[ChunkId],
)->Result<(),String>{
    let b=&fixture.roads.binding;
    write_sections(w,b.terrain,&b.world,terrain_ids,Some(b),vegetation_ids,Some(&fixture.roads),road_ids,Some(fixture),village_ids,None)
}
/// Complete road and village layout sections are mandatory and not selectable.
/// W1/W2 terrain/vegetation pages remain separately selected, not globally complete.
#[cfg(not(feature="shipping"))]
pub fn bake_layout_snapshot(w:&mut(impl Write+Seek),f:&SnapshotFixture<'_>,terrain_ids:&[ChunkId],vegetation_ids:&[ChunkId])->Result<(),String>{
    let roads=&f.villages.roads;let b=&roads.binding;
    write_sections(w,b.terrain,&b.world,terrain_ids,Some(b),vegetation_ids,Some(roads),&f.manifest.road_pages,
        Some(&f.villages),&f.manifest.village_pages,Some(f))
}
fn write_sections(
    w:&mut (impl Write+Seek),terrain:&ForestTerrain,world:&WorldpackIdentity,
    terrain_ids:&[ChunkId],binding:Option<&PlacementWorld<'_>>,vegetation_ids:&[ChunkId],
    roads:Option<&RoadFixture<'_>>,road_ids:&[ChunkId],
    villages:Option<&VillageFixture<'_>>,village_ids:&[ChunkId],snapshot:Option<&SnapshotFixture<'_>>,
)->Result<(),String>{
    let mut keys=sorted_section(world,TERRAIN_SECTION,terrain_ids)?;
    if binding.is_some(){
        keys.extend(sorted_section(world,VEGETATION_SECTION,vegetation_ids)?);
    }else if !vegetation_ids.is_empty(){
        return Err(bad("vegetation rows require a validated placement binding"));
    }
    if roads.is_some() {
        if binding.is_none(){return Err(bad("roads require placement binding"));}
        keys.extend(sorted_section(world,ROAD_SECTION,road_ids)?);
    } else if !road_ids.is_empty(){return Err(bad("missing road fixture binding"));}
    if villages.is_some(){
        if roads.is_none(){return Err(bad("villages require road fixture binding"));}
        keys.extend(sorted_section(world,VILLAGE_SECTION,village_ids)?);
    }else if !village_ids.is_empty(){return Err(bad("missing village fixture binding"));}
    if let Some(f)=snapshot{
        if villages.is_none()||roads.is_none()||road_ids!=f.manifest.road_pages.as_slice()
            ||village_ids!=f.manifest.village_pages.as_slice(){return Err(bad("complete layout requires exact complete directory sets"));}
        keys.push((SNAPSHOT_SECTION,SNAPSHOT_CELL));
    }
    if w.seek(SeekFrom::End(0)).map_err(io_error)? != 0 {
        return Err(bad("required fresh empty output"));
    }
    let mut identity=pack_identity_bytes(world,binding.map(|b|b.identity.as_ref()));
    extend_road_identity(&mut identity,roads.map(|r|r.manifest.as_ref()));
    extend_village_identity(&mut identity,villages.map(|v|v.manifest.as_ref()));
    extend_snapshot_identity(&mut identity,snapshot.map(|f|f.manifest.as_ref()));
    let version=if snapshot.is_some(){WORLDPACK_LAYOUT_SNAPSHOT_VERSION}else if villages.is_some(){WORLDPACK_VILLAGE_FIXTURE_VERSION}else if roads.is_some(){WORLDPACK_ROAD_FIXTURE_VERSION}else if binding.is_some(){WORLDPACK_PLACEMENT_VERSION}else{WORLDPACK_VERSION};
    let mut header=Vec::new();
    header.extend_from_slice(MAGIC);
    put_u32(&mut header,version);
    put_u32(&mut header,identity.len() as u32);
    put_u32(&mut header,keys.len() as u32);
    header.extend_from_slice(&identity);
    w.write_all(&header).map_err(io_error)?;
    let dir_start=header.len() as u64;
    write_directory_padding(w,keys.len())?;
    let mut rows=Vec::with_capacity(keys.len());
    for (kind,id) in keys{
        // Only one bounded page built/written at a time; terrain generation
        // and vegetation generation do not have a second implementation.
        let raw=match kind{
            TERRAIN_SECTION=>TerrainPage::bake(world,terrain,id)?.encode()?,
            VEGETATION_SECTION=>binding.ok_or_else(||bad("missing placement binding"))?.generate(id)?.encode()?,
            ROAD_SECTION=>roads.ok_or_else(||bad("missing road fixture"))?.payload(id),
            VILLAGE_SECTION=>villages.ok_or_else(||bad("missing village fixture"))?.payload(id),
            SNAPSHOT_SECTION=>snapshot.ok_or_else(||bad("missing complete layout fixture"))?.payload(),
            _=>return Err(bad("unknown section")),
        };
        let offset=w.stream_position().map_err(io_error)?;
        w.write_all(&raw).map_err(io_error)?;
        rows.push(DirectoryRow{id,kind,offset,len:raw.len() as u32,checksum:checksum(&raw)});
    }
    let end=w.stream_position().map_err(io_error)?;
    w.seek(SeekFrom::Start(dir_start)).map_err(io_error)?;
    write_directory_rows(w,&rows)?;
    w.seek(SeekFrom::Start(end)).map_err(io_error)?;
    w.flush().map_err(io_error)
}

/// Only the bounded directory is resident on open; individual payloads are
/// verified on request. V1 and V2 require their respective exact independently
/// supplied identities; unknown sections or identity versions are rejected.
pub struct WorldpackReader<R>{
    r:R,
    world:WorldpackIdentity,
    placement:Option<Arc<PlacementIdentity>>,
    rows:Vec<DirectoryRow>,
    terrain_count:usize,
    vegetation_end:usize,
    road_manifest:Option<Arc<RoadManifest>>,
    road_end:usize,
    village_manifest:Option<Arc<VillageManifest>>,
    village_end:usize,
    snapshot_manifest:Option<Arc<SnapshotManifest>>,
}
impl<R:Read+Seek> WorldpackReader<R>{
    /// Original terrain-only reader. Explicit V2 packs cannot be opened here.
    pub fn open(r:R,expected:&ForestTerrain)->Result<Self,String>{
        Self::open_sections(r,WorldpackIdentity::from_terrain(expected)?,None,None,None,None)
    }

    /// The caller must supply the actual finalized binding, or an explicitly
    /// distinct nonshipping fixture binding. Never trust a pack as the world
    /// source; discard the reader on a true layout/owner replacement.
    pub fn open_with_vegetation(r:R,expected:&PlacementWorld<'_>)->Result<Self,String>{
        Self::open_sections(r,expected.world.clone(),Some(expected.identity.clone()),None,None,None)
    }
    /// Same independently prepared nonshipping source. V2 and V3 are not interchangeable.
    #[cfg(not(feature="shipping"))]
    pub fn open_road_fixture(r:R,f:&RoadFixture<'_>)->Result<Self,String>{
        Self::open_sections(r,f.binding.world.clone(),Some(f.binding.identity.clone()),Some(f.manifest.clone()),None,None)
    }
    #[cfg(not(feature="shipping"))]
    pub fn open_village_fixture(r:R,f:&VillageFixture<'_>)->Result<Self,String>{
        let b=&f.roads.binding;
        Self::open_sections(r,b.world.clone(),Some(b.identity.clone()),Some(f.roads.manifest.clone()),Some(f.manifest.clone()),None)
    }
    #[cfg(not(feature="shipping"))]
    pub fn open_layout_snapshot(r:R,f:&SnapshotFixture<'_>)->Result<Self,String>{
        let v=&f.villages;let b=&v.roads.binding;
        Self::open_sections(r,b.world.clone(),Some(b.identity.clone()),Some(v.roads.manifest.clone()),Some(v.manifest.clone()),Some(f.manifest.clone()))
    }
    fn open_sections(
        mut r:R,world:WorldpackIdentity,placement:Option<Arc<PlacementIdentity>>,
        road_manifest:Option<Arc<RoadManifest>>,village_manifest:Option<Arc<VillageManifest>>,
        snapshot_manifest:Option<Arc<SnapshotManifest>>,
    )->Result<Self,String>{
        let mut identity=pack_identity_bytes(&world,placement.as_deref());
        extend_road_identity(&mut identity,road_manifest.as_deref());
        extend_village_identity(&mut identity,village_manifest.as_deref());
        extend_snapshot_identity(&mut identity,snapshot_manifest.as_deref());
        let version=if snapshot_manifest.is_some(){WORLDPACK_LAYOUT_SNAPSHOT_VERSION}else if village_manifest.is_some(){WORLDPACK_VILLAGE_FIXTURE_VERSION}else if road_manifest.is_some(){WORLDPACK_ROAD_FIXTURE_VERSION}else if placement.is_some(){WORLDPACK_PLACEMENT_VERSION}else{WORLDPACK_VERSION};
        let file_len=r.seek(SeekFrom::End(0)).map_err(io_error)?;
        r.seek(SeekFrom::Start(0)).map_err(io_error)?;
        let mut fixed=[0;HEADER_FIXED_BYTES as usize];
        r.read_exact(&mut fixed).map_err(io_error)?;
        let mut b=Bytes::new(&fixed);
        if &b.take::<8>()?!=MAGIC||b.u32()?!=version{
            return Err(bad("unsupported magic/version for requested identity domain"));
        }
        if usize::try_from(b.u32()?).map_err(|_|bad("identity length overflow"))?!=identity.len(){
            return Err(bad("foreign identity length"));
        }
        let count=usize::try_from(b.u32()?).map_err(|_|bad("directory count overflow"))?;
        let limit=world.grid.chunk_count()*(if village_manifest.is_some(){4}else if road_manifest.is_some(){3}else if placement.is_some(){2}else{1})+usize::from(snapshot_manifest.is_some());
        if count==0||count>limit{return Err(bad("directory count bound"));}
        let mut actual_identity=vec![0;identity.len()];
        r.read_exact(&mut actual_identity).map_err(io_error)?;
        if actual_identity!=identity{return Err(bad("foreign world/terrain/placement/build identity"));}
        let mut next=HEADER_FIXED_BYTES+actual_identity.len() as u64+count as u64*DIRECTORY_BYTES;
        if next>file_len{return Err(bad("truncated directory"));}
        let mut rows:Vec<DirectoryRow>=Vec::with_capacity(count);
        let mut terrain_count=0usize;
        let mut vegetation_count=0usize;
        let mut road_count=0usize;
        let mut village_count=0usize;
        let mut raw = vec![0; count.min(DIRECTORY_BLOCK_ROWS) * DIRECTORY_ROW_BYTES];
        while rows.len() < count {
            let n = (count - rows.len()).min(DIRECTORY_BLOCK_ROWS);
            let block = &mut raw[..n * DIRECTORY_ROW_BYTES];
            r.read_exact(block).map_err(io_error)?;
            for row in block.chunks_exact(DIRECTORY_ROW_BYTES) {
                let mut b=Bytes::new(row);
                let id=ChunkId(b.u32()?);
                let kind=b.u16()?;
                if b.u16()?!=0||world.grid.cell_coords(id).is_none()
                    || rows.last().is_some_and(|p|p.key()>=(kind,id)){
                    return Err(bad("foreign, duplicate or unsorted directory entry"));
                }
                let offset=b.u64()?;
                let len=b.u32()?;
                let checksum=b.u64()?;
                let len_ok=match kind{
                    TERRAIN_SECTION=>{
                        terrain_count+=1;
                        (PAGE_BASE_BYTES..=PAGE_MAX_BYTES).contains(&(len as usize))
                    },
                    VEGETATION_SECTION=>{
                        vegetation_count+=1;
                        placement.as_ref().is_some_and(|p|p.len_allowed(len as usize))
                    },
                    ROAD_SECTION=>{
                        road_count+=1;
                        road_manifest.as_ref().is_some_and(|m|road_graph::len_allowed(len as usize)&&m.expected(id)==checksum)
                    },
                    VILLAGE_SECTION=>{
                        village_count+=1;
                        village_manifest.as_ref().is_some_and(|m|road_graph::village_len_allowed(len as usize)&&m.expected(id)==checksum)
                    },
                    SNAPSHOT_SECTION=>snapshot_manifest.as_ref().is_some_and(|m|id==SNAPSHOT_CELL&&road_graph::snapshot_len_allowed(len as usize)&&m.page_checksum==checksum),
                    _=>false,
                };
                if offset!=next||!len_ok{return Err(bad("unknown section, overlapping or invalid page interval"));}
                next=next.checked_add(u64::from(len)).ok_or_else(||bad("page interval overflow"))?;
                if next>file_len{return Err(bad("truncated page interval"));}
                rows.push(DirectoryRow{id,kind,offset,len,checksum});
            }
        }
        if next!=file_len{return Err(bad("unindexed trailing bytes"));}
        let vegetation_end=terrain_count+vegetation_count;
        let road_end=vegetation_end+road_count;
        let village_end=road_end+village_count;
        if terrain_count==0 || (placement.is_some() && vegetation_count==0)
            || (road_manifest.is_some() && road_count==0)
            || (village_manifest.is_some() && village_count==0){
            return Err(bad("required section missing"));
        }
        if let Some(m)=&snapshot_manifest{
            if rows.len()!=village_end+1
                ||rows[vegetation_end..road_end].iter().map(|r|r.id).ne(m.road_pages.iter().copied())
                ||rows[road_end..village_end].iter().map(|r|r.id).ne(m.village_pages.iter().copied()){
                return Err(bad("partial or excessive complete layout directory"));
            }
        }
        if snapshot_manifest.is_none()&&village_end!=rows.len(){
            return Err(bad("required section missing"));
        }
        Ok(Self{r,world,placement,rows,terrain_count,vegetation_end,road_manifest,road_end,village_manifest,village_end,snapshot_manifest})
    }
    /// Terrain IDs only, preserving the original V1 API.
    pub fn chunk_ids(&self)->impl ExactSizeIterator<Item=ChunkId>+'_{
        self.rows[..self.terrain_count].iter().map(|r|r.id)
    }
    pub fn vegetation_chunk_ids(&self)->impl ExactSizeIterator<Item=ChunkId>+'_{
        self.rows[self.terrain_count..self.vegetation_end].iter().map(|r|r.id)
    }
    pub fn road_chunk_ids(&self)->impl ExactSizeIterator<Item=ChunkId>+'_{
        self.rows[self.vegetation_end..self.road_end].iter().map(|r|r.id)
    }
    pub fn village_chunk_ids(&self)->impl ExactSizeIterator<Item=ChunkId>+'_{
        self.rows[self.road_end..self.village_end].iter().map(|r|r.id)
    }
    pub fn read_village(&mut self,id:ChunkId)->Result<Option<VillagePage>,String>{
        if self.village_manifest.is_none(){return Err(bad("pack has no village fixture section"));}
        let Some(raw)=self.read_payload(VILLAGE_SECTION,id)? else{return Ok(None);};
        VillagePage::decode_mode(self.world.grid,id,&raw,self.snapshot_manifest.is_some()).map(Some)
    }
    /// Reads the fully admitted W5 planning fixture. An incomplete/altered
    /// row or reference must fail, not produce an apparently complete layout.
    pub fn read_layout_snapshot(&mut self)->Result<CompleteLayoutRows,String>{
        let expected=self.snapshot_manifest.clone().ok_or_else(||bad("pack has no complete layout snapshot"))?;
        let raw=self.read_payload(SNAPSHOT_SECTION,SNAPSHOT_CELL)?.ok_or_else(||bad("missing snapshot metadata"))?;
        let metadata=LayoutSnapshot::decode(self.world.grid,&raw)?;
        if metadata!=expected.expected{return Err(bad("foreign snapshot original order or road set"));}
        let mut roads=Vec::with_capacity(metadata.road_ids.len());
        let mut references=Vec::with_capacity(metadata.road_ids.len());
        for &id in &expected.road_pages{
            let page=self.read_roads(id)?.ok_or_else(||bad("missing complete road page"))?;
            roads.extend(page.owned);references.extend(page.refs);
        }
        roads.sort_unstable_by_key(|r|r.id);references.sort_unstable();
        if references!=metadata.road_ids{return Err(bad("snapshot dangling or duplicated road reference"));}
        let mut villages=Vec::with_capacity(metadata.village_order.len());
        for id in &metadata.village_order{
            villages.push(self.read_village(ChunkId(id.0))?.ok_or_else(||bad("missing complete village page"))?);
        }
        metadata.verify_rows(&villages,&roads)?;
        Ok(CompleteLayoutRows{metadata,villages,roads})
    }
    pub fn read_roads(&mut self,id:ChunkId)->Result<Option<RoadPage>,String>{
        if self.road_manifest.is_none(){return Err(bad("pack has no road graph fixture section"));}
        let Some(raw)=self.read_payload(ROAD_SECTION,id)? else{return Ok(None);};
        RoadPage::decode(self.world.grid,id,&raw).map(Some)
    }
    /// Resolve stable ID, never by nearest-road guess. Endpoint refs may point
    /// outside a deliberately partial selection; that is not "no such road".
    pub fn lookup_road(&mut self,id:crate::layout::RoadId)->Result<RoadLookup,String>{
        let owner=road_graph::owner(self.world.grid,id)?;
        let Some(p)=self.read_roads(owner)? else{return Ok(RoadLookup::MissingOwnerPage);};
        Ok(match p.owned.binary_search_by_key(&id,|row|row.id){
            Ok(pos)=>RoadLookup::Present(p.owned[pos]),Err(_)=>RoadLookup::KnownAbsent
        })
    }
    fn read_payload(&mut self,kind:u16,id:ChunkId)->Result<Option<Vec<u8>>,String>{
        if self.world.grid.cell_coords(id).is_none(){return Err(bad("foreign requested chunk"));}
        let Ok(at)=self.rows.binary_search_by_key(&(kind,id),DirectoryRow::key) else{return Ok(None);};
        let row=self.rows[at];
        self.r.seek(SeekFrom::Start(row.offset)).map_err(io_error)?;
        let mut raw=vec![0;row.len as usize]; // section-specific bounded length already checked
        self.r.read_exact(&mut raw).map_err(io_error)?;
        if checksum(&raw)!=row.checksum{return Err(bad("payload checksum mismatch"));}
        Ok(Some(raw))
    }
    pub fn read_chunk(&mut self,id:ChunkId)->Result<Option<TerrainPage>,String>{
        let Some(raw)=self.read_payload(TERRAIN_SECTION,id)? else{return Ok(None);};
        TerrainPage::decode(&self.world,id,&raw).map(Some)
    }
    pub fn read_vegetation(&mut self,id:ChunkId)->Result<Option<VegetationPage>,String>{
        if self.placement.is_none(){return Err(bad("terrain-only pack has no vegetation section"));}
        let Some(raw)=self.read_payload(VEGETATION_SECTION,id)? else{return Ok(None);};
        let identity=self.placement.as_ref().ok_or_else(||bad("missing placement identity"))?;
        VegetationPage::decode(&self.world,identity,id,&raw).map(Some)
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


#[cfg(test)]
mod directory_io_tests {
    use super::*;
    use crate::planet_size::{PlanetSize, PlanetSizeProfiles};
    use std::io::{self, Cursor};

    // Counts actual calls to the generic I/O delegate, not estimated system
    // calls. A limited transfer size also exercises read_exact/write_all.
    struct CountingIo<T> {
        inner: T,
        reads: Vec<usize>,
        writes: Vec<usize>,
        max_transfer: usize,
    }
    impl<T> CountingIo<T> {
        fn new(inner: T, max_transfer: usize) -> Self {
            Self { inner, reads: Vec::new(), writes: Vec::new(), max_transfer }
        }
    }
    impl<T: Read> Read for CountingIo<T> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.reads.push(buf.len());
            let n = buf.len().min(self.max_transfer);
            self.inner.read(&mut buf[..n])
        }
    }
    impl<T: Write> Write for CountingIo<T> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes.push(buf.len());
            self.inner.write(&buf[..buf.len().min(self.max_transfer)])
        }
        fn flush(&mut self) -> io::Result<()> { self.inner.flush() }
    }
    impl<T: Seek> Seek for CountingIo<T> {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> { self.inner.seek(pos) }
    }

    // Independently encode the original 28-byte representation with known
    // values. No terrain payload is claimed or generated by these index tests.
    fn rows(count: usize, first_offset: u64) -> Vec<DirectoryRow> {
        (0..count).map(|i| DirectoryRow {
            id: ChunkId(i as u32), kind: TERRAIN_SECTION,
            offset: first_offset + i as u64 * PAGE_BASE_BYTES as u64,
            len: PAGE_BASE_BYTES as u32, checksum: i as u64 + 0xabcdef0123456789,
        }).collect()
    }
    fn reference_bytes(rows: &[DirectoryRow]) -> Vec<u8> {
        let mut raw = Vec::new();
        for row in rows {
            raw.extend_from_slice(&row.id.0.to_le_bytes());
            raw.extend_from_slice(&row.kind.to_le_bytes());
            raw.extend_from_slice(&[0,0]);
            raw.extend_from_slice(&row.offset.to_le_bytes());
            raw.extend_from_slice(&row.len.to_le_bytes());
            raw.extend_from_slice(&row.checksum.to_le_bytes());
        }
        raw
    }
    #[test]
    fn directory_block_writes_preserve_format_and_bounded_tail() {
        for count in [1, DIRECTORY_BLOCK_ROWS-1, DIRECTORY_BLOCK_ROWS,
                      DIRECTORY_BLOCK_ROWS+1, DIRECTORY_BLOCK_ROWS*2+3] {
            let dir = rows(count, 0x0123456789abcdef);
            let expected = reference_bytes(&dir);
            let calls = (0..count).step_by(DIRECTORY_BLOCK_ROWS)
                .map(|first| (count-first).min(DIRECTORY_BLOCK_ROWS) * 28)
                .collect::<Vec<_>>();
            for max_transfer in [usize::MAX, 4093] {
                let mut out = CountingIo::new(Cursor::new(Vec::new()), max_transfer);
                write_directory_padding(&mut out,count).unwrap();
                assert_eq!(out.inner.get_ref().as_slice(),vec![0;count*28].as_slice());
                if max_transfer == usize::MAX { assert_eq!(out.writes,calls); }
                out.write_all(b"payload remains untouched").unwrap();
                out.seek(SeekFrom::Start(0)).unwrap();
                out.writes.clear();
                write_directory_rows(&mut out,&dir).unwrap();
                assert_eq!(out.inner.position(), expected.len() as u64);
                assert_eq!(&out.inner.get_ref()[..expected.len()],expected.as_slice());
                assert_eq!(&out.inner.get_ref()[expected.len()..],b"payload remains untouched");
                if max_transfer == usize::MAX { assert_eq!(out.writes,calls); }
                else if count > DIRECTORY_BLOCK_ROWS { assert!(out.writes.len() > calls.len()); }
            }
        }
    }

    // Index-only logical-length fixture: large declared page intervals but
    // no actual payload bytes. Reading any page cannot succeed. This is only
    // for the directory-open contract; real page/geometry tests remain separate.
    struct IndexOnly {
        prefix: Cursor<Vec<u8>>,
        logical_len: u64,
    }
    impl Read for IndexOnly {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> { self.prefix.read(buf) }
    }
    impl Seek for IndexOnly {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            if pos == SeekFrom::End(0) {
                self.prefix.set_position(self.logical_len);
                Ok(self.logical_len)
            } else { self.prefix.seek(pos) }
        }
    }
    fn index_reader(prefix: Vec<u8>, logical_len: u64, max_transfer: usize)
        -> CountingIo<IndexOnly> {
        CountingIo::new(IndexOnly { prefix: Cursor::new(prefix), logical_len },max_transfer)
    }
    #[test]
    fn directory_block_open_validates_across_boundaries_without_reading_payloads() {
        let t = PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml"))
            .unwrap().get(PlanetSize::Small).with_curated_layout().terrain(ATLAS_SEED).unwrap();
        let world = WorldpackIdentity::from_terrain(&t).unwrap();
        let identity = pack_identity_bytes(&world,None);
        let count = DIRECTORY_BLOCK_ROWS+1;
        assert!(count <= world.grid.chunk_count());
        let mut prefix = MAGIC.to_vec();
        put_u32(&mut prefix,WORLDPACK_VERSION);
        put_u32(&mut prefix,identity.len() as u32);
        put_u32(&mut prefix,count as u32);
        prefix.extend_from_slice(&identity);
        let dir_start = prefix.len();
        let first = (dir_start+count*28) as u64;
        let dir = rows(count,first);
        prefix.extend_from_slice(&reference_bytes(&dir));
        let logical_len = first + count as u64 * PAGE_BASE_BYTES as u64;
        let expected_ids = dir.iter().map(|r| r.id).collect::<Vec<_>>();
        let mut reader = WorldpackReader::open(index_reader(prefix.clone(),logical_len,usize::MAX),&t).unwrap();
        assert_eq!(reader.chunk_ids().collect::<Vec<_>>(),expected_ids);
        assert_eq!(reader.r.reads,vec![20,identity.len(),DIRECTORY_BLOCK_ROWS*28,28]);
        assert_eq!(reader.r.inner.prefix.position(),first);
        assert!(reader.vegetation_chunk_ids().next().is_none());
        assert!(reader.read_chunk(ChunkId(0)).is_err()); // no fabricated payload
        let reader = WorldpackReader::open(index_reader(prefix.clone(),logical_len,4093),&t).unwrap();
        assert_eq!(reader.chunk_ids().collect::<Vec<_>>(),expected_ids);
        assert!(reader.r.reads.len()>4); // short reads still assemble whole blocks

        let reject = |raw: Vec<u8>, length: u64, why: &str| {
            let result = WorldpackReader::open(index_reader(raw,length,usize::MAX),&t);
            assert!(matches!(result,Err(e) if e.contains(why)),"expected rejection: {why}");
        };
        let boundary = dir_start + DIRECTORY_BLOCK_ROWS*28;
        for bad_id in [DIRECTORY_BLOCK_ROWS as u32-1, DIRECTORY_BLOCK_ROWS as u32-2, u32::MAX] {
            let mut raw = prefix.clone();
            raw[boundary..boundary+4].copy_from_slice(&bad_id.to_le_bytes());
            reject(raw,logical_len,"foreign, duplicate or unsorted directory entry");
        }
        let mut raw = prefix.clone();
        raw[boundary+6] = 1; // reserved at the first row of the next block
        reject(raw,logical_len,"foreign, duplicate or unsorted directory entry");
        let mut raw = prefix.clone();
        raw[boundary+4..boundary+6].copy_from_slice(&3u16.to_le_bytes()); // unknown section
        reject(raw,logical_len,"unknown section, overlapping or invalid page interval");
        for bad_offset in [dir[count-1].offset-1,dir[count-1].offset+1] {
            let mut raw = prefix.clone();
            raw[boundary+8..boundary+16].copy_from_slice(&bad_offset.to_le_bytes());
            reject(raw,logical_len,"unknown section, overlapping or invalid page interval");
        }
        for bad_len in [PAGE_BASE_BYTES as u32-1,PAGE_MAX_BYTES as u32+1] {
            let mut raw = prefix.clone();
            raw[boundary+16..boundary+20].copy_from_slice(&bad_len.to_le_bytes());
            reject(raw,logical_len,"unknown section, overlapping or invalid page interval");
        }
        // Directory truncated mid-row (including a lying/short I/O source),
        // and complete directory with too few/too many logical payload bytes.
        for short in [dir_start+DIRECTORY_BLOCK_ROWS*28-1,boundary+5] {
            reject(prefix[..short].to_vec(),short as u64,"truncated directory");
            reject(prefix[..short].to_vec(),logical_len,"worldpack I/O:");
        }
        reject(prefix.clone(),logical_len-1,"truncated page interval");
        reject(prefix,logical_len+1,"unindexed trailing bytes");
    }
}

#[path = "world_design/release_worldpack.rs"]
pub mod release;
