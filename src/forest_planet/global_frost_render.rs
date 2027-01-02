//! Native-facing opaque spherical snow mesh, independent of static earth
//! chunk installation and materials. The canonical FrostSurface remains the
//! only authority. Coarse samples are presentation, not exact 11 cm contours.
//! Near callers can replace individual coarse triangles with bounded exact
//! cell-clipped geometry without moving the underlying rendered earth.
use crate::{
    preview_streaming_mesh::{
        ChunkGeometry, ChunkMeshSpec, LocalFrame, SurfaceMeshData, SurfaceVertex,
    },
    streaming::{ChunkEdge, ChunkGrid, ChunkId},
    terrain::ForestTerrain,
    thaw::{
        ClearSquare, FINE_FACE_RESOLUTION, FINE_FROST_VERSION, FROST_VERSION, FULL_FROST,
        FrostCell, FrostFace, FrostSurface, FrostTileKey, FrostTileState, LARGE_FACE_RESOLUTION,
        ThawDelta,
    },
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::Mesh,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

#[path = "preview_round_contour.rs"]
mod round;

const MAX_VISIBLE_CHUNKS: usize = 1024;
const MAX_DIRTY_KEYS: usize = 400_000;
const MAX_CLEAR_PROBES_PER_CHUNK: usize = 131_072;
const MAX_REFINEMENT_CELLS: usize = 65_536;
const MAX_CHUNK_REFINEMENT_CELLS: usize = 262_144;
const MAX_REFINED_VERTICES: usize = 262_144;
const MAX_REFINED_INDICES: usize = 1_572_864;
const EPS: f64 = 1e-10;

fn frost_face(face: u8) -> Option<FrostFace> {
    FrostFace::ALL.get(face as usize).copied()
}
/// ChunkGrid and FrostFace use *different* coordinate conventions. Project a
/// real direction instead of reusing a chunk's UV. Explicit face also works
/// at shared edges/corners where canonical FrostSurface ownership uses ties.
fn raw_face_uv(face: FrostFace, d: DVec3) -> Option<DVec2> {
    if !d.is_finite() {
        return None;
    }
    let (a, u, v) = match face {
        FrostFace::PosX => (d.x, -d.z, d.y),
        FrostFace::NegX => (-d.x, d.z, d.y),
        FrostFace::PosY => (d.y, d.x, -d.z),
        FrostFace::NegY => (-d.y, d.x, d.z),
        FrostFace::PosZ => (d.z, d.x, d.y),
        FrostFace::NegZ => (-d.z, -d.x, d.y),
    };
    if a <= 0.0 {
        return None;
    }
    Some(DVec2::new(u / a, v / a))
}
fn face_uv(face: FrostFace, d: DVec3) -> Option<DVec2> {
    let uv = raw_face_uv(face, d)?;
    if uv.abs().max_element() > 1.0 + 1e-9 {
        return None;
    }
    Some(uv.clamp(DVec2::splat(-1.0), DVec2::ONE))
}
fn face_denom(face: FrostFace, d: DVec3) -> f64 {
    match face {
        FrostFace::PosX => d.x,
        FrostFace::NegX => -d.x,
        FrostFace::PosY => d.y,
        FrostFace::NegY => -d.y,
        FrostFace::PosZ => d.z,
        FrostFace::NegZ => -d.z,
    }
}
fn cell_coords(face: FrostFace, d: DVec3, n: u32) -> Option<DVec2> {
    Some((face_uv(face, d)? + DVec2::ONE) * (0.5 * f64::from(n)))
}

/// Half-open canonical face cell rectangle. Uses the actual FrostFace chart,
/// and is independent of render origin, camera and earth mesh LOD.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrostCellRect {
    pub face: FrostFace,
    pub x0: u32,
    pub x1: u32,
    pub y0: u32,
    pub y1: u32,
}
impl FrostCellRect {
    pub fn cell_count(self) -> u64 {
        u64::from(self.x1.saturating_sub(self.x0)) * u64::from(self.y1.saturating_sub(self.y0))
    }
    fn bounds(face: FrostFace, points: &[DVec2], n: u32, margin: u32) -> Result<Self, String> {
        if points.is_empty() || points.iter().any(|p| !p.is_finite()) {
            return Err("invalid frost projection".into());
        }
        let lo = points
            .iter()
            .copied()
            .fold(DVec2::splat(f64::INFINITY), DVec2::min);
        let hi = points
            .iter()
            .copied()
            .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max);
        let low = |v: f64| (v.floor().clamp(0.0, f64::from(n)) as u32).saturating_sub(margin);
        let high = |v: f64| {
            (v.ceil().clamp(0.0, f64::from(n)) as u32)
                .saturating_add(margin)
                .min(n)
        };
        let r = Self {
            face,
            x0: low(lo.x),
            x1: high(hi.x),
            y0: low(lo.y),
            y1: high(hi.y),
        };
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            return Err("degenerate frost cell rectangle".into());
        }
        Ok(r)
    }
    fn tile_bounds(self, edge: u32) -> (u32, u32, u32, u32) {
        (
            self.x0 / edge,
            (self.x1 - 1) / edge,
            self.y0 / edge,
            (self.y1 - 1) / edge,
        )
    }
}
fn chunk_rect(grid: ChunkGrid, id: ChunkId, n: u32) -> Result<FrostCellRect, String> {
    let (face, _, _) = grid.cell_coords(id).ok_or("unknown visible chunk")?;
    let face = frost_face(face).ok_or("unknown FrostFace")?;
    let bounds = grid.bounds(id).ok_or("invalid chunk bounds")?;
    let coords = bounds.corners.map(|d| cell_coords(face, d, n));
    let [Some(a), Some(b), Some(c), Some(d)] = coords else {
        return Err("chunk/FrostFace projection mismatch".into());
    };
    // A changed fine cell can alter *display height* of the still-covered rim
    // beyond its own cell. Conservatively route the maximum supported shoulder
    // radius so an adjacent resident chunk cannot keep its old frozen rim.
    // Coarse masks retain the original one-cell shared-sample margin.
    let margin = if n > 8192 { MAX_BEVEL_PADDING } else { 1 };
    FrostCellRect::bounds(face, &[a, b, c, d], n, margin)
}
fn chunk_rects(grid: ChunkGrid, id: ChunkId, n: u32) -> Result<Vec<FrostCellRect>, String> {
    let own = chunk_rect(grid, id, n)?;
    let mut result = vec![own];
    for edge in ChunkEdge::ALL {
        if let Some(neighbor) = grid.neighbor(id, edge) {
            let other = chunk_rect(grid, neighbor, n)?;
            if other.face != own.face {
                result.push(other);
            }
        }
    }
    Ok(result)
}

// Exact rectangle reads of the existing canonical scalar storage. Bounds
// are tile-space half-open and cover the original cell rect conservatively.
#[derive(Clone, Copy)]
struct LocalTileRect {
    face: FrostFace,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
}
impl LocalTileRect {
    fn new(frost: &FrostSurface, rect: FrostCellRect) -> Result<Self, ()> {
        let n = frost.face_resolution();
        let edge = frost.tile_edge();
        if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 || rect.x1 > n || rect.y1 > n || edge == 0 {
            return Err(());
        }
        let (x0, x1, y0, y1) = rect.tile_bounds(edge);
        Ok(Self {
            face: rect.face,
            x0,
            x1: x1 + 1,
            y0,
            y1: y1 + 1,
        })
    }
    fn overlaps(self, s: ClearSquare) -> bool {
        self.face == s.face
            && self.x0 < s.x + s.span
            && self.x1 > s.x
            && self.y0 < s.y + s.span
            && self.y1 > s.y
    }
    fn contains(self, s: ClearSquare) -> bool {
        self.face == s.face
            && self.x0 <= s.x
            && self.x1 >= s.x + s.span
            && self.y0 <= s.y
            && self.y1 >= s.y + s.span
    }
    // Minimal power-of-two root coverage (at most four aligned squares),
    // never scan the whole face merely to ask about one local triangle.
    fn roots(self) -> impl Iterator<Item = ClearSquare> {
        let span = (self.x1 - self.x0)
            .max(self.y1 - self.y0)
            .next_power_of_two();
        let (sx, sy) = (self.x0 / span * span, self.y0 / span * span);
        (sy..self.y1).step_by(span as usize).flat_map(move |y| {
            (sx..self.x1)
                .step_by(span as usize)
                .map(move |x| ClearSquare {
                    face: self.face,
                    x,
                    y,
                    span,
                })
        })
    }
}
fn local_children(s: ClearSquare) -> [ClearSquare; 4] {
    let span = s.span / 2;
    std::array::from_fn(|i| ClearSquare {
        face: s.face,
        x: s.x + (i as u32 % 2) * span,
        y: s.y + (i as u32 / 2) * span,
        span,
    })
}
const MAX_RESIDENT_LOOKUP_WORK: usize = 131_072;
const MAX_RESIDENT_LOOKUP_CACHE: usize = 8192;
/// Ephemeral one-shell query cache, never a lifetime change history or a
/// copied FrostSurface. Both actual encodings support the exact aligned
/// square query. Account legacy x-column range work as well as compact
/// Morton lookups; any exhausted local query explicitly remains unknown.
pub struct ResidentFrostLookup<'a> {
    frost: &'a FrostSurface,
    work_left: usize,
    cache: BTreeMap<(FrostFace, u32, u32, u32), bool>,
}
impl<'a> ResidentFrostLookup<'a> {
    pub fn new(frost: &'a FrostSurface) -> Self {
        Self {
            frost,
            work_left: MAX_RESIDENT_LOOKUP_WORK,
            cache: BTreeMap::new(),
        }
    }
    fn square(&mut self, s: ClearSquare) -> Result<Option<bool>, String> {
        if self.work_left == 0 {
            return Ok(None);
        }
        self.work_left -= 1; // bound traversal even if the answer is cached
        let key = (s.face, s.x, s.y, s.span);
        if let Some(&v) = self.cache.get(&key) {
            return Ok(Some(v));
        }
        let cost = if self.frost.is_compact() {
            1
        } else {
            s.span as usize
        };
        if self.work_left < cost {
            return Ok(None);
        }
        self.work_left -= cost;
        let v = self
            .frost
            .nonpristine_square(s)
            .ok_or("invalid canonical local frost square")?;
        if self.cache.len() < MAX_RESIDENT_LOOKUP_CACHE {
            self.cache.insert(key, v);
        }
        Ok(Some(v))
    }
    fn visit(&mut self, rect: LocalTileRect, s: ClearSquare) -> Result<Option<bool>, String> {
        if !rect.overlaps(s) {
            return Ok(Some(false));
        }
        match self.square(s)? {
            None => return Ok(None),
            Some(false) => return Ok(Some(false)),
            Some(true) => {}
        }
        if rect.contains(s) || s.span == 1 {
            return Ok(Some(true));
        }
        let mut unknown = false;
        for child in local_children(s) {
            match self.visit(rect, child)? {
                Some(true) => return Ok(Some(true)),
                Some(false) => {}
                None => unknown = true,
            }
        }
        Ok((!unknown).then_some(false))
    }
    fn rect(&mut self, r: FrostCellRect) -> Result<Option<bool>, String> {
        let rect =
            LocalTileRect::new(self.frost, r).map_err(|_| "invalid canonical local Frost rect")?;
        if self.frost.stored_tiles() == 0 {
            return Ok(Some(false));
        }
        let mut unknown = false;
        for s in rect.roots() {
            match self.visit(rect, s)? {
                Some(true) => return Ok(Some(true)),
                Some(false) => {}
                None => unknown = true,
            }
        }
        Ok((!unknown).then_some(false))
    }
    /// None means bounded local work was exhausted, never pristine. The
    /// caller conservatively chooses the existing refinement path.
    pub fn intersects_chunk(
        &mut self,
        grid: ChunkGrid,
        id: ChunkId,
    ) -> Result<Option<bool>, String> {
        let mut unknown = false;
        for r in chunk_rects(grid, id, self.frost.face_resolution())? {
            match self.rect(r)? {
                Some(true) => return Ok(Some(true)),
                Some(false) => {}
                None => unknown = true,
            }
        }
        Ok((!unknown).then_some(false))
    }
    // The local square query certifies whole tiles. A positive hit may
    // be a mixed tile whose actual modified cells lie outside the requested
    // shoulder. Inspect only overlapping canonical tile bytes to avoid
    // demanding irrelevant exact triangles. No positive cell can be skipped.
    fn rect_has_lower_cells(&mut self, r: FrostCellRect) -> Result<Option<bool>, RefinementError> {
        let edge = self.frost.tile_edge();
        let (tx0, tx1, ty0, ty1) = r.tile_bounds(edge);
        for tx in tx0..=tx1 {
            for ty in ty0..=ty1 {
                if self.work_left == 0 {
                    return Ok(None);
                }
                self.work_left -= 1;
                let key = FrostTileKey {
                    face: r.face,
                    x: tx,
                    y: ty,
                };
                match self
                    .frost
                    .tile_state(key)
                    .ok_or(RefinementError::InvalidInput)?
                {
                    None => {}
                    Some(FrostTileState::Clear) => return Ok(Some(true)),
                    Some(FrostTileState::Mixed(bytes)) => {
                        let x0 = r.x0.max(tx * edge) - tx * edge;
                        let x1 = r.x1.min((tx + 1) * edge) - tx * edge;
                        let y0 = r.y0.max(ty * edge) - ty * edge;
                        let y1 = r.y1.min((ty + 1) * edge) - ty * edge;
                        for y in y0..y1 {
                            for x in x0..x1 {
                                if self.work_left == 0 {
                                    return Ok(None);
                                }
                                self.work_left -= 1;
                                let depth = bytes
                                    .get((y * edge + x) as usize)
                                    .ok_or(RefinementError::InvalidInput)?;
                                if *depth != FULL_FROST {
                                    return Ok(Some(true));
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(Some(false))
    }
    pub fn intersects_refinement(
        &mut self,
        t: &RefinementTriangle,
    ) -> Result<bool, RefinementError> {
        if t.face_resolution != self.frost.face_resolution()
            || t.radius_m.to_bits() != self.frost.radius_m().to_bits()
        {
            return Err(RefinementError::InvalidInput);
        }
        let mut unknown = false;
        for r in t.shoulder_rects()? {
            match self.rect(r).map_err(|_| RefinementError::InvalidInput)? {
                Some(false) => {}
                Some(true) => match self.rect_has_lower_cells(r)? {
                    Some(true) => return Ok(true),
                    Some(false) => {}
                    None => unknown = true,
                },
                None => unknown = true,
            }
        }
        if unknown {
            Err(RefinementError::UnknownSelection)
        } else {
            Ok(false)
        }
    }
}

/// Sparse dirty routing from host-issued changed tile keys only. No global
/// FrostSurface snapshot/clone, no enumeration of hidden chunks or dense mask.
#[derive(Clone, Debug)]
pub struct DirtyFrostTiles {
    radius_m: f64,
    resolution: u32,
    edge: u32,
    version: u16,
    rows: BTreeMap<(FrostFace, u32), BTreeSet<u32>>,
    count: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinementTileSelection {
    pub tiles: Vec<FrostTileKey>,
    pub truncated: bool,
}
impl DirtyFrostTiles {
    pub fn from_delta(delta: &ThawDelta) -> Result<Self, String> {
        let n = delta.face_resolution;
        // Routing validates the issued leaf shape only. A wide selected
        // world remains compact; never create a legacy wide mask, or
        // silently accept an intermediate unselected wide raster.
        let surface = if n == LARGE_FACE_RESOLUTION {
            FrostSurface::new_compact(delta.radius_m, n)?
        } else {
            FrostSurface::new(delta.radius_m, n)?
        };
        let version = if n > 8192 {
            FINE_FROST_VERSION
        } else {
            FROST_VERSION
        };
        if delta.version != version {
            return Err("foreign frost dirty version".into());
        }
        let mut out = Self {
            radius_m: delta.radius_m,
            resolution: n,
            edge: surface.tile_edge(),
            version,
            rows: BTreeMap::new(),
            count: 0,
        };
        out.merge_delta(delta)?;
        Ok(out)
    }
    /// Only actual authenticated applied Guest keys from the current canonical
    /// replica; no scalar payload copy and no historic key enumeration.
    pub fn from_applied_keys(frost: &FrostSurface, keys: &[FrostTileKey]) -> Result<Self, String> {
        if keys.len() > MAX_DIRTY_KEYS {
            return Err("too many applied guest keys; use bounded visible rebuild".into());
        }
        let n = frost.face_resolution();
        let version = if n > 8192 {
            FINE_FROST_VERSION
        } else {
            FROST_VERSION
        };
        let mut out = Self {
            radius_m: frost.radius_m(),
            resolution: n,
            edge: frost.tile_edge(),
            version,
            rows: BTreeMap::new(),
            count: 0,
        };
        for &k in keys {
            if !matches!(frost.tile_state(k), Some(Some(_))) {
                return Err("applied guest key absent from actual canonical Frost".into());
            }
            if out.rows.entry((k.face, k.x)).or_default().insert(k.y) {
                out.count += 1;
            }
        }
        Ok(out)
    }
    pub fn merge_delta(&mut self, delta: &ThawDelta) -> Result<(), String> {
        if delta.radius_m.to_bits() != self.radius_m.to_bits()
            || delta.face_resolution != self.resolution
            || delta.version != self.version
        {
            return Err("foreign frost dirty shape".into());
        }
        if delta.changed_tiles.len() > MAX_DIRTY_KEYS {
            return Err("too many dirty frost keys; use bounded visible rebuild".into());
        }
        let mut extra = BTreeSet::new();
        let max = self.resolution / self.edge;
        for t in &delta.changed_tiles {
            let k = t.key;
            if k.x >= max || k.y >= max {
                return Err("invalid dirty frost tile key".into());
            }
            if !self
                .rows
                .get(&(k.face, k.x))
                .is_some_and(|ys| ys.contains(&k.y))
            {
                extra.insert(k);
            }
        }
        if self.count + extra.len() > MAX_DIRTY_KEYS {
            return Err("merged dirty frost key cap exceeded; use bounded visible rebuild".into());
        }
        self.count += extra.len();
        for k in extra {
            self.rows.entry((k.face, k.x)).or_default().insert(k.y);
        }
        Ok(())
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    fn matches(&self, frost: &FrostSurface) -> bool {
        self.radius_m.to_bits() == frost.radius_m().to_bits()
            && self.resolution == frost.face_resolution()
            && self.edge == frost.tile_edge()
    }
    pub fn intersects_rect(&self, rect: FrostCellRect) -> bool {
        if rect.x0 >= rect.x1
            || rect.y0 >= rect.y1
            || rect.x1 > self.resolution
            || rect.y1 > self.resolution
        {
            return false;
        }
        let (x0, x1, y0, y1) = rect.tile_bounds(self.edge);
        self.rows
            .range((rect.face, x0)..=(rect.face, x1))
            .any(|(_, ys)| ys.range(y0..=y1).next().is_some())
    }
    /// Dirty-cell selection for the real fine shoulder, including those on
    /// neighboring cube faces. The canonical cell_rect alone is insufficient:
    /// its still-covered neighbour may have changed display depth as well.
    pub fn intersects_refinement(
        &self,
        triangle: &RefinementTriangle,
    ) -> Result<bool, RefinementError> {
        if self.resolution != triangle.face_resolution
            || self.radius_m.to_bits() != triangle.radius_m.to_bits()
        {
            return Err(RefinementError::InvalidInput);
        }
        Ok(triangle
            .shoulder_rects()?
            .into_iter()
            .any(|r| self.intersects_rect(r)))
    }
    pub fn intersects_chunk(&self, grid: ChunkGrid, id: ChunkId) -> Result<bool, String> {
        Ok(chunk_rects(grid, id, self.resolution)?
            .into_iter()
            .any(|r| self.intersects_rect(r)))
    }
    /// Call with the actual resident/visible chunk IDs. At most these IDs and
    /// their four edge neighbors' ranges are considered; no all-planet walk.
    pub fn dirty_visible_chunks(
        &self,
        grid: ChunkGrid,
        visible: &[ChunkId],
    ) -> Result<Vec<ChunkId>, String> {
        if visible.len() > MAX_VISIBLE_CHUNKS {
            return Err("visible frost chunk cap exceeded".into());
        }
        let mut dirty = BTreeSet::new();
        for &id in visible {
            if self.intersects_chunk(grid, id)? {
                dirty.insert(id);
            }
        }
        Ok(dirty.into_iter().collect())
    }
    /// Specific near-refinement hook. Return exact canonical dirty keys in
    /// the chunk and conservative cross-face neighbors, not a resampled mask.
    /// Truncated means refine only a budgeted subset or defer; never mark the
    /// unreturned cells as clear or claim exact contour there.
    pub fn tiles_for_chunk(
        &self,
        grid: ChunkGrid,
        id: ChunkId,
        max_tiles: usize,
    ) -> Result<RefinementTileSelection, String> {
        if max_tiles == 0 || max_tiles > MAX_DIRTY_KEYS {
            return Err("invalid refinement tile limit".into());
        }
        let mut keys = BTreeSet::new();
        let mut truncated = false;
        'ranges: for rect in chunk_rects(grid, id, self.resolution)? {
            let (x0, x1, y0, y1) = rect.tile_bounds(self.edge);
            for (&(face, x), ys) in self.rows.range((rect.face, x0)..=(rect.face, x1)) {
                for &y in ys.range(y0..=y1) {
                    let k = FrostTileKey { face, x, y };
                    if !keys.contains(&k) {
                        if keys.len() == max_tiles {
                            truncated = true;
                            break 'ranges;
                        }
                        keys.insert(k);
                    }
                }
            }
        }
        Ok(RefinementTileSelection {
            tiles: keys.into_iter().collect(),
            truncated,
        })
    }
}

/// Display-only uniform normal displacement. Zero frost stays exactly on the
/// immutable earth triangle; clear polygons are removed from the index mesh,
/// not made transparent or used as a second physical support surface.
pub fn displaced_snow_vertex(base: SurfaceVertex, depth: u8, nominal: f64) -> SurfaceVertex {
    let mut snow = base;
    snow.body_position += base.body_normal * (nominal * f64::from(depth) / f64::from(FULL_FROST));
    snow
}
fn sample_depth(frost: &FrostSurface, v: SurfaceVertex) -> Result<u8, String> {
    frost
        .frost_at(v.direction)
        .ok_or("invalid earth frost direction".into())
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b)
}
fn polygon_area(p: &[DVec2]) -> f64 {
    if p.len() < 3 {
        return 0.0;
    }
    let origin = p[0];
    p[1..]
        .windows(2)
        .map(|w| cross(w[0] - origin, w[1] - origin))
        .sum::<f64>()
        * 0.5
}
// Analytical intersection with an axis plane. The constrained coordinate
// is the exact plane value, not the result of a floating-point lerp. When
// the other axis is constant, preserve it exactly too. This gives adjacent
// canonical rectangles the identical actual integer grid corner, rather
// than a cloud of numerically distinct copies of that same point.
fn axis_intersection(a: DVec2, b: DVec2, axis: usize, bound: f64) -> DVec2 {
    let (lo, hi) = if a[axis] <= b[axis] { (a, b) } else { (b, a) };
    let t = ((bound - lo[axis]) / (hi[axis] - lo[axis])).clamp(0., 1.);
    let mut point = lo + (hi - lo) * t;
    point[axis] = bound;
    let other = 1 - axis;
    if lo[other] == hi[other] {
        point[other] = lo[other];
    }
    point
}

fn clip_axis(p: &[DVec2], axis: usize, bound: f64, keep_above: bool) -> Vec<DVec2> {
    let mut out = Vec::new();
    let Some(&last) = p.last() else {
        return out;
    };
    let inside = |v: DVec2| {
        if keep_above {
            v[axis] >= bound
        } else {
            v[axis] <= bound
        }
    };
    let mut prev = last;
    let mut a = inside(last);
    for &next in p {
        let b = inside(next);
        if a != b {
            out.push(axis_intersection(prev, next, axis, bound));
        }
        if b {
            out.push(next);
        }
        prev = next;
        a = b;
    }
    out
}
fn clip_rect(t: &[DVec2; 3], x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<DVec2> {
    let p = clip_axis(t, 0, x0, true);
    let p = clip_axis(&p, 0, x1, false);
    let p = clip_axis(&p, 1, y0, true);
    let mut p = clip_axis(&p, 1, y1, false);
    p.dedup_by(|a, b| a.distance_squared(*b) <= 1e-20);
    if p.len() > 1 && p[0].distance_squared(*p.last().unwrap()) <= 1e-20 {
        p.pop();
    }
    p
}

/// One actual outward-wound earth triangle and its canonical cube-cell
/// projection. The refiner receives the exact *rendered* static support,
/// nominal snow thickness and original shared boundaries. It never writes
/// back to ChunkGeometry or authoritative terrain/frost.
#[derive(Clone, Debug)]
pub struct RefinementTriangle {
    pub chunk: ChunkId,
    pub triangle_index: usize,
    pub source: [SurfaceVertex; 3],
    pub cell_triangle: [DVec2; 3],
    pub cell_rect: FrostCellRect,
    pub canonical_depth: [u8; 3],
    pub nominal_thickness_m: f64,
    pub face_resolution: u32,
    pub radius_m: f64,
}
impl RefinementTriangle {
    fn new(
        chunk: ChunkId,
        triangle_index: usize,
        face: FrostFace,
        source: [SurfaceVertex; 3],
        frost: &FrostSurface,
        nominal: f64,
    ) -> Result<Self, String> {
        Self::new_with_depth(chunk,triangle_index,face,source,frost,nominal,||Ok([
            sample_depth(frost,source[0])?,sample_depth(frost,source[1])?,sample_depth(frost,source[2])?
        ]))
    }
    fn new_with_depth(
        chunk:ChunkId,triangle_index:usize,face:FrostFace,source:[SurfaceVertex;3],
        frost:&FrostSurface,nominal:f64,depth:impl FnOnce()->Result<[u8;3],String>,
    )->Result<Self,String> {
        let n = frost.face_resolution();
        let mapped = source.map(|v| cell_coords(face, v.direction, n));
        let [Some(a), Some(b), Some(c)] = mapped else {
            return Err("earth triangle crosses unexpected FrostFace".into());
        };
        let cell_triangle = [a, b, c];
        if polygon_area(&cell_triangle).abs() <= EPS {
            return Err("degenerate projected earth triangle".into());
        }
        let rect = FrostCellRect::bounds(face, &cell_triangle, n, 0)?;
        let canonical_depth = depth()?;
        Ok(Self {
            chunk,
            triangle_index,
            source,
            cell_triangle,
            cell_rect: rect,
            canonical_depth,
            nominal_thickness_m: nominal,
            face_resolution: frost.face_resolution(),
            radius_m: frost.radius_m(),
        })
    }
    /// Canonical cell search ranges needed for exact footprint plus the
    /// display-only geometric shoulder. Calling this does not scan cells.
    pub fn shoulder_rects(&self) -> Result<Vec<FrostCellRect>, RefinementError> {
        if self.face_resolution > 8192 {
            bevel_search_rects(self)
        } else {
            Ok(vec![self.cell_rect])
        }
    }
    fn barycentric(&self, p: DVec2) -> Option<[f64; 3]> {
        let [a, b, c] = self.cell_triangle;
        let denom = cross(b - a, c - a);
        if denom.abs() <= EPS {
            return None;
        }
        let w = [
            cross(b - p, c - p) / denom,
            cross(c - p, a - p) / denom,
            cross(a - p, b - p) / denom,
        ];
        if w.iter()
            .any(|v| !v.is_finite() || *v < -1e-8 || *v > 1.0 + 1e-8)
        {
            return None;
        }
        Some(w)
    }
    fn support_weights(&self, p: DVec2) -> Option<[f64; 3]> {
        // Gnomonic cell coordinates are ratios of body coordinates. Convert
        // their barycentric weights to perspective-correct weights on the
        // *actual straight rendered earth triangle*, not a newly invented
        // higher-resolution support that could float/clip into the old mesh.
        let bary = self.barycentric(p)?;
        let mut w = std::array::from_fn::<_, 3, _>(|i| {
            bary[i].clamp(0.0, 1.0) / face_denom(self.cell_rect.face, self.source[i].body_position)
        });
        let total = w.iter().sum::<f64>();
        if !total.is_finite() || total <= 0.0 {
            return None;
        }
        for t in &mut w {
            *t /= total;
        }
        Some(w)
    }
    /// A canonical face-cell-space point mapped to the unchanged rendered base
    /// triangle, with shared-edge normal interpolation. Actual physical ground
    /// remains ForestTerrain, as with the original ChunkGeometry.
    pub fn support_at(&self, p: DVec2) -> Option<SurfaceVertex> {
        let w = self.support_weights(p)?;
        let body_position = self
            .source
            .iter()
            .zip(w)
            .map(|(v, s)| v.body_position * s)
            .sum::<DVec3>();
        let body_normal = self
            .source
            .iter()
            .zip(w)
            .map(|(v, s)| v.body_normal * s)
            .sum::<DVec3>()
            .try_normalize()?;
        let direction = body_position.try_normalize()?;
        let uv0 = std::array::from_fn(|j| {
            self.source
                .iter()
                .zip(w)
                .map(|(v, s)| f64::from(v.uv0[j]) * s)
                .sum::<f64>() as f32
        });
        let support_elevation_m = self
            .source
            .iter()
            .zip(w)
            .map(|(v, s)| v.support_elevation_m * s)
            .sum();
        let moisture = self
            .source
            .iter()
            .zip(w)
            .map(|(v, s)| f64::from(v.moisture) * s)
            .sum::<f64>() as f32;
        let biggest = (0..3).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap();
        Some(SurfaceVertex {
            body_position,
            body_normal,
            direction,
            uv0,
            support_elevation_m,
            moisture,
            water_kind: self.source[biggest].water_kind,
        })
    }
    fn refined_vertex(
        &self,
        p: DVec2,
        depth: u8,
        displayed_depth: f64,
        preserve_coarse_edges: [bool; 3],
    ) -> Result<SurfaceVertex, RefinementError> {
        let base = self.support_at(p).ok_or(RefinementError::InvalidInput)?;
        let bary = self.barycentric(p).ok_or(RefinementError::InvalidInput)?;
        let mut snow = base;
        snow.body_position +=
            base.body_normal * (self.nominal_thickness_m * displayed_depth / f64::from(FULL_FROST));
        // Boundary contract: AB, BC, CA. On an unrefined neighbor's edge,
        // preserve the exact coarse shell chord. If its scalar disagrees,
        // defer until both triangles can be refined atomically.
        for (edge, (a, b, opposite)) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)].into_iter().enumerate() {
            if preserve_coarse_edges[edge] && bary[opposite].abs() <= 1e-8 {
                if depth != self.canonical_depth[a]
                    || depth != self.canonical_depth[b]
                    || (displayed_depth - f64::from(depth)).abs() > 1e-6
                {
                    return Err(RefinementError::NeedRefinedNeighbor);
                }
                let weights = self
                    .support_weights(p)
                    .ok_or(RefinementError::InvalidInput)?;
                let coarse_a = displaced_snow_vertex(
                    self.source[a],
                    self.canonical_depth[a],
                    self.nominal_thickness_m,
                );
                let coarse_b = displaced_snow_vertex(
                    self.source[b],
                    self.canonical_depth[b],
                    self.nominal_thickness_m,
                );
                let denom = weights[a] + weights[b];
                if denom <= 0.0 {
                    return Err(RefinementError::InvalidInput);
                }
                snow.body_position = coarse_a.body_position * (weights[a] / denom)
                    + coarse_b.body_position * (weights[b] / denom);
            }
        }
        Ok(snow)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefinementError {
    InvalidInput,
    /// The invocation's remaining cell/query budget was exhausted.
    WorkLimit,
    /// Local canonical selection could not certify either dirty or pristine.
    UnknownSelection,
    /// Intrinsic single-triangle complexity exceeds its fixed hard bound.
    ComplexityLimit,
    NeedRefinedNeighbor,
}
/// A complete replacement top surface for one selected coarse triangle.
/// The fine profile clips the opaque top on its shared spherical melt level.
/// Partial coverage determines the shoulder along the immutable base normal.
/// Equal-depth rectangles are split only near changes.
/// Projected area is a geometric witness in cube-cell units, not paid m².
/// No transparency or additional holes. Boundary policy prevents cracks
/// against unrefined coarse neighbors.
#[derive(Clone, Debug)]
pub struct ExactRefinement {
    mesh: SurfaceMeshData,
    // Logical canonical search extent remains the full coverage witness.
    pub scanned_cells: usize,
    // Bounded work charged against this invocation. Uniform clear proofs
    // certify all cells without constructing every lower-cell deposit.
    work_cells: usize,
    pub clear_projected_cells2: f64,
    pub covered_projected_cells2: f64,
    pub simplified_positive_quads: usize,
    pub simplified_positive_patches: usize,
    pub max_simplified_center_error_m: f64,
    pub max_simplified_normal_error: f64,
    // Cache hits still carry their original exact coverage witness, but do
    // not charge the expensive shoulder generation budget a second time.
    reused: bool,
}
impl ExactRefinement {
    pub fn mesh(&self) -> &SurfaceMeshData {
        &self.mesh
    }
}

// Store exact, local, immutable tile witnesses rather than a lossy hash or a
// full-planet clone. Full-tile equality is the fast path. For a fine triangle
// strictly inside one chart, a changed boundary tile need not invalidate
// the exact mesh if every canonical cell in its padded search is unchanged.
// Cube seams and coarse profiles retain conservative whole-tile equality.
const MAX_CACHE_TILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 8192;
type TileWitness = (FrostTileKey, Option<FrostTileState>);

// Native transient triangle cache only: a compact exact key/tag witness for
// absent (all full), clear, or an immutable shared mixed tile version. The
// independent paged output witness above/below retains its original format.
// A mixed version is NEVER identified by a digest alone; its complete byte
// array is stored once per actual key and version, and compared on every hit.
type CachedTileWitness = (FrostTileKey, u32);
const TILE_ABSENT: u32 = 0;
const TILE_CLEAR: u32 = 1;
#[derive(Debug)]
struct SharedMixedTile {
    bytes: Box<[u8]>,
    users: usize,
}
impl SharedMixedTile {
    // Account exact boxed byte length and a conservative allocation/header
    // and record/key charge. Map node count is additionally bounded by this
    // charge and each owning per-triangle reference.
    fn charge(len: usize) -> usize {
        len + std::mem::size_of::<Self>()
            + std::mem::size_of::<(FrostTileKey, u32)>()
            + 4 * std::mem::size_of::<usize>()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CachedTileDepth<'a> {
    Uniform(u8),
    Mixed(&'a [u8]),
}

// Strictly pass-local memo of authoritative borrowed tile states. The owner
// borrows the entire FrostSurface immutably, so no scalar can change before
// this lookup is dropped. A collision simply rereads the authority. Never
// use a chunk/frontier ID or a pointer as a state witness between passes.
const NATIVE_TILE_LOOKUP_SLOTS: usize = 2048;
struct NativeTileLookup<'a> {
    frost: &'a FrostSurface,
    slots: Vec<Option<(FrostTileKey, Option<Option<&'a FrostTileState>>)>>,
}
impl<'a> NativeTileLookup<'a> {
    fn new(frost: &'a FrostSurface) -> Self {
        Self { frost, slots: vec![None; NATIVE_TILE_LOOKUP_SLOTS] }
    }
    fn get(&mut self, key: FrostTileKey) -> Option<Option<&'a FrostTileState>> {
        // Nearby x/y cells visit distinct slots; full key equality is the
        // only hit criterion, including the face and both tile coordinates.
        let slot = (key.x.wrapping_mul(31) ^ key.y.wrapping_mul(131)
            ^ (key.face as u32).wrapping_mul(257)) as usize
            & (NATIVE_TILE_LOOKUP_SLOTS - 1);
        if let Some((old, state)) = self.slots[slot] {
            if old == key { return state; }
        }
        let state = self.frost.tile_state(key);
        self.slots[slot] = Some((key, state));
        state
    }
}

/// The exact clipped canonical byte rows used by the single-chart shoulder
/// search. The full tile remains immutable and shared; this compares a local
/// subset only when the cheap full-tile equality check already failed.
fn same_cached_tile_rows(
    old: CachedTileDepth<'_>,
    new: CachedTileDepth<'_>,
    key: FrostTileKey,
    rect: FrostCellRect,
    edge: u32,
) -> bool {
    if edge == 0 || rect.face != key.face {
        return false;
    }
    let (Some(tx), Some(ty)) = (key.x.checked_mul(edge), key.y.checked_mul(edge)) else {
        return false;
    };
    let (Some(ex), Some(ey)) = (tx.checked_add(edge), ty.checked_add(edge)) else {
        return false;
    };
    let (x0, x1) = (rect.x0.max(tx), rect.x1.min(ex));
    let (y0, y1) = (rect.y0.max(ty), rect.y1.min(ey));
    if x0 >= x1 || y0 >= y1 {
        return false;
    }
    let expected_len = edge as usize * edge as usize;
    if [old, new]
        .iter()
        .any(|state| matches!(state, CachedTileDepth::Mixed(bytes) if bytes.len() != expected_len))
    {
        return false;
    }
    for y in y0..y1 {
        let row = ((y - ty) * edge) as usize;
        let range = row + (x0 - tx) as usize..row + (x1 - tx) as usize;
        let equal = match (old, new) {
            (CachedTileDepth::Uniform(a), CachedTileDepth::Uniform(b)) => a == b,
            (CachedTileDepth::Mixed(a), CachedTileDepth::Mixed(b)) => a[range.clone()] == b[range],
            (CachedTileDepth::Uniform(a), CachedTileDepth::Mixed(b))
            | (CachedTileDepth::Mixed(b), CachedTileDepth::Uniform(a)) => {
                b[range].iter().all(|&value| value == a)
            }
        };
        if !equal {
            return false;
        }
    }
    true
}

#[derive(Debug)]
struct CachedExactRefinement {
    triangle: RefinementTriangle,
    preserve: [bool; 3],
    tiles: Box<[CachedTileWitness]>,
    exact: Arc<ExactRefinement>,
    bytes: usize, // per-entry key/tag storage only; mixed pool charged once
}

impl CachedExactRefinement {
    #[cfg(test)]
    fn matches(
        &self,
        triangle: &RefinementTriangle,
        frost: &FrostSurface,
        preserve: [bool; 3],
        shared: &BTreeMap<(FrostTileKey, u32), SharedMixedTile>,
    ) -> bool {
        self.matches_lookup(triangle, frost, preserve, shared, |key| frost.tile_state(key))
    }
    fn matches_lookup<'a>(
        &self,
        triangle: &RefinementTriangle,
        frost: &FrostSurface,
        preserve: [bool; 3],
        shared: &BTreeMap<(FrostTileKey, u32), SharedMixedTile>,
        mut tile_state: impl FnMut(FrostTileKey) -> Option<Option<&'a FrostTileState>>,
    ) -> bool {
        if !(self.preserve == preserve
            && self.triangle.chunk == triangle.chunk
            && self.triangle.source == triangle.source
            && self.triangle.cell_rect == triangle.cell_rect
            && self.triangle.canonical_depth == triangle.canonical_depth
            && self.triangle.face_resolution == triangle.face_resolution
            && self.triangle.radius_m.to_bits() == triangle.radius_m.to_bits()
            && self.triangle.nominal_thickness_m.to_bits()
                == triangle.nominal_thickness_m.to_bits())
        {
            return false;
        }
        // Evaluate this stricter locality witness at most once, and only if
        // actual tile bytes differ. In the fine renderer every depth rectangle
        // and shoulder sample is built from exactly these padded cell rows.
        // Direct frost_at source-edge reads also stay inside the convex chart
        // triangle's padded bounds (including the two-cell roundoff margin).
        // Never narrow the witness near a cube seam or on coarse masks.
        let mut local_rect = None;
        self.tiles.iter().all(|&(key, tag)| {
            let old = match tag {
                TILE_ABSENT => CachedTileDepth::Uniform(FULL_FROST),
                TILE_CLEAR => CachedTileDepth::Uniform(0),
                _ => {
                    let Some(row) = shared.get(&(key, tag)) else {
                        return false;
                    };
                    CachedTileDepth::Mixed(row.bytes.as_ref())
                }
            };
            let new = match tile_state(key) {
                Some(None) => CachedTileDepth::Uniform(FULL_FROST),
                Some(Some(FrostTileState::Clear)) => CachedTileDepth::Uniform(0),
                Some(Some(FrostTileState::Mixed(bytes))) => {
                    CachedTileDepth::Mixed(bytes.as_slice())
                }
                None => return false,
            };
            if old == new {
                return true;
            }
            let rect = *local_rect.get_or_insert_with(|| {
                let n = triangle.face_resolution;
                if n <= 8192 {
                    return None;
                }
                let rects = triangle.shoulder_rects().ok()?;
                let [r] = rects.as_slice() else { return None };
                (r.face == triangle.cell_rect.face && r.x0 > 0 && r.y0 > 0 && r.x1 < n && r.y1 < n)
                    .then_some(*r)
            });
            rect.is_some_and(|r| same_cached_tile_rows(old, new, key, r, frost.tile_edge()))
        })
    }
}


// Optional exact static support validation witness for the native deferred
// assembly path. Same sampler identity (including selected recipe) and
// every source vertex attribute bit are required. No FrostSurface state or
// selection is cached by this witness.
#[derive(Debug)]
struct StaticSupportWitness {
    spec: ChunkMeshSpec,
    seed: u64,
    radius_bits: u64,
    settings: crate::terrain::ForestTerrainSettings,
    recipe: Option<crate::terrain::SelectedPlanetRecipe>,
    vertices: Box<[SurfaceVertex]>,
}
impl StaticSupportWitness {
    fn matches(&self, g: &ChunkGeometry, terrain: &ForestTerrain) -> bool {
        self.spec == g.spec
            && self.seed == terrain.seed()
            && self.radius_bits == terrain.radius_m().to_bits()
            && self.settings == terrain.settings()
            && self.recipe == terrain.selected_planet_recipe()
            && self.vertices.len() == g.earth.vertices.len()
            && self
                .vertices
                .iter()
                .zip(&g.earth.vertices)
                .all(|(a, b)| exact_vertex_key(a) == exact_vertex_key(b))
    }
}

/// A bounded transient exact-candidate cache. Keys are original static Earth
/// triangle IDs, not camera-priority indices. Callers must keep it exclusively
/// for the same chunk request while a pending build retries; clear on world
/// replacement or chunk eviction. No stale cache entry is ever admitted.
#[derive(Debug, Default)]
pub struct ExactRefinementCache {
    entries: BTreeMap<usize, CachedExactRefinement>,
    vertices: usize,
    indices: usize,
    tile_bytes: usize,
    mixed_tiles: BTreeMap<(FrostTileKey, u32), SharedMixedTile>,
    next_mixed_id: u32,
    static_support: Option<StaticSupportWitness>,
}

impl ExactRefinementCache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Retained owned mesh and immutable tile witness capacities. Tree/node
    /// metadata is additionally bounded by MAX_CACHE_ENTRIES and the tile
    /// witness budget. Useful for the native global transient cache policy.
    pub fn allocated_payload_bytes(&self) -> usize {
        self.vertices * std::mem::size_of::<SurfaceVertex>()
            + self.indices * std::mem::size_of::<u32>()
            + self.tile_bytes
            + self.static_support.as_ref().map_or(0,|w|w.vertices.len()*std::mem::size_of::<SurfaceVertex>())
    }

    fn remove(&mut self, id: usize) {
        if let Some(old) = self.entries.remove(&id) {
            self.vertices -= old.exact.mesh.vertices.capacity();
            self.indices -= old.exact.mesh.indices.capacity();
            self.tile_bytes -= old.bytes;
            // Old invalid versions remain alive as long as any other entry
            // owns them. Release exactly once on the final reference.
            for &(key, tag) in old.tiles.iter() {
                if tag <= TILE_CLEAR {
                    continue;
                }
                let pool_key = (key, tag);
                let row = self
                    .mixed_tiles
                    .get_mut(&pool_key)
                    .expect("owned exact tile version");
                row.users -= 1;
                if row.users == 0 {
                    let old = self
                        .mixed_tiles
                        .remove(&pool_key)
                        .expect("last exact tile version");
                    self.tile_bytes -= SharedMixedTile::charge(old.bytes.len());
                }
            }
        }
    }

    fn mixed_id(&self, key: FrostTileKey, bytes: &[u8]) -> Option<u32> {
        self.mixed_tiles
            .range((key, TILE_CLEAR + 1)..=(key, u32::MAX))
            .find_map(|(&(_, tag), row)| (row.bytes.as_ref() == bytes).then_some(tag))
    }

    fn additional_witness_bytes(
        &self,
        refs: &[(FrostTileKey, Option<&FrostTileState>)],
    ) -> Option<usize> {
        let mut bytes = refs
            .len()
            .checked_mul(std::mem::size_of::<CachedTileWitness>())?;
        let mut new_versions = 0u32;
        for &(key, state) in refs {
            if let Some(FrostTileState::Mixed(v)) = state {
                if self.mixed_id(key, v).is_none() {
                    bytes = bytes.checked_add(SharedMixedTile::charge(v.len()))?;
                    new_versions = new_versions.checked_add(1)?;
                }
            }
        }
        // If a monotonic version counter could ever exhaust, simply do not
        // retain this result. The ordinary exact geometry remains usable.
        self.next_mixed_id
            .max(TILE_CLEAR + 1)
            .checked_add(new_versions)?;
        Some(bytes)
    }

    fn retain_witnesses(
        &mut self,
        refs: &[(FrostTileKey, Option<&FrostTileState>)],
    ) -> Box<[CachedTileWitness]> {
        let mut tiles = Vec::with_capacity(refs.len());
        for &(key, state) in refs {
            let tag = match state {
                None => TILE_ABSENT,
                Some(FrostTileState::Clear) => TILE_CLEAR,
                Some(FrostTileState::Mixed(v)) => {
                    if let Some(tag) = self.mixed_id(key, v) {
                        self.mixed_tiles
                            .get_mut(&(key, tag))
                            .expect("exact mixed version")
                            .users += 1;
                        tag
                    } else {
                        let tag = self.next_mixed_id.max(TILE_CLEAR + 1);
                        self.next_mixed_id = tag.checked_add(1).expect("admitted version count");
                        let old = self.mixed_tiles.insert(
                            (key, tag),
                            SharedMixedTile {
                                bytes: v.clone().into_boxed_slice(),
                                users: 1,
                            },
                        );
                        debug_assert!(old.is_none());
                        self.tile_bytes += SharedMixedTile::charge(v.len());
                        tag
                    }
                }
            };
            tiles.push((key, tag));
        }
        let tiles = tiles.into_boxed_slice();
        self.tile_bytes += tiles.len() * std::mem::size_of::<CachedTileWitness>();
        tiles
    }

    fn resolve(
        &mut self,
        original_index: usize,
        triangle: &RefinementTriangle,
        frost: &FrostSurface,
        cap: usize,
        preserve: [bool; 3],
        later_priority: &[usize],
    ) -> Result<ExactRefinement, RefinementError> {
        let (shared,reused)=self.resolve_shared(original_index,triangle,frost,cap,preserve,later_priority, |key| frost.tile_state(key))?;
        let mut exact=(*shared).clone();
        exact.reused=reused;
        Ok(exact)
    }
    // A native intermediate candidate needs only the validated fragment
    // metadata. Reuse an immutable Arc rather than cloning its full mesh
    // on every Work retry. The cache's payload limit is still charged once.
    fn resolve_shared<'a>(
        &mut self,original_index:usize,triangle:&RefinementTriangle,frost:&FrostSurface,
        cap:usize,preserve:[bool;3],later_priority:&[usize],
        mut tile_state: impl FnMut(FrostTileKey) -> Option<Option<&'a FrostTileState>>,
    )->Result<(Arc<ExactRefinement>,bool),RefinementError> {
        if let Some(entry) = self.entries.get(&original_index) {
            if entry.matches_lookup(triangle, frost, preserve, &self.mixed_tiles, &mut tile_state) {
                return Ok((entry.exact.clone(),true));
            }
        }
        // Never allow an invalid witness to masquerade as an exact result.
        self.remove(original_index);
        let mut exact = refine_exact(triangle, frost, cap, preserve)?;
        // The historical retained Vec clone charged exactly the element
        // count, not the builder's spare capacity. Preserve that admission/
        // eviction budget without cloning a second fragment.
        exact.mesh.vertices=exact.mesh.vertices.into_boxed_slice().into_vec();
        exact.mesh.indices=exact.mesh.indices.into_boxed_slice().into_vec();
        let exact = Arc::new(exact);
        let mut keys = BTreeSet::new();
        for r in triangle.shoulder_rects()? {
            let (x0, x1, y0, y1) = r.tile_bounds(frost.tile_edge());
            for x in x0..=x1 {
                for y in y0..=y1 {
                    keys.insert(FrostTileKey { face: r.face, x, y });
                }
            }
        }
        // Borrow the current authoritative bytes until the fit decision;
        // do not allocate a duplicate raw tile payload for a rejected row.
        let refs = keys
            .into_iter()
            .map(|key| {
                tile_state(key)
                    .map(|state| (key, state))
                    .ok_or(RefinementError::InvalidInput)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let cached = exact.clone();
        let vertices = cached.mesh.vertices.capacity();
        let indices = cached.mesh.indices.capacity();
        let fits = |this: &Self| {
            this.vertices + vertices <= MAX_REFINED_VERTICES
                && this.indices + indices <= MAX_REFINED_INDICES
                && this.entries.len() < MAX_CACHE_ENTRIES
                && this.additional_witness_bytes(&refs).is_some_and(|bytes| {
                    bytes <= MAX_CACHE_TILE_BYTES.saturating_sub(this.tile_bytes)
                })
        };
        // Eviction may free a shared last tile version, changing the precise
        // incremental charge. Recompute only after an actual row eviction.
        let mut fit = fits(self);
        if !fit {
            for &lower in later_priority.iter().rev() {
                if !self.entries.contains_key(&lower) {
                    continue;
                }
                self.remove(lower);
                fit = fits(self);
                if fit {
                    break;
                }
            }
        }
        if fit {
            let tiles = self.retain_witnesses(&refs);
            let bytes = tiles.len() * std::mem::size_of::<CachedTileWitness>();
            self.vertices += vertices;
            self.indices += indices;
            debug_assert!(self.tile_bytes <= MAX_CACHE_TILE_BYTES);
            self.entries.insert(
                original_index,
                CachedExactRefinement {
                    triangle: triangle.clone(),
                    preserve,
                    tiles,
                    exact: cached,
                    bytes,
                },
            );
        }
        Ok((exact,false))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DepthRect {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    depth: u8,
}
// A short physical shoulder is independent of the chart orientation. Search
// adjacent cube faces too: two refined triangles see the same lower-cell
// field at a seam, without adding a second FrostSurface or changing cell IDs.
const BEVEL_REGION_BIN_EDGE: u32 = 16;
const MAX_BEVEL_PADDING: u32 = 128;
const MAX_BEVEL_CHECKS: usize = 2_000_000;

fn depth_rectangles(
    r: FrostCellRect,
    frost: &FrostSurface,
) -> Result<Vec<DepthRect>, RefinementError> {
    let edge = frost.tile_edge();
    if edge == 0
        || r.x0 >= r.x1
        || r.y0 >= r.y1
        || r.x1 > frost.face_resolution()
        || r.y1 > frost.face_resolution()
    {
        return Err(RefinementError::InvalidInput);
    }
    let mut active: BTreeMap<(u32, u32, u8), DepthRect> = BTreeMap::new();
    let mut rects = Vec::new();
    // Borrow one x tile-band at a time. Every row still takes the identical
    // transitions in identical key order, but adjacent rows do not repeat
    // the same compact Morton/interval or mixed-leaf lookup.
    let tx0 = r.x0 / edge;
    let tx1 = (r.x1 - 1) / edge;
    let mut band = Vec::new();
    let mut band_y = None;
    for y in r.y0..r.y1 {
        let ty = y / edge;
        if band_y != Some(ty) {
            band.clear();
            for tx in tx0..=tx1 {
                band.push(frost.tile_state(FrostTileKey { face: r.face, x: tx, y: ty })
                    .ok_or(RefinementError::InvalidInput)?);
            }
            band_y = Some(ty);
        }
        let mut next = BTreeMap::new();
        let mut x0 = r.x0;
        let mut previous = None;
        let mut transition = |x: u32, depth: Option<u8>| {
            if depth != previous {
                if let Some(depth) = previous {
                    let key = (x0, x, depth);
                    let mut rect = active.remove(&key).unwrap_or(DepthRect {
                        x0,
                        x1: x,
                        y0: y,
                        y1: y + 1,
                        depth,
                    });
                    rect.y1 = y + 1;
                    next.insert(key, rect);
                }
                x0 = x;
                previous = depth;
            }
        };
        // One authoritative query per intersecting tile-band. Absent and
        // certified-clear tiles are constant run spans, while only mixed
        // rows read bytes. Cross-tile equal-depth runs still merge exactly.
        // The logical scanned-cell budget is unchanged.
        let mut x = r.x0;
        while x < r.x1 {
            let tx = x / edge;
            let tx_start = tx * edge;
            let end = (tx_start + edge).min(r.x1);
            match band[(tx - tx0) as usize] {
                None => transition(x, Some(FULL_FROST)),
                Some(FrostTileState::Clear) => transition(x, Some(0)),
                Some(FrostTileState::Mixed(bytes)) => {
                    let row = (y % edge) * edge;
                    for col in x..end {
                        let depth = *bytes
                            .get((row + col - tx_start) as usize)
                            .ok_or(RefinementError::InvalidInput)?;
                        transition(col, Some(depth));
                    }
                }
            }
            x = end;
        }
        transition(r.x1, None);
        rects.extend(active.into_values());
        active = next;
    }
    rects.extend(active.into_values());
    Ok(rects)
}

fn direction_at(face: FrostFace, point: DVec2, n: u32) -> DVec3 {
    let uv = point * (2.0 / f64::from(n)) - DVec2::ONE;
    face.direction(uv.x, uv.y)
}
fn rect_corners(rect: DepthRect) -> [DVec2; 4] {
    let (x0, x1, y0, y1) = (
        rect.x0 as f64,
        rect.x1 as f64,
        rect.y0 as f64,
        rect.y1 as f64,
    );
    [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ]
}

#[derive(Clone, Copy)]
struct BevelRegion {
    face: FrostFace,
    rect: DepthRect,
    corners: [DVec3; 4],
}
impl BevelRegion {
    fn new(face: FrostFace, rect: DepthRect, n: u32) -> Self {
        Self {
            face,
            rect,
            corners: rect_corners(rect).map(|p| direction_at(face, p, n)),
        }
    }
    /// Euclidean distance on the reference sphere to the spherical cell
    /// rectangle. Its edges are minor great-circle arcs, so the closest point
    /// on the edge is found by projecting onto its plane, then checking that
    /// it lies on the arc. Works identically when queried from either face.
    fn distance_m(self, dir: DVec3, n: u32, radius: f64) -> f64 {
        if let Some(p) = cell_coords(self.face, dir, n) {
            if p.x >= f64::from(self.rect.x0) - EPS
                && p.x <= f64::from(self.rect.x1) + EPS
                && p.y >= f64::from(self.rect.y0) - EPS
                && p.y <= f64::from(self.rect.y1) + EPS
            {
                return 0.;
            }
        }
        let mut distance = f64::INFINITY;
        for i in 0..4 {
            let a = self.corners[i];
            let b = self.corners[(i + 1) % 4];
            distance = distance.min(a.distance(dir)).min(b.distance(dir));
            if let Some(normal) = a.cross(b).try_normalize() {
                if let Some(q) = (dir - normal * dir.dot(normal)).try_normalize() {
                    if a.cross(q).dot(normal) >= -1e-12 && q.cross(b).dot(normal) >= -1e-12 {
                        distance = distance.min(q.distance(dir));
                    }
                }
            }
        }
        distance * radius
    }
}

struct BevelField {
    width_m: f64,
    n: u32,
    radius_m: f64,
    lowers: Vec<BevelRegion>,
    lower_bins: BTreeMap<FrostFace, BTreeMap<u32, BTreeMap<u32, Vec<usize>>>>,
    shoulder: round::Shoulder,
    checks: usize,
}
impl BevelField {
    fn add_lower(&mut self, lower: BevelRegion) -> Result<(), RefinementError> {
        // The rectangles partition disjoint, scanned canonical cells. Thus
        // both region count and total bin memberships are <= the fixed cell
        // budget; no arbitrary 512-region cutoff on a legitimate contour.
        if self.lowers.len() >= MAX_REFINEMENT_CELLS {
            return Err(RefinementError::ComplexityLimit);
        }
        let id = self.lowers.len();
        let r = lower.rect;
        for x in r.x0 / BEVEL_REGION_BIN_EDGE..=(r.x1 - 1) / BEVEL_REGION_BIN_EDGE {
            for y in r.y0 / BEVEL_REGION_BIN_EDGE..=(r.y1 - 1) / BEVEL_REGION_BIN_EDGE {
                self.lower_bins
                    .entry(lower.face)
                    .or_default()
                    .entry(x)
                    .or_default()
                    .entry(y)
                    .or_default()
                    .push(id);
            }
        }
        self.lowers.push(lower);
        Ok(())
    }

    /// The same conservative spherical reach as the original narrow phase,
    /// but only visit bins which could contain a rectangle within it.
    fn affects(&mut self, face: FrostFace, rect: DepthRect) -> Result<bool, RefinementError> {
        if self.lowers.is_empty() {
            return Ok(false);
        }
        // Every canonical non-full rectangle (and every recursive child of
        // it) is already covered by its own registered lower region. The
        // original radius predicate necessarily succeeds at distance zero.
        if rect.depth < FULL_FROST {
            return Ok(true);
        }
        let corners = rect_corners(rect).map(|p| direction_at(face, p, self.n));
        let center = direction_at(
            face,
            (DVec2::new(rect.x0 as f64, rect.y0 as f64)
                + DVec2::new(rect.x1 as f64, rect.y1 as f64))
                * 0.5,
            self.n,
        );
        // The spherical image of a chart rectangle is the normalized
        // positive cone of its four corner directions. Since all corners
        // lie in the same hemisphere about center, the minimum dot product
        // with center occurs at a corner (normalizing a convex combination
        // can only increase that positive dot product). The farthest chord
        // is therefore bounded by the maximum corner distance itself, not
        // twice that distance. Triangle inequality then adds kernel radius.
        // Keep a small numerical guard in metres. This only removes false
        // positive subdivisions; any lower deposit that can reach the
        // rectangle still activates exact refinement.
        let reach = corners
            .iter()
            .map(|&p| p.distance(center) * self.radius_m)
            .fold(0., f64::max)
            + self.width_m
            + 1e-8;
        // Count actual bin and region visits, not the whole scene for every
        // leaf. The exact distance predicate and scalar reconstruction are
        // unchanged. No bin miss is allowed to suppress an actual region.
        let available = MAX_BEVEL_CHECKS.saturating_sub(self.checks);
        let mut spent = 0usize;
        let result = (|| {
            let mut seen = BTreeSet::new();
            for lower_face in FrostFace::ALL {
                let Some((x0, x1, y0, y1)) =
                    bevel_cap_bins(lower_face, center, reach / self.radius_m, self.n)
                else {
                    continue;
                };
                let Some(rows) = self.lower_bins.get(&lower_face) else {
                    continue;
                };
                for (_, columns) in rows.range(x0..=x1) {
                    spent = spent.saturating_add(1);
                    if spent > available {
                        return Err(RefinementError::ComplexityLimit);
                    }
                    for (_, ids) in columns.range(y0..=y1) {
                        spent = spent.saturating_add(1);
                        if spent > available {
                            return Err(RefinementError::ComplexityLimit);
                        }
                        for &id in ids {
                            spent = spent.saturating_add(1);
                            if spent > available {
                                return Err(RefinementError::ComplexityLimit);
                            }
                            if !seen.insert(id) {
                                continue;
                            }
                            if self.lowers[id].distance_m(center, self.n, self.radius_m) <= reach {
                                return Ok(true);
                            }
                        }
                    }
                }
            }
            Ok(false)
        })();
        self.checks = self.checks.saturating_add(spent);
        result
    }
}

/// Conservative chart interval for every unit vector q with
/// |q-center| <= chord and q owned by the requested cube chart. On that
/// chart a_q >= 1/sqrt(3), and
/// |u(q)-u(c)| = |(q_u-c_u)-u(c)(a_q-a_c)| / a_q.
/// Hence sqrt(3)*(1+|u(c)|)*chord bounds each ratio-coordinate difference.
/// Add one grid cell for touching boundaries and floating-point roundoff.
fn bevel_cap_bins(
    face: FrostFace,
    center: DVec3,
    chord: f64,
    n: u32,
) -> Option<(u32, u32, u32, u32)> {
    let a = face_denom(face, center);
    let chart_min = 1.0 / 3.0_f64.sqrt();
    if chord + a < chart_min - 1e-12 {
        return None;
    }
    let max_bin = (n - 1) / BEVEL_REGION_BIN_EDGE;
    let Some(uv) = raw_face_uv(face, center) else {
        return Some((0, max_bin, 0, max_bin));
    };
    let extent = (DVec2::ONE + uv.abs()) * (3.0_f64.sqrt() * chord + 1e-12);
    let lo = uv - extent;
    let hi = uv + extent;
    if lo.x > 1. || lo.y > 1. || hi.x < -1. || hi.y < -1. {
        return None;
    }
    let bins = |lo: f64, hi: f64| {
        let start = (((lo.clamp(-1., 1.) + 1.) * 0.5 * n as f64).floor() as u32)
            .saturating_sub(1)
            .min(n - 1)
            / BEVEL_REGION_BIN_EDGE;
        let end = (((hi.clamp(-1., 1.) + 1.) * 0.5 * n as f64).ceil() as u32).min(n - 1)
            / BEVEL_REGION_BIN_EDGE;
        (start, end)
    };
    let (x0, x1) = bins(lo.x, hi.x);
    let (y0, y1) = bins(lo.y, hi.y);
    Some((x0, x1, y0, y1))
}

fn bevel_search_rects(t: &RefinementTriangle) -> Result<Vec<FrostCellRect>, RefinementError> {
    // Derivative of the gnomonic projection is bounded on and immediately
    // beyond its chart. Use a generous 4x margin, in cells, for the 15cm
    // physical width and search up to all six charts for exact cube seams.
    let padding = (4.0 * t.nominal_thickness_m.max(round::R) * f64::from(t.face_resolution)
        / (2.0 * t.radius_m))
        .ceil() as u32
        + 2;
    if padding > MAX_BEVEL_PADDING {
        return Err(RefinementError::ComplexityLimit);
    }
    let mut out = Vec::new();
    let n = f64::from(t.face_resolution);
    let p = f64::from(padding);
    for face in FrostFace::ALL {
        let points = t
            .source
            .map(|v| raw_face_uv(face, v.direction).map(|uv| (uv + DVec2::ONE) * (0.5 * n)));
        let [Some(a), Some(b), Some(c)] = points else {
            continue;
        };
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        if lo.x > n + p || lo.y > n + p || hi.x < -p || hi.y < -p {
            continue;
        }
        if let Ok(r) = FrostCellRect::bounds(face, &[a, b, c], t.face_resolution, padding) {
            out.push(r);
        }
    }
    if !out.iter().any(|r| r.face == t.cell_rect.face) {
        return Err(RefinementError::InvalidInput);
    }
    Ok(out)
}

// Every fine leaf boundary is cut at *all* integer canonical grid-line
// intersections, including coarse source triangle edges. Adaptive rectangle
// partitions can therefore never leave a curved-height hanging point on a
// longer independently tessellated chord. Across cube seams neighbouring
// charts agree on integer edge samples (possibly reversed or axis-swapped).
// Preserved coarse edges still interpolate the exact original shell chord.
const STITCH_EPS_CELL: f64 = 1e-7;
fn stitched_boundary(poly: &[DVec2]) -> Result<Vec<DVec2>, RefinementError> {
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let ab = b - a;
        let len = ab.length();
        if !len.is_finite() {
            return Err(RefinementError::InvalidInput);
        }
        if len <= EPS {
            continue;
        }
        out.push(a);
        let mut crossings = Vec::<(f64, usize, f64)>::new();
        for axis in 0..2 {
            if ab[axis].abs() <= EPS {
                continue;
            }
            let lo = a[axis].min(b[axis]).ceil() as i64;
            let hi = a[axis].max(b[axis]).floor() as i64;
            if hi < lo {
                continue;
            }
            if hi.saturating_sub(lo) as usize > MAX_REFINED_VERTICES {
                return Err(RefinementError::ComplexityLimit);
            }
            for k in lo..=hi {
                let t = (k as f64 - a[axis]) / ab[axis];
                if t * len > STITCH_EPS_CELL && (1. - t) * len > STITCH_EPS_CELL {
                    crossings.push((t, axis, k as f64));
                }
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if out.len() + crossings.len() > MAX_REFINED_VERTICES {
            return Err(RefinementError::ComplexityLimit);
        }
        let mut k = 0;
        while k < crossings.len() {
            let (t, axis, value) = crossings[k];
            let mut point = axis_intersection(a, b, axis, value);
            k += 1;
            // A shared integer-grid corner may be encountered from both
            // axes. Keep the two known plane coordinates exactly.
            while k < crossings.len() && (crossings[k].0 - t).abs() * len <= STITCH_EPS_CELL {
                let (_, other_axis, other_value) = crossings[k];
                point[other_axis] = other_value;
                k += 1;
            }
            out.push(point);
        }
    }
    Ok(out)
}

// The old fan appended three/four new vertices for every clipped face.
// Intern *identical complete vertex attributes* within this triangle only.
// Do not merge approximately equal positions, seam normals, or water labels.
type VertexKey = [u64; 12];
fn exact_vertex_key(v: &SurfaceVertex) -> VertexKey {
    let water = match v.water_kind {
        crate::terrain::WaterKind::Dry => 0,
        crate::terrain::WaterKind::Wetland => 1,
        crate::terrain::WaterKind::Lake => 2,
    };
    [
        v.body_position.x.to_bits(),
        v.body_position.y.to_bits(),
        v.body_position.z.to_bits(),
        v.body_normal.x.to_bits(),
        v.body_normal.y.to_bits(),
        v.body_normal.z.to_bits(),
        v.direction.x.to_bits(),
        v.direction.y.to_bits(),
        v.direction.z.to_bits(),
        u64::from(v.uv0[0].to_bits()) | (u64::from(v.uv0[1].to_bits()) << 32),
        v.support_elevation_m.to_bits(),
        u64::from(v.moisture.to_bits()) | (water << 32),
    ]
}

fn intern_exact_vertex(
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
    vertex: SurfaceVertex,
) -> Result<u32, RefinementError> {
    let key = exact_vertex_key(&vertex);
    if let Some(&index) = intern.get(&key) {
        return Ok(index);
    }
    if out.mesh.vertices.len() >= MAX_REFINED_VERTICES {
        return Err(RefinementError::ComplexityLimit);
    }
    let index = out.mesh.vertices.len() as u32;
    out.mesh.vertices.push(vertex);
    intern.insert(key, index);
    Ok(index)
}

// Only an entirely positive quadrilateral may drop the interior fan
// vertex. Its original center must lie on the proposed diagonal in the
// canonical projection, and replacing that center by interpolation on the
// diagonal must satisfy the following strict body-space error bounds.
// Boundary samples and the actual opaque level-set footprint stay identical.
// Render geometry, not canonical frost. The original boundary and all
// zero crossings are retained. The maximum sub-millimetre center deviation
// is 0.1% of the nominal 15cm coat; the normal chord is <0.5 degrees.
// Steep and partially clipped cells still use the original fan.
const MAX_SIMPLIFIED_CENTER_ERROR_M: f64 = 0.00015;
const MAX_SIMPLIFIED_NORMAL_ERROR: f64 = 0.008;
const MAX_SIMPLIFIED_DEPTH_RANGE: f64 = 0.05;
#[derive(Clone, Copy)]
struct PositiveQuadTolerance {
    position_m: f64,
    normal: f64,
    depth_range: f64,
    uv: f64,
    moisture: f64,
    coarsen_patches: bool,
    patch_position_m: f64,
    patch_normal: f64,
    coarse_visual_blocks: bool,
}
const ADAPTIVE_QUAD_TOLERANCE: PositiveQuadTolerance = PositiveQuadTolerance {
    position_m: MAX_SIMPLIFIED_CENTER_ERROR_M,
    normal: MAX_SIMPLIFIED_NORMAL_ERROR,
    depth_range: MAX_SIMPLIFIED_DEPTH_RANGE,
    uv: 5e-7,
    moisture: 1e-6,
    coarsen_patches: true,
    patch_position_m: MAX_SIMPLIFIED_CENTER_ERROR_M,
    patch_normal: MAX_SIMPLIFIED_NORMAL_ERROR,
    coarse_visual_blocks: false,
};
// Native visual A/B only. The default remains the approved strict interior
// witness, and the original single-cell quad tolerances never change.
const PREVIEW_PATCH_POSITION_M: f64 = 0.00045;
const PREVIEW_PATCH_NORMAL: f64 = 0.015;
const PREVIEW_INTERIOR_TOLERANCE: PositiveQuadTolerance = PositiveQuadTolerance {
    patch_position_m: PREVIEW_PATCH_POSITION_M,
    patch_normal: PREVIEW_PATCH_NORMAL,
    ..ADAPTIVE_QUAD_TOLERANCE
};
// User-approved lower visual tessellation, independently of canonical depth
// byte runs. Only a strictly interior fan with all old fine sample signs
// and geometric witnesses satisfied uses these tolerances. Source edges and
// rejected candidate blocks stay on the original strict recipe.
const COARSE_VISUAL_BLOCK_EDGE: u32 = 8;
const COARSE_VISUAL_POSITION_M: f64 = 0.02;
const COARSE_VISUAL_NORMAL: f64 = 0.65;
const COARSE_VISUAL_TOLERANCE: PositiveQuadTolerance = PositiveQuadTolerance {
    coarse_visual_blocks: true,
    patch_position_m: COARSE_VISUAL_POSITION_M,
    patch_normal: COARSE_VISUAL_NORMAL,
    ..ADAPTIVE_QUAD_TOLERANCE
};
fn process_quad_tolerance() -> PositiveQuadTolerance {
    // Freeze the selection for the entire process: all exact caches and
    // asynchronously generated meshes use the same visual recipe throughout
    // their lifetime. Unknown/unset mode remains the existing strict recipe.
    static MODE: std::sync::OnceLock<PositiveQuadTolerance> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var_os("FOREST_SNOW_INTERIOR").as_deref() {
        Some(v) if v == "adaptive-grid-8" => {
            eprintln!("FOREST_SNOW_INTERIOR_MODE adaptive-grid-8 real visual raster with shared adaptive contour edges");
            COARSE_VISUAL_TOLERANCE
        }
        Some(v) if v == "preview-045" => {
            eprintln!("FOREST_SNOW_INTERIOR_MODE preview-045 positive interior only max_position_m=0.00045 max_normal_chord=0.015");
            PREVIEW_INTERIOR_TOLERANCE
        }
        _ => ADAPTIVE_QUAD_TOLERANCE,
    })
}
#[cfg(test)]
const BASELINE_PATCH_TOLERANCE: PositiveQuadTolerance = PositiveQuadTolerance {
    coarsen_patches: false,
    ..ADAPTIVE_QUAD_TOLERANCE
};
#[cfg(test)]
const PREVIOUS_QUAD_TOLERANCE: PositiveQuadTolerance = PositiveQuadTolerance {
    position_m: 1e-5,
    normal: 1e-5,
    depth_range: 0.005,
    uv: 2e-7,
    moisture: 2e-7,
    coarsen_patches: false,
    patch_position_m: 1e-5,
    patch_normal: 1e-5,
    coarse_visual_blocks: false,
};
const MAX_SHOULDER_SAMPLE_CACHE: usize = 131_072;
type ShoulderSamples = RefCell<HashMap<[u64; 2], round::Sample>>;

fn cached_shoulder_sample(
    cache: &ShoulderSamples,
    f: &BevelField,
    face: FrostFace,
    p: DVec2,
) -> round::Sample {
    // All samples in this per-triangle cache use the same chart, immutable
    // canonical terrain and lower-cell field. Exact bit keys deliberately
    // avoid approximating a display contour or a shared seam.
    let key = [p.x.to_bits(), p.y.to_bits()];
    if let Some(value) = cache.borrow().get(&key).copied() {
        return value;
    }
    let value = f.shoulder.at(direction_at(face, p, f.n) * f.radius_m);
    let mut entries = cache.borrow_mut();
    if entries.len() < MAX_SHOULDER_SAMPLE_CACHE {
        entries.insert(key, value);
    }
    value
}

fn fine_surface_vertex(
    triangle: &RefinementTriangle,
    rect: DepthRect,
    p: DVec2,
    h: f64,
    slope: DVec3,
    preserve: [bool; 3],
) -> Result<SurfaceVertex, RefinementError> {
    let mut v = triangle.refined_vertex(p, rect.depth, h * 255., preserve)?;
    if h > 0. && h < 1. {
        let tangent = slope - v.body_normal * slope.dot(v.body_normal);
        let tilt = (tangent * (0.38 * triangle.nominal_thickness_m)).clamp_length_max(0.30);
        v.body_normal = (v.body_normal - tilt).normalize_or(v.body_normal);
    }
    Ok(v)
}

fn try_simplified_positive_quad(
    triangle: &RefinementTriangle,
    rect: DepthRect,
    boundary: &[DVec2],
    center: DVec2,
    center_value: round::Sample,
    sample: impl Fn(DVec2) -> round::Sample,
    tolerance: PositiveQuadTolerance,
    preserve: [bool; 3],
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
) -> Result<bool, RefinementError> {
    if boundary.len() != 4 || center_value.level <= 0. {
        return Ok(false);
    }
    let values = [
        sample(boundary[0]),
        sample(boundary[1]),
        sample(boundary[2]),
        sample(boundary[3]),
    ];
    if values.iter().any(|v| v.level <= 0.) {
        return Ok(false);
    }
    let low = values
        .iter()
        .map(|v| v.depth)
        .fold(center_value.depth, f64::min);
    let high = values
        .iter()
        .map(|v| v.depth)
        .fold(center_value.depth, f64::max);
    if high - low > tolerance.depth_range {
        return Ok(false);
    }
    let cv = fine_surface_vertex(
        triangle,
        rect,
        center,
        center_value.depth,
        center_value.slope,
        preserve,
    )?;
    let v = [
        fine_surface_vertex(
            triangle,
            rect,
            boundary[0],
            values[0].depth,
            values[0].slope,
            preserve,
        )?,
        fine_surface_vertex(
            triangle,
            rect,
            boundary[1],
            values[1].depth,
            values[1].slope,
            preserve,
        )?,
        fine_surface_vertex(
            triangle,
            rect,
            boundary[2],
            values[2].depth,
            values[2].slope,
            preserve,
        )?,
        fine_surface_vertex(
            triangle,
            rect,
            boundary[3],
            values[3].depth,
            values[3].slope,
            preserve,
        )?,
    ];
    if v.iter().any(|p| p.water_kind != cv.water_kind) {
        return Ok(false);
    }
    for (a, b, triangles) in [
        (0, 2, [[0usize, 1, 2], [0, 2, 3]]),
        (1, 3, [[0usize, 1, 3], [1, 2, 3]]),
    ] {
        let diagonal = boundary[b] - boundary[a];
        let q = (center - boundary[a]).dot(diagonal) / diagonal.length_squared();
        if !(0.0..=1.0).contains(&q) || center.distance(boundary[a] + diagonal * q) > 1e-9 {
            continue;
        }
        let pos_delta = v[b].body_position - v[a].body_position;
        let t = (cv.body_position - v[a].body_position).dot(pos_delta) / pos_delta.length_squared();
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let position_error = cv
            .body_position
            .distance(v[a].body_position + pos_delta * t);
        let normal_error = cv
            .body_normal
            .distance(v[a].body_normal.lerp(v[b].body_normal, t));
        let direction_error = cv
            .direction
            .distance(v[a].direction.lerp(v[b].direction, t));
        let uv_error = (0..2)
            .map(|i| {
                (f64::from(cv.uv0[i])
                    - (f64::from(v[a].uv0[i]) * (1. - t) + f64::from(v[b].uv0[i]) * t))
                    .abs()
            })
            .fold(0., f64::max);
        let elevation_error = (cv.support_elevation_m
            - (v[a].support_elevation_m * (1. - t) + v[b].support_elevation_m * t))
            .abs();
        let moisture_error = (f64::from(cv.moisture)
            - (f64::from(v[a].moisture) * (1. - t) + f64::from(v[b].moisture) * t))
            .abs();
        if position_error > tolerance.position_m
            || normal_error > tolerance.normal
            || direction_error > 1e-9
            || uv_error > tolerance.uv
            || elevation_error > tolerance.position_m
            || moisture_error > tolerance.moisture
        {
            continue;
        }
        // The original four triangles have the same vertices and edges as
        // these two triangles subdivided at center. The only omitted
        // vertex is bounded against that very diagonal; no contour point,
        // zero crossing, or canonical area changes.
        if out.mesh.indices.len() + 6 > MAX_REFINED_INDICES {
            return Err(RefinementError::ComplexityLimit);
        }
        let mut ids = [0u32; 4];
        for i in 0..4 {
            ids[i] = intern_exact_vertex(out, intern, v[i])?;
        }
        for tri in triangles {
            out.mesh.indices.extend(tri.map(|i| ids[i]));
        }
        out.simplified_positive_quads += 1;
        out.max_simplified_center_error_m = out.max_simplified_center_error_m.max(position_error);
        out.max_simplified_normal_error = out.max_simplified_normal_error.max(normal_error);
        return Ok(true);
    }
    Ok(false)
}

// A strictly positive *interior* rectangle can retain every stitched
// perimeter point, yet discard its fine internal subdivision. This is not
// contour approximation: all original subpatch vertices (every integer grid
// junction and every possible recursively generated center) and the new
// center must remain positive. No clipped/zero edge is admitted here.
// A common affine attribute reference bounds both old and new piecewise
// linear meshes everywhere: each vertex must lie within half the tolerance
// of that reference; convexity + triangle inequality bounds the difference
// over their entire shared chart region, even where triangulations cross.
fn try_positive_interior_patch(
    triangle: &RefinementTriangle,
    rect: DepthRect,
    poly: &[DVec2],
    sample: impl Fn(DVec2) -> round::Sample,
    tolerance: PositiveQuadTolerance,
    preserve: [bool; 3],
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
) -> Result<bool, RefinementError> {
    let (w, h) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
    if !tolerance.coarsen_patches
        || !(3..=16).contains(&w)
        || !(3..=16).contains(&h)
        || w * h < 16
        || poly.len() != 4
    {
        return Ok(false);
    }
    let corners = rect_corners(rect);
    if !corners.iter().all(|&p| triangle.barycentric(p).is_some())
        || (polygon_area(poly).abs() - f64::from(w * h)).abs() > 1e-8
    {
        return Ok(false);
    }
    let vertex = |p: DVec2| -> Result<Option<SurfaceVertex>, RefinementError> {
        let s = sample(p);
        if s.level <= 0. {
            return Ok(None);
        }
        Ok(Some(fine_surface_vertex(
            triangle, rect, p, s.depth, s.slope, preserve,
        )?))
    };
    let [Some(a), Some(b), _, Some(c)] = [
        vertex(corners[0])?,
        vertex(corners[1])?,
        None,
        vertex(corners[3])?,
    ] else {
        return Ok(false);
    };
    let mut max_position: f64 = 0.;
    let mut max_normal: f64 = 0.;
    let mut check = |p: DVec2, v: SurfaceVertex| -> bool {
        let d = (p - corners[0]) / DVec2::new(f64::from(w), f64::from(h));
        let affine3 = |a: DVec3, b: DVec3, c: DVec3| a + (b - a) * d.x + (c - a) * d.y;
        let affine = |a: f64, b: f64, c: f64| a + (b - a) * d.x + (c - a) * d.y;
        let pe =
            v.body_position
                .distance(affine3(a.body_position, b.body_position, c.body_position));
        let ne = v
            .body_normal
            .distance(affine3(a.body_normal, b.body_normal, c.body_normal));
        let de = v
            .direction
            .distance(affine3(a.direction, b.direction, c.direction));
        let ee = (v.support_elevation_m
            - affine(
                a.support_elevation_m,
                b.support_elevation_m,
                c.support_elevation_m,
            ))
        .abs();
        let me = (f64::from(v.moisture)
            - affine(
                f64::from(a.moisture),
                f64::from(b.moisture),
                f64::from(c.moisture),
            ))
        .abs();
        let ue = (0..2)
            .map(|i| {
                (f64::from(v.uv0[i])
                    - affine(
                        f64::from(a.uv0[i]),
                        f64::from(b.uv0[i]),
                        f64::from(c.uv0[i]),
                    ))
                .abs()
            })
            .fold(0., f64::max);
        max_position = max_position.max(pe);
        max_normal = max_normal.max(ne);
        v.water_kind == a.water_kind
            && pe <= tolerance.patch_position_m * 0.5
            && ne <= tolerance.patch_normal * 0.5
            && de <= 0.5e-9
            && ee <= tolerance.position_m * 0.5
            && me <= tolerance.moisture * 0.5
            && ue <= tolerance.uv * 0.5
    };
    // Check early at center and the opposite corner; strongly curved or
    // thawed blocks exit before scanning the interior. Verify every integer
    // junction and every possible original binary split center, rather than
    // evaluating unrelated half-grid positions that the old mesh never used.
    let center = (corners[0] + corners[2]) * 0.5;
    let Some(cv) = vertex(center)? else {
        return Ok(false);
    };
    let Some(opposite) = vertex(corners[2])? else {
        return Ok(false);
    };
    if !check(center, cv) || !check(corners[2], opposite) {
        return Ok(false);
    }
    let mut vertices = HashMap::new();
    for y in 0..=h {
        for x in 0..=w {
            let p = corners[0] + DVec2::new(f64::from(x), f64::from(y));
            let Some(v) = vertex(p)? else {
                return Ok(false);
            };
            if !check(p, v) {
                return Ok(false);
            }
            if x == 0 || y == 0 || x == w || y == h {
                vertices.insert([p.x.to_bits(), p.y.to_bits()], v);
            }
        }
    }
    let mut pending = vec![rect];
    while let Some(r) = pending.pop() {
        let corners = rect_corners(r);
        let p = (corners[0] + corners[2]) * 0.5;
        if p.x.fract() != 0. || p.y.fract() != 0. {
            let Some(v) = vertex(p)? else {
                return Ok(false);
            };
            if !check(p, v) {
                return Ok(false);
            }
        }
        let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
        // Same deterministic split rule as emit_rect. This covers every
        // possible old leaf, including a coarse unaffected child that stops
        // early. Integer centers were already tested above.
        if w >= h && w > 1 {
            let m = r.x0 + w / 2;
            pending.extend([DepthRect { x1: m, ..r }, DepthRect { x0: m, ..r }]);
        } else if h > 1 {
            let m = r.y0 + h / 2;
            pending.extend([DepthRect { y1: m, ..r }, DepthRect { y0: m, ..r }]);
        }
    }
    let boundary = stitched_boundary(poly)?;
    // A mathematically full integer rectangle has precisely these original
    // seam points. Reject instead of approximate any numerical discrepancy.
    if boundary.len() != 2 * (w + h) as usize
        || boundary
            .iter()
            .any(|p| !vertices.contains_key(&[p.x.to_bits(), p.y.to_bits()]))
    {
        return Ok(false);
    }
    if out.mesh.indices.len() + 3 * boundary.len() > MAX_REFINED_INDICES {
        return Err(RefinementError::ComplexityLimit);
    }
    let middle = intern_exact_vertex(out, intern, cv)?;
    let mut ids = Vec::with_capacity(boundary.len());
    for p in &boundary {
        ids.push(intern_exact_vertex(
            out,
            intern,
            vertices[&[p.x.to_bits(), p.y.to_bits()]],
        )?);
    }
    for i in 0..ids.len() {
        let prev = (i + ids.len() - 1) % ids.len();
        out.mesh.indices.extend([ids[prev], ids[i], middle]);
    }
    out.simplified_positive_patches += 1;
    // Report the proven old/new maximum, not merely each vertex's distance
    // to the common reference. This stays within the selected interior bound.
    out.max_simplified_center_error_m = out.max_simplified_center_error_m.max(2. * max_position);
    out.max_simplified_normal_error = out.max_simplified_normal_error.max(2. * max_normal);
    Ok(true)
}

// Coarse *visual* raster, independent of the authoritative equal-byte runs.
// Merge actual unaffected blocks before meshing; all affected blocks retain
// their own real rounded field. Canonical full-resolution scan is unchanged.
fn coarse_visual_rects(
    triangle: &RefinementTriangle,
    field: &mut BevelField,
    edge: u32,
) -> Result<Vec<(DepthRect, bool)>, RefinementError> {
    let r = triangle.cell_rect;
    let mut result = Vec::new();
    let mut active = BTreeMap::<(u32, u32), DepthRect>::new();
    let mut y = r.y0 / edge * edge;
    while y < r.y1 {
        let y1 = (y + edge).min(triangle.face_resolution);
        let mut next = BTreeMap::new();
        let mut start = None;
        let mut x = r.x0 / edge * edge;
        let end =
            r.x1.div_ceil(edge)
                .saturating_mul(edge)
                .min(triangle.face_resolution);
        while x <= end {
            let x1 = (x + edge).min(triangle.face_resolution);
            let rect = DepthRect {
                x0: x,
                x1,
                y0: y,
                y1,
                depth: FULL_FROST,
            };
            let inside = x < end
                && polygon_area(&clip_rect(
                    &triangle.cell_triangle,
                    f64::from(x),
                    f64::from(x1),
                    f64::from(y),
                    f64::from(y1),
                ))
                .abs()
                    > EPS;
            let affected = inside && field.affects(r.face, rect)?;
            // Outside the source triangle may join a full run, because
            // the final polygon is clipped back to that exact triangle.
            // Breaking full runs at every diagonal boundary row would
            // otherwise create hundreds of pointless pristine strips.
            if x == end || affected {
                if let Some(x0) = start.take() {
                    let mut q = active.remove(&(x0, x)).unwrap_or(DepthRect {
                        x0,
                        x1: x,
                        y0: y,
                        y1,
                        depth: FULL_FROST,
                    });
                    q.y1 = y1;
                    next.insert((x0, x), q);
                }
                if affected {
                    result.push((rect, true));
                }
            } else if start.is_none() {
                start = Some(x);
            }
            if x == end {
                break;
            }
            x = x1;
        }
        result.extend(active.into_values().map(|r| (r, false)));
        active = next;
        y = y1;
    }
    result.extend(active.into_values().map(|r| (r, false)));
    Ok(result)
}
fn visual_source_edge(t: &RefinementTriangle, p: DVec2) -> bool {
    t.barycentric(p)
        .is_some_and(|w| w.iter().any(|v| v.abs() <= 1e-8))
}
fn visual_needs_split(a: round::Sample, b: round::Sample, m: round::Sample, nominal: f64) -> bool {
    let predicted = (a.level + b.level) * 0.5;
    // Same deterministic rule on either side of the common edge. Actual
    // near-zero curvature/hidden transitions and positive depth changes
    // refine locally; smoothly positive and fully clear spans stay coarse.
    (predicted > 0.) != (m.level > 0.)
        || (m.depth - (a.depth + b.depth) * 0.5).abs() * nominal > 0.010
        || ((a.level > 0.) != (b.level > 0.) && (m.level - predicted).abs() > 0.05)
}
fn visual_split_edge(
    a: DVec2,
    b: DVec2,
    sample: &impl Fn(DVec2) -> round::Sample,
    nominal: f64,
    depth: u8,
    out: &mut Vec<DVec2>,
) {
    let m = (a + b) * 0.5;
    if depth < 2
        && a.distance(b) > 2. + EPS
        && visual_needs_split(sample(a), sample(b), sample(m), nominal)
    {
        visual_split_edge(a, m, sample, nominal, depth + 1, out);
        out.push(m);
        visual_split_edge(m, b, sample, nominal, depth + 1, out);
    }
}
fn coarse_visual_boundary(
    t: &RefinementTriangle,
    poly: &[DVec2],
    edge: u32,
    sample: &impl Fn(DVec2) -> round::Sample,
) -> Result<Vec<DVec2>, RefinementError> {
    let full = stitched_boundary(poly)?;
    let base: Vec<_> = full
        .into_iter()
        .filter(|p| {
            if poly.contains(p) {
                return true;
            }
            let aligned = |v: f64| v.fract() == 0. && (v as i64).rem_euclid(i64::from(edge)) == 0;
            if let Some(w) = t.barycentric(*p) {
                // Along a real *paired* source edge, the same global lattice
                // intersections are shared even when the triangle sees the edge
                // reversed or on another cube chart. Adaptive true field samples
                // between these knots are identical on both sides. Keeping every
                // old unit point here dominates dense whole-chunk geometry.
                if let Some(i) = w.iter().position(|v| v.abs() <= 1e-8) {
                    let a = t.cell_triangle[(i + 1) % 3];
                    let b = t.cell_triangle[(i + 2) % 3];
                    let d = b - a;
                    return if d.x.abs() <= EPS {
                        aligned(p.y)
                    } else if d.y.abs() <= EPS {
                        aligned(p.x)
                    } else {
                        aligned(p.x) || aligned(p.y)
                    };
                }
            }
            aligned(p.x) && aligned(p.y)
        })
        .collect();
    let mut out = Vec::new();
    for i in 0..base.len() {
        let a = base[i];
        let b = base[(i + 1) % base.len()];
        out.push(a);
        visual_split_edge(a, b, sample, t.nominal_thickness_m, 0, &mut out);
    }
    Ok(out)
}
fn visual_vertex(
    t: &RefinementTriangle,
    frost: &FrostSurface,
    rect: DepthRect,
    p: DVec2,
    h: f64,
    slope: DVec3,
    preserve: [bool; 3],
) -> Result<SurfaceVertex, RefinementError> {
    // The existing preserved coarse chord still validates actual canonical
    // bytes, including completely removed boundary samples; never fake a
    // full byte merely because this is a coarser visual lattice.
    let mut chord = preserve;
    let mut depth = FULL_FROST;
    if visual_source_edge(t, p) {
        let base = t.support_at(p).ok_or(RefinementError::InvalidInput)?;
        let actual = frost
            .frost_at(base.direction)
            .ok_or(RefinementError::InvalidInput)?;
        depth = actual;
        // A genuinely fully frozen sample on a source edge with both actual
        // current endpoints full must lie on the exact original *full* coarse
        // snow chord, even if the native caller opened that common edge for
        // another interval. Otherwise a selected but untouched triangle uses
        // interpolated-normal curvature while its opposite pristine triangle
        // remains a straight coarse chord. The selected/pristine seam then
        // cannot match despite no heat there. Do not retain any non-full byte
        // or actual non-full shoulder as full, and never override a genuine
        // external preserved mixed edge. Monotonic full current endpoints
        // also prove the retained prior full chord was unchanged.
        if actual == FULL_FROST && h == 1. {
            let bary = t.barycentric(p).ok_or(RefinementError::InvalidInput)?;
            for (edge, (a, b, opp)) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)].into_iter().enumerate() {
                if bary[opp].abs() <= 1e-8
                    && t.canonical_depth[a] == FULL_FROST
                    && t.canonical_depth[b] == FULL_FROST
                {
                    chord[edge] = true;
                }
            }
        }
    }
    fine_surface_vertex(t, DepthRect { depth, ..rect }, p, h, slope, chord)
}
fn visual_emit_fan_triangle(
    t: &RefinementTriangle,
    frost: &FrostSurface,
    rect: DepthRect,
    points: [DVec2; 3],
    values: [round::Sample; 3],
    sample: &impl Fn(DVec2) -> round::Sample,
    preserve: [bool; 3],
    affected: bool,
    depth: u8,
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
) -> Result<(), RefinementError> {
    let area = polygon_area(&points).abs();
    if area <= EPS {
        return Ok(());
    }
    let center = (points[0] + points[1] + points[2]) / 3.;
    // Real interior adaptive sample: keep the outer common edges unchanged.
    // This captures an actual little isolated clear/positive centre rather
    // than invent a giant triangle-shaped opening. Sparse mesh, not a second
    // thaw field. At most two bounded interior subdivisions per visual face.
    if affected && depth < 2 {
        let m = sample(center);
        let predicted = (values[0].level + values[1].level + values[2].level) / 3.;
        let h = (values[0].depth + values[1].depth + values[2].depth) / 3.;
        if (m.level > 0.) != (predicted > 0.)
            || (m.depth - h).abs() * t.nominal_thickness_m > COARSE_VISUAL_POSITION_M
        {
            for i in 0..3 {
                let j = (i + 1) % 3;
                visual_emit_fan_triangle(
                    t,
                    frost,
                    rect,
                    [points[i], points[j], center],
                    [values[i], values[j], m],
                    sample,
                    preserve,
                    affected,
                    depth + 1,
                    out,
                    intern,
                )?;
            }
            return Ok(());
        }
    }
    let mut cut = [(DVec2::ZERO, 0.); 4];
    let mut count = 0;
    round::clip(
        points,
        values,
        |a, b, t| a.lerp(b, t),
        |p, h| {
            cut[count] = (p, h);
            count += 1;
        },
    );
    let mut covered = 0.;
    if count >= 3 {
        if out.mesh.indices.len() + (count - 2) * 3 > MAX_REFINED_INDICES {
            return Err(RefinementError::ComplexityLimit);
        }
        let mut ids = [0u32; 4];
        for (i, &(p, h)) in cut[..count].iter().enumerate() {
            let slope = if h > 0. && h < 1. {
                sample(p).slope
            } else {
                DVec3::ZERO
            };
            ids[i] = intern_exact_vertex(
                out,
                intern,
                visual_vertex(t, frost, rect, p, h, slope, preserve)?,
            )?;
        }
        for i in 2..count {
            let piece = 0.5 * cross(cut[i - 1].0 - cut[0].0, cut[i].0 - cut[0].0).abs();
            if piece <= EPS {
                continue;
            }
            covered += piece;
            out.mesh.indices.extend([ids[0], ids[i - 1], ids[i]]);
        }
    }
    out.covered_projected_cells2 += covered;
    out.clear_projected_cells2 += (area - covered).max(0.);
    Ok(())
}
fn emit_coarse_visual_grid(
    t: &RefinementTriangle,
    frost: &FrostSurface,
    field: &mut BevelField,
    samples: &ShoulderSamples,
    preserve: [bool; 3],
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
) -> Result<(), RefinementError> {
    // 2R/n bounds the physical angular metre step on every cube chart. Keep
    // the initial visual lattice <= ~18cm across its diagonal for all sizes.
    let mut edge = COARSE_VISUAL_BLOCK_EDGE;
    while edge > 2
        && 2. * field.radius_m / f64::from(field.n) * f64::from(edge) * 2f64.sqrt() > 0.18
    {
        edge /= 2;
    }
    let rects = coarse_visual_rects(t, field, edge)?;
    let sample = |p| cached_shoulder_sample(samples, field, t.cell_rect.face, p);
    // Unrefined neighbours still require the *old* exact full/chord guard.
    // Validate every fine source-edge crossing even when the visual coarse
    // mesh does not need to retain a vertex there. No omitted proof.
    if preserve.iter().any(|b| *b) {
        let guard = DepthRect {
            x0: t.cell_rect.x0,
            x1: t.cell_rect.x1,
            y0: t.cell_rect.y0,
            y1: t.cell_rect.y1,
            depth: FULL_FROST,
        };
        for p in stitched_boundary(&t.cell_triangle)? {
            let v = sample(p);
            visual_vertex(t, frost, guard, p, v.depth, v.slope, preserve)?;
        }
    }
    for (rect, affected) in rects {
        let poly = clip_rect(
            &t.cell_triangle,
            f64::from(rect.x0),
            f64::from(rect.x1),
            f64::from(rect.y0),
            f64::from(rect.y1),
        );
        if polygon_area(&poly).abs() <= EPS {
            continue;
        }
        let boundary = coarse_visual_boundary(t, &poly, edge, &sample)?;
        if boundary.len() < 3 {
            return Err(RefinementError::InvalidInput);
        }
        let mut center = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
        let levels: Vec<_> = boundary.iter().map(|&p| sample(p)).collect();
        if affected {
            // Actual quarter samples catch small features that happen to sit
            // between coarse nodes. Choose a real opposite-sign interior
            // witness as the fan anchor where the whole boundary agrees.
            let center_sample = sample(center);
            if levels.iter().all(|v| v.level > 0.) && center_sample.level > 0. {
                if let Some(p) = poly
                    .iter()
                    .map(|p| (*p + center) * 0.5)
                    .filter(|&p| sample(p).level <= 0.)
                    .min_by(|&a, &b| sample(a).level.total_cmp(&sample(b).level))
                {
                    center = p;
                }
            } else if levels.iter().all(|v| v.level <= 0.) && center_sample.level <= 0. {
                if let Some(p) = poly
                    .iter()
                    .map(|p| (*p + center) * 0.5)
                    .filter(|&p| sample(p).level > 0.)
                    .max_by(|&a, &b| sample(a).level.total_cmp(&sample(b).level))
                {
                    center = p;
                }
            }
        }
        let cv = sample(center);
        for i in 0..boundary.len() {
            let a = (i + boundary.len() - 1) % boundary.len();
            // Preserve old exact coarse chord gate even when a fine edge is
            // fully clear and therefore contributes no emitted indices.
            if preserve.iter().any(|b| *b) && visual_source_edge(t, boundary[i]) {
                visual_vertex(
                    t,
                    frost,
                    rect,
                    boundary[i],
                    levels[i].depth,
                    levels[i].slope,
                    preserve,
                )?;
            }
            visual_emit_fan_triangle(
                t,
                frost,
                rect,
                [boundary[a], boundary[i], center],
                [levels[a], levels[i], cv],
                &sample,
                preserve,
                affected,
                0,
                out,
                intern,
            )?;
        }
    }
    Ok(())
}

fn emit_rect(
    triangle: &RefinementTriangle,
    rect: DepthRect,
    mut field: Option<&mut BevelField>,
    samples: &ShoulderSamples,
    tolerance: PositiveQuadTolerance,
    preserve: [bool; 3],
    out: &mut ExactRefinement,
    intern: &mut HashMap<VertexKey, u32>,
) -> Result<(), RefinementError> {
    let poly = clip_rect(
        &triangle.cell_triangle,
        rect.x0 as f64,
        rect.x1 as f64,
        rect.y0 as f64,
        rect.y1 as f64,
    );
    let area = polygon_area(&poly).abs();
    if poly.len() < 3 || area <= EPS {
        return Ok(());
    }
    let influenced = match field.as_mut() {
        Some(f) => f.affects(triangle.cell_rect.face, rect)?,
        None => false,
    };
    // Exact partition only where the shoulder is present. Uniform areas still
    // use merged rectangles. On the fine grid one base cell is ~1.5cm at face
    // centre; no long triangles stretch all the way across a micro-thaw rim.
    let w = rect.x1 - rect.x0;
    let h = rect.y1 - rect.y0;
    if influenced && (w > 1 || h > 1) {
        if let Some(f) = field.as_deref() {
            if try_positive_interior_patch(
                triangle,
                rect,
                &poly,
                |p| cached_shoulder_sample(samples, f, triangle.cell_rect.face, p),
                tolerance,
                preserve,
                out,
                intern,
            )? {
                out.covered_projected_cells2 += area;
                return Ok(());
            }
        }
        let (a, b) = if w >= h && w > 1 {
            let m = rect.x0 + w / 2;
            (DepthRect { x1: m, ..rect }, DepthRect { x0: m, ..rect })
        } else {
            let m = rect.y0 + h / 2;
            (DepthRect { y1: m, ..rect }, DepthRect { y0: m, ..rect })
        };
        emit_rect(
            triangle,
            a,
            field.as_deref_mut(),
            samples,
            tolerance,
            preserve,
            out,
            intern,
        )?;
        return emit_rect(
            triangle, b, field, samples, tolerance, preserve, out, intern,
        );
    }
    // A fan anchored at the *interior* retains every collinear stitched
    // boundary segment. A boundary-anchored fan would silently skip those
    // segments and reintroduce a long edge. Clear polygons need no geometry.
    if let Some(f) = field {
        let boundary = stitched_boundary(&poly)?;
        let center = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
        let sample = |p| {
            if influenced {
                cached_shoulder_sample(samples, f, triangle.cell_rect.face, p)
            } else {
                // The conservative spherical support bound proved that no
                // lower-cell kernel intersects this entirely full rectangle.
                round::Sample::FULL
            }
        };
        let center_value = sample(center);
        if try_simplified_positive_quad(
            triangle,
            rect,
            &boundary,
            center,
            center_value,
            &sample,
            tolerance,
            preserve,
            out,
            intern,
        )? {
            out.covered_projected_cells2 += area;
            return Ok(());
        }
        // An entirely positive fan has no clipped edges. Emit each
        // stitched boundary sample and the center exactly once, rather than
        // rebuilding a complete SurfaceVertex and hashing its twelve-word
        // attributes for each of the three corners of every fan triangle.
        // Preserve the same boundary order, projected triangle areas,
        // neighbour guards and outward winding as the original clip path.
        if center_value.level > 0. && boundary.iter().all(|&p| sample(p).level > 0.) {
            let center_id = intern_exact_vertex(
                out,
                intern,
                fine_surface_vertex(
                    triangle,
                    rect,
                    center,
                    center_value.depth,
                    center_value.slope,
                    preserve,
                )?,
            )?;
            let mut ids = Vec::with_capacity(boundary.len());
            for &p in &boundary {
                let v = sample(p);
                ids.push(intern_exact_vertex(
                    out,
                    intern,
                    fine_surface_vertex(triangle, rect, p, v.depth, v.slope, preserve)?,
                )?);
            }
            let mut covered = 0.;
            for i in 0..boundary.len() {
                let previous = (i + boundary.len() - 1) % boundary.len();
                let piece = 0.5
                    * cross(
                        boundary[i] - boundary[previous],
                        center - boundary[previous],
                    )
                    .abs();
                if piece <= EPS {
                    continue;
                }
                if out.mesh.indices.len() + 3 > MAX_REFINED_INDICES {
                    return Err(RefinementError::ComplexityLimit);
                }
                covered += piece;
                out.mesh.indices.extend([ids[previous], ids[i], center_id]);
            }
            out.covered_projected_cells2 += covered;
            out.clear_projected_cells2 += (area - covered).max(0.);
            return Ok(());
        }
        let mut covered = 0.;
        let mut previous = *boundary.last().ok_or(RefinementError::InvalidInput)?;
        let mut prior = sample(previous);
        for next in boundary {
            let value = sample(next);
            // Even fully removed samples must retain the neighbour guard.
            triangle.refined_vertex(next, rect.depth, value.depth * 255., preserve)?;
            let mut cut = [(DVec2::ZERO, 0.); 4];
            let mut count = 0;
            round::clip(
                [previous, next, center],
                [prior, value, center_value],
                |a, b, t| a.lerp(b, t),
                |p, h| {
                    cut[count] = (p, h);
                    count += 1;
                },
            );
            previous = next;
            prior = value;
            if count < 3 {
                continue;
            }
            if out.mesh.indices.len() + (count - 2) * 3 > MAX_REFINED_INDICES {
                return Err(RefinementError::ComplexityLimit);
            }
            let mut ids = [0u32; 4];
            for (i, &(p, h)) in cut[..count].iter().enumerate() {
                let slope = if h > 0. && h < 1. {
                    sample(p).slope
                } else {
                    DVec3::ZERO
                };
                let v = fine_surface_vertex(triangle, rect, p, h, slope, preserve)?;
                ids[i] = intern_exact_vertex(out, intern, v)?;
            }
            for i in 2..count {
                let piece = 0.5 * cross(cut[i - 1].0 - cut[0].0, cut[i].0 - cut[0].0).abs();
                if piece <= EPS {
                    continue;
                }
                covered += piece;
                out.mesh.indices.extend([ids[0], ids[i - 1], ids[i]]);
            }
        }
        out.covered_projected_cells2 += covered;
        out.clear_projected_cells2 += (area - covered).max(0.);
        return Ok(());
    }
    let points = poly;
    let polygon_len = points.len();
    let mut verts = Vec::with_capacity(points.len());
    for &p in &points {
        verts.push(triangle.refined_vertex(p, rect.depth, f64::from(rect.depth), preserve)?);
    }
    // Validate preserved coarse edges even for clear rectangles before omit.
    if rect.depth == 0 {
        out.clear_projected_cells2 += area;
        return Ok(());
    }
    out.covered_projected_cells2 += area;
    let triangle_count = polygon_len - 2;
    if out.mesh.indices.len() + triangle_count * 3 > MAX_REFINED_INDICES {
        return Err(RefinementError::ComplexityLimit);
    }
    let ids = verts
        .into_iter()
        .map(|v| intern_exact_vertex(out, intern, v))
        .collect::<Result<Vec<_>, _>>()?;
    {
        for i in 1..polygon_len - 1 {
            if cross(points[i] - points[0], points[i + 1] - points[0]).abs() > EPS {
                out.mesh.indices.extend([ids[0], ids[i], ids[i + 1]]);
            }
        }
    }
    Ok(())
}

/// Actual bounded micro contour, e.g. one/two near triangles touched by an
/// 11cm breath. `preserve_coarse_edges=[true;3]` is safe for an isolated
/// triangle. If a changed cell OR its opaque height shoulder reaches one such
/// edge this returns NeedRefinedNeighbor; caller can stage both sides and pass
/// false for their shared edge in the same activation group. Never suppress
/// the coarse triangle if this returns an error. Work count includes the
/// canonical shoulder search, and is bounded by the supplied cell budget.
pub fn refine_exact(
    triangle: &RefinementTriangle,
    frost: &FrostSurface,
    max_cells: usize,
    preserve_coarse_edges: [bool; 3],
) -> Result<ExactRefinement, RefinementError> {
    refine_exact_with_tolerance(
        triangle,
        frost,
        max_cells,
        preserve_coarse_edges,
        process_quad_tolerance(),
    )
}


// Six-cell padding includes five settled neighbour cells on either side
// of any source sample (including a point exactly on its upper grid line).
// Four half-cell boxes, 11x11 candidate deposit offsets and 16 corner
// extrema yield 7,744 bounded distance checks. The remaining allowance
// covers the bounded canonical clear-marker queries. A proof failure keeps
// the ordinary exact renderer and its existing logical scan charge.
const UNIFORM_CLEAR_NEIGHBOURS: i32 = 5;
const UNIFORM_CLEAR_PADDING: u32 = 6;
const UNIFORM_CLEAR_WORK: usize = 8192;

// Lower bound the *existing* round::Shoulder removed/clear mass everywhere
// in the indicated fine-chart box, not merely sampled corners. Cell area
// is the integral of the cube-chart Jacobian 1/(1+u²+v²)^(3/2).
// For unnormalised chart vectors a=(1,u,v), b=(1,u+du,v+dv),
// their spherical chord <= angle <= tan(angle)=|a×b|/(a·b).
// The cross product norm is convex separately in u,v,du,dv, so checking
// all interval corners bounds every value in each half-cell box. The dot
// is bounded below by min(|a|²,|b|²) - |a-b|²/2. All the considered bytes
// must be settled zero, so both kernel sums have this same lower bound.
// Additional lower deposits can only increase the sums. Numerical guards
// leave a generous margin above the renderer's exact 0.53 and 0.20 cuts.
fn uniform_clear_kernel_lower_bound(r: FrostCellRect, n: u32, radius: f64) -> f64 {
    let step = 2.0 / f64::from(n);
    let uv = |x: u32| f64::from(x) * step - 1.0;
    let u = [uv(r.x0), uv(r.x1)];
    let v = [uv(r.y0), uv(r.y1)];
    let min_abs = |a: [f64; 2]| {
        if a[0] <= 0. && a[1] >= 0. {
            0.
        } else {
            a[0].abs().min(a[1].abs())
        }
    };
    let max_abs = |a: [f64; 2]| a[0].abs().max(a[1].abs());
    let norm_min = 1.0 + min_abs(u).powi(2) + min_abs(v).powi(2);
    let norm_max = 1.0 + max_abs(u).powi(2) + max_abs(v).powi(2);
    // Exact analytic cell areas are positive spherical integrals. Undercut
    // the Jacobian bound conservatively to include the subtraction roundoff
    // of the canonical solid-angle calculation on the finest profile.
    let mass = 0.99 * (radius * step).powi(2) / norm_max.powf(1.5)
        * (5.0 / (std::f64::consts::PI * round::R.powi(2)));
    if !mass.is_finite() || mass <= 0.0 {
        return 0.;
    }
    let mut lower = f64::INFINITY;
    for sy in 0..2 {
        for sx in 0..2 {
            let mut sum = 0.;
            for dy in -UNIFORM_CLEAR_NEIGHBOURS..=UNIFORM_CLEAR_NEIGHBOURS {
                for dx in -UNIFORM_CLEAR_NEIGHBOURS..=UNIFORM_CLEAR_NEIGHBOURS {
                    let du = [
                        (f64::from(dx) - 0.5 * f64::from(sx)) * step,
                        (f64::from(dx) + 0.5 - 0.5 * f64::from(sx)) * step,
                    ];
                    let dv = [
                        (f64::from(dy) - 0.5 * f64::from(sy)) * step,
                        (f64::from(dy) + 0.5 - 0.5 * f64::from(sy)) * step,
                    ];
                    let mut cross2 = 0_f64;
                    let mut delta2 = 0_f64;
                    for du in du {
                        for dv in dv {
                            let d2 = du * du + dv * dv;
                            delta2 = delta2.max(d2);
                            for u in u {
                                for v in v {
                                    cross2 = cross2.max(d2 + (u * dv - v * du).powi(2));
                                }
                            }
                        }
                    }
                    let dot = norm_min - 0.5 * delta2;
                    if dot <= 0.0 {
                        return 0.;
                    }
                    let dist = radius * cross2.sqrt() / dot * (1.0 + 1e-10);
                    let kernel = (1.0 - (dist / round::R).powi(2)).max(0.0);
                    sum += mass * kernel.powi(4);
                }
            }
            lower = lower.min(sum);
        }
    }
    lower
}

fn uniform_clear_work(
    t: &RefinementTriangle,
    frost: &FrostSurface,
    search: &[FrostCellRect],
    max_cells: usize,
) -> Option<usize> {
    if max_cells < UNIFORM_CLEAR_WORK
        || t.face_resolution <= 8192
        || t.canonical_depth != [0; 3]
        || search.len() != 1
    {
        return None;
    }
    let r = t.cell_rect;
    let halo = FrostCellRect {
        face: r.face,
        x0: r.x0.checked_sub(UNIFORM_CLEAR_PADDING)?,
        y0: r.y0.checked_sub(UNIFORM_CLEAR_PADDING)?,
        x1: r.x1.checked_add(UNIFORM_CLEAR_PADDING)?,
        y1: r.y1.checked_add(UNIFORM_CLEAR_PADDING)?,
    };
    // Never use the shortcut on a cross-chart or touching cube seam. Also
    // require the considered deposits to have been included in the old
    // renderer's own exact search rectangle.
    let own = search[0];
    if halo.x0 == 0
        || halo.y0 == 0
        || halo.x1 >= t.face_resolution
        || halo.y1 >= t.face_resolution
        || own.face != halo.face
        || own.x0 > halo.x0
        || own.y0 > halo.y0
        || own.x1 < halo.x1
        || own.y1 < halo.y1
    {
        return None;
    }
    let clear = if frost.is_compact() {
        let mut budget = 256;
        compact_cleared_rect(frost, halo, &mut budget)
    } else {
        // Legacy whole clear tiles are equally authoritative. Mixed/absent
        // tiles, unknown reads or too many keys use ordinary exact refinement.
        let (x0, x1, y0, y1) = halo.tile_bounds(frost.tile_edge());
        (u64::from(x1 - x0 + 1) * u64::from(y1 - y0 + 1) <= 256)
            && (x0..=x1).all(|x| {
                (y0..=y1).all(|y| {
                    frost.tile_is_clear(FrostTileKey {
                        face: halo.face,
                        x,
                        y,
                    }) == Some(true)
                })
            })
    };
    if !clear {
        return None;
    }
    // Require a margin rather than admitting a near-zero floating result.
    (uniform_clear_kernel_lower_bound(halo, t.face_resolution, t.radius_m) > 0.56)
        .then_some(UNIFORM_CLEAR_WORK)
}


/// Reject only lower deposits whose compact spherical kernel cannot reach
/// *any* sample in this source triangle. Keep the original depth rectangles
/// and BevelField region bins: their conservative "affected" decisions and
/// therefore the exact tessellation recipe are unchanged.
///
/// For canonical directions q (a triangle sample) and p (a deposit centre)
/// on this chart, if their chord is <= R/radius, each gnomonic ratio
/// coordinate differs by at most 2*sqrt(3)*R/radius. This follows by expanding
/// the ratio difference as in bevel_cap_bins and using the canonical chart
/// denominator >= 1/sqrt(3). Four times the chord radius in chart coordinates
/// is therefore a conservative L-infinity interval. Convert to cells and add
/// one whole cell for clipping/edge rounding. In an oriented triangle every
/// point inside this interval satisfies each edge's halfplane expanded by
/// margin*(|dx|+|dy|). A rejected deposit has a zero kernel at every possible
/// old sample. Do not filter other charts, where the coordinate bound differs.
struct ShoulderDepositClip {
    face: FrostFace,
    edges: [(DVec2, DVec2, f64); 3],
}
impl ShoulderDepositClip {
    fn new(t: &RefinementTriangle) -> Self {
        let margin = 4.0 * round::R * f64::from(t.face_resolution) / (2.0 * t.radius_m) + 1.0;
        let winding = polygon_area(&t.cell_triangle).signum();
        let edges = std::array::from_fn(|i| {
            let origin = t.cell_triangle[i];
            let diff = (t.cell_triangle[(i + 1) % 3] - origin) * winding;
            let tolerance = margin * (diff.x.abs() + diff.y.abs());
            (origin, diff, tolerance)
        });
        Self {
            face: t.cell_rect.face,
            edges,
        }
    }
    fn keeps(&self, face: FrostFace, x: u32, y: u32) -> bool {
        if face != self.face {
            return true;
        }
        let p = DVec2::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
        // Reject only on strict finite separation. An unresolved comparison
        // (e.g. invalid numeric input) remains conservative.
        !self
            .edges
            .iter()
            .any(|&(a, edge, tolerance)| cross(edge, p - a) < -tolerance)
    }
}

fn refine_exact_with_tolerance(
    triangle: &RefinementTriangle,
    frost: &FrostSurface,
    max_cells: usize,
    preserve_coarse_edges: [bool; 3],
    tolerance: PositiveQuadTolerance,
) -> Result<ExactRefinement, RefinementError> {
    refine_exact_impl(triangle, frost, max_cells, preserve_coarse_edges, tolerance, true)
}

fn refine_exact_impl(
    triangle: &RefinementTriangle,
    frost: &FrostSurface,
    max_cells: usize,
    preserve_coarse_edges: [bool;3],
    tolerance: PositiveQuadTolerance,
    allow_exact_shortcuts: bool,
) -> Result<ExactRefinement, RefinementError> {
    let r = triangle.cell_rect;
    if triangle.face_resolution != frost.face_resolution()
        || triangle.radius_m.to_bits() != frost.radius_m().to_bits()
        || r.x1 > frost.face_resolution()
        || r.y1 > frost.face_resolution()
    {
        return Err(RefinementError::InvalidInput);
    }
    // Older coarse masks keep the exact-cell renderer. The geometric shoulder
    // is enabled for ForestSurface's fine profile, not fabricated by opacity.
    let fine = frost.face_resolution() > 8192;
    let search = triangle.shoulder_rects()?;
    let count = search.iter().map(|q| q.cell_count()).sum::<u64>();
    if count > MAX_REFINEMENT_CELLS as u64 {
        return Err(RefinementError::ComplexityLimit);
    }
    if allow_exact_shortcuts
        && count > UNIFORM_CLEAR_WORK as u64
        && let Some(work_cells) = uniform_clear_work(triangle, frost, &search, max_cells)
    {
        // Every point of the source triangle, including every preserved
        // zero-depth chord, is proven fully below the existing kernel's
        // surface cut. No positive geometry, no edge opening, no new mask.
        return Ok(ExactRefinement {
            mesh: SurfaceMeshData::default(),
            scanned_cells: count as usize,
            work_cells,
            clear_projected_cells2: polygon_area(&triangle.cell_triangle).abs(),
            covered_projected_cells2: 0.,
            simplified_positive_quads: 0,
            simplified_positive_patches: 0,
            max_simplified_center_error_m: 0.,
            max_simplified_normal_error: 0.,
            reused: false,
        });
    }
    if max_cells == 0 || count > max_cells as u64 {
        return Err(RefinementError::WorkLimit);
    }
    let mut rects = Vec::new();
    let mut field = BevelField {
        width_m: round::R,
        shoulder: round::Shoulder::default(),
        n: triangle.face_resolution,
        radius_m: triangle.radius_m,
        lowers: Vec::new(),
        lower_bins: BTreeMap::new(),
        checks: 0,
    };
    let deposit_clip = (fine && allow_exact_shortcuts).then(|| ShoulderDepositClip::new(triangle));
    for search_rect in search {
        let found = depth_rectangles(search_rect, frost)?;
        if fine {
            for &rect in &found {
                if rect.depth < FULL_FROST {
                    for y in rect.y0..rect.y1 {
                        for x in rect.x0..rect.x1 {
                            if deposit_clip.as_ref().is_some_and(|clip|
                                !clip.keeps(search_rect.face,x,y)) {
                                continue;
                            }
                            field.shoulder.add(
                                frost,
                                FrostCell {
                                    face: search_rect.face,
                                    x,
                                    y,
                                },
                                rect.depth,
                            );
                        }
                    }
                    field.add_lower(BevelRegion::new(search_rect.face, rect, field.n))?;
                }
            }
        }
        if search_rect.face == r.face {
            rects = found;
        }
    }
    let mut out = ExactRefinement {
        mesh: SurfaceMeshData::default(),
        scanned_cells: count as usize,
        work_cells: count as usize,
        clear_projected_cells2: 0.,
        covered_projected_cells2: 0.,
        simplified_positive_quads: 0,
        simplified_positive_patches: 0,
        max_simplified_center_error_m: 0.,
        max_simplified_normal_error: 0.,
        reused: false,
    };
    let mut intern = HashMap::new();
    let samples = ShoulderSamples::default();
    if fine && tolerance.coarse_visual_blocks {
        emit_coarse_visual_grid(
            triangle,
            frost,
            &mut field,
            &samples,
            preserve_coarse_edges,
            &mut out,
            &mut intern,
        )?;
        return Ok(out);
    }
    for rect in rects {
        emit_rect(
            triangle,
            rect,
            if fine { Some(&mut field) } else { None },
            &samples,
            tolerance,
            preserve_coarse_edges,
            &mut out,
            &mut intern,
        )?;
    }
    Ok(out)
}

// Clear certification reads only bounded actual tile/cell queries. A whole
// clear marker proves every canonical cell within it; omitted/mixed tiles do
// not. Geometric clipping avoids falsely retaining large unrelated bbox areas.
enum ClearProof {
    Clear,
    NonClear { point: DVec2, depth: u8 },
    Unresolved,
}
// Positive proof for a compact *whole bounding tile rectangle*, not an
// estimate from sampled corners. Failed or exhausted queries fall through
// to the preexisting clipped cell proof; never clear a mixed/unknown cell.
fn compact_cleared_rect(frost: &FrostSurface, r: FrostCellRect, budget: &mut usize) -> bool {
    fn visit(frost: &FrostSurface, rect: LocalTileRect, s: ClearSquare, left: &mut usize) -> bool {
        if !rect.overlaps(s) {
            return true;
        }
        if *left == 0 {
            return false;
        }
        *left -= 1;
        if frost.compact_covers_square(s) == Some(true) {
            return true;
        }
        if rect.contains(s) || s.span == 1 {
            return false;
        }
        local_children(s)
            .into_iter()
            .all(|child| visit(frost, rect, child, left))
    }
    if !frost.is_compact() {
        return false;
    }
    let Ok(rect) = LocalTileRect::new(frost, r) else {
        return false;
    };
    let cap = (*budget).min(256);
    let mut left = cap;
    let clear = rect.roots().all(|s| visit(frost, rect, s, &mut left));
    *budget -= cap - left;
    clear
}
fn prove_clear(t: &RefinementTriangle, frost: &FrostSurface, budget: &mut usize) -> ClearProof {
    let r = t.cell_rect;
    if compact_cleared_rect(frost, r, budget) {
        return ClearProof::Clear;
    }
    let edge = frost.tile_edge();
    let (tx0, tx1, ty0, ty1) = r.tile_bounds(edge);
    for tx in tx0..=tx1 {
        for ty in ty0..=ty1 {
            if *budget == 0 {
                return ClearProof::Unresolved;
            }
            *budget -= 1;
            let x0 = (tx * edge).max(r.x0);
            let x1 = ((tx + 1) * edge).min(r.x1);
            let y0 = (ty * edge).max(r.y0);
            let y1 = ((ty + 1) * edge).min(r.y1);
            let tile_poly = clip_rect(
                &t.cell_triangle,
                f64::from(x0),
                f64::from(x1),
                f64::from(y0),
                f64::from(y1),
            );
            if tile_poly.is_empty() {
                continue;
            }
            match frost.tile_is_clear(FrostTileKey {
                face: r.face,
                x: tx,
                y: ty,
            }) {
                Some(true) => continue,
                Some(false) => {}
                None => return ClearProof::Unresolved,
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    if *budget == 0 {
                        return ClearProof::Unresolved;
                    }
                    *budget -= 1;
                    let Some(depth) = frost.frost_cell(FrostCell { face: r.face, x, y }) else {
                        return ClearProof::Unresolved;
                    };
                    if depth == 0 {
                        continue;
                    }
                    let poly = clip_rect(
                        &t.cell_triangle,
                        f64::from(x),
                        f64::from(x + 1),
                        f64::from(y),
                        f64::from(y + 1),
                    );
                    if poly.is_empty() {
                        continue;
                    }
                    // Treat a numerically unresolved touching nonzero cell as
                    // unresolved, not certification of a false clear polygon.
                    if polygon_area(&poly).abs() <= EPS {
                        return ClearProof::Unresolved;
                    }
                    let point = poly.iter().copied().sum::<DVec2>() / poly.len() as f64;
                    return ClearProof::NonClear { point, depth };
                }
            }
        }
    }
    ClearProof::Clear
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlobalFrostStats {
    pub earth_vertices: usize,
    pub earth_triangles: usize,
    pub coarse_triangles: usize,
    pub omitted_clear_triangles: usize,
    /// All coarse corners are clear but not all interior cells were certified.
    /// A conservative opaque wedge remains; exact near refinement is needed.
    pub unresolved_coarse_triangles: usize,
    pub refined_triangles: usize,
    /// All selected or not-yet-certified-pristine exact requests, including
    /// failures before any mesh was generated.
    pub requested_exact_refinements: usize,
    pub deferred_refinements: usize,
    /// Dirty/pristine selection itself exhausted or contradicted actual corners.
    pub deferred_unknown_selections: usize,
    /// Refinements whose exact edge contract requires a matching neighbour.
    pub deferred_neighbour_refinements: usize,
    /// Refinements that could not finish within the bounded per-triangle work.
    pub deferred_work_refinements: usize,
    /// A single exact triangle exceeded its hard cell/mesh/search bound.
    pub deferred_complexity_refinements: usize,
    /// Completed refinements that did not fit the aggregate output mesh cap.
    pub deferred_mesh_refinements: usize,
    /// Charged bounded refinement work, excluding exact cache hits.
    pub scanned_refinement_cells: usize,
    /// Exact triangles admitted from unchanged canonical local tile witnesses.
    pub reused_refinements: usize,
    pub simplified_positive_quads: usize,
    pub simplified_positive_patches: usize,
    pub max_simplified_center_error_m: f64,
    pub max_simplified_normal_error: f64,
    pub clear_probes: usize,
    pub refinement_budget_exhausted: bool,
    /// Measured largest actual base triangle edge, not a fine contour claim.
    pub max_coarse_edge_m: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExactCandidateDeferral {
    UnknownSelection,
    Neighbor,
    Work,
    Complexity,
    Mesh,
}

#[derive(Clone, Debug)]
pub struct GlobalFrostShell {
    pub spec: ChunkMeshSpec,
    pub chunk_origin_body: DVec3,
    pub shell: SurfaceMeshData,
    pub stats: GlobalFrostStats,
    pub refined_triangles: Vec<usize>,
    /// Indices in the actual supplied Earth ordering; native callers map
    /// them through original_order before logging or grouping.
    pub deferred_exact_triangles: Vec<(usize, ExactCandidateDeferral)>,
    strict_exact_candidate: bool,
    simple_bounded_visual: bool,
    deferred_mesh_counts: Option<(usize,usize)>,
    radius_m: f64,
    terrain_seed: u64,
    terrain_settings: crate::terrain::ForestTerrainSettings,
    nominal: f64,
}
/// Borrowed preparation for one immutable native group member. The exact
/// selection, ordering and per-vertex canonical reads are made once. Every
/// build still independently charges the original work budget, verifies
/// every retained tile witness and requires complete reciprocal seam proof.
pub struct PreparedNativeRefinement<'a> {
    geometry: &'a ChunkGeometry,
    terrain: &'a ForestTerrain,
    frost: &'a FrostSurface,
    nominal: f64,
    original_order: &'a [usize],
    depth: Vec<u8>,
    triangles: Vec<RefinementTriangle>,
    selections: Vec<Result<Option<[bool; 3]>, RefinementError>>,
    work_order: Vec<usize>,
    work_original: Vec<usize>,
    outer_count: usize,
    initial_stats: GlobalFrostStats,
}
impl PreparedNativeRefinement<'_> {
    pub fn build(&self, cache: &mut ExactRefinementCache) -> Result<GlobalFrostShell, String> {
        GlobalFrostShell::build_prepared_native(self, cache)
    }
}
/// Owned actual outer-edge proof for a complete monolithic candidate. It
/// contains only indexed snow boundary segments and their immutable source
/// edge support. The native transaction must separately bind both candidates
/// to the same current authority/frontier and publish both atomically.
#[derive(Clone, Debug)]
pub struct GlobalFrostOuterSeam {
    spec: ChunkMeshSpec,
    edge: ChunkEdge,
    source: Vec<DVec3>,
    segments: Vec<ExactFrostPageEdge>,
    radius_m: f64,
    terrain_seed: u64,
    terrain_settings: crate::terrain::ForestTerrainSettings,
    nominal: f64,
}

// Parameterize each physical source Earth segment by its *actual straight
// rendered support chord*, not an angular interpolation of snow vertices.
// This also verifies split vs unsplit identical coarse chords correctly.
fn outer_source_coordinate(source: &[DVec3], direction: DVec3) -> Option<f64> {
    if !direction.is_finite() || (direction.length_squared() - 1.).abs() > 1e-7 {
        return None;
    }
    for (i, pair) in source.windows(2).enumerate() {
        let a = pair[0];
        let b = pair[1];
        let d = (b - a).cross(direction);
        let aa = a.cross(direction);
        let denom = d.length_squared();
        if !denom.is_finite() || denom <= 1e-16 {
            continue;
        }
        let t = -aa.dot(d) / denom;
        if !(-PAGE_SEAM_T_EPS..=1. + PAGE_SEAM_T_EPS).contains(&t) {
            continue;
        }
        let point = a + (b - a) * t.clamp(0., 1.);
        if point
            .try_normalize()
            .is_some_and(|q| q.distance(direction) <= 1e-10)
        {
            return Some(i as f64 + t.clamp(0., 1.));
        }
    }
    None
}
fn outer_position_at(s: &ExactFrostPageEdge, t: f64) -> DVec3 {
    s.body0
        .lerp(s.body1, ((t - s.t0) / (s.t1 - s.t0)).clamp(0., 1.))
}
fn outer_same_polyline(a: &[ExactFrostPageEdge], b: &[ExactFrostPageEdge]) -> Result<(), String> {
    // Compare the union partition. A physically identical subdivided chord
    // is acceptable, but no actual snow/clear interval may disappear and
    // no actual physical boundary position may move outside old tolerance.
    let mut breaks = a
        .iter()
        .chain(b)
        .flat_map(|s| [s.t0, s.t1])
        .collect::<Vec<_>>();
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() <= PAGE_SEAM_T_EPS);
    let (mut ai, mut bi) = (0, 0);
    for q in breaks.windows(2) {
        if q[1] - q[0] <= PAGE_SEAM_T_EPS {
            continue;
        }
        let m = (q[0] + q[1]) * 0.5;
        while a.get(ai).is_some_and(|s| s.t1 < m) {
            ai += 1;
        }
        while b.get(bi).is_some_and(|s| s.t1 < m) {
            bi += 1;
        }
        let av = a.get(ai).filter(|s| s.t0 <= m && s.t1 >= m);
        let bv = b.get(bi).filter(|s| s.t0 <= m && s.t1 >= m);
        match (av, bv) {
            (None, None) => {}
            (Some(a), Some(b))
                if q.iter().all(|&t| {
                    outer_position_at(a, t).distance(outer_position_at(b, t)) <= PAGE_SEAM_M_EPS
                }) => {}
            (Some(a), Some(b)) => {
                return Err(format!(
                    "actual outer snow physical chord differs interval [{:.9},{:.9}], endpoint gaps {:.12}/{:.12}m",
                    q[0],
                    q[1],
                    outer_position_at(a, q[0]).distance(outer_position_at(b, q[0])),
                    outer_position_at(a, q[1]).distance(outer_position_at(b, q[1]))
                ));
            }
            _ => {
                return Err(format!(
                    "actual outer snow coverage differs interval [{:.9},{:.9}], sides {}/{}",
                    q[0],
                    q[1],
                    av.is_some(),
                    bv.is_some()
                ));
            }
        }
    }
    Ok(())
}
impl GlobalFrostOuterSeam {
    pub fn chunk(&self) -> ChunkId {
        self.spec.id
    }
    pub fn edge(&self) -> ChunkEdge {
        self.edge
    }
    pub fn matches_neighbor(&self, other: &Self) -> Result<(), String> {
        if self.spec.grid_side != other.spec.grid_side
            || self.radius_m.to_bits() != other.radius_m.to_bits()
            || self.terrain_seed != other.terrain_seed
            || self.terrain_settings != other.terrain_settings
            || self.nominal.to_bits() != other.nominal.to_bits()
        {
            return Err("foreign outer snow seam profile".into());
        }
        let grid = ChunkGrid::new(self.spec.grid_side).map_err(str::to_owned)?;
        if grid.neighbor(self.spec.id, self.edge) != Some(other.spec.id)
            || grid.reciprocal_edge(self.spec.id, other.spec.id) != Some(other.edge)
        {
            return Err("not reciprocal outer snow edges".into());
        }
        if self.source.len() != other.source.len() || self.source.len() < 2 {
            return Err("incompatible actual Earth seam subdivisions".into());
        }
        let same = self
            .source
            .iter()
            .zip(&other.source)
            .all(|(a, b)| a.distance(*b) <= PAGE_SEAM_M_EPS);
        let reverse = self
            .source
            .iter()
            .zip(other.source.iter().rev())
            .all(|(a, b)| a.distance(*b) <= PAGE_SEAM_M_EPS);
        if !same && !reverse {
            return Err("foreign actual Earth seam support".into());
        }
        let mut reversed = Vec::new();
        let segments = if same {
            &other.segments
        } else {
            let end = (self.source.len() - 1) as f64;
            reversed = other
                .segments
                .iter()
                .rev()
                .map(|s| ExactFrostPageEdge {
                    t0: end - s.t1,
                    t1: end - s.t0,
                    body0: s.body1,
                    body1: s.body0,
                })
                .collect();
            &reversed
        };
        outer_same_polyline(&self.segments, segments)
    }
}

type Refiner<'a> = dyn FnMut(
        &RefinementTriangle,
        &FrostSurface,
        usize,
    ) -> Result<Option<ExactRefinement>, RefinementError>
    + 'a;
// Preserve the exact old shared coarse chord wherever only one interior
// member is selected. If both are exact, their common micro boundary is
// independent of scheduling. Unknown selection remains a deferral; it
// cannot silently count as certified pristine.
fn preserve_certified_coarse_edges(
    indices: &[u32],
    selections: &mut [Result<Option<[bool; 3]>, RefinementError>],
) -> Result<(), String> {
    if indices.len() != selections.len() * 3 {
        return Err("invalid exact selection topology".into());
    }
    let mut edges = BTreeMap::<(u32, u32), Vec<(usize, usize)>>::new();
    for (triangle, tri) in indices.chunks_exact(3).enumerate() {
        for edge in 0..3 {
            let a = tri[edge];
            let b = tri[(edge + 1) % 3];
            let row = edges.entry((a.min(b), a.max(b))).or_default();
            if row.len() == 2 {
                return Err("nonmanifold exact selection edge".into());
            }
            row.push((triangle, edge));
        }
    }
    for row in edges.values() {
        if let [(a, ae), (b, be)] = row.as_slice() {
            if matches!(selections[*a], Ok(None)) {
                if let Ok(Some(ref mut mask)) = selections[*b] {
                    mask[*be] = true;
                }
            }
            if matches!(selections[*b], Ok(None)) {
                if let Ok(Some(ref mut mask)) = selections[*a] {
                    mask[*ae] = true;
                }
            }
        }
        // A sole member is a real outer chunk edge. Its explicit caller
        // mask is kept; only the native compatible-pair transaction may
        // authorize a non-preserved shared edge there.
    }
    Ok(())
}

/// One exact page owns exactly one immutable original coarse triangle.
/// Identity survives camera ordering, but not another ChunkMeshSpec/LOD.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ExactFrostPageId {
    pub chunk: ChunkId,
    pub original_triangle: usize,
}

/// The actual indexed boundary segment on one of the source triangle's
/// AB/BC/CA sides. Parameter runs from the smaller indexed source vertex ID
/// to the larger one inside this chunk; outer neighbours may have reversed
/// local IDs and must compare the body positions in their shared frame.
#[derive(Clone, Copy, Debug)]
pub struct ExactFrostPageEdge {
    pub t0: f64,
    pub t1: f64,
    pub body0: DVec3,
    pub body1: DVec3,
}
const PAGE_SEAM_T_EPS: f64 = 1e-8;
const PAGE_SEAM_M_EPS: f64 = 1e-7;
const MAX_PAGE_EDGE_SEGMENTS: usize = MAX_REFINEMENT_CELLS;
const MAX_EXACT_PAGE_GROUP_PAGES: usize = MAX_CACHE_ENTRIES;

#[derive(Debug)]
struct ExactFrostPageRow {
    triangle: RefinementTriangle,
    source_ids: [u32; 3],
    selection: Result<Option<[bool; 3]>, RefinementError>,
}

/// Private minted proof of one completed geometry page and its exact halo.
/// Retain this small proof, not another full CPU mesh; no lossy tile hash.
#[derive(Debug)]
pub struct ExactFrostPageWitness {
    id: ExactFrostPageId,
    spec: ChunkMeshSpec,
    chunk_origin_body: DVec3,
    terrain_seed: u64,
    terrain_settings: crate::terrain::ForestTerrainSettings,
    triangle: RefinementTriangle,
    source_ids: [u32; 3],
    preserve: [bool; 3],
    tiles: Vec<TileWitness>,
    edges: [Vec<ExactFrostPageEdge>; 3],
    vertices: usize,
    indices: usize,
    clear_cells2: f64,
    covered_cells2: f64,
    scanned_cells: usize,
}
impl ExactFrostPageWitness {
    pub fn id(&self) -> ExactFrostPageId {
        self.id
    }
    pub fn spec(&self) -> ChunkMeshSpec {
        self.spec
    }
    pub fn preserve_coarse_edges(&self) -> [bool; 3] {
        self.preserve
    }
    pub fn edge(&self, edge: usize) -> Option<&[ExactFrostPageEdge]> {
        self.edges.get(edge).map(Vec::as_slice)
    }
    pub fn source_edge(&self, edge: usize) -> Option<[DVec3; 2]> {
        let (mut x, mut y) = *[(0, 1), (1, 2), (2, 0)].get(edge)?;
        if self.source_ids[x] > self.source_ids[y] {
            std::mem::swap(&mut x, &mut y);
        }
        Some([
            self.triangle.source[x].direction,
            self.triangle.source[y].direction,
        ])
    }
    /// One-to-one outer source side validation in actual body space. The
    /// adjacent chunk's source indexing and face projection may be reversed.
    /// A native outer transaction must compare the complete matching edge
    /// groups; unrelated/partial overlaps are not accepted here.
    pub fn matches_outer_edge(&self, edge: usize, other: &Self, other_edge: usize) -> bool {
        let (Some(a), Some(b), Some(x), Some(y)) = (
            self.source_edge(edge),
            other.source_edge(other_edge),
            self.edge(edge),
            other.edge(other_edge),
        ) else {
            return false;
        };
        let same = a[0].distance(b[0]) <= 1e-11 && a[1].distance(b[1]) <= 1e-11;
        let reverse = a[0].distance(b[1]) <= 1e-11 && a[1].distance(b[0]) <= 1e-11;
        if self.id.chunk == other.id.chunk
            || x.len() != y.len()
            || !(same || reverse)
            || self.terrain_seed != other.terrain_seed
            || self.terrain_settings != other.terrain_settings
            || self.triangle.face_resolution != other.triangle.face_resolution
            || self.triangle.radius_m.to_bits() != other.triangle.radius_m.to_bits()
            || self.triangle.nominal_thickness_m.to_bits()
                != other.triangle.nominal_thickness_m.to_bits()
        {
            return false;
        }
        x.iter().enumerate().all(|(i, a)| {
            let b = if same { y[i] } else { y[y.len() - 1 - i] };
            if same {
                a.body0.distance(b.body0) <= PAGE_SEAM_M_EPS
                    && a.body1.distance(b.body1) <= PAGE_SEAM_M_EPS
            } else {
                a.body0.distance(b.body1) <= PAGE_SEAM_M_EPS
                    && a.body1.distance(b.body0) <= PAGE_SEAM_M_EPS
            }
        })
    }
    /// Validate a preserved source side against the actual neighboring
    /// coarse shell chord endpoints. Direction/LOD compatibility and the
    /// adjacent transaction's canonical frontier remain native obligations.
    pub fn matches_outer_coarse_chord(&self, edge: usize, body0: DVec3, body1: DVec3) -> bool {
        let Some(segments) = self.edge(edge) else {
            return false;
        };
        if !self.preserve[edge]
            || !body0.is_finite()
            || !body1.is_finite()
            || body0.distance(body1) <= PAGE_SEAM_M_EPS
        {
            return false;
        }
        let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
            return false;
        };
        let endpoints = (first.body0.distance(body0) <= PAGE_SEAM_M_EPS
            && last.body1.distance(body1) <= PAGE_SEAM_M_EPS)
            || (first.body0.distance(body1) <= PAGE_SEAM_M_EPS
                && last.body1.distance(body0) <= PAGE_SEAM_M_EPS);
        let axis = body1 - body0;
        let on = |p: DVec3| {
            let w = ((p - body0).dot(axis) / axis.length_squared()).clamp(0., 1.);
            p.distance(body0 + axis * w) <= PAGE_SEAM_M_EPS
        };
        endpoints
            && first.t0.abs() <= PAGE_SEAM_T_EPS
            && (last.t1 - 1.).abs() <= PAGE_SEAM_T_EPS
            && segments.windows(2).all(|s| {
                (s[1].t0 - s[0].t1).abs() <= PAGE_SEAM_T_EPS
                    && s[1].body0.distance(s[0].body1) <= PAGE_SEAM_M_EPS
            })
            && segments.iter().all(|s| on(s.body0) && on(s.body1))
    }
    pub fn vertices(&self) -> usize {
        self.vertices
    }
    pub fn indices(&self) -> usize {
        self.indices
    }
    pub fn covered_projected_cells2(&self) -> f64 {
        self.covered_cells2
    }
    pub fn clear_projected_cells2(&self) -> f64 {
        self.clear_cells2
    }
    pub fn scanned_cells(&self) -> usize {
        self.scanned_cells
    }
    /// Existing Bevy snow upload: f32 position/normal/UV0 + u32 indices.
    /// This is payload, not a promise about driver allocation overhead.
    pub fn mesh_payload_bytes(&self) -> usize {
        self.vertices * 32 + self.indices * 4
    }
    pub fn retained_witness_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.tiles.capacity() * std::mem::size_of::<TileWitness>()
            + self
                .tiles
                .iter()
                .map(|(_, s)| match s {
                    Some(FrostTileState::Mixed(v)) => v.capacity(),
                    _ => 0,
                })
                .sum::<usize>()
            + self
                .edges
                .iter()
                .map(|e| e.capacity() * std::mem::size_of::<ExactFrostPageEdge>())
                .sum::<usize>()
    }
}

/// One exact page payload. Build/upload/drop one at a time; the plan never
/// collects all meshes into a Vec. An empty mesh still has a valid exact
/// witness and covers an explicitly cleared original triangle.
#[derive(Debug)]
pub struct ExactFrostPage {
    mesh: SurfaceMeshData,
    witness: ExactFrostPageWitness,
}
impl ExactFrostPage {
    pub fn mesh(&self) -> &SurfaceMeshData {
        &self.mesh
    }
    pub fn witness(&self) -> &ExactFrostPageWitness {
        &self.witness
    }
    pub fn into_parts(self) -> (SurfaceMeshData, ExactFrostPageWitness) {
        (self.mesh, self.witness)
    }
}

/// Explicit native residency admission. A caller must reserve actual total
/// game/world VRAM/CPU capacity before staging. The existing per-page CPU
/// build caps are NOT relaxed, even if a native group budget is large.
#[derive(Clone, Copy, Debug)]
pub struct ExactFrostGroupBudget {
    pub max_pages: usize,
    pub max_mesh_payload_bytes: usize,
    pub max_retained_witness_bytes: usize,
}

/// Only minted once all exact pages are witnessed, local shared edges agree,
/// and the explicit caller budget fits. This is a staged candidate: native
/// must publish it + all GPU page entities + compatible outer chunks in a
/// single transaction for this actual canonical frontier, or retain the old
/// complete resident. The core cannot authorize a partial GPU publication.
#[derive(Debug)]
pub struct ExactFrostCoarseGroup {
    pub spec: ChunkMeshSpec,
    pub chunk_origin_body: DVec3,
    pub coarse: SurfaceMeshData,
    pub pages: Vec<ExactFrostPageId>,
    /// All selected actual outer source edges. Native must certify every one
    /// against its compatible coarse or exact neighbouring chunk transaction.
    pub outer_pages: Vec<(ExactFrostPageId, usize)>,
    pub mesh_payload_bytes: usize,
    pub retained_witness_bytes: usize,
}

/// A bounded selection plan borrowing an immutable actual FrostSurface.
/// This deliberately does not own the giant canonical mask or build a chunk
/// union mesh. Native workers can use their existing bounded local snapshot.
/// Subsequent actual frontiers make a new plan; retain only witnesses which
/// `can_retain` confirms against the new canonical halo and geometry.
pub struct ExactFrostPagePlan<'a> {
    geometry: &'a ChunkGeometry,
    frost: &'a FrostSurface,
    terrain_seed: u64,
    terrain_settings: crate::terrain::ForestTerrainSettings,
    rows: Vec<ExactFrostPageRow>, // indexed exclusively by original ID
}

fn page_same_segment(a: &ExactFrostPageEdge, b: &ExactFrostPageEdge) -> bool {
    (a.t0 - b.t0).abs() <= PAGE_SEAM_T_EPS
        && (a.t1 - b.t1).abs() <= PAGE_SEAM_T_EPS
        && a.body0.distance(b.body0) <= PAGE_SEAM_M_EPS
        && a.body1.distance(b.body1) <= PAGE_SEAM_M_EPS
}
fn page_same_edge(a: &[ExactFrostPageEdge], b: &[ExactFrostPageEdge]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| page_same_segment(a, b))
}
fn page_edges(
    row: &ExactFrostPageRow,
    mesh: &SurfaceMeshData,
) -> Result<[Vec<ExactFrostPageEdge>; 3], RefinementError> {
    let t = &row.triangle;
    if mesh.vertices.len() > MAX_REFINED_VERTICES
        || mesh.indices.len() > MAX_REFINED_INDICES
        || mesh.indices.len() % 3 != 0
    {
        return Err(RefinementError::ComplexityLimit);
    }
    let mut ratios = Vec::with_capacity(mesh.vertices.len());
    for v in &mesh.vertices {
        let p = cell_coords(t.cell_rect.face, v.direction, t.face_resolution)
            .ok_or(RefinementError::InvalidInput)?;
        let bary = t.barycentric(p).ok_or(RefinementError::InvalidInput)?;
        let mut r = [f64::NAN; 3];
        for (edge, (a, b, opposite)) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)].into_iter().enumerate() {
            if bary[opposite].abs() <= PAGE_SEAM_T_EPS {
                let d = t.cell_triangle[b] - t.cell_triangle[a];
                let q = ((p - t.cell_triangle[a]).dot(d) / d.length_squared()).clamp(0., 1.);
                r[edge] = if row.source_ids[a] < row.source_ids[b] {
                    q
                } else {
                    1. - q
                };
            }
        }
        ratios.push(r);
    }
    let mut edges: [Vec<ExactFrostPageEdge>; 3] = std::array::from_fn(|_| Vec::new());
    for face in mesh.indices.chunks_exact(3) {
        if face.iter().any(|&i| i as usize >= ratios.len()) {
            return Err(RefinementError::InvalidInput);
        }
        for j in 0..3 {
            let (mut a, mut b) = (face[j] as usize, face[(j + 1) % 3] as usize);
            for k in 0..3 {
                if !ratios[a][k].is_finite() || !ratios[b][k].is_finite() {
                    continue;
                }
                if ratios[a][k] > ratios[b][k] {
                    std::mem::swap(&mut a, &mut b);
                }
                let (t0, t1) = (ratios[a][k], ratios[b][k]);
                let (body0, body1) = (
                    mesh.vertices[a].body_position,
                    mesh.vertices[b].body_position,
                );
                if t1 - t0 <= PAGE_SEAM_T_EPS && body0.distance(body1) <= PAGE_SEAM_M_EPS {
                    continue;
                }
                if edges[k].len() >= MAX_PAGE_EDGE_SEGMENTS {
                    return Err(RefinementError::ComplexityLimit);
                }
                edges[k].push(ExactFrostPageEdge {
                    t0,
                    t1,
                    body0,
                    body1,
                });
            }
        }
    }
    for edge in &mut edges {
        edge.sort_by(|a, b| a.t0.total_cmp(&b.t0).then_with(|| a.t1.total_cmp(&b.t1)));
        // Multiple identical indexed segments do not change the exposed edge;
        // non-identical coincident/overlapping segments are not certified.
        edge.dedup_by(|a, b| page_same_segment(a, b));
        if edge.windows(2).any(|p| p[0].t1 > p[1].t0 + PAGE_SEAM_T_EPS) {
            return Err(RefinementError::InvalidInput);
        }
    }
    Ok(edges)
}
fn page_preserves_chord(
    row: &ExactFrostPageRow,
    edge: usize,
    witness: &ExactFrostPageWitness,
) -> bool {
    let (a, b) = [(0, 1), (1, 2), (2, 0)][edge];
    let t = &row.triangle;
    let av = displaced_snow_vertex(t.source[a], FULL_FROST, t.nominal_thickness_m).body_position;
    let bv = displaced_snow_vertex(t.source[b], FULL_FROST, t.nominal_thickness_m).body_position;
    witness.matches_outer_coarse_chord(edge, av, bv)
}
impl<'a> ExactFrostPagePlan<'a> {
    pub fn new(
        geometry: &'a ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &'a FrostSurface,
        nominal: f64,
        original_order: &[usize],
        mut select: impl FnMut(&RefinementTriangle) -> Result<Option<[bool; 3]>, RefinementError>,
    ) -> Result<Self, String> {
        let n = geometry.earth.triangle_count();
        let side = usize::from(geometry.spec.segments) + 1;
        if terrain.radius_m().to_bits() != frost.radius_m().to_bits()
            || !nominal.is_finite()
            || nominal <= 0.
            || nominal > terrain.radius_m() * 0.1
            || !geometry.chunk_origin_body.is_finite()
            || geometry.earth.vertices.is_empty()
            || geometry.earth.vertices.len() > side * side
            || geometry.earth.indices.len() != n * 3
            || geometry.earth.indices.len() > 6 * (side - 1) * (side - 1)
            || original_order.len() != n
            || original_order.iter().any(|&i| i >= n)
            || original_order
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != n
        {
            return Err("invalid exact page plan inputs".into());
        }
        let grid = ChunkGrid::new(geometry.spec.grid_side).map_err(str::to_owned)?;
        geometry.spec.validate(grid).map_err(str::to_owned)?;
        let face = frost_face(
            grid.cell_coords(geometry.spec.id)
                .ok_or("invalid page chunk")?
                .0,
        )
        .ok_or("invalid FrostFace")?;
        for v in &geometry.earth.vertices {
            if !v.body_position.is_finite()
                || !v.body_normal.is_finite()
                || (v.body_normal.length_squared() - 1.).abs() > 1e-7
                || !v.direction.is_finite()
                || (v.direction.length_squared() - 1.).abs() > 1e-7
                || terrain
                    .ground_position(v.direction)
                    .is_none_or(|p| p.distance(v.body_position) > 1e-6)
            {
                return Err("foreign or malformed page earth".into());
            }
        }
        let mut rows = Vec::with_capacity(n);
        let mut selections = Vec::with_capacity(n);
        for (i, ids) in geometry.earth.indices.chunks_exact(3).enumerate() {
            let ids: [u32; 3] = ids.try_into().map_err(|_| "invalid page topology")?;
            if ids
                .iter()
                .any(|&i| i as usize >= geometry.earth.vertices.len())
            {
                return Err("invalid page topology".into());
            }
            let source = ids.map(|i| geometry.earth.vertices[i as usize]);
            let triangle =
                RefinementTriangle::new(geometry.spec.id, i, face, source, frost, nominal)?;
            let mut selected = select(&triangle);
            if matches!(selected, Ok(None))
                && triangle.canonical_depth.iter().any(|&v| v != FULL_FROST)
            {
                selected = Err(RefinementError::UnknownSelection);
            }
            selections.push(selected);
            rows.push((
                original_order[i],
                ExactFrostPageRow {
                    triangle,
                    source_ids: ids,
                    selection: selected,
                },
            ));
        }
        preserve_certified_coarse_edges(&geometry.earth.indices, &mut selections)?;
        for ((_, row), selected) in rows.iter_mut().zip(selections) {
            row.selection = selected;
        }
        rows.sort_by_key(|(i, _)| *i);
        let rows = rows.into_iter().map(|(_, row)| row).collect();
        Ok(Self {
            geometry,
            frost,
            terrain_seed: terrain.seed(),
            terrain_settings: terrain.settings(),
            rows,
        })
    }
    pub fn selected_pages(&self) -> impl Iterator<Item = ExactFrostPageId> + '_ {
        self.rows.iter().enumerate().filter_map(|(i, row)| {
            matches!(row.selection, Ok(Some(_))).then_some(ExactFrostPageId {
                chunk: self.geometry.spec.id,
                original_triangle: i,
            })
        })
    }
    pub fn unresolved_pages(
        &self,
    ) -> impl Iterator<Item = (ExactFrostPageId, RefinementError)> + '_ {
        self.rows.iter().enumerate().filter_map(|(i, row)| {
            row.selection.err().map(|err| {
                (
                    ExactFrostPageId {
                        chunk: self.geometry.spec.id,
                        original_triangle: i,
                    },
                    err,
                )
            })
        })
    }
    fn row(&self, id: ExactFrostPageId) -> Option<&ExactFrostPageRow> {
        (id.chunk == self.geometry.spec.id)
            .then(|| self.rows.get(id.original_triangle))
            .flatten()
    }
    /// Dirty tile routing is conservative and includes the actual shoulder and
    /// neighbouring cube charts. For retained pages exact tile equality below
    /// is authoritative; unrelated dirty events need not rebuild their meshes.
    pub fn page_intersects_dirty(
        &self,
        id: ExactFrostPageId,
        dirty: &DirtyFrostTiles,
    ) -> Result<bool, RefinementError> {
        if !dirty.matches(self.frost) {
            return Err(RefinementError::InvalidInput);
        }
        dirty.intersects_refinement(&self.row(id).ok_or(RefinementError::InvalidInput)?.triangle)
    }
    pub fn can_retain(&self, w: &ExactFrostPageWitness) -> bool {
        let Some(row) = self.row(w.id) else {
            return false;
        };
        let t = &row.triangle;
        w.spec == self.geometry.spec
            && w.chunk_origin_body == self.geometry.chunk_origin_body
            && w.terrain_seed == self.terrain_seed
            && w.terrain_settings == self.terrain_settings
            && row.selection == Ok(Some(w.preserve))
            && w.source_ids == row.source_ids
            && w.triangle.source == t.source
            && w.triangle.cell_rect == t.cell_rect
            && w.triangle.canonical_depth == t.canonical_depth
            && w.triangle.face_resolution == t.face_resolution
            && w.triangle.radius_m.to_bits() == t.radius_m.to_bits()
            && w.triangle.nominal_thickness_m.to_bits() == t.nominal_thickness_m.to_bits()
            && w.tiles
                .iter()
                .all(|(k, expected)| self.frost.tile_state(*k) == Some(expected.as_ref()))
    }
    /// Exact preflight logical scan charge, independent of CPU timing. A
    /// worker may schedule only pages fitting its remaining local cell budget;
    /// no same-frame need to build the entire group. This is not a cache hit.
    pub fn page_cell_charge(&self, id: ExactFrostPageId) -> Result<usize, RefinementError> {
        let row = self.row(id).ok_or(RefinementError::InvalidInput)?;
        row.selection?.ok_or(RefinementError::InvalidInput)?;
        let count = row
            .triangle
            .shoulder_rects()?
            .iter()
            .map(|r| r.cell_count())
            .sum::<u64>();
        if count > MAX_REFINEMENT_CELLS as u64 {
            return Err(RefinementError::ComplexityLimit);
        }
        Ok(count as usize)
    }
    pub fn build_page(
        &self,
        id: ExactFrostPageId,
        cell_budget: usize,
    ) -> Result<ExactFrostPage, RefinementError> {
        let row = self.row(id).ok_or(RefinementError::InvalidInput)?;
        let preserve = row.selection?.ok_or(RefinementError::InvalidInput)?;
        let t = &row.triangle;
        let exact = refine_exact(
            t,
            self.frost,
            cell_budget.min(MAX_REFINEMENT_CELLS),
            preserve,
        )?;
        let area = polygon_area(&t.cell_triangle).abs();
        if (exact.clear_projected_cells2 + exact.covered_projected_cells2 - area).abs()
            > (area * 1e-8).max(1e-7)
            || (exact.scanned_cells as u64) < t.cell_rect.cell_count()
        {
            return Err(RefinementError::InvalidInput);
        }
        let edges = page_edges(row, &exact.mesh)?;
        let mut keys = BTreeSet::new();
        for r in t.shoulder_rects()? {
            let (x0, x1, y0, y1) = r.tile_bounds(self.frost.tile_edge());
            for x in x0..=x1 {
                for y in y0..=y1 {
                    keys.insert(FrostTileKey { face: r.face, x, y });
                    if keys.len() > MAX_REFINEMENT_CELLS {
                        return Err(RefinementError::ComplexityLimit);
                    }
                }
            }
        }
        let mut tiles = Vec::with_capacity(keys.len());
        let mut bytes = keys.len() * std::mem::size_of::<TileWitness>();
        for k in keys {
            let s = self
                .frost
                .tile_state(k)
                .ok_or(RefinementError::InvalidInput)?;
            bytes = bytes
                .checked_add(match s {
                    Some(FrostTileState::Mixed(v)) => v.len(),
                    _ => 0,
                })
                .ok_or(RefinementError::ComplexityLimit)?;
            if bytes > MAX_CACHE_TILE_BYTES {
                return Err(RefinementError::ComplexityLimit);
            }
            tiles.push((k, s.cloned()));
        }
        let witness = ExactFrostPageWitness {
            id,
            spec: self.geometry.spec,
            chunk_origin_body: self.geometry.chunk_origin_body,
            terrain_seed: self.terrain_seed,
            terrain_settings: self.terrain_settings,
            triangle: t.clone(),
            source_ids: row.source_ids,
            preserve,
            tiles,
            edges,
            vertices: exact.mesh.vertices.len(),
            indices: exact.mesh.indices.len(),
            clear_cells2: exact.clear_projected_cells2,
            covered_cells2: exact.covered_projected_cells2,
            scanned_cells: exact.scanned_cells,
        };
        Ok(ExactFrostPage {
            mesh: exact.mesh,
            witness,
        })
    }
    pub fn finish_group<'w>(
        &self,
        witnesses: impl IntoIterator<Item = &'w ExactFrostPageWitness>,
        budget: ExactFrostGroupBudget,
    ) -> Result<ExactFrostCoarseGroup, String> {
        if self.unresolved_pages().next().is_some() {
            return Err("unresolved exact page selection".into());
        }
        let mut ready = BTreeMap::new();
        let mut mesh_bytes = 0usize;
        let mut witness_bytes = 0usize;
        for w in witnesses {
            if !self.can_retain(w) || ready.insert(w.id, w).is_some() {
                return Err("foreign, stale or duplicate exact page witness".into());
            }
            mesh_bytes = mesh_bytes
                .checked_add(w.mesh_payload_bytes())
                .ok_or("page group mesh budget overflow")?;
            witness_bytes = witness_bytes
                .checked_add(w.retained_witness_bytes())
                .ok_or("page group witness budget overflow")?;
            if ready.len() > budget.max_pages.min(MAX_EXACT_PAGE_GROUP_PAGES)
                || mesh_bytes > budget.max_mesh_payload_bytes
                || witness_bytes > budget.max_retained_witness_bytes
            {
                return Err("exact page group residency budget exhausted".into());
            }
        }
        if self.selected_pages().any(|id| !ready.contains_key(&id)) {
            return Err("missing exact page, retain complete previous resident".into());
        }
        let mut edges = BTreeMap::<(u32, u32), Vec<(usize, usize)>>::new();
        for (i, row) in self.rows.iter().enumerate() {
            for edge in 0..3 {
                let (a, b) = (row.source_ids[edge], row.source_ids[(edge + 1) % 3]);
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((i, edge));
            }
        }
        let lookup = |i| {
            ready
                .get(&ExactFrostPageId {
                    chunk: self.geometry.spec.id,
                    original_triangle: i,
                })
                .copied()
        };
        let mut outer_pages = Vec::new();
        for adjacent in edges.values() {
            if let [(a, ae)] = adjacent.as_slice() {
                if let Some(w) = lookup(*a) {
                    outer_pages.push((w.id, *ae));
                }
            }
            if let [(a, ae), (b, be)] = adjacent.as_slice() {
                match (lookup(*a), lookup(*b)) {
                    (Some(a), Some(b)) if !page_same_edge(&a.edges[*ae], &b.edges[*be]) => {
                        return Err("incompatible exact page seam".into());
                    }
                    (Some(w), None)
                        if !w.preserve[*ae] || !page_preserves_chord(&self.rows[*a], *ae, w) =>
                    {
                        return Err("exact page does not match certified coarse chord".into());
                    }
                    (None, Some(w))
                        if !w.preserve[*be] || !page_preserves_chord(&self.rows[*b], *be, w) =>
                    {
                        return Err("exact page does not match certified coarse chord".into());
                    }
                    _ => {}
                }
            }
        }
        // All unselected rows were explicitly certified full/pristine. Keep
        // only those original coarse triangles; no deferred/fake-clear hole.
        let coarse_count = self.rows.iter().filter(|r| r.selection == Ok(None)).count();
        let coarse_bytes = self.geometry.earth.vertices.len() * 32 + coarse_count * 3 * 4;
        mesh_bytes = mesh_bytes
            .checked_add(coarse_bytes)
            .ok_or("page group coarse budget overflow")?;
        if mesh_bytes > budget.max_mesh_payload_bytes {
            return Err("exact page plus coarse residency budget exhausted".into());
        }
        let nominal = self
            .rows
            .first()
            .ok_or("empty page plan")?
            .triangle
            .nominal_thickness_m;
        let coarse = SurfaceMeshData {
            vertices: self
                .geometry
                .earth
                .vertices
                .iter()
                .copied()
                .map(|v| displaced_snow_vertex(v, FULL_FROST, nominal))
                .collect(),
            indices: self
                .rows
                .iter()
                .filter(|r| r.selection == Ok(None))
                .flat_map(|r| r.source_ids)
                .collect(),
        };
        Ok(ExactFrostCoarseGroup {
            spec: self.geometry.spec,
            chunk_origin_body: self.geometry.chunk_origin_body,
            coarse,
            pages: ready.keys().copied().collect(),
            outer_pages,
            mesh_payload_bytes: mesh_bytes,
            retained_witness_bytes: witness_bytes,
        })
    }
}

impl GlobalFrostShell {
    pub fn build(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
    ) -> Result<Self, String> {
        Self::build_impl(
            geometry,
            terrain,
            frost,
            nominal,
            None,
            false,
            MAX_CHUNK_REFINEMENT_CELLS,
        )
    }
    /// Visual-only, hard-bounded fixed lattice. No exact contour subdivision,
    /// bevel searches, canonical area checks, or retries. Samples can miss
    /// sub-lattice frost or clear pockets; authored Earth is never mutated.
    /// Outer source edges interpolate the displaced base endpoints (the same
    /// coarse chord as ordinary frozen shells), including across cube faces.
    /// Caller must explicitly opt in and keep exact coverage/gates unclaimed.
    pub fn build_simple_bounded(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
    ) -> Result<Self, String> {
        const TRIANGLE_CAP: usize = 32_768;
        const VERTEX_CAP: usize = 98_304;
        if terrain.radius_m().to_bits() != frost.radius_m().to_bits()
            || !nominal.is_finite() || nominal <= 0. || nominal > terrain.radius_m()*0.1 {
            return Err("invalid simple snow reference or thickness".into());
        }
        let grid=ChunkGrid::new(geometry.spec.grid_side).map_err(str::to_owned)?;
        geometry.spec.validate(grid).map_err(str::to_owned)?;
        let earth=&geometry.earth;
        let source_count=earth.triangle_count();
        let side=usize::from(geometry.spec.segments)+1;
        if earth.vertices.is_empty() || earth.vertices.len()>side*side || earth.indices.len()%3!=0 ||
            earth.indices.len()>6*(side-1)*(side-1) || earth.indices.iter().any(|&i| i as usize>=earth.vertices.len()) || source_count>TRIANGLE_CAP {
            return Err("invalid static Earth topology for simple snow".into());
        }
        let steps=[4usize,2,1].into_iter().find(|&n|source_count*n*n<=TRIANGLE_CAP).ok_or("simple snow lattice cap")?;
        let per_triangle=(steps+1)*(steps+2)/2;
        if source_count*per_triangle>VERTEX_CAP { return Err("simple snow vertex cap".into()); }
        let boundary=ChunkEdge::ALL.into_iter().flat_map(|edge|geometry.edge(edge).windows(2).map(|p| {
            (p[0].min(p[1]),p[0].max(p[1]))
        })).collect::<BTreeSet<_>>();
        let depths=earth.vertices.iter().map(|&v|sample_depth(frost,v)).collect::<Result<Vec<_>,_>>()?;
        let mut shell=SurfaceMeshData{vertices:Vec::with_capacity(source_count*per_triangle),indices:Vec::with_capacity(3*source_count*steps*steps)};
        let mut stats=GlobalFrostStats{earth_vertices:earth.vertices.len(),earth_triangles:source_count,..Default::default()};
        for tri in earth.indices.chunks_exact(3) {
            let ids=[tri[0],tri[1],tri[2]];
            let source=ids.map(|i|earth.vertices[i as usize]);
            let depth=ids.map(|i|depths[i as usize]);
            let start=shell.vertices.len() as u32;
            let mut positive=[false;15];
            // Fixed barycentric lattice indices; each source triangle has at
            // most 15 vertices and 16 output triangles, no topology growth.
            let row=|i:usize,j:usize| i*(steps+1)-i*i.saturating_sub(1)/2+j;
            for i in 0..=steps { for j in 0..=steps-i {
                let iw=[steps-i-j,i,j];
                let w=iw.map(|v|v as f64/steps as f64);
                let base=source.iter().zip(w).map(|(v,s)|v.body_position*s).sum::<DVec3>();
                let normal=source.iter().zip(w).map(|(v,s)|v.body_normal*s).sum::<DVec3>().try_normalize().ok_or("invalid simple snow support normal")?;
                let direction=base.try_normalize().ok_or("invalid simple snow support direction")?;
                let dominant=(0..3).max_by_key(|&k|iw[k]).unwrap();
                let mut v=SurfaceVertex {
                    body_position:base,body_normal:normal,direction,
                    uv0:std::array::from_fn(|k|source.iter().zip(w).map(|(v,s)|f64::from(v.uv0[k])*s).sum::<f64>() as f32),
                    support_elevation_m:source.iter().zip(w).map(|(v,s)|v.support_elevation_m*s).sum(),
                    moisture:source.iter().zip(w).map(|(v,s)|f64::from(v.moisture)*s).sum::<f64>() as f32,
                    water_kind:source[dominant].water_kind,
                };
                let active;
                if iw[dominant]==steps {
                    v=displaced_snow_vertex(source[dominant],depth[dominant],nominal);
                    active=depth[dominant]>0;
                } else {
                    let opposite=iw.iter().position(|&x|x==0);
                    let on_outer=opposite.is_some_and(|k|{
                        let a=ids[(k+1)%3];let b=ids[(k+2)%3];
                        boundary.contains(&(a.min(b),a.max(b)))
                    });
                    if on_outer {
                        v.body_position=source.iter().zip(depth).zip(w).map(|((v,d),s)|displaced_snow_vertex(*v,d,nominal).body_position*s).sum();
                        active=(0..3).any(|k|iw[k]>0&&depth[k]>0);
                    } else {
                        let d=sample_depth(frost,v)?;
                        v=displaced_snow_vertex(v,d,nominal);active=d>0;
                    }
                }
                // Opaque snow tapers to zero thickness (never alpha); only
                // entirely zero-sampled triangles are omitted. No exact claim.
                positive[row(i,j)]=active;
                shell.vertices.push(v);
            }}
            let mut emit=|a:usize,b:usize,c:usize| {
                if positive[a]||positive[b]||positive[c] {
                    shell.indices.extend([start+a as u32,start+b as u32,start+c as u32]);
                    stats.coarse_triangles+=1;
                } else { stats.omitted_clear_triangles+=1; }
            };
            for i in 0..steps { for j in 0..steps-i {
                emit(row(i,j),row(i+1,j),row(i,j+1));
                if i+j+1<steps { emit(row(i+1,j),row(i+1,j+1),row(i,j+1)); }
            }}
            for k in 0..3 {
                stats.max_coarse_edge_m=stats.max_coarse_edge_m.max(source[k].body_position.distance(source[(k+1)%3].body_position)/steps as f64);
            }
        }
        debug_assert!(shell.vertices.len()<=VERTEX_CAP&&shell.triangle_count()<=TRIANGLE_CAP);
        // No requested/refined/deferred exact counts fabricated. Explicitly
        // distinguish this drawable approximate state from a proven exact shell.
        Ok(Self{spec:geometry.spec,chunk_origin_body:geometry.chunk_origin_body,shell,stats,refined_triangles:Vec::new(),deferred_exact_triangles:Vec::new(),strict_exact_candidate:true,simple_bounded_visual:true,deferred_mesh_counts:None,radius_m:terrain.radius_m(),terrain_seed:terrain.seed(),terrain_settings:terrain.settings(),nominal})
    }
    /// Caller can select exact near triangles by cell_rect, dirty tile keys,
    /// observer radius, or retain previous `refined_triangles`. The callback
    /// receives its remaining *chunk* cell budget and should call refine_exact.
    /// Only successful full replacements suppress their coarse triangle.
    pub fn build_with_refinement(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
        mut refine: impl FnMut(
            &RefinementTriangle,
            &FrostSurface,
            usize,
        ) -> Result<Option<ExactRefinement>, RefinementError>,
    ) -> Result<Self, String> {
        Self::build_impl(
            geometry,
            terrain,
            frost,
            nominal,
            Some(&mut refine),
            false,
            MAX_CHUNK_REFINEMENT_CELLS,
        )
    }
    /// Progressive exact candidate regeneration. The supplied stable original
    /// order maps camera-prioritized Earth indices to their original IDs. Work
    /// is bounded per invocation; completed exact tiles survive later retries
    /// only when their actual canonical shoulder witnesses are unchanged.
    /// The returned shell is still a CANDIDATE. Caller must retain an already
    /// published exact resident until all of its previous refinements exist in
    /// this candidate, and may never declare deferred work exact or current.
    pub fn build_with_cached_refinement(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
        cache: &mut ExactRefinementCache,
        original_order: &[usize],
        mut select: impl FnMut(&RefinementTriangle) -> Result<Option<[bool; 3]>, RefinementError>,
    ) -> Result<Self, String> {
        let n = geometry.earth.triangle_count();
        if original_order.len() != n
            || original_order.iter().any(|&i| i >= n)
            || original_order
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != n
        {
            return Err("invalid original exact frost triangle ordering".into());
        }
        // Select the whole bounded request before opening any interior
        // edge. A selected member must not see an unselected coarse neighbor
        // as if its own matching exact geometry were already present.
        if geometry.earth.indices.len() != n * 3
            || geometry
                .earth
                .indices
                .iter()
                .any(|&i| i as usize >= geometry.earth.vertices.len())
        {
            return Err("invalid Earth indices in exact selection".into());
        }
        let grid = ChunkGrid::new(geometry.spec.grid_side).map_err(str::to_owned)?;
        geometry.spec.validate(grid).map_err(str::to_owned)?;
        let face = frost_face(
            grid.cell_coords(geometry.spec.id)
                .ok_or("invalid exact chunk")?
                .0,
        )
        .ok_or("invalid FrostFace")?;
        let mut selections = Vec::with_capacity(n);
        for (index, tri) in geometry.earth.indices.chunks_exact(3).enumerate() {
            let source = [tri[0], tri[1], tri[2]].map(|i| geometry.earth.vertices[i as usize]);
            let t = RefinementTriangle::new(geometry.spec.id, index, face, source, frost, nominal)?;
            let mut selected = select(&t);
            // Certified full-pristine coarse geometry cannot have any
            // actual non-full corner. If a calling query disagrees, defer
            // rather than exposing the unproven coarse interpolant.
            if matches!(selected, Ok(None)) && t.canonical_depth.iter().any(|&v| v != FULL_FROST) {
                selected = Err(RefinementError::UnknownSelection);
            }
            selections.push(selected);
        }
        preserve_certified_coarse_edges(&geometry.earth.indices, &mut selections)?;
        let mut refine = |triangle: &RefinementTriangle, frost: &FrostSurface, cap| {
            let Some(preserve) = selections[triangle.triangle_index]? else {
                return Ok(None);
            };
            cache
                .resolve(
                    original_order[triangle.triangle_index],
                    triangle,
                    frost,
                    cap,
                    preserve,
                    &original_order[triangle.triangle_index + 1..],
                )
                .map(Some)
        };
        Self::build_impl(
            geometry,
            terrain,
            frost,
            nominal,
            Some(&mut refine),
            true,
            MAX_CHUNK_REFINEMENT_CELLS,
        )
    }

    /// Native strict path: select and certify actual exact fragments before
    /// any aggregate CPU mesh is assembled. Deferred candidates carry only
    /// exact/deferred metadata and logical counts; they cannot be published
    /// or used as seam proofs. The original strict builder above remains an
    /// independent reference for complete mesh ordering and deferral tests.
    pub fn build_with_cached_refinement_deferred_assembly(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
        cache: &mut ExactRefinementCache,
        original_order: &[usize],
        select: impl FnMut(&RefinementTriangle) -> Result<Option<[bool; 3]>, RefinementError>,
    ) -> Result<Self, String> {
        Self::prepare_native_refinement(geometry, terrain, frost, nominal, cache, original_order, select)?
            .build(cache)
    }

    /// Compute the exact immutable input to repeated bounded native solves.
    /// A handle borrows the actual geometry, canonical FrostSurface, terrain
    /// and ordering for its lifetime; it cannot outlive or be rebound to a
    /// new immutable cut. The caller must prepare anew for a new seam policy.
    pub fn prepare_native_refinement<'a>(
        geometry: &'a ChunkGeometry,
        terrain: &'a ForestTerrain,
        frost: &'a FrostSurface,
        nominal: f64,
        cache: &mut ExactRefinementCache,
        original_order: &'a [usize],
        mut select: impl FnMut(&RefinementTriangle) -> Result<Option<[bool; 3]>, RefinementError>,
    ) -> Result<PreparedNativeRefinement<'a>, String> {
        if terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
            return Err("Forest snow/terrain reference radius mismatch".into());
        }
        if !nominal.is_finite() || nominal <= 0.0 || nominal > terrain.radius_m() * 0.1 {
            return Err("invalid nominal snow thickness".into());
        }
        let grid = ChunkGrid::new(geometry.spec.grid_side).map_err(str::to_owned)?;
        geometry.spec.validate(grid).map_err(str::to_owned)?;
        let face = frost_face(
            grid.cell_coords(geometry.spec.id)
                .ok_or("invalid exact chunk")?
                .0,
        )
        .ok_or("invalid FrostFace")?;
        let earth = &geometry.earth;
        let n = earth.triangle_count();
        let stride = usize::from(geometry.spec.segments) + 1;
        if earth.vertices.is_empty()
            || earth.vertices.len() > stride * stride
            || earth.indices.len() != n * 3
            || earth.indices.len() > 6 * (stride - 1) * (stride - 1)
            || earth
                .indices
                .iter()
                .any(|&i| i as usize >= earth.vertices.len())
        {
            return Err("invalid static earth topology for frost shell".into());
        }
        if original_order.len() != n
            || original_order.iter().any(|&i| i >= n)
            || original_order
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != n
        {
            return Err("invalid original exact frost triangle ordering".into());
        }
        #[cfg(feature = "perf-chrome-trace")]
        let support_span = bevy::log::info_span!("forest_snow_native_support").entered();
        // Ground samplers are immutable and fully determined by these
        // typed fields. Recheck all actual source vertex bits before reuse,
        // never infer immutable support from a chunk ID or cache hit alone.
        if !cache
            .static_support
            .as_ref()
            .is_some_and(|w| w.matches(geometry, terrain))
        {
            for &v in &earth.vertices {
                if !v.body_position.is_finite()
                    || !v.body_normal.is_finite()
                    || (v.body_normal.length_squared() - 1.0).abs() > 1e-7
                    || !v.direction.is_finite()
                    || (v.direction.length_squared() - 1.0).abs() > 1e-7
                {
                    return Err("invalid earth vertex/normal for frost shell".into());
                }
                let actual = terrain
                    .ground_position(v.direction)
                    .ok_or("invalid terrain support direction")?;
                if actual.distance(v.body_position) > 1e-6 {
                    return Err("snow shell received foreign static terrain geometry".into());
                }
            }
            cache.static_support = Some(StaticSupportWitness {
                spec: geometry.spec,
                seed: terrain.seed(),
                radius_bits: terrain.radius_m().to_bits(),
                settings: terrain.settings(),
                recipe: terrain.selected_planet_recipe(),
                vertices: earth.vertices.clone().into_boxed_slice(),
            });
        }
        // Exactly the same actual corner bytes as old per-triangle reads,
        // once per immutable source vertex in this current FrostSurface.
        let depth = earth
            .vertices
            .iter()
            .copied()
            .map(|v| sample_depth(frost, v))
            .collect::<Result<Vec<_>, _>>()?;
        #[cfg(feature = "perf-chrome-trace")]
        drop(support_span);
        #[cfg(feature = "perf-chrome-trace")]
        let select_span = bevy::log::info_span!("forest_snow_native_select").entered();
        let mut triangles = Vec::with_capacity(n);
        let mut selections = Vec::with_capacity(n);
        let mut stats = GlobalFrostStats {
            earth_vertices: earth.vertices.len(),
            earth_triangles: n,
            ..Default::default()
        };
        for (index, tri) in earth.indices.chunks_exact(3).enumerate() {
            let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let source = ids.map(|i| earth.vertices[i]);
            for i in 0..3 {
                stats.max_coarse_edge_m = stats.max_coarse_edge_m.max(
                    source[i]
                        .body_position
                        .distance(source[(i + 1) % 3].body_position),
                );
            }
            let corners = ids.map(|i| depth[i]);
            let t = RefinementTriangle::new_with_depth(
                geometry.spec.id,
                index,
                face,
                source,
                frost,
                nominal,
                || Ok(corners),
            )?;
            let mut selected = select(&t);
            if matches!(selected, Ok(None)) && corners.iter().any(|&d| d != FULL_FROST) {
                selected = Err(RefinementError::UnknownSelection);
            }
            triangles.push(t);
            selections.push(selected);
        }
        // Caller-preserved edges are actual outer chunk chords, before
        // internal certified-pristine neighbours add their own chord flags.
        // Discover a genuine external NeedRefinedNeighbor early under the
        // SAME chunk budget rather than after hundreds of interior retries.
        // Do not infer demand merely from dirty selection; the real exact
        // solver still validates every boundary and issues the only error.
        // Stable partition retains original priority within each class.
        let mut work_order = Vec::with_capacity(n);
        work_order.extend(
            (0..n).filter(
                |&i| matches!(selections[i],Ok(Some(flags)) if flags.into_iter().any(|b|b)),
            ),
        );
        let outer_count = work_order.len();
        if outer_count == 0 || outer_count == n {
            work_order.clear();
            work_order.extend(0..n);
        } else {
            work_order.extend((0..n).filter(
                |&i| !matches!(selections[i],Ok(Some(flags)) if flags.into_iter().any(|b|b)),
            ));
        }
        let work_original = work_order
            .iter()
            .map(|&i| original_order[i])
            .collect::<Vec<_>>();
        preserve_certified_coarse_edges(&earth.indices, &mut selections)?;
        #[cfg(feature = "perf-chrome-trace")]
        drop(select_span);
        Ok(PreparedNativeRefinement {
            geometry, terrain, frost, nominal, original_order, depth, triangles,
            selections, work_order, work_original, outer_count, initial_stats: stats,
        })
    }

    fn build_prepared_native(
        prepared: &PreparedNativeRefinement<'_>,
        cache: &mut ExactRefinementCache,
    ) -> Result<Self, String> {
        let geometry = prepared.geometry;
        let terrain = prepared.terrain;
        let frost = prepared.frost;
        let nominal = prepared.nominal;
        let earth = &geometry.earth;
        let n = prepared.triangles.len();
        let original_order = prepared.original_order;
        let depth = &prepared.depth;
        let triangles = &prepared.triangles;
        let selections = &prepared.selections;
        let work_order = &prepared.work_order;
        let work_original = &prepared.work_original;
        let outer_count = prepared.outer_count;
        let mut stats = prepared.initial_stats.clone();
        #[cfg(feature = "perf-chrome-trace")]
        let solve_span = bevy::log::info_span!("forest_snow_native_resolve").entered();
        // Selected exact fragments remain immutable and shared. No work
        // charge changes; a previous tile witness is rechecked against
        // current actual bytes by resolve_shared on every use.
        let mut tile_lookup = NativeTileLookup::new(frost);
        let mut ready = Vec::<(usize, Arc<ExactRefinement>)>::new();
        let mut refined_triangles = Vec::new();
        let mut deferred_exact_triangles = Vec::new();
        let mut remaining = MAX_CHUNK_REFINEMENT_CELLS;
        let (mut extra_vertices, mut extra_indices) = (0usize, 0usize);
        for (work_index, &index) in work_order.iter().enumerate() {
            let t = &triangles[index];
            let selection = &selections[index];
            if remaining == 0 {
                stats.refinement_budget_exhausted = true;
            }
            let result = match selection {
                Ok(None) => {
                    // Selection was certified pristine at all actual source
                    // corners above. The original coarse path adds one face.
                    stats.coarse_triangles += 1;
                    continue;
                }
                Ok(Some(preserve)) => cache.resolve_shared(
                    original_order[index],
                    t,
                    frost,
                    remaining.min(MAX_REFINEMENT_CELLS),
                    *preserve,
                    // Retain already solved externally constrained rows
                    // ahead of later work even if their final draw index
                    // is later. The same cache and mesh caps still apply.
                    &work_original[work_index + 1..],
                    |key| tile_lookup.get(key),
                ),
                Err(e) => Err(*e),
            };
            stats.requested_exact_refinements += 1;
            let reason = match result {
                Ok((exact, reused)) => {
                    let charged = if reused { 0 } else { exact.work_cells };
                    if charged > remaining.min(MAX_REFINEMENT_CELLS) {
                        return Err("exact frost refinement exceeded provided chunk budget".into());
                    }
                    remaining = remaining.saturating_sub(charged);
                    stats.scanned_refinement_cells += charged;
                    let area = polygon_area(&t.cell_triangle).abs();
                    let sum = exact.clear_projected_cells2 + exact.covered_projected_cells2;
                    if (sum - area).abs() > (area * 1e-8).max(1e-7)
                        || (exact.scanned_cells as u64) < t.cell_rect.cell_count()
                    {
                        return Err(
                            "exact frost refinement coverage does not match the source triangle"
                                .into(),
                        );
                    }
                    if exact.mesh.vertices.len() + extra_vertices > MAX_REFINED_VERTICES
                        || exact.mesh.indices.len() + extra_indices > MAX_REFINED_INDICES
                    {
                        stats.deferred_mesh_refinements += 1;
                        ExactCandidateDeferral::Mesh
                    } else {
                        extra_vertices += exact.mesh.vertices.len();
                        extra_indices += exact.mesh.indices.len();
                        stats.refined_triangles += 1;
                        stats.simplified_positive_quads += exact.simplified_positive_quads;
                        stats.simplified_positive_patches += exact.simplified_positive_patches;
                        stats.max_simplified_center_error_m = stats
                            .max_simplified_center_error_m
                            .max(exact.max_simplified_center_error_m);
                        stats.max_simplified_normal_error = stats
                            .max_simplified_normal_error
                            .max(exact.max_simplified_normal_error);
                        stats.reused_refinements += usize::from(reused);
                        refined_triangles.push(index);
                        if exact.covered_projected_cells2 == 0.0 {
                            stats.omitted_clear_triangles += 1;
                        }
                        ready.push((index, exact));
                        continue;
                    }
                }
                Err(error) => {
                    let reason = match error {
                        RefinementError::NeedRefinedNeighbor => {
                            stats.deferred_neighbour_refinements += 1;
                            ExactCandidateDeferral::Neighbor
                        }
                        RefinementError::WorkLimit => {
                            stats.deferred_work_refinements += 1;
                            ExactCandidateDeferral::Work
                        }
                        RefinementError::ComplexityLimit => {
                            stats.deferred_complexity_refinements += 1;
                            ExactCandidateDeferral::Complexity
                        }
                        RefinementError::UnknownSelection => {
                            stats.deferred_unknown_selections += 1;
                            ExactCandidateDeferral::UnknownSelection
                        }
                        RefinementError::InvalidInput => {
                            return Err("invalid exact frost refinement".into());
                        }
                    };
                    if remaining > 0 && error != RefinementError::UnknownSelection {
                        let estimated = t
                            .shoulder_rects()
                            .map(|rs| rs.iter().map(|r| r.cell_count()).sum::<u64>())
                            .unwrap_or(MAX_REFINEMENT_CELLS as u64);
                        let attempted =
                            estimated.min(remaining.min(MAX_REFINEMENT_CELLS) as u64) as usize;
                        remaining = remaining.saturating_sub(attempted);
                    }
                    reason
                }
            };
            stats.deferred_refinements += 1;
            deferred_exact_triangles.push((index, reason));
            // Logical counts match the old opaque fallback. Unlike the
            // reference writer, the native path emits NO such vertices.
            stats.unresolved_coarse_triangles += 1;
            stats.coarse_triangles += 1;
        }
        #[cfg(feature = "perf-chrome-trace")]
        drop(solve_span);
        // The scheduling priority never becomes a draw/identity order.
        // Restore the exact supplied Earth order before recording metadata
        // or assembling a complete candidate.
        if outer_count > 0 && outer_count < n {
            ready.sort_unstable_by_key(|(i, _)| *i);
            refined_triangles.sort_unstable();
            deferred_exact_triangles.sort_unstable_by_key(|(i, _)| *i);
        }
        let complete = stats.requested_exact_refinements == stats.refined_triangles
            && deferred_exact_triangles.is_empty();
        let (shell, deferred_mesh_counts) = if complete {
            #[cfg(feature = "perf-chrome-trace")]
            let _assemble_span =
                bevy::log::info_span!("forest_snow_native_assemble_complete").entered();
            let mut shell = SurfaceMeshData {
                vertices: Vec::with_capacity(earth.vertices.len() + extra_vertices),
                indices: Vec::with_capacity(stats.coarse_triangles * 3 + extra_indices),
            };
            for (&v, &scalar) in earth.vertices.iter().zip(depth) {
                shell
                    .vertices
                    .push(displaced_snow_vertex(v, scalar, nominal));
            }
            let mut ready = ready.into_iter().peekable();
            for (index, tri) in earth.indices.chunks_exact(3).enumerate() {
                if ready.peek().is_some_and(|(i, _)| *i == index) {
                    let (_, exact) = ready.next().expect("selected exact fragment");
                    let first = shell.vertices.len() as u32;
                    shell.vertices.extend_from_slice(&exact.mesh.vertices);
                    shell
                        .indices
                        .extend(exact.mesh.indices.iter().map(|&i| first + i));
                } else {
                    shell.indices.extend_from_slice(tri);
                }
            }
            debug_assert!(ready.next().is_none());
            (shell, None)
        } else {
            (
                SurfaceMeshData::default(),
                Some((
                    earth.vertices.len() + extra_vertices + 3 * deferred_exact_triangles.len(),
                    stats.coarse_triangles * 3 + extra_indices,
                )),
            )
        };
        Ok(GlobalFrostShell {
            spec: geometry.spec,
            chunk_origin_body: geometry.chunk_origin_body,
            shell,
            stats,
            refined_triangles,
            deferred_exact_triangles,
            strict_exact_candidate: true,
            simple_bounded_visual: false,
            deferred_mesh_counts,
            radius_m: terrain.radius_m(),
            terrain_seed: terrain.seed(),
            terrain_settings: terrain.settings(),
            nominal,
        })
    }

    fn build_impl(
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
        mut refine: Option<&mut Refiner<'_>>,
        permit_cache_hits: bool,
        chunk_refinement_budget: usize,
    ) -> Result<Self, String> {
        if terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
            return Err("Forest snow/terrain reference radius mismatch".into());
        }
        if !nominal.is_finite() || nominal <= 0.0 || nominal > terrain.radius_m() * 0.1 {
            return Err("invalid nominal snow thickness".into());
        }
        let grid = ChunkGrid::new(geometry.spec.grid_side).map_err(str::to_owned)?;
        geometry.spec.validate(grid).map_err(str::to_owned)?;
        let face = frost_face(
            grid.cell_coords(geometry.spec.id)
                .ok_or("invalid snow chunk")?
                .0,
        )
        .ok_or("invalid FrostFace")?;
        let earth = &geometry.earth;
        let n = usize::from(geometry.spec.segments) + 1;
        if earth.vertices.is_empty()
            || earth.vertices.len() > n * n
            || earth.indices.len() % 3 != 0
            || earth.indices.len() > 6 * (n - 1) * (n - 1)
            || earth
                .indices
                .iter()
                .any(|&i| i as usize >= earth.vertices.len())
        {
            return Err("invalid static earth topology for frost shell".into());
        }
        let mut depth = Vec::with_capacity(earth.vertices.len());
        let mut shell = SurfaceMeshData {
            vertices: Vec::with_capacity(earth.vertices.len()),
            indices: Vec::with_capacity(earth.indices.len()),
        };
        for &v in &earth.vertices {
            if !v.body_position.is_finite()
                || !v.body_normal.is_finite()
                || (v.body_normal.length_squared() - 1.0).abs() > 1e-7
                || !v.direction.is_finite()
                || (v.direction.length_squared() - 1.0).abs() > 1e-7
            {
                return Err("invalid earth vertex/normal for frost shell".into());
            }
            // Detect a foreign seed/settings geometry, not merely its radius.
            let exact = terrain
                .ground_position(v.direction)
                .ok_or("invalid terrain support direction")?;
            if exact.distance(v.body_position) > 1e-6 {
                return Err("snow shell received foreign static terrain geometry".into());
            }
            let scalar = sample_depth(frost, v)?;
            depth.push(scalar);
            shell
                .vertices
                .push(displaced_snow_vertex(v, scalar, nominal));
        }
        let mut stats = GlobalFrostStats {
            earth_vertices: earth.vertices.len(),
            earth_triangles: earth.triangle_count(),
            ..Default::default()
        };
        let mut refined_triangles = Vec::new();
        let mut deferred_exact_triangles = Vec::new();
        let mut clear_budget = MAX_CLEAR_PROBES_PER_CHUNK;
        let mut remaining = chunk_refinement_budget.min(MAX_CHUNK_REFINEMENT_CELLS);
        let (mut extra_vertices, mut extra_indices) = (0usize, 0usize);
        for (index, tri) in earth.indices.chunks_exact(3).enumerate() {
            let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let source = ids.map(|i| earth.vertices[i]);
            for i in 0..3 {
                stats.max_coarse_edge_m = stats.max_coarse_edge_m.max(
                    source[i]
                        .body_position
                        .distance(source[(i + 1) % 3].body_position),
                );
            }
            let corners = ids.map(|i| depth[i]);
            let all_zero = corners.iter().all(|&d| d == 0);
            let mut projected = None;
            if all_zero || refine.is_some() {
                projected = Some(RefinementTriangle::new(
                    geometry.spec.id,
                    index,
                    face,
                    source,
                    frost,
                    nominal,
                )?);
            }
            if let (Some(callback), Some(t)) = (refine.as_mut(), projected.as_ref()) {
                if remaining > 0 || permit_cache_hits {
                    if remaining == 0 {
                        stats.refinement_budget_exhausted = true;
                    }
                    match callback(t, frost, remaining.min(MAX_REFINEMENT_CELLS)) {
                        Ok(Some(exact)) => {
                            stats.requested_exact_refinements += 1;
                            let charged = if exact.reused { 0 } else { exact.work_cells };
                            if charged > remaining.min(MAX_REFINEMENT_CELLS) {
                                return Err(
                                    "exact frost refinement exceeded provided chunk budget".into(),
                                );
                            }
                            remaining = remaining.saturating_sub(charged);
                            stats.scanned_refinement_cells += charged;
                            let area = polygon_area(&t.cell_triangle).abs();
                            let sum = exact.clear_projected_cells2 + exact.covered_projected_cells2;
                            if (sum - area).abs() > (area * 1e-8).max(1e-7)
                                || (exact.scanned_cells as u64) < t.cell_rect.cell_count()
                            {
                                return Err("exact frost refinement coverage does not match the source triangle".into());
                            }
                            if exact.mesh.vertices.len() + extra_vertices > MAX_REFINED_VERTICES
                                || exact.mesh.indices.len() + extra_indices > MAX_REFINED_INDICES
                            {
                                stats.deferred_refinements += 1;
                                stats.deferred_mesh_refinements += 1;
                                deferred_exact_triangles
                                    .push((index, ExactCandidateDeferral::Mesh));
                            } else {
                                extra_vertices += exact.mesh.vertices.len();
                                extra_indices += exact.mesh.indices.len();
                                let first = shell.vertices.len() as u32;
                                shell.vertices.extend(exact.mesh.vertices);
                                shell
                                    .indices
                                    .extend(exact.mesh.indices.into_iter().map(|i| first + i));
                                stats.refined_triangles += 1;
                                stats.simplified_positive_quads += exact.simplified_positive_quads;
                                stats.simplified_positive_patches +=
                                    exact.simplified_positive_patches;
                                stats.max_simplified_center_error_m = stats
                                    .max_simplified_center_error_m
                                    .max(exact.max_simplified_center_error_m);
                                stats.max_simplified_normal_error = stats
                                    .max_simplified_normal_error
                                    .max(exact.max_simplified_normal_error);
                                stats.reused_refinements += if exact.reused { 1 } else { 0 };
                                refined_triangles.push(index);
                                if exact.covered_projected_cells2 == 0.0 {
                                    stats.omitted_clear_triangles += 1;
                                }
                                continue;
                            }
                        }
                        Ok(None) => {}
                        Err(
                            error @ (RefinementError::NeedRefinedNeighbor
                            | RefinementError::WorkLimit
                            | RefinementError::ComplexityLimit
                            | RefinementError::UnknownSelection),
                        ) => {
                            stats.requested_exact_refinements += 1;
                            let reason = match error {
                                RefinementError::NeedRefinedNeighbor => {
                                    stats.deferred_neighbour_refinements += 1;
                                    ExactCandidateDeferral::Neighbor
                                }
                                RefinementError::WorkLimit => {
                                    stats.deferred_work_refinements += 1;
                                    ExactCandidateDeferral::Work
                                }
                                RefinementError::ComplexityLimit => {
                                    stats.deferred_complexity_refinements += 1;
                                    ExactCandidateDeferral::Complexity
                                }
                                RefinementError::UnknownSelection => {
                                    stats.deferred_unknown_selections += 1;
                                    ExactCandidateDeferral::UnknownSelection
                                }
                                RefinementError::InvalidInput => unreachable!(),
                            };
                            deferred_exact_triangles.push((index, reason));
                            // A rejected exact attempt may already have scanned
                            // the complete shoulder. Charge its bounded search,
                            // not just the original triangle, even on failure.
                            let estimated = if error == RefinementError::UnknownSelection {
                                0
                            } else {
                                t.shoulder_rects()
                                    .map(|rs| rs.iter().map(|r| r.cell_count()).sum::<u64>())
                                    .unwrap_or(MAX_REFINEMENT_CELLS as u64)
                            };
                            let attempted =
                                estimated.min(remaining.min(MAX_REFINEMENT_CELLS) as u64) as usize;
                            remaining = remaining.saturating_sub(attempted);
                            stats.deferred_refinements += 1;
                        }
                        Err(RefinementError::InvalidInput) => {
                            return Err("invalid exact frost refinement".into());
                        }
                    }
                } else {
                    stats.refinement_budget_exhausted = true;
                }
            }
            if permit_cache_hits
                && deferred_exact_triangles
                    .last()
                    .is_some_and(|(i, _)| *i == index)
            {
                // Incomplete CANDIDATE only; never let canonical corner
                // samples punch a large coarse triangular hole or slant.
                // Keep this fallback wholly opaque. Native publication
                // refuses the entire incomplete candidate until exact.
                let first = shell.vertices.len() as u32;
                shell
                    .vertices
                    .extend(source.map(|v| displaced_snow_vertex(v, FULL_FROST, nominal)));
                shell.indices.extend([first, first + 1, first + 2]);
                stats.unresolved_coarse_triangles += 1;
                stats.coarse_triangles += 1;
                continue;
            }
            if !all_zero {
                shell.indices.extend_from_slice(tri);
                stats.coarse_triangles += 1;
                continue;
            }
            let t = projected.as_ref().unwrap();
            let proof = prove_clear(t, frost, &mut clear_budget);
            if matches!(proof, ClearProof::Clear) {
                stats.omitted_clear_triangles += 1;
                continue;
            }
            // The coarse corners have zero depth, but that is not proof of an
            // interior hole. Preserve an opaque wedge using a witnessed frozen
            // interior cell if possible. Without a positive interior witness
            // (e.g. budget exhaustion), keep conservative nominal snow at the
            // centroid, explicitly unresolved until exact local refinement.
            // Edges stay at the shared zero-depth vertices: no coplanar face
            // and no fake clear surface or displaced earth.
            stats.unresolved_coarse_triangles += 1;
            let center = (t.cell_triangle[0] + t.cell_triangle[1] + t.cell_triangle[2]) / 3.0;
            let (point, witness) = match proof {
                ClearProof::NonClear { point, depth }
                    if t.barycentric(point)
                        .is_some_and(|w| w.iter().all(|&x| x > 1e-8)) =>
                {
                    (point, Some(depth))
                }
                _ => (center, None),
            };
            let base = t
                .support_at(point)
                .ok_or("invalid unresolved frost triangle support")?;
            let scalar = witness.unwrap_or(sample_depth(frost, base)?);
            let scalar = if scalar == 0 { FULL_FROST } else { scalar };
            let middle = shell.vertices.len() as u32;
            shell
                .vertices
                .push(displaced_snow_vertex(base, scalar, nominal));
            shell.indices.extend([
                tri[0], tri[1], middle, tri[1], tri[2], middle, tri[2], tri[0], middle,
            ]);
            stats.coarse_triangles += 3;
        }
        stats.clear_probes = MAX_CLEAR_PROBES_PER_CHUNK - clear_budget;
        Ok(Self {
            spec: geometry.spec,
            chunk_origin_body: geometry.chunk_origin_body,
            shell,
            stats,
            refined_triangles,
            deferred_exact_triangles,
            strict_exact_candidate: permit_cache_hits,
            simple_bounded_visual: false,
            deferred_mesh_counts: None,
            radius_m: terrain.radius_m(),
            terrain_seed: terrain.seed(),
            terrain_settings: terrain.settings(),
            nominal,
        })
    }
    /// Truthful logical candidate size, even before an incomplete native
    /// request has any assembled CPU mesh.
    pub fn candidate_mesh_counts(&self)->(usize,usize) {
        self.deferred_mesh_counts.unwrap_or((self.shell.vertices.len(),self.shell.indices.len()))
    }
    pub fn nominal_thickness_m(&self) -> f64 {
        self.nominal
    }
    /// Conservative warning only: a coarse lattice can miss a small feature.
    /// A false result still doesn't promise exact clipping; use refine_exact
    /// for the actual cell boundary/11cm breath proof.
    pub fn coarse_undersamples(&self, diameter_m: f64) -> bool {
        !diameter_m.is_finite()
            || diameter_m <= 0.0
            || self.stats.max_coarse_edge_m > diameter_m * 0.5
    }
    /// Complete request gate. A strict cached candidate with ANY selected
    /// or unknown deferral is not a renderable current shell, even when it
    /// retained all previous IDs or started from a pristine resident.
    pub fn exact_candidate_complete(&self) -> bool {
        if self.simple_bounded_visual { return false; }
        !self.strict_exact_candidate
            || (self.stats.requested_exact_refinements == self.stats.refined_triangles
                && self.deferred_exact_triangles.is_empty())
    }
    pub fn simple_bounded_visual(&self) -> bool { self.simple_bounded_visual }
    /// A separately typed visual-only candidate is drawable, not exact coverage.
    pub fn visual_candidate_complete(&self) -> bool { self.simple_bounded_visual || self.exact_candidate_complete() }
    /// Compute from the actual current indexed shell (after any real native
    /// water support lift, before Bevy conversion). Pure proof, never grants
    /// permission to change another chunk or release a publication gate.
    pub fn outer_seam_witness(
        &self,
        geometry: &ChunkGeometry,
        edge: ChunkEdge,
    ) -> Result<GlobalFrostOuterSeam, String> {
        if !self.exact_candidate_complete() { return Err("incomplete exact outer snow candidate".into()); }
        self.outer_seam_witness_impl(geometry,edge)
    }
    /// A geometry-only witness, never an exact canonical coverage certificate.
    pub fn visual_outer_seam_witness(&self,geometry:&ChunkGeometry,edge:ChunkEdge)->Result<GlobalFrostOuterSeam,String>{
        if !self.simple_bounded_visual { return Err("not a simple bounded outer snow candidate".into()); }
        self.outer_seam_witness_impl(geometry,edge)
    }
    fn outer_seam_witness_impl(&self,geometry:&ChunkGeometry,edge:ChunkEdge)->Result<GlobalFrostOuterSeam,String>{
        if self.spec != geometry.spec
            || self.chunk_origin_body != geometry.chunk_origin_body
            || self.stats.earth_vertices != geometry.earth.vertices.len()
            || self.stats.earth_triangles != geometry.earth.triangle_count()
        {
            return Err("incomplete/foreign outer snow candidate".into());
        }
        let source = geometry
            .edge(edge)
            .iter()
            .map(|&i| {
                geometry
                    .earth
                    .vertices
                    .get(i as usize)
                    .map(|v| v.body_position)
                    .ok_or("invalid actual outer Earth index".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        if source.len() < 2
            || source.iter().any(|p| !p.is_finite())
            || source.windows(2).any(|p| p[0].distance(p[1]) <= 1e-7)
        {
            return Err("invalid actual outer Earth support".into());
        }
        let a = source[0]
            .try_normalize()
            .ok_or("invalid Earth seam direction")?;
        let b = source[source.len() - 1]
            .try_normalize()
            .ok_or("invalid Earth seam direction")?;
        let plane = a
            .cross(b)
            .try_normalize()
            .ok_or("invalid Earth seam plane")?;
        let coords: Vec<_> = self
            .shell
            .vertices
            .iter()
            .map(|v| {
                if v.direction.dot(plane).abs() <= 1e-10 {
                    outer_source_coordinate(&source, v.direction)
                } else {
                    None
                }
            })
            .collect();
        if self.shell.indices.len() % 3 != 0 {
            return Err("invalid indexed outer snow topology".into());
        }
        let mut segments = Vec::new();
        for tri in self.shell.indices.chunks_exact(3) {
            if tri.iter().any(|&i| i as usize >= coords.len()) {
                return Err("invalid outer snow index".into());
            }
            for i in 0..3 {
                let (mut a, mut b) = (tri[i] as usize, tri[(i + 1) % 3] as usize);
                let (Some(mut t0), Some(mut t1)) = (coords[a], coords[b]) else {
                    continue;
                };
                if t0 > t1 {
                    std::mem::swap(&mut a, &mut b);
                    std::mem::swap(&mut t0, &mut t1);
                }
                let (body0, body1) = (
                    self.shell.vertices[a].body_position,
                    self.shell.vertices[b].body_position,
                );
                if !body0.is_finite() || !body1.is_finite() {
                    return Err("invalid actual outer snow position".into());
                }
                if t1 - t0 <= PAGE_SEAM_T_EPS {
                    if body0.distance(body1) > PAGE_SEAM_M_EPS {
                        return Err("folded actual outer snow edge".into());
                    }
                    continue;
                }
                if segments.len() >= MAX_REFINED_INDICES {
                    return Err("outer seam witness bound".into());
                }
                segments.push(ExactFrostPageEdge {
                    t0,
                    t1,
                    body0,
                    body1,
                });
            }
        }
        segments.sort_by(|a, b| a.t0.total_cmp(&b.t0).then_with(|| a.t1.total_cmp(&b.t1)));
        if segments
            .windows(2)
            .any(|q| q[0].t1 - q[1].t0 > PAGE_SEAM_T_EPS)
        {
            return Err("overlapping actual outer snow edge intervals".into());
        }
        Ok(GlobalFrostOuterSeam {
            spec: self.spec,
            edge,
            source,
            segments,
            radius_m: self.radius_m,
            terrain_seed: self.terrain_seed,
            terrain_settings: self.terrain_settings,
            nominal: self.nominal,
        })
    }

    pub fn to_bevy_mesh(&self, frame: LocalFrame) -> Result<Option<Mesh>, String> {
        if !self.visual_candidate_complete() {
            return Err("incomplete exact frost candidate: retain actual previous resident".into());
        }
        if self.shell.is_empty() {
            Ok(None)
        } else {
            self.shell
                .to_bevy_mesh(frame)
                .map(Some)
                .map_err(str::to_owned)
        }
    }
    /// One resident chunk only. No rebuild for unrelated dirty keys. A changed
    /// LOD/edge key or immutable geometry identity forces a replacement even
    /// with empty dirty tiles. Callers with exact near refinements should use
    /// refresh_with_refinement and include retained refinement indices.
    pub fn refresh(
        &mut self,
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        dirty: &DirtyFrostTiles,
    ) -> Result<bool, String> {
        self.refresh_impl(geometry, terrain, frost, dirty, None)
    }
    pub fn refresh_with_refinement(
        &mut self,
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        dirty: &DirtyFrostTiles,
        mut refine: impl FnMut(
            &RefinementTriangle,
            &FrostSurface,
            usize,
        ) -> Result<Option<ExactRefinement>, RefinementError>,
    ) -> Result<bool, String> {
        self.refresh_impl(geometry, terrain, frost, dirty, Some(&mut refine))
    }
    fn refresh_impl(
        &mut self,
        geometry: &ChunkGeometry,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        dirty: &DirtyFrostTiles,
        refine: Option<&mut Refiner<'_>>,
    ) -> Result<bool, String> {
        if !dirty.matches(frost) || terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
            return Err("foreign frost dirty surface".into());
        }
        let geometry_changed = self.spec != geometry.spec
            || self.chunk_origin_body != geometry.chunk_origin_body
            || self.radius_m.to_bits() != terrain.radius_m().to_bits()
            || self.terrain_seed != terrain.seed()
            || self.terrain_settings != terrain.settings();
        if !geometry_changed {
            let grid = ChunkGrid::new(self.spec.grid_side).map_err(str::to_owned)?;
            if !dirty.intersects_chunk(grid, self.spec.id)? {
                return Ok(false);
            }
        }
        let next = Self::build_impl(
            geometry,
            terrain,
            frost,
            self.nominal,
            refine,
            false,
            MAX_CHUNK_REFINEMENT_CELLS,
        )?;
        *self = next;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{preview_streaming_mesh::build_chunk_mesh, streaming::ChunkLod};
    fn depth_rectangles_reference(
        r: FrostCellRect,
        frost: &FrostSurface,
    ) -> Result<Vec<DepthRect>, RefinementError> {
        let mut active: BTreeMap<(u32, u32, u8), DepthRect> = BTreeMap::new();
        let mut rects = Vec::new();
        for y in r.y0..r.y1 {
            let mut next = BTreeMap::new();
            let mut x0 = r.x0;
            let mut previous = None;
            for x in r.x0..=r.x1 {
                let depth = if x == r.x1 {
                    None
                } else {
                    Some(
                        frost
                            .frost_cell(FrostCell { face: r.face, x, y })
                            .ok_or(RefinementError::InvalidInput)?,
                    )
                };
                if depth != previous {
                    if let Some(depth) = previous {
                        let key = (x0, x, depth);
                        let mut rect = active.remove(&key).unwrap_or(DepthRect {
                            x0,
                            x1: x,
                            y0: y,
                            y1: y + 1,
                            depth,
                        });
                        rect.y1 = y + 1;
                        next.insert(key, rect);
                    }
                    x0 = x;
                    previous = depth;
                }
            }
            rects.extend(active.into_values());
            active = next;
        }
        rects.extend(active.into_values());
        Ok(rects)
    }

    #[test]
    fn native_pass_tile_lookup_matches_authority_after_collision_and_next_cut() {
        let n = FINE_FACE_RESOLUTION;
        let mut frost = FrostSurface::new_compact(RADIUS, n).unwrap();
        let face = FrostFace::PosZ;
        let edge = frost.tile_edge();
        let middle = n / 2 / edge;
        let key = FrostTileKey { face, x: middle, y: middle };
        // Both valid keys hit the same direct slot by construction. The
        // complete key must distinguish them, even for an omitted tile.
        let collision = FrostTileKey { x: middle + NATIVE_TILE_LOOKUP_SLOTS as u32, ..key };
        let invalid = FrostTileKey { x: n / edge, ..key };
        let verify = |frost: &FrostSurface| {
            let mut lookup = NativeTileLookup::new(frost);
            for k in [key, key, collision, key, invalid, collision, key,
                FrostTileKey { face: FrostFace::NegZ, ..key }, key] {
                assert_eq!(lookup.get(k), frost.tile_state(k));
            }
        };
        verify(&frost);
        let center = direction_at(face, DVec2::splat(f64::from(middle*edge + edge/2)), n);
        let radius = RADIUS * f64::from(edge) / f64::from(n) * 0.6;
        frost.apply_budgeted_disc(center, radius, std::f64::consts::PI * radius * radius).unwrap();
        assert!(matches!(frost.tile_state(key), Some(Some(FrostTileState::Mixed(_)))));
        verify(&frost);
        let radius = radius * 8.;
        frost.apply_budgeted_disc(center, radius, std::f64::consts::PI * radius * radius).unwrap();
        assert_eq!(frost.tile_state(key), Some(Some(&FrostTileState::Clear)));
        verify(&frost);
        assert_eq!(frost.tile_state(collision), Some(None));
    }

    #[test]
    fn tile_row_partition_matches_individual_canonical_cell_reads() {
        for (n, compact) in [
            (8192, false),
            (FINE_FACE_RESOLUTION, false),
            (FINE_FACE_RESOLUTION, true),
            (LARGE_FACE_RESOLUTION, true),
        ] {
            let mut frost = if compact {
                FrostSurface::new_compact(RADIUS, n).unwrap()
            } else {
                FrostSurface::new(RADIUS, n).unwrap()
            };
            let face = FrostFace::PosZ;
            let edge = frost.tile_edge();
            let middle = n / 2;
            let r = FrostCellRect {
                face,
                x0: middle - edge - 1,
                x1: middle + edge + 1,
                y0: middle - edge - 1,
                y1: middle + edge + 1,
            };
            assert_eq!(
                depth_rectangles(r, &frost).unwrap(),
                depth_rectangles_reference(r, &frost).unwrap()
            );
            let center = direction_at(face, DVec2::new(f64::from(middle), f64::from(middle)), n);
            let radius = RADIUS * (f64::from(edge) / f64::from(n));
            frost
                .apply_budgeted_disc(center, radius, std::f64::consts::PI * radius * radius)
                .unwrap();
            assert_eq!(
                depth_rectangles(r, &frost).unwrap(),
                depth_rectangles_reference(r, &frost).unwrap()
            );
            let radius = radius * 4.;
            frost
                .apply_budgeted_disc(center, radius, std::f64::consts::PI * radius * radius)
                .unwrap();
            assert_eq!(
                depth_rectangles(r, &frost).unwrap(),
                depth_rectangles_reference(r, &frost).unwrap()
            );
        }
    }

    #[test]
    fn canonical_grid_crossing_preserves_both_exact_coordinates_and_winding() {
        let a = DVec2::new(120001.25, 131070.0);
        let b = DVec2::new(120004.75, 131070.0);
        let expected = DVec2::new(120003.0, 131070.0);
        assert_eq!(axis_intersection(a, b, 0, expected.x), expected);
        assert_eq!(axis_intersection(b, a, 0, expected.x), expected);
        let poly = [
            DVec2::new(120001.25, 131069.25),
            DVec2::new(120004.75, 131072.75),
            DVec2::new(120001.25, 131072.75),
        ];
        let boundary = stitched_boundary(&poly).unwrap();
        let both = DVec2::new(120002.0, 131070.0);
        assert_eq!(boundary.iter().filter(|&&p| p == both).count(), 1);
        assert!((polygon_area(&boundary) - polygon_area(&poly)).abs() < 1e-8);
        let mut reversed = poly;
        reversed.reverse();
        let backwards = stitched_boundary(&reversed).unwrap();
        assert_eq!(backwards.iter().filter(|&&p| p == both).count(), 1);
        assert!((polygon_area(&backwards) + polygon_area(&poly)).abs() < 1e-8);
    }

    const NOMINAL: f64 = 0.15;
    const RADIUS: f64 = 2000.0;
    fn terrain() -> ForestTerrain {
        ForestTerrain::new(42, RADIUS).unwrap()
    }
    fn up() -> DVec3 {
        DVec3::new(
            -0.6288524263769303,
            -0.7537499999999999,
            0.19080241963834602,
        )
        .normalize()
    }
    fn geometry(
        terrain: &ForestTerrain,
        grid: ChunkGrid,
        id: ChunkId,
        segments: u16,
    ) -> ChunkGeometry {
        let spec = ChunkMeshSpec::new(id, grid, ChunkLod::Near, segments, [segments; 4]).unwrap();
        build_chunk_mesh(terrain, grid, spec).unwrap()
    }
    fn triangle_source(g: &ChunkGeometry, index: usize) -> [SurfaceVertex; 3] {
        let i = &g.earth.indices[index * 3..index * 3 + 3];
        [
            g.earth.vertices[i[0] as usize],
            g.earth.vertices[i[1] as usize],
            g.earth.vertices[i[2] as usize],
        ]
    }
    #[test]
    fn positive_quad_removes_a_submillimetre_center_but_never_a_zero_crossing() {
        // A flat +Z chart patch makes the center displacement exactly
        // normal to the candidate diagonal; it is an isolated tolerance
        // witness, in addition to the genuine spherical terrain test below.
        let n = FINE_FACE_RESOLUTION;
        let p = DVec2::splat(f64::from(n / 2));
        let points = [
            p - DVec2::splat(2.),
            p + DVec2::new(6., -2.),
            p + DVec2::new(-2., 6.),
        ];
        let source = points.map(|q| {
            let uv = q * (2. / f64::from(n)) - DVec2::ONE;
            let position = DVec3::new(uv.x * RADIUS, uv.y * RADIUS, RADIUS);
            SurfaceVertex {
                body_position: position,
                body_normal: DVec3::Z,
                direction: position.normalize(),
                uv0: [0.5, 0.5],
                support_elevation_m: 0.,
                moisture: 0.5,
                water_kind: crate::terrain::WaterKind::Dry,
            }
        });
        let frost = FrostSurface::new(RADIUS, n).unwrap();
        let tri = RefinementTriangle::new(ChunkId(0), 0, FrostFace::PosZ, source, &frost, NOMINAL)
            .unwrap();
        let center = p + DVec2::splat(0.5);
        let boundary = [p, p + DVec2::X, p + DVec2::ONE, p + DVec2::Y];
        assert!(boundary.iter().all(|&q| tri.barycentric(q).is_some()));
        let rect = DepthRect {
            x0: p.x as u32,
            x1: p.x as u32 + 1,
            y0: p.y as u32,
            y1: p.y as u32 + 1,
            depth: FULL_FROST,
        };
        let corner = round::Sample {
            level: 0.5,
            depth: 0.8,
            slope: DVec3::ZERO,
        };
        // 0.06mm center bump: above the old 10um criterion, but negligible
        // next to a 150mm snow coating. All four boundary points preserved.
        let center_value = round::Sample {
            depth: 0.8004,
            ..corner
        };
        let empty = || ExactRefinement {
            mesh: SurfaceMeshData::default(),
            scanned_cells: 0,
            work_cells: 0,
            clear_projected_cells2: 0.,
            covered_projected_cells2: 0.,
            simplified_positive_quads: 0,
            simplified_positive_patches: 0,
            max_simplified_center_error_m: 0.,
            max_simplified_normal_error: 0.,
            reused: false,
        };
        let mut previous = empty();
        assert!(
            !try_simplified_positive_quad(
                &tri,
                rect,
                &boundary,
                center,
                center_value,
                |_| corner,
                PREVIOUS_QUAD_TOLERANCE,
                [false; 3],
                &mut previous,
                &mut HashMap::new(),
            )
            .unwrap()
        );
        let mut adaptive = empty();
        assert!(
            try_simplified_positive_quad(
                &tri,
                rect,
                &boundary,
                center,
                center_value,
                |_| corner,
                ADAPTIVE_QUAD_TOLERANCE,
                [false; 3],
                &mut adaptive,
                &mut HashMap::new(),
            )
            .unwrap()
        );
        assert_eq!(adaptive.mesh.vertices.len(), 4);
        assert_eq!(adaptive.mesh.triangle_count(), 2);
        assert!(adaptive.max_simplified_center_error_m > 1e-5);
        assert!(adaptive.max_simplified_center_error_m <= MAX_SIMPLIFIED_CENTER_ERROR_M);
        for (&q, v) in boundary.iter().zip(&adaptive.mesh.vertices) {
            assert_eq!(
                fine_surface_vertex(&tri, rect, q, corner.depth, corner.slope, [false; 3]).unwrap(),
                *v
            );
        }
        let mut crossing = empty();
        assert!(
            !try_simplified_positive_quad(
                &tri,
                rect,
                &boundary,
                center,
                center_value,
                |q| if q == boundary[0] {
                    round::Sample {
                        level: -0.01,
                        depth: 0.,
                        ..corner
                    }
                } else {
                    corner
                },
                ADAPTIVE_QUAD_TOLERANCE,
                [false; 3],
                &mut crossing,
                &mut HashMap::new(),
            )
            .unwrap()
        );
        assert!(crossing.mesh.vertices.is_empty());
    }
    #[test]
    fn simple_bounded_visual_is_drawable_but_never_exact_after_large_real_thaw() {
        let t=terrain();let grid=ChunkGrid::new(56).unwrap();
        let id=grid.cell_for(up()).unwrap();let g=geometry(&t,grid,id,32);
        let original=g.earth.clone();let mut frost=FrostSurface::new(RADIUS,8192).unwrap();
        let cold=GlobalFrostShell::build_simple_bounded(&g,&t,&frost,NOMINAL).unwrap();
        assert!(cold.simple_bounded_visual()&&cold.visual_candidate_complete()&&!cold.exact_candidate_complete());
        assert_eq!(cold.shell.triangle_count(),g.earth.triangle_count()*16);
        assert_eq!(cold.shell.vertices.len(),g.earth.triangle_count()*15);
        let center=grid.center(id).unwrap();
        let delta=frost.apply_budgeted_disc(center,(800.0_f64/std::f64::consts::PI).sqrt(),800.).unwrap();
        assert!(delta.newly_thawed_m2>0.);
        let hot=GlobalFrostShell::build_simple_bounded(&g,&t,&frost,NOMINAL).unwrap();
        assert!(hot.simple_bounded_visual()&&hot.visual_candidate_complete()&&!hot.exact_candidate_complete());
        assert!(hot.shell.triangle_count()<cold.shell.triangle_count());
        assert!(hot.shell.triangle_count()<=32_768&&hot.shell.vertices.len()<=98_304);
        assert_eq!(hot.stats.requested_exact_refinements,0);
        assert!(hot.refined_triangles.is_empty()&&hot.deferred_exact_triangles.is_empty());
        assert_eq!(g.earth,original);
        assert_eq!(hot.shell,GlobalFrostShell::build_simple_bounded(&g,&t,&frost,NOMINAL).unwrap().shell);
        assert!(hot.outer_seam_witness(&g,ChunkEdge::UMin).is_err());
        let frame=LocalFrame::from_radial(g.chunk_origin_body,center).unwrap();
        assert!(hot.to_bevy_mesh(frame).unwrap().is_some());
    }
    #[test]
    fn simple_bounded_visual_reciprocal_cube_edge_uses_actual_coarse_chord() {
        let t=terrain();let grid=ChunkGrid::new(56).unwrap();
        let n=u32::from(grid.side());let id=ChunkId((n/2)*n);
        let edge=ChunkEdge::UMin;let neighbor=grid.neighbor(id,edge).unwrap();
        let other=grid.reciprocal_edge(id,neighbor).unwrap();
        assert_ne!(grid.cell_coords(id).unwrap().0,grid.cell_coords(neighbor).unwrap().0);
        let a=geometry(&t,grid,id,16);let b=geometry(&t,grid,neighbor,16);
        let mut frost=FrostSurface::new(RADIUS,8192).unwrap();
        let middle=a.edge(edge)[a.edge(edge).len()/2];
        frost.apply_disc(a.earth.vertices[middle as usize].direction,0.000001,FULL_FROST).unwrap();
        let sa=GlobalFrostShell::build_simple_bounded(&a,&t,&frost,NOMINAL).unwrap();
        let sb=GlobalFrostShell::build_simple_bounded(&b,&t,&frost,NOMINAL).unwrap();
        assert!(sa.visual_outer_seam_witness(&a,edge).unwrap().matches_neighbor(&sb.visual_outer_seam_witness(&b,other).unwrap()).is_ok());
    }
    #[test]
    fn frozen_shell_and_fractional_normal_shrink_leave_exact_static_earth() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 16);
        let before = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, 8192).unwrap();
        let frozen = GlobalFrostShell::build(&g, &t, &frost, NOMINAL).unwrap();
        assert_eq!(frozen.shell.indices, g.earth.indices);
        assert_eq!(frozen.stats.omitted_clear_triangles, 0);
        for (base, snow) in g.earth.vertices.iter().zip(&frozen.shell.vertices) {
            assert!(
                (snow.body_position - base.body_position - base.body_normal * NOMINAL).length()
                    < 1e-10
            );
            assert_eq!(snow.body_normal, base.body_normal);
            assert_eq!(snow.support_elevation_m, base.support_elevation_m);
        }
        let v = g.earth.vertices[g.earth.vertices.len() / 2];
        frost.apply_disc(v.direction, 0.000001, 128).unwrap();
        assert_eq!(frost.frost_at(v.direction), Some(127));
        let partial = GlobalFrostShell::build(&g, &t, &frost, NOMINAL).unwrap();
        let idx = g.earth.vertices.len() / 2;
        let lifted = partial.shell.vertices[idx].body_position - v.body_position;
        assert!((lifted - v.body_normal * (NOMINAL * 127.0 / 255.0)).length() < 1e-10);
        assert_eq!(g.earth, before);
        let frame = LocalFrame::from_radial(g.chunk_origin_body, grid.center(id).unwrap()).unwrap();
        assert!(partial.to_bevy_mesh(frame).unwrap().is_some());
    }
    #[test]
    fn all_clear_polygons_omitted_but_clear_corners_alone_do_not_erase_frozen_interior() {
        let t = terrain();
        let grid = ChunkGrid::new(12).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 2);
        let before = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, 64).unwrap();
        // Clear only the owner cells of every coarse vertex. The interiors of
        // these actual large earth triangles are still mostly frozen.
        for v in &g.earth.vertices {
            frost.apply_disc(v.direction, 0.000001, FULL_FROST).unwrap();
        }
        assert!(
            g.earth
                .vertices
                .iter()
                .all(|v| frost.frost_at(v.direction) == Some(0))
        );
        let ambiguous = GlobalFrostShell::build(&g, &t, &frost, NOMINAL).unwrap();
        assert!(ambiguous.stats.unresolved_coarse_triangles > 0);
        assert!(!ambiguous.shell.is_empty());
        // Now remove the entire chunk plus surrounding canonical tile cells.
        // All actual covered cells are zero, so certified polygons disappear.
        frost
            .apply_disc(grid.center(id).unwrap(), 1000.0, FULL_FROST)
            .unwrap();
        let cleared = GlobalFrostShell::build(&g, &t, &frost, NOMINAL).unwrap();
        assert_eq!(
            cleared.stats.omitted_clear_triangles,
            g.earth.triangle_count()
        );
        assert_eq!(cleared.stats.unresolved_coarse_triangles, 0);
        assert!(cleared.shell.is_empty());
        let frame = LocalFrame::from_radial(g.chunk_origin_body, grid.center(id).unwrap()).unwrap();
        assert!(cleared.to_bevy_mesh(frame).unwrap().is_none());
        assert_eq!(g.earth, before);
    }
    #[test]
    fn cross_face_shared_lod_edge_stays_equal_after_dirty_frost() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let n = u32::from(grid.side());
        let id = ChunkId((n / 2) * n);
        let edge = ChunkEdge::UMin;
        let neighbor = grid.neighbor(id, edge).unwrap();
        let other = grid.reciprocal_edge(id, neighbor).unwrap();
        assert_ne!(
            grid.cell_coords(id).unwrap().0,
            grid.cell_coords(neighbor).unwrap().0
        );
        let near = ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [8, 32, 32, 32]).unwrap();
        let far = ChunkMeshSpec::new(neighbor, grid, ChunkLod::Far, 8, [8; 4]).unwrap();
        let a = build_chunk_mesh(&t, grid, near).unwrap();
        let b = build_chunk_mesh(&t, grid, far).unwrap();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut sa = GlobalFrostShell::build(&a, &t, &frost, NOMINAL).unwrap();
        let mut sb = GlobalFrostShell::build(&b, &t, &frost, NOMINAL).unwrap();
        let seam = a.earth.vertices[a.edge(edge)[a.edge(edge).len() / 2] as usize].direction;
        let delta = frost
            .apply_budgeted_disc(seam, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let dirty = DirtyFrostTiles::from_delta(&delta).unwrap();
        let unrelated = grid.cell_for(-grid.center(id).unwrap()).unwrap();
        let visible = dirty
            .dirty_visible_chunks(grid, &[id, neighbor, unrelated])
            .unwrap();
        assert!(
            visible.contains(&id) && visible.contains(&neighbor) && !visible.contains(&unrelated)
        );
        assert!(sa.refresh(&a, &t, &frost, &dirty).unwrap());
        assert!(sb.refresh(&b, &t, &frost, &dirty).unwrap());
        let mut max_error = 0.0_f64;
        for &av in a.edge(edge) {
            let p = a.earth.vertices[av as usize].direction;
            let bv = *b
                .edge(other)
                .iter()
                .find(|&&i| b.earth.vertices[i as usize].direction.distance(p) < 1e-12)
                .expect("shared seam direction");
            let error = sa.shell.vertices[av as usize]
                .body_position
                .distance(sb.shell.vertices[bv as usize].body_position);
            max_error = max_error.max(error);
            assert!(error < 1e-9);
        }
        let keys = dirty.tiles_for_chunk(grid, id, 1).unwrap();
        assert!(!keys.tiles.is_empty());
        assert!(
            keys.tiles
                .iter()
                .all(|key| delta.changed_tiles.iter().any(|t| t.key == *key))
        );
        println!(
            "GLOBAL_SNOW_SEAM near=32 far=8 shared_vertices={} max_error_m={max_error:.12} dirty_visible={}",
            a.edge(edge).len(),
            visible.len()
        );
    }
    #[test]
    fn breath_is_below_coarse_resolution_but_exact_selected_triangle_refines_real_cells() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let before = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let index = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, index);
        let center = source
            .iter()
            .map(|v| v.body_position)
            .sum::<DVec3>()
            .normalize();
        let mut coarse = GlobalFrostShell::build(&g, &t, &frost, NOMINAL).unwrap();
        assert!(coarse.coarse_undersamples(0.11284));
        let original_shell = coarse.shell.clone();
        let delta = frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        assert!((0.0099..=0.01).contains(&delta.newly_thawed_m2));
        let dirty = DirtyFrostTiles::from_delta(&delta).unwrap();
        assert!(dirty.intersects_chunk(grid, id).unwrap());
        // Coarse mesh cannot represent this actual 11cm hit; never claim it
        // does. The precise replacement is selected from canonical dirty tiles.
        assert!(coarse.refresh(&g, &t, &frost, &dirty).unwrap());
        assert_eq!(coarse.shell, original_shell);
        let mut witness = (0.0, 0.0, 0usize);
        assert!(
            coarse
                .refresh_with_refinement(&g, &t, &frost, &dirty, |tri, surface, budget| {
                    if tri.triangle_index != index {
                        return Ok(None);
                    }
                    assert!(dirty.intersects_rect(tri.cell_rect));
                    let exact = refine_exact(tri, surface, budget, [true; 3])?;
                    witness = (
                        exact.clear_projected_cells2,
                        exact.covered_projected_cells2,
                        exact.scanned_cells,
                    );
                    assert!(exact.mesh().triangle_count() > 0);
                    // The surrounding coarse triangles remain unrefined;
                    // all stitched points on their shared edges must lie on
                    // the original straight snow chord, not a curved offset.
                    let mut edge_points=0;
                    let mut error=0.0_f64;
                    for v in &exact.mesh().vertices {
                        let p=cell_coords(tri.cell_rect.face,v.direction,tri.face_resolution).unwrap();
                        let w=tri.barycentric(p).unwrap();
                        for (a,b,opposite) in [(0,1,2),(1,2,0),(2,0,1)] {
                            if w[opposite].abs()>1e-8 {continue;}
                            edge_points+=1;
                            let ca=displaced_snow_vertex(tri.source[a],tri.canonical_depth[a],tri.nominal_thickness_m).body_position;
                            let cb=displaced_snow_vertex(tri.source[b],tri.canonical_depth[b],tri.nominal_thickness_m).body_position;
                            let delta=cb-ca;
                            let f=((v.body_position-ca).dot(delta)/delta.length_squared()).clamp(0.,1.);
                            error=error.max(v.body_position.distance(ca+delta*f));
                        }
                    }
                    assert!(edge_points>20 && error<1e-8);
                    println!("GLOBAL_BEVEL_COARSE_CHORD edge_points={edge_points} max_error_m={error:.12}");
                    for face in exact.mesh().indices.chunks_exact(3) {
                        let p = exact.mesh().vertices[face[0] as usize].body_position;
                        let q = exact.mesh().vertices[face[1] as usize].body_position;
                        let r = exact.mesh().vertices[face[2] as usize].body_position;
                        assert!(
                            (q - p).cross(r - p).dot(p + q + r) > 0.0,
                            "degenerate or reversed exact snow triangle"
                        );
                    }
                    Ok(Some(exact))
                })
                .unwrap()
        );
        assert_eq!(coarse.stats.refined_triangles, 1);
        assert!(witness.0 > 0.0 && witness.1 > 0.0 && witness.2 <= MAX_REFINEMENT_CELLS);
        assert_ne!(coarse.shell, original_shell);
        assert_eq!(g.earth, before);
        let far = grid.cell_for(-up()).unwrap();
        let far_geom = geometry(&t, grid, far, 8);
        let mut far_shell = GlobalFrostShell::build(&far_geom, &t, &frost, NOMINAL).unwrap();
        let far_before = far_shell.shell.clone();
        assert!(!far_shell.refresh(&far_geom, &t, &frost, &dirty).unwrap());
        assert_eq!(far_shell.shell, far_before);
        println!(
            "GLOBAL_SNOW_MICRO authority_m2={:.9} coarse_edge_m={:.4} clear_projected_cells2={:.4} scanned={} exact_refined_triangles={}",
            delta.newly_thawed_m2,
            coarse.stats.max_coarse_edge_m,
            witness.0,
            witness.2,
            coarse.stats.refined_triangles
        );
    }
    #[derive(Debug, Default)]
    struct JunctionWitness {
        hanging: usize,
        cracks: usize,
        coincident_mismatch: usize,
        max_gap_m: f64,
    }
    // Real projected edge audit: gnomonic UV is perspective, so the 3-D
    // witness is point-to-segment distance (not linear chart-parameter lerp).
    fn junction_witness(meshes: &[&SurfaceMeshData], chart: FrostFace) -> JunctionWitness {
        let mut witness = JunctionWitness::default();
        let mut points = Vec::<(DVec2, DVec3)>::new();
        let mut bins = BTreeMap::<(i64, i64), Vec<usize>>::new();
        let mut keys = BTreeMap::<(i64, i64), Vec<usize>>::new();
        let mut edges = BTreeSet::<[usize; 2]>::new();
        const TOL_CELL: f64 = 1e-7;
        const TOL_M: f64 = 2e-5;
        let bin = |p: DVec2| ((p.x / 4.).floor() as i64, (p.y / 4.).floor() as i64);
        let key = |p: DVec2| {
            (
                (p.x / TOL_CELL).round() as i64,
                (p.y / TOL_CELL).round() as i64,
            )
        };
        for mesh in meshes {
            let mut ids = Vec::with_capacity(mesh.vertices.len());
            for v in &mesh.vertices {
                let p = (raw_face_uv(chart, v.direction).unwrap() + DVec2::ONE)
                    * (0.5 * f64::from(FINE_FACE_RESOLUTION));
                let k = key(p);
                let mut same = None;
                for &i in keys.get(&k).into_iter().flatten() {
                    let gap = points[i].1.distance(v.body_position);
                    if gap <= 1e-8 {
                        same = Some(i);
                        break;
                    }
                    witness.max_gap_m = witness.max_gap_m.max(gap);
                    if gap > TOL_M {
                        witness.coincident_mismatch += 1;
                    }
                }
                let i = same.unwrap_or_else(|| {
                    let i = points.len();
                    points.push((p, v.body_position));
                    keys.entry(k).or_default().push(i);
                    bins.entry(bin(p)).or_default().push(i);
                    i
                });
                ids.push(i);
            }
            for tri in mesh.indices.chunks_exact(3) {
                for i in 0..3 {
                    let mut e = [ids[tri[i] as usize], ids[tri[(i + 1) % 3] as usize]];
                    e.sort();
                    edges.insert(e);
                }
            }
        }
        for [ia, ib] in edges {
            let (a, wa) = points[ia];
            let (b, wb) = points[ib];
            let ab = b - a;
            let len = ab.length();
            if len <= 4. * TOL_CELL {
                continue;
            }
            let (x0, y0) = bin(a.min(b) - DVec2::splat(TOL_CELL));
            let (x1, y1) = bin(a.max(b) + DVec2::splat(TOL_CELL));
            let mut cracked = false;
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for &i in bins.get(&(x, y)).into_iter().flatten() {
                        let (p, wp) = points[i];
                        let t = (p - a).dot(ab) / ab.length_squared();
                        if t * len <= TOL_CELL
                            || (1. - t) * len <= TOL_CELL
                            || (p - a).perp_dot(ab).abs() / len > TOL_CELL
                        {
                            continue;
                        }
                        witness.hanging += 1;
                        let edge = wb - wa;
                        let f = ((wp - wa).dot(edge) / edge.length_squared()).clamp(0., 1.);
                        let gap = wp.distance(wa + edge * f);
                        witness.max_gap_m = witness.max_gap_m.max(gap);
                        cracked |= gap > TOL_M;
                    }
                }
            }
            witness.cracks += usize::from(cracked);
        }
        witness
    }
    #[test]
    fn repeated_real_heat_adaptive_interior_patch_keeps_exact_contour_and_seams() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let n = FINE_FACE_RESOLUTION;
        let index = g.earth.triangle_count() / 2;
        let indices = [index, index + 1];
        let source = triangle_source(&g, index);
        let c = source
            .iter()
            .map(|v| cell_coords(face, v.direction, n).unwrap())
            .sum::<DVec2>()
            / 3.;
        let mut frost = FrostSurface::new(RADIUS, n).unwrap();
        let mut paid = 0.;
        // Fixed real local heat actions on the same canonical FrostSurface,
        // not an assumed replay of the native player's unrecorded aim.
        for (x, y) in [
            (0., 0.),
            (1., 1.),
            (-5., 3.),
            (2., -7.),
            (8., 4.),
            (-9., -5.),
            (0., 0.),
            (-3., 8.),
        ] {
            let d = direction_at(face, c + DVec2::new(x, y), n);
            let delta = frost
                .apply_budgeted_disc(d, (0.025 / std::f64::consts::PI).sqrt(), 0.0125)
                .unwrap();
            paid += delta.newly_thawed_m2;
        }
        assert!(paid > 0.);
        let snapshot = frost.snapshot();
        let mut old_meshes = Vec::new();
        let mut new_meshes = Vec::new();
        let (mut old_v, mut new_v, mut old_i, mut new_i, mut patches) = (0, 0, 0, 0, 0);
        for i in indices {
            let tri = RefinementTriangle::new(id, i, face, triangle_source(&g, i), &frost, NOMINAL)
                .unwrap();
            let old = refine_exact_with_tolerance(
                &tri,
                &frost,
                MAX_REFINEMENT_CELLS,
                [false; 3],
                BASELINE_PATCH_TOLERANCE,
            )
            .unwrap();
            let new = refine_exact_with_tolerance(
                &tri,
                &frost,
                MAX_REFINEMENT_CELLS,
                [false; 3],
                ADAPTIVE_QUAD_TOLERANCE,
            )
            .unwrap();
            assert_eq!(old.scanned_cells, new.scanned_cells);
            assert!((old.clear_projected_cells2 - new.clear_projected_cells2).abs() < 1e-5);
            assert!((old.covered_projected_cells2 - new.covered_projected_cells2).abs() < 1e-5);
            assert!(new.max_simplified_center_error_m <= MAX_SIMPLIFIED_CENTER_ERROR_M);
            assert!(new.max_simplified_normal_error <= MAX_SIMPLIFIED_NORMAL_ERROR);
            // Every zero-height contour point from the previous geometry
            // remains present with identical full attributes. No patch may
            // discard even one original clear crossing or alter its depth.
            let key = |v: &SurfaceVertex| exact_vertex_key(v);
            let new_keys: std::collections::HashSet<_> =
                new.mesh.vertices.iter().map(key).collect();
            for v in &old.mesh.vertices {
                let p = cell_coords(face, v.direction, n).unwrap();
                let base = tri.support_at(p).unwrap();
                if v.body_position.distance(base.body_position) < 1e-8 {
                    assert!(new_keys.contains(&key(v)), "lost zero contour point");
                }
            }
            old_v += old.mesh.vertices.len();
            new_v += new.mesh.vertices.len();
            old_i += old.mesh.indices.len();
            new_i += new.mesh.indices.len();
            patches += new.simplified_positive_patches;
            old_meshes.push(old.mesh);
            new_meshes.push(new.mesh);
        }
        assert_eq!(snapshot, frost.snapshot());
        assert_eq!(earth, g.earth);
        let old_refs = old_meshes.iter().collect::<Vec<_>>();
        let new_refs = new_meshes.iter().collect::<Vec<_>>();
        let a = junction_witness(&old_refs, face);
        let b = junction_witness(&new_refs, face);
        assert!(b.cracks <= a.cracks);
        assert!(b.coincident_mismatch <= a.coincident_mismatch);
        println!(
            "GLOBAL_SNOW_PATCH_REAL paid={paid:.8} old_vertices={old_v} new_vertices={new_v} old_indices={old_i} new_indices={new_i} patches={patches} old_gap={:.9} new_gap={:.9} old_cracks={} new_cracks={}",
            a.max_gap_m, b.max_gap_m, a.cracks, b.cracks
        );
        assert!(new_v <= old_v && new_i <= old_i);
        assert!(
            patches > 0 && new_v < old_v && new_i < old_i,
            "workload did not exercise meaningful interior simplification"
        );
    }

    #[test]
    fn paged_exact_group_reuses_unmodified_real_halo_rejects_stale_and_budget_defers() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let before_earth = g.earth.clone();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let n = FINE_FACE_RESOLUTION;
        let original_order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
        let center = |index: usize| {
            triangle_source(&g, index)
                .iter()
                .map(|v| v.direction)
                .sum::<DVec3>()
                .normalize()
        };
        let a = g.earth.triangle_count() / 2 - 18;
        let b = a + 36;
        let mut frost = FrostSurface::new(RADIUS, n).unwrap();
        let radius = (0.12 / std::f64::consts::PI).sqrt();
        let d0 = frost.apply_budgeted_disc(center(a), radius, 0.12).unwrap();
        let d1 = frost.apply_budgeted_disc(center(b), radius, 0.12).unwrap();
        assert!(d0.newly_thawed_m2 > 0. && d1.newly_thawed_m2 > 0.);
        let mut all_dirty = DirtyFrostTiles::from_delta(&d0).unwrap();
        all_dirty.merge_delta(&d1).unwrap();
        let budget = ExactFrostGroupBudget {
            max_pages: 256,
            max_mesh_payload_bytes: 128 * 1024 * 1024,
            max_retained_witness_bytes: 16 * 1024 * 1024,
        };
        let mut witnesses = BTreeMap::new();
        let (first_vertices, first_indices, first_pages);
        {
            let snapshot = frost.snapshot();
            // Actual fresh fixture has no changes outside this cumulative set.
            // The production resident query additionally checks actual tile
            // bytes; both are conservative, never fabricate a clear region.
            let plan = ExactFrostPagePlan::new(&g, &t, &frost, NOMINAL, &original_order, |tri| {
                Ok(all_dirty.intersects_refinement(tri)?.then_some([false; 3]))
            })
            .unwrap();
            assert_eq!(plan.unresolved_pages().count(), 0);
            let ids = plan.selected_pages().collect::<Vec<_>>();
            assert!(ids.len() >= 2);
            let mut verts = 0;
            let mut inds = 0;
            let mut covered = 0.;
            let mut clear = 0.;
            assert!(plan.finish_group([].iter(), budget).is_err());
            assert!(matches!(
                plan.build_page(ids[0], 1),
                Err(RefinementError::WorkLimit)
            ));
            for id in ids {
                let p = plan.build_page(id, MAX_REFINEMENT_CELLS).unwrap();
                assert_eq!(
                    plan.page_cell_charge(id).unwrap(),
                    p.witness().scanned_cells()
                );
                let row = plan.row(id).unwrap();
                let old = refine_exact(
                    &row.triangle,
                    &frost,
                    MAX_REFINEMENT_CELLS,
                    p.witness().preserve,
                )
                .unwrap();
                assert_eq!(p.mesh(), old.mesh());
                assert_eq!(
                    p.witness().clear_projected_cells2(),
                    old.clear_projected_cells2
                );
                assert_eq!(
                    p.witness().covered_projected_cells2(),
                    old.covered_projected_cells2
                );
                assert!(
                    p.mesh().vertices.len() <= MAX_REFINED_VERTICES
                        && p.mesh().indices.len() <= MAX_REFINED_INDICES
                );
                verts += p.witness().vertices();
                inds += p.witness().indices();
                covered += p.witness().covered_projected_cells2();
                clear += p.witness().clear_projected_cells2();
                let (mesh, w) = p.into_parts();
                drop(mesh);
                assert!(plan.can_retain(&w));
                witnesses.insert(id, w);
            }
            let bad = ExactFrostGroupBudget {
                max_mesh_payload_bytes: 1,
                ..budget
            };
            assert!(plan.finish_group(witnesses.values(), bad).is_err());
            let group = plan.finish_group(witnesses.values(), budget).unwrap();
            assert_eq!(group.pages.len(), witnesses.len());
            assert_eq!(
                group.coarse.triangle_count() + group.pages.len(),
                g.earth.triangle_count()
            );
            assert_eq!(frost.snapshot(), snapshot);
            println!(
                "GLOBAL_SNOW_PAGE_FIRST pages={} verts={verts} inds={inds} coarse={} clear={clear:.8} covered={covered:.8} charged_mesh_bytes={} witness_bytes={}",
                group.pages.len(),
                group.coarse.triangle_count(),
                group.mesh_payload_bytes,
                group.retained_witness_bytes
            );
            first_vertices = verts;
            first_indices = inds;
            first_pages = group.pages.len();
        }
        // A later nearby real receipt leaves the remote halo byte-identical.
        let d2 = frost
            .apply_budgeted_disc(center(a), radius * 1.6, 0.12)
            .unwrap();
        assert!(d2.newly_thawed_m2 > 0.);
        let local_dirty = DirtyFrostTiles::from_delta(&d2).unwrap();
        all_dirty.merge_delta(&d2).unwrap();
        let mut reversed = g.clone();
        let mut triangles = reversed
            .earth
            .indices
            .chunks_exact(3)
            .map(|p| <[u32; 3]>::try_from(p).unwrap())
            .collect::<Vec<_>>();
        triangles.reverse();
        reversed.earth.indices = triangles.into_iter().flatten().collect();
        let order = original_order.iter().rev().copied().collect::<Vec<_>>();
        let plan = ExactFrostPagePlan::new(&reversed, &t, &frost, NOMINAL, &order, |tri| {
            Ok(all_dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let retained = witnesses.values().filter(|w| plan.can_retain(w)).count();
        assert!(retained > 0 && retained < first_pages);
        assert!(plan.finish_group(witnesses.values(), budget).is_err());
        let ids = plan.selected_pages().collect::<Vec<_>>();
        let mut rebuilt = 0;
        for id in ids {
            if witnesses.get(&id).is_some_and(|w| plan.can_retain(w)) {
                assert!(!plan.page_intersects_dirty(id, &local_dirty).unwrap());
                continue;
            }
            let (mesh, w) = plan
                .build_page(id, MAX_REFINEMENT_CELLS)
                .unwrap()
                .into_parts();
            drop(mesh);
            witnesses.insert(id, w);
            rebuilt += 1;
        }
        witnesses.retain(|_, w| plan.can_retain(w));
        let group = plan.finish_group(witnesses.values(), budget).unwrap();
        assert!(rebuilt > 0 && retained > 0 && rebuilt + retained == group.pages.len());
        assert_eq!(g.earth, before_earth);
        println!(
            "GLOBAL_SNOW_PAGE_NEXT pages={} retained={retained} rebuilt={rebuilt} old_verts={first_vertices} old_inds={first_indices} charged_mesh_bytes={} witness_bytes={}",
            group.pages.len(),
            group.mesh_payload_bytes,
            group.retained_witness_bytes
        );
    }

    #[test]
    fn paged_exact_dense_real_pulses_exceed_legacy_whole_chunk_mesh_cap() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut all_dirty: Option<DirtyFrostTiles> = None;
        let mut paid = 0.;
        let mut pulses = 0;
        // Actual dispersed local receipts across many distinct real triangles
        // of a single immutable near chunk, not a reconstruction of user aim.
        for y in [4usize, 9, 14, 19, 24, 29] {
            for x in [4usize, 9, 14, 19, 24, 29] {
                let i = 2 * (y * 32 + x);
                let c = triangle_source(&g, i)
                    .iter()
                    .map(|v| v.direction)
                    .sum::<DVec3>()
                    .normalize();
                let d = frost
                    .apply_budgeted_disc(c, (0.12 / std::f64::consts::PI).sqrt(), 0.12)
                    .unwrap();
                paid += d.newly_thawed_m2;
                pulses += 1;
                if let Some(dirty) = &mut all_dirty {
                    dirty.merge_delta(&d).unwrap();
                } else {
                    all_dirty = Some(DirtyFrostTiles::from_delta(&d).unwrap());
                }
            }
        }
        let dirty = all_dirty.unwrap();
        let snapshot = frost.snapshot();
        let original_order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
        let plan = ExactFrostPagePlan::new(&g, &t, &frost, NOMINAL, &original_order, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let mut witnesses = Vec::new();
        let (mut total_v, mut total_i, mut max_v, mut max_i, mut peak_mesh_cpu) = (0, 0, 0, 0, 0);
        let (mut clear, mut covered) = (0., 0.);
        let start = std::time::Instant::now();
        for id in plan.selected_pages() {
            let p = plan.build_page(id, MAX_REFINEMENT_CELLS).unwrap();
            let w = p.witness();
            total_v += w.vertices();
            total_i += w.indices();
            max_v = max_v.max(w.vertices());
            max_i = max_i.max(w.indices());
            peak_mesh_cpu = peak_mesh_cpu.max(
                p.mesh().vertices.capacity() * std::mem::size_of::<SurfaceVertex>()
                    + p.mesh().indices.capacity() * 4,
            );
            clear += w.clear_projected_cells2();
            covered += w.covered_projected_cells2();
            assert!(w.vertices() <= MAX_REFINED_VERTICES && w.indices() <= MAX_REFINED_INDICES);
            let (mesh, w) = p.into_parts();
            drop(mesh);
            witnesses.push(w);
        }
        // The prior single aggregate output necessarily exceeds at least one
        // unchanged hard cap. No larger individual page or aggregate CPU mesh
        // was built; only actual proof metadata remains at the end.
        assert!(
            total_v > MAX_REFINED_VERTICES || total_i > MAX_REFINED_INDICES,
            "fixture must exceed actual legacy aggregate cap: {total_v}/{total_i}"
        );
        let group = plan
            .finish_group(
                witnesses.iter(),
                ExactFrostGroupBudget {
                    max_pages: 512,
                    max_mesh_payload_bytes: 64 * 1024 * 1024,
                    max_retained_witness_bytes: 64 * 1024 * 1024,
                },
            )
            .unwrap();
        assert_eq!(
            group.pages.len() + group.coarse.triangle_count(),
            g.earth.triangle_count()
        );
        assert_eq!(frost.snapshot(), snapshot);
        assert_eq!(g.earth, earth);
        println!(
            "GLOBAL_SNOW_PAGE_DENSE pulses={pulses} paid={paid:.8} pages={} total_v={total_v} total_i={total_i} max_page_v={max_v} max_page_i={max_i} peak_one_page_cpu_mesh_bytes={peak_mesh_cpu} mesh_bytes={} witness_bytes={} clear={clear:.8} covered={covered:.8} outer={} elapsed_ms={}",
            group.pages.len(),
            group.mesh_payload_bytes,
            group.retained_witness_bytes,
            group.outer_pages.len(),
            start.elapsed().as_millis()
        );
    }

    #[test]
    fn opt_in_visual_patch_repeated_small_and_overlapping_large_heat_ab() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let n = FINE_FACE_RESOLUTION;
        let index = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, index);
        let c = source
            .iter()
            .map(|v| cell_coords(face, v.direction, n).unwrap())
            .sum::<DVec2>()
            / 3.;
        let mut total_saved = 0;
        for (label, area, budget, spread) in [
            ("small8", 0.025, 0.0125, 1.),
            ("large8_overlap", 1., 0.25, 4.),
        ] {
            let mut frost = FrostSurface::new(RADIUS, n).unwrap();
            let mut paid = 0.;
            for (x, y) in [
                (0., 0.),
                (1., 1.),
                (-5., 3.),
                (2., -7.),
                (8., 4.),
                (-9., -5.),
                (0., 0.),
                (-3., 8.),
            ] {
                let d = direction_at(face, c + DVec2::new(x, y) * spread, n);
                paid += frost
                    .apply_budgeted_disc(d, (area / std::f64::consts::PI).sqrt(), budget)
                    .unwrap()
                    .newly_thawed_m2;
            }
            assert!(paid > 0.);
            let snapshot = frost.snapshot();
            let (mut old_v, mut new_v, mut old_i, mut new_i, mut old_patches, mut new_patches) =
                (0, 0, 0, 0, 0, 0);
            let (mut strict_us, mut preview_us) = (0u128, 0u128);
            let (mut max_pos, mut max_normal) = (0f64, 0f64);
            let (mut old_meshes, mut new_meshes) = (Vec::new(), Vec::new());
            let mut exact_boundary_count = 0;
            for i in [index, index + 1] {
                let tri =
                    RefinementTriangle::new(id, i, face, triangle_source(&g, i), &frost, NOMINAL)
                        .unwrap();
                // Same actual canonical snapshot in both modes. Alternate
                // stage order between the two triangles; stage CPU elapsed
                // is evidence only, not a frame-time or whole-game measure.
                let run = |mode| {
                    let start = std::time::Instant::now();
                    let result = refine_exact_with_tolerance(
                        &tri,
                        &frost,
                        MAX_REFINEMENT_CELLS,
                        [false; 3],
                        mode,
                    )
                    .unwrap();
                    (result, start.elapsed().as_micros())
                };
                let ((old, ot), (new, nt)) = if i == index {
                    (
                        run(ADAPTIVE_QUAD_TOLERANCE),
                        run(PREVIEW_INTERIOR_TOLERANCE),
                    )
                } else {
                    let n = run(PREVIEW_INTERIOR_TOLERANCE);
                    let o = run(ADAPTIVE_QUAD_TOLERANCE);
                    (o, n)
                };
                strict_us += ot;
                preview_us += nt;
                assert_eq!(old.scanned_cells, new.scanned_cells);
                assert!((old.clear_projected_cells2 - new.clear_projected_cells2).abs() < 1e-5);
                assert!((old.covered_projected_cells2 - new.covered_projected_cells2).abs() < 1e-5);
                assert!(old.max_simplified_center_error_m <= MAX_SIMPLIFIED_CENTER_ERROR_M);
                assert!(old.max_simplified_normal_error <= MAX_SIMPLIFIED_NORMAL_ERROR);
                assert!(new.max_simplified_center_error_m <= PREVIEW_PATCH_POSITION_M);
                assert!(new.max_simplified_normal_error <= PREVIEW_PATCH_NORMAL);
                max_pos = max_pos.max(new.max_simplified_center_error_m);
                max_normal = max_normal.max(new.max_simplified_normal_error);
                let new_keys: std::collections::HashSet<_> =
                    new.mesh.vertices.iter().map(exact_vertex_key).collect();
                for v in &old.mesh.vertices {
                    let p = cell_coords(face, v.direction, n).unwrap();
                    let base = tri.support_at(p).unwrap();
                    let zero = v.body_position.distance(base.body_position) < 1e-8;
                    let boundary = tri.barycentric(p).unwrap().iter().any(|b| b.abs() < 1e-8);
                    if zero || boundary {
                        assert!(
                            new_keys.contains(&exact_vertex_key(v)),
                            "lost zero or exterior stitch point"
                        );
                        exact_boundary_count += 1;
                    }
                }
                old_v += old.mesh.vertices.len();
                new_v += new.mesh.vertices.len();
                old_i += old.mesh.indices.len();
                new_i += new.mesh.indices.len();
                old_patches += old.simplified_positive_patches;
                new_patches += new.simplified_positive_patches;
                old_meshes.push(old.mesh);
                new_meshes.push(new.mesh);
            }
            assert_eq!(frost.snapshot(), snapshot);
            assert_eq!(g.earth, earth);
            let a = junction_witness(&old_meshes.iter().collect::<Vec<_>>(), face);
            let b = junction_witness(&new_meshes.iter().collect::<Vec<_>>(), face);
            assert_eq!(a.cracks, b.cracks);
            assert_eq!(a.coincident_mismatch, b.coincident_mismatch);
            println!(
                "GLOBAL_SNOW_INTERIOR_AB {label} paid={paid:.8} strict_vertices={old_v} preview_vertices={new_v} strict_indices={old_i} preview_indices={new_i} strict_patches={old_patches} preview_patches={new_patches} strict_us={strict_us} preview_us={preview_us} max_position_m={max_pos:.9} max_normal={max_normal:.9} exact_boundary={exact_boundary_count} old_gap={:.9} new_gap={:.9} cracks={}",
                a.max_gap_m, b.max_gap_m, b.cracks
            );
            assert!(new_v <= old_v && new_i <= old_i);
            total_saved += old_i - new_i;
        }
        assert!(
            total_saved > 0,
            "opt-in candidate must actually reduce geometry on genuine heat workload"
        );
    }

    #[test]
    fn coarse_visual_blocks_preserve_real_contour_and_reduce_geometry() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let n = FINE_FACE_RESOLUTION;
        let index = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, index);
        let c = source
            .iter()
            .map(|v| cell_coords(face, v.direction, n).unwrap())
            .sum::<DVec2>()
            / 3.;
        let mut total_saved = 0;
        for (label, area, budget, spread) in [
            ("small8", 0.025, 0.0125, 1.),
            ("large8_overlap", 4., 0.25, 4.),
        ] {
            let mut frost = FrostSurface::new(RADIUS, n).unwrap();
            let mut paid = 0.;
            for (x, y) in [
                (0., 0.),
                (1., 1.),
                (-5., 3.),
                (2., -7.),
                (8., 4.),
                (-9., -5.),
                (0., 0.),
                (-3., 8.),
            ] {
                let d = direction_at(face, c + DVec2::new(x, y) * spread, n);
                paid += frost
                    .apply_budgeted_disc(d, (area / std::f64::consts::PI).sqrt(), budget)
                    .unwrap()
                    .newly_thawed_m2;
            }
            assert!(paid > 0.);
            let snapshot = frost.snapshot();
            let (mut old_v, mut new_v, mut old_i, mut new_i, mut old_patches, mut new_patches) =
                (0, 0, 0, 0, 0, 0);
            let (mut strict_us, mut preview_us) = (0u128, 0u128);
            let (mut max_pos, mut max_normal) = (0f64, 0f64);
            let (mut old_meshes, mut new_meshes) = (Vec::new(), Vec::new());
            let mut exact_boundary_count = 0;
            for i in [index, index + 1] {
                let tri =
                    RefinementTriangle::new(id, i, face, triangle_source(&g, i), &frost, NOMINAL)
                        .unwrap();
                // Same actual canonical snapshot in both modes. Alternate
                // stage order between the two triangles; stage CPU elapsed
                // is evidence only, not a frame-time or whole-game measure.
                let run = |mode| {
                    let start = std::time::Instant::now();
                    let result = refine_exact_with_tolerance(
                        &tri,
                        &frost,
                        MAX_REFINEMENT_CELLS,
                        [false; 3],
                        mode,
                    )
                    .unwrap();
                    (result, start.elapsed().as_micros())
                };
                let ((old, ot), (new, nt)) = if i == index {
                    (run(ADAPTIVE_QUAD_TOLERANCE), run(COARSE_VISUAL_TOLERANCE))
                } else {
                    let n = run(COARSE_VISUAL_TOLERANCE);
                    let o = run(ADAPTIVE_QUAD_TOLERANCE);
                    (o, n)
                };
                strict_us += ot;
                preview_us += nt;
                assert_eq!(old.scanned_cells, new.scanned_cells);
                let area = polygon_area(&tri.cell_triangle).abs();
                assert!(
                    (new.clear_projected_cells2 + new.covered_projected_cells2 - area).abs() < 1e-5
                );
                assert!(
                    (old.clear_projected_cells2 - new.clear_projected_cells2).abs() <= area * 0.005,
                    "visual clear area change exceeds 0.5% of actual source triangle"
                );
                assert!(old.max_simplified_center_error_m <= MAX_SIMPLIFIED_CENTER_ERROR_M);
                assert!(old.max_simplified_normal_error <= MAX_SIMPLIFIED_NORMAL_ERROR);
                assert!(new.max_simplified_center_error_m <= COARSE_VISUAL_POSITION_M);
                assert!(new.max_simplified_normal_error <= COARSE_VISUAL_NORMAL);
                max_pos = max_pos.max(new.max_simplified_center_error_m);
                max_normal = max_normal.max(new.max_simplified_normal_error);
                let on_boundary = |v: &SurfaceVertex| {
                    cell_coords(face, v.direction, n)
                        .and_then(|p| tri.barycentric(p))
                        .is_some_and(|b| b.iter().any(|x| x.abs() < 1e-8))
                };
                let mut source_edges = Vec::new();
                for ids in new.mesh.indices.chunks_exact(3) {
                    for j in 0..3 {
                        let a = &new.mesh.vertices[ids[j] as usize];
                        let b = &new.mesh.vertices[ids[(j + 1) % 3] as usize];
                        if on_boundary(a) && on_boundary(b) {
                            source_edges.push((a.body_position, b.body_position));
                        }
                    }
                }
                for v in old.mesh.vertices.iter().filter(|v| on_boundary(v)) {
                    let nearest = source_edges
                        .iter()
                        .map(|&(a, b)| {
                            let d = b - a;
                            let q = if d.length_squared() > 0. {
                                ((v.body_position - a).dot(d) / d.length_squared()).clamp(0., 1.)
                            } else {
                                0.
                            };
                            v.body_position.distance(a + d * q)
                        })
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        nearest <= 0.035,
                        "source edge visual contour moved {nearest}m"
                    );
                    exact_boundary_count += 1;
                }
                let contour = |mesh: &SurfaceMeshData| {
                    let zero: Vec<_> = mesh
                        .vertices
                        .iter()
                        .map(|v| {
                            let p = cell_coords(face, v.direction, n).unwrap();
                            v.body_position
                                .distance(tri.support_at(p).unwrap().body_position)
                                < 1e-8
                        })
                        .collect();
                    let mut edges = Vec::new();
                    for ids in mesh.indices.chunks_exact(3) {
                        for k in 0..3 {
                            let a = ids[k] as usize;
                            let b = ids[(k + 1) % 3] as usize;
                            if zero[a] && zero[b] {
                                edges.push((
                                    mesh.vertices[a].body_position,
                                    mesh.vertices[b].body_position,
                                ));
                            }
                        }
                    }
                    edges
                };
                let a = contour(&old.mesh);
                let b = contour(&new.mesh);
                let distance = |p: DVec3, (a, b): (DVec3, DVec3)| {
                    let d = b - a;
                    let q = if d.length_squared() > 0. {
                        ((p - a).dot(d) / d.length_squared()).clamp(0., 1.)
                    } else {
                        0.
                    };
                    p.distance(a + d * q)
                };
                let max_error = |a: &[(DVec3, DVec3)], b: &[(DVec3, DVec3)]| {
                    a.iter()
                        .flat_map(|&(a, b)| [a, (a + b) * 0.5, b])
                        .map(|p| {
                            b.iter()
                                .map(|&q| distance(p, q))
                                .fold(f64::INFINITY, f64::min)
                        })
                        .fold(0., f64::max)
                };
                let contour_error = max_error(&a, &b).max(max_error(&b, &a));
                assert!(
                    contour_error <= 0.06,
                    "contour error {contour_error}m exceeds 6cm"
                );
                println!(
                    "GLOBAL_SNOW_BLOCKS_CONTOUR {label} tri={i} contour={contour_error:.8}m clear_delta_cells={:.8}",
                    (old.clear_projected_cells2 - new.clear_projected_cells2).abs()
                );
                old_v += old.mesh.vertices.len();
                new_v += new.mesh.vertices.len();
                old_i += old.mesh.indices.len();
                new_i += new.mesh.indices.len();
                old_patches += old.simplified_positive_patches;
                new_patches += new.simplified_positive_patches;
                old_meshes.push(old.mesh);
                new_meshes.push(new.mesh);
            }
            assert_eq!(frost.snapshot(), snapshot);
            assert_eq!(g.earth, earth);
            let a = junction_witness(&old_meshes.iter().collect::<Vec<_>>(), face);
            let b = junction_witness(&new_meshes.iter().collect::<Vec<_>>(), face);
            assert_eq!(b.hanging + b.cracks + b.coincident_mismatch, 0, "{b:?}");
            assert_eq!(a.cracks, b.cracks);
            assert_eq!(a.coincident_mismatch, b.coincident_mismatch);
            println!(
                "GLOBAL_SNOW_BLOCKS_AB {label} paid={paid:.8} strict_vertices={old_v} preview_vertices={new_v} strict_indices={old_i} preview_indices={new_i} strict_patches={old_patches} preview_patches={new_patches} strict_us={strict_us} preview_us={preview_us} max_position_m={max_pos:.9} max_normal={max_normal:.9} exact_boundary={exact_boundary_count} old_gap={:.9} new_gap={:.9} cracks={}",
                a.max_gap_m, b.max_gap_m, b.cracks
            );
            assert!(new_v <= old_v && new_i <= old_i);
            total_saved += old_i - new_i;
        }
        assert!(
            total_saved > 0,
            "coarse blocks must actually reduce geometry on genuine heat workload"
        );
    }

    #[test]
    fn coarse_visual_grid_dense_partial_heat_actual_capacity() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut dirty = None::<DirtyFrostTiles>;
        let mut paid = 0.;
        let mut pulses = 0;
        // 128 real local partial-depth receipts dispersed across one actual
        // 32-segment chunk. Not a fabricated scalar or unrecorded user aim.
        for y in (1usize..32).step_by(2) {
            for x in (2usize..31).step_by(4) {
                let i = 2 * (y * 32 + x);
                let c = triangle_source(&g, i)
                    .iter()
                    .map(|v| v.direction)
                    .sum::<DVec3>()
                    .normalize();
                let d = frost
                    .apply_budgeted_disc(c, (0.12 / std::f64::consts::PI).sqrt(), 0.035)
                    .unwrap();
                paid += d.newly_thawed_m2;
                pulses += 1;
                if let Some(q) = &mut dirty {
                    q.merge_delta(&d).unwrap();
                } else {
                    dirty = Some(DirtyFrostTiles::from_delta(&d).unwrap());
                }
            }
        }
        let dirty = dirty.unwrap();
        let snapshot = frost.snapshot();
        let order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
        let plan = ExactFrostPagePlan::new(&g, &t, &frost, NOMINAL, &order, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let ids = plan.selected_pages().collect::<Vec<_>>();
        assert!(ids.len() >= 768, "selected actual {}", ids.len());
        let mut strict = (0usize, 0usize, 0u128);
        let mut coarse = (0usize, 0usize, 0u128);
        let mut max_area_delta = 0f64;
        let mut edges = BTreeMap::<(u32, u32), Vec<ExactFrostPageEdge>>::new();
        let mut shared = 0;
        for id in ids.iter().copied() {
            let row = plan.row(id).unwrap();
            let preserve = row.selection.unwrap().unwrap();
            let tri = &row.triangle;
            let start = std::time::Instant::now();
            let a = refine_exact_with_tolerance(
                tri,
                &frost,
                MAX_REFINEMENT_CELLS,
                preserve,
                ADAPTIVE_QUAD_TOLERANCE,
            )
            .unwrap();
            strict.2 += start.elapsed().as_micros();
            let start = std::time::Instant::now();
            let b = refine_exact_with_tolerance(
                tri,
                &frost,
                MAX_REFINEMENT_CELLS,
                preserve,
                COARSE_VISUAL_TOLERANCE,
            )
            .unwrap();
            coarse.2 += start.elapsed().as_micros();
            strict.0 += a.mesh.vertices.len();
            strict.1 += a.mesh.indices.len();
            coarse.0 += b.mesh.vertices.len();
            coarse.1 += b.mesh.indices.len();
            let area = polygon_area(&tri.cell_triangle).abs();
            assert!((b.clear_projected_cells2 + b.covered_projected_cells2 - area).abs() < 1e-5);
            max_area_delta = max_area_delta
                .max((a.clear_projected_cells2 - b.clear_projected_cells2).abs() / area);
            let page_edges = page_edges(row, &b.mesh).unwrap();
            for (e, segments) in page_edges.into_iter().enumerate() {
                let a = row.source_ids[e];
                let b = row.source_ids[(e + 1) % 3];
                let key = (a.min(b), a.max(b));
                if let Some(other) = edges.remove(&key) {
                    assert!(
                        page_same_edge(&other, &segments),
                        "actual coarse shared source seam mismatch {key:?}"
                    );
                    shared += 1;
                } else {
                    edges.insert(key, segments);
                }
            }
        }
        assert_eq!(frost.snapshot(), snapshot);
        assert_eq!(g.earth, earth);
        assert!(
            max_area_delta < 0.015,
            "visual coverage delta max {max_area_delta}"
        );
        println!(
            "GLOBAL_SNOW_GRID_DENSE pulses={pulses} selected={} paid={paid:.8} strict_vertices={} coarse_vertices={} strict_indices={} coarse_indices={} strict_us={} coarse_us={} shared_seams={shared} max_clear_area_ratio={max_area_delta:.8} fit_legacy={}",
            ids.len(),
            strict.0,
            coarse.0,
            strict.1,
            coarse.1,
            strict.2,
            coarse.2,
            coarse.0 <= MAX_REFINED_VERTICES && coarse.1 <= MAX_REFINED_INDICES
        );
        assert!(
            coarse.0 * 3 < strict.0 && coarse.1 * 3 < strict.1,
            "dense visual reduction must exceed 3x"
        );
    }

    #[test]
    #[ignore = "explicit adaptive-grid-8 process mode: real dense monolithic retry proof"]
    fn coarse_grid_dense_monolithic_retry_actual_cache() {
        assert!(
            process_quad_tolerance().coarse_visual_blocks,
            "requires FOREST_SNOW_INTERIOR=adaptive-grid-8"
        );
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut dirty = None::<DirtyFrostTiles>;
        let mut paid = 0.;
        for y in (1usize..32).step_by(2) {
            for x in (2usize..31).step_by(4) {
                let i = 2 * (y * 32 + x);
                let c = triangle_source(&g, i)
                    .iter()
                    .map(|v| v.direction)
                    .sum::<DVec3>()
                    .normalize();
                let d = frost
                    .apply_budgeted_disc(c, (0.12 / std::f64::consts::PI).sqrt(), 0.035)
                    .unwrap();
                paid += d.newly_thawed_m2;
                if let Some(q) = &mut dirty {
                    q.merge_delta(&d).unwrap();
                } else {
                    dirty = Some(DirtyFrostTiles::from_delta(&d).unwrap());
                }
            }
        }
        let dirty = dirty.unwrap();
        let snapshot = frost.snapshot();
        let order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
        let plan = ExactFrostPagePlan::new(&g, &t, &frost, NOMINAL, &order, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let ids = plan.selected_pages().collect::<Vec<_>>();
        assert_eq!(ids.len(), 1010);
        let mut unique = BTreeSet::new();
        let mut total_refs = 0usize;
        let mut duplicate_payload = 0usize;
        for id in ids.iter().copied() {
            let tri = &plan.row(id).unwrap().triangle;
            let mut keys = BTreeSet::new();
            for r in tri.shoulder_rects().unwrap() {
                let (x0, x1, y0, y1) = r.tile_bounds(frost.tile_edge());
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        keys.insert(FrostTileKey { face: r.face, x, y });
                    }
                }
            }
            total_refs += keys.len();
            for key in keys {
                if let Some(FrostTileState::Mixed(v)) = frost.tile_state(key).unwrap() {
                    duplicate_payload += v.len();
                    unique.insert(key);
                }
            }
        }
        let unique_payload: usize = unique
            .iter()
            .map(|&k| match frost.tile_state(k).unwrap() {
                Some(FrostTileState::Mixed(v)) => v.len(),
                _ => 0,
            })
            .sum();
        println!(
            "GLOBAL_SNOW_RETRY_WITNESS selected={} paid={paid:.8} total_refs={total_refs} legacy_payload={duplicate_payload} unique_mixed={} unique_payload={unique_payload} legacy_witness_bytes={} cap={MAX_CACHE_TILE_BYTES}",
            ids.len(),
            unique.len(),
            duplicate_payload + total_refs * std::mem::size_of::<TileWitness>()
        );
        let mut cache = ExactRefinementCache::default();
        let mut best = 0;
        let mut stagnant = 0;
        let start = std::time::Instant::now();
        let mut complete = None;
        for pass in 1..=300 {
            let shell = GlobalFrostShell::build_with_cached_refinement(
                &g,
                &t,
                &frost,
                NOMINAL,
                &mut cache,
                &order,
                |tri| Ok(dirty.intersects_refinement(tri)?.then_some([false; 3])),
            )
            .unwrap();
            let count = shell.stats.refined_triangles;
            println!(
                "GLOBAL_SNOW_RETRY pass={pass} exact={count}/{} reused={} work={} mesh={} entries={} tile_bytes={} cached_vertices={} cached_indices={}",
                shell.stats.requested_exact_refinements,
                shell.stats.reused_refinements,
                shell.stats.deferred_work_refinements,
                shell.stats.deferred_mesh_refinements,
                cache.entries.len(),
                cache.tile_bytes,
                cache.vertices,
                cache.indices
            );
            if shell.exact_candidate_complete() {
                complete = Some(shell);
                break;
            }
            if count > best {
                best = count;
                stagnant = 0;
            } else {
                stagnant += 1;
            }
            if stagnant >= 4 {
                break;
            }
        }
        assert_eq!(frost.snapshot(), snapshot);
        assert_eq!(g.earth, earth);
        println!(
            "GLOBAL_SNOW_RETRY_RESULT complete={} best={best} entries={} tile_bytes={} wall_ms={}",
            complete.is_some(),
            cache.entries.len(),
            cache.tile_bytes,
            start.elapsed().as_millis()
        );
        let shell=complete.expect("actual bounded monolithic retry must converge without exceeding old witness/mesh limits");
        assert_eq!(shell.stats.refined_triangles, ids.len());
        assert_eq!(cache.entries.len(), ids.len());
        assert!(cache.tile_bytes <= MAX_CACHE_TILE_BYTES);
        assert_eq!(cache.mixed_tiles.len(), unique.len());
        let charged = cache.entries.values().map(|v| v.bytes).sum::<usize>()
            + cache
                .mixed_tiles
                .values()
                .map(|v| SharedMixedTile::charge(v.bytes.len()))
                .sum::<usize>();
        assert_eq!(cache.tile_bytes, charged);
        println!(
            "GLOBAL_SNOW_RETRY_COMPACT refs={total_refs} bytes_per_ref={} shared_mixed={} charged={charged} cap={MAX_CACHE_TILE_BYTES}",
            std::mem::size_of::<CachedTileWitness>(),
            cache.mixed_tiles.len()
        );
        let frame =
            LocalFrame::from_axes(g.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
        assert!(shell.to_bevy_mesh(frame).unwrap().is_some());
    }

    #[test]
    fn exact_bevel_preserves_area_and_earth_and_has_intermediate_normal_thickness() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let earth = g.earth.clone();
        let src = triangle_source(&g, g.earth.triangle_count() / 2);
        let center =
            (src[0].body_position + src[1].body_position + src[2].body_position).normalize();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let delta = frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let snapshot = frost.snapshot();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let tri =
            RefinementTriangle::new(id, g.earth.triangle_count() / 2, face, src, &frost, NOMINAL)
                .unwrap();
        let exact = refine_exact(&tri, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
        let previous = refine_exact_with_tolerance(
            &tri,
            &frost,
            MAX_REFINEMENT_CELLS,
            [false; 3],
            PREVIOUS_QUAD_TOLERANCE,
        )
        .unwrap();
        assert_eq!(previous.scanned_cells, exact.scanned_cells);
        assert!((previous.clear_projected_cells2 - exact.clear_projected_cells2).abs() < 1e-5);
        assert!((previous.covered_projected_cells2 - exact.covered_projected_cells2).abs() < 1e-5);
        assert!(exact.mesh.vertices.len() <= previous.mesh.vertices.len());
        assert!(exact.mesh.indices.len() <= previous.mesh.indices.len());
        assert!(exact.max_simplified_center_error_m <= MAX_SIMPLIFIED_CENTER_ERROR_M);
        assert!(exact.max_simplified_normal_error <= MAX_SIMPLIFIED_NORMAL_ERROR);
        println!(
            "GLOBAL_BEVEL_PERF strict_vertices={} adaptive_vertices={} strict_triangles={} adaptive_triangles={} strict_quads={} adaptive_quads={} center_error_m={:.8} normal_error={:.8}",
            previous.mesh.vertices.len(),
            exact.mesh.vertices.len(),
            previous.mesh.triangle_count(),
            exact.mesh.triangle_count(),
            previous.simplified_positive_quads,
            exact.simplified_positive_quads,
            exact.max_simplified_center_error_m,
            exact.max_simplified_normal_error
        );
        let points: Vec<_> = exact
            .mesh
            .vertices
            .iter()
            .map(|v| cell_coords(face, v.direction, FINE_FACE_RESOLUTION).unwrap())
            .collect();
        let mut covered = 0.;
        for ids in exact.mesh.indices.chunks_exact(3) {
            let vertices = [
                points[ids[0] as usize],
                points[ids[1] as usize],
                points[ids[2] as usize],
            ];
            covered += polygon_area(&vertices).abs();
        }
        assert!((covered - exact.covered_projected_cells2).abs() < 0.00001);
        assert!(
            (covered + exact.clear_projected_cells2 - polygon_area(&tri.cell_triangle).abs()).abs()
                < 0.00001
        );
        assert!(exact.clear_projected_cells2 > 0.);
        assert!(exact.scanned_cells as u64 > tri.cell_rect.cell_count());
        let mut tapered = 0;
        let mut unchanged = 0;
        let mut zero = 0;
        let mut lateral: f64 = 0.;
        for (v, p) in exact.mesh.vertices.iter().zip(points) {
            let base = tri.support_at(p).unwrap();
            let d = v.body_position - base.body_position;
            let normal_depth = d.dot(base.body_normal);
            lateral = lateral.max((d - base.body_normal * normal_depth).length());
            assert!(normal_depth >= -1e-8 && normal_depth <= NOMINAL + 1e-8);
            if normal_depth > 1e-7 && normal_depth < NOMINAL - 1e-7 {
                tapered += 1;
            }
            if normal_depth >= NOMINAL - 1e-7 {
                unchanged += 1;
            }
            if normal_depth <= 1e-7 {
                zero += 1;
            }
        }
        assert!(
            tapered > 50 && unchanged > 0 && zero > 0,
            "tapered={tapered} unchanged={unchanged} zero={zero}"
        );
        assert!(lateral < 1e-7);
        let junctions = junction_witness(&[exact.mesh()], face);
        println!("GLOBAL_BEVEL_JUNCTION {junctions:?}");
        assert_eq!(
            junctions.hanging + junctions.cracks + junctions.coincident_mismatch,
            0,
            "{junctions:?}"
        );
        assert_eq!(frost.snapshot(), snapshot);
        assert_eq!(g.earth, earth);
        println!(
            "GLOBAL_BEVEL authority_m2={:.9} clear_cells2={:.8} covered_cells2={covered:.8} tapered={tapered} zero_edge={zero} frozen={unchanged} lateral_m={lateral:.12} scanned={}",
            delta.newly_thawed_m2, exact.clear_projected_cells2, exact.scanned_cells
        );
    }


    #[test]
    fn actual_mixed_lava_stress_retains_exact_mesh_without_unreachable_deposits() {
        let recipe = crate::terrain::SelectedPlanetRecipe {
            size_id: 1,
            version: 2,
            face_resolution: FINE_FACE_RESOLUTION,
            graph_face_side: 56,
            village_count: 24,
            additional_links: 5,
            vegetation_subdivisions: 8,
            biome_version: crate::terrain::biome::BIOME_RECIPE_VERSION,
        };
        let terrain = ForestTerrain::with_selected_recipe(
            42,
            RADIUS,
            crate::terrain::ForestTerrainSettings::default(),
            recipe,
        )
        .unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        // First real stress-run contact positions at chunk 18186. Original
        // source and tool receipt API, not an artificial scalar field.
        let contacts = [
            DVec3::new(809.7040688063919, 934.4666546569445, -1583.6557352350148),
            DVec3::new(810.1371681013482, 933.8638510727777, -1583.7310150211326),
            DVec3::new(810.5033264481157, 933.2273958860425, -1583.8607418809486),
        ]
        .map(DVec3::normalize);
        let id = grid.cell_for(contacts[0]).unwrap();
        assert_eq!(id, ChunkId(18186));
        let g = geometry(&terrain, grid, id, 32);
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let radius = (1.75 / std::f64::consts::PI).sqrt();
        for c in contacts {
            assert!(
                frost
                    .apply_budgeted_disc(c, radius, 1.75)
                    .unwrap()
                    .newly_thawed_m2
                    > 0.
            );
        }
        let limits = crate::thaw::CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        let before = frost.compact_snapshot(limits).unwrap();
        let mut compared = 0;
        let mut original_deposits = 0;
        let mut skipped_deposits = 0;
        for i in 0..g.earth.triangle_count() {
            let source = triangle_source(&g, i);
            if source
                .iter()
                .all(|v| v.direction.distance(contacts[1]) * RADIUS > 5.0)
            {
                continue;
            }
            let t = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
            let search = t.shoulder_rects().unwrap();
            if search.iter().map(|r| r.cell_count()).sum::<u64>() > MAX_REFINEMENT_CELLS as u64
                || uniform_clear_work(&t, &frost, &search, MAX_REFINEMENT_CELLS).is_some()
            {
                continue;
            }
            let clip = ShoulderDepositClip::new(&t);
            let mut skipped = 0usize;
            let mut total = 0usize;
            for r in search {
                for q in depth_rectangles(r, &frost).unwrap() {
                    if q.depth == FULL_FROST {
                        continue;
                    }
                    for y in q.y0..q.y1 {
                        for x in q.x0..q.x1 {
                            total += 1;
                            if !clip.keeps(r.face, x, y) {
                                skipped += 1;
                            }
                            // The other-chart path never admits this shortcut.
                            let other = FrostFace::ALL.into_iter().find(|f| *f != face).unwrap();
                            assert!(clip.keeps(other, x, y));
                        }
                    }
                }
            }
            if skipped == 0 || total == skipped {
                continue;
            }
            let old = refine_exact_impl(
                &t,
                &frost,
                MAX_REFINEMENT_CELLS,
                [false; 3],
                COARSE_VISUAL_TOLERANCE,
                false,
            );
            let new = refine_exact_impl(
                &t,
                &frost,
                MAX_REFINEMENT_CELLS,
                [false; 3],
                COARSE_VISUAL_TOLERANCE,
                true,
            );
            let (old, new) = match (old, new) {
                (Ok(old), Ok(new)) => (old, new),
                (Err(a), Err(b)) => {
                    assert_eq!(a, b);
                    continue;
                }
                (a, b) => panic!(
                    "different completion: old={:?} new={:?}",
                    a.as_ref().map(|_| ()),
                    b.as_ref().map(|_| ())
                ),
            };
            assert_eq!(old.mesh, new.mesh, "source {i}");
            assert_eq!(
                old.clear_projected_cells2.to_bits(),
                new.clear_projected_cells2.to_bits()
            );
            assert_eq!(
                old.covered_projected_cells2.to_bits(),
                new.covered_projected_cells2.to_bits()
            );
            assert_eq!(old.scanned_cells, new.scanned_cells);
            assert_eq!(old.work_cells, new.work_cells);
            if new.covered_projected_cells2 > 0. && new.clear_projected_cells2 > 0. {
                compared += 1;
                original_deposits += total;
                skipped_deposits += skipped;
                if compared == 3 {
                    break;
                }
            }
        }
        assert!(compared > 0, "no mixed contour triangles compared");
        assert!(skipped_deposits > 0 && skipped_deposits < original_deposits);
        assert_eq!(before, frost.compact_snapshot(limits).unwrap());
        println!(
            "GLOBAL_SNOW_MIXED_DEPOSIT_CLIP compared={compared} original={original_deposits} skipped={skipped_deposits}"
        );
    }

    #[test]
    fn large_native_clear_receipt_certifies_empty_interior_under_small_work_budget() {
        let recipe = crate::terrain::SelectedPlanetRecipe {
            size_id: 1,
            version: 2,
            face_resolution: FINE_FACE_RESOLUTION,
            graph_face_side: 56,
            village_count: 24,
            additional_links: 5,
            vegetation_subdivisions: 8,
            biome_version: crate::terrain::biome::BIOME_RECIPE_VERSION,
        };
        let terrain = ForestTerrain::with_selected_recipe(
            42,
            RADIUS,
            crate::terrain::ForestTerrainSettings::default(),
            recipe,
        )
        .unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        // Actual native first large configured-thaw contact, chunk 18186.
        let center =
            DVec3::new(821.3122661807907, 919.3437706111865, -1586.5239108458156).normalize();
        let id = grid.cell_for(center).unwrap();
        assert_eq!(id, ChunkId(18186));
        let g = geometry(&terrain, grid, id, 32);
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let radius = (800.0 / std::f64::consts::PI).sqrt();
        let receipt = frost.apply_budgeted_disc(center, radius, 800.0).unwrap();
        assert!(receipt.newly_thawed_m2 > 790.0);
        let limits = crate::thaw::CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        let snapshot = frost.compact_snapshot(limits).unwrap();
        let mut interior = None;
        let mut certified = 0;
        for i in 0..g.earth.triangle_count() {
            let t = RefinementTriangle::new(id, i, face, triangle_source(&g, i), &frost, NOMINAL)
                .unwrap();
            let search = t.shoulder_rects().unwrap();
            let logical = search.iter().map(|r| r.cell_count()).sum::<u64>();
            if logical > UNIFORM_CLEAR_WORK as u64
                && logical <= MAX_REFINEMENT_CELLS as u64
                && uniform_clear_work(&t, &frost, &search, UNIFORM_CLEAR_WORK).is_some()
            {
                certified += 1;
                if interior.is_none() {
                    interior = Some(t);
                }
            }
        }
        assert!(
            certified > 100,
            "certified only {certified} actual interior triangles"
        );
        let t = interior.unwrap();
        // The rigorous proof is independent of the selected visual recipe.
        let fast = refine_exact_with_tolerance(
            &t,
            &frost,
            UNIFORM_CLEAR_WORK,
            [true; 3],
            COARSE_VISUAL_TOLERANCE,
        )
        .unwrap();
        let reference = refine_exact_impl(
            &t,
            &frost,
            MAX_REFINEMENT_CELLS,
            [true; 3],
            COARSE_VISUAL_TOLERANCE,
            false,
        )
        .unwrap();
        assert_eq!(fast.mesh.vertices.len(), 0);
        assert!(fast.mesh.indices.is_empty());
        assert_eq!(reference.mesh, fast.mesh);
        assert_eq!(reference.covered_projected_cells2, 0.);
        assert!(
            (reference.clear_projected_cells2 - fast.clear_projected_cells2).abs()
                < fast.clear_projected_cells2 * 1e-8
        );
        assert_eq!(fast.scanned_cells, reference.scanned_cells);
        assert!(fast.work_cells < reference.work_cells);
        assert!(matches!(
            refine_exact_with_tolerance(
                &t,
                &frost,
                UNIFORM_CLEAR_WORK - 1,
                [true; 3],
                COARSE_VISUAL_TOLERANCE
            ),
            Err(RefinementError::WorkLimit)
        ));
        assert_eq!(frost.compact_snapshot(limits).unwrap(), snapshot);
        // Three separately opened real corner cells do not certify a clear
        // middle, even though all authoritative endpoint depths are zero.
        let mut corner_only = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        for v in t.source {
            corner_only
                .apply_disc(v.direction, 0.12, FULL_FROST)
                .unwrap();
        }
        let mixed =
            RefinementTriangle::new(id, t.triangle_index, face, t.source, &corner_only, NOMINAL)
                .unwrap();
        assert_eq!(mixed.canonical_depth, [0; 3]);
        assert!(
            uniform_clear_work(
                &mixed,
                &corner_only,
                &mixed.shoulder_rects().unwrap(),
                UNIFORM_CLEAR_WORK
            )
            .is_none()
        );
        let search = mixed.shoulder_rects().unwrap();
        assert!(search.iter().map(|r| r.cell_count()).sum::<u64>() > UNIFORM_CLEAR_WORK as u64);
        assert!(matches!(
            refine_exact_with_tolerance(
                &mixed,
                &corner_only,
                UNIFORM_CLEAR_WORK,
                [false; 3],
                COARSE_VISUAL_TOLERANCE
            ),
            Err(RefinementError::WorkLimit)
        ));
        println!(
            "GLOBAL_SNOW_CLEAR_CERTIFICATE actual_receipt_m2={} certified={certified} logical_cells={} work_cells={}",
            receipt.newly_thawed_m2, fast.scanned_cells, fast.work_cells
        );
    }

    #[test]
    fn actual_native_plasma_cross_chunk_preserved_edge_diagnostic() {
        let recipe = crate::terrain::SelectedPlanetRecipe {
            size_id: 1,
            version: 2,
            face_resolution: FINE_FACE_RESOLUTION,
            graph_face_side: 56,
            village_count: 24,
            additional_links: 5,
            vegetation_subdivisions: 8,
            biome_version: crate::terrain::biome::BIOME_RECIPE_VERSION,
        };
        let t = ForestTerrain::with_selected_recipe(
            42,
            RADIUS,
            crate::terrain::ForestTerrainSettings::default(),
            recipe,
        )
        .unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let center = DVec3::new(794.2440541120263, 946.5815486458703, -1583.691313709274);
        assert_eq!(grid.cell_for(center), Some(ChunkId(18186)));
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let r = (50. / std::f64::consts::PI).sqrt() as f32;
        let d = frost
            .apply_budgeted_disc(center.normalize(), f64::from(r), 50.)
            .unwrap();
        println!(
            "NATIVE_PLASMA_REPLAY actual_radius={r} paid={:.15}",
            d.newly_thawed_m2
        );
        let mut known = 0;
        for (id, originals) in [
            (ChunkId(18186), [1811usize, 1819]),
            (ChunkId(18185), [1903usize, 1911]),
        ] {
            let g = geometry(&t, grid, id, 32);
            let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
            let mut edges = BTreeSet::new();
            for edge in &g.earth_edges {
                for p in edge.windows(2) {
                    edges.insert((p[0].min(p[1]), p[0].max(p[1])));
                }
            }
            for i in originals {
                let ids = &g.earth.indices[i * 3..i * 3 + 3];
                let preserve = std::array::from_fn(|j| {
                    let a = ids[j];
                    let b = ids[(j + 1) % 3];
                    edges.contains(&(a.min(b), a.max(b)))
                });
                let tri =
                    RefinementTriangle::new(id, i, face, triangle_source(&g, i), &frost, NOMINAL)
                        .unwrap();
                let result = refine_exact_with_tolerance(
                    &tri,
                    &frost,
                    MAX_REFINEMENT_CELLS,
                    preserve,
                    COARSE_VISUAL_TOLERANCE,
                );
                println!(
                    "NATIVE_PLASMA_REPLAY chunk={id:?} tri={i} preserve={preserve:?} corner={:?} result={:?}",
                    tri.canonical_depth,
                    result
                        .as_ref()
                        .map(|r| (r.mesh.vertices.len(), r.mesh.indices.len()))
                        .map_err(|e| *e)
                );
                if matches!(result, Err(RefinementError::NeedRefinedNeighbor)) {
                    known += 1;
                }
            }
        }
        assert_eq!(
            known, 4,
            "must reproduce actual deferred original triangle IDs"
        );
    }

    #[test]
    #[ignore = "requires explicit adaptive-grid-8 process mode: actual paired native plasma receipt"]
    fn actual_native_plasma_cross_chunk_atomic_candidate_witness() {
        assert!(process_quad_tolerance().coarse_visual_blocks);
        let recipe = crate::terrain::SelectedPlanetRecipe {
            size_id: 1,
            version: 2,
            face_resolution: FINE_FACE_RESOLUTION,
            graph_face_side: 56,
            village_count: 24,
            additional_links: 5,
            vegetation_subdivisions: 8,
            biome_version: crate::terrain::biome::BIOME_RECIPE_VERSION,
        };
        let t = ForestTerrain::with_selected_recipe(
            42,
            RADIUS,
            crate::terrain::ForestTerrainSettings::default(),
            recipe,
        )
        .unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let center = DVec3::new(794.2440541120263, 946.5815486458703, -1583.691313709274);
        let a = ChunkId(18186);
        let b = ChunkId(18185);
        let ae = ChunkEdge::ALL
            .into_iter()
            .find(|&e| grid.neighbor(a, e) == Some(b))
            .unwrap();
        let be = grid.reciprocal_edge(a, b).unwrap();
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let pristine = frost.clone();
        let r = (50. / std::f64::consts::PI).sqrt() as f32;
        let d = frost
            .apply_budgeted_disc(center.normalize(), f64::from(r), 50.)
            .unwrap();
        assert!((d.newly_thawed_m2 - 49.99824704379479).abs() < 1e-12);
        let limits = crate::thaw::CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        let snapshot = frost.compact_snapshot(limits).unwrap();
        let build = |id: ChunkId, open: ChunkEdge| {
            let g = geometry(&t, grid, id, 32);
            let order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
            let mut edges = BTreeSet::new();
            for edge in ChunkEdge::ALL {
                if edge == open {
                    continue;
                }
                for p in g.edge(edge).windows(2) {
                    edges.insert((p[0].min(p[1]), p[0].max(p[1])));
                }
            }
            let mut cache = ExactRefinementCache::default();
            for pass in 1..=64 {
                let mut query = ResidentFrostLookup::new(&frost);
                let shell = GlobalFrostShell::build_with_cached_refinement(
                    &g,
                    &t,
                    &frost,
                    NOMINAL,
                    &mut cache,
                    &order,
                    |tri| {
                        if !query.intersects_refinement(tri)? {
                            return Ok(None);
                        }
                        let ids =
                            &g.earth.indices[tri.triangle_index * 3..tri.triangle_index * 3 + 3];
                        Ok(Some(std::array::from_fn(|i| {
                            edges.contains(&(
                                ids[i].min(ids[(i + 1) % 3]),
                                ids[i].max(ids[(i + 1) % 3]),
                            ))
                        })))
                    },
                )
                .unwrap();
                if shell.exact_candidate_complete() {
                    println!(
                        "NATIVE_PLASMA_PAIR chunk={id:?} pass={pass} exact={} V={} I={}",
                        shell.stats.refined_triangles,
                        shell.shell.vertices.len(),
                        shell.shell.indices.len()
                    );
                    return (g, shell);
                }
                assert_eq!(
                    shell.stats.deferred_neighbour_refinements, 0,
                    "non-shared source edge must stay genuinely protected"
                );
            }
            panic!("actual paired candidate did not finish");
        };
        let (ga, sa) = build(a, ae);
        let (gb, sb) = build(b, be);
        assert_eq!(sa.stats.refined_triangles, 62);
        assert_eq!(sb.stats.refined_triangles, 20);
        let wa = sa.outer_seam_witness(&ga, ae).unwrap();
        let wb = sb.outer_seam_witness(&gb, be).unwrap();
        wa.matches_neighbor(&wb).unwrap();
        wb.matches_neighbor(&wa).unwrap();
        println!(
            "NATIVE_PLASMA_PAIR actual_shared_segments={}/{} reciprocal_edges={ae:?}/{be:?} paid={:.15}",
            wa.segments.len(),
            wb.segments.len(),
            d.newly_thawed_m2
        );
        let old = GlobalFrostShell::build(&gb, &t, &pristine, NOMINAL)
            .unwrap()
            .outer_seam_witness(&gb, be)
            .unwrap();
        assert!(
            wa.matches_neighbor(&old).is_err(),
            "must never publish against stale actually retained full chord"
        );
        let mut changed = wb.clone();
        if let Some(s) = changed.segments.first_mut() {
            s.body0 += DVec3::Y * 0.01;
        }
        assert!(wa.matches_neighbor(&changed).is_err());
        assert_eq!(frost.compact_snapshot(limits).unwrap(), snapshot);
    }

    #[test]
    fn coarse_visual_grid_cross_cube_seam() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let n = u32::from(grid.side());
        let id = ChunkId((n / 2) * n);
        let edge = ChunkEdge::UMin;
        let neighbor = grid.neighbor(id, edge).unwrap();
        let other = grid.reciprocal_edge(id, neighbor).unwrap();
        let a = geometry(&t, grid, id, 64);
        let b = geometry(&t, grid, neighbor, 64);
        let av = a.edge(edge);
        let a0 = av[av.len() / 2];
        let a1 = av[av.len() / 2 + 1];
        let da0 = a.earth.vertices[a0 as usize].direction;
        let da1 = a.earth.vertices[a1 as usize].direction;
        let find_b = |d: DVec3| {
            *b.edge(other)
                .iter()
                .find(|&&i| b.earth.vertices[i as usize].direction.distance(d) < 1e-12)
                .unwrap()
        };
        let b0 = find_b(da0);
        let b1 = find_b(da1);
        let index_for = |g: &ChunkGeometry, u: u32, v: u32| {
            g.earth
                .indices
                .chunks_exact(3)
                .position(|face| face.contains(&u) && face.contains(&v))
                .unwrap()
        };
        let ai = index_for(&a, a0, a1);
        let bi = index_for(&b, b0, b1);
        let fa = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let fb = frost_face(grid.cell_coords(neighbor).unwrap().0).unwrap();
        assert_ne!(fa, fb);
        let center = (da0 + da1).normalize();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let delta = frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let ta =
            RefinementTriangle::new(id, ai, fa, triangle_source(&a, ai), &frost, NOMINAL).unwrap();
        let tb =
            RefinementTriangle::new(neighbor, bi, fb, triangle_source(&b, bi), &frost, NOMINAL)
                .unwrap();
        assert!(
            bevel_search_rects(&ta)
                .unwrap()
                .iter()
                .any(|r| r.face == fb)
        );
        assert!(
            bevel_search_rects(&tb)
                .unwrap()
                .iter()
                .any(|r| r.face == fa)
        );
        let ra = refine_exact_with_tolerance(
            &ta,
            &frost,
            MAX_REFINEMENT_CELLS,
            [false; 3],
            COARSE_VISUAL_TOLERANCE,
        )
        .unwrap();
        let rb = refine_exact_with_tolerance(
            &tb,
            &frost,
            MAX_REFINEMENT_CELLS,
            [false; 3],
            COARSE_VISUAL_TOLERANCE,
        )
        .unwrap();
        assert!(ra.clear_projected_cells2 > 0. && rb.clear_projected_cells2 > 0.);
        let plane = da0.cross(da1).normalize();
        let mut matches = 0;
        let mut tapered = 0;
        let mut max_error = 0.0_f64;
        for va in &ra.mesh.vertices {
            if va.direction.dot(plane).abs() > 1e-10 {
                continue;
            }
            if let Some(vb) = rb
                .mesh
                .vertices
                .iter()
                .find(|v| v.direction.distance(va.direction) < 1e-10)
            {
                matches += 1;
                let error = va.body_position.distance(vb.body_position);
                max_error = max_error.max(error);
                let pa = cell_coords(fa, va.direction, FINE_FACE_RESOLUTION).unwrap();
                let base = ta.support_at(pa).unwrap();
                let height = (va.body_position - base.body_position).dot(base.body_normal);
                if height > 1e-7 && height < NOMINAL - 1e-7 {
                    tapered += 1;
                }
            }
        }
        assert!(
            matches > 10 && tapered > 2,
            "matches={matches} tapered={tapered}"
        );
        assert!(max_error < 1e-7, "seam bevel difference {max_error}");
        let junctions = junction_witness(&[ra.mesh(), rb.mesh()], fa);
        println!("GLOBAL_SNOW_GRID_CUBE_JUNCTION {junctions:?}");
        assert_eq!(
            junctions.hanging + junctions.cracks + junctions.coincident_mismatch,
            0,
            "{junctions:?}"
        );
        println!(
            "GLOBAL_SNOW_GRID_CUBE_SEAM matches={matches} tapered={tapered} max_error_m={max_error:.12}"
        );
    }

    #[test]
    fn exact_bevel_uses_shared_spherical_lower_cells_across_cube_face() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let n = u32::from(grid.side());
        let id = ChunkId((n / 2) * n);
        let edge = ChunkEdge::UMin;
        let neighbor = grid.neighbor(id, edge).unwrap();
        let other = grid.reciprocal_edge(id, neighbor).unwrap();
        let a = geometry(&t, grid, id, 64);
        let b = geometry(&t, grid, neighbor, 64);
        let av = a.edge(edge);
        let a0 = av[av.len() / 2];
        let a1 = av[av.len() / 2 + 1];
        let da0 = a.earth.vertices[a0 as usize].direction;
        let da1 = a.earth.vertices[a1 as usize].direction;
        let find_b = |d: DVec3| {
            *b.edge(other)
                .iter()
                .find(|&&i| b.earth.vertices[i as usize].direction.distance(d) < 1e-12)
                .unwrap()
        };
        let b0 = find_b(da0);
        let b1 = find_b(da1);
        let index_for = |g: &ChunkGeometry, u: u32, v: u32| {
            g.earth
                .indices
                .chunks_exact(3)
                .position(|face| face.contains(&u) && face.contains(&v))
                .unwrap()
        };
        let ai = index_for(&a, a0, a1);
        let bi = index_for(&b, b0, b1);
        let fa = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let fb = frost_face(grid.cell_coords(neighbor).unwrap().0).unwrap();
        assert_ne!(fa, fb);
        let center = (da0 + da1).normalize();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let delta = frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let ta =
            RefinementTriangle::new(id, ai, fa, triangle_source(&a, ai), &frost, NOMINAL).unwrap();
        let tb =
            RefinementTriangle::new(neighbor, bi, fb, triangle_source(&b, bi), &frost, NOMINAL)
                .unwrap();
        assert!(
            bevel_search_rects(&ta)
                .unwrap()
                .iter()
                .any(|r| r.face == fb)
        );
        assert!(
            bevel_search_rects(&tb)
                .unwrap()
                .iter()
                .any(|r| r.face == fa)
        );
        let ra = refine_exact(&ta, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
        let rb = refine_exact(&tb, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
        assert!(ra.clear_projected_cells2 > 0. && rb.clear_projected_cells2 > 0.);
        let plane = da0.cross(da1).normalize();
        let mut matches = 0;
        let mut tapered = 0;
        let mut max_error = 0.0_f64;
        for va in &ra.mesh.vertices {
            if va.direction.dot(plane).abs() > 1e-10 {
                continue;
            }
            if let Some(vb) = rb
                .mesh
                .vertices
                .iter()
                .find(|v| v.direction.distance(va.direction) < 1e-10)
            {
                matches += 1;
                let error = va.body_position.distance(vb.body_position);
                max_error = max_error.max(error);
                let pa = cell_coords(fa, va.direction, FINE_FACE_RESOLUTION).unwrap();
                let base = ta.support_at(pa).unwrap();
                let height = (va.body_position - base.body_position).dot(base.body_normal);
                if height > 1e-7 && height < NOMINAL - 1e-7 {
                    tapered += 1;
                }
            }
        }
        assert!(
            matches > 10 && tapered > 2,
            "matches={matches} tapered={tapered}"
        );
        assert!(max_error < 1e-7, "seam bevel difference {max_error}");
        let junctions = junction_witness(&[ra.mesh(), rb.mesh()], fa);
        println!("GLOBAL_BEVEL_CUBE_JUNCTION {junctions:?}");
        assert_eq!(
            junctions.hanging + junctions.cracks + junctions.coincident_mismatch,
            0,
            "{junctions:?}"
        );
        println!(
            "GLOBAL_BEVEL_CUBE_SEAM matches={matches} tapered={tapered} max_error_m={max_error:.12}"
        );
        let dirty = DirtyFrostTiles::from_delta(&delta).unwrap();
        let order_a = (0..a.earth.triangle_count()).collect::<Vec<_>>();
        let order_b = (0..b.earth.triangle_count()).collect::<Vec<_>>();
        let ap = ExactFrostPagePlan::new(&a, &t, &frost, NOMINAL, &order_a, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let bp = ExactFrostPagePlan::new(&b, &t, &frost, NOMINAL, &order_b, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap();
        let aw = ap
            .build_page(
                ExactFrostPageId {
                    chunk: id,
                    original_triangle: ai,
                },
                MAX_REFINEMENT_CELLS,
            )
            .unwrap();
        let bw = bp
            .build_page(
                ExactFrostPageId {
                    chunk: neighbor,
                    original_triangle: bi,
                },
                MAX_REFINEMENT_CELLS,
            )
            .unwrap();
        let ae = (0..3)
            .find(|&edge| {
                let [x, y] = aw.witness().source_edge(edge).unwrap();
                (x.distance(da0) < 1e-11 && y.distance(da1) < 1e-11)
                    || (x.distance(da1) < 1e-11 && y.distance(da0) < 1e-11)
            })
            .unwrap();
        let be = (0..3)
            .find(|&edge| {
                let [x, y] = bw.witness().source_edge(edge).unwrap();
                (x.distance(da0) < 1e-11 && y.distance(da1) < 1e-11)
                    || (x.distance(da1) < 1e-11 && y.distance(da0) < 1e-11)
            })
            .unwrap();
        assert!(
            aw.witness().matches_outer_edge(ae, bw.witness(), be),
            "actual cross-cube page boundary differs"
        );
        assert!(
            !aw.witness()
                .matches_outer_edge(ae, bw.witness(), (be + 1) % 3)
        );
        println!(
            "GLOBAL_SNOW_PAGE_CUBE exact_outer_segments={}",
            aw.witness().edge(ae).unwrap().len()
        );
    }
    #[test]
    fn adjacent_visible_chunk_dirty_routing_includes_the_covered_shoulder() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let edge = ChunkEdge::UMax;
        let neighbor = grid.neighbor(id, edge).unwrap();
        assert_eq!(
            grid.cell_coords(id).unwrap().0,
            grid.cell_coords(neighbor).unwrap().0
        );
        let g = geometry(&t, grid, id, 32);
        let edge_vertices = g.edge(edge);
        let seam = g.earth.vertices[edge_vertices[edge_vertices.len() / 2] as usize].direction;
        let to_other = (grid.center(neighbor).unwrap()
            - seam * grid.center(neighbor).unwrap().dot(seam))
        .normalize();
        let old_face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let [a, b, c, d] = grid
            .bounds(id)
            .unwrap()
            .corners
            .map(|v| cell_coords(old_face, v, FINE_FACE_RESOLUTION).unwrap());
        let old = FrostCellRect::bounds(old_face, &[a, b, c, d], FINE_FACE_RESOLUTION, 1).unwrap();
        let mut witness = None;
        // Find an actual hit outside the old one-cell dirty margin, while the
        // bounded new shoulder route still invalidates both visible chunks.
        for offset in [0.18_f64, 0.20, 0.22, 0.24, 0.28] {
            let center =
                (seam * (offset / RADIUS).cos() + to_other * (offset / RADIUS).sin()).normalize();
            let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
            let delta = frost
                .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
                .unwrap();
            let dirty = DirtyFrostTiles::from_delta(&delta).unwrap();
            if !dirty.intersects_rect(old) {
                assert!(dirty.intersects_chunk(grid, id).unwrap());
                assert!(dirty.intersects_chunk(grid, neighbor).unwrap());
                assert!(
                    !dirty
                        .intersects_chunk(grid, grid.cell_for(-up()).unwrap())
                        .unwrap()
                );
                witness = Some(offset);
                break;
            }
        }
        assert!(witness.is_some());
        println!(
            "GLOBAL_BEVEL_DIRTY_MARGIN off_edge_m={:.3}",
            witness.unwrap()
        );
    }
    #[test]
    fn exact_refinement_touching_coarse_edge_defers_until_neighbor_is_ready() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let index = g.earth.triangle_count() / 2;
        let src = triangle_source(&g, index);
        let center = (src[0].body_position + src[1].body_position).normalize();
        frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let tri = RefinementTriangle::new(id, index, face, src, &frost, NOMINAL).unwrap();
        assert_eq!(
            refine_exact(&tri, &frost, MAX_REFINEMENT_CELLS, [true; 3]).unwrap_err(),
            RefinementError::NeedRefinedNeighbor
        );
        assert!(refine_exact(&tri, &frost, MAX_REFINEMENT_CELLS, [false, true, true]).is_ok());
        assert_eq!(
            refine_exact(&tri, &frost, 1, [false; 3]).unwrap_err(),
            RefinementError::WorkLimit
        );
    }



    #[test]
    fn native_external_edge_reports_actual_neighbor_before_interior_work_then_matches_opened_mesh()
    {
        let terrain = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let mut g = geometry(&terrain, grid, id, 32);
        let count = g.earth.triangle_count();
        let edge = ChunkEdge::VMin;
        let edge_ids = g.edge(edge);
        let middle = edge_ids.len() / 2;
        let (a, b) = (edge_ids[middle - 1], edge_ids[middle]);
        let target = g
            .earth
            .indices
            .chunks_exact(3)
            .position(|tri| tri.contains(&a) && tri.contains(&b))
            .unwrap();
        let aim = (g.earth.vertices[a as usize].body_position
            + g.earth.vertices[b as usize].body_position)
            .normalize();
        // Actual neighbouring chunk edge heat. Put the genuinely pristine
        // earlier retained source rows first and this actual outer triangle
        // last in draw order, as in the trace where exterior discovery came
        // only after hundreds of Work deferrals.
        let forced = (0..count)
            .filter(|&i| {
                i != target
                    && triangle_source(&g, i)
                        .iter()
                        .all(|v| v.direction.distance(aim) * RADIUS > 5.0)
            })
            .take(14)
            .collect::<BTreeSet<_>>();
        assert_eq!(forced.len(), 14);
        let mut order = forced.iter().copied().collect::<Vec<_>>();
        order.extend((0..count).filter(|i| *i != target && !forced.contains(i)));
        order.push(target);
        let original = g.earth.indices.clone();
        g.earth.indices = order
            .iter()
            .flat_map(|&i| original[i * 3..i * 3 + 3].iter().copied())
            .collect();
        let target_index = count - 1;
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        assert!(
            frost
                .apply_disc(aim, 0.18, FULL_FROST)
                .unwrap()
                .newly_thawed_m2
                > 0.
        );
        let limits = crate::thaw::CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        let snapshot = frost.compact_snapshot(limits).unwrap();
        let flags = |t: &RefinementTriangle, closed: bool| {
            let ids = &g.earth.indices[t.triangle_index * 3..t.triangle_index * 3 + 3];
            std::array::from_fn(|i| {
                closed
                    && t.triangle_index == target_index
                    && ((ids[i] == a && ids[(i + 1) % 3] == b)
                        || (ids[i] == b && ids[(i + 1) % 3] == a))
            })
        };
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let actual = RefinementTriangle::new(
            id,
            target_index,
            face,
            triangle_source(&g, target_index),
            &frost,
            NOMINAL,
        )
        .unwrap();
        // This is a genuine existing exact kernel/chord error, not a dirty
        // tile used to invent a seam or a manually injected deferral.
        assert_eq!(
            refine_exact(&actual, &frost, MAX_REFINEMENT_CELLS, flags(&actual, true)).unwrap_err(),
            RefinementError::NeedRefinedNeighbor
        );
        let mut old_cache = ExactRefinementCache::default();
        let mut new_cache = ExactRefinementCache::default();
        let mut query = ResidentFrostLookup::new(&frost);
        let old =
            GlobalFrostShell::build_with_cached_refinement(
                &g,
                &terrain,
                &frost,
                NOMINAL,
                &mut old_cache,
                &order,
                |t| {
                    Ok((forced.contains(&order[t.triangle_index])
                        || query.intersects_refinement(t)?)
                    .then_some(flags(t, true)))
                },
            )
            .unwrap();
        assert!(
            old.deferred_exact_triangles
                .contains(&(target_index, ExactCandidateDeferral::Work))
        );
        let mut query = ResidentFrostLookup::new(&frost);
        let early =
            GlobalFrostShell::build_with_cached_refinement_deferred_assembly(
                &g,
                &terrain,
                &frost,
                NOMINAL,
                &mut new_cache,
                &order,
                |t| {
                    Ok((forced.contains(&order[t.triangle_index])
                        || query.intersects_refinement(t)?)
                    .then_some(flags(t, true)))
                },
            )
            .unwrap();
        assert!(
            early
                .deferred_exact_triangles
                .contains(&(target_index, ExactCandidateDeferral::Neighbor))
        );
        assert!(!early.exact_candidate_complete() && early.shell.indices.is_empty());
        assert!(early.stats.scanned_refinement_cells <= MAX_CHUNK_REFINEMENT_CELLS);
        assert!(early.outer_seam_witness(&g, edge).is_err());
        // Open the actual edge only for the independent final geometry
        // comparison. The runtime still requires a reciprocal actual
        // neighbour and atomic publication; this test grants no permit.
        let finish = |cache: &mut ExactRefinementCache, native: bool| {
            for _ in 0..32 {
                let mut query = ResidentFrostLookup::new(&frost);
                let mut select = |t: &RefinementTriangle| {
                    Ok((forced.contains(&order[t.triangle_index])
                        || query.intersects_refinement(t)?)
                    .then_some(flags(t, false)))
                };
                let shell = if native {
                    GlobalFrostShell::build_with_cached_refinement_deferred_assembly(
                        &g,
                        &terrain,
                        &frost,
                        NOMINAL,
                        cache,
                        &order,
                        &mut select,
                    )
                    .unwrap()
                } else {
                    GlobalFrostShell::build_with_cached_refinement(
                        &g,
                        &terrain,
                        &frost,
                        NOMINAL,
                        cache,
                        &order,
                        &mut select,
                    )
                    .unwrap()
                };
                assert!(shell.stats.scanned_refinement_cells <= MAX_CHUNK_REFINEMENT_CELLS);
                if shell.exact_candidate_complete() {
                    return shell;
                }
            }
            panic!("real opened exact candidate must converge")
        };
        let old = finish(&mut old_cache, false);
        let new = finish(&mut new_cache, true);
        assert_eq!(old.refined_triangles, new.refined_triangles);
        assert_eq!(old.shell, new.shell);
        assert_eq!(old.candidate_mesh_counts(), new.candidate_mesh_counts());
        assert_eq!(
            old.stats.requested_exact_refinements,
            new.stats.requested_exact_refinements
        );
        assert_eq!(snapshot, frost.compact_snapshot(limits).unwrap());
    }

    #[test]
    fn native_deferred_assembly_matches_strict_reference_after_real_retry() {
        let terrain = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let mut g = geometry(&terrain, grid, id, 32);
        let count = g.earth.triangle_count();
        let order = (0..count).rev().collect::<Vec<_>>();
        let original = g.earth.indices.clone();
        let mid = count / 2;
        let source = triangle_source(&g, mid);
        let aim = (source[0].body_position + source[1].body_position + source[2].body_position)
            .normalize();
        g.earth.indices = order
            .iter()
            .flat_map(|&i| original[i * 3..i * 3 + 3].iter().copied())
            .collect();
        let mut frost = FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        frost.apply_disc(aim, 0.18, FULL_FROST).unwrap();
        let limits = crate::thaw::CompactFrostLimits {
            clear_runs: 100_000,
            mixed_tiles: 100_000,
            mixed_bytes: 64 * 1024 * 1024,
        };
        let snapshot = frost.compact_snapshot(limits).unwrap();
        let mut old_cache = ExactRefinementCache::default();
        let mut new_cache = ExactRefinementCache::default();
        let mut selection_calls = 0;
        let mut query = ResidentFrostLookup::new(&frost);
        let prepared = GlobalFrostShell::prepare_native_refinement(
            &g, &terrain, &frost, NOMINAL, &mut new_cache, &order,
            |t| {
                selection_calls += 1;
                Ok((order[t.triangle_index] < 14 || query.intersects_refinement(t)?)
                    .then_some([false; 3]))
            },
        ).unwrap();
        assert_eq!(selection_calls, count);
        let mut deferred = 0;
        let mut complete = None;
        for _ in 0..32 {
            // Actual local heated triangles, plus real pristine triangles
            // already selected by an earlier resident. Work must exceed a
            // single invocation without changing any source/witness rules.
            let mut query = ResidentFrostLookup::new(&frost);
            let old = GlobalFrostShell::build_with_cached_refinement(
                &g,
                &terrain,
                &frost,
                NOMINAL,
                &mut old_cache,
                &order,
                |t| {
                    Ok(
                        (order[t.triangle_index] < 14 || query.intersects_refinement(t)?)
                            .then_some([false; 3]),
                    )
                },
            )
            .unwrap();
            let native = prepared.build(&mut new_cache).unwrap();
            assert_eq!(native.stats, old.stats);
            assert_eq!(native.refined_triangles, old.refined_triangles);
            assert_eq!(
                native.deferred_exact_triangles,
                old.deferred_exact_triangles
            );
            assert_eq!(
                native.candidate_mesh_counts(),
                (old.shell.vertices.len(), old.shell.indices.len())
            );
            assert_eq!(
                native.exact_candidate_complete(),
                old.exact_candidate_complete()
            );
            if native.exact_candidate_complete() {
                assert_eq!(native.shell, old.shell);
                complete = Some(native);
                break;
            }
            deferred += 1;
            assert!(native.shell.vertices.is_empty() && native.shell.indices.is_empty());
            let frame =
                LocalFrame::from_axes(g.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
            assert!(native.to_bevy_mesh(frame).is_err());
            assert!(native.outer_seam_witness(&g, ChunkEdge::UMin).is_err());
        }
        assert!(deferred > 0, "actual bounded work deferral required");
        assert_eq!(selection_calls, count, "native retry reselected its immutable cut");
        drop(prepared);
        let native = complete.expect("strict real exact candidate must converge");
        assert!(!native.shell.indices.is_empty());
        assert_eq!(snapshot, frost.compact_snapshot(limits).unwrap());
        // A same-ID changed static vertex must not bypass the old support
        // validation solely because the preceding retry had a valid witness.
        g.earth.vertices[0].body_position += DVec3::X * 0.1;
        let rejected = GlobalFrostShell::build_with_cached_refinement_deferred_assembly(
            &g,
            &terrain,
            &frost,
            NOMINAL,
            &mut new_cache,
            &order,
            |_| Ok(None),
        );
        assert!(matches!(rejected,Err(e) if e.contains("foreign static terrain geometry")));
    }

    #[test]
    fn strict_candidate_never_publishes_new_deferred_or_uncertified_coarse_holes() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let index = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, index);
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        frost
            .apply_disc(source[0].direction, 0.25, FULL_FROST)
            .unwrap();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let tri = RefinementTriangle::new(id, index, face, source, &frost, NOMINAL).unwrap();
        assert!(tri.canonical_depth.iter().any(|&v| v < FULL_FROST));
        assert!(tri.canonical_depth.iter().any(|&v| v == FULL_FROST));
        let order: Vec<_> = (0..g.earth.triangle_count()).collect();
        let mut cache = ExactRefinementCache::default();
        let shell = GlobalFrostShell::build_with_cached_refinement(
            &g,
            &t,
            &frost,
            NOMINAL,
            &mut cache,
            &order,
            |candidate| {
                if candidate.triangle_index == index {
                    Err(RefinementError::WorkLimit)
                } else {
                    Ok(None)
                }
            },
        )
        .unwrap();
        assert!(!shell.exact_candidate_complete());
        assert_eq!(shell.stats.refined_triangles, 0);
        assert!(shell.stats.requested_exact_refinements > 0);
        assert!(
            shell
                .deferred_exact_triangles
                .contains(&(index, ExactCandidateDeferral::Work))
        );
        assert!(shell.stats.deferred_unknown_selections > 0);
        let frame =
            LocalFrame::from_axes(g.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
        assert!(shell.to_bevy_mesh(frame).is_err());
        let bogus = GlobalFrostShell::build_with_cached_refinement(
            &g,
            &t,
            &frost,
            NOMINAL,
            &mut cache,
            &order,
            |_| Ok(None),
        )
        .unwrap();
        assert!(!bogus.exact_candidate_complete());
        assert!(
            bogus
                .deferred_exact_triangles
                .contains(&(index, ExactCandidateDeferral::UnknownSelection))
        );
        assert!(bogus.to_bevy_mesh(frame).is_err());
    }

    #[test]
    fn certified_pristine_neighbor_preserves_the_shared_interior_snow_chord() {
        let triangles = [0, 1, 2, 2, 1, 3];
        let mut mixed = [Ok(Some([false; 3])), Ok(None)];
        preserve_certified_coarse_edges(&triangles, &mut mixed).unwrap();
        assert_eq!(mixed[0], Ok(Some([false, true, false])));
        let mut paired = [Ok(Some([false; 3])), Ok(Some([false; 3]))];
        preserve_certified_coarse_edges(&triangles, &mut paired).unwrap();
        assert_eq!(paired, [Ok(Some([false; 3])); 2]);
        let mut unknown = [Ok(Some([false; 3])), Err(RefinementError::UnknownSelection)];
        preserve_certified_coarse_edges(&triangles, &mut unknown).unwrap();
        assert_eq!(unknown[0], Ok(Some([false; 3])));
    }

    #[test]
    fn actual_cross_triangle_micro_melt_stays_local_after_bounded_strict_recovery() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let mut edges = BTreeMap::<(u32, u32), Vec<usize>>::new();
        for (i, tri) in g.earth.indices.chunks_exact(3).enumerate() {
            for e in 0..3 {
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                edges.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        let (&(a, b), pair) = edges
            .iter()
            .find(|(_, pair)| {
                pair.len() == 2
                    && pair.iter().all(|&i| {
                        g.earth.indices[i * 3..i * 3 + 3].iter().all(|&v| {
                            let [x, y] = g.earth_lattice[v as usize];
                            (8..=24).contains(&x) && (8..=24).contains(&y)
                        })
                    })
            })
            .unwrap();
        let center = (g.earth.vertices[a as usize].body_position
            + g.earth.vertices[b as usize].body_position)
            .normalize();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let radius = 0.18;
        frost.apply_disc(center, radius, FULL_FROST).unwrap();
        let order: Vec<_> = (0..g.earth.triangle_count()).collect();
        let mut cache = ExactRefinementCache::default();
        let mut complete = None;
        for _ in 0..16 {
            let mut query = ResidentFrostLookup::new(&frost);
            let candidate = GlobalFrostShell::build_with_cached_refinement(
                &g,
                &t,
                &frost,
                NOMINAL,
                &mut cache,
                &order,
                |tri| Ok(query.intersects_refinement(tri)?.then_some([false; 3])),
            )
            .unwrap();
            if candidate.exact_candidate_complete() {
                complete = Some(candidate);
                break;
            }
        }
        let shell = complete.expect("bounded exact cross-triangle candidate must converge");
        assert!(pair.iter().all(|i| shell.refined_triangles.contains(i)));
        assert_eq!(
            shell.stats.requested_exact_refinements,
            shell.stats.refined_triangles
        );
        let points: Vec<_> = shell
            .shell
            .vertices
            .iter()
            .map(|v| cell_coords(face, v.direction, FINE_FACE_RESOLUTION).unwrap())
            .collect();
        let covered = |p: DVec2| {
            shell.shell.indices.chunks_exact(3).any(|tri| {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| points[i as usize]);
                let den = cross(b - a, c - a);
                if den.abs() <= EPS {
                    return false;
                }
                [
                    cross(b - a, p - a) / den,
                    cross(c - b, p - b) / den,
                    cross(a - c, p - c) / den,
                ]
                .iter()
                .all(|&x| x >= -1e-8)
            })
        };
        let melt_center = cell_coords(face, center, FINE_FACE_RESOLUTION).unwrap();
        assert!(
            !covered(melt_center),
            "actual clear center must remain open after the paired exact mesh"
        );
        let mut distant = 0;
        for &i in pair {
            let source = triangle_source(&g, i);
            let p = source.map(|v| cell_coords(face, v.direction, FINE_FACE_RESOLUTION).unwrap());
            for u in 1..8 {
                for v in 1..8 - u {
                    let point =
                        p[0] + (p[1] - p[0]) * (u as f64 / 8.) + (p[2] - p[0]) * (v as f64 / 8.);
                    let direction = direction_at(face, point, FINE_FACE_RESOLUTION);
                    if direction.distance(center) * RADIUS > radius + round::R + 0.05 {
                        distant += 1;
                        assert!(
                            covered(point),
                            "coarse triangular aperture outside actual local heat/shoulder"
                        );
                    }
                }
            }
        }
        assert!(distant > 10);
        println!(
            "GLOBAL_SNOW_LOCAL_CROSS_TRIANGLE exact={} distant_opaque_probes={distant}",
            shell.refined_triangles.len()
        );
    }

    #[test]
    fn exact_pending_cache_advances_across_bounded_attempts_without_regression() {
        let t = terrain();
        let grid = ChunkGrid::new(12).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 2);
        let mut frost = FrostSurface::new(RADIUS, 64).unwrap();
        let center = grid.center(id).unwrap();
        frost.apply_disc(center, 20., 127).unwrap();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let first =
            RefinementTriangle::new(id, 0, face, triangle_source(&g, 0), &frost, NOMINAL).unwrap();
        let second =
            RefinementTriangle::new(id, 1, face, triangle_source(&g, 1), &frost, NOMINAL).unwrap();
        let budget = first
            .cell_rect
            .cell_count()
            .max(second.cell_rect.cell_count()) as usize;
        assert!((budget as u64) < first.cell_rect.cell_count() + second.cell_rect.cell_count());
        let mut cache = ExactRefinementCache::default();
        let mut build = || {
            let mut refine = |tri: &RefinementTriangle, frost: &FrostSurface, cap| {
                if tri.triangle_index > 1 {
                    return Ok(None);
                }
                cache
                    .resolve(tri.triangle_index, tri, frost, cap, [false; 3], &[])
                    .map(Some)
            };
            GlobalFrostShell::build_impl(&g, &t, &frost, NOMINAL, Some(&mut refine), true, budget)
                .unwrap()
        };
        let first_pass = build();
        assert_eq!(first_pass.refined_triangles, vec![0]);
        assert_eq!(first_pass.stats.deferred_work_refinements, 1);
        assert!(!first_pass.exact_candidate_complete());
        let frame =
            LocalFrame::from_axes(g.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
        assert!(first_pass.to_bevy_mesh(frame).is_err());
        assert!(first_pass.stats.scanned_refinement_cells <= budget);
        let second_pass = build();
        assert_eq!(second_pass.refined_triangles, vec![0, 1]);
        assert_eq!(second_pass.stats.reused_refinements, 1);
        assert_eq!(second_pass.stats.deferred_work_refinements, 0);
        assert!(second_pass.exact_candidate_complete());
        assert!(second_pass.to_bevy_mesh(frame).is_ok());
        assert!(second_pass.stats.scanned_refinement_cells <= budget);
        let third_pass = build();
        assert_eq!(third_pass.refined_triangles, vec![0, 1]);
        assert_eq!(third_pass.stats.reused_refinements, 2);
        assert_eq!(third_pass.stats.scanned_refinement_cells, 0);
        assert_eq!(third_pass.shell, second_pass.shell);
        println!(
            "GLOBAL_SNOW_BOUNDED_RETRY 1->2 exact stable mesh, fresh cells per pass <= {budget}"
        );
    }

    #[test]
    fn exact_cache_uses_original_ids_and_invalidates_only_actual_local_changed_tiles() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let index = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, index);
        let center = source
            .iter()
            .map(|v| v.body_position)
            .sum::<DVec3>()
            .normalize();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        frost
            .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let tri = RefinementTriangle::new(id, index, face, source, &frost, NOMINAL).unwrap();
        let mut cache = ExactRefinementCache::default();
        let first = cache
            .resolve(index, &tri, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
            .unwrap();
        let mut reordered = tri.clone();
        reordered.triangle_index = 0;
        let hit = cache
            .resolve(index, &reordered, &frost, 0, [false; 3], &[])
            .unwrap();
        assert!(hit.reused);
        assert_eq!(hit.mesh, first.mesh);
        assert!(cache.allocated_payload_bytes() > 0);
        frost
            .apply_budgeted_disc(-center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let far_hit = cache
            .resolve(index, &reordered, &frost, 0, [false; 3], &[])
            .unwrap();
        assert!(far_hit.reused);
        assert_eq!(far_hit.mesh, first.mesh);
        frost
            .apply_budgeted_disc(center, (0.02 / std::f64::consts::PI).sqrt(), 0.02)
            .unwrap();
        let current = RefinementTriangle::new(id, index, face, source, &frost, NOMINAL).unwrap();
        assert_eq!(
            cache
                .resolve(index, &current, &frost, 0, [false; 3], &[])
                .unwrap_err(),
            RefinementError::WorkLimit
        );
        let fresh = cache
            .resolve(
                index,
                &current,
                &frost,
                MAX_REFINEMENT_CELLS,
                [false; 3],
                &[],
            )
            .unwrap();
        assert!(!fresh.reused);
        assert_ne!(fresh.mesh, first.mesh);
        cache.clear();
        assert_eq!(cache.allocated_payload_bytes(), 0);
    }

    #[test]
    fn fine_single_chart_cache_reuses_only_exact_unchanged_boundary_tile_rows() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let i = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, i);
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        for compact in [false, true] {
            let mut frost = if compact {
                FrostSurface::new_compact(RADIUS, FINE_FACE_RESOLUTION).unwrap()
            } else {
                FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap()
            };
            let center = source
                .iter()
                .map(|v| v.body_position)
                .sum::<DVec3>()
                .normalize();
            // Retain a genuinely mixed, non-pristine exact shell, rather
            // than prove cache reuse only for all-full ground.
            frost
                .apply_budgeted_disc(center, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
                .unwrap();
            let tri = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
            let rects = tri.shoulder_rects().unwrap();
            let [r] = rects.as_slice() else {
                panic!("expected a single interior chart")
            };
            assert!(
                r.x0 > 0 && r.y0 > 0 && r.x1 < FINE_FACE_RESOLUTION && r.y1 < FINE_FACE_RESOLUTION
            );
            let edge = frost.tile_edge();
            let (tx0, tx1, ty0, ty1) = r.tile_bounds(edge);
            let mut intersecting_boundary = None;
            'tiles: for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let key = FrostTileKey { face, x: tx, y: ty };
                    if frost.tile_state(key) != Some(None) {
                        continue;
                    }
                    let inside = FrostCell {
                        face,
                        x: (tx * edge).max(r.x0),
                        y: (ty * edge).max(r.y0),
                    };
                    for y in ty * edge..(ty + 1) * edge {
                        for x in tx * edge..(tx + 1) * edge {
                            if x < r.x0 || x >= r.x1 || y < r.y0 || y >= r.y1 {
                                intersecting_boundary =
                                    Some((key, inside, FrostCell { face, x, y }));
                                break 'tiles;
                            }
                        }
                    }
                }
            }
            let (key, inside, outside) = intersecting_boundary.expect("shared boundary tile");
            let mut cache = ExactRefinementCache::default();
            let first = cache
                .resolve(i, &tri, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
                .unwrap();
            // A real subcell heat receipt changes an outside byte of exactly
            // the same tile, not a synthetic revision or a hash comparison.
            let delta = frost
                .apply_disc(frost.cell_direction(outside).unwrap(), 1e-6, 32)
                .unwrap();
            assert_eq!(delta.changed_cells, 1);
            assert_eq!(delta.changed_tiles.len(), 1);
            assert_eq!(delta.changed_tiles[0].key, key);
            let next = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
            let hit = cache.resolve(i, &next, &frost, 0, [false; 3], &[]).unwrap();
            assert!(hit.reused);
            assert_eq!(hit.mesh, first.mesh);
            let actual = refine_exact(&next, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
            assert_eq!(actual.mesh, hit.mesh);
            assert_eq!(actual.clear_projected_cells2, hit.clear_projected_cells2);
            assert_eq!(
                actual.covered_projected_cells2,
                hit.covered_projected_cells2
            );
            // Capture the now-mixed tile, then independently change its same
            // outside byte again: mixed-to-mixed reuse must also be exact.
            let mut mixed_cache = ExactRefinementCache::default();
            mixed_cache
                .resolve(i, &next, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
                .unwrap();
            let delta = frost
                .apply_disc(frost.cell_direction(outside).unwrap(), 1e-6, 32)
                .unwrap();
            assert_eq!(delta.changed_cells, 1);
            assert_eq!(delta.changed_tiles[0].key, key);
            let next = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
            let hit = mixed_cache
                .resolve(i, &next, &frost, 0, [false; 3], &[])
                .unwrap();
            assert!(hit.reused);
            assert_eq!(hit.mesh, first.mesh);
            let actual = refine_exact(&next, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
            assert_eq!(actual.mesh, hit.mesh);
            // Same tile, but now inside the real search: the old exact mesh
            // may never be certified current from either cache, even if the
            // changed padded cell does not visibly affect this triangle.
            let delta = frost
                .apply_disc(frost.cell_direction(inside).unwrap(), 1e-6, 64)
                .unwrap();
            assert_eq!(delta.changed_cells, 1);
            assert_eq!(delta.changed_tiles[0].key, key);
            let next = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
            for cache in [&mut cache, &mut mixed_cache] {
                assert_eq!(
                    cache
                        .resolve(i, &next, &frost, 0, [false; 3], &[])
                        .unwrap_err(),
                    RefinementError::WorkLimit
                );
                let refreshed = cache
                    .resolve(i, &next, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
                    .unwrap();
                assert!(!refreshed.reused);
                let actual = refine_exact(&next, &frost, MAX_REFINEMENT_CELLS, [false; 3]).unwrap();
                assert_eq!(refreshed.mesh, actual.mesh);
            }
        }
    }

    #[test]
    fn shared_exact_mixed_versions_preserve_old_bytes_until_last_owner() {
        let t = terrain();
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 32);
        let i = g.earth.triangle_count() / 2;
        let source = triangle_source(&g, i);
        let center = source
            .iter()
            .map(|v| v.body_position)
            .sum::<DVec3>()
            .normalize();
        let face = frost_face(grid.cell_coords(id).unwrap().0).unwrap();
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        frost
            .apply_budgeted_disc(center, (0.025 / std::f64::consts::PI).sqrt(), 0.0125)
            .unwrap();
        let tri = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
        let mut cache = ExactRefinementCache::default();
        let a = cache
            .resolve(i, &tri, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
            .unwrap();
        let b = cache
            .resolve(i + 1, &tri, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
            .unwrap();
        assert_eq!(a.mesh, b.mesh);
        let old_keys = cache.mixed_tiles.keys().copied().collect::<BTreeSet<_>>();
        assert!(!old_keys.is_empty());
        assert!(cache.mixed_tiles.values().all(|v| v.users == 2));
        assert!(
            cache.entries[&i]
                .tiles
                .iter()
                .any(|&(_, tag)| tag == TILE_ABSENT)
        );
        let old_bytes = cache
            .mixed_tiles
            .iter()
            .map(|(&k, v)| (k, v.bytes.clone()))
            .collect::<BTreeMap<_, _>>();
        frost
            .apply_budgeted_disc(center, (0.025 / std::f64::consts::PI).sqrt(), 0.0125)
            .unwrap();
        let cur = RefinementTriangle::new(id, i, face, source, &frost, NOMINAL).unwrap();
        let fresh = cache
            .resolve(i, &cur, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
            .unwrap();
        assert!(!fresh.reused);
        assert_ne!(fresh.mesh, a.mesh);
        for (&key, bytes) in &old_bytes {
            assert_eq!(
                cache.mixed_tiles.get(&key).unwrap().bytes.as_ref(),
                bytes.as_ref()
            );
        }
        assert!(!cache.entries[&(i + 1)].matches(&cur, &frost, [false; 3], &cache.mixed_tiles));
        let again = cache
            .resolve(i + 1, &cur, &frost, MAX_REFINEMENT_CELLS, [false; 3], &[])
            .unwrap();
        assert!(!again.reused);
        assert_eq!(fresh.mesh, again.mesh);
        assert!(cache.mixed_tiles.values().all(|v| v.users == 2));
        assert!(
            old_keys
                .iter()
                .any(|key| !cache.mixed_tiles.contains_key(key))
        );
        // The two sentinel tags are distinguishable, exact and require no
        // pooled byte allocation. Real local change above exercises mixed.
        let key = cache.entries[&i]
            .tiles
            .iter()
            .find(|&&(_, tag)| tag == TILE_ABSENT)
            .unwrap()
            .0;
        assert_eq!(frost.tile_state(key), Some(None));
        assert_ne!(TILE_ABSENT, TILE_CLEAR);
        let tags = cache.retain_witnesses(&[(key, None), (key, Some(&FrostTileState::Clear))]);
        assert_eq!(tags.as_ref(), &[(key, TILE_ABSENT), (key, TILE_CLEAR)]);
        // Test-only sentinel references are not attached to any entry.
        cache.tile_bytes -= tags.len() * std::mem::size_of::<CachedTileWitness>();
        cache.remove(i);
        assert!(cache.mixed_tiles.values().all(|v| v.users == 1));
        cache.remove(i + 1);
        assert!(cache.mixed_tiles.is_empty());
        assert_eq!(cache.allocated_payload_bytes(), 0);
        cache.clear();
        assert_eq!(cache.allocated_payload_bytes(), 0);
    }

    #[test]
    fn bevel_region_index_preserves_exact_brute_force_decisions_across_cube_seams() {
        let n = FINE_FACE_RESOLUTION;
        let mut field = BevelField {
            width_m: round::R,
            n,
            radius_m: RADIUS,
            lowers: Vec::new(),
            lower_bins: BTreeMap::new(),
            shoulder: round::Shoulder::default(),
            checks: 0,
        };
        // Include sparse/highly fragmented canonical rectangles on all
        // charts, including the edges and corners which share the sphere.
        for face in FrostFace::ALL {
            for i in 0..96u32 {
                let x = if i % 2 == 0 { 0 } else { n - 1 };
                let y = if i % 3 == 0 { n - 1 } else { n / 2 + i };
                field
                    .add_lower(BevelRegion::new(
                        face,
                        DepthRect {
                            x0: x,
                            x1: x + 1,
                            y0: y,
                            y1: y + 1,
                            depth: 0,
                        },
                        n,
                    ))
                    .unwrap();
            }
        }
        assert!(field.lowers.len() > 512);
        let mut yes = 0;
        let mut no = 0;
        for face in FrostFace::ALL {
            for x in [0, 8, 64, n / 2, n - 64, n - 8, n - 1] {
                for y in [0, n / 2 - 2, n / 2 + 32, n / 2 + 128, n - 1] {
                    let rect = DepthRect {
                        x0: x,
                        x1: x + 1,
                        y0: y,
                        y1: y + 1,
                        depth: FULL_FROST,
                    };
                    let corners = rect_corners(rect).map(|p| direction_at(face, p, n));
                    let center = direction_at(face, DVec2::new(x as f64 + 0.5, y as f64 + 0.5), n);
                    let reach = corners
                        .iter()
                        .map(|p| p.distance(center) * RADIUS)
                        .fold(0., f64::max)
                        + round::R
                        + 1e-8;
                    let brute = field
                        .lowers
                        .iter()
                        .any(|r| r.distance_m(center, n, RADIUS) <= reach);
                    let indexed = field.affects(face, rect).unwrap();
                    assert_eq!(indexed, brute, "face {face:?}, rect ({x}, {y})");
                    if indexed {
                        yes += 1;
                    } else {
                        no += 1;
                    }
                }
            }
        }
        assert!(yes > 0 && no > 0);
        assert!(field.checks < MAX_BEVEL_CHECKS);
        println!(
            "GLOBAL_SNOW_BEVEL_REGION_INDEX regions={} affected={yes} unaffected={no} checks={}",
            field.lowers.len(),
            field.checks
        );
    }

    #[test]
    fn exact_vertex_interning_does_not_merge_different_attributes() {
        let t = terrain();
        let grid = ChunkGrid::new(12).unwrap();
        let g = geometry(&t, grid, grid.cell_for(up()).unwrap(), 2);
        let vertex = g.earth.vertices[0];
        let mut out = ExactRefinement {
            mesh: SurfaceMeshData::default(),
            scanned_cells: 0,
            work_cells: 0,
            clear_projected_cells2: 0.,
            covered_projected_cells2: 0.,
            simplified_positive_quads: 0,
            simplified_positive_patches: 0,
            max_simplified_center_error_m: 0.,
            max_simplified_normal_error: 0.,
            reused: false,
        };
        let mut intern = HashMap::new();
        assert_eq!(
            intern_exact_vertex(&mut out, &mut intern, vertex).unwrap(),
            0
        );
        assert_eq!(
            intern_exact_vertex(&mut out, &mut intern, vertex).unwrap(),
            0
        );
        let mut changed = vertex;
        changed.moisture = if vertex.moisture == 0. { 1. } else { 0. };
        assert_eq!(
            intern_exact_vertex(&mut out, &mut intern, changed).unwrap(),
            1
        );
        assert_eq!(out.mesh.vertices, vec![vertex, changed]);
    }

    #[test]
    fn deferred_exact_triangles_are_not_reported_as_refined_even_after_clear_proof() {
        let t = terrain();
        let grid = ChunkGrid::new(12).unwrap();
        let id = grid.cell_for(up()).unwrap();
        let g = geometry(&t, grid, id, 2);
        let mut frost = FrostSurface::new(RADIUS, 64).unwrap();
        frost
            .apply_disc(grid.center(id).unwrap(), 1000., FULL_FROST)
            .unwrap();
        let shell =
            GlobalFrostShell::build_with_refinement(&g, &t, &frost, NOMINAL, |tri, _, _| match tri
                .triangle_index
            {
                0 => Err(RefinementError::NeedRefinedNeighbor),
                1 => Err(RefinementError::WorkLimit),
                2 => Err(RefinementError::ComplexityLimit),
                _ => Ok(None),
            })
            .unwrap();
        assert_eq!(shell.stats.deferred_refinements, 3);
        assert_eq!(shell.stats.deferred_neighbour_refinements, 1);
        assert_eq!(shell.stats.deferred_work_refinements, 1);
        assert_eq!(shell.stats.deferred_complexity_refinements, 1);
        assert_eq!(shell.stats.deferred_mesh_refinements, 0);
        assert_eq!(
            shell.stats.omitted_clear_triangles,
            g.earth.triangle_count()
        );
        assert!(shell.refined_triangles.is_empty());
        assert!(shell.shell.is_empty());
    }
}

#[cfg(test)]
mod e289_selected_dirty_source_tests {
    use super::*;
    #[test]
    fn large_compact_actual_local_disc_routes_only_its_profile_and_changed_tiles() {
        let mut frost = FrostSurface::new_compact(6250., LARGE_FACE_RESOLUTION).unwrap();
        let delta = frost
            .apply_budgeted_disc(
                DVec3::new(1., 1., 0.2).normalize(),
                (0.01 / std::f64::consts::PI).sqrt(),
                0.01,
            )
            .unwrap();
        assert_eq!(delta.face_resolution, LARGE_FACE_RESOLUTION);
        assert!(delta.newly_thawed_m2 > 0. && delta.newly_thawed_m2 <= 0.01 + 1e-8);
        let dirty = DirtyFrostTiles::from_delta(&delta).unwrap();
        assert!(!dirty.is_empty() && dirty.matches(&frost));
        assert!(dirty.len() <= delta.changed_tiles.len());
        let keys = delta
            .changed_tiles
            .iter()
            .map(|t| t.key)
            .collect::<Vec<_>>();
        let guest_dirty = DirtyFrostTiles::from_applied_keys(&frost, &keys).unwrap();
        assert_eq!(guest_dirty.len(), dirty.len());
        let wrong = FrostSurface::new_compact(6250., FINE_FACE_RESOLUTION).unwrap();
        assert!(!dirty.matches(&wrong));
        let mut forged = delta.clone();
        forged.face_resolution = LARGE_FACE_RESOLUTION / 2;
        assert!(DirtyFrostTiles::from_delta(&forged).is_err());
    }
}
