//! E249 original remote body presentation. Every pose is the current actual
//! authenticated camera/foot read (or visible V6 driver-pelvis seat). The
//! same presentation-only owner also shows the actual selected local Solo
//! exterior driver when its native original occupied seat is proven. No
//! prediction, second controller, collision, economy or contact authority.
use super::*;
use crate::transport::{BodyPose as WireBodyPose,HostPresence};
#[path="forest_session_gestures/mod.rs"]
mod gestures;
#[path="forest_session_remote_tools.rs"]
mod held_tools;
pub(super) use held_tools::{OriginalHeldToolOutlets,original_tool_outlets,original_remote_host_tool_outlets};
use bevy::{asset::AssetId,gltf::{GltfMaterialName,GltfMeshName},mesh::{VertexAttributeValues,
    skinning::{SkinnedMesh,SkinnedMeshInverseBindposes}},world_serialization::WorldInstanceReady};

#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(crate) struct RemoteSeatPresent;
/// One actually visible, ready, original V6 driver anchor. Cleared before
/// every remote chassis presentation (including disconnect/park/LOD failure).
#[derive(Resource,Default)]
pub(crate) struct RemoteFleetSeatRead {pub current:Option<DriverSeatFrame>}
#[derive(Clone,Copy)]
pub(crate) struct DriverSeatFrame {
    pub world:replica::WorldIdentity,pub session:u64,pub generation:u64,
    pub confirmed_frame:u64,pub frame:LocalFrame,pub root:Entity,pub seat:Entity,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Kind{HostFoot,GuestFoot,HostSeated(u64),LocalSeated(Entity)}
impl Kind{
    fn seated(self)->bool{matches!(self,Self::HostSeated(_)|Self::LocalSeated(_))}
    fn stem(self)->&'static str{match self{Self::HostFoot=>"host",Self::GuestFoot=>"guest",Self::HostSeated(_)|Self::LocalSeated(_)=>"host_seated"}}
    fn model(self,lod:u8)->String{let suffix=match lod{0=>"",1=>"_lod1",_=>"_lod2"};format!("models/player/{}{suffix}.glb",self.stem())}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Key{visual_generation:u64,world:replica::WorldIdentity,session:u64,kind:Kind}
#[derive(Component)]
struct AvatarRoot{key:Key}
#[derive(Clone,Copy)]
struct RestJoint{entity:Entity,rotation:Quat}
const JOINTS:[&str;7]=["Joint_Head","Joint_Shoulder_L","Joint_Shoulder_R","Joint_Hip_L","Joint_Hip_R","Joint_Knee_L","Joint_Knee_R"];
#[derive(Clone,Copy)]
struct BreathNodes{ground:Entity,camera:Entity,scarf:Entity}
#[derive(Component,Clone,Copy)]
struct AvatarReady{joints:[RestJoint;JOINTS.len()],breath:Option<BreathNodes>,arms:Option<held_tools::ArmRig>}
#[derive(Clone,Copy)]
struct Resident{root:Entity,key:Key,lod:u8}
struct Pending{key:Key,lod:u8,asset:WorldAssetRoot,root:Option<Entity>}
#[derive(Resource,Default)]
struct Presentation{active:Option<Resident>,pending:Option<Pending>,motion:StepMotion,local_driver:Option<native_fleet::LocalExteriorDriverRead>}
#[derive(Clone,Copy)]
struct FootRead{serial:u64,point:DVec3,grounded:bool,accepted_distance:Option<f64>}
#[derive(Clone,Copy)]
struct Target{key:Key,pose:Transform,distance:f64,foot:Option<FootRead>}
#[derive(Default)]
struct StepMotion{key:Option<Key>,prior:Option<FootRead>,phase:f64,target:f64}
impl StepMotion{
    fn sample(&mut self,t:Target,dt:f64)->f32{
        if self.key!=Some(t.key){*self=Self{key:Some(t.key),..default()};}
        let Some(now)=t.foot else{self.prior=None;self.phase=0.;self.target=0.;return 0.;};
        if let Some(old)=self.prior.filter(|p|p.serial<now.serial&&p.grounded&&now.grounded){
            // Host peer provides actual accepted travel; Guest's own view of
            // Host has only two confirmed feet. Never extrapolate a walk.
            let chord=arc(old.point.normalize(),now.point.normalize());
            let distance=old.accepted_distance.zip(now.accepted_distance).map_or(chord,|(a,b)|b-a);
            let height=(old.point.length()-now.point.length()).abs();
            if distance.is_finite()&&(0.0..=1.2).contains(&distance)&&chord<=distance*1.25+0.12&&height<=distance+0.30{
                self.target+=distance*std::f64::consts::TAU/0.90;
            }else{self.phase=0.;self.target=0.;}
        }
        if self.prior.is_none_or(|old|now.serial>=old.serial){self.prior=Some(now);}
        if !now.grounded{self.phase=0.;self.target=0.;return 0.;}
        // Smooth only towards already confirmed distance, never beyond it.
        let remaining=(self.target-self.phase).max(0.);
        let dt=if dt.is_finite(){dt.clamp(0.,0.10)}else{0.};
        self.phase+=remaining*(dt*16.).clamp(0.,1.);
        let amplitude=(remaining/0.90).min(1.);
        let swing=(self.phase.sin()*amplitude)as f32;
        if self.phase>std::f64::consts::TAU*100.{let n=(self.phase/std::f64::consts::TAU).floor()*std::f64::consts::TAU;self.phase-=n;self.target-=n;}
        swing
    }
}
fn loaded(ready:On<WorldInstanceReady>,roots:Query<&AvatarRoot>,children:Query<&Children>,nodes:Query<(Option<&Name>,&Transform,Has<Mesh3d>)>,
    scarf_names:Query<(&GltfMeshName,&GltfMaterialName),With<Mesh3d>>,parents:Query<&ChildOf>,mut commands:Commands){
    let Ok(root)=roots.get(ready.entity)else{return;};
    let mut anchors=[0usize;3];let mut anchor_entities=[None;3];let mut drawable=0usize;let mut valid=true;
    let mut joints=[None;JOINTS.len()];let mut scarf=None;let mut scarf_count=0;
    let required=if root.key.kind.seated(){["Ground","Pilot_Pelvis","PilotCamera"]}else{["Ground","Camera",""]};
    for child in children.iter_descendants(ready.entity){
        let Ok((name,transform,mesh))=nodes.get(child)else{continue;};
        if mesh{
            drawable+=1;commands.entity(child).insert(SceneContactTag::Ignore);
            if scarf_names.get(child).is_ok_and(|(m,a)|m.0.as_str()=="Kleidung"&&a.0.as_str()=="Schal"){
                scarf_count+=1;scarf=Some(child);
            }
        }
        let Some(n)=name else{continue;};
        if let Some(i)=required.iter().position(|k|!k.is_empty()&&*k==n.as_str()){
            anchors[i]+=1;anchor_entities[i]=Some(child);
            // Ground is exactly the authored feet/pelvis origin, and the
            // seated Pilot_Pelvis is at the vehicle's real Seat_Driver.
            if i==0||root.key.kind.seated()&&i==1{
                valid&=transform.translation.length_squared()<1e-8&&transform.scale.distance(Vec3::ONE)<1e-4
                    &&transform.rotation.dot(Quat::IDENTITY).abs()>1.-1e-5;
            }
        }
        if let Some(i)=JOINTS.iter().position(|k|*k==n.as_str()){
            if joints[i].is_some()||!transform.rotation.is_finite()||(transform.rotation.length_squared()-1.).abs()>1e-4{valid=false;}
            joints[i]=Some(RestJoint{entity:child,rotation:transform.rotation});
        }
    }
    if valid&&drawable>0&&anchors[..if root.key.kind.seated(){3}else{2}].iter().all(|n|*n==1)&&joints.iter().all(Option::is_some){
        // An unavailable scarf outlet never invalidates the avatar itself.
        let breath=if !root.key.kind.seated()&&scarf_count==1{
            anchor_entities[0].zip(anchor_entities[1]).zip(scarf).map(|((ground,camera),scarf)|BreathNodes{ground,camera,scarf})
        }else{None};
        let arms=if root.key.kind.seated(){None}else{held_tools::ArmRig::bind(ready.entity,&children,&nodes,&parents)};
        commands.entity(ready.entity).insert(AvatarReady{joints:joints.map(|j|j.expect("validated original joint")),breath,arms});
    }else{error!("E249 remote player original asset lacks unique feet/pelvis/camera/joints/drawable anchors; hidden");}
}
fn foot_target(key:Key,frame:LocalFrame,observer:DVec3,body:WireBodyPose,serial:u64,accepted_distance:Option<f64>)->Option<Target>{
    // There is no authored crouch rig in the approved bank, and its .43m
    // camera cannot be represented by an upright 1.70m body or seat. Fail
    // closed rather than show false standing/squashed art while crouched.
    if body.crouched||serial==0{return None;}
    let point=DVec3::from_array(body.foot_body);let up=point.try_normalize()?;
    let heading=DVec3::from_array(body.heading);let forward=(heading-up*heading.dot(up)).try_normalize()?;
    let distance=arc(up,observer);if !distance.is_finite()||distance>DECOR_RADIUS{return None;}
    let pos=frame.body_to_local(point).as_vec3();let f=frame.vector_to_local(forward).as_vec3();let u=frame.vector_to_local(up).as_vec3();
    if !pos.is_finite()||!f.is_finite()||!u.is_finite(){return None;}
    Some(Target{key,pose:Transform::from_translation(pos).looking_to(f,u),distance,foot:Some(FootRead{serial,point,grounded:body.grounded,accepted_distance})})
}
fn seat_pose(world:&World,s:DriverSeatFrame)->Option<Transform>{
    if world.get::<Name>(s.seat)?.as_str()!="Seat_Driver"||world.get::<Visibility>(s.root)!=Some(&Visibility::Inherited){return None;}
    let mut e=s.seat;let mut pose=Transform::IDENTITY;
    for _ in 0..32{
        pose=world.get::<Transform>(e)?.mul_transform(pose);
        if e==s.root{return (pose.translation.is_finite()&&pose.rotation.is_finite()&&pose.scale.is_finite()&&pose.scale.cmpgt(Vec3::ZERO).all()).then_some(pose);}
        e=world.get::<ChildOf>(e)?.parent();
    }None
}
fn current(world:&World)->Option<Target>{
    let visuals=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let mark=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if !visuals.active||visuals.generation==0||play.fatal_visual||play.bridge.fault().is_some()||!play.snow_ready||!play.history_ready
        ||view.center!=Some(pilot.dir)||!stream.observers_ready()||play.object_stamp!=Some(mark)||play.object_guest_session!=play.bridge.guest_session(){return None;}
    let hud=play.controls.hud(&play.bridge).ok()?;let identity=play.bridge.network_world()?;let session=hud.guest_session?;
    let key=|kind|Key{visual_generation:visuals.generation,world:identity,session,kind};
    match play.bridge.role(){
        SessionRole::Host=>{
            let remote=hud.authoritative_remote_pose?;
            if remote.binding.world!=identity||remote.binding.session!=session{return None;}
            let body=global_coop_adapter::body_pose_from_peer(&remote);
            if hud.confirmed_remote_pose!=Some(body){return None;}
            foot_target(key(Kind::GuestFoot),pilot.frame,pilot.dir,body,remote.simulated_tick?,Some(remote.distance_m))
        }
        SessionRole::Guest=>{
            if play.bridge.guest_session()!=Some(session)||play.guest_camera_frame!=Some(pilot.frame){return None;}
            let serial=hud.confirmed_pose_sequence?;
            if let Some(snapshot)=hud.confirmed_remote_fleet{
                if let HostPresence::Driver{rig_generation}=snapshot.host{
                    // A Driver is never standing. Only the exact currently
                    // visible original chassis generation can expose its
                    // actual unique seat, including through asynchronous LOD.
                    let s=world.get_resource::<RemoteFleetSeatRead>()?.current?;
                    if play.bridge.extended_world_identity()!=Some(s.world)||s.world!=identity||s.session!=session
                        ||s.generation!=rig_generation||s.confirmed_frame!=snapshot.confirmed_frame||s.frame!=pilot.frame{return None;}
                    let rig=snapshot.vehicle?;if rig.generation!=rig_generation{return None;}
                    let distance=arc(DVec3::from_array(rig.origin_body).try_normalize()?,pilot.dir);
                    if !distance.is_finite()||distance>DECOR_RADIUS{return None;}
                    return Some(Target{key:key(Kind::HostSeated(rig_generation)),pose:seat_pose(world,s)?,distance,foot:None});
                }
            }
            foot_target(key(Kind::HostFoot),pilot.frame,pilot.dir,hud.confirmed_remote_pose?,serial,None)
        }
        _=>None,
    }
}
// Exact original Host AND Guest foot scarf primitives from their authored
// GLB headers: same labels/counts across matching LODs, validated against
// the actual selected original. The actual upper-front triangle is selected
// from the current CPU mesh, never
// reconstructed from an ego camera, even though its marker is nearby.
const SCARF_LODS:[(&str,&str,usize,usize);3]=[
    ("Mesh6/Primitive11","Material11/std",4642,18606),
    ("Mesh6/Primitive11","Material11/std",1794,6324),
    ("Mesh4/Primitive10","Material10/std",881,2736),
];
const SCARF_Y:f32=1.58;
#[derive(Clone,Copy)]
pub(super) struct ScarfOutletWitness{root:Entity,scarf:Entity,mesh:AssetId<Mesh>,triangle:usize,ids:[usize;3],bary:Vec3}
#[derive(Clone,Copy)]
pub(super) struct OriginalBreathOutlet{pub point:Vec3,pub forward:Vec3,pub witness:ScarfOutletWitness}
fn exact_asset<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|a|a.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e)!=Some(&Visibility::Hidden)&&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn descendant(world:&World,mut e:Entity,root:Entity)->bool{
    for _ in 0..32{
        let Some(p)=world.get::<ChildOf>(e)else{return false;};e=p.parent();if e==root{return true;}
    }false
}
fn same_transform(a:&Transform,b:&Transform)->bool{
    a.translation.is_finite()&&a.rotation.is_finite()&&a.scale.is_finite()
        &&b.translation.is_finite()&&b.rotation.is_finite()&&b.scale.is_finite()
        &&a.translation.distance_squared(b.translation)<=1e-8&&a.rotation.dot(b.rotation).abs()>=1.-1e-6
        &&a.scale.distance_squared(b.scale)<=1e-8
}
/// Nearest intersection of the actual upper scarf triangles at x=0,y=1.58,
/// viewed from the front (-Z). The mesh's original indices and barycentric
/// weights are retained, so a later frame cannot silently switch surfaces.
fn front_at(p:[Vec3;3])->Option<(Vec3,f32)>{
    if p.iter().any(|v|!v.is_finite()){return None;}
    let a=p[0].truncate();let u=p[1].truncate()-a;let v=p[2].truncate()-a;
    let q=Vec2::new(0.,SCARF_Y)-a;let det=u.perp_dot(v);
    if !det.is_finite()||det.abs()<1e-10{return None;}
    let b=q.perp_dot(v)/det;let c=u.perp_dot(q)/det;let w=Vec3::new(1.-b-c,b,c);
    if !w.is_finite()||w.min_element()< -1e-5||w.max_element()>1.+1e-5{return None;}
    let z=p[0].z*w.x+p[1].z*w.y+p[2].z*w.z;z.is_finite().then_some((w,z))
}
/// Read-only physical outlet on the visible original, dry standing remote
/// actor: the authenticated Guest at Host, or actual V11 Host foot at Guest.
/// A V6 Host Driver is never reinterpreted as a standing scarf outlet.
/// The exact skin matrices used by pinned Bevy for these real scarf vertices
/// must still map the measured bind triangle into the current body frame.
/// A changed/missing LOD, hidden body, swim override or unsupported rig denies
/// presentation; no new model, articulated pose or contact is created.
pub(super) fn original_breath_outlet(world:&World,binding:transport::SessionBinding,prior:Option<ScarfOutletWitness>)
    ->Option<OriginalBreathOutlet>{
    let play=world.get_resource::<NativeSessionPlay>()?;let target=current(world)?;
    let hud=play.controls.hud(&play.bridge).ok()?;let body=hud.confirmed_remote_pose?;
    if binding.peer!=preview_coop::GUEST_PEER||hud.guest_session!=Some(binding.session)
        ||play.bridge.network_world()!=Some(binding.world)||body.crouched||!body.grounded
        ||native_swim::occupied_hands(world,&body){return None;}
    let kind=match play.bridge.role(){
        SessionRole::Host if hud.authoritative_remote_pose?.binding==binding=>Kind::GuestFoot,
        SessionRole::Guest if play.bridge.remote_host_breath_v11_status()==(true,true,false)
            &&hud.confirmed_pose_sequence.is_some()&&hud.confirmed_local_pose.is_some()=>{
            if play.bridge.fleet_pose_capability(){
                let snapshot=hud.confirmed_remote_fleet?;
                if !matches!(snapshot.host,HostPresence::Foot(p) if p==body){return None;}
            }else if hud.confirmed_remote_fleet.is_some(){return None;}
            Kind::HostFoot
        }
        _=>return None,
    };
    let foot=DVec3::from_array(body.foot_body).try_normalize()?;
    if world.get_resource::<WorldView>()?.terrain.sample(foot)?.water!=terrain::WaterKind::Dry{return None;}
    let resident=world.get_resource::<Presentation>()?.active?;
    if resident.key!=target.key||resident.key.kind!=kind||resident.key.world!=binding.world
        ||resident.key.session!=binding.session||world.get::<AvatarRoot>(resident.root)?.key!=resident.key
        ||world.get::<ChildOf>(resident.root).is_some()||!visible(world,resident.root){return None;}
    let pose=world.get::<GlobalTransform>(resident.root)?.compute_transform();
    if !same_transform(world.get::<Transform>(resident.root)?,&target.pose)||!same_transform(&pose,&target.pose){return None;}
    let path=resident.key.kind.model(resident.lod);let asset=world.get::<WorldAssetRoot>(resident.root)?;
    if !exact_asset(world,&asset.0,&path,"Scene0")||!world.resource::<AssetServer>().is_loaded_with_dependencies(asset.0.id())
        ||!world.get_resource::<bevy::world_serialization::WorldInstanceSpawner>()?.instance_is_ready(**world.get::<bevy::world_serialization::WorldInstance>(resident.root)?){return None;}
    let ready=world.get::<AvatarReady>(resident.root)?;let nodes=ready.breath?;let head=ready.joints[0].entity;
    if ![nodes.ground,nodes.camera,nodes.scarf,head].into_iter().all(|e|descendant(world,e,resident.root))
        ||world.get::<ChildOf>(nodes.camera)?.parent()!=head||world.get::<Name>(nodes.camera)?.as_str()!="Camera"
        ||world.get::<Name>(nodes.ground)?.as_str()!="Ground"||world.get::<Name>(head)?.as_str()!="Joint_Head"
        ||!visible(world,nodes.scarf)||world.get::<SceneContactTag>(nodes.scarf)!=Some(&SceneContactTag::Ignore){return None;}
    let expected_head=Transform::from_xyz(0.,1.47,0.);
    if !same_transform(world.get::<Transform>(head)?,&expected_head)
        ||!same_transform(world.get::<Transform>(nodes.ground)?,&Transform::IDENTITY)
        ||!same_transform(world.get::<Transform>(nodes.camera)?,&Transform::from_xyz(0.,0.23,-0.16)){return None;}
    let expected_camera=pose.mul_transform(Transform::from_xyz(0.,1.70,-0.16));
    if !same_transform(&world.get::<GlobalTransform>(nodes.camera)?.compute_transform(),&expected_camera){return None;}
    let (mesh_label,material_label,vertex_count,index_count)=*SCARF_LODS.get(usize::from(resident.lod))?;
    if world.get::<GltfMeshName>(nodes.scarf)?.0.as_str()!="Kleidung"||world.get::<GltfMaterialName>(nodes.scarf)?.0.as_str()!="Schal"{return None;}
    let handle=&world.get::<Mesh3d>(nodes.scarf)?.0;let material=&world.get::<MeshMaterial3d<StandardMaterial>>(nodes.scarf)?.0;
    if !exact_asset(world,handle,&path,mesh_label)||!exact_asset(world,material,&path,material_label){return None;}
    let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle.id())?;
    let VertexAttributeValues::Float32x3(positions)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
    let VertexAttributeValues::Uint16x4(joints)=mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX).ok()? else{return None;};
    let VertexAttributeValues::Float32x4(weights)=mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).ok()? else{return None;};
    let indices=mesh.try_indices().ok()?;
    if positions.len()!=vertex_count||joints.len()!=vertex_count||weights.len()!=vertex_count||indices.len()!=index_count{return None;}
    let witness=if let Some(old)=prior{
        if old.root!=resident.root||old.scarf!=nodes.scarf||old.mesh!=handle.id(){return None;}
        let mut i=indices.iter().skip(old.triangle*3);
        if [i.next()?,i.next()?,i.next()?]!=old.ids{return None;}old
    }else{
        let mut nearest=None;let mut i=indices.iter();
        for triangle in 0..index_count/3{
            let ids=[i.next()?,i.next()?,i.next()?];let p=[Vec3::from_array(*positions.get(ids[0])?),Vec3::from_array(*positions.get(ids[1])?),Vec3::from_array(*positions.get(ids[2])?)];
            if p.iter().any(|v|!v.is_finite()){return None;}
            if let Some((bary,z))=front_at(p){if nearest.as_ref().is_none_or(|(old,_)|z<*old){
                nearest=Some((z,ScarfOutletWitness{root:resident.root,scarf:nodes.scarf,mesh:handle.id(),triangle,ids,bary}));
            }}
        }
        let(_,w)=nearest?;w
    };
    let p=[Vec3::from_array(*positions.get(witness.ids[0])?),Vec3::from_array(*positions.get(witness.ids[1])?),Vec3::from_array(*positions.get(witness.ids[2])?)];
    let (bary,z)=front_at(p)?;
    if bary.distance_squared(witness.bary)>1e-8||!(-0.204..=-0.190).contains(&z){return None;}
    let skin=world.get::<SkinnedMesh>(nodes.scarf)?;let matrices=world.get_resource::<Assets<SkinnedMeshInverseBindposes>>()?.get(&skin.inverse_bindposes)?;
    if skin.joints.len()!=matrices.len(){return None;}
    let mut skinned=[Vec3::ZERO;3];
    for (row,&id) in witness.ids.iter().enumerate(){
        let mut sum=0_f32;let mut point=Vec3::ZERO;
        for (&j,&w) in joints.get(id)?.iter().zip(weights.get(id)?){
            if !w.is_finite()||w<0.{return None;}if w==0.{continue;}
            let j=usize::from(j);let joint=*skin.joints.get(j)?;
            if joint!=head&&joint!=nodes.ground{return None;}
            let m=world.get::<GlobalTransform>(joint)?.affine()* *matrices.get(j)?;
            if !m.is_finite(){return None;}let q=m.transform_point3(p[row]);if !q.is_finite(){return None;}
            point+=q*w;sum+=w;
        }
        if (sum-1.).abs()>1e-4||point.distance_squared(pose.transform_point(p[row]))>1e-6{return None;}
        skinned[row]=point;
    }
    let point=skinned[0]*bary.x+skinned[1]*bary.y+skinned[2]*bary.z;
    let forward=(pose.rotation*Vec3::NEG_Z).try_normalize()?;
    // Existing authored lower visor seal is close to this independently
    // measured real scarf surface (never used as a fallback origin).
    if !point.is_finite()||point.distance(expected_camera.transform_point(Vec3::new(0.,-0.1298,-0.0406)))>0.02{return None;}
    Some(OriginalBreathOutlet{point,forward,witness})
}

fn lod(distance:f64,previous:Option<u8>)->u8{
    match previous{Some(0) if distance<9.75=>0,Some(1) if (8.25..31.5).contains(&distance)=>1,
        Some(2) if distance>=28.5=>2,_ if distance<9.=>0,_ if distance<30.=>1,_=>2}
}
fn destroy(world:&mut World,root:Entity){let _=world.despawn(root);}
impl Presentation{
    fn clear(&mut self,world:&mut World){
        if let Some(a)=self.active.take(){destroy(world,a.root);}
        if let Some(root)=self.pending.take().and_then(|p|p.root){destroy(world,root);}
        self.motion=StepMotion::default();self.local_driver=None;
    }
    fn tick(&mut self,world:&mut World,target:Option<Target>){
        let Some(t)=target else{self.clear(world);return;};
        if self.active.is_some_and(|a|a.key!=t.key||world.get_entity(a.root).is_err()){
            if let Some(a)=self.active.take(){destroy(world,a.root);}
        }
        if self.pending.as_ref().is_some_and(|p|p.key!=t.key){if let Some(root)=self.pending.take().and_then(|p|p.root){destroy(world,root);}}
        let wanted=lod(t.distance,self.active.map(|a|a.lod).or_else(||self.pending.as_ref().map(|p|p.lod)));
        if self.pending.as_ref().is_some_and(|p|p.lod!=wanted){if let Some(root)=self.pending.take().and_then(|p|p.root){destroy(world,root);}}
        if self.active.is_none_or(|a|a.lod!=wanted){
            if self.pending.is_none(){
                let model=scene(world.resource::<AssetServer>(),t.key.kind.model(wanted));
                self.pending=Some(Pending{key:t.key,lod:wanted,asset:model,root:None});
            }
            let p=self.pending.as_mut().expect("one desired original asset");
            if p.root.is_none()&&world.resource::<AssetServer>().is_loaded_with_dependencies(p.asset.0.id()){
                p.root=Some(world.spawn((Name::new(format!("E249/E267 body {:?} lod{wanted}",t.key.kind)),AvatarRoot{key:t.key},
                    p.asset.clone(),t.pose,Visibility::Hidden,SceneContactTag::Ignore)).observe(loaded).id());
            }
            if let Some(root)=p.root{
                if world.get::<AvatarReady>(root).is_some(){
                    if let Some(old)=self.active.take(){destroy(world,old.root);}
                    self.active=Some(Resident{root,key:t.key,lod:wanted});self.pending=None;
                }else if let Ok(mut e)=world.get_entity_mut(root){e.insert((t.pose,Visibility::Hidden));}
            }
        }
        let dt=world.resource::<Time>().delta_secs_f64();let swing=self.motion.sample(t,dt);
        if let Some(a)=self.active{
            if let Some(ready)=world.get::<AvatarReady>(a.root).copied(){
                world.entity_mut(a.root).insert((t.pose,Visibility::Inherited));
                // Only modest authored rigid-joint rotation, bounded by real
                // accepted travel. No root translation, predicted gait, arm
                // heat/IK or fictitious seated steering grip.
                let angles=if t.key.kind.seated(){[0.;7]}else{[0.,-0.13*swing,0.13*swing,0.07*swing,-0.07*swing,
                    -0.035*swing.max(0.),-0.035*(-swing).max(0.)]};
                for (j,a) in ready.joints.into_iter().zip(angles){if let Some(mut tr)=world.get_mut::<Transform>(j.entity){
                    let rotation=j.rotation*Quat::from_rotation_x(a);
                    if tr.rotation!=rotation{tr.rotation=rotation;}
                }}
            }else{destroy(world,a.root);self.active=None;}
        }
    }
}
/// Active original standing body, if this owner presents remote players at
/// all. The swim presentation adds lake pose and ring on top of its result.
pub(crate) fn foot_body(world:&World)->Option<Option<Entity>>{
    let p=world.get_resource::<Presentation>()?;
    Some(p.active.filter(|a|!a.key.kind.seated()).map(|a|a.root))
}
pub(crate) fn present(world:&mut World){
    // Restore only the original joints we posed last frame before ordinary
    // gait and the independent swim presentation read their land rest pose.
    gestures::restore_previous(world);
    held_tools::restore_previous(world);
    // Local selected Solo never has a remote peer target. Reuse this very
    // same body owner, resident/pending slots, original loader and seated
    // neutral rest pose, not a second animator or guessed external avatar.
    let previous=world.get_resource::<Presentation>().and_then(|p|p.local_driver);
    let local=world.get_resource::<NativeVisualSession>().filter(|v|v.active&&v.generation>0)
        .and_then(|_|native_fleet::local_exterior_driver(world,previous,false));
    let target=local.and_then(|s|Some(Target{key:Key{visual_generation:world.get_resource::<NativeVisualSession>()?.generation,
        world:s.world,session:0,kind:Kind::LocalSeated(s.root)},pose:s.pose,distance:0.,foot:None})).or_else(||current(world));
    world.resource_scope(|world,mut p:Mut<Presentation>|{
        p.tick(world,target);p.local_driver=local;
    });
}
/// Final same-frame selected local driver mask. The earlier preparation only
/// places the original body for normal Transform/Skin propagation. Never
/// expose it before the actual current HD seat/camera scene is confirmed.
fn mask_local_driver(world:&mut World){
    let Some((source,active))=world.get_resource::<Presentation>().and_then(|p|p.local_driver.zip(p.active))else{return;};
    if active.key.kind!=Kind::LocalSeated(source.root){return;}
    let valid=(||->Option<()> {
        if native_fleet::local_exterior_driver(world,Some(source),true)!=Some(source)||active.lod!=0{return None;}
        let asset=world.get::<WorldAssetRoot>(active.root)?;
        let path=Kind::LocalSeated(source.root).model(0);
        if world.get::<AvatarRoot>(active.root)?.key!=active.key||world.get::<AvatarReady>(active.root).is_none()
            ||world.get::<ChildOf>(active.root).is_some()||!exact_asset(world,&asset.0,&path,"Scene0")
            ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(asset.0.id())
            ||!world.get_resource::<bevy::world_serialization::WorldInstanceSpawner>()?.instance_is_ready(**world.get::<bevy::world_serialization::WorldInstance>(active.root)?)
            ||!native_fleet::same_rig_transform(world.get::<Transform>(active.root)?,&source.pose)
            ||!native_fleet::same_rig_transform(&world.get::<GlobalTransform>(active.root)?.compute_transform(),&source.pose){return None;}
        Some(())
    })().is_some();
    if valid{return;}
    // Already after propagation: hide actual inherited drawable state before
    // CheckVisibility as well as root Visibility. Preserve only our one
    // resident for a transient readiness gap; never alter the vehicle rig.
    if !world.get::<AvatarRoot>(active.root).is_some_and(|r|r.key==active.key){return;}
    let mut stack=vec![active.root];let mut nodes=Vec::new();
    while let Some(e)=stack.pop(){
        if nodes.len()>=4096||world.get_entity(e).is_err(){destroy(world,active.root);return;}
        nodes.push(e);
        if let Some(children)=world.get::<Children>(e){
            if nodes.len()+stack.len()+children.len()>4096{destroy(world,active.root);return;}
            stack.extend(children.iter());
        }
    }
    world.entity_mut(active.root).insert(Visibility::Hidden);
    for e in nodes{if world.get::<InheritedVisibility>(e).is_some(){world.entity_mut(e).insert(InheritedVisibility::HIDDEN);}}
}
pub(super) fn clear(world:&mut World){
    gestures::clear(world);
    held_tools::clear(world);
    if world.contains_resource::<Presentation>(){world.resource_scope(|world,mut p:Mut<Presentation>|p.clear(world));}
    if let Some(mut s)=world.get_resource_mut::<RemoteFleetSeatRead>(){s.current=None;}
}
pub(super) fn install(app:&mut App){
    held_tools::install(app);
    gestures::install(app);
    app.init_resource::<Presentation>().init_resource::<RemoteFleetSeatRead>()
        .add_systems(Update,present.after(sync_snow).after(RemoteSeatPresent).after(crate::fleet::FleetArtSet::Joints)
            .after(crate::fleet::FleetArtSet::DriverView))
        .add_systems(PostUpdate,mask_local_driver.after(native_fleet::NativeFleetWoodReady)
            .after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}
