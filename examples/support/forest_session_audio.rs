//! E270: one actual native session sound owner; no legacy GlobePlay, invented
//! movement, new receipt authority, external audio or generated background music.
use super::*;
use bevy::{audio::{AudioSink,AudioSinkPlayback,GlobalVolume,Volume},input_focus::InputFocus,ui::InteractionDisabled,ui_widgets::Activate};
use global_session_audio::{MenuCue,SessionAudioBridge,SessionAudioRead,SessionMenuAudio,SessionMenuCues,SESSION_AUDIO_PRESENT_SCHEDULE};
#[path="forest_session_robot_audio.rs"]
mod robot_audio;
#[path="forest_session_supply_audio.rs"]
mod supply_audio;
#[path="forest_session_audio_groups.rs"]
mod groups;
pub(super) use groups::{AudioGroup,NativeAudioGroups,group_gain,apply_group,apply_master};

#[derive(Resource)]
struct AudioSourceRoot { root:PathBuf,fieldbook:bool }

// One weather ambience owner instead of the ordinary preview wind when an
// actual current E264 frame and original E180 bank both exist. Keep loops
// alive through gain changes; no per-frame decoder restart or music.
use global_weather::ambience::{AmbienceInput,AmbiencePlanner,Layer,AMBIENCE_BUS_BUDGET,CALL_PATHS};
#[derive(Resource)]
struct WeatherAmbienceCues {
    base:[Handle<pcm::PcmClip>;3],
    forest:Option<Handle<pcm::PcmClip>>,
    calls:[Option<Handle<pcm::PcmClip>>;3],
    riparian:Option<Handle<pcm::PcmClip>>,
}
// Keep the historical first three voice indices exactly unchanged.
const WEATHER_LAYERS:[Layer;4]=[Layer::Ice,Layer::Hangar,Layer::Storm,Layer::Forest];
// One verified, real CC0 field recording. Historical packages without the
// selected recipe may omit it; their original voices and gains are untouched.
const RIPARIAN_PATH:&str="audio/biomes/riparian_trickle.wav";
const RIPARIAN_BYTES:usize=1_857_846;
const RIPARIAN_FNV:u64=0xefa0_edb1_2678_ba5f;
fn original_riparian(root:&Path,clips:&mut Assets<pcm::PcmClip>)->Option<Handle<pcm::PcmClip>>{
    let path=root.join(RIPARIAN_PATH);
    let bytes=match std::fs::read(path){
        Ok(data)=>data,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return None,
        Err(e)=>{eprintln!("E290_RIPARIAN_AUDIO: {e}");return None;}
    };
    if bytes.len()!=RIPARIAN_BYTES||bytes.iter().fold(0xcbf2_9ce4_8422_2325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100_0000_01b3))!=RIPARIAN_FNV{
        eprintln!("E290_RIPARIAN_AUDIO original payload identity mismatch");return None;
    }
    match pcm::PcmClip::from_wav(&bytes){
        Ok(clip) if (29.02..29.04).contains(&clip.seconds())=>Some(clips.add(clip)),
        _=>{eprintln!("E290_RIPARIAN_AUDIO invalid original PCM");None}
    }
}
impl WeatherAmbienceCues {
    fn original(root:&Path,clips:&mut Assets<pcm::PcmClip>)->Result<Self,String> {
        let values=WEATHER_LAYERS[..3].iter().map(|layer|{
            let path=layer.def().asset;
            let bytes=std::fs::read(root.join(path)).map_err(|e|format!("{path}: {e}"))?;
            pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{path}: {e}"))
        }).collect::<Result<Vec<_>,_>>()?;
        let handles=values.into_iter().map(|clip|clips.add(clip)).collect::<Vec<_>>();
        let base=handles.try_into().map_err(|_|"incomplete original weather ambience")?;
        // Optional here so a missing/corrupt forest WAV cannot silence the
        // existing valid weather bank. Release packaging verifies the asset.
        let path=Layer::Forest.def().asset;
        let forest=match std::fs::read(root.join(path)).map_err(|e|format!("{path}: {e}"))
            .and_then(|bytes|pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{path}: {e}"))){
            Ok(clip)=>Some(clips.add(clip)),
            Err(e)=>{eprintln!("E255_RELEASED_FOREST_AUDIO original unavailable: {e}");None}
        };
        // E110's existing three CC0 field calls, independently optional.
        // Never fail or replace the weather bed when one call is unavailable.
        let calls=CALL_PATHS.map(|path|match std::fs::read(root.join(path)).map_err(|e|format!("{path}: {e}"))
            .and_then(|bytes|pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{path}: {e}")))
            .and_then(|clip|if (0.1..=1.5).contains(&clip.seconds()){Ok(clip)}else{Err(format!("{path}: not a short original call"))}){
                Ok(clip)=>Some(clips.add(clip)),
                Err(e)=>{eprintln!("E255_FOREST_CALL original unavailable: {e}");None}
            });
        let riparian=original_riparian(root,clips);
        Ok(Self{base,forest,calls,riparian})
    }
    fn handle(&self,index:usize)->Option<&Handle<pcm::PcmClip>> {
        if index==3 {self.forest.as_ref()}else{self.base.get(index)}
    }
}
// Sparse cosmetic calls follow the existing accepted 30 Hz world phase.
// No new clock, population, actual animal entity or random number state.
const CALL_SLOT:u64=20*(global_world_time::WORLD_TICK_HZ as u64);
const CALL_SLACK:u64=global_world_time::WORLD_TICK_HZ as u64;
#[derive(Default,Debug)]
struct ForestCallClock {
    previous:Option<u64>,
    highest:Option<u64>,
}
fn call_hash(mut n:u64)->u64 {
    n=(n^(n>>30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n=(n^(n>>27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    n^(n>>31)
}
fn call_event(seed:u64,slot:u64)->Option<(u64,usize)> {
    let h=call_hash(seed^slot.wrapping_mul(0x9e37_79b9_7f4a_7c15)^0x395a_420f_255c_180b);
    // Keep events away from slot edges; bounded accepted single-tick-gap
    // crossings can then only contain an event from their destination slot.
    let tick=slot.checked_mul(CALL_SLOT)?.checked_add(90+h%390)?;
    Some((tick,((h>>32)%3)as usize))
}
impl ForestCallClock {
    fn gap(&mut self){self.previous=None;}
    fn observe(&mut self,seed:u64,tick:u64,eligible:bool)->Option<usize>{
        let prior=self.previous.take();
        let ordered=self.highest.is_none_or(|old|tick>=old);
        self.highest=Some(self.highest.map_or(tick,|old|old.max(tick)));
        if !eligible||!ordered{return None;}
        self.previous=Some(tick);
        let previous=prior?;
        if tick<=previous||tick-previous>CALL_SLACK{return None;}
        let (event,index)=call_event(seed,tick/CALL_SLOT)?;
        (previous<event&&event<=tick).then_some(index)
    }
}
#[derive(Clone,Copy)]
struct ForestCallVoice{entity:Entity,anchor:DVec3,expires:u64}
/// E290 acoustic art direction. No second mixer, weather or animal authority.
/// A real selected-biome CC0 trickle augments the approved E180 wind/forest
/// and E110 calls only where the actual nearby wet terrain is thawed.
#[derive(Clone,Copy,Debug,PartialEq)]
struct BiomeAmbienceTone{wind:f32,forest:f32,call:f32,riparian:f32}
impl Default for BiomeAmbienceTone{fn default()->Self{Self{wind:1.,forest:1.,call:1.,riparian:0.}}}
impl BiomeAmbienceTone{
    fn from_weights(weights:[f64;7],local_release:f32)->Option<Self>{
        if !local_release.is_finite()||!(0. ..=1.).contains(&local_release)
            ||weights.iter().any(|w|!w.is_finite()||!(0. ..=1.).contains(w))
            ||(weights.iter().sum::<f64>()-1.).abs()>1e-10{return None;}
        use terrain::biome::{Biome,ALL_BIOMES};
        // Wet shore and woodland are sheltered acoustically; open meadow,
        // arid highlands and tundra retain more of the actual wind recording.
        // The forest/call weights are applied ONLY to a separately verified
        // actual released crown, never a new sound inferred from a biome.
        let mut wind=0.;let mut forest=0.;let mut call=0.;
        for b in ALL_BIOMES{
            let (w,f,c)=match b{
                Biome::Conifer=>(0.74,1.00,0.96),
                Biome::MixedWood=>(0.80,1.00,1.00),
                Biome::Meadow=>(1.05,0.62,0.65),
                Biome::Wetland=>(0.72,0.72,0.82),
                Biome::Highland=>(1.32,0.34,0.28),
                Biome::Tundra=>(1.35,0.18,0.16),
                Biome::Desert=>(1.22,0.12,0.10),
            };
            let weight=weights[b as usize] as f32;
            wind+=w*weight;forest+=f*weight;call+=c*weight;
        }
        // Prior to exposing local ground/water, preserve the original frozen
        // sphere's wind. Any actual released nearby crown still has its own
        // separately confirmed (and potentially already audible) release.
        Some(Self{wind:1.+(wind-1.)*local_release,forest,call,riparian:0.})
    }
    fn approach(&mut self,target:Self,dt:f32){
        let t=1.-(-dt.clamp(0.,0.25)/1.2).exp();
        self.wind+=(target.wind-self.wind)*t;
        self.forest+=(target.forest-self.forest)*t;
        self.call+=(target.call-self.call)*t;
    }
    fn apply(self,input:&mut AmbienceInput){
        input.wind=(input.wind*self.wind).clamp(0.,1.);
        input.released_forest=(input.released_forest*self.forest).clamp(0.,1.);
    }
}
/// A fixed near-listener metre footprint sees actual accepted micro-thaw, not
/// a binary-biome or altitude guess. Project three body axes continuously;
/// at a pole an aligned axis simply samples the center instead of introducing
/// a tangent-basis seam. No scan or allocation proportional to planet size.
fn listener_thaw(direction:DVec3,radius_m:f64,mut frost_at:impl FnMut(DVec3)->Option<u8>)->Option<f32>{
    if !radius_m.is_finite()||radius_m<=0.{return None;}
    let q=direction.try_normalize()?;
    let mut frost=2.*f32::from(frost_at(q)?);
    for axis in [DVec3::X,DVec3::Y,DVec3::Z]{
        let tangent=axis-q*axis.dot(q);
        for metres in [-4.,4.]{
            let d=(q+tangent*(metres/radius_m)).try_normalize()?;
            frost+=f32::from(frost_at(d)?);
        }
    }
    Some((1.-frost/(8.*255.)).clamp(0.,1.))
}
/// Only locally confirmed thaw ON wet terrain, not a biome name or nearby
/// cleared dry patch. Wetland supports a quieter diffuse trickle than a lake.
/// Reuse the same bounded seven-sample footprint; frozen cells skip terrain.
fn released_riparian(direction:DVec3,radius_m:f64,
    mut frost_at:impl FnMut(DVec3)->Option<u8>,mut water_at:impl FnMut(DVec3)->Option<terrain::WaterKind>)->Option<f32>{
    use terrain::WaterKind;
    listener_thaw(direction,radius_m,|d|{
        let frost=frost_at(d)?;
        if frost==255{return Some(255);}
        match water_at(d)?{
            WaterKind::Dry=>Some(255),
            WaterKind::Lake=>Some(frost),
            WaterKind::Wetland=>Some(255-(((255-frost)as f32*0.65).round()as u8)),
        }
    })
}
fn selected_biome_ambience(play:&NativeSessionPlay,view:&WorldView,pilot:&Pilot,seated:bool)->Option<BiomeAmbienceTone>{
    let profile=play.bridge.profile();let size=profile.selected_size()?;
    let frost=play.bridge.surface()?;
    if !profile.matches_frost_geometry(frost)||profile.identity().seed!=view.terrain.seed()
        ||view.terrain.selected_planet_recipe()!=Some(size.terrain_recipe())
        ||!view.layout.matches_terrain(&view.terrain){return None;}
    // The caller already proved actual visible scene and occupied-seat
    // observer readiness. Foot/Guest uses only the authenticated local pose.
    let direction=if seated{pilot.dir.try_normalize()?}else{
        let pose=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
        DVec3::from_array(pose.camera_origin).try_normalize()?
    };
    let mix=view.terrain.biome_mix(direction)?;
    let local_release=listener_thaw(direction,frost.radius_m(),|d|frost.frost_at(d))?;
    let mut tone=BiomeAmbienceTone::from_weights(mix.weights(),local_release)?;
    if local_release>0.{
        tone.riparian=released_riparian(direction,frost.radius_m(),|d|frost.frost_at(d),
            |d|view.terrain.sample(d).map(|s|s.water))?;
    }
    Some(tone)
}
#[derive(Default)]
struct WeatherAmbience {
    planner:AmbiencePlanner,
    voices:[Option<Entity>;4],
    generation:Option<u64>,
    call_clock:ForestCallClock,
    call_binding:Option<(u64,DVec3)>,
    call:Option<ForestCallVoice>,
    biome_tone:BiomeAmbienceTone,
    riparian_voice:Option<Entity>,
    riparian_share:f32,
}
impl WeatherAmbience {
    fn stop_call(&mut self,commands:&mut Commands){
        if let Some(voice)=self.call.take(){commands.entity(voice.entity).try_despawn();}
    }
    fn clear_beds(&mut self,commands:&mut Commands){
        for e in self.voices.iter_mut().filter_map(Option::take) {commands.entity(e).try_despawn();}
        if let Some(e)=self.riparian_voice.take(){commands.entity(e).try_despawn();}
        self.riparian_share=0.;
        self.stop_call(commands);self.call_clock.gap();self.call_binding=None;self.planner=AmbiencePlanner::default();
        self.biome_tone=BiomeAmbienceTone::default();
    }
    fn clear(&mut self,commands:&mut Commands) {
        self.clear_beds(commands);
        *self=Self::default();
    }
    fn present(&mut self,commands:&mut Commands,sinks:&mut Query<&mut AudioSink>,bank:Option<&WeatherAmbienceCues>,
        weather:Option<&global_weather::ForestWeatherFrame>,forest:Option<&global_living_nature::ReleasedForestRead>,
        biome:Option<BiomeAmbienceTone>,call_allowed:bool,players:&Query<(),With<AudioPlayer<pcm::PcmClip>>>,
        generation:u64,dt:f32,master:f32,group:f32) {
        if generation==0||!master.is_finite()||!(0.0..=1.0).contains(&master)
            ||!group.is_finite()||!(0. ..=1.).contains(&group)||!dt.is_finite()||dt<0. {
            self.clear(commands);return;
        }
        if self.generation!=Some(generation) {self.clear(commands);self.generation=Some(generation);}
        // Absence resets audible loops but retains the same lifetime's call
        // high-water mark. No calls are replayed after reconnect/focus gaps.
        let (Some(bank),Some(weather))=(bank,weather) else {self.clear_beds(commands);return;};
        let mut input=AmbienceInput {epoch:generation,since_epoch_s:weather.visual_time_s,..default()};
        // Only the actual verified current exterior crown read can add the
        // original released-forest bed to the existing shared mix.
        weather.apply_ambience(&mut input);
        if let Some(read)=forest.filter(|_|bank.forest.is_some()) {
            input.released_forest=read.release;
            input.forest_distance_m=read.distance_m;
            input.forest_anchor_abs_m=Some(read.anchor.to_array());
        }
        let selected_tone=biome.filter(|_|weather.hud.confirmed_cover==Some(0.));
        if let Some(target)=selected_tone{
            self.biome_tone.approach(target,dt);
            self.biome_tone.apply(&mut input);
        }else{
            // Legacy, hidden or foreign context: keep the exact original
            // inputs/asset phase, not a lingering selected-biome gain.
            self.biome_tone=BiomeAmbienceTone::default();
        }
        let planned=self.planner.update(input,dt);
        // Actual nearby released crown only. A call is a short diffuse cue
        // modulated by real proximity, not a purported located bird mesh.
        let shared=&weather.shared;
        let calm=shared.wind.is_finite()&&shared.wind<=0.55
            &&shared.storm.is_finite()&&shared.storm<=0.12
            &&shared.snow.is_finite()&&shared.snow<=0.05
            &&shared.ice_rain.is_finite()&&shared.ice_rain<=0.03
            &&shared.fog.is_finite()&&shared.fog<=0.35;
        let tick=shared.tick;
        let forward=self.call_clock.highest.is_none_or(|prior|tick>=prior);
        let call_source=forest.filter(|_|call_allowed&&master>0.&&group>0.&&calm&&forward&&weather.hud.confirmed_cover==Some(0.));
        let binding=call_source.map(|r|(r.seed,r.anchor));
        if self.call_binding!=binding
            ||self.call_clock.previous.is_some_and(|prior|tick<prior||tick-prior>CALL_SLACK){
            self.stop_call(commands);self.call_clock.gap();
        }
        self.call_binding=binding;
        let admitted=self.call_clock.observe(call_source.map_or(0,|r|r.seed),tick,call_source.is_some());
        if self.call.is_some_and(|v|!players.contains(v.entity)){self.call=None;}
        if self.call.is_some_and(|v|tick>=v.expires||call_source.is_none_or(|r|r.anchor!=v.anchor)){
            self.stop_call(commands);
        }
        let call_base=call_source.map_or(0.,|r|{
            let proximity=((38.-r.distance_m)/24.).clamp(0.,1.);
            // Calls have a quieter original RMS than the existing loops, so
            // reserve an audible but bounded fraction of the same 0.12 bus.
            0.078*r.release.sqrt()*proximity*proximity*(3.-2.*proximity)
        });
        let call_base=if selected_tone.is_some(){call_base*self.biome_tone.call}else{call_base};
        let call_gain=call_base*group;
        if call_gain<=0.0001{self.stop_call(commands);}
        if let Some(voice)=self.call{
            if let Ok(mut sink)=sinks.get_mut(voice.entity){
                let absolute_gain=call_gain*master;
                if sink.volume().to_linear()!=absolute_gain{sink.set_volume(Volume::Linear(absolute_gain));}
            }
        }else if call_gain>0.0001{
            if let Some((source,handle))=call_source.zip(admitted.and_then(|i|bank.calls[i].as_ref())){
                let entity=commands.spawn((AudioPlayer(handle.clone()),
                    PlaybackSettings::DESPAWN.with_volume(Volume::Linear(call_gain)))).id();
                // Additional fixed upper lifetime even if an unavailable
                // output device fails to create the automatically retired sink.
                self.call=Some(ForestCallVoice{entity,anchor:source.anchor,expires:tick.saturating_add(2*CALL_SLACK)});
            }
        }
        // Scale the shared bus ONCE after allocating its actual call/bed
        // budget. The live master is applied only to actual existing sinks.
        let shared_budget=(AMBIENCE_BUS_BUDGET-self.call.map_or(0.,|_|call_base)).max(0.);
        let water_target=selected_tone.filter(|_|bank.riparian.is_some()&&input.enabled).map_or(0.,|tone|{
            // Same actual weather and warning duck; the 0.62 cap keeps wind
            // and existing forest bed in the remaining shared budget.
            let calm=(1.-input.storm.clamp(0.,1.))* (1.-input.shelter.clamp(0.,1.));
            0.62*tone.riparian.clamp(0.,1.)*calm*if input.warning_active{0.35}else{1.}
        });
        // A genuine old/legacy route starts at zero forever. A selected
        // outdoor/indoor crossing fades the one already-running PCM voice.
        self.riparian_share+=(water_target-self.riparian_share)*(1.-(-dt.clamp(0.,0.25)/0.85).exp());
        let water_budget=(shared_budget*self.riparian_share).clamp(0.,shared_budget);
        let water_local=water_budget*group;
        if let Some(e)=self.riparian_voice{
            if !players.contains(e){self.riparian_voice=None;}
            else if let Ok(mut sink)=sinks.get_mut(e){
                let absolute=water_local*master;
                if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}
            }
        }else if water_local>0.0001&&master>0.{
            if let Some(handle)=bank.riparian.as_ref(){
                self.riparian_voice=Some(commands.spawn((AudioPlayer(handle.clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(water_local)))).id());
            }
        }
        let bed_budget=shared_budget-water_budget;
        for (index,layer) in WEATHER_LAYERS.iter().copied().enumerate() {
            let local_gain=(planned[layer.index()].gain*bed_budget).clamp(0.,bed_budget)*group;
            let absolute_gain=local_gain*master;
            if let Some(e)=self.voices[index] {
                // Bevy applies GlobalVolume to new sinks once; live changes use
                // this absolute value only, with no second decoder multiplier.
                if let Ok(mut sink)=sinks.get_mut(e) {if sink.volume().to_linear()!=absolute_gain {sink.set_volume(Volume::Linear(absolute_gain));}}
                // A zero-gain loop retains its real playback phase until the
                // actual weather lifetime ends, avoiding restart/click churn.
            } else if local_gain>0.0001&&master>0. {
                if let Some(handle)=bank.handle(index){
                    self.voices[index]=Some(commands.spawn((AudioPlayer(handle.clone()),
                        PlaybackSettings::LOOP.with_volume(Volume::Linear(local_gain)))).id());
                }
            }
        }
    }
}
/// Only successive authenticated host-confirmed Guest foot positions. No
/// predicted local movement distance, heat ACK, tool authority or footsteps
/// for a remote/airborne actor. Reset with actual binding/visibility.
#[derive(Clone,Copy)]
struct GuestFootAudio {sequence:u64,foot:DVec3,grounded:bool}
#[derive(Resource,Default)]
struct NativeAudioClock {
    generation:u64,
    serial:u64,
    active:bool,
    guest_binding:Option<(Option<u64>,Option<u64>)>,
    guest_foot:Option<GuestFootAudio>,
    // Last actually presented local station source; never inferred from an
    // input or a stale Guest read. Reset on real lifecycle transitions.
    local_source:Option<(replica::WorldIdentity,u64)>,
    read:Option<SessionAudioRead>,
}
impl NativeAudioClock {
    fn new_lifetime(&mut self)->bool {
        self.read=None;self.serial=0;self.guest_binding=None;self.guest_foot=None;self.local_source=None;
        let Some(next)=self.generation.checked_add(1) else {self.active=false;return false;};
        self.generation=next;self.active=true;true
    }
}
#[derive(Resource,Default)]
pub(super) struct MenuQueue(Vec<MenuCue>);
impl MenuQueue {
    pub(super) fn offer(&mut self,cue:MenuCue) {if !self.0.contains(&cue)&&self.0.len()<6 {self.0.push(cue);}}
}

pub(super) fn install(app:&mut App,root:PathBuf,fieldbook:bool) {
    if fieldbook{groups::install(app).expect("valid private native audio groups");}
    register(app,root,fieldbook);
}
/// Future approved product path: the existing one mixer and actual native
/// audio systems, with specifically typed private preference ownership.
pub(super) fn install_product(app:&mut App,root:PathBuf,file:product_startup::ProductPreferenceFile)->Result<(),String>{
    groups::install_product(app,file)?;
    register(app,root,true);
    Ok(())
}
fn register(app:&mut App,root:PathBuf,fieldbook:bool) {
    let mut clock=NativeAudioClock::default();
    if app.world().contains_resource::<NativeSessionPlay>() {clock.new_lifetime();}
    app.insert_resource(clock).insert_resource(AudioSourceRoot {root,fieldbook})
        .add_systems(Startup,load_audio)
        // Always run, including no active owner. A removed world must not
        // leave its old wind/action/melt/foot entities in the actual game.
        // Last observes all completed PostUpdate scene/life/visibility data
        // and, crucially, all Bevy audio sink insertions and auto-cleanups.
        // The entire existing owner (including nested preview/controller
        // voices, weather and robots) replaces/stops only in this schedule.
        .add_systems(SESSION_AUDIO_PRESENT_SCHEDULE,present_audio);
    if fieldbook {
        app.init_resource::<MenuQueue>().init_resource::<supply_audio::SupplyAudioMix>()
            // Retained source rebasing stays before propagation, hence also
            // before Bevy's playback set; it may retire invalid old entities.
            .add_systems(PostUpdate,supply_audio::rebase_existing.before(bevy::transform::TransformSystems::Propagate))
            // Same actual camera/paid originals/loading visibility, now all
            // completed before manual spatial voice replacement or stop.
            .add_systems(SESSION_AUDIO_PRESENT_SCHEDULE,supply_audio::present.before(present_audio))
            .add_observer(navigation_action)
            // Focus detection remains after the real object scene; actual
            // menu playback consumes the same bounded queue after the barrier.
            .add_systems(PostUpdate,focus_cue.after(native_object_scene))
            .add_systems(SESSION_AUDIO_PRESENT_SCHEDULE,present_menu_audio);
    }
}
fn load_audio(mut commands:Commands,root:Res<AudioSourceRoot>,mut clips:ResMut<Assets<pcm::PcmClip>>,visuals:Option<Res<native_visuals::NativeVisualSession>>) {
    match GlobalAudioCues::load_originals(&root.root,&mut clips) {
        Ok(cues)=>{commands.insert_resource(cues);}
        Err(e)=>{eprintln!("E270_NATIVE_AUDIO original bank unavailable: {e}");}
    }
    if visuals.as_ref().is_some_and(|v|v.selected_weather_audio()) {
        match WeatherAmbienceCues::original(&root.root,&mut clips) {
            Ok(cues)=>{commands.insert_resource(cues);}
            Err(e)=>{eprintln!("E270_WEATHER_AUDIO original bank unavailable: {e}");}
        }
    }
    if root.fieldbook {
        match robot_audio::RobotAudioCues::original(&root.root,&mut clips){
            Ok(cues)=>{commands.insert_resource(cues);}
            Err(e)=>eprintln!("E268_NATIVE_ROBOT_AUDIO original bank unavailable: {e}"),
        }
        match supply_audio::SupplyAudioCues::original(&root.root,&mut clips){
            Ok(cues)=>{commands.insert_resource(cues);}
            Err(e)=>eprintln!("E270_NATIVE_SUPPLY_AUDIO original bank unavailable: {e}"),
        }
        match SessionMenuCues::load_originals(&root.root,&mut clips) {
            Ok(cues)=>{commands.insert_resource(cues);}
            Err(e)=>eprintln!("E270_MENU_AUDIO original bank unavailable: {e}"),
        }
    }
}
pub(super) fn begin_session(world:&mut World) {
    if let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() {clock.new_lifetime();}
}
pub(super) fn end_session(world:&mut World) {
    if let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() {
        clock.read=None;clock.active=false;clock.serial=0;clock.guest_binding=None;clock.guest_foot=None;clock.local_source=None;
    }
}
pub(super) fn begin_frame(world:&mut World) {
    if let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() {clock.read=None;}
}
fn current_scene(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,view:&WorldView)->bool {
    let mark=play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp());
    mark.is_some() && mark==play.object_stamp && play.object_scene_frame==Some(pilot.frame)
        && play.bridge.guest_session()==play.object_guest_session && view.center.is_some()
        && stream.observers_ready() && play.scene_snow_usable() && play.history_ready && !play.fatal_visual
        && play.bridge.fault().is_none() && play.bridge.surface().is_some()
        && (play.bridge.role()!=SessionRole::Guest||play.guest_camera_frame==Some(pilot.frame)&&view.center==Some(pilot.dir))
}
fn local_station_source(play:&NativeSessionPlay)->Option<(replica::WorldIdentity,u64)>{
    selected_local_snow_motion_owner(play)?;
    Some((play.bridge.station_solo_world()?,play.bridge.source_sequence()?))
}
fn continuous_source_is_current(old:Option<(replica::WorldIdentity,u64)>,current:(replica::WorldIdentity,u64))->bool{
    old.is_some_and(|(world,source)|world==current.0&&source<=current.1)
}
pub(super) fn ready_before_dispatch(world:&mut World,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,input:ControlFrame,
    pending_visual_authority:bool)->bool {
    // Pending authority is already proved by the sole real dispatcher; the
    // audio adapter still checks the exact selected local world/prior and
    // normal modal gates. This is a read, not another heat authorization.
    let pending=pending_visual_authority&&pilot.captured&&local_station_source(play).is_some()
        &&current_local_snow_motion_prior(play,pilot,world.get_resource::<GlobeSnow>()).is_some();
    if !world.contains_resource::<NativeAudioClock>() || input.simulation_paused || input.local.shop_open
        || world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden())
        || world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        || !(pending||current_scene(play,pilot,stream,world.resource::<WorldView>())) {return false;}
    let mut window=world.query_filtered::<&Window,With<PrimaryWindow>>();
    window.single(world).ok().is_some_and(|w|w.focused)
}
// Presentation-only gate: keep the actual read and its monotone receipts,
// ambient/step data and authenticated Guest equipment identity. Disabling the
// tool channels stops existing voices/tails without resetting their frontier.
fn suppress_swimmer_tool_audio(read:&mut SessionAudioRead,occupied:bool) {
    if occupied {read.controls_enabled=false;read.held=false;}
}
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,input:ControlFrame,ready:bool,pending_visual_authority:bool) {
    if !world.get_resource::<NativeAudioClock>().is_some_and(|clock|clock.active) {return;}
    // Dispatch owns a copy of the input and may have entered the water during
    // this frame. Use the same confirmed body/hands witness as the native tool
    // presenter, not the pre-dispatch key state or Guest prediction.
    let occupied=tick.hud.confirmed_local_pose.as_ref().is_some_and(|body|native_swim::occupied_hands(world,body));
    let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() else {return;};
    let binding=(play.bridge.role()==SessionRole::Guest).then(||(play.bridge.guest_session(),play.bridge.guest_object_generation()));
    if clock.guest_binding!=binding {
        if !clock.new_lifetime() {return;}
        clock.guest_binding=binding;
    }
    let Some(serial)=clock.serial.checked_add(1) else {clock.read=None;clock.active=false;clock.guest_foot=None;return;};
    clock.serial=serial;
    // A matched direct Guest delta may dirty the snow during this dispatch.
    // Capture only the actual prior-ready scene/camera policy; PostUpdate
    // must recheck the current installed scene before any sound is played.
    let v8_guest=play.bridge.role()==SessionRole::Guest&&play.bridge.guest_action_v8_status().1;
    let v9_guest=play.bridge.role()==SessionRole::Guest&&play.bridge.guest_equipment_v9_status().1;
    // The same resident-shell exception as input and held-tool presentation is local-only.
    let ready=ready&&play.history_ready&&(play.scene_snow_usable()||v8_guest||v9_guest
        ||pending_visual_authority&&local_station_source(play).is_some())&&!play.fatal_visual;
    let mut read=SessionAudioRead::from_confirmed(clock.generation,serial,ready,&play.bridge,tick,input);
    if play.bridge.role()==SessionRole::Guest{
        let current=if ready&&read.is_some()&&input.local.controls_enabled&&!input.local.shop_open&&!input.simulation_paused
            &&play.bridge.guest_session().is_some()&&tick.hud.guest_session==play.bridge.guest_session(){
            tick.hud.confirmed_pose_sequence.zip(tick.hud.confirmed_local_pose).and_then(|(sequence,p)|{
                let foot=DVec3::from_array(p.foot_body);
                (sequence>0&&foot.is_finite()&&foot.length_squared()>0.).then_some(GuestFootAudio{sequence,foot,grounded:p.grounded})
            })
        }else{None};
        let previous=std::mem::replace(&mut clock.guest_foot,current);
        if let (Some(r),Some(current))=(read.as_mut(),current){
            r.grounded=current.grounded;
            if let Some(old)=previous.filter(|old|old.sequence<current.sequence&&old.grounded&&current.grounded){
                // Actual accepted displacement on the existing reference sphere,
                // not the Guest prediction or an interpolated walk path.
                // Large gaps/teleports do not synthesize a step backlog.
                let distance=arc(old.foot.normalize(),current.foot.normalize());
                let height=(old.foot.length()-current.foot.length()).abs();
                if distance.is_finite()&&distance<=(f64::from(r.dt_s)*20.+0.20).min(1.0)&&height<=distance+0.30 {
                    r.grounded_distance_m=distance;
                }
            }
            // Legacy Guest keeps ambient/confirmed steps only. V8 still
            // contains no predicted/held activation. PostUpdate fills the
            // identical accepted native visual decision, if current there.
            r.controls_enabled=false;r.held=false;r.supported=false;r.local_confirmed_change=None;r.local_confirmed_object=None;
            if v9_guest{
                // Configured V10 uses the one specialized original cue bank
                // and exact owner lifecycle. Keep only ambient/grounded steps
                // in the generic direct controller; no duplicate activation.
                if let Some((eq,tool,offer))=play.controls.guest_equipped_tool(&play.bridge)
                    .filter(|(_,t,_)|matches!(&t.effect,preview_economy::ForestHeatEffect::Direct)){
                    r.guest_equipment_v9=Some(eq);r.controls_enabled=input.local.controls_enabled&&!input.local.shop_open
                        &&!input.simulation_paused&&play.bridge.guest_equipment_pending().is_none();
                    // Held is only a release/stop gate for a real existing
                    // accepted continuous voice. It never starts a V9 voice.
                    r.held=r.controls_enabled&&input.local.heat_held;
                    r.supported=tool.supported;r.tool_id=tool.id.clone();r.selected_index=usize::from(eq.index);r.pulse_s=offer.step_s as f32;
                }
            }else if v8_guest{
                if let Some(tool)=play.controls.guest_idle_tool(&play.bridge){
                    r.guest_action_v8=true;r.controls_enabled=input.local.controls_enabled&&!input.local.shop_open&&!input.simulation_paused;
                    r.supported=tool.supported;r.tool_id=tool.id.clone();r.selected_index=0;r.pulse_s=tool.pulse_s;
                }
            }
        }
    }else{clock.guest_foot=None;}
    // Last, after all Guest tool-mode overrides, so neither the original held
    // input nor an authenticated pre-entry action can leave a swimming voice.
    if let Some(r)=read.as_mut(){suppress_swimmer_tool_audio(r,occupied);}
    clock.read=read;
}
fn master_volume(volume:Option<&GlobalVolume>)->f32 {volume.map_or(1.,|v|v.volume.to_linear())}
fn present_audio(
    mut commands:Commands, clips:Res<Assets<pcm::PcmClip>>,cues:Option<Res<GlobalAudioCues>>,
    play:Option<Res<NativeSessionPlay>>,mut clock:ResMut<NativeAudioClock>,
    pilot:Res<Pilot>,view:Res<WorldView>,stream:Res<GlobalStreamRender>,
    camera:Single<&Camera,With<GlobalCamera>>,window:Single<&Window,With<PrimaryWindow>>,
    book:Option<Res<cozy_menu::FieldState>>,map:Option<Res<native_interface::NativeMapFrame>>,
    volume:Option<Res<GlobalVolume>>,mut last_gain:Local<Option<f32>>,mut audio:Local<SessionAudioBridge>,
    weather_context:(Option<Res<WeatherAmbienceCues>>,Option<Res<native_visuals::NativeVisualSession>>,
        Local<WeatherAmbience>,Query<&mut AudioSink>,Res<Time>,Option<Res<fleet::Fleet>>,robot_audio::RobotAudioContext,
        Option<Res<global_living_nature::ReleasedForestRead>>,Option<Res<global_weather::sky::SkyPresentation>>,
        Query<(),With<AudioPlayer<pcm::PcmClip>>>,
        (Option<Res<native_fleet::NativeFleetFrame>>,Option<Res<GlobalDecorBridge>>,
         Option<Res<VerifiedOwnerTreeBank>>,Option<Res<native_owner_trees::NativeOwnerTreeCollision>>,
         Option<Res<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>>,
         Option<Res<native_fleet::NativeFleetOriginals>>),Option<Res<NativeAudioGroups>>,
        (Option<Res<GlobeSnow>>,Option<Res<cozy_menu::loading::LoadingScreen>>)),
) {
    let (weather_bank,visuals,mut weather_bed,mut sinks,time,fleet,mut robots,released_forest,sky,players,seat_context,groups,continuity)=weather_context;
    let (snow,loading)=continuity;
    let (fleet_gate,decor,trees,collision,model_bank,models)=seat_context;
    let gain=master_volume(volume.as_deref());
    let managed=groups.is_some();
    let ambience=groups.as_deref().map_or(1.,|g|g.gain(AudioGroup::Ambience));
    let tools=groups.as_deref().map_or(1.,|g|g.gain(AudioGroup::Tools));
    let machines=groups.as_deref().map_or(1.,|g|g.gain(AudioGroup::Machines));
    // The historical comparison path keeps its original behavior. A real
    // Fieldbook gain/mute change must NOT reset its accepted action, object,
    // and receipt frontiers or rewind a still-running original loop.
    if !managed&&*last_gain!=Some(gain){audio.clear(&mut commands);}
    *last_gain=Some(gain);
    let mut read=clock.read.take();
    let common=play.as_deref().filter(|p|clock.active&&camera.is_active&&window.focused&&!p.shop
        &&fleet.as_ref().is_none_or(|f|!f.garage_open())
        &&book.as_ref().is_none_or(|s|s.is_hidden())&&map.as_ref().is_none_or(|m|!m.blocks_input())
        &&current_scene(p,&pilot,&stream,&view));
    let seated=fleet.as_ref().is_some_and(|f|f.seated());
    // Foot/action/robot/call channels still require the genuine foot observer.
    // The existing E264 owner already samples the actual rebased occupied
    // vehicle camera; its same current weather is not a walking sound. Do
    // not silence the entire weather bed just because a real seat is active.
    let current=common.filter(|_|!seated);
    let ambient_current=common.filter(|p|!seated||(
        fleet_gate.as_deref().zip(fleet.as_deref()).is_some_and(|(gate,f)|gate.is_active(p)&&gate.owns_seat(p,f))
        &&view.center==Some(pilot.dir)&&!p.bridge.station_solo_pending()
        &&normal_body_current(p,&pilot,&stream,decor.as_deref(),trees.as_deref(),collision.as_deref(),
            fleet_gate.as_deref(),fleet.as_deref(),model_bank.as_deref(),models.as_deref())));
    if let Some(r)=read.as_mut(){
        // Same actual post-object-scene presentation and local selected
        // body/tool/source/revision as the accepted object action. A newer
        // mark or pose/selection change never borrows a previous object's
        // sound. The dispatch read is taken once even when muted/hidden.
        if let Some(object)=r.local_confirmed_object{
            if !current.is_some_and(|p|object.matches_current(&p.bridge,p.controls.presentation_camera(&p.bridge),r.selected_index,&r.tool_id)){
                r.local_confirmed_object=None;
            }
        }
        if let Some(equipment)=r.guest_equipment_v9{
            // Revalidate the actual current original selected mount. No V8
            // fallback, no old equipment voice on a new equip generation.
            let matching=current.is_some_and(|p|p.bridge.guest_equipment_pending().is_none()
                &&p.controls.guest_equipped_tool(&p.bridge).is_some_and(|(current,_,_)|current==equipment));
            if !matching{r.controls_enabled=false;r.held=false;}
            r.guest_confirmed_action=current.and_then(|p|visuals.as_deref().and_then(|v|v.guest_equipment_audio(p,&pilot,&stream,&view)))
                .filter(|(eq,_,_)|matching&&*eq==equipment).map(|(_,serial,changed)|(serial,changed));
        }else if r.guest_action_v8{
            r.guest_confirmed_action=current.and_then(|p|visuals.as_deref().and_then(|v|v.guest_action_audio(p,&pilot,&stream,&view)));
        }
    }
    let valid_master=gain.is_finite()&&if managed{(0. ..=1.).contains(&gain)}else{gain>0.};
    // Observe the actual accepted read while muted so its receipt/Guest
    // serial is consumed silently, not replayed on audible gain restoration.
    let accepted_read=read.as_ref().filter(|r|r.generation==clock.generation&&valid_master);
    let read=accepted_read.filter(|_|current.is_some());
    // Never accumulate hidden/muted/disconnected movement for later replay.
    if read.is_none(){clock.guest_foot=None;}
    let weather=ambient_current.and_then(|p|p.bridge.confirmed_world_time()).and_then(|stamp|
        visuals.as_deref().and_then(|v|v.current_weather(stamp.phase_tick)))
        .filter(|_|weather_bank.is_some());
    let forest=current.and_then(|p|{
        let weather=weather?;
        let read=released_forest.as_deref()?;
        let marks=p.bridge.confirmed_object_read()?.presentation_stamp()?;
        let pose=p.controls.hud(&p.bridge).ok()?.confirmed_local_pose?;
        let observer=DVec3::from_array(pose.camera_origin);
        // Current source, not a phase-cached visual from a previous eye,
        // frame, guest object generation or covered/unknown room. Lost
        // release fades through the same planner, never adds a second voice.
        (weather.hud.confirmed_cover==Some(0.)
            &&read.seed==p.bridge.profile().identity().seed
            &&read.marks==marks&&read.frame==pilot.frame&&read.observer==observer
            &&read.visual_time_s.to_bits()==weather.visual_time_s.to_bits()
            &&read.sampled_at_s.to_bits()==time.elapsed_secs_f64().to_bits()
            &&read.anchor.is_finite()&&read.distance_m.is_finite()&&(0. ..38.).contains(&read.distance_m)
            &&read.release.is_finite()&&read.release>0.&&read.release<=1.
        ).then_some(read)
    });
    let mut cfg=GlobalAudioConfig::default();
    if managed{
        let audible=valid_master&&gain>0.;
        cfg.native_mix=Some(global_preview_audio::NativeWorldGains{tools:if audible{tools}else{0.},ambience:if audible{ambience}else{0.}});
    }
    // Do not layer the existing generic wind plus the weather mix.
    if weather.is_some() {cfg.wind_gain=0.;}
    // A successful normal read keeps ownership of the one existing loop.
    // A real local pending presentation interval can keep that sink (same
    // phase/take) but cannot start another cue, tick ToolUse or infer a hiss.
    let pending_source=play.as_deref().and_then(|p|{
        if read.is_some_and(|r|r.controls_enabled&&r.held&&r.supported)
            || !(p.audio_pending_interval||!p.snow_ready)||!p.audio_pending_held
            ||!clock.active||!camera.is_active||!window.focused||!pilot.captured||p.shop||seated
            ||fleet.as_ref().is_none_or(|f|f.garage_open())
            ||book.as_ref().is_none_or(|b|!b.is_hidden())||map.as_ref().is_none_or(|m|m.blocks_input())
            ||loading.as_ref().is_none_or(|l|l.blocks_input()||l.pending())
            ||p.bridge.runtime().movement().swimming()||!valid_master||gain<=0.
            ||current_local_snow_motion_prior(p,&pilot,snow.as_deref()).is_none(){return None;}
        let source=local_station_source(p)?;
        if !continuous_source_is_current(clock.local_source,source){return None;}
        let economy=p.bridge.economy()?;
        let tool=economy.selected();
        if !tool.supported||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Direct){return None;}
        let cue=cues.as_deref()?.tool(&tool.id)?;
        if clips.get(cue).is_none(){return None;}
        let entity=audio.pending_local_loop_entity(clock.generation,economy.selected_index(),&tool.id,cfg)?;
        // If the actual entity disappeared, never claim continuity or respawn
        // it from this missing read. Only normal fresh presentation may start.
        players.get(entity).ok()?;
        Some(source)
    });
    if let Some(source)=pending_source.filter(|_|audio.retain_pending_local_loop(time.delta_secs(),accepted_read)){
        clock.local_source=Some(source);
    }else{
        audio.present(&mut commands,&clips,cues.as_deref(),current.and_then(|p|p.bridge.surface()),read,cfg);
        clock.local_source=read.and_then(|_|current).and_then(local_station_source);
    }
    if managed&&valid_master{
        for (entity,local) in audio.live_targets(cfg).into_iter().flatten(){
            // New sinks receive local group gain at spawn and Bevy applies
            // GlobalVolume once. Only existing owned sinks need the live
            // absolute product below; never multiply their previous volume.
            if let Ok(mut sink)=sinks.get_mut(entity){let absolute=local*gain;
                if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}}
        }
    }
    let daylight=sky.as_ref().is_some_and(|s|s.enabled&&s.input.sun_elevation_deg.is_finite()&&s.input.sun_elevation_deg>=10.);
    // The existing confirmed local audio frame supplies actual grounded feet
    // (Guest receives them from the authenticated pose); no predicted path.
    let call_allowed=daylight&&read.is_some_and(|r|r.grounded);
    let biome=ambient_current.and_then(|p|{
        weather.filter(|w|w.hud.confirmed_cover==Some(0.))?;
        selected_biome_ambience(p,&view,&pilot,seated)
    });
    weather_bed.present(&mut commands,&mut sinks,weather_bank.as_deref(),weather,forest,biome,call_allowed,&players,
        clock.generation,time.delta_secs(),gain,ambience);
    robots.present(&mut commands,&mut sinks,current,read,clock.generation,gain,machines);
}

/// Only actually installed native gain owners can expose the optional paper
/// mixer. Never report a fabricated unity value for a missing master/group.
pub(super) fn book_settings(world:&World)->Option<cozy_menu::ForestBookAudio>{
    let groups=*world.get_resource::<NativeAudioGroups>()?;
    let master=world.get_resource::<GlobalVolume>()?.volume.to_linear();
    if !master.is_finite()||!(0. ..=1.).contains(&master){return None;}
    let read=cozy_menu::ForestBookAudio{master_volume_percent:(master*100.).round() as u8,
        group_percent:[AudioGroup::Ui,AudioGroup::World,AudioGroup::Tools,AudioGroup::Machines,AudioGroup::Ambience].map(|g|groups.percent(g))};
    read.valid().then_some(read)
}
pub(super) fn sync_book_settings(world:&mut World){
    match book_settings(world){
        Some(read)=>if let Some(mut old)=world.get_resource_mut::<cozy_menu::ForestBookAudio>(){old.set_if_neq(read);}else{world.insert_resource(read);},
        None=>{world.remove_resource::<cozy_menu::ForestBookAudio>();},
    }
}
/// Typed menu action commits through the same actual private preference +
/// mixer owner, then verifies its actual local readback. True means changed.
pub(super) fn apply_book_master(world:&mut World,percent:u8)->Result<bool,String>{
    let before=book_settings(world).ok_or("actual audio mixer unavailable")?;
    apply_master(world,percent)?;
    let after=book_settings(world).ok_or("actual audio mixer readback unavailable")?;
    if after.master_volume_percent!=percent||after.group_percent!=before.group_percent{return Err("master audio readback mismatch".into());}
    Ok(after!=before)
}
pub(super) fn apply_book_group(world:&mut World,group:cozy_menu::ForestAudioGroup,percent:u8)->Result<bool,String>{
    use cozy_menu::ForestAudioGroup as G;
    let before=book_settings(world).ok_or("actual audio mixer unavailable")?;
    let actual=match group{G::Ui=>AudioGroup::Ui,G::World=>AudioGroup::World,G::Tools=>AudioGroup::Tools,
        G::Machines=>AudioGroup::Machines,G::Ambience=>AudioGroup::Ambience};
    apply_group(world,actual,percent)?;
    let after=book_settings(world).ok_or("actual audio mixer readback unavailable")?;
    if after.master_volume_percent!=before.master_volume_percent||after.percent(group)!=percent
        ||G::ALL.into_iter().any(|g|g!=group&&after.percent(g)!=before.percent(g)){
        return Err("audio group readback mismatch".into());
    }
    Ok(after!=before)
}
pub(super) fn menu_cue(world:&mut World,cue:MenuCue) {
    if let Some(mut queue)=world.get_resource_mut::<MenuQueue>() {queue.offer(cue);}
}
fn navigation_action(
    ev:On<Activate>,btn:Query<&cozy_menu::Action,Without<InteractionDisabled>>,
    state:Res<cozy_menu::FieldState>,access:Res<cozy_menu::ForestBookAccess>,
    data:Res<cozy_menu::BookData>,audio:Option<Res<cozy_menu::ForestBookAudio>>,mut queue:ResMut<MenuQueue>,
) {
    // Actual enabled navigation buttons only. Typed command results (start,
    // resume, save, join, purchase) have their sound at the real owner instead.
    if state.is_hidden()||access.busy {return;}
    let Ok(action)=btn.get(ev.entity) else{return;};
    use cozy_menu::Action::*;
    match *action {
        Back|Radio=>queue.offer(MenuCue::Back),
        Host|Invite|Settings|Shelf|Notes=>queue.offer(MenuCue::Activate),
        Audio if audio.as_ref().is_some_and(|read|read.valid())=>queue.offer(MenuCue::Activate),
        Browse if !data.catalog.is_empty()=>queue.offer(MenuCue::Activate),
        _=>{},
    }
}
type MenuFocusKey=(cozy_menu::Page,cozy_menu::Action);
fn update_menu_focus(prior:&mut Option<MenuFocusKey>,current:Option<MenuFocusKey>)->bool {
    let changed=*prior!=current&&current.is_some();
    *prior=current;
    changed
}
fn focus_cue(
    focus:Res<InputFocus>,state:Res<cozy_menu::FieldState>,access:Res<cozy_menu::ForestBookAccess>,
    buttons:Query<&cozy_menu::Action,Without<InteractionDisabled>>,
    mut prior:Local<Option<MenuFocusKey>>,mut queue:ResMut<MenuQueue>,window:Single<&Window,With<PrimaryWindow>>,
) {
    // Fieldbook rebuilds replace entities and restore the same Action when
    // language, display settings or access readback changes. A fresh Entity
    // generation is not a new logical selection. Include Page so a genuinely
    // different screen's Back (etc.) still has its normal focus feedback.
    let current=if state.is_hidden()||access.busy||!window.focused {None}else{
        focus.get().and_then(|e|buttons.get(e).ok()).map(|action|(state.page,*action))
    };
    if update_menu_focus(&mut prior,current){queue.offer(MenuCue::Focus);}
}
fn present_menu_audio(
    mut commands:Commands,cues:Option<Res<SessionMenuCues>>,mut queue:ResMut<MenuQueue>,
    mut audio:Local<SessionMenuAudio>,time:Res<Time>,window:Single<&Window,With<PrimaryWindow>>,
    volume:Option<Res<GlobalVolume>>,mut last_gain:Local<Option<(f32,f32)>>,
    groups:Option<Res<NativeAudioGroups>>,
) {
    let gain=master_volume(volume.as_deref());
    let ui_gain=groups.as_deref().map_or(1.,|g|g.gain(AudioGroup::Ui));
    let signature=(gain,ui_gain);
    if *last_gain!=Some(signature) {audio.stop(&mut commands);*last_gain=Some(signature);}
    let observed=std::mem::take(&mut queue.0);
    if !window.focused||!gain.is_finite()||gain<=0.||ui_gain<=0. {audio.stop(&mut commands);return;}
    if let Some(cues)=cues {audio.present(&mut commands,&cues,&observed,time.elapsed_secs_f64(),ui_gain);}
    else{audio.stop(&mut commands);}
    // FieldState.quiet is explicitly reduced motion, not an audio-mute alias.
    // Existing GlobalVolume is the sole master; only this actual UI voice
    // receives the independently selected UI-group gain. World never gates UI.
}

#[cfg(test)]
mod menu_focus_tests {
    use super::*;
    use cozy_menu::{Action,Page};
    #[test]
    fn same_logical_action_after_entity_rebuild_has_no_extra_focus_cue(){
        let mut world=World::new();
        let mut prior=None;
        let first=world.spawn(Action::Settings).id();
        let key=(Page::Home,*world.get::<Action>(first).unwrap());
        assert!(update_menu_focus(&mut prior,Some(key)));
        assert!(world.despawn(first));
        let replaced=world.spawn(Action::Settings).id();
        assert_ne!(first,replaced);
        let key=(Page::Home,*world.get::<Action>(replaced).unwrap());
        assert!(!update_menu_focus(&mut prior,Some(key)));
        assert!(update_menu_focus(&mut prior,Some((Page::Home,Action::Back))));
        assert!(update_menu_focus(&mut prior,Some((Page::Settings,Action::Back))));
        assert!(!update_menu_focus(&mut prior,None)); // hidden, busy or unfocused
        assert!(update_menu_focus(&mut prior,Some((Page::Settings,Action::Back))));
    }
}

#[cfg(test)]
mod forest_call_clock_tests {
    use super::*;
    #[test]
    fn only_a_current_small_contiguous_crossing_admits_once(){
        let seed=42;
        let (event,index)=call_event(seed,4).unwrap();
        let mut clock=ForestCallClock::default();
        assert_eq!(clock.observe(seed,event-1,true),None);
        assert_eq!(clock.observe(seed,event,true),Some(index));
        assert_eq!(clock.observe(seed,event,true),None);
        assert_eq!(clock.observe(seed,event-1,true),None);
        assert_eq!(clock.observe(seed,event,true),None);
        let (next,_)=call_event(seed,5).unwrap();
        assert_eq!(clock.observe(seed,next,true),None);
        let (later,index)=call_event(seed,6).unwrap();
        assert_eq!(clock.observe(seed,later-1,true),None);
        assert_eq!(clock.observe(seed,later,true),Some(index));
    }
    #[test]
    fn no_replay_after_hidden_muted_or_new_crown_gap(){
        let seed=95;
        let (event,_)=call_event(seed,3).unwrap();
        let mut clock=ForestCallClock::default();
        assert_eq!(clock.observe(seed,event-1,true),None);
        assert_eq!(clock.observe(seed,event,false),None);
        assert_eq!(clock.observe(seed,event,true),None);
        let (later,_)=call_event(seed,4).unwrap();
        assert_eq!(clock.observe(seed,later-1,true),None);
        clock.gap();
        assert_eq!(clock.observe(seed,later,true),None);
    }
}

#[cfg(test)]
mod swim_audio_tests {
    use super::*;

    #[test]
    fn local_continuity_source_rejects_replaced_world_and_rollback(){
        let world=replica::WorldIdentity{epoch:3,profile:7};
        let changed=replica::WorldIdentity{epoch:4,profile:7};
        assert!(!continuous_source_is_current(None,(world,2)));
        assert!(continuous_source_is_current(Some((world,2)),(world,2)));
        assert!(continuous_source_is_current(Some((world,2)),(world,3)));
        assert!(!continuous_source_is_current(Some((world,2)),(world,1)));
        assert!(!continuous_source_is_current(Some((world,2)),(changed,3)));
    }

    #[test]
    fn occupied_hands_gate_preserves_native_audio_read_and_guest_frontiers() {
        let local=SessionAudioRead {
            generation:3,serial:24,dt_s:0.02,direction:DVec3::Y,
            grounded_distance_m:0.07,grounded:false,controls_enabled:true,held:true,
            selected_index:2,tool_id:"feuerzeug".into(),pulse_s:0.1,supported:true,
            local_confirmed_change:Some(19),local_confirmed_object:None,guest_action_v8:false,
            guest_equipment_v9:None,guest_confirmed_action:None,
        };
        let mut v8=local.clone();
        v8.guest_action_v8=true;
        v8.local_confirmed_change=None;
        v8.guest_confirmed_action=Some((21,true));
        v8.tool_id="atem".into();v8.selected_index=0;
        let mut v9=local.clone();
        v9.local_confirmed_change=None;
        v9.guest_confirmed_action=Some((22,true));
        v9.guest_equipment_v9=Some(transport::GuestEquipment{index:2,generation:7});
        for original in [local,v8,v9] {
            let mut r=original.clone();
            suppress_swimmer_tool_audio(&mut r,false);
            assert!(r.controls_enabled&&r.held);
            suppress_swimmer_tool_audio(&mut r,true);
            assert!(!r.controls_enabled&&!r.held);
            assert_eq!((r.generation,r.serial,r.dt_s,r.direction),
                (original.generation,original.serial,original.dt_s,original.direction));
            assert_eq!((r.grounded_distance_m,r.grounded),(original.grounded_distance_m,original.grounded));
            assert_eq!((r.selected_index,&r.tool_id,r.pulse_s,r.supported),
                (original.selected_index,&original.tool_id,original.pulse_s,original.supported));
            assert_eq!(r.local_confirmed_change,original.local_confirmed_change);
            assert_eq!(r.local_confirmed_object,original.local_confirmed_object);
            assert_eq!((r.guest_action_v8,r.guest_equipment_v9,r.guest_confirmed_action),
                (original.guest_action_v8,original.guest_equipment_v9,original.guest_confirmed_action));
            // Leaving the water cannot revive this already-disabled read; a
            // subsequent actual dispatch supplies its own fresh state.
            suppress_swimmer_tool_audio(&mut r,false);
            assert!(!r.controls_enabled&&!r.held);
        }
    }
}

#[cfg(test)]
mod e290_biome_ambience_tests{
    use super::*;
    use terrain::biome::Biome;
    fn palette(b:Biome)->[f64;7]{let mut w=[0.;7];w[b as usize]=1.;w}
    #[test]
    fn actual_revealed_region_only_tints_original_ambience(){
        let woods=BiomeAmbienceTone::from_weights(palette(Biome::MixedWood),1.).unwrap();
        let shore=BiomeAmbienceTone::from_weights(palette(Biome::Wetland),1.).unwrap();
        let desert=BiomeAmbienceTone::from_weights(palette(Biome::Desert),1.).unwrap();
        let tundra=BiomeAmbienceTone::from_weights(palette(Biome::Tundra),1.).unwrap();
        assert!(woods.forest>shore.forest&&shore.forest>desert.forest);
        assert!(shore.wind<woods.wind&&woods.wind<desert.wind&&desert.wind<tundra.wind);
        assert!(woods.call>shore.call&&shore.call>desert.call);
        let frozen=BiomeAmbienceTone::from_weights(palette(Biome::Desert),0.).unwrap();
        assert_eq!(frozen.wind,1.);
        let mut input=AmbienceInput{wind:0.5,released_forest:0.,storm:0.7,shelter:0.4,..default()};
        desert.apply(&mut input);
        assert_eq!(input.released_forest,0.); // no invented tree cue
        assert_eq!(desert.riparian,0.); // biome name alone cannot create a water cue
        assert_eq!((input.storm,input.shelter),(0.7,0.4));
        let mut middle=[0.;7];middle[Biome::Desert as usize]=0.5;middle[Biome::MixedWood as usize]=0.5;
        let transition=BiomeAmbienceTone::from_weights(middle,1.).unwrap();
        assert!(transition.wind>woods.wind&&transition.wind<desert.wind);
        let mut t=woods;t.approach(desert,1./60.);
        assert!(t.wind>woods.wind&&t.wind<transition.wind&&t.call<woods.call);
        assert!(BiomeAmbienceTone::from_weights([1.;7],1.).is_none());
    }
    #[test]
    fn only_actual_released_wet_terrain_is_audible(){
        use terrain::WaterKind;
        let q=DVec3::Y;
        let r=6250.;
        assert_eq!(released_riparian(q,r,|_|Some(0),|_|Some(WaterKind::Dry)),Some(0.));
        assert_eq!(released_riparian(q,r,|_|Some(255),|_|panic!("fully frozen samples need no water query")),Some(0.));
        assert_eq!(released_riparian(q,r,|_|Some(0),|_|Some(WaterKind::Lake)),Some(1.));
        let marsh=released_riparian(q,r,|_|Some(0),|_|Some(WaterKind::Wetland)).unwrap();
        assert!((0.64..0.66).contains(&marsh));
        assert!(released_riparian(q,r,|_|Some(0),|_|None).is_none());
    }
    #[test]
    fn actual_local_frost_sample_bounded_for_all_sizes_and_poles(){
        for radius in [1000.,2000.,6250.] {
            for q in [DVec3::Y,-DVec3::Y,DVec3::new(1.,0.5,1.).normalize()] {
                let mut samples=0;let release=listener_thaw(q,radius,|d|{
                    samples+=1;assert!((q.cross(d).length().atan2(q.dot(d))*radius)<=4.001);Some(255)
                });
                assert_eq!(samples,7);assert_eq!(release,Some(0.));
                assert_eq!(listener_thaw(q,radius,|_|Some(0)),Some(1.));
                assert!(listener_thaw(q,radius,|_|None).is_none());
            }
        }
    }
}
