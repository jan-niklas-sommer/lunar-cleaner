//! E249 single spherical session owner for the eventual unified gameplay
//! entry point. Mutually exclusive Solo / Host / Guest authorities, one player
//! controller, one shared checkpoint. No component registration, second game
//! mode, renderer, fake transport pose, fleet migration, or bonus payments.
/// E339 startup-overflow diagnostic only (opt in with FOREST_START_TRACE=1).
/// First occurrence per marker; no session paths, tokens, state or behavior changes.
#[inline(never)]
pub(crate) fn start_trace(id:u32,phase:&'static str)->bool {
    use std::{io::Write,sync::{OnceLock,atomic::{AtomicU64,Ordering}}};
    static ENABLED:OnceLock<bool>=OnceLock::new();
    static SEEN:AtomicU64=AtomicU64::new(0);
    if !*ENABLED.get_or_init(||std::env::var_os("FOREST_START_TRACE").as_deref()==Some(std::ffi::OsStr::new("1"))) {return false;}
    let Some(bit)=1_u64.checked_shl(id)else{return false;};
    if SEEN.fetch_or(bit,Ordering::Relaxed)&bit!=0{return false;}
    let mut out=std::io::stderr().lock();
    let _=writeln!(out,"E339_START_TRACE {id:02} {phase}");
    let _=out.flush();
    true
}

// The common bridge is also path-imported by standalone CPU examples, so
// don't depend on the native binary's private frame probe. This observes
// only an explicit bounded trace run, with no code compiled in for normal
// or Shipping builds. The actual existing frame owner stops the capture.
#[cfg(all(feature="perf-chrome-trace",not(feature="shipping")))]
fn solo_authority_trace_enabled()->bool {
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ENABLED.get_or_init(||matches!(std::env::var("FOREST_PERF_TRACE_MARKERS").as_deref(),Ok("1")|Ok("true"))
        &&std::env::var_os("FOREST_PERF_FRAMES").is_some()
        &&std::env::var("FOREST_PERF_BOUNDED_SECONDS").ok().and_then(|s|s.parse::<u64>().ok()).is_some_and(|s|(8..=12).contains(&s)))
}
macro_rules! solo_authority_trace {
    ($label:literal)=>{
        #[cfg(all(feature="perf-chrome-trace",not(feature="shipping")))]
        let _solo_authority_trace=solo_authority_trace_enabled().then(||bevy::log::info_span!(target:"forest_planet_global_play",$label).entered());
    };
}

// Share the actual dispatcher source even in historical standalone examples
// which do not import a top-level global_object_heat module. No state owned
// by this module; the only authority lives in SessionAuthority below.
#[path = "global_object_heat.rs"]
mod object_heat_dispatch;
// Explicit path keeps the existing standalone CPU example module lists valid.
#[path = "global_configured_heat.rs"]
mod configured_heat;
use configured_heat::{ConfiguredHeatOwner, ConfiguredHeatQueue, DueConfiguredHeat};
// One existing story codec, nested here so path-imported historical examples
// do not need a new top-level dependency or a second story authority.
#[path = "global_story_wire.rs"]
mod session_story_wire;
use session_story_wire::{GuestStoryInbox,StoryWireContext,encode_host_story,encode_compact_host_story,
    PreparedPagedStory,PagedStorySender,PagedStoryReceiver,PagedStoryCompleted};
use crate::{
    global_checkpoint::{
        self, AuthorityExpectation, CheckpointContext, CheckpointExpectation, GlobalCheckpoint,
        LoadedAuthority, LoadedGlobalCheckpoint, LoadedCompactAuthority, LoadedCompactGlobalCheckpoint, CompactCheckpointRead,
    },
    global_coop_adapter::{
        GlobalCoopGuest, GlobalCoopHost, GlobalCoopWorld, GlobalRoutedHeat, GuestFrameResult,
        ExtendedProfileIdentity, ExternalWalletDebit,
        ConfiguredVisualAction,ConfiguredVisualBatch,ConfiguredVisualEvent,ConfiguredVisualStage,
        HostConfiguredCompletion, HostFrameInput, HostFrameResult, HostRouteQuery, HostView, RoutedGuestView,
        RoutedHeatContact, RoutedHostFrameInput, RoutedHostView, TrustedGuestView,
        object_delta_to_wire, object_mark_from_wire, object_snapshot_from_wire,
    },
    global_gameplay_runtime::{
        GlobalGameplayRuntime, RuntimeHeatAim, RuntimeInput, RuntimeResolvedTarget, RuntimeRoutedPulse,
        RuntimeTick, ShopAction, ShopOutcome,
    },
    global_movement::{CameraPose, MovementInput, MovementSettings, MovementStep,jetpack::JetpackStep},
    global_object_frost::{
        ConfirmedObjectFrostRead, GlobalObjectMarks, GroundWitness, ObjectContactOutcome,
        ObjectFrostContact, ObjectMarkEntry, ObjectMarkResult, ObjectMarkSnapshot,
        resolve_object_contact,
    },
    global_save_adapter::{GlobalSaveProfile, restart_global_runtime},
    global_story_adapter::{GlobalStoryAdapter,GlobalStoryView},
    global_world_time::{ConfirmedWorldFrame, GlobalWorldTime, WorldTimeSnapshot},
    layout::ForestLayout,
    preview_aim::AimRay,
    preview_coop::{AcceptedConfiguredActivation, AcceptedConfiguredPulse, AcceptedObjectPulse, GuestEvent, HostAction, HostEvent, JoinTicket, TransportScope},
    preview_economy::{ForestEconomy, ForestHeatEffect, ForestTool,ResearchHeatFactors},
    preview_scene_contact::SceneContactQuery,
    preview_story::{StoryHud, StoryReceiptOutcome, StorySettings},
    preview_streaming_mesh::LocalFrame,
    preview_world_support::{NormalHomebasePlan,WorldSupport},
    replica::{FrostHost,WorldIdentity},
    terrain::ForestTerrain,
    thaw::{BeforeTiles,CompactFrostLimits,FrostSurface,ThawDelta},
    transport::{BodyPose,FleetPoseFrame,FleetRigPose,HostPresence,ObjectHostPacket,SessionBinding,ActionHint,DirectNoContact,
        GuestEquipment,EquipmentSnapshot,EquipmentOrderKind,EquipmentOrder,DIRECT_COUNT,EQUIPMENT_IDS,
        EquipmentWireMode,ConfiguredLaunchId,ConfiguredLifecycle,ConfiguredLifecyclePhase,ConfiguredClock,
        RemoteHostToolEquipment,RemoteHostToolStamp,RemoteHostToolEvent,RemoteHostConfiguredLaunch},
};
use bevy::{
    math::DVec3,
    prelude::{Resource, World},
};
pub use object_heat_dispatch::HeatTarget as SessionHeatTarget;
// Same existing validated guest replica source, available to standalone
// session examples without requiring a second top-level module declaration.
#[path = "global_object_replica.rs"]
mod session_object_replica;
use object_heat_dispatch::{
    BodyHeatAim, PulseOutcome, dispatch_consumed_pulse, dispatch_due_configured_heat, resolve_heat_target, resolve_heat_target_with_radius, object_reach_for_contact, ray_for,
    GroundThawWorker,GroundThawStamp,GroundThawCompletion,PreparedConfiguredHeat,prepare_due_configured_heat,dispatch_prepared_non_ground,commit_prepared_ground,
};
use session_object_replica::{GuestObjectReplica,ObjectMarkEdit,ObjectReplicaDelta,PreparedPagedObjects,PagedObjectSender,PagedObjectReceiver,PagedObjectCompleted,
    encode_paged_object_delta,paged_object_delta_source};
use global_paged_replica::{PagedDigest,PagedFrame,PagedKind,PagedLane,PagedTransfer};
use std::{
    collections::{BTreeMap,BTreeSet,VecDeque},
    net::SocketAddrV4,
    path::{Path, PathBuf},
    sync::Arc,time::{Instant,Duration},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionRole {
    Solo,
    Host,
    Guest,
}
fn hd_action_near(a:DVec3,b:DVec3,radius_m:f64)->bool{
    if !radius_m.is_finite()||radius_m<=0.{return false;}
    let (Some(a),Some(b))=(a.try_normalize(),b.try_normalize())else{return false;};
    let d=a.cross(b).length().atan2(a.dot(b))*radius_m;
    d.is_finite()&&d<=10.
}
#[cfg(test)]
mod hd_action_near_tests{
    use super::*;
    #[test]
    fn actual_near_arc_is_strict_without_origin_or_invalid_radius(){
        let radius=2000.;
        let on_arc=|metres:f64|DVec3::new((metres/radius).cos(),(metres/radius).sin(),0.)*radius;
        let host=on_arc(0.);
        assert!(hd_action_near(host,on_arc(9.999),radius));
        assert!(!hd_action_near(host,on_arc(10.001),radius));
        assert!(!hd_action_near(host,DVec3::ZERO,radius));
        assert!(!hd_action_near(host,on_arc(0.),f64::NAN));
        assert!(!hd_action_near(host,on_arc(0.),0.));
    }
}

/// The gameplay entry already determines this stable home spawn and actual
/// movement settings. Existing FORESTV1 checkpoint has no arbitrary pose; a
/// cold restart validates this caller-owned deterministic spawn.
#[derive(Clone, Copy, Debug)]
pub struct SessionSpawn {
    pub direction: DVec3,
    pub heading: DVec3,
    pub pitch: f64,
    pub movement_settings: MovementSettings,
}
/// Native setup context (read-only existing terrain/layout/support resources).
/// Never allocate alternate terrain or mask from render state.
pub struct SessionStart<'a> {
    pub profile: &'a GlobalSaveProfile,
    pub terrain: &'a ForestTerrain,
    pub layout: &'a ForestLayout,
    pub support: &'a WorldSupport,
    pub spawn: SessionSpawn,
    pub story_settings: &'a StorySettings,
    pub asset_root: &'a Path,
    pub sandbox: bool,
}
impl SessionStart<'_> {
    fn context(&self) -> CheckpointContext<'_> {
        CheckpointContext {
            profile: self.profile,
            layout: self.layout,
            story_settings: self.story_settings,
            asset_root: self.asset_root,
            sandbox: self.sandbox,
        }
    }
    fn runtime(&self) -> Result<GlobalGameplayRuntime, String> {
        restart_global_runtime(
            self.profile,
            self.terrain,
            self.layout,
            self.support,
            self.spawn.direction,
            self.spawn.heading,
            self.spawn.pitch,
            self.spawn.movement_settings,
        )
    }
    fn empty_authority(&self) -> Result<(FrostSurface, ForestEconomy, GlobalStoryAdapter), String> {
        self.empty_authority_inner(false,false)
    }
    fn empty_extended_authority(&self,configured_heat:bool)->Result<(FrostSurface,ForestEconomy,GlobalStoryAdapter),String>{
        if self.sandbox{return Err("extended authority requires normal economy".into());}
        self.empty_authority_inner(true,configured_heat)
    }
    fn empty_authority_inner(&self,extended:bool,configured_heat:bool)->Result<(FrostSurface,ForestEconomy,GlobalStoryAdapter),String>{
        // These are the historical non-compact entry points. A new selected
        // size must enter the matching compact authority, never this lane.
        let frost = self.profile.new_frost(false)?;
        let economy = if extended {ForestEconomy::load_for_extended(self.asset_root,configured_heat)?}
            else {ForestEconomy::load(self.asset_root,self.sandbox)?};
        let story = GlobalStoryAdapter::new(self.layout, &frost, self.story_settings)
            .map_err(|e| e.to_string())?;
        Ok((frost, economy, story))
    }
}

/// Exactly one mutable authority owns the real mask and wallet. In the Host
/// variant both live *inside* the existing transport adapter. Guest contains
/// only its read-only replica; never install a fabricated zero balance/HUD.
#[allow(clippy::large_enum_variant)]
enum SessionAuthority {
    Solo {
        frost: FrostSurface,
        economy: ForestEconomy,
        story: GlobalStoryAdapter,
        marks: GlobalObjectMarks,
    },
    Host {
        host: GlobalCoopHost,
        story: GlobalStoryAdapter,
        marks: GlobalObjectMarks,
    },
    Guest {
        guest: GlobalCoopGuest,
    },
}

/// The real immutable checkpoint capture role. Compact Host is borrowed
/// directly; no historical leaf snapshot (even an empty stand-in) can
/// describe this authority or its paid correction/peer frontier.
pub(crate) enum ExtendedReplicaCapture<'a>{
    Solo,
    LegacyHost(&'a crate::replica::ReplicaSnapshot),
    CompactHost(&'a FrostHost),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SessionFrameInput {
    pub local: RuntimeInput,
    /// Supplied only by host-authorized simulated remote movement/equipment
    /// and actual scene query; never derived from an untrusted guest packet.
    pub trusted_guest: Option<TrustedGuestView>,
    /// Trigger one guest intent from the caller's existing configured display
    /// cadence (not every frame). The server retains true aim, tool and timing.
    pub guest_intent_display_reach_m: Option<f64>,
}

#[derive(Debug)]
pub enum SessionFrameAuthority {
    Solo(RuntimeTick),
    Host {
        network: HostFrameResult,
        shop: Option<Result<ShopOutcome, String>>,
        guest_purchase_committed:bool,
    },
    Guest {
        network: GuestFrameResult,
        heat_request: Option<Result<Option<u64>, String>>,
        shop_denied: bool,
        /// Real async V9 request ingress only; result arrives as a bound Host event.
        equipment_order:Option<Result<u64,String>>,
    },
}
/// Actual local Host direct optical scene read from its one trusted heat
/// resolver. No command, new contact query, grant, receipt or V13 dry event.
/// `object_revision` is the actual post-commit revision for this exact direct
/// object, or the observed revision when no object pulse was accepted.
#[derive(Clone,Copy,Debug)]
pub(crate) struct HostLocalDirectScene{
    pub binding:SessionBinding,pub tool_index:usize,pub camera:CameraPose,pub target:SessionHeatTarget,
    pub object_revision:Option<u64>,
}
#[derive(Debug)]
pub struct SessionTick {
    pub movement: MovementStep,
    pub camera: CameraPose,
    pub grounded_distance_m: f64,
    pub authority: SessionFrameAuthority,
    /// Only actual observer outcomes, for UI presentation, not payouts.
    pub story_outcomes: Vec<StoryReceiptOutcome>,
    /// A post-receipt observer/ledger failure cannot undo paid authoritative
    /// thaw. Return the actual resulting frame, stop all future gameplay/save.
    pub authority_fault: Option<String>,
    /// New successful actual time step or committed zero-dt authority action.
    pub confirmed_world_frame: Option<ConfirmedWorldFrame>,
    /// Real accepted configured fictional game effect events for E263 only.
    /// Never reuse as scene proof, aim grant, damage, payout or owner clock.
    pub configured_visual:ConfiguredVisualBatch,
    pub(crate) host_local_direct:Option<HostLocalDirectScene>,
    // Actual source IDs assigned by the synchronous Solo Story observer.
    solo_receipt_sequences:Vec<u64>,
    // At most 64 exact prior changed tiles across the actual Host frame.
    host_wetness:Vec<(u64,BeforeTiles)>,
}
/// Exact accepted direct tool receipt attribution; the delta is borrowed from
/// the existing tick, not copied. Host before is a conservative bounded visual
/// subset only (never use it as full Story/area partition proof).
pub(crate) struct ConfirmedDirectReceipt<'a>{
    pub sequence:u64,pub player:u8,pub tool_index:Option<usize>,pub delta:&'a ThawDelta,
    pub paid_after_m2:f64,pub credited_euros:f64,pub before:Option<&'a BeforeTiles>,
}
impl SessionTick {
    pub(crate) fn confirmed_direct_receipts(&self)->Result<Vec<ConfirmedDirectReceipt<'_>>,String>{
        if self.authority_fault.is_some(){return Err("cannot attribute incomplete authority frame".into());}
        let mut rows=Vec::new();
        match &self.authority {
            SessionFrameAuthority::Solo(runtime)=>{
                if runtime.heat.receipts.len()!=self.solo_receipt_sequences.len(){return Err("missing actual Solo source receipt attribution".into());}
                for (&sequence,receipt) in self.solo_receipt_sequences.iter().zip(&runtime.heat.receipts){
                    rows.push(ConfirmedDirectReceipt{sequence,player:0,tool_index:Some(receipt.tool_index),delta:&receipt.delta,
                        paid_after_m2:receipt.paid_after_m2,credited_euros:receipt.credited_euros,before:Some(&receipt.before)});
                }
            },
            SessionFrameAuthority::Host{network,..}=>{
                for action in network.accepted_actions(){
                    let delta=action.delta.as_deref().ok_or("accepted action missing actual delta")?;
                    let player=match action.initiating_peer {
                        crate::preview_coop::HOST_PEER=>0,crate::preview_coop::GUEST_PEER=>1,
                        _=>return Err("foreign accepted direct initiating actor".into()),
                    };
                    rows.push(ConfirmedDirectReceipt{sequence:delta.sequence,player,tool_index:action.tool_index,delta:&delta.frost,
                        paid_after_m2:action.paid_after_m2,credited_euros:action.credited_euros,
                        before:self.host_wetness.iter().find(|(seq,_)|*seq==delta.sequence).map(|(_,before)|before)});
                }
            },
            SessionFrameAuthority::Guest{..}=>{},
        }
        if rows.iter().any(|r|r.sequence==0||!r.paid_after_m2.is_finite()||r.paid_after_m2<0.
            ||!r.credited_euros.is_finite()||r.credited_euros<0.||(r.delta.newly_thawed_m2==0.&&r.credited_euros!=0.))
            ||rows.windows(2).any(|p|p[0].sequence.checked_add(1)!=Some(p[1].sequence))
        {return Err("invalid actual direct receipt attribution frontier".into());}
        Ok(rows)
    }
}

/// Only locally consumed, non-wire fleet/automation offers implement this
/// seam in the native owner modules. No network request or raw tuple is an
/// implementation. Automation intent is consumed by its own dispatch_once.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum ExternalGroundCause { LocalFleet, Automation{tick:u64,robot:u32,job:u32} }
pub(crate) trait ConsumedLocalGroundOffer {
    fn into_ground_terms(self)->(ExternalGroundCause,DVec3,f64,f64);
}
pub(crate) struct ExternalGroundRead<'a> {
    pub sequence:u64,pub cause:ExternalGroundCause,pub after:&'a FrostSurface,
    pub delta:&'a ThawDelta,pub before:&'a BeforeTiles,pub paid_after_m2:f64,pub credited_euros:f64,
}
enum ExternalGroundDelta { Solo(ThawDelta), Host(Arc<crate::replica::ReplicaDelta>) }
pub(crate) struct ExternalGroundReceipt {
    pub sequence:u64,pub cause:ExternalGroundCause,pub credited_euros:f64,pub authority_fault:Option<String>,
    delta:ExternalGroundDelta,
}
impl ExternalGroundReceipt {
    pub(crate) fn delta(&self)->&ThawDelta {match &self.delta {ExternalGroundDelta::Solo(d)=>d,ExternalGroundDelta::Host(d)=>&d.frost}}
    pub(crate) fn credited_m2(&self)->f64 {self.delta().newly_thawed_m2}
    /// Host retains the canonical replay Arc; only copy this bounded changed
    /// delta when the existing automation result contract requires ownership.
    pub(crate) fn into_delta(self)->ThawDelta {match self.delta {ExternalGroundDelta::Solo(d)=>d,ExternalGroundDelta::Host(d)=>Arc::try_unwrap(d).map_or_else(|a|a.frost.clone(),|d|d.frost)}}
}

/// Same authoritative solo session tick plus exact visible object-pulse
/// outcomes. Presentation may inspect changed marks; those are never paid
/// ground receipts and never enter the story's area/source frontier.
#[derive(Debug)]
pub struct SessionSceneTick {
    pub session: SessionTick,
    pub target: Option<SessionHeatTarget>,
    pub object_outcomes: Vec<ObjectMarkResult>,
    pub consumed_pulses: usize,
    pub no_change_pulses: usize,
    pub deferred_pulses: usize,
    pub completed_configured_pulses: usize,
}

/// Floor-only standing witness for current host-authored peer poses. The
/// body support and collision checks match the local runtime's rule; failure
/// leaves the strict nominal reach (never extra reach for object contacts).
pub(crate) fn standing_scene_eye_height(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    pose: &BodyPose,
    stand_body_m: f64,
    mut obstacle: impl FnMut(DVec3, f64) -> bool,
) -> f64 {
    if !pose.grounded || pose.crouched {
        return 0.;
    }
    let foot = DVec3::from_array(pose.foot_body);
    let eye = DVec3::from_array(pose.camera_origin);
    let Some(actual) = foot.try_normalize().and_then(|d| support.walkable_ground(terrain, d)) else {
        return 0.;
    };
    if !foot.is_finite() || !eye.is_finite() || actual.distance(foot) > 1e-5
        || !stand_body_m.is_finite() || stand_body_m <= 0. || obstacle(foot, stand_body_m)
    {
        return 0.;
    }
    let height = eye.distance(foot);
    if height.is_finite() && height > 0. && height <= 3. { height } else { 0. }
}

/// The guest can send only the radial direction of an actual eligible visible
/// surface. For a deformed shell this is the live point, never its rest site.
fn guest_scene_hint(target: SessionHeatTarget) -> Option<DVec3> {
    match target {
        SessionHeatTarget::Ground(g) => Some(g.direction),
        SessionHeatTarget::Object(o) => o.live_body_point.try_normalize(),
        _ => None,
    }
}

/// Cache only the exact last successfully enqueued object snapshot and
/// authenticated binding. Never mutate marks or store a second paid authority.
// Host transport has already accepted the sole canonical pulse. The
// session owns the one writable mark set; scene resolution is from actual
// trusted cameras and canonical frost, never a guest direction or object ID.
#[derive(Clone,Copy)]
enum GuestConfiguredTerminal {
    Ground{source:u64,session:u64,command:u64,changed:bool},
    Object{source:u64,revision:u64,changed:bool},
}
#[derive(Clone,Copy)]
struct GuestConfiguredVisual { binding:SessionBinding,launch:ConfiguredLaunchId,terminal:Option<GuestConfiguredTerminal> }
#[derive(Clone,Copy)]
struct HostConfiguredVisual { binding:SessionBinding,equipment:RemoteHostToolEquipment,launch:RemoteHostConfiguredLaunch,terminal:Option<GuestConfiguredTerminal> }
fn configured_observation_phase(event:ConfiguredVisualEvent,terminal:Option<GuestConfiguredTerminal>)->Option<ConfiguredLifecyclePhase>{
    Some(match event{
        ConfiguredVisualEvent::ActivationOnly{..}=>ConfiguredLifecyclePhase::ActivationOnly,
        ConfiguredVisualEvent::Path{action,stage:ConfiguredVisualStage::Started,..}=>ConfiguredLifecyclePhase::Started{
            origin_body:action.origin_body.to_array(),end_body:action.end_body.to_array(),due_owner_s:action.due_owner_s},
        ConfiguredVisualEvent::Path{stage:ConfiguredVisualStage::Ground{point_body,normal_body,changed},..}=>{
            let GuestConfiguredTerminal::Ground{source,session,command,changed:actual}=terminal? else{return None;};
            if changed!=actual{return None;}
            ConfiguredLifecyclePhase::Ground{source_sequence:source,receipt_session:session,receipt_command:command,
                point_body:point_body.to_array(),normal_body:normal_body.map(|n|n.to_array()),changed}
        }
        ConfiguredVisualEvent::Path{stage:ConfiguredVisualStage::Object{point_body,normal_body,changed},..}=>{
            let GuestConfiguredTerminal::Object{source,revision,changed:actual}=terminal? else{return None;};
            if changed!=actual{return None;}
            ConfiguredLifecyclePhase::Object{source_sequence:source,object_revision:revision,point_body:point_body.to_array(),
                normal_body:normal_body.map(|n|n.to_array()),changed}
        }
        ConfiguredVisualEvent::Path{stage:ConfiguredVisualStage::NoContact,..}=>ConfiguredLifecyclePhase::NoContact,
        ConfiguredVisualEvent::Path{stage:ConfiguredVisualStage::Cancelled,..}=>ConfiguredLifecyclePhase::Cancelled,
    })
}
#[derive(Default)]
struct HostConfiguredEffects {
    queue:ConfiguredHeatQueue,
    initialized:bool,
    serial:u64,
    mount_generation:u64,
    mounts:BTreeMap<u64,(SessionBinding,usize,u64,Option<GuestEquipment>)>,
    tokens:BTreeMap<u64,AcceptedConfiguredPulse>,
    ready:VecDeque<DueConfiguredHeat>,
    // Presentation provenance only, using the very same queue serial. No
    // additional effect/timer, payment or pending command owner exists here.
    guest_visuals:BTreeMap<u64,GuestConfiguredVisual>,
    host_visuals:BTreeMap<u64,HostConfiguredVisual>,
}
impl HostConfiguredEffects {
    const EPOCH:u64=1; // fresh/reloaded bridge never keeps old launch tokens
    fn cancel_actor(&mut self,actor:u64){
        self.queue.cancel_actor(actor);
        let cancelled:Vec<_>=self.ready.iter().filter(|e|e.owner().actor==actor).map(DueConfiguredHeat::visual).collect();
        self.ready.retain(|e|e.owner().actor!=actor);
        if let Some(now)=self.queue.current_owner_s(){for action in cancelled{self.queue.note_visual(action,ConfiguredVisualStage::Cancelled,now);}}
        self.tokens.retain(|_,t|t.binding().peer!=actor);
        self.mounts.remove(&actor);
    }
    fn cancel_all(&mut self){
        let actors:Vec<_>=self.mounts.keys().copied().collect();
        for actor in actors {self.cancel_actor(actor);}
    }
    fn owner(&mut self,q:HostRouteQuery,now:f64,guest:Option<GuestEquipment>)->Result<ConfiguredHeatOwner,String>{
        if !self.initialized {
            self.queue.begin_epoch(Self::EPOCH,now).map_err(|e|format!("{e:?}"))?;
            self.initialized=true;
        }
        let actor=q.binding.peer;
        if !self.mounts.get(&actor).is_some_and(|&(b,i,_,e)|b==q.binding && i==q.tool_index&&e==guest){
            self.cancel_actor(actor);
            self.mount_generation=self.mount_generation.checked_add(1)
                .ok_or("configured host mount generation exhausted")?;
            self.mounts.insert(actor,(q.binding,q.tool_index,self.mount_generation,guest));
        }
        Ok(ConfiguredHeatOwner{actor,mount_generation:self.mounts[&actor].2})
    }
    fn synchronize(&mut self,input:RoutedHostFrameInput,economy:&ForestEconomy,guest:Option<(SessionBinding,GuestEquipment)>){
        let stale:Vec<_>=self.mounts.iter().filter_map(|(&actor,&(binding,index,_,equipped))|{
            let valid=if actor==crate::preview_coop::HOST_PEER {
                input.host.is_some() && economy.selected_index()==index
            } else {
                input.guest.is_some_and(|g|g.binding==binding && g.tool_index==index && g.view.view.controls_enabled)
                    &&equipped.is_none_or(|e|guest==Some((binding,e)))
            };
            (!valid).then_some(actor)
        }).collect();
        for actor in stale {self.cancel_actor(actor);}
    }
    fn cancel_changed_guest(&mut self,host:&GlobalCoopHost){
        if self.mounts.get(&crate::preview_coop::GUEST_PEER).is_some_and(|&(binding,_,_,equipped)|
            equipped.is_some_and(|e|host.guest_configured_equipment(binding)!=Some(e))){self.cancel_actor(crate::preview_coop::GUEST_PEER);}
    }
    fn note_guest(&mut self,binding:SessionBinding,equipped:Option<GuestEquipment>,command:u64,source:u64,owner:ConfiguredHeatOwner,serial:u64){
        let Some(equipped)=equipped.filter(|_|owner.actor==crate::preview_coop::GUEST_PEER)else{return;};
        if self.guest_visuals.len()>=ConfiguredHeatQueue::visual_capacity(){self.guest_visuals.pop_first();}
        self.guest_visuals.insert(serial,GuestConfiguredVisual{binding,launch:ConfiguredLaunchId{equipped,command_sequence:command,
            source_sequence:source,serial,mount_generation:owner.mount_generation},terminal:None});
    }
    fn note_host(&mut self,binding:SessionBinding,equipment:Option<RemoteHostToolEquipment>,tool:usize,command:u64,source:u64,owner:ConfiguredHeatOwner,serial:u64){
        let Some(equipment)=equipment.filter(|e|owner.actor==crate::preview_coop::HOST_PEER&&binding.peer==owner.actor&&usize::from(e.index)==tool)else{return;};
        if self.host_visuals.len()>=ConfiguredHeatQueue::visual_capacity(){self.host_visuals.pop_first();}
        self.host_visuals.insert(serial,HostConfiguredVisual{binding,equipment,launch:RemoteHostConfiguredLaunch{command_sequence:command,
            source_sequence:source,serial,mount_generation:owner.mount_generation},terminal:None});
    }
    fn host_lifecycles(&mut self,events:&[ConfiguredVisualEvent],world:Option<WorldIdentity>)->Vec<RemoteHostToolEvent>{
        let mut out=Vec::new();
        for &event in events{
            if event.actor()!=crate::preview_coop::HOST_PEER{continue;}
            let(serial,generation,tool,now)=match event{
                ConfiguredVisualEvent::Path{action,observed_owner_s,..}=>(action.serial,action.mount_generation,action.tool_index,observed_owner_s),
                ConfiguredVisualEvent::ActivationOnly{serial,mount_generation,tool_index,observed_owner_s,..}=>(serial,mount_generation,tool_index,observed_owner_s),
            };
            let Some(meta)=self.host_visuals.get(&serial).copied().filter(|m|Some(m.binding.world)==world&&m.binding.peer==crate::preview_coop::HOST_PEER
                &&m.launch.mount_generation==generation&&usize::from(m.equipment.index)==tool)else{continue;};
            let Some(phase)=configured_observation_phase(event,meta.terminal)else{continue;};
            if !matches!(phase,ConfiguredLifecyclePhase::Started{..}){self.host_visuals.remove(&serial);}
            out.push(RemoteHostToolEvent::Configured{equipment:meta.equipment,launch:meta.launch,owner_now_s:now,phase});
        }
        let tokens=&self.tokens;self.host_visuals.retain(|serial,_|tokens.contains_key(serial));out
    }
    fn guest_lifecycles(&mut self,events:&[ConfiguredVisualEvent])->Vec<(SessionBinding,ConfiguredLifecycle)>{
        let mut out=Vec::new();
        for &event in events{
            if event.actor()!=crate::preview_coop::GUEST_PEER{continue;}
            let(serial,generation,tool,now)=match event{
                ConfiguredVisualEvent::Path{action,observed_owner_s,..}=>(action.serial,action.mount_generation,action.tool_index,observed_owner_s),
                ConfiguredVisualEvent::ActivationOnly{serial,mount_generation,tool_index,observed_owner_s,..}=>(serial,mount_generation,tool_index,observed_owner_s),
            };
            let Some(meta)=self.guest_visuals.get(&serial).copied().filter(|m|m.launch.mount_generation==generation&&usize::from(m.launch.equipped.index)==tool)else{continue;};
            let Some(phase)=configured_observation_phase(event,meta.terminal)else{continue;};
            if !matches!(phase,ConfiguredLifecyclePhase::Started{..}){self.guest_visuals.remove(&serial);}
            let v=ConfiguredLifecycle{launch:meta.launch,owner_now_s:now,phase};
            if v.validate().is_ok(){out.push((meta.binding,v));}
        }
        // If a visual reset or congestion discarded terminal events, do not
        // retain abandoned read-only records after their real token is gone.
        let tokens=&self.tokens;
        self.guest_visuals.retain(|serial,_|tokens.contains_key(serial));
        out
    }
}
struct SessionHostRouter<'a, 'w, 's> {
    world: &'a World,
    scene: &'a SceneContactQuery<'w, 's>,
    frame: LocalFrame,
    terrain: &'a ForestTerrain,
    thickness: f64,
    marks: &'a mut GlobalObjectMarks,
    configured:&'a mut HostConfiguredEffects,
    guest_configured:Option<(SessionBinding,GuestEquipment)>,
    host_observed_equipment:Option<RemoteHostToolEquipment>,
    configured_source:Option<u64>,
    host_local_direct:Option<HostLocalDirectScene>,
}
impl GlobalRoutedHeat for SessionHostRouter<'_, '_, '_> {
    fn resolve(
        &mut self,
        q: HostRouteQuery,
        frost: &FrostSurface,
        tool: &ForestTool,
    ) -> Result<Option<RoutedHeatContact>, String> {
        let local_direct=q.binding.peer==crate::preview_coop::HOST_PEER&&matches!(&tool.effect,ForestHeatEffect::Direct);
        if local_direct{self.host_local_direct=None;}
        let aim = BodyHeatAim {
            frame: self.frame,
            origin: q.view.view.camera.origin_body,
            forward: q.view.view.camera.forward,
            eye_height_m: q.view.eye_height_m,
        };
        let pulse=q.effective_pulse.ok_or("missing actual routed Host heat terms")?;
        let target=resolve_heat_target_with_radius(self.world,self.scene,self.terrain,
            frost,tool,aim,self.thickness,pulse.radius_m)
        .map_err(|e| format!("{e:?}"))?;
        if local_direct{
            self.host_local_direct=Some(HostLocalDirectScene{binding:q.binding,tool_index:q.tool_index,camera:q.view.view.camera,
                target,object_revision:matches!(target,SessionHeatTarget::Object(_)).then(||self.marks.revision())});
        }
        Ok(match target {
            SessionHeatTarget::Ground(g) => Some(RoutedHeatContact::Ground(g)),
            SessionHeatTarget::Object(h) => Some(RoutedHeatContact::Object(h)),
            SessionHeatTarget::ExposedGround(_)|SessionHeatTarget::Blocked{..}|SessionHeatTarget::Miss
                if (q.binding.peer==crate::preview_coop::HOST_PEER||self.guest_configured.is_some_and(|(b,e)|b==q.binding&&usize::from(e.index)==q.tool_index))
                    &&matches!(&tool.effect,ForestHeatEffect::Configured(_))=>
                    Some(RoutedHeatContact::ConfiguredNoContact),
            SessionHeatTarget::ExposedGround(_) if q.binding.peer==crate::preview_coop::GUEST_PEER&&q.tool_index<DIRECT_COUNT&&tool.id==EQUIPMENT_IDS[q.tool_index]&&matches!(&tool.effect,ForestHeatEffect::Direct)=>
                Some(RoutedHeatContact::GuestDirectNoContact(DirectNoContact::ExposedGround)),
            SessionHeatTarget::Blocked{..} if q.binding.peer==crate::preview_coop::GUEST_PEER&&q.tool_index<DIRECT_COUNT&&tool.id==EQUIPMENT_IDS[q.tool_index]&&matches!(&tool.effect,ForestHeatEffect::Direct)=>
                Some(RoutedHeatContact::GuestDirectNoContact(DirectNoContact::Blocked)),
            SessionHeatTarget::Miss if q.binding.peer==crate::preview_coop::GUEST_PEER&&q.tool_index<DIRECT_COUNT&&tool.id==EQUIPMENT_IDS[q.tool_index]&&matches!(&tool.effect,ForestHeatEffect::Direct)=>
                Some(RoutedHeatContact::GuestDirectNoContact(DirectNoContact::Miss)),
            _ => None,
        })
    }
    fn current_object_revision(&self)->Option<u64>{Some(self.marks.revision())}
    fn commit_object(
        &mut self,
        q: HostRouteQuery,
        accepted: AcceptedObjectPulse,
        contact: ObjectFrostContact,
        frost: &FrostSurface,
    ) -> Result<bool, String> {
        if q.binding != accepted.binding() || q.tool_index != accepted.aim().tool_index {
            return Err("foreign accepted object witness".into());
        }
        let pulse = accepted.pulse();
        let camera = q.view.view.camera;
        if q.effective_pulse!=Some(pulse){return Err("accepted object profile changed".into())}
        let base=f64::from(pulse.reach_m);
        let reach=object_reach_for_contact(q.close_gesture_id.unwrap_or(""),q.view.eye_height_m,
            camera.origin_body,camera.forward,contact.live_body_point,base).ok_or("invalid accepted object reach")?;
        let ray=ray_for(BodyHeatAim{frame:self.frame,origin:camera.origin_body,
            forward:camera.forward,eye_height_m:q.view.eye_height_m},reach).map_err(|e|format!("{e:?}"))?;
        let ground = crate::global_heat::first_ground_contact_checked(
            self.terrain,
            frost,
            self.thickness,
            camera.origin_body,
            camera.forward,
            reach,
            None,
        )?
        .map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
            distance_m: g.distance_m,
            body_point: g.point,
        });
        let current = resolve_object_contact(self.world, self.scene, self.frame, ray, ground)
            .map_err(|e| format!("{e:?}"))?;
        if !matches!(current,ObjectContactOutcome::Object(h) if h.site==contact.site && h.live_body_point.distance(contact.live_body_point)<=1e-6)
        {
            return Err("accepted object no longer matches live first contact".into());
        }
        let result = self
            .marks
            .confirm_reachable(
                self.world,
                self.scene,
                self.frame,
                ray,
                ground,
                pulse.radius_m,
                pulse.budget_m2,
            )
            .map_err(|e| format!("{e:?}"))?;
        if !matches!(result.outcome,ObjectContactOutcome::Object(h) if h.site==contact.site) {
            return Err("confirmed object changed unexpectedly".into());
        }
        // Observe the actual completed local direct object revision only
        // for its exact recorded query/site. Other actor or due work cannot
        // lend its mark to this visual source.
        if let Some(read)=self.host_local_direct.as_mut().filter(|r|r.binding==q.binding&&r.tool_index==q.tool_index
            &&r.camera==q.view.view.camera&&matches!(r.target,SessionHeatTarget::Object(o) if o.site==contact.site
                &&o.live_body_point.distance(contact.live_body_point)<=1e-6)){
            read.object_revision=Some(self.marks.revision());
        }
        Ok(result.changed)
    }
    fn commit_configured_activation(&mut self,q:HostRouteQuery,accepted:AcceptedConfiguredActivation,
        economy:&ForestEconomy,now:f64)->Result<(),String>{
        let guest=accepted.guest_equipment();
        if q.binding!=accepted.binding()||(q.binding.peer!=crate::preview_coop::HOST_PEER
            &&!guest.is_some_and(|e|self.guest_configured==Some((q.binding,e))&&usize::from(e.index)==q.tool_index))
            ||q.tool_index!=accepted.tool_index()||accepted.sequence()==0{return Err("foreign configured activation".into());}
        let owner=self.configured.owner(q,now,guest)?;
        self.configured.serial=self.configured.serial.checked_add(1).ok_or("configured host action sequence exhausted")?;
        let serial=self.configured.serial;
        self.configured.queue.note_activation_only(HostConfiguredEffects::EPOCH,now,owner,serial,
            q.tool_index,economy,accepted.pulse()).map_err(|e|format!("{e:?}"))?;
        self.configured.note_guest(q.binding,guest,accepted.sequence(),accepted.source_sequence(),owner,serial);
        self.configured.note_host(q.binding,self.host_observed_equipment,q.tool_index,accepted.sequence(),accepted.source_sequence(),owner,serial);
        Ok(())
    }
    fn commit_configured(
        &mut self,q:HostRouteQuery,accepted:AcceptedConfiguredPulse,
        contact:RoutedHeatContact,_frost:&FrostSurface,economy:&ForestEconomy,now:f64,
    )->Result<(),String>{
        let guest=accepted.guest_equipment();
        if q.binding!=accepted.binding() || q.tool_index!=accepted.aim().tool_index
            ||guest.is_some_and(|e|self.guest_configured!=Some((q.binding,e))||usize::from(e.index)!=q.tool_index) {
            return Err("foreign accepted configured action".into());
        }
        let owner=self.configured.owner(q,now,guest)?;
        self.configured.serial=self.configured.serial.checked_add(1)
            .ok_or("configured host action sequence exhausted")?;
        let serial=self.configured.serial;
        let (distance,visual_end)=match contact {
            RoutedHeatContact::Ground(g)=>(g.distance_m,g.point),
            RoutedHeatContact::Object(o)=>(f64::from(o.distance_m),o.live_body_point),
            RoutedHeatContact::ConfiguredNoContact|RoutedHeatContact::GuestDirectNoContact(_)=>return Err("no-contact activation cannot be queued".into()),
        };
        let aim=RuntimeHeatAim{camera:q.view.view.camera,standing_eye_m:None,snow_depth_m:self.thickness};
        self.configured.queue.enqueue_accepted(HostConfiguredEffects::EPOCH,now,
            owner,serial,q.tool_index,economy,accepted.pulse(),aim,distance,visual_end)
            .map_err(|e|format!("{e:?}"))?;
        self.configured.note_guest(q.binding,guest,accepted.sequence(),accepted.source_sequence(),owner,serial);
        self.configured.note_host(q.binding,self.host_observed_equipment,q.tool_index,accepted.sequence(),accepted.source_sequence(),owner,serial);
        self.configured.tokens.insert(serial,accepted);
        Ok(())
    }
    fn next_configured_due(
        &mut self,input:RoutedHostFrameInput,frost:&FrostSurface,economy:&ForestEconomy,now:f64,
    )->Result<Option<HostConfiguredCompletion>,String>{
        if !self.configured.initialized {return Ok(None);}
        self.configured.synchronize(input,economy,self.guest_configured);
        self.configured.ready.extend(self.configured.queue.take_due(HostConfiguredEffects::EPOCH,now)
            .map_err(|e|format!("{e:?}"))?);
        let Some(event)=self.configured.ready.pop_front() else { return Ok(None); };
        let accepted=self.configured.tokens.remove(&event.serial())
            .ok_or("due configured effect missing accepted action token")?;
        let visual=event.visual();
        let Some(&(binding,index,mount_generation,equipped))=self.configured.mounts.get(&event.owner().actor)
            else {self.configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);return Ok(Some(HostConfiguredCompletion::NoGround));};
        let owner=ConfiguredHeatOwner{actor:event.owner().actor,mount_generation};
        if binding!=accepted.binding()||equipped!=accepted.guest_equipment() || !event.matches_current(
            HostConfiguredEffects::EPOCH,owner,index,economy,
        ){self.configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);return Ok(Some(HostConfiguredCompletion::NoGround));}
        let a=event.aim();
        let body=BodyHeatAim{frame:self.frame,origin:a.camera.origin_body,forward:a.camera.forward,eye_height_m:0.};
        let tool=&economy.tools()[index];
        let target=resolve_heat_target_with_radius(self.world,self.scene,self.terrain,frost,tool,body,self.thickness,event.pulse().radius_m)
            .map_err(|e|format!("{e:?}"))?;
        match target {
            SessionHeatTarget::Ground(contact) if event.allows_current_surface(contact.distance_m) =>
                Ok(Some(HostConfiguredCompletion::Ground{accepted,contact,visual})),
            SessionHeatTarget::Object(contact) if event.allows_current_surface(f64::from(contact.distance_m))=>{
                // Object frost is visual-only. Re-resolve the exact current
                // actual visible triangles through the single marks owner.
                let pulse=event.pulse();
                let ray=AimRay::new(
                    self.frame.body_to_local(body.origin).as_vec3(),
                    self.frame.vector_to_local(body.forward).as_vec3(),
                    pulse.reach_m,
                ).ok_or("invalid due configured frost ray")?;
                let ground=crate::global_heat::first_ground_contact_checked(
                    self.terrain,frost,self.thickness,body.origin,body.forward,f64::from(pulse.reach_m),None,
                )?.map_or(GroundWitness::Miss,|g|GroundWitness::Hit{distance_m:g.distance_m,body_point:g.point});
                let result=self.marks.confirm_reachable(
                    self.world,self.scene,self.frame,ray,ground,pulse.radius_m,pulse.budget_m2,
                ).map_err(|e|format!("{e:?}"))?;
                let ObjectContactOutcome::Object(hit)=result.outcome else {return Err("due configured object no longer matched actual surface".into());};
                if hit.site!=contact.site{return Err("due configured object no longer matched actual surface".into());}
                if let (Some(source),Some(meta))=(self.configured_source,self.configured.guest_visuals.get_mut(&visual.serial)){
                    meta.terminal=Some(GuestConfiguredTerminal::Object{source,revision:self.marks.revision(),changed:result.changed});
                }
                if let (Some(source),Some(meta))=(self.configured_source,self.configured.host_visuals.get_mut(&visual.serial)){
                    meta.terminal=Some(GuestConfiguredTerminal::Object{source,revision:self.marks.revision(),changed:result.changed});
                }
                self.configured.queue.note_visual(visual,ConfiguredVisualStage::Object{point_body:hit.live_body_point,normal_body:hit.body_normal.try_normalize(),changed:result.changed},now);
                Ok(Some(HostConfiguredCompletion::NoGround))
            }
            _=>{self.configured.queue.note_visual(visual,ConfiguredVisualStage::NoContact,now);Ok(Some(HostConfiguredCompletion::NoGround))},
        }
    }
    fn current_configured_source(&mut self,source:u64){self.configured_source=Some(source);}
    fn configured_ground_receipt(&mut self,visual:ConfiguredVisualAction,contact:crate::global_heat::GroundContact,action:&HostAction,now:f64){
        if let (Some(d),Some(meta))=(action.delta.as_deref(),self.configured.guest_visuals.get_mut(&visual.serial)){
            if d.accepted.peer==crate::preview_coop::HOST_PEER&&action.initiating_peer==crate::preview_coop::GUEST_PEER{
                meta.terminal=Some(GuestConfiguredTerminal::Ground{source:d.sequence,session:d.accepted.session,command:d.accepted.sequence,
                    changed:!d.frost.changed_tiles.is_empty()});
            }
        }
        if let (Some(d),Some(meta))=(action.delta.as_deref(),self.configured.host_visuals.get_mut(&visual.serial)){
            if d.accepted.peer==crate::preview_coop::HOST_PEER&&action.initiating_peer==crate::preview_coop::HOST_PEER
                &&d.accepted.session==meta.binding.session{
                meta.terminal=Some(GuestConfiguredTerminal::Ground{source:d.sequence,session:d.accepted.session,command:d.accepted.sequence,
                    changed:!d.frost.changed_tiles.is_empty()});
            }
        }
        self.configured_ground_committed(visual,contact,action.credited_m2>0.,now)
    }
    fn configured_ground_committed(&mut self,visual:ConfiguredVisualAction,contact:crate::global_heat::GroundContact,changed:bool,now:f64){
        self.configured.queue.note_visual(visual,ConfiguredVisualStage::Ground{point_body:contact.point,normal_body:self.terrain.sample(contact.direction).and_then(|s|s.normal.try_normalize()),changed},now);
    }
}

#[derive(Default)]
struct HostObjectPublication {
    binding: Option<SessionBinding>,
    sent: Option<ObjectMarkSnapshot>,
}
impl HostObjectPublication {
    fn publish(
        &mut self,
        host: &mut GlobalCoopHost,
        marks: &GlobalObjectMarks,
        frame: &HostFrameResult,
    ) -> Result<(), String> {
        for event in &frame.network_events {
            match event {
                HostEvent::Connected(binding) => {
                    self.binding = Some(*binding);
                    self.sent = None;
                }
                HostEvent::Disconnected(_) => {
                    self.binding = None;
                    self.sent = None;
                }
                _ => {}
            }
        }
        self.publish_current(host,marks)
    }
    fn publish_current(&mut self,host:&mut GlobalCoopHost,marks:&GlobalObjectMarks)->Result<(),String>{
        // Selected paged state never materializes the historic full snapshot.
        if marks.is_paged(){self.sent=None;return Ok(());}
        if !host.object_replication_requested() {
            self.sent = None;
            return Ok(());
        }
        let binding = self
            .binding
            .ok_or("object publication has no authenticated host binding")?;
        let frontier = host.object_sent_frontier();
        match (&self.sent, frontier) {
            (None, None) => {
                let snapshot = marks.snapshot();
                if host.publish_object_snapshot(binding, &snapshot)? {
                    self.sent = Some(snapshot);
                }
                return Ok(());
            }
            (Some(old), Some((_, revision))) if old.revision == revision => {}
            _ => return Err(
                "host object publication frontier diverged from last enqueued canonical snapshot"
                    .into(),
            ),
        }
        let previous = self.sent.as_ref().unwrap();
        if previous.revision == marks.revision() {
            return Ok(());
        }
        let snapshot = marks.snapshot();
        let delta = ObjectReplicaDelta::between(previous, &snapshot)
            .map_err(|e| {
                format!("object successor requires fresh session, not a truncated delta: {e:?}")
            })?
            .ok_or("changed object revision without canonical edits")?;
        let wire = object_delta_to_wire(
            delta.base_revision,
            delta.revision,
            delta.edits.into_iter().map(|edit| {
                (
                    edit.index,
                    ObjectMarkEntry {
                        id: edit.id,
                        point_m: edit.point_m,
                        radius_m: edit.radius_m,
                    },
                )
            }),
        )?;
        if host.publish_object_delta(binding, wire)? {
            self.sent = Some(snapshot);
        }
        Ok(())
    }
}
struct GuestObjectState {
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    replica: Option<GuestObjectReplica>,
    paged:bool,
}
impl GuestObjectState {
    fn bind(&mut self, binding: SessionBinding) -> Result<(), String> {
        if let Some(replica) = &mut self.replica {
            if replica.binding() != binding {
                replica
                    .begin_session(binding)
                    .map_err(|e| format!("object replica session: {e:?}"))?;
            }
        } else {
            self.replica = Some(
                (if self.paged{GuestObjectReplica::new_paged(binding,self.terrain.clone(),self.layout.clone())}
                    else{GuestObjectReplica::new(binding,self.terrain.clone(),self.layout.clone())})
                    .map_err(|e| format!("object replica binding: {e:?}"))?,
            );
        }
        Ok(())
    }
    fn accept(&mut self, binding: SessionBinding, packet: &ObjectHostPacket) -> Result<(), String> {
        let replica = self
            .replica
            .as_mut()
            .ok_or("object packet before authenticated guest binding")?;
        match packet {
            ObjectHostPacket::Snapshot { sequence, snapshot } => replica.install_snapshot(
                binding,
                *sequence,
                object_snapshot_from_wire(snapshot.clone()),
            ),
            ObjectHostPacket::Delta { sequence, delta } => {
                let edits = delta
                    .edits
                    .iter()
                    .map(|edit| {
                        let row = object_mark_from_wire(edit.mark);
                        ObjectMarkEdit {
                            id: row.id,
                            index: edit.index,
                            point_m: row.point_m,
                            radius_m: row.radius_m,
                        }
                    })
                    .collect();
                replica.apply_delta(
                    binding,
                    *sequence,
                    ObjectReplicaDelta {
                        base_revision: delta.base_revision,
                        revision: delta.revision,
                        edits,
                    },
                )
            }
        }
        .map_err(|e| format!("canonical object replica rejected authenticated packet: {e:?}"))
    }
    fn current(
        &self,
        guest: &GlobalCoopGuest,
        binding: Option<SessionBinding>,
    ) -> Option<&GuestObjectReplica> {
        guest.surface()?;
        let replica = self.replica.as_ref()?;
        let confirmed = replica.read()?;
        if binding!=Some(replica.binding())||if self.paged{
            guest.recovering()||guest.sequence()!=replica.accepted_sequence()
        }else{guest.object_received_frontier()!=Some((replica.accepted_sequence()?,confirmed.revision()))}{
            return None;
        }
        Some(replica)
    }
}

// Selected same-cut auxiliary lanes use one actual authoritative ground cut.
// Host retains only one prepared Story and one pinned object cut. Guest must
// install BOTH complete projections before lower recovery/control release.
struct HostAuxCut{
    transfer:PagedTransfer,object_revision:u64,story:Option<PreparedPagedStory>,objects:Option<PreparedPagedObjects>,
    story_send:Option<PagedStorySender>,objects_send:Option<PagedObjectSender>,story_sent:Option<(u64,PagedDigest,Instant)>,objects_sent:Option<(u64,PagedDigest,Instant)>,released:bool,
}
#[derive(Default)]
struct HostPagedAux{cut:Option<HostAuxCut>,last_objects:Option<(SessionBinding,u64,u64)>}
fn due_aux(bytes:&[u8],last:Option<(u64,PagedDigest,Instant)>)->Result<Option<(u64,PagedDigest,Instant)>,String>{
    let now=Instant::now();let f=PagedFrame::parse(bytes).map_err(|e|e.to_string())?;
    if last.is_some_and(|(i,d,t)|i==f.index&&d==f.digest&&now.saturating_duration_since(t)<Duration::from_secs(1)){return Ok(None);}
    Ok(Some((f.index,f.digest,now)))
}
impl HostPagedAux{
    fn sync(&mut self,host:&mut GlobalCoopHost,story:&GlobalStoryAdapter,marks:&GlobalObjectMarks,ctx:&StoryWireContext)->Result<(),String>{
        let Some(binding)=host.industry_topology_active_binding()else{*self=Self::default();return Ok(());};
        if ctx.binding()!=binding||!marks.is_paged(){return Err("foreign selected paged Host auxiliary owner".into());}
        host.prepare_paged_ground()?;
        if let Some(ground)=host.paged_sender(){
            let t=ground.transfer();
            if self.cut.as_ref().is_none_or(|c|c.transfer!=t){
                // Actual closed Host frame: never recapture later story or a
                // mark snapshot from another source while paging is underway.
                if t.binding!=binding||t.source_sequence!=story.last_source_sequence()||t.source_sequence!=host.sequence(){return Err("paged auxiliary source/cut mismatch".into());}
                let prepared=PreparedPagedStory::capture(ctx,story,ground).map_err(|e|e.to_string())?;
                let objects=PreparedPagedObjects::capture(ground,marks,0).map_err(|e|format!("{e:?}"))?;
                self.cut=Some(HostAuxCut{transfer:t,object_revision:marks.revision(),story:Some(prepared),objects:Some(objects),story_send:None,objects_send:None,story_sent:None,objects_sent:None,released:false});
                self.last_objects=None;
            }
        }
        if let Some(cut)=self.cut.as_mut().filter(|c|!c.released){
            if host.paged_ground_seal().is_some_and(|s|s.transfer()==cut.transfer){
                if cut.story_send.is_none(){let ground=host.paged_sender().ok_or("actual sealed paged Host cut missing")?;
                    cut.story_send=Some(cut.story.take().ok_or("prepared actual story missing")?.start(ground,cut.transfer.transfer_id).map_err(|e|e.to_string())?);
                    cut.objects_send=Some(cut.objects.take().ok_or("prepared actual objects missing")?.start(ground,cut.transfer.transfer_id).map_err(|e|format!("{e:?}"))?);
                }
                while let Some(bytes)=host.take_paged_aux(){let f=PagedFrame::parse(&bytes).map_err(|e|e.to_string())?;
                    if f.kind!=PagedKind::Ack||f.transfer.binding!=binding||f.transfer.transfer_id!=cut.transfer.transfer_id||f.transfer.base_sequence!=cut.transfer.base_sequence||f.transfer.source_sequence!=cut.transfer.source_sequence{return Err("foreign paged auxiliary ACK".into());}
                    match f.transfer.lane{
                        PagedLane::Story=>{cut.story_send.as_mut().ok_or("missing auxiliary story sender")?.acknowledge(&bytes).map_err(|e|e.to_string())?;}
                        PagedLane::Object=>{cut.objects_send.as_mut().ok_or("missing auxiliary object sender")?.acknowledge(&bytes).map_err(|e|format!("{e:?}"))?;}
                        _=>return Err("ground ACK routed into auxiliary owner".into()),
                    }
                }
                let story_send=cut.story_send.as_mut().expect("actual prepared story sender");
                if let Some(bytes)=story_send.frame().map_err(|e|e.to_string())?{if let Some(sent)=due_aux(bytes,cut.story_sent)?{if host.send_paged_aux(bytes)?{cut.story_sent=Some(sent);}}}
                let objects_send=cut.objects_send.as_mut().expect("actual prepared object sender");
                if let Some(bytes)=objects_send.frame().map_err(|e|format!("{e:?}"))?{if let Some(sent)=due_aux(bytes,cut.objects_sent)?{if host.send_paged_aux(bytes)?{cut.objects_sent=Some(sent);}}}
                if story_send.done()&&objects_send.done(){
                    host.release_paged_aux(cut.transfer)?;cut.released=true;
                    self.last_objects=Some((binding,cut.transfer.source_sequence,cut.object_revision));
                }
            }
            return Ok(());
        }
        // Lower ground catch-up comes first through the same authenticated
        // socket; don't advertise an object frontier beyond it in the stream.
        if !host.paged_live(){return Ok(());}
        if let Some((b,base_source,base_revision))=self.last_objects{
            if b!=binding{return Err("stale paged Host object frontier".into());}
            let source=host.sequence();let revision=marks.revision();
            if source!=base_source||revision!=base_revision{
                let bytes=encode_paged_object_delta(binding,base_source,source,base_revision,marks).map_err(|e|format!("{e:?}"))?;
                if let Some(bytes)=bytes{if host.send_paged_object_delta(&bytes)?{self.last_objects=Some((binding,source,revision));}}
                else{host.restart_paged_ground()?;self.cut=None;self.last_objects=None;}
            }
        }Ok(())
    }
}
struct GuestAuxCut{
    transfer:PagedTransfer,story: PagedStoryReceiver,objects:PagedObjectReceiver,
    story_ready:Option<PagedStoryCompleted>,objects_ready:Option<PagedObjectCompleted>,pending_ack:Option<Vec<u8>>,
}
#[derive(Default)]
struct GuestPagedAux{cut:Option<GuestAuxCut>,released:Option<PagedTransfer>,pending_object:Option<Vec<u8>>}
impl GuestPagedAux{
    fn sync(&mut self,guest:&mut GlobalCoopGuest,ctx:&StoryWireContext,layout:&ForestLayout,state:&mut GuestObjectState,inbox:&mut GuestStoryInbox)->Result<(),String>{
        let binding=ctx.binding();state.bind(binding)?;
        if inbox.binding()!=binding{inbox.reset_binding(binding).map_err(|e|e.to_string())?;}
        if let Some(ground)=guest.paged_completed(){let t=ground.seal().transfer();
            if t.binding!=binding{return Err("foreign selected paged Guest ground cut".into());}
            if self.released!=Some(t)&&self.cut.as_ref().is_none_or(|c|c.transfer!=t){
                inbox.invalidate();self.pending_object=None;self.released=None;
                let story=PagedStoryReceiver::new(ctx,ground,t.transfer_id).map_err(|e|e.to_string())?;
                let objects=PagedObjectReceiver::new(ground,t.transfer_id,0,state.terrain.clone(),state.layout.clone()).map_err(|e|format!("{e:?}"))?;
                self.cut=Some(GuestAuxCut{transfer:t,story,objects,story_ready:None,objects_ready:None,pending_ack:None});
            }
        }
        if let Some(cut)=self.cut.as_mut(){
            if let Some(ack)=cut.pending_ack.as_ref(){if guest.send_paged_aux(ack)?{cut.pending_ack=None;}else{return Ok(());}}
            while let Some(bytes)=guest.take_paged_aux(){
                let f=PagedFrame::parse(&bytes).map_err(|e|e.to_string())?;
                if f.transfer.binding!=binding||f.transfer.transfer_id!=cut.transfer.transfer_id||f.transfer.base_sequence!=cut.transfer.base_sequence||f.transfer.source_sequence!=cut.transfer.source_sequence{return Err("foreign paged auxiliary cut".into());}
                let ack=match f.transfer.lane{
                    PagedLane::Story=>{let ground=guest.paged_completed().ok_or("actual detached ground cut expired before story seal")?;
                        let ack=cut.story.accept(ctx,layout,ground,&bytes).map_err(|e|e.to_string())?;
                        if let Some(ready)=cut.story.take_completed(){cut.story_ready=Some(ready);}ack}
                    PagedLane::Object=>{let ack=cut.objects.accept(&bytes).map_err(|e|format!("{e:?}"))?;
                        if let Some(ready)=cut.objects.take_completed(){cut.objects_ready=Some(ready);}ack}
                    _=>return Err("ground frame routed into auxiliary owner".into()),
                };
                if !guest.send_paged_aux(&ack)?{cut.pending_ack=Some(ack);return Ok(());}
            }
            if cut.story_ready.is_some()&&cut.objects_ready.is_some(){
                let source=cut.transfer.source_sequence;
                inbox.install_paged(cut.story_ready.take().unwrap(),source).map_err(|e|e.to_string())?;
                state.replica.as_mut().ok_or("actual selected object replica missing")?.install_paged(cut.objects_ready.take().unwrap(),source).map_err(|e|format!("{e:?}"))?;
                guest.release_paged_aux(cut.transfer)?;self.released=Some(cut.transfer);self.cut=None;
            }else{return Ok(());}
        }
        if self.released.is_some(){
            // Exact intermediate accepted after-cut per delta, not the final
            // after-state of an entire poll mislabeled as earlier source.
            while let Some((delta,before,after))=guest.take_paged_ground_delta(){inbox.advance_paged(binding,delta.sequence,&after,&delta,&before).map_err(|e|e.to_string())?;}
            loop{
                let Some(bytes)=self.pending_object.take().or_else(||guest.take_paged_object_delta())else{break;};
                let source=paged_object_delta_source(binding,&bytes).map_err(|e|format!("{e:?}"))?;
                if guest.sequence().is_none_or(|s|s<source){self.pending_object=Some(bytes);break;}
                state.replica.as_mut().ok_or("selected object replica missing")?.apply_paged_delta(binding,source,&bytes).map_err(|e|format!("{e:?}"))?;
            }
        }Ok(())
    }
}
/// A one-tick, configured-only pure resolution key. The caller owns an
/// immutable scene/frame/terrain and configured queue admits only cosmetics
/// here; real due impacts and all direct mutations are outside this memo.
/// Bitwise equality deliberately rejects even tiny ray changes and -0/+0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SoloConfiguredResolveKey {
    selected:usize,
    radius:u32,
    aim:[u64;8],
}
impl SoloConfiguredResolveKey {
    fn current(selected:usize,radius:f32,aim:RuntimeHeatAim)->Self {
        let origin=aim.camera.origin_body;
        let forward=aim.camera.forward;
        Self{selected,radius:radius.to_bits(),aim:[origin.x.to_bits(),origin.y.to_bits(),origin.z.to_bits(),
            forward.x.to_bits(),forward.y.to_bits(),forward.z.to_bits(),aim.floor_eye_height_m().to_bits(),aim.snow_depth_m.to_bits()]}
    }
}
fn resolve_configured_memo(
    cached:&std::cell::Cell<Option<(SoloConfiguredResolveKey,SessionHeatTarget)>>,
    key:Option<SoloConfiguredResolveKey>,
    query:impl FnOnce()->Result<SessionHeatTarget,String>,
)->Result<SessionHeatTarget,String>{
    if let Some(key)=key {
        if let Some((old,target))=cached.get().filter(|(old,_)|*old==key){
            debug_assert_eq!(old,key);
            solo_authority_trace!("game_authority_solo_resolve_memo_hit");
            return Ok(target);
        }
    }
    // Never preserve a previous result through an unrelated query or error.
    cached.set(None);
    let target=query()?;
    cached.set(key.map(|key|(key,target)));
    Ok(target)
}
/// Development-only pilot. The normal synchronous owner remains the default.
fn async_solo_ground_enabled()->bool {
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    !cfg!(feature="shipping") && *ENABLED.get_or_init(||{
        std::env::var_os("FOREST_SNOW_AUTHORITY_ASYNC")
            .or_else(||std::env::var_os("ALW_ARCHITECTURE_V2"))
            .as_deref()==Some(std::ffi::OsStr::new("1"))
    })
}
const MAX_ASYNC_GROUND_RECOMPUTES:u8=2;
struct SoloGroundInFlight {
    stamp:GroundThawStamp,
    event:DueConfiguredHeat,
    recomputes:u8,
}
fn async_ground_owner_current(stamp:GroundThawStamp,world:Option<WorldIdentity>,owner:ConfiguredHeatOwner,serial:u64)->bool {
    world.map(|id|(id.epoch,id.profile))==Some(stamp.world)&&owner.actor==stamp.actor&&owner.mount_generation==stamp.mount_generation&&serial==stamp.serial
}
fn async_ground_stamp_current(stamp:GroundThawStamp,world:Option<WorldIdentity>,owner:ConfiguredHeatOwner,source:u64,serial:u64)->bool {
    async_ground_owner_current(stamp,world,owner,serial)&&source==stamp.source
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum AsyncGroundDecision {Commit,Recompute(u8),Cancel}
fn async_ground_decide(same_contact:bool,exact_stamp:bool,same_cut:bool,recomputes:u8)->AsyncGroundDecision{
    if !same_contact{return AsyncGroundDecision::Cancel;}
    if exact_stamp&&same_cut{return AsyncGroundDecision::Commit;}
    if recomputes<MAX_ASYNC_GROUND_RECOMPUTES{return AsyncGroundDecision::Recompute(recomputes+1);}
    AsyncGroundDecision::Cancel
}
#[cfg(test)]
mod async_ground_owner_tests {
    use super::*;
    #[test]
    fn same_token_conflicts_recompute_boundedly_but_never_commit_stale_or_changed_contact(){
        use AsyncGroundDecision::*;
        assert_eq!(async_ground_decide(true,true,true,0),Commit);
        assert_eq!(async_ground_decide(true,false,true,0),Recompute(1));
        assert_eq!(async_ground_decide(true,true,false,1),Recompute(2));
        assert_eq!(async_ground_decide(true,false,false,2),Cancel);
        assert_eq!(async_ground_decide(false,true,true,0),Cancel);
        assert_eq!(async_ground_decide(true,true,true,2),Commit);
    }
    #[test]
    fn detached_result_requires_exact_world_epoch_profile_mount_serial_and_source(){
        let world=WorldIdentity{epoch:3,profile:7};
        let owner=ConfiguredHeatOwner{actor:2,mount_generation:4};
        let stamp=GroundThawStamp{world:(world.epoch,world.profile),actor:owner.actor,mount_generation:owner.mount_generation,serial:9,source:11};
        assert!(async_ground_stamp_current(stamp,Some(world),owner,11,9));
        assert!(!async_ground_stamp_current(stamp,None,owner,11,9));
        assert!(!async_ground_stamp_current(stamp,Some(WorldIdentity{epoch:4,..world}),owner,11,9));
        assert!(!async_ground_stamp_current(stamp,Some(WorldIdentity{profile:8,..world}),owner,11,9));
        assert!(!async_ground_stamp_current(stamp,Some(world),ConfiguredHeatOwner{actor:3,..owner},11,9));
        assert!(!async_ground_stamp_current(stamp,Some(world),ConfiguredHeatOwner{mount_generation:5,..owner},11,9));
        assert!(!async_ground_stamp_current(stamp,Some(world),owner,12,9));
        assert!(!async_ground_stamp_current(stamp,Some(world),owner,11,10));
    }
}
fn async_ground_trace(action:&str,stamp:GroundThawStamp,reason:&str){
    eprintln!("E353_ASYNC_AUTHORITY {action} world={:?} actor={} mount={} serial={} source={} reason={reason}",
        stamp.world,stamp.actor,stamp.mount_generation,stamp.serial,stamp.source);
}
/// Transient accepted configured effects, owned by the solo session only.
struct SoloConfiguredEffects {
    queue: ConfiguredHeatQueue,
    selected: Option<usize>,
    mount_generation: u64,
    serial: u64,
    worker:GroundThawWorker,
    in_flight:Option<SoloGroundInFlight>,
}
impl Default for SoloConfiguredEffects {
    fn default() -> Self {
        Self { queue:ConfiguredHeatQueue::default(), selected:None, mount_generation:0, serial:0,worker:GroundThawWorker::default(),in_flight:None }
    }
}
impl SoloConfiguredEffects {
    const EPOCH: u64 = 1; // new bridge/loaded session owns a fresh queue
    const ACTOR: u64 = crate::preview_coop::HOST_PEER;
    fn owner(&mut self, now:f64, selected:usize) -> Result<ConfiguredHeatOwner,String> {
        if self.selected.is_none() {
            self.queue.begin_epoch(Self::EPOCH,now).map_err(|e|format!("{e:?}"))?;
        }
        if self.selected!=Some(selected) {
            self.cancel_all("selection changed");
            self.mount_generation=self.mount_generation.checked_add(1)
                .ok_or("configured heat mount generation exhausted")?;
            self.selected=Some(selected);
        }
        Ok(ConfiguredHeatOwner{actor:Self::ACTOR,mount_generation:self.mount_generation})
    }
    fn pending_count(&self)->usize {self.queue.pending_count()+usize::from(self.in_flight.is_some())}
    // The logical token is consumed/cancelled immediately. The detached job
    // is never joined on this thread; its later result cannot publish.
    fn cancel_flight(&mut self,reason:&str){
        if let Some(pending)=self.in_flight.take(){
            let now=self.queue.current_owner_s().unwrap_or(0.);
            self.queue.note_visual(pending.event.visual(),ConfiguredVisualStage::Cancelled,now);
            async_ground_trace("CANCEL",pending.stamp,reason);
        }
        if self.worker.is_busy(){self.worker.cancel();}
    }
    fn cancel_all(&mut self,reason:&str){
        self.cancel_flight(reason);
        self.queue.cancel_actor(Self::ACTOR);
    }
    fn next_serial(&mut self) -> Result<u64,String> {
        self.serial=self.serial.checked_add(1).ok_or("configured heat action sequence exhausted")?;
        Ok(self.serial)
    }
}

/// Bevy entry installs this ONE Resource and calls tick once in the existing
/// simulation order. Do not separately schedule solo runtime heat, host poll,
/// wallet mutation or story tick. F5 calls save_checkpoint *after* tick.
/// Ephemeral actual selected original HD Sandbox scene. This is only the
/// physical scene lifetime/profile of the real Solo bridge; not an extended
/// paid owner, network identity, save format, second economy or FrostSurface.
struct HdSandboxScene{world:WorldIdentity,homebase:Vec<u8>,tree_profile:u64}
/// Actual selected bridge lifetime and exact confirmed role frontier at
/// the physical native witness boundary. The fields are never constructed
/// from wire/selector data; equality includes the non-reusable owner Arc.
#[derive(Clone,Debug)]
pub(crate) struct HdNetworkActivationFrontier{
    lifetime:Arc<()>,world:WorldIdentity,role:SessionRole,plan:Vec<u8>,bank_tag:u64,
    source:u64,time:WorldTimeSnapshot,object:crate::global_object_frost::ObjectPresentationStamp,
    body:BodyPose,binding:Option<SessionBinding>,pose_sequence:Option<u64>,
}
impl PartialEq for HdNetworkActivationFrontier{
    fn eq(&self,other:&Self)->bool{
        Arc::ptr_eq(&self.lifetime,&other.lifetime)&&self.world==other.world&&self.role==other.role
            &&self.plan==other.plan&&self.bank_tag==other.bank_tag&&self.source==other.source
            &&self.time==other.time&&self.object==other.object&&self.body==other.body
            &&self.binding==other.binding&&self.pose_sequence==other.pose_sequence
    }
}
/// Native-only concrete implementation supplies its private current loaded
/// original source/capsule proof. Shared path-imported bridge consumers do
/// not import native ECS modules; no raw readiness bool, user/wire value or
/// independently constructed core frontier can release this authority.
pub(crate) trait HdNetworkActivationWitness{
    fn hd_activation_frontier(&self)->&HdNetworkActivationFrontier;
    fn hd_verified_guest_spawn(&self)->Option<crate::global_peer_movement::HostSpawn>;
}
/// Separate V17 actual native source read. The concrete owner consumer
/// additionally requires the original Station and combined scene witness;
/// old on-foot V16 alone can never implement this paid-stage proof.
pub(crate) trait HdCombinedActivationWitness:HdNetworkActivationWitness{
    fn hd_combined_station_terms(&self)->&[u8];
    fn hd_combined_paid_wings(&self)->usize;
}
pub(crate) use crate::transport::global_paged_replica;

/// One designated local canonical mutation, not a remote purchase request.
/// Stable existing row identity is revalidated by the actual owner before debit.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum TopologyMutationTarget{Building(u32),Robot(u32),Station(u8),RevealField(u32)}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum MutationProgress{Waiting,Ready}
#[derive(Clone,Copy,Debug)]
struct TopologyMutationLease{target:TopologyMutationTarget,binding:SessionBinding,request:crate::transport::HdCombinedQuiesce,claimed:bool}

#[derive(Resource)]
pub struct GlobalSessionBridge {
    profile: GlobalSaveProfile,
    story_settings: StorySettings,
    asset_root: PathBuf,
    sandbox: bool,
    runtime: GlobalGameplayRuntime,
    authority: SessionAuthority,
    fault: Option<String>,
    host_objects: HostObjectPublication,
    guest_binding: Option<SessionBinding>,
    guest_objects: Option<GuestObjectState>,
    object_wire_error: Option<String>,
    solo_configured: SoloConfiguredEffects,
    host_configured: HostConfiguredEffects,
    world_time: Option<(WorldIdentity, GlobalWorldTime)>,
    extended_authority: Option<WorldIdentity>,
    extended_configured_heat:bool,
    extended_research:bool,
    extended_active_frame: Option<ConfirmedWorldFrame>,
    // Explicit actual normal-station Solo owner only. Never inferred from
    // a generic extended identity or the old standalone/Host Fleet lane.
    station_solo_world:Option<WorldIdentity>,
    station_solo_pending:bool,
    station_solo_seated:bool,
    external_robot_orders: BTreeSet<u32>,
    authority_started: bool,
    // One-use native entrance setup, armed exclusively in fresh constructors.
    fresh_homebase_entrance: Option<DVec3>,
    legacy_checkpoint_resume: bool,
    // Explicit direct-tool Compact authority profile, Solo or V12 network.
    // None is every original historical/extended construction.
    compact_tool_only_profile:Option<u64>,
    hd_sandbox_scene:Option<HdSandboxScene>,
    hd_network_lifetime:Option<Arc<()>>,
    hd_network_released:bool,
    // Native original paid-wing publication already committed; same actual
    // peer structure mirror must catch up before the next owner tick/join.
    hd_combined_station_rebind:Option<usize>,
    guest_world_time_opt_in: bool,
    world_time_wire_error: Option<String>,
    // Optional read-only presentation braid. Identity is the actual typed
    // validated extended profile, not a purported integer from guest data.
    story_wire_identity:Option<ExtendedProfileIdentity>,
    story_context:Option<StoryWireContext>,
    story_inbox:Option<GuestStoryInbox>,
    guest_story_interest:bool,
    story_wire_error:Option<String>,
    guest_story_context_failure:Option<(SessionBinding,String)>,
    // One bounded encoded optional frame (or proof failure) at exact source.
    // Retries of the same frontier never rescan the canonical sparse surface.
    host_story_cache:Option<(SessionBinding,u64,Result<Vec<u8>,String>)>,
    paged_host_aux:HostPagedAux,
    paged_guest_aux:GuestPagedAux,
    // Optional source-only E268 read. The typed IndustryView lives with the
    // native read adjunct, keeping standalone path-imported bridge consumers
    // independent of the industry domain.
    industry_view_enabled:bool,
    industry_view_lease:Arc<()>,
    industry_view_wire_error:Option<String>,
    // Mandatory structural candidate is independent of the V14 panel.
    // The native typed read/root proof remains outside this portable bridge.
    industry_topology_enabled:bool,
    industry_topology_lease:Arc<()>,
    topology_mutation:Option<TopologyMutationLease>,
    // Exact current native V18 geometry read, not a received wire grant.
    guest_hd_dynamic_native:Option<(SessionBinding,Arc<()>,crate::transport::HdCombinedDynamicFrontier)>,
    industry_topology_wire_error:Option<String>,
}
impl GlobalSessionBridge {
    fn new(
        start: &SessionStart<'_>,
        runtime: GlobalGameplayRuntime,
        authority: SessionAuthority,
    ) -> Self {
        Self {
            profile: start.profile.clone(),
            story_settings: start.story_settings.clone(),
            asset_root: start.asset_root.to_path_buf(),
            sandbox: start.sandbox,
            runtime,
            authority,
            fault: None,
            host_objects: HostObjectPublication::default(),
            guest_binding: None,
            guest_objects: None,
            object_wire_error: None,
            solo_configured: SoloConfiguredEffects::default(),
            host_configured: HostConfiguredEffects::default(),
            world_time: None,
            extended_authority: None,
            extended_configured_heat:false,
            extended_research:false,
            extended_active_frame: None,
            station_solo_world:None,
            station_solo_pending:false,
            station_solo_seated:false,
            external_robot_orders: BTreeSet::new(),
            authority_started: false,
            fresh_homebase_entrance: None,
            legacy_checkpoint_resume: false,
            compact_tool_only_profile:None,
            hd_sandbox_scene:None,hd_network_lifetime:None,hd_network_released:false,hd_combined_station_rebind:None,
            guest_world_time_opt_in: false,
            world_time_wire_error: None,
            story_wire_identity:None,story_context:None,story_inbox:None,
            guest_story_interest:false,story_wire_error:None,guest_story_context_failure:None,host_story_cache:None,paged_host_aux:HostPagedAux::default(),paged_guest_aux:GuestPagedAux::default(),
            industry_view_enabled:false,industry_view_lease:Arc::new(()),industry_view_wire_error:None,
            industry_topology_enabled:false,industry_topology_lease:Arc::new(()),topology_mutation:None,guest_hd_dynamic_native:None,industry_topology_wire_error:None,
        }
    }
    pub fn fresh_solo(start: &SessionStart<'_>) -> Result<Self, String> {
        let runtime = start.runtime()?;
        let (frost, economy, story) = start.empty_authority()?;
        Ok(Self::new(
            start,
            runtime,
            SessionAuthority::Solo {
                frost,
                economy,
                story,
                marks: GlobalObjectMarks::default(),
            },
        ))
    }
    /// Native original-bank caller first verifies the actual typed same
    /// plan/seed/root and bank; this constructor independently binds those
    /// immutable bounded terms to the one real fresh Sandbox authority.
    /// No career/legacy checkpoint (including Sandbox) is opened here.
    pub(crate) fn fresh_hd_sandbox(start:&SessionStart<'_>,plan:&NormalHomebasePlan,tree_profile:u64,
        tree_source:&str,other_source:&str)->Result<Self,String>{
        if !start.sandbox||!plan.matches_spawn(start.terrain,start.layout,start.spawn.direction)||tree_profile==0
            ||!([tree_source,other_source].iter().all(|s|s.len()==40&&s.as_bytes().iter().all(u8::is_ascii_hexdigit))){
            return Err("explicit fresh HD Sandbox scene identity differs".into());}
        let homebase=plan.frozen_selection_bytes();
        if homebase.is_empty()||homebase.len()>12*1024{return Err("invalid bounded HD Sandbox Homebase terms".into());}
        let runtime=start.runtime()?;
        let (frost,economy,story)=start.empty_authority()?;
        if !economy.sandbox()||economy.configured_heat_enabled()||economy.selected_index()!=0||!economy.is_owned(0)
            ||(1..economy.tools().len()).any(|i|economy.is_owned(i))||economy.persistence_terms().2!=0.0||economy.area()!=0.0{
            return Err("actual fresh Sandbox tool economy differs".into());}
        let base=global_checkpoint::global_checkpoint_network_profile(start.profile,&economy,start.story_settings)?;
        let digest=b"ForestSurfaceV1/ephemeral-original-hd-sandbox-v1\0".iter().copied()
            .chain(base.to_le_bytes()).chain((homebase.len() as u32).to_le_bytes()).chain(homebase.iter().copied())
            .chain(tree_profile.to_le_bytes()).chain(tree_source.as_bytes().iter().copied()).chain(other_source.as_bytes().iter().copied())
            .fold(0xcbf2_9ce4_8422_2325u64,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==0||digest==base{return Err("invalid ephemeral HD Sandbox fingerprint".into());}
        // Actual unique lifetime identity only, no socket or network owner.
        let world=crate::preview_coop::fresh_world(digest)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{frost,economy,story,marks:GlobalObjectMarks::default()});
        bridge.hd_sandbox_scene=Some(HdSandboxScene{world,homebase,tree_profile});bridge.fresh_homebase_entrance=Some(start.spawn.direction);Ok(bridge)
    }
    pub(crate) fn hd_sandbox_world(&self)->Option<WorldIdentity>{self.hd_sandbox_scene.as_ref().map(|s|s.world)}
    pub(crate) fn hd_sandbox_homebase_selection(&self)->Option<&[u8]>{self.hd_sandbox_scene.as_ref().map(|s|s.homebase.as_slice())}
    pub(crate) fn hd_sandbox_tree_profile_tag(&self)->Option<u64>{self.hd_sandbox_scene.as_ref().map(|s|s.tree_profile)}
    /// Only actual physical scene/stream/HD readers use this. Persistence,
    /// external paid owner, network routes and extended time keep their own
    /// existing type-strict identity. Sandbox can never enter those lanes.
    pub(crate) fn scene_world_identity(&self)->Option<WorldIdentity>{self.extended_authority.or_else(||self.hd_sandbox_world())}

    /// Explicit source candidate: same single Solo authority, direct tools
    /// and existing real story; no second game mode, fake extended owner,
    /// configured event route or imported legacy mask.
    pub fn fresh_compact_solo(start:&SessionStart<'_>)->Result<Self,String>{
        start_trace(22,"fresh_compact_solo entered");
        Self::validate_compact_solo_start(start)?;
        let runtime=start.runtime()?;
        start_trace(23,"compact runtime constructed");
        let frost=start.profile.new_frost(true)?;
        start_trace(24,"compact frost constructed");
        let mut economy=ForestEconomy::load_with_start_trace(start.asset_root,false,start_trace)?;
        start_trace(51,"compact economy load returned; before enabling paid area");
        economy.enable_compact_paid_area()?;
        start_trace(52,"compact economy paid area enabled");
        start_trace(25,"compact economy constructed");
        let profile=global_checkpoint::compact_checkpoint_profile(
            global_checkpoint::global_checkpoint_network_profile(start.profile,&economy,start.story_settings)?)?;
        start_trace(26,"compact profile validated; preparing story");
        let story=GlobalStoryAdapter::new(start.layout,&frost,start.story_settings).map_err(|e|e.to_string())?;
        start_trace(27,"compact story constructed; preparing bridge");
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{
            frost,economy,story,marks:GlobalObjectMarks::default()
        });
        bridge.compact_tool_only_profile=Some(profile);
        start_trace(28,"fresh compact bridge constructed; returning");
        Ok(bridge)
    }
    /// Exact separately selected compact slot. Consumes the actual typed
    /// restored Solo owner and object marks, never a legacy snapshot or a
    /// second FrostSurface or a restarted paid-area correction.
    pub fn resume_compact_solo(start:&SessionStart<'_>,path:&Path,minimum_source_sequence:u64)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        let runtime=start.runtime()?;
        let loaded=global_checkpoint::load_compact_checkpoint(path,&start.context(),false,
            CheckpointExpectation{authority:AuthorityExpectation::Solo,minimum_source_sequence},
            Self::COMPACT_SOLO_LIMITS,global_checkpoint::MAX_COMPACT_CHECKPOINT_BYTES)?;
        let LoadedCompactAuthority::Solo(frost)=loaded.authority else{
            return Err("not an explicit compact Solo checkpoint".into());
        };
        let profile=global_checkpoint::compact_checkpoint_profile(
            global_checkpoint::global_checkpoint_network_profile(start.profile,&loaded.economy,start.story_settings)?)?;
        if profile!=loaded.authority_profile||!frost.is_compact()||!start.profile.matches_frost_geometry(&frost)
            ||loaded.economy.compact_paid_area_bits().is_none(){
            return Err("foreign actual compact Solo restored authority".into());
        }
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{
            frost,economy:loaded.economy,story:loaded.story,marks:loaded.object_marks
        });
        bridge.compact_tool_only_profile=Some(profile);
        Ok(bridge)
    }
    // Same physical globe; independently bounded compact rows/bytes. Worst
    // case fragmentation remains an explicit codec bound, not a raised
    // legacy marker ceiling or a silent save-format migration.
    const COMPACT_SOLO_LIMITS:CompactFrostLimits=CompactFrostLimits{
        clear_runs:1_000_000,mixed_tiles:200_000,mixed_bytes:50*1024*1024,
    };
    fn validate_compact_solo_start(start:&SessionStart<'_>)->Result<(),String>{
        if start.sandbox||start.story_settings.planet_completion_reward!=0
            ||start.story_settings.village_milestones.iter().any(|m|m.reward!=0){
            return Err("selected compact Solo requires actual Normal no-reward profile".into());
        }
        Ok(())
    }
    /// Explicitly selected source candidate; not inferred from slot suffix,
    /// Frost draw state, guest hint or underlying extended profile.
    pub fn compact_tool_only_profile(&self)->Option<u64>{self.compact_tool_only_profile}

    /// Explicit separately selected V12 direct tool-only Host; the same
    /// gameplay/runtime/objects/story and one compensated economy transfer
    /// into the existing actual host owner.
    pub fn fresh_compact_host_scoped(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        scope.validate_bind(address)?;
        let runtime=start.runtime()?;
        let frost=start.profile.new_frost(true)?;
        let mut economy=ForestEconomy::load(start.asset_root,false)?;
        economy.enable_compact_paid_area()?;
        let story=GlobalStoryAdapter::new(start.layout,&frost,start.story_settings).map_err(|e|e.to_string())?;
        let world=GlobalCoopWorld::fresh_compact_with_story(start.profile,&economy,start.story_settings)?;
        let selected=world.network().profile;
        let host=GlobalCoopHost::bind_fresh_scoped(address,world,start.profile,start.terrain,frost,economy,scope)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story,marks:GlobalObjectMarks::default()});
        bridge.compact_tool_only_profile=Some(selected);
        Ok(bridge)
    }
    /// Real immutable selected ticket profile, with disposable catalog
    /// verification only. No local Guest economy, new mask or fake balance;
    /// actual authentication/bootstrap creates the one read-only replica.
    pub fn join_compact_guest(start:&SessionStart<'_>,ticket:JoinTicket)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        let runtime=start.runtime()?;
        let config=ForestEconomy::load(start.asset_root,false)?;
        let world=GlobalCoopWorld::for_compact_network_with_story(start.profile,&config,start.story_settings,ticket.world)?;
        let selected=world.network().profile;
        drop(config);
        let guest=GlobalCoopGuest::connect(world,ticket)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Guest{guest});
        bridge.compact_tool_only_profile=Some(selected);
        Ok(bridge)
    }
    /// Actual typed compact Host checkpoint, preserving its stored epoch,
    /// peer and compensated receipt frontier before opening the listener.
    /// No legacy leaf snapshot or reconstruction of paid history.
    pub fn resume_compact_host_scoped(start:&SessionStart<'_>,path:&Path,address:SocketAddrV4,
        expected_world:Option<WorldIdentity>,minimum_source_sequence:u64,scope:TransportScope)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        scope.validate_bind(address)?;
        let runtime=start.runtime()?;
        let loaded=global_checkpoint::load_compact_checkpoint(path,&start.context(),false,
            CheckpointExpectation::host(expected_world,minimum_source_sequence),
            Self::COMPACT_SOLO_LIMITS,global_checkpoint::MAX_COMPACT_CHECKPOINT_BYTES)?;
        let LoadedCompactAuthority::Host(actual)=loaded.authority else{return Err("not an explicit compact Host checkpoint".into());};
        let meta=actual.compact_metadata().map_err(|e|format!("compact Host frontier: {e:?}"))?;
        let world=GlobalCoopWorld::for_compact_network_with_story(start.profile,&loaded.economy,start.story_settings,meta.world)?;
        if meta.world.profile!=loaded.authority_profile||meta.sequence!=loaded.source_sequence
            ||loaded.story.last_source_sequence()!=meta.sequence||loaded.economy.compact_paid_area_bits()!=Some(meta.area.bits()){
            return Err("foreign compact Host selected checkpoint frontier".into());
        }
        let selected=meta.world.profile;
        let host=GlobalCoopHost::restore_checkpoint_scoped(address,world,start.profile,start.terrain,actual,loaded.economy,scope)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story:loaded.story,marks:loaded.object_marks});
        bridge.compact_tool_only_profile=Some(selected);
        Ok(bridge)
    }
    pub fn fresh_host(start: &SessionStart<'_>, address: SocketAddrV4) -> Result<Self, String> {
        Self::fresh_host_scoped(start,address,TransportScope::LocalOnly)
    }
    pub fn fresh_host_scoped(start: &SessionStart<'_>, address: SocketAddrV4, scope: TransportScope) -> Result<Self, String> {
        scope.validate_bind(address)?;
        let runtime = start.runtime()?;
        let (frost, economy, story) = start.empty_authority()?;
        let world =
            GlobalCoopWorld::fresh_with_story(start.profile, &economy, start.story_settings)?;
        let host = GlobalCoopHost::bind_fresh_scoped(
            address,
            world,
            start.profile,
            start.terrain,
            frost,
            economy,
            scope,
        )?;
        Ok(Self::new(
            start,
            runtime,
            SessionAuthority::Host {
                host,
                story,
                marks: GlobalObjectMarks::default(),
            },
        ))
    }
    pub fn join_guest(start: &SessionStart<'_>, ticket: JoinTicket) -> Result<Self, String> {
        let runtime = start.runtime()?;
        // Disposable config reader for immutable fingerprint only. Never keep
        // a wallet/earnings in the guest state, even in sandbox.
        let config = ForestEconomy::load(start.asset_root, start.sandbox)?;
        let world = GlobalCoopWorld::for_network_with_story(
            start.profile,
            &config,
            start.story_settings,
            ticket.world,
        )?;
        drop(config);
        let guest = GlobalCoopGuest::connect(world, ticket)?;
        Ok(Self::new(start, runtime, SessionAuthority::Guest { guest }))
    }
    pub fn resume_solo(
        start: &SessionStart<'_>,
        path: &Path,
        minimum_source_sequence: u64,
    ) -> Result<Self, String> {
        let runtime = start.runtime()?;
        let loaded = global_checkpoint::load_global_checkpoint(
            path,
            &start.context(),
            CheckpointExpectation {
                authority: AuthorityExpectation::Solo,
                minimum_source_sequence,
            },
        )?;
        let LoadedAuthority::Solo(frost) = loaded.authority else {
            return Err("not a solo checkpoint".into());
        };
        let mut bridge = Self::new(
            start,
            runtime,
            SessionAuthority::Solo {
                frost,
                economy: loaded.economy,
                story: loaded.story,
                marks: loaded.object_marks,
            },
        );
        bridge.legacy_checkpoint_resume = true;
        Ok(bridge)
    }
    pub fn resume_host(
        start: &SessionStart<'_>,
        path: &Path,
        address: SocketAddrV4,
        expected_world: Option<WorldIdentity>,
        minimum_source_sequence: u64,
    ) -> Result<Self, String> {
        Self::resume_host_scoped(start,path,address,expected_world,minimum_source_sequence,TransportScope::LocalOnly)
    }
    pub fn resume_host_scoped(
        start: &SessionStart<'_>, path: &Path, address: SocketAddrV4,
        expected_world: Option<WorldIdentity>, minimum_source_sequence: u64, scope: TransportScope,
    ) -> Result<Self,String> {
        scope.validate_bind(address)?;
        let runtime = start.runtime()?;
        let loaded = global_checkpoint::load_global_checkpoint(
            path,
            &start.context(),
            CheckpointExpectation::host(expected_world, minimum_source_sequence),
        )?;
        let LoadedAuthority::Host(host) = loaded.authority else {
            return Err("not a host checkpoint".into());
        };
        // Preserve the exact stored epoch/frontier. No second mutable mask or
        // fresh network authority allowed to replace a checkpoint session.
        let network = host.snapshot().world;
        let world = GlobalCoopWorld::for_network_with_story(
            start.profile,
            &loaded.economy,
            start.story_settings,
            network,
        )?;
        let host = GlobalCoopHost::restore_checkpoint_scoped(
            address,
            world,
            start.profile,
            start.terrain,
            host,
            loaded.economy,
            scope,
        )?;
        let mut bridge = Self::new(
            start,
            runtime,
            SessionAuthority::Host {
                host,
                story: loaded.story,
                marks: loaded.object_marks,
            },
        );
        bridge.legacy_checkpoint_resume = true;
        Ok(bridge)
    }
    /// New normal schema-3 authority, with immutable profile proof computed
    /// on the actual one freshly loaded economy. No legacy save migration.
    pub(crate) fn fresh_extended_solo(
        start:&SessionStart<'_>, identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String> {
        Self::fresh_extended_solo_with_configured(start,false,identity_for)
    }
    pub(crate) fn fresh_extended_solo_with_configured(
        start:&SessionStart<'_>,configured_heat:bool,identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        if start.sandbox {return Err("schema-3 owner requires normal mode".into());}
        let runtime=start.runtime()?;
        let (frost,economy,story)=start.empty_extended_authority(configured_heat)?;
        let identity=identity_for(&economy)?;
        if identity.compact_solo_storage()||identity.compact_network_storage(){
            return Err("compact extended token requires explicit compact authority constructor".into());}
        let world=crate::preview_coop::fresh_world(identity.fingerprint())?;
        let time=identity.world_time_enabled().then(||GlobalWorldTime::fresh(world.profile)).transpose().map_err(str::to_string)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{frost,economy,story,marks:GlobalObjectMarks::default()});
        bridge.install_extended_owner(world,identity,time)?;
        bridge.fresh_homebase_entrance=Some(start.spawn.direction);
        Ok(bridge)
    }
    /// Explicit new storage selection of the same actual extended Solo
    /// authority. The opaque identity includes all previously selected
    /// original Normal/HD/Station/Fleet/research/time terms.
    pub(crate) fn fresh_compact_extended_solo_with_configured(
        start:&SessionStart<'_>,configured_heat:bool,identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        let runtime=start.runtime()?;
        let frost=start.profile.new_frost(true)?;
        let mut economy=ForestEconomy::load_for_extended(start.asset_root,configured_heat)?;
        economy.enable_compact_paid_area()?;
        let identity=identity_for(&economy)?;
        if !identity.compact_solo_storage()||identity.compact_network_storage(){return Err("explicit compact extended Solo identity missing".into());}
        let story=GlobalStoryAdapter::new(start.layout,&frost,start.story_settings).map_err(|e|e.to_string())?;
        let world=crate::preview_coop::fresh_world(identity.fingerprint())?;
        let time=identity.world_time_enabled().then(||GlobalWorldTime::fresh(world.profile)).transpose().map_err(str::to_string)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{frost,economy,story,marks:if identity.paged_ground_selected(){GlobalObjectMarks::new_paged()}else{GlobalObjectMarks::default()}});
        bridge.install_extended_owner(world,identity,time)?;
        bridge.fresh_homebase_entrance=Some(start.spawn.direction);
        Ok(bridge)
    }
    pub(crate) fn fresh_extended_host_scoped(
        start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String> {
        Self::fresh_extended_host_scoped_with_configured(start,address,scope,false,identity_for)
    }
    pub(crate) fn fresh_extended_host_scoped_with_configured(
        start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,configured_heat:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        if start.sandbox {return Err("schema-3 host requires normal mode".into());}
        scope.validate_bind(address)?;
        let runtime=start.runtime()?;
        let (frost,economy,story)=start.empty_extended_authority(configured_heat)?;
        let identity=identity_for(&economy)?;
        if identity.compact_solo_storage()||identity.compact_network_storage(){
            return Err("historical extended Host cannot select a compact role".into());}
        let world=crate::preview_coop::fresh_world(identity.fingerprint())?;
        let time=identity.world_time_enabled().then(||GlobalWorldTime::fresh(world.profile)).transpose().map_err(str::to_string)?;
        let network=GlobalCoopWorld::for_extended_network(start.profile,&economy,start.story_settings,world,identity.clone())?;
        let host=GlobalCoopHost::bind_fresh_scoped(address,network,start.profile,start.terrain,frost,economy,scope)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story,marks:GlobalObjectMarks::default()});
        bridge.install_extended_owner(world,identity,time)?;
        bridge.fresh_homebase_entrance=Some(start.spawn.direction);
        Ok(bridge)
    }
    /// Explicit non-HD compact-network Extended Host. The opaque selected
    /// frozen profile is minted from the actual configured economy; transfer
    /// the one pristine compact FrostHost, never a second paid authority.
    pub(crate) fn fresh_compact_extended_host_scoped_with_configured(
        start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,configured_heat:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        Self::fresh_compact_extended_host_selected(start,address,scope,configured_heat,identity_for,false)
    }
    pub(crate) fn fresh_compact_extended_local_split(start:&SessionStart<'_>,identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>)->Result<Self,String>{
        Self::fresh_compact_extended_host_selected(start,SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST,0),TransportScope::LocalOnly,true,identity_for,true)
    }
    fn fresh_compact_extended_host_selected(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,configured_heat:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,local:bool)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        if !local{scope.validate_bind(address)?;}
        let runtime=start.runtime()?;
        let frost=start.profile.new_frost(true)?;
        let mut economy=ForestEconomy::load_for_extended(start.asset_root,configured_heat)?;
        economy.enable_compact_paid_area()?;
        let identity=identity_for(&economy)?;
        if !identity.compact_network_storage()||identity.compact_solo_storage()||identity.local_split_selected()!=local{
            return Err("explicit compact extended Host role identity missing".into());
        }
        let story=GlobalStoryAdapter::new(start.layout,&frost,start.story_settings).map_err(|e|e.to_string())?;
        let world=crate::preview_coop::fresh_world(identity.fingerprint())?;
        let time=identity.world_time_enabled().then(||GlobalWorldTime::fresh(world.profile)).transpose().map_err(str::to_string)?;
        let network=GlobalCoopWorld::for_extended_network(start.profile,&economy,start.story_settings,world,identity.clone())?;
        let host=if local{GlobalCoopHost::bind_fresh_local_split(network,start.profile,start.terrain,frost,economy)?}
            else{GlobalCoopHost::bind_fresh_scoped(address,network,start.profile,start.terrain,frost,economy,scope)?};
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story,marks:if identity.paged_ground_selected(){GlobalObjectMarks::new_paged()}else{GlobalObjectMarks::default()}});
        bridge.install_extended_owner(world,identity,time)?;
        bridge.fresh_homebase_entrance=Some(start.spawn.direction);
        Ok(bridge)
    }
    /// Consume actual schema-3 validated detached core only; native owner
    /// has already reconciled the outer typed ledger and all capabilities.
    pub(crate) fn resume_extended_solo(
        start:&SessionStart<'_>,identity:ExtendedProfileIdentity,world:WorldIdentity,
        core:LoadedGlobalCheckpoint,time:Option<GlobalWorldTime>,
    )->Result<Self,String> {
        Self::validate_extended_core(start,&identity,world,&core,&time)?;
        let runtime=start.runtime()?;
        let LoadedAuthority::Solo(frost)=core.authority else {return Err("not an extended solo core".into());};
        crate::global_save_adapter::capture_global_for_extended(start.profile,&frost,&core.economy,identity.configured_heat_enabled())?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{frost,economy:core.economy,story:core.story,marks:core.object_marks});
        bridge.install_extended_owner(world,identity,time)?;
        Ok(bridge)
    }
    /// Consume the actual detached compact extended core only after the
    /// outer typed ledger, wallet correction, original station/scene and
    /// persisted clock have been fully validated. No legacy leaf capture.
    pub(crate) fn resume_compact_extended_solo(
        start:&SessionStart<'_>,identity:ExtendedProfileIdentity,world:WorldIdentity,
        core:LoadedCompactGlobalCheckpoint,time:Option<GlobalWorldTime>,
    )->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        identity.validate_base(start.profile,&core.economy,start.story_settings)?;
        if core.object_marks.is_paged()!=identity.paged_ground_selected()||!identity.compact_solo_storage()||identity.compact_network_storage()||world.epoch==0||world.profile!=identity.fingerprint()
            ||core.authority_profile!=world.profile||core.source_sequence!=core.story.last_source_sequence()
            ||identity.world_time_enabled()!=time.is_some()||core.economy.compact_paid_area_bits().is_none(){
            return Err("compact extended core/authority identity mismatch".into());
        }
        let LoadedCompactAuthority::Solo(frost)=core.authority else{return Err("not an explicit compact extended Solo core".into());};
        if !frost.is_compact()||!start.profile.matches_frost_geometry(&frost){
            return Err("foreign actual compact extended frost representation".into());
        }
        if let Some(t)=&time{t.snapshot().validate(world.profile).map_err(str::to_string)?;}
        core.story.validate_confirmed_area(core.economy.area()).map_err(|e|e.to_string())?;
        let runtime=start.runtime()?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Solo{frost,economy:core.economy,
            story:core.story,marks:core.object_marks});
        bridge.install_extended_owner(world,identity,time)?;
        Ok(bridge)
    }
    pub(crate) fn resume_extended_host_scoped(
        start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,identity:ExtendedProfileIdentity,
        world:WorldIdentity,core:LoadedGlobalCheckpoint,time:Option<GlobalWorldTime>,
    )->Result<Self,String> {
        scope.validate_bind(address)?;
        Self::validate_extended_core(start,&identity,world,&core,&time)?;
        let runtime=start.runtime()?;
        let LoadedAuthority::Host(host)=core.authority else {return Err("not an extended host core".into());};
        let network=GlobalCoopWorld::for_extended_network(start.profile,&core.economy,start.story_settings,world,identity.clone())?;
        let host=GlobalCoopHost::restore_checkpoint_scoped(address,network,start.profile,start.terrain,host,core.economy,scope)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story:core.story,marks:core.object_marks});
        bridge.install_extended_owner(world,identity,time)?;
        Ok(bridge)
    }
    /// Actual typed compact Extended Host core from the already fully
    /// validated outer ledger/domain loader, same old epoch and live peer
    /// frontier. The existing network adapter renews sessions, not receipts.
    pub(crate) fn resume_compact_extended_host_scoped(
        start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,identity:ExtendedProfileIdentity,
        world:WorldIdentity,core:LoadedCompactGlobalCheckpoint,time:Option<GlobalWorldTime>,
    )->Result<Self,String>{
        Self::resume_compact_extended_host_selected(start,address,scope,identity,world,core,time,false)
    }
    pub(crate) fn resume_compact_extended_local_split(start:&SessionStart<'_>,identity:ExtendedProfileIdentity,
        world:WorldIdentity,core:LoadedCompactGlobalCheckpoint,time:Option<GlobalWorldTime>)->Result<Self,String>{
        Self::resume_compact_extended_host_selected(start,SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST,0),TransportScope::LocalOnly,identity,world,core,time,true)
    }
    fn resume_compact_extended_host_selected(start:&SessionStart<'_>,address:SocketAddrV4,scope:TransportScope,identity:ExtendedProfileIdentity,
        world:WorldIdentity,core:LoadedCompactGlobalCheckpoint,time:Option<GlobalWorldTime>,local:bool)->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        if !local{scope.validate_bind(address)?;}
        identity.validate_base(start.profile,&core.economy,start.story_settings)?;
        if core.object_marks.is_paged()!=identity.paged_ground_selected()||!identity.compact_network_storage()||identity.compact_solo_storage()||identity.local_split_selected()!=local||world.epoch==0
            ||world.profile!=identity.fingerprint()||core.authority_profile!=world.profile
            ||core.source_sequence!=core.story.last_source_sequence()||identity.world_time_enabled()!=time.is_some()
            ||core.economy.compact_paid_area_bits().is_none(){
            return Err("compact extended Host core/authority identity mismatch".into());
        }
        let LoadedCompactAuthority::Host(actual)=core.authority else{return Err("not an explicit compact extended Host core".into());};
        let meta=actual.compact_metadata().map_err(|e|format!("compact extended Host metadata: {e:?}"))?;
        if meta.world!=world||meta.sequence!=core.source_sequence||core.economy.compact_paid_area_bits()!=Some(meta.area.bits())
            ||!actual.surface().is_compact()||!start.profile.matches_frost_geometry(actual.surface()){
            return Err("foreign actual compact extended Host frost/source/paid frontier".into());
        }
        if let Some(t)=&time{t.snapshot().validate(world.profile).map_err(str::to_string)?;}
        core.story.validate_confirmed_area(core.economy.area()).map_err(|e|e.to_string())?;
        let runtime=start.runtime()?;
        let network=GlobalCoopWorld::for_extended_network(start.profile,&core.economy,start.story_settings,world,identity.clone())?;
        let host=if local{GlobalCoopHost::restore_compact_extended_local_split(network,start.profile,start.terrain,actual,core.economy)?}
            else{GlobalCoopHost::restore_compact_extended_checkpoint_scoped(address,network,start.profile,start.terrain,actual,core.economy,scope)?};
        let mut bridge=Self::new(start,runtime,SessionAuthority::Host{host,story:core.story,marks:core.object_marks});
        bridge.install_extended_owner(world,identity,time)?;
        Ok(bridge)
    }
    /// Read-only guest takes the exact separately negotiated extended identity;
    /// no host wallet survives the disposable immutable configuration read.
    pub(crate) fn join_extended_guest(
        start:&SessionStart<'_>,ticket:JoinTicket,identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String> {
        Self::join_extended_guest_with_configured(start,ticket,false,identity_for)
    }
    pub(crate) fn join_extended_guest_with_configured(
        start:&SessionStart<'_>,ticket:JoinTicket,configured_heat:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        Self::join_extended_guest_selected(start,ticket,configured_heat,false,identity_for)
    }
    pub(crate) fn join_compact_extended_guest_with_configured(
        start:&SessionStart<'_>,ticket:JoinTicket,configured_heat:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        Self::validate_compact_solo_start(start)?;
        Self::join_extended_guest_selected(start,ticket,configured_heat,true,identity_for)
    }
    fn join_extended_guest_selected(
        start:&SessionStart<'_>,ticket:JoinTicket,configured_heat:bool,compact_network:bool,
        identity_for:impl FnOnce(&ForestEconomy)->Result<ExtendedProfileIdentity,String>,
    )->Result<Self,String>{
        if start.sandbox {return Err("extended guest requires normal mode".into());}
        let runtime=start.runtime()?;
        let config=ForestEconomy::load_for_extended(start.asset_root,configured_heat)?;
        let identity=identity_for(&config)?;
        if identity.local_split_selected(){return Err("local split authority cannot be joined over network".into());}
        if identity.compact_solo_storage()||identity.compact_network_storage()!=compact_network{
            return Err("explicit extended Guest storage identity mismatch".into());}
        let world=GlobalCoopWorld::for_extended_network(start.profile,&config,start.story_settings,ticket.world,identity.clone())?;
        drop(config);
        let guest=GlobalCoopGuest::connect(world,ticket)?;
        let mut bridge=Self::new(start,runtime,SessionAuthority::Guest{guest});
        bridge.extended_authority=Some(ticket.world);
        bridge.extended_configured_heat=identity.configured_heat_enabled();
        bridge.extended_research=identity.research_enabled();
        bridge.guest_world_time_opt_in=identity.world_time_enabled();
        let mandatory_topology=identity.industry_topology_v15();
        if identity.hd_network_scene_selection().is_some(){bridge.hd_network_lifetime=Some(Arc::new(()));}
        bridge.story_wire_identity=Some(identity);
        // The salted selected Guest must arm the real mandatory lane before
        // any controls/tick/poll can observe the returned bridge.
        if mandatory_topology{bridge.enable_industry_topology_v15()?;}
        Ok(bridge)
    }
    fn validate_extended_core(start:&SessionStart<'_>,identity:&ExtendedProfileIdentity,
        world:WorldIdentity,core:&LoadedGlobalCheckpoint,time:&Option<GlobalWorldTime>,
    )->Result<(),String> {
        identity.validate_base(start.profile,&core.economy,start.story_settings)?;
        if identity.compact_solo_storage()||identity.compact_network_storage()||start.sandbox || world.epoch==0 || world.profile!=identity.fingerprint()
            || core.authority_profile!=world.profile || core.source_sequence!=core.story.last_source_sequence()
            || identity.world_time_enabled()!=time.is_some() {
            return Err("schema-3 core/authority identity mismatch".into());
        }
        if let Some(time)=time {time.snapshot().validate(world.profile).map_err(str::to_string)?;}
        core.story.validate_confirmed_area(core.economy.area()).map_err(|e|e.to_string())
    }
    fn install_extended_owner(&mut self,world:WorldIdentity,identity:ExtendedProfileIdentity,time:Option<GlobalWorldTime>)->Result<(),String> {
        if self.compact_tool_only_profile.is_some() || self.extended_authority.is_some() || self.world_time.is_some() || self.authority_started || self.legacy_checkpoint_resume
            || self.fault.is_some() || world.epoch==0 || world.profile!=identity.fingerprint()
            || identity.world_time_enabled()!=time.is_some()
            ||identity.jetpack_solo_enabled()&&(self.role()!=SessionRole::Solo||self.sandbox||time.is_none()) {
            return Err("extended identity install requires explicit unstarted owner".into());
        }
        let economy=self.economy().ok_or("read-only guest cannot install extended owner")?;
        identity.validate_base(&self.profile,economy,&self.story_settings)?;
        let compact_solo=identity.compact_solo_storage();
        let compact_network=identity.compact_network_storage();
        let compact=compact_solo||compact_network;
        if compact_solo&&compact_network||compact_solo&&self.role()!=SessionRole::Solo
            ||compact_network&&self.role()!=SessionRole::Host
            ||economy.compact_paid_area_bits().is_some()!=compact
            ||self.surface().is_none_or(|f|f.is_compact()!=compact||!self.profile.matches_frost_geometry(f)){
            return Err("actual extended storage/profile/paid frontier mismatch".into());
        }
        match &self.authority {
            SessionAuthority::Solo{..}=>{},
            SessionAuthority::Host{host,..} if host.world().network()==world=>{},
            _=>return Err("foreign extended owner world".into()),
        }
        if let Some(t)=time {t.snapshot().validate(world.profile).map_err(str::to_string)?;self.world_time=Some((world,t));}
        self.extended_authority=Some(world);
        self.extended_configured_heat=identity.configured_heat_enabled();
        self.extended_research=identity.research_enabled();
        let mandatory_topology=identity.industry_topology_v15();
        if identity.hd_network_scene_selection().is_some(){self.hd_network_lifetime=Some(Arc::new(()));}
        self.story_wire_identity=Some(identity);
        // Actual selected compact Host is never returned with its mandatory
        // topology lane absent (including a validated cold HostV15 resume).
        if mandatory_topology{self.enable_industry_topology_v15()?;}
        Ok(())
    }
    pub(crate) fn extended_world_identity(&self)->Option<WorldIdentity>{ self.extended_authority }
    /// Immutable actual selected local-only profile, not a held key or an
    /// owned tool. A V7 pack never crosses the old network/ground-only path.
    pub(crate) fn jetpack_solo_selected(&self)->bool{
        let Some(world)=self.extended_authority else{return false;};
        self.role()==SessionRole::Solo&&!self.sandbox
            &&self.story_wire_identity.as_ref().is_some_and(|id|id.fingerprint()==world.profile&&id.jetpack_solo_enabled())
            &&self.world_time.as_ref().is_some_and(|(id,_)|*id==world)
    }
    /// Read the actual immutable installed extended token, never infer from
    /// a save filename, current visible snow, or a caller's requested flag.
    pub(crate) fn compact_extended_selected(&self)->bool{
        self.extended_authority.is_some()&&self.story_wire_identity.as_ref()
            .is_some_and(|id|id.compact_solo_storage()||id.compact_network_storage())
    }
    pub(crate) fn compact_extended_network_selected(&self)->bool{
        let Some(world)=self.extended_authority else{return false;};
        let Some(identity)=self.story_wire_identity.as_ref()else{return false;};
        if !identity.compact_network_storage()||identity.compact_solo_storage()||identity.fingerprint()!=world.profile{return false;}
        match &self.authority{
            SessionAuthority::Host{host,..}=>host.world().network()==world&&host.world().compact_frost_enabled(),
            SessionAuthority::Guest{guest}=>guest.world().network()==world&&guest.world().compact_frost_enabled(),
            _=>false,
        }
    }
    /// Exact selected original HD network profile readback, not legacy
    /// normal Solo terms or a scene/resource Ready flag. Native may prepare
    /// its real same-bank scene using this identity without granting input.
    pub(crate) fn hd_network_scene_selection(&self)->Option<(WorldIdentity,&[u8],u64)>{
        if !self.compact_extended_network_selected()||self.sandbox{return None;}
        let world=self.extended_authority?;
        let (plan,tag)=self.story_wire_identity.as_ref()?.hd_network_scene_selection()?;
        Some((world,plan,tag))
    }
    /// Distinct independently checked combined HD profile. This is only
    /// immutable source readback; it does not install native topology, a
    /// second owner, a vehicle seat, or a Guest Jetpack.
    pub(crate) fn hd_combined_network_terms(&self)->Option<(&[u8],&[u8],&[u8])>{
        self.hd_network_scene_selection()?;
        self.story_wire_identity.as_ref()?.hd_combined_network_terms()
    }
    /// Immutable generator-inclusive V19 selection, never inferred from
    /// a wire payload, storage stock, native asset path or paid building.
    pub(crate) fn hd_combined_generator_network_terms(&self)->Option<&[u8]>{
        self.hd_combined_network_terms()?;
        self.story_wire_identity.as_ref()?.hd_combined_generator_network_terms()
    }
    pub(crate) fn hd_combined_generator_terms(&self)->Option<&[u8]>{self.hd_combined_generator_network_terms()}
    pub(crate) fn local_split_selected(&self)->bool{
        self.story_wire_identity.as_ref().is_some_and(ExtendedProfileIdentity::local_split_selected)
            &&matches!(&self.authority,SessionAuthority::Host{host,..} if host.local_split_selected())
    }
    pub(crate) fn local_partner_binding(&self)->Option<SessionBinding>{
        if !self.local_split_selected(){return None;}self.host_industry_topology_binding()
    }
    pub(crate) fn local_partner_controls_ready(&self)->bool{
        self.local_partner_binding().is_some_and(|b|self.host_industry_topology_control_ready(b)&&self.host_guest_equipment(b).is_some())
            &&!self.hd_network_quarantined()&&self.fault.is_none()
    }
    pub(crate) fn queue_local_partner_join(&mut self)->Result<(),String>{
        if !self.local_split_selected()||self.hd_network_quarantined()||self.fault.is_some()||self.extended_active_frame.is_some(){
            return Err("actual local split original Host is not ready".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("local split requires Host".into());};
        host.queue_local_partner_join()
    }
    pub(crate) fn queue_local_partner_leave(&mut self)->Result<(),String>{
        if !self.local_split_selected(){return Err("not a local split Host".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("local split requires Host".into());};
        host.queue_local_partner_leave()
    }
    pub(crate) fn submit_local_partner_input(&mut self,movement:MovementInput,heat:bool,shop:Option<(crate::transport::EquipmentOrderKind,usize)>)->Result<(),String>{
        if !self.local_split_selected(){return Err("not a local split Host".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("local split requires Host".into());};
        host.queue_local_partner_input(movement,heat,shop)
    }
    pub(crate) fn local_partner_equipment(&self)->Option<GuestEquipment>{self.host_guest_equipment(self.local_partner_binding()?)}
    pub(crate) fn local_partner_equipment_snapshot(&self)->Option<EquipmentSnapshot>{
        if !self.local_split_selected()||self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.local_partner_equipment_snapshot(),_=>None}
    }
    pub(crate) fn hd_combined_host_jetpack_selected(&self)->bool{
        self.role()==SessionRole::Host&&self.hd_combined_network_terms().is_some()
    }
    pub(crate) fn hd_combined_station_rebind_pending(&self)->Option<usize>{self.hd_combined_station_rebind}
    /// Actual typed owner calls only after its one infallible paid original
    /// publication. This lifecycle barrier is not a second paid ledger.
    pub(crate) fn require_hd_combined_station_rebind(&mut self,wings:usize){
        debug_assert!(self.hd_combined_host_jetpack_selected()&&self.host_industry_topology_binding().is_none()&&(1..=2).contains(&wings));
        self.hd_combined_station_rebind=Some(wings);
    }
    pub(crate) fn finish_hd_combined_station_rebind(&mut self,wings:usize)->Result<(),String>{
        if !self.hd_combined_host_jetpack_selected()||self.hd_network_quarantined()||self.fault.is_some()
            ||self.extended_active_frame.is_some()||self.host_industry_topology_binding().is_some()||self.hd_combined_station_rebind!=Some(wings){
            return Err("foreign current combined paid Station rebind".into());}
        self.hd_combined_station_rebind=None;Ok(())
    }


    /// Distinct immutable selection and mutable native physical admission.
    /// Missing selected lifetime cannot become Ready, and old modes never
    /// get a new Arc, extra owner or release requirement.
    pub(crate) fn hd_network_quarantined(&self)->bool{
        self.story_wire_identity.as_ref().is_some_and(|id|id.hd_network_scene_selection().is_some())
            &&(!self.hd_network_released||self.hd_network_lifetime.is_none())
    }
    /// In-flight canonical resync has no Recovered event yet. The lower
    /// read may retain its previous Frost/pose to issue Resume, so never
    /// present that retained state as current selected HD native evidence.
    pub(crate) fn hd_network_guest_recovering(&self)->bool{
        self.hd_network_lifetime.is_some()&&matches!(&self.authority,SessionAuthority::Guest{guest} if guest.recovering())
    }
    /// Actual current opaque role frontier. The selected native module
    /// obtains it only after its current verified original scene/capsule
    /// read, then consumes it synchronously with the concrete witness.
    pub(crate) fn hd_network_activation_frontier(&self)->Option<HdNetworkActivationFrontier>{
        if !self.hd_network_quarantined()||self.hd_network_guest_recovering()||self.fault.is_some()||self.extended_active_frame.is_some(){return None;}
        let (world,plan,bank_tag)=self.hd_network_scene_selection()?;
        let source=self.source_sequence()?;
        let time=self.confirmed_world_time()?;
        time.validate(world.profile).ok()?;
        let object=self.confirmed_object_read()?.presentation_stamp()?;
        let (body,binding,pose_sequence)=match &self.authority{
            SessionAuthority::Host{..} if !self.authority_started=>
                (crate::global_coop_adapter::body_pose_from_movement(self.runtime.movement(),self.runtime.settings()),None,None),
            SessionAuthority::Guest{guest}=>{
                let binding=self.guest_binding?;
                if binding.world!=world||binding.peer!=crate::preview_coop::GUEST_PEER||guest.session()!=Some(binding.session)
                    ||guest.surface().is_none(){return None;}
                (*guest.confirmed_guest_foot_pose()?,Some(binding),Some(guest.confirmed_pose_sequence()?))
            },
            _=>return None,
        };
        if !body.grounded||!DVec3::from_array(body.foot_body).is_finite(){return None;}
        Some(HdNetworkActivationFrontier{lifetime:self.hd_network_lifetime.as_ref()?.clone(),world,role:self.role(),
            plan:plan.to_vec(),bank_tag,source,time,object,body,binding,pose_sequence})
    }
    pub(crate) fn matches_hd_network_activation(&self,proof:&impl HdNetworkActivationWitness)->bool{
        // V16 proves only the original on-foot scene. It is not proof of
        // paid Station wings, real combined industry topology or Fleet.
        if self.hd_combined_network_terms().is_some(){return false;}
        self.matches_hd_activation_body(proof)
    }
    fn matches_hd_activation_body(&self,proof:&impl HdNetworkActivationWitness)->bool{
        let Some(current)=self.hd_network_activation_frontier()else{return false;};
        if &current!=proof.hd_activation_frontier(){return false;}
        match (current.role,proof.hd_verified_guest_spawn()){
            (SessionRole::Host,Some(spawn))=>{
                let Some(dir)=DVec3::from_array(current.body.foot_body).try_normalize()else{return false;};
                let radius=self.profile.identity().radius_m;
                let arc=dir.angle_between(spawn.direction)*radius;
                spawn.direction.is_finite()&&spawn.direction.is_normalized()&&spawn.heading.is_finite()
                    &&spawn.heading.is_normalized()&&spawn.heading.dot(spawn.direction).abs()<=1e-8
                    &&spawn.pitch==0.0&&arc.is_finite()&&(1.95..=4.05).contains(&arc)
            },
            (SessionRole::Guest,None)=>current.binding.is_some()&&current.pose_sequence.is_some(),
            _=>false,
        }
    }
    pub(crate) fn matches_hd_combined_activation(&self,proof:&impl HdCombinedActivationWitness)->bool{
        let Some((_,station,_))=self.hd_combined_network_terms()else{return false;};
        proof.hd_combined_station_terms()==station&&proof.hd_combined_paid_wings()<=2
            &&self.matches_hd_activation_body(proof)
            &&(self.role()==SessionRole::Host||self.guest_industry_topology_control_ready())
    }
    pub(crate) fn release_hd_combined_activation(&mut self,proof:&impl HdCombinedActivationWitness)->Result<(),String>{
        if !self.matches_hd_combined_activation(proof){return Err("foreign/stale actual native combined HD activation proof".into());}
        self.hd_network_released=true;Ok(())
    }
    /// Only actual typed native proof plus identical current canonical
    /// selected frontier may consume the pending lifetime. Controls installs
    /// the exact proved HostSpawn in the same exclusive call before polling.
    pub(crate) fn release_hd_network_activation(&mut self,proof:&impl HdNetworkActivationWitness)->Result<(),String>{
        if !self.matches_hd_network_activation(proof){return Err("foreign/stale actual native HD network activation proof".into());}
        self.hd_network_released=true;Ok(())
    }
    /// Called only by the actual prepared station owner after validating the
    /// selected immutable original scene/Fleet terms, before controls attach.
    /// Quarantine: no native gameplay frame may advance before the separate
    /// actual studio scene/vehicle/HD stationary proof releases this owner.
    pub(crate) fn prepare_station_solo_seat(&mut self,world:WorldIdentity)->Result<(),String>{
        if self.station_solo_world.is_some()||self.authority_started||self.fault.is_some()
            ||self.sandbox||self.role()!=SessionRole::Solo||self.extended_authority!=Some(world)
            ||self.world_time.as_ref().map(|(id,_)|*id)!=Some(world)||!self.extended_research
            ||self.extended_active_frame.is_some(){return Err("foreign or already-started selected station Solo seat".into());}
        self.station_solo_world=Some(world);self.station_solo_pending=true;Ok(())
    }
    /// Actual selected station owner invokes this only after consuming its
    /// real activation guard and scene/model/HD proof. Controls retain the
    /// same identity throughout pending staging, never a recreated owner.
    pub(crate) fn enable_station_solo_seat(&mut self,world:WorldIdentity)->Result<(),String>{
        if !self.station_solo_pending||self.station_solo_world!=Some(world)||self.extended_authority!=Some(world)
            ||self.authority_started||self.fault.is_some()||self.station_solo_seated||self.extended_active_frame.is_some()
            ||self.role()!=SessionRole::Solo||self.world_time.as_ref().map(|(id,_)|*id)!=Some(world){
            return Err("foreign or nonpending actual station Solo release".into());}
        self.station_solo_pending=false;Ok(())
    }
    pub(crate) fn station_solo_world(&self)->Option<WorldIdentity>{self.station_solo_world}
    pub(crate) fn station_solo_pending(&self)->bool{self.station_solo_pending}
    pub(crate) fn station_solo_seated(&self)->bool{self.station_solo_seated}
    /// Real native attached physical seat transition, before the next owner
    /// frame. Cancels any previously accepted on-foot configured action once;
    /// no due action can execute from a parked body while driving/flying.
    pub(crate) fn set_station_solo_seated(&mut self,world:WorldIdentity,seated:bool)->Result<(),String>{
        if self.station_solo_pending||self.station_solo_world!=Some(world)||self.extended_authority!=Some(world)||self.role()!=SessionRole::Solo
            ||self.fault.is_some()||self.extended_active_frame.is_some(){return Err("foreign, pending or unclosed station Solo seat transition".into());}
        if seated&&!self.station_solo_seated{
            if !self.runtime.movement().grounded()||self.runtime.movement().swimming(){return Err("cannot enter station Fleet from airborne/water body".into());}
            self.invalidate_configured_scene();
        }
        self.station_solo_seated=seated;Ok(())
    }
    /// Explicit unstarted actual extended Host/Guest only. The native entry
    /// selects this runtime capability independently of saved world identity.
    pub(crate) fn enable_guest_action_v8(&mut self)->Result<(),String>{
        if self.extended_authority.is_none()||self.authority_started||self.fault.is_some(){
            return Err("V8 guest action requires a real unstarted extended session".into());
        }
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_guest_action_v8(),
            SessionAuthority::Guest{guest}=>guest.enable_guest_action_v8(),
            _=>Err("V8 guest action is only a network capability".into()),
        }
    }
    /// (explicitly opted, negotiated ready, unsupported). Never silently use
    /// historic heat when opted V8 did not negotiate on current binding.
    pub(crate) fn guest_action_v8_status(&self)->(bool,bool,bool){
        match &self.authority{SessionAuthority::Guest{guest}=>(guest.guest_action_opted(),guest.guest_action_ready(),guest.guest_action_unsupported()),_ =>(false,false,false)}
    }
    /// Actual unstarted Extended network route only; explicit V9 is mutually
    /// exclusive with V8. It does not change saves, world identity or owner.
    pub(crate) fn enable_guest_equipment_v9(&mut self)->Result<(),String>{
        if self.extended_authority.is_none()||self.authority_started||self.fault.is_some(){return Err("V9 requires real unstarted extended session".into());}
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_guest_equipment_v9(),
            SessionAuthority::Guest{guest}=>guest.enable_guest_equipment_v9(),
            _=>Err("V9 equipment is only a network capability".into()),
        }
    }
    /// Explicit V10 only on actual, unstarted configured extended network
    /// authority. The old V9 direct-only selector remains unchanged.
    pub(crate) fn enable_guest_equipment_v10(&mut self)->Result<(),String>{
        if self.extended_authority.is_none()||!self.extended_configured_heat||self.authority_started||self.fault.is_some(){
            return Err("V10 requires real unstarted configured extended session".into());}
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_guest_equipment_v10(),
            SessionAuthority::Guest{guest}=>guest.enable_guest_equipment_v10(),
            _=>Err("V10 equipment is only a network capability".into()),
        }
    }
    /// Orthogonal optional V11 Host-Hauch observation. The actual native
    /// entry selects it once on BOTH updated Extended network builds before
    /// controls attach/poll. It is not a new V10 equipment or save mode.
    pub(crate) fn enable_remote_host_breath_v11(&mut self)->Result<(),String>{
        if self.extended_authority.is_none()||self.authority_started||self.fault.is_some(){
            return Err("V11 observation requires a real unstarted extended session".into());
        }
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_remote_host_breath_v11(),
            SessionAuthority::Guest{guest}=>guest.enable_remote_host_breath_v11(),
            _=>Err("V11 Host observation is only a network capability".into()),
        }
    }
    pub(crate) fn remote_host_breath_v11_status(&self)->(bool,bool,bool){
        match &self.authority{
            SessionAuthority::Guest{guest}=>(guest.remote_host_breath_opted(),self.fault.is_none()&&guest.remote_host_breath_ready(),guest.remote_host_breath_unsupported()),
            _=>(false,false,false),
        }
    }
    /// Independent explicit V13 observation before any actual owner tick.
    /// Both peers must opt in; no selection inferred from the guest inventory.
    pub(crate) fn enable_remote_host_tools_v13(&mut self)->Result<(),String>{
        if self.extended_authority.is_none()||self.authority_started||self.fault.is_some(){return Err("V13 observation requires a real unstarted extended session".into());}
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_remote_host_tools_v13(),
            SessionAuthority::Guest{guest}=>guest.enable_remote_host_tools_v13(),
            _=>Err("V13 Host observation is only a network capability".into()),
        }
    }
    /// Explicit matching-build V14 only. Actual typed owner or validated
    /// Guest selection must additionally prove that industry is selected.
    /// No default or legacy connection receives a new packet.
    pub(crate) fn enable_industry_view_v14(&mut self)->Result<(),String>{
        if self.industry_view_enabled||self.authority_started||self.fault.is_some()
            ||!self.compact_extended_network_selected()
            ||self.story_wire_identity.as_ref().is_none_or(|i|!i.world_time_enabled()){
            return Err("V14 needs an unstarted actual compact Extended network world".into());
        }
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_industry_view_v14()?,
            SessionAuthority::Guest{guest}=>guest.enable_industry_view_v14()?,
            _=>return Err("V14 only supports the real network owner/reader".into()),
        }
        self.industry_view_enabled=true;Ok(())
    }
    /// Explicit matching-build mandatory V15; native typed selected owner
    /// controls installation. Historical and optional V14 scopes unchanged.
    pub(crate) fn enable_industry_topology_v15(&mut self)->Result<(),String>{
        if self.fault.is_some()||!self.compact_extended_network_selected()
            ||self.story_wire_identity.as_ref().is_none_or(|i|!i.world_time_enabled()||!i.industry_topology_v15()){
            return Err("V15 needs actual immutable selected compact topology profile".into());
        }
        // Explicit typed factory already enables it; repeated requests on
        // that exact profile are reads, never a new network selection.
        if self.industry_topology_enabled{return Ok(());}
        if self.authority_started{return Err("V15 topology must be installed before actual network polling".into());}
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.enable_industry_topology_v15()?,
            SessionAuthority::Guest{guest}=>guest.enable_industry_topology_v15()?,
            _=>return Err("V15 requires actual network role".into()),
        }
        self.industry_topology_enabled=true;Ok(())
    }
    pub(crate) fn industry_topology_selected(&self)->bool{
        self.industry_topology_enabled&&self.compact_extended_network_selected()
            &&self.story_wire_identity.as_ref().is_some_and(ExtendedProfileIdentity::industry_topology_v15)
    }
    pub(crate) fn industry_topology_wire_error(&self)->Option<&str>{self.industry_topology_wire_error.as_deref()}
    pub(crate) fn note_industry_topology_wire_error(&mut self,error:Option<String>){self.industry_topology_wire_error=error;}
    /// Actual Host socket's active peer, not the Guest-only session getter
    /// or speculative presence. Until a dynamic barrier exists, freeze new
    /// physical building and revealed-field topology throughout peer life.
    pub(crate) fn host_industry_topology_locked(&self)->bool{
        self.industry_topology_enabled&&matches!(&self.authority,SessionAuthority::Host{host,..} if host.industry_topology_locked())
    }
    pub(crate) fn paged_ground_selected(&self)->bool{
        self.story_wire_identity.as_ref().is_some_and(ExtendedProfileIdentity::paged_ground_selected)
    }
    pub(crate) fn topology_mutation_supported(&self)->bool{
        self.paged_ground_selected()&&!self.local_split_selected()&&self.hd_combined_generator_network_terms().is_some()
            &&self.role()==SessionRole::Host&&!self.hd_network_quarantined()&&self.fault.is_none()
    }
    pub(crate) fn topology_mutation_pending(&self)->bool{self.topology_mutation.is_some()}
    pub(crate) fn topology_mutation_claimed(&self,target:TopologyMutationTarget)->bool{
        self.topology_mutation.is_some_and(|l|l.target==target&&l.claimed)
    }
    /// A price/placement quote changes no ledger or physical topology. Old
    /// V17/V19 remain locked; new paged V19 permits current exact Host quote.
    pub(crate) fn topology_mutation_quote_allowed(&self)->bool{
        if !self.host_industry_topology_locked(){return self.topology_mutation.is_none();}
        self.topology_mutation_supported()&&(self.host_industry_topology_binding().is_some_and(|b|self.host_industry_topology_control_ready(b))
            ||self.topology_mutation.is_some_and(|l|self.topology_mutation_progress(l.target)==Ok(MutationProgress::Ready)))
    }
    pub(crate) fn begin_topology_mutation(&mut self,target:TopologyMutationTarget)->Result<MutationProgress,String>{
        if matches!(target,TopologyMutationTarget::Station(_)){return Err("paid Station wing needs active-peer mirror proof; disconnect peer first".into());}
        if self.topology_mutation.is_some(){return self.topology_mutation_progress(target);}
        if !self.topology_mutation_supported()||self.hd_combined_station_rebind_pending().is_some(){return Err("selected mutable topology not ready".into());}
        let binding=self.host_industry_topology_binding().ok_or("actual mutation peer no longer present")?;
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("actual Host required for mutation".into());};
        let request=host.begin_hd_combined_quiesce(binding)?;
        self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);
        self.industry_topology_lease=Arc::new(());
        self.topology_mutation=Some(TopologyMutationLease{target,binding,request,claimed:false});
        Ok(MutationProgress::Waiting)
    }
    pub(crate) fn topology_mutation_progress(&self,target:TopologyMutationTarget)->Result<MutationProgress,String>{
        let l=self.topology_mutation.ok_or("actual mutation request missing")?;
        if l.target!=target||l.claimed||!self.topology_mutation_supported(){return Err("stale/foreign or already consumed mutation request".into());}
        let SessionAuthority::Host{host,..}=&self.authority else{return Err("actual Host required for mutation".into());};
        let Some((binding,q,acked))=host.hd_combined_quiesce()else{return Err("mutation peer disconnected or source retired".into());};
        if (binding,q)!=(l.binding,l.request){return Err("foreign current mutation acknowledgement".into());}
        Ok(if acked{MutationProgress::Ready}else{MutationProgress::Waiting})
    }
    /// Called only by the actual canonical owner after full physical and
    /// financial revalidation. Returns false for the existing no-peer route.
    /// A disconnected previously pending command is never silently admitted.
    pub(crate) fn claim_topology_mutation(&mut self,target:TopologyMutationTarget)->Result<bool,String>{
        if !self.host_industry_topology_locked()&&self.topology_mutation.is_none(){return Ok(false);}
        if self.extended_active_frame.is_none()||self.topology_mutation_progress(target)?!=MutationProgress::Ready{return Err("mutation ACK/current authority frame missing".into());}
        let lease=self.topology_mutation.as_mut().expect("validated mutation request");lease.claimed=true;Ok(true)
    }
    pub(crate) fn complete_topology_mutation(&mut self,target:TopologyMutationTarget)->Result<(),String>{
        let l=self.topology_mutation.ok_or("claimed mutation missing")?;
        if l.target!=target||!l.claimed{return Err("foreign unclaimed mutation completion".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("actual Host required for mutation completion".into());};
        host.finish_hd_combined_quiesce(l.binding,l.request,true)?;self.topology_mutation=None;Ok(())
    }
    pub(crate) fn cancel_topology_mutation(&mut self,target:TopologyMutationTarget)->Result<(),String>{
        let Some(l)=self.topology_mutation else{return Ok(());};
        if l.target!=target||l.claimed{return Err("foreign or already claimed mutation cancellation".into());}
        if let SessionAuthority::Host{host,..}=&mut self.authority{
            if host.hd_combined_quiesce().is_some_and(|(b,q,_)|(b,q)==(l.binding,l.request)){
                host.finish_hd_combined_quiesce(l.binding,l.request,false)?;
            }
        }
        self.topology_mutation=None;Ok(())
    }
    pub(crate) fn guest_topology_quiesce(&self)->Option<(SessionBinding,crate::transport::HdCombinedQuiesce,bool)>{
        if !self.paged_ground_selected()||self.hd_combined_generator_network_terms().is_none(){return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};guest.hd_combined_guest_quiesce()
    }
    /// Native combined scene coordinator calls after actual retraction of
    /// station/industry/robot roots and local input/camera grants. No packet
    /// or speculative UI command can invoke this lower acknowledgement.
    pub(crate) fn ack_guest_topology_quiesce(&mut self,b:SessionBinding,q:crate::transport::HdCombinedQuiesce)->Result<bool,String>{
        if self.guest_topology_quiesce().is_none_or(|(expected,current,_)|(expected,current)!=(b,q))
            ||self.guest_industry_topology_control_ready()||self.fault.is_some()||self.extended_active_frame.is_some(){return Err("foreign or live native mutation acknowledgement".into());}
        self.industry_topology_lease=Arc::new(());self.guest_hd_dynamic_native=None;
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("actual Guest required for mutation ACK".into());};
        guest.ack_hd_combined_guest_quiesce(b,q)
    }
    pub(crate) fn host_industry_topology_binding(&self)->Option<SessionBinding>{
        if !self.industry_topology_enabled||self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.industry_topology_active_binding(),_=>None}
    }
    pub(crate) fn host_industry_topology_control_ready(&self,binding:SessionBinding)->bool{
        !self.industry_topology_enabled||matches!(&self.authority,SessionAuthority::Host{host,..}
            if self.fault.is_none()&&host.industry_topology_control_ready(binding))
    }
    pub(crate) fn guest_industry_topology_control_ready(&self)->bool{
        let base=!self.industry_topology_enabled||matches!(&self.authority,SessionAuthority::Guest{guest}
            if self.fault.is_none()&&guest.industry_topology_control_ready());
        if !base||self.hd_combined_network_terms().is_none(){return base;}
        let Some((b,lease,f))=self.guest_hd_dynamic_native.as_ref()else{return false;};
        self.guest_hd_combined_dynamic_current().is_some_and(|p|p.binding()==*b&&p.frontier()==*f&&Arc::ptr_eq(lease,&self.industry_topology_lease))
    }
    /// Distinct combined mandatory reliable challenge. A Host must first
    /// have its eventual actual native activation; this source phase has no
    /// activation producer. A Guest can stage the offer while quarantined.
    pub(crate) fn host_hd_combined_topology_offer_needed(&self)->Option<SessionBinding>{
        self.hd_combined_network_terms()?;
        if !self.industry_topology_enabled||self.fault.is_some()||self.hd_network_quarantined()||self.extended_active_frame.is_some()
            ||self.confirmed_world_time().is_none(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.hd_combined_topology_offer_needed(),_=>None}
    }
    pub(crate) fn offered_host_hd_combined_topology(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        self.hd_combined_network_terms()?;
        if self.fault.is_some()||self.extended_active_frame.is_some(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.offered_hd_combined_topology(),_=>None}
    }
    pub(crate) fn pending_host_hd_combined_topology_ack(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        self.offered_host_hd_combined_topology()?;
        match &self.authority{SessionAuthority::Host{host,..}=>host.pending_hd_combined_topology_ack(),_=>None}
    }
    /// LAN: actual remote ACK. Split: same-world offer still awaiting
    /// the actual native station/industry/dynamic proof, NOT an ACK.
    pub(crate) fn host_hd_combined_native_request(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        if self.local_split_selected(){
            let(b,c)=self.offered_host_hd_combined_topology()?;
            (!self.host_industry_topology_control_ready(b)).then_some((b,c))
        }else{self.pending_host_hd_combined_topology_ack()}
    }
    pub(crate) fn confirm_local_split_topology(&mut self,b:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge,
        dynamic:crate::transport::HdCombinedDynamicFrontier)->Result<(),String>{
        if !self.local_split_selected()||self.host_hd_combined_native_request()!=Some((b,c))||self.extended_active_frame.is_some(){
            return Err("foreign current local native topology proof".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("local split requires Host".into());};
        host.confirm_local_split_topology(b,c,dynamic)
    }
    pub(crate) fn publish_host_hd_combined_topology_offer(&mut self,binding:SessionBinding,source:u64,clock:WorldTimeSnapshot,
        revision:u64,stamp:u64,station:crate::transport::CombinedStationRead,industry:Vec<u8>)->Result<bool,String>{
        if self.host_hd_combined_topology_offer_needed()!=Some(binding)||self.extended_world_identity()!=Some(binding.world)
            ||self.source_sequence()!=Some(source)||self.confirmed_world_time()!=Some(clock){return Err("combined topology needs exact closed current Host Frost/time".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("combined topology requires actual Host".into());};
        host.publish_world_time(clock,true)?;
        host.publish_hd_combined_topology_offer(binding,source,clock.confirmed_frame,revision,stamp,station,industry)
    }
    pub(crate) fn publish_host_hd_combined_dynamic(&mut self,frame:crate::transport::HdCombinedDynamicFrame)->Result<bool,String>{
        let f=frame.frontier();let b=frame.binding();let clock=frame.clock();
        if self.hd_combined_network_terms().is_none()||self.offered_host_hd_combined_topology()!=Some((b,f.challenge))
            ||self.source_sequence()!=Some(f.source)||self.confirmed_world_time()!=Some(clock)||self.extended_active_frame.is_some(){
            return Err("foreign actual current closed combined Host dynamic frame".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("actual Host required for combined dynamic source".into());};
        host.publish_world_time(clock,true)?;host.publish_hd_combined_dynamic(frame)
    }
    pub(crate) fn host_hd_combined_dynamic_current_sent(&self)->Option<&crate::transport::HdCombinedDynamicFrame>{
        self.hd_combined_network_terms()?;
        let SessionAuthority::Host{host,..}=&self.authority else{return None;};let p=host.hd_combined_dynamic_current_sent()?;
        (self.extended_active_frame.is_none()&&self.source_sequence()==Some(p.frontier().source)&&self.confirmed_world_time()==Some(p.clock())).then_some(p)
    }
    pub(crate) fn host_hd_combined_dynamic_acknowledged(&self,b:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge)->bool{
        self.offered_host_hd_combined_topology()==Some((b,c))&&matches!(&self.authority,SessionAuthority::Host{host,..} if host.hd_combined_dynamic_acknowledged(b,c))
    }
    pub(crate) fn grant_host_hd_combined_topology(&mut self,binding:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge,
        source:u64,clock:WorldTimeSnapshot,revision:u64,stamp:u64)->Result<bool,String>{
        if self.hd_combined_network_terms().is_none()||self.pending_host_hd_combined_topology_ack()!=Some((binding,c))
            ||!self.host_hd_combined_dynamic_acknowledged(binding,c)
            ||self.host_hd_combined_dynamic_current_sent().is_none_or(|p|p.binding()!=binding||p.frontier().challenge!=c)
            ||self.extended_world_identity()!=Some(binding.world)||self.source_sequence()!=Some(source)||self.confirmed_world_time()!=Some(clock)
            ||revision!=c.industry_revision||stamp!=c.static_stamp{return Err("combined HD Grant lacks exact current closed Host proof".into());}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("combined HD Grant requires actual Host".into());};
        host.grant_hd_combined_topology(binding,c,revision,stamp)
    }
    pub(crate) fn revoke_host_hd_combined_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        if self.hd_combined_network_terms().is_none()||self.host_industry_topology_binding()!=Some(binding){return Err("foreign current combined Host revoke".into());}
        self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("combined topology revoke requires actual Host".into());};
        host.revoke_hd_combined_topology(binding)
    }
    pub(crate) fn guest_hd_combined_topology_frontier(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge,u64,WorldTimeSnapshot,Arc<()>)>{
        self.hd_combined_network_terms()?;
        if self.fault.is_some()||self.hd_network_guest_recovering()||!self.industry_topology_enabled{return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};
        let(b,c)=guest.hd_combined_topology_challenge()?;
        if self.guest_binding!=Some(b)||self.extended_world_identity()!=Some(b.world){return None;}
        let source=guest.sequence()?;let clock=self.confirmed_world_time()?;
        if source<c.source||clock.confirmed_frame<c.frame{return None;}
        Some((b,c,source,clock,self.industry_topology_lease.clone()))
    }
    pub(crate) fn take_guest_hd_combined_topology_offer(&mut self)->Option<crate::transport::HdCombinedTopologyOffer>{
        self.guest_hd_combined_topology_frontier()?;
        let SessionAuthority::Guest{guest}=&mut self.authority else{return None;};
        guest.take_hd_combined_topology_offer()
    }
    pub(crate) fn guest_hd_combined_dynamic_current(&self)->Option<&crate::transport::HdCombinedDynamicFrame>{
        let(b,c,source,clock,_)=self.guest_hd_combined_topology_frontier()?;
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};let p=guest.hd_combined_dynamic_current()?;
        (p.binding()==b&&p.frontier().challenge==c&&p.frontier().source==source&&p.clock()==clock).then_some(p)
    }
    pub(crate) fn guest_hd_combined_dynamic_acknowledged(&self)->bool{
        self.guest_hd_combined_topology_frontier().is_some()
            &&matches!(&self.authority,SessionAuthority::Guest{guest} if guest.hd_combined_dynamic_acknowledged())
    }
    /// Typed native dynamic consumer only. Native original geometry proof
    /// is scoped to the exact current binding, source, full clock and lease.
    pub(crate) fn confirm_guest_hd_combined_dynamic_native(&mut self,b:SessionBinding,f:crate::transport::HdCombinedDynamicFrontier,lease:&Arc<()>)->Result<bool,String>{
        let Some((binding,c,_,_,l))=self.guest_hd_combined_topology_frontier()else{return Err("actual combined Guest dynamic lease missing".into());};
        if b!=binding||f.challenge!=c||!Arc::ptr_eq(lease,&l)||self.guest_hd_combined_dynamic_current().is_none_or(|p|p.frontier()!=f||p.binding()!=b){
            return Err("foreign/stale actual combined Guest native dynamic proof".into());}
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("actual Guest required for combined dynamic ACK".into());};
        let sent=guest.ack_hd_combined_dynamic(b,f)?;
        self.guest_hd_dynamic_native=Some((b,l,f));Ok(sent)
    }
    pub(crate) fn clear_guest_hd_combined_dynamic_native(&mut self){self.guest_hd_dynamic_native=None;}
    pub(crate) fn guest_hd_combined_topology_acknowledged(&self)->bool{
        self.guest_hd_combined_topology_frontier().is_some()
            &&matches!(&self.authority,SessionAuthority::Guest{guest} if guest.hd_combined_topology_acknowledged())
    }
    pub(crate) fn ack_guest_hd_combined_topology(&mut self,binding:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge,
        source:u64,clock:WorldTimeSnapshot,lease:&Arc<()>)->Result<bool,String>{
        let Some((b,current,s,t,l))=self.guest_hd_combined_topology_frontier()else{return Err("actual combined Guest challenge unavailable".into());};
        if (b,current,s,t)!=(binding,c,source,clock)||!Arc::ptr_eq(&l,lease){return Err("foreign/stale actual combined Guest native proof".into());}
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("combined HD ACK requires actual Guest".into());};
        guest.ack_hd_combined_topology(binding,c)
    }
    pub(crate) fn revoke_guest_hd_combined_topology(&mut self)->Result<bool,String>{
        if self.hd_combined_network_terms().is_none(){return Err("foreign combined Guest revoke".into());}
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("combined topology revoke requires actual Guest".into());};
        self.industry_topology_lease=Arc::new(());self.guest_hd_dynamic_native=None;guest.revoke_hd_combined_topology()
    }
    // No raw V17 ACK/grant seam. A distinct actual native physical and
    // dynamic readiness witness must be implemented before either exists.
    pub(crate) fn host_industry_topology_offer_needed(&self)->Option<SessionBinding>{
        if !self.industry_topology_enabled||self.fault.is_some()||self.extended_active_frame.is_some()
            ||!self.compact_extended_network_selected()||self.confirmed_world_time().is_none(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.industry_topology_offer_needed(),_=>None}
    }
    pub(crate) fn publish_host_industry_topology_offer(&mut self,binding:SessionBinding,source:u64,clock:WorldTimeSnapshot,
        stamp:u64,body:Vec<u8>)->Result<bool,String>{
        if self.host_industry_topology_offer_needed()!=Some(binding)||self.extended_world_identity()!=Some(binding.world)
            ||self.confirmed_world_time()!=Some(clock)||self.source_sequence()!=Some(source){
            return Err("industry topology offer needs actual closed current Host Frost/time".into());
        }
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("industry topology offer requires actual Host".into());};
        // Actual same existing V5 confirmed clock, no second timer.
        host.publish_world_time(clock,true)?;
        host.publish_industry_topology_offer(binding,stamp,body)
    }
    pub(crate) fn pending_host_industry_topology_ack(&self)->Option<(SessionBinding,crate::transport::IndustryTopologyChallenge)>{
        if !self.industry_topology_enabled||self.fault.is_some()||self.extended_active_frame.is_some()
            ||!self.compact_extended_network_selected(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.pending_industry_topology_ack(),_=>None}
    }
    /// Only actual typed native Host proof wrapper should call this raw
    /// adapter seam. Exact current owner Frost/time and outstanding ACK
    /// are rechecked again; no authority granted by V14 observations.
    pub(crate) fn grant_host_industry_topology(&mut self,binding:SessionBinding,c:crate::transport::IndustryTopologyChallenge,
        current_source:u64,clock:WorldTimeSnapshot,current_revision:u64,current_stamp:u64)->Result<bool,String>{
        // Old V15 structural rows omit paid original Station wings and
        // actual robot/Fleet dynamic collision. Never grant them as V17.
        if self.hd_combined_network_terms().is_some(){return Err("combined HD topology proof not yet installed".into());}
        if self.pending_host_industry_topology_ack()!=Some((binding,c))
            ||self.extended_world_identity()!=Some(binding.world)||self.source_sequence()!=Some(current_source)
            ||self.confirmed_world_time()!=Some(clock){
            return Err("industry topology grant lacks exact current closed Host proof".into());
        }
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("industry topology grant requires actual Host".into());};
        host.grant_industry_topology(binding,c,current_revision,current_stamp)
    }
    pub(crate) fn revoke_host_industry_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        if !self.industry_topology_enabled{return Ok(false);}
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("industry topology revoke requires Host".into());};
        if host.industry_topology_active_binding()!=Some(binding){return Err("foreign current topology binding".into());}
        // Stop accepted-but-not-resolved configured guest effects at the
        // same real owner. The next controller tick neutralizes movement.
        self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);
        host.revoke_industry_topology(binding)
    }
    /// Exact captured challenge plus actual now-current Guest Frost/time
    /// and presentation lifetime. Source can advance monotonically while
    /// preparing frozen rows; never derived from V14 panel state.
    pub(crate) fn guest_industry_topology_frontier(&self)
        ->Option<(SessionBinding,crate::transport::IndustryTopologyChallenge,u64,WorldTimeSnapshot,Arc<()>)>{
        if !self.industry_topology_enabled||self.fault.is_some()||!self.compact_extended_network_selected(){return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};
        let(binding,c)=guest.industry_topology_challenge()?;
        if self.guest_binding!=Some(binding)||self.extended_world_identity()!=Some(binding.world){return None;}
        let source=guest.sequence()?;let clock=self.confirmed_world_time()?;
        if source<c.source||clock.confirmed_frame<c.frame{return None;}
        Some((binding,c,source,clock,self.industry_topology_lease.clone()))
    }
    /// Current exact sent ACK can exist before a Grant is received. A real
    /// native presentation reset must revoke that already-ACKed challenge
    /// immediately rather than wait for the possible next-poll Grant.
    pub(crate) fn guest_industry_topology_acknowledged(&self)->bool{
        self.guest_industry_topology_frontier().is_some()
            &&matches!(&self.authority,SessionAuthority::Guest{guest} if guest.industry_topology_acknowledged())
    }
    pub(crate) fn take_guest_industry_topology_offer(&mut self)->Option<crate::transport::IndustryTopologyOffer>{
        self.guest_industry_topology_frontier()?;
        let SessionAuthority::Guest{guest}=&mut self.authority else{return None;};
        guest.take_industry_topology_offer()
    }
    /// Only actual typed native Guest root/collider proof wrapper calls
    /// this seam, immediately in its exact current authenticated lifetime.
    pub(crate) fn ack_guest_industry_topology(&mut self,binding:SessionBinding,c:crate::transport::IndustryTopologyChallenge,
        current_source:u64,clock:WorldTimeSnapshot,lease:&Arc<()>)->Result<bool,String>{
        if self.hd_combined_network_terms().is_some(){return Err("combined HD topology proof not yet installed".into());}
        let Some((b,current,source,time,l))=self.guest_industry_topology_frontier()else{
            return Err("current Guest topology challenge unavailable".into());};
        if b!=binding||current!=c||source!=current_source||time!=clock||!Arc::ptr_eq(&l,lease){
            return Err("foreign/stale actual native Guest topology proof".into());
        }
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("industry topology ACK requires actual Guest".into());};
        guest.ack_industry_topology(binding,c)
    }
    pub(crate) fn revoke_guest_industry_topology(&mut self)->Result<bool,String>{
        if self.hd_combined_network_terms().is_some(){return Err("use exact combined Guest topology revoke".into());}
        if !self.industry_topology_enabled{return Ok(false);}
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("industry topology revoke requires actual Guest".into());};
        self.industry_topology_lease=Arc::new(());
        guest.revoke_industry_topology()
    }
    pub(crate) fn industry_view_wire_error(&self)->Option<&str>{self.industry_view_wire_error.as_deref()}
    pub(crate) fn note_industry_view_wire_error(&mut self,error:Option<String>){self.industry_view_wire_error=error;}
    pub(crate) fn take_host_industry_view_request(&mut self)->Option<SessionBinding>{
        if !self.industry_view_enabled||self.fault.is_some()||self.extended_active_frame.is_some()
            ||!self.compact_extended_network_selected()||self.confirmed_world_time().is_none(){return None;}
        match &mut self.authority{
            SessionAuthority::Host{host,..}=>host.take_industry_view_request(),
            _=>None,
        }
    }
    /// Real closed-frame owner publication only. Recheck exact source,
    /// actual single confirmed world clock and existing binding before
    /// handing the bounded body to the lower authenticated V14 lane.
    pub(crate) fn send_host_industry_view(&mut self,binding:SessionBinding,source:u64,clock:WorldTimeSnapshot,body:Vec<u8>)->Result<bool,String>{
        if !self.industry_view_enabled||self.fault.is_some()||self.extended_active_frame.is_some()
            ||!self.compact_extended_network_selected()||self.extended_world_identity()!=Some(binding.world)
            ||self.confirmed_world_time()!=Some(clock)||self.source_sequence()!=Some(source){
            return Err("industry reply needs actual current closed owner Frost/WorldTime".into());
        }
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("industry reply requires actual Host".into());};
        // If this clock is already queued, force is harmless. If its slot
        // is congested, the lower lane refuses the mismatched sent clock.
        host.publish_world_time(clock,true)?;
        host.send_industry_view(binding,body)
    }
    /// No industry domain or second Guest authority here. Return only the
    /// real exact current authenticated Frost+clock witness and an opaque
    /// in-process presentation lifetime, renewed on each actual recovery.
    pub(crate) fn guest_industry_frontier(&self)->Option<(SessionBinding,u64,WorldTimeSnapshot,Arc<()>)>{
        if !self.industry_view_enabled||self.fault.is_some()||!self.compact_extended_network_selected(){return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};
        let binding=guest.industry_view_binding()?;
        if self.guest_binding!=Some(binding)||self.extended_world_identity()!=Some(binding.world){return None;}
        Some((binding,guest.sequence()?,self.confirmed_world_time()?,self.industry_view_lease.clone()))
    }
    pub(crate) fn request_guest_industry_view(&mut self)->Result<bool,String>{
        if self.guest_industry_frontier().is_none(){return Ok(false);}
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Ok(false);};
        guest.request_industry_view()
    }
    pub(crate) fn take_guest_industry_view(&mut self)->Option<crate::transport::IndustryViewPacket>{
        self.guest_industry_frontier()?;
        let SessionAuthority::Guest{guest}=&mut self.authority else{return None;};
        guest.take_industry_view()
    }
    pub(crate) fn remote_host_tools_v13_status(&self)->(bool,bool,bool){
        match &self.authority{SessionAuthority::Guest{guest}=>(guest.remote_host_tools_opted(),self.fault.is_none()&&guest.remote_host_tools_ready(),guest.remote_host_tools_unsupported()),_ =>(false,false,false)}
    }
    /// Actual current authenticated Host selection; no sticky equipment after
    /// disconnect/rejoin, expired read or missing canonical object scene.
    pub(crate) fn remote_host_tool_stamp(&self)->Option<(SessionBinding,RemoteHostToolStamp)>{
        if self.fault.is_some(){return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};
        let(binding,stamp)=guest.remote_host_tool_stamp()?;
        if self.guest_binding!=Some(binding)||self.guest_objects.as_ref()?.current(guest,self.guest_binding)?.read().is_none(){return None;}
        Some((binding,stamp))
    }
    pub(crate) fn host_guest_configured_equipment(&self,binding:SessionBinding)->Option<GuestEquipment>{
        if self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.guest_configured_equipment(binding),_=>None}
    }
    pub(crate) fn guest_equipment_v10_status(&self)->(bool,bool,bool){
        match &self.authority{SessionAuthority::Guest{guest} if guest.guest_configured_equipment_opted()=>(true,guest.guest_equipment_snapshot().is_some(),guest.guest_equipment_unsupported()),_ =>(false,false,false)}
    }
    pub(crate) fn confirmed_guest_configured_clock(&self)->Option<ConfiguredClock>{
        if self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.confirmed_configured_clock(),_=>None}
    }
    pub(crate) fn host_guest_equipment(&self,binding:SessionBinding)->Option<GuestEquipment>{
        if self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Host{host,..}=>host.guest_equipment(binding),_=>None}
    }
    /// Genuine bounded last-confirmed Host catalogue/wallet read, not a local
    /// wallet or a promise that later priced actions will succeed.
    pub(crate) fn guest_equipment_snapshot(&self)->Option<&EquipmentSnapshot>{
        if self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.guest_equipment_snapshot(),_=>None}
    }
    pub(crate) fn guest_equipment_pending(&self)->Option<EquipmentOrder>{
        match &self.authority{SessionAuthority::Guest{guest}=>guest.guest_equipment_pending(),_=>None}
    }
    pub(crate) fn guest_equipment_v9_status(&self)->(bool,bool,bool){
        match &self.authority{SessionAuthority::Guest{guest}=>(guest.guest_equipment_opted(),guest.guest_equipment_snapshot().is_some(),guest.guest_equipment_unsupported()),_ =>(false,false,false)}
    }
    pub(crate) fn configured_heat_capability(&self)->bool{self.extended_configured_heat}
    /// Preflight the paid rank's future effect on the actual one economy
    /// before the synchronous checkout. A factor-changing purchase cannot
    /// alter an already accepted configured pulse in flight; activation-only
    /// presentation has no Pending token and does not block this boundary.
    pub(crate) fn validate_extended_research_heat(&self,world:WorldIdentity,factors:ResearchHeatFactors)->Result<(),String>{
        if self.extended_authority!=Some(world)||!self.extended_research||self.fault.is_some()||self.role()==SessionRole::Guest {
            return Err("foreign/faulted/read-only research effect authority".into());
        }
        let economy=self.economy().ok_or("missing actual research wallet")?;
        economy.validate_research_heat_factors(factors)?;
        if factors!=economy.research_heat_factors()&&(self.solo_configured.pending_count()>0
            ||self.host_configured.queue.pending_count()>0||!self.host_configured.tokens.is_empty()||!self.host_configured.ready.is_empty()) {
            return Err("wait for already accepted configured heat before changing research terms".into());
        }
        Ok(())
    }
    /// The native typed rank owner calls only after actual confirmed payment
    /// or complete detached restoration. No second area, cost, clock, rank
    /// or wallet operation; the existing cadence uses the new terms next.
    pub(crate) fn install_extended_research_heat(&mut self,world:WorldIdentity,factors:ResearchHeatFactors)->Result<(),String>{
        self.validate_extended_research_heat(world,factors)?;
        match &mut self.authority{
            SessionAuthority::Solo{economy,..}=>economy.install_research_heat_factors(factors),
            SessionAuthority::Host{host,..}=>host.install_research_heat_factors(world,factors),
            SessionAuthority::Guest{..}=>Err("guest cannot install research effect".into()),
        }
    }
    pub(crate) fn with_extended_capture<T>(&self,layout:&ForestLayout,
        f:impl FnOnce(&CheckpointContext<'_>,&FrostSurface,&ForestEconomy,&GlobalStoryAdapter,
            ExtendedReplicaCapture<'_>,&GlobalObjectMarks,WorldIdentity,Option<&GlobalWorldTime>)->Result<T,String>,
    )->Result<T,String>{
        let world=self.extended_authority.ok_or("legacy session has no schema-3 authority")?;
        if self.hd_network_quarantined(){return Err("selected original HD network scene is still quarantined".into());}
        if self.fault.is_some() || self.extended_active_frame.is_some()
            || self.solo_configured.pending_count()>0 || !self.host_configured.tokens.is_empty(){
            return Err("schema-3 capture blocked after fault, open authority frame or pending accepted effect".into());
        }
        let ctx=self.checkpoint_context(layout);
        let time=self.world_time.as_ref().map(|(_,t)|t);
        match &self.authority {
            SessionAuthority::Solo{frost,economy,story,marks}=>f(&ctx,frost,economy,story,ExtendedReplicaCapture::Solo,marks,world,time),
            SessionAuthority::Host{host,story,marks}=>{
                if self.compact_extended_network_selected(){
                    let actual=host.compact_authority().ok_or("missing actual compact extended Host authority")?;
                    f(&ctx,host.surface(),host.economy(),story,ExtendedReplicaCapture::CompactHost(actual),marks,world,time)
                }else{
                    if host.compact_authority().is_some(){return Err("foreign compact Host cannot capture legacy extended core".into());}
                    let snapshot=host.snapshot();
                    f(&ctx,host.surface(),host.economy(),story,ExtendedReplicaCapture::LegacyHost(&snapshot),marks,world,time)
                }
            },
            SessionAuthority::Guest{..}=>Err("read-only guest cannot capture extended owner".into()),
        }
    }
    /// Narrow debit-only borrow; typed outer ledger validates and commits
    /// its own unique existing order. No area/payment authority escapes.
    pub(crate) fn with_extended_wallet<T>(&mut self,world:WorldIdentity,
        f:impl FnOnce(&mut ExternalWalletDebit<'_>)->Result<T,String>,
    )->Result<T,String>{
        if self.extended_authority!=Some(world)||self.fault.is_some()||self.hd_network_quarantined(){return Err("foreign/faulted/quarantined extended checkout".into());}
        let before=self.economy().ok_or("guest cannot debit extended wallet")?.persistence_terms().2;
        let result=match &mut self.authority {
            SessionAuthority::Solo{economy,..}=>{let mut wallet=ExternalWalletDebit::new(economy,world)?;f(&mut wallet)},
            SessionAuthority::Host{host,..}=>host.with_extended_wallet(f),
            SessionAuthority::Guest{..}=>return Err("guest cannot debit extended wallet".into()),
        };
        let after=self.economy().ok_or("missing extended wallet")?.persistence_terms().2;
        if after.to_bits()!=before.to_bits(){
            if result.is_err(){self.fault=Some("typed checkout failed after actual debit".into());return result;}
            self.confirm_external_event()?;
        }
        result
    }
    /// Off-tick successful canonical transaction shares the current actual
    /// owner frame if one exists. If idle/zero-dt, it confirms one new serial
    /// with zero elapsed phase; never a second positive time step.
    fn confirm_external_event(&mut self)->Result<(),String>{
        if self.extended_active_frame.is_some(){return Ok(());}
        if let Some((_,time))=&mut self.world_time {
            match time.next_frame().and_then(|frame|time.advance_confirmed(frame,0.0)){
                Ok(frame)=>self.extended_active_frame=Some(frame),
                Err(e)=>{self.fault=Some(format!("external frame post-transaction confirmation: {e}"));return Err(e.into());}
            }
        }
        Ok(())
    }
    /// One actual movement/receipt frame already confirmed by this owner.
    pub(crate) fn extended_active_frame(&self)->Option<ConfirmedWorldFrame>{self.extended_active_frame}
    /// Native extended owner MUST close the exact active serial after all
    /// synchronous Fleet/Robot/Industry/Stats work of this confirmed frame.
    /// A stale/double close cannot open or move time, and external work after
    /// close has no positive authority capability until another actual tick.
    pub(crate) fn end_extended_frame(&mut self,world:WorldIdentity,confirmed_frame:u64)->Result<(),String>{
        if self.extended_authority!=Some(world)||self.extended_active_frame.map(|f|f.frame)!=Some(confirmed_frame){
            return Err("foreign/stale or already closed extended owner frame".into());
        }
        self.extended_active_frame=None;
        self.external_robot_orders.clear();
        Ok(())
    }
    fn require_external_frame(&self,world:WorldIdentity)->Result<ConfirmedWorldFrame,String>{
        if self.extended_authority!=Some(world)||self.fault.is_some()||self.role()==SessionRole::Guest {
            return Err("foreign/faulted/read-only external action".into());
        }
        self.extended_active_frame.filter(|f|f.simulated_dt_s>0.0).ok_or("external restoration requires current actual positive owner frame".into())
    }
    /// One consumed local offer, one actual paid/zero-area receipt. Story and
    /// native history observe paired pre-image and actual after-state before
    /// another operation touches the same tile. No second FrostSurface, wallet,
    /// cooldown or independent heat tick. Observer failure is fatal *after*
    /// returning the actual accepted receipt; never roll back/replay it.
    pub(crate) fn apply_external_ground<T:ConsumedLocalGroundOffer>(
        &mut self,world:WorldIdentity,offer:T,
        observe:impl FnOnce(ExternalGroundRead<'_>)->Result<(),String>,
    )->Result<ExternalGroundReceipt,String>{
        let frame=self.require_external_frame(world)?;
        let (cause,center,radius,budget)=offer.into_ground_terms();
        if !center.is_finite()||(center.length_squared()-1.0).abs()>1e-6
            ||!radius.is_finite()||radius<=0.||!budget.is_finite()||budget<=0. {
            return Err("invalid consumed external ground terms".into());
        }
        if let ExternalGroundCause::Automation{tick,robot,..}=cause {
            // RobotId(0) and JobId(0) are real first identities.
            if tick!=frame.frame||self.external_robot_orders.len()>=64
                ||!self.external_robot_orders.insert(robot) {
                return Err("stale or repeated consumed automation order".into());
            }
        }
        let mut observer_fault=None;
        let mut observe=Some(observe);
        let result=match &mut self.authority {
            SessionAuthority::Solo{frost,economy,story,..}=>{
                let before_balance=economy.balance();
                let sequence=story.next_source_sequence().map_err(|e|e.to_string())?;
                let (delta,before)=frost.apply_budgeted_disc_with_before(center,radius,budget)?;
                economy.record_area(delta.newly_thawed_m2);
                let paid=economy.area();
                let credited_euros=economy.balance()-before_balance;
                if let Err(e)=story.accept_host_delta_with_frontier(sequence,frost,&delta,&before,paid){observer_fault=Some(e.to_string());}
                if let Err(e)=observe.take().expect("one external observer")(ExternalGroundRead{sequence,cause,after:frost,delta:&delta,before:&before,paid_after_m2:paid,credited_euros}){
                    if observer_fault.is_none(){observer_fault=Some(e);}
                }
                Ok(ExternalGroundReceipt{sequence,cause,credited_euros,authority_fault:None,delta:ExternalGroundDelta::Solo(delta)})
            },
            SessionAuthority::Host{host,story,..}=>{
                if story.last_source_sequence()!=host.sequence(){self.fault=Some("external host/story frontier mismatch".into());return Err("external host/story frontier mismatch".into());}
                let before_balance=host.economy().balance();
                let mut credited_euros=0.;
                let action=host.commit_external_ground(center,radius,budget,|after,delta,before,economy|{
                    let sequence=delta.sequence;
                    let paid=economy.area();
                    credited_euros=economy.balance()-before_balance;
                    if let Err(e)=story.accept_host_delta_with_frontier(sequence,after,&delta.frost,before,paid){observer_fault=Some(e.to_string());}
                    if let Err(e)=observe.take().expect("one external observer")(ExternalGroundRead{sequence,cause,after,delta:&delta.frost,before,paid_after_m2:paid,credited_euros}){
                        if observer_fault.is_none(){observer_fault=Some(e);}
                    }
                });
                match action {
                    Ok(action)=>{
                        let delta=action.delta.ok_or("external host accepted no canonical delta")?;
                        if story.last_source_sequence()!=host.sequence() && observer_fault.is_none(){observer_fault=Some("external host/story sequence mismatch".into());}
                        Ok(ExternalGroundReceipt{sequence:delta.sequence,cause,credited_euros,authority_fault:None,delta:ExternalGroundDelta::Host(delta)})
                    },
                    Err(e)=>Err(e),
                }
            },
            SessionAuthority::Guest{..}=>Err("read-only guest cannot accept restoration".into()),
        };
        let mut receipt=match result {
            Ok(r)=>r,
            Err(e)=>{self.fault=Some(format!("external authority transaction failed: {e}"));return Err(e);}
        };
        if let Some(e)=observer_fault {
            let fault=format!("external receipt committed before observer fault: {e}");
            self.fault=Some(fault.clone());receipt.authority_fault=Some(fault);
        }
        Ok(receipt)
    }
    /// Visual-only consumed fleet interaction follows the existing object
    /// marks owner; no ground payout or independent timer. Host marks are
    /// published from the same canonical frontier (not an invented heat packet).
    pub(crate) fn accept_extended_object(
        &mut self,authority_world:WorldIdentity,world:&World,scene:&SceneContactQuery<'_, '_>,
        frame:LocalFrame,ray:AimRay,witness:GroundWitness,radius:f32,budget:f64,
    )->Result<ObjectMarkResult,String>{
        self.require_external_frame(authority_world)?;
        let result=self.confirm_object_reachable(world,scene,frame,ray,witness,radius,budget)?;
        if result.changed {
            if let SessionAuthority::Host{host,marks,..}=&mut self.authority {
                if let Err(e)=self.host_objects.publish_current(host,marks){
                    self.object_wire_error=Some(e.clone());self.fault=Some(format!("external object publication after accepted mark: {e}"));
                }
            }
        }
        Ok(result)
    }
    /// Native selected original Homebase entrance, before its first tick.
    /// Existing checkpoint/peer constructors never arm this lease. The
    /// historic layout anchor remains the frozen world/plan identity. The
    /// native caller has already checked the actual selected owner readback.
    pub(crate) fn place_fresh_homebase_entrance(&mut self,terrain:&ForestTerrain,layout:&ForestLayout,
        plan:&NormalHomebasePlan)->Result<bool,String>{
        let Some(original_spawn)=self.fresh_homebase_entrance else{return Ok(false);};
        if self.authority_started||self.fault.is_some()||self.role()==SessionRole::Guest
            ||!plan.matches_spawn(terrain,layout,original_spawn){
            return Err("fresh Homebase entrance requires exact initial selected world and no gameplay".into());}
        let plan_bytes=plan.frozen_selection_bytes();
        if self.hd_network_scene_selection().is_some_and(|(_,bytes,_)|bytes!=plan_bytes.as_slice())
            ||self.hd_sandbox_homebase_selection().is_some_and(|bytes|bytes!=plan_bytes.as_slice()){
            return Err("fresh Homebase entrance disagrees with frozen native identity".into());}
        if self.surface().is_none_or(|f|f.stored_tiles()!=0)||self.economy().is_none_or(|e|e.area()!=0.){
            return Err("fresh Homebase entrance cannot modify a played authority".into());}
        // Spawn immediately outside the proven original access ramp, not at
        // the centre of its roof or on a fake elevated floor. The actual
        // support is installed atomically only by the native visible scene.
        // The detached support below only verifies the selected candidate.
        let mut support=WorldSupport::default();
        support.install_normal_homebase(terrain,layout,plan)?;
        let toe=*plan.access_ground().first().ok_or("selected Homebase access missing")?;
        for &ground in plan.access_ground().iter().skip(1){
            let distance=ground.distance(toe);
            if !(0.65..=4.0).contains(&distance){continue;}
            let Some(direction)=ground.try_normalize()else{continue;};
            if terrain.ground_position(direction).is_none_or(|p|p.distance(ground)>0.001){continue;}
            let heading=toe-direction*toe.dot(direction);
            let Ok(runtime)=GlobalGameplayRuntime::new(terrain,&support,direction,heading,-0.07,
                *self.runtime.settings(),self.runtime.snow_depth_m())else{continue;};
            let foot=runtime.movement().foot_body();
            if foot.distance(ground)>0.06||support.blocked(foot)
                ||runtime.standing_ground_eye_height(terrain,&support,&mut |_,_|false).is_none(){continue;}
            self.runtime=runtime;
            self.fresh_homebase_entrance=None;
            return Ok(true);
        }
        Err("selected original Homebase has no verified dry entrance body".into())
    }
    /// Dismount/recall installs one actual grounded same-planet foot runtime.
    /// Validation uses zero-dt movement-only check; no extra owner simulation,
    /// cooldown, heat or weather advancement. Native seat/camera ownership is
    /// separate; this method must not be used to fake a peer or mounted pose.
    pub(crate) fn replace_extended_foot_runtime(&mut self,world:WorldIdentity,
        mut runtime:GlobalGameplayRuntime,terrain:&ForestTerrain,support:&WorldSupport,
        mut obstacle:impl FnMut(DVec3,f64)->bool,
    )->Result<(),String>{
        if self.station_solo_pending||self.extended_authority!=Some(world)||self.fault.is_some()||self.role()==SessionRole::Guest {
            return Err("foreign/faulted extended seat exit".into());
        }
        self.validate_frame(terrain,0.0)?;
        if runtime.settings()!=self.runtime.settings()||runtime.snow_depth_m().to_bits()!=self.runtime.snow_depth_m().to_bits(){return Err("foreign foot runtime settings".into());}
        runtime.step_movement_only(terrain,support,MovementInput::default(),0.0,&mut obstacle)?;
        if runtime.standing_ground_eye_height(terrain,support,&mut obstacle).is_none(){return Err("seat exit lacks real unobstructed ground".into());}
        self.runtime=runtime;
        Ok(())
    }
    /// Extended codec reads the exact live time owner; never a reconstructed
    /// phase or a guest snapshot with an invented owner.
    pub(crate) fn extended_world_time(&self) -> Option<(WorldIdentity,&GlobalWorldTime)> {
        self.world_time.as_ref().map(|(world,time)|(*world,time))
    }
    /// Existing scene/sky/weather take this confirmed read. On a guest it is
    /// hidden until the current authenticated binding provides a valid status.
    pub fn confirmed_world_time(&self) -> Option<WorldTimeSnapshot> {
        if self.hd_network_guest_recovering(){return None;}
        if self.fault.is_some() { return None; }
        match &self.authority {
            SessionAuthority::Guest {guest} => {
                if self.world_time_wire_error.is_some() { None } else { guest.confirmed_world_time() }
            }
            _ => self.world_time.as_ref().map(|(_,time)|time.snapshot()),
        }
    }
    pub fn world_time_wire_error(&self) -> Option<&str> { self.world_time_wire_error.as_deref() }
    /// Only an explicitly extended guest opts in; the historic protocol guest
    /// remains untouched. Requested before/after Welcome and reissued on rejoin.
    pub fn enable_guest_world_time_replication(&mut self) -> Result<(), String> {
        match &mut self.authority {
            SessionAuthority::Guest {guest} => {
                self.guest_world_time_opt_in = true;
                if guest.surface().is_some() { guest.enable_world_time_replication()?; }
                Ok(())
            }
            _ => Err("only guest may request confirmed world time".into()),
        }
    }
    /// One commit after the ACTUAL successful owner simulation or accepted
    /// state/order change. Zero dt never advances phase; idle paused frames
    /// do not count as authority frames. No replay/ACK can create a serial.
    fn commit_confirmed_world_time(&mut self, tick: &mut SessionTick, other_committed: bool) {
        if self.fault.is_some() || tick.authority_fault.is_some() { return; }
        let Some((_,time)) = self.world_time.as_mut() else { return; };
        let dt = tick.movement.simulated_dt_s;
        let committed = match &tick.authority {
            SessionFrameAuthority::Solo(runtime) => !runtime.heat.receipts.is_empty()
                || runtime.shop.as_ref().and_then(|r|r.as_ref().ok()).is_some_and(|s|s.purchased),
            SessionFrameAuthority::Host {network,shop,guest_purchase_committed} => *guest_purchase_committed||network.accepted_deltas().next().is_some()
                || network.network_events.iter().any(|event| matches!(event,
                    HostEvent::Connected(_) | HostEvent::Movement{..} | HostEvent::Disconnected(_)))
                || shop.as_ref().and_then(|r|r.as_ref().ok()).is_some_and(|s|s.purchased),
            SessionFrameAuthority::Guest{..} => false,
        };
        if dt > 0.0 || committed || other_committed {
            let result = time.next_frame().and_then(|frame|time.advance_confirmed(frame,dt));
            match result {
                Ok(frame) => { self.extended_active_frame=Some(frame); tick.confirmed_world_frame = Some(frame); },
                Err(e) => {
                    let fault = format!("world time confirmation after owner frame: {e}");
                    tick.authority_fault = Some(fault.clone()); self.fault = Some(fault);
                    return;
                }
            }
        }
    }
    /// Call after existing host pose publication. Dedicated bounded time
    /// status and pose slots preserve both under a slow frame.
    /// It never advances authoritative time and may be skipped on backpressure.
    pub(crate) fn publish_confirmed_world_time_status(&mut self, force_latest:bool) {
        if self.hd_network_quarantined(){return;}
        if self.fault.is_some() { return; }
        let Some((_,time)) = self.world_time.as_ref() else { return; };
        if let SessionAuthority::Host {host,..} = &mut self.authority {
            self.world_time_wire_error = host.publish_world_time(time.snapshot(),force_latest).err();
        }
    }
    /// Explicit confirmed scene/identity loss (loading, hidden collision
    /// scene, rejoin), not a guess based on dt=0 ordinary pause. Native must
    /// call before the next scene tick when its actual readiness is lost.
    pub fn invalidate_configured_scene(&mut self){
        self.solo_configured.cancel_all("scene invalidated");
        self.host_configured.cancel_all();
        self.solo_configured.queue.reset_visual();self.host_configured.queue.reset_visual();self.host_configured.guest_visuals.clear();self.host_configured.host_visuals.clear();
    }
    fn take_configured_visual_batch(&mut self)->ConfiguredVisualBatch {
        let active=self.economy().is_some_and(ForestEconomy::configured_heat_enabled)&&self.extended_authority.is_some();
        let (reset,events,owner_now_s)=match self.role(){
            SessionRole::Solo=>self.solo_configured.queue.take_visual(),
            SessionRole::Host=>self.host_configured.queue.take_visual(),
            SessionRole::Guest=>return ConfiguredVisualBatch::default(),
        };
        // The configured notices leave only after the actual Host frame,
        // canonical story/paid receipt and object mark publication succeeded.
        let mut guest_events=Vec::new();
        if self.role()==SessionRole::Host{
            let mut notices=self.host_configured.guest_lifecycles(&events);
            let mut host_notices=self.host_configured.host_lifecycles(&events,self.extended_authority);
            if active&&self.fault.is_none(){if let SessionAuthority::Host{host,marks,..}=&mut self.authority{
                // Preserve the existing optional V10 delivery exactly. A
                // congested optical reply does not erase the local Host's
                // actual observation or cause a second lifecycle to be minted.
                for &(binding,event) in &notices{let _=host.publish_guest_configured_lifecycle(binding,event);}
                let _=host.publish_guest_configured_clock();
                // Only current authenticated selection and actual accepted
                // source/mark frontier; no stale mount after shop or rejoin.
                // The queue's existing visual capacity also bounds this read.
                let source=host.sequence();let revision=marks.revision();let world=self.extended_authority;
                notices.retain(|(binding,event)|{
                    Some(binding.world)==world&&binding.peer==crate::preview_coop::GUEST_PEER
                        &&host.guest_configured_equipment(*binding)==Some(event.launch.equipped)
                        &&event.launch.source_sequence<=source&&owner_now_s.is_some_and(|now|event.owner_now_s<=now)
                        &&match event.phase{
                            ConfiguredLifecyclePhase::Ground{source_sequence,..}=>source_sequence<=source,
                            ConfiguredLifecyclePhase::Object{source_sequence,object_revision,..}=>source_sequence<=source&&object_revision==revision,
                            _=>true,
                        }
                });
                guest_events=notices;
            }}
            // V13 direct selection read is independent of configured support;
            // real configured events use the same accepted queue and receipts.
            // No frame is published on an owner fault or from a Guest clock.
            if self.fault.is_none(){
                if let (Some(clock),SessionAuthority::Host{host,marks,..})=(self.world_time.as_ref().map(|(_,t)|t.snapshot()),&mut self.authority){
                    if !active{host_notices.clear();}
                    host_notices.retain(|event|match event{
                        RemoteHostToolEvent::Configured{owner_now_s:observed,phase,..}=>owner_now_s.is_some_and(|now|*observed<=now)
                            &&match phase{ConfiguredLifecyclePhase::Object{object_revision,..}=>*object_revision==marks.revision(),_=>true},
                        _=>false,
                    });
                    host.publish_remote_host_tools(clock.confirmed_frame,&host_notices);
                }
            }
        }
        if active {
            ConfiguredVisualBatch{world:self.extended_authority,owner_now_s,reset,events,guest_events}
        } else {ConfiguredVisualBatch::default()}
    }
    pub fn role(&self) -> SessionRole {
        match self.authority {
            SessionAuthority::Solo { .. } => SessionRole::Solo,
            SessionAuthority::Host { .. } => SessionRole::Host,
            SessionAuthority::Guest { .. } => SessionRole::Guest,
        }
    }
    pub fn profile(&self) -> &GlobalSaveProfile {
        &self.profile
    }
    pub fn runtime(&self) -> &GlobalGameplayRuntime {
        &self.runtime
    }
    pub fn camera(&self) -> CameraPose {
        self.runtime.camera()
    }
    pub fn camera_in_frame(
        &self,
        frame: LocalFrame,
    ) -> crate::global_gameplay_runtime::RenderCameraPose {
        self.runtime.camera_in_frame(frame)
    }
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    /// Guest returns None while disconnected/awaiting validated Welcome. Do
    /// not substitute a separate frozen mask to make the view look ready.
    pub fn surface(&self) -> Option<&FrostSurface> {
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority {
            SessionAuthority::Solo { frost, .. } => Some(frost),
            SessionAuthority::Host { host, .. } => Some(host.surface()),
            SessionAuthority::Guest { guest } => guest.surface(),
        }
    }
    pub fn economy(&self) -> Option<&ForestEconomy> {
        match &self.authority {
            SessionAuthority::Solo { economy, .. } => Some(economy),
            SessionAuthority::Host { host, .. } => Some(host.economy()),
            SessionAuthority::Guest { .. } => None,
        }
    }
    pub fn area_m2(&self) -> Option<f64> {
        if self.hd_network_guest_recovering(){return None;}
        if let Some(e) = self.economy() {
            Some(e.area())
        } else if let SessionAuthority::Guest { guest } = &self.authority {
            guest.area_m2()
        } else {
            None
        }
    }
    /// Legacy authority-only read. A guest never owns or mutates these marks.
    pub fn object_marks(&self) -> Option<&GlobalObjectMarks> {
        match &self.authority {
            SessionAuthority::Solo { marks, .. } | SessionAuthority::Host { marks, .. } => {
                Some(marks)
            }
            SessionAuthority::Guest { .. } => None,
        }
    }
    /// Immutable current confirmed object presentation for every role. Guest
    /// is hidden until authenticated v4 snapshot/delta passed canonical ID,
    /// revision and sequence validation; no stale/default frozen substitute.
    pub fn confirmed_object_read(&self) -> Option<&dyn ConfirmedObjectFrostRead> {
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority {
            SessionAuthority::Solo { marks, .. } | SessionAuthority::Host { marks, .. } => {
                Some(marks)
            }
            SessionAuthority::Guest { guest } => self
                .guest_objects
                .as_ref()?
                .current(guest, self.guest_binding)?
                .read(),
        }
    }
    pub fn confirmed_object_snapshot(&self) -> Option<ObjectMarkSnapshot> {
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority {
            SessionAuthority::Solo { marks, .. } | SessionAuthority::Host { marks, .. } => {
                (!marks.is_paged()).then(||marks.snapshot())
            }
            SessionAuthority::Guest { guest } => self
                .guest_objects
                .as_ref()?
                .current(guest, self.guest_binding)?
                .snapshot(),
        }
    }
    pub fn guest_object_generation(&self) -> Option<u64> {
        let SessionAuthority::Guest { guest } = &self.authority else {
            return None;
        };
        Some(
            self.guest_objects
                .as_ref()?
                .current(guest, self.guest_binding)?
                .generation(),
        )
    }
    pub fn host_object_sent_frontier(&self) -> Option<(u64, u64)> {
        let SessionAuthority::Host { host, .. } = &self.authority else {
            return None;
        };
        if self.paged_ground_selected(){self.paged_host_aux.last_objects.map(|(_,source,rev)|(source,rev))}else{host.object_sent_frontier()}
    }
    pub fn object_wire_error(&self) -> Option<&str> {
        self.object_wire_error.as_deref()
    }
    /// Explicit native opt-in using the SAME existing immutable terrain/layout
    /// Arcs (not copied/regenerated). Exact save-profile match required. Can
    /// be called before Welcome; Ready/rejoin automatically re-enables v4.
    pub fn enable_guest_object_replication(
        &mut self,
        terrain: Arc<ForestTerrain>,
        layout: Arc<ForestLayout>,
    ) -> Result<(), String> {
        let paged=self.paged_ground_selected();
        let SessionAuthority::Guest { guest } = &mut self.authority else {
            return Err("only guest may opt into object replication".into());
        };
        if self.profile.rebuild(&terrain,&layout)? != self.profile
        {
            return Err("foreign object replica world profile".into());
        }
        if self.guest_objects.is_none() {
            self.guest_objects = Some(GuestObjectState {
                terrain,
                layout,
                replica: None,paged,
            });
        }
        if let Some(binding) = self.guest_binding {
            let state = self.guest_objects.as_mut().unwrap();
            state.bind(binding)?;
            if !paged&&guest.surface().is_some()&&!guest.object_replication_enabled(){
                guest.enable_object_replication()?;
            }
        }
        Ok(())
    }

    /// Confirm the actual currently visible object contact with the already
    /// consumed positive visual budget from the existing authority heat cadence.
    /// No new timer, receipt, payment, remote packet, or fabricated mark.
    /// The caller must pass a budget consumed on this authoritative action;
    /// never forward a client-provided budget or reuse a ground-paid pulse.
    pub fn confirm_object_reachable(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        ray: AimRay,
        ground: GroundWitness,
        radius_m: f32,
        consumed_visual_budget_m2: f64,
    ) -> Result<ObjectMarkResult, String> {
        if self.fault.is_some() {
            return Err("object contact blocked after authority fault".into());
        }
        let marks = match &mut self.authority {
            SessionAuthority::Solo { marks, .. } | SessionAuthority::Host { marks, .. } => marks,
            SessionAuthority::Guest { .. } => {
                return Err("guest cannot mutate authoritative object marks".into());
            }
        };
        marks
            .confirm_reachable(
                world,
                scene,
                frame,
                ray,
                ground,
                radius_m,
                consumed_visual_budget_m2,
            )
            .map_err(|e| format!("{e:?}"))
    }
    /// Explicit local UI demand for a negotiated v7-capable peer. Do not opt
    /// in automatically on mixed-version hosts: legacy v1–v6 peers never see
    /// a story request. No guessed/admitted guest story or host wallet.
    pub(crate) fn set_guest_story_interest(&mut self,interested:bool)->Result<(),String>{
        if self.role()!=SessionRole::Guest||(self.story_wire_identity.is_none()&&!self.compact_network_selected()){
            return Err("story interest requires actual selected extended/compact Guest".into());
        }
        // Demand governs future request work, not the validity of an already
        // confirmed read. Keep an exact current cached view until actual
        // FrostGuest changes frontier/binding or loses authority.
        self.guest_story_interest=interested;Ok(())
    }
    // Exact current native-independent owner identity; do not activate
    // compact transport merely because a different Solo slot is compact.
    pub(crate) fn compact_network_selected(&self)->bool{
        match &self.authority{
            SessionAuthority::Host{host,..}=>host.world().compact_frost_enabled()
                &&self.compact_tool_only_profile==Some(host.world().network().profile),
            SessionAuthority::Guest{guest}=>guest.world().compact_frost_enabled()
                &&self.compact_tool_only_profile==Some(guest.world().network().profile),
            _=>false,
        }
    }
    pub(crate) fn frozen_story_settings(&self)->&StorySettings{&self.story_settings}
    pub(crate) fn guest_story_view(&self)->Option<&GlobalStoryView>{
        if self.hd_network_quarantined()||self.hd_network_guest_recovering(){return None;}
        if self.fault.is_some(){return None;}
        let SessionAuthority::Guest{guest}=&self.authority else{return None;};
        self.story_inbox.as_ref()?.view(if self.paged_ground_selected(){self.guest_binding?}else{guest.story_binding()?},guest.sequence()?)
    }
    pub(crate) fn story_wire_error(&self)->Option<&str>{self.story_wire_error.as_deref()}
    /// Call from the native after-owner-finalizer / after Guest poll boundary
    /// with the real frozen terrain/layout. Optional proof failure is separate
    /// from canonical gameplay, never a fatal bridge or paid transport error.
    /// No new tick, payout or trusted client request; one demand-coalesced
    /// full snapshot at most every two seconds, cached at an unchanged source.
    fn sync_selected_paged_transport(&mut self,terrain:&ForestTerrain,layout:&ForestLayout)->Result<(),String>{
        if self.local_split_selected()||self.role()==SessionRole::Solo{return Ok(());}
        if self.fault.is_some()||self.extended_active_frame.is_some(){return Ok(());}
        let identity=self.story_wire_identity.as_ref().ok_or("actual paged profile unavailable")?;
        let binding=match &self.authority{
            SessionAuthority::Host{host,..}=>host.industry_topology_active_binding(),
            SessionAuthority::Guest{..}=>self.guest_binding,_=>None,
        };
        let Some(binding)=binding else{self.paged_host_aux=HostPagedAux::default();self.paged_guest_aux=GuestPagedAux::default();if let Some(inbox)=&mut self.story_inbox{inbox.invalidate();}return Ok(());};
        if identity.fingerprint()!=binding.world.profile||!identity.compact_network_storage()||!identity.paged_ground_selected(){return Err("foreign selected paged authority".into());}
        if self.story_context.as_ref().is_none_or(|c|c.binding()!=binding){
            if let Some(old)=self.story_context.as_ref(){old.check_layout(layout).map_err(|e|e.to_string())?;self.story_context=Some(old.for_binding(binding).map_err(|e|e.to_string())?);}
            else{
                match &self.authority{
                    SessionAuthority::Host{host,..}=>identity.validate_base(&self.profile,host.economy(),&self.story_settings)?,
                    SessionAuthority::Guest{..}=>{let cfg=ForestEconomy::load_for_extended(&self.asset_root,self.extended_configured_heat)?;identity.validate_base(&self.profile,&cfg,&self.story_settings)?;},_=>{}
                }
                self.story_context=Some(StoryWireContext::new_paged_checked(binding,&self.profile,terrain,layout,&self.story_settings,identity.fingerprint()).map_err(|e|e.to_string())?);
            }
        }
        let ctx=self.story_context.as_ref().ok_or("actual paged story context missing")?;
        match &mut self.authority{
            SessionAuthority::Host{host,story,marks}=>self.paged_host_aux.sync(host,story,marks,ctx),
            SessionAuthority::Guest{guest}=>{
                if self.story_inbox.is_none(){self.story_inbox=Some(GuestStoryInbox::new_paged(binding).map_err(|e|e.to_string())?);}
                let state=self.guest_objects.as_mut().ok_or("selected paged Guest requires actual frozen object layout")?;
                self.paged_guest_aux.sync(guest,ctx,layout,state,self.story_inbox.as_mut().expect("actual selected story inbox"))
            },_=>Ok(())
        }
    }
    pub(crate) fn sync_story_transport(&mut self,terrain:&ForestTerrain,layout:&ForestLayout){
        // Mandatory selected auxiliary recovery runs before HD scene release
        // and independently of optional map/visit demand. No old parser fallback.
        if self.paged_ground_selected(){
            let result=self.sync_selected_paged_transport(terrain,layout);
            self.story_wire_error=result.err();self.object_wire_error=self.story_wire_error.clone();
            if self.story_wire_error.is_some(){
                if let Some(inbox)=&mut self.story_inbox{inbox.invalidate();}
                match &mut self.authority{
                    SessionAuthority::Guest{guest}=>{guest.disconnect();self.guest_binding=None;self.hd_network_released=false;
                        if self.hd_network_lifetime.is_some(){self.hd_network_lifetime=Some(Arc::new(()));}self.paged_guest_aux=GuestPagedAux::default();},
                    SessionAuthority::Host{host,..}=>{
                        if let Some(binding)=host.industry_topology_active_binding(){
                            // Retire this exact authenticated socket only; the
                            // next ordered poll delivers the physical peer
                            // lifecycle. Pending configured actor work cannot
                            // survive the failed auxiliary/source lease.
                            if host.abort_paged_aux(binding).is_ok(){self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);}
                        }
                        self.paged_host_aux=HostPagedAux::default();self.topology_mutation=None;
                    },
                    _=>{},
                }
                self.industry_topology_lease=Arc::new(());self.industry_view_lease=Arc::new(());
            }
            return;
        }
        if self.hd_network_quarantined(){return;}
        if self.fault.is_some()||self.extended_active_frame.is_some(){
            if let Some(inbox)=&mut self.story_inbox{inbox.invalidate();}return;
        }
        let direct_compact=self.compact_network_selected();
        let compact=direct_compact||self.compact_extended_network_selected();
        let identity=self.story_wire_identity.as_ref();
        if !compact&&identity.is_none(){return;}
        let profile=&self.profile;let settings=&self.story_settings;
        let owner_world=if compact{self.network_world()}else{self.extended_authority};
        let context=&mut self.story_context;
        let ensure_context=|context:&mut Option<StoryWireContext>,binding:SessionBinding,economy:&ForestEconomy|->Result<(),String>{
            if owner_world!=Some(binding.world){return Err("foreign current story authority".into());}
            let verified=if direct_compact{
                // Recheck the independently selected direct compact world
                // and immutable real catalog, not a purported packet digest.
                GlobalCoopWorld::for_compact_network_with_story(profile,economy,settings,binding.world)?.network().profile
            }else{
                let identity=identity.ok_or("missing selected extended story identity")?;
                if identity.fingerprint()!=binding.world.profile||identity.compact_network_storage()!=compact{
                    return Err("foreign current story authority".into());}
                identity.validate_base(profile,economy,settings)?;
                identity.fingerprint()
            };
            if let Some(old)=context.as_ref(){
                old.check_layout(layout).map_err(|e|e.to_string())?;
                if old.binding()!=binding{*context=Some(old.for_binding(binding).map_err(|e|e.to_string())?);}
            }else{
                *context=Some((if compact{
                    StoryWireContext::new_compact_checked(binding,profile,terrain,layout,settings,verified)
                }else{StoryWireContext::new_checked(binding,profile,terrain,layout,settings,verified)}).map_err(|e|e.to_string())?);
            }
            Ok(())
        };
        let result=match &mut self.authority{
            SessionAuthority::Host{host,story,..}=>(||->Result<(),String>{
                let Some(binding)=host.take_story_request()else{return Ok(());};
                let seq=host.sequence();
                if self.host_story_cache.as_ref().is_none_or(|(b,s,_)|*b!=binding||*s!=seq){
                    let packet=ensure_context(context,binding,host.economy()).and_then(|_|{
                        let ctx=context.as_ref().expect("validated story context");
                        (if compact{encode_compact_host_story(ctx,story,host.surface(),host.economy().area(),seq)}
                            else{encode_host_story(ctx,story,host.surface(),host.economy().area(),seq)}).map_err(|e|e.to_string())
                    });
                    self.host_story_cache=Some((binding,seq,packet));
                }
                let (_,_,packet)=self.host_story_cache.as_ref().expect("current optional story cache");
                host.send_story_snapshot(binding,packet.as_ref().map_err(|e|e.clone())?.clone())?;
                Ok(())
            })(),
            SessionAuthority::Guest{guest}=>(||->Result<(),String>{
                let Some(binding)=guest.story_binding()else{if let Some(inbox)=&mut self.story_inbox{inbox.invalidate();}return Ok(());};
                let Some(seq)=guest.sequence()else{return Ok(());};
                if self.story_inbox.is_none(){
                    self.story_inbox=Some((if compact{GuestStoryInbox::new_compact(binding)}else{GuestStoryInbox::new(binding)})
                        .map_err(|e|e.to_string())?);
                }
                let inbox=self.story_inbox.as_mut().expect("actual guest inbox");
                if inbox.binding()!=binding{inbox.reset_binding(binding).map_err(|e|e.to_string())?;}
                inbox.observe_frontier(binding,seq).map_err(|e|e.to_string())?;
                if !self.guest_story_interest{let _=guest.take_story_snapshot();return Ok(());}
                if context.as_ref().is_none_or(|c|c.binding()!=binding){
                    // Read only immutable actual config on first demand/rejoin;
                    // no guest wallet survives this local validation. A broken
                    // selected binding does not retry TOML/partition every frame.
                    if let Some((old,error))=&self.guest_story_context_failure{if *old==binding{return Err(error.clone());}}
                    let built=(if direct_compact{ForestEconomy::load(&self.asset_root,false)}
                        else{ForestEconomy::load_for_extended(&self.asset_root,self.extended_configured_heat)})
                        .and_then(|economy|ensure_context(context,binding,&economy));
                    if let Err(error)=built{self.guest_story_context_failure=Some((binding,error.clone()));return Err(error);}
                    self.guest_story_context_failure=None;
                }
                if let Some((b,s,bytes))=guest.take_story_snapshot(){
                    if b==binding&&s==seq{
                        if inbox.view(binding,seq).is_some(){
                            (if compact{inbox.check_compact_live_duplicate(binding,seq,&bytes)}
                                else{inbox.check_live_duplicate(binding,seq,&bytes)}).map_err(|e|e.to_string())?;
                        }else{
                            let surface=guest.surface().ok_or("actual guest frost unavailable")?;
                            let ctx=context.as_ref().expect("validated story context");
                            (if compact{inbox.accept_compact(ctx,layout,seq,surface,&bytes)}
                                else{inbox.accept(ctx,layout,seq,surface,&bytes)}).map_err(|e|e.to_string())?;
                        }
                    }
                }
                if inbox.view(binding,seq).is_none(){guest.request_story_snapshot()?;}
                Ok(())
            })(),
            SessionAuthority::Solo{..}=>Ok(()),
        };
        self.story_wire_error=result.err();
        if self.story_wire_error.is_some(){if let Some(inbox)=&mut self.story_inbox{inbox.invalidate();}}
    }
    pub fn story(&self) -> Option<&GlobalStoryAdapter> {
        match &self.authority {
            SessionAuthority::Solo { story, .. } | SessionAuthority::Host { story, .. } => {
                Some(story)
            }
            SessionAuthority::Guest { .. } => None,
        }
    }
    pub fn story_hud(&self, direction: DVec3) -> Option<StoryHud> {
        if self.fault.is_some() {
            None
        } else {
            self.story().map(|s| s.hud(direction))
        }
    }
    /// Exact selected Host transport refusal after real movement/support
    /// admission rolled back. This is not a session fault or a new spawn.
    pub(crate) fn reject_hd_unadmitted_spawn(&mut self,binding:SessionBinding)->Result<(),String>{
        if self.fault.is_some()||self.hd_network_quarantined()||self.hd_network_scene_selection().is_none(){
            return Err("selected original HD Host spawn refusal unavailable".into());
        }
        let SessionAuthority::Host{host,..}=&mut self.authority else{return Err("only Host may refuse unadmitted spawn".into());};
        host.reject_hd_unadmitted_spawn(binding)?;
        self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);
        Ok(())
    }
    pub fn source_sequence(&self) -> Option<u64> {
        if self.hd_network_guest_recovering(){return None;}
        self.story()
            .map(GlobalStoryAdapter::last_source_sequence)
            .or_else(|| {
                if let SessionAuthority::Guest { guest } = &self.authority {
                    guest.sequence()
                } else {
                    None
                }
            })
    }
    pub fn network_world(&self) -> Option<WorldIdentity> {
        match &self.authority {
            SessionAuthority::Host { host, .. } => Some(host.world().network()),
            SessionAuthority::Guest { guest } => Some(guest.world().network()),
            _ => None,
        }
    }
    pub fn join_ticket(&self) -> Option<JoinTicket> {
        if self.local_split_selected()||self.hd_network_quarantined()||self.hd_combined_station_rebind.is_some(){return None;}
        if let SessionAuthority::Host { host, .. } = &self.authority {
            Some(host.join_ticket())
        } else {
            None
        }
    }
    pub fn guest_session(&self) -> Option<u64> {
        if let SessionAuthority::Guest { guest } = &self.authority {
            guest.session()
        } else {
            None
        }
    }
    pub fn reconnect_guest(&mut self, ticket: JoinTicket) -> Result<(), String> {
        let pending_hd=self.hd_network_quarantined();
        let selected_hd=self.hd_network_scene_selection().is_some();
        if let SessionAuthority::Guest { guest } = &mut self.authority {
            // A selected HD disconnect invalidates the physical lifetime.
            // Reconnection is only another authenticated read bootstrap, not
            // a gameplay release. Use the LOWER current replica/session read
            // (never the deliberately masked bridge presentation during
            // recovery). Its binding is installed only with an accepted
            // Welcome and validated replica; an in-flight resync stays bound.
            if selected_hd&&(self.fault.is_some()||self.hd_network_lifetime.is_none()){
                return Err("selected original HD Guest reconnect has no valid authority lifetime".into());
            }
            if pending_hd&&(!selected_hd||guest.session().is_some()||guest.recovering()){
                return Err("selected original HD Guest is still bound or recovering; disconnect before reconnect".into());
            }
            // Existing exact same world/epoch/profile and scope checks remain
            // in the actual lower reconnect. A failed ticket leaves this
            // bridge's lifetime and admission unchanged.
            guest.reconnect(ticket)?;
            if self.hd_network_lifetime.is_some(){self.hd_network_lifetime=Some(Arc::new(()));self.hd_network_released=false;}
            self.guest_binding = None;
            if self.industry_view_enabled{self.industry_view_lease=Arc::new(());}
            if self.industry_topology_enabled{self.industry_topology_lease=Arc::new(());}
            self.object_wire_error = None;
            Ok(())
        } else {
            Err("only guest reconnect is valid".into())
        }
    }
    pub fn disconnect_guest(&mut self) -> Result<(), String> {
        if let SessionAuthority::Guest { guest } = &mut self.authority {
            guest.disconnect();
            if self.hd_network_lifetime.is_some(){self.hd_network_lifetime=Some(Arc::new(()));self.hd_network_released=false;}
            self.guest_binding = None;
            if self.industry_view_enabled{self.industry_view_lease=Arc::new(());}
            if self.industry_topology_enabled{self.industry_topology_lease=Arc::new(());}
            Ok(())
        } else {
            Err("only guest disconnect is valid".into())
        }
    }
    /// Native authenticated input cadence, before the matching heat intent.
    /// No client position; pass the same focus/shop-gated motion used by tick.
    pub fn send_guest_movement(&mut self, movement: MovementInput) -> Result<u64, String> {
        if (self.hd_network_quarantined()||self.hd_combined_network_terms().is_some()&&!self.guest_industry_topology_control_ready()){return Err("selected original HD network scene is still quarantined".into());}
        if let SessionAuthority::Guest { guest } = &mut self.authority {
            if guest.surface().is_none() {
                return Err("guest movement requires a current replica".into());
            }
            guest.send_movement(movement)
        } else {
            Err("only guest may send peer movement".into())
        }
    }
    pub fn retry_guest_movement(&self) -> Result<(), String> {
        if self.hd_network_quarantined(){return Err("selected original HD network scene is still quarantined".into());}
        if let SessionAuthority::Guest { guest } = &self.authority {
            guest.retry_last_movement()
        } else {
            Err("only guest may retry peer movement".into())
        }
    }
    /// Publish only the already simulated host/peer body poses. The existing
    /// network adapter validates session/host tick and sends a confirmed
    /// snapshot; this has no frost or economy authority.
    /// True only on a real network role whose exact frozen fleet capability
    /// was initialized on its authenticated transport. Solo remains the
    /// existing local fleet owner, no network lane is needed.
    pub(crate) fn fleet_pose_capability(&self)->bool{
        match &self.authority {
            SessionAuthority::Host{host,..}=>host.fleet_pose_capability(),
            SessionAuthority::Guest{guest}=>guest.fleet_pose_capability(),
            _=>false,
        }
    }
    pub(crate) fn host_fleet_peer_ready(&self)->bool{
        self.fault.is_none()&&matches!(&self.authority,SessionAuthority::Host{host,..} if host.fleet_peer_ready())
    }
    pub(crate) fn guest_pose_replication_enabled(&self)->bool{
        matches!(&self.authority,SessionAuthority::Guest{guest} if guest.pose_replication_enabled())
    }
    /// Real native host Fleet publishes after the ONE actual owner step and
    /// all authoritative local/peer/fleet receipts. Derive time, mark and
    /// genuine foot source here, never from a guest or arbitrary frame hint.
    /// A mounted host has *no* BodyPose in this record; the native actual
    /// seated gate supplies the matching single-chassis mechanical read.
    pub(crate) fn publish_host_fleet_pose(&mut self,host_tick:u64,driven:bool,vehicle:Option<FleetRigPose>,
        guest:crate::global_peer_movement::PeerPoseSnapshot)->Result<bool,String>{
        if self.fault.is_some()||self.role()!=SessionRole::Host||!self.fleet_pose_capability(){
            return Err("host fleet pose not selected or authority faulted".into());
        }
        let identity=self.extended_authority.ok_or("fleet host needs actual extended owner")?;
        let clock=self.confirmed_world_time().ok_or("fleet host missing confirmed owner time")?;
        if clock.authority_profile!=identity.profile||self.extended_active_frame.is_some_and(|f| f.frame!=clock.confirmed_frame){
            return Err("fleet host pose foreign owner serial".into());
        }
        let object_revision=self.confirmed_object_read().and_then(|m|m.presentation_stamp())
            .ok_or("fleet host missing canonical object frontier")?.revision;
        let presence=if driven {
            HostPresence::Driver{rig_generation:vehicle.ok_or("actual seated host has no vehicle read")?.generation}
        }else{
            HostPresence::Foot(crate::global_coop_adapter::body_pose_from_movement(self.runtime.movement(),self.runtime.settings()))
        };
        match &mut self.authority {
            SessionAuthority::Host{host,..}=>host.publish_fleet_pose(host_tick,clock.confirmed_frame,object_revision,presence,vehicle,guest),
            _=>Err("only actual Host may publish fleet pose".into()),
        }
    }
    pub fn publish_host_pose(
        &mut self,
        host_tick: u64,
        host_pose: crate::transport::BodyPose,
        guest_pose: crate::global_peer_movement::PeerPoseSnapshot,
    ) -> Result<bool, String> {
        if self.fault.is_some()||self.hd_network_quarantined() {
            return Err("pose publication blocked after authority fault or during scene quarantine".into());
        }
        if self.fleet_pose_capability(){return Ok(false);}
        match &mut self.authority {
            SessionAuthority::Host { host, .. } => {
                host.publish_pose(host_tick, host_pose, guest_pose)
            }
            _ => Err("only host may publish confirmed poses".into()),
        }
    }
    /// Native guests opt into authenticated pose updates; fixture/old adapter
    /// clients that never opt in retain the existing legacy CPU behavior.
    pub fn enable_guest_pose_replication(&mut self) -> Result<(), String> {
        match &mut self.authority {
            SessionAuthority::Guest { guest } => guest.enable_pose_replication(),
            _ => Err("only guest may enable received pose replication".into()),
        }
    }
    pub fn confirmed_guest_poses(&self) -> Option<&crate::transport::HostPoseSnapshot> {
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority {
            SessionAuthority::Guest { guest } => guest.confirmed_pose(),
            _ => None,
        }
    }
    /// Same real host-authored guest foot body on either negotiated pose lane.
    /// V6 HostPresence::Driver is intentionally NOT convertible to BodyPose.
    pub(crate) fn confirmed_guest_body_pose(&self)->Option<&BodyPose>{
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.confirmed_guest_foot_pose(),_=>None}
    }
    pub(crate) fn confirmed_guest_remote_foot_pose(&self)->Option<&BodyPose>{
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.confirmed_host_foot_pose(),_=>None}
    }
    pub(crate) fn confirmed_guest_pose_sequence(&self)->Option<u64>{
        if self.hd_network_guest_recovering(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.confirmed_pose_sequence(),_=>None}
    }
    pub(crate) fn confirmed_guest_fleet_pose(&self)->Option<&FleetPoseFrame>{
        if self.fault.is_some(){return None;}
        match &self.authority{SessionAuthority::Guest{guest}=>guest.confirmed_fleet_pose(),_=>None}
    }
    pub fn retry_guest_intent(&self) -> Result<(), String> {
        if self.hd_network_quarantined(){return Err("selected original HD network scene is still quarantined".into());}
        if let SessionAuthority::Guest { guest } = &self.authority {
            if self.hd_network_lifetime.is_some()&&!guest.confirmed_guest_foot_pose().zip(guest.confirmed_host_foot_pose()).is_some_and(|(local,remote)|
                hd_action_near(DVec3::from_array(local.foot_body),DVec3::from_array(remote.foot_body),self.profile.identity().radius_m)){
                return Err("selected HD Guest heat retry requires actual current near optical source".into());
            }
            guest.retry_last_heat()
        } else {
            Err("only guest retry is valid".into())
        }
    }

    fn validate_frame(&self, terrain: &ForestTerrain, dt_s: f64) -> Result<(), String> {
        if self.hd_network_quarantined(){return Err("selected original HD network scene is still quarantined, gameplay tick denied".into());}
        if let Some(e) = &self.fault {
            return Err(format!("global session stopped after authority fault: {e}"));
        }
        if !dt_s.is_finite() || dt_s < 0. {
            return Err("invalid global session frame time".into());
        }
        let frozen = self.profile.identity();
        if terrain.seed() != frozen.seed
            || terrain.radius_m().to_bits() != frozen.radius_m.to_bits()
            || crate::save::FrozenTerrainSettings::from(terrain.settings()) != frozen.terrain
        {
            return Err("foreign session terrain profile".into());
        }
        Ok(())
    }

    /// Selected V2 local station's narrowly separated physical-only step
    /// while old visual snow remains resident. Current native collision stamp
    /// is checked by the caller; this independently binds the real owner and
    /// current authority before accessing the same rollback-safe integrator.
    /// No normal session/economy/tool/extended-frame tick occurs here.
    pub(crate) fn step_selected_solo_snow_motion(
        &mut self,world:WorldIdentity,source:u64,terrain:&ForestTerrain,support:&WorldSupport,
        movement:MovementInput,dt_s:f64,obstacle:impl FnMut(DVec3,DVec3,f64)->bool,
    )->Result<crate::global_gameplay_runtime::MovementOnlyTick,String>{
        self.validate_frame(terrain,dt_s)?;
        if self.role()!=SessionRole::Solo||self.local_split_selected()
            ||self.station_solo_pending||self.station_solo_seated
            ||self.station_solo_world!=Some(world)||self.extended_authority!=Some(world)
            ||self.source_sequence()!=Some(source)||self.extended_active_frame.is_some()
            ||self.hd_sandbox_world().is_some()||self.confirmed_world_time().is_none()
            ||!terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)
            ||self.surface().is_none_or(|f|!f.is_compact()||!self.profile.matches_frost_geometry(f)){
            return Err("foreign/stale selected Solo pending-snow movement owner".into());
        }
        // Defensive action boundary: no jump, sprint, posture transition,
        // tool/Jetpack input or newly admitted effect. Body heading and
        // ordinary walking use the existing exact swept terrain integrator.
        let movement=MovementInput{forward:movement.forward,right:movement.right,
            yaw_rad:movement.yaw_rad,pitch_rad:movement.pitch_rad,
            crouch:self.runtime.movement().crouched(),..Default::default()};
        self.invalidate_configured_scene();
        self.runtime.step_movement_only_with_evidence_and_sweep(terrain,support,movement,dt_s.min(0.20),obstacle)
    }

    /// Actual unified Solo scene boundary. The caller supplies the current
    /// propagated native scene query and frame, not a purported hit, camera,
    /// budget or cooldown. This invokes the one existing runtime cadence and
    /// dispatcher using precisely the private authority's FrostSurface,
    /// Economy and ObjectMarks. No other mutable marks/wallet are returned.
    /// Host must wait for its own transport-authority consumed-pulse hook;
    /// guests cannot mutate any of these resources. Existing `tick` remains
    /// compatible for the ground-only host/guest/older fixture paths.
    pub fn tick_solo_scene(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Result<SessionSceneTick, String> {
        self.tick_solo_scene_with_sweep(world,scene,frame,terrain,support,input,dt_s,|_,to,h|obstacle(to,h))
    }

    /// One actual confirmed owner frame while the selected local physical
    /// Fleet owns the seat. No foot movement, hit query, input, pending due
    /// configured effect, receipt or shop executes here. Existing external
    /// Fleet work and the single finalizer consume this same owner frame.
    pub(crate) fn tick_station_solo_seat(&mut self,world:WorldIdentity,terrain:&ForestTerrain,dt_s:f64)->Result<SessionTick,String>{
        self.validate_frame(terrain,dt_s)?;
        if self.station_solo_pending||!self.station_solo_seated||self.station_solo_world!=Some(world)||self.extended_authority!=Some(world)
            ||self.world_time.as_ref().map(|(id,_)|*id)!=Some(world)||self.role()!=SessionRole::Solo
            ||self.extended_active_frame.is_some()||self.solo_configured.pending_count()!=0{
            return Err("unavailable or unclosed actual station Solo seat frame".into());
        }
        self.authority_started=true;
        self.external_robot_orders.clear();
        let SessionAuthority::Solo{frost,economy,story,..}=&mut self.authority else{return Err("not actual station Solo authority".into());};
        let runtime=self.runtime.tick_suspended_seat(terrain,frost,economy,dt_s)?;
        let fault=story.validate_confirmed_area(economy.area()).err().map(|e|e.to_string());
        let mut session=SessionTick{movement:runtime.movement,camera:runtime.camera,grounded_distance_m:0.0,
            authority:SessionFrameAuthority::Solo(runtime),story_outcomes:Vec::new(),authority_fault:fault.clone(),
            confirmed_world_frame:None,configured_visual:ConfiguredVisualBatch::default(),host_local_direct:None,solo_receipt_sequences:Vec::new(),host_wetness:Vec::new()};
        if fault.is_some(){self.fault=fault;}
        self.commit_confirmed_world_time(&mut session,false);
        if self.fault.is_some(){self.invalidate_configured_scene();}
        session.configured_visual=self.take_configured_visual_batch();
        Ok(session)
    }

    /// Real existing solo scene authority with the actual movement-candidate sweep.
    pub(crate) fn tick_solo_scene_with_sweep(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3,DVec3,f64) -> bool,
    ) -> Result<SessionSceneTick, String> {
        if self.jetpack_solo_selected(){return Err("selected local Jetpack requires its actual owner scene route".into());}
        self.tick_solo_scene_with_sweep_inner(world,scene,frame,terrain,support,input,dt_s,obstacle,None)
    }

    /// The actual local selected owner supplies a short-lived paid reserve
    /// capability only for this exact already installed epoch/profile and
    /// prior confirmed frame. None is legitimate before purchase or on an
    /// explicitly revoked controls lease, not an alternative authority.
    pub(crate) fn tick_solo_scene_with_sweep_jetpack(
        &mut self,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&ForestTerrain,support:&WorldSupport,input:SessionFrameInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,mut jetpack:Option<&mut JetpackStep<'_>>,
    )->Result<SessionSceneTick,String>{
        let current=self.extended_authority.zip(self.confirmed_world_time());
        if !self.jetpack_solo_selected()||current.is_none()||jetpack.as_ref().is_some_and(|pack|
            current.is_none_or(|(id,time)|!pack.matches_authority(id.epoch,id.profile,time.confirmed_frame))) {
            if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
            return Err("foreign/stale selected local Jetpack owner step".into());
        }
        let result=self.tick_solo_scene_with_sweep_inner(world,scene,frame,terrain,support,input,dt_s,obstacle,jetpack.as_deref_mut());
        if result.as_ref().is_err()||result.as_ref().is_ok_and(|t|t.session.authority_fault.is_some())||self.fault.is_some(){
            if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
        }
        result
    }

    fn tick_solo_scene_with_sweep_inner(
        &mut self,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&ForestTerrain,support:&WorldSupport,input:SessionFrameInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,jetpack:Option<&mut JetpackStep<'_>>,
    )->Result<SessionSceneTick,String>{
        if self.station_solo_pending{return Err("actual station Solo activation still pending, gameplay tick denied".into());}
        if self.station_solo_seated{return Err("actual station Solo seat owns this frame, parked foot tick denied".into());}
        self.validate_frame(terrain, dt_s)?;
        // Extended identity/time can only be installed before gameplay.
        self.authority_started = true;
        if self.extended_active_frame.is_some(){return Err("previous extended owner frame must close before next tick".into());}
        self.external_robot_orders.clear();
        let prior_selection = self.economy().map(ForestEconomy::selected_index);
        let async_world=self.extended_authority.filter(|id|async_solo_ground_enabled()
            &&self.station_solo_world==Some(*id)&&self.extended_configured_heat
            &&!self.sandbox&&self.hd_sandbox_scene.is_none()
            &&terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)
            &&self.surface().is_some_and(|f|f.is_compact()&&self.profile.matches_frost_geometry(f)));
        let SessionAuthority::Solo {
            frost,
            economy,
            story,
            marks,
        } = &mut self.authority
        else {
            return Err("scene heat is currently bound only to the solo authority; host/guest use the existing transport cadence".into());
        };
        let mut outcomes = Vec::new();
        let mut fault = None;
        let mut solo_receipt_sequences=Vec::new();
        let body = |a: crate::global_gameplay_runtime::RuntimeHeatAim| BodyHeatAim {
            frame,
            origin: a.camera.origin_body,
            forward: a.camera.forward,
            eye_height_m: a.floor_eye_height_m(),
        };
        let configured = &mut self.solo_configured;
        let owner = configured.owner(economy.authority_time_s(),economy.selected_index())?;
        let mut dispatched = {
            // Until this runtime returns, the configured dispatcher only
            // enqueues accepted events; the due loop below is the first
            // configured canonical mutation. Real scene/terrain/frame and
            // equipped profile remain immutable during these fixed slices.
            // Never share this memo across frames, direct heat or due impacts.
            let configured_target=std::cell::Cell::new(None);
            let resolve_current=|f:&FrostSurface,e:&ForestEconomy,a:RuntimeHeatAim,radius:f32|{
                let key=matches!(&e.selected().effect,ForestHeatEffect::Configured(_))
                    .then(||SoloConfiguredResolveKey::current(e.selected_index(),radius,a));
                resolve_configured_memo(&configured_target,key,||{
                    resolve_heat_target_with_radius(world,scene,terrain,f,e.selected(),body(a),a.snow_depth_m,radius)
                        .map_err(|e|format!("{e:?}"))
                })
            };
            solo_authority_trace!("game_authority_solo_runtime");
            self.runtime.tick_dispatched_configured_with_sweep_jetpack(
            terrain,
            support,
            frost,
            economy,
            input.local,
            dt_s,
            obstacle,
            jetpack,
            |f, e, a| {
                solo_authority_trace!("game_authority_solo_resolve");
                let selected=e.selected_index();
                let (p,_)=if matches!(&e.selected().effect,ForestHeatEffect::Configured(_)){
                    e.server_configured_profile(selected)
                }else{e.server_pulse_profile(selected)}.ok_or("missing actual selected Solo heat terms")?;
                let target=resolve_current(f,e,a,p.radius_m)?;
                let ground_contact = match target {
                    SessionHeatTarget::Ground(g) | SessionHeatTarget::ExposedGround(g) => Some(g),
                    _ => None,
                };
                Ok(RuntimeResolvedTarget {
                    target,
                    eligible: target.eligible(),
                    ground_contact,
                })
            },
            |f, e, a, p| {
                solo_authority_trace!("game_authority_solo_dispatch");
                if matches!(&e.selected().effect,ForestHeatEffect::Configured(_)) {
                    // Initial real scene query supplies only cosmetic path
                    // length. No mutation or future hit grant at acceptance.
                    let target=resolve_current(f,e,a,p.radius_m)?;
                    let serial=configured.next_serial()?;
                    let (distance,visual_end) = match target {
                        SessionHeatTarget::Ground(g)=>(g.distance_m,g.point),
                        SessionHeatTarget::Object(o)=>(f64::from(o.distance_m),o.live_body_point),
                        other=>{
                            // The explicit new configured cadence has genuinely
                            // consumed this action even on bare ground/air.
                            // No Pending, surface change, or receipt is made.
                            configured.queue.note_activation_only(SoloConfiguredEffects::EPOCH,e.authority_time_s(),owner,serial,
                                e.selected_index(),e,p).map_err(|err|format!("{err:?}"))?;
                            return Ok(RuntimeRoutedPulse::NoChange(other));
                        },
                    };
                    configured.queue.enqueue_accepted(
                        SoloConfiguredEffects::EPOCH,e.authority_time_s(),owner,serial,
                        e.selected_index(),e,p,a,distance,visual_end,
                    ).map_err(|err|format!("{err:?}"))?;
                    return Ok(RuntimeRoutedPulse::Deferred(target));
                }
                configured_target.set(None);
                let result = dispatch_consumed_pulse(
                    world,
                    scene,
                    terrain,
                    f,
                    e,
                    marks,
                    body(a),
                    a.snow_depth_m,
                    p,
                )
                .map_err(|e| format!("{e:?}"))?;
                Ok(match result {
                    PulseOutcome::Ground(r) => RuntimeRoutedPulse::Ground(r),
                    PulseOutcome::Object(r) => RuntimeRoutedPulse::Object(r),
                    PulseOutcome::NoChange(t) => RuntimeRoutedPulse::NoChange(t),
                })
            },
            |after, receipt| {
                if fault.is_some() {return;}
                solo_authority_trace!("game_authority_solo_story");
                match story.next_source_sequence().and_then(|sequence| {
                    story.accept_global_receipt_with_frontier(sequence,after,receipt,receipt.paid_after_m2).map(|outcome|(sequence,outcome))
                }) {
                    Ok((sequence,outcome))=>{solo_receipt_sequences.push(sequence);outcomes.push(outcome);},
                    Err(e)=>fault=Some(e.to_string()),
                }
            },
            )?
        };
        let owner=configured.owner(economy.authority_time_s(),economy.selected_index())?;
        let mut completed_configured_pulses=0usize;
        if fault.is_some() {
            configured.cancel_all("authority fault");
        } else if dispatched.runtime.movement.simulated_dt_s>0.0 {
            // Remove before executing. A rejected/changed/hidden scene never
            // retries the same accepted fictional heat action or pays twice.
            // Single ordered accepted token in flight. Another canonical
            // route may advance the source while the detached job computes.
            // Keep the accepted event in order; revalidate its original ray
            // and recompute from the new full predecessor when it completes.
            if configured.in_flight.as_ref().is_some_and(|p|
                !async_ground_owner_current(p.stamp,async_world,owner,p.event.serial())
                    ||!p.event.matches_current(SoloConfiguredEffects::EPOCH,owner,economy.selected_index(),economy)){
                configured.cancel_flight("owner or profile changed");
            }
            let completion=configured.worker.poll();
            let due:Vec<(DueConfiguredHeat,Option<(GroundThawCompletion,u8)>)>=if async_world.is_some(){
                match (completion,configured.in_flight.take()){
                    (Some(done),Some(pending)) if done.stamp==pending.stamp=>vec![(pending.event,Some((done,pending.recomputes)))],
                    (Some(_),Some(pending))=>{
                        configured.queue.note_visual(pending.event.visual(),ConfiguredVisualStage::Cancelled,economy.authority_time_s());
                        async_ground_trace("CANCEL",pending.stamp,"foreign worker completion");Vec::new()
                    },
                    (None,Some(pending))=>{configured.in_flight=Some(pending);Vec::new()},
                    (_,None) if configured.worker.is_busy()=>Vec::new(),
                    (_,None)=>configured.queue.take_due_one(SoloConfiguredEffects::EPOCH,economy.authority_time_s())
                        .map_err(|err|format!("{err:?}"))?.into_iter().map(|event|(event,None)).collect(),
                }
            }else{
                configured.queue.take_due(SoloConfiguredEffects::EPOCH,economy.authority_time_s())
                    .map_err(|err|format!("{err:?}"))?.into_iter().map(|event|(event,None)).collect()
            };
            let mut due_rejected=false;
            for (event,completion) in due {
                let visual=event.visual();
                let now=economy.authority_time_s();
                if fault.is_some()||due_rejected { configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);continue; }
                if !event.matches_current(
                    SoloConfiguredEffects::EPOCH,owner,economy.selected_index(),economy,
                ) { configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);continue; }
                solo_authority_trace!("game_authority_solo_configured_due");
                let a=event.aim();
                let mut applied_async_stamp=None;
                let result=if let Some(id)=async_world{
                    let stamp=GroundThawStamp{world:(id.epoch,id.profile),actor:owner.actor,mount_generation:owner.mount_generation,
                        serial:event.serial(),source:story.last_source_sequence()};
                    let prepared=prepare_due_configured_heat(world,scene,terrain,frost,economy,body(a),a.snow_depth_m,
                        event.pulse(),event.observed_path_m());
                    match completion {
                        Some((done,recomputes))=>match (done.result,prepared){
                            (Ok(candidate),Ok(PreparedConfiguredHeat::Ground(fresh)))=>{
                                match async_ground_decide(candidate.command().same_command(&fresh)
                                    &&async_ground_owner_current(done.stamp,Some(id),owner,event.serial())&&done.stamp.source<=stamp.source,
                                    async_ground_stamp_current(done.stamp,Some(id),owner,stamp.source,event.serial()),
                                    candidate.matches_live_predecessor(frost),recomputes){
                                    AsyncGroundDecision::Commit=>{
                                        // A known impossible story sequence must fail before
                                        // any detached candidate or paid receipt publishes.
                                        if let Err(err)=story.next_source_sequence(){
                                            let error=err.to_string();async_ground_trace("FAIL",stamp,&error);fault=Some(error.clone());
                                            Err(object_heat_dispatch::ObjectHeatError::Ground(error))
                                        }else{
                                            let committed=commit_prepared_ground(candidate,stamp,fresh,frost,economy).map(PulseOutcome::Ground);
                                            if committed.is_ok(){applied_async_stamp=Some(stamp);}else{async_ground_trace("FAIL",stamp,"current exact predecessor rejected");}
                                            committed
                                        }
                                    },
                                    AsyncGroundDecision::Recompute(next)=>{
                                        // Discard the detached old candidate before pinning another
                                        // cut. The original, non-clone accepted token stays first.
                                        drop(candidate);
                                        match configured.worker.submit(frost,stamp,fresh){
                                            Ok(())=>{
                                                configured.in_flight=Some(SoloGroundInFlight{stamp,event,recomputes:next});
                                                async_ground_trace("RETRY",stamp,"canonical predecessor changed; original token retained");continue;
                                            },
                                            Err(error)=>{
                                                async_ground_trace("FAIL",stamp,&error);
                                                Err(object_heat_dispatch::ObjectHeatError::Ground(error))
                                            }
                                        }
                                    },
                                    AsyncGroundDecision::Cancel=>{
                                        configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);
                                        async_ground_trace("CANCEL",stamp,"original current contact differs or retry limit exhausted");continue;
                                    }
                                }
                            },
                            (Err(error),_)=>{
                                async_ground_trace("FAIL",stamp,&error);
                                Err(object_heat_dispatch::ObjectHeatError::Ground(error))
                            },
                            (_,Ok(_))=>{
                                configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);
                                async_ground_trace("CANCEL",stamp,"original current contact differs");continue;
                            },
                            (_,Err(error))=>{
                                configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);
                                async_ground_trace("CANCEL",stamp,"current scene cannot revalidate");
                                Err(error)
                            }
                        },
                        None=>match prepared{
                            Ok(PreparedConfiguredHeat::Ground(command))=>{
                                match configured.worker.submit(frost,stamp,command){
                                    Ok(())=>{
                                        configured.in_flight=Some(SoloGroundInFlight{stamp,event,recomputes:0});
                                        async_ground_trace("SUBMIT",stamp,"ordered due ground");continue;
                                    },
                                    Err(error)=>{
                                        async_ground_trace("FAIL",stamp,&error);
                                        Err(object_heat_dispatch::ObjectHeatError::Ground(error))
                                    }
                                }
                            },
                            Ok(PreparedConfiguredHeat::NonGround(other))=>dispatch_prepared_non_ground(world,scene,marks,other),
                            Err(error)=>Err(error),
                        }
                    }
                }else{dispatch_due_configured_heat(world,scene,terrain,frost,economy,marks,body(a),a.snow_depth_m,
                    event.pulse(),event.observed_path_m())};
                completed_configured_pulses+=1;
                match result {
                    Ok(PulseOutcome::Ground(receipt))=>{
                        configured.queue.note_visual(visual,ConfiguredVisualStage::Ground{point_body:receipt.contact.point,normal_body:terrain.sample(receipt.contact.direction).and_then(|s|s.normal.try_normalize()),changed:receipt.delta.newly_thawed_m2>0.},now);
                        solo_authority_trace!("game_authority_solo_story");
                        match story.next_source_sequence().and_then(|sequence|
                            story.accept_global_receipt_with_frontier(sequence,frost,&receipt,receipt.paid_after_m2).map(|outcome|(sequence,outcome))
                        ){
                            Ok((sequence,outcome))=>{
                                if let Some(stamp)=applied_async_stamp {async_ground_trace("COMMIT",stamp,"current exact predecessor and story receipt accepted");}
                                solo_receipt_sequences.push(sequence);outcomes.push(outcome);
                            },
                            Err(err)=>{
                                if let Some(stamp)=applied_async_stamp {async_ground_trace("FAIL",stamp,"post-apply story fault; never replay");}
                                fault=Some(err.to_string());
                            },
                        }
                        // Preserve the actual current camera/contact in the
                        // runtime tick; a due action may originate elsewhere.
                        dispatched.runtime.heat.receipts.push(receipt);
                    }
                    Ok(PulseOutcome::Object(result))=>{
                        let stage=match result.outcome {ObjectContactOutcome::Object(hit)=>ConfiguredVisualStage::Object{point_body:hit.live_body_point,normal_body:hit.body_normal.try_normalize(),changed:result.changed},_=>ConfiguredVisualStage::NoContact};
                        configured.queue.note_visual(visual,stage,now);dispatched.object_outcomes.push(result);
                    },
                    Ok(PulseOutcome::NoChange(_))=>configured.queue.note_visual(visual,ConfiguredVisualStage::NoContact,now),
                    Err(err)=>{configured.queue.note_visual(visual,ConfiguredVisualStage::Cancelled,now);dispatched.runtime.heat.rejected=Some(format!("{err:?}"));due_rejected=true;}
                }
            }
            if async_world.is_some()&&due_rejected {
                // Match the existing fail-closed due-batch policy. Already
                // consumed remaining due actions are terminal, never retried.
                let now=economy.authority_time_s();
                let remaining=configured.queue.take_due(SoloConfiguredEffects::EPOCH,now)
                    .map_err(|err|format!("{err:?}"))?;
                for event in remaining {configured.queue.note_visual(event.visual(),ConfiguredVisualStage::Cancelled,now);}
            }
        }
        solo_authority_trace!("game_authority_solo_final");
        if fault.is_none() {
            if let Err(e) = story.validate_confirmed_area(economy.area()) {
                fault = Some(e.to_string());
            }
        }
        let other_committed = prior_selection != Some(economy.selected_index())
            || dispatched.consumed_pulses > 0 || completed_configured_pulses > 0
            || dispatched.object_outcomes.iter().any(|mark|mark.changed);
        let runtime = dispatched.runtime;
        let mut session = SessionTick {
            movement: runtime.movement,
            camera: runtime.camera,
            grounded_distance_m: runtime.grounded_distance_m,
            authority: SessionFrameAuthority::Solo(runtime),
            story_outcomes: outcomes,
            authority_fault: fault.clone(),
            confirmed_world_frame: None,
            configured_visual:ConfiguredVisualBatch::default(),host_local_direct:None,
            solo_receipt_sequences,
            host_wetness:Vec::new(),
        };
        if fault.is_some() {
            self.fault = fault;
        }
        self.commit_confirmed_world_time(&mut session,other_committed);
        if self.fault.is_some(){self.invalidate_configured_scene();}
        session.configured_visual=self.take_configured_visual_batch();
        Ok(SessionSceneTick {
            session,
            target: dispatched.target,
            object_outcomes: dispatched.object_outcomes,
            consumed_pulses: dispatched.consumed_pulses,
            no_change_pulses: dispatched.no_change_pulses,
            deferred_pulses: dispatched.deferred_pulses,
            completed_configured_pulses,
        })
    }

    /// Native simulation boundary. Solo calls real GlobalGameplayRuntime once;
    /// host / guest use its movement-only path, not its solo thaw/economy path.
    /// The one host transport then authorizes, applies and pays deltas exactly
    /// once; its optional synchronous observer advances story before another
    /// delta can invalidate the previous-cell witness.
    pub fn tick(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        scene_blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
    ) -> Result<SessionTick, String> {
        self.tick_with_sweep(terrain,support,input,dt_s,|_,to,h|obstacle(to,h),scene_blocker)
    }

    /// Existing ground-only session route with an explicit read-only sweep.
    pub(crate) fn tick_with_sweep(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3,DVec3,f64) -> bool,
        scene_blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
    ) -> Result<SessionTick, String> {
        // Historic direct-only entry does not own an available scene
        // witness for queued configured actions. Explicit new configured
        // authority must use the actual native scene path, never this adapter.
        if self.extended_configured_heat {
            self.invalidate_configured_scene();
            return Err("explicit configured world requires current native scene route".into());
        }
        if self.jetpack_solo_selected(){return Err("selected local Jetpack requires its actual owner scene route".into());}
        self.solo_configured.cancel_all("scene invalidated");
        self.host_configured.cancel_all();
        self.tick_inner(terrain, support, input, dt_s, obstacle, scene_blocker, None, None)
    }
    /// Real host scene path with current authenticated remote witness supplied
    /// by the existing host movement authority. Old ground-only tick remains
    /// compatible. The sole canonical network cadence and wallet are reused.
    pub fn tick_host_scene(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        guest: Option<RoutedGuestView>,
    ) -> Result<SessionTick, String> {
        self.tick_host_scene_with_sweep(world,scene,frame,terrain,support,input,dt_s,|_,to,h|obstacle(to,h),guest)
    }

    /// Same real Host authority; local movement permits explicit candidate sweeps.
    pub(crate) fn tick_host_scene_with_sweep(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3,DVec3,f64) -> bool,
        guest: Option<RoutedGuestView>,
    ) -> Result<SessionTick, String> {
        if self.role() != SessionRole::Host || input.trusted_guest.is_some() {
            return Err(
                "host scene route requires host role and only current routed guest witness".into(),
            );
        }
        self.tick_inner(
            terrain,
            support,
            input,
            dt_s,
            obstacle,
            |_, _| None,
            Some((world, scene, frame, guest)),
            None,
        )
    }
    /// V17 selected native Host, one actual network/owner tick. The driver
    /// direction was obtained synchronously from the current real mechanical
    /// seat read by controls; absent means actual on-foot, never a fake pose.
    pub(crate) fn tick_host_scene_with_sweep_combined_motion(
        &mut self,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&ForestTerrain,support:&WorldSupport,input:SessionFrameInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,guest:Option<RoutedGuestView>,driver_direction:Option<DVec3>,
        mut jetpack:Option<&mut JetpackStep<'_>>,
    )->Result<SessionTick,String>{
        let current=self.extended_authority.zip(self.confirmed_world_time());
        if !self.hd_combined_host_jetpack_selected()||self.hd_network_quarantined()||self.hd_combined_station_rebind.is_some()||input.trusted_guest.is_some()
            ||self.extended_active_frame.is_some()||current.is_none()||driver_direction.is_some_and(|d|!d.is_finite()||!d.is_normalized())
            ||driver_direction.is_some()&&(jetpack.is_some()||input.local.controls_enabled||input.local.heat_held||input.local.shop.is_some())
            ||jetpack.as_ref().is_some_and(|p|current.is_none_or(|(w,t)|!p.matches_authority(w.epoch,w.profile,t.confirmed_frame))){
            if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
            return Err("foreign or mixed actual V17 Host driver/pack authority".into());
        }
        if driver_direction.is_some(){self.host_configured.cancel_actor(crate::preview_coop::HOST_PEER);}
        let result=self.tick_inner_host_motion(terrain,support,input,dt_s,obstacle,|_,_|None,Some((world,scene,frame,guest)),None,true,driver_direction,jetpack.as_deref_mut());
        if result.as_ref().is_err()||result.as_ref().is_ok_and(|t|t.authority_fault.is_some())||self.fault.is_some(){
            if let Some(pack)=jetpack.as_deref_mut(){pack.suppress_input();}
        }result
    }
    /// Real guest display path: same one poll/motion tick and input cadence,
    /// with a read-only actual scene pick from an authenticated confirmed pose.
    /// Caller opts into the existing object replica before scene heat is sent.
    pub(crate) fn tick_guest_scene(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
        display_tool: &ForestTool,
    ) -> Result<SessionTick, String> {
        self.tick_guest_scene_with_sweep(world,scene,frame,terrain,support,input,dt_s,|_,to,h|obstacle(to,h),display_tool)
    }

    /// Same Guest prediction/read-only route; no new local thaw authority.
    pub(crate) fn tick_guest_scene_with_sweep(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        frame: LocalFrame,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3,DVec3,f64) -> bool,
        display_tool: &ForestTool,
    ) -> Result<SessionTick, String> {
        self.tick_guest_scene_equipped(world,scene,frame,terrain,support,input,dt_s,obstacle,display_tool,None)
    }
    /// The caller validates the immutable local catalogue against the actual
    /// current Host snapshot before passing this exact equipment generation.
    /// Recheck after network poll; a new mount never reuses a stale input ray.
    pub(crate) fn tick_guest_scene_equipped(
        &mut self,world:&World,scene:&SceneContactQuery<'_, '_>,frame:LocalFrame,
        terrain:&ForestTerrain,support:&WorldSupport,input:SessionFrameInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,display_tool:&ForestTool,equipment:Option<GuestEquipment>,
    )->Result<SessionTick,String>{
        if self.role()!=SessionRole::Guest||input.trusted_guest.is_some(){return Err("guest scene route requires Guest role and no Host witness".into());}
        self.tick_inner(terrain,support,input,dt_s,obstacle,|_,_|None,None,Some((world,scene,frame,display_tool,equipment)),)
    }
    /// One actual authenticated Guest transport poll and canonical object/
    /// optional current-read processing for ordinary gameplay AND the
    /// quarantined selected HD read bootstrap. No movement/heat/shop here.
    fn poll_confirmed_guest(&mut self,read_only:bool)->Result<GuestFrameResult,String>{
        let SessionAuthority::Guest{guest}=&mut self.authority else{return Err("actual Guest poll requires Guest role".into());};
        let mut network = guest.poll();
        // Selected HD recovery/binding loss expires physical
        // admission immediately, before any post-poll gameplay.
        if self.hd_network_lifetime.is_some()&&(network.events.iter().any(|e|matches!(e,
            GuestEvent::Ready(_)|GuestEvent::Recovered{..}|GuestEvent::Disconnected(_)|GuestEvent::Error(_)))
            ||self.hd_network_released&&(guest.recovering()||guest.surface().is_none())){
            self.hd_network_lifetime=Some(Arc::new(()));self.hd_network_released=false;
        }
        let read_only=read_only||self.hd_network_lifetime.is_some()&&!self.hd_network_released;
        // Same-binding recovery also invalidates a presentation
        // lifetime. Do not let old zero-area paid topology reappear
        // merely because the Frost sequence happens to match.
        if self.industry_view_enabled&&network.events.iter().any(|e|matches!(e,
            GuestEvent::Ready(_)|GuestEvent::Recovered{..}|GuestEvent::Disconnected(_)|GuestEvent::Error(_))){
            self.industry_view_lease=Arc::new(());
        }
        if self.industry_topology_enabled&&network.events.iter().any(|e|matches!(e,
            GuestEvent::Ready(_)|GuestEvent::Recovered{..}|GuestEvent::Disconnected(_)|GuestEvent::Error(_))){
            self.industry_topology_lease=Arc::new(());
        }
        if guest.guest_action_opted(){guest.request_action_support()?;}
        let optical_near=self.hd_network_lifetime.is_none()||guest.confirmed_guest_foot_pose().zip(guest.confirmed_host_foot_pose()).is_some_and(|(local,remote)|
            hd_action_near(DVec3::from_array(local.foot_body),DVec3::from_array(remote.foot_body),self.profile.identity().radius_m));
        // Snapshot refresh is read-only except the helper may also retry
        // a previously pending Shop operation. Selected far/held Guest
        // does not resend a paid order before an actual near pose exists.
        if guest.guest_equipment_opted()&&(!read_only&&optical_near||guest.guest_equipment_pending().is_none()){guest.request_equipment_snapshot()?;}
        // Optional V11 observation cannot interrupt the real owner
        // frame or established V8-V10 commands if the read is lost.
        if guest.remote_host_breath_opted(){let _=guest.request_remote_host_breath();}
        if guest.remote_host_tools_opted(){let _=guest.request_remote_host_tools();}
        if self.guest_world_time_opt_in && guest.surface().is_some() {
            self.world_time_wire_error = guest.enable_world_time_replication().err();
        }
        let object_result = (|| -> Result<(), String> {
            for event in &network.events {
                match event {
                    GuestEvent::Ready(binding) => {
                        self.guest_binding = Some(*binding);
                        if let Some(state) = &mut self.guest_objects {
                            state.bind(*binding)?;
                        }
                    }
                    GuestEvent::Disconnected(_) => {
                        self.guest_binding = None;
                    }
                    GuestEvent::ObjectPacket { binding, packet } => {
                        if self.guest_binding != Some(*binding) {
                            return Err(
                                "object packet from noncurrent guest binding".into()
                            );
                        }
                        self.guest_objects
                            .as_mut()
                            .ok_or("unsolicited session object packet")?
                            .accept(*binding, packet)?;
                    }
                    _ => {}
                }
            }
            if self.guest_objects.as_ref().is_some_and(|s|!s.paged)
                && self.guest_binding.is_some()
                && guest.surface().is_some()
                && !guest.object_replication_enabled()
            {
                guest.enable_object_replication()?;
            }
            Ok(())
        })();
        if let Err(e) = object_result {
            guest.disconnect();
            if self.hd_network_lifetime.is_some(){self.hd_network_lifetime=Some(Arc::new(()));self.hd_network_released=false;}
            self.guest_binding = None;
            self.object_wire_error = Some(e.clone());
            return Err(e);
        }
        // No low-level object packet alone vouches for a receiving
        // mark. Only the same canonical validated object replica and
        // current authenticated binding may expose configured or
        // reverse Host Hauch observation events.
        let mark_revision=self.guest_objects.as_ref().and_then(|state|state.current(guest,self.guest_binding)).and_then(|m|m.read()).map(|m|m.revision());
        // Keep only current selection and actually validated canonical
        // marks; the low-level V13 lane alone is not object proof.
        let host_stamp=guest.remote_host_tool_stamp();
        for event in &mut network.events{
            if let GuestEvent::RemoteHostTools{binding,frame}=event{
                let allowed=host_stamp.is_some_and(|(b,s)|b==*binding&&s.host_session==frame.stamp.host_session
                    &&s.generation==frame.stamp.generation&&s.index==frame.stamp.index);
                let mut valid=[None;crate::transport::REMOTE_TOOLS_EVENT_SLOTS];let mut len=0;
                if allowed&&mark_revision.is_some(){for e in frame.events.into_iter().flatten(){
                    let correct=match e{
                        RemoteHostToolEvent::Direct{contact:crate::transport::ActionContact::Object{revision,..},..}=>mark_revision==Some(revision),
                        RemoteHostToolEvent::Configured{phase:ConfiguredLifecyclePhase::Object{object_revision,..},..}=>mark_revision==Some(object_revision),_=>true,
                    };if correct{valid[len]=Some(e);len+=1;}
                }}frame.events=valid;
            }
        }
        network.events.retain(|event|match event {
            GuestEvent::ConfiguredLifecycle{binding,event}=>self.guest_binding==Some(*binding)&&mark_revision.is_some()
                &&match event.phase{ConfiguredLifecyclePhase::Object{object_revision,..}=>mark_revision==Some(object_revision),_=>true},
            GuestEvent::RemoteHostBreath{binding,event}=>guest.remote_host_breath_ready()&&self.guest_binding==Some(*binding)
                &&mark_revision.is_some()&&guest.sequence().is_some_and(|s|s>=event.source_sequence)
                &&match event.contact{
                    crate::transport::ActionContact::Ground{..}=>true,
                    crate::transport::ActionContact::Object{revision,..}=>mark_revision==Some(revision),
                    crate::transport::ActionContact::NoContact(_)=>false,
                },
            GuestEvent::RemoteHostTools{binding,frame}=>guest.remote_host_tools_ready()&&self.guest_binding==Some(*binding)
                &&mark_revision.is_some()&&host_stamp.is_some_and(|(b,s)|b==*binding&&s.host_session==frame.stamp.host_session
                    &&s.generation==frame.stamp.generation&&s.index==frame.stamp.index)
                &&guest.sequence().is_some_and(|s|s>=frame.stamp.source_sequence),
            _=>true,
        });
        Ok(network)
    }
    /// Pure read-only native HD loading tick. The compatibility camera field
    /// is not presentation authority: native must use actual confirmed HUD
    /// BodyPose, never show this field before a current pose exists.
    fn hd_network_guest_read_tick(&self,network:GuestFrameResult)->SessionTick{
        let camera=self.confirmed_guest_body_pose().map(crate::global_coop_adapter::body_pose_camera)
            .unwrap_or_else(||self.runtime.camera());
        SessionTick{movement:MovementStep::default(),camera,grounded_distance_m:0.,
            authority:SessionFrameAuthority::Guest{network,heat_request:None,shop_denied:false,equipment_order:None},
            story_outcomes:Vec::new(),authority_fault:None,confirmed_world_frame:None,
            configured_visual:ConfiguredVisualBatch::default(),host_local_direct:None,
            solo_receipt_sequences:Vec::new(),host_wetness:Vec::new()}
    }
    pub(crate) fn poll_hd_network_guest_bootstrap(&mut self)->Result<SessionTick,String>{
        if self.role()!=SessionRole::Guest||!self.hd_network_quarantined()||self.fault.is_some(){
            return Err("HD read bootstrap requires actual quarantined selected Guest".into());}
        let network=self.poll_confirmed_guest(true)?;
        Ok(self.hd_network_guest_read_tick(network))
    }
    fn tick_inner(
        &mut self,terrain:&ForestTerrain,support:&WorldSupport,input:SessionFrameInput,dt_s:f64,
        obstacle:impl FnMut(DVec3,DVec3,f64)->bool,scene_blocker:impl FnMut(CameraPose,f64)->Option<f64>,
        host_scene:Option<(&World,&SceneContactQuery<'_, '_>,LocalFrame,Option<RoutedGuestView>)>,
        guest_scene:Option<(&World,&SceneContactQuery<'_, '_>,LocalFrame,&ForestTool,Option<GuestEquipment>)>,
    )->Result<SessionTick,String>{
        if self.hd_combined_host_jetpack_selected(){return Err("actual V17 Host requires its explicit native driver/paid-pack motion route".into());}
        self.tick_inner_host_motion(terrain,support,input,dt_s,obstacle,scene_blocker,host_scene,guest_scene,false,None,None)
    }
    fn tick_inner_host_motion(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        input: SessionFrameInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3,DVec3,f64) -> bool,
        mut scene_blocker: impl FnMut(CameraPose, f64) -> Option<f64>,
        host_scene: Option<(
            &World,
            &SceneContactQuery<'_, '_>,
            LocalFrame,
            Option<RoutedGuestView>,
        )>,
        guest_scene: Option<(&World, &SceneContactQuery<'_, '_>, LocalFrame, &ForestTool,Option<GuestEquipment>)>,
        combined_host:bool,driver_direction:Option<DVec3>,mut host_jetpack:Option<&mut JetpackStep<'_>>,
    ) -> Result<SessionTick, String> {
        if self.station_solo_pending{return Err("actual station Solo activation still pending, gameplay tick denied".into());}
        if self.station_solo_seated{return Err("actual station Solo seat owns this frame, parked foot tick denied".into());}
        self.validate_frame(terrain, dt_s)?;
        // Extended identity/time can only be installed before gameplay.
        self.authority_started = true;
        if self.extended_active_frame.is_some(){return Err("previous extended owner frame must close before next tick".into());}
        self.external_robot_orders.clear();
        let prior_selection = self.economy().map(ForestEconomy::selected_index);
        let mut outcomes = Vec::new();
        let mut fault = None;
        let mut guest_network=if self.role()==SessionRole::Guest{Some(self.poll_confirmed_guest(false)?)}else{None};
        // A selected HD recovery may revoke the native source during this
        // exact poll. Return only received authenticated data: no new
        // predicted step, outgoing heat/equipment or stale physical read.
        if self.role()==SessionRole::Guest&&(self.hd_network_quarantined()
            ||self.hd_combined_network_terms().is_some()&&!self.guest_industry_topology_control_ready()){
            // V18 pose/Frost/time can arrive independently. Hold prediction
            // and heat until the actual native current dynamic read agrees;
            // never revoke a stable authenticated grant for mere skew.
            return Ok(self.hd_network_guest_read_tick(guest_network.take().ok_or("actual recovered/current Guest read missing")?));
        }
        let mut frame = match &mut self.authority {
            SessionAuthority::Solo {
                frost,
                economy,
                story,
                ..
            } => {
                let mut solo_receipt_sequences=Vec::new();
                let runtime = self.runtime.tick_with_sweep(
                    terrain,
                    support,
                    frost,
                    economy,
                    input.local,
                    dt_s,
                    &mut obstacle,
                    &mut scene_blocker,
                    |after, receipt| {
                        if fault.is_some() {return;}
                        match story.next_source_sequence().and_then(|sequence| {
                            story.accept_global_receipt_with_frontier(sequence,after,receipt,receipt.paid_after_m2).map(|outcome|(sequence,outcome))
                        }) {
                            Ok((sequence,outcome))=>{solo_receipt_sequences.push(sequence);outcomes.push(outcome);},
                            Err(e)=>fault=Some(e.to_string()),
                        }
                    },
                )?;
                if fault.is_none() {
                    if let Err(e) = story.validate_confirmed_area(economy.area()) {
                        fault = Some(e.to_string());
                    }
                }
                SessionTick {
                    movement: runtime.movement,
                    camera: runtime.camera,
                    grounded_distance_m: runtime.grounded_distance_m,
                    authority: SessionFrameAuthority::Solo(runtime),
                    story_outcomes: outcomes,
                    authority_fault: fault.clone(),
                    confirmed_world_frame: None,
                    configured_visual:ConfiguredVisualBatch::default(),host_local_direct:None,
                    solo_receipt_sequences,
                    host_wetness:Vec::new(),
                }
            }
            SessionAuthority::Host { host, story, marks } => {
                let seated=combined_host&&driver_direction.is_some();
                let mut enabled = !seated&&input.local.controls_enabled&&!input.local.shop_open;
                let motion = if enabled {
                    input.local.movement
                } else {
                    MovementInput {
                        crouch: self.runtime.movement().crouched(),
                        ..Default::default()
                    }
                };
                // Actual same existing zero-dt pending/modal poll. No
                // foot support/gravity/pack change from unavailable optical
                // input; a real connection event alone uses its ordinary
                // canonical confirmation, never a second simulation tick.
                let held_poll=combined_host&&dt_s==0.&&!input.local.controls_enabled&&input.local.shop.is_none();
                let(evidence,movement_fault)=if seated||held_poll{
                    if let Some(pack)=host_jetpack.as_deref_mut(){pack.suppress_input();}
                    (self.runtime.suspended_host_movement(dt_s)?,None)
                }else if combined_host{self.runtime.step_movement_only_with_evidence_and_sweep_jetpack(terrain,support,motion,dt_s,enabled,&mut obstacle,host_jetpack.as_deref_mut())?}
                    else{(self.runtime.step_movement_only_with_evidence_and_sweep(terrain,support,motion,dt_s,&mut obstacle)?,None)};
                if let Some(e)=movement_fault{enabled=false;fault=Some(format!("actual Host movement partially rejected: {e}"));}
                let movement = evidence.movement;
                let camera = evidence.camera;
                let grounded_distance = evidence.grounded_distance_m;
                let host_input = HostFrameInput {
                    host: (!seated&&fault.is_none()).then_some(HostView {
                        camera,
                        scene_blocker_m: if enabled {
                            scene_blocker(camera, f64::from(host.economy().selected().reach_m))
                        } else {
                            None
                        },
                        controls_enabled: enabled,
                    }),
                    guest: if fault.is_some()||self.industry_topology_enabled&&host.industry_topology_active_binding()
                        .is_none_or(|b|!host.industry_topology_control_ready(b)){None}else{input.trusted_guest},
                    // Ring swimming can begin on this very movement frame;
                    // the earlier input/stance gate alone then becomes stale.
                    // Preserve the actual Host/guest clock and due dispatch.
                    host_heat_held: enabled && !self.runtime.movement().swimming()
                        && !movement.entered_water && input.local.heat_held,
                };
                let movement_ok=fault.is_none();
                let prior_sequence = host.sequence();
                let mut host_wetness=Vec::new();
                let mut wetness_remaining=64usize;
                let mut observe =
                    |after: &FrostSurface,
                     delta: &crate::replica::ReplicaDelta,
                     before: &crate::thaw::BeforeTiles| {
                        if wetness_remaining>0 && delta.frost.newly_thawed_m2>0.0 && !delta.frost.changed_tiles.is_empty(){
                            let take=wetness_remaining.min(delta.frost.changed_tiles.len());
                            host_wetness.push((delta.sequence,before.bounded_delta_prefix(&delta.frost,take)));
                            wetness_remaining-=take;
                        }
                        if fault.is_some() {
                            return;
                        }
                        match story.accept_host_delta_with_frontier(
                            delta.sequence,
                            after,
                            &delta.frost,
                            before,
                            delta.authoritative_area_m2,
                        ) {
                            Ok(o) => outcomes.push(o),
                            Err(e) => fault = Some(e.to_string()),
                        }
                    };
                // Capture actual pre-dispatch Host selection generation, then
                // publish only still-current events after shop/time commit.
                let host_observed_equipment=host.prepare_remote_host_tools();
                let mut host_local_direct=None;
                // The selected HD Guest may walk independently. Its
                // current local near optical witness must ALSO remain near
                // the actual post-movement Host body. The same filtered
                // route feeds all heat/due and the equipment commit below.
                let host_scene=if self.story_wire_identity.as_ref().is_some_and(|id|id.hd_network_scene_selection().is_some()){
                    let direction=driver_direction.unwrap_or_else(||self.runtime.movement().direction());
                    let radius=terrain.radius_m();
                    host_scene.map(|(world,scene,frame,guest)|(world,scene,frame,guest.filter(|g|
                        movement_ok&&hd_action_near(direction,g.view.view.camera.origin_body,radius))))
                }else{host_scene};
                let network_result = if let Some((world, scene, frame, guest)) = host_scene {
                    let eye_height_m = if enabled {
                        self.runtime
                            .standing_ground_eye_height(terrain,support,|foot,h|obstacle(foot,foot,h))
                            .unwrap_or(0.)
                    } else {
                        0.
                    };
                    let guest=guest.filter(|g|!self.industry_topology_enabled||host.industry_topology_control_ready(g.binding));
                    let guest_configured=guest.and_then(|g|host.guest_configured_equipment(g.binding).map(|e|(g.binding,e)));
                    let mut owner = SessionHostRouter {
                        world,
                        scene,
                        frame,
                        terrain,
                        thickness: self.runtime.snow_depth_m(),
                        marks,
                        configured:&mut self.host_configured,
                        guest_configured,host_observed_equipment,configured_source:None,host_local_direct:None,
                    };
                    let result=host.tick_routed_observed(
                        terrain,
                        RoutedHostFrameInput {
                            host: host_input.host.map(|view|RoutedHostView{view,eye_height_m}),
                            guest,
                            host_heat_held: host_input.host_heat_held,
                        },
                        movement.simulated_dt_s,
                        &mut owner,
                        &mut observe,
                    );
                    host_local_direct=owner.host_local_direct;
                    result
                } else {
                    host.tick_observed(terrain, host_input, movement.simulated_dt_s, &mut observe)
                };
                drop(observe);
                let network = match network_result {
                    Ok(value) => value,
                    Err(e) => {
                        if host.sequence() != prior_sequence || fault.is_some() {
                            self.fault =
                                Some(format!("host tick failed after accepted receipt: {e}"));
                        }
                        return Err(e);
                    }
                };
                // A disconnect/rejoin can arrive on a paused transport tick.
                // Revoke only stale previous guest mount, never a new current
                // binding that accepted its own launch in this same poll.
                if let Some(event)=network.network_events.iter().rev().find(|e|matches!(e,HostEvent::Connected(_)|HostEvent::Disconnected(_))){
                    let stale=match event {
                        HostEvent::Connected(binding)=>self.host_configured.mounts.get(&crate::preview_coop::GUEST_PEER).is_some_and(|(old,_,_,_)|old!=binding),
                        HostEvent::Disconnected(_)=>true,_=>false,
                    };
                    if stale{self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);}
                }
                if self.industry_topology_enabled&&host.industry_topology_active_binding()
                    .is_none_or(|b|!host.industry_topology_control_ready(b)){
                    self.host_configured.cancel_actor(crate::preview_coop::GUEST_PEER);
                }
                // A routed callback error AFTER a canonical command advanced
                // must never be treated as an ordinary missed visual. The
                // accepted ground/empty command remains committed, and the
                // entire session stops rather than replaying that pulse.
                if host_scene.is_some() && host.sequence() != prior_sequence && fault.is_none() {
                    if let Some(e) = network
                        .local_action
                        .as_ref()
                        .and_then(|a| a.as_ref().err())
                        .cloned()
                        .or_else(|| {
                            network.network_events.iter().find_map(|e| {
                                if let HostEvent::Error(message) = e {
                                    Some(message.clone())
                                } else {
                                    None
                                }
                            })
                        })
                    {
                        fault = Some(format!(
                            "routed host command/scene fault after authority advanced: {e}"
                        ));
                    }
                }
                if fault.is_none() {
                    if let Err(e) = story.validate_confirmed_area(host.economy().area()) {
                        fault = Some(e.to_string());
                    }
                }
                if fault.is_none() && story.last_source_sequence() != host.sequence() {
                    fault =
                        Some("host story source frontier diverged from authority sequence".into());
                }
                // Only canonical stored host marks can publish. If a changed
                // frontier cannot be sent, stop rather than truncate/replay.
                if fault.is_none() {
                    if let Err(e) = self.host_objects.publish(host, marks, &network) {
                        self.object_wire_error = Some(e.clone());
                        fault = Some(format!("object publication fault: {e}"));
                    }
                }
                // No purchases after a broken story frontier; earlier paid
                // receipts are returned, never falsely rolled back.
                let shop = input.local.shop.map(|action| {
                    if fault.is_some() {
                        Err("shop blocked after authority fault".into())
                    } else {
                        host_shop(
                            host,
                            action,
                            input.local.shop_open && input.local.shop_allowed,
                        )
                    }
                });
                // Commit V9 only at the actual Host frame tail. Its parsed
                // order is not authority: the same current checked remote
                // scene/pose/time witness supplied by GlobalSessionControls
                // must still match the active binding and pre-poll equipment.
                let guest_purchase_committed=match host.commit_guest_equipment_frame(
                    host_scene.and_then(|(_,_,_,guest)|guest),movement.simulated_dt_s,fault.is_none()
                        &&network.local_action.as_ref().is_none_or(Result::is_ok)
                        &&!network.network_events.iter().any(|e|matches!(e,HostEvent::Error(_)))){
                    Ok(changed)=>changed,Err(e)=>{fault=Some(format!("V9 guest equipment frame fault: {e}"));false},
                };
                // A real guest equip-generation change revokes its previous
                // actual accepted-but-pending configured queue at frame tail.
                self.host_configured.cancel_changed_guest(host);
                // A real selection change invalidates the previous local
                // mount immediately, even when the shop paused simulation.
                // Do not keep its accepted-but-unresolved events until the
                // next positive owner tick or block an immediate save.
                if prior_selection != Some(host.economy().selected_index()) {
                    self.host_configured.cancel_actor(crate::preview_coop::HOST_PEER);
                }
                SessionTick {
                    movement,
                    camera,
                    grounded_distance_m: grounded_distance,
                    authority: SessionFrameAuthority::Host { network, shop, guest_purchase_committed },
                    story_outcomes: outcomes,
                    authority_fault: fault.clone(),
                    confirmed_world_frame: None,
                    configured_visual:ConfiguredVisualBatch::default(),host_local_direct,
                    solo_receipt_sequences:Vec::new(),
                    host_wetness,
                }
            }
            SessionAuthority::Guest { guest } => {
                let network=guest_network.take().ok_or("actual Guest transport read missing")?;
                let topology_ready=guest.industry_topology_control_ready();
                // Recheck actual same authenticated pose after this poll,
                // not the old pre-poll client controls sample. Keep
                // movement prediction separate from heat/shop permission.
                let optical_near=self.story_wire_identity.as_ref().is_none_or(|id|id.hd_network_scene_selection().is_none())
                    ||guest.confirmed_guest_foot_pose().zip(guest.confirmed_host_foot_pose()).is_some_and(|(local,remote)|
                        hd_action_near(DVec3::from_array(local.foot_body),DVec3::from_array(remote.foot_body),terrain.radius_m()));
                let enabled = guest.surface().is_some()
                    && topology_ready
                    && input.local.controls_enabled
                    && !input.local.shop_open;
                let motion = if enabled {
                    input.local.movement
                } else {
                    MovementInput {
                        crouch: self.runtime.movement().crouched(),
                        ..Default::default()
                    }
                };
                let evidence = self.runtime.step_movement_only_with_evidence_and_sweep(
                    terrain,
                    support,
                    motion,
                    dt_s,
                    &mut obstacle,
                )?;
                let movement = evidence.movement;
                let camera = evidence.camera;
                let grounded_distance = evidence.grounded_distance_m;
                // Prediction can still be presented smoothly. A native guest
                // opted into confirmed poses must never heat from predicted or
                // stale local coordinates; wait for its current-session witness.
                let heat_camera = if guest_scene.is_some() || guest.pose_replication_enabled() || guest.fleet_pose_capability() {
                    guest
                        .confirmed_guest_foot_pose()
                        .map(crate::global_coop_adapter::body_pose_camera)
                } else {
                    Some(camera)
                };
                let equipment_order=if topology_ready&&guest.guest_equipment_opted(){input.local.shop.map(|action|{
                    if !optical_near{return Err("selected HD Guest equipment requires actual current near optical source".into());}
                    let Some((_,_,_,tool,Some(expected)))=guest_scene else{return Err("V9 shop lacks validated actual guest scene/catalogue".into());};
                    if !input.local.shop_open||!input.local.shop_allowed||dt_s<=0.||guest.confirmed_guest_foot_pose().is_none()
                        ||self.guest_objects.as_ref().and_then(|state|state.current(guest,self.guest_binding)).is_none()
                        ||!expected.validate_for(if guest.guest_configured_equipment_opted(){EquipmentWireMode::ConfiguredV10}else{EquipmentWireMode::DirectV9})
                        ||tool.id!=EQUIPMENT_IDS[usize::from(expected.index)]{
                        return Err("V9 shop not ready in current confirmed guest scene".into());
                    }
                    let(index,kind)=match action{ShopAction::Purchase(i)=>(i,EquipmentOrderKind::Purchase),
                        ShopAction::Select(i)=>(i,EquipmentOrderKind::Equip),ShopAction::PurchaseAndSelect(i)=>(i,EquipmentOrderKind::PurchaseAndEquip)};
                    guest.request_equipment_order(expected,kind,index)
                })}else{None};
                let heat_request = input
                    .guest_intent_display_reach_m
                    .filter(|_| optical_near && enabled && input.local.heat_held && heat_camera.is_some())
                    .map(|reach| {
                        if !reach.is_finite() || reach <= 0. {
                            return Err("invalid guest display reach".into());
                        }
                        let camera = heat_camera.ok_or("confirmed guest pose unavailable")?;
                        if let Some((world, scene, frame, tool, equipment)) = guest_scene {
                            // Re-check the active binding/replica after poll.
                            // No private/fabricated fallback marks or predicted
                            // camera, and no display-only hit grants authority.
                            if self.guest_objects.as_ref()
                                .and_then(|state| state.current(guest, self.guest_binding)).is_none()
                            {
                                return Ok(None);
                            }
                            let Some(pose) = guest.confirmed_guest_foot_pose().copied() else {
                                return Ok(None);
                            };
                            let Some(frost) = guest.surface() else { return Ok(None) };
                            if !tool.supported || reach.to_bits() != f64::from(tool.reach_m).to_bits() {
                                return Err("invalid guest scene tool reach".into());
                            }
                            if guest.guest_equipment_opted(){
                                let Some(expected)=equipment else{return Ok(None);};
                                let Some(snapshot)=guest.guest_equipment_snapshot()else{return Ok(None);};
                                let mode=if guest.guest_configured_equipment_opted(){EquipmentWireMode::ConfiguredV10}else{EquipmentWireMode::DirectV9};
                                let index=usize::from(expected.index);
                                if snapshot.equipped!=expected||guest.guest_equipment_pending().is_some()||!expected.validate_for(mode)
                                    ||tool.id!=EQUIPMENT_IDS[index]||matches!(&tool.effect,ForestHeatEffect::Configured(_))!=(index>=DIRECT_COUNT){return Ok(None);}
                            }
                            let eye_height_m = standing_scene_eye_height(
                                terrain, support, &pose, self.runtime.settings().stand_body_m,
                                |foot,h|obstacle(foot,foot,h),
                            );
                            let body=BodyHeatAim{frame,origin:camera.origin_body,forward:camera.forward,eye_height_m};
                            // Actual read-only current Host profile also carries the
                            // researched effective radius; do not infer it from level zero.
                            let target=if let Some(token)=equipment.filter(|_|guest.guest_equipment_opted()){
                                let Some(offer)=guest.guest_equipment_snapshot().and_then(|s|s.offer(usize::from(token.index)))else{return Ok(None)};
                                resolve_heat_target_with_radius(world,scene,terrain,frost,tool,body,self.runtime.snow_depth_m(),offer.radius_m)
                            }else{resolve_heat_target(world,scene,terrain,frost,tool,body,self.runtime.snow_depth_m())}
                            .map_err(|e|format!("guest scene contact: {e:?}"))?;
                            if guest.guest_equipment_opted(){
                                let Some(expected)=equipment else{return Ok(None);};
                                let hint=match target{
                                    SessionHeatTarget::Ground(_)|SessionHeatTarget::Object(_)=>{
                                        let Some(direction)=guest_scene_hint(target)else{return Ok(None);};ActionHint::EligibleDirection(direction.to_array())
                                    }
                                    SessionHeatTarget::ExposedGround(_)|SessionHeatTarget::Blocked{..}|SessionHeatTarget::Miss=>ActionHint::NoEligible,
                                };
                                return guest.request_equipment_action(expected,hint);
                            }
                            if guest.guest_action_opted(){
                                if !guest.guest_action_ready()||tool.id!="atem"{return Ok(None);}
                                let hint=match target{
                                    SessionHeatTarget::Ground(_)|SessionHeatTarget::Object(_)=>{
                                        let Some(direction)=guest_scene_hint(target)else{return Ok(None);};
                                        ActionHint::EligibleDirection(direction.to_array())
                                    }
                                    SessionHeatTarget::ExposedGround(_)|SessionHeatTarget::Blocked{..}|SessionHeatTarget::Miss=>ActionHint::NoEligible,
                                };
                                return guest.request_guest_action(hint);
                            }
                            return match guest_scene_hint(target) {
                                Some(direction) => guest.request_routed_heat_hint(direction),
                                None => Ok(None),
                            };
                        }
                        if guest.guest_action_opted()||guest.guest_equipment_opted(){return Ok(None);} // no scene/predicted fallback
                        guest.request_visible_heat(
                            terrain,
                            HostView {
                                camera,
                                scene_blocker_m: scene_blocker(camera, reach),
                                controls_enabled: true,
                            },
                            reach,
                        )
                    });
                SessionTick {
                    movement,
                    camera,
                    grounded_distance_m: grounded_distance,
                    authority: SessionFrameAuthority::Guest {
                        network,
                        heat_request,
                        shop_denied: input.local.shop.is_some()&&equipment_order.as_ref().is_none_or(Result::is_err),
                        equipment_order,
                    },
                    story_outcomes: outcomes,
                    authority_fault: None,
                    confirmed_world_frame: None,
                    configured_visual:ConfiguredVisualBatch::default(),host_local_direct:None,
                    solo_receipt_sequences:Vec::new(),
                    host_wetness:Vec::new(),
                }
            }
        };
        if fault.is_some() {
            self.fault = fault;
        }
        let other_committed = prior_selection != self.economy().map(ForestEconomy::selected_index);
        self.commit_confirmed_world_time(&mut frame,other_committed);
        if self.fault.is_some(){self.invalidate_configured_scene();}
        frame.configured_visual=self.take_configured_visual_batch();
        Ok(frame)
    }

    fn checkpoint_context<'a>(&'a self, layout: &'a ForestLayout) -> CheckpointContext<'a> {
        CheckpointContext {
            profile: &self.profile,
            layout,
            story_settings: &self.story_settings,
            asset_root: &self.asset_root,
            sandbox: self.sandbox,
        }
    }
    /// Read-after-tick durable state from the real one live authority. Guest
    /// cannot write a checkpoint. Do not use a previous render/frame snapshot.
    pub fn capture_checkpoint(&self, layout: &ForestLayout) -> Result<GlobalCheckpoint, String> {
        if self.hd_sandbox_scene.is_some(){return Err("ephemeral original HD Sandbox is never checkpointed".into());}
        if self.compact_tool_only_profile.is_some(){
            return Err("explicit compact authority requires compact checkpoint, never legacy leaf snapshot".into());
        }
        if self.extended_authority.is_some() || self.world_time.is_some() {
            return Err("extended authority requires schema-3 capture; legacy checkpoint would discard it".into());
        }
        if let Some(e) = &self.fault {
            return Err(format!("checkpoint blocked after authority fault: {e}"));
        }
        if self.solo_configured.pending_count()>0 || !self.host_configured.tokens.is_empty() {
            return Err("checkpoint blocked while an accepted configured heat action is pending".into());
        }
        let context = self.checkpoint_context(layout);
        match &self.authority {
            SessionAuthority::Solo {
                frost,
                economy,
                story,
                marks,
            } => global_checkpoint::capture_global_checkpoint_with_objects(
                &context, frost, economy, story, None, marks,
            ),
            SessionAuthority::Host { host, story, marks } => {
                global_checkpoint::capture_global_checkpoint_with_objects(
                    &context,
                    host.surface(),
                    host.economy(),
                    story,
                    Some(&host.snapshot()),
                    marks,
                )
            }
            SessionAuthority::Guest { .. } => {
                Err("read-only guest cannot capture host checkpoint".into())
            }
        }
    }
    /// Actual current compact owner only, after the same canonical tick.
    /// No fabricated extended state or pending configured shot may be
    /// silently dropped into this tool-only container.
    pub fn capture_compact_solo_checkpoint(&self,layout:&ForestLayout)->Result<CompactCheckpointRead<'_>,String>{
        if self.role()!=SessionRole::Solo{return Err("compact Solo capture requires actual Solo".into());}
        self.capture_compact_tool_only_checkpoint(layout)
    }
    pub fn capture_compact_tool_only_checkpoint(&self,layout:&ForestLayout)->Result<CompactCheckpointRead<'_>,String>{
        let selected=self.compact_tool_only_profile.ok_or("explicit compact direct tool-only authority not selected")?;
        if self.extended_authority.is_some()||self.world_time.is_some()||self.extended_configured_heat
            ||self.solo_configured.pending_count()>0||!self.host_configured.tokens.is_empty()
        {
            return Err("compact tool-only capture would discard another owner or accepted configured action".into());
        }
        if let Some(e)=&self.fault{return Err(format!("compact checkpoint blocked after authority fault: {e}"));}
        let (frost,economy,story,marks,host)=match &self.authority{
            SessionAuthority::Solo{frost,economy,story,marks}=>(frost,economy,story,marks,None),
            SessionAuthority::Host{host,story,marks}=>{
                if !self.compact_network_selected(){return Err("foreign selected compact Host".into());}
                let actual=host.compact_authority().ok_or("missing actual compact Host authority")?;
                (host.surface(),host.economy(),story,marks,Some(actual))
            }
            SessionAuthority::Guest{..}=>return Err("read-only Guest cannot capture compact authority".into()),
        };
        let profile=global_checkpoint::compact_checkpoint_profile(
            global_checkpoint::global_checkpoint_network_profile(&self.profile,economy,&self.story_settings)?)?;
        if profile!=selected||!frost.is_compact()||economy.compact_paid_area_bits().is_none(){
            return Err("compact selected authority/profile/paid frontier mismatch".into());
        }
        let snapshot=marks.snapshot();
        let objects=(!snapshot.entries.is_empty()).then_some(snapshot);
        global_checkpoint::capture_compact_tool_only(&self.checkpoint_context(layout),frost,economy,story,host,objects,false)
    }

    /// F5 integration hook: run synchronously after the accepted gameplay
    /// tick on that same resource. Existing codec writes exactly one atomic
    /// checkpoint, including story and host frontier, never a second paid save.
    pub fn save_checkpoint(&self, path: &Path, layout: &ForestLayout) -> Result<(), String> {
        if self.compact_tool_only_profile.is_some(){
            let read=self.capture_compact_tool_only_checkpoint(layout)?;
            return global_checkpoint::write_compact_checkpoint(path,&self.checkpoint_context(layout),&read,
                Self::COMPACT_SOLO_LIMITS,global_checkpoint::MAX_COMPACT_CHECKPOINT_BYTES);
        }
        let checkpoint = self.capture_checkpoint(layout)?;
        global_checkpoint::write_global_checkpoint(
            path,
            &self.checkpoint_context(layout),
            &checkpoint,
        )
    }
    /// Initial create: use the same validated authority capture but the
    /// checkpoint writer's no-clobber publication path.
    pub fn save_new_checkpoint(&self, path: &Path, layout: &ForestLayout) -> Result<(), String> {
        if self.compact_tool_only_profile.is_some(){
            let read=self.capture_compact_tool_only_checkpoint(layout)?;
            return global_checkpoint::write_compact_checkpoint_new(path,&self.checkpoint_context(layout),&read,
                Self::COMPACT_SOLO_LIMITS,global_checkpoint::MAX_COMPACT_CHECKPOINT_BYTES);
        }
        let checkpoint = self.capture_checkpoint(layout)?;
        global_checkpoint::write_global_checkpoint_new(
            path,
            &self.checkpoint_context(layout),
            &checkpoint,
        )
    }
}
#[cfg(test)]
mod scene_display_tests {
    use super::*;
    use crate::{
        global_decor_stream::DecorLod,
        global_decor_stream::DecorId,
        global_heat::GroundContact,
        global_object_frost::{ActiveObjectGeometry, ObjectFrostSite, ObjectSurface},
        layout::VegetationId,
    };
    use bevy::math::Vec3;

    #[test]
    fn configured_resolution_memo_hits_only_exact_current_inputs_and_never_errors(){
        let aim=RuntimeHeatAim{camera:CameraPose{origin_body:DVec3::new(1.0,2.0,3.0),forward:DVec3::X,up:DVec3::Y,right:DVec3::Z},standing_eye_m:None,snow_depth_m:0.15};
        let key=SoloConfiguredResolveKey::current(13,16.0,aim);
        let cache=std::cell::Cell::new(None);
        let expected=SessionHeatTarget::Blocked{distance_m:0.5};
        assert_eq!(resolve_configured_memo(&cache,Some(key),||Ok(expected)),Ok(expected));
        assert_eq!(resolve_configured_memo(&cache,Some(key),||panic!("identical query repeated")),Ok(expected));
        let mut changed=aim;changed.camera.origin_body.x=f64::from_bits(aim.camera.origin_body.x.to_bits()+1);
        assert_ne!(key,SoloConfiguredResolveKey::current(13,16.0,changed));
        changed=aim;changed.camera.forward.y=-0.0;
        assert_ne!(key,SoloConfiguredResolveKey::current(13,16.0,changed));
        changed=aim;changed.standing_eye_m=Some(1.5);
        assert_ne!(key,SoloConfiguredResolveKey::current(13,16.0,changed));
        changed=aim;changed.snow_depth_m=0.16;
        assert_ne!(key,SoloConfiguredResolveKey::current(13,16.0,changed));
        assert_ne!(key,SoloConfiguredResolveKey::current(12,16.0,aim));
        assert_ne!(key,SoloConfiguredResolveKey::current(13,17.0,aim));
        let changed=SoloConfiguredResolveKey::current(13,17.0,aim);
        assert!(resolve_configured_memo(&cache,Some(changed),||Err("denied".into())).is_err());
        assert!(cache.get().is_none());
        assert_eq!(resolve_configured_memo(&cache,Some(key),||Ok(SessionHeatTarget::Miss)),Ok(SessionHeatTarget::Miss));
        assert_eq!(resolve_configured_memo(&cache,None,||Ok(expected)),Ok(expected));
        assert!(cache.get().is_none());
    }

    #[test]
    fn guest_scene_hint_uses_live_hit_not_rest_and_denies_dry_or_blocked() {
        let ground = GroundContact { point: DVec3::X * 100., direction: DVec3::X, distance_m: 0.5 };
        assert_eq!(guest_scene_hint(SessionHeatTarget::Ground(ground)), Some(DVec3::X));
        assert_eq!(guest_scene_hint(SessionHeatTarget::ExposedGround(ground)), None);
        assert_eq!(guest_scene_hint(SessionHeatTarget::Blocked { distance_m: 0.5 }), None);
        assert_eq!(guest_scene_hint(SessionHeatTarget::Miss), None);
        let entity = World::new().spawn_empty().id();
        let id = DecorId::Vegetation(VegetationId(1));
        let surface = ObjectSurface::VegetationSnow;
        let hit = ObjectFrostContact {
            site: ObjectFrostSite { id, surface, model_point: DVec3::ZERO, object_point_m: Vec3::ZERO, body_point: DVec3::X * 100. },
            geometry: ActiveObjectGeometry { id, lod: DecorLod::Lod0, surface, root: entity, slot: entity, scene: entity, mesh: entity },
            distance_m: 0.3,
            live_body_point: DVec3::Y * 100.,
            body_normal: DVec3::Y,
        };
        assert_eq!(guest_scene_hint(SessionHeatTarget::Object(hit)), Some(DVec3::Y));
    }
}

fn host_shop(
    host: &mut GlobalCoopHost,
    action: ShopAction,
    allowed: bool,
) -> Result<ShopOutcome, String> {
    if !allowed {
        return Err("host shop action outside authorized access".into());
    }
    let (index, purchase, select) = match action {
        ShopAction::Purchase(i) => (i, true, false),
        ShopAction::Select(i) => (i, false, true),
        ShopAction::PurchaseAndSelect(i) => (i, true, true),
    };
    let purchased = if purchase {
        host.purchase(index, true)?
    } else {
        false
    };
    if select {
        host.select_host(index, true)?;
    }
    Ok(ShopOutcome {
        purchased,
        selected_index: host.economy().selected_index(),
    })
}
