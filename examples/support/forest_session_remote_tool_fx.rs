//! E263 genuine accepted remote V9/V10 Guest or V13 Host actions. Read-only
//! original held outlet + current native scene + same shared E226 paint/cues.
//! No remote input, duplicate heat, inferred payment, second camera or clock.
use super::*;
use bevy::audio::{AudioSink,AudioSinkPlayback,GlobalVolume,Volume};
use bevy::ecs::system::SystemState;
use global_tool_presentation::{SharedToolEffects,SharedToolStroke};
use heat_volume::{ObjectPaintReceiver,RemotePaintVolume,EffectLightRequest,EffectLightScope,EffectContactRead,EffectLightReceiver,RemoteLightScope,RemoteLightActor};
use global_heat_lighting::{EffectLightSource,EffectLightContact,HeatOwner};
use global_object_frost::{ObjectFrostSite,ObjectPresentationStamp};
use preview_coop::{GuestEvent,HostEvent};
use remote_player::OriginalHeldToolOutlets;
use transport::{ActionContact,ActionRay,ConfiguredLaunchId,ConfiguredLifecyclePhase,
    EquipmentActionOutcome,EquipmentWireMode,GuestEquipment,RemoteHostConfiguredLaunch,RemoteHostToolEquipment,
    RemoteHostToolEvent,SessionBinding,DIRECT_COUNT,EQUIPMENT_IDS};
use std::{collections::{BTreeMap,VecDeque},time::{Duration,Instant}};

const MAX_INBOX:usize=16;
const MAX_FLIGHTS:usize=4;
const MAX_IMPACTS:usize=2;
const MAX_RECEIVER_QUERIES:usize=4;
const MAX_OBSERVER_M:f32=20.;
const MAX_AUDIO_M:f32=15.;
const MAX_FLIGHT_TAIL_M:f64=1.28;
const IMPACT_S:f64=0.32;
const FLIGHT_EXPIRY_S:f64=0.65;

/// V13 Host's own selection/session is a different observation namespace,
/// not a converted V9/V10 local Guest equipment or purchase token.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Actor{Guest(GuestEquipment),Host{host_session:u64,equipped:RemoteHostToolEquipment}}
impl Actor{fn index(self)->u8{match self{Self::Guest(e)=>e.index,Self::Host{equipped,..}=>equipped.index}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Scope{binding:SessionBinding,actor:Actor}
impl Scope{fn index(self)->usize{usize::from(self.actor.index())}}
fn scope(play:&NativeSessionPlay)->Option<Scope>{
    if play.fatal_visual||play.bridge.fault().is_some(){return None;}
    let h=play.controls.hud(&play.bridge).ok()?;
    let (binding,actor)=match play.bridge.role(){
        SessionRole::Host=>{
            let peer=h.authoritative_remote_pose?;let binding=peer.binding;
            if h.confirmed_remote_pose!=Some(global_coop_adapter::body_pose_from_peer(&peer)){return None;}
            let equipped=play.bridge.host_guest_equipment(binding)?;let i=usize::from(equipped.index);
            let economy=play.bridge.economy()?;let tool=economy.tools().get(i)?;
            let mode=if play.bridge.configured_heat_capability(){EquipmentWireMode::ConfiguredV10}else{EquipmentWireMode::DirectV9};
            if i==0||!equipped.validate_for(mode)||!economy.is_owned(i)||!tool.supported||tool.id!=*EQUIPMENT_IDS.get(i)?
                ||matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_))!=(i>=DIRECT_COUNT){return None;}
            (binding,Actor::Guest(equipped))
        }
        SessionRole::Guest=>{
            let(binding,stamp)=play.bridge.remote_host_tool_stamp()?;let equipped=stamp.equipment()?;
            // Same actual current Host selection lease, frozen catalog,
            // fresh foot pose and V6 Foot (not Driver) as the actual mount.
            play.controls.remote_host_display_tool(&play.bridge,binding,stamp)?;
            (binding,Actor::Host{host_session:stamp.host_session,equipped})
        }
        SessionRole::Solo=>return None,
    };
    (binding.peer==preview_coop::GUEST_PEER&&h.guest_session==Some(binding.session)&&play.bridge.network_world()==Some(binding.world))
        .then_some(Scope{binding,actor})
}
/// Native presentational read, created only after the actual typed V9/V10
/// Host event or validated receiving V13 event. No command construction API.
#[derive(Clone,Copy)]
struct Direct{scope:Scope,source:u64,ray:ActionRay,contact:ActionContact,seen:Instant,fresh:bool}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Launch{Guest(ConfiguredLaunchId),Host(RemoteHostConfiguredLaunch)}
impl Launch{
    fn serial(self)->u64{match self{Self::Guest(l)=>l.serial,Self::Host(l)=>l.serial}}
    fn source(self)->u64{match self{Self::Guest(l)=>l.source_sequence,Self::Host(l)=>l.source_sequence}}
}
#[derive(Clone,Copy)]
struct Lifecycle{scope:Scope,launch:Launch,owner_now_s:f64,phase:ConfiguredLifecyclePhase}
#[derive(Clone,Copy)]
struct Flight{launch:Launch,origin:DVec3,end:DVec3,start:f64,due:f64,along:f64}
#[derive(Clone,Copy)]
struct Receiver{point:DVec3,normal:DVec3,ground:bool,changed:bool,source:u64,revision:Option<u64>,
    object:Option<(ObjectPaintReceiver,ObjectFrostSite)>,live_ground:Option<(DVec3,DVec3)>}
#[derive(Clone,Copy)]
struct Impact{flight:Flight,receiver:Receiver,at:f64,light_fresh:bool}
#[derive(Clone,Copy)]
struct Voice{entity:Entity,until:Instant,looping:bool,gain:f32,at:DVec3}
#[derive(Resource,Default)]
struct RemoteToolFx{
    scope:Option<Scope>,direct_source:u64,direct_command:u64,configured_serial:u64,
    observed:bool,ready:bool,reset:bool,direct:Option<Direct>,now:Option<f64>,pending:VecDeque<Lifecycle>,
    flights:BTreeMap<u64,Flight>,impacts:VecDeque<Impact>,action:Option<Voice>,accent:Option<Voice>,
    light_mount:u64,light:Option<EffectLightRequest>,
}
impl RemoteToolFx{
    fn stop(w:&mut World,slot:&mut Option<Voice>){if let Some(v)=slot.take(){if let Ok(e)=w.get_entity_mut(v.entity){e.despawn();}}}
    fn silence(&mut self,w:&mut World){Self::stop(w,&mut self.action);Self::stop(w,&mut self.accent);}
    fn drop_views(&mut self,w:&mut World){self.direct=None;self.pending.clear();self.flights.clear();self.impacts.clear();self.light=None;self.silence(w);}
    fn fresh_scope(&mut self,w:&mut World,next:Option<Scope>){
        // Actual binding/equipment/actor replacement gets a new ephemeral
        // presentation mount lifetime. Never let numerically repeated
        // Guest/Host equipment generations inherit a prior actor's warmth.
        let light_mount=self.light_mount.saturating_add(1);
        self.drop_views(w);*self=Self{scope:next,light_mount,..default()};
    }
}
pub(super) fn install(app:&mut App){app.init_resource::<RemoteToolFx>();}
pub(super) fn clear(w:&mut World){if w.contains_resource::<RemoteToolFx>(){w.resource_scope(|w,mut s:Mut<RemoteToolFx>|s.fresh_scope(w,None));}}
pub(super) fn begin_frame(w:&mut World){if let Some(mut s)=w.get_resource_mut::<RemoteToolFx>(){s.observed=false;s.ready=false;s.light=None;}}
/// The same actual remote paint owner exposes at most one current candidate
/// once, for the existing native E253 owner (not a second light pool).
pub(super) fn take_effect_light(w:&mut World)->Option<EffectLightRequest>{w.get_resource_mut::<RemoteToolFx>()?.light.take()}
pub(super) fn suspend_frame(w:&mut World){if let Some(mut s)=w.get_resource_mut::<RemoteToolFx>(){s.ready=false;}}
fn record_direct(s:&mut RemoteToolFx,scope:Scope,command:u64,source:u64,ray:ActionRay,contact:ActionContact,frontier:u64){
    if command<=s.direct_command||source<=s.direct_source||source>frontier{return;}
    s.direct_command=command;s.direct_source=source;
    s.direct=Some(Direct{scope,source,ray,contact,seen:Instant::now(),fresh:true});
}
fn record_lifecycle(s:&mut RemoteToolFx,event:Lifecycle,source:u64,now:f64){
    if s.scope!=Some(event.scope)||event.owner_now_s>now||event.launch.source()>source{return;}
    let seq=event.launch.serial();
    if matches!(event.phase,ConfiguredLifecyclePhase::Started{..}|ConfiguredLifecyclePhase::ActivationOnly){
        if seq<=s.configured_serial{return;}s.configured_serial=seq;
    }else{
        // Terminal-before-Started retires that actual serial; a later
        // replay cannot create a path. Known active exact flights may end.
        s.configured_serial=s.configured_serial.max(seq);
    }
    if s.pending.len()>=MAX_INBOX{s.pending.clear();s.reset=true;s.ready=false;}
    if s.ready{s.pending.push_back(event);}
}
fn observed_clock(s:&mut RemoteToolFx,now:Option<f64>)->Option<f64>{
    let now=now.filter(|n|n.is_finite()&&*n>=0.&&s.now.is_none_or(|old|*n>=old))?;s.now=Some(now);Some(now)
}
/// Actual session dispatch. Consume identities even when the observer's
/// scene/book/focus will decline them; never replay a hidden accepted event.
pub(super) fn record(w:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,ready:bool){
    if !w.contains_resource::<RemoteToolFx>(){return;}
    w.resource_scope(|w,mut s:Mut<RemoteToolFx>|{
        let next=scope(play);if next!=s.scope{s.fresh_scope(w,next);}
        s.observed=true;s.ready=ready&&tick.session.authority_fault.is_none();
        let Some(scope)=next else{return;};let Some(source)=play.bridge.source_sequence()else{s.ready=false;return;};
        if tick.session.authority_fault.is_some(){s.drop_views(w);return;}
        let index=scope.index();
        match (scope.actor,&tick.session.authority){
            (Actor::Guest(equipped),SessionFrameAuthority::Host{network,..})=>{
                let mode=if play.bridge.configured_heat_capability(){EquipmentWireMode::ConfiguredV10}else{EquipmentWireMode::DirectV9};
                if index<DIRECT_COUNT{
                    for e in network.network_events.iter().filter_map(|e|match e{HostEvent::Heat(a)=>a.remote_accepted_direct(),_=>None}){
                        let d=e.decision;if e.binding!=scope.binding||d.equipped!=equipped||d.validate_for(mode).is_err(){continue;}
                        if let EquipmentActionOutcome::Accepted{ray,contact}=d.outcome{record_direct(&mut s,scope,d.command_sequence,d.source_sequence,ray,contact,source);}
                    }
                    return;
                }
                let b=&tick.session.configured_visual;
                if b.world!=Some(scope.binding.world){s.ready=false;return;}
                let Some(now)=observed_clock(&mut s,b.owner_now_s)else{s.ready=false;return;};
                if b.reset{s.reset=true;s.pending.clear();}
                for(binding,event)in b.guest_events.iter().copied(){
                    if binding!=scope.binding||event.launch.equipped!=equipped||event.validate().is_err(){continue;}
                    record_lifecycle(&mut s,Lifecycle{scope,launch:Launch::Guest(event.launch),owner_now_s:event.owner_now_s,phase:event.phase},source,now);
                }
            }
            (Actor::Host{host_session,equipped},SessionFrameAuthority::Guest{network,..})=>{
                let Some((binding,stamp))=play.bridge.remote_host_tool_stamp()else{s.ready=false;return;};
                if binding!=scope.binding||stamp.host_session!=host_session||stamp.equipment()!=Some(equipped){s.ready=false;return;}
                // Actual current authenticated V13 clock is the SAME queue
                // clock that produced Started/due/terminal. No frame-count,
                // V10 Guest clock, persisted weather phase or extrapolation.
                let configured_now=if index>=DIRECT_COUNT{let Some(now)=observed_clock(&mut s,stamp.configured_owner_s())else{s.ready=false;return;};Some(now)}else{None};
                for e in &network.events{let GuestEvent::RemoteHostTools{binding:received,frame}=e else{continue;};
                    if *received!=binding||frame.stamp.host_session!=host_session||frame.stamp.equipment()!=Some(equipped)
                        ||frame.stamp.confirmed_frame>stamp.confirmed_frame||frame.stamp.source_sequence>stamp.source_sequence||frame.validate().is_err(){continue;}
                    for event in frame.events.into_iter().flatten(){
                        if event.equipment()!=equipped||event.validate(frame.stamp).is_err(){continue;}
                        match event{
                            RemoteHostToolEvent::Direct{command_sequence,source_sequence,ray,contact,..} if index<DIRECT_COUNT
                                &&!matches!(contact,ActionContact::NoContact(_))=>record_direct(&mut s,scope,command_sequence,source_sequence,ray,contact,source),
                            RemoteHostToolEvent::Configured{launch,owner_now_s,phase,..}=>{
                                if let Some(now)=configured_now{record_lifecycle(&mut s,Lifecycle{scope,launch:Launch::Host(launch),owner_now_s,phase},source,now);}
                            }
                            _=>{}, // no invented V13 dry or another actor's event
                        }
                    }
                }
            }
            _=>s.ready=false,
        }
    });
}
pub(super) fn wants_late(w:&World)->bool{
    w.get_resource::<RemoteToolFx>().is_some_and(|s|s.observed&&s.ready&&s.scope.is_some()
        &&(s.direct.is_some()||!s.pending.is_empty()||!s.flights.is_empty()||!s.impacts.is_empty()))
}
struct Current{scope:Scope,source:u64,revision:u64,marks:ObjectPresentationStamp,held:OriginalHeldToolOutlets,tool:preview_economy::ForestTool,listener:Vec3,look:Vec3,master:f32,tools_group:f32,pilot:DVec3,host_configured_now:Option<f64>}
fn current(w:&mut World,expected:Scope)->Option<Current>{
    let focused={let mut windows=w.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(w).ok().is_some_and(|x|x.focused)};
    let(listener,look)={let mut cameras=w.query_filtered::<(&Camera,&GlobalTransform),With<GlobalCamera>>();
        let(_,t)=cameras.single(w).ok().filter(|(c,_)|c.is_active)?;
        let p=t.translation();let f=t.affine().transform_vector3(Vec3::NEG_Z).try_normalize()?;
        if !p.is_finite(){return None;}(p,f)};
    if !focused{return None;}
    let play=w.get_resource::<NativeSessionPlay>()?;let p=w.get_resource::<Pilot>()?;let view=w.get_resource::<WorldView>()?;let stream=w.get_resource::<GlobalStreamRender>()?;
    let mark=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if scope(play)!=Some(expected)||play.shop||!play.history_ready||!play.snow_ready||play.object_scene_frame!=Some(p.frame)
        ||play.object_stamp!=Some(mark)||play.object_guest_session!=play.bridge.guest_session()||view.center!=Some(p.dir)||stream.frame()!=p.frame
        ||!stream.observers_ready()||w.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden())
        ||w.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input()){return None;}
    let (held,tool,host_configured_now)=match expected.actor{
        Actor::Guest(equipped)=>(remote_player::original_tool_outlets(w,expected.binding,equipped)?,
            play.bridge.economy()?.tools().get(expected.index())?.clone(),None),
        Actor::Host{host_session,equipped}=>{
            let(binding,stamp)=play.bridge.remote_host_tool_stamp()?;
            if binding!=expected.binding||stamp.host_session!=host_session||stamp.equipment()!=Some(equipped)
                ||play.guest_camera_frame!=Some(p.frame){return None;}
            (remote_player::original_remote_host_tool_outlets(w,binding,host_session,equipped)?,
                play.controls.remote_host_display_tool(&play.bridge,binding,stamp)?.clone(),stamp.configured_owner_s())
        }
    };
    let point=held.outlets[0]?.point;
    if held.frame!=p.frame||listener.distance(point)>MAX_OBSERVER_M||!w.get_resource::<GlobalDecorBridge>()?.local_ready_current(w,p.dir,p.frame,
        f64::from(point.length())+16.){return None;}
    if tool.id!=held.id||!tool.pulse_s.is_finite()||tool.pulse_s<=0.||!tool.reach_m.is_finite()||tool.reach_m<=0.{return None;}
    let master=w.get_resource::<GlobalVolume>().map_or(1.,|v|v.volume.to_linear());
    let tools_group=native_audio::group_gain(w,native_audio::AudioGroup::Tools);
    Some(Current{scope:expected,source:play.bridge.source_sequence()?,revision:mark.revision,marks:mark,held,tool,listener,look,master,tools_group,pilot:p.dir,host_configured_now})
}
fn ray_pose(c:&Current,origin:DVec3,forward:DVec3)->bool{
    let camera=global_coop_adapter::body_pose_camera(&c.held.body);
    origin.is_finite()&&origin.distance(camera.origin_body)<=0.025&&forward.try_normalize().is_some_and(|f|camera.forward.dot(f)>=0.99995)
}
fn eye_height(c:&Current)->Option<f64>{let foot=DVec3::from_array(c.held.body.foot_body);let eye=DVec3::from_array(c.held.body.camera_origin);
    let h=(eye-foot).dot(foot.try_normalize()?);(h.is_finite()&&h>=0.).then_some(h)}
fn path_ready(w:&World,c:&Current,origin:DVec3,end:DVec3)->bool{
    [origin,end].into_iter().all(|p|p.try_normalize().is_some_and(|d|arc(c.pilot,d)<=60.))
        &&w.get_resource::<GlobalDecorBridge>().is_some_and(|d|d.local_ready_current(w,c.pilot,c.held.frame,
            [origin,end].into_iter().map(|p|c.held.frame.body_to_local(p).length()).fold(0.,f64::max)+16.))
}
/// Exact actual current first physical receiver. Pure read-only resolver,
/// never another accepted command or an inferred contact from a dry cue.
fn receiver(w:&World,queries:&mut SystemState<SceneContactQuery>,budget:&mut usize,c:&Current,origin:DVec3,forward:DVec3,height:f64,expected:DVec3)->Option<Receiver>{
    if *budget==0{return None;}*budget-=1;
    if !path_ready(w,c,origin,expected){return None;}
    let play=w.get_resource::<NativeSessionPlay>()?;let view=w.get_resource::<WorldView>()?;
    let q=queries.get(w).ok()?;
    let target=resolve_heat_target(w,&q,&view.terrain,play.bridge.surface()?,&c.tool,BodyHeatAim{
        frame:c.held.frame,origin,forward:forward.try_normalize()?,eye_height_m:height},SNOW_M).ok()?;
    let (point,normal,ground,object)=match target{
        HeatTarget::Ground(g)|HeatTarget::ExposedGround(g)=>(g.point,view.terrain.sample(g.direction)?.normal,true,None),
        HeatTarget::Object(o)=>(o.live_body_point,o.body_normal,false,
            Some((ObjectPaintReceiver::from_contact(w,c.held.frame,o,c.source,c.revision)?,o.site))),_=>return None,
    };
    let n=normal.try_normalize()?;
    if point.distance(expected)>0.002{return None;}
    Some(Receiver{point,normal:n,ground,changed:false,source:c.source,revision:(!ground).then_some(c.revision),object,
        live_ground:ground.then_some((point,n))})
}
fn same_receiver(w:&World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,c:&Current,origin:DVec3,forward:DVec3,height:f64,actual:Receiver)->Option<Receiver>{
    if actual.source!=c.source||actual.revision.is_some_and(|r|r!=c.revision){return None;}
    let mut now=receiver(w,q,budget,c,origin,forward,height,actual.point)?;
    if now.ground!=actual.ground||now.normal.dot(actual.normal)<0.9995{return None;}
    if actual.ground{
        // Keep the accepted old paint endpoint behavior, but the light must
        // use the actual currently revalidated receiving plane itself.
        return Some(Receiver{live_ground:now.live_ground,..actual});
    }
    let(current,site)=now.object?;
    if let Some((before,stable))=actual.object{
        if !current.same_geometry(before)||site.id!=stable.id||site.surface!=stable.surface
            ||site.object_point_m.distance(stable.object_point_m)>0.003{return None;}
    }
    // First bind the accepted wire position to the actual winning rendered
    // object. A further original outlet/terminal ray must still be that same
    // model, active LOD, source and physical hit; use its current live plane.
    now.changed=actual.changed;Some(now)
}
fn direct_receiver(c:&Current,d:Direct)->Option<Receiver>{
    let (point,normal,ground,changed,revision)=match d.contact{
        ActionContact::Ground{point_body,normal_body,changed}=>(point_body,normal_body,true,changed,None),
        ActionContact::Object{point_body,normal_body,changed,revision}=>(point_body,normal_body,false,changed,Some(revision)),_=>return None,
    };
    let point=DVec3::from_array(point);let normal=DVec3::from_array(normal).try_normalize()?;
    (point.is_finite()&&d.source==c.source&&revision.is_none_or(|r|r==c.revision))
        .then_some(Receiver{point,normal,ground,changed,source:c.source,revision,object:None,live_ground:None})
}
fn terminal_receiver(c:&Current,e:Lifecycle)->Option<Receiver>{
    let (source,point,n,ground,changed,revision)=match e.phase{
        ConfiguredLifecyclePhase::Ground{source_sequence,point_body,normal_body,changed,..}=>(source_sequence,point_body,normal_body,true,changed,None),
        ConfiguredLifecyclePhase::Object{source_sequence,point_body,normal_body,changed,object_revision}=>(source_sequence,point_body,normal_body,false,changed,Some(object_revision)),
        _=>return None,
    };
    let point=DVec3::from_array(point);let normal=DVec3::from_array(n?).try_normalize()?;
    (source==c.source&&revision.is_none_or(|r|r==c.revision)&&point.is_finite()).then_some(Receiver{point,normal,ground,changed,source,revision,object:None,live_ground:None})
}
fn to_body(c:&Current,p:Vec3)->DVec3{c.held.frame.local_to_body(p.as_dvec3())}
fn to_local(c:&Current,p:DVec3)->Vec3{c.held.frame.body_to_local(p).as_vec3()}

fn duration_s(w:&World,h:&Handle<pcm::PcmClip>)->Option<f32>{
    let t=w.get_resource::<Assets<pcm::PcmClip>>()?.get(h)?.seconds();(t.is_finite()&&t>0.&&t<=3.).then_some(t)
}
fn local_gain(c:&Current,at:DVec3,gain:f32)->Option<f32>{
    let distance=c.listener.distance(to_local(c,at));
    (distance.is_finite()&&distance<=MAX_AUDIO_M&&c.master.is_finite()&&c.master>0.&&c.tools_group.is_finite()&&c.tools_group>0.
        &&gain.is_finite()&&gain>0.).then_some(gain*c.tools_group/(1.+0.20*distance*distance))
}
fn voice_current(w:&mut World,c:&Current,slot:&mut Option<Voice>){
    let Some(v)=*slot else{return;};let Some(gain)=local_gain(c,v.at,v.gain)else{RemoteToolFx::stop(w,slot);return;};
    if v.until<=Instant::now()||w.get_entity(v.entity).is_err(){RemoteToolFx::stop(w,slot);return;}
    if let Some(mut sink)=w.get_mut::<AudioSink>(v.entity){let actual=gain*c.master;if sink.volume().to_linear()!=actual{sink.set_volume(Volume::Linear(actual));}}
    else if let Some(mut settings)=w.get_mut::<PlaybackSettings>(v.entity){
        if settings.volume.to_linear()!=gain{settings.volume=Volume::Linear(gain);}
    }
}
fn cue(w:&mut World,c:&Current,slot:&mut Option<Voice>,handle:Handle<pcm::PcmClip>,at:DVec3,gain:f32,looping:bool,tail:f32){
    let Some(seconds)=duration_s(w,&handle)else{return;};let Some(local)=local_gain(c,at,gain)else{return;};
    let until=Instant::now()+Duration::from_secs_f32(if looping{tail.clamp(0.1,0.35)}else{seconds+0.05});
    if looping&&slot.is_some_and(|v|v.looping&&w.get_entity(v.entity).is_ok()){
        if let Some(v)=slot.as_mut(){v.until=until;v.at=at;v.gain=gain;}return;
    }
    RemoteToolFx::stop(w,slot);
    // Bevy already applies GlobalVolume to new sinks. The new source gain
    // includes actual World×Tools and distance only; the retained per-frame
    // sink correction uses the absolute master once, never a second mixer.
    let settings=if looping{PlaybackSettings::LOOP}else{PlaybackSettings::DESPAWN};
    let entity=w.spawn((AudioPlayer(handle),settings.with_volume(Volume::Linear(local)))).id();
    *slot=Some(Voice{entity,until,looping,gain,at});
}
fn direct_audio(w:&mut World,s:&mut RemoteToolFx,c:&Current,hit:Option<Receiver>,tail:f32){
    let Some(outlet)=c.held.outlets[0]else{return;};let at=to_body(c,outlet.point);
    if let Some(h)=w.get_resource::<GlobalAudioCues>().and_then(|b|b.tool(c.held.id)).cloned(){
        let continuous=duration_s(w,&h).is_some_and(|d|d>c.tool.pulse_s+0.00001);
        let new_loop=continuous&&s.action.is_none_or(|v|!v.looping||w.get_entity(v.entity).is_err());
        cue(w,c,&mut s.action,h,at,0.12,continuous,tail);
        if new_loop&&s.action.is_some_and(|v|v.looping)&&c.held.id=="feuerzeug"&&s.accent.is_none(){
            if let Some(h)=w.get_resource::<GlobalAudioCues>().map(|b|b.ignition.clone()){cue(w,c,&mut s.accent,h,at,0.075,false,0.);}
        }
    }
    if let Some(receipt)=hit.filter(|r|r.changed){
        if s.accent.is_none(){if let Some(h)=w.get_resource::<GlobalAudioCues>().map(|b|b.melt_hiss.clone()){
            cue(w,c,&mut s.accent,h,receipt.point,0.038,false,0.);
        }}
    }
}
fn configured_cue(w:&mut World,s:&mut RemoteToolFx,c:&Current,at:DVec3,impact:bool,changed:bool){
    if let Some(h)=native_configured_fx::original_remote_cue(w,c.scope.index(),impact){
        cue(w,c,if impact{&mut s.accent}else{&mut s.action},h,at,if impact&&!changed{0.075}else{0.12},false,0.);
    }
}
#[derive(Clone,Copy)]
struct Paint{stroke:SharedToolStroke,contact:Option<(Vec3,f32)>,volume:RemotePaintVolume,light_source:Option<EffectLightSource>,light_contact:Option<EffectContactRead>}
fn light_contact(receiver:Receiver,serial:u64,fresh:bool)->Option<EffectContactRead>{
    if !receiver.changed||serial==0{return None;}
    let (point,normal,kind)=if receiver.ground{let(p,n)=receiver.live_ground?;(p,n,EffectLightReceiver::Ground)}
        else{let(proof,_)=receiver.object?;(receiver.point,receiver.normal,EffectLightReceiver::Object(proof))};
    Some(EffectContactRead{actual:EffectLightContact{point_body:point,normal_body:normal,serial,fresh},receiver:kind})
}
fn paint(c:&Current,start:Vec3,end:Vec3,width:f32,phase:f32,opacity:f32,receiver:Option<Receiver>,flash:bool)->Option<Paint>{
    let len=start.distance(end);if !start.is_finite()||!end.is_finite()||!len.is_finite()||len<=0.015
        ||!width.is_finite()||width<=0.||!phase.is_finite()||!opacity.is_finite()||opacity<=0.{return None;}
    let normal=receiver.map(|r|c.held.frame.vector_to_local(r.normal).as_vec3());
    // The existing highest-quality sculpt's flames, spark fans, molten
    // clumps and short configured tails fit inside this conservative optical
    // envelope; no heat reach/radius is derived from these cosmetic terms.
    let margin=width*3.4;let radius=len*0.5+margin;
    if radius>5.75{return None;}
    // The existing Sculpt clips against its impact end/normal. An object
    // proof must describe that very plane and face the source (no reversal
    // by submit_impact); an unproven, unchanged object is not a paint target.
    let object=receiver.filter(|r|!r.ground&&r.changed).and_then(|r|r.object.map(|(o,_)|o));
    if let Some(r)=receiver.filter(|r|!r.ground){
        if object.is_none()||end!=to_local(c,r.point)||normal.is_none_or(|n|n.dot(end-start)>=0.){return None;}
    }
    let volume=RemotePaintVolume{center:(start+end)*0.5,radius,ground:receiver.filter(|r|r.ground).zip(normal).map(|(r,n)|(to_local(c,r.point),n)),object};
    let contact=receiver.zip(normal).map(|(r,n)|(n,if flash&&r.changed{opacity}else{0.}));
    Some(Paint{stroke:SharedToolStroke{id:c.held.id,start,end,width,phase,opacity},contact,volume,light_source:None,light_contact:None})
}
fn neutral(c:&Current,point:Vec3,forward:Vec3,phase:f32,alpha:f32)->Option<Paint>{
    let i=c.scope.index();
    let(span,width)=match i{
        1=>(0.12,0.055),2=>(0.23,0.070),3=>(0.22,0.060),4=>(0.29,0.078),5|6=>(0.34,0.082),
        7=>(0.50,0.105),8=>(0.58,0.128),9=>(0.40,0.085),_=>return None,
    };
    let forward=forward.try_normalize()?;let start=point+forward*0.012;
    paint(c,start,start+forward*span,width,phase,alpha,None,false)
}
fn direct_width(c:&Current,length:f32)->f32{
    let k=match c.scope.actor.index(){1=>0.085,2=>0.053,3=>0.047,4=>0.056,5=>0.068,6=>0.045,7=>0.070,8=>0.079,_=>0.061};
    (2.*(length*k).min(c.tool.width_m.map_or(0.16,|w|w*0.46))).clamp(0.02,0.34)
}
fn direct_paint(w:&World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,c:&Current,d:Direct,hit:Option<Receiver>,tail:f32,light_fresh:bool)->Vec<Paint>{
    let age=d.seen.elapsed().as_secs_f32();let alpha=(1.-(age/tail).powi(3)).clamp(0.,1.);
    let mut out=Vec::new();let i=c.scope.actor.index();
    for (n,o) in c.held.outlets.into_iter().enumerate(){let Some(o)=o else{continue;};let phase=age+n as f32*0.19;
        let grounded_stroke=(||->Option<Paint>{
            // Retain the original Feuerstein neutral pulse. A positive
            // object otherwise needs both actual receiving rays and the
            // strict exact-object volume proof; no dry-object impact.
            let hit=hit.filter(|r|(r.ground||r.changed&&r.object.is_some())&&i!=1)?;
            let end=to_local(c,hit.point);let dir=(end-o.point).try_normalize()?;
            if o.forward.dot(dir)<0.68{return None;}
            let start=o.point+dir*0.012;let origin=to_body(c,start);let f=(hit.point-origin).try_normalize()?;
            let verified=same_receiver(w,q,budget,c,origin,f,0.,hit)?;
            let end=to_local(c,verified.point);
            let mut p=paint(c,start,end,direct_width(c,start.distance(end)),phase,alpha,Some(verified),n==0)?;
            if n==0{p.light_contact=light_contact(verified,d.source,light_fresh);}Some(p)
        })();
        if let Some(mut p)=grounded_stroke.or_else(||neutral(c,o.point,o.forward,phase,alpha)){
            p.light_source=Some(EffectLightSource{point_body:to_body(c,o.point),emission:alpha});out.push(p);
        }
    }
    out
}
fn current_direct(w:&mut World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,s:&mut RemoteToolFx,c:&Current)->Vec<Paint>{
    let Some(mut d)=s.direct.take()else{return Vec::new();};
    let tail=if c.scope.actor.index()==1{0.24}else{(c.tool.pulse_s*2.5+0.1).clamp(0.10,0.35)};
    let ActionRay{eye_body,forward_body}=d.ray;
    let(origin,forward)=(DVec3::from_array(eye_body),DVec3::from_array(forward_body));
    if d.scope!=c.scope||d.source>c.source||matches!(c.scope.actor,Actor::Host{..})&&matches!(d.contact,ActionContact::NoContact(_))
        ||!ray_pose(c,origin,forward){s.silence(w);return Vec::new();}
    if d.seen.elapsed().as_secs_f32()>=tail{
        // A genuine short impulse/hiss may finish naturally within its real
        // clip lifetime. Only the continuous loop must stop on pulse expiry.
        if s.action.is_some_and(|v|v.looping){RemoteToolFx::stop(w,&mut s.action);}return Vec::new();
    }
    let hit=direct_receiver(c,d).and_then(|r|same_receiver(w,q,budget,c,origin,forward,eye_height(c)?,r));
    let light_fresh=d.fresh;
    if d.fresh{d.fresh=false;direct_audio(w,s,c,hit,tail);}
    let paint=direct_paint(w,q,budget,c,d,hit,tail,light_fresh);s.direct=Some(d);paint
}
fn start_flight(w:&World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,c:&Current,e:Lifecycle,origin:DVec3,end:DVec3,due:f64)->Option<Flight>{
    let path=end-origin;let axis=path.try_normalize()?;let len=path.length();
    if !ray_pose(c,origin,axis)||!due.is_finite()||due<=e.owner_now_s||len>60.{return None;}
    let o=c.held.outlets[0]?;let actual=to_body(c,o.point)-origin;
    let along=actual.dot(axis);
    // A real neutral third-person prop may be offset from the canonical eye
    // ray. Observe its projection on the actual accepted path; do not make
    // up a curved path that would imply another canonical origin/receiver.
    if !along.is_finite()||along<0.||along>=len||(actual-axis*along).length()>0.85
        ||o.forward.dot(c.held.frame.vector_to_local(axis).as_vec3())<0.68{return None;}
    receiver(w,q,budget,c,origin,axis,0.,end)?;
    Some(Flight{launch:e.launch,origin,end,start:e.owner_now_s,due,along})
}
fn ingest_configured(w:&mut World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,s:&mut RemoteToolFx,c:&Current,now:f64){
    let(mut action_cued,mut impact_cued)=(false,false);
    while let Some(e)=s.pending.pop_front(){
        // The enclosing actual V9/V10 or V13 event was validated before
        // conversion to this immutable internal optical read. Its actor and
        // original launch namespace are still exact here.
        let l=e.launch;if e.scope!=c.scope||l.source()>c.source||e.owner_now_s>now
            ||now-e.owner_now_s>FLIGHT_EXPIRY_S{continue;}
        let Some(o)=c.held.outlets[0]else{continue;};let at=to_body(c,o.point);
        match e.phase{
            ConfiguredLifecyclePhase::ActivationOnly=>{
                // An actually accepted no-target action has the original
                // release cue, not a fictional launch path, flight or impact.
                if !action_cued{configured_cue(w,s,c,at,false,false);action_cued=true;}
            }
            ConfiguredLifecyclePhase::Started{origin_body,end_body,due_owner_s}=>{
                let a=DVec3::from_array(origin_body);let b=DVec3::from_array(end_body);
                if !(b-a).try_normalize().is_some_and(|f|ray_pose(c,a,f)){continue;}
                if !action_cued{configured_cue(w,s,c,at,false,false);action_cued=true;}
                if s.flights.len()<MAX_FLIGHTS{if let Some(f)=start_flight(w,q,budget,c,e,a,b,due_owner_s){s.flights.insert(l.serial(),f);}}
            }
            _=>{
                let Some(f)=s.flights.get(&l.serial()).copied().filter(|f|f.launch==l)else{continue;};
                s.flights.remove(&l.serial());
                if e.owner_now_s<f.due{continue;}
                let Some(r)=terminal_receiver(c,e).and_then(|r|same_receiver(w,q,budget,c,f.origin,(f.end-f.origin).try_normalize()?,0.,r))else{continue;};
                if !impact_cued{configured_cue(w,s,c,r.point,true,r.changed);impact_cued=true;}
                if r.ground||r.changed&&r.object.is_some(){if s.impacts.len()>=MAX_IMPACTS{s.impacts.pop_front();}s.impacts.push_back(Impact{flight:f,receiver:r,at:e.owner_now_s,light_fresh:r.changed});}
            }
        }
    }
}
fn configured_paint(w:&World,q:&mut SystemState<SceneContactQuery>,budget:&mut usize,s:&mut RemoteToolFx,c:&Current,now:f64)->Vec<Paint>{
    s.flights.retain(|_,f|now-f.due<=FLIGHT_EXPIRY_S);s.impacts.retain(|i|now>=i.at&&now-i.at<IMPACT_S&&i.receiver.source==c.source);
    let mut out=Vec::new();
    for i in s.impacts.iter_mut().rev(){
        let light_fresh=std::mem::take(&mut i.light_fresh); // never replay an unpainted terminal
        if out.len()>=2{continue;}
        let axis=(i.flight.end-i.flight.origin).normalize_or_zero();
        let Some(hit)=same_receiver(w,q,budget,c,i.flight.origin,axis,0.,i.receiver)else{continue;};
        let age=now-i.at;let alpha=(1.-age/IMPACT_S).clamp(0.,1.) as f32;let start=hit.point-axis*0.38;
        if let Some(mut p)=paint(c,to_local(c,start),to_local(c,hit.point),0.18,age as f32,alpha,Some(hit),true){
            p.light_contact=light_contact(hit,i.flight.launch.serial(),light_fresh);out.push(p);
        }
    }
    if out.len()>=2{return out;}
    for f in s.flights.values().rev(){
        if now<f.start||now>=f.due{continue;}
        let path=f.end-f.origin;let len=path.length();let axis=path/len;
        if receiver(w,q,budget,c,f.origin,axis,0.,f.end).is_none(){continue;}
        let head=len*((now-f.start)/(f.due-f.start)).clamp(0.,1.);
        if head<=f.along{continue;}let tail=(head-MAX_FLIGHT_TAIL_M).max(f.along);
        // Same original sculpt and canonical travel path. A bounded neutral
        // current optical corridor (no invented receiving plane) gates paint.
        if let Some(mut p)=paint(c,to_local(c,f.origin+axis*tail),to_local(c,f.origin+axis*head),0.22,(now-f.start) as f32,1.,None,false){
            p.light_source=Some(EffectLightSource{point_body:to_body(c,p.stroke.end),emission:p.stroke.opacity});out.push(p);
        }
        if out.len()>=2{break;}
    }
    out
}
/// After actual native book/object/transform/visibility publication and the
/// existing local/Guest configured producers; the one shared late draw wins.
/// The passed proof uses the existing NativeVisualSession cache, not a new
/// volume cache or scene owner. Open failure is optically silent.
pub(super) fn present_late(w:&mut World,q:&mut SystemState<SceneContactQuery>,mut open:impl FnMut(&mut World,LocalFrame,[Option<RemotePaintVolume>;2])->[bool;2]){
    if !w.contains_resource::<RemoteToolFx>(){return;}
    w.resource_scope(|w,mut s:Mut<RemoteToolFx>|{
        s.light=None;
        if !s.observed||!s.ready{s.drop_views(w);return;}
        let Some(sc)=s.scope else{s.drop_views(w);return;};let Some(c)=current(w,sc)else{s.drop_views(w);return;};
        if s.reset{s.reset=false;s.flights.clear();s.impacts.clear();s.silence(w);}
        voice_current(w,&c,&mut s.action);voice_current(w,&c,&mut s.accent);
        let mut budget=MAX_RECEIVER_QUERIES;
        let paints=if sc.index()<DIRECT_COUNT{current_direct(w,q,&mut budget,&mut s,&c)}else{
            let now=if matches!(sc.actor,Actor::Host{..}){observed_clock(&mut s,c.host_configured_now)}else{s.now};
            let Some(now)=now else{s.drop_views(w);return;};ingest_configured(w,q,&mut budget,&mut s,&c,now);configured_paint(w,q,&mut budget,&mut s,&c,now)
        };
        if paints.is_empty()||!global_tool_presentation::late_configured_paint_enabled(w){return;}
        let mut volumes=[None;2];for(i,p)in paints.iter().take(2).enumerate(){volumes[i]=Some(p.volume);}
        let verified=open(w,c.held.frame,volumes);
        let Some(mut pool)=w.get_resource_mut::<SharedToolEffects>()else{return;};
        let(mut source,mut contact):(Option<EffectLightSource>,Option<EffectContactRead>)=(None,None);
        for (i,p) in paints.into_iter().take(2).enumerate(){if !verified[i]{continue;}
            let drawable=pool.guaranteed_visible_next()&&((p.stroke.start-c.listener).dot(c.look)>0.||(p.stroke.end-c.listener).dot(c.look)>0.);
            let submitted=if let Some((normal,flash))=p.contact{pool.submit_impact(p.stroke,normal,flash)}else{pool.submit(p.stroke)};
            if !submitted{break;}
            if drawable{
                if source.is_none(){source=p.light_source;}
                if let Some(read)=p.light_contact.filter(|n|contact.is_none_or(|old|(n.actual.fresh,n.actual.serial)>(old.actual.fresh,old.actual.serial))){contact=Some(read);}
            }
        }
        drop(pool);
        if (source.is_some()||contact.is_some())&&s.light_mount>0&&s.light_mount<u64::MAX{
            let Some(primary)=c.held.outlets[0]else{return;};
            let actor=match sc.actor{Actor::Guest(eq)=>RemoteLightActor::Guest(eq),
                Actor::Host{host_session,equipped}=>RemoteLightActor::Host{host_session,equipped}};
            s.light=Some(EffectLightRequest{owner:HeatOwner{actor:2,mount:s.light_mount},tool:c.held.id,
                scope:EffectLightScope::Remote(RemoteLightScope{binding:sc.binding,actor,source:c.source,marks:c.marks,frame:c.held.frame,primary_tip:primary.point}),source,contact});
        }
    });
}
