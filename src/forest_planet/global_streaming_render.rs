//! Native Bevy-facing local streaming adapter. The StreamingState owns logical
//! reservations; exact static ChunkGeometry owns CPU mesh construction. This
//! module installs just resident terrain/water mesh assets and entities, using
//! caller-provided materials. It does not own player/collision, frost, layout,
//! save/network, lighting, or global render settings.
use crate::{
    preview_streaming_mesh::{ChunkGeometry, ChunkMeshRequest, LocalFrame, build_chunk_mesh},
    streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod, ResidentChunk, StreamingSettings, StreamingState},
    terrain::ForestTerrain,
};
use bevy::{
    math::{DVec3, Mat3},
    prelude::*,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

// Inline the optional adapter here so legacy standalone CPU examples need
// no new top-level module or material plugin registration.
#[path = "global_water.rs"]
mod styled_water;
#[path="global_stream_lod_fade.rs"]
mod terrain_lod_fade;
pub(crate) use terrain_lod_fade::{TerrainFadeSource,TerrainFadeAdmission,RetiredTerrainPair,RetiredTerrainVisual,TerrainFadeRangeLease};
use terrain_lod_fade::TerrainFadeQueue;
pub use styled_water::{GlobalWaterPlugin, GlobalWaterQuality, GlobalWaterSettings};
pub(crate) use styled_water::{WaterBedRead, WaterOpticsReady, WaterRingEvents, WaterRingUpload, WaterReflectionReady, current_reflection_camera};

#[derive(Clone, Debug)]
pub struct GlobalStreamMaterials {
    pub earth: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalStreamBudget {
    /// Actual single-chunk CPU geometry builds, not a full-world mesh.
    pub max_builds_per_tick: usize,
    /// CPU-to-Bevy Mesh asset stages, one earth and at most one water per chunk.
    pub max_stages_per_tick: usize,
    /// Small groups of compatible hidden staging entities can be activated
    /// atomically. Total group members are bounded by max_resident_chunks.
    pub max_activation_groups_per_tick: usize,
    /// Default deterministic native preview build path. External CPU workers
    /// can instead request jobs and submit finished results on the main thread.
    pub inline_builds: bool,
}
impl Default for GlobalStreamBudget {
    fn default() -> Self {
        Self {
            max_builds_per_tick: 4,
            max_stages_per_tick: 4,
            max_activation_groups_per_tick: 8,
            inline_builds: true,
        }
    }
}
impl GlobalStreamBudget {
    fn validate(self, s: StreamingSettings) -> Result<(), &'static str> {
        if self.max_builds_per_tick == 0
            || self.max_builds_per_tick > s.max_resident_chunks
            || self.max_stages_per_tick == 0
            || self.max_stages_per_tick > s.max_resident_chunks
            || self.max_activation_groups_per_tick == 0
            || self.max_activation_groups_per_tick > s.max_resident_chunks
        {
            return Err("invalid global stream build/stage/activation budget");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamSurfaceLayer {
    Earth,
    Water,
}
/// Every mesh asset referenced here is created/owned by this adapter. An
/// unrelated entity/material/mesh is never removed during stream recycling.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalStreamChunkPart {
    pub request: ChunkMeshRequest,
    pub layer: StreamSurfaceLayer,
    pub staged: bool,
}
#[derive(Clone, Debug, Default)]
pub struct GlobalStreamStats {
    pub ticks: u64,
    pub built_this_tick: usize,
    pub staged_this_tick: usize,
    pub activated_this_tick: usize,
    pub activation_groups_this_tick: usize,
    pub largest_activation_group_this_tick: usize,
    pub unloaded_this_tick: usize,
    pub deferred_edge_groups_this_tick: usize,
    pub deferred_snow_groups_this_tick: usize,
    pub active_chunks: usize,
    pub staged_chunks: usize,
    pub desired_chunks: usize,
    pub finished_cpu_chunks: usize,
    pub inflight_chunks: usize,
    pub owned_mesh_assets: usize,
    /// Optional visual-only retired Earth (included in owned_mesh_assets)
    /// and transferred snow (separate from the Earth/water count).
    pub visual_retired_earth_assets:usize,
    pub visual_retired_snow_assets:usize,
    pub inspected_chunks: usize,
    pub coverage_limited: bool,
    pub pending_logical_loads: usize,
    pub pending_logical_lod_changes: usize,
    pub total_built: u64,
    pub total_staged: u64,
    pub total_activated: u64,
    pub total_stale_jobs: u64,
    pub total_rebases: u64,
    pub total_released_meshes: u64,
    pub total_errors: u64,
    pub last_error: Option<String>,
}
impl GlobalStreamStats {
    fn begin_tick(&mut self) {
        self.ticks = self.ticks.saturating_add(1);
        self.built_this_tick = 0;
        self.staged_this_tick = 0;
        self.activated_this_tick = 0;
        self.activation_groups_this_tick = 0;
        self.largest_activation_group_this_tick = 0;
        self.unloaded_this_tick = 0;
        self.deferred_edge_groups_this_tick = 0;
        self.deferred_snow_groups_this_tick = 0;
        self.last_error = None;
    }
    fn error(&mut self, error: impl Into<String>) {
        self.total_errors = self.total_errors.saturating_add(1);
        self.last_error = Some(error.into());
    }
}

/// A detached, CPU-only job. Only the main-thread renderer can allocate Mesh
/// assets or entities. Result signatures are checked again after a move/rebase,
/// neighbor LOD change, eviction, or native world epoch change.
type CookedGeometry=fn(&ForestTerrain,crate::preview_streaming_mesh::ChunkMeshSpec)->Option<ChunkGeometry>;
pub struct GlobalChunkMeshJob {
    cooked:Option<CookedGeometry>,
    pub request: ChunkMeshRequest,
    terrain: Arc<ForestTerrain>,
    grid: ChunkGrid,
}
pub struct GlobalChunkMeshResult {
    pub request: ChunkMeshRequest,
    pub geometry: ChunkGeometry,
}
impl GlobalChunkMeshJob {
    pub fn build(self) -> Result<GlobalChunkMeshResult, (ChunkMeshRequest, &'static str)> {
        let geometry = self.cooked.and_then(|get|get(&self.terrain,self.request.spec)).map(Ok).unwrap_or_else(||build_chunk_mesh(&self.terrain, self.grid, self.request.spec))
            .map_err(|error| (self.request, error))?;
        Ok(GlobalChunkMeshResult {
            request: self.request,
            geometry,
        })
    }
}
#[derive(Clone)]
struct Part {
    entity: Entity,
    mesh: Handle<Mesh>,
}
struct ChunkParts {
    request: ChunkMeshRequest,
    origin_body: DVec3,
    earth: Part,
    water: Option<Part>,
}
impl ChunkParts {
    fn parts(&self) -> impl Iterator<Item = &Part> {
        std::iter::once(&self.earth).chain(self.water.iter())
    }
    fn count_meshes(&self) -> usize {
        1 + usize::from(self.water.is_some())
    }
}

/// Exact directed edge dependencies for one immutable publication revision.
/// Only the current staged/active requests may supply rows. A failed row
/// blocks itself and its actual predecessors, not every visited sibling.
#[derive(Default)]
struct EdgeGroupMemo {
    dependencies: BTreeMap<ChunkId, Vec<ChunkId>>,
    required_by: BTreeMap<ChunkId, Vec<ChunkId>>,
    blocked: BTreeSet<ChunkId>,
}
impl EdgeGroupMemo {
    fn invalidate(&mut self) {
        *self = Self::default();
    }

    fn mark_blocked(&mut self, start: ChunkId) {
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            if self.blocked.insert(id) {
                if let Some(dependents) = self.required_by.get(&id) {
                    pending.extend(dependents.iter().copied());
                }
            }
        }
    }

    fn group(
        &mut self,
        start: ChunkId,
        mut expand: impl FnMut(ChunkId) -> Option<Vec<ChunkId>>,
    ) -> Option<BTreeSet<ChunkId>> {
        // Resolve newly reached rows once. Finish the reachable search even
        // after a failure so already reached independent branches can be used
        // later. A blocked row itself needs no outgoing expansion.
        let mut queue = VecDeque::from([start]);
        while let Some(id) = queue.pop_front() {
            if self.blocked.contains(&id) || self.dependencies.contains_key(&id) {
                continue;
            }
            let Some(deps) = expand(id) else {
                self.mark_blocked(id);
                continue;
            };
            let blocked = deps.iter().any(|d| self.blocked.contains(d));
            for &dep in &deps {
                self.required_by.entry(dep).or_default().push(id);
            }
            if !blocked {
                queue.extend(deps.iter().copied());
            }
            self.dependencies.insert(id, deps);
            if blocked {
                self.mark_blocked(id);
            }
        }
        if self.blocked.contains(&start) {
            return None;
        }
        // Collect the original complete forward closure, including cycles.
        // Never infer success from the absence of a cached blocker alone.
        let mut group = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(id) = queue.pop_front() {
            if !group.insert(id) {
                continue;
            }
            if self.blocked.contains(&id) {
                return None;
            }
            queue.extend(self.dependencies.get(&id)?.iter().copied());
        }
        Some(group)
    }
}

/// Native caller certifies exactly one hidden Earth request against its
/// matching current Frost shell. None here means an actual successful empty
/// shell build, not a missing or deferred job. The renderer rechecks native
/// ECS ownership/mesh existence before publishing the group.
#[derive(Clone,Debug)]
pub(crate) struct SnowPairPermit {
    pub request:ChunkMeshRequest,
    pub earth:Entity,
    pub shell:Option<(Entity,Handle<Mesh>)>,
    pub built_tick:u64,
}
#[derive(Default)]
struct SnowPairing {
    source_current:bool,
    reset_requested:bool,
    prepared_tick:Option<u64>,
    permits:BTreeMap<ChunkId,SnowPairPermit>,
}

#[derive(Resource)]
pub struct GlobalStreamRender {
    cooked:Option<CookedGeometry>,
    terrain: Arc<ForestTerrain>,
    state: StreamingState,
    frame: LocalFrame,
    applied_frame: Option<LocalFrame>,
    observers: Vec<DVec3>,
    prepared_observers: Option<Vec<DVec3>>,
    published_observers: Option<Vec<DVec3>>,
    materials: GlobalStreamMaterials,
    materials_dirty: bool,
    budget: GlobalStreamBudget,
    /// Old active compatible set can remain visible during a replacement.
    active: BTreeMap<ChunkId, ChunkParts>,
    /// Staged meshes are already allocated but invisible. Adjacent edge groups
    /// become visible together in a single exclusive ECS tick.
    staged: BTreeMap<ChunkId, ChunkParts>,
    finished: BTreeMap<ChunkId, GlobalChunkMeshResult>,
    inflight: BTreeMap<ChunkId, ChunkMeshRequest>,
    initialized: bool,
    // Established only after publication with every resident's actual ticket
    // and full edge-mesh request current, and no queued mesh/LOD work.
    requests_settled: bool,
    snow_pairing: Option<SnowPairing>,
    terrain_fade:Option<TerrainFadeQueue>,
    publish_order:Vec<ChunkId>,
    stats: GlobalStreamStats,
}
impl GlobalStreamRender {
    pub fn new(
        stream_epoch: u64,
        terrain: Arc<ForestTerrain>,
        settings: StreamingSettings,
        frame: LocalFrame,
        materials: GlobalStreamMaterials,
        budget: GlobalStreamBudget,
    ) -> Result<Self, &'static str> {
        budget.validate(settings)?;
        Ok(Self {
            cooked:None,
            state: StreamingState::for_world(stream_epoch, terrain.radius_m(), settings)?,
            terrain,
            frame,
            applied_frame: None,
            observers: Vec::new(),
            prepared_observers: None,
            published_observers: None,
            materials,
            materials_dirty: false,
            budget,
            active: BTreeMap::new(),
            staged: BTreeMap::new(),
            finished: BTreeMap::new(),
            inflight: BTreeMap::new(),
            initialized: false,
            requests_settled: false,
            snow_pairing:None,
            terrain_fade:None,
            publish_order:Vec::new(),
            stats: GlobalStreamStats::default(),
        })
    }
    pub(crate) fn use_cooked_geometry(&mut self,get:CookedGeometry){self.cooked=Some(get);}
    pub fn terrain(&self) -> &ForestTerrain {
        &self.terrain
    }
    pub fn state(&self) -> &StreamingState {
        &self.state
    }
    pub fn stats(&self) -> &GlobalStreamStats {
        &self.stats
    }
    pub fn frame(&self) -> LocalFrame {
        self.frame
    }
    pub fn budget(&self) -> GlobalStreamBudget {
        self.budget
    }
    pub fn active_count(&self) -> usize {
        self.active.len()
    }
    pub fn staged_count(&self) -> usize {
        self.staged.len()
    }
    /// Optional real Frost owner on the existing native globe. All other
    /// standalone/embedded renderers retain their original immediate path.
    pub(crate) fn enable_snow_pairing(&mut self){
        if self.snow_pairing.is_none(){
            self.requests_settled=false;
            self.snow_pairing=Some(SnowPairing{reset_requested:true,..default()});
        }
    }
    pub(crate) fn snow_pairing_enabled(&self)->bool{self.snow_pairing.is_some()}
    /// Native graphics candidate only. No queue exists in old/default routes
    /// and the paired Frost owner must already be selected before opt-in.
    pub(crate) fn enable_terrain_fade(&mut self)->bool{
        if !self.snow_pairing_enabled(){return false;}
        if self.terrain_fade.is_none(){self.terrain_fade=Some(TerrainFadeQueue::default());}
        true
    }
    pub(crate) fn terrain_fade_enabled(&self)->bool{self.terrain_fade.is_some()}
    /// The prior native visual owner submits actual already hidden staged /
    /// visible source pairs. This is not a Frost grant.
    pub(crate) fn replace_terrain_fade_admissions(&mut self,rows:Vec<TerrainFadeAdmission>)->bool{
        let valid=rows.len()<=4&&rows.iter().all(|row|{
            let id=row.chunk();
            self.active.get(&id).is_some_and(|p|p.water.is_none()&&p.request==row.old.request
                &&p.earth.entity==row.old.earth&&p.earth.mesh==row.old.earth_mesh)
            &&self.staged.get(&id).is_some_and(|p|p.water.is_none()&&p.request==row.new.request
                &&p.earth.entity==row.new.earth&&p.earth.mesh==row.new.earth_mesh)
        });
        let Some(fade)=self.terrain_fade.as_mut()else{return false;};
        if !valid{fade.clear_admissions();return false;}
        fade.replace_admissions(self.stats.ticks,rows)
    }
    pub(crate) fn terrain_fade_admissions(&self)->Vec<TerrainFadeAdmission>{
        self.terrain_fade.as_ref().map_or_else(Vec::new,|f|f.admissions(self.stats.ticks))
    }
    /// The SAME native current prepare which supplies actual snow permits
    /// may re-certify the pristine canonical local chunk. A prior permit
    /// or missing/current-dirty snow row can never retire the old pair.
    pub(crate) fn submit_terrain_fade_pristine(&mut self,tick:u64,rows:Vec<TerrainFadeAdmission>)->bool{
        let ready=self.snow_pairing.as_ref().is_some_and(|p|p.source_current&&p.prepared_tick==Some(tick))
            &&tick==self.stats.ticks;
        let Some(fade)=self.terrain_fade.as_mut()else{return false;};
        if !ready{fade.clear_admissions();return false;}
        fade.submit_pristine(tick,rows)
    }
    /// Actual current native GlobeSnow row adoption acknowledges the precise
    /// old/new shell and transfers the old shell instead of dropping it.
    /// Caller updates the returned original-root marker via Commands.
    pub(crate) fn claim_terrain_fade_shell(&mut self,old_request:ChunkMeshRequest,old_earth:Entity,old_shell:&(Entity,Handle<Mesh>),
        new_request:ChunkMeshRequest,new_earth:Entity,new_shell:&(Entity,Handle<Mesh>))->Option<RetiredTerrainVisual>{
        if self.active.get(&new_request.spec.id).is_none_or(|p|p.request!=new_request||p.earth.entity!=new_earth){return None;}
        let mark=self.terrain_fade.as_mut()?.claim_shell(self.stats.ticks,old_request,old_earth,old_shell,new_request,new_earth,new_shell)?;
        self.refresh_stats();Some(mark)
    }
    pub(crate) fn terrain_fade_pair(&self)->Option<&RetiredTerrainPair>{self.terrain_fade.as_ref()?.claimed()}
    pub(crate) fn terrain_fade_transform(&self,marker:RetiredTerrainVisual)->Option<Transform>{
        let p=self.terrain_fade_pair()?;
        (p.marker()==marker).then(||entity_transform(self.frame,p.origin_body).ok()).flatten()
    }
    pub(crate) fn terrain_fade_presented(&mut self,marker:RetiredTerrainVisual)->bool{
        if self.active.get(&marker.new_request.spec.id).is_none_or(|p|p.request!=marker.new_request
            ||p.earth.entity!=marker.new_earth||p.earth.mesh.id()!=marker.new_earth_mesh)
            ||!marker.new_request.is_current(&self.state){return false;}
        self.terrain_fade.as_mut().is_some_and(|f|f.presented(self.stats.ticks,marker))
    }
    /// Also used by immediate native focus/owner/material/camera revocation.
    /// Claimed old snow is now owned by this exact short visual lease.
    pub(crate) fn clear_terrain_fade(&mut self,world:&mut World){
        let Some(fade)=self.terrain_fade.as_mut()else{return;};
        if let Some(pair)=fade.take_retired(){
            if terrain_lod_fade::release_retired(world,pair){
                self.stats.total_released_meshes=self.stats.total_released_meshes.saturating_add(1);
            }
        }
        self.refresh_stats();
    }
    pub(crate) fn request_snow_pair_reset(&mut self){
        self.requests_settled=false;
        self.prepared_observers=None;self.published_observers=None;
        if let Some(pair)=self.snow_pairing.as_mut(){pair.reset_requested=true;pair.permits.clear();pair.source_current=false;}
    }
    pub fn staged_request(&self,id:ChunkId)->Option<ChunkMeshRequest>{self.staged.get(&id).map(|p|p.request)}
    pub fn staged_entities(&self,id:ChunkId)->Option<(Entity,Option<Entity>)>{self.staged.get(&id).map(|p|(p.earth.entity,p.water.as_ref().map(|w|w.entity)))}
    /// Both actually retained visuals, not every desired tile; union is
    /// bounded by the same logical residency cap. A receipt can invalidate
    /// a hidden next-LOD shell just as it invalidates a visible old one.
    pub(crate) fn snow_candidate_chunks(&self)->Vec<ChunkId>{
        self.state.residents().map(|r|r.id()).filter(|id|self.active.contains_key(id)||self.snow_pairing_enabled()&&self.staged.contains_key(id)).collect()
    }
    /// Reuse terrain's existing near/edge/missing priority, no second LOD.
    pub(crate) fn staged_snow_jobs(&self)->Vec<(ChunkId,Entity,ChunkMeshRequest)>{
        if self.staged.is_empty() { return Vec::new(); }
        // Each candidate is ranked independently against the complete blocker
        // set. Sorting only staged residents is the exact filtered full order.
        let staged = self.staged.keys().filter_map(|&id| self.state.resident(id));
        self.priority_ids_for(staged).into_iter()
            .map(|id| { let p = &self.staged[&id]; (id, p.earth.entity, p.request) }).collect()
    }
    /// Per-tick exact native Frost read. A missing resource or stale frame
    /// fails closed rather than permitting any bare Earth publication.
    pub(crate) fn submit_snow_permits(&mut self,tick:u64,source_current:bool,permits:Vec<SnowPairPermit>)->Result<(),&'static str>{
        let pair=self.snow_pairing.as_mut().ok_or("snow pairing not selected")?;
        pair.permits.clear();pair.source_current=false;
        if pair.prepared_tick!=Some(tick)||tick!=self.stats.ticks||permits.len()>self.state.settings().max_resident_chunks{return Err("foreign or oversized snow preparation");}
        if !source_current{
            if !permits.is_empty(){return Err("no Frost owner may not grant pairing permits");}
            return Ok(());
        }
        for p in permits{
            let id=p.request.spec.id;
            if !self.staged.get(&id).is_some_and(|s|s.request==p.request&&s.earth.entity==p.earth)
                ||p.built_tick>tick||pair.permits.insert(id,p).is_some(){
                pair.permits.clear();return Err("foreign or duplicate staged snow permit");
            }
        }
        pair.source_current=true;
        Ok(())
    }
    /// Native player may gate entry into a newly streamed region on this
    /// status. An instantaneous teleport cannot guarantee immediate GPU/CPU
    /// geometry under a deliberately small per-tick stage budget.
    /// The primary observer is independent of whether the optional peer
    /// chunk has reached its bounded publish budget. This is only the old
    /// logical active check; exclusive caller must still inspect actual ECS.
    pub(crate) fn primary_observer_ready(&self)->bool{
        self.observers.first().and_then(|&q|self.state.grid().cell_for(q))
            .is_some_and(|id|self.active.contains_key(&id))
    }
    /// A complete actual streaming publication for the exact requested
    /// observer order/current frame. Changing either request revokes this
    /// pair read until the next successful prepare+publish. This does not
    /// imply every requested chunk or source contact is loaded.
    pub(crate) fn published_observers(&self)->Option<&[DVec3]>{
        let published=self.published_observers.as_deref()?;
        (published==self.observers.as_slice() && self.applied_frame==Some(self.frame)
            &&self.stats.ticks>0&&self.stats.last_error.is_none()).then_some(published)
    }
    pub fn observers_ready(&self) -> bool {
        self.observers.iter().all(|&q| {
            self.state
                .grid()
                .cell_for(q)
                .is_some_and(|id| self.active.contains_key(&id))
        })
    }
    /// Actual current ECS earth part rather than a logical reservation. Old
    /// compatible visible LOD remains usable while a replacement stages.
    pub fn visible_earth_at(&self, world: &World, direction: DVec3) -> bool {
        self.state.grid().cell_for(direction).is_some_and(|id|self.visible_earth_chunk(world,id))
    }
    fn visible_earth_chunk(&self,world:&World,id:ChunkId)->bool{
        self.active.get(&id).is_some_and(|p| {
                world
                    .get::<GlobalStreamChunkPart>(p.earth.entity)
                    .is_some_and(|mark| {
                        !mark.staged
                            && mark.request == p.request
                            && mark.layer == StreamSurfaceLayer::Earth
                    })
                    && world.get::<Visibility>(p.earth.entity) == Some(&Visibility::Visible)
                    && world
                        .get::<Mesh3d>(p.earth.entity)
                        .is_some_and(|mesh| mesh.0 == p.earth.mesh)
                    && world
                        .get_resource::<Assets<Mesh>>()
                        .is_some_and(|meshes| meshes.get(&p.earth.mesh).is_some())
            })
    }
    /// Actual contiguous local disk of currently published NEAR Earth
    /// chunks. A conservative cube-cap lower bound visits all possibly
    /// intersecting cells, including seams/corner neighbours. Missing, stale
    /// or over-budget terrain returns None, never a partial ready witness.
    /// Callers must also verify current paired Frost rows and scene contact.
    pub(crate) fn visible_near_region(&self,world:&World,direction:DVec3,reach_m:f64)->Option<Vec<ChunkId>>{
        let direction=direction.try_normalize().filter(|v|v.is_finite())?;
        let r=self.terrain.radius_m();
        if !reach_m.is_finite()||reach_m<0.||reach_m>self.state.settings().near_m{return None;}
        let grid=self.state.grid();let origin=grid.cell_for(direction)?;
        let mut visited=BTreeSet::new();let mut required=BTreeSet::new();let mut todo=vec![origin];
        let query_cap=self.state.settings().max_query_chunks;
        while let Some(id)=todo.pop(){
            if !visited.insert(id){continue;}
            if visited.len()>query_cap{return None;}
            if grid.bounds(id)?.lower_distance_m(direction,r)>reach_m+0.001{continue;}
            if !required.insert(id)||required.len()>self.state.settings().max_resident_chunks
                ||!self.visible_earth_chunk(world,id)
                ||self.active_request(id).is_none_or(|request|request.spec.lod!=ChunkLod::Near){return None;}
            // Every intersecting spherical disk cell is connected to its
            // center through cube-edge neighbours. Conservative cap/epsilon
            // also admit both sides of exact seam/corner equality.
            todo.extend(grid.neighbors(id)?);
        }
        (!required.is_empty()).then(||required.into_iter().collect())
    }
    /// Exclusive entry driver using the existing renderer and stats. Do not
    /// simultaneously install the standalone resource/plugin for this world.
    pub fn tick_exclusive(&mut self, world: &mut World) -> Result<(), String> {
        if let Err(error) = self.tick(world) {
            self.stats.error(error);
            self.refresh_stats();
            return Err(error.into());
        }
        if let Some(error) = &self.stats.last_error {
            return Err(error.clone());
        }
        Ok(())
    }
    pub fn active_request(&self, id: ChunkId) -> Option<ChunkMeshRequest> {
        self.active.get(&id).map(|p| p.request)
    }
    pub fn active_entities(&self, id: ChunkId) -> Option<(Entity, Option<Entity>)> {
        self.active
            .get(&id)
            .map(|p| (p.earth.entity, p.water.as_ref().map(|w| w.entity)))
    }
    pub fn set_observers(&mut self, dirs: &[DVec3]) -> Result<(), &'static str> {
        if dirs.len() > self.state.settings().max_observers as usize {
            return Err("too many stream observers");
        }
        if dirs
            .iter()
            .any(|q| !q.is_finite() || q.abs().max_element() == 0.)
        {
            return Err("invalid stream observer");
        }
        if self.observers.as_slice()!=dirs{self.prepared_observers=None;self.published_observers=None;}
        self.observers.clear();
        self.observers.extend_from_slice(dirs);
        Ok(())
    }
    pub fn set_frame(&mut self, frame: LocalFrame) {
        if self.frame!=frame{self.prepared_observers=None;self.published_observers=None;}
        self.frame = frame;
    }
    pub fn set_materials(&mut self, materials: GlobalStreamMaterials) {
        self.materials = materials;
        self.materials_dirty = true;
    }
    /// Empty observers free all renderer-owned assets during the next tick.
    pub fn deactivate(&mut self) {
        self.requests_settled=false;
        self.prepared_observers=None;self.published_observers=None;
        self.observers.clear();
    }

    /// Request work for a current logical reservation only if a matching
    /// active/staged/completed/inflight mesh does not already exist. Public
    /// external workers should cancel failed/abandoned job signatures.
    pub fn request_job(&mut self, id: ChunkId) -> Option<GlobalChunkMeshJob> {
        let r = ChunkMeshRequest::from_streaming(&self.state, id)?;
        if self.active.get(&id).is_some_and(|p| p.request == r)
            || self.staged.get(&id).is_some_and(|p| p.request == r)
            || self.finished.get(&id).is_some_and(|p| p.request == r)
            || self.inflight.get(&id) == Some(&r)
        {
            return None;
        }
        self.requests_settled=false;
        self.inflight.insert(id, r);
        Some(GlobalChunkMeshJob {
            cooked:self.cooked,
            request: r,
            terrain: self.terrain.clone(),
            grid: self.state.grid(),
        })
    }
    pub fn cancel_job(&mut self, request: ChunkMeshRequest) {
        if self.inflight.get(&request.spec.id) == Some(&request) {
            self.requests_settled=false;
            self.inflight.remove(&request.spec.id);
        }
    }
    /// Main-thread result gate, before any asset insertion. Stale completions
    /// cannot touch even an entity for the same stable chunk ID on revisit.
    pub fn submit_finished(&mut self, result: GlobalChunkMeshResult) -> bool {
        let r = result.request;
        let id = r.spec.id;
        self.cancel_job(r);
        if !r.is_current(&self.state) || result.geometry.spec != r.spec {
            self.stats.total_stale_jobs = self.stats.total_stale_jobs.saturating_add(1);
            return false;
        }
        if self.active.get(&id).is_some_and(|p| p.request == r)
            || self.staged.get(&id).is_some_and(|p| p.request == r)
            || self.finished.get(&id).is_some_and(|p| p.request == r)
        {
            return false;
        }
        self.requests_settled=false;
        self.finished.insert(id, result);
        true
    }
    fn mesh_work_drained(&self) -> bool {
        self.active.len() == self.state.resident_count()
            && self.staged.is_empty() && self.finished.is_empty() && self.inflight.is_empty()
            && self.stats.pending_logical_loads == 0 && self.stats.pending_logical_lod_changes == 0
    }

    fn priority_ids(&self) -> Vec<ChunkId> {
        self.priority_ids_for(self.state.residents())
    }

    fn priority_ids_for(&self, candidates: impl Iterator<Item = ResidentChunk>) -> Vec<ChunkId> {
        let grid = self.state.grid();
        // The validated StreamingState and set_observers bound this to four
        // nonzero finite directions. Avoid heap allocations for the view rows.
        let mut storage = [(None, DVec3::ZERO); 4];
        let views = &mut storage[..self.observers.len()];
        for (row, &q) in views.iter_mut().zip(&self.observers) {
            *row = (grid.cell_for(q), (q / q.abs().max_element()).normalize());
        }
        // Prepopulate ahead of a moving player rather than spending every
        // small budget on changing already-visible near chunk LODs. A staged
        // dependency blocker also gets elevated to finish atomic groups.
        let mut blockers = BTreeSet::new();
        for p in self.staged.values() {
            for edge in ChunkEdge::ALL {
                let Some(n) = grid.neighbor(p.request.spec.id, edge) else {
                    continue;
                };
                if let Some(active) = self.active.get(&n) {
                    if !p.request.compatible_edge(active.request, grid, edge)
                        && !self.staged.contains_key(&n)
                    {
                        blockers.insert(n);
                    }
                }
            }
        }
        // Preserve the original scale-safe normalization and total ordering.
        // Observer normalization is independent of the candidate; tree lookups
        // and distance need not be repeated for every sorting comparison.
        let mut ranked: Vec<_> = candidates.map(|resident| {
            let id = resident.id();
            let lod = resident.lod;
            let missing = !self.active.contains_key(&id);
            let priority = if views.iter().any(|(pinned, _)| *pinned == Some(id)) {
                0
            } else if blockers.contains(&id) {
                1
            } else if missing && lod == ChunkLod::Near {
                2
            } else if missing && lod == ChunkLod::Mid {
                3
            } else if !missing && lod == ChunkLod::Near {
                4
            } else if missing {
                5
            } else {
                6
            };
            let center = grid.center(id).unwrap();
            let dist = views.iter().map(|&(_, q)| center.distance_squared(q))
                .fold(f64::INFINITY, f64::min);
            (priority, lod, dist, id)
        }).collect();
        // Final ID is unique, so stable and unstable sort yield the same order.
        ranked.sort_unstable_by(|a, b| a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.total_cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3)));
        ranked.into_iter().map(|row| row.3).collect()
    }

    fn tick(&mut self, world: &mut World) -> Result<(), &'static str> {
        self.prepare(world)?;
        self.publish(world);
        Ok(())
    }
    fn prepare(&mut self, world:&mut World)->Result<(),&'static str>{
        self.stats.begin_tick();self.publish_order.clear();
        self.prepared_observers=None;self.published_observers=None;
        let reset=if let Some(pair)=self.snow_pairing.as_mut(){
            pair.permits.clear();pair.source_current=false;pair.prepared_tick=None;std::mem::take(&mut pair.reset_requested)
        }else{false};
        if !world.contains_resource::<Assets<Mesh>>() {
            return Err("native stream requires Assets<Mesh>");
        }
        if reset||self.terrain_fade.as_ref().is_some_and(|f|f.should_release(self.stats.ticks)){
            self.clear_terrain_fade(world);
        }
        if !self.initialized {
            terrain_lod_fade::discard_orphans(world);
            // A replacement resource/world epoch cannot leave old renderer
            // entities behind. This marker is exclusive to this adapter.
            self.remove_orphan_parts(world);
            self.initialized = true;
        }
        // Old matched Earth+snow from a different owner is never shown as
        // bare terrain. Preserve compatible hidden Earth/water handles if
        // possible; a new Frost owner will build its own matching shells.
        if reset{self.revoke_active_pairs(world);}
        let delta = self.state.update(&self.observers)?;
        // Observer movements can change either a resident's own ticket or a
        // neighbor's edge subdivisions. Only a topology-neutral real update
        // can retain the complete previously proven request set.
        if !delta.load.is_empty() || !delta.unload.is_empty() || !delta.change_lod.is_empty() {
            self.requests_settled=false;
        }
        self.stats.inspected_chunks = delta.inspected_chunks;
        self.stats.coverage_limited = delta.coverage_limited;
        self.stats.pending_logical_loads = delta.pending_loads;
        self.stats.pending_logical_lod_changes = delta.pending_lod_changes;
        let old_active_count = self.active.len();
        self.reconcile(world);
        if self.active.len()!=old_active_count || !self.mesh_work_drained() {
            self.requests_settled=false;
        }
        // A new desired request/eviction may never retain a third visual
        // LOD or stale new canonical record.
        let stale_fade=self.terrain_fade.as_ref().and_then(TerrainFadeQueue::retired).is_some_and(|p|
            !p.new.request.is_current(&self.state)||self.active.get(&p.new.request.spec.id).is_none_or(|r|
                r.request!=p.new.request||r.earth.entity!=p.new.earth||r.earth.mesh!=p.new.earth_mesh));
        if stale_fade{self.clear_terrain_fade(world);}
        self.apply_frame_and_materials(world)?;
        // Frames/materials were still applied above. Terrain settings are
        // immutable for this resource. With no pending work, observer
        // distances cannot change any build, stage or publish decision.
        // This caches EARTH requests only: snow permits/owner reset and
        // independent dirty shell work still follow their original path.
        let order = if self.requests_settled { Vec::new() } else { self.priority_ids() };
        if self.budget.inline_builds {
            for id in order.iter().copied() {
                if self.stats.built_this_tick >= self.budget.max_builds_per_tick {
                    break;
                }
                let Some(job) = self.request_job(id) else {
                    continue;
                };
                self.stats.built_this_tick += 1;
                self.stats.total_built = self.stats.total_built.saturating_add(1);
                match job.build() {
                    Ok(result) => {
                        self.submit_finished(result);
                    }
                    Err((request, error)) => {
                        self.cancel_job(request);
                        self.stats.error(error);
                    }
                }
            }
        }
        let mut stage_attempts = 0usize;
        for id in order.iter().copied() {
            if stage_attempts >= self.budget.max_stages_per_tick {
                break;
            }
            let Some(result) = self.finished.remove(&id) else {
                continue;
            };
            // Revalidate immediately before actual native asset creation.
            if !result.request.is_current(&self.state)
                || result.geometry.spec != result.request.spec
            {
                self.stats.total_stale_jobs = self.stats.total_stale_jobs.saturating_add(1);
                continue;
            }
            if self
                .staged
                .get(&id)
                .is_some_and(|p| p.request == result.request)
            {
                continue;
            }
            if let Some(old) = self.staged.remove(&id) {
                self.release(world, old);
            }
            stage_attempts += 1;
            match self.stage(world, result) {
                Ok(parts) => {
                    self.staged.insert(id, parts);
                    self.stats.staged_this_tick += 1;
                    self.stats.total_staged = self.stats.total_staged.saturating_add(1);
                }
                Err(error) => self.stats.error(error),
            }
        }
        // Preserve the original pre-build priority order for publication,
        // including the historical unpaired proof route.
        self.publish_order=order;
        self.prepared_observers=Some(self.observers.clone());
        if let Some(pair)=self.snow_pairing.as_mut(){pair.prepared_tick=Some(self.stats.ticks);}
        self.refresh_stats();
        Ok(())
    }
    fn publish(&mut self,world:&mut World){
        if self.snow_pairing.as_ref().is_some_and(|pair|!pair.source_current||pair.prepared_tick!=Some(self.stats.ticks)){
            self.revoke_active_pairs(world);self.publish_order.clear();
            self.refresh_stats();return;
        }
        // Only cheap visibility/handle swaps in this phase. All expensive
        // geometry builds and Mesh insertions have separate small budgets.
        // Each group is bounded by the local residency budget, never global.
        let mut attempted = BTreeSet::new();
        let mut edge_memo = EdgeGroupMemo::default();
        for id in std::mem::take(&mut self.publish_order) {
            if self.stats.activation_groups_this_tick >= self.budget.max_activation_groups_per_tick
            {
                break;
            }
            if attempted.contains(&id) || !self.staged.contains_key(&id) {
                continue;
            }
            match self.compatible_group(id, &mut edge_memo) {
                Some(group) => {
                    attempted.extend(group.iter().copied());
                    if self.snow_pairing_enabled()&&!group.iter().all(|id|self.snow_pair_ready(world,*id)){
                        self.stats.deferred_snow_groups_this_tick+=1;
                        continue;
                    }
                    self.activate_group(world, &group);
                    // Activation changes both active and staged edge witnesses.
                    edge_memo.invalidate();
                }
                None => {
                    attempted.insert(id);
                    self.stats.deferred_edge_groups_this_tick += 1;
                }
            }
        }
        self.refresh_stats();
        if self.stats.last_error.is_none()&&self.applied_frame==Some(self.frame){
            self.published_observers=self.prepared_observers.take().filter(|v|v==&self.observers);
            if !self.requests_settled {
                self.requests_settled = self.mesh_work_drained()
                    && self.active.values().all(|p| p.request.is_current(&self.state));
            }
        } else {
            self.requests_settled=false;
        }
        debug_assert!(self.active.len() <= self.state.settings().max_resident_chunks);
        debug_assert!(self.staged.len() <= self.state.settings().max_resident_chunks);
        debug_assert!(self.finished.len() <= self.state.settings().max_resident_chunks);
    }
    /// Close a revoked owner boundary, including the no-source main menu and
    /// reconnect. Water and Earth remain paired, hidden, and bounded; no
    /// provider other than this stream owns their entity/mesh lifetime.
    fn revoke_active_pairs(&mut self,world:&mut World){
        self.requests_settled=false;
        self.published_observers=None;
        self.clear_terrain_fade(world);
        for (id,parts) in std::mem::take(&mut self.active){
            if !parts.request.is_current(&self.state)||self.staged.contains_key(&id){
                self.release(world,parts);self.stats.unloaded_this_tick+=1;continue;
            }
            for part in parts.parts(){
                if let Some(mut visibility)=world.get_mut::<Visibility>(part.entity){*visibility=Visibility::Hidden;}
                if let Some(mut marker)=world.get_mut::<GlobalStreamChunkPart>(part.entity){marker.staged=true;}
            }
            self.staged.insert(id,parts);
        }
        if let Some(pair)=self.snow_pairing.as_mut(){pair.permits.clear();}
    }
    fn snow_pair_ready(&self,world:&World,id:ChunkId)->bool{
        let Some(pair)=self.snow_pairing.as_ref()else{return true;};
        let Some(p)=pair.permits.get(&id)else{return false;};let Some(staged)=self.staged.get(&id)else{return false;};
        // Hidden for at least one prior extraction interval, not a freshly
        // reserved Commands entity that has not been through the world yet.
        if p.built_tick>=self.stats.ticks||p.request!=staged.request||p.earth!=staged.earth.entity||!p.request.is_current(&self.state){return false;}
        let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
        if world.get::<GlobalStreamChunkPart>(p.earth).is_none_or(|m|!m.staged||m.layer!=StreamSurfaceLayer::Earth||m.request!=p.request)
            ||world.get::<Visibility>(p.earth)!=Some(&Visibility::Hidden)||world.get::<Mesh3d>(p.earth).is_none_or(|m|m.0!=staged.earth.mesh)
            ||meshes.get(&staged.earth.mesh).is_none(){return false;}
        match &p.shell{
            None=>true, // explicitly successful empty canonical shell
            Some((entity,mesh))=>world.get::<ChildOf>(*entity).is_some_and(|p2|p2.parent()==p.earth)
                &&world.get::<Visibility>(*entity)==Some(&Visibility::Inherited)
                &&world.get::<Mesh3d>(*entity).is_some_and(|m|m.0==*mesh)&&meshes.get(mesh).is_some(),
        }
    }

    fn remove_orphan_parts(&mut self, world: &mut World) {
        let orphaned: Vec<_> = {
            let mut query = world.query::<(Entity, &GlobalStreamChunkPart, &Mesh3d)>();
            query
                .iter(world)
                .map(|(entity, _, mesh)| Part {
                    entity,
                    mesh: mesh.0.clone(),
                })
                .collect()
        };
        // A newly inserted resource has no active/staged records. All these
        // marker-owned parts are old orphaned stream results, not caller assets.
        for part in orphaned {
            self.release_part(world, &part);
        }
    }
    fn release_part(&mut self, world: &mut World, part: &Part) {
        world.despawn(part.entity);
        if world
            .resource_mut::<Assets<Mesh>>()
            .remove(part.mesh.id())
            .is_some()
        {
            self.stats.total_released_meshes = self.stats.total_released_meshes.saturating_add(1);
        }
    }
    fn release(&mut self, world: &mut World, parts: ChunkParts) {
        for part in parts.parts() {
            self.release_part(world, part);
        }
    }
    fn reconcile(&mut self, world: &mut World) {
        let removed: Vec<_> = self
            .active
            .iter()
            .filter_map(|(&id, p)| {
                (self.state.resident(id).is_none()
                    || p.parts().any(|part| world.get_entity(part.entity).is_err()))
                .then_some(id)
            })
            .collect();
        for id in removed {
            let record = self.active.remove(&id).unwrap();
            self.release(world, record);
            self.stats.unloaded_this_tick += 1;
        }
        let stale: Vec<_> = self
            .staged
            .iter()
            .filter_map(|(&id, p)| {
                (!p.request.is_current(&self.state)
                    || p.parts().any(|part| world.get_entity(part.entity).is_err()))
                .then_some(id)
            })
            .collect();
        for id in stale {
            let record = self.staged.remove(&id).unwrap();
            self.release(world, record);
            self.stats.total_stale_jobs = self.stats.total_stale_jobs.saturating_add(1);
        }
        let before = self.finished.len();
        self.finished
            .retain(|_, r| r.request.is_current(&self.state));
        self.stats.total_stale_jobs = self
            .stats
            .total_stale_jobs
            .saturating_add((before - self.finished.len()) as u64);
        // Old external jobs may still finish. Their result gate rejects them
        // even after a new job for that same stable chunk has been requested.
        self.inflight.retain(|_, r| r.is_current(&self.state));
    }
    fn apply_frame_and_materials(&mut self, world: &mut World) -> Result<(), &'static str> {
        if self.applied_frame != Some(self.frame) {
            // Validate every translation/rotation before mutating any entity.
            let moves: Result<Vec<_>, &'static str> = self
                .active
                .values()
                .chain(self.staged.values())
                .map(|p| Ok((p, entity_transform(self.frame, p.origin_body)?)))
                .collect();
            for (parts, tr) in moves? {
                for part in parts.parts() {
                    if let Some(mut entity_tr) = world.get_mut::<Transform>(part.entity) {
                        *entity_tr = tr;
                    }
                }
            }
            if self.applied_frame.is_some() {
                self.stats.total_rebases = self.stats.total_rebases.saturating_add(1);
            }
            self.applied_frame = Some(self.frame);
        }
        if self.materials_dirty {
            for p in self.active.values().chain(self.staged.values()) {
                if let Some(mut m) =
                    world.get_mut::<MeshMaterial3d<StandardMaterial>>(p.earth.entity)
                {
                    m.0 = self.materials.earth.clone();
                }
                if let Some(w) = &p.water {
                    if let Some(mut m) = world.get_mut::<MeshMaterial3d<StandardMaterial>>(w.entity)
                    {
                        m.0 = self.materials.water.clone();
                    }
                }
            }
            self.materials_dirty = false;
        }
        Ok(())
    }
    fn stage(
        &self,
        world: &mut World,
        result: GlobalChunkMeshResult,
    ) -> Result<ChunkParts, &'static str> {
        let r = result.request;
        if !r.is_current(&self.state) || r.spec != result.geometry.spec {
            return Err("stale native chunk stage");
        }
        let origin = result.geometry.chunk_origin_body;
        // The native mesh itself is always chunk-relative in BODY axes.
        // On camera frame rebase/rotation only its entity transform changes.
        let chunk_frame = LocalFrame::from_axes(origin, DVec3::X, DVec3::Y, DVec3::Z)?;
        let tr = entity_transform(self.frame, origin)?;
        let earth_mesh = result.geometry.earth_mesh(chunk_frame)?;
        let mut water_mesh = result.geometry.water_mesh(chunk_frame)?;
        // Render-only attributes on the same clipped vertices. Do not change
        // legacy vertex UVs or StandardMaterial when no opt-in palette exists.
        let styled = world.get_resource::<styled_water::WaterPalette>().cloned();
        if styled.is_some() && let Some(mesh) = &mut water_mesh {
            styled_water::prepare_mesh(
                mesh,
                &result.geometry.water.vertices,
                self.terrain.settings().lake_level_m,
            )?;
        }
        let earth = spawn_part(
            world,
            r,
            StreamSurfaceLayer::Earth,
            earth_mesh,
            self.materials.earth.clone(),
            tr,
        );
        let water = water_mesh.map(|m| {
            let part = spawn_part(
                world,
                r,
                StreamSurfaceLayer::Water,
                m,
                self.materials.water.clone(),
                tr,
            );
            if let Some(palette) = &styled {
                palette.apply(&mut world.entity_mut(part.entity));
            }
            part
        });
        Ok(ChunkParts {
            request: r,
            origin_body: origin,
            earth,
            water,
        })
    }
    /// Return a complete dependency component of ready replacement chunks.
    /// A staged chunk may be shown only if every still-active incompatible
    /// neighbour is also replaced in the same exclusive activation step.
    fn compatible_group(
        &self,
        start: ChunkId,
        memo: &mut EdgeGroupMemo,
    ) -> Option<BTreeSet<ChunkId>> {
        let grid = self.state.grid();
        memo.group(start, |id| {
            let next = self.staged.get(&id)?.request;
            if !next.is_current(&self.state) {
                return None;
            }
            let mut deps = Vec::new();
            for edge in ChunkEdge::ALL {
                let neighbor = grid.neighbor(id, edge)?;
                if let Some(active) = self.active.get(&neighbor) {
                    if next.compatible_edge(active.request, grid, edge) {
                        continue;
                    }
                    // The currently visible old neighbor would disagree.
                    let replacement = self.staged.get(&neighbor)?.request;
                    if !replacement.is_current(&self.state)
                        || !next.compatible_edge(replacement, grid, edge)
                    {
                        return None;
                    }
                    deps.push(neighbor);
                }
            }
            Some(deps)
        })
    }
    fn activate_group(&mut self, world: &mut World, group: &BTreeSet<ChunkId>) {
        // No Bevy extraction occurs between these operations: exclusive ECS
        // system replaces the complete dependency group in one Update step.
        // Mesh assets were already staged in bounded previous steps.
        if self.terrain_fade.as_ref().and_then(TerrainFadeQueue::retired).is_some_and(|p|
            group.contains(&p.new.request.spec.id)){self.clear_terrain_fade(world);}
        for &id in group {
            if let Some(old) = self.active.remove(&id) {
                // Only an exact singleton with that frame's real Frost
                // permit and re-certified pristine prior can retire hidden.
                // All other old paths still destructively replace atomically.
                let retired=if group.len()==1{
                    let tick=self.stats.ticks;
                    match (self.staged.get(&id),self.snow_pairing.as_ref().and_then(|p|p.permits.get(&id)),self.terrain_fade.as_mut()){
                        (Some(new),Some(permit),Some(fade))=>fade.try_retire(world,&old,new,permit,tick),
                        _=>false,
                    }
                }else{false};
                if !retired{self.release(world,old);}
            }
        }
        for &id in group {
            let parts = self.staged.remove(&id).expect("preverified staged group");
            for part in parts.parts() {
                if let Some(mut visibility) = world.get_mut::<Visibility>(part.entity) {
                    *visibility = Visibility::Visible;
                }
                if let Some(mut marker) = world.get_mut::<GlobalStreamChunkPart>(part.entity) {
                    marker.staged = false;
                }
            }
            self.active.insert(id, parts);
        }
        self.stats.activated_this_tick += group.len();
        self.stats.activation_groups_this_tick += 1;
        self.stats.largest_activation_group_this_tick = self
            .stats
            .largest_activation_group_this_tick
            .max(group.len());
        self.stats.total_activated = self
            .stats
            .total_activated
            .saturating_add(group.len() as u64);
    }
    fn refresh_stats(&mut self) {
        self.stats.active_chunks = self.active.len();
        self.stats.staged_chunks = self.staged.len();
        self.stats.desired_chunks = self.state.resident_count();
        self.stats.finished_cpu_chunks = self.finished.len();
        self.stats.inflight_chunks = self.inflight.len();
        let retired=self.terrain_fade.as_ref().and_then(TerrainFadeQueue::retired);
        self.stats.visual_retired_earth_assets=usize::from(retired.is_some());
        self.stats.visual_retired_snow_assets=usize::from(retired.is_some_and(RetiredTerrainPair::shell_claimed));
        self.stats.owned_mesh_assets = self.active.values().chain(self.staged.values())
            .map(ChunkParts::count_meshes).sum::<usize>()+self.stats.visual_retired_earth_assets;
    }
}

fn entity_transform(frame: LocalFrame, origin_body: DVec3) -> Result<Transform, &'static str> {
    let translation = frame.body_to_local(origin_body).as_vec3();
    let rotation = Quat::from_mat3(&Mat3::from_cols(
        frame.vector_to_local(DVec3::X).as_vec3(),
        frame.vector_to_local(DVec3::Y).as_vec3(),
        frame.vector_to_local(DVec3::Z).as_vec3(),
    ))
    .normalize();
    if !translation.is_finite() || !rotation.is_finite() {
        return Err("global stream transform overflow");
    }
    Ok(Transform::from_translation(translation).with_rotation(rotation))
}
fn spawn_part(
    world: &mut World,
    request: ChunkMeshRequest,
    layer: StreamSurfaceLayer,
    mesh: Mesh,
    material: Handle<StandardMaterial>,
    transform: Transform,
) -> Part {
    let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let entity = world
        .spawn((
            Name::new(format!(
                "Global forest {:?} {} {:?}",
                layer, request.spec.id.0, request.spec.lod
            )),
            Mesh3d(handle.clone()),
            MeshMaterial3d(material),
            transform,
            Visibility::Hidden,
            GlobalStreamChunkPart {
                request,
                layer,
                staged: true,
            },
        ))
        .id();
    Part {
        entity,
        mesh: handle,
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobalStreamingRenderSet;
#[derive(SystemSet,Clone,Copy,Debug,PartialEq,Eq,Hash)]
pub(crate) struct GlobalStreamingStageSet;
#[derive(SystemSet,Clone,Copy,Debug,PartialEq,Eq,Hash)]
pub(crate) struct GlobalStreamingPublishSet;
/// Claimed by a unified entry with an embedded renderer. A later accidental
/// standalone resource must not tick or evict the entry's owned mesh parts.
#[derive(Resource)]
pub(crate) struct GlobalStreamExclusiveClaim;
#[derive(Default)]
pub struct GlobalStreamingRenderPlugin;
impl Plugin for GlobalStreamingRenderPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(Update,(GlobalStreamingStageSet,GlobalStreamingPublishSet).chain().in_set(GlobalStreamingRenderSet))
            .add_systems(Update,global_stream_render_tick.in_set(GlobalStreamingStageSet))
            .add_systems(Update,global_stream_publish_tick.in_set(GlobalStreamingPublishSet));
    }
}
/// Exclusive main-world system, safe to order after camera movement/rebase.
/// Callers may also explicitly schedule this system instead of the plugin.
pub fn global_stream_render_tick(world: &mut World) {
    if world.contains_resource::<GlobalStreamExclusiveClaim>()
        || !world.contains_resource::<GlobalStreamRender>()
    {
        return;
    }
    world.resource_scope(|world, mut renderer: Mut<GlobalStreamRender>| {
        let result=if renderer.snow_pairing_enabled(){renderer.prepare(world)}else{renderer.tick(world)};
        if let Err(error)=result{renderer.stats.error(error);renderer.refresh_stats();}
    });
}
fn global_stream_publish_tick(world:&mut World){
    if world.contains_resource::<GlobalStreamExclusiveClaim>()||!world.get_resource::<GlobalStreamRender>().is_some_and(GlobalStreamRender::snow_pairing_enabled){return;}
    world.resource_scope(|world,mut renderer:Mut<GlobalStreamRender>|renderer.publish(world));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::WaterKind;
    use bevy::mesh::VertexAttributeValues;

    // Reference traversal matches the pre-memo publication search: one
    // request expansion per visited node and immediate failure at a blocker.
    fn reference_edge_group(
        start: ChunkId,
        mut expand: impl FnMut(ChunkId) -> Option<Vec<ChunkId>>,
    ) -> Option<BTreeSet<ChunkId>> {
        let mut group = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(id) = queue.pop_front() {
            if group.insert(id) {
                queue.extend(expand(id)?);
            }
        }
        Some(group)
    }

    #[test]
    fn delayed_edge_chain_expands_each_row_only_once() {
        let n = 240u32;
        let chain = |id: ChunkId| (id.0 + 1 < n).then(|| vec![ChunkId(id.0 + 1)]);
        let mut memo = EdgeGroupMemo::default();
        let (mut original_visits, mut memo_visits) = (0, 0);
        for id in (0..n).map(ChunkId) {
            assert_eq!(
                memo.group(id, |r| {
                    memo_visits += 1;
                    chain(r)
                }),
                reference_edge_group(id, |r| {
                    original_visits += 1;
                    chain(r)
                })
            );
        }
        assert_eq!(original_visits, n * (n + 1) / 2);
        assert_eq!(memo_visits, n);
        assert_eq!(memo.blocked.len(), n as usize);

        // A newly staged last tile is reconsidered on the next publish.
        let mut memo = EdgeGroupMemo::default();
        let reachable = memo.group(ChunkId(0), |r| {
            if r.0 + 1 == n {
                Some(Vec::new())
            } else {
                chain(r)
            }
        });
        assert_eq!(reachable, Some((0..n).map(ChunkId).collect()));
    }

    #[test]
    fn directed_blocker_does_not_invalidate_independent_ready_branch() {
        // 0 -> {1,2}; 1 -> missing 3; 2 -> 4 -> 2 (ready cycle).
        // 5 depends only on 2 and remains ready, despite the failed 0.
        let expand = |id: ChunkId| {
            Some(match id.0 {
                0 => vec![ChunkId(1), ChunkId(2)],
                1 => vec![ChunkId(3)],
                2 => vec![ChunkId(4)],
                4 | 5 => vec![ChunkId(2)],
                _ => return None,
            })
        };
        let mut memo = EdgeGroupMemo::default();
        let mut visits = 0;
        for id in [0, 1, 2, 4, 5, 3].map(ChunkId) {
            assert_eq!(
                memo.group(id, |r| {
                    visits += 1;
                    expand(r)
                }),
                reference_edge_group(id, expand)
            );
        }
        assert_eq!(memo.blocked, [0, 1, 3].map(ChunkId).into_iter().collect());
        assert_eq!(visits, 6);
    }

    #[test]
    fn activation_invalidates_cached_dependency_closure() {
        let (a, b) = (ChunkId(0), ChunkId(1));
        let mut memo = EdgeGroupMemo::default();
        let mut rows = BTreeMap::from([(a, vec![b]), (b, Vec::new())]);
        assert_eq!(memo.group(a, |id| rows.get(&id).cloned()), Some(BTreeSet::from([a, b])));
        assert_eq!(memo.group(b, |id| rows.get(&id).cloned()), Some(BTreeSet::from([b])));

        // Once b activates, it no longer has a staged row; a's now-compatible
        // active neighbour needs no replacement. An old closure would wrongly
        // demand b's removed staged row. Production calls invalidate exactly
        // after activate_group, before examining another start.
        rows.remove(&b);
        rows.insert(a, Vec::new());
        memo.invalidate();
        assert_eq!(memo.group(a, |id| rows.get(&id).cloned()), Some(BTreeSet::from([a])));
        assert_eq!(memo.group(b, |id| rows.get(&id).cloned()), None);
    }

    #[test]
    fn edge_memo_matches_reference_for_all_three_node_directed_graphs() {
        let ids = [0, 1, 2].map(ChunkId);
        for absent in 0u32..8 {
            for edges in 0u32..512 {
                let expand = |id: ChunkId| {
                    (absent & (1 << id.0) == 0).then(|| {
                        ids.into_iter()
                            .filter(|&other| edges & (1 << (3 * id.0 + other.0)) != 0)
                            .collect::<Vec<_>>()
                    })
                };
                for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
                    let mut memo = EdgeGroupMemo::default();
                    for id in order.map(ChunkId) {
                        assert_eq!(
                            memo.group(id, expand),
                            reference_edge_group(id, expand),
                            "absent={absent} edges={edges} start={id:?}"
                        );
                    }
                }
            }
        }
    }

    fn settings() -> StreamingSettings {
        StreamingSettings {
            near_m: 60.,
            mid_m: 110.,
            far_m: 175.,
            lod_hysteresis_m: 8.,
            retain_hysteresis_m: 20.,
            max_resident_chunks: 80,
            max_query_chunks: 400,
            max_loads_per_update: 8,
            max_lod_updates_per_update: 8,
            ..Default::default()
        }
    }
    fn budget() -> GlobalStreamBudget {
        GlobalStreamBudget {
            max_builds_per_tick: 3,
            max_stages_per_tick: 2,
            max_activation_groups_per_tick: 4,
            inline_builds: true,
        }
    }
    fn material_assets() -> (Assets<StandardMaterial>, GlobalStreamMaterials) {
        let mut mats = Assets::<StandardMaterial>::default();
        let earth = mats.add(StandardMaterial {
            base_color: Color::srgb(0.25, 0.44, 0.21),
            ..default()
        });
        let water = mats.add(StandardMaterial {
            base_color: Color::srgb(0.19, 0.5, 0.61),
            ..default()
        });
        (mats, GlobalStreamMaterials { earth, water })
    }
    fn make_app(terrain: Arc<ForestTerrain>, q: DVec3, budget: GlobalStreamBudget) -> App {
        let f = LocalFrame::from_radial(terrain.ground_position(q).unwrap(), q).unwrap();
        let (mats, materials) = material_assets();
        let mut stream =
            GlobalStreamRender::new(1, terrain, settings(), f, materials, budget).unwrap();
        stream.set_observers(&[q]).unwrap();
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(mats);
        app.insert_resource(stream);
        app.add_plugins(GlobalStreamingRenderPlugin);
        app
    }
    fn assert_invariants(app: &App) {
        let world = app.world();
        let r = world.resource::<GlobalStreamRender>();
        let cap = r.state.settings().max_resident_chunks;
        assert!(r.active.len() <= cap && r.staged.len() <= cap && r.finished.len() <= cap);
        assert!(r.stats.built_this_tick <= r.budget.max_builds_per_tick);
        assert!(r.stats.staged_this_tick <= r.budget.max_stages_per_tick);
        assert!(r.stats.activation_groups_this_tick <= r.budget.max_activation_groups_per_tick);
        assert!(r.stats.activated_this_tick <= cap);
        assert!(r.stats.owned_mesh_assets <= cap * 4);
        assert!(r.stats.last_error.is_none(), "{:?}", r.stats.last_error);
        let assets = world.resource::<Assets<Mesh>>();
        let mut mesh_ids = BTreeSet::new();
        for (is_staged, records) in [(false, &r.active), (true, &r.staged)] {
            for p in records.values() {
                for part in p.parts() {
                    let marker = world.get::<GlobalStreamChunkPart>(part.entity).unwrap();
                    assert_eq!(marker.request, p.request);
                    assert_eq!(marker.staged, is_staged);
                    let visible = world.get::<Visibility>(part.entity).unwrap();
                    assert_eq!(
                        *visible,
                        if is_staged {
                            Visibility::Hidden
                        } else {
                            Visibility::Visible
                        }
                    );
                    assert_eq!(
                        world.get::<Mesh3d>(part.entity).unwrap().0.id(),
                        part.mesh.id()
                    );
                    let mesh = assets.get(&part.mesh).unwrap();
                    assert!(mesh.count_vertices() > 0 && mesh.indices().unwrap().len() > 0);
                    assert!(mesh_ids.insert(part.mesh.id()));
                    let mat = world
                        .get::<MeshMaterial3d<StandardMaterial>>(part.entity)
                        .unwrap();
                    assert_eq!(
                        mat.0.id(),
                        match marker.layer {
                            StreamSurfaceLayer::Earth => r.materials.earth.id(),
                            StreamSurfaceLayer::Water => r.materials.water.id(),
                        }
                    );
                }
            }
        }
        assert_eq!(mesh_ids.len(), r.stats.owned_mesh_assets);
        // All *visible existing* adjacent chunks agree on common boundary
        // segmentation, including a partial staging queue during movement.
        for (&id, p) in &r.active {
            for edge in ChunkEdge::ALL {
                let n = r.state.grid().neighbor(id, edge).unwrap();
                if let Some(other) = r.active.get(&n) {
                    assert!(
                        p.request
                            .compatible_edge(other.request, r.state.grid(), edge),
                        "visible edge mismatch {id:?} {n:?}"
                    );
                }
            }
        }
    }
    fn settle(app: &mut App) {
        for _ in 0..180 {
            app.update();
            assert_invariants(app);
            let r = app.world().resource::<GlobalStreamRender>();
            if r.active.len() == r.state.resident_count()
                && r.staged.is_empty()
                && r.finished.is_empty()
                && r.stats.pending_logical_loads == 0
                && r.stats.pending_logical_lod_changes == 0
                && r.active.values().all(|p| p.request.is_current(&r.state))
            {
                return;
            }
        }
        let r = app.world().resource::<GlobalStreamRender>();
        panic!(
            "stream failed to settle: {:?} active={} staged={}",
            r.stats,
            r.active.len(),
            r.staged.len()
        );
    }

    #[test]
    fn settled_request_proof_skips_ranking_then_recovers_after_reconcile_and_topology_changes() {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let q = DVec3::new(0.13, 1., -0.07);
        let mut app = make_app(terrain, q, budget());
        settle(&mut app);
        app.world_mut().resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
            assert!(stream.requests_settled);
            let builds = stream.stats.total_built;
            let ids: Vec<_> = stream.active.values().map(|p| (p.request, p.earth.entity)).collect();
            for dirs in [[q], [q * 2.], [q]] {
                stream.set_observers(&dirs).unwrap();
                stream.prepare(world).unwrap();
                assert!(stream.requests_settled);
                assert!(stream.publish_order.is_empty(), "no ranking pass for settled Earth");
                stream.publish(world);
                assert_eq!(stream.stats.total_built, builds);
                assert_eq!(stream.active.values().map(|p| (p.request, p.earth.entity)).collect::<Vec<_>>(), ids);
                assert_eq!(stream.published_observers(), Some(&dirs[..]));
            }

            // Actual owned ECS entity loss is noticed before using the cache,
            // even with unchanged observer and logical reservations.
            let (_, earth) = ids[0];
            world.despawn(earth);
            stream.prepare(world).unwrap();
            assert!(!stream.requests_settled);
            assert!(!stream.publish_order.is_empty());
            assert!(stream.stats.unloaded_this_tick > 0);
            stream.publish(world);
        });
        settle(&mut app);
        app.world_mut().resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
            assert!(stream.requests_settled);
            stream.set_observers(&[-q]).unwrap();
            stream.prepare(world).unwrap();
            assert!(!stream.requests_settled);
            assert!(!stream.publish_order.is_empty());
            stream.publish(world);
        });
        settle(&mut app);
        app.world_mut().resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
            assert!(stream.requests_settled);
            stream.enable_snow_pairing();
            stream.prepare(world).unwrap();
            assert!(!stream.requests_settled);
            assert!(!stream.staged_snow_jobs().is_empty());
            stream.publish(world);
            assert!(stream.active.is_empty(), "unconfirmed Frost cannot expose bare Earth");
        });
    }

    #[test]
    fn ranked_staged_subset_matches_original_per_comparison_priority() {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let mut app = make_app(terrain, DVec3::Y, budget());
        app.world_mut().resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
            assert!(stream.staged_snow_jobs().is_empty());
            stream.enable_snow_pairing();
            for q in [DVec3::Y * 3., DVec3::new(0.08, 1., 0.) * 7., -DVec3::Y] {
                stream.set_observers(&[q, DVec3::Y * 2.]).unwrap();
                stream.prepare(world).unwrap();
                let grid = stream.state.grid();
                let score = |id| {
                    let lod = stream.state.resident(id).unwrap().lod;
                    let missing = !stream.active.contains_key(&id);
                    let pinned = stream.observers.iter().any(|&v| grid.cell_for(v) == Some(id));
                    let blocked = !stream.staged.contains_key(&id) && stream.active.get(&id).is_some_and(|active| {
                        stream.staged.values().any(|p| ChunkEdge::ALL.into_iter().any(|edge|
                            grid.neighbor(p.request.spec.id, edge) == Some(id)
                                && !p.request.compatible_edge(active.request, grid, edge)))
                    });
                    let priority = match (pinned, blocked, missing, lod) {
                        (true, _, _, _) => 0u8, (_, true, _, _) => 1,
                        (_, _, true, ChunkLod::Near) => 2, (_, _, true, ChunkLod::Mid) => 3,
                        (_, _, false, ChunkLod::Near) => 4, (_, _, true, _) => 5, _ => 6,
                    };
                    let center = grid.center(id).unwrap();
                    let distance = stream.observers.iter().filter_map(|&v| {
                        let max = v.abs().max_element();
                        (max > 0.).then(|| center.distance_squared((v / max).normalize()))
                    }).fold(f64::INFINITY, f64::min);
                    (priority, lod, distance)
                };
                let mut expected: Vec<_> = stream.state.residents().map(|r| r.id()).collect();
                expected.sort_by(|&a, &b| {
                    let s = score(a); let t = score(b);
                    s.0.cmp(&t.0).then_with(|| s.1.cmp(&t.1))
                        .then_with(|| s.2.total_cmp(&t.2)).then_with(|| a.cmp(&b))
                });
                assert_eq!(stream.priority_ids(), expected);
                expected.retain(|id| stream.staged.contains_key(id));
                assert!(!expected.is_empty());
                assert_eq!(stream.staged_snow_jobs().into_iter().map(|r| r.0).collect::<Vec<_>>(), expected);
            }
        });
    }

    #[test]
    fn actual_ecs_earth_water_meshes_and_rebase_without_rebuild() {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let grid = ChunkGrid::new(settings().graph_face_side).unwrap();
        let lake = (0..grid.chunk_count())
            .map(|i| grid.center(ChunkId(i as u32)).unwrap())
            .find(|&q| terrain.sample(q).unwrap().water == WaterKind::Lake)
            .unwrap();
        let mut app = make_app(terrain.clone(), lake, budget());
        settle(&mut app);
        let (id, old_frame, old_entities, old_total, old_body, old_mesh_id) = {
            let world = app.world();
            let r = world.resource::<GlobalStreamRender>();
            let id = r.state.grid().cell_for(lake).unwrap();
            let parts = r.active.get(&id).unwrap();
            assert!(
                parts.water.is_some(),
                "lake must be actual visible water mesh"
            );
            let mesh = world
                .resource::<Assets<Mesh>>()
                .get(&parts.earth.mesh)
                .unwrap();
            let VertexAttributeValues::Float32x3(p) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("invalid native vertex layout");
            };
            let tr = world.get::<Transform>(parts.earth.entity).unwrap();
            let point = tr.translation + tr.rotation * Vec3::from_array(p[0]);
            (
                id,
                r.frame,
                r.active
                    .values()
                    .flat_map(|p| p.parts().map(|p| p.entity))
                    .collect::<Vec<_>>(),
                r.stats.total_built,
                r.frame.local_to_body(point.as_dvec3()),
                parts.earth.mesh.id(),
            )
        };
        let q = (lake + DVec3::Y * 0.018 + DVec3::Z * 0.012).normalize();
        let frame = LocalFrame::from_radial(terrain.ground_position(q).unwrap(), q).unwrap();
        assert_ne!(frame, old_frame);
        app.world_mut()
            .resource_mut::<GlobalStreamRender>()
            .set_frame(frame);
        app.update();
        assert_invariants(&app);
        let world = app.world();
        let r = world.resource::<GlobalStreamRender>();
        let parts = r.active.get(&id).unwrap();
        assert_eq!(parts.earth.mesh.id(), old_mesh_id);
        assert_eq!(r.stats.total_built, old_total);
        assert_eq!(r.stats.built_this_tick, 0);
        assert_eq!(r.stats.staged_this_tick, 0);
        assert_eq!(r.stats.total_rebases, 1);
        assert_eq!(
            r.active
                .values()
                .flat_map(|p| p.parts().map(|p| p.entity))
                .collect::<Vec<_>>(),
            old_entities
        );
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&parts.earth.mesh)
            .unwrap();
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("invalid position");
        };
        let tr = world.get::<Transform>(parts.earth.entity).unwrap();
        let body =
            frame.local_to_body((tr.translation + tr.rotation * Vec3::from_array(p[0])).as_dvec3());
        let error = body.distance(old_body);
        assert!(error < 0.001);
        assert_eq!(
            world.resource::<Assets<Mesh>>().len(),
            r.stats.owned_mesh_assets
        );
        println!(
            "GLOBAL_STREAM_ECS active={} true_mesh_assets={} water_chunks={} rebase_body_error_m={error:.9}",
            r.active.len(),
            r.stats.owned_mesh_assets,
            r.active.values().filter(|p| p.water.is_some()).count()
        );
    }

    #[test]
    fn walk_across_cube_seam_only_compatible_visible_groups_and_bounded_staging() {
        let terrain = Arc::new(ForestTerrain::new(95, 2000.).unwrap());
        let direction = |i: usize| {
            let a = std::f64::consts::FRAC_PI_4 - 0.18 + i as f64 * 0.001;
            DVec3::new(a.cos(), 0.05, a.sin()).normalize()
        };
        let mut app = make_app(terrain, direction(0), budget());
        settle(&mut app);
        let (mut largest, mut deferred, mut max_active, mut max_meshes) = (0, 0, 0, 0);
        let mut faces = BTreeSet::new();
        for i in 1..=360 {
            let q = direction(i);
            app.world_mut()
                .resource_mut::<GlobalStreamRender>()
                .set_observers(&[q])
                .unwrap();
            app.update();
            assert_invariants(&app);
            let r = app.world().resource::<GlobalStreamRender>();
            let id = r.state.grid().cell_for(q).unwrap();
            assert!(
                r.observers_ready(),
                "walking camera chunk went absent at step {i}, stats={:?}",
                r.stats
            );
            faces.insert(r.state.grid().cell_coords(id).unwrap().0);
            largest = largest.max(r.stats.largest_activation_group_this_tick);
            deferred += r.stats.deferred_edge_groups_this_tick;
            max_active = max_active.max(r.active.len());
            max_meshes = max_meshes.max(r.stats.owned_mesh_assets);
        }
        settle(&mut app);
        let r = app.world().resource::<GlobalStreamRender>();
        assert_eq!(faces.len(), 2);
        assert!(
            largest >= 2,
            "test must exercise a true grouped replacement"
        );
        assert!(deferred > 0, "test must exercise part-ready edge wait");
        println!(
            "GLOBAL_STREAM_WALK steps=360 distance=720m faces={} max_active={max_active} max_mesh_assets={max_meshes} largest_atomic_group={largest} deferred_groups={deferred} total_built={}",
            faces.len(),
            r.stats.total_built
        );
    }

    #[test]
    fn stale_external_result_rejected_and_deactivate_frees_only_owned_assets() {
        let terrain = Arc::new(ForestTerrain::new(237, 2000.).unwrap());
        let q = DVec3::X;
        let mut b = budget();
        b.inline_builds = false;
        let mut app = make_app(terrain.clone(), q, b);
        let sentinel = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1., 1., 1.)));
        app.update();
        let job = {
            let mut r = app.world_mut().resource_mut::<GlobalStreamRender>();
            let id = r.state.grid().cell_for(q).unwrap();
            r.request_job(id).unwrap()
        };
        let old = job.build().unwrap();
        let old_ticket = old.request.ticket;
        app.world_mut()
            .resource_mut::<GlobalStreamRender>()
            .set_observers(&[-q])
            .unwrap();
        app.update();
        assert_invariants(&app);
        let job = {
            let mut r = app.world_mut().resource_mut::<GlobalStreamRender>();
            assert!(!r.state.accepts(old_ticket));
            assert!(!r.submit_finished(old));
            let id = r.state.grid().cell_for(-q).unwrap();
            r.request_job(id).unwrap()
        };
        let result = job.build().unwrap();
        assert!(
            app.world_mut()
                .resource_mut::<GlobalStreamRender>()
                .submit_finished(result)
        );
        app.update();
        assert_invariants(&app);
        let active = {
            let r = app.world().resource::<GlobalStreamRender>();
            assert_eq!(r.active_count(), 1);
            assert!(r.stats.total_stale_jobs >= 1);
            let id = r.state.grid().cell_for(-q).unwrap();
            r.active_entities(id).unwrap().0
        };
        app.world_mut()
            .resource_mut::<GlobalStreamRender>()
            .deactivate();
        app.update();
        assert_invariants(&app);
        let r = app.world().resource::<GlobalStreamRender>();
        assert_eq!(r.active_count(), 0);
        assert_eq!(r.staged_count(), 0);
        assert_eq!(r.stats.owned_mesh_assets, 0);
        assert!(app.world().get_entity(active).is_err());
        let assets = app.world().resource::<Assets<Mesh>>();
        assert_eq!(assets.len(), 1);
        assert!(assets.get(&sentinel).is_some());
    }

    #[test]
    fn replacement_world_resource_cleans_old_epoch_entities_and_meshes() {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let mut app = make_app(terrain.clone(), DVec3::X, budget());
        settle(&mut app);
        let (old_entities, materials) = {
            let r = app.world().resource::<GlobalStreamRender>();
            (
                r.active
                    .values()
                    .flat_map(|p| p.parts().map(|p| p.entity))
                    .collect::<Vec<_>>(),
                r.materials.clone(),
            )
        };
        let q = -DVec3::X;
        let frame = LocalFrame::from_radial(terrain.ground_position(q).unwrap(), q).unwrap();
        let mut fresh =
            GlobalStreamRender::new(2, terrain, settings(), frame, materials, budget()).unwrap();
        fresh.set_observers(&[q]).unwrap();
        app.insert_resource(fresh);
        app.update();
        assert_invariants(&app);
        assert!(
            old_entities
                .iter()
                .all(|&e| app.world().get_entity(e).is_err())
        );
        let r = app.world().resource::<GlobalStreamRender>();
        assert!(
            r.active
                .values()
                .all(|p| p.request.ticket.stream_epoch == 2)
        );
        assert_eq!(
            app.world().resource::<Assets<Mesh>>().len(),
            r.stats.owned_mesh_assets
        );
    }
}
