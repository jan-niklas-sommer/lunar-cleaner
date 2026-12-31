//! Native E268 robot yard. Exactly the already-paid GlobalAutomation rows,
//! original imported geometry, current real scene and one owner frame.
//! No new economy, frost raster, second clock or speculative heat receipts.
#[path = "robot_visuals/native_ground.rs"]
mod native_ground;
#[path = "robot_visuals/native_instances.rs"]
mod native_instances;
#[cfg(test)]
#[path = "robot_visuals/native_visual_tests.rs"]
mod native_visual_tests;
#[path = "robot_visuals.rs"]
mod robot_visuals;
use super::*;
use bevy::{
    camera::primitives::Aabb, gltf::GltfAssetLabel, math::Affine3A, mesh::VertexAttributeValues,
    world_serialization::WorldAsset,
};
use global_automation::{MAX_ROUTE_CELLS, MAX_AREA_MISSION_CAPS, area_mission_request, split_area_mission_request, Robot, RobotActivity, RobotId, RobotKind, WorkPermit};
use global_session_bridge::{ExternalGroundCause,ExternalGroundRead,TopologyMutationTarget,MutationProgress};
use global_extended_owner::{HdCombinedGuestTerms,GuestHdCombinedTopologyRead,GuestHdCombinedDynamicRead};
use crate::transport::{CombinedDynamicRobotKind,CombinedDynamicRobotActivity,CombinedDynamicRobotRead,
    HdCombinedDynamicFrame,HdCombinedDynamicFrontier,SessionBinding};
use robot_visuals::{Activity, ModelSet, Rig, Signal};
use std::{
    cell::{Cell,RefCell},
    collections::{BTreeMap, BTreeSet},
    sync::{Arc,Mutex},
};
use thaw::FrostCell;
use preview_world_support::NormalHomebasePlan;
use crate::global_extended_checkpoint::station::StationBounds;
use std::path::Path;
pub(super) use crate::global_extended_checkpoint::robot_contact_plane::{self as contact_plane,VerifiedRobotTrackSource};
use contact_plane::{FrozenRobotTrackProfile,ImportedRobotHull,MatchedOriginalTracks,RobotContactPlane,RobotSupportEnvelope,RobotSupportTerms,ShoeBounds};

const MAX_ROBOTS:usize=64;
const YARD_M:f64=48.;
const READY_M:f64=40.;
const MAX_BLOCKERS:usize=4096;
const MAX_VERTICES:usize=400_000;
const SWEEP_STEP_M:f64=0.25;
const BODY_PAD:f64=0.08;

#[derive(Clone,Copy,Debug,PartialEq)]
struct SelectedTracks{terms:RobotSupportTerms,source:MatchedOriginalTracks}
#[derive(Clone,Copy,Debug,PartialEq)]
struct Shape{radius:f64,height:f64,effect:Vec3,tracks:Option<SelectedTracks>}
#[derive(Default)]
struct OriginalDependencies{meshes:BTreeSet<AssetId<Mesh>>,materials:BTreeSet<AssetId<StandardMaterial>>}
// The original GLB is still the exact measured yard/save/contact contract.
// Only the new presentation set is instantiated; no duplicate chassis.
struct Model {
    asset: Handle<WorldAsset>,
    shape: Option<Shape>,
    sources: OriginalDependencies,
    visuals: ModelSet,
}
impl Model{
    fn original_current(&self,server:&AssetServer,scenes:&Assets<WorldAsset>,meshes:&Assets<Mesh>,materials:&Assets<StandardMaterial>)->bool{
        server.is_loaded_with_dependencies(self.asset.id())&&scenes.get(&self.asset).is_some()
            &&self.sources.meshes.iter().all(|id|meshes.get(*id).is_some())
            &&self.sources.materials.iter().all(|id|materials.get(*id).is_some())
    }
}
/// Shared only immutable deterministic vegetation rows for the current
/// actual terrain/layout. No regenerated cell vegetation per drive substep.
/// Replacing either authoritative Arc clears the entire diagnostic cache.
#[derive(Default)]
struct SeededCache{terrain:Option<Arc<ForestTerrain>>,layout:Option<Arc<ForestLayout>>,
    cells:BTreeMap<layout::NodeId,Vec<layout::VegetationAnchor>>}
#[derive(Resource)]
pub(super) struct RobotModels{small:Model,large:Model,seeded:Mutex<SeededCache>,selected:Option<VerifiedRobotTrackSource>,selected_invalid:bool}
impl RobotModels{
    pub(super) fn load(server: &AssetServer) -> Self {
        let model = |path: &'static str, large| Model {
            asset: server.load(GltfAssetLabel::Scene(0).from_asset(path)),
            shape: None,
            sources: OriginalDependencies::default(),
            visuals: ModelSet::load(server, large),
        };
        Self {
            small: model("models/bots/kleiner_roboter.glb", false),
            large: model("models/bots/grosser_roboter.glb", true),
            seeded: Mutex::default(),
            selected: None,
            selected_invalid: false,
        }
    }
    /// Selected V7 contact always comes from the two verified originals.
    /// The articulated models are visual children only.
    pub(super) fn load_selected(server:&AssetServer,asset_root:&Path,source:VerifiedRobotTrackSource)->Result<Self,String>{
        if !source.matches_root(asset_root)||!source.current(){return Err("verified original robot sources changed".into());}
        let mut out=Self::load(server);out.selected=Some(source);Ok(out)
    }
    pub(super) fn selected_source(&self)->Option<&VerifiedRobotTrackSource>{self.selected.as_ref().filter(|_|!self.selected_invalid)}
    /// A selected invalid bank cannot masquerade as an unselected legacy bank.
    /// Matching selected support requires BOTH actual original imports ready.
    pub(super) fn matches_support_profile(world:&World,expected:Option<&FrozenRobotTrackProfile>)->bool{
        let bank=world.get_resource::<Self>();match expected{
            None=>bank.is_none_or(|b|b.selected.is_none()),
            Some(expected)=>bank.and_then(Self::selected_source).is_some_and(|s|s.profile()==expected)&&Self::ready(world),
        }
    }
    fn model(&self,kind:RobotKind)->&Model{match kind{RobotKind::Small=>&self.small,RobotKind::Large=>&self.large}}
    fn entry<'a>(&'a self,world:&World,kind:RobotKind)->Option<(&'a Model,Shape)>{
        let m=self.model(kind);
        if self.selected_invalid{return None;}
        if !world.resource::<AssetServer>().is_loaded_with_dependencies(m.asset.id())||world.resource::<Assets<WorldAsset>>().get(&m.asset).is_none(){return None;}
        if !m.visuals.ready(world){return None;}
        Some((m,m.shape?))
    }
    pub(super) fn ready(world:&World)->bool{world.get_resource::<Self>().is_some_and(|s|
        [RobotKind::Small,RobotKind::Large].into_iter().all(|k|s.entry(world,k).is_some()))}
    fn invalidate_selected(&mut self){
        if self.selected.is_none(){return;}
        self.selected_invalid=true;
        self.small.shape=None;self.large.shape=None;
    }
    /// A runtime source edit is not equivalent to the pinned original even
    /// when its file stamp has remained unchanged. Retain the exact read IDs
    /// so a removed asset is recognised even after its path mapping vanished.
    pub(super) fn watch_sources(mut bank:ResMut<Self>,server:Res<AssetServer>,
        mut worlds:MessageReader<AssetEvent<WorldAsset>>,mut meshes:MessageReader<AssetEvent<Mesh>>,
        mut materials:MessageReader<AssetEvent<StandardMaterial>>){
        if bank.selected.is_none()||bank.selected_invalid{return;}
        let pins=[RobotKind::Small,RobotKind::Large].map(contact_plane::original_robot_pin);
        let mut changed=false;
        for ev in worlds.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=bank.small.asset.id()==id||bank.large.asset.id()==id
                ||pins.iter().any(|p|native_homebase::roof_asset_path(&server,id,p.path,|l|l=="Scene0"));}
        for ev in meshes.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=bank.small.sources.meshes.contains(&id)||bank.large.sources.meshes.contains(&id)
                ||pins.iter().any(|p|native_homebase::roof_asset_path(&server,id,p.path,|l|l.starts_with("Mesh")&&l.contains("/Primitive")));}
        for ev in materials.read(){let id=match *ev{AssetEvent::Modified{id}|AssetEvent::Removed{id}=>id,_=>continue};
            changed|=bank.small.sources.materials.contains(&id)||bank.large.sources.materials.contains(&id)
                ||pins.iter().any(|p|native_homebase::roof_asset_path(&server,id,p.path,|l|l.starts_with("Material")&&l.ends_with("/std")));}
        if changed{bank.invalidate_selected();}
    }
    pub(super) fn refresh(world:&mut World){
        if !world.contains_resource::<Self>(){return;}
        let invalid=world.resource_scope(|w,mut models:Mut<Self>|{
            let server=w.resource::<AssetServer>();let scenes=w.resource::<Assets<WorldAsset>>();let meshes=w.resource::<Assets<Mesh>>();
            let materials=w.get_resource::<Assets<StandardMaterial>>();let m=&mut *models;
            if m.selected.as_ref().is_some_and(|s|!s.current()){
                m.invalidate_selected();
            }
            if m.selected_invalid{return true;}
            let selected=m.selected.as_ref();let mut failed=false;
            for (model,kind) in [(&mut m.small,RobotKind::Small),(&mut m.large,RobotKind::Large)]{
                if selected.is_some()&&model.shape.is_some()&&!materials.is_some_and(|materials|model.original_current(server,scenes,meshes,materials)){failed=true;break;}
                if model.shape.is_none()&&server.is_loaded_with_dependencies(model.asset.id()){
                    let pin=contact_plane::original_robot_pin(kind);
                    if selected.is_some()&&!native_homebase::roof_asset_path(server,model.asset.id(),pin.path,|l|l=="Scene0"){failed=true;break;}
                    if let Some(scene)=scenes.get(&model.asset){
                        let mut sources=OriginalDependencies::default();
                        model.shape=source_shape(scene,meshes,materials,kind,selected,server,&mut sources);
                        // Dependencies are ready. A failed immutable selected
                        // import is not cured by rescanning the mesh each frame.
                        if selected.is_some()&&model.shape.is_none(){failed=true;break;}
                        model.sources=sources;
                    }
                }
            }
            if failed{m.invalidate_selected();}
            m.selected_invalid
        });
        if invalid&&world.contains_resource::<RobotPresentation>(){
            // Revoke the current physical/read/audio witness before the next
            // owner frame, even when normal paid presentation sync is gated.
            // Keep canonical paid rows and conservative unknown occupancy.
            world.resource_scope(|w,mut presentation:Mut<RobotPresentation>|presentation.invalidate_selected(w));
        }
    }
}
fn local_pose(w:&World,mut e:Entity)->Option<Affine3A>{
    let mut mat=Affine3A::IDENTITY;
    for _ in 0..32{
        if w.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        if let Some(t)=w.get::<Transform>(e){mat=t.compute_affine()*mat;}
        match w.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return Some(mat)}
    }None
}
fn source_shape(scene:&WorldAsset,meshes:&Assets<Mesh>,materials:Option<&Assets<StandardMaterial>>,kind:RobotKind,selected:Option<&VerifiedRobotTrackSource>,server:&AssetServer,sources:&mut OriginalDependencies)->Option<Shape>{
    let w=&scene.world;let mut names=w.try_query::<(Entity,&Name)>()?;
    let mut anchor=|name:&str|{
        let mut rows=names.iter(w).filter(|(_,n)|n.as_str()==name).map(|(e,_)|e);
        let e=rows.next()?;if rows.next().is_some(){return None;}
        Some(local_pose(w,e)?.transform_point3(Vec3::ZERO))
    };
    let ground=anchor("Ground")?;let effect=anchor("Effect")?;
    if !ground.is_finite()||ground.length()>0.001||!effect.is_finite()||effect.z>=0.0{return None;}
    let pivot_count=names.iter(w).filter(|(_,n)|n.as_str().starts_with("NozzlePivot")).count();
    let wheel_count=names.iter(w).filter(|(_,n)|n.as_str().starts_with("WheelSpin_")).count();
    if wheel_count!=6||pivot_count!=match kind{RobotKind::Small=>1,RobotKind::Large=>3}{return None;}
    let mut query=w.try_query::<(Entity,&Mesh3d,&MeshMaterial3d<StandardMaterial>)>()?;
    let (mut radius,mut min_y,mut max_y,mut count)=(0f64,f32::INFINITY,f32::NEG_INFINITY,0usize);
    let mut shoes=Vec::new();let mut shoe_meshes=BTreeSet::new();let pin=contact_plane::original_robot_pin(kind);
    for (e,m,material) in query.iter(w){
        let Some(pose)=local_pose(w,e) else{continue;};
        let shoe=if selected.is_some(){
            if !native_homebase::roof_asset_path(server,m.0.id(),pin.path,|l|l.starts_with("Mesh")&&l.contains("/Primitive"))
                ||!native_homebase::roof_asset_path(server,material.0.id(),pin.path,|l|l.starts_with("Material")&&l.ends_with("/std"))
                ||materials.is_none_or(|a|a.get(&material.0).is_none()){return None;}
            sources.meshes.insert(m.0.id());sources.materials.insert(material.0.id());
            let parent=w.get::<ChildOf>(e)?.parent();
            let name=w.get::<Name>(parent).map(Name::as_str)==Some("Track shoe");
            let label=server.get_path(m.0.id())?;
            let index=[16,17,18,19,20,35,36,37,38,39].into_iter().find(|i|label.label().is_some_and(|l|l==format!("Mesh{i}/Primitive0")));
            if name!=index.is_some(){return None;}
            if let Some(i)=index{if !shoe_meshes.insert(i){return None;}}
            name
        }else{false};
        let mesh=meshes.get(&m.0)?;
        let Ok(VertexAttributeValues::Float32x3(vertices))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION) else{return None;};
        count=count.checked_add(vertices.len())?;if count>MAX_VERTICES{return None;}
        let (mut lo,mut hi)=(DVec3::splat(f64::INFINITY),DVec3::splat(f64::NEG_INFINITY));
        for p in vertices{
            let p=pose.transform_point3(Vec3::from_array(*p));if !p.is_finite(){return None;}
            radius=radius.max(f64::from(Vec2::new(p.x,p.z).length()));min_y=min_y.min(p.y);max_y=max_y.max(p.y);
            if shoe{lo=lo.min(p.as_dvec3());hi=hi.max(p.as_dvec3());}
        }
        if shoe{if shoes.len()>=10{return None;}shoes.push(ShoeBounds{min:lo,max:hi});}
    }
    // Real original Ground contact, no primitive fallback or arbitrary scale.
    if count==0||!(0.1..=5.).contains(&radius)||!(-0.15..=0.1).contains(&min_y)||!(0.15..=5.).contains(&max_y)
        ||f64::from(Vec2::new(effect.x,effect.z).length())>radius+0.15{return None;}
    let tracks=if let Some(source)=selected{
        let hull=ImportedRobotHull{horizontal_radius_m:radius,bottom_m:f64::from(min_y),top_m:f64::from(max_y)};
        let source_shape=MatchedOriginalTracks::match_imported(kind,pin.path,pin.blob,pin.bytes,shoes.try_into().ok()?,hull).ok()?;
        Some(SelectedTracks{terms:source.terms().terms(kind),source:source_shape})
    }else{None};
    Some(Shape{radius:radius+BODY_PAD,height:f64::from(max_y)+BODY_PAD,effect,tracks})
}
fn shape(world:&World,kind:RobotKind)->Option<Shape>{world.get_resource::<RobotModels>()?.entry(world,kind).map(|(_,s)|s)}
fn distance_at_radius_m(a:DVec3,b:DVec3,radius_m:f64)->f64{
    global_supply::surface_distance(a,b,radius_m).unwrap_or(f64::INFINITY)
}
// The historical isolated native_capture fixture constructs the old exact
// 2000m terrain itself. Keep its explicit proof helper; production always
// passes the actual immutable geometry above.
#[cfg(test)]
fn distance_m(a:DVec3,b:DVec3)->f64{distance_at_radius_m(a,b,RADIUS)}
fn robot_frost_matches(terrain:&terrain::ForestTerrain,frost:&FrostSurface)->bool{
    let selected=terrain.selected_planet_recipe();
    frost.radius_m().to_bits()==terrain.radius_m().to_bits()
        &&frost.face_resolution()==selected.map_or(thaw::FINE_FACE_RESOLUTION,|p|p.face_resolution)
        &&(selected.is_none()||frost.is_compact())
}
fn earth(view:&WorldView,direction:DVec3)->Option<DVec3>{
    let s=view.terrain.sample(direction.try_normalize()?)?;
    (s.water==terrain::WaterKind::Dry).then(||s.ground_position())
}
fn radial_frame(ground:DVec3)->Option<LocalFrame>{LocalFrame::from_radial(ground,ground.try_normalize()?).ok()}
fn headed_frame(ground:DVec3,heading:DVec3)->Option<LocalFrame>{
    let up=ground.try_normalize()?;let forward=(heading-up*heading.dot(up)).try_normalize()?;
    let back=-forward;let right=up.cross(back).try_normalize()?;
    LocalFrame::from_axes(ground,right,up,back).ok()
}
fn initial_heading(ground:DVec3)->Option<DVec3>{let f=radial_frame(ground)?;(-(f.local_to_body(DVec3::Z)-f.origin_body())).try_normalize()}
fn selected_plane(world:&World,ground:DVec3,heading:DVec3,shape:Shape,frost:Option<&FrostSurface>,live:bool)->Option<RobotContactPlane>{
    let t=shape.tracks?;let view=world.get_resource::<WorldView>()?;
    if live&&frost.is_none()||frost.is_some_and(|f|!robot_frost_matches(&view.terrain,f)){return None;}
    contact_plane::fit_original_robot_contact_checked(&view.terrain,frost,ground,heading,t.terms,&t.source,SNOW_M,|p|{
        !live||(!view.support.blocked(p)&&p.try_normalize().is_some_and(|d|view.support.support_radius(&view.terrain,d).is_some_and(|h|(h-p.length()).abs()<=0.025)))
    })
}
fn yard_pose(world:&World,home:DVec3,ground:DVec3,radius:f64,live:bool)->bool{
    let Some(view)=world.get_resource::<WorldView>() else{return false;};
    let Some(dir)=ground.try_normalize() else{return false;};
    view.layout.matches_terrain(&view.terrain)&&distance_at_radius_m(home,dir,view.terrain.radius_m())+radius<=YARD_M
        &&view.layout.village_near(dir,radius+0.3).is_none()
        &&native_gas::NativeGasSites::clear_of_reserved(world,ground,radius)
        &&earth(view,dir).is_some_and(|p|p.distance(ground)<=0.035)
        &&(!live||view.center.is_some_and(|c|distance_at_radius_m(c,dir,view.terrain.radius_m())+radius+1.<=READY_M))
}
fn base_pose(world:&World,home:DVec3,ground:DVec3,shape:Shape,live:bool)->bool{
    if shape.tracks.is_some(){return false;} // no legacy flat substitute for selected original tracks
    let Some(view)=world.get_resource::<WorldView>() else{return false;};
    let Some(dir)=ground.try_normalize() else{return false;};
    if !view.layout.matches_terrain(&view.terrain)||distance_at_radius_m(home,dir,view.terrain.radius_m())+shape.radius>YARD_M
        ||view.layout.village_near(dir,shape.radius+0.3).is_some()
        ||!native_gas::NativeGasSites::clear_of_reserved(world,ground,shape.radius)
        ||earth(view,dir).is_none_or(|p|p.distance(ground)>0.035){return false;}
    let Some(frame)=radial_frame(ground) else{return false;};
    if live{
        let Some(center)=view.center else{return false;};
        if distance_at_radius_m(center,dir,view.terrain.radius_m())+shape.radius+1.>READY_M{return false;}
    }
    // Whole chassis contact envelope conservatively sampled at bounded
    // support witnesses. Actual local support must be bare terrain, not a
    // cabin/platform hit. Snow is a shallow surface layer, never a new floor.
    for r in [0.,shape.radius*0.5,shape.radius]{
        for i in 0..8{
            let a=i as f64*std::f64::consts::TAU/8.;
            let Some(d)=frame.local_to_body(DVec3::new(r*a.cos(),0.,r*a.sin())).try_normalize() else{return false;};
            let Some(p)=earth(view,d) else{return false;};
            if frame.body_to_local(p).y.abs()>0.10||live&&(view.support.blocked(p)
                ||view.support.support_radius(&view.terrain,d).is_none_or(|h|(h-p.length()).abs()>0.025)){return false;}
        }
    }
    true
}
fn seeded_clear(world:&World,ground:DVec3,radius:f64)->bool{
    let Some(view)=world.get_resource::<WorldView>() else{return false;};let Some(frame)=radial_frame(ground) else{return false;};
    let mut cells=BTreeSet::new();
    for x in [-16.,-8.,0.,8.,16.]{for z in [-16.,-8.,0.,8.,16.]{
        let Some(id)=view.layout.cell_for(frame.local_to_body(DVec3::new(x,0.,z)).normalize()) else{return false;};cells.insert(id);
    }}
    let Some(dir)=ground.try_normalize() else{return false;};
    let Some(bank)=world.get_resource::<RobotModels>() else{return false;};
    let Ok(mut cache)=bank.seeded.lock() else{return false;};
    if cache.terrain.as_ref().is_none_or(|a|!Arc::ptr_eq(a,&view.terrain))
        ||cache.layout.as_ref().is_none_or(|a|!Arc::ptr_eq(a,&view.layout)){
        *cache=SeededCache{terrain:Some(view.terrain.clone()),layout:Some(view.layout.clone()),cells:BTreeMap::new()};
    }
    for id in cells{
        if !cache.cells.contains_key(&id){
            if cache.cells.len()>=256{return false;} // bounded local yard only
            cache.cells.insert(id,view.layout.vegetation_for_cell(&view.terrain,id));
        }
        for a in &cache.cells[&id]{
            let margin=match a.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,VegetationKind::Deadwood|VegetationKind::AridRock=>2.8,_=>1.5};
            if distance_at_radius_m(dir,a.direction,view.terrain.radius_m())<radius+margin*a.scale_hint{return false;}
        }
    }true
}
#[derive(Component,Clone,Copy)]
struct RobotResident(RobotId);
fn robot_entity(world:&World,mut e:Entity)->Option<RobotId>{
    for _ in 0..32{if let Some(row)=world.get::<RobotResident>(e){return Some(row.0);}
        e=world.get::<ChildOf>(e)?.parent();}None
}
#[derive(Clone,Copy)]
struct Blocker{center:DVec3,radius:f64}
fn blockers(world:&World,home:DVec3)->Option<Vec<Blocker>>{
    let pilot=world.get_resource::<Pilot>()?;
    let radius_m=world.get_resource::<WorldView>()?.terrain.radius_m();
    let mut q=world.try_query::<(Entity,&GlobalTransform,&Mesh3d,&SceneContactTag,Option<&InheritedVisibility>,Option<&Aabb>)>()?;
    let mut rows=Vec::new();
    for (entity,tr,_,tag,visible,aabb) in q.iter(world){
        if !matches!(tag,SceneContactTag::SolidBlocker)||visible.is_some_and(|v|!v.get())||robot_entity(world,entity).is_some(){continue;}
        let origin=pilot.frame.local_to_body(tr.translation().as_dvec3());
        if distance_at_radius_m(home,origin.normalize(),radius_m)>YARD_M+30.{continue;}
        let a=aabb?;let c=Vec3::from(a.center);let h=Vec3::from(a.half_extents);
        let center=pilot.frame.local_to_body(tr.transform_point(c).as_dvec3());
        let mut r=0f64;
        for i in 0..8{
            let p=c+Vec3::new(if i&1!=0{h.x}else{-h.x},if i&2!=0{h.y}else{-h.y},if i&4!=0{h.z}else{-h.z});
            let x=pilot.frame.local_to_body(tr.transform_point(p).as_dvec3());r=r.max(center.distance(x));
        }
        if !center.is_finite()||!r.is_finite(){return None;}
        rows.push(Blocker{center,radius:r});if rows.len()>MAX_BLOCKERS{return None;}
    }Some(rows)
}
fn clear_static(world:&World,home:DVec3,p:Position,blockers:&[Blocker])->bool{
    let Some(radius)=p.radius()else{return false;};
    let supported=if p.shape.tracks.is_some(){yard_pose(world,home,p.ground,radius,true)}else{base_pose(world,home,p.ground,p.shape,true)};
    if !supported||!seeded_clear(world,p.ground,radius)
        ||world.get_resource::<native_industry_scene::IndustryPresentation>().is_some_and(|v|v.blocks_ground(p.ground,radius)){return false;}
    let Some((c,r))=p.blocker_sphere()else{return false;};
    blockers.iter().all(|b|c.distance(b.center)>=r+b.radius)
}
fn clear_pair(a:DVec3,ar:f64,b:DVec3,br:f64,radius_m:f64)->bool{
    global_supply::surface_distance(a,b,radius_m).is_some_and(|d|d>=ar+br)
}
/// Conservative spherical body broadphase. Each paid robot is represented by
/// its normalized centre on the same planet radius as clear_pair(). Chord
/// distance is never larger than arc distance: querying a padded Cartesian
/// cube of candidate radius + largest occupied radius cannot omit an
/// intersecting pair. The final predicate below is still the exact old arc
/// test, including tangent equality. This index owns no gameplay state.
const ROBOT_BODY_CELL_M:f64=8.;
#[derive(Default)]
struct RobotBodyIndex{
    bins:BTreeMap<[i32;3],BTreeSet<RobotId>>,
    keys:BTreeMap<RobotId,[i32;3]>,
    max_radius:f64,
}
impl RobotBodyIndex{
    fn center(ground:DVec3,world_radius_m:f64)->Option<DVec3>{
        if !world_radius_m.is_finite()||world_radius_m<=0.{return None;}
        let p=ground.try_normalize()?*world_radius_m;
        p.is_finite().then_some(p)
    }
    fn key(p:DVec3)->Option<[i32;3]>{
        let q=(p/ROBOT_BODY_CELL_M).floor();
        if !q.is_finite()||q.abs().max_element()>=f64::from(i32::MAX)-2.{return None;}
        Some(q.to_array().map(|x|x as i32))
    }
    fn insert_body(&mut self,id:RobotId,ground:DVec3,radius:f64,world_radius_m:f64)->Option<()>{
        if !radius.is_finite()||radius<=0.{return None;}
        let key=Self::key(Self::center(ground,world_radius_m)?)?;
        if let Some(old)=self.keys.insert(id,key){
            if old!=key{
                let set=self.bins.get_mut(&old)?;
                if !set.remove(&id){return None;}
                if set.is_empty(){self.bins.remove(&old);}
            }
        }
        self.bins.entry(key).or_default().insert(id);
        // Never shrink within a bounded scene, even after a tilted body
        // changes its real radius. Overestimation adds narrowphase only.
        self.max_radius=self.max_radius.max(radius);
        Some(())
    }
    fn from_positions(positions:&BTreeMap<RobotId,Position>,world_radius_m:f64)->Option<Self>{
        let mut out=Self::default();
        for (&id,p) in positions{
            if p.world_radius_m.to_bits()!=world_radius_m.to_bits(){return None;}
            out.insert_body(id,p.ground,p.radius()?,world_radius_m)?;
        }
        Some(out)
    }
    fn visit(&self,ground:DVec3,radius:f64,world_radius_m:f64,
        mut exact:impl FnMut(RobotId)->bool)->Option<bool>{
        if !radius.is_finite()||radius<=0.{return None;}
        let p=Self::center(ground,world_radius_m)?;
        // Conservative floating-point slack at cube boundaries ONLY; never
        // applied to the actual collision predicate.
        let extent=radius+self.max_radius+world_radius_m.max(1.)*1e-9;
        let lo=Self::key(p-DVec3::splat(extent))?;
        let hi=Self::key(p+DVec3::splat(extent))?;
        if (0..3).any(|axis|i64::from(hi[axis])-i64::from(lo[axis])>16){return None;}
        for x in lo[0]..=hi[0]{for y in lo[1]..=hi[1]{for z in lo[2]..=hi[2]{
            if let Some(rows)=self.bins.get(&[x,y,z]){
                for &id in rows{if !exact(id){return Some(false);}}
            }
        }}}
        Some(true)
    }
}

#[derive(Clone,Copy)]
struct Position{kind:RobotKind,ground:DVec3,shape:Shape,heading:DVec3,plane:Option<RobotContactPlane>,ready:bool,
    world_radius_m:f64,world_raster:u32,selected_compact:bool}
impl Position{
    // Selected placement cannot exist without its actual current source
    // plane. None only means the unchanged historical radial model.
    fn at(world:&World,kind:RobotKind,ground:DVec3,shape:Shape,heading:DVec3,frost:Option<&FrostSurface>,live:bool,ready:bool)->Option<Self>{
        let view=world.get_resource::<WorldView>()?;
        let selected=view.terrain.selected_planet_recipe();
        if frost.is_some_and(|f|!robot_frost_matches(&view.terrain,f)){return None;}
        let world_radius_m=view.terrain.radius_m();
        let world_raster=selected.map_or(thaw::FINE_FACE_RESOLUTION,|p|p.face_resolution);
        let selected_compact=selected.is_some();
        let plane=if shape.tracks.is_some(){Some(selected_plane(world,ground,heading,shape,frost,live)?)}else{None};
        Some(Self{kind,ground,shape,heading,plane,ready,world_radius_m,world_raster,selected_compact})
    }
    fn radius(self)->Option<f64>{if self.shape.tracks.is_some(){Some(self.plane?.envelope.radius_m)}else{Some(self.shape.radius)}}
    fn occupied(self)->Option<RobotSupportEnvelope>{
        if self.shape.tracks.is_some(){Some(self.plane?.envelope)}else{Some(RobotSupportEnvelope{radius_m:self.shape.radius,bottom_m:-0.15-BODY_PAD,top_m:self.shape.height+SNOW_M})}
    }
    fn matches_frost(self,frost:&FrostSurface)->bool{
        self.world_radius_m.to_bits()==frost.radius_m().to_bits()&&self.world_raster==frost.face_resolution()
            &&(!self.selected_compact||frost.is_compact())
    }
    fn render_frame(self,frost:&FrostSurface)->Option<LocalFrame>{
        if !self.matches_frost(frost){return None;}
        if self.shape.tracks.is_some(){return Some(self.plane?.frame);}
        let up=self.ground.try_normalize()?;let depth=SNOW_M*f64::from(frost.frost_at(up)?)/255.;
        headed_frame(self.ground+up*depth,self.heading).or_else(||radial_frame(self.ground+up*depth))
    }
    // Both the existing contact query and the visual ray use the
    // authoritative envelope of this position, including selected tilt.
    fn heat_reach(self) -> Option<f64> {
        let height = if self.shape.tracks.is_some() {
            self.occupied()?.top_m.max(self.shape.height)
        } else {
            self.shape.height
        };
        Some(height + SNOW_M)
    }
    fn blocker_sphere(self)->Option<(DVec3,f64)>{
        if self.shape.tracks.is_none(){return Some((self.ground+self.ground.normalize()*self.shape.height*0.5,(self.shape.radius*self.shape.radius+self.shape.height*self.shape.height*0.25).sqrt()));}
        let e=self.occupied()?;let half=(e.top_m-e.bottom_m)*0.5;
        Some((self.ground+self.ground.try_normalize()?*(e.bottom_m+half),(e.radius_m*e.radius_m+half*half).sqrt()))
    }
}
struct Resident {
    root: Entity,
    position: Position,
    prepared: bool,
    moved: bool,
    rig: Rig,
    stand: native_ground::Stand,
    correction: Transform,
    pending: Option<(LocalFrame, Signal)>,
}

impl Resident {
    // Drop the queued PostUpdate as well as the current physical witness.
    // Keep ownership and the unknown/occupied envelope until revalidated.
    fn revoke(&mut self, world: &mut World) {
        self.pending = None;
        self.position.ready = false;
        self.position.plane = None;
        self.moved = false;
        for entity in std::iter::once(self.root).chain(self.rig.roots) {
            if let Some(mut visibility) = world.get_mut::<Visibility>(entity) {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

impl From<RobotActivity> for Activity {
    fn from(a: RobotActivity) -> Self {
        match a {
            RobotActivity::Idle => Self::Idle,
            RobotActivity::Paused => Self::Paused,
            RobotActivity::WaitingSupply => Self::WaitingSupply,
            RobotActivity::Blocked => Self::Blocked,
            RobotActivity::Travelling => Self::Travelling,
            RobotActivity::Working => Self::Working,
            RobotActivity::Complete => Self::Complete,
        }
    }
}
/// Immutable view input; never a Robot/job/ledger. None heading retains the
/// exact existing actual local renderer; an observed row supplies the Host's
/// real explicit orientation rather than deriving it from skipped packets.
#[derive(Clone,Copy)]
struct RobotRenderRow{id:RobotId,kind:RobotKind,ground:DVec3,activity:RobotActivity,confirmed_m2:f64,observed:Option<(DVec3,bool)>}
fn native_dynamic_kind(k:CombinedDynamicRobotKind)->RobotKind{match k{CombinedDynamicRobotKind::Small=>RobotKind::Small,CombinedDynamicRobotKind::Large=>RobotKind::Large}}
fn wire_dynamic_kind(k:RobotKind)->CombinedDynamicRobotKind{match k{RobotKind::Small=>CombinedDynamicRobotKind::Small,RobotKind::Large=>CombinedDynamicRobotKind::Large}}
fn native_dynamic_activity(a:CombinedDynamicRobotActivity)->RobotActivity{match a{
    CombinedDynamicRobotActivity::Idle=>RobotActivity::Idle,CombinedDynamicRobotActivity::Paused=>RobotActivity::Paused,CombinedDynamicRobotActivity::WaitingSupply=>RobotActivity::WaitingSupply,
    CombinedDynamicRobotActivity::Blocked=>RobotActivity::Blocked,CombinedDynamicRobotActivity::Travelling=>RobotActivity::Travelling,
    CombinedDynamicRobotActivity::Working=>RobotActivity::Working,CombinedDynamicRobotActivity::Complete=>RobotActivity::Complete}}
fn wire_dynamic_activity(a:RobotActivity)->CombinedDynamicRobotActivity{match a{
    RobotActivity::Idle=>CombinedDynamicRobotActivity::Idle,RobotActivity::Paused=>CombinedDynamicRobotActivity::Paused,RobotActivity::WaitingSupply=>CombinedDynamicRobotActivity::WaitingSupply,
    RobotActivity::Blocked=>CombinedDynamicRobotActivity::Blocked,RobotActivity::Travelling=>CombinedDynamicRobotActivity::Travelling,
    RobotActivity::Working=>CombinedDynamicRobotActivity::Working,RobotActivity::Complete=>CombinedDynamicRobotActivity::Complete}}
struct GuestRobotScope{binding:SessionBinding,lease:Arc<()>,frontier:HdCombinedDynamicFrontier,blocked_through:Option<u64>}
impl GuestRobotScope{
    fn same_lease(&self,read:&HdCombinedDynamicFrame,lease:&Arc<()>)->bool{
        self.binding==read.binding()&&self.frontier.challenge==read.frontier().challenge&&Arc::ptr_eq(&self.lease,lease)
    }
}
/// Accept only the actual typed authenticated candidate owned by the current
/// selected V17 Guest read, independently match the static roster and real
/// current Frost/clock, not an arbitrary frame constructed by native code.
fn current_combined_guest_read<'a>(world:&World,bridge:&GlobalSessionBridge,terms:&HdCombinedGuestTerms,
    static_read:&'a GuestHdCombinedTopologyRead,dynamic:&'a GuestHdCombinedDynamicRead)->Option<(&'a HdCombinedDynamicFrame,&'a Arc<()>)>{
    if bridge.role()!=SessionRole::Guest||bridge.fault().is_some()||bridge.hd_combined_network_terms().is_none()
        ||bridge.extended_world_identity()!=Some(terms.world())||!RobotModels::matches_support_profile(world,Some(terms.robot_track_profile())){return None;}
    let candidate=static_read.candidate(bridge)?;
    let read=dynamic.candidate(bridge,static_read).or_else(||dynamic.initial_candidate(bridge,static_read))?;
    let f=read.frontier();let roster=candidate.structural().robots();
    if read.binding()!=candidate.binding()||f.challenge!=candidate.challenge()||bridge.source_sequence()!=Some(f.source)
        ||bridge.confirmed_world_time()!=Some(read.clock())||read.robots().len()!=roster.len()
        ||read.robots().iter().zip(roster).any(|(r,(id,kind))|{
            let profile=terms.industry_settings().robots.profile(*kind);
            let max=profile.breite_m*profile.tempo_m_pro_s*global_automation::MAX_TICK_S;
            r.id!=id.0||native_dynamic_kind(r.kind)!=*kind||!r.confirmed_m2.is_finite()||r.confirmed_m2<0.
                ||r.confirmed_m2>max+(max*1e-10).max(1e-10)
                ||(r.confirmed_m2>0.)!=(native_dynamic_activity(r.activity)==RobotActivity::Working)
        })||read.jetpack().is_some_and(|pack|pack.reserve_s>terms.jetpack_profile().reserve_capacity_s()){return None;}
    Some((read,candidate.lease()))
}
fn dynamic_robot_chart_current(world:&World,frame:LocalFrame)->bool{
    world.get_resource::<Pilot>().zip(world.get_resource::<WorldView>()).is_some_and(|(p,v)|p.frame==frame&&v.center==Some(p.dir))
        &&world.get_resource::<GlobalStreamRender>().is_some_and(|s|s.observers_ready())
}
#[derive(Resource)]
pub(super) struct RobotPresentation {
    rows: BTreeMap<RobotId, Resident>,
    ground: native_ground::Cache,
    guest_scope:Option<GuestRobotScope>,
}
/// Installed once by the existing industry startup's init_resource call.
/// The owner advances *before* globe streaming in Update. Resolve support
/// and exact jet lengths only after the new visible snow has been published
/// and before Bevy propagates transforms and visibility for this same frame.
impl FromWorld for RobotPresentation {
    fn from_world(world: &mut World) -> Self {
        world.init_resource::<RobotSurfacePass>();
        Self::empty()
    }
}

#[derive(Resource)]
struct RobotSurfacePass;

impl FromWorld for RobotSurfacePass {
    fn from_world(world: &mut World) -> Self {
        use bevy::camera::visibility::VisibilitySystems;
        use bevy::ecs::schedule::Schedules;
        use bevy::transform::TransformSystems;
        world.resource_mut::<Schedules>().add_systems(
            PostUpdate,
            finish_robot_surface
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        );
        Self
    }
}

fn finish_robot_surface(world: &mut World) {
    if !world
        .get_resource::<RobotPresentation>()
        .is_some_and(RobotPresentation::has_rows)
    {
        return;
    }
    let result = world.resource_scope(|w, mut view: Mut<RobotPresentation>| view.finish(w));
    if let Err(message) = result {
        error_once!("Arbeitsroboter: {message}");
        if let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>() {
            play.fatal_visual = true;
            play.status = format!("Roboter-Darstellung: {message}");
        }
    }
}

/// Only the actual paid resident's currently bound private original rig may
/// reserve its existing fixed LOD interval beside E256's terrain/decor/Fleet
/// fade leases. Hidden far rows still own their range while retained; a
/// detached/reparented/foreign primitive never does.
pub(super) fn owns_robot_range(world:&World,entity:Entity,range:&bevy::camera::visibility::VisibilityRange)->bool{
    let Some(root)=robot_visuals::range_owner_root(world,entity)else{return false;};
    let Some(id)=world.get::<RobotResident>(root)else{return false;};
    world.get_resource::<RobotPresentation>().and_then(|p|p.rows.get(&id.0))
        .is_some_and(|r|r.root==root&&r.prepared&&r.rig.owns_range(world,entity,range,root))
}

impl RobotPresentation {
    fn empty() -> Self {
        Self {
            rows: default(),
            ground: default(),
            guest_scope:None,
        }
    }

    fn finish(&mut self, world: &mut World) -> Result<(), String> {
        self.ground.begin();
        for r in self.rows.values_mut() {
            let Some((pose, signal)) = r.pending.take() else {
                continue;
            };
            if r.position.shape.tracks.is_some() {
                // V7 already placed the paid root on the measured track
                // plane. Never apply the radial visual tilt a second time.
                r.rig.seat(world, Transform::IDENTITY)?;
                r.correction = Transform::IDENTITY;
            } else if signal.visible && let Some(pads) = r.rig.pads() {
                let correction = r
                    .stand
                    .sample(&mut self.ground, world, pose, pads)
                    .unwrap_or(Transform::IDENTITY);
                r.rig.seat(world, correction)?;
                r.correction = correction;
            }
            let seat = r.correction;
            let reach = r.position.heat_reach().ok_or("lost robot support envelope")? as f32;
            r.rig.update_on_surface(world, signal, |world, from, forward| {
                self.ground.beam_distance(
                    world,
                    pose,
                    seat.transform_point(from),
                    seat.rotation * forward,
                    reach,
                )
            })?;
        }
        Ok(())
    }

    fn invalidate_selected(&mut self, world: &mut World) {
        if let Some(scope)=self.guest_scope.as_mut(){scope.blocked_through=Some(scope.frontier.frame.max(scope.blocked_through.unwrap_or(0)));}
        for r in self.rows.values_mut() {
            r.revoke(world);
        }
    }

    /// A dynamic lease/read can disappear after normal propagation. Close
    /// exactly the existing Guest-owned roots and bound mesh/effect leaves
    /// immediately as well, even in that late stage; retain the unknown
    /// physical envelope so absent proof cannot become an empty collision.
    pub(super) fn invalidate_combined_guest(&mut self,world:&mut World){
        if self.guest_scope.is_none(){return;}
        self.invalidate_selected(world);
        for r in self.rows.values(){
            for e in std::iter::once(r.root).chain(r.rig.roots).chain(r.rig.primitives().map(|(_,e)|e)).chain(r.rig.effect_meshes()){
                if let Some(mut visibility)=world.get_mut::<InheritedVisibility>(e){visibility.set_if_neq(InheritedVisibility::HIDDEN);}
            }
        }
    }
    pub(super) fn clear(&mut self, world: &mut World) {
        self.ground = default();self.guest_scope=None;
        for (_, r) in std::mem::take(&mut self.rows) {
            if let Ok(e) = world.get_entity_mut(r.root) {
                e.despawn();
            }
        }
    }
    /// Check the paid pose, selected support and all three rendered LODs.
    /// A far robot can be hidden while remaining a current paid row.
    pub(super) fn combined_rows_current(&self,world:&World,frame:LocalFrame,frost:&FrostSurface,
        robots:&BTreeMap<RobotId,Robot>,deep:bool)->bool{
        if self.guest_scope.is_some()||!RobotModels::ready(world)||self.rows.len()!=robots.len(){return false;}
        robots.iter().all(|(&id,robot)|robot.id==id&&self.current_resident(world,frame,frost,id,robot.kind,robot.ground,None,deep))
    }
    fn current_resident(&self,world:&World,frame:LocalFrame,frost:&FrostSurface,id:RobotId,kind:RobotKind,ground:DVec3,heading:Option<DVec3>,deep:bool)->bool{
        let Some(view)=world.get_resource::<WorldView>()else{return false;};
        let Some(r)=self.rows.get(&id)else{return false;};let Some((model,shape))=world.get_resource::<RobotModels>().and_then(|b|b.entry(world,kind))else{return false;};
        if !robot_frost_matches(&view.terrain,frost)||!r.position.matches_frost(frost){return false;}
        if heading.is_some_and(|h|h.to_array().map(f64::to_bits)!=r.position.heading.to_array().map(f64::to_bits)){return false;}
        let Some(up)=ground.try_normalize()else{return false;};
        let Some(p)=Position::at(world,kind,ground,shape,r.position.heading,Some(frost),false,r.position.ready)else{return false;};
        let Some(pose)=p.render_frame(frost)else{return false;};let Some(radius)=p.radius()else{return false;};
        if shape.tracks.is_some()&&p.plane.map(|s|(s.frame,s.envelope))!=r.position.plane.map(|s|(s.frame,s.envelope)){return false;}
        let expected=global_decor_render::DecorBodyPose::from_frame(pose).transform(frame).compute_affine();
        let visible=view.center.is_some_and(|c|distance_at_radius_m(c,up,view.terrain.radius_m())+radius<=READY_M);
        r.position.kind==kind&&r.position.ground.to_array().map(f64::to_bits)==ground.to_array().map(f64::to_bits)&&r.prepared&&r.position.ready
            &&r.position.shape==shape&&world.get::<RobotResident>(r.root).is_some_and(|q|q.0==id)
            &&(shape.tracks.is_none()||r.correction==Transform::IDENTITY)
            &&native_instances::current(world,r,model,expected,visible,deep)
    }
    /// Existing sole native Host renderer: all actual canonical paid rows
    /// must match their current propagated original track-body proof before
    /// a bounded read can be offered for the same closed owner frame.
    pub(super) fn combined_host_dynamic_rows(&self,world:&World,frame:LocalFrame,frost:&FrostSurface,
        robots:&BTreeMap<RobotId,Robot>,expected:&FrozenRobotTrackProfile,deep:bool)->Option<Vec<CombinedDynamicRobotRead>>{
        if robots.len()>MAX_ROBOTS||!dynamic_robot_chart_current(world,frame)||!RobotModels::matches_support_profile(world,Some(expected))
            ||!self.combined_rows_current(world,frame,frost,robots,deep){return None;}
        robots.iter().map(|(&id,robot)|{let r=self.rows.get(&id)?;
            Some(CombinedDynamicRobotRead{id:id.0,kind:wire_dynamic_kind(robot.kind),activity:wire_dynamic_activity(robot.activity),moved:r.moved,
                ground:robot.ground,heading:r.position.heading,confirmed_m2:robot.last_confirmed_m2})}).collect()
    }
    /// Same existing renderer, no Guest-owned Robot or simulation. Stage
    /// authenticated current immutable rows before propagation; any loss
    /// closes known geometry and prior presentation, never a new ready grant.
    pub(super) fn sync_combined_guest(&mut self,world:&mut World,frame:LocalFrame,bridge:&GlobalSessionBridge,terms:&HdCombinedGuestTerms,
        static_read:&GuestHdCombinedTopologyRead,dynamic:&GuestHdCombinedDynamicRead)->Result<bool,String>{
        let Some((read,lease))=current_combined_guest_read(world,bridge,terms,static_read,dynamic)else{
            self.invalidate_combined_guest(world);return Ok(false);
        };
        let Some(frost)=bridge.surface()else{self.invalidate_combined_guest(world);return Ok(false);};
        if !dynamic_robot_chart_current(world,frame){self.invalidate_combined_guest(world);return Ok(false);}
        if self.guest_scope.as_ref().is_some_and(|s|!s.same_lease(read,lease)){self.clear(world);}
        if self.guest_scope.is_none(){
            if !self.rows.is_empty(){return Err("actual RobotPresentation owner replacement must clear prior roots".into());}
            self.guest_scope=Some(GuestRobotScope{binding:read.binding(),lease:Arc::clone(lease),frontier:read.frontier(),blocked_through:None});
        }
        let scope=self.guest_scope.as_mut().expect("guest scope installed");
        if read.frontier().frame<scope.frontier.frame||read.frontier().frame==scope.frontier.frame&&read.frontier()!=scope.frontier{
            self.invalidate_combined_guest(world);return Err("actual native dynamic robot frontier changed or rolled back".into());
        }
        scope.frontier=read.frontier();
        let suppress=scope.blocked_through.is_some_and(|f|read.frontier().frame<=f);
        let rows:Vec<_>=read.robots().iter().map(|r|RobotRenderRow{id:RobotId(r.id),kind:native_dynamic_kind(r.kind),ground:r.ground,
            activity:native_dynamic_activity(r.activity),confirmed_m2:if suppress{0.}else{r.confirmed_m2},observed:Some((r.heading,r.moved))}).collect();
        if let Err(e)=self.sync_rows(world,frame,frost,&rows){self.invalidate_combined_guest(world);return Err(e);}
        Ok(true) // staged; readiness requires post-propagation proof below
    }
    pub(super) fn combined_guest_rows_current(&self,world:&World,frame:LocalFrame,bridge:&GlobalSessionBridge,terms:&HdCombinedGuestTerms,
        static_read:&GuestHdCombinedTopologyRead,dynamic:&GuestHdCombinedDynamicRead,deep:bool)->bool{
        let Some((read,lease))=current_combined_guest_read(world,bridge,terms,static_read,dynamic)else{return false;};
        let Some(frost)=bridge.surface()else{return false;};
        dynamic_robot_chart_current(world,frame)
            &&self.guest_scope.as_ref().is_some_and(|s|s.same_lease(read,lease)&&s.frontier==read.frontier())
            &&self.rows.len()==read.robots().len()&&read.robots().iter().all(|r|
                self.current_resident(world,frame,frost,RobotId(r.id),native_dynamic_kind(r.kind),r.ground,Some(r.heading),deep))
    }
    /// Actual current paid chassis against the measured original station
    /// sweeps, not an all-robots-exist veto. Same reserved ground clearance
    /// and conservative original hull height used during physical travel.
    pub(super) fn station_safety_clear(&self,plan:&NormalHomebasePlan,safety:&[StationBounds])->bool{
        self.rows.values().all(|r|{
            let Some(e)=r.position.occupied()else{return false;};let radius=e.radius_m+SWEEP_STEP_M*0.5;
            if plan.blocks_unrelated(r.position.ground,radius){return false;}
            let mut foot=plan.base().frame.to_local(r.position.ground);foot.y+=e.bottom_m;
            let height=if r.position.shape.tracks.is_none(){r.position.shape.height+SNOW_M+0.15+2.*BODY_PAD}else{e.top_m-e.bottom_m};
            foot.is_finite()&&safety.iter().all(|s|!s.contains_body(foot,radius,height))
        })
    }
    pub(super) fn ready_for_audio(&self,id:RobotId,actual_ground:DVec3)->bool{
        self.rows.get(&id).is_some_and(|r|r.position.ready&&r.moved&&r.position.ground==actual_ground)
    }
    pub(super) fn blocks_ground(&self,point:DVec3,clearance:f64)->bool{
        self.rows.values().any(|r|r.position.radius().is_none_or(|radius|!clear_pair(point,clearance,r.position.ground,radius,r.position.world_radius_m)))
    }
    pub(super) fn has_rows(&self)->bool{!self.rows.is_empty()}
    /// Conservative three-dimensional occupancy of every actually paid
    /// robot, including an original model still importing. Snow raises
    /// the presented chassis, not its persisted canonical earth anchor.
    pub(super) fn blocks_body(&self,point:DVec3,horizontal_radius:f64,vertical_half:f64)->bool{
        if !point.is_finite()||point.length_squared()<=0.||!horizontal_radius.is_finite()||horizontal_radius<0.
            ||!vertical_half.is_finite()||vertical_half<0.{return true;}
        let h=point.length();
        self.rows.values().any(|r|{
            let Some(e)=r.position.occupied()else{return true;};
            let horizontal=e.radius_m+horizontal_radius;
            if distance_at_radius_m(point,r.position.ground,r.position.world_radius_m)>=horizontal{return false;}
            let base=r.position.ground.length();
            // The import rejects min_y below -0.15; use that conservative
            // authored-ground bound and the same measured top/padding.
            let curve=horizontal*horizontal/r.position.world_radius_m;
            let low=if r.position.shape.tracks.is_none(){base-0.15-BODY_PAD-curve}else{base+e.bottom_m-curve};
            let high=if r.position.shape.tracks.is_none(){base+r.position.shape.height+SNOW_M+curve}else{base+e.top_m+curve};
            h+vertical_half>=low&&h-vertical_half<=high
        })
    }
    /// Cheap UI-only actual availability; an action separately constructs
    /// the complete current physical witness before any purchase/order.
    pub(super) fn control_available(world:&World,play:&NativeSessionPlay,id:RobotId)->bool{
        let b=&play.bridge;
        let local=b.role()==SessionRole::Solo||host_robot_peer_current(play,false).is_some();
        if !local||b.fault().is_some()||play.fatal_visual||!play.history_ready||!play.snow_ready
            ||!b.runtime().movement().grounded()||!RobotModels::ready(world)
            ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return false;}
        let Some(pilot)=world.get_resource::<Pilot>() else{return false;};
        let Some(center)=world.get_resource::<WorldView>().and_then(|v|v.center) else{return false;};
        if play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||b.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp{return false;}
        world.get_resource::<Self>().and_then(|r|r.rows.get(&id)).is_some_and(|r|r.position.ready
            &&distance_at_radius_m(b.runtime().movement().foot_body(),r.position.ground,b.profile().identity().radius_m)<=25.
            &&r.position.radius().is_some_and(|radius|distance_at_radius_m(center,r.position.ground,b.profile().identity().radius_m)+radius+1.<=READY_M))
    }
    pub(super) fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        frost: &FrostSurface,
        robots: &BTreeMap<RobotId, Robot>,
    ) -> Result<(), String> {
        if self.guest_scope.is_some()||robots.len()>MAX_ROBOTS{return Err("robot owner replacement must clear original roots".into());}
        let rows:Vec<_>=robots.iter().map(|(&id,r)|RobotRenderRow{id,kind:r.kind,ground:r.ground,activity:r.activity,
            confirmed_m2:r.last_confirmed_m2,observed:if world.get_resource::<RobotModels>().is_some_and(|m|m.selected.is_some()){
                r.heading_body().map(|heading|{let moved=self.rows.get(&id).is_some_and(|old|old.position.ground.distance(r.ground)>1e-6);(heading,moved)})
            }else{None}}).collect();
        self.sync_rows(world,frame,frost,&rows)
    }
    fn sync_rows(&mut self,world:&mut World,frame:LocalFrame,frost:&FrostSurface,robots:&[RobotRenderRow])->Result<(),String>{
        if !world.get_resource::<WorldView>().is_some_and(|v|robot_frost_matches(&v.terrain,frost))
            ||self.rows.values().any(|r|!r.position.matches_frost(frost)){return Err("foreign robot presentation Frost geometry".into());}
        if robots.len()>MAX_ROBOTS||robots.windows(2).any(|p|p[0].id>=p[1].id)
            ||self.rows.keys().any(|id|robots.binary_search_by_key(id,|r|r.id).is_err()){
            return Err("robot owner replacement must clear original roots".into());
        }
        if world.get_resource::<RobotModels>().is_some_and(|b| b.selected.is_some() && !RobotModels::ready(world)) {
            self.invalidate_selected(world);
            return Err("selected original robot bank not ready or invalidated".into());
        }
        for robot in robots {
            let id=robot.id;
            let (m, s) = world
                .get_resource::<RobotModels>()
                .and_then(|b| b.entry(world, robot.kind))
                .ok_or("actual original robot art unavailable")?;
            if !self.rows.contains_key(&id) {
                let visuals = m.visuals.clone();
                let heading=robot.observed.map(|(heading,_)|heading).or_else(||initial_heading(robot.ground)).ok_or("invalid paid robot ground")?;
                let position = Position::at(world, robot.kind, robot.ground, s, heading, Some(frost), false, false)
                    .ok_or("actual paid robot original support missing")?;
                let f = position.render_frame(frost).ok_or("bad robot render pose")?;
                let root = world
                    .spawn((
                        RobotResident(id),
                        global_decor_render::DecorBodyPose::from_frame(f).transform(frame),
                        Visibility::Hidden,
                    ))
                    .id();
                let mut rig = visuals.spawn(world, root);
                rig.stagger(id.0);
                self.rows.insert(
                    id,
                    Resident {
                        root,
                        position,
                        prepared: false,
                        moved: false,
                        rig,
                        stand: default(),
                        correction: Transform::IDENTITY,
                        pending: None,
                    },
                );
            }
            let r = self.rows.get_mut(&id).expect("inserted robot");
            if r.position.kind != robot.kind || world.get_entity(r.root).is_err() {
                return Err("lost or foreign paid robot root".into());
            }
            let up = robot
                .ground
                .try_normalize()
                .ok_or("invalid paid robot pose")?;
            let old = r.position.ground.normalize();
            let travel = (up * up.dot(old) - old).try_normalize();
            let travel_m = distance_at_radius_m(old,up,frost.radius_m());
            r.moved=robot.observed.map_or(travel_m>1e-6,|(_,moved)|moved);
            let previous=r.position.heading;
            let heading=robot.observed.map_or_else(||if r.moved{travel.unwrap_or(previous)}else{previous},|(heading,_)|heading);
            // Recompute from the one owner frost surface, even for cold
            // rows. Live traversal has its own check at every shoe sample.
            let Some(next) = Position::at(world, robot.kind, robot.ground, s, heading, Some(frost), false, r.position.ready) else {
                r.revoke(world);
                return Err("actual paid robot original support missing".into());
            };
            let Some(pose) = next.render_frame(frost) else {
                r.revoke(world);
                return Err("bad robot render pose".into());
            };
            if r.moved||robot.observed.is_some()&&heading!=previous {
                // Signed turn on the planet tangent, independent of rebasing.
                r.rig.heading_change(up.dot(previous.cross(heading)).atan2(previous.dot(heading)) as f32);
            }
            let transform = global_decor_render::DecorBodyPose::from_frame(pose).transform(frame);
            if world.get::<Transform>(r.root) != Some(&transform) {
                world.entity_mut(r.root).insert(transform);
            }
            r.position = next;
            let imported = r.rig.prepare(world)?;
            if imported && !r.prepared {
                // One stable set of surface blockers for the existing mesh
                // queries, independent of observer distance and LOD overlap.
                for (lod, e) in r.rig.primitives() {
                    world.entity_mut(e).insert(if lod == 0 {
                        SceneContactTag::SolidBlocker
                    } else {
                        SceneContactTag::Ignore
                    });
                }
                for e in r.rig.effect_meshes() {
                    world.entity_mut(e).insert(SceneContactTag::Ignore);
                }
                r.prepared = true;
            }
            r.position.ready = imported && r.prepared;
            let visible = r.position.ready
                && world
                    .get_resource::<WorldView>()
                    .and_then(|v| v.center)
                    .is_some_and(|c| r.position.radius().is_some_and(|radius| distance_at_radius_m(c,up,frost.radius_m()) + radius <= READY_M));
            r.pending = r.position.ready.then(|| {
                let signal = Signal {
                    dt_s: world.resource::<Time>().delta_secs(),
                    travel_m: if r.moved { travel_m as f32 } else { 0. },
                    activity: robot.activity.into(),
                    confirmed_m2: robot.confirmed_m2,
                    visible,
                };
                (pose, signal)
            });
            let v = if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            // The station checks each individual imported scene root, including
            // the actual, temporarily hidden instances outside the active yard.
            for entity in std::iter::once(r.root).chain(r.rig.roots) {
                if world.get::<Visibility>(entity) != Some(&v) {
                    world.entity_mut(entity).insert(v);
                }
            }
        }
        Ok(())
    }
}
/// Conservative sphere enclosing the actual upright body capsule. The
/// selected native Host movement uses a 0.30m horizontal capsule; the same
/// clearance pad protects the inverse robot sweep and original heat path.
fn robot_actor_body(foot:DVec3,height:f64)->Option<Blocker>{
    if !foot.is_finite()||!height.is_finite()||height<=0.{return None;}
    let half=height*0.5;
    let center=foot+foot.try_normalize()?*half;
    let radius=(0.35f64*0.35+half*half).sqrt();
    (center.is_finite()&&radius.is_finite()).then_some(Blocker{center,radius})
}
/// A valid explicit absence differs from missing or stale authenticated
/// peer evidence. While a new topology lease is pending, the real robots
/// remain known occupied bodies but no local control/work is authorized.
fn host_robot_peer_current(play:&NativeSessionPlay,allow_quote_or_purchase:bool)->Option<global_session_controls::HostPeerBodyRead>{
    let b=&play.bridge;
    if b.role()!=SessionRole::Host||!b.hd_combined_host_jetpack_selected()||b.hd_network_quarantined()
        ||b.hd_combined_station_rebind_pending().is_some(){return None;}
    let read=play.controls.host_peer_body_read(b).ok()?;
    let same=match read.snapshot(){
        Some(p)=>b.host_industry_topology_locked()&&b.host_industry_topology_binding()==Some(p.binding)
            &&(b.host_industry_topology_control_ready(p.binding)
                ||allow_quote_or_purchase&&b.topology_mutation_supported()&&b.topology_mutation_quote_allowed()),
        None=>!b.host_industry_topology_locked()&&b.host_industry_topology_binding().is_none(),
    };
    (same&&read.matches(b,&play.controls)).then_some(read)
}
/// Detached work-only source derived from the exact selected paid owner,
/// not an independent sim, fake grant, or local purchase/control witness.
struct AutonomousProof{
    tracks:FrozenRobotTrackProfile,
    occupancy:native_industry_scene::RobotStaticOccupancy,
}
/// Short-lived coherent witness. Mutable reservation positions reflect only
/// the current canonical traversal proposals, never persisted robot ownership.
pub(super) struct RobotScene<'a>{
    world:&'a World,home:DVec3,identity:replica::WorldIdentity,role:SessionRole,
    source:u64,actor:Option<DVec3>,occupied_paid:bool,frame:Option<u64>,blocks:Vec<Blocker>,
    autonomous:Option<AutonomousProof>,local_scene_ready:bool,observer:DVec3,station_plan:Option<&'a NormalHomebasePlan>,world_radius_m:f64,
    fleet:native_fleet::NativeFleetBodyRead,
    host_peer:Option<global_session_controls::HostPeerBodyRead>,host_body:Option<Blocker>,peer_body:Option<Blocker>,
    positions:RefCell<BTreeMap<RobotId,Position>>,body_index:RefCell<Option<RobotBodyIndex>>,permitted:RefCell<BTreeSet<RobotId>>,
    observed:RefCell<BTreeSet<RobotId>>,
    purchase_target:Cell<Option<TopologyMutationTarget>>,
    purchase_verified:Cell<Option<(RobotKind,DVec3)>>,
}
impl<'a> RobotScene<'a>{
    pub(super) fn current(world:&'a World,play:&NativeSessionPlay,home:DVec3)->Option<Self>{
        let body=native_fleet::NativeFleetBodyRead::current(world,play).ok()?;
        Self::current_with_fleet_body(world,play,home,body)
    }
    pub(super) fn current_with_fleet_body(world:&'a World,play:&NativeSessionPlay,home:DVec3,
        fleet:native_fleet::NativeFleetBodyRead)->Option<Self>{
        Self::current_impl(world,play,home,fleet,None)
    }
    /// Only ongoing already paid E288 jobs may use this independent
    /// authoritative geometry. Fresh purchases/assign/control continue
    /// through the original exact current local scene path above.
    pub(super) fn current_autonomous(world:&'a World,play:&NativeSessionPlay,owner:&global_extended_owner::ExtendedSessionOwner,
        home:DVec3,fleet:native_fleet::NativeFleetBodyRead)->Option<Self>{
        let b=&play.bridge;
        if !owner.robot_power_enabled()||owner.station_activation_pending()||owner.fault().is_some()
            ||b.extended_world_identity()!=Some(owner.world_identity())||b.extended_active_frame().is_none()
            ||b.hd_network_quarantined()||b.hd_combined_station_rebind_pending().is_some()||b.topology_mutation_pending(){return None;}
        let expected=owner.robot_track_profile()?;
        let source=world.get_resource::<RobotModels>()?.selected_source()?;
        if !source.matches_root(&play.root)||!source.current()||!RobotModels::matches_support_profile(world,Some(expected)){return None;}
        let plan=native_homebase::selected_station_reservation(world,b)?;
        let owner_plan=match b.role(){
            SessionRole::Solo=>owner.normal_homebase_selection(),
            SessionRole::Host=>owner.hd_network_scene_selection().map(|(plan,_)|plan),
            SessionRole::Guest=>None,
        };
        if owner_plan!=Some(plan.frozen_selection_bytes().as_slice())||owner.station_read(b).is_err(){return None;}
        let industry=owner.industry()?;
        let frost=b.surface()?;
        let occupancy=native_industry_scene::robot_static_occupancy(world,industry.supply().buildings(),frost)?;
        Self::current_impl(world,play,home,fleet,Some(AutonomousProof{tracks:expected.clone(),occupancy}))
    }
    fn current_impl(world:&'a World,play:&NativeSessionPlay,home:DVec3,
        fleet:native_fleet::NativeFleetBodyRead,autonomous:Option<AutonomousProof>)->Option<Self>{
        let b=&play.bridge;
        let role=b.role();
        let host_peer=match role{SessionRole::Solo=>None,SessionRole::Host=>Some(host_robot_peer_current(play,autonomous.is_none())?),SessionRole::Guest=>return None};
        if !fleet.matches(b)||b.fault().is_some()||play.fatal_visual||!play.history_ready
            ||autonomous.is_none()&&!play.snow_ready||!RobotModels::ready(world){return None;}
        let occupied_paid=fleet.robot_occupied_body_current(b)?;
        let station_plan=if autonomous.is_some()||b.station_solo_world().is_some()||host_peer.is_some(){
            Some(native_homebase::selected_station_reservation(world,b)?)
        }else{None};
        let home=if let Some(plan)=station_plan{plan.base().frame.origin.try_normalize()?}else{home};
        let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let center=view.center?;
        let frost=b.surface()?;let profile=b.profile();
        if !profile.matches_frost_geometry(frost)||!robot_frost_matches(&view.terrain,frost)
            ||profile.identity().seed!=view.terrain.seed()||profile.selected_size().map(|p|p.terrain_recipe())!=view.terrain.selected_planet_recipe()
            ||!view.layout.matches_terrain(&view.terrain){return None;}
        let world_radius_m=view.terrain.radius_m();
        let decor=world.get_resource::<GlobalDecorBridge>()?;
        let mut local_scene_ready=play.snow_ready&&play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
            &&b.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            &&decor.local_ready_current(world,center,pilot.frame,READY_M);
        if host_peer.is_some(){
            // Same current original HD bank/geometry as the native foot and
            // peer inverse sweep. The real owner separately compares the exact
            // frozen Track profile and installed paid station support.
            let selected=world.get_resource::<RobotModels>()?.selected_source()?;
            if !selected.matches_root(&play.root)||!selected.current(){return None;}
            let stream=world.get_resource::<GlobalStreamRender>()?;
            local_scene_ready=local_scene_ready&&stream.observers_ready()&&selected_hd_view(play,pilot,stream,Some(decor),world.get_resource::<VerifiedOwnerTreeBank>(),
                world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()).is_some_and(|(id,_)|Some(id)==b.extended_world_identity());
        }
        let blocks=if local_scene_ready{
            match blockers(world,home){Some(rows)=>rows,None=>{local_scene_ready=false;Vec::new()}}
        }else{Vec::new()};
        if autonomous.is_none()&&!local_scene_ready{return None;}
        let movement=b.runtime().movement();let settings=b.runtime().settings();
        // The parked foot is not the occupied driver's real body. Omit it
        // only after the private same-frame paid hull witness proved exactly
        // that state. Still check the actual hull and authenticated peer.
        let actor=(!occupied_paid).then(||movement.foot_body());
        if actor.is_some_and(|p|!p.is_finite()||p.length_squared()<=0.){return None;}
        let (host_body,peer_body)=if let Some(read)=host_peer.as_ref(){
            let own=match actor{Some(foot)=>Some(robot_actor_body(foot,settings.body(movement.crouched()))?),None=>None};
            let peer=match read.body(){Some(p)=>Some(robot_actor_body(DVec3::from_array(p.foot_body),settings.body(p.crouched))?),None=>None};
            (own,peer)
        }else{(None,None)};
        let positions=if autonomous.is_some(){
            // The canonical existing paid rows are installed by permits()
            // below; no render root, LOD, visibility or previous clone
            // determines whether a paid body exists.
            BTreeMap::new()
        }else{
            let presentation=world.get_resource::<RobotPresentation>()?;
            if presentation.guest_scope.is_some(){return None;}
            presentation.rows.iter().map(|(id,r)|(*id,r.position)).collect()
        };
        let body_index=RobotBodyIndex::from_positions(&positions,world_radius_m);
        Some(Self{world,home,identity:b.extended_world_identity()?,role,source:b.source_sequence()?,actor,occupied_paid,world_radius_m,
            frame:b.extended_active_frame().map(|f|f.frame),blocks,autonomous,local_scene_ready,observer:center,
            fleet,station_plan,host_peer,host_body,peer_body,
            positions:RefCell::new(positions),body_index:RefCell::new(body_index),permitted:RefCell::new(BTreeSet::new()),observed:RefCell::new(BTreeSet::new()),
            purchase_target:Cell::new(None),purchase_verified:Cell::new(None)})
    }
    fn bound(&self,b:&GlobalSessionBridge)->bool{self.bound_purchase(b,false)}
    fn bound_purchase(&self,b:&GlobalSessionBridge,allow_quote_or_purchase:bool)->bool{
        if b.role()!=self.role||b.extended_world_identity()!=Some(self.identity)||b.source_sequence()!=Some(self.source)||b.fault().is_some()
            ||self.world_radius_m.to_bits()!=b.profile().identity().radius_m.to_bits()
            ||!b.surface().is_some_and(|f|b.profile().matches_frost_geometry(f))
            ||self.fleet.robot_occupied_body_current(b)!=Some(self.occupied_paid){return false;}
        match self.role{
            SessionRole::Solo=>true,
            SessionRole::Host=>self.host_peer.as_ref().is_some_and(|read|{
                b.hd_combined_host_jetpack_selected()&&!b.hd_network_quarantined()&&b.hd_combined_station_rebind_pending().is_none()
                    &&self.fleet.matches(b)&&match read.snapshot(){
                        Some(p)=>self.peer_body.is_some()&&b.host_industry_topology_locked()&&b.host_industry_topology_binding()==Some(p.binding)
                            &&(b.host_industry_topology_control_ready(p.binding)
                                ||allow_quote_or_purchase&&b.topology_mutation_supported()
                                    &&(b.topology_mutation_quote_allowed()||self.purchase_target.get().is_some_and(|target|b.topology_mutation_claimed(target)))) ,
                        None=>self.peer_body.is_none()&&!b.host_industry_topology_locked()&&b.host_industry_topology_binding().is_none(),
                    }
            }),
            SessionRole::Guest=>false,
        }
    }
    /// Trait adapter for the exact selected V17 owner. Existing Solo and
    /// Legacy paths do not acquire a Host capability via this witness.
    pub(super) fn combined_host_source(&self,b:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{
        self.autonomous.is_none()&&self.role==SessionRole::Host&&self.station_plan.is_some()&&self.bound_purchase(b,true)
            &&(self.actor.is_some()&&self.host_body.is_some()&&!self.occupied_paid
                ||self.actor.is_none()&&self.host_body.is_none()&&self.occupied_paid
                    &&self.fleet.robot_occupied_body_current(b)==Some(true))
            &&RobotModels::matches_support_profile(self.world,Some(expected))
    }
    pub(super) fn is_autonomous(&self)->bool{self.autonomous.is_some()}
    pub(super) fn autonomous_work_source(&self,b:&GlobalSessionBridge,expected:&FrozenRobotTrackProfile)->bool{
        self.autonomous.as_ref().is_some_and(|proof|&proof.tracks==expected)
            &&self.station_plan.is_some()&&self.frame.is_some()&&!b.topology_mutation_pending()&&self.bound(b)
            &&RobotModels::matches_support_profile(self.world,Some(expected))
    }
    fn near(&self,ground:DVec3,radius:f64)->bool{
        distance_at_radius_m(self.observer,ground,self.world_radius_m)+radius+1.<=READY_M
    }
    fn live_at(&self,ground:DVec3,radius:f64)->bool{
        self.autonomous.is_none()||self.local_scene_ready&&self.near(ground,radius)
    }
    fn cold_clear(&self,ground:DVec3,radius:f64)->bool{
        self.autonomous.as_ref().is_some_and(|proof|yard_pose(self.world,self.home,ground,radius,false)
            &&seeded_clear(self.world,ground,radius)&&proof.occupancy.clear(ground,radius))
    }
    fn static_clear(&self,p:Position,radius:f64)->bool{
        if self.autonomous.is_none(){return clear_static(self.world,self.home,p,&self.blocks);}
        if !self.cold_clear(p.ground,radius){return false;}
        // Preserve actual local ECS/support collision checks whenever the
        // robot's entire body is in the current observed yard. A temporarily
        // unready near scene pauses safely; a genuinely offscreen robot
        // uses the deterministic source proof, never an omitted obstacle.
        !self.near(p.ground,radius)||self.local_scene_ready&&clear_static(self.world,self.home,p,&self.blocks)
    }
    fn clear(&self,skip:Option<RobotId>,position:Position)->bool{
        let Some(radius)=position.radius()else{return false;};let ground=position.ground;
        position.world_radius_m.to_bits()==self.world_radius_m.to_bits()
            &&self.station_plan.is_none_or(|p|!p.blocks_unrelated(ground,radius+SWEEP_STEP_M*0.5))
            &&self.static_clear(position,radius)
            &&self.actor.is_none_or(|actor|clear_pair(ground,radius,actor,0.35,self.world_radius_m))
            &&!robot_fleet_overlap(&self.fleet,position)
            &&self.host_body.into_iter().chain(self.peer_body).all(|body|position.blocker_sphere()
                .is_some_and(|(center,r)|center.distance(body.center)>=r+body.radius))
            &&self.paid_bodies_clear(skip,ground,radius)
    }
    fn paid_bodies_clear(&self,skip:Option<RobotId>,ground:DVec3,radius:f64)->bool{
        let positions=self.positions.borrow();
        let exact=|id:RobotId|Some(id)==skip||positions.get(&id).is_some_and(|p|
            p.world_radius_m.to_bits()==self.world_radius_m.to_bits()
            &&p.radius().is_some_and(|r|clear_pair(ground,radius,p.ground,r,self.world_radius_m)));
        let index=self.body_index.borrow();
        if let Some(index)=index.as_ref().filter(|i|i.keys.len()==positions.len()){
            if let Some(clear)=index.visit(ground,radius,self.world_radius_m,|id|exact(id)){return clear;}
        }
        // Unknown/invalid/oversize index never means free occupancy.
        positions.keys().copied().all(exact)
    }
    fn update_paid_body_index(&self,id:RobotId,position:Position){
        let mut index=self.body_index.borrow_mut();
        if let Some(active)=index.as_mut(){
            if position.world_radius_m.to_bits()!=self.world_radius_m.to_bits()
                ||position.radius().and_then(|r|active.insert_body(id,position.ground,r,self.world_radius_m)).is_none(){
                *index=None;
            }
        }
    }
    fn candidate(&self,kind:RobotKind,ground:DVec3,heading:DVec3,frost:Option<&FrostSurface>,ready:bool)->Option<Position>{
        let model=shape(self.world,kind)?;
        Position::at(self.world,kind,ground,model,heading,frost,self.live_at(ground,model.radius),ready)
    }
    /// Existing no-frost callback is intentionally legacy only. The future
    /// selected owner must use the exact same actual FrostSurface reference.
    pub(super) fn spawn_available(&self,kind:RobotKind,ground:DVec3)->bool{
        self.autonomous.is_none()&&self.actor.is_some()&&!self.occupied_paid&&initial_heading(ground).and_then(|h|self.candidate(kind,ground,h,None,false)).is_some_and(|p|self.clear(None,p))
    }
    pub(super) fn spawn_available_with_frost(&self,kind:RobotKind,ground:DVec3,frost:&FrostSurface)->bool{
        self.autonomous.is_none()&&self.actor.is_some()&&!self.occupied_paid&&initial_heading(ground).and_then(|h|self.candidate(kind,ground,h,Some(frost),false)).is_some_and(|p|self.clear(None,p))
    }
    pub(super) fn bind_purchase_target(&self,target:TopologyMutationTarget){
        if self.autonomous.is_none()&&matches!(target,TopologyMutationTarget::Robot(_)){self.purchase_target.set(Some(target));}
    }
    pub(super) fn peer_purchase_clear(&self,b:&GlobalSessionBridge,target:TopologyMutationTarget)->bool{
        self.purchase_target.get()==Some(target)&&self.peer_body.is_some()
            &&b.topology_mutation_progress(target)==Ok(MutationProgress::Ready)
            &&self.purchase_verified.get().is_some_and(|(kind,ground)|self.purchase_access(b,kind,ground))
    }
    pub(super) fn purchase_access(&self,b:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool{
        self.purchase_verified.set(None);
        let Some(actor)=self.actor else{return false;};
        let role_ok=self.role!=SessionRole::Host||!b.host_industry_topology_locked()&&self.peer_body.is_none()
            ||self.peer_body.is_some()&&b.topology_mutation_supported()
                &&(b.topology_mutation_quote_allowed()||self.purchase_target.get().is_some_and(|target|b.topology_mutation_claimed(target)));
        let allowed=self.autonomous.is_none()&&!self.occupied_paid&&self.bound_purchase(b,true)&&role_ok
            &&b.runtime().movement().grounded()&&distance_at_radius_m(actor.normalize(),ground.normalize(),self.world_radius_m)<=25.
            &&shape(self.world,kind).is_some_and(|m|if m.tracks.is_some(){b.surface().is_some_and(|f|self.spawn_available_with_frost(kind,ground,f))}else{self.spawn_available(kind,ground)});
        // Fresh, exact candidate plus actual peer sphere is revalidated by
        // the owner just before the target's single paid quiesce claim.
        if allowed{self.purchase_verified.set(Some((kind,ground)));}allowed
    }
    pub(super) fn control(&self,b:&GlobalSessionBridge,id:RobotId)->bool{
        let Some(actor)=self.actor else{return false;};
        self.autonomous.is_none()&&!self.occupied_paid&&!b.topology_mutation_pending()&&self.bound(b)&&b.runtime().movement().grounded()&&self.positions.borrow().get(&id).is_some_and(|p|p.ready
            &&distance_at_radius_m(actor.normalize(),p.ground.normalize(),self.world_radius_m)<=25.)
    }
    fn segment(&self,id:RobotId,shape:Shape,from:DVec3,towards:DVec3)->Option<DVec3>{
        if shape.tracks.is_some(){return None;}
        let view=self.world.get_resource::<WorldView>()?;
        let a=from.try_normalize()?;let b=towards.try_normalize()?;let dist=distance_at_radius_m(a,b,self.world_radius_m);
        let n=(dist/SWEEP_STEP_M).ceil().max(1.) as usize;
        if n>128||!dist.is_finite(){return None;}
        let mut last=None;
        for i in 0..=n{
            let d=a.lerp(b,i as f64/n as f64).try_normalize()?;let p=earth(view,d)?;
            let position=Position::at(self.world,self.positions.borrow().get(&id)?.kind,p,shape,DVec3::ZERO,None,true,true)?;
            if !self.clear(Some(id),position){return None;}last=Some(p);
        }last
    }
    /// One actual reached pose read, with genuine current earth/frost and
    /// same bounded quarter-metre segment. The old callback cannot move a
    /// selected model without actual FrostSurface forwarding from its owner.
    fn selected_segment(&self,id:RobotId,start:Position,towards:DVec3,frost:&FrostSurface)->Option<Position>{
        let view=self.world.get_resource::<WorldView>()?;let terms=start.shape.tracks?.terms;
        let a=start.ground.try_normalize()?;let b=towards.try_normalize()?;let dist=distance_at_radius_m(a,b,self.world_radius_m);
        if !dist.is_finite(){return None;}
        let n=(dist/SWEEP_STEP_M).ceil().max(1.) as usize;if n>128{return None;}
        let mut last=Position::at(self.world,start.kind,start.ground,start.shape,start.heading,Some(frost),
            self.live_at(start.ground,start.radius()?),start.ready)?;
        if !self.clear(Some(id),last){return None;}
        for i in 0..=n{
            let d=a.lerp(b,i as f64/n as f64).try_normalize()?;let p=earth(view,d)?;
            let actual_dir=p.try_normalize()?;
            let heading=if dist<=1e-6{start.heading}else if i==0{(b-a*a.dot(b)).try_normalize()?}else{(actual_dir*actual_dir.dot(a)-a).try_normalize()?};
            let next=Position::at(self.world,start.kind,p,start.shape,heading,Some(frost),
                self.live_at(p,start.shape.radius),start.ready)?;
            if !contact_plane::support_step_allowed(terms,&last.plane?,&next.plane?)||!self.clear(Some(id),next){return None;}
            last=next;
        }Some(last)
    }
    pub(super) fn verify_route(&self,b:&GlobalSessionBridge,id:RobotId,frost:&FrostSurface,request:&[FrostCell])->bool{
        if !self.control(b,id)||!b.surface().is_some_and(|actual|std::ptr::eq(actual,frost))
            ||!(2..=MAX_ROUTE_CELLS).contains(&request.len()){return false;}
        let p=match self.positions.borrow().get(&id).copied(){Some(p)=>p,None=>return false};
        let mission=match split_area_mission_request(request){Ok(m)=>m,Err(_)=>return false};
        // Every NEW selected compact original-track route must use V1;
        // unmarked saved legacy jobs are not retroactively converted.
        let selected=p.shape.tracks.is_some()&&frost.is_compact();
        if selected!=mission.is_some(){return false;}
        let cells=mission.map_or(request,|(route,_)|route);
        if !(2..=MAX_ROUTE_CELLS.min(100)).contains(&cells.len()){return false;}
        let mut dirs=Vec::with_capacity(cells.len());
        for c in cells{let Some(d)=frost.cell_direction(*c) else{return false;};dirs.push(d);}
        if let Some((_,centres))=mission{
            // Recompute the immutable original heater work area at the
            // actual authoritative admission, rather than trusting UI data.
            if original_mission_centres(self.world,p.kind,p.shape,cells,frost).as_deref()!=Some(centres){return false;}
            // Exactly the same immutable Station reservation condition used
            // on capture and detached restore of new mission target centres.
            if let Some(plan)=self.station_plan{
                let Some(view)=self.world.get_resource::<WorldView>()else{return false;};
                for &c in centres{let Some(dir)=frost.cell_direction(c)else{return false;};
                    let Some(ground)=earth(view,dir)else{return false;};if plan.blocks_unrelated(ground,0.05){return false;}
                }
            }
        }else if !cells.iter().any(|c|frost.frost_cell(*c).is_some_and(|v|v>0)){return false;}
        if p.shape.tracks.is_some(){
            let Some(mut pose)=self.selected_segment(id,p,dirs[0],frost)else{return false;};
            for i in 0..dirs.len(){
                let a=dirs[i];let z=dirs[(i+1)%dirs.len()];if distance_at_radius_m(a,z,self.world_radius_m)>20.{return false;}
                let Some(next)=self.selected_segment(id,pose,z,frost)else{return false;};pose=next;
            }
        }else{
            if self.segment(id,p.shape,p.ground,dirs[0]).is_none(){return false;}
            for i in 0..dirs.len(){
                let a=dirs[i];let z=dirs[(i+1)%dirs.len()];
                if distance_at_radius_m(a,z,self.world_radius_m)>20.||self.segment(id,p.shape,a,z).is_none(){return false;}
            }
        }true
    }
    /// Real target ray chosen by the local caller. Bounded serpentine
    /// waypoint task, not a giant fabricated rectangle or full raster scan.
    pub(super) fn make_route(&self,b:&GlobalSessionBridge,id:RobotId,frost:&FrostSurface,target:DVec3,width:f64)->Result<Vec<FrostCell>,String>{
        if !width.is_finite()||width<=0.||!self.control(b,id){return Err("actual robot route access unavailable".into());}
        let view=self.world.get_resource::<WorldView>().ok_or("missing actual terrain")?;
        let ground=earth(view,target).ok_or("route target not dry terrain")?;let f=radial_frame(ground).ok_or("invalid route tangent")?;
        let mut unique=BTreeSet::new();let mut cells=Vec::with_capacity(49);
        for z in -3i32..=3{for j in 0..7{
            let x=if z%2==0{j-3}else{3-j};
            let d=f.local_to_body(DVec3::new(f64::from(x)*width*0.5,0.,f64::from(z)*width*0.5)).normalize();
            let c=frost.cell_at(d).ok_or("actual waypoint outside frost map")?;
            if unique.insert(c){cells.push(c);}
        }}
        let p=self.positions.borrow().get(&id).copied().ok_or("actual paid robot pose unavailable")?;
        let request=if p.shape.tracks.is_some()&&frost.is_compact(){
            let centres=original_mission_centres(self.world,p.kind,p.shape,&cells,frost)
                .ok_or("actual original heater sweep cannot define a bounded area mission")?;
            area_mission_request(&cells,&centres)?
        }else{cells};
        if !self.verify_route(b,id,frost,&request){return Err("robot sweep blocked, invalid original area or outside actual streamed yard".into());}
        Ok(request)
    }
    pub(super) fn permits(&self,b:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{
        if !self.bound(b)||self.frame!=Some(tick)||b.extended_active_frame().is_none_or(|f|f.frame!=tick||f.simulated_dt_s.to_bits()!=dt.to_bits()){
            return Err("foreign robot frame".into());
        }
        self.permitted.borrow_mut().clear();self.observed.borrow_mut().clear();
        // Newly purchased (not yet imported) rows are known to the owner;
        // never allow other robots through them or grant work before import.
        *self.body_index.borrow_mut()=None; // incomplete rebuild cannot be queried
        let mut positions=self.positions.borrow_mut();
        if positions.keys().any(|id|!robots.contains_key(id)){return Err("foreign robot presentation state".into());}
        if self.autonomous.is_some(){positions.clear();}
        for (&id,r) in robots{
            let Some(model)=shape(self.world,r.kind)else{return if self.autonomous.is_some(){Ok(Vec::new())}else{Err("actual paid robot model missing".into())};};
            let ready=self.autonomous.is_some()&&model.tracks.is_some()
                ||positions.get(&id).is_some_and(|p|p.kind==r.kind&&p.ready&&p.ground==r.ground);
            let heading=(if self.autonomous.is_some(){r.heading_body()}else{positions.get(&id).map(|p|p.heading)})
                .or_else(||initial_heading(r.ground));
            let Some(heading)=heading else{return if self.autonomous.is_some(){Ok(Vec::new())}else{Err("actual paid robot heading missing".into())};};
            // Every paid row occupies a real original envelope independently
            // from renderer distance. If ANY actual paid geometry is unknown,
            // no other robot is allowed to pass through an invented gap.
            let Some(position)=Position::at(self.world,r.kind,r.ground,model,heading,b.surface(),false,ready)
                else{return if self.autonomous.is_some(){Ok(Vec::new())}else{Err("actual paid robot support missing".into())};};
            positions.insert(id,position);
        }
        *self.body_index.borrow_mut()=RobotBodyIndex::from_positions(&positions,self.world_radius_m);
        drop(positions);
        let mut permits=Vec::new();
        // This is a geometry/time upper bound, not an energy grant. For
        // explicit E288 robot-power profiles the canonical IndustryState
        // funds these exact permits once from real storage before moving
        // or thawing; historical profiles retain their original policy.
        for (&id,r) in robots{
            if r.job().is_none()||r.activity==RobotActivity::Paused{continue;}
            let p=self.positions.borrow().get(&id).copied();
            let ready=p.filter(|p|p.ready).and_then(|p|{
                // The paid cold pose just built above is from this exact
                // immutable Frost/terrain/heading/asset read. Outside the
                // live yard, candidate() would rebuild that identical
                // support plane. Reuse it only here in this same pass.
                if !self.live_at(p.ground,p.shape.radius)&&b.surface().is_some_and(|f|p.matches_frost(f)){
                    Some(p)
                }else{self.candidate(r.kind,r.ground,p.heading,b.surface(),true)}
            });
            if ready.is_some_and(|p|self.clear(Some(id),p)){
                self.permitted.borrow_mut().insert(id);permits.push(WorkPermit{robot:id,seconds:dt});
            }
        }Ok(permits)
    }
    pub(super) fn traverse(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64)->Option<DVec3>{
        if !seconds.is_finite()||seconds<=0.||!self.permitted.borrow().contains(&id){return None;}
        let p=self.positions.borrow().get(&id).copied()?;
        if p.kind!=kind||p.ground!=from||!p.ready{return None;}
        let next=self.segment(id,p.shape,from,towards)?;
        let updated={let mut rows=self.positions.borrow_mut();let p=rows.get_mut(&id)?;p.ground=next;*p};
        self.update_paid_body_index(id,updated);Some(next)
    }
    pub(super) fn traverse_with_frost(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64,frost:&FrostSurface)->Option<DVec3>{
        if !seconds.is_finite()||seconds<=0.||!self.permitted.borrow().contains(&id){return None;}
        let p=self.positions.borrow().get(&id).copied()?;
        if p.kind!=kind||p.ground!=from||!p.ready||!p.matches_frost(frost){return None;}
        if p.shape.tracks.is_none(){return self.traverse(id,kind,from,towards,seconds);}
        let next=self.selected_segment(id,p,towards,frost)?;
        self.positions.borrow_mut().insert(id,next);self.update_paid_body_index(id,next);Some(next.ground)
    }
    /// Real authored Effect anchor from the reached chassis pose, radial
    /// first contact against canonical snow/earth and all current blockers.
    /// A genuine first ground contact on partly cleared terrain remains a
    /// contact; the owner checks the actual assigned frost in its work disc.
    /// No hit -> no WorkIntent, no replacement cone or synthetic payout.
    pub(super) fn contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{
        if !self.permitted.borrow().contains(&id){return None;}
        let p=self.positions.borrow().get(&id).copied()?;
        if p.kind!=kind||p.ground!=reached||!p.ready{return None;}
        let view=self.world.get_resource::<WorldView>()?;
        let up=reached.try_normalize()?;let old=from.try_normalize()?;
        let heading=(up*up.dot(old)-old).try_normalize()?;
        let pose=if p.shape.tracks.is_some(){
            // Revalidate exact reached support from the actual current owner
            // frost; the accepted sweep's heading must match presentation.
            // A changed pose cannot improvise a replacement contact.
            if heading.dot(p.heading)<1.-1e-10{return None;}
            let plane=selected_plane(self.world,reached,p.heading,p.shape,Some(frost),self.live_at(reached,p.radius()?))?;
            if p.plane?.frame!=plane.frame||p.plane?.envelope!=plane.envelope{return None;}
            plane.frame
        }else{
            let depth=SNOW_M*f64::from(frost.frost_at(up)?)/255.;headed_frame(reached+up*depth,heading)?
        };
        let origin=pose.local_to_body(p.shape.effect.as_dvec3());
        let down=-origin.try_normalize()?;
        let reach=p.heat_reach()?;
        let mut stop=None::<f64>;
        // Conservative current real sphere envelopes are occlusion only,
        // never the source of the accepted ground hit.
        let ray_sphere=|center:DVec3,radius:f64|->Option<f64>{
            let v=center-origin;let along=v.dot(down);let lateral=v.length_squared()-along*along;
            if lateral>radius*radius{return None;}
            let edge=(radius*radius-lateral.max(0.)).sqrt();
            if along+edge<0.0{return None;}
            Some((along-edge).max(0.0))
        };
        for b in &self.blocks{if let Some(d)=ray_sphere(b.center,b.radius){stop=Some(stop.map_or(d,|old|old.min(d)));}}
        let positions=self.positions.borrow();
        for (&other,q) in positions.iter(){if other!=id{
            let (center,radius)=q.blocker_sphere()?;
            if let Some(d)=ray_sphere(center,radius){stop=Some(stop.map_or(d,|old|old.min(d)));}
        }}
        for body in self.host_body.into_iter().chain(self.peer_body){
            if let Some(d)=ray_sphere(body.center,body.radius){stop=Some(stop.map_or(d,|old|old.min(d)));}
        }
        // Solo's actual upright actor uses its historical sphere. A proved
        // occupied paid hull never also leaves a fictitious old foot here.
        if self.role==SessionRole::Solo{
            if let Some(actor)=self.actor{
                if let Some(d)=ray_sphere(actor+actor.normalize()*0.8,0.9){stop=Some(stop.map_or(d,|old|old.min(d)));}
            }
        }
        if self.fleet.blocks_body(origin+down*reach*0.5,0.05,reach*0.5){return None;}
        let hit=global_heat::first_ground_contact(&view.terrain,frost,SNOW_M,origin,down,reach,stop)?;
        if self.autonomous.is_some(){
            let ground=earth(view,hit.direction)?;
            if !self.cold_clear(ground,0.05)||self.station_plan.is_some_and(|plan|plan.blocks_unrelated(ground,0.05)){
                return None;
            }
        }
        // A dry exact ground centre is not a fabricated thaw. Return it to
        // the canonical bounded job/brush predicate instead of suppressing
        // adjacent remaining assigned frost before the real payment owner.
        Some(hit.direction)
    }
    pub(super) fn observe(&self,read:&ExternalGroundRead<'_>)->Result<(),String>{
        let ExternalGroundCause::Automation{tick,robot,..}=read.cause else{return Err("not an actual canonical robot receipt".into());};
        let id=RobotId(robot);
        if self.frame!=Some(tick)||!self.permitted.borrow().contains(&id)||!self.observed.borrow_mut().insert(id){
            return Err("foreign or duplicate robot receipt".into());
        }Ok(())
    }
}
/// Immutable AreaMissionV1 geometry from the ORIGINAL selected track source.
/// For every cyclic waypoint leg, sample the same quarter-metre maximum
/// physical sweep as actual traversal. The selected original contact plane
/// is solved against real bare terrain (no transient snow poses); the real
/// authored Effect anchor's radial ray must reach that actual earth. Convert
/// its hit to the canonical FrostCell centre. This is a target region, NOT
/// proof of current heat/contact or a receipt. Actual live traversal still
/// needs all support, occupancy, supply and ray-occlusion witnesses.
/// Cold reconstruction is identical on save/restore even after melting.
fn original_mission_centres(world:&World,kind:RobotKind,model:Shape,route:&[FrostCell],frost:&FrostSurface)->Option<Vec<FrostCell>>{
    if !(2..=100).contains(&route.len())||model.tracks.is_none()||!frost.is_compact(){return None;}
    let view=world.get_resource::<WorldView>()?;
    if !robot_frost_matches(&view.terrain,frost){return None;}
    let dirs=route.iter().map(|&c|frost.cell_direction(c)).collect::<Option<Vec<_>>>()?;
    let mut seen=BTreeSet::new();let mut centres=Vec::new();let mut sample_count=0usize;
    for i in 0..dirs.len(){
        let a=dirs[i];let b=dirs[(i+1)%dirs.len()];let dist=distance_at_radius_m(a,b,frost.radius_m());
        if !dist.is_finite()||dist<=1e-7||dist>20.{return None;}
        let n=(dist/SWEEP_STEP_M).ceil().max(1.) as usize;
        if n>128{return None;}
        // Both actual headings at a turn matter: the original heater is
        // displaced in front of the chassis, not at the waypoint itself.
        for j in 0..=n{
            sample_count=sample_count.checked_add(1)?;
            if sample_count>MAX_AREA_MISSION_CAPS*2{return None;}
            let dir=a.lerp(b,j as f64/n as f64).try_normalize()?;
            let ground=earth(view,dir)?;
            let heading=if j==0{(b-a*a.dot(b)).try_normalize()?}else{(dir*dir.dot(a)-a).try_normalize()?};
            // Exactly the same original selected physical model; no
            // second synthetic axis-aligned box or guessed nozzle offset.
            let p=Position::at(world,kind,ground,model,heading,None,false,false)?;
            let origin=p.plane?.frame.local_to_body(model.effect.as_dvec3());
            let radial=origin.try_normalize()?;
            // With thickness zero this checks genuine dry terrain only;
            // changing actual scalar frost cannot change the recipe.
            let hit=global_heat::first_ground_contact_checked(&view.terrain,frost,0.,origin,-radial,p.heat_reach()?,None).ok()??;
            let c=frost.cell_at(hit.direction)?;
            if seen.insert(c){centres.push(c);if centres.len()>MAX_AREA_MISSION_CAPS{return None;}}
        }
    }
    (!centres.is_empty()).then_some(centres)
}
fn robot_fleet_overlap(fleet:&native_fleet::NativeFleetBodyRead,p:Position)->bool{
    let Some(e)=p.occupied()else{return true;};let low=e.bottom_m;let high=e.top_m;
    let Some(up)=p.ground.try_normalize()else{return true;};
    fleet.blocks_body(p.ground+up*(low+high)*0.5,e.radius_m,(high-low)*0.5)
}
fn cold_position(world:&World,home:DVec3,kind:RobotKind,ground:DVec3,model:Shape,heading:DVec3,frost:Option<&FrostSurface>)->Option<Position>{
    let position=Position::at(world,kind,ground,model,heading,frost,false,false)?;let radius=position.radius()?;
    let supported=if model.tracks.is_some(){yard_pose(world,home,ground,radius,false)}else{base_pose(world,home,ground,model,false)};
    (supported&&seeded_clear(world,ground,radius)).then_some(position)
}
/// Cold save/restore does not depend on observer-loaded render chunks.
/// The legacy scalar row hook only proves the actual bare terrain anchor;
/// the required full topology hook below proves restored real FrostSurface.
pub(super) fn saved_robot(world:&World,home:DVec3,_id:RobotId,kind:RobotKind,ground:DVec3)->bool{
    shape(world,kind).is_some_and(|m|if m.tracks.is_none(){base_pose(world,home,ground,m,false)&&seeded_clear(world,ground,m.radius)}else{
        initial_heading(ground).and_then(|h|cold_position(world,home,kind,ground,m,h,None)).is_some()
    })
}
/// Original selected Station reservation is immutable for the entire
/// combined profile, so even unpaid future wings/access must remain clear
/// of each actual robot chassis and its retained continuous cyclic route.
/// Unlike a later paid unrelated obstacle (which can pause a valid route),
/// this reservation was part of its world from first assignment. Same
/// bounded quarter-metre actual earth sampling and conservative radius as
/// live traversal, only on the persisted bounded local routes.
pub(super) fn combined_reservation_clear(world:&World,plan:&NormalHomebasePlan,robots:&BTreeMap<RobotId,Robot>,frost:&FrostSurface)->bool{
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    if robots.len()>MAX_ROBOTS||!RobotModels::ready(world)||!plan.matches(&view.terrain,&view.layout)
        ||!robot_frost_matches(&view.terrain,frost){return false;}
    for (&id,r) in robots{
        let Some(model)=shape(world,r.kind)else{return false;};
        let radius=if let Some(t)=model.tracks{
            let Some(bound)=contact_plane::original_route_radius_bound(t.terms,&t.source,SNOW_M)else{return false;};bound+SWEEP_STEP_M*0.5
        }else{model.radius+SWEEP_STEP_M*0.5};
        if id!=r.id||plan.blocks_unrelated(r.ground,radius){return false;}
        if let Some(route)=r.route(){
            if !(2..=100).contains(&route.len()){return false;}
            if let Some(centres)=r.mission_centres(){
                if original_mission_centres(world,r.kind,model,route,frost).as_deref()!=Some(centres){return false;}
                for &c in centres{let Some(dir)=frost.cell_direction(c)else{return false;};
                    let Some(ground)=earth(view,dir)else{return false;};
                    if plan.blocks_unrelated(ground,0.05){return false;}
                }
            }
            let Some(dirs)=route.iter().map(|c|frost.cell_direction(*c)).collect::<Option<Vec<_>>>()else{return false;};
            for i in 0..dirs.len(){
                let a=dirs[i];let b=dirs[(i+1)%dirs.len()];let dist=distance_at_radius_m(a,b,frost.radius_m());
                if !dist.is_finite()||dist>20.{return false;}let n=(dist/SWEEP_STEP_M).ceil().max(1.) as usize;
                if n>128{return false;}
                for j in 0..=n{
                    let Some(dir)=a.lerp(b,j as f64/n as f64).try_normalize()else{return false;};
                    let Some(ground)=earth(view,dir)else{return false;};if plan.blocks_unrelated(ground,radius){return false;}
                }
            }
        }
    }true
}
pub(super) fn saved_topology(world:&World,home:DVec3,robots:&BTreeMap<RobotId,Robot>,
    buildings:&BTreeMap<global_supply::BuildingId,global_supply::Building>,frost:&FrostSurface)->bool{
    if robots.len()>MAX_ROBOTS{return false;}
    if robots.is_empty(){return true;}
    let Some(view)=world.get_resource::<WorldView>() else{return false;};
    if !robot_frost_matches(&view.terrain,frost){return false;}
    // Only the exact live capture has a real parked hull: V3/V4 store
    // ownership/battery, not selected parked pose. Detached historical
    // comparisons and cold restore must never compare another live hull.
    // The prepared fresh Fleet has index=None until an actual safe board.
    let live_body=if let Some(play)=world.get_resource::<NativeSessionPlay>().filter(|p|
        p.bridge.surface().is_some_and(|actual|std::ptr::eq(actual,frost))){
        match native_fleet::NativeFleetBodyRead::current(world,play){Ok(body)=>Some(body),Err(_)=>return false}
    }else{None};
    let mut rows=Vec::with_capacity(robots.len());
    for (&id,r) in robots{
        let Some(m)=shape(world,r.kind) else{return false;};let Some(heading)=initial_heading(r.ground)else{return false;};
        let Some(cold)=cold_position(world,home,r.kind,r.ground,m,heading,Some(frost))else{return false;};
        let Some(mut radius)=cold.radius()else{return false;};
        if (m.tracks.is_some()&&!saved_robot(world,home,id,r.kind,r.ground))||live_body.as_ref().is_some_and(|b|robot_fleet_overlap(b,cold)){return false;}
        // If this is the exact current capture, confirm both the existing
        // actual presented heading and the deterministic cold restore heading.
        // No speculative future heading or another live world's body read.
        if m.tracks.is_some()&&live_body.is_some(){
            let Some(r_now)=world.get_resource::<RobotPresentation>().and_then(|p|p.rows.get(&id))else{return false;};
            if r_now.position.ground!=r.ground||r_now.position.shape!=m{return false;}
            let Some(current)=cold_position(world,home,r.kind,r.ground,m,r_now.position.heading,Some(frost))else{return false;};
            if live_body.as_ref().is_some_and(|b|robot_fleet_overlap(b,current)){return false;}
            let Some(current_radius)=current.radius()else{return false;};radius=radius.max(current_radius);
        }
        if !native_industry_scene::saved_clear_of_buildings(world,buildings,r.ground,radius)
            ||rows.iter().any(|(ground,other_radius)|!clear_pair(r.ground,radius,*ground,*other_radius,frost.radius_m())){return false;}
        rows.push((r.ground,radius));
        // Exact saved route endpoint and physical frozen terrain checks.
        // Any actual new obstruction after resume is still checked at each
        // live swept substep; no pending work survives a snapshot.
        if let Some(route)=r.route(){
            if !(2..=100).contains(&route.len()){return false;}
            // A V1 mission cannot restore or save with changed/missing
            // original support/Effect geometry or forged target centres.
            if let Some(centres)=r.mission_centres(){
                if original_mission_centres(world,r.kind,m,route,frost).as_deref()!=Some(centres){return false;}
            }
            let mut last=None;let mut first=None;
            for c in route{
                let Some(dir)=frost.cell_direction(*c) else{return false;};
                let Some(ground)=earth(view,dir) else{return false;};
                // Later paid construction may block an otherwise valid
                // persisted job; keep it intact and let actual traversals
                // pause before contact. Current chassis poses above remain
                // strictly checked against all paid candidate buildings.
                if last.is_some_and(|a|distance_at_radius_m(a,dir,frost.radius_m())>20.){return false;}
                if m.tracks.is_some(){
                    let Some(heading)=last.and_then(|a| (dir*dir.dot(a)-a).try_normalize()).or_else(||initial_heading(ground))else{return false;};
                    if cold_position(world,home,r.kind,ground,m,heading,Some(frost)).is_none(){return false;}
                }else if !base_pose(world,home,ground,m,false)||!seeded_clear(world,ground,m.radius){return false;}
                first=first.or(Some(dir));last=Some(dir);
            }
            if distance_at_radius_m(first.unwrap(),last.unwrap(),frost.radius_m())>20.{return false;}
        }
    }true
}

#[cfg(test)]
mod e289_industry_geometry_tests {
    use super::*;
    use crate::global_save_adapter::planet_size::{PlanetSize,PlanetSizeProfiles};

    #[test]
    fn same_three_metre_route_and_pair_clearance_on_three_sizes(){
        for radius in [1000_f64,2000.,6250.] {
            let q=DVec3::X;let angle=3./radius;
            let next=DVec3::new(angle.cos(),angle.sin(),0.);
            assert!((distance_at_radius_m(q,next,radius)-3.).abs()<1e-8);
            assert!(clear_pair(q,1.,next,1.8,radius));
            assert!(!clear_pair(q,1.8,next,1.4,radius));
        }
    }

    #[test]
    fn exact_selected_robot_frost_profile_rejects_foreign_raster(){
        let profiles=PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        for size in PlanetSize::ALL {
            let selected=profiles.get(size);let terrain=selected.terrain(42).unwrap();
            let frost=selected.new_frost().unwrap();
            assert!(robot_frost_matches(&terrain,&frost));
            let wrong=profiles.get(if size==PlanetSize::Large{PlanetSize::Small}else{PlanetSize::Large});
            let foreign=FrostSurface::new_compact(selected.radius_m(),wrong.face_resolution()).unwrap();
            assert!(!robot_frost_matches(&terrain,&foreign));
            assert!(!robot_frost_matches(&terrain,&wrong.new_frost().unwrap()));
        }
        let old=ForestTerrain::new(42,RADIUS).unwrap();
        let old_frost=FrostSurface::new(RADIUS,FINE_FACE_RESOLUTION).unwrap();
        assert!(robot_frost_matches(&old,&old_frost));
        let selected_medium=profiles.get(PlanetSize::Medium).terrain(42).unwrap();
        assert!(!robot_frost_matches(&selected_medium,&old_frost));
    }
}


#[cfg(test)]
mod robot_body_broadphase_regressions{
    use super::*;
    #[test]
    fn exact_pair_candidates_match_full_scan_before_and_after_movement(){
        for planet in [1000.,2000.,6250.]{
            for count in [1u32,16,64]{
                let mut index=RobotBodyIndex::default();
                let mut rows=BTreeMap::new();
                let ground=|x:f64,z:f64|DVec3::new(x,planet,z).normalize()*planet;
                for i in 0..count{
                    let p=ground(f64::from(i%8)*5.-19.,f64::from(i/8)*5.-19.);
                    let r=0.65+f64::from(i%4)*0.4;
                    rows.insert(RobotId(i),(p,r));
                    index.insert_body(RobotId(i),p,r,planet).unwrap();
                }
                // Move an actual paid robot across several old/new buckets;
                // it must neither vanish nor leave a ghost duplicate.
                let at=ground(37.,-11.);
                rows.insert(RobotId(0),(at,2.1));index.insert_body(RobotId(0),at,2.1,planet).unwrap();
                assert_eq!(index.keys.len(),rows.len());
                for x in -24..=42{for z in [-22.,-18.,-11.,0.,12.,22.]{
                    let p=ground(f64::from(x),z);let r=1.15;
                    let exact=|id:RobotId|{
                        let (other,other_r)=rows[&id];
                        clear_pair(p,r,other,other_r,planet)
                    };
                    assert_eq!(index.visit(p,r,planet,|id|exact(id)).unwrap(),rows.keys().copied().all(exact));
                }}
            }
        }
    }
}
