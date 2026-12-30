//! Selected original HD-network native source/stationary proof only.
//! No simulation, readiness setter, replacement game mode or network
//! command. The first role release/selector consumes this exact loaded read
//! in a later exclusive native system; all legacy modes remain separate.
use super::*;
use crate::{
    global_coop_adapter::body_pose_from_movement,
    global_extended_owner::ExtendedSessionOwner,
    global_session_bridge::{HdNetworkActivationFrontier,HdNetworkActivationWitness},
    global_movement::GlobalMovement,
    global_peer_movement::HostSpawn,
    global_world_time::WorldTimeSnapshot,
    preview_world_support::NormalHomebasePlan,
    replica::WorldIdentity,
    transport::{BodyPose,SessionBinding},
};

const BODY_RADIUS_M:f64=0.30; // actual existing HD foot capsule
const SUPPORT_EPS_M:f64=1e-5; // same canonical peer spawn tolerance
const MAX_FIRST_PEER_ARC_M:f64=10.;

/// This selected on-foot authority has no paid industry, Fleet, station
/// or robots. Unknown external geometry MUST fail instead of manufacturing
/// a domain witness from the original base or a placeholder scene.
pub(super) struct HdNetworkCheckpointWitness;
impl crate::global_extended_checkpoint::ExtendedSceneWitness for HdNetworkCheckpointWitness{
    fn confirmed_field(&self,_id:crate::global_supply::GasFieldId,_ground:DVec3)->bool{false}
    fn confirmed_building(&self,_b:&crate::global_supply::Building,_link:Option<DVec3>)->bool{false}
    fn confirmed_robot(&self,_id:crate::global_automation::RobotId,_kind:crate::global_automation::RobotKind,_ground:DVec3)->bool{false}
}

/// Stage only the existing original Homebase asset and the independently
/// verified tree bank under the actual dormant selected native session.
/// The caller installs these *after* the one session/Host owner resources
/// and exact normal_tree_tag have been installed; Guest owns neither.
pub(super) fn prepare_homebase(world:&World,root:&Path,plan:&NormalHomebasePlan)
    ->Result<native_homebase::PreparedNormalHomebase,String>{
    let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual original HD network bank missing")?;
    if !bank.matches_root(root)||bank.profile_tag().is_none(){
        return Err("foreign original HD network asset root".into());
    }
    native_homebase::PreparedNormalHomebase::prepare(root,world.resource::<AssetServer>(),plan.clone())
}
pub(super) fn bind_prepared_scene(world:&mut World,prepared:native_homebase::PreparedNormalHomebase)->Result<(),String>{
    let selected={
        let play=world.get_resource::<NativeSessionPlay>().ok_or("actual HD network native session missing")?;
        if !play.bridge.hd_network_quarantined(){return Err("HD network scene install requires actual quarantine".into());}
        let (identity,plan,_)=native_homebase::selected_hd_network_binding(world,play)
            .ok_or("actual selected HD network profile/role missing")?;
        prepared.bind_selected(identity,plan)?
    };
    native_homebase::install_selected(world,selected)?;
    if let Err(e)=native_owner_trees::bind_verified_network(world){
        // This installation has not yet spawned an original root or
        // physical support; remove only its newly staged resource.
        world.remove_resource::<native_homebase::NativeNormalHomebase>();
        return Err(e);
    }
    Ok(())
}

#[derive(Clone,Copy,Debug,PartialEq)]
struct LocalBodyRead{
    foot:NativeNormalFootStamp,pose:BodyPose,
    binding:Option<SessionBinding>,pose_sequence:Option<u64>,
}
/// Exact current native local body on each role. Guest uses the same
/// authenticated Host-confirmed body/sequence as the existing HUD/camera,
/// NOT the guest bridge's predicted runtime. No arbitrary body or claimed
/// contact can enter this interface.
fn body_read(world:&World,play:&NativeSessionPlay)->Option<LocalBodyRead>{
    let (identity,_,_)=native_homebase::selected_hd_network_binding(world,play)?;
    let pilot=world.get_resource::<Pilot>()?;
    let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let collision=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()?;
    let read=decor.status().view?;
    let dir=pilot.dir.try_normalize()?;
    if !native_split::primary_scene_ready(&play.bridge,stream)||read.stream_tick!=stream.stats().ticks||read.frame!=pilot.frame
        ||dir.distance_squared(read.observer)>1e-20||view.center!=Some(pilot.dir)
        ||!collision.read_ready(identity,read)||!play.history_ready||!play.snow_ready||play.fatal_visual
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||play.object_guest_session!=play.bridge.guest_session()
        ||view.support.native_doors().is_some()
        ||native_homebase::ready_plan_network(world,play).is_none(){return None;}
    let hud=play.controls.hud(&play.bridge).ok()?;
    let pose=hud.confirmed_local_pose?;
    let (binding,pose_sequence)=match play.bridge.role(){
        SessionRole::Host=>{
            // This local body is owned by the actual Host runtime. No
            // Guest camera data or old predicted fixture is accepted.
            if body_pose_from_movement(play.bridge.runtime().movement(),play.bridge.runtime().settings())!=pose{return None;}
            (None,None)
        }
        SessionRole::Guest=>{
            if play.guest_camera_frame!=Some(pilot.frame)||play.bridge.confirmed_guest_body_pose()!=Some(&pose){return None;}
            let session=play.bridge.guest_session()?;
            if hud.guest_session!=Some(session){return None;}
            let binding=SessionBinding::new(identity,crate::preview_coop::GUEST_PEER,session).ok()?;
            (Some(binding),Some(play.bridge.confirmed_guest_pose_sequence()?))
        }
        SessionRole::Solo=>return None,
    };
    let foot=DVec3::from_array(pose.foot_body);
    let source=play.bridge.source_sequence()?;
    let height_m=play.bridge.runtime().settings().body(pose.crouched);
    if !foot.is_finite()||foot.try_normalize()?.distance_squared(dir)>1e-20||!height_m.is_finite()||height_m<2.*BODY_RADIUS_M{return None;}
    let stamp=NativeNormalFootStamp{world:identity,source,view:read,foot,height_m};
    // Both actual standing and moving readiness consume the exact same
    // current visible original LOD0 body-space tree triangles. Missing
    // potentially intersecting rows, coverage or source are never Clear.
    let margin=native_owner_trees::curve_margin(foot,foot,height_m,play.bridge.runtime().settings())?;
    if collision.sweep_foot(identity,read,foot,foot,height_m,BODY_RADIUS_M,margin).blocked()
        ||view.support.movement_blocked(foot,foot,height_m,0.){return None;}
    Some(LocalBodyRead{foot:stamp,pose,binding,pose_sequence})
}
/// Production native caller may use this separate confirmed-role stamp
/// for later current camera/dispatch checks. This is a local read, not
/// authority release, not a proof of far peer or an object/heat contact.
pub(super) fn current_local_foot(world:&World,play:&NativeSessionPlay)->Option<NativeNormalFootStamp>{
    body_read(world,play).map(|r|r.foot)
}

fn exact_ground(view:&WorldView,body:BodyPose)->bool{
    let foot=DVec3::from_array(body.foot_body);
    let Some(dir)=foot.try_normalize()else{return false;};
    body.grounded&&view.terrain.sample(dir).is_some_and(|s|s.water==crate::terrain::WaterKind::Dry)
        &&view.support.support_radius(&view.terrain,dir).is_some_and(|r|r.is_finite()&&(r-foot.length()).abs()<=SUPPORT_EPS_M)
        &&!view.support.blocked(foot)
}

/// One deterministic actual Host-owned *separate* initial guest ground
/// spawn, evaluated with the real canonical movement constructor/support
/// and published HD mesh sweep. No guessed flat radius, raw Guest position
/// or precomputed fake anchor. All candidates remain inside the near scene.
fn host_spawn(world:&World,play:&NativeSessionPlay,body:LocalBodyRead)->Option<HostSpawn>{
    host_spawn_with(world,play,body,|_,_|false)
}
/// V17 uses the same canonical support/tree-tested spawn candidates, plus
/// the actual published paid industry obstacle volume. No new spawn model.
pub(super) fn combined_host_spawn(world:&World,play:&NativeSessionPlay,mut obstacle:impl FnMut(DVec3,f64)->bool)->Option<HostSpawn>{
    if play.bridge.role()!=SessionRole::Host||play.bridge.hd_combined_network_terms().is_none()
        ||!play.bridge.hd_network_quarantined(){return None;}
    let body=body_read(world,play)?;
    if obstacle(body.foot.foot,body.foot.height_m){return None;}
    host_spawn_with(world,play,body,obstacle)
}
fn host_spawn_with(world:&World,play:&NativeSessionPlay,body:LocalBodyRead,mut obstacle:impl FnMut(DVec3,f64)->bool)->Option<HostSpawn>{
    let view=world.get_resource::<WorldView>()?;
    let collision=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()?;
    if !exact_ground(view,body.pose){return None;}
    let dir=body.foot.foot.try_normalize()?;
    let heading=DVec3::from_array(body.pose.heading);
    let heading=(heading-dir*heading.dot(dir)).try_normalize()?;
    let side=dir.cross(heading).try_normalize()?;
    let radius=view.terrain.radius_m();
    let settings=play.bridge.runtime().settings();
    if !radius.is_finite()||radius<=MAX_FIRST_PEER_ARC_M{return None;}
    for distance in [2.,3.,4.] {
        let angle:f64=distance/radius;
        for tangent in [side,-side,heading,-heading]{
            let Some(candidate)=(dir*angle.cos()+tangent*angle.sin()).try_normalize()else{continue;};
            let Ok(m)=GlobalMovement::new(&view.terrain,&view.support,candidate,heading,0.,settings)else{continue;};
            let pose=body_pose_from_movement(&m,settings);
            let foot=m.foot_body();
            let arc=dir.angle_between(m.direction())*radius;
            if !arc.is_finite()||arc<1.95||arc>=MAX_FIRST_PEER_ARC_M||!exact_ground(view,pose){continue;}
            let height=settings.body(m.crouched());
            let Some(margin)=native_owner_trees::curve_margin(foot,foot,height,settings)else{continue;};
            if collision.sweep_foot(body.foot.world,body.foot.view,foot,foot,height,BODY_RADIUS_M,margin).blocked()
                ||view.support.movement_blocked(foot,foot,height,0.)||obstacle(foot,height){continue;}
            return Some(HostSpawn{direction:m.direction(),heading:m.heading(),pitch:m.pitch()});
        }
    }
    None
}

/// Opaque current native activation witness, produced only after the actual
/// original Homebase/terrain/decor/snow/object roots and local foot have
/// passed. The private payload cannot be manufactured from a selected flag,
/// a file, or a Guest-provided position. Future exclusive consuming code
/// must recheck the same actual current resource snapshot immediately.
#[derive(Clone,Debug,PartialEq)]
pub(super) struct NativeHdNetworkActivationRead{
    world:WorldIdentity,role:SessionRole,plan:Vec<u8>,bank_tag:u64,
    body:LocalBodyRead,object:global_object_frost::ObjectPresentationStamp,time:WorldTimeSnapshot,
    guest_spawn:Option<HostSpawn>,frontier:HdNetworkActivationFrontier,
}
impl HdNetworkActivationWitness for NativeHdNetworkActivationRead{
    fn hd_activation_frontier(&self)->&HdNetworkActivationFrontier{&self.frontier}
    fn hd_verified_guest_spawn(&self)->Option<HostSpawn>{self.guest_spawn}
}
impl NativeHdNetworkActivationRead{
    pub(super) fn world(&self)->WorldIdentity{self.world}
    pub(super) fn role(&self)->SessionRole{self.role}
    pub(super) fn source(&self)->u64{self.body.foot.source}
    pub(super) fn bank_tag(&self)->u64{self.bank_tag}
    pub(super) fn guest_spawn(&self)->Option<HostSpawn>{self.guest_spawn}
    pub(super) fn local_foot(&self)->NativeNormalFootStamp{self.body.foot}
    pub(super) fn guest_binding(&self)->Option<SessionBinding>{self.body.binding}
    /// Recheck core-selected role/world/source/time, genuine body proof and
    /// exact Guest session/pose sequence, rather than passing a Ready bool.
    pub(super) fn matches_bridge(&self,bridge:&GlobalSessionBridge)->bool{
        if !bridge.matches_hd_network_activation(self)||!bridge.hd_network_quarantined()||bridge.role()!=self.role||bridge.fault().is_some()
            ||bridge.hd_network_scene_selection()!=Some((self.world,self.plan.as_slice(),self.bank_tag))
            ||bridge.source_sequence()!=Some(self.source())||bridge.confirmed_world_time()!=Some(self.time)
            ||bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(self.object){return false;}
        match self.role{
            SessionRole::Host=>self.body.binding.is_none()&&self.body.pose_sequence.is_none()&&self.guest_spawn.is_some()
                &&body_pose_from_movement(bridge.runtime().movement(),bridge.runtime().settings())==self.body.pose,
            SessionRole::Guest=>self.guest_spawn.is_none()&&self.body.binding.is_some_and(|b|
                b.world==self.world&&b.peer==crate::preview_coop::GUEST_PEER&&bridge.guest_session()==Some(b.session))
                &&self.body.pose_sequence.is_some()&&bridge.confirmed_guest_pose_sequence()==self.body.pose_sequence
                &&bridge.confirmed_guest_body_pose()==Some(&self.body.pose),
            SessionRole::Solo=>false,
        }
    }
    pub(super) fn matches_current(&self,world:&World)->bool{
        current(world).ok().flatten().as_ref()==Some(self)
    }
}
/// Call after real original geometry, object scene and transform propagation
/// plus the existing NativeOwnerTreeReadReady set. Host is still dormant;
/// Guest remains read-only until actual bootstrap and confirmed pose exist.
/// Pending source/loading is None, not success.
pub(super) fn current(world:&World)->Result<Option<NativeHdNetworkActivationRead>,String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual selected HD network session missing")?;
    let (identity,plan,tag)=native_homebase::selected_hd_network_binding(world,play)
        .ok_or("actual selected HD network profile/role/bank changed")?;
    if !play.bridge.hd_network_quarantined(){return Err("original HD network scene no longer quarantined".into());}
    let Some(body)=body_read(world,play)else{return Ok(None);};
    let Some(view)=world.get_resource::<WorldView>()else{return Ok(None);};
    if !exact_ground(view,body.pose){return Ok(None);}
    let Some(time)=play.bridge.confirmed_world_time()else{return Ok(None);};
    time.validate(identity.profile).map_err(str::to_string)?;
    let Some(object)=play.object_stamp else{return Ok(None);};
    let guest_spawn=match play.bridge.role(){
        SessionRole::Host=>{
            // Future binding uses this exact actual first-peer candidate in
            // GlobalSessionControls before ticket publication or first poll.
            let Some(spawn)=host_spawn(world,play,body)else{return Ok(None);};Some(spawn)
        },
        SessionRole::Guest=>None,
        SessionRole::Solo=>return Err("Solo cannot activate original HD network".into()),
    };
    let Some(frontier)=play.bridge.hd_network_activation_frontier()else{return Ok(None);};
    let read=NativeHdNetworkActivationRead{world:identity,role:play.bridge.role(),plan:plan.to_vec(),bank_tag:tag,body,object,time,guest_spawn,frontier};
    if !read.matches_bridge(&play.bridge){return Err("actual selected HD network activation frontier changed".into());}
    Ok(Some(read))
}


/// Only this actual native module calls the shared typed core admission.
/// Re-read the current real world in the same exclusive call; no schedule,
/// input, camera prediction or world mutation can intervene between proof
/// comparison and consumption. Host additionally proves its same owner.
pub(super) fn release(world:&mut World,proof:NativeHdNetworkActivationRead)->Result<(),String>{
    if !proof.matches_current(world){return Err("actual original HD network native proof is stale".into());}
    let actual_plan={
        let play=world.get_resource::<NativeSessionPlay>().ok_or("actual original HD network session missing")?;
        if !proof.matches_bridge(&play.bridge){return Err("actual HD network bridge frontier changed".into());}
        match proof.role(){
            SessionRole::Host=>{
                world.get_resource::<ExtendedSessionOwner>().ok_or("actual selected HD Host owner missing")?
                    .check_hd_network_activation(&play.bridge,&proof)?;
                // Actual original source read while Pilot and same current
                // native scene remain in World. The bound canonical peer
                // union is prepared before the sole Host release/ticket.
                Some(native_homebase::ready_plan_network(world,play).ok_or("actual ready original HD Homebase support missing")?.clone())
            },
            SessionRole::Guest if !world.contains_resource::<ExtendedSessionOwner>()=>None,
            _=>return Err("foreign original HD network activation authority".into()),
        }
    };
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        let NativeSessionPlay{controls,bridge,..}=&mut *play;
        if let Some(plan)=actual_plan.as_ref(){
            let view=world.resource::<WorldView>();
            controls.bind_hd_peer_support(bridge,&proof,&view.terrain,&view.layout,&view.support,plan)?;
        }
        controls.release_hd_network_activation(bridge,&proof)
    })
}

/// Exact previous authoritative peer + native original tree witness. The
/// latter is never created from an input packet or guessed observer.
pub(super) fn remote_motion_read(world:&World)->Option<(crate::global_session_controls::HdRemoteMotionFrontier,native_owner_trees::AuthenticatedOwnerTreeRead)>{
    if !world.get_resource::<native_book::NativeBookController>()?.hd_remote_movement_enabled(){return None;}
    let play=world.get_resource::<NativeSessionPlay>()?;
    if play.bridge.role()!=SessionRole::Host||play.bridge.hd_network_scene_selection().is_none()
        ||play.bridge.hd_network_quarantined()||play.fatal_visual{return None;}
    let frontier=play.controls.hd_remote_motion_frontier(&play.bridge)?;
    let read=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()?
        .authenticated_read(frontier.peer(),frontier.source())?;
    Some((frontier,read))
}

const REMOTE_MOTION_NOTICE:&str="HD-Koop-Bewegung:";
fn motion_notice(play:&mut NativeSessionPlay,message:Option<String>){
    // Leave genuine authority, object, local scene and other UI faults
    // untouched. Only replace/clear this selected transient notice.
    if play.fatal_visual||play.bridge.fault().is_some()||play.controls.fault().is_some()
        ||!play.status.is_empty()&&!play.status.starts_with(REMOTE_MOTION_NOTICE){return;}
    play.status=message.map(|text|format!("{REMOTE_MOTION_NOTICE} {text}")).unwrap_or_default();
}

/// Explicitly scheduled after actual native object/transform and local tree
/// publication. The existing collision owner clears any stale remote read
/// first and captures at most one actual unresolved original family per
/// call. No second renderer, local scene, camera or movement owner.
pub(super) fn prepare_remote_motion(world:&mut World){
    if !world.get_resource::<native_book::NativeBookController>().is_some_and(|b|b.hd_remote_movement_enabled()){return;}
    let result=native_owner_trees::prepare_authenticated_peer(world);
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return;};
    if play.bridge.role()!=SessionRole::Host||play.bridge.hd_network_scene_selection().is_none()
        ||play.bridge.hd_network_quarantined(){return;}
    let peer=play.controls.hd_remote_motion_frontier(&play.bridge);
    let actual=remote_motion_read(world).is_some();
    let message=if peer.is_some()&&!actual{
        Some(result.err().map_or_else(||"Gast wartet auf bestaetigte Originalgeometrie.".to_owned(),
            |e|format!("Gast wartet auf bestaetigte Originalgeometrie: {e}")))
    }else if peer.is_none()&&play.controls.hd_selected_host_spawn().is_some_and(|spawn|{
        let direction=play.bridge.runtime().movement().direction();
        direction.angle_between(spawn.direction)*play.bridge.profile().identity().radius_m>MAX_FIRST_PEER_ARC_M
    }){
        // No guessed distant reconnect spawn. The Host can walk back.
        Some("Fuer neue oder erneut verbundene Gaeste zum bestaetigten Startbereich zurueckkehren.".into())
    }else{None};
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){motion_notice(&mut play,message);}
}

/// The Guest's own current authenticated pair of body poses is used only
/// for an honest HUD hint. The core independently denies far heat/shop,
/// and the Host independently verifies even a near optical candidate.
pub(super) fn notice_guest_remote_motion(play:&mut NativeSessionPlay,hud:&crate::global_session_controls::SessionHud){
    if play.bridge.role()!=SessionRole::Guest||play.bridge.hd_network_scene_selection().is_none()
        ||play.bridge.hd_network_quarantined(){return;}
    let radius=play.bridge.profile().identity().radius_m;
    let near=hud.confirmed_local_pose.zip(hud.confirmed_remote_pose).and_then(|(guest,host)|{
        let a=DVec3::from_array(guest.foot_body).try_normalize()?;
        let b=DVec3::from_array(host.foot_body).try_normalize()?;
        let distance=a.angle_between(b)*radius;
        distance.is_finite().then_some(distance<=MAX_FIRST_PEER_ARC_M)
    });
    let message=match near{
        Some(true)=>None,
        Some(false)=>Some("Schmelzen und Werkbank nur in der bestaetigten Host-Nahregion; Laufen separat.".into()),
        None=>Some("Aktuelle gemeinsame Koerperposen noch nicht bestaetigt.".into()),
    };
    motion_notice(play,message);
}
