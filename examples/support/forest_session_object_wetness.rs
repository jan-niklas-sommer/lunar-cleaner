//! E251 transient object pigment. Only real canonical old/new coating marks
//! and current published ORIGINAL opaque receiving primitives. No wet overlay,
//! new meshes, extra scene, payment, contact tag, or snow owner.
use super::*;
use bevy::{
    asset::AssetId,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial,MaterialExtension,MaterialPlugin},
    render::render_resource::{AsBindGroup,ShaderType},
    shader::ShaderRef,
    transform::TransformSystems,
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner},
};
use global_decor_stream::DecorId;
use global_decor_render::{DecorBaseSlot,DecorBodyPose,DecorCurrentLod,DecorIdentity,DecorScene};
use global_object_frost::{ObjectWetChange,ObjectWetMaskPair,ObjectPresentationStamp};
use std::{collections::{BTreeMap,BTreeSet},path::Path};
#[path="forest_session_roof_drips.rs"]
mod roof_drips;

const SHADER:&str="forest_preview/global_object_wetness.wesl";
const MAX_OBJECTS:usize=16;
const MAX_RECORDS:usize=4;
const MASKS_PER_RECORD:usize=5;
const MAX_NODES:usize=256;
const MAX_MESHES:usize=64;
const RANGE_M:f64=40.;
const FADE_S:f64=6.;
const WRAP_S:f64=3600.;
const CABINS:[&str;6]=["villages/haeuser/huette_ausguck","villages/haeuser/huette_baecker",
    "villages/haeuser/huette_fischer","villages/haeuser/huette_foerster",
    "villages/haeuser/huette_kraeuter","villages/haeuser/huette_weber"];
#[derive(Clone,Debug,PartialEq,ShaderType)]
struct WetUniform {
    object_from_world:Mat3,
    origin:Vec4,
    starts:Vec4,
    counts:UVec4,
    new_masks:[Vec4;MAX_RECORDS*MASKS_PER_RECORD],
    old_radii:[Vec4;MAX_RECORDS*MASKS_PER_RECORD/4],
}
#[derive(Asset,AsBindGroup,TypePath,Clone,Debug)]
struct WetPigment {#[uniform(100)] wet:WetUniform}
impl MaterialExtension for WetPigment {
    fn fragment_shader()->ShaderRef {SHADER.into()}
}
type WetMaterial=ExtendedMaterial<StandardMaterial,WetPigment>;
type MaterialKey=(DecorId,AssetId<StandardMaterial>);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct SessionKey {
    generation:u64,
    world:replica::WorldIdentity,
    role:SessionRole,
    guest:Option<u64>,
}
#[derive(Clone,Copy)]
struct TimedChange {receipt:ObjectWetChange,started:f64}
#[derive(Clone,Component)]
struct WetReceiver {
    id:DecorId,root:Entity,scene:Entity,mesh:AssetId<Mesh>,
    original:Handle<StandardMaterial>,own:Handle<WetMaterial>,
}
struct WetVariant {handle:Handle<WetMaterial>,uniform:WetUniform}
#[derive(Default,Resource)]
struct WetState {
    session:Option<SessionKey>,
    stamp:Option<ObjectPresentationStamp>,
    active:BTreeMap<DecorId,Vec<TimedChange>>,
    owned:BTreeMap<Entity,WetReceiver>,
    variants:BTreeMap<MaterialKey,WetVariant>,
    drips:roof_drips::RoofDripState,
}
#[derive(Clone,Copy)]
struct CurrentRead {
    key:SessionKey,stamp:ObjectPresentationStamp,frame:LocalFrame,
    observer:DVec3,now:f64,
}
struct Candidate {
    entity:Entity,id:DecorId,root:Entity,scene:Entity,mesh:AssetId<Mesh>,
    original:Handle<StandardMaterial>,
}

pub(super) fn install(app:&mut App,root:&std::path::Path) {
    // This adapter already needs the actual native fieldbook read. Do not
    // install another material/plugin on historical non-fieldbook routes.
    if !app.world().contains_resource::<native_book::NativeBookController>(){return;}
    if !root.join(SHADER).is_file(){
        warn!("E251 object wet pigment unavailable: missing packaged shader");
        return;
    }
    app.add_plugins(MaterialPlugin::<WetMaterial>::default())
        .init_resource::<WetState>()
        .add_systems(PostUpdate,synchronize.after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(super::decor_fade::DecorFadeReady)
            .before(bevy::asset::AssetEventSystems)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}
fn current(world:&World)->Option<CurrentRead> {
    let visuals=world.get_resource::<NativeVisualSession>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let profile=world.get_resource::<NativeVisualRig>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let time=world.get_resource::<Time>()?;
    let center=view.center?;
    let decor_view=decor.status().view?;
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let guest=play.bridge.guest_session();
    let role=play.bridge.role();
    // Exactly the existing actual protected scene read after native_object_scene.
    // No synthetic increase from a snapshot, local aim, paid ground or old LOD.
    if !world.contains_resource::<native_book::NativeBookController>()
        ||world.contains_resource::<GlobePlay>()||!visuals.active||profile.options.quality==CozyQuality::Low
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||play.fatal_visual||play.bridge.fault().is_some()||!play.history_ready||!play.snow_ready
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(stamp)
        ||play.object_guest_session!=guest
        ||(role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(pilot.frame)))
        ||!stream.observers_ready()||stream.frame()!=pilot.frame||stream.stats().last_error.is_some()
        // The current actual camera/HD stationary-foot publication has
        // already run. Its stamp includes the same Frost, bank and scene;
        // never retain a prior visible material tail while the view loads.
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()))
        // WorldView.center is published by the one native decor/homebase
        // owner only after local readiness. Recheck that exact current view
        // and presentation key, not another all-resident readiness scan.
        ||decor.status().error.is_some()||decor_view.frame!=pilot.frame
        ||decor_view.stream_tick!=stream.stats().ticks
        ||center.distance_squared(decor_view.observer)>1e-20
        ||decor.applied_presentation().is_none()
        ||decor.applied_presentation()!=decor.decor().presentation_key()
        ||time.wrap_period().as_secs_f64()!=WRAP_S
    {return None;}
    let now=time.elapsed_secs_f64();
    let observer=view.terrain.ground_position(center)?;
    if !now.is_finite()||now<0.||!observer.is_finite(){return None;}
    Some(CurrentRead{
        key:SessionKey{generation:visuals.generation,world:play.bridge.extended_world_identity()?,role,guest},
        stamp,frame:pilot.frame,observer,now,
    })
}
fn visible(world:&World,e:Entity)->bool {
    world.get_entity(e).is_ok()
        &&world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn visible_branch(world:&World,e:Entity)->bool{
    world.get_entity(e).is_ok()
        &&!world.get::<Visibility>(e).is_some_and(|v|*v==Visibility::Hidden)
        &&!world.get::<InheritedVisibility>(e).is_some_and(|v|!v.get())
}
fn current_scene(world:&World,id:DecorId,read:CurrentRead)->Option<(Entity,Entity,DecorBodyPose)> {
    let decor=world.get_resource::<GlobalDecorBridge>()?.decor();
    let p=decor.presence(id)?;
    let scene=p.active_main?;
    let lod=p.visible?;
    let root=p.root;
    let desc=world.get::<DecorScene>(scene)?;
    let slot=world.get::<ChildOf>(scene)?.parent();
    if decor.root(id)!=Some(root)||world.get::<DecorIdentity>(root)?.0!=id
        ||world.get::<DecorCurrentLod>(root)?.0!=lod||desc.id!=id||desc.lod!=lod||desc.frost
        ||world.get::<DecorBaseSlot>(slot)?.0!=id||world.get::<ChildOf>(slot)?.parent()!=root
        ||!visible(world,root)||!visible(world,slot)||!visible(world,scene)
    {return None;}
    let actual=world.get::<WorldAssetRoot>(scene)?.0.path()?;
    let path=actual.path();
    let file=path.file_name()?.to_str()?;
    let original=match id{
        DecorId::Building(_)=>CABINS.iter().any(|model|
            path==Path::new(&global_decor_render::building_paths(model,lod).0)),
        DecorId::Vegetation(_)=>path.starts_with(Path::new("forest/nature")),
        DecorId::Road(_)=>false,
    };
    if !original||actual.source().as_str().is_some()||actual.label()!=Some("Scene0")
        ||!file.ends_with(".glb")||file.contains("_frost_")
    {return None;}
    let instance=world.get::<WorldInstance>(scene)?;
    if !world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**instance)
        ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(world.get::<WorldAssetRoot>(scene)?.0.id())
    {return None;}
    let pose=*world.get::<DecorBodyPose>(root)?;
    if !pose.origin.is_finite()||pose.origin.distance(read.observer)>RANGE_M{return None;}
    let expected=pose.transform(read.frame);
    let actual=world.get::<GlobalTransform>(root)?.compute_transform();
    if !expected.translation.is_finite()||!expected.rotation.is_finite()||!expected.scale.is_finite()
        ||actual.translation.distance_squared(expected.translation)>1e-6
        ||(actual.scale-expected.scale).abs().max_element()>1e-5
        ||actual.rotation.dot(expected.rotation).abs()<1.-1e-6
        ||!actual.translation.is_finite()||!actual.scale.is_finite()||!actual.rotation.is_finite()
    {return None;}
    Some((root,scene,pose))
}
// Actual external texture contract: no name-guessing, no generic whole mesh
// tint. Cabin Root combines interior and exterior wood, so only the exact
// original roof shingle primitives are supported. Trees also require their
// immutable Holz branch, not foliage accidentally using a bark texture.
fn source_material<'a>(world:&'a World,id:DecorId,scene:Entity,mesh:Entity,original:&Handle<StandardMaterial>)->Option<&'a StandardMaterial>{
    let source=world.get::<WorldAssetRoot>(scene)?.0.path()?;
    let handle=&world.get::<Mesh3d>(mesh)?.0;
    let path=handle.path()?;
    let material_path=original.path()?;
    if path.source().as_str().is_some()||path.path()!=source.path()||path.label().is_none()
        ||material_path.source().as_str().is_some()||material_path.path()!=source.path()
        ||!material_path.label()?.starts_with("Material")||!material_path.label()?.ends_with("/std")
        ||!world.get_resource::<Assets<Mesh>>()?.get(handle).is_some()
        ||world.get::<SceneContactTag>(mesh)!=Some(&SceneContactTag::SolidBlocker)
    {return None;}
    let mut node=world.get::<ChildOf>(mesh)?.parent();
    let mut wood=false;
    let mut reaches=false;
    let mut roof_root=false;
    for depth in 0..32 {
        if node==scene{reaches=true;break;}
        if !visible_branch(world,node){return None;}
        match world.get::<Name>(node).map(Name::as_str){
            Some("Laub")=>return None,
            Some("Holz")=>wood=true,
            Some("Root") if depth==0=>roof_root=true,
            _=>{},
        }
        node=world.get::<ChildOf>(node)?.parent();
    }
    if !reaches{return None;}
    let m=world.get_resource::<Assets<StandardMaterial>>()?.get(original)?;
    // Preserve all existing PBR channels. Nonopaque, metallic, unlit or
    // transmission/deferred surfaces are not part of this simple owner.
    if m.alpha_mode!=AlphaMode::Opaque||m.unlit||m.metallic>0.15
        ||m.specular_transmission!=0.||m.diffuse_transmission!=0.
        ||m.opaque_render_method==OpaqueRendererMethod::Deferred
    {return None;}
    let base=m.base_color_texture.as_ref()?;
    let asset=base.path()?;
    if asset.source().as_str().is_some()||asset.label().is_some(){return None;}
    let image=asset.path();
    let parent=image.parent()?;
    let name=image.file_name()?.to_str()?;
    let valid_path=match id{
        DecorId::Vegetation(_)=>wood&&(parent==Path::new("forest/texturen")||parent==Path::new("forest/claude/texturen"))
            &&matches!(name,"rinde_birke_basecolor.png"|"rinde_eiche_basecolor.png"|"rinde_kiefer_basecolor.png"|"hirnholz_basecolor.png"),
        DecorId::Building(_)=>roof_root&&path.label()?.starts_with("Mesh0/Primitive")
            &&parent==Path::new("forest/claude/texturen")
            &&matches!(name,"schindel_basecolor.png"|"schindelfeld_basecolor.png"),
        DecorId::Road(_)=>false,
    };
    if !valid_path {return None;}
    let images=world.get_resource::<Assets<Image>>()?;
    let mut complete=true;
    bevy::asset::VisitAssetDependencies::visit_dependencies(m,&mut |id|{
        complete&=id.try_typed::<Image>().ok().is_some_and(|id|images.get(id).is_some());
    });
    if !complete{return None;}
    Some(m)
}
fn same_receiver(a:&WetReceiver,b:&WetReceiver)->bool{
    a.id==b.id&&a.root==b.root&&a.scene==b.scene&&a.mesh==b.mesh
        &&a.original.id()==b.original.id()&&a.own.id()==b.own.id()
}
fn discover(world:&World,state:&WetState,id:DecorId,root:Entity,scene:Entity)->Option<Vec<Candidate>>{
    let mut todo=vec![scene];
    let mut visited=BTreeSet::new();
    let mut result=Vec::new();
    while let Some(entity)=todo.pop() {
        if visited.len()>=MAX_NODES||!visited.insert(entity){return None;}
        if !visible_branch(world,entity){continue;}
        if let Some(mesh)=world.get::<Mesh3d>(entity) {
            let original=if let Some(tag)=state.owned.get(&entity) {
                if tag.id!=id||tag.root!=root||tag.scene!=scene||tag.mesh!=mesh.id()
                    ||world.get::<WetReceiver>(entity).is_none_or(|t|!same_receiver(tag,t))
                    ||world.get::<MeshMaterial3d<WetMaterial>>(entity).is_none_or(|m|m.0.id()!=tag.own.id())
                    ||world.get::<MeshMaterial3d<StandardMaterial>>(entity).is_some()
                {continue;}
                tag.original.clone()
            }else{
                if world.get::<WetReceiver>(entity).is_some()||world.get::<MeshMaterial3d<WetMaterial>>(entity).is_some(){continue;}
                let Some(m)=world.get::<MeshMaterial3d<StandardMaterial>>(entity)else{continue;};
                m.0.clone()
            };
            if source_material(world,id,scene,entity,&original).is_some(){
                if result.len()>=MAX_MESHES{return None;}
                result.push(Candidate{entity,id,root,scene,mesh:mesh.id(),original});
            }
        }
        if let Some(children)=world.get::<Children>(entity){
            if todo.len()+children.len()+visited.len()>MAX_NODES{return None;}
            todo.extend(children.iter());
        }
    }
    Some(result)
}
fn uniform(frame:LocalFrame,pose:DecorBodyPose,records:&[TimedChange])->Option<WetUniform>{
    let r=Mat3::from_cols(frame.vector_to_local(pose.x).as_vec3(),
        frame.vector_to_local(pose.y).as_vec3(),frame.vector_to_local(pose.z).as_vec3()).transpose();
    let origin=frame.body_to_local(pose.origin).as_vec3();
    // The canonical mask is already in object-aligned metres. Do not divide
    // by the authored pose scale a second time.
    if !r.is_finite()||!origin.is_finite()||(r.determinant()-1.).abs()>1e-4{return None;}
    let mut wet=WetUniform{object_from_world:r,origin:origin.extend(0.),
        starts:Vec4::ZERO,counts:UVec4::ZERO,new_masks:[Vec4::ZERO;MAX_RECORDS*MASKS_PER_RECORD],
        old_radii:[Vec4::ZERO;MAX_RECORDS*MASKS_PER_RECORD/4]};
    fn slot(w:&mut WetUniform,i:usize,p:ObjectWetMaskPair) {
        w.new_masks[i]=p.point_m.extend(p.new_radius_m);
        w.old_radii[i/4][i%4]=p.old_radius_m;
    }
    for (i,t) in records.iter().take(MAX_RECORDS).enumerate(){
        if !t.started.is_finite()||t.started<0.||t.receipt.overlap_count>=MASKS_PER_RECORD{return None;}
        wet.starts[i]=t.started.rem_euclid(WRAP_S) as f32;
        wet.counts[i]=(1+t.receipt.overlap_count) as u32;
        slot(&mut wet,i*MASKS_PER_RECORD,t.receipt.changed);
        for (j,p) in t.receipt.overlaps.iter().take(t.receipt.overlap_count).enumerate(){
            slot(&mut wet,i*MASKS_PER_RECORD+1+j,*p);
        }
    }
    Some(wet)
}
fn remove_receiver(world:&mut World,entity:Entity,tag:WetReceiver){
    let Ok(mut e)=world.get_entity_mut(entity)else{return;};
    let ours=e.get::<MeshMaterial3d<WetMaterial>>().is_some_and(|m|m.0.id()==tag.own.id());
    let tagged=e.get::<WetReceiver>().is_some_and(|t|same_receiver(t,&tag));
    let same=e.get::<Mesh3d>().is_some_and(|m|m.id()==tag.mesh);
    if tagged {e.remove::<WetReceiver>();}
    // Never overwrite a foreign new material or restore a material onto a
    // different geometry; the exact private owner/handle is our proof.
    if ours {
        e.remove::<MeshMaterial3d<WetMaterial>>();
        if same&&tagged&&e.get::<MeshMaterial3d<StandardMaterial>>().is_none(){
            e.insert(MeshMaterial3d(tag.original));
        }
    }
}
fn cleanup(world:&mut World,state:&mut WetState,wanted:&BTreeSet<Entity>){
    let old:Vec<_>=state.owned.keys().filter(|e|!wanted.contains(*e)).copied().collect();
    for entity in old {
        if let Some(tag)=state.owned.remove(&entity){remove_receiver(world,entity,tag);}
    }
    let used:BTreeSet<_>=state.owned.values().map(|t|(t.id,t.original.id())).collect();
    let unused:Vec<_>=state.variants.keys().filter(|k|!used.contains(*k)).copied().collect();
    for k in unused{
        if let Some(v)=state.variants.remove(&k){world.resource_mut::<Assets<WetMaterial>>().remove(v.handle.id());}
    }
}
fn clear(world:&mut World,state:&mut WetState) {
    state.active.clear();state.session=None;state.stamp=None;
    state.drips.clear(world);
    cleanup(world,state,&BTreeSet::new());
}
fn synchronize(world:&mut World) {
    world.resource_scope(|world,mut state:Mut<WetState>|{
        let Some(read)=current(world)else{clear(world,&mut state);return;};
        let reset=state.session!=Some(read.key)||state.stamp.is_none_or(|s|
            read.stamp.replaces(s)||read.stamp.revision<s.revision);
        if reset {
            clear(world,&mut state);
            state.session=Some(read.key);state.stamp=Some(read.stamp);return;
        }
        let previous=state.stamp.unwrap();
        state.stamp=Some(read.stamp);
        let mut changes=Vec::new();
        if previous.revision!=read.stamp.revision {
            let end=world.resource::<NativeSessionPlay>().bridge.confirmed_object_read().and_then(|m|
                m.visit_wet_changes_since(previous.revision,&mut |c|changes.push(*c)));
            if end!=Some(read.stamp.revision){
                clear(world,&mut state);state.session=Some(read.key);state.stamp=Some(read.stamp);return;
            }
        }
        // Expire before admitting. At capacity retain already visible fades;
        // a new optional cosmetic edit cannot abruptly replace an old patch.
        state.active.retain(|_,r|{
            r.retain(|t| read.now>=t.started&&read.now-t.started<FADE_S);
            !r.is_empty()
        });
        for c in changes {
            let Some((root,scene,_))=current_scene(world,c.id,read)else{continue;};
            if !state.active.contains_key(&c.id)&&state.active.len()>=MAX_OBJECTS{continue;}
            let r=state.active.entry(c.id).or_default();
            if r.len()<MAX_RECORDS{
                r.push(TimedChange{receipt:c,started:read.now});
                state.drips.offer(c,root,scene,read.now);
            }
        }
        let ids=state.active.keys().copied().collect::<Vec<_>>();
        let mut wanted=BTreeSet::new();
        for id in ids {
            let Some((root,scene,pose))=current_scene(world,id,read)else{
                state.active.remove(&id);continue;
            };
            let Some(wet)=state.active.get(&id).and_then(|r|uniform(read.frame,pose,r))else{
                state.active.remove(&id);continue;
            };
            let Some(candidates)=discover(world,&state,id,root,scene)else{
                state.active.remove(&id);continue;
            };
            for c in candidates {
                if wanted.len()>=MAX_MESHES{break;}
                let k=(c.id,c.original.id());
                if !state.variants.contains_key(&k){
                    if state.variants.len()>=MAX_MESHES{continue;}
                    let Some(mut base)=source_material(world,c.id,c.scene,c.entity,&c.original).cloned()else{continue;};
                    base.opaque_render_method=OpaqueRendererMethod::Forward;
                    let handle=world.resource_mut::<Assets<WetMaterial>>().add(ExtendedMaterial{
                        base,extension:WetPigment{wet:wet.clone()},
                    });
                    state.variants.insert(k,WetVariant{handle,uniform:wet.clone()});
                }
                let Some(v)=state.variants.get_mut(&k)else{continue;};
                let handle=v.handle.clone();
                {
                    let mut assets=world.resource_mut::<Assets<WetMaterial>>();
                    if assets.get(&handle).is_none(){continue;}
                    if v.uniform!=wet {
                        let Some(mut material)=assets.get_mut(&handle)else{continue;};
                        material.extension.wet=wet.clone();v.uniform=wet.clone();
                    }
                }
                if let Some(existing)=state.owned.get(&c.entity){
                    if existing.own.id()==handle.id(){wanted.insert(c.entity);}
                    continue;
                }
                let Ok(mut entity)=world.get_entity_mut(c.entity)else{continue;};
                if entity.get::<Mesh3d>().is_none_or(|m|m.id()!=c.mesh)
                    ||entity.get::<MeshMaterial3d<StandardMaterial>>().is_none_or(|m|m.0.id()!=c.original.id())
                {continue;}
                let tag=WetReceiver{id:c.id,root:c.root,scene:c.scene,mesh:c.mesh,original:c.original,own:handle.clone()};
                entity.remove::<MeshMaterial3d<StandardMaterial>>();
                entity.insert((MeshMaterial3d(handle),tag.clone()));
                state.owned.insert(c.entity,tag);
                wanted.insert(c.entity);
            }
        }
        cleanup(world,&mut state,&wanted);
        // Same source/lifetime and actual already-admitted receiver identities;
        // never a new mark reader, global scan or second material owner.
        let WetState{drips,owned,..}=&mut *state;
        drips.sync(world,read,owned);
    });
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_old_and_new_radii_and_local_metre_chart_are_packed(){
        let frame=LocalFrame::from_radial(DVec3::Y*2000.,DVec3::Y).unwrap();
        let mut pose=DecorBodyPose::from_frame(frame);
        pose.scale=Vec3::splat(2.);
        let record=ObjectWetChange{id:DecorId::Vegetation(layout::VegetationId(74)),base_revision:1,revision:2,
            changed:ObjectWetMaskPair{point_m:Vec3::new(0.2,0.8,0.3),old_radius_m:0.1,new_radius_m:0.22},
            overlaps:[ObjectWetMaskPair{point_m:Vec3::new(0.4,0.8,0.3),old_radius_m:0.,new_radius_m:0.3},
                ObjectWetMaskPair::default(),ObjectWetMaskPair::default(),ObjectWetMaskPair::default()],overlap_count:1};
        let p=uniform(frame,pose,&[TimedChange{receipt:record,started:3601.5}]).unwrap();
        assert_eq!(p.counts,UVec4::new(2,0,0,0));
        assert_eq!(p.starts.x,1.5);
        assert_eq!(p.new_masks[0],record.changed.point_m.extend(0.22));
        assert_eq!(p.old_radii[0].x,0.1);
        assert_eq!(p.old_radii[0].y,0.);
        assert!((p.object_from_world*Vec3::X-Vec3::X).length()<1e-5);
    }
}