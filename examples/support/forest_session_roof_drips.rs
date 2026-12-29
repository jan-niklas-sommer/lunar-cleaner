//! One tiny optional E251 draw from the existing paid/confirmed object
//! coating journal, actual settled roof and live paired original support.
//! No second frost/state/physics, receiver material or source geometry write.
use super::*;
use bevy::{asset::RenderAssetUsages,camera::primitives::Aabb,light::NotShadowCaster,
    mesh::PrimitiveTopology};
use global_building_frost_deform::{RoofDripPath,RoofDripWitness};

const MAX_DROPS:usize=4;
const MAX_PENDING:usize=8;
const MAX_TRIANGLE_READS:usize=8192;
const WAIT_S:f64=2.3;
const LIFE_S:f64=0.56;
const RANGE_M:f64=12.;

#[derive(Clone,Copy)]
struct Pending {receipt:ObjectWetChange,root:Entity,scene:Entity,started:f64,next:f64}
struct Active {pending:Pending,proof:RoofDripWitness,begun:f64}
#[derive(Component)]
struct RoofDrops;
struct Slot {entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>}
#[derive(Default)]
pub(super) struct RoofDripState {
    pending:Vec<Pending>,active:Vec<Active>,slot:Option<Slot>,
}
#[derive(Default)]
struct Batch {positions:Vec<[f32;3]>,normals:Vec<[f32;3]>,colors:Vec<[f32;4]>}
impl Batch {
    fn face(&mut self,a:Vec3,b:Vec3,c:Vec3,alpha:f32){
        let Some(n)=(b-a).cross(c-a).try_normalize()else{return;};
        let pigment=Vec3::new(0.52,0.82,0.92).extend(alpha).to_array();
        for p in [a,b,c]{self.positions.push(p.to_array());self.normals.push(n.to_array());self.colors.push(pigment);}
    }
    fn drop(&mut self,frame:LocalFrame,path:RoofDripPath,age:f32){
        let p=frame.body_to_local(path.start_body.lerp(path.end_body,f64::from(age*age))).as_vec3();
        let Some(up)=frame.vector_to_local(path.normal_body).as_vec3().try_normalize()else{return;};
        let Some(axis)=frame.vector_to_local(path.end_body-path.start_body).as_vec3().try_normalize()else{return;};
        let Some(side)=axis.cross(up).try_normalize()else{return;};
        if !p.is_finite()||!age.is_finite(){return;}
        let alpha=0.72*(age/0.12).clamp(0.,1.)*((1.-age)/0.28).clamp(0.,1.);
        if alpha<=0.{return;}
        // A genuine tiny three-dimensional drop, just above the exact wet
        // shingle triangle, pointing downhill, never an airborne guess.
        let center=p+up*0.0045;
        let a=center-axis*0.005;let b=center+axis*0.005;
        let ring=|i:usize|{
            let t=i as f32*std::f32::consts::TAU/8.;
            center-axis*0.0007+side*(0.0038*t.cos())+up*(0.0034*t.sin())
        };
        for i in 0..8 {
            self.face(a,ring((i+1)%8),ring(i),alpha);
            self.face(b,ring(i),ring((i+1)%8),alpha);
        }
    }
    fn mesh(self)->Mesh{
        Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,self.colors)
    }
}
fn owns(w:&World,s:&Slot)->bool{
    w.get::<RoofDrops>(s.entity).is_some()&&w.get::<ChildOf>(s.entity).is_none()
        &&w.get::<Mesh3d>(s.entity).is_some_and(|m|m.0.id()==s.mesh.id())
        &&w.get::<MeshMaterial3d<StandardMaterial>>(s.entity).is_some_and(|m|m.0.id()==s.material.id())
        &&w.get::<Transform>(s.entity)==Some(&Transform::IDENTITY)
        &&w.get::<SceneContactTag>(s.entity)==Some(&SceneContactTag::Ignore)
}
fn receiver(w:&World,owned:&BTreeMap<Entity,WetReceiver>,e:Entity,p:Pending)->bool{
    owned.get(&e).is_some_and(|r|r.id==p.receipt.id&&r.root==p.root&&r.scene==p.scene
        &&w.get::<WetReceiver>(e).is_some_and(|t|same_receiver(t,r))
        &&w.get::<Mesh3d>(e).is_some_and(|m|m.id()==r.mesh)
        &&w.get::<MeshMaterial3d<WetMaterial>>(e).is_some_and(|m|m.0.id()==r.own.id())
        &&visible(w,e))
}
impl RoofDripState {
    pub(super) fn offer(&mut self,c:ObjectWetChange,root:Entity,scene:Entity,now:f64){
        if self.pending.len()>=MAX_PENDING||!matches!(c.id,DecorId::Building(_))
            ||c.changed.new_radius_m<=c.changed.old_radius_m||!now.is_finite(){return;}
        self.pending.push(Pending{receipt:c,root,scene,started:now,next:now+0.36});
    }
    fn hide(&self,w:&mut World){
        if let Some(s)=self.slot.as_ref().filter(|s|owns(w,s)){
            w.entity_mut(s.entity).insert((Visibility::Hidden,InheritedVisibility::HIDDEN));
        }
    }
    pub(super) fn clear(&mut self,w:&mut World){self.pending.clear();self.active.clear();self.hide(w);}
    fn upload(&mut self,w:&mut World,batch:Batch){
        let Some(bounds)=Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array))else{self.hide(w);return;};
        if batch.positions.is_empty()||batch.positions.len()>MAX_DROPS*48
            ||!w.contains_resource::<Assets<Mesh>>()||!w.contains_resource::<Assets<StandardMaterial>>(){self.hide(w);return;}
        let mesh=batch.mesh();
        if let Some(s)=self.slot.as_ref(){
            if !owns(w,s){return;}
            if !w.resource::<Assets<StandardMaterial>>().contains(s.material.id()){self.hide(w);return;}
            let changed={let mut meshes=w.resource_mut::<Assets<Mesh>>();if let Some(mut target)=meshes.get_mut(s.mesh.id()){
                *target=mesh;true
            }else{false}};
            if !changed{self.hide(w);return;}
            w.entity_mut(s.entity).insert((bounds,Visibility::Inherited,InheritedVisibility::VISIBLE));
        }else{
            let mesh=w.resource_mut::<Assets<Mesh>>().add(mesh);
            let material=w.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{
                base_color:Color::WHITE,perceptual_roughness:0.22,metallic:0.,
                alpha_mode:AlphaMode::Blend,cull_mode:None,..default()
            });
            let entity=w.spawn((Name::new("E251 confirmed roof drops"),RoofDrops,Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),Transform::IDENTITY,GlobalTransform::IDENTITY,
                Visibility::Inherited,InheritedVisibility::VISIBLE,bounds,NotShadowCaster,SceneContactTag::Ignore)).id();
            self.slot=Some(Slot{entity,mesh,material});
        }
    }
    pub(super) fn sync(&mut self,w:&mut World,read:CurrentRead,owned:&BTreeMap<Entity,WetReceiver>){
        let Some(cap)=w.get_resource::<NativeVisualRig>().and_then(|r|match r.options.quality{
            CozyQuality::High=>Some(MAX_DROPS),CozyQuality::Balanced=>Some(2),CozyQuality::Low=>None,
        })else{self.clear(w);return;};
        if w.get_resource::<cozy_menu::FieldState>().is_none_or(|s|s.quiet){self.clear(w);return;}
        let mut batch=Batch::default();
        {
            let (Some(visuals),Some(decor),Some(play))=(w.get_resource::<NativeObjectVisuals>(),
                w.get_resource::<GlobalDecorBridge>(),w.get_resource::<NativeSessionPlay>())else{self.clear(w);return;};
            let Some(marks)=play.bridge.confirmed_object_read()else{self.clear(w);return;};
            let current=|p:Pending|current_scene(w,p.receipt.id,read).is_some_and(|(root,scene,pose)|
                root==p.root&&scene==p.scene&&pose.origin.distance(read.observer)<RANGE_M);
            self.active.truncate(cap);
            self.active.retain_mut(|a|{
                let age=read.now-a.begun;
                if age<0.||age>=LIFE_S||!current(a.pending){return false;}
                let Some(path)=visuals.buildings.roof_drip_path(w,decor.decor(),marks,read.frame,&a.pending.receipt,&mut a.proof)
                    else{return false;};
                if !receiver(w,owned,path.receiver,a.pending)
                    ||path.start_body.distance(read.observer)>=RANGE_M{return false;}
                batch.drop(read.frame,path,(age/LIFE_S) as f32);true
            });
            self.pending.retain(|p|read.now>=p.started&&read.now-p.started<WAIT_S&&current(*p));
            let mut work=MAX_TRIANGLE_READS;
            let mut attempts=0usize;
            let mut i=0usize;
            while i<self.pending.len()&&self.active.len()<cap&&attempts<2&&work>0{
                let p=self.pending[i];
                if read.now<p.next{i+=1;continue;}
                let allowed: BTreeSet<_>=owned.keys().copied().filter(|&e|receiver(w,owned,e,p)).collect();
                attempts+=1;
                self.pending[i].next=read.now+0.18;
                if allowed.is_empty(){i+=1;continue;}
                if let Some(proof)=visuals.buildings.roof_drip_witness(w,decor.decor(),marks,read.frame,
                    &p.receipt,p.scene,&allowed,&mut work){
                    self.pending.remove(i);
                    self.active.push(Active{pending:p,proof,begun:read.now});
                }else{i+=1;}
            }
        }
        self.upload(w,batch);
    }
}