//! Original supply art and actual current, certified near-home placement.
//! No independent economy, ground state, gas discovery, station or robot
//! authority. The owner alone purchases/loads buildings; residents are views.
use super::*;
use bevy::{camera::primitives::Aabb,gltf::GltfAssetLabel,math::Affine3A,
    mesh::{VertexAttributeValues,Indices,PrimitiveTopology},asset::RenderAssetUsages,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_automation::{Robot,RobotId,RobotKind,WorkPermit};
use global_extended_checkpoint::ExtendedSceneWitness;
use global_extended_owner::NativeIndustryScene;
use global_supply::{Building,BuildingId,BuildKind,GasFieldId,ConsumerId,ServiceNeed,ServiceRequest};
use thaw::{FrostCell,FrostTileKey};
use std::collections::BTreeMap;

// Initial explicit near-home yard. Cold restore can certify the same loaded
// region before installing a saved owner; no far-off fictitious clearance.
pub(super) const INDUSTRY_YARD_M:f64=48.;
pub(super) const INDUSTRY_READY_M:f64=40.;
const MAX_LINK_M:f64=16.; // first genuine local-art route, not a balance change
const MAX_MODEL_VERTICES:usize=500_000;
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
}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum Model{Storage,Solar}
impl Model{
    fn from_kind(k:BuildKind)->Option<Self>{match k{BuildKind::Speicher=>Some(Self::Storage),BuildKind::Solarzelle{..}=>Some(Self::Solar),_=>None}}
    fn path(self)->&'static str{match self{Self::Storage=>"models/supply/speicher.glb",Self::Solar=>"models/supply/solarzelle.glb"}}
    fn connector(self)->&'static str{match self{Self::Storage=>"Sealed cable entry skirt",Self::Solar=>"Cable boot at mast"}}
}
#[derive(Clone,Copy,Debug)]
struct Shape{bounds:Bounds,connector_center:Vec3,connector_edge:[Vec3;16],under_pedestal:bool}
struct ModelEntry{scene:Handle<WorldAsset>,shape:Option<Shape>}
#[derive(Resource)]
pub(super) struct IndustryModels{models:BTreeMap<Model,ModelEntry>}
impl IndustryModels{
    pub(super) fn load(server:&AssetServer)->Self{
        Self{models:[Model::Storage,Model::Solar].into_iter().map(|m|(m,ModelEntry{scene:server.load(GltfAssetLabel::Scene(0).from_asset(m.path())),shape:None})).collect()}
    }
    fn entry<'a>(&'a self,world:&World,kind:BuildKind)->Option<&'a ModelEntry>{
        let e=self.models.get(&Model::from_kind(kind)?)?;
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
    pub(super) fn ready(world:&World)->bool{world.get_resource::<Self>().is_some_and(|b|
        b.entry(world,BuildKind::Speicher).is_some()&&b.entry(world,BuildKind::Solarzelle{speicher:BuildingId(0)}).is_some())}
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
    if !bounds.valid()||!connector_bounds.valid()||bounds.min.y < -0.15||bounds.min.y>0.10||bounds.max.length()>=12.||bounds.min.length()>=12.{return None;}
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
    Some(Shape{bounds,connector_center:center,connector_edge:edge,under_pedestal})
}
fn model_frame(ground:DVec3)->Option<LocalFrame>{LocalFrame::from_radial(ground,ground.try_normalize()?).ok()}
/// Cold robot placement/route must also obey the actual paid original
/// building topology, including hidden/uninstantiated rows. No live ECS.
pub(super) fn saved_clear_of_buildings(world:&World,buildings:&BTreeMap<BuildingId,Building>,point:DVec3,clearance:f64)->bool{
    point.is_finite()&&clearance.is_finite()&&clearance>=0.&&buildings.values().all(|b|{
        let Some(m)=shape(world,b.kind) else{return false;};let Some(f)=model_frame(b.ground) else{return false;};
        let p=f.body_to_local(point);let bound=conservative(m.bounds);
        p.x<f64::from(bound.min.x)-clearance||p.x>f64::from(bound.max.x)+clearance||p.z<f64::from(bound.min.z)-clearance||p.z>f64::from(bound.max.z)+clearance
    })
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
        let margin=match a.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,VegetationKind::Deadwood=>2.8,_=>1.5};
        if body_points.iter().any(|p|arc(p.normalize(),a.direction)<radius+margin*a.scale_hint){return false;}
    }}true
}
fn ground_frame(world:&World,home:DVec3,ground:DVec3,bounds:Bounds,live:bool)->Option<LocalFrame>{
    let view=world.get_resource::<WorldView>()?;let dir=ground.try_normalize()?;let radius=footprint_radius(bounds)+0.12;
    if arc(home,dir)>INDUSTRY_YARD_M || !view.layout.matches_terrain(&view.terrain)
        ||view.layout.road_near(dir,radius).is_some()||view.layout.village_near(dir,radius).is_some()
        ||!native_gas::NativeGasSites::clear_of_reserved(world,ground,radius)||!vegetation_clear(world,&[ground],radius){return None;}
    if live{
        let pilot=world.get_resource::<Pilot>()?;let center=view.center?;
        if arc(center,dir)+radius+1.>INDUSTRY_READY_M||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,center,pilot.frame,INDUSTRY_READY_M){return None;}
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
fn all_frost_clear(frost:&FrostSurface,frame:LocalFrame,bounds:Bounds)->bool{
    // Conservative whole tile clearance for the projected footprint. On a
    // cube face boundary reject rather than skip a sliver of retained snow.
    let mut cells=Vec::new();
    for x in [bounds.min.x,bounds.max.x]{for z in [bounds.min.z,bounds.max.z]{
        let Some(c)=frost.cell_at(frame.local_to_body(DVec3::new(x as f64,0.,z as f64)).normalize()) else{return false;};cells.push(c);
    }}
    let face=cells[0].face;if cells.iter().any(|c|c.face!=face){return false;}
    let edge=frost.tile_edge();let max=frost.face_resolution()-1;
    let x0=cells.iter().map(|c|c.x).min().unwrap().saturating_sub(1)/edge;
    let x1=cells.iter().map(|c|c.x).max().unwrap().saturating_add(1).min(max)/edge;
    let y0=cells.iter().map(|c|c.y).min().unwrap().saturating_sub(1)/edge;
    let y1=cells.iter().map(|c|c.y).max().unwrap().saturating_add(1).min(max)/edge;
    if (x1-x0+1).saturating_mul(y1-y0+1)>MAX_FROST_TILES{return false;}
    (x0..=x1).all(|x|(y0..=y1).all(|y|frost.tile_is_clear(FrostTileKey{face,x,y})==Some(true)))
}
#[derive(Component,Clone,Copy)]
struct IndustryResident(BuildingId);
fn owner_entity(world:&World,mut e:Entity)->Option<BuildingId>{for _ in 0..32{
    if let Some(id)=world.get::<IndustryResident>(e){return Some(id.0);}
    e=world.get::<ChildOf>(e)?.parent();
}None}
fn actual_clear(world:&World,frame:LocalFrame,bounds:Bounds,skip:Option<BuildingId>,also_skip:Option<BuildingId>)->bool{
    let Some(pilot)=world.get_resource::<Pilot>() else{return false;};
    let Some(mut q)=world.try_query::<(Entity,&GlobalTransform,&Mesh3d,&SceneContactTag,Option<&InheritedVisibility>,Option<&Aabb>)>() else{return false;};
    // A real paid canonical row can still have a hidden/pending import. Its
    // immutable model bounds already occupy the yard, so visibility can never
    // grant a second overlapping purchase or cable.
    if world.get_resource::<IndustryPresentation>().is_some_and(|p|p.rows.values().any(|r|{
        Some(r.b.id)!=skip&&Some(r.b.id)!=also_skip&&bounds.overlap(mapped_bounds(r.frame,conservative(r.shape.bounds),frame))
    })){return false;}
    if world.get_resource::<native_robots::RobotPresentation>().is_some_and(|p|p.blocks_ground(frame.origin_body(),footprint_radius(bounds))){return false;}
    let mut n=0usize;
    for (entity,tr,_,tag,visible,aabb) in q.iter(world){
        if !matches!(tag,SceneContactTag::SolidBlocker)||visible.is_some_and(|v|!v.get()){continue;}
        let id=owner_entity(world,entity);if id.is_some()&&(id==skip||id==also_skip){continue;}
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
fn site(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool)->Option<LocalFrame>{
    let m=shape(world,kind)?;let frame=ground_frame(world,home,ground,m.bounds,live)?;
    if frost.is_some_and(|f|!all_frost_clear(f,frame,m.bounds)){return None;}
    let b=conservative(m.bounds);
    (!live||actual_clear(world,frame,b,skip,None)).then_some(frame)
}
fn cable_path(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,link:DVec3,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool)->Option<Vec<DVec3>>{
    let BuildKind::Solarzelle{speicher}=kind else{return None;};
    if arc(ground.normalize(),link.normalize())>MAX_LINK_M||arc(home,link.normalize())>INDUSTRY_YARD_M{return None;}
    let solar=shape(world,kind)?;let storage=shape(world,BuildKind::Speicher)?;
    let a=connector_approach(solar,model_frame(ground)?,link)?;
    let b=connector_approach(storage,model_frame(link)?,ground)?;
    let view=world.get_resource::<WorldView>()?;let n=(a.distance(b)/0.30).ceil().clamp(2.,64.) as usize;
    let mut path=vec![a];for i in 1..n{
        let dir=a.lerp(b,i as f64/n as f64).try_normalize()?;let s=view.terrain.sample(dir)?;
        let point=s.ground_position()+dir*0.055;
        if s.water!=terrain::WaterKind::Dry||live&&view.support.blocked(s.ground_position())||view.layout.road_near(dir,0.15).is_some()||view.layout.village_near(dir,0.15).is_some()||!native_gas::NativeGasSites::clear_of_reserved(world,point,0.22){return None;}
        let frame=model_frame(point)?;let bounds=Bounds{min:Vec3::splat(-0.15),max:Vec3::splat(0.15)};
        if frost.is_some_and(|f|!all_frost_clear(f,frame,bounds)){return None;}
        if live&&!actual_clear(world,frame,bounds,skip,Some(speicher)){return None;}
        path.push(point);
    }path.push(b);vegetation_clear(world,&path,0.22).then_some(path)
}
fn valid_site(world:&World,home:DVec3,ground:DVec3,kind:BuildKind,link:Option<DVec3>,skip:Option<BuildingId>,frost:Option<&FrostSurface>,live:bool)->bool{
    site(world,home,ground,kind,skip,frost,live).is_some()&&match kind{
        BuildKind::Speicher=>link.is_none(),
        BuildKind::Solarzelle{..}=>link.and_then(|l|cable_path(world,home,ground,kind,l,skip,frost,live)).is_some(),
        _=>false,
    }
}
/// Real candidate bound to the exact authority source at the instant of an
/// explicit quote/confirm; caller must construct a fresh witness for each.
#[derive(Clone,Copy)]
pub(super) struct BuildCandidate{pub ground:DVec3,pub kind:BuildKind,pub link:Option<DVec3>}
struct RobotGroundSink<'a>{dirty:&'a mut Option<DirtyFrostTiles>,pending:&'a mut BTreeSet<ChunkId>,
    stream:&'a GlobalStreamRender,history_ready:bool,wet:Option<&'a mut MeltWetness>}
pub(super) struct IndustryScene<'a>{world:&'a World,home:DVec3,identity:replica::WorldIdentity,source:u64,actor:Option<DVec3>,candidate:Option<BuildCandidate>,gas:Option<native_gas::GasSiteProof>,
    allow_robots:bool,robots:Option<native_robots::RobotScene<'a>>,robot_sink:Option<RobotGroundSink<'a>>}
impl<'a> IndustryScene<'a>{
    pub(super) fn current(world:&'a World,play:&NativeSessionPlay,home:DVec3,request:Option<BuildCandidate>)->Option<Self>{
        let bridge=&play.bridge;
        if bridge.role()==SessionRole::Guest||bridge.fault().is_some(){return None;}
        let identity=bridge.extended_world_identity()?;let source=bridge.source_sequence()?;let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
        let current=IndustryModels::ready(world)&&play.history_ready&&play.snow_ready&&!play.fatal_visual
            && play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
            && bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            && bridge.guest_session()==play.object_guest_session
            &&view.center.is_some_and(|center|world.get_resource::<GlobalDecorBridge>().is_some_and(|d|d.local_ready_current(world,center,pilot.frame,INDUSTRY_READY_M)));
        let movement=*bridge.runtime().movement();
        // Canonical storage may advance in a confirmed frame even without a
        // local build witness; a scene boundary only disables placement.
        let actor=(current&&movement.grounded()&&!world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())).then_some(movement.foot_body());
        let frost=bridge.surface()?;
        let candidate=request.filter(|c|actor.is_some()&&valid_site(world,home,c.ground,c.kind,c.link,None,Some(frost),true));
        Some(Self{world,home,identity,source,actor,candidate,gas:None,allow_robots:bridge.role()==SessionRole::Solo,robots:None,robot_sink:None})
    }
    pub(super) fn with_gas(mut self,bridge:&GlobalSessionBridge,proof:native_gas::GasSiteProof)->Result<Self,String>{
        if bridge.extended_world_identity()!=Some(self.identity)||bridge.source_sequence()!=Some(self.source)||!proof.matches(bridge,proof.id,proof.ground){return Err("foreign current gas-site proof".into());}
        self.gas=Some(proof);Ok(self)
    }
    pub(super) fn with_robots(mut self,robots:Option<native_robots::RobotScene<'a>>)->Self{
        if self.allow_robots{self.robots=robots;}self
    }
    pub(super) fn with_robot_sink(mut self,dirty:&'a mut Option<DirtyFrostTiles>,pending:&'a mut BTreeSet<ChunkId>,
        stream:&'a GlobalStreamRender,history_ready:bool,wet:Option<&'a mut MeltWetness>)->Self{
        self.robot_sink=Some(RobotGroundSink{dirty,pending,stream,history_ready,wet});self
    }
}
/// Cold and capture use the exact seeded outdoor yard, original shape and
/// candidate canonical frost independent of the current streamed observer.
/// Thus saving away from home is not artificially blocked by an unloaded
/// old scene; live new purchases still need actual resident mesh clearance.
pub(super) struct IndustryRestore<'a>{pub world:&'a World,pub home:DVec3,pub allow_robots:bool}
impl ExtendedSceneWitness for IndustryRestore<'_>{
    fn confirmed_field(&self,_:GasFieldId,_:DVec3)->bool{false}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{valid_site(self.world,self.home,b.ground,b.kind,link,Some(b.id),None,false)}
    fn confirmed_scanner_catalogue(&self,forest:&save::ForestWorldIdentity)->bool{self.world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_catalogue(self.world,forest))}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{
        self.world.get_resource::<native_gas::NativeGasSites>().is_some_and(|g|g.confirms_saved(self.world,id,ground,frost))
    }
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{
        valid_site(self.world,self.home,b.ground,b.kind,link,Some(b.id),Some(frost),false)
    }
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{
        // Cold detached rows have not spawned any entities. Check all actual
        // immutable original model boxes and every modeled cable segment
        // against the candidate topology before a paid owner may be restored.
        if buildings.len()>512{return false;}
        let mut rows=Vec::with_capacity(buildings.len());
        for b in buildings {let Some(frame)=model_frame(b.ground) else{return false;};let Some(m)=shape(self.world,b.kind) else{return false;};
            rows.push((b,frame,conservative(m.bounds)));
        }
        for (i,(_,frame,bounds)) in rows.iter().enumerate(){for (_,other,box_) in rows.iter().skip(i+1){
            if bounds.overlap(mapped_bounds(*other,*box_,*frame)){return false;}
        }}
        for (b,_,_) in &rows{if let BuildKind::Solarzelle{speicher}=b.kind{
            let Some((storage,_,_))=rows.iter().find(|(s,_,_)|s.id==speicher&&s.kind==BuildKind::Speicher) else{return false;};
            let Some(path)=cable_path(self.world,self.home,b.ground,b.kind,storage.ground,Some(b.id),Some(frost),false) else{return false;};
            for (other,frame,bounds) in &rows {if other.id==b.id||other.id==speicher{continue;}
                for pair in path.windows(2){let a=frame.body_to_local(pair[0]).as_vec3();let z=frame.body_to_local(pair[1]).as_vec3();
                    let segment=Bounds{min:a.min(z)-Vec3::splat(0.055),max:a.max(z)+Vec3::splat(0.055)};
                    if bounds.overlap(segment){return false;}
                }
            }
        }}true
    }
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{
        self.allow_robots&&native_robots::saved_robot(self.world,self.home,id,kind,ground)
    }
    fn confirmed_robot_consumer(&self,forest:&save::ForestWorldIdentity)->bool{self.allow_robots&&native_robots::RobotModels::ready(self.world)&&self.world.get_resource::<WorldView>().is_some_and(|v|global_save_adapter::global_save_profile(&v.terrain,&v.layout,forest.nominal_frost_thickness_m).is_ok_and(|p|p.identity()==forest))}
    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<RobotId,Robot>,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{
        robots.is_empty()||self.allow_robots&&native_robots::saved_topology(self.world,self.home,robots,buildings,frost)
    }
}
impl ExtendedSceneWitness for IndustryScene<'_>{
    fn confirmed_field(&self,id:GasFieldId,ground:DVec3)->bool{self.gas.is_some_and(|proof|proof.id==id&&proof.ground==ground)}
    fn confirmed_building(&self,b:&Building,link:Option<DVec3>)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_building(b,link)}
    fn confirmed_scanner_catalogue(&self,forest:&save::ForestWorldIdentity)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_scanner_catalogue(forest)}
    fn confirmed_saved_field(&self,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&Building,link:Option<DVec3>,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_topology(&self,buildings:&[Building],frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_topology(buildings,frost)}
    fn confirmed_robot(&self,id:RobotId,kind:RobotKind,ground:DVec3)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_robot(id,kind,ground)}
    fn confirmed_robot_consumer(&self,forest:&save::ForestWorldIdentity)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_robot_consumer(forest)}
    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<RobotId,Robot>,buildings:&BTreeMap<BuildingId,Building>,frost:&FrostSurface)->bool{IndustryRestore{world:self.world,home:self.home,allow_robots:self.allow_robots}.confirmed_saved_robot_topology(robots,buildings,frost)}
}
impl NativeIndustryScene for IndustryScene<'_>{
    fn local_actor_ground(&self,b:&GlobalSessionBridge)->Option<DVec3>{
        (b.extended_world_identity()==Some(self.identity)&&b.source_sequence()==Some(self.source)&&b.fault().is_none()).then_some(self.actor).flatten()
    }
    fn verified_build(&self,ground:DVec3,kind:BuildKind,link:Option<DVec3>)->bool{self.candidate.is_some_and(|c|c.kind==kind&&c.ground==ground&&c.link==link)}
    fn verified_robot_ground(&self,id:Option<RobotId>,kind:RobotKind,ground:DVec3)->bool{
        match id{None=>self.robots.as_ref().is_some_and(|r|r.spawn_available(kind,ground)),Some(id)=>self.confirmed_robot(id,kind,ground)}
    }
    fn local_robot_purchase(&self,b:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool{self.actor.is_some()&&self.robots.as_ref().is_some_and(|r|r.purchase_access(b,kind,ground))}
    fn local_robot_control(&self,b:&GlobalSessionBridge,id:RobotId)->bool{self.robots.as_ref().is_some_and(|r|r.control(b,id))}
    fn verified_job_route(&self,b:&GlobalSessionBridge,id:RobotId,cells:&[FrostCell])->bool{b.surface().is_some_and(|f|self.robots.as_ref().is_some_and(|r|r.verify_route(b,id,f,cells)))}
    fn service_requests(&self,b:&GlobalSessionBridge,tick:u64,_:f64)->Result<Vec<ServiceRequest>,String>{
        if b.extended_world_identity()!=Some(self.identity)||b.extended_active_frame().is_none_or(|f|f.frame!=tick){return Err("foreign supply frame".into());}
        Ok(Vec::new()) // no registered actual consumer; storage still fills canonically
    }
    fn apply_service(&mut self,_:u64,_:ConsumerId,_:ServiceNeed)->Result<(),String>{Err("no actual registered supply consumer".into())}
    fn work_permits(&self,b:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{
        // Missing actual loaded scene/seat collision witness pauses work, not
        // confirmed time or ownership. Never fabricate a permit in its place.
        match &self.robots{Some(r) if self.robot_sink.is_some()=>r.permits(b,tick,dt,robots),_=>Ok(Vec::new())}
    }
    fn traverse_robot(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64)->Option<DVec3>{self.robots.as_ref()?.traverse(id,kind,from,towards,seconds)}
    fn robot_heat_contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{self.robots.as_ref()?.contact(id,kind,from,reached,frost)}
    fn observe_ground(&mut self,read:&global_session_bridge::ExternalGroundRead<'_>)->Result<(),String>{
        self.robots.as_ref().ok_or("actual robot witness missing")?.observe(read)?;
        let sink=self.robot_sink.as_mut().ok_or("actual robot snow publication missing")?;
        if !sink.history_ready{return Err("robot: no confirmed actual snow history".into());}
        native_fleet::notice_delta_history(sink.dirty,sink.pending,read.delta,sink.stream)?;
        if let Some(wet)=sink.wet.as_deref_mut(){notice_confirmed_wetness(wet,read.delta,read.before);}
        Ok(())
    }
}

/// Canonical source-to-render transform only; never used to mint a purchase.
struct Resident{root:Entity,b:Building,frame:LocalFrame,shape:Shape,cable:Option<(Entity,Handle<Mesh>)>,prepared:bool,last_view:LocalFrame}
#[derive(Resource,Default)]
pub(super) struct IndustryPresentation{rows:BTreeMap<BuildingId,Resident>,material:Option<Handle<StandardMaterial>>}
impl IndustryPresentation{
    pub(super) fn clear(&mut self,world:&mut World){
        for (_,r) in std::mem::take(&mut self.rows){if let Ok(e)=world.get_entity_mut(r.root){e.despawn();}if let Some((e,m))=r.cable{if let Ok(e)=world.get_entity_mut(e){e.despawn();}world.resource_mut::<Assets<Mesh>>().remove(m.id());}}
    }
    /// Movement's actual obstruction check must call this same paid-root
    /// envelope, including hidden/pending renderer rows; not a visual-only tag.
    pub(super) fn blocks_ground(&self,foot:DVec3,clearance:f64)->bool{self.rows.values().any(|r|{
        let p=r.frame.body_to_local(foot);let b=conservative(r.shape.bounds);
        p.x>=f64::from(b.min.x)-clearance&&p.x<=f64::from(b.max.x)+clearance&&p.z>=f64::from(b.min.z)-clearance&&p.z<=f64::from(b.max.z)+clearance
            &&p.y>=f64::from(b.min.y)-clearance&&p.y<=f64::from(b.max.y)+clearance
    })}
    /// Exact canonical paid rows, no persisted second topology. One original
    /// scene root and one optional route mesh per accepted BuildingId.
    pub(super) fn sync(&mut self,world:&mut World,home:DVec3,pilot:LocalFrame,buildings:&BTreeMap<BuildingId,Building>)->Result<(),String>{
        if self.rows.keys().any(|id|!buildings.contains_key(id)){return Err("industry owner replacement must clear prior presentation".into());}
        for (id,b) in buildings{
            if self.rows.get(id).is_some_and(|r|r.b.kind!=b.kind||r.b.ground!=b.ground){return Err("paid building identity moved".into());}
            if !self.rows.contains_key(id){
                let m=shape(world,b.kind).ok_or("actual supply art not loaded")?;let frame=model_frame(b.ground).ok_or("bad paid ground")?;
                let handle=world.resource::<IndustryModels>().entry(world,b.kind).ok_or("missing original scene")?.scene.clone();
                let cable=if let BuildKind::Solarzelle{speicher}=b.kind{
                    let link=buildings.get(&speicher).filter(|s|s.kind==BuildKind::Speicher).ok_or("missing paid actual storage")?;
                    let points=cable_path(world,home,b.ground,b.kind,link.ground,Some(*id),None,false).ok_or("actual solar connector path unavailable")?;
                    Some(self.spawn_cable(world,frame,pilot,&points)?)
                }else{None};
                let root=world.spawn((IndustryResident(*id),WorldAssetRoot(handle),global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot),Visibility::Hidden)).id();
                self.rows.insert(*id,Resident{root,b:b.clone(),frame,shape:m,cable,prepared:false,last_view:pilot});
            }
        }
        for r in self.rows.values_mut(){
            let tr=global_decor_render::DecorBodyPose::from_frame(r.frame).transform(pilot);
            if world.get_entity(r.root).is_err(){return Err("lost actual industry root".into());}
            if r.last_view!=pilot {world.entity_mut(r.root).insert(tr);if let Some((e,_))=&r.cable{world.entity_mut(*e).insert(tr);}r.last_view=pilot;}
            let ready=world.get::<WorldInstance>(r.root).is_some_and(|i|world.resource::<WorldInstanceSpawner>().instance_is_ready(**i));
            if ready&&!r.prepared{
                let mut stack=vec![r.root];let mut mesh_count=0;let mut total=0;
                while let Some(e)=stack.pop(){total+=1;if total>8192{return Err("industry import exceeds bounded scene".into());}
                    if world.get::<Mesh3d>(e).is_some(){world.entity_mut(e).insert(SceneContactTag::SolidBlocker);mesh_count+=1;}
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
