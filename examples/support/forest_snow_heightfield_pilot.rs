//! Opt-in, presentation-only full Near chunk heightfield experiment. The
//! existing paired Earth/Snow owner and canonical Frost receipts remain intact.
//! A second shell is never drawn over the exact CPU fallback: prime with an
//! unconditional-discard material, observe the actual render world, then swap
//! the material binding and suppress only the same owned fallback entity.
use super::*;
use crate::global_snow_heightfield::{
    SnowHeightfieldPage, SnowHeightfieldRect, SnowHeightfieldUpload, SnowSimpleContourRun, certify_live_pilot_boundary, changed_guard_edges, guard_cells,
};
use crate::global_snow_heightfield_material::{
    MAX_SNOW_CONTOUR_WALL_SEGMENTS, SNOW_CONTOUR_WALL_RECORD_BYTES, SnowContourWallMaterial,
    SnowContourWallRecord as GpuWallRecord, SnowHeightfieldMaterial, SnowHeightfieldPlugin,
    exact_heightfield_image, padded_snow_aabb, snow_contour_wall_buffer,
    snow_contour_wall_capacity, snow_contour_wall_material, snow_contour_wall_mesh,
    bind_heightfield_history, snow_heightfield_mapped_material, valid_virtual_core, snow_heightfield_with_road_tint, exact_road_tint_image, snow_heightfield_road_tint_binding, snow_heightfield_rebind, snow_contour_wall_buffer_with_capacity, snow_contour_wall_buffer_rows, snow_heightfield_two_slot_payload_bytes,
};
use bevy::{
    asset::{AssetId, RenderAssetUsages, UntypedAssetId},
    camera::{primitives::Aabb, visibility::{NoFrustumCulling, RenderLayers}},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::VertexAttributeValues,
    pbr::{PreparedMaterial, RenderMaterialInstances, SpecializedMaterialPipelineCache},
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::{
            BufferId, Extent3d, Origin3d, PipelineCache, TexelCopyBufferLayout, TexelCopyTextureInfo,
            TextureAspect, TextureDimension, TextureFormat, TextureId, TextureUsages,
        },
        renderer::RenderQueue,
        storage::{GpuShaderBuffer, ShaderBuffer},
        sync_world::MainEntity,
        texture::GpuImage,
        view::{ExtractedView, RenderVisibleEntities, RetainedViewEntity},
    },
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
    ecs::system::SystemParam,
};
use std::{collections::BTreeSet,sync::atomic::{AtomicU64, Ordering}};

// Only one currently selected Near chunk. No entire planet allocation.
const MAX_BYTES: usize = 24 * 1024 * 1024;
// One bounded pair; overflow revokes the optional lease rather than resizing visible assets.
const LEASE_WALL_CAPACITY: usize = 10_240;
const MAX_SIDE: u32 = 8192;
const MAX_JOURNAL_KEYS: usize = 131_072;
const MAX_JOURNAL_RECEIPTS: usize = 256;
// Whole page is bounded independently of per-frame queue traffic.
const MAX_PATCH_TOTAL_BYTES: usize = MAX_BYTES;
const MAX_PATCH_TOTAL_RECTS: usize = 1024;
const MAX_PATCH_FRAME_BYTES: usize = 2 * 1024 * 1024;
const MAX_PATCH_FRAME_RECTS: usize = 64;
const MAPS: [&str; 3] = [
    "forest/claude/texturen/schnee_basecolor.png",
    "forest/claude/texturen/schnee_normal.png",
    "forest/claude/texturen/schnee_orm.png",
];

/// Direct Solo only. Every source sequence must come from the actual bridge
/// attribution; unknown vehicle/robot/restore gaps force a fresh baseline.
#[derive(Default)]
pub(super) struct RegionJournal {
    generation: u64,
    last: Option<u64>,
    rows: BTreeMap<u64, Vec<thaw::FrostTileKey>>,
    total: usize,
    scope: Option<JournalScope>,
    latest_guard_change:Option<u64>,
}
#[derive(Default)]
pub(super) struct PilotJournal { lanes:[RegionJournal;2], pair:bool }
impl std::ops::Deref for PilotJournal {type Target=RegionJournal;fn deref(&self)->&RegionJournal{&self.lanes[0]}}
impl std::ops::DerefMut for PilotJournal {fn deref_mut(&mut self)->&mut RegionJournal{&mut self.lanes[0]}}
impl PilotJournal {
    pub(super) fn observe(&mut self,tick:&global_session_bridge::SessionTick,source:Option<u64>){
        self.lanes[0].observe(tick,source);
        if self.pair{self.lanes[1].observe(tick,source);}
    }
    pub(super) fn reset(&mut self,source:Option<u64>){for lane in &mut self.lanes{lane.reset(source);}}
    pub(super) fn covers_region(&self,id:usize,generation:u64,base:u64,target:u64)->bool{
        self.lanes.get(id).is_some_and(|j|j.covers_lease(generation,base,target))
    }
    pub(super) fn pristine_guard_since(&self,rect:SnowHeightfieldRect,base:u64,target:u64,generation:u64)->bool{
        self.lanes.iter().any(|lane|lane.pristine_guard_since(rect,base,target,generation))
    }
}
#[derive(Clone, Copy)]
struct JournalScope {
    rect: SnowHeightfieldRect,
    tile_edge: u32,
    guard:u32,
}
impl JournalScope {
    fn includes(self, key: thaw::FrostTileKey) -> bool {
        let r = self.rect;
        if key.face != r.face || self.tile_edge == 0 {
            return false;
        }
        // A live pilot has pristine same-face edges. One actual extra cell
        // on every side includes its gutter; pristine bands are separately
        // re-certified by refresh_dirty_tiles from the new canonical cut.
        let edge = u64::from(self.tile_edge);
        let x = u64::from(key.x) * edge;
        let y = u64::from(key.y) * edge;
        let x0 = u64::from(r.x0.saturating_sub(1));
        let y0 = u64::from(r.y0.saturating_sub(1));
        let x1 = u64::from(r.x0) + u64::from(r.width) + 1;
        let y1 = u64::from(r.y0) + u64::from(r.height) + 1;
        x < x1 && y < y1 && x + edge > x0 && y + edge > y0
    }
}
impl RegionJournal {
    pub(super) fn reset(&mut self, source: Option<u64>) {
        if let Some(next) = self.generation.checked_add(1) {
            self.generation = next;
            self.last = source;
        } else {
            self.last = None;
        }
        self.rows.clear();
        self.total = 0;
        self.scope = None; self.latest_guard_change=None;
    }
    pub(super) fn observe(
        &mut self,
        tick: &global_session_bridge::SessionTick,
        source: Option<u64>,
    ) {
        let result = (|| -> Option<()> {
            let end = source?;
            let mut seq = self.last?;
            if !matches!(
                &tick.authority,
                global_session_bridge::SessionFrameAuthority::Solo(_)
            ) {
                return None;
            }
            let rows = tick.confirmed_direct_receipts().ok()?;
            for row in rows {
                seq = seq.checked_add(1)?;
                if row.sequence != seq || row.sequence > end {
                    return None;
                }
                if row.delta.changed_cells == 0 && !row.delta.changed_tiles.is_empty() {
                    return None;
                }
                if row.delta.changed_cells != 0 && row.delta.changed_tiles.is_empty() {
                    return None;
                }
                // Canonical receipts already own the exact tile keys. Copy
                // only relevant keys; dedup is done by the detached data
                // worker, avoiding a large tree sort on the game thread.
                let mut keys = Vec::new();
                for key in row.delta.changed_tiles.iter().map(|t| t.key) {
                    let guard=self.scope.is_some_and(|scope|changed_guard_edges(scope.rect,key,scope.tile_edge,scope.guard).into_iter().any(|e|e));
                    if guard{self.latest_guard_change=Some(seq);}
                    if !guard && self.scope.is_some_and(|scope| !scope.includes(key)) {
                        continue;
                    }
                    if self
                        .total
                        .checked_add(keys.len())
                        .is_none_or(|n| n >= MAX_JOURNAL_KEYS)
                    {
                        return None;
                    }
                    keys.push(key);
                }
                self.total = self.total.checked_add(keys.len())?;
                if self.rows.len() >= MAX_JOURNAL_RECEIPTS {
                    return None;
                }
                self.rows.insert(seq, keys);
            }
            if seq != end {
                return None;
            }
            self.last = Some(end);
            Some(())
        })();
        if result.is_none() {
            self.reset(source);
        }
    }
    fn keys(&self, base: u64, target: u64) -> Option<Vec<thaw::FrostTileKey>> {
        if target <= base
            || self.last.is_none_or(|last| last < target)
            || target - base > MAX_JOURNAL_RECEIPTS as u64
        {
            return None;
        }
        let mut keys = Vec::new();
        for seq in base.checked_add(1)?..=target {
            let row = self.rows.get(&seq)?;
            if keys
                .len()
                .checked_add(row.len())
                .is_none_or(|n| n > MAX_JOURNAL_KEYS)
            {
                return None;
            }
            keys.extend_from_slice(row);
        }
        Some(keys)
    }
    pub(super) fn pristine_guard_since(&self,rect:SnowHeightfieldRect,certified:u64,now:u64,generation:u64)->bool{
        self.scope.is_some_and(|s|s.rect==rect) && self.generation==generation && self.last==Some(now)
        && certified<=now && self.latest_guard_change.is_none_or(|seq|seq<=certified)
    }
    pub(super) fn covers_lease(&self,generation:u64,base:u64,target:u64)->bool{
        self.generation==generation && self.last==Some(target) && base<=target && target-base<=MAX_JOURNAL_RECEIPTS as u64 && (base==target || (base+1..=target).all(|seq|self.rows.contains_key(&seq)))
    }
    fn prune(&mut self, through: u64) {
        self.rows.retain(|seq, _| *seq > through);
        self.total = self.rows.values().map(Vec::len).sum();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    lane:usize,multi:bool,
    epoch: u64,
    journal_generation: u64,
    world: replica::WorldIdentity,
    source: u64,
    area_bits: u64,
    id: ChunkId,
    parent: Entity,
    earth_mesh: AssetId<Mesh>,
    request: ChunkMeshRequest,
    frontier: u64,
    fallback: Entity,
    fallback_mesh: AssetId<Mesh>,
}
impl Key {
    fn same_geometry(self, other: Self) -> bool {
        self.lane == other.lane && self.multi == other.multi && self.epoch == other.epoch
            && self.journal_generation == other.journal_generation
            && self.world == other.world
            && self.id == other.id
            && self.parent == other.parent
            && self.earth_mesh == other.earth_mesh
            && self.request == other.request
    }
}
struct PatchRect {
    rect: SnowHeightfieldUpload,
    bytes: Vec<u8>,
}
struct PatchBatch {
    token: u64,
    base: u64,
    target: u64,
    rects: Vec<PatchRect>,
    wall_bytes: Option<Vec<WallSpan>>,
}
#[derive(Resource, Default)]
struct RenderPatchState<const L:usize=0> {
    current: Vec<RenderMaskState>,
}
struct RenderMaskState {
    asset: AssetId<Image>,
    texture: TextureId,
    revision: u64,
    token: u64,
    progress: Option<PatchProgress>,
    wall_uploaded_token: u64,
    stable_wall:Option<(AssetId<ShaderBuffer>,BufferId)>,
}
#[derive(Clone, Copy)]
struct PatchProgress {
    token: u64,
    base: u64,
    target: u64,
    next_rect: usize,
    next_wall:usize,
}
// Wall records are owned by canonical page-local tiles; only the dirty
// extraction's rebuilt owner tiles are replaced. Support arrays are precisely
// the same f32 attributes as the fixed uploaded top mesh.
struct WallSupport {
    origin:DVec3,
    positions: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    oct: Vec<[f32; 2]>,
    normals: Vec<Vec3>,
}
// Each slot owns its own address map; never derive offsets from another slot's
// record count. Keeping unchanged owners at stable addresses removes the old
// all-owner flatten/zero-pad/entire-buffer upload on every local thaw.
#[derive(Clone,Default)]
struct WallSlots {
    owners:BTreeMap<thaw::FrostTileKey,Vec<usize>>, free:Vec<usize>, high:usize, count:usize,
}
#[derive(Clone)]
struct WallSpan { first:usize, bytes:Vec<u8> }
fn valid_spans(spans:&[WallSpan],capacity:usize)->bool{
    let mut end=0;
    spans.iter().all(|span|{
        let n=span.bytes.len();
        if n==0||n%SNOW_CONTOUR_WALL_RECORD_BYTES!=0||span.first<end{return false;}
        let Some(next)=span.first.checked_add(n/SNOW_CONTOUR_WALL_RECORD_BYTES) else{return false;};
        end=next;
        next<=capacity && n<=MAX_PATCH_FRAME_BYTES
    })
}
impl WallSlots {
    fn update(&mut self,changed:&BTreeSet<thaw::FrostTileKey>,tiles:&BTreeMap<thaw::FrostTileKey,Vec<GpuWallRecord>>)->Result<Vec<WallSpan>,String>{
        let mut edited=BTreeMap::<usize,[u8;SNOW_CONTOUR_WALL_RECORD_BYTES]>::new();
        // Release surplus globally before reserving any new slots (no false
        // exhaustion when a full page moves its contour between two tiles).
        for k in changed{
            let n=tiles.get(k).map_or(0,Vec::len);
            if let Some(ids)=self.owners.get_mut(k){
                if n<ids.len(){for id in ids.drain(n..){
                    self.free.push(id); self.count-=1;
                    edited.insert(id,[0;SNOW_CONTOUR_WALL_RECORD_BYTES]);
                }}
            }
            if n==0{self.owners.remove(k);}
        }
        for k in changed{
            let Some(rows)=tiles.get(k).filter(|r|!r.is_empty())else{continue;};
            let ids=self.owners.entry(*k).or_default();
            while ids.len()<rows.len(){
                let id=if let Some(id)=self.free.pop(){id}else{
                    if self.high>=LEASE_WALL_CAPACITY{return Err("lease wall slot capacity".into());}
                    let id=self.high;self.high+=1;id
                };
                ids.push(id);self.count+=1;
            }
            for (&id,row) in ids.iter().zip(rows){
                edited.insert(id,row.encoded());
            }
        }
        let mut spans:Vec<WallSpan>=Vec::new();
        for (id,bytes) in edited {
            if let Some(last)=spans.last_mut().filter(|s|s.bytes.len()<256*1024 && s.first+s.bytes.len()/SNOW_CONTOUR_WALL_RECORD_BYTES==id){
                last.bytes.extend_from_slice(&bytes);
            }else{spans.push(WallSpan{first:id,bytes:bytes.to_vec()});}
        }
        Ok(spans)
    }
}
#[derive(Clone)]
struct WallCpu {
    simple_edge:bool,
    lease:Option<WallSlots>, patches:Vec<WallSpan>,
    vertex_owners:BTreeMap<u32,BTreeSet<thaw::FrostTileKey>>,
    displaced:Arc<Vec<Vec3>>, history_owners:BTreeSet<thaw::FrostTileKey>,
    simple_runs:BTreeMap<thaw::FrostTileKey,Vec<SnowSimpleContourRun>>,
    support: Arc<WallSupport>,
    tiles: BTreeMap<thaw::FrostTileKey, Vec<GpuWallRecord>>,
}
impl WallCpu {
    fn count(&self) -> usize {
        self.lease.as_ref().map_or_else(||self.tiles.values().map(Vec::len).sum(),|s|s.count)
    }
}
struct PreparedWall {
    buffer: ShaderBuffer,
    mesh: Mesh,
    count: usize,
    capacity: usize,
    storage_records: usize,
    stable:bool,
}
struct WallCandidate {
    entity: Entity,
    mesh: Handle<Mesh>,
    buffer: Handle<ShaderBuffer>,
    staged: Handle<SnowContourWallMaterial>,
    active: Handle<SnowContourWallMaterial>,
    count: usize,
    capacity: usize,
    storage_records: usize,
    stable:bool,
}
#[derive(Clone)]
struct WallWitness {
    entity: Entity,
    mesh: AssetId<Mesh>,
    buffer: AssetId<ShaderBuffer>,
    staged: UntypedAssetId,
    active: UntypedAssetId,
    count: usize,
    storage_records: usize,
    stable:bool,
}
// Immutable visual road packed field. Actual road classifier, one bounded
// background chart raster per owned page; no per-melt recomputation.
struct RoadTintCpu {size:[u32;2],bytes:Vec<u8>}
#[derive(Clone)]
struct RoadTintGpu {handle:Handle<Image>,size:[u32;2]}
impl RoadTintGpu{fn witness(&self)->(AssetId<Image>,[u32;2]){(self.handle.id(),self.size)}}
#[derive(Clone)]
struct RenderWitness {
    token: u64,
    candidate: Entity,
    camera: Entity,
    mesh: AssetId<Mesh>,
    images: [AssetId<Image>; 4],
    road_tint:Option<(AssetId<Image>,[u32;2])>,
    staged: UntypedAssetId,
    active: UntypedAssetId,
    enabled: bool,
    initial_revision: u64,
    revision: u64,
    patch: Option<Arc<PatchBatch>>,
    dimensions: [u32; 2],
    history_start:Option<f64>,
    multi:bool,
    wall: Option<WallWitness>,
    wall_revision: u64,
    wall_count: usize,
}
#[derive(Clone, Default, Resource, ExtractResource)]
#[extract_app(RenderApp)]
struct GpuProbe<const L:usize=0> {
    request: Option<RenderWitness>,
    ack: Arc<AtomicU64>,
    // Separate actual active-draw acknowledgement for QA, never a gameplay gate.
    active_ack: Arc<AtomicU64>,
    standby: Option<RenderWitness>,
    standby_ack: Arc<AtomicU64>,
    standby_active_ack: Arc<AtomicU64>,
}
struct Candidate {
    key: Key,
    token: u64,
    camera: Entity,
    entity: Entity,
    mesh: Handle<Mesh>,
    mask: Handle<Image>,
    road_tint:Option<RoadTintGpu>,
    staged: Handle<SnowHeightfieldMaterial>,
    active: Handle<SnowHeightfieldMaterial>,
    suppresses_fallback: bool,
    page: Option<SnowHeightfieldPage>,
    upload_target: Option<Key>,
    wait_frames: u16,
    debt_frames: u16,
    wall_cpu: Option<WallCpu>,
    wall: Option<WallCandidate>,
}
/// A scheduling-only bridge across the finite interval between the proven
/// pre-cull swap and genuine next active Render acknowledgement. Never an
/// assertion that the new mask has already been displayed.
#[derive(Clone,Copy)]
struct SwapTransition { prior:Key, prior_token:u64, next_token:u64, frames:u8 }
#[derive(Resource, Default)]
struct PilotState<const L:usize=0> {
    maps: Option<[Handle<Image>; 3]>,
    worker: Option<(
        Key,
        Task<Result<(SnowHeightfieldPage, DVec3, WallCpu, Option<PreparedWall>,Option<RoadTintCpu>), String>>,
    )>,
    candidate: Option<Candidate>,
    patch_worker: Option<(
        u64,
        Key,
        Task<
            Result<
                (
                    SnowHeightfieldPage,
                    PatchBatch,
                    WallCpu,
                    Option<PreparedWall>,
                ),
                String,
            >,
        >,
    )>,
    rejected: Option<Key>,
    next_token: u64,
    standby: Option<Candidate>,
    lease_requested: bool,
    simple_edge:bool,
    lease_armed: bool,
    lease_failed: bool,
    active_slot: usize,
    swap_transition:Option<SwapTransition>,
    simple_blocked_owner:Option<Key>,
    temporal:bool, multi:bool,
}

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let lease_requested=super::architecture_switch("FOREST_SNOW_HEIGHTFIELD_LEASE");
    let simple_edge=lease_requested&&super::architecture_switch("FOREST_SNOW_SIMPLE_EDGE");
    let multi=lease_requested && super::architecture_switch("FOREST_SNOW_VIRTUAL_PAGES") && super::architecture_switch("FOREST_SNOW_MULTI_REGION");
    app.add_plugins(SnowHeightfieldPlugin);
    install_lane::<0>(app,lease_requested,simple_edge,multi);
    if multi{install_lane::<1>(app,lease_requested,simple_edge,true);}
}
fn install_lane<const L:usize>(app:&mut App,lease_requested:bool,simple_edge:bool,multi:bool){
    if simple_edge{info!("SNOW_HEIGHTFIELD_SIMPLE_EDGE opt-in approximate vertical contour runs; exact canonical coverage and normal lease gates retained");}
    app.insert_resource(PilotState::<L> { lease_requested,simple_edge,multi,temporal:lease_requested&&super::architecture_switch("FOREST_SNOW_TEMPORAL"), ..Default::default() })
        .init_resource::<GpuProbe<L>>()
        .add_plugins(ExtractResourcePlugin::<GpuProbe<L>>::default())
        .add_systems(Startup, load_maps::<L>)
        // Bevy audio sink insertion and project audio cleanup both use
        // deferred commands in PostUpdate. Do not introduce any extra
        // exclusive flush boundary within Update or PostUpdate. Last owns
        // private worker/assets/staged entities; this ordinary system changes
        // existing material/layer components only, before camera/light culling.
        .add_systems(Last, synchronize::<L>)
        .add_systems(
            PostUpdate,
            presentation_switch::<L>
                .after(native_object_scene)
                .after(native_book::NativeBookVisibilityReady)
                .after(native_split::sync_camera)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                .before(bevy::light::SimulationLightSystems::CheckLightVisibility),
        );
    app.get_sub_app_mut(RenderApp)
        .expect("selected native RenderApp")
        .init_resource::<RenderPatchState<L>>()
        .add_systems(
            Render,
            apply_gpu_patch::<L>
                .after(RenderSystems::PrepareAssets)
                .before(RenderSystems::Render),
        )
        .add_systems(
            Render,
            observe_gpu::<L>
                .after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
        );
    info!(
        "FOREST_SNOW_HEIGHTFIELD_PILOT lane={} spatial_pair={}; per-owner drawable fallback retained", L, multi
    );
}
fn load_maps<const L:usize>(server: Res<AssetServer>, mut state: ResMut<PilotState<L>>) {
    let load = |path: &'static str, is_srgb: bool| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = is_srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    state.maps = Some([
        load(MAPS[0], true),
        load(MAPS[1], false),
        load(MAPS[2], false),
    ]);
}
/// Prior actual drawable slot certificate for central CPU work scheduling only.
/// The caller revalidates current world/source/frontier, canonical exact boundary,
/// journal interval, and actual Earth identity before suppressing one CPU job.
#[derive(Clone,Copy,Debug)]
pub(super) struct PilotWorkLease {
    pub chunk:ChunkId,pub world:replica::WorldIdentity,pub source:u64,pub frontier:u64,pub epoch:u64,
    pub request:ChunkMeshRequest,pub parent:Entity,pub earth_mesh:AssetId<Mesh>,pub journal_generation:u64,
    pub oldest_source:u64,pub lane:usize,pub rect:SnowHeightfieldRect,
}
#[derive(SystemParam)]
pub(super) struct PilotWorkLeaseRead<'w>{
    state:Option<Res<'w,PilotState<0>>>,probe:Option<Res<'w,GpuProbe<0>>>,
    peer:Option<Res<'w,PilotState<1>>>,peer_probe:Option<Res<'w,GpuProbe<1>>>,
}
impl PilotWorkLeaseRead<'_>{
    pub(super) fn work_leases(&self)->[Option<PilotWorkLease>;2]{[
        self.state.as_deref().zip(self.probe.as_deref()).and_then(|(s,p)|lease_certificate(s,p,true)),
        self.peer.as_deref().zip(self.peer_probe.as_deref()).and_then(|(s,p)|lease_certificate(s,p,true)),
    ]}
    pub(super) fn work_lease(&self)->Option<PilotWorkLease>{self.work_leases().into_iter().flatten().next()}
}
pub(super) fn work_leases(world:&World)->[Option<PilotWorkLease>;2]{
    fn at<const L:usize>(w:&World)->Option<PilotWorkLease>{lease_certificate(w.get_resource::<PilotState<L>>()?,w.get_resource::<GpuProbe<L>>()?,false)}
    [at::<0>(world),at::<1>(world)]
}
fn actor_lane(world:&World)->Option<usize>{
    if !world.get_resource::<PilotState<0>>()?.multi{return Some(0);}
    let grid=world.get_resource::<GlobalStreamRender>()?.state().grid();
    let dir=world.get_resource::<Pilot>()?.dir;
    Some(usize::from(grid.cell_coords(grid.cell_for(dir)?)?.1%2))
}
pub(super) fn work_lease(world:&World)->Option<PilotWorkLease>{work_leases(world)[actor_lane(world)?]}
fn lease_certificate<const L:usize>(state:&PilotState<L>,probe:&GpuProbe<L>,allow_swap_transition:bool)->Option<PilotWorkLease>{
    let a=state.candidate.as_ref()?;let b=state.standby.as_ref()?;let r=probe.request.as_ref()?;let standby=probe.standby.as_ref()?;
    if !state.lease_requested || !state.lease_armed || state.lease_failed || !a.suppresses_fallback || b.suppresses_fallback || !r.enabled || standby.enabled || r.token!=a.token || r.revision!=a.key.source || r.wall_revision!=a.key.source || probe.ack.load(Ordering::Acquire)!=a.token || r.images[0]!=a.mask.id() || standby.images[0]!=b.mask.id() || r.road_tint!=a.road_tint.as_ref().map(RoadTintGpu::witness) || standby.road_tint!=b.road_tint.as_ref().map(RoadTintGpu::witness) || r.road_tint!=standby.road_tint || !a.key.same_geometry(b.key) || a.mask==b.mask || a.mesh!=b.mesh {return None;}
    let certified=if probe.active_ack.load(Ordering::Acquire)==a.token {a.key} else {
        // Prior actual active acknowledgement was checked at atomic swap.
        // Current active preparation is still exact (ack above). The typed
        // scheduler may bridge only the recorded old source, not a fictional
        // current active acknowledgement. QA/debt reset never use this path.
        if !allow_swap_transition{return None;}
        let t=state.swap_transition?;
        if t.frames>3 || t.next_token!=a.token || t.prior_token!=b.token || t.prior!=b.key || standby.token!=b.token || standby.revision!=b.key.source || b.upload_target.is_some() || state.patch_worker.is_some(){return None;}
        t.prior
    };
    Some(PilotWorkLease{lane:L,chunk:certified.id,world:certified.world,source:certified.source,frontier:certified.frontier,epoch:certified.epoch,request:certified.request,parent:certified.parent,earth_mesh:certified.earth_mesh,journal_generation:certified.journal_generation,oldest_source:a.key.source.min(b.key.source),rect:a.page.as_ref()?.rect})
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct PilotLeaseSlotIdentity{pub mask:AssetId<Image>,pub staged_material:UntypedAssetId,pub active_material:UntypedAssetId,pub source:u64,pub wall_buffer:Option<AssetId<ShaderBuffer>>,pub wall_mesh:Option<AssetId<Mesh>>,pub wall_staged_material:Option<UntypedAssetId>,pub wall_active_material:Option<UntypedAssetId>,pub wall_records:usize}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct PilotLeaseQaSnapshot{pub slots:[PilotLeaseSlotIdentity;2],pub active_slot:usize,pub chunk:ChunkId,pub source:u64,pub frontier:u64,pub mesh:AssetId<Mesh>,pub token:u64,pub gpu_ack:u64,pub fallback_suppressed:bool,pub simple_edge:bool,pub road_tint:Option<AssetId<Image>>}
pub(super) fn qa_lease_snapshot(world:&World)->Option<PilotLeaseQaSnapshot>{
    if actor_lane(world)?==0{qa_lease_lane::<0>(world)}else{qa_lease_lane::<1>(world)}
}
fn qa_lease_lane<const L:usize>(world:&World)->Option<PilotLeaseQaSnapshot>{
    let l=work_leases(world)[L]?;let current=qa_lane::<L>(world)?;let s=world.get_resource::<PilotState<L>>()?;let a=s.candidate.as_ref()?;let b=s.standby.as_ref()?;
    let slot=|c:&Candidate|PilotLeaseSlotIdentity{mask:c.mask.id(),staged_material:c.staged.id().untyped(),active_material:c.active.id().untyped(),source:c.key.source,wall_buffer:c.wall.as_ref().map(|w|w.buffer.id()),wall_mesh:c.wall.as_ref().map(|w|w.mesh.id()),wall_staged_material:c.wall.as_ref().map(|w|w.staged.id().untyped()),wall_active_material:c.wall.as_ref().map(|w|w.active.id().untyped()),wall_records:c.wall.as_ref().map_or(0,|w|w.count)};
    let slots=if s.active_slot==0{[slot(a),slot(b)]}else{[slot(b),slot(a)]};
    let simple_edge=a.wall_cpu.as_ref()?.simple_edge;if b.wall_cpu.as_ref().is_none_or(|cpu|cpu.simple_edge!=simple_edge){return None;}
    let road_tint=a.road_tint.as_ref().map(|r|r.handle.id());if road_tint!=b.road_tint.as_ref().map(|r|r.handle.id()){return None;}
    Some(PilotLeaseQaSnapshot{slots,active_slot:s.active_slot,chunk:l.chunk,source:l.source,frontier:l.frontier,mesh:current.mesh,token:current.token,gpu_ack:current.gpu_ack,fallback_suppressed:true,simple_edge,road_tint})
}
/// Explicit native QA readback only. No pending/provisional or merely
/// prepared staging candidate can pass this actual active-render witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PilotQaSnapshot {
    pub chunk: ChunkId,
    pub source: u64,
    pub token: u64,
    pub frontier: u64,
    pub mesh: AssetId<Mesh>,
    pub mask: AssetId<Image>,
    pub staged_material: UntypedAssetId,
    pub active_material: UntypedAssetId,
    pub wall_records: usize,
    pub wall_revision: u64,
    pub fallback_suppressed: bool,
    pub gpu_ack: u64,
}
pub(super) fn qa_snapshot(world: &World) -> Option<PilotQaSnapshot> {
    if actor_lane(world)?==0{qa_lane::<0>(world)}else{qa_lane::<1>(world)}
}
fn qa_lane<const L:usize>(world:&World)->Option<PilotQaSnapshot>{
    let state = world.get_resource::<PilotState<L>>()?;
    let c = state.candidate.as_ref()?;
    let probe = world.get_resource::<GpuProbe<L>>()?;
    let r = probe.request.as_ref()?;
    let wall_records = c.wall_cpu.as_ref()?.count();
    let ack = probe.active_ack.load(Ordering::Acquire);
    let wall_matches = match (&r.wall, &c.wall) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.entity == b.entity
                && a.mesh == b.mesh.id()
                && a.buffer == b.buffer.id()
                && a.staged == b.staged.id().untyped()
                && a.active == b.active.id().untyped()
                && a.count == b.count
                && a.storage_records==b.storage_records
                && a.stable==b.stable
        }
        _ => false,
    };
    if !wall_matches
        || !c.suppresses_fallback
        || c.upload_target.is_some()
        || state.patch_worker.is_some()
        || current_key::<L>(world,c.key.multi) != Some(c.key)
        || !candidate_valid(world, c)
        || !candidate_geometry_valid(world, c)
        || !r.enabled
        || r.token != c.token
        || r.revision != c.key.source
        || r.wall_revision != c.key.source
        || r.wall_count != wall_records
        || r.wall_count != c.wall.as_ref().map_or(0, |w| w.count)
        || r.candidate != c.entity
        || r.camera != c.camera
        || r.mesh != c.mesh.id()
        || r.images[0] != c.mask.id()
        || r.road_tint!=c.road_tint.as_ref().map(RoadTintGpu::witness)
        || r.staged != c.staged.id().untyped()
        || r.active != c.active.id().untyped()
        || probe.ack.load(Ordering::Acquire) != c.token
        || ack != c.token
    {
        return None;
    }
    Some(PilotQaSnapshot {
        chunk: c.key.id,
        source: c.key.source,
        token: c.token,
        frontier: c.key.frontier,
        mesh: c.mesh.id(),
        mask: c.mask.id(),
        staged_material: c.staged.id().untyped(),
        active_material: c.active.id().untyped(),
        wall_records,
        wall_revision: r.wall_revision,
        fallback_suppressed: true,
        gpu_ack: ack,
    })
}
/// Cheap preliminary route filter for actual nearby resident chunks. A dry
/// center/corner and current no-water render row are not the full dry proof;
/// the detached actual pilot candidate must still pass rendered_dry_chunk.
pub(super) fn qa_route_candidate(world: &World, id: ChunkId) -> bool {qa_candidate_kind(world,id,false)}
pub(super) fn qa_road_route_candidate(world:&World,id:ChunkId)->bool{qa_candidate_kind(world,id,true)}
fn qa_candidate_kind(world:&World,id:ChunkId,road:bool)->bool{
    (|| -> Option<()> {
        // Baseline routing needs the same actual terrain/owner checks even
        // when no experimental pilot plugin is installed.
        let play = world.get_resource::<NativeSessionPlay>()?;
        let stream = world.get_resource::<GlobalStreamRender>()?;
        let view = world.get_resource::<WorldView>()?;
        let snow = world.get_resource::<GlobeSnow>()?;
        let grid = stream.state().grid();
        let (_, u, v) = grid.cell_coords(id)?;
        if u == 0
            || v == 0
            || u + 1 >= grid.side()
            || v + 1 >= grid.side()
            || play.pending.contains(&id)
            || snow.async_snow.has_open_edge(id)
        {
            return None;
        }
        let request = stream.active_request(id)?;
        let (parent, water) = stream.active_entities(id)?;
        let row = snow.resident.get(&id)?;
        let marker = world.get::<GlobalStreamChunkPart>(parent)?;
        if water.is_some()
            || request.spec.lod != streaming::ChunkLod::Near
            || row.parent != parent
            || row.request != request
            || row.part.is_none()
            || marker.staged
            || marker.layer != StreamSurfaceLayer::Earth
            || marker.request != request
            || world.get::<Visibility>(parent) != Some(&Visibility::Visible)
        {
            return None;
        }
        for edge in streaming::ChunkEdge::ALL {
            let peer = grid.neighbor(id, edge)?;
            let other = stream.active_request(peer)?;
            if !request.compatible_edge(other, grid, edge)
                || play.pending.contains(&peer)
                || snow.async_snow.has_open_edge(peer)
                || snow.resident.get(&peer).is_none_or(|r| {
                    r.request != other
                        || stream.active_entities(peer).is_none_or(|p| p.0 != r.parent)
                })
            {
                return None;
            }
        }
        let bounds = grid.bounds(id)?;
        if view
            .layout
            .road_near(
                bounds.center,
                bounds.cap_radius_rad * view.terrain.radius_m() + 1.,
            )
            .is_some() != road
        {
            return None;
        }
        for d in std::iter::once(bounds.center).chain(bounds.corners) {
            if view.terrain.water_kind(d) != Some(terrain::WaterKind::Dry)
                || view.terrain.ground_radius_m(d)?.to_bits()
                    != view.terrain.frost_support_radius_m(d)?.to_bits()
            {
                return None;
            }
        }
        Some(())
    })()
    .is_some()
}
// A stable two-chunk same-face lane pair. Owners never swap physical lanes
// across an internal boundary; duplicates are impossible even while an old
// job is being retired. Missing/odd final columns preserve CPU ownership.
fn region_target(grid:streaming::ChunkGrid,dir:DVec3,lane:usize,multi:bool)->Option<ChunkId>{
    let here=grid.cell_for(dir)?;
    if !multi{return (lane==0).then_some(here);}
    let (face,col,row)=grid.cell_coords(here)?;
    if usize::from(col%2)==lane{return Some(here);}
    let target=if col%2==0{grid.neighbor(here,streaming::ChunkEdge::UMax)?}else{grid.neighbor(here,streaming::ChunkEdge::UMin)?};
    let (f,c,r)=grid.cell_coords(target)?;
    (f==face&&r==row&&c/2==col/2&&usize::from(c%2)==lane).then_some(target)
}
fn current_key<const L:usize>(world:&World,multi:bool)->Option<Key>{
    let play = world.get_resource::<NativeSessionPlay>()?;
    let stream = world.get_resource::<GlobalStreamRender>()?;
    let view = world.get_resource::<WorldView>()?;
    let pilot = world.get_resource::<Pilot>()?;
    let snow = world.get_resource::<GlobeSnow>()?;
    let bridge = &play.bridge;
    if !stream.snow_pairing_enabled()
        || native_loading::input_blocked(world)
        || world
            .get_resource::<cozy_menu::loading::LoadingScreen>()
            .is_some_and(|l| l.pending())
        || play.shop
        || world
            .get_resource::<cozy_menu::FieldState>()
            .is_some_and(|s| !s.is_hidden())
        || bridge.role() != SessionRole::Solo
        || bridge.local_split_selected()
        || bridge.station_solo_pending()
        || bridge.station_solo_seated()
        || world
            .get_resource::<fleet::Fleet>()
            .is_some_and(|f| f.seated())
        || !play.history_ready
        || play.fatal_visual
        || bridge.fault().is_some()
        || !std::ptr::eq(view.terrain.as_ref(), stream.terrain())
        || !bridge.surface()?.is_compact()
    {
        return None;
    }
    let identity = bridge.scene_world_identity()?;
    let source = bridge.source_sequence()?;
    let area = bridge.area_m2()?;
    if !area.is_finite() {
        return None;
    }
    let grid = stream.state().grid();
    let id=region_target(grid,pilot.dir,L,multi)?;
    let row = snow.resident.get(&id)?;
    let (parent, _) = stream.active_entities(id)?;
    let request = stream.active_request(id)?;
    if request.spec.lod != streaming::ChunkLod::Near
        || row.parent != parent
        || row.request != request
        || snow.async_snow.has_open_edge(id)
    {
        return None;
    }
    let part = world.get::<GlobalStreamChunkPart>(parent)?;
    if part.staged
        || part.layer != StreamSurfaceLayer::Earth
        || part.request != request
        || world.get::<Visibility>(parent) != Some(&Visibility::Visible)
    {
        return None;
    }
    // The existing CPU neighbor must carry the same original support edge.
    // Refuse an unpaired/rebuilding/open seam rather than guess its shape.
    for e in streaming::ChunkEdge::ALL {
        let peer = grid.neighbor(id, e)?;
        let other = stream.active_request(peer)?;
        if !request.compatible_edge(other, grid, e)
            || play.pending.contains(&peer)
            || snow.async_snow.has_open_edge(peer)
            || snow.resident.get(&peer).is_none_or(|r| {
                r.request != other || stream.active_entities(peer).is_none_or(|p| p.0 != r.parent)
            })
        {
            return None;
        }
    }
    let (fallback, mesh) = row.part.as_ref()?;
    if world.get::<ChildOf>(*fallback)?.parent() != parent
        || world.get::<Visibility>(*fallback) != Some(&Visibility::Inherited)
        || world.get::<Mesh3d>(*fallback)?.0 != *mesh
        || world.resource::<Assets<Mesh>>().get(mesh).is_none()
    {
        return None;
    }
    Some(Key {
        lane:L,multi,
        epoch: snow.async_snow.epoch(),
        journal_generation: play
            .heightfield_journal
            .as_ref().map(|j|&j.lanes[L])
            .filter(|j| j.last == Some(source))?
            .generation,
        world: identity,
        source,
        area_bits: area.to_bits(),
        id,
        parent,
        request,
        frontier: play.pending.frontier(id),
        earth_mesh: world.get::<Mesh3d>(parent)?.0.id(),
        fallback: *fallback,
        fallback_mesh: mesh.id(),
    })
}
// All core edge texels and adjacent gutters must still be fully frozen. This
// only certifies the old CPU neighbor seam at the original compatible lattice.
// A mixed/open boundary waits for a future atomic multi-page pilot.
fn full_edge_ring(bytes: &[u8], w: usize, h: usize) -> bool {
    w >= 3
        && h >= 3
        && w.checked_mul(h) == Some(bytes.len())
        && (0..h).all(|y| {
            if y < 2 || y >= h - 2 {
                bytes[y * w..(y + 1) * w].iter().all(|v| *v == 255)
            } else {
                bytes[y * w] == 255
                    && bytes[y * w + 1] == 255
                    && bytes[(y + 1) * w - 2] == 255
                    && bytes[(y + 1) * w - 1] == 255
            }
        })
}
fn valid_dims(width: u32, height: u32, bytes: usize) -> bool {
    width <= MAX_SIDE
        && height <= MAX_SIDE
        && width >= 3
        && height >= 3
        && bytes <= MAX_BYTES
        && (width as usize).checked_mul(height as usize) == Some(bytes)
}
fn clear_probe<const L:usize>(world: &mut World) {
    let mut probe = world.resource_mut::<GpuProbe<L>>();
    probe.request = None;
    probe.standby=None;probe.standby_ack.store(0,Ordering::Release);probe.standby_active_ack.store(0,Ordering::Release);
    probe.ack.store(0, Ordering::Release);
    probe.active_ack.store(0, Ordering::Release);
}
fn retire<const L:usize>(world: &mut World, mut candidate: Candidate) {
    debug_assert!(
        !candidate.suppresses_fallback,
        "Last must never retire a visible pilot before the component-only switch"
    );
    if let Some(w) = candidate.wall.take() {
        w.retire(world);
    }
    if !candidate.suppresses_fallback
        && world
            .get::<Mesh3d>(candidate.key.fallback)
            .is_some_and(|m| m.0.id() == candidate.key.fallback_mesh)
        && world.get::<RenderLayers>(candidate.key.fallback) == Some(&RenderLayers::layer(0))
    {
        world
            .entity_mut(candidate.key.fallback)
            .remove::<RenderLayers>();
    }
    let _ = world.despawn(candidate.entity);
    world
        .resource_mut::<Assets<Mesh>>()
        .remove(candidate.mesh.id());
    world
        .resource_mut::<Assets<Image>>()
        .remove(candidate.mask.id());
    let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
    mats.remove(candidate.staged.id());
    mats.remove(candidate.active.id());
    clear_probe::<L>(world);
    info!(
        "SNOW_HEIGHTFIELD_PILOT fallback chunk={:?} source={} token={}",
        candidate.key.id, candidate.key.source, candidate.token
    );
}
fn candidate_valid(world: &World, c: &Candidate) -> bool {
    if camera(world) != Some(c.camera) {
        return false;
    }
    let layers = world.get::<RenderLayers>(c.key.fallback);
    (if c.suppresses_fallback {
        layers == Some(&RenderLayers::none())
    } else {
        layers.is_none() || layers == Some(&RenderLayers::layer(0))
    }) && world
        .get::<ChildOf>(c.entity)
        .is_some_and(|p| p.parent() == c.key.parent)
        && world.get::<Mesh3d>(c.entity).is_some_and(|m| m.0 == c.mesh)
        && world.get::<Visibility>(c.entity) == Some(&Visibility::Inherited)
        && world
            .get::<MeshMaterial3d<SnowHeightfieldMaterial>>(c.entity)
            .is_some_and(|m| {
                m.0 == if c.suppresses_fallback {
                    c.active.clone()
                } else {
                    c.staged.clone()
                }
            })
}
fn camera(world: &World) -> Option<Entity> {
    let mut q = world
        .try_query_filtered::<(Entity, &Camera, Option<&RenderLayers>), With<GlobalCamera>>()?;
    let (e, c, l) = q.single(world).ok()?;
    (c.is_active && l.is_none_or(|x| x.intersects(&RenderLayers::layer(0)))).then_some(e)
}
/// Deliberately exclude every chunk with an actual native water mesh,
/// wet original support or an unverified local thermal-support sample.
/// A dense same-chart survey uses the authoritative terrain API, not a
/// procedural substitute. This is a conservative rendered dry eligibility
/// check, not an analytic proof about sub-grid continuum extrema.
fn rendered_dry_chunk(
    terrain: &ForestTerrain,
    grid: streaming::ChunkGrid,
    geometry: &preview_streaming_mesh::ChunkGeometry,
) -> Result<(), String> {
    if !geometry.water.is_empty() || !geometry.water_sources.is_empty() {
        return Err("actual-water-mesh".into());
    }
    let dry = |d: DVec3| {
        terrain.water_kind(d) == Some(terrain::WaterKind::Dry)
            && terrain
                .ground_radius_m(d)
                .zip(terrain.frost_support_radius_m(d))
                .is_some_and(|(ground, support)| {
                    ground.is_finite() && ground.to_bits() == support.to_bits()
                })
    };
    if geometry
        .earth
        .vertices
        .iter()
        .any(|v| v.water_kind != terrain::WaterKind::Dry || !dry(v.direction))
    {
        return Err("non-dry-authoritative-original-support".into());
    }
    // The global elevation bound is rigorous; when it does not certify
    // dry terrain globally, also inspect all points of the maximum native
    // supported chart lattice. Reject any ambiguous/wet sample.
    let settings = terrain.settings();
    if settings.elevation_bounds_m().0 <= settings.lake_level_m + settings.wetland_height_m {
        for y in 0..=128 {
            for x in 0..=128 {
                let d = grid
                    .vertex_direction(geometry.spec.id, x, y, 128)
                    .ok_or("invalid dry survey point")?;
                if !dry(d) {
                    return Err("non-dry-authoritative-chart-sample".into());
                }
            }
        }
    }
    Ok(())
}
fn active_without_water(world: &World, key: Key) -> bool {
    world
        .get_resource::<GlobalStreamRender>()
        .and_then(|stream| stream.active_entities(key.id))
        == Some((key.parent, None))
}
fn wall_support(page: &SnowHeightfieldPage, origin: DVec3) -> Result<Arc<WallSupport>, String> {
    let frame =
        LocalFrame::from_axes(origin, DVec3::X, DVec3::Y, DVec3::Z).map_err(str::to_owned)?;
    let mesh = page.to_bevy_mesh(frame)?;
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return Err("wall source POSITION".into());
    };
    let Some(VertexAttributeValues::Float32x2(u)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return Err("wall source UV0".into());
    };
    let Some(VertexAttributeValues::Float32x2(n)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
        return Err("wall source UV1".into());
    };
    let normals = page
        .mesh
        .vertices
        .iter()
        .map(|v| frame.vector_to_local(v.body_normal).as_vec3())
        .collect();
    Ok(Arc::new(WallSupport {
        origin,
        positions: p.clone(),
        uv: u.clone(),
        oct: n.clone(),
        normals,
    }))
}
fn prepare_walls(
    page: &SnowHeightfieldPage,
    mut cpu: WallCpu,
    dirty: Option<&[thaw::FrostTileKey]>,
    displayed:Option<&[Vec3]>,
) -> Result<(WallCpu, Option<PreparedWall>), String> {
    let mut changed=BTreeSet::new();
    if cpu.simple_edge {
        let runs=page.extract_simple_edges(dirty,LEASE_WALL_CAPACITY)?;
        changed.extend(runs.rebuilt_tiles.iter().copied());
        for key in &changed {
            if let Some(old)=cpu.simple_runs.remove(key){for r in old{
                for id in r.support_a.into_iter().chain(r.support_b) {
                    if let Some(owners)=cpu.vertex_owners.get_mut(&id){owners.remove(key);}
                }
            }}
        }
        for r in runs.records {
            for id in r.support_a.into_iter().chain(r.support_b){
                cpu.vertex_owners.entry(id).or_default().insert(r.owner_tile);
            }
            cpu.simple_runs.entry(r.owner_tile).or_default().push(r);
        }
        let frame=LocalFrame::from_axes(cpu.support.origin,DVec3::X,DVec3::Y,DVec3::Z).map_err(str::to_owned)?;
        let displaced=page.simple_displaced_vertices(frame,SNOW_M as f32)?;
        // A changed coarse support vertex can affect a distant retained run.
        // Follow exact barycentric reverse dependencies, not all wall owners.
        for (id,(old,new)) in cpu.displaced.iter().zip(&displaced).enumerate(){
            if old!=new { if let Some(owners)=cpu.vertex_owners.get(&(id as u32)){
                changed.extend(owners.iter().copied());
            }}
        }
        if let Some(prior)=displayed {
            if prior.len()!=displaced.len(){return Err("displayed wall support shape changed".into());}
            // A reused physical slot may have a different previous tween even
            // if its own target bytes did not change.
            changed.append(&mut cpu.history_owners);
            for (id,(src,dst)) in prior.iter().zip(&displaced).enumerate(){
                if src!=dst{if let Some(owners)=cpu.vertex_owners.get(&(id as u32)){
                    cpu.history_owners.extend(owners.iter().copied());
                }}
            }
            changed.extend(cpu.history_owners.iter().copied());
        }
        cpu.displaced=Arc::new(displaced);
        for key in &changed{cpu.tiles.remove(key);}
        for r in changed.iter().filter_map(|k|cpu.simple_runs.get(k)).flatten(){
            let start=(r.body_a-cpu.support.origin).as_vec3();let end=(r.body_b-cpu.support.origin).as_vec3();
            let [top_a,top_b]=r.interpolated_tops(&cpu.displaced).ok_or("invalid merged top endpoint witness")?;
            // Fixed approximate 90-degree visual side; exact run texel
            // start/length/orientation remains encoded in each GPU record.
            let na=r.normal_a.as_vec3();let nb=r.normal_b.as_vec3();
            // Same signed octahedral encoding as the actual fixed top UV1.
            let oct=|n:Vec3|->Option<Vec2>{let d=n.abs().element_sum();if !n.is_finite()||d<=0.{return None;}let n=n/d;let sign=|v:f32|if v<0.{-1.}else{1.};Some(if n.z<0.{Vec2::new((1.-n.y.abs())*sign(n.x),(1.-n.x.abs())*sign(n.y))}else{n.truncate()})};
            let step=match (r.tangent_axis,r.tangent_step){(0,d) if d.abs()==1=>IVec2::new(i32::from(d),0),(1,d) if d.abs()==1=>IVec2::new(0,i32::from(d)),_=>return Err("invalid simple edge step".into())};
            let outward=(end-start).cross((na+nb).normalize_or_zero()).normalize_or_zero();
            let gpu=GpuWallRecord::new_merged_run_with_top(start,end,Vec2::from_array(r.uv_a),Vec2::from_array(r.uv_b),oct(na).ok_or("simple normal A")?,oct(nb).ok_or("simple normal B")?,UVec2::from_array(r.positive_texel),UVec2::from_array(r.zero_texel),step,r.length,outward,top_a,top_b).ok_or("invalid merged contour record")?;
            let gpu=if let Some(prev)=displayed {
                let [a,b]=r.interpolated_tops(prev).ok_or("missing displayed top support")?;
                gpu.with_displayed_top(a,b).ok_or("invalid displayed wall endpoint")?
            }else{gpu};
            cpu.tiles.entry(r.owner_tile).or_default().push(gpu);
        }
    } else {
    let extraction = page.extract_contour_walls(dirty, MAX_SNOW_CONTOUR_WALL_SEGMENTS)?;
    changed.extend(extraction.rebuilt_tiles.iter().copied());
    if dirty.is_none() {
        cpu.tiles.clear();
    } else {
        for key in &extraction.rebuilt_tiles {
            cpu.tiles.remove(key);
        }
    }
    let s = &cpu.support;
    for r in extraction.records {
        let ids = r.support.map(|i| i as usize);
        if ids.iter().any(|&i| {
            i >= s.positions.len() || i >= s.uv.len() || i >= s.oct.len() || i >= s.normals.len()
        }) {
            return Err("wall support index".into());
        }
        let positions = ids.map(|i| Vec3::from_array(s.positions[i]));
        let uv = ids.map(|i| Vec2::from_array(s.uv[i]));
        let oct = ids.map(|i| Vec2::from_array(s.oct[i]));
        let a = Vec3::from_array(r.bary_a);
        let b = Vec3::from_array(r.bary_b);
        let point = |w: Vec3| positions[0] * w.x + positions[1] * w.y + positions[2] * w.z;
        let normal = ids
            .iter()
            .map(|&i| s.normals[i])
            .sum::<Vec3>()
            .normalize_or_zero();
        let outward = (point(b) - point(a)).cross(normal).normalize_or_zero();
        if page
            .exact_texel(r.positive_texel[0], r.positive_texel[1])
            .is_none_or(|v| v == 0)
            || page.exact_texel(r.zero_texel[0], r.zero_texel[1]) != Some(0)
        {
            return Err("wall exact sign mismatch".into());
        }
        let gpu = GpuWallRecord::new(
            positions,
            uv,
            oct,
            a,
            b,
            UVec2::from_array(r.positive_texel),
            UVec2::from_array(r.zero_texel),
            outward,
        )
        .ok_or("invalid contour wall record")?;
        cpu.tiles.entry(r.owner_tile).or_default().push(gpu);
    }
    }
    if let Some(slots)=cpu.lease.as_mut(){
        cpu.patches=slots.update(&changed,&cpu.tiles)?;
        // The initial zero-padded buffer is instantiated once in sorted owner
        // order. All later revisions write only changed stable slot spans.
        if dirty.is_none(){cpu.patches.clear();}
        return Ok((cpu,None));
    }
    let count=cpu.count();
    if count > MAX_SNOW_CONTOUR_WALL_SEGMENTS {
        return Err("retained contour cap".into());
    }
    if count == 0 {
        return Ok((cpu, None));
    }
    let records: Vec<_> = cpu
        .tiles
        .values()
        .flat_map(|rows| rows.iter().copied())
        .collect();
    let capacity = snow_contour_wall_capacity(count).ok_or("wall capacity")?;
    let prepared = PreparedWall {
        buffer: snow_contour_wall_buffer(&records).ok_or("wall buffer")?,
        mesh: snow_contour_wall_mesh(capacity).ok_or("wall slot mesh")?,
        count,
        capacity,
        storage_records:count,
        stable:false,
    };
    Ok((cpu, Some(prepared)))
}
fn lease_wall(cpu:&WallCpu)->Option<PreparedWall>{
    let records:Vec<_>=cpu.tiles.values().flat_map(|rows|rows.iter().copied()).collect();
    let count=records.len();
    Some(PreparedWall {buffer:snow_contour_wall_buffer_with_capacity(&records,LEASE_WALL_CAPACITY)?,mesh:snow_contour_wall_mesh(LEASE_WALL_CAPACITY)?,count,capacity:LEASE_WALL_CAPACITY,storage_records:LEASE_WALL_CAPACITY,stable:true})
}
fn install_wall(
    world: &mut World,
    parent: Entity,
    bounds: Aabb,
    top_staged: &Handle<SnowHeightfieldMaterial>,
    top_active: &Handle<SnowHeightfieldMaterial>,
    prepared: Option<PreparedWall>,
) -> Result<Option<WallCandidate>, String> {
    let Some(p) = prepared else {
        return Ok(None);
    };
    let (a, b) = {
        let mats = world.resource::<Assets<SnowHeightfieldMaterial>>();
        (
            mats.get(top_staged).ok_or("wall top stage")?.clone(),
            mats.get(top_active).ok_or("wall top active")?.clone(),
        )
    };
    let buffer = world.resource_mut::<Assets<ShaderBuffer>>().add(p.buffer);
    let mesh = world.resource_mut::<Assets<Mesh>>().add(p.mesh);
    let (staged, active) = {
        let mut mats = world.resource_mut::<Assets<SnowContourWallMaterial>>();
        (
            mats.add(snow_contour_wall_material(a, buffer.clone())),
            mats.add(snow_contour_wall_material(b, buffer.clone())),
        )
    };
    let entity = world
        .spawn((
            Name::new("Opt-in exact snow contour closure"),bevy::mesh::MeshTag::new(0),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(staged.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(parent),
            SceneContactTag::Ignore,
            // Every wall slot POSITION is a dummy origin; all actual positions
            // are reconstructed by the shader from validated contour records.
            // Bevy's CPU and GPU culling must not reject this one bounded
            // procedural mesh using its non-geometric vertex positions.
            // Keep the conservative support AABB and ordinary layer/inherited
            // visibility; a real view+pipelined render witness is still required.
            NoFrustumCulling,
            bounds,
        ))
        .id();
    Ok(Some(WallCandidate {
        entity,
        mesh,
        buffer,
        staged,
        active,
        count: p.count,
        capacity: p.capacity,
        storage_records:p.storage_records,
        stable:p.stable,
    }))
}
impl WallCandidate {
    fn witness(&self) -> WallWitness {
        WallWitness {
            entity: self.entity,
            mesh: self.mesh.id(),
            buffer: self.buffer.id(),
            staged: self.staged.id().untyped(),
            active: self.active.id().untyped(),
            count: self.count,
            storage_records:self.storage_records,
            stable:self.stable,
        }
    }
    fn valid(&self, world: &World, parent: Entity, enabled: bool) -> bool {
        world
            .get::<ChildOf>(self.entity)
            .is_some_and(|p| p.parent() == parent)
            && world
                .get::<Mesh3d>(self.entity)
                .is_some_and(|m| m.0 == self.mesh)
            && world.get::<Visibility>(self.entity) == Some(&Visibility::Inherited)
            && world
                .get::<MeshMaterial3d<SnowContourWallMaterial>>(self.entity)
                .is_some_and(|m| {
                    m.0 == if enabled {
                        self.active.clone()
                    } else {
                        self.staged.clone()
                    }
                })
    }
    fn bind(&self, world: &mut World, enabled: bool) {
        if world.get_entity(self.entity).is_ok() {
            world
                .entity_mut(self.entity)
                .insert(MeshMaterial3d(if enabled {
                    self.active.clone()
                } else {
                    self.staged.clone()
                }));
        }
    }
    fn retire(self, world: &mut World) {
        let _ = world.despawn(self.entity);
        world.resource_mut::<Assets<Mesh>>().remove(self.mesh.id());
        world
            .resource_mut::<Assets<ShaderBuffer>>()
            .remove(self.buffer.id());
        let mut mats = world.resource_mut::<Assets<SnowContourWallMaterial>>();
        mats.remove(self.staged.id());
        mats.remove(self.active.id());
    }
}
fn packed_road_field(layout:&ForestLayout,terrain:&ForestTerrain,grid:streaming::ChunkGrid,page:&SnowHeightfieldPage,n:u32)->Result<RoadTintCpu,String>{
    let bound=grid.bounds(page.spec.id).ok_or("invalid road tint bounds")?;
    let rect=page.rect;let radius=terrain.radius_m();
    if n==0 || !radius.is_finite() || radius<=0. {return Err("invalid road tint chart".into());}
    // Map differential on a normalized cube face is at most one, so this
    // conservative chart arc step bounds the raster approximation. Old CPU
    // tint is per-shell-vertex, this is a sampled immutable visual field.
    let dim=|cells:u32|((2.*radius*f64::from(cells)/f64::from(n)/0.15).ceil() as u32).max(2);
    let size=[dim(rect.width),dim(rect.height)];if size.iter().any(|&v|v>1024){return Err("road tint page budget".into());}
    let mut bytes=Vec::with_capacity((size[0]*size[1]) as usize);
    let roads=layout.roads_in_cap(bound.center,bound.cap_radius_rad,0.45);
    for y in 0..size[1]{for x in 0..size[0]{
        let u=2.*(f64::from(rect.x0)+(f64::from(x)+0.5)*f64::from(rect.width)/f64::from(size[0]))/f64::from(n)-1.;
        let v=2.*(f64::from(rect.y0)+(f64::from(y)+0.5)*f64::from(rect.height)/f64::from(size[1]))/f64::from(n)-1.;
        let d=rect.face.direction(u,v);
        let packed=roads.road_near(d).map_or(0.,|hit|((hit.half_width_m+0.45-hit.centerline_distance_m)/0.8).clamp(0.,1.));
        if !packed.is_finite(){return Err("invalid packed-road scalar".into());}bytes.push((packed*255.).round() as u8);
    }}
    if !bytes.iter().any(|&b|b!=0){info!("SNOW_HEIGHTFIELD_SIMPLE_EDGE road cap includes no positive sampled packed influence chunk={:?}",page.spec.id);}
    Ok(RoadTintCpu{size,bytes})
}
fn stage<const L:usize>(
    world: &mut World,
    state: &mut PilotState<L>,
    key: Key,
    page: SnowHeightfieldPage,
    origin: DVec3,
    wall_cpu: WallCpu,
    prepared_wall: Option<PreparedWall>,
    road_field:Option<RoadTintCpu>,
) -> Option<Candidate> {
    let [width, height] = page.storage_dimensions();
    if page.revision != key.source
        || page.spec != key.request.spec
        || !page.pristine_boundary.iter().all(|b| *b)
        || !valid_dims(width, height, page.texels.len())
        || !page.pristine_outer_ring()
        || !active_without_water(world, key)
        || world.get::<RenderLayers>(key.fallback).is_some()
    {
        return None;
    }
    let camera = camera(world)?;
    let maps = state.maps.clone()?;
    if maps
        .iter()
        .any(|h| world.resource::<Assets<Image>>().get(h).is_none())
    {
        return None;
    }
    // Detached job returns the exact immutable chunk origin, never a camera-relative approximation.
    let frame = LocalFrame::from_axes(origin, DVec3::X, DVec3::Y, DVec3::Z).ok()?;
    let mesh = page.to_bevy_mesh(frame).ok()?;
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in positions {
        let p = Vec3::from_array(*p);
        if !p.is_finite() {
            return None;
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let aabb = padded_snow_aabb(Aabb::from_min_max(lo, hi), SNOW_M as f32)?;
    // Same exact fixed support mesh as the actual resident Earth, including
    // boundary stitch vertices, not a resampled terrain surface.
    let earth = world.get::<Mesh3d>(key.parent)?;
    if earth.0.id() != key.earth_mesh { return None; }
    let actual = world.resource::<Assets<Mesh>>().get(&earth.0)?;
    let same_vec3 = |attribute| matches!((actual.attribute(attribute),mesh.attribute(attribute)),(Some(VertexAttributeValues::Float32x3(a)),Some(VertexAttributeValues::Float32x3(b))) if a==b);
    if !same_vec3(Mesh::ATTRIBUTE_POSITION)
        || !same_vec3(Mesh::ATTRIBUTE_NORMAL)
        || !actual.indices()?.iter().eq(mesh.indices()?.iter())
    {
        return None;
    }
    let base = world
        .resource::<Assets<StandardMaterial>>()
        .get(&world.resource::<GlobeSnow>().material)?
        .clone();
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        page.texels.clone(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    let core=UVec2::new(page.rect.width,page.rect.height);let storage_core=UVec2::new(width-2,height-2);
    if !exact_heightfield_image(&image, storage_core) {
        return None;
    }
    let token = state.next_token.checked_add(1)?;
    let road_tint=if let Some(field)=road_field {
        let mut road=Image::new(Extent3d{width:field.size[0],height:field.size[1],depth_or_array_layers:1},TextureDimension::D2,field.bytes,TextureFormat::R8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
        road.sampler=ImageSampler::linear();if !exact_road_tint_image(&road){return None;}
        Some(RoadTintGpu{handle:world.resource_mut::<Assets<Image>>().add(road),size:field.size})
    }else{None};
    let mask = world.resource_mut::<Assets<Image>>().add(image);
    let corners = page.corner_texels.map(UVec2::from_array);
    let make = |visible| {
        snow_heightfield_mapped_material(
            mask.clone(),
            core,
            page.edge_owns_boundary,
            corners,
            -origin.as_vec3(),
            SNOW_M as f32,
            base.clone(),
            maps.clone(),
            Mat3::IDENTITY,
            origin.as_vec3(),
            visible, page.is_virtual(),
        ).map(|m|if let Some(r)=&road_tint{snow_heightfield_with_road_tint(&m,r.handle.clone())}else{m})
    };
    let (Some(a), Some(b)) = (make(false), make(true)) else {
        world.resource_mut::<Assets<Image>>().remove(mask.id());
        return None;
    };
    let road_id=road_tint.as_ref().map(|r|r.handle.id());
    if let Some(r)=&road_tint{info!("SNOW_HEIGHTFIELD_SIMPLE_EDGE actual packed road tint chunk={:?} asset={:?} dimensions={:?}",key.id,r.handle.id(),r.size);}
    if snow_heightfield_road_tint_binding(&a)!=road_id||snow_heightfield_road_tint_binding(&b)!=road_id{return None;}
    state.next_token = token;
    let (staged, active) = {
        let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
        (mats.add(a), mats.add(b))
    };
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let entity = world
        .spawn((
            Name::new("Opt-in fixed terrain snow heightfield"),bevy::mesh::MeshTag::new(0),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(staged.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(key.parent),
            SceneContactTag::Ignore,
            aabb,
        ))
        .id();
    let wall_count = wall_cpu.count();
    let prepared_wall=if state.lease_requested {
        snow_heightfield_two_slot_payload_bytes(storage_core,LEASE_WALL_CAPACITY).and_then(|_|lease_wall(&wall_cpu))
    } else {prepared_wall};
    if (state.lease_requested && prepared_wall.is_none()) || prepared_wall.as_ref().map_or(0, |p| p.count) != wall_count {
        let _ = world.despawn(entity);
        world.resource_mut::<Assets<Mesh>>().remove(mesh.id());
        world.resource_mut::<Assets<Image>>().remove(mask.id());
        let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
        mats.remove(staged.id());
        mats.remove(active.id());
        return None;
    }
    let wall = match install_wall(world, key.parent, aabb, &staged, &active, prepared_wall) {
        Ok(w) => w,
        Err(_) => {
            let _ = world.despawn(entity);
            world.resource_mut::<Assets<Mesh>>().remove(mesh.id());
            world.resource_mut::<Assets<Image>>().remove(mask.id());
            let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
            mats.remove(staged.id());
            mats.remove(active.id());
            return None;
        }
    };
    // Explicit layer0 equals the old implicit default; no visibility change
    // after current frame culling. Next PostUpdate may switch this component.
    world
        .entity_mut(key.fallback)
        .insert(RenderLayers::layer(0));
    let witness = RenderWitness {
        token,
        candidate: entity,
        camera,
        mesh: mesh.id(),
        images: [mask.id(), maps[0].id(), maps[1].id(), maps[2].id()],
        road_tint:road_tint.as_ref().map(RoadTintGpu::witness),
        staged: staged.id().untyped(),
        active: active.id().untyped(),
        enabled: false,
        initial_revision: key.source,
        revision: key.source,
        patch: None,
        dimensions: [width, height],history_start:None,multi:key.multi,
        wall: wall.as_ref().map(WallCandidate::witness),
        wall_revision: key.source,
        wall_count,
    };
    let mut probe = world.resource_mut::<GpuProbe<L>>();
    probe.ack.store(0, Ordering::Release);
    probe.active_ack.store(0, Ordering::Release);
    probe.request = Some(witness);
    info!(
        "SNOW_HEIGHTFIELD_PILOT staged chunk={:?} source={} token={} texture={}x{} mesh={:?} mask={:?} staged_material={:?} active_material={:?} wall_records={} wall_capacity={}",
        key.id,
        key.source,
        token,
        width,
        height,
        mesh.id(),
        mask.id(),
        staged.id(),
        active.id(),
        wall_count,
        wall.as_ref().map_or(0, |w| w.capacity)
    );
    Some(Candidate {
        key,
        token,
        camera,
        entity,
        mesh,
        mask,
        road_tint,
        staged,
        active,
        suppresses_fallback: false,
        page: Some(page),
        upload_target: None,
        wait_frames: 0,
        debt_frames: 0,
        wall_cpu: Some(wall_cpu),
        wall,
    })
}
fn create_standby<const L:usize>(world:&mut World, state:&mut PilotState<L>, a:&Candidate)->Option<Candidate>{
    let page=a.page.as_ref()?.clone();let wall_cpu=a.wall_cpu.as_ref()?.clone();
    let [width,height]=page.storage_dimensions();let core=UVec2::new(page.rect.width,page.rect.height);let storage_core=UVec2::new(width-2,height-2);
    snow_heightfield_two_slot_payload_bytes(storage_core,LEASE_WALL_CAPACITY)?;
    let mut image=Image::new(Extent3d{width,height,depth_or_array_layers:1},TextureDimension::D2,page.texels.clone(),TextureFormat::R8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
    image.sampler=ImageSampler::nearest();if !exact_heightfield_image(&image,storage_core){return None;}
    let template=world.resource::<Assets<SnowHeightfieldMaterial>>().get(&a.staged)?.clone();
    let bounds=world.get::<Aabb>(a.entity).copied()?;
    let mask=world.resource_mut::<Assets<Image>>().add(image);
    let (Some(mut st),Some(mut ac))=(snow_heightfield_rebind(&template,mask.clone(),core,false),snow_heightfield_rebind(&template,mask.clone(),core,true))else{world.resource_mut::<Assets<Image>>().remove(mask.id());return None;};
    let road_tint=a.road_tint.clone();let road_id=road_tint.as_ref().map(|r|r.handle.id());if snow_heightfield_road_tint_binding(&st)!=road_id||snow_heightfield_road_tint_binding(&ac)!=road_id{world.resource_mut::<Assets<Image>>().remove(mask.id());return None;}
    if state.temporal{
        bind_heightfield_history(&mut st,a.mask.clone());bind_heightfield_history(&mut ac,a.mask.clone());
        let mut mats=world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
        for h in [&a.staged,&a.active]{bind_heightfield_history(&mut *mats.get_mut(h)?,mask.clone());}
        let mut walls=world.resource_mut::<Assets<SnowContourWallMaterial>>();
        let w=a.wall.as_ref()?;
        for h in [&w.staged,&w.active]{bind_heightfield_history(&mut walls.get_mut(h)?.base,mask.clone());}
    }
    let (staged,active)={let mut mats=world.resource_mut::<Assets<SnowHeightfieldMaterial>>();(mats.add(st),mats.add(ac))};
    let prepared=lease_wall(&wall_cpu)?;
    let mut wall=install_wall(world,a.key.parent,bounds,&staged,&active,Some(prepared)).ok()??;
    // Both slot entities share the actual identical fixed index/attribute mesh.
    let shared=a.wall.as_ref()?.mesh.clone();let duplicate=wall.mesh.clone();wall.mesh=shared.clone();world.entity_mut(wall.entity).insert(Mesh3d(shared));world.resource_mut::<Assets<Mesh>>().remove(duplicate.id());
    let mesh=a.mesh.clone();let key=a.key;let camera=a.camera;
    let entity=world.spawn((Name::new("Opt-in inactive fixed snow heightfield slot"),bevy::mesh::MeshTag::new(0),Mesh3d(mesh.clone()),MeshMaterial3d(staged.clone()),Transform::IDENTITY,Visibility::Inherited,ChildOf(key.parent),SceneContactTag::Ignore,bounds)).id();
    let token=state.next_token.checked_add(1)?;state.next_token=token;
    let maps=state.maps.as_ref()?;
    let witness=RenderWitness{token,candidate:entity,camera,mesh:mesh.id(),images:[mask.id(),maps[0].id(),maps[1].id(),maps[2].id()],road_tint:road_tint.as_ref().map(RoadTintGpu::witness),staged:staged.id().untyped(),active:active.id().untyped(),enabled:false,initial_revision:key.source,revision:key.source,patch:None,dimensions:[width,height],history_start:None,multi:key.multi,wall:Some(wall.witness()),wall_revision:key.source,wall_count:wall_cpu.count()};
    let mut probe=world.resource_mut::<GpuProbe<L>>();probe.standby=Some(witness);probe.standby_ack.store(0,Ordering::Release);probe.standby_active_ack.store(0,Ordering::Release);
    info!("SNOW_HEIGHTFIELD_LEASE standby staged chunk={:?} source={} token={} shared_mesh={:?} mask={:?} wall_buffer={:?}",key.id,key.source,token,mesh.id(),mask.id(),wall.buffer.id());
    Some(Candidate{key,token,camera,entity,mesh,mask,road_tint,staged,active,suppresses_fallback:false,page:Some(page),upload_target:None,wait_frames:0,debt_frames:0,wall_cpu:Some(wall_cpu),wall:Some(wall)})
}
fn reset_journal_if_needed(world: &mut World) {
    let multi=world.contains_resource::<PilotState<1>>();
    if let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>() {
        let source = play.bridge.source_sequence();
        if let Some(source) = source {
            let journal = play
                .heightfield_journal
                .get_or_insert_with(PilotJournal::default);
            if journal.pair!=multi{journal.pair=multi;journal.lanes[1].reset(Some(source));}
            if journal.last != Some(source) {
                journal.reset(Some(source));
            }
        }
    }
}
/// No Commands or exclusive World access here. The actual prior CPU shell
/// remains a real row; Last only adds an explicit layer0 component equivalent
/// to its original default. Every visibility/material change occurs together
/// before Bevy camera and shadow visibility, never after culling.
#[allow(clippy::too_many_arguments)]
fn presentation_switch<const L:usize>(
    mut state: ResMut<PilotState<L>>,
    mut probe: ResMut<GpuProbe<L>>,
    play: Option<Res<NativeSessionPlay>>,
    stream: Option<Res<GlobalStreamRender>>,
    snow: Option<Res<GlobeSnow>>,
    pilot: Option<Res<Pilot>>,
    view: Option<Res<WorldView>>,
    fleet: Option<Res<fleet::Fleet>>,
    loading: Option<Res<cozy_menu::loading::LoadingScreen>>,
    field: Option<Res<cozy_menu::FieldState>>,
    paint:(Res<Assets<Mesh>>,Res<Time>,Query<&mut bevy::mesh::MeshTag>),
    cameras: Query<(Entity, &Camera, Option<&RenderLayers>), With<GlobalCamera>>,
    parents: Query<(&GlobalStreamChunkPart, &Visibility, &Mesh3d)>,
    mut shells: Query<(&ChildOf, &Mesh3d, &Visibility, &mut RenderLayers), Without<GlobalCamera>>,
    mut tops: Query<(
        &ChildOf,
        &Mesh3d,
        &Visibility,
        &mut MeshMaterial3d<SnowHeightfieldMaterial>,
    )>,
    mut walls: Query<(
        &ChildOf,
        &Mesh3d,
        &Visibility,
        &mut MeshMaterial3d<SnowContourWallMaterial>,
    )>,
) {
    let (meshes,time,mut tags)=paint;
    let state=&mut *state;let probe=&mut *probe;
    // Remove expired per-instance timestamps; a wrapped Bevy shader clock
    // can never replay a completed thaw after a long-lived scene.
    if let Some(w)=probe.request.as_mut(){if w.history_start.is_some_and(|s|time.elapsed_secs_f64()-time.delta_secs_f64()>s+0.12){
        if let Ok(mut tag)=tags.get_mut(w.candidate){tag.value=0;}
        if let Some(wall)=&w.wall{if let Ok(mut tag)=tags.get_mut(wall.entity){tag.value=0;}}
        w.history_start=None;
    }}
    // Double-buffer mode uses the already committed active slot as its
    // drawable prior. The CPU row is never declared current by this switch.
    if state.lease_requested {
        if state.lease_armed || state.lease_failed {
            let Some(a)=state.candidate.as_ref()else{return;};
            if !a.suppresses_fallback {return;}
            let owner_current=(||->Option<()> {
                let (p,st,sn,pilot,v)=(play.as_ref()?,stream.as_ref()?,snow.as_ref()?,pilot.as_ref()?,view.as_ref()?);
                let bridge=&p.bridge;let k=a.key;
                let (camera,cam,layers)=cameras.single().ok()?;
                if camera!=a.camera||!cam.is_active||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))
                    || bridge.role()!=SessionRole::Solo||bridge.local_split_selected(){return None;}
                if !st.snow_pairing_enabled() || bridge.scene_world_identity()!=Some(k.world) || sn.async_snow.epoch()!=k.epoch || st.active_request(k.id)!=Some(k.request) || st.active_entities(k.id)!=Some((k.parent,None)) || !std::ptr::eq(v.terrain.as_ref(),st.terrain()) || region_target(st.state().grid(),pilot.dir,k.lane,k.multi)!=Some(k.id) {return None;}
                let (marker,visible,earth)=parents.get(k.parent).ok()?;
                if marker.staged || marker.layer!=StreamSurfaceLayer::Earth || marker.request!=k.request || *visible!=Visibility::Visible || earth.0.id()!=k.earth_mesh{return None;}
                Some(())
            })().is_some();
            let actual_slot=|c:&Candidate,enabled:bool,tops:&mut Query<(&ChildOf,&Mesh3d,&Visibility,&mut MeshMaterial3d<SnowHeightfieldMaterial>)>,walls:&mut Query<(&ChildOf,&Mesh3d,&Visibility,&mut MeshMaterial3d<SnowContourWallMaterial>)>|->bool{
                let t=tops.get_mut(c.entity).ok().is_some_and(|(p,m,v,mat)|p.parent()==c.key.parent && m.0==c.mesh && *v==Visibility::Inherited && mat.0==if enabled{c.active.clone()}else{c.staged.clone()});
                let w=c.wall.as_ref().is_some_and(|w|walls.get_mut(w.entity).ok().is_some_and(|(p,m,v,mat)|p.parent()==c.key.parent&&m.0==w.mesh&&*v==Visibility::Inherited&&mat.0==if enabled{w.active.clone()}else{w.staged.clone()}));
                t&&w
            };
            if !owner_current || !actual_slot(a,true,&mut tops,&mut walls) {state.lease_failed=true;}
            if state.lease_failed {
                // For a same-owner local edit, retain prior until the genuine
                // CPU row reaches its pending frontier. A foreign/lost owner
                // can never keep displaying this old page.
                let ready=play.as_ref().is_some_and(|p|!p.pending.contains(&a.key.id));
                if owner_current && !ready {return;}
                let a=state.candidate.as_mut().unwrap();
                if let Ok((_,_,_,mut mat))=tops.get_mut(a.entity){mat.0=a.staged.clone();}
                if let Some(w)=&a.wall{if let Ok((_,_,_,mut mat))=walls.get_mut(w.entity){mat.0=w.staged.clone();}}
                if let Ok((p,m,_,mut layers))=shells.get_mut(a.key.fallback){if p.parent()==a.key.parent&&m.0.id()==a.key.fallback_mesh&&*layers==RenderLayers::none(){*layers=RenderLayers::layer(0);}}
                a.suppresses_fallback=false;state.lease_armed=false;if let Some(r)=probe.request.as_mut(){r.enabled=false;}probe.active_ack.store(0,Ordering::Release);
                info!("SNOW_HEIGHTFIELD_LEASE CPU handover owner_current={owner_current} ready={ready}");return;
            }
            let Some(b)=state.standby.as_ref()else{return;};
            let (Some(p),Some(st),Some(sn),Some(r))=(play.as_ref(),stream.as_ref(),snow.as_ref(),probe.standby.as_ref())else{return;};
            let bridge=&p.bridge;let k=b.key;
            let same_cpu_row=sn.resident.get(&k.id).is_some_and(|row|row.parent==k.parent&&row.request==k.request&&row.part.as_ref().is_some_and(|(e,h)|*e==a.key.fallback&&h.id()==a.key.fallback_mesh));
            if !same_cpu_row {state.lease_failed=true;return;}
            let grid=st.state().grid();
            let clean_edges=streaming::ChunkEdge::ALL.into_iter().all(|edge|grid.neighbor(k.id,edge).is_some_and(|peer|st.active_request(peer).is_some_and(|other|k.request.compatible_edge(other,grid,edge)&&!p.pending.contains(&peer)&&!sn.async_snow.has_open_edge(peer)&&sn.resident.get(&peer).is_some_and(|row|row.request==other&&st.active_entities(peer).is_some_and(|e|e.0==row.parent)))));
            let exact_latest=b.key.same_geometry(a.key)&&k.source>a.key.source&&bridge.source_sequence()==Some(k.source)&&bridge.area_m2().is_some_and(|x|x.to_bits()==k.area_bits)&&p.pending.frontier(k.id)==k.frontier&&!sn.async_snow.has_open_edge(k.id)&&clean_edges&&p.heightfield_journal.as_ref().map(|j|&j.lanes[L]).is_some_and(|j|j.generation==k.journal_generation&&j.last==Some(k.source))&&b.page.as_ref().is_some_and(|page|page.revision==k.source&&page.pristine_boundary.iter().all(|x|*x))&&b.upload_target.is_none()&&state.patch_worker.is_none();
            let actual_standby=r.token==b.token&&r.revision==k.source&&r.wall_revision==k.source&&!r.enabled&&r.candidate==b.entity&&r.mesh==b.mesh.id()&&r.images[0]==b.mask.id()&&r.road_tint==b.road_tint.as_ref().map(RoadTintGpu::witness)&&r.staged==b.staged.id().untyped()&&r.active==b.active.id().untyped()&&b.wall.as_ref().is_some_and(|w|r.wall.as_ref().is_some_and(|rw|rw.entity==w.entity&&rw.buffer==w.buffer.id()&&rw.mesh==w.mesh.id()&&rw.count==w.count&&rw.staged==w.staged.id().untyped()&&rw.active==w.active.id().untyped()&&rw.storage_records==w.storage_records))&&probe.standby_ack.load(Ordering::Acquire)==b.token;
            let hidden_fallback=shells.get_mut(a.key.fallback).ok().is_some_and(|(p,m,v,l)|p.parent()==k.parent&&m.0.id()==a.key.fallback_mesh&&*v==Visibility::Inherited&&*l==RenderLayers::none());
            if !exact_latest || !actual_standby || !hidden_fallback || !actual_slot(b,false,&mut tops,&mut walls) || probe.active_ack.load(Ordering::Acquire)!=a.token || probe.ack.load(Ordering::Acquire)!=a.token{return;}
            // Validate every exact component first, then swap pre-culling in
            // one system. The former active texture is only writable after
            // its actual extracted material binding switches to staging.
            if state.temporal{
                let Some(w)=b.wall.as_ref()else{return;};
                if tags.get(b.entity).is_err()||tags.get(w.entity).is_err(){state.lease_failed=true;return;}
                let stamp=(time.elapsed_secs_wrapped()*1000.).floor() as u32+1;
                tags.get_mut(b.entity).unwrap().value=stamp;tags.get_mut(w.entity).unwrap().value=stamp;
            }
            let (mut a,mut b)=(state.candidate.take().unwrap(),state.standby.take().unwrap());
            tops.get_mut(a.entity).unwrap().3.0=a.staged.clone();tops.get_mut(b.entity).unwrap().3.0=b.active.clone();
            let aw=a.wall.as_ref().unwrap();let bw=b.wall.as_ref().unwrap();
            walls.get_mut(aw.entity).unwrap().3.0=aw.staged.clone();walls.get_mut(bw.entity).unwrap().3.0=bw.active.clone();
            a.suppresses_fallback=false;b.suppresses_fallback=true;state.active_slot=1-state.active_slot;
            let mut active=probe.standby.take().unwrap();let mut standby=probe.request.take().unwrap();active.enabled=true;standby.enabled=false;active.history_start=state.temporal.then(||time.elapsed_secs_f64());standby.history_start=None;probe.request=Some(active);probe.standby=Some(standby);
            // The Arc belongs to the physical slot, not its temporary role.
            // An in-flight render observer for the old role must never write
            // its old token into the new active slot acknowledgement.
            std::mem::swap(&mut probe.ack,&mut probe.standby_ack);
            std::mem::swap(&mut probe.active_ack,&mut probe.standby_active_ack);
            probe.active_ack.store(0,Ordering::Release);
            state.swap_transition=Some(SwapTransition{prior:a.key,prior_token:a.token,next_token:b.token,frames:0});
            info!("SNOW_HEIGHTFIELD_LEASE atomic swap slot={} source={} token={} mask={:?} wall_buffer={:?}",state.active_slot,b.key.source,b.token,b.mask.id(),bw.buffer.id());
            state.candidate=Some(b);state.standby=Some(a);return;
        }
        // Initial activation uses the original exact CPU+GPU gate, additionally
        // requiring the other actual prepared slot and its real shader pipeline.
        if state.standby.as_ref().is_none_or(|b|probe.standby_ack.load(Ordering::Acquire)!=b.token){return;}
    }
    let Some(c) = state.candidate.as_mut() else {
        return;
    };
    let key = c.key;
    let current = (|| -> Option<()> {
        let (play, stream, snow, pilot, view) = (
            play.as_ref()?,
            stream.as_ref()?,
            snow.as_ref()?,
            pilot.as_ref()?,
            view.as_ref()?,
        );
        let bridge = &play.bridge;
        if !stream.snow_pairing_enabled()
            || loading
                .as_ref()
                .is_some_and(|l| l.blocks_input() || l.pending())
            || field.as_ref().is_some_and(|f| !f.is_hidden())
            || play.shop
            || bridge.role() != SessionRole::Solo
            || bridge.local_split_selected()
            || bridge.station_solo_pending()
            || bridge.station_solo_seated()
            || fleet.as_ref().is_some_and(|f| f.seated())
            || !play.history_ready
            || play.fatal_visual
            || bridge.fault().is_some()
            || !bridge.surface()?.is_compact()
            || !std::ptr::eq(view.terrain.as_ref(), stream.terrain())
            || bridge.scene_world_identity() != Some(key.world)
            || bridge.source_sequence() != Some(key.source)
            || bridge.area_m2()?.to_bits() != key.area_bits
            || play.heightfield_journal.as_ref().map(|j|&j.lanes[L]).is_none_or(|j| {
                j.generation != key.journal_generation || j.last != Some(key.source)
            })
            || snow.async_snow.epoch() != key.epoch
            || play.pending.frontier(key.id) != key.frontier
        {
            return None;
        }
        let grid = stream.state().grid();
        if region_target(grid,pilot.dir,key.lane,key.multi) != Some(key.id)
            || stream.active_request(key.id) != Some(key.request)
            || stream.active_entities(key.id) != Some((key.parent, None))
            || snow.async_snow.has_open_edge(key.id)
        {
            return None;
        }
        let row = snow.resident.get(&key.id)?;
        if row.parent != key.parent
            || row.request != key.request
            || row
                .part
                .as_ref()
                .is_none_or(|(e, h)| *e != key.fallback || h.id() != key.fallback_mesh)
        {
            return None;
        }
        let (marker, visibility, earth_mesh) = parents.get(key.parent).ok()?;
        if marker.staged
            || marker.layer != StreamSurfaceLayer::Earth
            || marker.request != key.request
            || *visibility != Visibility::Visible
            || earth_mesh.0.id() != key.earth_mesh
        {
            return None;
        }
        for edge in streaming::ChunkEdge::ALL {
            let peer = grid.neighbor(key.id, edge)?;
            let other = stream.active_request(peer)?;
            if !key.request.compatible_edge(other, grid, edge)
                || play.pending.contains(&peer)
                || snow.async_snow.has_open_edge(peer)
                || snow.resident.get(&peer).is_none_or(|r| {
                    r.request != other
                        || stream.active_entities(peer).is_none_or(|p| p.0 != r.parent)
                })
            {
                return None;
            }
        }
        let (camera, cam, layers) = cameras.single().ok()?;
        if camera != c.camera
            || !cam.is_active
            || layers.is_some_and(|l| !l.intersects(&RenderLayers::layer(0)))
        {
            return None;
        }
        let request = probe.request.as_ref()?;
        if c.upload_target.is_some()
            || c.page.as_ref().is_none_or(|p| p.revision != key.source)
            || c.wall_cpu
                .as_ref()
                .is_none_or(|cpu| cpu.count() != c.wall.as_ref().map_or(0, |w| w.count))
            || request.enabled != c.suppresses_fallback
            || request.candidate != c.entity
            || request.camera != c.camera
            || request.mesh != c.mesh.id()
            || request.images[0] != c.mask.id()
            || request.road_tint!=c.road_tint.as_ref().map(RoadTintGpu::witness)
            || request.staged != c.staged.id().untyped()
            || request.active != c.active.id().untyped()
            || !match (&request.wall, &c.wall) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.entity == b.entity
                        && a.mesh == b.mesh.id()
                        && a.buffer == b.buffer.id()
                        && a.staged == b.staged.id().untyped()
                        && a.active == b.active.id().untyped()
                        && a.count == b.count
                        && a.storage_records==b.storage_records
                        && a.stable==b.stable
                && a.storage_records==b.storage_records
                && a.stable==b.stable
                }
                _ => false,
            }
            || request.token != c.token
            || request.revision != key.source
            || request.wall_revision != key.source
            || request.wall_count != c.wall.as_ref().map_or(0, |w| w.count)
            || probe.ack.load(Ordering::Acquire) != c.token
        {
            return None;
        }
        Some(())
    })()
    .is_some();
    // Validate all currently owned components before enabling any of them.
    let mut fallback = shells.get_mut(key.fallback).ok();
    let mut top = tops.get_mut(c.entity).ok();
    let mut wall = c.wall.as_ref().and_then(|w| walls.get_mut(w.entity).ok());
    let exact_fallback = fallback.as_ref().is_some_and(|(p, m, v, l)| {
        p.parent() == key.parent
            && m.0.id() == key.fallback_mesh
            && **v == Visibility::Inherited
            && meshes.get(&m.0).is_some()
            && **l
                == if c.suppresses_fallback {
                    RenderLayers::none()
                } else {
                    RenderLayers::layer(0)
                }
    });
    let exact_top = top.as_ref().is_some_and(|(p, m, v, mat)| {
        p.parent() == key.parent
            && m.0 == c.mesh
            && **v == Visibility::Inherited
            && mat.0
                == if c.suppresses_fallback {
                    c.active.clone()
                } else {
                    c.staged.clone()
                }
    });
    let exact_wall = match (&c.wall, &wall) {
        (None, None) => true,
        (Some(w), Some((p, m, v, mat))) => {
            p.parent() == key.parent
                && m.0 == w.mesh
                && **v == Visibility::Inherited
                && mat.0
                    == if c.suppresses_fallback {
                        w.active.clone()
                    } else {
                        w.staged.clone()
                    }
        }
        _ => false,
    };
    let enable = current && exact_fallback && exact_top && exact_wall;
    if enable == c.suppresses_fallback {
        return;
    }
    if enable {
        if let Some((_, _, _, mat)) = top.as_mut() {
            mat.0 = c.active.clone();
        }
        if let (Some(w), Some((_, _, _, mat))) = (&c.wall, wall.as_mut()) {
            mat.0 = w.active.clone();
        }
        if let Some((_, _, _, layers)) = fallback.as_mut() {
            **layers = RenderLayers::none();
        }
        c.suppresses_fallback = true;
        if let Some(r) = probe.request.as_mut() {
            r.enabled = true;
        }
        info!(
            "SNOW_HEIGHTFIELD_PILOT active chunk={:?} source={} token={}",
            key.id, key.source, c.token
        );
    } else {
        // Missing/replaced fallback cannot be resurrected; its actual new
        // CPU row is already on default layer0. Only restore the exact old
        // matching mesh when it still exists and was suppressed by us.
        if let Some((p, m, _, layers)) = fallback.as_mut() {
            if p.parent() == key.parent
                && m.0.id() == key.fallback_mesh
                && **layers == RenderLayers::none()
            {
                **layers = RenderLayers::layer(0);
            }
        }
        if let Some((_, _, _, mat)) = top.as_mut() {
            mat.0 = c.staged.clone();
        }
        if let (Some(w), Some((_, _, _, mat))) = (&c.wall, wall.as_mut()) {
            mat.0 = w.staged.clone();
        }
        c.suppresses_fallback = false;
        probe.active_ack.store(0, Ordering::Release);
        if let Some(r) = probe.request.as_mut() {
            r.enabled = false;
        }
    }
}
/// Persistent immutable owner identity is independent of CPU presentation debt.
/// None in current_key can mean a temporary seam/old shell rebuild; never draw
/// the staged page in that condition, but retain its fixed assets and journal.
fn persistent_owner(world: &World, key: Key) -> Result<(), &'static str> {
    let play = world.get_resource::<NativeSessionPlay>().ok_or("session-lost")?;
    let stream = world.get_resource::<GlobalStreamRender>().ok_or("stream-lost")?;
    let view = world.get_resource::<WorldView>().ok_or("world-view-lost")?;
    let pilot = world.get_resource::<Pilot>().ok_or("pilot-lost")?;
    let snow = world.get_resource::<GlobeSnow>().ok_or("snow-lost")?;
    let bridge = &play.bridge;
    if !stream.snow_pairing_enabled() || bridge.role() != SessionRole::Solo
        || bridge.local_split_selected() || bridge.station_solo_pending()
        || bridge.station_solo_seated()
        || world.get_resource::<fleet::Fleet>().is_some_and(|f| f.seated())
        || !play.history_ready || play.fatal_visual || bridge.fault().is_some()
        || !std::ptr::eq(view.terrain.as_ref(), stream.terrain())
        || !bridge.surface().is_some_and(|f|f.is_compact())
        || bridge.scene_world_identity() != Some(key.world)
        || bridge.area_m2().is_none_or(|a| !a.is_finite() || a < f64::from_bits(key.area_bits))
        || bridge.source_sequence().is_none_or(|s|s < key.source)
    { return Err("authority-owner-changed"); }
    if snow.async_snow.epoch() != key.epoch { return Err("snow-epoch-changed"); }
    if play.heightfield_journal.as_ref().map(|j|&j.lanes[key.lane]).is_none_or(|j|j.generation!=key.journal_generation || j.last!=bridge.source_sequence()) {
        return Err("journal-owner-changed");
    }
    if region_target(stream.state().grid(),pilot.dir,key.lane,key.multi)!=Some(key.id)
        || stream.active_request(key.id)!=Some(key.request)
        || !active_without_water(world,key)
        || world.get::<GlobalStreamChunkPart>(key.parent).is_none_or(|p|p.staged || p.layer!=StreamSurfaceLayer::Earth || p.request!=key.request)
        || world.get::<Mesh3d>(key.parent).is_none_or(|m|m.0.id()!=key.earth_mesh)
        || world.resource::<Assets<Mesh>>().get(key.earth_mesh).is_none()
    { return Err("earth-owner-changed"); }
    Ok(())
}
fn candidate_geometry_valid(world: &World, c: &Candidate) -> bool {
    let road_id=c.road_tint.as_ref().map(|r|r.handle.id());
    let materials=world.resource::<Assets<SnowHeightfieldMaterial>>();
    let wall_materials=world.resource::<Assets<SnowContourWallMaterial>>();
    let road_matches=[&c.staged,&c.active].into_iter().all(|m|materials.get(m).is_some_and(|m|snow_heightfield_road_tint_binding(m)==road_id))&&c.wall.as_ref().is_none_or(|w|[&w.staged,&w.active].into_iter().all(|m|wall_materials.get(m).is_some_and(|m|snow_heightfield_road_tint_binding(&m.base)==road_id)))&&c.road_tint.as_ref().is_none_or(|r|world.resource::<Assets<Image>>().get(&r.handle).is_some_and(exact_road_tint_image));
    road_matches && world.get::<Camera>(c.camera).is_some()
        && c.wall
            .as_ref()
            .is_none_or(|w| w.valid(world, c.key.parent, c.suppresses_fallback))
        && active_without_water(world, c.key)
        && world
            .get::<ChildOf>(c.entity)
            .is_some_and(|p| p.parent() == c.key.parent)
        && world.get::<Mesh3d>(c.entity).is_some_and(|m| m.0 == c.mesh)
        && world.get::<Visibility>(c.entity) == Some(&Visibility::Inherited)
        && world
            .get::<MeshMaterial3d<SnowHeightfieldMaterial>>(c.entity)
            .is_some_and(|m| {
                m.0 == if c.suppresses_fallback {
                    c.active.clone()
                } else {
                    c.staged.clone()
                }
            })
}
fn pack_patch(
    page: &SnowHeightfieldPage,
    rects: Vec<SnowHeightfieldUpload>,
    token: u64,
    base: u64,
    target: u64,
) -> Result<PatchBatch, String> {
    let [w, h] = page.storage_dimensions();
    let mut total = 0usize;
    if rects.len() > MAX_PATCH_TOTAL_RECTS || page.revision != target || target <= base {
        return Err("pilot patch rect/revision cap".into());
    }
    let mut packed = Vec::with_capacity(rects.len());
    for rect in rects {
        if rect.width == 0
            || rect.height == 0
            || rect.x.checked_add(rect.width).is_none_or(|x| x > w)
            || rect.y.checked_add(rect.height).is_none_or(|y| y > h)
        {
            return Err("invalid actual dirty rect".into());
        }
        let len = (rect.width as usize)
            .checked_mul(rect.height as usize)
            .ok_or("patch size overflow")?;
        total = total.checked_add(len).ok_or("patch total overflow")?;
        if total > MAX_PATCH_TOTAL_BYTES {
            return Err("pilot patch byte cap".into());
        }
        if len > MAX_PATCH_FRAME_BYTES {
            return Err("single patch rect exceeds frame cap".into());
        }
        let mut bytes = Vec::with_capacity(len);
        for y in rect.y..rect.y + rect.height {
            let i = (y as usize) * (w as usize) + rect.x as usize;
            bytes.extend_from_slice(
                page.texels
                    .get(i..i + rect.width as usize)
                    .ok_or("missing dirty row")?,
            );
        }
        packed.push(PatchRect { rect, bytes });
    }
    Ok(PatchBatch {
        token,
        base,
        target,
        rects: packed,
        wall_bytes:None,
    })
}
fn sync_lease<const L:usize>(world:&mut World,state:&mut PilotState<L>,key:Option<Key>){
    let Some(a)=state.candidate.as_ref()else{return;};
    let Some(b)=state.standby.as_ref()else{state.lease_failed=true;if !a.suppresses_fallback {let a=state.candidate.take().unwrap();state.rejected=Some(a.key);retire::<L>(world,a);}return;};
    // Same exact owner throughout; a lost/cancelled lease leaves old drawable
    // GPU state untouched until the component-only CPU handover.
    if persistent_owner(world,a.key).is_err() || persistent_owner(world,b.key).is_err() || !candidate_geometry_valid(world,a) || !candidate_geometry_valid(world,b){state.lease_failed=true;}
    if state.lease_failed {
        state.lease_armed=false;
        if !a.suppresses_fallback {
            let b=state.standby.take().unwrap();let a=state.candidate.take().unwrap();state.rejected=key.or(Some(a.key));retire::<L>(world,b);retire::<L>(world,a);state.patch_worker=None;
            info!("SNOW_HEIGHTFIELD_LEASE retired after CPU handover");
        }
        return;
    }
    if !state.lease_armed {
        let probe=world.resource::<GpuProbe<L>>();
        if a.suppresses_fallback && probe.active_ack.load(Ordering::Acquire)==a.token && probe.standby_ack.load(Ordering::Acquire)==b.token {
            state.lease_armed=true;info!("SNOW_HEIGHTFIELD_LEASE armed source={} slots=({}, {})",a.key.source,a.token,b.token);
        }else if key.is_none_or(|k|k.source!=a.key.source || !k.same_geometry(a.key)) {state.lease_failed=true;}else{let a=state.candidate.as_mut().unwrap();a.wait_frames=a.wait_frames.saturating_add(1);if a.wait_frames>240{state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=initial-ack-timeout");}}
        return;
    }
    if let Some(t)=state.swap_transition.as_mut(){
        let probe=world.resource::<GpuProbe<L>>();
        if t.next_token==a.token && probe.active_ack.load(Ordering::Acquire)==a.token && probe.ack.load(Ordering::Acquire)==a.token {
            state.swap_transition=None;
            info!("SNOW_HEIGHTFIELD_LEASE swap display ack source={} token={}",a.key.source,a.token);
        }else{
            t.frames=t.frames.saturating_add(1);
            if t.frames>3 || t.next_token!=a.token {state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=swap-display-ack-timeout");}
            // Do not touch the previous active slot while the next actual
            // render witness is pending. Central scheduler independently
            // checks the current canonical boundary/journal on each offer.
            return;
        }
    }
    // Never use a stale or unknown boundary as a reason to postpone CPU debt.
    let Some(now)=key else {let a=state.candidate.as_mut().unwrap();a.debt_frames=a.debt_frames.saturating_add(1);if a.debt_frames>240{state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=pair-debt-timeout");}return;};
    let Some((rect,base_guarded))=a.page.as_ref().map(|p|(p.rect,p.revision))else{state.lease_failed=true;return;};
    state.candidate.as_mut().unwrap().debt_frames=0;
    let frost=world.resource::<NativeSessionPlay>().bridge.surface().expect("actual lease Frost");
    let guard_ok=world.resource::<NativeSessionPlay>().heightfield_journal.as_ref().map(|j|&j.lanes[L]).is_some_and(|j|j.pristine_guard_since(rect,base_guarded,now.source,now.journal_generation));
    if !guard_ok && certify_live_pilot_boundary(rect,frost).is_err(){state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=boundary");return;}
    if let Some((owner,target,task))=state.patch_worker.as_mut(){
        if let Some(result)=check_ready(task){let owner=*owner;let target=*target;state.patch_worker=None;
            let Some(b)=state.standby.as_mut().filter(|b|b.token==owner&&b.key.same_geometry(target)&&persistent_owner(world,target).is_ok())else{state.lease_failed=true;return;};
            match result{
                Ok((page,batch,wall_cpu,_))=>{
                    let count=wall_cpu.count();let Some(w)=b.wall.as_mut()else{state.lease_failed=true;return;};
                    if count>w.storage_records || batch.wall_bytes.as_ref().is_none_or(|bytes|!valid_spans(bytes,w.storage_records)){state.lease_failed=true;return;}
                    w.count=count;b.page=Some(page);b.wall_cpu=Some(wall_cpu);b.upload_target=Some(target);b.wait_frames=0;
                    let token=batch.token;let mut probe=world.resource_mut::<GpuProbe<L>>();probe.standby_ack.store(0,Ordering::Release);probe.standby_active_ack.store(0,Ordering::Release);
                    let Some(req)=probe.standby.as_mut()else{state.lease_failed=true;return;};
                    if req.enabled{state.lease_failed=true;return;}
                    req.token=token;req.revision=target.source;req.patch=Some(Arc::new(batch));req.wall=Some(w.witness());req.wall_revision=target.source;req.wall_count=count;
                    info!("SNOW_HEIGHTFIELD_LEASE patch queued slot={} base={} target={} token={} mask={:?} wall_buffer={:?}",1-state.active_slot,b.key.source,target.source,token,b.mask.id(),w.buffer.id());
                }
                Err(e)=>{state.lease_failed=true;
                    if state.simple_edge && (e.contains("cap")||e.contains("capacity")||e.contains("budget")) {state.simple_blocked_owner=Some(target);info!("SNOW_HEIGHTFIELD_SIMPLE_EDGE bounded fallback owner chunk={:?} source={} reason={e}",target.id,target.source);}
                    info!("SNOW_HEIGHTFIELD_LEASE revoked patch={e}");}
            }
        }
        return;
    }
    // Two immutable sources: coalesce incoming receipts while the prior
    // displayed state is still sampled. Never blend from an obsolete target.
    if world.resource::<GpuProbe<L>>().request.as_ref().and_then(|r|r.history_start).is_some(){return;}
    let Some(b)=state.standby.as_mut()else{return;};
    if let Some(target)=b.upload_target {
        let mut probe=world.resource_mut::<GpuProbe<L>>();let token=probe.standby.as_ref().map(|r|r.token);
        if token.is_some_and(|t|probe.standby_ack.load(Ordering::Acquire)==t){b.token=token.unwrap();b.key=target;b.upload_target=None;b.wait_frames=0;if let Some(r)=probe.standby.as_mut(){r.patch=None;}info!("SNOW_HEIGHTFIELD_LEASE patch ack slot={} revision={} token={}",1-state.active_slot,target.source,b.token);}
        else{b.wait_frames=b.wait_frames.saturating_add(1);if b.wait_frames>240{state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=upload-ack-timeout");}}
        return;
    }
    let a=state.candidate.as_ref().unwrap();
    let history=if state.temporal{a.wall_cpu.as_ref().map(|w|Arc::clone(&w.displaced))}else{None};
    if let Some(j)=world.resource_mut::<NativeSessionPlay>().heightfield_journal.as_mut().map(|j|&mut j.lanes[L]){j.prune(a.key.source.min(b.key.source));}
    if now.source==a.key.source || now.source==b.key.source {return;}
    let Some(keys)=world.resource::<NativeSessionPlay>().heightfield_journal.as_ref().map(|j|&j.lanes[L]).and_then(|j|j.keys(b.key.source,now.source))else{state.lease_failed=true;info!("SNOW_HEIGHTFIELD_LEASE revoked reason=journal-gap");return;};
    let Some(token)=state.next_token.checked_add(1)else{state.lease_failed=true;return;};state.next_token=token;
    let Some(mut page)=b.page.take()else{state.lease_failed=true;return;};let Some(wall_cpu)=b.wall_cpu.take()else{state.lease_failed=true;return;};
    let frost=world.resource::<NativeSessionPlay>().bridge.surface().expect("actual lease Frost").clone();let owner=b.token;let base=b.key.source;
    let task=AsyncComputeTaskPool::get().spawn(async move{
        let rects=page.refresh_dirty_tiles(&frost,&keys,now.source)?;if !page.pristine_boundary.into_iter().all(|v|v){return Err("non-pristine lease boundary".into());}
        let mut batch=pack_patch(&page,rects,token,base,now.source)?;
        let (mut wall_cpu,_)=prepare_walls(&page,wall_cpu,Some(&keys),history.as_deref().map(Vec::as_slice))?;
        batch.wall_bytes=Some(std::mem::take(&mut wall_cpu.patches));
        Ok((page,batch,wall_cpu,None))
    });
    state.patch_worker=Some((owner,now,task));
}
fn synchronize<const L:usize>(world: &mut World) {
    reset_journal_if_needed(world);
    world.resource_scope(|world,mut state:Mut<PilotState<L>>|{
        let key=current_key::<L>(world,state.multi);
        if state.lease_requested && state.candidate.is_some(){sync_lease(world,&mut state,key);return;}
        // Observe completed physical patch work even if its logical owner retired.
        if let Some((owner,target,task))=state.patch_worker.as_mut(){
            if let Some(result)=check_ready(task){let owner=*owner;let target=*target;state.patch_worker=None;
                if let Some(c)=state.candidate.as_mut().filter(|c|c.token==owner&&c.key.same_geometry(target)&&persistent_owner(world,target).is_ok()){
                    match result{
                        Ok((page,batch,wall_cpu,prepared))=>{
                            let wall_count=wall_cpu.count();
                            if prepared.as_ref().map_or(0,|p|p.count)!=wall_count{c.page=None;c.wall_cpu=None;return;}
                            let bounds=world.get::<Aabb>(c.entity).copied();
                            let wall=bounds.ok_or("wall top aabb").and_then(|b|install_wall(world,c.key.parent,b,&c.staged,&c.active,prepared).map_err(|_|"wall stage"));
                            let Ok(wall)=wall else{c.page=None;c.wall_cpu=None;return;};
                            if let Some(old)=c.wall.take(){old.retire(world);}c.wall=wall;c.wall_cpu=Some(wall_cpu);
                            c.page=Some(page);c.upload_target=Some(target);c.wait_frames=0;
                            let token=batch.token;
                            let mut probe=world.resource_mut::<GpuProbe<L>>();probe.ack.store(0,Ordering::Release);probe.active_ack.store(0,Ordering::Release);
                            if let Some(req)=probe.request.as_mut(){req.token=token;req.revision=target.source;req.patch=Some(Arc::new(batch));req.enabled=false;req.wall=c.wall.as_ref().map(WallCandidate::witness);req.wall_revision=target.source;req.wall_count=wall_count;}
                            info!("SNOW_HEIGHTFIELD_PILOT patch queued chunk={:?} base={} target={} token={} wall_records={} wall_capacity={}",target.id,c.key.source,target.source,token,wall_count,c.wall.as_ref().map_or(0,|w|w.capacity));
                        }
                        Err(e)=>{info!("SNOW_HEIGHTFIELD_PILOT patch rejected chunk={:?} reason={e}",target.id);c.page=None;}
                    }
                }
            }
        }
        // Any actual geometry/owner reset is a hard retirement. A changed
        // CPU shell under the SAME Earth can be safely rebound at activation.
        let hard_loss=state.candidate.as_ref().and_then(|c|{
            persistent_owner(world,c.key).err().or_else(||{
                (!candidate_geometry_valid(world,c)).then_some("pilot-assets-changed")
            }).or_else(||key.is_some_and(|k|!k.same_geometry(c.key)).then_some("current-owner-changed"))
        });
        if let Some(reason)=hard_loss{
            if state.candidate.as_ref().is_some_and(|c|c.suppresses_fallback){return;}
            let c=state.candidate.take().unwrap();
            info!("SNOW_HEIGHTFIELD_PILOT retire reason={reason} chunk={:?} source={} token={}",c.key.id,c.key.source,c.token);
            retire::<L>(world,c);
        }
        if let Some(mut c)=state.candidate.take(){
            let Some(now)=key else{
                // The component-only presentation switch already restored the
                // CPU shell. Last must not destroy an active prior candidate.
                if c.suppresses_fallback{state.candidate=Some(c);return;}
                c.debt_frames=c.debt_frames.saturating_add(1);
                if c.debt_frames==1{info!("SNOW_HEIGHTFIELD_PILOT retain staged during CPU pair debt chunk={:?} source={} token={}",c.key.id,c.key.source,c.token);}
                if c.debt_frames>240{info!("SNOW_HEIGHTFIELD_PILOT retire reason=pair-debt-timeout chunk={:?} token={}",c.key.id,c.token);retire::<L>(world,c);return;}
                state.candidate=Some(c);return;
            };
            c.debt_frames=0;
            if c.suppresses_fallback&&(now!=c.key||world.resource::<GpuProbe<L>>().ack.load(Ordering::Acquire)!=c.token){state.candidate=Some(c);return;}
            if let Some(target)=c.upload_target{
                let request=world.resource::<GpuProbe<L>>().request.as_ref().map(|r|r.token);
                if request.is_some_and(|token|world.resource::<GpuProbe<L>>().ack.load(Ordering::Acquire)==token){
                    c.token=request.unwrap();c.key=target;c.upload_target=None;c.wait_frames=0;
                    if let Some(req)=world.resource_mut::<GpuProbe<L>>().request.as_mut(){req.patch=None;}
                    if let Some(j)=world.resource_mut::<NativeSessionPlay>().heightfield_journal.as_mut().map(|j|&mut j.lanes[L]){j.prune(target.source);}
                    info!("SNOW_HEIGHTFIELD_PILOT patch ack chunk={:?} revision={} token={}",target.id,target.source,c.token);
                }
                // A failed GPU upload never activates. Retire if the owner
                // vanished; otherwise the exact existing CPU shell remains.
                if c.upload_target.is_some(){c.wait_frames=c.wait_frames.saturating_add(1);if c.wait_frames>120{info!("SNOW_HEIGHTFIELD_PILOT retire reason=render-ack-timeout chunk={:?} old_token={} requested_token={:?} actual_ack={}",c.key.id,c.token,world.resource::<GpuProbe<L>>().request.as_ref().map(|r|r.token),world.resource::<GpuProbe<L>>().ack.load(Ordering::Acquire));state.rejected=Some(now);retire::<L>(world,c);return;}}
                state.candidate=Some(c);return;
            }
            if state.patch_worker.is_some(){state.candidate=Some(c);return;}
            if c.page.is_none(){state.rejected=Some(now);retire::<L>(world,c);return;}
            // A CPU-only frontier replacement at unchanged source/area does not invalidate the canonical page.
            let same_revision=now.source==c.key.source&&now.area_bits==c.key.area_bits;
            if same_revision {
                // CPU fallback may have completed meanwhile. Rebind only the
                // newly validated exact current shell, never its retired ID.
                c.key=now;
                if !c.suppresses_fallback&&world.get::<RenderLayers>(now.fallback).is_none(){world.entity_mut(now.fallback).insert(RenderLayers::layer(0));}
                if !c.suppresses_fallback{c.wait_frames=c.wait_frames.saturating_add(1);if c.wait_frames>120{info!("SNOW_HEIGHTFIELD_PILOT retire reason=render-ack-timeout chunk={:?} old_token={} requested_token={:?} actual_ack={}",c.key.id,c.token,world.resource::<GpuProbe<L>>().request.as_ref().map(|r|r.token),world.resource::<GpuProbe<L>>().ack.load(Ordering::Acquire));state.rejected=Some(now);retire::<L>(world,c);return;}}
                state.candidate=Some(c);return;
            }
            // No source gap is ever guessed. Even a zero-change receipt has
            // a real sequence attribution in the journal.
            let keys=world.resource::<NativeSessionPlay>().heightfield_journal.as_ref().map(|j|&j.lanes[L]).and_then(|j|j.keys(c.key.source,now.source));
            let Some(keys)=keys else{info!("SNOW_HEIGHTFIELD_PILOT retire reason=journal-gap chunk={:?} base={} target={}",c.key.id,c.key.source,now.source);retire::<L>(world,c);return;};
            let Some(token)=state.next_token.checked_add(1)else{retire::<L>(world,c);return;};state.next_token=token;
            let base=c.key.source;let owner=c.token;
            info!("SNOW_HEIGHTFIELD_PILOT patch submitted chunk={:?} base={} target={} token={} dirty_keys={}",now.id,base,now.source,token,keys.len());
            let mut page=c.page.take().unwrap();
            let Some(wall_cpu)=c.wall_cpu.take()else{retire::<L>(world,c);return;};
            let frost:FrostSurface=world.resource::<NativeSessionPlay>().bridge.surface().expect("actual pilot Frost").clone();
            let task=AsyncComputeTaskPool::get().spawn(async move{
                let rects=page.refresh_dirty_tiles(&frost,&keys,now.source)?;
                if !page.pristine_boundary.iter().all(|b|*b)||!page.pristine_outer_ring(){return Err("pilot changed outer seam".into());}
                let batch=pack_patch(&page,rects,token,base,now.source)?;
                let (wall_cpu,prepared)=prepare_walls(&page,wall_cpu,Some(&keys),None)?;
                Ok((page,batch,wall_cpu,prepared))
            });
            state.patch_worker=Some((owner,now,task));state.candidate=Some(c);return;
        }
        if state.patch_worker.is_some(){return;}
        // Never start multiple physical jobs across owner retirement.
        if let Some((inflight,task))=state.worker.as_mut(){
            if let Some(result)=check_ready(task){let finished=*inflight;state.worker=None;
                if key==Some(finished){match result{
                    Ok((page,origin,wall_cpu,prepared,road_field))=>{let candidate=stage(world,&mut state,finished,page,origin,wall_cpu,prepared,road_field);state.candidate=candidate;if state.lease_requested {if let Some(a)=state.candidate.take(){state.active_slot=0;state.lease_armed=false;state.swap_transition=None;state.standby=create_standby(world,&mut state,&a);state.lease_failed=state.standby.is_none();state.candidate=Some(a);}}if state.candidate.is_none(){info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason=stage-seam-or-asset",finished.id,finished.source);state.rejected=Some(finished);}else {
                        let rect=state.candidate.as_ref().and_then(|c|c.page.as_ref()).map(|page|page.rect);
                        let mut play=world.resource_mut::<NativeSessionPlay>();
                        let edge=play.bridge.surface().map(|f|(f.tile_edge(),guard_cells(f)));
                        if let Some(j)=play.heightfield_journal.as_mut().map(|j|&mut j.lanes[L]){j.prune(finished.source);j.scope=rect.zip(edge).map(|(rect,(tile_edge,guard))|JournalScope{rect,tile_edge,guard}); j.latest_guard_change=None;}
                    }},
                    Err(e)=>{info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason={e}",finished.id,finished.source);state.rejected=Some(finished);},
                }}
            }
            return;
        }
        let Some(key)=key.filter(|k|state.rejected!=Some(*k))else{return;};
        if let Some(blocked)=state.simple_blocked_owner {
            if key.same_geometry(blocked){return;}
            state.simple_blocked_owner=None;
        }
        if state.maps.as_ref().is_none_or(|maps|maps.iter().any(|h|world.resource::<Assets<Image>>().get(h).is_none())){return;}
        if camera(world).is_none(){return;}
        let terrain=Arc::clone(&world.resource::<WorldView>().terrain);
        let layout=Arc::clone(&world.resource::<WorldView>().layout);
        let grid=world.resource::<GlobalStreamRender>().state().grid();
        let frost=world.resource::<NativeSessionPlay>().bridge.surface().expect("current pilot key requires live Frost");
        let paged=state.lease_requested && super::architecture_switch("FOREST_SNOW_VIRTUAL_PAGES");
        let bounded=if paged{SnowHeightfieldRect::canonical_chunk(key.request.spec,frost.face_resolution()).ok().is_some_and(|r|valid_virtual_core(UVec2::new(r.width,r.height)))}else{SnowHeightfieldRect::for_chunk(key.request.spec,frost.face_resolution()).ok().is_some_and(|rect|{
            let [w,h]=rect.texture_dimensions();rect.byte_len().ok().is_some_and(|bytes|valid_dims(w,h,bytes))
        })};
        if !bounded{state.rejected=Some(key);info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason=page-budget",key.id,key.source);return;}
        let frost:FrostSurface=frost.clone();
        if let Some(j)=world.resource_mut::<NativeSessionPlay>().heightfield_journal.as_mut().map(|j|&mut j.lanes[L]){j.prune(key.source);j.scope=None;}
        let simple_edge=state.simple_edge;let leased=state.lease_requested;
        let task=AsyncComputeTaskPool::get().spawn(async move{
            // Same old CPU road cap. Only explicit simple lease supports the
            // immutable visual packed field; old exact mode remains unchanged.
            let bound=grid.bounds(key.id).ok_or("invalid pilot chart bounds")?;
            let road=layout.road_near(bound.center,bound.cap_radius_rad*terrain.radius_m()+1.).is_some();
            if road&&!simple_edge{return Err("packed-road-tint-unmatched".into());}
            let geometry=build_chunk_mesh(&terrain,grid,key.request.spec).map_err(str::to_owned)?;
            rendered_dry_chunk(&terrain,grid,&geometry)?;
            let origin=geometry.chunk_origin_body;
            let page=if paged{SnowHeightfieldPage::build_virtual_chunk(&geometry,&frost,key.source)?}else{SnowHeightfieldPage::build_full_chunk(&geometry,&frost,key.source)?};
            let support=wall_support(&page,origin)?;let (wall_cpu,prepared)=prepare_walls(&page,WallCpu{simple_edge,lease:leased.then(WallSlots::default),patches:Vec::new(),vertex_owners:BTreeMap::new(),displaced:Arc::default(),history_owners:BTreeSet::new(),simple_runs:BTreeMap::new(),support,tiles:BTreeMap::new()},None,None)?;
            let road_field=if road{Some(packed_road_field(&layout,&terrain,grid,&page,frost.face_resolution())?)}else{None};
            Ok((page,origin,wall_cpu,prepared,road_field))
        });
        info!("SNOW_HEIGHTFIELD_PILOT submitted chunk={:?} source={}",key.id,key.source);
        state.worker=Some((key,task));
    });
}
/// Pure bound calculation shared by the real render submission cursor and
/// CPU regression. An empty revision is a legitimate zero-byte final batch.
fn frame_upload_count(lengths: impl Iterator<Item = usize>) -> Option<(usize, usize)> {
    quota_upload_count(lengths,MAX_PATCH_FRAME_BYTES,MAX_PATCH_FRAME_RECTS)
}
fn quota_upload_count(lengths:impl Iterator<Item=usize>,budget:usize,calls:usize)->Option<(usize,usize)>{
    let mut count=0usize;let mut total=0usize;
    for len in lengths {
        if len == 0 || len > budget {
            return None;
        }
        let next = total.checked_add(len)?;
        if count >= calls || next > budget {
            break;
        }
        count += 1;
        total = next;
    }
    Some((count, total))
}
fn apply_gpu_patch<const L:usize>(
    probe: Option<Res<GpuProbe<L>>>,
    images: Option<Res<RenderAssets<GpuImage>>>,
    queue: Option<Res<RenderQueue>>,
    instances: Option<Res<RenderMaterialInstances>>,
    buffers: Option<Res<RenderAssets<GpuShaderBuffer>>>,
    mut state: ResMut<RenderPatchState<L>>,
) {
    let (Some(probe), Some(images), Some(queue)) = (probe, images, queue) else {return;};
    state.current.retain(|m|[probe.request.as_ref(),probe.standby.as_ref()].into_iter().flatten().any(|r|r.images[0]==m.asset));
    for req in [probe.request.as_ref(),probe.standby.as_ref()].into_iter().flatten() {
        apply_gpu_patch_one(req,&images,&queue,instances.as_deref(),buffers.as_deref(),&mut state);
    }
}
fn apply_gpu_patch_one<const L:usize>(req:&RenderWitness,images:&RenderAssets<GpuImage>,queue:&RenderQueue,instances:Option<&RenderMaterialInstances>,buffers:Option<&RenderAssets<GpuShaderBuffer>>,state:&mut RenderPatchState<L>) {
    let asset = req.images[0];
    let Some(gpu) = images.get(asset) else {
        return;
    };
    let texture = gpu.texture.id();
    let desc = &gpu.texture_descriptor;
    if desc.format != TextureFormat::R8Unorm
        || !desc.usage.contains(TextureUsages::COPY_DST)
        || desc.dimension != TextureDimension::D2
        || desc.sample_count != 1
        || [desc.size.width, desc.size.height] != req.dimensions
        || desc.mip_level_count != 1
        || desc.size.depth_or_array_layers != 1
    {
        return;
    }
    if !state.current.iter().any(|s|s.asset==asset) {
        if req.patch.is_some() || !gpu.had_data {
            return;
        }
        state.current.push(RenderMaskState {
            asset,
            texture,
            revision: req.initial_revision,
            token: req.token,
            progress: None,
            wall_uploaded_token:req.token,
            stable_wall:None,
        });
    }
    let Some(current) = state
        .current
        .iter_mut()
        .find(|s| s.asset == asset && s.texture == texture)
    else {
        return;
    };
    // Stable padded storage is unique to the opt-in slots. Record the
    // actual initial GPU allocation and refuse a silent reallocation.
    if let Some(w)=req.wall.as_ref().filter(|w|w.stable){
        let Some(g)=buffers.and_then(|b|b.get(w.buffer))else{return;};
        if !g.had_data || g.buffer.size()!=(w.storage_records*SNOW_CONTOUR_WALL_RECORD_BYTES) as u64{return;}
        let id=(w.buffer,g.buffer.id());
        if current.stable_wall.is_some_and(|old|old!=id){return;}
        if current.stable_wall.is_none(){if req.patch.is_some(){return;}current.stable_wall=Some(id);}
    }
    if req.enabled{return;}
    let Some(batch) = &req.patch else {
        return;
    };
    // The real extracted material must be the all-discard staging handle;
    // never mutate a texture still sampled by the active old pilot binding.
    if instances
        .as_ref()
        .and_then(|i| i.instances.get(&MainEntity::from(req.candidate)))
        .is_none_or(|m| m.asset_id != req.staged)
    {
        return;
    }
    if req.wall_revision != req.revision
        || req.wall.as_ref().is_some_and(|wall| {
            instances
                .as_ref()
                .and_then(|i| i.instances.get(&MainEntity::from(wall.entity)))
                .is_none_or(|m| m.asset_id != wall.staged)
        })
    {
        return;
    }
    if current.revision == batch.target && current.token == batch.token {
        return;
    }
    if current.revision != batch.base
        || batch.target != req.revision
        || batch.token != req.token
        || batch.target <= batch.base
        || req.enabled
        || batch.rects.len() > MAX_PATCH_TOTAL_RECTS
    {
        return;
    }
    // Validate the entire logical revision once before its first bounded
    // render-frame slice. A partial texture always remains all-discard.
    if current.progress.is_none() {
        let mut total = 0usize;
        for p in &batch.rects {
            let r = p.rect;
            if r.width == 0
                || r.height == 0
                || r.x.checked_add(r.width).is_none_or(|x| x > desc.size.width)
                || r.y
                    .checked_add(r.height)
                    .is_none_or(|y| y > desc.size.height)
                || (r.width as usize).checked_mul(r.height as usize) != Some(p.bytes.len())
                || p.bytes.len() > MAX_PATCH_FRAME_BYTES
            {
                return;
            }
            let Some(sum) = total.checked_add(p.bytes.len()) else {
                return;
            };
            total = sum;
            if total > MAX_PATCH_TOTAL_BYTES {
                return;
            }
        }
        current.progress = Some(PatchProgress {
            token: batch.token,
            base: batch.base,
            target: batch.target,
            next_rect: 0,
            next_wall:0,
        });
    }
    let Some(progress) = current
        .progress
        .as_mut()
        .filter(|p| p.token == batch.token && p.base == batch.base && p.target == batch.target)
    else {
        return;
    };
    let start = progress.next_rect;
    if start > batch.rects.len() {
        return;
    }
    let share=if req.multi{2}else{1};let calls=MAX_PATCH_FRAME_RECTS/share;let bytes_limit=MAX_PATCH_FRAME_BYTES/share;
    let Some((count, frame_bytes)) =
        quota_upload_count(batch.rects[start..].iter().map(|p| p.bytes.len()),bytes_limit,calls)
    else {
        return;
    };
    let end = start + count;
    for p in &batch.rects[start..end] {
        let r = p.rect;
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &gpu.texture,
                mip_level: 0,
                origin: Origin3d {
                    x: r.x,
                    y: r.y,
                    z: 0,
                },
                aspect: TextureAspect::All,
            },
            &p.bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(r.width),
                rows_per_image: Some(r.height),
            },
            Extent3d {
                width: r.width,
                height: r.height,
                depth_or_array_layers: 1,
            },
        );
    }
    progress.next_rect = end;
    info!(
        "SNOW_HEIGHTFIELD_PILOT gpu_patch_slice token={} target={} blocks={}..{}/{} bytes={} texture_id={:?} image={:?}",
        batch.token,
        batch.target,
        start,
        end,
        batch.rects.len(),
        frame_bytes,
        texture,
        asset
    );
    if end == batch.rects.len() {
        if let Some(spans)=&batch.wall_bytes {
            let Some(wall)=req.wall.as_ref() else{return;};
            let Some(buffer)=buffers.and_then(|b|b.get(wall.buffer)) else{return;};
            if !wall.stable || current.stable_wall!=Some((wall.buffer,buffer.buffer.id())) || !buffer.had_data
                || buffer.buffer.size()!=(wall.storage_records*SNOW_CONTOUR_WALL_RECORD_BYTES) as u64 {return;}
            if current.wall_uploaded_token!=batch.token {
                if progress.next_wall==0 && !valid_spans(spans,wall.storage_records){return;}
                let mut n=count;let mut used=frame_bytes;
                while let Some(span)=spans.get(progress.next_wall) {
                    if n>=calls || used+span.bytes.len()>bytes_limit {return;}
                    queue.write_buffer(&buffer.buffer,(span.first*SNOW_CONTOUR_WALL_RECORD_BYTES) as u64,&span.bytes);
                    n+=1;used+=span.bytes.len();progress.next_wall+=1;
                }
                current.wall_uploaded_token=batch.token;
            }
        } else {current.wall_uploaded_token=batch.token;}
        current.revision = batch.target;
        current.token = batch.token;
        current.progress = None;
    }
}
fn observe_gpu<const L:usize>(
    probe: Option<Res<GpuProbe<L>>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
    images: Option<Res<RenderAssets<GpuImage>>>,
    materials: Option<Res<ErasedRenderAssets<PreparedMaterial>>>,
    instances: Option<Res<RenderMaterialInstances>>,
    specialized: Option<Res<SpecializedMaterialPipelineCache>>,
    cache: Option<Res<PipelineCache>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    masks: Res<RenderPatchState<L>>,
    buffers: Option<Res<RenderAssets<GpuShaderBuffer>>>,
    mut diagnostic: Local<(u64, u32, u32)>,
) {
    let (Some(probe),Some(meshes),Some(images),Some(materials),Some(instances),Some(specialized),Some(cache))=(probe,meshes,images,materials,instances,specialized,cache) else{return;};
    for (r,ack,active_ack) in [(probe.request.as_ref(),&probe.ack,&probe.active_ack),(probe.standby.as_ref(),&probe.standby_ack,&probe.standby_active_ack)] {
        if let Some(r)=r {observe_gpu_one(r,ack,active_ack,&meshes,&images,&materials,&instances,&specialized,&cache,&views,&masks,buffers.as_deref(),&mut diagnostic);}
    }
}
#[allow(clippy::too_many_arguments)]
fn observe_gpu_one<const L:usize>(r:&RenderWitness,ack:&AtomicU64,active_ack:&AtomicU64,meshes:&RenderAssets<RenderMesh>,images:&RenderAssets<GpuImage>,materials:&ErasedRenderAssets<PreparedMaterial>,instances:&RenderMaterialInstances,specialized:&SpecializedMaterialPipelineCache,cache:&PipelineCache,views:&Query<(&ExtractedView,&RenderVisibleEntities)>,masks:&RenderPatchState<L>,buffers:Option<&RenderAssets<GpuShaderBuffer>>,diagnostic:&mut (u64,u32,u32)) {
    let key = RetainedViewEntity::new(MainEntity::from(r.camera), None, 0);
    let actual = MainEntity::from(r.candidate);
    let visible = views.iter().any(|(view, visible)| {
        view.retained_view_entity == key
            && visible.classes.values().any(|class| {
                class
                    .entities_cpu_culling
                    .iter()
                    .any(|(_, main)| *main == actual)
                    || class.entities_gpu_culling.contains_key(&actual)
            })
    });
    let prepared = meshes.get(r.mesh).is_some()
        && r.images.iter().all(|id| images.get(*id).is_some())
        && r.road_tint.is_none_or(|(id,size)|images.get(id).is_some_and(|g|g.had_data&&g.texture_descriptor.format==TextureFormat::R8Unorm&&g.texture_descriptor.dimension==TextureDimension::D2&&g.texture_descriptor.mip_level_count==1&&[g.texture_descriptor.size.width,g.texture_descriptor.size.height]==size))
        && materials.get(r.staged).is_some()
        && materials.get(r.active).is_some();
    let actual_binding = instances.instances.get(&actual).is_some_and(|m| {
        if r.enabled {
            m.asset_id == r.active
        } else {
            m.asset_id == r.staged
        }
    });
    let pipeline = specialized
        .get(&key)
        .and_then(|s| s.get(&actual))
        .and_then(|id| cache.get_render_pipeline(*id))
        .is_some();
    // Initial ack needs real camera culling/pipeline evidence. Once active,
    // looking away cannot revoke a render-visible state merely for culling.
    let actual_mask = images.get(r.images[0]).is_some_and(|gpu| {
        masks.current.iter().find(|m|m.asset==r.images[0]).is_some_and(|m| {
            m.asset == r.images[0]
                && m.texture == gpu.texture.id()
                && m.revision == r.revision
                && m.token == r.token
                && m.progress.is_none()
                && m.wall_uploaded_token==r.token
                && r.wall.as_ref().filter(|w|w.stable).is_none_or(|w|buffers.and_then(|b|b.get(w.buffer)).is_some_and(|g|m.stable_wall==Some((w.buffer,g.buffer.id()))))
        })
    });
    let actual_wall = r.wall_revision == r.revision
        && r.wall_count == r.wall.as_ref().map_or(0, |w| w.count)
        && r.wall.as_ref().is_none_or(|w| {
            if w.storage_records == 0
                || w.count > w.storage_records
                || w.storage_records > MAX_SNOW_CONTOUR_WALL_SEGMENTS
                || meshes.get(w.mesh).is_none()
                || materials.get(w.staged).is_none()
                || materials.get(w.active).is_none()
            {
                return false;
            }
            let Some(buffer) = buffers.as_ref().and_then(|b| b.get(w.buffer)) else {
                return false;
            };
            if !buffer.had_data
                || buffer.buffer.size() != ((w.storage_records * SNOW_CONTOUR_WALL_RECORD_BYTES) as u64)
            {
                return false;
            }
            let e = MainEntity::from(w.entity);
            let wall_visible = views.iter().any(|(view, visible)| {
                view.retained_view_entity == key
                    && visible.classes.values().any(|c| {
                        c.entities_cpu_culling.iter().any(|(_, main)| *main == e)
                            || c.entities_gpu_culling.contains_key(&e)
                    })
            });
            if !wall_visible {
                return r.enabled && ack.load(Ordering::Acquire) == r.token;
            }
            instances
                .instances
                .get(&e)
                .is_some_and(|m| m.asset_id == if r.enabled { w.active } else { w.staged })
                && specialized
                    .get(&key)
                    .and_then(|s| s.get(&e))
                    .and_then(|id| cache.get_render_pipeline(*id))
                    .is_some()
        });
    let view_exists=views.iter().any(|(view,_)|view.retained_view_entity==key);
    let ready = view_exists && prepared
        && actual_wall
        && actual_mask
        && (if visible {
            actual_binding && pipeline
        } else {
            r.enabled && ack.load(Ordering::Acquire) == r.token
        });
    // Bounded diagnostics of the actual render witness, not a surrogate ack.
    // Emit only on a gate transition or every 30 failed frames for one token.
    if r.patch.is_some() && !ready {
        let wall_render = r.wall.as_ref().map(|w| {
            let e = MainEntity::from(w.entity);
            let wall_visible = views.iter().any(|(view, v)| view.retained_view_entity == key && v.classes.values().any(|c| c.entities_cpu_culling.iter().any(|(_, main)| *main == e) || c.entities_gpu_culling.contains_key(&e)));
            let pipeline_id = specialized.get(&key).and_then(|s| s.get(&e));
            let wall_pipeline = pipeline_id.and_then(|id|cache.get_render_pipeline(*id)).is_some();
            let wall_binding = instances.instances.get(&e).is_some_and(|m|m.asset_id == if r.enabled {w.active}else{w.staged});
            let buffer = buffers.as_ref().and_then(|b|b.get(w.buffer));
            let buffer_size = buffer.map(|b|b.buffer.size());
            let buffer_data = buffer.is_some_and(|b|b.had_data);
            let buffer_exact = buffer_data && buffer_size == Some((w.storage_records * SNOW_CONTOUR_WALL_RECORD_BYTES) as u64);
            let wall_mesh = meshes.get(w.mesh).is_some();
            let wall_staged = materials.get(w.staged).is_some();
            let wall_active = materials.get(w.active).is_some();
            (wall_visible,wall_pipeline,wall_binding,buffer_exact,wall_mesh,wall_staged,wall_active,buffer_size,buffer_data,pipeline_id)
        });
        let mut flags = u32::from(prepared) | (u32::from(actual_mask)<<1) | (u32::from(visible)<<2) | (u32::from(actual_binding)<<3) | (u32::from(pipeline)<<4) | (u32::from(actual_wall)<<5);
        if let Some((v,p,b,s,m,st,ac,_,_,_))=wall_render.as_ref(){
            for (i, flag) in [*v,*p,*b,*s,*m,*st,*ac].into_iter().enumerate(){flags|=u32::from(flag)<<(6+i);}
        }
        if diagnostic.0 != r.token || diagnostic.1 != flags || diagnostic.2 % 30 == 0 {
            info!("SNOW_HEIGHTFIELD_PILOT gpu_ack_wait token={} target={} flags={flags:#06x} top_prepared={prepared} top_visible={visible} top_binding={actual_binding} top_pipeline={pipeline} mask_exact={actual_mask} mask_state={:?} wall_exact={actual_wall} wall_detail=(visible,pipeline,binding,buffer_exact,mesh,staged,active,bytes,data,pipeline_id):{:?} expected_wall_bytes={}",r.token,r.revision,masks.current.iter().find(|m|m.asset==r.images[0]).map(|m|(m.revision,m.token,m.progress.is_none())),wall_render,r.wall.as_ref().map_or(0,|w|w.storage_records)*SNOW_CONTOUR_WALL_RECORD_BYTES);
        }
        if diagnostic.0 != r.token || diagnostic.1 != flags { *diagnostic=(r.token,flags,1); } else {diagnostic.2=diagnostic.2.saturating_add(1);}
    }
    // Actual active QA ack requires the real render-world material binding
    // and visible pipeline after Render, not the preparatory all-discard ack.
    let wall_visibly_active = r.wall.as_ref().is_none_or(|wall| {
        let e = MainEntity::from(wall.entity);
        instances
            .instances
            .get(&e)
            .is_some_and(|m| m.asset_id == wall.active)
            && views.iter().any(|(view, visible)| {
                view.retained_view_entity == key
                    && visible.classes.values().any(|c| {
                        c.entities_cpu_culling.iter().any(|(_, main)| *main == e)
                            || c.entities_gpu_culling.contains_key(&e)
                    })
            })
    });
    if ready && r.enabled && visible && wall_visibly_active {
        active_ack.store(r.token, Ordering::Release);
    } else if !ready || !r.enabled {
        let _ = active_ack
            .compare_exchange(r.token, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
    if ready {
        ack.store(r.token, Ordering::Release);
    } else {
        let _ = ack
            .compare_exchange(r.token, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pilot_requires_full_canonical_gutter_and_core_boundary() {
        let mut bytes = vec![255; 8 * 8];
        bytes[3 * 8 + 3] = 0;
        assert!(full_edge_ring(&bytes, 8, 8));
        bytes[3 * 8 + 1] = 254;
        assert!(!full_edge_ring(&bytes, 8, 8));
        assert!(!full_edge_ring(&bytes, 9, 8));
    }
    #[test]
    fn journal_refuses_missing_source_and_preserves_explicit_zero_receipt() {
        let mut j = PilotJournal::default();
        j.reset(Some(10));
        let key = thaw::FrostTileKey {
            face: thaw::FrostFace::PosX,
            x: 2,
            y: 3,
        };
        j.rows.insert(11, vec![key]);
        j.rows.insert(12, Vec::new());
        j.last = Some(12);
        assert_eq!(j.keys(10, 12), Some(vec![key]));
        assert_eq!(j.keys(11, 12), Some(Vec::new()));
        j.rows.remove(&11);
        assert!(j.keys(10, 12).is_none());
        let generation = j.generation;
        j.reset(Some(12));
        assert!(j.generation > generation);
        assert!(j.keys(10, 12).is_none());
    }
    #[test]
    fn realistic_dirty_page_upload_is_bounded_across_frames() {
        // 316 full 256² R8 blocks are a conservative upper bound on the
        // 19,096,576-byte measured real 800m² paired CPU fixture.
        let sizes = vec![256usize * 256; 316];
        let mut start = 0;
        let mut frames = 0;
        let mut sum = 0;
        while start < sizes.len() {
            let (count, bytes) = frame_upload_count(sizes[start..].iter().copied()).unwrap();
            assert!(count > 0 && count <= MAX_PATCH_FRAME_RECTS && bytes <= MAX_PATCH_FRAME_BYTES);
            start += count;
            sum += bytes;
            frames += 1;
            if start < sizes.len() {
                assert!(frames < 10);
            }
        }
        assert_eq!(frames, 10);
        assert_eq!(sum, sizes.iter().sum::<usize>());
        assert_eq!(frame_upload_count(std::iter::empty()), Some((0, 0)));
        assert!(frame_upload_count(std::iter::once(MAX_PATCH_FRAME_BYTES + 1)).is_none());
    }
    #[test]
    fn journal_scope_keeps_actual_intersecting_gutter_tiles() {
        let scope = JournalScope {
            rect: SnowHeightfieldRect {
                face: thaw::FrostFace::PosX,
                x0: 32,
                y0: 32,
                width: 32,
                height: 32,
            },
            tile_edge: 16,guard:1,
        };
        let key = |face, x, y| thaw::FrostTileKey { face, x, y };
        assert!(scope.includes(key(thaw::FrostFace::PosX, 1, 2)));
        assert!(scope.includes(key(thaw::FrostFace::PosX, 4, 2)));
        assert!(!scope.includes(key(thaw::FrostFace::PosX, 0, 2)));
        assert!(!scope.includes(key(thaw::FrostFace::NegX, 2, 2)));
    }
    #[test]
    fn actual_fixed_dry_support_is_admitted_and_water_mesh_rejected() {
        let grid = streaming::ChunkGrid::new(56).unwrap();
        let spec = preview_streaming_mesh::ChunkMeshSpec::new(
            ChunkId(18185),
            grid,
            streaming::ChunkLod::Near,
            8,
            [8; 4],
        )
        .unwrap();
        let recipe = terrain::SelectedPlanetRecipe {
            size_id: 1,
            version: 2,
            face_resolution: 262144,
            graph_face_side: 56,
            village_count: 24,
            additional_links: 5,
            vegetation_subdivisions: 8,
            biome_version: terrain::biome::BIOME_RECIPE_VERSION,
        };
        let make = |mean_elevation_m| {
            ForestTerrain::with_selected_recipe(
                7,
                2000.,
                terrain::ForestTerrainSettings {
                    mean_elevation_m,
                    broad_amplitude_m: 0.,
                    hill_amplitude_m: 0.,
                    detail_amplitude_m: 0.,
                    ..default()
                },
                recipe,
            )
            .unwrap()
        };
        let dry = make(8.);
        let geometry = build_chunk_mesh(&dry, grid, spec).unwrap();
        assert!(rendered_dry_chunk(&dry, grid, &geometry).is_ok());
        let wet = make(-2.);
        let geometry = build_chunk_mesh(&wet, grid, spec).unwrap();
        assert!(!geometry.water.is_empty());
        assert!(rendered_dry_chunk(&wet, grid, &geometry).is_err());
    }
    #[test]
    fn pilot_caps_full_exact_allocation() {
        assert!(valid_dims(4684, 4684, 4684 * 4684));
        assert!(!valid_dims(8192, 8192, 8192 * 8192));
        assert!(!valid_dims(32, 32, 1023));
        assert!(!valid_dims(9000, 3, 27000));
    }
}
