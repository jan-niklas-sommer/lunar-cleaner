//! Read-only, progressive query over the E243 mask. The caller owns session
//! identity, discards the query on a new world/rejoin, and invalidates each
//! committed tile before presenting results. No snapshot, payment or heat.
//!
//! The six Morton trees already live in FrostSurface. Only the DFS frontier,
//! finished sector summaries and their bounded local repair blocks live here.
use crate::thaw::{
    ClearSquare, FULL_FROST, FrostCell, FrostFace, FrostSurface, FrostTileKey, FrostTileState,
};
use bevy::math::DVec3;
use std::collections::BTreeMap;
use std::f64::consts::{PI, SQRT_2};

// Index granularity and safety ceilings, not tool reach or gameplay tuning.
const BASE_SPAN: u32 = 16;
const MAX_SECTORS: usize = 8192;
const MAX_SECTOR_NODES: usize = 32_768;
const MAX_DETAILS: usize = 8;
const PIECES_PER_AXIS: u32 = 4;
const MAX_TILE_CELLS: usize = 16 * 16;
const LEAF_COST: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundDetail {
    /// An actual positive cell in one four-connected component of a mixed tile.
    pub cell: FrostCell,
    pub cells: u64,
    pub area_m2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundPatch {
    /// Aligned lower corner, stable for this physical scan scale across LOD,
    /// camera, receipts, and changes of representative cell.
    pub id: FrostTileKey,
    pub cell: FrostCell,
    /// Closest representative amongst the mixed components and analytic blocks.
    pub nearest: FrostCell,
    /// Scalar-weighted remaining work within the query, never a progress total.
    pub area_m2: f64,
    pub cells: u64,
    /// This sector has been worked. This flag cannot certify completion.
    pub partial: bool,
    span: u32,
}

impl GroundPatch {
    pub fn span_tiles(&self) -> u32 {
        self.span
    }
}

#[derive(Clone, Copy, Debug)]
struct Query {
    center: DVec3,
    focus: FrostCell,
    radius_m: f64,
    planet_m: f64,
    // Test the smaller of the requested cap and its antipodal complement.
    // A nearly π-wide geodesic must not round up to a whole sphere.
    axis: DVec3,
    chord: f64,
    sin: f64,
    cos: f64,
    complement: bool,
    whole: bool,
    compact: bool,
    resolution: u32,
    edge: u32,
    span: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inclusion {
    Outside,
    Boundary,
    Inside,
}

/// Bounded, conservative filter for dirty tile notices in a detail view.
/// No second mask, sector tree or work queue is created by a lens.
#[derive(Clone, Copy, Debug)]
pub(super) struct Window(Query);
impl Window {
    pub fn new(surface: &FrostSurface, center: DVec3, radius_m: f64) -> Result<Self, String> {
        Ok(Self(Query::new(surface, center, radius_m)?))
    }
    pub fn intersects(self, key: FrostTileKey) -> bool {
        let n = self.0.resolution / self.0.edge;
        key.x < n
            && key.y < n
            && self.0.inclusion(ClearSquare {
                face: key.face,
                x: key.x,
                y: key.y,
                span: 1,
            }) != Inclusion::Outside
    }
}
impl Query {
    fn new(surface: &FrostSurface, center: DVec3, radius_m: f64) -> Result<Self, String> {
        let center = center
            .try_normalize()
            .filter(|d| d.is_finite())
            .ok_or("invalid ground scan direction")?;
        let planet_m = surface.radius_m();
        let whole = radius_m == PI * planet_m;
        if !radius_m.is_finite() || radius_m <= 0. || radius_m > PI * planet_m {
            return Err("invalid ground scan radius".into());
        }
        let resolution = surface.face_resolution();
        let edge = surface.tile_edge();
        if edge * edge > MAX_TILE_CELLS as u32 {
            return Err("unsupported E243 leaf size".into());
        }
        // Never subdivide a whole planet into billions of display sectors.
        // This power-of-two grid depends only on query scale and frozen world.
        let side = resolution / edge;
        let angular = radius_m / planet_m;
        let complement = angular > PI * 0.5;
        let angle = if complement {
            (PI * planet_m - radius_m) / planet_m
        } else {
            angular
        };
        let (sin, cos) = angle.sin_cos();
        let radius_tiles = angular * 0.5 * f64::from(side);
        let span = ((radius_tiles / f64::from(BASE_SPAN)).ceil() as u32)
            .next_power_of_two()
            .clamp(BASE_SPAN.min(side), side);
        Ok(Self {
            center,
            focus: surface.cell_at(center).ok_or("invalid ground scan focus")?,
            radius_m,
            planet_m,
            whole,
            axis: if complement { -center } else { center },
            chord: 2. * (0.5 * angle).sin(),
            sin,
            cos,
            complement,
            compact: surface.is_compact(),
            resolution,
            edge,
            span,
        })
    }

    fn matches(self, surface: &FrostSurface) -> bool {
        surface.radius_m() == self.planet_m
            && surface.face_resolution() == self.resolution
            && surface.is_compact() == self.compact
    }

    fn sector(self, key: FrostTileKey) -> FrostTileKey {
        FrostTileKey {
            face: key.face,
            x: key.x / self.span * self.span,
            y: key.y / self.span * self.span,
        }
    }

    fn pieces(self) -> u32 {
        PIECES_PER_AXIS.min(self.span)
    }

    fn block(self, sector: FrostTileKey, index: u32) -> ClearSquare {
        let n = self.pieces();
        let span = self.span / n;
        ClearSquare {
            face: sector.face,
            x: sector.x + index % n * span,
            y: sector.y + index / n * span,
            span,
        }
    }

    fn block_bit(self, key: FrostTileKey) -> u16 {
        let n = self.pieces();
        let span = self.span / n;
        1 << (key.y % self.span / span * n + key.x % self.span / span)
    }

    fn contains(self, point: DVec3) -> bool {
        // Chord avoids acos precision loss around the tiny last breath.
        let d = point.distance_squared(self.axis);
        let limit = self.chord * self.chord;
        // Inclusive boundary: the two algebraically equivalent chord
        // expressions may round in opposite directions (notably at π/2).
        if (d - limit).abs() <= 64. * f64::EPSILON * self.chord.max(f64::EPSILON) {
            return point
                .cross(self.center)
                .length()
                .atan2(point.dot(self.center))
                * self.planet_m
                <= self.radius_m;
        }
        if self.complement {
            d >= limit
        } else {
            d <= limit
        }
    }

    fn inclusion(self, square: ClearSquare) -> Inclusion {
        use Inclusion::*;
        if self.whole {
            return Inside;
        }
        // Same conservative chart bound as E243::collect_tiles. Use the
        // projected cell centres, not the unrelated ChunkGrid UV chart.
        let side = f64::from(self.resolution / self.edge);
        let half = f64::from(square.span) / side;
        let u = 2. * f64::from(square.x) / side + half - 1.;
        let v = 2. * f64::from(square.y) / side + half - 1.;
        let middle = square.face.direction(u, v);
        let d = middle.distance(self.axis);
        let h = half - 1. / f64::from(self.resolution);
        let eps = 64. * f64::EPSILON;
        let bound = SQRT_2 * h + eps;
        let (inside, outside) = if self.complement {
            (Outside, Inside)
        } else {
            (Inside, Outside)
        };
        if d > self.chord + bound {
            return outside;
        }
        if d + bound < self.chord {
            return inside;
        }
        // Convex small caps contain the whole projected square if its four
        // corners are strictly inside. This matters near three-face seams.
        let corners = [
            (u - h, v - h),
            (u + h, v - h),
            (u - h, v + h),
            (u + h, v + h),
        ]
        .map(|(x, y)| square.face.direction(x, y));
        if corners
            .iter()
            .all(|p| p.distance(self.axis) + eps < self.chord)
        {
            return inside;
        }
        // A tangent plane through the origin separates the cap from wholly
        // exterior rectangles. Projected chart points are positive linear
        // combinations of their corners, so a strict separating sign at all
        // four is sufficient. Ambiguous edge contacts always descend.
        if let Some(tangent) = self.axis.cross(middle.cross(self.axis)).try_normalize() {
            let normal = self.axis * self.sin - tangent * self.cos;
            if corners.iter().all(|p| p.dot(normal) < -eps) {
                return outside;
            }
        }
        Boundary
    }

    fn pristine(self, surface: &FrostSurface, square: ClearSquare) -> bool {
        // The historical sparse encoding has one range query per x column.
        // Cap that cost too. On compact worlds this is always two tree probes.
        surface.stored_tiles() == 0
            || ((self.compact || square.span <= BASE_SPAN)
                && surface.nonpristine_square(square) == Some(false))
    }

    fn full(self, surface: &FrostSurface, square: ClearSquare, summary: &mut Summary) {
        let size = square.span * self.edge;
        let x = square.x * self.edge;
        let y = square.y * self.edge;
        let cell = match self.focus {
            c if c.face == square.face => FrostCell {
                face: c.face,
                x: c.x.clamp(x, x + size - 1),
                y: c.y.clamp(y, y + size - 1),
            },
            _ => FrostCell {
                face: square.face,
                x: x + size / 2,
                y: y + size / 2,
            },
        };
        summary.add(
            surface
                .tile_square_area_m2(square)
                .expect("aligned frost square"),
            u64::from(size).pow(2),
            cell,
            self.distance(surface, cell),
        );
    }

    fn distance(self, surface: &FrostSurface, cell: FrostCell) -> f64 {
        surface
            .cell_direction(cell)
            .expect("validated cell")
            .distance_squared(self.center)
    }
}

fn split(s: ClearSquare, stack: &mut Vec<ClearSquare>) {
    let n = s.span / 2;
    for (x, y) in [(n, n), (0, n), (n, 0), (0, 0)] {
        stack.push(ClearSquare {
            face: s.face,
            x: s.x + x,
            y: s.y + y,
            span: n,
        });
    }
}

// Summaries retain neither the scalar mask nor one record per positive cell.
// Deterministic top-k is closed under merging disjoint blocks.
#[derive(Debug, Default)]
struct Summary {
    area_m2: f64,
    cells: u64,
    nearest: Option<(FrostCell, f64)>,
    details: Vec<GroundDetail>,
    partial: bool,
}

impl Summary {
    fn add(&mut self, area: f64, cells: u64, anchor: FrostCell, distance: f64) {
        self.area_m2 += area;
        self.cells += cells;
        if self
            .nearest
            .is_none_or(|(c, d)| (distance, anchor) < (d, c))
        {
            self.nearest = Some((anchor, distance));
        }
    }

    fn detail(&mut self, detail: GroundDetail) {
        let at = self
            .details
            .partition_point(|d| (d.area_m2, d.cell) < (detail.area_m2, detail.cell));
        if at < MAX_DETAILS {
            if self.details.len() == MAX_DETAILS {
                self.details.pop();
            }
            self.details.insert(at, detail);
        }
    }

    fn combine(&mut self, part: &Self) {
        self.partial |= part.partial;
        if let Some((anchor, d)) = part.nearest {
            self.add(part.area_m2, part.cells, anchor, d);
        }
        for &detail in &part.details {
            self.detail(detail);
        }
    }

    fn finish(self, id: FrostTileKey, span: u32, blocks: Vec<Self>) -> Option<Region> {
        let cell = self
            .details
            .first()
            .map(|d| d.cell)
            .or_else(|| self.nearest.map(|(cell, _)| cell))?;
        let patch = GroundPatch {
            id,
            cell,
            nearest: self.nearest?.0,
            area_m2: self.area_m2,
            cells: self.cells,
            partial: self.partial,
            span,
        };
        Some(Region {
            patch,
            details: self.details,
            blocks,
        })
    }
}

#[derive(Debug)]
struct Region {
    patch: GroundPatch,
    details: Vec<GroundDetail>,
    // Empty for certified all-frozen sectors. Split lazily on the first edit.
    blocks: Vec<Summary>,
}

#[derive(Debug, Default)]
struct Repair {
    blocks: Vec<Summary>,
    todo: u16,
}

#[derive(Debug)]
struct Job {
    id: FrostTileKey,
    repair: Repair,
    block: u32,
    stack: Vec<ClearSquare>,
    nodes: usize,
}

impl Job {
    fn new(query: Query, id: FrostTileKey, mut repair: Repair) -> Self {
        if repair.blocks.is_empty() {
            let count = query.pieces().pow(2);
            repair.blocks = (0..count).map(|_| Summary::default()).collect();
            repair.todo = ((1u32 << count) - 1) as u16;
        }
        Self {
            id,
            repair,
            block: 0,
            stack: Vec::new(),
            nodes: 0,
        }
    }

    fn invalidate(&mut self, bit: u16) {
        if bit == (1 << self.block) {
            self.stack.clear();
        }
        self.repair.todo |= bit;
    }

    fn next(&mut self, query: Query) -> ClearSquare {
        if self.stack.is_empty() {
            self.block = self.repair.todo.trailing_zeros();
            self.repair.todo &= !(1 << self.block);
            self.repair.blocks[self.block as usize] = Summary::default();
            self.stack.push(query.block(self.id, self.block));
        }
        self.nodes += 1;
        self.stack.pop().expect("pending block")
    }

    fn finished(&self) -> bool {
        self.stack.is_empty() && self.repair.todo == 0
    }

    fn finish(self, query: Query) -> Option<Region> {
        let mut summary = Summary::default();
        for part in &self.repair.blocks {
            summary.combine(part);
        }
        summary.finish(self.id, query.span, self.repair.blocks)
    }
}

fn cell_work(surface: &FrostSurface, cell: FrostCell, amount: u8) -> Option<f64> {
    Some(surface.cell_area_m2(cell)? * f64::from(amount) / f64::from(FULL_FROST))
}

// Flood only real in-range nonzero scalars. Queue and work buffers are one
// fixed E243 leaf; even a checkerboard never allocates a dense search region.
fn components(
    query: Query,
    surface: &FrostSurface,
    key: FrostTileKey,
    mut values: [u8; MAX_TILE_CELLS],
    out: &mut Summary,
) {
    let edge = query.edge as usize;
    let mut queue = [(0usize, 0u8); MAX_TILE_CELLS];
    for start in 0..edge * edge {
        if values[start] == 0 {
            continue;
        }
        let mut area = 0.;
        let mut head = 0;
        let mut tail = 1;
        queue[0] = (start, values[start]);
        values[start] = 0;
        let mut closest = None;
        let mut thinnest = None;
        while head < tail {
            let (at, amount) = queue[head];
            head += 1;
            let x = at % edge;
            let y = at / edge;
            let cell = FrostCell {
                face: key.face,
                x: key.x * query.edge + x as u32,
                y: key.y * query.edge + y as u32,
            };
            area += cell_work(surface, cell, amount).expect("valid mixed area");
            let d = query.distance(surface, cell);
            if closest.is_none_or(|(best, dist)| (d, cell) < (dist, best)) {
                closest = Some((cell, d));
            }
            // Prefer a live thin edge to a completely untouched white cell
            // in the same component. "Nearest" keeps its independent anchor.
            let mark = (amount, d, cell);
            if thinnest.is_none_or(|old| mark < old) {
                thinnest = Some(mark);
            }
            let mut visit = |i: usize| {
                if values[i] != 0 {
                    queue[tail] = (i, values[i]);
                    values[i] = 0;
                    tail += 1;
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < edge {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - edge);
            }
            if y + 1 < edge {
                visit(at + edge);
            }
        }
        let (cell, d) = closest.expect("nonempty component");
        out.add(area, tail as u64, cell, d);
        out.detail(GroundDetail {
            cell: thinnest.expect("nonempty component").2,
            cells: tail as u64,
            area_m2: area,
        });
    }
}

#[derive(Debug, Default)]
struct Stats {
    nodes: u64,
    leaves: u64,
    cells: u64,
}

impl Query {
    /// Returns true only for the expensive up-to-256-cell path.
    fn process(self, surface: &FrostSurface, job: &mut Job, stats: &mut Stats) -> bool {
        let square = job.next(self);
        let part = &mut job.repair.blocks[job.block as usize];
        let inclusion = self.inclusion(square);
        if inclusion == Inclusion::Outside {
            return false;
        }
        if square.span > 1 {
            if self.compact && surface.compact_covers_square(square) == Some(true) {
                part.partial = true;
            } else if inclusion == Inclusion::Inside && self.pristine(surface, square) {
                self.full(surface, square, part);
            } else {
                split(square, &mut job.stack);
            }
            return false;
        }
        let key = FrostTileKey {
            face: square.face,
            x: square.x,
            y: square.y,
        };
        let state = surface.tile_state(key).expect("aligned frost tile");
        part.partial |= state.is_some();
        let mixed = match state {
            Some(FrostTileState::Clear) => return false,
            Some(FrostTileState::Mixed(bytes)) => Some(bytes),
            None if inclusion == Inclusion::Inside => {
                self.full(surface, square, part);
                return false;
            }
            None => None,
        };
        stats.leaves += 1;
        stats.cells += u64::from(self.edge * self.edge);
        let mut active = [0u8; MAX_TILE_CELLS];
        for y in 0..self.edge {
            for x in 0..self.edge {
                let i = (y * self.edge + x) as usize;
                let scalar = mixed.map_or(FULL_FROST, |v| v[i]);
                if scalar == 0 {
                    continue;
                }
                let cell = FrostCell {
                    face: key.face,
                    x: key.x * self.edge + x,
                    y: key.y * self.edge + y,
                };
                if mixed.is_some() && inclusion == Inclusion::Inside {
                    active[i] = scalar;
                    continue;
                }
                let point = surface.cell_direction(cell).expect("bounded cell");
                if inclusion == Inclusion::Boundary && !self.contains(point) {
                    continue;
                }
                if mixed.is_some() {
                    active[i] = scalar;
                } else {
                    part.add(
                        surface.cell_area_m2(cell).expect("bounded area"),
                        1,
                        cell,
                        point.distance_squared(self.center),
                    );
                }
            }
        }
        if mixed.is_some() {
            components(self, surface, key, active, part);
        }
        true
    }
}

/// A fixed geodesic cap of *cell centres*. Rebuild it on world generation,
/// discontinuous replica changes, or a requested different focus/scale.
#[derive(Debug)]
pub struct GroundScan {
    query: Query,
    roots: Vec<ClearSquare>,
    active: Option<Job>,
    ready: BTreeMap<FrostTileKey, Region>,
    dirty: BTreeMap<FrostTileKey, Repair>,
    stats: Stats,
    limited: bool,
}

impl GroundScan {
    pub fn new(surface: &FrostSurface, center: DVec3, radius_m: f64) -> Result<Self, String> {
        let query = Query::new(surface, center, radius_m)?;
        let mut roots: Vec<_> = FrostFace::ALL
            .into_iter()
            .rev()
            .map(|face| ClearSquare {
                face,
                x: 0,
                y: 0,
                span: query.resolution / query.edge,
            })
            .collect();
        // DFS enters the sector under the pulse first, even at a cube seam.
        // Finished-sector iteration still uses stable canonical key order.
        let focus = roots
            .iter()
            .position(|s| s.face == query.focus.face)
            .expect("known face");
        roots.swap(focus, FrostFace::ALL.len() - 1);
        Ok(Self {
            query,
            roots,
            active: None,
            ready: BTreeMap::new(),
            dirty: BTreeMap::new(),
            stats: Stats::default(),
            limited: false,
        })
    }

    pub fn center(&self) -> DVec3 {
        self.query.center
    }
    pub fn radius_m(&self) -> f64 {
        self.query.radius_m
    }
    pub fn span_tiles(&self) -> u32 {
        self.query.span
    }
    pub fn visited(&self) -> u64 {
        self.stats.nodes
    }
    pub fn leaf_reads(&self) -> u64 {
        self.stats.leaves
    }
    /// Scalar slots examined, including zero and out-of-cap cells in a leaf.
    pub fn cell_reads(&self) -> u64 {
        self.stats.cells
    }

    /// Safety limit on a very fragmented broad query. Narrow the area. An
    /// absent result here never certifies a clear area or a finished search.
    pub fn limited(&self) -> bool {
        self.limited
    }
    pub fn complete(&self) -> bool {
        !self.limited && self.roots.is_empty() && self.dirty.is_empty() && self.active.is_none()
    }
    /// Only complete, disjoint sectors. Invalidated sectors vanish immediately.
    pub fn patches(&self) -> impl Iterator<Item = &GroundPatch> {
        self.ready.values().map(|region| &region.patch)
    }
    /// The smallest eight mixed-tile components per sector. These are detail
    /// targets *within* its area, never additional work to sum.
    pub fn details(&self, id: FrostTileKey) -> impl Iterator<Item = &GroundDetail> {
        self.ready.get(&id).into_iter().flat_map(|r| &r.details)
    }

    /// Only a published, complete sector may acquire a new pointer target.
    pub fn point(
        &self,
        surface: &FrostSurface,
        cell: FrostCell,
    ) -> Option<(&GroundPatch, GroundDetail, u8)> {
        let (_, patch, cell, amount) = self.confirmed_pin(surface, cell)?;
        Some((patch?, cell, amount))
    }

    /// Keep a previously selected positive cell through an adjacent edit.
    /// Its own confirmed scalar is available immediately. Withhold the
    /// parent amount while any of its repair blocks still need to be read.
    pub(super) fn confirmed_pin(
        &self,
        surface: &FrostSurface,
        cell: FrostCell,
    ) -> Option<(FrostTileKey, Option<&GroundPatch>, GroundDetail, u8)> {
        if !self.query.matches(surface) || !self.query.contains(surface.cell_direction(cell)?) {
            return None;
        }
        let amount = surface.frost_cell(cell).filter(|v| *v != 0)?;
        let key = FrostTileKey {
            face: cell.face,
            x: cell.x / self.query.edge,
            y: cell.y / self.query.edge,
        };
        let id = self.query.sector(key);
        let sector = self.ready.get(&id).map(|r| &r.patch);
        if sector.is_none()
            && !self.dirty.contains_key(&id)
            && !self.active.as_ref().is_some_and(|job| job.id == id)
        {
            return None;
        }
        Some((
            id,
            sector,
            GroundDetail {
                cell,
                cells: 1,
                area_m2: cell_work(surface, cell, amount)?,
            },
            amount,
        ))
    }

    /// O(log sectors) and no scalar reads. Only committed changes are allowed;
    /// E243 is monotone, so a known clear sector cannot grow a new hit.
    pub fn invalidate(&mut self, key: FrostTileKey) -> bool {
        if !Window(self.query).intersects(key) {
            return false;
        }
        let id = self.query.sector(key);
        let bit = self.query.block_bit(key);
        if let Some(active) = self.active.as_mut().filter(|s| s.id == id) {
            active.invalidate(bit);
        } else if let Some(repair) = self.dirty.get_mut(&id) {
            repair.todo |= bit;
        } else if let Some(old) = self.ready.remove(&id) {
            self.dirty.insert(
                id,
                Repair {
                    blocks: old.blocks,
                    todo: bit,
                },
            );
        }
        true
    }

    fn discover(&mut self, surface: &FrostSurface, square: ClearSquare) {
        let inclusion = self.query.inclusion(square);
        if inclusion == Inclusion::Outside
            || (self.query.compact && surface.compact_covers_square(square) == Some(true))
        {
            return;
        }
        if square.span > self.query.span {
            split(square, &mut self.roots);
            let focus = self.query.focus;
            let x = focus.x / self.query.edge;
            let y = focus.y / self.query.edge;
            if square.face == focus.face
                && x / square.span == square.x / square.span
                && y / square.span == square.y / square.span
            {
                let half = square.span / 2;
                let child = (x / half % 2) + 2 * (y / half % 2);
                let top = self.roots.len() - 1;
                self.roots.swap(top, top - child as usize);
            }
            return;
        }
        if self.ready.len() + self.dirty.len() >= MAX_SECTORS {
            self.limited = true;
            return;
        }
        let id = FrostTileKey {
            face: square.face,
            x: square.x,
            y: square.y,
        };
        if inclusion == Inclusion::Inside && self.query.pristine(surface, square) {
            let mut summary = Summary::default();
            self.query.full(surface, square, &mut summary);
            self.ready.insert(
                id,
                summary
                    .finish(id, self.query.span, Vec::new())
                    .expect("full sector"),
            );
        } else {
            self.active = Some(Job::new(self.query, id, Repair::default()));
        }
    }

    /// Returns actual visited nodes, at most `budget`. A mixed or clipped leaf
    /// consumes eight units (or the rest of the slice). Budget one still makes
    /// progress. A zero budget is a strict no-op for a consistent world.
    pub fn step(&mut self, surface: &FrostSurface, mut budget: usize) -> Result<usize, String> {
        if !self.query.matches(surface) {
            self.ready.clear();
            self.limited = true;
            return Err("foreign ground scan shape or storage".into());
        }
        let mut visited = 0;
        while budget != 0 && !self.limited {
            if self.active.is_none()
                && let Some((id, repair)) = self.dirty.pop_first()
            {
                self.active = Some(Job::new(self.query, id, repair));
            }
            let mut cost = 1;
            if let Some(job) = self.active.as_mut() {
                if self.query.process(surface, job, &mut self.stats) {
                    cost = LEAF_COST;
                }
                if job.finished() {
                    let job = self.active.take().expect("finished job");
                    if let Some(region) = job.finish(self.query) {
                        self.ready.insert(region.patch.id, region);
                    }
                } else if job.nodes >= MAX_SECTOR_NODES {
                    self.limited = true;
                }
            } else if let Some(square) = self.roots.pop() {
                self.discover(surface, square);
            } else {
                break;
            }
            self.stats.nodes += 1;
            visited += 1;
            budget = budget.saturating_sub(cost);
        }
        Ok(visited)
    }
}

#[cfg(test)]
#[path = "ground_tests.rs"]
mod tests;
