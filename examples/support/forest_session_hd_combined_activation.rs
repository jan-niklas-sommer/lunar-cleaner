//! V17 one actual native combined lifecycle. The station and industry own
//! their real roots; this coordinator only joins current typed witnesses and
//! calls the existing authenticated core release/ACK/Grant once. No V16
//! fallback, guessed topology, second wallet, or dynamic robot admission.
use super::*;
use crate::{
    global_extended_checkpoint::{CombinedStationIndustryRead,ExtendedSceneWitness,station::{FrozenStationSelection,StationStage}},
    global_extended_owner::{ExtendedSessionOwner,HdCombinedGuestTerms,GuestHdCombinedTopologyRead,HdCombinedNativeSceneWitness,HostHdCombinedTopologyRequest},
    global_peer_movement::HostSpawn,
    global_session_bridge::{HdNetworkActivationFrontier,HdNetworkActivationWitness,HdCombinedActivationWitness},
    global_world_time::WorldTimeSnapshot,
    global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank,
    native_station::{CombinedStationScene,CombinedStationPhysicalRead},
    native_industry_scene::{CombinedIndustryScene,CombinedIndustryPhysicalRead},
    preview_world_support::NormalHomebasePlan,
};

/// The exact independently validated Guest immutable source terms. Never
/// put a mutable ExtendedSessionOwner, IndustryState or Fleet on Guest.
#[derive(Resource)]
pub(super) struct CombinedGuestTerms(pub(super) HdCombinedGuestTerms);
const BODY_RADIUS_M:f64=0.30;
fn selected(world:&World)->bool{world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some())}
fn body_blocked(world:&World,foot:DVec3,height:f64)->bool{
    let Some(up)=foot.try_normalize()else{return true;};
    if !height.is_finite()||height<=2.*BODY_RADIUS_M{return true;}
    let center=foot+up*(height*0.5);
    world.get_resource::<native_industry_scene::IndustryPresentation>().is_none_or(|p|p.blocks_body(center,BODY_RADIUS_M,height*0.5))
        ||world.get_resource::<native_robots::RobotPresentation>().is_none_or(|r|r.blocks_body(center,BODY_RADIUS_M,height*0.5))
}
fn current_foot(world:&World,play:&NativeSessionPlay,station:&CombinedStationPhysicalRead)->Option<NativeNormalFootStamp>{
    let view=world.get_resource::<WorldView>()?;
    let plan=native_homebase::ready_plan_network(world,play)?;
    let foot=native_hd_network_activation::current_local_foot(world,play)?;
    let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    if foot.world!=station.world()||foot.source!=station.source()||!body.grounded
        ||view.terrain.sample(foot.foot.try_normalize()?)?.water!=terrain::WaterKind::Dry
        ||!view.support.normal_vehicle_support_ready(plan,station.stage().paid_wings().len())
        ||body_blocked(world,foot.foot,foot.height_m){return None;}
    Some(foot)
}
fn host_dynamic_empty(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<bool,String>{
    let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual V17 Host Fleet missing")?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual V17 Host original Fleet bank missing")?;
    let gate=world.get_resource::<native_fleet::NativeFleetFrame>().ok_or("actual V17 Host Fleet binding missing")?;
    if !gate.station_attachment_current(play,fleet,bank)||owner.station_fleet_model_tag()!=bank.profile_tag()
        ||owner.station_fleet_model_terms()!=bank.frozen_bytes(){return Err("actual V17 Host Fleet source differs".into());}
    if fleet.wood_pose_key().is_some()||fleet.seated()||fleet.garage_open()
        ||owner.industry().is_none_or(|i|!i.robots().robots().is_empty())
        ||world.get_resource::<native_robots::RobotPresentation>().is_none_or(|r|r.has_rows())
        ||owner.jetpack_owned()&&owner.jetpack_thrust()!=Some(0.)
        ||!owner.jetpack_owned()&&(owner.jetpack_record().is_some()||owner.jetpack_thrust().is_some()){
        return Ok(false); // actual dynamic proof not yet supported by static topology lane
    }
    let read=native_fleet::NativeFleetBodyRead::current(world,play)?;
    Ok(read.matches(&play.bridge)&&native_fleet::originals_ready(world,&play.root)?
        &&native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile())
        &&native_jetpack::combined_host_source_current(world,play,owner))
}
fn guest_dynamic_empty(world:&World,play:&NativeSessionPlay,terms:&HdCombinedGuestTerms,read:&GuestHdCombinedTopologyRead)->Result<bool,String>{
    if world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>()||play.bridge.economy().is_some(){
        return Err("actual V17 Guest owns mutable authority".into());}
    let Some(candidate)=read.candidate(&play.bridge)else{return Ok(false);};
    if candidate.structural().requires_dynamic_robot_proof()||world.get_resource::<native_robots::RobotPresentation>().is_none_or(|r|r.has_rows()){
        return Ok(false);}
    Ok(native_fleet::hd_combined_guest_ready(world,play,terms)?
        &&matches!(native_fleet::current_guest_hd_body_for_topology(world,play),Ok(None))
        &&native_robots::RobotModels::matches_support_profile(world,Some(terms.robot_track_profile()))
        &&native_jetpack::combined_guest_source_current(world,play,terms))
}

/// One private same-call composite, never an externally chosen Ready flag.
struct NativeSceneRead{
    station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead,foot:NativeNormalFootStamp,
    role:SessionRole,time:WorldTimeSnapshot,object:global_object_frost::ObjectPresentationStamp,
}
impl NativeSceneRead{
    fn current(world:&World,play:&NativeSessionPlay,station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead)->Option<Self>{
        let foot=current_foot(world,play,&station)?;
        let time=play.bridge.confirmed_world_time()?;let object=play.object_stamp?;
        if station.world()!=industry.world()||station.source()!=industry.source()||station.frame()!=industry.frame()
            ||station.frame()!=time.confirmed_frame||play.bridge.extended_active_frame().is_some(){return None;}
        let r=Self{station,industry,foot,role:play.bridge.role(),time,object};
        r.same(&play.bridge,&r.station).then_some(r)
    }
    fn same(&self,bridge:&GlobalSessionBridge,station:&CombinedStationPhysicalRead)->bool{
        if !std::ptr::eq(station,&self.station)||bridge.role()!=self.role||bridge.fault().is_some()
            ||bridge.extended_world_identity()!=Some(station.world())||bridge.source_sequence()!=Some(station.source())
            ||bridge.confirmed_world_time()!=Some(self.time)||bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=Some(self.object)
            ||bridge.extended_active_frame().is_some()||bridge.hd_combined_network_terms().is_none_or(|(_,s,_)|s!=station.terms()){
            return false;}
        let pose=match self.role{
            SessionRole::Host=>Some(global_coop_adapter::body_pose_from_movement(bridge.runtime().movement(),bridge.runtime().settings())),
            SessionRole::Guest=>bridge.confirmed_guest_body_pose().copied(),SessionRole::Solo=>None,
        };
        pose.is_some_and(|p|p.grounded&&DVec3::from_array(p.foot_body)==self.foot.foot
            &&bridge.runtime().settings().body(p.crouched).to_bits()==self.foot.height_m.to_bits())
    }
}
impl HdCombinedNativeSceneWitness for NativeSceneRead{
    fn matches_host_pending(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->bool{
        self.same(bridge,station)&&station.matches_host_pending(bridge,owner)&&self.industry.matches_host_pending(bridge,owner,station)
    }
    fn matches_host_request(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest,station:&CombinedStationPhysicalRead)->bool{
        self.same(bridge,station)&&!request.structural().requires_dynamic_robot_proof()&&station.matches_host_request(bridge,request)
            &&self.industry.matches_host_request(bridge,request,station)
    }
    fn matches_guest(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->bool{
        self.same(bridge,station)&&read.candidate(bridge).is_some_and(|c|!c.structural().requires_dynamic_robot_proof())
            &&station.matches_guest(bridge,read)&&self.industry.matches_guest(bridge,read,station)
    }
}
struct ActivationRead<'a>{native:&'a NativeSceneRead,frontier:HdNetworkActivationFrontier,spawn:Option<HostSpawn>}
impl HdNetworkActivationWitness for ActivationRead<'_>{
    fn hd_activation_frontier(&self)->&HdNetworkActivationFrontier{&self.frontier}
    fn hd_verified_guest_spawn(&self)->Option<HostSpawn>{self.spawn}
}
impl HdCombinedActivationWitness for ActivationRead<'_>{
    fn hd_combined_station_terms(&self)->&[u8]{self.native.station.terms()}
    fn hd_combined_paid_wings(&self)->usize{self.native.station.stage().paid_wings().len()}
}
fn activation_read<'a>(world:&World,play:&NativeSessionPlay,native:&'a NativeSceneRead)->Option<ActivationRead<'a>>{
    let frontier=play.bridge.hd_network_activation_frontier()?;
    let spawn=match play.bridge.role(){
        SessionRole::Host=>Some(native_hd_network_activation::combined_host_spawn(world,play,|f,h|body_blocked(world,f,h))?),
        SessionRole::Guest=>None,SessionRole::Solo=>return None,
    };
    let proof=ActivationRead{native,frontier,spawn};
    play.bridge.matches_hd_combined_activation(&proof).then_some(proof)
}

#[derive(Clone,Copy)]
enum HostPhase<'a>{Pending,Live,Request(&'a HostHdCombinedTopologyRequest)}
fn required(world:&World)->Result<(),String>{
    if !(world.contains_resource::<NativeSessionPlay>()&&world.contains_resource::<WorldView>()
        &&world.contains_resource::<CombinedStationScene>()&&world.contains_resource::<CombinedIndustryScene>()){
        return Err("actual V17 native scene owners missing".into());}
    Ok(())
}
/// The same native Station and Industry scene owners are scoped only during
/// their existing mutations, then restored before the immutable proof read.
fn sync_host(world:&mut World,phase:HostPhase<'_>)->Result<Option<CombinedStationPhysicalRead>,String>{
    required(world)?;if !world.contains_resource::<ExtendedSessionOwner>(){return Err("actual V17 Host owner missing".into());}
    world.resource_scope(|w,play:Mut<NativeSessionPlay>|w.resource_scope(|w,owner:Mut<ExtendedSessionOwner>|{
        let station=w.resource_scope(|w,mut stations:Mut<CombinedStationScene>|w.resource_scope(|w,mut view:Mut<WorldView>|match phase{
            HostPhase::Pending=>stations.sync_host_pending(w,&mut view,&play,&owner),
            HostPhase::Live=>stations.sync_host_live(w,&mut view,&play,&owner),
            HostPhase::Request(r)=>stations.sync_host_request(w,&mut view,&play,&owner,r),
        }))?;
        let Some(station)=station else{return Ok(None);};
        let actual=w.resource_scope(|w,mut scene:Mut<CombinedIndustryScene>|match phase{
            HostPhase::Pending=>scene.sync_host_pending(w,&play,&owner,&station),
            HostPhase::Live=>scene.sync_host_live(w,&play,&owner,&station),
            HostPhase::Request(r)=>scene.sync_host_request(w,&play,&owner,r,&station),
        })?;
        Ok(actual.then_some(station))
    }))
}
fn sync_guest(world:&mut World)->Result<Option<CombinedStationPhysicalRead>,String>{
    required(world)?;
    if !world.contains_resource::<CombinedGuestTerms>()||!world.contains_resource::<GuestHdCombinedTopologyRead>()
        ||world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>(){
        return Err("actual V17 Guest read-only terms/scene missing".into());}
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource_scope(|w,mut read:Mut<GuestHdCombinedTopologyRead>|{
        read.sync(&mut play.bridge)?;
        let station=w.resource_scope(|w,mut stations:Mut<CombinedStationScene>|w.resource_scope(|w,mut view:Mut<WorldView>|
            stations.sync_guest(w,&mut view,&play,&read)))?;
        let Some(station)=station else{return Ok(None);};
        let actual=w.resource_scope(|w,mut scene:Mut<CombinedIndustryScene>|scene.sync_guest(w,&play,&read,&station))?;
        Ok(actual.then_some(station))
    }))
}
fn host_pending(world:&mut World)->Result<bool,String>{
    let Some(station)=sync_host(world,HostPhase::Pending)?else{return Ok(false);};
    let (native,plan)={
        let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
        if !native_fleet::hd_combined_host_ready(world,play,owner)?||!host_dynamic_empty(world,play,owner)?{return Ok(false);}
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_host_pending(world,play,owner,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,play,station,industry)else{return Ok(false);};
        let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).cloned()else{return Ok(false);};
        (native,plan)
    };
    let Some(proof)=activation_read(world,world.resource::<NativeSessionPlay>(),&native)else{return Ok(false);};
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource_scope(|w,mut owner:Mut<ExtendedSessionOwner>|{
        let view=w.resource::<WorldView>();let NativeSessionPlay{bridge,controls,..}=&mut *play;
        owner.release_hd_combined_host_activation(bridge,controls,&proof,&native.station,&native,&view.terrain,&view.layout,&view.support,&plan)
    }))?;
    Ok(true)
}
fn host_request(world:&mut World,request:&HostHdCombinedTopologyRequest)->Result<bool,String>{
    let Some(station)=sync_host(world,HostPhase::Request(request))?else{return Ok(false);};
    let native={
        let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
        if request.structural().requires_dynamic_robot_proof()||!host_dynamic_empty(world,play,owner)?{return Ok(false);}
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_host_request(world,play,owner,request,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,play,station,industry)else{return Ok(false);};native
    };
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
        w.resource::<ExtendedSessionOwner>().grant_hd_combined_topology(&mut play.bridge,&native.station,&native)
    })
}
fn guest_step(world:&mut World,release:bool)->Result<bool,String>{
    let Some(station)=sync_guest(world)?else{return Ok(false);};
    let native={
        let play=world.resource::<NativeSessionPlay>();let terms=&world.resource::<CombinedGuestTerms>().0;
        let read=world.resource::<GuestHdCombinedTopologyRead>();
        if !guest_dynamic_empty(world,play,terms,read)?{return Ok(false);}
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_guest(world,play,read,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,play,station,industry)else{return Ok(false);};native
    };
    if !world.resource::<NativeSessionPlay>().bridge.guest_hd_combined_topology_acknowledged(){
        world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|
            w.resource::<GuestHdCombinedTopologyRead>().acknowledge(&mut play.bridge,&native.station,&native))?;
        return Ok(false); // wait for actual new authenticated Grant
    }
    if !world.resource::<NativeSessionPlay>().bridge.guest_industry_topology_control_ready(){return Ok(false);}
    if !release{return Ok(true);}
    let Some(proof)=activation_read(world,world.resource::<NativeSessionPlay>(),&native)else{return Ok(false);};
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
        let NativeSessionPlay{bridge,controls,..}=&mut *play;
        w.resource::<GuestHdCombinedTopologyRead>().release_hd_combined_guest_activation(bridge,controls,&proof,&native.station,&native)
    })?;Ok(true)
}
/// Called only from the actual Fieldbook selected wait. Host and Guest have
/// one canonical quarantined pair/read until their own actual core release.
pub(super) fn advance_pending(world:&mut World)->Result<bool,String>{
    if !selected(world){return Err("foreign V17 native activation request".into());}
    let play=world.resource::<NativeSessionPlay>();
    if !play.bridge.hd_network_quarantined(){return Err("actual V17 activation already consumed".into());}
    let released=match play.bridge.role(){SessionRole::Host=>host_pending(world),SessionRole::Guest=>guest_step(world,true),SessionRole::Solo=>Err("V17 has no Solo route".into())}?;
    if released{publish_static(world);}Ok(released)
}
fn revoke(world:&mut World)->Result<(),String>{
    if !world.contains_resource::<NativeSessionPlay>(){return Ok(());}
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|match play.bridge.role(){
        SessionRole::Host=>{if let Some(b)=play.bridge.host_industry_topology_binding(){play.bridge.revoke_host_hd_combined_topology(b)?;}Ok(())},
        SessionRole::Guest=>{
            if w.contains_resource::<GuestHdCombinedTopologyRead>(){w.resource_scope(|_,mut read:Mut<GuestHdCombinedTopologyRead>|read.revoke(&mut play.bridge))?;}Ok(())
        },SessionRole::Solo=>Ok(()),
    })
}
/// Current closed, actual published static geometry, for the existing near
/// V17 movement/contact gate. No V16/far ray or dynamic proof can enter.
pub(super) fn current_static_ready(world:&World,play:&NativeSessionPlay)->bool{
    if play.bridge.hd_combined_network_terms().is_none()||play.bridge.hd_network_quarantined()||play.bridge.extended_active_frame().is_some(){return false;}
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(stations)=world.get_resource::<CombinedStationScene>()else{return false;};
    let Some(industry)=world.get_resource::<CombinedIndustryScene>()else{return false;};
    match play.bridge.role(){
        SessionRole::Host=>{
            let Some(owner)=world.get_resource::<ExtendedSessionOwner>()else{return false;};
            // While an exact peer ACK is pending, the real closed request
            // proof owns this phase. Idle poll remains available; no gameplay
            // advances against that pending physical snapshot.
            if play.bridge.pending_host_hd_combined_topology_ack().is_some(){return false;}
            stations.current_host_live(world,view,play,owner).is_some_and(|s|industry.current_host_live(world,play,owner,&s).is_some())
        },
        SessionRole::Guest=>{
            let Some(read)=world.get_resource::<GuestHdCombinedTopologyRead>()else{return false;};
            play.bridge.guest_industry_topology_control_ready()&&stations.current_guest(world,view,play,read)
                .is_some_and(|s|industry.current_guest(world,play,read,&s).is_some())
        },SessionRole::Solo=>false,
    }
}
/// Only a presentation cache of the actual independently verified current
/// closed static source. The exclusive dispatch separately re-reads roots.
#[derive(Resource)]
pub(super) struct CombinedStaticRead{
    world:replica::WorldIdentity,role:SessionRole,source:u64,time:WorldTimeSnapshot,object:global_object_frost::ObjectPresentationStamp,frame:LocalFrame,
}
impl CombinedStaticRead{
    pub(super) fn matches(&self,play:&NativeSessionPlay,frame:LocalFrame)->bool{
        let bridge=&play.bridge;
        bridge.hd_combined_network_terms().is_some()&&!bridge.hd_network_quarantined()&&!play.fatal_visual&&bridge.fault().is_none()
            &&bridge.extended_world_identity()==Some(self.world)&&bridge.role()==self.role&&bridge.source_sequence()==Some(self.source)
            &&bridge.confirmed_world_time()==Some(self.time)&&play.object_stamp==Some(self.object)&&frame==self.frame
            &&bridge.extended_active_frame().is_none()&&match self.role{
                SessionRole::Host=>bridge.pending_host_hd_combined_topology_ack().is_none(),
                SessionRole::Guest=>bridge.guest_industry_topology_control_ready(),SessionRole::Solo=>false,
            }
    }
}
fn publish_static(world:&mut World){
    world.remove_resource::<CombinedStaticRead>();
    let read=(||{let p=world.get_resource::<NativeSessionPlay>()?;
        if !current_static_ready(world,p){return None;}
        Some(CombinedStaticRead{world:p.bridge.extended_world_identity()?,role:p.bridge.role(),source:p.bridge.source_sequence()?,
            time:p.bridge.confirmed_world_time()?,object:p.object_stamp?,frame:world.get_resource::<Pilot>()?.frame})
    })();
    if let Some(read)=read{world.insert_resource(read);}
}
/// After the existing authority finalizer and real original mesh/visibility
/// publication. Maintain the paid support, ACK/Grant only from the actual
/// matching request. Quarantined paths are handled by advance_pending.
pub(super) fn maintain(world:&mut World){
    world.remove_resource::<CombinedStaticRead>();
    if !selected(world){return;}
    let play=world.resource::<NativeSessionPlay>();
    if play.bridge.hd_network_quarantined()||play.bridge.extended_active_frame().is_some(){return;}
    let role=play.bridge.role();let previously_granted=play.bridge.guest_industry_topology_control_ready();
    let result=(||->Result<bool,String>{match role{
        SessionRole::Host=>{
            let request=world.get_resource::<ExtendedSessionOwner>().ok_or("actual V17 Host owner missing")?
                .pending_hd_combined_topology_native_request(&world.resource::<NativeSessionPlay>().bridge)?;
            if let Some(request)=request{host_request(world,&request)}else{Ok(sync_host(world,HostPhase::Live)?.is_some())}
        },SessionRole::Guest=>guest_step(world,false),SessionRole::Solo=>Err("foreign V17 runtime role".into()),
    }})();
    match result{
        Ok(true)=>{
            if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.bridge.note_industry_topology_wire_error(None);}
            publish_static(world);
        },
        Ok(false)=>{
            // Source pending blocks the native static gate. Once a Guest
            // actually held a Grant, do not keep that authority on a lost
            // current physical source; the same channel must re-prove it.
            if role==SessionRole::Guest&&previously_granted{let _=revoke(world);}
        },
        Err(e)=>{
            let _=revoke(world);
            if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.bridge.note_industry_topology_wire_error(Some(e.clone()));
                if play.status.is_empty()||play.status.starts_with("V17:"){play.status=format!("V17: {e}");}}
        }
    }
}
/// Clear only the selected scene owners and their real published roots;
/// ordinary central teardown still owns the canonical bridge/Fleet/Base.
pub(super) fn clear(world:&mut World){
    world.remove_resource::<CombinedStaticRead>();
    if let Some(mut stations)=world.remove_resource::<CombinedStationScene>(){
        if world.contains_resource::<WorldView>(){let _=world.resource_scope(|w,mut view:Mut<WorldView>|stations.clear(w,&mut view));}
    }
    if let Some(mut industry)=world.remove_resource::<CombinedIndustryScene>(){industry.clear(world);}
    world.remove_resource::<GuestHdCombinedTopologyRead>();world.remove_resource::<CombinedGuestTerms>();
}

/// Current native checkpoint composite. Capture requires the exact real
/// published Station and Industry rows/Frost. Independent old-slot writer
/// validation uses the real detached candidate source, NOT today's stage.
pub(super) struct LiveCheckpointWitness<'a>{
    detached:native_station::CombinedDetachedStationCheckpointWitness<'a>,play:&'a NativeSessionPlay,owner:&'a ExtendedSessionOwner,
    station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead,
}
impl<'a> LiveCheckpointWitness<'a>{
    pub(super) fn new(world:&'a World,play:&'a NativeSessionPlay,owner:&'a ExtendedSessionOwner)->Result<Self,String>{
        let view=world.get_resource::<WorldView>().ok_or("actual V17 checkpoint terrain unavailable")?;
        let stations=world.get_resource::<CombinedStationScene>().ok_or("actual V17 checkpoint Station source unavailable")?;
        let plan=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).ok_or("actual V17 checkpoint original Base unavailable")?;
        if play.bridge.role()!=SessionRole::Host||!current_static_ready(world,play)||owner.industry().is_none_or(|i|!i.robots().robots().is_empty())
            ||world.get_resource::<native_robots::RobotPresentation>().is_none_or(|r|r.has_rows())||owner.generator_terms().is_some()
            ||owner.jetpack_owned()&&owner.jetpack_thrust()!=Some(0.){
            return Err("actual V17 checkpoint requires current settled stationary static topology".into());}
        let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual V17 checkpoint Fleet missing")?;
        if fleet.seated()||fleet.garage_open()||!native_fleet::NativeFleetBodyRead::current(world,play)?.matches(&play.bridge){
            return Err("actual V17 checkpoint requires settled unseated Fleet".into());}
        let station=stations.current_host_live(world,view,play,owner).ok_or("actual V17 current paid Station proof missing")?;
        let industry=world.resource::<CombinedIndustryScene>().current_host_live(world,play,owner,&station).ok_or("actual V17 current paid industry proof missing")?;
        let detached=native_station::CombinedDetachedStationCheckpointWitness::new(stations.live_checkpoint_sources(),world,&view.terrain,&view.layout,plan)?;
        Ok(Self{detached,play,owner,station,industry})
    }
}
use crate::{global_supply::{GasFieldId,BuildingId,Building,BuildLinks,gas_generator::FrozenGasGeneratorTerms},
    global_automation::{RobotId,RobotKind,Robot},global_extended_checkpoint::robot_contact_plane::FrozenRobotTrackProfile,save::ForestWorldIdentity};
impl ExtendedSceneWitness for LiveCheckpointWitness<'_>{
    fn confirmed_field(&self,id:GasFieldId,ground:DVec3)->bool{self.detached.confirmed_field(id,ground)}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{self.detached.confirmed_building(b,link)}
    fn confirmed_robot(&self,_id:RobotId,_kind:RobotKind,_ground:DVec3)->bool{false}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{self.detached.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{self.detached.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_building_links(&self,b:&Building,links:BuildLinks,rows:&std::collections::BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        links.legacy().is_some()&&self.detached.confirmed_saved_building_links(b,links,rows,frost)
    }
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{self.detached.confirmed_saved_topology(buildings,frost)}
    fn confirmed_scanner_catalogue(&self,forest:&ForestWorldIdentity)->bool{self.detached.confirmed_scanner_catalogue(forest)}
    fn confirmed_robot_consumer(&self,forest:&ForestWorldIdentity)->bool{self.detached.confirmed_robot_consumer(forest)}
    fn confirmed_robot_support_profile(&self,forest:&ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{self.detached.confirmed_robot_support_profile(forest,expected)}
    fn confirmed_generator_profile(&self,forest:&ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{expected.is_none()&&self.detached.confirmed_generator_profile(forest,expected)}
    fn confirmed_saved_robot_topology(&self,robots:&std::collections::BTreeMap<RobotId,Robot>,buildings:&std::collections::BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        robots.is_empty()&&self.detached.confirmed_saved_robot_topology(robots,buildings,frost)
    }
    fn confirmed_saved_station(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        stage==self.station.stage()&&selection.frozen_bytes()==self.station.terms()
            &&self.play.bridge.surface().is_some_and(|f|std::ptr::eq(f,frost))&&self.station.matches_host_live(&self.play.bridge,self.owner)
    }
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.detached.confirmed_detached_station_source(stage,selection,frost)
    }
    fn confirmed_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        read.robots.is_empty()&&read.generator_terms.is_none()&&self.detached.confirmed_combined_station_industry(read)
    }
    fn confirmed_live_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        let Some(actual)=self.owner.industry()else{return false;};
        read.world==self.station.world()&&read.source_sequence==self.station.source()&&read.confirmed_frame==self.station.frame()
            &&std::ptr::eq(read.buildings,actual.supply().buildings())&&std::ptr::eq(read.fields,actual.supply().revealed_fields())
            &&std::ptr::eq(read.robots,actual.robots().robots())&&read.robots.is_empty()&&read.generator_terms.is_none()
            &&self.confirmed_saved_station(read.stage,read.selection,read.frost)
            &&self.industry.matches_host_live(&self.play.bridge,self.owner,&self.station)
    }
}
