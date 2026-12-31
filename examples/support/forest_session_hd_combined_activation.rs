//! V17/V19 one actual native combined lifecycle. The station and industry own
//! their real roots; this coordinator only joins current typed witnesses and
//! calls the existing authenticated core release/ACK/Grant once. No V16
//! fallback, guessed topology, second wallet, or fabricated dynamic robot state.
use super::*;
use crate::{
    global_extended_checkpoint::{CombinedStationIndustryRead,ExtendedSceneWitness,station::{FrozenStationSelection,StationStage}},
    global_extended_owner::{ExtendedSessionOwner,HdCombinedGuestTerms,GuestHdCombinedTopologyRead,HdCombinedNativeSceneWitness,HdCombinedNativeDynamicWitness,HdCombinedStaticRead,GuestHdCombinedDynamicRead,HostHdCombinedTopologyRequest},
    global_peer_movement::HostSpawn,
    transport::{CombinedDynamicRobotRead,CombinedDynamicJetpackRead,HdCombinedDynamicFrame},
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
/// Independently selected actual source on both roles. A changed, removed,
/// or merely expected-but-unloaded original never authorizes a scene lease.
fn generator_binding_current(world:&World,play:&NativeSessionPlay,expected:Option<FrozenGasGeneratorTerms>)->bool{
    // Full pin/profile proof is required at cold startup, placement and
    // checkpoint; ongoing frame reads retain the verified immutable source
    // and rely on its asset-event invalidation + actual current geometry.
    // Do not rehash the entire selected layout and read the asset on each
    // dynamic frame. The independent physical scene owns the current world.
    native_industry_scene::combined_generator_binding(&play.bridge,expected)&&match expected{
        None=>native_industry_scene::generator_profile_matches(world,play.bridge.profile().identity(),None),
        Some(terms)=>native_industry_scene::generator_loaded_source_current(world,&play.root,terms),
    }
}
fn host_generator_binding(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->bool{
    generator_binding_current(world,play,owner.generator_terms())
        &&owner.industry().is_some_and(|i|i.generator_enabled()==owner.generator_terms().is_some())
        &&(owner.generator_terms().is_none()||owner.robot_power_enabled())
}
fn guest_generator_binding(world:&World,play:&NativeSessionPlay,terms:&HdCombinedGuestTerms)->bool{
    play.bridge.extended_world_identity()==Some(terms.world())
        &&generator_binding_current(world,play,terms.generator_terms())
}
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
    if play.bridge.role()==SessionRole::Guest{
        let center=foot.foot+foot.foot.try_normalize()?*(foot.height_m*0.5);
        if native_fleet::current_guest_hd_body_for_topology(world,play).ok()?.is_some_and(|r|r.blocks_body(center,BODY_RADIUS_M,foot.height_m*0.5)){return None;}
    }
    Some(foot)
}
/// Current real closed source, captured immediately before the synchronous
/// typed publisher/ACK. Host carries canonical paid rows from its one
/// original robot renderer; Guest carries only a witnessed authenticated
/// immutable packet. The existing core independently checks each paid row.
struct NativeDynamicRead{
    world:replica::WorldIdentity,source:u64,time:WorldTimeSnapshot,object:global_object_frost::ObjectPresentationStamp,
    rows:Option<Vec<CombinedDynamicRobotRead>>,pack:Option<CombinedDynamicJetpackRead>,
    guest:Option<(HdCombinedDynamicFrame,Arc<()>)>,
}
impl NativeDynamicRead{
    fn stamp(play:&NativeSessionPlay)->Option<(replica::WorldIdentity,u64,WorldTimeSnapshot,global_object_frost::ObjectPresentationStamp)>{
        let bridge=&play.bridge;let object=play.object_stamp?;
        if play.fatal_visual||bridge.fault().is_some()||bridge.extended_active_frame().is_some()
            ||bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=Some(object){return None;}
        Some((bridge.extended_world_identity()?,bridge.source_sequence()?,bridge.confirmed_world_time()?,object))
    }
    fn same(&self,bridge:&GlobalSessionBridge)->bool{
        bridge.fault().is_none()&&bridge.extended_active_frame().is_none()&&bridge.extended_world_identity()==Some(self.world)
            &&bridge.source_sequence()==Some(self.source)&&bridge.confirmed_world_time()==Some(self.time)
            &&bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==Some(self.object)
    }
    fn actual_pack(owner:&ExtendedSessionOwner)->Option<Option<CombinedDynamicJetpackRead>>{
        match (owner.jetpack_owned(),owner.jetpack_record(),owner.jetpack_thrust(),owner.jetpack_profile()){
            (false,None,None,Some(_))=>Some(None),
            (true,Some(record),Some(thrust),Some(profile))=>{
                let reserve_s=f64::from_bits(record.reserve_bits);
                (reserve_s.is_finite()&&(0. ..=profile.reserve_capacity_s()).contains(&reserve_s)&&thrust.is_finite()&&(0. ..=1.).contains(&thrust))
                    .then_some(Some(CombinedDynamicJetpackRead{reserve_s,thrust,ignition:record.ignition_sequence}))
            },_=>None,
        }
    }
    fn host(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<Option<Self>,String>{
        let Some((id,source,time,object))=Self::stamp(play)else{return Ok(None);};
        let bridge=&play.bridge;
        if bridge.role()!=SessionRole::Host||owner.world_identity()!=id||owner.fault().is_some(){return Err("foreign actual combined Host dynamic authority".into());}
        if !host_generator_binding(world,play,owner){return Ok(None);}
        let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual V17 Host Fleet missing")?;
        let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual V17 Host original Fleet bank missing")?;
        let gate=world.get_resource::<native_fleet::NativeFleetFrame>().ok_or("actual V17 Host Fleet binding missing")?;
        if !gate.station_attachment_current(play,fleet,bank)||owner.station_fleet_model_tag()!=bank.profile_tag()
            ||owner.station_fleet_model_terms()!=bank.frozen_bytes(){return Err("actual V17 Host Fleet source differs".into());}
        // Pending propagation/pose is not an authenticated empty chassis.
        if !native_fleet::NativeFleetBodyRead::current(world,play).is_ok_and(|r|r.matches(bridge))
            ||!native_fleet::originals_ready(world,&play.root)?||!native_jetpack::combined_host_source_current(world,play,owner){return Ok(None);}
        let Some(pack)=Self::actual_pack(owner)else{return Err("actual V17 paid pack read differs".into());};
        let Some(robots)=owner.industry().map(|s|s.robots().robots())else{return Err("actual V17 Host industry missing".into());};
        let (Some(presentation),Some(pilot),Some(frost),Some(profile))=(world.get_resource::<native_robots::RobotPresentation>(),
            world.get_resource::<Pilot>(),bridge.surface(),owner.robot_track_profile())else{return Ok(None);};
        let Some(rows)=presentation.combined_host_dynamic_rows(world,pilot.frame,frost,robots,profile,false)else{return Ok(None);};
        Ok(Some(Self{world:id,source,time,object,rows:Some(rows),pack,guest:None}))
    }
    fn guest(world:&World,play:&NativeSessionPlay,terms:&HdCombinedGuestTerms,static_read:&GuestHdCombinedTopologyRead,dynamic:&GuestHdCombinedDynamicRead)->Result<Option<Self>,String>{
        let Some((id,source,time,object))=Self::stamp(play)else{return Ok(None);};
        let bridge=&play.bridge;
        if bridge.role()!=SessionRole::Guest||id!=terms.world()||world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>()||bridge.economy().is_some(){
            return Err("foreign actual V17 Guest dynamic authority".into());}
        if !guest_generator_binding(world,play,terms){return Ok(None);}
        let (Some(c),Some(packet),Some(pilot),Some(robots))=(static_read.candidate(bridge),dynamic.candidate(bridge,static_read),
            world.get_resource::<Pilot>(),world.get_resource::<native_robots::RobotPresentation>())else{return Ok(None);};
        // Actual current measured V6 hull or actual explicit no-chassis.
        // Independent channel arrival is pending, not grounds for revoke.
        if !native_fleet::hd_combined_guest_ready(world,play,terms)?
            ||native_fleet::current_guest_hd_body_for_topology(world,play).is_err()
            ||!native_jetpack::combined_guest_source_current(world,play,terms)
            ||!robots.combined_guest_rows_current(world,pilot.frame,bridge,terms,static_read,dynamic,false){return Ok(None);}
        Ok(Some(Self{world:id,source,time,object,rows:None,pack:None,guest:Some((packet.clone(),c.lease().clone()))}))
    }
}
impl HdCombinedNativeDynamicWitness for NativeDynamicRead{
    fn host_rows(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,static_read:&HdCombinedStaticRead)->Result<Vec<CombinedDynamicRobotRead>,String>{
        if self.same(bridge)&&bridge.role()==SessionRole::Host&&owner.world_identity()==self.world&&static_read.world()==self.world
            &&static_read.source()==self.source&&static_read.frame()==self.time.confirmed_frame&&self.guest.is_none(){
            if let Some(rows)=&self.rows{return Ok(rows.clone());}}
        Err("actual native dynamic Host row proof stale".into())
    }
    fn host_pack_matches(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,pack:Option<CombinedDynamicJetpackRead>)->bool{
        self.same(bridge)&&bridge.role()==SessionRole::Host&&owner.world_identity()==self.world&&self.rows.is_some()
            &&Self::actual_pack(owner)==Some(pack)&&self.pack==pack
    }
    fn matches_guest_dynamic(&self,bridge:&GlobalSessionBridge,static_read:&GuestHdCombinedTopologyRead,packet:&HdCombinedDynamicFrame)->bool{
        let Some((actual,lease))=&self.guest else{return false;};
        self.same(bridge)&&bridge.role()==SessionRole::Guest&&self.rows.is_none()&&actual==packet
            &&bridge.guest_hd_combined_dynamic_current()==Some(actual)&&static_read.candidate(bridge).is_some_and(|c|
                c.binding()==packet.binding()&&c.challenge()==packet.frontier().challenge&&Arc::ptr_eq(lease,c.lease()))
    }
}
/// One private same-call composite, never an externally chosen Ready flag.
struct NativeSceneRead{
    station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead,foot:NativeNormalFootStamp,
    role:SessionRole,time:WorldTimeSnapshot,object:global_object_frost::ObjectPresentationStamp,dynamic:NativeDynamicRead,
}
impl NativeSceneRead{
    fn current(world:&World,play:&NativeSessionPlay,station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead,dynamic:NativeDynamicRead)->Option<Self>{
        let foot=current_foot(world,play,&station)?;
        let time=play.bridge.confirmed_world_time()?;let object=play.object_stamp?;
        if station.world()!=industry.world()||station.source()!=industry.source()||station.frame()!=industry.frame()
            ||station.frame()!=time.confirmed_frame||play.bridge.extended_active_frame().is_some(){return None;}
        if !dynamic.same(&play.bridge){return None;}
        let r=Self{station,industry,foot,role:play.bridge.role(),time,object,dynamic};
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
        self.same(bridge,station)&&self.dynamic.same(bridge)&&self.dynamic.rows.is_some()&&station.matches_host_pending(bridge,owner)&&self.industry.matches_host_pending(bridge,owner,station)
    }
    fn matches_host_request(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest,station:&CombinedStationPhysicalRead)->bool{
        self.same(bridge,station)&&self.dynamic.same(bridge)&&self.dynamic.rows.as_ref().is_some_and(|r|r.len()==request.structural().robots().len())&&station.matches_host_request(bridge,request)
            &&self.industry.matches_host_request(bridge,request,station)
    }
    fn matches_guest(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->bool{
        self.same(bridge,station)&&self.dynamic.guest.as_ref().is_some_and(|(packet,_)|self.dynamic.matches_guest_dynamic(bridge,read,packet))
            &&station.matches_guest(bridge,read)&&self.industry.matches_guest(bridge,read,station)
    }
    fn matches_host_pending_dynamic(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->bool{
        self.matches_host_pending(bridge,owner,station)&&owner.industry().is_some_and(|i|self.dynamic.rows.as_ref().is_some_and(|rows|
            rows.len()==i.robots().robots().len()&&rows.iter().zip(i.robots().robots()).all(|(r,(id,robot))|
                r.id==id.0&&r.ground.to_array().map(f64::to_bits)==robot.ground.to_array().map(f64::to_bits)
                &&r.confirmed_m2.to_bits()==robot.last_confirmed_m2.to_bits())))
            &&NativeDynamicRead::actual_pack(owner)==Some(self.dynamic.pack)
    }
    fn matches_host_request_dynamic(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest,station:&CombinedStationPhysicalRead,frame:&HdCombinedDynamicFrame)->bool{
        self.matches_host_request(bridge,request,station)&&frame.binding()==request.binding()&&frame.frontier().challenge==request.challenge()
            &&frame.frontier().source==request.structural().source()&&frame.clock()==request.clock()
            &&self.dynamic.rows.as_ref().is_some_and(|r|r.as_slice()==frame.robots())&&self.dynamic.pack==frame.jetpack()
            &&bridge.host_hd_combined_dynamic_current_sent()==Some(frame)
    }
    fn matches_guest_dynamic(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead,frame:&HdCombinedDynamicFrame)->bool{
        self.matches_guest(bridge,read,station)&&self.dynamic.matches_guest_dynamic(bridge,read,frame)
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
    if !host_generator_binding(world,world.resource::<NativeSessionPlay>(),world.resource::<ExtendedSessionOwner>()){
        return Err("actual selected combined Host generator source unavailable or changed".into());}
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
        if actual&&matches!(phase,HostPhase::Pending){
            let frame=w.resource::<Pilot>().frame;
            let frost=play.bridge.surface().ok_or("actual pending V17 Frost missing")?;
            let robots=owner.industry().ok_or("actual pending V17 industry missing")?.robots().robots();
            w.resource_scope(|w,mut renderer:Mut<native_robots::RobotPresentation>|renderer.sync(w,frame,frost,robots))?;
        }
        Ok(actual.then_some(station))
    }))
}
/// Stage the actual immutable Guest dynamic packet before the existing
/// real transform/visibility propagation, not in the later proof pass.
/// Otherwise independent frame arrivals could perpetually compare
/// yesterday's global robot transforms against today's authenticated row.
pub(super) fn stage_guest_dynamic(world:&mut World){
    if !selected(world)||world.get_resource::<NativeSessionPlay>().is_none_or(|p|p.bridge.role()!=SessionRole::Guest)
        ||!world.contains_resource::<CombinedGuestTerms>()||!world.contains_resource::<GuestHdCombinedTopologyRead>()
        ||!world.contains_resource::<native_robots::RobotPresentation>(){return;}
    if !guest_generator_binding(world,world.resource::<NativeSessionPlay>(),&world.resource::<CombinedGuestTerms>().0){
        let _=revoke(world);return;
    }
    let result=world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource_scope(|w,mut read:Mut<GuestHdCombinedTopologyRead>|{
        read.sync(&mut play.bridge)?;
        w.resource_scope(|w,terms:Mut<CombinedGuestTerms>|{
            if !w.contains_resource::<GuestHdCombinedDynamicRead>(){w.insert_resource(GuestHdCombinedDynamicRead::new(&terms.0,&play.bridge)?);}
            w.resource_scope(|w,mut dynamic:Mut<GuestHdCombinedDynamicRead>|{
                dynamic.sync(&mut play.bridge,&read)?;
                let frame=w.resource::<Pilot>().frame;
                let staged=w.resource_scope(|w,mut robots:Mut<native_robots::RobotPresentation>|
                    robots.sync_combined_guest(w,frame,&play.bridge,&terms.0,&read,&dynamic))?;
                if !staged{play.bridge.clear_guest_hd_combined_dynamic_native();}
                Ok::<_,String>(())
            })
        })?;
        Ok::<_,String>(())
    }));
    if let Err(e)=result{
        let _=revoke(world);
        if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){p.bridge.note_industry_topology_wire_error(Some(e.clone()));p.status=format!("V17: {e}");}
    }
}
fn sync_guest(world:&mut World)->Result<Option<CombinedStationPhysicalRead>,String>{
    required(world)?;
    if !world.contains_resource::<CombinedGuestTerms>()||!world.contains_resource::<GuestHdCombinedTopologyRead>()
        ||world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>(){
        return Err("actual V17 Guest read-only terms/scene missing".into());}
    if !guest_generator_binding(world,world.resource::<NativeSessionPlay>(),&world.resource::<CombinedGuestTerms>().0){
        return Err("actual selected combined Guest generator source unavailable or changed".into());}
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
        if !native_fleet::hd_combined_host_ready(world,play,owner)?{return Ok(false);}
        let Some(dynamic)=NativeDynamicRead::host(world,play,owner)?else{return Ok(false);};
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_host_pending(world,play,owner,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,play,station,industry,dynamic)else{return Ok(false);};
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
fn host_live(world:&mut World,request:Option<&HostHdCombinedTopologyRequest>)->Result<bool,String>{
    let phase=request.map_or(HostPhase::Live,HostPhase::Request);
    let Some(station)=sync_host(world,phase)?else{return Ok(false);};
    if world.resource::<NativeSessionPlay>().bridge.hd_combined_station_rebind_pending().is_some(){
        let plan={let p=world.resource::<NativeSessionPlay>();let o=world.resource::<ExtendedSessionOwner>();
            native_homebase::ready_plan_with_owner(world,&p.bridge,o).cloned().ok_or("actual paid V17 support plan missing")?};
        world.resource_scope(|w,mut p:Mut<NativeSessionPlay>|{
            let view=w.resource::<WorldView>();let owner=w.resource::<ExtendedSessionOwner>();
            let NativeSessionPlay{bridge,controls,..}=&mut *p;
            owner.refresh_hd_combined_station_support(bridge,controls,&station,&plan,&view.support)
        })?;
    }
    let dynamic={let p=world.resource::<NativeSessionPlay>();let o=world.resource::<ExtendedSessionOwner>();
        NativeDynamicRead::host(world,p,o)?};
    let Some(dynamic)=dynamic else{return Ok(false);};
    // Send the genuine current dynamic source BEFORE any initial static
    // grant, including when the Guest has not yet acknowledged the offer.
    world.resource_scope(|w,mut p:Mut<NativeSessionPlay>|
        w.resource::<ExtendedSessionOwner>().publish_hd_combined_dynamic(&mut p.bridge,&dynamic))?;
    let Some(request)=request else{return Ok(true);};
    let native={
        let p=world.resource::<NativeSessionPlay>();let o=world.resource::<ExtendedSessionOwner>();
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_host_request(world,p,o,request,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,p,station,industry,dynamic)else{return Ok(false);};native
    };
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|
        w.resource::<ExtendedSessionOwner>().grant_hd_combined_topology(&mut play.bridge,&native.station,&native))
}
fn guest_step(world:&mut World,release:bool)->Result<bool,String>{
    let Some(station)=sync_guest(world)?else{return Ok(false);};
    let dynamic={
        let play=world.resource::<NativeSessionPlay>();let terms=&world.resource::<CombinedGuestTerms>().0;
        let read=world.resource::<GuestHdCombinedTopologyRead>();
        let Some(dyn_read)=world.get_resource::<GuestHdCombinedDynamicRead>()else{return Ok(false);};
        NativeDynamicRead::guest(world,play,terms,read,dyn_read)?
    };
    let Some(dynamic)=dynamic else{
        world.resource_mut::<NativeSessionPlay>().bridge.clear_guest_hd_combined_dynamic_native();return Ok(false);
    };
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
        let read=w.resource::<GuestHdCombinedTopologyRead>();let dyn_read=w.resource::<GuestHdCombinedDynamicRead>();
        dyn_read.confirm_native_current(&mut play.bridge,read,&dynamic)
    })?;
    // A settled initial local body proof is required for the first static
    // acknowledgement and release, not for every moving live Guest frame.
    if !release&&world.resource::<NativeSessionPlay>().bridge.guest_hd_combined_topology_acknowledged(){
        return Ok(world.resource::<NativeSessionPlay>().bridge.guest_industry_topology_control_ready());
    }
    let native={
        let play=world.resource::<NativeSessionPlay>();let read=world.resource::<GuestHdCombinedTopologyRead>();
        let Some(industry)=world.resource::<CombinedIndustryScene>().current_guest(world,play,read,&station)else{return Ok(false);};
        let Some(native)=NativeSceneRead::current(world,play,station,industry,dynamic)else{return Ok(false);};native
    };
    if !world.resource::<NativeSessionPlay>().bridge.guest_hd_combined_topology_acknowledged(){
        world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|
            w.resource::<GuestHdCombinedTopologyRead>().acknowledge(&mut play.bridge,&native.station,&native))?;
        return Ok(false);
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
            if w.contains_resource::<GuestHdCombinedDynamicRead>(){w.resource_scope(|_,mut read:Mut<GuestHdCombinedDynamicRead>|read.clear(&mut play.bridge));}
            if w.contains_resource::<native_robots::RobotPresentation>(){w.resource_scope(|w,mut robots:Mut<native_robots::RobotPresentation>|robots.invalidate_combined_guest(w));}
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
            // Actual topology may already be physically current while a
            // real peer ACK/Grant is pending. Keep the sole Host poll alive;
            // the lower authenticated gate still denies ungranted input.
            if play.bridge.hd_combined_station_rebind_pending().is_some()||!host_generator_binding(world,play,owner){return false;}
            match owner.pending_hd_combined_topology_native_request(&play.bridge){
                Ok(Some(request))=>stations.current_host_request(world,view,play,owner,&request)
                    .is_some_and(|s|industry.current_host_request(world,play,owner,&request,&s).is_some()),
                Ok(None)=>stations.current_host_live(world,view,play,owner).is_some_and(|s|industry.current_host_poll(world,play,owner,&s).is_some()),
                Err(_)=>false,
            }
        },
        SessionRole::Guest=>{
            let (Some(read),Some(terms))=(world.get_resource::<GuestHdCombinedTopologyRead>(),world.get_resource::<CombinedGuestTerms>())else{return false;};
            guest_generator_binding(world,play,&terms.0)&&play.bridge.guest_industry_topology_control_ready()&&stations.current_guest(world,view,play,read)
                .is_some_and(|s|industry.current_guest_poll(world,play,read,&s).is_some())
        },SessionRole::Solo=>false,
    }
}
/// Physical dynamic availability is separate from network polling/static
/// scene. When a paid original robot or rig is not current, the caller
/// must hold motion/contact, but may still run the one neutral authority
/// poll with real current static support.
pub(super) fn current_host_dynamic_motion_ready(world:&World,play:&NativeSessionPlay)->bool{
    if play.bridge.role()!=SessionRole::Host||play.bridge.hd_combined_network_terms().is_none(){return false;}
    let Some(owner)=world.get_resource::<ExtendedSessionOwner>()else{return false;};
    if !host_generator_binding(world,play,owner){return false;}
    let (Some(robots),Some(pilot),Some(frost),Some(presentation))=(owner.industry().map(|i|i.robots().robots()),
        world.get_resource::<Pilot>(),play.bridge.surface(),world.get_resource::<native_robots::RobotPresentation>())else{return false;};
    presentation.combined_rows_current(world,pilot.frame,frost,robots,false)
        &&native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile())
        &&native_fleet::NativeFleetBodyRead::current(world,play).is_ok_and(|r|r.matches(&play.bridge))
        &&native_jetpack::combined_host_source_current(world,play,owner)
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
                SessionRole::Host=>bridge.hd_combined_station_rebind_pending().is_none(),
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
/// V23 acknowledges only after actual native old paid scene retraction.
/// Keep immutable original asset terms and single scene owners so the next
/// monotone challenge can re-stage normally. Do not invent a local ACK.
fn quiesce_guest_paid_scene(world:&mut World)->Result<bool,String>{
    let Some((binding,q,acked))=world.get_resource::<NativeSessionPlay>().and_then(|p|p.bridge.guest_topology_quiesce())else{return Ok(false);};
    if acked{return Ok(true);}
    if !world.contains_resource::<WorldView>()||!world.contains_resource::<CombinedStationScene>()
        ||!world.contains_resource::<CombinedIndustryScene>()||!world.contains_resource::<GuestHdCombinedTopologyRead>(){
        return Err("actual old Guest paid scene retraction owners unavailable".into());
    }
    world.remove_resource::<CombinedStaticRead>();
    world.resource_scope(|w,mut stations:Mut<CombinedStationScene>|w.resource_scope(|w,mut view:Mut<WorldView>|stations.clear(w,&mut view)))?;
    world.resource_scope(|w,mut industry:Mut<CombinedIndustryScene>|industry.clear(w));
    if world.contains_resource::<native_robots::RobotPresentation>(){world.resource_scope(|w,mut robots:Mut<native_robots::RobotPresentation>|robots.invalidate_combined_guest(w));}
    world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
        if play.bridge.guest_topology_quiesce()!=Some((binding,q,false))||play.bridge.guest_industry_topology_control_ready(){return Err("actual selected retired Guest request changed".into());}
        if w.contains_resource::<GuestHdCombinedDynamicRead>(){w.resource_scope(|_,mut read:Mut<GuestHdCombinedDynamicRead>|read.clear(&mut play.bridge));}
        w.resource_scope(|_,mut read:Mut<GuestHdCombinedTopologyRead>|read.revoke(&mut play.bridge))?;
        play.queued=None;play.door_offer=false;play.revoke_jetpack_input();play.mouse_look.disarm();
        if let Some(mut pilot)=w.get_resource_mut::<Pilot>(){pilot.captured=false;}
        let mut query=w.query_filtered::<&mut CursorOptions,With<PrimaryWindow>>();
        if let Ok(mut cursor)=query.single_mut(w){cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;}
        play.bridge.ack_guest_topology_quiesce(binding,q)?;Ok::<_,String>(())
    })?;Ok(true)
}
/// After the existing authority finalizer and real original mesh/visibility
/// publication. Maintain the paid support, ACK/Grant only from the actual
/// matching request. Quarantined paths are handled by advance_pending.
pub(super) fn maintain(world:&mut World){
    world.remove_resource::<CombinedStaticRead>();
    if !selected(world){return;}
    let play=world.resource::<NativeSessionPlay>();
    if play.bridge.hd_network_quarantined()||play.bridge.extended_active_frame().is_some(){return;}
    let role=play.bridge.role();
    let result=(||->Result<bool,String>{match role{
        SessionRole::Host=>{
            let request=world.get_resource::<ExtendedSessionOwner>().ok_or("actual V17 Host owner missing")?
                .pending_hd_combined_topology_native_request(&world.resource::<NativeSessionPlay>().bridge)?;
            host_live(world,request.as_ref())
        },SessionRole::Guest=>if quiesce_guest_paid_scene(world)?{Ok(false)}else{guest_step(world,false)},SessionRole::Solo=>Err("foreign V17 runtime role".into()),
    }})();
    match result{
        Ok(true)=>{
            if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.bridge.note_industry_topology_wire_error(None);}
            publish_static(world);
        },
        Ok(false)=>{
            // Independent current source/clock/pose arrival and real
            // propagation are pending, not a foreign authenticated lease.
            // No controls while native current proof is unavailable.
            if role==SessionRole::Guest{world.resource_mut::<NativeSessionPlay>().bridge.clear_guest_hd_combined_dynamic_native();}
            else{publish_static(world);}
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
    if world.remove_resource::<GuestHdCombinedDynamicRead>().is_some()&&world.contains_resource::<native_robots::RobotPresentation>(){
        world.resource_scope(|w,mut robots:Mut<native_robots::RobotPresentation>|robots.invalidate_combined_guest(w));
    }
    world.remove_resource::<GuestHdCombinedTopologyRead>();world.remove_resource::<CombinedGuestTerms>();
}

/// Current native checkpoint composite. Capture requires the exact real
/// published Station and Industry rows/Frost. Independent old-slot writer
/// validation uses the real detached candidate source, NOT today's stage.
pub(super) struct LiveCheckpointWitness<'a>{
    detached:native_station::CombinedDetachedStationCheckpointWitness<'a>,play:&'a NativeSessionPlay,owner:&'a ExtendedSessionOwner,
    station:CombinedStationPhysicalRead,industry:CombinedIndustryPhysicalRead,dynamic:NativeDynamicRead,
}
impl<'a> LiveCheckpointWitness<'a>{
    pub(super) fn new(world:&'a World,play:&'a NativeSessionPlay,owner:&'a ExtendedSessionOwner)->Result<Self,String>{
        let view=world.get_resource::<WorldView>().ok_or("actual V17 checkpoint terrain unavailable")?;
        let stations=world.get_resource::<CombinedStationScene>().ok_or("actual V17 checkpoint Station source unavailable")?;
        let plan=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).ok_or("actual V17 checkpoint original Base unavailable")?;
        if play.bridge.role()!=SessionRole::Host||!current_static_ready(world,play)||!host_generator_binding(world,play,owner)
            ||owner.jetpack_owned()&&owner.jetpack_thrust()!=Some(0.){
            return Err("actual V17 checkpoint requires current settled local topology".into());}
        let dynamic=NativeDynamicRead::host(world,play,owner)?.ok_or("actual V17 checkpoint dynamic original rows unavailable")?;
        let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual V17 checkpoint Fleet missing")?;
        if fleet.seated()||fleet.garage_open()||!native_fleet::NativeFleetBodyRead::current(world,play)?.matches(&play.bridge){
            return Err("actual V17 checkpoint requires settled unseated Fleet".into());}
        let station=stations.current_host_live(world,view,play,owner).ok_or("actual V17 current paid Station proof missing")?;
        let industry=world.resource::<CombinedIndustryScene>().current_host_live(world,play,owner,&station).ok_or("actual V17 current paid industry proof missing")?;
        let detached=native_station::CombinedDetachedStationCheckpointWitness::new(stations.live_checkpoint_sources(),world,&view.terrain,&view.layout,plan)?;
        Ok(Self{detached,play,owner,station,industry,dynamic})
    }
}
use crate::{global_supply::{GasFieldId,BuildingId,Building,BuildLinks,gas_generator::FrozenGasGeneratorTerms},
    global_automation::{RobotId,RobotKind,Robot},global_extended_checkpoint::robot_contact_plane::FrozenRobotTrackProfile,save::ForestWorldIdentity};
impl ExtendedSceneWitness for LiveCheckpointWitness<'_>{
    fn confirmed_field(&self,id:GasFieldId,ground:DVec3)->bool{self.detached.confirmed_field(id,ground)}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{self.detached.confirmed_building(b,link)}
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{self.detached.confirmed_robot(id,kind,ground)}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{self.detached.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{self.detached.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_building_links(&self,b:&Building,links:BuildLinks,rows:&std::collections::BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        // Old V17 still cannot admit a two-link generator. Selected V19
        // delegates the exact candidate links to actual detached geometry;
        // never infer another source or collapse it into the legacy link.
        (links.legacy().is_some()||self.owner.generator_terms().is_some())
            &&self.detached.confirmed_saved_building_links(b,links,rows,frost)
    }
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{self.detached.confirmed_saved_topology(buildings,frost)}
    fn confirmed_scanner_catalogue(&self,forest:&ForestWorldIdentity)->bool{self.detached.confirmed_scanner_catalogue(forest)}
    fn confirmed_robot_consumer(&self,forest:&ForestWorldIdentity)->bool{self.detached.confirmed_robot_consumer(forest)}
    fn confirmed_robot_support_profile(&self,forest:&ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{self.detached.confirmed_robot_support_profile(forest,expected)}
    fn confirmed_generator_profile(&self,forest:&ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
        expected==self.owner.generator_terms()&&self.detached.confirmed_generator_profile(forest,expected)
    }
    fn confirmed_saved_robot_topology(&self,robots:&std::collections::BTreeMap<RobotId,Robot>,buildings:&std::collections::BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        self.detached.confirmed_saved_robot_topology(robots,buildings,frost)
    }
    fn confirmed_saved_station(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        stage==self.station.stage()&&selection.frozen_bytes()==self.station.terms()
            &&self.play.bridge.surface().is_some_and(|f|std::ptr::eq(f,frost))&&self.station.matches_host_live(&self.play.bridge,self.owner)
    }
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.detached.confirmed_detached_station_source(stage,selection,frost)
    }
    fn confirmed_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        read.generator_terms==self.owner.generator_terms()&&self.detached.confirmed_combined_station_industry(read)
    }
    fn confirmed_live_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        let Some(actual)=self.owner.industry()else{return false;};
        read.world==self.station.world()&&read.source_sequence==self.station.source()&&read.confirmed_frame==self.station.frame()
            &&std::ptr::eq(read.buildings,actual.supply().buildings())&&std::ptr::eq(read.fields,actual.supply().revealed_fields())
            &&std::ptr::eq(read.robots,actual.robots().robots())&&read.generator_terms==self.owner.generator_terms()
            &&self.dynamic.same(&self.play.bridge)&&self.dynamic.rows.as_ref().is_some_and(|rows|rows.len()==read.robots.len()
                &&rows.iter().zip(read.robots).all(|(r,(id,robot))|r.id==id.0
                    &&r.ground.to_array().map(f64::to_bits)==robot.ground.to_array().map(f64::to_bits)
                    &&r.confirmed_m2.to_bits()==robot.last_confirmed_m2.to_bits()))
            &&self.confirmed_saved_station(read.stage,read.selection,read.frost)
            &&self.industry.matches_host_live(&self.play.bridge,self.owner,&self.station)
    }
}
