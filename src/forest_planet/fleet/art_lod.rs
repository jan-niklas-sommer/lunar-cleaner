//! E256 selected HD Solo original scene handover. Never expose an asset request
//! as a rig. One canonical chassis plus at most one hidden authored candidate;
//! the existing mechanical pose and joint Motion are the only pose owners.
use super::*;
use bevy::{asset::AssetId,mesh::VertexAttributeValues,
    world_serialization::{InstanceId,WorldAsset,WorldInstance,WorldInstanceSpawner}};
use std::collections::BTreeSet;
#[path="art_lod_fade.rs"]
pub(in crate::fleet) mod fade;

// Header inventory of the exact 15 VerifiedHdFleetModelBank source GLBs.
// Each has one authored scene root, no embedded camera/light/animation, and
// one Bevy scene wrapper in addition to the nodes and primitive children.
const NODES:[usize;5]=[16,14,27,23,6];
const PRIMITIVES:[[usize;3];5]=[[42,38,26],[39,39,29],[69,61,50],[57,56,42],[22,21,21]];
const MAX_NODES:usize=128;
const NEAR_MARGIN:f64=4.;
const FAR_MARGIN:f64=8.;

#[derive(Component,Clone,Copy,PartialEq,Eq)]
struct OwnedArt{world:replica::WorldIdentity,tier:usize,lod:u8}
#[derive(Component,Default)]
struct PendingRig{rejected:bool}
#[derive(Clone,Copy)]
struct NodeSeal{entity:Entity,parent:Entity,mesh:Option<(AssetId<Mesh>,AssetId<StandardMaterial>)>}
struct Seal{instance:InstanceId,scene:AssetId<WorldAsset>,nodes:Vec<NodeSeal>}
#[derive(Component)]
struct ActiveRigSeal(Seal);
/// Only the verified hidden original is admitted to the SAME local joint
/// system. This marker is not a Rig, actual collider, seat or audio source.
#[derive(Component)]
pub(in crate::fleet) struct ReadyPendingRig(Seal);

fn choose_lod(distance:f64,seated:bool,prior:Option<u8>)->Option<u8>{
    if !distance.is_finite()||distance<0.{return None;}
    if seated{return Some(0);}
    Some(match prior{
        Some(0) if distance<=DECOR_RECENTER+NEAR_MARGIN=>0,
        Some(0) if distance>DECOR_RADIUS+FAR_MARGIN=>2,
        Some(0)=>1,
        Some(1) if distance<DECOR_RECENTER-NEAR_MARGIN=>0,
        Some(1) if distance>DECOR_RADIUS+FAR_MARGIN=>2,
        Some(1)=>1,
        Some(2) if distance>=DECOR_RADIUS-FAR_MARGIN=>2,
        Some(2) if distance<DECOR_RECENTER-NEAR_MARGIN=>0,
        Some(2)=>1,
        _ if distance<DECOR_RECENTER=>0,
        _ if distance<DECOR_RADIUS=>1,
        _=>2,
    })
}
struct Read{world:replica::WorldIdentity,tier:usize,pose:Transform,distance:f64,seated:bool}
fn current(world:&World)->Option<Read>{
    let fleet=world.get_resource::<Fleet>()?;
    let identity=fleet.hd_wood_world()?;
    let tier=fleet.wood_pose_key()?.0;
    let _=crate::native_fleet::hd_art_source(world,fleet,tier,0,false)?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let view=world.get_resource::<WorldView>()?;
    let time=world.get_resource::<Time>()?;
    let pose=fleet.native_model_pose(view,pilot.frame,play.bridge.surface()?,time.elapsed_secs())?;
    let distance=arc(fleet.dir,pilot.dir);
    if !pose.compute_affine().is_finite()||!pilot.dir.is_normalized()||!distance.is_finite(){return None;}
    Some(Read{world:identity,tier,pose,distance,seated:fleet.seated()})
}
fn source(world:&World,key:OwnedArt,stamp:bool)->Option<WorldAssetRoot>{
    let fleet=world.get_resource::<Fleet>()?;
    if fleet.hd_wood_world()!=Some(key.world){return None;}
    crate::native_fleet::hd_art_source(world,fleet,key.tier,key.lod,stamp)
}
fn roots(world:&World)->Vec<(Entity,OwnedArt)>{
    let Some(mut q)=world.try_query::<(Entity,&OwnedArt)>()else{return Vec::new();};
    q.iter(world).map(|(e,k)|(e,*k)).collect()
}
fn drop_root(world:&mut World,root:Entity){let _=world.despawn(root);}
// Do not mark the entire published rig transform tree dirty while parked.
// This compares the exact sampled pose, not a threshold: animated/moving
// vehicles, a body-frame rebase, and any changed joint authority still update.
fn set_root_pose(world:&mut World, root:Entity, pose:Transform) {
    if world.get::<Transform>(root)!=Some(&pose) {
        world.entity_mut(root).insert(pose);
    }
}
pub(in crate::fleet) fn clear(world:&mut World){
    fade::clear(world);
    for (e,_) in roots(world){drop_root(world,e);}
}
// All Rig roots belong to the same local Fleet, never the Guest remote actor.
fn remove_stale_local(world:&mut World,keep:Option<Entity>){
    let rows=world.try_query_filtered::<Entity,With<Rig>>().map(|mut q|q.iter(world).collect::<Vec<_>>()).unwrap_or_default();
    for root in rows{if Some(root)!=keep{drop_root(world,root);}}
}
fn same_owner(key:OwnedArt,read:&Read)->bool{key.world==read.world&&key.tier==read.tier&&key.lod<3}
fn expected(key:OwnedArt)->Option<(usize,usize)>{
    let primitives=*PRIMITIVES.get(key.tier)?.get(usize::from(key.lod))?;
    let nodes=1+*NODES.get(key.tier)?+primitives;
    (nodes<=MAX_NODES).then_some((nodes,primitives))
}
fn mesh_material(world:&World,e:Entity)->Option<Option<(AssetId<Mesh>,AssetId<StandardMaterial>)>>{
    match (world.get::<Mesh3d>(e),world.get::<MeshMaterial3d<StandardMaterial>>(e)){
        (None,None)=>Some(None),
        (Some(m),Some(a))=>Some(Some((m.0.id(),a.0.id()))),
        _=>None,
    }
}
fn neutral_node(world:&World,e:Entity)->bool{
    world.get::<Transform>(e).is_some_and(|t|t.compute_affine().is_finite())
        &&world.get::<Visibility>(e).is_none_or(|v|*v==Visibility::Inherited)
        &&world.get::<Camera>(e).is_none()&&world.get::<Camera3d>(e).is_none()
        &&world.get::<PointLight>(e).is_none()&&world.get::<SpotLight>(e).is_none()&&world.get::<DirectionalLight>(e).is_none()
        &&world.get::<WorldAssetRoot>(e).is_none()&&world.get::<WorldInstance>(e).is_none()
}
fn exact_primitive(world:&World,path:&str,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>)->Option<()> {
    let server=world.get_resource::<AssetServer>()?;
    let p=server.get_path(mesh)?;let a=server.get_path(material)?;
    if p.path()!=Path::new(path)||a.path()!=Path::new(path)||p.source().as_str().is_some()||a.source().as_str().is_some(){return None;}
    let (m,n)=p.label()?.strip_prefix("Mesh")?.split_once("/Primitive")?;
    let _:usize=m.parse().ok()?;let _:usize=n.parse().ok()?;
    let _:usize=a.label()?.strip_prefix("Material")?.strip_suffix("/std")?.parse().ok()?;
    let data=world.get_resource::<Assets<Mesh>>()?.get(mesh)?;
    if data.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
    let VertexAttributeValues::Float32x3(vertices)=data.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?else{return None;};
    let count=data.try_indices_option().ok()?.map_or(vertices.len(),|i|i.len());
    if vertices.is_empty()||count==0||count%3!=0{return None;}
    world.get_resource::<Assets<StandardMaterial>>()?.get(material)?;
    Some(())
}
/// Verify the source scene before a hidden instance can even be requested.
/// No camera/light, explicit child visibility, incomplete primitive or extra
/// source node may sneak around the pending parent's hidden state.
fn original_shape(world:&World,key:OwnedArt,asset:&WorldAssetRoot)->Option<Entity>{
    let (expected_nodes,expected_primitives)=expected(key)?;
    let path=model_path(key.tier,key.lod);
    let original=&world.get_resource::<Assets<WorldAsset>>()?.get(&asset.0)?.world;
    let mut query=original.try_query_filtered::<Entity,Without<bevy::ecs::resource::IsResource>>()?;
    let mut root=None;let mut nodes=0;let mut primitives=0;
    for entity in query.iter(original){
        nodes+=1;if nodes>expected_nodes||!neutral_node(original,entity){return None;}
        if original.get::<ChildOf>(entity).is_none(){if root.replace(entity).is_some(){return None;}}
        if let Some((mesh,material))=mesh_material(original,entity)?{
            primitives+=1;if primitives>expected_primitives{return None;}
            exact_primitive(world,&path,mesh,material)?;
        }
    }
    (nodes==expected_nodes&&primitives==expected_primitives).then_some(root?)
}
fn same_neutral_node(s:&World,a:Entity,w:&World,b:Entity)->bool{
    neutral_node(w,b)&&s.get::<Name>(a).map(Name::as_str)==w.get::<Name>(b).map(Name::as_str)
        &&s.get::<Transform>(a)==w.get::<Transform>(b)
        // Standalone glTF scene worlds do not register the main-world
        // Mesh3d required Visibility. Absent source means the authored default,
        // but the concrete instantiated child must actually be Inherited.
        &&w.get::<Visibility>(b)==Some(&s.get::<Visibility>(a).copied().unwrap_or(Visibility::Inherited))
        &&mesh_material(s,a)==mesh_material(w,b)
}
fn children(world:&World,e:Entity)->Vec<Entity>{world.get::<Children>(e).map(|c|c.iter().collect()).unwrap_or_default()}
/// Match exact loaded source nodes against the concrete WorldInstance's
/// mapped entities. The siblings need not retain spawn order. Every original
/// mesh/material handle and parent/neutral transform is checked one-to-one.
fn seal_pending(world:&World,root:Entity,key:OwnedArt,asset:&WorldAssetRoot,instance:InstanceId)->Option<Seal>{
    if world.get::<Visibility>(root)!=Some(&Visibility::Hidden)||world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::HIDDEN)
        ||world.get::<Rig>(root).is_some()||world.get::<SolidSceneRoot>(root).is_some(){return None;}
    let source_root=original_shape(world,key,asset)?;
    let original=&world.get_resource::<Assets<WorldAsset>>()?.get(&asset.0)?.world;
    let spawner=world.get_resource::<WorldInstanceSpawner>()?;
    let instance_entities:BTreeSet<_>=spawner.iter_instance_entities(instance).take(MAX_NODES+1).collect();
    let (count,primitives)=expected(key)?;
    if instance_entities.len()!=count{return None;}
    let live_roots=children(world,root);
    if live_roots.len()!=1{return None;}
    let mut stack=vec![(source_root,live_roots[0],root)];
    let mut seen=BTreeSet::new();let mut rows=Vec::with_capacity(count);let mut mesh_count=0;
    while let Some((a,b,parent))=stack.pop(){
        if rows.len()>=count||!instance_entities.contains(&b)||!seen.insert(b)||!same_neutral_node(original,a,world,b)
            ||world.get::<ChildOf>(b).map(ChildOf::parent)!=Some(parent)
            ||world.get::<InheritedVisibility>(b)!=Some(&InheritedVisibility::HIDDEN)
            ||world.get::<GlobalTransform>(b).is_none_or(|t|!t.affine().is_finite())
            ||world.get::<SceneContactTag>(b).is_some(){return None;}
        let mesh=mesh_material(world,b)?;if mesh.is_some(){mesh_count+=1;}
        rows.push(NodeSeal{entity:b,parent,mesh});
        let from=children(original,a);let to=children(world,b);
        if from.len()!=to.len()||rows.len()+stack.len()+from.len()>count{return None;}
        let mut used=BTreeSet::new();
        for child in from{
            let mut matching=to.iter().copied().filter(|e|!used.contains(e)&&same_neutral_node(original,child,world,*e));
            let live=matching.next()?;if matching.next().is_some(){return None;}drop(matching);
            used.insert(live);stack.push((child,live,b));
        }
    }
    if seen!=instance_entities||mesh_count!=primitives||rows.len()!=count{return None;}
    Some(Seal{instance,scene:asset.0.id(),nodes:rows})
}
fn root_source_current(world:&World,root:Entity,asset:&WorldAssetRoot)->bool{
    world.get::<ChildOf>(root).is_none()&&world.get::<WorldAssetRoot>(root).is_some_and(|r|r.0.id()==asset.0.id())
        &&world.get::<Transform>(root).is_some_and(|t|t.compute_affine().is_finite())
}
/// After the existing joint sample, the exact source hierarchy and original
/// mesh handles must still be intact. Canonical dry-wear material variants are
/// allowed only on the already published root; pending never accepts one.
fn seal_current(world:&World,root:Entity,key:OwnedArt,asset:&WorldAssetRoot,seal:&Seal,pending:bool)->bool{
    let Some((count,_))=expected(key)else{return false;};
    let Some(spawner)=world.get_resource::<WorldInstanceSpawner>()else{return false;};
    if seal.scene!=asset.0.id()||seal.nodes.len()!=count||!root_source_current(world,root,asset)
        ||world.get::<WorldInstance>(root).is_none_or(|id|**id!=seal.instance)||!spawner.instance_is_ready(seal.instance)
        ||world.get::<Visibility>(root)!=Some(&if pending{Visibility::Hidden}else{Visibility::Inherited}){return false;}
    if pending&&(world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::HIDDEN)
        ||world.get::<Rig>(root).is_some()||world.get::<SolidSceneRoot>(root).is_some()){return false;}
    if !pending&&(world.get::<Rig>(root).is_none_or(|r|r.0!=key.tier||r.1!=key.lod)
        ||world.get::<SolidSceneRoot>(root).is_none()){return false;}
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
    let Some(materials)=world.get_resource::<Assets<StandardMaterial>>()else{return false;};
    seal.nodes.iter().all(|row|{
        let e=row.entity;
        if world.get::<ChildOf>(e).map(ChildOf::parent)!=Some(row.parent)||!neutral_node(world,e)
            ||world.get::<Visibility>(e)!=Some(&Visibility::Inherited)
            ||world.get::<GlobalTransform>(e).is_none_or(|t|!t.affine().is_finite())
            ||pending&&world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::HIDDEN){return false;}
        match row.mesh{
            None=>mesh_material(world,e)==Some(None),
            Some((mesh,original))=>world.get::<Mesh3d>(e).is_some_and(|m|m.0.id()==mesh)
                &&meshes.get(mesh).is_some()&&materials.get(original).is_some()
                &&if pending{mesh_material(world,e)==Some(Some((mesh,original)))&&world.get::<SceneContactTag>(e).is_none()}
                  else{matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::Ignore))
                      &&crate::native_visuals::fleet_original_material_current(world,root,key.tier,key.lod,e,mesh,original)},
        }
    })
}
fn active(world:&World,root:Entity,key:OwnedArt)->bool{
    let Some(asset)=source(world,key,false)else{return false;};
    world.get::<PendingRig>(root).is_none()&&world.get::<ActiveRigSeal>(root).is_some_and(|seal|seal_current(world,root,key,&asset,&seal.0,false))
}

/// First half of the same original Fleet art schedule. Preserve the actual
/// old chassis on a same-owner LOD request. Only an exact, complete hidden
/// scene receives ReadyPendingRig and can share the next real joint sample.
pub(in crate::fleet) fn prepare(world:&mut World){
    if world.get_resource::<Fleet>().and_then(Fleet::hd_wood_world).is_none(){clear(world);return;}
    let Some(read)=current(world)else{clear(world);remove_stale_local(world,None);return;};
    fade::early(world,&read);
    let mut canonical=None;let mut pendings=Vec::new();
    for (root,key) in roots(world){
        if !same_owner(key,&read){drop_root(world,root);continue;}
        if world.get::<fade::RetiredRig>(root).is_some(){continue;}
        if world.get::<PendingRig>(root).is_some(){pendings.push((root,key));}
        else if active(world,root,key){
            if canonical.is_some(){clear(world);remove_stale_local(world,None);return;}
            canonical=Some((root,key));
        }else{drop_root(world,root);}
    }
    fade::retain_only(world,canonical.map(|v|v.0));
    remove_stale_local(world,canonical.map(|v|v.0));
    if let Some((root,_))=canonical{set_root_pose(world,root,read.pose);}
    let Some(lod)=choose_lod(read.distance,read.seated,canonical.map(|v|v.1.lod))else{return;};
    let want=OwnedArt{world:read.world,tier:read.tier,lod};
    let mut pending=None;
    for (root,key) in pendings{
        if canonical.is_some_and(|v|v.1==want)||key!=want||pending.is_some()||world.get::<ReadyPendingRig>(root).is_some(){drop_root(world,root);}
        else{pending=Some(root);}
    }
    if canonical.is_some_and(|v|v.1==want){return;}
    // A third requested LOD never coexists with a previous retained visual.
    fade::clear(world);
    let Some(asset)=source(world,want,pending.is_none())else{if let Some(root)=pending{drop_root(world,root);}return;};
    let Some(root)=pending else{
        if original_shape(world,want,&asset).is_some(){
            world.spawn((Name::new("Hidden original Fleet LOD candidate"),want,PendingRig::default(),asset,read.pose,Visibility::Hidden));
        }
        return;
    };
    if !root_source_current(world,root,&asset)||world.get::<Visibility>(root)!=Some(&Visibility::Hidden){drop_root(world,root);return;}
    set_root_pose(world,root,read.pose);
    if world.get::<PendingRig>(root).is_none_or(|p|p.rejected){return;}
    let Some(instance)=world.get::<WorldInstance>(root).map(|v|**v)else{return;};
    if !world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(instance)){return;}
    if let Some(seal)=seal_pending(world,root,want,&asset,instance){world.entity_mut(root).insert(ReadyPendingRig(seal));}
    else{world.entity_mut(root).insert(PendingRig{rejected:true});warn!("Rejected partial or foreign original Fleet LOD {} / {}",want.tier,want.lod);}
}

/// Second half, immediately after the one joints::animate sample and before
/// the existing sole driver-view/heat effects. The meshes already have their
/// actual current joints; no neutral wheel/rotor/pointer pose is ever drawn.
/// Input consumed the previous canonical scene earlier in Update. This sole
/// exclusive publication takes place before transform/visibility propagation.
pub(in crate::fleet) fn publish(world:&mut World){
    let Some(mut q)=world.try_query_filtered::<(Entity,&OwnedArt),With<ReadyPendingRig>>()else{return;};
    let pending=q.iter(world).map(|(e,k)|(e,*k)).collect::<Vec<_>>();
    if pending.is_empty(){return;}
    if pending.len()!=1{for (root,_) in pending{drop_root(world,root);}return;}
    let (root,key)=pending[0];
    let accepted=(||{
        let now=current(world)?;
        if !same_owner(key,&now)||now.seated&&key.lod!=0{return None;}
        let asset=source(world,key,true)?;
        let proof=&world.get::<ReadyPendingRig>(root)?.0;
        if !seal_current(world,root,key,&asset,proof,true)
            ||!crate::native_fleet::same_rig_transform(world.get::<Transform>(root)?,&now.pose){return None;}
        Some(now.seated)
    })();
    let Some(seated)=accepted else{
        world.entity_mut(root).remove::<ReadyPendingRig>().insert(PendingRig{rejected:true});return;
    };
    let Some(ReadyPendingRig(seal))=world.entity_mut(root).take::<ReadyPendingRig>()else{return;};
    // No earlier/new draw or picking gap: remove the previous local canonical
    // rig only after every replacement primitive and current joint are ready.
    // All non-Rig descendants were hidden/untagged until this commit.
    if !seated{fade::retire_original(world,root,key,&seal);}
    remove_stale_local(world,None);
    // Existing own_vehicle policy: while seated the actual local mount is
    // not its own heat target. A parked rig remains a normal solid blocker.
    let tag=if seated{SceneContactTag::Ignore}else{SceneContactTag::SolidBlocker};
    for row in &seal.nodes{if row.mesh.is_some(){world.entity_mut(row.entity).insert(tag);}}
    world.entity_mut(root).remove::<PendingRig>().insert((Rig(key.tier,key.lod),SolidSceneRoot,Visibility::Inherited,ActiveRigSeal(seal)));
}

#[cfg(test)]
mod source_tests{
    use super::*;
    #[test]
    fn unchanged_root_pose_does_not_dirty_transform_tree(){
        let mut world=World::new();
        let pose=Transform::from_xyz(1.,2.,3.);
        let root=world.spawn(pose).id();
        world.clear_trackers();
        set_root_pose(&mut world,root,pose);
        assert!(!world.entity(root).get_ref::<Transform>().unwrap().is_changed());
        let moved=Transform::from_xyz(1.,2.,3.001);
        set_root_pose(&mut world,root,moved);
        assert_eq!(world.get::<Transform>(root),Some(&moved));
        assert!(world.entity(root).get_ref::<Transform>().unwrap().is_changed());
    }
    #[test]
    fn original_lod_has_both_hysteresis_bands_and_seat_override(){
        assert_eq!(choose_lod(DECOR_RECENTER+4.,false,Some(0)),Some(0));
        assert_eq!(choose_lod(DECOR_RECENTER+4.01,false,Some(0)),Some(1));
        assert_eq!(choose_lod(DECOR_RECENTER-4.,false,Some(1)),Some(1));
        assert_eq!(choose_lod(DECOR_RECENTER-4.01,false,Some(1)),Some(0));
        assert_eq!(choose_lod(DECOR_RADIUS+8.,false,Some(1)),Some(1));
        assert_eq!(choose_lod(DECOR_RADIUS+8.01,false,Some(1)),Some(2));
        assert_eq!(choose_lod(DECOR_RADIUS-8.,false,Some(2)),Some(2));
        assert_eq!(choose_lod(DECOR_RADIUS-8.01,false,Some(2)),Some(1));
        assert_eq!(choose_lod(200.,true,Some(2)),Some(0));
        assert_eq!(choose_lod(f64::NAN,true,Some(2)),None);
    }
}
