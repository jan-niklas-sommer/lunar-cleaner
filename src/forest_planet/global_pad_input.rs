//! Native Forest pad sample for the ONE existing RuntimeInput/ControlFrame.
//! Same default E121 bindings and radial deadzone; no key synthesis, purchase,
//! network command, camera, tool cadence or simulation owner.
use crate::{global_gameplay_runtime::RuntimeInput, global_movement::MovementInput};
use bevy::prelude::*;
use crate::control_settings::{ControlAction as A,ControlSettings};

pub const DEFAULT_FOREST_PAD_DEADZONE: f32=0.18;
fn radial(raw:Vec2,deadzone:f32)->Vec2{
    if !raw.is_finite() || !deadzone.is_finite() || !(0.0..=0.45).contains(&deadzone){
        return Vec2::ZERO;
    }
    let len=raw.length();
    if !len.is_finite() || len<=deadzone{return Vec2::ZERO;}
    raw/len*((len.min(1.0)-deadzone)/(1.0-deadzone))
}

#[derive(Clone,Copy,Debug,Default)]
pub struct NativePadFrame {
    pub movement:MovementInput,
    pub heat_held:bool,
    pub jump_held:bool,
    /// Real actor-local shop modal controls, separate from gameplay jump/back.
    pub menu_activate:bool,
    pub menu_back:bool,
    pub previous_tool:bool,
    pub next_tool:bool,
    pub pause:bool,
    pub open_journal:bool,
    pub open_map:bool,
    pub open_shop:bool,
    pub interact:bool,
    pub back:bool,
    /// Explicit second local actor membership edge, never produced by the
    /// historical ordinary/menu/Fleet sample paths.
    pub split_join_leave:bool,
    pub wants_capture:bool,
}
impl NativePadFrame {
    /// One actual caller merges with already validated local input. Keys have
    /// movement priority, mouse look priority. Modal actions and catalog
    /// selection are issued explicitly by the current Session native owner.
    pub fn merge_movement(self, mut input:RuntimeInput)->RuntimeInput{
        if !input.controls_enabled || input.shop_open { return input; }
        if input.movement.forward==0. && input.movement.right==0.{
            input.movement.forward=self.movement.forward;
            input.movement.right=self.movement.right;
        }
        if input.movement.yaw_rad==0. && input.movement.pitch_rad==0.{
            input.movement.yaw_rad=self.movement.yaw_rad;
            input.movement.pitch_rad=self.movement.pitch_rad;
        }
        input.movement.sprint|=self.movement.sprint;
        input.movement.crouch|=self.movement.crouch;
        input.movement.jump_pressed|=self.movement.jump_pressed;
        input.heat_held|=self.heat_held;
        input
    }
}

/// Only actual accepted fieldbook navigation edges, never local gameplay.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct NativeMenuPadFrame {pub up:bool,pub down:bool,pub activate:bool,pub back:bool}
#[derive(Resource,Default)]
pub struct NativePadInput {
    selected:Option<Entity>,
    armed:bool,
    mapping_revision:Option<u64>,
}
impl NativePadInput {
    pub fn reset(&mut self){ self.selected=None; self.armed=false;self.mapping_revision=None; }
    /// A capture, settings revision or explicit device transition must pass
    /// the same full physical neutral gate (including unbound buttons).
    fn settings_current(&mut self,settings:Option<&ControlSettings>)->bool{
        let revision=settings.map(ControlSettings::revision);
        if self.mapping_revision!=revision{self.mapping_revision=revision;self.disarm();}
        if settings.is_some_and(ControlSettings::blocked){self.disarm();return false;}
        true
    }
    /// A real keyboard/mouse/modal transition keeps the accepted device
    /// identity but requires all its controls to become neutral again.
    pub fn disarm(&mut self){self.armed=false;}
    /// Callers may use this identity only together with a frame actually
    /// returned by a sample for its actual context, never arbitrary first pad.
    pub fn accepted_entity(&self)->Option<Entity>{self.selected}
    /// The map is itself the current modal owner. Reuse this same neutral
    /// gate exactly once, but return only exit/navigation edges; all movement,
    /// trigger, shop and pause actions are discarded before leaving this API.
    pub fn sample_map_navigation<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,
        focused:bool,ready:bool,dt_s:f64,deadzone:f32)->Option<NativePadFrame> {
        let frame=self.sample(pads,focused,ready,false,dt_s,deadzone)?;
        if frame.open_map||frame.back {self.armed=false;}
        Some(NativePadFrame {open_map:frame.open_map,back:frame.back,..default()})
    }

    /// Real visible fieldbook context (also before a world exists). Exactly
    /// the same accepted device and full neutral gate as foot/map/Fleet. It
    /// cannot produce Start/Map/Shop/movement/heat or a second local action.
    pub fn sample_menu_navigation<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,
        focused:bool,ready:bool,dt_s:f64,deadzone:f32)->Option<NativeMenuPadFrame>{
        if !self.settings_current(None){return None;}
        let (pad,_)=self.select_armed(pads,focused,ready,false,dt_s,deadzone)?;
        use GamepadButton as B;
        Some(NativeMenuPadFrame{up:pad.just_pressed(B::DPadUp),down:pad.just_pressed(B::DPadDown),
            activate:pad.just_pressed(B::South),back:pad.just_pressed(B::East)})
    }

    /// The existing input owner calls once per native frame with actual focused
    /// window/current playable scene and no modal/fleet ownership. Re-arm only
    /// after neutral release, including a newly connected controller, so a held
    /// heat/jump cannot leak through closing a menu, loading or focus loss.
    ///
    /// The caller consumes modal edges (Pause > Map > Shop > movement) once
    /// before the ordinary keyboard/mouse filter and one existing bridge tick.
    pub fn sample<'a>(
        &mut self, pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,
        focused:bool, gameplay_ready:bool, modal_or_fleet:bool, dt_s:f64,
        deadzone:f32,
    )->Option<NativePadFrame>{
        self.sample_inner(pads,focused,gameplay_ready,modal_or_fleet,dt_s,deadzone,false,false,false,None)
    }
    /// A real Fleet seat/service owns these raw edges, not the foot modal
    /// bindings. Reuse its same device/neutral gate without reinterpreting
    /// Start/DPad actions as Pause/Map/Shop or leaking foot movement.
    pub fn sample_fleet<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,
        focused:bool,ready:bool,modal:bool,dt_s:f64,deadzone:f32)->Option<NativePadFrame>{
        self.sample_inner(pads,focused,ready,modal,dt_s,deadzone,true,false,false,None)
    }
    /// Explicit actor input from exactly one independently assigned device.
    /// Select requests membership and consumes the entire frame; held input
    /// after reconnect/role transitions is neutral-gated as before.
    pub fn sample_split_actor<'a>(&mut self,pad:Option<(Entity,&'a Gamepad)>,focused:bool,ready:bool,modal:bool,
        dt_s:f64,deadzone:f32)->Option<NativePadFrame>{
        self.sample_inner(pad,focused,ready,modal,dt_s,deadzone,false,true,false,None)
    }
    /// Mapped routes use the same device identity and physical neutral gate;
    /// callers supply only currently eligible physical devices (P1/P2 distinct).
    pub fn sample_mapped<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,focused:bool,ready:bool,modal:bool,dt_s:f64,settings:&ControlSettings)->Option<NativePadFrame>{
        self.sample_inner(pads,focused,ready,modal,dt_s,settings.pad_deadzone(),false,false,false,Some(settings))
    }
    pub fn sample_fleet_mapped<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,focused:bool,ready:bool,modal:bool,dt_s:f64,settings:&ControlSettings)->Option<NativePadFrame>{
        self.sample_inner(pads,focused,ready,modal,dt_s,settings.pad_deadzone(),true,false,false,Some(settings))
    }
    pub fn sample_split_mapped<'a>(&mut self,pad:Option<(Entity,&'a Gamepad)>,focused:bool,ready:bool,modal:bool,shop_open:bool,dt_s:f64,settings:&ControlSettings)->Option<NativePadFrame>{
        self.sample_inner(pad,focused,ready,modal,dt_s,settings.pad_deadzone(),false,true,shop_open,Some(settings))
    }
    pub fn sample_map_mapped<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,focused:bool,ready:bool,dt_s:f64,settings:&ControlSettings)->Option<NativePadFrame>{
        if !self.settings_current(Some(settings)){return None;}
        let (pad,_)=self.select_armed(pads,focused,ready,false,dt_s,settings.pad_deadzone())?;
        let open_map=settings.pad_just_pressed(A::OpenMap,pad);
        let back=settings.pad_just_pressed(A::MenuBack,pad)||settings.pad_just_pressed(A::Back,pad);
        if open_map||back{self.disarm();}
        Some(NativePadFrame{open_map,back,..default()})
    }
    pub fn sample_menu_mapped<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,focused:bool,ready:bool,dt_s:f64,settings:&ControlSettings)->Option<NativeMenuPadFrame>{
        if !self.settings_current(Some(settings)){return None;}
        let (pad,_)=self.select_armed(pads,focused,ready,false,dt_s,settings.pad_deadzone())?;
        Some(NativeMenuPadFrame{up:settings.pad_just_pressed(A::MenuUp,pad),down:settings.pad_just_pressed(A::MenuDown,pad),
            activate:settings.pad_just_pressed(A::MenuActivate,pad),back:settings.pad_just_pressed(A::MenuBack,pad)})
    }
    fn sample_inner<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,
        focused:bool,gameplay_ready:bool,modal_or_fleet:bool,dt_s:f64,deadzone:f32,fleet:bool,split_actor:bool,split_shop:bool,settings:Option<&ControlSettings>)->Option<NativePadFrame>{
        if !self.settings_current(settings){return None;}
        let (pad,activity)=self.select_armed(pads,focused,gameplay_ready,modal_or_fleet,dt_s,deadzone)?;
        if fleet {return Some(NativePadFrame::default());}
        use GamepadButton as B;
        let held=|a,b|settings.map_or_else(||pad.pressed(b),|s|s.pad_pressed(a,pad));
        let edge=|a,b|settings.map_or_else(||pad.just_pressed(b),|s|s.pad_just_pressed(a,pad));
        let menu_activate=split_shop&&edge(A::MenuActivate,B::South);
        let menu_back=split_shop&&edge(A::MenuBack,B::East);
        let menu_up=split_shop&&edge(A::MenuUp,B::DPadUp);
        let menu_down=split_shop&&edge(A::MenuDown,B::DPadDown);
        let menu_edge=menu_activate||menu_back||menu_up||menu_down;
        if split_actor&&!menu_edge&&edge(A::SplitJoinLeave,B::Select){
            self.armed=false;
            return Some(NativePadFrame{split_join_leave:true,..Default::default()});
        }
        let (l,r)=settings.map_or_else(||(radial(pad.left_stick(),deadzone),radial(pad.right_stick(),deadzone)),|s|s.sticks(pad));
        let pause=!menu_edge&&edge(A::Pause,B::Start);
        // A separate shop context does not fire a rebinding of MenuActivate
        // as a jump/tool/modal toggle. Its visible modal controls take priority.
        let open_journal=!split_shop&&!pause&&settings.is_some_and(|s|s.pad_just_pressed(A::OpenJournal,pad));
        let open_map=!split_shop&&!pause&&!open_journal&&edge(A::OpenMap,B::DPadUp);
        let open_shop=!menu_edge&&!pause&&!open_journal&&!open_map&&edge(A::OpenShop,B::DPadRight);
        if pause || open_journal || open_map || open_shop{
            self.armed=false;
            return Some(NativePadFrame{pause,open_journal,open_map,open_shop,wants_capture:true,..Default::default()});
        }
        let previous=!menu_activate&&!menu_back&&(if menu_up||menu_down{menu_up}else{edge(A::PreviousTool,B::LeftTrigger)});
        let next=!menu_activate&&!menu_back&&(if menu_up||menu_down{menu_down}else{edge(A::NextTool,B::RightTrigger)});
        if split_shop{
            return Some(NativePadFrame{previous_tool:previous&&!next,next_tool:next&&!previous,
                menu_activate,menu_back,..default()});
        }
        // Existing E121 base 2 rad/s with actual configured sensitivity,
        // optional pitch inversion and unchanged 50ms rendered-look cap.
        let look=2.0*dt_s.min(0.05)*settings.map_or(1.,|s|f64::from(s.pad_look_sensitivity()));
        let pitch_sign=if settings.is_some_and(ControlSettings::invert_y){-1.}else{1.};
        Some(NativePadFrame{
            movement:MovementInput{
                forward:f64::from(l.y),right:f64::from(l.x),
                sprint:held(A::Sprint,B::LeftThumb),jump_pressed:edge(A::Jump,B::South),
                crouch:settings.is_some_and(|s|s.pad_pressed(A::Crouch,pad)),
                yaw_rad:f64::from(r.x)*look,pitch_rad:f64::from(r.y)*look*pitch_sign,
                ..Default::default()
            },
            heat_held:held(A::Heat,B::RightTrigger2),jump_held:held(A::Jump,B::South),
            previous_tool:previous&&!next,next_tool:next&&!previous,
            interact:edge(A::Interact,B::West),back:edge(A::Back,B::East),split_join_leave:false,
            wants_capture:activity,
            ..Default::default()
        })
    }
    fn select_armed<'a>(&mut self,pads:impl IntoIterator<Item=(Entity,&'a Gamepad)>,focused:bool,
        gameplay_ready:bool,modal_or_fleet:bool,dt_s:f64,deadzone:f32)->Option<(&'a Gamepad,bool)>{
        if !focused || !gameplay_ready || modal_or_fleet || !dt_s.is_finite() || dt_s<0.
            || !deadzone.is_finite() || !(0.0..=0.45).contains(&deadzone){
            self.armed=false;
            return None;
        }
        let pads=pads.into_iter().collect::<Vec<_>>();
        let current=pads.iter().find(|(e,_)|Some(*e)==self.selected).copied();
        let activity=|p:&Gamepad| {
            radial(p.left_stick(),deadzone)!=Vec2::ZERO
                || radial(p.right_stick(),deadzone)!=Vec2::ZERO
                || p.get_pressed().next().is_some() || p.get_just_pressed().next().is_some()
                || [GamepadButton::LeftTrigger2,GamepadButton::RightTrigger2].into_iter()
                    .any(|b|p.get(b).is_some_and(|v|v.is_finite()&&v>0.12))
        };
        let chosen=match current {
            Some(p) if activity(p.1)=>Some(p),
            Some(p)=>pads.iter().filter(|(_,pad)|activity(pad))
                .min_by_key(|(e,_)|e.to_bits()).copied().or(Some(p)),
            None=>pads.iter().filter(|(_,pad)|activity(pad))
                .min_by_key(|(e,_)|e.to_bits()).copied()
                .or_else(||pads.iter().min_by_key(|(e,_)|e.to_bits()).copied()),
        };
        let Some((entity,pad))=chosen else{self.reset();return None;};
        if self.selected!=Some(entity){self.selected=Some(entity); self.armed=false;}
        if !pad.left_stick().is_finite() || !pad.right_stick().is_finite() {
            self.armed=false;
            return None;
        }
        let trigger_values=[GamepadButton::LeftTrigger2,GamepadButton::RightTrigger2];
        if trigger_values.iter().any(|button|pad.get(*button).is_some_and(|v|!v.is_finite())) {
            self.armed=false;
            return None;
        }
        if !self.armed{
            // Same neutral analogue release threshold as E121, not merely
            // below Bevy's digital RT threshold. No held trigger through modal.
            let triggers_neutral=trigger_values.iter().all(|button|pad.get(*button).is_none_or(|v|v<=0.12));
            if !activity(pad) && triggers_neutral {self.armed=true;}
            return None;
        }
        Some((pad,activity(pad)))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn one_neutral_gate_for_fieldbook_and_gameplay_even_before_a_session(){
        use GamepadButton as B;
        let mut world=World::new();let a=world.spawn_empty().id();let b=world.spawn_empty().id();
        let mut p=Gamepad::default();let mut second=Gamepad::default();let mut input=NativePadInput::default();
        let dt=0.016;let d=DEFAULT_FOREST_PAD_DEADZONE;
        assert!(input.sample_menu_navigation([(a,&p)],true,true,dt,d).is_none()); // neutral arms
        p.digital_mut().press(B::South);
        assert!(input.sample_menu_navigation([(a,&p)],true,true,dt,d).unwrap().activate);
        assert!(input.sample_menu_navigation([(a,&p)],false,true,dt,d).is_none()); // focus loss
        assert!(input.sample_menu_navigation([(a,&p)],true,true,dt,d).is_none()); // held A never re-arms
        p.digital_mut().release(B::South);p.digital_mut().clear();
        assert!(input.sample_menu_navigation([(a,&p)],true,true,dt,d).is_none());
        second.digital_mut().press(B::East);
        assert!(input.sample_menu_navigation([(a,&p),(b,&second)],true,true,dt,d).is_none()); // different device must release
        second.digital_mut().release(B::East);second.digital_mut().clear();
        assert!(input.sample_menu_navigation([(b,&second)],true,true,dt,d).is_none());
        second.digital_mut().press(B::DPadDown);
        assert!(input.sample_menu_navigation([(b,&second)],true,true,dt,d).unwrap().down);
        input.disarm();assert!(input.sample([(b,&second)],true,true,false,dt,d).is_none()); // same gate entering gameplay
        second.digital_mut().release(B::DPadDown);second.digital_mut().clear();
        assert!(input.sample([(b,&second)],true,true,false,dt,d).is_none());
        second.digital_mut().press(B::South);
        assert!(input.sample([(b,&second)],true,true,false,dt,d).unwrap().movement.jump_pressed);
    }
    #[test]fn mapped_split_modal_confirm_is_not_a_jump_or_heat(){
        let mut world=World::new();let entity=world.spawn_empty().id();let mut pad=Gamepad::default();
        let settings=ControlSettings::default();let mut input=NativePadInput::default();
        assert!(input.sample_split_mapped(Some((entity,&pad)),true,true,false,true,0.016,&settings).is_none());
        let confirm=settings.pad_button(A::MenuActivate).expect("default menu confirm");pad.digital_mut().press(confirm);
        let frame=input.sample_split_mapped(Some((entity,&pad)),true,true,false,true,0.016,&settings).expect("neutral-armed modal");
        assert!(frame.menu_activate);assert!(!frame.movement.jump_pressed);assert!(!frame.heat_held);
        input.disarm();assert!(input.sample_split_mapped(Some((entity,&pad)),true,true,false,false,0.016,&settings).is_none());
    }
    #[test]fn radial_rejects_bad_and_ignores_small_drift(){
        assert_eq!(radial(Vec2::new(0.15,0.),0.18),Vec2::ZERO);
        assert_eq!(radial(Vec2::new(f32::NAN,0.),0.18),Vec2::ZERO);
        assert!((radial(Vec2::X,0.18).length()-1.0).abs()<1e-6);
    }
    #[test]fn merge_never_overrides_existing_modal_or_keyboard(){
        let frame=NativePadFrame{movement:MovementInput{forward:1.,yaw_rad:0.1,..Default::default()},heat_held:true,..Default::default()};
        let mut input=RuntimeInput::default();
        input.shop_open=true;
        assert_eq!(frame.merge_movement(input),input);
        input.shop_open=false;input.movement.right=-1.;input.movement.yaw_rad=0.2;
        let result=frame.merge_movement(input);
        assert_eq!(result.movement.right,-1.);
        assert_eq!(result.movement.forward,0.);
        assert_eq!(result.movement.yaw_rad,0.2);
        assert!(result.heat_held);
    }
}
