//! E255 one small hand-shaped, depth-tested original crown bird. No spawned
//! population, independent weather/time, movement/heat or physics authority.
//! A real neutral clearance proof is mandatory before the one reusable draw.
use super::*;
use bevy::{asset::RenderAssetUsages,camera::primitives::Aabb,light::NotShadowCaster,mesh::PrimitiveTopology};
use global_decor_stream::{DecorId,DecorLod};
use global_living_nature::ReleasedCrownRead;
use global_object_frost::ObjectPresentationStamp;
use preview_scene_contact::SceneContactTag;
const SAFE_RADIUS:f32=0.24;
const CROWN_OFFSET:f64=0.37;
const MAX_VERTICES:usize=2304;
const TAU:f32=std::f32::consts::TAU;
const SLATE:Vec3=Vec3::new(0.105,0.243,0.278);
const JADE:Vec3=Vec3::new(0.164,0.360,0.346);
const DEEP:Vec3=Vec3::new(0.052,0.102,0.119);
const CREAM:Vec3=Vec3::new(0.90,0.77,0.54);
const CHEST:Vec3=Vec3::new(0.79,0.295,0.12);
const GOLD:Vec3=Vec3::new(0.91,0.52,0.16);
const EYE:Vec3=Vec3::new(0.018,0.024,0.025);

/// The exact one pending neutral volume, not a claim of free air. The native
/// shared bounded terrain/solid scene owner independently rechecks it.
#[derive(Clone,Copy,Debug)]
pub(super) struct CrownBirdRequest{
    pub seed:u64,pub stamp:ObjectPresentationStamp,pub frame:LocalFrame,pub observer:DVec3,
    pub center_body:DVec3,pub radius:f32,pub visual_time_s:f64,pub sampled_at_s:f64,
    pub id:DecorId,pub scene:Entity,pub root:Entity,pub lod:DecorLod,pub ground_direction:DVec3,pub crown_top_body:DVec3,
}
impl CrownBirdRequest{
    fn from_read(r:&ReleasedCrownRead)->Self{Self{seed:r.seed,stamp:r.marks,frame:r.frame,observer:r.observer,
        center_body:r.crown_top_body+r.ground_direction*CROWN_OFFSET,radius:SAFE_RADIUS,visual_time_s:r.visual_time_s,sampled_at_s:r.sampled_at_s,
        id:r.id,scene:r.scene,root:r.root,lod:r.lod,ground_direction:r.ground_direction,crown_top_body:r.crown_top_body}}
    pub(super) fn matches_read(self,r:&ReleasedCrownRead)->bool{
        let expected=Self::from_read(r);
        self.seed==expected.seed&&self.stamp==expected.stamp&&self.frame==expected.frame&&self.observer==expected.observer
            &&self.center_body==expected.center_body&&self.radius.to_bits()==expected.radius.to_bits()
            &&self.visual_time_s.to_bits()==expected.visual_time_s.to_bits()&&self.sampled_at_s.to_bits()==expected.sampled_at_s.to_bits()
            &&self.id==expected.id&&self.scene==expected.scene&&self.root==expected.root&&self.lod==expected.lod
            &&self.ground_direction==expected.ground_direction&&self.crown_top_body==expected.crown_top_body
    }
}
#[derive(Component)]
struct CrownBird;
#[derive(Clone)]
struct Draw{entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>}
#[derive(Default)]
pub(super) struct Bird{draw:Option<Draw>}
fn owned(world:&World,s:&Draw)->bool{
    world.get::<CrownBird>(s.entity).is_some()&&world.get::<ChildOf>(s.entity).is_none()
        &&world.get::<Mesh3d>(s.entity).is_some_and(|m|m.0.id()==s.mesh.id())
        &&world.get::<MeshMaterial3d<StandardMaterial>>(s.entity).is_some_and(|m|m.0.id()==s.material.id())
        &&world.get::<Transform>(s.entity)==Some(&Transform::IDENTITY)
        &&world.get::<GlobalTransform>(s.entity)==Some(&GlobalTransform::IDENTITY)
        &&world.get::<SceneContactTag>(s.entity)==Some(&SceneContactTag::Ignore)
}
#[derive(Clone,Copy)]
struct Flight{center:Vec3,right:Vec3,up:Vec3,forward:Vec3,scale:f32,flap:f32}
impl Flight{
    fn point(self,p:Vec3)->Vec3{self.center+(self.right*p.x+self.up*p.y+self.forward*p.z)*self.scale}
    fn normal(self,v:Vec3)->Vec3{self.right*v.x+self.up*v.y+self.forward*v.z}
}
fn seed_phase(seed:u64,id:DecorId)->f64{
    let DecorId::Vegetation(id)=id else{return 0.};
    let mut x=seed^id.0^0x2d0b_2550_cafe_a131;x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);x^=x>>31;
    (x>>11)as f64/((1u64<<53)as f64)*std::f64::consts::TAU
}
fn flight(r:&ReleasedCrownRead,request:CrownBirdRequest)->Option<Flight>{
    if !(0. ..=1.).contains(&r.age)||!r.elapsed.is_finite()||!(0.04..=1.).contains(&r.scale){return None;}
    let radial=r.ground_direction;
    let east=radial.cross(if radial.dot(DVec3::Y).abs()>0.9{DVec3::Z}else{DVec3::Y}).try_normalize()?;
    let north=radial.cross(east).try_normalize()?;
    let theta=seed_phase(r.seed,r.id)+r.age*std::f64::consts::TAU*0.87;
    let side=east*theta.cos()+north*theta.sin();
    let tangent=(-east*theta.sin()+north*theta.cos()).try_normalize()?;
    let center=r.frame.body_to_local(request.center_body+side*0.024+radial*(0.012*(r.age*2.*std::f64::consts::TAU).sin())).as_vec3();
    let forward=r.frame.vector_to_local(tangent).as_vec3().try_normalize()?;
    let up=r.frame.vector_to_local(radial).as_vec3().try_normalize()?;
    let right=up.cross(forward).try_normalize()?;
    let bank=0.12*(r.age as f32*TAU).sin();let (sin,cos)=bank.sin_cos();
    let bank_right=right*cos+up*sin;let bank_up=up*cos-right*sin;
    let flap=0.15+0.74*(TAU*r.elapsed as f32*4.3+seed_phase(r.seed,r.id)as f32).sin();
    if !center.is_finite()||!bank_right.is_finite()||!bank_up.is_finite()||!flap.is_finite(){return None;}
    Some(Flight{center,right:bank_right,up:bank_up,forward,scale:r.scale,flap})
}
impl Bird{
    pub(super) fn clear(&mut self,world:&mut World){self.hide(world);}
    fn hide(&self,world:&mut World){
        if let Some(s)=self.draw.as_ref().filter(|s|owned(world,s)){
            if world.get::<Visibility>(s.entity)!=Some(&Visibility::Hidden)||world.get::<InheritedVisibility>(s.entity).is_some_and(|v|v.get()){
                world.entity_mut(s.entity).insert((Visibility::Hidden,InheritedVisibility::HIDDEN));}
        }
    }
    /// Call after the original decor/play/marks resource scopes are restored,
    /// after the butterfly's *attempt* has priority. The supplied proof
    /// closure is the same one bounded native neutral envelope owner.
    pub(super) fn present(&mut self,world:&mut World,prove:impl FnOnce(&mut World,CrownBirdRequest)->bool)->bool{
        let candidate=(||->Option<(CrownBirdRequest,Flight)>{
            let read=world.get_resource::<ReleasedCrownRead>()?;
            if world.get_resource::<Time>()?.elapsed_secs_f64().to_bits()!=read.sampled_at_s.to_bits()
                ||world.get_resource::<Pilot>()?.frame!=read.frame||!read.current(world)
                ||!world.contains_resource::<Assets<Mesh>>()||!world.contains_resource::<Assets<StandardMaterial>>(){return None;}
            let request=CrownBirdRequest::from_read(read);Some((request,flight(read,request)?))
        })();
        let Some((request,flight))=candidate else{self.hide(world);return false;};
        if !prove(world,request){self.hide(world);return false;}
        let shape=shape(flight);
        let center=request.frame.body_to_local(request.center_body).as_vec3();
        if shape.positions.is_empty()||shape.positions.len()>MAX_VERTICES
            ||shape.positions.iter().any(|p|!Vec3::from_array(*p).is_finite()||Vec3::from_array(*p).distance_squared(center)>=(request.radius-0.003).powi(2)){
            self.hide(world);return false;}
        let Some(bounds)=Aabb::enclosing(shape.positions.iter().copied().map(Vec3::from_array))else{self.hide(world);return false;};
        let mesh=shape.mesh();
        if let Some(s)=self.draw.as_ref(){
            if !owned(world,s){return false;}
            if !world.resource::<Assets<StandardMaterial>>().contains(s.material.id()){self.hide(world);return false;}
            let changed={let mut meshes=world.resource_mut::<Assets<Mesh>>();if let Some(mut target)=meshes.get_mut(s.mesh.id()){*target=mesh;true}else{false}};
            if !changed{self.hide(world);return false;}
            world.entity_mut(s.entity).insert((bounds,Visibility::Inherited,InheritedVisibility::VISIBLE));
        }else{
            let mesh=world.resource_mut::<Assets<Mesh>>().add(mesh);
            let material=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{base_color:Color::WHITE,
                perceptual_roughness:0.73,metallic:0.,reflectance:0.19,double_sided:true,cull_mode:None,alpha_mode:AlphaMode::Opaque,..default()});
            let entity=world.spawn((Name::new("E255 handcrafted copper-throat crown bird"),CrownBird,
                Mesh3d(mesh.clone()),MeshMaterial3d(material.clone()),Transform::IDENTITY,GlobalTransform::IDENTITY,
                Visibility::Inherited,InheritedVisibility::VISIBLE,bounds,NotShadowCaster,SceneContactTag::Ignore)).id();
            self.draw=Some(Draw{entity,mesh,material});
        }
        true
    }
}
#[derive(Clone,Copy)]
struct Vertex{point:Vec3,normal:Vec3,pigment:Vec3}
#[derive(Default)]
struct Sculpture{positions:Vec<[f32;3]>,normals:Vec<[f32;3]>,colors:Vec<[f32;4]>}
impl Sculpture{
    fn triangle(&mut self,flight:Flight,mut vertices:[Vertex;3]){
        if self.positions.len()+3>MAX_VERTICES{return;}
        let face=(vertices[1].point-vertices[0].point).cross(vertices[2].point-vertices[0].point);
        if face.length_squared()<=1e-17{return;}
        if face.dot(vertices[0].normal+vertices[1].normal+vertices[2].normal)<0.{vertices.swap(1,2);}
        for v in vertices{self.positions.push(flight.point(v.point).to_array());self.normals.push(flight.normal(v.normal).normalize_or_zero().to_array());self.colors.push(v.pigment.extend(1.).to_array());}
    }
    fn flat(&mut self,flight:Flight,points:[Vec3;3],pigments:[Vec3;3]){
        let normal=(points[1]-points[0]).cross(points[2]-points[0]).normalize_or_zero();
        self.triangle(flight,std::array::from_fn(|i|Vertex{point:points[i],normal,pigment:pigments[i]}));
    }
    fn mesh(self)->Mesh{Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,self.colors)}
    fn body(&mut self,flight:Flight){
        // Continuous, hand-shaped ring profile: taper, soft plump chest,
        // neck, crown and brow. One coherent body, not stacked spheres.
        const R:[[f32;4];11]=[
            [-0.078,0.002,0.006,0.008],[-0.064,-0.003,0.022,0.024],[-0.043,-0.006,0.038,0.039],
            [-0.012,-0.002,0.046,0.043],[0.019,0.006,0.041,0.041],[0.043,0.018,0.030,0.030],
            [0.058,0.031,0.030,0.031],[0.073,0.036,0.031,0.030],[0.086,0.035,0.025,0.024],
            [0.098,0.032,0.013,0.012],[0.105,0.031,0.004,0.004],
        ];
        let vertex=|r:usize,i:usize|{
            let a=TAU*i as f32/12.;let (sn,cs)=a.sin_cos();let [z,y,rx,ry]=R[r];
            let old=R[r.saturating_sub(1)];let next=R[(r+1).min(R.len()-1)];
            let circum=Vec3::new(-rx*sn,ry*cs,0.);
            let axial=Vec3::new((next[2]-old[2])*cs,next[1]-old[1]+(next[3]-old[3])*sn,next[0]-old[0]);
            let normal=circum.cross(axial).normalize_or_zero();
            let belly=(-sn).clamp(0.,1.);let throat=((z+0.030)/0.06).clamp(0.,1.)*((0.098-z)/0.035).clamp(0.,1.);
            let chest=((0.30-sn)/0.85).clamp(0.,1.)*throat;
            let color=SLATE.lerp(JADE,(0.32*sn.max(0.)+0.16*(z<0.)as u8 as f32).clamp(0.,1.))
                .lerp(CREAM,belly*0.85*(1.-throat*0.68)).lerp(CHEST,chest*0.92);
            Vertex{point:Vec3::new(rx*cs,y+ry*sn,z),normal,pigment:color}
        };
        for r in 0..R.len()-1{for i in 0..12{let a=vertex(r,i);let b=vertex(r,i+1);let c=vertex(r+1,i);let d=vertex(r+1,i+1);
            self.triangle(flight,[a,b,c]);self.triangle(flight,[b,d,c]);}}
        for (r,normal) in [(0,Vec3::NEG_Z),(R.len()-1,Vec3::Z)]{let [z,y,_,_]=R[r];let hub=Vertex{point:Vec3::new(0.,y,z),normal,pigment:SLATE};
            for i in 0..12{self.triangle(flight,[hub,vertex(r,i),vertex(r,i+1)]);}}
    }
    fn wing(&mut self,flight:Flight,side:f32){
        // Rounded shoulder into a swept chord and three scalloped feather
        // tips. Single curved surface with inlaid color bands, not decals.
        const R:[[f32;2];13]=[[0.032,0.015],[0.066,0.027],[0.102,0.025],[0.134,0.011],
            [0.162,-0.009],[0.157,-0.028],[0.145,-0.035],[0.142,-0.048],
            [0.122,-0.049],[0.111,-0.066],[0.081,-0.055],[0.046,-0.050],[0.027,-0.024]];
        let hub=Vec2::new(0.066,-0.015);let (sin,cos)=flight.flap.sin_cos();
        let make=|xz:Vec2,level:f32,i:usize|{
            let span=xz.x-0.030;let camber=0.006+0.006*(1.-(xz.y+0.017).abs()/0.07).clamp(0.,1.);
            let point=Vec3::new(side*(0.030+span*cos-camber*sin),0.010+span*sin+camber*cos,xz.y);
            let normal=Vec3::new(-side*sin,cos,0.).normalize_or_zero();
            let pigment=if level>=0.99{DEEP.lerp(SLATE,0.18)}else if level>=0.73{if (3..=9).contains(&i){CREAM.lerp(JADE,0.42)}else{JADE}}
                else if level>=0.43{SLATE.lerp(JADE,0.65)}else{SLATE};
            Vertex{point,normal,pigment}
        };
        let radial=|i:usize,level:f32|hub.lerp(Vec2::from_array(R[i%R.len()]),level);
        for i in 0..R.len(){let j=(i+1)%R.len();let center=make(hub,0.,i);let a=make(radial(i,0.46),0.46,i);let b=make(radial(j,0.46),0.46,j);
            self.triangle(flight,[center,a,b]);
            for (inside,outside) in [(0.46,0.74),(0.74,1.)]{
                let a=make(radial(i,inside),inside,i);let b=make(radial(j,inside),inside,j);
                let c=make(radial(i,outside),outside,i);let d=make(radial(j,outside),outside,j);
                self.triangle(flight,[a,c,b]);self.triangle(flight,[b,c,d]);}}
    }
    fn tail(&mut self,flight:Flight){
        let hub=Vec3::new(0.,0.005,-0.062);let crest=Vec3::new(0.,0.016,-0.112);
        let rim=[Vec3::new(-0.027,0.005,-0.080),Vec3::new(-0.042,0.011,-0.130),Vec3::new(-0.027,0.015,-0.151),
            Vec3::new(0.,0.016,-0.142),Vec3::new(0.027,0.015,-0.151),Vec3::new(0.042,0.011,-0.130),Vec3::new(0.027,0.005,-0.080)];
        for i in 0..rim.len()-1{self.flat(flight,[crest,rim[i],rim[i+1]],[JADE,DEEP,DEEP]);}
        self.flat(flight,[hub,rim[0],crest],[SLATE,JADE,JADE]);self.flat(flight,[hub,crest,rim[rim.len()-1]],[SLATE,JADE,JADE]);
    }
    fn eye(&mut self,flight:Flight,side:f32){
        let center=Vec3::new(side*0.027,0.045,0.079);let radius=Vec3::new(0.0065,0.0068,0.0065);
        let v=|r:usize,i:usize|{let phi=std::f32::consts::PI*r as f32/5.;let theta=TAU*i as f32/8.;
            let n=Vec3::new(phi.sin()*theta.cos(),phi.cos(),phi.sin()*theta.sin());
            Vertex{point:center+n*radius,normal:n,pigment:if n.y>0.6&&n.x*side>0.3&&n.z>0.1{CREAM.lerp(EYE,0.26)}else{EYE}}};
        for r in 0..5{for i in 0..8{let a=v(r,i);let b=v(r,i+1);let c=v(r+1,i);let d=v(r+1,i+1);
            if r>0{self.triangle(flight,[a,b,c]);}if r<4{self.triangle(flight,[b,d,c]);}}}
    }
    fn beak(&mut self,flight:Flight){
        let ring=[Vec3::new(-0.009,0.031,0.102),Vec3::new(0.,0.039,0.102),Vec3::new(0.009,0.031,0.102),Vec3::new(0.,0.024,0.103)];
        let tip=Vec3::new(0.,0.030,0.132);let center=Vec3::new(0.,0.031,0.104);
        for i in 0..ring.len(){let j=(i+1)%ring.len();self.flat(flight,[ring[i],ring[j],tip],[GOLD,GOLD,CHEST.lerp(GOLD,0.7)]);
            self.flat(flight,[ring[j],ring[i],center],[GOLD,GOLD,DEEP]);}
    }
}
fn shape(flight:Flight)->Sculpture{
    let mut mesh=Sculpture::default();mesh.body(flight);mesh.tail(flight);
    for side in [-1.,1.]{mesh.wing(flight,side);mesh.eye(flight,side);}
    mesh.beak(flight);mesh
}
