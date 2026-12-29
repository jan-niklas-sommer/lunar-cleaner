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
use global_automation::{MAX_ROUTE_CELLS, Robot, RobotActivity, RobotId, RobotKind, WorkPermit};
use global_session_bridge::{ExternalGroundCause, ExternalGroundRead};
use robot_visuals::{Activity, ModelSet, Rig, Signal};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};
use thaw::FrostCell;
use preview_world_support::NormalHomebasePlan;
use crate::global_extended_checkpoint::station::StationBounds;

const MAX_ROBOTS:usize=64;
const YARD_M:f64=48.;
const READY_M:f64=40.;
const MAX_BLOCKERS:usize=4096;
const MAX_VERTICES:usize=400_000;
const SWEEP_STEP_M:f64=0.25;
const BODY_PAD:f64=0.08;

#[derive(Clone,Copy,Debug)]
struct Shape{radius:f64,height:f64,effect:Vec3}
// The original GLB is still the exact measured yard/save/contact contract.
// Only the new presentation set is instantiated; no duplicate chassis.
struct Model {
    asset: Handle<WorldAsset>,
    shape: Option<Shape>,
    visuals: ModelSet,
}
/// Shared only immutable deterministic vegetation rows for the current
/// actual terrain/layout. No regenerated cell vegetation per drive substep.
/// Replacing either authoritative Arc clears the entire diagnostic cache.
#[derive(Default)]
struct SeededCache{terrain:Option<Arc<ForestTerrain>>,layout:Option<Arc<ForestLayout>>,
    cells:BTreeMap<layout::NodeId,Vec<layout::VegetationAnchor>>}
#[derive(Resource)]
pub(super) struct RobotModels{small:Model,large:Model,seeded:Mutex<SeededCache>}
impl RobotModels {
    pub(super) fn load(server: &AssetServer) -> Self {
        let model = |path: &'static str, large| Model {
            asset: server.load(GltfAssetLabel::Scene(0).from_asset(path)),
            shape: None,
            visuals: ModelSet::load(server, large),
        };
        Self {
            small: model("models/bots/kleiner_roboter.glb", false),
            large: model("models/bots/grosser_roboter.glb", true),
            seeded: Mutex::default(),
        }
    }
    fn model(&self,kind:RobotKind)->&Model{match kind{RobotKind::Small=>&self.small,RobotKind::Large=>&self.large}}
    fn entry<'a>(&'a self,world:&World,kind:RobotKind)->Option<(&'a Model,Shape)>{
        let m=self.model(kind);
        if !world.resource::<AssetServer>().is_loaded_with_dependencies(m.asset.id())||world.resource::<Assets<WorldAsset>>().get(&m.asset).is_none(){return None;}
        Some((m,m.shape?))
    }
    pub(super) fn ready(world: &World) -> bool {
        world.get_resource::<Self>().is_some_and(|s| {
            [RobotKind::Small, RobotKind::Large].into_iter().all(|k| {
                s.entry(world, k)
                    .is_some_and(|(m, _)| m.visuals.ready(world))
            })
        })
    }
    pub(super) fn refresh(world:&mut World){
        if !world.contains_resource::<Self>(){return;}
        world.resource_scope(|w,mut models:Mut<Self>|{
            let server=w.resource::<AssetServer>();let scenes=w.resource::<Assets<WorldAsset>>();let meshes=w.resource::<Assets<Mesh>>();
            let m=&mut *models;
            for (model,kind) in [(&mut m.small,RobotKind::Small),(&mut m.large,RobotKind::Large)]{
                if model.shape.is_none()&&server.is_loaded_with_dependencies(model.asset.id()){
                    model.shape=scenes.get(&model.asset).and_then(|s|source_shape(s,meshes,kind));
                }
            }
        });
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
fn source_shape(scene:&WorldAsset,meshes:&Assets<Mesh>,kind:RobotKind)->Option<Shape>{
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
    for (e,m,_) in query.iter(w){
        let Some(pose)=local_pose(w,e) else{continue;};
        let mesh=meshes.get(&m.0)?;
        let Ok(VertexAttributeValues::Float32x3(vertices))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION) else{return None;};
        count=count.checked_add(vertices.len())?;if count>MAX_VERTICES{return None;}
        for p in vertices{
            let p=pose.transform_point3(Vec3::from_array(*p));if !p.is_finite(){return None;}
            radius=radius.max(f64::from(Vec2::new(p.x,p.z).length()));min_y=min_y.min(p.y);max_y=max_y.max(p.y);
        }
    }
    // Real original Ground contact, no primitive fallback or arbitrary scale.
    if count==0||!(0.1..=5.).contains(&radius)||!(-0.15..=0.1).contains(&min_y)||!(0.15..=5.).contains(&max_y)
        ||f64::from(Vec2::new(effect.x,effect.z).length())>radius+0.15{return None;}
    Some(Shape{radius:radius+BODY_PAD,height:f64::from(max_y)+BODY_PAD,effect})
}
fn shape(world:&World,kind:RobotKind)->Option<Shape>{world.get_resource::<RobotModels>()?.entry(world,kind).map(|(_,s)|s)}
fn distance_m(a:DVec3,b:DVec3)->f64{
    global_supply::surface_distance(a,b,RADIUS).unwrap_or(f64::INFINITY)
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
fn base_pose(world:&World,home:DVec3,ground:DVec3,shape:Shape,live:bool)->bool{
    let Some(view)=world.get_resource::<WorldView>() else{return false;};
    let Some(dir)=ground.try_normalize() else{return false;};
    if !view.layout.matches_terrain(&view.terrain)||distance_m(home,dir)+shape.radius>YARD_M
        ||view.layout.village_near(dir,shape.radius+0.3).is_some()
        ||!native_gas::NativeGasSites::clear_of_reserved(world,ground,shape.radius)
        ||earth(view,dir).is_none_or(|p|p.distance(ground)>0.035){return false;}
    let Some(frame)=radial_frame(ground) else{return false;};
    if live{
        let Some(center)=view.center else{return false;};
        if distance_m(center,dir)+shape.radius+1.>READY_M{return false;}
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
            let margin=match a.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,VegetationKind::Deadwood=>2.8,_=>1.5};
            if distance_m(dir,a.direction)<radius+margin*a.scale_hint{return false;}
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
    let mut q=world.try_query::<(Entity,&GlobalTransform,&Mesh3d,&SceneContactTag,Option<&InheritedVisibility>,Option<&Aabb>)>()?;
    let mut rows=Vec::new();
    for (entity,tr,_,tag,visible,aabb) in q.iter(world){
        if !matches!(tag,SceneContactTag::SolidBlocker)||visible.is_some_and(|v|!v.get())||robot_entity(world,entity).is_some(){continue;}
        let origin=pilot.frame.local_to_body(tr.translation().as_dvec3());
        if distance_m(home,origin.normalize())>YARD_M+30.{continue;}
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
fn clear_static(world:&World,home:DVec3,ground:DVec3,shape:Shape,blockers:&[Blocker])->bool{
    if !base_pose(world,home,ground,shape,true)||!seeded_clear(world,ground,shape.radius)
        ||world.get_resource::<native_industry_scene::IndustryPresentation>().is_some_and(|p|p.blocks_ground(ground,shape.radius)){return false;}
    let c=ground+ground.normalize()*shape.height*0.5;
    let r=(shape.radius*shape.radius+shape.height*shape.height*0.25).sqrt();
    blockers.iter().all(|b|c.distance(b.center)>=r+b.radius)
}
fn clear_pair(a:DVec3,ar:f64,b:DVec3,br:f64)->bool{
    distance_m(a.normalize(),b.normalize())>=ar+br
}
#[derive(Clone,Copy)]
struct Position{kind:RobotKind,ground:DVec3,shape:Shape,ready:bool}
struct Resident {
    root: Entity,
    position: Position,
    heading: DVec3,
    prepared: bool,
    moved: bool,
    rig: Rig,
    stand: native_ground::Stand,
    correction: Transform,
    pending: Option<(LocalFrame, Signal)>,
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
#[derive(Resource)]
pub(super) struct RobotPresentation {
    rows: BTreeMap<RobotId, Resident>,
    ground: native_ground::Cache,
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

impl RobotPresentation {
    fn empty() -> Self {
        Self {
            rows: default(),
            ground: default(),
        }
    }

    fn finish(&mut self, world: &mut World) -> Result<(), String> {
        self.ground.begin();
        for r in self.rows.values_mut() {
            let Some((pose, signal)) = r.pending.take() else {
                continue;
            };
            if signal.visible && let Some(pads) = r.rig.pads() {
                let correction = r
                    .stand
                    .sample(&mut self.ground, world, pose, pads)
                    .unwrap_or(Transform::IDENTITY);
                r.rig.seat(world, correction)?;
                r.correction = correction;
            }
            let seat = r.correction;
            let reach = (r.position.shape.height + SNOW_M) as f32;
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

    pub(super) fn clear(&mut self, world: &mut World) {
        self.ground = default();
        for (_, r) in std::mem::take(&mut self.rows) {
            if let Ok(e) = world.get_entity_mut(r.root) {
                e.despawn();
            }
        }
    }
    /// Current exact paid robot rows, actual imported root and the same
    /// Frost-raised chassis transform used by presentation. A far original
    /// robot may legitimately be hidden; it is still an actual paid row.
    pub(super) fn combined_rows_current(&self,world:&World,frame:LocalFrame,frost:&FrostSurface,
        robots:&BTreeMap<RobotId,Robot>,deep:bool)->bool{
        let Some(view)=world.get_resource::<WorldView>()else{return false;};
        if !RobotModels::ready(world)||self.rows.len()!=robots.len(){return false;}
        robots.iter().all(|(&id,robot)|{
            let Some(r)=self.rows.get(&id)else{return false;};let Some((model,shape))=world.get_resource::<RobotModels>().and_then(|b|b.entry(world,robot.kind))else{return false;};
            let Some(up)=robot.ground.try_normalize()else{return false;};let Some(depth)=frost.frost_at(up).map(|v|SNOW_M*f64::from(v)/255.)else{return false;};
            let Some(pose)=headed_frame(robot.ground+up*depth,r.heading).or_else(||radial_frame(robot.ground+up*depth))else{return false;};
            let expected=global_decor_render::DecorBodyPose::from_frame(pose).transform(frame).compute_affine();
            let visible=view.center.is_some_and(|c|distance_m(c,up)+r.position.shape.radius<=READY_M);
            robot.id==id&&r.position.kind==robot.kind&&r.position.ground==robot.ground&&r.prepared&&r.position.ready
                &&r.position.shape.radius.to_bits()==shape.radius.to_bits()&&r.position.shape.height.to_bits()==shape.height.to_bits()&&r.position.shape.effect==shape.effect
                &&world.get::<RobotResident>(r.root).is_some_and(|q|q.0==id)
                &&native_instances::current(world, r, model, expected, visible, deep)
        })
    }
    /// Actual current paid chassis against the measured original station
    /// sweeps, not an all-robots-exist veto. Same reserved ground clearance
    /// and conservative original hull height used during physical travel.
    pub(super) fn station_safety_clear(&self,plan:&NormalHomebasePlan,safety:&[StationBounds])->bool{
        self.rows.values().all(|r|{
            let radius=r.position.shape.radius+SWEEP_STEP_M*0.5;
            if plan.blocks_unrelated(r.position.ground,radius){return false;}
            let mut foot=plan.base().frame.to_local(r.position.ground);foot.y-=0.15+BODY_PAD;
            let height=r.position.shape.height+SNOW_M+0.15+2.*BODY_PAD;
            foot.is_finite()&&safety.iter().all(|s|!s.contains_body(foot,radius,height))
        })
    }
    pub(super) fn ready_for_audio(&self,id:RobotId,actual_ground:DVec3)->bool{
        self.rows.get(&id).is_some_and(|r|r.position.ready&&r.moved&&r.position.ground==actual_ground)
    }
    pub(super) fn blocks_ground(&self,point:DVec3,clearance:f64)->bool{
        self.rows.values().any(|r|!clear_pair(point,clearance,r.position.ground,r.position.shape.radius))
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
            let shape=r.position.shape;
            let horizontal=shape.radius+horizontal_radius;
            if distance_m(point,r.position.ground)>=horizontal{return false;}
            let base=r.position.ground.length();
            // The import rejects min_y below -0.15; use that conservative
            // authored-ground bound and the same measured top/padding.
            let curve=horizontal*horizontal/RADIUS;
            let low=base-0.15-BODY_PAD-curve;
            let high=base+shape.height+SNOW_M+curve;
            h+vertical_half>=low&&h-vertical_half<=high
        })
    }
    /// Cheap UI-only actual availability; an action separately constructs
    /// the complete current physical witness before any purchase/order.
    pub(super) fn control_available(world:&World,play:&NativeSessionPlay,id:RobotId)->bool{
        let b=&play.bridge;
        if b.role()!=SessionRole::Solo||b.fault().is_some()||play.fatal_visual||!play.history_ready||!play.snow_ready
            ||!b.runtime().movement().grounded()||!RobotModels::ready(world)
            ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return false;}
        let Some(pilot)=world.get_resource::<Pilot>() else{return false;};
        let Some(center)=world.get_resource::<WorldView>().and_then(|v|v.center) else{return false;};
        if play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||b.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp{return false;}
        world.get_resource::<Self>().and_then(|r|r.rows.get(&id)).is_some_and(|r|r.position.ready
            &&distance_m(b.runtime().movement().foot_body(),r.position.ground)<=25.
            &&distance_m(center,r.position.ground)+r.position.shape.radius+1.<=READY_M)
    }
    pub(super) fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        frost: &FrostSurface,
        robots: &BTreeMap<RobotId, Robot>,
    ) -> Result<(), String> {
        if robots.len() > MAX_ROBOTS || self.rows.keys().any(|id| !robots.contains_key(id)) {
            return Err("robot owner replacement must clear original roots".into());
        }
        for (&id, robot) in robots {
            let (m, s) = world
                .get_resource::<RobotModels>()
                .and_then(|b| b.entry(world, robot.kind))
                .ok_or("actual original robot art unavailable")?;
            if !self.rows.contains_key(&id) {
                let visuals = m.visuals.clone();
                let f = radial_frame(robot.ground).ok_or("invalid paid robot ground")?;
                let heading = -(f.local_to_body(DVec3::Z) - f.origin_body()).normalize();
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
                        position: Position {
                            kind: robot.kind,
                            ground: robot.ground,
                            shape: s,
                            ready: false,
                        },
                        heading,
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
            let travel_m = distance_m(old, up);
            r.moved = travel_m > 1e-6;
            if r.moved
                && let Some(h) = travel
            {
                // Signed turn on the planet tangent, never a camera or origin shift.
                r.rig
                    .heading_change(up.dot(r.heading.cross(h)).atan2(r.heading.dot(h)) as f32);
                r.heading = h;
            }
            let snow =
                SNOW_M * f64::from(frost.frost_at(up).ok_or("actual robot snow missing")?) / 255.;
            let pose = headed_frame(robot.ground + up * snow, r.heading)
                .or_else(|| radial_frame(robot.ground + up * snow))
                .ok_or("bad robot render pose")?;
            let transform = global_decor_render::DecorBodyPose::from_frame(pose).transform(frame);
            if world.get::<Transform>(r.root) != Some(&transform) {
                world.entity_mut(r.root).insert(transform);
            }
            r.position.ground = robot.ground;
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
                    .is_some_and(|c| distance_m(c, up) + r.position.shape.radius <= READY_M);
            r.pending = r.position.ready.then(|| {
                let signal = Signal {
                    dt_s: world.resource::<Time>().delta_secs(),
                    travel_m: if r.moved { travel_m as f32 } else { 0. },
                    activity: robot.activity.into(),
                    confirmed_m2: robot.last_confirmed_m2,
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
/// Short-lived coherent witness. Mutable reservation positions reflect only
/// the current canonical traversal proposals, never persisted robot ownership.
pub(super) struct RobotScene<'a>{
    world:&'a World,home:DVec3,identity:replica::WorldIdentity,
    source:u64,actor:DVec3,frame:Option<u64>,blocks:Vec<Blocker>,station_plan:Option<&'a NormalHomebasePlan>,
    fleet:native_fleet::NativeFleetBodyRead,
    positions:RefCell<BTreeMap<RobotId,Position>>,permitted:RefCell<BTreeSet<RobotId>>,
    observed:RefCell<BTreeSet<RobotId>>,
}
impl<'a> RobotScene<'a>{
    pub(super) fn current(world:&'a World,play:&NativeSessionPlay,home:DVec3)->Option<Self>{
        let body=native_fleet::NativeFleetBodyRead::current(world,play).ok()?;
        Self::current_with_fleet_body(world,play,home,body)
    }
    pub(super) fn current_with_fleet_body(world:&'a World,play:&NativeSessionPlay,home:DVec3,
        fleet:native_fleet::NativeFleetBodyRead)->Option<Self>{
        // Initial native robots are Solo-only: unreplicated robot colliders
        // must never be invisible to an actual cooperative guest.
        let b=&play.bridge;
        if b.role()!=SessionRole::Solo||!fleet.matches(b)||b.fault().is_some()||play.fatal_visual||!play.history_ready||!play.snow_ready||!RobotModels::ready(world){return None;}
        let station_plan=if b.station_solo_world().is_some(){Some(native_homebase::selected_station_reservation(world,b)?)}else{None};
        let home=if let Some(plan)=station_plan{plan.base().frame.origin.try_normalize()?}else{home};
        let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let center=view.center?;
        if play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||b.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
            ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,center,pilot.frame,READY_M){return None;}
        let actor=b.runtime().movement().foot_body();
        let positions=world.get_resource::<RobotPresentation>()?.rows.iter().map(|(id,r)|(*id,r.position)).collect();
        Some(Self{world,home,identity:b.extended_world_identity()?,source:b.source_sequence()?,actor,
            frame:b.extended_active_frame().map(|f|f.frame),blocks:blockers(world,home)?,fleet,station_plan,
            positions:RefCell::new(positions),permitted:RefCell::new(BTreeSet::new()),observed:RefCell::new(BTreeSet::new())})
    }
    fn bound(&self,b:&GlobalSessionBridge)->bool{b.role()==SessionRole::Solo&&b.extended_world_identity()==Some(self.identity)
        &&b.source_sequence()==Some(self.source)&&b.fault().is_none()}
    fn clear(&self,skip:Option<RobotId>,ground:DVec3,shape:Shape)->bool{
        self.station_plan.is_none_or(|p|!p.blocks_unrelated(ground,shape.radius+SWEEP_STEP_M*0.5))
            &&clear_static(self.world,self.home,ground,shape,&self.blocks)&&clear_pair(ground,shape.radius,self.actor,0.35)
            &&!robot_fleet_overlap(&self.fleet,ground,shape)
            &&self.positions.borrow().iter().all(|(id,p)|Some(*id)==skip||clear_pair(ground,shape.radius,p.ground,p.shape.radius))
    }
    pub(super) fn spawn_available(&self,kind:RobotKind,ground:DVec3)->bool{
        shape(self.world,kind).is_some_and(|m|self.clear(None,ground,m))
    }
    pub(super) fn purchase_access(&self,b:&GlobalSessionBridge,kind:RobotKind,ground:DVec3)->bool{
        self.bound(b)&&b.runtime().movement().grounded()&&distance_m(self.actor.normalize(),ground.normalize())<=25.
            &&self.spawn_available(kind,ground)
    }
    pub(super) fn control(&self,b:&GlobalSessionBridge,id:RobotId)->bool{
        self.bound(b)&&b.runtime().movement().grounded()&&self.positions.borrow().get(&id).is_some_and(|p|p.ready
            &&distance_m(self.actor.normalize(),p.ground.normalize())<=25.)
    }
    fn segment(&self,id:RobotId,shape:Shape,from:DVec3,towards:DVec3)->Option<DVec3>{
        let view=self.world.get_resource::<WorldView>()?;
        let a=from.try_normalize()?;let b=towards.try_normalize()?;let dist=distance_m(a,b);
        let n=(dist/SWEEP_STEP_M).ceil().max(1.) as usize;
        if n>128||!dist.is_finite(){return None;}
        let mut last=None;
        for i in 0..=n{
            let d=a.lerp(b,i as f64/n as f64).try_normalize()?;let p=earth(view,d)?;
            if !self.clear(Some(id),p,shape){return None;}last=Some(p);
        }last
    }
    pub(super) fn verify_route(&self,b:&GlobalSessionBridge,id:RobotId,frost:&FrostSurface,cells:&[FrostCell])->bool{
        if !self.control(b,id)||!(2..=MAX_ROUTE_CELLS.min(100)).contains(&cells.len()){return false;}
        let p=match self.positions.borrow().get(&id).copied(){Some(p)=>p,None=>return false};
        let mut dirs=Vec::with_capacity(cells.len());
        for c in cells{let Some(d)=frost.cell_direction(*c) else{return false;};dirs.push(d);}
        if !cells.iter().any(|c|frost.frost_cell(*c).is_some_and(|v|v>0)){return false;}
        if self.segment(id,p.shape,p.ground,dirs[0]).is_none(){return false;}
        for i in 0..dirs.len(){
            let a=dirs[i];let z=dirs[(i+1)%dirs.len()];
            if distance_m(a,z)>20.||self.segment(id,p.shape,a,z).is_none(){return false;}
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
        if !self.verify_route(b,id,frost,&cells){return Err("robot sweep blocked, already clear or outside actual streamed yard".into());}
        Ok(cells)
    }
    pub(super) fn permits(&self,b:&GlobalSessionBridge,tick:u64,dt:f64,robots:&BTreeMap<RobotId,Robot>)->Result<Vec<WorkPermit>,String>{
        if !self.bound(b)||self.frame!=Some(tick)||b.extended_active_frame().is_none_or(|f|f.frame!=tick||f.simulated_dt_s.to_bits()!=dt.to_bits()){
            return Err("foreign robot frame".into());
        }
        self.permitted.borrow_mut().clear();self.observed.borrow_mut().clear();
        // Newly purchased (not yet imported) rows are known to the owner;
        // never allow other robots through them or grant work before import.
        let mut positions=self.positions.borrow_mut();
        if positions.keys().any(|id|!robots.contains_key(id)){return Err("foreign robot presentation state".into());}
        for (&id,r) in robots{
            let model=shape(self.world,r.kind).ok_or("actual paid robot model missing")?;
            let ready=positions.get(&id).is_some_and(|p|p.kind==r.kind&&p.ready&&p.ground==r.ground);
            positions.insert(id,Position{kind:r.kind,ground:r.ground,shape:model,ready});
        }
        drop(positions);
        let mut permits=Vec::new();
        // Current frozen profiles specify no kW/litre burn requirement.
        // No made-up supply conversion: active, loaded, supported and
        // assigned robot receives only this owner frame's real seconds.
        for (&id,r) in robots{
            if r.job().is_none()||r.activity==RobotActivity::Paused{continue;}
            if self.positions.borrow().get(&id).is_some_and(|p|p.ready)
                &&shape(self.world,r.kind).is_some_and(|m|self.clear(Some(id),r.ground,m)){
                self.permitted.borrow_mut().insert(id);permits.push(WorkPermit{robot:id,seconds:dt});
            }
        }Ok(permits)
    }
    pub(super) fn traverse(&self,id:RobotId,kind:RobotKind,from:DVec3,towards:DVec3,seconds:f64)->Option<DVec3>{
        if !seconds.is_finite()||seconds<=0.||!self.permitted.borrow().contains(&id){return None;}
        let p=self.positions.borrow().get(&id).copied()?;
        if p.kind!=kind||p.ground!=from||!p.ready{return None;}
        let next=self.segment(id,p.shape,from,towards)?;
        self.positions.borrow_mut().get_mut(&id)?.ground=next;Some(next)
    }
    /// Real authored Effect anchor from the reached chassis pose, radial
    /// first contact against canonical snow/earth and all current blockers.
    /// No hit -> no WorkIntent, no replacement cone or synthetic payout.
    pub(super) fn contact(&self,id:RobotId,kind:RobotKind,from:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{
        if !self.permitted.borrow().contains(&id){return None;}
        let p=self.positions.borrow().get(&id).copied()?;
        if p.kind!=kind||p.ground!=reached||!p.ready{return None;}
        let view=self.world.get_resource::<WorldView>()?;
        let up=reached.try_normalize()?;let old=from.try_normalize()?;
        let heading=(up*up.dot(old)-old).try_normalize()?;
        let depth=SNOW_M*f64::from(frost.frost_at(up)?)/255.;
        let pose=headed_frame(reached+up*depth,heading)?;
        let origin=pose.local_to_body(p.shape.effect.as_dvec3());
        let down=-origin.try_normalize()?;
        let reach=p.shape.height+SNOW_M;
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
            let center=q.ground+q.ground.normalize()*q.shape.height*0.5;
            let radius=(q.shape.radius*q.shape.radius+q.shape.height*q.shape.height*0.25).sqrt();
            if let Some(d)=ray_sphere(center,radius){stop=Some(stop.map_or(d,|old|old.min(d)));}
        }}
        if let Some(d)=ray_sphere(self.actor+self.actor.normalize()*0.8,0.9){stop=Some(stop.map_or(d,|old|old.min(d)));}
        if self.fleet.blocks_body(origin+down*reach*0.5,0.05,reach*0.5){return None;}
        let hit=global_heat::first_ground_contact(&view.terrain,frost,SNOW_M,origin,down,reach,stop)?;
        if !frost.frost_at(hit.direction).is_some_and(|v|v>0){return None;}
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
fn robot_fleet_overlap(fleet:&native_fleet::NativeFleetBodyRead,ground:DVec3,shape:Shape)->bool{
    let low=-0.15-BODY_PAD;let high=shape.height+SNOW_M;
    let Some(up)=ground.try_normalize()else{return true;};
    fleet.blocks_body(ground+up*(low+high)*0.5,shape.radius,(high-low)*0.5)
}
/// Cold save/restore does not depend on observer-loaded render chunks.
pub(super) fn saved_robot(world:&World,home:DVec3,_id:RobotId,kind:RobotKind,ground:DVec3)->bool{
    shape(world,kind).is_some_and(|m|base_pose(world,home,ground,m,false)&&seeded_clear(world,ground,m.radius))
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
    if robots.len()>MAX_ROBOTS||!RobotModels::ready(world)||!plan.matches(&view.terrain,&view.layout){return false;}
    for (&id,r) in robots{
        let Some(model)=shape(world,r.kind)else{return false;};let radius=model.radius+SWEEP_STEP_M*0.5;
        if id!=r.id||plan.blocks_unrelated(r.ground,radius){return false;}
        if let Some(route)=r.route(){
            if !(2..=100).contains(&route.len()){return false;}
            let Some(dirs)=route.iter().map(|c|frost.cell_direction(*c)).collect::<Option<Vec<_>>>()else{return false;};
            for i in 0..dirs.len(){
                let a=dirs[i];let b=dirs[(i+1)%dirs.len()];let dist=distance_m(a,b);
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
        let Some(m)=shape(world,r.kind) else{return false;};
        if !saved_robot(world,home,id,r.kind,r.ground)||live_body.as_ref().is_some_and(|b|robot_fleet_overlap(b,r.ground,m))
            ||!native_industry_scene::saved_clear_of_buildings(world,buildings,r.ground,m.radius)
            ||rows.iter().any(|(ground,radius)|!clear_pair(r.ground,m.radius,*ground,*radius)){return false;}
        rows.push((r.ground,m.radius));
        // Exact saved route endpoint and physical frozen terrain checks.
        // Any actual new obstruction after resume is still checked at each
        // live swept substep; no pending work survives a snapshot.
        if let Some(route)=r.route(){
            if !(2..=100).contains(&route.len()){return false;}
            let mut last=None;let mut first=None;
            for c in route{
                let Some(dir)=frost.cell_direction(*c) else{return false;};
                let Some(ground)=earth(view,dir) else{return false;};
                // Later paid construction may block an otherwise valid
                // persisted job; keep it intact and let actual traversals
                // pause before contact. Current chassis poses above remain
                // strictly checked against all paid candidate buildings.
                if !base_pose(world,home,ground,m,false)||!seeded_clear(world,ground,m.radius)
                    ||last.is_some_and(|a|distance_m(a,dir)>20.){return false;}
                first=first.or(Some(dir));last=Some(dir);
            }
            if distance_m(first.unwrap(),last.unwrap())>20.{return false;}
        }
    }true
}
