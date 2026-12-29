//! E259 explicit native dry surface candidate. Existing E154 material and
//! original mip mask on the exact local mounted tool / owned Fleet paint.
//! No new mesh, UV, contact, heat, dirt/frost history, remote art or authority.
use super::*;
use bevy::{asset::{AssetEvent,AssetEventSystems,AssetId},gltf::{GltfMaterialName,GltfMeshName},
    mesh::MeshTag,pbr::MaterialPlugin,world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
#[path="../../src/models/wear/surface.rs"]
mod wear;
use wear::{WearCache,WearKey,WearMaterial,WearState,WEAR};

const MAX_NODES:usize=128; // largest actual original: 97 nodes + primitives
const MAX_EVENTS:usize=4096;
const SHADER:&str="shaders/e154_wear_surface.wesl";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Owner{Tool(&'static str),Fleet{tier:usize,lod:u8}}
struct Term{
    owner:Owner,path:&'static str,mesh:&'static str,material:&'static str,
    mesh_label:&'static str,material_label:&'static str,repeat:f32,
}
// Exact original GLB JSON labels. Do not blanket-include Cream (gauges,
// propeller, heat joints), optical/emissive materials, Rubber, or hands.
const TERMS:[Term;29]=[
    Term { owner:Owner::Tool("feuerstock"), path:"models/e226/feuerstock_lod0.glb", mesh:"Surface_Joint_Strike", material:"Iron", mesh_label:"Mesh1/Primitive0", material_label:"Material1/std", repeat:5.5 },
    Term { owner:Owner::Tool("feuerzeug"), path:"models/e226/feuerzeug_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive0", material_label:"Material1/std", repeat:5.5 },
    Term { owner:Owner::Tool("feuerzeug"), path:"models/e226/feuerzeug_lod0.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive1", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("sturmfeuerzeug"), path:"models/e226/sturmfeuerzeug_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive2", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("bunsenbrenner"), path:"models/e226/bunsenbrenner_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive4", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("unkrautbrenner"), path:"models/e226/unkrautbrenner_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive6", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("doppel_unkrautbrenner"), path:"models/e226/doppel_unkrautbrenner_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive3", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("flammenwerfer"), path:"models/e226/flammenwerfer_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive1", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("grosser_flammenwerfer"), path:"models/e226/grosser_flammenwerfer_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive3", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("lava_gun"), path:"models/e226/lava_gun_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive6", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("lavawerfer"), path:"models/e226/lavawerfer_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive2", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("plasmapistole"), path:"models/e226/plasmapistole_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive1", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("plasmagewehr"), path:"models/e226/plasmagewehr_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive3", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Tool("plasmawerfer"), path:"models/e226/plasmawerfer_lod0.glb", mesh:"Ground", material:"Cream", mesh_label:"Mesh0/Primitive1", material_label:"Material0/std", repeat:5.5 },
    Term { owner:Owner::Fleet{tier:0,lod:0}, path:"models/waldflotte/front/gelaendewagen_lod0.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive3", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:0,lod:1}, path:"models/waldflotte/front/gelaendewagen_lod1.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive3", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:0,lod:2}, path:"models/waldflotte/front/gelaendewagen_lod2.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive3", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:1,lod:0}, path:"models/waldflotte/front/buschflugzeug_lod0.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive2", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:1,lod:1}, path:"models/waldflotte/front/buschflugzeug_lod1.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive2", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:1,lod:2}, path:"models/waldflotte/front/buschflugzeug_lod2.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive2", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:2,lod:0}, path:"models/waldflotte/front/unimog_lod0.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:2,lod:1}, path:"models/waldflotte/front/unimog_lod1.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:2,lod:2}, path:"models/waldflotte/front/unimog_lod2.glb", mesh:"Surface_Joint_Chassis", material:"Paint", mesh_label:"Mesh4/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:3,lod:0}, path:"models/waldflotte/front/hovercraft_lod0.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:3,lod:1}, path:"models/waldflotte/front/hovercraft_lod1.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:3,lod:2}, path:"models/waldflotte/front/hovercraft_lod2.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive4", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:4,lod:0}, path:"models/waldflotte/ufo/ufo_lod0.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive9", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:4,lod:1}, path:"models/waldflotte/ufo/ufo_lod1.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive9", material_label:"Material0/std", repeat:1.3 },
    Term { owner:Owner::Fleet{tier:4,lod:2}, path:"models/waldflotte/ufo/ufo_lod2.glb", mesh:"Ground", material:"Paint", mesh_label:"Mesh0/Primitive8", material_label:"Material0/std", repeat:1.3 },
];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Scope{owner:Owner,root:Entity,scene:AssetId<WorldAsset>,generation:u64,mount:u64}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Component)]
struct Bound{slot:usize,root:Entity,mesh:AssetId<Mesh>}
#[derive(Clone)]
struct Variant{original:Handle<StandardMaterial>,own:Handle<WearMaterial>}
#[derive(Clone)]
struct Attachment{owner:usize,entity:Entity,marker:Bound,variant:Variant}
#[derive(Resource,Default)]
struct DryWear{
    cache:WearCache,mask:Option<Handle<Image>>,slots:[Option<Variant>;29],
    current:[Option<Scope>;2],attached:Vec<Attachment>,revoked:bool,
}

/// Finish the actual material owner before any optional Fleet stock dither.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct DryWearReady;

/// Separate explicit visual candidate. Actual current High only; returning
/// to Balanced/Low dematerializes our extension with the exact original.
/// The absent flag makes no mask, material plugin, or frame system.
pub(super) fn install(app:&mut App,root:&Path)->Result<(),String>{
    let enabled=match std::env::var_os("FOREST_DRY_WEAR_CANDIDATE"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>return Err("FOREST_DRY_WEAR_CANDIDATE must be 0 or 1".into()),
    };
    if !enabled{return Ok(());}
    if !app.world().contains_resource::<native_book::NativeBookController>()
        ||!app.world().contains_resource::<NativeVisualRig>()||!root.join(SHADER).is_file(){
        return Err("dry wear candidate requires actual Fieldbook graphics + exact E154 shader".into());
    }
    app.init_resource::<DryWear>().add_plugins(MaterialPlugin::<WearMaterial>::default())
        .add_systems(PostUpdate,(watch_originals,synchronize).chain().in_set(DryWearReady)
            .after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(AssetEventSystems).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    Ok(())
}

fn path_matches<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|s|s.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e)!=Some(&Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn scope(world:&World,owner:Owner,root:Entity,generation:u64,mount:u64)->Option<Scope>{
    let term=TERMS.iter().find(|t|t.owner==owner)?;
    let asset=&world.get::<WorldAssetRoot>(root)?.0;
    let instance=world.get::<WorldInstance>(root)?;
    if generation==0||!visible(world,root)||!path_matches(world,asset,term.path,"Scene0")
        ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(asset.id())
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**instance){return None;}
    Some(Scope{owner,root,scene:asset.id(),generation,mount})
}
fn selected(world:&World)->Option<[Option<Scope>;2]>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    if !state.active||state.generation==0||play.fatal_visual||!play.history_ready||!play.snow_ready
        ||play.bridge.station_solo_pending()||play.bridge.fault().is_some()
        ||!matches!(play.bridge.role(),SessionRole::Solo|SessionRole::Host)
        ||world.get_resource::<NativeVisualRig>()?.options.quality!=CozyQuality::High
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input(){return None;}
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    if !normal_body_current(play,pilot,stream,world.get_resource(),world.get_resource(),world.get_resource(),
        world.get_resource(),world.get_resource(),world.get_resource(),world.get_resource()){return None;}
    let tool=(||{
        let id=state.mounted_id?;
        let read=world.get_resource::<MountedToolRead>()?;
        if state.mount_generation==0||play.bridge.economy()?.selected().id.as_str()!=id
            ||read.id!=Some(id)||read.frame!=Some(pilot.frame){return None;}
        let root=global_tool_presentation::actual_mounted_root(world,id)?;
        scope(world,Owner::Tool(id),root,state.generation,state.mount_generation)
    })();
    let fleet=(||{
        if !world.get_resource::<native_fleet::NativeFleetFrame>()?.is_active(play){return None;}
        let (root,tier,lod)=crate::fleet::actual_wear_rig(world)?;
        scope(world,Owner::Fleet{tier,lod},root,state.generation,0)
    })();
    Some([tool,fleet])
}

// A modified original is not the selected immutable authorial surface any
// more. Do not regenerate an unchecked look or retain stale material clones.
fn watch_originals(server:Res<AssetServer>,mut state:ResMut<DryWear>,
    mut materials:MessageReader<AssetEvent<StandardMaterial>>,
    mut meshes:MessageReader<AssetEvent<Mesh>>,mut scenes:MessageReader<AssetEvent<WorldAsset>>){
    if materials.len()>MAX_EVENTS||meshes.len()>MAX_EVENTS||scenes.len()>MAX_EVENTS{
        state.revoked=true;materials.clear();meshes.clear();scenes.clear();return;
    }
    for ev in materials.read(){
        let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
        if state.slots.iter().flatten().any(|v|v.original.id()==id){state.revoked=true;}
    }
    for ev in meshes.read(){
        if let AssetEvent::Modified{id}=*ev{
            if server.get_path(id).is_some_and(|p|TERMS.iter().any(|t|p.path()==Path::new(t.path))){state.revoked=true;}
        }
    }
    for ev in scenes.read(){
        if let AssetEvent::Modified{id}=*ev{
            if server.get_path(id).is_some_and(|p|TERMS.iter().any(|t|p.path()==Path::new(t.path))){state.revoked=true;}
        }
    }
}
fn descendant_of(world:&World,mut entity:Entity,root:Entity)->bool{
    for _ in 0..MAX_NODES{
        let Some(parent)=world.get::<ChildOf>(entity).map(ChildOf::parent)else{return false;};
        if parent==root{return true;}entity=parent;
    }false
}
fn exact_mesh(world:&World,entity:Entity,scope:Scope,term:&Term)->Option<AssetId<Mesh>>{
    if !visible(world,entity)||!descendant_of(world,entity,scope.root)
        ||world.get::<GltfMeshName>(entity)?.0.as_str()!=term.mesh
        ||world.get::<GltfMaterialName>(entity)?.0.as_str()!=term.material{return None;}
    let handle=&world.get::<Mesh3d>(entity)?.0;
    if !path_matches(world,handle,term.path,term.mesh_label){return None;}
    let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle.id())?;
    if mesh.attribute(Mesh::ATTRIBUTE_POSITION).is_none()||mesh.attribute(Mesh::ATTRIBUTE_NORMAL).is_none()
        ||mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some()||mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some()
        ||mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some()||mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some(){return None;}
    Some(handle.id())
}
fn original_material(world:&World,handle:&Handle<StandardMaterial>,term:&Term)->bool{
    if !path_matches(world,handle,term.path,term.material_label){return false;}
    let Some(m)=world.get_resource::<Assets<StandardMaterial>>().and_then(|assets|assets.get(handle.id()))else{return false;};
    m.alpha_mode==AlphaMode::Opaque&&!m.unlit&&m.base_color_texture.is_none()&&m.normal_map_texture.is_none()
        &&m.metallic_roughness_texture.is_none()&&m.occlusion_texture.is_none()&&m.emissive_texture.is_none()
        &&m.emissive.red==0.&&m.emissive.green==0.&&m.emissive.blue==0.
        &&m.perceptual_roughness.is_finite()&&m.metallic.is_finite()
}
fn original_terms(world:&World,scope:Scope)->Option<Vec<(usize,Entity,AssetId<Mesh>,Handle<StandardMaterial>)>>{
    let expected=TERMS.iter().filter(|t|t.owner==scope.owner).count();
    if !(1..=2).contains(&expected){return None;}
    let children=world.get::<Children>(scope.root)?;
    if children.len()>MAX_NODES{return None;}
    let mut stack:Vec<Entity>=children.iter().collect();let mut visited=0;
    let mut found:Vec<(usize,Entity,AssetId<Mesh>,Handle<StandardMaterial>)>=Vec::with_capacity(expected);
    while let Some(entity)=stack.pop(){
        visited+=1;if visited>MAX_NODES{return None;}
        for (slot,term) in TERMS.iter().enumerate().filter(|(_,t)|t.owner==scope.owner){
            if let Some(mesh)=exact_mesh(world,entity,scope,term){
                if found.iter().any(|(s,..)|*s==slot)||world.get::<MeshTag>(entity).is_some()
                    ||world.get::<Bound>(entity).is_some()||world.get::<MeshMaterial3d<WearMaterial>>(entity).is_some(){return None;}
                let original=world.get::<MeshMaterial3d<StandardMaterial>>(entity)?.0.clone();
                if !original_material(world,&original,term){return None;}
                found.push((slot,entity,mesh,original));
            }
        }
        if let Some(children)=world.get::<Children>(entity){
            if children.len()>MAX_NODES.saturating_sub(stack.len()){return None;}
            stack.extend(children.iter());
        }
    }
    (found.len()==expected).then_some(found)
}
fn variant(world:&mut World,state:&mut DryWear,slot:usize,original:&Handle<StandardMaterial>)->Option<Variant>{
    if let Some(v)=state.slots[slot].as_ref(){
        return (v.original.id()==original.id()&&world.get_resource::<Assets<WearMaterial>>()?.get(v.own.id()).is_some()).then(||v.clone());
    }
    if state.cache.count()>=TERMS.len(){return None;}
    if state.mask.is_none(){
        state.mask=Some(world.get_resource_mut::<Assets<Image>>()?.add(wear::build_mask(include_bytes!(
            "../../assets/materials/trims/wear/wear-mask-mips.rgba8"))));
    }
    let mask=state.mask.as_ref()?.clone();
    // Existing sparse projected scratch/chip channel ONLY. No invented
    // soot history, temperature, wetness, deposited frost or driving dust.
    let key=WearKey::new(WEAR,TERMS[slot].repeat,0.,0.);
    let own=world.resource_scope(|world,mut materials:Mut<Assets<WearMaterial>>|{
        state.cache.get(original,key,world.get_resource::<Assets<StandardMaterial>>()?,&mut materials,&mask)
    })?;
    let v=Variant{original:original.clone(),own};state.slots[slot]=Some(v.clone());Some(v)
}
fn attach(world:&mut World,state:&mut DryWear,owner:usize,scope:Scope)->Option<()>{
    let rows=original_terms(world,scope)?;
    let mut ready=Vec::with_capacity(rows.len());
    // Preflight complete exact source set before replacing a single primitive.
    for (slot,entity,mesh,original) in rows{
        let v=variant(world,state,slot,&original)?;
        ready.push(Attachment{owner,entity,marker:Bound{slot,root:scope.root,mesh},variant:v});
    }
    for a in ready{
        let mut entity=world.entity_mut(a.entity);
        entity.remove::<MeshMaterial3d<StandardMaterial>>();
        entity.insert((MeshMaterial3d(a.variant.own.clone()),MeshTag::with_type::<WearState>(0),a.marker));
        state.attached.push(a);
    }Some(())
}
fn still_exact(world:&World,a:&Attachment,scope:Scope)->bool{
    let term=&TERMS[a.marker.slot];
    a.marker.root==scope.root&&term.owner==scope.owner&&world.get::<Bound>(a.entity)==Some(&a.marker)
        &&exact_mesh(world,a.entity,scope,term)==Some(a.marker.mesh)
        &&world.get::<MeshMaterial3d<WearMaterial>>(a.entity).is_some_and(|m|m.0.id()==a.variant.own.id())
        &&world.get::<MeshMaterial3d<StandardMaterial>>(a.entity).is_none()
        &&world.get::<MeshTag>(a.entity)==Some(&MeshTag::with_type::<WearState>(0))
        &&original_material(world,&a.variant.original,term)
        &&world.get_resource::<Assets<WearMaterial>>().is_some_and(|m|m.get(a.variant.own.id()).is_some())
}
/// Immutable material ownership read for the actual selected original Fleet
/// handover. Never treats an arbitrary ExtendedMaterial as a valid original.
/// The already published root may carry its own verified dry-wear variant;
/// the pending rest scene still requires the exact source StandardMaterial.
pub(crate) fn fleet_original_material_current(world:&World,root:Entity,tier:usize,lod:u8,entity:Entity,
    mesh:AssetId<Mesh>,original:AssetId<StandardMaterial>)->bool{
    if let Some(m)=world.get::<MeshMaterial3d<StandardMaterial>>(entity){
        return m.0.id()==original&&world.get::<MeshMaterial3d<WearMaterial>>(entity).is_none()
            &&world.get::<Bound>(entity).is_none();
    }
    (||{
        let state=world.get_resource::<DryWear>()?;
        let session=world.get_resource::<NativeVisualSession>()?;
        if state.revoked||!session.active{return None;}
        let scope=scope(world,Owner::Fleet{tier,lod},root,session.generation,0)?;
        if state.current[1]!=Some(scope){return None;}
        let mut rows=state.attached.iter().filter(|a|a.owner==1&&a.entity==entity);
        let a=rows.next()?;
        if rows.next().is_some()||a.marker.root!=root||a.marker.mesh!=mesh||a.variant.original.id()!=original{return None;}
        let term=TERMS.get(a.marker.slot)?;
        let cached=state.slots.get(a.marker.slot)?.as_ref()?;
        if term.owner!=scope.owner||cached.original.id()!=original||cached.own.id()!=a.variant.own.id(){return None;}
        still_exact(world,a,scope).then_some(())
    })().is_some()
}
fn detach(world:&mut World,a:Attachment){
    let Ok(mut e)=world.get_entity_mut(a.entity)else{return;};
    if e.get::<Bound>()!=Some(&a.marker){return;}
    if e.get::<MeshMaterial3d<WearMaterial>>().is_some_and(|m|m.0.id()==a.variant.own.id()){
        e.remove::<MeshMaterial3d<WearMaterial>>();
        if e.get::<Mesh3d>().is_some_and(|m|m.0.id()==a.marker.mesh)&&e.get::<MeshMaterial3d<StandardMaterial>>().is_none(){
            e.insert(MeshMaterial3d(a.variant.original));
        }
        if e.get::<MeshTag>()==Some(&MeshTag::with_type::<WearState>(0)){e.remove::<MeshTag>();}
    }
    e.remove::<Bound>();
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<DryWear>|{
        let current=if state.revoked{[None;2]}else{selected(world).unwrap_or([None;2])};
        for (owner,scope) in current.into_iter().enumerate(){
            let same=state.current[owner]==scope;
            let invalid=scope.is_some_and(|s|state.attached.iter().filter(|a|a.owner==owner).any(|a|!still_exact(world,a,s)));
            if same&&!invalid{continue;}
            let attached=std::mem::take(&mut state.attached);
            for a in attached{if a.owner==owner{detach(world,a);}else{state.attached.push(a);}}
            state.current[owner]=scope;
            // No repeated whole hierarchy scans; a malformed original slot
            // remains Standard until a new current scene/owner generation.
            if !same{if let Some(scope)=scope{let _=attach(world,&mut state,owner,scope);}}
        }
    });
}
