//! One scheduler for the existing native snow renderer. No physics, receipt or
//! second stream owner lives here. All flags are startup-selected opt-ins.
use super::*;
use std::collections::VecDeque;
use std::sync::{Mutex, Weak};

pub(super) fn progressive_enabled()->bool {
    static ON:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ON.get_or_init(||architecture_switch("FOREST_SNOW_PROGRESSIVE_CUTS"))
}
pub(super) fn budgeted_enabled()->bool {
    static ON:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ON.get_or_init(||architecture_switch("FOREST_SNOW_BUDGETED_SELECTION"))
}
fn immutable_basis_enabled()->bool {
    static ON:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ON.get_or_init(||architecture_switch("FOREST_SNOW_IMMUTABLE_BASIS"))
}

/// Despite different canonical receipt/tick counters, these genuinely observed
/// aspects of the physical support must be identical across an optical cut.
/// Rebased camera, moved foot/vehicle, changed object layout or different tool
/// cannot borrow the previous intermediate mesh. This never grants a contact.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct SnowCutContext {
    world:replica::WorldIdentity,
    camera:CameraPose,
    reach:f64,
    observer:DVec3,
    frame:LocalFrame,
    foot:DVec3,
    height:f64,
    parked:Option<(usize,DVec3,DVec3,f64)>,
    object:global_object_frost::ObjectPresentationStamp,
    tree_profile:u64,
}
impl SnowCutContext {
    pub(super) fn from_play(play:&NativeSessionPlay,seated:bool)->Option<Self>{
        if !progressive_enabled()||seated||play.shop||play.fatal_visual||!play.history_ready
            ||play.normal_tree_tag.is_none()||play.bridge.role()!=SessionRole::Solo||play.bridge.local_split_selected()
            ||play.bridge.station_solo_pending()||play.bridge.station_solo_seated()||play.bridge.fault().is_some(){return None;}
        let world=play.bridge.station_solo_world()?;
        let tree_profile=play.normal_tree_tag?;
        let (foot,parked)=play.snow_motion_stamp.or(play.normal_foot_ready.zip(play.normal_station_parked))?;
        let camera=play.controls.presentation_camera(&play.bridge)?;
        let object=play.object_stamp?;
        if foot.world!=world||parked.world!=world||foot.source!=parked.source
            ||play.bridge.scene_world_identity()!=Some(world)
            ||play.bridge.runtime().movement().foot_body()!=foot.foot
            ||play.bridge.confirmed_object_read()?.presentation_stamp()!=Some(object){return None;}
        Some(Self{world,camera,reach:f64::from(play.bridge.economy()?.selected().reach_m),
            observer:foot.view.observer,frame:foot.view.frame,foot:foot.foot,height:foot.height_m,parked:parked.pose,object,tree_profile})
    }
}

/// The only unpublished cut is the one actual job. Neighbor identities, former
/// visible Frontier and canonical boundary proof are captured before it runs.
struct InFlightCut {
    key:SnowJobKey,
    old:u64,
    context:SnowCutContext,
    neighbors:[(ChunkId, Entity, ChunkMeshRequest);4],
}
#[derive(Default)]
pub(super) struct SnowScheduler {
    pub(super) basis:Arc<SnowBasisBank>,
    submitted:u64,
    cursor:Option<ChunkId>,
    probe_cursor:Option<ChunkId>,
    gpu:[Option<(SnowJobKey,u64,u64,bool)>;2], // identity, acknowledged frontier, last progress, tracking lag
    cut:Option<InFlightCut>,
    group:Option<FrozenGroup>,
    progress:Option<(SnowJobKey,SnowCutContext,u64)>,
}
impl SnowScheduler {
    pub(super) fn probe_better(&self,id:ChunkId,old:Option<ChunkId>)->bool{
        old.is_none_or(|old|(self.probe_cursor.is_some_and(|c|id<=c),id)<(self.probe_cursor.is_some_and(|c|old<=c),old))
    }
    pub(super) fn probed(&mut self,id:ChunkId){self.probe_cursor=Some(id);}
    pub(super) fn gpu_lease_alive(&mut self,slot:usize,lease:forest_snow_heightfield_pilot::PilotWorkLease,local:u64,tick:u64)->bool{
        let key=SnowJobKey{epoch:lease.epoch,staged:false,id:lease.chunk,parent:lease.parent,request:lease.request,frontier:0};
        let dirty=lease.frontier<local;
        let old=self.gpu[slot].filter(|(k,_,_,_)|*k==key);
        let Some((_,ack,last,lag))=old else{
            self.gpu[slot]=Some((key,lease.frontier,tick,dirty));return true;
        };
        // A backwards ack without retiring this identity cannot extend a lease.
        if lease.frontier<ack{return false;}
        let last=if !dirty||!lag||lease.frontier>ack{tick}else{last};
        self.gpu[slot]=Some((key,lease.frontier,last,dirty));
        !dirty||tick.checked_sub(last).is_some_and(|age|age<24)
    }
    pub(super) fn advanced(&mut self,key:SnowJobKey,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender){
        if let Some(ctx)=play.cut_context && stream.state().grid().cell_for(ctx.observer)==Some(key.id){
            self.progress=Some((key,ctx,stream.stats().ticks));
        }
    }
    /// Called only AFTER revalidating the existing stationary physical motion
    /// pair. A queue submission (or GPU object creation) is not progress.
    /// No latest/readiness flag is changed: accepted visual age and debt stay
    /// bounded and an expired or missing drawable falls back to the old gate.
    pub(super) fn live_optical_progress(world:&World,play:&NativeSessionPlay,stream:&GlobalStreamRender,pilot:&Pilot)->bool{
        let Some(snow)=world.get_resource::<GlobeSnow>()else{return false;};
        let Some((key,ctx,published))=snow.schedule.progress else{return false;};
        if key.epoch!=snow.async_snow.epoch()||stream.state().grid().cell_for(pilot.dir)!=Some(key.id)
            ||stream.active_request(key.id)!=Some(key.request)||stream.staged_request(key.id).is_some()
            ||stream.active_entities(key.id).is_none_or(|(e,_)|e!=key.parent)
            ||!stream.stats().ticks.checked_sub(published).is_some_and(|age|age<=8)
            ||!play.pending.frontier(key.id).checked_sub(key.frontier).is_some_and(|debt|debt<=8)
            ||!play.pending.contains(&key.id)||snow.gpu_cpu_blocks(key.id)
            ||SnowCutContext::from_play(play,false)!=Some(ctx){return false;}
        snow.resident.get(&key.id).is_some_and(|row|row.parent==key.parent&&row.request==key.request
            &&row.optical_frontier==key.frontier&&!row.simple_visual
            &&row.part.as_ref().is_some_and(|(child,m)|world.get::<ChildOf>(*child).is_some_and(|p|p.parent()==key.parent)
                &&world.get::<Mesh3d>(*child).is_some_and(|v|v.0.id()==m.id())
                &&world.get::<Visibility>(*child)==Some(&Visibility::Inherited)
                &&world.get_resource::<Assets<Mesh>>().is_some_and(|meshes|meshes.get(m).is_some())))
    }
    pub(super) fn stage_turn(&self)->bool { self.submitted%8==7 }
    pub(super) fn group_turn(&self)->bool { self.submitted%2==0 }
    pub(super) fn submitted(&mut self,id:ChunkId){self.cursor=Some(id);self.submitted=self.submitted.wrapping_add(1);}
    // Every fourth dispatch walks the actual pending keys cyclically, even
    // under a continuous nearest-row receipt. The other slots prefer the
    // primary/secondary observer. No work history is kept for absent rows.
    pub(super) fn candidate_better(&self,id:ChunkId,distance:f64,prior:Option<(ChunkId,f64)>)->bool {
        let Some((old,dist))=prior else{return true;};
        if self.submitted%4==3{
            (self.cursor.is_some_and(|c|id<=c),id)<(self.cursor.is_some_and(|c|old<=c),old)
        }else{distance.total_cmp(&dist).then(id.cmp(&old)).is_lt()}
    }
    pub(super) fn capture_cut(snow:&mut GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
        wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:SnowJobKey) {
        snow.schedule.cut=None;
        let Some(context)=play.cut_context else{return;};
        if key.staged||!play.allow_active_seam_pair||play.coverage.is_some()||key.frontier==0
            ||stream.state().grid().cell_for(context.observer)!=Some(key.id){return;}
        let Some(row)=snow.resident.get(&key.id)else{return;};
        if row.request!=key.request||row.parent!=key.parent||row.optical_frontier>=key.frontier{return;}
        let Some(neighbors)=closed_neighborhood(key,stream,snow,wanted)else{return;};
        let Ok(rect)=global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(key.request.spec,play.frost.face_resolution())else{return;};
        if global_snow_heightfield::certify_live_pilot_boundary(rect,play.frost).is_err(){return;}
        snow.schedule.cut=Some(InFlightCut{key,old:row.optical_frontier,context,neighbors});
    }
    pub(super) fn accepts_intermediate(snow:&mut GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
        wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:SnowJobKey,mesh:&Option<Mesh>)->bool {
        let Some(cut)=snow.schedule.cut.take()else{return false;};
        let committed=play.pending.frontier(key.id);
        if cut.key!=key||key.epoch!=snow.async_snow.epoch()||play.cut_context!=Some(cut.context)
            ||!play.pending.contains(&key.id)||snow.gpu_cpu_blocks(key.id)
            ||snow.resident.get(&key.id).is_none_or(|r|r.optical_frontier!=cut.old||r.parent!=key.parent||r.request!=key.request)
            ||!Self::monotone(cut.old,key.frontier,committed)||!Self::within_intermediate_budget(mesh.as_ref())
            ||closed_neighborhood(key,stream,snow,wanted)!=Some(cut.neighbors){return false;}
        global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(key.request.spec,play.frost.face_resolution())
            .is_ok_and(|r|global_snow_heightfield::certify_live_pilot_boundary(r,play.frost).is_ok())
    }
    pub(super) fn capture_group(snow:&mut GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
        wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:&SnowGroupKey){
        snow.schedule.group=None;snow.schedule.cut=None;
        let Some(context)=play.cut_context else{return;};
        if !key.rows.iter().any(|k|Some(k.id)==stream.state().grid().cell_for(context.observer)){return;}
        let Some(rows)=frozen_perimeter(snow,play,stream,wanted,key)else{return;};
        snow.schedule.group=Some(FrozenGroup{context,rows,key:key.clone(),start_tick:stream.stats().ticks});
    }
    /// Fast cancellation gate: only while ONE already-pinned immutable group
    /// runs. Actual topology, exterior Frost bands, mesh payload and reciprocal
    /// seam evidence must all pass again before ANY member is installed.
    pub(super) fn can_finish_group(&self,key:&SnowGroupKey,play:&SnowSyncRead<'_>,tick:u64)->bool{
        self.group.as_ref().is_some_and(|g|g.key==*key&&Some(g.context)==play.cut_context
            &&tick.checked_sub(g.start_tick).is_some_and(|t|t<120))
    }
    pub(super) fn accepts_group(snow:&mut GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
        wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:&SnowGroupKey,ready:&[SnowGroupReady])->bool{
        if !snow.schedule.can_finish_group(key,play,stream.stats().ticks)||ready.len()!=key.rows.len(){return false;}
        let Some(g)=snow.schedule.group.take()else{return false;};
        if Some(g.rows)!=frozen_perimeter(snow,play,stream,wanted,key){return false;}
        let bytes=ready.iter().map(|r|Self::mesh_bytes(r.mesh.as_ref())).fold(0usize,usize::saturating_add);
        bytes<=4*1024*1024 && key.rows.iter().all(|k|snow.async_snow.epoch()==k.epoch
            &&play.pending.contains(&k.id)&&!snow.gpu_cpu_blocks(k.id)&&k.frontier<=play.pending.frontier(k.id)
            &&snow.resident.get(&k.id).is_some_and(|row|row.optical_frontier<=k.frontier))
            &&key.rows.iter().any(|k|snow.resident.get(&k.id).is_some_and(|r|r.optical_frontier<k.frontier))
    }
    fn monotone(old:u64,job:u64,committed:u64)->bool{old<job&&job<committed}
    fn within_intermediate_budget(mesh:Option<&Mesh>)->bool {
        // A superseded optical upload is optional; do not spend an unbounded
        // main-thread upload just because a worker happened to complete it.
        // Mandatory latest meshes / genuine atomic seam publication remain
        // the fail-closed exact path, never truncated to fit this ceiling.
        Self::mesh_bytes(mesh)<=4*1024*1024
    }
    fn mesh_bytes(mesh:Option<&Mesh>)->usize{
        let Some(m)=mesh else{return 0;};
        let vertex=m.count_vertices().saturating_mul(m.get_vertex_size() as usize);
        let index=m.indices().map_or(0,|i|match i{
            bevy::mesh::Indices::U16(v)=>v.len().saturating_mul(2),
            bevy::mesh::Indices::U32(v)=>v.len().saturating_mul(4),
        });
        vertex.saturating_add(index)
    }
}
/// No cross-face inference or duplicate seam solver. The existing actual
/// reciprocal witness still governs every internal edge. Only the OUTSIDE
/// shoulder of the frozen group must remain pristine from submission to
/// publication. An ambiguous fractional chart, LOD, parent or source drops
/// the optional cut and leaves the exact current job owed.
#[derive(PartialEq)]
struct FrozenRow {
    id:ChunkId, prior:u64, installed_tick:u64,
    neighbors:[(ChunkId,Entity,ChunkMeshRequest,u64);4],
}
struct FrozenGroup{context:SnowCutContext,rows:Vec<FrozenRow>,key:SnowGroupKey,start_tick:u64}
fn frozen_perimeter(snow:&GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:&SnowGroupKey)->Option<Vec<FrozenRow>>{
    let grid=stream.state().grid();let n=play.frost.face_resolution();
    let mut out=Vec::with_capacity(key.rows.len());
    for k in &key.rows{
        if k.staged||k.epoch!=snow.async_snow.epoch()||snow.gpu_cpu_blocks(k.id)
            ||wanted.get(&k.id)!=Some(&(k.parent,k.request))||stream.staged_request(k.id).is_some(){return None;}
        let row=snow.resident.get(&k.id)?;
        if row.request!=k.request||row.parent!=k.parent{return None;}
        let rect=global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(k.request.spec,n).ok()?;
        let mut neighbors=[(k.id,k.parent,k.request,row.built_tick);4];
        let mut outer=[true;4];let mut matched=[false;4];
        for (i,edge) in streaming::ChunkEdge::ALL.into_iter().enumerate(){
            let id=grid.neighbor(k.id,edge)?;let &(parent,req)=wanted.get(&id)?;
            let other=snow.resident.get(&id)?;
            if stream.staged_request(id).is_some()||other.request!=req||other.parent!=parent
                ||!k.request.compatible_edge(req,grid,edge){return None;}
            let internal=key.links.iter().any(|l|l.rows.contains(&k.id)&&l.rows.contains(&id));
            if !internal&&snow.async_snow.has_open_edge(id){return None;}
            neighbors[i]=(id,parent,req,other.built_tick);
            // Do not assume face-space x follows ChunkEdge::U. For ambiguous
            // raster boundaries/mixed charts, keep the old exact path.
            let r=global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(req.spec,n).ok()?;
            if rect.face!=r.face{return None;}
            let side=if r.y0==rect.y0&&r.height==rect.height&&r.x0.checked_add(r.width)==Some(rect.x0){0}
                else if r.y0==rect.y0&&r.height==rect.height&&rect.x0.checked_add(rect.width)==Some(r.x0){1}
                else if r.x0==rect.x0&&r.width==rect.width&&r.y0.checked_add(r.height)==Some(rect.y0){2}
                else if r.x0==rect.x0&&r.width==rect.width&&rect.y0.checked_add(rect.height)==Some(r.y0){3}else{return None;};
            if matched[side]{return None;}matched[side]=true;outer[side]=!internal;
        }
        global_snow_heightfield::certify_pristine_outer_edges(rect,play.frost,outer).ok()?;
        out.push(FrozenRow{id:k.id,prior:row.optical_frontier,installed_tick:row.built_tick,neighbors});
    }
    Some(out)
}
fn closed_neighborhood(key:SnowJobKey,stream:&GlobalStreamRender,snow:&GlobeSnow,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>)->Option<[(ChunkId,Entity,ChunkMeshRequest);4]>{
    let valid=|id|{
        let &(entity,q)=wanted.get(&id)?;
        if stream.active_request(id)!=Some(q)||stream.staged_request(id).is_some()||snow.async_snow.has_open_edge(id)
            ||snow.active_refinement.get(&id).is_some_and(|r|!r.seam.open.is_empty()||!r.seam.needed.is_empty())
            ||snow.resident.get(&id).is_none_or(|r|r.parent!=entity||r.request!=q){return None;}
        Some((id,entity,q))
    };
    let (_,parent,q)=valid(key.id)?;
    if parent!=key.parent||q!=key.request{return None;}
    let grid=stream.state().grid();
    let mut result=[(key.id,parent,q);4];
    for (i,edge) in streaming::ChunkEdge::ALL.into_iter().enumerate(){
        let peer=grid.neighbor(key.id,edge)?;let row=valid(peer)?;
        if !q.compatible_edge(row.2,grid,edge){return None;}
        result[i]=row;
    }
    Some(result)
}

type Geometry=preview_streaming_mesh::ChunkGeometry;
type Spec=preview_streaming_mesh::ChunkMeshSpec;
struct BaseRow{terrain:Weak<ForestTerrain>,spec:Spec,base:Arc<Geometry>,bytes:usize}
#[derive(Default)]
pub(super) struct SnowBasisBank(Mutex<VecDeque<BaseRow>>);
impl SnowBasisBank {
    // Includes both mesh layers, all edge/lattice/source arrays and capacity
    // rather than just length. Weak terrain identity cannot pin old worlds.
    const MAX_BYTES:usize=16*1024*1024;
    const MAX_ROWS:usize=8;
    fn bytes(g:&Geometry)->usize {
        fn vec_bytes<T>(v:&Vec<T>)->usize{v.capacity().saturating_mul(std::mem::size_of::<T>())}
        [vec_bytes(&g.earth.vertices),vec_bytes(&g.earth.indices),vec_bytes(&g.water.vertices),
         vec_bytes(&g.water.indices),vec_bytes(&g.water_sources),vec_bytes(&g.earth_lattice)]
         .into_iter().chain(g.earth_edges.iter().map(vec_bytes)).fold(std::mem::size_of::<Geometry>(),usize::saturating_add)
    }
    /// Never wait for another worker or a frame thread; a busy cache falls
    /// back to the original source. Shared vertices never cross a WorldView
    /// replacement, grid/LOD/edge transition or a different Earth spec.
    pub(super) fn geometry(terrain:&ForestTerrain,grid:streaming::ChunkGrid,spec:Spec,
        access:Option<(&SnowBasisBank,&Arc<ForestTerrain>)>)->Result<Arc<Geometry>,String>{
        spec.validate(grid).map_err(str::to_owned)?; // cache hits obey exactly the original grid/spec contract
        let access=access.filter(|(_,owner)|immutable_basis_enabled()&&std::ptr::eq(terrain,owner.as_ref())&&spec.grid_side==grid.side());
        if let Some((bank,owner))=access
            && let Ok(rows)=bank.0.try_lock()
            && let Some(r)=rows.iter().rev().find(|r|r.spec==spec&&r.terrain.ptr_eq(&Arc::downgrade(owner))){
            return Ok(Arc::clone(&r.base));
        }
        let packed=architecture_candidate_enabled().then(||worldpack::release::cached_geometry(terrain,spec)).flatten();
        let base=Arc::new(match packed{Some(g)=>g,None=>build_chunk_mesh(terrain,grid,spec).map_err(str::to_owned)?});
        if let Some((bank,owner))=access{
            let bytes=Self::bytes(&base);
            if bytes<=Self::MAX_BYTES && let Ok(mut rows)=bank.0.try_lock(){
                rows.retain(|r|r.terrain.strong_count()>0&&!(r.spec==spec&&r.terrain.ptr_eq(&Arc::downgrade(owner))));
                while rows.len()>=Self::MAX_ROWS||rows.iter().map(|r|r.bytes).sum::<usize>()>Self::MAX_BYTES-bytes{rows.pop_front();}
                rows.push_back(BaseRow{terrain:Arc::downgrade(owner),spec,base:Arc::clone(&base),bytes});
            }
        }
        Ok(base)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn a_newer_receipt_remains_owed_after_partial_publication(){
        assert!(SnowScheduler::monotone(2,3,7));assert!(!SnowScheduler::monotone(3,3,7));
        assert!(!SnowScheduler::monotone(4,3,7));assert!(!SnowScheduler::monotone(2,8,7));
        assert!(!SnowScheduler::monotone(2,7,7)); // this is the existing exact completion
    }
    #[test]fn periodic_fair_lane_wraps_past_hot_nearest_row(){
        let mut s=SnowScheduler::default();
        for _ in 0..3{s.submitted(ChunkId(2));}
        assert!(s.candidate_better(ChunkId(8),0.99,Some((ChunkId(2),0.001))));
        assert!(!s.candidate_better(ChunkId(1),0.001,Some((ChunkId(8),0.99))));
        for _ in 0..4{s.submitted(ChunkId(8));}assert!(s.stage_turn());
    }
    #[test]fn blocked_seam_seed_rotates_without_submitting_fake_work(){
        let mut s=SnowScheduler::default();s.probed(ChunkId(4));
        assert!(s.probe_better(ChunkId(7),Some(ChunkId(4))));
        assert!(!s.probe_better(ChunkId(1),Some(ChunkId(7))));
        assert_eq!(s.submitted,0);
    }
    #[test]fn empty_visible_mesh_fits_without_a_fabricated_upload(){
        assert!(SnowScheduler::within_intermediate_budget(None));
    }
}
