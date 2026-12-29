//! E265 native approved HUD and map input adapter. Presentation only: one
//! fieldbook, one camera, one session authority, one existing map controller.
use super::*;
use cozy_hud::{FieldHudContentSet, FieldHudPlugin, HudArt, HudSnapshot, HudViewport, NoticeView};
use global_map_adapter::MapPlayerPose;
use global_map_controller::{GlobalMapController, MapCaptureAction, MapConfirmedRead, MapControlDecision, MapInputFrame};
use global_map_ui::GlobalMapUi;
use global_pad_input::{NativePadFrame,NativePadInput,DEFAULT_FOREST_PAD_DEADZONE};
use std::hash::{Hash,Hasher};

#[derive(Resource,Default)]
pub(super) struct NativeMapFrame {
    decision:MapControlDecision,
    // The complete previous propagated scene, before the sole movement tick.
    // HUD then reads the actual new receipt/pose, not a second local prediction.
    coherent_before_tick:bool,
    accepted_pad:Option<Entity>,
    pad:Option<NativePadFrame>,
    fleet_context:bool,
    fleet_garage:bool,
}
impl NativeMapFrame {
    pub(super) fn blocks_input(&self)->bool {self.decision.block_local_input}
    pub(super) fn filter(&self,input:RuntimeInput)->RuntimeInput {self.decision.filter_runtime_input(input)}
    pub(super) fn gameplay_pad(&self)->Option<NativePadFrame>{self.pad}
    pub(super) fn accepted_pad(&self)->Option<Entity>{self.accepted_pad}
}
#[derive(Resource)]
struct MapSetupFailure(String);

pub(super) fn install(app:&mut App) {
    app.add_plugins(FieldHudPlugin)
        .init_resource::<GlobalMapController>()
        .init_resource::<NativeMapFrame>()
        .init_resource::<NativePadInput>()
        .add_systems(PostStartup,setup_map)
        // Central consumed native key edges are cleared after actual input
        // collection and before the existing fieldbook's Escape/Update pass.
        .add_systems(PreUpdate,map_tick.after(bevy::input::InputSystems).after(native_book::book_intents))
        .add_systems(Update,hud_snapshot.after(native_book::book_sync).after(sync_snow)
            .after(native_visuals::NativeWeatherReady).before(FieldHudContentSet));
}
fn setup_map(world:&mut World) {
    match GlobalMapUi::spawn(world) {
        Ok(mut ui)=>{ui.set_close_hint(Some("M / Esc | Gamepad: D-Pad Up / East".into()));world.insert_resource(ui);}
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
    if let Some(mut pad)=world.get_resource_mut::<NativePadInput>() {pad.reset();}
    if let Some(mut hud)=world.get_resource_mut::<HudSnapshot>() {*hud=HudSnapshot::default();}
}
fn coherent(world:&World,play:&NativeSessionPlay)->bool {
    let (Some(pilot),Some(view),Some(stream))=(world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalStreamRender>()) else{return false};
    let stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    stamp.is_some() && stamp==play.object_stamp && play.bridge.guest_session()==play.object_guest_session
        && play.object_scene_frame==Some(pilot.frame) && view.center.is_some() && stream.observers_ready()
        && play.history_ready && play.snow_ready && !play.fatal_visual && play.bridge.fault().is_none()
        && play.bridge.surface().is_some()
        && (world.get_resource::<native_fleet::NativeFleetFrame>().zip(world.get_resource::<fleet::Fleet>())
            .is_some_and(|(gate,f)|gate.is_active(play)&&gate.owns_seat(play,f))
            ||play.controls.hud(&play.bridge).ok().is_some_and(|h|h.confirmed_local_pose.is_some()))
}
fn read_for_map(play:&NativeSessionPlay,ready:bool)->Option<MapConfirmedRead<'_>> {
    // Guest story is not yet a validated wire feature. Do not construct a
    // 'default' authority or feed its predicted movement to this map.
    if !ready||play.bridge.role()==SessionRole::Guest {return None;}
    let surface=play.bridge.surface()?;
    let story=play.bridge.story()?;
    let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    let pose=MapPlayerPose::new(DVec3::from_array(body.foot_body),DVec3::from_array(body.heading)).ok()?;
    Some(MapConfirmedRead::Host {surface,story,pose})
}
fn map_tick(world:&mut World) {
    world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=false;
    let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();
    let (focused,viewport)=windows.single(world).ok().map_or((false,Vec2::ZERO),|w|(w.focused,Vec2::new(w.width(),w.height())));
    let mut menu=!world.resource::<cozy_menu::FieldState>().is_hidden();
    let captured=world.resource::<Pilot>().captured;
    let (active,ready,shop,has_adapter,guest)=world.get_resource::<NativeSessionPlay>().map_or((false,false,false,false,false),|play|
        (true,coherent(world,play),play.shop,play.map_adapter.is_some(),play.bridge.role()==SessionRole::Guest));
    let (fleet_context,fleet_garage)=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<native_fleet::NativeFleetFrame>())
        .zip(world.get_resource::<fleet::Fleet>()).map_or((false,false),|((play,gate),fleet)|{
            let garage=gate.is_active(play)&&fleet.garage_open();(gate.owns_seat(play,fleet)||garage,garage)
        });
    let keys=world.resource::<ButtonInput<KeyCode>>();
    let key_map=keys.just_pressed(KeyCode::KeyM);
    let key_escape=keys.just_pressed(KeyCode::Escape);
    // Leave the actual physical Escape edge for the open Fleet garage.
    // The existing menu observer must not queue a simultaneous Pause.
    if key_escape&&fleet_garage&&!menu {world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=true;}
    let prior=world.resource::<NativeMapFrame>();
    let fleet_transition=prior.fleet_context!=fleet_context||prior.fleet_garage!=fleet_garage;
    let previous_rearm=world.resource::<NativeMapFrame>().decision.block_heat_until_release;
    let was_open=world.get_resource::<GlobalMapUi>().is_some_and(|ui|ui.is_open());
    let dt_s=world.resource::<Time>().delta_secs();
    // Exactly one real neutral-gated local pad sample. While a map owns focus
    // it can consume only its own exit edges, never motion/heat or a purchase.
    let (pad,accepted_pad,pad_heat)=world.resource_scope(|world,mut owner:Mut<NativePadInput>| {
        let mut pads=world.query::<(Entity,&Gamepad)>();
        if fleet_transition {owner.disarm();}
        let sampled=if fleet_context {
            owner.sample_fleet(pads.iter(world),focused,ready,menu||shop,f64::from(dt_s),DEFAULT_FOREST_PAD_DEADZONE)
        }else if was_open&&!menu&&!shop {
            owner.sample_map_navigation(pads.iter(world),focused,ready,f64::from(dt_s),DEFAULT_FOREST_PAD_DEADZONE)
        }else{
            owner.sample(pads.iter(world),focused,ready,menu||shop,f64::from(dt_s),DEFAULT_FOREST_PAD_DEADZONE)
        };
        let accepted=sampled.as_ref().and_then(|_|owner.accepted_entity());
        let heat=accepted.and_then(|e|pads.get(world,e).ok()).is_some_and(|(_,p)|p.pressed(GamepadButton::RightTrigger2));
        (sampled,accepted,heat)
    });
    let pad_pause=!fleet_context&&!was_open&&pad.is_some_and(|p|p.pause);
    if pad_pause&&native_book::pad_modal(world,true,false) {
        menu=true;
        // Same Pause request cannot also trigger fieldbook Escape/Resume.
        if key_escape {world.resource_mut::<ButtonInput<KeyCode>>().clear_just_pressed(KeyCode::Escape);}
    }
    let input=MapInputFrame {toggle_pressed:(!pad_pause&&key_map)||(!pad_pause&&pad.is_some_and(|p|p.open_map)),
        escape_pressed:(!pad_pause&&key_escape)||(was_open&&pad.is_some_and(|p|p.back)),
        focused,captured,competing_modal:menu||shop,fleet_owns_toggle:fleet_context,allow_map:active,
        heat_held:pad_heat||world.resource::<ButtonInput<MouseButton>>().pressed(MouseButton::Left)};
    let mut decision=if has_adapter&&world.contains_resource::<GlobalMapUi>() {
        world.resource_scope(|world,mut controller:Mut<GlobalMapController>| {
            world.resource_scope(|world,mut ui:Mut<GlobalMapUi>| {
                world.resource_scope(|world,play:Mut<NativeSessionPlay>| {
                    let adapter=play.map_adapter.as_ref().expect("existing read-only map adapter");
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
            d.error=Some(if guest {"Karte: bestaetigte Gast-Story noch nicht verfuegbar.".into()}
                else if let Some(e)=world.get_resource::<MapSetupFailure>() {format!("Karte: {}",e.0)}
                else {"Karte: bestaetigte Kartendaten nicht verfuegbar.".into()});
        }
        d
    };
    // Preserve a prior denied-open trigger latch until the same physical
    // button is released, even if an adapter becomes available meanwhile.
    decision.block_heat_until_release|=input.heat_held&&previous_rearm;
    release_or_restore(world,decision.capture,focused);
    if decision.open!=was_open||decision.consumed_toggle||decision.consumed_escape||decision.capture==MapCaptureAction::Release {
        world.resource_mut::<NativePadInput>().disarm();
    }
    if decision.consumed_toggle||decision.consumed_escape {
        let mut keys=world.resource_mut::<ButtonInput<KeyCode>>();
        if decision.consumed_toggle {keys.clear_just_pressed(KeyCode::KeyM);}
        if decision.consumed_escape {keys.clear_just_pressed(KeyCode::Escape);}
    }
    if let Some(error)=decision.error.as_ref() {
        if decision.consumed_toggle||decision.consumed_escape {native_audio::menu_cue(world,global_session_audio::MenuCue::Reject);}
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>() {play.status=error.clone();}
    } else if decision.open&&!was_open {
        native_audio::menu_cue(world,global_session_audio::MenuCue::Activate);
    } else if was_open&&!decision.open&&(decision.consumed_toggle||decision.consumed_escape) {
        native_audio::menu_cue(world,global_session_audio::MenuCue::Back);
    }
    let pad_shop=!fleet_context&&!was_open&&!pad_pause&&!key_escape&&!key_map&&pad.is_some_and(|p|p.open_shop);
    if pad_shop&&!decision.open&&!decision.block_local_input&&native_book::pad_modal(world,false,true) {menu=true;}
    let gameplay=!fleet_context&&!was_open&&!menu&&!decision.open&&!decision.block_local_input;
    let accepted_pad=accepted_pad.filter(|_|(fleet_context&&!menu&&!decision.open)||gameplay&&pad.is_some_and(|p|!p.pause&&!p.open_map&&!p.open_shop));
    let pad=pad.filter(|p|gameplay&&!p.pause&&!p.open_map&&!p.open_shop);
    *world.resource_mut::<NativeMapFrame>()=NativeMapFrame {decision,coherent_before_tick:ready,pad,accepted_pad,fleet_context,fleet_garage};
}
/// One persistent existing Cozy notice; use only the actual E264 field
/// classification. The partial-roof label must not persist on the smoothed
/// optical/audio tail after leaving the real roof. Unknown is not outdoors.
fn severe_weather_notice(frame:&global_weather::WeatherHudFrame)->Option<NoticeView> {
    use global_weather::WeatherNotice;
    let cover=match frame.confirmed_cover {
        None=>3,
        Some(v) if !v.is_finite()||!(0. ..=1.).contains(&v)=>return None,
        Some(v) if frame.in_shelter&&v>=0.95=>2,
        Some(v) if v>0.=>1,
        Some(_)=>0,
    };
    let (kind,text)=match (frame.notice,cover) {
        (WeatherNotice::FrontApproaching,3)=>(1,"Schneefront: Schutz unklar"),
        (WeatherNotice::FrontApproaching,2)=>(1,"Schneefront naht: geschuetzt"),
        (WeatherNotice::FrontApproaching,1)=>(1,"Schneefront naht: Teilschutz"),
        (WeatherNotice::FrontApproaching,_)=>(1,"Schneefront naht! Schutz suchen"),
        (WeatherNotice::Blizzard,3)=>(2,"Blizzard: Schutzstatus unklar"),
        (WeatherNotice::Blizzard,2)=>(2,"Blizzard: geschuetzt"),
        (WeatherNotice::Blizzard,1)=>(2,"Blizzard: Teilschutz"),
        (WeatherNotice::Blizzard,_)=>(2,"Blizzard! Schutz suchen"),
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
    mut hud:ResMut<HudSnapshot>,mut viewport:ResMut<HudViewport>,fleet:Option<Res<fleet::Fleet>>,
    weather:Option<Res<native_visuals::NativeVisualSession>>,
) {
    let size=Vec2::new(window.width(),window.height());
    if viewport.0!=size {viewport.0=size;}
    let next=if let Some(play)=play.as_deref().filter(|p|fleet.as_ref().is_none_or(|f|!f.seated()&&!f.garage_open())&&state.is_hidden()&&!map.decision.open
        && !map.decision.block_local_input && map.coherent_before_tick && p.history_ready && p.snow_ready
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
                    weather.as_deref()?.current_weather(stamp.phase_tick)).and_then(|frame|severe_weather_notice(&frame.hud))).flatten();
                // Fatal/connection state stays authoritative; a persistent
                // ordinary untyped status (e.g. confirmed gas discovery)
                // must not permanently mask a real active severe warning.
                let notice=if let Some(notice)=severe {Some(notice)}
                else if !play.status.is_empty() {
                    let mut hash=std::collections::hash_map::DefaultHasher::new();play.status.hash(&mut hash);
                    Some(NoticeView {id:hash.finish(),text:play.status.clone()})
                } else if guest {
                    // Confirmed guest area is a truthful notice, not an invented
                    // balance or a forged story meter; absent data stays absent.
                    read.confirmed_area_m2.map(|area|NoticeView {id:2,text:format!("Gast: {area:.2} m2 bestaetigt")})
                } else {Some(NoticeView {id:1,text:"B: Werkbank | M: Karte | Esc: Pause".into()})};
                global_cozy_hud::snapshot(global_cozy_hud::GlobalHudRead {
                    active:true,vehicle_mode:false,economy:play.bridge.economy(),selected_tool:None,
                    story:play.bridge.story_hud(direction),surface:play.bridge.surface(),layout:&view.layout,
                    direction,scan_direction:None, // exact canonical frost beneath confirmed foot, not an unconfirmed ray
                    reticle:window.focused&&pilot.captured,reduced_motion:state.quiet,notice,
                })
            }
        }else{HudSnapshot::default()}
    }else{HudSnapshot::default()};
    if *hud!=next {*hud=next;}
}
