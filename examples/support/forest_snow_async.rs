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

// A bounded connected exact active seam group. The worker never grants a
// permit to an independent member; the main owner validates geometry and
// matches every row/frontier before atomic publication.
pub(super) const MAX_ACTIVE_SNOW_GROUP:usize=6;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct SnowGroupLink {
    pub rows:[ChunkId;2],
    pub edges:[ChunkEdge;2],
}
#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct SnowGroupKey {
    pub rows:Vec<SnowJobKey>,
    pub links:Vec<SnowGroupLink>,
}
impl SnowGroupKey {
    /// A valid bounded connected graph has unique actual row IDs and edge
    /// endpoints, with canonical ascending reciprocal same-face link order.
    /// Spatial adjacency itself is established by the central grid owner.
    fn valid_shape(&self)->bool{
        use std::collections::BTreeSet;
        use crate::streaming::{ChunkEdge::*,ChunkLod};
        let n=self.rows.len();
        if !(2..=MAX_ACTIVE_SNOW_GROUP).contains(&n)||self.links.len()<n-1||self.links.len()>2*n{return false;}
        let mut ids=BTreeSet::new();
        if self.rows.iter().any(|r|r.staged||r.request.ticket.chunk!=r.id||r.request.spec.id!=r.id
            ||r.request.spec.lod!=ChunkLod::Near||!ids.insert(r.id)){return false;}
        let mut endpoints=BTreeSet::new();let mut pairs=BTreeSet::new();
        for link in &self.links{
            let [a,b]=link.rows;let [ea,eb]=link.edges;
            if a>=b||!ids.contains(&a)||!ids.contains(&b)||!pairs.insert((a,b))
                ||!matches!((ea,eb),(UMin,UMax)|(UMax,UMin)|(VMin,VMax)|(VMax,VMin))
                ||!endpoints.insert((a,ea))||!endpoints.insert((b,eb)){return false;}
        }
        let mut reached=BTreeSet::from([self.rows[0].id]);
        for _ in 0..n{
            let old=reached.len();
            for link in &self.links{let [a,b]=link.rows;
                if reached.contains(&a)||reached.contains(&b){reached.insert(a);reached.insert(b);}
            }
            if reached.len()==old{break;}
        }
        reached.len()==n
    }
    pub fn current(&self,epoch:u64,active:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
        staged:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,mut frontier:impl FnMut(ChunkId)->(u64,bool))->bool{
        self.valid_shape()&&self.rows.iter().all(|&key|{
            let (f,pending)=frontier(key.id);pending&&key.current(epoch,active,staged,f,true)
        })
    }
}
pub(super) struct SnowGroupReady {
    pub mesh:Option<Mesh>,
    pub refined:Vec<usize>,
    pub seams:BTreeMap<ChunkEdge,GlobalFrostOuterSeam>,
}
pub(super) struct SnowGroupResult {
    pub key:SnowGroupKey,
    pub retry:Vec<PendingSnowRefinement>,
    pub candidate:Result<Vec<SnowGroupReady>,String>,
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
    group_task:Option<Task<SnowGroupResult>>,
    opened:BTreeMap<(ChunkId,ChunkEdge),ChunkId>,
}
impl SnowAsync {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()||self.group_task.is_some()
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

    pub(super) fn submit_group(&mut self,key:SnowGroupKey,mut retry:Vec<PendingSnowRefinement>,
        work:impl FnOnce(&mut[PendingSnowRefinement])->Result<Vec<SnowGroupReady>,String>+Send+'static){
        assert!(!self.busy()&&key.valid_shape()&&key.rows.len()==retry.len()
            &&key.rows.iter().zip(&retry).all(|(r,retry)|r.epoch==self.epoch&&r.parent==retry.parent
                &&r.request==retry.request&&r.frontier==retry.local_frontier));
        self.group_task=Some(AsyncComputeTaskPool::get().spawn(async move{
            let started=Instant::now();
            let candidate=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
                #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
                let _game_cpu_span=forest_perf_probe::trace_markers_enabled().then(||
                    bevy::log::info_span!(target:"forest_planet_global_play","game_snow_group_worker_compute").entered());
                work(&mut retry)
            })).unwrap_or_else(|_|{
                // Panic is not a request for additional graph edges. Clear
                // private expansion witnesses before the genuine error.
                for r in &mut retry{r.cache.clear();r.seam=Default::default();}
                Err("detached active snow seam group panicked".into())
            });
            let candidate=match candidate{
                Ok(rows) if rows.len()!=key.rows.len()=>{
                    for r in &mut retry{r.cache.clear();r.seam=Default::default();}
                    Err("detached active snow seam group returned wrong row count".into())
                },
                other=>other,
            };
            if profile_enabled(){bevy::log::info!("E247_SNOW_ASYNC_GROUP_RESULT rows={} links={} outcome={} worker_us={}",key.rows.len(),key.links.len(),if candidate.is_ok(){"ready"}else{"deferred_or_error"},started.elapsed().as_micros());}
            SnowGroupResult{key,retry,candidate}
        }));
    }
    pub(super) fn poll_group(&mut self)->Option<SnowGroupResult>{
        let result=block_on(poll_once(self.group_task.as_mut()?));
        if result.is_some(){self.group_task=None;}
        result
    }
    pub(super) fn opened_edges(&self,id:ChunkId)->Vec<(ChunkId,ChunkEdge)>{
        self.opened.range((id,ChunkEdge::UMin)..=(id,ChunkEdge::VMax)).map(|(&(_,edge),&peer)|(peer,edge)).collect()
    }
    pub(super) fn has_open_edge(&self,id:ChunkId)->bool{self.opened.range((id,ChunkEdge::UMin)..=(id,ChunkEdge::VMax)).next().is_some()}
    pub(super) fn mark_open_group(&mut self,key:&SnowGroupKey){
        assert!(key.valid_shape());
        // Never overwrite another already-published dependency. The exact
        // geometry owner includes all linked neighbours before publication.
        for link in &key.links{for i in 0..2{
            assert!(self.opened.get(&(link.rows[i],link.edges[i])).is_none_or(|peer|*peer==link.rows[1-i]));
        }}
        for link in &key.links{for i in 0..2{self.opened.insert((link.rows[i],link.edges[i]),link.rows[1-i]);}}
    }
    pub(super) fn retain_open_pairs(&mut self,active:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>){
        self.opened.retain(|(id,_),other|active.contains_key(id)||active.contains_key(other));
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
        let _=self.poll_group();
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
    fn group_three()->(SnowGroupKey,BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>){
        let parent=Entity::PLACEHOLDER;
        let rows=(1..=3).map(|id|{let id=ChunkId(id);SnowJobKey{epoch:3,staged:false,id,parent,request:request(id,1,1,32),frontier:u64::from(id.0)+4}}).collect::<Vec<_>>();
        let active=rows.iter().map(|r|(r.id,(r.parent,r.request))).collect();
        let links=vec![SnowGroupLink{rows:[ChunkId(1),ChunkId(2)],edges:[ChunkEdge::UMin,ChunkEdge::UMax]},
            SnowGroupLink{rows:[ChunkId(2),ChunkId(3)],edges:[ChunkEdge::VMin,ChunkEdge::VMax]}];
        (SnowGroupKey{rows,links},active)
    }
    #[test]
    fn reciprocal_connected_group_is_current_only_as_an_atomic_set(){
        let (key,active)=group_three();let a=ChunkId(1);let b=ChunkId(2);let c=ChunkId(3);
        let staged=BTreeMap::new();let current=|id:ChunkId|(u64::from(id.0)+4,true);
        assert!(key.current(3,&active,&staged,current));
        assert!(!key.current(4,&active,&staged,current));
        assert!(!key.current(3,&active,&staged,|id|if id==a{(6,true)}else{current(id)}));
        assert!(!key.current(3,&active,&staged,|id|if id==c{(7,false)}else{current(id)}));
        let mut missing=active.clone();missing.remove(&c);assert!(!key.current(3,&missing,&staged,current));
        let mut replaced=active.clone();replaced.insert(b,(Entity::PLACEHOLDER,request(b,1,3,32)));
        assert!(!key.current(3,&replaced,&staged,current));
        let mut scheduler=SnowAsync::default();scheduler.mark_open_group(&key);
        assert_eq!(scheduler.opened_edges(b),vec![(a,ChunkEdge::UMax),(c,ChunkEdge::VMin)]);
        scheduler.retain_open_pairs(&missing);assert!(scheduler.has_open_edge(c));
        scheduler.retain_open_pairs(&BTreeMap::new());assert!(!scheduler.has_open_edge(a)&&!scheduler.has_open_edge(b)&&!scheduler.has_open_edge(c));
    }
    #[test]
    fn group_shape_rejects_duplicate_endpoint_disconnected_and_excess_rows(){
        let (key,_)=group_three();assert!(key.valid_shape());
        let mut duplicate=key.clone();duplicate.rows.push(key.rows[0]);assert!(!duplicate.valid_shape());
        let mut disconnected=key.clone();disconnected.links.pop();assert!(!disconnected.valid_shape());
        let mut edge=key.clone();edge.links[1].edges=[ChunkEdge::UMax,ChunkEdge::UMin];assert!(!edge.valid_shape());
        let mut wrong=key.clone();wrong.links[1].edges=[ChunkEdge::VMin,ChunkEdge::UMax];assert!(!wrong.valid_shape());
        let mut excess=key.clone();excess.rows.resize(MAX_ACTIVE_SNOW_GROUP+1,key.rows[0]);assert!(!excess.valid_shape());
    }
    #[test]
    fn group_worker_keeps_one_physical_slot_across_invalidation(){
        use bevy::tasks::TaskPool;AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let (mut key,active)=group_three();let mut scheduler=SnowAsync::default();
        for row in &mut key.rows{row.epoch=scheduler.epoch();}
        let retries=key.rows.iter().map(|r|PendingSnowRefinement::take(None,r.parent,r.request,r.frontier)).collect();
        let (send,receive)=std::sync::mpsc::channel();scheduler.submit_group(key.clone(),retries,move |rows|{
            receive.recv_timeout(Duration::from_secs(2)).map_err(|e|e.to_string())?;
            Ok(rows.iter().map(|_|SnowGroupReady{mesh:None,refined:Vec::new(),seams:BTreeMap::new()}).collect())
        });
        scheduler.invalidate();assert!(scheduler.busy());assert!(scheduler.poll().is_none());send.send(()).unwrap();
        let deadline=Instant::now()+Duration::from_secs(3);let result=loop{
            if let Some(result)=scheduler.poll_group(){break result;}
            assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(1));
        };
        assert!(!scheduler.busy());assert!(result.candidate.is_ok_and(|rows|rows.len()==3));
        assert!(!result.key.current(scheduler.epoch(),&active,&BTreeMap::new(),|id|(u64::from(id.0)+4,true)));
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
