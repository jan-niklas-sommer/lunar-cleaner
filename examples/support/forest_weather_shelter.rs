//! E264 actual current roof coverage from the existing E246 authored room and
//! its currently active original base GLB. Presentation only; no new collider,
//! frost, clock or game state. Unknown and open portals are never called sealed.
use super::*;
use preview_world_support::{BuildingFrame,WeatherSupportSite};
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

#[derive(Resource,Default)]
pub(super) struct RoofWitnessState {proof:Option<RoofTriangle>,next_probe_s:f64}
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
        let WeatherSupportSite::InteriorCandidate{id,frame:building,roof_min_y}=view.support.weather_support_site(eye) else{return None;};
        let decor=world.get_resource::<GlobalDecorBridge>()?;
        if !decor.local_ready_current(world,pilot.dir,pilot.frame,10.) {return None;}
        let scene=active_base_scene(decor,id)?;
        let stamp=world.get::<DecorScene>(scene)?;
        if stamp.id!=DecorId::Building(id)||stamp.frost{return None;}
        let now=world.resource::<Time>().elapsed_secs_f64();
        Some((state.generation,eye,id,building,roof_min_y,scene,pilot.frame,now))
    })();
    let Some((generation,eye,id,building,roof_min_y,scene,frame,now))=current else {
        world.resource_mut::<RoofWitnessState>().proof=None;return;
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
