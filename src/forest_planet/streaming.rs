//! E244/E250 CPU contract for bounded local spherical terrain/forest streaming.
//! Chunk identity is exactly the E244 layout cube-cell key; a mesh LOD never
//! changes that identity, authoritative frost, vegetation IDs or ground height.
//! No all-world mesh, render entity, texture or load is created here. Residents
//! are reservations for the native adapter, not a claim that GPU assets are ready.
use bevy::math::DVec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

pub const FOREST_STREAMING_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChunkEdge {
    UMin,
    UMax,
    VMin,
    VMax,
}
impl ChunkEdge {
    pub const ALL: [Self; 4] = [Self::UMin, Self::UMax, Self::VMin, Self::VMax];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChunkBounds {
    pub center: DVec3,
    pub corners: [DVec3; 4],
    /// Conservative enclosing angular cap, including all interior points.
    pub cap_radius_rad: f64,
}
impl ChunkBounds {
    pub fn lower_distance_m(self, q: DVec3, radius_m: f64) -> f64 {
        (arc_angle(self.center, q) - self.cap_radius_rad).max(0.) * radius_m
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkGrid {
    side: u16,
}
impl ChunkGrid {
    pub fn new(side: u16) -> Result<Self, &'static str> {
        if !(12..=128).contains(&side) {
            return Err("chunk graph_face_side");
        }
        Ok(Self { side })
    }
    pub fn side(self) -> u16 {
        self.side
    }
    pub fn chunk_count(self) -> usize {
        6 * (self.side as usize).pow(2)
    }

    /// Layout NodeId-compatible canonical mapping. Tie choice X, then Y, then Z
    /// matches E244; poles and radial vectors of any finite nonzero length work.
    pub fn cell_for(self, direction: DVec3) -> Option<ChunkId> {
        let q = unit(direction)?;
        let (face, u, v) = face_uv(q);
        let n = self.side as u32;
        let bin = |x: f64| (((x + 1.) * 0.5 * n as f64).floor() as u32).min(n - 1);
        Some(self.pack(face, bin(u), bin(v)))
    }
    pub fn cell_coords(self, id: ChunkId) -> Option<(u8, u16, u16)> {
        if id.0 as usize >= self.chunk_count() {
            return None;
        }
        let n = self.side as u32;
        Some((
            (id.0 / (n * n)) as u8,
            (id.0 % n) as u16,
            ((id.0 / n) % n) as u16,
        ))
    }
    fn pack(self, face: u8, u: u32, v: u32) -> ChunkId {
        let n = self.side as u32;
        ChunkId(face as u32 * n * n + v * n + u)
    }
    pub fn center(self, id: ChunkId) -> Option<DVec3> {
        let (face, u, v) = self.cell_coords(id)?;
        let n = self.side as f64;
        Some(face_dir(
            face,
            2. * (u as f64 + 0.5) / n - 1.,
            2. * (v as f64 + 0.5) / n - 1.,
        ))
    }
    /// Exact shared rational cube coordinates, independent of mesh LOD.
    /// Two adjacent cells or coarser/finer levels sample identical common
    /// vertices (including all cube seams), with only f64 normalization.
    pub fn vertex_direction(self, id: ChunkId, x: u16, y: u16, segments: u16) -> Option<DVec3> {
        if segments == 0 || segments > 128 || x > segments || y > segments {
            return None;
        }
        let (face, u, v) = self.cell_coords(id)?;
        let sub = segments as i64;
        let denom = self.side as i64 * sub;
        let coord =
            |bin: u16, p: u16| (2 * (bin as i64 * sub + p as i64) - denom) as f64 / denom as f64;
        Some(face_dir(face, coord(u, x), coord(v, y)))
    }
    pub fn edge_vertex(
        self,
        id: ChunkId,
        edge: ChunkEdge,
        index: u16,
        segments: u16,
    ) -> Option<DVec3> {
        let (x, y) = match edge {
            ChunkEdge::UMin => (0, index),
            ChunkEdge::UMax => (segments, index),
            ChunkEdge::VMin => (index, 0),
            ChunkEdge::VMax => (index, segments),
        };
        self.vertex_direction(id, x, y, segments)
    }
    pub fn bounds(self, id: ChunkId) -> Option<ChunkBounds> {
        let center = self.center(id)?;
        let corners = [
            self.vertex_direction(id, 0, 0, 1)?,
            self.vertex_direction(id, 1, 0, 1)?,
            self.vertex_direction(id, 1, 1, 1)?,
            self.vertex_direction(id, 0, 1, 1)?,
        ];
        Some(ChunkBounds {
            center,
            corners,
            cap_radius_rad: corners
                .iter()
                .map(|&q| arc_angle(center, q))
                .fold(0., f64::max),
        })
    }
    /// Reciprocal four-neighbour topology. Seam crossing uses an infinitesimal
    /// outward step from *edge midpoint*, not a full cell beyond a face (the
    /// latter compresses the other coordinate and can create nonreciprocity).
    pub fn neighbor(self, id: ChunkId, edge: ChunkEdge) -> Option<ChunkId> {
        let (face, u, v) = self.cell_coords(id)?;
        let n = self.side as u32;
        match edge {
            ChunkEdge::UMin if u > 0 => return Some(self.pack(face, u as u32 - 1, v as u32)),
            ChunkEdge::UMax if (u as u32) + 1 < n => {
                return Some(self.pack(face, u as u32 + 1, v as u32));
            }
            ChunkEdge::VMin if v > 0 => return Some(self.pack(face, u as u32, v as u32 - 1)),
            ChunkEdge::VMax if (v as u32) + 1 < n => {
                return Some(self.pack(face, u as u32, v as u32 + 1));
            }
            _ => {}
        }
        let mut a = 2. * (u as f64 + 0.5) / n as f64 - 1.;
        let mut b = 2. * (v as f64 + 0.5) / n as f64 - 1.;
        let eps = 0.0001 / n as f64;
        match edge {
            ChunkEdge::UMin => a = -1. - eps,
            ChunkEdge::UMax => a = 1. + eps,
            ChunkEdge::VMin => b = -1. - eps,
            ChunkEdge::VMax => b = 1. + eps,
        }
        self.cell_for(face_dir(face, a, b))
    }
    pub fn neighbors(self, id: ChunkId) -> Option<[ChunkId; 4]> {
        Some([
            self.neighbor(id, ChunkEdge::UMin)?,
            self.neighbor(id, ChunkEdge::UMax)?,
            self.neighbor(id, ChunkEdge::VMin)?,
            self.neighbor(id, ChunkEdge::VMax)?,
        ])
    }
    pub fn reciprocal_edge(self, from: ChunkId, to: ChunkId) -> Option<ChunkEdge> {
        ChunkEdge::ALL
            .into_iter()
            .find(|&edge| self.neighbor(to, edge) == Some(from))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChunkLod {
    Near,
    Mid,
    Far,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamingSettings {
    /// Match E244 ForestLayoutSettings::graph_face_side for this world.
    pub graph_face_side: u16,
    /// Ground-projected arc distance to conservative chunk bounds, in metres.
    pub near_m: f64,
    pub mid_m: f64,
    pub far_m: f64,
    pub lod_hysteresis_m: f64,
    pub retain_hysteresis_m: f64,
    pub near_segments: u16,
    pub mid_segments: u16,
    pub far_segments: u16,
    pub max_observers: u8,
    pub max_resident_chunks: usize,
    pub max_query_chunks: usize,
    pub max_loads_per_update: usize,
    pub max_lod_updates_per_update: usize,
}
impl Default for StreamingSettings {
    fn default() -> Self {
        // Provisional local visual profile for R=2000m, to be frozen/loaded
        // through the production profile in E250/E256. Not gameplay values.
        Self {
            graph_face_side: 56,
            near_m: 90.,
            mid_m: 185.,
            far_m: 330.,
            lod_hysteresis_m: 14.,
            retain_hysteresis_m: 48.,
            near_segments: 32,
            mid_segments: 16,
            far_segments: 8,
            max_observers: 2,
            max_resident_chunks: 240,
            max_query_chunks: 1200,
            max_loads_per_update: 12,
            max_lod_updates_per_update: 16,
        }
    }
}
impl StreamingSettings {
    pub fn segments(self, lod: ChunkLod) -> u16 {
        match lod {
            ChunkLod::Near => self.near_segments,
            ChunkLod::Mid => self.mid_segments,
            ChunkLod::Far => self.far_segments,
        }
    }
    pub fn validate(self, radius_m: f64) -> Result<(), &'static str> {
        let grid = ChunkGrid::new(self.graph_face_side)?;
        if !radius_m.is_finite() || radius_m <= 0. {
            return Err("streaming radius_m");
        }
        for (name, v) in [
            ("near_m", self.near_m),
            ("mid_m", self.mid_m),
            ("far_m", self.far_m),
            ("lod_hysteresis_m", self.lod_hysteresis_m),
            ("retain_hysteresis_m", self.retain_hysteresis_m),
        ] {
            if !v.is_finite() || v < 0. {
                return Err(name);
            }
        }
        // Local caps only. Even two antipodal views cannot request the full world.
        if self.near_m <= 0.
            || self.mid_m <= self.near_m
            || self.far_m <= self.mid_m
            || self.lod_hysteresis_m >= self.mid_m - self.near_m
            || self.lod_hysteresis_m >= self.far_m - self.mid_m
            || (self.far_m + self.retain_hysteresis_m) / radius_m > 0.85
        {
            return Err("incompatible local distance/hysteresis profile");
        }
        if self.near_segments > 128
            || self.far_segments < 2
            || !self.near_segments.is_power_of_two()
            || self.near_segments as u32 != 2 * self.mid_segments as u32
            || self.mid_segments as u32 != 2 * self.far_segments as u32
        {
            return Err("streaming LOD segments must be adjacent powers of two");
        }
        let views = self.max_observers as usize;
        if !(1..=4).contains(&views)
            || self.max_resident_chunks < views
            || self.max_resident_chunks > grid.chunk_count() / 3
            || self.max_query_chunks < self.max_resident_chunks
            || self.max_query_chunks >= grid.chunk_count()
            || self.max_loads_per_update < views
            || self.max_loads_per_update > self.max_resident_chunks
            || self.max_lod_updates_per_update < views
            || self.max_lod_updates_per_update > self.max_resident_chunks
        {
            return Err("streaming observer/residency/query/work budgets");
        }
        Ok(())
    }
}

/// Each reservation has a generation token. An overdue asynchronous mesh/GLB
/// result from an earlier visit or previous LOD must not be installed after an
/// unload/revisit. Logical ChunkId remains exactly unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkTicket {
    pub chunk: ChunkId,
    /// Native world/session epoch, not the persistent chunk identity.
    pub stream_epoch: u64,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResidentChunk {
    pub ticket: ChunkTicket,
    pub lod: ChunkLod,
}
impl ResidentChunk {
    pub fn id(self) -> ChunkId {
        self.ticket.chunk
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodChange {
    pub old: ResidentChunk,
    pub replacement: ResidentChunk,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamDelta {
    /// Retire these reservations/assets before admitting replacements.
    pub unload: Vec<ResidentChunk>,
    pub load: Vec<ResidentChunk>,
    pub change_lod: Vec<LodChange>,
    pub target_chunks: usize,
    /// Number of candidate cells actually inspected in this update. An
    /// exact settled-query reuse performs no additional candidate visits.
    pub inspected_chunks: usize,
    pub query_limit_hit: bool,
    /// The local geometric cap could require more chunks than allowed.
    pub coverage_limited: bool,
    pub pending_loads: usize,
    pub pending_lod_changes: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundaryStitch {
    pub neighbor: ChunkId,
    pub reciprocal_edge: ChunkEdge,
    pub reverse_neighbor_indices: bool,
    pub own_segments: u16,
    pub neighbor_segments: u16,
    /// Fine mesh must collapse/interpolate to this shared edge resolution.
    /// During throttled changes, ratio can temporarily be 4:1; no new
    /// authoritative terrain state is needed. Actual mesh stitching is renderer work.
    pub common_segments: u16,
}

/// Only a full, mutation-free logical selection may seed this cache.
/// Resident IDs/LODs affect hysteresis and tie-breaking, so even the final
/// newly admitted batch must run through the normal selection once more.
struct SettledObserverQuery {
    directions: [DVec3; 4],
    len: usize,
    target_chunks: usize,
    query_limit_hit: bool,
    coverage_limited: bool,
}
impl SettledObserverQuery {
    fn matches(&self, dirs: &[DVec3]) -> bool {
        self.len == dirs.len() && self.directions[..self.len].iter().zip(dirs)
            .all(|(a,b)| a.to_array().map(f64::to_bits)==b.to_array().map(f64::to_bits))
    }
    fn reuse(&self) -> StreamDelta {
        StreamDelta {
            target_chunks: self.target_chunks,
            query_limit_hit: self.query_limit_hit,
            coverage_limited: self.coverage_limited,
            // No cells were inspected in this update. Do not copy the
            // original scan's count into the runtime workload statistic.
            ..Default::default()
        }
    }
}

pub struct StreamingState {
    radius_m: f64,
    settings: StreamingSettings,
    stream_epoch: u64,
    grid: ChunkGrid,
    residents: BTreeMap<ChunkId, ResidentChunk>,
    next_generation: u64,
    settled_query: Option<SettledObserverQuery>,
}
impl StreamingState {
    /// Standalone preview instance. A native adapter that replaces a world
    /// should call for_world with a new session epoch to reject old-job results.
    pub fn new(radius_m: f64, settings: StreamingSettings) -> Result<Self, &'static str> {
        Self::for_world(0, radius_m, settings)
    }
    pub fn for_world(
        stream_epoch: u64,
        radius_m: f64,
        settings: StreamingSettings,
    ) -> Result<Self, &'static str> {
        settings.validate(radius_m)?;
        Ok(Self {
            radius_m,
            settings,
            stream_epoch,
            grid: ChunkGrid::new(settings.graph_face_side)?,
            residents: BTreeMap::new(),
            next_generation: 1,
            settled_query: None,
        })
    }
    pub fn grid(&self) -> ChunkGrid {
        self.grid
    }
    pub fn settings(&self) -> StreamingSettings {
        self.settings
    }
    pub fn resident_count(&self) -> usize {
        self.residents.len()
    }
    /// Regular terrain grid geometry budget, not an actual GPU measurement.
    /// The native renderer may add skirts/materials and resident flora separately.
    pub fn regular_grid_budget(&self) -> (usize, usize) {
        self.residents().fold((0, 0), |(vertices, triangles), r| {
            let n = self.settings.segments(r.lod) as usize;
            (vertices + (n + 1) * (n + 1), triangles + 2 * n * n)
        })
    }
    pub fn resident(&self, id: ChunkId) -> Option<ResidentChunk> {
        self.residents.get(&id).copied()
    }
    pub fn residents(&self) -> impl Iterator<Item = ResidentChunk> + '_ {
        self.residents.values().copied()
    }
    pub fn accepts(&self, ticket: ChunkTicket) -> bool {
        self.resident(ticket.chunk)
            .is_some_and(|r| r.ticket == ticket)
    }
    fn reserve(&mut self, chunk: ChunkId, lod: ChunkLod) -> ResidentChunk {
        let r = ResidentChunk {
            ticket: ChunkTicket {
                chunk,
                stream_epoch: self.stream_epoch,
                generation: self.next_generation,
            },
            lod,
        };
        self.next_generation += 1;
        r
    }
    pub fn edge_stitch(&self, id: ChunkId, edge: ChunkEdge) -> Option<BoundaryStitch> {
        let own = self.resident(id)?;
        let neighbor = self.grid.neighbor(id, edge)?;
        let other = self.resident(neighbor)?;
        let own_segments = self.settings.segments(own.lod);
        let neighbor_segments = self.settings.segments(other.lod);
        let reciprocal_edge = self.grid.reciprocal_edge(id, neighbor)?;
        let a = self.grid.edge_vertex(id, edge, 0, 1)?;
        let b = self.grid.edge_vertex(neighbor, reciprocal_edge, 0, 1)?;
        Some(BoundaryStitch {
            neighbor,
            reciprocal_edge,
            reverse_neighbor_indices: a.distance_squared(b) > 1e-22,
            own_segments,
            neighbor_segments,
            common_segments: own_segments.min(neighbor_segments),
        })
    }

    /// Advance logical reservations by a bounded amount. Camera positions are
    /// radial directions (arbitrary nonzero lengths), not camera-relative world
    /// coordinates. Two separated views are independent local caps. An empty
    /// slice intentionally deactivates all reservations. Invalid input is atomic.
    pub fn update(&mut self, observer_directions: &[DVec3]) -> Result<StreamDelta, &'static str> {
        if observer_directions.len() > self.settings.max_observers as usize {
            return Err("too many stream observers");
        }
        // max_observers is validated in 1..=4. Keep even the common
        // repeated-view normalization/dedup path on the stack.
        let mut storage=[DVec3::ZERO;4];
        let observers=&mut storage[..observer_directions.len()];
        for (slot,&d) in observers.iter_mut().zip(observer_directions) {
            *slot=unit(d).ok_or("invalid observer direction")?;
        }
        observers.sort_by(|a, b| {
            self.grid
                .cell_for(*a)
                .cmp(&self.grid.cell_for(*b))
                .then_with(|| a.x.total_cmp(&b.x))
                .then_with(|| a.y.total_cmp(&b.y))
                .then_with(|| a.z.total_cmp(&b.z))
        });
        let mut unique=0;
        for i in 0..observers.len(){
            let direction=observers[i];
            if unique==0||observers[unique-1]!=direction{
                observers[unique]=direction;
                unique+=1;
            }
        }
        let observers=&observers[..unique];
        let budget = self
            .settings
            .max_loads_per_update
            .checked_add(self.settings.max_lod_updates_per_update)
            .ok_or("stream generation budget overflow")?;
        if self.next_generation.checked_add(budget as u64).is_none() {
            return Err("stream generation exhausted");
        }

        // Preserve invalid-input atomicity and generation validation above.
        // Observer movement (including tiny changes), different view count,
        // or any unsettled reservation frontier always recomputes.
        if let Some(settled)=self.settled_query.as_ref().filter(|s|s.matches(observers)){
            return Ok(settled.reuse());
        }
        self.settled_query=None;
        let (mut wanted, inspected, query_limit_hit, pinned) = self.candidates(observers);
        // Keep both origins immediately admitted, then all desired active cap
        // chunks by exact priority; voluntarily retained hysteresis shells last.
        wanted.sort_by(|a, b| {
            let priority = |c: &Candidate| {
                let ring = if c.lower <= self.settings.near_m {
                    0
                } else if c.lower <= self.settings.mid_m {
                    1
                } else if c.lower <= self.settings.far_m {
                    2
                } else {
                    3
                };
                (!pinned.contains(&c.id), ring)
            };
            // In a saturated ring, give the existing reservation a small
            // distance advantage. Prevent camera jitter at the clipped cap
            // boundary from thrashing, never at the expense of a nearer ring.
            let adjusted = |c: &Candidate| {
                c.lower
                    - if self.residents.contains_key(&c.id) {
                        self.settings.retain_hysteresis_m * 0.25
                    } else {
                        0.
                    }
            };
            priority(a)
                .cmp(&priority(b))
                .then_with(|| adjusted(a).total_cmp(&adjusted(b)))
                .then_with(|| a.center_distance.total_cmp(&b.center_distance))
                .then_with(|| a.id.cmp(&b.id))
        });
        let active_count = wanted
            .iter()
            .filter(|c| c.lower <= self.settings.far_m)
            .count();
        let mut delta = StreamDelta {
            inspected_chunks: inspected,
            query_limit_hit,
            coverage_limited: query_limit_hit || active_count > self.settings.max_resident_chunks,
            ..Default::default()
        };
        wanted.truncate(self.settings.max_resident_chunks);
        let mut target: BTreeMap<ChunkId, ChunkLod> =
            wanted.iter().map(|c| (c.id, self.target_lod(*c))).collect();
        // Adjacent settled LODs differ by at most one level. A corner does not
        // need a separate transition because the vertex contract is identical.
        let near: Vec<ChunkId> = target
            .iter()
            .filter_map(|(&id, &l)| (l == ChunkLod::Near).then_some(id))
            .collect();
        for id in near {
            for n in self.grid.neighbors(id).unwrap() {
                if let Some(lod) = target.get_mut(&n) {
                    if *lod == ChunkLod::Far {
                        *lod = ChunkLod::Mid;
                    }
                }
            }
        }
        delta.target_chunks = target.len();
        let retired: Vec<ChunkId> = self
            .residents
            .keys()
            .copied()
            .filter(|id| !target.contains_key(id))
            .collect();
        for id in retired {
            delta.unload.push(self.residents.remove(&id).unwrap());
        }
        // Work lists use identical camera-priority order. Resident capacity is
        // never breached even during a teleport; stale results have invalid tokens.
        for c in &wanted {
            let lod = target[&c.id];
            if let Some(existing) = self.resident(c.id) {
                if existing.lod != lod {
                    if delta.change_lod.len() < self.settings.max_lod_updates_per_update {
                        let replacement = self.reserve(c.id, lod);
                        self.residents.insert(c.id, replacement);
                        delta.change_lod.push(LodChange {
                            old: existing,
                            replacement,
                        });
                    } else {
                        delta.pending_lod_changes += 1;
                    }
                }
            } else if delta.load.len() < self.settings.max_loads_per_update {
                let r = self.reserve(c.id, lod);
                self.residents.insert(c.id, r);
                delta.load.push(r);
            } else {
                delta.pending_loads += 1;
            }
        }
        assert!(self.resident_count() <= self.settings.max_resident_chunks);
        if delta.load.is_empty()&&delta.unload.is_empty()&&delta.change_lod.is_empty()
            &&delta.pending_loads==0&&delta.pending_lod_changes==0{
            // The input state did not change; rerunning the same deterministic
            // query would return the same reservations, target and limitation
            // flags. Actual render queues and scene/snow proof run independently.
            let mut directions=[DVec3::ZERO;4];
            directions[..observers.len()].copy_from_slice(observers);
            self.settled_query=Some(SettledObserverQuery{
                directions,len:observers.len(),target_chunks:delta.target_chunks,
                query_limit_hit:delta.query_limit_hit,coverage_limited:delta.coverage_limited,
            });
        }
        Ok(delta)
    }

    fn target_lod(&self, c: Candidate) -> ChunkLod {
        let s = self.settings;
        let raw = if c.lower <= s.near_m {
            ChunkLod::Near
        } else if c.lower <= s.mid_m {
            ChunkLod::Mid
        } else {
            ChunkLod::Far
        };
        if let Some(old) = self.resident(c.id) {
            match old.lod {
                ChunkLod::Near if c.lower <= s.near_m + s.lod_hysteresis_m => {
                    return ChunkLod::Near;
                }
                ChunkLod::Mid
                    if raw == ChunkLod::Far && c.lower <= s.mid_m + s.lod_hysteresis_m =>
                {
                    return ChunkLod::Mid;
                }
                _ => {}
            }
        }
        raw
    }

    fn candidates(&self, observers: &[DVec3]) -> (Vec<Candidate>, usize, bool, BTreeSet<ChunkId>) {
        let mut wanted = Vec::new();
        let mut discovered = BTreeSet::new();
        let mut heap = BinaryHeap::new();
        let mut pinned = BTreeSet::new();
        let mut query_limit_hit = false;
        for &q in observers {
            pinned.insert(self.grid.cell_for(q).unwrap());
        }
        for &id in &pinned {
            discovered.insert(id);
            heap.push(self.candidate(id, observers));
        }
        let outer = self.settings.far_m + self.settings.retain_hysteresis_m;
        // Best-first from containing cells, never global enumeration. The
        // conservative cap intersection region is connected by shared edges;
        // inspect the collar as well to retain previously loaded chunks.
        while let Some(c) = heap.pop() {
            if c.lower > outer {
                break;
            }
            if c.lower <= self.settings.far_m || self.residents.contains_key(&c.id) {
                wanted.push(c);
            }
            for n in self.grid.neighbors(c.id).unwrap() {
                if discovered.contains(&n) {
                    continue;
                }
                if discovered.len() >= self.settings.max_query_chunks {
                    query_limit_hit = true;
                    continue;
                }
                discovered.insert(n);
                heap.push(self.candidate(n, observers));
            }
        }
        (wanted, discovered.len(), query_limit_hit, pinned)
    }
    fn candidate(&self, id: ChunkId, observers: &[DVec3]) -> Candidate {
        let bounds = self.grid.bounds(id).unwrap();
        let center_distance = observers
            .iter()
            .map(|&q| arc_angle(bounds.center, q) * self.radius_m)
            .fold(f64::INFINITY, f64::min);
        Candidate {
            id,
            center_distance,
            lower: (center_distance - bounds.cap_radius_rad * self.radius_m).max(0.),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Candidate {
    id: ChunkId,
    lower: f64,
    center_distance: f64,
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .lower
            .total_cmp(&self.lower)
            .then_with(|| other.center_distance.total_cmp(&self.center_distance))
            .then_with(|| other.id.cmp(&self.id))
    }
}
fn unit(q: DVec3) -> Option<DVec3> {
    if !q.is_finite() {
        return None;
    }
    let largest = q.abs().max_element();
    if largest <= 0. {
        return None;
    }
    Some((q / largest).normalize())
}
fn arc_angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}
fn face_dir(face: u8, u: f64, v: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1., u, v),
        1 => DVec3::new(-1., u, v),
        2 => DVec3::new(u, 1., v),
        3 => DVec3::new(u, -1., v),
        4 => DVec3::new(u, v, 1.),
        _ => DVec3::new(u, v, -1.),
    }
    .normalize()
}
fn face_uv(q: DVec3) -> (u8, f64, f64) {
    let a = q.abs();
    if a.x >= a.y && a.x >= a.z {
        (if q.x >= 0. { 0 } else { 1 }, q.y / a.x, q.z / a.x)
    } else if a.y >= a.z {
        (if q.y >= 0. { 2 } else { 3 }, q.x / a.y, q.z / a.y)
    } else {
        (if q.z >= 0. { 4 } else { 5 }, q.x / a.z, q.y / a.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settled(state: &mut StreamingState, dirs: &[DVec3]) -> StreamDelta {
        for _ in 0..128 {
            let d = state.update(dirs).unwrap();
            assert!(d.inspected_chunks <= state.settings().max_query_chunks);
            assert!(state.resident_count() <= state.settings().max_resident_chunks);
            assert!(d.load.len() <= state.settings().max_loads_per_update);
            assert!(d.change_lod.len() <= state.settings().max_lod_updates_per_update);
            if d.pending_loads == 0 && d.pending_lod_changes == 0 {
                return d;
            }
        }
        panic!("residency did not settle within budget");
    }
    #[test]
    fn exact_settled_observers_skip_query_but_keep_coverage_and_generations(){
        let mut state=StreamingState::new(2000.,StreamingSettings::default()).unwrap();
        let dirs=[DVec3::X,DVec3::Y];
        let mut baseline=None;
        for _ in 0..128{
            let d=state.update(&dirs).unwrap();
            assert!(d.inspected_chunks>0);
            if state.settled_query.is_some(){baseline=Some(d);break;}
        }
        let baseline=baseline.expect("settled logical frontier");
        assert!(baseline.load.is_empty()&&baseline.unload.is_empty()&&baseline.change_lod.is_empty());
        let generation=state.next_generation;
        let residents=state.residents().collect::<Vec<_>>();
        let reuse=state.update(&[dirs[1],dirs[0]]).unwrap();
        assert_eq!(reuse.inspected_chunks,0);
        assert_eq!(reuse,StreamDelta{inspected_chunks:0,..baseline});
        assert_eq!(state.next_generation,generation);
        assert_eq!(state.residents().collect::<Vec<_>>(),residents);
        assert!(state.update(&[DVec3::ZERO]).is_err());
        assert_eq!(state.update(&dirs).unwrap().inspected_chunks,0);
        // Even a minute real change must never reuse the previous cap.
        let moved=[DVec3::new(1.,1e-8,0.),dirs[1]];
        assert!(state.update(&moved).unwrap().inspected_chunks>0);
        assert!(state.update(&[-DVec3::X]).unwrap().inspected_chunks>0);
        assert!(state.settled_query.is_none()); // retire/admit/LOD changes
        while state.resident_count()!=0{let _=state.update(&[]).unwrap();}
        assert!(state.update(&[]).unwrap().unload.is_empty());
        assert_eq!(state.update(&[]).unwrap().target_chunks,0);
    }
    #[test]
    fn stable_cache_does_not_bypass_checked_ticket_budget(){
        let mut state=StreamingState::new(2000.,StreamingSettings::default()).unwrap();
        state.update(&[]).unwrap();
        assert!(state.settled_query.is_some());
        state.next_generation=u64::MAX;
        assert!(state.update(&[]).is_err());
    }
    #[test]
    fn exact_face_cell_keys_match_layout_contract() {
        let g = ChunkGrid::new(56).unwrap();
        let n = 56u32;
        // Same layout.rs face encoding: face*n*n + v*n + u; dominant axis
        // ties X, then Y, then Z. Poles do not need a wrap special case.
        for (face, q) in [
            (0, DVec3::X),
            (1, -DVec3::X),
            (2, DVec3::Y),
            (3, -DVec3::Y),
            (4, DVec3::Z),
            (5, -DVec3::Z),
        ] {
            let id = g.cell_for(q).unwrap();
            assert_eq!(id, ChunkId(face * n * n + 28 * n + 28));
            assert_eq!(g.cell_for(q * 2.7e150), Some(id));
        }
        assert_eq!(
            g.cell_coords(g.cell_for(DVec3::new(1., 1., 1.)).unwrap()),
            Some((0, 55, 55))
        );
        assert_eq!(
            g.cell_coords(g.cell_for(DVec3::new(0., -1., 1.)).unwrap()),
            Some((3, 28, 55))
        );
        for i in 0..g.chunk_count() {
            assert_eq!(
                g.cell_for(g.center(ChunkId(i as u32)).unwrap()),
                Some(ChunkId(i as u32))
            );
        }
        assert!(g.cell_for(DVec3::ZERO).is_none());
        assert!(g.cell_for(DVec3::splat(f64::NAN)).is_none());
    }
    #[test]
    fn reciprocal_edges_and_exact_mixed_lod_samples_across_all_cube_seams() {
        let g = ChunkGrid::new(56).unwrap();
        let mut seams = 0;
        for raw in 0..g.chunk_count() {
            let id = ChunkId(raw as u32);
            let f = g.cell_coords(id).unwrap().0;
            let ns = g.neighbors(id).unwrap();
            assert_eq!(ns.iter().copied().collect::<BTreeSet<_>>().len(), 4);
            for edge in ChunkEdge::ALL {
                let to = g.neighbor(id, edge).unwrap();
                let reciprocal = g
                    .reciprocal_edge(id, to)
                    .expect("nonreciprocal cube neighbour");
                if f == g.cell_coords(to).unwrap().0 {
                    continue;
                }
                seams += 1;
                // Coarse edge samples are identical subset of the fine 32
                // segments, independent of edge index orientation.
                let a0 = g.edge_vertex(id, edge, 0, 8).unwrap();
                let b0 = g.edge_vertex(to, reciprocal, 0, 32).unwrap();
                let reverse = a0.distance_squared(b0) > 1e-22;
                for i in 0..=8 {
                    let a = g.edge_vertex(id, edge, i, 8).unwrap();
                    let j = if reverse { 32 - i * 4 } else { i * 4 };
                    let b = g.edge_vertex(to, reciprocal, j, 32).unwrap();
                    assert!(
                        a.distance_squared(b) < 1e-28,
                        "chunk seam crack {id:?} {to:?} {i}"
                    );
                }
            }
        }
        assert_eq!(seams, 6 * 4 * 56);
        println!(
            "STREAM_SEAM reciprocal_directed_edges={} mixed_lod_seam_edges={seams}",
            g.chunk_count() * 4
        );
    }
    #[test]
    fn interior_cap_coverage_and_no_global_residency() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        let q = DVec3::new(0.7, -0.3, 1.).normalize();
        let first = settled(&mut s, &[q]);
        let id = s.grid().cell_for(q).unwrap();
        assert_eq!(s.resident(id).unwrap().lod, ChunkLod::Near);
        assert!(s.resident_count() < s.grid().chunk_count() / 10);
        assert!(!first.query_limit_hit);
        // Independently enumerate coarse geometry here only, as an oracle.
        // Production update visits just its small cap. Any omitted in-cap
        // reservation must be explicitly reported as coverage-limited.
        let mut wanted = 0;
        for raw in 0..s.grid().chunk_count() {
            let id = ChunkId(raw as u32);
            let lower = s.grid().bounds(id).unwrap().lower_distance_m(q, 2000.);
            if lower <= s.settings().far_m {
                wanted += 1;
                if !first.coverage_limited {
                    assert!(s.resident(id).is_some());
                }
            }
        }
        assert_eq!(
            first.coverage_limited,
            wanted > s.settings().max_resident_chunks
        );
        for r in s.residents() {
            for edge in ChunkEdge::ALL {
                if let Some(stitch) = s.edge_stitch(r.id(), edge) {
                    assert!(
                        stitch.own_segments.max(stitch.neighbor_segments)
                            <= 2 * stitch.common_segments
                    );
                }
            }
        }
        let stable = s.update(&[q]).unwrap();
        assert!(stable.load.is_empty() && stable.unload.is_empty() && stable.change_lod.is_empty());
        println!(
            "STREAM_CAP wanted={wanted} resident={} query={} limited={}",
            s.resident_count(),
            stable.inspected_chunks,
            stable.coverage_limited
        );
    }
    #[test]
    fn traversal_seams_poles_and_revisit_invalidate_stale_loads() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        let start = DVec3::X;
        let first = s.update(&[start]).unwrap();
        let start_id = s.grid().cell_for(start).unwrap();
        let stale = s.resident(start_id).unwrap().ticket;
        assert!(first.load.iter().any(|r| r.id() == start_id));
        let mut max_resident = 0;
        let mut max_query = 0;
        let mut loads = 0;
        let mut unloads = 0;
        let mut faces = BTreeSet::new();
        // Two full great circles: equator and orthogonal pole crossing.
        for phase in 0..2 {
            for i in 0..96 {
                let a = i as f64 / 96. * std::f64::consts::TAU;
                let q = if phase == 0 {
                    DVec3::new(a.cos(), 0., a.sin())
                } else {
                    DVec3::new(a.cos(), a.sin(), 0.)
                };
                let id = s.grid().cell_for(q).unwrap();
                faces.insert(s.grid().cell_coords(id).unwrap().0);
                let d = s.update(&[q]).unwrap();
                assert!(d.load.len() <= s.settings().max_loads_per_update);
                assert!(d.change_lod.len() <= s.settings().max_lod_updates_per_update);
                assert!(s.resident_count() <= s.settings().max_resident_chunks);
                assert!(d.inspected_chunks <= s.settings().max_query_chunks);
                assert_eq!(s.resident(id).unwrap().lod, ChunkLod::Near);
                max_resident = max_resident.max(s.resident_count());
                max_query = max_query.max(d.inspected_chunks);
                loads += d.load.len();
                unloads += d.unload.len();
                for r in d.unload {
                    assert!(!s.accepts(r.ticket));
                }
            }
        }
        assert_eq!(faces.len(), 6);
        s.update(&[-start]).unwrap();
        assert!(!s.accepts(stale));
        s.update(&[start]).unwrap();
        let fresh = s.resident(start_id).unwrap().ticket;
        assert_ne!(stale.generation, fresh.generation);
        assert!(s.accepts(fresh));
        assert!(!s.accepts(stale));
        println!(
            "STREAM_TRAVERSE steps=192 faces={} max_resident={max_resident} max_query={max_query} loads={loads} unloads={unloads}",
            faces.len()
        );
    }
    #[test]
    fn lod_hysteresis_near_boundary_no_thrash() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        let id = s.grid().cell_for(DVec3::X).unwrap();
        let bounds = s.grid().bounds(id).unwrap();
        let center = bounds.center;
        let tangent = (DVec3::Y - center * center.dot(DVec3::Y)).normalize();
        let make = |distance: f64| {
            let theta = bounds.cap_radius_rad + distance / 2000.;
            center * theta.cos() + tangent * theta.sin()
        };
        let near = s.settings().near_m;
        let hyst = s.settings().lod_hysteresis_m;
        settled(&mut s, &[make(near - 1.)]);
        assert_eq!(s.resident(id).unwrap().lod, ChunkLod::Near);
        let token = s.resident(id).unwrap().ticket;
        for d in [near + 0.5, near - 0.8, near + 1.2, near + 3.0] {
            settled(&mut s, &[make(d)]);
            assert_eq!(s.resident(id).unwrap().lod, ChunkLod::Near);
            assert_eq!(s.resident(id).unwrap().ticket, token);
        }
        settled(&mut s, &[make(near + hyst + 3.)]);
        assert_eq!(s.resident(id).unwrap().lod, ChunkLod::Mid);
        assert!(!s.accepts(token));
    }
    #[test]
    fn slow_walk_across_seam_keeps_near_terrain_reserved() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        let make = |i: usize| {
            let a = std::f64::consts::FRAC_PI_4 - 0.13 + i as f64 * 0.001;
            DVec3::new(a.cos(), 0., a.sin())
        };
        settled(&mut s, &[make(0)]);
        let mut loads = 0;
        let mut max_count = 0;
        let mut max_vertices = 0;
        let mut faces = BTreeSet::new();
        for i in 1..=260 {
            let q = make(i);
            let d = s.update(&[q]).unwrap();
            loads += d.load.len();
            let id = s.grid().cell_for(q).unwrap();
            faces.insert(s.grid().cell_coords(id).unwrap().0);
            let (candidates, _, _, _) = s.candidates(&[q]);
            // Near terrain from the independent wanted cap never falls behind
            // the 2m/update walking movement after the initial warm-up.
            for c in candidates
                .into_iter()
                .filter(|c| c.lower <= s.settings().near_m)
            {
                assert_eq!(s.resident(c.id).map(|r| r.lod), Some(ChunkLod::Near));
            }
            max_count = max_count.max(s.resident_count());
            max_vertices = max_vertices.max(s.regular_grid_budget().0);
        }
        assert_eq!(faces.len(), 2);
        println!(
            "STREAM_WALK distance=520m steps=260 max_resident={max_count} max_regular_vertices={max_vertices} loads={loads}"
        );
    }
    #[test]
    fn far_retention_hysteresis_does_not_reload_until_inside_load_cap() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        let id = s.grid().cell_for(DVec3::X).unwrap();
        let bounds = s.grid().bounds(id).unwrap();
        let center = bounds.center;
        let tangent = (DVec3::Y - center * center.dot(DVec3::Y)).normalize();
        let make = |d: f64| {
            let theta = bounds.cap_radius_rad + d / 2000.;
            center * theta.cos() + tangent * theta.sin()
        };
        let far = s.settings().far_m;
        let hyst = s.settings().retain_hysteresis_m;
        settled(&mut s, &[make(far - 1.)]);
        let old = s.resident(id).unwrap().ticket;
        settled(&mut s, &[make(far + 3.)]);
        assert_eq!(s.resident(id).unwrap().ticket, old);
        settled(&mut s, &[make(far + hyst + 3.)]);
        assert!(s.resident(id).is_none());
        settled(&mut s, &[make(far + 3.)]);
        assert!(s.resident(id).is_none());
        settled(&mut s, &[make(far - 1.)]);
        assert_ne!(s.resident(id).unwrap().ticket, old);
    }
    #[test]
    fn two_antipodal_observers_pin_both_and_order_is_deterministic() {
        let mut settings = StreamingSettings::default();
        settings.max_resident_chunks = 48;
        settings.max_query_chunks = 96;
        settings.max_loads_per_update = 2;
        let mut a = StreamingState::new(2000., settings).unwrap();
        let mut b = StreamingState::new(2000., settings).unwrap();
        let p = DVec3::new(1., 1., 0.4).normalize();
        let d = a.update(&[p, -p]).unwrap();
        assert_eq!(d, b.update(&[-p, p]).unwrap());
        assert!(d.query_limit_hit && d.coverage_limited);
        assert_eq!(d.load.len(), 2);
        for q in [p, -p] {
            let id = a.grid().cell_for(q).unwrap();
            assert_eq!(a.resident(id).unwrap().lod, ChunkLod::Near);
        }
        settled(&mut a, &[p, -p]);
        settled(&mut b, &[-p, p]);
        assert_eq!(
            a.residents().collect::<Vec<_>>(),
            b.residents().collect::<Vec<_>>()
        );
        assert_eq!(a.resident_count(), 48);
    }
    #[test]
    fn invalid_inputs_atomic_and_empty_observers_retire_all() {
        let mut s = StreamingState::new(2000., StreamingSettings::default()).unwrap();
        s.update(&[DVec3::Y]).unwrap();
        let old = s.residents().collect::<Vec<_>>();
        assert!(s.update(&[DVec3::ZERO]).is_err());
        assert!(s.update(&[DVec3::X, DVec3::Y, DVec3::Z]).is_err());
        assert_eq!(s.residents().collect::<Vec<_>>(), old);
        let d = s.update(&[]).unwrap();
        assert_eq!(d.unload, old);
        assert_eq!(s.resident_count(), 0);
        assert!(d.unload.iter().all(|r| !s.accepts(r.ticket)));
        let mut restarted =
            StreamingState::for_world(1, 2000., StreamingSettings::default()).unwrap();
        restarted.update(&[DVec3::Y]).unwrap();
        assert!(old.iter().all(|r| !restarted.accepts(r.ticket)));
        let mut invalid = StreamingSettings::default();
        invalid.max_query_chunks = 6 * 56 * 56;
        assert!(StreamingState::new(2000., invalid).is_err());
        invalid = StreamingSettings::default();
        invalid.far_m = 2000.;
        assert!(StreamingState::new(2000., invalid).is_err());
    }
}
