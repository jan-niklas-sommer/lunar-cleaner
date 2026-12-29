//! E255 shared native cloth helper. The owning station must first admit its
//! complete original neutral GLB. This helper never admits a station, changes
//! its structural seal, or registers the authored multi-channel Leben clip.
use super::*;
use bevy::{asset::{Asset,AssetId},gltf::{GltfMaterialName,GltfMeshName},math::Affine3A,
    mesh::VertexAttributeValues,world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_living_nature::{LivingNatureInput,LivingNatureQuality,wind_at};
use std::collections::BTreeSet;

const MAX_DESCENDANTS:usize=4096;
const MAX_PARTS:usize=44;
const PATH_BASE:&str="forest/claude/infrastructure/base/models/homebase_lod0.glb";
const PATH_WORKSHOP_L:&str="forest/claude/infrastructure/workshop/workshop_left_lod0.glb";
const PATH_WORKSHOP_R:&str="forest/claude/infrastructure/workshop/workshop_right_lod0.glb";
const PATH_HANGAR_L:&str="forest/claude/infrastructure/hangar/hangar_left.glb";
const PATH_HANGAR_R:&str="forest/claude/infrastructure/hangar/hangar_right.glb";

#[derive(Clone,Copy)]
struct PrimitiveSpec{mesh:usize,primitive:usize,material:usize,material_name:&'static str,vertices:usize,indices:usize}
struct SegmentSpec{name:String,translation:Vec3,primitives:Vec<PrimitiveSpec>}
struct ChainSpec{mount:&'static str,sign:f32,sock:bool,segments:Vec<SegmentSpec>}
fn primitive(mesh:usize,i:usize,material:usize,name:&'static str,vertices:usize,indices:usize)->PrimitiveSpec{
    PrimitiveSpec{mesh,primitive:i,material,material_name:name,vertices,indices}
}
fn flag(mount:&'static str,name:&str,origin:Vec3,step:f32,mesh:usize,mats:[(usize,&'static str);3])->ChainSpec{
    ChainSpec{mount,sign:step.signum(),sock:false,segments:(0..3).map(|i|SegmentSpec{
        name:format!("{name}_{i}"),translation:if i==0{origin}else{Vec3::new(step,0.,0.)},
        primitives:vec![primitive(mesh+i,0,mats[i].0,mats[i].1,26,48)]
    }).collect()}
}
fn sock(sign:f32)->ChainSpec{
    ChainSpec{mount:"Architektur",sign,sock:true,segments:(0..4).map(|i|{
        let (mat,name)=if i%2==0{(15,"Accent")}else{(8,"Cream")};
        let mut primitives=vec![primitive(44+i,0,mat,name,120,312)];
        if i==0{primitives.push(primitive(44,1,3,"Trim",249,690));}
        SegmentSpec{name:format!("Windsack_{i}"),translation:if i==0{Vec3::new(-18.6*sign,7.8,-4.8)}
            else{Vec3::new(sign*if i==1{0.68}else{0.52},0.,0.)},primitives}
    }).collect()}
}
// Five actually pinned LOD0 original GLB JSON headers. The right yard has
// genuinely mirrored child translations/geometry; never copy left axes.
fn specifications(path:&str)->Option<Vec<ChainSpec>>{
    if path==PATH_BASE{return Some(vec![
        flag("Ground","Wimpel_0",Vec3::new(-5.85,7.26,-7.69),0.45,157,[(17,"Accent_Stoff"),(22,"Cream_Stoff"),(17,"Accent_Stoff")]),
        flag("Ground","Wimpel_1",Vec3::new(5.85,7.26,-7.69),0.45,160,[(23,"Tank_Stoff"),(22,"Cream_Stoff"),(23,"Tank_Stoff")]),
    ]);}
    if matches!(path,PATH_WORKSHOP_L|PATH_WORKSHOP_R){
        let s=if path==PATH_WORKSHOP_L{1.}else{-1.};
        return Some(vec![
            flag("WorkshopAssembly","Wimpel_0",Vec3::new(-6.88*s,15.43,0.),s*1.7/3.,34,[(31,"Mustard_Stoff"),(32,"Cream_Stoff"),(31,"Mustard_Stoff")]),
            flag("WorkshopAssembly","Wimpel_1",Vec3::new(-26.13*s,12.18,6.85),s*1.3/3.,37,[(33,"Accent_Stoff"),(32,"Cream_Stoff"),(33,"Accent_Stoff")]),
        ]);
    }
    if matches!(path,PATH_HANGAR_L|PATH_HANGAR_R){
        let s=if path==PATH_HANGAR_L{1.}else{-1.};
        return Some(vec![sock(s),
            flag("Architektur","Wimpel_0",Vec3::new(-27.62*s,6.18,5.7),s*1.4/3.,48,[(30,"Accent_Stoff"),(31,"Cream_Stoff"),(30,"Accent_Stoff")]),
            flag("Architektur","Wimpel_1",Vec3::new(-20.27*s,6.48,5.7),s*1.4/3.,51,[(32,"Tank_Stoff"),(31,"Cream_Stoff"),(32,"Tank_Stoff")]),
        ]);
    }
    None
}
fn affine_matches(a:Affine3A,b:Affine3A)->bool{
    a.is_finite()&&b.is_finite()&&a.translation.distance_squared(b.translation)<=1e-6
        &&a.matrix3.x_axis.distance(b.matrix3.x_axis)<=1e-4
        &&a.matrix3.y_axis.distance(b.matrix3.y_axis)<=1e-4
        &&a.matrix3.z_axis.distance(b.matrix3.z_axis)<=1e-4
}
fn relative_pose(world:&World,mut e:Entity,root:Entity)->Option<Affine3A>{
    let mut m=Affine3A::IDENTITY;
    for _ in 0..64{
        if e==root{return m.is_finite().then_some(m);}
        if let Some(t)=world.get::<Transform>(e){m=t.compute_affine()*m;}
        e=world.get::<ChildOf>(e)?.parent();
    }None
}
fn exact_asset<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|s|s.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn original_root(world:&World,root:Entity,path:&str)->bool{
    world.get::<SolidSceneRoot>(root).is_some()&&world.get::<ChildOf>(root).is_none()
        &&world.get::<WorldAssetRoot>(root).is_some_and(|a|exact_asset(world,&a.0,path,"Scene0")
            &&world.get_resource::<AssetServer>().is_some_and(|s|s.is_loaded_with_dependencies(a.0.id())))
        &&world.get::<WorldInstance>(root).is_some_and(|instance|world.get_resource::<WorldInstanceSpawner>()
            .is_some_and(|s|s.instance_is_ready(**instance)))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn exact_children(world:&World,e:Entity,expected:&[Entity])->bool{
    world.get::<Children>(e).map_or(expected.is_empty(),|children|children.len()==expected.len()
        &&expected.iter().all(|wanted|children.iter().any(|child|child==*wanted)))
}
fn named_child(world:&World,e:Entity,name:&str)->Option<Entity>{
    let mut found=world.get::<Children>(e)?.iter().filter(|child|world.get::<Name>(*child).is_some_and(|n|n.as_str()==name));
    let first=found.next()?;found.next().is_none().then_some(first)
}
fn named_mount(world:&World,root:Entity,name:&str)->Option<Entity>{
    let mut visited=BTreeSet::new();let mut stack=vec![root];let mut mount=None;
    while let Some(e)=stack.pop(){
        if !visited.insert(e)||visited.len()>MAX_DESCENDANTS{return None;}
        if world.get::<Name>(e).is_some_and(|n|n.as_str()==name){
            if mount.is_some(){return None;}mount=Some(e);
        }
        if let Some(children)=world.get::<Children>(e){
            if visited.len()+stack.len()+children.len()>MAX_DESCENDANTS{return None;}
            stack.extend(children.iter());
        }
    }mount
}
#[derive(Clone,Copy)]
struct Part{entity:Entity,parent:Entity,rest:Transform}
struct ClothPrimitive{part:Part,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,neutral:Affine3A}
struct Segment{joint:Part,last:Transform,name:String,art_name:String,art:Part,primitives:Vec<ClothPrimitive>}
struct Chain{mount:Entity,mount_pose:Affine3A,sign:f32,sock:bool,segments:Vec<Segment>}
/// One owned, exact originally admitted live scene. No mesh/asset copies.
/// Only this owner's committed dynamic pose can satisfy its exception to the
/// original immutable neutral transform table.
pub(crate) struct StationCloth{root:Entity,path:String,chains:Vec<Chain>}
fn part(world:&World,e:Entity,parent:Entity)->Option<Part>{
    let rest=*world.get::<Transform>(e)?;
    (world.get::<ChildOf>(e)?.parent()==parent&&rest.compute_affine().is_finite()&&visible(world,e))
        .then_some(Part{entity:e,parent,rest})
}
fn part_current(world:&World,p:Part,expected:Transform)->bool{
    world.get::<ChildOf>(p.entity).is_some_and(|parent|parent.parent()==p.parent)
        &&world.get::<Transform>(p.entity)==Some(&expected)&&visible(world,p.entity)
}
fn primitive_current(world:&World,p:&ClothPrimitive)->bool{
    world.get::<Mesh3d>(p.part.entity).is_some_and(|m|m.0.id()==p.mesh)
        &&world.get::<MeshMaterial3d<StandardMaterial>>(p.part.entity).is_some_and(|m|m.0.id()==p.material)
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(p.mesh).is_some())
        &&world.get_resource::<Assets<StandardMaterial>>().is_some_and(|a|a.get(p.material).is_some())
        &&world.get::<SceneContactTag>(p.part.entity)==Some(&SceneContactTag::SolidBlocker)
}
fn match_primitive(world:&World,e:Entity,path:&str,art_name:&str,spec:PrimitiveSpec)->Option<(AssetId<Mesh>,AssetId<StandardMaterial>)>{
    let mesh=&world.get::<Mesh3d>(e)?.0;let material=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
    if !exact_asset(world,mesh,path,&format!("Mesh{}/Primitive{}",spec.mesh,spec.primitive))
        ||!exact_asset(world,material,path,&format!("Material{}/std",spec.material))
        ||world.get::<GltfMeshName>(e).is_none_or(|n|n.0.as_str()!=art_name)
        ||world.get::<GltfMaterialName>(e).is_none_or(|n|n.0.as_str()!=spec.material_name)
        ||world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker){return None;}
    let m=world.get_resource::<Assets<Mesh>>()?.get(mesh.id())?;
    let VertexAttributeValues::Float32x3(positions)=m.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?else{return None;};
    if m.primitive_topology()!=bevy::mesh::PrimitiveTopology::TriangleList
        ||positions.len()!=spec.vertices||m.try_indices().ok()?.len()!=spec.indices
        ||world.get_resource::<Assets<StandardMaterial>>()?.get(material.id()).is_none(){return None;}
    Some((mesh.id(),material.id()))
}
impl StationCloth {
    /// Called only AFTER the owner's full original one-to-one neutral scene
    /// proof. The callback must match its actual stored neutral sealed
    /// primitive (entity, shared exact source handles, unchanged affine).
    /// Failed optional cloth admission leaves the approved original static.
    pub(crate) fn bind(world:&World,root:Entity,path:&str,root_pose:Affine3A,
        mut sealed:impl FnMut(Entity,AssetId<Mesh>,AssetId<StandardMaterial>,Affine3A)->bool)->Option<Self>{
        let specs=specifications(path)?;
        if !original_root(world,root,path)||!visible(world,root)
            ||!world.get::<GlobalTransform>(root).is_some_and(|g|affine_matches(g.affine(),root_pose)){return None;}
        let mut chains=Vec::new();let mut owned=BTreeSet::new();
        for spec in specs{
            let mount=named_mount(world,root,spec.mount)?;
            let mount_pose=relative_pose(world,mount,root)?;
            let mut parent=mount;let mut neutral=mount_pose;let mut segments=Vec::new();
            for (i,s) in spec.segments.iter().enumerate(){
                let e=named_child(world,parent,&s.name)?;
                let joint=part(world,e,parent)?;
                if joint.rest.translation.distance_squared(s.translation)>1e-8||joint.rest.rotation!=Quat::IDENTITY
                    ||joint.rest.scale!=Vec3::ONE||world.get::<Mesh3d>(e).is_some()||!owned.insert(e){return None;}
                neutral*=joint.rest.compute_affine();
                let art_name=format!("Art / {}",s.name);
                let art_entity=named_child(world,e,&art_name)?;
                let art=part(world,art_entity,e)?;
                if art.rest!=Transform::IDENTITY||!owned.insert(art_entity){return None;}
                let mut expected=vec![art_entity];
                if let Some(next)=spec.segments.get(i+1){expected.push(named_child(world,e,&next.name)?);}
                if !exact_children(world,e,&expected){return None;}
                let children:Vec<Entity>=world.get::<Children>(art_entity).map(|c|c.iter().collect()).unwrap_or_default();
                if world.get::<Mesh3d>(art_entity).is_some()||children.len()!=s.primitives.len(){return None;}
                let mut primitives=Vec::new();let mut used=BTreeSet::new();
                // Bevy GLTF 0.20.1 materializes the Art node with one direct
                // child per primitive. No arbitrary extra descendants.
                for wanted in &s.primitives{
                    let mut matching=children.iter().filter_map(|&candidate|match_primitive(world,candidate,path,&art_name,*wanted)
                        .map(|(mesh,material)|(candidate,mesh,material)));
                    let (mesh_entity,mesh,material)=matching.next()?;
                    if matching.next().is_some()||!used.insert(mesh_entity)||!owned.insert(mesh_entity)
                        ||!exact_children(world,mesh_entity,&[]){return None;}
                    let primitive_part=part(world,mesh_entity,art_entity)?;
                    if primitive_part.rest!=Transform::IDENTITY{return None;}
                    let pose=neutral*art.rest.compute_affine()*primitive_part.rest.compute_affine();
                    if !sealed(mesh_entity,mesh,material,pose)
                        ||!world.get::<GlobalTransform>(mesh_entity).is_some_and(|g|affine_matches(g.affine(),root_pose*pose)){
                        return None;
                    }
                    primitives.push(ClothPrimitive{part:primitive_part,mesh,material,neutral:pose});
                }
                if owned.len()>MAX_PARTS{return None;}
                segments.push(Segment{joint,last:joint.rest,name:s.name.clone(),art_name,art,primitives});
                parent=e;
            }
            chains.push(Chain{mount,mount_pose,sign:spec.sign,sock:spec.sock,segments});
        }
        let candidate=Self{root,path:path.to_string(),chains};
        candidate.verify_all(world,root).then_some(candidate)
    }
    fn chain_current(&self,world:&World,root:Entity,chain:&Chain)->bool{
        if !relative_pose(world,chain.mount,root).is_some_and(|m|affine_matches(m,chain.mount_pose)){return false;}
        for(i,s)in chain.segments.iter().enumerate(){
            let joint_children=if let Some(next)=chain.segments.get(i+1){
                exact_children(world,s.joint.entity,&[s.art.entity,next.joint.entity])
            }else{exact_children(world,s.joint.entity,&[s.art.entity])};
            let art_children=world.get::<Children>(s.art.entity).is_some_and(|children|children.len()==s.primitives.len()
                &&s.primitives.iter().all(|p|children.iter().any(|e|e==p.part.entity)));
            if world.get::<Name>(s.joint.entity).is_none_or(|n|n.as_str()!=s.name.as_str())
                ||world.get::<Name>(s.art.entity).is_none_or(|n|n.as_str()!=s.art_name.as_str())
                ||!part_current(world,s.joint,s.last)||!part_current(world,s.art,s.art.rest)||!joint_children||!art_children
                ||!s.primitives.iter().all(|p|part_current(world,p.part,p.part.rest)&&primitive_current(world,p)
                    &&exact_children(world,p.part.entity,&[])){return false;}
        }true
    }
    fn verify_all(&self,world:&World,root:Entity)->bool{
        root==self.root&&original_root(world,root,&self.path)&&visible(world,root)
            &&self.chains.iter().all(|c|self.chain_current(world,root,c))
    }
    /// Owner's structural/path proof calls this ONLY for one original sealed
    /// live mesh. None means ordinary untouched original neutral check still
    /// required. Some means exact neutral seal retained and independent
    /// owner-computed current pose; never accept an arbitrary actual affine.
    pub(crate) fn expected_pose(&self,world:&World,root:Entity,entity:Entity,
        neutral_seal:Affine3A)->Result<Option<Affine3A>,String>{
        for chain in &self.chains{
            if !chain.segments.iter().any(|s|s.primitives.iter().any(|p|p.part.entity==entity)){continue;}
            if root!=self.root||!self.chain_current(world,root,chain){return Err("actual cloth hierarchy/local owner pose changed".into());}
            let mut dynamic=chain.mount_pose;
            for segment in &chain.segments{
                dynamic*=segment.last.compute_affine();
                if let Some(p)=segment.primitives.iter().find(|p|p.part.entity==entity){
                    if !affine_matches(p.neutral,neutral_seal){return Err("actual cloth original neutral seal changed".into());}
                    let expected=dynamic*segment.art.rest.compute_affine()*p.part.rest.compute_affine();
                    if !relative_pose(world,entity,root).is_some_and(|current|affine_matches(current,expected)){
                        return Err("actual cloth current local pose differs from computed owner pose".into());
                    }
                    return Ok(Some(expected));
                }
            }
        }Ok(None)
    }
    /// Actual current original hierarchy/meshes and root propagation must
    /// still agree. All proposed LOCAL and GLOBAL transforms, including the
    /// real ray/contact meshes, are preflighted before any mutation.
    /// No current scene/time input = original neutral rest; caller may hold
    /// rendering closed during rebase/loading until root is actually current.
    pub(crate) fn drive(&mut self,world:&mut World,root:Entity,root_pose:Affine3A,
        input:Option<(u64,&LivingNatureInput<'_>)>)->Result<bool,String>{
        if !self.verify_all(world,root){return Err("actual original cloth source lost".into());}
        if !world.get::<Transform>(root).is_some_and(|t|affine_matches(t.compute_affine(),root_pose))
            ||!world.get::<GlobalTransform>(root).is_some_and(|g|affine_matches(g.affine(),root_pose)){return Ok(false);}
        let mut proposed=Vec::with_capacity(MAX_PARTS);
        let mut last=Vec::with_capacity(self.chains.len());
        for chain in &self.chains{
            let mount_global=root_pose*chain.mount_pose;
            if !world.get::<GlobalTransform>(chain.mount).is_some_and(|g|affine_matches(g.affine(),mount_global)){return Ok(false);}
            let mut old=mount_global;let mut next=mount_global;let mut local_rotations=Vec::with_capacity(chain.segments.len());
            let phase_input=input.filter(|(_,i)|!i.reduced_motion&&i.visual_time_s.is_finite()&&i.visual_time_s>=0.
                &&i.wind_body_mps.is_finite()&&!matches!(i.quality,LivingNatureQuality::Disabled|LivingNatureQuality::Low));
            let (wind,phase,near)=if let Some((seed,i))=phase_input{
                let base=chain.segments.first().ok_or("actual original cloth empty chain")?;
                let anchor=i.frame.local_to_body(mount_global.transform_point3(base.joint.rest.translation).as_dvec3());
                let wind=wind_at(seed,anchor,i);
                let inverse=mount_global.inverse();
                if !inverse.is_finite(){return Ok(false);}
                let w=inverse.transform_vector3(i.frame.vector_to_local(wind).as_vec3());
                let phase=(anchor.dot(DVec3::new(0.071,0.053,-0.063))+i.visual_time_s*2.7).rem_euclid(std::f64::consts::TAU);
                let distance=anchor.distance(i.observer_body);
                if !distance.is_finite(){return Ok(false);}
                let near=((64.-distance)/16.).clamp(0.,1.)as f32;
                (w,phase as f32,near*near*(3.-2.*near))
            }else{(Vec3::ZERO,0.,0.)};
            let speed=wind.length();if !speed.is_finite(){return Ok(false);}
            let strength=(speed/8.).clamp(0.,1.)*near;
            let yaw=(-wind.z*chain.sign).atan2(wind.x*chain.sign).clamp(-0.49,0.49);
            for (i,s) in chain.segments.iter().enumerate(){
                let rest=s.joint.rest;let mut wanted=rest;
                if phase_input.is_some()&&strength>1e-4{
                    let ripple=(phase-i as f32*1.05).sin();
                    let a=if i==0{strength*(yaw+0.065*ripple).clamp(-0.49,0.49)}
                        else{strength*(if chain.sock{0.055+0.015*i as f32}else{0.11+0.052*i as f32})*ripple};
                    // The authored windsock's first segment carries the
                    // pole-mounted actual rigid ring and struts. Root only
                    // swivels around its pivot. Flexible suffix slopes down.
                    let b=if chain.sock&&i>0{-chain.sign*strength*(0.075+0.045*ripple)}else{0.};
                    wanted.rotation=Quat::from_rotation_y(a)*Quat::from_rotation_z(b)*rest.rotation;
                }
                old*=s.last.compute_affine();next*=wanted.compute_affine();
                let mut stage=|p:Part,local:Option<Transform>,old_pose:Affine3A,next_pose:Affine3A|->bool{
                    if !next_pose.is_finite()||!world.get::<GlobalTransform>(p.entity).is_some_and(|g|affine_matches(g.affine(),old_pose)){
                        return false;}
                    proposed.push((p.entity,local,next_pose));true
                };
                if !stage(s.joint,Some(wanted),old,next){return Ok(false);}
                let old_art=old*s.art.rest.compute_affine();let next_art=next*s.art.rest.compute_affine();
                if !stage(s.art,None,old_art,next_art){return Ok(false);}
                for p in &s.primitives{
                    if !stage(p.part,None,old_art*p.part.rest.compute_affine(),next_art*p.part.rest.compute_affine()){return Ok(false);}
                }
                local_rotations.push(wanted);
            }
            last.push(local_rotations);
        }
        if proposed.len()>MAX_PARTS{return Err("actual original cloth publication budget exceeded".into());}
        // Every entity was exclusively preflighted. No source geometry,
        // material, tag, visibility, collider or actual support mutation.
        for (entity,local,global) in proposed{
            let mut e=world.entity_mut(entity);
            if let Some(local)=local{e.get_mut::<Transform>().ok_or("cloth local pose disappeared")?.set_if_neq(local);}
            e.get_mut::<GlobalTransform>().ok_or("cloth propagated pose disappeared")?.set_if_neq(GlobalTransform::from(global));
        }
        for(chain,poses)in self.chains.iter_mut().zip(last){
            for(s,p)in chain.segments.iter_mut().zip(poses){s.last=p;}
        }
        Ok(true)
    }
}
