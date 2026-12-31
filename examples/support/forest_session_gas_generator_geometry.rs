//! Explicit original gas-generator source/connector witness. This file is
//! a child of the existing native industry scene owner when registered.
//! It prepares no root, paid row, terrain clearance, purchase or work.
use super::{Bounds,Model,PipePiece};
use crate::{global_vegetation_icicles::owner_tree_bank::VerifiedPinnedAsset,
    global_supply::gas_generator::FrozenGasGeneratorTerms,
    native_homebase,preview_streaming_mesh::LocalFrame};
use bevy::{asset::AssetId,diagnostic::FrameCount,gltf::GltfAssetLabel,math::{Affine3A,DVec3},
    mesh::{Mesh,PrimitiveTopology,VertexAttributeValues},prelude::*,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use std::{collections::BTreeSet,path::{Path,PathBuf},sync::Arc};

pub(super) const GENERATOR_PATH:&str="models/supply/gasgenerator.glb";
pub(super) const GENERATOR_BYTES:u64=354184;
pub(super) const GENERATOR_BLOB:&str="4d8b6525841088c7a97a086918f7ccc2dc4b0251";
const MAX_NODES:usize=160;
const MAX_VERTICES:usize=60_000;
const MAX_TRIANGLES:usize=40_000;
const EXPECTED_PRIMITIVES:usize=38;
const EXPECTED_TRIANGLES:usize=12_054;
const MAX_PORT_TRIANGLES:usize=4096;
const EPS:f32=0.002;
const PIPE_INSET_M:f32=0.21; // existing radial manifold physical overlap
const CABLE_INSET_M:f32=0.015; // existing round cable seam overlap
const CABLE_PAD_M:f32=0.055;

#[derive(Clone,Debug,PartialEq)]
struct NodeStamp{
    entity:Entity,name:Option<String>,parent:Option<Entity>,pose:Affine3A,
    visibility:Option<Visibility>,mesh:Option<AssetId<Mesh>>,material:Option<AssetId<StandardMaterial>>,
}
fn pose(w:&World,mut e:Entity)->Option<Affine3A>{
    let mut result=Affine3A::IDENTITY;
    for _ in 0..32{
        if w.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        if let Some(t)=w.get::<Transform>(e){result=t.compute_affine()*result;}
        match w.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return result.is_finite().then_some(result)}
    }
    None
}
fn under(w:&World,mut e:Entity,ancestor:Entity)->bool{
    for _ in 0..32{if e==ancestor{return true;}
        let Some(p)=w.get::<ChildOf>(e)else{return false;};e=p.parent();}
    false
}
fn source_nodes(w:&World)->Option<Vec<NodeStamp>>{
    let mut entities=BTreeSet::new();
    let mut names=w.try_query::<(Entity,&Name)>()?;
    let mut meshes=w.try_query::<(Entity,&Mesh3d)>()?;
    for e in names.iter(w).map(|(e,_)|e).chain(meshes.iter(w).map(|(e,_)|e)){
        entities.insert(e);if entities.len()>MAX_NODES{return None;}
    }
    if entities.is_empty(){return None;}
    entities.into_iter().map(|e|Some(NodeStamp{
        entity:e,name:w.get::<Name>(e).map(|n|n.as_str().to_owned()),
        parent:w.get::<ChildOf>(e).map(|p|p.parent()),pose:pose(w,e)?,
        visibility:w.get::<Visibility>(e).cloned(),
        mesh:w.get::<Mesh3d>(e).map(|m|m.0.id()),
        material:w.get::<MeshMaterial3d<StandardMaterial>>(e).map(|m|m.0.id())
    })).collect()
}
// Equivalent to source_nodes equality without allocating a new sorted
// entity set, String copies or full NodeStamp vector on an ordinary read.
fn source_nodes_match(w:&World,nodes:&[NodeStamp])->bool{
    let Some(mut names)=w.try_query::<(Entity,&Name)>()else{return false;};
    let Some(mut meshes)=w.try_query::<(Entity,&Mesh3d)>()else{return false;};
    let count=names.iter(w).count().checked_add(meshes.iter(w).filter(|(e,_)|w.get::<Name>(*e).is_none()).count());
    count==Some(nodes.len())&&nodes.iter().all(|n|
        (n.name.is_some()||n.mesh.is_some())
        &&w.get::<Name>(n.entity).map(|name|name.as_str())==n.name.as_deref()
        &&w.get::<ChildOf>(n.entity).map(|p|p.parent())==n.parent
        &&pose(w,n.entity)==Some(n.pose)
        &&w.get::<Visibility>(n.entity).cloned()==n.visibility
        &&w.get::<Mesh3d>(n.entity).map(|m|m.0.id())==n.mesh
        &&w.get::<MeshMaterial3d<StandardMaterial>>(n.entity).map(|m|m.0.id())==n.material)
}
fn unique(nodes:&[NodeStamp],name:&str)->Option<Entity>{
    let mut e=nodes.iter().filter(|n|n.name.as_deref()==Some(name)).map(|n|n.entity);
    let first=e.next()?;e.next().is_none().then_some(first)
}
fn anchor(w:&World,nodes:&[NodeStamp],name:&str,ground:Entity,expected:Vec3)->Option<Vec3>{
    let e=unique(nodes,name)?;
    if !under(w,e,ground)||w.get::<Mesh3d>(e).is_some(){return None;}
    let actual=pose(w,e)?.transform_point3(Vec3::ZERO);
    (actual.distance(expected)<EPS).then_some(actual)
}
fn bounds_match(b:Bounds,lo:Vec3,hi:Vec3)->bool{
    b.valid()&&(b.min-lo).abs().max_element()<=EPS&&(b.max-hi).abs().max_element()<=EPS
}
fn add_bounds(dst:&mut Bounds,src:Bounds){dst.add(src.min);dst.add(src.max);}

// The only stored triangles are the two small actual connector meshes.
// A ray is intersected with these real imported triangles, not a header
// cylinder, decorative normal or a guessed connector at the model center.
type Triangle=[Vec3;3];
fn ray_distance(origin:Vec3,dir:Vec3,triangles:&[Triangle])->Option<f32>{
    if !origin.is_finite()||!dir.is_finite()||(dir.length_squared()-1.).abs()>1e-4{return None;}
    let mut nearest=f32::INFINITY;
    for &[a,b,c] in triangles{
        let e1=b-a;let e2=c-a;let p=dir.cross(e2);let det=e1.dot(p);
        if det.abs()<1e-8{continue;}
        let inv=det.recip();let t=origin-a;let u=t.dot(p)*inv;
        if !(-1e-5..=1.00001).contains(&u){continue;}
        let q=t.cross(e1);let v=dir.dot(q)*inv;
        if v< -1e-5||u+v>1.00001{continue;}
        let distance=e2.dot(q)*inv;
        if distance.is_finite()&&distance>1e-5{nearest=nearest.min(distance);}
    }
    nearest.is_finite().then_some(nearest)
}
struct Geometry{
    bounds:Bounds,cabinet:Bounds,gas:Bounds,power:Bounds,internal_feed:Bounds,
    gas_foot:Bounds,gas_valve:Bounds,power_support:Bounds,power_protection:Bounds,
    gas_anchor:Vec3,power_anchor:Vec3,effect:Vec3,status:Entity,
    gas_triangles:Vec<Triangle>,power_triangles:Vec<Triangle>,
    nodes:Vec<NodeStamp>,meshes:BTreeSet<AssetId<Mesh>>,materials:BTreeSet<AssetId<StandardMaterial>>,
}
fn measure(scene:&WorldAsset,server:&AssetServer,meshes:&Assets<Mesh>,materials:&Assets<StandardMaterial>)->Option<Geometry>{
    let w=&scene.world;let nodes=source_nodes(w)?;
    let ground=unique(&nodes,"Ground")?;
    let cabinet=unique(&nodes,"Generator cabinet")?;
    let gas=unique(&nodes,"Gas inlet manifold")?;
    let power=unique(&nodes,"Power outlet boot")?;
    let internal_feed=unique(&nodes,"Contained manifold feed")?;
    let gas_foot=unique(&nodes,"Gas manifold footing")?;
    let gas_valve=unique(&nodes,"Gas inlet valve")?;
    let power_support=unique(&nodes,"Power outlet support")?;
    let power_protection=unique(&nodes,"Power outlet protection")?;
    let status=unique(&nodes,"Generator status face")?;
    if anchor(w,&nodes,"Ground",ground,Vec3::ZERO)?.length()>EPS
        ||!under(w,status,cabinet){return None;}
    let gas_anchor=anchor(w,&nodes,"GasInlet",gas,Vec3::new(-1.68,0.42,0.15))?;
    let power_anchor=anchor(w,&nodes,"PowerOutlet",power,Vec3::new(1.835,0.075,-0.10))?;
    let effect=anchor(w,&nodes,"Effect",cabinet,Vec3::new(0.67,2.347,0.49))?;
    let groups=[cabinet,gas,power,internal_feed,gas_foot,gas_valve,power_support,power_protection];
    if groups.iter().any(|&e|!under(w,e,ground)){return None;}
    let mut bound=Bounds::new();let mut group_bounds=[Bounds::new();8];
    let mut visible_status=false;let mut gas_triangles=Vec::new();let mut power_triangles=Vec::new();
    let mut mesh_ids=BTreeSet::new();let mut mat_ids=BTreeSet::new();
    let mut vertex_count=0usize;let mut triangle_count=0usize;
    for n in nodes.iter().filter(|n|n.mesh.is_some()){
        let mesh_id=n.mesh?;let mat_id=n.material?;
        if !under(w,n.entity,ground)||!mesh_ids.insert(mesh_id)
            ||!native_homebase::roof_asset_path(server,mesh_id,GENERATOR_PATH,|l|l.starts_with("Mesh")&&l.contains("/Primitive"))
            ||!native_homebase::roof_asset_path(server,mat_id,GENERATOR_PATH,|l|l.starts_with("Material")&&l.ends_with("/std"))
            ||materials.get(mat_id).is_none(){return None;}
        mat_ids.insert(mat_id);
        let mesh=meshes.get(mesh_id)?;
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let Ok(VertexAttributeValues::Float32x3(p))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return None;};
        if p.is_empty(){return None;}
        vertex_count=vertex_count.checked_add(p.len())?;if vertex_count>MAX_VERTICES{return None;}
        let mut b=Bounds::new();let mut points=Vec::with_capacity(p.len());
        for v in p{
            let v=n.pose.transform_point3(Vec3::from_array(*v));
            if !v.is_finite(){return None;}points.push(v);b.add(v);
        }
        let count=mesh.indices().map_or(p.len(),|i|i.len());
        if count==0||count%3!=0{return None;}
        triangle_count=triangle_count.checked_add(count/3)?;
        if triangle_count>MAX_TRIANGLES{return None;}
        let mut ix=mesh.indices().map_or_else(||(0..p.len()).collect::<Vec<_>>(),|i|i.iter().collect());
        if ix.len()!=count||ix.iter().any(|&i|i>=points.len()){return None;}
        let group=groups.iter().position(|&e|under(w,n.entity,e));
        if let Some(i)=group{add_bounds(&mut group_bounds[i],b);}
        if under(w,n.entity,status){visible_status=true;}
        add_bounds(&mut bound,b);
        // Keep only actual original port triangles. Other geometry stays
        // in the existing renderer/owner and its conservative envelopes.
        if group==Some(1)||group==Some(2){
            let tris=if group==Some(1){&mut gas_triangles}else{&mut power_triangles};
            if tris.len().checked_add(ix.len()/3)?>MAX_PORT_TRIANGLES{return None;}
            for t in ix.chunks_exact(3){
                let tri=[points[t[0]],points[t[1]],points[t[2]]];
                if (tri[1]-tri[0]).cross(tri[2]-tri[0]).length_squared()>1e-16{tris.push(tri);}
            }
        }
        ix.clear();
    }
    if mesh_ids.len()!=EXPECTED_PRIMITIVES||triangle_count!=EXPECTED_TRIANGLES||!visible_status
        ||group_bounds.iter().any(|b|!b.valid())||gas_triangles.is_empty()||power_triangles.is_empty(){return None;}
    if !bounds_match(bound,Vec3::new(-2.16886,-0.03,-0.841),Vec3::new(1.995,2.347,0.795))
        ||!bounds_match(group_bounds[0],Vec3::new(-1.155,0.21,-0.841),Vec3::new(1.155,2.347,0.795))
        ||!bounds_match(group_bounds[1],Vec3::new(-2.11679,0.28,-0.29),Vec3::new(-1.24321,0.52,0.59))
        ||!bounds_match(group_bounds[2],Vec3::new(1.285,0.015,-0.315),Vec3::new(1.835,0.159,0.115)){return None;}
    // The pinned actual mesh must furnish a radial surface around the
    // real gas anchor and the actual outward electrical boot surface.
    for i in 0..16{
        let a=i as f32*std::f32::consts::TAU/16.;
        let dir=Vec3::new(a.cos(),0.,a.sin());
        if !ray_distance(gas_anchor,dir,&gas_triangles).is_some_and(|r|(0.427..=0.445).contains(&r)){return None;}
    }
    let power_origin=Vec3::new(group_bounds[2].center().x,power_anchor.y,power_anchor.z);
    if !ray_distance(power_origin,Vec3::X,&power_triangles)
        .is_some_and(|t|(power_origin.x+t-power_anchor.x).abs()<=EPS){return None;}
    Some(Geometry{bounds:bound,cabinet:group_bounds[0],gas:group_bounds[1],power:group_bounds[2],
        internal_feed:group_bounds[3],gas_foot:group_bounds[4],gas_valve:group_bounds[5],
        power_support:group_bounds[6],power_protection:group_bounds[7],gas_anchor,power_anchor,effect,status,
        gas_triangles,power_triangles,nodes,meshes:mesh_ids,materials:mat_ids})
}

/// Unregistered explicit-only original source cache. The existing native
/// IndustryModels/presentation owns the sole paid resident and collider;
/// this resource never instantiates its WorldAsset independently.
#[derive(Resource)]
pub(super) struct GeneratorOriginal{
    root:PathBuf,terms:FrozenGasGeneratorTerms,pin:VerifiedPinnedAsset,
    scene:Handle<WorldAsset>,geometry:Option<Geometry>,invalid:bool,generation:Arc<()>,checked_frame:Option<u32>,
}
impl GeneratorOriginal{
    pub(super) fn prepare(server:&AssetServer,root:&Path)->Result<Self,String>{
        let root=root.canonicalize().map_err(|e|e.to_string())?;
        let terms=FrozenGasGeneratorTerms::load(&root)?;
        let pin=VerifiedPinnedAsset::verify(&root,GENERATOR_PATH,GENERATOR_BYTES,GENERATOR_BLOB)?;
        let scene=server.load(GltfAssetLabel::Scene(0).from_asset(GENERATOR_PATH));
        Ok(Self{root,terms,pin,scene,geometry:None,invalid:false,generation:Arc::new(()),checked_frame:None})
    }
    fn invalidate(&mut self){self.invalid=true;self.geometry=None;self.checked_frame=None;}
    pub(super) fn invalid(&self)->bool{self.invalid}
    /// Normal shipping disables file hot reload. The same verified pin
    /// and exact normalized profile therefore need a real boundary read;
    /// do it once in the existing PreUpdate owner rather than in every
    /// dynamic proof/link planner. New placement/ACK/capture reads still
    /// perform their complete direct file and geometry checks.
    pub(super) fn refresh_for_frame(&mut self,world:&World)->Result<bool,String>{
        self.checked_frame=None;
        if self.invalid{return Ok(false);}
        if self.geometry.is_none()&&!self.refresh(world)?{return Ok(false);}
        if !self.pin.unchanged()||FrozenGasGeneratorTerms::load(&self.root).ok()!=Some(self.terms)
            ||!self.graph_current(world){
            self.invalidate();return Err("actual selected generator source changed at native frame boundary".into());
        }
        self.checked_frame=world.get_resource::<FrameCount>().map(|n|n.0);
        Ok(true)
    }
    pub(super) fn pending(&self)->bool{!self.invalid&&self.geometry.is_none()}
    pub(super) fn refresh(&mut self,world:&World)->Result<bool,String>{
        if self.invalid||!self.pin.unchanged(){self.invalidate();return Err("selected original generator source changed".into());}
        let server=world.get_resource::<AssetServer>().ok_or("actual generator AssetServer missing")?;
        if !server.is_loaded_with_dependencies(self.scene.id()){
            if self.geometry.is_some(){self.invalidate();return Err("actual generator source unloaded".into());}
            return Ok(false);
        }
        if !native_homebase::roof_asset_path(server,self.scene.id(),GENERATOR_PATH,|l|l=="Scene0"){
            self.invalidate();return Err("foreign actual generator scene source".into());
        }
        if self.geometry.is_some(){
            if self.current(world){return Ok(true);}
            self.invalidate();return Err("actual selected generator source witness changed".into());
        }
        let candidate=world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(&self.scene))
            .zip(world.get_resource::<Assets<Mesh>>()).zip(world.get_resource::<Assets<StandardMaterial>>())
            .and_then(|((scene,meshes),materials)|measure(scene,server,meshes,materials));
        if candidate.is_none()||!self.pin.unchanged(){self.invalidate();return Err("actual pinned generator import/ports differ".into());}
        self.geometry=candidate;Ok(true)
    }
    fn current(&self,world:&World)->bool{
        !self.invalid&&self.pin.unchanged()&&self.graph_current(world)
    }
    fn graph_current(&self,world:&World)->bool{
        if self.invalid{return false;}
        let Some(g)=self.geometry.as_ref()else{return false;};
        let Some(server)=world.get_resource::<AssetServer>()else{return false;};
        let Some(scene)=world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(&self.scene))else{return false;};
        self.dependencies_current(world,g)
            &&native_homebase::roof_asset_path(server,self.scene.id(),GENERATOR_PATH,|l|l=="Scene0")
            &&g.meshes.iter().all(|id|native_homebase::roof_asset_path(server,*id,GENERATOR_PATH,|l|l.starts_with("Mesh")&&l.contains("/Primitive")))
            &&g.materials.iter().all(|id|native_homebase::roof_asset_path(server,*id,GENERATOR_PATH,|l|l.starts_with("Material")&&l.ends_with("/std")))
            &&source_nodes_match(&scene.world,&g.nodes)
    }
    fn dependencies_current(&self,world:&World,g:&Geometry)->bool{
        let Some(server)=world.get_resource::<AssetServer>()else{return false;};
        let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
        let Some(materials)=world.get_resource::<Assets<StandardMaterial>>()else{return false;};
        server.is_loaded_with_dependencies(self.scene.id())
            &&world.get_resource::<Assets<WorldAsset>>().is_some_and(|a|a.get(&self.scene).is_some())
            &&g.meshes.iter().all(|id|meshes.get(*id).is_some())&&g.materials.iter().all(|id|materials.get(*id).is_some())
    }
    pub(super) fn terms(&self)->FrozenGasGeneratorTerms{self.terms}
    pub(super) fn selected_root_matches(&self,root:&Path)->bool{root==self.root.as_path()||self.pin.matches_root(root)}
    /// The exact already-loaded immutable source is retained between
    /// frames. Asset-event invalidation runs before the existing owner;
    /// full file/graph proof is still required on placement and capture.
    pub(super) fn loaded_current(&self,world:&World,expected:FrozenGasGeneratorTerms)->bool{
        if self.invalid||self.terms!=expected{return false;}
        let checked=world.get_resource::<FrameCount>().is_some_and(|f|Some(f.0)==self.checked_frame);
        // Cheap dynamic source availability: the actual graph was checked
        // at this frame's source boundary, not assumed from the handle.
        // Isolated fixtures without that boundary use the old direct proof.
        if checked{self.geometry.as_ref().is_some_and(|g|self.dependencies_current(world,g))}
        else{self.read_current(world).is_some()}
    }
    pub(super) fn read_loaded(&self,world:&World,root:&Path,expected:FrozenGasGeneratorTerms)->Option<GeneratorRead<'_>>{
        if !self.selected_root_matches(root)||!self.loaded_current(world,expected)||!self.graph_current(world){return None;}
        Some(GeneratorRead{source:self,geometry:self.geometry.as_ref()?})
    }
    pub(super) fn read(&self,world:&World,actual_root:&Path)->Option<GeneratorRead<'_>>{
        self.pin.matches_root(actual_root).then(||self.read_current(world)).flatten()
    }
    // Only physical source/blocker reads use the same prepared immutable
    // root directly. Selection/admission must also compare expected terms.
    pub(super) fn read_current(&self,world:&World)->Option<GeneratorRead<'_>>{
        if FrozenGasGeneratorTerms::load(&self.root).ok()!=Some(self.terms)||!self.current(world){return None;}
        Some(GeneratorRead{source:self,geometry:self.geometry.as_ref()?})
    }
    /// Register only with the explicitly selected actual source; a changed
    /// loaded handle cannot silently replace the immutable measured bank.
    pub(super) fn watch_sources(mut original:ResMut<Self>,server:Res<AssetServer>,
        mut worlds:MessageReader<AssetEvent<WorldAsset>>,mut meshes:MessageReader<AssetEvent<Mesh>>,
        mut materials:MessageReader<AssetEvent<StandardMaterial>>){
        if original.invalid{return;}
        let mut changed=false;
        for ev in worlds.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=original.scene.id()==id||native_homebase::roof_asset_path(&server,id,GENERATOR_PATH,|l|l=="Scene0");}
        for ev in meshes.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=original.geometry.as_ref().is_some_and(|g|g.meshes.contains(&id))
                ||native_homebase::roof_asset_path(&server,id,GENERATOR_PATH,|l|l.starts_with("Mesh")&&l.contains("/Primitive"));}
        for ev in materials.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=original.geometry.as_ref().is_some_and(|g|g.materials.contains(&id))
                ||native_homebase::roof_asset_path(&server,id,GENERATOR_PATH,|l|l.starts_with("Material")&&l.ends_with("/std"));}
        if changed{original.invalidate();}
    }
}

/// Actual source read, not a paid topology or an accepted placement. It
/// can be used to prepare the existing world's sole original scene root.
pub(super) struct GeneratorRead<'a>{source:&'a GeneratorOriginal,geometry:&'a Geometry}
impl<'a> GeneratorRead<'a>{
    pub(super) fn scene(&self)->Handle<WorldAsset>{self.source.scene.clone()}
    pub(super) fn bounds(&self)->Bounds{self.geometry.bounds}
    pub(super) fn effect(&self)->Vec3{self.geometry.effect}
    pub(super) fn status_source(&self)->Entity{self.geometry.status}
    pub(super) fn terms(&self)->FrozenGasGeneratorTerms{self.source.terms}
    pub(super) fn generation(&self)->&Arc<()>{&self.source.generation}
    /// The actual sole resident original import, excluding separately owned
    /// pipe instance subtrees. Source scene entity IDs are never used as
    /// live IDs. Each actual original primitive must have its same immutable
    /// mesh/material and same authored local transform. Optional propagated
    /// pose is required by the real live capture / post-publication proof.
    pub(super) fn matches_instance(&self,world:&World,root:Entity,pipe_roots:&[Entity],propagated:Option<Affine3A>)->bool{
        if !world.get::<WorldAssetRoot>(root).is_some_and(|a|&a.0==&self.source.scene)
            ||!world.get::<WorldInstance>(root).is_some_and(|i|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**i)))
            ||pipe_roots.len()>48||pipe_roots.iter().any(|e|world.get::<ChildOf>(*e).is_none_or(|p|p.parent()!=root)){return false;}
        if let Some(expected)=propagated{
            if world.get::<Visibility>(root)!=Some(&Visibility::Inherited)
                ||world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::VISIBLE)
                ||!world.get::<GlobalTransform>(root).is_some_and(|p|native_homebase::propagated_affine_matches(p.affine(),expected)){return false;}
        }
        let Some(children)=world.get::<Children>(root)else{return false;};
        let mut stack:Vec<_>=children.iter().filter(|e|!pipe_roots.contains(e)).map(|e|(e,Affine3A::IDENTITY)).collect();
        let mut seen=BTreeSet::new();let mut count=0usize;
        while let Some((e,parent))=stack.pop(){
            count+=1;if count>MAX_NODES||stack.len()>MAX_NODES||world.get::<Visibility>(e)==Some(&Visibility::Hidden){return false;}
            let local=world.get::<Transform>(e).map_or(parent,|t|parent*t.compute_affine());
            if !local.is_finite(){return false;}
            if let Some(mesh)=world.get::<Mesh3d>(e){
                let id=mesh.0.id();if !seen.insert(id){return false;}
                let Some(source)=self.geometry.nodes.iter().find(|n|n.mesh==Some(id))else{return false;};
                if world.get::<MeshMaterial3d<StandardMaterial>>(e).map(|m|m.0.id())!=source.material
                    ||!native_homebase::propagated_affine_matches(local,source.pose){return false;}
                if let Some(expected)=propagated{
                    if world.get::<crate::SceneContactTag>(e)!=Some(&crate::SceneContactTag::SolidBlocker)
                        ||world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE)
                        ||!world.get::<GlobalTransform>(e).is_some_and(|p|native_homebase::propagated_affine_matches(p.affine(),expected*local)){return false;}
                }
            }
            if let Some(children)=world.get::<Children>(e){stack.extend(children.iter().map(|e|(e,local)));}
        }
        seen==self.geometry.meshes
    }
    pub(super) fn ports(&self,frame:LocalFrame,gas_ground:DVec3,storage_ground:DVec3)->Option<GeneratorPorts<'a>>{
        if !gas_ground.is_finite()||!storage_ground.is_finite()||gas_ground.distance(storage_ground)<1.||frame.origin_body().distance(gas_ground)<1.
            ||frame.origin_body().distance(storage_ground)<1.{return None;}
        let g=self.geometry;
        let gas=frame.body_to_local(gas_ground).as_vec3();
        let storage=frame.body_to_local(storage_ground).as_vec3();
        let a=(gas-g.gas_anchor)*Vec3::new(1.,0.,1.);let b=(storage-g.power_anchor)*Vec3::new(1.,0.,1.);
        let ga=a.try_normalize()?;let pb=b.try_normalize()?;
        // Explicit outboard approaches. The internal feed and cabinet are
        // not alternative sockets. Fixed authored frame, no fake rotation.
        if ga.x> -0.96||pb.x<0.80||gas.x>=g.bounds.min.x||storage.x<=g.bounds.max.x{return None;}
        let radius=ray_distance(g.gas_anchor,ga,&g.gas_triangles)?;
        if !(0.427..=0.445).contains(&radius){return None;}
        let inlet=g.gas_anchor+ga*(radius-PIPE_INSET_M);
        let origin=Vec3::new(g.power.center().x,g.power_anchor.y,g.power_anchor.z);
        let depth=ray_distance(origin,Vec3::X,&g.power_triangles)?;
        if (origin.x+depth-g.power_anchor.x).abs()>EPS{return None;}
        let outlet=origin+Vec3::X*(depth-CABLE_INSET_M);
        Some(GeneratorPorts{geometry:g,frame,inlet,outlet})
    }
}
/// Real original port endpoints for the two separate existing deterministic
/// pipe and cable builders. Cannot be formed by a raw paid ID or position.
pub(super) struct GeneratorPorts<'a>{geometry:&'a Geometry,frame:LocalFrame,inlet:Vec3,outlet:Vec3}
impl GeneratorPorts<'_>{
    pub(super) fn inlet(&self)->DVec3{self.frame.local_to_body(self.inlet.as_dvec3())}
    pub(super) fn outlet(&self)->DVec3{self.frame.local_to_body(self.outlet.as_dvec3())}
    /// Self-route preflight ONLY for the existing actual imported pipe
    /// pieces and existing grounded cable points. The existing site/route
    /// owner must separately check actual paid endpoint IDs and upstream
    /// connectors, dry terrain/Frost, roads, trees, fleet, occupancy,
    /// station reservations and current source. No independent placement.
    pub(super) fn allows_paths(&self,pipe:&[PipePiece],cable:&[DVec3])->bool{
        if pipe.is_empty()||pipe.len()>48||cable.len()<2||cable.len()>65
            ||cable.iter().any(|p|!p.is_finite())||cable[0].distance(self.outlet())>0.003{return false;}
        let g=self.geometry;
        let mut terminal=0usize;
        for part in pipe{
            if !part.bounds.valid(){return false;}
            let end=part.local.translation+part.local.rotation*Vec3::Y*(part.local.scale.y*0.5);
            let final_pipe=part.model==Model::Pipe&&end.distance(self.inlet)<0.003;
            if final_pipe{terminal+=1;}
            if [g.cabinet,g.internal_feed,g.power,g.power_support,g.power_protection].into_iter().any(|b|part.bounds.overlap(b)){return false;}
            // Only the actual final barrel may enter the real manifold and
            // meet its lower support. No sleeve/saddle through the inlet.
            if part.bounds.overlap(g.bounds){
                if part.model!=Model::Pipe||part.bounds.max.x>g.gas.max.x
                    ||part.bounds.min.z<g.gas_anchor.z-0.33||part.bounds.max.z>g.gas_anchor.z+0.33{return false;}
                if !final_pipe&&(part.bounds.overlap(g.gas)||part.bounds.overlap(g.gas_foot)||part.bounds.overlap(g.gas_valve)){return false;}
            }
        }
        if terminal!=1{return false;}
        for (i,pair) in cable.windows(2).enumerate(){
            let a=self.frame.body_to_local(pair[0]).as_vec3();let b=self.frame.body_to_local(pair[1]).as_vec3();
            let bnd=Bounds{min:a.min(b)-Vec3::splat(CABLE_PAD_M),max:a.max(b)+Vec3::splat(CABLE_PAD_M)};
            if !bnd.valid()||[g.cabinet,g.internal_feed,g.gas,g.gas_foot,g.gas_valve].into_iter().any(|b|bnd.overlap(b))
                ||pipe.iter().any(|p|p.bounds.overlap(bnd)){return false;}
            if bnd.overlap(g.bounds){
                // Stay in the true outward low boot corridor until clear
                // of the model. The two skid rails remain off this corridor.
                if bnd.min.x<g.power.min.x||bnd.min.z<g.power.min.z||bnd.max.z>g.power.max.z
                    ||i!=0&&[g.power,g.power_support,g.power_protection].into_iter().any(|b|bnd.overlap(b)){return false;}
            }
        }
        true
    }
}


#[cfg(test)]
mod cached_source_graph_tests{
    use super::*;
    #[test]
    fn allocation_free_source_graph_read_matches_exact_authored_nodes(){
        let mut world=World::new();
        let mut assets=Assets::<Mesh>::default();
        let mesh=assets.add(Mesh::new(PrimitiveTopology::TriangleList,bevy::asset::RenderAssetUsages::default()));
        let root=world.spawn((Name::new("Ground"),Transform::IDENTITY,Visibility::Inherited)).id();
        let child=world.spawn((Name::new("part"),Mesh3d(mesh),Transform::from_xyz(0.1,0.,0.),Visibility::Inherited,ChildOf(root))).id();
        let nodes=source_nodes(&world).unwrap();
        assert!(source_nodes_match(&world,&nodes));
        world.entity_mut(root).insert(Transform::from_xyz(0.,0.2,0.));
        assert!(!source_nodes_match(&world,&nodes));
        world.entity_mut(root).insert(Transform::IDENTITY);
        assert!(source_nodes_match(&world,&nodes));
        world.entity_mut(child).insert(Name::new("changed"));
        assert!(!source_nodes_match(&world,&nodes));
        world.entity_mut(child).insert(Name::new("part"));
        world.spawn(Name::new("unexpected"));
        assert!(!source_nodes_match(&world,&nodes));
    }
}
