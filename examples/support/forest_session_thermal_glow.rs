//! E253 material-only thermal glow on the existing local direct-tool mount.
//! No new lights, geometry, particles, aim, heat or progression owner.
use super::*;
use bevy::{asset::{AssetEvent,AssetEventSystems,AssetId},gltf::{GltfMaterialName,GltfMeshName}};
use global_heat_lighting::{GlobalHeatLighting,GlowSample};

// Exact original GLB JSON metadata (canonical E226 LOD0 sources). The
// unmasked warm metal/fuel/status parts and every configured effect stay as
// authored. Bevy 0.20.1's PBR glTF extension appends /std to the material label.
struct Term {
    id:&'static str, path:&'static str, material:&'static str,
    material_label:&'static str, mesh_label:&'static str, rgb:[f32;3],
}
const TERMS:[Term;3]=[
    Term {id:"flammenwerfer",path:"models/e226/flammenwerfer_lod0.glb",material:"Glow",
        material_label:"Material12/std",mesh_label:"Mesh0/Primitive13",rgb:[0.8,0.25851458,0.021856714]},
    Term {id:"grosser_flammenwerfer",path:"models/e226/grosser_flammenwerfer_lod0.glb",material:"Glow",
        material_label:"Material13/std",mesh_label:"Mesh0/Primitive13",rgb:[0.8,0.25851458,0.021856714]},
    Term {id:"lava_gun",path:"models/e226/lava_gun_lod0.glb",material:"Lava",
        material_label:"Material8/std",mesh_label:"Mesh0/Primitive9",rgb:[0.85,0.12250920,0.009870408]},
];
const MAX_NODES:usize=128;
const MAX_ANCESTRY:usize=32;
const MAX_MATERIAL_EVENTS:usize=4096;

struct Variant {original:Handle<StandardMaterial>,own:Handle<StandardMaterial>,dirty:bool}
#[derive(Clone)]
struct Attachment {
    root:Entity, entity:Entity, mesh:AssetId<Mesh>, slot:usize, generation:(u64,u64),
    original:Handle<StandardMaterial>, own:Handle<StandardMaterial>,
}
#[derive(Resource,Default)]
struct GlowState {
    slots:[Option<Variant>;3], attached:Option<Attachment>,
}

/// The same existing native presenter, after its actual current HeatLighting
/// observation has been consumed and before visibility/material publication.
pub(super) fn install(app:&mut App) {
    let native_book=app.world().contains_resource::<native_book::NativeBookController>();
    app.init_resource::<GlowState>();
    let systems=(watch_sources,synchronize).chain().after(HeatLightingPresent)
        .before(AssetEventSystems).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility);
    // Keep the historical no-fieldbook schedule unchanged.
    if native_book {app.add_systems(PostUpdate,systems.after(native_book::NativeBookVisibilityReady));}
    else {app.add_systems(PostUpdate,systems);}
}
fn watch_sources(mut events:MessageReader<AssetEvent<StandardMaterial>>,mut state:ResMut<GlowState>) {
    if events.len()>MAX_MATERIAL_EVENTS {
        // Refresh from the actual original instead of retaining a potentially
        // changed clone when a large unrelated asset stream floods this reader.
        for variant in state.slots.iter_mut().flatten(){variant.dirty=true;}
        events.clear();return;
    }
    for event in events.read() {
        let id=match *event {AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
        for variant in state.slots.iter_mut().flatten(){if variant.original.id()==id{variant.dirty=true;}}
    }
}
#[derive(Clone,Copy)]
struct Current {slot:usize,root:Entity,generation:(u64,u64),glow:GlowSample}
fn current(world:&World)->Option<Current>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    if !state.active||state.generation==0||state.mount_generation==0||play.fatal_visual
        ||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()
        ||!matches!(play.bridge.role(),SessionRole::Solo|SessionRole::Host)
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input(){return None;}
    let pilot=world.get_resource::<Pilot>()?;
    if play.normal_tree_tag.is_some() {
        let stream=world.get_resource::<GlobalStreamRender>()?;
        if !normal_foot_is_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()){
            return None;
        }
    }
    let selected=play.bridge.economy()?.selected();
    if !matches!(&selected.effect,preview_economy::ForestHeatEffect::Direct){return None;}
    let slot=TERMS.iter().position(|term|term.id==selected.id.as_str())?;
    let term=&TERMS[slot];let read=world.get_resource::<MountedToolRead>()?;
    if state.mounted_id!=Some(term.id)||read.id!=Some(term.id)
        ||read.frame!=Some(pilot.frame)
        ||!read.outlet_local.is_some_and(|p|p.is_finite()){return None;}
    let root=global_tool_presentation::actual_mounted_root(world,term.id)?;
    let glow=world.get_resource::<GlobalHeatLighting>()?.glow(HeatOwner{actor:1,mount:state.mount_generation})?;
    Some(Current{slot,root,generation:(state.generation,state.mount_generation),glow})
}
fn exact_path<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|server|server.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e)!=Some(&Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn descendant_of(world:&World,mut e:Entity,root:Entity)->bool{
    for _ in 0..MAX_ANCESTRY {
        let Some(parent)=world.get::<ChildOf>(e).map(ChildOf::parent)else{return false;};
        if parent==root{return true;} e=parent;
    } false
}
fn exact_mesh(world:&World,e:Entity,root:Entity,term:&Term)->Option<AssetId<Mesh>>{
    if !visible(world,e)||!descendant_of(world,e,root)
        ||world.get::<GltfMeshName>(e)?.0.as_str()!="Ground"
        ||world.get::<GltfMaterialName>(e)?.0.as_str()!=term.material{return None;}
    let mesh=&world.get::<Mesh3d>(e)?.0;
    exact_path(world,mesh,term.path,term.mesh_label).then_some(mesh.id())
}
fn authored(world:&World,source:&Handle<StandardMaterial>,term:&Term)->Option<LinearRgba>{
    if !exact_path(world,source,term.path,term.material_label){return None;}
    let m=world.get_resource::<Assets<StandardMaterial>>()?.get(source.id())?;
    let t=m.emissive;
    if m.emissive_texture.is_some()||!t.alpha.is_finite()
        ||[t.red,t.green,t.blue].iter().zip(term.rgb).any(|(&a,b)|!a.is_finite()||(a-b).abs()>1e-5){return None;}
    Some(t)
}
fn emission(base:LinearRgba,glow:GlowSample)->Option<LinearRgba>{
    let h=glow.fraction;let t=glow.tint;
    if !h.is_finite()||!(0. ..=1.).contains(&h)
        ||[t.red,t.green,t.blue].into_iter().any(|v|!v.is_finite()||!(0. ..=1.).contains(&v)){return None;}
    // The existing smoothed warm-state tint increases the red, then orange
    // and finally hot channels; preserve the author's material colour ratios.
    // No extra noise/flicker clock and no HDR on unrelated geometry.
    Some(LinearRgba::new(base.red*(0.02+2.6*t.red),base.green*(0.02+3.0*t.green),
        base.blue*(0.02+3.5*t.blue),base.alpha))
}
fn find_original(world:&World,current:Current)->Option<(Entity,AssetId<Mesh>,Handle<StandardMaterial>)>{
    let term=&TERMS[current.slot];let children=world.get::<Children>(current.root)?;
    if children.len()>MAX_NODES{return None;}
    let mut stack:Vec<Entity>=children.iter().collect();let mut found=None;let mut visited=0;
    while let Some(entity)=stack.pop(){
        visited+=1;if visited>MAX_NODES||stack.len()>MAX_NODES{return None;}
        if let Some(mesh)=exact_mesh(world,entity,current.root,term){
            // Exactly one authored receiving primitive in each original scene.
            if found.is_some(){return None;}
            let original=world.get::<MeshMaterial3d<StandardMaterial>>(entity)?.0.clone();
            authored(world,&original,term)?;found=Some((entity,mesh,original));
        }
        if let Some(children)=world.get::<Children>(entity){
            if children.len()>MAX_NODES.saturating_sub(stack.len()){return None;}
            stack.extend(children.iter());
        }
    } found
}
fn detach(world:&mut World,state:&mut GlowState){
    let Some(a)=state.attached.take()else{return;};
    if let Ok(mut e)=world.get_entity_mut(a.entity){
        // Never replace a foreign material. An entity with our actual handle
        // only gets its authored original back if still the same geometry.
        if e.get::<MeshMaterial3d<StandardMaterial>>().is_some_and(|m|m.0.id()==a.own.id()){
            if e.get::<Mesh3d>().is_some_and(|m|m.0.id()==a.mesh){e.insert(MeshMaterial3d(a.original));}
            else{e.remove::<MeshMaterial3d<StandardMaterial>>();}
        }
    }
}
fn variant(world:&mut World,state:&mut GlowState,slot:usize,source:&Handle<StandardMaterial>,desired:LinearRgba)->Option<Handle<StandardMaterial>>{
    let mut assets=world.get_resource_mut::<Assets<StandardMaterial>>()?;
    let cached=&mut state.slots[slot];
    if let Some(v)=cached {
        if assets.get(v.own.id()).is_some(){
            if v.original.id()!=source.id()||v.dirty{
                let mut m=assets.get(source.id())?.clone();m.emissive=desired;
                *assets.get_mut(v.own.id())?=m;v.original=source.clone();v.dirty=false;
            }else if assets.get(v.own.id())?.emissive!=desired {
                assets.get_mut(v.own.id())?.emissive=desired;
            }
            return Some(v.own.clone());
        }
    }
    let mut m=assets.get(source.id())?.clone();m.emissive=desired;
    let own=assets.add(m);*cached=Some(Variant{original:source.clone(),own:own.clone(),dirty:false});Some(own)
}
fn sync(world:&mut World,state:&mut GlowState)->Option<()> {
    let read=current(world)?;let term=&TERMS[read.slot];
    if let Some(a)=state.attached.as_ref().filter(|a|a.root==read.root&&a.slot==read.slot&&a.generation==read.generation
        &&exact_mesh(world,a.entity,a.root,term)==Some(a.mesh)
        &&world.get::<MeshMaterial3d<StandardMaterial>>(a.entity).is_some_and(|m|m.0.id()==a.own.id())).cloned(){
        let next=emission(authored(world,&a.original,term)?,read.glow)?;
        let own=variant(world,state,a.slot,&a.original,next)?;
        if own.id()!=a.own.id(){world.entity_mut(a.entity).insert(MeshMaterial3d(own.clone()));
            state.attached=Some(Attachment{own,..a});}
        return Some(());
    }
    detach(world,state);
    let (entity,mesh,original)=find_original(world,read)?;
    let next=emission(authored(world,&original,term)?,read.glow)?;
    let own=variant(world,state,read.slot,&original,next)?;
    world.entity_mut(entity).insert(MeshMaterial3d(own.clone()));
    state.attached=Some(Attachment{root:read.root,entity,mesh,slot:read.slot,generation:read.generation,original,own});
    Some(())
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<GlowState>|{if sync(world,&mut state).is_none(){detach(world,&mut state);}});
}
