//! Original supply art and actual current, certified near-home placement and pipe topology.
//! No independent economy, ground state, gas discovery, station or robot
//! authority. The owner alone purchases/loads buildings; residents are views.
use super::*;
use bevy::{camera::primitives::Aabb,gltf::GltfAssetLabel,math::Affine3A,
    mesh::{VertexAttributeValues,Indices,PrimitiveTopology},asset::{Asset,AssetId,RenderAssetUsages},ecs::message::{Messages,MessageCursor},
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_automation::{Robot,RobotId,RobotKind,WorkPermit};
use global_extended_checkpoint::{ExtendedSceneWitness,CombinedStationIndustryRead,station::{StationBounds,StationAuthorityRead},robot_contact_plane::FrozenRobotTrackProfile};
use preview_world_support::NormalHomebasePlan;
use global_extended_owner::NativeIndustryScene;
use global_session_bridge::{TopologyMutationTarget,MutationProgress};
use global_supply::{Building,BuildingId,BuildKind,BuildLinks,GasFieldId,ConsumerId,ServiceNeed,ServiceRequest,ConsumedServiceGrant,InstalledServiceGrant,
    gas_generator::FrozenGasGeneratorTerms};
use thaw::{FrostCell,FrostTileKey};
use std::{collections::{BTreeMap,BTreeSet},sync::Mutex};
// The optional V14 read still cannot activate any root/collider. Mandatory
// V15 uses the same original renderer and an opaque native root witness.
#[path="forest_session_industry_topology.rs"]
mod paid_topology;
pub(super) use paid_topology::{PreparedIndustryTopology,NetworkIndustryScene};
pub(crate) use paid_topology::{NativeHostIndustryTopologyRead,NativeGuestIndustryTopologyRead};
#[path="forest_session_hd_combined_industry.rs"]
mod hd_combined_industry;
pub(crate) use hd_combined_industry::{CombinedIndustryScene,CombinedIndustryPhysicalRead};
#[path="forest_session_gas_generator_geometry.rs"]
mod generator_geometry;
use generator_geometry::GeneratorOriginal;

/// Only the future explicitly selected actual generator profile calls this
/// source installer. The historical IndustryModels::ALL, default package,
/// ordinary industry loader and sole paid renderer remain untouched.
pub(super) fn install_generator_source(app:&mut App,actual_root:&Path,expected:FrozenGasGeneratorTerms)->Result<(),String>{
    if app.world().contains_resource::<GeneratorOriginal>()||!app.world().contains_resource::<IndustryModels>(){
        return Err("missing or duplicate actual selected supply source owner".into());
    }
    let source=GeneratorOriginal::prepare(app.world().resource::<AssetServer>(),actual_root)?;
    if source.terms()!=expected{return Err("actual selected generator source terms differ".into());}
    app.insert_resource(source).add_systems(PreUpdate,(GeneratorOriginal::watch_sources,refresh_generator_source).chain()
        .run_if(resource_exists::<GeneratorOriginal>));
    Ok(())
}
fn refresh_generator_source(world:&mut World){
    if world.get_resource::<GeneratorOriginal>().is_none_or(GeneratorOriginal::invalid){return;}
    world.resource_scope(|w,mut source:Mut<GeneratorOriginal>|{
        if let Err(e)=source.refresh_for_frame(w){warn!("selected original generator source: {e}");}
    });
}
pub(super) fn generator_source_ready(world:&World,actual_root:&Path,expected:FrozenGasGeneratorTerms)->bool{
    world.get_resource::<GeneratorOriginal>().and_then(|b|b.read(world,actual_root))
        .is_some_and(|r|r.terms()==expected)
}

// Initial explicit near-home yard. Cold restore can certify the same loaded
// region before installing a saved owner; no far-off fictitious clearance.
pub(super) const INDUSTRY_YARD_M:f64=48.;
pub(super) const INDUSTRY_READY_M:f64=40.;
const MAX_LINK_M:f64=16.; // first genuine local-art route, not a balance change
const MAX_MODEL_VERTICES:usize=500_000;
// Existing original E47 pipe barrel: unit length along +Y and radius 1.
// A real 0.4m-high, 0.2m-radius gas line sits in authored V-saddles.
const PIPE_HEIGHT_M:f64=0.40;
const PIPE_RADIUS_M:f32=0.20;
const PIPE_SPAN_M:f64=1.1;
const MAX_BLOCKERS:usize=4096;
// Fine 16-cell tiles shrink towards cube corners. Bounded actual whole
// model-footprint read, not a coarse hidden cap that rejects cleared sites.
const MAX_FROST_TILES:u32=8192;

#[derive(Clone,Copy,Debug)]
struct Bounds{min:Vec3,max:Vec3}
impl Bounds{
    fn new()->Self{Self{min:Vec3::splat(f32::INFINITY),max:Vec3::splat(f32::NEG_INFINITY)}}
    fn add(&mut self,p:Vec3){self.min=self.min.min(p);self.max=self.max.max(p);}
    fn valid(self)->bool{self.min.is_finite()&&self.max.is_finite()&&self.min.cmplt(self.max).all()}
    fn corners(self)->[Vec3;8]{std::array::from_fn(|i|Vec3::new(if i&1!=0{self.max.x}else{self.min.x},if i&2!=0{self.max.y}else{self.min.y},if i&4!=0{self.max.z}else{self.min.z}))}
    fn center(self)->Vec3{(self.min+self.max)*0.5}
    fn overlap(self,b:Self)->bool{self.min.cmple(b.max).all()&&b.min.cmple(self.max).all()}
    fn intersection(self,b:Self)->Self{Self{min:self.min.max(b.min),max:self.max.min(b.max)}}
    fn contains(self,b:Self)->bool{self.min.cmple(b.min).all()&&b.max.cmple(self.max).all()}
    fn transform(self,t:&Transform)->Self{let mut b=Self::new();let affine=t.compute_affine();for p in self.corners(){b.add(affine.transform_point3(p));}b}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum Model{Storage,Solar,GasTap,Pipeline,Pipe,Sleeve,Saddle}
impl Model{
    const ALL:[Self;7]=[Self::Storage,Self::Solar,Self::GasTap,Self::Pipeline,Self::Pipe,Self::Sleeve,Self::Saddle];
    fn from_kind(k:BuildKind)->Option<Self>{Some(match k{BuildKind::Speicher=>Self::Storage,BuildKind::Solarzelle{..}=>Self::Solar,BuildKind::Gasanschluss{..}=>Self::GasTap,BuildKind::Pipeline{..}=>Self::Pipeline,
        // The separate original selected source and actual two-link
        // geometry are not a legacy single-connector model entry.
        BuildKind::GasGenerator{..}=>return None,
    })}
    fn path(self)->&'static str{match self{Self::Storage=>"models/supply/speicher.glb",Self::Solar=>"models/supply/solarzelle.glb",Self::GasTap=>"models/supply/gasanschluss.glb",Self::Pipeline=>"models/supply/pipeline.glb",Self::Pipe=>"models/supply/pipe.glb",Self::Sleeve=>"models/supply/coupling.glb",Self::Saddle=>"models/supply/pipe_support.glb"}}
    fn connector(self)->&'static str{match self{Self::Storage=>"Sealed cable entry skirt",Self::Solar=>"Cable boot at mast",Self::GasTap=>"Lower rotary manifold",Self::Pipeline=>"Rotary lower junction",Self::Pipe=>"Pipe barrel",Self::Sleeve=>"Connection sleeve",Self::Saddle=>"Embedded foot"}}
    fn rotary(self)->bool{matches!(self,Self::GasTap|Self::Pipeline)}
}
#[derive(Clone,Copy,Debug)]
struct Shape{bounds:Bounds,connector_center:Vec3,connector_edge:[Vec3;16],connector_bounds:Bounds,under_pedestal:bool}
struct ModelEntry{scene:Handle<WorldAsset>,shape:Option<Shape>}
#[derive(Resource)]
pub(super) struct IndustryModels{models:BTreeMap<Model,ModelEntry>}
impl IndustryModels{
    pub(super) fn load(server:&AssetServer)->Self{
        Self{models:Model::ALL.into_iter().map(|m|(m,ModelEntry{scene:server.load(GltfAssetLabel::Scene(0).from_asset(m.path())),shape:None})).collect()}
    }
    fn entry<'a>(&'a self,world:&World,kind:BuildKind)->Option<&'a ModelEntry>{
        self.part(world,Model::from_kind(kind)?)
    }
    fn part<'a>(&'a self,world:&World,model:Model)->Option<&'a ModelEntry>{
        let e=self.models.get(&model)?;
        (e.shape.is_some()&&world.resource::<AssetServer>().is_loaded_with_dependencies(e.scene.id())
            &&world.resource::<Assets<WorldAsset>>().get(&e.scene).is_some()).then_some(e)
    }
    /// Called only from explicit native staging/startup. Cache actual static
    /// authored mesh bounds once; no repeated model vertex scans per frame.
    pub(super) fn refresh(world:&mut World){
        if !world.contains_resource::<Self>(){return;}
        world.resource_scope(|world,mut bank:Mut<Self>|{
            let server=world.resource::<AssetServer>();let scenes=world.resource::<Assets<WorldAsset>>();let meshes=world.resource::<Assets<Mesh>>();
            for (&model,e) in &mut bank.models {
                if e.shape.is_none()&&server.is_loaded_with_dependencies(e.scene.id()){
                    e.shape=scenes.get(&e.scene).and_then(|s|source_shape(s,meshes,model));
                }
            }
        });
    }
    pub(super) fn ready(world:&World)->bool{world.get_resource::<Self>().is_some_and(|b|Model::ALL.into_iter().all(|m|b.part(world,m).is_some()))}
}
fn local_pose(world:&World,mut e:Entity,connector:&str)->Option<(Affine3A,bool)>{
    let mut mat=Affine3A::IDENTITY;let mut target=false;
    for _ in 0..32{
        if world.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        target|=world.get::<Name>(e).is_some_and(|n|n.as_str()==connector);
        if let Some(t)=world.get::<Transform>(e){mat=t.compute_affine()*mat;}
        match world.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return Some((mat,target))}
    }None
}
fn named_ancestor(w:&World,mut e:Entity,name:&str)->bool{for _ in 0..32{
    if w.get::<Name>(e).is_some_and(|n|n.as_str()==name){return true;}let Some(parent)=w.get::<ChildOf>(e) else{return false;};e=parent.parent();
}false}
fn source_shape(scene:&WorldAsset,meshes:&Assets<Mesh>,model:Model)->Option<Shape>{
    let w=&scene.world;let connector=model.connector();let under_pedestal=model==Model::Solar;
    let mut names=w.try_query::<(Entity,&Name)>()?;
    let mut anchors=names.iter(w).filter(|(_,n)|n.as_str()=="Ground").map(|(e,_)|e);
    let ground=anchors.next()?;if anchors.next().is_some(){return None;}drop(anchors);
    let (anchor,_)=local_pose(w,ground,connector)?;
    let origin=anchor.transform_point3(Vec3::ZERO);if !origin.is_finite()||origin.length()>0.001{return None;}
    if names.iter(w).filter(|(_,n)|n.as_str()==connector).count()!=1{return None;}
    if under_pedestal&&names.iter(w).filter(|(_,n)|n.as_str()=="Ground flange").count()!=1{return None;}
    let mut q=w.try_query::<(Entity,&Mesh3d,&MeshMaterial3d<StandardMaterial>)>()?;
    let mut bounds=Bounds::new();let mut connector_bounds=Bounds::new();let mut connector_points=Vec::new();let mut flange=Bounds::new();let mut flange_points=Vec::new();let mut count=0usize;
    for (entity,mesh,_) in q.iter(w){
        let Some((pose,belongs))=local_pose(w,entity,connector) else{continue;};
        let pedestal=under_pedestal&&named_ancestor(w,entity,"Ground flange");
        let data=meshes.get(&mesh.0)?;
        let Ok(VertexAttributeValues::Float32x3(p))=data.try_attribute(Mesh::ATTRIBUTE_POSITION) else{return None};
        count=count.checked_add(p.len())?;if count>MAX_MODEL_VERTICES{return None;}
        for p in p {let v=pose.transform_point3(Vec3::from_array(*p));if !v.is_finite(){return None;}bounds.add(v);if belongs{connector_bounds.add(v);connector_points.push(v);}if pedestal{flange.add(v);flange_points.push(v);}}
    }
    // Exact original Ground anchor is authored at local zero. Small buried
    // sled/flange is intentional; reject foreign/scaled/floating imports.
    if !bounds.valid()||!connector_bounds.valid()||bounds.max.length()>=12.||bounds.min.length()>=12.{return None;}
    if matches!(model,Model::Pipe|Model::Sleeve){
        let radius=if model==Model::Pipe{1.0}else{1.18};let extent=Vec3::new(radius,0.5,radius);
        if (bounds.min+extent).abs().max_element()>0.015||(bounds.max-extent).abs().max_element()>0.015{return None;}
    }else if bounds.min.y < -0.15||bounds.min.y>0.10{return None;}
    if model==Model::Saddle && (bounds.max.y<0.28||bounds.max.y>0.55||bounds.min.x> -0.25||bounds.max.x<0.25){return None;}
    if model.rotary(){
        // This is the original high service Nozzle, not a fictional ground
        // socket. The real round lower housing accepts radial pipe branches.
        let mut nozzles=names.iter(w).filter(|(_,n)|n.as_str()=="Nozzle").map(|(e,_)|e);let nozzle=nozzles.next()?;
        if nozzles.next().is_some(){return None;}
        let nozzle=local_pose(w,nozzle,connector)?.0.transform_point3(Vec3::ZERO);
        if !nozzle.is_finite()||nozzle.x.abs()>0.01||nozzle.z>= -0.27||nozzle.y<0.35||nozzle.y>1.5
            ||connector_bounds.min.y>PIPE_HEIGHT_M as f32||connector_bounds.max.y<PIPE_HEIGHT_M as f32
            ||connector_bounds.min.x> -0.34||connector_bounds.max.x<0.34||connector_bounds.min.z> -0.34||connector_bounds.max.z<0.34{return None;}
    }
    // The existing skirt is an authored cable entry surface, not a made-up
    // socket at its center. For each approach direction retain an actual
    // connector mesh vertex on its perimeter (middle-height tie preference).
    let center=connector_bounds.center();let mut edge=[center;16];
    // Solar's real boot is inside the authored flange. Conceal that internal
    // run under the pedestal; expose the cable only from its true lower rim.
    if under_pedestal&&(!flange.valid()||center.x<flange.min.x||center.x>flange.max.x||center.z<flange.min.z||center.z>flange.max.z
        ||connector_bounds.min.y>flange.max.y+0.05){return None;}
    let points=if under_pedestal{&flange_points}else{&connector_points};
    for (i,p) in edge.iter_mut().enumerate(){let a=i as f32*std::f32::consts::TAU/16.;let dir=Vec3::new(a.cos(),0.,a.sin());
        *p=*points.iter().max_by(|a,b|dir.dot(**a).total_cmp(&dir.dot(**b)).then_with(||if under_pedestal{b.y.total_cmp(&a.y)}else{(b.y-center.y).abs().total_cmp(&(a.y-center.y).abs())}))?;
    }
    Some(Shape{bounds,connector_center:center,connector_edge:edge,connector_bounds,under_pedestal})
}
fn model_frame(ground:DVec3)->Option<LocalFrame>{LocalFrame::from_radial(ground,ground.try_normalize()?).ok()}
/// Cold robot placement/route must also obey the actual paid original
/// building topology, including hidden/uninstantiated rows. No live ECS.
pub(super) fn saved_clear_of_buildings(world:&World,buildings:&BTreeMap<BuildingId,Building>,point:DVec3,clearance:f64)->bool{
    point.is_finite()&&clearance.is_finite()&&clearance>=0.&&buildings.values().all(|b|{
        let Some(f)=model_frame(b.ground) else{return false;};
        let p=f.body_to_local(point).as_vec3();
        if let BuildKind::GasGenerator{from,speicher}=b.kind{
            let Some(actual)=world.get_resource::<GeneratorOriginal>().and_then(|s|s.read_current(world))else{return false;};
            if projected_overlap(conservative(actual.bounds()),p,clearance){return false;}
            if p.length()<=MAX_LINK_M as f32+clearance as f32+3.{
                let Some(feed)=buildings.get(&from).filter(|b|matches!(b.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))else{return false;};
                let Some(storage)=buildings.get(&speicher).filter(|b|b.kind==BuildKind::Speicher)else{return false;};
                let Some(ports)=actual.ports(f,feed.ground,storage.ground)else{return false;};
                let Some(upstream)=shape(world,feed.kind)else{return false;};
                let Some(a)=model_frame(feed.ground).and_then(|f|manifold_port(upstream,f,b.ground))else{return false;};
                let Some(path)=pipe_geometry_with_endpoints(world,f,b.ground,feed.ground,upstream.bounds,actual.bounds(),a,ports.inlet())else{return false;};
                if path.iter().any(|piece|projected_overlap(conservative(piece.bounds),p,clearance)){return false;}
            }
            return true;
        }
        let Some(m)=shape(world,b.kind) else{return false;};let bound=conservative(m.bounds);
        if projected_overlap(bound,p,clearance){return false;}
        if let BuildKind::Pipeline{from}=b.kind{
            // Detached restore has no scene entities. Only nearby actual paid
            // route geometry is needed for this robot's immutable footprint.
            if p.length()<=MAX_LINK_M as f32+clearance as f32+2.{
                let Some(upstream)=buildings.get(&from) else{return false;};
                let Some(path)=pipe_geometry(world,f,b.ground,upstream.ground) else{return false;};
                if path.iter().any(|piece|projected_overlap(conservative(piece.bounds),p,clearance)){return false;}
            }
        }true
    })
}
/// Actual paid original physical boxes, detached from render entity
/// visibility/LOD. Built once for one authoritative robot dispatch from
/// the real current paid map (including original pipe geometry). The
/// existing tiny surface cables remain walkable as in blocks_body().
pub(super) struct RobotStaticOccupancy{boxes:Vec<(LocalFrame,Bounds)>}
impl RobotStaticOccupancy{
    pub(super) fn clear(&self,ground:DVec3,clearance:f64)->bool{
        ground.is_finite()&&clearance.is_finite()&&clearance>=0.
            &&self.boxes.iter().all(|(frame,bounds)|!projected_overlap(*bounds,frame.body_to_local(ground).as_vec3(),clearance))
    }
}
pub(super) fn robot_static_occupancy(world:&World,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->Option<RobotStaticOccupancy>{
    let view=world.get_resource::<WorldView>()?;
    if buildings.len()>512||!frost_matches_terrain(&view.terrain,frost)||!view.layout.matches_terrain(&view.terrain)
        ||!IndustryModels::ready(world){return None;}
    // One checked actual original generator source, never repeated per
    // chassis/track shoe/path sample (the source read also validates files).
    let generator=if buildings.values().any(|b|matches!(b.kind,BuildKind::GasGenerator{..})){
        Some(world.get_resource::<GeneratorOriginal>()?.read_current(world)?)
    }else{None};
    let mut boxes=Vec::new();
    for (&id,b) in buildings{
        if id!=b.id||!b.ground.is_finite(){return None;}
        let f=model_frame(b.ground)?;
        let sample=view.terrain.sample(b.ground.try_normalize()?)?;
        if sample.water!=terrain::WaterKind::Dry||sample.ground_position().distance(b.ground)>0.035{return None;}
        if let BuildKind::GasGenerator{from,speicher}=b.kind{
            let original=generator.as_ref()?;
            let feed=buildings.get(&from).filter(|r|matches!(r.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))?;
            let storage=buildings.get(&speicher).filter(|r|r.kind==BuildKind::Speicher)?;
            if from>=id||speicher>=id{return None;}
            let bounds=original.bounds();
            let ports=original.ports(f,feed.ground,storage.ground)?;
            let upstream=shape(world,feed.kind)?;
            let start=manifold_port(upstream,model_frame(feed.ground)?,b.ground)?;
            let pipes=pipe_geometry_with_endpoints(world,f,b.ground,feed.ground,upstream.bounds,bounds,start,ports.inlet())?;
            if pipes.is_empty(){return None;}
            boxes.push((f,conservative(bounds)));
            boxes.extend(pipes.into_iter().map(|piece|(f,conservative(piece.bounds))));
        }else{
            let model=shape(world,b.kind)?;
            boxes.push((f,conservative(model.bounds)));
            if let BuildKind::Pipeline{from}=b.kind{
                let feed=buildings.get(&from)?;
                if from>=id{return None;}
                let pipes=pipe_geometry(world,f,b.ground,feed.ground)?;
                if pipes.is_empty(){return None;}
                boxes.extend(pipes.into_iter().map(|piece|(f,conservative(piece.bounds))));
            }
        }
        // Bounded by real paid topology and original short pipe route.
        if boxes.len()>32_768{return None;}
    }
    Some(RobotStaticOccupancy{boxes})
}
fn projected_overlap(bounds:Bounds,p:Vec3,radius:f64)->bool{
    let dx=(bounds.min.x-p.x).max(p.x-bounds.max.x).max(0.);let dz=(bounds.min.z-p.z).max(p.z-bounds.max.z).max(0.);
    dx*dx+dz*dz<=(radius as f32)*(radius as f32)
}
fn body_overlap(bounds:Bounds,p:Vec3,radius:f64,vertical_half:f64)->bool{
    projected_overlap(bounds,p,radius)&&p.y>=bounds.min.y-vertical_half as f32&&p.y<=bounds.max.y+vertical_half as f32
}
fn connector_approach(shape:Shape,frame:LocalFrame,towards:DVec3)->Option<DVec3>{
    let d=frame.body_to_local(towards).as_vec3()-shape.connector_center;
    let dir=Vec3::new(d.x,0.,d.z).try_normalize()?;
    let i=(dir.z.atan2(dir.x).rem_euclid(std::f32::consts::TAU)*16./std::f32::consts::TAU).round() as usize%16;
    // Short overlap into the actual authored edge hides the tube cap without
    // routing from the center of the machine or pretending a new socket.
    let mut entry=shape.connector_edge[i]-dir*0.015;
    if shape.under_pedestal {entry.y=entry.y.max(0.035);}
    Some(frame.local_to_body(entry.as_dvec3()))
}
fn mapped_bounds(from:LocalFrame,b:Bounds,to:LocalFrame)->Bounds{let mut result=Bounds::new();for p in b.corners(){result.add(to.body_to_local(from.local_to_body(p.as_dvec3())).as_vec3());}result}
fn conservative(b:Bounds)->Bounds{Bounds{min:b.min-Vec3::splat(0.08),max:b.max+Vec3::splat(0.08)}}
fn footprint_radius(bounds:Bounds)->f64{let d=bounds.max.abs().max(bounds.min.abs());f64::from(Vec2::new(d.x,d.z).length())}
// Exact same legacy arc calculation with the actual immutable terrain radius,
// never a nominal Medium constant or the current camera-local scale.
fn industry_arc(a:DVec3,b:DVec3,terrain:&terrain::ForestTerrain)->f64{
    a.dot(b).clamp(-1.,1.).acos()*terrain.radius_m()
}
fn frost_matches_terrain(terrain:&terrain::ForestTerrain,frost:&FrostSurface)->bool{
    let selected=terrain.selected_planet_recipe();
    frost.radius_m().to_bits()==terrain.radius_m().to_bits()
        &&frost.face_resolution()==selected.map_or(thaw::FINE_FACE_RESOLUTION,|p|p.face_resolution)
        &&(selected.is_none()||frost.is_compact())
}
fn vegetation_clear(world:&World,body_points:&[DVec3],radius:f64)->bool{
    let Some(view)=world.get_resource::<WorldView>() else{return false;};
    let mut ids=std::collections::BTreeSet::new();
    // Real seeded coarse-cell mapper includes neighbours/cube seams. Collect
    // once for a bounded footprint/route, never demand a planet forest scan.
    for &p in body_points.iter().step_by(8){let Some(dir)=p.try_normalize() else{return false;};let Some(frame)=model_frame(dir*view.terrain.radius_m()) else{return false;};
        for x in [-16.,-8.,0.,8.,16.]{for z in [-16.,-8.,0.,8.,16.]{
            let Some(id)=view.layout.cell_for(frame.local_to_body(DVec3::new(x,0.,z)).normalize()) else{return false;};ids.insert(id);
        }}
    }
    if ids.len()>128{return false;}
    for id in ids{for a in view.layout.vegetation_for_cell(&view.terrain,id){
        let margin=match a.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,VegetationKind::Deadwood|VegetationKind::AridRock=>2.8,_=>1.5};
        if body_points.iter().any(|p|industry_arc(p.normalize(),a.direction,&view.terrain)<radius+margin*a.scale_hint){return false;}
    }}true
}
fn ground_frame(world:&World,home:DVec3,ground:DVec3,bounds:Bounds,kind:BuildKind,live:bool)->Option<LocalFrame>{
    let gas=match kind{BuildKind::Gasanschluss{field}=>{if native_gas::NativeGasSites::field_at(world,ground)!=Some(field){return None;}Some(field)},_=>None};
    ground_frame_for(world,home,ground,bounds,gas,live)
}
fn ground_frame_for(world:&World,home:DVec3,ground:DVec3,bounds:Bounds,gas:Option<GasFieldId>,live:bool)->Option<LocalFrame>{
    let view=world.get_resource::<WorldView>()?;let dir=ground.try_normalize()?;let radius=footprint_radius(bounds)+0.12;
    if industry_arc(home,dir,&view.terrain)>INDUSTRY_YARD_M || !view.layout.matches_terrain(&view.terrain)
        ||view.layout.road_near(dir,radius).is_some()||view.layout.village_near(dir,radius).is_some()
        ||!native_gas::NativeGasSites::clear_of_reserved_except(world,ground,radius,gas)||!vegetation_clear(world,&[ground],radius){return None;}
    if live{
        let pilot=world.get_resource::<Pilot>()?;let center=view.center?;
        if industry_arc(center,dir,&view.terrain)+radius+1.>INDUSTRY_READY_M||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,center,pilot.frame,INDUSTRY_READY_M){return None;}
    }
    let sample=view.terrain.sample(dir)?;
    if sample.water!=terrain::WaterKind::Dry||sample.ground_position().distance(ground)>0.035{return None;}
    let frame=model_frame(ground)?;
    // Probe support at a 25cm grid over the actual whole projected model
    // envelope; no placement on roof/deck, road or uneven/water surface.
    let nx=((bounds.max.x-bounds.min.x)/0.25).ceil() as usize;let nz=((bounds.max.z-bounds.min.z)/0.25).ceil() as usize;
    if nx==0||nz==0||nx>48||nz>48{return None;}
    for ix in 0..=nx{for iz in 0..=nz{
        let x=bounds.min.x+(bounds.max.x-bounds.min.x)*ix as f32/nx as f32;
        let z=bounds.min.z+(bounds.max.z-bounds.min.z)*iz as f32/nz as f32;
        let p=frame.local_to_body(DVec3::new(x as f64,0.,z as f64));let direction=p.try_normalize()?;
        let s=view.terrain.sample(direction)?;let earth=s.ground_position();
        if s.water!=terrain::WaterKind::Dry||frame.body_to_local(earth).y.abs()>0.10
            ||live&&(view.support.blocked(earth)||view.support.support_radius(&view.terrain,direction).is_none_or(|r|(r-earth.length()).abs()>0.025)){return None;}
    }}Some(frame)
}
// Keep the identical conservative four-corner/padded tile predicate.
// The rectangle is also the read-set retained by a prepared static route.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct FrostRect{face:thaw::FrostFace,x0:u32,x1:u32,y0:u32,y1:u32}
impl FrostRect{
    fn clear(self,frost:&FrostSurface)->bool{
        (self.x0..=self.x1).all(|x|(self.y0..=self.y1).all(|y|
            frost.tile_is_clear(FrostTileKey{face:self.face,x,y})==Some(true)))
    }
}
fn frost_rect(frost:&FrostSurface,frame:LocalFrame,bounds:Bounds)->Option<FrostRect>{
    // On a cube face boundary reject rather than skip a sliver of retained snow.
    let mut cells=Vec::with_capacity(4);
    for x in [bounds.min.x,bounds.max.x]{for z in [bounds.min.z,bounds.max.z]{
        cells.push(frost.cell_at(frame.local_to_body(DVec3::new(x as f64,0.,z as f64)).normalize())?);
    }}
    let face=cells[0].face;if cells.iter().any(|c|c.face!=face){return None;}
    let edge=frost.tile_edge();let max=frost.face_resolution()-1;
    let x0=cells.iter().map(|c|c.x).min()?.saturating_sub(1)/edge;
    let x1=cells.iter().map(|c|c.x).max()?.saturating_add(1).min(max)/edge;
    let y0=cells.iter().map(|c|c.y).min()?.saturating_sub(1)/edge;
    let y1=cells.iter().map(|c|c.y).max()?.saturating_add(1).min(max)/edge;
    ((x1-x0+1).saturating_mul(y1-y0+1)<=MAX_FROST_TILES).then_some(FrostRect{face,x0,x1,y0,y1})
}
fn all_frost_clear(frost:&FrostSurface,frame:LocalFrame,bounds:Bounds)->bool{
    frost_rect(frost,frame,bounds).is_some_and(|r|r.clear(frost))
}
#[derive(Component,Clone,Copy)]
struct IndustryResident(BuildingId);
fn owner_entity(world:&World,mut e:Entity)->Option<BuildingId>{for _ in 0..32{
    if let Some(id)=world.get::<IndustryResident>(e){return Some(id.0);}
    e=world.get::<ChildOf>(e)?.parent();
}None}
fn actual_clear(world:&World,frame:LocalFrame,bounds:Bounds,skip:Option<BuildingId>,also_skip:Option<BuildingId>,gas:Option<GasFieldId>,frost:Option<&FrostSurface>,fleet_required:bool)->bool{
    let Some(pilot)=world.get_resource::<Pilot>() else{return false;};
    let Some(mut q)=world.try_query::<(Entity,&GlobalTransform,&Mesh3d,&SceneContactTag,Option<&InheritedVisibility>,Option<&Aabb>)>() else{return false;};
    // A real paid canonical row can still have a hidden/pending import. Its
    // immutable model bounds already occupy the yard, so visibility can never
    // grant a second overlapping purchase or cable.
    if world.get_resource::<IndustryPresentation>().is_some_and(|p|p.obstructs(frame,bounds,skip,also_skip)){return false;}
    let body=frame.local_to_body(bounds.center().as_dvec3());let half=(bounds.max-bounds.min)*0.5;
    let radius=f64::from(Vec2::new(half.x,half.z).length());let height=f64::from(half.y);
    if world.get_resource::<native_robots::RobotPresentation>().is_some_and(|p|p.blocks_body(body,radius,height)){return false;}
    // Only the actual selected owner may establish absence of a local
    // vehicle capability. Missing/temporarily scoped required Fleet is not
    // a clearance proof; an explicitly no-Fleet Host has no paid hull.
    if fleet_required{
        let Some(fleet)=world.get_resource::<fleet::Fleet>() else{return false;};
        let Some(view)=world.get_resource::<WorldView>() else{return false;};let Some(frost)=frost else{return false;};
        if fleet.blocks_paid_body(view,frost,body,radius,height){return false;}
    }
    let mut n=0usize;
    for (entity,tr,_,tag,visible,aabb) in q.iter(world){
        if !matches!(tag,SceneContactTag::SolidBlocker)||visible.is_some_and(|v|!v.get()){continue;}
        if gas.is_some()&&native_gas::root_id(world,entity)==gas{continue;}
        // All actual paid roots and route pieces have their conservative
        // immutable envelopes above, even before instance/visibility sync.
        if let Some(id)=owner_entity(world,entity){
            if world.get_resource::<IndustryPresentation>().is_some_and(|p|p.rows.contains_key(&id)){continue;}else{return false;}
        }
        let origin=frame.body_to_local(pilot.frame.local_to_body(tr.translation().as_dvec3()));
        if origin.length()>80.{continue;}
        n+=1;if n>MAX_BLOCKERS{return false;}
        let Some(a)=aabb else{return false;};
        let c=Vec3::from(a.center);let h=Vec3::from(a.half_extents);let source=Bounds{min:c-h,max:c+h};
        let mut b=Bounds::new();for p in source.corners(){b.add(frame.body_to_local(pilot.frame.local_to_body(tr.transform_point(p).as_dvec3())).as_vec3());}
        if !b.min.is_finite()||!b.max.is_finite()||bounds.overlap(b){return false;}
    }true
}
fn shape(world:&World,kind:BuildKind)->Option<Shape>{world.get_resource::<IndustryModels>()?.entry(world,kind)?.shape}
fn site(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->Option<LocalFrame>{
    let view=world.get_resource::<WorldView>()?;
    let m=shape(world,kind)?;let frame=ground_frame(world,home,ground,m.bounds,kind,live)?;
    if frost.is_some_and(|f|!frost_matches_terrain(&view.terrain,f)||!all_frost_clear(f,frame,m.bounds)){return None;}
    let b=conservative(m.bounds);
    let gas=match kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None};
    (!live||actual_clear(world,frame,b,skip,None,gas,frost,fleet_required)).then_some(frame)
}
fn cable_path(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,link:DVec3,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->Option<Vec<DVec3>>{
    let BuildKind::Solarzelle{speicher}=kind else{return None;};
    let view=world.get_resource::<WorldView>()?;
    if industry_arc(ground.normalize(),link.normalize(),&view.terrain)>MAX_LINK_M||industry_arc(home,link.normalize(),&view.terrain)>INDUSTRY_YARD_M{return None;}
    let solar=shape(world,kind)?;let storage=shape(world,BuildKind::Speicher)?;
    let a=connector_approach(solar,model_frame(ground)?,link)?;
    let b=connector_approach(storage,model_frame(link)?,ground)?;
    cable_path_with_endpoints(world,home,ground,link,speicher,a,b,skip,frost,live,fleet_required)
}
/// Same existing grounded round cable and exact current obstruction owner,
/// with separately verified physical endpoints. No substitute connector.
fn cable_path_with_endpoints(world:&World,home:DVec3,ground:DVec3,link:DVec3,speicher:BuildingId,
    a:DVec3,b:DVec3,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->Option<Vec<DVec3>>{
    let view=world.get_resource::<WorldView>()?;
    if frost.is_some_and(|f|!frost_matches_terrain(&view.terrain,f))
        ||industry_arc(ground.normalize(),link.normalize(),&view.terrain)>MAX_LINK_M||industry_arc(home,link.normalize(),&view.terrain)>INDUSTRY_YARD_M{return None;}
    let n=(a.distance(b)/0.30).ceil().clamp(2.,64.) as usize;
    let mut path=vec![a];for i in 1..n{
        let dir=a.lerp(b,i as f64/n as f64).try_normalize()?;let s=view.terrain.sample(dir)?;
        let point=s.ground_position()+dir*0.055;
        if s.water!=terrain::WaterKind::Dry||live&&view.support.blocked(s.ground_position())||view.layout.road_near(dir,0.15).is_some()||view.layout.village_near(dir,0.15).is_some()||!native_gas::NativeGasSites::clear_of_reserved(world,point,0.22){return None;}
        let frame=model_frame(point)?;let bounds=Bounds{min:Vec3::splat(-0.15),max:Vec3::splat(0.15)};
        if frost.is_some_and(|f|!all_frost_clear(f,frame,bounds)){return None;}
        if live&&!actual_clear(world,frame,bounds,skip,Some(speicher),None,frost,fleet_required){return None;}
        path.push(point);
    }path.push(b);
    if live{
        let frame=model_frame(ground)?;
        let presentation=world.get_resource::<IndustryPresentation>()?;
        // Include both actual endpoints and the exact whole segment boxes
        // used by cold validation, not just the intermediate sample points.
        for bounds in cable_boxes(frame,&path){
            if presentation.obstructs(frame,bounds,skip,Some(speicher)){return None;}
            let center=frame.local_to_body(bounds.center().as_dvec3());let local=model_frame(center)?;
            let b=mapped_bounds(frame,bounds,local);
            if !actual_clear(world,local,b,skip,Some(speicher),None,frost,fleet_required){return None;}
        }
    }
    vegetation_clear(world,&path,0.22).then_some(path)
}
fn link_id(kind:BuildKind)->Option<BuildingId>{match kind{BuildKind::Solarzelle{speicher}=>Some(speicher),BuildKind::Pipeline{from}=>Some(from),_=>None}}
fn upstream_gas_kind(world:&World,ground:DVec3)->BuildKind{
    native_gas::NativeGasSites::field_at(world,ground).map_or(BuildKind::Pipeline{from:BuildingId(0)},|field|BuildKind::Gasanschluss{field})
}
fn manifold_port(shape:Shape,frame:LocalFrame,towards:DVec3)->Option<DVec3>{
    let d=frame.body_to_local(towards).as_vec3()-shape.connector_center;let dir=Vec3::new(d.x,0.,d.z).try_normalize()?;
    let b=shape.connector_bounds;let radius=(b.max.x-b.min.x).min(b.max.z-b.min.z)*0.5;
    if !(0.34..=0.55).contains(&radius){return None;}
    // **Inside** the actual radial lower manifold, not a hollow dangling
    // cap at a guessed high socket. Opposite branches can use the existing
    // rotary body; the high authored Nozzle stays visible and unobstructed.
    let entry=Vec3::new(shape.connector_center.x,0.42,shape.connector_center.z)+dir*(radius-0.21);
    Some(frame.local_to_body(entry.as_dvec3()))
}
#[derive(Clone,Debug)]
struct PipePiece{model:Model,local:Transform,bounds:Bounds}
fn pipe_piece(world:&World,model:Model,local:Transform)->Option<PipePiece>{
    let source=world.get_resource::<IndustryModels>()?.part(world,model)?.shape?;
    let bounds=source.bounds.transform(&local);bounds.valid().then_some(PipePiece{model,local,bounds})
}
/// Exact same deterministic body-space parts for placement, capture/restore
/// and rendering. Unit original barrels and sleeves are aligned along +Y,
/// with gaps inside sleeves; V-saddles stand on sampled immutable ground.
fn pipe_geometry(world:&World,frame:LocalFrame,ground:DVec3,link:DVec3)->Option<Vec<PipePiece>>{
    let view=world.get_resource::<WorldView>()?;
    let distance=industry_arc(ground.try_normalize()?,link.try_normalize()?,&view.terrain);
    if !(1.0..=MAX_LINK_M).contains(&distance){return None;}
    let upstream=shape(world,upstream_gas_kind(world,link))?;
    let end=shape(world,BuildKind::Pipeline{from:BuildingId(0)})?;
    let a=manifold_port(upstream,model_frame(link)?,ground)?;
    let z=manifold_port(end,frame,link)?;
    pipe_geometry_with_endpoints(world,frame,ground,link,upstream.bounds,end.bounds,a,z)
}
/// Same original unit barrels, real sleeves and supported V-saddles.
/// Actual endpoints and end envelopes are supplied by their own original
/// measured sources. No change of legacy topology or scene registration.
fn pipe_geometry_with_endpoints(world:&World,frame:LocalFrame,ground:DVec3,link:DVec3,
    upstream:Bounds,end:Bounds,a:DVec3,z:DVec3)->Option<Vec<PipePiece>>{
    let view=world.get_resource::<WorldView>()?;
    let distance=industry_arc(ground.try_normalize()?,link.try_normalize()?,&view.terrain);
    if !(1.0..=MAX_LINK_M).contains(&distance){return None;}
    let n=(distance/PIPE_SPAN_M).ceil().clamp(2.,16.) as usize;
    let mut points=vec![a];
    for i in 1..n{
        let d=a.lerp(z,i as f64/n as f64).try_normalize()?;let s=view.terrain.sample(d)?;
        if s.water!=terrain::WaterKind::Dry||s.slope_radians().to_degrees()>12.{return None;}
        let p=s.ground_position();points.push(p+d*PIPE_HEIGHT_M);
    }
    points.push(z);
    let p:Vec<Vec3>=points.iter().map(|p|frame.body_to_local(*p).as_vec3()).collect();
    let mut pieces=Vec::with_capacity(n*3);
    for i in 0..n{
        let (a,b)=(p[i],p[i+1]);let v=b-a;let length=v.length();let axis=v.try_normalize()?;
        if !length.is_finite()||length<0.24||length>1.8{return None;}
        // No coincident ends. There is exactly one sleeve over each internal
        // gap and no secondary endpoint collar on the actual manifold.
        let left=if i==0{0.}else{0.045};let right=if i+1==n{0.}else{0.045};
        let start=a+axis*left;let end=b-axis*right;
        let t=Transform::from_translation((start+end)*0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y,axis))
            .with_scale(Vec3::new(PIPE_RADIUS_M,length-left-right,PIPE_RADIUS_M));
        pieces.push(pipe_piece(world,Model::Pipe,t)?);
        // Ensure the original full-diameter pipe is not visibly buried or
        // unsupported over sudden terrain changes between its saddles.
        for step in 1..8{
            let q=points[i].lerp(points[i+1],step as f64/8.);let d=q.try_normalize()?;
            let s=view.terrain.sample(d)?;let height=q.length()-s.ground_position().length();
            if s.water!=terrain::WaterKind::Dry||!(0.25..=0.58).contains(&height){return None;}
        }
    }
    for i in 1..n{
        let before=(p[i]-p[i-1]).try_normalize()?;let after=(p[i+1]-p[i]).try_normalize()?;
        if before.dot(after)<0.954{return None;} // bounded actual sleeve bend (<18 degrees)
        let axis=(p[i+1]-p[i-1]).try_normalize()?;
        let sleeve=Transform::from_translation(p[i]).with_rotation(Quat::from_rotation_arc(Vec3::Y,axis)).with_scale(Vec3::new(PIPE_RADIUS_M,0.18,PIPE_RADIUS_M));
        pieces.push(pipe_piece(world,Model::Sleeve,sleeve)?);
    }
    // Real V-saddles stand under barrel midspans, not the larger coupling
    // sleeve at a joint. Short endpoint sections are held by their original
    // grounded manifolds; never drive a new saddle through their footing.
    for i in 0..n{
        let center=points[i].lerp(points[i+1],0.5);let q=center.try_normalize()?;let sample=view.terrain.sample(q)?;let foot=sample.ground_position();
        if industry_arc(q,link.normalize(),&view.terrain)<footprint_radius(upstream)+0.40||industry_arc(q,ground.normalize(),&view.terrain)<footprint_radius(end)+0.40{continue;}
        if sample.water!=terrain::WaterKind::Dry||(center.length()-foot.length()-PIPE_HEIGHT_M).abs()>0.035{return None;}
        let up=frame.vector_to_local(q).as_vec3().try_normalize()?;
        let axis=(p[i+1]-p[i]).try_normalize()?;let forward=(axis-up*axis.dot(up)).try_normalize()?;
        let rot=Quat::from_mat3(&Mat3::from_cols(forward.cross(up),up,-forward));
        let saddle=Transform::from_translation(frame.body_to_local(foot).as_vec3()).with_rotation(rot);
        pieces.push(pipe_piece(world,Model::Saddle,saddle)?);
    }
    Some(pieces)
}
fn pipe_plan(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,link:DVec3,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->Option<Vec<PipePiece>>{
    let BuildKind::Pipeline{from}=kind else{return None;};
    let view=world.get_resource::<WorldView>()?;
    if industry_arc(home,link.try_normalize()?,&view.terrain)>INDUSTRY_YARD_M{return None;}
    let frame=model_frame(ground)?;let pieces=pipe_geometry(world,frame,ground,link)?;
    let gas=match upstream_gas_kind(world,link){BuildKind::Gasanschluss{field}=>Some(field),_=>None};
    pipe_plan_with_parts(world,home,frame,from,gas,pieces,skip,frost,live,fleet_required)
}
/// Real existing whole original pipe-piece placement/terrain/Frost check.
/// Only the specific actual connected upstream body is exempt at its joint.
fn pipe_plan_with_parts(world:&World,home:DVec3,frame:LocalFrame,from:BuildingId,gas:Option<GasFieldId>,pieces:Vec<PipePiece>,
    skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->Option<Vec<PipePiece>>{
    let view=world.get_resource::<WorldView>()?;
    if frost.is_some_and(|f|!frost_matches_terrain(&view.terrain,f)){return None;}
    let mut checks=Vec::with_capacity(pieces.len());
    for part in &pieces{
        // This center supplies only the exact radial earth position. The
        // full footprint/water/grade checks below still need real samples.
        let center=frame.local_to_body(part.bounds.center().as_dvec3());let dir=center.try_normalize()?;let earth=view.terrain.ground_position(dir)?;let local=model_frame(earth)?;
        let bounds=conservative(mapped_bounds(frame,part.bounds,local));let radius=footprint_radius(bounds)+0.05;
        if industry_arc(home,dir,&view.terrain)>INDUSTRY_YARD_M||view.layout.road_near(dir,radius).is_some()||view.layout.village_near(dir,radius).is_some()
            ||!native_gas::NativeGasSites::clear_of_reserved_except(world,earth,radius,gas){return None;}
        if live{
            let p=world.get_resource::<Pilot>()?;let observer=view.center?;
            if industry_arc(observer,dir,&view.terrain)+radius+1.>INDUSTRY_READY_M||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,observer,p.frame,INDUSTRY_READY_M)
                ||!actual_clear(world,local,bounds,skip,Some(from),gas,frost,fleet_required){return None;}
        }
        if frost.is_some_and(|f|!all_frost_clear(f,local,bounds)){return None;}
        // The entire authored load foot, not just its pivot, must sit on
        // dry low-relief terrain. The surrounding pipe also has real clearance.
        for x in [bounds.min.x,0.,bounds.max.x]{for z in [bounds.min.z,0.,bounds.max.z]{
            let d=local.local_to_body(DVec3::new(x as f64,0.,z as f64)).try_normalize()?;let s=view.terrain.sample(d)?;
            let p=s.ground_position();if s.water!=terrain::WaterKind::Dry||s.slope_radians().to_degrees()>12.
                ||part.model==Model::Saddle&&local.body_to_local(p).y.abs()>0.065
                ||live&&(view.support.blocked(p)||view.support.support_radius(&view.terrain,d).is_none_or(|r|(r-p.length()).abs()>0.025)){return None;}
        }}
        checks.push(earth);
    }
    // Include each physical span; no arbitrary long unsupported gap through
    // a tree. Original local immutable cell queries are de-duplicated.
    if live{
        let presentation=world.get_resource::<IndustryPresentation>()?;
        if pieces.iter().any(|piece|presentation.obstructs(frame,conservative(piece.bounds),skip,Some(from))){return None;}
    }
    vegetation_clear(world,&checks,0.8).then_some(pieces)
}
fn cable_boxes(frame:LocalFrame,path:&[DVec3])->Vec<Bounds>{path.windows(2).map(|p|{
    let a=frame.body_to_local(p[0]).as_vec3();let b=frame.body_to_local(p[1]).as_vec3();
    Bounds{min:a.min(b)-Vec3::splat(0.055),max:a.max(b)+Vec3::splat(0.055)}
}).collect()}
fn valid_site(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,link:Option<DVec3>,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool,fleet_required:bool)->bool{
    site(world,home,ground,kind,skip,frost,live,fleet_required).is_some()&&match kind{
        BuildKind::Speicher=>link.is_none(),
        BuildKind::Gasanschluss{field}=>link.is_none()&&native_gas::NativeGasSites::field_at(world,ground)==Some(field)
            &&frost.is_none_or(|f|world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_saved(world,field,ground,f))),
        BuildKind::Pipeline{..}=>link.and_then(|l|pipe_plan(world,home,ground,kind,l,skip,frost,live,fleet_required)).is_some(),
        BuildKind::Solarzelle{..}=>link.and_then(|l|cable_path(world,home,ground,kind,l,skip,frost,live,fleet_required)).is_some(),
        BuildKind::GasGenerator{..}=>false, // must use actual selected two-link proof
    }
}
/// One original selected Base/side-wing/access reservation, never a collider.
/// A conservative projected circle covers the whole actual loaded box, not
/// just the building anchor. Both paid and future wing plots remain free.
fn station_bounds_clear(plan:&NormalHomebasePlan,frame:LocalFrame,bounds:Bounds)->bool{
    if !bounds.valid(){return false;}
    let c=bounds.center();let h=(bounds.max-bounds.min)*0.5;
    let p=frame.local_to_body(DVec3::new(f64::from(c.x),0.,f64::from(c.z)));
    !plan.blocks_unrelated(p,f64::from(Vec2::new(h.x,h.z).length())+0.12)
}
/// Actual two-link geometry plan, not an accepted order, paid authority
/// or permission to create a model root. The later selected owner supplies
/// its genuine current canonical paid rows or validated detached candidate.
struct GeneratorSitePlan{
    scene:Handle<WorldAsset>,frame:LocalFrame,bounds:Bounds,gas_from:BuildingId,storage:BuildingId,
    pipe:Vec<PipePiece>,cable:Vec<DVec3>,
}
/// Resolve the actual existing paid upstream chain, never infer a pipeline
/// by a position alone. The field/root still needs its own real canonical
/// catalogue and Frost witness, even if the inlet attaches farther along.
fn generator_feed_root(world:&World,rows:&BTreeMap<BuildingId,Building>,mut id:BuildingId,frost:&FrostSurface)->Option<BuildingId>{
    for _ in 0..rows.len().min(512){
        let row=rows.get(&id)?;if row.id!=id{return None;}
        match row.kind{
            BuildKind::Pipeline{from} if from<id=>id=from,
            BuildKind::Gasanschluss{field}=>{
                let gas=world.get_resource::<native_gas::NativeGasSites>()?;
                return (native_gas::NativeGasSites::field_at(world,row.ground)==Some(field)
                    &&gas.confirms_saved(world,field,row.ground,frost)).then_some(id);
            },
            _=>return None,
        }
    }
    None
}
fn plan_generator_links(world:&World,actual_root:&Path,home:DVec3,ground:DVec3,
    gas_from:BuildingId,storage:BuildingId,rows:&BTreeMap<BuildingId,Building>,skip:Option<BuildingId>,
    frost:&FrostSurface,live:bool,fleet_required:bool,station_plan:Option<&NormalHomebasePlan>)->Option<GeneratorSitePlan>{
    let actual=world.get_resource::<GeneratorOriginal>()?.read(world,actual_root)?;
    plan_generator_links_with_read(world,&actual,home,ground,gas_from,storage,rows,skip,frost,live,fleet_required,station_plan)
}
fn plan_generator_links_with_read(world:&World,actual:&generator_geometry::GeneratorRead<'_>,home:DVec3,ground:DVec3,
    gas_from:BuildingId,storage:BuildingId,rows:&BTreeMap<BuildingId,Building>,skip:Option<BuildingId>,
    frost:&FrostSurface,live:bool,fleet_required:bool,station_plan:Option<&NormalHomebasePlan>)->Option<GeneratorSitePlan>{
    let view=world.get_resource::<WorldView>()?;
    if rows.len()>512||gas_from==storage||skip==Some(gas_from)||skip==Some(storage)
        ||!frost_matches_terrain(&view.terrain,frost){return None;}
    let feed=rows.get(&gas_from)?;let target=rows.get(&storage)?;
    if feed.id!=gas_from||target.id!=storage||target.kind!=BuildKind::Speicher
        ||!matches!(feed.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}){return None;}
    generator_feed_root(world,rows,gas_from,frost)?;
    // No exemption for the cabinet near a gas field, even when it has a
    // real pipeline link. The exact direct gas joint is route-only below.
    let model=actual.bounds();
    let frame=ground_frame_for(world,home,ground,model,None,live)?;
    if !all_frost_clear(frost,frame,model)||live&&!actual_clear(world,frame,conservative(model),skip,None,None,Some(frost),fleet_required){return None;}
    if industry_arc(home,feed.ground.try_normalize()?,&view.terrain)>INDUSTRY_YARD_M
        ||industry_arc(home,target.ground.try_normalize()?,&view.terrain)>INDUSTRY_YARD_M{return None;}
    let upstream=shape(world,feed.kind)?;let store=shape(world,target.kind)?;
    let ports=actual.ports(frame,feed.ground,target.ground)?;
    let upstream_port=manifold_port(upstream,model_frame(feed.ground)?,ground)?;
    let storage_port=connector_approach(store,model_frame(target.ground)?,ground)?;
    let pipe=pipe_geometry_with_endpoints(world,frame,ground,feed.ground,upstream.bounds,model,upstream_port,ports.inlet())?;
    let gas=match feed.kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None};
    let pipe=pipe_plan_with_parts(world,home,frame,gas_from,gas,pipe,skip,Some(frost),live,fleet_required)?;
    let cable=cable_path_with_endpoints(world,home,ground,target.ground,storage,ports.outlet(),storage_port,skip,Some(frost),live,fleet_required)?;
    if !ports.allows_paths(&pipe,&cable){return None;}
    let gas_boxes:Vec<_>=pipe.iter().map(|p|conservative(p.bounds)).collect();
    let power_boxes=cable_boxes(frame,&cable);
    if gas_boxes.is_empty()||power_boxes.is_empty(){return None;}
    // New two-link path additionally checks the full actual round cable
    // segment footprint even on detached restore, not only its samples.
    for b in &power_boxes{
        let center=frame.local_to_body(b.center().as_dvec3());let dir=center.try_normalize()?;
        let ground=view.terrain.ground_position(dir)?;let local=model_frame(ground)?;
        if !all_frost_clear(frost,local,mapped_bounds(frame,*b,local)){return None;}
    }
    // Check true existing candidate roots in detached topology as well.
    // Own housing has NO connected-row exception; each distinct route
    // shares only its own original paid endpoint, never the opposite ID.
    for (&id,b) in rows{
        if b.id!=id{return None;}
        if Some(id)==skip{continue;}
        let other=match b.kind{BuildKind::GasGenerator{..}=>actual.bounds(),_=>shape(world,b.kind)?.bounds};
        let mapped=mapped_bounds(model_frame(b.ground)?,conservative(other),frame);
        if !mapped.valid()||conservative(model).overlap(mapped)
            ||id!=gas_from&&gas_boxes.iter().any(|q|q.overlap(mapped))
            ||id!=storage&&power_boxes.iter().any(|q|q.overlap(mapped)){return None;}
    }
    if let Some(plan)=station_plan{
        if !plan.matches(&view.terrain,&view.layout)||!station_bounds_clear(plan,frame,conservative(model))
            ||gas_boxes.iter().chain(&power_boxes).any(|b|!station_bounds_clear(plan,frame,*b)){return None;}
    }
    // Other detached route-to-route comparisons, actual actor/source,
    // immutable paid ledger and new BuildingId allocation remain in the
    // existing owner/capture/restore transaction, not this geometry helper.
    Some(GeneratorSitePlan{scene:actual.scene(),frame,bounds:model,gas_from,storage,pipe,cable})
}
/// Retain the actual Frost read-set of the exact accepted two-link plan.
/// These are the same cabinet, pipe-part, intermediate cable and whole
/// cable-box rectangles checked by plan_generator_links_with_read. The
/// separately authenticated feed field is still read from live Frost.
fn generator_route_rects(world:&World,frost:&FrostSurface,plan:&GeneratorSitePlan)->Option<Vec<FrostRect>>{
    let view=world.get_resource::<WorldView>()?;
    let frame=plan.frame;
    let mut rects=vec![frost_rect(frost,frame,plan.bounds)?];
    for part in &plan.pipe{
        let center=frame.local_to_body(part.bounds.center().as_dvec3());
        let local=model_frame(view.terrain.ground_position(center.try_normalize()?)?)?;
        rects.push(frost_rect(frost,local,conservative(mapped_bounds(frame,part.bounds,local)))?);
    }
    for &point in plan.cable.iter().skip(1).take(plan.cable.len().saturating_sub(2)){
        rects.push(frost_rect(frost,model_frame(point)?,Bounds{min:Vec3::splat(-0.15),max:Vec3::splat(0.15)})?);
    }
    for bounds in cable_boxes(frame,&plan.cable){
        let center=frame.local_to_body(bounds.center().as_dvec3());
        let local=model_frame(view.terrain.ground_position(center.try_normalize()?)?)?;
        rects.push(frost_rect(frost,local,mapped_bounds(frame,bounds,local))?);
    }
    // Never truncate the checked set; equivalent rectangles may be shared.
    rects.sort_unstable_by_key(|r|(r.face,r.x0,r.x1,r.y0,r.y1));
    rects.dedup();
    rects.iter().all(|r|r.clear(frost)).then_some(rects)
}
fn same_ground(a:DVec3,b:DVec3)->bool{a.to_array().map(f64::to_bits)==b.to_array().map(f64::to_bits)}
fn same_links(a:BuildLinks,b:BuildLinks)->bool{match (a,b){
    (BuildLinks::None,BuildLinks::None)=>true,(BuildLinks::One(a),BuildLinks::One(b))=>same_ground(a,b),
    (BuildLinks::Generator{gas_from:a,storage:b},BuildLinks::Generator{gas_from:x,storage:y})=>same_ground(a,x)&&same_ground(b,y),_=>false,
}}
fn actual_generator_links(rows:&BTreeMap<BuildingId,Building>,from:BuildingId,storage_id:BuildingId,links:BuildLinks)->bool{
    let BuildLinks::Generator{gas_from,storage}=links else{return false;};
    from!=storage_id&&rows.get(&from).is_some_and(|b|b.id==from&&same_ground(b.ground,gas_from)
        &&matches!(b.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))
        &&rows.get(&storage_id).is_some_and(|b|b.id==storage_id&&same_ground(b.ground,storage)&&b.kind==BuildKind::Speicher)
}
fn generator_saved_plan(world:&World,home:DVec3,b:&Building,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface,
    station:Option<&NormalHomebasePlan>)->Option<GeneratorSitePlan>{
    let BuildKind::GasGenerator{from,speicher}=b.kind else{return None;};
    if from>=b.id||speicher>=b.id||!actual_generator_links(rows,from,speicher,links){return None;}
    let actual=world.get_resource::<GeneratorOriginal>()?.read_current(world)?;
    plan_generator_links_with_read(world,&actual,home,b.ground,from,speicher,rows,Some(b.id),frost,false,false,station)
}
pub(super) fn generator_profile_matches(world:&World,forest:&save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
    match expected{
        None=>!world.contains_resource::<GeneratorOriginal>(),
        Some(terms)=>world.get_resource::<WorldView>().is_some_and(|v|
            global_save_adapter::global_save_profile(&v.terrain,&v.layout,forest.nominal_frost_thickness_m).is_ok_and(|p|p.identity()==forest))
            &&world.get_resource::<GeneratorOriginal>().and_then(|s|s.read_current(world)).is_some_and(|r|r.terms()==terms),
    }
}
/// Cheap actual loaded bank read between frames. The original source
/// verification, exact model/terms pin, connector graph and roots are still
/// checked in the paid placement, detached staging and final deep witnesses.
pub(super) fn generator_loaded_source_current(world:&World,root:&Path,expected:FrozenGasGeneratorTerms)->bool{
    world.get_resource::<GeneratorOriginal>().is_some_and(|s|s.selected_root_matches(root)&&s.loaded_current(world,expected))
}
/// Exact selected generator network identity; the bytes are the actual
/// frozen domain terms from the already authenticated canonical bridge.
pub(super) fn combined_generator_binding(bridge:&GlobalSessionBridge,expected:Option<FrozenGasGeneratorTerms>)->bool{
    bridge.hd_combined_network_terms().is_some()&&match (expected,bridge.hd_combined_generator_network_terms()){
        (None,None)=>true,(Some(terms),Some(actual))=>terms.frozen_identity_bytes().is_ok_and(|b|b.as_slice()==actual),_=>false,
    }
}
/// Real local paid owner only. A matching original asset by itself does not
/// select the generator, and a Guest can never become a paid industry owner.
pub(super) fn selected_generator_role_current(play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,
    expected:FrozenGasGeneratorTerms)->bool{
    let bridge=&play.bridge;
    bridge.fault().is_none()&&owner.fault().is_none()&&bridge.extended_world_identity()==Some(owner.world_identity())
        &&owner.generator_terms()==Some(expected)&&owner.industry().is_some_and(|i|i.generator_enabled()&&i.generator_terms()==Some(expected))
        &&owner.storage_power_enabled()&&owner.combined_station_industry_enabled()&&match bridge.role(){
            SessionRole::Solo=>!owner.hd_combined_generator_network_selected()&&bridge.hd_combined_generator_network_terms().is_none(),
            SessionRole::Host=>owner.hd_combined_generator_network_selected()&&owner.robot_power_enabled()&&combined_generator_binding(bridge,Some(expected))
                &&bridge.network_world()==Some(owner.world_identity())&&!bridge.hd_network_quarantined()&&!owner.station_activation_pending(),
            SessionRole::Guest=>false,
        }
}
fn station_build_clear(world:&World,plan:&NormalHomebasePlan,home:DVec3,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool{
    let Some(frame)=model_frame(ground)else{return false;};let Some(model)=shape(world,kind)else{return false;};
    if !station_bounds_clear(plan,frame,conservative(model.bounds)){return false;}
    match (kind,link){
        (BuildKind::Speicher|BuildKind::Gasanschluss{..},None)=>true,
        (BuildKind::Solarzelle{..},Some(link))=>cable_path(world,home,ground,kind,link,None,None,false,false)
            .is_some_and(|path|{let boxes=cable_boxes(frame,&path);!boxes.is_empty()&&boxes.into_iter().all(|b|station_bounds_clear(plan,frame,b))}),
        (BuildKind::Pipeline{..},Some(link))=>pipe_geometry(world,frame,ground,link).is_some_and(|pieces|
            !pieces.is_empty()&&pieces.into_iter().all(|p|station_bounds_clear(plan,frame,conservative(p.bounds)))),
        _=>false,
    }
}
/// Exact actual detached candidate reservation closure. Per-row physical
/// Frost, source, building and robot checks in the existing IndustryRestore
/// remain mandatory. No hidden alternate owner or scene-derived payment.
pub(super) fn combined_station_topology(world:&World,plan:&NormalHomebasePlan,read:&CombinedStationIndustryRead<'_>)->bool{
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(home)=plan.base().frame.origin.try_normalize()else{return false;};
    if !plan.matches(&view.terrain,&view.layout)||!read.selection.matches_plan(plan)||read.world.epoch==0||read.world.profile==0
        ||!frost_matches_terrain(&view.terrain,read.frost)
        ||read.buildings.len()>512||read.fields.len()>512||!IndustryModels::ready(world)||!native_gas::NativeGasSites::ready(world)||!native_robots::RobotModels::ready(world){return false;}
    let actual=match read.generator_terms{
        Some(expected)=>{
            let Some(r)=world.get_resource::<GeneratorOriginal>().and_then(|s|s.read_current(world)).filter(|r|r.terms()==expected)else{return false;};Some(r)
        },None=>None,
    };
    for (&id,b) in read.buildings{
        if id!=b.id{return false;}
        if let BuildKind::GasGenerator{from,speicher}=b.kind{
            let Some(r)=actual.as_ref()else{return false;};
            if from>=id||speicher>=id||plan_generator_links_with_read(world,r,home,b.ground,from,speicher,read.buildings,Some(id),
                read.frost,false,false,Some(plan)).is_none(){return false;}
            continue;
        }
        let link=match b.kind{
            BuildKind::Solarzelle{speicher}=>match read.buildings.get(&speicher){Some(q) if q.kind==BuildKind::Speicher=>Some(q.ground),_=>return false},
            BuildKind::Pipeline{from}=>match read.buildings.get(&from){Some(q) if matches!(q.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})=>Some(q.ground),_=>return false},
            BuildKind::Gasanschluss{field}=>{if read.fields.get(&field)!=Some(&b.ground){return false;}None},
            BuildKind::Speicher=>None,
            BuildKind::GasGenerator{..}=>return false, // no old single-link station proof
        };
        if !station_build_clear(world,plan,home,b.ground,b.kind,link){return false;}
    }
    if read.fields.values().any(|&ground|plan.blocks_unrelated(ground,global_gas_sites::GAS_SITE_RADIUS_M)){return false;}
    native_robots::combined_reservation_clear(world,plan,read.robots,read.frost)
}
/// Real candidate bound to the exact authority source at the instant of an
/// explicit quote/confirm; caller must construct a fresh witness for each.
#[derive(Clone,Copy)]
pub(super) struct BuildCandidate{pub ground:DVec3,pub kind:BuildKind,pub link:Option<DVec3>}
/// A distinct typed request, never encoded by the legacy single-link field.
#[derive(Clone,Copy)]
pub(super) struct GeneratorBuildCandidate{pub ground:DVec3,pub kind:BuildKind,pub links:BuildLinks}
struct RobotGroundSink<'a>{pending:&'a mut SnowDirtyQueue,
    stream:&'a GlobalStreamRender,history_ready:bool,wet:Option<&'a mut MeltWetness>,
    scanner_external:&'a mut crate::restscanner::session::ExternalChanges}
/// A temporary borrow of the one actual Fleet during the same confirmed
/// Industry dispatch. The opaque demand was prepared by that Fleet itself;
/// no battery copy, requested kWh from the UI or independent power clock.
struct StoragePowerSink<'a>{fleet:&'a mut fleet::Fleet,demand:Option<fleet::FleetStorageDemand>,frame:global_world_time::ConfirmedWorldFrame,role:SessionRole}
/// Actual currently simulated Host-owned peer body, captured in the same
/// native candidate frame before the quiesce claim. No guest coordinate or
/// retired render avatar supplies collision clearance.
#[derive(Clone,Copy)]
struct MutationPeerProof{
    binding:crate::transport::SessionBinding,source:u64,frame:global_world_time::ConfirmedWorldFrame,
    clock:global_world_time::WorldTimeSnapshot,center:DVec3,radius:f64,
}
impl MutationPeerProof{
    fn current(play:&NativeSessionPlay)->Option<Self>{
        let b=&play.bridge;
        if !b.topology_mutation_supported()||!b.host_industry_topology_locked()||!b.topology_mutation_quote_allowed(){return None;}
        let read=play.controls.host_peer_body_read(b).ok()?;
        if !read.matches(b,&play.controls){return None;}
        let binding=read.snapshot()?.binding;
        if b.host_industry_topology_binding()!=Some(binding){return None;}
        let body=read.body()?;let foot=DVec3::from_array(body.foot_body);let up=foot.try_normalize()?;
        let height=b.runtime().settings().body(body.crouched);
        if !height.is_finite()||height<0.6||!foot.is_finite(){return None;}
        let center=foot+up*height*0.5;
        let radius=(0.35f64.powi(2)+(height*0.5).powi(2)).sqrt();
        Some(Self{binding,source:b.source_sequence()?,frame:b.extended_active_frame()?,
            clock:b.confirmed_world_time()?,center,radius})
    }
    fn matches(self,b:&GlobalSessionBridge,target:TopologyMutationTarget)->bool{
        b.topology_mutation_supported()&&b.host_industry_topology_binding()==Some(self.binding)
            &&b.extended_world_identity()==Some(self.binding.world)&&b.source_sequence()==Some(self.source)
            &&b.extended_active_frame()==Some(self.frame)&&b.confirmed_world_time()==Some(self.clock)
            &&(b.topology_mutation_progress(target)==Ok(MutationProgress::Ready)||b.topology_mutation_claimed(target))
    }
    fn clear(self,frame:LocalFrame,bounds:Bounds)->bool{
        !body_overlap(conservative(bounds),frame.body_to_local(self.center).as_vec3(),self.radius,self.radius)
    }
}
fn ordinary_peer_clear(world:&World,home:DVec3,c:BuildCandidate,frost:&FrostSurface,fleet_required:bool,peer:MutationPeerProof)->bool{
    let Some(frame)=model_frame(c.ground)else{return false;};
    let Some(model)=shape(world,c.kind)else{return false;};
    if !peer.clear(frame,model.bounds){return false;}
    match c.kind{
        BuildKind::Pipeline{..}=>c.link.and_then(|link|pipe_geometry(world,frame,c.ground,link))
            .is_some_and(|parts|!parts.is_empty()&&parts.iter().all(|p|peer.clear(frame,p.bounds))),
        BuildKind::Solarzelle{..}=>c.link.and_then(|link|cable_path(world,home,c.ground,c.kind,link,None,Some(frost),true,fleet_required))
            .is_some_and(|path|path.len()>=2&&cable_boxes(frame,&path).into_iter().all(|b|peer.clear(frame,b))),
        BuildKind::GasGenerator{..}=>false, // separately proven two-link geometry below
        _=>c.link.is_none(),
    }
}
pub(super) struct IndustryScene<'a>{world:&'a World,home:DVec3,identity:replica::WorldIdentity,forest:save::ForestWorldIdentity,source:u64,scene_ready:bool,actor:Option<DVec3>,candidate:Option<BuildCandidate>,gas:Option<native_gas::GasSiteProof>,
    station_plan:Option<&'a NormalHomebasePlan>,
    generator_expected:Option<FrozenGasGeneratorTerms>,generator_root:Option<PathBuf>,generator_candidate:Option<GeneratorBuildCandidate>,
    mutation_peer:Option<MutationPeerProof>,peer_clear_build:Option<TopologyMutationTarget>,robot_target:Option<TopologyMutationTarget>,
    allow_robots:bool,combined_robot_tracks:Option<FrozenRobotTrackProfile>,robots:Option<native_robots::RobotScene<'a>>,robot_sink:Option<RobotGroundSink<'a>>,storage_power:Option<StoragePowerSink<'a>>}
/// The existing parked electric Fleet consumes one real source-backed
/// receipt. Old Solo remains unchanged; only the distinct released V17
/// Host without a connected topology peer can use the same local route.
/// A Guest or an unsupported connected dynamic body never enters it.
pub(super) fn local_storage_role(play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner)->bool{
    // E288 never scopes out the player Fleet for a storage grant. The
    // existing timed industry owner allocates to its paid robots directly.
    if owner.robot_power_enabled(){return false;}
    let bridge=&play.bridge;
    match bridge.role(){
        SessionRole::Solo=>true,
        SessionRole::Host=>bridge.hd_combined_network_terms().is_some()&&!bridge.hd_network_quarantined()
            &&!bridge.host_industry_topology_locked()&&bridge.host_industry_topology_binding().is_none()
            &&!owner.station_activation_pending()&&owner.combined_station_industry_enabled()
            &&bridge.extended_world_identity()==Some(owner.world_identity())&&bridge.network_world()==Some(owner.world_identity()),
        SessionRole::Guest=>false,
    }
}
impl<'a> IndustryScene<'a>{
    pub(super) fn current(world:&'a World,play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,home:DVec3,request:Option<BuildCandidate>)->Option<Self>{
        let bridge=&play.bridge;
        if bridge.role()==SessionRole::Guest||bridge.fault().is_some(){return None;}
        let identity=bridge.extended_world_identity()?;let source=bridge.source_sequence()?;let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
        if owner.world_identity()!=identity||owner.fault().is_some(){return None;}
        let station_plan=if owner.combined_station_industry_enabled(){
            let plan=native_homebase::selected_station_reservation(world,bridge)?;
            let owner_plan=match bridge.role(){
                SessionRole::Host if bridge.hd_combined_network_terms().is_some()=>owner.hd_network_scene_selection().map(|(plan,_)|plan),
                SessionRole::Solo=>owner.normal_homebase_selection(),_=>None,
            };
            if owner_plan!=Some(plan.frozen_selection_bytes().as_slice()){return None;}Some(plan)
        }else{None};
        let home=if let Some(plan)=station_plan{plan.base().frame.origin.try_normalize()?}else{home};
        let fleet_required=owner.fleet_profile().is_some();let fleet_active=world.get_resource::<native_fleet::NativeFleetFrame>().is_some_and(|gate|gate.is_active(play));
        let generator_expected=owner.generator_terms();
        // A selected generator owner whose exact combined role has changed
        // is not a partial local scene, even for an otherwise neutral tick.
        if generator_expected.is_some_and(|terms|!selected_generator_role_current(play,owner,terms)){return None;}
        let generator_ready=match generator_expected{
            Some(expected)=>selected_generator_role_current(play,owner,expected)
                &&generator_loaded_source_current(world,&play.root,expected),
            None=>!world.contains_resource::<GeneratorOriginal>(),
        };
        let current=generator_ready&&(!bridge.hd_combined_network_terms().is_some()||!bridge.hd_network_quarantined())&&IndustryModels::ready(world)&&play.history_ready&&play.snow_ready&&!play.fatal_visual
            && play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
            && bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            && bridge.guest_session()==play.object_guest_session
            &&view.center.is_some_and(|center|world.get_resource::<GlobalDecorBridge>().is_some_and(|d|d.local_ready_current(world,center,pilot.frame,INDUSTRY_READY_M)));
        let movement=*bridge.runtime().movement();
        // Canonical storage may advance in a confirmed frame even without a
        // local build witness; a scene boundary only disables placement.
        // An explicitly absent Host fleet capability is real no-Fleet, not
        // a missing required active resource. Mutable scoped storage does
        // not assert foot/build access (no such actions occur in its tick).
        let local_foot=if fleet_required{fleet_active&&world.get_resource::<fleet::Fleet>().is_some_and(|f|!f.seated()&&!f.garage_open())}
            else{!fleet_active};
        let actor=(current&&movement.grounded()&&local_foot).then_some(movement.foot_body());
        let frost=bridge.surface()?;
        let candidate=request.filter(|c|actor.is_some_and(|foot|{
            let Some(frame)=model_frame(c.ground) else{return false;};let Some(model)=shape(world,c.kind) else{return false;};
            let p=frame.body_to_local(foot).as_vec3();
            !projected_overlap(conservative(model.bounds),p,0.30)&&valid_site(world,home,c.ground,c.kind,c.link,None,Some(frost),true,fleet_required)
                &&station_plan.is_none_or(|plan|station_build_clear(world,plan,home,c.ground,c.kind,c.link))
                &&match (c.kind,c.link){
                    (BuildKind::Pipeline{..},Some(link))=>pipe_geometry(world,frame,c.ground,link).is_some_and(|pieces|
                        pieces.iter().all(|piece|!projected_overlap(conservative(piece.bounds),p,0.30))),
                    _=>true,
                }
        }));
        // The real selected immutable tracked source must be recognized
        // even in a stationary V17 tick with no dynamic RobotScene. A
        // separate actual current physical scene below grants work/quotes.
        let combined_robot_tracks=if bridge.role()==SessionRole::Host&&bridge.hd_combined_network_terms().is_some()
            &&bridge.network_world()==Some(identity)&&!bridge.hd_network_quarantined()
            &&!owner.station_activation_pending()&&owner.combined_station_industry_enabled(){
            owner.robot_track_profile().cloned()
        }else{None};
        let allow_robots=bridge.role()==SessionRole::Solo||combined_robot_tracks.is_some();
        let mutation_peer=MutationPeerProof::current(play);
        let peer_clear_build=mutation_peer.zip(candidate).and_then(|(peer,c)|ordinary_peer_clear(world,home,c,frost,fleet_required,peer)
            .then(||owner.industry().map(|i|TopologyMutationTarget::Building(i.supply().next_building_id().0))).flatten());
        let robot_target=owner.industry().map(|i|TopologyMutationTarget::Robot(i.robots().next_robot_id().0));
        Some(Self{world,home,identity,forest:bridge.profile().identity().clone(),source,scene_ready:current,actor,candidate,gas:None,station_plan,
            generator_expected,generator_root:generator_expected.map(|_|play.root.clone()),generator_candidate:None,
            mutation_peer,peer_clear_build,robot_target,allow_robots,combined_robot_tracks,robots:None,robot_sink:None,storage_power:None})
    }
    /// The actual local selected owner prepares a fresh typed input at quote
    /// and confirm. The full actual geometry/paid-map check occurs inside
    /// the one owner callback; no duplicated heavy live placement scan.
    pub(super) fn current_generator(world:&'a World,play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,
        home:DVec3,request:GeneratorBuildCandidate)->Option<Self>{
        let mut scene=Self::current(world,play,owner,home,None)?;
        if scene.generator_expected.is_none()||scene.actor.is_none()||!scene.scene_ready
            ||!matches!(request.kind,BuildKind::GasGenerator{..})
            ||!same_links(request.links,owner.industry()?.supply().resolved_build_links(request.kind).ok()?){return None;}
        scene.generator_candidate=Some(request);
        if let Some(peer)=scene.mutation_peer{
            let BuildKind::GasGenerator{from,speicher}=request.kind else{return None;};
            let industry=owner.industry()?;let frost=play.bridge.surface()?;
            let plan=plan_generator_links(world,&play.root,scene.home,request.ground,from,speicher,
                industry.supply().buildings(),None,frost,true,true,scene.station_plan);
            if plan.is_some_and(|plan|peer.clear(plan.frame,plan.bounds)
                &&plan.pipe.iter().all(|part|peer.clear(plan.frame,part.bounds))
                &&cable_boxes(plan.frame,&plan.cable).into_iter().all(|bounds|peer.clear(plan.frame,bounds))){
                scene.peer_clear_build=Some(TopologyMutationTarget::Building(industry.supply().next_building_id().0));
            }
        }
        Some(scene)
    }
    pub(super) fn with_gas(mut self,bridge:&GlobalSessionBridge,proof:native_gas::GasSiteProof)->Result<Self,String>{
        if bridge.extended_world_identity()!=Some(self.identity)||bridge.source_sequence()!=Some(self.source)||!proof.matches(bridge,proof.id,proof.ground)
            ||self.station_plan.is_some_and(|p|p.blocks_unrelated(proof.ground,global_gas_sites::GAS_SITE_RADIUS_M)){
            return Err("foreign current gas-site proof or selected original station reservation".into());}
        self.gas=Some(proof);Ok(self)
    }
    pub(super) fn with_robots(mut self,bridge:&GlobalSessionBridge,owner:&global_extended_owner::ExtendedSessionOwner,
        robots:Option<native_robots::RobotScene<'a>>)->Self{
        if !self.allow_robots{return self;}
        if let Some(expected)=self.combined_robot_tracks.as_ref(){
            // The passed actual owner may be scoped outside ECS. Match the
            // original paid support, current frame/source and the actual
            // native current Fleet+peer+RobotScene, never an old footprint.
            self.robots=robots.filter(|r|{
                let bound=bridge.extended_world_identity()==Some(self.identity)&&bridge.source_sequence()==Some(self.source)
                    &&owner.world_identity()==self.identity&&owner.robot_track_profile()==Some(expected);
                if r.is_autonomous(){
                    // A distinct ongoing paid job witness. Never substitute
                    // this for actual local station/purchase/control proof.
                    bound&&owner.robot_power_enabled()&&!owner.station_activation_pending()
                        &&self.station_plan.is_some()&&owner.station_read(bridge).is_ok()
                        &&r.autonomous_work_source(bridge,expected)
                }else{
                    bound&&self.scene_ready
                        &&self.station_plan.is_some_and(|plan|native_homebase::ready_plan_with_owner(self.world,bridge,owner)==Some(plan)
                            &&owner.station_read(bridge).ok().is_some_and(|read|self.world.get_resource::<WorldView>().is_some_and(|view|
                                view.support.normal_vehicle_support_ready(plan,read.paid_stage().paid_wings().len()))))
                        &&r.combined_host_source(bridge,expected)
                }
            });
        }else{
            self.robots=robots.filter(|r|!r.is_autonomous()||owner.robot_power_enabled()
                &&owner.robot_track_profile().is_some_and(|expected|r.autonomous_work_source(bridge,expected)));
        }
        if let Some((r,target))=self.robots.as_ref().zip(self.robot_target){r.bind_purchase_target(target);}
        self
    }
    /// Optional explicit storage-power profile. The call site holds the
    /// actual current active local Fleet and validated scene. V17 must be
    /// released and have no connected peer; inactive/Guest/legacy network
    /// never obtain a grant.
    pub(super) fn with_storage_power(mut self,play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,
        frame:global_world_time::ConfirmedWorldFrame,fleet:&'a mut fleet::Fleet)->Result<Self,String>{
        let bridge=&play.bridge;
        if owner.world_identity()!=self.identity||!owner.storage_power_enabled()||!local_storage_role(play,owner)||bridge.extended_world_identity()!=Some(self.identity)
            ||bridge.source_sequence()!=Some(self.source)||bridge.extended_active_frame()!=Some(frame)||bridge.fault().is_some(){
            return Err("foreign native storage power frame".into());
        }
        if !self.scene_ready||!frame.simulated_dt_s.is_finite()||frame.simulated_dt_s<=0.
            ||!self.world.get_resource::<GlobalStreamRender>().is_some_and(|s|s.observers_ready()){
            return Ok(self); // supply still advances independently; no local consumer
        }
        if let Some(demand)=native_fleet::prepare_industry_storage_demand(self.world,play,owner,fleet,frame)?{
            self.storage_power=Some(StoragePowerSink{fleet,demand:Some(demand),frame,role:bridge.role()});
        }
        Ok(self)
    }
    pub(super) fn with_robot_sink(mut self,pending:&'a mut SnowDirtyQueue,
        stream:&'a GlobalStreamRender,history_ready:bool,wet:Option<&'a mut MeltWetness>,
        scanner_external:&'a mut crate::restscanner::session::ExternalChanges)->Self{
        self.robot_sink=Some(RobotGroundSink{pending,stream,history_ready,wet,scanner_external});self
    }
}
/// Cold and capture use the exact seeded outdoor yard, original shape and
/// candidate canonical frost independent of the current streamed observer.
/// Thus saving away from home is not artificially blocked by an unloaded
/// old scene; live new purchases still need actual resident mesh clearance.
pub(super) struct IndustryRestore<'a>{pub world:&'a World,pub home:DVec3,pub allow_robots:bool}
impl ExtendedSceneWitness for IndustryRestore<'_>{
    fn confirmed_field(&self,_:GasFieldId,_:DVec3)->bool{false}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{valid_site(self.world,self.home,b.ground,b.kind,link,Some(b.id),None,false,false)}
    fn confirmed_scanner_catalogue(&self,forest:&save::ForestWorldIdentity)->bool{self.world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_catalogue(self.world,forest))}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{
        self.world.get_resource::<WorldView>().is_some_and(|v|frost_matches_terrain(&v.terrain,frost))
            &&self.world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_saved(self.world,id,ground,frost))
    }
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{
        valid_site(self.world,self.home,b.ground,b.kind,link,Some(b.id),Some(frost),false,false)
    }
    fn confirmed_saved_building_links(&self,b:&Building,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        if matches!(b.kind,BuildKind::GasGenerator{..}){
            self.allow_robots&&generator_saved_plan(self.world,self.home,b,links,rows,frost,None).is_some()
        }else{links.legacy().is_some_and(|l|self.confirmed_saved_building(b,l,frost))}
    }
    fn confirmed_generator_profile(&self,forest:&save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
        (expected.is_none()||self.allow_robots)&&generator_profile_matches(self.world,forest,expected)
    }
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{
        // Cold detached rows have not spawned any entities. Check all actual
        // immutable original model boxes and every modeled cable segment
        // against the candidate topology before a paid owner may be restored.
        if buildings.len()>512||!self.world.get_resource::<WorldView>().is_some_and(|v|frost_matches_terrain(&v.terrain,frost)){return false;}
        let has_generator=buildings.iter().any(|b|matches!(b.kind,BuildKind::GasGenerator{..}));
        let original=if has_generator{
            if !self.allow_robots{return false;}
            let Some(actual)=self.world.get_resource::<GeneratorOriginal>().and_then(|s|s.read_current(self.world))else{return false;};
            Some(actual)
        }else{None};
        let paid:BTreeMap<_,_>=if has_generator{buildings.iter().map(|b|(b.id,b.clone())).collect()}else{BTreeMap::new()};
        if has_generator&&paid.len()!=buildings.len(){return false;}
        let mut rows=Vec::with_capacity(buildings.len());
        for b in buildings {let Some(frame)=model_frame(b.ground) else{return false;};
            let bounds=if matches!(b.kind,BuildKind::GasGenerator{..}){
                let Some(actual)=original.as_ref()else{return false;};actual.bounds()
            }else{let Some(m)=shape(self.world,b.kind) else{return false;};m.bounds};
            rows.push((b,frame,conservative(bounds)));
        }
        for (i,(_,frame,bounds)) in rows.iter().enumerate(){for (_,other,box_) in rows.iter().skip(i+1){
            if bounds.overlap(mapped_bounds(*other,*box_,*frame)){return false;}
        }}
        let mut routes=Vec::new();
        for (b,frame,_) in &rows{
            if let BuildKind::GasGenerator{from,speicher}=b.kind{
                let Some(actual)=original.as_ref()else{return false;};
                if from>=b.id||speicher>=b.id{return false;}
                let Some(plan)=plan_generator_links_with_read(self.world,actual,self.home,b.ground,from,speicher,&paid,Some(b.id),frost,false,false,None)else{return false;};
                let gas_boxes=plan.pipe.into_iter().map(|p|conservative(p.bounds)).collect::<Vec<_>>();
                let power_boxes=cable_boxes(*frame,&plan.cable);
                if gas_boxes.is_empty()||power_boxes.is_empty(){return false;}
                // Earlier plan checked each path against every other paid
                // housing; record both distinct endpoint IDs for the full
                // old/new detached route-to-route intersection check below.
                routes.push((b.id,from,*frame,gas_boxes));
                routes.push((b.id,speicher,*frame,power_boxes));
                continue;
            }
            let Some(link)=link_id(b.kind) else{continue;};
            let Some((other,_,_))=rows.iter().find(|(s,_,_)|s.id==link) else{return false;};
            let boxes=match b.kind{
                BuildKind::Solarzelle{..} if other.kind==BuildKind::Speicher=>{
                    let Some(path)=cable_path(self.world,self.home,b.ground,b.kind,other.ground,Some(b.id),Some(frost),false,false) else{return false;};cable_boxes(*frame,&path)
                },
                BuildKind::Pipeline{..} if matches!(other.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})=>{
                    let Some(path)=pipe_plan(self.world,self.home,b.ground,b.kind,other.ground,Some(b.id),Some(frost),false,false) else{return false;};path.into_iter().map(|p|conservative(p.bounds)).collect()
                },_=>return false,
            };
            if boxes.is_empty(){return false;}
            for (other,other_frame,bounds) in &rows{if other.id==b.id||other.id==link{continue;}
                if boxes.iter().any(|segment|segment.overlap(mapped_bounds(*other_frame,*bounds,*frame))){return false;}
            }
            routes.push((b.id,link,*frame,boxes));
        }
        // A shared physical manifold/connector is the ONLY permitted
        // route-to-route intersection. Outside its paid original envelope,
        // neither an existing pipe nor an existing cable may be crossed.
        for (i,(owner,link,frame,boxes)) in routes.iter().enumerate(){for (o,l,f,other_boxes) in routes.iter().skip(i+1){
            if frame.origin_body().distance(f.origin_body())>2.*MAX_LINK_M+3.{continue;}
            let shared=[*owner,*link].into_iter().filter(|id|id==o||id==l).filter_map(|id|
                rows.iter().find(|(b,_,_)|b.id==id).map(|(_,f,b)|mapped_bounds(*f,*b,*frame))).collect::<Vec<_>>();
            for a in boxes{for z in other_boxes{let z=mapped_bounds(*f,*z,*frame);
                if a.overlap(z)&&(owner==o||!shared.iter().any(|joint|joint.contains(a.intersection(z)))){return false;}
            }}
        }}true
    }
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{
        self.allow_robots&&native_robots::saved_robot(self.world,self.home,id,kind,ground)
    }
    fn confirmed_robot_consumer(&self,forest:&save::ForestWorldIdentity)->bool{self.allow_robots&&native_robots::RobotModels::ready(self.world)&&self.world.get_resource::<WorldView>().is_some_and(|v|global_save_adapter::global_save_profile(&v.terrain,&v.layout,forest.nominal_frost_thickness_m).is_ok_and(|p|p.identity()==forest))}
    fn confirmed_robot_support_profile(&self,forest:&save::ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{
        native_robots::RobotModels::matches_support_profile(self.world,expected)
            &&(expected.is_none()||self.confirmed_robot_consumer(forest))
    }

    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<RobotId,Robot>,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        robots.is_empty()||self.allow_robots&&native_robots::saved_topology(self.world,self.home,robots,buildings,frost)
    }
}
impl ExtendedSceneWitness for IndustryScene<'_>{
    fn confirmed_field(&self,id:GasFieldId,ground:DVec3)->bool{self.gas.is_some_and(|proof|proof.id==id&&proof.ground==ground)
        &&self.station_plan.is_none_or(|p|!p.blocks_unrelated(ground,global_gas_sites::GAS_SITE_RADIUS_M))}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_building(b,link)
        &&self.station_plan.is_none_or(|p|station_build_clear(self.world,p,self.home,b.ground,b.kind,link))}
    fn confirmed_scanner_catalogue(&self,forest:&save::ForestWorldIdentity)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_scanner_catalogue(forest)}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_building_links(&self,b:&Building,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        if matches!(b.kind,BuildKind::GasGenerator{..}){
            self.generator_expected.is_some()&&generator_saved_plan(self.world,self.home,b,links,rows,frost,self.station_plan).is_some()
        }else{links.legacy().is_some_and(|l|self.confirmed_saved_building(b,l,frost))}
    }
    fn confirmed_generator_profile(&self,forest:&save::ForestWorldIdentity,expected:Option<FrozenGasGeneratorTerms>)->bool{
        if self.generator_expected!=expected||&self.forest!=forest{return false;}
        match expected{None=>!self.world.contains_resource::<GeneratorOriginal>(),
            Some(terms)=>self.allow_robots&&self.generator_root.as_deref().is_some_and(|root|
                self.world.get_resource::<GeneratorOriginal>().is_some_and(|s|s.selected_root_matches(root)&&s.loaded_current(self.world,terms)))}
    }
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_topology(buildings,frost)}
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_robot(id,kind,ground)}
    fn confirmed_robot_consumer(&self,forest:&save::ForestWorldIdentity)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_robot_consumer(forest)}
    fn confirmed_robot_support_profile(&self,forest:&save::ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{
        // Bound to the actual current bridge/owner when building this
        // short-lived witness. Do not recalculate/hash world recipes every
        // industry tick merely to compare immutable selected robot terms.
        &self.forest==forest&&native_robots::RobotModels::matches_support_profile(self.world,expected)
            &&(expected.is_none()||self.allow_robots)
            &&self.combined_robot_tracks.as_ref().is_none_or(|selected|expected==Some(selected))
    }

    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<RobotId,Robot>,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_robot_topology(robots,buildings,frost)}
}
impl NativeIndustryScene for IndustryScene<'_>{
    fn local_actor_ground(&self,b:&GlobalSessionBridge)->Option<DVec3>{
        (b.extended_world_identity()==Some(self.identity)&&b.source_sequence()==Some(self.source)&&b.fault().is_none()).then_some(self.actor).flatten()
    }
    fn verified_build(&self,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool{self.candidate.is_some_and(|c|c.kind==kind&&c.ground==ground&&c.link==link)}
    fn verified_build_links(&self,ground:DVec3,kind:BuildKind,links:BuildLinks,rows:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        // Never debit a V19 Host for a row that cannot be staged in the
        // current exact bounded two-link native topology. Count the new row
        // before any mutation; historic Solo/V17 placement is unchanged.
        if self.generator_expected.is_some()&&self.combined_robot_tracks.is_some(){
            let mut ordinary=0usize;let mut generators=0usize;
            for k in rows.values().map(|b|b.kind).chain(std::iter::once(kind)){
                match k{
                    BuildKind::GasGenerator{..}=>generators+=1,
                    BuildKind::Pipeline{..}|BuildKind::Solarzelle{..}=>ordinary+=1,_=>{},
                }
            }
            if paid_topology::bounded_combined_topology_comparisons(rows.len().saturating_add(1),ordinary,generators).is_none(){return false;}
        }
        let BuildKind::GasGenerator{from,speicher}=kind else{return links.legacy().is_some_and(|l|self.verified_build(ground,kind,l));};
        let Some(expected)=self.generator_expected else{return false;};
        let Some(root)=self.generator_root.as_deref()else{return false;};
        let Some(actor)=self.actor else{return false;};
        if !self.scene_ready||!self.generator_candidate.is_some_and(|c|c.kind==kind&&same_ground(c.ground,ground)&&same_links(c.links,links))
            ||!actual_generator_links(rows,from,speicher,links){return false;}
        let Some(actual)=self.world.get_resource::<GeneratorOriginal>().and_then(|s|s.read(self.world,root)).filter(|r|r.terms()==expected)else{return false;};
        let Some(plan)=plan_generator_links_with_read(self.world,&actual,self.home,ground,from,speicher,rows,None,frost,true,true,self.station_plan)else{return false;};
        let p=plan.frame.body_to_local(actor).as_vec3();
        !projected_overlap(conservative(plan.bounds),p,0.30)
            &&plan.pipe.iter().all(|q|!projected_overlap(conservative(q.bounds),p,0.30))
            &&cable_boxes(plan.frame,&plan.cable).iter().all(|q|!projected_overlap(*q,p,0.30))
    }
    fn verified_robot_ground(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3)->bool{
        match id{None=>self.robots.as_ref().is_some_and(|r|r.spawn_available(kind,ground)),Some(id)=>self.confirmed_robot(id,kind,ground)}
    }
    fn verified_robot_ground_with_frost(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3,frost:&FrostSurface)->bool{
        match id{None=>self.robots.as_ref().is_some_and(|r|r.spawn_available_with_frost(kind,ground,frost)),Some(id)=>self.confirmed_robot(id,kind,ground)}
    }

    fn combined_host_robot_source(&self,b:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{
        b.role()==SessionRole::Host&&b.hd_combined_network_terms().is_some()&&!b.hd_network_quarantined()
            &&b.extended_world_identity()==Some(self.identity)&&b.network_world()==Some(self.identity)&&b.source_sequence()==Some(self.source)
            &&self.combined_robot_tracks.as_ref()==Some(expected)&&self.scene_ready
            &&self.robots.as_ref().is_some_and(|r|r.combined_host_source(b,expected))
    }
    fn combined_host_robot_work_source(&self,b:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{
        b.role()==SessionRole::Host&&b.hd_combined_network_terms().is_some()&&!b.hd_network_quarantined()
            &&!b.topology_mutation_pending()&&b.extended_world_identity()==Some(self.identity)
            &&b.network_world()==Some(self.identity)&&b.source_sequence()==Some(self.source)
            &&self.combined_robot_tracks.as_ref()==Some(expected)&&self.station_plan.is_some()
            &&self.robots.as_ref().is_some_and(|r|r.autonomous_work_source(b,expected))
    }
    fn topology_mutation_peer_clear(&self,b:&GlobalSessionBridge,target:TopologyMutationTarget)->bool{
        let Some(peer)=self.mutation_peer.filter(|p|p.matches(b,target))else{return false;};
        let _=peer; // exact current binding, owner frame and quiesce claim proven above
        match target{
            TopologyMutationTarget::Building(_)=>self.peer_clear_build==Some(target),
            TopologyMutationTarget::Robot(_)=>self.robot_target==Some(target)
                &&self.robots.as_ref().is_some_and(|r|r.peer_purchase_clear(b,target)),
            TopologyMutationTarget::RevealField(id)=>self.gas.is_some_and(|proof|proof.id.0==id&&proof.matches(b,proof.id,proof.ground)),
            TopologyMutationTarget::Station(_)=>false, // no current peer station mirror rebind
        }
    }
    fn local_robot_purchase(&self,b:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool{
        self.actor.is_some()&&self.combined_robot_tracks.as_ref().is_none_or(|expected|
            self.combined_host_robot_source(b,expected)&&(
                !b.host_industry_topology_locked()&&b.host_industry_topology_binding().is_none()
                ||b.topology_mutation_supported()&&(b.topology_mutation_quote_allowed()
                    ||self.robot_target.is_some_and(|target|b.topology_mutation_claimed(target)))))
            &&self.robots.as_ref().is_some_and(|r|r.purchase_access(b,kind,ground))
    }
    fn local_robot_control(&self,b:&GlobalSessionBridge,id:RobotId)->bool{self.robots.as_ref().is_some_and(|r|r.control(b,id))}
    fn verified_job_route(&self,b:&GlobalSessionBridge,id:RobotId,cells:&[FrostCell])->bool{b.surface().is_some_and(|f|self.robots.as_ref().is_some_and(|r|r.verify_route(b,id,f,cells)))}
    fn service_requests(&self,b:&GlobalSessionBridge,tick:u64,dt:f64)->Result<Vec<ServiceRequest>,String>{
        if b.extended_world_identity()!=Some(self.identity)||b.source_sequence()!=Some(self.source)
            ||b.extended_active_frame().is_none_or(|f|f.frame!=tick||f.simulated_dt_s.to_bits()!=dt.to_bits()){
            return Err("foreign supply frame".into());
        }
        let Some(sink)=self.storage_power.as_ref()else{return Ok(Vec::new());};
        let local=match b.role(){
            SessionRole::Solo=>true,
            SessionRole::Host=>b.hd_combined_network_terms().is_some()&&!b.hd_network_quarantined()
                &&!b.host_industry_topology_locked()&&b.host_industry_topology_binding().is_none()
                &&b.network_world()==Some(self.identity),
            SessionRole::Guest=>false,
        };
        if !local||b.role()!=sink.role||b.extended_active_frame()!=Some(sink.frame){return Err("foreign parked Fleet storage demand".into());}
        Ok(sink.demand.as_ref().map(|d|vec![d.request()]).unwrap_or_default())
    }
    // The historic untyped tuple path cannot add kWh to the native Fleet.
    fn apply_service(&mut self,_:u64,_:ConsumerId,_:ServiceNeed)->Result<(),String>{Err("typed actual storage grant required".into())}
    fn apply_grant(&mut self,grant:ConsumedServiceGrant)->Result<InstalledServiceGrant,String>{
        let sink=self.storage_power.as_mut().ok_or("no actual selected parked Fleet storage consumer")?;
        let demand=sink.demand.take().ok_or("duplicate parked Fleet storage grant")?;
        if !demand.matches(self.identity,sink.frame)||grant.tick()!=sink.frame.frame||grant.consumer()!=demand.request().consumer{return Err("foreign storage grant target/frame".into());}
        // Applies only the opaque source-backed receipt, rechecks actual
        // current battery/capacity, and returns its real installed increment.
        sink.fleet.install_storage_power(demand,grant)
    }
    fn work_permits(&self,b:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{
        // The separate E288 authority scene proves actual immutable paid
        // terrain/Frost/original obstacle geometry and current body/lease
        // even offscreen. Local purchase/assignment still use their original
        // stronger near-field witness; neither grants work when absent.
        match &self.robots{Some(r) if self.robot_sink.is_some()&&self.combined_robot_tracks.as_ref().is_none_or(|expected|
            self.combined_host_robot_source(b,expected)||self.combined_host_robot_work_source(b,expected))=>r.permits(b,tick,dt,robots),_=>Ok(Vec::new())}
    }
    fn traverse_robot(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64)->Option<DVec3>{self.robots.as_ref()?.traverse(id,kind,from,towards,seconds)}
    fn traverse_robot_with_frost(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64,frost:&FrostSurface)->Option<DVec3>{
        self.robots.as_ref()?.traverse_with_frost(id,kind,from,towards,seconds,frost)
    }

    fn robot_heat_contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{self.robots.as_ref()?.contact(id,kind,from,reached,frost)}
    fn observe_ground(&mut self,read:&global_session_bridge::ExternalGroundRead<'_>)->Result<(),String>{
        self.robots.as_ref().ok_or("actual robot witness missing")?.observe(read)?;
        let sink=self.robot_sink.as_mut().ok_or("actual robot snow publication missing")?;
        if !sink.history_ready{return Err("robot: no confirmed actual snow history".into());}
        native_fleet::notice_delta_visible(sink.pending,read.delta,sink.stream)?;
        if let Some(wet)=sink.wet.as_deref_mut(){notice_confirmed_wetness(wet,read.delta,read.before);}
        sink.scanner_external.record(read);
        Ok(())
    }
}

/// Canonical source-to-render transform only; never used to mint a purchase.
/// Actual original root and current propagated instance. Cheap readiness
/// polls roots only; release/live checkpoint additionally walks every actual
/// materialized primitive in a bounded hierarchy. A hidden remote robot
/// remains a real original import, not an invented visible local entity.
pub(super) fn current_original_instance(world:&World,root:Entity,asset:&Handle<WorldAsset>,expected:Affine3A,visible:bool,deep:bool)->bool{
    if !world.get::<WorldAssetRoot>(root).is_some_and(|a|&a.0==asset)
        ||!world.get_resource::<AssetServer>().is_some_and(|s|s.is_loaded_with_dependencies(asset.id()))
        ||!world.get_resource::<Assets<WorldAsset>>().is_some_and(|a|a.get(asset).is_some())
        ||!world.get::<WorldInstance>(root).is_some_and(|i|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**i)))
        ||world.get::<Visibility>(root)!=Some(&if visible{Visibility::Inherited}else{Visibility::Hidden})
        ||world.get::<InheritedVisibility>(root).is_none_or(|v|v.get()!=visible)
        ||!world.get::<GlobalTransform>(root).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected)){return false;}
    if !deep{return true;}
    let (Some(meshes),Some(materials))=(world.get_resource::<Assets<Mesh>>(),world.get_resource::<Assets<StandardMaterial>>())else{return false;};
    let Some(children)=world.get::<Children>(root)else{return false;};
    let mut stack:Vec<(Entity,Affine3A,bool)>=children.iter().map(|e|(e,expected,visible)).collect();
    let mut count=0usize;let mut primitives=0usize;let mut shown=0usize;
    while let Some((e,parent,parent_visible))=stack.pop(){
        count+=1;if count>8192||stack.len()>8192{return false;}
        let pose=world.get::<Transform>(e).map_or(parent,|t|parent*t.compute_affine());
        if !pose.is_finite(){return false;}
        let child_visible=parent_visible&&world.get::<Visibility>(e)!=Some(&Visibility::Hidden);
        if let Some(mesh)=world.get::<Mesh3d>(e){
            primitives+=1;if child_visible{shown+=1;}
            if meshes.get(&mesh.0).is_none()||!world.get::<MeshMaterial3d<StandardMaterial>>(e).is_some_and(|m|materials.get(&m.0).is_some())
                ||world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker)
                ||world.get::<InheritedVisibility>(e).is_none_or(|v|v.get()!=child_visible)
                ||!world.get::<GlobalTransform>(e).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),pose)){return false;}
        }
        if let Some(children)=world.get::<Children>(e){stack.extend(children.iter().map(|e|(e,pose,child_visible)));}
    }primitives>0&&(!visible||shown>0)
}
#[derive(Clone)]
pub(super) struct SupplyFlowSurface{pub entity:Entity,pub mesh:AssetId<Mesh>,pub original:Handle<StandardMaterial>,pub cable:bool}
#[derive(Clone)]
struct ConnectorSurface{surface:SupplyFlowSurface,local:Affine3A}
// Current actual original connector ancestry relative to its own paid root.
// This is an optional presentation read; never a new service/heat witness.
fn connector_pose(world:&World,root:Entity,mut e:Entity,name:&str)->Option<Affine3A>{
    let mut matched=false;let mut local=Affine3A::IDENTITY;
    for _ in 0..32{
        if e==root{return (matched&&local.is_finite()).then_some(local);}
        if world.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        matched|=world.get::<Name>(e).is_some_and(|n|n.as_str()==name);
        if let Some(t)=world.get::<Transform>(e){local=t.compute_affine()*local;}
        e=world.get::<ChildOf>(e)?.parent();
    }None
}
struct GeneratorPresentationContext<'a>{root:&'a Path,expected:FrozenGasGeneratorTerms,frost:&'a FrostSurface,station:&'a NormalHomebasePlan}
struct GeneratorSourceWitness{scene:Handle<WorldAsset>,min:Vec3,max:Vec3,generation:Arc<()>}
impl GeneratorSourceWitness{
    fn matches(&self,read:&generator_geometry::GeneratorRead<'_>)->bool{
        let bounds=read.bounds();
        self.scene==read.scene()&&self.min==bounds.min&&self.max==bounds.max&&Arc::ptr_eq(&self.generation,read.generation())
    }
}
fn generator_source_witness(world:&World,root:&Path,expected:Option<FrozenGasGeneratorTerms>)->Option<Option<GeneratorSourceWitness>>{
    match expected{
        None=>(!world.contains_resource::<GeneratorOriginal>()).then_some(None),
        Some(terms)=>{
            let actual=world.get_resource::<GeneratorOriginal>()?.read(world,root)?;
            if actual.terms()!=terms{return None;}let bounds=actual.bounds();
            Some(Some(GeneratorSourceWitness{scene:actual.scene(),min:bounds.min,max:bounds.max,generation:actual.generation().clone()}))
        },
    }
}

/// Immutable spatial plans only. Never cache a current scene permission,
/// a frame stamp, visibility, a mutable Frost value or a live actor.
enum PreparedRoute{
    Cable(Vec<Bounds>),
    Pipe(Vec<PipePiece>),
    Generator{plan:GeneratorSitePlan,rects:Vec<FrostRect>,cable_boxes:Vec<Bounds>},
}
struct PreparedRoutes{
    rows:BTreeMap<BuildingId,PreparedRoute>,sources:RouteSourceWatch,
}
struct RouteEventCursor{
    worlds:MessageCursor<AssetEvent<WorldAsset>>,meshes:MessageCursor<AssetEvent<Mesh>>,
    materials:MessageCursor<AssetEvent<StandardMaterial>>,invalid:bool,
}
struct RouteSourceWatch{
    worlds:BTreeSet<AssetId<WorldAsset>>,meshes:BTreeSet<AssetId<Mesh>>,
    materials:BTreeSet<AssetId<StandardMaterial>>,cursor:Mutex<RouteEventCursor>,
}
fn read_source_events<A:Asset>(events:&Messages<AssetEvent<A>>,ids:&BTreeSet<AssetId<A>>,
    cursor:&mut MessageCursor<AssetEvent<A>>,path_known:impl Fn(AssetId<A>)->bool)->bool{
    if cursor.missed_messages(events)>0||cursor.len(events)>65_536{return true;}
    // Consume every event, including unrelated transient terrain/FX assets.
    // A changed source invalidates reuse even if the handle is unchanged.
    let mut changed=false;
    for event in cursor.read(events){
        if let AssetEvent::Modified{id}|AssetEvent::Removed{id}=*event{
            changed|=ids.contains(&id)||path_known(id);
        }
    }
    changed
}
fn source_events_changed<A:Asset>(world:&World,server:&AssetServer,ids:&BTreeSet<AssetId<A>>,cursor:&mut MessageCursor<AssetEvent<A>>)->bool{
    world.get_resource::<Messages<AssetEvent<A>>>().is_none_or(|events|
        read_source_events(events,ids,cursor,|id|server.get_path(id).is_some_and(|p|p.path().starts_with("models/supply"))))
}
impl RouteSourceWatch{
    fn capture(world:&World,gas:&Handle<WorldAsset>,generator:Option<&GeneratorSourceWitness>)->Option<Self>{
        let bank=world.get_resource::<IndustryModels>()?;
        let mut worlds:BTreeSet<_>=bank.models.values().map(|m|m.scene.id()).collect();
        worlds.insert(gas.id());if let Some(source)=generator{worlds.insert(source.scene.id());}
        let mut meshes=BTreeSet::new();let mut materials=BTreeSet::new();
        let assets=world.get_resource::<Assets<WorldAsset>>()?;
        for &id in &worlds{
            let scene=&assets.get(id)?.world;
            let mut query=scene.try_query::<(&Mesh3d,&MeshMaterial3d<StandardMaterial>)>()?;
            for (mesh,material) in query.iter(scene){
                meshes.insert(mesh.0.id());materials.insert(material.0.id());
                if meshes.len()>65_536||materials.len()>65_536{return None;}
            }
        }
        let cursor=RouteEventCursor{
            worlds:world.get_resource::<Messages<AssetEvent<WorldAsset>>>()?.get_cursor_current(),
            meshes:world.get_resource::<Messages<AssetEvent<Mesh>>>()?.get_cursor_current(),
            materials:world.get_resource::<Messages<AssetEvent<StandardMaterial>>>()?.get_cursor_current(),invalid:false,
        };
        Some(Self{worlds,meshes,materials,cursor:Mutex::new(cursor)})
    }
    fn current(&self,world:&World)->bool{
        let Some(server)=world.get_resource::<AssetServer>()else{return false;};
        let Ok(mut cursor)=self.cursor.lock()else{return false;};
        if cursor.invalid{return false;}
        let changed=source_events_changed(world,server,&self.worlds,&mut cursor.worlds)
            |source_events_changed(world,server,&self.meshes,&mut cursor.meshes)
            |source_events_changed(world,server,&self.materials,&mut cursor.materials);
        cursor.invalid=changed;
        !changed
    }
}
impl PreparedRoutes{
    fn prepare(world:&World,root:&Path,home:DVec3,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface,
        station:&NormalHomebasePlan,expected:Option<FrozenGasGeneratorTerms>,gas:&Handle<WorldAsset>,
        generator:Option<&GeneratorSourceWitness>)->Option<Self>{
        let actual=match expected{
            None=>None,
            Some(terms)=>{
                let read=world.get_resource::<GeneratorOriginal>()?.read(world,root)?;
                if read.terms()!=terms||!generator?.matches(&read){return None;}Some(read)
            },
        };
        let mut rows=BTreeMap::new();
        for (&id,b) in buildings{
            let frame=model_frame(b.ground)?;
            let route=match b.kind{
                BuildKind::Solarzelle{speicher}=>{
                    let link=buildings.get(&speicher).filter(|q|q.kind==BuildKind::Speicher)?;
                    PreparedRoute::Cable(cable_boxes(frame,&cable_path(world,home,b.ground,b.kind,link.ground,Some(id),None,false,false)?))
                },
                BuildKind::Pipeline{from}=>{
                    let link=buildings.get(&from).filter(|q|matches!(q.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))?;
                    PreparedRoute::Pipe(pipe_geometry(world,frame,b.ground,link.ground)?)
                },
                BuildKind::GasGenerator{from,speicher}=>{
                    let plan=plan_generator_links_with_read(world,actual.as_ref()?,home,b.ground,from,speicher,buildings,Some(id),frost,false,false,Some(station))?;
                    let rects=generator_route_rects(world,frost,&plan)?;
                    let cable_boxes=cable_boxes(plan.frame,&plan.cable);
                    PreparedRoute::Generator{plan,rects,cable_boxes}
                },
                _=>continue,
            };
            rows.insert(id,route);
        }
        let sources=RouteSourceWatch::capture(world,gas,generator)?;
        Some(Self{rows,sources})
    }
}
enum ResidentGeometry{
    Legacy(Shape),
    Generator{bounds:Bounds,scene:Handle<WorldAsset>,gas_from:BuildingId,storage:BuildingId,pipe:Vec<PipePiece>},
}
impl ResidentGeometry{
    fn bounds(&self)->Bounds{match self{Self::Legacy(s)=>s.bounds,Self::Generator{bounds,..}=>*bounds}}
    fn legacy(&self)->Option<Shape>{match self{Self::Legacy(s)=>Some(*s),Self::Generator{..}=>None}}
    fn physical_pipe_len(&self,kind:BuildKind,total:usize)->usize{match self{
        Self::Legacy(_)=>if matches!(kind,BuildKind::Pipeline{..}){total}else{0},
        Self::Generator{pipe,..}=>if pipe.len()<total{pipe.len()}else{total}, // fail closed on invalid split
    }}
    fn route_target(&self,kind:BuildKind,index:usize)->Option<BuildingId>{match self{
        Self::Legacy(_)=>link_id(kind),Self::Generator{gas_from,storage,pipe,..}=>Some(if index<pipe.len(){*gas_from}else{*storage}),
    }}
}
struct Resident{root:Entity,b:Building,frame:LocalFrame,geometry:ResidentGeometry,cable:Option<(Entity,Handle<Mesh>)>,
    route_parts:Vec<Entity>,route_bounds:Vec<Bounds>,prepared:bool,last_view:LocalFrame,connectors:Vec<ConnectorSurface>}
#[derive(Resource,Default)]
pub(super) struct IndustryPresentation{rows:BTreeMap<BuildingId,Resident>,material:Option<Handle<StandardMaterial>>,
    // Same physical cable mesh and original idle material, one shared
    // optional visual-only material derived from that exact idle handle.
    flow_cable:Option<Handle<StandardMaterial>>,
    // V15 only, measured original unconnected gas source envelopes.
    // These are view/obstacle rows, never a second paid industry owner.
    network_fields:BTreeMap<GasFieldId,(LocalFrame,Bounds)>}
impl IndustryPresentation{
    pub(super) fn clear(&mut self,world:&mut World){
        self.network_fields.clear();
        for (_,r) in std::mem::take(&mut self.rows){if let Ok(e)=world.get_entity_mut(r.root){e.despawn();}if let Some((e,m))=r.cable{if let Ok(e)=world.get_entity_mut(e){e.despawn();}world.resource_mut::<Assets<Mesh>>().remove(m.id());}}
    }
    /// Actual current canonical supply rows and their original mesh roots,
    /// cable or pipe geometry. Mutable storage amounts are not copied as
    /// pose identity; stable BuildingId/kind/ground/link are exact.
    pub(super) fn combined_rows_current(&self,world:&World,home:DVec3,pilot:LocalFrame,buildings:&BTreeMap<BuildingId,Building>,deep:bool)->bool{
        self.rows_current_inner(world,home,pilot,buildings,deep,None,None)
    }
    /// Exact actual selected canonical combined station witness. The typed
    /// checkpoint/activation read conveys the immutable generator terms,
    /// not an inferred capability from the mere presence of render art.
    pub(super) fn combined_rows_current_with_generator(&self,world:&World,home:DVec3,pilot:LocalFrame,
        read:&CombinedStationIndustryRead<'_>,station:&NormalHomebasePlan,deep:bool)->bool{
        let Some(expected)=read.generator_terms else{return self.combined_rows_current(world,home,pilot,read.buildings,deep);};
        let Some(actual)=world.get_resource::<GeneratorOriginal>().and_then(|s|s.read_current(world)).filter(|r|r.terms()==expected)else{return false;};
        self.rows_current_inner(world,home,pilot,read.buildings,deep,Some((&actual,read.frost,station)),None)
    }
    /// The actual combined scene has already matched its typed owner / peer
    /// and exact topology frontier. Keep the same single renderer, checking
    /// the original source witness even when no generator has been bought.
    fn combined_network_rows_current(&self,world:&World,root:&Path,home:DVec3,pilot:LocalFrame,
        buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface,station:&NormalHomebasePlan,
        expected:Option<FrozenGasGeneratorTerms>,original:Option<&GeneratorSourceWitness>,prepared:Option<&PreparedRoutes>)->bool{
        // If a source event has been missed, or a relevant asset changed,
        // abandon the cached spatial plans and repeat the complete old
        // physical read. Root/child/visibility/asset checks remain deep in
        // BOTH branches. Full callers explicitly pass None.
        let prepared=prepared.filter(|p|p.sources.current(world));
        match expected{
            None=>original.is_none()&&!world.contains_resource::<GeneratorOriginal>()
                &&self.rows_current_inner(world,home,pilot,buildings,true,None,prepared),
            Some(terms)=>{
                let Some(read)=world.get_resource::<GeneratorOriginal>().and_then(|s|
                    if prepared.is_some(){s.read_loaded(world,root,terms)}else{s.read(world,root)})
                    .filter(|r|r.terms()==terms)else{return false;};
                if !original.is_some_and(|o|o.matches(&read)){return false;}
                self.rows_current_inner(world,home,pilot,buildings,true,Some((&read,frost,station)),prepared)
            },
        }
    }
    fn rows_current_inner(&self,world:&World,home:DVec3,pilot:LocalFrame,buildings:&BTreeMap<BuildingId,Building>,deep:bool,
        generator:Option<(&generator_geometry::GeneratorRead<'_>,&FrostSurface,&NormalHomebasePlan)>,prepared:Option<&PreparedRoutes>)->bool{
        if !IndustryModels::ready(world)||self.rows.len()!=buildings.len(){return false;}
        let Some(bank)=world.get_resource::<IndustryModels>()else{return false;};
        for (&id,b) in buildings{
            let Some(r)=self.rows.get(&id)else{return false;};
            if let BuildKind::GasGenerator{from,speicher}=b.kind{
                let Some((actual,frost,station))=generator.as_ref().copied()else{return false;};
                let ResidentGeometry::Generator{bounds,scene,gas_from,storage,pipe}=&r.geometry else{return false;};
                let actual_bounds=actual.bounds();
                if from!=*gas_from||speicher!=*storage||*scene!=actual.scene()
                    ||bounds.min!=actual_bounds.min||bounds.max!=actual_bounds.max||pipe.len()!=r.route_parts.len()
                    ||pipe.is_empty()||r.route_bounds.len()<=pipe.len(){return false;}
                let Some(frame)=model_frame(b.ground)else{return false;};
                let expected=global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot).compute_affine();
                if id!=b.id||r.b.id!=id||r.b.ground!=b.ground||r.b.kind!=b.kind||r.frame!=frame||r.last_view!=pilot||!r.prepared
                    ||world.get::<IndustryResident>(r.root).is_none_or(|q|q.0!=id)||!current_original_instance(world,r.root,scene,expected,true,false)
                    ||deep&&!actual.matches_instance(world,r.root,&r.route_parts,Some(expected)){return false;}
                for (i,p) in pipe.iter().enumerate(){
                    let e=r.route_parts[i];let b=conservative(p.bounds);let Some(source)=bank.part(world,p.model)else{return false;};
                    if b.min!=r.route_bounds[i].min||b.max!=r.route_bounds[i].max||world.get::<ChildOf>(e).is_none_or(|q|q.parent()!=r.root)
                        ||world.get::<Transform>(e)!=Some(&p.local)||!current_original_instance(world,e,&source.scene,expected*p.local.compute_affine(),true,deep){return false;}
                }
                let Some((entity,mesh))=&r.cable else{return false;};
                if world.get::<Mesh3d>(*entity).is_none_or(|m|&m.0!=mesh)||world.get_resource::<Assets<Mesh>>().is_none_or(|a|a.get(mesh).is_none())
                    ||!self.cable_material_current(world,*entity)||world.get::<Visibility>(*entity)!=Some(&Visibility::Inherited)
                    ||world.get::<InheritedVisibility>(*entity)!=Some(&InheritedVisibility::VISIBLE)
                    ||!world.get::<GlobalTransform>(*entity).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected)){return false;}
                if deep{
                    let fresh_plan;let fresh_boxes;
                    let (plan,boxes)=match prepared.map(|p|p.rows.get(&id)){
                        Some(Some(PreparedRoute::Generator{plan,rects,cable_boxes}))=>{
                            // The identical live Frost predicate is still
                            // evaluated; restore/regression cannot reuse a
                            // previously clear cell as a current permission.
                            if generator_feed_root(world,buildings,from,frost).is_none()||rects.iter().any(|r|!r.clear(frost)){return false;}
                            (plan,cable_boxes)
                        },
                        Some(_)=>return false,
                        None=>{
                            let Some(plan)=plan_generator_links_with_read(world,actual,home,b.ground,from,speicher,buildings,Some(id),frost,false,false,Some(station))else{return false;};
                            fresh_plan=plan;fresh_boxes=cable_boxes(frame,&fresh_plan.cable);
                            (&fresh_plan,&fresh_boxes)
                        },
                    };
                    if plan.scene!=*scene||plan.gas_from!=from||plan.storage!=speicher||plan.frame!=frame||plan.pipe.len()!=pipe.len()
                        ||plan.pipe.iter().zip(pipe).any(|(a,b)|a.model!=b.model||a.local!=b.local||a.bounds.min!=b.bounds.min||a.bounds.max!=b.bounds.max)
                        ||boxes.len()!=r.route_bounds.len()-pipe.len()||boxes.iter().zip(&r.route_bounds[pipe.len()..]).any(|(a,b)|a.min!=b.min||a.max!=b.max){return false;}
                }
                continue;
            }
            let Some(model)=bank.entry(world,b.kind)else{return false;};
            let Some(shape)=model.shape else{return false;};
            let Some(original)=r.geometry.legacy()else{return false;};
            if original.bounds.min!=shape.bounds.min||original.bounds.max!=shape.bounds.max||original.connector_center!=shape.connector_center
                ||original.connector_edge!=shape.connector_edge||original.connector_bounds.min!=shape.connector_bounds.min
                ||original.connector_bounds.max!=shape.connector_bounds.max||original.under_pedestal!=shape.under_pedestal{return false;}
            let Some(frame)=model_frame(b.ground)else{return false;};let expected=global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot).compute_affine();
            if id!=b.id||r.b.id!=id||r.b.ground!=b.ground||r.b.kind!=b.kind||r.frame!=frame||r.last_view!=pilot||!r.prepared
                ||world.get::<IndustryResident>(r.root).is_none_or(|q|q.0!=id)||!current_original_instance(world,r.root,&model.scene,expected,true,deep){return false;}
            match b.kind{
                BuildKind::GasGenerator{..}=>return false, // selected two-link branch handled above
                BuildKind::Solarzelle{speicher}=>{
                    let Some(link)=buildings.get(&speicher).filter(|q|q.kind==BuildKind::Speicher)else{return false;};
                    let Some((entity,mesh))=&r.cable else{return false;};
                    if !r.route_parts.is_empty()||r.route_bounds.is_empty()||world.get::<Mesh3d>(*entity).is_none_or(|m|&m.0!=mesh)
                        ||!world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(mesh).is_some())
                        ||!self.cable_material_current(world,*entity)
                        ||world.get::<Visibility>(*entity)!=Some(&Visibility::Inherited)||world.get::<InheritedVisibility>(*entity)!=Some(&InheritedVisibility::VISIBLE)
                        ||!world.get::<GlobalTransform>(*entity).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected)){return false;}
                    if deep{
                        let fresh;
                        let boxes=match prepared.map(|p|p.rows.get(&id)){
                            Some(Some(PreparedRoute::Cable(v)))=>v,
                            Some(_)=>return false,
                            None=>{
                                let Some(path)=cable_path(world,home,b.ground,b.kind,link.ground,Some(id),None,false,false)else{return false;};
                                fresh=cable_boxes(frame,&path);&fresh
                            },
                        };
                        if boxes.len()!=r.route_bounds.len()||boxes.iter().zip(&r.route_bounds).any(|(a,b)|a.min!=b.min||a.max!=b.max){return false;}
                    }
                },
                BuildKind::Pipeline{from}=>{
                    let Some(link)=buildings.get(&from).filter(|q|matches!(q.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))else{return false;};
                    if r.cable.is_some()||r.route_parts.is_empty()||r.route_parts.len()!=r.route_bounds.len(){return false;}
                    if deep{
                        let fresh;
                        let parts=match prepared.map(|p|p.rows.get(&id)){
                            Some(Some(PreparedRoute::Pipe(v)))=>v,
                            Some(_)=>return false,
                            None=>{
                                let Some(parts)=pipe_geometry(world,frame,b.ground,link.ground)else{return false;};
                                fresh=parts;&fresh
                            },
                        };
                        if parts.len()!=r.route_parts.len(){return false;}
                        for (i,p) in parts.iter().enumerate(){
                            let e=r.route_parts[i];let b=conservative(p.bounds);let Some(source)=bank.part(world,p.model)else{return false;};
                            if b.min!=r.route_bounds[i].min||b.max!=r.route_bounds[i].max||world.get::<ChildOf>(e).is_none_or(|q|q.parent()!=r.root)
                                ||world.get::<Transform>(e)!=Some(&p.local)||!current_original_instance(world,e,&source.scene,expected*p.local.compute_affine(),true,true){return false;}
                        }
                    }else if r.route_parts.iter().any(|&e|world.get::<ChildOf>(e).is_none_or(|q|q.parent()!=r.root)
                        ||!world.get::<WorldInstance>(e).is_some_and(|i|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**i)))
                        ||world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE)
                        ||world.get::<GlobalTransform>(e).is_none_or(|g|!g.affine().is_finite())){return false;}
                },
                _=>{if r.cable.is_some()||!r.route_parts.is_empty()||!r.route_bounds.is_empty(){return false;}}
            }
        }true
    }
    /// Actual current paid bounding envelopes in the selected original Base
    /// chart, including every thin connector/cable/pipe box. Do not treat a
    /// large circular approximation of a whole wing as an occupied volume.
    /// Call only after exact current canonical row/presentation agreement.
    pub(super) fn station_safety_clear(&self,plan:&NormalHomebasePlan,safety:&[StationBounds])->bool{
        let base=plan.base().frame;
        self.rows.values().all(|r|std::iter::once(conservative(r.geometry.bounds())).chain(r.route_bounds.iter().copied()).all(|b|{
            if !station_bounds_clear(plan,r.frame,b){return false;}
            let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
            for corner in b.corners(){let p=base.to_local(r.frame.local_to_body(corner.as_dvec3()));min=min.min(p);max=max.max(p);}
            if !min.is_finite()||!max.is_finite(){return false;}
            safety.iter().all(|s|!(min-DVec3::splat(0.10)).cmple(s.max).all()||!(max+DVec3::splat(0.10)).cmpge(s.min).all())
        }))
    }
    fn bind_network_fields(&mut self,world:&World,fields:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>)->Result<(),String>{
        let rows=world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_shape_rows(world,fields,buildings))
            .ok_or("actual original network gas bounds unavailable")?;
        self.network_fields=rows.into_iter().map(|(id,(frame,min,max))|(id,(frame,Bounds{min,max}))).collect();
        Ok(())
    }
    fn network_fields_current(&self,world:&World,fields:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>)->bool{
        world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_shape_rows(world,fields,buildings)).is_some_and(|rows|
            rows.len()==self.network_fields.len()&&rows.iter().all(|(id,(frame,min,max))|
                self.network_fields.get(id).is_some_and(|(f,b)|f==frame&&b.min==*min&&b.max==*max)))
    }
    fn clear_network_fields(&mut self){self.network_fields.clear();}
    /// Exact current paid original, propagated in this observer chart. The
    /// authored connector is an audible position, never a service permit.
    pub(super) fn audio_source_ready(&self,world:&World,building:&Building,pilot:LocalFrame)->Option<DVec3>{
        let r=self.rows.get(&building.id)?;
        if !r.prepared||r.b.id!=building.id||r.b.kind!=building.kind||r.b.ground!=building.ground||r.last_view!=pilot{return None;}
        let source=world.get_resource::<IndustryModels>()?.entry(world,building.kind)?;
        let expected=global_decor_render::DecorBodyPose::from_frame(r.frame).transform(pilot).compute_affine();
        if !current_original_instance(world,r.root,&source.scene,expected,true,false){return None;}
        let point=r.frame.local_to_body(r.geometry.legacy()?.connector_center.as_dvec3());
        point.is_finite().then_some(point)
    }
    fn cable_material_current(&self,world:&World,entity:Entity)->bool{
        let Some(idle)=self.material.as_ref()else{return false;};
        let Some(actual)=world.get::<MeshMaterial3d<StandardMaterial>>(entity)else{return false;};
        let Some(assets)=world.get_resource::<Assets<StandardMaterial>>()else{return false;};
        assets.get(idle).is_some()&&assets.get(&actual.0).is_some()
            &&(&actual.0==idle||self.flow_cable.as_ref()==Some(&actual.0))
    }
    /// Existing original mesh surfaces only. Read actual current propagated
    /// original source/neutral connector pose. Both endpoints and the exact
    /// actual already-published cable mesh must be present for solar flow.
    pub(super) fn flow_surfaces(&self,world:&World,building:&Building,linked:Option<&Building>,pilot:LocalFrame)->Option<Vec<SupplyFlowSurface>>{
        self.audio_source_ready(world,building,pilot)?;
        let row=self.rows.get(&building.id)?;let model=Model::from_kind(building.kind)?;
        let mut out=Vec::new();let expected=global_decor_render::DecorBodyPose::from_frame(row.frame).transform(pilot).compute_affine();
        for c in &row.connectors{
            let e=c.surface.entity;
            if world.get::<Mesh3d>(e).is_none_or(|m|m.0.id()!=c.surface.mesh)
                ||connector_pose(world,row.root,e,model.connector())!=Some(c.local)
                ||world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker)
                ||world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE)
                ||!world.get::<GlobalTransform>(e).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected*c.local))
                ||world.get_resource::<Assets<Mesh>>().is_none_or(|m|m.get(c.surface.mesh).is_none())
                ||world.get_resource::<Assets<StandardMaterial>>().is_none_or(|m|m.get(&c.surface.original).is_none()){continue;}
            out.push(c.surface.clone());
        }
        if let BuildKind::Solarzelle{speicher}=building.kind{
            let target=linked.filter(|b|b.id==speicher&&b.kind==BuildKind::Speicher)?;
            self.audio_source_ready(world,target,pilot)?;
            let (entity,mesh)=row.cable.as_ref()?;
            if row.route_bounds.is_empty()||world.get::<Mesh3d>(*entity).is_none_or(|m|&m.0!=mesh)
                ||world.get_resource::<Assets<Mesh>>().is_none_or(|m|m.get(mesh).is_none())||!self.cable_material_current(world,*entity)
                ||world.get::<Visibility>(*entity)!=Some(&Visibility::Inherited)||world.get::<InheritedVisibility>(*entity)!=Some(&InheritedVisibility::VISIBLE)
                ||!world.get::<GlobalTransform>(*entity).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected)){return None;}
            out.push(SupplyFlowSurface{entity:*entity,mesh:mesh.id(),original:self.material.clone()?,cable:true});
        }
        Some(out)
    }
    /// One shared variant of the exact existing opaque cable material. The
    /// phase is presentation-only from the confirmed owner clock. No extra
    /// cable geometry, light, collision, service or simulated flow.
    pub(super) fn flow_cable_material(&mut self,world:&mut World,glow:LinearRgba)->Option<Handle<StandardMaterial>>{
        let idle=self.material.as_ref()?;
        let mut assets=world.get_resource_mut::<Assets<StandardMaterial>>()?;
        let mut original=assets.get(idle)?.clone();original.emissive=glow;
        if let Some(active)=self.flow_cable.as_ref(){
            if assets.get(active).is_some_and(|m|m.emissive==glow){return Some(active.clone());}
            if let Some(mut m)=assets.get_mut(active){*m=original;return Some(active.clone());}
        }
        let handle=assets.add(original);self.flow_cable=Some(handle.clone());Some(handle)
    }
    /// Movement's actual obstruction check must call this same paid-root
    /// envelope, including hidden/pending renderer rows; not a visual-only tag.
    pub(super) fn has_rows(&self)->bool{!self.rows.is_empty()||!self.network_fields.is_empty()}
    pub(super) fn blocks_ground(&self,foot:DVec3,clearance:f64)->bool{self.blocks_body(foot,clearance,clearance)}
    pub(super) fn blocks_body(&self,point:DVec3,horizontal_radius:f64,vertical_half:f64)->bool{
        if !point.is_finite()||!horizontal_radius.is_finite()||!vertical_half.is_finite()||horizontal_radius<0.||vertical_half<0.{return true;}
        self.network_fields.values().any(|(frame,bounds)|body_overlap(conservative(*bounds),frame.body_to_local(point).as_vec3(),horizontal_radius,vertical_half))
            ||self.rows.values().any(|r|{
            let p=r.frame.body_to_local(point).as_vec3();
            // Actual paid pipeline parts also occupy the terrain while their
            // renderer loads. Cables are small, walkable connectors.
            body_overlap(conservative(r.geometry.bounds()),p,horizontal_radius,vertical_half)
                ||p.length()<=MAX_LINK_M as f32+horizontal_radius as f32+vertical_half as f32+3.
                    &&r.route_bounds.iter().take(r.geometry.physical_pipe_len(r.b.kind,r.route_bounds.len()))
                        .any(|b|body_overlap(*b,p,horizontal_radius,vertical_half))
        })
    }
    fn obstructs(&self,frame:LocalFrame,bounds:Bounds,skip:Option<BuildingId>,connected:Option<BuildingId>)->bool{
        let joint=connected.and_then(|id|self.rows.get(&id)).map(|r|mapped_bounds(r.frame,conservative(r.geometry.bounds()),frame));
        self.rows.values().any(|r|{
            if Some(r.b.id)==skip{return false;}
            if Some(r.b.id)!=connected&&bounds.overlap(mapped_bounds(r.frame,conservative(r.geometry.bounds()),frame)){return true;}
            if r.frame.origin_body().distance(frame.origin_body())>MAX_LINK_M+footprint_radius(bounds)+4.{return false;}
            r.route_bounds.iter().enumerate().any(|(i,b)|{let b=mapped_bounds(r.frame,*b,frame);
                let shared=connected.is_some_and(|id|r.b.id==id||r.geometry.route_target(r.b.kind,i)==Some(id));
                bounds.overlap(b)&&!(shared&&joint.is_some_and(|joint|joint.contains(bounds.intersection(b))))})
        })
    }
    /// Exact canonical paid rows, no persisted second topology. One original
    /// scene root and one optional route mesh per accepted BuildingId.
    pub(super) fn sync(&mut self,world:&mut World,home:DVec3,pilot:LocalFrame,buildings:&BTreeMap<BuildingId,Building>)->Result<(),String>{
        if buildings.values().any(|b|matches!(b.kind,BuildKind::GasGenerator{..})){
            return Err("selected actual generator two-link publication not registered".into());
        }
        self.sync_inner(world,home,pilot,buildings,None)
    }
    /// Called by the current exact combined Host/Guest scene subject only,
    /// after independently validated canonical paid rows, actual frost,
    /// selected original profile and station reservation. Not a purchase.
    fn sync_combined_network(&mut self,world:&mut World,root:&Path,home:DVec3,pilot:LocalFrame,
        buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface,station:&NormalHomebasePlan,
        expected:Option<FrozenGasGeneratorTerms>)->Result<(),String>{
        if let Some(terms)=expected{
            if !generator_loaded_source_current(world,root,terms){return Err("actual combined original generator source unavailable".into());}
            self.sync_inner(world,home,pilot,buildings,Some(GeneratorPresentationContext{root,expected:terms,frost,station}))
        }else if world.contains_resource::<GeneratorOriginal>(){
            Err("generator original requires the independent selected V19 topology".into())
        }else{self.sync(world,home,pilot,buildings)}
    }
    /// Called only from the actual selected local paid owner. The combined
    /// Guest has no local owner and uses its independently authenticated read.
    pub(super) fn sync_selected_generator(&mut self,world:&mut World,play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,
        home:DVec3,pilot:LocalFrame,expected:FrozenGasGeneratorTerms)->Result<(),String>{
        let bridge=&play.bridge;
        let industry=owner.industry().filter(|i|i.generator_enabled()).ok_or("actual selected generator industry owner missing")?;
        if !selected_generator_role_current(play,owner,expected)||!generator_loaded_source_current(world,&play.root,expected){
            return Err("foreign or unavailable actual selected generator source/owner".into());
        }
        let plan=native_homebase::selected_station_reservation(world,bridge).ok_or("actual original selected station reservation missing")?.clone();
        let owner_plan=match bridge.role(){
            SessionRole::Host if bridge.hd_combined_network_terms().is_some()=>owner.hd_network_scene_selection().map(|(plan,_)|plan),
            SessionRole::Solo=>owner.normal_homebase_selection(),_=>None,
        };
        if owner_plan!=Some(plan.frozen_selection_bytes().as_slice())
            ||home.try_normalize().is_none_or(|d|d.distance_squared(plan.base().frame.origin.normalize())>1e-16){
            return Err("actual selected generator homebase differs".into());
        }
        let frost=bridge.surface().ok_or("actual selected generator frost unavailable")?;
        self.sync_inner(world,home,pilot,industry.supply().buildings(),Some(GeneratorPresentationContext{
            root:&play.root,expected,frost,station:&plan,
        }))
    }
    fn sync_inner(&mut self,world:&mut World,home:DVec3,pilot:LocalFrame,buildings:&BTreeMap<BuildingId,Building>,
        selected:Option<GeneratorPresentationContext<'_>>)->Result<(),String>{
        if self.rows.keys().any(|id|!buildings.contains_key(id)){return Err("industry owner replacement must clear prior presentation".into());}
        for (id,b) in buildings{
            if self.rows.get(id).is_some_and(|r|r.b.kind!=b.kind||r.b.ground!=b.ground){return Err("paid building identity moved".into());}
            if !self.rows.contains_key(id){
                let (geometry,frame,handle,path,points,route_bounds)=if let BuildKind::GasGenerator{from,speicher}=b.kind{
                    let selected=selected.as_ref().ok_or("actual selected generator source missing")?;
                    let actual=world.get_resource::<GeneratorOriginal>().and_then(|s|s.read(world,selected.root))
                        .filter(|r|r.terms()==selected.expected).ok_or("actual selected generator original read unavailable")?;
                    let plan=plan_generator_links_with_read(world,&actual,home,b.ground,from,speicher,buildings,Some(*id),selected.frost,false,false,Some(selected.station))
                        .ok_or("actual paid generator two-link physical plan unavailable")?;
                    let mut bounds:Vec<_>=plan.pipe.iter().map(|p|conservative(p.bounds)).collect();
                    bounds.extend(cable_boxes(plan.frame,&plan.cable));
                    let geometry=ResidentGeometry::Generator{bounds:plan.bounds,scene:plan.scene.clone(),
                        gas_from:plan.gas_from,storage:plan.storage,pipe:plan.pipe.clone()};
                    (geometry,plan.frame,plan.scene,plan.pipe,Some(plan.cable),bounds)
                }else{
                    let m=shape(world,b.kind).ok_or("actual supply art not loaded")?;let frame=model_frame(b.ground).ok_or("bad paid ground")?;
                    let handle=world.resource::<IndustryModels>().entry(world,b.kind).ok_or("missing original scene")?.scene.clone();
                    let mut route_bounds=Vec::new();let mut path=Vec::new();
                    let points=if let BuildKind::Solarzelle{speicher}=b.kind{
                        let link=buildings.get(&speicher).filter(|s|s.kind==BuildKind::Speicher).ok_or("missing paid actual storage")?;
                        let points=cable_path(world,home,b.ground,b.kind,link.ground,Some(*id),None,false,false).ok_or("actual solar connector path unavailable")?;
                        route_bounds=cable_boxes(frame,&points);Some(points)
                    }else if let BuildKind::Pipeline{from}=b.kind{
                        let link=buildings.get(&from).filter(|s|matches!(s.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})).ok_or("missing paid upstream gas link")?;
                        path=pipe_plan(world,home,b.ground,b.kind,link.ground,Some(*id),None,false,false).ok_or("actual pipe connector path unavailable")?;
                        route_bounds=path.iter().map(|p|conservative(p.bounds)).collect();None
                    }else{None};
                    (ResidentGeometry::Legacy(m),frame,handle,path,points,route_bounds)
                };
                // Resolve all actual original part handles before publishing
                // the row. The original source and both routes are hidden
                // until every required import is ready. Same single map/root.
                let parts:Vec<_>=path.into_iter().map(|p|world.resource::<IndustryModels>().part(world,p.model).map(|m|(m.scene.clone(),p.local))).collect::<Option<Vec<_>>>().ok_or("missing authored pipe art")?;
                let cable=points.as_deref().map(|p|self.spawn_cable(world,frame,pilot,p)).transpose()?;
                let root=world.spawn((IndustryResident(*id),WorldAssetRoot(handle),global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot),Visibility::Hidden)).id();
                let route_parts=parts.into_iter().map(|(asset,local)|world.spawn((WorldAssetRoot(asset),ChildOf(root),local,Visibility::Inherited)).id()).collect();
                self.rows.insert(*id,Resident{root,b:b.clone(),frame,geometry,cable,route_parts,route_bounds,prepared:false,last_view:pilot,connectors:Vec::new()});
            }
        }
        for r in self.rows.values_mut(){
            let tr=global_decor_render::DecorBodyPose::from_frame(r.frame).transform(pilot);
            if world.get_entity(r.root).is_err(){return Err("lost actual industry root".into());}
            if r.last_view!=pilot {world.entity_mut(r.root).insert(tr);if let Some((e,_))=&r.cable{world.entity_mut(*e).insert(tr);}r.last_view=pilot;}
            let ready=std::iter::once(r.root).chain(r.route_parts.iter().copied()).all(|e|
                world.get::<WorldInstance>(e).is_some_and(|i|world.resource::<WorldInstanceSpawner>().instance_is_ready(**i)));
            if ready&&!r.prepared{
                if let ResidentGeometry::Generator{scene,pipe,..}=&r.geometry{
                    let selected=selected.as_ref().ok_or("actual selected generator publication missing")?;
                    let actual=world.get_resource::<GeneratorOriginal>().and_then(|s|s.read(world,selected.root))
                        .filter(|a|a.terms()==selected.expected).ok_or("actual generator original source changed")?;
                    if actual.scene()!=*scene||!actual.matches_instance(world,r.root,&r.route_parts,None)
                        ||pipe.len()!=r.route_parts.len()||r.cable.as_ref().is_none_or(|(e,m)|
                            world.get::<Mesh3d>(*e).is_none_or(|v|&v.0!=m)||world.get_resource::<Assets<Mesh>>().is_none_or(|a|a.get(m).is_none()))
                        ||pipe.iter().zip(&r.route_parts).any(|(p,e)|
                            world.get_resource::<IndustryModels>().and_then(|b|b.part(world,p.model)).is_none_or(|m|
                                world.get::<WorldAssetRoot>(*e).is_none_or(|a|a.0!=m.scene))
                            ||world.get::<ChildOf>(*e).is_none_or(|x|x.parent()!=r.root)||world.get::<Transform>(*e)!=Some(&p.local)){
                        return Err("actual generator original root/pipe/cable publication differs".into());
                    }
                }
                let mut stack=vec![r.root];let mut mesh_count=0;let mut total=0;let mut connector_overflow=false;
                let connector_model=Model::from_kind(r.b.kind);
                while let Some(e)=stack.pop(){total+=1;if total>8192{return Err("industry import exceeds bounded scene".into());}
                    if world.get::<Mesh3d>(e).is_some(){
                        // Capture only the actual named original connector
                        // primitive and its source handles once at import.
                        let target=connector_model.and_then(|m|{
                            let local=connector_pose(world,r.root,e,m.connector())?;
                            let mesh=world.get::<Mesh3d>(e)?.0.id();let original=world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0.clone();
                            let server=world.get_resource::<AssetServer>()?;
                            if !native_homebase::roof_asset_path(server,mesh,m.path(),|l|l.starts_with("Mesh")&&l.contains("/Primitive"))
                                ||!native_homebase::roof_asset_path(server,original.id(),m.path(),|l|l.starts_with("Material")&&l.ends_with("/std")){return None;}
                            Some(ConnectorSurface{surface:SupplyFlowSurface{entity:e,mesh,original,cable:false},local})
                        });
                        if let Some(target)=target{if r.connectors.len()<12&&!connector_overflow{r.connectors.push(target);}else{r.connectors.clear();connector_overflow=true;}}
                        world.entity_mut(e).insert(SceneContactTag::SolidBlocker);mesh_count+=1;
                    }
                    if let Some(children)=world.get::<Children>(e){stack.extend(children.iter());}
                }
                if mesh_count==0{return Err("paid actual industry scene empty".into());}
                world.entity_mut(r.root).insert(Visibility::Inherited);
                if let Some((e,_))=&r.cable{world.entity_mut(*e).insert(Visibility::Inherited);}
                r.prepared=true;
            }
        }Ok(())
    }
    fn spawn_cable(&mut self,world:&mut World,frame:LocalFrame,pilot:LocalFrame,points:&[DVec3])->Result<(Entity,Handle<Mesh>),String>{
        if points.len()<2||points.len()>66{return Err("invalid physical solar cable path".into());}
        let p:Vec<Vec3>=points.iter().map(|v|frame.body_to_local(*v).as_vec3()).collect();
        let (mut vertices,mut normals,mut indices)=(Vec::new(),Vec::new(),Vec::new());
        // Fine round tube rather than a stack of visible blocks. Actual
        // connector mesh centers can lie safely INSIDE their modeled sleeves.
        for i in 0..p.len(){let axis=(p[(i+1).min(p.len()-1)]-p[i.saturating_sub(1)]).try_normalize().ok_or("degenerate cable tangent")?;
            let u=axis.cross(if axis.dot(Vec3::Y).abs()>0.95{Vec3::X}else{Vec3::Y}).normalize();let v=axis.cross(u);
            for j in 0..8{let a=j as f32*std::f32::consts::TAU/8.;let n=u*a.cos()+v*a.sin();vertices.push((p[i]+n*0.035).to_array());normals.push(n.to_array());}
        }
        for i in 0..p.len()-1{for j in 0..8{let a=(i*8+j) as u32;let b=(i*8+(j+1)%8) as u32;indices.extend([a,b,a+8,b,b+8,a+8]);}}
        let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,vertices)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,normals).with_inserted_indices(Indices::U32(indices));
        let handle=world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mat=self.material.get_or_insert_with(||world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{base_color:Color::srgb(0.12,0.17,0.18),perceptual_roughness:0.7,..default()})).clone();
        let entity=world.spawn((Mesh3d(handle.clone()),MeshMaterial3d(mat),global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot),Visibility::Hidden)).id();
        Ok((entity,handle))
    }
}


#[cfg(test)]
mod prepared_route_tests{
    use super::*;
    /// This is the old full-sample ground read used by the original pipe
    /// and power-box proof loops. Compare exact double bits and their actual
    /// downstream frame/frost-read-set, including cube face rejection.
    #[test]
    fn radial_industry_ground_keeps_exact_geometry_and_frost_rectangles() {
        use crate::terrain::{biome::BIOME_RECIPE_VERSION, ForestTerrainSettings, SelectedPlanetRecipe};
        let bounds = Bounds { min: Vec3::splat(-0.15), max: Vec3::splat(0.15) };
        for (size_id, radius, resolution, side, villages, links, subdivisions) in [
            (0, 1000., 131_072, 28, 6, 2, 8),
            (1, 2000., 262_144, 56, 24, 5, 8),
            (2, 6250., 1_048_576, 128, 120, 16, 11),
        ] {
            // The compact store is initially empty, even on the large raster.
            let frost = FrostSurface::new_compact(radius, resolution).unwrap();
            for (seed, version) in [(42, 0), (95, 1), (237, 2)] {
                let settings = ForestTerrainSettings::default();
                let terrain = if version == 0 {
                    ForestTerrain::with_settings(seed, radius, settings)
                } else {
                    ForestTerrain::with_selected_recipe(seed, radius, settings, SelectedPlanetRecipe {
                        size_id, version, face_resolution: resolution, graph_face_side: side,
                        village_count: villages, additional_links: links,
                        vegetation_subdivisions: subdivisions, biome_version: BIOME_RECIPE_VERSION,
                    })
                }.unwrap();
                for dir in (0..32).map(|i| {
                    let y = 1. - 2. * (f64::from(i) + 0.5) / 32.;
                    let angle = f64::from(i) * 2.399_963_229_728_653;
                    let r = (1. - y * y).sqrt();
                    DVec3::new(r * angle.cos(), y, r * angle.sin())
                }).chain([
                    DVec3::X, DVec3::Y, -DVec3::Y, DVec3::Z, -DVec3::Z,
                    DVec3::new(1., 1., 0.), DVec3::new(-1., 1., 1.),
                    DVec3::new(1., 1_f64.next_down(), 1_f64.next_up()),
                    DVec3::new(3., -4., 5.), DVec3::ZERO,
                    DVec3::new(f64::NAN, 1., 2.), DVec3::new(1., f64::INFINITY, 2.),
                    DVec3::new(f64::MAX, f64::MAX, -f64::MAX/2.),
                    DVec3::new(f64::MIN_POSITIVE, 2.*f64::MIN_POSITIVE, f64::MIN_POSITIVE),
                ]) {
                    let old_sample = terrain.sample(dir);
                    let old_ground = old_sample.map(|s| s.ground_position());
                    let actual_ground = terrain.ground_position(dir);
                    assert_eq!(
                        actual_ground.map(|p| p.to_array().map(f64::to_bits)),
                        old_ground.map(|p| p.to_array().map(f64::to_bits)),
                        "seed={seed} size={size_id} version={version} dir={dir:?}",
                    );
                    // Same exact fail-closed classification used by both
                    // independent remote-avatar admission reads below.
                    assert_eq!(terrain.water_kind(dir), old_sample.map(|s| s.water));
                    let expected_frame = old_ground.and_then(model_frame);
                    let actual_frame = actual_ground.and_then(model_frame);
                    assert_eq!(actual_frame, expected_frame);
                    assert_eq!(
                        actual_frame.and_then(|f| frost_rect(&frost, f, bounds)),
                        expected_frame.and_then(|f| frost_rect(&frost, f, bounds)),
                    );
                }
            }
        }
    }

    #[test]
    fn retained_frost_rectangle_rechecks_exact_live_clear_tiles(){
        let mut frost=FrostSurface::new(12.,64).unwrap();
        let frame=model_frame(DVec3::Y*12.).unwrap();
        let bounds=Bounds{min:Vec3::splat(-0.15),max:Vec3::splat(0.15)};
        let rect=frost_rect(&frost,frame,bounds).unwrap();
        assert!(!rect.clear(&frost));
        frost.apply_disc(DVec3::Y,12.*std::f64::consts::PI,255).unwrap();
        assert!(rect.clear(&frost)&&all_frost_clear(&frost,frame,bounds));
        // A rejoin/restore with identical raster geometry but colder values
        // must never inherit the old true result.
        let restored=FrostSurface::new(12.,64).unwrap();
        assert_eq!(frost_rect(&restored,frame,bounds),Some(rect));
        assert!(!rect.clear(&restored)&&!all_frost_clear(&restored,frame,bounds));
    }
    #[test]
    fn route_source_event_cursor_ignores_unrelated_assets_but_rejects_known_edits_and_gaps(){
        let mut assets=Assets::<Mesh>::default();
        let make=||Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default());
        let known=assets.add(make());let other=assets.add(make());
        let ids=BTreeSet::from([known.id()]);
        let mut events=Messages::<AssetEvent<Mesh>>::default();
        let mut cursor=events.get_cursor_current();
        events.write(AssetEvent::Modified{id:other.id()});
        assert!(!read_source_events(&events,&ids,&mut cursor,|_|false));
        events.write(AssetEvent::Modified{id:known.id()});
        assert!(read_source_events(&events,&ids,&mut cursor,|_|false));
        events.write(AssetEvent::Removed{id:other.id()});
        assert!(read_source_events(&events,&ids,&mut cursor,|id|id==other.id()));
        events.write(AssetEvent::Modified{id:other.id()});
        events.update();events.update();
        assert!(read_source_events(&events,&ids,&mut cursor,|_|false));
    }
}
