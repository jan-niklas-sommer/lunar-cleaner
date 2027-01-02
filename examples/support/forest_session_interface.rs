//! E265 native approved HUD and map input adapter. Presentation only: one
//! fieldbook, one camera, one session authority, one existing map controller.
use super::*;
use cozy_hud::{FieldHudContentSet, FieldHudPlugin, HudArt, HudSnapshot, HudViewport, NoticeView};
use global_map_adapter::MapPlayerPose;
use global_map_controller::{GlobalMapController, MapCaptureAction, MapConfirmedRead, MapControlDecision, MapInputFrame};
use global_map_ui::{GlobalMapUi,MapUiLanguage};
use crate::locale::Language;
use bevy::input::gamepad::GamepadButton;
use global_pad_input::{NativePadFrame,NativePadInput};
use control_settings::{ControlSettings,ControlAction as A,BindingDevice,KeyboardBinding};
use native_split_input::NativeSplitInput;
use std::{hash::{Hash,Hasher},time::{Duration,Instant}};
#[path="forest_session_cursor.rs"] mod flame_cursor;

// Native map intent, NOT open UI state or a second map owner. Real controller
// opens only after actual GuestStoryView/BodyPose and canonical frost exist.
const GUEST_MAP_WAIT:Duration=Duration::from_secs(8);
#[derive(Clone,Copy)]
struct GuestMapPending{world:replica::WorldIdentity,session:u64,expires:Instant}
impl GuestMapPending{fn matches(self,key:Option<(replica::WorldIdentity,u64)>)->bool{key==Some((self.world,self.session))}}

/// Presentation-only handover from a genuinely admitted local HD Solo
/// scene. The map/action read stays strict and does not consume this stamp.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct HudReadStamp{world:replica::WorldIdentity,epoch:u64,source:u64,pending:bool}
impl HudReadStamp{
    fn can_follow(self,now:Self)->bool{self.world==now.world&&self.epoch==now.epoch&&now.source>=self.source}
    fn accepts_admission(before:Option<Self>,now:Self,actual_pending_tick:bool)->bool{
        before.map_or(actual_pending_tick,|b|b.can_follow(now))
    }
}
#[derive(Clone,Copy,Default)]
struct HudCarryGate{local_lease:bool,modal_clear:bool,actual_row:bool,confirmed:bool}
impl HudCarryGate{
    fn admits(self)->bool{self.local_lease&&self.modal_clear&&self.actual_row&&self.confirmed}
}
/// Camera activity/layers observed during Update are intermediate state: the
/// final native PostUpdate book visibility owner may renew the same current
/// optical scene in this exact frame. The HUD adapter must never activate the
/// camera itself, nor demand its future activity bit before content Update.
#[derive(Clone,Copy,Debug,Default)]
struct HudCameraWitness{exists:bool,fieldbook:bool,target:bool,pose:bool,pre_active:bool,pre_world_layer:bool}
impl HudCameraWitness{
    fn presentation_target_current(self)->bool{self.exists&&self.fieldbook&&self.target&&self.pose}
}
#[derive(Resource,Default)]
pub(super) struct NativeMapFrame {
    decision:MapControlDecision,
    // The complete previous propagated scene, before the sole movement tick.
    // HUD then reads the actual new receipt/pose, not a second local prediction.
    coherent_before_tick:bool,
    // Only the HUD retains an admitted scene across a snow mesh rebuild.
    hud_carry_before:Option<HudReadStamp>,
    hud_carry_current:bool,
    accepted_pad:Option<Entity>,
    pad:Option<NativePadFrame>,
    fleet_context:bool,
    fleet_garage:bool,
    menu_context:bool,
    guest_pending:Option<GuestMapPending>,
    displayed_guest_frontier:Option<(replica::WorldIdentity,u64,u64)>,
    // Exact text this adapter itself last published. It may clear only its
    // own obsolete notice, even after language change; no raw-text guessing.
    owned_notice:Option<String>,
    applied_map_hint:Option<(Entity,MapHintKey)>, // presentation cache, including UI lifetime
}
impl NativeMapFrame {
    pub(super) fn blocks_input(&self)->bool {self.decision.block_local_input}
    pub(super) fn filter(&self,input:RuntimeInput)->RuntimeInput {self.decision.filter_runtime_input(input)}
    pub(super) fn gameplay_pad(&self)->Option<NativePadFrame>{self.pad}
    pub(super) fn accepted_pad(&self)->Option<Entity>{self.accepted_pad}
    pub(super) fn guest_story_demand(&self)->bool{self.guest_pending.is_some()||self.decision.open}
}
#[derive(Resource)]
struct MapSetupFailure(String);

pub(super) fn install(app:&mut App) {
    flame_cursor::install(app);
    app.add_plugins(FieldHudPlugin)
        .init_resource::<GlobalMapController>()
        .init_resource::<NativeMapFrame>()
        .init_resource::<NativePadInput>()
        .init_resource::<native_split_input::NativeSplitInput>()
        .init_resource::<cozy_menu::ForestMenuPadRead>()
        .add_systems(PostStartup,setup_map)
        // Central consumed native key edges are cleared after actual input
        // collection and before the existing fieldbook's Escape/Update pass.
        .add_systems(PreUpdate,(map_tick,native_split_input::sample).chain().after(bevy::input::InputSystems).after(native_book::book_intents).after(native_control_capture))
        .add_systems(Update,(hud_carry_read,hud_snapshot).chain().after(native_book::book_sync).after(sync_snow)
            .after(native_visuals::NativeWeatherReady).before(FieldHudContentSet));
}
/// Show exactly the actions available to the actual selected input method.
/// Auto lists both mapped routes rather than falsely guessing the last device.
fn hint_devices(settings:&ControlSettings,split:Option<&NativeSplitInput>)->(bool,bool){
    if let Some(s)=split.filter(|s|s.assigned()){
        (s.primary_keyboard_mouse_enabled(),!s.primary_keyboard_mouse_enabled())
    }else{(settings.allows_keyboard(),settings.allows_pad())}
}
/// Exact inputs of the map-close hint, not a revision number that can be
/// reused when a settings resource is loaded or replaced. Validated bindings
/// hold at most two keyboard/mouse keys per action (and one pad button).
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct MapHintKey{
    lang:Language,devices:(bool,bool),
    open_keys:[Option<KeyboardBinding>;2],menu_back_keys:[Option<KeyboardBinding>;2],
    open_pad:Option<GamepadButton>,menu_back_pad:Option<GamepadButton>,foot_back_pad:Option<GamepadButton>,
}
impl MapHintKey{
    fn current(lang:Language,settings:&ControlSettings,split:Option<&NativeSplitInput>)->Self{
        let keys=|a|{let row=settings.keys(a);[row.first().copied(),row.get(1).copied()]};
        Self{lang,devices:hint_devices(settings,split),open_keys:keys(A::OpenMap),menu_back_keys:keys(A::MenuBack),
            open_pad:settings.pad_button(A::OpenMap),menu_back_pad:settings.pad_button(A::MenuBack),foot_back_pad:settings.pad_button(A::Back)}
    }
}
fn action_hint(lang:Language,settings:&ControlSettings,split:Option<&NativeSplitInput>,a:A)->String{
    let (keys,pad)=hint_devices(settings,split);
    let mut labels=Vec::new();
    let label=|device|if lang==Language::En{settings.label_en(a,device)}else{settings.label(a,device)};
    if keys{labels.push(label(BindingDevice::KeyboardMouse));}
    if pad{labels.push(label(BindingDevice::Gamepad));}
    labels.join(" / ")
}
fn map_close_hint(lang:Language,settings:&ControlSettings,split:Option<&NativeSplitInput>)->String{
    let mut back=action_hint(lang,settings,split,A::MenuBack);
    // Foot Back is a real alternative physical controller close; show it
    // only if distinct, and only for the eligible actual pad method.
    let pad=split.filter(|s|s.assigned()).map_or_else(||settings.allows_pad(),|s|!s.primary_keyboard_mouse_enabled());
    if pad&&settings.pad_button(A::Back).is_some()&&settings.pad_button(A::Back)!=settings.pad_button(A::MenuBack){
        let alternative=if lang==Language::En{settings.label_en(A::Back,BindingDevice::Gamepad)}else{settings.label(A::Back,BindingDevice::Gamepad)};
        back.push_str(" / ");back.push_str(&alternative);
    }
    format!("{} | {} | {}",action_hint(lang,settings,split,A::OpenMap),back,
        lang.text("LMT/RMT: Marker/weg","LMB/RMB: Pin/Clear"))
}
fn configure_map_language(ui:&mut GlobalMapUi,lang:Language,hint:&str){
    ui.set_language(match lang{Language::De=>MapUiLanguage::German,Language::En=>MapUiLanguage::English});
    ui.set_close_hint(Some(hint.into()));
}
/// Capture may bind only the actually selected eligible physical primary
/// device. A menu-hidden sampling gate never makes another actor eligible.
pub(super) fn control_capture_pad(world:&mut World)->Option<Entity>{
    let selected=world.get_resource::<NativePadInput>().and_then(NativePadInput::accepted_entity);
    let mut query=world.query_filtered::<Entity,With<Gamepad>>();
    let split=world.get_resource::<NativeSplitInput>();
    let eligible=|e:Entity|split.is_none_or(|s|s.primary_accepts_pad(e));
    if let Some(e)=selected.filter(|e|eligible(*e)&&world.get::<Gamepad>(*e).is_some()){return Some(e);}
    let mut actual=query.iter(world).filter(|e|eligible(*e));
    let only=actual.next()?;actual.next().is_none().then_some(only)
}
/// Only an actual eligible gameplay pad participates in the generic
/// neutral gate. Explicit gamepad rebinding still uses control_capture_pad,
/// independent of the current gameplay method. An idle connected controller
/// must not lock keyboard-only play. Auto has its independent pad arming gate.
pub(super) fn neutral_gate_pad(world:&mut World)->Option<Entity>{
    let method=world.get_resource::<ControlSettings>()?.input_method();
    if let Some(split)=world.get_resource::<NativeSplitInput>().filter(|s|s.assigned()){
        if split.primary_keyboard_mouse_enabled(){return None;}
        return control_capture_pad(world);
    }
    match method{
        control_settings::InputMethod::KeyboardMouse=>None,
        control_settings::InputMethod::Gamepad=>control_capture_pad(world),
        // Auto cannot let a pad's drift prevent a keyboard recovery. The
        // actual NativePadInput owner still disarms on this generic gate and
        // independently requires neutral pad state before gameplay.
        control_settings::InputMethod::Auto=>None,
    }
}
fn clear_control_edge(world:&mut World,settings:&ControlSettings,action:A){
    world.resource_scope(|world,mut keys:Mut<ButtonInput<KeyCode>>|{
        let mut mouse=world.resource_mut::<ButtonInput<MouseButton>>();
        settings.clear_just_pressed(action,&mut keys,&mut mouse);
    });
}
fn setup_map(world:&mut World) {
    let lang=native_language::selected(world);
    match GlobalMapUi::spawn(world) {
        Ok(mut ui)=>{let settings=world.get_resource::<ControlSettings>().cloned().unwrap_or_default();
            let hint=map_close_hint(lang,&settings,world.get_resource::<NativeSplitInput>());
            configure_map_language(&mut ui,lang,&hint);world.insert_resource(ui);}
        Err(e)=>world.insert_resource(MapSetupFailure(e)),
    }
}
fn release_or_restore(world:&mut World,action:MapCaptureAction,focused:bool) {
    if action==MapCaptureAction::Leave {return;}
    let captured=action==MapCaptureAction::Restore&&focused;
    if let Some(mut pilot)=world.get_resource_mut::<Pilot>() {pilot.captured=captured;}
    let mut query=world.query_filtered::<&mut CursorOptions,With<PrimaryWindow>>();
    if let Ok(mut cursor)=query.single_mut(world) {
        cursor.visible=!captured;
        cursor.grab_mode=if captured {CursorGrabMode::Locked}else{CursorGrabMode::None};
    }
}
fn force_close(world:&mut World)->MapCaptureAction {
    if !world.contains_resource::<GlobalMapUi>()||!world.contains_resource::<GlobalMapController>() {return MapCaptureAction::Leave;}
    world.resource_scope(|world,mut controller:Mut<GlobalMapController>| {
        world.resource_scope(|world,mut ui:Mut<GlobalMapUi>|controller.force_close(world,&mut ui))
    })
}
pub(super) fn clear(world:&mut World) {
    let action=force_close(world);
    release_or_restore(world,action,false);
    if world.contains_resource::<NativeMapFrame>() {world.insert_resource(NativeMapFrame::default());}
    if world.contains_resource::<GlobalMapController>() {world.insert_resource(GlobalMapController::default());}
    native_split_input::clear(world);
    if let Some(mut pad)=world.get_resource_mut::<NativePadInput>() {pad.reset();}
    if let Some(mut read)=world.get_resource_mut::<cozy_menu::ForestMenuPadRead>(){*read=default();}
    if let Some(mut hud)=world.get_resource_mut::<HudSnapshot>() {*hud=HudSnapshot::default();}
}
fn coherent(world:&World,play:&NativeSessionPlay)->bool {
    let (Some(pilot),Some(view),Some(stream))=(world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalStreamRender>()) else{return false};
    let stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    stamp.is_some() && stamp==play.object_stamp && play.bridge.guest_session()==play.object_guest_session
        && play.object_scene_frame==Some(pilot.frame) && view.center.is_some()
        &&(if play.bridge.local_split_selected(){stream.primary_observer_ready()}else{stream.observers_ready()})
        && play.history_ready && play.snow_ready && !play.fatal_visual && play.bridge.fault().is_none()
        && play.bridge.surface().is_some()&&!play.bridge.station_solo_pending()
        && normal_body_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),
            world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
            world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>())
        && (world.get_resource::<native_fleet::NativeFleetFrame>().zip(world.get_resource::<fleet::Fleet>())
            .is_some_and(|(gate,f)|gate.is_active(play)&&gate.owns_seat(play,f))
            ||play.controls.hud(&play.bridge).ok().is_some_and(|h|h.confirmed_local_pose.is_some()))
}
// Exact same owner/epoch and actual committed pose as the existing optical
// and physical pendency lease. This only describes presentation coherence.
fn hud_read_stamp(world:&World,play:&NativeSessionPlay,pilot:&Pilot)->Option<HudReadStamp>{
    let snow=world.get_resource::<GlobeSnow>()?;
    current_local_snow_motion_prior(play,pilot,Some(snow))?;
    Some(HudReadStamp{world:play.bridge.station_solo_world()?,epoch:snow.async_snow.epoch(),source:play.bridge.source_sequence()?,pending:!play.snow_ready})
}
/// The accepted optical witness deliberately permits newer canonical frost
/// than the old displayed row while its exact replacement is pending. Do not
/// compare the older snapshot back against the live canonical source: that
/// would revoke a presentation on the very next genuine admitted receipt.
fn hud_live_stamp(world:&World,play:&NativeSessionPlay,pilot:&Pilot)->Option<HudReadStamp>{
    let snow=world.get_resource::<GlobeSnow>()?;
    let owner=selected_local_snow_motion_owner(play)?;
    let old=snow.frost_owner?;
    let prior=play.snow_motion_prior?;
    let foot=play.bridge.runtime().movement().foot_body();
    if owner.replaces(old)||!prior.matches(owner,snow.async_snow.epoch(),pilot.frame,foot){return None;}
    Some(HudReadStamp{world:play.bridge.station_solo_world()?,epoch:snow.async_snow.epoch(),source:play.bridge.source_sequence()?,pending:!play.snow_ready})
}
fn hud_before_tick(world:&World,ready:bool)->Option<HudReadStamp>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    if !ready&&(!native_loading::pending_snow_motion_pair(world,play,pilot,stream)
        ||!pending_snow_motion_stamp_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<fleet::Fleet>())){return None;}
    hud_read_stamp(world,play,pilot)
}
/// Post-dispatch read for the current HUD only. At this Update point the
/// object scene's propagated frame may still be the prior frame by design;
/// the prior physical/scene lease above checked it before dispatch. Current
/// accepted movement advances the real SnowMotionPrior; we revalidate it and
/// the drawn Earth/old-or-replaced shell without asserting exact new snow.
/// No cached financial/progress or pose value is ever used for UI content.
fn hud_carry_read(world:&mut World){
    let before=world.resource::<NativeMapFrame>().hud_carry_before;
    // This existing bit is set only by the central dispatcher after it
    // rechecks the exact typed pending-world/foot/parked/scene witness, and
    // cleared on rejected dispatch. It is not a request, a HUD history, or a
    // replacement permit for map/shop/action reads. A current admitted tick
    // may advance canonical frost again while the old mesh is still present.
    let actual_pending_tick=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.audio_pending_interval);
    let snow_pending=world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.snow_ready);
    // Ordinary exact-ready frames still use the original strict map gate.
    if !actual_pending_tick&&before.is_none_or(|b|!b.pending&&!snow_pending){
        world.resource_mut::<NativeMapFrame>().hud_carry_current=false;
        if snow_pending{hud_carry_rejection(world,"no_pre_or_admitted_pending_tick",before,actual_pending_tick);}
        return;
    }
    let mut rejection="missing_live_resources";
    let admitted=(||{
        let play=world.get_resource::<NativeSessionPlay>()?;
        let pilot=world.get_resource::<Pilot>()?;
        let snow=world.get_resource::<GlobeSnow>()?;
        let view=world.get_resource::<WorldView>()?;
        let stream=world.get_resource::<GlobalStreamRender>()?;
        let fleet=world.get_resource::<fleet::Fleet>()?;
        let map=world.resource::<NativeMapFrame>();
        rejection="missing_current_optical_pose";
        let now=hud_live_stamp(world,play,pilot)?;
        // If a valid before witness exists, require it to match as well. If
        // only the central typed pending dispatch is available, the current
        // same-owner/epoch/published-row witness above remains mandatory.
        let admission=HudReadStamp::accepts_admission(before,now,actual_pending_tick);
        let local_lease=admission&&play.bridge.role()==SessionRole::Solo&&!play.bridge.local_split_selected()
            &&!play.bridge.station_solo_pending()&&!play.bridge.station_solo_seated()&&play.normal_tree_tag.is_some()
            &&play.history_ready&&!play.fatal_visual&&play.bridge.fault().is_none()&&!play.bridge.hd_network_quarantined()
            &&play.bridge.surface().is_some_and(|s|s.is_compact()&&play.bridge.profile().matches_frost_geometry(s));
        let modal_clear=world.get_resource::<cozy_menu::FieldState>()?.is_hidden()&&!native_loading::input_blocked(world)
            &&!world.get_resource::<cozy_menu::loading::LoadingScreen>()?.pending()&&!map.decision.open&&!map.decision.block_local_input
            &&map.guest_pending.is_none()&&!play.shop&&!fleet.seated()&&!fleet.garage_open()&&pilot.captured
            &&!world.get_resource::<ControlSettings>().is_some_and(ControlSettings::blocked)
            &&!world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked)
            &&!world.get_resource::<NativeSplitInput>().is_some_and(NativeSplitInput::assigned);
        rejection="missing_current_resident_row";
        let cell=stream.state().grid().cell_for(pilot.dir)?;
        let row=snow.resident.get(&cell)?;
        let earth=stream.active_entities(cell)?.0;
        let actual_row=view.center.is_some()&&native_split::primary_scene_ready(&play.bridge,stream)
            &&view.terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)&&stream.visible_earth_at(world,pilot.dir)
            &&row.parent==earth&&stream.active_request(cell)==Some(row.request)
            &&row.part.as_ref().is_none_or(|(shell,handle)|world.get::<ChildOf>(*shell).is_some_and(|p|p.parent()==earth)
                &&world.get::<Visibility>(*shell)==Some(&Visibility::Inherited)
                &&world.get::<Mesh3d>(*shell).is_some_and(|mesh|mesh.0==*handle)
                &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(handle).is_some()));
        rejection="missing_current_confirmed_read";
        let runtime=play.bridge.runtime();let foot=runtime.movement().foot_body();
        let read=play.controls.hud(&play.bridge).ok()?;let body=read.confirmed_local_pose?;
        let economy=play.bridge.economy()?;
        let confirmed=read.role==SessionRole::Solo&&read.phase==global_session_controls::SessionPhase::Solo
            &&read.source_sequence==Some(now.source)&&read.confirmed_area_m2.zip(play.bridge.area_m2()).is_some_and(|(a,b)|a.is_finite()&&a>=0.&&a.to_bits()==b.to_bits())
            &&read.confirmed_balance.is_some_and(|b|b.is_finite()&&b>=0.&&b.to_bits()==economy.balance().to_bits())
            &&body==global_coop_adapter::body_pose_from_movement(runtime.movement(),runtime.settings())
            &&foot.is_finite()&&foot.try_normalize().is_some_and(|d|d.distance_squared(pilot.dir)<=1e-20);
        rejection=if !local_lease{"local_owner_epoch_source"}else if !modal_clear{"modal_or_capture"}else if !actual_row{"actual_row_or_geometry"}else if !confirmed{"current_confirmed_pose_economy"}else{"none"};
        Some(HudCarryGate{local_lease,modal_clear,actual_row,confirmed}.admits())
    })().unwrap_or(false);
    // The primary camera is a genuine existing active camera, not a new HUD
    // render grant; focus loss must not extend the presentation-only path.
    let primary=world.try_query_filtered::<(Entity,&Window),With<PrimaryWindow>>().and_then(|mut q|q.single(world).ok().map(|(e,w)|(e,w.focused)));
    let focused=primary.is_some_and(|(_,focused)|focused);
    let camera=hud_camera_witness(world,primary.map(|(e,_)|e));
    let current_target=camera.presentation_target_current();
    world.resource_mut::<NativeMapFrame>().hud_carry_current=admitted&&focused&&current_target;
    if !(admitted&&focused&&current_target){
        if admitted{rejection=if !focused{"focus"}else{"camera_target_or_current_pose"};}
        hud_carry_rejection(world,rejection,before,actual_pending_tick);
    }
    if hud_carry_diagnostic()&&admitted&&focused&&(!camera.pre_active||!camera.pre_world_layer||!current_target){
        println!("HEAT_HUD_CARRY camera_transition native_frame={:?} current_target={current_target} witness={camera:?}",world.get_resource::<bevy::diagnostic::FrameCount>().map(|v|v.0));
    }
}
fn hud_camera_witness(world:&mut World,primary:Option<Entity>)->HudCameraWitness{
    use bevy::camera::{NormalizedRenderTarget,RenderTarget,visibility::RenderLayers};
    let expected=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<Pilot>()).map(|(p,pilot)|{
        let pose=p.bridge.runtime().camera();
        Transform::from_translation(pilot.frame.body_to_local(pose.origin_body).as_vec3())
            .looking_to(pilot.frame.vector_to_local(pose.forward).as_vec3(),pilot.frame.vector_to_local(pose.up).as_vec3())
    });
    world.try_query_filtered::<(&Camera,&Transform,&RenderTarget,Option<&RenderLayers>,Option<&cozy_menu::FieldbookCamera>),With<GlobalCamera>>()
        .and_then(|mut q|q.single(world).ok().map(|(c,transform,target,l,fieldbook)|HudCameraWitness{
            exists:true,fieldbook:fieldbook.is_some(),
            target:primary.is_some_and(|e|target.normalize(Some(e)).is_some_and(|t|matches!(t,NormalizedRenderTarget::Window(w) if w.entity()==e))),
            pose:expected.is_some_and(|p|transform.translation.is_finite()&&transform.rotation.is_finite()
                &&p.translation.distance_squared(transform.translation)<=1e-6&&p.rotation.dot(transform.rotation).abs()>=1.-1e-5),
            pre_active:c.is_active,pre_world_layer:l.is_none_or(|l|l.intersects(&RenderLayers::layer(0))),
        })).unwrap_or_default()
}
fn hud_carry_rejection(world:&World,reason:&str,before:Option<HudReadStamp>,actual_pending_tick:bool){
    // Only the explicit native diagnostic requests per-failure evidence.
    if !hud_carry_diagnostic(){return;}
    let Some(p)=world.get_resource::<NativeSessionPlay>()else{return;};
    if p.bridge.role()!=SessionRole::Solo||p.normal_tree_tag.is_none()||!world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden())
        ||!world.get_resource::<Pilot>().is_some_and(|p|p.captured)||native_loading::input_blocked(world){return;}
    println!("HEAT_HUD_CARRY rejection={reason} native_frame={:?} before={before:?} actual_pending_tick={actual_pending_tick} source={:?} snow_ready={} prior_present={} motion_stamp_present={}",
        world.get_resource::<bevy::diagnostic::FrameCount>().map(|v|v.0),p.bridge.source_sequence(),p.snow_ready,p.snow_motion_prior.is_some(),p.snow_motion_stamp.is_some());
}
fn hud_carry_diagnostic()->bool{
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ENABLED.get_or_init(||std::env::var("FOREST_HEAT_HUD_PROOF").as_deref()==Ok("1"))
}
fn guest_map_key(play:&NativeSessionPlay)->Option<(replica::WorldIdentity,u64)>{
    if play.bridge.role()!=SessionRole::Guest||play.fatal_visual||play.bridge.fault().is_some(){return None;}
    Some((native_story::selected_story_world(play)?,play.bridge.guest_session()?))
}
fn guest_map_frontier(play:&NativeSessionPlay)->Option<(replica::WorldIdentity,u64,u64)>{
    let (world,session)=guest_map_key(play)?;
    let seq=play.bridge.source_sequence()?;
    (play.bridge.guest_story_view()?.last_source_sequence()==seq).then_some((world,session,seq))
}
/// PreUpdate draws the previously accepted map. The actual network poll may
/// advance canonical FrostGuest during Update, before the next render. Close
/// only an actually open superseded Guest map here, not a pending intent;
/// never render even one stale source frame or auto-recapture the cursor.
pub(super) fn guard_guest_map_after_poll(world:&mut World,play:&mut NativeSessionPlay){
    if play.bridge.role()!=SessionRole::Guest||!world.get_resource::<GlobalMapUi>().is_some_and(|ui|ui.is_open()){return;}
    let displayed=world.get_resource::<NativeMapFrame>().and_then(|m|m.displayed_guest_frontier);
    if displayed.is_some()&&displayed==guest_map_frontier(play){return;}
    let action=force_close(world);
    release_or_restore(world,action,false);
    if let Some(mut map)=world.get_resource_mut::<NativeMapFrame>(){
        map.decision.open=false;map.decision.block_local_input=true;map.decision.block_heat_until_release=true;
        map.decision.capture=action;map.displayed_guest_frontier=None;map.pad=None;map.accepted_pad=None;
    }
    if let Some(mut pad)=world.get_resource_mut::<NativePadInput>(){pad.disarm();}
    if play.bridge.fault().is_none()&&!play.fatal_visual{
        let lang=native_language::selected(world);
        let settings=world.get_resource::<ControlSettings>().cloned().unwrap_or_default();
        let hint=action_hint(lang,&settings,world.get_resource::<NativeSplitInput>(),A::OpenMap);
        let notice=format!("{} ({hint})",lang.text("Gastkarte: bestaetigte Story aktualisiert. Karte erneut oeffnen.","Guest map: confirmed story updated. Reopen map."));
        if let Some(mut map)=world.get_resource_mut::<NativeMapFrame>(){map.owned_notice=Some(notice.clone());}
        play.status=notice;
    }
}
fn read_for_map(play:&NativeSessionPlay,ready:bool)->Option<MapConfirmedRead<'_>> {
    if !ready{return None;}
    let surface=play.bridge.surface()?;
    let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    let pose=MapPlayerPose::new(DVec3::from_array(body.foot_body),DVec3::from_array(body.heading)).ok()?;
    if play.bridge.role()==SessionRole::Guest {
        // Exact authenticated view and real host-authored Guest BodyPose.
        // No default story, predicted body or fabricated wallet.
        Some(MapConfirmedRead::Guest{surface,story:play.bridge.guest_story_view()?,pose})
    }else{Some(MapConfirmedRead::Host {surface,story:play.bridge.story()?,pose})}
}
fn ensure_guest_map_adapter(world:&mut World)->Result<(),String>{
    let lang=native_language::selected(world);
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        if play.map_adapter.is_some(){return Ok(());}
        if !matches!(read_for_map(&play,true),Some(MapConfirmedRead::Guest{..})){return Err(lang.text("Bestaetigte Gast-Kartendaten fehlen.","Confirmed guest map data unavailable.").into());}
        let view=world.resource::<WorldView>();
        let surface=play.bridge.surface().ok_or(lang.text("Bestaetigter Gast-Frost fehlt.","Confirmed guest frost unavailable."))?;
        let adapter=global_map_adapter::GlobalMapAdapter::new(&view.layout,surface,play.bridge.frozen_story_settings(),17)?;
        play.map_adapter=Some(adapter);Ok(())
    })
}
/// Actual Bevy UI projection, in physical camera-target coordinates (the
/// same normalization used by Bevy's UI focus system). No guessed panel
/// offset, DPI or camera heading; missing/hidden/unready transform fails.
fn displayed_map_uv(world:&World,ui:&GlobalMapUi,window:Entity,cursor:Vec2)->Option<Vec2>{
    use bevy::camera::{NormalizedRenderTarget,RenderTarget};
    use bevy::ui::{CalculatedClip,ComputedNode,ComputedUiTargetCamera,UiGlobalTransform};
    let entity=ui.map_image_entity();
    let node=world.get::<ComputedNode>(entity)?;
    let transform=*world.get::<UiGlobalTransform>(entity)?;
    let camera_entity=world.get::<ComputedUiTargetCamera>(entity)?.get()?;
    let camera=world.get::<Camera>(camera_entity)?;
    let target=world.get::<RenderTarget>(camera_entity)?.normalize(Some(window))?;
    let NormalizedRenderTarget::Window(target_window)=target else{return None;};
    if target_window.entity()!=window||!camera.is_active||!cursor.is_finite(){return None;}
    let physical_view=camera.physical_viewport_rect()?;
    let point=cursor-physical_view.min.as_vec2();
    if !node.contains_point(transform,point)||world.get::<CalculatedClip>(entity).is_some_and(|c|!c.contains_point(point)){
        return None;
    }
    let uv=node.normalize_point(transform,point)?+Vec2::splat(0.5);
    uv.is_finite().then_some(uv)
}
/// Only a physical mouse edge while the already displayed, current map owns
/// the modal. Build the actual current paired story/body frame only on click
/// and never treat that button as a gameplay action/heat or network request.
fn local_map_pointer(world:&mut World,ui:&mut GlobalMapUi,play:&NativeSessionPlay,ready:bool,
    input:MapInputFrame,viewport:Vec2,pointer:Option<(Entity,Vec2)>){
    if !ui.is_open()||!input.focused||input.competing_modal||input.fleet_owns_toggle
        ||input.toggle_pressed||input.escape_pressed||!ready{return;}
    let buttons=world.resource::<ButtonInput<MouseButton>>();
    let left=buttons.just_pressed(MouseButton::Left);
    let right=buttons.just_pressed(MouseButton::Right);
    if left==right{return;}
    let Some((window,cursor))=pointer else{return;};
    let Some(uv)=displayed_map_uv(world,ui,window,cursor)else{return;};
    let Some(adapter)=play.map_adapter.as_ref()else{return;};
    let Some(read)=read_for_map(play,ready)else{return;};
    if right{ui.clear_local_ping();return;}
    let frame=match read{
        MapConfirmedRead::Host{surface,story,pose}=>adapter.host_frame(surface,story,pose),
        MapConfirmedRead::Guest{surface,story,pose}=>adapter.guest_frame(surface,story,pose),
    };
    if let Ok(frame)=frame{
        // Validate against what was actually displayed BEFORE the controller's
        // next refresh. A stale click is ignored, never resampled or snapped.
        let _=ui.set_local_ping_from_raster(uv,&frame,viewport);
    }
}
pub(super) fn map_tick(world:&mut World) {
    let lang=native_language::selected(world);
    let mapped=world.contains_resource::<ControlSettings>();
    let settings=world.get_resource::<ControlSettings>().cloned().unwrap_or_default();
    let capture_block=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked)||native_loading::input_blocked(world);
    let applied_map_hint=world.get_resource::<GlobalMapUi>().map(|ui|(ui.map_image_entity(),
        MapHintKey::current(lang,&settings,world.get_resource::<NativeSplitInput>())));
    if applied_map_hint.is_some()&&world.resource::<NativeMapFrame>().applied_map_hint!=applied_map_hint{
        let hint=map_close_hint(lang,&settings,world.get_resource::<NativeSplitInput>());
        if let Some(mut ui)=world.get_resource_mut::<GlobalMapUi>(){configure_map_language(&mut ui,lang,&hint);}
    }
    world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=capture_block;
    let mut windows=world.query_filtered::<(Entity,&Window),With<PrimaryWindow>>();
    let (focused,viewport,pointer)=windows.single(world).ok().map_or((false,Vec2::ZERO,None),|(entity,w)|
        (w.focused,Vec2::new(w.width(),w.height()),w.physical_cursor_position().map(|p|(entity,p))));
    let mut menu=!world.resource::<cozy_menu::FieldState>().is_hidden();
    let captured=world.resource::<Pilot>().captured;
    let (active,ready,shop,mut has_adapter,guest)=world.get_resource::<NativeSessionPlay>().map_or((false,false,false,false,false),|play|
        (true,coherent(world,play),play.shop,play.map_adapter.is_some(),play.bridge.role()==SessionRole::Guest));
    let (fleet_context,fleet_garage)=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<native_fleet::NativeFleetFrame>())
        .zip(world.get_resource::<fleet::Fleet>()).map_or((false,false),|((play,gate),fleet)|{
            let garage=gate.is_active(play)&&fleet.garage_open();(gate.owns_seat(play,fleet)||garage,garage)
        });
    let split_active=world.get_resource::<NativeSplitInput>().is_some_and(|s|s.assigned())
        &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.local_split_selected());
    let keyboard_allowed=!capture_block&&if split_active{world.resource::<NativeSplitInput>().primary_keyboard_mouse_enabled()}else{settings.allows_keyboard()};
    let pad_allowed=!capture_block&&(split_active||settings.allows_pad());
    let keys=world.resource::<ButtonInput<KeyCode>>();let mouse=world.resource::<ButtonInput<MouseButton>>();
    let map_was_visible=world.get_resource::<GlobalMapUi>().is_some_and(|ui|ui.is_open());
    let map_was_pending=world.resource::<NativeMapFrame>().guest_pending.is_some();
    let back_action=if menu||fleet_garage||map_was_visible||map_was_pending{A::MenuBack}else if fleet_context{A::FleetBack}else{A::Pause};
    let edit_focus=world.get_resource::<bevy::input_focus::InputFocus>().and_then(|f|f.get())
        .is_some_and(|e|world.get::<bevy::text::EditableText>(e).is_some());
    // Shared full-screen map/shop are intentionally not opened from either
    // split foot-control context. The explicit shared session menu remains
    // available via its separate native command (not actor pause).
    let key_map=!split_active&&!fleet_context&&!menu&&keyboard_allowed&&settings.just_pressed(A::OpenMap,keys,mouse);
    let key_journal=mapped&&!fleet_context&&!menu&&keyboard_allowed&&settings.just_pressed(A::OpenJournal,keys,mouse);
    let key_shop=mapped&&!split_active&&!fleet_context&&!menu&&keyboard_allowed&&settings.just_pressed(A::OpenShop,keys,mouse);
    // Non-split menu navigation/back intentionally remains keyboard accessible
    // even when a controller is the exclusive gameplay method. An actual text
    // editor keeps its typed characters/arrows/Enter; Escape is its safe Back.
    // The true binding-capture modal and loading cover still consume these
    // inputs. A stuck gameplay neutral gate must not make the non-split
    // fieldbook's existing keyboard recovery path impossible after capture.
    let menu_keyboard=menu&&focused&&if split_active{!capture_block&&keyboard_allowed}
        else{!settings.blocked()&&!native_loading::input_blocked(world)};
    let raw_escape=if menu&&edit_focus{menu_keyboard&&keys.just_pressed(KeyCode::Escape)}
        else{(keyboard_allowed||menu_keyboard)&&settings.just_pressed(back_action,keys,mouse)};
    let key_escape=raw_escape&&!split_active;
    let keyboard_menu=if mapped&&menu_keyboard{
        cozy_menu::ForestMenuPadRead{up:!edit_focus&&settings.just_pressed(A::MenuUp,keys,mouse),
            down:!edit_focus&&settings.just_pressed(A::MenuDown,keys,mouse),
            activate:!edit_focus&&settings.just_pressed(A::MenuActivate,keys,mouse),back:raw_escape}
    }else{default()};
    // Leave actual FleetBack to the current seat/garage input owner, not a
    // simultaneous ordinary pause or a second menu activation.
    if raw_escape&&fleet_context&&!menu {world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=true;}
    let prior=world.resource::<NativeMapFrame>();
    let mut owned_notice=prior.owned_notice.clone();
    let fleet_transition=prior.fleet_context!=fleet_context||prior.fleet_garage!=fleet_garage;
    let menu_transition=prior.menu_context!=menu;
    let mut pending=prior.guest_pending;
    let was_pending=pending.is_some();
    let previous_rearm=world.resource::<NativeMapFrame>().decision.block_heat_until_release;
    let was_open=world.get_resource::<GlobalMapUi>().is_some_and(|ui|ui.is_open());
    let dt_s=world.resource::<Time>().delta_secs();
    // Exactly one real neutral-gated local pad sample. The actual fieldbook
    // uses this same selected controller even before a world exists. Keyboard
    // Back has priority over simultaneous pad activation of a newly drawn page.
    let menu_ready=!capture_block&&menu&&!fleet_garage&&!was_open&&!was_pending&&!keyboard_menu.back&&(!key_escape||mapped)
        &&world.get_resource::<cozy_menu::ForestBookAccess>().is_some_and(|a|!a.busy);
    let (pad,accepted_pad,pad_heat,menu_read)=world.resource_scope(|world,mut owner:Mut<NativePadInput>| {
        let mut pads=world.query::<(Entity,&Gamepad)>();
        let assignment=world.get_resource::<NativeSplitInput>();
        let eligible=|e:Entity|pad_allowed&&assignment.is_none_or(|s|s.primary_accepts_pad(e));
        if capture_block||fleet_transition||menu_transition {owner.disarm();}
        if menu{
            let read=owner.sample_menu_mapped(pads.iter(world).filter(|(e,_)|eligible(*e)),focused,menu_ready,f64::from(dt_s),&settings)
                .map(|r|cozy_menu::ForestMenuPadRead{up:r.up,down:r.down,activate:r.activate,back:r.back}).unwrap_or_default();
            return (None,None,false,read);
        }
        let sampled=if fleet_context {
            owner.sample_fleet_mapped(pads.iter(world).filter(|(e,_)|eligible(*e)),focused,!capture_block&&ready,menu||shop,f64::from(dt_s),&settings)
        }else if (was_open||was_pending)&&!menu&&!shop {
            owner.sample_map_mapped(pads.iter(world).filter(|(e,_)|eligible(*e)),focused,!capture_block&&ready,f64::from(dt_s),&settings)
        }else if split_active{
            owner.sample_split_mapped(pads.iter(world).find(|(e,_)|eligible(*e)),focused,!capture_block&&ready,menu||shop,false,f64::from(dt_s),&settings)
        }else{
            owner.sample_mapped(pads.iter(world).filter(|(e,_)|eligible(*e)),focused,!capture_block&&ready,menu||shop,f64::from(dt_s),&settings)
        };
        let accepted=sampled.as_ref().and_then(|_|owner.accepted_entity());
        let heat=accepted.and_then(|e|pads.get(world,e).ok()).is_some_and(|(_,p)|settings.pad_pressed(A::Heat,p));
        (sampled,accepted,heat,cozy_menu::ForestMenuPadRead::default())
    });
    // The pointer-only native widgets and this one consumed semantic read
    // cannot both activate a button from Enter/Space. Back wins; a physical
    // keyboard navigation gesture otherwise has deterministic priority.
    let menu_read=if menu_ready||keyboard_menu.back||keyboard_menu.up||keyboard_menu.down||keyboard_menu.activate{
        if keyboard_menu.back||menu_read.back{cozy_menu::ForestMenuPadRead{back:true,..default()}}
        else if keyboard_menu.up||keyboard_menu.down||keyboard_menu.activate{keyboard_menu}else{menu_read}
    }else{default()};
    if keyboard_menu.back&&!edit_focus{clear_control_edge(world,&settings,A::MenuBack);}
    if keyboard_menu.up{clear_control_edge(world,&settings,A::MenuUp);}
    if keyboard_menu.down{clear_control_edge(world,&settings,A::MenuDown);}
    if keyboard_menu.activate{clear_control_edge(world,&settings,A::MenuActivate);}
    *world.resource_mut::<cozy_menu::ForestMenuPadRead>()=menu_read;
    let shared_sheet=split_active&&!menu&&!fleet_context&&!was_open&&!was_pending&&focused
        &&(key_journal||pad.is_some_and(|p|p.split_join_leave||p.open_journal));
    if shared_sheet&&native_book::pad_modal(world,true,false){
        menu=true;world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=true;
        if key_journal{clear_control_edge(world,&settings,A::OpenJournal);}
    }
    let actor_pause=split_active&&!menu&&!fleet_context&&!was_open&&!was_pending&&focused
        &&(raw_escape||pad.is_some_and(|p|p.pause));
    if actor_pause {
        world.resource_mut::<NativeSplitInput>().toggle_primary_pause();
        world.resource_mut::<NativePadInput>().disarm();
        world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=true;
        if raw_escape{clear_control_edge(world,&settings,back_action);}
    }
    let pad_pause=!split_active&&!menu&&!fleet_context&&!was_open&&!was_pending&&focused
        &&((mapped&&key_escape)||key_journal||pad.is_some_and(|p|p.pause||p.open_journal));
    if pad_pause&&native_book::pad_modal(world,true,false) {
        menu=true;
        // Same Pause request cannot also trigger fieldbook Escape/Resume.
        if key_escape {clear_control_edge(world,&settings,back_action);}
        if key_journal {clear_control_edge(world,&settings,A::OpenJournal);}
    }
    let mut input=MapInputFrame {toggle_pressed:(!split_active&&!pad_pause&&key_map)||(!split_active&&!pad_pause&&pad.is_some_and(|p|p.open_map)),
        escape_pressed:(!pad_pause&&key_escape)||((was_open||was_pending)&&pad.is_some_and(|p|p.back)),
        focused,captured,competing_modal:menu||shop||capture_block,fleet_owns_toggle:fleet_context,allow_map:active&&!capture_block,
        heat_held:pad_heat||(keyboard_allowed&&settings.pressed(A::Heat,world.resource::<ButtonInput<KeyCode>>(),world.resource::<ButtonInput<MouseButton>>()))};
    let key=world.get_resource::<NativeSessionPlay>().and_then(guest_map_key);
    let can_request=guest&&native_story::optional_story_enabled(world)&&key.is_some()
        &&focused&&!input.competing_modal&&!input.fleet_owns_toggle&&world.contains_resource::<GlobalMapUi>();
    let mut pending_decision=None;
    // One retained actual intent, preserving all higher-priority modal/focus
    // decisions. While waiting, gameplay is blocked locally but host never
    // pauses and the real Gast sees an explicit notice, not an empty map.
    if let Some(wait)=pending {
        if !can_request||!wait.matches(key){
            pending=None;
            pending_decision=Some(MapControlDecision{block_local_input:true,..default()});
        }else if input.toggle_pressed||input.escape_pressed{
            pending=None;
            pending_decision=Some(MapControlDecision{block_local_input:true,consumed_toggle:input.toggle_pressed,
                consumed_escape:input.escape_pressed,..default()});
        }else if Instant::now()>=wait.expires{
            pending=None;
            pending_decision=Some(MapControlDecision{block_local_input:true,error:Some(format!("{} ({})",lang.text("Gastkarte: bestaetigte Story noch nicht verfuegbar. Karte erneut oeffnen.","Guest map: confirmed story unavailable. Reopen map."),action_hint(lang,&settings,world.get_resource::<NativeSplitInput>(),A::OpenMap))),..default()});
        }else if world.get_resource::<NativeSessionPlay>().and_then(|p|read_for_map(p,ready)).is_some(){
            // Carry exactly the stored physical opening intent into the real
            // controller; no separate open state or new synthetic authority.
            pending=None;input.toggle_pressed=true;
        }else{pending_decision=Some(MapControlDecision{block_local_input:true,..default()});}
    }else if can_request&&!was_open&&input.toggle_pressed&&!input.escape_pressed
        &&world.get_resource::<NativeSessionPlay>().and_then(|p|read_for_map(p,ready)).is_none(){
        let (world_id,session)=key.expect("checked current Guest binding");
        pending=Some(GuestMapPending{world:world_id,session,expires:Instant::now()+GUEST_MAP_WAIT});
        pending_decision=Some(MapControlDecision{block_local_input:true,consumed_toggle:true,..default()});
    }
    if pending_decision.is_none()&&can_request&&input.toggle_pressed&&!was_open&& !has_adapter
        &&world.get_resource::<NativeSessionPlay>().and_then(|p|read_for_map(p,ready)).is_some(){
        match ensure_guest_map_adapter(world){
            Ok(())=>has_adapter=true,
            Err(error)=>pending_decision=Some(MapControlDecision{block_local_input:true,consumed_toggle:true,error:Some(error),..default()}),
        }
    }
    let mut decision=if let Some(d)=pending_decision {d}
    else if has_adapter&&world.contains_resource::<GlobalMapUi>() {
        world.resource_scope(|world,mut controller:Mut<GlobalMapController>| {
            world.resource_scope(|world,mut ui:Mut<GlobalMapUi>| {
                world.resource_scope(|world,play:Mut<NativeSessionPlay>| {
                    controller.observe_guest_session(&mut ui,play.bridge.guest_session());
                    let adapter=play.map_adapter.as_ref().expect("existing read-only map adapter");
                    local_map_pointer(world,&mut ui,&play,ready,input,viewport,pointer);
                    controller.tick(world,&mut ui,adapter,read_for_map(&play,ready),input,viewport,dt_s)
                })
            })
        })
    } else {
        let capture=force_close(world);
        let forced=capture==MapCaptureAction::Release;
        let denied=active&&focused&&!input.competing_modal&&input.toggle_pressed;
        let mut d=MapControlDecision {capture,block_local_input:forced||denied,
            consumed_toggle:denied,consumed_escape:forced&&!input.competing_modal&&input.escape_pressed,..default()};
        // No real adapter (e.g. unavailable guest story): keep the trigger
        // release guard even on a denied opening, not a false map or new owner.
        d.block_heat_until_release=input.heat_held&&(previous_rearm||d.block_local_input);
        if denied {
            d.error=Some(if guest {lang.text("Karte: bestaetigte Gast-Story noch nicht verfuegbar.","Map: confirmed guest story unavailable.").into()}
                else if let Some(e)=world.get_resource::<MapSetupFailure>() {format!("{}: {}",lang.text("Karte","Map"),e.0)}
                else {lang.text("Karte: bestaetigte Kartendaten nicht verfuegbar.","Map: confirmed map data unavailable.").into()});
        }
        d
    };
    // Preserve a prior denied-open trigger latch until the same physical
    // button is released, even if an adapter becomes available meanwhile.
    decision.block_heat_until_release|=input.heat_held&&(previous_rearm||decision.block_local_input);
    release_or_restore(world,decision.capture,focused);
    if decision.open!=was_open||pending.is_some()!=was_pending||decision.consumed_toggle||decision.consumed_escape||decision.capture==MapCaptureAction::Release {
        world.resource_mut::<NativePadInput>().disarm();
    }
    if decision.consumed_toggle||decision.consumed_escape {
        if decision.consumed_toggle {clear_control_edge(world,&settings,A::OpenMap);}
        if decision.consumed_escape {clear_control_edge(world,&settings,back_action);}
    }
    if let Some(error)=decision.error.as_ref() {
        if decision.consumed_toggle||decision.consumed_escape {native_audio::menu_cue(world,global_session_audio::MenuCue::Reject);}
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>() {play.status=error.clone();owned_notice=Some(error.clone());}
    } else if decision.open&&!was_open {
        // Clear only the exact last message published by this adapter,
        // without guessing ownership from a translated diagnostic prefix.
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){
            if owned_notice.as_ref()==Some(&play.status){play.status.clear();}
        }
        owned_notice=None;
        native_audio::menu_cue(world,global_session_audio::MenuCue::Activate);
    } else if (was_open||was_pending)&&!decision.open&&pending.is_none()&&(decision.consumed_toggle||decision.consumed_escape) {
        native_audio::menu_cue(world,global_session_audio::MenuCue::Back);
    }
    let pad_shop=!split_active&&!menu&&!fleet_context&&!was_open&&!was_pending&&focused&&!pad_pause&&!key_escape&&!key_map
        &&(key_shop||pad.is_some_and(|p|p.open_shop));
    if pad_shop&&!decision.open&&!decision.block_local_input&&native_book::pad_modal(world,false,true) {
        menu=true;if key_shop{clear_control_edge(world,&settings,A::OpenShop);}
    }
    let gameplay=!capture_block&&!fleet_context&&!was_open&&!menu&&!decision.open&&!decision.block_local_input&&!actor_pause
        &&!world.get_resource::<NativeSplitInput>().is_some_and(|s|split_active&&s.primary_paused());
    let accepted_pad=accepted_pad.filter(|_|(fleet_context&&!menu&&!decision.open)||gameplay&&pad.is_some_and(|p|!p.pause&&!p.open_journal&&!p.open_map&&!p.open_shop));
    let pad=pad.filter(|p|gameplay&&!p.pause&&!p.open_map&&!p.open_shop);
    let displayed_guest_frontier=if decision.open{world.get_resource::<NativeSessionPlay>().and_then(guest_map_frontier)}else{None};
    // Previous actual scene is strict for the map/actions. Save a separate
    // presentation-only witness for the already captured local foot player.
    let hud_carry_before=if focused&&captured&&!menu&&!shop&&!capture_block&&!fleet_context&&!fleet_garage
        &&!split_active&&!decision.open&&!decision.block_local_input&&pending.is_none(){hud_before_tick(world,ready)}else{None};
    *world.resource_mut::<NativeMapFrame>()=NativeMapFrame {decision,coherent_before_tick:ready,hud_carry_before,hud_carry_current:false,pad,accepted_pad,fleet_context,fleet_garage,menu_context:menu,
        guest_pending:pending,displayed_guest_frontier,owned_notice,applied_map_hint};
}
/// One persistent existing Cozy notice; use only the actual E264 field
/// classification. The partial-roof label must not persist on the smoothed
/// optical/audio tail after leaving the real roof. Unknown is not outdoors.
fn severe_weather_notice(frame:&global_weather::WeatherHudFrame,lang:Language)->Option<NoticeView> {
    use global_weather::WeatherNotice;
    let cover=match frame.confirmed_cover {
        None=>3,
        Some(v) if !v.is_finite()||!(0. ..=1.).contains(&v)=>return None,
        Some(v) if frame.in_shelter&&v>=0.95=>2,
        Some(v) if v>0.=>1,
        Some(_)=>0,
    };
    let (kind,text)=match (frame.notice,cover) {
        (WeatherNotice::FrontApproaching,3)=>(1,lang.text("Schneefront: Schutz unklar","Snow front: shelter unknown")),
        (WeatherNotice::FrontApproaching,2)=>(1,lang.text("Schneefront naht: geschuetzt","Snow front: sheltered")),
        (WeatherNotice::FrontApproaching,1)=>(1,lang.text("Schneefront naht: Teilschutz","Snow front: partial shelter")),
        (WeatherNotice::FrontApproaching,_)=>(1,lang.text("Schneefront naht! Schutz suchen","Snow front approaching! Seek shelter")),
        (WeatherNotice::Blizzard,3)=>(2,lang.text("Blizzard: Schutzstatus unklar","Blizzard: shelter unknown")),
        (WeatherNotice::Blizzard,2)=>(2,lang.text("Blizzard: geschuetzt","Blizzard: sheltered")),
        (WeatherNotice::Blizzard,1)=>(2,lang.text("Blizzard: Teilschutz","Blizzard: partial shelter")),
        (WeatherNotice::Blizzard,_)=>(2,lang.text("Blizzard! Schutz suchen","Blizzard! Seek shelter")),
        _=>return None,
    };
    // Stable while this exact notice/cover class remains; no repeated reveal
    // pulse or fabricated countdown/second warning surface.
    Some(NoticeView{id:0xe264_0000+kind*4+cover,text:text.into()})
}
fn hud_snapshot(
    state:Res<cozy_menu::FieldState>, map:Res<NativeMapFrame>,
    play:Option<Res<NativeSessionPlay>>,view:Res<WorldView>,pilot:Res<Pilot>,
    window:Single<&Window,With<PrimaryWindow>>,assets:Res<AssetServer>,art:Res<HudArt>,
    mut hud:ResMut<HudSnapshot>,mut viewport:ResMut<HudViewport>,(primary,split,control):(Single<&Camera,With<GlobalCamera>>,Option<Res<NativeSplitInput>>,Option<Res<ControlSettings>>),fleet:Option<Res<fleet::Fleet>>,
    weather:Option<Res<native_visuals::NativeVisualSession>>,
    language:Option<Res<cozy_menu::ForestBookLanguage>>,
    (extended,tutorial):(Option<Res<global_extended_owner::ExtendedSessionOwner>>,Option<Res<native_book::tutorial::StarterTutorial>>),
) {
    let lang=language.as_deref().map_or(Language::De,|v|v.0);
    let fallback;
    let controls=if let Some(controls)=control.as_deref(){controls}else{fallback=ControlSettings::default();&fallback};
    let hint=|a|action_hint(lang,controls,split.as_deref(),a);
    let split_assigned=split.as_deref().is_some_and(NativeSplitInput::assigned);
    let normal_hint=|guest:bool| if split_assigned{
        format!("{}: {} | {}: {}",hint(A::Pause),lang.text("Pause","Pause"),
            // P1 pad membership edge opens the shared sheet; keyboard uses the
            // actual mapped journal intent rather than a hard-coded hint.
            if split.as_deref().is_some_and(NativeSplitInput::primary_keyboard_mouse_enabled){hint(A::OpenJournal)}else{hint(A::SplitJoinLeave)},lang.text("Sitzungsmenü","Session menu"))
    }else{
        format!("{}: {} | {}: {} | {}: {}",hint(A::OpenShop),if guest{lang.text("Gast-Werkbank","Guest workbench")}else{lang.text("Werkbank","Workbench")},
            hint(A::OpenMap),lang.text("Karte","Map"),hint(A::Pause),lang.text("Pause","Pause"))
    };
    let size=native_split_camera::primary_hud_size(*window,*primary);
    if viewport.0!=size {viewport.0=size;}
    // Loading is an actual outstanding local intent, not an invented map.
    // Show one existing notice with no fake scan/position/wallet/reticle even
    // while the actual scene/confirmed body is still being published.
    let loading=map.guest_pending.filter(|wait|play.as_deref().and_then(guest_map_key).is_some_and(|key|wait.matches(Some(key))))
        .filter(|_|state.is_hidden()&&!map.decision.open&&art.loaded(&assets));
    let mut next=if loading.is_some(){HudSnapshot{active:true,reduced_motion:state.quiet,
        notice:Some(NoticeView{id:0xe249_0700,text:format!("{} ({}/{}: {})",lang.text("Gastkarte: bestaetigte Story laedt ...","Guest map: loading confirmed story ..."),hint(A::OpenMap),hint(A::MenuBack),lang.text("Abbrechen","Cancel"))}),..default()}}
    else if let Some(play)=play.as_deref().filter(|p|fleet.as_ref().is_none_or(|f|!f.seated()&&!f.garage_open())&&state.is_hidden()&&!map.decision.open
        && !map.decision.block_local_input && ((map.coherent_before_tick&&p.snow_ready)||map.hud_carry_current) && p.history_ready
        // Current native decor mirrors the actual selected original Homebase
        // and publishes center only when that scene/support is really ready.
        && (p.normal_tree_tag.is_none()||view.center.is_some())
        && !p.fatal_visual && p.bridge.fault().is_none() && art.loaded(&assets)) {
        let read=play.controls.hud(&play.bridge).ok();
        if let Some((read,body))=read.and_then(|h|h.confirmed_local_pose.map(|b|(h,b))) {
            let direction=DVec3::from_array(body.foot_body);
            let guest=read.role==SessionRole::Guest;
            let current_guest=!guest||(play.bridge.confirmed_object_read().is_some()&&play.bridge.guest_session().is_some());
            if !current_guest || !direction.is_finite() || direction.length_squared()<=0. || play.bridge.surface().is_none() {HudSnapshot::default()}
            else {
                let direction=direction.normalize();
                use global_session_controls::SessionPhase;
                let critical=matches!(read.phase,SessionPhase::Faulted|SessionPhase::GuestDisconnected|SessionPhase::GuestConnecting);
                let severe=(!critical).then(||play.bridge.confirmed_world_time().and_then(|stamp|
                    weather.as_deref()?.current_weather(stamp.phase_tick)).and_then(|frame|severe_weather_notice(&frame.hud,lang))).flatten();
                // Fatal/connection state stays authoritative; a persistent
                // ordinary untyped status (e.g. confirmed gas discovery)
                // must not permanently mask a real active severe warning.
                let guide=(!guest&&!critical&&!split_assigned).then(||tutorial.as_deref().and_then(|t|t.notice(lang,controls,map.accepted_pad().is_some()))).flatten();
                let positive_follow=guide.is_some()&&tutorial.as_deref().is_some_and(|t|t.may_follow_positive_status(&play.status));
                let notice=if let Some(notice)=severe {Some(notice)}
                else if !play.status.is_empty()&&!positive_follow {
                    let mut hash=std::collections::hash_map::DefaultHasher::new();play.status.hash(&mut hash);
                    Some(NoticeView {id:hash.finish(),text:play.status.clone()})
                } else if guest {
                    let (v9,_,unsupported)=play.bridge.guest_equipment_v9_status();
                    let (v13,host_tools_ready,host_tools_unsupported)=play.bridge.remote_host_tools_v13_status();
                    if v9&&unsupported{Some(NoticeView{id:0xe266_0900,text:lang.text("Gast-V9: Host unterstützt diese Ausrüstung nicht.","Guest V9: host does not support this equipment.").into()})}
                    else if v9&&play.controls.guest_equipment_read(&play.bridge).is_none(){Some(NoticeView{id:0xe266_0901,text:lang.text("Gast: bestätigter Host-Katalog lädt ...","Guest: loading confirmed host catalog ...").into()})}
                    else if v9&&play.bridge.guest_equipment_pending().is_some(){Some(NoticeView{id:0xe266_0902,text:lang.text("Gast: Werkzeuganfrage wartet auf Host.","Guest: equipment request awaiting host.").into()})}
                    // V13 is an optional presentation lane, never a gameplay or
                    // control gate. Ready means negotiated, not a visible stamp.
                    else if v13&&host_tools_unsupported{Some(NoticeView{id:0xe263_1300,text:lang.text("Host-Werkzeugansicht nicht unterstützt (V13).","Host tool observation not supported (V13).").into()})}
                    else if v13&&!host_tools_ready{Some(NoticeView{id:0xe263_1301,text:lang.text("Optionale Host-Werkzeugansicht lädt (V13) ...","Loading optional host tool observation (V13) ...").into()})}
                    else if v9{Some(NoticeView{id:0xe266_0903,text:normal_hint(true)})}
                    else{
                        // Old Guest has confirmed area only, no invented
                        // balance or forged story meter; missing data stays absent.
                        read.confirmed_area_m2.map(|area|NoticeView {id:2,text:format!("{}: {} m² {}",lang.text("Gast","Guest"),lang.plain_decimal(area,2),lang.text("bestaetigt","confirmed"))})
                    }
                } else {guide.or_else(||Some(NoticeView {id:1,text:normal_hint(false)}))};
                let guest_tool=play.controls.guest_equipped_tool(&play.bridge).map(|(_,tool,_)|tool);
                let hud_read=global_cozy_hud::GlobalHudRead {
                    active:true,vehicle_mode:false,economy:play.bridge.economy(),selected_tool:guest_tool,
                    story:play.bridge.story_hud(direction).or_else(||play.bridge.guest_story_view().map(|s|s.hud(direction))),
                    surface:play.bridge.surface(),layout:&view.layout,
                    direction,scan_direction:None, // exact canonical frost beneath confirmed foot, not an unconfirmed ray
                    reticle:window.focused&&pilot.captured,reduced_motion:state.quiet,notice,
                };
                let mut snapshot=if play.normal_tree_tag.is_some(){
                    global_cozy_hud::snapshot_with_homebase_language(hud_read,play.normal_homebase_direction,lang)
                }else{global_cozy_hud::snapshot_with_language(hud_read,lang)};
                // Keep the existing selected heat tool and ground scan card.
                // A genuinely bought local pack uses the existing device meter
                // for its actual confirmed reserve, never a held-key guess or
                // an additional overlay, and never during a vehicle seat/menu.
                if !guest&&(play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())
                    &&!play.bridge.hd_network_quarantined()&&play.bridge.extended_active_frame().is_none(){
                    if let Some(owner)=extended.as_deref().filter(|o|o.jetpack_owned()&&o.fault().is_none()
                        &&play.bridge.extended_world_identity()==Some(o.world_identity())) {
                        if let Some((device,profile,record,fraction))=snapshot.device.as_mut().zip(owner.jetpack_profile())
                            .zip(owner.jetpack_record()).zip(owner.jetpack_reserve_fraction()).map(|(((d,p),r),f)|(d,p,r,f)){
                            let reserve=f64::from_bits(record.reserve_bits);let capacity=profile.reserve_capacity_s();
                            if reserve.is_finite()&&capacity.is_finite()&&(0.0..=capacity).contains(&reserve)&&fraction.is_finite(){
                                device.meter=Some(cozy_hud::MeterView{label:format!("Jetpack {} / {} s",lang.plain_decimal(reserve,1),lang.plain_decimal(capacity,1)),fraction:fraction as f32});
                            }
                        }
                    }
                }
                if guest&&play.bridge.guest_equipment_v9_status().0 {
                    // Last actually confirmed Host wallet is read-only. No
                    // displayed local balance deduction, price quote or fake
                    // selection when the authenticated snapshot expires.
                    snapshot.wallet=read.confirmed_balance.filter(|v|v.is_finite()&&*v>=0.)
                        .map(|v|lang.plain_decimal(v,2));
                }
                snapshot
            }
        }else{HudSnapshot::default()}
    }else{HudSnapshot::default()};
    if next.active&&split.as_ref().is_some_and(|s|s.primary_paused()){
        next.reticle=false;next.notice=Some(NoticeView{id:0xe292_0010,text:format!("{} · {}",lang.text("P1 pausiert","P1 paused"),hint(A::Pause))});
    }
    if *hud!=next {*hud=next;}
}

#[cfg(test)]
mod guest_map_pending_tests{
    use super::*;
    #[test]
    fn map_hint_inputs_detect_language_and_same_revision_replaced_controls(){
        let initial=ControlSettings::default();
        let en=MapHintKey::current(Language::En,&initial,None);
        assert_ne!(en,MapHintKey::current(Language::De,&initial,None));
        let mut changed=initial.clone();
        changed.apply(control_settings::ControlCommand::SetInputMethod(control_settings::InputMethod::Gamepad)).unwrap();
        let reloaded=ControlSettings::from_toml(&changed.to_toml().unwrap()).unwrap();
        assert_eq!(initial.revision(),reloaded.revision());
        assert_ne!(en,MapHintKey::current(Language::En,&reloaded,None));
        let mut rebound=initial.clone();let mut keys=ButtonInput::<KeyCode>::default();let mouse=ButtonInput::<MouseButton>::default();
        rebound.apply(control_settings::ControlCommand::BeginCapture{action:A::OpenMap,device:BindingDevice::KeyboardMouse}).unwrap();
        rebound.observe_capture(&keys,&mouse,None,true);keys.press(KeyCode::KeyU);
        assert_eq!(rebound.observe_capture(&keys,&mouse,None,true),control_settings::CaptureOutcome::Applied);
        let reloaded=ControlSettings::from_toml(&rebound.to_toml().unwrap()).unwrap();
        assert_eq!(reloaded.revision(),initial.revision());
        assert_ne!(en,MapHintKey::current(Language::En,&reloaded,None));
        assert_ne!(map_close_hint(Language::En,&initial,None),map_close_hint(Language::En,&reloaded,None));
        let mut changed=initial.clone();
        changed.apply(control_settings::ControlCommand::SetMouseSensitivity(2.)).unwrap();
        assert_eq!(en,MapHintKey::current(Language::En,&changed,None));
    }
    #[test]
    fn hud_carry_never_reuses_foreign_epoch_world_or_rolled_back_source(){
        let world=replica::WorldIdentity{epoch:3,profile:7};let a=HudReadStamp{world,epoch:2,source:8,pending:true};
        assert!(a.can_follow(a));assert!(a.can_follow(HudReadStamp{source:9,..a}));
        assert!(!a.can_follow(HudReadStamp{source:7,..a}));assert!(!a.can_follow(HudReadStamp{epoch:3,..a}));
        assert!(!a.can_follow(HudReadStamp{world:replica::WorldIdentity{epoch:4,..world},..a}));
        let later=HudReadStamp{source:10,..a};
        assert!(HudReadStamp::accepts_admission(Some(a),later,true));
        assert!(HudReadStamp::accepts_admission(None,later,true));
        assert!(!HudReadStamp::accepts_admission(None,later,false));
        assert!(!HudReadStamp::accepts_admission(Some(later),a,true));
        assert!(!HudReadStamp::accepts_admission(Some(HudReadStamp{epoch:4,..a}),later,true));
    }
    #[test]
    fn hud_carry_requires_every_real_gate_and_does_not_change_map_action_coherence(){
        for bits in 0..16{
            let gate=HudCarryGate{local_lease:bits&1!=0,modal_clear:bits&2!=0,actual_row:bits&4!=0,confirmed:bits&8!=0};
            assert_eq!(gate.admits(),bits==15);
        }
        let m=NativeMapFrame{hud_carry_current:true,..default()};
        assert!(!m.coherent_before_tick);assert!(!m.decision.open&&!m.decision.block_local_input);
    }
    #[test]
    fn hud_camera_targets_real_view_without_requiring_intermediate_activity_bits(){
        let current=HudCameraWitness{exists:true,fieldbook:true,target:true,pose:true,pre_active:false,pre_world_layer:false};
        assert!(current.presentation_target_current());
        assert!(HudCameraWitness{pre_active:true,pre_world_layer:true,..current}.presentation_target_current());
        assert!(!HudCameraWitness{exists:false,..current}.presentation_target_current());
        assert!(!HudCameraWitness{target:false,..current}.presentation_target_current());
        assert!(!HudCameraWitness{pose:false,..current}.presentation_target_current());
        assert!(!HudCameraWitness{fieldbook:false,..current}.presentation_target_current());
    }
    #[test]
    fn pending_intent_never_carries_over_another_world_or_binding(){
        let world=replica::WorldIdentity{epoch:3,profile:7};
        let p=GuestMapPending{world,session:11,expires:Instant::now()+GUEST_MAP_WAIT};
        assert!(p.matches(Some((world,11))));assert!(!p.matches(Some((world,12))));
        assert!(!p.matches(Some((replica::WorldIdentity{epoch:4,..world},11))));
        assert!(!p.matches(None));
    }
}
