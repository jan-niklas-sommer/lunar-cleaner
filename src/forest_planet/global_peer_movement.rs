//! E249 host-owned movement and camera bridge for the spherical Forest preview.
//! No wire schema, save schema or alternate movement physics. The authenticated
//! connection supplies an existing SessionBinding out of band; an untrusted
//! guest supplies only an ordered input intent (never dt, pose or reach).
use crate::{
    global_movement::{CameraPose, GlobalMovement, MovementInput, MovementSettings, MovementStep},
    preview_world_support::WorldSupport,
    replica::WorldIdentity,
    terrain::{ForestTerrain, ForestTerrainSettings, WaterKind},
    transport::SessionBinding,
};
use bevy::{math::DVec3, prelude::Resource};
use std::{collections::BTreeMap,sync::Arc};

const MAX_PEERS: usize = 64;
const MAX_HOST_SUBSTEPS: usize = 4096; // existing GlobalMovement per-frame work bound
const MAX_INTENTS_PER_TICK: u16 = 64;
const MAX_IDLE_S: f64 = 0.35; // preview_coop's existing peer-aim freshness ceiling
const MAX_LOOK_RATE_RAD_S: f64 = 100.;
const MAX_PACKET_LOOK_RAD: f64 = std::f64::consts::PI;
const SUPPORT_EPS_M: f64 = 1e-5;
const REJOIN_SUPPORT_TOLERANCE_M: f64 = 0.05;

/// These are network/camera safety bounds only. Player speed, collision envelope,
/// gravity, step height and simulation bounds are the existing MovementSettings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerMovementPolicy {
    pub max_idle_s: f64,
    pub max_look_rate_rad_s: f64,
    pub max_intents_per_tick: u16,
    pub max_known_peers: usize,
}
impl Default for PeerMovementPolicy {
    fn default() -> Self {
        Self {
            max_idle_s: 0.25,
            max_look_rate_rad_s: 4. * std::f64::consts::PI,
            max_intents_per_tick: 32,
            max_known_peers: MAX_PEERS,
        }
    }
}
impl PeerMovementPolicy {
    fn valid(self) -> bool {
        self.max_idle_s.is_finite()
            && (0.01..=MAX_IDLE_S).contains(&self.max_idle_s)
            && self.max_look_rate_rad_s.is_finite()
            && self.max_look_rate_rad_s > 0.
            && self.max_look_rate_rad_s <= MAX_LOOK_RATE_RAD_S
            && (1..=MAX_INTENTS_PER_TICK).contains(&self.max_intents_per_tick)
            && (1..=MAX_PEERS).contains(&self.max_known_peers)
    }
}

/// This value says nothing about identity, timestamps, body pose or placement.
/// `jump_pressed` is treated as an input level with a single rising edge until
/// a release; `yaw_rad`/`pitch_rad` are one-shot deltas, not an absolute pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerMovementIntent {
    pub sequence: u64,
    pub movement: MovementInput,
}

/// Supplied only by the host upon authenticated join, independent of all guest
/// input; fallback is tested against current Earth, authored support and native
/// obstacle callback before the peer is ever published.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostSpawn {
    pub direction: DVec3,
    pub heading: DVec3,
    pub pitch: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpawnSource {
    Fresh,
    RetainedGroundedCheckpoint,
    HostFallback,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerPoseSnapshot {
    pub binding: SessionBinding,
    pub simulated_tick: Option<u64>,
    pub accepted_through: u64,
    pub simulated_through: u64,
    pub foot_body: DVec3,
    pub direction: DVec3,
    pub heading: DVec3,
    pub camera: CameraPose,
    pub distance_m: f64,
    pub grounded: bool,
    pub crouched: bool,
}
/// Opaque ephemeral provenance of the one actual movement owner. An
/// independently constructed same-profile simulator is NOT a valid source.
/// No token is persisted, serialized or derived from guest input.
#[derive(Clone)]
pub(crate) struct PeerMovementSource(Arc<()>);
/// Exact last accepted dry/grounded checkpoint owned by GlobalPeerMovement,
/// not a potentially invalid grounded flag from a newer public snapshot.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct PeerGroundedCheckpoint {
    binding:SessionBinding,
    direction:DVec3,
    foot_radius_m:f64,
}
impl PeerGroundedCheckpoint {
    pub(crate) fn binding(self)->SessionBinding{self.binding}
    pub(crate) fn direction(self)->DVec3{self.direction}
    pub(crate) fn foot_radius_m(self)->f64{self.foot_radius_m}
}
/// Actual owner read for body-space support residency. The host frame ID
/// is distinct from the possibly unchanged simulated_tick on a zero-dt
/// poll. Retained checkpoint can legitimately be older than current pose.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct PeerMovementSupportRead {
    snapshot:PeerPoseSnapshot,
    owner_tick:Option<u64>,
    pose_valid:bool,
    retained:PeerGroundedCheckpoint,
}
impl PeerMovementSupportRead {
    pub(crate) fn snapshot(self)->PeerPoseSnapshot{self.snapshot}
    pub(crate) fn owner_tick(self)->Option<u64>{self.owner_tick}
    pub(crate) fn pose_valid(self)->bool{self.pose_valid}
    pub(crate) fn retained(self)->PeerGroundedCheckpoint{self.retained}
}
/// Host-created camera witness, deliberately not deserializable or publicly
/// constructible. It establishes a fresh pose, NOT contact/visibility/equipment.
/// The trusted native adapter must rederive actual scene contact from this pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrustedPeerCamera {
    binding: SessionBinding,
    host_tick: u64,
    simulated_through: u64,
    pose: CameraPose,
}
impl TrustedPeerCamera {
    pub fn binding(self) -> SessionBinding {
        self.binding
    }
    pub fn host_tick(self) -> u64 {
        self.host_tick
    }
    pub fn simulated_through(self) -> u64 {
        self.simulated_through
    }
    pub fn pose(self) -> CameraPose {
        self.pose
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerSpawnResult {
    pub source: SpawnSource,
    pub snapshot: PeerPoseSnapshot,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentAcceptance {
    Queued {
        accepted_through: u64,
    },
    /// A valid ordered packet advanced the movement frontier but the entire
    /// over-rate batch is neutralized. Fresh input is needed next host tick.
    /// This avoids creating sequence gaps by dropping already-ordered packets.
    Throttled {
        accepted_through: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerTick {
    pub snapshot: PeerPoseSnapshot,
    pub movement: MovementStep,
    pub trusted_camera: Option<TrustedPeerCamera>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeerMovementError {
    InvalidPolicy,
    InvalidBinding,
    ForeignWorld,
    ForeignTerrain,
    UnknownPeer,
    StaleSession,
    Capacity,
    InvalidSpawn,
    InvalidIntent,
    Replay { accepted_through: u64 },
    SequenceGap { expected: u64 },
    InvalidHostTime,
    StaleHostTick,
    Simulation(&'static str),
}

#[derive(Clone, Copy)]
struct Checkpoint {
    spawn: HostSpawn,
    foot_radius_m: f64,
}
impl Checkpoint {
    fn from_grounded(m: GlobalMovement) -> Self {
        Self {
            spawn: HostSpawn {
                direction: m.direction(),
                heading: m.heading(),
                pitch: m.pitch(),
            },
            foot_radius_m: m.foot_body().length(),
        }
    }
}
#[derive(Clone, Copy)]
struct PeerState {
    binding: SessionBinding,
    movement: GlobalMovement,
    sequence: u64,
    simulated_through: u64,
    simulated_tick: Option<u64>,
    held: MovementInput,
    pending_yaw: f64,
    pending_pitch: f64,
    pending_jump: bool,
    jump_held: bool,
    age_s: f64,
    messages_this_tick: u16,
    received: bool,
    rate_limited: bool,
    pose_valid: bool,
}
impl PeerState {
    fn neutral(&mut self, policy: PeerMovementPolicy) {
        self.held = MovementInput {
            crouch: self.movement.crouched(),
            ..Default::default()
        };
        self.pending_yaw = 0.;
        self.pending_pitch = 0.;
        self.pending_jump = false;
        self.jump_held = false;
        self.age_s = policy.max_idle_s;
        self.received = false;
    }
    fn snapshot(self, settings: &MovementSettings) -> PeerPoseSnapshot {
        PeerPoseSnapshot {
            binding: self.binding,
            simulated_tick: self.simulated_tick,
            accepted_through: self.sequence,
            simulated_through: self.simulated_through,
            foot_body: self.movement.foot_body(),
            direction: self.movement.direction(),
            heading: self.movement.heading(),
            camera: self.movement.camera_pose(settings),
            distance_m: self.movement.distance_m(),
            grounded: self.movement.grounded(),
            crouched: self.movement.crouched(),
        }
    }
    fn trusted_camera(
        self,
        settings: &MovementSettings,
        policy: PeerMovementPolicy,
        host_tick: Option<u64>,
    ) -> Option<TrustedPeerCamera> {
        if !self.received
            || self.rate_limited
            || !self.pose_valid
            // Both hands paddle: a swimmer aims no tool, whatever arrives.
            || self.movement.swimming()
            || self.age_s >= policy.max_idle_s
            || self.sequence == 0
            || self.sequence != self.simulated_through
            || self.simulated_tick != host_tick
        {
            return None;
        }
        Some(TrustedPeerCamera {
            binding: self.binding,
            host_tick: host_tick?,
            simulated_through: self.simulated_through,
            pose: self.movement.camera_pose(settings),
        })
    }
}
#[derive(Clone, Copy)]
struct PeerSlot {
    last_session: u64,
    active: Option<PeerState>,
    checkpoint: Checkpoint,
}

/// Exactly one resource per authoritative native world. Bounded peer tombstones
/// preserve the last authenticated session while disconnected. Process restart
/// must still use the existing persisted Replica/FrostHost session frontier;
/// this movement-only bridge never issues or authenticates credentials itself.
#[derive(Resource)]
pub struct GlobalPeerMovement {
    world: WorldIdentity,
    source:PeerMovementSource,
    seed: u64,
    radius_bits: u64,
    terrain_profile: ForestTerrainSettings,
    settings: MovementSettings,
    policy: PeerMovementPolicy,
    last_tick: Option<u64>,
    peers: BTreeMap<u64, PeerSlot>,
}

fn valid_intent(intent: PeerMovementIntent) -> bool {
    let i = intent.movement;
    intent.sequence > 0
        && [i.forward, i.right]
            .into_iter()
            .all(|v| v.is_finite() && (-1.0..=1.0).contains(&v))
        && [i.yaw_rad, i.pitch_rad]
            .into_iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_PACKET_LOOK_RAD)
}

fn valid_pose(
    movement: GlobalMovement,
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    mut obstacle: impl FnMut(DVec3, f64) -> bool,
) -> bool {
    let foot = movement.foot_body();
    let direction = movement.direction();
    if !foot.is_finite()
        || terrain
            .sample(direction)
            .is_none_or(|s| settings.swim.is_none() && s.water != WaterKind::Dry)
    {
        return false;
    }
    let Some(floor) = support.support_radius_for_foot(
        terrain, direction, foot.length(), SUPPORT_EPS_M,
    ) else {
        return false;
    };
    if !floor.is_finite()
        || (movement.grounded() && (foot.length() - floor).abs() > SUPPORT_EPS_M)
        || foot.length() + SUPPORT_EPS_M < floor
    {
        return false;
    }
    // Exactly the same stationary collision and actual stance height used by
    // authoritative swept movement, including paid structures and arches.
    let height = settings.body(movement.crouched());
    !support.movement_blocked(foot, foot, height, 0.) && !obstacle(foot, height)
}

fn spawn_on_support(
    spawn: HostSpawn,
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    mut obstacle: impl FnMut(DVec3, f64) -> bool,
) -> Option<GlobalMovement> {
    let m = GlobalMovement::new(
        terrain,
        support,
        spawn.direction,
        spawn.heading,
        spawn.pitch,
        settings,
    )
    .ok()?;
    valid_pose(m, terrain, support, settings, &mut obstacle).then_some(m)
}

fn combine(a: &mut MovementStep, b: MovementStep) {
    a.advanced_m += b.advanced_m;
    a.simulated_dt_s += b.simulated_dt_s;
    a.blocked |= b.blocked;
    a.jumped |= b.jumped;
    a.landed |= b.landed;
    a.entered_water |= b.entered_water;
    a.substeps += b.substeps;
}

impl GlobalPeerMovement {
    pub fn new(
        world: WorldIdentity,
        terrain: &ForestTerrain,
        settings: MovementSettings,
        policy: PeerMovementPolicy,
    ) -> Result<Self, PeerMovementError> {
        SessionBinding::new(world, 1, 1).map_err(|_| PeerMovementError::InvalidBinding)?;
        settings
            .validate()
            .map_err(|_| PeerMovementError::InvalidPolicy)?;
        if !policy.valid() {
            return Err(PeerMovementError::InvalidPolicy);
        }
        Ok(Self {
            world,
            source:PeerMovementSource(Arc::new(())),
            seed: terrain.seed(),
            radius_bits: terrain.radius_m().to_bits(),
            terrain_profile: terrain.settings(),
            settings,
            policy,
            last_tick: None,
            peers: BTreeMap::new(),
        })
    }
    fn require_terrain(&self, terrain: &ForestTerrain) -> Result<(), PeerMovementError> {
        if self.seed != terrain.seed()
            || self.radius_bits != terrain.radius_m().to_bits()
            || self.terrain_profile != terrain.settings()
        {
            return Err(PeerMovementError::ForeignTerrain);
        }
        Ok(())
    }
    pub(crate) fn support_source(&self)->PeerMovementSource{self.source.clone()}
    pub(crate) fn matches_support_source(&self,source:&PeerMovementSource)->bool{
        Arc::ptr_eq(&self.source.0,&source.0)
    }
    pub(crate) fn matches_support_world(&self,world:WorldIdentity,terrain:&ForestTerrain)->bool {
        self.world==world&&self.require_terrain(terrain).is_ok()
    }
    fn checkpoint_read(&self,peer:u64,slot:&PeerSlot)->Result<PeerGroundedCheckpoint,PeerMovementError>{
        let binding=SessionBinding::new(self.world,peer,slot.last_session).map_err(|_|PeerMovementError::InvalidBinding)?;
        let direction=slot.checkpoint.spawn.direction;
        let foot_radius_m=slot.checkpoint.foot_radius_m;
        if !direction.is_finite()||(direction.length_squared()-1.).abs()>1e-8
            ||!foot_radius_m.is_finite()||foot_radius_m<=0.{
            return Err(PeerMovementError::Simulation("invalid retained grounded checkpoint"));
        }
        Ok(PeerGroundedCheckpoint{binding,direction,foot_radius_m})
    }
    /// Actual Host-approved historical checkpoint for the incoming newer
    /// authenticated binding, before connect chooses retained or fallback.
    /// No guest location, duplicate pose owner or persisted extra state.
    pub(crate) fn support_checkpoint_for_reconnect(&self,incoming:SessionBinding)
        ->Result<Option<PeerGroundedCheckpoint>,PeerMovementError>{
        self.require_binding(incoming)?;
        let Some(slot)=self.peers.get(&incoming.peer)else{return Ok(None);};
        if incoming.session<=slot.last_session{return Err(PeerMovementError::StaleSession);}
        self.checkpoint_read(incoming.peer,slot).map(Some)
    }
    /// Only the one actual movement owner supplies a disconnected peer's
    /// prior retained checkpoint for an explicit local rejoin observation.
    /// Never a client pose or an active peer's independently guessed spawn.
    pub(crate) fn disconnected_checkpoint(&self,peer:u64)->Result<Option<PeerGroundedCheckpoint>,PeerMovementError>{
        let Some(slot)=self.peers.get(&peer)else{return Ok(None);};
        if slot.active.is_some(){return Err(PeerMovementError::StaleSession);}
        self.checkpoint_read(peer,slot).map(Some)
    }
    pub(crate) fn support_read(&self,binding:SessionBinding)->Result<PeerMovementSupportRead,PeerMovementError>{
        let state=*self.state(binding)?;
        let slot=self.peers.get(&binding.peer).ok_or(PeerMovementError::UnknownPeer)?;
        let retained=self.checkpoint_read(binding.peer,slot)?;
        if retained.binding()!=binding{return Err(PeerMovementError::StaleSession);}
        Ok(PeerMovementSupportRead{snapshot:state.snapshot(&self.settings),owner_tick:self.last_tick,
            pose_valid:state.pose_valid,retained})
    }
    /// Actual frozen movement speed bound for a single proposed host frame.
    /// Peer direction advances by travelled metres divided by fixed radius;
    /// passive gravity contributes no additional horizontal travel. Include
    /// all actual dry/water speeds, no guest-supplied dt or speed.
    pub(crate) fn support_frame_arc_bound(&self,host_tick:u64,host_dt_s:f64)->Result<f64,PeerMovementError>{
        if host_tick==0||self.last_tick.is_some_and(|old|host_tick<=old){return Err(PeerMovementError::StaleHostTick);}
        if !host_dt_s.is_finite()||host_dt_s<0.{return Err(PeerMovementError::InvalidHostTime);}
        let speed=self.settings.walk_speed_m_s.max(self.settings.sprint_speed_m_s).max(self.settings.crouch_speed_m_s);
        let speed=self.settings.swim.map_or(speed,|s|speed.max(s.speed_m_s).max(s.sprint_speed_m_s));
        let dt=host_dt_s.min(self.settings.max_dt_s);
        let bound=if dt==0.{0.}else{(speed*dt).next_up()};
        if !bound.is_finite()||bound<0.||bound>=f64::from_bits(self.radius_bits)*std::f64::consts::PI{
            return Err(PeerMovementError::Simulation("peer movement exceeds support frame bound"));
        }
        Ok(bound)
    }
    pub(crate) fn support_max_body_height(&self)->f64{self.settings.stand_body_m}
    fn require_binding(&self, authenticated: SessionBinding) -> Result<(), PeerMovementError> {
        SessionBinding::new(
            authenticated.world,
            authenticated.peer,
            authenticated.session,
        )
        .map_err(|_| PeerMovementError::InvalidBinding)?;
        if authenticated.world != self.world {
            return Err(PeerMovementError::ForeignWorld);
        }
        Ok(())
    }
    fn state(&self, authenticated: SessionBinding) -> Result<&PeerState, PeerMovementError> {
        self.require_binding(authenticated)?;
        self.peers
            .get(&authenticated.peer)
            .ok_or(PeerMovementError::UnknownPeer)?
            .active
            .as_ref()
            .filter(|s| s.binding == authenticated)
            .ok_or(PeerMovementError::StaleSession)
    }
    fn state_mut(
        &mut self,
        authenticated: SessionBinding,
    ) -> Result<&mut PeerState, PeerMovementError> {
        self.require_binding(authenticated)?;
        self.peers
            .get_mut(&authenticated.peer)
            .ok_or(PeerMovementError::UnknownPeer)?
            .active
            .as_mut()
            .filter(|s| s.binding == authenticated)
            .ok_or(PeerMovementError::StaleSession)
    }
    /// Call ONLY on the host's authenticated connection event, after the
    /// existing transport/replica allocated its fresh session number. The
    /// host fallback pose is not a guest packet. Replacing a session is atomic.
    pub fn connect(
        &mut self,
        authenticated: SessionBinding,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        host_fallback: HostSpawn,
        obstacle: impl FnMut(SessionBinding, DVec3, f64) -> bool,
    ) -> Result<PeerSpawnResult, PeerMovementError> {
        self.connect_inner(authenticated,terrain,support,host_fallback,false,obstacle)
    }
    /// Same actual authenticated movement owner, but a reconnecting local
    /// controller never silently teleports to the original Base when its
    /// retained physical checkpoint no longer has certified support.
    pub(crate) fn connect_retained_only(&mut self,authenticated:SessionBinding,terrain:&ForestTerrain,
        support:&WorldSupport,host_fallback:HostSpawn,obstacle:impl FnMut(SessionBinding,DVec3,f64)->bool)
        ->Result<PeerSpawnResult,PeerMovementError>{
        self.connect_inner(authenticated,terrain,support,host_fallback,true,obstacle)
    }
    fn connect_inner(&mut self,authenticated:SessionBinding,terrain:&ForestTerrain,
        support:&WorldSupport,host_fallback:HostSpawn,strict_retained:bool,
        mut obstacle:impl FnMut(SessionBinding,DVec3,f64)->bool)->Result<PeerSpawnResult,PeerMovementError>{
        self.require_binding(authenticated)?;
        self.require_terrain(terrain)?;
        let old = self.peers.get(&authenticated.peer).copied();
        if old.is_some_and(|p| authenticated.session <= p.last_session) {
            return Err(PeerMovementError::StaleSession);
        }
        if old.is_none() && self.peers.len() >= self.policy.max_known_peers {
            return Err(PeerMovementError::Capacity);
        }
        let retained = old.and_then(|p| {
            let m = GlobalMovement::new_at_retained_support(
                terrain, support, p.checkpoint.spawn.direction,
                p.checkpoint.spawn.heading, p.checkpoint.spawn.pitch,
                p.checkpoint.foot_radius_m, REJOIN_SUPPORT_TOLERANCE_M,
                &self.settings,
            ).ok()?;
            valid_pose(m, terrain, support, &self.settings,
                |foot,h| obstacle(authenticated,foot,h)).then_some(m)
        });
        let (movement, source) = if let Some(m) = retained {
            (m, SpawnSource::RetainedGroundedCheckpoint)
        } else {
            if strict_retained&&old.is_some(){return Err(PeerMovementError::InvalidSpawn);}
            let m = spawn_on_support(
                host_fallback,
                terrain,
                support,
                &self.settings,
                |foot, h| obstacle(authenticated, foot, h),
            )
            .ok_or(PeerMovementError::InvalidSpawn)?;
            (
                m,
                if old.is_some() {
                    SpawnSource::HostFallback
                } else {
                    SpawnSource::Fresh
                },
            )
        };
        let state = PeerState {
            binding: authenticated,
            movement,
            sequence: 0,
            simulated_through: 0,
            simulated_tick: None,
            held: MovementInput::default(),
            pending_yaw: 0.,
            pending_pitch: 0.,
            pending_jump: false,
            jump_held: false,
            age_s: self.policy.max_idle_s,
            messages_this_tick: 0,
            received: false,
            rate_limited: false,
            pose_valid: true,
        };
        self.peers.insert(
            authenticated.peer,
            PeerSlot {
                last_session: authenticated.session,
                active: Some(state),
                checkpoint: Checkpoint::from_grounded(movement),
            },
        );
        Ok(PeerSpawnResult {
            source,
            snapshot: state.snapshot(&self.settings),
        })
    }
    /// A stale socket closing can never clear the newer active session.
    pub fn disconnect(&mut self, authenticated: SessionBinding) -> Result<(), PeerMovementError> {
        self.state(authenticated)?;
        self.peers.get_mut(&authenticated.peer).unwrap().active = None;
        Ok(())
    }
    /// Host applies *no physics* on packet arrival. Ordered deltas are
    /// coalesced into one host-timed simulation. Invalid packets leave the
    /// sequence frontier unchanged; reliable ordered wire can reject/resync.
    pub fn submit(
        &mut self,
        authenticated: SessionBinding,
        intent: PeerMovementIntent,
    ) -> Result<IntentAcceptance, PeerMovementError> {
        let policy = self.policy;
        let look_limit = policy.max_look_rate_rad_s * self.settings.max_dt_s.min(policy.max_idle_s);
        let state = self.state_mut(authenticated)?;
        if !valid_intent(intent) {
            return Err(PeerMovementError::InvalidIntent);
        }
        if intent.sequence <= state.sequence {
            return Err(PeerMovementError::Replay {
                accepted_through: state.sequence,
            });
        }
        let expected = state
            .sequence
            .checked_add(1)
            .ok_or(PeerMovementError::Replay {
                accepted_through: state.sequence,
            })?;
        if intent.sequence != expected {
            return Err(PeerMovementError::SequenceGap { expected });
        }
        state.sequence = intent.sequence;
        if state.rate_limited || state.messages_this_tick >= policy.max_intents_per_tick {
            state.neutral(policy);
            state.rate_limited = true;
            return Ok(IntentAcceptance::Throttled {
                accepted_through: state.sequence,
            });
        }
        state.messages_this_tick += 1;
        let i = intent.movement;
        state.held = MovementInput {
            jump_pressed: false,
            yaw_rad: 0.,
            pitch_rad: 0.,
            ..i
        };
        // Bounded vector budget even while multiple ordered look deltas arrive
        // in one host frame. The actual frame allowance is applied again below.
        let y = state.pending_yaw + i.yaw_rad;
        let p = state.pending_pitch + i.pitch_rad;
        let scale = (look_limit / y.hypot(p).max(f64::MIN_POSITIVE)).min(1.);
        state.pending_yaw = y * scale;
        state.pending_pitch = p * scale;
        state.pending_jump |= i.jump_pressed && !state.jump_held;
        state.jump_held = i.jump_pressed;
        state.age_s = 0.;
        state.received = true;
        Ok(IntentAcceptance::Queued {
            accepted_through: state.sequence,
        })
    }
    /// Authoritative structural/readiness loss suppresses held/pending
    /// controls without dropping an already accepted sequence or inventing
    /// a packet. Keep the actual body and monotone ingress frontier; the
    /// existing next host tick can still provide passive gravity/pose.
    pub(crate) fn suppress_authenticated_input(&mut self,authenticated:SessionBinding)->Result<(),PeerMovementError>{
        let policy=self.policy;
        self.state_mut(authenticated)?.neutral(policy);Ok(())
    }
    pub fn snapshot(
        &self,
        authenticated: SessionBinding,
    ) -> Result<PeerPoseSnapshot, PeerMovementError> {
        Ok(self.state(authenticated)?.snapshot(&self.settings))
    }
    /// Re-query immediately before deriving Coop contact; don't cache a witness
    /// through a newer packet, reconnect, failed pose or stale host clock.
    pub fn camera_for_aim(&self, authenticated: SessionBinding) -> Option<TrustedPeerCamera> {
        self.state(authenticated)
            .ok()
            .and_then(|s| s.trusted_camera(&self.settings, self.policy, self.last_tick))
    }
    /// Optional explicit validation at the Coop adapter handoff. A copied
    /// witness from an earlier tick/session or before a new intent is never
    /// accepted as the current camera. Do this immediately before scene query.
    pub fn validate_camera_witness(&self, witness: TrustedPeerCamera) -> Option<CameraPose> {
        self.camera_for_aim(witness.binding())
            .filter(|current| *current == witness)
            .map(TrustedPeerCamera::pose)
    }
    pub fn active_count(&self) -> usize {
        self.peers.values().filter(|p| p.active.is_some()).count()
    }
    pub fn last_tick(&self) -> Option<u64> {
        self.last_tick
    }
    /// One trusted host simulation frame (host-only dt and monotone frame ID).
    /// Never replay skipped frame IDs or consume packet cadence as elapsed time.
    /// Stage state copies, then commit all peers only if movement succeeded.
    /// The obstacle callback is a read-only native scene/collision query.
    pub fn tick(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        host_tick: u64,
        host_dt_s: f64,
        mut obstacle: impl FnMut(SessionBinding, DVec3, f64) -> bool,
    ) -> Result<Vec<PeerTick>, PeerMovementError> {
        self.tick_with_sweep(terrain,support,host_tick,host_dt_s,|binding,_,to,h|obstacle(binding,to,h))
    }

    /// Same trusted host simulation, with the authenticated current body's
    /// exact candidate sweep. Active and passive slices use the one staged
    /// movement owner; the final pose/ground checkpoint query is stationary.
    pub(crate) fn tick_with_sweep(
        &mut self,
        terrain:&ForestTerrain,
        support:&WorldSupport,
        host_tick:u64,
        host_dt_s:f64,
        mut obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->bool,
    )->Result<Vec<PeerTick>,PeerMovementError>{
        self.tick_with_sweep_checked(terrain,support,host_tick,host_dt_s,|binding,from,to,h|Ok(obstacle(binding,from,to,h)))
    }
    /// Same staged authoritative tick, but unknown/stale coverage aborts
    /// BEFORE the actual staged movement/clock commit. The legacy bool
    /// obstacle route wraps Ok, preserving original behavior. An Err is
    /// neither a wall nor successful bare-terrain simulation.
    pub(crate) fn tick_with_sweep_checked(
        &mut self,terrain:&ForestTerrain,support:&WorldSupport,host_tick:u64,host_dt_s:f64,
        mut checked:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<Vec<PeerTick>,PeerMovementError>{
        self.require_terrain(terrain)?;
        if host_tick == 0 || self.last_tick.is_some_and(|old| host_tick <= old) {
            return Err(PeerMovementError::StaleHostTick);
        }
        if !host_dt_s.is_finite() || host_dt_s < 0. {
            return Err(PeerMovementError::InvalidHostTime);
        }
        let dt = host_dt_s.min(self.settings.max_dt_s);
        let stalled = host_dt_s > self.settings.max_dt_s;
        let mut coverage_fault=None;
        let mut obstacle=|binding,from,to,h|{
            if coverage_fault.is_some(){return true;}
            match checked(binding,from,to,h){
                Ok(blocked)=>blocked,
                Err(error)=>{coverage_fault=Some(error);true}
            }
        };
        let mut staged = self.peers.clone();
        let mut out = Vec::with_capacity(self.active_count());
        for slot in staged.values_mut() {
            let Some(state) = slot.active.as_mut() else {
                continue;
            };
            let binding = state.binding;
            let mut result = MovementStep::default();
            if dt > 0. {
                // A long host stall cannot replay a guest's old controls. A
                // normal frame may cross the age limit partway: only the fresh
                // portion moves deliberately, gravity still advances afterward.
                let active_dt = if state.received && !state.rate_limited && !stalled {
                    dt.min((self.policy.max_idle_s - state.age_s).max(0.))
                } else {
                    0.
                };
                if active_dt > 0. {
                    let look = self.policy.max_look_rate_rad_s * active_dt;
                    let scale = (look
                        / state
                            .pending_yaw
                            .hypot(state.pending_pitch)
                            .max(f64::MIN_POSITIVE))
                    .min(1.);
                    let input = MovementInput {
                        yaw_rad: state.pending_yaw * scale,
                        pitch_rad: state.pending_pitch * scale,
                        jump_pressed: state.pending_jump,
                        ..state.held
                    };
                    let step = state
                        .movement
                        .step_with_sweep(
                            terrain,
                            support,
                            &self.settings,
                            input,
                            active_dt,
                            |from,to,h| obstacle(binding,from,to,h),
                        )
                        .map_err(PeerMovementError::Simulation)?;
                    combine(&mut result, step);
                }
                let passive_dt = dt - active_dt;
                if passive_dt > 0. {
                    let input = MovementInput {
                        crouch: state.movement.crouched(),
                        ..Default::default()
                    };
                    let step = state
                        .movement
                        .step_with_sweep(
                            terrain,
                            support,
                            &self.settings,
                            input,
                            passive_dt,
                            |from,to,h| obstacle(binding,from,to,h),
                        )
                        .map_err(PeerMovementError::Simulation)?;
                    combine(&mut result, step);
                }
                // Splitting the final fresh fraction from passive gravity must
                // not silently double the existing controller's frame budget.
                if result.substeps > MAX_HOST_SUBSTEPS {
                    return Err(PeerMovementError::Simulation(
                        "peer host frame exceeds controller substep budget",
                    ));
                }
                state.pending_yaw = 0.;
                state.pending_pitch = 0.;
                state.pending_jump = false;
                state.messages_this_tick = 0;
                state.rate_limited = false;
                state.age_s = (state.age_s + host_dt_s).min(self.policy.max_idle_s);
                if stalled || state.age_s >= self.policy.max_idle_s {
                    state.neutral(self.policy);
                }
                state.simulated_through = state.sequence;
                state.simulated_tick = Some(host_tick);
                state.pose_valid = valid_pose(
                    state.movement,
                    terrain,
                    support,
                    &self.settings,
                    |foot,h| obstacle(binding,foot,foot,h),
                );
                // A rejoin starts on dry ground, never inside a lake.
                if state.pose_valid
                    && state.movement.grounded()
                    && terrain
                        .sample(state.movement.direction())
                        .is_some_and(|s| s.water == WaterKind::Dry)
                    // Retained checkpoints do not encode stance. A valid
                    // crouched aim under a low arch must not replace the last
                    // checkpoint whose actual body can stand on restore.
                    && (!state.movement.crouched() || {
                        let foot = state.movement.foot_body();
                        !support.movement_blocked(foot, foot, self.settings.stand_body_m, 0.)
                            && !obstacle(binding, foot, foot, self.settings.stand_body_m)
                    })
                {
                    slot.checkpoint = Checkpoint::from_grounded(state.movement);
                }
            }
            // Zero-duration ticks do not consume pending look/jump, grant a new
            // pose witness or refresh a flood budget.
            out.push(PeerTick {
                snapshot: state.snapshot(&self.settings),
                movement: result,
                trusted_camera: state.trusted_camera(&self.settings, self.policy, Some(host_tick)),
            });
        }
        drop(obstacle);
        if let Some(error)=coverage_fault{return Err(error);}
        self.peers = staged;
        self.last_tick = Some(host_tick);
        Ok(out)
    }
}

#[cfg(test)]
mod swept_movement_regressions {
    use super::*;
    #[test]
    fn water_entry_survives_active_and_passive_peer_slices() {
        let active = MovementStep {
            advanced_m: 0.125,
            simulated_dt_s: 0.05,
            jumped: true,
            substeps: 2,
            ..Default::default()
        };
        let passive = MovementStep {
            simulated_dt_s: 0.025,
            landed: true,
            substeps: 1,
            ..Default::default()
        };
        for (active_entered, passive_entered) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut total = MovementStep::default();
            combine(&mut total, MovementStep { entered_water: active_entered, ..active });
            assert_eq!(total.entered_water, active_entered);
            combine(&mut total, MovementStep { entered_water: passive_entered, ..passive });
            assert_eq!(total.entered_water, active_entered || passive_entered);
            assert_eq!(total.advanced_m, active.advanced_m + passive.advanced_m);
            assert_eq!(total.simulated_dt_s, active.simulated_dt_s + passive.simulated_dt_s);
            assert_eq!(total.substeps, 3);
            assert!(total.jumped && total.landed);
            assert!(!total.blocked);
            combine(&mut total, MovementStep::default());
            assert_eq!(total.entered_water, active_entered || passive_entered);
        }
    }

    #[test]
    fn authenticated_peer_sweeps_staged_body_and_keeps_rejected_pose() {
        let terrain=ForestTerrain::with_settings(42,2000.,ForestTerrainSettings{
            broad_amplitude_m:0.,hill_amplitude_m:0.,detail_amplitude_m:0.,mean_elevation_m:8.,..Default::default()
        }).unwrap();
        let settings=MovementSettings{walk_speed_m_s:3.5,sprint_speed_m_s:6.,crouch_speed_m_s:1.5,
            stand_eye_m:1.68,crouch_eye_m:0.43,stand_body_m:1.74,crouch_body_m:0.65,
            gravity_m_s2:9.81,jump_speed_m_s:4.5,step_height_m:0.25,max_dt_s:0.2,
            max_substep_s:0.025,max_substep_distance_m:1.,max_pitch_rad:1.35,swim:None};
        let support=WorldSupport::default();let world=WorldIdentity{epoch:42,profile:7};
        let binding=SessionBinding::new(world,1,1).unwrap();
        let mut peer=GlobalPeerMovement::new(world,&terrain,settings,PeerMovementPolicy::default()).unwrap();
        let spawn=HostSpawn{direction:DVec3::X,heading:DVec3::Z,pitch:0.};
        let before=peer.connect(binding,&terrain,&support,spawn,|_,_,_|false).unwrap().snapshot.foot_body;
        peer.submit(binding,PeerMovementIntent{sequence:1,movement:MovementInput{forward:1.,..Default::default()}}).unwrap();
        let mut candidates=0;
        let applied=peer.tick_with_sweep(&terrain,&support,1,0.02,|actual,from,to,h|{
            assert_eq!(actual,binding);assert_eq!(from,before);assert_eq!(h,settings.stand_body_m);
            if from!=to{candidates+=1;return true;}false
        }).unwrap();
        assert!(candidates>0);assert_eq!(applied.len(),1);
        assert!(applied[0].movement.blocked);assert_eq!(applied[0].snapshot.foot_body,before);
        assert_eq!(applied[0].snapshot.simulated_through,1);
        assert_eq!(peer.snapshot(binding).unwrap().foot_body,before);
    }
    #[test]
    fn local_held_body_and_retained_rejoin_never_mint_aim_or_fallback(){
        let terrain=ForestTerrain::with_settings(42,2000.,ForestTerrainSettings{
            broad_amplitude_m:0.,hill_amplitude_m:0.,detail_amplitude_m:0.,mean_elevation_m:8.,..Default::default()
        }).unwrap();
        let settings=MovementSettings{walk_speed_m_s:3.5,sprint_speed_m_s:6.,crouch_speed_m_s:1.5,
            stand_eye_m:1.68,crouch_eye_m:0.43,stand_body_m:1.74,crouch_body_m:0.65,
            gravity_m_s2:9.81,jump_speed_m_s:4.5,step_height_m:0.25,max_dt_s:0.2,
            max_substep_s:0.025,max_substep_distance_m:1.,max_pitch_rad:1.35,swim:None};
        let support=WorldSupport::default();let world=WorldIdentity{epoch:42,profile:7};
        let first=SessionBinding::new(world,1,1).unwrap();let next=SessionBinding::new(world,1,2).unwrap();
        let mut peer=GlobalPeerMovement::new(world,&terrain,settings,PeerMovementPolicy::default()).unwrap();
        let original=HostSpawn{direction:DVec3::X,heading:DVec3::Z,pitch:0.};
        let fallback=HostSpawn{direction:DVec3::Y,heading:DVec3::Z,pitch:0.};
        let accepted=peer.connect_retained_only(first,&terrain,&support,original,|_,_,_|false).unwrap();
        assert_eq!(accepted.source,SpawnSource::Fresh);
        peer.submit(first,PeerMovementIntent{sequence:1,movement:MovementInput::default()}).unwrap();
        peer.tick_with_sweep(&terrain,&support,1,0.02,|_,_,_,_|false).unwrap();
        let previous=peer.snapshot(first).unwrap();
        peer.tick_with_sweep(&terrain,&support,2,0.,|_,_,_,_|panic!("held local body must not sweep")).unwrap();
        let held=peer.support_read(first).unwrap();
        assert!(held.pose_valid());assert_eq!(held.owner_tick(),Some(2));
        assert_eq!(held.snapshot().foot_body,previous.foot_body);assert_eq!(held.snapshot().simulated_tick,previous.simulated_tick);
        assert!(peer.camera_for_aim(first).is_none());
        assert!(peer.disconnected_checkpoint(1).is_err());
        peer.disconnect(first).unwrap();let retained=peer.disconnected_checkpoint(1).unwrap().unwrap();
        let denied=peer.connect_retained_only(next,&terrain,&support,fallback,|_,foot,_|foot.normalize().distance(DVec3::X)<1e-8);
        assert!(matches!(denied,Err(PeerMovementError::InvalidSpawn)));assert_eq!(peer.active_count(),0);
        assert_eq!(peer.disconnected_checkpoint(1).unwrap(),Some(retained));
        let actual=peer.connect_retained_only(next,&terrain,&support,fallback,|_,_,_|false).unwrap();
        assert_eq!(actual.source,SpawnSource::RetainedGroundedCheckpoint);
        assert_eq!(actual.snapshot.foot_body,previous.foot_body);
        peer.disconnect(next).unwrap();
        // Historical network/legacy admission retains its old fallback policy.
        let third=SessionBinding::new(world,1,3).unwrap();
        let legacy=peer.connect(third,&terrain,&support,fallback,|_,foot,_|foot.normalize().distance(DVec3::X)<1e-8).unwrap();
        assert_eq!(legacy.source,SpawnSource::HostFallback);assert!(legacy.snapshot.direction.distance(DVec3::Y)<1e-8);
    }

}
