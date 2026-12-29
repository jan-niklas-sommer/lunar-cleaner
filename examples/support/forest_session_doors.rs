//! Native selected Solo door art. Actual loaded original hinge/primitive
//! hierarchy is preflighted as one bounded operation. WorldSupport alone
//! owns the door state; the art lease is only an exact applied-pose witness.
use super::*;
use bevy::{asset::AssetId,math::Affine3A,world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use preview_world_support::{NativeDoorWorld,NativeDoorGroup,NativeDoorKey,DoorData,VehicleContactBox};
use std::collections::BTreeMap;

const MAX_NODES:usize=4096;
const MAX_LEAF_NODES:usize=64;
const REACH:f32=2.15;

pub(super) fn selected_world(play:&NativeSessionPlay)->Option<NativeDoorWorld>{
    if play.bridge.role()!=SessionRole::Solo||play.normal_tree_tag.is_none(){return None;}
    let id=play.bridge.scene_world_identity()?;
    Some(NativeDoorWorld{seed:play.bridge.profile().identity().seed,epoch:id.epoch,profile:id.profile})
}
pub(super) fn sync_owner(world:&mut World,view:&mut WorldView,owner:Option<NativeDoorWorld>,frame:LocalFrame)->Result<(),String>{
    let current=view.support.native_doors().map(|s|s.world());
    if owner==current&&owner.is_some(){return Ok(());}
    // Decor can survive Fieldbook lifetimes. Restore the actual old original
    // cabin art before resetting its sole physical door state.
    let mut query=world.query::<(Entity,&ClosedCabinArt)>();
    let old:Vec<_>=query.iter(world).map(|(e,art)|(e,art.group)).collect();
    if old.len()>160{return Err("native closed original cabin lease bound exceeded".into());}
    let mut reopen=Vec::new();let mut hidden=Vec::new();
    for (scene,group) in old{
        if let Some((root,current,path))=cabin_scene(world,group).filter(|(_,s,_)|*s==scene){
            let plan=prepare_art(world,root,current,&path,group,frame,false,false)
                .ok_or("old original cabin door could not safely reopen")?;
            reopen.push((scene,plan));
        }else if world.get::<Visibility>(scene)==Some(&Visibility::Hidden){hidden.push(scene);}
        else{return Err("old native cabin door lost original current ownership".into());}
    }
    // All affected actual current original scenes were preflighted before
    // publishing any one. No partially reset support/visual state on error.
    for (scene,plan) in reopen{plan.publish(world);world.entity_mut(scene).remove::<ClosedCabinArt>();}
    for scene in hidden{world.entity_mut(scene).remove::<ClosedCabinArt>();}
    view.support.clear_native_doors();
    if let Some(w)=owner{view.support.begin_native_doors(w)?;}Ok(())
}
fn under(world:&World,mut e:Entity,ancestor:Entity)->bool{
    for _ in 0..64{if e==ancestor{return true;}let Some(p)=world.get::<ChildOf>(e)else{return false;};e=p.parent();}false
}
fn relative(world:&World,mut e:Entity,root:Option<Entity>)->Option<Affine3A>{
    let mut m=Affine3A::IDENTITY;
    for _ in 0..64{
        if root==Some(e){return m.is_finite().then_some(m);}
        if let Some(t)=world.get::<Transform>(e){m=t.compute_affine()*m;}
        match world.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return (root.is_none()&&m.is_finite()).then_some(m)}
    }None
}
fn nodes(world:&World,root:Entity,bound:usize)->Option<Vec<Entity>>{
    let mut result=Vec::new();let mut work=vec![root];
    while let Some(e)=work.pop(){
        if result.len()>=bound||work.len()>bound{return None;}
        result.push(e);
        if let Some(c)=world.get::<Children>(e){work.extend(c.iter());}
    }Some(result)
}
fn named(world:&World,all:&[Entity],name:&str)->Option<Entity>{
    let mut rows=all.iter().copied().filter(|e|world.get::<Name>(*e).is_some_and(|n|n.as_str()==name));
    let found=rows.next()?;rows.next().is_none().then_some(found)
}
fn match_affine(a:Affine3A,b:Affine3A)->bool{native_homebase::propagated_affine_matches(a,b)}
fn group_pose(group:NativeDoorGroup,frame:LocalFrame)->Affine3A{
    let f=group.frame;BodyPose{origin:f.origin,x:f.right,y:f.up,z:f.back,scale:Vec3::ONE}.transform(frame).compute_affine()
}
fn leaf_transform(d:&DoorData,angle:f64)->Affine3A{
    Transform::from_translation(Vec3::from_array(d.hinge))
        .with_rotation(Quat::from_rotation_y(angle.to_radians() as f32)).compute_affine()
}
fn original_handle<A:bevy::asset::Asset>(server:&AssetServer,id:AssetId<A>,path:&str,label:impl FnOnce(&str)->bool)->bool{
    server.get_path(id).is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label().is_some_and(label))
}
#[derive(Clone,Copy)]
struct PrimitiveSeal{mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,relative:Affine3A}
pub(super) struct DoorArt{
    pub root:Entity,
    scene:Entity,
    joints:Vec<(Entity,Transform)>,
    globals:Vec<(Entity,Affine3A)>,
    pub mesh_poses:BTreeMap<Entity,Affine3A>,
    mesh_seals:Vec<(Entity,AssetId<Mesh>,AssetId<StandardMaterial>,Affine3A)>,
}
impl DoorArt{
    fn contains_hit(&self,e:Entity)->bool{self.mesh_poses.contains_key(&e)}
    pub(super) fn publish(self,world:&mut World)->BTreeMap<Entity,Affine3A>{
        // All actual components/entities were exclusively checked; no
        // fallible resource or entity operation after the first write.
        for (e,t) in &self.joints{world.entity_mut(*e).get_mut::<Transform>().expect("prepared door hinge").set_if_neq(*t);}
        for (e,g) in &self.globals{world.entity_mut(*e).get_mut::<GlobalTransform>().expect("prepared door subtree").set_if_neq(GlobalTransform::from(*g));}
        self.mesh_poses
    }
}
/// Source from actual Bevy WorldAsset, never guessed mesh based on its name.
/// A cabin starts as authored CLOSED but the stable decor owner opens it;
/// the immutable Homebase source already carries the authored open angle.
pub(super) fn prepare_art(world:&World,root:Entity,scene:Entity,path:&str,group:NativeDoorGroup,frame:LocalFrame,
    require_current:bool,target_closed:bool)->Option<DoorArt>{
    let server=world.get_resource::<AssetServer>()?;
    let handle=&world.get::<WorldAssetRoot>(scene)?.0;
    if !original_handle(server,handle.id(),path,|s|s=="Scene0")||!server.is_loaded_with_dependencies(handle.id())
        ||!world.get::<WorldInstance>(scene).is_some_and(|id|world.resource::<WorldInstanceSpawner>().instance_is_ready(**id))
        ||world.get::<Visibility>(scene)==Some(&Visibility::Hidden){return None;}
    let source=&world.get_resource::<Assets<WorldAsset>>()?.get(handle)?.world;
    let mut names=source.try_query::<(Entity,&Name)>()?;
    let scene_nodes=nodes(world,scene,MAX_NODES)?;
    let pose=group_pose(group,frame);
    if !world.get::<Transform>(root).is_some_and(|t|match_affine(t.compute_affine(),pose))
        ||root!=scene&&!match_affine(relative(world,scene,Some(root))?,Affine3A::IDENTITY)
        ||require_current&&(!world.get::<InheritedVisibility>(root).is_some_and(|v|v.get())
            ||!world.get::<InheritedVisibility>(scene).is_some_and(|v|v.get())
            ||!world.get::<GlobalTransform>(root).is_some_and(|g|match_affine(g.affine(),pose))){return None;}
    let mut result=DoorArt{root,scene,joints:Vec::new(),globals:Vec::new(),mesh_poses:BTreeMap::new(),mesh_seals:Vec::new()};
    let base=!matches!(group.key,NativeDoorKey::Cabin(_));
    let meshes=world.get_resource::<Assets<Mesh>>()?;
    let materials=world.get_resource::<Assets<StandardMaterial>>()?;
    for d in group.leaves{
        let mut originals=names.iter(source).filter(|(_,name)|name.as_str()==d.name).map(|(e,_)|e);
        let original=originals.next()?;if originals.next().is_some(){return None;}
        let original_nodes=nodes(source,original,MAX_LEAF_NODES)?;
        let source_angle=f64::from(if base{d.open_degrees}else{d.closed_degrees});
        if !match_affine(relative(source,original,None)?,leaf_transform(d,source_angle)){return None;}
        let expected_mesh=match (base,d.name){(true,"Haustuer_0")=>5,(true,"Haustuer_1")=>6,(true,"Schlafzimmertuer")=>156,(false,"Haustuer")=>1,_=>return None};
        let prefix=format!("Mesh{expected_mesh}/Primitive");
        let mut seals=Vec::new();
        for e in original_nodes{
            if let Some(m)=source.get::<Mesh3d>(e){
                let material=source.get::<MeshMaterial3d<StandardMaterial>>(e)?.0.id();
                if !original_handle(server,m.0.id(),path,|s|s.strip_prefix(&prefix).is_some_and(|n|n.parse::<usize>().is_ok()))
                    ||!original_handle(server,material,path,|s|s.starts_with("Material"))
                    ||meshes.get(&m.0).is_none()||materials.get(material).is_none(){return None;}
                seals.push(PrimitiveSeal{mesh:m.0.id(),material,relative:relative(source,e,Some(original))?});
            }
        }
        if seals.is_empty()||base&&seals.len()!=4{return None;}
        let hinge=named(world,&scene_nodes,d.name)?;
        let parent=world.get::<ChildOf>(hinge)?.parent();
        let parent_pose=relative(world,parent,Some(root))?;
        let current=*world.get::<Transform>(hinge)?;
        let current_pose=parent_pose*current.compute_affine();
        let from=leaf_transform(d,group.angle(d));
        let opened=leaf_transform(d,f64::from(d.open_degrees));
        if !match_affine(current_pose,from)&&(require_current||!match_affine(current_pose,opened)){return None;}
        if !parent_pose.is_finite()||parent_pose.matrix3.determinant().abs()<0.99{return None;}
        let wanted_model=leaf_transform(d,f64::from(if target_closed{d.closed_degrees}else{d.open_degrees}));
        let wanted=Transform::from_matrix(Mat4::from(parent_pose.inverse()*wanted_model));
        if !match_affine(parent_pose*wanted.compute_affine(),wanted_model){return None;}
        let mut used=vec![false;seals.len()];
        for e in nodes(world,hinge,MAX_LEAF_NODES)?{
            let part=relative(world,e,Some(hinge))?;
            if !world.get::<GlobalTransform>(e).is_some_and(|g|g.affine().is_finite()
                &&(!require_current||match_affine(g.affine(),pose*current_pose*part)))
                ||world.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
            let next=pose*wanted_model*part;if !next.is_finite(){return None;}
            result.globals.push((e,next));
            if let Some(m)=world.get::<Mesh3d>(e){
                let material=world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0.id();
                let i=seals.iter().enumerate().position(|(i,s)|!used[i]&&s.mesh==m.0.id()&&s.material==material&&match_affine(s.relative,part))?;
                if world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker)
                    ||require_current&&!world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()){return None;}
                used[i]=true;result.mesh_poses.insert(e,wanted_model*part);
                result.mesh_seals.push((e,m.0.id(),material,wanted_model*part));
            }
        }
        if used.iter().any(|v|!*v){return None;}
        result.joints.push((hinge,wanted));
    }
    (!result.joints.is_empty()&&result.globals.len()<=3*MAX_LEAF_NODES).then_some(result)
}
fn cabin_scene(world:&World,group:NativeDoorGroup)->Option<(Entity,Entity,String)>{
    use global_decor_render::{DecorIdentity,DecorScene,DecorBodyPose,DecorBaseSlot};
    let NativeDoorKey::Cabin(id)=group.key else{return None;};
    let id=global_decor_stream::DecorId::Building(id);
    let p=world.get_resource::<GlobalDecorBridge>()?.decor().presence(id)?;
    let scene=p.active_main?;let lod=p.visible?;
    let actual=world.get::<DecorScene>(scene)?;
    let body=world.get::<DecorBodyPose>(p.root)?;
    let slot=world.get::<ChildOf>(scene)?.parent();
    if actual.id!=id||actual.frost||actual.lod!=lod||world.get::<DecorIdentity>(p.root)?.0!=id
        ||world.get::<DecorBaseSlot>(slot)?.0!=id||world.get::<ChildOf>(slot)?.parent()!=p.root
        ||body.origin!=group.frame.origin||body.x!=group.frame.right||body.y!=group.frame.up
        ||body.z!=group.frame.back||body.scale!=Vec3::ONE{return None;}
    let (path,_)=global_decor_render::building_paths(group.model,lod);
    Some((p.root,scene,path))
}
#[derive(Component)]
struct ClosedCabinArt{group:NativeDoorGroup,joints:Vec<(Entity,Transform)>,
    meshes:Vec<(Entity,AssetId<Mesh>,AssetId<StandardMaterial>,Affine3A)>}
fn visible_chain(world:&World,mut e:Entity,root:Entity)->bool{
    for _ in 0..64{
        if world.get::<Visibility>(e)==Some(&Visibility::Hidden){return false;}
        if e==root{return true;}
        let Some(p)=world.get::<ChildOf>(e)else{return false;};e=p.parent();
    }false
}
impl ClosedCabinArt{
    fn current(&self,world:&World,root:Entity,scene:Entity,group:NativeDoorGroup)->bool{
        self.group.world==group.world&&self.group.key==group.key&&self.group.frame==group.frame
        &&self.joints.iter().all(|(e,t)|under(world,*e,scene)
            &&world.get::<Transform>(*e).is_some_and(|a|match_affine(a.compute_affine(),t.compute_affine())))
        &&self.meshes.iter().all(|(e,m,material,pose)|under(world,*e,scene)&&visible_chain(world,*e,root)
            &&world.get::<Mesh3d>(*e).is_some_and(|x|x.0.id()==*m)
            &&world.get::<MeshMaterial3d<StandardMaterial>>(*e).is_some_and(|x|x.0.id()==*material)
            &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(*m).is_some())
            &&world.get_resource::<Assets<StandardMaterial>>().is_some_and(|a|a.get(*material).is_some())
            &&world.get::<SceneContactTag>(*e)==Some(&SceneContactTag::SolidBlocker)
            &&relative(world,*e,Some(root)).is_some_and(|a|match_affine(a,*pose)))
    }
}
/// After actual active LOD publication, replay ONLY the selected support's
/// already-closed keys onto replacement original Main scenes. Never close a
/// Frost partner. No map of independent closed state exists in the renderer.
pub(super) fn sync_closed_cabins(world:&mut World,view:&WorldView,frame:LocalFrame)->bool{
    let Some(state)=view.support.native_doors()else{return true;};
    for key in state.closed_keys().filter(|k|matches!(k,NativeDoorKey::Cabin(_))){
        let Some(group)=view.support.native_door_group(key)else{continue;}; // genuinely nonresident
        let NativeDoorKey::Cabin(id)=key else{continue;};
        let Some(presence)=world.get_resource::<GlobalDecorBridge>().and_then(|b|b.decor().presence(global_decor_stream::DecorId::Building(id)))else{continue;};
        // Actual absent/pending distant roots are covered by existing near
        // readiness. Do not pin all previously visited villages.
        if presence.active_main.is_none(){continue;}
        let Some((root,scene,path))=cabin_scene(world,group)else{return false;};
        if let Some(marker)=world.get::<ClosedCabinArt>(scene){
            if marker.current(world,root,scene,group){continue;}
            return false;
        }
        let Some(plan)=prepare_art(world,root,scene,&path,group,frame,false,true)else{return false;};
        let marker=ClosedCabinArt{group,joints:plan.joints.clone(),meshes:plan.mesh_seals.clone()};
        plan.publish(world);world.entity_mut(scene).insert(marker);
    }true
}
fn cabin_vehicle_clear(group:NativeDoorGroup,b:VehicleContactBox)->bool{
    if !b.valid(){return false;}
    let center=group.frame.to_local(b.center);
    let project=|v:DVec3|DVec3::new(v.dot(group.frame.right),v.dot(group.frame.up),v.dot(group.frame.back)).abs();
    let ex=project(b.axes[0])*b.half.x+project(b.axes[1])*b.half.y+project(b.axes[2])*b.half.z;
    group.leaves.iter().all(|d|{
        let hinge=DVec3::from_array(d.hinge.map(f64::from));
        let r=f64::from(d.leaf[0].abs().max(d.leaf[1].abs())).hypot(f64::from(d.depth[0].abs().max(d.depth[1].abs())));
        let lo=hinge+DVec3::new(-r,f64::from(d.leaf[2]),-r);
        let hi=hinge+DVec3::new(r,f64::from(d.leaf[3]),r);
        (0..3).any(|axis|center[axis]+ex[axis]<lo[axis]||center[axis]-ex[axis]>hi[axis])
    })
}
/// One E edge from the same existing local scene/input owner. Ray is
/// collected before any transform mutation; both real nearest visible art
/// and the continuous authoritative ground contact must allow the action.
pub(super) fn toggle(world:&mut World,play:&NativeSessionPlay,frame:LocalFrame,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>)->Result<bool,String>{
    let owner=selected_world(play).ok_or("no selected native door owner")?;
    let runtime=play.bridge.runtime();let movement=runtime.movement();
    if !movement.grounded()||movement.swimming()||play.bridge.fault().is_some(){return Ok(false);}
    let foot=movement.foot_body();let camera=runtime.camera();
    let height=runtime.settings().body(movement.crouched());
    let Some(group)=world.resource::<WorldView>().support.pick_native_door(owner,foot,camera.origin_body,camera.forward)else{return Ok(false);};
    let base=!matches!(group.key,NativeDoorKey::Cabin(_));
    let plan=if base{native_homebase::prepare_door_art(world,play,group,frame)}
        else{cabin_scene(world,group).and_then(|(r,s,p)|prepare_art(world,r,s,&p,group,frame,true,!group.closed))};
    let Some(plan)=plan else{return Ok(false);};
    let Some(ray)=preview_aim::AimRay::new(frame.body_to_local(camera.origin_body).as_vec3(),frame.vector_to_local(camera.forward).as_vec3(),REACH)else{return Ok(false);};
    let hits=contacts.get(world).map_err(|_|"actual native door contact query unavailable")?.collect_with_surfaces(ray)
        .map_err(|_|"actual native door contact unavailable")?;
    let nearest=hits.iter().filter(|h|h.hit.distance_m.is_finite()&&h.hit.distance_m>=0.&&h.hit.distance_m<=REACH)
        .map(|h|h.hit.distance_m).min_by(f32::total_cmp);
    let Some(distance)=nearest else{return Ok(false);};
    if hits.iter().filter(|h|(h.hit.distance_m-distance).abs()<=0.0001)
        .any(|h|!plan.contains_hit(h.entity)||h.hit.kind!=preview_aim::SceneKind::SolidBlocker){return Ok(false);}
    let view=world.resource::<WorldView>();
    let frost=play.bridge.surface().ok_or("actual native door frost missing")?;
    let thickness=SNOW_M; // same actual selected render/authority snow profile
    if global_heat::first_ground_contact(&view.terrain,frost,thickness,camera.origin_body,camera.forward,f64::from(distance),None).is_some(){return Ok(false);}
    if play.bridge.station_solo_world().is_some(){
        let fleet=world.get_resource::<fleet::Fleet>().ok_or("actual current parked vehicle missing")?;
        if let Some(body)=fleet.paid_body_read(view,frost)?{
            for b in body.native_door_boxes().ok_or("invalid actual parked door envelope")?{
                let clear=if base{view.support.native_base_door_vehicle_sweep_clear(group,b)==Some(true)}
                    else{cabin_vehicle_clear(group,b)};
                if !clear{return Ok(false);}
            }
        }
    }
    world.resource_scope(|world,mut view:Mut<WorldView>|{
        let Ok(prepared)=view.support.prepare_native_door_toggle(group,foot,camera.origin_body,camera.forward,height,0.30)else{return Ok(false);};
        // Every art entity/lease, scene ray and collision state was proven
        // above under the same exclusive world access. No fallible stage
        // remains between visible publication and sole state commit.
        if base{native_homebase::publish_door_art(world,group,plan);}
        else{
            let scene=plan.scene;
            let marker=(!group.closed).then(||ClosedCabinArt{group:NativeDoorGroup{closed:true,..group},
                joints:plan.joints.clone(),meshes:plan.mesh_seals.clone()});
            plan.publish(world);
            if let Some(marker)=marker{world.entity_mut(scene).insert(marker);}
            else{world.entity_mut(scene).remove::<ClosedCabinArt>();}
        }
        prepared.publish();Ok(true)
    })
}
