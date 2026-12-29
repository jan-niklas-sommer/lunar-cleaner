//! E255 tiny, original, hand-shaped butterfly from a verified flower source.
//! No independent population/clock/contact or source geometry modification.
//! The real native clearance permit is mandatory before creating/showing its
//! single reusable depth-tested mesh; a candidate alone does not render.
use super::*;
const MAX_VERTICES:usize=2304;
const SAFE_RADIUS:f32=0.24;
const BODY_OFFSET:f64=0.37;
const TAU32:f32=std::f32::consts::TAU;
// Hand-authored asymmetric paired wing curves in metres (right wing rest).
// Direct sculpted geometry, not a billboard, decal or generic sprite.
const FORE:[[f32;2];12]=[
    [0.006,0.010],[0.022,0.037],[0.045,0.060],[0.062,0.061],
    [0.079,0.048],[0.087,0.031],[0.081,0.014],[0.071,0.002],
    [0.055,-0.005],[0.037,0.000],[0.018,-0.004],[0.008,0.001],
];
const HIND:[[f32;2];12]=[
    [0.006,-0.010],[0.023,0.003],[0.041,0.000],[0.059,-0.011],
    [0.067,-0.026],[0.061,-0.036],[0.051,-0.041],[0.042,-0.051],
    [0.031,-0.048],[0.024,-0.040],[0.014,-0.031],[0.007,-0.022],
];
// Linear vertex pigments: mellow copper, cream, blue-jade eyespot accents,
// a soft dark chocolate edge. All receive actual world PBR light.
const COPPER:Vec3=Vec3::new(0.79,0.255,0.078);
const GOLD:Vec3=Vec3::new(0.91,0.55,0.155);
const CREAM:Vec3=Vec3::new(0.94,0.79,0.49);
const JADE:Vec3=Vec3::new(0.065,0.35,0.36);
const RIM:Vec3=Vec3::new(0.098,0.040,0.028);
const THORAX:Vec3=Vec3::new(0.17,0.080,0.045);

#[derive(Clone,Copy)]
struct Flight {
    center:Vec3,right:Vec3,up:Vec3,forward:Vec3,scale:f32,flap:f32,
}
impl Flight{
    fn point(self,p:Vec3)->Vec3{self.center+(self.right*p.x+self.up*p.y+self.forward*p.z)*self.scale}
    fn normal(self,v:Vec3)->Vec3{self.right*v.x+self.up*v.y+self.forward*v.z}
}
#[derive(Clone,Copy)]
struct Candidate{request:ButterflyRequest,flight:Flight}
#[derive(Component)]
struct FlowerButterfly;
#[derive(Clone)]
struct Draw{entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>}
#[derive(Default)]
pub(super) struct Butterfly{candidate:Option<Candidate>,draw:Option<Draw>,source_selected:bool}

fn owned(world:&World,s:&Draw)->bool{
    world.get::<FlowerButterfly>(s.entity).is_some()&&world.get::<ChildOf>(s.entity).is_none()
        &&world.get::<Mesh3d>(s.entity).is_some_and(|m|m.0.id()==s.mesh.id())
        &&world.get::<MeshMaterial3d<StandardMaterial>>(s.entity).is_some_and(|m|m.0.id()==s.material.id())
        &&world.get::<Transform>(s.entity)==Some(&Transform::IDENTITY)
        &&world.get::<GlobalTransform>(s.entity)==Some(&GlobalTransform::IDENTITY)
        &&world.get::<SceneContactTag>(s.entity)==Some(&SceneContactTag::Ignore)
}
/// Stable sparse visit from the same world phase already moving the pollen.
/// It rises gently from/to a tiny distant silhouette at the visit ends;
/// no abruptly appearing full-size model or extra animation timeline.
fn visit(seed:u64,id:u64,time:f64)->Option<(f64,f64,f32)>{
    if !time.is_finite()||time<0.{return None;}
    let offset=phase(seed,id,21);let period=18.+7.*offset;
    let duration=2.7+0.5*phase(seed,id,22);
    let elapsed=(time+period*phase(seed,id,23)).rem_euclid(period);
    if elapsed>=duration{return None;}
    let age=elapsed/duration;
    let scale=(smooth(age/0.11)*smooth((1.-age)/0.14))as f32;
    (scale>0.04).then_some((age,elapsed,scale))
}
impl Butterfly{
    pub(super) fn clear(&mut self,world:&mut World){
        self.candidate=None;self.source_selected=false;
        self.hide(world);
    }
    fn hide(&self,world:&mut World){
        if let Some(s)=self.draw.as_ref().filter(|s|owned(world,s)){
            if world.get::<Visibility>(s.entity)!=Some(&Visibility::Hidden)
                ||world.get::<InheritedVisibility>(s.entity).is_some_and(|v|v.get()){
                world.entity_mut(s.entity).insert((Visibility::Hidden,InheritedVisibility::HIDDEN));
            }
        }
    }
    pub(super) fn consider(&mut self,seed:u64,id:u64,stamp:ObjectPresentationStamp,
        geometry:global_object_frost::ActiveObjectGeometry,mesh:AssetId<Mesh>,mesh_point:Vec3,live:ObjectFrostSite,rest:ObjectFrostSite,
        radial:DVec3,east:DVec3,north:DVec3,input:&LivingNatureInput<'_>,sampled_at_s:f64){
        if self.source_selected||!sampled_at_s.is_finite()||!live.body_point.is_finite(){return;}
        // One already confirmed nearest flower BEFORE evaluating phase. Do
        // not combine eight visit windows into near-continuous proof work.
        self.source_selected=true;
        let Some((age,elapsed,scale))=visit(seed,id,input.visual_time_s)else{return;};
        let center_body=live.body_point+radial*BODY_OFFSET;
        let angle=TAU*(phase(seed,id,24)+age*0.78);
        let orbit=east*angle.cos()+north*angle.sin();
        let direction=(-east*angle.sin()+north*angle.cos()).normalize_or_zero();
        let rise=(age*TAU*1.6).sin()*0.023;
        let center=input.frame.body_to_local(center_body+orbit*(0.059+0.022*(age*TAU).cos())+radial*rise).as_vec3();
        let Some(forward)=input.frame.vector_to_local(direction).as_vec3().try_normalize()else{return;};
        let Some(up)=input.frame.vector_to_local(radial).as_vec3().try_normalize()else{return;};
        let Some(right)=up.cross(forward).try_normalize()else{return;};
        let up=forward.cross(right).normalize_or_zero();
        let request=ButterflyRequest{seed,stamp,frame:input.frame,observer:input.observer_body,
            center_body,radius:SAFE_RADIUS,visual_time_s:input.visual_time_s,sampled_at_s,geometry,mesh,mesh_point,live,rest};
        let flap=0.36+0.64*(TAU32*(elapsed as f32*6.2+phase(seed,id,25)as f32)).sin();
        if !center.is_finite()||!up.is_finite()||!flap.is_finite(){return;}
        self.candidate=Some(Candidate{request,flight:Flight{center,right,up,forward,scale,flap}});
    }
    pub(super) fn present(&mut self,world:&mut World,prove:impl FnOnce(&mut World,ButterflyRequest)->bool)->bool{
        let Some(candidate)=self.candidate.take()else{self.hide(world);return false;};
        let request=candidate.request;
        if world.get_resource::<Time>().is_none_or(|t|t.elapsed_secs_f64().to_bits()!=request.sampled_at_s.to_bits())
            ||world.get_resource::<Pilot>().is_none_or(|p|p.frame!=request.frame)
            ||!world.contains_resource::<Assets<Mesh>>()||!world.contains_resource::<Assets<StandardMaterial>>(){
            self.hide(world);return false;
        }
        // No candidate can install visibility or allocate a mesh until this
        // exact requested volume was genuinely proved by the native owner.
        if !prove(world,request){self.hide(world);return false;}
        let batch=shape(candidate.flight);
        let center=request.frame.body_to_local(request.center_body).as_vec3();
        if batch.positions.is_empty()||batch.positions.len()>MAX_VERTICES
            ||batch.positions.iter().any(|p|!Vec3::from_array(*p).is_finite()
                ||Vec3::from_array(*p).distance_squared(center)>=(request.radius-0.003).powi(2)){
            self.hide(world);return false;
        }
        let Some(bounds)=Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array))else{self.hide(world);return false;};
        let mesh=batch.mesh();
        if let Some(s)=self.draw.as_ref(){
            if !owned(world,s){return false;}
            if !world.resource::<Assets<StandardMaterial>>().contains(s.material.id()){self.hide(world);return false;}
            let changed={let mut meshes=world.resource_mut::<Assets<Mesh>>();if let Some(mut target)=meshes.get_mut(s.mesh.id()){*target=mesh;true}else{false}};
            if !changed{self.hide(world);return false;}
            world.entity_mut(s.entity).insert((bounds,Visibility::Inherited,InheritedVisibility::VISIBLE));
        }else{
            let mesh=world.resource_mut::<Assets<Mesh>>().add(mesh);
            let material=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{
                base_color:Color::WHITE,perceptual_roughness:0.66,metallic:0.,
                reflectance:0.20,double_sided:true,cull_mode:None,alpha_mode:AlphaMode::Opaque,..default()
            });
            let entity=world.spawn((Name::new("E255 original copper-jade flower butterfly"),FlowerButterfly,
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
        for v in vertices{
            self.positions.push(flight.point(v.point).to_array());
            self.normals.push(flight.normal(v.normal).normalize_or_zero().to_array());
            self.colors.push(v.pigment.extend(1.).to_array());
        }
    }
    fn mesh(self)->Mesh{
        Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,self.colors)
    }
    fn wing(&mut self,flight:Flight,side:f32,fore:bool){
        let ring=if fore{FORE}else{HIND};
        let hub=if fore{Vec2::new(0.034,0.022)}else{Vec2::new(0.029,-0.020)};
        let shoulder=if fore{0.003}else{-0.003};
        let angle=flight.flap+if fore{0.05}else{-0.10};
        let (sin,cos)=angle.sin_cos();
        // Slight camber and carefully separated layered wing surfaces, not
        // overlapping copies of the same plane. Outer contour remains thin.
        let make=|xy:Vec2,level:f32,sector:usize|->Vertex{
            let camber=shoulder+0.006*(xy.x/0.09).clamp(0.,1.)*(1.-(xy.y/0.075).abs().min(1.));
            let x=(xy.x*cos-camber*sin)*side;
            let y=xy.x*sin+camber*cos;
            let norm=Vec3::new(-sin*side,cos,0.);
            let accent=if fore{matches!(sector,3|4)}else{matches!(sector,5|6|7)};
            let pigment=if level>=0.99{RIM.lerp(COPPER,if sector%3==0{0.20}else{0.06})}
                else if level>=0.79{if accent{JADE.lerp(CREAM,0.18)}else{GOLD.lerp(RIM,0.22)}}
                else if level>=0.49{if sector%3==0{CREAM}else{COPPER.lerp(GOLD,0.55)}}
                else{THORAX.lerp(COPPER,0.48)};
            Vertex{point:Vec3::new(x,y,xy.y),normal:norm,pigment}
        };
        let polar=|i:usize,level:f32|hub.lerp(Vec2::from_array(ring[i%ring.len()]),level);
        let center=make(hub,0.,0);
        // Colored concentric cells and radial vein fan follow the authored
        // polygon: no coplanar decals or overlapping marking triangles.
        for i in 0..ring.len(){
            let j=i+1;
            let a=make(polar(i,0.52),0.52,i);let b=make(polar(j,0.52),0.52,j%ring.len());
            self.triangle(flight,[center,a,b]);
            for (inside,outside) in [(0.52,0.80),(0.80,1.)]{
                let a=make(polar(i,inside),inside,i);
                let b=make(polar(j,inside),inside,j%ring.len());
                let c=make(polar(i,outside),outside,i);
                let d=make(polar(j,outside),outside,j%ring.len());
                self.triangle(flight,[a,c,b]);self.triangle(flight,[b,c,d]);
            }
        }
    }
    fn ellipsoid(&mut self,flight:Flight,center:Vec3,radii:Vec3,color:Vec3,rings:usize,segments:usize,band:bool){
        let v=|r:usize,s:usize|{
            let phi=std::f32::consts::PI*r as f32/rings as f32;
            let theta=TAU32*s as f32/segments as f32;
            let q=Vec3::new(phi.sin()*theta.cos(),phi.sin()*theta.sin(),phi.cos());
            let stripes=if band&&(r==2||r==4){0.22}else{0.};
            Vertex{point:center+q*radii,normal:(q/radii).normalize_or_zero(),pigment:color.lerp(GOLD,stripes)}
        };
        for r in 0..rings{for i in 0..segments{
            let a=v(r,i);let b=v(r,i+1);let c=v(r+1,i);let d=v(r+1,i+1);
            if r>0{self.triangle(flight,[a,b,c]);}
            if r+1<rings{self.triangle(flight,[b,d,c]);}
        }}
    }
    fn antenna(&mut self,flight:Flight,side:f32){
        let points=[Vec3::new(side*0.004,0.005,0.029),Vec3::new(side*0.009,0.010,0.039),Vec3::new(side*0.014,0.017,0.046)];
        let repr=|row:usize,i:usize|{
            let tangent=if row==0{points[1]-points[0]}else if row==2{points[2]-points[1]}else{points[2]-points[0]};
            let axis=tangent.normalize_or_zero();
            let x=axis.cross(Vec3::Y).normalize_or_zero();let y=axis.cross(x).normalize_or_zero();
            let a=TAU32*i as f32/6.;
            let n=x*a.cos()+y*a.sin();
            Vertex{point:points[row]+n*(0.0016-0.00038*row as f32),normal:n,pigment:RIM}
        };
        for row in 0..2{for i in 0..6{
            let a=repr(row,i);let b=repr(row,i+1);let c=repr(row+1,i);let d=repr(row+1,i+1);
            self.triangle(flight,[a,b,c]);self.triangle(flight,[b,d,c]);
        }}
        self.ellipsoid(flight,points[2],Vec3::splat(0.0018),GOLD.lerp(THORAX,0.50),4,6,false);
    }
}
fn shape(flight:Flight)->Sculpture{
    let mut m=Sculpture::default();
    for side in [-1.,1.]{
        m.wing(flight,side,false);m.wing(flight,side,true);
    }
    // Rounded three-part body with slight segmented gold abdomen and two
    // continuous fine curved antennae, all one coherent PBR mesh.
    m.ellipsoid(flight,Vec3::new(0.,0.,-0.018),Vec3::new(0.010,0.008,0.024),THORAX,5,8,true);
    m.ellipsoid(flight,Vec3::new(0.,0.001,0.005),Vec3::new(0.013,0.011,0.016),THORAX.lerp(GOLD,0.14),5,8,false);
    m.ellipsoid(flight,Vec3::new(0.,0.002,0.023),Vec3::new(0.009,0.0085,0.011),RIM,5,8,false);
    for side in [-1.,1.]{m.antenna(flight,side);}
    m
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_sculpture_is_finite_and_inside_small_clearance(){
        for flap in [-0.28,0.36,1.]{
            let f=Flight{center:Vec3::new(0.081,0.023,0.),right:Vec3::X,up:Vec3::Y,forward:Vec3::Z,scale:1.,flap};
            let m=shape(f);
            assert!(m.positions.len()>1000&&m.positions.len()<=MAX_VERTICES&&m.positions.len()%3==0);
            assert_eq!(m.positions.len(),m.normals.len());assert_eq!(m.positions.len(),m.colors.len());
            assert!(m.positions.iter().all(|p|Vec3::from_array(*p).length()<SAFE_RADIUS-0.003));
            assert!(m.normals.iter().all(|n|(Vec3::from_array(*n).length()-1.).abs()<1e-4));
        }
    }
}
