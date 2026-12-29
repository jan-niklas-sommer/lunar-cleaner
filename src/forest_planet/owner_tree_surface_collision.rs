//! E281 HD V3: actual visible-owner LOD0 woody triangle surface geometry.
//! No invented closed volume, no second scene, no production bank switch.
//! Caller proves actual package bytes/current published LOD0 and owns the
//! instance pose. Cache only one geometry per family and verified generation.
use bevy::{asset::AssetId,gltf::GltfAssetLabel,math::{Affine3A,DVec3},mesh::{PrimitiveTopology,VertexAttributeValues},
    prelude::*,world_serialization::{InstanceId,WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use std::collections::{BTreeMap,BTreeSet};
#[path="triangle_surface_collision.rs"]
mod surface;
pub(crate) use surface::{Bounds,CapsuleSweep,SurfaceSweepRead,SurfaceSweepStatus,Triangle,surface_distance_sq};
pub(crate) use surface::OrientedBox as BodyTreeBox;
use surface::Geometry;

pub(crate) const OWNER_TREE_SOURCE_COMMIT:&str="0f0f728d541ad001b0a14cc68d0cc58eb628e73f";
pub(crate) const OWNER_TREE_FAMILIES:[&str;13]=[
    "conifers/creeping_mountain_pine","conifers/pine_a","conifers/pine_b","conifers/pine_sapling","conifers/pine_sparse",
    "trees/birch_a","trees/birch_b","trees/broadleaf_canopy","trees/dead_tree","trees/frost_willow_a",
    "trees/frost_willow_b","trees/frost_willow_c","trees/mountain_birch",
];
const MAX_SCENE_NODES:usize=8192;
const MAX_VERTICES:usize=262_144;
const MAX_TRIANGLES:usize=262_144;
const BODY_TOLERANCE_M:f64=0.002;

pub(crate) fn runtime_lod0(stem:&str)->Result<String,String>{
    if !OWNER_TREE_FAMILIES.contains(&stem){return Err("unsupported HD tree family".into());}
    Ok(format!("forest/nature/{stem}_lod0.glb"))
}

/// The asset label must be the actual staged LOD0 scene, not merely a model
/// or root name. Current published LOD0 and exact package byte verification
/// are separate caller obligations; this module never asserts either itself.
fn ready_asset(world:&World,instance:Entity,stem:&str)->Result<AssetId<WorldAsset>,String>{
    let loader=world.get_resource::<AssetServer>().ok_or("missing asset server")?;
    let scene=world.get::<WorldAssetRoot>(instance).ok_or("no actual WorldAssetRoot")?;
    let actual=loader.get_path(scene.0.id()).ok_or("scene has no actual asset path")?;
    let expected=GltfAssetLabel::Scene(0).from_asset(runtime_lod0(stem)?);
    if actual.path()!=expected.path()||actual.label()!=expected.label()||actual.source()!=expected.source(){
        return Err("foreign or non-LOD0 tree scene".into());
    }
    let spawner=world.get_resource::<WorldInstanceSpawner>().ok_or("missing world instance spawner")?;
    let live=world.get::<WorldInstance>(instance).ok_or("tree instance pending")?;
    if !spawner.instance_is_ready(**live){return Err("tree instance pending".into());}
    // The existing DecorScene/WorldAssetRoot holder is model identity; its
    // parent is the stable DecorBodyPose owner. All actual imported scene,
    // node and primitive transforms BELOW this holder enter the extraction.
    if world.get::<Transform>(instance)!=Some(&Transform::IDENTITY){return Err("nonidentity model scene holder".into());}
    Ok(scene.0.id())
}

fn children(world:&World,e:Entity)->Vec<Entity>{world.get::<Children>(e).map_or_else(Vec::new,|v|v.iter().collect())}
fn named(world:&World,e:Entity,name:&str)->bool{world.get::<Name>(e).is_some_and(|n|n.as_str()==name)}
fn subtree(world:&World,root:Entity)->Result<BTreeSet<Entity>,String>{
    let mut set=BTreeSet::new();let mut stack=vec![root];
    while let Some(e)=stack.pop(){
        if !set.insert(e)||set.len()>MAX_SCENE_NODES{return Err("repeated/budgeted tree descendant".into());}
        stack.extend(children(world,e));
    }
    Ok(set)
}
/// Actual immutable Scene(0) asset graph, without spawning a second tree
/// renderer or a hidden entity instance. Include every source root's local
/// transform exactly as the live WorldAssetRoot holder would include it.
fn source_frames(graph:&World)->Result<BTreeMap<Entity,Affine3A>,String>{
    let mut query=graph.try_query::<(Entity,Option<&ChildOf>)>().ok_or("actual source scene graph unavailable")?;
    let mut roots=Vec::new();let mut count=0usize;
    for (entity,parent) in query.iter(graph){
        count=count.checked_add(1).ok_or("source tree node overflow")?;
        if count>MAX_SCENE_NODES{return Err("source tree node budget".into());}
        if parent.is_none(){roots.push(entity);}
    }
    if roots.is_empty(){return Err("actual source tree has no roots".into());}
    let mut frames=BTreeMap::new();
    let mut stack:Vec<_>=roots.into_iter().map(|e|(e,None)).collect();
    while let Some((e,parent))=stack.pop(){
        if frames.contains_key(&e)||frames.len()>=MAX_SCENE_NODES{return Err("repeated/budgeted source tree transform".into());}
        if graph.get::<ChildOf>(e).map(ChildOf::parent)!=parent{return Err("foreign source tree parent".into());}
        let t=graph.get::<Transform>(e).ok_or("missing loaded source tree node transform")?;
        if !t.translation.is_finite()||!t.rotation.is_finite()||!t.scale.is_finite()||t.scale.min_element()<=0.{
            return Err("invalid actual source woody transform".into());
        }
        let prior=parent.map_or(Affine3A::IDENTITY,|p|frames[&p]);
        let affine=prior*t.compute_affine();
        if !affine.is_finite(){return Err("nonfinite actual tree source transform".into());}
        frames.insert(e,affine);stack.extend(children(graph,e).into_iter().map(|c|(c,Some(e))));
    }
    if frames.len()!=count{return Err("disconnected source tree transform graph".into());}
    Ok(frames)
}

fn local_frames(world:&World,root:Entity)->Result<BTreeMap<Entity,Affine3A>,String>{
    let mut frames=BTreeMap::new();frames.insert(root,Affine3A::IDENTITY);
    let mut stack=children(world,root).into_iter().map(|e|(e,root)).collect::<Vec<_>>();
    while let Some((e,parent))=stack.pop(){
        if frames.contains_key(&e)||frames.len()>=MAX_SCENE_NODES{return Err("repeated/budgeted tree transform".into());}
        if world.get::<ChildOf>(e).is_none_or(|p|p.parent()!=parent){return Err("foreign tree parent".into());}
        let t=world.get::<Transform>(e).ok_or("missing loaded tree node transform")?;
        if !t.translation.is_finite()||!t.rotation.is_finite()||!t.scale.is_finite()||t.scale.min_element()<=0.{
            return Err("invalid loaded woody transform".into());
        }
        let affine=frames[&parent]*t.compute_affine();
        frames.insert(e,affine);stack.extend(children(world,e).into_iter().map(|child|(child,e)));
    }
    Ok(frames)
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct SurfaceInventory {
    pub meshes:usize,pub vertices:usize,pub source_triangles:usize,pub zero_area_triangles:usize,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
struct WoodPart {mesh:AssetId<Mesh>,transform:[u32;12]}
fn wood_part(mesh:AssetId<Mesh>,t:Affine3A)->WoodPart {
    let [a,b,c,d]=[t.matrix3.x_axis,t.matrix3.y_axis,t.matrix3.z_axis,t.translation];
    WoodPart{mesh,transform:[a.x,a.y,a.z,b.x,b.y,b.z,c.x,c.y,c.z,d.x,d.y,d.z].map(f32::to_bits)}
}
pub(crate) struct OwnerTreeSurface {
    scene:AssetId<WorldAsset>,
    // Keep exactly this already-loaded shared LOD0 asset alive even when all
    // instances leave the near region. No new scene or copied mesh assets.
    _scene_handle:Handle<WorldAsset>,
    signature:Vec<WoodPart>,
    pub stem:&'static str,
    pub inventory:SurfaceInventory,
    geometry:Geometry,
}
// Graph identity and actual woody subtree are shared by the existing live
// instance capture and the independently loaded immutable source graph.
fn woody_graph(graph:&World,frames:&BTreeMap<Entity,Affine3A>)->Result<(Entity,BTreeSet<Entity>),String>{
    let mut roots=frames.keys().copied().filter(|&e|named(graph,e,"Ground"));
    let ground=roots.next().ok_or("actual GLB Ground absent")?;
    if roots.next().is_some(){return Err("ambiguous Ground node".into());}
    let pair=children(graph,ground);
    if pair.len()!=2{return Err("expected exact Ground Holz/Laub children".into());}
    let wood=*pair.iter().find(|&&e|named(graph,e,"Holz")).ok_or("actual Holz branch absent")?;
    let leaves=*pair.iter().find(|&&e|named(graph,e,"Laub")).ok_or("actual Laub branch absent")?;
    if wood==leaves{return Err("ambiguous wood/foliage subtree".into());}
    let woody=subtree(graph,wood)?;let foliage=subtree(graph,leaves)?;
    if woody.iter().any(|e|foliage.contains(e)) {return Err("overlapping wood and foliage hierarchy".into());}
    if frames.keys().any(|&e|graph.get::<Mesh3d>(e).is_some()&&!woody.contains(&e)&&!foliage.contains(&e)){
        return Err("unexpected mesh outside actual Ground wood/foliage".into());
    }
    if woody.iter().chain(&foliage).any(|e|!frames.contains_key(e)){return Err("foreign wood/foliage source node".into());}
    Ok((wood,woody))
}
fn capture(world:&World,instance:Entity,stem:&'static str,scene:AssetId<WorldAsset>)->Result<OwnerTreeSurface,String>{
    let frames=local_frames(world,instance)?;
    let handle=world.get::<WorldAssetRoot>(instance).ok_or("actual tree source lost")?.0.clone();
    if handle.id()!=scene{return Err("foreign actual tree scene".into());}
    capture_graph(world,world,&frames,stem,handle)
}
fn capture_graph(asset_world:&World,graph:&World,frames:&BTreeMap<Entity,Affine3A>,
    stem:&'static str,scene_handle:Handle<WorldAsset>)->Result<OwnerTreeSurface,String>{
    let (_,woody)=woody_graph(graph,frames)?;
    let meshes=asset_world.get_resource::<Assets<Mesh>>().ok_or("missing loaded mesh assets")?;
    let loader=asset_world.get_resource::<AssetServer>().ok_or("missing loaded mesh paths")?;
    let scene_path=GltfAssetLabel::Scene(0).from_asset(runtime_lod0(stem)?);
    let mut inventory=SurfaceInventory{meshes:0,vertices:0,source_triangles:0,zero_area_triangles:0};
    let mut triangles=Vec::new();let mut signature=Vec::new();
    for &e in &woody {
        if graph.get::<Visibility>(e)==Some(&Visibility::Hidden){return Err("unexpected hidden woody subtree".into());}
        let Some(h)=graph.get::<Mesh3d>(e)else{continue;};
        let path=loader.get_path(h.0.id()).ok_or("wood mesh path absent")?;
        if path.path()!=scene_path.path()||path.source()!=scene_path.source()||path.label().is_none(){
            return Err("foreign loaded wood primitive".into());
        }
        let mesh=meshes.get(&h.0).ok_or("actual wood mesh not resident")?;
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return Err("unsupported wood primitive topology".into());}
        let Ok(VertexAttributeValues::Float32x3(p))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return Err("wood positions absent or CPU mesh data unavailable".into());};
        inventory.vertices=inventory.vertices.checked_add(p.len()).ok_or("wood vertex overflow")?;
        if inventory.vertices>MAX_VERTICES{return Err("wood vertex budget".into());}
        inventory.meshes+=1;
        let transform=frames.get(&e).ok_or("woody transform absent")?;
        signature.push(wood_part(h.0.id(),*transform));
        let vertices=p.iter().map(|&v|transform.transform_point3(Vec3::from_array(v))).collect::<Vec<_>>();
        if vertices.iter().any(|v|!v.is_finite()){return Err("nonfinite wood vertices".into());}
        let ids=mesh.try_indices_option().map_err(|_|"wood CPU mesh indices unavailable")?
            .map_or_else(||(0..vertices.len()).collect::<Vec<_>>(),|v|v.iter().collect());
        if ids.len()%3!=0||ids.iter().any(|&i|i>=vertices.len()){return Err("invalid actual woody indices".into());}
        inventory.source_triangles=inventory.source_triangles.checked_add(ids.len()/3).ok_or("wood triangle overflow")?;
        if inventory.source_triangles>MAX_TRIANGLES{return Err("wood triangle budget".into());}
        for face in ids.chunks_exact(3){
            let t=[vertices[face[0]],vertices[face[1]],vertices[face[2]]];
            // The HD exact-surface constructor has no legacy small-area
            // cutoff. Genuine zero-area primitives render no surface.
            if let Some(tri)=Triangle::new_surface(t){triangles.push(tri);}
            else {inventory.zero_area_triangles+=1;}
        }
    }
    let geometry=Geometry::new(triangles).ok_or("no actual collision wood triangles")?;
    signature.sort_unstable();
    Ok(OwnerTreeSurface{scene:scene_handle.id(),_scene_handle:scene_handle,signature,stem,inventory,geometry})
}

/// Source-specific visible ancestor proof and exact shared mesh/model
/// transforms. A previously captured native BVH is reused only when the
/// actual loaded original source has the same complete woody signature.
fn loaded_source_signature(asset_world:&World,graph:&World,frames:&BTreeMap<Entity,Affine3A>,
    stem:&'static str)->Result<Vec<WoodPart>,String>{
    let (wood,woody)=woody_graph(graph,frames)?;
    let mut ancestor=Some(wood);let mut depth=0usize;
    while let Some(e)=ancestor{
        depth+=1;if depth>MAX_SCENE_NODES||!frames.contains_key(&e)||graph.get::<Visibility>(e)==Some(&Visibility::Hidden){
            return Err("hidden or foreign original woody ancestor".into());
        }
        ancestor=graph.get::<ChildOf>(e).map(ChildOf::parent);
    }
    let meshes=asset_world.get_resource::<Assets<Mesh>>().ok_or("missing loaded source meshes")?;
    let loader=asset_world.get_resource::<AssetServer>().ok_or("missing source mesh paths")?;
    let path=GltfAssetLabel::Scene(0).from_asset(runtime_lod0(stem)?);
    let mut signature=Vec::new();
    for &e in &woody{
        if graph.get::<Visibility>(e)==Some(&Visibility::Hidden){return Err("hidden original source woody subtree".into());}
        let Some(mesh)=graph.get::<Mesh3d>(e)else{continue;};
        let actual=loader.get_path(mesh.0.id()).ok_or("source woody primitive path absent")?;
        if actual.path()!=path.path()||actual.source()!=path.source()||actual.label().is_none()
            ||meshes.get(&mesh.0).is_none_or(|m|m.primitive_topology()!=PrimitiveTopology::TriangleList){
            return Err("foreign or unavailable actual source woody primitive".into());
        }
        signature.push(wood_part(mesh.0.id(),*frames.get(&e).ok_or("source woody transform missing")?));
    }
    if signature.is_empty(){return Err("actual source has no wood mesh".into());}
    signature.sort_unstable();Ok(signature)
}


// A real native instance may share the same family BVH only if its actual
// immutable woody mesh handles + model-space transforms exactly match the
// captured instance. Capture these short ECS witnesses once per published
// instance. Each native snapshot rechecks the same nodes, no mesh readback.
const MAX_PUBLISHED_WOOD_NODES:usize=256;
struct WoodNodeWitness {entity:Entity,parent:Option<Entity>,children:Vec<Entity>,transform:Transform,mesh:Option<AssetId<Mesh>>}
pub(crate) struct PublishedWoodWitness {instance:Entity,id:InstanceId,scene:AssetId<WorldAsset>,nodes:Vec<WoodNodeWitness>}
fn visibly_published(world:&World,e:Entity,strict:bool)->bool{
    world.get_entity(e).is_ok()&&world.get::<Visibility>(e)!=Some(&Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).map_or(!strict,|v|v.get())
}
impl PublishedWoodWitness {
    pub(crate) fn still_current(&self,world:&World,stem:&str)->bool{
        if ready_asset(world,self.instance,stem).ok()!=Some(self.scene)
            ||world.get::<WorldInstance>(self.instance).map(|w|**w)!=Some(self.id)
            ||!visibly_published(world,self.instance,true){return false;}
        let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
        self.nodes.iter().all(|n|{
            let children=world.get::<Children>(n.entity);
            let actual_mesh=world.get::<Mesh3d>(n.entity).map(|m|m.0.id());
            // Some pure imported transform nodes need not carry visibility;
            // actual mesh holders and the published Scene holder must do so.
            visibly_published(world,n.entity,n.mesh.is_some()||n.entity==self.instance)
                &&world.get::<Transform>(n.entity)==Some(&n.transform)
                &&world.get::<ChildOf>(n.entity).map(ChildOf::parent)==n.parent
                &&children.map_or(n.children.is_empty(),|c|c.iter().eq(n.children.iter().copied()))
                &&actual_mesh==n.mesh&&n.mesh.is_none_or(|id|meshes.get(id).is_some())
        })
    }
}
fn published_witness(world:&World,instance:Entity,stem:&str,scene:AssetId<WorldAsset>)->Result<(Vec<WoodPart>,PublishedWoodWitness),String>{
    if ready_asset(world,instance,stem)?!=scene||!visibly_published(world,instance,true){return Err("actual tree scene is not published".into());}
    let id=**world.get::<WorldInstance>(instance).ok_or("actual tree instance pending")?;
    let frames=local_frames(world,instance)?;
    let mut roots=frames.keys().copied().filter(|&e|named(world,e,"Ground"));
    let ground=roots.next().ok_or("published Ground absent")?;
    if roots.next().is_some(){return Err("ambiguous published Ground".into());}
    let pair=children(world,ground);if pair.len()!=2{return Err("published Ground wood/foliage hierarchy changed".into());}
    let wood=*pair.iter().find(|&&e|named(world,e,"Holz")).ok_or("published Holz absent")?;
    let leaves=*pair.iter().find(|&&e|named(world,e,"Laub")).ok_or("published Laub absent")?;
    let woody=subtree(world,wood)?;let foliage=subtree(world,leaves)?;
    if woody.iter().any(|e|foliage.contains(e))||frames.keys().any(|&e|world.get::<Mesh3d>(e).is_some()&&!woody.contains(&e)&&!foliage.contains(&e)){
        return Err("published tree source hierarchy differs".into());
    }
    let mut nodes=woody.clone();let mut e=wood;
    // Verify every ancestor that contributes to the woody transform, while
    // foliage-only wind poses under Laub can continue independently.
    while e!=instance{e=world.get::<ChildOf>(e).ok_or("published tree ancestor absent")?.parent();if !frames.contains_key(&e){return Err("foreign published tree ancestor".into());}nodes.insert(e);}
    if nodes.len()>MAX_PUBLISHED_WOOD_NODES{return Err("published tree witness node budget".into());}
    let mut signature=Vec::new();let mut witnesses=Vec::with_capacity(nodes.len());
    for e in nodes {
        let mesh=world.get::<Mesh3d>(e).map(|m|m.0.id());
        if !visibly_published(world,e,mesh.is_some()||e==instance){return Err("published wood/ancestor is not visible".into());}
        if let Some(mesh)=mesh{
            if !woody.contains(&e){return Err("unexpected ancestor mesh".into());}
            signature.push(wood_part(mesh,*frames.get(&e).ok_or("published wood transform absent")?));
        }
        witnesses.push(WoodNodeWitness{entity:e,parent:world.get::<ChildOf>(e).map(ChildOf::parent),children:children(world,e),
            transform:*world.get::<Transform>(e).ok_or("published wood node transform absent")?,mesh});
    }
    signature.sort_unstable();
    if signature.is_empty(){return Err("published tree has no actual wood mesh".into());}
    Ok((signature,PublishedWoodWitness{instance,id,scene,nodes:witnesses}))
}

/// Scope one independently verified immutable bank generation. Discard/rebuild
/// on real asset reload or ownership/bank change; no proof from an AssetId alone.
pub(crate) struct OwnerTreeSurfaceCache {generation:u64,shapes:BTreeMap<&'static str,OwnerTreeSurface>,
    source_verified:BTreeSet<&'static str>}
impl OwnerTreeSurfaceCache {
    pub(crate) fn new(generation:u64)->Result<Self,String>{
        if generation==0{return Err("missing verified bank generation".into());}
        Ok(Self{generation,shapes:BTreeMap::new(),source_verified:BTreeSet::new()})
    }
    pub(crate) fn capture_ready(&mut self,world:&World,instance:Entity,stem:&'static str,generation:u64)->Result<&OwnerTreeSurface,String>{
        if generation!=self.generation{return Err("foreign verified bank generation".into());}
        let scene=ready_asset(world,instance,stem)?;
        if let Some(old)=self.shapes.get(stem){if old.scene!=scene{return Err("changed family asset; invalidate bank cache".into());}}
        else{let geometry=capture(world,instance,stem,scene)?;self.shapes.insert(stem,geometry);}
        Ok(self.shapes.get(stem).expect("actual family installed"))
    }
    /// Same original Scene(0) handle and actual loaded CPU mesh source,
    /// without requiring a second scene instance at a remote observer.
    /// The caller still proves exact current bank file/measurement and
    /// immutable generation, and never enables a legacy/foreign role.
    pub(crate) fn capture_loaded_source(&mut self,world:&World,handle:&Handle<WorldAsset>,
        stem:&'static str,generation:u64)->Result<&OwnerTreeSurface,String>{
        if generation!=self.generation{return Err("foreign verified source bank generation".into());}
        let loader=world.get_resource::<AssetServer>().ok_or("missing source asset server")?;
        let actual=loader.get_path(handle.id()).ok_or("source scene path missing")?;
        let expected=GltfAssetLabel::Scene(0).from_asset(runtime_lod0(stem)?);
        if actual.path()!=expected.path()||actual.label()!=expected.label()||actual.source()!=expected.source()
            ||!loader.is_loaded_with_dependencies(handle.id()){
            return Err("foreign or pending actual original tree source".into());
        }
        let asset=world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(handle)).ok_or("actual original tree source absent")?;
        if let Some(old)=self.shapes.get(stem){if old.scene!=handle.id(){return Err("changed source family asset".into());}}
        if !self.source_verified.contains(stem){
            let frames=source_frames(&asset.world)?;
            let signature=loaded_source_signature(world,&asset.world,&frames,stem)?;
            if let Some(old)=self.shapes.get(stem){
                if old.signature!=signature{return Err("original source differs from existing published woody surface".into());}
            }else{
                let geometry=capture_graph(world,&asset.world,&frames,stem,handle.clone())?;
                if geometry.signature!=signature{return Err("inconsistent original source woody signature".into());}
                self.shapes.insert(stem,geometry);
            }
            self.source_verified.insert(stem);
        }
        self.shapes.get(stem).ok_or("actual source family cache missing".into())
    }
    pub(crate) fn source_verified(&self,stem:&str)->bool{self.source_verified.contains(stem)&&self.shapes.contains_key(stem)}
    pub(crate) fn len(&self)->usize{self.shapes.len()}
    pub(crate) fn get(&self,stem:&str)->Option<&OwnerTreeSurface>{self.shapes.get(stem)}
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.shapes.values().any(|s|s.signature.iter().any(|p|p.mesh==id))}
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{self.shapes.values().any(|s|s.scene==id)}
    /// Real published instance, not a pending sibling. Existing CPU fixture
    /// keeps its exact capture_ready behavior; this is the stricter native seam.
    pub(crate) fn verify_published(&mut self,world:&World,instance:Entity,stem:&'static str,generation:u64)->Result<PublishedWoodWitness,String>{
        let shape=self.capture_ready(world,instance,stem,generation)?;
        let (signature,witness)=published_witness(world,instance,stem,shape.scene)?;
        if signature!=shape.signature||!witness.still_current(world,stem){return Err("published tree wood differs from the verified shared surface".into());}
        Ok(witness)
    }
}

/// Actual future caller derives this from DecorBodyPose with the verified
/// uniform nature species cap. No generated origin/rotation from collider.
#[derive(Clone,Copy,Debug)]
pub(crate) struct OwnerTreePose {origin:DVec3,x:DVec3,y:DVec3,z:DVec3,scale:f64}
impl OwnerTreePose {
    pub(crate) fn new(origin:DVec3,x:DVec3,y:DVec3,z:DVec3,scale:f64)->Result<Self,String>{
        if !origin.is_finite()||!scale.is_finite()||!(f64::from(0.48_f32)..=f64::from(1.25_f32)).contains(&scale)
            ||[x,y,z].iter().any(|v|!v.is_finite()||(v.length_squared()-1.).abs()>1e-8)
            ||x.dot(y).abs()>1e-8||x.dot(z).abs()>1e-8||y.dot(z).abs()>1e-8||x.cross(y).dot(z)<1.-1e-8{
            return Err("foreign or nonuniform actual tree pose".into());
        }
        Ok(Self{origin,x,y,z,scale})
    }
    fn to_model(self,p:DVec3)->Vec3 {let q=p-self.origin;(DVec3::new(q.dot(self.x),q.dot(self.y),q.dot(self.z))/self.scale).as_vec3()}
}

impl OwnerTreeSurface {
    pub(crate) fn actual_bounds(&self)->Bounds{self.geometry.actual_bounds()}
    pub(crate) fn triangles(&self)->&[Triangle]{&self.geometry.triangles}
    pub(crate) fn sweep_model(&self,s:CapsuleSweep)->SurfaceSweepRead{self.geometry.sweep_surface(s)}
    /// Reuse the one loaded, verified LOD0 woody triangle hierarchy. The
    /// caller's already swept vehicle enclosure is transformed in f64 into
    /// the exact currently published instance, including its uniform scale.
    pub(crate) fn envelope_body(&self,pose:OwnerTreePose,body:BodyTreeBox,remaining:[usize;3])->Result<SurfaceSweepRead,String>{
        if !body.valid(){return Err("invalid actual vehicle enclosure".into());}
        let local=|v:DVec3|DVec3::new(v.dot(pose.x),v.dot(pose.y),v.dot(pose.z));
        let model=BodyTreeBox{center:local(body.center-pose.origin)/pose.scale,
            axes:body.axes.map(local),half:body.half/pose.scale};
        if !model.valid(){return Err("vehicle enclosure outside verified model range".into());}
        Ok(self.geometry.box_surface(model,remaining))
    }
    /// Existing global owner supplies actual previous/next feet and actual
    /// standing/crouched body envelope. The cap axis follows each foot's
    /// radial up, not the nearby tree's radial Y. No broad phantom disc.
    pub(crate) fn sweep_body(&self,pose:OwnerTreePose,from:DVec3,to:DVec3,height_m:f64,radius_m:f64,
        curve_margin_m:f64)->Result<SurfaceSweepRead,String>{
        if !height_m.is_finite()||!radius_m.is_finite()||radius_m<=0.||height_m<2.*radius_m
            ||!curve_margin_m.is_finite()||!(0. ..=BODY_TOLERANCE_M).contains(&curve_margin_m){
            return Err("invalid body envelope or unproved curve margin".into());
        }
        let axis=|foot:DVec3|->Result<[Vec3;2],String>{
            let up=foot.try_normalize().filter(|v|v.is_finite()).ok_or("actual body foot missing radial")?;
            let a=pose.to_model(foot+up*radius_m);let b=pose.to_model(foot+up*(height_m-radius_m));
            if !a.is_finite()||!b.is_finite(){return Err("body points outside model coordinate range".into());}
            Ok([a,b])
        };
        let s=CapsuleSweep{start:axis(from)?,end:axis(to)?,radius:(radius_m/pose.scale) as f32,
            curve_margin:(curve_margin_m/pose.scale) as f32,tolerance:(BODY_TOLERANCE_M/pose.scale) as f32};
        Ok(self.sweep_model(s))
    }
}

#[cfg(test)]
mod original_source_graph_tests{
    use super::*;
    #[test]
    fn source_root_transform_matches_live_identity_holder_without_extra_scene(){
        let mut graph=World::new();
        let root_transform=Transform::from_xyz(0.5,1.25,-0.75).with_rotation(Quat::from_rotation_y(0.25));
        let child_transform=Transform::from_xyz(0.25,0.5,1.0).with_scale(Vec3::splat(1.2));
        let root=graph.spawn(root_transform).id();
        let child=graph.spawn((child_transform,ChildOf(root))).id();
        let source=source_frames(&graph).unwrap();
        assert_eq!(source[&root],root_transform.compute_affine());
        assert_eq!(source[&child],root_transform.compute_affine()*child_transform.compute_affine());
        let holder=graph.spawn(Transform::IDENTITY).id();
        graph.entity_mut(root).insert(ChildOf(holder));
        let live=local_frames(&graph,holder).unwrap();
        assert_eq!(source[&root],live[&root]);
        assert_eq!(source[&child],live[&child]);
    }
    #[test]
    fn source_graph_rejects_missing_actual_transform(){
        let mut graph=World::new();
        let root=graph.spawn(Transform::IDENTITY).id();
        graph.spawn(ChildOf(root));
        assert!(source_frames(&graph).is_err());
    }
}
