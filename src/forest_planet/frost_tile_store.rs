//! Mutually exclusive authoritative frost storage modes. Legacy keeps its
//! existing sorted leaf map; compact stores only mixed leaves plus exact
//! completely-clear Morton intervals. Neither stores another scalar copy.
use super::clear_runs::{ClearRun, ClearRuns, ClearSquare,MortonShards};
use super::{FrostFace, FrostTileKey, FrostTileSnapshot, FrostTileState, FULL_FROST};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap,ops::Bound,sync::Arc};

/// Storage format version, deliberately separate from the existing scalar
/// V1/V2 FrostSnapshot/ThawDelta versions and outer authenticated profile.
pub const COMPACT_FROST_SNAPSHOT_VERSION: u16 = 1;
/// Explicit version for resolutions whose complete-face run cannot be
/// represented by a 32-bit exclusive Morton endpoint.
pub const WIDE_COMPACT_FROST_SNAPSHOT_VERSION: u16 = 2;

pub const fn compact_frost_snapshot_version(resolution: u32) -> u16 {
    if resolution > super::FINE_FACE_RESOLUTION {
        WIDE_COMPACT_FROST_SNAPSHOT_VERSION
    } else {
        COMPACT_FROST_SNAPSHOT_VERSION
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactFrostSnapshot {
    pub version: u16,
    pub radius_m: f64,
    pub face_resolution: u32,
    pub clear_runs: Vec<ClearRun>,
    /// Canonical existing FrostTileKey order; only nonzero, non-pristine Mixed.
    pub mixed_tiles: Vec<FrostTileSnapshot>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompactFrostLimits {
    pub clear_runs: usize,
    pub mixed_tiles: usize,
    pub mixed_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompactFrostStorage {
    pub clear_runs: usize,
    pub clear_tiles: u64,
    pub mixed_tiles: usize,
    pub mixed_bytes: usize,
}

#[derive(Clone, Debug)]
pub(super) struct CompactTiles {
    clear: ClearRuns,
    mixed: MortonShards<Arc<FrostTileState>>,
    mixed_len: usize,
}

#[derive(Clone, Debug)]
pub(super) enum TileStore {
    Legacy(BTreeMap<FrostTileKey, FrostTileState>),
    Compact(CompactTiles),
}

// A borrowed immutable logical state, not another stored per-tile marker.
static CLEAR: FrostTileState = FrostTileState::Clear;

impl CompactTiles {
    // A validated Morton code is already available during delta merge. A
    // known mixed leaf cannot appear in the disjoint clear index.
    fn is_clear_code(&self, face: FrostFace, code: u64) -> bool {
        self.clear.run_count() != 0 && self.clear.covers_run(ClearRun {
            face, start_morton: code, end_morton_exclusive: code + 1,
        }) == Some(true)
    }
}

impl TileStore {
    pub(super) fn legacy() -> Self {
        Self::Legacy(BTreeMap::new())
    }

    pub(super) fn from_legacy_rows(rows: Vec<FrostTileSnapshot>) -> Self {
        // Caller validates the complete legacy batch first, as before.
        Self::Legacy(rows.into_iter().map(|t| (t.key, t.state)).collect())
    }

    pub(super) fn compact(side: u32, edge: u32) -> Result<Self, &'static str> {
        if edge == 0 || !edge.is_power_of_two() || edge > super::TILE_EDGE {
            return Err("invalid compact frost tile edge");
        }
        Ok(Self::Compact(CompactTiles {
            clear: ClearRuns::new(side)?,
            mixed: MortonShards::new(side),
            mixed_len: (edge * edge) as usize,
        }))
    }

    pub(super) fn is_compact(&self) -> bool {
        matches!(self, Self::Compact(_))
    }
    pub(super) fn legacy_map(&self) -> Option<&BTreeMap<FrostTileKey, FrostTileState>> {
        match self {
            Self::Legacy(m) => Some(m),
            Self::Compact(_) => None,
        }
    }

    /// The number of logically modified tiles, not encoded row count.
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Legacy(m) => m.len(),
            Self::Compact(c) => c.mixed.len() + c.clear.tile_count() as usize,
        }
    }
    pub(super) fn allocated_mixed_bytes(&self) -> usize {
        match self {
            Self::Legacy(m) => m.values().map(|t| match t {
                FrostTileState::Clear => 0,
                FrostTileState::Mixed(v) => v.len(),
            }).sum(),
            Self::Compact(c) => c.mixed.len() * c.mixed_len,
        }
    }
    pub(super) fn compact_storage(&self) -> Option<CompactFrostStorage> {
        let Self::Compact(c) = self else { return None; };
        Some(CompactFrostStorage {
            clear_runs: c.clear.run_count(),
            clear_tiles: c.clear.tile_count(),
            mixed_tiles: c.mixed.len(),
            mixed_bytes: c.mixed.len() * c.mixed_len,
        })
    }

    /// Logical state: absence is pristine, regardless of selected encoding.
    pub(super) fn get(&self, key: &FrostTileKey) -> Option<&FrostTileState> {
        match self {
            Self::Legacy(m) => m.get(key),
            Self::Compact(c) => {
                let code = c.clear.code_for(*key)?;
                if c.clear.contains(*key) == Some(true) {
                    Some(&CLEAR)
                } else {
                    c.mixed.get(&(key.face, code)).map(Arc::as_ref)
                }
            }
        }
    }
    pub(super) fn contains_key(&self, key: &FrostTileKey) -> bool {
        self.get(key).is_some()
    }

    /// Only actual nonzero scalar work may request mutable mixed values.
    /// No API can turn a logically Clear tile back into a mixed leaf.
    pub(super) fn mixed_or_insert(
        &mut self,
        key: FrostTileKey,
        len: usize,
    ) -> Result<&mut [u8], &'static str> {
        let entry = match self {
            Self::Legacy(m) => m.entry(key),
            Self::Compact(c) => {
                if len != c.mixed_len || c.clear.contains(key) != Some(false) {
                    return Err("foreign or clear compact mixed tile");
                }
                let code = c.clear.code_for(key).ok_or("invalid compact tile")?;
                // Different map key type; produce the common state after the
                // entry operation, rather than returning an Entry enum.
                let state = c.mixed.get_or_insert_with((key.face,code),||Arc::new(FrostTileState::Mixed(vec![FULL_FROST;len])));
                return match Arc::make_mut(state) {
                    FrostTileState::Mixed(v) if v.len() == len => Ok(v.as_mut_slice()),
                    _ => Err("invalid compact mixed tile"),
                };
            }
        };
        match entry.or_insert_with(|| FrostTileState::Mixed(vec![FULL_FROST; len])) {
            FrostTileState::Mixed(v) if v.len() == len => Ok(v.as_mut_slice()),
            _ => Err("invalid or clear legacy mixed tile"),
        }
    }

    /// Caller already proved a genuine complete clear. Remove any mixed
    /// leaf in the same mutation; no stored state can appear in both indices.
    pub(super) fn insert_clear(&mut self, key: FrostTileKey) -> Result<(), &'static str> {
        match self {
            Self::Legacy(m) => { m.insert(key, FrostTileState::Clear); }
            Self::Compact(c) => {
                let code = c.clear.code_for(key).ok_or("invalid compact clear tile")?;
                c.clear.insert_tile(key)?;
                c.mixed.remove(&(key.face, code));
            }
        }
        Ok(())
    }

    /// End of a real operation: canonicalize an all-zero mixed tile and
    /// clone only the one actual changed leaf for the unchanged wire delta.
    pub(super) fn canonicalize_changed(
        &mut self,
        key: FrostTileKey,
    ) -> Result<FrostTileSnapshot, &'static str> {
        let state = self.get(&key).ok_or("changed tile missing from actual store")?;
        if matches!(state, FrostTileState::Mixed(v) if v.iter().all(|&f| f==0)) {
            self.insert_clear(key)?;
            return Ok(FrostTileSnapshot { key, state: FrostTileState::Clear });
        }
        Ok(FrostTileSnapshot { key, state: state.clone() })
    }

    /// Caller must first validate the entire incoming unchanged leaf delta,
    /// including coordinates, canonical scalar lengths and order.
    pub(super) fn merge_validated_tile(&mut self, t: &FrostTileSnapshot) {
        use FrostTileState::*;
        match self {
            Self::Legacy(m) => {
                // Preserve the legacy operation and reduction order exactly.
                match (m.get_mut(&t.key), &t.state) {
                    (Some(Clear), _) => {}
                    (Some(old), Clear) => { *old = Clear; }
                    (Some(Mixed(old)), Mixed(next)) => {
                        for (a, b) in old.iter_mut().zip(next) { *a = (*a).min(*b); }
                    }
                    (None, next) => { m.insert(t.key, next.clone()); }
                }
                if matches!(m.get(&t.key),Some(Mixed(v)) if v.iter().all(|&f|f==0)) {
                    m.insert(t.key, Clear);
                }
            }
            Self::Compact(c) => {
                let code = c.clear.code_for(t.key).expect("validated compact tile");
                let key = (t.key.face, code);
                let existing = c.mixed.get(&key);
                if existing.is_none() && c.is_clear_code(t.key.face, code) {
                    return;
                }
                let became_clear = match &t.state {
                    Clear => true,
                    Mixed(next) => match existing {
                        None => {
                            // New canonical leaf: it is already the minimum against
                            // pristine frost. Do not copy and then min it with itself.
                            if next.iter().all(|&f| f == 0) {
                                true
                            } else {
                                c.mixed.insert(key, Arc::new(Mixed(next.clone())));
                                false
                            }
                        }
                        Some(state) => {
                            let Mixed(old) = state.as_ref() else { unreachable!("mixed-only index") };
                            // Replay / older authoritative packets must not detach
                            // the pinned root, bucket, or scalar Arc on a no-op.
                            match old.iter().zip(next).position(|(a, b)| b < a) {
                                None => {
                                    // Keep zero canonicalization even if a caller
                                    // has not yet finished a transient local edit.
                                    if old.iter().any(|&f| f != 0) { return; }
                                    true
                                }
                                Some(first) => {
                                    let state = c.mixed.get_or_insert_with(key, || unreachable!("existing mixed tile"));
                                    let Mixed(old) = Arc::make_mut(state) else { unreachable!("mixed-only index") };
                                    for (a, b) in old[first..].iter_mut().zip(&next[first..]) {
                                        *a = (*a).min(*b);
                                    }
                                    old.iter().all(|&f| f == 0)
                                }
                            }
                        }
                    },
                };
                if became_clear {
                    c.clear.insert_tile(t.key).expect("validated compact tile");
                    c.mixed.remove(&key);
                }
            }
        }
    }

    /// Borrow maximal canonical Morton runs, not a leaf-expanded snapshot.
    pub(super) fn clear_run_rows(&self)->Option<impl Iterator<Item=ClearRun>+'_>{self.clear_run_rows_from(None)}
    pub(super) fn clear_run_rows_from(&self,after:Option<(FrostFace,u64)>)->Option<impl Iterator<Item=ClearRun>+'_>{
        let Self::Compact(c)=self else{return None;};
        Some(c.clear.rows_from(after))
    }
    pub(super) fn compact_morton_key(&self,key:FrostTileKey)->Option<u64>{
        let Self::Compact(c)=self else{return None;};c.clear.code_for(key)
    }

    pub(super) fn clear_squares(&self) -> Option<impl Iterator<Item = ClearSquare> + '_> {
        let Self::Compact(c) = self else { return None; };
        Some(c.clear.squares())
    }

    /// No clone or clear expansion; keys use the exact same Morton raster.
    pub(super) fn mixed_rows(&self)->Option<impl Iterator<Item=(FrostTileKey,&[u8])>+'_>{self.mixed_rows_from(None)}
    pub(super) fn mixed_rows_from(&self,after:Option<(FrostFace,u64)>)->Option<impl Iterator<Item=(FrostTileKey,&[u8])>+'_>{
        let Self::Compact(c)=self else{return None;};
        let lower=after.map_or(Bound::Unbounded,Bound::Excluded);
        Some(c.mixed.range((lower,Bound::Unbounded)).map(move |(&(face,code),state)|{
            let FrostTileState::Mixed(v)=state.as_ref() else{unreachable!("mixed-only index")};
            (c.clear.key_for(face,code).expect("validated mixed key"),v.as_slice())
        }))
    }
    /// Detached progressive restore only. Caller enforces cross-page order
    /// and exact final count; each insertion also proves no overlap/scalar error.
    pub(super) fn append_paged_clear(&mut self,row:ClearRun)->Result<(),&'static str>{
        let Self::Compact(c)=self else{return Err("paged restore requires compact store");};
        if c.clear.intersects_run(row)!=Some(false)||c.mixed.range((row.face,row.start_morton)..(row.face,row.end_morton_exclusive)).next().is_some(){
            return Err("invalid or overlapping paged clear row");
        }
        let count=row.end_morton_exclusive-row.start_morton;
        if c.clear.insert_run(row)?!=count{return Err("paged clear row count mismatch");}
        Ok(())
    }
    pub(super) fn append_paged_mixed(&mut self,key:FrostTileKey,values:Vec<u8>)->Result<(),&'static str>{
        let Self::Compact(c)=self else{return Err("paged restore requires compact store");};
        let code=c.clear.code_for(key).ok_or("invalid paged mixed key")?;
        if c.clear.contains(key)!=Some(false)||c.mixed.get(&(key.face,code)).is_some()
            ||values.len()!=c.mixed_len||values.iter().all(|&v|v==0)||values.iter().all(|&v|v==FULL_FROST){
            return Err("invalid, overlapping or noncanonical paged mixed row");
        }
        c.mixed.insert((key.face,code),Arc::new(FrostTileState::Mixed(values)));Ok(())
    }

    /// Exact possible non-pristine coverage in the specified aligned square.
    /// Compact uses two bounded range searches; legacy keeps its original
    /// key encoding and checks at most one range per x column.
    pub(super) fn nonpristine_square(&self, side: u32, square: ClearSquare) -> Option<bool> {
        match self {
            Self::Legacy(m) => {
                // Same coordinate/alignment validation without storing rows.
                ClearRuns::new(side).ok()?.run_for_square(square)?;
                Some((square.x..square.x + square.span).any(|x| {
                    let first = FrostTileKey { face: square.face, x, y: square.y };
                    let last = FrostTileKey { face: square.face, x, y: square.y + square.span - 1 };
                    m.range(first..=last).next().is_some()
                }))
            }
            Self::Compact(c) => {
                if side != c.clear.side() { return None; }
                let run = c.clear.run_for_square(square)?;
                if c.clear.intersects_run(run)? { return Some(true); }
                Some(c.mixed.range((run.face, run.start_morton)..(run.face, run.end_morton_exclusive))
                    .next().is_some())
            }
        }
    }

    /// Compact-only whole-clear subtree proof for a later bounded brush path.
    pub(super) fn compact_covers_square(&self, square: ClearSquare) -> Option<bool> {
        let Self::Compact(c) = self else { return None; };
        c.clear.covers_square(square)
    }
    /// Exact clear-only intersection. Mixed leaves are never sufficient
    /// proof that a complete tile or subtree is unavailable for more heat.
    pub(super) fn compact_intersects_clear_square(&self,square:ClearSquare)->Option<bool>{
        let Self::Compact(c)=self else{return None;};
        c.clear.intersects_square(square)
    }
    pub(super) fn first_uncovered(
        &self, start: Option<FrostTileKey>,
    ) -> Result<Option<FrostTileKey>, &'static str> {
        let Self::Compact(c) = self else { return Err("compact frost cursor required"); };
        c.clear.first_uncovered_from(start)
    }
    pub(super) fn first_uncovered_square(
        &self, square: ClearSquare,
    ) -> Result<Option<FrostTileKey>, &'static str> {
        let Self::Compact(c) = self else { return Err("compact frost cursor required"); };
        c.clear.first_uncovered_in_square(square)
    }

    /// Bounded logical rows only. Old snapshot callers are not allowed to
    /// use this mode implicitly; the new outer format must be explicitly chosen.
    pub(super) fn compact_snapshot(
        &self,
        radius_m: f64,
        face_resolution: u32,
        limits: CompactFrostLimits,
    ) -> Result<CompactFrostSnapshot, &'static str> {
        let Self::Compact(c) = self else { return Err("compact frost snapshot requires compact store"); };
        let metrics = self.compact_storage().expect("compact store");
        if metrics.clear_runs > limits.clear_runs || metrics.mixed_tiles > limits.mixed_tiles
            || metrics.mixed_bytes > limits.mixed_bytes {
            return Err("compact frost snapshot exceeds row/byte bounds");
        }
        let edge = face_resolution.min(super::TILE_EDGE);
        if edge == 0 || face_resolution / edge != c.clear.side()
            || c.mixed_len != (edge * edge) as usize {
            return Err("foreign compact frost snapshot raster");
        }
        let mut mixed_tiles: Vec<_> = c.mixed.iter().map(|(&(face, code), state)| {
            FrostTileSnapshot {
                key: c.clear.key_for(face, code).expect("validated mixed key"),
                state: state.as_ref().clone(),
            }
        }).collect();
        // New format deliberately keeps existing sorted FrostTileKey leaves.
        mixed_tiles.sort_unstable_by_key(|t| t.key);
        Ok(CompactFrostSnapshot {
            version: compact_frost_snapshot_version(face_resolution),
            radius_m,
            face_resolution,
            clear_runs: c.clear.rows().collect(),
            mixed_tiles,
        })
    }

    /// Validate bounded counts, all scalar leaves, canonical clear rows and
    /// disjointness before allocating the two authoritative map indices.
    /// The outer decoder must additionally bound bytes before deserialization.
    pub(super) fn restore_compact(
        snapshot: CompactFrostSnapshot,
        limits: CompactFrostLimits,
    ) -> Result<Self, &'static str> {
        if snapshot.version != compact_frost_snapshot_version(snapshot.face_resolution) {
            return Err("unsupported compact frost snapshot version");
        }
        let res = snapshot.face_resolution;
        if !res.is_power_of_two() || res > super::MAX_FACE_RESOLUTION {
            return Err("invalid compact frost raster");
        }
        let edge = res.min(super::TILE_EDGE);
        let side = res / edge;
        let len = (edge * edge) as usize;
        let mixed_count = snapshot.mixed_tiles.len();
        if mixed_count > limits.mixed_tiles
            || mixed_count.checked_mul(len).is_none_or(|n| n > limits.mixed_bytes) {
            return Err("too many compact mixed tiles/bytes");
        }
        ClearRuns::validate_rows(side, &snapshot.clear_runs, limits.clear_runs)?;
        let chart = ClearRuns::new(side)?;
        let mut previous = None;
        for t in &snapshot.mixed_tiles {
            let code = chart.code_for(t.key).ok_or("invalid compact mixed key")?;
            if previous.is_some_and(|p| t.key <= p) {
                return Err("invalid or unsorted compact mixed key");
            }
            previous = Some(t.key);
            let FrostTileState::Mixed(v) = &t.state else {
                return Err("clear marker in compact mixed leaves");
            };
            if v.len() != len || v.iter().all(|&f| f==0) || v.iter().all(|&f| f==FULL_FROST) {
                return Err("invalid noncanonical compact mixed tile");
            }
            // Sorted canonical rows already validated, so one binary search
            // proves exact clear/mixed separation without building a map.
            let i = snapshot.clear_runs.partition_point(|r|
                (r.face, r.start_morton) <= (t.key.face, code));
            if i > 0 {
                let r = snapshot.clear_runs[i-1];
                if r.face == t.key.face && r.end_morton_exclusive > code {
                    return Err("compact mixed leaf overlaps a clear run");
                }
            }
        }
        let clear = ClearRuns::restore(side, &snapshot.clear_runs, limits.clear_runs)?;
        let mut mixed=MortonShards::new(side);
        for t in snapshot.mixed_tiles{
            let code=chart.code_for(t.key).expect("validated mixed key");
            mixed.insert((t.key.face,code),Arc::new(t.state));
        }
        Ok(Self::Compact(CompactTiles { clear, mixed, mixed_len: len }))
    }

    /// Conservative O(1) proof that both authoritative compact indices
    /// remain the same pinned physical cut. False also covers independent
    /// equivalent restored roots: callers must not publish over them.
    pub(super) fn same_compact_cut(&self, other:&Self)->bool{
        let (Self::Compact(a),Self::Compact(b))=(self,other)else{return false;};
        a.mixed_len==b.mixed_len&&a.clear.shares_cut(&b.clear)&&a.mixed.shares_root(&b.mixed)
    }
    pub(super) fn validate_compact_successor(&self, next: &Self) -> Result<(), &'static str> {
        let (Self::Compact(old), Self::Compact(new)) = (self, next) else {
            return Err("compact frost successor requires same storage mode");
        };
        if old.mixed_len != new.mixed_len {
            return Err("compact frost successor raster mismatch");
        }
        old.clear.validate_successor(&new.clear)?;
        for (&key,state) in old.mixed.iter(){
            let FrostTileState::Mixed(before)=state.as_ref() else{unreachable!("mixed-only index")};
            let tile = old.clear.key_for(key.0, key.1).expect("validated mixed key");
            if new.clear.contains(tile) == Some(true) { continue; }
            let Some(FrostTileState::Mixed(after))=new.mixed.get(&key).map(Arc::as_ref) else{
                return Err("compact frost successor lost a mixed leaf");
            };
            if before.len() != after.len() || before.iter().zip(after).any(|(a,b)| b > a) {
                return Err("compact frost successor refroze a mixed cell");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod performance_tests {
    use super::*;

    fn key(face: FrostFace, x: u32, y: u32) -> FrostTileKey {
        FrostTileKey { face, x, y }
    }

    fn mixed(key: FrostTileKey, value: u8) -> FrostTileSnapshot {
        let mut bytes = vec![FULL_FROST; 256];
        bytes[0] = value;
        FrostTileSnapshot { key, state: FrostTileState::Mixed(bytes) }
    }

    #[test]
    fn duplicate_and_old_mixed_replay_keeps_pinned_root_and_leaves_shared() {
        // 2048 leaves in one occupied wide-Morton shard. In the previous path
        // merely replaying a pinned cut detached that root/shard and all 2048
        // scalar leaves (524,288 bytes), despite not changing a single cell.
        let mut live = TileStore::compact(65_536, 16).unwrap();
        for x in 0..32 {
            for y in 0..64 {
                live.merge_validated_tile(&mixed(key(FrostFace::PosX, x, y), 100));
            }
        }
        let pinned = live.clone();
        let TileStore::Compact(before) = &pinned else { unreachable!() };
        for (k, _) in pinned.mixed_rows().unwrap() {
            live.merge_validated_tile(&mixed(k, 100));
            live.merge_validated_tile(&mixed(k, 101));
        }
        let TileStore::Compact(after) = &live else { unreachable!() };
        assert_eq!(live.compact_storage(), pinned.compact_storage());
        assert_eq!(live.allocated_mixed_bytes(), 2048 * 256);
        assert!(after.mixed.shares_root(&before.mixed));
        assert!(before.mixed.iter().all(|(k, v)| Arc::ptr_eq(v, after.mixed.get(k).unwrap())));
        live.validate_compact_successor(&pinned).unwrap();
        pinned.validate_compact_successor(&live).unwrap();

        let changed = key(FrostFace::PosX, 15, 15);
        live.merge_validated_tile(&mixed(changed, 99));
        let TileStore::Compact(after) = &live else { unreachable!() };
        assert!(!after.mixed.shares_root(&before.mixed));
        let changed_key = (changed.face, before.clear.code_for(changed).unwrap());
        assert!(!Arc::ptr_eq(before.mixed.get(&changed_key).unwrap(), after.mixed.get(&changed_key).unwrap()));
        assert!(before.mixed.iter().filter(|(k, _)| **k != changed_key)
            .all(|(k, v)| Arc::ptr_eq(v, after.mixed.get(k).unwrap())));
        assert_eq!(pinned.get(&changed), Some(&mixed(changed, 100).state));
        assert_eq!(live.get(&changed), Some(&mixed(changed, 99).state));
        pinned.validate_compact_successor(&live).unwrap();
        assert!(live.validate_compact_successor(&pinned).is_err());
    }

    #[test]
    fn compact_lookup_merge_and_promotion_match_legacy_exactly() {
        // Include the last wide Morton key: exclusive endpoint is 2^32, not
        // u32::MAX. No clear hit may alias the next face or invalid raster.
        let mut compact = TileStore::compact(65_536, 16).unwrap();
        let mut legacy = TileStore::legacy();
        let mixed_key = key(FrostFace::NegX, 1, 0);
        let upper = key(FrostFace::PosX, 65_535, 65_535);
        let distinct = key(FrostFace::NegX, 65_535, 65_535);
        let pristine = key(FrostFace::NegX, 0, 0);
        let invalid = key(FrostFace::PosX, 65_536, 0);
        let clear = FrostTileSnapshot { key: upper, state: FrostTileState::Clear };
        let mut first = vec![0; 256]; first[255] = 100;
        let mut second = vec![255; 256]; second[255] = 0;
        let row_a = FrostTileSnapshot { key: mixed_key, state: FrostTileState::Mixed(first) };
        let row_b = FrostTileSnapshot { key: mixed_key, state: FrostTileState::Mixed(second) };
        let rows = [mixed(distinct, 1), clear, row_a, mixed(mixed_key, 120), row_b, mixed(mixed_key, 100)];
        for row in &rows {
            compact.merge_validated_tile(row); legacy.merge_validated_tile(row);
            for k in [mixed_key, upper, distinct, pristine, invalid] {
                assert_eq!(compact.get(&k), legacy.get(&k));
                assert_eq!(compact.contains_key(&k), legacy.contains_key(&k));
            }
        }
        assert_eq!(compact.get(&mixed_key), Some(&FrostTileState::Clear));
        assert!(compact.mixed_or_insert(mixed_key, 256).is_err());
        assert!(compact.mixed_or_insert(invalid, 256).is_err());
        assert!(compact.mixed_or_insert(pristine, 4).is_err());
        for store in [&mut compact, &mut legacy] {
            store.mixed_or_insert(pristine, 256).unwrap()[255] = 42;
            assert_eq!(store.canonicalize_changed(pristine).unwrap().state,
                FrostTileState::Mixed({ let mut v = vec![FULL_FROST; 256]; v[255] = 42; v }));
            store.mixed_or_insert(pristine, 256).unwrap().fill(0);
            assert_eq!(store.canonicalize_changed(pristine).unwrap().state, FrostTileState::Clear);
        }
        assert_eq!(compact.len(), legacy.len());
        assert_eq!(compact.allocated_mixed_bytes(), legacy.allocated_mixed_bytes());
        let limits = CompactFrostLimits { clear_runs: 3, mixed_tiles: 1, mixed_bytes: 256 };
        let snapshot = compact.compact_snapshot(6250., 1_048_576, limits).unwrap();
        let restored = TileStore::restore_compact(snapshot.clone(), limits).unwrap();
        assert_eq!(snapshot, restored.compact_snapshot(6250., 1_048_576, limits).unwrap());
        for k in [mixed_key, upper, distinct, pristine, invalid] {
            assert_eq!(compact.get(&k), restored.get(&k));
        }
    }
}
