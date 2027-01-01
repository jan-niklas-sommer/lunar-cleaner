use super::{ChunkId, ChunkMeshRequest, Entity, PendingSnowRefinement, SnowCandidate};
use crate::{streaming::ChunkEdge,global_frost_render::GlobalFrostOuterSeam};
use bevy::prelude::Mesh;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use crate::forest_perf_probe::{self,TracePulseId,TraceJob,TracePulseStage};

// A diagnostic-only receipt association, bounded to current live rows. It
// carries the exact active Earth parent/request and actual local frontier,
// never a guessed latest input or a second history/authority.
const TRACE_LIVE_ROWS_CAP:usize=1024;
#[derive(Clone,Copy)]
struct TraceSnowRow<P>{parent:Entity,request:ChunkMeshRequest,frontier:u64,pulse:P}
struct TraceSnowRows<P>{rows:BTreeMap<ChunkId,TraceSnowRow<P>>}
impl<P:Copy> Default for TraceSnowRows<P>{fn default()->Self{Self{rows:BTreeMap::new()}}}
impl<P:Copy> TraceSnowRows<P>{
    fn record(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64,pulse:P){
        if frontier==0{return;}
        if !self.rows.contains_key(&id)&&self.rows.len()>=TRACE_LIVE_ROWS_CAP{return;}
        self.rows.insert(id,TraceSnowRow{parent,request,frontier,pulse});
    }
    fn pulse_for(&self,key:SnowJobKey)->Option<P>{
        if key.staged{return None;}
        self.rows.get(&key.id).filter(|r|r.parent==key.parent&&r.request==key.request&&r.frontier==key.frontier).map(|r|r.pulse)
    }
    fn published(&mut self,key:SnowJobKey){
        if self.pulse_for(key).is_some(){self.rows.remove(&key.id);}
    }
    fn retain(&mut self,mut live:impl FnMut(ChunkId,Entity,ChunkMeshRequest,u64)->bool){
        self.rows.retain(|&id,r|live(id,r.parent,r.request,r.frontier));
    }
}
/// Real live associations are created only after the actual dirty receipt
/// routes successfully. Generic implementation permits isolated pure tests.
pub(super) struct TraceSnowPending(TraceSnowRows<TracePulseId>);
impl Default for TraceSnowPending{fn default()->Self{Self(TraceSnowRows::default())}}
impl TraceSnowPending{
    pub(super) fn record(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64,pulse:TracePulseId){self.0.record(id,parent,request,frontier,pulse);}
    pub(super) fn pulse_for(&self,key:SnowJobKey)->Option<TracePulseId>{self.0.pulse_for(key)}
    pub(super) fn published(&mut self,key:SnowJobKey){self.0.published(key);}
    pub(super) fn retain(&mut self,live:impl FnMut(ChunkId,Entity,ChunkMeshRequest,u64)->bool){self.0.retain(live);}
}


/// A completion from a retired source, lane, parent or local receipt can
/// never grant an asset/visibility permit. Camera heading and rebasing are
/// intentionally not identities: the exact mesh is chunk-local.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SnowJobKey {
    pub(super) epoch: u64,
    pub(super) staged: bool,
    pub(super) id: ChunkId,
    pub(super) parent: Entity,
    pub(super) request: ChunkMeshRequest,
    pub(super) frontier: u64,
}
impl SnowJobKey {
    pub(super) fn same_row(
        self,
        epoch: u64,
        active: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        staged: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
    ) -> bool {
        self.epoch == epoch
            && (if self.staged { staged } else { active }).get(&self.id)
                == Some(&(self.parent, self.request))
    }
    pub(super) fn current(
        self,
        epoch: u64,
        active: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        staged: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        frontier: u64,
        active_pending: bool,
    ) -> bool {
        self.same_row(epoch, active, staged)
            && frontier == self.frontier
            && (!self.staged || !active_pending)
    }
}

// A single bounded reciprocal active seam. Both row keys and edges are
// captured before detached work; no independently publishable group member.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct SnowPairKey {
    pub rows:[SnowJobKey;2],
    pub edges:[ChunkEdge;2],
}
impl SnowPairKey {
    pub fn current(self,epoch:u64,active:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
        staged:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,mut frontier:impl FnMut(ChunkId)->(u64,bool))->bool{
        self.rows[0].id!=self.rows[1].id&&self.rows.into_iter().all(|key|{
            let (f,pending)=frontier(key.id);!key.staged&&pending&&key.current(epoch,active,staged,f,true)
        })
    }
}
pub(super) struct SnowPairReady {
    pub mesh:Option<Mesh>,
    pub refined:Vec<usize>,
    pub seam:GlobalFrostOuterSeam,
}
pub(super) struct SnowPairResult {
    pub key:SnowPairKey,
    pub retry:[PendingSnowRefinement;2],
    pub candidate:Result<[SnowPairReady;2],String>,
}
pub(super) struct SnowAsyncResult {
    pub(super) key: SnowJobKey,
    pub(super) candidate: Result<SnowCandidate, String>,
    pub(super) retry: PendingSnowRefinement,
    pub(super) trace_pulse: Option<TracePulseId>,
    pub(super) trace_job: Option<TraceJob>,
    worker: Duration,
    submitted: Instant,
    snapshot: Duration,
}
impl SnowAsyncResult {
    pub(super) fn report(&self, current: bool) {
        if let Ok(SnowCandidate::DeferredPaged(detail,proof))=&self.candidate {
            // Deliberately independent of generic timing logging. Stale
            // detached results are labelled and can never become permits.
            bevy::log::info!("E247_SNOW_PAGE_OVERFLOW_DIAGNOSTIC id={:?} frontier={} current={} selected={} staged={} scanned_cells={} vertices={} indices={} payload_bytes={} witness_bytes={} peak_held_cpu_bytes={} outer_required={} local_group_complete={} private_assets_remaining={} elapsed_us={} published=false status={:?} monolithic={:?}",
                self.key.id,self.key.frontier,current,proof.selected,proof.staged,proof.scanned_cells,proof.vertices,proof.indices,proof.mesh_payload_bytes,proof.witness_bytes,proof.peak_held_cpu_bytes,proof.outer_required,proof.local_group_complete,proof.private_assets_remaining,proof.elapsed_us,proof.status,detail.detail);
        }
        if profile_enabled() {
            let (outcome, vertices, indices, refined) = match &self.candidate {
                Ok(SnowCandidate::Ready(mesh, refined)) => (
                    "ready",
                    mesh.as_ref().map_or(0, |m| m.count_vertices()),
                    mesh.as_ref()
                        .and_then(|m| m.indices())
                        .map_or(0, |i| i.len()),
                    refined.len(),
                ),
                Ok(SnowCandidate::Deferred(_)|SnowCandidate::DeferredPaged(..)) => ("deferred", 0, 0, 0),
                Err(_) => ("error", 0, 0, 0),
            };
            bevy::log::info!(
                "E247_SNOW_ASYNC_RESULT id={:?} staged={} frontier={} current={} outcome={} snapshot_us={} worker_us={} wall_us={} cache_bytes={} vertices={} indices={} refined={}",
                self.key.id,
                self.key.staged,
                self.key.frontier,
                current,
                outcome,
                self.snapshot.as_micros(),
                self.worker.as_micros(),
                self.submitted.elapsed().as_micros(),
                self.retry.cache.allocated_payload_bytes(),
                vertices,
                indices,
                refined,
            );
        }
    }
}

fn profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("FOREST_SNOW_PROFILE").as_deref() == Ok("1"))
}

/// A single physical task even across reset. Invalidation does not drop a
/// running synchronous CPU closure then accidentally start another one.
/// No historical snapshot queue, no extra runtime, no blocking join.
#[derive(Default)]
pub(super) struct SnowAsync {
    epoch: u64,
    task: Option<Task<SnowAsyncResult>>,
    pair_task:Option<Task<SnowPairResult>>,
    opened:BTreeMap<ChunkId,(ChunkId,ChunkEdge)>,
}
impl SnowAsync {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()||self.pair_task.is_some()
    }

    pub(super) fn page_overflow_diagnostic_enabled()->bool {
        if cfg!(feature="shipping"){return false;}
        static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        *ENABLED.get_or_init(||std::env::var("FOREST_SNOW_PAGES").as_deref()==Ok("overflow-probe"))
    }

    pub(super) fn enabled() -> bool {
        // Opt-out for exact same-build benchmarking; legacy/mask/proof
        // owners are independently gated by the caller.
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var("FOREST_SNOW_ASYNC").as_deref() != Ok("0"))
            && AsyncComputeTaskPool::try_get().is_some()
    }

    pub(super) fn submit(
        &mut self,
        key: SnowJobKey,
        snapshot: Duration,
        mut retry: PendingSnowRefinement,
        trace_pulse: Option<TracePulseId>,
        work: impl FnOnce(&mut PendingSnowRefinement) -> Result<SnowCandidate, String> + Send + 'static,
    ) {
        assert!(!self.busy() && key.epoch == self.epoch);
        let submitted = Instant::now();
        // Exact admission boundary, not candidate selection. None keeps the
        // ordinary path and unbound jobs completely free of trace allocations.
        let trace_job=forest_perf_probe::trace_enqueue(trace_pulse,key.frontier);
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            if trace_job.is_some(){forest_perf_probe::trace_pulse(trace_pulse,TracePulseStage::WorkerBegin,trace_job);}
            let start = Instant::now();
            let candidate =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                      // Real synchronous CPU work on this worker thread only;
                      // never hold an entered span across an await or queue wait.
                      #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
                      let _game_cpu_span = forest_perf_probe::trace_markers_enabled().then(||
                          bevy::log::info_span!(target: "forest_planet_global_play", "game_snow_worker_compute").entered());
                      work(&mut retry)
                  }))
                    .unwrap_or_else(|_| {
                        // A current failed worker follows the exact existing
                        // fatal visual path; a superseded failure stays stale.
                        retry.cache.clear();
                        Err("detached exact snow build panicked".into())
                    });
            let worker=start.elapsed();
            if trace_job.is_some(){forest_perf_probe::trace_pulse(trace_pulse,TracePulseStage::WorkerEnd,trace_job);}
            SnowAsyncResult {
                key,
                candidate,
                retry,
                trace_pulse,
                trace_job,
                worker,
                submitted,
                snapshot,
            }
        }));
    }

    pub(super) fn submit_pair(&mut self,key:SnowPairKey,mut retry:[PendingSnowRefinement;2],
        work:impl FnOnce(&mut[PendingSnowRefinement;2])->Result<[SnowPairReady;2],String>+Send+'static){
        assert!(!self.busy()&&key.rows.iter().all(|r|r.epoch==self.epoch&&!r.staged));
        self.pair_task=Some(AsyncComputeTaskPool::get().spawn(async move{
            let candidate=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||work(&mut retry)))
                .unwrap_or_else(|_|{for r in &mut retry{r.cache.clear();}Err("detached active snow seam pair panicked".into())});
            SnowPairResult{key,retry,candidate}
        }));
    }
    pub(super) fn poll_pair(&mut self)->Option<SnowPairResult>{
        let result=block_on(poll_once(self.pair_task.as_mut()?));
        if result.is_some(){self.pair_task=None;}
        result
    }
    pub(super) fn opened_edge(&self,id:ChunkId)->Option<(ChunkId,ChunkEdge)>{self.opened.get(&id).copied()}
    pub(super) fn has_open_edge(&self,id:ChunkId)->bool{self.opened.contains_key(&id)}
    pub(super) fn mark_open_pair(&mut self,key:SnowPairKey){
        for i in 0..2{self.opened.insert(key.rows[i].id,(key.rows[1-i].id,key.edges[i]));}
    }
    pub(super) fn retain_open_pairs(&mut self,active:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>){
        self.opened.retain(|id,(other,_)|active.contains_key(id)||active.contains_key(other));
    }
    pub(super) fn clear_open_pairs(&mut self){self.opened.clear();}

    pub(super) fn poll(&mut self) -> Option<SnowAsyncResult> {
        // Identical nonblocking poll_once pattern as the existing ambient
        // life BVH worker. poll_once resolves after one poll, never waits for
        // the CPU job to finish.
        let result = block_on(poll_once(self.task.as_mut()?));
        if result.is_some() {
            self.task = None;
        }
        result
    }

    pub(super) fn invalidate(&mut self) {
        self.epoch = self
            .epoch
            .checked_add(1)
            .expect("snow source epoch exhausted");
        // Preserve the one physical running slot until genuinely finished.
        if let Some(result) = self.poll() {
            result.report(false);
        }
        let _=self.poll_pair();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preview_streaming_mesh::ChunkMeshSpec,
        streaming::{ChunkLod, ChunkTicket},
    };

    fn request(id: ChunkId, epoch: u64, generation: u64, segments: u16) -> ChunkMeshRequest {
        ChunkMeshRequest {
            ticket: ChunkTicket {
                chunk: id,
                stream_epoch: epoch,
                generation,
            },
            spec: ChunkMeshSpec {
                id,
                grid_side: 8,
                lod: ChunkLod::Near,
                segments,
                edge_segments: [8; 4],
            },
        }
    }
    #[test]
    fn reciprocal_active_pair_is_current_only_as_one_group(){
        let a=ChunkId(1);let b=ChunkId(2);let parent=Entity::PLACEHOLDER;
        let ar=request(a,1,1,32);let br=request(b,1,2,32);
        let active=BTreeMap::from([(a,(parent,ar)),(b,(parent,br))]);
        let staged=BTreeMap::new();
        let key=SnowPairKey{rows:[SnowJobKey{epoch:3,staged:false,id:a,parent,request:ar,frontier:5},
            SnowJobKey{epoch:3,staged:false,id:b,parent,request:br,frontier:7}],edges:[ChunkEdge::UMin,ChunkEdge::UMax]};
        let current=|id|if id==a{(5,true)}else{(7,true)};
        assert!(key.current(3,&active,&staged,current));
        assert!(!key.current(4,&active,&staged,current));
        assert!(!key.current(3,&active,&staged,|id|if id==a{(6,true)}else{(7,true)}));
        assert!(!key.current(3,&active,&staged,|id|if id==a{(5,true)}else{(7,false)}));
        let mut missing=active.clone();missing.remove(&b);
        assert!(!key.current(3,&missing,&staged,current));
        let mut replaced=active.clone();replaced.insert(b,(parent,request(b,1,3,32)));
        assert!(!key.current(3,&replaced,&staged,current));
        let mut scheduler=SnowAsync::default();scheduler.mark_open_pair(key);
        assert_eq!(scheduler.opened_edge(a),Some((b,ChunkEdge::UMin)));
        scheduler.retain_open_pairs(&missing);assert!(scheduler.has_open_edge(b));
        scheduler.retain_open_pairs(&BTreeMap::new());assert!(!scheduler.has_open_edge(a)&&!scheduler.has_open_edge(b));
    }

    #[test]
    fn trace_receipt_binding_rejects_staged_replaced_parent_ticket_and_frontier(){
        let id=ChunkId(1);let parent=Entity::PLACEHOLDER;let old=request(id,1,1,16);
        let mut rows=TraceSnowRows::<u64>::default();
        let key=SnowJobKey{epoch:1,staged:false,id,parent,request:old,frontier:5};
        rows.record(id,parent,old,0,9);assert!(rows.pulse_for(key).is_none());
        rows.record(id,parent,old,5,11);assert_eq!(rows.pulse_for(key),Some(11));
        assert_eq!(rows.pulse_for(SnowJobKey{staged:true,..key}),None);
        assert_eq!(rows.pulse_for(SnowJobKey{frontier:6,..key}),None);
        assert_eq!(rows.pulse_for(SnowJobKey{request:request(id,1,2,16),..key}),None);
        let different=bevy::prelude::World::new().spawn_empty().id();
        assert_eq!(rows.pulse_for(SnowJobKey{parent:different,..key}),None);
        // A genuine newer local receipt supersedes the older exact frontier.
        rows.record(id,parent,old,6,12);
        rows.published(key);assert_eq!(rows.pulse_for(SnowJobKey{frontier:6,..key}),Some(12));
        rows.published(SnowJobKey{frontier:6,..key});assert!(rows.rows.is_empty());
    }
    #[test]
    fn trace_live_rows_are_bounded_and_pruned_without_authority(){
        let mut rows=TraceSnowRows::<u64>::default();let parent=Entity::PLACEHOLDER;
        for i in 0..(TRACE_LIVE_ROWS_CAP as u32+10){let id=ChunkId(i);rows.record(id,parent,request(id,1,1,16),3,11);}
        assert_eq!(rows.rows.len(),TRACE_LIVE_ROWS_CAP);
        rows.retain(|id,_,_,frontier|id==ChunkId(0)&&frontier==3);
        assert_eq!(rows.rows.len(),1);
        let id=ChunkId(2000);rows.record(id,parent,request(id,1,1,16),4,42);
        assert_eq!(rows.rows.len(),2);
    }
    #[test]
    fn completion_requires_source_parent_lane_ticket_and_local_frontier() {
        let id = ChunkId(1);
        let old = request(id, 1, 1, 16);
        let parent = Entity::PLACEHOLDER;
        let key = SnowJobKey {
            epoch: 7,
            staged: false,
            id,
            parent,
            request: old,
            frontier: 5,
        };
        let empty = BTreeMap::new();
        let mut active = BTreeMap::from([(id, (parent, old))]);
        assert!(key.current(7, &active, &empty, 5, true));
        assert!(!key.current(8, &active, &empty, 5, true));
        assert!(!key.current(7, &active, &empty, 6, true));
        assert!(!key.current(7, &empty, &active, 5, true));
        active.insert(id, (parent, request(id, 2, 1, 16)));
        assert!(!key.current(7, &active, &empty, 5, true));
        active.insert(id, (parent, request(id, 1, 2, 16)));
        assert!(!key.current(7, &active, &empty, 5, true));
        active.insert(id, (parent, request(id, 1, 1, 32)));
        assert!(!key.current(7, &active, &empty, 5, true));
        let mut altered = old;
        altered.spec.edge_segments[0] = 4;
        active.insert(id, (parent, altered));
        assert!(!key.current(7, &active, &empty, 5, true));
        let different_parent = bevy::prelude::World::new().spawn_empty().id();
        active.insert(id, (different_parent, old));
        assert!(!key.current(7, &active, &empty, 5, true));
        let staged = SnowJobKey {
            staged: true,
            ..key
        };
        let wanted = BTreeMap::from([(id, (parent, old))]);
        assert!(staged.current(7, &empty, &wanted, 5, false));
        // Active dirty row retains priority even if the staged result arrived.
        assert!(!staged.current(7, &empty, &wanted, 5, true));
        assert!(!staged.current(7, &empty, &wanted, 6, false));
    }

    #[test]
    fn unrelated_receipts_keep_a_current_job_and_local_receipts_retire_it() {
        let id = ChunkId(1);
        let parent = Entity::PLACEHOLDER;
        let request = request(id, 1, 1, 16);
        let mut pending = crate::forest_snow_work_plan::SnowDirtyQueue::default();
        pending.receipt([id]).unwrap();
        let wanted = BTreeMap::from([(id, (parent, request))]);
        let key = SnowJobKey {
            epoch: 1,
            staged: false,
            id,
            parent,
            request,
            frontier: pending.frontier(id),
        };
        pending.receipt([ChunkId(2)]).unwrap();
        assert!(key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
        pending.receipt([id]).unwrap();
        assert!(!key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
        assert!(key.same_row(1, &wanted, &BTreeMap::new())); // cache only, never mesh
        pending.clear();
        pending.receipt([id]).unwrap();
        assert!(!key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
    }

    #[test]
    fn pinned_compact_view_survives_actual_authoritative_thaw_unchanged() {
        use crate::thaw::{FINE_FACE_RESOLUTION, FrostSurface};
        use bevy::math::DVec3;
        let mut live = FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap();
        let view = live.clone();
        let delta = live
            .apply_budgeted_disc(DVec3::Z, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        assert!(delta.changed_cells > 0);
        assert!(live.stored_tiles() > 0);
        assert_eq!(view.stored_tiles(), 0);
        assert_eq!(view.thawed_area_m2(), 0.);
    }

    #[test]
    fn invalidation_retires_slot_without_starting_another_physical_worker() {
        use bevy::tasks::TaskPool;
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let mut scheduler = SnowAsync::default();
        let id = ChunkId(1);
        let parent = Entity::PLACEHOLDER;
        let request = request(id, 1, 1, 16);
        let key = SnowJobKey {
            epoch: scheduler.epoch(),
            staged: false,
            id,
            parent,
            request,
            frontier: 1,
        };
        let retry = PendingSnowRefinement::take(None, parent, request, 1);
        let (send, receive) = std::sync::mpsc::channel();
        scheduler.submit(key, Duration::ZERO, retry, None, move |_| {
            receive
                .recv_timeout(Duration::from_secs(2))
                .map_err(|e| e.to_string())?;
            Ok(SnowCandidate::Ready(None, Vec::new()))
        });
        scheduler.invalidate();
        assert_ne!(scheduler.epoch(), key.epoch);
        assert!(scheduler.busy()); // no-drop/no-replacement while old closure waits
        send.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let result = loop {
            if let Some(result) = scheduler.poll() {
                break result;
            }
            assert!(
                Instant::now() < deadline,
                "detached test worker did not finish"
            );
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(!scheduler.busy());
        assert!(matches!(
            result.candidate,
            Ok(SnowCandidate::Ready(None, _))
        ));
        assert_ne!(result.key.epoch, scheduler.epoch());
    }
}
