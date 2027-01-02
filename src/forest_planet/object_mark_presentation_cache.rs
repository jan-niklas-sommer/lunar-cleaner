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
    fn visit_marks_for_id(&self,id:DecorId,visit:&mut dyn FnMut(ObjectMarkEntry))->bool {
        self.source.visit_marks_for_id(id,visit)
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

// One presentation frontier for the actual native object scene. The owner clears it at
// role/replacement/unavailable boundaries. Consumers borrow via short-lived Arc leases
// only while syncing; no read lock, retained old-world snapshots, or cloned native meshes.
#[derive(Default)]
pub(crate) struct NativeRows {
    pub(crate) stamp:Option<ObjectPresentationStamp>,
    // IDs follow the native resident set, not hit history; offscreen marks stay in authority.
    roster:Vec<DecorId>,
    next_roster:Vec<DecorId>,
    pub(crate) rows:BTreeMap<DecorId,Vec<ObjectMarkEntry>>,
    pub(crate) vegetation:BTreeMap<DecorId,Vec<(bevy::math::Vec3,f32)>>,
    pub(crate) versions:Versions,
    changes:BTreeMap<DecorId,LocalChange>,
}
#[derive(Clone,Copy)]
pub(crate) struct LocalChange {
    // All endpoints needed for correctness: the source consumed this exact group version
    // and the new footprint includes both old and new row supports, even on replacement.
    pub(crate) previous:Option<ObjectPresentationStamp>,
    pub(crate) lo:bevy::math::Vec3,
    pub(crate) hi:bevy::math::Vec3,
}
impl LocalChange {
    pub(crate) fn touches(&self,lo:bevy::math::Vec3,hi:bevy::math::Vec3)->bool {
        (self.lo.cmple(hi)&self.hi.cmpge(lo)).all()
    }
    fn include(&mut self,row:&ObjectMarkEntry){
        let ext=super::object_frost_marks::coat_radius(row.radius_m)+bevy::math::Vec3::splat(super::OBJECT_COVER_PAD_M);
        self.lo=self.lo.min(row.point_m-ext); self.hi=self.hi.max(row.point_m+ext);
    }
}
impl NativeRows {
    pub(crate) fn changed_from(&self,id:DecorId,applied:Option<ObjectPresentationStamp>)->Option<LocalChange>{
        self.changes.get(&id).copied().filter(|c|c.previous==applied)
    }
    fn baseline_id(&mut self,source:&dyn ConfirmedObjectFrostRead,id:DecorId,stamp:ObjectPresentationStamp)->bool {
        let mut next=Vec::new(); let mut valid=true;
        if !source.visit_marks_for_id(id,&mut |m|{if m.id==id {next.push(m);} else {valid=false;}})
            || !valid {return false;}
        if next.is_empty() {
            self.versions.remove(&id); self.rows.remove(&id); self.vegetation.remove(&id);
        } else if self.rows.get(&id)!=Some(&next) {
            if matches!(id,DecorId::Vegetation(_)){
                self.vegetation.insert(id,next.iter().map(|m|(m.point_m,m.radius_m)).collect());
            }
            self.versions.insert(id,stamp); self.rows.insert(id,next);
        }
        true
    }
    // Roster source is the sorted DecorId BTreeMap in GlobalDecorRuntime; tolerate
    // arbitrary incoming order without a per-frame sort in the normal case.
    fn advance(&mut self,source:&dyn ConfirmedObjectFrostRead,stamp:ObjectPresentationStamp,
        ids:impl IntoIterator<Item=DecorId>)->bool {
        self.next_roster.clear();
        self.next_roster.extend(ids.into_iter().filter(|id|!matches!(id,DecorId::Road(_))));
        if !self.next_roster.windows(2).all(|p|p[0]<p[1]){
            self.next_roster.sort_unstable(); self.next_roster.dedup();
        }
        let same_roster=self.next_roster==self.roster;
        let old=self.stamp;
        if old==Some(stamp)&&same_roster {return true;}
        if old!=Some(stamp) {self.changes.clear();}
        let next=std::mem::take(&mut self.next_roster);
        let previous=std::mem::replace(&mut self.roster,next);
        // No work for persistent IDs on pure camera/rebase/LOD changes.
        if !same_roster {
            for id in previous.iter().filter(|id|self.roster.binary_search(id).is_err()){
                self.rows.remove(id); self.vegetation.remove(id); self.versions.remove(id);self.changes.remove(id);
            }
        }
        let mut complete=old==Some(stamp);
        if let Some(old)=old.filter(|o|!stamp.replaces(*o)&&o.revision<stamp.revision) {
            let mut ok=true;
            let end=source.visit_mark_deltas_since(old.revision,&mut |i,m|{
                if !ok||previous.binary_search(&m.id).is_err()||self.roster.binary_search(&m.id).is_err(){return;}
                let id=m.id;
                let group=self.rows.entry(id).or_default();
                if i>group.len(){ok=false;return;}
                let changed=self.changes.entry(id).or_insert_with(||LocalChange{
                    previous:self.versions.get(&id).copied(),
                    lo:bevy::math::Vec3::splat(f32::INFINITY),hi:bevy::math::Vec3::splat(f32::NEG_INFINITY)});
                if let Some(prior)=group.get(i){changed.include(prior);}
                changed.include(&m);
                if matches!(id,DecorId::Vegetation(_)){
                    let v=self.vegetation.entry(id).or_default(); let row=(m.point_m,m.radius_m);
                    if i==v.len(){v.push(row);}else if let Some(slot)=v.get_mut(i){*slot=row;}else{ok=false;return;}
                }
                if i==group.len(){group.push(m);}else{group[i]=m;}
                self.versions.insert(id,stamp);
            });
            complete=ok&&end==Some(stamp.revision);
        }
        if !complete {
            // Journal gaps, changed binding and cold loads never use partial deltas.
            // A partial callback may have mutated a prefix even when the reader returned
            // None/invalid. Reconstruct the genuine complete resident projection.
            self.rows.clear();self.versions.clear();self.vegetation.clear();self.changes.clear();
        }
        if !complete||!same_roster {
            for i in 0..self.roster.len(){
                let id=self.roster[i];
                if (!complete||previous.binary_search(&id).is_err())&&!self.baseline_id(source,id,stamp){return false;}
            }
        }
        self.next_roster=previous;
        self.stamp=Some(stamp);
        source.presentation_stamp()==Some(stamp)
    }
}
#[derive(bevy::prelude::Resource,Default)]
pub(crate) struct NativeMarkFrontier(std::sync::Arc<NativeRows>);
pub(crate) fn native_rows(world:&bevy::prelude::World,stamp:ObjectPresentationStamp)->Option<std::sync::Arc<NativeRows>> {
    world.get_resource::<NativeMarkFrontier>().filter(|v|v.0.stamp==Some(stamp)).map(|v|v.0.clone())
}
pub(crate) fn prepare_native(world:&mut bevy::prelude::World,source:&dyn ConfirmedObjectFrostRead,
    ids:impl IntoIterator<Item=DecorId>,reset:bool)->bool {
    let Some(stamp)=source.presentation_stamp() else{world.remove_resource::<NativeMarkFrontier>();return false;};
    if reset{world.remove_resource::<NativeMarkFrontier>();}
    world.init_resource::<NativeMarkFrontier>();
    let mut slot=world.resource_mut::<NativeMarkFrontier>();
    // No clone of the entire world if some reader incorrectly retained its lease.
    let result=std::sync::Arc::get_mut(&mut slot.0).is_some_and(|view|view.advance(source,stamp,ids));
    drop(slot);
    if !result{world.remove_resource::<NativeMarkFrontier>();}
    result
}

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
    fn resident_frontier_admits_by_id_reuses_leases_and_discards_on_bad_or_missing_history() {
        struct Indexed {
            stamp:ObjectPresentationStamp,rows:Vec<ObjectMarkEntry>,delta:Option<Vec<(usize,ObjectMarkEntry)>>,
            reads:Cell<usize>, suffixes:Cell<usize>,
        }
        impl ConfirmedObjectFrostRead for Indexed{
            fn revision(&self)->u64{self.stamp.revision}
            fn scalar_at(&self,_:&ObjectFrostSite)->Option<u8>{None}
            fn presentation_stamp(&self)->Option<ObjectPresentationStamp>{Some(self.stamp)}
            fn visit_marks(&self,_:&mut dyn FnMut(ObjectMarkEntry))->bool{panic!("not a per-resident baseline")}
            fn visit_marks_for_id(&self,id:DecorId,f:&mut dyn FnMut(ObjectMarkEntry))->bool{
                self.reads.set(self.reads.get()+1);
                self.rows.iter().filter(|r|r.id==id).cloned().for_each(f);true
            }
            fn visit_mark_deltas_since(&self,_:u64,f:&mut dyn FnMut(usize,ObjectMarkEntry))->Option<u64>{
                self.suffixes.set(self.suffixes.get()+1);
                for (i,m) in self.delta.as_ref()?{f(*i,m.clone());}Some(self.revision())
            }
        }
        let a=row(1,1.,1.);let b=row(2,2.,1.);let far=row(3,30.,1.);
        let mut src=Indexed{stamp:stamp(1),rows:vec![a.clone(),b.clone(),far.clone()],delta:None,
            reads:Cell::new(0),suffixes:Cell::new(0)};
        let mut w=bevy::prelude::World::new();
        assert!(prepare_native(&mut w,&src,[a.id,b.id],true));
        assert!(prepare_native(&mut w,&src,[b.id,a.id,a.id],false));
        assert_eq!((src.reads.get(),src.suffixes.get()),(2,0));
        let grown=row(1,1.,1.2);src.rows[0]=grown.clone();src.stamp=stamp(2);
        src.delta=Some(vec![(0,grown.clone()),(0,far.clone())]);
        assert!(prepare_native(&mut w,&src,[a.id,b.id],false));
        {
            let v=native_rows(&w,stamp(2)).unwrap();
            assert_eq!(v.versions[&b.id],stamp(1));assert!(!v.rows.contains_key(&far.id));
            let bounds=v.changed_from(a.id,Some(stamp(1))).unwrap();
            assert!(bounds.touches(a.point_m,a.point_m));assert!(!bounds.touches(far.point_m,far.point_m));
            assert!(v.changed_from(a.id,Some(stamp(0))).is_none());
        }
        // Streaming alone neither requires a new mark revision nor evicts a saved mark.
        assert!(prepare_native(&mut w,&src,[b.id,far.id],false));
        assert_eq!((src.reads.get(),src.suffixes.get()),(3,1));
        assert!(!native_rows(&w,stamp(2)).unwrap().rows.contains_key(&a.id));
        src.stamp=stamp(3);src.delta=Some(vec![(7,b.clone())]);
        assert!(prepare_native(&mut w,&src,[far.id,b.id],false));
        let v=native_rows(&w,stamp(3)).unwrap();
        assert!(v.changed_from(b.id,Some(stamp(1))).is_none());
        assert_eq!(v.rows[&b.id],vec![b]);assert_eq!(src.reads.get(),5);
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
