//! E243: a sparse scalar frost mask on the reference sphere, not terrain.
//! Missing tiles are entirely frozen; completed tiles cost one marker.
//! Coordinates and area are independent of view/LOD, elevation and render origin.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const FROST_VERSION: u16 = 1;
pub const FULL_FROST: u8 = 255;
const TILE_EDGE: u32 = 16;
const LEGACY_MAX_FACE_RESOLUTION: u32 = 8192;
pub const FINE_FROST_VERSION: u16 = 2;
pub const FINE_FACE_RESOLUTION: u32 = 262144;
const MAX_FACE_RESOLUTION: u32 = FINE_FACE_RESOLUTION;
// Fine full-tile markers are cheap, but never enumerate a planetary-scale
// fine cap or accept an unbounded partial-cell operation.
const MAX_FINE_BRUSH_TILES: usize = 400_000;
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
#[derive(Debug)]
pub struct FrostSurface {
    radius_m: f64,
    face_resolution: u32,
    tiles: BTreeMap<FrostTileKey, FrostTileState>,
    // A held, exhausted cap stays exhausted under every monotonic merge.
    // Neither this hint nor the in-flight journal is part of the wire format.
    exhausted: Option<(DVec3, f64)>,
    pending: Option<Box<DiscWork>>,
}

impl Clone for FrostSurface {
    fn clone(&self) -> Self {
        Self {
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            tiles: if self.pending.is_some() {
                self.committed_tiles()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect()
            } else {
                self.tiles.clone()
            },
            exhausted: None,
            pending: None,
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
        if !radius_m.is_finite()
            || radius_m <= 0.0
            || !(4.0 * std::f64::consts::PI * radius_m * radius_m).is_finite()
            || radius_m * radius_m <= 0.0
        {
            return Err("invalid reference sphere radius".into());
        }
        if !face_resolution.is_power_of_two() || face_resolution > MAX_FACE_RESOLUTION {
            return Err("face resolution must be a power of two in 1..262144".into());
        }
        Ok(Self {
            radius_m,
            face_resolution,
            tiles: BTreeMap::new(),
            exhausted: None,
            pending: None,
        })
    }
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
    // While a job is suspended its BeforeTiles journal is also a read barrier.
    // Frost only decreases, so every previously present key is still in tiles.
    fn committed_tile(&self, key: &FrostTileKey) -> Option<&FrostTileState> {
        if let Some(old) = self
            .pending
            .as_ref()
            .and_then(|job| job.before.tiles.get(key))
        {
            return old.as_ref();
        }
        self.tiles.get(key)
    }
    fn committed_tiles(&self) -> impl Iterator<Item = (&FrostTileKey, &FrostTileState)> {
        self.tiles.iter().filter_map(|(key, value)| {
            match self
                .pending
                .as_ref()
                .and_then(|job| job.before.tiles.get(key))
            {
                Some(old) => old.as_ref().map(|state| (key, state)),
                None => Some((key, value)),
            }
        })
    }
    pub fn stored_tiles(&self) -> usize {
        self.tiles.len() - self.pending.as_ref().map_or(0, |job| job.inserted)
    }
    pub fn allocated_frost_bytes(&self) -> usize {
        self.committed_tiles()
            .map(|(_, t)| match t {
                FrostTileState::Clear => 0,
                FrostTileState::Mixed(v) => v.len(),
            })
            .sum()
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
    fn square_area_m2(&self, x: u32, y: u32, edge: u32) -> f64 {
        let u0 = self.grid_uv(f64::from(x));
        let u1 = self.grid_uv(f64::from(x + edge));
        let v0 = self.grid_uv(f64::from(y));
        let v1 = self.grid_uv(f64::from(y + edge));
        let f = Self::solid_angle;
        (f(u1, v1) - f(u0, v1) - f(u1, v0) + f(u0, v0)) * self.radius_m * self.radius_m
    }
    fn solid_angle(u: f64, v: f64) -> f64 {
        (u * v).atan2((1.0 + u * u + v * v).sqrt())
    }

    /// Reuse shared vertices in a dense 16² tile. Keep exactly the same
    /// subtraction and multiplication order as square_area_m2.
    fn tile_areas(&self, key: FrostTileKey) -> [f64; (TILE_EDGE * TILE_EDGE) as usize] {
        let mut areas = [0.; (TILE_EDGE * TILE_EDGE) as usize];
        let mut prev = [0.; (TILE_EDGE + 1) as usize];
        // Power-of-two resolution makes the reciprocal exact.
        let step = 2.0 / f64::from(self.face_resolution);
        for y in 0..=TILE_EDGE {
            let v = -1.0 + step * f64::from(key.y * TILE_EDGE + y);
            let (mut left, mut diagonal) = (0., 0.);
            for x in 0..=TILE_EDGE {
                let u = -1.0 + step * f64::from(key.x * TILE_EDGE + x);
                let a = Self::solid_angle(u, v);
                let top = prev[x as usize];
                if y != 0 && x != 0 {
                    areas[((y - 1) * TILE_EDGE + x - 1) as usize] =
                        (a - left - top + diagonal) * self.radius_m * self.radius_m;
                }
                prev[x as usize] = a;
                diagonal = top;
                left = a;
            }
        }
        areas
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
        Some(match self.committed_tile(&key) {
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
        Some(matches!(
            self.committed_tile(&key),
            Some(FrostTileState::Clear)
        ))
    }
    pub fn frost_at(&self, direction: DVec3) -> Option<u8> {
        self.frost_cell(self.cell_at(direction)?)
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
        let (key, i) = self.tile_index(cell);
        let len = (self.tile_edge() * self.tile_edge()) as usize;
        self.mark_changed::<WITNESS>(key, changed, before);
        let state = self
            .tiles
            .entry(key)
            .or_insert_with(|| FrostTileState::Mixed(vec![FULL_FROST; len]));
        if let FrostTileState::Mixed(v) = state {
            v[i] = to;
        }
        delta.changed_cells += 1;
        delta.newly_thawed_m2 += area * f64::from(from - to) / f64::from(FULL_FROST);
    }
    /// Search only cube quadtree nodes whose enclosing chord ball overlaps the
    /// cap. Normalization of raw face points is 1-Lipschitz along the whole
    /// face (norm >= 1), hence the half-diagonal of the unnormalized square is
    /// a conservative bound even at corners. No whole-face scan for local heat.
    fn collect_tiles(
        &self,
        center: DVec3,
        chord: f64,
        max_tiles: usize,
    ) -> Result<Vec<(FrostTileKey, bool)>, String> {
        let mut search = TileSearch::default();
        search.restart(self.face_resolution);
        let mut tiles = Vec::new();
        while !search.finished() {
            if let Some(tile) = search.step(self, center, chord, max_tiles)? {
                tiles.push(tile);
            }
        }
        Ok(tiles)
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
        self.ensure_idle()?;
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
        let limit = if self.face_resolution > LEGACY_MAX_FACE_RESOLUTION {
            MAX_FINE_BRUSH_TILES
        } else {
            usize::MAX
        };
        let candidates = self
            .collect_tiles(center, chord, limit)
            .map_err(|_| "fine frost brush exceeds sparse tile work cap")?;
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
                self.tiles.insert(key, FrostTileState::Clear);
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
            let state = self.tiles.get_mut(&key).unwrap();
            if matches!(state,FrostTileState::Mixed(v) if v.iter().all(|&f|f==0)) {
                *state = FrostTileState::Clear;
            }
            delta.changed_tiles.push(FrostTileSnapshot {
                key,
                state: state.clone(),
            });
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
    /// Same depth-8 lower bound as cap_fraction, counted by scan lines.
    /// A certified parent certifies every descendant: their center offsets
    /// are at most the difference of the two Lipschitz bounds. Thus it
    /// suffices to count leaf centers with distance <= chord - leaf_bound.
    /// Return None for grazing numerical ties or a non-monotone small cap.
    fn leaf_fraction(&self, cell: FrostCell, center: DVec3, chord: f64) -> Option<f64> {
        let span = 2.0 / f64::from(self.face_resolution);
        if chord < 4.0 * span || chord > 0.25 {
            return None;
        }
        let side = 1_u32 << COVERAGE_DEPTH;
        let step = span / f64::from(side);
        let half = 0.5 * f64::from(side - 1);
        let limit = (chord - 0.5 * 2.0_f64.sqrt() * step).powi(2);
        // In chart coordinates raw p=(u,v,1), unit direction p/|p|.
        // On this small front-facing cap the distance test is equivalent
        // to |p cross c|² - sin²(theta)*|p|² <= 0. The cross form avoids
        // catastrophic cancellation for centimeter-scale footprints.
        let c = match cell.face {
            FrostFace::PosX => DVec3::new(-center.z, center.y, center.x),
            FrostFace::NegX => DVec3::new(center.z, center.y, -center.x),
            FrostFace::PosY => DVec3::new(center.x, -center.z, center.y),
            FrostFace::NegY => DVec3::new(center.x, center.z, -center.y),
            FrostFace::PosZ => center,
            FrostFace::NegZ => DVec3::new(-center.x, center.y, -center.z),
        };
        let p = DVec3::new(
            self.grid_uv(f64::from(cell.x) + 0.5),
            self.grid_uv(f64::from(cell.y) + 0.5),
            1.0,
        );
        if p.dot(c) <= span {
            return None;
        }
        let k = limit - 0.25 * (limit + (1.0 - c.length_squared())).powi(2);
        let cross = p.cross(c);
        let dx = DVec3::X.cross(c);
        let dy = DVec3::Y.cross(c);
        let base = cross.length_squared() - k * p.length_squared();
        let mut x = 2.0 * step * (cross.dot(dx) - k * p.x);
        let mut y = 2.0 * step * (cross.dot(dy) - k * p.y);
        let mut xx = step * step * (dx.length_squared() - k);
        let mut yy = step * step * (dy.length_squared() - k);
        let mut xy = 2.0 * step * step * dx.dot(dy);
        if x.abs() < y.abs() {
            std::mem::swap(&mut x, &mut y);
            std::mem::swap(&mut xx, &mut yy);
        }
        if x < 0.0 {
            x = -x;
            xy = -xy;
        }
        // Require a strictly increasing quadratic on every row. The
        // two bordering samples suffice to certify the entire split.
        // Leave generous slack for floating point normalization, cross
        // products and the recursive implementation's distance tests.
        let guard = 512.0 * f64::EPSILON * chord;
        let variation = half * (x.abs() + y.abs() + half * (xx.abs() + xy.abs() + yy.abs()));
        if base + variation < -guard {
            return Some(1.0);
        }
        if base - variation > guard {
            return Some(0.0);
        }
        if x <= half * (2.0 * xx.abs() + xy.abs()) + guard {
            return None;
        }
        let mut count = 0;
        let mut cut = 0;
        for row in 0..side {
            let v = f64::from(row) - half;
            let a = base + v * (y + v * yy);
            let b = x + v * xy;
            let eval = |i: u32| {
                let u = f64::from(i) - half;
                a + u * (b + u * xx)
            };
            let mut inside = if cut > 0 {
                eval(cut - 1)
            } else {
                f64::NEG_INFINITY
            };
            let mut outside = if cut < side { eval(cut) } else { f64::INFINITY };
            while inside > 0.0 {
                cut -= 1;
                outside = inside;
                inside = if cut > 0 {
                    eval(cut - 1)
                } else {
                    f64::NEG_INFINITY
                };
            }
            while outside <= 0.0 {
                cut += 1;
                inside = outside;
                outside = if cut < side { eval(cut) } else { f64::INFINITY };
            }
            if inside >= -guard || outside <= guard {
                return None;
            }
            count += cut;
        }
        Some(f64::from(count) / f64::from(side * side))
    }

    fn coverage_steps(&self, cell: FrostCell, center: DVec3, chord: f64) -> u8 {
        let f = self.leaf_fraction(cell, center, chord).unwrap_or_else(|| {
            self.cap_fraction(
                cell.face,
                f64::from(cell.x),
                f64::from(cell.y),
                1.0,
                center,
                chord,
                0,
            )
        });
        self.steps_from_fraction(cell, f)
    }
    fn steps_from_fraction(&self, cell: FrostCell, f: f64) -> u8 {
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
        let area = self.cell_area_m2(cell).unwrap();
        ((lower / area * f64::from(FULL_FROST))
            .floor()
            .clamp(0.0, f64::from(FULL_FROST))) as u8
    }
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

    fn ensure_idle(&self) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("finish or cancel the pending frost disc first".into());
        }
        Ok(())
    }

    /// Begin one host operation. No credit, new state or witness is visible
    /// until advance_budgeted_disc returns Some. Queue subsequent commands
    /// (including replica merges) behind it. Geometry/work errors may also be
    /// reported by advance, before any edit. Saves see the last committed state.
    pub fn begin_budgeted_disc_with_before(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
    ) -> Result<(), String> {
        self.ensure_idle()?;
        self.pending = Some(Box::new(DiscWork::new(self, center, radius_m, budget_m2)?));
        Ok(())
    }

    /// Advance at most max_work deterministic work units. One unit never
    /// includes a cap-sized sort, scan, tile commit or receipt build. A host
    /// may stop between calls according to its own frame/worker time budget.
    pub fn advance_budgeted_disc(
        &mut self,
        max_work: usize,
    ) -> Result<Option<(ThawDelta, BeforeTiles)>, String> {
        if max_work == 0 {
            return Err("frost work limit must be positive".into());
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|job| matches!(job.phase, Phase::Cancel))
        {
            return Err("finish cancelling the pending frost disc first".into());
        }
        let mut job = self.pending.take().ok_or("no pending frost disc")?;
        if job.advance(self, max_work)? {
            return Ok(Some((job.delta, job.before)));
        }
        self.pending = Some(job);
        Ok(None)
    }

    /// Discard a suspended operation without a receipt. Once cancellation
    /// starts, keep calling this until Ok(true); the same read barrier stays
    /// active even while the old tiles are being restored. A cancellation
    /// unit restores one tile or releases one queued allocation.
    pub fn cancel_budgeted_disc(&mut self, max_work: usize) -> Result<bool, String> {
        if max_work == 0 {
            return Err("frost work limit must be positive".into());
        }
        let job = self.pending.as_mut().ok_or("no pending frost disc")?;
        job.phase = Phase::Cancel;
        for _ in 0..max_work {
            if let Some((key, old)) = job.before.tiles.pop_last() {
                if let Some(old) = old {
                    self.tiles.insert(key, old);
                } else {
                    self.tiles.remove(&key);
                    job.inserted -= 1;
                }
            } else if job.open.pop().is_none()
                && job.bands.pop().is_none()
                && job.pending.pop_back().is_none()
                && job.delta.changed_tiles.pop().is_none()
            {
                self.pending = None;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Synchronous replay/worker adapter. Partial budgets consume nearest
    /// available cells first. Equal distances use FrostCell order. Only
    /// the conservative scalar difference is paid, including at cube seams.
    pub fn apply_budgeted_disc(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
    ) -> Result<ThawDelta, String> {
        self.ensure_idle()?;
        let mut job = DiscWork::new(self, center, radius_m, budget_m2)?;
        job.replay = true;
        while !job.advance(self, usize::MAX)? {}
        Ok(job.delta)
    }

    /// Synchronous compatibility path. Use begin/advance on the frame thread.
    pub fn apply_budgeted_disc_with_before(
        &mut self,
        center: DVec3,
        radius_m: f64,
        budget_m2: f64,
    ) -> Result<(ThawDelta, BeforeTiles), String> {
        self.ensure_idle()?;
        let mut job = DiscWork::new(self, center, radius_m, budget_m2)?;
        while !job.advance(self, usize::MAX)? {}
        Ok((job.delta, job.before))
    }

    pub fn thawed_area_m2(&self) -> f64 {
        let edge = self.tile_edge();
        // Preserve the serialized world's historical reconstruction order,
        // even while an unfinished brush temporarily owns journaled tiles.
        let mut area = 0.0;
        for (key, state) in self.committed_tiles() {
            let FrostTileState::Mixed(values) = state else {
                area += self.square_area_m2(key.x * edge, key.y * edge, edge);
                continue;
            };
            // Share exact corner angles when fewer than four evaluations
            // per non-frozen cell are needed for the entire tile.
            let dense = edge == TILE_EDGE
                && 4 * values.iter().filter(|&&f| f != FULL_FROST).count()
                    > ((TILE_EDGE + 1) * (TILE_EDGE + 1)) as usize;
            let grid = dense.then(|| self.tile_areas(*key));
            for (i, &f) in values.iter().enumerate() {
                if f != FULL_FROST {
                    let cell_area = grid.as_ref().map_or_else(
                        || {
                            self.square_area_m2(
                                key.x * edge + i as u32 % edge,
                                key.y * edge + i as u32 / edge,
                                1,
                            )
                        },
                        |areas| areas[i],
                    );
                    area += cell_area * f64::from(FULL_FROST - f) / f64::from(FULL_FROST);
                }
            }
        }
        area
    }
    pub fn snapshot(&self) -> FrostSnapshot {
        FrostSnapshot {
            version: self.wire_version(),
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            tiles: self
                .committed_tiles()
                .map(|(&key, state)| FrostTileSnapshot {
                    key,
                    state: state.clone(),
                })
                .collect(),
        }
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
            if let FrostTileState::Mixed(v) = &t.state
                && (v.len() != (edge * edge) as usize
                    || v.iter().all(|&f| f == 0)
                    || v.iter().all(|&f| f == FULL_FROST))
            {
                return Err("invalid noncanonical mixed tile".into());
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
        result.tiles = snapshot
            .tiles
            .into_iter()
            .map(|t| (t.key, t.state))
            .collect();
        Ok(result)
    }
    /// Monotonic replica merge of already-authoritative tile states. Reject a
    /// foreign world shape or malformed batch before mutation; repeated or
    /// out-of-order state cannot refreeze a cell. Deliberately no payout.
    pub fn merge_delta(&mut self, delta: &ThawDelta) -> Result<(), String> {
        self.ensure_idle()?;
        if delta.version != self.wire_version()
            || delta.radius_m.to_bits() != self.radius_m.to_bits()
            || delta.face_resolution != self.face_resolution
        {
            return Err("foreign frost delta".into());
        }
        self.validate_tiles(&delta.changed_tiles)?;
        for t in &delta.changed_tiles {
            use FrostTileState::*;
            match (self.tiles.get_mut(&t.key), &t.state) {
                (Some(Clear), _) => {}
                (Some(old), Clear) => {
                    *old = Clear;
                }
                (Some(Mixed(old)), Mixed(next)) => {
                    for (a, b) in old.iter_mut().zip(next) {
                        *a = (*a).min(*b);
                    }
                }
                (None, next) => {
                    self.tiles.insert(t.key, next.clone());
                }
            }
            if matches!(self.tiles.get(&t.key),Some(Mixed(v)) if v.iter().all(|&f|f==0)) {
                self.tiles.insert(t.key, Clear);
            }
        }
        Ok(())
    }
}

// The quadtree emits the original collect_tiles order, including row-major
// blocks for fully covered subtrees. Keeping the cursor makes preflight
// interruptible even for a rejected planetary brush.
#[derive(Debug)]
struct Quad {
    face: FrostFace,
    x: u32,
    y: u32,
    size: u32,
}

#[derive(Debug, Default)]
struct TileSearch {
    stack: Vec<Quad>,
    block: Option<(Quad, u32)>,
    count: usize,
}

impl TileSearch {
    fn restart(&mut self, size: u32) {
        debug_assert!(self.finished());
        self.count = 0;
        for face in FrostFace::ALL.into_iter().rev() {
            self.stack.push(Quad {
                face,
                x: 0,
                y: 0,
                size,
            });
        }
    }
    fn finished(&self) -> bool {
        self.stack.is_empty() && self.block.is_none()
    }
    fn step(
        &mut self,
        s: &FrostSurface,
        center: DVec3,
        chord: f64,
        max_tiles: usize,
    ) -> Result<Option<(FrostTileKey, bool)>, String> {
        let edge = s.tile_edge();
        if let Some((q, i)) = &mut self.block {
            let width = q.size / edge;
            let key = FrostTileKey {
                face: q.face,
                x: q.x / edge + *i % width,
                y: q.y / edge + *i / width,
            };
            *i += 1;
            if *i == width * width {
                self.block = None;
            }
            return Ok(Some((key, true)));
        }
        let Some(q) = self.stack.pop() else {
            return Ok(None);
        };
        let h = q.size / 2;
        let mid = q.face.direction(
            s.grid_uv(f64::from(q.x) + f64::from(q.size) * 0.5),
            s.grid_uv(f64::from(q.y) + f64::from(q.size) * 0.5),
        );
        let d = mid.distance(center);
        let bound = 2.0_f64.sqrt() * f64::from(q.size) / f64::from(s.face_resolution);
        if d > chord + bound + 1e-14 {
            return Ok(None);
        }
        let full = d + bound <= chord + 1e-14 || chord >= 2.0;
        if full || q.size == edge {
            self.count += (q.size / edge) as usize * (q.size / edge) as usize;
            if self.count > max_tiles {
                return Err("budgeted frost brush exceeds sparse tile work cap".into());
            }
            if q.size == edge {
                return Ok(Some((
                    FrostTileKey {
                        face: q.face,
                        x: q.x / edge,
                        y: q.y / edge,
                    },
                    full,
                )));
            }
            self.block = Some((q, 0));
        } else {
            for (dx, dy) in [(h, h), (0, h), (h, 0), (0, 0)] {
                self.stack.push(Quad {
                    face: q.face,
                    x: q.x + dx,
                    y: q.y + dy,
                    size: h,
                });
            }
        }
        Ok(None)
    }
}

// Squared chord bins keep a roughly constant number of samples per bin,
// including near the edge of a large cap. Bins control work, never coverage.
#[derive(Debug)]
struct Band {
    tiles: Vec<(FrostTileKey, bool)>,
    upper_m2: f64,
    min_quantum: f64,
}

#[derive(Debug)]
struct Candidate {
    distance_sq: f64,
    area: f64,
    slot: u32,
    index: u8,
    from: u8,
    boundary: bool,
}

impl Candidate {
    fn cell(&self, open: &[OpenTile], edge: u32) -> FrostCell {
        let key = open[self.slot as usize].key;
        let i = u32::from(self.index);
        FrostCell {
            face: key.face,
            x: key.x * edge + i % edge,
            y: key.y * edge + i / edge,
        }
    }
}

#[derive(Debug)]
struct OpenTile {
    key: FrostTileKey,
    values: Vec<u8>,
    outstanding: u32,
    dirty: bool,
    // Remaining nonzero cells and exact price of reaching a Clear marker.
    to_clear: Option<(u32, f64)>,
}

#[derive(Debug)]
struct Scan {
    slot: usize,
    full: bool,
    cursor: u32,
}

#[derive(Debug)]
enum Phase {
    Preflight,
    Search,
    Prefix,
    Apply,
    Drain,
    Receipt,
    Cancel,
    Done,
}

// One queued command, never serialized. Preflight can fail without edits.
// Search either streams a fully funded cap or schedules a partial one.
// After the optional affordable prefix, Apply expands only the active rim.
// Drain seals partially paid tiles, then Receipt walks the journal in key
// order. Removing the journal makes the entire result visible at once.
#[derive(Debug)]
struct DiscWork {
    center: DVec3,
    chord: f64,
    budget: f64,
    whole: bool,
    phase: Phase,
    search: TileSearch,
    bands: Vec<Band>,
    next_band: usize,
    // Sliding window of cell bins. A tile is expanded only when the
    // preceding bins have been consumed, so only the rim lives here.
    pending: VecDeque<Vec<Candidate>>,
    first_bin: u32,
    batch: Vec<Candidate>,
    open: Vec<OpenTile>,
    free: Vec<usize>,
    scan: Option<Scan>,
    live_count: usize,
    prefix: usize,
    prefix_m2: f64,
    interior_sq: f64,
    min_quantum: f64,
    exhausted: bool,
    delta: ThawDelta,
    before: BeforeTiles,
    inserted: usize,
    replay: bool,
}

impl DiscWork {
    fn new(s: &FrostSurface, center: DVec3, radius_m: f64, budget: f64) -> Result<Self, String> {
        let center = unit(center).ok_or("invalid brush direction")?;
        if !radius_m.is_finite() || radius_m < 0.0 {
            return Err("invalid brush radius".into());
        }
        if !budget.is_finite() || budget < 0.0 {
            return Err("invalid area budget".into());
        }
        let chord = 2.0 * ((radius_m / s.radius_m).min(std::f64::consts::PI) * 0.5).sin();
        let whole = budget >= std::f64::consts::PI * s.radius_m * s.radius_m * chord * chord;
        let skip = radius_m == 0.0 || budget == 0.0 || s.exhausted == Some((center, chord));
        let mut search = TileSearch::default();
        if !skip {
            search.restart(s.face_resolution);
        }
        Ok(Self {
            center,
            chord,
            budget,
            whole,
            phase: if skip { Phase::Done } else { Phase::Preflight },
            search,
            bands: Vec::new(),
            next_band: 0,
            pending: VecDeque::new(),
            first_bin: 0,
            batch: Vec::new(),
            open: Vec::new(),
            free: Vec::new(),
            scan: None,
            live_count: 0,
            prefix: 0,
            prefix_m2: 0.0,
            interior_sq: 0.0,
            min_quantum: f64::INFINITY,
            exhausted: !skip,
            delta: ThawDelta {
                version: s.wire_version(),
                radius_m: s.radius_m,
                face_resolution: s.face_resolution,
                newly_thawed_m2: 0.0,
                changed_cells: 0,
                changed_tiles: Vec::new(),
            },
            before: BeforeTiles::new(s.face_resolution),
            inserted: 0,
            replay: false,
        })
    }

    fn bin_scale(&self) -> f64 {
        let n = f64::from(self.delta.face_resolution);
        n * n / Self::BIN_WIDTH_SQ
    }
    const BIN_WIDTH_SQ: f64 = 256.;

    fn bounds(&self, s: &FrostSurface, key: FrostTileKey) -> (f64, f64) {
        let edge = s.tile_edge();
        let half = f64::from(edge) * 0.5;
        let mid = key.face.direction(
            s.grid_uv(f64::from(key.x * edge) + half),
            s.grid_uv(f64::from(key.y * edge) + half),
        );
        let d = mid.distance(self.center);
        // Normalization has derivative norm 1/|p|. Bound it over this
        // entire square, especially near cube corners (|p| close to sqrt(3)).
        let h = f64::from(edge) / f64::from(s.face_resolution);
        let min_axis = |i: u32| (s.grid_uv(f64::from(i * edge) + half).abs() - h).max(0.0);
        let u = min_axis(key.x);
        let v = min_axis(key.y);
        let bound = 2.0_f64.sqrt() * h / (1.0 + u * u + v * v).sqrt() + 1e-14;
        ((d - bound).max(0.0), d + bound)
    }

    fn schedule(&mut self, s: &FrostSurface, key: FrostTileKey, full: bool) {
        let original = s.tiles.get(&key);
        if matches!(original, Some(FrostTileState::Clear)) {
            return;
        }
        let edge = s.tile_edge();
        self.live_count += (edge * edge) as usize;
        let (near, _) = self.bounds(s, key);
        // A radial band is one chart-cell width. The cap size has already
        // passed the sparse preflight, so this vector grows only with radius.
        let index = (near * f64::from(s.face_resolution) * 0.5) as usize;
        if self.bands.len() <= index {
            self.bands.resize_with(index + 1, || Band {
                tiles: Vec::new(),
                upper_m2: 0.0,
                min_quantum: f64::INFINITY,
            });
        }
        let band = &mut self.bands[index];
        band.tiles.push((key, full));
        // Extremal Jacobians bound the area of each cell on this tile.
        // Include roundoff in the four-atan2 solid angle differences.
        let axis = |i: u32| {
            let a = s.grid_uv(f64::from(i * edge)).abs();
            let b = s.grid_uv(f64::from((i + 1) * edge)).abs();
            (a.min(b), a.max(b))
        };
        let (u0, u1) = axis(key.x);
        let (v0, v1) = axis(key.y);
        let span = 2.0 / f64::from(s.face_resolution);
        let r2 = s.radius_m * s.radius_m;
        let cell_area = |u: f64, v: f64| {
            let n = 1.0 + u * u + v * v;
            span * span / (n * n.sqrt()) * r2
        };
        let guard = 32.0 * f64::EPSILON * r2;
        let mut quantum = (cell_area(u1, v1) - guard).max(0.0) / f64::from(FULL_FROST);
        let live = match original {
            Some(FrostTileState::Mixed(v)) => {
                // A last remaining step may settle the entire tile against
                // its marker. That difference can be a little cheaper than
                // one cell quantum, so never prune it by the scalar bound.
                if v.contains(&1) {
                    quantum = 0.0;
                }
                f64::from(v.iter().map(|&x| u32::from(x)).sum::<u32>()) / f64::from(FULL_FROST)
            }
            _ => f64::from(edge * edge),
        };
        self.min_quantum = self.min_quantum.min(quantum);
        band.min_quantum = band.min_quantum.min(quantum);
        // The last scalar may also close a mixed tile; allow for roundoff
        // in every old cell and the marker, even for one remaining step.
        band.upper_m2 += cell_area(u0, v0) * live + guard * f64::from(edge * edge + 1);
    }

    // Only caps formerly rejected by the 4M-cell limit can aggregate partial
    // budgets. Replayable partial commands keep the historical per-cell
    // prices and exact sum. A band includes every tile whose *nearest
    // possible* cell lies there. Until their upper costs exceed the budget
    // all nearer cells fit, including those from overlapping tiles.
    fn extend_prefix(&mut self) {
        if let Some(band) = self.bands.get(self.prefix) {
            self.prefix_m2 += band.upper_m2;
            // Leave room for accumulating up to 400,000 * 256 positive
            // terms (worst first-order relative roundoff about 1.14e-8).
            if self.prefix_m2 < self.budget * (1.0 - 1e-7) {
                self.prefix += 1;
                return;
            }
            self.interior_sq = f64::from(Self::band_bin(self.prefix)) / self.bin_scale();
        } else {
            self.interior_sq = f64::INFINITY;
        }
        self.phase = Phase::Apply;
    }

    fn band_bin(index: usize) -> u32 {
        // bin((2*index / resolution)^2), rounded down.
        (4.0 * (index as f64).powi(2) / Self::BIN_WIDTH_SQ) as u32
    }

    fn record_tile(&mut self, s: &mut FrostSurface, key: FrostTileKey, state: FrostTileState) {
        if self.replay {
            // Synchronous no-witness replay never suspends or exposes edits.
            self.delta.changed_tiles.push(FrostTileSnapshot {
                key,
                state: state.clone(),
            });
            s.tiles.insert(key, state);
            return;
        }
        let old = s.tiles.insert(key, state);
        self.inserted += usize::from(old.is_none());
        let prior = self.before.tiles.insert(key, old);
        debug_assert!(prior.is_none());
    }

    fn start_tile(&mut self, s: &mut FrostSurface, key: FrostTileKey, full: bool) {
        let edge = s.tile_edge();
        let original = s.tiles.get(&key);
        let marker = || s.square_area_m2(key.x * edge, key.y * edge, edge);
        // Reaching Clear changes the canonical area representation. The
        // four-atan2 differences for 256 cells need not telescope bitwise
        // across an exponent boundary. Charge exactly marker minus prior
        // thaw on broad partial caps, even if the last cell is in the rim.
        // Old supported operations retain their original per-cell rounding.
        let to_clear = (self.live_count > MAX_FINE_SCAN_CELLS).then(|| {
            if let Some(FrostTileState::Mixed(v)) = original {
                let areas = s.tile_areas(key);
                let mut thawed = 0.;
                let mut live = 0;
                for (&from, area) in v.iter().zip(areas) {
                    live += u32::from(from > 0);
                    thawed += area * f64::from(FULL_FROST - from) / f64::from(FULL_FROST);
                }
                (live, marker() - thawed)
            } else {
                (edge * edge, marker())
            }
        });
        let interior =
            full && self.interior_sq > 0.0 && self.bounds(s, key).1.powi(2) < self.interior_sq;
        if full && ((self.whole && original.is_none()) || interior) {
            let (cells, area) = to_clear.unwrap_or_else(|| (edge * edge, marker()));
            if self.delta.newly_thawed_m2 + area <= self.budget {
                self.delta.newly_thawed_m2 += area;
                self.delta.changed_cells += u64::from(cells);
                self.record_tile(s, key, FrostTileState::Clear);
                return;
            }
        }
        let values = match original {
            None => vec![FULL_FROST; (edge * edge) as usize],
            Some(FrostTileState::Mixed(v)) => v.clone(),
            Some(FrostTileState::Clear) => unreachable!(),
        };
        let open = OpenTile {
            key,
            values,
            outstanding: 0,
            dirty: false,
            to_clear,
        };
        let slot = if let Some(slot) = self.free.pop() {
            self.open[slot] = open;
            slot
        } else {
            self.open.push(open);
            self.open.len() - 1
        };
        self.scan = Some(Scan {
            slot,
            full,
            cursor: 0,
        });
    }

    fn seal(&mut self, s: &mut FrostSurface, slot: usize) {
        let tile = &mut self.open[slot];
        self.free.push(slot);
        if !tile.dirty {
            return;
        }
        let state = if tile.values.iter().all(|&x| x == 0) {
            FrostTileState::Clear
        } else {
            FrostTileState::Mixed(std::mem::take(&mut tile.values))
        };
        tile.dirty = false;
        let key = tile.key;
        self.record_tile(s, key, state);
    }

    fn pay(&mut self, slot: usize, index: usize, area: f64, available: u8) {
        let tile = &mut self.open[slot];
        let from = tile.values[index];
        let cost = |steps: u8| {
            if let Some((1, left)) = tile.to_clear
                && steps == from
            {
                left
            } else {
                area * f64::from(steps) / f64::from(FULL_FROST)
            }
        };
        let total = self.delta.newly_thawed_m2;
        let mut n = available;
        if total + cost(n) > self.budget {
            n = (((self.budget - total).max(0.0) / area * f64::from(FULL_FROST))
                .floor()
                .clamp(0.0, f64::from(available))) as u8;
            while n > 0 && total + cost(n) > self.budget {
                n -= 1;
            }
            while n < available && total + cost(n + 1) <= self.budget {
                n += 1;
            }
        }
        if n < available {
            self.exhausted = false;
        }
        if n > 0 {
            let amount = cost(n);
            if let Some((live, left)) = &mut tile.to_clear {
                *live -= u32::from(n == from);
                *left -= amount;
            }
            self.delta.newly_thawed_m2 += amount;
            self.delta.changed_cells += 1;
            tile.dirty = true;
            tile.values[index] -= n;
        }
    }

    fn scan_tile(&mut self, s: &mut FrostSurface) {
        let mut scan = self.scan.take().unwrap();
        let slot = scan.slot;
        let key = self.open[slot].key;
        let edge = s.tile_edge();
        let len = edge * edge;
        let areas = (scan.full && edge == TILE_EDGE).then(|| s.tile_areas(key));
        let span = 2.0 / f64::from(s.face_resolution);
        let bound = 2.0_f64.sqrt() * 0.5 * span;
        let x0 = key.x * edge;
        let y0 = key.y * edge;
        let log_edge = edge.trailing_zeros();
        let scale = self.bin_scale();
        // Visit at most one tile or one fractional coverage query in this
        // unit. Partial budgets queue the query with the candidate below.
        while scan.cursor < len {
            let i = scan.cursor;
            scan.cursor += 1;
            let from = self.open[slot].values[i as usize];
            if from == 0 {
                continue;
            }
            let cell = FrostCell {
                face: key.face,
                x: x0 + (i & (edge - 1)),
                y: y0 + (i >> log_edge),
            };
            let distance_sq = if self.whole && scan.full {
                0.0
            } else {
                // Both chart and tile edges are powers of two. Keep the
                // exact cell_direction values without a division per axis.
                let u = (f64::from(cell.x) + 0.5) * span - 1.0;
                let v = (f64::from(cell.y) + 0.5) * span - 1.0;
                cell.face.direction(u, v).distance_squared(self.center)
            };
            let boundary = if scan.full {
                false
            } else {
                let d = distance_sq.sqrt();
                if d > self.chord + bound {
                    continue;
                }
                d + bound > self.chord
            };
            let area = || {
                areas
                    .as_ref()
                    .map_or_else(|| s.square_area_m2(cell.x, cell.y, 1), |a| a[i as usize])
            };
            if self.whole || distance_sq < self.interior_sq {
                let available = if boundary {
                    from.saturating_sub(
                        FULL_FROST - s.coverage_steps(cell, self.center, self.chord),
                    )
                } else {
                    from
                };
                if available > 0 {
                    self.pay(slot, i as usize, area(), available);
                }
                if boundary {
                    break;
                }
            } else {
                // A tile can straddle the last affordable ring. Resolve its
                // expensive fractional coverage only when the ordered scan
                // reaches the cell, never just to queue a speculative sample.
                let offset = ((distance_sq * scale) as u32 - self.first_bin) as usize;
                if offset >= self.pending.len() {
                    self.pending.resize_with(offset + 1, Vec::new);
                }
                self.pending[offset].push(Candidate {
                    distance_sq,
                    area: area(),
                    slot: slot as u32,
                    index: i as u8,
                    from,
                    boundary,
                });
                self.open[slot].outstanding += 1;
            }
        }
        if scan.cursor < len {
            self.scan = Some(scan);
        } else if self.open[slot].outstanding == 0 {
            self.seal(s, slot);
        }
    }

    // A replayable, fully affordable bin still needs its historical order
    // unless all permutations sum exactly. Total and upper share a binary
    // exponent. If (upper + x) - upper == x, x is an integer multiple of
    // the spacing at upper (the subtraction is exact by Sterbenz's lemma).
    // All intermediate sums then lie on that same grid and fit in f64.
    fn exact_bin(total: f64, upper: f64, batch: &[Candidate]) -> bool {
        total.to_bits() >> 52 == upper.to_bits() >> 52
            && batch.iter().all(|c| {
                if c.boundary {
                    return false;
                }
                let cost = c.area * f64::from(c.from) / f64::from(FULL_FROST);
                (upper + cost) - upper == cost
            })
    }

    fn apply_step(&mut self, s: &mut FrostSurface) {
        if self.scan.is_some() {
            self.scan_tile(s);
            return;
        }
        if self.delta.newly_thawed_m2 >= self.budget
            || self.delta.newly_thawed_m2 + self.min_quantum > self.budget
        {
            self.exhausted = false;
            self.phase = Phase::Drain;
            return;
        }
        if !self.batch.is_empty() {
            for _ in 0..128 {
                let Some(c) = self.batch.pop() else {
                    break;
                };
                let slot = c.slot as usize;
                let available = if c.boundary {
                    let cell = c.cell(&self.open, s.tile_edge());
                    c.from.saturating_sub(
                        FULL_FROST - s.coverage_steps(cell, self.center, self.chord),
                    )
                } else {
                    c.from
                };
                if available > 0 {
                    self.pay(slot, c.index as usize, c.area, available);
                }
                self.open[slot].outstanding -= 1;
                if self.open[slot].outstanding == 0 {
                    self.seal(s, slot);
                }
                if c.boundary || self.delta.newly_thawed_m2 + self.min_quantum > self.budget {
                    break;
                }
            }
            return;
        }
        // No unseen tile can contain a cell in a lower bin. Equal indices
        // must be expanded before sorting, including ties on adjacent faces.
        let lower = Self::band_bin(self.next_band);
        if let Some(band) = self.bands.get_mut(self.next_band)
            && (self.pending.is_empty() || lower <= self.first_bin)
        {
            if band.tiles.is_empty() {
                self.next_band += 1;
                return;
            }
            // The globally cheapest quantum may be in an already paid
            // band. Do not expand farther, unaffordable rings for a residual.
            if self.delta.newly_thawed_m2 + band.min_quantum > self.budget {
                self.exhausted = false;
                self.next_band += 1;
                return;
            }
            if self.pending.is_empty() {
                self.first_bin = lower;
            }
            let (key, full) = band.tiles.pop().unwrap();
            self.start_tile(s, key, full);
        } else if let Some(mut batch) = self.pending.pop_front() {
            self.first_bin += 1;
            let edge = s.tile_edge();
            // A chart-cell square bounds each price, with headroom for
            // closing a mixed tile and f64 additions. Never skip sorting
            // at the budget boundary or when a replay could round differently.
            let span = 2.0 * s.radius_m / f64::from(s.face_resolution);
            let ceiling = 2.0 * span * span * batch.len() as f64;
            let total = self.delta.newly_thawed_m2;
            let upper = total + ceiling;
            if upper >= self.budget
                || (self.live_count <= MAX_FINE_SCAN_CELLS
                    && !Self::exact_bin(total, upper, &batch))
            {
                batch.sort_unstable_by(|a, b| {
                    b.distance_sq
                        .to_bits()
                        .cmp(&a.distance_sq.to_bits())
                        .then_with(|| b.cell(&self.open, edge).cmp(&a.cell(&self.open, edge)))
                });
            }
            self.batch = batch;
        } else {
            self.phase = Phase::Drain;
        }
    }

    fn advance(&mut self, s: &mut FrostSurface, work: usize) -> Result<bool, String> {
        for _ in 0..work {
            match self.phase {
                Phase::Preflight => {
                    // Count whole subtrees without expanding their keys.
                    // Even rejection has only a logarithmic stack to drop.
                    if self.search.finished() {
                        self.search.restart(s.face_resolution);
                        self.phase = Phase::Search;
                    } else {
                        self.search
                            .step(s, self.center, self.chord, MAX_FINE_BRUSH_TILES)?;
                        self.search.block = None;
                    }
                }
                Phase::Search => {
                    if self.scan.is_some() {
                        self.scan_tile(s);
                    } else if self.search.finished() {
                        self.phase = if self.whole {
                            Phase::Drain
                        } else if self.bands.is_empty() {
                            Phase::Done
                        } else if self.live_count > MAX_FINE_SCAN_CELLS {
                            Phase::Prefix
                        } else {
                            Phase::Apply
                        };
                    } else if let Some((key, full)) = self
                        .search
                        .step(s, self.center, self.chord, usize::MAX)
                        .expect("preflight validated the tile count")
                    {
                        if self.whole {
                            if !matches!(s.tiles.get(&key), Some(FrostTileState::Clear)) {
                                self.start_tile(s, key, full);
                            }
                        } else {
                            self.schedule(s, key, full);
                        }
                    }
                }
                Phase::Prefix => self.extend_prefix(),
                Phase::Apply => self.apply_step(s),
                Phase::Drain => {
                    // Only the active rim can be unfinished after budget
                    // exhaustion. Release untouched work in bounded batches.
                    if let Some(i) = self.open.len().checked_sub(1) {
                        if self.open[i].dirty {
                            self.seal(s, i);
                        }
                        self.open.pop();
                    } else if self.bands.pop().is_none() && self.pending.pop_front().is_none() {
                        if self.replay {
                            self.delta.changed_tiles.sort_unstable_by_key(|t| t.key);
                            self.phase = Phase::Done;
                            continue;
                        }
                        self.delta.changed_tiles.reserve_exact(self.before.len());
                        self.phase = Phase::Receipt;
                    }
                }
                Phase::Receipt => {
                    use std::ops::Bound::{Excluded, Unbounded};
                    let lower = self
                        .delta
                        .changed_tiles
                        .last()
                        .map_or(Unbounded, |t| Excluded(t.key));
                    let mut keys = self.before.tiles.range((lower, Unbounded));
                    for _ in 0..32 {
                        let Some((&key, _)) = keys.next() else {
                            self.phase = Phase::Done;
                            break;
                        };
                        self.delta.changed_tiles.push(FrostTileSnapshot {
                            key,
                            state: s.tiles[&key].clone(),
                        });
                    }
                }
                Phase::Cancel => unreachable!("cancelled discs cannot advance"),
                Phase::Done => {
                    if self.exhausted {
                        s.exhausted = Some((self.center, self.chord));
                    }
                    return Ok(true);
                }
            }
        }
        Ok(false)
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
        let tiles = s
            .collect_tiles(center, chord, MAX_FINE_BRUSH_TILES)
            .unwrap();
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
                        s.steps_from_fraction(
                            c,
                            s.cap_fraction(
                                c.face,
                                f64::from(c.x),
                                f64::from(c.y),
                                1.,
                                center,
                                chord,
                                0,
                            ),
                        )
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
            let state = s.tiles.get_mut(&key).unwrap();
            if matches!(state,FrostTileState::Mixed(v) if v.iter().all(|&f|f==0)) {
                *state = FrostTileState::Clear;
            }
            d.changed_tiles.push(FrostTileSnapshot {
                key,
                state: state.clone(),
            });
        }
        d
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
    fn held_cap_exhaustion_remains_exact_after_monotonic_merge() {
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
        assert!(fast.exhausted.is_some());
        assert!(fast.pending.is_none());
        assert!(fast.clone().exhausted.is_none());
        assert!(
            FrostSurface::from_snapshot(fast.snapshot())
                .unwrap()
                .exhausted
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
        let edge = after.tile_edge();
        let mut count = 0;
        let mut area = 0.0;
        for tile in &delta.changed_tiles {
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
    #[test]
    fn exact_bins_refuse_roundoff_and_exponent_crossings() {
        let cell = |area, available| Candidate {
            distance_sq: 0.0,
            area,
            slot: 0,
            index: 0,
            from: available,
            boundary: false,
        };
        let exact = [cell(0.125, FULL_FROST), cell(0.25, FULL_FROST)];
        assert!(DiscWork::exact_bin(12., 13., &exact));
        let rim = Candidate {
            boundary: true,
            ..cell(0.125, FULL_FROST)
        };
        assert!(!DiscWork::exact_bin(12., 13., &[rim]));
        assert!(!DiscWork::exact_bin(15.875, 16.5, &exact));
        assert!(!DiscWork::exact_bin(12., 13., &[cell(1., 1)]));
        assert!(!DiscWork::exact_bin(
            12.,
            13.,
            &[cell(f64::EPSILON, FULL_FROST)]
        ));
    }

    #[test]
    fn shared_vertex_areas_retain_scalar_bits() {
        for resolution in [TILE_EDGE, 64, 32_768, FINE_FACE_RESOLUTION] {
            let surface = FrostSurface::new(2000.25, resolution).unwrap();
            let n = resolution / TILE_EDGE;
            for x in [0, n / 3, n / 2, n - 1] {
                for y in [0, n / 2, n - 1] {
                    let key = FrostTileKey {
                        face: FrostFace::NegY,
                        x,
                        y,
                    };
                    let grid = surface.tile_areas(key);
                    for i in 0..TILE_EDGE * TILE_EDGE {
                        let amount = surface.square_area_m2(
                            x * TILE_EDGE + i % TILE_EDGE,
                            y * TILE_EDGE + i / TILE_EDGE,
                            1,
                        );
                        assert_eq!(grid[i as usize].to_bits(), amount.to_bits());
                    }
                }
            }
        }
    }

    #[test]
    fn dense_and_sparse_snapshot_areas_keep_legacy_sum_bits() {
        for resolution in [32_768, FINE_FACE_RESOLUTION] {
            let mut s = FrostSurface::new(2000., resolution).unwrap();
            let edge = s.tile_edge();
            let n = resolution / edge;
            let mut expected = 0.0_f64;
            for x in 0..12 {
                let key = FrostTileKey {
                    face: FrostFace::PosX,
                    x,
                    y: n - 1 - x,
                };
                let (u, v) = (key.x * edge, key.y * edge);
                if x % 3 == 0 {
                    s.tiles.insert(key, FrostTileState::Clear);
                    expected += s.square_area_m2(u, v, edge);
                    continue;
                }
                let mut values = vec![FULL_FROST; (edge * edge) as usize];
                let stride = if x % 3 == 1 { 1 } else { 23 };
                for i in (0..edge * edge).step_by(stride) {
                    let f = (i * 17 + x) as u8;
                    values[i as usize] = f;
                    expected += s.square_area_m2(u + i % edge, v + i / edge, 1)
                        * f64::from(FULL_FROST - f)
                        / f64::from(FULL_FROST);
                }
                s.tiles.insert(key, FrostTileState::Mixed(values));
            }
            let restored = FrostSurface::from_snapshot(s.snapshot()).unwrap();
            assert_eq!(restored.thawed_area_m2().to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn scan_lines_match_depth_eight_at_corners_seams_and_tangencies() {
        let s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let n = f64::from(s.face_resolution);
        let mut checked = 0;
        for face in FrostFace::ALL {
            for (u, v) in [
                (0., 0.),
                (1., 0.),
                (-1., 1.),
                (0.39, -0.83),
                (-0.997, 0.983),
            ] {
                let cell = s.cell_at(face.direction(u, v)).unwrap();
                let p = s.cell_direction(cell).unwrap();
                let tangent = p.any_orthonormal_vector();
                for arc in [0.00004_f64, 0.00026, 0.0045, 0.01] {
                    let center = unit(arc.cos() * p + arc.sin() * tangent).unwrap();
                    for i in -8..=8 {
                        let chord = center.distance(p) + f64::from(i) / (8. * n);
                        let exact = s.cap_fraction(
                            cell.face,
                            cell.x.into(),
                            cell.y.into(),
                            1.,
                            center,
                            chord,
                            0,
                        );
                        if let Some(f) = s.leaf_fraction(cell, center, chord) {
                            checked += 1;
                            assert_eq!(f.to_bits(), exact.to_bits(), "{cell:?} {arc} {i}");
                        }
                    }
                    // Construct an exact leaf threshold: the interval guard
                    // must defer to the recursive test, including f64 ties.
                    let side = f64::from(1u32 << COVERAGE_DEPTH);
                    let leaf = cell.face.direction(
                        s.grid_uv(f64::from(cell.x) + 0.5 / side),
                        s.grid_uv(f64::from(cell.y) + 0.5 / side),
                    );
                    let chord = center.distance(leaf) + 2.0_f64.sqrt() / n / side;
                    assert!(s.leaf_fraction(cell, center, chord).is_none());
                }
            }
        }
        assert!(checked > 1900);
    }

    #[test]
    fn suspended_mixed_tiles_are_invisible_and_cancel_restores_previous_state() {
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let p = DVec3::ONE;
        let old = s.apply_budgeted_disc(p, 0.07, 0.01).unwrap();
        let prior = s.clone();
        let snap = prior.snapshot();
        for budget in [0.35, 10.0] {
            s.begin_budgeted_disc_with_before(p, 0.6, budget).unwrap();
            assert!(s.advance_budgeted_disc(0).is_err());
            assert!(s.apply_disc(p, 0.1, 1).is_err());
            assert!(s.apply_budgeted_disc(p, 0.1, 0.01).is_err());
            assert!(s.begin_budgeted_disc_with_before(p, 0.1, 0.01).is_err());
            assert!(s.merge_delta(&old).is_err());
            loop {
                assert!(s.advance_budgeted_disc(1).unwrap().is_none());
                let job = s.pending.as_ref().unwrap();
                if job.inserted > 0 && job.before.tiles.values().any(Option::is_some) {
                    break;
                }
            }
            assert_eq!(s.snapshot(), snap);
            assert_eq!(s.clone().snapshot(), snap);
            assert_eq!(s.stored_tiles(), prior.stored_tiles());
            assert_eq!(s.allocated_frost_bytes(), prior.allocated_frost_bytes());
            assert_eq!(
                s.thawed_area_m2().to_bits(),
                prior.thawed_area_m2().to_bits()
            );
            for &key in s.pending.as_ref().unwrap().before.tiles.keys() {
                assert_eq!(s.tile_is_clear(key), prior.tile_is_clear(key));
                for i in 0..TILE_EDGE * TILE_EDGE {
                    let c = FrostCell {
                        face: key.face,
                        x: key.x * TILE_EDGE + i % TILE_EDGE,
                        y: key.y * TILE_EDGE + i / TILE_EDGE,
                    };
                    assert_eq!(s.frost_cell(c), prior.frost_cell(c));
                }
            }
            assert!(s.cancel_budgeted_disc(0).is_err());
            assert!(!s.cancel_budgeted_disc(1).unwrap());
            assert!(s.advance_budgeted_disc(32).is_err());
            while !s.cancel_budgeted_disc(3).unwrap() {
                assert_eq!(s.snapshot(), snap);
                assert_eq!(s.stored_tiles(), prior.stored_tiles());
            }
            assert!(s.cancel_budgeted_disc(1).is_err());
            assert_eq!(s.snapshot(), snap);
            assert!(s.advance_budgeted_disc(1).is_err());
        }
        // A preflight failure must release the writer, including after yields.
        s.begin_budgeted_disc_with_before(p, 2000. * std::f64::consts::PI, 0.1)
            .unwrap();
        assert!(s.advance_budgeted_disc(32).is_err());
        assert_eq!(s.snapshot(), snap);
        s.merge_delta(&old).unwrap();
    }

    #[test]
    fn cancellation_during_receipt_drops_partial_delta_and_can_retry() {
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let p = DVec3::new(-1., 1., 0.);
        let prior = s.apply_budgeted_disc(p, 0.04, 0.01).unwrap();
        let saved = s.snapshot();
        s.begin_budgeted_disc_with_before(p, 1.2, 5.).unwrap();
        loop {
            assert!(s.advance_budgeted_disc(1).unwrap().is_none());
            let job = s.pending.as_ref().unwrap();
            if !job.delta.changed_tiles.is_empty() {
                assert_eq!(job.delta.changed_tiles.len(), 32);
                break;
            }
        }
        assert_eq!(s.snapshot(), saved);
        while !s.cancel_budgeted_disc(1).unwrap() {
            assert_eq!(s.snapshot(), saved);
        }
        s.merge_delta(&prior).unwrap();
        let mut expected = FrostSurface::from_snapshot(saved).unwrap();
        let d = expected.apply_budgeted_disc(p, 1.2, 5.).unwrap();
        let (actual, before) = s.apply_budgeted_disc_with_before(p, 1.2, 5.).unwrap();
        assert_eq!(actual, d);
        assert_eq!(before.len(), d.changed_tiles.len());
        assert_eq!(s.snapshot(), expected.snapshot());
    }

    #[test]
    fn slices_match_eager_partial_and_whole_across_faces() {
        for p in [
            DVec3::Y,
            DVec3::X + DVec3::Z,
            DVec3::ONE,
            DVec3::new(-1., 1., -1.),
        ] {
            let mut reference = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
            let mut s = reference.clone();
            let q = p + DVec3::Z * 0.00004;
            let breath = (0.01 / std::f64::consts::PI).sqrt();
            for (dir, r, budget) in [
                (p, breath, 0.01),
                (p, breath, 0.01),
                (p, 0.44, 0.031),
                (q, 0.44, 0.15),
                (p, 0.44, 0.000000001),
                (p, 0.44, 0.56),
                (q, 0.44, 1.),
            ] {
                let prior = reference.clone();
                let d = if budget < std::f64::consts::PI * r * r {
                    eager_partial_reference(&mut reference, dir, r, budget)
                } else {
                    reference.apply_budgeted_disc(dir, r, budget).unwrap()
                };
                s.begin_budgeted_disc_with_before(dir, r, budget).unwrap();
                let mut n = 0;
                let (actual, before) = loop {
                    let step = [1, 3, 7, 2, 17][n % 5];
                    n += 1;
                    if let Some(done) = s.advance_budgeted_disc(step).unwrap() {
                        break done;
                    }
                };
                assert_eq!(
                    actual.newly_thawed_m2.to_bits(),
                    d.newly_thawed_m2.to_bits()
                );
                assert_eq!(actual, d);
                assert_eq!(reference.snapshot(), s.snapshot());
                verify_before(&prior, &s, &d, &before);
            }
        }
    }

    #[test]
    fn completely_clear_partial_disc_is_remembered_but_not_serialized() {
        let mut s = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        s.apply_disc(DVec3::X, 1.0, 255).unwrap();
        let old = s.snapshot();
        assert_eq!(
            s.apply_budgeted_disc(DVec3::X, 0.1, 0.01)
                .unwrap()
                .changed_cells,
            0
        );
        s.begin_budgeted_disc_with_before(DVec3::X, 0.1, 0.02)
            .unwrap();
        let (empty, before) = s.advance_budgeted_disc(1).unwrap().unwrap();
        assert!(before.is_empty() && empty.changed_tiles.is_empty());
        assert_eq!(s.snapshot(), old);
        assert!(
            FrostSurface::from_snapshot(old)
                .unwrap()
                .exhausted
                .is_none()
        );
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
