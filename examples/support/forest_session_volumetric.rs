//! E252: opt-in real High volumetric weather. The existing E176 owner still
//! owns both original density textures, its one FogVolume, precipitation and
//! time input. This adapter lends only the actual selected camera/sun and a
//! current bounded fog scalar. No new renderer/light/world/camera/clock.
use super::*;
use bevy::{asset::AssetEventSystems,camera::{Hdr,visibility::{RenderLayers,VisibilitySystems}},
    light::{FogVolume,VolumetricFog,VolumetricLight},render::{renderer::{RenderDevice,RenderAdapter},
    render_resource::{TextureFormat,TextureFormatFeatureFlags,TextureUsages,WgpuFeatures}},
    transform::TransformSystems};
use global_weather::weather_fx::{WeatherFxSync,bounded_native_fog,high_fog_owner_read,
    TerrainFogInput,TerrainFogPatch,TERRAIN_POINTS,TERRAIN_SIDE};
use preview_world_support::WeatherSupportSite;

// One existing 48x32x48 R8 density (72 KiB) and 32 ray steps. Conservative
// actual viewport ceiling while the native GPU proof is still deferred.
const MAX_PIXELS:u64=2560*1440;
#[derive(Component)]
struct OwnedWeatherFogCamera;
#[derive(Component)]
struct OwnedWeatherFogSun;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Key{world:replica::WorldIdentity,generation:u64,guest:Option<u64>,marks_generation:u64,camera:Entity,sun:Entity}
#[derive(Clone,Copy)]
struct Lease{key:Key,fog:VolumetricFog,amount:f32}
#[derive(Clone,Copy)]
struct TerrainSource{frame:LocalFrame,ground:DVec3,east:DVec3,geometry:global_weather::WeatherGeometry,observed_origin:Vec3,tick:u64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct TerrainKey{world:replica::WorldIdentity,generation:u64,guest:Option<u64>}
#[derive(Clone,Copy)]
struct TerrainCache{key:TerrainKey,geometry:global_weather::WeatherGeometry,anchor:DVec3,up:DVec3,east:DVec3,
    heights:[f32;TERRAIN_POINTS],revision:u64}
#[derive(Clone,Copy)]
struct Candidate{lease:Lease,volume:Option<Entity>,terrain:TerrainSource}
#[derive(Resource,Default)]
struct NativeVolumetric{device_ticks:Option<(u32,u32)>,supported:bool,lease:Option<Lease>,retiring:Option<(Entity,VolumetricFog)>,
    terrain_requested:bool,terrain_cache:Option<TerrainCache>,terrain_serial:u64,terrain_attempt:Option<(TerrainKey,u64)>}

/// The native visuals owner calls this after actual E176 registration, only
/// for the ordinary selected fieldbook. Low/Balanced/default remain intact.
/// Missing explicit weather stage is not a silently substituted renderer.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    let terrain=match std::env::var_os("FOREST_TERRAIN_FOG_CANDIDATE"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>return Err("FOREST_TERRAIN_FOG_CANDIDATE must be 0 or 1".into()),
    };
    match std::env::var_os("FOREST_VOLUMETRIC_FOG_CANDIDATE"){
        None if !terrain=>return Ok(()),Some(v) if v=="0"&&!terrain=>return Ok(()),Some(v) if v=="1"=>{},
        None=>return Err("Terrain fog candidate requires FOREST_VOLUMETRIC_FOG_CANDIDATE=1".into()),
        Some(v) if v=="0"=>return Err("Terrain fog candidate requires FOREST_VOLUMETRIC_FOG_CANDIDATE=1".into()),
        _=>return Err("FOREST_VOLUMETRIC_FOG_CANDIDATE must be 0 or 1".into()),
    }
    if !(app.world().contains_resource::<native_book::NativeBookController>()
        &&app.world().contains_resource::<WeatherPresentation>()
        &&app.world().get_resource::<NativeVisualSession>().is_some_and(|s|s.weather_assets)
        &&app.is_plugin_added::<StudioWeatherPlugin>()&&app.is_plugin_added::<bevy::pbr::VolumetricFogPlugin>()){
        return Err("Volumetric fog candidate requires the actual native E176 weather stage and existing renderer".into());
    }
    app.init_resource::<NativeVolumetric>()
        .configure_sets(PostUpdate,WeatherFxSync.before(AssetEventSystems).before(VisibilitySystems::CheckVisibility))
        .add_systems(PostUpdate,synchronize.after(native_object_scene).after(weather_shelter::tick)
            .after(native_book::NativeBookVisibilityReady).after(TransformSystems::Propagate)
            .after(VisibilitySystems::VisibilityPropagate).before(WeatherFxSync));
    if terrain {
        app.init_resource::<TerrainFogInput>();
        app.world_mut().resource_mut::<NativeVolumetric>().terrain_requested=true;
    }
    Ok(())
}
fn recheck_device(world:&World,s:&mut NativeVolumetric){
    let (Some(device),Some(adapter))=(world.get_resource_ref::<RenderDevice>(),world.get_resource_ref::<RenderAdapter>())else{
        s.device_ticks=None;s.supported=false;return;
    };
    let ticks=(device.last_changed().get(),adapter.last_changed().get());
    if s.device_ticks==Some(ticks){return;}
    s.device_ticks=Some(ticks);
    let features=device.features();let format=TextureFormat::R8Unorm;
    let flags=if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES){adapter.get_texture_format_features(format)}
        else{format.guaranteed_format_features(features)};
    s.supported=!cfg!(target_arch="wasm32")&&device.limits().max_texture_dimension_3d>=48
        &&flags.allowed_usages.contains(TextureUsages::TEXTURE_BINDING|TextureUsages::COPY_DST)
        &&flags.flags.contains(TextureFormatFeatureFlags::FILTERABLE);
}
fn same_pose(a:&Transform,b:&Transform)->bool{
    a.translation.is_finite()&&b.translation.is_finite()&&a.rotation.is_finite()&&b.rotation.is_finite()
        &&a.scale.is_finite()&&b.scale.is_finite()&&a.translation.distance_squared(b.translation)<=1e-6
        &&a.rotation.dot(b.rotation).abs()>=1.-1e-6&&(a.scale-b.scale).abs().max_element()<=1e-5
}
fn current_camera(world:&mut World)->Option<(Entity,Transform)>{
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok()?.focused};
    if !focused{return None;}
    let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&Transform,&GlobalTransform,
        Has<GlobalCamera>,Has<Hdr>,Option<&RenderLayers>),With<Camera3d>>();
    let mut views=q.iter(world).filter(|(_,c,..)|c.is_active);
    let (e,c,projection,local,global,is_global,hdr,layers)=views.next()?;
    let size=c.physical_viewport_size()?;
    if views.next().is_some()||!is_global||!hdr||!matches!(projection,Projection::Perspective(_))
        ||size.min_element()==0||u64::from(size.x)*u64::from(size.y)>MAX_PIXELS
        ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||world.get::<ChildOf>(e).is_some()
        ||!same_pose(local,&global.compute_transform()){return None;}
    Some((e,*local))
}
fn current_sun(world:&mut World,frame:LocalFrame,rig:CozyRig,options:CozyOptions)->Option<Entity>{
    let (expected,_,expected_pose)=rig.sun_bundle(frame,options).ok()?;
    let mut q=world.query_filtered::<(Entity,&DirectionalLight,&Transform,&GlobalTransform,Option<&InheritedVisibility>),With<NativeVisualSun>>();
    let (e,actual,local,global,visibility)=q.single(world).ok()?;
    if !actual.shadow_maps_enabled||!expected.shadow_maps_enabled||!actual.illuminance.is_finite()||actual.illuminance<=0.
        ||(actual.illuminance-expected.illuminance).abs()>1e-3*expected.illuminance.max(1.)
        ||actual.color.to_linear()!=expected.color.to_linear()||!visibility.is_some_and(|v|v.get())
        ||world.get::<Visibility>(e)==Some(&Visibility::Hidden)||world.get::<ChildOf>(e).is_some()||!same_pose(local,&expected_pose)||!same_pose(local,&global.compute_transform()){return None;}
    Some(e)
}
fn current(world:&mut World,previous:Option<Lease>)->Option<Candidate>{
    let profile=world.get_resource::<NativeVisualRig>()?;
    let options=profile.options;let frame=world.get_resource::<Pilot>()?.frame;
    let rig=world.get_resource::<NativeVisualSession>()?.rig()?;
    if options.quality!=CozyQuality::High||!options.shadows||!options.distance_fog
        ||profile.applied_frame!=frame||!profile.applied_weather{return None;}
    let (camera,pose)=current_camera(world)?;let sun=current_sun(world,frame,rig,options)?;
    let owner=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let decor=world.get_resource::<GlobalDecorBridge>()?;
    let role=play.bridge.role();let guest=play.bridge.guest_session();let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if !owner.active||owner.generation==0||!owner.weather_assets||play.shop||play.fatal_visual
        ||play.bridge.fault().is_some()||play.bridge.surface().is_none()||!play.history_ready||!play.snow_ready
        ||!stream.observers_ready()||stream.frame()!=frame||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)
        ||play.object_stamp!=Some(marks)||guest!=play.object_guest_session
        ||role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(frame))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    let world_id=play.bridge.extended_world_identity().or_else(||play.bridge.network_world())?;
    let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    let eye=DVec3::from_array(body.camera_origin);
    if !eye.is_finite()||frame.local_to_body(pose.translation.as_dvec3()).distance(eye)>0.05{return None;}
    let site=view.support.weather_support_site(eye);
    let exterior=matches!(site,WeatherSupportSite::Exterior)
        &&world.get_resource::<weather_shelter::RoofWitnessState>()?.coverage(owner.generation,site,eye,Some(decor))==Some(0.)
        &&decor.local_ready_current(world,pilot.dir,frame,10.);
    if !exterior{return None;}
    let time=play.bridge.confirmed_world_time()?;let confirmed=owner.current_weather(time.phase_tick)?;
    if confirmed.hud.confirmed_cover!=Some(0.)||confirmed.hud.in_shelter{return None;}
    let source=confirmed.decorative.as_ref()?;let weather=world.get_resource::<WeatherPresentation>()?;
    if !weather.active()||weather.layer!=0||weather.quality!=WeatherQuality::VolumeHigh||!source.active()
        ||source.geometry!=weather.geometry||source.quality!=weather.quality||source.precipitation!=weather.precipitation
        ||source.reduced_motion!=weather.reduced_motion||source.reduce_flashes!=weather.reduce_flashes||source.input.fog!=0.{return None;}
    // Compare the actual current owner input, allowing only our own exact
    // previous optional fog scalar. Retain the original precipitation vectors.
    let mut input=weather.input.clone();
    if input.fog!=0.&&!previous.is_some_and(|v|input.fog.to_bits()==v.amount.to_bits()){return None;}
    input.fog=0.;
    if input!=source.input||input.camera_world.distance(pose.translation)>0.002
        ||input.camera_right_world.dot(pose.right().as_vec3())<0.99999||input.camera_up_world.dot(pose.up().as_vec3())<0.99999{return None;}
    let amount=bounded_native_fog(confirmed.shared.fog,confirmed.hud.outside_intensity,confirmed.hud.shelter)?;
    if amount<=0.0001{return None;}
    let volume=high_fog_owner_read(world,weather.geometry)?;
    let mut settings=weather.clone();settings.input.fog=amount;
    let fog=settings.fog_view()?;
    let key=Key{world:world_id,generation:owner.generation,guest,marks_generation:marks.generation,camera,sun};
    let terrain=TerrainSource{frame,ground:confirmed.shared.ground_absolute,east:confirmed.shared.east_world,
        geometry:weather.geometry,observed_origin:weather.input.origin_world,tick:time.phase_tick};
    Some(Candidate{lease:Lease{key,fog,amount},volume,terrain})
}
fn same_fog(a:&VolumetricFog,b:&VolumetricFog)->bool{
    a.ambient_color.to_linear()==b.ambient_color.to_linear()
        &&a.ambient_intensity.to_bits()==b.ambient_intensity.to_bits()&&a.jitter.to_bits()==b.jitter.to_bits()&&a.step_count==b.step_count
}
fn genuine_lease(world:&World,v:Lease)->bool{
    world.get::<OwnedWeatherFogCamera>(v.key.camera).is_some()&&world.get::<OwnedWeatherFogSun>(v.key.sun).is_some()
        &&world.get::<VolumetricFog>(v.key.camera).is_some_and(|f|same_fog(f,&v.fog))&&world.get::<VolumetricLight>(v.key.sun).is_some()
}
fn remove_camera(world:&mut World,camera:Entity,fog:VolumetricFog){
    if world.get::<OwnedWeatherFogCamera>(camera).is_some(){
        let own=world.get::<VolumetricFog>(camera).is_some_and(|f|same_fog(f,&fog));
        if let Ok(mut e)=world.get_entity_mut(camera){if own{e.remove::<VolumetricFog>();}e.remove::<OwnedWeatherFogCamera>();}
    }
}
fn finish_retired(world:&mut World,state:&mut NativeVolumetric){
    if let Some((camera,fog))=state.retiring.take(){remove_camera(world,camera,fog);}
}
fn publish_terrain(world:&mut World,patch:Option<TerrainFogPatch>){
    if let Some(mut resource)=world.get_resource_mut::<TerrainFogInput>(){
        if resource.0!=patch{resource.0=patch;}
    }
}
fn project_patch(cache:TerrainCache,source:TerrainSource)->Option<TerrainFogPatch>{
    let frame=source.frame;
    TerrainFogPatch::new(cache.revision,cache.geometry,cache.heights,frame.body_to_local(cache.anchor).as_vec3(),
        frame.vector_to_local(cache.up).as_vec3(),frame.vector_to_local(cache.east).as_vec3(),source.observed_origin)
}
fn terrain_patch(world:&World,s:&mut NativeVolumetric,candidate:Candidate)->Option<TerrainFogPatch>{
    if !s.terrain_requested{return None;}
    let t=candidate.terrain;let key=TerrainKey{world:candidate.lease.key.world,generation:candidate.lease.key.generation,guest:candidate.lease.key.guest};
    if !t.ground.is_finite()||t.frame.local_to_body(t.observed_origin.as_dvec3()).distance(t.ground)>0.035{return None;}
    let refresh=(0.25*t.geometry.half_east_m.min(t.geometry.half_south_m)).clamp(2.,12.)as f64;
    if let Some(old)=s.terrain_cache.filter(|p|p.key==key&&p.geometry==t.geometry&&p.anchor.distance(t.ground)<=refresh){
        return project_patch(old,t); // exact current render rebase, same body lattice, zero terrain samples
    }
    if s.terrain_attempt.is_some_and(|(previous,at)|previous==key&&t.tick.checked_sub(at)
        .is_none_or(|delta|delta<2*u64::from(global_world_time::WORLD_TICK_HZ))){return None;}
    // Even an unsuitable/failed patch consumes this bounded sampling window.
    s.terrain_attempt=Some((key,t.tick));
    let view=world.get_resource::<WorldView>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;let frost=play.bridge.surface()?;
    let nominal=play.bridge.profile().identity().nominal_frost_thickness_m;
    if view.terrain.radius_m() as f32!=t.geometry.planet_radius_m||!nominal.is_finite()||nominal<0.{return None;}
    let up=t.ground.try_normalize()?;
    let east=(t.east-up*t.east.dot(up)).try_normalize()?;
    let south=east.cross(up).try_normalize()?;let east=up.cross(south).try_normalize()?;
    let mut heights=[0.;TERRAIN_POINTS];
    for z in 0..TERRAIN_SIDE{for x in 0..TERRAIN_SIDE{
        let dx=(2.*x as f64/(TERRAIN_SIDE-1)as f64-1.)*f64::from(t.geometry.half_east_m);
        let dz=(2.*z as f64/(TERRAIN_SIDE-1)as f64-1.)*f64::from(t.geometry.half_south_m);
        let direction=(t.ground+east*dx+south*dz).try_normalize()?;
        let sample=view.terrain.sample(direction)?;
        if x==TERRAIN_SIDE/2&&z==TERRAIN_SIDE/2 {
            // Weather's actual optical origin includes confirmed radial snow
            // (or actual lake hydrostatic level), not bare earth. Validate
            // exactly the existing E264 formula; visible snow is not a fake
            // inconsistent terrain witness on the very first snowy patch.
            let remaining=nominal*f64::from(frost.frost_at(direction)?)/255.;
            let outer=(sample.ground_radius_m+remaining).max(sample.water_surface_radius_m.unwrap_or(sample.ground_radius_m));
            if (sample.direction*outer).distance(t.ground)>0.05{return None;}
        }
        // Real lake surface (when present) is the optical lower boundary,
        // never guess a fog-filled hidden underwater depression.
        let surface=sample.direction*sample.water_surface_radius_m.unwrap_or(sample.ground_radius_m).max(sample.ground_radius_m);
        let local=surface-t.ground;
        if (local.dot(east)-dx).abs()>1.75||(local.dot(south)-dz).abs()>1.75{return None;}
        heights[z*TERRAIN_SIDE+x]=local.dot(up) as f32;
    }}
    let revision=s.terrain_serial.checked_add(1)?;
    let cache=TerrainCache{key,geometry:t.geometry,anchor:t.ground,up,east,heights,revision};
    let patch=project_patch(cache,t)?;
    s.terrain_cache=Some(cache);s.terrain_serial=revision;Some(patch)
}
fn clear(world:&mut World,state:&mut NativeVolumetric){
    publish_terrain(world,None);
    let Some(v)=state.lease.take()else{return;};
    if world.get::<OwnedWeatherFogSun>(v.key.sun).is_some(){
        if let Ok(mut e)=world.get_entity_mut(v.key.sun){e.remove::<(VolumetricLight,OwnedWeatherFogSun)>();}
    }
    // Pinned Bevy removes its extracted view/pipeline state for cameras still
    // carrying VolumetricFog when all VolumetricLights are absent. Give that
    // actual disabled extraction one frame before removing our camera marker
    // (no light or E176 volume remains in this frame). If a foreign volumetric
    // light has appeared, do not lend the camera at all; remove ours directly.
    let no_lights={let mut q=world.query_filtered::<Entity,With<VolumetricLight>>();q.iter(world).next().is_none()};
    if no_lights&&world.get::<OwnedWeatherFogCamera>(v.key.camera).is_some()
        &&world.get::<VolumetricFog>(v.key.camera).is_some_and(|f|same_fog(f,&v.fog)){
        state.retiring=Some((v.key.camera,v.fog));
    }else{remove_camera(world,v.key.camera,v.fog);}
    // Never remove baseline DistanceFog or somebody else's changed weather.
    if let Some(mut weather)=world.get_resource_mut::<WeatherPresentation>(){
        if weather.input.fog.to_bits()==v.amount.to_bits(){weather.input.fog=0.;}
    }
}
fn exclusive(world:&mut World,candidate:Candidate,leased:bool)->bool{
    // Pinned Bevy volumetric extraction does not filter FogVolume by ordinary
    // visibility/layers. Refuse all foreign fog cameras/lights/volume owners;
    // never remove their components or spawn a competing pass/volume.
    let mut q=world.query_filtered::<Entity,With<VolumetricFog>>();
    if q.iter(world).any(|e|!leased||e!=candidate.lease.key.camera){return false;}
    let mut q=world.query_filtered::<Entity,With<VolumetricLight>>();
    if q.iter(world).any(|e|!leased||e!=candidate.lease.key.sun){return false;}
    let mut q=world.query_filtered::<Entity,With<FogVolume>>();
    if q.iter(world).any(|e|Some(e)!=candidate.volume){return false;}
    true
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<NativeVolumetric>|{
        finish_retired(world,&mut state);
        recheck_device(world,&mut state);
        let Some(candidate)=state.supported.then(||current(world,state.lease)).flatten()else{clear(world,&mut state);return;};
        if state.lease.is_some_and(|v|v.key!=candidate.lease.key||!genuine_lease(world,v)){clear(world,&mut state);return;}
        if !exclusive(world,candidate,state.lease.is_some()){clear(world,&mut state);return;}
        let next=candidate.lease;
        if state.lease.is_none(){
            world.entity_mut(next.key.camera).insert((OwnedWeatherFogCamera,next.fog));
            world.entity_mut(next.key.sun).insert((OwnedWeatherFogSun,VolumetricLight));
        }else if state.lease.is_some_and(|v|!same_fog(&v.fog,&next.fog)){
            world.entity_mut(next.key.camera).insert(next.fog);
        }
        // This is the actual existing E176 owner, just before WeatherFxSync.
        // Nothing else in its weather input or existing camera rig changes.
        world.resource_mut::<WeatherPresentation>().input.fog=next.amount;
        let patch=terrain_patch(world,&mut state,candidate);
        publish_terrain(world,patch);
        state.lease=Some(next);
    });
}
