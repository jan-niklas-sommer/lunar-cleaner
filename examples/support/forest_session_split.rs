//! E292 native local peer presentation. The already selected Host is the
//! sole authority. This resource owns an initial join edge only, never a
//! second movement, equipment inventory, FrostSurface, wallet, clock or slot.
use super::*;

#[derive(Resource)]
struct LocalSplitLifetime { world:replica::WorldIdentity, initial_join:bool }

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
    world.insert_resource(LocalSplitLifetime{world:identity,initial_join:true});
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

/// Canonical body-space read only. The independently selected actual tool
/// reach is checked against the shared published tree/road/terrain envelope;
/// the subsequent existing trusted Host sweep and optical query remain final.
pub(super) fn partner_scene_ready(world:&World,p:&NativeSessionPlay)->bool{
    if !current(world,p){return false;}
    let (Some(pilot),Some(body),Some(equipment))=(world.get_resource::<Pilot>(),p.controls.local_partner_pose(&p.bridge),p.bridge.local_partner_equipment_snapshot())else{return false;};
    if p.bridge.source_sequence()!=Some(equipment.source_sequence){return false;}
    let Some(offer)=equipment.offer(usize::from(equipment.equipped.index))else{return false;};
    let Some(peer)=DVec3::from_array(body.foot_body).try_normalize()else{return false;};
    split_observers::peer_ready(world,pilot.dir,peer,pilot.frame,f64::from(offer.reach_m))
}

/// Called inside the real native dispatch exactly once before its one
/// Host frame. Shared menus and physical unavailable roots neutralize P2;
/// P1's own independent pause is intentionally not a simulation pause.
pub(super) fn queue_current(world:&mut World,p:&mut NativeSessionPlay,dt:f64,ready:bool,peer_ready:bool)->Result<(),String>{
    if !current(world,p){return Err("current local split lifetime unavailable".into());}
    use native_split_input::SplitPartnerMembership::{Join,Leave};
    let connected=world.get_resource::<native_split_input::NativeSplitInput>().is_some_and(|r|r.partner_connected());
    let membership=native_split_input::take_membership(world,p);
    // An explicitly selected initial controller starts a single real peer
    // admission once actual shared Host geometry is ready. Subsequent joins
    // and leaves are separate assigned-device edges, never auto-spawn retries.
    let initial=world.resource::<LocalSplitLifetime>().initial_join;
    if membership==Some(Leave){
        world.resource_mut::<LocalSplitLifetime>().initial_join=false;
        p.bridge.queue_local_partner_leave()?;
    }else if ready&&connected&&(initial||membership==Some(Join)){
        p.bridge.queue_local_partner_join()?;
        world.resource_mut::<LocalSplitLifetime>().initial_join=false;
    }
    if p.bridge.local_partner_binding().is_some(){
        let frame=native_split_input::take_partner_frame(world,p).unwrap_or(RuntimeInput{controls_enabled:false,..default()});
        let input=if ready&&peer_ready&&connected&&p.bridge.local_partner_controls_ready()
            &&membership!=Some(Leave){frame}else{RuntimeInput{controls_enabled:false,..default()}};
        p.controls.queue_local_partner_input(&p.bridge,input,dt)?;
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
        let peer=p.controls.local_partner_pose(&p.bridge).and_then(|b|DVec3::from_array(b.foot_body).try_normalize());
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
        let pose=p.controls.local_partner_pose(&p.bridge)?;
        let eq=p.bridge.local_partner_equipment_snapshot()?;
        let tool=p.bridge.economy()?.tools().get(usize::from(eq.equipped.index))?.name.clone();
        let hud=p.controls.hud(&p.bridge).ok()?;
        let actor=world.get_resource::<native_split_input::NativeSplitInput>()?;
        let ready=partner_scene_ready(world,p)&&p.bridge.local_partner_controls_ready()&&actor.partner_connected();
        Some((pose,hud.confirmed_local_pose,tool,hud.confirmed_balance?,hud.confirmed_area_m2?,actor.partner_paused(),ready))
    })();
    let view=data.as_ref().map(|(pose,host_pose,name,balance,area,paused,ready)|native_split_camera::SplitPartnerView{
        pose:*pose,host_pose:*host_pose,tool_name:name,shared_balance:*balance,shared_area_m2:*area,paused:*paused,controls_ready:*ready,
    });
    if view.is_none(){
        native_split_camera::clear(world);
        if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){
            if p.status.is_empty()||p.status.starts_with("Local split view:"){
                p.status="Local split view: Player 2 waits for the selected controller / confirmed body (Back to join).".into();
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
    if let Some(mut lifetime)=world.get_resource_mut::<LocalSplitLifetime>(){lifetime.initial_join=false;}
}

pub(super) fn clear(world:&mut World){
    if world.remove_resource::<LocalSplitLifetime>().is_some(){native_split_camera::clear(world);}
}
