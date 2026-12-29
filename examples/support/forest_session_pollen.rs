//! E255 small drifting pollen glints from actual exposed original flowers.
//! No new vegetation, weather, clock, particles with gameplay state, or
//! modification of a source GLB/mesh/material. One bounded draw per camera.
use super::*;
use bevy::{asset::{Asset,AssetId,RenderAssetUsages},camera::primitives::Aabb,
    gltf::{GltfMaterialName,GltfMeshName},light::NotShadowCaster,
    mesh::{PrimitiveTopology,VertexAttributeValues},
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_decor_render::{DecorBodyPose,DecorPresence,nature_path,nature_species};
use global_decor_runtime::GlobalDecorRuntime;
use global_decor_stream::{DecorAnchor,DecorId,DecorLod};
use global_object_frost::{ConfirmedObjectFrostRead,ObjectFrostSite,ObjectPresentationStamp,ObjectSurface,
    active_geometry,object_site_at_mesh_point};
use global_vegetation_caps::GlobalVegetationCaps;
use global_weather::{ForestWeatherFrame,sky::SkyPresentation};
use global_living_nature::{LivingNatureInput,LivingNatureQuality,wind_at};
use std::{collections::BTreeSet,path::Path};
#[path="forest_session_butterfly.rs"]
mod butterfly;

const MAX_RESIDENTS:usize=8192;
const MAX_NODES:usize=128;
const MAX_SOURCES:usize=8;
const MAX_MOTES:usize=MAX_SOURCES*3;
const MAX_VERTICES:usize=MAX_MOTES*8*3;
const RANGE_M:f64=12.;
const TAU:f64=std::f64::consts::TAU;
const SPLIT_PIGMENT:Vec3=Vec3::new(0.67244316,0.33245154,0.07227185);
const OLD_PIGMENT:Vec3=Vec3::new(0.57758044,0.30498731,0.09084171);
const MAX_POINT_CACHE:usize=12;

#[derive(Clone,Copy)]
struct Original {
    stem:&'static str,mesh_name:&'static str,mesh:&'static str,material:&'static str,
    vertices:[usize;2],indices:[usize;2],pigment:Vec3,legacy:bool,
}
// Normal art/vegetation assets really have the original single Ground/name
// mesh with pollen primitive 8 or 10; the optional Claude split sources have
// different original labels and pigment. Both exact near LODs supported;
// no far LOD pollen effect even when the primitive exists.
const ORIGINALS:[Original;6]=[
    Original{stem:"shrub-flower/plant_flowering",mesh_name:"plant_flowering",mesh:"Mesh0/Primitive8",material:"Material8/std",
        vertices:[432,322],indices:[432,324],pigment:OLD_PIGMENT,legacy:true},
    Original{stem:"shrub-flower/bush_flowering",mesh_name:"bush_flowering",mesh:"Mesh0/Primitive8",material:"Material8/std",
        vertices:[1008,746],indices:[1008,756],pigment:OLD_PIGMENT,legacy:true},
    Original{stem:"shrub-flower/alpine_flower_carpet",mesh_name:"alpine_flower_carpet",mesh:"Mesh0/Primitive10",material:"Material10/std",
        vertices:[1006,746],indices:[1008,756],pigment:OLD_PIGMENT,legacy:true},
    Original{stem:"shrub-flower/plant_flowering",mesh_name:"Art / Laub",mesh:"Mesh0/Primitive6",material:"Material6/std",
        vertices:[248,248],indices:[1440,1440],pigment:SPLIT_PIGMENT,legacy:false},
    Original{stem:"shrub-flower/bush_flowering",mesh_name:"Art / Laub",mesh:"Mesh1/Primitive6",material:"Material7/std",
        vertices:[930,930],indices:[5400,5400],pigment:SPLIT_PIGMENT,legacy:false},
    Original{stem:"shrub-flower/alpine_flower_carpet",mesh_name:"Art / Laub",mesh:"Mesh0/Primitive7",material:"Material7/std",
        vertices:[1240,1240],indices:[7200,7200],pigment:SPLIT_PIGMENT,legacy:false},
];
fn near_lod(lod:DecorLod)->Option<usize>{match lod{DecorLod::Lod0=>Some(0),DecorLod::Lod1=>Some(1),DecorLod::Lod2=>None}}
#[derive(Clone,Copy)]
struct SourceVertex {mesh:AssetId<Mesh>,index:usize,point:Vec3}
#[derive(Clone)]
struct Slot {entity:Entity,mesh:Handle<Mesh>,material:Handle<StandardMaterial>}
#[derive(Component)]
struct FlowerMotes;
#[derive(Default)]
pub(super) struct FlowerPollen {slot:Option<Slot>,sources:Vec<SourceVertex>,butterfly:butterfly::Butterfly}
/// A pending cosmetic envelope, never a claim of free air. The native owner
/// must independently prove the complete sphere against the current scene
/// and terrain after the original decor/play resources are restored.
#[derive(Clone,Copy)]
pub(super) struct ButterflyRequest {
    pub(super) seed:u64,
    pub(super) stamp:ObjectPresentationStamp,
    pub(super) frame:LocalFrame,
    pub(super) observer:DVec3,
    pub(super) center_body:DVec3,
    pub(super) radius:f32,
    pub(super) visual_time_s:f64,
    pub(super) sampled_at_s:f64,
    pub(super) geometry:global_object_frost::ActiveObjectGeometry,
    pub(super) mesh:AssetId<Mesh>,
    pub(super) mesh_point:Vec3,
    pub(super) live:ObjectFrostSite,
    pub(super) rest:ObjectFrostSite,
}

fn asset<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|a|a.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
fn exposed_cap(world:&World,caps:&GlobalVegetationCaps,id:DecorId,scene:Entity,frame:LocalFrame,stamp:ObjectPresentationStamp)->bool{
    // Same exact confirmed/settled source and current hidden/empty cap proof
    // as actual native living foliage; absence/pending is not a clear cap.
    caps.original_foliage_clear(world,id,scene,frame,stamp)
}
fn source_primitive(world:&World,p:DecorPresence,id:DecorId,path:&str,stem:&str)->Option<(Entity,Original)>{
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
        if result.is_some()||!visible(world,e){return None;}
        let mesh_name=world.get::<GltfMeshName>(e)?.0.as_str();
        let spec=ORIGINALS.iter().find(|s|s.stem==stem&&s.mesh_name==mesh_name).copied()?;
        let geometry=active_geometry(world,e).ok()?;
        if geometry.id!=id||geometry.root!=p.root||geometry.scene!=scene||geometry.lod!=lod
            ||geometry.surface!=ObjectSurface::VegetationSource{return None;}
        let mesh=&world.get::<Mesh3d>(e)?.0;
        let material=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
        if !asset(world,mesh,path,spec.mesh)||!asset(world,material,path,spec.material){return None;}
        let m=world.get_resource::<Assets<StandardMaterial>>()?.get(material.id())?;
        let rgb=m.base_color.to_linear();
        if m.alpha_mode!=AlphaMode::Opaque||m.base_color_texture.is_some()
            ||(Vec3::new(rgb.red,rgb.green,rgb.blue)-spec.pigment).abs().max_element()>1e-4
            ||(rgb.alpha-1.).abs()>1e-4{return None;}
        result=Some((e,spec));
    }
    result
}
/// Read the immutable rest point of the exact old Ground/name original
/// source. Visual motes still follow its actual live transformed mesh point;
/// wind cannot change which canonical coating location was just exposed.
fn original_rest_site(world:&World,e:Entity,p:DecorPresence,spec:Original,point:Vec3,live:ObjectFrostSite)->Option<ObjectFrostSite>{
    if !spec.legacy{return Some(live);}
    let scene=p.active_main?;
    let node=world.get::<ChildOf>(e)?.parent();
    if world.get::<Name>(node)?.as_str()!=spec.mesh_name{return None;}
    let ground=world.get::<ChildOf>(node)?.parent();
    if world.get::<Name>(ground)?.as_str()!="Ground"||world.get::<Transform>(ground)!=Some(&Transform::IDENTITY)
        ||world.get::<Children>(ground).is_none_or(|c|c.len()!=1||c.iter().next()!=Some(node))
        ||world.get::<Transform>(e)!=Some(&Transform::IDENTITY){return None;}
    let t=*world.get::<Transform>(node)?;
    // The supplied old GLB actually has identity rest transform; the only
    // permitted native lean is the small root-anchored plant presentation.
    if t.translation!=Vec3::ZERO||t.scale!=Vec3::ONE||!t.rotation.is_finite()
        ||(t.rotation.length_squared()-1.).abs()>1e-4
        ||t.rotation.dot(Quat::IDENTITY).abs()<0.995{return None;}
    let mut at=ground;
    for _ in 0..16{
        if at==scene{break;}
        if world.get::<Transform>(at)!=Some(&Transform::IDENTITY){return None;}
        at=world.get::<ChildOf>(at)?.parent();
    }
    if at!=scene||world.get::<Transform>(scene)!=Some(&Transform::IDENTITY){return None;}
    let slot=world.get::<ChildOf>(scene)?.parent();
    if world.get::<ChildOf>(slot)?.parent()!=p.root||world.get::<Transform>(slot)!=Some(&Transform::IDENTITY){return None;}
    let pose=*world.get::<DecorBodyPose>(p.root)?;
    if !pose.scale.is_finite()||pose.scale.min_element()<=0.{return None;}
    let metre=point*pose.scale;
    let body_point=pose.origin+pose.x*f64::from(metre.x)+pose.y*f64::from(metre.y)+pose.z*f64::from(metre.z);
    body_point.is_finite().then_some(ObjectFrostSite{model_point:point.as_dvec3(),object_point_m:metre,body_point,..live})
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
    fn mote(&mut self,center:Vec3,right:Vec3,up:Vec3,radius:f32,alpha:f32,pigment:Vec3){
        if self.positions.len()+24>MAX_VERTICES||!center.is_finite()||!radius.is_finite()||!alpha.is_finite()||alpha<=0.{return;}
        let normal=right.cross(up).normalize_or_zero();
        // One soft-edged tiny 3D world-space glint, not white snow or a light.
        // The approved pollen amber is lifted gently towards warm ivory.
        let rgb=pigment.lerp(Vec3::new(0.92,0.80,0.49),0.60);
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
    pub(super) fn clear(&mut self,world:&mut World){self.hide(world);self.sources.clear();self.butterfly.clear(world);}
    /// Invoke after the actual source scan, with the original canonical
    /// scene/resources present. A missing/failed current clearance suppresses
    /// the draw; the candidate is consumed once and cannot survive a gap.
    pub(super) fn present_butterfly(&mut self,world:&mut World,prove:impl FnOnce(&mut World,ButterflyRequest)->bool)->bool{
        self.butterfly.present(world,prove)
    }
    fn hide(&self,world:&mut World){
        if let Some(s)=self.slot.as_ref().filter(|s|owned(world,s)){
            world.entity_mut(s.entity).insert((Visibility::Hidden,InheritedVisibility::HIDDEN));
        }
    }
    fn point(&mut self,world:&World,e:Entity,spec:Original,lod:DecorLod)->Option<Vec3>{
        let id=world.get::<Mesh3d>(e)?.0.id();let mesh=world.get_resource::<Assets<Mesh>>()?.get(id)?;
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        let idx=mesh.try_indices().ok()?;
        let l=near_lod(lod)?;if p.len()!=spec.vertices[l]||idx.len()!=spec.indices[l]{return None;}
        if let Some(c)=self.sources.iter().find(|c|c.mesh==id){
            // No per-instance/full geometry scan, no cached world transform.
            // Original point must still exist in the actual CPU mesh.
            return (Vec3::from_array(*p.get(c.index)?)==c.point).then_some(c.point);
        }
        if self.sources.len()>=MAX_POINT_CACHE{self.sources.remove(0);}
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
        caps:&GlobalVegetationCaps,buildings:&crate::global_building_frost_deform::GlobalBuildingFrostDeform,
        marks:&dyn ConfirmedObjectFrostRead,input:LivingNatureInput<'_>,weather:&ForestWeatherFrame)->usize{
        // Always invalidate the old flight before reading the new source.
        // No butterfly is enabled by the flower scan itself.
        self.butterfly.clear(world);
        let Some(stamp)=marks.presentation_stamp()else{self.hide(world);return 0;};
        if input.reduced_motion||matches!(input.quality,LivingNatureQuality::Disabled|LivingNatureQuality::Low)
            ||!input.observer_body.is_finite()||input.observer_body.length_squared()<=0.{self.hide(world);return 0;}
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
            if !ORIGINALS.iter().any(|o|o.stem==nature_species(v).stem){continue;}
            let distance=v.ground_position.distance(input.observer_body);
            if !distance.is_finite()||distance>=RANGE_M||frost.frost_at(v.direction)!=Some(0){continue;}
            if !world.get_resource::<WorldView>().and_then(|view|view.terrain.sample(v.direction)).is_some_and(|s|s.water==terrain::WaterKind::Dry){continue;}
            let Some(p)=decor.presence(id)else{continue;};let(Some(scene),Some(lod))=(p.active_main,p.visible)else{continue;};
            if lod==DecorLod::Lod2||!exposed_cap(world,caps,id,scene,input.frame,stamp)
                ||!buildings.original_ice_clear(world,id,scene,input.frame,stamp){continue;}
            let at=rows.partition_point(|(d,old,_,_):&(f64,DecorId,_,_)|d.total_cmp(&distance).then(old.cmp(&id)).is_le());
            if at<cap+1{if rows.len()==cap+1{rows.pop();}rows.insert(at,(distance,id,*v,p));}
        }
        let cutoff=rows.get(cap).map_or(f64::INFINITY,|r|r.0);rows.truncate(cap);
        let mut batch=Batch::default();
        for (distance,id,v,p) in rows{
            let Some(lod)=p.visible else{continue;};let path=nature_path(&v,lod);
            let Some((e,spec))=source_primitive(world,p,id,&path,nature_species(&v).stem)else{continue;};
            let Some(point)=self.point(world,e,spec,lod)else{continue;};
            let Ok(site)=object_site_at_mesh_point(world,e,input.frame,point)else{continue;};
            let Some(rest)=original_rest_site(world,e,p,spec,point,site)else{continue;};
            if site.id!=id||marks.scalar_at(&rest)!=Some(0)||frost.frost_at(site.body_point.normalize_or_zero())!=Some(0){continue;}
            let Some(radial)=site.body_point.try_normalize()else{continue;};
            let axis=if radial.y.abs()<0.9{DVec3::Y}else{DVec3::X};let east=radial.cross(axis).normalize_or_zero();let north=radial.cross(east).normalize_or_zero();
            // Only already successfully verified live original flowers.
            // High, grounded foot, calm real daylight/exterior, within 8 m.
            if input.quality==LivingNatureQuality::High&&sun>=10.&&climate>=0.18
                &&weather.shared.storm<=0.05&&weather.shared.snow<=0.02&&weather.shared.ice_rain<=0.01
                &&input.wind_body_mps.length()<=3.5&&input.contacts_body.len()==1
                &&input.contacts_body[0].is_finite()
                &&site.body_point.distance(input.observer_body)<8.{
                if let Some(sampled_at_s)=world.get_resource::<Time>().map(|t|t.elapsed_secs_f64()){
                    if let (Ok(geometry),Some(mesh))=(active_geometry(world,e),world.get::<Mesh3d>(e)){
                        self.butterfly.consider(seed,v.id.0,stamp,geometry,mesh.0.id(),point,site,rest,radial,east,north,&input,sampled_at_s);
                    }
                }
            }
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
                batch.mote(center,right,up,(0.017+offset*0.012)as f32,alpha,spec.pigment);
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
        for _ in 0..MAX_MOTES+1{batch.mote(Vec3::ZERO,Vec3::X,Vec3::Y,0.02,0.4,OLD_PIGMENT);}
        assert_eq!(batch.positions.len(),MAX_VERTICES);
        assert!(batch.colors.chunks_exact(3).all(|c|c[0][3]==0.4&&c[1][3]==0.&&c[2][3]==0.));
        assert_eq!(smooth(0.),0.);assert_eq!(smooth(1.),1.);
    }
}
