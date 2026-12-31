//! E263/E270: actual accepted local fictional restore events on the existing
//! E226 paint pool and original cue bank. Only read-only receiving-geometry
//! rechecks, no heat grant or extra owner.
use super::*;
use bevy::audio::{AudioSink,AudioSinkPlayback,GlobalVolume,Volume};
use global_coop_adapter::{ConfiguredVisualAction,ConfiguredVisualEvent,ConfiguredVisualStage};
use global_tool_presentation::{ConfiguredPaint,LateConfiguredPaint,MountedToolRead,SharedToolEffects,SharedToolStroke};
use global_object_frost::{ObjectFrostContact,ObjectPresentationStamp};
use native_visuals::{LocalConfiguredPaintScope,ObjectPaintReceiver,RemotePaintVolume,EffectLightRequest,EffectLightScope,EffectContactRead,EffectLightReceiver};
use global_heat_lighting::{EffectLightSource,EffectLightContact,HeatOwner};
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
const MAX_OBJECT_RECEIVER_QUERIES:usize=2;
const MAX_OBJECT_PAINTS:usize=2;
// Same compact actual remote object accent geometry, not a heat budget.
const OBJECT_PAINT_WIDTH:f32=0.18;
const OBJECT_PAINT_TAIL_M:f64=0.38;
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
        pcm::PcmClip::from_wav(&bytes).and_then(|clip| clip.with_variants(p)).map_err(|e|format!("{p}: {e}"))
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
struct ReceivingSceneStamp{source:u64,marks:ObjectPresentationStamp,frame:LocalFrame}
struct GuestRead{scope:GuestScope,source:u64,events:Vec<ConfiguredLifecycle>}
struct Read {
    world:replica::WorldIdentity, now:Option<f64>, reset:bool,ready:bool,swimming:bool,
    selected:Option<usize>,events:Vec<ConfiguredVisualEvent>,guest:Option<GuestRead>,
    // Actual local queue dispatch's final source and mark stamp; Solo object
    // changes are not promoted to a new source receipt.
    local_authority_stamp:Option<(u64,ObjectPresentationStamp)>,
}
#[derive(Clone,Copy)]
struct Flight {
    action:ConfiguredVisualAction,
    // Real mount observed at accepted launch. Paint remains strictly on the
    // accepted scene path, starting no earlier than the projected outlet.
    mounted_along_m:Option<f64>,
    guest_launch:Option<ConfiguredLaunchId>,
    guest_checked:Option<(ReceivingSceneStamp,bool)>,
    object_launch_verified:bool,
}
#[derive(Clone,Copy)]
struct ObjectImpact{stamp:ReceivingSceneStamp,hit:ObjectFrostContact,proof:ObjectPaintReceiver,fresh:bool}
#[derive(Clone,Copy)]
struct Impact {action:ConfiguredVisualAction,point:DVec3,normal:DVec3,changed:bool,at:f64,guest_scene:Option<ReceivingSceneStamp>,object:Option<ObjectImpact>,
    ground_light:Option<GroundLightRead>,light_launch_verified:bool,light_fresh:bool}
#[derive(Clone,Copy)]
struct GroundLightRead{stamp:ReceivingSceneStamp,point:DVec3,normal:DVec3}
#[derive(Clone,Copy)]
struct ContactLightCandidate{action:ConfiguredVisualAction,point:DVec3,normal:DVec3,fresh:bool,object:Option<ObjectPaintReceiver>,ground:Option<GroundLightRead>}
struct RayReceiver{point:DVec3,normal:DVec3,object:Option<ObjectFrostContact>}
struct Terminal{point:DVec3,normal:DVec3,changed:bool,is_object:bool,object:Option<ObjectImpact>,ground_light:Option<GroundLightRead>}
#[derive(Clone,Copy)]
struct ConfiguredVoice{entity:Entity,base:f32}
#[derive(Resource,Default)]
struct NativeConfiguredFx {
    active:bool, read:Option<Read>,world:Option<replica::WorldIdentity>,selected:Option<usize>,guest_scope:Option<GuestScope>,
    now:Option<f64>,started:u64,flights:BTreeMap<u64,Flight>,impacts:VecDeque<Impact>,
    voices:VecDeque<ConfiguredVoice>,light:Option<EffectLightRequest>,
}
impl NativeConfiguredFx {
    fn stop_audio(&mut self,world:&mut World){
        for v in self.voices.drain(..){if let Ok(entity)=world.get_entity_mut(v.entity){entity.despawn();}}
    }
    /// Existing accepted voices only. Bevy multiplies the sole master when a
    /// source starts, so pending settings stay group-only. Live sink values
    /// are absolute, never compound a previous slider value into the mix.
    fn sync_audio(&mut self,world:&mut World,master:f32,group:f32){
        self.voices.retain(|v|{
            if world.get_entity(v.entity).is_err(){return false;}
            let local=v.base*group;
            if let Some(mut sink)=world.get_mut::<AudioSink>(v.entity){let absolute=local*master;
                if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}
            }else if let Some(mut settings)=world.get_mut::<PlaybackSettings>(v.entity){
                if settings.volume.to_linear()!=local{settings.volume=Volume::Linear(local);}
            }
            true
        });
    }
    fn drop_views(&mut self,world:&mut World){self.flights.clear();self.impacts.clear();self.light=None;self.stop_audio(world);}
    fn fresh(&mut self,world:&mut World,active:bool){self.drop_views(world);*self=Self{active,..default()};}
    fn cue(&mut self,world:&mut World,index:usize,gain:f32){
        let group=native_audio::group_gain(world,native_audio::AudioGroup::Tools);
        if !group.is_finite()||group<=0.||!gain.is_finite()||gain<=0.{return;}
        let Some(handle)=world.get_resource::<ConfiguredCues>().map(|c|c.0[index].clone()) else{return;};
        if world.resource::<Assets<pcm::PcmClip>>().get(&handle).is_none(){return;}
        while self.voices.len()>=MAX_VOICES {
            if let Some(v)=self.voices.pop_front(){if let Ok(entity)=world.get_entity_mut(v.entity){entity.despawn();}}
        }
        let entity=world.spawn((AudioPlayer(handle),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain*group)))).id();
        self.voices.push_back(ConfiguredVoice{entity,base:gain});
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
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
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
    if let Some(mut fx)=world.get_resource_mut::<NativeConfiguredFx>(){fx.read=None;fx.light=None;}
}
/// Exactly one candidate from actual accepted shared paint, taken once by
/// the existing native E253 owner after this producer.
pub(super) fn take_effect_light(world:&mut World)->Option<EffectLightRequest>{world.get_resource_mut::<NativeConfiguredFx>()?.light.take()}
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
                ready:ready&&play.history_ready&&!play.fatal_visual,swimming,selected:Some(selected),events:Vec::new(),guest:Some(GuestRead{scope,source,events}),local_authority_stamp:None})
        })();
        fx.read=guest;return;
    }
    let Some(identity)=batch.world.filter(|w|Some(*w)==play.bridge.extended_world_identity()) else{fx.read=None;return;};
    let selected=play.bridge.economy().and_then(|e|{
        let i=e.selected_index();let n=row(i)?;
        (e.selected().supported&&e.selected().id==IDS[n]&&matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Configured(_))).then_some(i)
    });
    fx.read=Some(Read{world:identity,now:batch.owner_now_s,reset:batch.reset,ready:ready&&play.history_ready&&play.snow_ready&&!play.fatal_visual,
        swimming,selected,events:batch.events.iter().copied().filter(|e|e.actor()==preview_coop::HOST_PEER).take(256).collect(),guest:None,
        local_authority_stamp:play.bridge.source_sequence().zip(play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp()))});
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
fn current_guest_scene(world:&World,scope:GuestScope)->Option<ReceivingSceneStamp>{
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
        ||play.object_guest_session!=Some(scope.binding.session)||view.center!=Some(pilot.dir)||stream.frame()!=pilot.frame||!stream.observers_ready()
        ||!play.snow_ready||!play.history_ready||play.fatal_visual||play.bridge.fault().is_some()||play.shop
        ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,pilot.dir,pilot.frame,24_f64.max(f64::from(tool.reach_m)+16.)){
        return None;
    }
    Some(ReceivingSceneStamp{source:play.bridge.source_sequence()?,marks,frame:pilot.frame})
}
/// Actual same local selected configured authority and currently installed
/// receiving geometry; no dependency on optional remote subscriptions.
fn current_local_scene(world:&World,identity:replica::WorldIdentity,index:usize)->Option<ReceivingSceneStamp>{
    let play=world.get_resource::<NativeSessionPlay>()?;let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let view=world.get_resource::<WorldView>()?;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;let economy=play.bridge.economy()?;
    let n=row(index)?;let tool=economy.selected();
    if play.bridge.role()==SessionRole::Guest||play.bridge.extended_world_identity()!=Some(identity)||!play.bridge.configured_heat_capability()
        ||economy.selected_index()!=index||tool.id!=IDS[n]||!tool.supported||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_))
        ||marks.generation!=0||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(marks)
        ||play.object_guest_session!=play.bridge.guest_session()||view.center!=Some(pilot.dir)||stream.frame()!=pilot.frame||!stream.observers_ready()
        ||!play.snow_ready||!play.history_ready||play.fatal_visual||play.bridge.fault().is_some()||play.shop
        ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,pilot.dir,pilot.frame,24_f64.max(f64::from(tool.reach_m)+16.)){return None;}
    Some(ReceivingSceneStamp{source:play.bridge.source_sequence()?,marks,frame:pilot.frame})
}
/// Exact receiving geometry of the original admitted fictional effect ray,
/// read-only against the actual installed current local scene. This is purely
/// a paint safeguard; the authority has already completed (or denied) work.
fn guest_ray_receiver(world:&World,scene:&SceneContactQuery,scope:GuestScope,stamp:ReceivingSceneStamp,a:ConfiguredVisualAction)->Option<RayReceiver>{
    let play=world.get_resource::<NativeSessionPlay>()?;let(eq,tool,_)=play.controls.guest_equipped_tool(&play.bridge)?;
    if eq!=scope.equipped||a.actor!=preview_coop::GUEST_PEER||usize::from(eq.index)!=a.tool_index{return None;}
    ray_receiver(world,scene,stamp,a,tool)
}
fn local_ray_receiver(world:&World,scene:&SceneContactQuery,stamp:ReceivingSceneStamp,a:ConfiguredVisualAction)->Option<RayReceiver>{
    let play=world.get_resource::<NativeSessionPlay>()?;let economy=play.bridge.economy()?;
    if a.actor!=preview_coop::HOST_PEER||economy.selected_index()!=a.tool_index{return None;}
    ray_receiver(world,scene,stamp,a,economy.selected())
}
fn ray_receiver(world:&World,scene:&SceneContactQuery,stamp:ReceivingSceneStamp,a:ConfiguredVisualAction,tool:&preview_economy::ForestTool)->Option<RayReceiver>{
    let play=world.get_resource::<NativeSessionPlay>()?;let view=world.get_resource::<WorldView>()?;
    let pilot=world.get_resource::<Pilot>()?;
    // The full ready witness was already checked once this exclusive paint
    // frame. Old launched rays must also stay within that certified local
    // region; never pick a stale path through unloaded decoration.
    let ready_radius=24_f64.max(f64::from(tool.reach_m)+16.)-2.;
    if play.bridge.source_sequence()!=Some(stamp.source)||pilot.frame!=stamp.frame||play.object_stamp!=Some(stamp.marks)
        ||[a.origin_body,a.end_body].into_iter().any(|p|p.try_normalize().is_none_or(|d|arc(pilot.dir,d)>ready_radius)){return None;}
    let forward=(a.end_body-a.origin_body).try_normalize()?;
    let target=resolve_heat_target(world,scene,&view.terrain,play.bridge.surface()?,tool,BodyHeatAim{
        frame:stamp.frame,origin:a.origin_body,forward,eye_height_m:0.,
    },SNOW_M).ok()?;
    match target{
        HeatTarget::Ground(g)|HeatTarget::ExposedGround(g)=>Some(RayReceiver{point:g.point,normal:view.terrain.sample(g.direction)?.normal.try_normalize()?,object:None}),
        HeatTarget::Object(o)=>Some(RayReceiver{point:o.live_body_point,normal:o.body_normal.try_normalize()?,object:Some(o)}),
        _=>None,
    }
}
fn guest_path_current(world:&World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,scope:GuestScope,stamp:ReceivingSceneStamp,a:ConfiguredVisualAction)->bool{
    contacts.get(world).ok().and_then(|scene|guest_ray_receiver(world,&scene,scope,stamp,a))
        .is_some_and(|r|r.point.distance(a.end_body)<=0.002)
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
/// Verify the actual original selected outlet at launch separately from a
/// terminal's receiving ray. Ground/travel presentation retains its old path.
fn object_launch_verified(world:&World,a:ConfiguredVisualAction,mounted:MountedToolRead,frame:LocalFrame)->bool{
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(eye)=play.controls.presentation_camera(&play.bridge)else{return false;};
    let Some(axis)=(a.end_body-a.origin_body).try_normalize()else{return false;};
    let Some(n)=row(a.tool_index)else{return false;};
    let Some(outlet)=mounted.outlet_local.filter(|_|mounted.id==Some(IDS[n])&&mounted.frame==Some(frame))else{return false;};
    let offset=frame.local_to_body(outlet.as_dvec3())-a.origin_body;let along=offset.dot(axis);
    eye.origin_body.distance(a.origin_body)<=0.025&&eye.forward.dot(axis)>=0.99995&&offset.is_finite()
        &&along>=0.&&along<(a.end_body-a.origin_body).length()&&(offset-axis*along).length()<=0.85
        &&global_tool_presentation::actual_mounted_root(world,IDS[n]).is_some()
}
fn object_impact(world:&World,stamp:ReceivingSceneStamp,receiver:RayReceiver,point:DVec3,normal:DVec3)->Option<ObjectImpact>{
    let hit=receiver.object?;
    if receiver.point.distance(point)>0.002||receiver.normal.dot(normal)<0.9995{return None;}
    let proof=ObjectPaintReceiver::from_contact(world,stamp.frame,hit,stamp.source,stamp.marks.revision)?;
    Some(ObjectImpact{stamp,hit,proof,fresh:true})
}
fn guest_terminal_contact(world:&World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,scope:GuestScope,
    stamp:ReceivingSceneStamp,a:ConfiguredVisualAction,phase:ConfiguredLifecyclePhase,object_budget:&mut usize)->Option<Terminal>{
    let(object,source,revision,point,normal,changed)=match phase{
        ConfiguredLifecyclePhase::Ground{source_sequence,point_body,normal_body,changed,..}=>(false,source_sequence,None,point_body,normal_body,changed),
        ConfiguredLifecyclePhase::Object{source_sequence,object_revision,point_body,normal_body,changed}=>(true,source_sequence,Some(object_revision),point_body,normal_body,changed),
        _=>return None,
    };
    if source!=stamp.source||revision.is_some_and(|r|r!=stamp.marks.revision){return None;}
    // Do not move an old paid/marked endpoint to an adjacent or receded point.
    let normal=DVec3::from_array(normal?).try_normalize()?;let point=DVec3::from_array(point);
    if object{if *object_budget==0{return None;}*object_budget-=1;}
    let scene=contacts.get(world).ok()?;
    let actual=guest_ray_receiver(world,&scene,scope,stamp,a)?;
    if actual.object.is_some()!=object||actual.point.distance(point)>0.002||actual.normal.dot(normal)<0.9995{return None;}
    let ground_light=(!object&&changed).then_some(GroundLightRead{stamp,point:actual.point,normal:actual.normal});
    let witness=if object&&changed{object_impact(world,stamp,actual,point,normal)}else{None};
    Some(Terminal{point,normal,changed,is_object:object,object:witness,ground_light})
}
fn ingest_guest(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>,fx:&mut NativeConfiguredFx,
    guest:GuestRead,stamp:ReceivingSceneStamp,now:f64,mounted:MountedToolRead,visible:bool,audible:bool,object_budget:&mut usize){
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
                let object_launch_verified=checked&&object_launch_verified(world,action,mounted,stamp.frame);
                fx.flights.insert(l.serial,Flight{action,mounted_along_m,guest_launch:Some(l),guest_checked:Some((stamp,checked)),object_launch_verified});
            }
            phase=>{
                if !fx.flights.get(&l.serial).is_some_and(|f|f.guest_launch==Some(l)){continue;}
                let Some(flight)=fx.flights.remove(&l.serial)else{continue;};
                if !fresh||!visible||observed<flight.action.due_owner_s{continue;}
                let Some(terminal)=guest_terminal_contact(world,contacts,scope,stamp,flight.action,phase,object_budget)else{continue;};
                if !terminal.is_object||flight.object_launch_verified&&terminal.object.is_some(){
                    if fx.impacts.len()>=MAX_IMPACTS{fx.impacts.pop_front();}
                    fx.impacts.push_back(Impact{action:flight.action,point:terminal.point,normal:terminal.normal,changed:terminal.changed,
                        at:observed,guest_scene:Some(stamp),object:terminal.object,ground_light:terminal.ground_light,
                        light_launch_verified:flight.object_launch_verified,light_fresh:terminal.changed});
                }
                if audible&&voices<4{fx.cue(world,impact_cue(n),if terminal.changed{0.12}else{0.08});voices+=1;}
            }
        }
    }
}
fn pending_configured_paint(world:&World)->bool{
    world.get_resource::<NativeConfiguredFx>().is_some_and(|fx|fx.active&&fx.read.as_ref().is_some_and(|r|r.selected.is_some()||r.guest.is_some()))
}
/// Local Solo/Host and own Guest V10 configured selected frames consume
/// their one batch only after real object/transform/book publication. Remote
/// observers may independently defer the same draw. Direct/non-selected
/// clearing remains in Update as before, not a second late invocation.
fn present_update(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    let configured_late=pending_configured_paint(world);
    let remote_late=native_visuals::remote_tools_want_late(world);
    global_tool_presentation::set_late_configured_paint(world,configured_late||remote_late);
    if !configured_late{present_frame(world,contacts);}
}
pub(super) fn present_late(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    if global_tool_presentation::late_configured_paint_enabled(world)&&pending_configured_paint(world){present_frame(world,contacts);}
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
        fx.light=None;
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
        let local_stamp=if scope.is_none(){r.selected.and_then(|index|current_local_scene(world,r.world,index))
            .filter(|s|r.local_authority_stamp==Some((s.source,s.marks)))}else{None};
        let object_stamp=guest_stamp.or(local_stamp);
        let mut object_budget=MAX_OBJECT_RECEIVER_QUERIES;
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
        let group=native_audio::group_gain(world,native_audio::AudioGroup::Tools);
        let audible=visible&&gain.is_finite()&&gain>0.&&group.is_finite()&&group>0.;
        if !audible{fx.stop_audio(world);}else{fx.sync_audio(world,gain,group);}
        // Volumes only gate audio, never accepted lifecycles/frontiers. A
        // hidden/muted launch is still consumed exactly once below.
        // A hidden contact accent must not appear retrospectively on focus
        // regain. Consume terminal identities even when we suppress its art.
        if !visible{fx.impacts.clear();}
        if !ready||scope.is_some()&&!visible{fx.drop_views(world);}
        if let (Some(guest),Some(stamp))=(r.guest,guest_stamp){
            ingest_guest(world,contacts,&mut fx,guest,stamp,now,mounted,visible,audible,&mut object_budget);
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
                    let object_launch_verified=visible&&local_stamp.is_some()&&object_launch_verified(world,a,mounted,frame);
                    fx.flights.insert(a.serial,Flight{action:a,mounted_along_m,guest_launch:None,guest_checked:None,object_launch_verified});
                    if audible&&voices<4{fx.cue(world,n,0.12);voices+=1;}
                }
                stage=>{
                    if !fx.flights.get(&a.serial).is_some_and(|f|f.action==a){continue;}
                    let Some(flight)=fx.flights.remove(&a.serial)else{continue;}; // terminal event exactly once
                    if !r.ready||r.selected!=Some(a.tool_index)||observed<a.due_owner_s{continue;}
                    let (point,normal,changed,is_object)=match stage {
                        ConfiguredVisualStage::Ground{point_body,normal_body,changed}=>(point_body,normal_body,changed,false),
                        ConfiguredVisualStage::Object{point_body,normal_body,changed}=>(point_body,normal_body,changed,true),
                        _=>continue, // cancellation/miss is not contact or impact sound
                    };
                    if !point.is_finite(){continue;}
                    if visible {
                        if let Some(normal)=normal.and_then(|n|n.try_normalize()){
                            let object=if is_object&&changed&&flight.object_launch_verified&&object_budget>0{
                                local_stamp.and_then(|stamp|{object_budget-=1;
                                    let scene=contacts.get(world).ok()?;
                                    object_impact(world,stamp,local_ray_receiver(world,&scene,stamp,a)?,point,normal)})
                            }else{None};
                            if !is_object||object.is_some(){
                                if fx.impacts.len()>=MAX_IMPACTS{fx.impacts.pop_front();}
                                fx.impacts.push_back(Impact{action:a,point,normal,changed,at:observed,guest_scene:None,object,ground_light:None,
                                    light_launch_verified:flight.object_launch_verified,light_fresh:changed});
                            }
                        }
                    }
                    if audible&&voices<4{fx.cue(world,impact_cue(n),if changed{0.12}else{0.08});voices+=1;}
                }
            }
        }
        // The owner alone publishes arrival. Hide a travel pose at its due
        // stamp, but retain its identity until a terminal event/reset; a late
        // owner dispatch must not lose the real contact cue or fabricate one.
        fx.impacts.retain(|i|now-i.at<IMPACT_S&&i.guest_scene.is_none_or(|s|guest_stamp==Some(s))
            &&i.object.is_none_or(|o|object_stamp==Some(o.stamp)));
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
        // Preserve actual impact order and use the exact same fixed pool.
        // New object terminal's already-current query is reused; retained
        // tails revalidate once, sharing the bounded object query budget.
        let mut impacts=Vec::new();let mut pair=[None;MAX_OBJECT_PAINTS];let mut object_count=0usize;
        for i in &mut fx.impacts{
            let age=now-i.at;let alpha=(1.-age/IMPACT_S).clamp(0.,1.) as f32;
            let light_fresh=std::mem::take(&mut i.light_fresh); // consume even if hidden, budgeted or not drawn
            let mut slot=None;let mut point=i.point;let mut normal=i.normal;let mut tail=PAINT_TAIL_M;
            if let Some(mut o)=i.object{
                let fresh=std::mem::take(&mut o.fresh);i.object=Some(o);
                if object_count>=MAX_OBJECT_PAINTS||!i.changed||object_stamp!=Some(o.stamp){continue;}
                if !fresh{
                    if object_budget==0{continue;}object_budget-=1;
                    let verified=(||->Option<ObjectImpact>{
                        let scene=contacts.get(world).ok()?;
                        let receiver=match scope{Some(scope)=>guest_ray_receiver(world,&scene,scope,o.stamp,i.action)?,
                            None=>local_ray_receiver(world,&scene,o.stamp,i.action)?};
                        let next=object_impact(world,o.stamp,receiver,i.point,i.normal)?;
                        (next.proof.same_geometry(o.proof)&&next.hit.site.id==o.hit.site.id&&next.hit.site.surface==o.hit.site.surface
                            &&next.hit.site.object_point_m.distance(o.hit.site.object_point_m)<=0.003).then_some(next)
                    })();
                    let Some(next)=verified else{continue;};o=next;o.fresh=false;i.object=Some(o);
                }
                point=o.hit.live_body_point;normal=o.hit.body_normal;tail=OBJECT_PAINT_TAIL_M;
                slot=Some(object_count);
            }
            let delta=point-i.action.origin_body;let Some(axis)=delta.try_normalize()else{continue;};
            let from=point-axis*delta.length().min(tail);
            let Some(mut s)=stroke(i.action,from,point,frame,age,alpha)else{continue;};
            let Some(n)=frame.vector_to_local(normal).as_vec3().try_normalize()else{continue;};
            if let Some(slot)=slot{
                // Match the exact current receiver plane used by Sculpt; no
                // normal reversal at submit_impact, no terrain exemption.
                if n.dot(s.end-s.start)>=0.{continue;}
                s.width=OBJECT_PAINT_WIDTH;
                let Some(o)=i.object else{continue;};
                pair[slot]=Some(RemotePaintVolume{center:(s.start+s.end)*0.5,radius:s.start.distance(s.end)*0.5+s.width*3.4,ground:None,object:Some(o.proof)});
                object_count+=1;
            }
            let light=(i.changed&&i.light_launch_verified).then_some(ContactLightCandidate{action:i.action,point,normal,fresh:light_fresh,
                object:i.object.map(|o|o.proof),ground:i.ground_light});
            impacts.push((s,n,if i.changed{alpha}else{0.},slot,light));
        }
        let verified=if object_count>0{
            object_stamp.zip(r.selected).map_or([false;MAX_OBJECT_PAINTS],|(stamp,index)|native_visuals::prove_local_configured_objects(world,
                LocalConfiguredPaintScope{world:r.world,source:stamp.source,marks:stamp.marks,frame:stamp.frame,index,guest:scope.map(|s|(s.binding,s.equipped))},pair))
        }else{[false;MAX_OBJECT_PAINTS]};
        let light_view={let mut cameras=world.query_filtered::<(&Camera,&GlobalTransform),With<GlobalCamera>>();
            cameras.single(world).ok().filter(|(c,_)|c.is_active).and_then(|(_,t)|{
                let p=t.translation();let f=t.affine().transform_vector3(Vec3::NEG_Z).try_normalize()?;
                p.is_finite().then_some((p,f))})};
        let Some(mut pool)=world.get_resource_mut::<SharedToolEffects>()else{return;};
        let mut light_contact:Option<ContactLightCandidate>=None;
        let mut light_source:Option<(ConfiguredVisualAction,EffectLightSource)>=None;
        for(s,n,flash,slot,light)in impacts{
            if slot.is_some_and(|i|!verified[i]){continue;}
            let drawable=pool.guaranteed_visible_next()&&light_view.is_some_and(|(p,f)|(s.start-p).dot(f)>0.||(s.end-p).dot(f)>0.);
            if !pool.submit_impact(s,n,flash){break;}
            if drawable{if let Some(c)=light.filter(|c|light_contact.is_none_or(|old|(c.fresh,c.action.serial)>(old.fresh,old.action.serial))){light_contact=Some(c);}}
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
                let drawable=pool.guaranteed_visible_next()&&light_view.is_some_and(|(p,f)|(s.start-p).dot(f)>0.||(s.end-p).dot(f)>0.);
                if !pool.submit(s){break;}
                if drawable&&flight.object_launch_verified&&light_source.is_none_or(|(old,_)|a.serial>old.serial){
                    // The exact actually submitted flight head (not a new
                    // elapsed clock, nozzle or extrapolated future point).
                    light_source=Some((a,EffectLightSource{point_body:frame.local_to_body(s.end.as_dvec3()),emission:s.opacity}));
                }
            }
        }
        drop(pool);
        let Some((stamp,index))=object_stamp.zip(r.selected)else{return;};
        // At most one real receiving-light candidate. Guest current terminal
        // uses its original same-frame first ray; an older/local ground
        // candidate is freshly re-read once. Existing object paint already
        // carries the actual current strict geometry witness.
        let contact=light_contact.and_then(|c|{
            let (point,normal,receiver)=if let Some(object)=c.object{(c.point,c.normal,EffectLightReceiver::Object(object))}
                else if let Some(g)=c.ground.filter(|g|c.fresh&&g.stamp==stamp){(g.point,g.normal,EffectLightReceiver::Ground)}
                else{
                    let scene=contacts.get(world).ok()?;
                    let hit=match scope{Some(scope)=>guest_ray_receiver(world,&scene,scope,stamp,c.action)?,None=>local_ray_receiver(world,&scene,stamp,c.action)?};
                    if hit.object.is_some()||hit.point.distance(c.point)>0.002||hit.normal.dot(c.normal)<0.9995{return None;}
                    (hit.point,hit.normal,EffectLightReceiver::Ground)
                };
            Some((c.action,EffectContactRead{actual:EffectLightContact{point_body:point,normal_body:normal,serial:c.action.serial,fresh:c.fresh},receiver}))
        });
        // Current configured Guest flight already passed its existing path
        // recheck. For local, verify just the selected painted light-source
        // path against the same real current geometry once (no heat call).
        let source=light_source.filter(|(a,_)|scope.is_some()||contacts.get(world).ok().and_then(|scene|local_ray_receiver(world,&scene,stamp,*a))
            .is_some_and(|hit|hit.point.distance(a.end_body)<=0.002));
        let Some(action)=contact.map(|(a,_)|a).or(source.map(|(a,_)|a))else{return;};
        let Some(n)=row(index)else{return;};
        if action.tool_index!=index{return;}
        fx.light=Some(EffectLightRequest{owner:HeatOwner{actor:1,mount:action.mount_generation},tool:IDS[n],
            scope:EffectLightScope::LocalConfigured(LocalConfiguredPaintScope{world:r.world,source:stamp.source,marks:stamp.marks,frame:stamp.frame,index,guest:scope.map(|s|(s.binding,s.equipped))}),
            source:source.filter(|(a,_)|a.mount_generation==action.mount_generation).map(|(_,s)|s),
            contact:contact.map(|(_,c)|c)});
    });
}
