//! E263/E270: actual accepted local fictional restore events on the existing
//! E226 paint pool and original cue bank. No hit query, grant, or extra owner.
use super::*;
use bevy::audio::{GlobalVolume,Volume};
use global_coop_adapter::{ConfiguredVisualAction,ConfiguredVisualEvent,ConfiguredVisualStage};
use global_tool_presentation::{ConfiguredPaint,MountedToolRead,SharedToolEffects,SharedToolStroke};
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
struct Read {
    world:replica::WorldIdentity, now:Option<f64>, reset:bool,ready:bool,
    selected:Option<usize>,events:Vec<ConfiguredVisualEvent>,
}
#[derive(Clone,Copy)]
struct Flight {
    action:ConfiguredVisualAction,
    // Real mount observed at accepted launch. Paint remains strictly on the
    // accepted scene path, starting no earlier than the projected outlet.
    mounted_along_m:Option<f64>,
}
#[derive(Clone,Copy)]
struct Impact {action:ConfiguredVisualAction,point:DVec3,normal:DVec3,changed:bool,at:f64}
#[derive(Resource,Default)]
struct NativeConfiguredFx {
    active:bool, read:Option<Read>,world:Option<replica::WorldIdentity>,selected:Option<usize>,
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
        .add_systems(Startup,load_cues).add_systems(Update,present.in_set(ConfiguredPaint));
}
pub(super) fn begin_session(world:&mut World){
    if world.contains_resource::<NativeConfiguredFx>(){world.resource_scope(|w,mut fx:Mut<NativeConfiguredFx>|fx.fresh(w,true));}
}
pub(super) fn end_session(world:&mut World){
    if world.contains_resource::<NativeConfiguredFx>(){world.resource_scope(|w,mut fx:Mut<NativeConfiguredFx>|fx.fresh(w,false));}
}
pub(super) fn begin_frame(world:&mut World){
    if let Some(mut fx)=world.get_resource_mut::<NativeConfiguredFx>(){fx.read=None;}
}
/// Actual owner batch once per authoritative native tick, including same-world
/// pause. ready is the real scene/history witness, NOT the held trigger.
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,ready:bool){
    let Some(mut fx)=world.get_resource_mut::<NativeConfiguredFx>() else{return;};
    let batch=&tick.session.configured_visual;
    if !fx.active||!play.bridge.configured_heat_capability()||play.bridge.role()==SessionRole::Guest
        ||play.bridge.fault().is_some()||tick.session.authority_fault.is_some(){fx.read=None;return;}
    let Some(identity)=batch.world.filter(|w|Some(*w)==play.bridge.extended_world_identity()) else{fx.read=None;return;};
    let selected=play.bridge.economy().and_then(|e|{
        let i=e.selected_index();let n=row(i)?;
        (e.selected().supported&&e.selected().id==IDS[n]&&matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Configured(_))).then_some(i)
    });
    fx.read=Some(Read{world:identity,now:batch.owner_now_s,reset:batch.reset,ready:ready&&play.history_ready&&play.snow_ready&&!play.fatal_visual,
        selected,events:batch.events.iter().copied().filter(|e|e.actor()==preview_coop::HOST_PEER).take(256).collect()});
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
fn present(world:&mut World){
    world.resource_scope(|world,mut fx:Mut<NativeConfiguredFx>|{
        let Some(r)=fx.read.take().filter(|_|fx.active) else{fx.drop_views(world);return;};
        if fx.world!=Some(r.world){fx.fresh(world,true);fx.world=Some(r.world);}
        if r.reset||fx.selected!=r.selected{fx.drop_views(world);fx.selected=r.selected;}
        let Some(now)=r.now.filter(|t|t.is_finite()&&*t>=0.&&fx.now.is_none_or(|old|*t>=old)) else{fx.drop_views(world);return;};
        fx.now=Some(now);
        let frame=world.resource::<Pilot>().frame;
        let mounted=world.get_resource::<MountedToolRead>().copied().unwrap_or_default();
        let visible=r.ready&&r.selected.is_some()&&world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|s.is_hidden())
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
        if !r.ready{fx.drop_views(world);}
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
                    fx.flights.insert(a.serial,Flight{action:a,mounted_along_m});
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
                            fx.impacts.push_back(Impact{action:a,point,normal,changed,at:observed});
                        }
                    }
                    if audible&&voices<4{fx.cue(world,impact_cue(n),if changed{0.12}else{0.08});voices+=1;}
                }
            }
        }
        // The owner alone publishes arrival. Hide a travel pose at its due
        // stamp, but retain its identity until a terminal event/reset; a late
        // owner dispatch must not lose the real contact cue or fabricate one.
        fx.impacts.retain(|i|now-i.at<IMPACT_S);
        if !visible{return;}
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
