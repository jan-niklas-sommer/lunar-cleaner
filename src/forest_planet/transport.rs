//! E249 CPU transport contract for ForestSurfaceV1. The existing net Transport
//! moves complete binary WebSocket messages over TCP; this module is the
//! bounded versioned payload to pass to `Transport::send` / decode on Message.
//! It does not open a production socket, authenticate invitations, replace
//! legacy protocol, authorize player reach, or pay economy receipts.
//!
//! Host connection handling MUST supply the authenticated SessionBinding
//! (stable peer and fresh session assigned by host); a guest's header never
//! grants those credentials. Only the trusted host connection may supply host
//! packets. A guest reports an aim intent, never a thaw radius/area/equipment.
use super::{
    replica::{
        AuthorizedThaw, CommandId, FrostGuest, FrostHost, REPLICA_VERSION, Replay, ReplicaDelta,
        ReplicaError, ReplicaSnapshot, WorldIdentity,
    },
    thaw::{FrostSnapshot, FrostSurface, FrostTileSnapshot, FrostTileState},
};
use crate::global_world_time::WorldTimeSnapshot;
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::fmt;

// Separate version-six fixed-field presentation payload. Not appended to the
// historical postcard GuestRequest/HostPacket enums. Binding and actual
// frozen-fleet subscriber state are owned by the active native transport.
#[path = "global_fleet_wire.rs"]
mod fleet_wire;
pub(crate) use fleet_wire::{FleetPoseFrame, FleetRigPose, FleetSubscription, FleetTier,
    FleetVisualHit, FleetVisualMode, FleetVisualWork, FleetWireLimits, FrozenTierTerms,
    GuestFleetLane, HostFleetLane, HostPresence, FLEET_WIRE_VERSION,
    MAX_FLEET_GUEST_WIRE_BYTES, MAX_FLEET_HOST_WIRE_BYTES};

// Typed, bounded V8 activation request and optional reply. No legacy enum
// discriminant changes and no mutable state in this codec.
#[path = "global_action_wire.rs"]
mod action_wire;
pub(crate) use action_wire::{ActionHint,GuestActionRequest,DirectNoContact,ActionDenial,
    ActionRay,ActionContact,ActionOutcome,GuestActionDecision,HostActionReply,
    ACTION_WIRE_VERSION,MAX_ACTION_GUEST_WIRE_BYTES,MAX_ACTION_HOST_WIRE_BYTES};

// V9 is a distinct typed lane. The real Host owns wallet and equipment;
// the codec validates only bounded immutable request/readback shapes.
#[path = "global_equipment_wire.rs"]
mod equipment_wire;
pub(crate) use equipment_wire::{GuestEquipment,EquipmentOrderKind,EquipmentOrder,EquipmentDenial,EquipmentOrderOutcome,
    EquipmentOrderResult,EquipmentOffer,EquipmentSnapshot,GuestEquipmentRequest,EquipmentActionOutcome,EquipmentActionDecision,
    HostEquipmentReply,EquipmentWireMode,ConfiguredLaunchId,ConfiguredLifecycle,ConfiguredLifecyclePhase,ConfiguredClock,
    EQUIPMENT_WIRE_VERSION,CONFIGURED_EQUIPMENT_WIRE_VERSION,MAX_EQUIPMENT_GUEST_WIRE_BYTES,MAX_EQUIPMENT_HOST_WIRE_BYTES,
    EQUIPMENT_COUNT,DIRECT_COUNT,EQUIPMENT_IDS};
// V11 is an orthogonal opt-in read-only observation, not an equipment mode.
#[path = "global_remote_breath_wire.rs"]
mod remote_breath_wire;
pub(crate) use remote_breath_wire::{RemoteHostBreath,RemoteHostBreathRequest,RemoteHostBreathReply,
    REMOTE_BREATH_WIRE_VERSION,MAX_REMOTE_BREATH_GUEST_BYTES,MAX_REMOTE_BREATH_HOST_BYTES};
// Explicit V12 compact bootstrap/recovery/confirmed receipt codec. Older
// generic parser/version and postcard enum discriminants are untouched.
#[path = "global_compact_frost_wire.rs"]
mod compact_frost_wire;
pub(crate) use compact_frost_wire::{COMPACT_FROST_WIRE_VERSION,COMPACT_WIRE_FROST_LIMITS,
    CompactReplicaBootstrap,CompactResumeRequest,is_compact_frost_frame,CompactHostFrostKind,compact_host_frost_kind,
    encode_compact_welcome,decode_compact_welcome,encode_compact_resume_request,decode_compact_resume_request,
    encode_compact_resync_snapshot,decode_compact_resync_snapshot,
    encode_compact_confirmed_delta,accept_compact_confirmed_delta,accept_compact_confirmed_delta_with_before};
// V13 is another optional read-only observation, never a V11 Hauch or V12
// Compact Frost payload, and never an extension of a legacy command enum.
#[path = "global_remote_tools_wire.rs"]
mod remote_tools_wire;
pub(crate) use remote_tools_wire::{RemoteHostToolsRequest,RemoteHostToolsReply,RemoteHostToolsFrame,
    RemoteHostToolStamp,RemoteHostToolEquipment,RemoteHostToolEvent,RemoteHostConfiguredLaunch,
    REMOTE_TOOLS_WIRE_VERSION,MAX_REMOTE_TOOLS_GUEST_BYTES,MAX_REMOTE_TOOLS_HOST_BYTES,REMOTE_TOOLS_EVENT_SLOTS};
// V15 mandatory authenticated structural handshake. Same reliable TCP
// queue, separate fixed layout; V14 stays optional and unchanged.
#[path="global_industry_topology_wire.rs"]
mod industry_topology_wire;
pub(crate) use industry_topology_wire::{IndustryTopologyChallenge,IndustryTopologyOffer,IndustryTopologyGuestMessage,
    IndustryTopologyHostMessage,INDUSTRY_TOPOLOGY_WIRE_VERSION,MAX_INDUSTRY_TOPOLOGY_GUEST_BYTES,
    MAX_INDUSTRY_TOPOLOGY_HOST_BYTES,is_industry_topology_frame,industry_topology_frame_size_ok,
    encode_industry_topology_offer,encode_industry_topology_host_message,encode_industry_topology_guest_message,
    decode_industry_topology_host_message,decode_industry_topology_guest_message,industry_topology_body_frontier};
// Independent mandatory combined original HD topology V17. V15 retains
// its exact static-only body/role contract; no native authority here.
// Shared actual paged codec type, also for standalone transport probes.
#[path="global_paged_replica.rs"]
pub(crate) mod global_paged_replica;
#[path="global_hd_combined_topology_wire.rs"]
mod hd_combined_topology_wire;
pub(crate) use hd_combined_topology_wire::{CombinedStationStage,CombinedStationPaidFrontier,CombinedStationRead,HdCombinedTopologyChallenge,
    HdCombinedTopologyOffer,HdCombinedTopologyGuestMessage,HdCombinedTopologyHostMessage,HD_COMBINED_TOPOLOGY_WIRE_VERSION,
    MAX_HD_COMBINED_TOPOLOGY_HOST_BYTES,MAX_HD_COMBINED_TOPOLOGY_GUEST_BYTES,is_hd_combined_topology_frame,
    hd_combined_topology_frame_size_ok,hd_combined_station_terms_stamp,encode_hd_combined_topology_offer,
    encode_hd_combined_topology_host_message,encode_hd_combined_topology_guest_message,
    decode_hd_combined_topology_host_message,decode_hd_combined_topology_guest_message,
    HdCombinedQuiesce,HD_COMBINED_QUIESCE_WIRE_VERSION,HD_COMBINED_QUIESCE_BYTES,is_hd_combined_quiesce_frame,
    hd_combined_quiesce_frame_size_ok,encode_hd_combined_quiesce_request,encode_hd_combined_quiesce_ack,
    decode_hd_combined_quiesce_request,decode_hd_combined_quiesce_ack};
#[path="global_hd_combined_dynamic_wire.rs"]
mod hd_combined_dynamic_wire;
pub(crate) use hd_combined_dynamic_wire::*;
/// Only coalescible Host Pose observations use the dedicated optional slot;
/// Guest ACK/Revoke and Host Revoke remain on the existing reliable queue.
pub(crate) fn is_hd_combined_dynamic_observation(bytes:&[u8])->bool{
    is_hd_combined_dynamic_frame(bytes)&&bytes.get(12)==Some(&HOST_ROLE)&&bytes.get(HEADER_LEN)==Some(&0)
        &&hd_combined_dynamic_frame_size_ok(bytes)
}
pub const FOREST_WIRE_MAGIC: [u8; 8] = *b"FSTNET01";
pub const FOREST_WIRE_VERSION: u32 = 1;
/// Version 2 is reserved exclusively for movement intents and movement ACKs.
pub const MOVEMENT_WIRE_VERSION: u32 = 2;
/// Version 3 is an opt-in pose lane, not a save or frost protocol change.
pub const POSE_WIRE_VERSION: u32 = 3;
/// Opt-in, fixed-record host object coating replication (not postcard v1–3).
pub const OBJECT_WIRE_VERSION: u32 = 4;
/// Opt-in canonical world time, no new payment or pose sequence.
pub const WORLD_TIME_WIRE_VERSION: u32 = 5;
/// Explicit opt-in presentation request only. Prior v1–v6 payloads and
/// discriminants stay exact; historical FRSTORY1 host codec remains unchanged.
pub(crate) const STORY_REQUEST_WIRE_VERSION:u32=7;
pub(crate) const MAX_STORY_PACKET_BYTES:usize=256*1024;
const STORY_HOST_MAGIC:[u8;8]=*b"FRSTORY1";
const COMPACT_STORY_HOST_MAGIC:[u8;8]=*b"FRSTORC1";
// Explicit V14 optional read-only E268. The raw bounded payload is kept
// separate from path-only CPU examples that do not declare industry state.
pub(crate) const INDUSTRY_VIEW_WIRE_VERSION:u32=14;
pub(crate) const MAX_INDUSTRY_VIEW_BODY_BYTES:usize=72+512*(28+52)+64*52+8;
pub(crate) const MAX_INDUSTRY_VIEW_WIRE_BYTES:usize=HEADER_LEN+MAX_INDUSTRY_VIEW_BODY_BYTES;
pub(crate) const INDUSTRY_VIEW_MAX_AGE_FRAMES:u64=30;
const INDUSTRY_VIEW_BODY_MAGIC:[u8;8]=*b"FRINDVW1";
const INDUSTRY_GENERATOR_VIEW_BODY_MAGIC:[u8;8]=*b"FRINDVW2";
const MAX_WORLD_TIME_WIRE_BYTES: usize = 128;
const MAX_POSE_WIRE_BYTES: usize = 512;
/// Matches src/net/transport.rs MAX_MESSAGE: outer WebSocket message boundary.
/// Includes this header; not a claim that the final whole-world snapshot fits.
pub const MAX_FOREST_WIRE_BYTES: usize = 64 << 20;
pub const MAX_GUEST_WIRE_BYTES: usize = 256;
const MAX_SNAPSHOT_TILES: usize = 1_000_000;
const MAX_DELTA_TILES: usize = 400_000;
const MAX_PEERS: usize = 64;
const HEADER_LEN: usize = 8 + 4 + 1 + 3 + 8 + 8 + 8 + 8 + 4;
const GUEST_ROLE: u8 = 1;
const HOST_ROLE: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionBinding {
    pub world: WorldIdentity,
    pub peer: u64,
    pub session: u64,
}
impl SessionBinding {
    pub fn new(world: WorldIdentity, peer: u64, session: u64) -> Result<Self, WireError> {
        let binding = Self {
            world,
            peer,
            session,
        };
        binding.validate()?;
        Ok(binding)
    }
    fn validate(self) -> Result<(), WireError> {
        if self.world.epoch == 0 || self.world.profile == 0 {
            return Err(WireError::ForeignWorld);
        }
        if self.peer == 0 || self.session == 0 {
            return Err(WireError::ForeignSession);
        }
        Ok(())
    }
    fn ensure_expected(self, expected: Self) -> Result<(), WireError> {
        expected.validate()?;
        if self.world != expected.world {
            return Err(WireError::ForeignWorld);
        }
        if self.peer != expected.peer || self.session != expected.session {
            return Err(WireError::ForeignSession);
        }
        Ok(())
    }
}

/// The wire contains direction and client sequence only. A direction is an
/// intent/hint, NOT evidence of a valid contact, reach, equipped tool or heat.
/// The host must independently check actual player pose/line of sight/reach,
/// cooldown and current equipped profile, and may replace/reject the hint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuestHeatIntent {
    pub sequence: u64,
    pub target_direction: [f64; 3],
}
/// Bounded input axes/levels and relative look, never pose, delta time or velocity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuestMovementIntent {
    pub sequence: u64,
    pub forward: f64,
    pub right: f64,
    pub sprint: bool,
    pub crouch: bool,
    pub jump_pressed: bool,
    pub yaw_rad: f64,
    pub pitch_rad: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum GuestRequest {
    Heat(GuestHeatIntent),
    /// Highest contiguous authoritative sequence already applied locally.
    Resume {
        after_sequence: u64,
    },
    Movement(GuestMovementIntent),
    EnablePoseReplication,
    EnableObjectReplication,
    EnableWorldTimeReplication,
}

/// Host-authored body/camera evidence. All vectors are body-space f64,
/// suitable for rebasing by the renderer; no authority or payout fields.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyPose {
    pub foot_body: [f64; 3],
    pub heading: [f64; 3],
    pub camera_origin: [f64; 3],
    pub camera_forward: [f64; 3],
    pub camera_up: [f64; 3],
    pub camera_right: [f64; 3],
    pub grounded: bool,
    pub crouched: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostPoseSnapshot {
    pub sequence: u64,
    pub host_tick: u64,
    pub guest_accepted_through: u64,
    pub guest_simulated_through: u64,
    pub host: BodyPose,
    pub guest: BodyPose,
}
fn valid_body_pose(p: BodyPose) -> bool {
    let foot = DVec3::from_array(p.foot_body);
    let eye = DVec3::from_array(p.camera_origin);
    let heading = DVec3::from_array(p.heading);
    let forward = DVec3::from_array(p.camera_forward);
    let up = DVec3::from_array(p.camera_up);
    let right = DVec3::from_array(p.camera_right);
    if !foot.is_finite()
        || !eye.is_finite()
        || !(1.0..=1.0e12).contains(&foot.length())
        || !unit_direction(heading)
        || !unit_direction(forward)
        || !unit_direction(up)
        || !unit_direction(right)
    {
        return false;
    }
    let delta = eye - foot;
    delta.length() <= 10.
        && delta.dot(up) > 0.
        && (delta - up * delta.dot(up)).length() <= 1e-5
        && (foot.normalize() - up).length() <= 1e-6
        && heading.dot(up).abs() <= 1e-6
        && right.dot(up).abs() <= 1e-6
        && forward.dot(right).abs() <= 1e-6
        && (heading.cross(up) - right).length() <= 1e-6
        && forward.dot(heading) >= 0.
}
/// Every payload is addressed to the header's current guest session, even a
/// Delta for a different peer's host-authorized command. Ack only acknowledges
/// a duplicate frontier; it cannot be converted into a fresh AreaReceipt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HostPacket {
    /// First trusted packet after native connection authentication; assigns
    /// the binding and carries the current exact snapshot for join/rejoin.
    Welcome(ReplicaSnapshot),
    Snapshot(ReplicaSnapshot),
    Delta(ReplicaDelta),
    Ack {
        accepted_through: u64,
        host_sequence: u64,
    },
    ReplayComplete {
        host_sequence: u64,
    },
    MovementAck {
        accepted_through: u64,
    },
    PoseSnapshot(HostPoseSnapshot),
    WorldTimeSnapshot(WorldTimeSnapshot),
}

#[derive(Debug, Eq, PartialEq)]
pub enum WireError {
    ForeignProtocol,
    WrongVersion { received: u32 },
    WrongDirection,
    ForeignWorld,
    ForeignSession,
    Oversize,
    Malformed(String),
    UnexpectedPacket,
    HostAuthorization(String),
    Replica(ReplicaError),
}
impl From<ReplicaError> for WireError {
    fn from(e: ReplicaError) -> Self {
        Self::Replica(e)
    }
}
impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Forest wire {self:?}")
    }
}
impl std::error::Error for WireError {}

fn malformed(s: impl Into<String>) -> WireError {
    WireError::Malformed(s.into())
}
fn unit_direction(direction: DVec3) -> bool {
    direction.is_finite() && (direction.length_squared() - 1.0).abs() <= 1e-6
}
fn validate_guest(request: &GuestRequest) -> Result<(), WireError> {
    match request {
        GuestRequest::Heat(intent) => {
            if intent.sequence == 0 || !unit_direction(DVec3::from_array(intent.target_direction)) {
                return Err(malformed("invalid guest heat sequence/target direction"));
            }
        }
        GuestRequest::Movement(i) => {
            if i.sequence == 0
                || ![i.forward, i.right]
                    .into_iter()
                    .all(|v| v.is_finite() && (-1.0..=1.0).contains(&v))
                || ![i.yaw_rad, i.pitch_rad]
                    .into_iter()
                    .all(|v| v.is_finite() && v.abs() <= std::f64::consts::PI)
            {
                return Err(malformed("invalid guest movement input sequence/axes/look"));
            }
        }
        GuestRequest::EnablePoseReplication | GuestRequest::EnableObjectReplication | GuestRequest::EnableWorldTimeReplication => {}
        GuestRequest::Resume { .. } => {} // Future/missing sequence checked by FrostHost::replay_after.
    }
    Ok(())
}

/// Trusted host-only grant. Never Serialize or Deserialize; the adapter cannot
/// turn arbitrary guest bytes into these fields. A verified missed contact can
/// grant radius/budget zero to advance the command frontier without payout.
#[derive(Clone, Copy, Debug)]
pub struct HostHeatGrant {
    pub center: DVec3,
    pub radius_m: f64,
    pub budget_m2: f64,
}

/// Only the trusted decode path creates this value. The claimed header has
/// already matched the expected authenticated connection/session, and the
/// guest payload has been structurally checked. Replica still owns its actual
/// persisted sequence frontier and exactly-once receipt semantics.
#[derive(Clone, Copy, Debug)]
pub struct VerifiedGuestRequest {
    binding: SessionBinding,
    request: GuestRequest,
}
impl VerifiedGuestRequest {
    pub fn binding(&self) -> SessionBinding {
        self.binding
    }
    pub fn request(&self) -> &GuestRequest {
        &self.request
    }
    /// Caller supplies a read-only host authorization closure. It must derive
    /// all heat values from the authoritative equipped profile + real reach/
    /// pose/cadence. Do not spend heat, advance cooldown or award anything in
    /// this closure: FrostHost may return Duplicate or CommandGap; commit
    /// host-side gameplay effects only after HostResult::Accepted.
    pub fn authorize_heat(
        self,
        derive: impl FnOnce(SessionBinding, GuestHeatIntent) -> Result<HostHeatGrant, String>,
    ) -> Result<AuthorizedThaw, WireError> {
        let GuestRequest::Heat(intent) = self.request else {
            return Err(WireError::UnexpectedPacket);
        };
        let grant = derive(self.binding, intent).map_err(WireError::HostAuthorization)?;
        if !unit_direction(grant.center)
            || !grant.radius_m.is_finite()
            || grant.radius_m < 0.0
            || !grant.budget_m2.is_finite()
            || grant.budget_m2 < 0.0
        {
            return Err(WireError::HostAuthorization(
                "non-finite or invalid trusted heat grant".into(),
            ));
        }
        Ok(AuthorizedThaw {
            world: self.binding.world,
            id: CommandId {
                peer: self.binding.peer,
                session: self.binding.session,
                sequence: intent.sequence,
            },
            center: grant.center,
            radius_m: grant.radius_m,
            budget_m2: grant.budget_m2,
        })
    }
}

fn check_tiles(tiles: &[FrostTileSnapshot], limit: usize) -> Result<(), WireError> {
    if tiles.len() > limit {
        return Err(WireError::Oversize);
    }
    // Conservative bound before cloning / postcard allocation. Varint field
    // overhead of each tile is at most 24, plus scalar values and base packet.
    let estimated = tiles
        .iter()
        .try_fold(4096usize, |sum, t| {
            let raw = match &t.state {
                FrostTileState::Clear => 0,
                FrostTileState::Mixed(v) => v.len(),
            };
            sum.checked_add(24)?.checked_add(raw)
        })
        .ok_or(WireError::Oversize)?;
    if estimated > MAX_FOREST_WIRE_BYTES - HEADER_LEN {
        return Err(WireError::Oversize);
    }
    Ok(())
}
fn verify_snapshot_binding(
    snapshot: &ReplicaSnapshot,
    binding: SessionBinding,
) -> Result<(), WireError> {
    if snapshot.world != binding.world || snapshot.version != REPLICA_VERSION {
        return Err(WireError::ForeignWorld);
    }
    if snapshot.peers.len() > MAX_PEERS {
        return Err(WireError::Oversize);
    }
    if !snapshot
        .peers
        .iter()
        .any(|p| p.peer == binding.peer && p.session == binding.session)
    {
        return Err(WireError::ForeignSession);
    }
    Ok(())
}
fn verify_host(packet: &HostPacket, binding: SessionBinding) -> Result<(), WireError> {
    match packet {
        HostPacket::Welcome(snapshot) | HostPacket::Snapshot(snapshot) => {
            verify_snapshot_binding(snapshot, binding)?;
            check_tiles(&snapshot.frost.tiles, MAX_SNAPSHOT_TILES)?;
            // Actual replica validation checks canonical peer frontiers, tile
            // structure/schema, geometry and authoritative area consistency.
            let _ = FrostGuest::join(snapshot.clone())?;
        }
        HostPacket::Delta(delta) => {
            if delta.world != binding.world || delta.version != REPLICA_VERSION {
                return Err(WireError::ForeignWorld);
            }
            if delta.sequence == 0
                || delta.accepted.peer == 0
                || delta.accepted.session == 0
                || delta.accepted.sequence == 0
                || delta.accepted.sequence > delta.sequence
            {
                return Err(malformed("invalid host delta sequence or command ID"));
            }
            check_tiles(&delta.frost.changed_tiles, MAX_DELTA_TILES)?;
            // Validate shape/schema/canonical ordering using the real frost
            // decoder, independent of the receiving guest's current state.
            // Delta amount vs *prior* guest ledger and sequence is still
            // checked by FrostGuest::apply; this check cannot mint receipts.
            let surface = FrostSurface::from_snapshot(FrostSnapshot {
                version: delta.frost.version,
                radius_m: delta.frost.radius_m,
                face_resolution: delta.frost.face_resolution,
                tiles: delta.frost.changed_tiles.clone(),
            })
            .map_err(malformed)?;
            let delta_area = delta.frost.newly_thawed_m2;
            let total_area = delta.authoritative_area_m2;
            let edge = u64::from(surface.tile_edge());
            let max_changed = delta.frost.changed_tiles.len() as u64 * edge * edge;
            // Changed snapshots are cumulative states of their tiles. New
            // receipt area cannot exceed all thaw represented there, and the
            // global thaw ledger must include at least that local total. A
            // malicious or corrupted numeric field cannot advertise more
            // area than its tiles even before the guest sequence check.
            let represented = surface.thawed_area_m2();
            let cell_edge = 2.0 * surface.radius_m() / f64::from(surface.face_resolution());
            let changed_area_cap = (delta.frost.changed_cells as f64) * cell_edge * cell_edge;
            let tolerance = (represented.abs() * 2e-12).max(1e-10);
            if !delta_area.is_finite()
                || delta_area < 0.0
                || !total_area.is_finite()
                || total_area < delta_area
                || total_area > surface.total_area_m2() * (1.0 + 1e-8)
                || (delta_area == 0.0) != delta.frost.changed_tiles.is_empty()
                || (delta.frost.changed_cells == 0) != delta.frost.changed_tiles.is_empty()
                || delta.frost.changed_cells > max_changed
                || !represented.is_finite()
                || delta_area > represented + tolerance
                || total_area + tolerance < represented
                || delta_area > changed_area_cap + tolerance
            {
                return Err(malformed(
                    "inconsistent host delta area or changed-cell count",
                ));
            }
        }
        HostPacket::Ack {
            accepted_through,
            host_sequence,
        } => {
            if *accepted_through == 0 || accepted_through > host_sequence {
                return Err(malformed("invalid duplicate acknowledgement frontier"));
            }
        }
        HostPacket::PoseSnapshot(p) => {
            if p.sequence == 0
                || p.host_tick == 0
                || p.guest_simulated_through > p.guest_accepted_through
                || !valid_body_pose(p.host)
                || !valid_body_pose(p.guest)
            {
                return Err(malformed("invalid host pose snapshot"));
            }
        }
        HostPacket::MovementAck { accepted_through } => {
            if *accepted_through == 0 {
                return Err(malformed("invalid movement ACK"));
            }
        }
        HostPacket::WorldTimeSnapshot(state) => state.validate(binding.world.profile).map_err(malformed)?,
        HostPacket::ReplayComplete { .. } => {}
    }
    Ok(())
}

/// Fixed unencoded identity/version header, like the existing sync protocol;
/// body is canonical postcard. Existing Transport supplies message boundaries,
/// fragmentation, timeouts and authentication. No extra production TCP frame.
fn frame<T: Serialize>(
    binding: SessionBinding,
    role: u8,
    message: &T,
) -> Result<Vec<u8>, WireError> {
    binding.validate()?;
    let body =
        postcard::to_stdvec(message).map_err(|e| malformed(format!("postcard encode: {e}")))?;
    let limit = if role == GUEST_ROLE {
        MAX_GUEST_WIRE_BYTES
    } else {
        MAX_FOREST_WIRE_BYTES
    };
    if body.len() > limit - HEADER_LEN {
        return Err(WireError::Oversize);
    }
    let mut bytes = Vec::with_capacity(HEADER_LEN + body.len());
    bytes.extend(FOREST_WIRE_MAGIC);
    bytes.extend(FOREST_WIRE_VERSION.to_le_bytes());
    bytes.push(role);
    bytes.extend([0u8; 3]);
    bytes.extend(binding.world.epoch.to_le_bytes());
    bytes.extend(binding.world.profile.to_le_bytes());
    bytes.extend(binding.peer.to_le_bytes());
    bytes.extend(binding.session.to_le_bytes());
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(body);
    Ok(bytes)
}

fn parse_header(bytes: &[u8], role: u8) -> Result<(SessionBinding, &[u8]), WireError> {
    let limit = if role == GUEST_ROLE {
        MAX_GUEST_WIRE_BYTES
    } else {
        MAX_FOREST_WIRE_BYTES
    };
    if bytes.len() > limit {
        return Err(WireError::Oversize);
    }
    if bytes.len() < HEADER_LEN {
        return Err(malformed("truncated Forest wire header"));
    }
    if bytes[..8] != FOREST_WIRE_MAGIC {
        return Err(WireError::ForeignProtocol);
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if version != FOREST_WIRE_VERSION
        && version != MOVEMENT_WIRE_VERSION
        && version != POSE_WIRE_VERSION
        && version != OBJECT_WIRE_VERSION
        && version != WORLD_TIME_WIRE_VERSION
        && version != FLEET_WIRE_VERSION
        && version != STORY_REQUEST_WIRE_VERSION
        && version != ACTION_WIRE_VERSION
        && version != EQUIPMENT_WIRE_VERSION
        && version != CONFIGURED_EQUIPMENT_WIRE_VERSION
        && version != REMOTE_BREATH_WIRE_VERSION
        && version != REMOTE_TOOLS_WIRE_VERSION
        && version != INDUSTRY_VIEW_WIRE_VERSION
        && version != INDUSTRY_TOPOLOGY_WIRE_VERSION
        && version != HD_COMBINED_TOPOLOGY_WIRE_VERSION
        && version != HD_COMBINED_DYNAMIC_WIRE_VERSION
        && version != HD_COMBINED_QUIESCE_WIRE_VERSION
    {
        return Err(WireError::WrongVersion { received: version });
    }
    if version==STORY_REQUEST_WIRE_VERSION && bytes.len()!=HEADER_LEN+1 {return Err(WireError::UnexpectedPacket);}
    let fleet_limit=if role==GUEST_ROLE {MAX_FLEET_GUEST_WIRE_BYTES} else {MAX_FLEET_HOST_WIRE_BYTES};
    if version==FLEET_WIRE_VERSION && bytes.len()>fleet_limit {
        return Err(WireError::Oversize);
    }
    let remote_tools_limit=if role==GUEST_ROLE{MAX_REMOTE_TOOLS_GUEST_BYTES}else{MAX_REMOTE_TOOLS_HOST_BYTES};
    if version==REMOTE_TOOLS_WIRE_VERSION&&bytes.len()>remote_tools_limit{return Err(WireError::Oversize);}
    if version==INDUSTRY_VIEW_WIRE_VERSION {
        let limit=if role==GUEST_ROLE{HEADER_LEN+1}else{MAX_INDUSTRY_VIEW_WIRE_BYTES};
        if bytes.len()>limit{return Err(WireError::Oversize);}
    }
    if version==INDUSTRY_TOPOLOGY_WIRE_VERSION {
        let limit=if role==GUEST_ROLE{MAX_INDUSTRY_TOPOLOGY_GUEST_BYTES}else{MAX_INDUSTRY_TOPOLOGY_HOST_BYTES};
        if bytes.len()>limit{return Err(WireError::Oversize);}
    }
    if version==HD_COMBINED_TOPOLOGY_WIRE_VERSION {
        let limit=if role==GUEST_ROLE{MAX_HD_COMBINED_TOPOLOGY_GUEST_BYTES}else{MAX_HD_COMBINED_TOPOLOGY_HOST_BYTES};
        if bytes.len()>limit{return Err(WireError::Oversize);}
    }
    if version==HD_COMBINED_DYNAMIC_WIRE_VERSION {
        let limit=if role==GUEST_ROLE{MAX_HD_COMBINED_DYNAMIC_GUEST_BYTES}else{MAX_HD_COMBINED_DYNAMIC_HOST_BYTES};
        if bytes.len()>limit{return Err(WireError::Oversize);}
    }
    if version==HD_COMBINED_QUIESCE_WIRE_VERSION && bytes.len()!=HD_COMBINED_QUIESCE_BYTES{return Err(WireError::UnexpectedPacket);}
    if bytes[12] != role {
        return Err(WireError::WrongDirection);
    }
    if bytes[13..16] != [0; 3] {
        return Err(malformed("nonzero Forest wire reserved header flags"));
    }
    let binding = SessionBinding::new(
        WorldIdentity {
            epoch: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            profile: u64::from_le_bytes(bytes[24..32].try_into().unwrap()),
        },
        u64::from_le_bytes(bytes[32..40].try_into().unwrap()),
        u64::from_le_bytes(bytes[40..48].try_into().unwrap()),
    )?;
    let length = u32::from_le_bytes(bytes[48..52].try_into().unwrap()) as usize;
    if length > limit - HEADER_LEN {
        return Err(WireError::Oversize);
    }
    if length != bytes.len() - HEADER_LEN {
        return Err(malformed("Forest wire body length mismatch"));
    }
    Ok((binding, &bytes[HEADER_LEN..]))
}
fn body_decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, WireError> {
    let (message, tail) =
        postcard::take_from_bytes(bytes).map_err(|e| malformed(format!("postcard decode: {e}")))?;
    if !tail.is_empty() {
        return Err(malformed("trailing bytes in Forest wire body"));
    }
    Ok(message)
}
pub fn encode_guest(binding: SessionBinding, request: &GuestRequest) -> Result<Vec<u8>, WireError> {
    validate_guest(request)?;
    let mut bytes = frame(binding, GUEST_ROLE, request)?;
    let version = match request {
        GuestRequest::Movement(_) => MOVEMENT_WIRE_VERSION,
        GuestRequest::EnablePoseReplication => POSE_WIRE_VERSION,
        GuestRequest::EnableObjectReplication => OBJECT_WIRE_VERSION,
        GuestRequest::EnableWorldTimeReplication => WORLD_TIME_WIRE_VERSION,
        _ => FOREST_WIRE_VERSION,
    };
    bytes[8..12].copy_from_slice(&version.to_le_bytes());
    Ok(bytes)
}
pub fn decode_guest(
    expected: SessionBinding,
    bytes: &[u8],
) -> Result<VerifiedGuestRequest, WireError> {
    let (binding, body) = parse_header(bytes, GUEST_ROLE)?;
    // Reject foreign world/session before any body decoding/allocations.
    binding.ensure_expected(expected)?;
    // Never let an unregistered/unsolicited v6 guest subscriber fall through
    // to legacy heat, movement or world-time postcard decoders.
    if is_fleet_frame(bytes)||is_story_request(bytes)||is_action_frame(bytes)||is_equipment_frame(bytes)
        ||is_remote_host_breath_frame(bytes)||is_remote_host_tools_frame(bytes)||is_industry_view_frame(bytes)||is_industry_topology_frame(bytes)||is_hd_combined_topology_frame(bytes)||is_hd_combined_dynamic_frame(bytes){return Err(WireError::UnexpectedPacket);}
    let request = body_decode(body)?;
    validate_guest(&request)?;
    let version = match request {
        GuestRequest::Movement(_) => MOVEMENT_WIRE_VERSION,
        GuestRequest::EnablePoseReplication => POSE_WIRE_VERSION,
        GuestRequest::EnableObjectReplication => OBJECT_WIRE_VERSION,
        GuestRequest::EnableWorldTimeReplication => WORLD_TIME_WIRE_VERSION,
        _ => FOREST_WIRE_VERSION,
    };
    if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) != version {
        return Err(malformed("guest request version mismatch"));
    }
    Ok(VerifiedGuestRequest { binding, request })
}
pub fn encode_host(binding: SessionBinding, packet: &HostPacket) -> Result<Vec<u8>, WireError> {
    binding.validate()?;
    verify_host(packet, binding)?;
    if let HostPacket::WorldTimeSnapshot(state) = packet {
        let mut bytes = frame(binding, HOST_ROLE, state)?;
        if bytes.len() > MAX_WORLD_TIME_WIRE_BYTES { return Err(WireError::Oversize); }
        bytes[8..12].copy_from_slice(&WORLD_TIME_WIRE_VERSION.to_le_bytes());
        return Ok(bytes);
    }
    let mut bytes = frame(binding, HOST_ROLE, packet)?;
    let version = match packet {
        HostPacket::MovementAck { .. } => MOVEMENT_WIRE_VERSION,
        HostPacket::PoseSnapshot(_) => POSE_WIRE_VERSION,
        HostPacket::WorldTimeSnapshot(_) => WORLD_TIME_WIRE_VERSION,
        _ => FOREST_WIRE_VERSION,
    };
    if version == POSE_WIRE_VERSION && bytes.len() > MAX_POSE_WIRE_BYTES {
        return Err(WireError::Oversize);
    }
    bytes[8..12].copy_from_slice(&version.to_le_bytes());
    Ok(bytes)
}
/// A selected compact peer can still receive the existing small fixed
/// control ACK/pose/time lanes. Reject the old paid snapshot/delta/replay
/// discriminants BEFORE postcard (and thus before any leaf allocation).
/// This is only a routing guard; decode_host checks binding and semantics.
pub(crate) fn is_compact_legacy_host_control(bytes:&[u8])->bool{
    if bytes.len()<=HEADER_LEN||bytes[..8]!=FOREST_WIRE_MAGIC||bytes[12]!=HOST_ROLE{return false;}
    let v=u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    // Existing postcard enum discriminants are intentionally unchanged.
    match (v,bytes[HEADER_LEN]){
        (FOREST_WIRE_VERSION,3)|(MOVEMENT_WIRE_VERSION,5)=>bytes.len()<=HEADER_LEN+32,
        (POSE_WIRE_VERSION,6)=>bytes.len()<=MAX_POSE_WIRE_BYTES,
        // v5 carries the direct fixed WorldTimeSnapshot, not an enum tag.
        (WORLD_TIME_WIRE_VERSION,_)=>bytes.len()<=MAX_WORLD_TIME_WIRE_BYTES,
        _=>false,
    }
}
pub fn decode_host(expected: SessionBinding, bytes: &[u8]) -> Result<HostPacket, WireError> {
    let (binding, body) = parse_header(bytes, HOST_ROLE)?;
    binding.ensure_expected(expected)?;
    // A v6 chassis/driver is not a v3 standing BodyPose. No fallback or
    // allocation through the legacy HostPacket enum for this separate lane.
    if is_fleet_frame(bytes)||is_story_request(bytes)||is_action_frame(bytes)||is_equipment_frame(bytes)
        ||is_remote_host_breath_frame(bytes)||is_remote_host_tools_frame(bytes)||is_industry_view_frame(bytes)||is_industry_topology_frame(bytes)||is_hd_combined_topology_frame(bytes)||is_hd_combined_dynamic_frame(bytes){return Err(WireError::UnexpectedPacket);}
    if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) == WORLD_TIME_WIRE_VERSION {
        // Decode only the small fixed-field status type, never a legacy Vec payload.
        if bytes.len() > MAX_WORLD_TIME_WIRE_BYTES { return Err(WireError::Oversize); }
        let state: WorldTimeSnapshot = body_decode(body)?;
        state.validate(binding.world.profile).map_err(malformed)?;
        return Ok(HostPacket::WorldTimeSnapshot(state));
    }
    if is_object_frame(bytes) {
        return Err(WireError::UnexpectedPacket);
    }
    if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) == POSE_WIRE_VERSION
        && bytes.len() > MAX_POSE_WIRE_BYTES
    {
        return Err(WireError::Oversize);
    }
    let packet = body_decode(body)?;
    verify_host(&packet, binding)?;
    let version = match packet {
        HostPacket::MovementAck { .. } => MOVEMENT_WIRE_VERSION,
        HostPacket::PoseSnapshot(_) => POSE_WIRE_VERSION,
        HostPacket::WorldTimeSnapshot(_) => WORLD_TIME_WIRE_VERSION,
        _ => FOREST_WIRE_VERSION,
    };
    if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) != version {
        return Err(malformed("host packet version mismatch"));
    }
    Ok(packet)
}
/// Routing hint only, NOT authentication. The actual Host/Guest lane methods
/// below check the complete existing version/direction/session header and
/// the exact currently authenticated binding before any v6 payload decode.
pub(crate) fn is_fleet_frame(bytes:&[u8])->bool {
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==FLEET_WIRE_VERSION
}
/// Routing hints are not authentication. Decode against the actual binding.
pub(crate) fn is_story_request(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==STORY_REQUEST_WIRE_VERSION
}
pub(crate) fn encode_story_request(binding:SessionBinding)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,GUEST_ROLE,&0u8)?;
    bytes[8..12].copy_from_slice(&STORY_REQUEST_WIRE_VERSION.to_le_bytes());
    Ok(bytes)
}
pub(crate) fn decode_story_request(expected:SessionBinding,bytes:&[u8])->Result<(),WireError>{
    if bytes.len()!=HEADER_LEN+1||!is_story_request(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,GUEST_ROLE)?;binding.ensure_expected(expected)?;
    if body!=[0]{return Err(WireError::UnexpectedPacket);}Ok(())
}
pub(crate) fn is_story_host_frame(bytes:&[u8])->bool{bytes.starts_with(&STORY_HOST_MAGIC)}
pub(crate) fn is_compact_story_host_frame(bytes:&[u8])->bool{bytes.starts_with(&COMPACT_STORY_HOST_MAGIC)}
// Raw optional worker routing only, never negotiated selection.
pub(crate) fn is_any_story_host_frame(bytes:&[u8])->bool{
    is_story_host_frame(bytes)||is_compact_story_host_frame(bytes)
}
/// Cheap fixed header preflight BEFORE any checksum, postcard or full
/// regional comparison. The actual FRSTORY1 decoder independently checks
/// checksum, layout, physical forest and exact matching source frontier.
pub(crate) fn story_host_frontier(expected:SessionBinding,bytes:&[u8])->Result<u64,WireError>{
    story_host_frontier_selected(expected,bytes,false)
}
pub(crate) fn compact_story_host_frontier(expected:SessionBinding,bytes:&[u8])->Result<u64,WireError>{
    story_host_frontier_selected(expected,bytes,true)
}
fn story_host_frontier_selected(expected:SessionBinding,bytes:&[u8],compact:bool)->Result<u64,WireError>{
    if bytes.len()>MAX_STORY_PACKET_BYTES{return Err(WireError::Oversize);}
    let selected=if compact{is_compact_story_host_frame(bytes)}else{is_story_host_frame(bytes)};
    if bytes.len()<80||!selected||bytes[8..10]!=1u16.to_le_bytes()||bytes[10..12]!=[0;2]
        ||u32::from_le_bytes(bytes[68..72].try_into().unwrap())as usize!=bytes.len()-80{
        return Err(malformed("invalid optional story header"));
    }
    let at=|i:usize|u64::from_le_bytes(bytes[i..i+8].try_into().unwrap());
    SessionBinding::new(WorldIdentity{epoch:at(12),profile:at(20)},at(28),at(36))?.ensure_expected(expected)?;
    Ok(at(44))
}
/// Raw routing hint only. Actual authenticated socket binding/direction,
/// bounded canonical inner header and frozen terms are checked separately.
pub(crate) fn is_industry_view_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==INDUSTRY_VIEW_WIRE_VERSION
}
pub(crate) fn industry_view_frame_size_ok(bytes:&[u8])->bool{
    is_industry_view_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()==HEADER_LEN+1,
        Some(&HOST_ROLE)=>(HEADER_LEN+80..=MAX_INDUSTRY_VIEW_WIRE_BYTES).contains(&bytes.len()),
        _=>false,
    }
}
pub(crate) fn encode_industry_view_request(binding:SessionBinding)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,GUEST_ROLE,&0u8)?;
    bytes[8..12].copy_from_slice(&INDUSTRY_VIEW_WIRE_VERSION.to_le_bytes());Ok(bytes)
}
pub(crate) fn decode_industry_view_request(expected:SessionBinding,bytes:&[u8])->Result<(),WireError>{
    if !industry_view_frame_size_ok(bytes)||bytes.len()!=HEADER_LEN+1{return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,GUEST_ROLE)?;binding.ensure_expected(expected)?;
    if body!=[0]{return Err(WireError::UnexpectedPacket);}Ok(())
}
/// Cheap fixed preflight before copy/typed row parsing. The actual domain
/// codec separately checks checksum, immutable terms, physical row bounds,
/// chronology and paid topology; this raw envelope confers NO write rights.
pub(crate) fn industry_view_body_version(body:&[u8])->Option<u16>{
    let magic=body.get(..8)?;let version=u16::from_le_bytes(body.get(8..10)?.try_into().ok()?);
    match version{
        1 if magic==INDUSTRY_VIEW_BODY_MAGIC=>Some(1),
        2 if magic==INDUSTRY_GENERATOR_VIEW_BODY_MAGIC=>Some(2),
        _=>None,
    }
}
fn industry_view_body_frontier(expected:SessionBinding,body:&[u8])->Result<(u64,u64),WireError>{
    // FRINDVW2 has the same exact counts/width/cap, but typed selected
    // terms must independently opt in. Raw routing is never authority.
    if body.len()<80||body.len()>MAX_INDUSTRY_VIEW_BODY_BYTES||industry_view_body_version(body).is_none()
        ||body[10..12]!=[0;2]||body[70..72]!=[0;2]{
        return Err(malformed("invalid optional industry view header"));
    }
    let at=|i:usize|u64::from_le_bytes(body[i..i+8].try_into().unwrap());
    if (WorldIdentity{epoch:at(12),profile:at(20)})!=expected.world{return Err(malformed("foreign industry view world"));}
    let count=|i:usize|usize::from(u16::from_le_bytes(body[i..i+2].try_into().unwrap()));
    let(nf,nb,nr)=(count(64),count(66),count(68));
    if nf>512||nb>512||nr>64||body.len()!=80+nf*28+nb*52+nr*52{
        return Err(malformed("invalid industry view row bounds"));
    }
    Ok((at(36),at(44)))
}
pub(crate) fn encode_industry_view_payload(binding:SessionBinding,body:Vec<u8>)->Result<Vec<u8>,WireError>{
    industry_view_body_frontier(binding,&body)?;
    let mut bytes=frame(binding,HOST_ROLE,&0u8)?;
    bytes.truncate(HEADER_LEN);
    bytes[8..12].copy_from_slice(&INDUSTRY_VIEW_WIRE_VERSION.to_le_bytes());
    bytes[48..52].copy_from_slice(&(body.len()as u32).to_le_bytes());
    bytes.extend(body);
    Ok(bytes)
}
pub(crate) fn industry_view_payload_frontier(expected:SessionBinding,bytes:&[u8])->Result<(u64,u64),WireError>{
    if !industry_view_frame_size_ok(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,HOST_ROLE)?;binding.ensure_expected(expected)?;
    industry_view_body_frontier(expected,body)
}
/// Only a successfully parsed authenticated outer envelope creates this
/// read candidate. The owner still must supply actual current Frost/clock
/// and frozen catalogue before the typed domain decoder accepts it.
pub(crate) struct IndustryViewPacket{
    binding:SessionBinding,source:u64,frame:u64,body:Vec<u8>,
}
impl IndustryViewPacket{
    pub(crate) fn binding(&self)->SessionBinding{self.binding}
    pub(crate) fn source(&self)->u64{self.source}
    pub(crate) fn frame(&self)->u64{self.frame}
    pub(crate) fn body(&self)->&[u8]{&self.body}
    /// Structural header only, never actual paid or selected generator proof.
    pub(crate) fn generator_selected(&self)->bool{industry_view_body_version(&self.body)==Some(2)}
}
pub(crate) fn decode_industry_view_payload(expected:SessionBinding,bytes:&[u8])->Result<IndustryViewPacket,WireError>{
    let(source,frame)=industry_view_payload_frontier(expected,bytes)?;
    Ok(IndustryViewPacket{binding:expected,source,frame,body:bytes[HEADER_LEN..].to_vec()})
}
/// Routing only. V8 binding and exact role are checked again before decoding.
pub(crate) fn is_action_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==ACTION_WIRE_VERSION
}
pub(crate) fn is_action_reply(bytes:&[u8])->bool{
    is_action_frame(bytes)&&bytes.get(12)==Some(&HOST_ROLE)
}
fn action_frame<T:Serialize>(binding:SessionBinding,role:u8,message:&T,limit:usize)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,role,message)?;
    if bytes.len()>limit{return Err(WireError::Oversize);}
    bytes[8..12].copy_from_slice(&ACTION_WIRE_VERSION.to_le_bytes());Ok(bytes)
}
fn action_body<'a>(expected:SessionBinding,bytes:&'a [u8],role:u8,limit:usize)->Result<&'a [u8],WireError>{
    if bytes.len()>limit{return Err(WireError::Oversize);}
    if !is_action_frame(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;Ok(body)
}
pub(crate) fn encode_action_request(binding:SessionBinding,r:GuestActionRequest)->Result<Vec<u8>,WireError>{
    r.validate().map_err(malformed)?;action_frame(binding,GUEST_ROLE,&r,MAX_ACTION_GUEST_WIRE_BYTES)
}
pub(crate) fn encode_action_reply(binding:SessionBinding,r:HostActionReply)->Result<Vec<u8>,WireError>{
    r.validate().map_err(malformed)?;action_frame(binding,HOST_ROLE,&r,MAX_ACTION_HOST_WIRE_BYTES)
}
pub(crate) fn decode_action_reply(expected:SessionBinding,bytes:&[u8])->Result<HostActionReply,WireError>{
    let r:HostActionReply=body_decode(action_body(expected,bytes,HOST_ROLE,MAX_ACTION_HOST_WIRE_BYTES)?)?;
    r.validate().map_err(malformed)?;Ok(r)
}
/// Only actual authenticated request bytes can produce a command witness.
/// The trusted caller still supplies the same independently derived grant.
pub(crate) struct VerifiedGuestAction { binding:SessionBinding, request:GuestActionRequest }
impl VerifiedGuestAction {
    pub(crate) fn request(&self)->GuestActionRequest{self.request}
    pub(crate) fn authorize(self,grant:HostHeatGrant)->Result<AuthorizedThaw,WireError>{
        let GuestActionRequest::Activate{sequence,..}=self.request else{return Err(WireError::UnexpectedPacket);};
        if !unit_direction(grant.center)||!grant.radius_m.is_finite()||grant.radius_m<0.||!grant.budget_m2.is_finite()||grant.budget_m2<0.{
            return Err(WireError::HostAuthorization("invalid trusted V8 grant".into()));
        }
        Ok(AuthorizedThaw{world:self.binding.world,id:CommandId{peer:self.binding.peer,session:self.binding.session,sequence},
            center:grant.center,radius_m:grant.radius_m,budget_m2:grant.budget_m2})
    }
}
pub(crate) fn decode_action_request(expected:SessionBinding,bytes:&[u8])->Result<VerifiedGuestAction,WireError>{
    let r:GuestActionRequest=body_decode(action_body(expected,bytes,GUEST_ROLE,MAX_ACTION_GUEST_WIRE_BYTES)?)?;
    r.validate().map_err(malformed)?;Ok(VerifiedGuestAction{binding:expected,request:r})
}
/// Read-only routing hint. Codec still checks direction, exact binding,
/// bounded frame length and the structural Hauch contact before exposing it.
pub(crate) fn is_remote_host_breath_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==REMOTE_BREATH_WIRE_VERSION
}
pub(crate) fn remote_host_breath_frame_size_ok(bytes:&[u8])->bool{
    is_remote_host_breath_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()<=MAX_REMOTE_BREATH_GUEST_BYTES,
        Some(&HOST_ROLE)=>bytes.len()<=MAX_REMOTE_BREATH_HOST_BYTES,
        _=>false,
    }
}
fn remote_breath_frame<T:Serialize>(binding:SessionBinding,role:u8,message:&T,limit:usize)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,role,message)?;
    if bytes.len()>limit{return Err(WireError::Oversize);}
    bytes[8..12].copy_from_slice(&REMOTE_BREATH_WIRE_VERSION.to_le_bytes());Ok(bytes)
}
fn remote_breath_body<'a>(expected:SessionBinding,bytes:&'a[u8],role:u8,limit:usize)->Result<&'a[u8],WireError>{
    if bytes.len()>limit{return Err(WireError::Oversize);}
    if !is_remote_host_breath_frame(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;Ok(body)
}
pub(crate) fn encode_remote_host_breath_request(binding:SessionBinding,r:RemoteHostBreathRequest)->Result<Vec<u8>,WireError>{
    remote_breath_frame(binding,GUEST_ROLE,&r,MAX_REMOTE_BREATH_GUEST_BYTES)
}
pub(crate) fn decode_remote_host_breath_request(expected:SessionBinding,bytes:&[u8])->Result<RemoteHostBreathRequest,WireError>{
    body_decode(remote_breath_body(expected,bytes,GUEST_ROLE,MAX_REMOTE_BREATH_GUEST_BYTES)?)
}
pub(crate) fn encode_remote_host_breath_reply(binding:SessionBinding,r:RemoteHostBreathReply)->Result<Vec<u8>,WireError>{
    r.validate().map_err(malformed)?;remote_breath_frame(binding,HOST_ROLE,&r,MAX_REMOTE_BREATH_HOST_BYTES)
}
pub(crate) fn decode_remote_host_breath_reply(expected:SessionBinding,bytes:&[u8])->Result<RemoteHostBreathReply,WireError>{
    let r:RemoteHostBreathReply=body_decode(remote_breath_body(expected,bytes,HOST_ROLE,MAX_REMOTE_BREATH_HOST_BYTES)?)?;
    r.validate().map_err(malformed)?;Ok(r)
}
/// Only a routing hint for the separate bounded authenticated observation
/// lane. The actual decoder still checks role, exact binding and shape.
pub(crate) fn is_remote_host_tools_frame(bytes:&[u8])->bool{
    bytes.len()>=12&&bytes[..8]==FOREST_WIRE_MAGIC
        &&u32::from_le_bytes(bytes[8..12].try_into().unwrap())==REMOTE_TOOLS_WIRE_VERSION
}
pub(crate) fn remote_host_tools_frame_size_ok(bytes:&[u8])->bool{
    bytes.len()>=HEADER_LEN&&is_remote_host_tools_frame(bytes)&&match bytes.get(12){
        Some(&GUEST_ROLE)=>bytes.len()<=MAX_REMOTE_TOOLS_GUEST_BYTES,
        Some(&HOST_ROLE)=>bytes.len()<=MAX_REMOTE_TOOLS_HOST_BYTES,
        _=>false,
    }
}
fn remote_tools_frame<T:Serialize>(binding:SessionBinding,role:u8,message:&T,limit:usize)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,role,message)?;
    if bytes.len()>limit{return Err(WireError::Oversize);}
    bytes[8..12].copy_from_slice(&REMOTE_TOOLS_WIRE_VERSION.to_le_bytes());Ok(bytes)
}
fn remote_tools_body<'a>(expected:SessionBinding,bytes:&'a[u8],role:u8,limit:usize)->Result<&'a[u8],WireError>{
    if bytes.len()>limit{return Err(WireError::Oversize);}
    if !is_remote_host_tools_frame(bytes){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;Ok(body)
}
pub(crate) fn encode_remote_host_tools_request(binding:SessionBinding,r:RemoteHostToolsRequest)->Result<Vec<u8>,WireError>{
    remote_tools_frame(binding,GUEST_ROLE,&r,MAX_REMOTE_TOOLS_GUEST_BYTES)
}
pub(crate) fn decode_remote_host_tools_request(expected:SessionBinding,bytes:&[u8])->Result<RemoteHostToolsRequest,WireError>{
    body_decode(remote_tools_body(expected,bytes,GUEST_ROLE,MAX_REMOTE_TOOLS_GUEST_BYTES)?)
}
pub(crate) fn encode_remote_host_tools_reply(binding:SessionBinding,r:RemoteHostToolsReply)->Result<Vec<u8>,WireError>{
    r.validate().map_err(malformed)?;remote_tools_frame(binding,HOST_ROLE,&r,MAX_REMOTE_TOOLS_HOST_BYTES)
}
pub(crate) fn decode_remote_host_tools_reply(expected:SessionBinding,bytes:&[u8])->Result<RemoteHostToolsReply,WireError>{
    let r:RemoteHostToolsReply=body_decode(remote_tools_body(expected,bytes,HOST_ROLE,MAX_REMOTE_TOOLS_HOST_BYTES)?)?;
    r.validate().map_err(malformed)?;Ok(r)
}
pub(crate) fn equipment_wire_mode(bytes:&[u8])->Option<EquipmentWireMode>{
    if bytes.len()<12||bytes[..8]!=FOREST_WIRE_MAGIC{return None;}
    match u32::from_le_bytes(bytes[8..12].try_into().unwrap()){
        EQUIPMENT_WIRE_VERSION=>Some(EquipmentWireMode::DirectV9),
        CONFIGURED_EQUIPMENT_WIRE_VERSION=>Some(EquipmentWireMode::ConfiguredV10),_=>None,
    }
}
pub(crate) fn is_equipment_frame(bytes:&[u8])->bool{equipment_wire_mode(bytes).is_some()}
pub(crate) fn is_equipment_reply(bytes:&[u8])->bool{is_equipment_frame(bytes)&&bytes.get(12)==Some(&HOST_ROLE)}
fn equipment_frame<T:Serialize>(binding:SessionBinding,mode:EquipmentWireMode,role:u8,message:&T,limit:usize)->Result<Vec<u8>,WireError>{
    let mut bytes=frame(binding,role,message)?;
    if bytes.len()>limit{return Err(WireError::Oversize);}
    bytes[8..12].copy_from_slice(&mode.version().to_le_bytes());Ok(bytes)
}
fn equipment_body<'a>(expected:SessionBinding,mode:EquipmentWireMode,bytes:&'a [u8],role:u8,limit:usize)->Result<&'a[u8],WireError>{
    if bytes.len()>limit{return Err(WireError::Oversize);}
    if equipment_wire_mode(bytes)!=Some(mode){return Err(WireError::UnexpectedPacket);}
    let(binding,body)=parse_header(bytes,role)?;binding.ensure_expected(expected)?;Ok(body)
}
pub(crate) fn encode_equipment_request(binding:SessionBinding,r:GuestEquipmentRequest)->Result<Vec<u8>,WireError>{
    encode_equipment_request_for(binding,EquipmentWireMode::DirectV9,r)
}
pub(crate) fn encode_equipment_request_for(binding:SessionBinding,mode:EquipmentWireMode,r:GuestEquipmentRequest)->Result<Vec<u8>,WireError>{
    r.validate_for(mode).map_err(malformed)?;equipment_frame(binding,mode,GUEST_ROLE,&r,MAX_EQUIPMENT_GUEST_WIRE_BYTES)
}
pub(crate) fn encode_equipment_reply(binding:SessionBinding,r:HostEquipmentReply)->Result<Vec<u8>,WireError>{
    encode_equipment_reply_for(binding,EquipmentWireMode::DirectV9,r)
}
pub(crate) fn encode_equipment_reply_for(binding:SessionBinding,mode:EquipmentWireMode,r:HostEquipmentReply)->Result<Vec<u8>,WireError>{
    r.validate_for(mode).map_err(malformed)?;equipment_frame(binding,mode,HOST_ROLE,&r,MAX_EQUIPMENT_HOST_WIRE_BYTES)
}
pub(crate) fn decode_equipment_reply(expected:SessionBinding,bytes:&[u8])->Result<HostEquipmentReply,WireError>{
    decode_equipment_reply_for(expected,EquipmentWireMode::DirectV9,bytes)
}
pub(crate) fn decode_equipment_reply_for(expected:SessionBinding,mode:EquipmentWireMode,bytes:&[u8])->Result<HostEquipmentReply,WireError>{
    let r:HostEquipmentReply=body_decode(equipment_body(expected,mode,bytes,HOST_ROLE,MAX_EQUIPMENT_HOST_WIRE_BYTES)?)?;
    r.validate_for(mode).map_err(malformed)?;Ok(r)
}
pub(crate) struct VerifiedEquipmentRequest{binding:SessionBinding,request:GuestEquipmentRequest}
impl VerifiedEquipmentRequest{
    pub(crate) fn request(&self)->GuestEquipmentRequest{self.request}
    pub(crate) fn authorize(self,grant:HostHeatGrant)->Result<AuthorizedThaw,WireError>{
        let GuestEquipmentRequest::Activate{sequence,..}=self.request else{return Err(WireError::UnexpectedPacket);};
        if !unit_direction(grant.center)||!grant.radius_m.is_finite()||grant.radius_m<0.||!grant.budget_m2.is_finite()||grant.budget_m2<0.{
            return Err(WireError::HostAuthorization("invalid trusted equipment grant".into()));}
        Ok(AuthorizedThaw{world:self.binding.world,id:CommandId{peer:self.binding.peer,session:self.binding.session,sequence},
            center:grant.center,radius_m:grant.radius_m,budget_m2:grant.budget_m2})
    }
}
pub(crate) fn decode_equipment_request(expected:SessionBinding,bytes:&[u8])->Result<VerifiedEquipmentRequest,WireError>{
    decode_equipment_request_for(expected,EquipmentWireMode::DirectV9,bytes)
}
pub(crate) fn decode_equipment_request_for(expected:SessionBinding,mode:EquipmentWireMode,bytes:&[u8])->Result<VerifiedEquipmentRequest,WireError>{
    let request:GuestEquipmentRequest=body_decode(equipment_body(expected,mode,bytes,GUEST_ROLE,MAX_EQUIPMENT_GUEST_WIRE_BYTES)?)?;
    request.validate_for(mode).map_err(malformed)?;Ok(VerifiedEquipmentRequest{binding:expected,request})
}
fn encode_fleet<T:Serialize>(binding:SessionBinding,role:u8,message:&T,limit:usize)->Result<Vec<u8>,WireError>{
    // Same existing framing and complete WebSocket message boundary. The
    // dedicated fixed-field type is bounded before any packet is queued.
    let mut bytes=frame(binding,role,message)?;
    if bytes.len()>limit{return Err(WireError::Oversize);}
    bytes[8..12].copy_from_slice(&FLEET_WIRE_VERSION.to_le_bytes());
    Ok(bytes)
}
fn decode_fleet<'a>(expected:SessionBinding,bytes:&'a [u8],role:u8,limit:usize)->Result<&'a [u8],WireError>{
    // Reject oversized v6 before generic header/serde processing, including
    // a forged small length or misleading legacy discriminant.
    if bytes.len()>limit{return Err(WireError::Oversize);}
    let (binding,body)=parse_header(bytes,role)?;
    binding.ensure_expected(expected)?;
    if !is_fleet_frame(bytes){return Err(WireError::UnexpectedPacket);}
    Ok(body)
}
fn encode_fleet_subscription(binding:SessionBinding,request:FleetSubscription)->Result<Vec<u8>,WireError>{
    encode_fleet(binding,GUEST_ROLE,&request,MAX_FLEET_GUEST_WIRE_BYTES)
}
fn decode_fleet_subscription(expected:SessionBinding,bytes:&[u8])->Result<FleetSubscription,WireError>{
    let body=decode_fleet(expected,bytes,GUEST_ROLE,MAX_FLEET_GUEST_WIRE_BYTES)?;
    fleet_wire::decode_subscription(body).map_err(malformed)
}
fn encode_fleet_pose(binding:SessionBinding,packet:&FleetPoseFrame)->Result<Vec<u8>,WireError>{
    encode_fleet(binding,HOST_ROLE,packet,MAX_FLEET_HOST_WIRE_BYTES)
}
fn decode_fleet_pose(expected:SessionBinding,bytes:&[u8])->Result<FleetPoseFrame,WireError>{
    let body=decode_fleet(expected,bytes,HOST_ROLE,MAX_FLEET_HOST_WIRE_BYTES)?;
    fleet_wire::decode_pose_payload(body).map_err(malformed)
}
impl HostFleetLane {
    /// Call only from the actual authenticated active guest connection, and
    /// only when E249 selected this exact frozen fleet capability. This is a
    /// subscribe request, NOT seat/heat/purchase authorization.
    pub(crate) fn accept_subscription_packet(&mut self,actual:SessionBinding,bytes:&[u8])->Result<(),String>{
        let subscription=decode_fleet_subscription(actual,bytes).map_err(|e|e.to_string())?;
        self.subscribe(actual,subscription)
    }
    /// After actual owner update, attempt the one existing bounded pose slot
    /// (same slot as the mutually exclusive v3 path). No new reliable frost
    /// lane/queue or extra socket. The callback returning true means that
    /// complete packet was actually accepted by the current connection queue;
    /// failed backpressure does not mint a sent sequence.
    pub(crate) fn try_publish_packet(&mut self,actual:SessionBinding,candidate:FleetPoseFrame,guest_accepted_through:u64,
        enqueue:impl FnOnce(Vec<u8>)->Result<bool,String>)->Result<bool,String>{
        self.try_publish(actual,candidate,guest_accepted_through,|p|enqueue(encode_fleet_pose(actual,p).map_err(|e|e.to_string())?))
    }
}
impl GuestFleetLane {
    /// Bounded opt-in on the existing authenticated reliable control send.
    /// Merely attempting an enqueue does not enable reception on this link.
    pub(crate) fn try_request_packet(&mut self,actual:SessionBinding,send:impl FnOnce(Vec<u8>)->Result<(),String>)->Result<(),String>{
        self.try_request(actual,|r|send(encode_fleet_subscription(actual,r).map_err(|e|e.to_string())?))
    }
    /// Trusted Host connection only; subscription/binding, profile bounds,
    /// actual guest movement sent frontier and sequence are checked by the
    /// lane before it installs immutable confirmed readback. No payout.
    pub(crate) fn accept_pose_packet(&mut self,actual:SessionBinding,bytes:&[u8],guest_sent_through:u64)->Result<(),String>{
        let packet=decode_fleet_pose(actual,bytes).map_err(|e|e.to_string())?;
        self.accept(actual,packet,guest_sent_through)
    }
}

// The v4 lane uses fixed width records and prevalidates count/length before
// allocation. Do NOT add these Vec payloads to the legacy postcard enum:
// malformed v1 traffic must not reach an unbounded Vec decoder. These limits
// mirror canonical GlobalObjectMarks/GuestObjectReplica. Legacy CPU examples
// deliberately do not depend on the object renderer modules.
pub const MAX_OBJECT_WIRE_MARKS: usize = 262_144;
pub const MAX_OBJECT_WIRE_EDITS: usize = 4096;
const MAX_OBJECT_WIRE_MARKS_PER_ID: usize = 1024;
const OBJECT_RECORD: usize = 30;
const OBJECT_EDIT_RECORD: usize = 32;
const OBJECT_SNAPSHOT_HEADER: usize = 21;
const OBJECT_DELTA_HEADER: usize = 29;
pub const MAX_OBJECT_WIRE_BYTES: usize =
    HEADER_LEN + OBJECT_SNAPSHOT_HEADER + MAX_OBJECT_WIRE_MARKS * OBJECT_RECORD;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ObjectWireId {
    Vegetation(u64),
    Building { seed: u64, village: u32, slot: u8 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectWireMark {
    pub id: ObjectWireId,
    pub point_m: [f32; 3],
    pub radius_m: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectWireEdit {
    pub index: u16,
    pub mark: ObjectWireMark,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectWireSnapshot {
    pub revision: u64,
    pub entries: Vec<ObjectWireMark>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectWireDelta {
    pub base_revision: u64,
    pub revision: u64,
    pub edits: Vec<ObjectWireEdit>,
}
/// Host-only object packets are separate from v1/v2/v3 postcard HostPacket.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectHostPacket {
    Snapshot {
        sequence: u64,
        snapshot: ObjectWireSnapshot,
    },
    Delta {
        sequence: u64,
        delta: ObjectWireDelta,
    },
}
impl ObjectHostPacket {
    pub fn sequence(&self) -> u64 {
        match self {
            Self::Snapshot { sequence, .. } | Self::Delta { sequence, .. } => *sequence,
        }
    }
    pub fn revision(&self) -> u64 {
        match self {
            Self::Snapshot { snapshot, .. } => snapshot.revision,
            Self::Delta { delta, .. } => delta.revision,
        }
    }
}
/// Routing hint only, no authentication. Decoder verifies complete header and role.
pub fn is_object_frame(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && bytes[..8] == FOREST_WIRE_MAGIC
        && u32::from_le_bytes(bytes[8..12].try_into().unwrap()) == OBJECT_WIRE_VERSION
}
fn valid_object_mark(m: ObjectWireMark) -> bool {
    m.point_m
        .into_iter()
        .all(|v| v.is_finite() && v.abs() <= 4096.)
        && m.radius_m.is_finite()
        && (0.10..=128.).contains(&m.radius_m)
}
fn verify_object_packet(packet: &ObjectHostPacket) -> Result<(), WireError> {
    match packet {
        ObjectHostPacket::Snapshot { sequence, snapshot } => {
            if snapshot.entries.len() > MAX_OBJECT_WIRE_MARKS {
                return Err(WireError::Oversize);
            }
            if *sequence != 0
                || snapshot.revision == u64::MAX
                || snapshot.revision < snapshot.entries.len() as u64
                || (snapshot.entries.is_empty() && snapshot.revision != 0)
            {
                return Err(malformed("invalid object snapshot frontier"));
            }
            let mut last = None;
            let mut per = 0;
            for m in &snapshot.entries {
                if !valid_object_mark(*m) || last.is_some_and(|id| id > m.id) {
                    return Err(malformed("invalid object snapshot row"));
                }
                if last != Some(m.id) {
                    per = 0;
                    last = Some(m.id);
                }
                per += 1;
                if per > MAX_OBJECT_WIRE_MARKS_PER_ID {
                    return Err(WireError::Oversize);
                }
            }
        }
        ObjectHostPacket::Delta { sequence, delta } => {
            if delta.edits.len() > MAX_OBJECT_WIRE_EDITS {
                return Err(WireError::Oversize);
            }
            if *sequence == 0
                || *sequence == u64::MAX
                || delta.revision == u64::MAX
                || delta.revision <= delta.base_revision
                || delta.edits.is_empty()
                || delta.revision - delta.base_revision < delta.edits.len() as u64
            {
                return Err(malformed("invalid object delta frontier"));
            }
            let mut last = None;
            for e in &delta.edits {
                if !valid_object_mark(e.mark)
                    || usize::from(e.index) >= MAX_OBJECT_WIRE_MARKS_PER_ID
                    || last.is_some_and(|p| p >= (e.mark.id, e.index))
                {
                    return Err(malformed("invalid object delta row"));
                }
                last = Some((e.mark.id, e.index));
            }
        }
    }
    Ok(())
}
fn pack_object_mark(bytes: &mut Vec<u8>, m: ObjectWireMark) {
    let (tag, key, village, slot) = match m.id {
        ObjectWireId::Vegetation(id) => (0, id, 0, 0),
        ObjectWireId::Building {
            seed,
            village,
            slot,
        } => (1, seed, village, slot),
    };
    bytes.push(tag);
    bytes.extend(key.to_le_bytes());
    bytes.extend(village.to_le_bytes());
    bytes.push(slot);
    for value in [m.point_m[0], m.point_m[1], m.point_m[2], m.radius_m] {
        bytes.extend(value.to_bits().to_le_bytes());
    }
}
fn unpack_object_mark(row: &[u8]) -> Result<ObjectWireMark, WireError> {
    debug_assert_eq!(row.len(), OBJECT_RECORD);
    let key = u64::from_le_bytes(row[1..9].try_into().unwrap());
    let village = u32::from_le_bytes(row[9..13].try_into().unwrap());
    let slot = row[13];
    let id = match row[0] {
        0 if village == 0 && slot == 0 => ObjectWireId::Vegetation(key),
        1 => ObjectWireId::Building {
            seed: key,
            village,
            slot,
        },
        _ => return Err(malformed("invalid object mark ID kind/reserved bits")),
    };
    let field = |at: usize| f32::from_bits(u32::from_le_bytes(row[at..at + 4].try_into().unwrap()));
    Ok(ObjectWireMark {
        id,
        point_m: [field(14), field(18), field(22)],
        radius_m: field(26),
    })
}
/// Host-only encoder, existing authenticated binding supplied out of band.
pub fn encode_object_host(
    binding: SessionBinding,
    packet: &ObjectHostPacket,
) -> Result<Vec<u8>, WireError> {
    binding.validate()?;
    verify_object_packet(packet)?;
    let body_len = match packet {
        ObjectHostPacket::Snapshot { snapshot, .. } => {
            OBJECT_SNAPSHOT_HEADER + snapshot.entries.len() * OBJECT_RECORD
        }
        ObjectHostPacket::Delta { delta, .. } => {
            OBJECT_DELTA_HEADER + delta.edits.len() * OBJECT_EDIT_RECORD
        }
    };
    let mut bytes = Vec::with_capacity(HEADER_LEN + body_len);
    bytes.extend(FOREST_WIRE_MAGIC);
    bytes.extend(OBJECT_WIRE_VERSION.to_le_bytes());
    bytes.push(HOST_ROLE);
    bytes.extend([0u8; 3]);
    bytes.extend(binding.world.epoch.to_le_bytes());
    bytes.extend(binding.world.profile.to_le_bytes());
    bytes.extend(binding.peer.to_le_bytes());
    bytes.extend(binding.session.to_le_bytes());
    bytes.extend((body_len as u32).to_le_bytes());
    match packet {
        ObjectHostPacket::Snapshot { sequence, snapshot } => {
            bytes.push(0);
            bytes.extend(sequence.to_le_bytes());
            bytes.extend(snapshot.revision.to_le_bytes());
            bytes.extend((snapshot.entries.len() as u32).to_le_bytes());
            for m in &snapshot.entries {
                pack_object_mark(&mut bytes, *m);
            }
        }
        ObjectHostPacket::Delta { sequence, delta } => {
            bytes.push(1);
            bytes.extend(sequence.to_le_bytes());
            bytes.extend(delta.base_revision.to_le_bytes());
            bytes.extend(delta.revision.to_le_bytes());
            bytes.extend((delta.edits.len() as u32).to_le_bytes());
            for e in &delta.edits {
                bytes.extend(e.index.to_le_bytes());
                pack_object_mark(&mut bytes, e.mark);
            }
        }
    }
    debug_assert_eq!(bytes.len(), HEADER_LEN + body_len);
    Ok(bytes)
}
/// Validated framing and typed rows; exact world IDs and monotone mark growth
/// are subsequently checked by the existing GuestObjectReplica. Length/count
/// are checked BEFORE allocating any decoded records. Never use for guest input.
pub fn decode_object_host(
    expected: SessionBinding,
    bytes: &[u8],
) -> Result<ObjectHostPacket, WireError> {
    if bytes.len() > MAX_OBJECT_WIRE_BYTES {
        return Err(WireError::Oversize);
    }
    let (binding, body) = parse_header(bytes, HOST_ROLE)?;
    binding.ensure_expected(expected)?;
    if !is_object_frame(bytes) {
        return Err(WireError::UnexpectedPacket);
    }
    let Some(tag) = body.first() else {
        return Err(malformed("empty object lane"));
    };
    let (header, width, cap) = match tag {
        0 => (OBJECT_SNAPSHOT_HEADER, OBJECT_RECORD, MAX_OBJECT_WIRE_MARKS),
        1 => (
            OBJECT_DELTA_HEADER,
            OBJECT_EDIT_RECORD,
            MAX_OBJECT_WIRE_EDITS,
        ),
        _ => return Err(malformed("unknown object lane kind")),
    };
    if body.len() < header {
        return Err(malformed("truncated object lane header"));
    }
    let count = u32::from_le_bytes(body[header - 4..header].try_into().unwrap()) as usize;
    if count > cap {
        return Err(WireError::Oversize);
    }
    if header + count * width != body.len() {
        return Err(malformed("object lane count/length mismatch"));
    }
    let value = |at: usize| u64::from_le_bytes(body[at..at + 8].try_into().unwrap());
    let sequence = value(1);
    let packet = if *tag == 0 {
        let mut entries = Vec::with_capacity(count);
        for row in body[header..].chunks_exact(width) {
            entries.push(unpack_object_mark(row)?);
        }
        ObjectHostPacket::Snapshot {
            sequence,
            snapshot: ObjectWireSnapshot {
                revision: value(9),
                entries,
            },
        }
    } else {
        let mut edits = Vec::with_capacity(count);
        for row in body[header..].chunks_exact(width) {
            edits.push(ObjectWireEdit {
                index: u16::from_le_bytes(row[..2].try_into().unwrap()),
                mark: unpack_object_mark(&row[2..])?,
            });
        }
        ObjectHostPacket::Delta {
            sequence,
            delta: ObjectWireDelta {
                base_revision: value(9),
                revision: value(17),
                edits,
            },
        }
    };
    verify_object_packet(&packet)?;
    Ok(packet)
}
/// Use exclusively on the already authenticated trusted host connection's
/// first binary message, when the fresh peer/session assignment is unknown.
/// Expected world still comes from the explicit join metadata. Once returned,
/// use decode_host(expected binding) for all subsequent native traffic.
pub fn decode_welcome(
    expected_world: WorldIdentity,
    bytes: &[u8],
) -> Result<(SessionBinding, ReplicaSnapshot), WireError> {
    let (binding, body) = parse_header(bytes, HOST_ROLE)?;
    if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) != FOREST_WIRE_VERSION {
        return Err(WireError::UnexpectedPacket);
    }
    if binding.world != expected_world {
        return Err(WireError::ForeignWorld);
    }
    let packet = body_decode(body)?;
    verify_host(&packet, binding)?;
    let HostPacket::Welcome(snapshot) = packet else {
        return Err(WireError::UnexpectedPacket);
    };
    Ok((binding, snapshot))
}

/// Host should call authorize_session(peer,session) on the trusted connection
/// first. This helper proves the new binding is in that snapshot; guest does
/// not get to claim/advance a session via wire input.
pub fn welcome_packet(host: &FrostHost, binding: SessionBinding) -> Result<HostPacket, WireError> {
    binding.validate()?;
    let snapshot = host.snapshot();
    verify_snapshot_binding(&snapshot, binding)?;
    Ok(HostPacket::Welcome(snapshot))
}
/// Recover from a verified guest Resume. Existing replica history is the sole
/// replay source and snapshot fallback; no new heat or AreaReceipt is issued.
/// The packet batch is bounded by the existing history window, or one bounded
/// snapshot, followed by ReplayComplete (even on no missing updates).
pub fn recovery_packets(
    host: &FrostHost,
    binding: SessionBinding,
    after_sequence: u64,
) -> Result<Vec<HostPacket>, WireError> {
    binding.validate()?;
    // Snapshot once only on explicit recovery; verifies current binding even
    // on an empty history. No clone is done for normal incoming heat commands.
    let snapshot = host.snapshot();
    verify_snapshot_binding(&snapshot, binding)?;
    let mut packets = match host.replay_after(after_sequence)? {
        Replay::Deltas(deltas) => deltas
            .into_iter()
            .map(|p| HostPacket::Delta((*p).clone()))
            .collect::<Vec<_>>(),
        Replay::SnapshotRequired => vec![HostPacket::Snapshot(snapshot)],
    };
    packets.push(HostPacket::ReplayComplete {
        host_sequence: host.sequence(),
    });
    Ok(packets)
}

#[cfg(test)]
mod tests {
    use super::super::{
        replica::{AreaReceipt, GuestResult, HostResult},
        thaw::FINE_FACE_RESOLUTION,
    };
    use super::*;
    use std::{
        net::{Ipv4Addr, TcpListener, TcpStream},
        thread,
        time::{Duration, Instant},
    };
    use tungstenite::{Message, WebSocket};

    const WORLD: WorldIdentity = WorldIdentity {
        epoch: 11,
        profile: 72,
    };
    const PEER: u64 = 2;
    fn binding(session: u64) -> SessionBinding {
        SessionBinding::new(WORLD, PEER, session).unwrap()
    }
    #[test]
    fn v14_industry_view_uses_exact_separate_bounded_read_envelope(){
        let b=binding(1);let foreign=binding(2);
        let request=encode_industry_view_request(b).unwrap();
        assert_eq!(request.len(),HEADER_LEN+1);
        assert!(decode_industry_view_request(b,&request).is_ok());
        assert!(decode_industry_view_request(foreign,&request).is_err());
        assert!(decode_guest(b,&request).is_err());
        assert!(!is_story_request(&request)&&!is_remote_host_tools_frame(&request));
        // Raw header fixture only. Domain checks its own actual checksum
        // and terms, and can never accept this fabricated payload as state.
        let mut body=vec![0;80];
        body[..8].copy_from_slice(b"FRINDVW1");
        body[8..10].copy_from_slice(&1u16.to_le_bytes());
        body[12..20].copy_from_slice(&b.world.epoch.to_le_bytes());
        body[20..28].copy_from_slice(&b.world.profile.to_le_bytes());
        body[36..44].copy_from_slice(&7u64.to_le_bytes());
        body[44..52].copy_from_slice(&10u64.to_le_bytes());
        let reply=encode_industry_view_payload(b,body.clone()).unwrap();
        assert!(industry_view_frame_size_ok(&reply));
        assert_eq!(industry_view_payload_frontier(b,&reply).unwrap(),(7,10));
        assert_eq!(decode_industry_view_payload(b,&reply).unwrap().body(),body.as_slice());
        assert!(decode_industry_view_payload(foreign,&reply).is_err());
        assert!(decode_industry_view_request(b,&reply).is_err());
        assert!(decode_host(b,&reply).is_err());
        assert!(!is_compact_frost_frame(&reply)&&!is_compact_legacy_host_control(&reply));
        let mut malformed=reply.clone();
        malformed[HEADER_LEN+64..HEADER_LEN+66].copy_from_slice(&513u16.to_le_bytes());
        assert!(industry_view_payload_frontier(b,&malformed).is_err());
        malformed.resize(MAX_INDUSTRY_VIEW_WIRE_BYTES+1,0);
        assert!(!industry_view_frame_size_ok(&malformed));
    }
    #[test]
    fn v13_observation_has_distinct_bounded_authenticated_header(){
        let b=binding(1);let foreign=binding(2);
        let request=encode_remote_host_tools_request(b,RemoteHostToolsRequest::Subscribe).unwrap();
        assert_eq!(u32::from_le_bytes(request[8..12].try_into().unwrap()),13);
        assert!(remote_host_tools_frame_size_ok(&request));
        assert_eq!(decode_remote_host_tools_request(b,&request).unwrap(),RemoteHostToolsRequest::Subscribe);
        assert!(decode_remote_host_tools_request(foreign,&request).is_err());
        assert!(decode_guest(b,&request).is_err());
        assert!(decode_remote_host_breath_request(b,&request).is_err());
        let equipment=RemoteHostToolEquipment{index:1,generation:2};
        let reply=RemoteHostToolsReply::Frame(RemoteHostToolsFrame{
            stamp:RemoteHostToolStamp{host_session:19,generation:2,index:Some(1),source_sequence:8,confirmed_frame:4,configured_owner_bits:None},
            events:[Some(RemoteHostToolEvent::Direct{equipment,command_sequence:3,source_sequence:7,
                ray:ActionRay{eye_body:[2001.7,0.,0.],forward_body:[0.,0.,1.]},
                contact:ActionContact::Ground{point_body:[2001.7,0.,1.],normal_body:[1.,0.,0.],changed:true}}),None,None,None],
        });
        let bytes=encode_remote_host_tools_reply(b,reply).unwrap();
        assert!(remote_host_tools_frame_size_ok(&bytes));
        assert_eq!(decode_remote_host_tools_reply(b,&bytes).unwrap(),reply);
        assert!(decode_remote_host_tools_reply(foreign,&bytes).is_err());
        assert!(decode_host(b,&bytes).is_err());
        assert!(decode_remote_host_breath_reply(b,&bytes).is_err());
        assert!(!is_compact_frost_frame(&bytes));
        let mut oversized=bytes.clone();oversized.resize(MAX_REMOTE_TOOLS_HOST_BYTES+1,0);
        assert!(!remote_host_tools_frame_size_ok(&oversized));assert!(decode_remote_host_tools_reply(b,&oversized).is_err());
        let mut wrong=bytes;wrong[12]=GUEST_ROLE;assert!(decode_remote_host_tools_reply(b,&wrong).is_err());
        let v11=encode_remote_host_breath_reply(b,RemoteHostBreathReply::Ready).unwrap();
        assert!(is_remote_host_breath_frame(&v11));assert!(!is_remote_host_tools_frame(&v11));
        assert_eq!(decode_remote_host_breath_reply(b,&v11).unwrap(),RemoteHostBreathReply::Ready);
        assert!(decode_remote_host_tools_reply(b,&v11).is_err());
    }
    #[test]
    fn compact_control_preflight_refuses_old_paid_discriminants(){
        let b=binding(1);
        let ack=encode_host(b,&HostPacket::Ack{accepted_through:1,host_sequence:1}).unwrap();
        assert!(is_compact_legacy_host_control(&ack));
        let m=encode_host(b,&HostPacket::MovementAck{accepted_through:1}).unwrap();
        assert!(is_compact_legacy_host_control(&m));
        let old=encode_host(b,&HostPacket::ReplayComplete{host_sequence:1}).unwrap();
        assert!(!is_compact_legacy_host_control(&old));
        let mut bad=ack.clone();bad[HEADER_LEN]=1;
        assert!(!is_compact_legacy_host_control(&bad));
        bad=ack;bad[HEADER_LEN]=2;
        assert!(!is_compact_legacy_host_control(&bad));
    }
    #[test]
    fn story_request_is_separate_and_exactly_bound(){
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},2,9).unwrap();
        let request=encode_story_request(b).unwrap();
        assert_eq!(request.len(),HEADER_LEN+1);assert!(is_story_request(&request));
        assert!(decode_story_request(b,&request).is_ok());
        assert!(decode_guest(b,&request).is_err());
        assert!(decode_story_request(SessionBinding{session:10,..b},&request).is_err());
        let mut bad=request.clone();bad[HEADER_LEN]=1;assert!(decode_story_request(b,&bad).is_err());
        bad=request.clone();bad.push(0);assert!(decode_story_request(b,&bad).is_err());
        assert!(!is_story_request(&encode_guest(b,&GuestRequest::EnablePoseReplication).unwrap()));
        // Preflight only, never claims checksum/actual story acceptance.
        let mut raw=Vec::new();raw.extend(b"FRSTORY1");raw.extend(1u16.to_le_bytes());raw.extend([0;2]);
        for n in [b.world.epoch,b.world.profile,b.peer,b.session,12,0,0]{raw.extend(n.to_le_bytes());}
        raw.extend(0u32.to_le_bytes());raw.extend(0u64.to_le_bytes());
        assert_eq!(story_host_frontier(b,&raw).unwrap(),12);
        assert!(story_host_frontier(SessionBinding{peer:3,..b},&raw).is_err());
        let mut compact=raw.clone();compact[..8].copy_from_slice(b"FRSTORC1");
        assert!(is_any_story_host_frame(&compact));
        assert!(is_any_story_host_frame(&raw));
        assert!(!is_story_host_frame(&compact));
        assert_eq!(compact_story_host_frontier(b,&compact).unwrap(),12);
        assert!(compact_story_host_frontier(b,&raw).is_err());
        assert!(story_host_frontier(b,&compact).is_err());
        assert!(compact_story_host_frontier(SessionBinding{session:10,..b},&compact).is_err());
        raw.push(0);assert!(story_host_frontier(b,&raw).is_err());
    }
    #[test]
    fn world_time_opt_in_is_bounded_and_exactly_binding_scoped() {
        let b = binding(1);
        let request = encode_guest(b, &GuestRequest::EnableWorldTimeReplication).unwrap();
        assert_eq!(u32::from_le_bytes(request[8..12].try_into().unwrap()), WORLD_TIME_WIRE_VERSION);
        assert_eq!(*decode_guest(b,&request).unwrap().request(), GuestRequest::EnableWorldTimeReplication);
        let mut clock = crate::global_world_time::GlobalWorldTime::fresh(WORLD.profile).unwrap();
        clock.advance_confirmed(1,0.07).unwrap();
        let state = clock.snapshot();
        let packet = HostPacket::WorldTimeSnapshot(state);
        let bytes = encode_host(b,&packet).unwrap();
        assert!(bytes.len() <= MAX_WORLD_TIME_WIRE_BYTES);
        assert_eq!(decode_host(b,&bytes).unwrap(),packet);
        assert_eq!(decode_host(binding(2),&bytes).unwrap_err(),WireError::ForeignSession);
        let foreign = SessionBinding::new(WorldIdentity{epoch:WORLD.epoch+1,..WORLD}, PEER,1).unwrap();
        assert_eq!(decode_host(foreign,&bytes).unwrap_err(),WireError::ForeignWorld);
        let invalid = WorldTimeSnapshot{authority_profile:WORLD.profile+1,..state};
        assert!(encode_host(b,&HostPacket::WorldTimeSnapshot(invalid)).is_err());
        // Existing v1 status stays v1; no opt-in changes its discriminant/codec.
        let ack = encode_host(b,&HostPacket::Ack{accepted_through:1,host_sequence:1}).unwrap();
        assert_eq!(u32::from_le_bytes(ack[8..12].try_into().unwrap()),FOREST_WIRE_VERSION);
    }
    #[test]
    fn fleet_v6_complete_binding_codec_and_owned_lane_are_isolated_from_v1_to_v5() {
        let b=binding(1);
        let terms=std::array::from_fn(|i|FrozenTierTerms{
            tier:FleetTier::ALL[i],travel_speed_m_s:20.,max_altitude_m:if i==1||i==4{100.}else{0.},capacity_kwh:10.,
            can_heat:i>=2,width_m:if i>=2{12.}else{0.},aim_m:if i>=2{25.}else{0.},front_fan_m:0.,front_lead_m:0.,
            front_z_m:0.,aux_y_m:0.,aux_z_m:0.,
        cessna_flight:None,});
        let limits=FleetWireLimits::from_frozen_terms(WORLD.profile,2000.,terms).unwrap();
        let mut h=HostFleetLane::new(b,limits.clone()).unwrap();let mut g=GuestFleetLane::new(b,limits).unwrap();
        let r=encode_fleet_subscription(b,FleetSubscription::SubscribeHostFleetPose).unwrap();
        assert!(is_fleet_frame(&r));assert!(r.len()<=MAX_FLEET_GUEST_WIRE_BYTES);
        assert!(matches!(decode_guest(b,&r),Err(WireError::UnexpectedPacket)));
        assert_eq!(decode_fleet_subscription(binding(2),&r).unwrap_err(),WireError::ForeignSession);
        let mut wrong=r.clone();wrong[12]=HOST_ROLE;
        assert_eq!(decode_fleet_subscription(b,&wrong).unwrap_err(),WireError::WrongDirection);
        let old=encode_guest(b,&GuestRequest::EnablePoseReplication).unwrap();
        assert!(matches!(decode_fleet_subscription(b,&old),Err(WireError::UnexpectedPacket)));
        assert_eq!(*decode_guest(b,&old).unwrap().request(),GuestRequest::EnablePoseReplication);
        let mut oversized=r.clone();oversized.resize(MAX_FLEET_GUEST_WIRE_BYTES+1,0);
        assert_eq!(decode_fleet_subscription(b,&oversized).unwrap_err(),WireError::Oversize);
        // Actual owned lane allocates a subscription only after control queue
        // success and host sequence only after presentation slot succeeds.
        assert!(g.try_request_packet(b,|_|Err("queue full".into())).is_err());
        g.try_request_packet(b,|bytes|h.accept_subscription_packet(b,&bytes)).unwrap();
        let foot=BodyPose{foot_body:[0.,2000.,0.],heading:[0.,0.,-1.],camera_origin:[0.,2001.6,0.],
            camera_forward:[0.,0.,-1.],camera_up:[0.,1.,0.],camera_right:[1.,0.,0.],grounded:true,crouched:false};
        let candidate=FleetPoseFrame{sequence:0,host_tick:1,confirmed_frame:1,source_sequence:0,object_revision:0,
            guest_accepted_through:0,guest_simulated_through:0,host:HostPresence::Driver{rig_generation:3},guest:foot,
            vehicle:Some(FleetRigPose{generation:3,tier:FleetTier::GClass,origin_body:[0.,2000.,0.],forward:[0.,0.,-1.],
                up:[0.,1.,0.],altitude_m:0.,speed_m_s:0.,steer:0.,battery_kwh:10.,work:Default::default()})};
        assert!(!h.try_publish_packet(b,candidate,0,|bytes|{assert_eq!(decode_fleet_pose(b,&bytes).unwrap().sequence,1);Ok(false)}).unwrap());
        assert!(h.try_publish_packet(b,candidate,0,|bytes|{
            assert!(is_fleet_frame(&bytes));assert!(bytes.len()<=MAX_FLEET_HOST_WIRE_BYTES);
            assert!(matches!(decode_host(b,&bytes),Err(WireError::UnexpectedPacket)));
            assert_eq!(decode_fleet_pose(binding(2),&bytes).unwrap_err(),WireError::ForeignSession);
            let mut large=bytes.clone();large.resize(MAX_FLEET_HOST_WIRE_BYTES+1,0);
            assert_eq!(decode_fleet_pose(b,&large).unwrap_err(),WireError::Oversize);
            g.accept_pose_packet(b,&bytes,0)?;Ok(true)
        }).unwrap());
        assert_eq!(g.confirmed(b).unwrap().host,HostPresence::Driver{rig_generation:3});
        assert!(g.confirmed(binding(2)).is_none());
        // Old status and object/pose selectors remain their original kinds.
        assert_eq!(u32::from_le_bytes(old[8..12].try_into().unwrap()),POSE_WIRE_VERSION);
        let ack=encode_host(b,&HostPacket::Ack{accepted_through:1,host_sequence:1}).unwrap();
        assert_eq!(u32::from_le_bytes(ack[8..12].try_into().unwrap()),FOREST_WIRE_VERSION);
        assert!(!is_fleet_frame(&ack));
    }
    fn host() -> FrostHost {
        let mut h = FrostHost::new(
            WORLD,
            FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap(),
        )
        .unwrap();
        h.authorize_session(1, 1).unwrap();
        h.authorize_session(PEER, 1).unwrap();
        h
    }
    fn intent(sequence: u64, target: DVec3) -> GuestRequest {
        GuestRequest::Heat(GuestHeatIntent {
            sequence,
            target_direction: target.to_array(),
        })
    }
    fn authorized(binding: SessionBinding, request: GuestRequest, center: DVec3) -> AuthorizedThaw {
        let bytes = encode_guest(binding, &request).unwrap();
        decode_guest(binding, &bytes)
            .unwrap()
            .authorize_heat(|_, _| {
                Ok(HostHeatGrant {
                    center,
                    radius_m: (0.01 / std::f64::consts::PI).sqrt(),
                    budget_m2: 0.01,
                })
            })
            .unwrap()
    }
    fn apply(host: &mut FrostHost, command: AuthorizedThaw) -> (HostPacket, f64) {
        let HostResult::Accepted { delta, receipt } = host.apply(command).unwrap() else {
            panic!("expected new host command")
        };
        (
            HostPacket::Delta((*delta).clone()),
            receipt.map_or(0.0, AreaReceipt::into_area_m2),
        )
    }
    fn send(ws: &mut WebSocket<TcpStream>, bytes: Vec<u8>) {
        ws.send(Message::Binary(bytes.into())).unwrap();
    }
    fn recv(ws: &mut WebSocket<TcpStream>) -> Vec<u8> {
        match ws.read().unwrap() {
            Message::Binary(bytes) => bytes.to_vec(),
            other => panic!("expected binary message, got {other:?}"),
        }
    }
    fn stream_timeouts(stream: &TcpStream) {
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(8)))
            .unwrap();
    }
    fn accept_local(listener: &TcpListener) -> WebSocket<TcpStream> {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            match listener.accept() {
                Ok((stream, address)) => {
                    assert!(address.ip().is_loopback());
                    stream.set_nonblocking(false).unwrap();
                    stream_timeouts(&stream);
                    return tungstenite::accept(stream).unwrap();
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("loopback accept: {e}"),
            }
        }
    }
    fn connect_local(addr: std::net::SocketAddr) -> WebSocket<TcpStream> {
        assert!(addr.ip().is_loopback());
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap();
        stream_timeouts(&stream);
        tungstenite::client(format!("ws://{addr}/"), stream)
            .unwrap()
            .0
    }

    #[test]
    fn actual_loopback_websocket_rejoin_sessions_and_duplicate_no_payout() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let mut h = host();
            let s1 = binding(1);
            let mut ws = accept_local(&listener);
            send(
                &mut ws,
                encode_host(s1, &welcome_packet(&h, s1).unwrap()).unwrap(),
            );
            let first = decode_guest(s1, &recv(&mut ws)).unwrap();
            // Test host fixture's equipped breath and actual contact at X;
            // client's non-authoritative hint cannot prescribe a different
            // area/radius, and the grant originates entirely on this side.
            let cmd = first
                .authorize_heat(|peer, hint| {
                    assert_eq!(peer, s1);
                    assert_eq!(hint.sequence, 1);
                    Ok(HostHeatGrant {
                        center: DVec3::X,
                        radius_m: (0.01 / std::f64::consts::PI).sqrt(),
                        budget_m2: 0.01,
                    })
                })
                .unwrap();
            let (delta, first_paid) = apply(&mut h, cmd);
            assert!((0.0099..=0.01).contains(&first_paid));
            send(&mut ws, encode_host(s1, &delta).unwrap());
            let duplicate = decode_guest(s1, &recv(&mut ws))
                .unwrap()
                .authorize_heat(|_, _| {
                    Ok(HostHeatGrant {
                        center: DVec3::X,
                        radius_m: (0.01 / std::f64::consts::PI).sqrt(),
                        budget_m2: 0.01,
                    })
                })
                .unwrap();
            assert!(matches!(
                h.apply(duplicate),
                Ok(HostResult::Duplicate {
                    accepted_through: 1
                })
            ));
            assert_eq!(h.area_m2(), first_paid);
            send(
                &mut ws,
                encode_host(
                    s1,
                    &HostPacket::Ack {
                        accepted_through: 1,
                        host_sequence: h.sequence(),
                    },
                )
                .unwrap(),
            );
            // End first real connection. Host works while guest is absent.
            drop(ws);
            let local = AuthorizedThaw {
                world: WORLD,
                id: CommandId {
                    peer: 1,
                    session: 1,
                    sequence: 1,
                },
                center: DVec3::Y,
                radius_m: (0.01 / std::f64::consts::PI).sqrt(),
                budget_m2: 0.01,
            };
            let (_, local_paid) = apply(&mut h, local);
            assert!((0.0099..=0.01).contains(&local_paid));
            h.authorize_session(PEER, 2).unwrap();
            let s2 = binding(2);
            let mut ws = accept_local(&listener);
            send(
                &mut ws,
                encode_host(s2, &welcome_packet(&h, s2).unwrap()).unwrap(),
            );
            // Stale first-session bytes on this genuinely new connection fail
            // before host authorization can even run again.
            assert_eq!(
                decode_guest(s2, &recv(&mut ws)).unwrap_err(),
                WireError::ForeignSession
            );
            let resume = decode_guest(s2, &recv(&mut ws)).unwrap();
            let GuestRequest::Resume { after_sequence } = *resume.request() else {
                panic!("resume expected")
            };
            for packet in recovery_packets(&h, s2, after_sequence).unwrap() {
                send(&mut ws, encode_host(s2, &packet).unwrap());
            }
            let next = decode_guest(s2, &recv(&mut ws))
                .unwrap()
                .authorize_heat(|_, _| {
                    Ok(HostHeatGrant {
                        center: DVec3::Z,
                        radius_m: (0.01 / std::f64::consts::PI).sqrt(),
                        budget_m2: 0.01,
                    })
                })
                .unwrap();
            let (delta, next_paid) = apply(&mut h, next);
            assert!((0.0099..=0.01).contains(&next_paid));
            send(&mut ws, encode_host(s2, &delta).unwrap());
            let paid = first_paid + local_paid + next_paid;
            assert_eq!(paid.to_bits(), h.area_m2().to_bits());
            (h.snapshot(), paid)
        });
        let mut ws = connect_local(address);
        let (s1, snapshot) = decode_welcome(WORLD, &recv(&mut ws)).unwrap();
        assert_eq!(s1, binding(1));
        let mut guest = FrostGuest::join(snapshot).unwrap();
        let initial = encode_guest(s1, &intent(1, DVec3::NEG_Z)).unwrap(); // host replaces aim hint in fixture
        send(&mut ws, initial.clone());
        let HostPacket::Delta(delta) = decode_host(s1, &recv(&mut ws)).unwrap() else {
            panic!("delta expected")
        };
        assert_eq!(guest.apply(&delta).unwrap(), GuestResult::Applied);
        assert_eq!(guest.sequence(), 1);
        send(&mut ws, initial.clone());
        assert_eq!(
            decode_host(s1, &recv(&mut ws)).unwrap(),
            HostPacket::Ack {
                accepted_through: 1,
                host_sequence: 1
            }
        );
        drop(ws);
        let before = guest.sequence();
        let mut ws = connect_local(address);
        let (s2, snapshot) = decode_welcome(WORLD, &recv(&mut ws)).unwrap();
        assert_eq!(s2, binding(2));
        guest.resync(snapshot).unwrap();
        assert_eq!(guest.sequence(), 2);
        send(&mut ws, initial);
        send(
            &mut ws,
            encode_guest(
                s2,
                &GuestRequest::Resume {
                    after_sequence: before,
                },
            )
            .unwrap(),
        );
        let HostPacket::Delta(replay) = decode_host(s2, &recv(&mut ws)).unwrap() else {
            panic!("history delta expected")
        };
        assert_eq!(replay.sequence, 2);
        assert_eq!(guest.apply(&replay).unwrap(), GuestResult::Duplicate);
        assert_eq!(
            decode_host(s2, &recv(&mut ws)).unwrap(),
            HostPacket::ReplayComplete { host_sequence: 2 }
        );
        send(&mut ws, encode_guest(s2, &intent(1, DVec3::Z)).unwrap());
        let HostPacket::Delta(delta) = decode_host(s2, &recv(&mut ws)).unwrap() else {
            panic!("new session delta expected")
        };
        assert_eq!(guest.apply(&delta).unwrap(), GuestResult::Applied);
        let (host, paid) = server.join().unwrap();
        assert_eq!(guest.sequence(), 3);
        assert_eq!(guest.surface().snapshot(), host.frost);
        assert_eq!(guest.area_m2().to_bits(), paid.to_bits());
        println!(
            "FOREST_WIRE_LOOPBACK connections=2 host_seq=3 area_m2={paid:.9} stale_session_rejected=true duplicate_payout=0"
        );
    }

    #[test]
    fn guest_malformed_legacy_wrong_role_world_session_and_budget_tail_reject() {
        let b = binding(1);
        let bytes = encode_guest(b, &intent(1, DVec3::X)).unwrap();
        assert!(bytes.len() <= MAX_GUEST_WIRE_BYTES);
        assert!(decode_guest(b, &bytes).is_ok());
        let mut foreign = bytes.clone();
        foreign[..8].copy_from_slice(b"EISPLAN1");
        assert_eq!(
            decode_guest(b, &foreign).unwrap_err(),
            WireError::ForeignProtocol
        );
        let mut wrong = bytes.clone();
        wrong[8..12].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(
            decode_guest(b, &wrong).unwrap_err(),
            WireError::WrongVersion { received: 99 }
        );
        let mut wrong = bytes.clone();
        wrong[12] = HOST_ROLE;
        assert_eq!(
            decode_guest(b, &wrong).unwrap_err(),
            WireError::WrongDirection
        );
        let mut wrong = bytes.clone();
        wrong[13] = 1;
        assert!(decode_guest(b, &wrong).is_err());
        let mut wrong = bytes.clone();
        wrong[16..24].copy_from_slice(&99u64.to_le_bytes());
        assert_eq!(
            decode_guest(b, &wrong).unwrap_err(),
            WireError::ForeignWorld
        );
        let mut wrong = bytes.clone();
        wrong[32..40].copy_from_slice(&88u64.to_le_bytes());
        assert_eq!(
            decode_guest(b, &wrong).unwrap_err(),
            WireError::ForeignSession
        );
        assert_eq!(
            decode_guest(binding(2), &bytes).unwrap_err(),
            WireError::ForeignSession
        );
        assert!(decode_guest(b, &bytes[..bytes.len() - 1]).is_err());
        let mut wrong = bytes.clone();
        wrong[48..52].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode_guest(b, &wrong).unwrap_err(), WireError::Oversize);
        assert_eq!(
            decode_guest(b, &vec![0; MAX_GUEST_WIRE_BYTES + 1]).unwrap_err(),
            WireError::Oversize
        );
        // Trying to append encoded forged budget/radius fields cannot be
        // interpreted as valid HeatIntent even with a corrected body length.
        let mut forged = bytes.clone();
        forged.extend(1e9_f64.to_le_bytes());
        forged.extend(500.0_f64.to_le_bytes());
        let forged_length = (forged.len() - HEADER_LEN) as u32;
        forged[48..52].copy_from_slice(&forged_length.to_le_bytes());
        assert!(
            matches!(decode_guest(b,&forged),Err(WireError::Malformed(s)) if s.contains("trailing bytes"))
        );
        for invalid in [
            intent(0, DVec3::X),
            intent(1, DVec3::ZERO),
            intent(1, DVec3::new(f64::NAN, 0., 0.)),
            intent(1, DVec3::new(100., 0., 0.)),
        ] {
            assert!(encode_guest(b, &invalid).is_err());
            let malicious = frame(b, GUEST_ROLE, &invalid).unwrap();
            assert!(decode_guest(b, &malicious).is_err());
        }
        let denied = decode_guest(b, &bytes)
            .unwrap()
            .authorize_heat(|_, _| Err("host reach denied".into()));
        assert!(matches!(denied, Err(WireError::HostAuthorization(_))));
    }

    #[test]
    fn host_snapshot_delta_binding_and_semantics_are_checked_before_application() {
        let b = binding(1);
        let mut h = host();
        let welcome = welcome_packet(&h, b).unwrap();
        let bytes = encode_host(b, &welcome).unwrap();
        assert_eq!(decode_host(b, &bytes).unwrap(), welcome);
        assert!(
            decode_welcome(
                WorldIdentity {
                    epoch: 99,
                    profile: 72
                },
                &bytes
            )
            .is_err()
        );
        let HostPacket::Welcome(mut bad) = welcome.clone() else {
            panic!()
        };
        bad.world.epoch += 1;
        let packet = HostPacket::Welcome(bad);
        assert!(encode_host(b, &packet).is_err());
        assert!(decode_host(b, &frame(b, HOST_ROLE, &packet).unwrap()).is_err());
        let HostPacket::Welcome(mut bad) = welcome.clone() else {
            panic!()
        };
        bad.peers.retain(|p| p.peer != PEER);
        assert_eq!(
            encode_host(b, &HostPacket::Welcome(bad)).unwrap_err(),
            WireError::ForeignSession
        );
        let HostPacket::Welcome(mut bad) = welcome else {
            panic!()
        };
        bad.authoritative_area_m2 = 9.0;
        let packet = HostPacket::Welcome(bad);
        assert!(decode_host(b, &frame(b, HOST_ROLE, &packet).unwrap()).is_err());
        let (packet, _) = apply(&mut h, authorized(b, intent(1, DVec3::X), DVec3::X));
        let HostPacket::Delta(mut invalid) = packet.clone() else {
            panic!()
        };
        invalid.frost.changed_cells = 0;
        assert!(encode_host(b, &HostPacket::Delta(invalid.clone())).is_err());
        assert!(
            decode_host(
                b,
                &frame(b, HOST_ROLE, &HostPacket::Delta(invalid)).unwrap()
            )
            .is_err()
        );
        let HostPacket::Delta(mut invalid) = packet.clone() else {
            panic!()
        };
        invalid.frost.newly_thawed_m2 *= 100.0;
        invalid.authoritative_area_m2 *= 100.0;
        assert!(
            decode_host(
                b,
                &frame(b, HOST_ROLE, &HostPacket::Delta(invalid)).unwrap()
            )
            .is_err()
        );
        let HostPacket::Delta(mut invalid) = packet.clone() else {
            panic!()
        };
        invalid.frost.changed_tiles[0].key.x = u32::MAX;
        assert!(
            decode_host(
                b,
                &frame(b, HOST_ROLE, &HostPacket::Delta(invalid)).unwrap()
            )
            .is_err()
        );
        let bytes = encode_host(b, &packet).unwrap();
        assert_eq!(
            decode_host(binding(2), &bytes).unwrap_err(),
            WireError::ForeignSession
        );
        assert_eq!(
            decode_welcome(WORLD, &bytes).unwrap_err(),
            WireError::UnexpectedPacket
        );
        assert!(
            encode_host(
                b,
                &HostPacket::Ack {
                    accepted_through: 4,
                    host_sequence: 2
                }
            )
            .is_err()
        );
    }

    #[test]
    fn history_gap_and_restart_snapshot_recovery_without_new_receipts() {
        let b = binding(1);
        let mut h = host();
        let mut guest = FrostGuest::join(h.snapshot()).unwrap();
        let (first, a) = apply(&mut h, authorized(b, intent(1, DVec3::X), DVec3::X));
        let (second, c) = apply(&mut h, authorized(b, intent(2, DVec3::Y), DVec3::Y));
        let HostPacket::Delta(delta) = second else {
            panic!()
        };
        assert!(matches!(
            guest.apply(&delta),
            Err(ReplicaError::DeltaGap { .. })
        ));
        assert_eq!(guest.sequence(), 0);
        let packets = recovery_packets(&h, b, 0).unwrap();
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[0], first);
        for packet in packets {
            if let HostPacket::Delta(delta) =
                decode_host(b, &encode_host(b, &packet).unwrap()).unwrap()
            {
                assert_eq!(guest.apply(&delta).unwrap(), GuestResult::Applied);
            }
        }
        assert_eq!(guest.surface().snapshot(), h.surface().snapshot());
        let old = h.snapshot();
        let h = FrostHost::restore(old.clone()).unwrap();
        let packets = recovery_packets(&h, b, 0).unwrap();
        assert_eq!(packets.len(), 2);
        let HostPacket::Snapshot(snapshot) =
            decode_host(b, &encode_host(b, &packets[0]).unwrap()).unwrap()
        else {
            panic!()
        };
        guest.resync(snapshot).unwrap();
        assert_eq!(guest.area_m2().to_bits(), (a + c).to_bits());
        assert_eq!(h.snapshot(), old);
        assert!(matches!(
            recovery_packets(&h, b, 3),
            Err(WireError::Replica(ReplicaError::FutureSequence))
        ));
        assert_eq!(
            recovery_packets(&h, binding(2), 2).unwrap_err(),
            WireError::ForeignSession
        );
    }
}
