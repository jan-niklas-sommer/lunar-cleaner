//! E293 one fieldbook presentation. Only typed offers/readbacks supplied by
//! the actual display, graphics and input owners. Drafts are not preferences.
use super::*;
use super::display_contract::{DisplayCommand,DisplayMode,DisplayReadback,DisplayResolution,DisplaySettings,FrameCap,SyncMode};
use crate::control_settings::{BindingDevice,CaptureOutcome,ControlAction,ControlCommand,ControlContext,ControlSettings,InputMethod,MIN_LOOK_SENSITIVITY,MAX_LOOK_SENSITIVITY,MIN_PAD_DEADZONE,MAX_PAD_DEADZONE};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum SettingsAction {
    Display,Graphics,GraphicsDetails,Accessibility,Controls,Mouse,Pad,
    Bindings(BindingDevice),DisplayMode,DisplayMonitor,DisplayResolution,DisplaySync,DisplayCap,CapStep(bool),CapSet(FrameCap),
    DisplayApply,DisplayConfirm,DisplayCancel,DismissPreferenceNotice,
    Preset(ForestGraphicsLevel),Detail(ForestGraphicsDetail),
    InputMethod,MouseSensitivity(bool),InvertY,PadDeadzone(bool),PadLook(bool),SwapSticks,
    BindingPage(bool),Capture(ControlAction),CancelCapture,ResetControls,
}
#[derive(Default)]
pub(super) struct SettingsState {
    pub(super) display_draft:Option<DisplaySettings>,
    display_shape:Option<DisplayReadback>,
    control_shape:Option<ControlSettings>,
    details_shape:Option<ForestGraphicsDetails>,
    device:Option<BindingDevice>,
    page:usize,
}
fn signature(read:&DisplayReadback)->DisplayReadback{
    let mut r=read.clone();
    r.measured_fps=None;
    if let Some(p)=r.pending.as_mut(){p.seconds_remaining=0;}
    r
}
/// Only structural changes rebuild the existing paper. A timer or measured
/// FPS updates one text node in place, keeping mouse/controller focus.
pub(super) fn changed(state:&mut FieldState,display:Option<&DisplayReadback>,control:Option<&ControlSettings>,details:Option<ForestGraphicsDetails>)->bool{
    let s=&mut state.e293;
    let old=s.display_shape.as_ref();
    let display_change=match (old,display){
        (None,None)=>false,
        (Some(a),Some(b))=>a.current!=b.current||a.monitors!=b.monitors||a.confirmed!=b.confirmed
            ||a.status!=b.status||a.supported_sync_modes!=b.supported_sync_modes||a.frame_caps!=b.frame_caps||a.adjustable_frame_cap!=b.adjustable_frame_cap||a.effective_vsync!=b.effective_vsync
            ||a.pending.as_ref().map(|p|(&p.requested,p.can_confirm))!=b.pending.as_ref().map(|p|(&p.requested,p.can_confirm)),
        _=>true,
    };
    let controls_change=s.control_shape.as_ref()!=control;
    let details_change=s.details_shape!=details;
    if state.page==Page::Display {
        if let Some(r)=display{
            let current_changed=old.is_none_or(|o|o.current!=r.current||o.confirmed!=r.confirmed||o.pending.is_some()!=r.pending.is_some());
            if current_changed||s.display_draft.as_ref().is_none_or(|v|!r.supports(v)){
                s.display_draft=r.pending.as_ref().map(|p|p.requested.clone()).or_else(||r.current.clone()).or_else(||r.confirmed.clone());
            }
        }else{s.display_draft=None;}
    }
    let presence_change=s.display_shape.is_some()!=display.is_some()||s.control_shape.is_some()!=control.is_some()||s.details_shape.is_some()!=details.is_some();
    if display_change{s.display_shape=display.map(signature);}
    if controls_change{s.control_shape=control.cloned();}
    if details_change{s.details_shape=details;}
    match state.page {
        Page::Settings=>presence_change,
        Page::Display=>display_change,
        Page::Graphics|Page::GraphicsDetails=>details_change,
        Page::Controls|Page::ControlMouse|Page::ControlPad|Page::Bindings=>controls_change,
        _=>false,
    }
}
pub(super) fn is_page(page:Page)->bool{matches!(page,Page::Settings|Page::Display|Page::Graphics|Page::GraphicsDetails|Page::Audio|Page::Accessibility|Page::Controls|Page::ControlMouse|Page::ControlPad|Page::Bindings)}
pub(super) fn back_allowed(state:&FieldState,display:Option<&DisplayReadback>,controls:Option<&ControlSettings>,out:&mut MessageWriter<ForestBookIntent>)->bool{
    if state.page==Page::Display&&display.is_some_and(|r|r.pending.is_some()){
        out.write(ForestBookIntent::Display(DisplayCommand::Cancel));return false;
    }
    if state.page==Page::Bindings&&controls.is_some_and(|r|r.capture().is_some()){
        out.write(ForestBookIntent::Controls(ControlCommand::CancelCapture));return false;
    }
    if state.page==Page::Bindings&&controls.is_some_and(|r|r.blocked()){return false;}
    true
}
fn action_key(a:SettingsAction)->Action{Action::Setting(a)}
fn choose<T:Copy+PartialEq>(values:&[T],current:T)->Option<T>{
    if values.is_empty(){return None;}
    Some(values[values.iter().position(|v|*v==current).map_or(0,|i|(i+1)%values.len())])
}
fn resolution_of(s:&DisplaySettings)->DisplayResolution{DisplayResolution{width:s.width,height:s.height,refresh_millihertz:s.refresh_millihertz,bit_depth:s.bit_depth}}
fn resolutions(read:&DisplayReadback,seed:&DisplaySettings)->Vec<DisplaySettings>{
    let Some(m)=read.monitors.iter().find(|m|m.index==seed.monitor_index&&m.key==seed.monitor_key)else{return vec![];};
    let opts=match seed.mode{
        DisplayMode::Windowed=>m.windowed_modes.clone(),
        DisplayMode::Exclusive=>m.exclusive_modes.clone(),
        DisplayMode::Borderless=>vec![DisplayResolution{width:m.width,height:m.height,refresh_millihertz:None,bit_depth:None}],
    };
    let mut result=Vec::new();
    for r in opts {
        let v=DisplaySettings{width:r.width,height:r.height,refresh_millihertz:r.refresh_millihertz,bit_depth:r.bit_depth,..seed.clone()};
        if read.supports(&v)&&!result.contains(&v){result.push(v);}
    }
    if read.supports(seed)&&!result.contains(seed){result.push(seed.clone());}
    result
}
fn fit_resolution(read:&DisplayReadback,seed:&DisplaySettings)->Option<DisplaySettings>{
    if read.supports(seed){return Some(seed.clone());}
    resolutions(read,seed).into_iter().min_by_key(|r|r.width.abs_diff(seed.width)as u64+r.height.abs_diff(seed.height)as u64)
}
fn next_display(read:&DisplayReadback,seed:&DisplaySettings,a:SettingsAction)->Option<DisplaySettings>{
    match a {
        SettingsAction::DisplayMode=>{
            let modes=[DisplayMode::Windowed,DisplayMode::Borderless,DisplayMode::Exclusive];
            let i=modes.iter().position(|v|*v==seed.mode)?;
            (1..=modes.len()).find_map(|offset|{
                let mut v=seed.clone();v.mode=modes[(i+offset)%modes.len()];
                if v.mode!=DisplayMode::Exclusive{v.refresh_millihertz=None;v.bit_depth=None;}
                fit_resolution(read,&v).filter(|v|*v!=*seed)
            })
        }
        SettingsAction::DisplayMonitor=>{
            let i=read.monitors.iter().position(|m|m.key==seed.monitor_key&&m.index==seed.monitor_index)?;
            (1..=read.monitors.len()).find_map(|offset|{
                let m=&read.monitors[(i+offset)%read.monitors.len()];
                let v=DisplaySettings{monitor_index:m.index,monitor_key:m.key.clone(),..seed.clone()};
                fit_resolution(read,&v).filter(|v|*v!=*seed)
            })
        }
        SettingsAction::DisplayResolution=>{
            let modes=resolutions(read,seed);let i=modes.iter().position(|m|m==seed)?;
            modes.get((i+1)%modes.len()).filter(|v|*v!=seed).cloned()
        }
        SettingsAction::DisplaySync=>{
            let v=DisplaySettings{sync:choose(&read.supported_sync_modes,seed.sync)?,..seed.clone()};
            (read.supports(&v)&&v!=*seed).then_some(v)
        }
        SettingsAction::DisplayCap|SettingsAction::CapStep(_)|SettingsAction::CapSet(_)=>{
            let frame_cap=match a{
                SettingsAction::CapStep(raise) if read.adjustable_frame_cap=>{
                    let value=seed.frame_cap.fps().map(|n|n as u16);
                    FrameCap::from_fps(match (value,raise){
                        (None,_)=>FrameCap::MIN,(Some(n),true)=>n.saturating_add(1).min(FrameCap::MAX),
                        (Some(n),false)=>n.saturating_sub(1).max(FrameCap::MIN),
                    })?
                }
                SettingsAction::CapSet(cap)=>cap,
                SettingsAction::DisplayCap=>choose(&read.frame_caps,seed.frame_cap)?,
                _=>return None,
            };
            let v=DisplaySettings{frame_cap,..seed.clone()};
            (read.supports(&v)&&v!=*seed).then_some(v)
        }
        _=>None,
    }
}
fn display_mode(m:DisplayMode,l:Language)->&'static str{match m{
    DisplayMode::Windowed=>l.text("Fenster","Windowed"),DisplayMode::Borderless=>l.text("Randlos","Borderless"),DisplayMode::Exclusive=>l.text("Exklusiv","Exclusive"),
}}
fn sync(s:SyncMode,l:Language)->&'static str{match s{SyncMode::Vsync=>l.text("Ein","On"),SyncMode::AutoNoVsync=>l.text("Aus bevorzugt","Off preferred")}}
fn cap(c:FrameCap,l:Language)->String{c.fps().map_or_else(||l.text("Unbegrenzt","Unlimited").to_owned(),|v|format!("{v} FPS"))}
fn resolution(s:&DisplaySettings)->String{
    let r=resolution_of(s);
    if let Some(hz)=r.refresh_millihertz{format!("{} x {} @ {:.1} Hz",r.width,r.height,hz as f64/1000.)}
    else{format!("{} x {}",r.width,r.height)}
}
fn display_notice(read:Option<&DisplayReadback>,locale:Language)->String{
    let Some(r)=read else{return locale.text("Anzeige derzeit nicht verfuegbar.","Display controls unavailable.").into();};
    // Two short lines above the first control, including when a previous
    // "confirmed" notice is present. FPS is app cadence, never scan-out.
    let cadence=r.measured_fps.filter(|v|v.is_finite()&&*v>=0.).map(|v|format!("App: {v:.0} FPS")).unwrap_or_else(||"App: -- FPS".into());
    let present=match (r.current.as_ref().map(|s|s.sync),r.effective_vsync){
        (_,Some(true))=>locale.text("VSync: ein","VSync: on"),(_,Some(false))=>locale.text("VSync: aus","VSync: off"),
        (Some(SyncMode::AutoNoVsync),None)=>locale.text("Aus angefragt; Treiber kann VSync erzwingen","Off requested; driver may enforce VSync"),
        _=>locale.text("VSync: unbekannt","VSync: unknown"),
    };
    let next=if let Some(p)=r.pending.as_ref(){format!("{} {} s",locale.text("Rueckfall in","Reverts in"),p.seconds_remaining)}
        else if let Some(status)=r.status.as_ref().filter(|s|!s.is_empty()){status.chars().take(53).collect()}
        else{locale.text("Anwenden testet die Auswahl.","Apply to test your selection.").into()};
    format!("{cadence} | {present}\n{next}")
}
#[derive(Component)]
pub(super) struct DisplayStatusText;
pub(super) fn update_display_status(mut state:ResMut<FieldState>,display:Option<Res<DisplayReadback>>,language:Option<Res<ForestBookLanguage>>,
    mut q:Query<(&mut Text,&mut TextFont),(With<DisplayStatusText>,Without<CapLabel>)>,
    pointer:Option<Res<ButtonInput<MouseButton>>>,tracks:Query<&bevy::ui::RelativeCursorPosition,With<CapTrack>>,
    mut thumbs:Query<(&mut Node,&mut Visibility),With<CapThumb>>,mut labels:Query<&mut Text,(With<CapLabel>,Without<DisplayStatusText>)>,
    mut dragging:Local<Option<FrameCap>>,windows:Query<&Window,With<PrimaryWindow>>,access:Option<Res<ForestBookAccess>>){
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    if state.hidden||state.page!=Page::Display||access.as_ref().is_some_and(|a|a.busy)||windows.single().is_ok_and(|w|!w.focused){
        *dragging=None;
        // A cancelled drag is presentation only. Restore its real draft
        // readback rather than leave a stale visual FPS target on refocus.
        if state.page==Page::Display {
            if let Some(draft)=state.e293.display_draft.as_ref(){
                for (mut thumb,mut visibility) in &mut thumbs {
                    let x=px(cap_thumb(draft.frame_cap));if thumb.left!=x{thumb.left=x;}
                    visibility.set_if_neq(cap_thumb_visibility(draft.frame_cap));
                }
                let actual=cap_label(draft.frame_cap,lang);
                for mut label in &mut labels{if label.0!=actual{label.0.clone_from(&actual);}}
            }
        }
        return;
    }
    if let (Some(read),Some(draft),Some(left),Ok(track))=(display.as_deref(),state.e293.display_draft.as_ref(),pointer.as_deref(),tracks.single()){
        if read.adjustable_frame_cap&&read.pending.is_none(){
            if left.just_pressed(MouseButton::Left)&&track.cursor_over(){*dragging=Some(draft.frame_cap);}
            if dragging.is_some(){
                if let Some(x)=track.normalized.map(|p|p.x).filter(|x|x.is_finite()){
                    *dragging=cap_at(x);
                }
                if let Some(preview)=*dragging{
                    for (mut thumb,mut visibility) in &mut thumbs{
                        let x=px(cap_thumb(preview));if thumb.left!=x{thumb.left=x;}
                        visibility.set_if_neq(cap_thumb_visibility(preview));
                    }
                    for mut label in &mut labels{let v=cap_label(preview,lang);if label.0!=v{label.0=v;}}
                    if left.just_released(MouseButton::Left){
                        if let Some(v)=next_display(read,draft,SettingsAction::CapSet(preview)){
                            state.e293.display_draft=Some(v);state.drawn=None;
                        }
                        *dragging=None;
                    }else if !left.pressed(MouseButton::Left){*dragging=None;}
                }
            }
        }else{*dragging=None;}
    }else{*dragging=None;}
    if dragging.is_none() {
        if let Some(draft)=state.e293.display_draft.as_ref(){
            let actual=cap_label(draft.frame_cap,lang);
            for (mut thumb,mut visibility) in &mut thumbs{
                let x=px(cap_thumb(draft.frame_cap));if thumb.left!=x{thumb.left=x;}
                visibility.set_if_neq(cap_thumb_visibility(draft.frame_cap));
            }
            for mut label in &mut labels{if label.0!=actual{label.0.clone_from(&actual);}}
        }
    }
    // Never let an old preference/error notice replace the actual present
    // mode readback or a live timed Apply/Keep/Cancel transaction.
    let value=display_notice(display.as_deref(),lang);
    for (mut text,mut font) in &mut q{
        if text.0!=value{text.0.clone_from(&value);}
        let size=bevy::text::FontSize::Px(16.);
        if font.font_size!=size{font.font_size=size;}
    }
}
#[derive(Component)]pub(super) struct PreferenceFooter;
#[derive(Component)]pub(super) struct PreferenceText;
#[derive(Component)]pub(super) struct PreferenceDismiss;
pub(super) fn persistence_footer(c:&mut Commands,p:Entity,a:&Art,lang:Language){
    let footer=c.spawn((ChildOf(p),PreferenceFooter,Pickable::IGNORE,Visibility::Hidden,pos(74.,647.,442.,48.))).id();
    let label=text(c,footer,a,"",4.,0.,351.,15.,false,RUST);
    c.entity(label).insert(PreferenceText);
    let ok=c.spawn((ChildOf(footer),PreferenceDismiss,Button,InteractionDisabled,
        Action::Setting(SettingsAction::DismissPreferenceNotice),Hovered::default(),BrandedAction,
        a.button(brand::Tone::Secondary,brand::State::Disabled),
        pos(361.,2.,77.,43.),Name::new(lang.text("Hinweis bestätigen","Dismiss notice")))).id();
    text(c,ok,a,"OK",24.,8.,45.,21.,true,brand::MUTED);
    let ring=image(c,ok,a,"alw-focus",-4.,-4.,85.,51.);
    c.entity(ring).insert((Ring(ok),FocusVisual::default(),Visibility::Hidden));
}
pub(super) fn update_persistence_notice(mut c:Commands,state:Res<FieldState>,display:Option<Res<DisplayReadback>>,
    control:Option<Res<ControlSettings>>,mut footers:Query<&mut Visibility,With<PreferenceFooter>>,
    mut labels:Query<&mut Text,With<PreferenceText>>,buttons:Query<(Entity,Has<InteractionDisabled>),With<PreferenceDismiss>>){
    let notice=state.settings_notice.as_deref().or_else(||(state.page==Page::Display&&!state.notice.is_empty()).then_some(state.notice.as_str()));
    let visible=!state.hidden&&is_page(state.page)&&notice.is_some();
    for mut vis in &mut footers{vis.set_if_neq(if visible{Visibility::Inherited}else{Visibility::Hidden});}
    let enabled=visible&&!display.as_ref().is_some_and(|r|r.pending.is_some())
        &&!control.as_ref().is_some_and(|r|r.blocked());
    for (entity,disabled) in &buttons{
        if enabled&&disabled{c.entity(entity).remove::<InteractionDisabled>().insert(TabIndex(101));}
        else if !enabled&&!disabled{c.entity(entity).insert(InteractionDisabled).remove::<TabIndex>();}
    }
    if let Some(notice)=notice{
        let mut line=notice.chars().take(110).collect::<String>();
        if notice.chars().count()>110{line.push_str("...");}
        for mut label in &mut labels{if label.0!=line{label.0.clone_from(&line);}}
    }
}
// Original enamel category illustrations, each backed by its actual
// navigation action. They do not substitute for an accessible text label.
fn setting_icon(key:Action)->&'static str {
    match key {
        Action::Audio|Action::MasterVolume=>"alw-setting-audio",
        Action::Quiet|Action::Language|Action::VisorFrost=>"alw-setting-comfort",
        Action::Setting(a)=>match a {
            SettingsAction::Display|SettingsAction::DisplayMode|SettingsAction::DisplayMonitor
            |SettingsAction::DisplayResolution|SettingsAction::DisplaySync|SettingsAction::DisplayCap
            |SettingsAction::CapStep(_)|SettingsAction::CapSet(_)|SettingsAction::DisplayApply
            |SettingsAction::DisplayConfirm=>"alw-setting-display",
            SettingsAction::Graphics|SettingsAction::GraphicsDetails|SettingsAction::Preset(_)
            |SettingsAction::Detail(_)=>"alw-setting-graphics",
            SettingsAction::Accessibility=>"alw-setting-comfort",
            SettingsAction::Mouse|SettingsAction::MouseSensitivity(_)|SettingsAction::InvertY=>"alw-setting-mouse",
            SettingsAction::Pad|SettingsAction::PadDeadzone(_)|SettingsAction::PadLook(_)
            |SettingsAction::SwapSticks=>"alw-setting-pad",
            SettingsAction::Bindings(BindingDevice::KeyboardMouse)=>"alw-setting-keyboard",
            SettingsAction::Bindings(BindingDevice::Gamepad)=>"alw-setting-pad",
            SettingsAction::Capture(_)|SettingsAction::BindingPage(_)=>"alw-setting-bindings",
            SettingsAction::DisplayCancel|SettingsAction::CancelCapture|SettingsAction::ResetControls=>"alw-setting-restore",
            _=>"alw-setting-controls",
        },
        _=>"icon-settings",
    }
}
fn preset_selected(key:Action,selected:bool)->bool{
    selected&&matches!(key,Action::Setting(SettingsAction::Preset(_)))
}
fn row(c:&mut Commands,p:Entity,a:&Art,buttons:&mut Vec<(Action,Entity)>,key:Action,caption:&str,y:f32,height:f32,order:i32,enabled:bool,selected:bool){
    let e=action_sized(c,p,a,key,caption,setting_icon(key),y,selected,order,height);
    // Primary Apply/Keep actions are not selected settings. Only an actual
    // active graphics preset receives the independent selection cue.
    if preset_selected(key,selected){c.entity(e).insert(BrandedSelected);}
    if enabled{buttons.push((key,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
}
fn rows(c:&mut Commands,p:Entity,a:&Art,buttons:&mut Vec<(Action,Entity)>,entries:Vec<(Action,String,bool,bool)>){
    let height=if entries.len()>6{44.}else if entries.len()>5{49.}else{58.};
    let step=height+6.;
    for(i,(key,label,enabled,selected)) in entries.into_iter().enumerate(){row(c,p,a,buttons,key,&label,245.+i as f32*step,height,i as i32,enabled,selected);}
}
fn back_row(c:&mut Commands,p:Entity,a:&Art,buttons:&mut Vec<(Action,Entity)>,l:Language){
    buttons.push((Action::Back,action_sized(c,p,a,Action::Back,l.text("Zurueck","Back"),"icon-back",595.,false,100,47.)));
}
fn status_label(v:bool,l:Language)->&'static str{if v{l.text("Ein","On")}else{l.text("Aus","Off")}}
fn method(m:InputMethod,l:Language)->&'static str{match m{InputMethod::Auto=>l.text("Automatisch","Auto"),InputMethod::KeyboardMouse=>l.text("Tastatur/Maus","Keyboard/mouse"),InputMethod::Gamepad=>l.text("Controller","Controller")}}
fn context(c:ControlContext,l:Language)->&'static str{
    if c==ControlContext::Flight{return l.text("Flug","Flight");}
    if l==Language::En{c.label_en()}else{c.label()}
}
fn device(d:BindingDevice,l:Language)->&'static str{match d{BindingDevice::KeyboardMouse=>l.text("Tastatur","Keyboard"),BindingDevice::Gamepad=>l.text("Controller","Controller")}}
fn detail_read(settings:ForestGraphicsDetails,detail:ForestGraphicsDetail)->Option<bool>{match detail{
    ForestGraphicsDetail::Shadows=>Some(settings.shadows),ForestGraphicsDetail::DistanceFog=>Some(settings.distance_fog),
    ForestGraphicsDetail::Bloom=>Some(settings.bloom),ForestGraphicsDetail::Ssao=>settings.ssao,
}}
fn detail_name(detail:ForestGraphicsDetail,l:Language)->&'static str{match detail{
    ForestGraphicsDetail::Shadows=>l.text("Schatten","Shadows"),ForestGraphicsDetail::DistanceFog=>l.text("Nebel","Distance fog"),
    ForestGraphicsDetail::Bloom=>l.text("Lichtschein","Bloom"),ForestGraphicsDetail::Ssao=>"SSAO",
}}
fn binding_actions(d:BindingDevice)->Vec<ControlAction>{
    use ControlAction::*;
    ControlAction::ALL.into_iter().filter(|a|a.supports(d)||d==BindingDevice::Gamepad&&matches!(a,
        Forward|Backward|MoveLeft|MoveRight|FleetForward|FleetBackward|FleetLeft|FleetRight|FleetAimLeft|FleetAimRight|FleetAimUp|FleetAimDown)).collect()
}
fn action_label(a:ControlAction,lang:Language)->&'static str{if lang==Language::En{a.label_en()}else{a.label()}}
const BINDINGS_PER_PAGE:usize=4;
fn capture_notice(settings:&ControlSettings,lang:Language)->String{
    if let Some((action,d))=settings.capture(){
        return format!("{}: {} | {}",
            lang.text("Neue Belegung","New binding"),action_label(action,lang),device(d,lang));
    }
    if settings.blocked(){return lang.text("Alle Tasten loslassen.","Release all buttons.").into();}
    match settings.capture_outcome(){
        CaptureOutcome::Idle=>lang.text("Aktion waehlen und neue Taste druecken.","Choose an action and press a new button.").into(),
        CaptureOutcome::Waiting=>lang.text("Warte auf Eingabe.","Waiting for input.").into(),
        CaptureOutcome::Applied=>lang.text("Belegung gespeichert.","Binding accepted.").into(),
        CaptureOutcome::Cancelled=>lang.text("Abgebrochen.","Cancelled.").into(),
        CaptureOutcome::Rejected(reason)=>format!("{}: {}",lang.text("Nicht uebernommen","Not applied"),reason.chars().take(85).collect::<String>()),
    }
}
fn open(state:&mut FieldState,next:Page,via:Action){visit(state,next,via);}
/// Commands are exact snapshots from the current real read. Draft changes
/// never apply automatically; the existing native owner revalidates everything.
pub(super) fn activated(state:&mut FieldState,a:SettingsAction,display:Option<&DisplayReadback>,control:Option<&ControlSettings>,
    graphics:Option<&ForestBookSettings>,details:Option<ForestGraphicsDetails>,out:&mut MessageWriter<ForestBookIntent>){
    let key=action_key(a);
    if control.is_some_and(|r|r.blocked())&&state.page==Page::Bindings&&a!=SettingsAction::CancelCapture{return;}
    if display.is_some_and(|r|r.pending.is_some())&&state.page==Page::Display&&!matches!(a,SettingsAction::DisplayConfirm|SettingsAction::DisplayCancel){return;}
    match a {
        SettingsAction::DismissPreferenceNotice if is_page(state.page)=>{
            if state.settings_notice.take().is_none()&&state.page==Page::Display{state.notice.clear();}
        },
        SettingsAction::Display if state.page==Page::Settings&&display.is_some()=>{
            state.e293.display_draft=display.and_then(|r|r.current.clone().or_else(||r.confirmed.clone()));open(state,Page::Display,key);
        },
        SettingsAction::Graphics if state.page==Page::Settings&&graphics.is_some()=>open(state,Page::Graphics,key),
        SettingsAction::GraphicsDetails if state.page==Page::Graphics&&details.is_some()=>open(state,Page::GraphicsDetails,key),
        SettingsAction::Accessibility if state.page==Page::Settings=>open(state,Page::Accessibility,key),
        SettingsAction::Controls if state.page==Page::Settings&&control.is_some()=>open(state,Page::Controls,key),
        SettingsAction::Mouse if state.page==Page::Controls&&control.is_some()=>open(state,Page::ControlMouse,key),
        SettingsAction::Pad if state.page==Page::Controls&&control.is_some()=>open(state,Page::ControlPad,key),
        SettingsAction::Bindings(d) if state.page==Page::Controls&&control.is_some()=>{
            state.e293.device=Some(d);state.e293.page=0;open(state,Page::Bindings,key);
        },
        SettingsAction::DisplayMode|SettingsAction::DisplayMonitor|SettingsAction::DisplayResolution|SettingsAction::DisplaySync|SettingsAction::DisplayCap|SettingsAction::CapSet(_)|SettingsAction::CapStep(_) if state.page==Page::Display=>{
            if let Some(v)=display.zip(state.e293.display_draft.as_ref()).and_then(|(r,d)|next_display(r,d,a)){
                state.e293.display_draft=Some(v);state.restore=Some(key);state.drawn=None;
            }
        },
        SettingsAction::DisplayApply if state.page==Page::Display=>{
            if let Some((r,d))=display.zip(state.e293.display_draft.as_ref()).filter(|(r,d)|r.pending.is_none()&&r.supports(d)&&r.current.as_ref()!=Some(*d)){
                let _=r;out.write(ForestBookIntent::Display(DisplayCommand::Apply(d.clone())));
            }
        },
        SettingsAction::DisplayConfirm if state.page==Page::Display&&display.and_then(|r|r.pending.as_ref()).is_some_and(|p|p.can_confirm)=>{
            out.write(ForestBookIntent::Display(DisplayCommand::Confirm));
        },
        SettingsAction::DisplayCancel if state.page==Page::Display&&display.is_some_and(|r|r.pending.is_some())=>{
            out.write(ForestBookIntent::Display(DisplayCommand::Cancel));
        },
        SettingsAction::Preset(level) if state.page==Page::Graphics&&graphics.is_some_and(|s|s.graphics!=level)=>{
            out.write(ForestBookIntent::SetGraphics(level));state.restore=Some(key);
        },
        SettingsAction::Detail(detail) if state.page==Page::GraphicsDetails=>{
            if let Some(v)=details.and_then(|r|detail_read(r,detail)){out.write(ForestBookIntent::SetGraphicsDetail{detail,enabled:!v});state.restore=Some(key);}
        },
        SettingsAction::BindingPage(next) if state.page==Page::Bindings=>{
            if let Some(d)=state.e293.device{
                let n=binding_actions(d).len().div_ceil(BINDINGS_PER_PAGE).max(1);
                state.e293.page=if next{(state.e293.page+1)%n}else{(state.e293.page+n-1)%n};
                state.restore=Some(key);state.drawn=None;
            }
        },
        _=>{
            let Some(r)=control else{return;};
            let command=match a{
                SettingsAction::InputMethod if state.page==Page::Controls=>ControlCommand::SetInputMethod(choose(&[InputMethod::Auto,InputMethod::KeyboardMouse,InputMethod::Gamepad],r.input_method()).unwrap_or(InputMethod::Auto)),
                SettingsAction::MouseSensitivity(raise) if state.page==Page::ControlMouse=>ControlCommand::SetMouseSensitivity(step_mouse(r.mouse_sensitivity(),raise)),
                SettingsAction::InvertY if state.page==Page::ControlMouse=>ControlCommand::SetInvertY(!r.invert_y()),
                SettingsAction::PadDeadzone(raise) if state.page==Page::ControlPad=>ControlCommand::SetPadDeadzone(step_deadzone(r.pad_deadzone(),raise)),
                SettingsAction::PadLook(raise) if state.page==Page::ControlPad=>ControlCommand::SetPadLookSensitivity(step_pad(r.pad_look_sensitivity(),raise)),
                SettingsAction::SwapSticks if state.page==Page::ControlPad=>ControlCommand::SetSwapSticks(!r.swap_sticks()),
                SettingsAction::Capture(action) if state.page==Page::Bindings&&!r.blocked()&&state.e293.device.is_some_and(|d|action.supports(d))=>
                    ControlCommand::BeginCapture{action,device:state.e293.device.unwrap()},
                SettingsAction::CancelCapture if state.page==Page::Bindings&&r.capture().is_some()=>ControlCommand::CancelCapture,
                SettingsAction::ResetControls if state.page==Page::Controls&&!r.blocked()=>ControlCommand::Reset,
                _=>return,
            };
            out.write(ForestBookIntent::Controls(command));state.restore=Some(key);
        }
    }
}
fn stepped(value:f32,raise:bool,step:f32,min:f32,max:f32)->f32{
    (value+if raise{step}else{-step}).clamp(min,max)
}
// Bounds must be identical to the validated source schema.
fn step_mouse(v:f32,raise:bool)->f32{stepped(v,raise,0.10,MIN_LOOK_SENSITIVITY,MAX_LOOK_SENSITIVITY)}
fn step_pad(v:f32,raise:bool)->f32{stepped(v,raise,0.10,MIN_LOOK_SENSITIVITY,MAX_LOOK_SENSITIVITY)}
fn step_deadzone(v:f32,raise:bool)->f32{stepped(v,raise,0.02,MIN_PAD_DEADZONE,MAX_PAD_DEADZONE)}
fn adj(c:&mut Commands,p:Entity,a:&Art,buttons:&mut Vec<(Action,Entity)>,label:&str,val:String,y:f32,order:i32,lower:SettingsAction,raise:SettingsAction,lo:bool,hi:bool){
    text(c,p,a,label,83.,y+6.,202.,23.,true,INK);text(c,p,a,&val,286.,y+7.,83.,22.,true,SECONDARY);
    for(n,(v,enabled)) in [(lower,lo),(raise,hi)].into_iter().enumerate(){
        let key=action_key(v);let e=audio_adjust(c,p,a,key,label,374.+n as f32*72.,y,n==1,order+n as i32,enabled);
        if enabled{buttons.push((key,e));}
    }
}
// A draft-only rail. Its knob follows the pointer without rebuilding the
// book during a drag. Tab/activate and the native controller focus chain can
// choose every integer with +/- or jump directly to a named preset.
#[derive(Component)]pub(super) struct CapTrack;
#[derive(Component)]pub(super) struct CapThumb;
#[derive(Component)]pub(super) struct CapLabel;
const CAP_WIDTH:f32=424.;
const CAP_THUMB_WIDTH:f32=24.;
fn cap_at(x:f32)->Option<FrameCap>{
    if !x.is_finite(){return None;}
    FrameCap::from_fps(FrameCap::MIN+((x+0.5).clamp(0.,1.)*f32::from(FrameCap::MAX-FrameCap::MIN)).round() as u16)
}
fn cap_thumb(cap:FrameCap)->f32{
    let n=cap.fps().unwrap_or(FrameCap::MAX.into()) as f32;
    ((n-f32::from(FrameCap::MIN))/f32::from(FrameCap::MAX-FrameCap::MIN)).clamp(0.,1.)*(CAP_WIDTH-CAP_THUMB_WIDTH)
}
fn cap_thumb_visibility(v:FrameCap)->Visibility{
    if v.fps().is_some(){Visibility::Inherited}else{Visibility::Hidden}
}
fn cap_label(v:FrameCap,lang:Language)->String{format!("{}: {}",lang.text("FPS-Ziel","Target"),cap(v,lang))}
fn draw_cap(c:&mut Commands,p:Entity,a:&Art,buttons:&mut Vec<(Action,Entity)>,r:&DisplayReadback,d:&DisplaySettings,lang:Language){
    let label=text(c,p,a,&cap_label(d.frame_cap,lang),83.,405.,275.,22.,true,INK);
    c.entity(label).insert(CapLabel);
    // This is the real validated cap domain, not the current measured FPS.
    text(c,p,a,&format!("{}-{} FPS",FrameCap::MIN,FrameCap::MAX),83.,431.,264.,13.,false,SECONDARY);
    for (i,raise) in [false,true].into_iter().enumerate(){
        let act=SettingsAction::CapStep(raise);let key=action_key(act);
        let enabled=next_display(r,d,act).is_some();
        let e=audio_adjust(c,p,a,key,if raise{"FPS +1"}else{"FPS -1"},374.+72.*i as f32,398.,raise,4+i as i32,enabled);
        if enabled{buttons.push((key,e));}
    }
    let track=c.spawn((ChildOf(p),Name::new("FPS slider 30–360"),CapTrack,
        bevy::ui::RelativeCursorPosition::default(),pos(82.,448.,CAP_WIDTH,27.))).id();
    let rail=brand::material(brand::SurfaceKind::Track,brand::Tone::Secondary,brand::State::Normal);
    c.spawn((ChildOf(track),Pickable::IGNORE,rail.image(a.img("alw-fps-track").image),pos(0.,6.,CAP_WIDTH,16.)));
    let thumb=brand::material(brand::SurfaceKind::Thumb,brand::Tone::Primary,brand::State::Normal);
    c.spawn((ChildOf(track),Pickable::IGNORE,CapThumb,thumb.image(a.img("alw-fps-thumb").image),
        cap_thumb_visibility(d.frame_cap),
        pos(cap_thumb(d.frame_cap),1.,CAP_THUMB_WIDTH,25.)));
    for (i,&v) in r.frame_caps.iter().take(8).enumerate(){
        let key=action_key(SettingsAction::CapSet(v));
        let label=v.fps().map_or_else(||"∞".to_owned(),|n|n.to_string());
        let selected=v==d.frame_cap;
        let tone=if selected{brand::Tone::Primary}else{brand::Tone::Secondary};
        let state=if selected{brand::State::Selected}else{brand::State::Normal};
        let e=c.spawn((ChildOf(p),Button,key,Hovered::default(),TabIndex(6+i as i32),BrandedAction,
            Name::new(cap(v,lang)),a.button(tone,state),pos(74.+55.*i as f32,480.,54.,39.))).id();
        if selected{c.entity(e).insert((Primary,BrandedSelected));}
        // The current target already appears above the rail. A small
        // explicit pip marks the matching preset even without colour.
        let caption=if selected{format!("{label} •")}else{label};
        text(c,e,a,&caption,if selected{4.}else{10.},7.,49.,17.,true,brand::material(brand::SurfaceKind::Button,tone,state).ink);
        // The narrow neighbouring presets cannot host an 8px external ring.
        // Use the same focus art with a close fit; the selected pip remains.
        let ring=image(c,e,a,"alw-focus",-1.,-1.,56.,41.);
        c.entity(ring).insert((Ring(e),FocusVisual::default(),Visibility::Hidden));buttons.push((key,e));
    }
}
pub(super) fn draw(c:&mut Commands,p:Entity,a:&Art,s:&FieldState,lang:Language,
    display:Option<&DisplayReadback>,control:Option<&ControlSettings>,settings:Option<&ForestBookSettings>,
    details:Option<ForestGraphicsDetails>,audio:bool,language:bool,buttons:&mut Vec<(Action,Entity)>){
    let t=|de,en|lang.text(de,en);
    let item=|key:SettingsAction,label:&str,enabled:bool|(action_key(key),
        if enabled{label.to_owned()}else{format!("{label} · {}",t("Nicht verfügbar","Unavailable"))},enabled,false);
    match s.page {
        Page::Settings=>{
            rows(c,p,a,buttons,vec![
                item(SettingsAction::Display,t("Anzeige","Display"),display.is_some()),
                item(SettingsAction::Graphics,t("Grafik","Graphics"),settings.is_some()),
                (if audio{Action::Audio}else{Action::MasterVolume},if audio{t("Audio","Audio").into()}
                    else if let Some(r)=settings{format!("{}: {} %",t("Lautstaerke","Volume"),r.master_volume_percent)}
                    else{t("Audio","Audio").into()},audio||settings.is_some(),false),
                item(SettingsAction::Controls,t("Steuerung","Controls"),control.is_some()),
                item(SettingsAction::Accessibility,t("Sprache & Komfort","Language & comfort"),true),
            ]);
            back_row(c,p,a,buttons,lang);
        }
        Page::Display=>{
            if let Some((r,d))=display.zip(s.e293.display_draft.as_ref()){
                let pending=r.pending.as_ref();
                let monitor=r.monitors.iter().find(|m|m.index==d.monitor_index&&m.key==d.monitor_key).map_or(t("Nicht verfuegbar","Unavailable"),|m|m.name.as_str());
                let monitor=monitor.chars().take(20).collect::<String>();
                let draft_rows=[
                    (SettingsAction::DisplayMode,format!("{}: {}",if pending.is_some(){t("Modus im Test","Testing mode")}else{t("Modusentwurf","Draft mode")},display_mode(d.mode,lang))),
                    (SettingsAction::DisplayMonitor,format!("{}: {monitor}",t("Monitor","Monitor"))),
                    (SettingsAction::DisplayResolution,format!("{}: {}",t("Aufl.","Res."),resolution(d))),
                    (SettingsAction::DisplaySync,format!("VSync: {}",sync(d.sync,lang))),
                ];
                for (i,(key,label))in draft_rows.into_iter().enumerate(){
                    row(c,p,a,buttons,action_key(key),&label,237.+i as f32*40.,37.,i as i32,pending.is_none()&&next_display(r,d,key).is_some(),false);
                }
                if pending.is_none()&&r.adjustable_frame_cap{draw_cap(c,p,a,buttons,r,d,lang);}
                else if pending.is_none(){row(c,p,a,buttons,action_key(SettingsAction::DisplayCap),&cap_label(d.frame_cap,lang),410.,45.,4,next_display(r,d,SettingsAction::DisplayCap).is_some(),false);}
                if let Some(pending)=pending{
                    row(c,p,a,buttons,action_key(SettingsAction::DisplayConfirm),
                        if pending.can_confirm{t("Behalten","Keep settings")}else{t("Anzeige wird geprüft","Checking display")},
                        493.,49.,5,pending.can_confirm,true);
                    row(c,p,a,buttons,action_key(SettingsAction::DisplayCancel),t("Zurücksetzen","Revert"),548.,49.,6,true,false);
                }else{
                    let supported=r.supports(d);
                    let changed=r.current.as_ref()!=Some(d);
                    let apply=if !supported{t("Auswahl nicht verfügbar","Unsupported draft")}else if !changed{t("Keine Änderung","No changes")}else{t("Anwenden","Apply")};
                    row(c,p,a,buttons,action_key(SettingsAction::DisplayApply),apply,534.,48.,15,supported&&changed,true);
                    back_row(c,p,a,buttons,lang);
                }
            }else{
                text(c,p,a,t("Aktuelle Anzeige wird ermittelt.","Reading current display."),83.,300.,430.,22.,false,SECONDARY);
                back_row(c,p,a,buttons,lang);
            }
        }
        Page::Graphics=>{
            if let Some(read)=settings{
                let entries=[ForestGraphicsLevel::Low,ForestGraphicsLevel::Balanced,ForestGraphicsLevel::High].into_iter().map(|level|
                    (action_key(SettingsAction::Preset(level)),if read.graphics==level{format!("{} | {}",level.label(lang),t("Aktiv","Active"))}else{level.label(lang).to_owned()},true,read.graphics==level))
                    .chain(std::iter::once(item(SettingsAction::GraphicsDetails,t("Grafikdetails","Graphics details"),details.is_some()))).collect();
                rows(c,p,a,buttons,entries);
            }
            back_row(c,p,a,buttons,lang);
        }
        Page::GraphicsDetails=>{
            if let Some(read)=details{
                let mut entries=Vec::new();
                for detail in [ForestGraphicsDetail::Shadows,ForestGraphicsDetail::DistanceFog,ForestGraphicsDetail::Bloom,ForestGraphicsDetail::Ssao]{
                    let value=detail_read(read,detail);
                    entries.push((action_key(SettingsAction::Detail(detail)),format!("{}: {}",detail_name(detail,lang),value.map_or(t("Nicht verfuegbar","Unavailable"),|v|status_label(v,lang))),value.is_some(),false));
                }
                if let Some(value)=settings.and_then(|r|r.visor_frost){entries.push((Action::VisorFrost,format!("{}: {}",t("Visierfrost","Visor frost"),status_label(value,lang)),true,false));}
                rows(c,p,a,buttons,entries);
            }
            back_row(c,p,a,buttons,lang);
        }
        Page::Accessibility=>{
            let mut entries=vec![(Action::Quiet,format!("{}: {}",t("Ruhige Bewegung","Reduced motion"),status_label(s.quiet,lang)),true,false)];
            if language{
                let selected_language=if lang==Language::De{"Deutsch"}else{"English"};
                entries.push((Action::Language,format!("{}: {selected_language}",t("Sprache","Language")),true,false));
            }
            if let Some(value)=settings.and_then(|r|r.visor_frost){entries.push((Action::VisorFrost,format!("{}: {}",t("Visierfrost","Visor frost"),status_label(value,lang)),true,false));}
            rows(c,p,a,buttons,entries);back_row(c,p,a,buttons,lang);
        }
        Page::Controls=>{
            if let Some(r)=control{
                rows(c,p,a,buttons,vec![
                    (action_key(SettingsAction::InputMethod),format!("{}: {}",t("Eingabe","Input"),method(r.input_method(),lang)),true,false),
                    item(SettingsAction::Mouse,t("Maus & Blick","Mouse & look"),true),
                    item(SettingsAction::Pad,t("Controller & Sticks","Controller & sticks"),true),
                    item(SettingsAction::Bindings(BindingDevice::KeyboardMouse),t("Tastaturbelegung","Keyboard bindings"),true),
                    item(SettingsAction::Bindings(BindingDevice::Gamepad),t("Controllerbelegung","Controller bindings"),true),
                    (action_key(SettingsAction::ResetControls),if r.blocked(){
                        t("Eingabe noch aktiv","Finish input capture")
                    }else{t("Standard wiederherstellen","Restore defaults")}.to_owned(),!r.blocked(),false),
                ]);
            }
            back_row(c,p,a,buttons,lang);
        }
        Page::ControlMouse=>{
            if let Some(r)=control{
                let v=r.mouse_sensitivity();
                adj(c,p,a,buttons,t("Empfindlichkeit","Sensitivity"),format!("{v:.2}x"),277.,0,SettingsAction::MouseSensitivity(false),SettingsAction::MouseSensitivity(true),step_mouse(v,false)!=v,step_mouse(v,true)!=v);
                row(c,p,a,buttons,action_key(SettingsAction::InvertY),&format!("{}: {}",t("Y umkehren","Invert Y"),status_label(r.invert_y(),lang)),348.,58.,2,true,false);
            }back_row(c,p,a,buttons,lang);
        }
        Page::ControlPad=>{
            if let Some(r)=control{
                let dead=r.pad_deadzone();let look=r.pad_look_sensitivity();
                adj(c,p,a,buttons,t("Totzone","Deadzone"),format!("{:.0} %",100.*dead),257.,0,SettingsAction::PadDeadzone(false),SettingsAction::PadDeadzone(true),step_deadzone(dead,false)!=dead,step_deadzone(dead,true)!=dead);
                adj(c,p,a,buttons,t("Blicktempo","Look speed"),format!("{look:.2}x"),319.,2,SettingsAction::PadLook(false),SettingsAction::PadLook(true),step_pad(look,false)!=look,step_pad(look,true)!=look);
                row(c,p,a,buttons,action_key(SettingsAction::SwapSticks),&format!("{}: {}",t("Sticks tauschen","Swap sticks"),status_label(r.swap_sticks(),lang)),392.,58.,4,true,false);
            }back_row(c,p,a,buttons,lang);
        }
        Page::Bindings=>{
            if let Some((r,d))=control.zip(s.e293.device){
                let all=binding_actions(d);let n=all.len().div_ceil(BINDINGS_PER_PAGE).max(1);
                let page=s.e293.page.min(n-1);
                text(c,p,a,&capture_notice(r,lang),83.,232.,430.,16.,true,RUST);
                for (i,act) in all.iter().skip(page*BINDINGS_PER_PAGE).take(BINDINGS_PER_PAGE).copied().enumerate(){
                    let actual=if lang==Language::En{r.label_en(act,d)}else{r.label(act,d)};
                    let label=format!("{} / {}",context(act.context(),lang),action_label(act,lang));
                    let key=action_key(SettingsAction::Capture(act));
                    let y=272.+i as f32*52.;
                    let selected=r.capture().is_some_and(|(x,_)|x==act);
                    let disabled=r.blocked()||!act.supports(d);
                    let tone=if selected{brand::Tone::Primary}else{brand::Tone::Secondary};
                    let state=if disabled{brand::State::Disabled}else if selected{brand::State::Selected}else{brand::State::Normal};
                    let ink=brand::material(brand::SurfaceKind::Button,tone,state).ink;
                    let e=c.spawn((ChildOf(p),Name::new(format!("{label}: {actual}")),Button,key,Hovered::default(),TabIndex(i as i32),
                        BrandedAction,a.button(tone,state),pos(74.,y,442.,49.))).id();
                    if selected{c.entity(e).insert((Primary,BrandedSelected));}
                    image(c,e,a,if d==BindingDevice::Gamepad{"alw-setting-pad"}else{"alw-setting-keyboard"},18.,3.,42.,42.);
                    // Capture owns a temporarily disabled row. Its shape/ink
                    // alone must not suggest a different selection or action.
                    let caption=if selected{format!("{} {label}","●")}else{label};
                    text(c,e,a,&caption,76.,3.,338.,18.,true,ink);
                    let value=if act.supports(d){actual}else{format!("{actual} | {}",t("Analog","Analog"))};
                    text(c,e,a,&value,76.,25.,338.,15.,false,ink);
                    let ring=image(c,e,a,"alw-focus",-4.,-4.,450.,57.);
                    c.entity(ring).insert((Ring(e),FocusVisual::default(),Visibility::Hidden));
                    if r.blocked()||!act.supports(d){c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}else{buttons.push((key,e));}
                }
                if r.capture().is_some(){
                    row(c,p,a,buttons,action_key(SettingsAction::CancelCapture),t("Abbrechen (Esc)","Cancel (Esc)"),490.,52.,5,true,true);
                }else if !r.blocked(){
                    text(c,p,a,&format!("{}  {} / {}",device(d,lang),page+1,n),83.,492.,260.,22.,true,SECONDARY);
                    for(i,next) in [false,true].into_iter().enumerate(){
                        let key=action_key(SettingsAction::BindingPage(next));
                        let e=audio_adjust(c,p,a,key,if next{t("Naechste Seite","Next page")}else{t("Vorige Seite","Previous page")},374.+i as f32*72.,484.,next,5+i as i32,n>1);
                        if n>1{buttons.push((key,e));}
                    }
                    back_row(c,p,a,buttons,lang);
                }
            }else{back_row(c,p,a,buttons,lang);}
        }
        _=>{},
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::display_contract::DisplayMonitor;
    #[test]
    fn only_actual_display_resolutions_and_monitor_modes_enter_a_draft(){
        let one=DisplayResolution::windowed(1280,720);
        let two=DisplayResolution::windowed(1920,1080);
        let exclusive=DisplayResolution{width:1920,height:1080,refresh_millihertz:Some(120_000),bit_depth:Some(24)};
        let current=DisplaySettings{mode:DisplayMode::Windowed,width:1280,height:720,refresh_millihertz:None,bit_depth:None,
            monitor_index:0,monitor_key:"monitor-0".into(),sync:SyncMode::Vsync,frame_cap:FrameCap::Fps60};
        let r=DisplayReadback{current:Some(current.clone()),monitors:vec![DisplayMonitor{index:0,key:"monitor-0".into(),name:"Monitor".into(),
            width:1920,height:1080,refresh_millihertz:Some(120_000),borderless_available:true,windowed_modes:vec![one,two],exclusive_modes:vec![exclusive]}],
            supported_sync_modes:vec![SyncMode::Vsync],frame_caps:vec![FrameCap::Fps60],..default()};
        let n=next_display(&r,&current,SettingsAction::DisplayResolution).unwrap();
        assert_eq!(n.resolution(),two);assert!(r.supports(&n));
        let b=next_display(&r,&n,SettingsAction::DisplayMode).unwrap();
        assert_eq!(b.mode,DisplayMode::Borderless);assert_eq!(b.resolution(),two);
        let e=next_display(&r,&b,SettingsAction::DisplayMode).unwrap();
        assert_eq!(e.mode,DisplayMode::Exclusive);assert_eq!(e.resolution(),exclusive);
        assert!(next_display(&r,&current,SettingsAction::DisplayMonitor).is_none());
        assert!(next_display(&r,&current,SettingsAction::DisplaySync).is_none());
        assert!(next_display(&r,&current,SettingsAction::DisplayCap).is_none());
    }
    #[test]
    fn rail_maps_continuously_in_scaled_paper_and_clamps_outside_drags(){
        assert_eq!(cap_at(-2.),Some(FrameCap::Fps30));
        assert_eq!(cap_at(0.),Some(FrameCap::Custom(195)));
        assert_eq!(cap_at(2.),Some(FrameCap::Custom(360)));
        assert_eq!(cap_at(f32::NAN),None);
        for n in 30..=360{
            let x=(f32::from(n)-30.)/330.-0.5;
            assert_eq!(cap_at(x),FrameCap::from_fps(n));
        }
    }
    #[test]
    fn alw_settings_categories_and_slider_share_actual_semantics(){
        assert_eq!(setting_icon(action_key(SettingsAction::Display)),"alw-setting-display");
        assert_eq!(setting_icon(action_key(SettingsAction::Graphics)),"alw-setting-graphics");
        assert_eq!(setting_icon(Action::Audio),"alw-setting-audio");
        assert_eq!(setting_icon(Action::Quiet),"alw-setting-comfort");
        assert_eq!(setting_icon(action_key(SettingsAction::Bindings(BindingDevice::KeyboardMouse))),"alw-setting-keyboard");
        assert_eq!(setting_icon(action_key(SettingsAction::Bindings(BindingDevice::Gamepad))),"alw-setting-pad");
        assert_eq!(cap_thumb(FrameCap::Fps30),0.);
        assert_eq!(cap_thumb(FrameCap::Custom(360)),CAP_WIDTH-CAP_THUMB_WIDTH);
        assert_eq!(cap_thumb_visibility(FrameCap::Unlimited),Visibility::Hidden);
        assert_eq!(cap_thumb_visibility(FrameCap::Custom(360)),Visibility::Inherited);
        assert_eq!(cap_label(FrameCap::Unlimited,Language::En),"Target: Unlimited");
        assert!(preset_selected(action_key(SettingsAction::Preset(ForestGraphicsLevel::Balanced)),true));
        assert!(!preset_selected(action_key(SettingsAction::DisplayApply),true));
        assert!(!preset_selected(action_key(SettingsAction::Preset(ForestGraphicsLevel::Balanced)),false));
    }
    #[test]
    fn bounded_actual_controls_and_fixed_analog_rows(){
        assert_eq!(step_mouse(MIN_LOOK_SENSITIVITY,false),MIN_LOOK_SENSITIVITY);
        assert_eq!(step_pad(MAX_LOOK_SENSITIVITY,true),MAX_LOOK_SENSITIVITY);
        assert_eq!(step_deadzone(MAX_PAD_DEADZONE,true),MAX_PAD_DEADZONE);
        assert!(binding_actions(BindingDevice::Gamepad).contains(&ControlAction::Forward));
        assert!(!ControlAction::Forward.supports(BindingDevice::Gamepad));
        assert!(binding_actions(BindingDevice::KeyboardMouse).contains(&ControlAction::MenuActivate));
        assert!(binding_actions(BindingDevice::KeyboardMouse).contains(&ControlAction::FlightClimb));
    }
}
