//! Explicit, unverified native High SSAO/TAA experiment; no default GPU work.
//! One current existing camera, actual renderer limits/formats, no new clock.
use super::*;
use bevy::{anti_alias::taa::TemporalAntiAliasing,pbr::ScreenSpaceAmbientOcclusion,
    render::renderer::{RenderDevice,RenderAdapter,RenderAdapterInfo}};
use global_lighting::CozySsaoCandidate;

#[derive(Clone,Copy)]
struct Frame {
    entity:Entity, generation:u64,world:Option<replica::WorldIdentity>,binding:Option<u64>,
    object_generation:Option<u64>,viewport:UVec2,body:DVec3,forward:DVec3,
    frame_origin:DVec3,frame_x:DVec3,frame_up:DVec3,
}
impl Frame {
    fn cut_since(self,old:Self)->bool {
        self.entity!=old.entity||self.generation!=old.generation||self.world!=old.world
            ||self.binding!=old.binding||self.object_generation!=old.object_generation||self.viewport!=old.viewport
            ||self.body.distance_squared(old.body)>25.||self.frame_origin.distance_squared(old.frame_origin)>64.
            ||self.forward.dot(old.forward)<0.70||self.frame_x.dot(old.frame_x)<0.95||self.frame_up.dot(old.frame_up)<0.95
    }
}
#[derive(Resource,Default)]
struct SessionSsaoCandidate {
    device_ticks:Option<(u32,u32)>,device:Option<CozySsaoCandidate>,installed:Option<Entity>,previous:Option<Frame>,
}

pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_SSAO_CANDIDATE") {
        None=>Ok(()),Some(v) if v=="0"=>Ok(()),Some(v) if v=="1"=>{
            // Last sees the actual post-dispatch camera, resolved viewport,
            // and current session/menu state before render extraction.
            app.init_resource::<SessionSsaoCandidate>().add_systems(Last,sync);Ok(())
        },_=>Err("FOREST_SSAO_CANDIDATE must be 0 or 1".into()),
    }
}

fn recheck_device(world:&World,state:&mut SessionSsaoCandidate){
    let (Some(device),Some(adapter))=(world.get_resource_ref::<RenderDevice>(),world.get_resource_ref::<RenderAdapter>())else{
        state.device_ticks=None;state.device=None;return;
    };
    // Exact resource change generations: no repeated capability/format
    // probes on ordinary frames, recheck after actual renderer replacement.
    let ticks=(device.last_changed().get(),adapter.last_changed().get());
    if state.device_ticks==Some(ticks){return;}
    state.device_ticks=Some(ticks);state.previous=None;
    state.device=match CozySsaoCandidate::for_device(&device,&adapter) {
        Ok(candidate)=>{
            if let Some(info)=world.get_resource::<RenderAdapterInfo>(){
                info!("E252_SSAO_CANDIDATE_DEVICE {:?} {:?} depth={:?}; visual/performance still unverified",info.backend,info.name,candidate.depth_format());
            }
            Some(candidate)
        },Err(e)=>{warn!("E252_SSAO_CANDIDATE_REFUSED: {e}");None},
    };
}

fn current_frame(world:&mut World,candidate:CozySsaoCandidate)->Option<(Frame,bool,bool)> {
    let (generation,world_id,binding,object_generation,local_frame)={
        let owner=world.get_resource::<NativeVisualSession>()?;
        let play=world.get_resource::<NativeSessionPlay>()?;
        let pilot=world.get_resource::<Pilot>()?;
        let view=world.get_resource::<WorldView>()?;
        let book=world.get_resource::<cozy_menu::FieldState>()?;
        let map=world.get_resource::<native_interface::NativeMapFrame>()?;
        let stream=world.get_resource::<GlobalStreamRender>()?;
        let pose_current=play.controls.hud(&play.bridge).ok().is_some_and(|h|h.confirmed_local_pose.is_some())
            ||world.get_resource::<native_fleet::NativeFleetFrame>().zip(world.get_resource::<fleet::Fleet>())
                .is_some_and(|(g,f)|g.is_active(play)&&g.owns_seat(play,f));
        let stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
        if !owner.active||!book.is_hidden()||map.blocks_input()||play.shop||play.fatal_visual||play.bridge.fault().is_some()
            ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.garage_open())
            ||!pose_current||!play.history_ready||!play.snow_ready||!stream.observers_ready()||view.center!=Some(pilot.dir)
            ||stamp.is_none()||stamp!=play.object_stamp||play.bridge.guest_session()!=play.object_guest_session
            ||play.object_scene_frame!=Some(pilot.frame)||play.bridge.surface().is_none(){return None;}
        (owner.generation,play.bridge.extended_world_identity().or_else(||play.bridge.network_world()),
            play.bridge.guest_session(),play.bridge.guest_object_generation(),pilot.frame)
    };
    let mut query=world.query_filtered::<(Entity,&Camera,&Projection,&Transform,Has<ScreenSpaceAmbientOcclusion>,Has<TemporalAntiAliasing>),With<GlobalCamera>>();
    let (entity,camera,projection,transform,ssao,taa)=query.single(world).ok()?;
    let viewport=camera.physical_viewport_size()?;
    if !camera.is_active||!matches!(projection,Projection::Perspective(_))||!candidate.viewport(viewport)
        ||!transform.translation.is_finite()||!transform.rotation.is_finite(){return None;}
    let frame_origin=local_frame.origin_body();
    let body=local_frame.local_to_body(transform.translation.as_dvec3());
    let forward=(local_frame.local_to_body(transform.forward().as_vec3().as_dvec3())-frame_origin).try_normalize()?;
    let frame_x=(local_frame.local_to_body(DVec3::X)-frame_origin).try_normalize()?;
    let frame_up=(local_frame.local_to_body(DVec3::Y)-frame_origin).try_normalize()?;
    if !body.is_finite()||!forward.is_finite()||!frame_x.is_finite()||!frame_up.is_finite(){return None;}
    Some((Frame{entity,generation,world:world_id,binding,object_generation,viewport,body,forward,frame_origin,frame_x,frame_up},ssao,taa))
}

fn remove(world:&mut World,state:&mut SessionSsaoCandidate,options:CozyOptions,rig:CozyRig){
    let Some(entity)=state.installed.take()else{return;};state.previous=None;
    if world.get_entity(entity).is_ok(){
        {let mut commands=world.commands();let _=global_lighting::configure_camera(&mut commands,entity,options,&rig);}
        world.flush();
    }
    info!("E252_SSAO_CANDIDATE_OFF");
}
fn sync(world:&mut World){
    world.resource_scope(|world,mut state:Mut<SessionSsaoCandidate>|{
        recheck_device(world,&mut state);
        let Some(profile)=world.get_resource::<NativeVisualRig>()else{return;};
        let options=profile.options;
        // A separate accepted future owner is not this explicit trial.
        if options.use_ssao(){state.installed=None;state.previous=None;return;}
        let rig=world.get_resource::<NativeVisualSession>().and_then(|s|s.rig()).unwrap_or(profile.rig);
        let frame=state.device.filter(|_|options.quality==CozyQuality::High&&!options.use_ssao())
            .and_then(|c|current_frame(world,c));
        let (Some(device),Some((frame,ssao,taa)))=(state.device,frame)else{remove(world,&mut state,options,rig);return;};
        if state.installed.is_some_and(|e|e!=frame.entity){remove(world,&mut state,options,rig);}
        if state.installed.is_none() {
            // Existing independent SSAO/TAA ownership is not our trial.
            if ssao||taa{return;}
            {let mut commands=world.commands();if global_lighting::configure_camera_candidate(&mut commands,frame.entity,options,&rig,device).is_err(){return;}}
            world.flush();
            if world.get::<ScreenSpaceAmbientOcclusion>(frame.entity).is_none()||world.get::<TemporalAntiAliasing>(frame.entity).is_none(){return;}
            state.installed=Some(frame.entity);state.previous=Some(frame);
            info!("E252_SSAO_CANDIDATE_ON {}x{} exact existing camera, unverified",frame.viewport.x,frame.viewport.y);
            return;
        }
        if !ssao||!taa {
            // Ordinary graphics setting application may have reset the owner.
            // Do not leave an incomplete temporal pipeline or report it active.
            remove(world,&mut state,options,rig);return;
        }
        if state.previous.is_none_or(|old|frame.cut_since(old)) {
            if let Some(mut history)=world.get_mut::<TemporalAntiAliasing>(frame.entity){global_lighting::reset_temporal_history(&mut history);}
        }
        state.previous=Some(frame);
    });
}
