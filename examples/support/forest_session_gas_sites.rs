//! Native gas source view, exact deterministic catalogue and original GLB.
//! Reveal only through the actual owner after canonical frost and loaded
//! scene proof. No scanner inference, resource grants or second topology.
use super::*;
use bevy::{gltf::GltfAssetLabel,math::Affine3A,mesh::VertexAttributeValues,camera::primitives::Aabb,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_gas_sites::{GasCatalogue,GasSite,GAS_HALF_M,GAS_SITE_RADIUS_M};
use global_supply::{GasFieldId,BuildKind,BuildingId,Building};
use thaw::FrostTileKey;
use preview_world_support::NormalHomebasePlan;
use std::collections::BTreeMap;

/// Direction is the real existing scanner result, not a localised string
/// used for game logic. Only its final UI caption depends on language.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum ScannerBearing{Ahead,Behind,Right,Left}
impl ScannerBearing{
    pub(super) fn label(self,lang:crate::locale::Language)->&'static str{match self{
        Self::Ahead=>lang.text("voraus","ahead"),Self::Behind=>lang.text("hinter dir","behind you"),
        Self::Right=>lang.text("rechts","right"),Self::Left=>lang.text("links","left"),}}
}
const PATH:&str="models/supply/gasfeld.glb";
const MAX_VERTICES:usize=250_000;
const CERTIFIED_RADIUS:f64=40.;
// Fine 16-cell tiles are ~0.081-0.244m wide at R=2000. Reserve a
// bounded full footprint even near a face corner; unknown snow ends early.
const MAX_TILE_RECT:u32=32768;
/// Original source import must fit the catalogue's reserved footprint,
/// including real node transforms instead of raw accessor min/max.
fn authored_shape(scene:&WorldAsset,meshes:&Assets<Mesh>)->Option<(Vec3,Vec3)>{
    let w=&scene.world;let Some(mut names)=w.try_query::<(Entity,&Name)>() else{return None;};
    let mut anchors=names.iter(w).filter(|(_,n)|n.as_str()=="Ground").map(|(e,_)|e);
    let Some(mut ground)=anchors.next() else{return None;};if anchors.next().is_some(){return None;}
    let mut pose=Affine3A::IDENTITY;let mut ended=false;for _ in 0..32{
        if let Some(t)=w.get::<Transform>(ground){pose=t.compute_affine()*pose;}
        match w.get::<ChildOf>(ground){Some(p)=>ground=p.parent(),None=>{ended=true;break;}}
    }let origin=pose.transform_point3(Vec3::ZERO);if !ended||!origin.is_finite()||origin.length()>0.001{return None;}
    let Some(mut q)=w.try_query::<(Entity,&Mesh3d,&MeshMaterial3d<StandardMaterial>)>() else{return None;};
    let (mut lo,mut hi)=(Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY));let mut count=0usize;
    for (mut e,mesh,_) in q.iter(w){
        let mut transform=Affine3A::IDENTITY;let mut ended=false;let mut visible=true;
        for _ in 0..32{
            if w.get::<Visibility>(e)==Some(&Visibility::Hidden){visible=false;break;}
            if let Some(t)=w.get::<Transform>(e){transform=t.compute_affine()*transform;}
            match w.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>{ended=true;break;}}
        }
        if !visible{continue;}if !ended{return None;}
        let Some(m)=meshes.get(&mesh.0) else{return None;};
        let Ok(VertexAttributeValues::Float32x3(p))=m.try_attribute(Mesh::ATTRIBUTE_POSITION) else{return None;};
        let Some(next)=count.checked_add(p.len()) else{return None;};count=next;if count>MAX_VERTICES{return None;}
        for v in p{let p=transform.transform_point3(Vec3::from_array(*v));if !p.is_finite(){return None;}lo=lo.min(p);hi=hi.max(p);}
    }
    (count>0&&lo.cmplt(hi).all()&&lo.x>=-GAS_HALF_M as f32&&hi.x<=GAS_HALF_M as f32
        &&lo.z>=-GAS_HALF_M as f32&&hi.z<=GAS_HALF_M as f32&&lo.y>=-0.34&&hi.y<=0.9).then_some((lo,hi))
}
fn fully_clear(frost:&FrostSurface,site:&GasSite)->bool{
    let Ok(frame)=LocalFrame::from_radial(site.ground,site.direction) else{return false;};
    let mut cells=Vec::new();for x in [-GAS_HALF_M,GAS_HALF_M]{for z in [-GAS_HALF_M,GAS_HALF_M]{
        let Some(c)=frost.cell_at(frame.local_to_body(DVec3::new(x,0.,z)).normalize()) else{return false;};cells.push(c);
    }}
    let face=cells[0].face;if cells.iter().any(|c|c.face!=face){return false;}
    let edge=frost.tile_edge();let max=frost.face_resolution()-1;
    let x0=cells.iter().map(|c|c.x).min().unwrap().saturating_sub(1)/edge;
    let x1=cells.iter().map(|c|c.x).max().unwrap().saturating_add(1).min(max)/edge;
    let y0=cells.iter().map(|c|c.y).min().unwrap().saturating_sub(1)/edge;
    let y1=cells.iter().map(|c|c.y).max().unwrap().saturating_add(1).min(max)/edge;
    if (x1-x0+1).saturating_mul(y1-y0+1)>MAX_TILE_RECT{return false;}
    (x0..=x1).all(|x|(y0..=y1).all(|y|frost.tile_is_clear(FrostTileKey{face,x,y})==Some(true)))
}
#[derive(Component)]
struct GasFieldRoot(GasFieldId);
pub(super) fn root_id(world:&World,mut e:Entity)->Option<GasFieldId>{for _ in 0..32{
    if let Some(root)=world.get::<GasFieldRoot>(e){return Some(root.0);}e=world.get::<ChildOf>(e)?.parent();
}None}
fn live_clear(world:&World,site:&GasSite)->bool{
    let Some(view)=world.get_resource::<WorldView>() else{return false;};let Some(pilot)=world.get_resource::<Pilot>() else{return false;};
    let Some(center)=view.center else{return false;};
    if arc(center,site.direction)+GAS_SITE_RADIUS_M> CERTIFIED_RADIUS||!world.get_resource::<GlobalDecorBridge>()
        .is_some_and(|d|d.local_ready_current(world,center,pilot.frame,CERTIFIED_RADIUS)){return false;}
    let Ok(frame)=LocalFrame::from_radial(site.ground,site.direction) else{return false;};
    // Exact current support at the seeded patch. Never claim access through
    // an authored building/road or use an unloaded decor query as clear.
    for x in [-GAS_HALF_M,-2.,0.,2.,GAS_HALF_M]{for z in [-GAS_HALF_M,-2.,0.,2.,GAS_HALF_M]{
        let d=frame.local_to_body(DVec3::new(x,0.,z)).normalize();let Some(s)=view.terrain.sample(d) else{return false;};
        let p=s.ground_position();if s.water!=terrain::WaterKind::Dry||s.slope_radians().to_degrees()>7.||frame.body_to_local(p).y.abs()>0.23||view.support.blocked(p)||view.support.support_radius(&view.terrain,d).is_none_or(|r|(r-p.length()).abs()>0.025){return false;}
    }}
    let Some(mut q)=world.try_query::<(Entity,&GlobalTransform,&Mesh3d,&SceneContactTag,Option<&InheritedVisibility>,Option<&Aabb>)>() else{return false;};
    let mut n=0;for (e,tr,_,tag,visible,aabb) in q.iter(world){
        if !matches!(tag,SceneContactTag::SolidBlocker)||visible.is_some_and(|v|!v.get())||root_id(world,e)==Some(site.id){continue;}
        let origin=frame.body_to_local(pilot.frame.local_to_body(tr.translation().as_dvec3()));if origin.length()>80.{continue;}
        n+=1;if n>4096{return false;}let Some(a)=aabb else{return false;};
        let c=Vec3::from(a.center);let h=Vec3::from(a.half_extents);let (mut lo,mut hi)=(DVec3::splat(f64::INFINITY),DVec3::splat(f64::NEG_INFINITY));
        for i in 0..8{let p=c+Vec3::new(if i&1!=0{h.x}else{-h.x},if i&2!=0{h.y}else{-h.y},if i&4!=0{h.z}else{-h.z});
            let v=frame.body_to_local(pilot.frame.local_to_body(tr.transform_point(p).as_dvec3()));lo=lo.min(v);hi=hi.max(v);}
        if !lo.is_finite()||!hi.is_finite()||(lo.x<=GAS_HALF_M&&hi.x>=-GAS_HALF_M&&lo.z<=GAS_HALF_M&&hi.z>=-GAS_HALF_M&&lo.y<=1.&&hi.y>=-0.30){return false;}
    }true
}
#[derive(Clone,Copy)]
pub(super) struct GasSiteProof{identity:replica::WorldIdentity,source:u64,pub id:GasFieldId,pub ground:DVec3}
impl GasSiteProof{
    pub(super) fn matches(self,bridge:&GlobalSessionBridge,id:GasFieldId,ground:DVec3)->bool{
        bridge.extended_world_identity()==Some(self.identity)&&bridge.source_sequence()==Some(self.source)&&bridge.fault().is_none()&&id==self.id&&ground==self.ground
    }
}
struct Resident{root:Entity,frame:LocalFrame,last:LocalFrame,prepared:bool}
#[derive(Resource)]
pub(super) struct NativeGasSites{catalogue:GasCatalogue,asset:Handle<WorldAsset>,shape:Option<(Vec3,Vec3)>,rows:BTreeMap<GasFieldId,Resident>}
impl NativeGasSites{
    pub(super) fn install(world:&mut World)->Result<(),String>{
        if world.contains_resource::<Self>(){return Err("gas catalogue already registered".into());}
        let view=world.resource::<WorldView>();let catalogue=GasCatalogue::derive(&view.terrain,&view.layout)?;
        let asset=world.resource::<AssetServer>().load(GltfAssetLabel::Scene(0).from_asset(PATH));
        world.insert_resource(Self{catalogue,asset,shape:None,rows:BTreeMap::new()});Ok(())
    }
    pub(super) fn refresh(world:&mut World){if !world.contains_resource::<Self>(){return;}
        world.resource_scope(|world,mut gas:Mut<Self>|{
            if gas.shape.is_none()&&world.resource::<AssetServer>().is_loaded_with_dependencies(gas.asset.id()){
                gas.shape=world.resource::<Assets<WorldAsset>>().get(&gas.asset).and_then(|s|authored_shape(s,world.resource::<Assets<Mesh>>()));
            }
        });
    }
    pub(super) fn ready(world:&World)->bool{world.get_resource::<Self>().is_some_and(|s|s.current(world))}
    fn current(&self,world:&World)->bool{self.shape.is_some()&&world.resource::<AssetServer>().is_loaded_with_dependencies(self.asset.id())
        &&world.get_resource::<Assets<WorldAsset>>().is_some_and(|a|a.get(&self.asset).is_some())
        &&world.get_resource::<WorldView>().is_some_and(|v|self.catalogue.matches(&v.terrain,&v.layout))}
    /// Reserve also undiscovered actual seeded sources. A user can never
    /// silently cover one with a storage unit or solar cable.
    pub(super) fn clear_of_reserved(world:&World,ground:DVec3,margin:f64)->bool{
        Self::clear_of_reserved_except(world,ground,margin,None)
    }
    pub(super) fn clear_of_reserved_except(world:&World,ground:DVec3,margin:f64,except:Option<GasFieldId>)->bool{
        world.get_resource::<Self>().is_some_and(|s|s.current(world)&&ground.is_finite()&&margin.is_finite()&&margin>=0.
            &&ground.try_normalize().is_some_and(|dir|s.catalogue.sites().all(|site|Some(site.id)==except||arc(dir,site.direction)>GAS_SITE_RADIUS_M+margin)))
    }
    pub(super) fn field_at(world:&World,ground:DVec3)->Option<GasFieldId>{
        let gas=world.get_resource::<Self>()?;if !gas.current(world){return None;}
        gas.catalogue.sites().find(|site|site.ground==ground).map(|site|site.id)
    }
    pub(super) fn confirms_catalogue(&self,world:&World,forest:&save::ForestWorldIdentity)->bool{
        self.current(world)&&world.get_resource::<WorldView>().is_some_and(|v|
            global_save_adapter::global_save_profile(&v.terrain,&v.layout,forest.nominal_frost_thickness_m).is_ok_and(|p|p.identity()==forest))
    }
    /// Cold actual loaded checkpoint validates its own frost and immutable
    /// seed-derived source anchor, not the current old session's state.
    pub(super) fn confirms_saved(&self,world:&World,id:GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{
        self.current(world)&&self.catalogue.confirms(id,ground)&&self.catalogue.site(id).is_some_and(|s|fully_clear(frost,s))
    }
    /// One actual newly-clear source at most per native dispatch, nearby only.
    /// The caller still consumes the owner reveal function exactly once.
    pub(super) fn next_reveal(&self,world:&World,play:&NativeSessionPlay,revealed:&BTreeMap<GasFieldId,DVec3>)->Option<GasSiteProof>{
        if !self.current(world)||play.bridge.role()==SessionRole::Guest||play.fatal_visual||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some(){return None;}
        let identity=play.bridge.extended_world_identity()?;let source=play.bridge.source_sequence()?;let frost=play.bridge.surface()?;
        let station_plan=if play.bridge.station_solo_world().is_some(){Some(native_homebase::selected_station_reservation(world,&play.bridge)?)}else{None};
        let pilot=world.get_resource::<Pilot>()?;
        // Propagated contact/frost presentation must describe this exact
        // frame; a newly rebased/loading observer is not a clearance proof.
        if play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
            ||play.bridge.guest_session()!=play.object_guest_session{return None;}
        let observer=pilot.dir;
        let mut near:Vec<_>=self.catalogue.sites().filter(|s|!revealed.contains_key(&s.id)&&arc(observer,s.direction)+GAS_SITE_RADIUS_M<=CERTIFIED_RADIUS
            &&station_plan.is_none_or(|p|!p.blocks_unrelated(s.ground,GAS_SITE_RADIUS_M))).collect();
        near.sort_by(|a,b|arc(observer,a.direction).total_cmp(&arc(observer,b.direction)).then_with(||a.id.cmp(&b.id)));
        let s=near.into_iter().find(|s|fully_clear(frost,s)&&live_clear(world,s))?;
        Some(GasSiteProof{identity,source,id:s.id,ground:s.ground})
    }
    /// Read-only actual scanner consumer: exact paid frozen range supplied
    /// by the owner; no revealed-resource mutation. Deterministic closest
    /// physical distance, stable source ID tie break, no guest prediction.
    pub(super) fn scanner_hint(&self,world:&World,play:&NativeSessionPlay,range:f64,revealed:&BTreeMap<GasFieldId,DVec3>)->Result<Option<(f64,ScannerBearing)>,String>{
        let pilot=world.get_resource::<Pilot>().ok_or("Scanner: kein bestaetigter lokaler Beobachter")?;
        if !self.confirms_catalogue(world,play.bridge.profile().identity())||play.bridge.role()==SessionRole::Guest||play.bridge.fault().is_some()||play.fatal_visual
            ||!play.history_ready||!play.snow_ready||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
            ||world.get_resource::<WorldView>().is_none_or(|v|v.center.is_none())
            ||!range.is_finite()||range<=0.||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()) {
            return Err("Scanner nicht bestaetigt".into());
        }
        let station_plan=if play.bridge.station_solo_world().is_some(){Some(native_homebase::selected_station_reservation(world,&play.bridge)
            .ok_or("Scanner: ausgewaehlte Originalstationsflaeche nicht bestaetigt")?)}else{None};
        let movement=*play.bridge.runtime().movement();let observer=movement.direction();let heading=movement.heading();
        if !observer.is_finite()||!heading.is_finite(){return Err("Scanner nicht bestaetigt".into());}
        let Some((site,distance))=self.catalogue.sites().filter(|s|!revealed.contains_key(&s.id)
            &&station_plan.is_none_or(|p|!p.blocks_unrelated(s.ground,GAS_SITE_RADIUS_M)))
            .map(|s|(s,arc(observer,s.direction))).filter(|(_,d)|*d<=range)
            .min_by(|(a,ad),(b,bd)|ad.total_cmp(bd).then_with(||a.id.cmp(&b.id))) else{return Ok(None);};
        let direction=(site.direction-observer*site.direction.dot(observer)).try_normalize().unwrap_or(heading);
        let forward=heading.dot(direction);let right=heading.cross(observer).dot(direction);
        let bearing=if forward.abs()>=right.abs(){if forward>=0.{ScannerBearing::Ahead}else{ScannerBearing::Behind}}else if right>=0.{ScannerBearing::Right}else{ScannerBearing::Left};
        Ok(Some((distance,bearing)))
    }
    /// Real original measured source bounds, not a fictional gas cylinder.
    /// The original source scene handle is a part of cached physical proof.
    pub(super) fn network_original(&self,world:&World)->Option<(Handle<WorldAsset>,Vec3,Vec3)>{
        if !self.current(world){return None;}let (lo,hi)=self.shape?;
        Some((self.asset.clone(),lo,hi))
    }
    /// Exact canonical revealed, unconnected source rows. Connected fields
    /// are replaced by the actual tap (already a paid building obstacle).
    /// Body-space bounds remain valid for far fields without a local GLB.
    pub(super) fn network_shape_rows(&self,world:&World,revealed:&BTreeMap<GasFieldId,DVec3>,
        buildings:&BTreeMap<BuildingId,Building>)->Option<BTreeMap<GasFieldId,(LocalFrame,Vec3,Vec3)>>{
        let (_,lo,hi)=self.network_original(world)?;
        if revealed.len()>global_supply::MAX_BUILDINGS||buildings.len()>global_supply::MAX_BUILDINGS{return None;}
        let connected:std::collections::BTreeSet<_>=buildings.values().filter_map(|b|match b.kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None}).collect();
        if connected.iter().any(|id|!revealed.contains_key(id)){return None;}
        let mut rows=BTreeMap::new();
        for (&id,&ground) in revealed{
            let site=self.catalogue.site(id)?;
            if site.ground.to_array().map(f64::to_bits)!=ground.to_array().map(f64::to_bits){return None;}
            if !connected.contains(&id){rows.insert(id,(LocalFrame::from_radial(site.ground,site.direction).ok()?,lo,hi));}
        }Some(rows)
    }
    /// Mandatory network uses the actual seeded legacy home/layout, not the
    /// separate selected original Station. Native roots are still the same.
    pub(super) fn network_rows_current(&self,world:&World,pilot:LocalFrame,observer:DVec3,
        revealed:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>,deep:bool)->bool{
        self.rows_current(world,None,pilot,observer,revealed,buildings,deep)
    }
    /// Current exact revealed catalogue and real resident roots. Connected
    /// fields are the independently checked paid tap mesh; a far canonical
    /// field need not force a local render instance. Every certifiably near
    /// unconnected field does require its actual loaded visible Original.
    pub(super) fn combined_rows_current(&self,world:&World,plan:&NormalHomebasePlan,pilot:LocalFrame,observer:DVec3,
        revealed:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>,deep:bool)->bool{
        self.rows_current(world,Some(plan),pilot,observer,revealed,buildings,deep)
    }
    fn rows_current(&self,world:&World,plan:Option<&NormalHomebasePlan>,pilot:LocalFrame,observer:DVec3,
        revealed:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>,deep:bool)->bool{
        let Some(view)=world.get_resource::<WorldView>()else{return false;};let Some(center)=view.center else{return false;};
        if !self.current(world)||plan.is_some_and(|p|!p.matches(&view.terrain,&view.layout))||revealed.len()>global_supply::MAX_BUILDINGS{return false;}
        let connected:std::collections::BTreeSet<_>=buildings.values().filter_map(|b|match b.kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None}).collect();
        if connected.iter().any(|id|!revealed.contains_key(id)){return false;}
        for (&id,&ground) in revealed{
            let Some(site)=self.catalogue.site(id)else{return false;};
            if site.ground!=ground||plan.is_some_and(|p|p.blocks_unrelated(ground,GAS_SITE_RADIUS_M)){return false;}
            if connected.contains(&id){if self.rows.contains_key(&id){return false;}continue;}
            let needed=arc(center,site.direction)+GAS_SITE_RADIUS_M<=CERTIFIED_RADIUS&&arc(observer,site.direction)<=CERTIFIED_RADIUS+8.;
            if needed&&!self.rows.contains_key(&id){return false;}
        }
        for (&id,r) in &self.rows{
            let Some(site)=self.catalogue.site(id)else{return false;};
            if revealed.get(&id)!=Some(&site.ground)||connected.contains(&id)||arc(observer,site.direction)>CERTIFIED_RADIUS+8.||!r.prepared||r.last!=pilot{return false;}
            let Ok(frame)=LocalFrame::from_radial(site.ground,site.direction)else{return false;};
            if r.frame!=frame||world.get::<GasFieldRoot>(r.root).is_none_or(|q|q.0!=id){return false;}
            let expected=global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot).compute_affine();
            if !native_industry_scene::current_original_instance(world,r.root,&self.asset,expected,true,deep){return false;}
        }true
    }
    pub(super) fn clear(&mut self,world:&mut World){for (_,r) in std::mem::take(&mut self.rows){if let Ok(e)=world.get_entity_mut(r.root){e.despawn();}}}
    /// Canonical revealed IDs only, bound nearby render roots. Undiscovered
    /// sources have no entities, lights, sound or marker. Far saved sources
    /// remain canonical economy rows, not forced live model instances.
    pub(super) fn sync(&mut self,world:&mut World,pilot:LocalFrame,observer:DVec3,revealed:&BTreeMap<GasFieldId,DVec3>,buildings:&BTreeMap<BuildingId,Building>)->Result<(),String>{
        if !self.current(world){return Err("original gas field art/catalogue unavailable".into());}
        if revealed.iter().any(|(&id,&p)|!self.catalogue.confirms(id,p)){return Err("foreign revealed gas source".into());}
        // The connected source's original surface formation is replaced by
        // its exact paid tap art, never rendered through the new footing or
        // pipe. The revealed canonical field itself is retained by the owner.
        let connected:std::collections::BTreeSet<_>=buildings.values().filter_map(|b|match b.kind{BuildKind::Gasanschluss{field}=>Some(field),_=>None}).collect();
        if connected.iter().any(|id|!revealed.contains_key(id)){return Err("paid tap lacks revealed source".into());}
        let wanted:std::collections::BTreeSet<_>=revealed.keys().copied().filter(|id|!connected.contains(id)&&self.catalogue.site(*id).is_some_and(|s|arc(observer,s.direction)<=CERTIFIED_RADIUS+8.)).collect();
        self.rows.retain(|id,r|if wanted.contains(id){true}else{if let Ok(e)=world.get_entity_mut(r.root){e.despawn();}false});
        for id in wanted{
            if !self.rows.contains_key(&id){let site=self.catalogue.site(id).unwrap();
                // Far-edge admission waits for actual scene clarity; never
                // materialize a deposit inside an unresolved authored object.
                if !live_clear(world,site){continue;}
                let frame=LocalFrame::from_radial(site.ground,site.direction).map_err(str::to_owned)?;
                let root=world.spawn((GasFieldRoot(id),WorldAssetRoot(self.asset.clone()),global_decor_render::DecorBodyPose::from_frame(frame).transform(pilot),Visibility::Hidden)).id();
                self.rows.insert(id,Resident{root,frame,last:pilot,prepared:false});
            }
            let r=self.rows.get_mut(&id).unwrap();if world.get_entity(r.root).is_err(){return Err("lost actual gas source instance".into());}
            if r.last!=pilot{world.entity_mut(r.root).insert(global_decor_render::DecorBodyPose::from_frame(r.frame).transform(pilot));r.last=pilot;}
            if !r.prepared&&world.get::<WorldInstance>(r.root).is_some_and(|i|world.resource::<WorldInstanceSpawner>().instance_is_ready(**i)){
                let mut todo=vec![r.root];let mut total=0;let mut meshes=0;
                while let Some(e)=todo.pop(){total+=1;if total>8192{return Err("gas source import exceeds bound".into());}
                    if world.get::<Mesh3d>(e).is_some(){world.entity_mut(e).insert(SceneContactTag::SolidBlocker);meshes+=1;}
                    if let Some(c)=world.get::<Children>(e){todo.extend(c.iter());}
                }if meshes==0{return Err("gas field import lacks actual drawable mesh".into());}
                world.entity_mut(r.root).insert(Visibility::Inherited);r.prepared=true;
            }
        }Ok(())
    }
}
