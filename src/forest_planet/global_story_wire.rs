//! E249 opt-in host-only story snapshot lane. Existing E248 StorySnapshot is
//! the only serialized story ledger. No wallet, frost mask, payment, or guest
//! action is replicated here. Transport supplies an authenticated SessionBinding
//! out of band; this codec checksum is NOT authentication or an anti-cheat MAC.
use crate::{
    global_checkpoint::global_checkpoint_network_profile,
    global_save_adapter::{GlobalSaveProfile, global_save_profile},
    global_story_adapter::{GlobalStoryAdapter, GlobalStoryView},
    layout::{ForestLayout, RoadKind},
    preview_economy::ForestEconomy,
    preview_story::{StorySettings, StorySnapshot},
    receipt_regions::{RegionAccumulator, RegionOwner, RegionPartition},
    replica::WorldIdentity,
    terrain::ForestTerrain,
    thaw::{
        FINE_FACE_RESOLUTION, FULL_FROST, FrostFace, FrostSnapshot, FrostSurface, FrostTileState,
        ThawDelta,COMPACT_FROST_SNAPSHOT_VERSION,
    },
    transport::SessionBinding,
};
use bevy::prelude::Resource;
use std::fmt;
use super::global_paged_replica::{PageSender,PageReceiver,PagedFrame,PagedKind,PagedLane,PagedTransfer,PagedFrostSeal,
    PagedReplicaSender,PagedReplicaCompleted,PAGED_FRAME_MAX};

pub const STORY_WIRE_MAGIC: [u8; 8] = *b"FRSTORY1";
// Separate incomplete/opt-in compact representation. Old V7 transport
// routing intentionally recognizes only FRSTORY1, never this header.
pub(crate) const COMPACT_STORY_WIRE_MAGIC:[u8;8]=*b"FRSTORC1";
pub const STORY_WIRE_VERSION: u16 = 1;
pub const MAX_STORY_WIRE_BYTES: usize = 256 * 1024;
const HEADER_LEN: usize = 80;
const CHECKSUM_OFFSET: usize = 72;
const MAX_VILLAGES: usize = 128;
const MAX_MILESTONES: usize = 32;
// Same existing Frost transport snapshot limits; this is a bound on local
// temporary verification work, not a second persisted or transmitted mask.
const MAX_SURFACE_TILES: usize = 1_000_000;
const MAX_SURFACE_MIXED_BYTES: usize = 64 * 1024 * 1024;
// Optional verification work is independently bounded by actual stored
// intervals/mixed bytes and their analytic square decomposition, not by
// the number of logical cleared tiles. Full fine globe = six rows/squares.
const MAX_COMPACT_RUNS:usize=250_000;
const MAX_COMPACT_MIXED_TILES:usize=125_000;
const MAX_COMPACT_MIXED_BYTES:usize=32*1024*1024;
const MAX_COMPACT_CLEAR_SQUARES:usize=1_000_000;
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoryWireError {
    InvalidBinding,
    ForeignProfile,
    ForeignSurface,
    StaleFrontier,
    WrongSourceSequence,
    Conflict,
    Oversize,
    Malformed(&'static str),
    InvalidStory(String),
}
impl fmt::Display for StoryWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StoryWireError {}
impl From<String> for StoryWireError {
    fn from(s: String) -> Self {
        Self::InvalidStory(s)
    }
}
fn checked_binding(b: SessionBinding) -> Result<SessionBinding, StoryWireError> {
    SessionBinding::new(b.world, b.peer, b.session).map_err(|_| StoryWireError::InvalidBinding)
}

/// Validated immutable references, built once per actual world/binding. The
/// guest's existing disposable balance configuration can be supplied here; no
/// balance/ownership/paid state is retained or manufactured in guest view.
#[derive(Resource, Clone)]
pub struct StoryWireContext {
    binding: SessionBinding,
    layout_stamp: Stamp,
    settings: StorySettings,
    partition: RegionPartition,
    radius_bits: u64,
    face_resolution:u32,
    villages: usize,
    milestones: usize,
    compact:bool,
    paged:bool,
}
impl StoryWireContext {
    pub fn new(
        binding: SessionBinding,
        profile: &GlobalSaveProfile,
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        settings: &StorySettings,
        economy_config: &ForestEconomy,
    ) -> Result<Self, StoryWireError> {
        let expected=global_checkpoint_network_profile(profile,economy_config,settings)
            .map_err(|_| StoryWireError::ForeignProfile)?;
        Self::new_checked(binding,profile,terrain,layout,settings,expected)
    }
    /// Bridge-only production seam. The parent owns the typed extended
    /// identity, validates its actual immutable base/profile before calling;
    /// the complete terrain/layout identity is independently verified here.
    /// The historical public fixture constructor never accepts such a digest.
    pub(super) fn new_checked(binding:SessionBinding,profile:&GlobalSaveProfile,
        terrain:&ForestTerrain,layout:&ForestLayout,settings:&StorySettings,
        verified_profile:u64)->Result<Self,StoryWireError>{
        Self::new_selected(binding,profile,terrain,layout,settings,verified_profile,false,false)
    }
    /// Explicit future compact lane; only a caller with the actual verified
    /// frozen profile can select it. No current network negotiator uses it.
    pub(crate) fn new_compact_checked(binding:SessionBinding,profile:&GlobalSaveProfile,
        terrain:&ForestTerrain,layout:&ForestLayout,settings:&StorySettings,
        verified_profile:u64)->Result<Self,StoryWireError>{
        Self::new_selected(binding,profile,terrain,layout,settings,verified_profile,true,false)
    }
    /// Only the explicit separately identified paged profile selects this
    /// context. The old compact reference-mask cap/bytes remain unchanged.
    pub(crate) fn new_paged_checked(binding:SessionBinding,profile:&GlobalSaveProfile,
        terrain:&ForestTerrain,layout:&ForestLayout,settings:&StorySettings,
        verified_profile:u64)->Result<Self,StoryWireError>{
        if terrain.selected_planet_recipe().is_none(){return Err(StoryWireError::ForeignProfile);}
        Self::new_selected(binding,profile,terrain,layout,settings,verified_profile,true,true)
    }
    fn new_selected(binding:SessionBinding,profile:&GlobalSaveProfile,
        terrain:&ForestTerrain,layout:&ForestLayout,settings:&StorySettings,
        verified_profile:u64,compact:bool,paged:bool)->Result<Self,StoryWireError>{
        let binding=checked_binding(binding)?;
        let villages = layout.villages().len();
        let milestones = settings.village_milestones.len();
        if villages==0||milestones==0||(!paged&&(!(1..=MAX_VILLAGES).contains(&villages)||!(1..=MAX_MILESTONES).contains(&milestones)))
            ||villages.checked_mul(milestones).and_then(|v|v.checked_add(1)).is_none(){return Err(StoryWireError::Oversize);}
        let actual = profile.rebuild(terrain,layout)
        .map_err(|_| StoryWireError::ForeignProfile)?;
        if actual != *profile || verified_profile!=binding.world.profile {
            return Err(StoryWireError::ForeignProfile);
        }
        let surface=profile.new_frost(compact)
            .map_err(|_|StoryWireError::ForeignProfile)?;
        let partition =
            RegionPartition::from_layout(layout, &surface, settings.village_region_extra_m)
                .map_err(|e| StoryWireError::InvalidStory(format!("{e:?}")))?;
        Ok(Self {
            binding,
            layout_stamp: layout_stamp(layout),
            settings: settings.clone(),
            partition,
            radius_bits: surface.radius_m().to_bits(),
            face_resolution: surface.face_resolution(),
            villages,
            milestones,
            compact,paged,
        })
    }
    pub fn binding(&self) -> SessionBinding {
        self.binding
    }
    pub(super) fn check_layout(&self,layout:&ForestLayout)->Result<(),StoryWireError>{
        if layout_stamp(layout)!=self.layout_stamp{return Err(StoryWireError::ForeignProfile);}Ok(())
    }
    /// A freshly authenticated session in the same immutable world, e.g. new
    /// JoinTicket. Reuse its exact already-validated frozen partition safely.
    pub fn for_binding(&self, binding: SessionBinding) -> Result<Self, StoryWireError> {
        let binding = checked_binding(binding)?;
        if binding.world != self.binding.world {
            return Err(StoryWireError::ForeignProfile);
        }
        Ok(Self {
            binding,
            ..self.clone()
        })
    }
    fn snapshot_surface(&self, surface: &FrostSurface) -> Result<FrostSnapshot, StoryWireError> {
        if self.compact||surface.is_compact()||surface.radius_m().to_bits() != self.radius_bits
            || surface.face_resolution() != self.face_resolution
        {
            return Err(StoryWireError::ForeignSurface);
        }
        if surface.stored_tiles() > MAX_SURFACE_TILES
            || surface.allocated_frost_bytes() > MAX_SURFACE_MIXED_BYTES
        {
            return Err(StoryWireError::Oversize);
        }
        surface.try_legacy_snapshot().map_err(|_|StoryWireError::ForeignSurface)
    }
    /// Hash the complete exact canonical compact shape by borrowed maximal
    /// intervals and mixed scalar rows. No legacy snapshot/leaf expansion.
    fn compact_stamp(&self,surface:&FrostSurface)->Result<Stamp,StoryWireError>{
        if !self.compact||self.paged||!surface.is_compact()||surface.radius_m().to_bits()!=self.radius_bits
            ||surface.face_resolution()!=self.face_resolution{
            return Err(StoryWireError::ForeignSurface);
        }
        let storage=surface.compact_storage().ok_or(StoryWireError::ForeignSurface)?;
        if storage.clear_runs>MAX_COMPACT_RUNS||storage.mixed_tiles>MAX_COMPACT_MIXED_TILES
            ||storage.mixed_bytes>MAX_COMPACT_MIXED_BYTES{
            return Err(StoryWireError::Oversize);
        }
        // Projection traverses the actual aligned clear squares, not the
        // logical tile count. Bound even highly fragmented selected masks
        // before any independent physical-region verification.
        if surface.compact_clear_squares().ok_or(StoryWireError::ForeignSurface)?
            .take(MAX_COMPACT_CLEAR_SQUARES+1).count()>MAX_COMPACT_CLEAR_SQUARES{
            return Err(StoryWireError::Oversize);
        }
        let mut h=Digest::new();
        h.add(b"ForestStoryWire/compact-reference-mask-v1\0");
        let version=crate::thaw::compact_frost_snapshot_version(surface.face_resolution());
        h.add(&version.to_le_bytes());
        h.add(&surface.radius_m().to_bits().to_le_bytes());
        h.add(&surface.face_resolution().to_le_bytes());
        h.add(&surface.tile_edge().to_le_bytes());
        h.add(&(storage.clear_runs as u64).to_le_bytes());
        h.add(&storage.clear_tiles.to_le_bytes());
        let(mut runs,mut tiles)=(0usize,0u64);
        for r in surface.compact_clear_run_rows().ok_or(StoryWireError::ForeignSurface)?{
            h.add(&[compact_face_byte(r.face)]);
            h.add(&u32::try_from(r.start_morton).map_err(|_|StoryWireError::Oversize)?.to_le_bytes());
            if version==COMPACT_FROST_SNAPSHOT_VERSION {
                h.add(&u32::try_from(r.end_morton_exclusive).map_err(|_|StoryWireError::Oversize)?.to_le_bytes());
            }else{h.add(&r.end_morton_exclusive.to_le_bytes());}
            runs+=1;
            tiles=tiles.checked_add(u64::from(r.end_morton_exclusive-r.start_morton)).ok_or(StoryWireError::Oversize)?;
        }
        if runs!=storage.clear_runs||tiles!=storage.clear_tiles{return Err(StoryWireError::ForeignSurface);}
        h.add(&(storage.mixed_tiles as u64).to_le_bytes());
        h.add(&(storage.mixed_bytes as u64).to_le_bytes());
        let(mut rows,mut bytes)=(0usize,0usize);
        for (key,values) in surface.compact_mixed_rows().ok_or(StoryWireError::ForeignSurface)?{
            h.add(&[compact_face_byte(key.face)]);h.add(&key.x.to_le_bytes());h.add(&key.y.to_le_bytes());
            h.add(&(values.len() as u64).to_le_bytes());h.add(values);
            rows+=1;bytes=bytes.checked_add(values.len()).ok_or(StoryWireError::Oversize)?;
        }
        if rows!=storage.mixed_tiles||bytes!=storage.mixed_bytes{return Err(StoryWireError::ForeignSurface);}
        Ok(Stamp(h.0))
    }
}
fn compact_face_byte(face:FrostFace)->u8{
    match face{FrostFace::PosX=>0,FrostFace::NegX=>1,FrostFace::PosY=>2,
        FrostFace::NegY=>3,FrostFace::PosZ=>4,FrostFace::NegZ=>5}
}

/// Deterministic two-lane identity of the complete canonical sparse surface.
/// No secrecy/signature claim. All fields and all stored scalar bytes enter the
/// stamp; equal area at different positions cannot normally alias. The exact
/// regional verification below independently checks the physical village buckets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp([u64; 2]);
struct Digest([u64; 2]);
impl Digest {
    fn new() -> Self {
        Self([0xcbf29ce484222325, 0x84222325cbf29ce4])
    }
    fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0[0] = (self.0[0] ^ u64::from(b)).wrapping_mul(0x100000001b3);
            self.0[1] = (self.0[1] ^ u64::from(b).rotate_left(17)).wrapping_mul(0x9e3779b185ebca87);
        }
    }
}
// Only explicitly selected worlds carry this additional witness. A Medium
// profile can have the same generated geometry as a legacy look-alike, but
// never the same immutable provenance or later layout recheck. Do not append
// even a discriminator byte for None: historical layout stamps stay exact.
fn add_selected_layout_marker(h:&mut Digest,selected:Option<crate::terrain::SelectedPlanetRecipe>){
    let Some(recipe)=selected else{return;};
    h.add(b"ForestStoryWire/selected-layout-marker-v1\0");
    h.add(&[recipe.size_id]);
    h.add(&recipe.version.to_le_bytes());
    h.add(&recipe.face_resolution.to_le_bytes());
    h.add(&recipe.biome_version.to_le_bytes());
    h.add(&recipe.graph_face_side.to_le_bytes());
    h.add(&recipe.village_count.to_le_bytes());
    h.add(&recipe.additional_links.to_le_bytes());
    h.add(&[recipe.vegetation_subdivisions]);
}
// Owned immutable source witness, no duplicate ForestLayout in a resource.
// Live restore layout must match every frozen setting, stable village anchor,
// and road segment from the exact profile verified on Context construction.
fn layout_stamp(layout: &ForestLayout) -> Stamp {
    let mut h = Digest::new();
    h.add(b"ForestStoryWire/frozen-layout-v1\0");
    h.add(&layout.seed().to_le_bytes());
    h.add(&layout.radius_m().to_bits().to_le_bytes());
    add_selected_layout_marker(&mut h,layout.selected_planet_recipe());
    let s = layout.settings();
    for x in [
        s.graph_face_side,
        s.village_count,
        s.additional_links,
        u16::from(s.vegetation_subdivisions),
    ] {
        h.add(&x.to_le_bytes());
    }
    for x in [
        s.village_min_spacing_m,
        s.settlement_radius_m,
        s.settlement_max_slope_deg,
        s.settlement_max_relief_m,
        s.road_half_width_m,
        s.trail_half_width_m,
        s.max_road_grade_deg,
        s.max_road_surface_slope_deg,
        s.route_sample_step_m,
        s.shoreline_margin_m,
    ] {
        h.add(&x.to_bits().to_le_bytes());
    }
    let t = layout.terrain_settings();
    for x in [
        t.mean_elevation_m,
        t.broad_wavelength_m,
        t.broad_amplitude_m,
        t.hill_wavelength_m,
        t.hill_amplitude_m,
        t.detail_wavelength_m,
        t.detail_amplitude_m,
        t.moisture_wavelength_m,
        t.lake_level_m,
        t.wetland_height_m,
        t.wetland_min_moisture,
        t.normal_probe_step_m,
    ] {
        h.add(&x.to_bits().to_le_bytes());
    }
    h.add(&(layout.villages().len() as u64).to_le_bytes());
    for v in layout.villages() {
        h.add(&v.id.0.to_le_bytes());
        h.add(&v.node.0.to_le_bytes());
        h.add(&[u8::from(v.is_homebase)]);
        for p in [v.direction, v.ground_position, v.access_heading] {
            for x in p.to_array() {
                h.add(&x.to_bits().to_le_bytes());
            }
        }
        for x in [
            v.clearing_radius_m,
            v.sampled_max_slope_deg,
            v.sampled_relief_m,
        ] {
            h.add(&x.to_bits().to_le_bytes());
        }
    }
    h.add(&(layout.roads().len() as u64).to_le_bytes());
    for r in layout.roads() {
        h.add(&r.id.0.to_le_bytes());
        h.add(&r.from.0.to_le_bytes());
        h.add(&r.to.0.to_le_bytes());
        h.add(&[match r.kind {
            RoadKind::CountryLane => 0,
            RoadKind::Footpath => 1,
        }]);
        for p in [r.start, r.end] {
            for x in p.to_array() {
                h.add(&x.to_bits().to_le_bytes());
            }
        }
        for x in [
            r.half_width_m,
            r.length_m,
            r.sampled_max_grade_deg,
            r.sampled_max_surface_slope_deg,
            r.sampled_min_elevation_m,
        ] {
            h.add(&x.to_bits().to_le_bytes());
        }
    }
    Stamp(h.0)
}
fn surface_stamp(snapshot: &FrostSnapshot) -> Stamp {
    let mut h = Digest::new();
    h.add(b"ForestStoryWire/reference-mask-v1\0");
    h.add(&snapshot.version.to_le_bytes());
    h.add(&snapshot.radius_m.to_bits().to_le_bytes());
    h.add(&snapshot.face_resolution.to_le_bytes());
    h.add(&(snapshot.tiles.len() as u64).to_le_bytes());
    for t in &snapshot.tiles {
        let face = match t.key.face {
            FrostFace::PosX => 0,
            FrostFace::NegX => 1,
            FrostFace::PosY => 2,
            FrostFace::NegY => 3,
            FrostFace::PosZ => 4,
            FrostFace::NegZ => 5,
        };
        h.add(&[face]);
        h.add(&t.key.x.to_le_bytes());
        h.add(&t.key.y.to_le_bytes());
        match &t.state {
            FrostTileState::Clear => h.add(&[0]),
            FrostTileState::Mixed(v) => {
                h.add(&[1]);
                h.add(&(v.len() as u64).to_le_bytes());
                h.add(v);
            }
        }
    }
    Stamp(h.0)
}
fn checksum(header: &[u8], payload: &[u8]) -> u64 {
    let mut h = Digest::new();
    h.add(b"ForestStoryWire/frame-v1\0");
    h.add(header);
    h.add(payload);
    h.0[0]
}
pub fn is_story_frame(bytes: &[u8]) -> bool {
    bytes.starts_with(&STORY_WIRE_MAGIC)
}
pub(crate) fn is_compact_story_frame(bytes:&[u8])->bool{
    bytes.starts_with(&COMPACT_STORY_WIRE_MAGIC)
}

/// Before postcard allocates any Vec, walk exactly the StorySnapshot v1
/// primitive/sequence schema, canonical varints, tags and nested lengths.
/// No private story type is reimplemented or constructed here; if the existing
/// serde schema changes, this preflight rejects until explicitly versioned.
struct Preflight<'a> {
    bytes: &'a [u8],
    at: usize,
    villages: usize,
    milestones: usize,
}
impl<'a> Preflight<'a> {
    fn byte(&mut self) -> Result<u8, StoryWireError> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or(StoryWireError::Malformed("truncated story payload"))?;
        self.at += 1;
        Ok(b)
    }
    fn fixed(&mut self, n: usize) -> Result<(), StoryWireError> {
        let end = self.at.checked_add(n).ok_or(StoryWireError::Oversize)?;
        if end > self.bytes.len() {
            return Err(StoryWireError::Malformed("truncated story scalar"));
        }
        self.at = end;
        Ok(())
    }
    fn var(&mut self, max: u64) -> Result<u64, StoryWireError> {
        let mut out = 0u64;
        for i in 0..10 {
            let b = self.byte()?;
            let v = u64::from(b & 0x7f);
            if i == 9 && v > 1 {
                return Err(StoryWireError::Malformed("story varint overflow"));
            }
            out |= v << (i * 7);
            if b & 0x80 == 0 {
                if i > 0 && v == 0 {
                    return Err(StoryWireError::Malformed("noncanonical story varint"));
                }
                if out > max {
                    return Err(StoryWireError::Oversize);
                }
                return Ok(out);
            }
        }
        Err(StoryWireError::Malformed("story varint too long"))
    }
    fn u16(&mut self) -> Result<(), StoryWireError> {
        self.var(u16::MAX as u64).map(|_| ())
    }
    fn u32(&mut self) -> Result<(), StoryWireError> {
        self.var(u32::MAX as u64).map(|_| ())
    }
    fn u64(&mut self) -> Result<(), StoryWireError> {
        self.var(u64::MAX).map(|_| ())
    }
    fn count(&mut self, max: usize) -> Result<usize, StoryWireError> {
        Ok(self.var(max as u64)? as usize)
    }
    fn exact_count(&mut self, n: usize) -> Result<(), StoryWireError> {
        if self.count(n)? != n {
            return Err(StoryWireError::Malformed("story configured count mismatch"));
        }
        Ok(())
    }
    fn tag(&mut self, max: u64) -> Result<u64, StoryWireError> {
        self.var(max)
            .map_err(|_| StoryWireError::Malformed("invalid story enum tag"))
    }
    fn world(&mut self) -> Result<(), StoryWireError> {
        self.u64()?;
        self.u32()?;
        self.u64()
    }
    fn owner(&mut self) -> Result<(), StoryWireError> {
        if self.tag(1)? == 1 {
            self.u32()?;
        }
        Ok(())
    }
    fn region_delta(&mut self) -> Result<(), StoryWireError> {
        self.world()?;
        self.fixed(8)?;
        self.u64()?;
        for _ in 0..self.count(self.villages + 1)? {
            self.owner()?;
            self.fixed(8)?;
            self.u64()?;
        }
        Ok(())
    }
    fn regions(&mut self) -> Result<(), StoryWireError> {
        self.u16()?;
        self.world()?;
        self.u64()?;
        self.u64()?;
        if self.tag(1)? == 1 {
            self.region_delta()?;
        }
        let n = self.count(self.villages + 1)?;
        for _ in 0..n {
            self.owner()?;
            self.fixed(16)?;
            self.u64()?;
            self.u64()?;
        }
        Ok(())
    }
    fn progress_config(&mut self) -> Result<(), StoryWireError> {
        self.world()?;
        self.u64()?;
        self.exact_count(self.villages)?;
        for _ in 0..self.villages {
            self.u32()?;
            self.u64()?;
        }
        self.exact_count(self.milestones)?;
        for _ in 0..self.milestones {
            self.u16()?;
            self.u32()?;
            self.tag(4)?;
            self.u64()?;
        }
        self.u64()
    }
    fn receipt(&mut self) -> Result<(), StoryWireError> {
        self.world()?;
        self.u64()?;
        self.u64()?;
        for _ in 0..self.count(self.villages)? {
            self.u32()?;
            self.u64()?;
        }
        Ok(())
    }
    fn progression(&mut self) -> Result<(), StoryWireError> {
        self.u16()?;
        self.progress_config()?;
        self.u64()?;
        self.exact_count(self.villages)?;
        for _ in 0..self.villages {
            self.u32()?;
            self.u64()?;
        }
        if self.tag(1)? == 1 {
            self.receipt()?;
        }
        let max = self.villages.checked_mul(self.milestones).and_then(|v|v.checked_add(1)).ok_or(StoryWireError::Oversize)?;
        for _ in 0..self.count(max)? {
            if self.tag(1)? == 0 {
                self.u32()?;
                self.u16()?;
            }
            self.u64()?;
        }
        Ok(())
    }
    fn all(&mut self) -> Result<(), StoryWireError> {
        self.u16()?;
        self.regions()?;
        self.progression()?;
        if self.at != self.bytes.len() {
            return Err(StoryWireError::Malformed("trailing story bytes"));
        }
        Ok(())
    }
}
fn preflight(ctx: &StoryWireContext, payload: &[u8]) -> Result<(), StoryWireError> {
    if ctx.paged||payload.len()>MAX_STORY_WIRE_BYTES-HEADER_LEN{return Err(StoryWireError::Oversize);}
    preflight_rows(ctx,payload)
}
/// Max bytes derived from the exact frozen region/milestone recipe, not from
/// arbitrary frost fragmentation or a network-advertised allocation size.
fn paged_story_limit(ctx:&StoryWireContext)->Result<usize,StoryWireError>{
    let rows=ctx.villages.checked_add(1).ok_or(StoryWireError::Oversize)?;
    let rewards=ctx.villages.checked_mul(ctx.milestones).and_then(|x|x.checked_add(1)).ok_or(StoryWireError::Oversize)?;
    1024usize.checked_add(rows.checked_mul(256).ok_or(StoryWireError::Oversize)?)
        .and_then(|x|x.checked_add(ctx.milestones.checked_mul(128)?)).and_then(|x|x.checked_add(rewards.checked_mul(40)?)).ok_or(StoryWireError::Oversize)
}
fn preflight_paged(ctx:&StoryWireContext,payload:&[u8])->Result<(),StoryWireError>{
    if !ctx.paged||payload.len()>paged_story_limit(ctx)?{return Err(StoryWireError::Oversize);}preflight_rows(ctx,payload)
}
fn preflight_rows(ctx:&StoryWireContext,payload:&[u8])->Result<(),StoryWireError>{
    Preflight {
        bytes: payload,
        at: 0,
        villages: ctx.villages,
        milestones: ctx.milestones,
    }
    .all()
}

/// Independent read-only physical-region validation, using the existing E248
/// partition and accumulator against the real canonical E243 surface. Temporary
/// mask is consumed after the stamp and never retained/transmitted. Equivalent
/// proof to checkpoint: allow at most 1 mm² per bucket for reduction order.
fn verify_regions(
    ctx: &StoryWireContext,
    surface: &FrostSurface,
    snapshot: FrostSnapshot,
    story: &StorySnapshot,
) -> Result<(), StoryWireError> {
    if story.progression.config.world != ctx.partition.world() {
        return Err(StoryWireError::ForeignProfile);
    }
    let edge = u64::from(surface.tile_edge());
    let mut changed = 0u64;
    for tile in &snapshot.tiles {
        let n = match &tile.state {
            FrostTileState::Clear => edge * edge,
            FrostTileState::Mixed(v) => v.iter().filter(|&&b| b < FULL_FROST).count() as u64,
        };
        changed = changed.checked_add(n).ok_or(StoryWireError::Oversize)?;
    }
    let delta = ThawDelta {
        version: snapshot.version,
        radius_m: snapshot.radius_m,
        face_resolution: snapshot.face_resolution,
        newly_thawed_m2: surface.thawed_area_m2(),
        changed_cells: changed,
        changed_tiles: snapshot.tiles,
    };
    let regional = ctx
        .partition
        .partition_delta(surface, &delta, |_| Some(FULL_FROST))
        .map_err(|e| StoryWireError::InvalidStory(format!("physical story region: {e}")))?;
    let mut projection = RegionAccumulator::new(ctx.partition.clone());
    projection
        .apply(1, regional)
        .map_err(|e| StoryWireError::InvalidStory(format!("physical story accumulator: {e}")))?;
    let mut sum = 0u64;
    for village in &story.progression.villages {
        let actual = projection
            .region_credited(RegionOwner::Village(village.id))
            .ok_or(StoryWireError::ForeignSurface)?;
        if actual.0.abs_diff(village.thawed_area.0) > 1 {
            return Err(StoryWireError::ForeignSurface);
        }
        sum = sum
            .checked_add(village.thawed_area.0)
            .ok_or(StoryWireError::Oversize)?;
    }
    let outside = story
        .progression
        .planet_thawed
        .0
        .checked_sub(sum)
        .ok_or(StoryWireError::Malformed("story outside area underflow"))?;
    if projection
        .region_credited(RegionOwner::Outside)
        .map_or(0, |v| v.0)
        .abs_diff(outside)
        > 1
    {
        return Err(StoryWireError::ForeignSurface);
    }
    Ok(())
}
#[derive(Clone, Copy, Debug)]
struct Header {
    binding: SessionBinding,
    sequence: u64,
    stamp: Stamp,
    checksum: u64,
}
fn frame(
    binding: SessionBinding,
    sequence: u64,
    stamp: Stamp,
    payload: &[u8],
) -> Result<Vec<u8>, StoryWireError> {
    frame_selected(binding,sequence,stamp,payload,false)
}
fn frame_selected(binding:SessionBinding,sequence:u64,stamp:Stamp,payload:&[u8],compact:bool)
    ->Result<Vec<u8>,StoryWireError>{
    if payload.len() > MAX_STORY_WIRE_BYTES - HEADER_LEN {
        return Err(StoryWireError::Oversize);
    }
    let mut b = Vec::with_capacity(HEADER_LEN + payload.len());
    b.extend_from_slice(if compact{&COMPACT_STORY_WIRE_MAGIC}else{&STORY_WIRE_MAGIC});
    b.extend_from_slice(&STORY_WIRE_VERSION.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    for n in [
        binding.world.epoch,
        binding.world.profile,
        binding.peer,
        binding.session,
        sequence,
        stamp.0[0],
        stamp.0[1],
    ] {
        b.extend_from_slice(&n.to_le_bytes());
    }
    b.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    debug_assert_eq!(b.len(), CHECKSUM_OFFSET);
    let hash = checksum(&b, payload);
    b.extend_from_slice(&hash.to_le_bytes());
    b.extend_from_slice(payload);
    Ok(b)
}
fn parse_frame(bytes: &[u8]) -> Result<(Header, &[u8]), StoryWireError> {
    parse_frame_selected(bytes,false)
}
fn parse_frame_selected(bytes:&[u8],compact:bool)->Result<(Header,&[u8]),StoryWireError>{
    if bytes.len() > MAX_STORY_WIRE_BYTES {
        return Err(StoryWireError::Oversize);
    }
    let selected=if compact{is_compact_story_frame(bytes)}else{is_story_frame(bytes)};
    if bytes.len() < HEADER_LEN || !selected {
        return Err(StoryWireError::Malformed("story header"));
    }
    let u16_at = |i: usize| u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap());
    let u64_at = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
    if u16_at(8) != STORY_WIRE_VERSION || u16_at(10) != 0 {
        return Err(StoryWireError::Malformed("story version/reserved flags"));
    }
    let len = u32::from_le_bytes(bytes[68..72].try_into().unwrap()) as usize;
    if len != bytes.len() - HEADER_LEN {
        return Err(StoryWireError::Malformed("story payload length"));
    }
    let payload = &bytes[HEADER_LEN..];
    let hash = u64_at(CHECKSUM_OFFSET);
    if hash != checksum(&bytes[..CHECKSUM_OFFSET], payload) {
        return Err(StoryWireError::Malformed("story checksum"));
    }
    let binding = checked_binding(SessionBinding {
        world: WorldIdentity {
            epoch: u64_at(12),
            profile: u64_at(20),
        },
        peer: u64_at(28),
        session: u64_at(36),
    })?;
    Ok((
        Header {
            binding,
            sequence: u64_at(44),
            stamp: Stamp([u64_at(52), u64_at(60)]),
            checksum: hash,
        },
        payload,
    ))
}
/// Host-only serialization from one exact already-confirmed authority tick.
/// paid_m2 is actual canonical paid area (not an independent wallet in wire).
/// Send/coalesce with matching FrostHost frontier, never a speculative guest
/// request. Do not call this full snapshot proof per presentation frame.
pub fn encode_host_story(
    ctx: &StoryWireContext,
    story: &GlobalStoryAdapter,
    surface: &FrostSurface,
    paid_m2: f64,
    source_sequence: u64,
) -> Result<Vec<u8>, StoryWireError> {
    if story.world() != ctx.partition.world() {
        return Err(StoryWireError::ForeignProfile);
    }
    if story.last_source_sequence() != source_sequence {
        return Err(StoryWireError::WrongSourceSequence);
    }
    let snapshot = ctx.snapshot_surface(surface)?;
    let stamp = surface_stamp(&snapshot);
    let story = story
        .checkpoint(surface, paid_m2)
        .map_err(|e| StoryWireError::InvalidStory(format!("{e}")))?;
    verify_regions(ctx, surface, snapshot, &story)?;
    let payload = postcard::to_stdvec(&story)
        .map_err(|_| StoryWireError::Malformed("host story postcard encoding"))?;
    preflight(ctx, &payload)?;
    frame(ctx.binding, source_sequence, stamp, &payload)
}
/// Separate optional Compact rendition of the very same authenticated host
/// StorySnapshot. Exact actual physical scalar bucket proof, no payout,
/// no transport/routing change, no global leaf snapshot or cloned mask.
pub(crate) fn encode_compact_host_story(
    ctx:&StoryWireContext,story:&GlobalStoryAdapter,surface:&FrostSurface,
    paid_m2:f64,source_sequence:u64,
)->Result<Vec<u8>,StoryWireError>{
    if !ctx.compact||story.world()!=ctx.partition.world(){return Err(StoryWireError::ForeignProfile);}
    if story.last_source_sequence()!=source_sequence{return Err(StoryWireError::WrongSourceSequence);}
    let stamp=ctx.compact_stamp(surface)?;
    let saved=story.checkpoint(surface,paid_m2).map_err(|e|StoryWireError::InvalidStory(format!("{e}")))?;
    let physical=ctx.partition.project_compact_regions(surface)
        .map_err(|e|StoryWireError::InvalidStory(format!("compact physical story region: {e}")))?;
    saved.regions.validate_compact_projection(&physical)
        .map_err(|e|StoryWireError::InvalidStory(format!("compact physical story bucket: {e}")))?;
    let payload=postcard::to_stdvec(&saved).map_err(|_|StoryWireError::Malformed("host story postcard encoding"))?;
    preflight(ctx,&payload)?;
    frame_selected(ctx.binding,source_sequence,stamp,&payload,true)
}
fn decode_confirmed(
    ctx: &StoryWireContext,
    layout: &ForestLayout,
    surface: &FrostSurface,
    actual_sequence: u64,
    bytes: &[u8],
) -> Result<(Header, GlobalStoryView), StoryWireError> {
    let (header, payload) = parse_frame(bytes)?;
    if header.binding != ctx.binding {
        return Err(StoryWireError::InvalidBinding);
    }
    if header.sequence != actual_sequence {
        return Err(StoryWireError::WrongSourceSequence);
    }
    preflight(ctx, payload)?;
    if layout_stamp(layout) != ctx.layout_stamp {
        return Err(StoryWireError::ForeignProfile);
    }
    let actual = ctx.snapshot_surface(surface)?;
    if surface_stamp(&actual) != header.stamp {
        return Err(StoryWireError::ForeignSurface);
    }
    let story: StorySnapshot = postcard::from_bytes(payload)
        .map_err(|_| StoryWireError::Malformed("story postcard decoding"))?;
    verify_regions(ctx, surface, actual, &story)?;
    let view = GlobalStoryView::from_host_snapshot(layout, surface, &ctx.settings, story)
        .map_err(|e| StoryWireError::InvalidStory(format!("{e}")))?;
    if view.last_source_sequence() != header.sequence || view.world() != ctx.partition.world() {
        return Err(StoryWireError::WrongSourceSequence);
    }
    Ok((header, view))
}
fn decode_compact_confirmed(
    ctx:&StoryWireContext,layout:&ForestLayout,surface:&FrostSurface,actual_sequence:u64,bytes:&[u8],
)->Result<(Header,GlobalStoryView),StoryWireError>{
    if !ctx.compact{return Err(StoryWireError::ForeignProfile);}
    let (header,payload)=parse_frame_selected(bytes,true)?;
    if header.binding!=ctx.binding{return Err(StoryWireError::InvalidBinding);}
    if header.sequence!=actual_sequence{return Err(StoryWireError::WrongSourceSequence);}
    preflight(ctx,payload)?;
    ctx.check_layout(layout)?;
    if ctx.compact_stamp(surface)?!=header.stamp{return Err(StoryWireError::ForeignSurface);}
    let story:StorySnapshot=postcard::from_bytes(payload)
        .map_err(|_|StoryWireError::Malformed("compact story postcard decoding"))?;
    let view=GlobalStoryView::from_compact_host_snapshot(ctx.partition.clone(),surface,&ctx.settings,story)
        .map_err(|e|StoryWireError::InvalidStory(format!("{e}")))?;
    if view.last_source_sequence()!=header.sequence||view.world()!=ctx.partition.world(){
        return Err(StoryWireError::WrongSourceSequence);
    }
    Ok((header,view))
}
/// Capture actual source StorySnapshot in the SAME frame as the pinned Frost
/// cut. Story size scales only with immutable region/milestone count; no
/// stricter full-mask scan cap. Do not recapture when the live Host advances.
pub struct PreparedPagedStory{ground:PagedTransfer,payload:Vec<u8>}
impl PreparedPagedStory{
    pub fn capture(ctx:&StoryWireContext,story:&GlobalStoryAdapter,ground:&PagedReplicaSender)->Result<Self,StoryWireError>{
        let t=ground.transfer();
        if !ctx.paged||t.binding!=ctx.binding||story.world()!=ctx.partition.world(){return Err(StoryWireError::ForeignProfile);}
        if story.last_source_sequence()!=t.source_sequence||ground.cut().radius_m().to_bits()!=ctx.radius_bits||ground.cut().face_resolution()!=ctx.face_resolution{return Err(StoryWireError::WrongSourceSequence);}
        let saved=story.checkpoint(ground.cut(),ground.meta().area.value()).map_err(|e|StoryWireError::InvalidStory(e.to_string()))?;
        let payload=postcard::to_stdvec(&saved).map_err(|_|StoryWireError::Malformed("paged story encoding"))?;
        preflight_paged(ctx,&payload)?;Ok(Self{ground:t,payload})
    }
    /// Starts only after exact Frost seal ACK. The recipient validates the
    /// same ground identity/chain before installing any StoryView.
    pub fn start(self,ground:&PagedReplicaSender,transfer_id:u64)->Result<PagedStorySender,StoryWireError>{
        if ground.transfer()!=self.ground{return Err(StoryWireError::ForeignProfile);}
        let seal=ground.seal().ok_or(StoryWireError::WrongSourceSequence)?;
        let t=PagedTransfer::new(self.ground.binding,transfer_id,self.ground.base_sequence,self.ground.source_sequence,PagedLane::Story).map_err(page_error)?;
        Ok(PagedStorySender{pages:PageSender::new(t),ground:seal,payload:self.payload,offset:0})
    }
}
fn page_error(e:impl ToString)->StoryWireError{StoryWireError::InvalidStory(e.to_string())}
fn page_words(out:&mut Vec<u8>,words:impl IntoIterator<Item=u64>){for w in words{out.extend(w.to_le_bytes());}}
fn page_word(b:&[u8],at:usize)->u64{u64::from_le_bytes(b[at..at+8].try_into().expect("validated story page words"))}
const STORY_PAGE_BODY:usize=PAGED_FRAME_MAX-112;
pub struct PagedStorySender{pages:PageSender,ground:PagedFrostSeal,payload:Vec<u8>,offset:usize}
impl PagedStorySender{
    pub fn frame(&mut self)->Result<Option<&[u8]>,StoryWireError>{
        if self.pages.frame().is_none()&&!self.pages.sealed(){
            if self.pages.next_index()==0{let mut b=Vec::new();let d=self.ground.digest().words();page_words(&mut b,[self.ground.transfer().transfer_id,d[0],d[1],self.payload.len()as u64]);self.pages.offer(PagedKind::Manifest,&b).map_err(page_error)?;}
            else if self.offset==self.payload.len(){let mut b=Vec::new();let d=self.pages.chain().words();page_words(&mut b,[self.payload.len()as u64,d[0],d[1]]);self.pages.offer(PagedKind::Seal,&b).map_err(page_error)?;}
            else{let end=self.offset.saturating_add(STORY_PAGE_BODY).min(self.payload.len());self.pages.offer(PagedKind::Data,&self.payload[self.offset..end]).map_err(page_error)?;self.offset=end;}
        }Ok(self.pages.frame())
    }
    pub fn acknowledge(&mut self,ack:&[u8])->Result<bool,StoryWireError>{self.pages.acknowledge(ack).map_err(page_error)}
    pub fn done(&self)->bool{self.pages.sealed()}
}
pub struct PagedStoryCompleted{binding:SessionBinding,sequence:u64,content_stamp:Stamp,view:GlobalStoryView}
impl PagedStoryCompleted{pub fn sequence(&self)->u64{self.sequence}pub fn view(&self)->&GlobalStoryView{&self.view}}
pub struct PagedStoryReceiver{pages:PageReceiver,ground:PagedFrostSeal,expected:Option<usize>,limit:usize,payload:Vec<u8>,complete:Option<PagedStoryCompleted>,failed:bool}
impl PagedStoryReceiver{
    pub fn new(ctx:&StoryWireContext,ground:&PagedReplicaCompleted,transfer_id:u64)->Result<Self,StoryWireError>{
        let seal=*ground.seal();let t=seal.transfer();
        if !ctx.paged||t.binding!=ctx.binding||seal.radius_bits()!=ctx.radius_bits||seal.resolution()!=ctx.face_resolution{return Err(StoryWireError::ForeignProfile);}
        let story=PagedTransfer::new(t.binding,transfer_id,t.base_sequence,t.source_sequence,PagedLane::Story).map_err(page_error)?;
        Ok(Self{pages:PageReceiver::new(story),ground:seal,expected:None,limit:paged_story_limit(ctx)?,payload:Vec::new(),complete:None,failed:false})
    }
    pub fn accept(&mut self,ctx:&StoryWireContext,layout:&ForestLayout,ground:&PagedReplicaCompleted,bytes:&[u8])->Result<Vec<u8>,StoryWireError>{
        if self.failed||!ctx.paged||ctx.binding!=self.pages.transfer().binding||ground.seal()!=&self.ground{return Err(StoryWireError::ForeignProfile);}
        let frame=PagedFrame::parse(bytes).map_err(page_error)?;
        if !self.pages.inspect(&frame).map_err(page_error)?{return self.pages.commit(&frame).map_err(page_error);}
        let result=self.accept_inner(ctx,layout,ground,&frame);if result.is_err(){self.failed=true;self.payload.clear();self.complete=None;}result
    }
    fn accept_inner(&mut self,ctx:&StoryWireContext,layout:&ForestLayout,ground:&PagedReplicaCompleted,f:&PagedFrame<'_>)->Result<Vec<u8>,StoryWireError>{
        match f.kind{
            PagedKind::Manifest=>{
                let d=self.ground.digest().words();if f.body.len()!=32||page_word(f.body,0)!=self.ground.transfer().transfer_id||[page_word(f.body,8),page_word(f.body,16)]!=d{return Err(StoryWireError::ForeignSurface);}
                let n=usize::try_from(page_word(f.body,24)).map_err(|_|StoryWireError::Oversize)?;if n==0||n>self.limit{return Err(StoryWireError::Oversize);}self.expected=Some(n);
            }
            PagedKind::Data=>{let n=self.expected.ok_or(StoryWireError::Malformed("story page before manifest"))?;
                if f.body.is_empty()||self.payload.len().checked_add(f.body.len()).is_none_or(|v|v>n){return Err(StoryWireError::Oversize);}self.payload.extend_from_slice(f.body);}
            PagedKind::Seal=>{
                if f.body.len()!=24||self.expected!=Some(self.payload.len())||page_word(f.body,0)!=self.payload.len()as u64
                    ||[page_word(f.body,8),page_word(f.body,16)]!=f.previous.words(){return Err(StoryWireError::Malformed("incomplete story seal"));}
                ctx.check_layout(layout)?;preflight_paged(ctx,&self.payload)?;
                let snapshot:StorySnapshot=postcard::from_bytes(&self.payload).map_err(|_|StoryWireError::Malformed("paged story decoding"))?;
                // One full verified cut projection, borrowed canonical rows,
                // never a scalar clone, synthetic payments or fixed tile cap.
                let view=GlobalStoryView::from_compact_host_snapshot(ctx.partition.clone(),ground.surface(),&ctx.settings,snapshot).map_err(page_error)?;
                if view.last_source_sequence()!=f.transfer.source_sequence||view.world()!=ctx.partition.world(){return Err(StoryWireError::WrongSourceSequence);}
                let mut h=Digest::new();h.add(b"ForestStoryWire/paged-source-snapshot-v1\0");h.add(&self.payload);
                self.complete=Some(PagedStoryCompleted{binding:ctx.binding,sequence:f.transfer.source_sequence,content_stamp:Stamp(h.0),view});self.payload.clear();
            }
            PagedKind::Ack=>return Err(StoryWireError::InvalidBinding),
        }self.pages.commit(f).map_err(page_error)
    }
    pub fn take_completed(&mut self)->Option<PagedStoryCompleted>{self.complete.take()}
}
struct Confirmed {
    sequence: u64,
    view: GlobalStoryView,
}
/// Guest-only presentation cache tied to actual accepted replica sequence and
/// authenticated binding. Never returns stale map data across a delta/rejoin;
/// absent or rejected story remains absent. No host methods or payout API.
#[derive(Resource)]
pub struct GuestStoryInbox {
    binding: SessionBinding,
    compact:bool,
    paged:bool,
    paged_stamp:Option<(u64,Stamp)>,
    highwater: Option<u64>,
    accepted_checksum: Option<(u64, u64)>,
    confirmed: Option<Confirmed>,
}
impl GuestStoryInbox {
    pub fn new(binding: SessionBinding) -> Result<Self, StoryWireError> {
        Self::new_selected(binding,false,false)
    }
    pub(crate) fn new_compact(binding:SessionBinding)->Result<Self,StoryWireError>{
        Self::new_selected(binding,true,false)
    }
    pub(crate) fn new_paged(binding:SessionBinding)->Result<Self,StoryWireError>{Self::new_selected(binding,true,true)}
    fn new_selected(binding:SessionBinding,compact:bool,paged:bool)->Result<Self,StoryWireError>{
        Ok(Self {
            binding: checked_binding(binding)?,
            compact,paged,paged_stamp:None,
            highwater: None,
            accepted_checksum: None,
            confirmed: None,
        })
    }
    pub(super) fn binding(&self)->SessionBinding{self.binding}
    /// Only the actual native FrostGuest bridge calls this while its exact
    /// authenticated replica frontier is unchanged. Check duplicate bytes
    /// before any redundant full sparse-surface clone. Public accept retains
    /// its independent strict physical validation for arbitrary fixtures.
    pub(super) fn check_live_duplicate(&mut self,binding:SessionBinding,sequence:u64,bytes:&[u8])->Result<(),StoryWireError>{
        self.check_live_duplicate_selected(binding,sequence,bytes,false)
    }
    pub(crate) fn check_compact_live_duplicate(&mut self,binding:SessionBinding,sequence:u64,bytes:&[u8])
        ->Result<(),StoryWireError>{
        self.check_live_duplicate_selected(binding,sequence,bytes,true)
    }
    fn check_live_duplicate_selected(&mut self,binding:SessionBinding,sequence:u64,bytes:&[u8],compact:bool)->Result<(),StoryWireError>{
        let result=(||{
            if self.compact!=compact||self.paged{return Err(StoryWireError::ForeignProfile);}
            let (header,_)=parse_frame_selected(bytes,compact)?;
            if binding!=self.binding||header.binding!=binding{return Err(StoryWireError::InvalidBinding);}
            if header.sequence!=sequence||self.view(binding,sequence).is_none(){return Err(StoryWireError::WrongSourceSequence);}
            if self.accepted_checksum!=Some((sequence,header.checksum)){return Err(StoryWireError::Conflict);}Ok(())})();
        if result.is_err(){self.invalidate();}result
    }
    pub fn reset_binding(&mut self, binding: SessionBinding) -> Result<(), StoryWireError> {
        self.confirmed = None;
        let b = checked_binding(binding)?;
        if b.world != self.binding.world {
            self.highwater = None;
        }
        if b != self.binding {
            self.accepted_checksum = None;self.paged_stamp=None;
        }
        self.binding = b;
        Ok(())
    }
    /// Call immediately when the real FrostGuest publishes a new frontier or
    /// loses trusted state. Keep high-water while disconnected in same world.
    pub fn invalidate(&mut self) {
        self.confirmed = None;
    }
    pub fn observe_frontier(
        &mut self,
        binding: SessionBinding,
        actual_sequence: u64,
    ) -> Result<(), StoryWireError> {
        if binding != self.binding {
            self.confirmed = None;
            return Err(StoryWireError::InvalidBinding);
        }
        if self.highwater.is_some_and(|s| actual_sequence < s) {
            self.confirmed = None;
            return Err(StoryWireError::StaleFrontier);
        }
        if self
            .confirmed
            .as_ref()
            .is_some_and(|s| s.sequence != actual_sequence)
        {
            self.confirmed = None;
        }
        if self
            .accepted_checksum
            .is_some_and(|(s, _)| s != actual_sequence)
        {
            self.accepted_checksum = None;
        }
        if self.paged_stamp.is_some_and(|(s,_)|s!=actual_sequence){self.paged_stamp=None;}
        self.highwater = Some(actual_sequence);
        Ok(())
    }
    /// Only call from the trusted host connection after the matching accepted
    /// FrostGuest sequence, not from arbitrary WebSocket/client data. Invalid
    /// packets clear old view (fail closed), retain trusted rollback frontier.
    pub fn accept(
        &mut self,
        ctx: &StoryWireContext,
        layout: &ForestLayout,
        actual_sequence: u64,
        surface: &FrostSurface,
        bytes: &[u8],
    ) -> Result<&GlobalStoryView, StoryWireError> {
        self.accept_selected(ctx,layout,actual_sequence,surface,bytes,false)
    }
    /// Future explicit Compact replica caller; same exact binding and
    /// accepted source frontier, never a fallback into the historical V7.
    pub(crate) fn accept_compact(
        &mut self,ctx:&StoryWireContext,layout:&ForestLayout,actual_sequence:u64,
        surface:&FrostSurface,bytes:&[u8],
    )->Result<&GlobalStoryView,StoryWireError>{
        self.accept_selected(ctx,layout,actual_sequence,surface,bytes,true)
    }
    /// Installs only the opaque complete story from a verified same-source
    /// paged ground + story seal. No view is exposed before this gate.
    pub(crate) fn install_paged(&mut self,completed:PagedStoryCompleted,actual_sequence:u64)->Result<&GlobalStoryView,StoryWireError>{
        self.confirmed=None;
        if !self.paged||completed.binding!=self.binding||completed.sequence!=actual_sequence{return Err(StoryWireError::ForeignProfile);}
        self.observe_frontier(completed.binding,actual_sequence)?;
        if self.paged_stamp.is_some_and(|(s,h)|s==actual_sequence&&h!=completed.content_stamp){return Err(StoryWireError::Conflict);}
        self.paged_stamp=Some((actual_sequence,completed.content_stamp));self.confirmed=Some(Confirmed{sequence:actual_sequence,view:completed.view});
        Ok(&self.confirmed.as_ref().expect("installed complete story").view)
    }
    /// One actual authenticated, physically accepted contiguous guest delta
    /// after a sealed cut. Caller supplies real pre-merge witness for just
    /// its changed tiles. Do not call observe_frontier first: this advances
    /// the exact currently confirmed projection, no global rescan or payout.
    pub(crate) fn advance_paged(&mut self,binding:SessionBinding,actual_sequence:u64,after:&FrostSurface,
        delta:&crate::replica::ReplicaDelta,before:&crate::thaw::BeforeTiles)->Result<(),StoryWireError>{
        let result=(||{
            if !self.paged||binding!=self.binding||delta.world!=binding.world||delta.sequence!=actual_sequence{return Err(StoryWireError::ForeignProfile);}
            let current=self.confirmed.as_mut().ok_or(StoryWireError::WrongSourceSequence)?;
            if current.sequence.checked_add(1)!=Some(actual_sequence)||self.highwater!=Some(current.sequence){return Err(StoryWireError::WrongSourceSequence);}
            current.view.advance_paged_confirmed(actual_sequence,after,&delta.frost,before).map_err(page_error)?;
            current.sequence=actual_sequence;self.highwater=Some(actual_sequence);self.paged_stamp=None;Ok(())
        })();if result.is_err(){self.invalidate();}result
    }
    fn accept_selected(
        &mut self,ctx:&StoryWireContext,layout:&ForestLayout,actual_sequence:u64,
        surface:&FrostSurface,bytes:&[u8],compact:bool,
    )->Result<&GlobalStoryView,StoryWireError>{
        self.observe_frontier(ctx.binding, actual_sequence)?;
        self.confirmed = None;
        if self.compact!=compact||ctx.compact!=compact||self.paged||ctx.paged{return Err(StoryWireError::ForeignProfile);}
        let (header,view)=if compact{decode_compact_confirmed(ctx,layout,surface,actual_sequence,bytes)?}
            else{decode_confirmed(ctx,layout,surface,actual_sequence,bytes)?};
        if self
            .accepted_checksum
            .is_some_and(|(s, h)| s == header.sequence && h != header.checksum)
        {
            return Err(StoryWireError::Conflict);
        }
        self.accepted_checksum = Some((header.sequence, header.checksum));
        self.confirmed = Some(Confirmed {
            sequence: header.sequence,
            view,
        });
        Ok(&self.confirmed.as_ref().expect("inserted").view)
    }
    /// Caller supplies actual current authenticated binding and FrostGuest
    /// sequence each frame. Missing/mismatching data must keep map unavailable.
    pub fn view(&self, binding: SessionBinding, actual_sequence: u64) -> Option<&GlobalStoryView> {
        if binding != self.binding || self.highwater != Some(actual_sequence) {
            return None;
        }
        self.confirmed
            .as_ref()
            .filter(|c| c.sequence == actual_sequence)
            .map(|c| &c.view)
    }
}

#[cfg(test)]
#[path = "global_map_adapter.rs"]
mod wire_test_map;
#[cfg(test)]
mod wire_tests {
    use super::*;
    use super::wire_test_map::{GlobalMapAdapter,MapPlayerPose};
    use crate::{
        global_heat::first_ground_contact,
        layout::{ForestLayout, ForestLayoutSettings},
        progression::{VillageMilestone, VillageStatus},
        replica::{AuthorizedThaw, CommandId, FrostGuest, FrostHost, HostResult},
        terrain::ForestTerrain,
    };
    use bevy::math::DVec3;
    use std::{path::PathBuf, sync::Arc};
    #[test]
    fn selected_story_layout_marker_is_complete_and_legacy_is_exact_noop(){
        use crate::terrain::SelectedPlanetRecipe;
        let recipe=SelectedPlanetRecipe{size_id:1,version:1,face_resolution:262_144,
            graph_face_side:56,village_count:24,additional_links:5,vegetation_subdivisions:8,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let mut legacy=Digest::new();legacy.add(b"frozen identical geometry");
        let historical=legacy.0;
        add_selected_layout_marker(&mut legacy,None);
        assert_eq!(legacy.0,historical);
        let stamp=|r|{
            let mut h=Digest::new();h.add(b"frozen identical geometry");
            add_selected_layout_marker(&mut h,Some(r));
            Stamp(h.0)
        };
        let selected=stamp(recipe);
        assert_ne!(selected,Stamp(historical));
        for changed in [SelectedPlanetRecipe{size_id:0,..recipe},SelectedPlanetRecipe{version:2,..recipe},
            SelectedPlanetRecipe{face_resolution:131_072,..recipe},SelectedPlanetRecipe{biome_version:recipe.biome_version+1,..recipe},
            SelectedPlanetRecipe{graph_face_side:57,..recipe},SelectedPlanetRecipe{village_count:23,..recipe},
            SelectedPlanetRecipe{additional_links:4,..recipe},SelectedPlanetRecipe{vegetation_subdivisions:9,..recipe}]{
            assert_ne!(stamp(changed),selected);
        }
        assert_eq!(stamp(recipe),selected);
    }
    fn settings() -> StorySettings {
        StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        }
    }
    fn actual_paid(
        terrain: &ForestTerrain,
        host: &mut FrostHost,
        eco: &mut ForestEconomy,
        story: &mut GlobalStoryAdapter,
        binding: SessionBinding,
        command_seq: u64,
        direction: DVec3,
    ) -> Arc<crate::replica::ReplicaDelta> {
        let origin = terrain.ground_position(direction).unwrap() + direction * 0.35;
        let contact = first_ground_contact(
            terrain,
            host.surface(),
            0.15,
            origin,
            -direction,
            f64::from(eco.selected().reach_m),
            None,
        )
        .expect("actual reachable ground");
        let pulse = eco.tick_heat(1., true, true)[0];
        let (result, before) = host
            .apply_with_before(AuthorizedThaw {
                world: binding.world,
                id: CommandId {
                    peer: binding.peer,
                    session: binding.session,
                    sequence: command_seq,
                },
                center: contact.direction,
                radius_m: f64::from(pulse.radius_m),
                budget_m2: pulse.budget_m2,
            })
            .unwrap();
        let HostResult::Accepted { delta, receipt } = result else {
            panic!("expected actual new host receipt")
        };
        let paid = receipt
            .expect("positive actual paid receipt")
            .into_area_m2();
        assert!(paid > 0.0099);
        eco.record_area(paid);
        assert_eq!(eco.area().to_bits(), host.area_m2().to_bits());
        story
            .accept_host_delta_with_frontier(
                delta.sequence,
                host.surface(),
                &delta.frost,
                &before.unwrap(),
                eco.area(),
            )
            .unwrap();
        delta
    }
    #[test]
    fn compact_selected_story_uses_actual_receipt_and_distinct_wire(){
        use crate::thaw::{CompactFrostSnapshot,CompactFrostLimits,ClearRun};
        let assets=PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
        let mut eco=ForestEconomy::load(&assets,false).unwrap();
        eco.enable_compact_paid_area().unwrap();
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let mut settings=settings();
        settings.planet_completion_reward=0;
        for m in &mut settings.village_milestones{m.reward=0;}
        let profile=global_save_profile(&terrain,&layout,0.15).unwrap();
        let base=global_checkpoint_network_profile(&profile,&eco,&settings).unwrap();
        let world=WorldIdentity{epoch:78,profile:crate::global_checkpoint::compact_checkpoint_profile(base).unwrap()};
        let binding=SessionBinding::new(world,1,1).unwrap();
        let ctx=StoryWireContext::new_compact_checked(binding,&profile,&terrain,&layout,&settings,world.profile).unwrap();
        let initial=FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap();
        let mut story=GlobalStoryAdapter::new(&layout,&initial,&settings).unwrap();
        let mut host=FrostHost::new_compact(world,initial).unwrap();
        host.authorize_session(binding.peer,binding.session).unwrap();
        let mut replica=FrostGuest::join_compact(host.compact_metadata().unwrap(),
            FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap(),world).unwrap();
        let mut inbox=GuestStoryInbox::new_compact(binding).unwrap();
        let first=encode_compact_host_story(&ctx,&story,host.surface(),eco.area(),0).unwrap();
        assert!(is_compact_story_frame(&first)&&!is_story_frame(&first));
        assert!(parse_frame(&first).is_err());
        assert!(encode_host_story(&ctx,&story,host.surface(),eco.area(),0).is_err());
        assert!(inbox.accept_compact(&ctx,&layout,replica.sequence(),replica.surface(),&first).is_ok());

        let origin=terrain.ground_position(home.direction).unwrap()+home.direction*0.35;
        let contact=first_ground_contact(&terrain,host.surface(),0.15,origin,-home.direction,
            f64::from(eco.selected().reach_m),None).expect("actual reachable ground");
        let pulse=eco.tick_heat(1.,true,true)[0];
        let (actual,before)=host.apply_with_before(AuthorizedThaw{world,
            id:CommandId{peer:binding.peer,session:binding.session,sequence:1},center:contact.direction,
            radius_m:f64::from(pulse.radius_m),budget_m2:pulse.budget_m2}).unwrap();
        let HostResult::Accepted{delta,receipt:Some(receipt)}=actual else{panic!("actual compact positive receipt");};
        let (old,new)=receipt.compact_frontier().unwrap();
        eco.record_compact_confirmed_receipt(receipt.into_area_m2(),old.bits(),new.bits()).unwrap();
        story.accept_host_delta_with_frontier(delta.sequence,host.surface(),&delta.frost,&before.unwrap(),eco.area()).unwrap();
        replica.apply(&delta).unwrap();
        inbox.observe_frontier(binding,replica.sequence()).unwrap();
        assert!(inbox.view(binding,replica.sequence()).is_none());
        let wire=encode_compact_host_story(&ctx,&story,host.surface(),eco.area(),host.sequence()).unwrap();
        assert!(inbox.accept_compact(&ctx,&layout,replica.sequence(),replica.surface(),&wire).is_ok());
        assert_eq!(inbox.view(binding,replica.sequence()).unwrap().hud(home.direction),story.hud(home.direction));
        assert!(inbox.check_compact_live_duplicate(binding,replica.sequence(),&wire).is_ok());
        // Unaccepted surface/sequence cannot return a stale story view.
        assert!(inbox.accept_compact(&ctx,&layout,replica.sequence(),replica.surface(),&first).is_err());
        assert!(inbox.view(binding,replica.sequence()).is_none());

        // Entire real fine globe represented by six runs. No old million
        // logical tile cap or leaf allocation participates in the stamp.
        let side=FINE_FACE_RESOLUTION/16;
        let full=FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
            version:COMPACT_FROST_SNAPSHOT_VERSION,radius_m:2000.,face_resolution:FINE_FACE_RESOLUTION,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:u64::from(side)*u64::from(side)}).to_vec(),
            mixed_tiles:Vec::new(),
        },CompactFrostLimits{clear_runs:6,mixed_tiles:0,mixed_bytes:0}).unwrap();
        assert_eq!(full.compact_storage().unwrap().clear_runs,6);
        assert!(full.stored_tiles()>MAX_SURFACE_TILES);
        assert!(ctx.compact_stamp(&full).is_ok());
        assert_ne!(ctx.compact_stamp(&full).unwrap(),ctx.compact_stamp(host.surface()).unwrap());
        let physical=ctx.partition.project_compact_regions(&full).unwrap();
        assert_eq!(physical.changed_cells(),6*u64::from(FINE_FACE_RESOLUTION)*u64::from(FINE_FACE_RESOLUTION));
        assert_eq!(physical.credited_units(),ctx.partition.planet_total_units());
        assert!(ctx.snapshot_surface(&full).is_err());
    }
    #[test]
    fn selected_paged_story_seal_and_incremental_guest_receipt_match_actual_host(){
        use crate::terrain::{SelectedPlanetRecipe,ForestTerrainSettings};
        use super::super::global_paged_replica::{PagedReplicaSender,PagedReplicaReceiver};
        let assets=PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());let mut eco=ForestEconomy::load(&assets,false).unwrap();eco.enable_compact_paid_area().unwrap();
        let mut ls=ForestLayoutSettings::default();ls.graph_face_side=28;ls.village_count=6;ls.additional_links=2;
        let recipe=SelectedPlanetRecipe{size_id:0,version:1,face_resolution:131_072,graph_face_side:ls.graph_face_side,village_count:ls.village_count,
            additional_links:ls.additional_links,vegetation_subdivisions:ls.vegetation_subdivisions,biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let terrain=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();let layout=ForestLayout::new(&terrain,ls).unwrap();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();let mut settings=settings();settings.planet_completion_reward=0;for m in &mut settings.village_milestones{m.reward=0;}
        let profile=global_save_profile(&terrain,&layout,0.15).unwrap();let world=WorldIdentity{epoch:79,profile:0x504147454453544f};let binding=SessionBinding::new(world,1,1).unwrap();
        let ctx=StoryWireContext::new_paged_checked(binding,&profile,&terrain,&layout,&settings,world.profile).unwrap();let initial=profile.new_frost(true).unwrap();
        let mut story=GlobalStoryAdapter::new(&layout,&initial,&settings).unwrap();let mut host=FrostHost::new_compact(world,initial).unwrap();host.authorize_session(1,1).unwrap();
        let mut ground=PagedReplicaSender::new(binding,1,0,&host).unwrap();let prepared=PreparedPagedStory::capture(&ctx,&story,&ground).unwrap();
        let mut rx=PagedReplicaReceiver::new(binding,1,0,1000.,131_072).unwrap();while let Some(frame)=ground.frame().unwrap(){let bytes=frame.to_vec();let ack=rx.accept(&bytes).unwrap();ground.acknowledge(&ack).unwrap();}
        let complete=rx.take_completed().unwrap();let mut send=prepared.start(&ground,2).unwrap();let mut recv=PagedStoryReceiver::new(&ctx,&complete,2).unwrap();
        while let Some(frame)=send.frame().unwrap(){let bytes=frame.to_vec();let ack=recv.accept(&ctx,&layout,&complete,&bytes).unwrap();send.acknowledge(&ack).unwrap();}
        let mut inbox=GuestStoryInbox::new_paged(binding).unwrap();inbox.install_paged(recv.take_completed().unwrap(),0).unwrap();
        let(meta,surface,_)=complete.into_parts();let mut guest=FrostGuest::join_compact(meta,surface,world).unwrap();
        let origin=terrain.ground_position(home.direction).unwrap()+home.direction*0.35;
        let contact=first_ground_contact(&terrain,host.surface(),0.15,origin,-home.direction,f64::from(eco.selected().reach_m),None).unwrap();
        let pulse=eco.tick_heat(1.,true,true)[0];let (actual,before)=host.apply_with_before(AuthorizedThaw{world,id:CommandId{peer:1,session:1,sequence:1},center:contact.direction,radius_m:f64::from(pulse.radius_m),budget_m2:pulse.budget_m2}).unwrap();
        let HostResult::Accepted{delta,receipt:Some(receipt)}=actual else{panic!("actual selected positive receipt");};let (old,new)=receipt.compact_frontier().unwrap();eco.record_compact_confirmed_receipt(receipt.into_area_m2(),old.bits(),new.bits()).unwrap();
        story.accept_host_delta_with_frontier(delta.sequence,host.surface(),&delta.frost,&before.unwrap(),eco.area()).unwrap();
        let(applied,prior)=guest.apply_with_before(&delta).unwrap();assert_eq!(applied,crate::replica::GuestResult::Applied);
        inbox.advance_paged(binding,guest.sequence(),guest.surface(),&delta,&prior.unwrap()).unwrap();
        assert_eq!(inbox.view(binding,guest.sequence()).unwrap().hud(home.direction),story.hud(home.direction));
        assert!(guest.apply_with_before(&delta).unwrap().1.is_none());
    }
    #[test]
    fn actual_host_wire_guest_map_replay_fault_and_rejoin() {
        let assets = PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
        let mut eco = ForestEconomy::load(&assets, false).unwrap();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let settings = settings();
        let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
        let world = WorldIdentity {
            epoch: 77,
            profile: global_checkpoint_network_profile(&profile, &eco, &settings).unwrap(),
        };
        let binding = SessionBinding::new(world, 1, 1).unwrap();
        let ctx =
            StoryWireContext::new(binding, &profile, &terrain, &layout, &settings, &eco).unwrap();
        let initial = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut story = GlobalStoryAdapter::new(&layout, &initial, &settings).unwrap();
        let mut host = FrostHost::new(world, initial).unwrap();
        host.authorize_session(binding.peer, binding.session)
            .unwrap();
        let mut replica = FrostGuest::join(host.snapshot()).unwrap();
        let mut inbox = GuestStoryInbox::new(binding).unwrap();
        // Sequence zero is a genuine pristine snapshot, not an invented guest default.
        let first =
            encode_host_story(&ctx, &story, host.surface(), eco.area(), host.sequence()).unwrap();
        assert!(is_story_frame(&first));
        let v = inbox
            .accept(&ctx, &layout, replica.sequence(), replica.surface(), &first)
            .unwrap();
        assert_eq!(v.hud(home.direction).planet_thawed.0, 0);
        let d = actual_paid(
            &terrain,
            &mut host,
            &mut eco,
            &mut story,
            binding,
            1,
            home.direction,
        );
        replica.apply(&d).unwrap();
        let paid = eco.area();
        let wallet = eco.balance();
        assert_eq!(replica.sequence(), 1);
        assert!(inbox.view(binding, replica.sequence()).is_none());
        inbox.observe_frontier(binding, replica.sequence()).unwrap();
        let wire =
            encode_host_story(&ctx, &story, host.surface(), eco.area(), host.sequence()).unwrap();
        assert!(wire.len() < 4096);
        let v = inbox
            .accept(&ctx, &layout, replica.sequence(), replica.surface(), &wire)
            .unwrap();
        assert_eq!(v.last_source_sequence(), 1);
        assert!(v.village(home.id.0).unwrap().warm_lights);
        let map = GlobalMapAdapter::new(&layout, host.surface(), &settings, 17).unwrap();
        let pose = MapPlayerPose::new(home.direction, home.access_heading).unwrap();
        let guest_map = map.guest_frame(replica.surface(), v, pose).unwrap();
        assert_eq!(
            guest_map,
            map.host_frame(host.surface(), &story, pose).unwrap()
        );
        // Exact duplicate remains read-only/idempotent; no story/heat mutation.
        inbox
            .accept(&ctx, &layout, replica.sequence(), replica.surface(), &wire)
            .unwrap();
        assert_eq!(eco.area().to_bits(), paid.to_bits());
        assert_eq!(eco.balance(), wallet);
        // Same physical amount at another region/face, not a compatible mask.
        let mut foreign = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let foreign_pulse = eco.tick_heat(1., true, true)[0];
        let _ = foreign
            .apply_budgeted_disc(-home.direction, f64::from(foreign_pulse.radius_m), paid)
            .unwrap();
        assert!((foreign.thawed_area_m2() - paid).abs() < 2e-6);
        assert!(matches!(
            inbox.accept(&ctx, &layout, replica.sequence(), &foreign, &wire),
            Err(StoryWireError::ForeignSurface)
        ));
        assert!(inbox.view(binding, replica.sequence()).is_none());
        // Even a forged recomputed checksum + mask stamp cannot swap the
        // same-area regional ledgers: independent physical region proof fails.
        let (_, original_payload) = parse_frame(&wire).unwrap();
        let forged_region = frame(
            binding,
            1,
            surface_stamp(&foreign.snapshot()),
            original_payload,
        )
        .unwrap();
        assert!(matches!(
            inbox.accept(&ctx, &layout, 1, &foreign, &forged_region),
            Err(StoryWireError::ForeignSurface)
        ));
        inbox
            .accept(&ctx, &layout, replica.sequence(), replica.surface(), &wire)
            .unwrap();
        // Malformed packet checksum clears old confirmed view and no oversized
        // decode allocation occurs, even with a recomputed correct frame checksum.
        let mut corrupt = wire.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(matches!(
            inbox.accept(&ctx, &layout, 1, replica.surface(), &corrupt),
            Err(StoryWireError::Malformed(_))
        ));
        assert!(inbox.view(binding, 1).is_none());
        let oversized = vec![0; MAX_STORY_WIRE_BYTES + 1];
        assert!(matches!(
            inbox.accept(&ctx, &layout, 1, replica.surface(), &oversized),
            Err(StoryWireError::Oversize)
        ));
        let (header, payload) = parse_frame(&wire).unwrap();
        let mut c = Preflight {
            bytes: payload,
            at: 0,
            villages: ctx.villages,
            milestones: ctx.milestones,
        };
        c.u16().unwrap();
        c.u16().unwrap();
        c.world().unwrap();
        c.u64().unwrap();
        c.u64().unwrap();
        if c.tag(1).unwrap() == 1 {
            c.region_delta().unwrap();
        }
        let offset = c.at;
        assert!(payload[offset] < 128);
        let mut malicious = payload.to_vec();
        malicious.splice(offset..offset + 1, [0xff, 0xff, 0xff, 0xff, 0x0f]);
        let forged = frame(binding, 1, header.stamp, &malicious).unwrap();
        assert!(matches!(
            inbox.accept(&ctx, &layout, 1, replica.surface(), &forged),
            Err(StoryWireError::Oversize)
        ));
        assert!(inbox.view(binding, 1).is_none());
        let old_surface = FrostSurface::from_snapshot(replica.surface().snapshot()).unwrap();
        let d2 = (home.direction + home.access_heading * (0.25 / 2000.)).normalize();
        let d = actual_paid(&terrain, &mut host, &mut eco, &mut story, binding, 2, d2);
        replica.apply(&d).unwrap();
        assert!(!inbox.view(binding, 2).is_some());
        assert!(matches!(
            inbox.accept(&ctx, &layout, 2, replica.surface(), &wire),
            Err(StoryWireError::WrongSourceSequence)
        ));
        assert!(inbox.view(binding, 2).is_none());
        let second =
            encode_host_story(&ctx, &story, host.surface(), eco.area(), host.sequence()).unwrap();
        assert_eq!(
            inbox
                .accept(&ctx, &layout, 2, replica.surface(), &second)
                .unwrap()
                .last_source_sequence(),
            2
        );
        // Fresh authenticated rejoin of same world must clear old display and
        // retain high-water; old authenticated session and lower frontier rejected.
        host.authorize_session(binding.peer, 2).unwrap();
        let next_binding = SessionBinding::new(world, binding.peer, 2).unwrap();
        let next_ctx = ctx.for_binding(next_binding).unwrap();
        inbox.reset_binding(next_binding).unwrap();
        assert!(inbox.view(binding, 2).is_none() && inbox.view(next_binding, 2).is_none());
        assert!(matches!(
            inbox.accept(&next_ctx, &layout, 1, &old_surface, &wire),
            Err(StoryWireError::StaleFrontier)
        ));
        assert!(matches!(
            inbox.accept(&next_ctx, &layout, 2, replica.surface(), &second),
            Err(StoryWireError::InvalidBinding)
        ));
        let rejoined = FrostGuest::join(host.snapshot()).unwrap();
        let fresh = encode_host_story(
            &next_ctx,
            &story,
            host.surface(),
            eco.area(),
            host.sequence(),
        )
        .unwrap();
        let v = inbox
            .accept(
                &next_ctx,
                &layout,
                rejoined.sequence(),
                rejoined.surface(),
                &fresh,
            )
            .unwrap();
        assert_eq!(
            map.guest_frame(rejoined.surface(), v, pose).unwrap(),
            map.host_frame(host.surface(), &story, pose).unwrap()
        );
        let wrong = SessionBinding::new(
            WorldIdentity {
                epoch: world.epoch,
                profile: world.profile ^ 1,
            },
            1,
            2,
        )
        .unwrap();
        assert!(matches!(
            StoryWireContext::new(wrong, &profile, &terrain, &layout, &settings, &eco),
            Err(StoryWireError::ForeignProfile)
        ));
        assert!(ctx.for_binding(wrong).is_err());
        inbox.invalidate();
        assert!(inbox.view(next_binding, 2).is_none());
        println!(
            "E249_STORY_WIRE actual_ground_paid_m2={:.9} first_bytes={} second_bytes={} owner_village={} confirmed_guest_map=true oversize_before_decode=true stale_rejoin_blocked=true foreign_surface_rejected=true wallet_no_repay=true",
            eco.area(),
            wire.len(),
            second.len(),
            home.id.0
        );
    }
}
