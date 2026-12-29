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
        ThawDelta,
    },
    transport::SessionBinding,
};
use bevy::prelude::Resource;
use std::fmt;

pub const STORY_WIRE_MAGIC: [u8; 8] = *b"FRSTORY1";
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
    villages: usize,
    milestones: usize,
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
        let binding=checked_binding(binding)?;
        let villages = layout.villages().len();
        let milestones = settings.village_milestones.len();
        if !(1..=MAX_VILLAGES).contains(&villages) || !(1..=MAX_MILESTONES).contains(&milestones) {
            return Err(StoryWireError::Oversize);
        }
        let actual = global_save_profile(
            terrain,
            layout,
            profile.identity().nominal_frost_thickness_m,
        )
        .map_err(|_| StoryWireError::ForeignProfile)?;
        if actual != *profile || verified_profile!=binding.world.profile {
            return Err(StoryWireError::ForeignProfile);
        }
        let surface = FrostSurface::new(layout.radius_m(), FINE_FACE_RESOLUTION)
            .map_err(|_| StoryWireError::ForeignProfile)?;
        let partition =
            RegionPartition::from_layout(layout, &surface, settings.village_region_extra_m)
                .map_err(|e| StoryWireError::InvalidStory(format!("{e:?}")))?;
        Ok(Self {
            binding,
            layout_stamp: layout_stamp(layout),
            settings: settings.clone(),
            partition,
            radius_bits: surface.radius_m().to_bits(),
            villages,
            milestones,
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
        if surface.radius_m().to_bits() != self.radius_bits
            || surface.face_resolution() != FINE_FACE_RESOLUTION
        {
            return Err(StoryWireError::ForeignSurface);
        }
        if surface.stored_tiles() > MAX_SURFACE_TILES
            || surface.allocated_frost_bytes() > MAX_SURFACE_MIXED_BYTES
        {
            return Err(StoryWireError::Oversize);
        }
        Ok(surface.snapshot())
    }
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
// Owned immutable source witness, no duplicate ForestLayout in a resource.
// Live restore layout must match every frozen setting, stable village anchor,
// and road segment from the exact profile verified on Context construction.
fn layout_stamp(layout: &ForestLayout) -> Stamp {
    let mut h = Digest::new();
    h.add(b"ForestStoryWire/frozen-layout-v1\0");
    h.add(&layout.seed().to_le_bytes());
    h.add(&layout.radius_m().to_bits().to_le_bytes());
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
        let max = self.villages * self.milestones + 1;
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
    if payload.len() > MAX_STORY_WIRE_BYTES - HEADER_LEN {
        return Err(StoryWireError::Oversize);
    }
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
    if payload.len() > MAX_STORY_WIRE_BYTES - HEADER_LEN {
        return Err(StoryWireError::Oversize);
    }
    let mut b = Vec::with_capacity(HEADER_LEN + payload.len());
    b.extend_from_slice(&STORY_WIRE_MAGIC);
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
    if bytes.len() > MAX_STORY_WIRE_BYTES {
        return Err(StoryWireError::Oversize);
    }
    if bytes.len() < HEADER_LEN || !is_story_frame(bytes) {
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
    highwater: Option<u64>,
    accepted_checksum: Option<(u64, u64)>,
    confirmed: Option<Confirmed>,
}
impl GuestStoryInbox {
    pub fn new(binding: SessionBinding) -> Result<Self, StoryWireError> {
        Ok(Self {
            binding: checked_binding(binding)?,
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
        let result=(||{let (header,_)=parse_frame(bytes)?;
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
            self.accepted_checksum = None;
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
        self.observe_frontier(ctx.binding, actual_sequence)?;
        self.confirmed = None;
        let (header, view) = decode_confirmed(ctx, layout, surface, actual_sequence, bytes)?;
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
