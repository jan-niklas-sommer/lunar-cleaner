//! E255 actual spatial cloud shade using the one existing directional shadow
//! map. One bounded camera-excluded caster; no global-lux animation, second
//! renderer/key/sky/clock, new physics or material swaps on scenery.
use super::*;
use bevy::{asset::{AssetEventSystems,AssetId,RenderAssetUsages},
    camera::{Hdr,primitives::Aabb,visibility::{RenderLayers,VisibilitySystems}},image::ImageSampler,
    light::{NotShadowReceiver,SimulationLightSystems},
    render::{Render,RenderApp,RenderSystems,extract_resource::{ExtractResource,ExtractResourcePlugin},
        render_asset::RenderAssets,texture::GpuImage,render_resource::{Extent3d,TextureDimension,TextureFormat}},
    transform::TransformSystems};
use global_weather::sky::{PaintedSky,PaintedCloudRead,SkyBackgroundReady,StudioSkyPlugin,current_painted_cloud};
use preview_scene_contact::SceneContactTag;
use preview_world_support::WeatherSupportSite;
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};

// Native world uses layer 0. Only our actual selected sun borrows this
// reserved shadow-only layer; every active camera must exclude it.
const CLOUD_LAYER:usize=47;
const SIDE:u32=96;
const CLOUD_HEIGHT:f64=22.;
const HALF:f64=100.;
const REFRESH_TICKS:u64=global_world_time::WORLD_TICK_HZ as u64;
#[derive(Component)]struct OwnedCloudCaster;
#[derive(Component)]struct OwnedCloudSun;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Key{world:replica::WorldIdentity,generation:u64,guest:Option<u64>}
struct Lease{sun:Entity,previous:Option<RenderLayers>}
#[derive(Clone,Copy)]
struct Patch{key:Key,anchor:DVec3,up:DVec3,east:DVec3,south:DVec3,shift:DVec3,cover:f32,
    relief:AssetId<Image>,tick:u64}
struct Proxy{entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>,mask:Handle<Image>}
#[derive(Resource,Default)]
struct CloudShade{lease:Option<Lease>,proxy:Option<Proxy>,patch:Option<Patch>}
/// Real initial texture residency witness from the existing render world,
/// not a CPU image assumed ready. This is a read after PrepareAssets, no pass.
#[derive(Resource,Clone,Default,ExtractResource)]
#[extract_app(RenderApp)]
struct Upload{image:Option<AssetId<Image>>,ack:Arc<AtomicBool>}
struct Current{key:Key,sun:Entity,frame:LocalFrame,ground:DVec3,up:DVec3,east:DVec3,south:DVec3,
    desired:DVec3,shift:DVec3,tick:u64,source:PaintedCloudRead}

/// Separate native hook after actual E235 installation. Default/Low/Balanced
/// untouched, incompatible view/proof fails closed without a shadow caster.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_CLOUD_SHADE_CANDIDATE"){
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_CLOUD_SHADE_CANDIDATE must be 0 or 1".into()),
    }
    if !(app.world().contains_resource::<native_book::NativeBookController>()&&app.is_plugin_added::<StudioSkyPlugin>()
        &&app.get_sub_app(RenderApp).is_some()){return Err("Cloud shade requires actual native painted E235 and renderer".into());}
    app.init_resource::<CloudShade>().init_resource::<Upload>().add_plugins(ExtractResourcePlugin::<Upload>::default())
        .configure_sets(PostUpdate,SkyBackgroundReady.before(AssetEventSystems).before(VisibilitySystems::CheckVisibility))
        .add_systems(PostUpdate,synchronize.after(SkyBackgroundReady).after(native_object_scene)
            .after(weather_shelter::tick).after(native_book::NativeBookVisibilityReady).after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
            .before(AssetEventSystems).before(VisibilitySystems::CheckVisibility)
            .before(SimulationLightSystems::UpdateDirectionalLightCascades).before(SimulationLightSystems::CheckLightVisibility));
    app.get_sub_app_mut(RenderApp).expect("earlier actual render app").add_systems(Render,uploaded.after(RenderSystems::PrepareAssets));
    Ok(())
}
fn uploaded(req:Option<Res<Upload>>,images:Res<RenderAssets<GpuImage>>){
    let Some(req)=req else{return;};let Some(id)=req.image else{return;};
    if req.ack.load(Ordering::Relaxed){return;}
    if images.get(id).is_some_and(|im|im.had_data&&im.texture.format()==TextureFormat::Rgba8UnormSrgb
        &&im.texture.size().width==SIDE&&im.texture.size().height==SIDE){req.ack.store(true,Ordering::Release);}
}
fn shade_layers()->RenderLayers{RenderLayers::from_layers(&[0,CLOUD_LAYER])}
fn owned_sun(world:&World,l:&Lease)->bool{
    world.get::<OwnedCloudSun>(l.sun).is_some()&&world.get::<RenderLayers>(l.sun)==Some(&shade_layers())
}
fn current(world:&mut World,previous:Option<&Lease>)->Option<Current>{
    let focused={let mut w=world.query_filtered::<&Window,With<PrimaryWindow>>();w.single(world).ok()?.focused};
    if !focused{return None;}
    // All actual active render cameras, including overlays, must exclude the
    // shadow layer. Only the single genuine active 3D world camera qualifies.
    {let mut q=world.query::<(&Camera,Option<&RenderLayers>)>();
     if q.iter(world).any(|(c,l)|c.is_active&&l.is_some_and(|l|l.intersects(&RenderLayers::layer(CLOUD_LAYER)))){return None;}}
    let (camera,translation)={let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&GlobalTransform,Has<GlobalCamera>,Has<Hdr>,Option<&RenderLayers>),With<Camera3d>>();
        let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let(e,c,p,t,native,hdr,l)=active.next()?;
        if active.next().is_some()||!native||!hdr||!matches!(p,Projection::Perspective(_))
            ||l.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0){return None;}
        (e,t.translation())};
    let source=current_painted_cloud(world)?;
    if source.sky.input.sun_elevation_deg<16.||source.sky.art.night!=0.||source.sky.art.cloud_cover<0.035
        ||source.sky.art.cloud_cover>0.95{return None;}
    let sun={let mut q=world.query_filtered::<Entity,With<DirectionalLight>>();q.single(world).ok()?};
    if world.get::<NativeVisualSun>(sun).is_none()||world.get::<ChildOf>(sun).is_some(){return None;}
    if previous.is_none_or(|l|l.sun!=sun||!owned_sun(world,l)){
        if world.get::<OwnedCloudSun>(sun).is_some()||world.get::<RenderLayers>(sun).is_some_and(|l|*l!=RenderLayers::layer(0)){return None;}
    }
    let profile=world.get_resource::<NativeVisualRig>()?;let pilot=world.get_resource::<Pilot>()?;
    let state=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;let frame=pilot.frame;
    let role=play.bridge.role();let guest=play.bridge.guest_session();let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if profile.options.quality!=CozyQuality::High||!profile.options.shadows||profile.applied_frame!=frame||!profile.applied_weather
        ||!state.active||state.generation==0||play.shop||play.fatal_visual||play.bridge.fault().is_some()
        ||play.bridge.surface().is_none()||!play.history_ready||!play.snow_ready||!stream.observers_ready()
        ||stream.frame()!=frame||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)||play.object_stamp!=Some(marks)
        ||play.object_guest_session!=guest||role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(frame))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    let eye=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !eye.is_finite()||!translation.is_finite()||frame.local_to_body(translation.as_dvec3()).distance(eye)>0.05{return None;}
    // Use real daylight from the existing current approved sky and key. The
    // artistic night key is never a cloud-shadow optical source here.
    let rig=state.rig()?;let radial=source.sky.input.frame().ok()?;
    let actual=world.get::<DirectionalLight>(sun)?;let(local,global)=(world.get::<Transform>(sun)?,world.get::<GlobalTransform>(sun)?);
    let (expected,_,pose)=rig.sun_bundle(frame,profile.options).ok()?;let gt=global.compute_transform();
    if !actual.shadow_maps_enabled||!actual.illuminance.is_finite()||actual.illuminance<=1.
        ||(actual.illuminance-expected.illuminance).abs()>1e-3*expected.illuminance.max(1.)
        ||actual.color.to_linear()!=expected.color.to_linear()||!world.get::<InheritedVisibility>(sun).is_some_and(|v|v.get())
        ||local.translation.distance_squared(pose.translation)>1e-6||local.rotation.dot(pose.rotation).abs()<0.999999
        ||gt.translation.distance_squared(local.translation)>1e-6||gt.rotation.dot(local.rotation).abs()<0.999999
        ||source.sky.input.sun_direction(radial).dot(frame.vector_to_local(rig.key_direction_body).as_vec3())<0.99999{return None;}
    let tick=play.bridge.confirmed_world_time()?.phase_tick;let weather=state.current_weather(tick)?;
    let site=view.support.weather_support_site(eye);
    if PaintedSky::from_weather(source.sky.input,weather.shared.cloud_cover,0.).ok()?!=source.sky.art
        ||weather.hud.in_shelter||weather.hud.confirmed_cover!=Some(0.)||!matches!(site,WeatherSupportSite::Exterior)
        ||world.get_resource::<weather_shelter::RoofWitnessState>()?.coverage(state.generation,site,eye,Some(decor))!=Some(0.)
        ||!decor.local_ready_current(world,pilot.dir,frame,10.){return None;}
    let ground=weather.shared.ground_absolute;let up=ground.try_normalize()?;
    let east=(weather.shared.east_world-up*weather.shared.east_world.dot(up)).try_normalize()?;
    let south=east.cross(up).try_normalize()?;let east=up.cross(south).try_normalize()?;
    let solar=rig.key_direction_body;let elev=solar.dot(up);
    if !(elev>=0.26&&elev<=1.00001){return None;}
    let desired=ground+solar*(CLOUD_HEIGHT/elev);
    let wind=weather.shared.wind_world_mps;
    if !wind.is_finite()||!wind.length().is_finite(){return None;}
    // Slow, bounded displacement derived from the exact published sky phase
    // (including its reduce-motion latch) and actual E127 wind direction.
    // Geographic coordinates are absolute body metres, never screen UV/time.
    let shift=wind.normalize_or_zero()*wind.length().min(12.)*0.45*f64::from(source.motion.x);
    let key=Key{world:play.bridge.extended_world_identity().or_else(||play.bridge.network_world())?,generation:state.generation,guest};
    let _=camera;
    Some(Current{key,sun,frame,ground,up,east,south,desired,shift,tick,source})
}
fn smooth(lo:f64,hi:f64,v:f64)->f64{let t=((v-lo)/(hi-lo)).clamp(0.,1.);t*t*(3.-2.*t)}
struct Relief<'a>{bytes:&'a[u8],width:i64,height:i64}
impl<'a> Relief<'a>{
    fn new(image:&'a Image)->Option<Self>{
        let d=&image.texture_descriptor;let w=d.size.width as usize;let h=d.size.height as usize;
        if d.format!=TextureFormat::Rgba8Unorm||d.dimension!=TextureDimension::D2||d.size.depth_or_array_layers!=1
            ||w<8||h<8||w>4096||h>4096{return None;}
        let count=w.checked_mul(h)?.checked_mul(4)?;let bytes=image.data.as_ref()?.get(..count)?;
        Some(Self{bytes,width:w as i64,height:h as i64})
    }
    fn r(&self,x:i64,y:i64)->f64{let i=(y.clamp(0,self.height-1)*self.width+x.rem_euclid(self.width))as usize*4;
        f64::from(self.bytes[i])/255.}
    fn sample(&self,u:f64,v:f64)->f64{
        // Same original red coverage motif; mirrored V avoids inventing a
        // discontinuous wrap of the authored atlas's nonperiodic vertical row.
        let x=u.rem_euclid(1.)*self.width as f64-0.5;
        let y=(1.-(v.rem_euclid(2.)-1.).abs())*self.height as f64-0.5;
        let ix=x.floor()as i64;let iy=y.floor()as i64;let(fx,fy)=(x-ix as f64,y-iy as f64);
        (self.r(ix,iy)*(1.-fx)+self.r(ix+1,iy)*fx)*(1.-fy)+(self.r(ix,iy+1)*(1.-fx)+self.r(ix+1,iy+1)*fx)*fy
    }
}
fn cover_at(relief:&Relief,body:DVec3,shift:DVec3)->f64{
    let p=(body+shift)/92.;let n=body.normalize().abs();let w=n*n;let w=w*w;let w=w/(w.x+w.y+w.z).max(1e-9);
    relief.sample(p.z,p.y)*w.x+relief.sample(p.x,p.z)*w.y+relief.sample(p.x,p.y)*w.z
}
fn mask_bytes(relief:&Relief,patch:Patch)->Vec<u8>{
    let mut bytes=Vec::with_capacity((SIDE*SIDE*4)as usize);
    let threshold=0.82-0.26*f64::from(patch.cover);
    for y in 0..SIDE{for x in 0..SIDE{
        let u=(x as f64+0.5)/SIDE as f64;let v=(y as f64+0.5)/SIDE as f64;
        // Default Rectangle UV v=0 at +Y: local Y points south in this plane.
        let body=patch.anchor+patch.east*((2.*u-1.)*HALF)+patch.south*((1.-2.*v)*HALF);
        let motif=cover_at(relief,body,patch.shift);
        let edge=smooth(0.01,0.18,u)*smooth(0.01,0.18,1.-u)*smooth(0.01,0.18,v)*smooth(0.01,0.18,1.-v);
        let alpha=smooth(threshold-0.08,threshold+0.08,motif)*edge;
        bytes.extend([255,255,255,(alpha*255.).round() as u8]);
    }}bytes
}
fn texture(bytes:Vec<u8>)->Image{
    let mut image=Image::new(Extent3d{width:SIDE,height:SIDE,depth_or_array_layers:1},TextureDimension::D2,bytes,
        TextureFormat::Rgba8UnormSrgb,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
    image.sampler=ImageSampler::linear();image
}
fn choose_patch(world:&mut World,s:&mut CloudShade,now:&Current)->Option<(Patch,Option<Vec<u8>>)> {
    let id=now.source.relief.id();let cover=now.source.sky.art.cloud_cover;
    let old=s.patch.filter(|p|p.key==now.key&&p.relief==id);
    let recenter=old.is_none_or(|p|p.anchor.distance(now.desired)>22.||p.up.dot(now.up)<0.9998);
    if let Some(p)=old{
        let elapsed=now.tick.checked_sub(p.tick)?;
        let drift=p.shift.distance(now.shift)>0.9||(p.cover-cover).abs()>0.035;
        if (!recenter&&!drift)||elapsed<REFRESH_TICKS {
            // Valid old fixed geographic patch while actual current observer
            // remains well inside the projected bounded shadow footprint.
            return (p.anchor.distance(now.desired)<=36.&&(p.cover-cover).abs()<0.12).then_some((p,None));
        }
    }
    let p=if recenter{Patch{key:now.key,anchor:now.desired,up:now.up,east:now.east,south:now.south,
        shift:now.shift,cover,relief:id,tick:now.tick}}
        else{let old=old?;Patch{shift:now.shift,cover,tick:now.tick,..old}};
    let assets=world.get_resource::<Assets<Image>>()?;let relief=Relief::new(assets.get(&now.source.relief)?)?;
    Some((p,Some(mask_bytes(&relief,p))))
}
fn hide(world:&mut World,s:&mut CloudShade){
    if let Some(proxy)=&s.proxy{if world.get::<OwnedCloudCaster>(proxy.entity).is_some(){
        if let Ok(mut e)=world.get_entity_mut(proxy.entity){e.insert((Visibility::Hidden,InheritedVisibility::HIDDEN));}
    }}
    if let Some(l)=s.lease.take(){let ours=owned_sun(world,&l);
        if world.get::<OwnedCloudSun>(l.sun).is_some(){if let Ok(mut e)=world.get_entity_mut(l.sun){
            if ours{if let Some(previous)=l.previous{e.insert(previous);}else{e.remove::<RenderLayers>();}}
            e.remove::<OwnedCloudSun>();
        }}
    }
}
/// Immediately hide our exact scene and relinquish its layer on owner reset.
/// Retain only the one inert reusable proxy; no scene or weather history.
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<CloudShade>(){
        world.resource_scope(|world,mut s:Mut<CloudShade>|{hide(world,&mut s);s.patch=None;});
    }
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut s:Mut<CloudShade>|{
        let Some(now)=current(world,s.lease.as_ref())else{hide(world,&mut s);return;};
        if s.lease.as_ref().is_some_and(|l|l.sun!=now.sun||!owned_sun(world,l)){hide(world,&mut s);return;}
        let Some((patch,bytes))=choose_patch(world,&mut s,&now)else{hide(world,&mut s);return;};
        if let Some(bytes)=bytes {
            if let Some(proxy)=&s.proxy{
                let Some(mut images)=world.get_resource_mut::<Assets<Image>>()else{hide(world,&mut s);return;};
                let Some(mut image)=images.get_mut(&proxy.mask)else{drop(images);hide(world,&mut s);return;};
                if image.texture_descriptor.format!=TextureFormat::Rgba8UnormSrgb||image.data.as_ref().is_none_or(|d|d.len()!=bytes.len()){
                    drop(image);drop(images);hide(world,&mut s);return;
                }
                image.data=Some(bytes);
            }else{
                let Some(mut images)=world.get_resource_mut::<Assets<Image>>()else{return;};let mask=images.add(texture(bytes));
                let mesh=world.resource_mut::<Assets<Mesh>>().add(Mesh::from(Rectangle::new(1.,1.)));
                let material=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{
                    base_color:Color::WHITE,base_color_texture:Some(mask.clone()),alpha_mode:AlphaMode::Mask(0.5),
                    cull_mode:None,double_sided:true,perceptual_roughness:1.,..default()});
                let entity=world.spawn((Name::new("E255 shadow-only painted cloud patch"),OwnedCloudCaster,SceneContactTag::Ignore,
                    Mesh3d(mesh.clone()),MeshMaterial3d(material.clone()),Transform::IDENTITY,GlobalTransform::IDENTITY,
                    Aabb::from_min_max(Vec3::new(-0.5,-0.5,-0.001),Vec3::new(0.5,0.5,0.001)),
                    RenderLayers::layer(CLOUD_LAYER),Visibility::Hidden,InheritedVisibility::HIDDEN,NotShadowReceiver)).id();
                world.insert_resource(Upload{image:Some(mask.id()),ack:Arc::new(AtomicBool::new(false))});
                s.proxy=Some(Proxy{entity,mesh,material,mask});
            }
        }
        s.patch=Some(patch);
        let Some(proxy)=s.proxy.as_ref()else{return;};
        let ready=world.get_resource::<Upload>().is_some_and(|r|r.image==Some(proxy.mask.id())&&r.ack.load(Ordering::Acquire));
        if !ready||world.get::<OwnedCloudCaster>(proxy.entity).is_none()||world.get::<SceneContactTag>(proxy.entity)!=Some(&SceneContactTag::Ignore)
            ||world.get::<RenderLayers>(proxy.entity)!=Some(&RenderLayers::layer(CLOUD_LAYER))
            ||world.get::<Mesh3d>(proxy.entity).is_none_or(|h|h.0!=proxy.mesh)
            ||world.get::<MeshMaterial3d<StandardMaterial>>(proxy.entity).is_none_or(|h|h.0!=proxy.material)
            ||world.get_resource::<Assets<StandardMaterial>>().and_then(|a|a.get(&proxy.material)).is_none_or(|m|
                m.alpha_mode!=AlphaMode::Mask(0.5)||m.base_color_texture.as_ref()!=Some(&proxy.mask)){
            hide(world,&mut s);return;
        }
        let position=now.frame.body_to_local(patch.anchor).as_vec3();let x=now.frame.vector_to_local(patch.east).as_vec3();
        let y=now.frame.vector_to_local(patch.south).as_vec3();let z=now.frame.vector_to_local(-patch.up).as_vec3();
        let rotation=Quat::from_mat3(&Mat3::from_cols(x,y,z)).normalize();
        if !position.is_finite()||!rotation.is_finite(){hide(world,&mut s);return;}
        let transform=Transform{translation:position,rotation,scale:Vec3::new((2.*HALF)as f32,(2.*HALF)as f32,1.)};
        let entity=proxy.entity;
        if s.lease.is_none(){let previous=world.get::<RenderLayers>(now.sun).cloned();
            world.entity_mut(now.sun).insert((OwnedCloudSun,shade_layers()));s.lease=Some(Lease{sun:now.sun,previous});}
        world.entity_mut(entity).insert((transform,GlobalTransform::from(transform),Visibility::Visible,InheritedVisibility::VISIBLE));
    });
}
