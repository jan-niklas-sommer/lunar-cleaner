//! E263: one original held winter-tool rig on the current authenticated
//! remote foot avatar. This is presentation only, not a second hand/eye,
//! tool authority, effect scheduler, aiming query or payable heat source.
use super::*;
use bevy::math::Affine3A;
use transport::{GuestEquipment,RemoteHostToolEquipment,SessionBinding,EQUIPMENT_IDS,DIRECT_COUNT};

const MAX_DISTANCE_M:f64=36.; // original held silhouette near observer; body LOD unchanged
const MAX_NODES:usize=512;
const MAX_PRIMITIVES:usize=32;
const MAX_VERTICES:usize=24_000;

#[derive(Clone,Copy)]
struct Rest{entity:Entity,pose:Transform}
#[derive(Clone,Copy)]
struct Arm{shoulder:Rest,elbow:Rest,hand:Rest,fingers:[Rest;8]}
#[derive(Clone,Copy)]
pub(super) struct ArmRig{arms:[Arm;2]}
fn finite_pose(p:&Transform)->bool{p.translation.is_finite()&&p.rotation.is_finite()
    &&(p.rotation.length_squared()-1.).abs()<1e-4&&p.scale.distance_squared(Vec3::ONE)<1e-8}
fn relative(w:&World,mut e:Entity,root:Entity)->Option<Affine3A>{
    let mut m=Affine3A::IDENTITY;
    for _ in 0..32{if e==root{return Some(m);}
        let t=w.get::<Transform>(e)?;if !finite_pose(t){return None;}m=t.compute_affine()*m;
        e=w.get::<ChildOf>(e)?.parent();
    }None
}
fn affine_matches(a:Affine3A,b:Affine3A)->bool{
    a.is_finite()&&b.is_finite()&&[Vec3::ZERO,Vec3::X,Vec3::Y,Vec3::Z].into_iter()
        .all(|p|a.transform_point3(p).distance_squared(b.transform_point3(p))<=1e-8)
}
impl ArmRig{
    /// Capture authored joint rest transforms before gait/swim ever touches
    /// them. Both original body variants and all three foot LODs have these
    /// exact metre-scale chain translations. No skin replacement or scaling.
    pub(super) fn bind(root:Entity,children:&Query<&Children>,nodes:&Query<(Option<&Name>,&Transform,Has<Mesh3d>)>,parents:&Query<&ChildOf>)->Option<Self>{
        let rest=|e:Entity|{let(_,t,_)=nodes.get(e).ok()?;finite_pose(t).then_some(Rest{entity:e,pose:*t})};
        let unique=|name:&str|{let mut found=None;for e in children.iter_descendants(root).take(MAX_NODES+1){
            if nodes.get(e).ok().and_then(|(n,_,_)|n).is_some_and(|n|n.as_str()==name){if found.replace(e).is_some(){return None;}}}found};
        let direct=|p:Entity,name:&str|{let mut found=None;for e in children.get(p).ok()?.iter(){
            if nodes.get(e).ok().and_then(|(n,_,_)|n).is_some_and(|n|n.as_str()==name){if found.replace(e).is_some(){return None;}}}found};
        let arm=|right:bool|->Option<Arm>{
            let side=if right{"R"}else{"L"};let sign=if right{1.}else{-1.};
            let shoulder=rest(unique(&format!("Joint_Shoulder_{side}"))?)?;
            let elbow=rest(unique(&format!("Joint_Elbow_{side}"))?)?;
            let hand=rest(unique(&format!("Joint_Hand_{side}"))?)?;
            if parents.get(elbow.entity).ok()?.parent()!=shoulder.entity||parents.get(hand.entity).ok()?.parent()!=elbow.entity
                ||!same_transform(&shoulder.pose,&Transform::from_xyz(0.28*sign,1.37,0.).with_rotation(Quat::from_rotation_z(0.16*sign)))
                ||!same_transform(&elbow.pose,&Transform::from_xyz(0.,-0.31,0.).with_rotation(Quat::from_rotation_x(0.23)))
                ||!same_transform(&hand.pose,&Transform::from_xyz(0.,-0.27,-0.015).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))){return None;}
            // Top-level shoulder may have a neutral glTF import wrapper.
            let mut parent=parents.get(shoulder.entity).ok()?.parent();let mut reaches_root=false;
            for _ in 0..16{if parent==root{reaches_root=true;break;}
                if !same_transform(nodes.get(parent).ok()?.1,&Transform::IDENTITY){return None;}
                parent=parents.get(parent).ok()?.parent();}
            if !reaches_root{return None;}
            let mut fingers=Vec::with_capacity(8);
            for i in 1..=4{let n=format!("Joint_Finger_{i}");let f=rest(direct(hand.entity,&n)?)?;
                let tip=rest(direct(f.entity,&format!("{n}_Tip"))?)?;fingers.extend([f,tip]);}
            Some(Arm{shoulder,elbow,hand,fingers:fingers.try_into().ok()?})
        };
        if children.iter_descendants(root).take(MAX_NODES+1).count()>MAX_NODES{return None;}
        Some(Self{arms:[arm(true)?,arm(false)?]})
    }
    fn current(self,w:&World,root:Entity)->bool{
        self.arms.into_iter().all(|a|{
            let ok=|r:Rest|descendant(w,r.entity,root)&&w.get::<Transform>(r.entity).is_some_and(|t|finite_pose(t)
                &&t.translation.distance_squared(r.pose.translation)<1e-8);
            [a.shoulder,a.elbow,a.hand].into_iter().chain(a.fingers).all(ok)
                &&w.get::<ChildOf>(a.elbow.entity).is_some_and(|p|p.parent()==a.shoulder.entity)
                &&w.get::<ChildOf>(a.hand.entity).is_some_and(|p|p.parent()==a.elbow.entity)
                &&relative(w,a.shoulder.entity,root).is_some_and(|m|m.transform_point3(Vec3::ZERO).distance_squared(a.shoulder.pose.translation)<1e-8)
        })
    }
    fn reset(self,w:&mut World,root:Entity){
        if !self.current(w,root){return;}
        for a in self.arms{for r in [a.shoulder,a.elbow,a.hand].into_iter().chain(a.fingers){
            if let Some(mut t)=w.get_mut::<Transform>(r.entity){*t=r.pose;}
        }}
    }
}

/// These are the original E226 neutral mount grip and outlet positions from
/// the supplied GLB headers. Runtime still reads real named original nodes,
/// mesh/source handles and their transforms, not synthetic outlet positions.
struct Terms{left:Option<Vec3>,tips:[Option<Vec3>;2],primitives:usize,vertices:usize}
fn terms(index:usize)->Option<Terms>{
    let v=Vec3::new;
    let(l,t,other,p,n)=match index{
        1=>(Some(v(-0.18,0.022,-0.043)),v(-0.13,0.022,-0.043),None,13,9263),
        2|3=>(None,v(0.,0.083,-0.045),None,if index==2{14}else{17},if index==2{9609}else{10834}),
        4=>(None,v(0.,0.045,-0.20),None,13,11322),
        5=>(None,v(0.,0.040,-0.48),None,13,11251),
        6=>(Some(v(-0.16,0.040,-0.25)),v(-0.15,0.040,-0.48),Some(v(0.15,0.040,-0.48)),12,11141),
        7=>(Some(v(-0.11,0.020,-0.18)),v(0.,0.06,-0.42),None,15,10442),
        8=>(Some(v(-0.17,0.040,-0.31)),v(0.,0.06,-0.60),None,18,12449),
        9=>(Some(v(-0.14,0.030,-0.23)),v(0.,0.06,-0.53),None,15,11535),
        10=>(Some(v(-0.14,0.030,-0.23)),v(0.,0.06,-0.46),None,23,12900),
        11=>(None,v(0.,0.06,-0.26),None,13,10737),
        12=>(Some(v(-0.13,0.030,-0.24)),v(0.,0.06,-0.56),None,17,9911),
        13=>(Some(v(-0.13,0.030,-0.24)),v(0.,0.06,-0.57),None,14,10901),
        _=>return None,
    };Some(Terms{left:l,tips:[Some(t),other],primitives:p,vertices:n})
}
fn path(index:usize)->Option<String>{Some(format!("models/e226/{}_lod0.glb",EQUIPMENT_IDS.get(index)?))}
fn source_label<A:Asset>(w:&World,h:&Handle<A>,path:&str,prefix:&str)->bool{
    w.get_resource::<AssetServer>().and_then(|a|a.get_path(h.id())).is_some_and(|p|p.source().as_str().is_none()
        &&p.path()==Path::new(path)&&p.label().is_some_and(|l|l.starts_with(prefix)))
}
fn instance_ready(w:&World,root:Entity,path:&str)->bool{
    w.get::<WorldAssetRoot>(root).is_some_and(|h|exact_asset(w,&h.0,path,"Scene0")
        &&w.get_resource::<AssetServer>().is_some_and(|s|s.is_loaded_with_dependencies(h.0.id())))
        &&w.get_resource::<bevy::world_serialization::WorldInstanceSpawner>().is_some_and(|s|w.get::<bevy::world_serialization::WorldInstance>(root)
            .is_some_and(|i|s.instance_is_ready(**i)))
}
#[derive(Clone,Copy)]
struct Marker{entity:Entity,pose:Affine3A,name:&'static str}
#[derive(Clone,Copy)]
struct Primitive{entity:Entity,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,pose:Affine3A,low:Vec3,high:Vec3}
struct Geometry{grips:[Option<Marker>;2],tips:[Option<Marker>;2],primitives:Vec<Primitive>}
impl Geometry{
    fn bind(w:&mut World,root:Entity,index:usize,path:&str)->Option<Self>{
        let t=terms(index)?;
        if !instance_ready(w,root,path){return None;}
        let mut stack=vec![root];let mut nodes=Vec::new();while let Some(e)=stack.pop(){
            if nodes.len()>=MAX_NODES{return None;}nodes.push(e);if let Some(c)=w.get::<Children>(e){stack.extend(c.iter());}}
        let mut slots=[None;5];let mut primitives=Vec::new();let mut vertices=0usize;
        const NAMES:[&str;5]=["Ground","Grip_R","Grip_L","Effect","Effect_L"];
        let expected=[Some(Vec3::ZERO),Some(Vec3::ZERO),t.left,t.tips[0],t.tips[1]];
        for e in nodes.into_iter().filter(|e|*e!=root){
            let pose=relative(w,e,root)?;
            if let Some(name)=w.get::<Name>(e){
                if let Some(i)=NAMES.iter().position(|k|*k==name.as_str()){
                    if slots[i].is_some()||!affine_matches(pose,Affine3A::from_translation(expected[i]?)){return None;}
                    slots[i]=Some(Marker{entity:e,pose,name:NAMES[i]});
                }
            }
            let Some(mesh)=w.get::<Mesh3d>(e)else{continue;};let material=&w.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
            if primitives.len()>=MAX_PRIMITIVES||w.get::<SkinnedMesh>(e).is_some()||!source_label(w,&mesh.0,path,"Mesh")||!source_label(w,material,path,"Material")
                ||w.get_resource::<Assets<StandardMaterial>>()?.get(material.id()).is_none(){return None;}
            let data=w.get_resource::<Assets<Mesh>>()?.get(mesh.0.id())?;
            let VertexAttributeValues::Float32x3(p)=data.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
            vertices=vertices.checked_add(p.len())?;if p.is_empty()||vertices>MAX_VERTICES{return None;}
            let mut low=Vec3::splat(f32::INFINITY);let mut high=Vec3::splat(f32::NEG_INFINITY);
            for v in p{let q=pose.transform_point3(Vec3::from_array(*v));if !q.is_finite(){return None;}low=low.min(q);high=high.max(q);}
            primitives.push(Primitive{entity:e,mesh:mesh.0.id(),material:material.id(),pose,low,high});
        }
        if slots.iter().zip(expected).any(|(s,x)|s.is_some()!=x.is_some())||primitives.len()!=t.primitives||vertices!=t.vertices{return None;}
        for p in &primitives{w.entity_mut(p.entity).insert(SceneContactTag::Ignore);}
        Some(Self{grips:[slots[1],slots[2]],tips:[slots[3],slots[4]],primitives})
    }
    fn current(&self,w:&World,root:Entity,path:&str,global:Option<Affine3A>)->bool{
        instance_ready(w,root,path)&&self.grips.into_iter().chain(self.tips).flatten().all(|m|w.get::<Name>(m.entity).is_some_and(|n|n.as_str()==m.name)&&relative(w,m.entity,root).is_some_and(|a|affine_matches(a,m.pose))
            &&global.is_none_or(|g|w.get::<GlobalTransform>(m.entity).is_some_and(|a|affine_matches(a.affine(),g*m.pose))))
            &&self.primitives.iter().all(|p|w.get::<Mesh3d>(p.entity).is_some_and(|m|m.0.id()==p.mesh&&source_label(w,&m.0,path,"Mesh"))
                &&w.get::<MeshMaterial3d<StandardMaterial>>(p.entity).is_some_and(|m|m.0.id()==p.material&&source_label(w,&m.0,path,"Material"))
                &&w.get_resource::<Assets<Mesh>>().is_some_and(|m|m.get(p.mesh).is_some())&&w.get_resource::<Assets<StandardMaterial>>().is_some_and(|m|m.get(p.material).is_some())
                &&w.get::<SceneContactTag>(p.entity)==Some(&SceneContactTag::Ignore)&&relative(w,p.entity,root).is_some_and(|a|affine_matches(a,p.pose))
                &&global.is_none_or(|g|visible(w,p.entity)&&w.get::<GlobalTransform>(p.entity).is_some_and(|a|affine_matches(a.affine(),g*p.pose))))
    }
}
#[derive(Clone,Copy)]
struct Surface{entity:Entity,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>}
#[derive(Clone,Copy)]
struct ArmSurfaces{palms:[Surface;2],sleeves:Surface}
impl ArmSurfaces{
    fn bind(w:&World,arms:ArmRig,root:Entity,path:&str)->Option<Self>{
        let mut palms=[None;2];let mut sleeves=None;let mut stack=vec![root];let mut count=0;
        while let Some(e)=stack.pop(){count+=1;if count>MAX_NODES{return None;}
            if let Some(ch)=w.get::<Children>(e){stack.extend(ch.iter());}
            let Some(skin)=w.get::<SkinnedMesh>(e)else{continue;};let Some(n)=w.get::<GltfMeshName>(e)else{continue;};let Some(mat)=w.get::<GltfMaterialName>(e)else{continue;};
            let mesh=&w.get::<Mesh3d>(e)?.0;let material=&w.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
            if !source_label(w,mesh,path,"Mesh")||!source_label(w,material,path,"Material"){continue;}
            let value=Surface{entity:e,mesh:mesh.id(),material:material.id()};
            if n.0.as_str()=="Art / Palm"&&mat.0.as_str()=="HandLeder"{for(i,a)in arms.arms.iter().enumerate(){if skin.joints.contains(&a.hand.entity){palms[i]=Some(value);}}}
            if n.0.as_str()=="Kleidung"&&mat.0.as_str()=="Jacke"&&arms.arms.iter().all(|a|[a.shoulder,a.elbow,a.hand].into_iter().all(|r|skin.joints.contains(&r.entity))){sleeves=Some(value);}
        }
        Some(Self{palms:[palms[0]?,palms[1]?],sleeves:sleeves?})
    }
    fn current(self,w:&World,arms:ArmRig,root:Entity,path:&str,propagated:bool)->bool{
        let check=|s:Surface,rig:&[Entity]|{
            descendant(w,s.entity,root)&&w.get::<Mesh3d>(s.entity).is_some_and(|m|m.0.id()==s.mesh&&source_label(w,&m.0,path,"Mesh"))
                &&w.get::<MeshMaterial3d<StandardMaterial>>(s.entity).is_some_and(|m|m.0.id()==s.material&&source_label(w,&m.0,path,"Material"))
                &&w.get_resource::<Assets<Mesh>>().is_some_and(|m|m.get(s.mesh).is_some())&&w.get_resource::<Assets<StandardMaterial>>().is_some_and(|m|m.get(s.material).is_some())
                &&w.get::<SkinnedMesh>(s.entity).is_some_and(|skin|rig.iter().all(|e|skin.joints.contains(e))
                    &&w.get_resource::<Assets<SkinnedMeshInverseBindposes>>().and_then(|a|a.get(&skin.inverse_bindposes)).is_some_and(|m|m.len()==skin.joints.len()))
                &&(!propagated||visible(w,s.entity))
        };
        self.palms.into_iter().zip(arms.arms).all(|(s,a)|check(s,&[a.hand.entity,a.fingers[0].entity,a.fingers[1].entity,a.fingers[4].entity,a.fingers[5].entity]))
            &&check(self.sleeves,&arms.arms.into_iter().flat_map(|a|[a.shoulder.entity,a.elbow.entity,a.hand.entity]).collect::<Vec<_>>())
    }
}

#[derive(Clone,Copy)]
struct ArmPose{shoulder:Quat,elbow:Quat,hand:Quat,wrist:Vec3}
fn solve(a:Arm,wrist:Vec3,hand:Quat,side:f32)->Option<ArmPose>{
    // Closed two-bone cosmetic IK, using the original imported lengths and
    // immutable local translations. Elbow plane bends outward/down, never
    // moves a joint origin or changes actual body position.
    let at=a.shoulder.pose.translation;let up=a.elbow.pose.translation;let fore=a.hand.pose.translation;
    let(l,r)=(up.length(),fore.length());let to=wrist-at;let d=to.length();let axis=to.try_normalize()?;
    if !d.is_finite()||d<0.13||d>l+r-0.012{return None;}
    let pole=Vec3::new(side*0.9,-1.,0.22);let bend=(pole-axis*pole.dot(axis)).try_normalize()?;
    let along=(d*d+l*l-r*r)/(2.*d);let h=(l*l-along*along).max(0.).sqrt();let elbow=at+axis*along+bend*h;
    let shoulder=(Quat::from_rotation_arc(a.shoulder.pose.rotation*up.try_normalize()?,(elbow-at).try_normalize()?)*a.shoulder.pose.rotation).normalize();
    let neutral=shoulder*a.elbow.pose.rotation;
    let elbow_root=(Quat::from_rotation_arc(neutral*fore.try_normalize()?,(wrist-elbow).try_normalize()?)*neutral).normalize();
    let local_elbow=(shoulder.inverse()*elbow_root).normalize();let local_hand=(elbow_root.inverse()*hand).normalize();
    let actual=at+shoulder*up+elbow_root*fore;
    if ![shoulder,local_elbow,local_hand].into_iter().all(|q|q.is_finite()&&(q.length_squared()-1.).abs()<1e-4)
        ||actual.distance_squared(wrist)>1e-8{return None;}
    Some(ArmPose{shoulder,elbow:local_elbow,hand:local_hand,wrist})
}
fn pad(index:usize,i:usize)->Vec3{
    // Exact neutral E226 closed winter-glove offsets; no second glove mesh.
    match(index,i){(1,1)=>Vec3::new(-0.066,-0.016,-0.026),(1,0)=>Vec3::new(0.057,0.006,-0.026),
        (2|3,_)=>Vec3::new(0.047,-0.020,-0.012),(_,0)=>Vec3::new(0.039,-0.062,0.010),_=>Vec3::new(-0.039,-0.056,-0.008)}
}
#[derive(Clone,Copy)]
struct HeldPose{mount:Transform,arms:[Option<ArmPose>;2]}
fn box_clear(mount:Transform,geometry:&Geometry)->bool{
    // Conservative central neutral jacket/head exclusion from original
    // silhouette metadata. Test actual imported individual primitive bounds,
    // not one enclosing box for an asymmetric two-handed prop. Actual visual
    // and near-wall acceptance remains required; no gameplay collider.
    let body=[(Vec3::new(-0.205,0.78,-0.228),Vec3::new(0.205,1.48,0.185)),
        (Vec3::new(-0.165,1.48,-0.215),Vec3::new(0.165,1.94,0.16))];
    geometry.primitives.iter().all(|p|{
        let mut low=Vec3::splat(f32::INFINITY);let mut high=Vec3::splat(f32::NEG_INFINITY);
        for x in [p.low.x,p.high.x]{for y in [p.low.y,p.high.y]{for z in [p.low.z,p.high.z]{
            let q=mount.transform_point(Vec3::new(x,y,z));low=low.min(q);high=high.max(q);}}}
        low.is_finite()&&high.is_finite()&&body.iter().all(|(a,b)|high.cmplt(*a).any()||low.cmpgt(*b).any())
    })
}
fn placement(arms:ArmRig,geometry:&Geometry,index:usize,rotation:Quat,prior:Option<Vec3>)->Option<HeldPose>{
    let bilateral=geometry.grips[1].is_some();
    // Real arm reach wins over any requested cosmetic view. A moderate
    // forward/chest hold is sought with no scaling or go-through-body fallback.
    let candidates=[Vec3::new(0.22,1.24,-0.30),Vec3::new(0.25,1.31,-0.26),Vec3::new(0.19,1.36,-0.23),
        Vec3::new(0.28,1.26,-0.24),Vec3::new(0.30,1.20,-0.30),Vec3::new(0.16,1.33,-0.23),
        Vec3::new(0.26,1.36,-0.22),Vec3::new(0.31,1.13,-0.34),Vec3::new(0.12,1.29,-0.245),
        Vec3::new(0.33,1.34,-0.24),Vec3::new(0.28,1.38,-0.24),Vec3::new(0.24,1.15,-0.37)];
    // The bilateral original shoulder hold may cant inward toward the center
    // of the body. Prefer the actual confirmed camera bearing; if necessary
    // use a small comfortable neutral inward hold, not a fictional hit ray.
    let yaw=if bilateral{[0.,0.22,0.42,0.58]}else{[0.,0.,0.,0.]};
    for angle in yaw.into_iter().take(if bilateral{4}else{1}){
      let rotation=(rotation*Quat::from_rotation_y(angle)).normalize();
      for pos in prior.into_iter().chain(candidates){
        let mount=Transform::from_translation(pos).with_rotation(rotation);
        let solve_arm=|i:usize|->Option<ArmPose>{let grip:Vec3=geometry.grips[i]?.pose.translation.into();
            solve(arms.arms[i],mount.transform_point(grip+pad(index,i)),rotation,if i==0{1.}else{-1.})};
        let Some(right)=solve_arm(0)else{continue;};let left=solve_arm(1);
        if bilateral!=left.is_some()||!box_clear(mount,geometry){continue;}
        return Some(HeldPose{mount,arms:[Some(right),left]});
      }
    }None
}
fn apply(w:&mut World,rig:ArmRig,pose:HeldPose,index:usize){
    for(i,(a,posed))in rig.arms.into_iter().zip(pose.arms).enumerate(){
        let Some(p)=posed else{continue;};
        for(r,q)in [(a.shoulder,p.shoulder),(a.elbow,p.elbow),(a.hand,p.hand)]{if let Some(mut t)=w.get_mut::<Transform>(r.entity){t.rotation=q;}}
        let curl=match index{1=>0.30,2|3=>0.44,_=>0.62};let side=if i==0{1.}else{-1.};
        for(j,f)in a.fingers.into_iter().enumerate(){if let Some(mut t)=w.get_mut::<Transform>(f.entity){
            let angle=if j<2&&i==0&&index>3{0.36}else{curl};t.rotation=Quat::from_rotation_y(side*angle*if j%2==1{0.76}else{1.});}}
    }
}
/// These are distinct actual observation namespaces. In particular an
/// authenticated Host selection is never cast to a Guest purchase/equip token.
#[derive(Clone,Copy,PartialEq,Eq)]
enum ObservedEquipment{Guest(GuestEquipment),Host{host_session:u64,equipped:RemoteHostToolEquipment}}
impl ObservedEquipment{fn index(self)->usize{match self{Self::Guest(e)=>usize::from(e.index),Self::Host{equipped,..}=>usize::from(equipped.index)}}}
#[derive(Clone,Copy,PartialEq,Eq)]
struct GripKey{avatar:Key,root:Entity,lod:u8,binding:SessionBinding,equipped:ObservedEquipment}
#[derive(Clone,Copy)]
struct Read{key:GripKey,body:WireBodyPose,target:Target,frame:LocalFrame,arms:ArmRig,rotation:Quat}
fn selected(w:&World)->Option<Read>{
    let play=w.get_resource::<NativeSessionPlay>()?;
    if play.shop||play.fatal_visual||play.bridge.fault().is_some()
        ||w.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden())
        ||w.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input()){return None;}
    let target=current(w)?;let resident=w.get_resource::<Presentation>()?.active?;
    if resident.key!=target.key||target.distance>MAX_DISTANCE_M
        ||w.get::<AvatarRoot>(resident.root)?.key!=resident.key||w.get::<ChildOf>(resident.root).is_some()
        ||w.get::<Visibility>(resident.root)!=Some(&Visibility::Inherited)||!same_transform(w.get::<Transform>(resident.root)?,&target.pose){return None;}
    let hud=play.controls.hud(&play.bridge).ok()?;let body=hud.confirmed_remote_pose?;
    let (binding,equipped)=match play.bridge.role(){
        SessionRole::Host if target.key.kind==Kind::GuestFoot=>{
            let peer=hud.authoritative_remote_pose?;let binding=peer.binding;
            if body!=global_coop_adapter::body_pose_from_peer(&peer){return None;}
            let eq=play.bridge.host_guest_equipment(binding)?;let index=usize::from(eq.index);
            let mode=if play.bridge.configured_heat_capability(){transport::EquipmentWireMode::ConfiguredV10}else{transport::EquipmentWireMode::DirectV9};
            let economy=play.bridge.economy()?;let tool=economy.tools().get(index)?;
            if !eq.validate_for(mode)||!economy.is_owned(index)||!tool.supported||tool.id!=*EQUIPMENT_IDS.get(index)?
                ||matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_))!=(index>=DIRECT_COUNT){return None;}
            (binding,ObservedEquipment::Guest(eq))
        }
        SessionRole::Guest if target.key.kind==Kind::HostFoot=>{
            // V13 has its own actual Host session/selection lease. The
            // immutable display catalog does not depend on the local Guest
            // equipment lane. The actual controls read also denies a V6
            // Driver, missing/older fleet foot frame or expired Host stamp.
            let(binding,stamp)=play.bridge.remote_host_tool_stamp()?;
            let eq=stamp.equipment()?;
            let tool=play.controls.remote_host_display_tool(&play.bridge,binding,stamp)?;
            if hud.confirmed_pose_sequence.is_none()||hud.confirmed_local_pose.is_none()
                ||play.bridge.confirmed_guest_remote_foot_pose()!=Some(&body)||tool.id!=*EQUIPMENT_IDS.get(usize::from(eq.index))?{return None;}
            (binding,ObservedEquipment::Host{host_session:stamp.host_session,equipped:eq})
        }
        _=>return None,
    };
    if binding.world!=target.key.world||binding.session!=target.key.session||binding.peer!=preview_coop::GUEST_PEER
        ||hud.guest_session!=Some(binding.session)||body.crouched||!body.grounded||native_swim::occupied_hands(w,&body)
        ||terms(equipped.index()).is_none(){return None;}
    let dir=DVec3::from_array(body.foot_body).try_normalize()?;
    // Exact classification only; no terrain normal is consumed by this
    // admission gate, and an invalid direction still returns None.
    if w.get_resource::<WorldView>()?.terrain.water_kind(dir)?!=terrain::WaterKind::Dry{return None;}
    let frame=w.get_resource::<Pilot>()?.frame;
    let camera=global_coop_adapter::body_pose_camera(&body);let local=|v:DVec3|(target.pose.rotation.inverse()*frame.vector_to_local(v).as_vec3()).try_normalize();
    let(forward,up,right)=(local(camera.forward)?,local(camera.up)?,local(camera.right)?);
    if forward.dot(up).abs()>1e-4||forward.dot(right).abs()>1e-4||up.dot(right).abs()>1e-4{return None;}
    let rotation=Transform::IDENTITY.looking_to(forward,up).rotation;
    if !rotation.is_finite()||(rotation*Vec3::X).dot(right)<0.9999{return None;}
    let arms=w.get::<AvatarReady>(resident.root)?.arms?;
    if !arms.current(w,resident.root)||!instance_ready(w,resident.root,&resident.key.kind.model(resident.lod)){return None;}
    Some(Read{key:GripKey{avatar:resident.key,root:resident.root,lod:resident.lod,binding,equipped},body,target,frame,arms,rotation})
}
struct Held{key:GripKey,root:Entity,path:String,geometry:Option<Geometry>,surfaces:ArmSurfaces,failed:bool,last:Option<Vec3>}
#[derive(Clone,Copy)]
struct Applied{key:GripKey,arms:ArmRig,pose:HeldPose}
#[derive(Resource,Default)]
struct HeldPresentation{held:Option<Held>,applied:Option<Applied>}
impl HeldPresentation{
    fn restore(&mut self,w:&mut World){if let Some(a)=self.applied.take(){
        if w.get::<AvatarRoot>(a.key.root).is_some_and(|r|r.key==a.key.avatar){a.arms.reset(w,a.key.root);}
        if let Some(h)=&self.held{if let Some(mut v)=w.get_mut::<Visibility>(h.root){*v=Visibility::Hidden;}}
    }}
    fn clear(&mut self,w:&mut World){self.restore(w);if let Some(h)=self.held.take(){if w.get_entity(h.root).is_ok(){let _=w.despawn(h.root);}}}
    fn tick(&mut self,w:&mut World,read:Option<Read>){
        self.restore(w);let Some(r)=read else{self.clear(w);return;};
        if self.held.as_ref().is_some_and(|h|h.key!=r.key||w.get_entity(h.root).is_err()){self.clear(w);}
        let index=r.key.equipped.index();
        if self.held.is_none(){
            let Some(path)=path(index)else{return;};let Some(surfaces)=ArmSurfaces::bind(w,r.arms,r.key.root,&r.key.avatar.kind.model(r.key.lod))else{return;};
            let asset=scene(w.resource::<AssetServer>(),path.clone());
            let root=w.spawn((Name::new(format!("E263 remote original {}",EQUIPMENT_IDS[index])),asset,ChildOf(r.key.root),Transform::IDENTITY,Visibility::Hidden,SceneContactTag::Ignore)).id();
            self.held=Some(Held{key:r.key,root,path,geometry:None,surfaces,failed:false,last:None});
        }
        let Some(h)=self.held.as_mut()else{return;};
        if h.failed||!instance_ready(w,h.root,&h.path){return;}
        if h.geometry.is_none(){h.geometry=Geometry::bind(w,h.root,index,&h.path);if h.geometry.is_none(){h.failed=true;return;}}
        let Some(g)=h.geometry.as_ref()else{return;};
        if w.get::<ChildOf>(h.root).is_none_or(|p|p.parent()!=r.key.root)||!g.current(w,h.root,&h.path,None)
            ||!h.surfaces.current(w,r.arms,r.key.root,&r.key.avatar.kind.model(r.key.lod),false){return;}
        let Some(pose)=placement(r.arms,g,index,r.rotation,h.last)else{h.last=None;return;};
        apply(w,r.arms,pose,index);w.entity_mut(h.root).insert((pose.mount,Visibility::Inherited));
        h.last=Some(pose.mount.translation);self.applied=Some(Applied{key:r.key,arms:r.arms,pose});
    }
}
pub(super) fn restore_previous(w:&mut World){if w.contains_resource::<HeldPresentation>(){w.resource_scope(|w,mut s:Mut<HeldPresentation>|s.restore(w));}}
pub(super) fn clear(w:&mut World){if w.contains_resource::<HeldPresentation>(){w.resource_scope(|w,mut s:Mut<HeldPresentation>|s.clear(w));}}
fn present(w:&mut World){let r=selected(w);w.resource_scope(|w,mut s:Mut<HeldPresentation>|s.tick(w,r));}
pub(super) fn install(app:&mut App){app.init_resource::<HeldPresentation>()
    .add_systems(Update,present.after(super::present).after(native_swim::present_partner));}

/// Actual propagated original named outlet. `point` and `forward` are in
/// the existing LocalFrame, not a camera or a guessed ray/contact endpoint.
#[derive(Clone,Copy)]
pub(crate) struct OriginalHeldOutlet{pub point:Vec3,pub forward:Vec3}
#[derive(Clone,Copy)]
pub(crate) struct OriginalHeldToolOutlets{pub id:&'static str,pub frame:LocalFrame,pub body:WireBodyPose,pub outlets:[Option<OriginalHeldOutlet>;2]}
/// Native effect observer reads this only after real transform/visibility
/// propagation. It still needs its own actual accepted-event/scene-open proof.
pub(crate) fn original_tool_outlets(w:&World,binding:SessionBinding,equipped:GuestEquipment)->Option<OriginalHeldToolOutlets>{
    original_observed_outlets(w,binding,ObservedEquipment::Guest(equipped))
}
/// Distinct authenticated V13 Host equipment/session, never a converted Guest
/// selection. Hauch has no V13 held prop. The same one current original rig
/// and propagated joint/primitive proof are required in either direction.
pub(crate) fn original_remote_host_tool_outlets(w:&World,binding:SessionBinding,host_session:u64,equipped:RemoteHostToolEquipment)->Option<OriginalHeldToolOutlets>{
    original_observed_outlets(w,binding,ObservedEquipment::Host{host_session,equipped})
}
fn original_observed_outlets(w:&World,binding:SessionBinding,equipped:ObservedEquipment)->Option<OriginalHeldToolOutlets>{
    let r=selected(w)?;if r.key.binding!=binding||r.key.equipped!=equipped{return None;}
    let s=w.get_resource::<HeldPresentation>()?;let h=s.held.as_ref()?;let a=s.applied?;let g=h.geometry.as_ref()?;
    if h.failed||h.key!=r.key||a.key!=r.key||!visible(w,r.key.root)||!visible(w,h.root)
        ||w.get::<ChildOf>(h.root)?.parent()!=r.key.root||!same_transform(w.get::<Transform>(h.root)?,&a.pose.mount)
        ||!h.surfaces.current(w,r.arms,r.key.root,&r.key.avatar.kind.model(r.key.lod),true){return None;}
    let root=w.get::<GlobalTransform>(r.key.root)?.affine();let mount=w.get::<GlobalTransform>(h.root)?.affine();
    if !affine_matches(root,r.target.pose.compute_affine())||!affine_matches(mount,root*a.pose.mount.compute_affine())||!g.current(w,h.root,&h.path,Some(mount)){return None;}
    for(arm,p)in r.arms.arms.into_iter().zip(a.pose.arms){let Some(p)=p else{continue;};
        let expect=root*Transform::from_translation(p.wrist).with_rotation(a.pose.mount.rotation).compute_affine();
        if !affine_matches(w.get::<GlobalTransform>(arm.hand.entity)?.affine(),expect){return None;}
    }
    let mut outlets=[None;2];for(i,m)in g.tips.into_iter().enumerate(){let Some(m)=m else{continue;};let actual=w.get::<GlobalTransform>(m.entity)?.affine();
        let point=actual.transform_point3(Vec3::ZERO);let forward=actual.transform_vector3(Vec3::NEG_Z).try_normalize()?;
        if !point.is_finite()||!forward.is_finite(){return None;}
        outlets[i]=Some(OriginalHeldOutlet{point,forward});
    }
    Some(OriginalHeldToolOutlets{id:EQUIPMENT_IDS[equipped.index()],frame:r.frame,body:r.body,outlets})
}
