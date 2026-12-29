//! E260 read-only Host view of a genuine remote Hauch action. One neutral
//! original mist pose in the existing fixed pool; no contact impact, local
//! sound, own cadence, predicted aim, remote mouth proxy or heat authority.
use super::*;
use global_tool_presentation::{SharedToolEffects,SharedToolStroke};
use preview_coop::{HostEvent,RemoteAcceptedBreath};
use remote_player::ScarfOutletWitness;
use std::time::{Duration,Instant};

// Actual original mist shader/mesh envelope for this short neutral pose.
// Extra width is scaled by .43 before mist::breath (no normal/impact path).
const SPAN_M:f32=0.26;
const OUTSIDE_M:f32=0.012;
const WIDTH_M:f32=0.15;
// Includes full path half-length, all authored lobes' radius, wobble,
// secondary displacement and depth (conservative, not collision/heat range).
const OPEN_RADIUS_M:f32=0.255;
const LIFE:Duration=Duration::from_millis(460);
#[derive(Clone,Copy)]
struct Active{event:RemoteAcceptedBreath,seen:Instant,witness:Option<ScarfOutletWitness>}
#[derive(Resource,Default)]
struct RemoteBreath{frontier:Option<(SessionBinding,u64)>,active:Option<Active>}

pub(super) fn install(app:&mut App){app.init_resource::<RemoteBreath>();}
pub(super) fn clear(world:&mut World){if let Some(mut s)=world.get_resource_mut::<RemoteBreath>(){*s=RemoteBreath::default();}}

/// The exact same currently simulated remote actor, never the observing host
/// camera. A current actual equipped generation is mandatory for V9/V10;
/// V8 has no equipment lane and still admits only the accepted Hauch read.
fn pose_current(play:&NativeSessionPlay,event:RemoteAcceptedBreath)->Option<transport::BodyPose>{
    if play.bridge.role()!=SessionRole::Host||play.fatal_visual||play.bridge.fault().is_some()
        ||event.binding.peer!=preview_coop::GUEST_PEER||event.command_sequence==0||event.source_sequence==0
        ||play.bridge.network_world()!=Some(event.binding.world)||play.bridge.source_sequence()?<event.source_sequence
        ||play.bridge.host_guest_equipment(event.binding)!=event.equipment
        ||event.equipment.is_some_and(|e|e.index!=0||e.generation==0){return None;}
    let h=play.controls.hud(&play.bridge).ok()?;let remote=h.authoritative_remote_pose?;
    if remote.binding!=event.binding||h.guest_session!=Some(event.binding.session){return None;}
    let body=global_coop_adapter::body_pose_from_peer(&remote);
    if h.confirmed_remote_pose!=Some(body)||!body.grounded||body.crouched{return None;}
    let eye=global_coop_adapter::body_pose_camera(&body);
    let original_eye=DVec3::from_array(event.ray.eye_body);let original_forward=DVec3::from_array(event.ray.forward_body).try_normalize()?;
    // Real accepted action is still close to the same actual pose. An old
    // pulse cannot walk around, turn into a held action, or follow a rejoin.
    if !original_eye.is_finite()||eye.origin_body.distance(original_eye)>0.025||eye.forward.dot(original_forward)<0.99995{return None;}
    Some(body)
}
/// Called only from the actual current accepted session dispatch. Denied,
/// ACK/replay, configured or historical events have no RemoteAcceptedBreath.
/// The event itself does not grant any gameplay or present a hit.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick){
    let Some(mut s)=world.get_resource_mut::<RemoteBreath>()else{return;};
    if play.bridge.role()!=SessionRole::Host||play.fatal_visual||play.bridge.fault().is_some()||tick.session.authority_fault.is_some(){s.active=None;return;}
    if s.active.is_some_and(|a|pose_current(play,a.event).is_none()){s.active=None;}
    let SessionFrameAuthority::Host{network,..}=&tick.session.authority else{return;};
    for event in network.network_events.iter().filter_map(|e|match e{HostEvent::Heat(action)=>action.remote_accepted_breath(),_=>None}){
        if s.frontier.is_some_and(|(b,n)|b==event.binding&&n>=event.command_sequence){continue;}
        // Observe once even if current art/scene later declines the puff.
        s.frontier=Some((event.binding,event.command_sequence));
        if pose_current(play,event).is_some(){s.active=Some(Active{event,seen:Instant::now(),witness:None});}
        else{s.active=None;}
    }
}
/// The existing shared draw must defer (not draw twice) while this Host has
/// a current brief accepted-puff candidate. Late scene decides actual art.
pub(super) fn wants_late(world:&World)->bool{
    world.get_resource::<RemoteBreath>().and_then(|s|s.active)
        .is_some_and(|a|a.seen.elapsed()<LIFE&&world.get_resource::<NativeSessionPlay>().is_some_and(|p|pose_current(p,a.event).is_some()))
}
fn current_frame(world:&World,active:Active)->Option<LocalFrame>{
    let play=world.get_resource::<NativeSessionPlay>()?;let body=pose_current(play,active.event)?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    if native_swim::occupied_hands(world,&body)||!world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|s.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())||play.shop{return None;}
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if !play.snow_ready||!play.history_ready||view.center!=Some(pilot.dir)||!stream.observers_ready()
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(stamp)||play.object_guest_session!=play.bridge.guest_session(){return None;}
    let dir=DVec3::from_array(body.foot_body).try_normalize()?;let offset=arc(dir,pilot.dir);
    if !offset.is_finite()||offset>10.||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,pilot.dir,pilot.frame,offset+24.){return None;}
    Some(pilot.frame)
}
/// Run after native object/book visibility and all propagated transforms, in
/// the existing LateConfiguredPaint producer set. `open` is the actual
/// current neutral sphere proof from the shared native scene/terrain probe;
/// a missing/false proof suppresses the art, never treats it as dry/contact.
/// The same single shared draw then consumes this one neutral pose.
pub(super) fn present_late(world:&mut World,mut open:impl FnMut(&mut World,LocalFrame,Vec3,f32)->bool){
    if !world.contains_resource::<RemoteBreath>(){return;}
    world.resource_scope(|world,mut s:Mut<RemoteBreath>|{
        let Some(mut active)=s.active.take()else{return;};
        let age=active.seen.elapsed();if age>=LIFE{return;}
        let visible={let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();cameras.single(world).ok().is_some_and(|c|c.is_active)}
            &&{let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
        if !visible{return;}
        let Some(frame)=current_frame(world,active)else{return;};
        let Some(outlet)=remote_player::original_breath_outlet(world,active.event.binding,active.witness)else{return;};
        // Real original scarf surface, outward from this actual published
        // marker/body basis. The millimetre-scale offset avoids self clipping.
        // This is a short neutral breath cloud, NOT a ray to any accepted hit.
        let start=outlet.point+outlet.forward*OUTSIDE_M;let end=start+outlet.forward*SPAN_M;
        let center=(start+end)*0.5;
        if !center.is_finite()||!open(world,frame,center,OPEN_RADIUS_M){return;}
        let Some(mut pool)=world.get_resource_mut::<SharedToolEffects>()else{return;};
        if !pool.submit(SharedToolStroke{id:"atem",start,end,width:WIDTH_M,phase:age.as_secs_f32(),opacity:0.88}){return;}
        active.witness=Some(outlet.witness);s.active=Some(active);
    });
}
