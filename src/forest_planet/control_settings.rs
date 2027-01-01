//! E294: one validated local control configuration, separate from authority/save state.
//! Bindings are read as semantic actions from physical input. Never inject keyboard,
//! mouse or gamepad events, and never persist transient controller entity IDs.
use bevy::{input::{gamepad::{Gamepad,GamepadButton},keyboard::KeyCode,mouse::MouseButton,ButtonInput},prelude::{Resource,Vec2}};
use serde::{Deserialize,Serialize};
use std::sync::{Arc,OnceLock};

pub const MIN_LOOK_SENSITIVITY:f32=0.25;
pub const MAX_LOOK_SENSITIVITY:f32=4.0;
pub const MIN_PAD_DEADZONE:f32=0.0;
pub const MAX_PAD_DEADZONE:f32=0.45;
pub const DEFAULT_PAD_DEADZONE:f32=0.18;
const SETTINGS_VERSION:u32=1;
const MAX_SETTINGS_BYTES:usize=64*1024;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum InputMethod { Auto, KeyboardMouse, Gamepad }
impl InputMethod {
    pub fn label(self)->&'static str { match self { Self::Auto=>"Automatisch",Self::KeyboardMouse=>"Tastatur / Maus",Self::Gamepad=>"Controller" } }
    pub fn label_en(self)->&'static str {match self{Self::Auto=>"Automatic",Self::KeyboardMouse=>"Keyboard / Mouse",Self::Gamepad=>"Controller"}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash)]
pub enum BindingDevice { KeyboardMouse, Gamepad }
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash)]
pub enum ControlContext { Foot, Menu, Fleet, Flight }
impl ControlContext {
    pub fn label(self)->&'static str {match self {Self::Foot=>"Zu Fu\u{00df}",Self::Menu=>"Men\u{00fc}",Self::Fleet=>"Fahrzeug",Self::Flight=>"Flug / Luftsteuerung"}}
    pub fn label_en(self)->&'static str{match self{Self::Foot=>"On foot",Self::Menu=>"Menu",Self::Fleet=>"Vehicle",Self::Flight=>"Flight / Air controls"}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,Serialize,Deserialize)]
#[serde(tag="kind",content="button",rename_all="snake_case",deny_unknown_fields)]
pub enum KeyboardBinding { Key(KeyCode),Mouse(MouseButton) }
use KeyboardBinding::{Key,Mouse};
use KeyCode as K;
use MouseButton as M;
use GamepadButton as P;

// The sole default table. Contexts are real mutually exclusive native input
// owners, except Fleet/Flight which share all controls but alternate pitch axes.
// A missing binding is intentional (e.g. original keyboard tool cycling had no
// physical shortcut); supported actions can still receive a new binding.
macro_rules! actions {
    ($( $name:ident,$context:ident,$label:literal,$label_en:literal,$key_supported:expr,$pad_supported:expr,[$($key:expr),*$(,)?],$pad:expr; )*)=>{
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum ControlAction { $($name),* }
        impl ControlAction {
            pub const ALL:[Self;[$(ControlAction::$name),*].len()]=[$(Self::$name),*];
            pub fn context(self)->ControlContext{match self{$(Self::$name=>ControlContext::$context),*}}
            pub fn label(self)->&'static str{match self{$(Self::$name=>$label),*}}
            pub fn label_en(self)->&'static str{match self{$(Self::$name=>$label_en),*}}
            pub fn supports(self,device:BindingDevice)->bool{match (self,device){
                $((Self::$name,BindingDevice::KeyboardMouse)=>$key_supported,(Self::$name,BindingDevice::Gamepad)=>$pad_supported),*
            }}
            fn default_row(self)->BindingRow{ match self {$(Self::$name=>BindingRow{action:self,keys:vec![$($key),*],pad:$pad}),*} }
        }
    }
}
actions! {
    Forward,Foot,"Vorw\u{00e4}rts","Move forward",true,false,[Key(K::KeyW)],None;
    Backward,Foot,"R\u{00fc}ckw\u{00e4}rts","Move backward",true,false,[Key(K::KeyS)],None;
    MoveLeft,Foot,"Links","Move left",true,false,[Key(K::KeyA)],None;
    MoveRight,Foot,"Rechts","Move right",true,false,[Key(K::KeyD)],None;
    Sprint,Foot,"Sprinten","Sprint",true,true,[Key(K::ShiftLeft),Key(K::ShiftRight)],Some(P::LeftThumb);
    Jump,Foot,"Springen / Jetpack","Jump / Jetpack",true,true,[Key(K::Space)],Some(P::South);
    Crouch,Foot,"Ducken","Crouch",true,true,[Key(K::ControlLeft),Key(K::ControlRight)],None;
    Heat,Foot,"Werkzeug benutzen","Use tool",true,true,[Mouse(M::Left)],Some(P::RightTrigger2);
    PreviousTool,Foot,"Vorheriges Werkzeug","Previous tool",true,true,[],Some(P::LeftTrigger);
    NextTool,Foot,"N\u{00e4}chstes Werkzeug","Next tool",true,true,[],Some(P::RightTrigger);
    Pause,Foot,"Pause","Pause",true,true,[Key(K::Escape)],Some(P::Start);
    OpenMap,Foot,"Karte","Map",true,true,[Key(K::KeyM)],Some(P::DPadUp);
    OpenShop,Foot,"Werkzeugladen","Tool shop",true,true,[Key(K::KeyB)],Some(P::DPadRight);
    Interact,Foot,"Interagieren","Interact",true,true,[Key(K::KeyE)],None; // West is the actual Fleet pre-seat reservation.
    Back,Foot,"Zur\u{00fc}ck","Back",false,true,[],Some(P::East);
    SplitJoinLeave,Foot,"Lokaler Spieler / Sitzung","Local player / Session",false,true,[],Some(P::Select);
    OpenJournal,Foot,"Feldbuch","Fieldbook",true,true,[Key(K::F10)],None;
    MenuUp,Menu,"Auswahl hoch","Selection up",true,true,[Key(K::ArrowUp)],Some(P::DPadUp);
    MenuDown,Menu,"Auswahl runter","Selection down",true,true,[Key(K::ArrowDown)],Some(P::DPadDown);
    MenuActivate,Menu,"Best\u{00e4}tigen","Confirm",true,true,[Key(K::Enter)],Some(P::South);
    MenuBack,Menu,"Zur\u{00fc}ck","Back",true,true,[Key(K::Escape)],Some(P::East);
    FleetForward,Fleet,"Gas / Vorw\u{00e4}rts","Accelerate / Forward",true,false,[Key(K::KeyW)],None;
    FleetBackward,Fleet,"Bremse / R\u{00fc}ckw\u{00e4}rts","Brake / Reverse",true,false,[Key(K::KeyS)],None;
    FleetLeft,Fleet,"Nach links lenken","Steer left",true,false,[Key(K::KeyA)],None;
    FleetRight,Fleet,"Nach rechts lenken","Steer right",true,false,[Key(K::KeyD)],None;
    FleetGarage,Fleet,"Garage","Garage",true,true,[Key(K::KeyG)],Some(P::Start);
    FleetBoard,Fleet,"Ein- / Aussteigen","Enter / Exit vehicle",true,true,[Key(K::KeyF)],Some(P::West);
    FleetBack,Fleet,"Zur\u{00fc}ck / Fahrzeugsteuerung verlassen","Back / Release vehicle controls",true,true,[Key(K::Escape)],Some(P::East);
    FleetRecall,Fleet,"Fahrzeug zur\u{00fc}ckrufen","Recall vehicle",true,true,[Key(K::KeyR)],Some(P::Select);
    FleetSlot1,Fleet,"Fahrzeug 1","Vehicle 1",true,false,[Key(K::Digit1)],None;
    FleetSlot2,Fleet,"Fahrzeug 2","Vehicle 2",true,false,[Key(K::Digit2)],None;
    FleetSlot3,Fleet,"Fahrzeug 3","Vehicle 3",true,false,[Key(K::Digit3)],None;
    FleetSlot4,Fleet,"Fahrzeug 4","Vehicle 4",true,false,[Key(K::Digit4)],None;
    FleetSlot5,Fleet,"Fahrzeug 5","Vehicle 5",true,false,[Key(K::Digit5)],None;
    FleetHeatMode,Fleet,"Heizmodus wechseln","Change heating mode",true,true,[Key(K::KeyM)],Some(P::North);
    FleetHeatOff,Fleet,"Heizung aus","Heating off",true,true,[Key(K::KeyX)],Some(P::DPadDown);
    FleetCharge,Fleet,"Laden (historisches Profil)","Charge (legacy profile)",true,true,[Key(K::KeyL)],Some(P::DPadUp);
    FleetView,Fleet,"Kamera wechseln","Switch camera",true,true,[Key(K::KeyV)],Some(P::DPadRight);
    FleetRecenter,Fleet,"Kamera zentrieren","Recenter camera",true,true,[Key(K::KeyC)],Some(P::LeftThumb);
    FleetHeat,Fleet,"Manuell heizen","Manual heating",true,true,[Mouse(M::Left)],Some(P::RightTrigger2);
    FleetClimb,Fleet,"Steigen","Climb",true,true,[Key(K::Space)],Some(P::RightTrigger);
    FleetDescend,Fleet,"Sinken","Descend",true,true,[Key(K::ControlLeft)],Some(P::LeftTrigger);
    FleetAimLeft,Fleet,"Heizger\u{00e4}t links","Aim heater left",true,false,[Key(K::ArrowLeft)],None;
    FleetAimRight,Fleet,"Heizger\u{00e4}t rechts","Aim heater right",true,false,[Key(K::ArrowRight)],None;
    FleetAimUp,Fleet,"Heizger\u{00e4}t hoch","Aim heater up",true,false,[Key(K::ArrowUp)],None;
    FleetAimDown,Fleet,"Heizger\u{00e4}t runter","Aim heater down",true,false,[Key(K::ArrowDown)],None;
    FlightClimb,Flight,"Nase hoch / Luftneigung","Pitch up / Air control",true,true,[Key(K::ShiftLeft)],Some(P::RightTrigger);
    FlightDescend,Flight,"Nase runter / Luftneigung","Pitch down / Air control",true,true,[Key(K::ControlLeft)],Some(P::LeftTrigger);
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct BindingRow {
    action:ControlAction,
    keys:Vec<KeyboardBinding>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pad:Option<GamepadButton>,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedControls {
    version:u32,input_method:InputMethod,mouse_sensitivity:f32,invert_y:bool,
    pad_deadzone:f32,pad_look_sensitivity:f32,swap_sticks:bool,
    bindings:Vec<BindingRow>,
}
impl Default for PersistedControls {
    fn default()->Self {Self{version:SETTINGS_VERSION,input_method:InputMethod::Auto,mouse_sensitivity:1.0,invert_y:false,
        pad_deadzone:DEFAULT_PAD_DEADZONE,pad_look_sensitivity:1.0,swap_sticks:false,
        bindings:ControlAction::ALL.into_iter().map(ControlAction::default_row).collect()}}
}
/// Flight pitch replaces Fleet climb/descend, but can otherwise coincide with
/// all Fleet controls. Reject conflicts across these live concurrent contexts.
fn share_context(a:ControlAction,b:ControlAction)->bool {
    use ControlAction::*;
    use ControlContext::*;
    if a.context()==b.context(){return true;}
    let preseat=|action|matches!(action,FleetGarage|FleetBoard|FleetRecall|FleetSlot1|FleetSlot2|FleetSlot3|FleetSlot4|FleetSlot5);
    match (a.context(),b.context()){
        (Fleet,Flight)=>!matches!(a,FleetClimb|FleetDescend),
        (Flight,Fleet)=>!matches!(b,FleetClimb|FleetDescend),
        // Pre-seat reservation runs alongside actual foot input. Arbitrary
        // reassignment must not let a garage/recall edge steal an unrelated
        // tool, move or pause action. Only original, mutually selected native
        // contexts below may retain their historical defaults.
        (Fleet,Foot)=>preseat(a),(Foot,Fleet)=>preseat(b),
        _=>false,
    }
}
fn permitted_shared_pad(a:ControlAction,b:ControlAction,button:GamepadButton)->bool{
    use ControlAction::*;
    matches!((a,b,button),
        (Pause,FleetGarage,P::Start)|(FleetGarage,Pause,P::Start)
        |(SplitJoinLeave,FleetRecall,P::Select)|(FleetRecall,SplitJoinLeave,P::Select))
}
fn valid_keyboard(binding:KeyboardBinding)->bool {
    !matches!(binding,Key(K::Unidentified(_))|Mouse(M::Other(_)))
}
fn valid_pad(button:GamepadButton)->bool {P::all().contains(&button)}
fn require_base_binding(action:ControlAction,device:BindingDevice)->bool {
    // Existing necessary foot/menu/Fleet defaults must remain usable with
    // their original device type; optional new shortcuts may remain unbound.
    let original=action.default_row();
    match device{BindingDevice::KeyboardMouse=>!original.keys.is_empty(),BindingDevice::Gamepad=>original.pad.is_some()}
}
impl PersistedControls {
    fn validate(&self)->Result<(),String>{
        if self.version!=SETTINGS_VERSION{return Err("Nicht unterst\u{00fc}tzte Steuerungs-Version".into());}
        if !(MIN_LOOK_SENSITIVITY..=MAX_LOOK_SENSITIVITY).contains(&self.mouse_sensitivity)
            || !(MIN_LOOK_SENSITIVITY..=MAX_LOOK_SENSITIVITY).contains(&self.pad_look_sensitivity)
            || !(MIN_PAD_DEADZONE..=MAX_PAD_DEADZONE).contains(&self.pad_deadzone){return Err("Ung\u{00fc}ltige Maus-/Controller-Empfindlichkeit oder Deadzone".into());}
        if self.bindings.len()!=ControlAction::ALL.len(){return Err("Unvollst\u{00e4}ndige Steuerungsbelegung".into());}
        for (i,(row,expected)) in self.bindings.iter().zip(ControlAction::ALL).enumerate(){
            if row.action!=expected || row.keys.len()>2{return Err("Unbekannte oder doppelte Steuerungsaktion".into());}
            // The menu's actual pointer-click path remains separate. Never
            // let one mouse edge also trigger focused semantic navigation.
            if row.action.context()==ControlContext::Menu{
                if row.keys.iter().any(|b|matches!(b,Mouse(_))){return Err("Men\u{00fc}: Maus dient nur dem Zeiger; bitte Tastatur oder Controller belegen".into());}
                if row.keys.contains(&Key(K::Tab)){return Err("Men\u{00fc}: Tab ist f\u{00fc}r die direkte Fokusnavigation reserviert".into());}
            }
            if (!row.action.supports(BindingDevice::KeyboardMouse)&&!row.keys.is_empty())
                || (!row.action.supports(BindingDevice::Gamepad)&&row.pad.is_some())
                || (require_base_binding(row.action,BindingDevice::KeyboardMouse)&&row.keys.is_empty())
                || (require_base_binding(row.action,BindingDevice::Gamepad)&&row.pad.is_none())
                || row.keys.iter().any(|b|!valid_keyboard(*b))
                || row.pad.is_some_and(|b|!valid_pad(b))
                || (row.keys.len()==2&&row.keys[0]==row.keys[1]){return Err(format!("Ung\u{00fc}ltige Belegung: {}",row.action.label()));}
            for previous in &self.bindings[..i]{
                if share_context(row.action,previous.action) && (row.keys.iter().any(|b|previous.keys.contains(b))
                    || row.pad.is_some_and(|button|Some(button)==previous.pad&&!permitted_shared_pad(row.action,previous.action,button))){return Err(format!("Konflikt: {} / {}",row.action.label(),previous.action.label()));}
            }
        }
        Ok(())
    }
    fn row(&self,action:ControlAction)->&BindingRow {&self.bindings[action as usize]}
    fn row_mut(&mut self,action:ControlAction)->&mut BindingRow {&mut self.bindings[action as usize]}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum ControlCommand {
    BeginCapture{action:ControlAction,device:BindingDevice},CancelCapture,Reset,
    SetInputMethod(InputMethod),SetMouseSensitivity(f32),SetInvertY(bool),SetPadDeadzone(f32),
    SetPadLookSensitivity(f32),SetSwapSticks(bool),
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum CaptureOutcome {Idle,Waiting,Applied,Cancelled,Rejected(String)}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum CaptureState {Idle,WaitNeutral(ControlAction,BindingDevice),Armed(ControlAction,BindingDevice),Release{neutral_seen:bool}}
#[derive(Resource,Clone,Debug,PartialEq)]
pub struct ControlSettings {data:Arc<PersistedControls>,revision:u64,capture:CaptureState,outcome:CaptureOutcome}
impl Default for ControlSettings {
    fn default()->Self{
        // Immutable original bindings. Per-frame readers own a cheap snapshot;
        // an accepted settings edit always installs independent validated data.
        static DEFAULT_DATA:OnceLock<Arc<PersistedControls>>=OnceLock::new();
        Self{data:DEFAULT_DATA.get_or_init(||Arc::new(PersistedControls::default())).clone(),revision:0,capture:CaptureState::Idle,outcome:CaptureOutcome::Idle}
    }
}
impl ControlSettings {
    pub fn revision(&self)->u64{self.revision}
    pub fn blocked(&self)->bool{self.capture!=CaptureState::Idle}
    pub fn capture(&self)->Option<(ControlAction,BindingDevice)>{match self.capture{CaptureState::WaitNeutral(a,d)|CaptureState::Armed(a,d)=>Some((a,d)),_=>None}}
    pub fn capture_outcome(&self)->&CaptureOutcome{&self.outcome}
    pub fn input_method(&self)->InputMethod{self.data.input_method}
    pub fn allows_keyboard(&self)->bool{self.input_method()!=InputMethod::Gamepad}
    pub fn allows_pad(&self)->bool{self.input_method()!=InputMethod::KeyboardMouse}
    pub fn mouse_sensitivity(&self)->f32{self.data.mouse_sensitivity}
    pub fn invert_y(&self)->bool{self.data.invert_y}
    pub fn pad_deadzone(&self)->f32{self.data.pad_deadzone}
    pub fn pad_look_sensitivity(&self)->f32{self.data.pad_look_sensitivity}
    pub fn swap_sticks(&self)->bool{self.data.swap_sticks}
    pub fn keys(&self,action:ControlAction)->&[KeyboardBinding]{&self.data.row(action).keys}
    pub fn pad_button(&self,action:ControlAction)->Option<GamepadButton>{self.data.row(action).pad}
    pub fn pressed(&self,a:ControlAction,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{self.keys(a).iter().any(|b|match b{Key(k)=>keys.pressed(*k),Mouse(m)=>mouse.pressed(*m)})}
    pub fn key_pressed(&self,a:ControlAction,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{self.pressed(a,keys,mouse)}
    pub fn just_pressed(&self,a:ControlAction,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{self.keys(a).iter().any(|b|match b{Key(k)=>keys.just_pressed(*k),Mouse(m)=>mouse.just_pressed(*m)})}
    pub fn key_just_pressed(&self,a:ControlAction,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{self.just_pressed(a,keys,mouse)}
    pub fn just_released(&self,a:ControlAction,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{self.keys(a).iter().any(|b|match b{Key(k)=>keys.just_released(*k),Mouse(m)=>mouse.just_released(*m)})}
    pub fn clear_just_pressed(&self,a:ControlAction,keys:&mut ButtonInput<KeyCode>,mouse:&mut ButtonInput<MouseButton>){
        for b in self.keys(a){match b{Key(k)=>{keys.clear_just_pressed(*k);},Mouse(m)=>{mouse.clear_just_pressed(*m);}}}
    }
    pub fn pad_pressed(&self,a:ControlAction,pad:&Gamepad)->bool{self.pad_button(a).is_some_and(|button|pad.pressed(button))}
    pub fn pad_just_pressed(&self,a:ControlAction,pad:&Gamepad)->bool{self.pad_button(a).is_some_and(|button|pad.just_pressed(button))}
    pub fn pad_just_released(&self,a:ControlAction,pad:&Gamepad)->bool{self.pad_button(a).is_some_and(|button|pad.just_released(button))}
    /// Real processed analog movement and look sticks, in that order. Invert
    /// is deliberately not applied here: caller's camera pitch convention owns it.
    pub fn sticks(&self,pad:&Gamepad)->(Vec2,Vec2){
        let left=radial(pad.left_stick(),self.pad_deadzone());let right=radial(pad.right_stick(),self.pad_deadzone());
        if self.swap_sticks(){(right,left)}else{(left,right)}
    }
    pub fn label(&self,action:ControlAction,device:BindingDevice)->String{self.label_locale(action,device,false)}
    pub fn label_en(&self,action:ControlAction,device:BindingDevice)->String{self.label_locale(action,device,true)}
    fn label_locale(&self,action:ControlAction,device:BindingDevice,english:bool)->String{
        let local=|de:&'static str,en:&'static str|if english{en}else{de};
        match device{
            BindingDevice::KeyboardMouse=>{let keys=self.keys(action);if keys.is_empty(){local("Nicht belegt","Unbound").into()}else{keys.iter().copied().map(|b|keyboard_label(b,english)).collect::<Vec<_>>().join(" / ")}},
            BindingDevice::Gamepad=>self.pad_button(action).map(|p|pad_label(p,english)).unwrap_or_else(||{
                use ControlAction::*;
                let left=local("Linker Stick","Left stick");let right=local("Rechter Stick","Right stick");
                if matches!(action,Forward|Backward|MoveLeft|MoveRight|FleetForward|FleetBackward|FleetLeft|FleetRight){if self.swap_sticks(){right.into()}else{left.into()}}
                else if matches!(action,FleetAimLeft|FleetAimRight|FleetAimUp|FleetAimDown){if self.swap_sticks(){left.into()}else{right.into()}}
                else{local("Nicht belegt","Unbound").into()}
            }),
        }
    }
    pub fn to_toml(&self)->Result<String,String>{self.data.validate()?;toml::to_string_pretty(self.data.as_ref()).map_err(|e|e.to_string())}
    pub fn from_toml(text:&str)->Result<Self,String>{
        if text.len()>MAX_SETTINGS_BYTES{return Err("Steuerungsdatei zu gro\u{00df}".into());}
        let data:PersistedControls=toml::from_str(text).map_err(|e|e.to_string())?;data.validate()?;
        Ok(Self{data:Arc::new(data),revision:0,capture:CaptureState::Idle,outcome:CaptureOutcome::Idle})
    }
    fn changed(&mut self){self.revision=self.revision.saturating_add(1);}
    fn finish_capture(&mut self,outcome:CaptureOutcome){self.capture=CaptureState::Release{neutral_seen:false};self.outcome=outcome;self.changed();}
    pub fn apply(&mut self,command:ControlCommand)->Result<(),String>{
        use ControlCommand::*;
        match command{
            BeginCapture{action,device}=>{
                if self.blocked(){return Err("Erfassung bereits aktiv; Eingaben loslassen".into());}
                if !action.supports(device){return Err("Diese Aktion verwendet einen analogen oder anderen Eingabepfad".into());}
                self.capture=CaptureState::WaitNeutral(action,device);self.outcome=CaptureOutcome::Waiting;self.changed();return Ok(());
            },
            CancelCapture=>{if self.capture().is_some(){self.finish_capture(CaptureOutcome::Cancelled);}return Ok(());},
            _ if self.blocked()=>return Err("Zuerst Eingabeerfassung abschlie\u{00df}en".into()),
            _=>{},
        }
        let mut candidate=self.data.as_ref().clone();
        match command{Reset=>candidate=PersistedControls::default(),SetInputMethod(v)=>candidate.input_method=v,
            SetMouseSensitivity(v)=>candidate.mouse_sensitivity=v,SetInvertY(v)=>candidate.invert_y=v,
            SetPadDeadzone(v)=>candidate.pad_deadzone=v,SetPadLookSensitivity(v)=>candidate.pad_look_sensitivity=v,
            SetSwapSticks(v)=>candidate.swap_sticks=v,_=>unreachable!()}
        candidate.validate()?;
        if &candidate!=self.data.as_ref(){self.data=Arc::new(candidate);self.changed();}
        self.outcome=CaptureOutcome::Idle;Ok(())
    }
    /// Exactly one capture observer per native frame, before normal controls.
    /// `pad` must be the actual explicitly eligible controller, not an arbitrary
    /// connected device. Call sites gate all gameplay and mouse/pad menus while
    /// blocked, and re-arm their original neutral gates after revision changes.
    pub fn observe_capture(&mut self,keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>,pad:Option<&Gamepad>,focused:bool)->CaptureOutcome{
        if !self.blocked(){return CaptureOutcome::Idle;}
        if !focused{
            if self.capture().is_some(){self.finish_capture(CaptureOutcome::Cancelled);}
            else{self.capture=CaptureState::Release{neutral_seen:false};}
            return self.outcome.clone();
        }
        let neutral=keyboard_neutral(keys,mouse)&&pad.is_none_or(|p|pad_neutral(p,self.pad_deadzone()));
        match self.capture{
            CaptureState::Idle=>CaptureOutcome::Idle,
            CaptureState::Release{neutral_seen}=>{
                // Eat an entire all-neutral frame BEFORE normal input is possible.
                if neutral&&neutral_seen{self.capture=CaptureState::Idle;self.changed();}
                else{self.capture=CaptureState::Release{neutral_seen:neutral};}
                self.outcome.clone()
            },
            CaptureState::WaitNeutral(a,d)=>{
                if neutral&&(d!=BindingDevice::Gamepad||pad.is_some()){self.capture=CaptureState::Armed(a,d);}
                CaptureOutcome::Waiting
            },
            CaptureState::Armed(action,device)=>{
                if keys.just_pressed(K::Escape){self.finish_capture(CaptureOutcome::Cancelled);return self.outcome.clone();}
                let mut candidate=self.data.clone();
                match device{
                    BindingDevice::KeyboardMouse=>{
                        let mut edges=keys.get_just_pressed().copied().map(Key).chain(mouse.get_just_pressed().copied().map(Mouse));
                        let Some(binding)=edges.next()else{return CaptureOutcome::Waiting;};
                        if edges.next().is_some()||!valid_keyboard(binding){self.finish_capture(CaptureOutcome::Rejected("Genau eine unterst\u{00fc}tzte Taste dr\u{00fc}cken".into()));return self.outcome.clone();}
                        Arc::make_mut(&mut candidate).row_mut(action).keys=vec![binding];
                    },
                    BindingDevice::Gamepad=>{
                        let Some(pad)=pad else{self.capture=CaptureState::WaitNeutral(action,device);return CaptureOutcome::Waiting;};
                        let mut edges=pad.get_just_pressed().copied();
                        let Some(button)=edges.next()else{return CaptureOutcome::Waiting;};
                        if edges.next().is_some()||!valid_pad(button){self.finish_capture(CaptureOutcome::Rejected("Genau eine unterst\u{00fc}tzte Controllertaste dr\u{00fc}cken".into()));return self.outcome.clone();}
                        Arc::make_mut(&mut candidate).row_mut(action).pad=Some(button);
                    },
                }
                match candidate.validate(){Ok(())=>{self.data=candidate;self.finish_capture(CaptureOutcome::Applied);},Err(e)=>self.finish_capture(CaptureOutcome::Rejected(e))}
                self.outcome.clone()
            },
        }
    }
}
fn keyboard_neutral(keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>)->bool{
    keys.get_pressed().next().is_none()&&keys.get_just_pressed().next().is_none()&&mouse.get_pressed().next().is_none()&&mouse.get_just_pressed().next().is_none()
}
fn pad_neutral(pad:&Gamepad,deadzone:f32)->bool{
    let left=pad.left_stick();let right=pad.right_stick();left.is_finite()&&right.is_finite()&&radial(left,deadzone)==Vec2::ZERO&&radial(right,deadzone)==Vec2::ZERO
        &&pad.get_pressed().next().is_none()&&pad.get_just_pressed().next().is_none()
        &&[P::LeftTrigger2,P::RightTrigger2].into_iter().all(|b|pad.get(b).is_none_or(|v|v.is_finite()&&v<=0.12))
}
fn radial(raw:Vec2,deadzone:f32)->Vec2{
    if !raw.is_finite(){return Vec2::ZERO;}
    let length=raw.length();if !length.is_finite()||length<=deadzone{return Vec2::ZERO;}
    raw/length*((length.min(1.0)-deadzone)/(1.0-deadzone))
}
pub(crate) fn keyboard_label(binding:KeyboardBinding,english:bool)->String{
    if english{return match binding{
        Key(k)=>match k{K::ShiftLeft=>"Left Shift".into(),K::ShiftRight=>"Right Shift".into(),K::ControlLeft=>"Left Ctrl".into(),K::ControlRight=>"Right Ctrl".into(),K::Space=>"Space".into(),K::Escape=>"Esc".into(),K::ArrowUp=>"Up arrow".into(),K::ArrowDown=>"Down arrow".into(),K::ArrowLeft=>"Left arrow".into(),K::ArrowRight=>"Right arrow".into(),_=>{let s=format!("{k:?}");s.strip_prefix("Key").or_else(||s.strip_prefix("Digit")).unwrap_or(&s).to_string()}},
        Mouse(m)=>match m{M::Left=>"Mouse left",M::Right=>"Mouse right",M::Middle=>"Mouse middle",M::Back=>"Mouse back",M::Forward=>"Mouse forward",_=>"Mouse"}.into(),
    };}
    match binding{
    Key(k)=>match k{K::ShiftLeft=>"Shift L".into(),K::ShiftRight=>"Shift R".into(),K::ControlLeft=>"Strg L".into(),K::ControlRight=>"Strg R".into(),
        K::Space=>"Leertaste".into(),K::Escape=>"Esc".into(),K::ArrowUp=>"Pfeil hoch".into(),K::ArrowDown=>"Pfeil runter".into(),K::ArrowLeft=>"Pfeil links".into(),K::ArrowRight=>"Pfeil rechts".into(),
        _=>{let s=format!("{k:?}");s.strip_prefix("Key").or_else(||s.strip_prefix("Digit")).unwrap_or(&s).to_string()}},
    Mouse(m)=>match m{M::Left=>"Maus links",M::Right=>"Maus rechts",M::Middle=>"Maus Mitte",M::Back=>"Maus zur\u{00fc}ck",M::Forward=>"Maus vor",_=>"Maus"}.into(),
}}
fn pad_label(button:GamepadButton,english:bool)->String{
    if english{let label=match button{P::South=>Some("A / Cross"),P::East=>Some("B / Circle"),P::North=>Some("Y / Triangle"),P::West=>Some("X / Square"),P::DPadUp=>Some("D-pad up"),P::DPadDown=>Some("D-pad down"),P::DPadLeft=>Some("D-pad left"),P::DPadRight=>Some("D-pad right"),_=>None};if let Some(s)=label{return s.into();}}
    match button{
    P::South=>"A / Kreuz",P::East=>"B / Kreis",P::North=>"Y / Dreieck",P::West=>"X / Quadrat",P::LeftTrigger=>"LB / L1",P::RightTrigger=>"RB / R1",P::LeftTrigger2=>"LT / L2",P::RightTrigger2=>"RT / R2",P::LeftThumb=>"LS / L3",P::RightThumb=>"RS / R3",P::DPadUp=>"Steuerkreuz hoch",P::DPadDown=>"Steuerkreuz runter",P::DPadLeft=>"Steuerkreuz links",P::DPadRight=>"Steuerkreuz rechts",P::Select=>"Select / View",P::Start=>"Start / Menu",P::Mode=>"Mode",P::C=>"C",P::Z=>"Z",P::Other(_)=>"Extra"}.into()}

#[cfg(test)]
mod tests{
    use super::*;
    fn capture_key(settings:&mut ControlSettings,action:ControlAction,key:KeyCode)->CaptureOutcome{
        let mut keys=ButtonInput::default();let mouse=ButtonInput::default();
        settings.apply(ControlCommand::BeginCapture{action,device:BindingDevice::KeyboardMouse}).unwrap();
        assert_eq!(settings.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Waiting);
        assert!(settings.blocked());keys.press(key);
        let result=settings.observe_capture(&keys,&mouse,None,true);assert!(settings.blocked());
        keys.release(key);keys.clear();settings.observe_capture(&keys,&mouse,None,true);assert!(settings.blocked());
        settings.observe_capture(&keys,&mouse,None,true);assert!(!settings.blocked());result
    }
    #[test]fn cloned_input_snapshot_stays_immutable_and_shares_default_bindings(){
        let mut current=ControlSettings::default();let snapshot=current.clone();let original=current.to_toml().unwrap();
        assert!(Arc::ptr_eq(&current.data,&snapshot.data));
        assert!(Arc::ptr_eq(&current.data,&ControlSettings::default().data));
        assert!(matches!(capture_key(&mut current,ControlAction::Jump,K::KeyW),CaptureOutcome::Rejected(_)));
        assert!(Arc::ptr_eq(&current.data,&snapshot.data));
        assert_eq!(capture_key(&mut current,ControlAction::Jump,K::KeyJ),CaptureOutcome::Applied);
        current.apply(ControlCommand::SetMouseSensitivity(2.)).unwrap();
        assert!(!Arc::ptr_eq(&current.data,&snapshot.data));
        assert_ne!(current.keys(ControlAction::Jump),snapshot.keys(ControlAction::Jump));
        assert_eq!(snapshot.mouse_sensitivity(),1.);
        assert_eq!(snapshot.to_toml().unwrap(),original);
        let loaded=ControlSettings::from_toml(&snapshot.to_toml().unwrap()).unwrap();
        assert_eq!(loaded.to_toml().unwrap(),original);
        assert_eq!(loaded.keys(ControlAction::OpenMap),snapshot.keys(ControlAction::OpenMap));
        assert_eq!(loaded.revision(),0);
    }
    #[test]fn defaults_validate_and_roundtrip_without_transient_state(){
        let mut s=ControlSettings::default();s.data.validate().unwrap();
        s.apply(ControlCommand::SetMouseSensitivity(1.75)).unwrap();s.apply(ControlCommand::SetInputMethod(InputMethod::KeyboardMouse)).unwrap();
        assert_eq!(capture_key(&mut s,ControlAction::Jump,K::KeyJ),CaptureOutcome::Applied);
        let loaded=ControlSettings::from_toml(&s.to_toml().unwrap()).unwrap();assert_eq!(s.data,loaded.data);assert!(!loaded.blocked());assert_eq!(loaded.revision(),0);
        assert!(!loaded.allows_pad());let mut keys=ButtonInput::default();keys.press(K::KeyJ);assert!(loaded.pressed(ControlAction::Jump,&keys,&ButtonInput::default()));
    }
    #[test]fn conflicts_keep_old_binding_and_context_pitch_alternatives_are_valid(){
        let mut s=ControlSettings::default();let original=s.data.clone();
        assert!(matches!(capture_key(&mut s,ControlAction::Jump,K::KeyW),CaptureOutcome::Rejected(_)));assert_eq!(s.data,original);
        assert!(matches!(capture_key(&mut s,ControlAction::FlightClimb,K::KeyG),CaptureOutcome::Rejected(_)));assert_eq!(s.data,original);
        assert_eq!(capture_key(&mut s,ControlAction::FlightClimb,K::Space),CaptureOutcome::Applied);
        assert!(matches!(capture_key(&mut s,ControlAction::Jump,K::KeyG),CaptureOutcome::Rejected(_))); // actual pre-seat conflict
        assert_eq!(capture_key(&mut s,ControlAction::Jump,K::KeyX),CaptureOutcome::Applied); // seated-only heating context
        s.apply(ControlCommand::Reset).unwrap();assert_eq!(s.data,original);
    }
    #[test]fn menu_pointer_edge_is_never_a_second_focused_action(){
        let mut s=ControlSettings::default();let keys=ButtonInput::default();let mut mouse=ButtonInput::default();
        s.apply(ControlCommand::BeginCapture{action:ControlAction::MenuActivate,device:BindingDevice::KeyboardMouse}).unwrap();
        s.observe_capture(&keys,&mouse,None,true);mouse.press(M::Left);
        assert!(matches!(s.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Rejected(_)));
        assert_eq!(s.keys(ControlAction::MenuActivate),&[Key(K::Enter)]);assert!(s.blocked());
        let mut candidate=s.data.as_ref().clone();candidate.row_mut(ControlAction::MenuActivate).keys=vec![Mouse(M::Left)];assert!(candidate.validate().is_err());
    }
    #[test]fn menu_tab_keeps_its_single_existing_focus_path(){
        let mut s=ControlSettings::default();
        assert!(matches!(capture_key(&mut s,ControlAction::MenuActivate,K::Tab),CaptureOutcome::Rejected(_)));
        assert_eq!(s.keys(ControlAction::MenuActivate),&[Key(K::Enter)]);
        assert_eq!(capture_key(&mut s,ControlAction::PreviousTool,K::Tab),CaptureOutcome::Applied);
    }
    #[test]fn capture_requires_neutral_before_and_after_and_focus_loss_cancels(){
        let mut s=ControlSettings::default();let mut keys=ButtonInput::default();let mouse=ButtonInput::default();keys.press(K::KeyH);
        s.apply(ControlCommand::BeginCapture{action:ControlAction::Jump,device:BindingDevice::KeyboardMouse}).unwrap();
        assert_eq!(s.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Waiting);assert!(s.blocked());
        keys.release(K::KeyH);keys.clear();assert_eq!(s.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Waiting);
        assert_eq!(s.observe_capture(&keys,&mouse,None,false),CaptureOutcome::Cancelled);assert!(s.blocked());
        assert_eq!(s.keys(ControlAction::Jump),&[Key(K::Space)]);
        s.observe_capture(&keys,&mouse,None,true);assert!(s.blocked());s.observe_capture(&keys,&mouse,None,true);assert!(!s.blocked());
    }
    #[test]fn invalid_codec_ranges_and_duplicate_actions_fail_closed(){
        let mut s=ControlSettings::default();assert!(s.apply(ControlCommand::SetPadDeadzone(f32::NAN)).is_err());
        let text=s.to_toml().unwrap();assert!(ControlSettings::from_toml(&text.replacen("version = 1","version = 2",1)).is_err());
        assert!(ControlSettings::from_toml(&format!("unknown = 3\n{text}")).is_err());
        assert!(ControlSettings::from_toml(&text.replacen("action = \"backward\"","action = \"forward\"",1)).is_err());
    }
    #[test]fn controller_capture_is_actual_selected_input_and_conflicts_are_atomic(){
        let mut s=ControlSettings::default();let keys=ButtonInput::default();let mouse=ButtonInput::default();let mut pad=Gamepad::default();
        s.apply(ControlCommand::BeginCapture{action:ControlAction::Crouch,device:BindingDevice::Gamepad}).unwrap();
        assert_eq!(s.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Waiting);
        s.observe_capture(&keys,&mouse,Some(&pad),true);pad.digital_mut().press(P::RightThumb);
        assert_eq!(s.observe_capture(&keys,&mouse,Some(&pad),true),CaptureOutcome::Applied);assert!(s.blocked());assert!(s.pad_pressed(ControlAction::Crouch,&pad));
        pad.digital_mut().release(P::RightThumb);pad.digital_mut().clear();s.observe_capture(&keys,&mouse,Some(&pad),true);s.observe_capture(&keys,&mouse,Some(&pad),true);assert!(!s.blocked());
    }
}
