//! E260/E263 read-only view of a genuine remote Hauch: accepted Guest at
//! Host, or actual V11 accepted Host at Guest. One neutral original mist
//! pose in the existing fixed pool and one accepted original remote cue.
//! No impact, own cadence, predicted aim or heat authority.
use super::*;
use bevy::audio::{AudioSink,AudioSinkPlayback,GlobalVolume,Volume};
use global_tool_presentation::{SharedToolEffects,SharedToolStroke};
use preview_coop::{GuestEvent,HostEvent,RemoteAcceptedBreath};
use transport::{RemoteHostBreath,ActionContact,ActionRay,HostPresence};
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
// The existing original mono PCM is 0.52s; allow its natural tail to finish
// without forcing a second paint frame or retaining an indefinite voice.
const VOICE_LIMIT:Duration=Duration::from_millis(600);
/// Different actual actor command namespaces, even though V11's receiving
/// header is also the Guest's session binding. Do not compare the Host's
/// command number against the Guest's own action/voice frontier.
#[derive(Clone,Copy)]
enum AcceptedBreath{Guest(RemoteAcceptedBreath),Host{binding:SessionBinding,event:RemoteHostBreath}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct EventIdentity{binding:SessionBinding,actor:u64,actor_session:u64,command:u64}
impl AcceptedBreath{
    fn identity(self)->EventIdentity{match self{
        Self::Guest(e)=>EventIdentity{binding:e.binding,actor:preview_coop::GUEST_PEER,actor_session:e.binding.session,command:e.command_sequence},
        Self::Host{binding,event}=>EventIdentity{binding,actor:preview_coop::HOST_PEER,actor_session:event.host_session,command:event.command_sequence},
    }}
    fn source(self)->u64{match self{Self::Guest(e)=>e.source_sequence,Self::Host{event,..}=>event.source_sequence}}
    fn ray(self)->ActionRay{match self{Self::Guest(e)=>e.ray,Self::Host{event,..}=>event.ray}}
}
#[derive(Clone,Copy)]
struct Active{event:AcceptedBreath,seen:Instant,witness:Option<ScarfOutletWitness>,cue_consumed:bool}
struct Voice{entity:Entity,identity:EventIdentity,base:f32,started:Instant}
#[derive(Resource,Default)]
struct RemoteBreath{frontier:Option<(EventIdentity,u64)>,active:Option<Active>,voice:Option<Voice>,observed_frame:bool}
impl RemoteBreath{
    fn stop_voice(&mut self,world:&mut World){
        if let Some(v)=self.voice.take(){if let Ok(e)=world.get_entity_mut(v.entity){e.despawn();}}
    }
    fn cue(&mut self,world:&mut World,identity:EventIdentity,distance:f32,master:f32,group:f32){
        self.stop_voice(world);
        if !master.is_finite()||master<=0.||!group.is_finite()||group<=0.||!distance.is_finite()||!(0. ..=12.).contains(&distance){return;}
        let Some(handle)=world.get_resource::<GlobalAudioCues>().and_then(|b|b.tool("atem")).cloned()else{return;};
        if !world.get_resource::<Assets<pcm::PcmClip>>().is_some_and(|r|r.get(&handle).is_some()){return;}
        let base=0.12/(1.+0.20*distance*distance);
        // The real observing camera's admitted distance and World×Tools
        // group only. Bevy applies the existing GlobalVolume on creation.
        let entity=world.spawn((AudioPlayer(handle),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(base*group)))).id();
        self.voice=Some(Voice{entity,identity,base,started:Instant::now()});
    }
    fn sync_voice(&self,world:&mut World,master:f32,group:f32){
        let Some(v)=self.voice.as_ref()else{return;};let local=v.base*group;
        if let Some(mut sink)=world.get_mut::<AudioSink>(v.entity){let absolute=local*master;
            if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}
        }else if let Some(mut settings)=world.get_mut::<PlaybackSettings>(v.entity){
            if settings.volume.to_linear()!=local{settings.volume=Volume::Linear(local);}
        }
    }
}

pub(super) fn install(app:&mut App){app.init_resource::<RemoteBreath>();}
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<RemoteBreath>(){world.resource_scope(|w,mut s:Mut<RemoteBreath>|{s.stop_voice(w);*s=RemoteBreath::default();});}
}
pub(super) fn begin_frame(world:&mut World){
    if let Some(mut s)=world.get_resource_mut::<RemoteBreath>(){s.observed_frame=false;}
}
pub(super) fn suspend_frame(world:&mut World){begin_frame(world);}

/// Actual current remote actor, never the observing player's camera as
/// a substitute. Guest-at-Host keeps its exact V8/V9/V10 equipment proof.
/// Host-at-Guest has a genuine V11 already-applied accepted Hauch event,
/// not a live Host equipment selection or a guessed held state.
fn pose_current(play:&NativeSessionPlay,event:AcceptedBreath)->Option<transport::BodyPose>{
    let identity=event.identity();let binding=identity.binding;
    if play.fatal_visual||play.bridge.fault().is_some()||binding.peer!=preview_coop::GUEST_PEER
        ||identity.actor_session==0||identity.command==0||event.source()==0
        ||play.bridge.network_world()!=Some(binding.world)||play.bridge.source_sequence()?<event.source(){return None;}
    let h=play.controls.hud(&play.bridge).ok()?;
    if h.guest_session!=Some(binding.session){return None;}
    let body=match event{
        AcceptedBreath::Guest(e)=>{
            if play.bridge.role()!=SessionRole::Host||play.bridge.host_guest_equipment(binding)!=e.equipment
                ||e.equipment.is_some_and(|eq|eq.index!=0||eq.generation==0){return None;}
            let remote=h.authoritative_remote_pose?;
            if remote.binding!=binding{return None;}
            let body=global_coop_adapter::body_pose_from_peer(&remote);
            if h.confirmed_remote_pose!=Some(body){return None;}body
        }
        AcceptedBreath::Host{event:e,..}=>{
            if play.bridge.role()!=SessionRole::Guest||play.bridge.remote_host_breath_v11_status()!=(true,true,false)
                ||play.bridge.guest_session()!=Some(binding.session)||h.confirmed_pose_sequence.is_none()
                ||h.confirmed_local_pose.is_none()||e.validate().is_err(){return None;}
            let body=h.confirmed_remote_pose?;
            if play.bridge.fleet_pose_capability(){
                // Driver has a separate actual seat. Never manufacture a
                // standing Host foot pose from that rig or its camera.
                let snapshot=h.confirmed_remote_fleet?;
                if !matches!(snapshot.host,HostPresence::Foot(p) if p==body){return None;}
            }else if h.confirmed_remote_fleet.is_some(){return None;}
            if let ActionContact::Object{revision,..}=e.contact{
                if play.bridge.confirmed_object_read()?.presentation_stamp()?.revision!=revision{return None;}
            }
            body
        }
    };
    if !body.grounded||body.crouched{return None;}
    let eye=global_coop_adapter::body_pose_camera(&body);let ray=event.ray();
    let original_eye=DVec3::from_array(ray.eye_body);let original_forward=DVec3::from_array(ray.forward_body).try_normalize()?;
    // Real accepted action is still close to the same actual pose. An old
    // pulse cannot walk around, turn into a held action, or follow a rejoin.
    if !original_eye.is_finite()||eye.origin_body.distance(original_eye)>0.025||eye.forward.dot(original_forward)<0.99995{return None;}
    Some(body)
}
fn record_event(s:&mut RemoteBreath,play:&NativeSessionPlay,event:AcceptedBreath){
    let identity=event.identity();let source=event.source();
    // Host uses its actual control owner's authenticated active peer; the
    // bridge's guest_session() deliberately names only the Guest role.
    let session=match play.bridge.role(){
        SessionRole::Host=>play.controls.hud(&play.bridge).ok().and_then(|h|h.guest_session),
        SessionRole::Guest=>play.bridge.guest_session(),
        SessionRole::Solo=>None,
    };
    if play.bridge.network_world()!=Some(identity.binding.world)||session!=Some(identity.binding.session){return;}
    if s.frontier.is_some_and(|(old,old_source)|old.binding==identity.binding&&old.actor==identity.actor
        &&(old_source>=source||old.actor_session==identity.actor_session&&old.command>=identity.command)){return;}
    // Consume every actual observation at most once even when the current
    // confirmed pose or original art later declines it. Never replay hidden.
    s.frontier=Some((identity,source));
    if pose_current(play,event).is_some(){s.active=Some(Active{event,seen:Instant::now(),witness:None,cue_consumed:false});}
    else{s.active=None;}
}
/// Called only from the actual current accepted session dispatch. Denied,
/// ACK/replay, configured or historical events have no RemoteAcceptedBreath.
/// The event itself does not grant any gameplay or present a hit.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick){
    let Some(mut s)=world.get_resource_mut::<RemoteBreath>()else{return;};
    s.observed_frame=true;
    if !matches!(play.bridge.role(),SessionRole::Host|SessionRole::Guest)||play.fatal_visual||play.bridge.fault().is_some()
        ||tick.session.authority_fault.is_some(){s.active=None;return;}
    if s.active.is_some_and(|a|pose_current(play,a.event).is_none()){s.active=None;}
    match &tick.session.authority{
        SessionFrameAuthority::Host{network,..} if play.bridge.role()==SessionRole::Host=>{
            for event in network.network_events.iter().filter_map(|e|match e{HostEvent::Heat(action)=>action.remote_accepted_breath(),_=>None}){
                record_event(&mut s,play,AcceptedBreath::Guest(event));
            }
        }
        SessionFrameAuthority::Guest{network,..} if play.bridge.role()==SessionRole::Guest=>{
            for (binding,event) in network.events.iter().filter_map(|e|match e{GuestEvent::RemoteHostBreath{binding,event}=>Some((*binding,*event)),_=>None}){
                record_event(&mut s,play,AcceptedBreath::Host{binding,event});
            }
        }
        _=>s.active=None,
    }
}
/// The existing shared draw must defer (not draw twice) while this Host or
/// Guest has a current brief accepted-puff candidate. Late scene decides actual art.
pub(super) fn wants_late(world:&World)->bool{
    world.get_resource::<RemoteBreath>().filter(|s|s.observed_frame).and_then(|s|s.active)
        .is_some_and(|a|a.seen.elapsed()<LIFE&&world.get_resource::<NativeSessionPlay>().is_some_and(|p|pose_current(p,a.event).is_some()))
}
fn current_frame(world:&World,active:Active)->Option<LocalFrame>{
    let play=world.get_resource::<NativeSessionPlay>()?;let body=pose_current(play,active.event)?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    if native_swim::occupied_hands(world,&body)||!world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|s.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())||play.shop{return None;}
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if !play.snow_ready||!play.history_ready||view.center!=Some(pilot.dir)||!stream.observers_ready()
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(stamp)||play.object_guest_session!=play.bridge.guest_session()
        ||play.bridge.role()==SessionRole::Guest&&play.guest_camera_frame!=Some(pilot.frame){return None;}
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
        let Some(mut active)=s.active.take().filter(|_|s.observed_frame)else{s.stop_voice(world);return;};
        let identity=active.event.identity();
        let master=world.get_resource::<GlobalVolume>().map_or(1.,|v|v.volume.to_linear());
        let group=native_audio::group_gain(world,native_audio::AudioGroup::Tools);
        if s.voice.as_ref().is_some_and(|v|v.identity!=identity||!master.is_finite()||master<=0.||!group.is_finite()||group<=0.
            ||v.started.elapsed()>=VOICE_LIMIT||world.get_entity(v.entity).is_err()){s.stop_voice(world);}
        let age=active.seen.elapsed();
        if age>=LIFE&&s.voice.is_none(){return;}
        let listener={let mut cameras=world.query_filtered::<(&Camera,&GlobalTransform),With<GlobalCamera>>();
            cameras.single(world).ok().filter(|(c,_)|c.is_active).map(|(_,t)|t.translation()).filter(|p|p.is_finite())};
        let Some(listener)=listener else{s.stop_voice(world);return;};
        let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
        if !focused{s.stop_voice(world);return;}
        let Some(frame)=current_frame(world,active)else{s.stop_voice(world);return;};
        let Some(outlet)=remote_player::original_breath_outlet(world,identity.binding,active.witness)else{s.stop_voice(world);return;};
        // Real original scarf surface, outward from this actual published
        // marker/body basis. The millimetre-scale offset avoids self clipping.
        // This is a short neutral breath cloud, NOT a ray to any accepted hit.
        let start=outlet.point+outlet.forward*OUTSIDE_M;let end=start+outlet.forward*SPAN_M;
        let center=(start+end)*0.5;
        if !center.is_finite()||!open(world,frame,center,OPEN_RADIUS_M){s.stop_voice(world);return;}
        // Current original receiver and focus were just proven again. A
        // positive live mix change adjusts this same voice only, never replays
        // an accepted Hauch after mute or fabricates a new event.
        if master.is_finite()&&master>0.&&group.is_finite()&&group>0.{s.sync_voice(world,master,group);}
        if age<LIFE {
            // Exactly one admitted and re-proved remote activation cue, even
            // if the optional effect pool is full/off. Never restart on mute,
            // bank loss, an old event or an adjacent/fabricated contact.
            if !active.cue_consumed{active.cue_consumed=true;s.cue(world,identity,listener.distance(outlet.point),master,group);}
            if global_tool_presentation::late_configured_paint_enabled(world){
                if let Some(mut pool)=world.get_resource_mut::<SharedToolEffects>(){
                    let _=pool.submit(SharedToolStroke{id:"atem",start,end,width:WIDTH_M,phase:age.as_secs_f32(),opacity:0.88});
                }
            }
        }
        active.witness=Some(outlet.witness);
        if age<LIFE||s.voice.is_some(){s.active=Some(active);}
    });
}
