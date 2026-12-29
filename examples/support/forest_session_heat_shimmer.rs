//! E253 true small local source refraction, using only the already installed
//! E254 opaque HDR copy. No new camera, target, raypath, emitter or heat owner.
use super::*;
use bevy::{asset::AssetEventSystems,camera::visibility::{RenderLayers,VisibilitySystems},
    mesh::MeshVertexBufferLayoutRef,pbr::{Material,MaterialPlugin,MaterialPipeline,MaterialPipelineKey},
    render::render_resource::{AsBindGroup,ColorWrites,CompareFunction,Face,RenderPipelineDescriptor,SpecializedMeshPipelineError},
    shader::ShaderRef};
use global_heat_lighting::GlobalHeatLighting;
use global_streaming_render::{WaterReflectionReady,current_reflection_camera};
use heat_volume::OpenSourceRegion;

#[derive(Asset,TypePath,AsBindGroup,Clone,Debug)]
struct Refract {
    // Existing source warmth, bounded cyclic phase, projected edge fade.
    #[uniform(0)] optics:Vec4,
}
impl Material for Refract {
    fn fragment_shader()->ShaderRef {"forest_preview/global_heat_shimmer.wesl".into()}
    fn alpha_mode(&self)->AlphaMode{AlphaMode::Blend}
    fn reads_view_transmission_texture(&self)->bool{true}
    fn enable_prepass()->bool{false}
    fn enable_shadows()->bool{false}
    fn enable_oit()->bool{false}
    fn specialize(_:&MaterialPipeline,desc:&mut RenderPipelineDescriptor,_:&MeshVertexBufferLayoutRef,
        _:MaterialPipelineKey<Self>)->Result<(),SpecializedMeshPipelineError>{
        desc.primitive.cull_mode=Some(Face::Back);
        if let Some(depth)=desc.depth_stencil.as_mut(){
            // Native reverse-Z opaque depth; never mask subsequent particles.
            depth.depth_compare=Some(CompareFunction::GreaterEqual);depth.depth_write_enabled=Some(false);
        }else if let Some(fragment)=desc.fragment.as_mut(){
            for target in fragment.targets.iter_mut().flatten(){target.write_mask=ColorWrites::empty();}
        }
        Ok(())
    }
}
#[derive(Component)]
struct OwnedSourceShimmer;
#[derive(Clone,Copy)]
struct Source {generation:u64,owner:HeatOwner,frame:LocalFrame,mounted:MountedToolRead,open:OpenSourceRegion}
struct Card {entity:Entity,mesh:Handle<Mesh>,material:Handle<Refract>}
#[derive(Resource,Default)]
struct Shimmer {pending:Option<Source>,card:Option<Card>}
struct Current {transform:Transform,optics:Vec4}

/// The expensive part (depth + opaque HDR copy) already belongs to E254.
/// Do not register this optional material if the actual player did not request
/// both candidates. Never silently enable a depth/transmission component.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_HEAT_SHIMMER_CANDIDATE"){
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_HEAT_SHIMMER_CANDIDATE must be 0 or 1".into()),
    }
    if std::env::var_os("FOREST_WATER_REFLECTION_CANDIDATE").as_deref()!=Some(std::ffi::OsStr::new("1"))
        ||!app.world().contains_resource::<native_book::NativeBookController>(){
        return Err("E253 heat shimmer requires the actual existing E254 HDR transmission candidate in native fieldbook".into());
    }
    app.init_resource::<Shimmer>().add_plugins(MaterialPlugin::<Refract>::default())
        .add_systems(PostUpdate,synchronize.after(HeatLightingPresent).after(WaterReflectionReady)
            .before(AssetEventSystems).before(VisibilitySystems::CheckVisibility));
    Ok(())
}
pub(super) fn clear_pending(world:&mut World){if let Some(mut s)=world.get_resource_mut::<Shimmer>(){s.pending=None;}}
pub(super) fn record(world:&mut World,generation:u64,owner:HeatOwner,frame:LocalFrame,mounted:MountedToolRead,
    open:Option<OpenSourceRegion>){
    let (Some(mut s),Some(open))=(world.get_resource_mut::<Shimmer>(),open)else{return;};
    // Protect the already approved primary flame/particle appearance. Only
    // actual hotter direct sources use this small neutral hot-air accent.
    let hot=matches!(mounted.id,Some("sturmfeuerzeug"|"bunsenbrenner"|"unkrautbrenner"|"doppel_unkrautbrenner"|"flammenwerfer"|"grosser_flammenwerfer"|"lava_gun"));
    if generation!=0&&hot&&mounted.frame==Some(frame)&&mounted.opacity.is_finite()&&mounted.opacity>0.015
        &&mounted.outlet_local.is_some_and(|p|p.distance_squared(open.center())<1e-8){
        s.pending=Some(Source{generation,owner,frame,mounted,open});
    }
}
fn current(world:&mut World,s:Source)->Option<Current>{
    let camera_entity=current_reflection_camera(world)?;
    if std::env::var_os("FOREST_TOOL_REDUCED").as_deref()==Some(std::ffi::OsStr::new("1")){return None;}
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok()?.focused};
    if !focused{return None;}
    let profile=world.get_resource::<NativeVisualRig>()?;
    let pilot=world.get_resource::<Pilot>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let session=world.get_resource::<NativeVisualSession>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let id=s.mounted.id?;let outlet=s.mounted.outlet_local?;
    let live=world.get_resource::<MountedToolRead>()?;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if profile.options.quality!=CozyQuality::High||!session.active||session.generation!=s.generation
        ||session.mount_generation!=s.owner.mount||session.mounted_id!=Some(id)||pilot.frame!=s.frame
        ||!matches!(play.bridge.role(),SessionRole::Solo|SessionRole::Host)
        ||play.shop||play.fatal_visual||play.bridge.fault().is_some()||!play.history_ready||!play.snow_ready
        ||play.object_scene_frame!=Some(s.frame)||play.object_stamp!=Some(marks)||play.object_guest_session.is_some()
        ||view.center!=Some(pilot.dir)||!stream.observers_ready()||stream.frame()!=s.frame
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||live.id!=Some(id)||live.frame!=Some(s.frame)||live.opacity.to_bits()!=s.mounted.opacity.to_bits()
        ||live.outlet_local!=Some(outlet)||global_tool_presentation::actual_mounted_root(world,id).is_none()
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    let tool=play.bridge.economy()?.selected();
    if tool.id!=id||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Direct){return None;}
    let heat=world.get_resource::<GlobalHeatLighting>()?.exposed_source(s.owner,s.generation,s.frame)?;
    let body=s.frame.local_to_body(outlet.as_dvec3());
    if heat.id!=id||heat.outlet_body.distance(body)>0.001{return None;}
    let camera=world.get::<Camera>(camera_entity)?;let global=world.get::<GlobalTransform>(camera_entity)?;
    let transform=global.compute_transform();
    if world.get::<GlobalCamera>(camera_entity).is_none()||world.get::<ChildOf>(camera_entity).is_some()
        ||!transform.translation.is_finite()||!transform.rotation.is_finite()
        ||(transform.scale-Vec3::ONE).abs().max_element()>1e-4{return None;}
    let local=world.get::<Transform>(camera_entity)?;
    if local.translation.distance_squared(transform.translation)>1e-8
        ||local.rotation.dot(transform.rotation).abs()<0.999999{return None;}
    let up=s.frame.vector_to_local(body.try_normalize()?).as_vec3().try_normalize()?;
    let t=s.open.radius().clamp(0.55,1.45);
    // Physical card metres, not a screen-filling overlay. Every corner is
    // strictly within the already proved sphere AND its non-exempt air side.
    let width=(t*0.20).clamp(0.11,0.24);let height=(t*0.30).clamp(0.16,0.36);
    let center=outlet+up*(height*0.60);
    let eye_distance=center.distance(transform.translation);
    if !(0.35..=4.).contains(&eye_distance){return None;}
    let rotation=transform.rotation;
    let viewport=camera.logical_viewport_rect()?;
    let size=viewport.size();let mut lo=Vec2::splat(f32::INFINITY);let mut hi=Vec2::splat(f32::NEG_INFINITY);
    for x in [-0.5,0.5]{for y in [-0.5,0.5]{
        let point=center+rotation*Vec3::new(x*width,y*height,0.);
        if !s.open.contains(point){return None;}
        let pixel=camera.world_to_viewport(global,point).ok()?;
        if !pixel.is_finite(){return None;}
        lo=lo.min(pixel);hi=hi.max(pixel);
    }}
    let span=hi-lo;
    if !(size.min_element()>0.&&span.min_element()>0.)||span.x*span.y>size.x*size.y*0.10{return None;}
    if hi.x<=viewport.min.x||hi.y<=viewport.min.y||lo.x>=viewport.max.x||lo.y>=viewport.max.y{return None;}
    let edge=((eye_distance-0.35)/0.3).clamp(0.,1.);
    let strength=(heat.strength*s.mounted.opacity*edge).clamp(0.,1.);
    if strength<0.015{return None;}
    Some(Current{transform:Transform{translation:center,rotation,scale:Vec3::new(width,height,1.)},
        optics:Vec4::new(strength,heat.phase,0.,0.)})
}
fn hide(world:&mut World,s:&Shimmer){
    if let Some(c)=&s.card {if world.get::<OwnedSourceShimmer>(c.entity).is_some(){
        if let Ok(mut e)=world.get_entity_mut(c.entity){e.insert((Visibility::Hidden,InheritedVisibility::HIDDEN));}
    }}
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<Shimmer>|{
        let current=state.pending.take().and_then(|s|current(world,s));
        let Some(now)=current else{hide(world,&state);return;};
        if state.card.is_none(){
            let Some(mut meshes)=world.get_resource_mut::<Assets<Mesh>>()else{return;};
            let mesh=meshes.add(Mesh::from(Rectangle::new(1.,1.)));
            let Some(mut materials)=world.get_resource_mut::<Assets<Refract>>()else{return;};
            let material=materials.add(Refract{optics:now.optics});
            let entity=world.spawn((Name::new("E253 single exposed heat shimmer"),OwnedSourceShimmer,Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),now.transform,GlobalTransform::from(now.transform),RenderLayers::layer(0),
                Visibility::Hidden,InheritedVisibility::HIDDEN)).id();
            state.card=Some(Card{entity,mesh,material});
        }
        let Some(card)=state.card.as_ref()else{return;};
        if world.get::<OwnedSourceShimmer>(card.entity).is_none()||world.get::<Mesh3d>(card.entity).is_none_or(|m|m.0!=card.mesh)
            ||world.get::<MeshMaterial3d<Refract>>(card.entity).is_none_or(|m|m.0!=card.material){hide(world,&state);return;}
        let Some(mut materials)=world.get_resource_mut::<Assets<Refract>>()else{hide(world,&state);return;};
        if let Some(mut material)=materials.get_mut(&card.material){material.optics=now.optics;}
        else{drop(materials);hide(world,&state);return;}
        drop(materials);
        world.entity_mut(card.entity).insert((now.transform,GlobalTransform::from(now.transform),Visibility::Visible,InheritedVisibility::VISIBLE));
    });
}
