//! E249 original remote body presentation. Every pose is the current actual
//! authenticated camera/foot read (or visible V6 driver-pelvis seat). No local
//! prediction, second controller, collision, economy or contact authority.
use super::*;
use crate::transport::{BodyPose as WireBodyPose,HostPresence};
use bevy::world_serialization::WorldInstanceReady;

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
enum Kind{HostFoot,GuestFoot,HostSeated(u64)}
impl Kind{
    fn seated(self)->bool{matches!(self,Self::HostSeated(_))}
    fn stem(self)->&'static str{match self{Self::HostFoot=>"host",Self::GuestFoot=>"guest",Self::HostSeated(_)=>"host_seated"}}
    fn model(self,lod:u8)->String{let suffix=match lod{0=>"",1=>"_lod1",_=>"_lod2"};format!("models/player/{}{suffix}.glb",self.stem())}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Key{visual_generation:u64,world:replica::WorldIdentity,session:u64,kind:Kind}
#[derive(Component)]
struct AvatarRoot{key:Key}
#[derive(Clone,Copy)]
struct RestJoint{entity:Entity,rotation:Quat}
const JOINTS:[&str;7]=["Joint_Head","Joint_Shoulder_L","Joint_Shoulder_R","Joint_Hip_L","Joint_Hip_R","Joint_Knee_L","Joint_Knee_R"];
#[derive(Component,Clone,Copy)]
struct AvatarReady{joints:[RestJoint;JOINTS.len()]}
#[derive(Clone,Copy)]
struct Resident{root:Entity,key:Key,lod:u8}
struct Pending{key:Key,lod:u8,asset:WorldAssetRoot,root:Option<Entity>}
#[derive(Resource,Default)]
struct Presentation{active:Option<Resident>,pending:Option<Pending>,motion:StepMotion}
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
fn loaded(ready:On<WorldInstanceReady>,roots:Query<&AvatarRoot>,children:Query<&Children>,nodes:Query<(Option<&Name>,&Transform,Has<Mesh3d>)>,mut commands:Commands){
    let Ok(root)=roots.get(ready.entity)else{return;};
    let mut anchors=[0usize;3];let mut drawable=0usize;let mut valid=true;
    let mut joints=[None;JOINTS.len()];
    let required=if root.key.kind.seated(){["Ground","Pilot_Pelvis","PilotCamera"]}else{["Ground","Camera",""]};
    for child in children.iter_descendants(ready.entity){
        let Ok((name,transform,mesh))=nodes.get(child)else{continue;};
        if mesh{drawable+=1;commands.entity(child).insert(SceneContactTag::Ignore);}
        let Some(n)=name else{continue;};
        if let Some(i)=required.iter().position(|k|!k.is_empty()&&*k==n.as_str()){
            anchors[i]+=1;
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
        commands.entity(ready.entity).insert(AvatarReady{joints:joints.map(|j|j.expect("validated original joint"))});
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
fn lod(distance:f64,previous:Option<u8>)->u8{
    match previous{Some(0) if distance<9.75=>0,Some(1) if (8.25..31.5).contains(&distance)=>1,
        Some(2) if distance>=28.5=>2,_ if distance<9.=>0,_ if distance<30.=>1,_=>2}
}
fn destroy(world:&mut World,root:Entity){let _=world.despawn(root);}
impl Presentation{
    fn clear(&mut self,world:&mut World){
        if let Some(a)=self.active.take(){destroy(world,a.root);}
        if let Some(root)=self.pending.take().and_then(|p|p.root){destroy(world,root);}
        self.motion=StepMotion::default();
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
                p.root=Some(world.spawn((Name::new(format!("E249 remote {:?} lod{wanted}",t.key.kind)),AvatarRoot{key:t.key},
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
    let target=current(world);
    world.resource_scope(|world,mut p:Mut<Presentation>|p.tick(world,target));
}
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<Presentation>(){world.resource_scope(|world,mut p:Mut<Presentation>|p.clear(world));}
    if let Some(mut s)=world.get_resource_mut::<RemoteFleetSeatRead>(){s.current=None;}
}
pub(super) fn install(app:&mut App){
    app.init_resource::<Presentation>().init_resource::<RemoteFleetSeatRead>()
        .add_systems(Update,present.after(sync_snow).after(RemoteSeatPresent).after(crate::fleet::FleetArtSet::Joints));
}
