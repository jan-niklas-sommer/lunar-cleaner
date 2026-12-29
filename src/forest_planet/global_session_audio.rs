//! E270: real current session local presentation on the existing E280 voice
//! controller and approved menu Foley. Never runs a second simulation, pays area,
//! infers heat from a network delta for another actor, or starts music.
use crate::{
    global_preview_audio::{GlobalAudioConfig, GlobalAudioCues, GlobalAudioDecision,
        GlobalAudioFrame, GlobalPreviewAudio, GlobalToolAudioInput},
    global_session_bridge::{GlobalSessionBridge, SessionFrameAuthority},
    global_session_controls::{ControlFrame, ControlsTick},
    pcm::PcmClip,
    preview_coop::HOST_PEER,
    thaw::FrostSurface,
};
use bevy::{audio::Volume, math::DVec3, prelude::*};

/// Read-only snapshot of this actual native dispatch. Not a game input authorizer.
#[derive(Clone, Debug)]
pub struct SessionAudioRead {
    pub generation: u64,
    pub serial: u64,
    pub dt_s: f32,
    pub direction: DVec3,
    pub grounded_distance_m: f64,
    pub grounded: bool,
    pub controls_enabled: bool,
    pub held: bool,
    pub selected_index: usize,
    pub tool_id: String,
    pub pulse_s: f32,
    pub supported: bool,
    pub local_confirmed_change: Option<u64>,
    /// Real negotiated local Guest mode. `guest_confirmed_action` is filled
    /// from the same native visual decision/current scene, never input/ACK.
    pub(crate) guest_action_v8:bool,
    pub(crate) guest_equipment_v9:Option<crate::transport::GuestEquipment>,
    pub(crate) guest_confirmed_action:Option<(u64,bool)>,
}
impl SessionAudioRead {
    /// Caller supplies the monotone native presentation lifetime and dispatch
    /// serial, and actual current snow/scene/menu/capture witness. No clock
    /// or camera prediction creates authoritative sound events.
    pub fn from_confirmed(
        generation: u64,
        serial: u64,
        ready: bool,
        bridge: &GlobalSessionBridge,
        tick: &ControlsTick,
        input: ControlFrame,
    ) -> Option<Self> {
        if generation == 0 || serial == 0 || !ready || tick.session.authority_fault.is_some()
            || bridge.fault().is_some() || bridge.surface().is_none()
        { return None; }
        let dt = tick.session.movement.simulated_dt_s;
        if !dt.is_finite() || !(0.0..=1.0).contains(&dt) { return None; }
        let pose = tick.hud.confirmed_local_pose?;
        let direction = DVec3::from_array(pose.foot_body).try_normalize()?;
        // This baseline has no guest tool authority. Native V8 presentation
        // separately fills actual matched activation evidence, never ACK.
        let local = bridge.economy();
        let confirmed = match &tick.session.authority {
            SessionFrameAuthority::Solo(r)
                if tick.solo_scene.as_ref().is_none_or(|scene| scene.completed_configured_pulses == 0)
                    && r.heat.receipts.iter().any(|r| r.delta.newly_thawed_m2 > 0.0) =>
                bridge.source_sequence().filter(|s| *s > 0),
            SessionFrameAuthority::Host { network, .. } => {
                network.local_action.iter().filter_map(|a| a.as_ref().ok())
                    // Due host-local commit IDs can originate from earlier guest launches.
                    // Do not attribute them to the host voice without original actor proof.
                    .filter(|a| a.credited_m2.is_finite() && a.credited_m2 > 0.0)
                    .filter_map(|a| a.delta.as_ref())
                    .filter(|d| d.accepted.peer == HOST_PEER && d.frost.newly_thawed_m2 > 0.0)
                    .map(|d| d.sequence).max()
            }
            _ => None,
        };
        let enabled = local.is_some() && input.local.controls_enabled
            && !input.local.shop_open && !input.simulation_paused;
        let distance = if local.is_some() && tick.session.grounded_distance_m.is_finite()
            && tick.session.grounded_distance_m >= 0.0 {
            tick.session.grounded_distance_m
        } else { 0.0 };
        let (tool,index,pulse,supported) = local.map_or(("".into(),0,0.,false),|e| {
            let t=e.selected(); (t.id.clone(),e.selected_index(),t.pulse_s,t.supported)
        });
        Some(Self { generation,serial,dt_s:dt as f32,direction,
            grounded_distance_m:distance,grounded:local.is_some() && bridge.runtime().movement().grounded(),
            controls_enabled:enabled,held:enabled && input.local.heat_held,selected_index:index,
            tool_id:tool,pulse_s:pulse,supported,local_confirmed_change:confirmed,guest_action_v8:false,guest_equipment_v9:None,guest_confirmed_action:None })
    }
}

/// One instance per native session presentation owner. Invoke once per frame;
/// absent/foreign read explicitly stops owned voices and clears lifetime.
#[derive(Default)]
pub struct SessionAudioBridge {
    voices: GlobalPreviewAudio,
    generation: Option<u64>,
    last_serial: u64,
    distance_m: f64,
}
impl SessionAudioBridge {
    pub fn clear(&mut self, commands: &mut Commands) {
        self.voices.stop_all(commands);
        self.generation=None; self.last_serial=0; self.distance_m=0.;
    }
    pub fn present(
        &mut self, commands: &mut Commands, clips: &Assets<PcmClip>,
        cues: Option<&GlobalAudioCues>, surface: Option<&FrostSurface>,
        read: Option<&SessionAudioRead>, cfg: GlobalAudioConfig,
    ) -> GlobalAudioDecision {
        let (Some(cues),Some(surface),Some(r))=(cues,surface,read) else {
            self.clear(commands); return GlobalAudioDecision::default();
        };
        if self.generation != Some(r.generation) {
            self.clear(commands); self.generation=Some(r.generation);
        }
        if r.serial<=self.last_serial { return GlobalAudioDecision::default(); }
        let distance=self.distance_m+r.grounded_distance_m;
        if !distance.is_finite() || distance<self.distance_m {
            self.clear(commands); return GlobalAudioDecision::default();
        }
        self.last_serial=r.serial;
        self.distance_m=distance;
        let frame=GlobalAudioFrame{dt_s:r.dt_s,body_direction:r.direction,distance_m:self.distance_m,
            grounded:r.grounded,world_epoch:r.generation,heat:None};
        if let Some(equipment)=r.guest_equipment_v9{
            return self.voices.tick_confirmed_guest_equipment(commands,clips,cues,surface,frame,usize::from(equipment.index),equipment.generation,
                &r.tool_id,r.pulse_s,r.controls_enabled&&r.supported,r.held,r.guest_confirmed_action,cfg);
        }
        if r.guest_action_v8{
            return self.voices.tick_confirmed_guest_action(commands,clips,cues,surface,frame,
                r.controls_enabled&&r.supported&&r.tool_id=="atem",r.pulse_s,r.guest_confirmed_action,cfg);
        }
        self.voices.tick_active(commands,clips,cues,surface,frame,GlobalToolAudioInput{
            controls_enabled:r.controls_enabled,held:r.held,selected_index:r.selected_index,
            tool_id:&r.tool_id,pulse_s:r.pulse_s,supported:r.supported,
            confirmed_change:r.local_confirmed_change,
        },cfg)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuCue { Focus, Activate, Back, Reject, Purchase, ConnectionError }
impl MenuCue {
    fn index(self)->usize { self as usize }
    fn gain(self)->f32 {
        match self { Self::Focus=>0.44,Self::Activate=>0.68,Self::Back=>0.56,
            Self::Reject=>0.77,Self::Purchase=>0.86,Self::ConnectionError=>0.78 }
    }
}
const MENU_CUES:[&str;6]=[
    "audio/menu/focus.wav", "audio/menu/activate.wav", "audio/menu/back.wav",
    "audio/menu/reject.wav", "audio/menu/purchase.wav", "audio/menu/connection_error.wav",
];
#[derive(Resource)]
pub struct SessionMenuCues([Handle<PcmClip>;6]);
impl SessionMenuCues {
    pub fn load_originals(root:&std::path::Path,clips:&mut Assets<PcmClip>)->Result<Self,String>{
        let decoded=MENU_CUES.iter().map(|p|{
            let bytes=std::fs::read(root.join(p)).map_err(|e|format!("{p}: {e}"))?;
            PcmClip::from_wav(&bytes).map_err(|e|format!("{p}: {e}"))
        }).collect::<Result<Vec<_>,_>>()?;
        let handles=decoded.into_iter().map(|cue| clips.add(cue)).collect::<Vec<_>>();
        let handles=handles.try_into().map_err(|_|"incomplete original menu cue bank")?;
        Ok(Self(handles))
    }
}

/// Actual UI navigation or accepted/rejected command results only.
/// Same priority/62ms focus debounce as the established menu audio;
/// at most one short Foley voice. No sound per visual frame or guessed purchase.
#[derive(Default)]
pub struct SessionMenuAudio {
    voice: Option<Entity>,
    last_focus: Option<f64>,
}
impl SessionMenuAudio {
    pub fn stop(&mut self, commands:&mut Commands){
        if let Some(e)=self.voice.take(){ commands.entity(e).try_despawn(); }
        self.last_focus=None;
    }
    pub fn present(&mut self,commands:&mut Commands,cues:&SessionMenuCues,observed:&[MenuCue],now:f64,ui_gain:f32){
        if !now.is_finite() || !ui_gain.is_finite() || !(0.0..=1.0).contains(&ui_gain) || ui_gain==0.{
            self.stop(commands); return;
        }
        if self.last_focus.is_some_and(|last|now<last){self.stop(commands);}
        let cue=[MenuCue::ConnectionError,MenuCue::Reject,MenuCue::Purchase,MenuCue::Back,MenuCue::Activate]
            .into_iter().find(|c|observed.contains(c))
            .or_else(|| (observed.contains(&MenuCue::Focus)
                && self.last_focus.is_none_or(|last|now-last>=0.062)).then_some(MenuCue::Focus));
        let Some(cue)=cue else {return;};
        if let Some(e)=self.voice.take(){commands.entity(e).try_despawn();}
        self.last_focus=Some(now);
        self.voice=Some(commands.spawn((
            AudioPlayer(cues.0[cue.index()].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cue.gain()*ui_gain)),
        )).id());
    }
}
