//! E252 local, analytic diffuse cabin bounce candidate. Reuse the actual
//! E264 roof witness and E248 lamp; no second lamp, scene, weather or clock.
use super::*;
use bevy::{asset::{AssetEventSystems,RenderAssetUsages},camera::{Hdr,primitives::Aabb,
    visibility::{RenderLayers,VisibilitySystems}},image::ImageSampler,
    light::{IrradianceVolume,LightProbe},render::{renderer::{RenderDevice,RenderAdapter},
    render_resource::{Extent3d,TextureDimension,TextureFormat,TextureFormatFeatureFlags,
        TextureUsages,WgpuFeatures}},transform::TransformSystems};
use global_decor_render::{DecorBaseSlot,DecorBodyPose,DecorCurrentLod,DecorIdentity,DecorScene};
use global_decor_stream::DecorId;
use global_village_presentation::{VillageRestoreStatus,VillageWarmLight};
use preview_world_placements::PlacementId;
use preview_world_support::WeatherSupportSite;

// One 8^3 six-sided linear RGB ambient-cube atlas, 12 KiB, generated only
// for a newly confirmed actual room/source. No bake, ray tracing or compute.
const N:usize=8;
const ATLAS_BYTES:usize=N*N*N*6*4;
const MAX_CHILDREN:usize=64;
const MAX_VILLAGE_BUILDINGS:usize=32;
#[derive(Component)]
struct OwnedCabinFill;
#[derive(Clone,Copy,Debug,PartialEq)]
struct Key {
    generation:u64,world:replica::WorldIdentity,role:SessionRole,guest:Option<u64>,
    id:PlacementId,root:Entity,scene:Entity,lamp:Entity,bounds:[f64;6],
    lamp_position:Vec3,lamp_rgb:[f32;3],lamp_intensity:f32,lamp_range:f32,
}
#[derive(Clone,Copy)]
struct Current { key:Key, transform:Transform }
struct Active {key:Key,entity:Entity,image:Handle<Image>,gain:f32}
#[derive(Resource,Default)]
struct CabinFill {device_ticks:Option<(u32,u32)>,supported:bool,active:Option<Active>}

/// Native High experiment is explicit and independent of SSAO/water. Low,
/// Balanced, default and historical no-fieldbook runs have no probe/texture.
/// The original roof witnesses remain owned by the existing weather adapter.
pub(super) fn install(app:&mut App) {
    if !app.world().contains_resource::<native_book::NativeBookController>()
        ||!std::env::var_os("FOREST_CABIN_FILL_CANDIDATE").is_some_and(|v|v=="1"){return;}
    app.init_resource::<CabinFill>().add_systems(PostUpdate,synchronize
        .after(weather_shelter::tick).after(native_book::NativeBookVisibilityReady)
        .after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
        .before(VisibilitySystems::CheckVisibility).before(AssetEventSystems));
}
fn recheck_device(world:&World,state:&mut CabinFill)->bool {
    let (Some(device),Some(adapter))=(world.get_resource_ref::<RenderDevice>(),
        world.get_resource_ref::<RenderAdapter>())else{
        let changed=state.device_ticks.take().is_some();state.supported=false;return changed;
    };
    let ticks=(device.last_changed().get(),adapter.last_changed().get());
    if state.device_ticks==Some(ticks){return false;}
    state.device_ticks=Some(ticks);
    let features=device.features();let format=TextureFormat::Rgba8Unorm;
    let format_features=if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES){
        adapter.get_texture_format_features(format)
    }else{format.guaranteed_format_features(features)};
    state.supported=!cfg!(target_arch="wasm32")&&device.limits().max_texture_dimension_3d>=(3*N)as u32
        &&format_features.allowed_usages.contains(TextureUsages::TEXTURE_BINDING|TextureUsages::COPY_DST|TextureUsages::COPY_SRC)
        &&format_features.flags.contains(TextureFormatFeatureFlags::FILTERABLE);
    true
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e)!=Some(&Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn camera_current(world:&mut World)->bool{
    let mut q=world.query_filtered::<(&Camera,Option<&RenderLayers>,Has<GlobalCamera>,Has<Hdr>),With<Camera3d>>();
    let mut views=q.iter(world).filter(|(c,..)|c.is_active);
    let Some((camera,layers,is_global,hdr))=views.next()else{return false;};
    is_global&&hdr&&camera.physical_viewport_size().is_some_and(|size|size.min_element()>0)
        &&layers.is_none_or(|l|l.intersects(&RenderLayers::layer(0)))&&views.next().is_none()
}
fn current(world:&mut World)->Option<Current>{
    if world.get_resource::<NativeVisualRig>()?.options.quality!=CozyQuality::High||!camera_current(world){return None;}
    let owner=world.get_resource::<NativeVisualSession>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let role=play.bridge.role();let guest=play.bridge.guest_session();
    if !owner.active||owner.generation==0||!owner.weather_assets||play.shop||play.fatal_visual
        ||play.bridge.fault().is_some()||play.bridge.surface().is_none()||!play.history_ready||!play.snow_ready
        ||!stream.observers_ready()||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(pilot.frame)
        ||play.object_stamp.is_none()||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||guest!=play.object_guest_session||(role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(pilot.frame)))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    // Cheap outdoor early-out from the existing optical read. Its previous
    // roof coverage is NEVER sufficient to publish: the live PostUpdate
    // roof/scene/pose proof below must independently agree again.
    if !owner.weather_frame.as_ref()?.hud.confirmed_cover.is_some_and(|c|c>0.){return None;}
    let world_id=play.bridge.extended_world_identity().or_else(||play.bridge.network_world())?;
    let pose=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    let eye=DVec3::from_array(pose.camera_origin);
    let site=view.support.weather_support_site(eye);
    let WeatherSupportSite::InteriorCandidate{id,frame:building_frame,..}=site else{return None;};
    // Same root/scene/real triangle proof as E264, not merely a geometric box.
    let coverage=world.get_resource::<weather_shelter::RoofWitnessState>()?
        .coverage(owner.generation,site,eye,Some(decor))?;
    if coverage<=0.||!decor.local_ready_current(world,pilot.dir,pilot.frame,10.){return None;}
    let villages=view.support.village(id.village)?;
    if villages.len()>MAX_VILLAGE_BUILDINGS{return None;}
    let building=villages.iter().find(|b|b.id==id&&b.frame==building_frame)?;
    let bounds=building.cabin_interior_fill_bounds()?;
    let(min,max)=extent(bounds)?;
    let decor_id=DecorId::Building(id);let presence=decor.decor().presence(decor_id)?;
    let scene=presence.active_main?;let lod=presence.visible?;
    let stamp=world.get::<DecorScene>(scene)?;
    let slot=world.get::<ChildOf>(scene)?.parent();
    if stamp.id!=decor_id||stamp.lod!=lod||stamp.frost
        ||world.get::<DecorIdentity>(presence.root)?.0!=decor_id
        ||world.get::<DecorCurrentLod>(presence.root)?.0!=lod
        ||world.get::<DecorBaseSlot>(slot)?.0!=decor_id||world.get::<ChildOf>(slot)?.parent()!=presence.root
        ||![presence.root,slot,scene].into_iter().all(|e|visible(world,e)){return None;}
    // This is the actual already-awakened original village, including the
    // exact current authenticated Guest story read where available.
    let status=world.get::<VillageRestoreStatus>(presence.root)?;
    let expected=match role{SessionRole::Guest=>play.bridge.guest_story_view()?.village(id.village.0)?,
        _=>play.bridge.story()?.village(id.village.0)?};
    if status.building!=id||status.presentation!=expected||!expected.warm_lights{return None;}
    // E248 already owns the one source lamp (and refuses future original
    // authored lights). No lamp invention if that exact source is absent.
    let children=world.get::<Children>(presence.root)?;
    if children.len()>MAX_CHILDREN{return None;}
    let mut lamps=children.iter().filter(|&e|world.get::<VillageWarmLight>(e).is_some_and(|tag|tag.0==id));
    let lamp=lamps.next()?;
    if lamps.next().is_some()||!visible(world,lamp)||world.get::<ChildOf>(lamp)?.parent()!=presence.root{return None;}
    let light=world.get::<PointLight>(lamp)?;
    let position=world.get::<Transform>(lamp)?.translation;
    let rgb=light.color.to_linear();let lamp_rgb=[rgb.red,rgb.green,rgb.blue];
    if !position.is_finite()||position.cmplt(min).any()||position.cmpgt(max).any()
        ||lamp_rgb.iter().any(|v|!v.is_finite()||*v<0.)||!light.intensity.is_finite()||light.intensity<=0.
        ||!light.range.is_finite()||light.range<=0.{return None;}
    // Body-space room contract and the actual propagated stable root agree.
    // Separate rootless probe uses rebased transform, NOT an extra child
    // scene or an unpropagated late transform from prior frame.
    let actual_pose=*world.get::<DecorBodyPose>(presence.root)?;
    if actual_pose.origin!=building_frame.origin||actual_pose.x!=building_frame.right
        ||actual_pose.y!=building_frame.up||actual_pose.z!=building_frame.back||actual_pose.scale!=Vec3::ONE{return None;}
    let root_transform=world.get::<GlobalTransform>(presence.root)?.compute_transform();
    let root_expected=actual_pose.transform(pilot.frame);
    if !root_transform.translation.is_finite()||!root_transform.rotation.is_finite()||!root_transform.scale.is_finite()
        ||root_transform.translation.distance(root_expected.translation)>0.002
        ||root_transform.rotation.dot(root_expected.rotation).abs()<0.99999
        ||root_transform.scale.distance(Vec3::ONE)>0.0001{return None;}
    let center=(min+max)*0.5;
    let transform=Transform::from_translation(root_transform.translation+root_transform.rotation*center)
        .with_rotation(root_transform.rotation).with_scale(max-min);
    Some(Current{key:Key{generation:owner.generation,world:world_id,role,guest,id,
        root:presence.root,scene,lamp,bounds,lamp_position:position,lamp_rgb,
        lamp_intensity:light.intensity,lamp_range:light.range},transform})
}
fn extent(bounds:[f64;6])->Option<(Vec3,Vec3)>{
    let min=Vec3::new(bounds[0]as f32,bounds[2]as f32,bounds[4]as f32);
    let max=Vec3::new(bounds[1]as f32,bounds[3]as f32,bounds[5]as f32);
    let size=max-min;
    (min.is_finite()&&max.is_finite()&&size.min_element()>=0.8&&size.max_element()<=12.).then_some((min,max))
}
fn atlas(min:Vec3,max:Vec3,lamp:Vec3,rgb:[f32;3],range:f32)->Vec<u8>{
    let mut bytes=vec![0;ATLAS_BYTES];
    for z in 0..N{for y in 0..N{for x in 0..N{
        let unit=Vec3::new(x as f32,y as f32,z as f32)/(N-1)as f32;
        let point=min+(max-min)*unit;
        let rim=unit.min(Vec3::ONE-unit).min_element();
        let fade=(rim*(N-1)as f32).clamp(0.,1.);
        let normalized=point.distance(lamp)/range.max(0.05);
        let level=fade*(0.25+0.75/(1.+normalized*normalized*3.));
        let pixel=rgb.map(|c|(c.clamp(0.,1.)*level*255.).round()as u8);
        // Bevy 0.20.1 uses x,y+sign*N,z+axis*N. Equal ambient cube faces
        // intentionally make this isotropic diffuse approximation invariant
        // under floating-origin reorientation (shader normal is world-space).
        for axis in 0..3{for sign in 0..2{
            let index=((z+axis*N)*(2*N)*N+(y+sign*N)*N+x)*4;
            bytes[index..index+4].copy_from_slice(&[pixel[0],pixel[1],pixel[2],255]);
        }}
    }}}
    bytes
}
fn image(key:Key)->Option<Image>{
    let(min,max)=extent(key.bounds)?;
    let mut image=Image::new(Extent3d{width:N as u32,height:(2*N)as u32,depth_or_array_layers:(3*N)as u32},
        TextureDimension::D3,atlas(min,max,key.lamp_position,key.lamp_rgb,key.lamp_range),
        TextureFormat::Rgba8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD);
    image.sampler=ImageSampler::linear();Some(image)
}
fn clear(world:&mut World,state:&mut CabinFill){
    if let Some(old)=state.active.take(){
        if world.get::<OwnedCabinFill>(old.entity).is_some(){let _=world.despawn(old.entity);}
        if let Some(mut images)=world.get_resource_mut::<Assets<Image>>(){let _=images.remove(old.image.id());}
    }
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<CabinFill>|{
        if recheck_device(world,&mut state){clear(world,&mut state);}
        let Some(now)=state.supported.then(||current(world)).flatten()else{clear(world,&mut state);return;};
        let valid=state.active.as_ref().is_some_and(|old|old.key==now.key&&world.get::<OwnedCabinFill>(old.entity).is_some()
            &&world.get::<IrradianceVolume>(old.entity).is_some_and(|probe|probe.voxels==old.image)
            &&world.get_resource::<Assets<Image>>().is_some_and(|images|images.get(&old.image).is_some()));
        if !valid {
            clear(world,&mut state);
            let Some(image)=image(now.key)else{return;};
            let Some(mut images)=world.get_resource_mut::<Assets<Image>>()else{return;};
            let handle=images.add(image);
            let entity=world.spawn((Name::new("E252 confirmed cabin diffuse fill"),OwnedCabinFill,
                LightProbe{falloff:Vec3::ZERO},IrradianceVolume{voxels:handle.clone(),intensity:0.,affects_lightmapped_meshes:false},
                now.transform,GlobalTransform::from(now.transform),Visibility::Visible,InheritedVisibility::VISIBLE,
                RenderLayers::layer(0),Aabb::from_min_max(Vec3::splat(-0.5),Vec3::splat(0.5)))).id();
            state.active=Some(Active{key:now.key,entity,image:handle,gain:0.});
        }
        let Some(old)=state.active.as_mut()else{return;};
        let dt=world.resource::<Time>().delta_secs();
        if !dt.is_finite()||dt<0.{clear(world,&mut state);return;}
        old.gain=(old.gain+dt.min(0.10)*4.).min(1.);
        // Existing lamp provides actual colour and scale; bounded, deliberately
        // subtle surrogate for bounced diffuse illumination, NOT a GI bake.
        let strength=(now.key.lamp_intensity*0.16).clamp(0.,100.)*old.gain;
        if let Some(mut p)=world.get_mut::<IrradianceVolume>(old.entity){if p.intensity!=strength{p.intensity=strength;}}
        if let Some(mut t)=world.get_mut::<Transform>(old.entity){if *t!=now.transform{*t=now.transform;}}
        let actual=GlobalTransform::from(now.transform);
        if let Some(mut t)=world.get_mut::<GlobalTransform>(old.entity){if *t!=actual{*t=actual;}}
    });
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn ambient_cube_mount_isotropic_and_zero_at_room_edges(){
        let rgb=[1.,0.46,0.12];
        let data=atlas(Vec3::ZERO,Vec3::new(4.,2.,4.),Vec3::new(2.,1.,2.),rgb,3.2);
        assert_eq!(data.len(),ATLAS_BYTES);
        let pixel=|x:usize,y:usize,z:usize,axis:usize,sign:usize|{
            let i=((z+axis*N)*(2*N)*N+(y+sign*N)*N+x)*4;
            [data[i],data[i+1],data[i+2],data[i+3]]
        };
        let center=pixel(3,3,3,0,0);
        assert!(center[0]>center[1]&&center[1]>center[2]&&center[2]>0);
        for axis in 0..3{for sign in 0..2{
            assert_eq!(pixel(3,3,3,axis,sign),center);
            for i in 0..N{for j in 0..N{
                assert_eq!(pixel(0,i,j,axis,sign),[0,0,0,255]);
                assert_eq!(pixel(N-1,i,j,axis,sign),[0,0,0,255]);
                assert_eq!(pixel(i,0,j,axis,sign),[0,0,0,255]);
                assert_eq!(pixel(i,N-1,j,axis,sign),[0,0,0,255]);
                assert_eq!(pixel(i,j,0,axis,sign),[0,0,0,255]);
                assert_eq!(pixel(i,j,N-1,axis,sign),[0,0,0,255]);
            }}
        }}
        assert!(extent([0.,1.,0.,0.7,0.,1.]).is_none());
    }
}
