//! E243: a sparse scalar frost mask on the reference sphere, not terrain.
//! Missing tiles are entirely frozen; legacy completed tiles cost one marker.
//! Explicit compact storage instead represents completed tiles as exact runs.
//! Coordinates and area are independent of view/LOD, elevation and render origin.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[path = "frost_clear_runs.rs"]
mod clear_runs;
#[path = "frost_tile_store.rs"]
mod tile_store;
#[path = "compact_frost_codec.rs"]
mod compact_frost_codec;
#[path="global_paged_frost.rs"]
mod paged_frost;
pub use paged_frost::{PagedFrostBuilder,PagedFrostBinding,write_paged_frost,read_paged_frost,verify_paged_frost_against,MAX_PAGED_FROST_FRAME_BYTES};
pub use compact_frost_codec::{decode_compact_frost, encode_compact_frost, MAX_COMPACT_FROST_CODEC_BYTES};
pub use clear_runs::{ClearRun, ClearSquare};
pub use tile_store::{CompactFrostLimits, CompactFrostSnapshot, CompactFrostStorage,
    COMPACT_FROST_SNAPSHOT_VERSION, WIDE_COMPACT_FROST_SNAPSHOT_VERSION, compact_frost_snapshot_version};
use tile_store::TileStore;

pub const FROST_VERSION: u16 = 1;
pub const FULL_FROST: u8 = 255;
const TILE_EDGE: u32 = 16;
const LEGACY_MAX_FACE_RESOLUTION: u32 = 8192;
pub const FINE_FROST_VERSION: u16 = 2;
pub const SMALL_FACE_RESOLUTION: u32 = 131_072;
/// Historic 4km-diameter raster. Preserve its exact save/wire recipe.
pub const FINE_FACE_RESOLUTION: u32 = 262_144;
pub const LARGE_FACE_RESOLUTION: u32 = 1_048_576;
pub const MAX_FACE_RESOLUTION: u32 = LARGE_FACE_RESOLUTION;
// Fine full-tile markers are cheap, but never enumerate a planetary-scale
// fine cap or accept an unbounded partial-cell operation.
const MAX_FINE_BRUSH_TILES: usize = 400_000;
// Compact clear-only pruning is exact but a highly fragmented boundary
// may still require quadtree visits. Bound these before actual mutation.
const MAX_COMPACT_BRUSH_NODES:usize=MAX_FINE_BRUSH_TILES*8;
const MAX_FINE_SCAN_CELLS: usize = 4_000_000;
const COVERAGE_DEPTH: u8 = 8;

/// Canonical chart: dominant X, then Y, then Z breaks edge/corner ties.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum FrostFace {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}
impl FrostFace {
    pub const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];
    /// u,v in [-1,1], shared vertices across face boundaries.
    pub fn direction(self, u: f64, v: f64) -> DVec3 {
        let p = match self {
            Self::PosX => DVec3::new(1.0, v, -u),
            Self::NegX => DVec3::new(-1.0, v, u),
            Self::PosY => DVec3::new(u, 1.0, -v),
            Self::NegY => DVec3::new(u, -1.0, v),
            Self::PosZ => DVec3::new(u, v, 1.0),
            Self::NegZ => DVec3::new(-u, v, -1.0),
        };
        p.normalize()
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct FrostCell {
    pub face: FrostFace,
    pub x: u32,
    pub y: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct FrostTileKey {
    pub face: FrostFace,
    pub x: u32,
    pub y: u32,
}
/// In a Mixed tile values are row-major (x fastest), each in [0,255].
/// All-zero is canonically Clear; all-255 is represented by omission.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FrostTileState {
    Clear,
    Mixed(Vec<u8>),
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrostTileSnapshot {
    pub key: FrostTileKey,
    pub state: FrostTileState,
}
/// Sorted and portable; no hash seed or dense planet allocation is serialized.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrostSnapshot {
    pub version: u16,
    pub radius_m: f64,
    pub face_resolution: u32,
    pub tiles: Vec<FrostTileSnapshot>,
}
/// Only host-issued values are economy receipts. A guest may merge changed
/// tiles idempotently; merging does not generate another economic receipt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThawDelta {
    pub version: u16,
    pub radius_m: f64,
    pub face_resolution: u32,
    pub newly_thawed_m2: f64,
    pub changed_cells: u64,
    pub changed_tiles: Vec<FrostTileSnapshot>,
}
/// Host-local witness of old scalar values for exactly the tiles changed by one
/// operation. Omitted prior tile state means entirely frozen, not unknown.
/// No serialization: the existing ThawDelta remains the replication contract.
#[derive(Clone, Debug)]
pub struct BeforeTiles {
    face_resolution: u32,
    tiles: BTreeMap<FrostTileKey, Option<FrostTileState>>,
}
impl BeforeTiles {
    fn new(face_resolution: u32) -> Self {
        Self {
            face_resolution,
            tiles: BTreeMap::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.tiles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
    pub fn face_resolution(&self) -> u32 { self.face_resolution }
    /// Bounded presentation witness for the first actual changed tiles of a
    /// confirmed receipt. Missing tiles remain unknown, never pristine. The
    /// canonical full witness used by Story/receipts is not altered or cloned.
    pub(crate) fn bounded_delta_prefix(&self,delta:&ThawDelta,max_tiles:usize)->Self {
        let tiles=delta.changed_tiles.iter().take(max_tiles).filter_map(|t|
            self.tiles.get(&t.key).map(|old|(t.key,old.clone()))).collect();
        Self{face_resolution:self.face_resolution,tiles}
    }
    /// Exact changed-tile witness, not a query against the live mask. None is
    /// outside this operation's witness; Some(true) is the stored pristine
    /// state (omission), Some(false) is an actual old mixed/clear tile.
    pub fn was_pristine_tile(&self, key: FrostTileKey) -> Option<bool> {
        self.tile_state(key).map(|state|state.is_none())
    }
    /// Borrow the exact recorded preimage once per checked changed tile.
    /// Outer None is missing/invalid evidence, inner None is a witnessed
    /// pristine omission. This never consults the live post-receipt mask.
    pub(crate) fn tile_state(&self,key:FrostTileKey)->Option<Option<&FrostTileState>> {
        let count=self.face_resolution/self.face_resolution.min(TILE_EDGE);
        if key.x>=count||key.y>=count{return None;}
        self.tiles.get(&key).map(Option::as_ref)
    }
    /// Exact pre-operation scalar, including unchanged cells in changed tiles.
    /// None means invalid cell or a tile outside this operation's witness.
    pub fn frost_cell(&self, cell: FrostCell) -> Option<u8> {
        if cell.x >= self.face_resolution || cell.y >= self.face_resolution {
            return None;
        }
        let edge = self.face_resolution.min(TILE_EDGE);
        let key = FrostTileKey {
            face: cell.face,
            x: cell.x / edge,
            y: cell.y / edge,
        };
        let idx = ((cell.y % edge) * edge + cell.x % edge) as usize;
        Some(match self.tiles.get(&key)? {
            None => FULL_FROST,
            Some(FrostTileState::Clear) => 0,
            Some(FrostTileState::Mixed(v)) => v[idx],
        })
    }
}

// Exact tile geometry terms, never frost state or a save/replica field.
// Adjacent cells share the exact same four antiderivative corner terms.
// Lazy evaluation means a narrow fractional cap does not compute unrelated
// grid points. At most (16+1)^2 f64 values plus validity flags on the stack.
const TILE_AREA_CORNERS: usize = ((TILE_EDGE + 1) * (TILE_EDGE + 1)) as usize;
#[derive(Debug)]
pub(crate) struct TileAreaTerms {
    x0: u32,
    y0: u32,
    stride: usize,
    terms: [f64; TILE_AREA_CORNERS],
    known: [bool; TILE_AREA_CORNERS],
}
impl TileAreaTerms {
    pub(crate) fn new(key: FrostTileKey, edge: u32) -> Self {
        Self {
            x0: key.x * edge,
            y0: key.y * edge,
            stride: (edge + 1) as usize,
            terms: [0.; TILE_AREA_CORNERS],
            known: [false; TILE_AREA_CORNERS],
        }
    }
    fn corner(&mut self, frost: &FrostSurface, x: u32, y: u32) -> f64 {
        debug_assert!(x >= self.x0 && y >= self.y0);
        let i = (y - self.y0) as usize * self.stride + (x - self.x0) as usize;
        if !self.known[i] {
            self.terms[i] = frost.solid_angle_term(x, y);
            self.known[i] = true;
        }
        self.terms[i]
    }
    /// Caller supplies a valid cell within the checked tile used in new().
    pub(crate) fn cell_area(&mut self, frost: &FrostSurface, cell: FrostCell) -> f64 {
        let (x, y) = (cell.x, cell.y);
        // Keep exactly the square_area_m2 arithmetic order. No compensated
        // sum, Jacobian estimate or cached prior pulse receipt enters here.
        (self.corner(frost, x + 1, y + 1)
            - self.corner(frost, x, y + 1)
            - self.corner(frost, x + 1, y)
            + self.corner(frost, x, y))
            * frost.radius_m
            * frost.radius_m
    }
}


// Moving contacts rarely repeat the exact aim, but repeatedly consume cells
// on the same local chart tiles. These are geometry-only values for this
// immutable surface shape, not heat, coverage, distance, frost bytes or a
// receipt cache. Clone/save/restore creates an empty scratch cache. 128
// boxed rows bound resident data to ~1.5 MiB even on the large planet.
const MAX_PARTIAL_GEOMETRY_TILES: usize = 128;
const TILE_GEOMETRY_CELLS: usize = (TILE_EDGE * TILE_EDGE) as usize;
#[derive(Debug)]
struct PartialGeometryTile {
    key: FrostTileKey,
    edge: u32,
    directions: [DVec3; TILE_GEOMETRY_CELLS],
    direction_known: [bool; TILE_GEOMETRY_CELLS],
    areas: [f64; TILE_GEOMETRY_CELLS],
    area_known: [bool; TILE_GEOMETRY_CELLS],
    terms: TileAreaTerms,
    last_used: u64,
}
impl PartialGeometryTile {
    fn new(key: FrostTileKey, edge: u32) -> Self {
        Self {
            key,
            edge,
            directions: [DVec3::ZERO; TILE_GEOMETRY_CELLS],
            direction_known: [false; TILE_GEOMETRY_CELLS],
            areas: [0.; TILE_GEOMETRY_CELLS],
            area_known: [false; TILE_GEOMETRY_CELLS],
            terms: TileAreaTerms::new(key, edge),
            last_used: 0,
        }
    }
    fn index(&self, cell: FrostCell) -> usize {
        debug_assert_eq!(cell.face, self.key.face);
        debug_assert_eq!(cell.x / self.edge, self.key.x);
        debug_assert_eq!(cell.y / self.edge, self.key.y);
        ((cell.y % self.edge) * self.edge + cell.x % self.edge) as usize
    }
    fn direction(&mut self, frost: &FrostSurface, cell: FrostCell) -> DVec3 {
        let i = self.index(cell);
        if !self.direction_known[i] {
            self.directions[i] = frost.cell_direction(cell).expect("valid candidate cell");
            self.direction_known[i] = true;
        }
        self.directions[i]
    }
    fn area(&mut self, frost: &FrostSurface, cell: FrostCell) -> f64 {
        let i = self.index(cell);
        if !self.area_known[i] {
            self.areas[i] = self.terms.cell_area(frost, cell);
            self.area_known[i] = true;
        }
        self.areas[i]
    }
}
#[derive(Debug, Default)]
struct PartialGeometryCache {
    rows: BTreeMap<FrostTileKey, Box<PartialGeometryTile>>,
    clock: u64,
}
impl PartialGeometryCache {
    fn tile(&mut self, key: FrostTileKey, edge: u32) -> &mut PartialGeometryTile {
        if self.rows.len() >= MAX_PARTIAL_GEOMETRY_TILES && !self.rows.contains_key(&key) {
            let victim = self
                .rows
                .iter()
                .min_by_key(|(_, r)| r.last_used)
                .map(|(k, _)| *k)
                .expect("full geometry cache");
            self.rows.remove(&victim);
        }
        self.clock = self.clock.saturating_add(1);
        let row = self
            .rows
            .entry(key)
            .or_insert_with(|| Box::new(PartialGeometryTile::new(key, edge)));
        row.last_used = self.clock;
        row
    }
}


// Scratch for one contiguous globally ordered partial consume block. Only
// tile byte access is batched, never receipt arithmetic or candidate order.
// All dirty rows flush before another annulus reads the live TileStore, on
// deterministic bounded eviction, and before returning to the caller.
const MAX_PARTIAL_WRITE_TILES: usize = 128;
struct PartialWriteTile {
    state: Option<FrostTileState>,
    dirty: bool,
    last_used: u64,
}
impl PartialWriteTile {
    fn from_live(frost: &FrostSurface, key: FrostTileKey) -> Self {
        Self {
            state: frost.tiles.get(&key).cloned(),
            dirty: false,
            last_used: 0,
        }
    }
    fn value(&self, index: usize) -> u8 {
        match &self.state {
            None => FULL_FROST,
            Some(FrostTileState::Clear) => 0,
            Some(FrostTileState::Mixed(bytes)) => bytes[index],
        }
    }
    fn write(&mut self, index: usize, to: u8, len: usize) {
        if self.state.is_none() {
            self.state = Some(FrostTileState::Mixed(vec![FULL_FROST; len]));
        }
        let Some(FrostTileState::Mixed(bytes)) = &mut self.state else {
            unreachable!("only positive actual cells can change")
        };
        debug_assert!(to < bytes[index]);
        bytes[index] = to;
        self.dirty = true;
    }
    fn flush(self, frost: &mut FrostSurface, key: FrostTileKey, len: usize) {
        if !self.dirty {
            return;
        }
        let Some(FrostTileState::Mixed(bytes)) = self.state else {
            unreachable!("actual changed tile is mixed before final canonicalization")
        };
        // Same mutator as the original per-cell path. In particular do not
        // install a Clear marker until the existing operation-final loop.
        frost
            .tiles
            .mixed_or_insert(key, len)
            .expect("validated actual changed tile")
            .copy_from_slice(&bytes);
    }
}
#[derive(Default)]
struct PartialWriteBatch {
    rows: BTreeMap<FrostTileKey, PartialWriteTile>,
    clock: u64,
}
impl PartialWriteBatch {
    fn tile<'a>(
        &'a mut self,
        frost: &mut FrostSurface,
        key: FrostTileKey,
        len: usize,
    ) -> &'a mut PartialWriteTile {
        if self.rows.len() >= MAX_PARTIAL_WRITE_TILES && !self.rows.contains_key(&key) {
            let victim = self
                .rows
                .iter()
                .min_by_key(|(_, r)| r.last_used)
                .map(|(key, _)| *key)
                .expect("full write scratch");
            self.rows
                .remove(&victim)
                .expect("owned write scratch")
                .flush(frost, victim, len);
        }
        self.clock = self.clock.saturating_add(1);
        let row = self
            .rows
            .entry(key)
            .or_insert_with(|| PartialWriteTile::from_live(frost, key));
        row.last_used = self.clock;
        row
    }
    fn flush(self, frost: &mut FrostSurface, len: usize) {
        for (key, row) in self.rows {
            row.flush(frost, key, len);
        }
    }
}

#[derive(Debug)]
pub struct FrostSurface {
    radius_m: f64,
    face_resolution: u32,
    tiles: TileStore,
    partial_cache: Option<PartialCapCache>,
    partial_geometry: PartialGeometryCache,
    // One exact fully paid whole-cap witness. This is safe across the only
    // in-place production mutations (monotonic scalar reductions and min
    // replica merges). Clone/load/new construction drop it explicitly.
    exhausted_whole_cap: Option<([u64;3],u64)>,
}

// Read-through, exact-direction-only work cache. Not serialized, replicated or
// authoritative. Stored coverage limits depend only on the cap geometry;
// every actual removal still checks the current monotonic tile scalar.
const MAX_CACHED_PARTIAL_CELLS: usize = 262_144;
const MAX_CACHED_PARTIAL_TILES: usize = 16_384;
/// Conservative radial bounds for a wide, partial cap's real candidate tile.
/// Lower/upper use the same normalized cube-chart Lipschitz bound as collection.
#[derive(Clone, Copy, Debug)]
struct WideTileBand {
    key: FrostTileKey,
    full: bool,
    lower: f64,
    upper: f64,
}
#[derive(Debug)]
struct PartialCapCache {
    center: DVec3,
    chord: f64,
    tiles: Vec<(FrostTileKey, bool)>,
    originals: BTreeMap<FrostTileKey, bool>,
    /// Ephemeral wide path. Never retained across pulses: identical live frost
    /// after clone/save/merge must have the same finite work allowance.
    wide_bands: Option<Vec<WideTileBand>>,
    cutoff: f64,
    previous_squared: f64,
    finished: bool,
    exhausted: bool,
    pending: Vec<(f64, FrostCell, u8)>,
    min_quantum: f64,
    boundary_tiles: Vec<FrostTileKey>,
    boundary_cursor: usize,
    boundary_coverage: BTreeMap<FrostTileKey, Vec<u8>>,
    pulse_count: usize,
}
impl PartialCapCache {
    fn matches(&self, center: DVec3, chord: f64) -> bool {
        self.center.to_array().map(f64::to_bits) == center.to_array().map(f64::to_bits)
            && self.chord.to_bits() == chord.to_bits()
    }
    fn can_retain(&self) -> bool {
        self.wide_bands.is_none() && (self.exhausted
            || (self.tiles.len() <= MAX_CACHED_PARTIAL_TILES
                && self.pending.capacity() <= MAX_CACHED_PARTIAL_CELLS))
    }
}
impl Clone for FrostSurface {
    fn clone(&self) -> Self {
        Self {
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            tiles: self.tiles.clone(),
            partial_cache: None,
            partial_geometry: PartialGeometryCache::default(),
            exhausted_whole_cap: None,
        }
    }
}
fn unit(direction: DVec3) -> Option<DVec3> {
    if !direction.is_finite() {
        return None;
    }
    let scale = direction.abs().max_element();
    if scale <= 0.0 {
        return None;
    }
    Some((direction / scale).normalize())
}

impl FrostSurface {
    /// Resolution is power-of-two 1..262144; tiles are 16² except on very small
    /// test planets. This bounds indexing while keeping initial memory O(1).
    pub fn new(radius_m: f64, face_resolution: u32) -> Result<Self, String> {
        // Never reinterpret a new large sparse world as a legacy leaf-map
        // snapshot or widen acceptance of historical FrostSnapshot bytes.
        if face_resolution > FINE_FACE_RESOLUTION {
            return Err("wide frost raster requires explicit compact storage".into());
        }
        Self::new_validated_shape(radius_m, face_resolution)
    }
    fn new_validated_shape(radius_m: f64, face_resolution: u32) -> Result<Self, String> {
        if !radius_m.is_finite()
            || radius_m <= 0.0
            || !(4.0 * std::f64::consts::PI * radius_m * radius_m).is_finite()
            || radius_m * radius_m <= 0.0
        {
            return Err("invalid reference sphere radius".into());
        }
        if !face_resolution.is_power_of_two() || face_resolution > MAX_FACE_RESOLUTION {
            return Err("face resolution must be a power of two in 1..1048576".into());
        }
        // The public stored_tiles() contract is usize. Reject a shape that
        // could not represent a full logical clear count on this target.
        let tile_side = u64::from(face_resolution / face_resolution.min(TILE_EDGE));
        if usize::try_from(6 * tile_side * tile_side).is_err() {
            return Err("frost raster exceeds platform count capacity".into());
        }
        Ok(Self {
            radius_m,
            face_resolution,
            tiles: TileStore::legacy(),
            partial_cache: None,
            partial_geometry: PartialGeometryCache::default(),
            exhausted_whole_cap: None,
        })
    }
    /// Explicit new storage only. The caller must select a matching
    /// compact outer save/replication identity; existing callers stay legacy.
    pub fn new_compact(radius_m: f64, face_resolution: u32) -> Result<Self, String> {
        let mut result = Self::new_validated_shape(radius_m, face_resolution)?;
        let edge = result.tile_edge();
        result.tiles = TileStore::compact(face_resolution / edge, edge)?;
        Ok(result)
    }
    pub fn is_compact(&self) -> bool {
        self.tiles.is_compact()
    }
    // Per-operation leaf delta shape remains V1/V2, irrespective of how
    // canonical state is encoded. The outer world profile must distinguish
    // compact snapshots from legacy before accepting any network/save data.
    fn wire_version(&self) -> u16 {
        if self.face_resolution > LEGACY_MAX_FACE_RESOLUTION {
            FINE_FROST_VERSION
        } else {
            FROST_VERSION
        }
    }
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
    pub fn face_resolution(&self) -> u32 {
        self.face_resolution
    }
    pub fn tile_edge(&self) -> u32 {
        self.face_resolution.min(TILE_EDGE)
    }
    pub fn stored_tiles(&self) -> usize {
        self.tiles.len()
    }
    pub fn allocated_frost_bytes(&self) -> usize {
        self.tiles.allocated_mixed_bytes()
    }
    pub fn compact_storage(&self) -> Option<CompactFrostStorage> {
        self.tiles.compact_storage()
    }
    /// Valid key with no leaf == pristine frozen. Invalid key == None.
    /// No global snapshot or expansion of completed tile intervals.
    pub fn tile_state(&self, key: FrostTileKey) -> Option<Option<&FrostTileState>> {
        let side = self.face_resolution / self.tile_edge();
        if key.x >= side || key.y >= side { return None; }
        Some(self.tiles.get(&key))
    }
    pub fn nonpristine_square(&self, square: ClearSquare) -> Option<bool> {
        self.tiles.nonpristine_square(self.face_resolution / self.tile_edge(), square)
    }
    pub fn compact_covers_square(&self, square: ClearSquare) -> Option<bool> {
        self.tiles.compact_covers_square(square)
    }
    /// Compact-only true remaining tile cursor, not a closest-world query.
    /// Read actual intra-tile scalars to select a positive remaining cell.
    pub fn first_compact_uncovered(&self, start: Option<FrostTileKey>) -> Result<Option<FrostTileKey>, String> {
        self.tiles.first_uncovered(start).map_err(str::to_owned)
    }
    pub fn first_compact_uncovered_square(&self, square: ClearSquare) -> Result<Option<FrostTileKey>, String> {
        self.tiles.first_uncovered_square(square).map_err(str::to_owned)
    }
    /// Canonical maximal half-open Morton intervals without allocation or
    /// enumeration of fully thawed individual tile markers.
    pub fn compact_clear_run_rows(&self)->Option<impl Iterator<Item=ClearRun>+'_>{
        self.tiles.clear_run_rows()
    }
    /// Immutable pinned compact cut: actual Morton index shards and mixed
    /// leaves remain shared until a later authoritative scalar mutation.
    /// No legacy leaf expansion, scalar copy, second wallet or work cache.
    pub fn pin_compact_cut(&self)->Result<Self,String>{
        if !self.is_compact(){return Err("only selected compact frost supports a paged cut".into());}
        Ok(self.clone())
    }
    /// Check the full immutable predecessor cut before an async candidate
    /// may replace it. Pointer identity is not a world/owner identity: the
    /// authoritative caller must additionally validate those and its source
    /// sequence. Independently reconstructed nonempty indices fail closed.
    pub(crate) fn same_compact_cut(&self, other:&Self)->bool{
        self.radius_m.to_bits()==other.radius_m.to_bits()
            &&self.face_resolution==other.face_resolution
            &&self.tiles.same_compact_cut(&other.tiles)
    }
    pub fn compact_clear_run_rows_from(&self,after:Option<(FrostFace,u64)>)->Option<impl Iterator<Item=ClearRun>+'_>{
        self.tiles.clear_run_rows_from(after)
    }
    pub fn compact_mixed_rows_from(&self,after:Option<(FrostFace,u64)>)->Option<impl Iterator<Item=(FrostTileKey,&[u8])>+'_>{
        self.tiles.mixed_rows_from(after)
    }
    pub fn compact_morton_key(&self,key:FrostTileKey)->Option<u64>{self.tiles.compact_morton_key(key)}
    /// Disjoint analytic blocks of the actual compact clear mask, never an
    /// expanded iterator over every cleared tile.
    pub fn compact_clear_squares(&self) -> Option<impl Iterator<Item = ClearSquare> + '_> {
        self.tiles.clear_squares()
    }
    pub fn compact_mixed_rows(&self) -> Option<impl Iterator<Item = (FrostTileKey, &[u8])> + '_> {
        self.tiles.mixed_rows()
    }
    pub fn total_area_m2(&self) -> f64 {
        4.0 * std::f64::consts::PI * self.radius_m * self.radius_m
    }
    fn grid_uv(&self, x: f64) -> f64 {
        -1.0 + 2.0 * x / f64::from(self.face_resolution)
    }
    pub fn cell_at(&self, direction: DVec3) -> Option<FrostCell> {
        let p = unit(direction)?;
        let a = p.abs();
        let (face, u, v) = if a.x >= a.y && a.x >= a.z {
            if p.x >= 0.0 {
                (FrostFace::PosX, -p.z / a.x, p.y / a.x)
            } else {
                (FrostFace::NegX, p.z / a.x, p.y / a.x)
            }
        } else if a.y >= a.z {
            if p.y >= 0.0 {
                (FrostFace::PosY, p.x / a.y, -p.z / a.y)
            } else {
                (FrostFace::NegY, p.x / a.y, p.z / a.y)
            }
        } else if p.z >= 0.0 {
            (FrostFace::PosZ, p.x / a.z, p.y / a.z)
        } else {
            (FrostFace::NegZ, -p.x / a.z, p.y / a.z)
        };
        let to_cell = |s: f64| {
            (((s + 1.0) * 0.5 * f64::from(self.face_resolution)).floor() as u32)
                .min(self.face_resolution - 1)
        };
        Some(FrostCell {
            face,
            x: to_cell(u),
            y: to_cell(v),
        })
    }
    fn valid_cell(&self, cell: FrostCell) -> bool {
        cell.x < self.face_resolution && cell.y < self.face_resolution
    }
    pub fn cell_direction(&self, cell: FrostCell) -> Option<DVec3> {
        self.valid_cell(cell).then(|| {
            cell.face.direction(
                self.grid_uv(f64::from(cell.x) + 0.5),
                self.grid_uv(f64::from(cell.y) + 0.5),
            )
        })
    }
    /// Reference (spherical), not planar or sloped triangle area. Integrate the
    /// exact solid angle of this projected cube quadrilateral; six faces sum
    /// to 4*pi*radius^2, including across seams. Geometry never changes it.
    pub fn cell_area_m2(&self, cell: FrostCell) -> Option<f64> {
        if !self.valid_cell(cell) {
            return None;
        }
        Some(self.square_area_m2(cell.x, cell.y, 1))
    }
    /// Exact spherical integral of a canonical complete tile, irrespective of
    /// frost state. No allocation: this is the same whole-tile area formula
    /// used when a real whole tile becomes a Clear marker.
    pub fn tile_area_m2(&self, key: FrostTileKey) -> Option<f64> {
        let edge = self.tile_edge();
        let count = self.face_resolution / edge;
        if key.x >= count || key.y >= count { return None; }
        Some(self.square_area_m2(key.x * edge, key.y * edge, edge))
    }
    /// Exact analytic area of a checked aligned tile square. An area query
    /// itself never proves the square has cleared, nor pays a receipt.
    pub fn tile_square_area_m2(&self, square: ClearSquare) -> Option<f64> {
        let edge = self.tile_edge();
        let side = self.face_resolution / edge;
        clear_runs::ClearRuns::new(side).ok()?.run_for_square(square)?;
        Some(self.square_area_m2(square.x * edge, square.y * edge, square.span * edge))
    }
    fn solid_angle_term(&self,x:u32,y:u32)->f64 {
        let u=self.grid_uv(f64::from(x));
        let v=self.grid_uv(f64::from(y));
        (u*v).atan2((1.0+u*u+v*v).sqrt())
    }
    fn square_area_m2(&self, x: u32, y: u32, edge: u32) -> f64 {
        (self.solid_angle_term(x+edge,y+edge) - self.solid_angle_term(x,y+edge)
            - self.solid_angle_term(x+edge,y) + self.solid_angle_term(x,y))
            * self.radius_m * self.radius_m
    }
    fn tile_index(&self, cell: FrostCell) -> (FrostTileKey, usize) {
        let edge = self.tile_edge();
        (
            FrostTileKey {
                face: cell.face,
                x: cell.x / edge,
                y: cell.y / edge,
            },
            ((cell.y % edge) * edge + cell.x % edge) as usize,
        )
    }
    pub fn frost_cell(&self, cell: FrostCell) -> Option<u8> {
        if !self.valid_cell(cell) {
            return None;
        }
        let (key, i) = self.tile_index(cell);
        Some(match self.tiles.get(&key) {
            None => FULL_FROST,
            Some(FrostTileState::Clear) => 0,
            Some(FrostTileState::Mixed(v)) => v[i],
        })
    }
    /// Conservative read-only tile query for the streamed visual shell.
    /// A valid omitted or mixed tile is not certified completely clear.
    pub fn tile_is_clear(&self, key: FrostTileKey) -> Option<bool> {
        let count = self.face_resolution / self.tile_edge();
        if key.x >= count || key.y >= count {
            return None;
        }
        Some(matches!(self.tiles.get(&key), Some(FrostTileState::Clear)))
    }
    pub fn frost_at(&self, direction: DVec3) -> Option<u8> {
        self.frost_cell(self.cell_at(direction)?)
    }
    /// Next cube-chart boundary along a straight body-space ray. Uniform cold
    /// or clear tiles may be traversed as units; mixed tiles stop at the actual
    /// scalar cell edge. Chart ratios yield exact planes through body origin.
    /// Caller probes just on the forward side of a boundary.
    pub(crate) fn heat_ray_span(&self,origin:DVec3,dir:DVec3,t:f64,stop:f64)->Option<(u8,f64)>{
        if !origin.is_finite()||!dir.is_finite()||!t.is_finite()||!stop.is_finite()||t<0.||stop<t{return None}
        let p=origin+dir*t;let cell=self.cell_at(p)?;
        let (key,_)=self.tile_index(cell);
        let state=self.tiles.get(&key);
        let span=if matches!(state,Some(FrostTileState::Mixed(_))){1}else{self.tile_edge()};
        let value=self.frost_cell(cell)?;
        let ix=cell.x/span*span;let iy=cell.y/span*span;
        let chart=|v:DVec3|match cell.face{
            FrostFace::PosX=>(v.x,-v.z,v.y), FrostFace::NegX=>(-v.x,v.z,v.y),
            FrostFace::PosY=>(v.y,v.x,-v.z), FrostFace::NegY=>(-v.y,v.x,v.z),
            FrostFace::PosZ=>(v.z,v.x,v.y), FrostFace::NegZ=>(-v.z,-v.x,v.y),
        };
        let(a,u,v)=chart(p);let(da,du,dv)=chart(dir);
        if a<=0.||!a.is_finite(){return None}
        let boundary=|num:f64,dnum:f64,g0:u32|->Option<f64>{
            let motion=dnum*a-num*da;
            if motion==0.{return Some(stop)}
            let k=self.grid_uv(f64::from(if motion>0.{g0+span}else{g0}));
            let velocity=dnum-k*da;
            if velocity==0.{return Some(stop)}
            let dt=-(num-k*a)/velocity;
            if !dt.is_finite(){return None}
            // A rounded chart tie may already be on the outgoing side.
            Some((t+dt.max(0.)).min(stop))
        };
        let end=boundary(u,du,ix)?.min(boundary(v,dv,iy)?);
        if end<stop{
            // A corner grazing ray may cross two adjacent chart-cell
            // boundaries less than the caller's forward probe apart. Check
            // the nearest *fine* grid plane on both axes at the exit,
            // even when the current span is a uniform tile. Fail closed if
            // the ordering cannot be resolved within the numerical guard.
            // These planes include the shared face edge at u/v=±1.
            let (major,eu,ev)=chart(origin+dir*end);
            if major<=0.||!major.is_finite(){return None}
            let near_plane=|num:f64,dnum:f64|{
                let index=((num/major+1.)*0.5*f64::from(self.face_resolution)).round()
                    .clamp(0.,f64::from(self.face_resolution));
                let b=self.grid_uv(index);
                let vel=dnum-b*da;
                vel!=0.&&(-(num-b*major)/vel).abs()<=2e-8
            };
            if near_plane(eu,du)&&near_plane(ev,dv){return None}
        }
        Some((value,end))
    }

    /// Same canonical cap and scalar availability rule as the actual budgeted
    /// mutation, without mutating state or allocating the full candidate list.
    /// A clear centre is not an exhausted footprint. Conservative failures
    /// are rejected, not treated as either free heat or an eligible miss.
    pub fn cap_has_thawable(&self,center:DVec3,radius_m:f64)->Result<bool,String>{
        let center=unit(center).ok_or("invalid brush direction")?;
        if !radius_m.is_finite()||radius_m<=0.{return Err("invalid brush radius".into())}
        let chord=2.*((radius_m/self.radius_m).min(std::f64::consts::PI)*0.5).sin();
        if self.exhausted_whole_cap==Some((center.to_array().map(f64::to_bits),chord.to_bits()))
            ||self.partial_cache.as_ref().is_some_and(|c|c.matches(center,chord)&&c.exhausted){return Ok(false)}
        let center_cell=self.cell_at(center).ok_or("invalid centre cell")?;
        let from=self.frost_cell(center_cell).ok_or("invalid centre frost")?;
        if from>0&&from>FULL_FROST-self.bounded_coverage_steps_with_area(center_cell,center,chord,
            ||self.cell_area_m2(center_cell).unwrap(),Some(from)){return Ok(true)}
        let(mut nodes,mut cells)=(MAX_COMPACT_BRUSH_NODES,MAX_FINE_SCAN_CELLS);
        for face in FrostFace::ALL{
            if self.query_cold_cap(face,0,0,self.face_resolution,center,chord,&mut nodes,&mut cells)?{return Ok(true)}
        }
        Ok(false)
    }
    #[allow(clippy::too_many_arguments)]
    fn query_cold_cap(&self,face:FrostFace,x:u32,y:u32,size:u32,center:DVec3,chord:f64,
        nodes:&mut usize,cells:&mut usize)->Result<bool,String>{
        *nodes=nodes.checked_sub(1).ok_or("cold footprint node work limit")?;
        let middle=face.direction(self.grid_uv(f64::from(x)+f64::from(size)*0.5),
            self.grid_uv(f64::from(y)+f64::from(size)*0.5));
        let d=middle.distance(center);
        let bound=2.0_f64.sqrt()*f64::from(size)/f64::from(self.face_resolution);
        if d>chord+bound+1e-14{return Ok(false)}
        let edge=self.tile_edge();let square=ClearSquare{face,x:x/edge,y:y/edge,span:size/edge};
        let clear=self.tiles.compact_covers_square(square);
        if clear==Some(true){return Ok(false)}
        let full=d+bound<=chord+1e-14||chord>=2.;
        // In the compact store every non-clear tile has positive actual
        // scalar (canonical mixed rows exclude all-zero). A wholly covered
        // subtree not covered by its clear runs proves at least one such tile.
        if full&&clear==Some(false){return Ok(true)}
        if size==edge{
            let key=FrostTileKey{face,x:x/edge,y:y/edge};
            let state=self.tiles.get(&key);
            if matches!(state,Some(FrostTileState::Clear)){return Ok(false)}
            if full{return Ok(true)}
            // The same checked leaf lookup and scalar order as frost_cell,
            // without repeating the compact Morton/map query per cell.
            let mut areas=TileAreaTerms::new(key,edge);
            for cy in y..y+edge{for cx in x..x+edge{
                *cells=cells.checked_sub(1).ok_or("cold footprint cell work limit")?;
                let cell=FrostCell{face,x:cx,y:cy};
                let index=((cy % edge)*edge+cx % edge)as usize;
                let from=match state{
                    None=>FULL_FROST,
                    Some(FrostTileState::Mixed(bytes))=>bytes[index],
                    Some(FrostTileState::Clear)=>0,
                };
                if from>0&&from>FULL_FROST-self.bounded_coverage_steps_with_area(cell,center,chord,
                    ||areas.cell_area(self,cell),Some(from)){return Ok(true)}
            }}
            return Ok(false)
        }
        let half=size/2;
        for(dx,dy)in [(0,0),(half,0),(0,half),(half,half)]{
            if self.query_cold_cap(face,x+dx,y+dy,half,center,chord,nodes,cells)?{return Ok(true)}
        }
        Ok(false)
    }
    fn mark_changed<const WITNESS: bool>(
        &self,
        key: FrostTileKey,
        changed: &mut BTreeSet<FrostTileKey>,
        before: &mut Option<BeforeTiles>,
    ) {
        let first = changed.insert(key);
        if WITNESS && first {
            before
                .as_mut()
                .expect("witness enabled")
                .tiles
                .insert(key, self.tiles.get(&key).cloned());
        }
    }
    fn thaw_cell<const WITNESS: bool>(
        &mut self,
        cell: FrostCell,
        amount: u8,
        delta: &mut ThawDelta,
        changed: &mut BTreeSet<FrostTileKey>,
        before: &mut Option<BeforeTiles>,
    ) {
        let from = self.frost_cell(cell).unwrap();
        let to = from.saturating_sub(amount);
        if from == to {
            return;
        }
        let area = self.cell_area_m2(cell).unwrap();
        self.write_measured_cell::<WITNESS>(cell,from,to,area,delta,changed,before);
    }
    fn write_measured_cell<const WITNESS: bool>(
        &mut self,cell:FrostCell,from:u8,to:u8,area:f64,
        delta:&mut ThawDelta,changed:&mut BTreeSet<FrostTileKey>,before:&mut Option<BeforeTiles>,
    ) {
        if from == to { return; }
        debug_assert!(to<from);
        let (key, i) = self.tile_index(cell);
        let len = (self.tile_edge() * self.tile_edge()) as usize;
        self.mark_changed::<WITNESS>(key, changed, before);
        let values = self.tiles.mixed_or_insert(key, len)
            .expect("validated nonzero actual frost cell");
        debug_assert_eq!(values[i],from);
        values[i] = to;
        delta.changed_cells += 1;
        delta.newly_thawed_m2 += area * f64::from(from - to) / f64::from(FULL_FROST);
    }
    /// Search only cube quadtree nodes whose enclosing chord ball overlaps the
    /// cap. Normalization of raw face points is 1-Lipschitz along the whole
    /// face (norm >= 1), hence the half-diagonal of the unnormalized square is
    /// a conservative bound even at corners. No whole-face scan for local heat.
    fn collect_tiles(
        &self,
        face: FrostFace,
        x: u32,
        y: u32,
        size: u32,
        center: DVec3,
        chord: f64,
        out: &mut Vec<(FrostTileKey, bool)>,
        max_tiles: usize,
    ) -> bool {
        let middle = face.direction(
            self.grid_uv(f64::from(x) + f64::from(size) * 0.5),
            self.grid_uv(f64::from(y) + f64::from(size) * 0.5),
        );
        let d = middle.distance(center);
        let bound = 2.0_f64.sqrt() * f64::from(size) / f64::from(self.face_resolution);
        if d > chord + bound + 1e-14 {
            return true;
        }
        let full = d + bound <= chord + 1e-14 || chord >= 2.0;
        if size == self.tile_edge() {
            if out.len() >= max_tiles {
                return false;
            }
            out.push((
                FrostTileKey {
                    face,
                    x: x / size,
                    y: y / size,
                },
                full,
            ));
            return true;
        }
        // If completely covered, emit tile keys directly without descending
        // to test the same geometric condition for every descendant.
        if full {
            let edge = self.tile_edge();
            if (size / edge) as u64 * (size / edge) as u64
                > max_tiles.saturating_sub(out.len()) as u64
            {
                return false;
            }
            for ty in y / edge..(y + size) / edge {
                for tx in x / edge..(x + size) / edge {
                    out.push((FrostTileKey { face, x: tx, y: ty }, true));
                }
            }
        } else {
            let n = size / 2;
            for (dx, dy) in [(0, 0), (n, 0), (0, n), (n, n)] {
                if !self.collect_tiles(face, x + dx, y + dy, n, center, chord, out, max_tiles) {
                    return false;
                }
            }
        }
        true
    }
    /// Only the budgeted path may skip clear geometry. The nonbudgeted
    /// historical hit-any/owner-cell fallback still visits exactly its old
    /// cap geometry. Positive budgeted work retains the same order as
    /// collect_tiles, including original row-major fully covered subtrees.
    fn collect_budgeted_candidates(
        &self,center:DVec3,chord:f64,out:&mut Vec<(FrostTileKey,bool)>,max_tiles:usize,
    )->bool{
        let mut nodes=MAX_COMPACT_BRUSH_NODES;
        for face in FrostFace::ALL{
            let ok=if self.is_compact(){
                self.collect_compact_budgeted(face,0,0,self.face_resolution,center,chord,out,max_tiles,&mut nodes)
            }else{
                self.collect_tiles(face,0,0,self.face_resolution,center,chord,out,max_tiles)
            };
            if !ok{return false;}
        }
        true
    }

    fn collect_compact_budgeted(
        &self,face:FrostFace,x:u32,y:u32,size:u32,center:DVec3,chord:f64,
        out:&mut Vec<(FrostTileKey,bool)>,max_tiles:usize,nodes:&mut usize,
    )->bool{
        if *nodes==0{return false;}
        *nodes-=1;
        // Exact same geometrical bound/face order as the legacy traversal.
        let middle=face.direction(self.grid_uv(f64::from(x)+f64::from(size)*0.5),
            self.grid_uv(f64::from(y)+f64::from(size)*0.5));
        let d=middle.distance(center);
        let bound=2.0_f64.sqrt()*f64::from(size)/f64::from(self.face_resolution);
        if d>chord+bound+1e-14{return true;}
        let edge=self.tile_edge();
        let square=ClearSquare{face,x:x/edge,y:y/edge,span:size/edge};
        if self.tiles.compact_covers_square(square)==Some(true){return true;}
        let full=d+bound<=chord+1e-14||chord>=2.0;
        if size==edge{
            if out.len()>=max_tiles{return false;}
            out.push((FrostTileKey{face,x:square.x,y:square.y},full));
            return true;
        }
        if full{
            // The old fully covered node emits row-major tile keys. Omit
            // only proved completely clear descendants; preserve the relative
            // order of every potentially payable tile and f64 receipt sum.
            let start=out.len();
            let partial_clear=self.tiles.compact_intersects_clear_square(square)==Some(true);
            if !self.emit_compact_full(square,out,max_tiles,nodes){return false;}
            if partial_clear{out[start..].sort_unstable_by_key(|(key,_)|(key.y,key.x));}
            return true;
        }
        let n=size/2;
        for(dx,dy)in [(0,0),(n,0),(0,n),(n,n)]{
            if !self.collect_compact_budgeted(face,x+dx,y+dy,n,center,chord,out,max_tiles,nodes){return false;}
        }
        true
    }

    /// The caller has already proved full geometric inclusion of this
    /// square. No cell coverage estimate or guessed Clear is introduced.
    fn emit_compact_full(
        &self,s:ClearSquare,out:&mut Vec<(FrostTileKey,bool)>,max_tiles:usize,nodes:&mut usize,
    )->bool{
        if *nodes==0{return false;}
        *nodes-=1;
        if self.tiles.compact_covers_square(s)==Some(true){return true;}
        if self.tiles.compact_intersects_clear_square(s)==Some(false){
            // Exact no-clear subtree: same bounded row-major emission.
            if u64::from(s.span)*u64::from(s.span)>max_tiles.saturating_sub(out.len())as u64{return false;}
            for y in s.y..s.y+s.span{for x in s.x..s.x+s.span{
                out.push((FrostTileKey{face:s.face,x,y},true));
            }}
            return true;
        }
        if s.span==1{
            // A valid compact single tile can only be clear or not clear;
            // this fallback is fail-closed if the index invariant breaks.
            return false;
        }
        let n=s.span/2;
        for(dx,dy)in [(0,0),(n,0),(0,n),(n,n)]{
            if !self.emit_compact_full(ClearSquare{face:s.face,x:s.x+dx,y:s.y+dy,span:n},out,max_tiles,nodes){
                return false;
            }
        }
        true
    }

    /// Positive-radius heat brush, geodesic radius on reference sphere, amount
    /// is scalar frost reduction per selected sample (255 clears it completely).
    /// Cell-center inclusion is deterministic and seam independent. For a
    /// subcell brush with no center in its cap, the owner cell gets the same
    /// amount; this intentionally quantizes the smallest impact to one cell.
    /// A zero radius or zero amount is a no-op, not an accidental refund.
    pub fn apply_disc(
        &mut self,
        center: DVec3,
        radius_m: f64,
        amount: u8,
    ) -> Result<ThawDelta, String> {
        self.apply_disc_inner::<false>(center, radius_m, amount, &mut None)
    }
    /// Same authoritative operation with an opt-in, exact pre-change witness.
    pub fn apply_disc_with_before(
        &mut self,
        center: DVec3,
        radius_m: f64,
        amount: u8,
    ) -> Result<(ThawDelta, BeforeTiles), String> {
        let mut before = Some(BeforeTiles::new(self.face_resolution));
        let delta = self.apply_disc_inner::<true>(center, radius_m, amount, &mut before)?;
        Ok((delta, before.expect("witness enabled")))
    }
    fn apply_disc_inner<const WITNESS: bool>(
        &mut self,
        center: DVec3,
        radius_m: f64,
        amount: u8,
        before: &mut Option<BeforeTiles>,
    ) -> Result<ThawDelta, String> {
        let center = unit(center).ok_or("invalid brush direction")?;
        if !radius_m.is_finite() || radius_m < 0.0 {
            return Err("invalid brush radius".into());
        }
        let mut delta = ThawDelta {
            version: self.wire_version(),
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            newly_thawed_m2: 0.0,
            changed_cells: 0,
            changed_tiles: Vec::new(),
        };
        if amount == 0 || radius_m == 0.0 {
            return Ok(delta);
        }
        let chord = 2.0 * ((radius_m / self.radius_m).min(std::f64::consts::PI) * 0.5).sin();
        let mut candidates = Vec::new();
        for face in FrostFace::ALL {
            if !self.collect_tiles(
                face,
                0,
                0,
                self.face_resolution,
                center,
                chord,
                &mut candidates,
                if self.face_resolution > LEGACY_MAX_FACE_RESOLUTION {
                    MAX_FINE_BRUSH_TILES
                } else {
                    usize::MAX
                },
            ) {
                return Err("fine frost brush exceeds sparse tile work cap".into());
            }
        }
        let edge = self.tile_edge();
        if self.face_resolution > LEGACY_MAX_FACE_RESOLUTION {
            self.check_scan_work(&candidates, amount == FULL_FROST)?;
        }
        let mut hit_any = false;
        let mut changed = BTreeSet::new();
        for (key, full) in candidates {
            if full && matches!(self.tiles.get(&key), Some(FrostTileState::Clear)) {
                hit_any = true;
                continue;
            }
            // A whole untouched tile can become one marker directly. Its
            // exact rectangular solid angle is the sum of its cell areas.
            if full && amount == FULL_FROST && !self.tiles.contains_key(&key) {
                hit_any = true;
                self.mark_changed::<WITNESS>(key, &mut changed, before);
                self.tiles.insert_clear(key).expect("validated actual clear tile");
                delta.changed_cells += u64::from(edge * edge);
                delta.newly_thawed_m2 += self.square_area_m2(key.x * edge, key.y * edge, edge);
                continue;
            }
            for y in key.y * edge..(key.y + 1) * edge {
                for x in key.x * edge..(key.x + 1) * edge {
                    let cell = FrostCell {
                        face: key.face,
                        x,
                        y,
                    };
                    if full || self.cell_direction(cell).unwrap().distance(center) <= chord + 1e-14
                    {
                        hit_any = true;
                        self.thaw_cell::<WITNESS>(cell, amount, &mut delta, &mut changed, before);
                    }
                }
            }
        }
        if !hit_any {
            self.thaw_cell::<WITNESS>(
                self.cell_at(center).unwrap(),
                amount,
                &mut delta,
                &mut changed,
                before,
            );
        }
        // Canonical compression and sorted delta representation. No dense
        // allocation or repeated tile copies during the inner loop.
        for key in changed {
            delta.changed_tiles.push(self.tiles.canonicalize_changed(key)
                .expect("actual changed tile exists"));
        }
        Ok(delta)
    }

    /// Check all explicit cell work before modifying the surface. Completely
    /// covered untouched tiles can be emitted as single clear markers; already
    /// clear tiles require no scan. Failed broad operations are transactional.
    fn check_scan_work(
        &self,
        candidates: &[(FrostTileKey, bool)],
        can_clear_full: bool,
    ) -> Result<(), String> {
        let len = (self.tile_edge() * self.tile_edge()) as usize;
        let mut scans = 0usize;
        for (key, full) in candidates {
            match self.tiles.get(key) {
                Some(FrostTileState::Clear) => continue,
                None if *full && can_clear_full => continue,
                _ => {}
            }
            scans = scans.saturating_add(len);
            if scans > MAX_FINE_SCAN_CELLS {
                return Err("fine frost brush exceeds explicit cell work cap".into());
            }
        }
        Ok(())
    }

    /// Conservative coverage of a cube-chart square by a geodesic cap. The
    /// same normalization Lipschitz bound as the tile search proves that a
    /// whole sub-square is inside/outside. Unresolved slivers are not counted.
    /// Recursion depth 8 means at most 1/256 of one fine cell edge is uncertain;
    /// no owner-cell fallback can inflate the affected area.
    fn cap_fraction(
        &self,
        face: FrostFace,
        x: f64,
        y: f64,
        size: f64,
        center: DVec3,
        chord: f64,
        depth: u8,
    ) -> f64 {
        let middle = face.direction(self.grid_uv(x + size * 0.5), self.grid_uv(y + size * 0.5));
        let d = middle.distance(center);
        let bound = 2.0_f64.sqrt() * size / f64::from(self.face_resolution);
        if d + bound <= chord || chord >= 2.0 {
            return 1.0;
        }
        if d > chord + bound || depth == COVERAGE_DEPTH {
            return 0.0;
        }
        let h = size * 0.5;
        0.25 * (self.cap_fraction(face, x, y, h, center, chord, depth + 1)
            + self.cap_fraction(face, x + h, y, h, center, chord, depth + 1)
            + self.cap_fraction(face, x, y + h, h, center, chord, depth + 1)
            + self.cap_fraction(face, x + h, y + h, h, center, chord, depth + 1))
    }

    fn cap_fraction_root(
        &self,cell:FrostCell,direction:DVec3,center:DVec3,chord:f64,
    )->f64 {
        // The annulus already evaluated the same cell centre from the exact
        // canonical chart. Use the original distance operation, not a dot
        // approximation or an algebraic rearrangement at fine resolution.
        let d=direction.distance(center);
        let bound=2.0_f64.sqrt()/f64::from(self.face_resolution);
        if d+bound<=chord || chord>=2.0 {return 1.0;}
        if d>chord+bound {return 0.0;}
        let (x,y)=(f64::from(cell.x),f64::from(cell.y));
        let face=cell.face;
        let h=0.5;
        0.25*(self.cap_fraction(face,x,y,h,center,chord,1)
            +self.cap_fraction(face,x+h,y,h,center,chord,1)
            +self.cap_fraction(face,x,y+h,h,center,chord,1)
            +self.cap_fraction(face,x+h,y+h,h,center,chord,1))
    }
    fn coverage_steps_root_with_area(
        &self,cell:FrostCell,direction:DVec3,center:DVec3,chord:f64,area:impl FnOnce()->f64,
    )->u8 {
        let f=self.cap_fraction_root(cell,direction,center,chord);
        self.coverage_steps_from_fraction(cell,f,area)
    }

    fn coverage_steps(&self, cell: FrostCell, center: DVec3, chord: f64) -> u8 {
        self.coverage_steps_with_area(cell,center,chord,||self.cell_area_m2(cell).unwrap())
    }
    fn coverage_steps_with_area(
        &self,cell:FrostCell,center:DVec3,chord:f64,area:impl FnOnce()->f64,
    )->u8 {
        let f = self.cap_fraction(
            cell.face,
            f64::from(cell.x),
            f64::from(cell.y),
            1.0,
            center,
            chord,
            0,
        );
        self.coverage_steps_from_fraction(cell,f,area)
    }
    fn coverage_steps_from_fraction(
        &self,cell:FrostCell,f:f64,area:impl FnOnce()->f64,
    )->u8 {
        if f <= 0.0 {
            return 0;
        }
        if f >= 1.0 {
            return FULL_FROST;
        }
        // Lower-bound actual spherical area, not merely chart-square fraction:
        // the smallest Jacobian on the cell times confirmed covered parametric
        // area cannot exceed the true area of that covered set. The exact
        // cell-area ledger remains unchanged; floor to conserved scalar steps.
        let umax = self
            .grid_uv(f64::from(cell.x))
            .abs()
            .max(self.grid_uv(f64::from(cell.x + 1)).abs());
        let vmax = self
            .grid_uv(f64::from(cell.y))
            .abs()
            .max(self.grid_uv(f64::from(cell.y + 1)).abs());
        let span = 2.0 / f64::from(self.face_resolution);
        let lower = f * span * span * self.radius_m * self.radius_m
            / (1.0 + umax * umax + vmax * vmax).powf(1.5);
        let area = area();
        ((lower / area * f64::from(FULL_FROST))
            .floor()
            .clamp(0.0, f64::from(FULL_FROST))) as u8
    }
    /// Exact old depth-eight classifier with an integer dyadic witness. Each
    /// accepted node contributes 4^(8-depth) leaf units; every unresolved
    /// node contributes between zero and its full leaf weight. All original
    /// fractions are multiples of 2^-16, so their recursive binary sums were
    /// exact. We may stop only when BOTH extrema quantize to the same old
    /// scalar, or both answer the requested read-only availability threshold.
    /// A returned threshold-class representative is never used for mutation.
    fn bounded_coverage_steps_with_area(
        &self, cell: FrostCell, center: DVec3, chord: f64,
        area: impl FnOnce() -> f64, query_from: Option<u8>,
    ) -> u8 {
        let x=f64::from(cell.x);let y=f64::from(cell.y);let face=cell.face;
        let d=face.direction(self.grid_uv(x+0.5),self.grid_uv(y+0.5)).distance(center);
        let bound=2.0_f64.sqrt()/f64::from(self.face_resolution);
        if d+bound<=chord||chord>=2.0{return FULL_FROST;}
        if d>chord+bound{return 0;}
        let area=area();
        if !area.is_finite()||area<=0.0{
            return self.coverage_steps_with_area(cell,center,chord,||area);
        }
        // Same f64 operation order as coverage_steps_from_fraction. Only
        // geometry-invariant terms are shared between the two extrema.
        let umax=self.grid_uv(x).abs().max(self.grid_uv(x+1.0).abs());
        let vmax=self.grid_uv(y).abs().max(self.grid_uv(y+1.0).abs());
        let span=2.0/f64::from(self.face_resolution);
        let denom=(1.0+umax*umax+vmax*vmax).powf(1.5);
        const TOTAL:u32=1u32<<(2*COVERAGE_DEPTH);
        let quantize=|leaves:u32|->u8{
            if leaves==0{return 0;}
            if leaves==TOTAL{return FULL_FROST;}
            let f=f64::from(leaves)/f64::from(TOTAL);
            let lower=f*span*span*self.radius_m*self.radius_m/denom;
            ((lower/area*f64::from(FULL_FROST)).floor().clamp(0.0,f64::from(FULL_FROST)))as u8
        };
        let agrees=|a:u8,b:u8|query_from.map_or(a==b,|from|
            (from>FULL_FROST-a)==(from>FULL_FROST-b));
        // Depth-first stack is bounded by 3 siblings per ancestor. Push in
        // reverse of the historical NW,NE,SW,SE order. The root was already
        // classified ambiguous, so begin with its four real children.
        let mut stack=[(0.0,0.0,0.0,0u8);1+3*COVERAGE_DEPTH as usize];
        stack[..4].copy_from_slice(&[(x+0.5,y+0.5,0.5,1),(x,y+0.5,0.5,1),(x+0.5,y,0.5,1),(x,y,0.5,1)]);
        let mut len=4usize;
        let(mut accepted,mut unresolved)=(0u32,TOTAL);
        let mut check=0u32;
        while len>0{
            len-=1;
            let(x,y,size,depth)=stack[len];
            let weight=1u32<<(2*(COVERAGE_DEPTH-depth));
            let middle=face.direction(self.grid_uv(x+size*0.5),self.grid_uv(y+size*0.5));
            let d=middle.distance(center);
            let bound=2.0_f64.sqrt()*size/f64::from(self.face_resolution);
            if d+bound<=chord||chord>=2.0{
                accepted+=weight;unresolved-=weight;
            }else if d>chord+bound||depth==COVERAGE_DEPTH{
                unresolved-=weight;
            }else{
                let h=size*0.5;let next=depth+1;
                stack[len..len+4].copy_from_slice(&[(x+h,y+h,h,next),(x,y+h,h,next),(x+h,y,h,next),(x,y,h,next)]);
                len+=4;
            }
            // Avoid a quantizer evaluation per node; at most one check per
            // 16 nodes, and only near a single quantization bucket for full
            // scalar work. Read queries can prove their threshold earlier.
            check+=1;
            if check==16{
                check=0;
                if query_from.is_some()||unresolved<=1024{
                    let lo=quantize(accepted);let hi=quantize(accepted+unresolved);
                    if agrees(lo,hi){return lo;}
                }
            }
        }
        debug_assert_eq!(unresolved,0);
        quantize(accepted)
    }

    // Independent historical arithmetic used by the eager CPU reference.
    #[cfg(test)]
    fn take_budgeted<const WITNESS: bool>(
        &mut self,
        cell: FrostCell,
        available: u8,
        budget: f64,
        delta: &mut ThawDelta,
        changed: &mut BTreeSet<FrostTileKey>,
        before: &mut Option<BeforeTiles>,
    ) {
        if available == 0 || delta.newly_thawed_m2 >= budget {
            return;
        }
        let area = self.cell_area_m2(cell).unwrap();
        let cost = |steps: u8| area * f64::from(steps) / f64::from(FULL_FROST);
        let remaining = (budget - delta.newly_thawed_m2).max(0.0);
        let mut n = ((remaining / area * f64::from(FULL_FROST))
            .floor()
            .clamp(0.0, f64::from(available))) as u8;
        // Final receipt addition uses precisely the same arithmetic as thaw_cell.
        // Correct a rounding boundary in either direction without exceeding budget.
        while n > 0 && delta.newly_thawed_m2 + cost(n) > budget {
            n -= 1;
        }
        while n < available && delta.newly_thawed_m2 + cost(n + 1) <= budget {
            n += 1;
        }
        self.thaw_cell::<WITNESS>(cell, n, delta, changed, before);
    }


    fn take_budgeted_measured<const WITNESS:bool>(
        &mut self,cell:FrostCell,from:u8,available:u8,budget:f64,area:f64,
        delta:&mut ThawDelta,changed:&mut BTreeSet<FrostTileKey>,before:&mut Option<BeforeTiles>,
    ) -> u8 {
        if available==0 || delta.newly_thawed_m2>=budget {return from;}
        debug_assert!(available<=from);
        let n=Self::measured_budget_steps(available,budget,area,delta.newly_thawed_m2);
        // Same live scalar was read by the caller before any write to this
        // cell, and area is the identical canonical four-term integral.
        let to=from.saturating_sub(n);
        self.write_measured_cell::<WITNESS>(cell,from,to,area,delta,changed,before);
        to
    }

    // Exact common scalar decision, with the original correction loops
    // and no batched area subtotal or alternative payment calculation.
    fn measured_budget_steps(available:u8,budget:f64,area:f64,paid:f64)->u8 {
        let cost=|steps:u8| area*f64::from(steps)/f64::from(FULL_FROST);
        if area.is_finite() && area>0. && paid+cost(available)<=budget {
            // The old two correction loops must end at available whenever
            // this exact last step fits. Skip the division only in that case.
            available
        }else{
            let remaining=(budget-paid).max(0.);
            let mut n=((remaining/area*f64::from(FULL_FROST)).floor()
                .clamp(0.,f64::from(available)))as u8;
            while n>0 && paid+cost(n)>budget {n-=1;}
            while n<available && paid+cost(n+1)<=budget {n+=1;}
            n
        }
    }

    /// Mathematical lower bound on the scalar quantum of every cell in these
    /// cap tiles, including a conservative allowance for the four-atan2
    /// floating-point subtraction in square_area_m2. If even this smaller
    /// quantum cannot fit the remaining budget, no later exact cell can.
    fn minimum_cap_quantum(&self, tiles: &[(FrostTileKey, bool)]) -> f64 {
        let edge = self.tile_edge();
        let span = 2.0 / f64::from(self.face_resolution);
        let radius_sq = self.radius_m * self.radius_m;
        let guard = 32.0 * f64::EPSILON * radius_sq;
        tiles
            .iter()
            .filter(|(k, _)| !matches!(self.tiles.get(k), Some(FrostTileState::Clear)))
            .map(|(key, _)| {
                let x = f64::from(key.x * edge);
                let y = f64::from(key.y * edge);
                let u = self
                    .grid_uv(x)
                    .abs()
                    .max(self.grid_uv(x + f64::from(edge)).abs());
                let v = self
                    .grid_uv(y)
                    .abs()
                    .max(self.grid_uv(y + f64::from(edge)).abs());
                let solid_angle_lower = span * span / (1.0 + u * u + v * v).powf(1.5);
                (solid_angle_lower * radius_sq - guard).max(0.0) / f64::from(FULL_FROST)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// A growing, exactly distance-ordered annular search. The cache retains
    /// only not-yet-consumed cells, and exact cap geometry; no stored amount
    /// can pay without consulting the current authoritative state again.
    fn prepare_partial_cap(
        &self,
        center: DVec3,
        chord: f64,
        budget: f64,
        tiles: Vec<(FrostTileKey, bool)>,
        bounded_wide: bool,
    ) -> PartialCapCache {
        #[cfg(feature="perf-chrome-trace")]
        let _prepare_span=bevy::log::info_span!("forest_thaw_partial_prepare").entered();
        #[cfg(feature="perf-chrome-trace")]
        let quantum_span=bevy::log::info_span!("forest_thaw_partial_quantum").entered();
        let min_quantum = self.minimum_cap_quantum(&tiles);
        #[cfg(feature="perf-chrome-trace")]
        drop(quantum_span);
        let tiles = if min_quantum.is_infinite() {
            Vec::new()
        } else {
            tiles
        };
        let equivalent = (budget / (std::f64::consts::PI * self.radius_m * self.radius_m)).sqrt();
        let cutoff =
            (equivalent * 1.12 + 2.0 * 2.0_f64.sqrt() / f64::from(self.face_resolution)).min(chord);
        let first_final=!bounded_wide && cutoff>=chord;
        let boundary_tiles = if first_final {Vec::new()} else {
            tiles.iter().filter_map(|(k,f)|(!*f).then_some(*k)).collect()
        };
        let wide_bands = bounded_wide.then(|| {
            let edge = self.tile_edge();
            // Include the same guard as collect_tiles, with a conservative
            // margin on both bounds for squared-distance ordering below.
            let bound = 2.0_f64.sqrt() * f64::from(edge) / f64::from(self.face_resolution) + 1e-14;
            let mut bands: Vec<_> = tiles.iter().map(|&(key, full)| {
                let midpoint = key.face.direction(
                    self.grid_uv(f64::from(key.x * edge) + f64::from(edge) * 0.5),
                    self.grid_uv(f64::from(key.y * edge) + f64::from(edge) * 0.5));
                let d = midpoint.distance(center);
                WideTileBand { key, full, lower: (d - bound).max(0.), upper: d + bound }
            }).collect();
            bands.sort_unstable_by(|a, b| a.lower.total_cmp(&b.lower).then_with(|| a.key.cmp(&b.key)));
            bands
        });
        PartialCapCache {
            center,
            chord,
            originals: if first_final {BTreeMap::new()} else {tiles.iter().copied().collect()},
            wide_bands,
            tiles,
            cutoff,
            previous_squared: -1.0,
            finished: false,
            exhausted: min_quantum.is_infinite(),
            pending: Vec::new(),
            min_quantum,
            boundary_tiles,
            boundary_cursor: 0,
            boundary_coverage: BTreeMap::new(),
            pulse_count: 0,
        }
    }
    /// Scan a *complete* radial prefix, not an arbitrary first N tiles. If
    /// the requested annulus cannot fit the remaining work, reduce only the
    /// search frontier below the lower bound of the first omitted tile. The
    /// actual heat cap/chord/coverage and global distance order never change.
    /// A pulse can stop with a smaller real receipt; no pending work is owed.
    fn bounded_annulus(&self, cache: &PartialCapCache, scan_left: usize)
        -> Option<(f64, Vec<(FrostTileKey, bool)>)> {
        let bands = cache.wide_bands.as_ref()?;
        let cells = (self.tile_edge() * self.tile_edge()) as usize;
        let allowed = scan_left / cells;
        if allowed == 0 { return None; }
        let requested = cache.cutoff;
        let final_requested = requested >= cache.chord;
        let mut scan = Vec::<WideTileBand>::with_capacity(allowed.min(bands.len()));
        let mut cutoff = requested;
        for &band in bands {
            if !final_requested && band.lower > requested { break; }
            if band.upper * band.upper <= cache.previous_squared
                || matches!(self.tiles.get(&band.key), Some(FrostTileState::Clear)) { continue; }
            if scan.len() == allowed {
                // Omit ties as a group too. No unknown tile can contain a
                // centre closer than this complete, strictly lower frontier.
                if band.lower <= 0. { return None; }
                cutoff = f64::from_bits(band.lower.to_bits() - 1).min(requested);
                // The true final annulus includes boundary cells with centres
                // outside the actual chord. Never label a truncated scan final,
                // even if the first omitted tile's lower bound exceeds chord.
                if cutoff >= cache.chord {
                    cutoff = f64::from_bits(cache.chord.to_bits() - 1);
                }
                if cutoff * cutoff <= cache.previous_squared { return None; }
                scan.retain(|b| b.lower <= cutoff);
                break;
            }
            scan.push(band);
        }
        Some((cutoff, scan.into_iter().map(|b| (b.key, b.full)).collect()))
    }

    fn populate_partial_annulus(&self, cache: &mut PartialCapCache, remaining: f64,
        scan_left: &mut usize, geometry:&mut PartialGeometryCache, cache_geometry:bool) -> bool {
        #[cfg(feature="perf-chrome-trace")]
        let _populate_span=bevy::log::info_span!("forest_thaw_partial_populate").entered();
        #[cfg(feature="perf-chrome-trace")]
        let search_span=bevy::log::info_span!("forest_thaw_partial_annulus_search").entered();
        let bounded = cache.wide_bands.is_some();
        let mut search = Vec::new();
        if bounded {
            let Some((cutoff, tiles)) = self.bounded_annulus(cache, *scan_left) else { return false; };
            cache.cutoff = cutoff;
            search = tiles;
            let tile_cells = (self.tile_edge() * self.tile_edge()) as usize;
            *scan_left -= search.len() * tile_cells;
        }
        let final_annulus = cache.cutoff >= cache.chord;
        let cutoff_squared = cache.cutoff * cache.cutoff;
        if !bounded && !final_annulus {
            let ok=self.collect_budgeted_candidates(cache.center,cache.cutoff,&mut search,MAX_FINE_BRUSH_TILES);
            if !ok {
                search.clone_from(&cache.tiles);
            }
        }
        #[cfg(feature="perf-chrome-trace")]
        drop(search_span);
        let scan = if final_annulus && !bounded { &cache.tiles } else { &search };
        #[cfg(feature="perf-chrome-trace")]
        let scan_span=bevy::log::info_span!("forest_thaw_partial_cell_scan").entered();
        let edge = self.tile_edge();
        let mut next = Vec::new();
        for (key, original_full) in scan {
            let full=if final_annulus && !bounded {*original_full}
                else {let Some(&full)=cache.originals.get(key) else {continue;}; full};
            let cached = cache.boundary_coverage.get(key);
            let state=self.tiles.get(key);
            if matches!(state, Some(FrostTileState::Clear)) {
                continue;
            }
            let mut geometric=cache_geometry.then(||geometry.tile(*key,edge));
            for y in key.y * edge..(key.y + 1) * edge {
                for x in key.x * edge..(key.x + 1) * edge {
                    let c = FrostCell {
                        face: key.face,
                        x,
                        y,
                    };
                    let index=((y % edge)*edge+x % edge) as usize;
                    let from=match state {
                        None=>FULL_FROST,
                        Some(FrostTileState::Mixed(bytes))=>bytes[index],
                        Some(FrostTileState::Clear)=>0,
                    };
                    if from == 0 {
                        continue;
                    }
                    let direction=match geometric.as_deref_mut() {
                        Some(row)=>row.direction(self,c),
                        None=>self.cell_direction(c).unwrap(),
                    };
                    let d=direction.distance_squared(cache.center);
                    if d <= cache.previous_squared || (!final_annulus && d > cutoff_squared) {
                        continue;
                    }
                    let cover = if let Some(values) = cached {
                        values[((y % edge) * edge + x % edge) as usize]
                    } else if full {
                        FULL_FROST
                    } else {
                        match geometric.as_deref_mut() {
                            Some(row)=>self.coverage_steps_root_with_area(c,direction,cache.center,cache.chord,
                                ||row.area(self,c)),
                            None=>self.coverage_steps_root_with_area(c,direction,cache.center,cache.chord,
                                ||self.cell_area_m2(c).unwrap()),
                        }
                    };
                    if from > FULL_FROST - cover {
                        next.push((d, c, cover));
                    }
                }
            }
        }
        #[cfg(feature="perf-chrome-trace")]
        drop(scan_span);
        #[cfg(feature="perf-chrome-trace")]
        let sort_span=bevy::log::info_span!("forest_thaw_partial_cell_sort").entered();
        next.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        #[cfg(feature="perf-chrome-trace")]
        drop(sort_span);
        let no_candidates = next.is_empty();
        cache.pending.extend(next);
        if final_annulus {
            cache.finished = true;
            return true;
        }
        cache.previous_squared = cutoff_squared;
        // If a former stroke cleared this annulus, expand rapidly. Otherwise
        // only seek about the still-needed area, plus a two-cell safety band
        // (search heuristic, does not alter heat). This avoids a large late
        // scan of the cap's expensive fractional boundary ahead of time.
        let needed = remaining / (std::f64::consts::PI * self.radius_m * self.radius_m);
        let next_cutoff = if no_candidates {
            cache.cutoff * 1.5
        } else {
            (cutoff_squared + needed * 1.3)
                .sqrt()
                .max(cache.cutoff + 2.0 * 2.0_f64.sqrt() / f64::from(self.face_resolution))
        };
        cache.cutoff = next_cutoff.min(cache.chord);
        true
    }
    /// A large exact held cap ultimately reaches the expensive fractional
    /// perimeter. Spread geometry-only coverage of those tiles across repeated
    /// pulses, after the second identical aim. Moving aim pays no speculative
    /// prefetch cost. The bounded number of tiles and bytes is not simulation
    /// state, and may be dropped without changing any receipt.
    fn prefetch_partial_boundary(&self, cache: &mut PartialCapCache, budget: f64,
        geometry:&mut PartialGeometryCache, cache_geometry:bool) {
        if cache.wide_bands.is_some() || cache.finished
            || cache.exhausted
            || cache.pulse_count < 2
            || cache.tiles.len() > MAX_CACHED_PARTIAL_TILES
            || cache.boundary_tiles.len() > 4096
        {
            return;
        }
        let cap_area =
            std::f64::consts::PI * self.radius_m * self.radius_m * cache.chord * cache.chord;
        let total_pulses = (cap_area / budget).ceil() as usize;
        if total_pulses < 4 {
            return;
        }
        let remaining_pulses = total_pulses.saturating_sub(cache.pulse_count).max(1);
        let left = cache
            .boundary_tiles
            .len()
            .saturating_sub(cache.boundary_cursor);
        let count = left.div_ceil(remaining_pulses).min(32);
        let edge = self.tile_edge();
        for _ in 0..count {
            let key = cache.boundary_tiles[cache.boundary_cursor];
            cache.boundary_cursor += 1;
            if matches!(self.tiles.get(&key), Some(FrostTileState::Clear)) {
                continue;
            }
            let mut values = Vec::with_capacity((edge * edge) as usize);
            let mut geometric=cache_geometry.then(||geometry.tile(key,edge));
            for y in key.y * edge..(key.y + 1) * edge {
                for x in key.x * edge..(key.x + 1) * edge {
                    let cell=FrostCell{face:key.face,x,y};
                    values.push(match geometric.as_deref_mut() {
                        Some(row)=>self.coverage_steps_with_area(cell,cache.center,cache.chord,
                            ||row.area(self,cell)),
                        None=>self.coverage_steps(cell,cache.center,cache.chord),
                    });
                }
            }
            cache.boundary_coverage.insert(key, values);
        }
    }
    fn run_partial_cap<const WITNESS: bool>(
        &mut self,
        cache: &mut PartialCapCache,
        budget: f64,
        delta: &mut ThawDelta,
        changed: &mut BTreeSet<FrostTileKey>,
        before: &mut Option<BeforeTiles>,
        scan_allowance: usize,
    ) -> usize {
        if cache.exhausted {
            return 0;
        }
        cache.pulse_count = cache.pulse_count.saturating_add(1);
        let bounded = cache.wide_bands.is_some();
        let mut scan_left = scan_allowance;
        let mut cursor = 0;
        // Do not churn the bounded reusable cache on wide/oversized caps
        // whose current working set cannot fit. Their exact old geometry
        // computation and radial work cap remain unchanged.
        let cache_geometry=!bounded && cache.tiles.len()<=MAX_PARTIAL_GEOMETRY_TILES;
        let mut geometry=std::mem::take(&mut self.partial_geometry);
        let edge=self.tile_edge();
        let min_quantum=cache.min_quantum;
        let done=|paid:f64| paid>=budget || (min_quantum>0. && paid+min_quantum>budget);
        loop {
            if done(delta.newly_thawed_m2) {
                break;
            }
            if cursor >= cache.pending.len() {
                if cache.finished {
                    break;
                }
                if bounded {
                    // Every item in this completed annulus has already been
                    // considered in the exact order. No later annulus or next
                    // pulse inherits a deferred thermal/payment opportunity.
                    cache.pending.clear();
                    cursor = 0;
                }
                if !self.populate_partial_annulus(cache,
                    (budget - delta.newly_thawed_m2).max(0.0), &mut scan_left,&mut geometry,cache_geometry) { break; }
                continue;
            }
            #[cfg(feature="perf-chrome-trace")]
            let _consume_span=bevy::log::info_span!("forest_thaw_partial_consume").entered();
            let mut writes=PartialWriteBatch::default();
            let tile_len=(edge*edge) as usize;
            while cursor<cache.pending.len() && !done(delta.newly_thawed_m2) {
                let (_,cell,cover)=cache.pending[cursor];
                let (key,index)=self.tile_index(cell);
                let row=writes.tile(self,key,tile_len);
                let from=row.value(index);
                let available=from.saturating_sub(FULL_FROST-cover);
                let mut to=from;
                if available>0 && delta.newly_thawed_m2<budget {
                    let area=if cache_geometry {geometry.tile(key,edge).area(self,cell)}
                        else {self.cell_area_m2(cell).unwrap()};
                    let n=Self::measured_budget_steps(available,budget,area,delta.newly_thawed_m2);
                    to=from.saturating_sub(n);
                    if to!=from {
                        if !row.dirty {
                            // Still the original live row, or already
                            // witnessed at a prior eviction/annulus. Capture
                            // exactly the first true changed-tile state.
                            self.mark_changed::<WITNESS>(key,changed,before);
                        }
                        row.write(index,to,tile_len);
                        delta.changed_cells+=1;
                        delta.newly_thawed_m2+=area*f64::from(from-to)/f64::from(FULL_FROST);
                    }
                }
                // This same authoritative scalar was just observed/written.
                // A zero cover row is unpayable by definition, so retain
                // need not read it a second time. No other row is skipped.
                if to<=FULL_FROST-cover {cache.pending[cursor].2=0;}
                cursor+=1;
            }
            // No later annulus, retain scan, prefetch or caller can see
            // staged bytes. Only this contiguous globally sorted block
            // borrows the pending scalar rows.
            #[cfg(feature="perf-chrome-trace")]
            let _flush_span=bevy::log::info_span!("forest_thaw_partial_flush_tiles").entered();
            writes.flush(self,tile_len);
        }
        // Remove all candidates fully exhausted for this cap; monotonic
        // authority means they can never become payable on any later pulse.
        // Keep partially consumed/skipped cells in their original order so
        // future budgets always revisit them before any farther candidate.
        if bounded {
            // Wide work is rebuilt from the live authoritative state next
            // time, independent of any previous local renderer/cache history.
            self.partial_geometry=geometry;
            return scan_allowance - scan_left;
        }
        #[cfg(feature="perf-chrome-trace")]
        let retain_span=bevy::log::info_span!("forest_thaw_partial_retain").entered();
        cache.pending.retain(|&(_,c,cover)| cover>0 && self.frost_cell(c).unwrap()>FULL_FROST-cover);
        #[cfg(feature="perf-chrome-trace")]
        drop(retain_span);
        if cache.finished && cache.pending.is_empty() {
            cache.exhausted = true;
            cache.tiles = Vec::new();
            cache.pending = Vec::new();
            cache.originals.clear();
            cache.boundary_tiles = Vec::new();
            cache.boundary_coverage.clear();
        }
        self.prefetch_partial_boundary(cache,budget,&mut geometry,cache_geometry);
        self.partial_geometry=geometry;
        0
    }
    /// Authoritative area-budgeted local heat. Coverage is conservative and
    /// deterministic across all six charts; the same cap never grants the
    /// boundary cell's untouched exterior again. Repeating an exhausted cap
    /// yields zero. Different caps only remove additional scalar coverage;
    /// partial-cell overlap is deliberately conservative, never double-paid.
    /// If budget is smaller than the cap, fill available cells nearest the
    /// aim first and use fractional scalar steps for the last cell. The area
    /// receipt cannot exceed budget even by a single scalar quantization.
    pub fn apply_budgeted_disc(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
    ) -> Result<ThawDelta, String> {
        self.apply_budgeted_disc_inner::<false>(center, radius_m, budget_m2, &mut None)
    }
    /// Same authoritative operation with an opt-in, exact pre-change witness.
    pub fn apply_budgeted_disc_with_before(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
    ) -> Result<(ThawDelta, BeforeTiles), String> {
        let mut before = Some(BeforeTiles::new(self.face_resolution));
        let delta =
            self.apply_budgeted_disc_inner::<true>(center, radius_m, budget_m2, &mut before)?;
        Ok((delta, before.expect("witness enabled")))
    }
    fn apply_budgeted_disc_inner<const WITNESS: bool>(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
        before: &mut Option<BeforeTiles>,
    ) -> Result<ThawDelta, String> {
        let center = unit(center).ok_or("invalid brush direction")?;
        if !radius_m.is_finite() || radius_m < 0.0 {
            return Err("invalid brush radius".into());
        }
        if !budget_m2.is_finite() || budget_m2 < 0.0 {
            return Err("invalid area budget".into());
        }
        let mut delta = ThawDelta {
            version: self.wire_version(),
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            newly_thawed_m2: 0.0,
            changed_cells: 0,
            changed_tiles: Vec::new(),
        };
        if radius_m == 0.0 || budget_m2 == 0.0 {
            return Ok(delta);
        }
        let chord = 2.0 * ((radius_m / self.radius_m).min(std::f64::consts::PI) * 0.5).sin();
        // Stable exact spherical cap area (not 1-cos cancellation for breath).
        let cap_area = std::f64::consts::PI * self.radius_m * self.radius_m * chord * chord;
        let whole_cap = budget_m2 >= cap_area;
        let cap_key=(center.to_array().map(f64::to_bits),chord.to_bits());
        if whole_cap&&self.exhausted_whole_cap==Some(cap_key){return Ok(delta);}
        let mut exhausted_whole=false;
        // Identical local cap reuses geometrical work, even after intervening
        // monotonic merge/heat. No cache leaves this FrostSurface instance.
        let mut same_cache = if !whole_cap
            && self
                .partial_cache
                .as_ref()
                .is_some_and(|c| c.matches(center, chord))
        {
            self.partial_cache.take()
        } else {
            None
        };
        let mut changed = BTreeSet::new();
        if let Some(mut cache) = same_cache.take() {
            #[cfg(feature="perf-chrome-trace")]
            let _partial_span=bevy::log::info_span!("forest_thaw_partial_cached").entered();
            self.run_partial_cap::<WITNESS>(
                &mut cache,
                budget_m2,
                &mut delta,
                &mut changed,
                before,
                MAX_FINE_SCAN_CELLS,
            );
            if cache.can_retain() {
                self.partial_cache = Some(cache);
            }
        } else {
            #[cfg(feature="perf-chrome-trace")]
            let collect_span=bevy::log::info_span!("forest_thaw_candidate_collect").entered();
            let mut candidates = Vec::new();
            if !self.collect_budgeted_candidates(center,chord,&mut candidates,MAX_FINE_BRUSH_TILES){
                return Err("budgeted frost brush exceeds sparse tile work cap".into());
            }
            let bounded_wide = if !whole_cap && self.face_resolution >= SMALL_FACE_RESOLUTION {
                // Existing valid partial strokes retain the original eager
                // preflight+cache path. Only previously rejected wide partial
                // operations on these metric-fine fields get a bounded frontier.
                self.check_scan_work(&candidates, false).is_err()
            } else {
                self.check_scan_work(&candidates, whole_cap)?;
                false
            };
            #[cfg(feature="perf-chrome-trace")]
            drop(collect_span);
            let edge = self.tile_edge();
            if !whole_cap {
                #[cfg(feature="perf-chrome-trace")]
                let _partial_span=bevy::log::info_span!("forest_thaw_partial_new").entered();
                let mut cache = self.prepare_partial_cap(center, chord, budget_m2, candidates, bounded_wide);
                self.run_partial_cap::<WITNESS>(
                    &mut cache,
                    budget_m2,
                    &mut delta,
                    &mut changed,
                    before,
                    MAX_FINE_SCAN_CELLS,
                );
                if cache.can_retain() {
                    self.partial_cache = Some(cache);
                } else {
                    self.partial_cache = None;
                }
            } else {
                #[cfg(feature="perf-chrome-trace")]
                let _whole_span=bevy::log::info_span!("forest_thaw_whole_cap").entered();
                // Keep the original candidate traversal, whole sparse marker
                // arithmetic and subsequent y/x scalar order. Trace contiguous
                // full-clear runs, not thousands of spans for each pristine tile.
                #[cfg(feature="perf-chrome-trace")]
                let mut full_span = None;
                let len=(edge*edge)as usize;
                // Every candidate is processed in the original order; a
                // fully paid exact cap means no positive available scalar
                // remains. This is the same full/partial geometry and
                // availability test used by query_cold_cap.
                let mut all_available_paid=true;
                for (key, full) in candidates {
                    let state=self.tiles.get(&key);
                    if matches!(state, Some(FrostTileState::Clear)) {
                        continue;
                    }
                    // Fast path for a broad budget sufficient for the whole cap:
                    // exact area and one sparse marker, no per-cell work.
                    if whole_cap && full && state.is_none() {
                        let a = self.square_area_m2(key.x * edge, key.y * edge, edge);
                        if delta.newly_thawed_m2 + a <= budget_m2 {
                            #[cfg(feature="perf-chrome-trace")]
                            if full_span.is_none(){
                                full_span=Some(bevy::log::info_span!("forest_thaw_whole_full_clear").entered());
                            }
                            self.mark_changed::<WITNESS>(key, &mut changed, before);
                            self.tiles.insert_clear(key).expect("validated actual clear tile");
                            delta.changed_cells += u64::from(edge * edge);
                            delta.newly_thawed_m2 += a;
                            continue;
                        }
                    }
                    #[cfg(feature="perf-chrome-trace")]
                    drop(full_span.take());
                    // Each whole-cap slow tile is visited only once. There is
                    // no need for the partial-cap LRU: read/copy real scalars
                    // once, keep the exact row-major cell cost additions, and
                    // flush before considering the next canonical tile.
                    #[cfg(feature="perf-chrome-trace")]
                    let slow_span=bevy::log::info_span!("forest_thaw_whole_slow_cell").entered();
                    let mut row=PartialWriteTile{state:state.cloned(),dirty:false,last_used:0};
                    let mut area_terms=TileAreaTerms::new(key,edge);
                    for y in key.y * edge..(key.y + 1) * edge {
                        for x in key.x * edge..(key.x + 1) * edge {
                            let cell = FrostCell {
                                face: key.face,
                                x,
                                y,
                            };
                            let index=((y % edge)*edge+x % edge)as usize;
                            let from = row.value(index);
                            if from == 0 {
                                continue;
                            }
                            let cover = if full {
                                FULL_FROST
                            } else {
                                // Native trace: the exact threshold solver
                                // wins for read-only availability, but its
                                // full scalar traversal costs more here.
                                self.coverage_steps_with_area(cell,center,chord,
                                    ||area_terms.cell_area(self,cell))
                            };
                            let available = from.saturating_sub(FULL_FROST - cover);
                            if available == 0 {continue;}
                            if delta.newly_thawed_m2>=budget_m2 {
                                all_available_paid=false;
                                continue;
                            }
                            let area=area_terms.cell_area(self,cell);
                            let n=Self::measured_budget_steps(available,budget_m2,area,delta.newly_thawed_m2);
                            all_available_paid &= n==available;
                            let to=from.saturating_sub(n);
                            if to!=from {
                                if !row.dirty{
                                    // The live row is still its real preimage.
                                    // No witness, mixed allocation or mutation
                                    // is made for an unchanged candidate.
                                    self.mark_changed::<WITNESS>(key,&mut changed,before);
                                }
                                row.write(index,to,len);
                                delta.changed_cells+=1;
                                delta.newly_thawed_m2+=area*f64::from(from-to)/f64::from(FULL_FROST);
                            }
                        }
                    }
                    #[cfg(feature="perf-chrome-trace")]
                    drop(slow_span);
                    #[cfg(feature="perf-chrome-trace")]
                    let _flush_span=bevy::log::info_span!("forest_thaw_whole_flush_tile").entered();
                    row.flush(self,key,len);
                }
                #[cfg(feature="perf-chrome-trace")]
                drop(full_span);
                exhausted_whole=all_available_paid;
            }
        }
        #[cfg(feature="perf-chrome-trace")]
        let _finalize_span=bevy::log::info_span!("forest_thaw_finalize_tiles").entered();
        for key in changed {
            delta.changed_tiles.push(self.tiles.canonicalize_changed(key)
                .expect("actual changed tile exists"));
        }
        if exhausted_whole{self.exhausted_whole_cap=Some(cap_key);}
        Ok(delta)
    }
    pub fn thawed_area_m2(&self) -> f64 {
        let edge = self.tile_edge();
        if let Some(squares) = self.tiles.clear_squares() {
            // Exact compact physical measure, not a payout. Summation over
            // analytic disjoint areas and actual mixed cells is compensated;
            // the old leaf reduction order below is intentionally untouched.
            let (mut value, mut correction) = (0.0, 0.0);
            let mut add = |area: f64| {
                let y = area - correction;
                let t = value + y;
                correction = (t - value) - y;
                value = t;
            };
            for square in squares {
                add(self.square_area_m2(square.x * edge, square.y * edge, square.span * edge));
            }
            for (key, values) in self.tiles.mixed_rows().expect("same compact store") {
                for y in 0..edge {
                    for x in 0..edge {
                        let f = values[(y * edge + x) as usize];
                        if f != FULL_FROST {
                            add(self.cell_area_m2(FrostCell {
                                face: key.face, x: key.x * edge + x, y: key.y * edge + y
                            }).expect("validated mixed cell") * f64::from(FULL_FROST - f) / f64::from(FULL_FROST));
                        }
                    }
                }
            }
            return value;
        }
        let mut area = 0.0;
        for (key, state) in self.tiles.legacy_map().expect("legacy frost store") {
            if *state == FrostTileState::Clear {
                area += self.square_area_m2(key.x * edge, key.y * edge, edge);
                continue;
            }
            for y in 0..edge {
                for x in 0..edge {
                    let f = match state {
                        FrostTileState::Clear => 0,
                        FrostTileState::Mixed(v) => v[(y * edge + x) as usize],
                    };
                    if f != FULL_FROST {
                        area += self
                            .cell_area_m2(FrostCell {
                                face: key.face,
                                x: key.x * edge + x,
                                y: key.y * edge + y,
                            })
                            .unwrap()
                            * f64::from(FULL_FROST - f)
                            / f64::from(FULL_FROST);
                    }
                }
            }
        }
        area
    }
    /// Existing callers own legacy storage only. Explicit compact owners
    /// must use compact_snapshot; never expand billions of historical leaves.
    pub fn snapshot(&self) -> FrostSnapshot {
        self.try_legacy_snapshot().expect("legacy snapshot called on compact frost; select compact outer schema")
    }
    pub fn try_legacy_snapshot(&self) -> Result<FrostSnapshot, String> {
        let map = self.tiles.legacy_map().ok_or("compact frost cannot expand to a legacy snapshot")?;
        Ok(FrostSnapshot {
            version: self.wire_version(),
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            tiles: map.iter().map(|(&key, state)| FrostTileSnapshot {
                key,
                state: state.clone(),
            }).collect(),
        })
    }
    pub fn compact_snapshot(&self, limits: CompactFrostLimits) -> Result<CompactFrostSnapshot, String> {
        self.tiles.compact_snapshot(self.radius_m, self.face_resolution, limits).map_err(str::to_owned)
    }
    pub fn from_compact_snapshot(snapshot: CompactFrostSnapshot, limits: CompactFrostLimits) -> Result<Self, String> {
        // Same physical radius/resolution validation as legacy.
        let mut result = Self::new_validated_shape(snapshot.radius_m, snapshot.face_resolution)?;
        result.tiles = TileStore::restore_compact(snapshot, limits)?;
        Ok(result)
    }
    pub fn validate_compact_successor(&self, next: &Self) -> Result<(), String> {
        if self.radius_m.to_bits() != next.radius_m.to_bits() || self.face_resolution != next.face_resolution {
            return Err("foreign compact frost successor".into());
        }
        self.tiles.validate_compact_successor(&next.tiles).map_err(str::to_owned)
    }
    fn validate_tiles(&self, tiles: &[FrostTileSnapshot]) -> Result<(), String> {
        let edge = self.tile_edge();
        let max = self.face_resolution / edge;
        let mut prev = None;
        for t in tiles {
            if t.key.x >= max || t.key.y >= max || prev.is_some_and(|p| t.key <= p) {
                return Err("invalid or unsorted tile key".into());
            }
            prev = Some(t.key);
            if let FrostTileState::Mixed(v) = &t.state {
                if v.len() != (edge * edge) as usize
                    || v.iter().all(|&f| f == 0)
                    || v.iter().all(|&f| f == FULL_FROST)
                {
                    return Err("invalid noncanonical mixed tile".into());
                }
            }
        }
        Ok(())
    }
    pub fn from_snapshot(snapshot: FrostSnapshot) -> Result<Self, String> {
        let mut result = Self::new(snapshot.radius_m, snapshot.face_resolution)?;
        if snapshot.version != result.wire_version() {
            return Err("unsupported frost snapshot version".into());
        }

        result.validate_tiles(&snapshot.tiles)?;
        result.tiles = TileStore::from_legacy_rows(snapshot.tiles);
        Ok(result)
    }
    fn validate_merge_delta(&self,delta:&ThawDelta)->Result<(),String>{
        if delta.version!=self.wire_version()||delta.radius_m.to_bits()!=self.radius_m.to_bits()||delta.face_resolution!=self.face_resolution{
            return Err("foreign frost delta".into());
        }
        self.validate_tiles(&delta.changed_tiles)
    }
    /// Monotonic replica merge of already-authoritative tile states. Reject a
    /// foreign world shape or malformed batch before mutation; repeated or
    /// out-of-order state cannot refreeze a cell. Deliberately no payout.
    pub fn merge_delta(&mut self, delta: &ThawDelta) -> Result<(), String> {
        self.validate_merge_delta(delta)?;
        for t in &delta.changed_tiles{self.tiles.merge_validated_tile(t);}
        Ok(())
    }
    /// Exact pre-merge witness for one already-validated authoritative
    /// replica delta, enabling the selected incremental region projection.
    /// No whole-cut copy or duplicate receipt; only actual changed leaves.
    pub(crate) fn merge_delta_with_before(&mut self,delta:&ThawDelta)->Result<BeforeTiles,String>{
        self.validate_merge_delta(delta)?;
        let tiles=delta.changed_tiles.iter().map(|t|(t.key,self.tiles.get(&t.key).cloned())).collect();
        let before=BeforeTiles{face_resolution:self.face_resolution,tiles};
        for t in &delta.changed_tiles{self.tiles.merge_validated_tile(t);}
        Ok(before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: f64, b: f64) {
        assert!(
            (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
            "{a} != {b}"
        );
    }
    #[test]
    fn actual_broad_cap_remains_eligible_after_centre_clears(){
        let mut f=FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap();
        let d=DVec3::Y;
        let r=0.25;
        assert!(f.cap_has_thawable(d,r).unwrap());
        let first=f.apply_budgeted_disc(d,r,0.02).unwrap();
        assert!(first.newly_thawed_m2>0.);assert_eq!(f.frost_at(d),Some(0));
        assert!(f.cap_has_thawable(d,r).unwrap());
        let mut sum=first.newly_thawed_m2;
        for _ in 0..64{
            if !f.cap_has_thawable(d,r).unwrap(){break}
            let next=f.apply_budgeted_disc(d,r,0.02).unwrap();
            assert!(next.newly_thawed_m2>0.);sum+=next.newly_thawed_m2;
        }
        assert!(!f.cap_has_thawable(d,r).unwrap());
        assert_eq!(f.apply_budgeted_disc(d,r,0.02).unwrap().newly_thawed_m2,0.);
        close(f.thawed_area_m2(),sum);
    }
    #[test]
    fn chart_corner_between_forward_probes_is_not_guessed_clear(){
        let f=FrostSurface::new_compact(6250.,LARGE_FACE_RESOLUTION).unwrap();
        let p=DVec3::new(-0.02,-0.020000001,6250.);
        // At PosZ this crosses two actual tile/face-grid lines less than a
        // nanometre apart. It must not skip the potentially cold corner.
        assert!(f.heat_ray_span(p,DVec3::new(1.,1.,0.).normalize(),0.,0.1).is_none());
        let (v,t)=f.heat_ray_span(p,DVec3::X,0.,0.1).unwrap();
        assert_eq!(v,FULL_FROST);assert!((t-0.02).abs()<1e-8);
    }
    #[test]
    fn spherical_area_and_ownership() {
        let s = FrostSurface::new(32.0, 16).unwrap();
        let mut area = 0.0;
        for face in FrostFace::ALL {
            for x in 0..16 {
                for y in 0..16 {
                    let c = FrostCell { face, x, y };
                    assert_eq!(s.cell_at(s.cell_direction(c).unwrap()), Some(c));
                    area += s.cell_area_m2(c).unwrap();
                }
            }
        }
        close(area, s.total_area_m2());
        assert_eq!(s.cell_at(DVec3::ONE).unwrap().face, FrostFace::PosX);
        assert_eq!(s.cell_at(DVec3::Y).unwrap().face, FrostFace::PosY);
        assert_eq!(s.cell_at(DVec3::NEG_Y).unwrap().face, FrostFace::NegY);
        assert!(s.cell_at(DVec3::ZERO).is_none());
        assert!(s.cell_at(DVec3::splat(f64::NAN)).is_none());
    }
    #[test]
    fn sparse_tiny_hit_and_overlap_receipts() {
        let mut s = FrostSurface::new(2000.0, 8192).unwrap();
        assert_eq!(s.stored_tiles(), 0);
        let p = DVec3::new(1.0, 0.12, 0.4);
        let first = s.apply_disc(p, 0.0001, 100).unwrap();
        assert_eq!(first.changed_cells, 1);
        assert_eq!(s.stored_tiles(), 1);
        assert_eq!(s.allocated_frost_bytes(), 256);
        assert_eq!(s.frost_at(p), Some(155));
        let second = s.apply_disc(p, 0.0001, 255).unwrap();
        close(
            first.newly_thawed_m2 + second.newly_thawed_m2,
            s.cell_area_m2(s.cell_at(p).unwrap()).unwrap(),
        );
        let repeat = s.apply_disc(p, 0.0001, 255).unwrap();
        assert_eq!(repeat.changed_cells, 0);
        assert_eq!(repeat.newly_thawed_m2, 0.0);
        close(
            s.thawed_area_m2(),
            first.newly_thawed_m2 + second.newly_thawed_m2,
        );
    }
    #[test]
    fn cap_pruning_matches_brute_force_seams_and_poles() {
        for center in [
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::ONE,
            DVec3::Y,
            DVec3::new(-0.2, 0.9, -0.5),
        ] {
            let mut s = FrostSurface::new(25.0, 64).unwrap();
            let radius = 7.0;
            let chord = 2.0 * (radius / 25.0_f64 * 0.5).sin();
            let delta = s.apply_disc(center, radius, 255).unwrap();
            let mut count = 0;
            let mut area = 0.0;
            for face in FrostFace::ALL {
                for x in 0..64 {
                    for y in 0..64 {
                        let c = FrostCell { face, x, y };
                        let hit = s.cell_direction(c).unwrap().distance(center.normalize())
                            <= chord + 1e-14;
                        assert_eq!(s.frost_cell(c), Some(if hit { 0 } else { FULL_FROST }));
                        if hit {
                            count += 1;
                            area += s.cell_area_m2(c).unwrap();
                        }
                    }
                }
            }
            assert_eq!(count, delta.changed_cells);
            close(area, delta.newly_thawed_m2);
        }
    }
    #[test]
    fn snapshot_and_monotonic_replica_roundtrip() {
        let mut host = FrostSurface::new(50.0, 32).unwrap();
        let first = host.apply_disc(DVec3::ONE, 14.0, 110).unwrap();
        let second = host.apply_disc(DVec3::ONE, 14.0, 200).unwrap();
        let mut guest = FrostSurface::new(50.0, 32).unwrap();
        guest.merge_delta(&second).unwrap();
        guest.merge_delta(&first).unwrap();
        guest.merge_delta(&second).unwrap();
        assert_eq!(guest.snapshot(), host.snapshot());
        let snap = host.snapshot();
        let encoded = postcard::to_stdvec(&snap).unwrap();
        let decoded: FrostSnapshot = postcard::from_bytes(&encoded).unwrap();
        let reloaded = FrostSurface::from_snapshot(decoded).unwrap();
        assert_eq!(reloaded.snapshot(), snap);
        close(
            reloaded.thawed_area_m2(),
            first.newly_thawed_m2 + second.newly_thawed_m2,
        );
        let mut foreign = second.clone();
        foreign.face_resolution = 16;
        assert!(guest.merge_delta(&foreign).is_err());
        assert_eq!(guest.snapshot(), snap);
    }
    // Deliberately retain the old exhaustive partial-cap ordering as a small
    // CPU oracle. The optimized path must produce byte-equal tile state and
    // exactly the same f64 receipt, not merely a similar warm shape.
    fn eager_partial_reference(
        s: &mut FrostSurface,
        center: DVec3,
        radius: f64,
        budget: f64,
    ) -> ThawDelta {
        let center = unit(center).unwrap();
        let chord = 2.0 * ((radius / s.radius_m).min(std::f64::consts::PI) * 0.5).sin();
        assert!(budget < std::f64::consts::PI * s.radius_m * s.radius_m * chord * chord);
        let mut tiles = Vec::new();
        for face in FrostFace::ALL {
            assert!(s.collect_tiles(
                face,
                0,
                0,
                s.face_resolution,
                center,
                chord,
                &mut tiles,
                MAX_FINE_BRUSH_TILES
            ));
        }
        let edge = s.tile_edge();
        let mut pending = Vec::new();
        for (key, full) in tiles {
            if matches!(s.tiles.get(&key), Some(FrostTileState::Clear)) {
                continue;
            }
            for y in key.y * edge..(key.y + 1) * edge {
                for x in key.x * edge..(key.x + 1) * edge {
                    let c = FrostCell {
                        face: key.face,
                        x,
                        y,
                    };
                    let from = s.frost_cell(c).unwrap();
                    if from == 0 {
                        continue;
                    }
                    let cover = if full {
                        FULL_FROST
                    } else {
                        s.coverage_steps(c, center, chord)
                    };
                    let available = from.saturating_sub(FULL_FROST - cover);
                    if available > 0 {
                        pending.push((
                            s.cell_direction(c).unwrap().distance_squared(center),
                            c,
                            available,
                        ));
                    }
                }
            }
        }
        pending.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut d = ThawDelta {
            version: s.wire_version(),
            radius_m: s.radius_m,
            face_resolution: s.face_resolution,
            newly_thawed_m2: 0.0,
            changed_cells: 0,
            changed_tiles: Vec::new(),
        };
        let mut changed = BTreeSet::new();
        for (_, c, n) in pending {
            s.take_budgeted::<false>(c, n, budget, &mut d, &mut changed, &mut None);
            if d.newly_thawed_m2 >= budget {
                break;
            }
        }
        for key in changed {
            d.changed_tiles.push(s.tiles.canonicalize_changed(key).unwrap());
        }
        d
    }


    #[test]
    fn precomputed_root_direction_keeps_boundary_recursion_and_scalar_bits() {
        for (radius, n) in [
            (1000., SMALL_FACE_RESOLUTION),
            (2000., FINE_FACE_RESOLUTION),
            (6250., LARGE_FACE_RESOLUTION),
        ] {
            let s = FrostSurface::new_compact(radius, n).unwrap();
            for (face, x, y) in [
                (FrostFace::PosX, n / 2, n / 2),
                (FrostFace::NegZ, n - 1, n - 1),
                (FrostFace::PosY, 0, n / 2),
                (FrostFace::NegY, n / 2, n - 1),
            ] {
                let cell = FrostCell { face, x, y };
                let direction = s.cell_direction(cell).unwrap();
                // Both off-centre subcell and exact root-centred caps exercise
                // the original partial/full/empty classifier at seams.
                let center = face.direction(
                    s.grid_uv(f64::from(x) + 0.91),
                    s.grid_uv(f64::from(y) + 0.17),
                );
                for chord in [0.26 / f64::from(n), 0.93 / f64::from(n), 2.7 / f64::from(n)] {
                    for aim in [center, direction] {
                        let old =
                            s.cap_fraction(face, f64::from(x), f64::from(y), 1., aim, chord, 0);
                        let new = s.cap_fraction_root(cell, direction, aim, chord);
                        assert_eq!(old.to_bits(), new.to_bits(), "{n} {face:?} {x} {y}");
                        assert_eq!(
                            s.coverage_steps(cell, aim, chord),
                            s.coverage_steps_root_with_area(cell, direction, aim, chord, || s
                                .cell_area_m2(cell)
                                .unwrap())
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn partial_write_scratch_eviction_revisit_keeps_first_before_and_canonical_bytes() {
        let limits = CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        for compact in [false, true] {
            let mut s = if compact {
                FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap()
            } else {
                FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap()
            };
            let edge = s.tile_edge();
            let len = (edge * edge) as usize;
            let tx = s.face_resolution() / edge / 2;
            let ty = tx;
            let key = FrostTileKey {
                face: FrostFace::PosZ,
                x: tx,
                y: ty,
            };
            let clear_key = FrostTileKey {
                face: key.face,
                x: tx,
                y: ty + 1,
            };
            // Prime real mixed scalar rows, including a row whose last frost
            // will be removed. Do not mark the latter canonical Clear early.
            s.tiles.mixed_or_insert(key, len).unwrap()[0] = 123;
            s.tiles.mixed_or_insert(clear_key, len).unwrap().fill(1);
            let pinned = s.clone();
            let mut reference = s.clone();
            let from_tile = |k: FrostTileKey, i: usize| FrostCell {
                face: k.face,
                x: k.x * edge + (i as u32 % edge),
                y: k.y * edge + (i as u32 / edge),
            };
            let mut ops = vec![(from_tile(key, 0), 17u8)];
            // More keys than the bounded scratch, then revisit the first
            // changed tile. This forces a real eviction before second write.
            for i in 1..=MAX_PARTIAL_WRITE_TILES {
                ops.push((
                    from_tile(
                        FrostTileKey {
                            face: key.face,
                            x: tx + i as u32,
                            y: ty,
                        },
                        0,
                    ),
                    11,
                ));
            }
            // The real partial-cap cursor visits each cell once per receipt.
            // Revisit its evicted TILE via two other cells, preserving the
            // production changed_cells = unique changed scalar invariant.
            ops.push((from_tile(key, 1), 23));
            ops.push((from_tile(key, 2), 31));
            for i in 0..len {
                ops.push((from_tile(clear_key, i), 1));
            }
            let make_delta = || ThawDelta {
                version: s.wire_version(),
                radius_m: s.radius_m,
                face_resolution: s.face_resolution,
                newly_thawed_m2: 0.,
                changed_cells: 0,
                changed_tiles: Vec::new(),
            };
            let mut d = make_delta();
            let mut expected = make_delta();
            let mut before = Some(BeforeTiles::new(s.face_resolution));
            let mut expected_before = Some(BeforeTiles::new(s.face_resolution));
            let mut changed = BTreeSet::new();
            let mut expected_changed = BTreeSet::new();
            let mut writes = PartialWriteBatch::default();
            let budget = 100.0;
            for (i, (cell, available)) in ops.into_iter().enumerate() {
                let (k, index) = s.tile_index(cell);
                let row = writes.tile(&mut s, k, len);
                let from = row.value(index);
                let area = s.cell_area_m2(cell).unwrap();
                let n = FrostSurface::measured_budget_steps(
                    available.min(from),
                    budget,
                    area,
                    d.newly_thawed_m2,
                );
                let to = from.saturating_sub(n);
                if from != to {
                    if !row.dirty {
                        s.mark_changed::<true>(k, &mut changed, &mut before);
                    }
                    row.write(index, to, len);
                    d.changed_cells += 1;
                    d.newly_thawed_m2 += area * f64::from(from - to) / f64::from(FULL_FROST);
                }
                reference.take_budgeted::<true>(
                    cell,
                    available.min(reference.frost_cell(cell).unwrap()),
                    budget,
                    &mut expected,
                    &mut expected_changed,
                    &mut expected_before,
                );
                assert!(writes.rows.len() <= MAX_PARTIAL_WRITE_TILES);
                if i == MAX_PARTIAL_WRITE_TILES {
                    assert!(!writes.rows.contains_key(&key));
                    assert_eq!(s.frost_cell(from_tile(key, 0)), Some(106));
                }
            }
            writes.flush(&mut s, len);
            assert!(
                matches!(s.tiles.get(&clear_key),Some(FrostTileState::Mixed(v)) if v.iter().all(|&b|b==0))
            );
            assert_eq!(changed, expected_changed);
            for k in changed {
                d.changed_tiles
                    .push(s.tiles.canonicalize_changed(k).unwrap());
            }
            for k in expected_changed {
                expected
                    .changed_tiles
                    .push(reference.tiles.canonicalize_changed(k).unwrap());
            }
            assert_eq!(
                d.newly_thawed_m2.to_bits(),
                expected.newly_thawed_m2.to_bits()
            );
            assert_eq!(d, expected);
            let before = before.unwrap();
            assert_eq!(before.tiles, expected_before.unwrap().tiles);
            assert_eq!(before.frost_cell(from_tile(key, 0)), Some(123));
            assert_eq!(before.frost_cell(from_tile(key, 1)), Some(FULL_FROST));
            assert_eq!(before.frost_cell(from_tile(key, 2)), Some(FULL_FROST));
            assert_eq!(s.frost_cell(from_tile(key, 0)), Some(106));
            assert_eq!(s.frost_cell(from_tile(key, 1)), Some(232));
            assert_eq!(s.frost_cell(from_tile(key, 2)), Some(224));
            assert_eq!(s.tile_is_clear(clear_key), Some(true));
            verify_before(&pinned, &s, &d, &before);
            if compact {
                assert_eq!(
                    s.compact_snapshot(limits).unwrap(),
                    reference.compact_snapshot(limits).unwrap()
                );
            } else {
                assert_eq!(s.snapshot(), reference.snapshot());
            }
            // A pinned/shared compact cut (or isolated legacy clone) still
            // sees the exact original pre-operation bytes.
            assert_eq!(pinned.frost_cell(from_tile(key, 0)), Some(123));
            assert_eq!(pinned.frost_cell(from_tile(clear_key, 0)), Some(1));
        }
    }

    #[test]
    fn moving_partial_geometry_matches_independent_eager_receipts_and_witnesses() {
        // Actual native moving-aim contacts: f32 equivalent radius makes
        // this near-whole pulse a real partial cap, not the whole-cap path.
        let reach = f64::from((1.75 / std::f64::consts::PI).sqrt() as f32);
        let a = DVec3::new(809.7023083782018, 934.4653828831175, -1583.6573173801414);
        let b = DVec3::new(810.147728541267, 933.8613237385791, -1583.7267289385804);
        let c = DVec3::new(810.5034000638725, 933.2270124106412, -1583.8608926468403);
        let d = DVec3::new(810.5738420197687, 933.1381364890246, -1583.8685357210427);
        let e = DVec3::new(810.5595439002954, 933.1303598401344, -1583.8800319973498);
        let seam = DVec3::new(1., 0., 1.);
        let cases = [
            (a, reach, 1.75),
            (b, reach, 1.75),
            (c, reach, 1.75),
            (d, reach, 1.75),
            (e, reach, 1.75),
            (e, reach, 1.75),
            (seam, 0.2, 0.02),
            (seam, 0.2, 0.02),
            (DVec3::new(1., 0.00004, 1.), 0.2, 0.01),
            (DVec3::ONE, 0.15, 0.01),
        ];
        let limits = CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        for compact in [false, true] {
            let mut s = if compact {
                FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap()
            } else {
                FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap()
            };
            let mut reference = s.clone();
            for (index, (center, radius, budget)) in cases.into_iter().enumerate() {
                let old = s.clone();
                assert!(
                    old.partial_geometry.rows.is_empty(),
                    "clone must not copy scratch"
                );
                let (d, before) = s
                    .apply_budgeted_disc_with_before(center, radius, budget)
                    .unwrap();
                let expected = eager_partial_reference(&mut reference, center, radius, budget);
                assert_eq!(
                    d.newly_thawed_m2.to_bits(),
                    expected.newly_thawed_m2.to_bits(),
                    "{compact} at {index}"
                );
                assert_eq!(d, expected);
                verify_before(&old, &s, &d, &before);
                if compact {
                    assert_eq!(
                        s.compact_snapshot(limits).unwrap(),
                        reference.compact_snapshot(limits).unwrap()
                    );
                } else {
                    assert_eq!(s.snapshot(), reference.snapshot());
                }
                assert!(s.partial_geometry.rows.len() <= MAX_PARTIAL_GEOMETRY_TILES);
                if index == 0 {
                    assert!(
                        !s.partial_geometry.rows.is_empty(),
                        "actual partial cap must fit geometry cache"
                    );
                }
            }
        }
    }

    #[test]
    fn partial_geometry_cache_returns_exact_shape_terms_and_evicts_only_scratch() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<FrostSurface>();
        assert_send_sync::<PartialGeometryCache>();
        for (radius, n) in [
            (25., 8),
            (1000., SMALL_FACE_RESOLUTION),
            (2000., FINE_FACE_RESOLUTION),
            (6250., LARGE_FACE_RESOLUTION),
        ] {
            let s = if n > LEGACY_MAX_FACE_RESOLUTION {
                FrostSurface::new_compact(radius, n).unwrap()
            } else {
                FrostSurface::new(radius, n).unwrap()
            };
            let edge = s.tile_edge();
            let side = n / edge;
            let mut cache = PartialGeometryCache::default();
            for face in FrostFace::ALL {
                for (tx, ty) in [(0, 0), (side / 2, side / 2), (side - 1, side - 1)] {
                    let key = FrostTileKey { face, x: tx, y: ty };
                    let row = cache.tile(key, edge);
                    for (x, y) in [
                        (tx * edge, ty * edge),
                        ((tx + 1) * edge - 1, (ty + 1) * edge - 1),
                    ] {
                        let c = FrostCell { face, x, y };
                        assert_eq!(
                            row.direction(&s, c).to_array().map(f64::to_bits),
                            s.cell_direction(c).unwrap().to_array().map(f64::to_bits)
                        );
                        assert_eq!(
                            row.area(&s, c).to_bits(),
                            s.cell_area_m2(c).unwrap().to_bits()
                        );
                    }
                }
            }
            if side > MAX_PARTIAL_GEOMETRY_TILES as u32 {
                cache = PartialGeometryCache::default();
                for i in 0..MAX_PARTIAL_GEOMETRY_TILES {
                    cache.tile(
                        FrostTileKey {
                            face: FrostFace::PosZ,
                            x: i as u32,
                            y: 0,
                        },
                        edge,
                    );
                }
                let hot = FrostTileKey {
                    face: FrostFace::PosZ,
                    x: 0,
                    y: 0,
                };
                let old = FrostTileKey {
                    face: FrostFace::PosZ,
                    x: 1,
                    y: 0,
                };
                cache.tile(hot, edge);
                cache.tile(
                    FrostTileKey {
                        face: FrostFace::PosZ,
                        x: MAX_PARTIAL_GEOMETRY_TILES as u32,
                        y: 0,
                    },
                    edge,
                );
                assert_eq!(cache.rows.len(), MAX_PARTIAL_GEOMETRY_TILES);
                assert!(cache.rows.contains_key(&hot));
                assert!(!cache.rows.contains_key(&old));
                let cell = FrostCell {
                    face: old.face,
                    x: edge,
                    y: 0,
                };
                let reloaded = cache.tile(old, edge);
                assert_eq!(
                    reloaded.area(&s, cell).to_bits(),
                    s.cell_area_m2(cell).unwrap().to_bits()
                );
            }
        }
    }

    #[test]
    fn ordered_annuli_match_eager_receipt_bits_and_snapshot_on_repeat_overlap() {
        let dirs = [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::Z,
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::ONE,
            DVec3::new(-0.2, 0.9, -0.5),
            DVec3::new(-0.629, -0.754, 0.191),
        ];
        // Broad geometric test fixture only, independent of tool balance.
        for center in dirs {
            let mut eager = FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap();
            let mut fast = eager.clone();
            let p = center.normalize();
            let axis = if p.cross(DVec3::Z).length_squared() > 0.01 {
                p.cross(DVec3::Z).normalize()
            } else {
                p.cross(DVec3::X).normalize()
            };
            let q = (p + axis * 0.00009).normalize();
            for (hit, radius, budget) in [
                (p, 1.3, 0.23),
                (p, 1.3, 0.23),
                (q, 1.3, 0.17),
                (p, 0.20, 0.002),
                (q, 0.20, 0.002),
            ] {
                let expected = eager_partial_reference(&mut eager, hit, radius, budget);
                let actual = fast.apply_budgeted_disc(hit, radius, budget).unwrap();
                assert_eq!(
                    actual.newly_thawed_m2.to_bits(),
                    expected.newly_thawed_m2.to_bits(),
                    "{hit:?}"
                );
                assert_eq!(actual, expected, "{hit:?}");
                assert_eq!(fast.snapshot(), eager.snapshot());
            }
        }
        // Legacy coarse boundaries still preserve deterministic partial scalar
        // order, including a budget smaller than one scalar quantum.
        let mut eager = FrostSurface::new(25.0, 64).unwrap();
        let mut fast = eager.clone();
        for b in [0.000001, 0.1, 1.0, 5.0] {
            let expected = eager_partial_reference(&mut eager, DVec3::ONE, 4.0, b);
            let actual = fast.apply_budgeted_disc(DVec3::ONE, 4.0, b).unwrap();
            assert_eq!(actual, expected);
            assert_eq!(fast.snapshot(), eager.snapshot());
        }
    }
    #[test]
    fn held_cap_prefetch_and_exhaustion_remain_exact_after_monotonic_merge() {
        let mut fast = FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap();
        let mut eager = fast.clone();
        let p = DVec3::ONE.normalize();
        let radius = 0.6;
        let budget = 0.2;
        for i in 0..10 {
            if i == 2 {
                // An intervening authoritative replica merge can only reduce
                // frost, so cached geometric coverage must still consult live
                // cells and cannot double-credit state already thawed remotely.
                let mut remote = FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap();
                let other = (p + DVec3::new(0.00004, -0.00004, 0.0)).normalize();
                let d = remote.apply_budgeted_disc(other, 0.15, 0.04).unwrap();
                fast.merge_delta(&d).unwrap();
                eager.merge_delta(&d).unwrap();
            }
            let expected = eager_partial_reference(&mut eager, p, radius, budget);
            let actual = fast.apply_budgeted_disc(p, radius, budget).unwrap();
            assert_eq!(actual, expected);
            assert_eq!(fast.snapshot(), eager.snapshot());
            if i >= 7 {
                assert_eq!(actual.newly_thawed_m2, 0.0);
            }
        }
        let cache = fast.partial_cache.as_ref().unwrap();
        assert!(cache.exhausted);
        assert!(cache.pending.is_empty() && cache.tiles.is_empty());
        assert!(fast.clone().partial_cache.is_none());
        assert!(
            FrostSurface::from_snapshot(fast.snapshot())
                .unwrap()
                .partial_cache
                .is_none()
        );
    }
    #[test]
    fn fine_breath_exact_budget_at_faces_seams_and_poles() {
        let radius = (0.01 / std::f64::consts::PI).sqrt();
        for center in [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::Z,
            DVec3::new(1., 1., 0.),
            DVec3::ONE,
            DVec3::new(-0.2, 0.9, -0.5),
            DVec3::new(-0.629, -0.754, 0.191),
        ] {
            let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
            // Max face-center cell edge, not its projected diagonal, is 1.53 cm.
            let approx_max_edge = 2. * s.radius_m() / f64::from(s.face_resolution());
            assert!((0.01..0.02).contains(&approx_max_edge));
            assert_eq!(s.stored_tiles(), 0);
            let delta = s.apply_budgeted_disc(center, radius, 0.01).unwrap();
            println!(
                "FINE_BREATH center={center:?} area={:.9} cells={} tiles={} allocated={}",
                delta.newly_thawed_m2,
                delta.changed_cells,
                s.stored_tiles(),
                s.allocated_frost_bytes()
            );
            assert!(
                (0.0099..=0.01).contains(&delta.newly_thawed_m2),
                "breath at {center:?}: {}",
                delta.newly_thawed_m2
            );
            assert_eq!(delta.version, FINE_FROST_VERSION);
            assert!(s.stored_tiles() <= 16 && s.allocated_frost_bytes() <= 4096);
            assert_eq!(s.frost_at(center), Some(0));
            close(s.thawed_area_m2(), delta.newly_thawed_m2);
            let repeat = s.apply_budgeted_disc(center, radius, 0.01).unwrap();
            assert_eq!(repeat.newly_thawed_m2, 0.);
            assert_eq!(repeat.changed_cells, 0);
            // Every modified cell intersects this tiny exact cap: no distant
            // owner-cell fallback, including seam and pole hits.
            for t in s.snapshot().tiles {
                let size = s.tile_edge();
                for y in 0..size {
                    for x in 0..size {
                        let cell = FrostCell {
                            face: t.key.face,
                            x: t.key.x * size + x,
                            y: t.key.y * size + y,
                        };
                        if s.frost_cell(cell).unwrap() < 255 {
                            let d = s.cell_direction(cell).unwrap().distance(center.normalize());
                            assert!(
                                d <= radius / 2000.
                                    + 2_f64.sqrt() / f64::from(s.face_resolution())
                                    + 1e-12
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn fine_budget_overlap_snapshot_replica_and_work_limits() {
        let mut host = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let radius = (0.01 / std::f64::consts::PI).sqrt();
        let p = DVec3::new(1., 1., 0.).normalize();
        let q = (p + DVec3::Z * (0.035 / 2000.)).normalize();
        let first = host.apply_budgeted_disc(p, radius, 0.01).unwrap();
        let second = host.apply_budgeted_disc(q, radius, 0.01).unwrap();
        assert!(second.newly_thawed_m2 > 0.0 && second.newly_thawed_m2 < first.newly_thawed_m2);
        assert_eq!(
            host.apply_budgeted_disc(q, radius, 0.01)
                .unwrap()
                .newly_thawed_m2,
            0.
        );
        close(
            host.thawed_area_m2(),
            first.newly_thawed_m2 + second.newly_thawed_m2,
        );
        let mut guest = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        guest.merge_delta(&second).unwrap();
        guest.merge_delta(&first).unwrap();
        guest.merge_delta(&second).unwrap();
        assert_eq!(guest.snapshot(), host.snapshot());
        let snapshot = host.snapshot();
        let encoded = postcard::to_stdvec(&snapshot).unwrap();
        let decoded = postcard::from_bytes(&encoded).unwrap();
        assert_eq!(
            FrostSurface::from_snapshot(decoded).unwrap().snapshot(),
            snapshot
        );
        let mut mislabeled = snapshot.clone();
        mislabeled.version = FROST_VERSION;
        assert!(FrostSurface::from_snapshot(mislabeled).is_err());
        assert!(
            host.apply_disc(p, 2000. * std::f64::consts::PI, 255)
                .is_err()
        );
        assert!(
            host.apply_budgeted_disc(p, 2000. * std::f64::consts::PI, 0.01)
                .is_err()
        );
        assert_eq!(host.snapshot(), snapshot);
        let mut other = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let limited = other.apply_budgeted_disc(p, 0.20, 0.01).unwrap();
        assert!((0.0099..=0.01).contains(&limited.newly_thawed_m2));
        assert!(
            other
                .apply_budgeted_disc(p, 0.20, 0.01)
                .unwrap()
                .newly_thawed_m2
                > 0.0
        );
        assert_eq!(
            other
                .apply_budgeted_disc(-p, 0.000001, 0.01)
                .unwrap()
                .newly_thawed_m2,
            0.0
        );
        let legacy = FrostSurface::new(2000., 4096).unwrap();
        assert_eq!(legacy.snapshot().version, FROST_VERSION);
        assert_eq!(
            FrostSurface::from_snapshot(legacy.snapshot())
                .unwrap()
                .face_resolution(),
            4096
        );
    }
    fn verify_before(
        old: &FrostSurface,
        after: &FrostSurface,
        delta: &ThawDelta,
        before: &BeforeTiles,
    ) {
        assert_eq!(before.len(), delta.changed_tiles.len());
        assert_eq!(before.face_resolution(), after.face_resolution());
        let edge = after.tile_edge();
        let mut count = 0;
        let mut area = 0.0;
        for tile in &delta.changed_tiles {
            assert_eq!(before.was_pristine_tile(tile.key), Some(!old.tiles.contains_key(&tile.key)));
            assert_eq!(after.tile_is_clear(tile.key), Some(tile.state == FrostTileState::Clear));
            assert_eq!(after.tile_area_m2(tile.key), Some(after.square_area_m2(tile.key.x * edge, tile.key.y * edge, edge)));
            for y in tile.key.y * edge..(tile.key.y + 1) * edge {
                for x in tile.key.x * edge..(tile.key.x + 1) * edge {
                    let c = FrostCell {
                        face: tile.key.face,
                        x,
                        y,
                    };
                    let prior = before.frost_cell(c).unwrap();
                    assert_eq!(Some(prior), old.frost_cell(c));
                    let current = after.frost_cell(c).unwrap();
                    if prior != current {
                        count += 1;
                        area += after.cell_area_m2(c).unwrap() * f64::from(prior - current) / 255.0;
                    }
                }
            }
        }
        assert_eq!(count, delta.changed_cells);
        close(area, delta.newly_thawed_m2);
        assert_eq!(
            before.frost_cell(FrostCell {
                face: FrostFace::PosX,
                x: after.face_resolution(),
                y: 0
            }),
            None
        );
    }

    #[test]
    fn wide_fine_vehicle_caps_accept_small_budget_and_same_state_repeats() {
        // Actual old rejected radii, with small budgets to keep this a focused
        // functional regression. Fleet-rate stress is a separate explicit test.
        for (center, reach) in [(DVec3::Y, 20.), (DVec3::ONE, 9.)] {
            let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
            let center = unit(center).unwrap();
            let chord = 2. * ((reach / s.radius_m) * 0.5_f64).sin();
            let mut candidates = Vec::new();
            for face in FrostFace::ALL {
                assert!(s.collect_tiles(face, 0, 0, s.face_resolution, center, chord,
                    &mut candidates, MAX_FINE_BRUSH_TILES));
            }
            assert!(s.check_scan_work(&candidates, false).is_err());
            let budget = 0.01;
            for _ in 0..2 {
                let old = s.clone();
                let mut same = old.clone();
                let (d, before) = s.apply_budgeted_disc_with_before(center, reach, budget).unwrap();
                let repeat = same.apply_budgeted_disc(center, reach, budget).unwrap();
                assert_eq!(repeat, d);
                assert_eq!(same.snapshot(), s.snapshot());
                assert!(d.newly_thawed_m2 > 0. && d.newly_thawed_m2 <= budget);
                assert!(budget - d.newly_thawed_m2 < 0.000002);
                assert!(s.partial_cache.is_none());
                verify_before(&old, &s, &d, &before);
            }
        }
    }

    #[test]
    fn bounded_annulus_only_consumes_complete_ordered_prefix_and_returns_real_witness() {
        // An artificially small allowance on a small test planet exercises a
        // work cutoff without a multi-million-cell CI scan. The production
        // caller passes the unchanged MAX_FINE_SCAN_CELLS constant.
        let mut s = FrostSurface::new(2000., 128).unwrap();
        let center = DVec3::Y;
        let reach = 1200.;
        let budget = 1_000_000.;
        let chord = 2. * ((reach / s.radius_m) * 0.5_f64).sin();
        let mut candidates = Vec::new();
        for face in FrostFace::ALL {
            assert!(s.collect_tiles(face, 0, 0, s.face_resolution, center, chord,
                &mut candidates, MAX_FINE_BRUSH_TILES));
        }
        let old = s.clone();
        let mut cache = s.prepare_partial_cap(center, chord, budget, candidates, true);
        let allowance = (s.tile_edge() * s.tile_edge()) as usize * 4;
        let mut before = Some(BeforeTiles::new(s.face_resolution));
        let mut d = ThawDelta {version: FINE_FROST_VERSION, radius_m: s.radius_m,
            face_resolution: s.face_resolution, newly_thawed_m2: 0., changed_cells: 0,
            changed_tiles: Vec::new()};
        d.version = s.wire_version();
        let mut changed = BTreeSet::new();
        let used = s.run_partial_cap::<true>(&mut cache, budget, &mut d, &mut changed,
            &mut before, allowance);
        assert!(used > 0 && used <= allowance);
        assert!(d.changed_cells > 0 && d.changed_cells <= used as u64);
        assert!(d.newly_thawed_m2 > 0. && d.newly_thawed_m2 < budget);
        assert!(!cache.finished && !cache.can_retain());
        for key in changed {
            d.changed_tiles.push(s.tiles.canonicalize_changed(key).unwrap());
        }
        verify_before(&old, &s, &d, &before.unwrap());
        let mut reference = old;
        let expected = eager_partial_reference(&mut reference, center, reach, d.newly_thawed_m2);
        assert_eq!(expected, d);
        assert_eq!(reference.snapshot(), s.snapshot());
    }

    #[test]
    fn truncated_final_annulus_never_claims_fractional_perimeter_finished() {
        let s = FrostSurface::new(2000., 128).unwrap();
        let center = DVec3::Y;
        let chord = 0.5;
        let mut tiles = Vec::new();
        for face in FrostFace::ALL {
            assert!(s.collect_tiles(face, 0, 0, s.face_resolution, center, chord,
                &mut tiles, MAX_FINE_BRUSH_TILES));
        }
        let mut cache = s.prepare_partial_cap(center, chord, 10., tiles, true);
        cache.cutoff = chord;
        // Force a small complete-prefix allowance. When the complete final
        // band set cannot fit, no partial perimeter is exposed as final.
        let allowance = (s.tile_edge() * s.tile_edge()) as usize * 4;
        let (cutoff, _) = s.bounded_annulus(&cache, allowance).unwrap();
        assert!(cutoff < chord);
    }

    #[test]
    #[ignore = "fleet-scale receipt probe: run in E250 controlled CPU acceptance"]
    fn ufo_actual_100_square_metre_fine_pulse_has_real_receipt() {
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let before_state = s.clone();
        let (delta, before) = s.apply_budgeted_disc_with_before(DVec3::Y, 20., 100.).unwrap();
        assert!(delta.newly_thawed_m2 > 99.999 && delta.newly_thawed_m2 <= 100.);
        verify_before(&before_state, &s, &delta, &before);
    }


    #[test]
    fn tile_area_corner_terms_match_historical_four_analytic_terms_bitwise() {
        for (radius, n) in [
            (25., 8),
            (1000., SMALL_FACE_RESOLUTION),
            (2000., FINE_FACE_RESOLUTION),
            (6250., LARGE_FACE_RESOLUTION),
        ] {
            let s = if n > LEGACY_MAX_FACE_RESOLUTION {
                FrostSurface::new_compact(radius, n).unwrap()
            } else {
                FrostSurface::new(radius, n).unwrap()
            };
            let edge = s.tile_edge();
            let side = n / edge;
            for (tx, ty) in [
                (0, 0),
                (side / 2, side / 2),
                (side - 1, side - 1),
                (side - 1, 0),
            ] {
                let key = FrostTileKey {
                    face: FrostFace::PosZ,
                    x: tx,
                    y: ty,
                };
                let mut terms = TileAreaTerms::new(key, edge);
                for y in ty * edge..(ty + 1) * edge {
                    for x in tx * edge..(tx + 1) * edge {
                        let (u0, u1) = (s.grid_uv(f64::from(x)), s.grid_uv(f64::from(x + 1)));
                        let (v0, v1) = (s.grid_uv(f64::from(y)), s.grid_uv(f64::from(y + 1)));
                        let f = |u: f64, v: f64| (u * v).atan2((1.0 + u * u + v * v).sqrt());
                        let original =
                            (f(u1, v1) - f(u0, v1) - f(u1, v0) + f(u0, v0)) * radius * radius;
                        let cell = FrostCell {
                            face: key.face,
                            x,
                            y,
                        };
                        assert_eq!(
                            original.to_bits(),
                            terms.cell_area(&s, cell).to_bits(),
                            "{n} {x} {y}"
                        );
                        assert_eq!(original.to_bits(), s.cell_area_m2(cell).unwrap().to_bits());
                    }
                }
                assert_eq!(
                    terms.known.iter().filter(|&&b| b).count(),
                    (edge as usize + 1).pow(2)
                );
            }
        }
    }

    /// Independent pre-optimisation whole-cap reference: original per-cell
    /// area reads and historical correction loops, no corner-term cache.
    fn whole_cap_reference_with_before(
        s: &mut FrostSurface,
        center: DVec3,
        radius: f64,
        budget: f64,
    ) -> (ThawDelta, BeforeTiles) {
        let center = unit(center).unwrap();
        let chord = 2. * ((radius / s.radius_m).min(std::f64::consts::PI) * 0.5).sin();
        assert!(budget >= std::f64::consts::PI * s.radius_m * s.radius_m * chord * chord);
        let mut delta = ThawDelta {
            version: s.wire_version(),
            radius_m: s.radius_m,
            face_resolution: s.face_resolution,
            newly_thawed_m2: 0.,
            changed_cells: 0,
            changed_tiles: Vec::new(),
        };
        let mut before = Some(BeforeTiles::new(s.face_resolution));
        let mut changed = BTreeSet::new();
        let mut candidates = Vec::new();
        assert!(s.collect_budgeted_candidates(
            center,
            chord,
            &mut candidates,
            MAX_FINE_BRUSH_TILES
        ));
        s.check_scan_work(&candidates, true).unwrap();
        let edge = s.tile_edge();
        for (key, full) in candidates {
            if matches!(s.tiles.get(&key), Some(FrostTileState::Clear)) {
                continue;
            }
            if full && !s.tiles.contains_key(&key) {
                let a = s.square_area_m2(key.x * edge, key.y * edge, edge);
                if delta.newly_thawed_m2 + a <= budget {
                    s.mark_changed::<true>(key, &mut changed, &mut before);
                    s.tiles.insert_clear(key).unwrap();
                    delta.changed_cells += u64::from(edge * edge);
                    delta.newly_thawed_m2 += a;
                    continue;
                }
            }
            for y in key.y * edge..(key.y + 1) * edge {
                for x in key.x * edge..(key.x + 1) * edge {
                    let cell = FrostCell {
                        face: key.face,
                        x,
                        y,
                    };
                    let from = s.frost_cell(cell).unwrap();
                    if from == 0 {
                        continue;
                    }
                    let cover = if full {
                        FULL_FROST
                    } else {
                        s.coverage_steps(cell, center, chord)
                    };
                    let available = from.saturating_sub(FULL_FROST - cover);
                    if available == 0 {
                        continue;
                    }
                    s.take_budgeted::<true>(
                        cell,
                        available,
                        budget,
                        &mut delta,
                        &mut changed,
                        &mut before,
                    );
                }
            }
        }
        for key in changed {
            delta
                .changed_tiles
                .push(s.tiles.canonicalize_changed(key).unwrap());
        }
        (delta, before.unwrap())
    }

    #[test]
    fn dyadic_coverage_bounds_match_exact_recursive_scalars_and_thresholds() {
        let mut ambiguous=0;
        for (world_radius,n) in [(1000.,SMALL_FACE_RESOLUTION),(2000.,FINE_FACE_RESOLUTION),(6250.,LARGE_FACE_RESOLUTION)] {
            let s=FrostSurface::new_compact(world_radius,n).unwrap();
            for (raw,radius) in [(DVec3::Z,0.35),(DVec3::new(1.,0.06,1.),2.0),
                (DVec3::ONE,(800./std::f64::consts::PI).sqrt())] {
                let center=unit(raw).unwrap();
                let tangent=center.cross(DVec3::Y).normalize();
                let angle=radius/world_radius;
                let chord=2.*(angle*0.5).sin();
                // Near the true circle edge, including chart seams/corners,
                // both neighboring roots and nontrivial exact scalar bins.
                let edge=center*angle.cos()+tangent*angle.sin();
                let c=s.cell_at(edge).unwrap();
                for dy in -2i32..=2{for dx in -2i32..=2{
                    let x=(c.x as i32+dx).clamp(0,n as i32-1)as u32;
                    let y=(c.y as i32+dy).clamp(0,n as i32-1)as u32;
                    let cell=FrostCell{face:c.face,x,y};
                    let actual_area=s.cell_area_m2(cell).unwrap();
                    let exact=s.coverage_steps(cell,center,chord);
                    ambiguous+=usize::from(exact>0&&exact<FULL_FROST);
                    assert_eq!(s.bounded_coverage_steps_with_area(cell,center,chord,||actual_area,None),exact);
                    // Test both sides of the actual old quantization boundary,
                    // and extreme live scalar values, not just pristine cells.
                    let minimum=FULL_FROST-exact;
                    for from in [1,17,127,254,FULL_FROST,minimum,minimum.saturating_add(1)]{
                        let got=s.bounded_coverage_steps_with_area(cell,center,chord,||actual_area,Some(from));
                        assert_eq!(from>FULL_FROST-got,from>FULL_FROST-exact,"{n} {cell:?} {from}");
                    }
                }}
            }
        }
        assert!(ambiguous>0,"fixtures must actually exercise boundary recursion");
    }

    #[test]
    fn bounded_coverage_cumulative_whole_caps_and_cold_queries_match_reference() {
        let limits=CompactFrostLimits{clear_runs:100_000,mixed_tiles:100_000,mixed_bytes:64*1024*1024};
        for (world_radius,n) in [(1000.,SMALL_FACE_RESOLUTION),(2000.,FINE_FACE_RESOLUTION),(6250.,LARGE_FACE_RESOLUTION)]{
            let mut s=FrostSurface::new_compact(world_radius,n).unwrap();
            let mut reference=s.clone();
            for (pass,raw) in [DVec3::new(1.,0.06,1.),DVec3::new(1.,0.06,1.),DVec3::new(1.,0.06002,1.)].into_iter().enumerate(){
                let center=unit(raw).unwrap();
                let normalized=unit(center).unwrap();
                let radius=0.8;
                let chord=2.*(radius/world_radius*0.5).sin();
                let budget=2.1;
                // Independent old per-cell availability oracle over actual
                // candidate geometry. No mutable or cached guessed state.
                let mut keys=Vec::new();
                assert!(reference.collect_budgeted_candidates(normalized,chord,&mut keys,MAX_FINE_BRUSH_TILES));
                let (mut nodes,mut cells)=(MAX_COMPACT_BRUSH_NODES,MAX_FINE_SCAN_CELLS);
                let cold=keys.iter().any(|&(k,_)|cold_leaf_reference(&reference,k,normalized,chord,&mut nodes,&mut cells).unwrap());
                assert_eq!(s.cap_has_thawable(center,radius).unwrap(),cold);
                assert_eq!(cold,pass!=1,"only the identical repeated cap is exhausted");
                let old=s.clone();
                let (d,before)=s.apply_budgeted_disc_with_before(center,radius,budget).unwrap();
                let (expected,expected_before)=whole_cap_reference_with_before(&mut reference,center,radius,budget);
                assert_eq!(d.newly_thawed_m2.to_bits(),expected.newly_thawed_m2.to_bits());
                assert_eq!(d,expected);
                assert_eq!(before.tiles,expected_before.tiles);
                verify_before(&old,&s,&d,&before);
                assert_eq!(s.compact_snapshot(limits).unwrap(),reference.compact_snapshot(limits).unwrap());
                // Same actual key, no fresh work or payout; reconstructing
                // the authority drops the optimization, not the actual state.
                let key=(normalized.to_array().map(f64::to_bits),chord.to_bits());
                assert_eq!(s.exhausted_whole_cap,Some(key));
                assert!(!s.cap_has_thawable(center,radius).unwrap());
                assert!(s.clone().exhausted_whole_cap.is_none());
                let loaded=FrostSurface::from_compact_snapshot(s.compact_snapshot(limits).unwrap(),limits).unwrap();
                assert!(loaded.exhausted_whole_cap.is_none());
                assert!(!loaded.cap_has_thawable(center,radius).unwrap());
            }
        }
    }

    #[test]
    fn measured_whole_cap_matches_historical_receipt_and_before_bytes() {
        // Real native first three stress contacts plus a cube seam/corner,
        // tiny cell brush, repeated/mixed overlaps and both authority stores.
        let reach = (1.75 / std::f64::consts::PI).sqrt();
        let a = DVec3::new(809.7040688063919, 934.4666546569445, -1583.6557352350148);
        let b = DVec3::new(810.1371681013482, 933.8638510727777, -1583.7310150211326);
        let c = DVec3::new(810.5033264481157, 933.2273958860425, -1583.8607418809486);
        let cases = [
            (a, reach, 1.75),
            (b, reach, 1.75),
            (c, reach, 1.75),
            (c, reach, 1.75),
            (DVec3::new(1., 0., 1.), 0.35, 2.0),
            (DVec3::ONE, 0.11, 0.05),
            (DVec3::Z, 0.002, 0.001),
        ];
        let limits = CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        for compact in [false, true] {
            let mut s = if compact {
                FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap()
            } else {
                FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap()
            };
            let mut reference = s.clone();
            for (center, radius, budget) in cases {
                let old = s.clone();
                let (d, before) = s
                    .apply_budgeted_disc_with_before(center, radius, budget)
                    .unwrap();
                let (expected, expected_before) =
                    whole_cap_reference_with_before(&mut reference, center, radius, budget);
                assert_eq!(
                    d.newly_thawed_m2.to_bits(),
                    expected.newly_thawed_m2.to_bits()
                );
                assert_eq!(d, expected);
                assert_eq!(before.tiles, expected_before.tiles);
                verify_before(&old, &s, &d, &before);
                if compact {
                    assert_eq!(
                        s.compact_snapshot(limits).unwrap(),
                        reference.compact_snapshot(limits).unwrap()
                    );
                } else {
                    assert_eq!(s.snapshot(), reference.snapshot());
                }
            }
        }
    }

    #[test]
    fn plasmawerfer_whole_cap_staged_tiles_match_historical_receipt_bits() {
        // Actual base configured Plasmawerfer budget and catalog f32 radius
        // on the native medium reference sphere. First real native contact,
        // then a two-chart seam. Seed mixed preimages near the centre and the
        // cap perimeter, even if the rest of the cap is pristine.
        let budget=800.;
        let radius=f64::from((budget/std::f64::consts::PI).sqrt() as f32);
        let cases=[
            DVec3::new(819.7238780180566,939.1651197889342,-1575.9372435968055),
            DVec3::new(1.,0.06,1.),
        ];
        let limits=CompactFrostLimits{clear_runs:100_000,mixed_tiles:100_000,mixed_bytes:64*1024*1024};
        for compact in [false,true] {
            let mut s=if compact {FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap()}
                else {FrostSurface::new(2000.,FINE_FACE_RESOLUTION).unwrap()};
            for center in cases {
                let direction=unit(center).unwrap();
                let tangent=direction.cross(DVec3::Y).normalize();
                let angle=radius/s.radius_m();
                let perimeter=direction*angle.cos()+tangent*angle.sin();
                s.apply_disc(direction,0.12,97).unwrap();
                s.apply_disc(perimeter,0.12,101).unwrap();
                let mut reference=s.clone();
                let old=s.clone();
                let (d,before)=s.apply_budgeted_disc_with_before(center,radius,budget).unwrap();
                let (expected,expected_before)=whole_cap_reference_with_before(&mut reference,center,radius,budget);
                assert!(d.newly_thawed_m2>790. && d.newly_thawed_m2<=budget);
                assert_eq!(d.newly_thawed_m2.to_bits(),expected.newly_thawed_m2.to_bits());
                assert_eq!(d,expected);
                assert_eq!(before.tiles,expected_before.tiles);
                assert!(d.changed_tiles.iter().any(|tile|matches!(tile.state,FrostTileState::Clear)
                    && before.was_pristine_tile(tile.key)==Some(true)));
                assert!(d.changed_tiles.iter().any(|tile|matches!(tile.state,FrostTileState::Mixed(_))));
                assert!(d.changed_tiles.iter().any(|tile|before.was_pristine_tile(tile.key)==Some(false)));
                for tile in &d.changed_tiles{
                    // The entire before/post tile bytes agree with the
                    // independent old path and real original/live store.
                    assert_eq!(before.tiles.get(&tile.key),Some(&old.tiles.get(&tile.key).cloned()));
                    assert_eq!(s.tiles.get(&tile.key),Some(&tile.state));
                }
                if compact{
                    assert_eq!(s.compact_snapshot(limits).unwrap(),reference.compact_snapshot(limits).unwrap());
                }else{assert_eq!(s.snapshot(),reference.snapshot());}
                if center==cases[1] {
                    assert!(d.changed_tiles.iter().any(|tile|tile.key.face==FrostFace::PosX));
                    assert!(d.changed_tiles.iter().any(|tile|tile.key.face==FrostFace::PosZ));
                }
            }
        }
    }

    /// The pre-optimization cold leaf oracle: same conservative cap bound,
    /// actual live scalar read per cell and exact recursive coverage.
    fn cold_leaf_reference(s:&FrostSurface,key:FrostTileKey,center:DVec3,chord:f64,
        nodes:&mut usize,cells:&mut usize)->Result<bool,String>{
        *nodes=nodes.checked_sub(1).ok_or("cold footprint node work limit")?;
        let edge=s.tile_edge();let x=key.x*edge;let y=key.y*edge;
        let middle=key.face.direction(s.grid_uv(f64::from(x)+f64::from(edge)*0.5),
            s.grid_uv(f64::from(y)+f64::from(edge)*0.5));
        let d=middle.distance(center);
        let bound=2.0_f64.sqrt()*f64::from(edge)/f64::from(s.face_resolution);
        if d>chord+bound+1e-14{return Ok(false)}
        let clear=s.tiles.compact_covers_square(ClearSquare{face:key.face,x:key.x,y:key.y,span:1});
        if clear==Some(true){return Ok(false)}
        let full=d+bound<=chord+1e-14||chord>=2.;
        if full&&clear==Some(false){return Ok(true)}
        if matches!(s.tiles.get(&key),Some(FrostTileState::Clear)){return Ok(false)}
        if full{return Ok(true)}
        for cy in y..y+edge{for cx in x..x+edge{
            *cells=cells.checked_sub(1).ok_or("cold footprint cell work limit")?;
            let c=FrostCell{face:key.face,x:cx,y:cy};
            let from=s.frost_cell(c).ok_or("invalid cold footprint cell")?;
            if from>0&&from>FULL_FROST-s.coverage_steps(c,center,chord){return Ok(true)}
        }}
        Ok(false)
    }

    #[test]
    fn cold_cap_leaf_direct_reads_keep_exact_scalar_result_and_work_allowance(){
        for compact in [false,true]{
            let mut s=if compact{FrostSurface::new_compact(20.,32).unwrap()}
                else{FrostSurface::new(20.,32).unwrap()};
            for amount in [0,91,255]{
                if amount!=0{s.apply_disc(DVec3::new(1.,0.,1.),1.2,amount).unwrap();}
                for raw in [DVec3::new(1.,0.,1.),DVec3::new(1.,0.03,1.),DVec3::Z]{
                    let center=unit(raw).unwrap();
                    let key=s.tile_index(s.cell_at(center).unwrap()).0;
                    for radius in [0.03,0.4,1.2,2.4,30.]{
                        let chord=2.*((radius/s.radius_m).min(std::f64::consts::PI)*0.5).sin();
                        for available in [0,1,16,256]{
                            let(mut nodes,mut cells)=(10,available);
                            let(mut old_nodes,mut old_cells)=(nodes,cells);
                            let got=s.query_cold_cap(key.face,key.x*s.tile_edge(),key.y*s.tile_edge(),s.tile_edge(),center,chord,&mut nodes,&mut cells);
                            let expected=cold_leaf_reference(&s,key,center,chord,&mut old_nodes,&mut old_cells);
                            assert_eq!((got,nodes,cells),(expected,old_nodes,old_cells));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn exact_before_witness_budget_repeated_overlap_seam_and_default_bits() {
        let mut host = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut standard = host.clone();
        let seam = DVec3::new(1.0, 0.0, 1.0);
        for (center, reach, budget) in [
            (seam, 0.13, 0.01),
            (seam, 0.13, 0.01),
            (seam, 0.13, 0.01),
            (DVec3::new(1., 0.00004, 1.), 0.20, 0.01),
            (seam, 0.35, 2.0),
            (seam, 0.35, 2.0),
            (DVec3::Y, 2.5, 1.0),
        ] {
            let old = host.clone();
            let (delta, before) = host
                .apply_budgeted_disc_with_before(center, reach, budget)
                .unwrap();
            let normal_delta = standard.apply_budgeted_disc(center, reach, budget).unwrap();
            assert_eq!(
                delta.newly_thawed_m2.to_bits(),
                normal_delta.newly_thawed_m2.to_bits()
            );
            assert_eq!(delta, normal_delta);
            assert_eq!(host.snapshot(), standard.snapshot());
            verify_before(&old, &host, &delta, &before);
            assert!(
                before
                    .frost_cell(host.cell_at(DVec3::NEG_Y).unwrap())
                    .is_none()
            );
        }
        let old = host.snapshot();
        assert!(
            host.apply_budgeted_disc_with_before(seam, f64::NAN, 1.)
                .is_err()
        );
        assert!(
            host.apply_budgeted_disc_with_before(seam, 2000. * std::f64::consts::PI, 0.01)
                .is_err()
        );
        assert_eq!(host.snapshot(), old);
        assert!(
            host.apply_budgeted_disc_with_before(seam, 0., 1.)
                .unwrap()
                .1
                .is_empty()
        );
    }

    #[test]
    fn exact_before_witness_debug_owner_fallback_full_tiles_and_legacy() {
        for resolution in [8, 32, FINE_FACE_RESOLUTION] {
            let mut s = FrostSurface::new(20., resolution).unwrap();
            let mut standard = s.clone();
            let whole_reach = if resolution == FINE_FACE_RESOLUTION {
                0.015
            } else {
                std::f64::consts::PI * 20.
            };
            for (reach, amount) in [(0.00000000001, 51), (whole_reach, 255), (whole_reach, 255)] {
                let old = s.clone();
                let (d, b) = s.apply_disc_with_before(DVec3::X, reach, amount).unwrap();
                assert_eq!(d, standard.apply_disc(DVec3::X, reach, amount).unwrap());
                assert_eq!(s.snapshot(), standard.snapshot());
                verify_before(&old, &s, &d, &b);
            }
            let old = s.snapshot();
            assert!(s.apply_disc_with_before(DVec3::NAN, 1., 255).is_err());
            if resolution == FINE_FACE_RESOLUTION {
                assert!(
                    s.apply_disc_with_before(DVec3::X, 20. * std::f64::consts::PI, 255)
                        .is_err()
                );
            }
            assert_eq!(s.snapshot(), old);
        }
    }

    #[test]
    fn tile_clear_query_never_certifies_mixed_or_missing() {
        let mut s = FrostSurface::new(12., 32).unwrap();
        let key = FrostTileKey {
            face: FrostFace::PosX,
            x: 0,
            y: 0,
        };
        assert_eq!(s.tile_is_clear(key), Some(false));
        assert_eq!(
            s.tile_is_clear(FrostTileKey {
                face: FrostFace::PosX,
                x: 99,
                y: 0
            }),
            None
        );
        s.apply_disc(DVec3::X, 0.1, 128).unwrap();
        assert_eq!(s.tile_is_clear(key), Some(false));
        s.apply_disc(DVec3::X, 12. * std::f64::consts::PI, 255)
            .unwrap();
        assert_eq!(s.tile_is_clear(key), Some(true));
    }
    fn compact_test_limits() -> CompactFrostLimits {
        CompactFrostLimits { clear_runs: 64, mixed_tiles: 64, mixed_bytes: 64 * 256 }
    }

    #[test]
    fn pinned_compact_cut_identity_rejects_all_changed_and_reconstructed_roots() {
        let mut live=FrostSurface::new_compact(20.,32).unwrap();
        let pristine=live.pin_compact_cut().unwrap();
        assert!(live.same_compact_cut(&pristine));
        assert!(!live.same_compact_cut(&FrostSurface::new(20.,32).unwrap()));
        assert!(!live.same_compact_cut(&FrostSurface::new_compact(20.,64).unwrap()));
        let (d,_)=live.apply_disc_with_before(DVec3::X,0.00000000001,51).unwrap();
        assert!(d.changed_cells>0);
        assert!(!live.same_compact_cut(&pristine));
        let mixed=live.pin_compact_cut().unwrap();
        assert!(live.same_compact_cut(&mixed));
        let restored=FrostSurface::from_compact_snapshot(live.compact_snapshot(compact_test_limits()).unwrap(),compact_test_limits()).unwrap();
        assert!(!live.same_compact_cut(&restored));
        let (d,_)=live.apply_disc_with_before(DVec3::Z,std::f64::consts::PI*20.,255).unwrap();
        assert!(d.changed_cells>0);
        assert!(!live.same_compact_cut(&mixed));
        let clear=live.pin_compact_cut().unwrap();
        assert!(live.same_compact_cut(&clear));
        assert!(!clear.same_compact_cut(&pristine));
    }

    #[test]
    fn compact_actual_leaf_receipts_and_witness_match_legacy() {
        let limits = compact_test_limits();
        let mut legacy = FrostSurface::new(20., 32).unwrap();
        let mut compact = FrostSurface::new_compact(20., 32).unwrap();
        let mut replica = compact.clone();
        let motions = [
            (DVec3::X, 0.00000000001, 51),
            (DVec3::new(1., 1., 0.), 2.5, 255),
            (DVec3::NEG_Y, 6., 127),
            (DVec3::Z, std::f64::consts::PI * 20., 255),
        ];
        for (dir, reach, amount) in motions {
            let old = compact.clone();
            let (a, _) = legacy.apply_disc_with_before(dir, reach, amount).unwrap();
            let (b, before) = compact.apply_disc_with_before(dir, reach, amount).unwrap();
            assert_eq!(a,b); // existing leaf delta, receipt and ordering exact
            verify_before(&old, &compact, &b, &before);
            old.validate_compact_successor(&compact).unwrap();
            replica.merge_delta(&b).unwrap();
            replica.merge_delta(&b).unwrap();
            assert_eq!(replica.compact_snapshot(limits).unwrap(),compact.compact_snapshot(limits).unwrap());
            close(legacy.thawed_area_m2(),compact.thawed_area_m2());
            for tile in &legacy.snapshot().tiles {
                assert_eq!(compact.tile_state(tile.key),Some(Some(&tile.state)));
            }
        }
        let clear = compact.compact_storage().unwrap();
        assert_eq!((clear.clear_runs, clear.clear_tiles, clear.mixed_tiles),(6,24,0));
        assert!(compact.try_legacy_snapshot().is_err());
        assert!(legacy.compact_snapshot(limits).is_err());
        assert_eq!(compact.first_compact_uncovered(None),Ok(None));
    }

    #[test]
    fn compact_budget_overlap_restore_and_mixed_disjointness() {
        let limits = compact_test_limits();
        let mut a = FrostSurface::new(20., 64).unwrap();
        let mut b = FrostSurface::new_compact(20., 64).unwrap();
        for dir in [DVec3::X,DVec3::X,DVec3::new(1.,1.,0.),DVec3::NEG_Z] {
            let old = b.clone();
            let (expected,_) = a.apply_budgeted_disc_with_before(dir,0.8,0.12).unwrap();
            let (actual,before) = b.apply_budgeted_disc_with_before(dir,0.8,0.12).unwrap();
            assert_eq!(expected,actual);
            verify_before(&old,&b,&actual,&before);
            old.validate_compact_successor(&b).unwrap();
            if actual.newly_thawed_m2>0. {
                assert!(b.validate_compact_successor(&old).is_err());
            }
        }
        let snapshot = b.compact_snapshot(limits).unwrap();
        let bytes = postcard::to_stdvec(&snapshot).unwrap();
        let encoded: CompactFrostSnapshot = postcard::from_bytes(&bytes).unwrap();
        let restored = FrostSurface::from_compact_snapshot(encoded,limits).unwrap();
        assert_eq!(restored.compact_snapshot(limits).unwrap(),snapshot);
        b.validate_compact_successor(&restored).unwrap();
        restored.validate_compact_successor(&b).unwrap();
        close(a.thawed_area_m2(),b.thawed_area_m2());
        let mixed = snapshot.mixed_tiles.first().expect("real partial frost leaf");
        let square = ClearSquare { face:mixed.key.face,x:mixed.key.x,y:mixed.key.y,span:1 };
        assert_eq!(b.nonpristine_square(square),Some(true));
        assert_eq!(b.compact_covers_square(square),Some(false));
        assert_eq!(b.first_compact_uncovered_square(square),Ok(Some(mixed.key)));
        let mut wrong=snapshot.clone();
        let code=clear_runs::ClearRuns::new(4).unwrap().code_for(mixed.key).unwrap();
        wrong.clear_runs=vec![ClearRun{face:mixed.key.face,start_morton:code,end_morton_exclusive:code+1}];
        assert!(FrostSurface::from_compact_snapshot(wrong,limits).is_err());
        let mut wrong=snapshot.clone();
        wrong.mixed_tiles[0].state=FrostTileState::Clear;
        assert!(FrostSurface::from_compact_snapshot(wrong,limits).is_err());
        let mut wrong=snapshot.clone();
        wrong.mixed_tiles[0].state=FrostTileState::Mixed(vec![FULL_FROST;256]);
        assert!(FrostSurface::from_compact_snapshot(wrong,limits).is_err());
        let mut wrong=snapshot.clone();
        wrong.version+=1;
        assert!(FrostSurface::from_compact_snapshot(wrong,limits).is_err());
        let too_small=CompactFrostLimits{mixed_tiles:0,..limits};
        assert!(b.compact_snapshot(too_small).is_err());
        assert!(FrostSurface::from_compact_snapshot(snapshot,too_small).is_err());
    }

    #[test]
    fn compact_budgeted_prune_preserves_actual_row_major_receipts(){
        let mut legacy=FrostSurface::new(20.,64).unwrap();
        let mut compact=FrostSurface::new_compact(20.,64).unwrap();
        for(d,r,a)in [(DVec3::X,17.,255),(DVec3::Y,3.,91)]{
            assert_eq!(legacy.apply_disc(d,r,a).unwrap(),compact.apply_disc(d,r,a).unwrap());
        }
        let before=compact.clone();
        let(a,_)=legacy.apply_budgeted_disc_with_before(DVec3::Z,20.*std::f64::consts::PI,
            legacy.total_area_m2()).unwrap();
        let(b,witness)=compact.apply_budgeted_disc_with_before(DVec3::Z,20.*std::f64::consts::PI,
            compact.total_area_m2()).unwrap();
        assert_eq!(a,b);
        verify_before(&before,&compact,&b,&witness);
        assert_eq!(compact.compact_storage().unwrap().clear_runs,6);
    }

    /// E289: every actual selected physical profile has the same 11.28cm
    /// breath diameter and m² receipt semantics, including seams/corners.
    #[test]
    fn compact_planet_profiles_preserve_metric_breath_and_replay_identity() {
        let profiles = [(1000., SMALL_FACE_RESOLUTION), (2000., FINE_FACE_RESOLUTION),
            (6250., LARGE_FACE_RESOLUTION)];
        let breath_radius=(0.01/std::f64::consts::PI).sqrt();
        for (radius,res) in profiles {
            let edge=2.*radius/f64::from(res);
            assert!((0.01..0.02).contains(&edge));
            for dir in [DVec3::X, DVec3::new(1.,1.,0.), DVec3::ONE] {
                let mut host=FrostSurface::new_compact(radius,res).unwrap();
                let mut guest=host.clone();
                assert_eq!(host.stored_tiles(),0);
                assert_eq!(host.allocated_frost_bytes(),0);
                let (d,before)=host.apply_budgeted_disc_with_before(dir,breath_radius,0.01).unwrap();
                assert!((0.0099..=0.01).contains(&d.newly_thawed_m2));
                assert_eq!(d.version,FINE_FROST_VERSION);
                assert_eq!(host.frost_at(dir),Some(0));
                assert!(host.stored_tiles()<=16&&host.allocated_frost_bytes()<=4096);
                verify_before(&guest,&host,&d,&before);
                close(host.thawed_area_m2(),d.newly_thawed_m2);
                guest.merge_delta(&d).unwrap(); guest.merge_delta(&d).unwrap();
                let limits=CompactFrostLimits{clear_runs:64,mixed_tiles:64,mixed_bytes:64*256};
                assert_eq!(guest.compact_snapshot(limits).unwrap(),host.compact_snapshot(limits).unwrap());
                let encoded=encode_compact_frost(&host,limits,MAX_COMPACT_FROST_CODEC_BYTES).unwrap();
                let restored=decode_compact_frost(&encoded,radius,res,limits,MAX_COMPACT_FROST_CODEC_BYTES).unwrap();
                host.validate_compact_successor(&restored).unwrap();
                restored.validate_compact_successor(&host).unwrap();
                assert_eq!(host.apply_budgeted_disc(dir,breath_radius,0.01).unwrap().newly_thawed_m2,0.);
                let foreign=if res==SMALL_FACE_RESOLUTION {(2000.,FINE_FACE_RESOLUTION)} else {(1000.,SMALL_FACE_RESOLUTION)};
                assert!(FrostSurface::new_compact(foreign.0,foreign.1).unwrap().merge_delta(&d).is_err());
                assert!(decode_compact_frost(&encoded,foreign.0,foreign.1,limits,MAX_COMPACT_FROST_CODEC_BYTES).is_err());
            }
        }
        assert!(FrostSurface::new(6250.,LARGE_FACE_RESOLUTION).is_err());
        assert!(FrostSurface::new_compact(6250.,2*LARGE_FACE_RESOLUTION).is_err());
    }

    #[test]
    fn compact_fine_full_planet_restores_without_expansion() {
        for (radius,res) in [(1000.,SMALL_FACE_RESOLUTION),(2000.,FINE_FACE_RESOLUTION),(6250.,LARGE_FACE_RESOLUTION)] {
        let side=res/TILE_EDGE;
        let count=u64::from(side)*u64::from(side);
        let snapshot=CompactFrostSnapshot{
            version:compact_frost_snapshot_version(res),radius_m:radius,face_resolution:res,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:count}).to_vec(),
            mixed_tiles:Vec::new(),
        };
        let limits=CompactFrostLimits{clear_runs:6,mixed_tiles:0,mixed_bytes:0};
        let mut s=FrostSurface::from_compact_snapshot(snapshot.clone(),limits).unwrap();
        assert_eq!(s.compact_storage().unwrap().clear_tiles,6*count);
        assert_eq!(s.compact_clear_squares().unwrap().count(),6);
        assert_eq!(s.compact_mixed_rows().unwrap().count(),0);
        assert_eq!(s.allocated_frost_bytes(),0);
        assert_eq!(u64::try_from(s.stored_tiles()).unwrap(),6*count);
        assert_eq!(s.compact_snapshot(limits).unwrap(),snapshot);
        assert!(s.try_legacy_snapshot().is_err());
        assert_eq!(s.first_compact_uncovered(None),Ok(None));
        let square=ClearSquare{face:FrostFace::NegZ,x:0,y:0,span:side};
        assert_eq!(s.compact_covers_square(square),Some(true));
        assert_eq!(s.first_compact_uncovered_square(square),Ok(None));
        assert_eq!(s.frost_at(DVec3::NEG_Z),Some(0));
        assert!((s.thawed_area_m2()-s.total_area_m2()).abs()<1e-4);
        // No per-tile expansion: both whole-cap and partial-budget routes
        // accept a genuinely cleared entire fine globe as a zero receipt.
        let total=s.total_area_m2();
        for budget in [100.,total]{
            let(delta,before)=s.apply_budgeted_disc_with_before(DVec3::X,
                radius*std::f64::consts::PI,budget).unwrap();
            assert!(delta.changed_tiles.is_empty()&&before.is_empty());
            assert_eq!((delta.changed_cells,delta.newly_thawed_m2),(0,0.));
        }
        assert_eq!(s.compact_snapshot(limits).unwrap(),snapshot);
        }
    }

    #[test]
    fn full_planet_uses_only_clear_markers() {
        let mut s = FrostSurface::new(12.0, 32).unwrap();
        let delta = s
            .apply_disc(DVec3::X, 12.0 * std::f64::consts::PI, 255)
            .unwrap();
        assert_eq!(delta.changed_cells, 6 * 32 * 32);
        close(delta.newly_thawed_m2, s.total_area_m2());
        close(s.thawed_area_m2(), s.total_area_m2());
        assert_eq!(s.stored_tiles(), 24);
        assert_eq!(s.allocated_frost_bytes(), 0);
        assert!(
            s.snapshot()
                .tiles
                .iter()
                .all(|t| t.state == FrostTileState::Clear)
        );
    }
}
