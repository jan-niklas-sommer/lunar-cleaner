//! Incremental presentation of the existing confirmed object mark store (E343).
//! The frame adapter borrows one authority for exactly one native scene sync.
//! No world-global history, save state or speculative gameplay changes.
use super::{ConfirmedObjectFrostRead, ObjectFrostSite, ObjectMarkEntry, ObjectPresentationStamp, ObjectWetChange};
use crate::global_decor_stream::DecorId;
use std::{cell::OnceCell, collections::BTreeMap};

type Suffix = (u64, Vec<(usize, ObjectMarkEntry)>);
// Bound only the transient shared copy, never the canonical coverage.
const FRAME_CACHE_CAP: usize = 32768;
enum FrameCache<T> { Ready(T), Unavailable, Overflow }
pub(crate) struct FrameMarks<'a> {
    source: &'a dyn ConfirmedObjectFrostRead,
    full: OnceCell<FrameCache<Vec<ObjectMarkEntry>>>,
    suffix: OnceCell<(u64, FrameCache<Suffix>)>,
}

impl<'a> FrameMarks<'a> {
    pub(crate) fn new(source: &'a dyn ConfirmedObjectFrostRead) -> Self {
        Self { source, full: OnceCell::new(), suffix: OnceCell::new() }
    }
}

impl ConfirmedObjectFrostRead for FrameMarks<'_> {
    fn revision(&self) -> u64 { self.source.revision() }
    fn presentation_stamp(&self) -> Option<ObjectPresentationStamp> { self.source.presentation_stamp() }
    fn scalar_at(&self, site: &ObjectFrostSite) -> Option<u8> { self.source.scalar_at(site) }
    fn coverage_at(&self, site: &ObjectFrostSite) -> Option<f32> { self.source.coverage_at(site) }
    fn visit_wet_changes_since(&self, from: u64, visit: &mut dyn FnMut(&ObjectWetChange)) -> Option<u64> {
        self.source.visit_wet_changes_since(from, visit)
    }
    fn visit_marks(&self, visit: &mut dyn FnMut(ObjectMarkEntry)) -> bool {
        match self.full.get_or_init(|| {
            let mut rows = Vec::new();
            let mut overflow = false;
            let valid = self.source.visit_marks(&mut |m| {
                if rows.len() < FRAME_CACHE_CAP { rows.push(m); } else { overflow = true; }
            });
            if !valid { FrameCache::Unavailable } else if overflow { FrameCache::Overflow } else { FrameCache::Ready(rows) }
        }) {
            FrameCache::Ready(rows) => { rows.iter().cloned().for_each(visit); true }
            FrameCache::Unavailable => false,
            FrameCache::Overflow => self.source.visit_marks(visit),
        }
    }
    fn visit_mark_deltas_since(&self, from: u64, visit: &mut dyn FnMut(usize, ObjectMarkEntry)) -> Option<u64> {
        let (base, suffix) = self.suffix.get_or_init(|| {
            let mut rows = Vec::new();
            let mut overflow = false;
            let end = self.source.visit_mark_deltas_since(from, &mut |i,m| {
                if rows.len() < FRAME_CACHE_CAP { rows.push((i,m)); } else { overflow = true; }
            });
            (from, match end { None => FrameCache::Unavailable, Some(_) if overflow => FrameCache::Overflow, Some(end) => FrameCache::Ready((end,rows)) })
        });
        if *base != from { return self.source.visit_mark_deltas_since(from, visit); }
        match suffix {
            FrameCache::Ready((end, rows)) => { for (i,m) in rows { visit(*i,m.clone()); } Some(*end) }
            FrameCache::Unavailable => None,
            FrameCache::Overflow => self.source.visit_mark_deltas_since(from, visit),
        }
    }
}

pub(crate) type Versions = BTreeMap<DecorId, ObjectPresentationStamp>;

/// Shared frame reader already retains the one complete suffix. Downstream
/// coat owners only need the stable changed row indices, not a second copy
/// of the world ledger. None requires a genuine baseline diff.
pub(crate) type ChangedRows = BTreeMap<DecorId, Vec<usize>>;
pub(crate) fn changed_rows(
    source:&dyn ConfirmedObjectFrostRead, previous:Option<ObjectPresentationStamp>,
    stamp:ObjectPresentationStamp,
)->Option<ChangedRows> {
    let old=previous?;
    if old==stamp{return Some(ChangedRows::new());}
    if stamp.replaces(old)||stamp.revision<=old.revision{return None;}
    let mut changed=ChangedRows::new();
    let mut count=0usize;
    let mut overflow=false;
    let end=source.visit_mark_deltas_since(old.revision,&mut |i,m|{
        if count>=FRAME_CACHE_CAP {overflow=true;return;}
        count+=1;
        changed.entry(m.id).or_default().push(i);
    });
    if overflow||end!=Some(stamp.revision)||source.presentation_stamp()!=Some(stamp){return None;}
    for rows in changed.values_mut(){rows.sort_unstable();rows.dedup();}
    Some(changed)
}

/// Validate stable indexed appends before applying a suffix. A missing
/// append, shrink or index beyond the actual group uses a complete diff.
pub(crate) fn exact_group_indices(applied:&[ObjectMarkEntry], entries:&[ObjectMarkEntry],
    indices:&[usize])->bool {
    if applied.len()>entries.len(){return false;}
    let mut next=applied.len();
    let mut previous=None;
    for &i in indices{
        if previous.is_some_and(|p|p>=i)||i>=entries.len(){return false;}
        if i>=applied.len(){
            if i!=next{return false;}
            next+=1;
        }
        previous=Some(i);
    }
    next==entries.len()
}


/// Every accepted append/growth is addressed by its original stable row index.
/// Validate an unexpected gap by doing an actual full read, not by using a
/// partial projection. A false result must cause the owner to clear its state.
pub(crate) fn update_rows<T>(
    source: &dyn ConfirmedObjectFrostRead, previous: Option<ObjectPresentationStamp>, stamp: ObjectPresentationStamp,
    rows: &mut BTreeMap<DecorId, Vec<T>>, versions: &mut Versions,
    keep: impl Fn(DecorId) -> bool, project: impl Fn(ObjectMarkEntry) -> T,
) -> bool {
    if let Some(old) = previous.filter(|old| !stamp.replaces(*old) && old.revision < stamp.revision) {
        let mut valid = true;
        let end = source.visit_mark_deltas_since(old.revision, &mut |index,m| {
            if !keep(m.id) || !valid { return; }
            let id=m.id;
            let group=rows.entry(id).or_default();
            if index==group.len() { group.push(project(m)); }
            else if let Some(slot)=group.get_mut(index) { *slot=project(m); }
            else { valid=false; }
            versions.insert(id,stamp);
        });
        if valid && end==Some(stamp.revision) && source.presentation_stamp()==Some(stamp) { return true; }
    }
    rows.clear();
    versions.clear();
    source.visit_marks(&mut |m| {
        if keep(m.id) {
            versions.insert(m.id,stamp);
            rows.entry(m.id).or_default().push(project(m));
        }
    }) && source.presentation_stamp()==Some(stamp)
}

/// Icicles only need to know WHICH object changed; the real per-anchor scalar
/// comes straight from the reader. Never store a second copy of tree marks.
pub(crate) fn update_versions(
    source:&dyn ConfirmedObjectFrostRead, previous:Option<ObjectPresentationStamp>, stamp:ObjectPresentationStamp,
    versions:&mut Versions, keep:impl Fn(DecorId)->bool,
) -> bool {
    if let Some(old)=previous.filter(|old| !stamp.replaces(*old) && old.revision < stamp.revision) {
        let end=source.visit_mark_deltas_since(old.revision,&mut |_,m|{
            if keep(m.id) {versions.insert(m.id,stamp);}
        });
        if end==Some(stamp.revision) && source.presentation_stamp()==Some(stamp) {return true;}
    }
    versions.clear();
    source.visit_marks(&mut |m| { if keep(m.id) {versions.insert(m.id,stamp);} })
        && source.presentation_stamp()==Some(stamp)
}

impl super::DeformedObjectRestMap {
    /// Called only on an owned animated mesh immediately before the caller
    /// reinstalls its freshly validated map, within one exclusive world pass.
    pub(crate) fn take_frame_buffers(&mut self) -> (Vec<bevy::math::DVec3>, Vec<[f32;3]>, Vec<u32>) {
        (std::mem::take(&mut self.rest_model),std::mem::take(&mut self.live),std::mem::take(&mut self.triangles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec3;
    use crate::layout::VegetationId;
    use std::cell::Cell;
    struct Reader {
        full:Vec<ObjectMarkEntry>, changes:Option<Vec<(usize,ObjectMarkEntry)>>, scans:Cell<usize>, suffixes:Cell<usize>,
    }
    fn stamp(n:u64)->ObjectPresentationStamp{ObjectPresentationStamp{revision:n,generation:0}}
    impl ConfirmedObjectFrostRead for Reader {
        fn revision(&self)->u64{5}
        fn scalar_at(&self,_:&ObjectFrostSite)->Option<u8>{None}
        fn presentation_stamp(&self)->Option<ObjectPresentationStamp>{Some(stamp(5))}
        fn visit_marks(&self,v:&mut dyn FnMut(ObjectMarkEntry))->bool{
            self.scans.set(self.scans.get()+1);self.full.iter().cloned().for_each(v);true
        }
        fn visit_mark_deltas_since(&self,_:u64,v:&mut dyn FnMut(usize,ObjectMarkEntry))->Option<u64>{
            self.suffixes.set(self.suffixes.get()+1);for (i,m) in self.changes.as_ref()?{v(*i,m.clone());}Some(5)
        }
    }
    fn row(id:u64,x:f32,radius_m:f32)->ObjectMarkEntry {
        ObjectMarkEntry{id:DecorId::Vegetation(VegetationId(id)),point_m:Vec3::new(x,0.,0.),radius_m}
    }
    #[test]
    fn growth_append_and_shared_frame_suffix_preserve_untouched_version() {
        let a=row(1,1.,1.);let b=row(2,2.,1.);let grown=row(1,1.,2.);let new=row(1,3.,0.4);
        let source=Reader{full:vec![grown.clone(),new.clone(),b.clone()],changes:Some(vec![(0,grown.clone()),(1,new.clone())]),scans:Cell::new(0),suffixes:Cell::new(0)};
        let frame=FrameMarks::new(&source);
        let mut rows=BTreeMap::from([(a.id,vec![a.clone()]),(b.id,vec![b.clone()])]);
        let mut versions=Versions::from([(a.id,stamp(3)),(b.id,stamp(3))]);let mut other=versions.clone();
        assert!(update_rows(&frame,Some(stamp(3)),stamp(5),&mut rows,&mut versions,|_|true,|m|m));
        assert!(update_versions(&frame,Some(stamp(3)),stamp(5),&mut other,|_|true));
        assert_eq!(rows[&a.id],vec![grown,new]);assert_eq!(versions,other);assert_eq!(versions[&b.id],stamp(3));
        assert_eq!(source.scans.get(),0);assert_eq!(source.suffixes.get(),1);
    }
    #[test]
    fn gap_or_bad_index_discards_stale_projection_and_shares_baseline() {
        let a=row(1,1.,1.);let stale=row(2,2.,2.);
        for suffix in [None,Some(vec![(7,a.clone())])] {
            let source=Reader{full:vec![a.clone()],changes:suffix,scans:Cell::new(0),suffixes:Cell::new(0)};
            let frame=FrameMarks::new(&source);
            let mut rows=BTreeMap::from([(stale.id,vec![stale.clone()])]);let mut vers=Versions::from([(stale.id,stamp(2))]);
            assert!(update_rows(&frame,Some(stamp(2)),stamp(5),&mut rows,&mut vers,|_|true,|m|m));
            let mut other=Versions::new();assert!(update_versions(&frame,None,stamp(5),&mut other,|_|true));
            assert_eq!(rows.len(),1);assert_eq!(rows[&a.id],vec![a.clone()]);assert_eq!(other,vers);assert_eq!(source.scans.get(),1);
        }
    }
    #[test]
    fn coat_suffix_deduplicates_growth_and_rejects_missing_append_or_shrink() {
        let a=row(1,1.,1.);let grown=row(1,1.,2.);let b=row(1,2.,0.4);
        let source=Reader{full:vec![grown.clone(),b.clone()],
            changes:Some(vec![(0,a.clone()),(1,b.clone()),(0,grown.clone())]),
            scans:Cell::new(0),suffixes:Cell::new(0)};
        let frame=FrameMarks::new(&source);
        let map=changed_rows(&frame,Some(stamp(2)),stamp(5)).unwrap();
        assert_eq!(map[&a.id],vec![0,1]);
        assert!(exact_group_indices(&[a.clone()],&[grown.clone(),b.clone()],&map[&a.id]));
        assert!(!exact_group_indices(&[a.clone()],&[grown.clone(),b.clone()],&[0]));
        assert!(!exact_group_indices(&[a.clone()],&[grown.clone(),b.clone()],&[1,1]));
        assert!(!exact_group_indices(&[a,b],&[grown],&[0]));
        assert!(changed_rows(&frame,None,stamp(5)).is_none());
        assert_eq!(source.scans.get(),0);assert_eq!(source.suffixes.get(),1);
    }

}
