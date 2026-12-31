//! E249 native-facing session controls. One existing GlobalSessionBridge owns
//! frost, wallet and receipts. This resource holds only input cadence, connection
//! presentation and the existing host-authoritative peer movement bridge.
use crate::{
    global_coop_adapter::{
        HostView, PeerLifecycleEvent, PeerLifecycleAdmission, RoutedGuestView, RoutedHostView, TrustedGuestView, body_pose_camera,
        body_pose_from_movement, body_pose_from_peer,
    },
    global_gameplay_runtime::RuntimeInput,
    global_movement::{CameraPose, MovementInput,jetpack::JetpackStep},
    global_object_frost::ObjectMarkResult,
    global_peer_movement::{GlobalPeerMovement, HostSpawn, PeerMovementError, PeerMovementPolicy, PeerPoseSnapshot, PeerGroundedCheckpoint},
    global_peer_support::{GlobalPeerSupport,PeerSupportPolicy,PeerConnectAdmission},
    global_session_bridge::{
        GlobalSessionBridge, HdCombinedActivationWitness, HdNetworkActivationFrontier, HdNetworkActivationWitness, SessionFrameAuthority, SessionFrameInput, SessionRole, SessionStart,
        SessionHeatTarget, SessionTick, standing_scene_eye_height,
    },
    layout::ForestLayout,
    preview_coop::{GuestEvent, JoinTicket, TransportScope},
    preview_economy::{ForestEconomy, ForestTool},
    preview_scene_contact::SceneContactQuery,
    preview_streaming_mesh::LocalFrame,
    preview_world_support::{NormalHomebasePlan,WorldSupport},
    replica::WorldIdentity,
    terrain::ForestTerrain,
    transport::{BodyPose,FleetPoseFrame,FleetRigPose,ObjectHostPacket,SessionBinding,GuestActionDecision,
        GuestEquipment,EquipmentOffer,EquipmentSnapshot,EquipmentOrderResult,EquipmentActionDecision,ConfiguredLifecycle,
        RemoteHostToolStamp,EQUIPMENT_COUNT,DIRECT_COUNT,EQUIPMENT_IDS},
};
use bevy::{math::DVec3, prelude::{Resource, World}};
use std::{net::SocketAddrV4, path::Path, sync::Arc};

const INPUT_INTERVAL_S: f64 = 0.05;
const MAX_FRAME_S: f64 = 0.20;
const EPS: f64 = 1e-10;
const MAX_CONFIRMED_POSE_AGE_S: f64 = 0.50;
// This is the existing near-only optical authority guard, NOT the
// certified village residency radius or permission for remote heat.
const HD_PEER_NEAR_M:f64=10.;
const HD_SUPPORT_EPS_M:f64=0.00001;
fn hd_peer_distance(host:DVec3,point:DVec3,radius:f64)->Option<f64>{
    let (a,b)=(host.try_normalize()?,point.try_normalize()?);
    let d=a.cross(b).length().atan2(a.dot(b))*radius;
    d.is_finite().then_some(d)
}
fn hd_peer_near(host:DVec3,point:DVec3,radius:f64)->bool{
    hd_peer_distance(host,point,radius).is_some_and(|d|d<=HD_PEER_NEAR_M)
}
/// Local bounded scope can recover from an externally corrected contact
/// slightly outside its near radius, only by a real physically proved sweep
/// toward the current other body. No farther motion and no teleport.
fn hd_local_recover(other:DVec3,from:DVec3,to:DVec3,radius:f64)->bool{
    match(hd_peer_distance(other,from,radius),hd_peer_distance(other,to,radius)){
        (Some(a),Some(b))=>b<=HD_PEER_NEAR_M||a>HD_PEER_NEAR_M&&b<a-1e-8,
        _=>false,
    }
}
struct HdPeerSupportBinding{
    support:GlobalPeerSupport,
    activation:Option<HdNetworkActivationFrontier>,
    spawn:HostSpawn,
}
/// Exact actual previous Host-owned simulated peer and paid-source
/// frontier. Native independently matches its bounded original tree read
/// and the core compares it again immediately before candidate movement.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct HdRemoteMotionFrontier{peer:PeerPoseSnapshot,source:u64}
impl HdRemoteMotionFrontier{
    pub(crate) fn peer(self)->PeerPoseSnapshot{self.peer}
    pub(crate) fn source(self)->u64{self.source}
}
/// Actual disconnected local partner checkpoint or owner-provided initial
/// spawn. No active peer, prediction, seat or simulated body exists here.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct LocalSplitSpawnRead{world:WorldIdentity,direction:DVec3,retained:Option<PeerGroundedCheckpoint>}
impl LocalSplitSpawnRead{
    pub(crate) fn world(self)->WorldIdentity{self.world}
    pub(crate) fn direction(self)->DVec3{self.direction}
    pub(crate) fn matches_foot(self,foot:DVec3)->bool{
        let Some(direction)=foot.try_normalize()else{return false;};
        foot.is_finite()&&direction.distance(self.direction)<=1e-8
            &&self.retained.is_none_or(|old|(foot.length()-old.foot_radius_m()).abs()<=0.05)
    }
    pub(crate) fn accepts(self,binding:SessionBinding,foot:DVec3)->bool{
        binding.world==self.world&&binding.peer==crate::preview_coop::GUEST_PEER
            &&self.retained.is_none_or(|old|binding.session>old.binding().session)&&self.matches_foot(foot)
    }
}
struct HdRemotePeerFrame<'a>{
    prior:Option<HdRemoteMotionFrontier>,
    sweep:&'a mut dyn FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
    // Independent actual current LOCAL optical coverage, never the far
    // canonical movement source. Called with the real post-peer body and
    // actual immutable current selected tool reach.
    near_optics:&'a mut dyn FnMut(SessionBinding,PeerPoseSnapshot,f64)->bool,
}
struct HdPeerFrame<'a>{
    layout:&'a ForestLayout,
    plan:&'a NormalHomebasePlan,
    sweep:&'a mut dyn FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
    spawn:&'a mut dyn FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    remote:Option<HdRemotePeerFrame<'a>>,
    // Actual independently published local P2 optical coverage. Never a LAN guest.
    split_optics:Option<&'a mut dyn FnMut(SessionBinding,PeerPoseSnapshot,f64)->bool>,
    combined:bool,driver_direction:Option<DVec3>,
}

/// Only the actual native paid seated chassis read may supply the current
/// body-space observer; parked foot and camera coordinates are not a rig.
pub(crate) trait HdCombinedDriverWitness{
    fn driver_direction(&self,bridge:&GlobalSessionBridge)->Option<DVec3>;
}
/// Exact post-peer actual Host frame, including an explicit authenticated
/// absence. Native Fleet work consumes this current body after peer movement
/// and before its own same-frame chassis movement; no guessed client pose.
pub(crate) struct HostPeerBodyRead{
    world:WorldIdentity,source:u64,clock:crate::global_world_time::WorldTimeSnapshot,
    frame:Option<crate::global_world_time::ConfirmedWorldFrame>,host_tick:u64,peer:Option<PeerPoseSnapshot>,
}
impl HostPeerBodyRead{
    pub(crate) fn snapshot(&self)->Option<PeerPoseSnapshot>{self.peer}
    pub(crate) fn body(&self)->Option<BodyPose>{self.peer.as_ref().map(body_pose_from_peer)}
    pub(crate) fn matches(&self,bridge:&GlobalSessionBridge,controls:&GlobalSessionControls)->bool{
        controls.host_peer_body_read(bridge).is_ok_and(|r|r.world==self.world&&r.source==self.source&&r.clock==self.clock
            &&r.frame==self.frame&&r.host_tick==self.host_tick&&r.peer==self.peer)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionPhase {
    Solo,
    HostWaiting,
    HostConnected,
    GuestConnecting,
    GuestReady,
    GuestDisconnected,
    Faulted,
}
/// The trusted native collision query can distinguish its own body from
/// the actual authenticated host-simulated peer, including spawn/rejoin
/// overlap checks. Local Guest movement remains presentation prediction.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum ControlObstacleActor {
    Local(SessionRole),
    AuthenticatedPeer(SessionBinding),
}
#[derive(Clone, Copy, Debug)]
pub struct ControlFrame {
    pub local: RuntimeInput,
    /// Suppress local and remote controls when native simulation is paused.
    /// A host opening its own shop need not pause the other player.
    pub simulation_paused: bool,
}
impl Default for ControlFrame {
    fn default() -> Self {
        Self {
            local: RuntimeInput::default(),
            simulation_paused: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SessionHud {
    pub role: SessionRole,
    pub phase: SessionPhase,
    pub host_address: Option<SocketAddrV4>,
    pub guest_session: Option<u64>,
    pub confirmed_area_m2: Option<f64>,
    pub source_sequence: Option<u64>,
    /// Last confirmed actual Host balance on explicit V9; other Guests None. Never a writable Guest wallet.
    pub confirmed_balance: Option<f64>,
    pub shop_available: bool,
    pub checkpoint_available: bool,
    pub authoritative_remote_pose: Option<PeerPoseSnapshot>,
    /// Host-authored presentation only. Guest hides both when stale or disconnected.
    pub confirmed_local_pose: Option<BodyPose>,
    pub confirmed_remote_pose: Option<BodyPose>,
    pub confirmed_pose_sequence: Option<u64>,
    /// Real current Host chassis/seat on the authenticated fleet lane only.
    /// A remote Driver never appears as a standing BodyPose.
    pub(crate) confirmed_remote_fleet:Option<FleetPoseFrame>,
}
/// Actual solo scene results for presentation only, never a second receipt.
#[derive(Debug)]
pub struct ControlsSceneFeedback {
    pub target: Option<SessionHeatTarget>,
    pub object_outcomes: Vec<ObjectMarkResult>,
    pub consumed_pulses: usize,
    pub no_change_pulses: usize,
    pub completed_configured_pulses: usize,
}
#[derive(Debug)]
pub struct ControlsTick {
    pub session: SessionTick,
    pub hud: SessionHud,
    /// Movement ingress sequence, never a simulation receipt or new income.
    pub sent_movement: Option<u64>,
    pub movement_backpressure: bool,
    pub movement_warning: Option<String>,
    pub solo_scene: Option<ControlsSceneFeedback>,
}

impl ControlsTick {
    /// V9 async shop ingress, not a confirmed purchase. The actual matched
    /// order result below is the only success/denial UI acknowledgement.
    pub(crate) fn sent_guest_equipment_order(&self)->Option<&Result<u64,String>>{
        match &self.session.authority{SessionFrameAuthority::Guest{equipment_order,..}=>equipment_order.as_ref(),_=>None}
    }
    pub(crate) fn received_guest_equipment_orders(&self)->impl Iterator<Item=(SessionBinding,EquipmentOrderResult)>+'_ {
        let events:&[GuestEvent]=match &self.session.authority{SessionFrameAuthority::Guest{network,..}=>&network.events,_=>&[]};
        events.iter().filter_map(|e|match e{GuestEvent::EquipmentShop{binding,result}=>Some((*binding,*result)),_=>None})
    }
    pub(crate) fn received_guest_equipment_actions(&self)->impl Iterator<Item=(SessionBinding,EquipmentActionDecision)>+'_ {
        let events:&[GuestEvent]=match &self.session.authority{SessionFrameAuthority::Guest{network,..}=>&network.events,_=>&[]};
        events.iter().filter_map(|e|match e{GuestEvent::EquipmentAction{binding,decision}=>Some((*binding,*decision)),_=>None})
    }
    /// Only actual matched owner queue events and applied due records. The
    /// presenter still verifies the actual current receiving geometry.
    pub(crate) fn received_guest_configured_lifecycles(&self)->impl Iterator<Item=(SessionBinding,ConfiguredLifecycle)>+'_ {
        let events:&[GuestEvent]=match &self.session.authority{SessionFrameAuthority::Guest{network,..}=>&network.events,_=>&[]};
        events.iter().filter_map(|e|match e{GuestEvent::ConfiguredLifecycle{binding,event}=>Some((*binding,*event)),_=>None})
    }
    /// Authenticated V8 per-command decision, matched against real applied
    /// delta. Presentation must still check current binding, pose, source
    /// and object/decor witness; an ACK is never a substitute.
    pub(crate) fn received_guest_action_decisions(&self)->impl Iterator<Item=(SessionBinding,GuestActionDecision)>+'_ {
        let events:&[GuestEvent]=match &self.session.authority{SessionFrameAuthority::Guest{network,..}=>&network.events,_=>&[]};
        events.iter().filter_map(|e|match e{GuestEvent::ActionDecision{binding,decision}=>Some((*binding,*decision)),_=>None})
    }
    /// Ordered authenticated wire events for observation only. The session
    /// bridge owns validation and the guest replica; presentation uses its
    /// confirmed object read, never applies packets to a second mark owner.
    pub fn received_object_packets(
        &self,
    ) -> impl Iterator<Item = (SessionBinding, &ObjectHostPacket)> {
        let events: &[GuestEvent] = match &self.session.authority {
            SessionFrameAuthority::Guest { network, .. } => &network.events,
            _ => &[],
        };
        events.iter().filter_map(|e| match e {
            GuestEvent::ObjectPacket { binding, packet } => Some((*binding, packet)),
            _ => None,
        })
    }
}
/// Immutable local names/models/nominal terms paired with an actual V9 read
/// snapshot from the same world/catalogue. Balance/ownership/equip come only
/// from the Host snapshot, never our disposable asset-config read.
pub(crate) struct GuestEquipmentRead<'a>{pub snapshot:&'a EquipmentSnapshot,pub tools:&'a[ForestTool]}
#[derive(Resource)]
pub struct GlobalSessionControls {
    role: SessionRole,
    world: Option<WorldIdentity>,
    peer_movement: Option<GlobalPeerMovement>,
    hd_peer_support:Option<HdPeerSupportBinding>,
    active_peer: Option<SessionBinding>,
    local_partner_input:Option<(RuntimeInput,f64,bool)>,
    local_partner_was_enabled:bool,
    host_tick: u64,
    // Native presentation/input gate for the actual local seat, never a
    // simulated occupant. Updated by the real Fleet before and after tick.
    host_fleet_seated:bool,
    // This selected local station identity is independent of the old Host
    // V6 driver presence. Solo network_world is None even for a real owner.
    station_solo_world:Option<WorldIdentity>,
    hd_sandbox_world:Option<WorldIdentity>,
    hd_network_world:Option<WorldIdentity>,
    host_spawn: HostSpawn,
    guest_phase: SessionPhase,
    pose_age_s: f64,
    input_elapsed: f64,
    heat_elapsed: f64,
    pending_look: (f64, f64),
    last_enabled: bool,
    guest_tool_reach_m: f64,
    guest_tool_period_s: f64,
    guest_display_tool: ForestTool,
    guest_catalog:Vec<ForestTool>,
    guest_base_offers:[Option<EquipmentOffer>;EQUIPMENT_COUNT],
    guest_equipped_identity:Option<GuestEquipment>,
    fault: Option<String>,
}
impl GlobalSessionControls {
    /// Attach controls to precisely one bridge and its same frozen setup. No
    /// blanket clone or hidden solo fallback. The host peer starts from a
    /// deterministic host-owned spawn, never an address or client pose.
    pub fn attach(start: &SessionStart<'_>, bridge: &GlobalSessionBridge) -> Result<Self, String> {
        if bridge.profile() != start.profile {
            return Err("session controls profile mismatch".into());
        }
        let role = bridge.role();
        let world = bridge.network_world();
        let peer_movement = if role == SessionRole::Host {
            Some(
                GlobalPeerMovement::new(
                    world.ok_or("missing host world")?,
                    start.terrain,
                    start.spawn.movement_settings,
                    PeerMovementPolicy::default(),
                )
                .map_err(|e| format!("host movement setup: {e:?}"))?,
            )
        } else {
            None
        };
        // Read immutable Hauch catalog terms only. No guest wallet retained.
        let config = if bridge.configured_heat_capability(){ForestEconomy::load_for_extended(start.asset_root,true)?}
            else {ForestEconomy::load(start.asset_root,start.sandbox)?};
        let (pulse, period) = config
            .server_pulse_profile(0)
            .ok_or("missing supported initial tool")?;
        let guest_display_tool = config.tools().first().cloned().ok_or("missing initial display tool")?;
        let guest_catalog=if role==SessionRole::Guest{config.tools().to_vec()}else{Vec::new()};
        let guest_v10=role==SessionRole::Guest&&bridge.guest_equipment_v10_status().0;
        let guest_base_offers=std::array::from_fn(|i|{
            if role!=SessionRole::Guest||i>=DIRECT_COUNT&&!guest_v10{return None;}
            let t=config.tools().get(i)?;
            let(pulse,step,configured)=config.catalog_heat_terms(i)?;
            (configured==(i>=DIRECT_COUNT)).then_some(EquipmentOffer{price:t.price,budget_m2:pulse.budget_m2,reach_m:pulse.reach_m,radius_m:pulse.radius_m,step_s:step})
        });
        Ok(Self {
            role,
            world,
            peer_movement,
            hd_peer_support:None,
            active_peer: None,
            local_partner_input:None,
            local_partner_was_enabled:false,
            host_tick: 0,
            host_fleet_seated:false,
            station_solo_world:bridge.station_solo_world(),
            hd_sandbox_world:bridge.hd_sandbox_world(),
            hd_network_world:bridge.hd_network_scene_selection().map(|(world,_,_)|world),
            host_spawn: HostSpawn {
                direction: start.spawn.direction,
                heading: start.spawn.heading,
                pitch: start.spawn.pitch,
            },
            guest_phase: SessionPhase::GuestConnecting,
            pose_age_s: f64::INFINITY,
            input_elapsed: INPUT_INTERVAL_S,
            heat_elapsed: period,
            pending_look: (0., 0.),
            last_enabled: false,
            guest_tool_reach_m: f64::from(pulse.reach_m),
            guest_tool_period_s: period,
            guest_display_tool,guest_catalog,guest_base_offers,guest_equipped_identity:None,
            fault: None,
        })
    }
    fn pair(
        start: &SessionStart<'_>,
        bridge: GlobalSessionBridge,
    ) -> Result<(Self, GlobalSessionBridge), String> {
        let controls = Self::attach(start, &bridge)?;
        Ok((controls, bridge))
    }
    pub fn fresh_solo(start: &SessionStart<'_>) -> Result<(Self, GlobalSessionBridge), String> {
        Self::pair(start, GlobalSessionBridge::fresh_solo(start)?)
    }
    /// Explicit compact Solo candidate uses exactly the existing control
    /// owner, movement, camera and modal scheduler. No new input route.
    pub fn fresh_compact_solo(start:&SessionStart<'_>)->Result<(Self,GlobalSessionBridge),String>{
        Self::pair(start,GlobalSessionBridge::fresh_compact_solo(start)?)
    }
    pub fn resume_compact_solo(start:&SessionStart<'_>,path:&Path,minimum_sequence:u64)->Result<(Self,GlobalSessionBridge),String>{
        Self::pair(start,GlobalSessionBridge::resume_compact_solo(start,path,minimum_sequence)?)
    }
    pub fn fresh_compact_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope)
        ->Result<(Self,GlobalSessionBridge),String>{
        Self::pair(start,GlobalSessionBridge::fresh_compact_host_scoped(start,address,scope)?)
    }
    pub fn join_compact_guest(start:&SessionStart<'_>,ticket:JoinTicket)->Result<(Self,GlobalSessionBridge),String>{
        Self::pair(start,GlobalSessionBridge::join_compact_guest(start,ticket)?)
    }
    pub fn resume_compact_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,
        expected_world:Option<WorldIdentity>,minimum_sequence:u64,scope:TransportScope)
        ->Result<(Self,GlobalSessionBridge),String>{
        Self::pair(start,GlobalSessionBridge::resume_compact_host_scoped(start,path,address,expected_world,minimum_sequence,scope)?)
    }
    pub fn fresh_host(
        start: &SessionStart<'_>,
        address: SocketAddrV4,
    ) -> Result<(Self, GlobalSessionBridge), String> {
        Self::fresh_host_scoped(start,address,TransportScope::LocalOnly)
    }
    pub fn fresh_host_scoped(
        start:&SessionStart<'_>, address:SocketAddrV4, scope:TransportScope,
    ) -> Result<(Self,GlobalSessionBridge),String> {
        Self::pair(start,GlobalSessionBridge::fresh_host_scoped(start,address,scope)?)
    }
    pub fn join_guest(
        start: &SessionStart<'_>,
        private_ticket: JoinTicket,
    ) -> Result<(Self, GlobalSessionBridge), String> {
        Self::pair(
            start,
            GlobalSessionBridge::join_guest(start, private_ticket)?,
        )
    }
    pub fn resume_solo(
        start: &SessionStart<'_>,
        path: &Path,
        minimum_sequence: u64,
    ) -> Result<(Self, GlobalSessionBridge), String> {
        Self::pair(
            start,
            GlobalSessionBridge::resume_solo(start, path, minimum_sequence)?,
        )
    }
    pub fn resume_host(
        start: &SessionStart<'_>,
        path: &Path,
        address: SocketAddrV4,
        expected_world: Option<WorldIdentity>,
        minimum_sequence: u64,
    ) -> Result<(Self, GlobalSessionBridge), String> {
        Self::resume_host_scoped(start,path,address,expected_world,minimum_sequence,TransportScope::LocalOnly)
    }
    pub fn resume_host_scoped(
        start:&SessionStart<'_>, path:&Path, address:SocketAddrV4,
        expected_world:Option<WorldIdentity>, minimum_sequence:u64, scope:TransportScope,
    ) -> Result<(Self,GlobalSessionBridge),String> {
        Self::pair(
            start,
            GlobalSessionBridge::resume_host_scoped(start,path,address,expected_world,minimum_sequence,scope)?,
        )
    }
    fn matches(&self, bridge: &GlobalSessionBridge) -> Result<(), String> {
        if self.role != bridge.role() || self.world != bridge.network_world()
            ||self.station_solo_world!=bridge.station_solo_world()||self.hd_sandbox_world!=bridge.hd_sandbox_world()
            ||self.hd_network_world!=bridge.hd_network_scene_selection().map(|(world,_,_)|world) {
            Err("session controls attached to another authority".into())
        } else {
            Ok(())
        }
    }
    /// Immutable local Guest idle presentation policy, never a Guest wallet,
    /// selected paid tool, pulse permission or accepted activation witness.
    /// The actual current binding and fresh host-confirmed foot pose must exist.
    /// E280/V7 open gate: actual Guest activation needs a binding-scoped,
    /// monotone Host decision for this actor/tool (and separate confirmed
    /// contact/receipt proof). Cumulative ingress ACK is not that decision.
    pub(crate) fn guest_idle_tool(&self,bridge:&GlobalSessionBridge)->Option<&ForestTool>{
        if self.matches(bridge).is_err()||self.role!=SessionRole::Guest||self.fault.is_some()||bridge.fault().is_some()
            ||self.guest_phase!=SessionPhase::GuestReady||!(0.0..=MAX_CONFIRMED_POSE_AGE_S).contains(&self.pose_age_s)
            ||bridge.guest_session().is_none()||bridge.surface().is_none()||bridge.confirmed_guest_body_pose().is_none()
            ||bridge.guest_equipment_v9_status().0{return None;}
        let t=&self.guest_display_tool;
        (t.id=="atem"&&t.supported&&matches!(&t.effect,crate::preview_economy::ForestHeatEffect::Direct)).then_some(t)
    }
    pub(crate) fn guest_equipment_read<'a>(&'a self,bridge:&'a GlobalSessionBridge)->Option<GuestEquipmentRead<'a>>{
        if self.matches(bridge).is_err()||self.role!=SessionRole::Guest||self.fault.is_some()||bridge.fault().is_some()
            ||self.guest_phase!=SessionPhase::GuestReady||bridge.guest_session().is_none()||self.guest_catalog.len()!=EQUIPMENT_COUNT
            ||self.guest_catalog.iter().zip(EQUIPMENT_IDS).any(|(t,id)|t.id!=id){return None;}
        let snapshot=bridge.guest_equipment_snapshot()?;
        // Static recipe identity comes from the same validated local config;
        // the Host may truthfully advertise effective paid-research budget or
        // radius but may not replace immutable price/reach/cadence/tool IDs.
        for (actual,base) in snapshot.offers.iter().copied().zip(self.guest_base_offers){
            match(actual,base){
                (None,None)=>{},(Some(a),Some(b)) if a.price.to_bits()==b.price.to_bits()
                    &&a.reach_m.to_bits()==b.reach_m.to_bits()&&a.step_s.to_bits()==b.step_s.to_bits()=>{},
                _=>return None,
            }
        }
        Some(GuestEquipmentRead{snapshot,tools:&self.guest_catalog})
    }
    pub(crate) fn guest_equipped_tool<'a>(&'a self,bridge:&'a GlobalSessionBridge)->Option<(GuestEquipment,&'a ForestTool,EquipmentOffer)>{
        if !(0.0..=MAX_CONFIRMED_POSE_AGE_S).contains(&self.pose_age_s)||bridge.confirmed_guest_body_pose().is_none(){return None;}
        let read=self.guest_equipment_read(bridge)?;
        let equipment=read.snapshot.equipped;
        let index=usize::from(equipment.index);
        let tool=read.tools.get(index)?;
        let configured=matches!(&tool.effect,crate::preview_economy::ForestHeatEffect::Configured(_));
        if !read.snapshot.owned(index)||!tool.supported||configured!=(index>=DIRECT_COUNT)
            ||configured&&!bridge.guest_equipment_v10_status().0{return None;}
        Some((equipment,tool,read.snapshot.offer(index)?))
    }
    /// Actual V13 observed Host's immutable display terms, not the Guest's
    /// equipped/owned tool, balance or permission to issue a command. The
    /// local Guest catalog was loaded against this exact frozen bridge profile.
    /// A Host stamp alone cannot supply either a pose or a foreign recipe.
    pub(crate) fn remote_host_display_tool(&self,bridge:&GlobalSessionBridge,binding:SessionBinding,stamp:RemoteHostToolStamp)->Option<&ForestTool>{
        if self.matches(bridge).is_err()||self.role!=SessionRole::Guest||self.fault.is_some()||bridge.fault().is_some()
            ||self.guest_phase!=SessionPhase::GuestReady||!(0.0..=MAX_CONFIRMED_POSE_AGE_S).contains(&self.pose_age_s)
            ||bridge.remote_host_tools_v13_status()!=(true,true,false)||bridge.remote_host_tool_stamp()!=Some((binding,stamp))
            ||binding.peer!=crate::preview_coop::GUEST_PEER||bridge.network_world()!=Some(binding.world)||bridge.guest_session()!=Some(binding.session)
            ||stamp.validate().is_err()||bridge.source_sequence()?<stamp.source_sequence||bridge.confirmed_world_time()?.confirmed_frame<stamp.confirmed_frame
            ||bridge.surface().is_none()||bridge.confirmed_guest_body_pose().is_none()||self.guest_catalog.len()!=EQUIPMENT_COUNT
            ||self.guest_catalog.iter().zip(EQUIPMENT_IDS).any(|(t,id)|t.id!=id){return None;}
        let body=bridge.confirmed_guest_remote_foot_pose()?;
        if bridge.fleet_pose_capability(){
            let pose=bridge.confirmed_guest_fleet_pose()?;
            if pose.confirmed_frame<stamp.confirmed_frame||!matches!(pose.host,crate::transport::HostPresence::Foot(p) if p==*body){return None;}
        }else if bridge.confirmed_guest_fleet_pose().is_some(){return None;}
        let equipment=stamp.equipment()?;let index=usize::from(equipment.index);let tool=self.guest_catalog.get(index)?;
        let configured=matches!(&tool.effect,crate::preview_economy::ForestHeatEffect::Configured(_));
        if index==0||!tool.supported||configured!=(index>=DIRECT_COUNT)||configured&&!bridge.configured_heat_capability(){return None;}
        Some(tool)
    }
    /// Private capability, not a Display/Debug/HUD string. Caller may explicitly
    /// copy to a secure join form; never append token_hex to logs or screenshots.
    pub fn private_join_ticket(&self, bridge: &GlobalSessionBridge) -> Result<JoinTicket, String> {
        self.matches(bridge)?;
        bridge
            .join_ticket()
            .ok_or("only host provides a join ticket".into())
    }
    pub fn reconnect_guest(
        &mut self,
        bridge: &mut GlobalSessionBridge,
        private_ticket: JoinTicket,
    ) -> Result<(), String> {
        self.matches(bridge)?;
        bridge.reconnect_guest(private_ticket)?;
        self.guest_phase = SessionPhase::GuestConnecting;
        self.reset_guest_input();
        Ok(())
    }
    pub fn disconnect_guest(&mut self, bridge: &mut GlobalSessionBridge) -> Result<(), String> {
        self.matches(bridge)?;
        bridge.disconnect_guest()?;
        self.guest_phase = SessionPhase::GuestDisconnected;
        self.reset_guest_input();
        Ok(())
    }
    fn reset_guest_input(&mut self) {
        self.pose_age_s = f64::INFINITY;
        self.pending_look = (0., 0.);
        self.last_enabled = false;
        self.input_elapsed = INPUT_INTERVAL_S;
        self.heat_elapsed = self.guest_tool_period_s;self.guest_equipped_identity=None;
    }
    fn observe_guest_events(&mut self,events:&[GuestEvent]){
        for event in events{
            match event{
                GuestEvent::Ready(_)=>{self.guest_phase=SessionPhase::GuestReady;self.reset_guest_input();},
                GuestEvent::PoseConfirmed{..}=>{self.pose_age_s=0.;},
                GuestEvent::Recovered{..} if self.hd_network_world.is_some()=>{self.reset_guest_input();},
                GuestEvent::Disconnected(_)|GuestEvent::Error(_)=>{self.guest_phase=SessionPhase::GuestDisconnected;self.reset_guest_input();},
                _=>{},
            }
        }
    }
    /// Same existing authenticated replica/pose/object read transport
    /// while selected HD Guest is pending native proof. No prediction,
    /// simulation time, neutral movement send, heat, equipment order, or
    /// retry may execute; only actual received events and read subscriptions.
    pub(crate) fn poll_hd_network_guest_bootstrap(&mut self,bridge:&mut GlobalSessionBridge,dt_s:f64)->Result<ControlsTick,String>{
        self.matches(bridge)?;
        if self.role!=SessionRole::Guest||self.hd_network_world.is_none()||!bridge.hd_network_quarantined()
            ||self.fault.is_some()||!dt_s.is_finite()||dt_s<0.{
            return Err("actual selected HD Guest read-only bootstrap required".into());
        }
        self.pose_age_s=(self.pose_age_s+dt_s).min(f64::INFINITY);
        self.pending_look=(0.,0.);self.last_enabled=false;self.heat_elapsed=0.;self.input_elapsed=INPUT_INTERVAL_S;
        let session=bridge.poll_hd_network_guest_bootstrap()?;
        let SessionFrameAuthority::Guest{network,..}=&session.authority else{return Err("foreign HD Guest read tick".into());};
        self.observe_guest_events(&network.events);
        // Actual same Guest pose lane, enabled only after authenticated
        // current Welcome/replica. This requests read-only pose updates.
        let warning=if self.guest_phase==SessionPhase::GuestReady&&bridge.guest_session().is_some()&&bridge.surface().is_some(){
            bridge.enable_guest_pose_replication().err()
        }else{None};
        let hud=self.hud(bridge)?;
        Ok(ControlsTick{session,hud,sent_movement:None,movement_backpressure:false,movement_warning:warning,solo_scene:None})
    }
    /// Optional deterministic separate guest spawn chosen by the native host
    /// before the first peer tick. The bridge validates the physical spawn on join.
    pub fn set_host_guest_spawn(&mut self, spawn: HostSpawn) -> Result<(), String> {
        if self.role != SessionRole::Host || self.host_tick != 0 || self.active_peer.is_some() || self.hd_network_world.is_some() {
            return Err("host guest spawn must be fixed before first session tick; selected HD requires actual native proof".into());
        }
        self.host_spawn = spawn;
        Ok(())
    }
    /// Bind one canonical remote structure union before the first actual
    /// selected HD Host release/ticket. The original current native proof
    /// supplies the exact selected plan and verified separate spawn; old
    /// callers/Guest controls cannot create a new support owner.
    pub(crate) fn bind_hd_peer_support(&mut self,bridge:&GlobalSessionBridge,proof:&impl HdNetworkActivationWitness,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,local_support:&WorldSupport,
        plan:&NormalHomebasePlan)->Result<(),String>{
        if !bridge.matches_hd_network_activation(proof){return Err("foreign actual V16 Host peer source".into());}
        self.bind_hd_peer_support_inner(bridge,proof,terrain,layout,local_support,plan,None)
    }
    pub(crate) fn bind_hd_combined_peer_support(&mut self,bridge:&GlobalSessionBridge,proof:&impl HdCombinedActivationWitness,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,local_support:&WorldSupport,plan:&NormalHomebasePlan)->Result<(),String>{
        if !bridge.matches_hd_combined_activation(proof){return Err("foreign actual V17 Host peer source".into());}
        self.bind_hd_peer_support_inner(bridge,proof,terrain,layout,local_support,plan,Some(proof.hd_combined_paid_wings()))
    }
    fn bind_hd_peer_support_inner(&mut self,bridge:&GlobalSessionBridge,proof:&impl HdNetworkActivationWitness,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,local_support:&WorldSupport,plan:&NormalHomebasePlan,paid_wings:Option<usize>)->Result<(),String>{
        self.matches(bridge)?;
        let (world,selected_plan,_)=bridge.hd_network_scene_selection().ok_or("actual selected HD Host identity absent")?;
        let spawn=proof.hd_verified_guest_spawn().ok_or("actual verified HD Host guest spawn absent")?;
        if self.role!=SessionRole::Host||self.host_tick!=0||self.active_peer.is_some()||self.fault.is_some()
            ||self.hd_peer_support.is_some()||!bridge.hd_network_quarantined()
            ||local_support.native_doors().is_some()||plan.frozen_selection_bytes().as_slice()!=selected_plan{
            return Err("foreign/stale actual HD Host peer support preparation".into());
        }
        let peer=self.peer_movement.as_ref().ok_or("actual Host movement owner absent")?;
        let foot=local_support.walkable_ground(terrain,spawn.direction).ok_or("verified original local spawn no longer supported")?;
        if !hd_peer_near(bridge.runtime().movement().direction(),foot,terrain.radius_m())
            ||local_support.movement_blocked(foot,foot,bridge.runtime().settings().stand_body_m,0.){
            return Err("verified original local spawn no longer in clear selected near support".into());
        }
        let support=if let Some(wings)=paid_wings{
            GlobalPeerSupport::new_bound_combined(world,terrain.clone(),layout.clone(),PeerSupportPolicy::default(),peer,plan,selected_plan,spawn,foot,local_support,wings)?
        }else{GlobalPeerSupport::new_bound_normal(world,terrain.clone(),layout.clone(),PeerSupportPolicy::default(),
            peer,plan,selected_plan,spawn,foot)?};
        self.hd_peer_support=Some(HdPeerSupportBinding{support,activation:Some(proof.hd_activation_frontier().clone()),spawn});
        Ok(())
    }
    /// Same already bound peer structure owner, only after actual paid
    /// original support has been published and propagated. No current peer
    /// may move or connect through an outdated paid wing mirror.
    pub(crate) fn refresh_hd_combined_station_support(&mut self,bridge:&mut GlobalSessionBridge,plan:&NormalHomebasePlan,
        actual:&WorldSupport,wings:usize)->Result<(),String>{
        self.matches(bridge)?;
        let (_,selected_plan,_)=bridge.hd_network_scene_selection().ok_or("actual combined Station plan missing")?;
        if self.role!=SessionRole::Host||self.fault.is_some()||self.active_peer.is_some()||bridge.host_industry_topology_binding().is_some()
            ||bridge.hd_combined_station_rebind_pending()!=Some(wings)||bridge.extended_active_frame().is_some()||bridge.hd_network_quarantined()
            ||plan.frozen_selection_bytes().as_slice()!=selected_plan{return Err("foreign current combined paid Station mirror".into());}
        let peer=self.peer_movement.as_ref().ok_or("actual peer movement owner missing")?;
        let bound=self.hd_peer_support.as_mut().ok_or("actual combined peer support missing")?;
        if bound.activation.is_some(){return Err("actual combined Host still pending".into());}
        bound.support.mirror_combined_station(peer,plan,actual,wings)?;
        bridge.finish_hd_combined_station_rebind(wings)
    }
    pub(crate) fn hd_selected_host_spawn(&self)->Option<HostSpawn>{
        let bound=self.hd_peer_support.as_ref()?;
        (self.role==SessionRole::Host&&self.hd_network_world.is_some()&&bound.activation.is_none()
            &&self.fault.is_none()).then_some(bound.spawn)
    }
    /// One actual typed native physical activation, with exact Host-owned
    /// spawn installed before first poll/ticket. The old arbitrary initial
    /// HostSpawn setter is not a selected-HD admission route.
    pub(crate) fn release_hd_network_activation(&mut self,bridge:&mut GlobalSessionBridge,proof:&impl HdNetworkActivationWitness)
        ->Result<(),String>{
        self.matches(bridge)?;
        if self.hd_network_world.is_none()||self.fault.is_some()||!bridge.matches_hd_network_activation(proof){
            return Err("foreign/stale actual native HD network controls proof".into());
        }
        let spawn=proof.hd_verified_guest_spawn();
        match self.role{
            SessionRole::Host if self.host_tick==0&&self.active_peer.is_none()&&spawn.is_some()
                &&self.hd_peer_support.as_ref().is_some_and(|b|Some(b.spawn)==spawn
                    &&b.activation.as_ref()==Some(proof.hd_activation_frontier()))=>{},
            SessionRole::Guest if self.guest_phase==SessionPhase::GuestReady&&self.pose_age_s<=MAX_CONFIRMED_POSE_AGE_S
                &&bridge.confirmed_guest_body_pose().is_some()&&spawn.is_none()=>{},
            _=>return Err("HD activation requires actual unstarted Host or current authenticated Guest body".into()),
        }
        bridge.release_hd_network_activation(proof)?;
        if let Some(spawn)=spawn{
            self.host_spawn=spawn;
            self.hd_peer_support.as_mut().expect("verified actual peer support binding").activation=None;
        }
        self.pending_look=(0.,0.);self.last_enabled=false;self.input_elapsed=INPUT_INTERVAL_S;self.heat_elapsed=0.;
        Ok(())
    }
    /// Consume only the distinct V17 witness, the same actual controls,
    /// the prebound expanded peer union and the actual Guest Grant.
    pub(crate) fn release_hd_combined_activation(&mut self,bridge:&mut GlobalSessionBridge,proof:&impl HdCombinedActivationWitness)->Result<(),String>{
        self.matches(bridge)?;
        if self.hd_network_world.is_none()||self.fault.is_some()||!bridge.matches_hd_combined_activation(proof){
            return Err("foreign/stale actual native combined HD controls proof".into());}
        let spawn=proof.hd_verified_guest_spawn();
        match self.role{
            SessionRole::Host if self.host_tick==0&&self.active_peer.is_none()&&spawn.is_some()
                &&self.hd_peer_support.as_ref().is_some_and(|b|Some(b.spawn)==spawn&&b.activation.as_ref()==Some(proof.hd_activation_frontier()))=>{},
            SessionRole::Guest if self.guest_phase==SessionPhase::GuestReady&&self.pose_age_s<=MAX_CONFIRMED_POSE_AGE_S
                &&bridge.confirmed_guest_body_pose().is_some()&&spawn.is_none()&&bridge.guest_industry_topology_control_ready()=>{},
            _=>return Err("V17 requires actual unstarted Host or current authenticated granted Guest body".into()),
        }
        bridge.release_hd_combined_activation(proof)?;
        if let Some(spawn)=spawn{self.host_spawn=spawn;self.hd_peer_support.as_mut().expect("actual combined peer support binding").activation=None;}
        self.pending_look=(0.,0.);self.last_enabled=false;self.input_elapsed=INPUT_INTERVAL_S;self.heat_elapsed=0.;Ok(())
    }
    /// Native updates this from the real attached Fleet before the owner
    /// tick. A still-occupied seat keeps ownership while peer negotiation or
    /// modal readiness blocks vehicle movement/heat. No old foot camera.
    pub(crate) fn set_host_fleet_seated(&mut self,bridge:&GlobalSessionBridge,seated:bool)->Result<(),String>{
        self.matches(bridge)?;
        if self.role!=SessionRole::Host||seated&&!bridge.fleet_pose_capability(){
            return Err("foreign native Host fleet seat gate".into());
        }
        self.host_fleet_seated=seated;Ok(())
    }
    /// Actual selected local station's physical Fleet gate owns the seat;
    /// matching controls carry no independent seated state or clock.
    pub(crate) fn set_station_solo_seated(&mut self,bridge:&mut GlobalSessionBridge,seated:bool)->Result<(),String>{
        self.matches(bridge)?;
        if self.role!=SessionRole::Solo||self.fault.is_some(){return Err("foreign selected station Solo controls".into());}
        let world=self.station_solo_world.ok_or("actual station Solo seat was not selected")?;
        bridge.set_station_solo_seated(world,seated)
    }
    /// No ControlFrame can accidentally provide foot movement/heat/shop in
    /// this path. Same bounded authority dt and one existing SessionTick/HUD.
    pub(crate) fn tick_station_solo_seat(&mut self,bridge:&mut GlobalSessionBridge,terrain:&ForestTerrain,
        simulation_paused:bool,dt_s:f64)->Result<ControlsTick,String>{
        self.matches(bridge)?;
        if self.role!=SessionRole::Solo||self.fault.is_some()||!bridge.station_solo_seated(){return Err("selected local station seat unavailable".into());}
        if !dt_s.is_finite()||dt_s<0.0{return Err("invalid station Solo seat frame time".into());}
        let world=self.station_solo_world.ok_or("actual station Solo seat was not selected")?;
        let dt=if simulation_paused{0.0}else{dt_s.min(MAX_FRAME_S)};
        let session=bridge.tick_station_solo_seat(world,terrain,dt)?;
        let hud=self.hud(bridge)?;
        Ok(ControlsTick{session,hud,sent_movement:None,movement_backpressure:false,movement_warning:None,solo_scene:None})
    }
    /// Native actual Host fleet completion after all confirmed work, before
    /// E249 owner-frame close. Never run another movement/heat/time step here.
    /// For an idle/modal frame use the unchanged real fleet mechanical read
    /// so the same current binding still receives a truthful keepalive.
    pub(crate) fn publish_host_fleet_frame(&mut self,bridge:&mut GlobalSessionBridge,driven:bool,vehicle:Option<FleetRigPose>)->Result<bool,String>{
        self.set_host_fleet_seated(bridge,driven)?;
        if self.fault.is_some()||bridge.fault().is_some()||!bridge.fleet_pose_capability(){return Err("Host fleet presentation unavailable".into());}
        let result=if let Some(snapshot)=self.active_peer.and_then(|b|self.peer_movement.as_ref()?.snapshot(b).ok()) {
            bridge.publish_host_fleet_pose(self.host_tick,driven,vehicle,snapshot)
        }else{Ok(false)};
        // Independent existing bounded v5 status slot. Publish only actual
        // current owner serial after external work, not a second clock tick.
        bridge.publish_confirmed_world_time_status(true);
        result
    }
    /// One actual independently sampled local input, consumed by the
    /// same existing Host tick. The second player never owns a world clock.
    pub(crate) fn queue_local_partner_input(&mut self,bridge:&GlobalSessionBridge,input:RuntimeInput,dt_s:f64,physical_ready:bool)->Result<(),String>{
        self.matches(bridge)?;
        if !bridge.local_split_selected()||!Self::valid_motion(input.movement)||!dt_s.is_finite()||dt_s<0.
            ||self.local_partner_input.is_some(){return Err("invalid or duplicate local partner frame".into());}
        self.local_partner_input=Some((input,dt_s,physical_ready));Ok(())
    }
    pub(crate) fn discard_local_partner_input(&mut self){self.local_partner_input=None;}
    pub(crate) fn local_partner_pose(&self,bridge:&GlobalSessionBridge)->Option<BodyPose>{
        if !bridge.local_split_selected()||!bridge.local_partner_controls_ready(){return None;}
        self.host_peer_body_read(bridge).ok()?.body()
    }
    /// During an actual loading/paused/retracted local P2 step the last valid
    /// owned body still anchors streaming and its waiting camera. This is not
    /// fresh aim, and topology/equipment/fresh simulation gates remain separate.
    pub(crate) fn local_partner_observer_snapshot(&self,bridge:&GlobalSessionBridge)->Option<PeerPoseSnapshot>{
        if !bridge.local_split_selected()||self.active_peer!=bridge.local_partner_binding(){return None;}
        self.host_peer_body_read(bridge).ok()?.snapshot()
    }
    pub(crate) fn local_partner_observer_pose(&self,bridge:&GlobalSessionBridge)->Option<BodyPose>{
        self.local_partner_observer_snapshot(bridge).as_ref().map(body_pose_from_peer)
    }
    pub(crate) fn local_partner_spawn_read(&self,bridge:&GlobalSessionBridge)->Option<LocalSplitSpawnRead>{
        if self.role!=SessionRole::Host||!bridge.local_split_selected()||bridge.hd_network_quarantined()||bridge.fault().is_some()
            ||self.fault.is_some()||self.matches(bridge).is_err()||self.active_peer.is_some()||bridge.local_partner_binding().is_some(){return None;}
        let world=self.hd_network_world?;
        let retained=self.peer_movement.as_ref()?.disconnected_checkpoint(crate::preview_coop::GUEST_PEER).ok()?;
        if retained.is_some_and(|r|r.binding().world!=world){return None;}
        let direction=retained.map(|r|r.direction()).unwrap_or(self.hd_selected_host_spawn()?.direction).try_normalize()?;
        Some(LocalSplitSpawnRead{world,direction,retained})
    }
    pub(crate) fn local_partner_max_step(&self,bridge:&GlobalSessionBridge)->Option<f64>{
        self.local_partner_observer_snapshot(bridge)?;
        self.peer_movement.as_ref()?.support_frame_arc_bound(self.host_tick.checked_add(1)?,bridge.runtime().settings().max_dt_s).ok()
    }
    pub(crate) fn host_peer_body_read(&self,bridge:&GlobalSessionBridge)->Result<HostPeerBodyRead,String>{
        self.matches(bridge)?;
        if self.role!=SessionRole::Host||!bridge.hd_combined_host_jetpack_selected()||bridge.hd_network_quarantined()
            ||self.fault.is_some()||bridge.fault().is_some()||self.active_peer!=bridge.host_industry_topology_binding(){
            return Err("actual V17 Host authenticated body frontier unavailable".into());}
        let world=self.hd_network_world.ok_or("actual V17 Host world missing")?;
        let peer=if let Some(b)=self.active_peer{
            let movement=self.peer_movement.as_ref().ok_or("actual Host movement owner missing")?;
            // Physical local body remains valid on an explicit zero-dt held
            // frame, but does NOT grant new simulated-through/camera input.
            // Historical LAN still requires its original simulated tick.
            let (p,current)=if bridge.local_split_selected(){
                let read=movement.support_read(b).map_err(|e|format!("actual peer body: {e:?}"))?;
                (read.snapshot(),read.pose_valid()&&read.owner_tick()==Some(self.host_tick))
            }else{
                let p=movement.snapshot(b).map_err(|e|format!("actual peer body: {e:?}"))?;
                (p,p.simulated_tick==Some(self.host_tick))
            };
            if p.binding!=b||b.world!=world||!current||p.simulated_through>p.accepted_through||!p.foot_body.is_finite(){
                return Err("actual current simulated peer body unavailable".into());}Some(p)
        }else{None};
        Ok(HostPeerBodyRead{world,source:bridge.source_sequence().ok_or("actual V17 source missing")?,
            clock:bridge.confirmed_world_time().ok_or("actual V17 clock missing")?,frame:bridge.extended_active_frame(),host_tick:self.host_tick,peer})
    }
    /// Current validated host-owned remote camera (not a guest-supplied pose).
    pub fn trusted_remote_camera(&self) -> Option<CameraPose> {
        if self.fault.is_some() {
            return None;
        }
        let peer = self.peer_movement.as_ref()?;
        let witness = peer.camera_for_aim(self.active_peer?)?;
        peer.validate_camera_witness(witness)
    }
    /// Native rendering must use this confirmed body-space camera for a
    /// guest; no predicted fallback when waiting, stale or disconnected.
    /// Actual selected HD Guest may walk independently, but no unproved
    /// far shop or heat request should leave the honest client. Host
    /// independently verifies actual near optics again after simulation.
    fn hd_guest_near_host(&self,bridge:&GlobalSessionBridge)->bool{
        if self.hd_network_world.is_none()||self.role!=SessionRole::Guest{return true;}
        if self.pose_age_s>MAX_CONFIRMED_POSE_AGE_S{return false;}
        bridge.confirmed_guest_body_pose().zip(bridge.confirmed_guest_remote_foot_pose()).is_some_and(|(guest,host)|
            hd_peer_near(DVec3::from_array(host.foot_body),DVec3::from_array(guest.foot_body),bridge.profile().identity().radius_m))
    }
    pub fn presentation_camera(&self, bridge: &GlobalSessionBridge) -> Option<CameraPose> {
        self.hud(bridge)
            .ok()?
            .confirmed_local_pose
            .as_ref()
            .map(body_pose_camera)
    }
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    pub fn hud(&self, bridge: &GlobalSessionBridge) -> Result<SessionHud, String> {
        self.matches(bridge)?;
        let faulted = self.fault.is_some() || bridge.fault().is_some();
        let phase = if faulted {
            SessionPhase::Faulted
        } else {
            match self.role {
                SessionRole::Solo => SessionPhase::Solo,
                SessionRole::Host => {
                    if self.active_peer.is_some() {
                        SessionPhase::HostConnected
                    } else {
                        SessionPhase::HostWaiting
                    }
                }
                SessionRole::Guest => self.guest_phase,
            }
        };
        let ready = self.role != SessionRole::Guest || phase == SessionPhase::GuestReady;
        let remote = (!faulted)
            .then_some(self.active_peer)
            .flatten()
            .and_then(|b| self.peer_movement.as_ref()?.snapshot(b).ok());
        let guest_current = !faulted&&phase==SessionPhase::GuestReady&&self.pose_age_s<=MAX_CONFIRMED_POSE_AGE_S;
        let remote_fleet=if guest_current {bridge.confirmed_guest_fleet_pose().copied()}else{None};
        let local_pose = if faulted || self.role==SessionRole::Host&&self.host_fleet_seated || bridge.station_solo_seated() || bridge.station_solo_pending() {
            None
        } else if self.role == SessionRole::Guest {
            if guest_current{bridge.confirmed_guest_body_pose().copied()}else{None}
        } else {
            Some(body_pose_from_movement(bridge.runtime().movement(),bridge.runtime().settings()))
        };
        let remote_pose = if self.role == SessionRole::Guest {
            if guest_current{bridge.confirmed_guest_remote_foot_pose().copied()}else{None}
        } else {remote.as_ref().map(body_pose_from_peer)};
        Ok(SessionHud {
            role: self.role,
            phase,
            host_address: (!(faulted&&self.hd_network_world.is_some())).then(||bridge.join_ticket()).flatten().map(|t|t.address),
            guest_session: if self.role == SessionRole::Host {
                self.active_peer.map(|b| b.session)
            } else {
                bridge.guest_session()
            },
            confirmed_area_m2: if ready { bridge.area_m2() } else { None },
            source_sequence: if ready {
                bridge.source_sequence()
            } else {
                None
            },
            confirmed_balance: bridge.economy().map(ForestEconomy::balance).or_else(||self.guest_equipment_read(bridge).map(|r|r.snapshot.balance)),
            shop_available: !faulted&&!bridge.hd_network_quarantined()&&!bridge.station_solo_pending()&&!bridge.station_solo_seated()
                &&!(bridge.hd_combined_host_jetpack_selected()&&self.host_fleet_seated)&&(self.role!=SessionRole::Guest||guest_current&&self.guest_equipment_read(bridge).is_some()
                &&bridge.guest_equipment_pending().is_none()&&bridge.guest_industry_topology_control_ready()&&self.hd_guest_near_host(bridge)),
            checkpoint_available: !faulted && !bridge.hd_network_quarantined() && self.role != SessionRole::Guest && bridge.hd_sandbox_world().is_none() && !bridge.station_solo_pending() && !bridge.station_solo_seated()
                &&!(bridge.hd_combined_host_jetpack_selected()&&self.host_fleet_seated),
            authoritative_remote_pose: remote,
            confirmed_local_pose: local_pose,
            confirmed_remote_pose: remote_pose,
            confirmed_pose_sequence: if guest_current{bridge.confirmed_guest_pose_sequence()}else{None},
            confirmed_remote_fleet:remote_fleet,
        })
    }
    /// F5 after this controller's tick; guest cannot write host checkpoints.
    pub fn save_checkpoint(
        &self,
        bridge: &GlobalSessionBridge,
        path: &Path,
        layout: &ForestLayout,
    ) -> Result<(), String> {
        self.matches(bridge)?;
        if self.fault.is_some() {
            return Err("session controls authority fault".into());
        }
        bridge.save_checkpoint(path, layout)
    }
    /// Initial save creation: preserve the same role and authority-fault gate,
    /// but never replace an already existing checkpoint.
    pub fn save_new_checkpoint(
        &self,
        bridge: &GlobalSessionBridge,
        path: &Path,
        layout: &ForestLayout,
    ) -> Result<(), String> {
        self.matches(bridge)?;
        if self.fault.is_some() {
            return Err("session controls authority fault".into());
        }
        bridge.save_new_checkpoint(path, layout)
    }
    fn valid_motion(m: MovementInput) -> bool {
        [m.forward, m.right]
            .into_iter()
            .all(|v| v.is_finite() && (-1.0..=1.0).contains(&v))
            && [m.yaw_rad, m.pitch_rad]
                .into_iter()
                .all(|v| v.is_finite() && v.abs() <= std::f64::consts::PI)
    }
    /// Drive exactly one real authority tick. The local guest camera is a
    /// presentation prediction only; host camera/reach derives independently
    /// from its own simulated peer and actual scene blocker query.
    pub fn tick(
        &mut self,
        bridge: &mut GlobalSessionBridge,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: ControlFrame,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
    ) -> Result<ControlsTick, String> {
        self.tick_with_sweep(bridge,terrain,support,input,dt_s,|_,_,to,h|obstacle(to,h),blocker)
    }
    /// Historical ground-only route with the explicit actual body sweeps.
    pub(crate) fn tick_with_sweep(
        &mut self,
        bridge:&mut GlobalSessionBridge,
        terrain:&ForestTerrain,
        support:&WorldSupport,
        input:ControlFrame,
        dt_s:f64,
        obstacle:impl FnMut(ControlObstacleActor,DVec3,DVec3,f64)->bool,
        blocker:impl FnMut(CameraPose,f64)->Option<f64>,
    )->Result<ControlsTick,String>{
        self.tick_inner(bridge,terrain,support,input,dt_s,obstacle,blocker,None,false,None,None)
    }
    /// Native knows whether actual scene/stream/identity readiness was lost.
    /// Explicit revocation is separate from an ordinary same-world pause.
    pub fn invalidate_configured_scene(&self,bridge:&mut GlobalSessionBridge)->Result<(),String>{
        self.matches(bridge)?;
        bridge.invalidate_configured_scene();
        Ok(())
    }
    /// Actual native scene route. The same controls cadence calls exactly one
    /// session authority tick for each role. A guest must opt into the bridge's
    /// canonical object replication and wait for its current confirmed pose
    /// and object snapshot before any scene heat hint can be sent.
    pub fn tick_scene(
        &mut self,
        bridge: &mut GlobalSessionBridge,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: ControlFrame,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Result<ControlsTick, String> {
        self.tick_scene_with_sweep(bridge,world,scene,frame,terrain,support,input,dt_s,|_,_,to,h|obstacle(to,h))
    }
    /// Actual native body query seam. A collision provider may keep old
    /// paid/robot/other endpoint checks at 'to' and test verified trees over
    /// the actual from/to capsule. Unknown peer/scene coverage is the
    /// provider's fail-closed responsibility; this does not certify HD art.
    pub(crate) fn tick_scene_with_sweep(
        &mut self,
        bridge:&mut GlobalSessionBridge,
        world:&World,
        scene:&SceneContactQuery<'_, '_>,
        frame:LocalFrame,
        terrain:&ForestTerrain,
        support:&WorldSupport,
        input:ControlFrame,
        dt_s:f64,
        obstacle:impl FnMut(ControlObstacleActor,DVec3,DVec3,f64)->bool,
    )->Result<ControlsTick,String>{
        self.tick_inner(bridge,terrain,support,input,dt_s,obstacle,|_,_|None,Some((world,scene,frame)),false,None,None)
    }
    /// Selected native HD Host only. One actual current near scene and
    /// selected original Base plan are supplied alongside the canonical
    /// terrain/layout Arcs. Strict peer callbacks report unavailable
    /// coverage as Err; first/rejoin spawn has distinct actual source proof
    /// because its new binding has no prior simulated camera/pose.
    pub(crate) fn tick_scene_with_verified_peer_support(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,plan:&NormalHomebasePlan,
        input:ControlFrame,dt_s:f64,mut local_obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut peer_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut spawn_obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<ControlsTick,String>{
        let route=HdPeerFrame{layout,plan,sweep:&mut peer_obstacle,spawn:&mut spawn_obstacle,remote:None,split_optics:None,combined:false,driver_direction:None};
        self.tick_inner(bridge,terrain,support,input,dt_s,|actor,a,b,h|
            actor!=ControlObstacleActor::Local(SessionRole::Host)||local_obstacle(a,b,h),
            |_,_|None,Some((world,scene,frame)),false,None,Some(route))
    }
    /// V17 must separately supply its true current composite original tree
    /// + paid structure obstacle source for the actual local peer sweep
    /// and new/rejoin spawn. The old V16 tree-only wrapper cannot select it.
    pub(crate) fn tick_scene_with_verified_combined_peer_support(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,plan:&NormalHomebasePlan,
        input:ControlFrame,dt_s:f64,mut local_obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut peer_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut spawn_obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<ControlsTick,String>{
        self.tick_scene_with_verified_combined_motion(bridge,world,scene,frame,terrain,layout,support,plan,input,dt_s,None,None,
            &mut local_obstacle,&mut peer_obstacle,&mut spawn_obstacle)
    }
    /// One actual combined Host frame with the genuine seated observer OR
    /// on-foot paid-pack lease. Both the peer and local body still use the
    /// same existing movement owners and canonical world time.
    pub(crate) fn tick_scene_with_verified_combined_motion(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,plan:&NormalHomebasePlan,
        input:ControlFrame,dt_s:f64,driver:Option<&dyn HdCombinedDriverWitness>,mut jetpack:Option<JetpackStep<'_>>,
        mut local_obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut peer_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut spawn_obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<ControlsTick,String>{
        let direction=driver.and_then(|read|read.driver_direction(bridge));
        if !bridge.hd_combined_host_jetpack_selected()||self.host_fleet_seated!=direction.is_some()
            ||driver.is_some()!=direction.is_some()||direction.is_some_and(|d|!d.is_finite()||!d.is_normalized())
            ||direction.is_some()&&jetpack.is_some(){
            if let Some(pack)=jetpack.as_mut(){pack.suppress_input();}
            return Err("actual V17 current physical driver/pack source required".into());
        }
        let route=HdPeerFrame{layout,plan,sweep:&mut peer_obstacle,spawn:&mut spawn_obstacle,remote:None,split_optics:None,combined:true,driver_direction:direction};
        let result=self.tick_inner(bridge,terrain,support,input,dt_s,|actor,a,b,h|
            actor!=ControlObstacleActor::Local(SessionRole::Host)||local_obstacle(a,b,h),
            |_,_|None,Some((world,scene,frame)),false,jetpack.as_mut(),Some(route));
        if result.as_ref().is_err()||result.as_ref().is_ok_and(|t|t.session.authority_fault.is_some())||bridge.fault().is_some(){
            if let Some(pack)=jetpack.as_mut(){pack.suppress_input();}
        }result
    }
    /// One actual combined local hardware pair with separately certified
    /// P2 streaming/contact/optics, no arbitrary LAN guest or second owner.
    pub(crate) fn tick_scene_with_verified_local_split(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,plan:&NormalHomebasePlan,
        input:ControlFrame,dt_s:f64,driver:Option<&dyn HdCombinedDriverWitness>,mut jetpack:Option<JetpackStep<'_>>,
        mut local_obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut peer_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut peer_optics:impl FnMut(SessionBinding,PeerPoseSnapshot,f64)->bool,
        mut spawn_obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<ControlsTick,String>{
        let direction=driver.and_then(|read|read.driver_direction(bridge));
        if !bridge.local_split_selected()||!bridge.hd_combined_host_jetpack_selected()||self.host_fleet_seated!=direction.is_some()
            ||driver.is_some()!=direction.is_some()||direction.is_some_and(|d|!d.is_finite()||!d.is_normalized())
            ||direction.is_some()&&jetpack.is_some(){
            if let Some(pack)=jetpack.as_mut(){pack.suppress_input();}
            return Err("actual V17 current physical driver/pack source required".into());
        }
        let route=HdPeerFrame{layout,plan,sweep:&mut peer_obstacle,spawn:&mut spawn_obstacle,remote:None,split_optics:Some(&mut peer_optics),combined:true,driver_direction:direction};
        let result=self.tick_inner(bridge,terrain,support,input,dt_s,|actor,a,b,h|
            actor!=ControlObstacleActor::Local(SessionRole::Host)||local_obstacle(a,b,h),
            |_,_|None,Some((world,scene,frame)),false,jetpack.as_mut(),Some(route));
        if result.as_ref().is_err()||result.as_ref().is_ok_and(|t|t.session.authority_fault.is_some())||bridge.fault().is_some(){
            if let Some(pack)=jetpack.as_mut(){pack.suppress_input();}
        }result
    }
    /// Actual selected Host may prepare an independently bounded original
    /// remote tree patch from this exact current authenticated body read.
    /// No client-provided observer or future movement/heat permission.
    pub(crate) fn hd_remote_motion_frontier(&self,bridge:&GlobalSessionBridge)->Option<HdRemoteMotionFrontier>{
        if self.role!=SessionRole::Host||self.fault.is_some()||bridge.fault().is_some()||bridge.hd_network_quarantined()
            ||bridge.hd_combined_network_terms().is_some()||self.matches(bridge).is_err(){return None;}
        let world=self.hd_network_world?;
        if self.hd_peer_support.as_ref().is_none_or(|b|b.activation.is_some()){return None;}
        let binding=self.active_peer?;
        let peer=self.peer_movement.as_ref()?.snapshot(binding).ok()?;
        if binding.world!=world||binding.peer!=crate::preview_coop::GUEST_PEER||peer.binding!=binding
            ||peer.simulated_through>peer.accepted_through||!peer.foot_body.is_finite(){return None;}
        Some(HdRemoteMotionFrontier{peer,source:bridge.source_sequence()?})
    }
    /// Explicit separately selected established-peer remote *movement*
    /// route. First/rejoin spawn still uses the real local near proof.
    /// Remote tree sweep and local optical coverage are distinct; a
    /// missing or stale current prior holds only the peer, never enables
    /// an optical query or changes the historical near-only route.
    pub(crate) fn tick_scene_with_verified_remote_peer_support(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,plan:&NormalHomebasePlan,
        input:ControlFrame,dt_s:f64,prior:Option<HdRemoteMotionFrontier>,
        mut local_obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
        mut remote_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut near_optical_obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>,
        mut near_optics:impl FnMut(SessionBinding,PeerPoseSnapshot,f64)->bool,
        mut spawn_obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>,
    )->Result<ControlsTick,String>{
        let remote=HdRemotePeerFrame{prior,sweep:&mut remote_obstacle,near_optics:&mut near_optics};
        let route=HdPeerFrame{layout,plan,sweep:&mut near_optical_obstacle,spawn:&mut spawn_obstacle,remote:Some(remote),split_optics:None,combined:false,driver_direction:None};
        self.tick_inner(bridge,terrain,support,input,dt_s,|actor,a,b,h|
            actor!=ControlObstacleActor::Local(SessionRole::Host)||local_obstacle(a,b,h),
            |_,_|None,Some((world,scene,frame)),false,None,Some(route))
    }
    /// Existing Solo scene/control owner with its optional real paid-pack
    /// lease. Native passes the owner-acquired token synchronously, including
    /// None on selected unbought/revoked frames. Existing raw inputs or network
    /// MovementInput still cannot buy, refill, hold or invent a Jetpack.
    pub(crate) fn tick_scene_with_sweep_jetpack(
        &mut self,bridge:&mut GlobalSessionBridge,world:&World,scene:&SceneContactQuery<'_, '_>,
        frame:LocalFrame,terrain:&ForestTerrain,support:&WorldSupport,input:ControlFrame,dt_s:f64,
        obstacle:impl FnMut(ControlObstacleActor,DVec3,DVec3,f64)->bool,mut jetpack:Option<JetpackStep<'_>>,
    )->Result<ControlsTick,String>{
        let result=self.tick_inner(bridge,terrain,support,input,dt_s,obstacle,|_,_|None,
            Some((world,scene,frame)),true,jetpack.as_mut(),None);
        if result.as_ref().is_err()||result.as_ref().is_ok_and(|t|t.session.authority_fault.is_some())||bridge.fault().is_some(){
            if let Some(pack)=jetpack.as_mut(){pack.suppress_input();}
        }
        result
    }
    fn tick_inner(
        &mut self,
        bridge: &mut GlobalSessionBridge,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        mut input: ControlFrame,
        dt_s: f64,
        mut obstacle: impl FnMut(ControlObstacleActor,DVec3,DVec3,f64) -> bool,
        mut blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
        scene: Option<(&World, &SceneContactQuery<'_, '_>, LocalFrame)>,
        jetpack_route:bool,
        jetpack:Option<&mut JetpackStep<'_>>,
        mut hd_route:Option<HdPeerFrame<'_>>,
    ) -> Result<ControlsTick, String> {
        self.matches(bridge)?;
        if jetpack_route!=bridge.jetpack_solo_selected()||jetpack_route&&(self.role!=SessionRole::Solo||scene.is_none()){
            return Err("selected local Jetpack requires its actual Solo scene controls route".into());
        }
        if self.fault.is_some() {
            return Err("session controls stopped after authority fault".into());
        }
        if bridge.hd_network_quarantined(){
            return if self.role==SessionRole::Guest{self.poll_hd_network_guest_bootstrap(bridge,dt_s)}
                else{Err("selected original HD Host activation still pending, controls denied".into())};
        }
        let selected_hd_host=self.role==SessionRole::Host&&self.hd_network_world.is_some();
        let combined=bridge.hd_combined_network_terms().is_some();
        if selected_hd_host&&combined&&bridge.hd_combined_station_rebind_pending().is_some(){
            return Err("actual newly paid Station support mirror is still pending".into());
        }
        // Old V16 remote tree-only patch cannot certify V17 paid geometry.
        // A combined Host must explicitly supply the actual composite near
        // route, not silently convert an unrelated old callback.
        if selected_hd_host&&hd_route.as_ref().is_some_and(|r|r.combined!=combined||combined&&r.remote.is_some()){
            return Err("selected V17 requires actual composite peer support, not V16 tree-only source".into());
        }
        let remote_motion=hd_route.as_ref().is_some_and(|r|r.remote.is_some());
        // Exactly the previous actual Host-simulated body's full binding,
        // accepted/simulated sequence, camera and canonical source. The
        // native callback has separately matched its actual tree snapshot.
        let remote_motion_ready=hd_route.as_ref().and_then(|r|r.remote.as_ref()?.prior)
            .is_some_and(|prior|self.hd_remote_motion_frontier(bridge)==Some(prior));
        let driver_direction=hd_route.as_ref().and_then(|r|r.driver_direction);
        if selected_hd_host&&combined&&(self.host_fleet_seated!=driver_direction.is_some()||driver_direction.is_some()&&jetpack.is_some()){
            return Err("mixed actual combined Host driver and foot controls".into());
        }
        let host_direction=driver_direction.unwrap_or_else(||bridge.runtime().movement().direction());
        let combined_far=combined&&self.active_peer.and_then(|b|self.peer_movement.as_ref()?.snapshot(b).ok())
            .is_some_and(|p|!hd_peer_near(host_direction,p.foot_body,terrain.radius_m()));
        let independent_split=combined&&bridge.local_split_selected()&&hd_route.as_ref().is_some_and(|r|r.split_optics.is_some());
        let local_recovery_enabled=bridge.local_split_selected()&&self.local_partner_input.as_ref()
            .is_some_and(|(i,dt,_)|i.controls_enabled&&dt.to_bits()==dt_s.to_bits());
        let physical_split_ready=self.local_partner_input.as_ref().is_some_and(|(_,dt,ready)|*ready&&dt.to_bits()==dt_s.to_bits());
        let hold_remote_peer=remote_motion&&self.active_peer.is_some()&&!remote_motion_ready
            ||if independent_split{self.active_peer.is_some()&&!physical_split_ready}else{combined_far&&!local_recovery_enabled};
        if selected_hd_host!=hd_route.is_some(){
            return Err("selected HD Host requires its actual bound peer support scene route".into());
        }
        if let Some(route)=hd_route.as_ref(){
            let (identity,_,_)=bridge.hd_network_scene_selection().ok_or("actual HD Host profile absent")?;
            let movement=self.peer_movement.as_ref().ok_or("actual HD Host movement owner absent")?;
            if self.hd_peer_support.as_ref().is_none_or(|b|b.activation.is_some()||b.spawn!=self.host_spawn
                    ||!b.support.matches_normal_source(identity,terrain,route.layout,movement,route.plan))
                ||scene.is_none()||support.native_doors().is_some(){
                return Err("actual HD Host selected local/source peer support differs".into());
            }
            if !combined&&!remote_motion&&self.active_peer.and_then(|b|movement.snapshot(b).ok())
                .is_some_and(|p|!hd_peer_near(host_direction,p.foot_body,terrain.radius_m())){
                input.simulation_paused=true;
                bridge.invalidate_configured_scene();
            }
        }
        if bridge.station_solo_pending(){return Err("actual station Solo activation still pending, gameplay controls denied".into());}
        if bridge.station_solo_seated(){return Err("actual station Solo seat owns this frame, parked foot controls denied".into());}
        if !dt_s.is_finite() || dt_s < 0. || !Self::valid_motion(input.local.movement) {
            return Err("invalid session control input or host frame time".into());
        }
        let dt = if input.simulation_paused {
            0.
        } else {
            dt_s.min(MAX_FRAME_S)
        };
        if input.simulation_paused {
            input.local.controls_enabled = false;
            input.local.shop_allowed = false;
            input.local.shop = None;
        }
        if self.role==SessionRole::Host&&self.host_fleet_seated {
            // Fail closed on actual occupied seat even if native external
            // movement is frozen while a new peer negotiates the v6 lane.
            input.local.controls_enabled=false;
            input.local.movement=MovementInput::default();
            input.local.heat_held=false;
            input.local.shop_allowed=false;
            input.local.shop=None;
        }
        if self.role!=SessionRole::Guest&&bridge.runtime().movement().swimming() {
            input.local.heat_held=false;
        }
        let local_split=bridge.local_split_selected();
        let local_partner_enabled=if local_split{
            let queued=self.local_partner_input.take().filter(|(_,dt,_)|dt.to_bits()==dt_s.to_bits()).map(|(i,_,_)|i)
                .unwrap_or(RuntimeInput{controls_enabled:false,..Default::default()});
            let ready=!input.simulation_paused&&!hold_remote_peer&&(!independent_split||physical_split_ready)&&bridge.local_partner_controls_ready();
            let enabled=ready&&queued.controls_enabled&&!queued.shop_open;
            let movement=if enabled{queued.movement}else{MovementInput::default()};
            let shop=if ready&&queued.shop_allowed{
                queued.shop.map(|s|match s{
                    crate::global_gameplay_runtime::ShopAction::Purchase(i)=>(crate::transport::EquipmentOrderKind::Purchase,i),
                    crate::global_gameplay_runtime::ShopAction::Select(i)=>(crate::transport::EquipmentOrderKind::Equip,i),
                    crate::global_gameplay_runtime::ShopAction::PurchaseAndSelect(i)=>(crate::transport::EquipmentOrderKind::PurchaseAndEquip,i),
                })
            }else{None};
            bridge.submit_local_partner_input(movement,enabled&&queued.heat_held,shop)?;
            enabled
        }else{self.local_partner_input=None;false};
        // Stop previous held motion immediately on the transition, but
        // allow a subsequently accepted neutral input to furnish the real
        // current camera for an independently modal P2 equipment order.
        // Repeatedly invalidating all neutral input would make the actual
        // canonical shop readiness witness impossible.
        let local_partner_neutralize=local_split&&self.local_partner_was_enabled&&!local_partner_enabled;
        self.local_partner_was_enabled=local_partner_enabled;
        let local_actor=ControlObstacleActor::Local(self.role);
        let mut trusted_guest = None;
        let mut routed_guest = None;
        let mut hd_peer_after=None;
        let mut movement_sent = None;
        let mut backpressure = false;
        let mut warning = None;
        let mut guest_reach = None;
        let mut guest_equipped_for_scene=None;
        if let Some(peer) = self.peer_movement.as_mut() {
            let topology_ready=self.active_peer.is_none_or(|b|bridge.host_industry_topology_control_ready(b));
            if let Some(binding)=self.active_peer.filter(|_|!topology_ready||hold_remote_peer||combined&&input.simulation_paused||local_partner_neutralize){
                // Stop held/queued input before physics. Do not lose the
                // already accepted reliable ingress sequence or actual body.
                peer.suppress_authenticated_input(binding).map_err(|e|format!("peer topology input suppression: {e:?}"))?;
            }
            // Process the previous frame's verified inputs on actual host time.
            // No additional heat tick; bridge will poll/credit exactly once.
            self.host_tick = self.host_tick.checked_add(1).ok_or("host tick exhausted")?;
            let peer_dt=if input.simulation_paused||hold_remote_peer||independent_split&&!topology_ready {0.}else{dt_s};
            let peer_simulation=if let Some(route)=hd_route.as_mut(){
                let identity=self.hd_network_world.ok_or("selected HD Host peer world absent")?;
                let bound=self.hd_peer_support.as_mut().ok_or("actual selected peer structure support absent")?;
                if let Some(remote)=route.remote.as_mut(){
                    // This is the independent actual canonical structure
                    // union, not the Host-local support at a remote body.
                    // Ordinary pending tree source freezes just this peer;
                    // a failed candidate never becomes bare terrain Clear.
                    let binding=remote.prior.map(|r|r.peer.binding);
                    bound.support.simulate_verified_frame(peer,identity,terrain,route.layout,self.host_tick,peer_dt,
                        |b,from,to,h|{
                            if !remote_motion_ready||binding!=Some(b){return Ok(true);}
                            (remote.sweep)(b,from,to,h)
                        }).map(|_|())
                }else if independent_split{
                    bound.support.simulate_verified_split_frame(peer,identity,terrain,route.layout,self.host_tick,peer_dt,support,
                        |binding,from,to,h|(route.sweep)(binding,from,to,h)).map(|_|())
                }else{
                    bound.support.simulate_verified_near_frame(peer,identity,terrain,route.layout,self.host_tick,peer_dt,support,
                        |binding,from,to,h|{
                            // Actual remote structure support is not permission
                            // to move/aim beyond the existing shared near scene.
                            let near=if local_split{hd_local_recover(host_direction,from,to,terrain.radius_m())}
                                else{hd_peer_near(host_direction,from,terrain.radius_m())&&hd_peer_near(host_direction,to,terrain.radius_m())};
                            if !near{return Ok(true);}
                            (route.sweep)(binding,from,to,h)
                        }).map(|_|())
                }
            }else{
                peer.tick_with_sweep(terrain,support,self.host_tick,peer_dt,
                    |binding,from,to,h|obstacle(ControlObstacleActor::AuthenticatedPeer(binding),from,to,h))
                    .map(|_|()).map_err(|e|format!("{e:?}"))
            };
            if let Err(e)=peer_simulation{
                self.fault=Some(format!("host peer simulation: {e}"));
                if let Some(b)=self.hd_peer_support.as_mut(){b.support.clear();}
                return Err("host peer simulation stopped".into());
            }
            if hd_route.is_some()&&!remote_motion{
                hd_peer_after=self.active_peer.and_then(|b|peer.snapshot(b).ok()).map(|p|p.foot_body);
            }
            if !input.simulation_paused&&topology_ready&&!hold_remote_peer&&(!remote_motion||remote_motion_ready) {
                if let Some(camera) = self
                    .active_peer
                    .and_then(|b| peer.camera_for_aim(b))
                    .and_then(|w| peer.validate_camera_witness(w))
                {
                    // Unopted/legacy/V8 peers keep Hauch. A negotiated V9
                    // guest uses the actual binding-owned selected index,
                    // never the Host selected index or guest input claims.
                    let index=self.active_peer.and_then(|b|bridge.host_guest_equipment(b)).map_or(0,|e|usize::from(e.index));
                    let configured=self.active_peer.and_then(|b|bridge.host_guest_configured_equipment(b))
                        .is_some_and(|e|usize::from(e.index)==index&&index>=DIRECT_COUNT);
                    if let Some((pulse, _)) = bridge.economy().and_then(|e|{
                        if configured{e.server_configured_profile(index)}else{e.server_pulse_profile(index)}
                    })
                    {
                        if scene.is_some() {
                            // Only the current validated host simulation can
                            // supply the remote binding, camera and support.
                            if let Some(binding) = self.active_peer {
                                if let Ok(pose) = peer.snapshot(binding) {
                                    if pose.binding == binding && pose.camera == camera {
                                        let body=body_pose_from_peer(&pose);
                                        let stand_body=bridge.runtime().settings().stand_body_m;
                                        let eye_height=if let Some(route)=hd_route.as_mut(){
                                            let union=self.hd_peer_support.as_ref().ok_or("actual peer support missing")?
                                                .support.support_for(peer,binding,pose.direction);
                                            match union{
                                                Err(error)=>{
                                                    self.fault=Some(error);
                                                    return Err("actual peer eye support unavailable".into());
                                                }
                                                Ok(union)=>{
                                                    // Until independent original optical coverage
                                                    // exists, even a verified remote structure
                                                    // body must still agree with the current
                                                    // local near scene support at its actual pose.
                                                    let shared=match (union.support_radius(terrain,pose.direction), support.support_radius(terrain,pose.direction)){
                                                        (Some(a),Some(b))=>(a-b).abs()<=HD_SUPPORT_EPS_M,
                                                        _=>false,
                                                    };
                                                    let body_height=bridge.runtime().settings().body(pose.crouched);
                                                    let same_blocker=(!independent_split&&route.remote.is_none())||
                                                        union.movement_blocked(pose.foot_body,pose.foot_body,body_height,0.)
                                                            ==support.movement_blocked(pose.foot_body,pose.foot_body,body_height,0.);
                                                    let optical_ready=if independent_split{
                                                        route.split_optics.as_mut().is_some_and(|proof|proof(binding,pose,f64::from(pulse.reach_m)))
                                                    }else{
                                                        hd_peer_near(host_direction,pose.foot_body,terrain.radius_m())
                                                            &&route.remote.as_mut().is_none_or(|remote|(remote.near_optics)(binding,pose,f64::from(pulse.reach_m)))
                                                    };
                                                    if !shared||!same_blocker||!optical_ready{
                                                        None
                                                    }else{
                                                        let mut unknown=None;
                                                        let height=standing_scene_eye_height(terrain,union,&body,stand_body,|foot,h|
                                                            match (route.sweep)(binding,foot,foot,h){
                                                                Ok(blocked)=>blocked,
                                                                Err(e)=>{unknown=Some(e);true}
                                                            });
                                                        if let Some(error)=unknown{
                                                            if remote_motion||independent_split{None}else{
                                                                self.fault=Some(format!("actual near eye proof: {error:?}"));
                                                                return Err("actual peer eye scene unavailable".into());
                                                            }
                                                        }else{Some(height)}
                                                    }
                                                }
                                            }
                                        }else{
                                            Some(standing_scene_eye_height(terrain,support,&body,stand_body,
                                                |foot,h|obstacle(ControlObstacleActor::AuthenticatedPeer(binding),foot,foot,h)))
                                        };
                                        if let Some(eye_height_m)=eye_height{
                                            routed_guest=Some(RoutedGuestView{
                                                binding,
                                                view:RoutedHostView{
                                                    view:HostView{camera,scene_blocker_m:None,controls_enabled:true},
                                                    eye_height_m,
                                                },
                                                tool_index:index,
                                            });
                                        }
                                    }
                                }
                            }
                        } else if !configured {
                            // V10 effects require the genuine scene path;
                            // never authorize through the legacy aim fallback.
                            trusted_guest = Some(TrustedGuestView {
                                view: HostView {
                                    camera,
                                    scene_blocker_m: blocker(camera, f64::from(pulse.reach_m)),
                                    controls_enabled: true,
                                },
                                tool_index:index,
                            });
                        }
                    }
                }
            }
        } else if self.role == SessionRole::Guest {
            self.pose_age_s = (self.pose_age_s + dt_s).min(f64::INFINITY);
            let ready = self.guest_phase == SessionPhase::GuestReady
                && bridge.guest_session().is_some()
                && bridge.surface().is_some();
            if ready {
                if let Err(_) = bridge.enable_guest_pose_replication() {
                    warning = Some("confirmed pose lane not currently available".into());
                }
            }
            if !ready {
                input.local.controls_enabled = false;
                self.reset_guest_input();
            }
            let fleet_control_ready=!bridge.fleet_pose_capability()||(bridge.guest_pose_replication_enabled()
                &&self.pose_age_s<=MAX_CONFIRMED_POSE_AGE_S&&bridge.confirmed_guest_body_pose().is_some());
            let topology_ready=bridge.guest_industry_topology_control_ready();
            let optical_near=self.hd_guest_near_host(bridge);
            if !optical_near{input.local.heat_held=false;input.local.shop_allowed=false;self.heat_elapsed=0.;}
            let enabled = ready && input.local.controls_enabled && !input.local.shop_open && fleet_control_ready&&topology_ready;
            if bridge.fleet_pose_capability()&&!enabled||!topology_ready{input.local.controls_enabled=false;input.local.heat_held=false;}
            if !topology_ready{input.local.shop_allowed=false;self.last_enabled=false;self.heat_elapsed=0.;}
            let m = input.local.movement;
            self.input_elapsed = (self.input_elapsed + dt).min(INPUT_INTERVAL_S);
            let v9=bridge.guest_equipment_v9_status().0;
            if v9{
                let selected=self.guest_equipped_tool(bridge).map(|(eq,_,offer)|(eq,offer));
                if let Some((eq,offer))=selected{
                    guest_equipped_for_scene=Some(eq);
                    if self.guest_equipped_identity!=Some(eq){self.guest_equipped_identity=Some(eq);self.heat_elapsed=0.;}
                    self.guest_tool_reach_m=f64::from(offer.reach_m);self.guest_tool_period_s=offer.step_s;
                }else{self.guest_equipped_identity=None;self.heat_elapsed=0.;}
                // Same presentation/input cadence, at most one request per
                // render tick. Preserve a small fractional remainder for fast
                // direct tools; Host alone decides real authoritative cadence.
                self.heat_elapsed=(self.heat_elapsed+dt).min(self.guest_tool_period_s+dt);
                if input.local.shop.is_some()&&(!ready||!topology_ready||scene.is_none()||guest_equipped_for_scene.is_none()
                    ||bridge.guest_equipment_pending().is_some()||bridge.confirmed_object_read().is_none()){
                    input.local.shop_allowed=false;
                }
            }else{self.heat_elapsed = (self.heat_elapsed + dt).min(self.guest_tool_period_s);}
            if enabled {
                self.pending_look.0 = (self.pending_look.0 + m.yaw_rad)
                    .clamp(-std::f64::consts::PI, std::f64::consts::PI);
                self.pending_look.1 = (self.pending_look.1 + m.pitch_rad)
                    .clamp(-std::f64::consts::PI, std::f64::consts::PI);
            } else {
                self.pending_look = (0., 0.);
            }
            // Do not even send neutral movement while mandatory topology
            // has not been granted; no early accepted movement sequence.
            if ready && topology_ready && (!bridge.fleet_pose_capability()||bridge.guest_pose_replication_enabled())
                && (self.input_elapsed + EPS >= INPUT_INTERVAL_S || self.last_enabled != enabled)
            {
                let mut wire = if enabled {
                    m
                } else {
                    MovementInput {
                        crouch: bridge.runtime().movement().crouched(),
                        ..Default::default()
                    }
                };
                (wire.yaw_rad, wire.pitch_rad) = self.pending_look;
                match bridge.send_guest_movement(wire) {
                    Ok(seq) => {
                        movement_sent = Some(seq);
                        self.pending_look = (0., 0.);
                        self.input_elapsed = 0.;
                        self.last_enabled = enabled;
                    }
                    Err(e) => {
                        backpressure = e.contains("backpressure");
                        warning = Some(if backpressure {
                            "movement backpressure".into()
                        } else {
                            "movement not currently accepted".into()
                        });
                    }
                }
            }
            let(action_opted,action_ready,_)=bridge.guest_action_v8_status();
            if enabled&&optical_near
                && (!action_opted||action_ready&&scene.is_some())
                && (!v9||guest_equipped_for_scene.is_some()&&bridge.guest_equipment_pending().is_none()&&scene.is_some())
                && self.pose_age_s <= MAX_CONFIRMED_POSE_AGE_S
                && bridge.confirmed_guest_body_pose().is_some()
                && (scene.is_none() || bridge.confirmed_object_read().is_some())
                && input.local.heat_held
                && self.heat_elapsed + EPS >= self.guest_tool_period_s
            {
                guest_reach = Some(self.guest_tool_reach_m);
                self.heat_elapsed=if v9{(self.heat_elapsed-self.guest_tool_period_s).max(0.).min(self.guest_tool_period_s)}else{0.};
            }
        }
        let input = SessionFrameInput {
            local: input.local,
            trusted_guest,
            guest_intent_display_reach_m: guest_reach,
        };
        let mut solo_scene = None;
        let mut tick = if let Some((world, scene, frame)) = scene {
            match self.role {
                SessionRole::Solo => {
                    let routed = if jetpack_route {
                        bridge.tick_solo_scene_with_sweep_jetpack(world,scene,frame,terrain,support,input,dt,
                            |from,to,h|obstacle(local_actor,from,to,h),jetpack)?
                    }else{
                        bridge.tick_solo_scene_with_sweep(world,scene,frame,terrain,support,input,dt,
                            |from,to,h|obstacle(local_actor,from,to,h))?
                    };
                    solo_scene = Some(ControlsSceneFeedback {
                        target: routed.target,
                        object_outcomes: routed.object_outcomes,
                        consumed_pulses: routed.consumed_pulses,
                        no_change_pulses: routed.no_change_pulses,
                        completed_configured_pulses: routed.completed_configured_pulses,
                    });
                    routed.session
                }
                SessionRole::Host => if combined{
                    bridge.tick_host_scene_with_sweep_combined_motion(world,scene,frame,terrain,support,input,dt,
                        |from,to,h|(local_split&&!independent_split&&hd_peer_after.is_some_and(|peer|!hd_local_recover(peer,from,to,terrain.radius_m())))
                            ||obstacle(local_actor,from,to,h),routed_guest,driver_direction,jetpack)?
                }else{bridge.tick_host_scene_with_sweep(
                    world, scene, frame, terrain, support, input, dt,
                    |from,to,h|hd_peer_after.is_some_and(|peer|!hd_peer_near(peer,to,terrain.radius_m()))
                        ||obstacle(local_actor,from,to,h),routed_guest,
                )?},
                SessionRole::Guest => bridge.tick_guest_scene_equipped(
                    world,scene,frame,terrain,support,input,dt,|from,to,h|obstacle(local_actor,from,to,h),
                    guest_equipped_for_scene.and_then(|e|self.guest_catalog.get(usize::from(e.index))).unwrap_or(&self.guest_display_tool),
                    guest_equipped_for_scene,
                )?,
            }
        } else {
            bridge.tick_with_sweep(terrain,support,input,dt,|from,to,h|obstacle(local_actor,from,to,h),&mut blocker)?
        };
        match &mut tick.authority {
            SessionFrameAuthority::Host { network, .. } => {
                let peer = self
                    .peer_movement
                    .as_mut()
                    .ok_or("missing host movement authority")?;
                let dispatch=if let Some(route)=hd_route.as_mut(){
                    let identity=self.hd_network_world.ok_or("actual selected HD Host world absent")?;
                    let bound=self.hd_peer_support.as_mut().ok_or("actual selected peer support absent")?;
                    let post_host=driver_direction.unwrap_or_else(||bridge.runtime().movement().direction());
                    let result=network.dispatch_movement_lifecycle_admitted(peer,&mut self.active_peer,|movement,event|match event{
                        PeerLifecycleEvent::Connect(b)=>{
                            let mut proof=|binding,foot:DVec3,h|{
                                // Network and historical near-only routes stay
                                // tethered for spawn. Explicit local split
                                // must instead supply its actually streamed
                                // retained/fallback observer source.
                                if !independent_split&&(!hd_peer_near(host_direction,foot,terrain.radius_m())
                                    ||!hd_peer_near(post_host,foot,terrain.radius_m())){return Ok(true);}
                                let local=foot.try_normalize().and_then(|d|support.walkable_ground(terrain,d));
                                if local.is_none_or(|p|p.distance(foot)>HD_SUPPORT_EPS_M)
                                    ||support.movement_blocked(foot,foot,h,0.){return Ok(true);}
                                (route.spawn)(binding,foot,h)
                            };
                            let admission=if independent_split{
                                bound.support.connect_authenticated_split(movement,identity,terrain,route.layout,b,bound.spawn,support,&mut proof)
                            }else{bound.support.connect_authenticated(movement,identity,terrain,route.layout,b,bound.spawn,&mut proof)};
                            admission.and_then(|admission|match admission{
                                PeerConnectAdmission::Admitted=>Ok(PeerLifecycleAdmission::Accepted),
                                PeerConnectAdmission::Denied if remote_motion||combined=>Ok(PeerLifecycleAdmission::SpawnDenied),
                                PeerConnectAdmission::Denied=>Err("actual authenticated peer spawn denied".into()),
                            })
                        },
                        PeerLifecycleEvent::Disconnect(b)=>bound.support.disconnect_authenticated(movement,identity,terrain,route.layout,b)
                            .map(|_|PeerLifecycleAdmission::Accepted),
                    });
                    result.and_then(|denied|{
                        if let Some(binding)=denied{
                            if !(remote_motion||combined)||self.active_peer.is_some()||network.authenticated_binding()!=Some(binding){
                                return Err("actual denied HD spawn binding/frontier differs".into());
                            }
                            bridge.reject_hd_unadmitted_spawn(binding)?;
                            network.note_closed_unadmitted_spawn(binding)?;
                            warning=Some(if independent_split{"Local partner spawn/checkpoint requires confirmed actual support; admission refused without relocation. Press join to retry."}else{"Guest spawn requires actual current near original support; connection refused; Host remains active."}.into());
                        }
                        // A send may retire the actual socket after poll's
                        // events but before the final authenticated read. Use
                        // the original exact physical disconnect route; do not
                        // fabricate a body or blindly clear an active binding.
                        if network.authenticated_binding().is_none(){
                            if let Some(old)=self.active_peer{
                                bound.support.disconnect_authenticated(peer,identity,terrain,route.layout,old)?;
                                self.active_peer=None;
                            }
                        }
                        if self.active_peer!=network.authenticated_binding(){
                            Err("actual peer support binding differs from authenticated socket frontier".into())
                        }else{Ok(())}
                    })
                }else{
                    network.dispatch_movement(peer,&mut self.active_peer,terrain,support,self.host_spawn,
                        |binding,foot,h|obstacle(ControlObstacleActor::AuthenticatedPeer(binding),foot,foot,h))
                };
                if let Err(e)=dispatch{
                    self.fault=Some(e); // fail closed: no further authority tick or checkpoint.
                    if let Some(b)=self.hd_peer_support.as_mut(){b.support.clear();}
                } else {
                    if let Some(binding)=self.active_peer.filter(|b|!bridge.host_industry_topology_control_ready(*b)){
                        if let Err(e)=peer.suppress_authenticated_input(binding){
                            self.fault=Some(format!("peer topology input suppression after poll: {e:?}"));
                        }
                    }
                    if let Some(snapshot) = self.active_peer.and_then(|b| peer.snapshot(b).ok()){
                    // v6 is published only after the actual external Fleet
                    // owner work, not this earlier parked-foot sample.
                    if !bridge.fleet_pose_capability(){
                        let host_pose=body_pose_from_movement(bridge.runtime().movement(),bridge.runtime().settings());
                        if bridge.publish_host_pose(self.host_tick,host_pose,snapshot).is_err(){
                            warning=Some("host pose publication rejected".into());
                        }
                    }
                    }
                }
                // Pose remains first; time uses its own bounded optional slot.
                if self.fault.is_none()&&!bridge.fleet_pose_capability() {
                    bridge.publish_confirmed_world_time_status(tick.movement.simulated_dt_s == 0.0);
                }
            }
            SessionFrameAuthority::Guest { network, .. } => {
                if !bridge.guest_industry_topology_control_ready()||bridge.hd_network_quarantined(){
                    // A same-frame revoke may follow the earlier local
                    // input sample. Clear pending intent but retain actual
                    // pose reception for loading the original scene.
                    self.pending_look=(0.,0.);self.last_enabled=false;self.heat_elapsed=0.;
                }
                self.observe_guest_events(&network.events);
            }
            _ => {}
        }
        let hud = self.hud(bridge)?;
        Ok(ControlsTick {
            session: tick,
            hud,
            sent_movement: movement_sent,
            movement_backpressure: backpressure,
            movement_warning: warning,
            solo_scene,
        })
    }
}

#[cfg(test)]
mod local_split_near_scope_regression{
    use super::*;
    #[test]
    fn bounded_local_scope_allows_real_inward_recovery_not_outward_motion(){
        let radius=2000.;
        let q=|m:f64|DVec3::new((m/radius).sin(),(m/radius).cos(),0.);
        assert!(hd_local_recover(q(0.),q(9.),q(9.5),radius));
        assert!(!hd_local_recover(q(0.),q(9.),q(10.5),radius));
        assert!(hd_local_recover(q(0.),q(10.5),q(10.4),radius));
        assert!(!hd_local_recover(q(0.),q(10.5),q(10.6),radius));
        assert!(!hd_local_recover(q(0.),q(10.5),q(10.5),radius));
    }
}
