//! E251: shared, actual body-space PBR pigment for canonical opaque ground
//! snow. No replacement mesh, per-chunk material, mask, second owner or clock.
use super::*;
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    render::render_resource::{AsBindGroup, TextureDimension, TextureFormat},
    shader::ShaderRef,
    transform::TransformSystems,
};
use std::{collections::BTreeSet, path::Path};

const PATHS: [&str;3] = ["forest/claude/texturen/schnee_basecolor.png",
    "forest/claude/texturen/schnee_normal.png", "forest/claude/texturen/schnee_orm.png"];
const SHADER: &str = "forest_preview/global_snow.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct SnowPigment {
    #[texture(100)]
    #[sampler(101)]
    color:Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    normal:Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    orm:Handle<Image>,
    #[uniform(106)]
    body_from_world:Mat3,
    // xyz = actual stream frame origin; w = quality/detail strength.
    #[uniform(107)]
    origin_and_detail:Vec4,
}
impl MaterialExtension for SnowPigment {
    fn fragment_shader()->ShaderRef { SHADER.into() }
}
type GroundSnow=ExtendedMaterial<StandardMaterial,SnowPigment>;
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct TerrainSnowPaintReady;

#[derive(Resource)]
struct GroundSnowState {
    maps:[Handle<Image>;3],
    material:Option<Handle<GroundSnow>>,
    source:Option<AssetId<StandardMaterial>>,
    chart:Option<(LocalFrame,CozyQuality)>,
}
#[derive(Component, Clone)]
struct PaintedGroundSnow {
    original:Handle<StandardMaterial>,
    mesh:AssetId<Mesh>,
    parent:Entity,
    request:ChunkMeshRequest,
    origin_body:DVec3,
}

/// Called only by the explicit existing native fieldbook visuals installer.
/// Missing package closure leaves the original material, not a half-loaded PBR.
pub(super) fn install(app:&mut App,root:&Path) {
    if !(root.join(SHADER).is_file() && PATHS.iter().all(|p|root.join(p).is_file())) {
        warn!("E251 ground snow PBR unavailable: missing original snow maps or shader");
        return;
    }
    app.add_plugins(MaterialPlugin::<GroundSnow>::default())
        .add_systems(Startup,setup)
        .add_systems(PostUpdate,synchronize.in_set(TerrainSnowPaintReady).after(TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}
fn setup(mut commands:Commands, assets:Res<AssetServer>) {
    // Identical actual original path/settings as the E281 cap PBR material.
    // Existing CozyTextureMipsPlugin prepares the color-correct mip chains.
    let load=|path:&'static str,is_srgb:bool| assets.load_builder().with_settings(move |settings:&mut ImageLoaderSettings| {
        settings.is_srgb=is_srgb;
        settings.sampler=ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u:ImageAddressMode::Repeat,address_mode_v:ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
    }).load(path);
    commands.insert_resource(GroundSnowState {maps:[load(PATHS[0],true),load(PATHS[1],false),load(PATHS[2],false)],
        material:None,source:None,chart:None});
}
fn maps_ready(world:&World,maps:&[Handle<Image>;3])->bool {
    let Some(server)=world.get_resource::<AssetServer>()else{return false;};
    let Some(images)=world.get_resource::<Assets<Image>>()else{return false;};
    maps.iter().enumerate().all(|(i,h)| {
        if !server.is_loaded_with_dependencies(h.id())||!server.get_path(h.id()).is_some_and(|p|p.path()==Path::new(PATHS[i])) {
            return false;
        }
        let Some(image)=images.get(h)else{return false;};
        let d=&image.texture_descriptor;
        let expected=if i==0{TextureFormat::Rgba8UnormSrgb}else{TextureFormat::Rgba8Unorm};
        let expected_mips=match d.size.width {512=>10,1024=>11,_=>return false};
        d.dimension==TextureDimension::D2&&d.format==expected&&d.size.height==d.size.width
            &&d.size.depth_or_array_layers==1&&d.mip_level_count==expected_mips
            &&matches!(&image.sampler,ImageSampler::Descriptor(s)
                if s.address_mode_u==ImageAddressMode::Repeat&&s.address_mode_v==ImageAddressMode::Repeat)
    })
}
fn chart(frame:LocalFrame,quality:CozyQuality)->Option<(Mat3,Vec4)> {
    let body_from_world=Mat3::from_cols(frame.vector_to_local(DVec3::X).as_vec3(),
        frame.vector_to_local(DVec3::Y).as_vec3(),frame.vector_to_local(DVec3::Z).as_vec3()).transpose();
    let origin=frame.origin_body().as_vec3();
    // Low still retains the actual approved snow texture and ORM. Its
    // shorter optical fade and no normal-map/High facet sampling are WESL
    // detail only, not a different FrostSurface or pruned geometry.
    let detail=match quality{CozyQuality::Low=>0.45,CozyQuality::Balanced=>0.62,CozyQuality::High=>1.0};
    if !body_from_world.is_finite()||!origin.is_finite(){return None;}
    Some((body_from_world,origin.extend(detail)))
}
fn same_pose(a:&Transform,b:&Transform)->bool {
    a.translation.is_finite()&&a.rotation.is_finite()&&a.scale.is_finite()
        &&a.translation.distance_squared(b.translation)<=1e-6
        &&(a.scale-b.scale).abs().max_element()<=1e-5
        &&a.rotation.dot(b.rotation).abs()>=1.0-1e-6
}
fn canonical(world:&World,stream:&GlobalStreamRender,source:&Handle<StandardMaterial>,id:ChunkId,r:&SnowResident,
    staged:bool,material:&Handle<GroundSnow>)->Option<(Entity,PaintedGroundSnow,bool)> {
    let (e,mesh)=r.part.as_ref()?;
    let entity=*e;
    let parent=r.parent;
    let part=world.get::<GlobalStreamChunkPart>(parent)?;
    // Paired publication keeps the actual next Earth+shell hidden one prior
    // tick. Prepare its optional material before visibility, not after a
    // different owner publishes a geometry change. Same real canonical mesh.
    let (request,earth,parent_visibility)=if staged{
        if !stream.snow_pairing_enabled(){return None;}
        (stream.staged_request(id),stream.staged_entities(id)?.0,Visibility::Hidden)
    }else{
        (stream.active_request(id),stream.active_entities(id)?.0,Visibility::Visible)
    };
    if part.staged!=staged||part.layer!=StreamSurfaceLayer::Earth||part.request!=r.request
        ||request!=Some(r.request)||earth!=parent
        ||world.get::<Visibility>(parent)!=Some(&parent_visibility)
        ||world.get::<Visibility>(entity)!=Some(&Visibility::Inherited)
        ||world.get::<InheritedVisibility>(parent)?.get()==staged
        ||world.get::<InheritedVisibility>(entity)?.get()==staged
        ||part.request.spec.id!=id||world.get::<ChildOf>(parent).is_some()
        ||world.get::<ChildOf>(entity)?.parent()!=parent||world.get::<Transform>(entity)?!=&Transform::IDENTITY
        ||world.get::<Mesh3d>(entity)?.id()!=mesh.id()
        ||world.get_resource::<Assets<Mesh>>()?.get(mesh).is_none() {
        return None;
    }
    let existing=world.get::<PaintedGroundSnow>(entity);
    let origin_body=if let Some(tag)=existing {
        if tag.original.id()!=source.id()||tag.mesh!=mesh.id()||tag.parent!=parent||tag.request!=r.request
            ||world.get::<MeshMaterial3d<GroundSnow>>(entity)?.0.id()!=material.id()
            ||world.get::<MeshMaterial3d<StandardMaterial>>(entity).is_some(){return None;}
        // Static exact terrain origin once per actual resident mesh, not a
        // procedural terrain sample for every chunk on every camera frame.
        tag.origin_body
    }else{
        if world.get::<MeshMaterial3d<StandardMaterial>>(entity)?.0.id()!=source.id()
            ||world.get::<MeshMaterial3d<GroundSnow>>(entity).is_some(){return None;}
        // In particular, legacy fleet::mask has a different material handle.
        stream.terrain().ground_position(stream.state().grid().center(id)?)?
    };
    let frame=stream.frame();
    let translation=frame.body_to_local(origin_body).as_vec3();
    let rotation=Quat::from_mat3(&Mat3::from_cols(frame.vector_to_local(DVec3::X).as_vec3(),
        frame.vector_to_local(DVec3::Y).as_vec3(),frame.vector_to_local(DVec3::Z).as_vec3())).normalize();
    if !translation.is_finite()||!rotation.is_finite(){return None;}
    let expected=Transform::from_translation(translation).with_rotation(rotation);
    if !same_pose(world.get::<Transform>(parent)?,&expected)
        ||!same_pose(&world.get::<GlobalTransform>(parent)?.compute_transform(),&expected)
        ||!same_pose(&world.get::<GlobalTransform>(entity)?.compute_transform(),&expected){return None;}
    Some((entity,PaintedGroundSnow{original:source.clone(),mesh:mesh.id(),parent,request:r.request,origin_body},existing.is_some()))
}

// Only undo material substitutions made by this one adapter. Preserve foreign
// handles/components; if the same original mesh is gone, never install its old
// material on a different mesh. Scene unload owns despawning and mesh assets.
/// Exact already painted original source. Shared material retains its real
/// chart/quality and actual original handles; no substitute snow shader.
fn terrain_source_painted(world:&World,s:&global_streaming_render::TerrainFadeSource,source:&Handle<StandardMaterial>,material:&Handle<GroundSnow>)->bool{
    let Some(tag)=world.get::<PaintedGroundSnow>(s.shell)else{return false;};
    tag.original.id()==source.id()&&tag.mesh==s.shell_mesh.id()&&tag.parent==s.earth&&tag.request==s.request
        &&tag.origin_body.is_finite()
        &&world.get::<Mesh3d>(s.shell).is_some_and(|m|m.0==s.shell_mesh)
        &&world.get::<Mesh3d>(s.earth).is_some_and(|m|m.0==s.earth_mesh)
        &&world.get::<ChildOf>(s.shell).is_some_and(|p|p.parent()==s.earth)
        &&world.get::<Transform>(s.shell)==Some(&Transform::IDENTITY)
        &&world.get::<MeshMaterial3d<GroundSnow>>(s.shell).is_some_and(|m|m.0==*material)
        &&world.get::<MeshMaterial3d<StandardMaterial>>(s.shell).is_none()
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|m|m.get(&s.shell_mesh).is_some())
        &&world.get_resource::<Assets<GroundSnow>>().is_some_and(|m|m.get(material).is_some_and(|m|
            m.base.alpha_mode==AlphaMode::Opaque&&m.base.specular_transmission==0.))
}
pub(super) fn terrain_paint_current(world:&World,s:&global_streaming_render::TerrainFadeSource)->bool{
    let Some(state)=world.get_resource::<GroundSnowState>()else{return false;};
    let Some(material)=state.material.as_ref()else{return false;};
    let Some(source)=world.get_resource::<GlobeSnow>().map(|s|&s.material)else{return false;};
    let Some(frame)=world.get_resource::<GlobalStreamRender>().map(|s|s.frame())else{return false;};
    let Some(quality)=world.get_resource::<NativeVisualRig>().map(|r|r.options.quality)else{return false;};
    // This is the existing paired terrain DITHER read, not the general
    // snow-pigment admission. Low still uses the cheaper atomic LOD path.
    state.source==Some(source.id())&&state.chart==Some((frame,quality))&&quality!=CozyQuality::Low
        &&maps_ready(world,&state.maps)&&terrain_source_painted(world,s,source,material)
}
fn restore_unwanted(world:&mut World,owner:Option<&Handle<GroundSnow>>,wanted:&BTreeSet<Entity>) {
    let remove= {
        let mut q=world.query::<(Entity,&PaintedGroundSnow,Option<&Mesh3d>,Option<&MeshMaterial3d<GroundSnow>>,Option<&MeshMaterial3d<StandardMaterial>>)>() ;
        q.iter(world).filter(|(e,_,_,_,_)|!wanted.contains(e)).map(|(e,tag,mesh,paint,plain)| {
            let ours=owner.is_some_and(|h|paint.is_some_and(|p|p.0.id()==h.id()));
            let restore=ours&&mesh.is_some_and(|m|m.id()==tag.mesh)&&plain.is_none();
            (e,ours,restore.then(||tag.original.clone()))
        }).collect::<Vec<_>>()
    };
    for (e,ours,restore) in remove {
        let Ok(mut x)=world.get_entity_mut(e)else{continue;};
        x.remove::<PaintedGroundSnow>();
        if ours{x.remove::<MeshMaterial3d<GroundSnow>>();}
        if let Some(original)=restore{x.insert(MeshMaterial3d(original));}
    }
}
fn synchronize(world:&mut World) {
    world.resource_scope(|world,mut state:Mut<GroundSnowState>| {
        let active=world.contains_resource::<native_book::NativeBookController>()
            &&world.contains_resource::<NativeSessionPlay>()&&!world.contains_resource::<GlobePlay>();
        let profile=world.get_resource::<NativeVisualRig>().map(|r|r.options.quality);
        let quality=profile.filter(|_|active);
        let frame=world.get_resource::<GlobalStreamRender>().map(|s|s.frame());
        let source=world.get_resource::<GlobeSnow>().map(|s|s.material.clone());
        let selected=quality.zip(frame).zip(source).filter(|_|maps_ready(world,&state.maps));
        let Some(((quality,frame),source))=selected else{
            restore_unwanted(world,state.material.as_ref(),&BTreeSet::new());return;
        };
        let Some((r,origin))=chart(frame,quality)else{
            restore_unwanted(world,state.material.as_ref(),&BTreeSet::new());return;
        };
        if state.source!=Some(source.id()) {
            restore_unwanted(world,state.material.as_ref(),&BTreeSet::new());
            state.material=None;state.chart=None;state.source=Some(source.id());
        }
        if state.material.is_none(){
            let Some(mut base)=world.get_resource::<Assets<StandardMaterial>>().and_then(|a|a.get(&source)).cloned()else{return;};
            // Canonical outer snow is strictly opaque, never the legacy mask.
            if base.alpha_mode!=AlphaMode::Opaque||base.base_color_texture.is_some()||base.normal_map_texture.is_some(){return;}
            base.opaque_render_method=OpaqueRendererMethod::Forward;
            let maps=state.maps.clone();
            let handle=world.resource_mut::<Assets<GroundSnow>>().add(ExtendedMaterial{base,extension:SnowPigment {
                color:maps[0].clone(),normal:maps[1].clone(),orm:maps[2].clone(),body_from_world:r,origin_and_detail:origin,
            }});
            state.material=Some(handle);state.chart=Some((frame,quality));
        }
        let material=state.material.as_ref().unwrap().clone();
        {
            let mut assets=world.resource_mut::<Assets<GroundSnow>>();
            if !assets.get(&material).is_some_and(|m|m.extension.color==state.maps[0]
                &&m.extension.normal==state.maps[1]&&m.extension.orm==state.maps[2]){
                // An absent or externally changed original map binding is
                // not a real Low/Medium/High material. Restore self-owned
                // substitutions, never claim a foreign/half-loaded texture.
                drop(assets);restore_unwanted(world,Some(&material),&BTreeSet::new());state.material=None;state.chart=None;return;
            }
            if state.chart!=Some((frame,quality)) {
                let mut m=assets.get_mut(&material).expect("already resident shared ground material");
                m.extension.body_from_world=r;m.extension.origin_and_detail=origin;
                state.chart=Some((frame,quality));
            }
        }
        let candidates= {
            let stream=world.resource::<GlobalStreamRender>();let snow=world.resource::<GlobeSnow>();
            snow.resident.iter().filter_map(|(&id,r)|canonical(world,stream,&source,id,r,false,&material))
                .chain(snow.staged.iter().filter_map(|(&id,r)|canonical(world,stream,&source,id,r,true,&material)))
                .collect::<Vec<_>>()
        };
        let mut wanted=candidates.iter().map(|(e,_,_)|*e).collect::<BTreeSet<_>>();
        // A precisely acknowledged retired shell remains an original visual
        // using THIS same already current opaque material. No unclaimed,
        // foreign, stale or replacement entity can keep the paint lease.
        if let Some(pair)=world.get_resource::<GlobalStreamRender>().and_then(|s|s.terrain_fade_pair()){
            if world.get::<global_streaming_render::RetiredTerrainVisual>(pair.old.earth)==Some(&pair.marker())
                &&world.get::<GlobalStreamChunkPart>(pair.old.earth).is_none()
                &&terrain_source_painted(world,&pair.old,&source,&material){
                wanted.insert(pair.old.shell);
            }
        }
        restore_unwanted(world,Some(&material),&wanted);
        for (e,tag,already) in candidates {
            if already{continue;}
            // Exclusive system after sync_snow and actual transform propagation:
            // one immediate component swap, with exactly the same mesh/entity.
            if let Ok(mut x)=world.get_entity_mut(e) {
                x.remove::<MeshMaterial3d<StandardMaterial>>();
                x.insert((MeshMaterial3d(material.clone()),tag));
            }
        }
    });
}
