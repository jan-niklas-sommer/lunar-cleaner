//! E249 single-authority global checkpoint. An explicit new envelope wraps
//! the existing FORESTV1 save codec, existing E248 StorySnapshot and optional
//! compact host frontier. It never writes a second mask, wallet, sidecar or
//! payout stream. Solo .forest-globe and historic local/Volume saves stay
//! untouched and require their original loaders.
use crate::{
    global_decor_stream::DecorId,
    global_object_frost::{
        GlobalObjectMarks, MAX_OBJECT_MARKS, ObjectMarkEntry, ObjectMarkSnapshot,
        restore_object_marks_for_layout,
    },
    global_save_adapter::{self, GlobalSaveProfile, LoadedGlobal},
    global_story_adapter::GlobalStoryAdapter,
    layout::{ForestLayout, VegetationId, VillageId},
    preview_economy::{ForestEconomy,ForestHeatEffect},
    preview_story::{StorySettings, StorySnapshot},
    preview_world_placements::{PlacementId, place_village},
    receipt_regions::{RegionAccumulator, RegionOwner, RegionPartition},
    replica::{FrostHost, PeerFrontier, REPLICA_VERSION, ReplicaSnapshot, WorldIdentity},
    save::{self,ForestSave,ForestWalletCatalog},
    terrain::ForestTerrain,
    thaw::{FULL_FROST, FrostSurface, FrostTileState, ThawDelta},
};
use serde::{Deserialize, Serialize};
#[path = "global_compact_checkpoint.rs"]
mod global_compact_checkpoint;
pub use global_compact_checkpoint::{CompactCheckpointRead,CompactGlobalCheckpoint,
    LoadedCompactAuthority,LoadedCompactGlobalCheckpoint,compact_checkpoint_profile,compact_checkpoint_profile_for_frost,
    capture_compact_tool_only,encode_compact_checkpoint,decode_compact_checkpoint,restore_compact_tool_only,
    load_compact_checkpoint,load_compact_checkpoint_successor,write_compact_checkpoint,write_compact_checkpoint_new,
    validate_compact_checkpoint_successor,COMPACT_CHECKPOINT_EXTENSION,MAX_COMPACT_CHECKPOINT_BYTES};
pub(crate) use global_compact_checkpoint::{capture_compact_extended_core,encode_compact_extended_core,
    decode_compact_extended_core,finish_compact_extended_core,validate_compact_extended_core_successor,
    validate_compact_extended_read_successor,validate_compact_extended_encoded_capture,
    capture_compact_extended_host_core,encode_compact_extended_host_core,decode_compact_extended_host_core,
    finish_compact_extended_host_core,
    encode_paged_extended_core_metadata,decode_paged_extended_core,write_paged_extended_ground,
    verify_paged_extended_ground,validate_compact_extended_previous_to_read,validate_paged_extended_read_successor,
    attach_paged_extended_objects,paged_extended_objects,MAX_PAGED_CORE_METADATA_BYTES};

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const GLOBAL_CHECKPOINT_EXTENSION: &str = "forest-globe-checkpoint";
pub const GLOBAL_CHECKPOINT_MAGIC: [u8; 8] = *b"FRGLBCP1";
pub const GLOBAL_CHECKPOINT_SCHEMA: u16 = 1;
pub const GLOBAL_CHECKPOINT_OBJECT_SCHEMA: u16 = 2;
const HEADER_LEN: usize = 26;
const CHUNK_HEADER_LEN: usize = 40; // profile, source frontier, 3 lengths
const OBJECT_CHUNK_HEADER_LEN: usize = 48;
const OBJECT_RECORD_LEN: usize = 30; // kind + seed/id + village + slot + xyz + radius
const MAX_OBJECT_BYTES: usize = 12 + MAX_OBJECT_MARKS * OBJECT_RECORD_LEN;
const MAX_FOREST_BYTES: usize = save::MAX_SAVE_PAYLOAD_BYTES + 26;
const MAX_STORY_BYTES: usize = 4 * 1024 * 1024;
const MAX_NETWORK_BYTES: usize = 64 * 1024;
const MAX_PAYLOAD_BYTES: usize = OBJECT_CHUNK_HEADER_LEN
    + MAX_FOREST_BYTES
    + MAX_STORY_BYTES
    + MAX_NETWORK_BYTES
    + MAX_OBJECT_BYTES;
pub(crate) const MAX_FILE_BYTES: usize = HEADER_LEN + MAX_PAYLOAD_BYTES;
const MAX_PEERS: usize = 64;

pub struct CheckpointContext<'a> {
    pub profile: &'a GlobalSaveProfile,
    pub layout: &'a ForestLayout,
    pub story_settings: &'a StorySettings,
    pub asset_root: &'a Path,
    pub sandbox: bool,
}
/// Caller chooses the authority mode explicitly. A cold host restart may adopt
/// the stored epoch only with Host(None); a resume of a known session must
/// require its exact WorldIdentity. The immutable profile is always checked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityExpectation {
    Solo,
    Host(Option<WorldIdentity>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CheckpointExpectation {
    pub authority: AuthorityExpectation,
    /// Reject older known checkpoints. Cold startup with no trusted prior
    /// frontier may use zero; the file cannot prove against external rollback.
    pub minimum_source_sequence: u64,
}
impl CheckpointExpectation {
    pub fn solo() -> Self {
        Self {
            authority: AuthorityExpectation::Solo,
            minimum_source_sequence: 0,
        }
    }
    pub fn host(world: Option<WorldIdentity>, minimum_source_sequence: u64) -> Self {
        Self {
            authority: AuthorityExpectation::Host(world),
            minimum_source_sequence,
        }
    }
}

/// ONLY network metadata that is not already in ForestSave. The authoritative
/// area and frost are reconstructed from the one validated paid wallet/mask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkFrontier {
    pub version: u16,
    pub world: WorldIdentity,
    pub sequence: u64,
    pub peers: Vec<PeerFrontier>,
}
impl NetworkFrontier {
    fn from_snapshot(
        snapshot: &ReplicaSnapshot,
        forest: &ForestSave,
        profile: u64,
        sequence: u64,
    ) -> Result<Self, String> {
        if snapshot.version != REPLICA_VERSION
            || snapshot.world.epoch == 0
            || snapshot.world.profile != profile
            || snapshot.sequence != sequence
            || snapshot.frost != forest.frost
            || snapshot.authoritative_area_m2.to_bits() != forest.wallet.paid_area_m2.to_bits()
        {
            return Err("network authority frontier differs from exact checkpoint world/story/frost/paid area".into());
        }
        if snapshot.peers.len() > MAX_PEERS {
            return Err("too many checkpoint peers".into());
        }
        Ok(Self {
            version: snapshot.version,
            world: snapshot.world,
            sequence: snapshot.sequence,
            peers: snapshot.peers.clone(),
        })
    }
    fn snapshot(&self, forest: &ForestSave) -> ReplicaSnapshot {
        ReplicaSnapshot {
            version: self.version,
            world: self.world,
            sequence: self.sequence,
            authoritative_area_m2: forest.wallet.paid_area_m2,
            peers: self.peers.clone(),
            frost: forest.frost.clone(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalCheckpoint {
    forest: ForestSave,
    story: StorySnapshot,
    source_sequence: u64,
    authority_profile: u64,
    network: Option<NetworkFrontier>,
    object_marks: Option<ObjectMarkSnapshot>,
}
impl GlobalCheckpoint {
    pub fn forest(&self) -> &ForestSave {
        &self.forest
    }
    pub fn story(&self) -> &StorySnapshot {
        &self.story
    }
    pub fn source_sequence(&self) -> u64 {
        self.source_sequence
    }
    pub fn authority_profile(&self) -> u64 {
        self.authority_profile
    }
    pub fn network(&self) -> Option<&NetworkFrontier> {
        self.network.as_ref()
    }
    pub fn object_marks(&self) -> Option<&ObjectMarkSnapshot> {
        self.object_marks.as_ref()
    }
    fn expectation(&self) -> CheckpointExpectation {
        CheckpointExpectation {
            authority: self
                .network
                .as_ref()
                .map_or(AuthorityExpectation::Solo, |n| {
                    AuthorityExpectation::Host(Some(n.world))
                }),
            minimum_source_sequence: 0,
        }
    }
}
/// A loaded checkpoint retains exactly one live frost owner. The Host variant
/// reconstructs an existing FrostHost; no parallel mutable solo mask survives.
#[allow(clippy::large_enum_variant)]
pub enum LoadedAuthority {
    Solo(FrostSurface),
    Host(FrostHost),
}
impl LoadedAuthority {
    pub fn surface(&self) -> &FrostSurface {
        match self {
            Self::Solo(f) => f,
            Self::Host(h) => h.surface(),
        }
    }
    /// Legacy-only rejoin metadata. A separately typed compact restore
    /// exposes its own actual CompactReplicaMeta, never expanded leaves.
    /// This transient snapshot is NOT separately persisted.
    pub fn replica_snapshot(&self) -> Option<ReplicaSnapshot> {
        match self {
            Self::Host(h) => h.try_legacy_snapshot().ok(),
            Self::Solo(_) => None,
        }
    }
}
pub struct LoadedGlobalCheckpoint {
    pub authority: LoadedAuthority,
    pub economy: ForestEconomy,
    pub story: GlobalStoryAdapter,
    pub source_sequence: u64,
    pub authority_profile: u64,
    pub object_marks: GlobalObjectMarks,
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
/// Stable non-cryptographic identity of the complete immutable globe/actual
/// tool economy/region profile. New global network epochs must use this value
/// as WorldIdentity.profile. No purchased-ID, wallet balance or mutable area
/// enters it. It is an identity check, not an authentication scheme.
pub fn global_checkpoint_network_profile(
    profile: &GlobalSaveProfile,
    economy: &ForestEconomy,
    settings: &StorySettings,
) -> Result<u64, String> {
    let mut bytes = b"ForestSurfaceV1/global-checkpoint-profile-v1\0".to_vec();
    let mut chunk = |data: &[u8]| {
        bytes.extend((data.len() as u64).to_le_bytes());
        bytes.extend(data);
    };
    chunk(&postcard::to_stdvec(profile.identity()).map_err(|e| e.to_string())?);
    let mut frozen = settings.clone();
    frozen
        .village_milestones
        .sort_by_key(|m| (m.threshold_ppm, m.id));
    chunk(&postcard::to_stdvec(&frozen).map_err(|e| e.to_string())?);
    let (start, rate, _spent) = economy.persistence_terms();
    chunk(&[u8::from(economy.sandbox())]);
    chunk(&start.to_bits().to_le_bytes());
    chunk(&rate.to_bits().to_le_bytes());
    for t in economy.tools() {
        chunk(t.id.as_bytes());
        chunk(&t.price.to_bits().to_le_bytes());
        chunk(&t.area_per_s.to_bits().to_le_bytes());
        chunk(&t.reach_m.to_bits().to_le_bytes());
        chunk(&t.pulse_s.to_bits().to_le_bytes());
        chunk(&[u8::from(t.width_m.is_some())]);
        chunk(&t.width_m.map(f32::to_bits).unwrap_or(0).to_le_bytes());
        chunk(&[u8::from(t.supported)]);
        // Legacy direct-only digest remains byte-identical. An explicitly
        // installed schema-3 configured route binds exact actual terms.
        if t.supported {
            if let ForestHeatEffect::Configured(effect)=&t.effect {
                let (_,interval)=t.configured_heat_terms().ok_or("invalid configured fingerprint terms")?;
                chunk(b"ConfiguredHeatV1\0");
                chunk(effect.profile_id.as_bytes());
                chunk(&effect.area_per_activation_m2.to_bits().to_le_bytes());
                chunk(&effect.visual_travel_m_per_s.to_bits().to_le_bytes());
                chunk(&interval.to_bits().to_le_bytes());
            }
        }
    }
    let h = checksum(&bytes);
    if h == 0 {
        return Err("zero global checkpoint frozen profile token".into());
    }
    Ok(h)
}

// Validate actual *regional* ownership from the one authoritative mask.
// PreviewStory::restore already validates total paid area, world, settings and
// its internal ledgers. This independent CPU reconstruction compares all
// regional amounts with the physical mask, catching two valid, equal-area
// stories/masks whose thaw was in DIFFERENT villages. No mutable host, wallet
// or milestone progression is used: a bounded temporary existing region
// accumulator projects the exact sparse mask against its original frozen state.
fn validate_story_regions(
    context: &CheckpointContext<'_>,
    forest: &ForestSave,
    story: &StorySnapshot,
    surface: &FrostSurface,
) -> Result<(), String> {
    let partition = RegionPartition::from_layout(
        context.layout,
        surface,
        context.story_settings.village_region_extra_m,
    )
    .map_err(|e| e.to_string())?;
    if story.progression.config.world != partition.world() {
        return Err("checkpoint story world/region fingerprint mismatch".into());
    }
    let edge = u64::from(surface.tile_edge());
    let mut changed = 0u64;
    for t in &forest.frost.tiles {
        let n = match &t.state {
            FrostTileState::Clear => edge * edge,
            FrostTileState::Mixed(v) => v.iter().filter(|&&b| b < FULL_FROST).count() as u64,
        };
        changed = changed
            .checked_add(n)
            .ok_or("checkpoint frost cell count overflow")?;
    }
    let delta = ThawDelta {
        version: forest.frost.version,
        radius_m: forest.frost.radius_m,
        face_resolution: forest.frost.face_resolution,
        newly_thawed_m2: surface.thawed_area_m2(),
        changed_cells: changed,
        changed_tiles: forest.frost.tiles.clone(),
    };
    let regional = partition
        .partition_delta(surface, &delta, |_| Some(FULL_FROST))
        .map_err(|e| format!("checkpoint physical region reconstruction: {e}"))?;
    let mut projected = RegionAccumulator::new(partition);
    projected
        .apply(1, regional)
        .map_err(|e| format!("checkpoint region verification: {e}"))?;
    let mut story_villages = 0u64;
    for v in &story.progression.villages {
        let actual = projected
            .region_credited(RegionOwner::Village(v.id))
            .ok_or("checkpoint unknown physical village")?;
        // Area units are square millimetres. Legitimate f64 summation order
        // at an exact integer boundary can round by one unit, never buckets
        // of paid progress. Full-cap scalar steps preserve final unit rules.
        if actual.0.abs_diff(v.thawed_area.0) > 1 {
            return Err(format!(
                "checkpoint physical story region differs for village {}",
                v.id
            ));
        }
        story_villages = story_villages
            .checked_add(v.thawed_area.0)
            .ok_or("checkpoint story region sum overflow")?;
    }
    let outside = story
        .progression
        .planet_thawed
        .0
        .checked_sub(story_villages)
        .ok_or("checkpoint story outside underflow")?;
    let actual = projected
        .region_credited(RegionOwner::Outside)
        .map_or(0, |v| v.0);
    if actual.abs_diff(outside) > 1 {
        return Err("checkpoint physical outside story region differs".into());
    }
    Ok(())
}

pub fn capture_global_checkpoint(
    context: &CheckpointContext<'_>,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    story: &GlobalStoryAdapter,
    replica: Option<&ReplicaSnapshot>,
) -> Result<GlobalCheckpoint, String> {
    capture_global_checkpoint_inner(context, frost, economy, story, replica, None)
}

/// Same authoritative snapshot, with accumulated visual-only object coating.
pub fn capture_global_checkpoint_with_objects(
    context: &CheckpointContext<'_>,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    story: &GlobalStoryAdapter,
    replica: Option<&ReplicaSnapshot>,
    objects: &GlobalObjectMarks,
) -> Result<GlobalCheckpoint, String> {
    let marks = objects.snapshot();
    let objects = if marks.entries.is_empty() && marks.revision == 0 {
        None
    } else {
        Some(marks)
    };
    capture_global_checkpoint_inner(context, frost, economy, story, replica, objects)
}
fn capture_global_checkpoint_inner(
    context: &CheckpointContext<'_>,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    story: &GlobalStoryAdapter,
    replica: Option<&ReplicaSnapshot>,
    object_marks: Option<ObjectMarkSnapshot>,
) -> Result<GlobalCheckpoint, String> {
    let profile =
        global_checkpoint_network_profile(context.profile, economy, context.story_settings)?;
    let checkpoint = capture_checkpoint_payload(
        context, frost, economy, story, replica, object_marks, profile,
    )?;
    // The legacy route still proves its exact tool-only restore, with its
    // immutable default identity and byte-for-byte V1/V2 codec.
    restore_global_checkpoint(context, &checkpoint, checkpoint.expectation())?;
    Ok(checkpoint)
}

/// Internal structural payload constructor for the explicit extended adapter.
/// The caller must validate the typed external ledger before use; this
/// function is deliberately NOT a file writer or a public save acceptance.
pub(crate) fn capture_checkpoint_payload(
    context: &CheckpointContext<'_>,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    story: &GlobalStoryAdapter,
    replica: Option<&ReplicaSnapshot>,
    object_marks: Option<ObjectMarkSnapshot>,
    profile: u64,
) -> Result<GlobalCheckpoint, String> {
    capture_checkpoint_payload_for_extended(context,frost,economy,story,replica,object_marks,profile,false)
}
/// Same actual world payload, only the explicitly selected extended tool
/// capability may choose the versioned configured nested wallet. Direct
/// historical callers still execute the wrapper above with false.
pub(crate) fn capture_checkpoint_payload_for_extended(
    context:&CheckpointContext<'_>,frost:&FrostSurface,economy:&ForestEconomy,story:&GlobalStoryAdapter,
    replica:Option<&ReplicaSnapshot>,object_marks:Option<ObjectMarkSnapshot>,profile:u64,configured_heat:bool,
)->Result<GlobalCheckpoint,String>{
    if context.sandbox!=economy.sandbox()||profile==0{return Err("checkpoint sandbox/normal role or profile mismatch".into());}
    let forest=global_save_adapter::capture_global_for_extended(context.profile,frost,economy,configured_heat)?;
    let story_snapshot = story
        .checkpoint(frost, economy.area())
        .map_err(|e| e.to_string())?;
    let story_sequence = story.last_source_sequence();
    let network = replica
        .map(|s| NetworkFrontier::from_snapshot(s, &forest, profile, story_sequence))
        .transpose()?;
    let checkpoint = GlobalCheckpoint {
        forest,
        story: story_snapshot,
        source_sequence: story_sequence,
        authority_profile: profile,
        network,
        object_marks,
    };
    Ok(checkpoint)
}

pub fn restore_global_checkpoint(
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
    expectation: CheckpointExpectation,
) -> Result<LoadedGlobalCheckpoint, String> {
    if checkpoint.source_sequence < expectation.minimum_source_sequence {
        return Err("checkpoint older than trusted source frontier".into());
    }
    match (expectation.authority, checkpoint.network.as_ref()) {
        (AuthorityExpectation::Solo, None) => {}
        (AuthorityExpectation::Host(expected), Some(n))
            if expected.is_none_or(|w| w == n.world) => {}
        _ => return Err("checkpoint network/solo role or expected world/epoch mismatch".into()),
    }
    let loaded = global_save_adapter::restore_global_snapshot(
        context.profile,
        &checkpoint.forest,
        context.asset_root,
        context.sandbox,
    )?;
    let actual_profile = global_checkpoint_network_profile(
        context.profile,
        &loaded.economy,
        context.story_settings,
    )?;
    restore_checkpoint_structure_inner(context, checkpoint, expectation, loaded, actual_profile)
}

/// Internal extended adapter bridge: accepts only a *detached*, already
/// typed-ledger-validated load that exactly recaptures this ForestSave.
/// The extended owner must compute its immutable profile independently.
/// No raw spend parameter, file input/output API, second authoritative mask
/// or relaxation of the public default V1/V2 tool-only loader.
pub(crate) fn restore_checkpoint_structure(
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
    expectation: CheckpointExpectation,
    loaded: LoadedGlobal,
    actual_profile: u64,
) -> Result<LoadedGlobalCheckpoint, String> {
    if loaded.paid_area_m2.to_bits() != checkpoint.forest.wallet.paid_area_m2.to_bits()
        ||global_save_adapter::capture_global_for_extended(context.profile,&loaded.frost,&loaded.economy,
            loaded.economy.configured_heat_enabled())?!=checkpoint.forest
    {
        return Err("extended prepared state differs from exact checkpoint wallet/frost".into());
    }
    restore_checkpoint_structure_inner(context, checkpoint, expectation, loaded, actual_profile)
}
fn restore_checkpoint_structure_inner(
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
    expectation: CheckpointExpectation,
    loaded: LoadedGlobal,
    actual_profile: u64,
) -> Result<LoadedGlobalCheckpoint, String> {
    // Bind the caller's story layout to the actual existing GlobalSaveProfile,
    // not merely to a same-seed/radius world with a different layout recipe.
    let terrain = context.profile.recreate_terrain()?;
    if context.profile.rebuild(&terrain, context.layout)? != *context.profile
    {
        return Err("checkpoint context layout differs from frozen globe save profile".into());
    }
    if checkpoint.source_sequence < expectation.minimum_source_sequence {
        return Err("checkpoint older than trusted source frontier".into());
    }
    match (expectation.authority, checkpoint.network.as_ref()) {
        (AuthorityExpectation::Solo, None) => {}
        (AuthorityExpectation::Host(expected), Some(n))
            if expected.is_none_or(|w| w == n.world) => {}
        _ => return Err("checkpoint network/solo role or expected world/epoch mismatch".into()),
    }
    if checkpoint.authority_profile == 0 || checkpoint.authority_profile != actual_profile {
        return Err("checkpoint immutable authority profile differs".into());
    }
    let story = GlobalStoryAdapter::restore_host(
        context.layout,
        &loaded.frost,
        context.story_settings,
        checkpoint.story.clone(),
        loaded.economy.area(),
    )
    .map_err(|e| e.to_string())?;
    if story.last_source_sequence() != checkpoint.source_sequence {
        return Err("checkpoint story source frontier mismatch".into());
    }
    validate_story_regions(
        context,
        &checkpoint.forest,
        &checkpoint.story,
        &loaded.frost,
    )?;
    let object_marks = restore_objects(context.layout, &terrain, checkpoint.object_marks.as_ref())?;
    let authority = if let Some(n) = &checkpoint.network {
        if n.version != REPLICA_VERSION
            || n.world.epoch == 0
            || n.world.profile != actual_profile
            || n.sequence != checkpoint.source_sequence
            || n.peers.len() > MAX_PEERS
        {
            return Err("checkpoint invalid network metadata/profile/story frontier".into());
        }
        let replica = n.snapshot(&checkpoint.forest);
        let host = FrostHost::restore(replica)
            .map_err(|e| format!("checkpoint replica restore: {e:?}"))?;
        // Exact wallet area and mask, not a reconstruction from percentages.
        if host.area_m2().to_bits() != loaded.economy.area().to_bits() {
            return Err("checkpoint restored replica area differs from wallet".into());
        }
        // loaded.frost drops here; only host's one authority remains.
        LoadedAuthority::Host(host)
    } else {
        LoadedAuthority::Solo(loaded.frost)
    };
    Ok(LoadedGlobalCheckpoint {
        authority,
        economy: loaded.economy,
        story,
        source_sequence: checkpoint.source_sequence,
        authority_profile: actual_profile,
        object_marks,
    })
}

// Validate stable IDs by actual deterministic placement, not current residency
// or merely an in-range bit pattern. Cache only touched coarse cells/villages.
fn restore_objects(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    snapshot: Option<&ObjectMarkSnapshot>,
) -> Result<GlobalObjectMarks, String> {
    let Some(snapshot) = snapshot else {
        return Ok(GlobalObjectMarks::default());
    };
    if snapshot.entries.is_empty() {
        return Err("noncanonical empty object checkpoint".into());
    }
    restore_object_marks_for_layout(layout, terrain, snapshot.clone())
}
fn pack_objects(snapshot: &ObjectMarkSnapshot) -> Result<Vec<u8>, String> {
    let count = snapshot.entries.len();
    if count == 0 || count > MAX_OBJECT_MARKS {
        return Err("invalid object checkpoint mark count".into());
    }
    let mut bytes = Vec::with_capacity(12 + count * OBJECT_RECORD_LEN);
    bytes.extend(snapshot.revision.to_le_bytes());
    bytes.extend((count as u32).to_le_bytes());
    for entry in &snapshot.entries {
        let (tag, id, village, slot) = match entry.id {
            DecorId::Vegetation(id) => (0, id.0, 0, 0),
            DecorId::Building(id) => (1, id.seed, id.village.0, id.slot),
            DecorId::Road(_) => return Err("road cannot hold object frost mark".into()),
        };
        bytes.push(tag);
        bytes.extend(id.to_le_bytes());
        bytes.extend(village.to_le_bytes());
        bytes.push(slot);
        for value in [
            entry.point_m.x,
            entry.point_m.y,
            entry.point_m.z,
            entry.radius_m,
        ] {
            bytes.extend(value.to_bits().to_le_bytes())
        }
    }
    Ok(bytes)
}
fn unpack_objects(bytes: &[u8]) -> Result<ObjectMarkSnapshot, String> {
    if bytes.len() < 12 || bytes.len() > MAX_OBJECT_BYTES {
        return Err("object checkpoint byte bounds".into());
    }
    let revision = u64_at(bytes, 0);
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if count == 0 || count > MAX_OBJECT_MARKS || 12 + count * OBJECT_RECORD_LEN != bytes.len() {
        return Err("invalid object checkpoint record count/length".into());
    }
    let mut entries = Vec::with_capacity(count);
    for row in bytes[12..].chunks_exact(OBJECT_RECORD_LEN) {
        let key = u64_at(row, 1);
        let village = u32::from_le_bytes(row[9..13].try_into().unwrap());
        let slot = row[13];
        let id = match row[0] {
            0 if village == 0 && slot == 0 => DecorId::Vegetation(VegetationId(key)),
            1 => DecorId::Building(PlacementId {
                seed: key,
                village: VillageId(village),
                slot,
            }),
            _ => return Err("unknown/noncanonical object checkpoint kind".into()),
        };
        let f = |i: usize| f32::from_bits(u32::from_le_bytes(row[i..i + 4].try_into().unwrap()));
        entries.push(ObjectMarkEntry {
            id,
            point_m: bevy::math::Vec3::new(f(14), f(18), f(22)),
            radius_m: f(26),
        });
    }
    Ok(ObjectMarkSnapshot { revision, entries })
}

fn frame(checkpoint:&GlobalCheckpoint)->Result<Vec<u8>,String>{
    frame_for_catalog(checkpoint,ForestWalletCatalog::DirectV1)
}
fn frame_for_catalog(checkpoint:&GlobalCheckpoint,catalog:ForestWalletCatalog)->Result<Vec<u8>,String>{
    let forest=save::encode_for_catalog(&checkpoint.forest,catalog)?;
    let story = postcard::to_stdvec(&checkpoint.story)
        .map_err(|e| format!("checkpoint story encoding: {e}"))?;
    let network = match &checkpoint.network {
        Some(n) => {
            postcard::to_stdvec(n).map_err(|e| format!("checkpoint network encoding: {e}"))?
        }
        None => Vec::new(),
    };
    let objects = checkpoint
        .object_marks
        .as_ref()
        .map(pack_objects)
        .transpose()?
        .unwrap_or_default();
    let schema = if objects.is_empty() {
        GLOBAL_CHECKPOINT_SCHEMA
    } else {
        GLOBAL_CHECKPOINT_OBJECT_SCHEMA
    };
    let chunk = if schema == GLOBAL_CHECKPOINT_SCHEMA {
        CHUNK_HEADER_LEN
    } else {
        OBJECT_CHUNK_HEADER_LEN
    };
    if forest.len() > MAX_FOREST_BYTES
        || story.len() > MAX_STORY_BYTES
        || network.len() > MAX_NETWORK_BYTES
    {
        return Err("checkpoint section exceeds codec bounds".into());
    }
    let mut payload =
        Vec::with_capacity(chunk + forest.len() + story.len() + network.len() + objects.len());
    for n in [
        checkpoint.authority_profile,
        checkpoint.source_sequence,
        forest.len() as u64,
        story.len() as u64,
        network.len() as u64,
    ] {
        payload.extend(n.to_le_bytes());
    }
    if schema == GLOBAL_CHECKPOINT_OBJECT_SCHEMA {
        payload.extend((objects.len() as u64).to_le_bytes())
    }
    payload.extend(forest);
    payload.extend(story);
    payload.extend(network);
    payload.extend(objects);
    let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
    bytes.extend(GLOBAL_CHECKPOINT_MAGIC);
    bytes.extend(schema.to_le_bytes());
    bytes.extend((payload.len() as u64).to_le_bytes());
    bytes.extend(checksum(&payload).to_le_bytes());
    bytes.extend(payload);
    Ok(bytes)
}
pub fn encode_global_checkpoint(checkpoint: &GlobalCheckpoint) -> Result<Vec<u8>, String> {
    frame(checkpoint)
}
/// Internal nested extended payload, not the public V1/V2 checkpoint codec.
/// Outer owner has already captured/restored the actual selected capability.
pub(crate) fn encode_checkpoint_payload(checkpoint:&GlobalCheckpoint)->Result<Vec<u8>,String>{
    let catalog=ForestWalletCatalog::validate_wallet(&checkpoint.forest.wallet,true)?;
    frame_for_catalog(checkpoint,catalog)
}
fn u64_at(bytes: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap())
}
fn parse(bytes:&[u8])->Result<GlobalCheckpoint,String>{parse_payload(bytes,false)}
fn parse_payload(bytes:&[u8],extended:bool)->Result<GlobalCheckpoint,String>{
    if bytes.len() < HEADER_LEN + CHUNK_HEADER_LEN || bytes.len() > MAX_FILE_BYTES {
        return Err("checkpoint truncated header or codec size limit".into());
    }
    if bytes[..8] != GLOBAL_CHECKPOINT_MAGIC {
        return Err("not a global authority checkpoint; legacy/solo formats untouched".into());
    }
    let schema = u16::from_le_bytes(bytes[8..10].try_into().unwrap());
    let chunk = match schema {
        GLOBAL_CHECKPOINT_SCHEMA => CHUNK_HEADER_LEN,
        GLOBAL_CHECKPOINT_OBJECT_SCHEMA => OBJECT_CHUNK_HEADER_LEN,
        _ => return Err("unsupported global checkpoint schema".into()),
    };
    if bytes.len() < HEADER_LEN + chunk {
        return Err("truncated object checkpoint header".into());
    }
    let payload = &bytes[HEADER_LEN..];
    if u64_at(bytes, 10) != payload.len() as u64 || payload.len() > MAX_PAYLOAD_BYTES {
        return Err("checkpoint payload length mismatch/limit".into());
    }
    if checksum(payload) != u64_at(bytes, 18) {
        return Err("checkpoint corruption checksum mismatch".into());
    }
    let profile = u64_at(payload, 0);
    let seq = u64_at(payload, 8);
    let f = u64_at(payload, 16);
    let s = u64_at(payload, 24);
    let n = u64_at(payload, 32);
    let o = if schema == GLOBAL_CHECKPOINT_OBJECT_SCHEMA {
        u64_at(payload, 40)
    } else {
        0
    };
    if f < 26
        || f > MAX_FOREST_BYTES as u64
        || s == 0
        || s > MAX_STORY_BYTES as u64
        || n > MAX_NETWORK_BYTES as u64
        || (schema == GLOBAL_CHECKPOINT_OBJECT_SCHEMA
            && (o < 12 + OBJECT_RECORD_LEN as u64 || o > MAX_OBJECT_BYTES as u64))
        || (chunk as u64)
            .checked_add(f)
            .and_then(|v| v.checked_add(s))
            .and_then(|v| v.checked_add(n))
            .and_then(|v| v.checked_add(o))
            != Some(payload.len() as u64)
    {
        return Err("checkpoint section lengths invalid".into());
    }
    let a = chunk;
    let b = a + f as usize;
    let c = b + s as usize;
    let d = c + n as usize;
    let forest=if extended{save::decode_extended_catalog(&payload[a..b])?}else{save::decode(&payload[a..b])?};
    let (story, rest) = postcard::take_from_bytes::<StorySnapshot>(&payload[b..c])
        .map_err(|e| format!("checkpoint story decode: {e}"))?;
    if !rest.is_empty() {
        return Err("trailing story checkpoint bytes".into());
    }
    let network = if n == 0 {
        None
    } else {
        let (v, rest) = postcard::take_from_bytes::<NetworkFrontier>(&payload[c..d])
            .map_err(|e| format!("checkpoint network decode: {e}"))?;
        if !rest.is_empty() || v.peers.len() > MAX_PEERS {
            return Err("invalid/trailing network checkpoint metadata".into());
        }
        Some(v)
    };
    let object_marks = if o == 0 {
        None
    } else {
        Some(unpack_objects(&payload[d..])?)
    };
    Ok(GlobalCheckpoint {
        forest,
        story,
        source_sequence: seq,
        authority_profile: profile,
        network,
        object_marks,
    })
}
/// Bounded structural read for the explicit extended wrapper. Never a
/// restore or acceptance: all typed extension and base validators still run.
pub(crate) fn decode_checkpoint_payload(bytes: &[u8]) -> Result<GlobalCheckpoint, String> {
    parse_payload(bytes,true)
}
pub fn decode_global_checkpoint(
    bytes: &[u8],
    context: &CheckpointContext<'_>,
    expectation: CheckpointExpectation,
) -> Result<LoadedGlobalCheckpoint, String> {
    let checkpoint = parse(bytes)?;
    restore_global_checkpoint(context, &checkpoint, expectation)
}

fn explicit_path(path: &Path) -> Result<(), String> {
    explicit_path_for_extension(path,GLOBAL_CHECKPOINT_EXTENSION)
}
pub(crate) fn explicit_path_for_extension(path:&Path,extension:&str)->Result<(),String>{
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        return Err(format!(
            "global checkpoint requires explicit .{extension} slot"
        ));
    }
    Ok(())
}
fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    read_checkpoint_bytes(path, MAX_FILE_BYTES)
}
/// Shared bounded native slot input only. Each codec still requires its own
/// complete schema/authority/profile validation before accepting bytes.
pub(crate) fn read_checkpoint_bytes(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    read_checkpoint_bytes_for_extension(path,max_bytes,GLOBAL_CHECKPOINT_EXTENSION)
}
pub(crate) fn read_checkpoint_bytes_for_extension(path:&Path,max_bytes:usize,extension:&str)->Result<Vec<u8>,String>{
    explicit_path_for_extension(path,extension)?;
    let m = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !m.file_type().is_file() || m.file_type().is_symlink() || m.len() > max_bytes as u64 {
        return Err("refusing nonregular/oversized checkpoint source".into());
    }
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take((max_bytes.checked_add(1).ok_or("invalid checkpoint read bound")?) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > max_bytes {
        return Err("checkpoint stream exceeds codec limit".into());
    }
    Ok(bytes)
}
pub fn load_global_checkpoint(
    path: &Path,
    context: &CheckpointContext<'_>,
    expectation: CheckpointExpectation,
) -> Result<LoadedGlobalCheckpoint, String> {
    explicit_path(path)?;
    decode_global_checkpoint(&read_bytes(path)?, context, expectation)
}

/// Guard a warm resume with the last trusted captured authority, including
/// purchase-only or peer-session changes at the same source sequence. For a
/// cold restart where no prior checkpoint is available, use the expected
/// WorldIdentity/minimum known source frontier in ordinary load instead.
pub fn load_global_checkpoint_successor(
    path: &Path,
    context: &CheckpointContext<'_>,
    prior: &GlobalCheckpoint,
) -> Result<LoadedGlobalCheckpoint, String> {
    explicit_path(path)?;
    let next = parse(&read_bytes(path)?)?;
    let mut expectation = prior.expectation();
    expectation.minimum_source_sequence = prior.source_sequence;
    let loaded = restore_global_checkpoint(context, &next, expectation)?;
    validate_successor(prior, &next)?;
    Ok(loaded)
}

pub(crate) fn validate_successor(old:&GlobalCheckpoint,new:&GlobalCheckpoint)->Result<(),String>{
    validate_successor_catalog(old,new,false)
}
/// Outer extended writer validates both states with its exact selected
/// configured capability. A real newly-owned configured tool may advance
/// direct catalogue1 to configured catalogue2; never the reverse.
pub(crate) fn validate_extended_core_successor(old:&GlobalCheckpoint,new:&GlobalCheckpoint)->Result<(),String>{
    validate_successor_catalog(old,new,true)
}
fn validate_successor_catalog(old:&GlobalCheckpoint,new:&GlobalCheckpoint,extended:bool)->Result<(),String>{
    let a_catalog=ForestWalletCatalog::validate_wallet(&old.forest.wallet,extended)?;
    let b_catalog=ForestWalletCatalog::validate_wallet(&new.forest.wallet,extended)?;
    if a_catalog==ForestWalletCatalog::ConfiguredV2&&b_catalog!=a_catalog{return Err("checkpoint configured wallet catalogue rollback".into());}
    old.forest.validate_for_world_catalog(&new.forest.world,a_catalog)?;
    let a = &old.forest.wallet;
    let b = &new.forest.wallet;
    if old.authority_profile != new.authority_profile
        || old.source_sequence > new.source_sequence
        || a.sandbox != b.sandbox
        || a.starting_balance.to_bits() != b.starting_balance.to_bits()
        || a.money_per_m2.to_bits() != b.money_per_m2.to_bits()
        || a.paid_area_m2 > b.paid_area_m2
        || a.spent > b.spent
        || a.owned_tools
            .iter()
            .any(|id| b.owned_tools.binary_search(id).is_err())
    {
        return Err(
            "refusing checkpoint world/source/paid area/spending/ownership rollback".into(),
        );
    }
    for tile in &old.forest.frost.tiles {
        let i = new
            .forest
            .frost
            .tiles
            .binary_search_by_key(&tile.key, |t| t.key)
            .map_err(|_| "checkpoint would re-freeze a stored tile")?;
        match (&tile.state, &new.forest.frost.tiles[i].state) {
            (_, FrostTileState::Clear) => {}
            (FrostTileState::Mixed(a), FrostTileState::Mixed(b))
                if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| b <= a) => {}
            _ => return Err("checkpoint would re-freeze existing scalar cells".into()),
        }
    }
    // Source receipts advance monotonically; shop-only changes at identical
    // source frontier are legal but must not mutate the existing story ledger.
    let a = &old.story.progression;
    let b = &new.story.progression;
    if a.config != b.config
        || a.planet_thawed.0 > b.planet_thawed.0
        || (old.source_sequence == new.source_sequence && old.story != new.story)
        || !keeps_progression_rows(&a.villages, &a.earned, &b.villages, &b.earned)
    {
        return Err("refusing checkpoint story/milestone rollback".into());
    }
    validate_object_successor(old.object_marks.as_ref(), new.object_marks.as_ref())?;
    match (&old.network, &new.network) {
        (None, None) => {}
        (Some(a), Some(b)) if a.world == b.world && a.sequence <= b.sequence => {
            if a.peers.iter().any(|p| {
                b.peers
                    .binary_search_by_key(&p.peer, |q| q.peer)
                    .ok()
                    .is_none_or(|i| {
                        let q = &b.peers[i];
                        q.session < p.session || (q.session == p.session && q.sequence < p.sequence)
                    })
            }) {
                return Err("refusing checkpoint peer/session frontier rollback".into());
            }
        }
        _ => return Err("refusing checkpoint network mode/world/epoch/frontier rollback".into()),
    }
    Ok(())
}
/// Same validated config fixes the complete, sorted village domain. Earned
/// rewards are strictly key-sorted, but new grants may precede older grants.
/// Compare both ledgers in linear time without a temporary map. Reject a
/// noncanonical ordering even if a future caller has not restored the rows.
fn keeps_progression_rows(
    old_villages: &[crate::progression::VillageProgress],
    old_rewards: &[crate::progression::EarnedReward],
    new_villages: &[crate::progression::VillageProgress],
    new_rewards: &[crate::progression::EarnedReward],
) -> bool {
    if old_villages.len() != new_villages.len() {
        return false;
    }
    let mut previous_id = None;
    for (old, new) in old_villages.iter().zip(new_villages) {
        if old.id != new.id || old.thawed_area > new.thawed_area
            || previous_id.is_some_and(|id| id >= new.id)
        {
            return false;
        }
        previous_id = Some(new.id);
    }
    let mut previous_key = None;
    let mut remaining = old_rewards.iter();
    let mut expected = remaining.next();
    for new in new_rewards {
        if previous_key.is_some_and(|key| key >= new.key) {
            return false;
        }
        previous_key = Some(new.key);
        if expected == Some(new) {
            expected = remaining.next();
        }
    }
    expected.is_none()
}

fn validate_object_successor(
    old: Option<&ObjectMarkSnapshot>,
    new: Option<&ObjectMarkSnapshot>,
) -> Result<(), String> {
    let Some(old) = old else { return Ok(()) };
    let Some(new) = new else {
        return Err("refusing object frost checkpoint downgrade".into());
    };
    if new.revision < old.revision {
        return Err("refusing object mark revision rollback".into());
    }
    let mut new_index = 0;
    let mut grown = 0u64;
    let mut old_index = 0;
    while old_index < old.entries.len() {
        let id = old.entries[old_index].id;
        while new_index < new.entries.len() && new.entries[new_index].id < id {
            new_index += 1
        }
        while old_index < old.entries.len() && old.entries[old_index].id == id {
            let a = &old.entries[old_index];
            let b = new
                .entries
                .get(new_index)
                .ok_or("lost stored object mark")?;
            if b.id != a.id
                || a.point_m.to_array().map(f32::to_bits) != b.point_m.to_array().map(f32::to_bits)
                || b.radius_m < a.radius_m
            {
                return Err("refusing lost, moved, reordered or shrunk object mark".into());
            }
            grown += u64::from(b.radius_m > a.radius_m);
            old_index += 1;
            new_index += 1;
        }
        while new_index < new.entries.len() && new.entries[new_index].id == id {
            new_index += 1
        }
    }
    let appended = new
        .entries
        .len()
        .checked_sub(old.entries.len())
        .ok_or("lost stored object marks")? as u64;
    let minimum = grown
        .checked_add(appended)
        .ok_or("object revision overflow")?;
    if new.revision - old.revision < minimum || (minimum == 0 && new.revision != old.revision) {
        return Err("object revision inconsistent with monotone marks".into());
    }
    Ok(())
}
/// A stable OS lock belongs to the physical checkpoint directory and slot
/// name, never to the replaceable checkpoint inode. Cooperating app owners
/// must not unlink these tiny sidecars (even after a crash).
fn plain_checkpoint_entry(meta:&fs::Metadata)->bool {
    if meta.file_type().is_symlink(){return false;}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return false;}}
    true
}
fn checkpoint_slot_present(path:&Path)->Result<bool,String>{
    match fs::symlink_metadata(path){
        Ok(m) if plain_checkpoint_entry(&m)&&m.is_file()&&m.len()>0=>Ok(true),
        Ok(_)=>Err("checkpoint slot is empty, redirected or not a regular file".into()),
        Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(false),
        Err(e)=>Err(format!("checkpoint slot metadata unavailable: {e}")),
    }
}
fn canonical_checkpoint_slot(path:&Path)->Result<PathBuf,String>{
    let name=path.file_name().ok_or("checkpoint filename missing")?;
    #[cfg(windows)] if name.to_string_lossy().contains(':')||(name.to_string_lossy().ends_with('.')||name.to_string_lossy().ends_with(' ')){
        return Err("ambiguous Windows checkpoint filename".into());
    }
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||Path::new("."));
    let parent=parent.canonicalize().map_err(|e|format!("checkpoint parent unavailable: {e}"))?;
    let meta=fs::symlink_metadata(&parent).map_err(|e|e.to_string())?;
    if !plain_checkpoint_entry(&meta)||!meta.is_dir(){return Err("checkpoint parent is not a plain directory".into());}
    let slot=parent.join(name);
    if checkpoint_slot_present(&slot)?{
        let resolved=slot.canonicalize().map_err(|e|e.to_string())?;
        if resolved.parent()!=Some(parent.as_path()){return Err("checkpoint slot escaped its canonical directory".into());}
        Ok(resolved)
    }else{Ok(slot)}
}
fn lock_entry_matches(a:&fs::Metadata,b:&fs::Metadata)->bool{
    if !plain_checkpoint_entry(a)||!plain_checkpoint_entry(b)||!a.is_file()||!b.is_file()||a.len()!=0||b.len()!=0{return false;}
    #[cfg(unix)] {use std::os::unix::fs::MetadataExt;if a.dev()!=b.dev()||a.ino()!=b.ino(){return false;}}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if a.creation_time()!=b.creation_time()||a.file_attributes()!=b.file_attributes(){return false;}}
    true
}
struct CheckpointSlotLock{slot:PathBuf,sidecar:PathBuf,file:File}
impl CheckpointSlotLock{
    fn acquire(path:&Path,purpose:&str)->Result<Self,String>{
        let slot=canonical_checkpoint_slot(path)?;
        let mut name=std::ffi::OsString::from(".");name.push(slot.file_name().ok_or("checkpoint filename missing")?);
        name.push(purpose);
        let sidecar=slot.parent().ok_or("checkpoint lock parent missing")?.join(name);
        // Do not open an existing symlink/reparse point or truncate a lock.
        match fs::symlink_metadata(&sidecar){
            Ok(m) if !plain_checkpoint_entry(&m)||!m.is_file()||m.len()!=0=>return Err("checkpoint lock path is not a plain empty file".into()),
            Ok(_)=>{},Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e.to_string()),
        }
        let mut options=OpenOptions::new();options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;
            // No delete-sharing: the stable sidecar cannot be removed or
            // renamed while held. OPEN_REPARSE_POINT rejects redirected reads.
            options.share_mode(0x00000003).custom_flags(0x00200000);
        }
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
        let file=options.open(&sidecar).map_err(|e|format!("checkpoint lock unavailable: {e}"))?;
        file.try_lock().map_err(|_|"checkpoint slot is already held by another game/save writer")?;
        let guard=Self{slot,sidecar,file};guard.check()?;Ok(guard)
    }
    fn check(&self)->Result<(),String>{
        let opened=self.file.metadata().map_err(|e|e.to_string())?;
        let current=fs::symlink_metadata(&self.sidecar).map_err(|e|e.to_string())?;
        if !lock_entry_matches(&opened,&current)||self.sidecar.canonicalize().ok().and_then(|p|p.parent().map(Path::to_owned))!=self.slot.parent().map(Path::to_owned){
            return Err("checkpoint lock path changed while held".into());
        }
        Ok(())
    }
}
/// Real single-owner native slot lifetime. Separate from the brief writer
/// lock so saving an owned slot never attempts to re-lock its own handle.
/// Dropping the owner releases the OS lock without removing the sidecar.
pub(crate) struct CheckpointSlotLease(CheckpointSlotLock);
impl CheckpointSlotLease{
    pub(crate) fn acquire(path:&Path,already_owned:bool)->Result<Self,String>{
        let lease=Self(CheckpointSlotLock::acquire(path,".forest-owner.lock")?);
        lease.check(path,already_owned)?;Ok(lease)
    }
    pub(crate) fn check(&self,path:&Path,already_owned:bool)->Result<(),String>{
        self.0.check()?;
        // The first save changes an absent slot to a real canonical file.
        // Rechecking the same parent/name prevents cross-role lease reuse.
        let current=canonical_checkpoint_slot(path)?;
        // A newly created Windows slot may acquire a canonical spelling
        // different from the absent filename. Compare the resolved original
        // spelling against the exact actual file, not blanket case folding (a
        // Windows directory can itself be case-sensitive).
        let same=current==self.0.slot||already_owned&&checkpoint_slot_present(&self.0.slot)?
            &&self.0.slot.canonicalize().ok().as_deref()==Some(current.as_path());
        if !same||checkpoint_slot_present(&current)?!=already_owned{
            return Err("checkpoint slot path or presence changed while reserved".into());
        }
        Ok(())
    }
}
/// Low-level callers without the native lifetime lease still serialize
/// publication; they do not thereby acquire a session, and this lock cannot
/// merge independent stale histories. A real native owner holds its separate
/// SlotLease from load through teardown. Neither lock covers outside writers
/// that deliberately ignore this cooperative protocol.
fn acquire_checkpoint_writer(path:&Path)->Result<CheckpointSlotLock,String>{
    CheckpointSlotLock::acquire(path,".forest-publish.lock")
}

static TEMP_NONCE: AtomicU64 = AtomicU64::new(0);
struct OwnedTemp(PathBuf);
impl Drop for OwnedTemp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn create_temp(parent: &Path) -> Result<(OwnedTemp, File), io::Error> {
    for _ in 0..32 {
        let nonce = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let p = parent.join(format!(
            ".forest-globe-checkpoint-{}-{ns}-{nonce}.tmp",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => return Ok((OwnedTemp(p), f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve unique checkpoint temporary file",
    ))
}
/// Existing same-destination writes require the one trusted host serializer.
/// Match save.rs: validate before publication, sync unique sibling temp,
/// no-clobber hard link for new slots, OS atomic rename for replacement. Never
/// unlink the previous slot first or overwrite legacy/foreign/corrupt bytes.
pub fn write_global_checkpoint(
    path: &Path,
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
) -> Result<(), String> {
    write_checkpoint_inner(path, context, checkpoint, true)
}

/// The first save of an explicitly new slot is never a successor write.
/// Even an existing valid compatible checkpoint is protected. The same
/// synced sibling temp and atomic no-clobber hard link protect races.
pub fn write_global_checkpoint_new(
    path: &Path,
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
) -> Result<(), String> {
    write_checkpoint_inner(path, context, checkpoint, false)
}

fn write_checkpoint_inner(
    path: &Path,
    context: &CheckpointContext<'_>,
    checkpoint: &GlobalCheckpoint,
    allow_existing: bool,
) -> Result<(), String> {
    explicit_path(path)?;
    restore_global_checkpoint(context, checkpoint, checkpoint.expectation())?;
    let bytes = frame(checkpoint)?;
    publish_validated_checkpoint_bytes(path, &bytes, MAX_FILE_BYTES, allow_existing, |old_bytes| {
        let old = parse(old_bytes)?;
        restore_global_checkpoint(context, &old, checkpoint.expectation())?;
        validate_successor(&old, checkpoint)
    })
}

/// Shared *internal* file primitive only: the owning codec must first fully
/// validate the new checkpoint and use its own complete old-schema restore
/// plus monotone successor guard below. No gameplay or raw spend restore is
/// exposed here. Trusted owner serializer remains mandatory.
pub(crate) fn publish_validated_checkpoint_bytes(
    path:&Path, bytes:&[u8], max_bytes:usize, allow_existing:bool,
    validate_old:impl FnOnce(&[u8])->Result<(),String>,
)->Result<(),String> {
    publish_validated_checkpoint_bytes_for_extension(path,bytes,max_bytes,allow_existing,GLOBAL_CHECKPOINT_EXTENSION,validate_old)
}
// Same bounded atomic file primitive, explicitly chosen codec extension.
// Legacy/extended callers above still use their original extension.
pub(crate) fn publish_validated_checkpoint_bytes_for_extension(
    path:&Path,bytes:&[u8],max_bytes:usize,allow_existing:bool,extension:&str,
    validate_old:impl FnOnce(&[u8])->Result<(),String>,
)->Result<(),String>{
    explicit_path_for_extension(path,extension)?;
    if bytes.is_empty()||bytes.len()>max_bytes {return Err("invalid checkpoint publication bound".into());}
    let publication=acquire_checkpoint_writer(path)?;
    let path=publication.slot.as_path();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let existing = match fs::symlink_metadata(path) {
        Ok(_) if !allow_existing => return Err("new checkpoint slot already exists".into()),
        Ok(m) => {
            if !m.file_type().is_file() || m.file_type().is_symlink() {
                return Err("refusing nonregular checkpoint destination".into());
            }
            let old_bytes = read_checkpoint_bytes_for_extension(path,max_bytes,extension)?;
            validate_old(&old_bytes)?;
            Some(old_bytes)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let (temp, mut file) =
        create_temp(parent).map_err(|e| format!("reserve checkpoint temp: {e}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("write/sync checkpoint temp: {e}"))?;
    drop(file);
    publication.check()?;
    if let Some(old) = existing {
        if read_checkpoint_bytes_for_extension(path,max_bytes,extension)? != old {
            return Err("checkpoint destination changed during atomic write".into());
        }
        fs::rename(&temp.0, path)
            .map_err(|e| format!("atomic checkpoint replacement (old retained on failure): {e}"))?;
    } else {
        fs::hard_link(&temp.0, path)
            .map_err(|e| format!("publish checkpoint without clobber: {e}"))?;
    }
    drop(temp);
    #[cfg(unix)]
    File::open(parent)
        .and_then(|d| d.sync_all())
        .map_err(|e| format!("checkpoint published but parent sync failed: {e}"))?;
    Ok(())
}

/// Explicit streamed slots only. No fallback to a bounded legacy reader
/// and no total-file allocation or arbitrary progress byte ceiling.
pub(crate) fn open_checkpoint_stream_for_extension(path:&Path,extension:&str)->Result<File,String>{
    explicit_path_for_extension(path,extension)?;
    let m=fs::symlink_metadata(path).map_err(|e|format!("{}: {e}",path.display()))?;
    if !m.file_type().is_file()||m.file_type().is_symlink()||m.len()==0{
        return Err("refusing nonregular/empty paged checkpoint source".into());
    }
    File::open(path).map_err(|e|format!("{}: {e}",path.display()))
}
struct StreamDigest<R>{inner:R,len:u64,sum:u64}
impl<R:Read> StreamDigest<R>{
    fn new(inner:R)->Self{Self{inner,len:0,sum:0xcbf2_9ce4_8422_2325}}
    fn identity(&self)->(u64,u64){(self.len,self.sum)}
}
impl<R:Read> Read for StreamDigest<R>{
    fn read(&mut self,buf:&mut[u8])->io::Result<usize>{
        let n=self.inner.read(buf)?;
        self.len=self.len.checked_add(n as u64).ok_or_else(||io::Error::other("paged file length overflow"))?;
        for &b in &buf[..n]{self.sum=(self.sum^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);}
        Ok(n)
    }
}
/// Same trusted single owner/atomic private slot policy, but streaming.
/// The old detached proof consumes its complete file once and hashes that
/// exact sequence during decode. Candidate temp is synced then validated
/// row-by-row against its existing immutable capture; a final bounded-buffer
/// digest guards the unchanged actual previous file before OS replacement.
pub(crate) fn publish_validated_checkpoint_stream_for_extension(
    path:&Path,allow_existing:bool,extension:&str,
    validate_old:impl FnOnce(&mut dyn Read)->Result<(),String>,
    write:impl FnOnce(&mut dyn Write)->Result<(),String>,
    verify:impl FnOnce(&mut dyn Read)->Result<(),String>,
)->Result<(),String>{
    explicit_path_for_extension(path,extension)?;
    let publication=acquire_checkpoint_writer(path)?;
    let path=publication.slot.as_path();
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||Path::new("."));
    let old=match fs::symlink_metadata(path){
        Ok(_)if !allow_existing=>return Err("new paged checkpoint slot already exists".into()),
        Ok(_)=>{
            let mut reader=StreamDigest::new(open_checkpoint_stream_for_extension(path,extension)?);
            validate_old(&mut reader)?;
            if reader.read(&mut[0;1]).map_err(|e|e.to_string())?!=0{return Err("trailing old paged checkpoint".into());}
            Some(reader.identity())
        },
        Err(e)if e.kind()==io::ErrorKind::NotFound=>None,
        Err(e)=>return Err(e.to_string()),
    };
    let (temp,mut file)=create_temp(parent).map_err(|e|format!("reserve paged checkpoint temp: {e}"))?;
    write(&mut file)?;file.sync_all().map_err(|e|format!("sync paged checkpoint temp: {e}"))?;
    drop(file);
    {
        let mut readback=File::open(&temp.0).map_err(|e|e.to_string())?;
        verify(&mut readback)?;
        if readback.read(&mut[0;1]).map_err(|e|e.to_string())?!=0{return Err("trailing candidate paged checkpoint".into());}
    }
    publication.check()?;
    if let Some(old)=old{
        let mut current=StreamDigest::new(open_checkpoint_stream_for_extension(path,extension)?);
        io::copy(&mut current,&mut io::sink()).map_err(|e|e.to_string())?;
        if current.identity()!=old{return Err("paged checkpoint destination changed during atomic write".into());}
        drop(current);
        fs::rename(&temp.0,path).map_err(|e|format!("atomic paged checkpoint replacement (old retained on failure): {e}"))?;
    }else{
        fs::hard_link(&temp.0,path).map_err(|e|format!("publish paged checkpoint without clobber: {e}"))?;
    }
    drop(temp);
    #[cfg(unix)]
    File::open(parent).and_then(|d|d.sync_all()).map_err(|e|format!("paged checkpoint published but parent sync failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_story_adapter::GlobalStoryView,
        layout::ForestLayoutSettings,
        progression::{VillageMilestone, VillageStatus},
        replica::{AuthorizedThaw, CommandId, FrostGuest, HostResult},
        terrain::ForestTerrain,
        thaw::FINE_FACE_RESOLUTION,
    };
    use bevy::math::DVec3;
    use std::sync::OnceLock;
    const R: f64 = 2000.;
    #[test]
    fn successor_ledgers_match_membership_oracle_without_prefix_assumptions() {
        use crate::progression::{AreaUnits, EarnedReward, RewardKey, VillageProgress};
        let village = |i, a| VillageProgress { id: i, thawed_area: AreaUnits(a) };
        let row = |id| EarnedReward {
            key: RewardKey::VillageMilestone { village: id, milestone: 1 },
            amount: 10 + u64::from(id),
        };
        let old = [village(0, 3), village(1, 0), village(2, 4)];
        let new = [village(0, 3), village(1, 1), village(2, 6)];
        // All canonical subsets, including grants inserted before/between old rows.
        let subset = |mask: u32| (0..5).filter(|i| mask & (1u32 << *i) != 0).map(row).collect::<Vec<_>>();
        for before in 0..32 {
            let from = subset(before);
            for after in 0..32 {
                let to = subset(after);
                assert_eq!(keeps_progression_rows(&old, &from, &new, &to),
                    from.iter().all(|earned| to.contains(earned)));
            }
        }
        let mut changed = row(2);
        changed.amount += 1;
        assert!(!keeps_progression_rows(&old, &[row(2)], &new, &[changed]));
        assert!(!keeps_progression_rows(&old, &[], &new[..2], &[]));
        assert!(!keeps_progression_rows(&old, &[], &[new[0], new[1], village(2, 3)], &[]));
        assert!(!keeps_progression_rows(&old, &[], &[new[0], new[1], village(3, 6)], &[]));
        assert!(!keeps_progression_rows(&[old[0], old[0]], &[], &[new[0], new[0]], &[]));
        assert!(!keeps_progression_rows(&[old[2], old[0]], &[], &[new[2], new[0]], &[]));
        assert!(!keeps_progression_rows(&old, &[row(1), row(1)], &new, &[row(1)]));
        assert!(!keeps_progression_rows(&old, &[row(2), row(1)], &new, &[row(1), row(2)]));
        assert!(!keeps_progression_rows(&old, &[], &new, &[row(2), row(1)]));
        assert!(!keeps_progression_rows(&old, &[], &new, &[row(1), row(1)]));
    }

    fn world() -> &'static (ForestLayout, GlobalSaveProfile, StorySettings) {
        static WORLD: OnceLock<(ForestLayout, GlobalSaveProfile, StorySettings)> = OnceLock::new();
        WORLD.get_or_init(|| {
            let terrain = ForestTerrain::new(42, R).unwrap();
            let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
            let profile =
                global_save_adapter::global_save_profile(&terrain, &layout, 0.15).unwrap();
            // Explicit test-only rules, no production defaults/bonus payout.
            let settings = StorySettings {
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
            };
            (layout, profile, settings)
        })
    }
    fn assets() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
    }
    fn context(asset_root: &Path) -> CheckpointContext<'_> {
        let (layout, profile, story_settings) = world();
        CheckpointContext {
            profile,
            layout,
            story_settings,
            asset_root,
            sandbox: false,
        }
    }
    fn fresh() -> FrostSurface {
        FrostSurface::new(R, FINE_FACE_RESOLUTION).unwrap()
    }
    fn home() -> crate::layout::VillageAnchor {
        *world().0.villages().iter().find(|v| v.is_homebase).unwrap()
    }
    fn new_host(
        ctx: &CheckpointContext<'_>,
        epoch: u64,
    ) -> (FrostHost, ForestEconomy, GlobalStoryAdapter, WorldIdentity) {
        let eco = ForestEconomy::load(ctx.asset_root, false).unwrap();
        let world = WorldIdentity {
            epoch,
            profile: global_checkpoint_network_profile(ctx.profile, &eco, ctx.story_settings)
                .unwrap(),
        };
        let frost = fresh();
        let story = GlobalStoryAdapter::new(ctx.layout, &frost, ctx.story_settings).unwrap();
        let mut host = FrostHost::new(world, frost).unwrap();
        host.authorize_session(1, 1).unwrap();
        host.authorize_session(2, 1).unwrap();
        (host, eco, story, world)
    }
    fn apply(
        host: &mut FrostHost,
        eco: &mut ForestEconomy,
        story: &mut GlobalStoryAdapter,
        cmd: AuthorizedThaw,
    ) -> f64 {
        // Actual already-integrated host opt-in before witness, not a
        // reconstructed synthetic prior state. Only its once-takeable paid
        // AreaReceipt may change the existing canonical wallet.
        let (result, before) = host.apply_with_before(cmd).unwrap();
        match result {
            HostResult::Accepted { delta, receipt } => {
                let a = receipt.map_or(0., |r| {
                    assert_eq!(r.world(), delta.world);
                    assert_eq!(r.sequence(), delta.sequence);
                    let a = r.into_area_m2();
                    eco.record_area(a);
                    a
                });
                assert_eq!(host.area_m2().to_bits(), eco.area().to_bits());
                let out = story
                    .accept_host_delta_with_frontier(
                        delta.sequence,
                        host.surface(),
                        &delta.frost,
                        &before.expect("real exact host before witness"),
                        eco.area(),
                    )
                    .unwrap();
                assert_eq!(out.authority_new_area_m2.to_bits(), a.to_bits());
                story.validate_confirmed_area(eco.area()).unwrap();
                a
            }
            HostResult::Duplicate { .. } => {
                assert!(before.is_none());
                0.
            }
        }
    }
    fn command(
        eco: &mut ForestEconomy,
        world: WorldIdentity,
        peer: u64,
        session: u64,
        sequence: u64,
        center: DVec3,
    ) -> AuthorizedThaw {
        let pulse = eco.tick_heat(1., true, true)[0];
        AuthorizedThaw {
            world,
            id: CommandId {
                peer,
                session,
                sequence,
            },
            center,
            radius_m: f64::from(pulse.radius_m),
            budget_m2: pulse.budget_m2,
        }
    }
    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "E249-global-checkpoint-{}-{}",
                std::process::id(),
                TEMP_NONCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn slot(&self) -> PathBuf {
            self.0.join("world.forest-globe-checkpoint")
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            for name in [
                "world.forest-globe-checkpoint",
                "legacy.forest-globe",
                "foreign.forest-globe-checkpoint",
                "corrupt.forest-globe-checkpoint",
                "actual.paged-ground-regression",
                ".world.forest-globe-checkpoint.forest-publish.lock",
                ".world.forest-globe-checkpoint.forest-owner.lock",
                ".foreign.forest-globe-checkpoint.forest-publish.lock",
                ".corrupt.forest-globe-checkpoint.forest-publish.lock",
                ".actual.paged-ground-regression.forest-publish.lock",
                ".actual.paged-ground-regression.forest-owner.lock",
            ] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn real_slot_lifetime_excludes_second_owner_and_can_save_then_reopen(){
        let root=TempRoot::new();let path=root.slot();
        let lease=CheckpointSlotLease::acquire(&path,false).unwrap();
        assert!(CheckpointSlotLease::acquire(&path,false).is_err());
        assert!(CheckpointSlotLease::acquire(&path,true).is_err());
        assert!(lease.check(&root.0.join("foreign.forest-globe-checkpoint"),false).is_err());
        lease.check(&path,false).unwrap();
        // Hold the real lifetime lock while the actual separate publisher
        // creates the first slot; a reentrant same-lock design deadlocks.
        publish_validated_checkpoint_bytes(&path,b"first",64,false,|_|Ok(())).unwrap();
        lease.check(&path,true).unwrap();
        assert!(lease.check(&path,false).is_err());
        assert!(CheckpointSlotLease::acquire(&path,true).is_err());
        let sidecar=lease.0.sidecar.clone();drop(lease);
        assert!(sidecar.is_file()); // never unlink stable runtime lock
        let reopened=CheckpointSlotLease::acquire(&path,true).unwrap();
        reopened.check(&path,true).unwrap();
        drop(reopened);
    }
    #[test]
    fn stream_publication_lock_excludes_competitor_before_reading_old_file(){
        use std::{sync::mpsc,thread};
        let root=TempRoot::new();let path=root.0.join("actual.paged-ground-regression");
        fs::write(&path,b"old").unwrap();
        let (entered_tx,entered_rx)=mpsc::channel();let (release_tx,release_rx)=mpsc::channel();
        let first=path.clone();
        let t=thread::spawn(move||publish_validated_checkpoint_stream_for_extension(&first,true,"paged-ground-regression",|r|{
            let mut old=Vec::new();r.read_to_end(&mut old).map_err(|e|e.to_string())?;
            if old!=b"old"{return Err("unexpected original".into());}
            entered_tx.send(()).map_err(|e|e.to_string())?;
            release_rx.recv().map_err(|e|e.to_string())
        },|w|w.write_all(b"first").map_err(|e|e.to_string()),|r|{
            let mut v=Vec::new();r.read_to_end(&mut v).map_err(|e|e.to_string())?;
            if v==b"first"{Ok(())}else{Err("candidate mismatch".into())}
        }));
        // Fail quickly rather than hang this test if the owner can't start.
        entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let competitor=publish_validated_checkpoint_stream_for_extension(&path,true,"paged-ground-regression",|_|panic!("competing verifier ran before acquiring lock"),|_|Ok(()),|_|Ok(()));
        assert!(competitor.is_err());
        assert_eq!(fs::read(&path).unwrap(),b"old");
        release_tx.send(()).unwrap();t.join().unwrap().unwrap();
        assert_eq!(fs::read(&path).unwrap(),b"first");
        // A second old-based write cannot act as if it still read the old
        // file after the first commit. This callback mimics exact successor
        // validation, not a bypass of the real game's typed codec.
        assert!(publish_validated_checkpoint_stream_for_extension(&path,true,"paged-ground-regression",|r|{
            let mut v=Vec::new();r.read_to_end(&mut v).map_err(|e|e.to_string())?;
            if v==b"old"{Ok(())}else{Err("stale source".into())}
        },|_|Ok(()),|_|Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"first");
    }
    #[test]
    fn new_paged_stream_publication_no_clobber_failed_seal_keeps_old(){
        let root=TempRoot::new();
        let path=root.0.join("actual.paged-ground-regression");
        let surface=FrostSurface::new_compact(6250.,1_048_576).unwrap();
        let binding=crate::thaw::PagedFrostBinding{epoch:3,profile:7,source:0,paid_value_bits:0,paid_correction_bits:0};
        let write=|w:&mut dyn Write|crate::thaw::write_paged_frost(w,&surface,binding);
        let verify=|r:&mut dyn Read|crate::thaw::verify_paged_frost_against(r,binding,&surface);
        publish_validated_checkpoint_stream_for_extension(&path,false,"paged-ground-regression",verify,write,verify).unwrap();
        let old=fs::read(&path).unwrap();
        assert!(publish_validated_checkpoint_stream_for_extension(&path,false,"paged-ground-regression",verify,write,verify).is_err());
        assert!(publish_validated_checkpoint_stream_for_extension(&path,true,"paged-ground-regression",verify,
            |w|w.write_all(b"truncated").map_err(|e|e.to_string()),verify).is_err());
        assert_eq!(fs::read(&path).unwrap(),old);
        publish_validated_checkpoint_stream_for_extension(&path,true,"paged-ground-regression",verify,write,verify).unwrap();
        assert_eq!(fs::read(&path).unwrap(),old);
        assert!(open_checkpoint_stream_for_extension(&path,GLOBAL_CHECKPOINT_EXTENSION).is_err());
    }
    #[test]
    fn actual_authority_paid_upgrade_story_single_checkpoint_and_rejoin() {
        let assets = assets();
        let ctx = context(&assets);
        let home = home();
        let (mut host, mut eco, mut story, identity) = new_host(&ctx, 101);
        let root = TempRoot::new();
        let mut old = None;
        let mut last = None;
        let mut peer_seq = [0u64; 2];
        for i in 0..31 {
            let peer = (i % 2) + 1;
            let index = peer as usize - 1;
            peer_seq[index] += 1;
            let d = (home.direction + home.access_heading * (i as f64 * 0.2 / R)).normalize();
            let cmd = command(&mut eco, identity, peer, 1, peer_seq[index], d);
            let paid = apply(&mut host, &mut eco, &mut story, cmd);
            assert!((0.0099..=0.01).contains(&paid));
            if i == 0 {
                let cp = capture_global_checkpoint(
                    &ctx,
                    host.surface(),
                    &eco,
                    &story,
                    Some(&host.snapshot()),
                )
                .unwrap();
                write_global_checkpoint(&root.slot(), &ctx, &cp).unwrap();
                old = Some(cp);
            }
            last = Some(cmd);
        }
        let before_purchase =
            capture_global_checkpoint(&ctx, host.surface(), &eco, &story, Some(&host.snapshot()))
                .unwrap();
        assert_eq!(eco.purchase(1), Ok(true));
        assert!(eco.select(1));
        assert_eq!(host.sequence(), 31);
        assert_eq!(story.last_source_sequence(), 31);
        assert_eq!(
            story.village(home.id.0).unwrap().progress.status,
            VillageStatus::Habitable
        );
        let original_host = host.snapshot();
        let original_wallet = eco.balance();
        let checkpoint =
            capture_global_checkpoint(&ctx, host.surface(), &eco, &story, Some(&original_host))
                .unwrap();
        let encoded = encode_global_checkpoint(&checkpoint).unwrap();
        assert_eq!(&encoded[..8], &GLOBAL_CHECKPOINT_MAGIC);
        let payload = &encoded[HEADER_LEN..];
        let f = u64_at(payload, 16) as usize;
        let s = u64_at(payload, 24) as usize;
        let n = u64_at(payload, 32) as usize;
        assert_eq!(f, save::encode(checkpoint.forest()).unwrap().len());
        assert_eq!(s, postcard::to_stdvec(checkpoint.story()).unwrap().len());
        assert_eq!(
            n,
            postcard::to_stdvec(checkpoint.network().unwrap())
                .unwrap()
                .len()
        );
        assert_eq!(encoded.len(), HEADER_LEN + CHUNK_HEADER_LEN + f + s + n);
        assert!(
            n < 128,
            "frontier should contain metadata only, not a frost or wallet copy"
        );
        assert_eq!(parse(&encoded).unwrap(), checkpoint);
        write_global_checkpoint(&root.slot(), &ctx, &checkpoint).unwrap();
        assert_eq!(fs::read(root.slot()).unwrap(), encoded);
        // Same sequence, but a paid upgrade was committed: neither a stale
        // purchase-only snapshot nor an older peer frontier may replace it.
        assert_eq!(
            before_purchase.source_sequence(),
            checkpoint.source_sequence()
        );
        assert!(write_global_checkpoint(&root.slot(), &ctx, &before_purchase).is_err());
        let mut rolled_peer = checkpoint.clone();
        rolled_peer.network.as_mut().unwrap().peers[0].sequence -= 1;
        assert!(write_global_checkpoint(&root.slot(), &ctx, &rolled_peer).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), encoded);
        let stale_path = root.0.join("foreign.forest-globe-checkpoint");
        fs::write(&stale_path, frame(&before_purchase).unwrap()).unwrap();
        assert!(load_global_checkpoint_successor(&stale_path, &ctx, &checkpoint).is_err());

        let mut loaded = load_global_checkpoint(
            &root.slot(),
            &ctx,
            CheckpointExpectation::host(Some(identity), 31),
        )
        .unwrap();
        assert_eq!(
            loaded.economy.balance().to_bits(),
            original_wallet.to_bits()
        );
        assert_eq!(loaded.economy.area().to_bits(), eco.area().to_bits());
        assert_eq!(loaded.economy.selected().id, eco.selected().id);
        assert_eq!(loaded.economy.persistence_terms(), eco.persistence_terms());
        assert_eq!(loaded.economy.purchase(1), Ok(false));
        assert_eq!(loaded.story.hud(home.direction), story.hud(home.direction));
        assert_eq!(loaded.authority.replica_snapshot().unwrap(), original_host);
        let guest = FrostGuest::join(loaded.authority.replica_snapshot().unwrap()).unwrap();
        let guest_story = GlobalStoryView::from_host_snapshot(
            ctx.layout,
            guest.surface(),
            ctx.story_settings,
            checkpoint.story().clone(),
        )
        .unwrap();
        assert_eq!(guest.sequence(), 31);
        assert_eq!(guest_story.last_source_sequence(), 31);
        assert_eq!(
            guest_story.hud(home.direction),
            loaded.story.hud(home.direction)
        );
        let recaptured = capture_global_checkpoint(
            &ctx,
            loaded.authority.surface(),
            &loaded.economy,
            &loaded.story,
            loaded.authority.replica_snapshot().as_ref(),
        )
        .unwrap();
        assert_eq!(encode_global_checkpoint(&recaptured).unwrap(), encoded);
        // Loading an older trusted-frontier checkpoint is refused; older slot
        // replacement cannot undo the upgrade, thaw, story or peer frontier.
        let old = old.unwrap();
        assert!(
            decode_global_checkpoint(
                &encode_global_checkpoint(&old).unwrap(),
                &ctx,
                CheckpointExpectation::host(Some(identity), 31)
            )
            .is_err()
        );
        assert!(write_global_checkpoint(&root.slot(), &ctx, &old).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), encoded);
        assert!(load_global_checkpoint(&root.slot(), &ctx, CheckpointExpectation::solo()).is_err());
        assert!(
            load_global_checkpoint(
                &root.slot(),
                &ctx,
                CheckpointExpectation::host(
                    Some(WorldIdentity {
                        epoch: 102,
                        ..identity
                    }),
                    0
                )
            )
            .is_err()
        );
        let LoadedAuthority::Host(mut restored) = loaded.authority else {
            panic!("host expected")
        };
        let last = last.unwrap();
        assert_eq!(
            apply(&mut restored, &mut loaded.economy, &mut loaded.story, last),
            0.
        );
        assert_eq!(restored.sequence(), 31);
        assert_eq!(
            loaded.economy.balance().to_bits(),
            original_wallet.to_bits()
        );
        // Reconnect as a new authorized session: the exact previous cap
        // earned once, a new accepted empty receipt moves only the frontier.
        let peer = last.id.peer;
        restored.authorize_session(peer, 2).unwrap();
        assert!(loaded.economy.select(0)); // actual original Atem, same cap
        // The existing restore deliberately imposes a full cooldown. Confirm
        // idle time rather than manufacturing a receipt at its boundary.
        assert!(loaded.economy.tick_heat(1., false, true).is_empty());
        let repeat = command(&mut loaded.economy, identity, peer, 2, 1, last.center);
        assert_eq!(
            apply(
                &mut restored,
                &mut loaded.economy,
                &mut loaded.story,
                repeat
            ),
            0.
        );
        assert_eq!(restored.sequence(), 32);
        assert_eq!(loaded.story.last_source_sequence(), 32);
        assert_eq!(
            loaded.economy.balance().to_bits(),
            original_wallet.to_bits()
        );
        let resumed = capture_global_checkpoint(
            &ctx,
            restored.surface(),
            &loaded.economy,
            &loaded.story,
            Some(&restored.snapshot()),
        )
        .unwrap();
        write_global_checkpoint(&root.slot(), &ctx, &resumed).unwrap();
        assert!(write_global_checkpoint(&root.slot(), &ctx, &checkpoint).is_err());
        fs::write(
            root.0.join("legacy.forest-globe"),
            save::encode(checkpoint.forest()).unwrap(),
        )
        .unwrap();
        let legacy = fs::read(root.0.join("legacy.forest-globe")).unwrap();
        assert!(
            write_global_checkpoint(&root.0.join("legacy.forest-globe"), &ctx, &resumed).is_err()
        );
        assert_eq!(
            fs::read(root.0.join("legacy.forest-globe")).unwrap(),
            legacy
        );
        println!(
            "E249_CHECKPOINT_REAL_HOST village={} sequence={} paid_m2={:.9} balance={:.9} selected={} forest_bytes={f} story_bytes={s} network_metadata_bytes={n} duplicate_zero=true exact_rejoin=true rollback_refused=true",
            home.id.0,
            restored.sequence(),
            eco.area(),
            original_wallet,
            eco.selected().id
        );
    }

    #[test]
    fn rejects_wrong_world_equal_area_story_and_corrupt_frames_and_preserves_solo() {
        let assets = assets();
        let ctx = context(&assets);
        let home = home();
        // Antipodal real host pulses are equal physical area (within the
        // canonical numerical bound) but a completely different region.
        let one = |direction: DVec3| {
            let (mut host, mut eco, mut story, identity) = new_host(&ctx, 201);
            let cmd = command(&mut eco, identity, 1, 1, 1, direction);
            apply(&mut host, &mut eco, &mut story, cmd);
            capture_global_checkpoint(&ctx, host.surface(), &eco, &story, Some(&host.snapshot()))
                .unwrap()
        };
        let a = one(home.direction);
        let b = one(-home.direction);
        assert!((a.forest.wallet.paid_area_m2 - b.forest.wallet.paid_area_m2).abs() < 2e-6);
        assert_ne!(a.forest.frost, b.forest.frost);
        let mut mixed = a.clone();
        mixed.story = b.story.clone();
        let frost = a.forest.restore_frost().unwrap();
        let err = validate_story_regions(&ctx, &mixed.forest, &mixed.story, &frost).unwrap_err();
        assert!(err.contains("physical story region differs"), "{err}");
        let expect = CheckpointExpectation::host(Some(a.network.as_ref().unwrap().world), 1);
        assert!(decode_global_checkpoint(&frame(&mixed).unwrap(), &ctx, expect).is_err());
        let mut wrong = a.clone();
        wrong.source_sequence = 2;
        assert!(decode_global_checkpoint(&frame(&wrong).unwrap(), &ctx, expect).is_err());
        let mut wrong = a.clone();
        wrong.network.as_mut().unwrap().sequence = 2;
        assert!(decode_global_checkpoint(&frame(&wrong).unwrap(), &ctx, expect).is_err());
        let mut wrong = a.clone();
        wrong.network.as_mut().unwrap().world.profile ^= 1;
        assert!(
            decode_global_checkpoint(
                &frame(&wrong).unwrap(),
                &ctx,
                CheckpointExpectation::host(None, 0)
            )
            .is_err()
        );
        let mut wrong = a.clone();
        wrong.network.as_mut().unwrap().peers[0].sequence = 2;
        assert!(decode_global_checkpoint(&frame(&wrong).unwrap(), &ctx, expect).is_err());
        let mut wrong = a.clone();
        wrong.authority_profile ^= 1;
        assert!(decode_global_checkpoint(&frame(&wrong).unwrap(), &ctx, expect).is_err());
        let raw = frame(&a).unwrap();
        let mut corrupt = raw.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 1;
        assert!(decode_global_checkpoint(&corrupt, &ctx, expect).is_err());
        assert!(decode_global_checkpoint(&raw[..raw.len() - 1], &ctx, expect).is_err());
        let mut bad = raw.clone();
        bad[8..10].copy_from_slice(&0u16.to_le_bytes());
        assert!(decode_global_checkpoint(&bad, &ctx, expect).is_err());
        let mut bad = raw.clone();
        bad[10..18].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode_global_checkpoint(&bad, &ctx, expect).is_err());
        let mut bad = raw.clone();
        bad[HEADER_LEN + 16..HEADER_LEN + 24].copy_from_slice(&u64::MAX.to_le_bytes());
        let sum = checksum(&bad[HEADER_LEN..]);
        bad[18..26].copy_from_slice(&sum.to_le_bytes());
        assert!(decode_global_checkpoint(&bad, &ctx, expect).is_err());
        assert!(
            decode_global_checkpoint(&save::encode(a.forest()).unwrap(), &ctx, expect).is_err()
        );
        let root = TempRoot::new();
        let invalid = root.0.join("corrupt.forest-globe-checkpoint");
        fs::write(&invalid, &corrupt).unwrap();
        assert!(write_global_checkpoint(&invalid, &ctx, &a).is_err());
        assert_eq!(fs::read(&invalid).unwrap(), corrupt);
        let foreign = root.0.join("foreign.forest-globe-checkpoint");
        let legacy = save::encode(a.forest()).unwrap();
        fs::write(&foreign, &legacy).unwrap();
        assert!(write_global_checkpoint(&foreign, &ctx, &a).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), legacy);
        // Actual independent solo capture: no invented network sequence,
        // still exact real frost/economy/story; mode cannot become a host
        // checkpoint without explicit fresh authority policy/migration.
        let mut frost = fresh();
        let mut eco = ForestEconomy::load(ctx.asset_root, false).unwrap();
        let mut story = GlobalStoryAdapter::new(ctx.layout, &frost, ctx.story_settings).unwrap();
        let p = eco.tick_heat(1., true, true)[0];
        let (d, before) = frost
            .apply_budgeted_disc_with_before(home.direction, f64::from(p.radius_m), p.budget_m2)
            .unwrap();
        eco.record_area(d.newly_thawed_m2);
        story
            .accept_host_delta_with_frontier(1, &frost, &d, &before, eco.area())
            .unwrap();
        let solo = capture_global_checkpoint(&ctx, &frost, &eco, &story, None).unwrap();
        assert!(solo.network().is_none());
        let bytes = frame(&solo).unwrap();
        assert_eq!(u64_at(&bytes[HEADER_LEN..], 32), 0);
        let loaded = decode_global_checkpoint(&bytes, &ctx, CheckpointExpectation::solo()).unwrap();
        assert!(matches!(loaded.authority, LoadedAuthority::Solo(_)));
        assert_eq!(loaded.story.hud(home.direction), story.hud(home.direction));
        assert!(decode_global_checkpoint(&bytes, &ctx, expect).is_err());
        println!(
            "E249_CHECKPOINT_FAIL_CLOSED equal_area_different_region=true wrong_epoch_profile_sequence_peer=true legacy_refused=true malformed_bounds_crc=true standalone_solo=true"
        );
    }
    #[test]
    fn actual_seeded_roof_tree_marks_atomic_v1_v2_story_and_host_frontier() {
        use crate::{
            global_decor_render::{building_paths, nature_path, nature_species},
            global_decor_stream::DecorLod,
            global_object_frost::{ObjectFrostSite, ObjectSurface},
            layout::VegetationKind,
        };
        use bevy::{gltf::gltf, math::Vec3, prelude::Mat4};
        let assets = assets();
        let geometry = std::env::var_os("FOREST_OBJECT_MARK_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| assets.clone());
        let ctx = context(&assets);
        let terrain = ForestTerrain::new(42, R).unwrap();
        let h = home();
        let building = place_village(ctx.layout, &terrain, h.id)
            .unwrap()
            .buildings
            .into_iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap();
        let right = h.direction.cross(h.access_heading).normalize();
        let tree = [-0.08, -0.04, 0., 0.04, 0.08]
            .into_iter()
            .flat_map(|x| {
                [-0.08, -0.04, 0., 0.04, 0.08]
                    .into_iter()
                    .map(move |y| (h.direction + h.access_heading * x + right * y).normalize())
            })
            .find_map(|q| {
                ctx.layout
                    .vegetation_for_cell(&terrain, ctx.layout.cell_for(q).unwrap())
                    .into_iter()
                    .find(|v| {
                        matches!(
                            v.kind,
                            VegetationKind::Conifer
                                | VegetationKind::Broadleaf
                                | VegetationKind::Birch
                        )
                    })
            })
            .unwrap();
        // These are actual authored surface points of actual seeded stable ids,
        // not arbitrary entity ids. Marks here are a checkpoint fixture, not a
        // new heat/contact action: the E245 contact gate already owns that test.
        let model_point = |path: PathBuf, roof: bool| {
            let glb = gltf::Gltf::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // The canonical original bank groups bark and foliage primitives in
            // one mesh node (e.g. Canopy); its MATERIAL, not the node name,
            // identifies the actual leaf/needle surface. Roof snow has its own
            // exact authored node and material. Do not select a bark primitive
            // or fall back to an arbitrary mesh when the contract is missing.
            let (node, primitive) = glb
                .nodes()
                .find_map(|node| {
                    if roof && !node.name().is_some_and(|s| s.starts_with("Frost_Dach_")) {
                        return None;
                    }
                    let primitive = node.mesh()?.primitives().find(|p| {
                        p.mode() == gltf::mesh::Mode::Triangles
                            && p.material().name().is_some_and(|name| {
                                if roof {
                                    name == "Snow"
                                } else {
                                    name.starts_with("needle_")
                                        || matches!(name, "birch_leaf" | "oak_leaf" | "willow_leaf")
                                }
                            })
                    })?;
                    Some((node, primitive))
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{}: no authored {} triangle primitive (roof Snow or crown leaf/needle material)",
                        path.display(),
                        if roof { "roof" } else { "crown" }
                    )
                });
            let mut mat = Mat4::from_cols_array_2d(&node.transform().matrix());
            let mut index = node.index();
            while let Some(parent) = glb
                .nodes()
                .find(|candidate| candidate.children().any(|child| child.index() == index))
            {
                mat = Mat4::from_cols_array_2d(&parent.transform().matrix()) * mat;
                index = parent.index();
            }
            // Use an actual indexed triangle vertex (or vertex 0 for an
            // unindexed triangle list), transformed through the full hierarchy.
            let reader = primitive.reader(|_| glb.blob.as_deref());
            let vertex = reader
                .read_indices()
                .map(|indices| {
                    indices.into_u32().next().unwrap_or_else(|| {
                        panic!("{}: authored triangle primitive has no indices", path.display())
                    }) as usize
                })
                .unwrap_or(0);
            let position = reader
                .read_positions()
                .and_then(|mut positions| positions.nth(vertex))
                .unwrap_or_else(|| {
                    panic!("{}: authored triangle vertex {vertex} missing", path.display())
                });
            let point = mat.transform_point3(Vec3::from_array(position));
            assert!(point.is_finite(), "{}: non-finite authored vertex", path.display());
            println!(
                "E249_CHECKPOINT_AUTHORED_POINT path={} node={} material={} primitive={} vertex={} point={point:?}",
                path.display(),
                node.name().unwrap_or("<unnamed>"),
                primitive.material().name().unwrap(),
                primitive.index(),
                vertex,
            );
            point
        };
        let roof = model_point(
            geometry.join(building_paths(building.model, DecorLod::Lod0).1),
            true,
        );
        let crown = model_point(geometry.join(nature_path(&tree, DecorLod::Lod0)), false);
        let tree_id = DecorId::Vegetation(tree.id);
        let roof_id = DecorId::Building(building.id);
        let entries = vec![
            ObjectMarkEntry {
                id: tree_id,
                point_m: crown * (tree.scale_hint as f32).min(nature_species(&tree).scale_cap),
                radius_m: 0.2,
            },
            ObjectMarkEntry {
                id: roof_id,
                point_m: roof,
                radius_m: 0.3,
            },
        ];
        let snapshot = ObjectMarkSnapshot {
            revision: 2,
            entries,
        };
        let marks = restore_objects(ctx.layout, &terrain, Some(&snapshot)).unwrap();
        let (mut host, mut eco, mut story, identity) = new_host(&ctx, 883);
        let cmd = command(&mut eco, identity, 1, 1, 1, h.direction);
        assert!(apply(&mut host, &mut eco, &mut story, cmd) > 0.);
        let capture = |objects: &GlobalObjectMarks| {
            capture_global_checkpoint_with_objects(
                &ctx,
                host.surface(),
                &eco,
                &story,
                Some(&host.snapshot()),
                objects,
            )
            .unwrap()
        };
        let v1 =
            capture_global_checkpoint(&ctx, host.surface(), &eco, &story, Some(&host.snapshot()))
                .unwrap();
        let oldbytes = frame(&v1).unwrap();
        assert_eq!(u16::from_le_bytes(oldbytes[8..10].try_into().unwrap()), 1);
        assert_eq!(
            frame(&capture(&GlobalObjectMarks::default())).unwrap(),
            oldbytes
        );
        let expectation = CheckpointExpectation::host(Some(identity), 1);
        let loaded = decode_global_checkpoint(&oldbytes, &ctx, expectation).unwrap();
        assert_eq!(loaded.object_marks.snapshot().revision, 0);
        assert!(loaded.object_marks.snapshot().entries.is_empty());
        let v2 = capture(&marks);
        let bytes = frame(&v2).unwrap();
        assert_eq!(u16::from_le_bytes(bytes[8..10].try_into().unwrap()), 2);
        assert_eq!(parse(&bytes).unwrap(), v2);
        let loaded = decode_global_checkpoint(&bytes, &ctx, expectation).unwrap();
        assert_eq!(loaded.object_marks.snapshot(), snapshot);
        assert_eq!(
            loaded.authority.replica_snapshot().unwrap(),
            host.snapshot()
        );
        assert_eq!(loaded.economy.area().to_bits(), eco.area().to_bits());
        assert_eq!(
            loaded
                .story
                .checkpoint(loaded.authority.surface(), loaded.economy.area())
                .unwrap(),
            *v1.story()
        );
        for entry in &snapshot.entries {
            let site = ObjectFrostSite {
                id: entry.id,
                surface: if entry.id == roof_id {
                    ObjectSurface::BuildingShell
                } else {
                    ObjectSurface::VegetationSnow
                },
                model_point: entry.point_m.as_dvec3(),
                object_point_m: entry.point_m,
                body_point: DVec3::ZERO,
            };
            assert_eq!(loaded.object_marks.coverage_at(&site), Some(0.));
            assert_eq!(
                loaded.object_marks.coverage_at(&ObjectFrostSite {
                    object_point_m: entry.point_m + Vec3::Y,
                    ..site
                }),
                Some(1.)
            );
        }
        let root = TempRoot::new();
        let path = root.slot();
        write_global_checkpoint_new(&path, &ctx, &v1).unwrap();
        let initial_bytes = fs::read(&path).unwrap();
        // An explicitly new world must not replace an already compatible slot,
        // even when normal successor validation would accept the write.
        assert!(write_global_checkpoint_new(&path, &ctx, &v2).is_err());
        assert_eq!(fs::read(&path).unwrap(), initial_bytes);
        write_global_checkpoint(&path, &ctx, &v2).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let mut grown = snapshot.clone();
        grown.revision += 1;
        grown.entries[1].radius_m += 0.1;
        let next = capture(&restore_objects(ctx.layout, &terrain, Some(&grown)).unwrap());
        write_global_checkpoint(&path, &ctx, &next).unwrap();
        assert_eq!(
            load_global_checkpoint_successor(&path, &ctx, &v2)
                .unwrap()
                .object_marks
                .snapshot(),
            grown
        );
        let retained = fs::read(&path).unwrap();
        assert!(write_global_checkpoint(&path, &ctx, &v2).is_err());
        assert!(write_global_checkpoint(&path, &ctx, &v1).is_err());
        let mut moved = next.clone();
        moved.object_marks.as_mut().unwrap().revision += 1;
        moved.object_marks.as_mut().unwrap().entries[0].point_m.x += 0.1;
        assert!(write_global_checkpoint(&path, &ctx, &moved).is_err());
        assert_eq!(fs::read(&path).unwrap(), retained);
        let mut invalid = v2.clone();
        invalid.object_marks.as_mut().unwrap().entries[0].id =
            DecorId::Vegetation(VegetationId(u64::MAX));
        assert!(decode_global_checkpoint(&frame(&invalid).unwrap(), &ctx, expectation).is_err());
        let mut invalid = v2.clone();
        invalid.object_marks.as_mut().unwrap().entries[1].id = DecorId::Building(PlacementId {
            slot: 255,
            ..building.id
        });
        assert!(decode_global_checkpoint(&frame(&invalid).unwrap(), &ctx, expectation).is_err());
        let mut invalid = v2.clone();
        invalid.object_marks.as_mut().unwrap().entries[0].radius_m = f32::NAN;
        assert!(decode_global_checkpoint(&frame(&invalid).unwrap(), &ctx, expectation).is_err());
        let mut invalid = v2.clone();
        invalid.object_marks.as_mut().unwrap().revision = 1;
        assert!(decode_global_checkpoint(&frame(&invalid).unwrap(), &ctx, expectation).is_err());
        let mut invalid = v2.clone();
        invalid.object_marks.as_mut().unwrap().entries.reverse();
        assert!(decode_global_checkpoint(&frame(&invalid).unwrap(), &ctx, expectation).is_err());
        let mut malformed = bytes.clone();
        let object_offset = malformed.len() - (12 + 2 * OBJECT_RECORD_LEN);
        malformed[object_offset + 8..object_offset + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        let sum = checksum(&malformed[HEADER_LEN..]);
        malformed[18..26].copy_from_slice(&sum.to_le_bytes());
        assert!(decode_global_checkpoint(&malformed, &ctx, expectation).is_err());
        println!(
            "E249_OBJECT_CHECKPOINT v1={} v2={} roof={roof_id:?} tree={tree_id:?} source={} exact=true rollback_refused=true",
            oldbytes.len(),
            bytes.len(),
            v2.source_sequence()
        );
    }
}
