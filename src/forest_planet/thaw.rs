//! E243: a sparse scalar frost mask on the reference sphere, not terrain.
//! Missing tiles are entirely frozen; completed tiles cost one marker.
//! Coordinates and area are independent of view/LOD, elevation and render origin.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FROST_VERSION: u16 = 1;
pub const FULL_FROST: u8 = 255;
const TILE_EDGE: u32 = 16;
const MAX_FACE_RESOLUTION: u32 = 8192;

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
#[derive(Clone, Debug)]
pub struct FrostSurface {
    radius_m: f64,
    face_resolution: u32,
    tiles: BTreeMap<FrostTileKey, FrostTileState>,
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
    /// Resolution is power-of-two 1..8192; tiles are 16² except on very small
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
            return Err("face resolution must be a power of two in 1..8192".into());
        }
        Ok(Self {
            radius_m,
            face_resolution,
            tiles: BTreeMap::new(),
        })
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
        self.tiles
            .values()
            .map(|t| match t {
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
        let f = |u: f64, v: f64| (u * v).atan2((1.0 + u * u + v * v).sqrt());
        (f(u1, v1) - f(u0, v1) - f(u1, v0) + f(u0, v0)) * self.radius_m * self.radius_m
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
    pub fn frost_at(&self, direction: DVec3) -> Option<u8> {
        self.frost_cell(self.cell_at(direction)?)
    }
    fn thaw_cell(
        &mut self,
        cell: FrostCell,
        amount: u8,
        delta: &mut ThawDelta,
        changed: &mut BTreeSet<FrostTileKey>,
    ) {
        let from = self.frost_cell(cell).unwrap();
        let to = from.saturating_sub(amount);
        if from == to {
            return;
        }
        let area = self.cell_area_m2(cell).unwrap();
        let (key, i) = self.tile_index(cell);
        let len = (self.tile_edge() * self.tile_edge()) as usize;
        let state = self
            .tiles
            .entry(key)
            .or_insert_with(|| FrostTileState::Mixed(vec![FULL_FROST; len]));
        if let FrostTileState::Mixed(v) = state {
            v[i] = to;
        }
        delta.changed_cells += 1;
        delta.newly_thawed_m2 += area * f64::from(from - to) / f64::from(FULL_FROST);
        changed.insert(key);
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
    ) {
        let middle = face.direction(
            self.grid_uv(f64::from(x) + f64::from(size) * 0.5),
            self.grid_uv(f64::from(y) + f64::from(size) * 0.5),
        );
        let d = middle.distance(center);
        let bound = 2.0_f64.sqrt() * f64::from(size) / f64::from(self.face_resolution);
        if d > chord + bound + 1e-14 {
            return;
        }
        let full = d + bound <= chord + 1e-14 || chord >= 2.0;
        if size == self.tile_edge() {
            out.push((
                FrostTileKey {
                    face,
                    x: x / size,
                    y: y / size,
                },
                full,
            ));
            return;
        }
        // If completely covered, emit tile keys directly without descending
        // to test the same geometric condition for every descendant.
        if full {
            let edge = self.tile_edge();
            for ty in y / edge..(y + size) / edge {
                for tx in x / edge..(x + size) / edge {
                    out.push((FrostTileKey { face, x: tx, y: ty }, true));
                }
            }
        } else {
            let n = size / 2;
            for (dx, dy) in [(0, 0), (n, 0), (0, n), (n, n)] {
                self.collect_tiles(face, x + dx, y + dy, n, center, chord, out);
            }
        }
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
        let center = unit(center).ok_or("invalid brush direction")?;
        if !radius_m.is_finite() || radius_m < 0.0 {
            return Err("invalid brush radius".into());
        }
        let mut delta = ThawDelta {
            version: FROST_VERSION,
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
            self.collect_tiles(
                face,
                0,
                0,
                self.face_resolution,
                center,
                chord,
                &mut candidates,
            );
        }
        let edge = self.tile_edge();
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
                self.tiles.insert(key, FrostTileState::Clear);
                delta.changed_cells += u64::from(edge * edge);
                delta.newly_thawed_m2 += self.square_area_m2(key.x * edge, key.y * edge, edge);
                changed.insert(key);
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
                        self.thaw_cell(cell, amount, &mut delta, &mut changed);
                    }
                }
            }
        }
        if !hit_any {
            self.thaw_cell(
                self.cell_at(center).unwrap(),
                amount,
                &mut delta,
                &mut changed,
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
    pub fn thawed_area_m2(&self) -> f64 {
        let edge = self.tile_edge();
        let mut area = 0.0;
        for (key, state) in &self.tiles {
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
    pub fn snapshot(&self) -> FrostSnapshot {
        FrostSnapshot {
            version: FROST_VERSION,
            radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            tiles: self
                .tiles
                .iter()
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
        if snapshot.version != FROST_VERSION {
            return Err("unsupported frost snapshot version".into());
        }
        let mut result = Self::new(snapshot.radius_m, snapshot.face_resolution)?;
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
        if delta.version != FROST_VERSION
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
