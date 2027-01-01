//! E292 native local peer presentation. The already selected Host is the
//! sole authority. This resource owns an initial join edge only, never a
//! second movement, equipment inventory, FrostSurface, wallet, clock or slot.
use super::*;

#[derive(Resource)]
struct LocalSplitLifetime { world:replica::WorldIdentity, join_requested:bool }

pub(super) fn begin(world:&mut World)->Result<(),String>{
    let p=world.get_resource::<NativeSessionPlay>().ok_or("actual local split Host missing")?;
    if !p.bridge.local_split_selected()||p.bridge.role()!=SessionRole::Host||p.bridge.hd_network_quarantined()
        ||p.bridge.fault().is_some()||world.contains_resource::<LocalSplitLifetime>(){
        return Err("local split requires exact released canonical owner".into());
    }
    let identity=p.bridge.extended_world_identity().ok_or("local split world unavailable")?;
    if !world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|o.world_identity()==identity)
        ||!world.get_resource::<native_split_input::NativeSplitInput>().is_some_and(|r|r.devices_current(world)){
        return Err("actual selected local partner device or owner unavailable".into());
    }
    world.insert_resource(LocalSplitLifetime{world:identity,join_requested:true});
    Ok(())
}

pub(super) fn primary_scene_ready(bridge:&GlobalSessionBridge,stream:&GlobalStreamRender)->bool{
    if bridge.local_split_selected(){stream.primary_observer_ready()}else{stream.observers_ready()}
}

fn current(world:&World,p:&NativeSessionPlay)->bool{
    p.bridge.local_split_selected()&&p.bridge.role()==SessionRole::Host&&!p.bridge.hd_network_quarantined()
        &&!p.fatal_visual&&p.bridge.fault().is_none()&&p.bridge.extended_active_frame().is_none()&&world.get_resource::<LocalSplitLifetime>().is_some_and(|life|
            p.bridge.extended_world_identity()==Some(life.world))
}

/// An explicit initial/assigned controller join request observes the
/// actual frozen owner spawn (retained dry checkpoint if present). It is
/// NOT an active body, simulated camera or any new authoritative slot.
pub(super) fn pending_spawn_read(world:&World,p:&NativeSessionPlay)->Option<global_session_controls::LocalSplitSpawnRead>{
    if !current(world,p)||!world.get_resource::<LocalSplitLifetime>()?.join_requested
        ||!world.get_resource::<native_split_input::NativeSplitInput>()?.partner_connected(){return None;}
    p.controls.local_partner_spawn_read(&p.bridge)
}
pub(super) fn observer_direction(world:&World,p:&NativeSessionPlay)->Option<DVec3>{
    if !current(world,p){return None;}
    p.controls.local_partner_observer_snapshot(&p.bridge).and_then(|b|b.foot_body.try_normalize())
        .or_else(||pending_spawn_read(world,p).map(|s|s.direction()))
}
#[derive(Clone,Copy)]
pub(super) struct SplitSpawnSceneWitness{
    spawn:global_session_controls::LocalSplitSpawnRead,
    tree:native_owner_trees::SplitSpawnTreeRead,
}
impl SplitSpawnSceneWitness{
    pub(super) fn tree_read(self)->native_owner_trees::SplitSpawnTreeRead{self.tree}
    pub(super) fn covers(self,binding:transport::SessionBinding,foot:DVec3)->bool{self.spawn.accepts(binding,foot)}
}
/// A pending join can only enter after the real independently published
/// spawn/retained source and its actual stationary tree/terrain support are
/// known. Actual paid blockers and final movement owner admission remain.
pub(super) fn partner_spawn_witness(world:&World,p:&NativeSessionPlay)->Option<SplitSpawnSceneWitness>{
    let spawn=pending_spawn_read(world,p)?;
    let pilot=world.get_resource::<Pilot>()?;
    if !split_observers::peer_ready(world,p,pilot.dir,spawn.direction(),pilot.frame,0.){return None;}
    let source=p.bridge.source_sequence()?;
    let collision=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()?;
    let tree=collision.split_spawn_read_for(spawn,source)?;
    let view=world.get_resource::<WorldView>()?;
    let foot=view.support.walkable_ground(&view.terrain,spawn.direction())?;
    let settings=p.bridge.runtime().settings();let height=settings.stand_body_m;
    let margin=native_owner_trees::curve_margin(foot,foot,height,settings)?;
    if !spawn.matches_foot(foot)||view.support.movement_blocked(foot,foot,height,0.)
        ||collision.sweep_split_spawn_preview(tree,foot,height,0.30,margin).blocked(){return None;}
    Some(SplitSpawnSceneWitness{spawn,tree})
}

/// A short-lived independently verified local P2 source. It covers the
/// frozen maximum movement arc *and* actual optical reach; it carries no
/// new movement, camera authority, ownership or equipment grants.
#[derive(Clone,Copy)]
pub(super) struct SplitPeerSceneWitness{
    prior:global_peer_movement::PeerPoseSnapshot,
    tree:native_owner_trees::SplitOwnerTreeRead,
    radius_m:f64,travel_m:f64,reach_m:f64,
}
impl SplitPeerSceneWitness{
    pub(super) fn tree_read(self)->native_owner_trees::SplitOwnerTreeRead{self.tree}
    pub(super) fn covers(self,binding:transport::SessionBinding,pose:global_peer_movement::PeerPoseSnapshot,reach_m:f64)->bool{
        if binding!=self.prior.binding||pose.binding!=binding||!reach_m.is_finite()||reach_m<0.||reach_m>self.reach_m
            ||pose.accepted_through<self.prior.accepted_through||pose.simulated_through<self.prior.simulated_through
            ||pose.simulated_through>pose.accepted_through||pose.simulated_tick.is_none()
            ||self.prior.simulated_tick.is_some_and(|tick|pose.simulated_tick.is_none_or(|next|next<=tick)){return false;}
        let (Some(a),Some(b))=(self.prior.foot_body.try_normalize(),pose.foot_body.try_normalize())else{return false;};
        let arc=self.radius_m*a.cross(b).length().atan2(a.dot(b));
        arc.is_finite()&&arc<=self.travel_m+1e-6
    }
}
/// Real accepted prior body, current bounded actual Earth/Frost/decor/road
/// chart, exact original tree instances, and frozen movement allowance.
/// The independently authoritative contact/sweep and final fresh camera
/// remain mandatory. A held P2 body keeps streaming, but cannot move/aim.
pub(super) fn partner_scene_witness(world:&World,p:&NativeSessionPlay)->Option<SplitPeerSceneWitness>{
    if !current(world,p){return None;}
    let pilot=world.get_resource::<Pilot>()?;
    let body=p.controls.local_partner_observer_snapshot(&p.bridge)?;
    let equipment=p.bridge.local_partner_equipment_snapshot()?;
    let source=p.bridge.source_sequence()?;
    if source!=equipment.source_sequence{return None;}
    let offer=equipment.offer(usize::from(equipment.equipped.index))?;
    let peer=body.foot_body.try_normalize()?;
    let travel=p.controls.local_partner_max_step(&p.bridge)?;
    let reach=f64::from(offer.reach_m);
    if !split_observers::peer_ready_padded(world,p,pilot.dir,peer,pilot.frame,reach,travel){return None;}
    let terrain=world.get_resource::<WorldView>()?;
    let radius=terrain.terrain.radius_m();
    let collision=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()?;
    let tree=collision.split_read_for(body,source)?;
    let settings=p.bridge.runtime().settings();
    let height=settings.body(body.crouched);
    let margin=native_owner_trees::curve_margin(body.foot_body,body.foot_body,height,settings)?;
    if terrain.support.support_radius(&terrain.terrain,peer).is_none()
        ||terrain.support.movement_blocked(body.foot_body,body.foot_body,height,0.)
        ||collision.sweep_split_foot(tree,body.binding,body.foot_body,body.foot_body,height,0.30,margin).blocked(){return None;}
    Some(SplitPeerSceneWitness{prior:body,tree,radius_m:radius,travel_m:travel,reach_m:reach})
}
pub(super) fn partner_scene_ready(world:&World,p:&NativeSessionPlay)->bool{partner_scene_witness(world,p).is_some()}

/// Called inside the real native dispatch exactly once before its one
/// Host frame. Shared menus and physical unavailable roots neutralize P2;
/// P1's own independent pause is intentionally not a simulation pause.
pub(super) fn queue_current(world:&mut World,p:&mut NativeSessionPlay,dt:f64,ready:bool,peer_ready:bool,spawn_ready:bool)->Result<(),String>{
    if !current(world,p){return Err("current local split lifetime unavailable".into());}
    use native_split_input::SplitPartnerMembership::{Join,Leave};
    let connected=world.get_resource::<native_split_input::NativeSplitInput>().is_some_and(|r|r.partner_connected());
    let membership=native_split_input::take_membership(world,p);
    // An explicitly selected initial controller starts a single real peer
    // admission once actual shared Host geometry is ready. Subsequent joins
    // and leaves are separate assigned-device edges, never auto-spawn retries.
    if membership==Some(Leave){
        world.resource_mut::<LocalSplitLifetime>().join_requested=false;
        p.bridge.queue_local_partner_leave()?;
    }else if p.bridge.local_partner_binding().is_none(){
        if membership==Some(Join){world.resource_mut::<LocalSplitLifetime>().join_requested=true;}
        if !connected{world.resource_mut::<LocalSplitLifetime>().join_requested=false;}
        if ready&&connected&&spawn_ready&&world.resource::<LocalSplitLifetime>().join_requested{
            p.bridge.queue_local_partner_join()?;
            world.resource_mut::<LocalSplitLifetime>().join_requested=false;
        }
    }
    if p.bridge.local_partner_binding().is_some(){
        let frame=native_split_input::take_partner_frame(world,p).unwrap_or(RuntimeInput{controls_enabled:false,..default()});
        let visible_pair=native_split_camera::ready_for_input(world,p);
        if !visible_pair{native_split_input::invalidate_visual(world);}
        let actionable=ready&&peer_ready&&connected&&p.bridge.local_partner_controls_ready()
            &&visible_pair&&membership!=Some(Leave);
        let input=if actionable{frame}else{RuntimeInput{controls_enabled:false,..default()}};
        p.controls.queue_local_partner_input(&p.bridge,input,dt,actionable)?;
    }
    Ok(())
}

/// At the end of the actual same owner/fleet frame, including a driver-view
/// rebase, install the two actual admitted directions before the existing
/// stream runs. A disconnected/unsupported peer cannot teleport another body.
pub(super) fn observe_pair(world:&mut World){
    let read=(||{
        let p=world.get_resource::<NativeSessionPlay>()?;
        let pilot=world.get_resource::<Pilot>()?;
        if !current(world,p){return None;}
        let peer=observer_direction(world,p);
        Some((pilot.dir,peer))
    })();
    let Some((primary,peer))=read else{return;};
    if let Err(e)=split_observers::set_pair(&mut world.resource_mut::<GlobalStreamRender>(),primary,peer){
        if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){p.status=format!("Local split observer: {e}");}
    }
}

/// Final native camera adapter: only the confirmed Host-owned second body,
/// actual tool, wallet and cleared area, never a P1 pose duplicated to fill
/// an empty view or an independently predicted P2. Camera module owns layout.
pub(super) fn sync_camera(world:&mut World){
    let active=world.get_resource::<NativeSessionPlay>().is_some_and(|p|current(world,p)&&p.history_ready&&p.snow_ready
        &&p.object_stamp.is_some()&&p.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==p.object_stamp
        &&world.get_resource::<GlobalStreamRender>().is_some_and(|r|primary_scene_ready(&p.bridge,r)))
        &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden());
    if !active{native_split_camera::clear(world);return;}
    let data=(||{
        let p=world.get_resource::<NativeSessionPlay>()?;
        let pose=p.controls.local_partner_observer_pose(&p.bridge)?;
        let eq=p.bridge.local_partner_equipment_snapshot()?;
        let tool=p.bridge.economy()?.tools().get(usize::from(eq.equipped.index))?;
        let hud=p.controls.hud(&p.bridge).ok()?;
        let actor=world.get_resource::<native_split_input::NativeSplitInput>()?;
        let ready=partner_scene_ready(world,p)&&p.bridge.local_partner_controls_ready()&&actor.partner_connected();
        Some((p.bridge.extended_world_identity()?,p.bridge.local_partner_binding()?,p.bridge.source_sequence()?,
            pose,hud.confirmed_local_pose,tool.id.clone(),tool.name.clone(),hud.confirmed_balance?,hud.confirmed_area_m2?,actor.partner_paused(),ready))
    })();
    let view=data.as_ref().map(|(identity,binding,source,pose,host_pose,id,name,balance,area,paused,ready)|native_split_camera::SplitPartnerView{
        identity:*identity,binding:*binding,source:*source,pose:*pose,host_pose:*host_pose,tool_id:id,tool_name:name,shared_balance:*balance,shared_area_m2:*area,paused:*paused,controls_ready:*ready,
    });
    if view.is_none(){
        native_split_camera::clear(world);
        let pending=world.get_resource::<NativeSessionPlay>().is_some_and(|p|pending_spawn_read(world,p).is_some());
        if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){
            if p.status.is_empty()||p.status.starts_with("Local split view:"){
                p.status=if pending{"Local split view: loading Player 2's confirmed spawn/checkpoint; no relocation."}
                    else{"Local split view: Player 2 waits for the selected controller / confirmed body (Back to join)."}.into();
            }
        }
        return;
    }
    match native_split_camera::sync(world,view,active){
        Err(e)=>if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){p.status=format!("Local split view: {e}");},
        Ok(())=>if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){if p.status.starts_with("Local split view:"){p.status.clear();}},
    }
}

pub(super) fn cancel_initial_join(world:&mut World){
    if let Some(mut lifetime)=world.get_resource_mut::<LocalSplitLifetime>(){lifetime.join_requested=false;}
}

pub(super) fn clear(world:&mut World){
    split_observers::revoke_chart_pair(world);
    world.remove_resource::<global_decor_runtime::SplitDecorObservers>();
    if world.remove_resource::<LocalSplitLifetime>().is_some(){native_split_camera::clear(world);}
}
