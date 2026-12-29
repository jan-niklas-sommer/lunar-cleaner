//! E264 actual current roof coverage from the existing E246 authored room and
//! its currently active original base GLB. Presentation only; no new collider,
//! frost, clock or game state. Unknown and open portals are never called sealed.
use super::*;
use preview_world_support::{BuildingFrame,WeatherSupportSite,OriginalShelterCandidate,OriginalShelterKind,NormalStationWing};
use native_homebase::{OriginalRoofSource,OriginalRoofPrimitive,propagated_affine_matches,roof_asset_path};
use global_extended_owner::ExtendedSessionOwner;
use bevy::{ecs::system::SystemParam,math::Affine3A,mesh::{Indices,PrimitiveTopology,VertexAttributeValues},
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use preview_world_placements::PlacementId;
use global_decor_render::DecorScene;
use global_decor_stream::DecorId;

#[derive(Clone,Copy)]
struct RoofTriangle {
    generation:u64,id:PlacementId,scene:Entity,building:BuildingFrame,vertices:[DVec3;3],
}
impl RoofTriangle {
    fn covers(self,eye:DVec3,roof_min_y:f64)->bool {
        let q=self.building.to_local(eye);
        let [a,b,c]=self.vertices;let v=b-a;let w=c-a;let p=q-a;
        let det=v.x*w.z-v.z*w.x;
        if !det.is_finite()||det.abs()<1e-8{return false;}
        let u=(p.x*w.z-p.z*w.x)/det;let t=(v.x*p.z-v.z*p.x)/det;
        let height=a.y+u*v.y+t*w.y;
        u>=0.&&t>=0.&&u+t<=1.&&height.is_finite()&&height>=roof_min_y&&height>q.y+0.20
    }
}
fn active_base_scene(decor:&GlobalDecorBridge,id:PlacementId)->Option<Entity> {
    let p=decor.decor().presence(DecorId::Building(id))?;p.visible?;p.active_main
}

/// The exact original accepted triangle stays in the ORIGINAL building frame,
/// not a stale floating origin. This cache is only optical and shares the
/// existing village probe budget. The immutable pin identifies the owner;
/// the actual current three vertices and live handles must still agree.
#[derive(Clone,Copy)]
struct OriginalProof{generation:u64,kind:OriginalShelterKind,source:OriginalRoofSource,path:&'static str,pin:u64,
    frame:BuildingFrame,primitive:OriginalRoofPrimitive,index:usize,vertices:[DVec3;3]}
impl OriginalProof{
    fn candidate_current(self,generation:u64,c:OriginalShelterCandidate,eye:DVec3,grounded:bool)->bool{
        if self.generation!=generation||self.kind!=c.kind||self.path!=c.source_path||self.pin!=c.source_fnv64||self.frame!=c.frame
            ||matches!(c.kind,OriginalShelterKind::StationWing(NormalStationWing::Hangar))&&!grounded{return false;}
        let q=c.frame.to_local(eye);let [a,b,d]=self.vertices;let v=b-a;let w=d-a;let t=q-a;
        let det=v.x*w.z-v.z*w.x;let norm=v.cross(w);
        if !det.is_finite()||det.abs()<1e-8||!norm.try_normalize().is_some_and(|n|n.y.abs()>=0.35){return false;}
        let u=(t.x*w.z-t.z*w.x)/det;let v_=(v.x*t.z-v.z*t.x)/det;
        let height=a.y+u*v.y+v_*w.y;
        u>=0.&&v_>=0.&&u+v_<=1.&&height.is_finite()&&height>q.y+0.20&&height>=c.roof_min_y&&height<=c.roof_max_y
    }
    fn geometry_current(self,mesh:&Mesh,pose:Affine3A)->bool{
        original_triangle(mesh,self.index,pose).is_some_and(|vertices|self.vertices.into_iter().zip(vertices)
            .all(|(a,b)|a.distance_squared(b)<=0.002_f64.powi(2)))
    }
}
fn original_triangle(mesh:&Mesh,index:usize,pose:Affine3A)->Option<[DVec3;3]>{
    if mesh.primitive_topology()!=PrimitiveTopology::TriangleList||!pose.is_finite(){return None;}
    let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
    let i=index.checked_mul(3)?;let ids=mesh.try_indices_option().ok()?;
    let vertex=|j:usize|->Option<DVec3>{
        let id=match ids{Some(Indices::U16(v))=>usize::from(*v.get(j)?),Some(Indices::U32(v))=>*v.get(j)? as usize,None=>j};
        let v=pose.transform_point3(Vec3::from_array(*p.get(id)?)).as_dvec3();v.is_finite().then_some(v)
    };
    Some([vertex(i)?,vertex(i.checked_add(1)?)?,vertex(i.checked_add(2)?)?])
}
/// Cheap current Update read. Root/instance and one actual original primitive
/// are checked without another world tree scan or full geometry raycast. Its
/// stable BodyPose and leaf-relative affine survive an ordinary frame rebase;
/// the exact previous propagated pair must still be coherent and visible.
#[derive(SystemParam)]
pub(super) struct OriginalRoofRead<'w,'s>{
    roots:Query<'w,'s,(&'static BodyPose,&'static WorldAssetRoot,&'static WorldInstance,&'static GlobalTransform),With<SolidSceneRoot>>,
    nodes:Query<'w,'s,(Option<&'static Transform>,Option<&'static ChildOf>,Option<&'static Visibility>,Option<&'static InheritedVisibility>)>,
    primitives:Query<'w,'s,(&'static Mesh3d,&'static MeshMaterial3d<StandardMaterial>,&'static SceneContactTag,&'static GlobalTransform)>,
    meshes:Res<'w,Assets<Mesh>>,materials:Res<'w,Assets<StandardMaterial>>,assets:Res<'w,AssetServer>,instances:Res<'w,WorldInstanceSpawner>,
    base:Option<Res<'w,native_homebase::NativeNormalHomebase>>,station:Option<Res<'w,native_station::NativeStationInspection>>,
    owner:Option<Res<'w,ExtendedSessionOwner>>,bank:Option<Res<'w,VerifiedOwnerTreeBank>>,
    cabin:native_fleet::FleetCabinRead<'w,'s>,
}
impl OriginalRoofRead<'_, '_>{
    /// One actual currently occupied original cabin source, independently
    /// witnessed by the existing Fleet. Never alter the building/exterior
    /// classifier or infer cover just from a seat flag.
    pub(super) fn fleet_coverage(&self,play:&NativeSessionPlay,fleet:&fleet::Fleet,pilot:&Pilot,view:&WorldView,camera:&Transform)->Option<f32>{
        self.cabin.coverage(play,fleet,pilot,view,camera)
    }
    fn current(&self,proof:OriginalProof,candidate:OriginalShelterCandidate,bridge:&GlobalSessionBridge,frame:LocalFrame)->Option<()> {
        if bridge.scene_world_identity()!=Some(proof.source.world){return None;}
        let owner_current=match proof.kind{
            OriginalShelterKind::NormalBase=>native_homebase::weather_roof_owner_current(self.base.as_deref()?,proof.source,candidate,
                bridge,self.owner.as_deref(),self.bank.as_deref()),
            OriginalShelterKind::StationWing(_)=>native_station::weather_roof_owner_current(self.station.as_deref()?,proof.source,candidate,
                bridge,self.owner.as_deref()?),
        };
        if !owner_current{return None;}
        let root=proof.source.root;let(physical,asset,instance,root_global)=self.roots.get(root).ok()?;
        if asset.0.id()!=proof.source.scene||physical.origin!=proof.frame.origin||physical.x!=proof.frame.right
            ||physical.y!=proof.frame.up||physical.z!=proof.frame.back||physical.scale!=Vec3::ONE
            ||!self.instances.instance_is_ready(**instance)||!self.assets.is_loaded_with_dependencies(asset.0.id())
            ||!roof_asset_path(&self.assets,asset.0.id(),proof.path,|l|l=="Scene0"){return None;}
        let(t,parent,vis,inherited)=self.nodes.get(root).ok()?;
        if parent.is_some()||vis!=Some(&Visibility::Inherited)||inherited!=Some(&InheritedVisibility::VISIBLE)
            ||!propagated_affine_matches(t?.compute_affine(),physical.transform(frame).compute_affine()){return None;}
        let p=proof.primitive;let(mesh,material,tag,global)=self.primitives.get(p.entity).ok()?;
        if mesh.0.id()!=p.mesh||material.0.id()!=p.material||*tag!=SceneContactTag::SolidBlocker{return None;}
        let mat=self.materials.get(p.material)?;
        if !matches!(mat.alpha_mode,AlphaMode::Opaque)||mat.specular_transmission!=0.{return None;}
        let mut local=Affine3A::IDENTITY;let mut entity=p.entity;
        for _ in 0..64{
            if entity==root{
                return (propagated_affine_matches(local,p.pose)&&propagated_affine_matches(global.affine(),root_global.affine()*local)
                    &&proof.geometry_current(self.meshes.get(p.mesh)?,local)).then_some(());
            }
            let(t,parent,vis,inherited)=self.nodes.get(entity).ok()?;
            if vis==Some(&Visibility::Hidden)||inherited!=Some(&InheritedVisibility::VISIBLE){return None;}
            if let Some(t)=t{local=t.compute_affine()*local;}
            entity=parent?.parent();
        }
        None
    }
}
fn original_source(world:&World,c:OriginalShelterCandidate,frame:LocalFrame)->Option<OriginalRoofSource>{
    match c.kind{OriginalShelterKind::NormalBase=>native_homebase::weather_roof_source(world,c,frame),
        OriginalShelterKind::StationWing(_)=>native_station::weather_roof_source(world,c,frame)}
}
fn original_primitives(world:&World,kind:OriginalShelterKind,source:OriginalRoofSource,only:Option<Entity>)->Vec<OriginalRoofPrimitive>{
    match kind{OriginalShelterKind::NormalBase=>native_homebase::weather_roof_primitives(world,source,only),
        OriginalShelterKind::StationWing(_)=>native_station::weather_roof_primitives(world,source,only)}
}
#[derive(Resource,Default)]
pub(super) struct RoofWitnessState {proof:Option<RoofTriangle>,original:Option<OriginalProof>,next_probe_s:f64}
impl RoofWitnessState {
    /// A real roof-covered room uses the existing E264 artistic attenuation
    /// target. All E246 doors in this current contract are fixed open, so this
    /// is deliberately not a sealed-room claim or an atmospheric simulation.
    pub(super) fn coverage(&self,generation:u64,site:WeatherSupportSite,eye:DVec3,decor:Option<&GlobalDecorBridge>)->Option<f32> {
        match site {
            WeatherSupportSite::Exterior=>Some(0.),
            WeatherSupportSite::InteriorCandidate{id,frame,roof_min_y}=>self.proof.filter(|r|
                r.generation==generation&&r.id==id&&r.building==frame
                &&decor.and_then(|d|active_base_scene(d,id))==Some(r.scene)&&r.covers(eye,roof_min_y)).map(|_|0.85),
            WeatherSupportSite::Uncertain=>None,
        }
    }
    /// Existing village/exterior semantics remain unchanged for other optical
    /// adapters. Only the weather presenter consumes this proven auxiliary
    /// room; an uncertain/missing paid or original source stays unknown.
    pub(super) fn coverage_with_original(&self,generation:u64,site:WeatherSupportSite,candidate:Option<OriginalShelterCandidate>,
        eye:DVec3,grounded:bool,decor:Option<&GlobalDecorBridge>,bridge:&GlobalSessionBridge,frame:LocalFrame,
        actual:&OriginalRoofRead<'_, '_>)->Option<f32>{
        if site!=WeatherSupportSite::Uncertain{return self.coverage(generation,site,eye,decor);}
        let c=candidate?;let proof=self.original?;
        (proof.candidate_current(generation,c,eye,grounded)&&actual.current(proof,c,bridge,frame).is_some()).then_some(c.coverage_cap)
    }
}
/// Reuse original tagged triangles from just the real active base scene. The
/// body-space triangle is reusable while the camera projection is still on it.
/// Only near a true authored room core, at most four new probes per second,
/// bounded descendants, no additional world/render scan on outdoor frames.
pub(super) fn tick(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>) {
    let current=(||{
        let state=world.get_resource::<NativeVisualSession>()?;
        if !state.active||!state.weather_assets||!world.resource::<cozy_menu::FieldState>().is_hidden()
            ||world.resource::<native_interface::NativeMapFrame>().blocks_input()
            ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
        let play=world.get_resource::<NativeSessionPlay>()?;
        let pilot=world.resource::<Pilot>();let view=world.resource::<WorldView>();
        if view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(pilot.frame)||play.fatal_visual
            ||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some(){return None;}
        let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
        let eye=DVec3::from_array(body.camera_origin);
        let site=view.support.weather_support_site(eye);
        let decor=world.get_resource::<GlobalDecorBridge>()?;
        if !decor.local_ready_current(world,pilot.dir,pilot.frame,10.) {return None;}
        let now=world.resource::<Time>().elapsed_secs_f64();
        let target=match site{
            WeatherSupportSite::InteriorCandidate{id,frame:building,roof_min_y}=>{
                let scene=active_base_scene(decor,id)?;let stamp=world.get::<DecorScene>(scene)?;
                if stamp.id!=DecorId::Building(id)||stamp.frost{return None;}
                RoofTarget::Village{id,building,roof_min_y,scene}
            }
            WeatherSupportSite::Uncertain=>{
                let c=view.support.original_shelter_candidate(eye)?;
                if play.object_stamp.is_none()||play.bridge.confirmed_object_read()?.presentation_stamp()!=play.object_stamp
                    ||play.bridge.guest_session()!=play.object_guest_session
                    ||matches!(c.kind,OriginalShelterKind::StationWing(NormalStationWing::Hangar))&&!body.grounded{return None;}
                let source=original_source(world,c,pilot.frame)?;
                RoofTarget::Original{candidate:c,source,grounded:body.grounded}
            }
            WeatherSupportSite::Exterior=>return None,
        };
        Some((state.generation,eye,target,pilot.frame,now))
    })();
    let Some((generation,eye,target,frame,now))=current else {
        let mut state=world.resource_mut::<RoofWitnessState>();state.proof=None;state.original=None;return;
    };
    let (id,building,roof_min_y,scene)=match target{
        RoofTarget::Village{id,building,roof_min_y,scene}=>{
            world.resource_mut::<RoofWitnessState>().original=None;(id,building,roof_min_y,scene)
        }
        RoofTarget::Original{candidate,source,grounded}=>{
            original_tick(world,contacts,generation,eye,candidate,source,grounded,frame,now);return;
        }
    };
    let state=world.resource::<RoofWitnessState>();
    if state.proof.is_some_and(|r|r.generation==generation&&r.id==id&&r.scene==scene&&r.building==building&&r.covers(eye,roof_min_y)){return;}
    if !now.is_finite()||now<state.next_probe_s {world.resource_mut::<RoofWitnessState>().proof=None;return;}
    {let mut state=world.resource_mut::<RoofWitnessState>();state.proof=None;state.next_probe_s=now+0.25;}
    let mut members=std::collections::BTreeSet::<Entity>::new();let mut stack=vec![scene];
    while let Some(e)=stack.pop(){
        if !members.insert(e)||members.len()>4096{return;}
        if let Some(children)=world.get::<Children>(e){stack.extend(children.iter());}
    }
    let Some(ray)=preview_aim::AimRay::new(frame.body_to_local(eye).as_vec3(),frame.vector_to_local(building.up).as_vec3(),12.) else{return;};
    let hits={let Ok(query)=contacts.get(world) else{return;};query.collect_with_surfaces_filtered(ray,|entity|members.contains(&entity))};
    let Ok(hits)=hits else{return;};
    let proof=hits.into_iter().filter_map(|hit|{
        let triangle=hit.triangle?;
        let vertices=triangle.world_vertices.map(|v|building.to_local(frame.local_to_body(v.as_dvec3())));
        let roof=RoofTriangle{generation,id,scene,building,vertices};roof.covers(eye,roof_min_y).then_some(roof)
    }).next();
    world.resource_mut::<RoofWitnessState>().proof=proof;
}

#[derive(Clone,Copy)]
enum RoofTarget{
    Village{id:PlacementId,building:BuildingFrame,roof_min_y:f64,scene:Entity},
    Original{candidate:OriginalShelterCandidate,source:OriginalRoofSource,grounded:bool},
}
fn original_tick(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,generation:u64,eye:DVec3,
    candidate:OriginalShelterCandidate,source:OriginalRoofSource,grounded:bool,frame:LocalFrame,now:f64){
    world.resource_mut::<RoofWitnessState>().proof=None;
    let prior=world.resource::<RoofWitnessState>().original;
    if let Some(proof)=prior.filter(|p|p.source==source&&p.candidate_current(generation,candidate,eye,grounded)){
        // Bounded one original primitive, no new scene traversal or ray.
        if original_primitives(world,candidate.kind,source,Some(proof.primitive.entity)).as_slice()==[proof.primitive]
            &&world.get_resource::<Assets<Mesh>>().and_then(|a|a.get(proof.primitive.mesh)).is_some_and(|m|proof.geometry_current(m,proof.primitive.pose)){
            return;
        }
    }
    let mut state=world.resource_mut::<RoofWitnessState>();state.original=None;
    if !now.is_finite()||now<state.next_probe_s{return;}state.next_probe_s=now+0.25;drop(state);
    // Exact previously admitted original roof art only. Raising the origin
    // along the SAME eye projection just below its authored roof band avoids
    // lower furniture in the same multi-material art primitive masking the
    // true ceiling. No COL ray, invented AABB hit, or guessed roof plane.
    let primitives=original_primitives(world,candidate.kind,source,None);
    if primitives.is_empty()||primitives.len()>16{return;}
    let mut q=candidate.frame.to_local(eye);
    q.y=(q.y+0.05).max(candidate.roof_min_y-0.02);
    let origin=candidate.frame.to_body(q);let reach=candidate.roof_max_y-q.y+0.02;
    if !reach.is_finite()||reach<=0.||reach>12.{return;}
    let Some(ray)=preview_aim::AimRay::new(frame.body_to_local(origin).as_vec3(),frame.vector_to_local(candidate.frame.up).as_vec3(),reach as f32)else{return;};
    let hits={let Ok(query)=contacts.get(world)else{return;};query.collect_with_surfaces_filtered(ray,|entity|primitives.iter().any(|p|p.entity==entity))};
    let Ok(hits)=hits else{return;};
    let proof=hits.into_iter().find_map(|hit|{
        let primitive=*primitives.iter().find(|p|p.entity==hit.entity&&p.mesh==hit.mesh)?;
        let triangle=hit.triangle?;
        let mesh=world.get_resource::<Assets<Mesh>>()?.get(primitive.mesh)?;
        let vertices=original_triangle(mesh,triangle.index,primitive.pose)?;
        // Match the exact triangles actually intersected by the existing
        // current propagated scene ray, not a source-index-only assertion.
        let rendered=triangle.world_vertices.map(|v|candidate.frame.to_local(frame.local_to_body(v.as_dvec3())));
        if !vertices.into_iter().zip(rendered).all(|(a,b)|a.distance_squared(b)<=0.002_f64.powi(2)){return None;}
        let proof=OriginalProof{generation,kind:candidate.kind,source,path:candidate.source_path,pin:candidate.source_fnv64,
            frame:candidate.frame,primitive,index:triangle.index,vertices};
        proof.candidate_current(generation,candidate,eye,grounded).then_some(proof)
    });
    world.resource_mut::<RoofWitnessState>().original=proof;
}
