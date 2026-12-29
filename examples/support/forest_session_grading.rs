//! E252 small filmic grading on the already selected actual AgX HDR view.
//! No exposure adaptation, new render pass, clock, camera or competing rig.
use super::*;
use bevy::{asset::AssetEventSystems,camera::{Hdr,visibility::{RenderLayers,VisibilitySystems}},
    core_pipeline::tonemapping::Tonemapping,render::view::ColorGrading,transform::TransformSystems};
use global_weather::sky::{PaintedSky,SkyBackgroundReady,StudioSkyPlugin,current_painted_light};

#[derive(Component)]
struct OwnedCozyGrade;
struct Lease {camera:Entity,previous:Option<ColorGrading>,installed:ColorGrading}
#[derive(Resource,Default)]
struct NativeGrade {lease:Option<Lease>}
fn smooth(lo:f32,hi:f32,v:f32)->f32{let t=((v-lo)/(hi-lo)).clamp(0.,1.);t*t*(3.-2.*t)}

/// The ordinary visuals owner calls this after actual E235 install. The
/// default and Low profiles keep the exact existing AgX/neutral camera.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_COLOR_GRADING_CANDIDATE"){
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_COLOR_GRADING_CANDIDATE must be 0 or 1".into()),
    }
    if !(app.world().contains_resource::<native_book::NativeBookController>()&&app.is_plugin_added::<StudioSkyPlugin>()){
        return Err("Native grading candidate requires actual selected E235 fieldbook sky".into());
    }
    app.init_resource::<NativeGrade>()
        .configure_sets(PostUpdate,SkyBackgroundReady.before(AssetEventSystems).before(VisibilitySystems::CheckVisibility))
        .add_systems(PostUpdate,synchronize.after(SkyBackgroundReady).after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady).after(TransformSystems::Propagate)
            .after(VisibilitySystems::VisibilityPropagate).before(VisibilitySystems::CheckVisibility));
    Ok(())
}
fn camera(world:&mut World)->Option<(Entity,Vec3)>{
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok()?.focused};
    if !focused{return None;}
    let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&Transform,&GlobalTransform,Has<GlobalCamera>,Has<Hdr>,Option<&RenderLayers>,Option<&Tonemapping>),With<Camera3d>>();
    let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let(e,c,p,t,g,native,hdr,layers,tone)=active.next()?;
    if active.next().is_some()||!native||!hdr||!matches!(p,Projection::Perspective(_))
        ||!matches!(tone,Some(Tonemapping::AgX))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0)
        ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||world.get::<ChildOf>(e).is_some(){return None;}
    let actual=g.compute_transform();
    if !actual.translation.is_finite()||!actual.rotation.is_finite()||!actual.scale.is_finite()||!t.translation.is_finite()||!t.rotation.is_finite()||!t.scale.is_finite()
        ||actual.translation.distance_squared(t.translation)>1e-6||actual.rotation.dot(t.rotation).abs()<0.999999
        ||(actual.scale-Vec3::ONE).abs().max_element()>1e-5{return None;}
    Some((e,actual.translation))
}
/// Only current real approved optical parameters. All controls are continuous
/// bounded offsets from neutral, with exact unchanged exposure/hue and no
/// histogram, camera animation or independent clock. Artistic grading is
/// intentionally considerably weaker than the source light and sky palettes.
fn grade(elevation:f32,night:f32,cloud:f32,whiteout:f32,cover:f32,strength:f32)->Option<ColorGrading>{
    if !elevation.is_finite()||elevation.abs()>90.
        ||[night,cloud,whiteout,cover,strength].iter().any(|v|!v.is_finite()||!(0. ..=1.).contains(v)){return None;}
    let warm=(1.-smooth(6.,28.,elevation))*(1.-night);
    let over=smooth(0.06,1.,cloud);
    let s=strength*(1.-0.45*cover);
    let mut value=ColorGrading::default();
    // These are tiny CIE xy chromaticity offsets, not Kelvin, and retain the
    // real orange thermal lights and snow's white point. No exposure change.
    value.global.temperature=s*(0.0030*warm*(1.-over)-0.0024*night-0.0011*over);
    value.global.tint=s*(0.0011*warm-0.0006*over-0.0004*night);
    value.global.post_saturation=1.+s*(0.014*warm-0.020*over-0.022*whiteout-0.012*night);
    value.shadows.saturation=1.+s*(0.018*night-0.025*whiteout);
    value.midtones.saturation=1.+s*(0.018*warm-0.016*over);
    value.highlights.saturation=1.-s*(0.025+0.010*whiteout);
    value.highlights.gain=1.-s*(0.015+0.009*(1.-night)*(1.-over));
    Some(value)
}
fn current(world:&mut World)->Option<(Entity,ColorGrading)>{
    let (camera,translation)=camera(world)?;let sky=current_painted_light(world)?;
    let profile=world.get_resource::<NativeVisualRig>()?;let pilot=world.get_resource::<Pilot>()?;
    let session=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let view=world.get_resource::<WorldView>()?;
    let frame=pilot.frame;let guest=play.bridge.guest_session();let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let quality=match profile.options.quality{CozyQuality::Low=>return None,CozyQuality::Balanced=>0.65,CozyQuality::High=>1.};
    if !session.active||session.generation==0||session.rig().is_none()||profile.applied_frame!=frame||!profile.applied_weather
        ||play.shop||play.fatal_visual||play.bridge.fault().is_some()||play.bridge.surface().is_none()||!play.history_ready||!play.snow_ready
        ||!stream.observers_ready()||stream.frame()!=frame||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)
        ||play.object_stamp!=Some(marks)||play.object_guest_session!=guest
        ||play.bridge.role()==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(frame))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    play.bridge.extended_world_identity().or_else(||play.bridge.network_world())?;
    let eye=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !eye.is_finite()||frame.local_to_body(translation.as_dvec3()).distance(eye)>0.05{return None;}
    let tick=play.bridge.confirmed_world_time()?.phase_tick;
    let weather=session.current_weather(tick)?;
    if PaintedSky::from_weather(sky.input,weather.shared.cloud_cover,0.).ok()?!=sky.art
        ||sky.input.frame().ok()?.up.dot(frame.vector_to_local(eye.try_normalize()?).as_vec3())<0.99999{return None;}
    let cover=weather.hud.confirmed_cover?;
    let value=grade(sky.input.sun_elevation_deg,sky.art.night,sky.art.cloud_cover,weather.hud.outside_intensity,cover,quality)?;
    Some((camera,value))
}
fn owns(world:&World,l:&Lease)->bool{
    world.get::<OwnedCozyGrade>(l.camera).is_some()&&world.get::<ColorGrading>(l.camera)==Some(&l.installed)
}
fn release(world:&mut World,s:&mut NativeGrade){
    let Some(l)=s.lease.take()else{return;};
    if world.get::<OwnedCozyGrade>(l.camera).is_none(){return;}
    let ours=owns(world,&l);
    if let Ok(mut e)=world.get_entity_mut(l.camera){
        if ours{if let Some(old)=l.previous{e.insert(old);}else{e.remove::<ColorGrading>();}}
        e.remove::<OwnedCozyGrade>();
    }
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut s:Mut<NativeGrade>|{
        let Some((camera,next))=current(world)else{release(world,&mut s);return;};
        if s.lease.as_ref().is_some_and(|l|l.camera!=camera||!owns(world,l)){
            release(world,&mut s);return;
        }
        if let Some(l)=s.lease.as_mut(){
            if next!=l.installed{world.entity_mut(camera).insert(next.clone());l.installed=next;}
        }else{
            // Neutral baseline (or absent) only. Never appropriate user or
            // foreign creative grading, including a stale foreign owner tag.
            if world.get::<OwnedCozyGrade>(camera).is_some(){return;}
            let previous=world.get::<ColorGrading>(camera).cloned();
            if previous.as_ref().is_some_and(|v|*v!=ColorGrading::default()){return;}
            world.entity_mut(camera).insert((OwnedCozyGrade,next.clone()));
            s.lease=Some(Lease{camera,previous,installed:next});
        }
    });
}
