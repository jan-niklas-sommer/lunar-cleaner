//! Exact compact index of completely cleared frost tiles. An interval is a
//! half-open range in per-face Morton order. Canonical maximal intervals are
//! never adjacent or overlapping. Mixed scalar tiles are not represented here.
//! No world geometry, economy receipts or legacy snapshot codec are changed.
use super::{FrostFace, FrostTileKey};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap,ops::{Bound,RangeBounds},sync::Arc};
type MortonKey=(FrostFace,u64);
/// At most 1024 occupied ordered shards per face; empty ones allocate
/// nothing. Pinning clones only the root Arc; updating after a cut copies
/// the touched index shard, not another planet or the whole scalar map.
/// Mixed leaves themselves also carry an Arc in the actual TileStore.
#[derive(Clone,Debug)]
pub(super) struct MortonShards<V:Clone>{
    span:u64,
    buckets:Option<Arc<BTreeMap<u32,Arc<BTreeMap<MortonKey,V>>>>>,
    len:usize,
}
impl<V:Clone> MortonShards<V>{
    pub(super) fn new(side:u32)->Self{
        Self{span:(u64::from(side)*u64::from(side)/1024).max(1),buckets:None,len:0}
    }
    fn bucket(&self,key:MortonKey)->u32{
        let face=FrostFace::ALL.iter().position(|f|*f==key.0).expect("known frost face") as u32;
        face*1024+(key.1/self.span).min(1023)as u32
    }
    pub(super) fn len(&self)->usize{self.len}
    pub(super) fn get(&self,key:&MortonKey)->Option<&V>{self.buckets.as_ref()?.get(&self.bucket(*key))?.get(key)}
    pub(super) fn iter(&self)->impl DoubleEndedIterator<Item=(&MortonKey,&V)>+'_{
        self.buckets.iter().flat_map(|b|b.values().flat_map(|m|m.iter()))
    }
    pub(super) fn range<'a,R>(&'a self,bounds:R)->impl DoubleEndedIterator<Item=(&'a MortonKey,&'a V)>+'a
        where R:RangeBounds<MortonKey>+Clone+'a{
        let low=match bounds.start_bound(){Bound::Included(k)|Bound::Excluded(k)=>self.bucket(*k),Bound::Unbounded=>0};
        let high=match bounds.end_bound(){Bound::Included(k)|Bound::Excluded(k)=>self.bucket(*k),Bound::Unbounded=>6*1024-1};
        self.buckets.iter().flat_map(move |b|{
            let bounds=bounds.clone();
            b.range(low..=high).flat_map(move |(_,m)|m.range(bounds.clone()))
        })
    }
    pub(super) fn insert(&mut self,key:MortonKey,value:V)->Option<V>{
        let id=self.bucket(key);
        let bucket=Arc::make_mut(self.buckets.get_or_insert_with(||Arc::new(BTreeMap::new()))).entry(id).or_insert_with(||Arc::new(BTreeMap::new()));
        let old=Arc::make_mut(bucket).insert(key,value);
        if old.is_none(){self.len+=1;}old
    }
    pub(super) fn get_or_insert_with(&mut self,key:MortonKey,f:impl FnOnce()->V)->&mut V{
        let id=self.bucket(key);
        let bucket=Arc::make_mut(self.buckets.get_or_insert_with(||Arc::new(BTreeMap::new()))).entry(id).or_insert_with(||Arc::new(BTreeMap::new()));
        let map=Arc::make_mut(bucket);
        if !map.contains_key(&key){self.len+=1;}
        map.entry(key).or_insert_with(f)
    }
    pub(super) fn remove(&mut self,key:&MortonKey)->Option<V>{
        let id=self.bucket(*key);
        // Missing keys leave a pinned index wholly shared.
        if self.get(key).is_none(){return None;}
        let buckets=Arc::make_mut(self.buckets.as_mut()?);
        let map=Arc::make_mut(buckets.get_mut(&id)?);
        let old=map.remove(key);
        if old.is_some(){self.len-=1;}
        if map.is_empty(){buckets.remove(&id);}
        if buckets.is_empty(){self.buckets=None;}
        old
    }
    // Every in-place update first owns the root via Arc::make_mut. A
    // pinned cut holds its Arc, so pointer identity proves the entire index
    // is still shared, not merely that the same number of rows exists.
    pub(super) fn shares_root(&self,other:&Self)->bool{
        self.span==other.span&&self.len==other.len&&match (&self.buckets,&other.buckets){
            (Some(a),Some(b))=>Arc::ptr_eq(a,b),(None,None)=>true,_=>false,
        }
    }
}

/// Large frost uses 1048576 cells/face with 16-cell tiles.
/// All 16-bit tile coordinates have valid u32 Morton codes, but an exclusive
/// whole-face endpoint is 2^32, so range arithmetic must be u64.
const MAX_TILE_SIDE: u32 = 65536;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClearRun {
    pub face: FrostFace,
    pub start_morton: u64,
    pub end_morton_exclusive: u64,
}

/// A Morton-aligned square of exactly `span * span` cleared tiles. Disjoint
/// squares decompose an interval without walking individual tile markers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClearSquare {
    pub face: FrostFace,
    pub x: u32,
    pub y: u32,
    pub span: u32,
}

#[derive(Clone, Debug)]
pub struct ClearRuns {
    side: u32,
    runs: MortonShards<u64>,
    // Cached exact count of the very same intervals, not a second frost view.
    tile_count: u64,
}

impl ClearRuns {
    pub fn new(side: u32) -> Result<Self, &'static str> {
        if side > MAX_TILE_SIDE || !side.is_power_of_two() {
            return Err("invalid clear-run tile side");
        }
        Ok(Self {
            side,
            runs: MortonShards::new(side),
            tile_count: 0,
        })
    }

    pub fn side(&self) -> u32 {
        self.side
    }
    pub fn run_count(&self) -> usize {
        self.runs.len()
    }
    pub fn tile_count(&self) -> u64 {
        self.tile_count
    }
    pub(super) fn shares_cut(&self, other:&Self)->bool{
        self.side==other.side&&self.tile_count==other.tile_count&&self.runs.shares_root(&other.runs)
    }
    fn face_end(&self) -> u64 {
        u64::from(self.side) * u64::from(self.side)
    }

    /// Reject malformed or noncanonical rows before allocating any map nodes.
    /// The caller still owns the compact snapshot's overall byte/mixed budget.
    pub fn restore(
        side: u32,
        rows: &[ClearRun],
        max_rows: usize,
    ) -> Result<Self, &'static str> {
        let count = Self::validate_rows(side, rows, max_rows)?;
        let mut result = Self::new(side)?;
        for r in rows{result.runs.insert((r.face,r.start_morton),r.end_morton_exclusive);}
        result.tile_count = count;
        Ok(result)
    }

    /// Borrowed shape/count preflight shared with compact snapshot restore.
    /// No interval-node allocation even for a rejected mixed/clear union.
    pub fn validate_rows(side: u32, rows: &[ClearRun], max_rows: usize) -> Result<u64, &'static str> {
        let result = Self::new(side)?;
        if rows.len() > max_rows {
            return Err("too many clear runs");
        }
        let mut previous: Option<ClearRun> = None;
        let mut count = 0u64;
        for row in rows {
            if !result.run_valid(*row) {
                return Err("invalid clear-run interval");
            }
            if previous.is_some_and(|p| {
                row.face < p.face
                    || (row.face == p.face && row.start_morton <= p.end_morton_exclusive)
            }) {
                return Err("clear runs not canonical");
            }
            count += row.end_morton_exclusive - row.start_morton;
            previous = Some(*row);
        }
        // The validated ordering/disjointness also bounds count to 6*side^2.
        Ok(count)
    }

    pub fn rows(&self) -> impl Iterator<Item = ClearRun> + '_ {self.rows_from(None)}
    /// Resume strictly after one actual canonical row's key in O(log
    /// shards + log rows), not by rescanning the already transmitted cut.
    pub fn rows_from(&self,after:Option<MortonKey>)->impl Iterator<Item=ClearRun>+'_{
        let lower=after.map_or(Bound::Unbounded,Bound::Excluded);
        self.runs.range((lower,Bound::Unbounded)).map(|(&(face,start),&end)|ClearRun{
            face,start_morton:start,end_morton_exclusive:end,
        })
    }

    /// The exact per-face Morton key used by this selected tile raster.
    /// Useful for the disjoint mixed-leaf index; invalid coordinates/code
    /// return None instead of aliasing another cell or face.
    pub fn code_for(&self, key: FrostTileKey) -> Option<u64> {
        (key.x < self.side && key.y < self.side).then(|| morton(key.x, key.y))
    }
    pub fn key_for(&self, face: FrostFace, code: u64) -> Option<FrostTileKey> {
        if code >= self.face_end() {
            return None;
        }
        let (x, y) = unmorton(code);
        Some(FrostTileKey { face, x, y })
    }
    fn run_valid(&self, run: ClearRun) -> bool {
        run.start_morton < run.end_morton_exclusive
            && run.end_morton_exclusive <= self.face_end()
    }
    fn preceding(&self, face: FrostFace, code: u64) -> Option<(u64, u64)> {
        self.runs
            .range(..=(face, code))
            .next_back()
            .and_then(|(&(f, start), &end)| (f == face).then_some((start, end)))
    }

    /// None means invalid tile coordinate, not an uncleared tile.
    pub fn contains(&self, key: FrostTileKey) -> Option<bool> {
        let code = self.code_for(key)?;
        Some(
            self.preceding(key.face, code)
                .is_some_and(|(_, end)| end > code),
        )
    }

    pub fn covers_run(&self, run: ClearRun) -> Option<bool> {
        if !self.run_valid(run) {
            return None;
        }
        Some(
            self.preceding(run.face, run.start_morton)
                .is_some_and(|(_, end)| end >= run.end_morton_exclusive),
        )
    }

    /// Any exact clear coverage in a checked interval; unlike covers_run
    /// it may be a partial hit. At most a predecessor and a successor lookup.
    pub fn intersects_run(&self, run: ClearRun) -> Option<bool> {
        if !self.run_valid(run) {
            return None;
        }
        if self.preceding(run.face, run.start_morton)
            .is_some_and(|(_, end)| end > run.start_morton)
        {
            return Some(true);
        }
        Some(self.runs.range((run.face, run.start_morton)..)
            .next()
            .is_some_and(|(&(face, start), _)| {
                face == run.face && start < run.end_morton_exclusive
            }))
    }

    /// Exact contiguous Morton interval of a checked aligned tile square.
    pub fn run_for_square(&self, square: ClearSquare) -> Option<ClearRun> {
        let span = square.span;
        if !span.is_power_of_two()
            || span > self.side
            || square.x % span != 0
            || square.y % span != 0
            || square.x > self.side - span
            || square.y > self.side - span
        {
            return None;
        }
        let start = morton(square.x, square.y);
        Some(ClearRun {
            face: square.face,
            start_morton: start,
            end_morton_exclusive: start + u64::from(span) * u64::from(span),
        })
    }

    pub fn covers_square(&self, square: ClearSquare) -> Option<bool> {
        self.covers_run(self.run_for_square(square)?)
    }
    pub fn intersects_square(&self, square: ClearSquare) -> Option<bool> {
        self.intersects_run(self.run_for_square(square)?)
    }

    /// First not-entirely-clear tile within this specific half-open interval.
    /// No scan, no result outside the requested region. Mixed versus pristine
    /// remains the enclosing FrostSurface's responsibility.
    pub fn first_uncovered_in_run(
        &self,
        run: ClearRun,
    ) -> Result<Option<FrostTileKey>, &'static str> {
        if !self.run_valid(run) {
            return Err("invalid clear-run search interval");
        }
        let code = self.preceding(run.face, run.start_morton)
            .map_or(run.start_morton, |(_, end)| run.start_morton.max(end));
        if code >= run.end_morton_exclusive {
            return Ok(None);
        }
        Ok(self.key_for(run.face, code))
    }
    pub fn first_uncovered_in_square(
        &self,
        square: ClearSquare,
    ) -> Result<Option<FrostTileKey>, &'static str> {
        self.first_uncovered_in_run(self.run_for_square(square)
            .ok_or("invalid clear-run search square")?)
    }

    /// Caller supplies a genuinely cleared tile. A duplicate is not work
    /// and never increments the count.
    pub fn insert_tile(&mut self, key: FrostTileKey) -> Result<bool, &'static str> {
        let code = self.code_for(key).ok_or("invalid clear tile")?;
        Ok(self.insert_run(ClearRun {
            face: key.face,
            start_morton: code,
            end_morton_exclusive: code + 1,
        })? != 0)
    }

    /// Insert a proven whole aligned square in O(log(runs) + merged rows).
    /// The index makes no claim that gameplay is authorized to clear it.
    pub fn insert_square(&mut self, square: ClearSquare) -> Result<u64, &'static str> {
        let run = self.run_for_square(square).ok_or("invalid clear square")?;
        self.insert_run(run)
    }

    /// Exact set union; returns newly represented TILE COUNT, never a thaw
    /// area, charge, economy receipt or authority decision.
    pub fn insert_run(&mut self, run: ClearRun) -> Result<u64, &'static str> {
        if !self.run_valid(run) {
            return Err("invalid clear-run interval");
        }
        let face = run.face;
        let mut start = run.start_morton;
        let mut end = run.end_morton_exclusive;
        let mut old_count = 0u64;
        if let Some((a, b)) = self.preceding(face, start) {
            if b >= end {
                return Ok(0);
            }
            if b >= start {
                self.runs.remove(&(face, a));
                old_count += b - a;
                start = a;
            }
        }
        // Only actual neighboring rows can merge. Copy one key before removal;
        // never allocate or enumerate the individual tiles in a whole run.
        loop {
            let next = self
                .runs
                .range((face, start)..)
                .next()
                .map(|(&(f, a), &b)| (f, a, b));
            match next {
                Some((f, a, b)) if f == face && a <= end => {
                    self.runs.remove(&(f, a));
                    old_count += b - a;
                    end = end.max(b);
                }
                _ => break,
            }
        }
        let added = end - start - old_count;
        self.runs.insert((face, start), end);
        self.tile_count += added;
        Ok(added)
    }

    /// Disjoint maximal aligned-square decomposition, suitable for analytic
    /// chart area and recursive region ownership checks. Even a full fine
    /// face yields one square, not 268435456 tile keys.
    pub fn squares(&self) -> impl Iterator<Item = ClearSquare> + '_ {
        let max_level = self.side.trailing_zeros();
        self.rows().flat_map(move |row| {
            let mut cursor = row.start_morton;
            std::iter::from_fn(move || {
                if cursor == row.end_morton_exclusive {
                    return None;
                }
                let remaining = row.end_morton_exclusive - cursor;
                let align_level = if cursor == 0 {
                    max_level
                } else {
                    cursor.trailing_zeros() / 2
                };
                let level = align_level.min(remaining.ilog2() / 2).min(max_level);
                let span = 1u32 << level;
                let (x, y) = unmorton(cursor);
                cursor += u64::from(span) * u64::from(span);
                Some(ClearSquare {
                    face: row.face,
                    x,
                    y,
                    span,
                })
            })
        })
    }

    /// Monotonic coverage proof; mixed scalar/identity/receipt validation still
    /// belongs to the outer actual frost snapshot owner.
    pub fn validate_successor(&self, next: &Self) -> Result<(), &'static str> {
        if self.side != next.side || self.tile_count > next.tile_count {
            return Err("clear-run successor identity/count");
        }
        if self.rows().any(|r| next.covers_run(r) != Some(true)) {
            return Err("clear-run successor refroze a tile");
        }
        Ok(())
    }

    /// First tile NOT completely clear, in canonical face/Morton order,
    /// inclusive of the supplied start. This is not a nearest-position query;
    /// the actual scalar surface must identify a positive cell within it.
    /// At most one containing interval is skipped on each face.
    pub fn first_uncovered_from(
        &self,
        start: Option<FrostTileKey>,
    ) -> Result<Option<FrostTileKey>, &'static str> {
        let (first_face, first_code) = match start {
            Some(key) => (key.face, self.code_for(key).ok_or("invalid clear cursor")?),
            None => (FrostFace::ALL[0], 0),
        };
        for face in FrostFace::ALL {
            if face < first_face {
                continue;
            }
            let mut code = if face == first_face { first_code } else { 0 };
            if let Some((_, end)) = self.preceding(face, code) {
                // Canonical maximal intervals mean that the first code after
                // a containing interval is either a true gap or face end.
                code = code.max(end);
            }
            if let Some(key) = self.key_for(face, code) {
                return Ok(Some(key));
            }
        }
        Ok(None)
    }
}

// 16-bit tile coordinates fit safely inside the 32-bit Morton code.
// Widen before computing exclusive endpoints, which may be 2^32.
// Use fixed-width spreading/compacting instead of a per-query loop.
fn spread(mut x: u32) -> u32 {
    x = (x | (x << 8)) & 0x00ff_00ff;
    x = (x | (x << 4)) & 0x0f0f_0f0f;
    x = (x | (x << 2)) & 0x3333_3333;
    (x | (x << 1)) & 0x5555_5555
}
fn compact(mut x: u32) -> u32 {
    x &= 0x5555_5555;
    x = (x | (x >> 1)) & 0x3333_3333;
    x = (x | (x >> 2)) & 0x0f0f_0f0f;
    x = (x | (x >> 4)) & 0x00ff_00ff;
    (x | (x >> 8)) & 0x0000_ffff
}
fn morton(x: u32, y: u32) -> u64 {
    u64::from(spread(x) | (spread(y) << 1))
}
fn unmorton(code: u64) -> (u32, u32) {
    let code = u32::try_from(code).expect("validated in-face Morton code");
    (compact(code), compact(code >> 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn key(face: FrostFace, code: u64) -> FrostTileKey {
        let (x, y) = unmorton(code);
        FrostTileKey { face, x, y }
    }
    fn row(face: FrostFace, start: u64, end: u64) -> ClearRun {
        ClearRun {
            face,
            start_morton: start,
            end_morton_exclusive: end,
        }
    }

    #[test]
    fn exact_small_masks_merge_and_square_decomposition() {
        let side = 4;
        let end = u64::from(side) * u64::from(side);
        let face = FrostFace::PosX;
        // Exhaust every possible 4x4 mask in a tiny logical fixture. This
        // source regression deliberately does not require a game/GPU build.
        for mask in 0u32..(1 << (side * side)) {
            let mut runs = ClearRuns::new(side).unwrap();
            let set: BTreeSet<_> = (0..end)
                .filter(|&i| mask & (1 << i) != 0)
                .map(|i| key(face, i))
                .collect();
            // Reverse Morton order exercises insert-before, rather than only
            // appending ranges. Other tests cover two-sided bridging.
            for code in (0..end).rev() {
                let k = key(face, code);
                if set.contains(&k) {
                    assert!(runs.insert_tile(k).unwrap());
                    assert!(!runs.insert_tile(k).unwrap());
                }
            }
            assert_eq!(runs.tile_count(), set.len() as u64);
            for code in 0..end {
                let k = key(face, code);
                assert_eq!(morton(k.x, k.y), code);
                assert_eq!(runs.contains(k), Some(set.contains(&k)));
                let expected = (code..end)
                    .find(|&i| !set.contains(&key(face, i)))
                    .map(|i| key(face, i))
                    .unwrap_or(key(FrostFace::NegX, 0));
                assert_eq!(runs.first_uncovered_from(Some(k)).unwrap(), Some(expected));
            }
            let mut from_squares = BTreeSet::new();
            for square in runs.squares() {
                assert_eq!(runs.covers_square(square), Some(true));
                for y in square.y..square.y + square.span {
                    for x in square.x..square.x + square.span {
                        assert!(from_squares.insert(FrostTileKey { face: square.face, x, y }));
                    }
                }
            }
            assert_eq!(from_squares, set);
            let restored = ClearRuns::restore(side, &runs.rows().collect::<Vec<_>>(), 16).unwrap();
            assert!(runs.validate_successor(&restored).is_ok());
            assert!(restored.validate_successor(&runs).is_ok());
        }
    }

    #[test]
    fn two_sided_merge_exact_overlap_invalid_and_successor() {
        let f = FrostFace::PosY;
        let mut r = ClearRuns::new(8).unwrap();
        assert_eq!(r.insert_run(row(f, 2, 4)), Ok(2));
        assert_eq!(r.insert_run(row(f, 5, 9)), Ok(4));
        let before = r.clone();
        assert_eq!(r.insert_run(row(f, 4, 5)), Ok(1));
        assert_eq!(r.rows().collect::<Vec<_>>(), vec![row(f, 2, 9)]);
        assert_eq!(r.insert_run(row(f, 0, 3)), Ok(2));
        assert_eq!(r.insert_run(row(f, 7, 16)), Ok(7));
        assert_eq!(r.insert_run(row(f, 1, 15)), Ok(0));
        assert_eq!(r.tile_count(), 16);
        assert!(before.validate_successor(&r).is_ok());
        assert!(r.validate_successor(&before).is_err());
        let aligned = ClearSquare { face: f, x: 0, y: 0, span: 4 };
        assert_eq!(r.covers_square(aligned), Some(true));
        assert_eq!(r.insert_square(aligned), Ok(0));
        let unaligned = ClearSquare { x: 1, ..aligned };
        assert_eq!(r.covers_square(unaligned), None);
        assert!(r.insert_square(unaligned).is_err());
        assert_eq!(r.contains(FrostTileKey { face: f, x: 8, y: 0 }), None);
        assert!(r.insert_run(row(f, 63, 65)).is_err());
        assert_eq!(r.tile_count(), 16);
        assert!(ClearRuns::restore(8, &[row(f, 2, 4), row(f, 4, 5)], 2).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 2, 5), row(f, 4, 7)], 2).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 4, 5), row(f, 2, 3)], 2).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 4, 4)], 1).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 0, 65)], 1).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 0, 1)], 0).is_err());
        assert!(ClearRuns::restore(8, &[row(f, 2, 3), row(FrostFace::PosX, 0, 1)], 2).is_err());
        assert!(ClearRuns::new(0).is_err());
        assert!(ClearRuns::new(3).is_err());
        assert!(ClearRuns::new(MAX_TILE_SIDE * 2).is_err());
    }

    #[test]
    fn exact_bounded_regional_intersection_and_gap() {
        let f = FrostFace::NegY;
        let mut r = ClearRuns::new(8).unwrap();
        r.insert_run(row(f, 2, 8)).unwrap();
        r.insert_run(row(f, 9, 20)).unwrap();
        r.insert_run(row(FrostFace::PosZ, 0, 64)).unwrap();
        for start in 0..64 {
            for end in start + 1..=64 {
                let query = row(f, start, end);
                let covered = |c| (2..8).contains(&c) || (9..20).contains(&c);
                assert_eq!(r.intersects_run(query), Some((start..end).any(covered)));
                assert_eq!(r.covers_run(query), Some((start..end).all(covered)));
                assert_eq!(r.first_uncovered_in_run(query).unwrap(),
                    (start..end).find(|&c| !covered(c)).map(|c| key(f, c)));
            }
        }
        assert_eq!(r.intersects_run(row(f, 20, 64)), Some(false));
        assert_eq!(r.intersects_run(row(f, 63, 65)), None);
        assert!(r.first_uncovered_in_run(row(f, 20, 20)).is_err());
        assert_eq!(r.intersects_run(row(FrostFace::NegZ, 0, 64)), Some(false));
        assert_eq!(r.first_uncovered_in_run(row(FrostFace::PosZ, 4, 12)), Ok(None));
        let region = ClearSquare { face: f, x: 2, y: 0, span: 2 }; // Morton 4..8
        assert_eq!(r.run_for_square(region), Some(row(f, 4, 8)));
        assert_eq!(r.intersects_square(region), Some(true));
        assert_eq!(r.first_uncovered_in_square(region), Ok(None));
        let region = ClearSquare { face: f, x: 0, y: 2, span: 2 }; // Morton 8..12
        assert_eq!(r.run_for_square(region), Some(row(f, 8, 12)));
        assert_eq!(r.intersects_square(region), Some(true));
        assert_eq!(r.first_uncovered_in_square(region), Ok(Some(key(f, 8))));
        assert_eq!(r.run_for_square(ClearSquare { x: 1, ..region }), None);
        assert!(r.first_uncovered_in_square(ClearSquare { span: 0, ..region }).is_err());
        for code in 0..64 {
            assert_eq!(r.code_for(r.key_for(f, code).unwrap()), Some(code));
        }
        assert_eq!(r.key_for(f, 64), None);
        assert_eq!(r.code_for(FrostTileKey { face: f, x: 0, y: 8 }), None);
    }

    #[test]
    fn full_planet_has_six_runs_and_six_aligned_squares() {
        for side in [8192, 16384, MAX_TILE_SIDE] {
        let end = u64::from(side) * u64::from(side);
        let mut r = ClearRuns::new(side).unwrap();
        let hole = key(FrostFace::NegZ, end - 1);
        for face in FrostFace::ALL {
            let limit = if face == hole.face { end - 1 } else { end };
            r.insert_run(row(face, 0, limit)).unwrap();
        }
        assert_eq!(r.tile_count(), 6 * end - 1);
        assert_eq!(r.run_count(), 6);
        assert_eq!(r.first_uncovered_from(None).unwrap(), Some(hole));
        assert!(r.insert_tile(hole).unwrap());
        assert_eq!(r.tile_count(), 6 * end);
        assert_eq!(r.key_for(hole.face, end), None);
        assert_eq!(r.key_for(hole.face, end - 1), Some(hole));
        if side == MAX_TILE_SIDE { assert_eq!(end, 1u64 << 32); }
        assert_eq!(r.first_uncovered_from(None).unwrap(), None);
        assert_eq!(r.first_uncovered_from(Some(hole)).unwrap(), None);
        assert_eq!(r.squares().collect::<Vec<_>>(), FrostFace::ALL.map(|face| ClearSquare {
            face, x: 0, y: 0, span: side
        }));
        let original = r.rows().collect::<Vec<_>>();
        let restored = ClearRuns::restore(side, &original, 6).unwrap();
        assert_eq!(restored.rows().collect::<Vec<_>>(), original);
        }
    }
}
