//! E270: one actual native session sound owner; no legacy GlobePlay, invented
//! movement, new receipt authority, external audio or generated background music.
use super::*;
use bevy::{audio::GlobalVolume,input_focus::InputFocus,ui::InteractionDisabled,ui_widgets::Activate};
use global_session_audio::{MenuCue,SessionAudioBridge,SessionAudioRead,SessionMenuAudio,SessionMenuCues};

#[derive(Resource)]
struct AudioSourceRoot { root:PathBuf,fieldbook:bool }
#[derive(Resource,Default)]
struct NativeAudioClock {
    generation:u64,
    serial:u64,
    active:bool,
    guest_binding:Option<(Option<u64>,Option<u64>)>,
    read:Option<SessionAudioRead>,
}
impl NativeAudioClock {
    fn new_lifetime(&mut self)->bool {
        self.read=None;self.serial=0;self.guest_binding=None;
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
    let mut clock=NativeAudioClock::default();
    if app.world().contains_resource::<NativeSessionPlay>() {clock.new_lifetime();}
    app.insert_resource(clock).insert_resource(AudioSourceRoot {root,fieldbook})
        .add_systems(Startup,load_audio)
        // Always run, including no active owner. A removed world must not
        // leave its old wind/action/melt/foot entities in the actual game.
        .add_systems(PostUpdate,present_audio.after(native_object_scene));
    if fieldbook {
        app.init_resource::<MenuQueue>()
            .add_observer(navigation_action)
            .add_systems(PostUpdate,(focus_cue,present_menu_audio).chain().after(native_object_scene));
    }
}
fn load_audio(mut commands:Commands,root:Res<AudioSourceRoot>,mut clips:ResMut<Assets<pcm::PcmClip>>) {
    match GlobalAudioCues::load_originals(&root.root,&mut clips) {
        Ok(cues)=>{commands.insert_resource(cues);}
        Err(e)=>{eprintln!("E270_NATIVE_AUDIO original bank unavailable: {e}");}
    }
    if root.fieldbook {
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
        clock.read=None;clock.active=false;clock.serial=0;clock.guest_binding=None;
    }
}
pub(super) fn begin_frame(world:&mut World) {
    if let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() {clock.read=None;}
}
fn current_scene(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,view:&WorldView)->bool {
    let mark=play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp());
    mark.is_some() && mark==play.object_stamp && play.object_scene_frame==Some(pilot.frame)
        && play.bridge.guest_session()==play.object_guest_session && view.center.is_some()
        && stream.observers_ready() && play.snow_ready && play.history_ready && !play.fatal_visual
        && play.bridge.fault().is_none() && play.bridge.surface().is_some()
        && (play.bridge.role()!=SessionRole::Guest||play.guest_camera_frame==Some(pilot.frame))
}
pub(super) fn ready_before_dispatch(world:&mut World,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,input:ControlFrame)->bool {
    if !world.contains_resource::<NativeAudioClock>() || input.simulation_paused || input.local.shop_open
        || world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden())
        || world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        || !current_scene(play,pilot,stream,world.resource::<WorldView>()) {return false;}
    let mut window=world.query_filtered::<&Window,With<PrimaryWindow>>();
    window.single(world).ok().is_some_and(|w|w.focused)
}
pub(super) fn record(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,input:ControlFrame,ready:bool) {
    let Some(mut clock)=world.get_resource_mut::<NativeAudioClock>() else {return;};
    if !clock.active {return;}
    let binding=(play.bridge.role()==SessionRole::Guest).then(||(play.bridge.guest_session(),play.bridge.guest_object_generation()));
    if clock.guest_binding!=binding {
        if !clock.new_lifetime() {return;}
        clock.guest_binding=binding;
    }
    let Some(serial)=clock.serial.checked_add(1) else {clock.read=None;clock.active=false;return;};
    clock.serial=serial;
    clock.read=SessionAudioRead::from_confirmed(clock.generation,serial,
        ready&&play.history_ready&&play.snow_ready&&!play.fatal_visual,&play.bridge,tick,input);
}
fn master_volume(volume:Option<&GlobalVolume>)->f32 {volume.map_or(1.,|v|v.volume.to_linear())}
fn present_audio(
    mut commands:Commands, clips:Res<Assets<pcm::PcmClip>>,cues:Option<Res<GlobalAudioCues>>,
    play:Option<Res<NativeSessionPlay>>,mut clock:ResMut<NativeAudioClock>,
    pilot:Res<Pilot>,view:Res<WorldView>,stream:Res<GlobalStreamRender>,
    camera:Single<&Camera,With<GlobalCamera>>,window:Single<&Window,With<PrimaryWindow>>,
    book:Option<Res<cozy_menu::FieldState>>,map:Option<Res<native_interface::NativeMapFrame>>,
    volume:Option<Res<GlobalVolume>>,mut last_gain:Local<Option<f32>>,mut audio:Local<SessionAudioBridge>,
) {
    let gain=master_volume(volume.as_deref());
    // Bevy applies GlobalVolume to new sources itself, not existing sinks.
    // Stop owned voices on actual level change/mute, never double-multiply.
    if *last_gain!=Some(gain) {audio.clear(&mut commands);*last_gain=Some(gain);}
    let read=clock.read.take();
    let current=play.as_deref().filter(|p|clock.active&&camera.is_active&&window.focused&&!p.shop
        && book.as_ref().is_none_or(|s|s.is_hidden()) && map.as_ref().is_none_or(|m|!m.blocks_input())
        && current_scene(p,&pilot,&stream,&view));
    let read=read.as_ref().filter(|r|r.generation==clock.generation&&gain.is_finite()&&gain>0.&&current.is_some());
    audio.present(&mut commands,&clips,cues.as_deref(),current.and_then(|p|p.bridge.surface()),read,GlobalAudioConfig::default());
}

pub(super) fn menu_cue(world:&mut World,cue:MenuCue) {
    if let Some(mut queue)=world.get_resource_mut::<MenuQueue>() {queue.offer(cue);}
}
fn navigation_action(
    ev:On<Activate>,btn:Query<&cozy_menu::Action,Without<InteractionDisabled>>,
    state:Res<cozy_menu::FieldState>,access:Res<cozy_menu::ForestBookAccess>,
    data:Res<cozy_menu::BookData>,mut queue:ResMut<MenuQueue>,
) {
    // Actual enabled navigation buttons only. Typed command results (start,
    // resume, save, join, purchase) have their sound at the real owner instead.
    if state.is_hidden()||access.busy {return;}
    let Ok(action)=btn.get(ev.entity) else{return;};
    use cozy_menu::Action::*;
    match *action {
        Back|Radio=>queue.offer(MenuCue::Back),
        Host|Invite|Settings|Shelf|Notes=>queue.offer(MenuCue::Activate),
        Browse if !data.catalog.is_empty()=>queue.offer(MenuCue::Activate),
        _=>{},
    }
}
fn focus_cue(
    focus:Res<InputFocus>,state:Res<cozy_menu::FieldState>,access:Res<cozy_menu::ForestBookAccess>,
    buttons:Query<(),(With<cozy_menu::Action>,Without<InteractionDisabled>)>,
    mut prior:Local<Option<Entity>>,mut queue:ResMut<MenuQueue>,window:Single<&Window,With<PrimaryWindow>>,
) {
    let current=if state.is_hidden()||access.busy||!window.focused {None}else{focus.get().filter(|e|buttons.contains(*e))};
    if *prior!=current&&current.is_some() {queue.offer(MenuCue::Focus);}
    *prior=current;
}
fn present_menu_audio(
    mut commands:Commands,cues:Option<Res<SessionMenuCues>>,mut queue:ResMut<MenuQueue>,
    mut audio:Local<SessionMenuAudio>,time:Res<Time>,window:Single<&Window,With<PrimaryWindow>>,
    volume:Option<Res<GlobalVolume>>,mut last_gain:Local<Option<f32>>,
) {
    let gain=master_volume(volume.as_deref());
    if *last_gain!=Some(gain) {audio.stop(&mut commands);*last_gain=Some(gain);}
    let observed=std::mem::take(&mut queue.0);
    if !window.focused||!gain.is_finite()||gain<=0. {audio.stop(&mut commands);return;}
    if let Some(cues)=cues {audio.present(&mut commands,&cues,&observed,time.elapsed_secs_f64(),1.);}
    else{audio.stop(&mut commands);}
    // FieldState.quiet is explicitly reduced motion, not an audio-mute alias.
    // Existing GlobalVolume owns real global mute/mix; no fake menu preference.
}
