//! E249 CPU preparation: one authoritative frost owner and read-only replicas.
//! Transport must authenticate the peer, authorize the reach/radius/budget from the
//! host's equipped profile, and route host packets on a trusted channel. This
//! module deliberately does not implement transport, prediction or economy payout.

use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc,Weak};

use super::thaw::{BeforeTiles, FrostSnapshot, FrostSurface, FrostTileState, ThawDelta};

#[path = "compact_paid_area.rs"]
mod compact_paid_area;
#[path = "compact_replica_codec.rs"]
mod compact_replica_codec;
pub use compact_paid_area::CompactPaidArea;
pub use compact_replica_codec::{decode_compact_replica,encode_compact_replica,MAX_COMPACT_REPLICA_BYTES};

pub const REPLICA_VERSION: u16 = 1;
const MAX_PEERS: usize = 64;
const HISTORY_PACKETS: usize = 64;
const HISTORY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldIdentity {
    pub epoch: u64,
    /// Host-defined token for the exact world/economy configuration.
    pub profile: u64,
}

impl WorldIdentity {
    fn valid(self) -> bool {
        self.epoch != 0 && self.profile != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandId {
    pub peer: u64,
    pub session: u64,
    pub sequence: u64,
}

/// Internal host command, not a wire request. Caller already authorized reach
/// and budget from host equipment/profile. Never deserialize from a guest.
#[derive(Clone, Copy, Debug)]
pub struct AuthorizedThaw {
    pub world: WorldIdentity,
    pub id: CommandId,
    pub center: DVec3,
    pub radius_m: f64,
    pub budget_m2: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PeerFrontier {
    pub peer: u64,
    pub session: u64,
    pub sequence: u64,
}

/// Persist alongside the authoritative economy save. The last accepted command
/// of each peer survives restart; do not restore an older economy save alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplicaSnapshot {
    pub version: u16,
    pub world: WorldIdentity,
    pub sequence: u64,
    pub authoritative_area_m2: f64,
    pub peers: Vec<PeerFrontier>,
    pub frost: FrostSnapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplicaDelta {
    pub version: u16,
    pub world: WorldIdentity,
    pub sequence: u64,
    pub accepted: CommandId,
    pub authoritative_area_m2: f64,
    pub frost: ThawDelta,
}

/// Explicit compact bootstrap/checkpoint metadata. Frost is carried once
/// by the separate compact codec, not duplicated in this frontier.
pub const COMPACT_REPLICA_VERSION:u16=1;
#[derive(Clone, Debug, PartialEq)]
pub struct CompactReplicaMeta {
    pub version:u16,
    pub world:WorldIdentity,
    pub sequence:u64,
    pub area:CompactPaidArea,
    pub peers:Vec<PeerFrontier>,
}
impl CompactReplicaMeta {
    pub fn validate(&self,surface:&FrostSurface,expected:WorldIdentity)->Result<(),ReplicaError>{
        if self.version!=COMPACT_REPLICA_VERSION||self.world!=expected||!self.world.valid()
            ||!surface.is_compact(){return Err(ReplicaError::ForeignWorld);}
        validate_peers(&self.peers,self.sequence)?;
        if self.sequence==0&&(surface.stored_tiles()!=0||self.area.value()!=0.||self.area.correction()!=0.){
            return Err(ReplicaError::Malformed("compact progress without actual source frontier".into()));
        }
        if !self.area.matches_physical(surface.thawed_area_m2()){
            return Err(ReplicaError::Malformed("compact frontier area disagrees with actual frost".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum AreaTracker {
    Legacy(f64),
    Compact(CompactPaidArea),
}
impl AreaTracker {
    fn value(self)->f64{match self{Self::Legacy(v)=>v,Self::Compact(v)=>v.value()}}
    fn compact(self)->Option<CompactPaidArea>{match self{Self::Legacy(_)=>None,Self::Compact(v)=>Some(v)}}
    fn after(self,area:f64)->Result<Self,ReplicaError>{
        match self{
            // Exact original reduction order and wire bits.
            Self::Legacy(v)=>Ok(Self::Legacy(v+area)),
            Self::Compact(v)=>v.after_receipt(area).map(Self::Compact)
                .map_err(|e|ReplicaError::Malformed(e.into())),
        }
    }
}

/// Only produced by a new host operation, never from a guest packet, snapshot,
/// history or duplicate. Not Clone or serializable: consume once at payout.
#[derive(Debug)]
#[must_use]
pub struct AreaReceipt {
    world: WorldIdentity,
    sequence: u64,
    id: CommandId,
    area_m2: f64,
    compact_frontier:Option<(CompactPaidArea,CompactPaidArea)>,
}

impl AreaReceipt {
    pub fn world(&self) -> WorldIdentity {
        self.world
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn id(&self) -> CommandId {
        self.id
    }
    /// Before/after of this single new accepted positive compact receipt.
    /// The future selected wallet must consume this exact typed frontier,
    /// never replay it from an ACK, bootstrap or duplicate.
    pub fn compact_frontier(&self)->Option<(CompactPaidArea,CompactPaidArea)>{
        self.compact_frontier
    }
    pub fn into_area_m2(self) -> f64 {
        self.area_m2
    }
}

#[derive(Debug)]
pub enum HostResult {
    Accepted {
        delta: Arc<ReplicaDelta>,
        receipt: Option<AreaReceipt>,
    },
    /// A replay receives ACK, but never a second receipt. Use history/snapshot
    /// if its previous authoritative packet was lost.
    Duplicate { accepted_through: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReplicaError {
    ForeignWorld,
    InvalidIdentity,
    UnknownPeer,
    StaleSession,
    InvalidCommand,
    Exhausted,
    PeerCapacity,
    CommandGap { expected: u64, received: u64 },
    DeltaGap { expected: u64, received: u64 },
    Malformed(String),
    StaleSnapshot,
    FutureSequence,
}

#[derive(Debug)]
pub enum Replay {
    Deltas(Vec<Arc<ReplicaDelta>>),
    SnapshotRequired,
}

/// Ephemeral identity of the last actual accepted Compact delta. The weak
/// Arc never retains an extra Frost mask or changed tile allocation. It
/// is not another wallet/receipt owner and is deliberately never restored.
struct LastCompactDelta {
    delta:Weak<ReplicaDelta>,
    before:CompactPaidArea,
    after:CompactPaidArea,
}
pub struct FrostHost {
    world: WorldIdentity,
    surface: FrostSurface,
    sequence: u64,
    area: AreaTracker,
    peers: BTreeMap<u64, PeerFrontier>,
    history: VecDeque<(usize, Arc<ReplicaDelta>)>,
    history_bytes: usize,
    last_compact_delta:Option<LastCompactDelta>,
}

impl FrostHost {
    pub fn new(world: WorldIdentity, surface: FrostSurface) -> Result<Self, ReplicaError> {
        if !world.valid() {
            return Err(ReplicaError::InvalidIdentity);
        }
        if surface.is_compact(){return Err(ReplicaError::Malformed("explicit compact Host constructor required".into()));}
        let area_m2 = surface.thawed_area_m2();
        Ok(Self {
            world,
            surface,
            sequence: 0,
            area:AreaTracker::Legacy(area_m2),
            peers: BTreeMap::new(),
            history: VecDeque::new(),
            history_bytes: 0,
            last_compact_delta:None,
        })
    }

    /// Explicit new compact authority only, with pristine real mask. A
    /// progressed session must restore its exact paid correction/peer
    /// frontier instead of creating a fresh sequence zero from existing thaw.
    pub fn new_compact(world:WorldIdentity,surface:FrostSurface)->Result<Self,ReplicaError>{
        if !world.valid(){return Err(ReplicaError::InvalidIdentity);}
        if !surface.is_compact()||surface.stored_tiles()!=0{
            return Err(ReplicaError::Malformed("new compact Host requires pristine compact frost".into()));
        }
        Ok(Self{world,surface,sequence:0,area:AreaTracker::Compact(CompactPaidArea::zero()),
            peers:BTreeMap::new(),history:VecDeque::new(),history_bytes:0,last_compact_delta:None})
    }

    /// Called only by trusted host connection/session handling. Session
    /// numbers increase for the same stable peer, preventing old posts even
    /// after reconnect. Peer IDs persist for the epoch: never evict a frontier.
    pub fn authorize_session(&mut self, peer: u64, session: u64) -> Result<(), ReplicaError> {
        if peer == 0 || session == 0 {
            return Err(ReplicaError::InvalidIdentity);
        }
        if let Some(old) = self.peers.get(&peer) {
            if old.session > session {
                return Err(ReplicaError::StaleSession);
            }
            if old.session == session {
                return Ok(());
            }
        } else if self.peers.len() == MAX_PEERS {
            return Err(ReplicaError::PeerCapacity);
        }
        self.peers.insert(
            peer,
            PeerFrontier {
                peer,
                session,
                sequence: 0,
            },
        );
        Ok(())
    }

    pub fn surface(&self) -> &FrostSurface {
        &self.surface
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn area_m2(&self) -> f64 {
        self.area.value()
    }
    pub fn compact_paid_area(&self)->Option<CompactPaidArea>{self.area.compact()}

    /// Legacy authority operation: no before-witness allocation or clone. The
    /// compile-time branch uses FrostSurface's original no-witness path.
    pub fn apply(&mut self, command: AuthorizedThaw) -> Result<HostResult, ReplicaError> {
        self.apply_inner::<false>(command).map(|(result, _)| result)
    }

    /// Opt-in host-only pre-change witness for the synchronous story/region
    /// observer. Every newly accepted command returns Some, even a zero-area
    /// operation (empty witness). Duplicate/replay returns None; rejected
    /// commands return Err. Neither wire packets nor history/snapshots contain
    /// this witness. The caller must consume it with the corresponding accepted
    /// delta/receipt and current surface before applying another command.
    pub fn apply_with_before(
        &mut self,
        command: AuthorizedThaw,
    ) -> Result<(HostResult, Option<BeforeTiles>), ReplicaError> {
        self.apply_inner::<true>(command)
    }

    fn apply_inner<const WITNESS: bool>(
        &mut self,
        command: AuthorizedThaw,
    ) -> Result<(HostResult, Option<BeforeTiles>), ReplicaError> {
        if command.world != self.world {
            return Err(ReplicaError::ForeignWorld);
        }
        let id = command.id;
        let frontier = self.peers.get(&id.peer).ok_or(ReplicaError::UnknownPeer)?;
        if id.session != frontier.session {
            return Err(ReplicaError::StaleSession);
        }
        if id.sequence == 0 {
            return Err(ReplicaError::InvalidCommand);
        }
        if id.sequence <= frontier.sequence {
            return Ok((
                HostResult::Duplicate {
                    accepted_through: frontier.sequence,
                },
                None,
            ));
        }
        let expected = frontier
            .sequence
            .checked_add(1)
            .ok_or(ReplicaError::Exhausted)?;
        if id.sequence != expected {
            return Err(ReplicaError::CommandGap {
                expected,
                received: id.sequence,
            });
        }
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or(ReplicaError::Exhausted)?;
        if !command.center.is_finite()
            || command.center == DVec3::ZERO
            || !command.radius_m.is_finite()
            || command.radius_m < 0.
            || !command.budget_m2.is_finite()
            || command.budget_m2 < 0.
        {
            return Err(ReplicaError::InvalidCommand);
        }
        // Before touching actual frost, reject a compact numerical
        // envelope whose conservative possible receipt could not be tracked.
        // Real budgeted receipts cannot exceed the admitted budget.
        if self.area.compact().is_some(){
            self.area.after(command.budget_m2.min(self.surface.total_area_m2()))?;
        }
        // Thaw validates all geometry/work caps before changing any tile.
        let (frost, before) = if WITNESS {
            let (delta, before) = self
                .surface
                .apply_budgeted_disc_with_before(
                    command.center,
                    command.radius_m,
                    command.budget_m2,
                )
                .map_err(ReplicaError::Malformed)?;
            (delta, Some(before))
        } else {
            let delta = self
                .surface
                .apply_budgeted_disc(command.center, command.radius_m, command.budget_m2)
                .map_err(ReplicaError::Malformed)?;
            (delta, None)
        };
        let new_area = frost.newly_thawed_m2;
        let previous_area=self.area;
        // The actual accepted receipt is guaranteed inside the preflighted
        // finite envelope. For legacy this is exactly the previous addition.
        self.area=self.area.after(new_area).expect("validated bounded actual receipt");
        self.sequence = sequence;
        self.peers.get_mut(&id.peer).unwrap().sequence = id.sequence;
        let delta = Arc::new(ReplicaDelta {
            version: REPLICA_VERSION,
            world: self.world,
            sequence,
            accepted: id,
            authoritative_area_m2: self.area.value(),
            frost,
        });
        self.last_compact_delta=previous_area.compact().zip(self.area.compact()).map(|(before,after)|
            LastCompactDelta{delta:Arc::downgrade(&delta),before,after});
        self.remember(delta.clone());
        let receipt = (new_area > 0.).then_some(AreaReceipt {
            world: self.world,
            sequence,
            id,
            area_m2: new_area,
            compact_frontier:previous_area.compact().zip(self.area.compact()),
        });
        Ok((HostResult::Accepted { delta, receipt }, before))
    }

    fn remember(&mut self, packet: Arc<ReplicaDelta>) {
        // Approximate heap bytes conservatively (tile metadata + Mixed values).
        // One oversized packet is sent once but deliberately not retained.
        let bytes = packet.frost.changed_tiles.iter().fold(256usize, |n, t| {
            n.saturating_add(
                64 + match &t.state {
                    FrostTileState::Clear => 0,
                    FrostTileState::Mixed(v) => v.len(),
                },
            )
        });
        if bytes > HISTORY_BYTES {
            self.history.clear();
            self.history_bytes = 0;
            return;
        }
        while self.history.len() >= HISTORY_PACKETS || self.history_bytes > HISTORY_BYTES - bytes {
            self.history_bytes -= self.history.pop_front().unwrap().0;
        }
        self.history_bytes += bytes;
        self.history.push_back((bytes, packet));
    }

    pub fn replay_after(&self, sequence: u64) -> Result<Replay, ReplicaError> {
        if sequence > self.sequence {
            return Err(ReplicaError::FutureSequence);
        }
        if sequence == self.sequence {
            return Ok(Replay::Deltas(Vec::new()));
        }
        if self
            .history
            .front()
            .is_none_or(|(_, p)| p.sequence > sequence + 1)
        {
            return Ok(Replay::SnapshotRequired);
        }
        Ok(Replay::Deltas(
            self.history
                .iter()
                .filter(|(_, p)| p.sequence > sequence)
                .map(|(_, p)| p.clone())
                .collect(),
        ))
    }

    pub fn snapshot(&self) -> ReplicaSnapshot {
        self.try_legacy_snapshot().expect("legacy snapshot called on compact Host")
    }
    pub fn try_legacy_snapshot(&self)->Result<ReplicaSnapshot,ReplicaError>{
        if self.area.compact().is_some(){return Err(ReplicaError::ForeignWorld);}
        Ok(ReplicaSnapshot{
            version:REPLICA_VERSION,world:self.world,sequence:self.sequence,
            authoritative_area_m2:self.area.value(),peers:self.peers.values().copied().collect(),
            frost:self.surface.try_legacy_snapshot().map_err(ReplicaError::Malformed)?,
        })
    }
    /// Exact current Compact recipient binding. Only the authenticated
    /// transport caller may select it; this does not authorize an incoming
    /// action or fabricate a new peer session.
    pub(crate) fn compact_recipient_matches(&self,world:WorldIdentity,peer:u64,session:u64)->bool{
        self.world==world&&self.surface.is_compact()&&self.area.compact().is_some()
            &&self.peers.get(&peer).is_some_and(|p|p.session==session)
    }
    /// Read-only current accepted packet witness for the explicitly selected
    /// Compact wire. Pointer identity is the actual accepted Arc, not a
    /// reconstructed or arbitrary equal delta, and a duplicate/older packet
    /// cannot mint another frontier. Zero commands preserve both exact bits.
    pub(crate) fn current_compact_delta_frontier(&self,delta:&Arc<ReplicaDelta>)->Option<(CompactPaidArea,CompactPaidArea)>{
        let last=self.last_compact_delta.as_ref()?;
        if delta.world!=self.world||delta.sequence!=self.sequence
            ||!last.delta.ptr_eq(&Arc::downgrade(delta))
            ||self.area.compact().is_none_or(|a|!a.same_bits(last.after)){return None;}
        Some((last.before,last.after))
    }
    /// Exact compact metadata, no copied FrostSnapshot or paid-area reset.
    pub fn compact_metadata(&self)->Result<CompactReplicaMeta,ReplicaError>{
        let area=self.area.compact().ok_or(ReplicaError::ForeignWorld)?;
        Ok(CompactReplicaMeta{version:COMPACT_REPLICA_VERSION,world:self.world,
            sequence:self.sequence,area,peers:self.peers.values().copied().collect()})
    }
    /// Consume the one detached compact surface and typed exact metadata.
    /// No history/payout is regenerated on restore.
    pub fn restore_compact(meta:CompactReplicaMeta,surface:FrostSurface,expected:WorldIdentity)->Result<Self,ReplicaError>{
        meta.validate(&surface,expected)?;
        Ok(Self{world:meta.world,surface,sequence:meta.sequence,area:AreaTracker::Compact(meta.area),
            peers:meta.peers.into_iter().map(|p|(p.peer,p)).collect(),history:VecDeque::new(),history_bytes:0,last_compact_delta:None})
    }

    /// Host restart: no historical receipts are re-issued.
    pub fn restore(snapshot: ReplicaSnapshot) -> Result<Self, ReplicaError> {
        let surface = validate_snapshot(&snapshot)?;
        Ok(Self {
            world: snapshot.world,
            surface,
            sequence: snapshot.sequence,
            area: AreaTracker::Legacy(snapshot.authoritative_area_m2),
            peers: snapshot.peers.into_iter().map(|p| (p.peer, p)).collect(),
            history: VecDeque::new(),
            history_bytes: 0,
            last_compact_delta:None,
        })
    }
}

/// Read-only in the public API; no thaw or payout method exists here.
pub struct FrostGuest {
    world: WorldIdentity,
    surface: FrostSurface,
    sequence: u64,
    area: AreaTracker,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuestResult {
    Applied,
    Duplicate,
}

/// Independent exact changed-cell count/area proof on the actual current
/// compact replica preimages. Full pristine->clear tiles retain the exact
/// analytic area shortcut. No whole-mask clone, dummy payout or refreezing.
fn validate_paged_physical_delta(surface:&FrostSurface,delta:&ThawDelta)->Result<(),ReplicaError>{
    use super::thaw::{FrostCell,FULL_FROST};
    let edge=surface.tile_edge();let mut previous=None;let mut changed=0u64;let mut total=0f64;let mut correction=0f64;
    let invalid=||ReplicaError::Malformed("paged delta differs from actual prior scalar receipt".into());
    let mut add=|area:f64|{let v=area-correction;let next=total+v;correction=(next-total)-v;total=next;};
    for row in &delta.changed_tiles{
        if previous.is_some_and(|p|p>=row.key){return Err(invalid());}previous=Some(row.key);
        let prior=surface.tile_state(row.key).ok_or_else(invalid)?;
        if prior.is_none()&&matches!(&row.state,FrostTileState::Clear){changed=changed.checked_add(u64::from(edge)*u64::from(edge)).ok_or(ReplicaError::Exhausted)?;
            add(surface.tile_area_m2(row.key).ok_or_else(invalid)?);continue;}
        if let FrostTileState::Mixed(v)=&row.state{if v.len()!=(edge*edge)as usize||v.iter().all(|&x|x==0)||v.iter().all(|&x|x==FULL_FROST){return Err(invalid());}}
        let prior_changed=changed;
        for y in 0..edge{for x in 0..edge{
            let index=(y*edge+x)as usize;
            let old=match prior{None=>FULL_FROST,Some(FrostTileState::Clear)=>0,Some(FrostTileState::Mixed(v))=>*v.get(index).ok_or_else(invalid)?};
            let new=match &row.state{FrostTileState::Clear=>0,FrostTileState::Mixed(v)=>v[index]};
            if new>old{return Err(invalid());}if new<old{
                let c=FrostCell{face:row.key.face,x:row.key.x*edge+x,y:row.key.y*edge+y};
                add(surface.cell_area_m2(c).ok_or_else(invalid)?*f64::from(old-new)/f64::from(FULL_FROST));changed=changed.checked_add(1).ok_or(ReplicaError::Exhausted)?;
            }
        }}if changed==prior_changed{return Err(invalid());}
    }drop(add);
    let epsilon=delta.changed_cells as f64*surface.radius_m().powi(2)*f64::EPSILON*8.;
    let allowance=(2e-8+total.abs().max(delta.newly_thawed_m2.abs())*1e-10).max(epsilon);
    if changed!=delta.changed_cells||!total.is_finite()||(total-delta.newly_thawed_m2).abs()>allowance{return Err(invalid());}Ok(())
}
impl FrostGuest {
    pub fn join_compact(meta:CompactReplicaMeta,surface:FrostSurface,expected:WorldIdentity)->Result<Self,ReplicaError>{
        meta.validate(&surface,expected)?;
        Ok(Self{world:meta.world,surface,sequence:meta.sequence,area:AreaTracker::Compact(meta.area)})
    }
    pub fn join(snapshot: ReplicaSnapshot) -> Result<Self, ReplicaError> {
        let surface = validate_snapshot(&snapshot)?;
        Ok(Self {
            world: snapshot.world,
            surface,
            sequence: snapshot.sequence,
            area: AreaTracker::Legacy(snapshot.authoritative_area_m2),
        })
    }

    pub fn surface(&self) -> &FrostSurface {
        &self.surface
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn area_m2(&self) -> f64 {
        self.area.value()
    }
    pub fn compact_paid_area(&self)->Option<CompactPaidArea>{self.area.compact()}
    pub(crate) fn compact_world_matches(&self,world:WorldIdentity)->bool{
        self.world==world&&self.surface.is_compact()&&self.area.compact().is_some()
    }

    /// Accept only the next host packet. Lower sequences are duplicates; a
    /// missing packet or foreign epoch requires explicit recovery, not guessing.
    pub fn apply(&mut self,delta:&ReplicaDelta)->Result<GuestResult,ReplicaError>{self.apply_inner(delta,false).map(|(r,_)|r)}
    /// Explicit selected guest path; capture only actual changed pre-merge
    /// tiles after validating the contiguous authenticated physical delta.
    /// Legacy apply remains byte/behavior compatible; duplicate gets no witness.
    pub(crate) fn apply_with_before(&mut self,delta:&ReplicaDelta)->Result<(GuestResult,Option<BeforeTiles>),ReplicaError>{
        if self.area.compact().is_none(){return Err(ReplicaError::ForeignWorld);}self.apply_inner(delta,true)
    }
    fn apply_inner(&mut self,delta:&ReplicaDelta,witness:bool)->Result<(GuestResult,Option<BeforeTiles>),ReplicaError>{
        if delta.version != REPLICA_VERSION || delta.world != self.world {
            return Err(ReplicaError::ForeignWorld);
        }
        if delta.sequence == 0
            || delta.accepted.peer == 0
            || delta.accepted.session == 0
            || delta.accepted.sequence == 0
        {
            return Err(ReplicaError::Malformed("invalid delta identity".into()));
        }
        // Validate frost profile even on an already-seen packet.
        let version = if self.surface.face_resolution() > 8192 {
            super::thaw::FINE_FROST_VERSION
        } else {
            super::thaw::FROST_VERSION
        };
        if delta.frost.version != version
            || delta.frost.radius_m.to_bits() != self.surface.radius_m().to_bits()
            || delta.frost.face_resolution != self.surface.face_resolution()
        {
            return Err(ReplicaError::ForeignWorld);
        }
        if delta.sequence <= self.sequence {
            return Ok((GuestResult::Duplicate,None));
        }
        let expected = self
            .sequence
            .checked_add(1)
            .ok_or(ReplicaError::Exhausted)?;
        if delta.sequence != expected {
            return Err(ReplicaError::DeltaGap {
                expected,
                received: delta.sequence,
            });
        }
        let increase = delta.frost.newly_thawed_m2;
        let next_area=self.area.after(increase)?;
        if !increase.is_finite()
            || increase < 0.
            || !delta.authoritative_area_m2.is_finite()
            || delta.authoritative_area_m2.to_bits() != next_area.value().to_bits()
            || delta.authoritative_area_m2 > self.surface.total_area_m2() * (1. + 1e-8)
            || (increase == 0.) != delta.frost.changed_tiles.is_empty()
        {
            return Err(ReplicaError::Malformed(
                "inconsistent authoritative area".into(),
            ));
        }
        let before=if witness{
            validate_paged_physical_delta(&self.surface,&delta.frost)?;
            Some(self.surface.merge_delta_with_before(&delta.frost).map_err(ReplicaError::Malformed)?)
        }else{self.surface.merge_delta(&delta.frost).map_err(ReplicaError::Malformed)?;None};
        self.sequence=delta.sequence;self.area=next_area;Ok((GuestResult::Applied,before))
    }

    /// Same-world resync or late join; never allow an old snapshot to undo
    /// previously applied host updates. To join a new epoch create a new guest.
    pub fn resync(&mut self, snapshot: ReplicaSnapshot) -> Result<(), ReplicaError> {
        if self.area.compact().is_some()||snapshot.world != self.world
            || snapshot.frost.radius_m.to_bits() != self.surface.radius_m().to_bits()
            || snapshot.frost.face_resolution != self.surface.face_resolution()
        {
            return Err(ReplicaError::ForeignWorld);
        }
        if snapshot.sequence < self.sequence || snapshot.authoritative_area_m2 < self.area.value() {
            return Err(ReplicaError::StaleSnapshot);
        }
        let next = Self::join(snapshot)?;
        if next.sequence == self.sequence && next.surface.snapshot() != self.surface.snapshot() {
            return Err(ReplicaError::Malformed(
                "same sequence, different frost".into(),
            ));
        }
        *self = next;
        Ok(())
    }

    /// Explicit compact recovery, never legacy expansion or an equal-area
    /// substituted location. Every previously cleared/mixed cell is still
    /// monotone; equal sequence requires exact same canonical state+area.
    /// A newer sequence without any physical thaw may advance command history,
    /// but cannot change even the compensated paid-area correction bits.
    pub fn resync_compact(&mut self,meta:CompactReplicaMeta,surface:FrostSurface)->Result<(),ReplicaError>{
        let old=self.area.compact().ok_or(ReplicaError::ForeignWorld)?;
        if !surface.is_compact()||surface.radius_m().to_bits()!=self.surface.radius_m().to_bits()
            ||surface.face_resolution()!=self.surface.face_resolution(){
            return Err(ReplicaError::ForeignWorld);
        }
        if meta.sequence<self.sequence||meta.area.value()<old.value(){return Err(ReplicaError::StaleSnapshot);}
        let next=Self::join_compact(meta,surface,self.world)?;
        self.surface.validate_compact_successor(&next.surface).map_err(ReplicaError::Malformed)?;
        let same_paid=old.same_bits(next.area.compact().expect("same compact mode"));
        if next.sequence==self.sequence{
            next.surface.validate_compact_successor(&self.surface).map_err(ReplicaError::Malformed)?;
            if !same_paid{
                return Err(ReplicaError::Malformed("same sequence, different compact paid frontier".into()));
            }
        }else if !same_paid&&next.surface.validate_compact_successor(&self.surface).is_ok(){
            // Forward and reverse monotonicity prove identical physical cells.
            // Zero receipts never touch either paid-area accumulator field.
            return Err(ReplicaError::Malformed("same frost, different compact paid frontier".into()));
        }
        *self=next;Ok(())
    }
}

fn validate_peers(peers:&[PeerFrontier],sequence:u64)->Result<(),ReplicaError>{
    if peers.len()>MAX_PEERS{return Err(ReplicaError::PeerCapacity);}
    let mut prev=0;let mut sum=0u64;
    for p in peers{
        if p.peer<=prev||p.session==0||p.sequence>sequence{
            return Err(ReplicaError::Malformed("invalid peer frontier".into()));
        }
        prev=p.peer;sum=sum.checked_add(p.sequence).ok_or(ReplicaError::Exhausted)?;
    }
    if sum>sequence{return Err(ReplicaError::Malformed("frontiers exceed global sequence".into()));}
    Ok(())
}
fn validate_snapshot(snapshot: &ReplicaSnapshot) -> Result<FrostSurface, ReplicaError> {
    if snapshot.version != REPLICA_VERSION || !snapshot.world.valid() {
        return Err(ReplicaError::ForeignWorld);
    }
    validate_peers(&snapshot.peers,snapshot.sequence)?;
    let surface =
        FrostSurface::from_snapshot(snapshot.frost.clone()).map_err(ReplicaError::Malformed)?;
    let measured = surface.thawed_area_m2();
    let area = snapshot.authoritative_area_m2;
    if !area.is_finite()
        || area < 0.
        || (area - measured).abs() > 1e-8 * area.abs().max(measured.abs()).max(1.)
    {
        return Err(ReplicaError::Malformed(
            "snapshot area disagrees with frost".into(),
        ));
    }
    Ok(surface)
}

#[cfg(test)]
mod tests {
    use super::super::thaw::{FINE_FACE_RESOLUTION, FINE_FROST_VERSION};
    use super::*;

    const WORLD: WorldIdentity = WorldIdentity {
        epoch: 1,
        profile: 77,
    };

    fn host() -> FrostHost {
        let mut h = FrostHost::new(
            WORLD,
            FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap(),
        )
        .unwrap();
        h.authorize_session(1, 1).unwrap();
        h.authorize_session(2, 1).unwrap();
        h
    }

    fn command(peer: u64, sequence: u64, center: DVec3) -> AuthorizedThaw {
        AuthorizedThaw {
            world: WORLD,
            id: CommandId {
                peer,
                session: 1,
                sequence,
            },
            center,
            radius_m: 0.1,
            budget_m2: 0.015,
        }
    }

    fn accepted(host: &mut FrostHost, command: AuthorizedThaw) -> (Arc<ReplicaDelta>, f64) {
        let HostResult::Accepted { delta, receipt } = host.apply(command).unwrap() else {
            panic!("expected accepted command")
        };
        (delta, receipt.map_or(0., AreaReceipt::into_area_m2))
    }

    #[test]
    fn compact_resync_same_mask_newer_sequence_preserves_exact_paid_bits() {
        use super::super::thaw::CompactFrostLimits;
        fn detached(host:&FrostHost)->(CompactReplicaMeta,FrostSurface){
            let limits=CompactFrostLimits{clear_runs:64,mixed_tiles:64,mixed_bytes:64*256};
            let snapshot=host.surface().compact_snapshot(limits).unwrap();
            (host.compact_metadata().unwrap(),FrostSurface::from_compact_snapshot(snapshot,limits).unwrap())
        }
        let mut host=FrostHost::new_compact(WORLD,FrostSurface::new_compact(20.,32).unwrap()).unwrap();
        host.authorize_session(1,1).unwrap();
        let(meta,surface)=detached(&host);
        let mut guest=FrostGuest::join_compact(meta,surface,WORLD).unwrap();
        let mut positive=command(1,1,DVec3::X);
        positive.radius_m=1.55;positive.budget_m2=0.03;
        assert!(matches!(host.apply(positive).unwrap(),HostResult::Accepted{receipt:Some(_),..}));
        let(meta,surface)=detached(&host);
        guest.resync_compact(meta,surface).unwrap(); // actual new thaw is allowed
        let before=guest.compact_paid_area().unwrap();
        let mut zero=command(1,2,DVec3::X);zero.budget_m2=0.;
        assert!(matches!(host.apply(zero).unwrap(),HostResult::Accepted{receipt:None,..}));
        assert!(host.compact_paid_area().unwrap().same_bits(before));
        let correction_only=CompactPaidArea::from_parts(before.value(),
            if before.correction()==0.{before.value()*f64::EPSILON}else{0.}).unwrap();
        let value_only=CompactPaidArea::from_parts(f64::from_bits(before.value().to_bits()+1),0.).unwrap();
        for area in [correction_only,value_only]{
            assert!(!before.same_bits(area));
            let(mut meta,surface)=detached(&host);
            meta.area=area;
            meta.validate(&surface,WORLD).unwrap(); // narrow physical tolerance alone admits it
            assert!(matches!(guest.resync_compact(meta,surface),Err(ReplicaError::Malformed(_))));
            assert_eq!(guest.sequence(),1);
            assert!(guest.compact_paid_area().unwrap().same_bits(before));
        }
        let(meta,surface)=detached(&host);
        guest.resync_compact(meta,surface).unwrap(); // exact zero-receipt frontier still accepted
        assert_eq!(guest.sequence(),2);
        assert!(guest.compact_paid_area().unwrap().same_bits(before));
    }

    #[test]
    fn exact_before_overlap_preserves_normal_wire_geometry_and_receipts() {
        use super::super::thaw::{FULL_FROST, FrostCell};
        let mut plain = host();
        let mut witnessed = host();
        let mut guest = FrostGuest::join(plain.snapshot()).unwrap();
        let first = command(1, 1, DVec3::X);
        // 6 cm shifted actual overlapping cap; exercise genuine old mixed
        // scalar values rather than merely an untouched fresh tile.
        let second = command(2, 1, (DVec3::X + DVec3::Z * (0.06 / 2000.)).normalize());
        let mut total = 0.;
        let mut observed_old_frost = false;
        for (index, input) in [first, second].into_iter().enumerate() {
            let initial = FrostSurface::from_snapshot(witnessed.surface().snapshot()).unwrap();
            let (plain_delta, plain_area) = accepted(&mut plain, input);
            let (result, before) = witnessed.apply_with_before(input).unwrap();
            let before = before.expect("every accepted command has a witness");
            let HostResult::Accepted {
                delta,
                receipt: Some(receipt),
            } = result
            else {
                panic!("expected a real accepted positive receipt");
            };
            assert_eq!(receipt.into_area_m2().to_bits(), plain_area.to_bits());
            assert_eq!(*delta, *plain_delta);
            // Wire serialization and history remain exactly the old payload.
            assert_eq!(
                postcard::to_stdvec(&*delta).unwrap(),
                postcard::to_stdvec(&*plain_delta).unwrap()
            );
            assert_eq!(
                postcard::to_stdvec(&witnessed.snapshot()).unwrap(),
                postcard::to_stdvec(&plain.snapshot()).unwrap()
            );
            assert_eq!(before.len(), delta.frost.changed_tiles.len());
            let edge = witnessed.surface().tile_edge();
            let mut changed = 0;
            for tile in &delta.frost.changed_tiles {
                for y in 0..edge {
                    for x in 0..edge {
                        let cell = FrostCell {
                            face: tile.key.face,
                            x: tile.key.x * edge + x,
                            y: tile.key.y * edge + y,
                        };
                        let old = initial.frost_cell(cell).unwrap();
                        let new = witnessed.surface().frost_cell(cell).unwrap();
                        assert_eq!(before.frost_cell(cell), Some(old));
                        assert!(new <= old);
                        if index == 0 {
                            assert_eq!(old, FULL_FROST);
                        }
                        if old != FULL_FROST {
                            observed_old_frost = true;
                        }
                        if new < old {
                            changed += 1;
                        }
                    }
                }
            }
            assert_eq!(changed, delta.frost.changed_cells);
            total += plain_area;
            assert_eq!(witnessed.area_m2().to_bits(), total.to_bits());
            assert_eq!(guest.apply(&delta).unwrap(), GuestResult::Applied);
        }
        assert!(
            observed_old_frost,
            "overlap must test prior mixed scalar values"
        );
        let (Replay::Deltas(a), Replay::Deltas(b)) = (
            plain.replay_after(0).unwrap(),
            witnessed.replay_after(0).unwrap(),
        ) else {
            panic!("expected both histories");
        };
        assert_eq!(a, b);
        assert_eq!(guest.surface().snapshot(), witnessed.surface().snapshot());
        println!(
            "REPLICA_BEFORE_WITNESS receipts=2 area_m2={total:.9} wire_and_snapshot_equal=true old_mixed_witness=true"
        );
    }

    #[test]
    fn empty_acceptance_and_duplicate_after_restart_have_distinct_witness_contracts() {
        let mut h = host();
        let fresh = h.snapshot();
        let mut zero = command(1, 1, DVec3::X);
        zero.budget_m2 = 0.;
        let (result, before) = h.apply_with_before(zero).unwrap();
        assert!(before.unwrap().is_empty());
        let HostResult::Accepted {
            delta,
            receipt: None,
        } = result
        else {
            panic!("zero budget still accepted without receipt");
        };
        assert_eq!(delta.frost.newly_thawed_m2, 0.);
        assert_eq!(delta.frost.changed_cells, 0);
        assert_eq!(h.surface().snapshot(), fresh.frost);
        assert_eq!(h.sequence(), 1);
        let mut zero_radius = command(1, 2, DVec3::X);
        zero_radius.radius_m = 0.;
        let (result, before) = h.apply_with_before(zero_radius).unwrap();
        assert!(matches!(result, HostResult::Accepted { receipt: None, .. }));
        assert!(before.unwrap().is_empty());
        assert_eq!(h.sequence(), 2);
        let snapshot = h.snapshot();
        // Repeated packet even with altered invalid payload is duplicate (same
        // preexisting semantics): no new witness or authority change.
        zero.budget_m2 = f64::NAN;
        let (result, before) = h.apply_with_before(zero).unwrap();
        assert!(matches!(
            result,
            HostResult::Duplicate {
                accepted_through: 2
            }
        ));
        assert!(before.is_none());
        assert_eq!(h.snapshot(), snapshot);
        let mut restored = FrostHost::restore(snapshot.clone()).unwrap();
        let (result, before) = restored.apply_with_before(zero_radius).unwrap();
        assert!(matches!(
            result,
            HostResult::Duplicate {
                accepted_through: 2
            }
        ));
        assert!(before.is_none());
        assert_eq!(restored.snapshot(), snapshot);
        assert!(matches!(
            restored.replay_after(0),
            Ok(Replay::SnapshotRequired)
        ));
        let guest = FrostGuest::join(snapshot).unwrap();
        assert_eq!(guest.sequence(), 2);
    }

    #[test]
    fn before_rejected_commands_preserve_frontier_history_and_retry() {
        let mut h = host();
        let initial = h.snapshot();
        let mut malformed = command(1, 1, DVec3::X);
        malformed.budget_m2 = f64::NAN;
        assert_eq!(
            h.apply_with_before(malformed).unwrap_err(),
            ReplicaError::InvalidCommand
        );
        assert_eq!(
            h.apply_with_before(command(99, 1, DVec3::X)).unwrap_err(),
            ReplicaError::UnknownPeer
        );
        assert_eq!(
            h.apply_with_before(command(1, 2, DVec3::X)).unwrap_err(),
            ReplicaError::CommandGap {
                expected: 1,
                received: 2
            }
        );
        let mut foreign = command(1, 1, DVec3::X);
        foreign.world.epoch += 1;
        assert_eq!(
            h.apply_with_before(foreign).unwrap_err(),
            ReplicaError::ForeignWorld
        );
        let mut stale = command(1, 1, DVec3::X);
        stale.id.session += 1;
        assert_eq!(
            h.apply_with_before(stale).unwrap_err(),
            ReplicaError::StaleSession
        );
        assert_eq!(h.snapshot(), initial);
        assert!(matches!(h.replay_after(0),Ok(Replay::Deltas(v)) if v.is_empty()));
        let (accepted, witness) = h.apply_with_before(command(1, 1, DVec3::X)).unwrap();
        assert!(matches!(
            accepted,
            HostResult::Accepted {
                receipt: Some(_),
                ..
            }
        ));
        assert!(witness.is_some_and(|w| !w.is_empty()));
        assert_eq!(h.sequence(), 1);
    }

    #[test]
    fn concurrent_peers_overlap_and_retry_never_double_credit() {
        let mut h = host();
        let mut g = FrostGuest::join(h.snapshot()).unwrap();
        let a = command(1, 1, DVec3::X);
        let b = command(2, 1, DVec3::X);
        let c = command(1, 2, DVec3::Y);
        let mut credited = 0.;
        for input in [a, b, c] {
            let (delta, area) = accepted(&mut h, input);
            assert!(area <= input.budget_m2);
            credited += area;
            assert_eq!(g.apply(&delta).unwrap(), GuestResult::Applied);
            assert_eq!(g.apply(&delta).unwrap(), GuestResult::Duplicate);
            assert!(matches!(h.apply(input), Ok(HostResult::Duplicate { .. })));
        }
        assert!(credited > 0.);
        assert_eq!(credited.to_bits(), h.area_m2().to_bits());
        assert_eq!(h.surface().snapshot(), g.surface().snapshot());
        assert_eq!(h.area_m2(), g.area_m2());
    }

    #[test]
    fn gap_recovery_and_stale_epoch_rejected() {
        let mut h = host();
        let mut g = FrostGuest::join(h.snapshot()).unwrap();
        assert!(matches!(
            h.apply(command(1, 2, DVec3::X)),
            Err(ReplicaError::CommandGap {
                expected: 1,
                received: 2
            })
        ));
        let (a, _) = accepted(&mut h, command(1, 1, DVec3::X));
        let (b, _) = accepted(&mut h, command(2, 1, DVec3::Y));
        assert_eq!(
            g.apply(&b),
            Err(ReplicaError::DeltaGap {
                expected: 1,
                received: 2
            })
        );
        assert_eq!(g.sequence(), 0);
        let Replay::Deltas(packets) = h.replay_after(0).unwrap() else {
            panic!("expected history")
        };
        assert_eq!(packets.len(), 2);
        for p in packets {
            g.apply(&p).unwrap();
        }
        let mut foreign = (*a).clone();
        foreign.world.epoch += 1;
        assert_eq!(g.apply(&foreign), Err(ReplicaError::ForeignWorld));
        let mut input = command(1, 2, DVec3::Z);
        input.world.epoch -= 1;
        assert!(matches!(h.apply(input), Err(ReplicaError::ForeignWorld)));
        assert_eq!(g.surface().snapshot(), h.surface().snapshot());
    }

    #[test]
    fn fine_v2_save_restore_frontier_resync_no_receipts() {
        let mut h = host();
        let old = h.snapshot();
        let mut g = FrostGuest::join(old.clone()).unwrap();
        let a = command(1, 1, DVec3::X);
        let (_, area) = accepted(&mut h, a);
        h.authorize_session(2, 2).unwrap();
        let snapshot = h.snapshot();
        assert_eq!(snapshot.frost.version, FINE_FROST_VERSION);
        let encoded = postcard::to_stdvec(&snapshot).unwrap();
        let decoded: ReplicaSnapshot = postcard::from_bytes(&encoded).unwrap();
        assert_eq!(snapshot, decoded);
        let mut restored = FrostHost::restore(decoded.clone()).unwrap();
        assert!(matches!(
            restored.apply(a),
            Ok(HostResult::Duplicate { .. })
        ));
        assert!(matches!(
            restored.apply(command(2, 1, DVec3::X)),
            Err(ReplicaError::StaleSession)
        ));
        assert_eq!(restored.area_m2(), area);
        assert!(matches!(
            restored.replay_after(0),
            Ok(Replay::SnapshotRequired)
        ));
        g.resync(decoded).unwrap();
        assert_eq!(g.surface().snapshot(), restored.surface().snapshot());
        assert_eq!(g.resync(old), Err(ReplicaError::StaleSnapshot));
    }

    #[test]
    fn bounded_history_does_not_forget_old_receipts() {
        let mut h = host();
        let first = command(1, 1, DVec3::X);
        accepted(&mut h, first);
        for seq in 2..=(HISTORY_PACKETS as u64 + 2) {
            let mut input = command(1, seq, DVec3::X);
            input.budget_m2 = 0.;
            let (_, area) = accepted(&mut h, input);
            assert_eq!(area, 0.);
        }
        assert!(matches!(h.replay_after(0), Ok(Replay::SnapshotRequired)));
        assert!(matches!(h.apply(first), Ok(HostResult::Duplicate { .. })));
        assert_eq!(h.history.len(), HISTORY_PACKETS);
    }

    #[test]
    fn invalid_commands_leave_frontiers_retryable() {
        let mut h = host();
        let initial = h.snapshot();
        let mut a = command(1, 1, DVec3::X);
        a.budget_m2 = f64::NAN;
        assert!(matches!(h.apply(a), Err(ReplicaError::InvalidCommand)));
        assert_eq!(h.snapshot(), initial);
        assert!(matches!(
            h.apply(command(99, 1, DVec3::X)),
            Err(ReplicaError::UnknownPeer)
        ));
        h.authorize_session(1, 2).unwrap();
        assert!(matches!(
            h.apply(command(1, 1, DVec3::X)),
            Err(ReplicaError::StaleSession)
        ));
        let mut next = command(1, 1, DVec3::X);
        next.id.session = 2;
        let HostResult::Accepted {
            delta,
            receipt: Some(receipt),
        } = h.apply(next).unwrap()
        else {
            panic!("expected receipt")
        };
        assert_eq!(receipt.world(), WORLD);
        assert_eq!(receipt.id(), next.id);
        assert_eq!(receipt.sequence(), h.sequence());
        assert_eq!(delta.sequence, receipt.sequence());
        assert!(receipt.into_area_m2() > 0.);
        assert!(matches!(
            h.apply(next),
            Ok(HostResult::Duplicate {
                accepted_through: 1
            })
        ));
    }
    #[test]
    fn malformed_packet_or_snapshot_never_mutates_guest() {
        let mut h = host();
        let initial = h.snapshot();
        let mut g = FrostGuest::join(initial.clone()).unwrap();
        let (d, _) = accepted(&mut h, command(1, 1, DVec3::X));
        let mut bad = (*d).clone();
        bad.authoritative_area_m2 += 1.;
        assert!(matches!(g.apply(&bad), Err(ReplicaError::Malformed(_))));
        assert_eq!(g.surface().snapshot(), initial.frost);
        bad = (*d).clone();
        bad.frost.face_resolution /= 2;
        assert_eq!(g.apply(&bad), Err(ReplicaError::ForeignWorld));
        let mut bad_snapshot = h.snapshot();
        bad_snapshot.authoritative_area_m2 += 1.;
        assert!(matches!(
            g.resync(bad_snapshot),
            Err(ReplicaError::Malformed(_))
        ));
        assert_eq!(g.sequence(), 0);
    }
}
