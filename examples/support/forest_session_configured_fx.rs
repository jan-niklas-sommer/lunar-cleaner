//! E263/E270: actual accepted local fictional restore events on the existing
//! E226 paint pool and original cue bank. No hit query, grant, or extra owner.
use super::*;
use bevy::audio::{GlobalVolume,Volume};
use global_coop_adapter::{ConfiguredVisualAction,ConfiguredVisualEvent,ConfiguredVisualStage};
use global_tool_presentation::{ConfiguredPaint,LateConfiguredPaint,MountedToolRead,SharedToolEffects,SharedToolStroke};
use global_object_frost::ObjectPresentationStamp;
use transport::{ConfiguredLaunchId,ConfiguredLifecycle,ConfiguredLifecyclePhase,GuestEquipment,SessionBinding};
use std::collections::{BTreeMap,VecDeque};

const IDS:[&str;4]=["lavawerfer","plasmapistole","plasmagewehr","plasmawerfer"];
const CUES:[&str;7]=[
    "audio/tools/lavawerfer.wav","audio/tools/plasmapistole.wav",
    "audio/tools/plasmagewehr.wav","audio/tools/plasmawerfer.wav",
    "audio/tools/impact_lava.wav","audio/tools/impact_plasma.wav","audio/tools/impact_plasmaball.wav",
];
const MAX_FLIGHTS:usize=64; // existing accepted visual queue bound
const MAX_IMPACTS:usize=8;
const MAX_VOICES:usize=8;
const MAX_GUEST_EVENT_INBOX:usize=64; // bounded same-dispatch actual authenticated notices
const MAX_GUEST_PATH_RECHECKS:usize=4; // only visual verification after actual scene revision changes
const GUEST_EVENT_AGE_S:f64=0.65;
const IMPACT_S:f64=0.32; // same current shared paint accent lifetime
// Existing E263 visual-specimen scale/tail, not heat radius or reach.
const PAINT_WIDTH:f32=0.66;
const PAINT_TAIL_M:f64=1.28;

fn row(index:usize)->Option<usize>{index.checked_sub(10).filter(|&n|n<IDS.len())}
fn impact_cue(n:usize)->usize{match n{0=>4,1|2=>5,_=>6}}

#[derive(Resource)]
struct ConfiguredRoot(PathBuf);
#[derive(Resource)]
struct ConfiguredCues([Handle<pcm::PcmClip>;7]);
/// Same already-decoded approved original cue bank for a genuine remote
/// observed lifecycle. No separate WAV decoder, fallback or voice owner here.
pub(super) fn original_remote_cue(world:&World,index:usize,impact:bool)->Option<Handle<pcm::PcmClip>>{
    let n=row(index)?;let i=if impact{impact_cue(n)}else{n};
    let handle=world.get_resource::<ConfiguredCues>()?.0.get(i)?.clone();
    world.get_resource::<Assets<pcm::PcmClip>>()?.get(&handle)?;Some(handle)
}
fn load_cues(mut commands:Commands,root:Res<ConfiguredRoot>,mut clips:ResMut<Assets<pcm::PcmClip>>){
    let decoded=CUES.iter().map(|p|{
        let bytes=std::fs::read(root.0.join(p)).map_err(|e|format!("{p}: {e}"))?;
        pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{p}: {e}"))
    }).collect::<Result<Vec<_>,_>>();
    match decoded {
        Ok(bank)=>{
            let handles:Vec<_>=bank.into_iter().map(|c|clips.add(c)).collect();
            if let Ok(handles)=handles.try_into(){commands.insert_resource(ConfiguredCues(handles));}
        }
        Err(e)=>warn!("E270 configured original cue bank unavailable: {e}"),
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct GuestScope{binding:SessionBinding,equipped:GuestEquipment}
#[derive(Clone,Copy,Debug,PartialEq)]
struct GuestSceneStamp{source:u64,marks:ObjectPresentationStamp,frame:LocalFrame}
struct GuestRead{scope:GuestScope,source:u64,events:Vec<ConfiguredLifecycle>}
struct Read {
    world:replica::WorldIdentity, now:Option<f64>, reset:bool,ready:bool,swimming:bool,
    selected:Option<usize>,events:Vec<ConfiguredVisualEvent>,guest:Option<GuestRead>,
}
#[derive(Clone,Copy)]
struct Flight {
    action:ConfiguredVisualAction,
    // Real mount observed at accepted launch. Paint remains strictly on the
    // accepted scene path, starting no earlier than the projected outlet.
    mounted_along_m:Option<f64>,
    guest_launch:Option<ConfiguredLaunchId>,
    guest_checked:Option<(GuestSceneStamp,bool)>,
}
#[derive(Clone,Copy)]
struct Impact {action:ConfiguredVisualAction,point:DVec3,normal:DVec3,changed:bool,at:f64,guest_scene:Option<GuestSceneStamp>}
#[derive(Resource,Default)]
struct NativeConfiguredFx {
    active:bool, read:Option<Read>,world:Option<replica::WorldIdentity>,selected:Option<usize>,guest_scope:Option<GuestScope>,
    now:Option<f64>,started:u64,flights:BTreeMap<u64,Flight>,impacts:VecDeque<Impact>,
    voices:VecDeque<Entity>,gain:Option<f32>,
}
impl NativeConfiguredFx {
    fn stop_audio(&mut self,world:&mut World){
        for e in self.voices.drain(..){if let Ok(entity)=world.get_entity_mut(e){entity.despawn();}}
    }
    fn drop_views(&mut self,world:&mut World){self.flights.clear();self.impacts.clear();self.stop_audio(world);}
    fn fresh(&mut self,world:&mut World,active:bool){self.drop_views(world);*self=Self{active,..default()};}
    fn cue(&mut self,world:&mut World,index:usize,gain:f32){
        let Some(handle)=world.get_resource::<ConfiguredCues>().map(|c|c.0[index].clone()) else{return;};
        if world.resource::<Assets<pcm::PcmClip>>().get(&handle).is_none(){return;}
        while self.voices.len()>=MAX_VOICES {
            if let Some(e)=self.voices.pop_front(){if let Ok(entity)=world.get_entity_mut(e){entity.despawn();}}
        }
        self.voices.push_back(world.spawn((AudioPlayer(handle),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)))).id());
    }
}
/// Install after the existing native E263 presenter. Its fixed slots, shader,
/// mounted reader, depth and quality choices remain the only paint owner.
pub(super) fn install(app:&mut App,root:PathBuf){
    let active=app.world().contains_resource::<NativeSessionPlay>();
    app.insert_resource(NativeConfiguredFx{active,..default()}).insert_resource(ConfiguredRoot(root))
        .add_systems(Startup,load_cues)
        .add_systems(Update,present_update.after(native_book::book_sync).in_set(ConfiguredPaint))
        .add_systems(PostUpdate,present_late.after(native_object_scene).after(native_book::NativeBookVisibilityReady)
            .in_set(LateConfiguredPaint));
}
pub(super) fn begin_session(world:&mut World){
    global_tool_presentation::set_late_configured_paint(world,false);
    if world.contains_resource::<NativeConfiguredFx>(){world.resource_scope(|w,mut fx:Mut<NativeConfiguredFx>|fx.fresh(w,true));}
}
pub(super) fn end_session(world:&mut World){
    global_tool_presentation::set_late_configured_paint(world,false);
    if world.contains_resource::<NativeConfiguredFx>(){world.resource_scope(|w,mut fx:Mut<NativeConfiguredFx>|fx.fresh(w,false));}
}
pub(super) fn begin_frame(world:&mut World){
    if let Some(mut fx)=world.get_resource_mut::<NativeConfiguredFx>(){fx.read=None;}
}
/// Actual owner batch once per authoritative native tick, including same-world
/// pause. ready is the real scene/history witness, NOT the held trigger.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,ready:bool){
    let swimming=!world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated())
        &&tick.hud.confirmed_local_pose.is_some_and(|body|native_swim::occupied_hands(world,&body));
    let Some(mut fx)=world.get_resource_mut::<NativeConfiguredFx>() else{return;};
    let batch=&tick.session.configured_visual;
    if !fx.active||!play.bridge.configured_heat_capability()
        ||play.bridge.fault().is_some()||tick.session.authority_fault.is_some(){fx.read=None;return;}
    if play.bridge.role()==SessionRole::Guest{
        let guest=(||->Option<Read>{
            if !play.bridge.guest_equipment_v10_status().1||play.bridge.guest_equipment_pending().is_some(){return None;}
            let(equipped,tool,_)=play.controls.guest_equipped_tool(&play.bridge)?;
            let selected=usize::from(equipped.index);let n=row(selected)?;
            if tool.id!=IDS[n]||!tool.supported||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_)){return None;}
            let binding=SessionBinding{world:play.bridge.network_world()?,peer:preview_coop::GUEST_PEER,session:play.bridge.guest_session()?};
            if tick.hud.guest_session!=Some(binding.session)||tick.hud.confirmed_local_pose.is_none(){return None;}
            let scope=GuestScope{binding,equipped};let source=play.bridge.source_sequence()?;
            let events=tick.received_guest_configured_lifecycles().filter_map(|(b,e)|
                (b==binding&&e.launch.equipped==equipped).then_some(e)).take(MAX_GUEST_EVENT_INBOX).collect();
            Some(Read{world:binding.world,now:play.bridge.confirmed_guest_configured_clock().map(|c|c.owner_now_s),reset:false,
                // The actual applied delta may have dirtied the snow earlier
                // this dispatch. Recheck the installed scene in Paint, after
                // sync_snow and actual mount, not a fictional prior-ready hit.
                ready:ready&&play.history_ready&&!play.fatal_visual,swimming,selected:Some(selected),events:Vec::new(),guest:Some(GuestRead{scope,source,events})})
        })();
        fx.read=guest;return;
    }
    let Some(identity)=batch.world.filter(|w|Some(*w)==play.bridge.extended_world_identity()) else{fx.read=None;return;};
    let selected=play.bridge.economy().and_then(|e|{
        let i=e.selected_index();let n=row(i)?;
        (e.selected().supported&&e.selected().id==IDS[n]&&matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Configured(_))).then_some(i)
    });
    fx.read=Some(Read{world:identity,now:batch.owner_now_s,reset:batch.reset,ready:ready&&play.history_ready&&play.snow_ready&&!play.fatal_visual,
        swimming,selected,events:batch.events.iter().copied().filter(|e|e.actor()==preview_coop::HOST_PEER).take(256).collect(),guest:None});
}
fn valid(a:ConfiguredVisualAction,observed:f64,now:f64)->bool{
    let distance=a.origin_body.distance(a.end_body);
    row(a.tool_index).is_some()&&a.actor==preview_coop::HOST_PEER&&a.serial>0&&a.mount_generation>0
        && a.origin_body.is_finite()&&a.end_body.is_finite()&&distance.is_finite()&&distance>0.
        && a.launched_owner_s.is_finite()&&a.launched_owner_s>=0.&&a.due_owner_s.is_finite()&&a.due_owner_s>a.launched_owner_s
        && observed.is_finite()&&observed>=a.launched_owner_s&&observed<=now
}
fn outlet_along(a:ConfiguredVisualAction,mounted:MountedToolRead,frame:LocalFrame)->Option<f64>{
    if mounted.id!=Some(IDS[row(a.tool_index)?])||mounted.frame!=Some(frame){return None;}
    let outlet=frame.local_to_body(mounted.outlet_local?.as_dvec3());
    let path=a.end_body-a.origin_body;let length=path.length();
    outlet.is_finite().then(||(outlet-a.origin_body).dot(path/length).clamp(0.,length))
}
fn stroke(action:ConfiguredVisualAction,from:DVec3,to:DVec3,frame:LocalFrame,age:f64,opacity:f32)->Option<SharedToolStroke>{
    let start=frame.body_to_local(from).as_vec3();let end=frame.body_to_local(to).as_vec3();
    (start.is_finite()&&end.is_finite()&&start.distance_squared(end)>1e-10&&age.is_finite()).then_some(SharedToolStroke{
        id:IDS[row(action.tool_index)?],start,end,width:PAINT_WIDTH,phase:age.min(60.) as f32,opacity})
}
/// Only current native book-hidden, authenticated guest source and installed
/// local scene may paint a configured receipt. No new query grants anything.
fn current_guest_scene(world:&World,scope:GuestScope)->Option<GuestSceneStamp>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let (eq,tool,_)=play.controls.guest_equipped_tool(&play.bridge)?;
    let n=row(usize::from(eq.index))?;
    if play.bridge.role()!=SessionRole::Guest||!play.bridge.guest_equipment_v10_status().1||play.bridge.guest_equipment_pending().is_some()
        ||eq!=scope.equipped||tool.id!=IDS[n]||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_))
        ||scope.binding.peer!=preview_coop::GUEST_PEER||play.bridge.network_world()!=Some(scope.binding.world)
        ||play.bridge.guest_session()!=Some(scope.binding.session)||play.bridge.confirmed_guest_body_pose().is_none()
        ||play.guest_camera_frame!=Some(pilot.frame)||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(marks)
        ||play.object_guest_session!=Some(scope.binding.session)||view.center!=Some(pilot.dir)||!stream.observers_ready()
        ||!play.snow_ready||!play.history_ready||play.fatal_visual||play.bridge.fault().is_some()||play.shop
        ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,pilot.dir,pilot.frame,24_f64.max(f64::from(tool.reach_m)+16.)){
        return None;
    }
    Some(GuestSceneStamp{source:play.bridge.source_sequence()?,marks,frame:pilot.frame})
}
/// Exact receiving geometry of the original admitted fictional effect ray,
/// read-only against the actual installed current local scene. This is purely
/// a paint safeguard; the Host alone has already completed (or denied) work.
fn guest_ray_receiver(world:&World,scene:&SceneContactQuery,scope:GuestScope,stamp:GuestSceneStamp,a:ConfiguredVisualAction)->Option<(bool,DVec3,DVec3)>{
    let play=world.get_resource::<NativeSessionPlay>()?;let view=world.get_resource::<WorldView>()?;
    let pilot=world.get_resource::<Pilot>()?;let(eq,tool,_)=play.controls.guest_equipped_tool(&play.bridge)?;
    // The full ready witness was already checked once this exclusive paint
    // frame. Old launched rays must also stay within that certified local
    // region; never pick a stale path through unloaded decoration.
    let ready_radius=24_f64.max(f64::from(tool.reach_m)+16.)-2.;
    if eq!=scope.equipped||play.bridge.source_sequence()!=Some(stamp.source)||pilot.frame!=stamp.frame
        ||[a.origin_body,a.end_body].into_iter().any(|p|p.try_normalize().is_none_or(|d|arc(pilot.dir,d)>ready_radius)){return None;}
    let forward=(a.end_body-a.origin_body).try_normalize()?;
    let target=resolve_heat_target(world,scene,&view.terrain,play.bridge.surface()?,tool,BodyHeatAim{
        frame:stamp.frame,origin:a.origin_body,forward,eye_height_m:0.,
    },SNOW_M).ok()?;
    match target{
        HeatTarget::Ground(g)|HeatTarget::ExposedGround(g)=>Some((false,g.point,view.terrain.sample(g.direction)?.normal.try_normalize()?)),
        HeatTarget::Object(o)=>Some((true,o.live_body_point,o.body_normal.try_normalize()?)),
        _=>None,
    }
}
fn guest_path_current(world:&World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,scope:GuestScope,stamp:GuestSceneStamp,a:ConfiguredVisualAction)->bool{
    contacts.get(world).ok().and_then(|scene|guest_ray_receiver(world,&scene,scope,stamp,a))
        .is_some_and(|(_,point,_)|point.distance(a.end_body)<=0.002)
}
fn guest_launch_mount(world:&World,scope:GuestScope,a:ConfiguredVisualAction,mounted:MountedToolRead,frame:LocalFrame)->Option<f64>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let body=play.bridge.confirmed_guest_body_pose()?;
    let eye=global_coop_adapter::body_pose_camera(body);
    let direction=(a.end_body-a.origin_body).try_normalize()?;
    // Never use a later/predicted eye or an unrelated original tool outlet.
    if eye.origin_body.distance(a.origin_body)>0.025||eye.forward.dot(direction)<0.99995{return None;}
    if play.bridge.guest_session()!=Some(scope.binding.session){return None;}
    global_tool_presentation::actual_mounted_root(world,IDS[row(a.tool_index)?])?;
    outlet_along(a,mounted,frame)
}
fn guest_terminal_contact(world:&World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,scope:GuestScope,
    stamp:GuestSceneStamp,a:ConfiguredVisualAction,phase:ConfiguredLifecyclePhase)->Option<(DVec3,DVec3,bool)>{
    let(object,source,revision,point,normal,changed)=match phase{
        ConfiguredLifecyclePhase::Ground{source_sequence,point_body,normal_body,changed,..}=>(false,source_sequence,None,point_body,normal_body,changed),
        ConfiguredLifecyclePhase::Object{source_sequence,object_revision,point_body,normal_body,changed}=>(true,source_sequence,Some(object_revision),point_body,normal_body,changed),
        _=>return None,
    };
    if source!=stamp.source||revision.is_some_and(|r|r!=stamp.marks.revision){return None;}
    // Do not move an old paid/marked endpoint to an adjacent or receded point.
    let normal=DVec3::from_array(normal?).try_normalize()?;let point=DVec3::from_array(point);
    let scene=contacts.get(world).ok()?;
    let(actual_object,actual_point,actual_normal)=guest_ray_receiver(world,&scene,scope,stamp,a)?;
    if actual_object!=object||actual_point.distance(point)>0.002||actual_normal.dot(normal)<0.9995{return None;}
    Some((point,normal,changed))
}
fn ingest_guest(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,fx:&mut NativeConfiguredFx,
    guest:GuestRead,stamp:GuestSceneStamp,now:f64,mounted:MountedToolRead,visible:bool,audible:bool){
    let scope=guest.scope;let mut voices=0usize;
    for event in guest.events{
        let l=event.launch;
        let Some(n)=row(usize::from(l.equipped.index))else{continue;};
        if l.equipped!=scope.equipped||l.source_sequence>stamp.source||event.validate().is_err(){continue;}
        let observed=event.owner_now_s;let fresh=observed<=now&&now-observed<=GUEST_EVENT_AGE_S;
        match event.phase{
            ConfiguredLifecyclePhase::ActivationOnly|ConfiguredLifecyclePhase::Started{..}=>{
                if l.serial<=fx.started{continue;}
                fx.started=l.serial; // even hidden/late actual replies cannot replay later
                if !fresh||!visible{continue;}
                if audible&&voices<4{fx.cue(world,n,0.12);voices+=1;}
                let ConfiguredLifecyclePhase::Started{origin_body,end_body,due_owner_s}=event.phase else{continue;};
                if fx.flights.len()>=MAX_FLIGHTS{continue;}
                let action=ConfiguredVisualAction{actor:preview_coop::GUEST_PEER,mount_generation:l.mount_generation,serial:l.serial,
                    tool_index:usize::from(l.equipped.index),origin_body:DVec3::from_array(origin_body),end_body:DVec3::from_array(end_body),
                    launched_owner_s:observed,due_owner_s};
                let mounted_along_m=guest_launch_mount(world,scope,action,mounted,stamp.frame);
                let checked=mounted_along_m.is_some()&&guest_path_current(world,contacts,scope,stamp,action);
                // Retain genuine started identity even when no path can be
                // painted; only a verified exact terminal may later play.
                fx.flights.insert(l.serial,Flight{action,mounted_along_m,guest_launch:Some(l),guest_checked:Some((stamp,checked))});
            }
            phase=>{
                if !fx.flights.get(&l.serial).is_some_and(|f|f.guest_launch==Some(l)){continue;}
                let Some(flight)=fx.flights.remove(&l.serial)else{continue;};
                if !fresh||!visible||observed<flight.action.due_owner_s{continue;}
                let Some((point,normal,changed))=guest_terminal_contact(world,contacts,scope,stamp,flight.action,phase)else{continue;};
                if fx.impacts.len()>=MAX_IMPACTS{fx.impacts.pop_front();}
                fx.impacts.push_back(Impact{action:flight.action,point,normal,changed,at:observed,guest_scene:Some(stamp)});
                if audible&&voices<4{fx.cue(world,impact_cue(n),if changed{0.12}else{0.08});voices+=1;}
            }
        }
    }
}
fn pending_guest_paint(world:&World)->bool{
    world.get_resource::<NativeConfiguredFx>().is_some_and(|fx|fx.active&&fx.read.as_ref().is_some_and(|r|r.guest.is_some()))
}
/// Update always performs the original local/Host paint. A real V10 high
/// Guest inbox is held until actual object/book/camera publication. An accepted
/// remote Hauch or physically held actual Guest/Host tool in the opposite
/// observer direction also moves the same draw later, but must NOT delay or
/// repeat the existing Host/local configured producer or its sound.
fn present_update(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    let guest_late=pending_guest_paint(world);
    let remote_late=native_visuals::remote_tools_want_late(world);
    global_tool_presentation::set_late_configured_paint(world,guest_late||remote_late);
    if !guest_late{present_frame(world,contacts);}
}
/// Consume the actual V10 Guest inbox once after scene/body/camera publication.
/// If only the Host's remote neutral puff deferred the shared draw, the Host
/// already consumed its configured batch in Update; do not clear its flights
/// by calling present_frame with an empty read. The single late draw follows
/// both presentation producers.
pub(super) fn present_late(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    if global_tool_presentation::late_configured_paint_enabled(world)&&pending_guest_paint(world){present_frame(world,contacts);}
}
/// A confirmed swimming local actor has no mounted tool. Discard its old
/// visual flights/impacts/voices and consume every actual validated local
/// lifecycle serial (including terminal-before-Started in optional V10).
/// No current receiving scene or clock is needed to DISCARD authenticated
/// events. Neither the authority queue nor another actor's paint is touched.
fn consume_swimming(fx:&mut NativeConfiguredFx,world:&mut World,r:&Read){
    fx.drop_views(world);
    if let Some(guest)=&r.guest{
        for event in &guest.events{
            let l=event.launch;
            if row(usize::from(l.equipped.index)).is_some()&&l.equipped==guest.scope.equipped
                &&l.source_sequence<=guest.source&&event.validate().is_ok(){fx.started=fx.started.max(l.serial);}
        }
    }
    for &event in &r.events{
        let serial=match event{
            ConfiguredVisualEvent::ActivationOnly{actor,mount_generation,serial,tool_index,observed_owner_s}
                if actor==preview_coop::HOST_PEER&&mount_generation>0&&serial>0&&row(tool_index).is_some()
                    &&observed_owner_s.is_finite()&&observed_owner_s>=0.=>Some(serial),
            ConfiguredVisualEvent::Path{action,stage,observed_owner_s}
                if valid(action,observed_owner_s,observed_owner_s)
                    &&(!matches!(stage,ConfiguredVisualStage::Started)||observed_owner_s==action.launched_owner_s)=>Some(action.serial),
            _=>None,
        };
        if let Some(n)=serial{fx.started=fx.started.max(n);}
    }
    if let Some(now)=r.now.filter(|t|t.is_finite()&&*t>=0.&&fx.now.is_none_or(|old|*t>=old)){fx.now=Some(now);}
}
fn present_frame(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    world.resource_scope(|world,mut fx:Mut<NativeConfiguredFx>|{
        let Some(r)=fx.read.take().filter(|_|fx.active) else{fx.drop_views(world);return;};
        let scope=r.guest.as_ref().map(|g|g.scope);
        if fx.world!=Some(r.world)||fx.guest_scope!=scope{fx.fresh(world,true);fx.world=Some(r.world);fx.guest_scope=scope;}
        if r.reset||fx.selected!=r.selected{fx.drop_views(world);fx.selected=r.selected;}
        // Recheck the real current confirmed pose at paint time as well as
        // the dispatch sample. Local swim is not a shared-pool reset: a Host
        // may still legitimately observe the other actor's remote breath.
        if r.swimming||native_visuals::local_swimming(world){consume_swimming(&mut fx,world,&r);return;}
        let Some(now)=r.now.filter(|t|t.is_finite()&&*t>=0.&&fx.now.is_none_or(|old|*t>=old)) else{fx.drop_views(world);return;};
        fx.now=Some(now);
        let frame=world.resource::<Pilot>().frame;
        let mounted=world.get_resource::<MountedToolRead>().copied().unwrap_or_default();
        let guest_stamp=scope.and_then(|scope|current_guest_scene(world,scope));
        let ready=r.ready&&(scope.is_none()||guest_stamp.is_some());
        let visible=ready&&r.selected.is_some()&&world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|s.is_hidden())
            && world.get_resource::<native_interface::NativeMapFrame>().is_none_or(|m|!m.blocks_input())
            && world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.shop&&!p.fatal_visual&&p.bridge.fault().is_none());
        let visible=visible&&{
            let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();
            cameras.single(world).ok().is_some_and(|c|c.is_active)
        }&&{
            let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();
            windows.single(world).ok().is_some_and(|w|w.focused)
        };
        let gain=world.get_resource::<GlobalVolume>().map_or(1.,|v|v.volume.to_linear());
        let audible=visible&&gain.is_finite()&&gain>0.;
        if !audible||fx.gain!=Some(gain){fx.stop_audio(world);fx.gain=Some(gain);}
        // A hidden contact accent must not appear retrospectively on focus
        // regain. Consume terminal identities even when we suppress its art.
        if !visible{fx.impacts.clear();}
        if !ready||scope.is_some()&&!visible{fx.drop_views(world);}
        if let (Some(guest),Some(stamp))=(r.guest,guest_stamp){
            ingest_guest(world,contacts,&mut fx,guest,stamp,now,mounted,visible,audible);
        }
        let mut voices=0usize;
        for e in r.events {
            let (a,stage,observed)=match e {
                ConfiguredVisualEvent::ActivationOnly{actor,mount_generation,serial,tool_index,observed_owner_s}=>{
                    let Some(n)=row(tool_index) else{continue;};
                    if actor!=preview_coop::HOST_PEER||mount_generation==0||serial<=fx.started
                        ||!observed_owner_s.is_finite()||observed_owner_s<0.||observed_owner_s>now{continue;}
                    fx.started=serial; // same monotone frontier as Started
                    // Actual accepted dry/air activation: one original action
                    // cue only. No path, active flight, contact or impact.
                    if audible&&r.selected==Some(tool_index)&&voices<4{fx.cue(world,n,0.12);voices+=1;}
                    continue;
                }
                ConfiguredVisualEvent::Path{action,stage,observed_owner_s}=>(action,stage,observed_owner_s),
            };
            if !valid(a,observed,now){continue;}
            let Some(n)=row(a.tool_index) else{continue;};
            match stage {
                ConfiguredVisualStage::Started=>{
                    if observed!=a.launched_owner_s||a.serial<=fx.started{continue;}
                    fx.started=a.serial;
                    if !r.ready||r.selected!=Some(a.tool_index)||fx.flights.len()>=MAX_FLIGHTS{continue;}
                    let mounted_along_m=visible.then(||outlet_along(a,mounted,frame)).flatten();
                    fx.flights.insert(a.serial,Flight{action:a,mounted_along_m,guest_launch:None,guest_checked:None});
                    if audible&&voices<4{fx.cue(world,n,0.12);voices+=1;}
                }
                stage=>{
                    if !fx.flights.get(&a.serial).is_some_and(|f|f.action==a){continue;}
                    fx.flights.remove(&a.serial); // terminal event exactly once
                    if !r.ready||r.selected!=Some(a.tool_index)||observed<a.due_owner_s{continue;}
                    let (point,normal,changed)=match stage {
                        ConfiguredVisualStage::Ground{point_body,normal_body,changed}|ConfiguredVisualStage::Object{point_body,normal_body,changed}=>(point_body,normal_body,changed),
                        _=>continue, // cancellation/miss is not contact or impact sound
                    };
                    if !point.is_finite(){continue;}
                    if visible {
                        if let Some(normal)=normal.and_then(|n|n.try_normalize()){
                            if fx.impacts.len()>=MAX_IMPACTS{fx.impacts.pop_front();}
                            fx.impacts.push_back(Impact{action:a,point,normal,changed,at:observed,guest_scene:None});
                        }
                    }
                    if audible&&voices<4{fx.cue(world,impact_cue(n),if changed{0.12}else{0.08});voices+=1;}
                }
            }
        }
        // The owner alone publishes arrival. Hide a travel pose at its due
        // stamp, but retain its identity until a terminal event/reset; a late
        // owner dispatch must not lose the real contact cue or fabricate one.
        fx.impacts.retain(|i|now-i.at<IMPACT_S&&i.guest_scene.is_none_or(|s|guest_stamp==Some(s)));
        // V10 optional media may lose a terminal notice. Retire only the
        // expired local paint identity after its real owner due plus the
        // accepted freshness window; never synthesize an impact or refill
        // the authority queue just to keep the optical slots available.
        fx.flights.retain(|_,f|f.guest_launch.is_none()||now-f.action.due_owner_s<=GUEST_EVENT_AGE_S);
        if !visible{return;}
        if let (Some(scope),Some(stamp))=(scope,guest_stamp){
            let mut work=0usize;
            for f in fx.flights.values_mut(){
                if work>=MAX_GUEST_PATH_RECHECKS{break;}
                if f.guest_launch.is_some()&&f.mounted_along_m.is_some()&&now<f.action.due_owner_s
                    &&f.guest_checked.is_none_or(|(old,_)|old!=stamp){
                    f.guest_checked=Some((stamp,guest_path_current(world,contacts,scope,stamp,f.action)));work+=1;
                }
            }
        }
        let Some(mut pool)=world.get_resource_mut::<SharedToolEffects>() else{return;};
        // Actual confirmed impacts take the existing fixed pool first. No
        // surface paint without the owner's measured current normal.
        for i in &fx.impacts {
            let age=now-i.at;let alpha=(1.-age/IMPACT_S).clamp(0.,1.) as f32;
            let delta=i.point-i.action.origin_body;let Some(axis)=delta.try_normalize() else{continue;};
            let from=i.point-axis*delta.length().min(PAINT_TAIL_M);
            let Some(s)=stroke(i.action,from,i.point,frame,age,alpha) else{continue;};
            let n=frame.vector_to_local(i.normal).as_vec3();
            if !pool.submit_impact(s,n,if i.changed{alpha}else{0.}){break;}
        }
        for flight in fx.flights.values() {
            let a=flight.action;if now>=a.due_owner_s{continue;}
            if flight.guest_launch.is_some()&&!flight.guest_checked.is_some_and(|(stamp,ok)|ok&&guest_stamp==Some(stamp)){continue;}
            let Some(outlet)=flight.mounted_along_m else{continue;};
            let age=now-a.launched_owner_s;let path=a.end_body-a.origin_body;
            let length=path.length();let axis=path/length;
            let head=length*(age/(a.due_owner_s-a.launched_owner_s)).clamp(0.,1.);
            if head<=outlet{continue;}
            let tail=(head-PAINT_TAIL_M).max(outlet);
            if let Some(s)=stroke(a,a.origin_body+axis*tail,a.origin_body+axis*head,frame,age,1.){
                if !pool.submit(s){break;}
            }
        }
    });
}
