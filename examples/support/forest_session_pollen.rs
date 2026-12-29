//! E255 small drifting pollen glints from actual exposed original flowers.
//! No new vegetation, weather, clock, particles with gameplay state, or
//! modification of a source GLB/mesh/material. One bounded draw per camera.
use super::*;
use bevy::{asset::{Asset,AssetId,RenderAssetUsages},camera::primitives::Aabb,
    gltf::{GltfMaterialName,GltfMeshName},light::NotShadowCaster,
    mesh::{PrimitiveTopology,VertexAttributeValues},
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_decor_render::{DecorPresence,nature_path,nature_species};
use global_decor_runtime::GlobalDecorRuntime;
use global_decor_stream::{DecorAnchor,DecorId,DecorLod};
use global_object_frost::{ConfirmedObjectFrostRead,ObjectSurface,VegetationFrostAttachment,
    active_geometry,object_site_at_mesh_point};
use global_vegetation_caps::GlobalVegetationCaps;
use global_weather::{ForestWeatherFrame,sky::SkyPresentation};
use global_living_nature::{LivingNatureInput,LivingNatureQuality,wind_at};
use std::{collections::BTreeSet,path::Path};

const MAX_RESIDENTS:usize=8192;
const MAX_NODES:usize=128;
const MAX_SOURCES:usize=8;
const MAX_MOTES:usize=MAX_SOURCES*3;
const MAX_VERTICES:usize=MAX_MOTES*8*3;
const RANGE_M:f64=12.;
const TAU:f64=std::f64::consts::TAU;
const ORIGINAL_PIGMENT:Vec3=Vec3::new(0.67244316,0.33245154,0.07227185);

#[derive(Clone,Copy)]
struct Original {stem:&'static str,mesh:&'static str,material:&'static str,vertices:usize,indices:usize}
// Exact original GLB JSON headers; the pollen primitive is present at both
// near LODs, with the same counts/bounds. LOD2 deliberately omits pollen.
const ORIGINALS:[Original;3]=[
    Original{stem:"shrub-flower/plant_flowering",mesh:"Mesh0/Primitive6",material:"Material6/std",vertices:248,indices:1440},
    Original{stem:"shrub-flower/bush_flowering",mesh:"Mesh1/Primitive6",material:"Material7/std",vertices:930,indices:5400},
    Original{stem:"shrub-flower/alpine_flower_carpet",mesh:"Mesh0/Primitive7",material:"Material7/std",vertices:1240,indices:7200},
];
#[derive(Clone,Copy)]
struct SourceVertex {mesh:AssetId<Mesh>,index:usize,point:Vec3}
#[derive(Clone)]
struct Slot {entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>}
#[derive(Component)]
struct FlowerMotes;
#[derive(Default)]
pub(super) struct FlowerPollen {slot:Option<Slot>,sources:Vec<SourceVertex>}

fn asset<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|a|a.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn exposed_cap(world:&World,caps:&GlobalVegetationCaps,id:DecorId,scene:Entity,frame:LocalFrame)->bool{
    let Some(e)=caps.entity(id)else{return false;};
    world.get::<VegetationFrostAttachment>(e)==Some(&VegetationFrostAttachment{id,source_scene:scene,produced_frame:frame})
        &&world.get::<Visibility>(e)==Some(&Visibility::Hidden)
        // Propagation may still contain the prior cap visibility on the frame
        // it was hidden. Wait one frame rather than draw through residual snow.
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|!v.get())
}
fn source_primitive(world:&World,p:DecorPresence,id:DecorId,path:&str,spec:Original)->Option<Entity>{
    let scene=p.active_main?;let lod=p.visible?;
    if lod==DecorLod::Lod2||!visible(world,scene)||!visible(world,p.root){return None;}
    let root=world.get::<WorldAssetRoot>(scene)?;
    if !asset(world,&root.0,path,"Scene0")||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(root.0.id())
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(scene)?){return None;}
    let mut stack=vec![scene];let mut visited=BTreeSet::new();let mut result=None;
    while let Some(e)=stack.pop(){
        if !visited.insert(e)||visited.len()>MAX_NODES{return None;}
        if let Some(children)=world.get::<Children>(e){
            if children.len()+stack.len()+visited.len()>MAX_NODES{return None;}
            stack.extend(children.iter());
        }
        if world.get::<GltfMaterialName>(e).is_none_or(|n|n.0.as_str()!="pollen"){continue;}
        if result.is_some()||!visible(world,e)||world.get::<GltfMeshName>(e).is_none_or(|n|n.0.as_str()!="Art / Laub"){return None;}
        let geometry=active_geometry(world,e).ok()?;
        if geometry.id!=id||geometry.root!=p.root||geometry.scene!=scene||geometry.lod!=lod
            ||geometry.surface!=ObjectSurface::VegetationSource{return None;}
        let mesh=&world.get::<Mesh3d>(e)?.0;
        let material=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
        if !asset(world,mesh,path,spec.mesh)||!asset(world,material,path,spec.material){return None;}
        let m=world.get_resource::<Assets<StandardMaterial>>()?.get(material.id())?;
        let rgb=m.base_color.to_linear();
        if m.alpha_mode!=AlphaMode::Opaque||m.base_color_texture.is_some()
            ||(Vec3::new(rgb.red,rgb.green,rgb.blue)-ORIGINAL_PIGMENT).abs().max_element()>1e-4
            ||(rgb.alpha-1.).abs()>1e-4{return None;}
        result=Some(e);
    }
    result
}
fn owned(world:&World,s:&Slot)->bool{
    world.get::<FlowerMotes>(s.entity).is_some()&&world.get::<ChildOf>(s.entity).is_none()
        &&world.get::<Mesh3d>(s.entity).is_some_and(|m|m.0.id()==s.mesh.id())
        &&world.get::<MeshMaterial3d<StandardMaterial>>(s.entity).is_some_and(|m|m.0.id()==s.material.id())
        &&world.get::<Transform>(s.entity)==Some(&Transform::IDENTITY)
}
fn hash(mut x:u64)->u64{
    x=x.wrapping_add(0x9e3779b97f4a7c15);x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);x^(x>>31)
}
fn phase(seed:u64,id:u64,slot:u64)->f64{(hash(seed^id^slot.wrapping_mul(0x9e3779b97f4a7c15))>>11)as f64/((1u64<<53)as f64)}
fn smooth(t:f64)->f64{let t=t.clamp(0.,1.);t*t*(3.-2.*t)}
fn gain(weather:&ForestWeatherFrame,input:&LivingNatureInput<'_>,sun:f32)->f64{
    let w=&weather.shared;
    if !sun.is_finite()||!input.visual_time_s.is_finite()||input.visual_time_s<0.
        ||(input.visual_time_s-w.tick as f64/f64::from(global_world_time::WORLD_TICK_HZ)).abs()>1e-8
        ||weather.hud.confirmed_cover!=Some(0.)||!input.wind_body_mps.is_finite()
        ||[w.snow,w.ice_rain,w.storm,w.fog,w.cloud_cover].iter().any(|v|!v.is_finite())
        ||w.snow>0.08||w.ice_rain>0.05||w.storm>0.15||w.fog>0.35{return 0.;}
    // Daylight and calm weather are actual same-owner reads, not a local
    // season clock. Smooth at the horizon and wind limit.
    smooth(f64::from(sun)/18.)*smooth((6.-input.wind_body_mps.length())/3.)
        *(1.-0.5*f64::from(w.cloud_cover.clamp(0.,1.)))
}

#[derive(Default)]
struct Batch {positions:Vec<[f32;3]>,normals:Vec<[f32;3]>,colors:Vec<[f32;4]>}
impl Batch {
    fn mote(&mut self,center:Vec3,right:Vec3,up:Vec3,radius:f32,alpha:f32){
        if self.positions.len()+24>MAX_VERTICES||!center.is_finite()||!radius.is_finite()||!alpha.is_finite()||alpha<=0.{return;}
        let normal=right.cross(up).normalize_or_zero();
        // One soft-edged tiny 3D world-space glint, not white snow or a light.
        // The approved pollen amber is lifted gently towards warm ivory.
        let rgb=ORIGINAL_PIGMENT.lerp(Vec3::new(0.92,0.80,0.49),0.60);
        for i in 0..8 {
            let a=i as f32*std::f32::consts::TAU/8.;let b=(i+1)as f32*std::f32::consts::TAU/8.;
            let edge=|t:f32|center+(right*t.cos()+up*t.sin())*radius;
            for (p,a) in [(center,alpha),(edge(a),0.),(edge(b),0.)]{
                self.positions.push(p.to_array());self.normals.push(normal.to_array());self.colors.push(rgb.extend(a).to_array());
            }
        }
    }
    fn mesh(self)->Mesh{
        Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR,self.colors)
    }
}
impl FlowerPollen {
    /// Immediate current-frame hide, including after normal visibility
    /// propagation. Keep only the one owned draw's asset handles for reuse.
    pub(super) fn clear(&mut self,world:&mut World){self.hide(world);self.sources.clear();}
    fn hide(&self,world:&mut World){
        if let Some(s)=self.slot.as_ref().filter(|s|owned(world,s)){
            world.entity_mut(s.entity).insert((Visibility::Hidden,InheritedVisibility::HIDDEN));
        }
    }
    fn point(&mut self,world:&World,e:Entity,spec:Original)->Option<Vec3>{
        let id=world.get::<Mesh3d>(e)?.0.id();let mesh=world.get_resource::<Assets<Mesh>>()?.get(id)?;
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        let idx=mesh.try_indices().ok()?;
        if p.len()!=spec.vertices||idx.len()!=spec.indices{return None;}
        if let Some(c)=self.sources.iter().find(|c|c.mesh==id){
            // No per-instance/full geometry scan, no cached world transform.
            // Original point must still exist in the actual CPU mesh.
            return (Vec3::from_array(*p.get(c.index)?)==c.point).then_some(c.point);
        }
        if self.sources.len()>=ORIGINALS.len()*2{return None;}
        if p.iter().any(|v|!Vec3::from_array(*v).is_finite()){return None;}
        let mut highest=None;
        for i in idx.iter(){let point=Vec3::from_array(*p.get(i)?);
            let replace=highest.as_ref().is_none_or(|(old_i,old):&(usize,Vec3)|
                point.y.total_cmp(&old.y).then_with(||old_i.cmp(&i)).is_gt());
            if replace{highest=Some((i,point));}
        }
        let (index,point)=highest?;self.sources.push(SourceVertex{mesh:id,index,point});Some(point)
    }
    fn upload(&mut self,world:&mut World,batch:Batch)->usize{
        let count=batch.positions.len()/24;
        let Some(bounds)=Aabb::enclosing(batch.positions.iter().copied().map(Vec3::from_array))else{self.hide(world);return 0;};
        if count==0||count>MAX_MOTES||!world.contains_resource::<Assets<Mesh>>()||!world.contains_resource::<Assets<StandardMaterial>>(){self.hide(world);return 0;}
        let mesh=batch.mesh();
        if let Some(s)=self.slot.as_ref(){
            if !owned(world,s){return 0;}
            if !world.resource::<Assets<StandardMaterial>>().contains(s.material.id()){self.hide(world);return 0;}
            let changed={let mut meshes=world.resource_mut::<Assets<Mesh>>();if let Some(mut target)=meshes.get_mut(s.mesh.id()){*target=mesh;true}else{false}};
            if !changed{self.hide(world);return 0;}
            world.entity_mut(s.entity).insert((bounds,Visibility::Inherited,InheritedVisibility::VISIBLE));
        }else{
            let mesh=world.resource_mut::<Assets<Mesh>>().add(mesh);
            let material=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{
                base_color:Color::WHITE,unlit:true,alpha_mode:AlphaMode::Blend,cull_mode:None,..default()
            });
            let entity=world.spawn((Name::new("E255 exposed flower pollen"),FlowerMotes,Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),Transform::IDENTITY,GlobalTransform::IDENTITY,
                Visibility::Inherited,InheritedVisibility::VISIBLE,bounds,NotShadowCaster,SceneContactTag::Ignore)).id();
            self.slot=Some(Slot{entity,mesh,material});
        }
        count
    }
    /// Native caller must already have the current installed world/story,
    /// actual visible book/camera, frost scene and authenticated marks (same
    /// gate as existing E255 smoke). Pass the SAME owner phase/wind/input.
    /// No source is shown until actual ground AND original cap+point are clear.
    pub(super) fn sync(&mut self,world:&mut World,seed:u64,decor:&GlobalDecorRuntime,frost:&FrostSurface,
        caps:&GlobalVegetationCaps,marks:&dyn ConfirmedObjectFrostRead,input:LivingNatureInput<'_>,weather:&ForestWeatherFrame)->usize{
        if input.reduced_motion||matches!(input.quality,LivingNatureQuality::Disabled|LivingNatureQuality::Low)
            ||!input.observer_body.is_finite()||input.observer_body.length_squared()<=0.||marks.presentation_stamp().is_none(){self.hide(world);return 0;}
        let Some(sun)=world.get_resource::<SkyPresentation>().filter(|s|s.enabled&&!s.reduced_motion).map(|s|s.input.sun_elevation_deg)
            else{self.hide(world);return 0;};
        let climate=gain(weather,&input,sun);if climate<=0.001{self.hide(world);return 0;}
        let camera={let mut q=world.query_filtered::<(&Camera,&GlobalTransform),With<GlobalCamera>>();
            q.single(world).ok().filter(|(c,_)|c.is_active).map(|(_,t)|*t)};
        let Some(camera)=camera else{self.hide(world);return 0;};
        let (_,rot,eye)=camera.to_scale_rotation_translation();
        if !eye.is_finite()||eye.distance(input.frame.body_to_local(input.observer_body).as_vec3())>0.10||!rot.is_finite(){self.hide(world);return 0;}
        let right=rot*Vec3::X;let up=rot*Vec3::Y;
        // Keep only nearest fixed-size shortlist plus one density fade witness.
        let cap=if input.quality==LivingNatureQuality::High{MAX_SOURCES}else{MAX_SOURCES/2};
        let mut rows=Vec::with_capacity(cap+1);let mut visited=0;
        for resident in decor.residents(){
            visited+=1;if visited>MAX_RESIDENTS{self.hide(world);return 0;}
            let DecorAnchor::Vegetation(v)=&resident.anchor else{continue;};let id=resident.id();
            let Some(spec)=ORIGINALS.iter().find(|o|o.stem==nature_species(v).stem).copied()else{continue;};
            let distance=v.ground_position.distance(input.observer_body);
            if !distance.is_finite()||distance>=RANGE_M||frost.frost_at(v.direction)!=Some(0){continue;}
            if !world.get_resource::<WorldView>().and_then(|view|view.terrain.sample(v.direction)).is_some_and(|s|s.water==terrain::WaterKind::Dry){continue;}
            let Some(p)=decor.presence(id)else{continue;};let(Some(scene),Some(lod))=(p.active_main,p.visible)else{continue;};
            if lod==DecorLod::Lod2||!exposed_cap(world,caps,id,scene,input.frame){continue;}
            let at=rows.partition_point(|(d,old,_,_,_):&(f64,DecorId,_,_,_)|d.total_cmp(&distance).then(old.cmp(&id)).is_le());
            if at<cap+1{if rows.len()==cap+1{rows.pop();}rows.insert(at,(distance,id,*v,p,spec));}
        }
        let cutoff=rows.get(cap).map_or(f64::INFINITY,|r|r.0);rows.truncate(cap);
        let mut batch=Batch::default();
        for (distance,id,v,p,spec) in rows{
            let Some(lod)=p.visible else{continue;};let path=nature_path(&v,lod);
            let Some(e)=source_primitive(world,p,id,&path,spec)else{continue;};
            let Some(point)=self.point(world,e,spec)else{continue;};
            let Ok(site)=object_site_at_mesh_point(world,e,input.frame,point)else{continue;};
            if site.id!=id||marks.scalar_at(&site)!=Some(0)||frost.frost_at(site.body_point.normalize_or_zero())!=Some(0){continue;}
            let Some(radial)=site.body_point.try_normalize()else{continue;};
            let axis=if radial.y.abs()<0.9{DVec3::Y}else{DVec3::X};let east=radial.cross(axis).normalize_or_zero();let north=radial.cross(east).normalize_or_zero();
            let wind=wind_at(seed,site.body_point,&input).clamp_length_max(5.);
            let fade=climate*smooth((RANGE_M-distance)/4.).min(smooth((cutoff-distance)/2.));
            let slots=if input.quality==LivingNatureQuality::High{3}else{2};
            for slot in 0..slots{
                let offset=phase(seed,v.id.0,slot as u64+1);let period=4.2+offset*2.9;
                let age=(input.visual_time_s/period+offset).rem_euclid(1.);
                let envelope=smooth(age/0.18)*smooth((1.-age)/0.28);
                let angle=TAU*(offset+age*0.68);
                let body=site.body_point+radial*(0.07+age*0.32)
                    +wind*(age*0.045)+(east*angle.cos()+north*angle.sin())*(0.05+age*0.075);
                let center=input.frame.body_to_local(body).as_vec3();
                let alpha=(0.60*envelope*fade)as f32;
                batch.mote(center,right,up,(0.017+offset*0.012)as f32,alpha);
            }
        }
        self.upload(world,batch)
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;
    #[test]
    fn stable_phase_bounded_soft_batch(){
        assert_eq!(phase(95,18,1).to_bits(),phase(95,18,1).to_bits());
        assert_ne!(phase(95,18,1).to_bits(),phase(95,18,2).to_bits());
        let mut batch=Batch::default();
        for _ in 0..MAX_MOTES+1{batch.mote(Vec3::ZERO,Vec3::X,Vec3::Y,0.02,0.4);}
        assert_eq!(batch.positions.len(),MAX_VERTICES);
        assert!(batch.colors.chunks_exact(3).all(|c|c[0][3]==0.4&&c[1][3]==0.&&c[2][3]==0.));
        assert_eq!(smooth(0.),0.);assert_eq!(smooth(1.),1.);
    }
}
