//! E252 optional cheap actual sky-coloured outdoor indirect light. One
//! existing HDR camera and its existing ambient budget; no additional key,
//! renderer, atmosphere, capture camera or playback/weather authority.
use super::*;
use bevy::{asset::AssetEventSystems,camera::{Hdr,visibility::{RenderLayers,VisibilitySystems}},
    light::{AmbientLight,EnvironmentMapLight,GeneratedEnvironmentMapLight,AtmosphereEnvironmentMapLight},
    render::{renderer::{RenderDevice,RenderAdapter},render_resource::{TextureFormat,TextureFormatFeatureFlags,TextureUsages,
        WgpuFeatures,TextureDimension,TextureViewDimension}},transform::TransformSystems};
use global_weather::sky::{PaintedLightRead,SkyBackgroundReady,StudioSkyPlugin,current_painted_light,
    lighting::{self,OpticalKey,DIFFUSE_SIDE,SPECULAR_SIDE,SPECULAR_MIPS}};
use preview_world_support::WeatherSupportSite;

// Move only this conservative share of the existing ambient budget into a
// directional sky map. Existing camera exposure/sun/GlobalAmbientLight remain.
const SHARE:f32=0.16;
const MIN_REBUILD_TICKS:u64=global_world_time::WORLD_TICK_HZ as u64;
#[derive(Component)]
struct OwnedOutdoorIbl;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct SessionKey {world:replica::WorldIdentity,generation:u64,guest:Option<u64>}
struct Maps {session:SessionKey,optics:OpticalKey,last_tick:u64,diffuse:Handle<Image>,specular:Handle<Image>}
struct Lease {camera:Entity,ambient:AmbientLight,environment:EnvironmentMapLight}
#[derive(Resource,Default)]
struct OutdoorIbl {device:Option<(u32,u32)>,supported:bool,maps:Option<Maps>,lease:Option<Lease>}
struct Current {session:SessionKey,tick:u64,camera:Entity,read:PaintedLightRead,optics:OpticalKey,
    rotation:Quat,ambient:AmbientLight,intensity:f32}

/// Separate native visuals hook only after actual E235 installation. Default
/// and lower profiles never register an additional atmosphere/view/plugin.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_OUTDOOR_IBL_CANDIDATE"){
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_OUTDOOR_IBL_CANDIDATE must be 0 or 1".into()),
    }
    if !(app.world().contains_resource::<native_book::NativeBookController>()
        &&app.is_plugin_added::<StudioSkyPlugin>()){
        return Err("Outdoor IBL candidate requires actual native E235 painted sky".into());
    }
    app.init_resource::<OutdoorIbl>()
        .configure_sets(PostUpdate,SkyBackgroundReady.before(AssetEventSystems).before(VisibilitySystems::CheckVisibility))
        .add_systems(PostUpdate,synchronize.after(SkyBackgroundReady).after(native_object_scene)
            .after(weather_shelter::tick).after(native_book::NativeBookVisibilityReady)
            .after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
            .before(AssetEventSystems).before(VisibilitySystems::CheckVisibility));
    Ok(())
}
fn recheck_device(world:&World,s:&mut OutdoorIbl){
    let (Some(device),Some(adapter))=(world.get_resource_ref::<RenderDevice>(),world.get_resource_ref::<RenderAdapter>())else{
        s.device=None;s.supported=false;return;
    };
    let ticks=(device.last_changed().get(),adapter.last_changed().get());if s.device==Some(ticks){return;}
    s.device=Some(ticks);let features=device.features();let format=TextureFormat::Rgba8Unorm;
    let f=if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES){adapter.get_texture_format_features(format)}
        else{format.guaranteed_format_features(features)};
    s.supported=!cfg!(target_arch="wasm32")&&device.limits().max_texture_dimension_2d>=SPECULAR_SIDE
        &&device.limits().max_texture_array_layers>=6&&f.flags.contains(TextureFormatFeatureFlags::FILTERABLE)
        &&f.allowed_usages.contains(TextureUsages::TEXTURE_BINDING|TextureUsages::COPY_DST);
}
fn camera(world:&mut World)->Option<(Entity,Transform)>{
    let focused={let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();q.single(world).ok()?.focused};
    if !focused{return None;}
    let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&Transform,&GlobalTransform,Has<GlobalCamera>,Has<Hdr>,Option<&RenderLayers>),With<Camera3d>>();
    let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let(e,c,p,t,g,native,hdr,layers)=active.next()?;
    let actual=g.compute_transform();
    if active.next().is_some()||!native||!hdr||!matches!(p,Projection::Perspective(_))
        ||c.physical_viewport_size().is_none_or(|v|v.min_element()==0)
        ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||world.get::<ChildOf>(e).is_some()
        ||!actual.translation.is_finite()||!actual.rotation.is_finite()||!actual.scale.is_finite()
        ||actual.translation.distance_squared(t.translation)>1e-6||actual.rotation.dot(t.rotation).abs()<0.999999
        ||(actual.scale-Vec3::ONE).abs().max_element()>1e-5{return None;}
    Some((e,actual))
}
fn same_environment(a:&EnvironmentMapLight,b:&EnvironmentMapLight)->bool{
    a.diffuse_map==b.diffuse_map&&a.specular_map==b.specular_map&&a.intensity.to_bits()==b.intensity.to_bits()
        &&a.rotation==b.rotation&&a.affects_lightmapped_mesh_diffuse==b.affects_lightmapped_mesh_diffuse
}
fn same_ambient(a:&AmbientLight,b:&AmbientLight)->bool{
    a.color.to_linear()==b.color.to_linear()&&a.brightness.to_bits()==b.brightness.to_bits()
        &&a.affects_lightmapped_meshes==b.affects_lightmapped_meshes
}
fn owns_pair(world:&World,lease:&Lease)->bool{
    world.get::<OwnedOutdoorIbl>(lease.camera).is_some()
        &&world.get::<EnvironmentMapLight>(lease.camera).is_some_and(|v|same_environment(v,&lease.environment))
        &&world.get::<AmbientLight>(lease.camera).is_some_and(|v|same_ambient(v,&lease.ambient))
}
fn uncontested(world:&mut World,camera:Entity,previous:Option<&Lease>)->bool{
    let permitted=previous.filter(|p|p.camera==camera&&owns_pair(world,p)).map(|p|p.camera);
    if world.get::<AmbientLight>(camera).is_some()&&permitted.is_none(){return false;}
    let mut q=world.query_filtered::<Entity,Or<(With<EnvironmentMapLight>,With<GeneratedEnvironmentMapLight>,With<AtmosphereEnvironmentMapLight>)>>();
    q.iter(world).all(|e|Some(e)==permitted&&world.get::<GeneratedEnvironmentMapLight>(e).is_none()
        &&world.get::<AtmosphereEnvironmentMapLight>(e).is_none())
}
fn current(world:&mut World,previous:Option<&Lease>)->Option<Current>{
    let (camera,pose)=camera(world)?;
    if !uncontested(world,camera,previous){return None;}
    let read=current_painted_light(world)?;
    let profile=world.get_resource::<NativeVisualRig>()?;let pilot=world.get_resource::<Pilot>()?;
    let owner=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let role=play.bridge.role();let guest=play.bridge.guest_session();let frame=pilot.frame;
    if profile.options.quality!=CozyQuality::High||profile.applied_frame!=frame||!profile.applied_weather
        ||!owner.active||owner.generation==0||play.shop||play.fatal_visual||play.bridge.fault().is_some()
        ||play.bridge.surface().is_none()||!play.history_ready||!play.snow_ready||!stream.observers_ready()
        ||stream.frame()!=frame||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)
        ||play.object_stamp!=Some(marks)||play.object_guest_session!=guest
        ||role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(frame))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    let world_id=play.bridge.extended_world_identity().or_else(||play.bridge.network_world())?;
    let eye=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !eye.is_finite()||frame.local_to_body(pose.translation.as_dvec3()).distance(eye)>0.05{return None;}
    let site=view.support.weather_support_site(eye);
    if !matches!(site,WeatherSupportSite::Exterior)
        ||world.get_resource::<weather_shelter::RoofWitnessState>()?.coverage(owner.generation,site,eye,Some(decor))!=Some(0.)
        ||!decor.local_ready_current(world,pilot.dir,frame,10.){return None;}
    let tick=play.bridge.confirmed_world_time()?.phase_tick;
    let weather=owner.current_weather(tick)?;
    if weather.hud.in_shelter||weather.hud.confirmed_cover!=Some(0.)
        ||global_weather::sky::PaintedSky::from_weather(read.input,weather.shared.cloud_cover,0.).ok()?!=read.art{return None;}
    let radial=read.input.frame().ok()?;let rig=owner.rig()?;
    // Keep the environment gradient/azimuth from the real painted solar
    // input, not from the gentle approved artistic anti-solar night key.
    // Both must still match their one real current declared light contract.
    let expected_key=read.input.sun_direction(radial)*native_sky::key_direction_sign(read.input.sun_elevation_deg);
    if radial.up.dot(frame.vector_to_local(eye.try_normalize()?).as_vec3())<0.99999
        ||expected_key.dot(frame.vector_to_local(rig.key_direction_body).as_vec3())<0.99999{return None;}
    let base=world.get_resource::<GlobalAmbientLight>()?;let colour=base.color.to_linear();
    if base.brightness.to_bits()!=rig.fill_brightness.to_bits()||colour!=rig.fill_color.to_linear()
        ||!base.brightness.is_finite()||base.brightness<=0.||[colour.red,colour.green,colour.blue].iter().any(|v|!v.is_finite()||*v<0.){return None;}
    // Strict conservative per-channel cap of the actual old fill budget; not
    // a guessed lumen/sun gain. Keep the existing global ambient untouched.
    let intensity=base.brightness*SHARE*colour.red.min(colour.green).min(colour.blue).clamp(0.,1.);
    if !intensity.is_finite()||intensity<=0.001{return None;}
    let ambient=AmbientLight{color:base.color,brightness:base.brightness*(1.-SHARE),affects_lightmapped_meshes:base.affects_lightmapped_meshes};
    Some(Current{session:SessionKey{world:world_id,generation:owner.generation,guest},tick,camera,read,
        optics:OpticalKey::from_read(read)?,rotation:lighting::world_to_cube(read)?,ambient,intensity})
}
fn release(world:&mut World,s:&mut OutdoorIbl){
    let Some(lease)=s.lease.take()else{return;};
    if world.get::<OwnedOutdoorIbl>(lease.camera).is_none(){return;}
    let env=world.get::<EnvironmentMapLight>(lease.camera).is_some_and(|v|same_environment(v,&lease.environment));
    let ambient=world.get::<AmbientLight>(lease.camera).is_some_and(|v|same_ambient(v,&lease.ambient));
    if let Ok(mut e)=world.get_entity_mut(lease.camera){
        if env{e.remove::<EnvironmentMapLight>();}if ambient{e.remove::<AmbientLight>();}e.remove::<OwnedOutdoorIbl>();
    }
}
fn valid_cube(image:&Image,side:u32,mips:u32)->bool{
    let d=&image.texture_descriptor;let mut size=0usize;
    for i in 0..mips{size+=(6*(side>>i)*(side>>i)*4)as usize;}
    d.dimension==TextureDimension::D2&&d.format==TextureFormat::Rgba8Unorm&&d.size.width==side&&d.size.height==side
        &&d.size.depth_or_array_layers==6&&d.mip_level_count==mips&&image.data.as_ref().is_some_and(|v|v.len()==size)
        &&image.texture_view_descriptor.as_ref().is_some_and(|v|v.dimension==Some(TextureViewDimension::Cube))
}
fn maps(world:&mut World,state:&mut OutdoorIbl,now:&Current)->Option<(Handle<Image>,Handle<Image>)>{
    let existing=state.maps.as_ref();
    if let Some(old)=existing{
        let assets=world.get_resource::<Assets<Image>>()?;
        if !assets.get(&old.diffuse).is_some_and(|v|valid_cube(v,DIFFUSE_SIDE,1))
            ||!assets.get(&old.specular).is_some_and(|v|valid_cube(v,SPECULAR_SIDE,SPECULAR_MIPS)){return None;}
        if old.session==now.session{
            let elapsed=now.tick.checked_sub(old.last_tick)?;
            if old.optics==now.optics||elapsed<MIN_REBUILD_TICKS {
                return old.optics.near(now.optics).then(||(old.diffuse.clone(),old.specular.clone()));
            }
        }
    }
    let (diffuse,specular)=lighting::build(now.read)?;
    let mut assets=world.get_resource_mut::<Assets<Image>>()?;
    if let Some(old)=state.maps.as_mut(){
        *assets.get_mut(&old.diffuse)?=diffuse;*assets.get_mut(&old.specular)?=specular;
        old.session=now.session;old.optics=now.optics;old.last_tick=now.tick;
    }else{
        state.maps=Some(Maps{session:now.session,optics:now.optics,last_tick:now.tick,
            diffuse:assets.add(diffuse),specular:assets.add(specular)});
    }
    let m=state.maps.as_ref()?;Some((m.diffuse.clone(),m.specular.clone()))
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<OutdoorIbl>|{
        recheck_device(world,&mut state);
        let Some(now)=state.supported.then(||current(world,state.lease.as_ref())).flatten()else{release(world,&mut state);return;};
        if state.lease.as_ref().is_some_and(|p|p.camera!=now.camera||!owns_pair(world,p)){release(world,&mut state);return;}
        let Some((diffuse,specular))=maps(world,&mut state,&now)else{release(world,&mut state);return;};
        let env=EnvironmentMapLight{diffuse_map:diffuse,specular_map:specular,intensity:now.intensity,
            rotation:now.rotation,affects_lightmapped_mesh_diffuse:false};
        // Either exact own pair, or no pair. Never override an unrelated view.
        if state.lease.is_none(){world.entity_mut(now.camera).insert((OwnedOutdoorIbl,env.clone(),now.ambient.clone()));}
        else {
            if world.get::<EnvironmentMapLight>(now.camera).is_some_and(|e|!same_environment(e,&env)){
                world.entity_mut(now.camera).insert(env.clone());
            }
            if world.get::<AmbientLight>(now.camera).is_some_and(|a|!same_ambient(a,&now.ambient)){
                world.entity_mut(now.camera).insert(now.ambient.clone());
            }
        }
        state.lease=Some(Lease{camera:now.camera,ambient:now.ambient,environment:env});
    });
}
