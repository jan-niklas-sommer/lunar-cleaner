//! Native sphere-preview audio: approved E225 PCM ambience, actual movement contact
//! and the shared one-voice thermal adapter. No audio assets are generated here.
//! The caller owns movement/heat authority; there is no camera-space or key-hold
//! dependency and no artificial frost/thermal receipt.
use crate::{
    pcm::PcmClip,
    preview_audio::{HeatAudioDecision, HeatPlayback, MeltVoice, PreviewHeatAudio},
    preview_economy::ToolUse,
    thaw::FrostSurface,
};
use bevy::{asset::AssetId, audio::Volume, math::DVec3, prelude::*};
use std::{collections::BTreeMap, path::Path};

// E225 Foley round 4 #93: actual short forest wind, not generated at runtime.
pub const ORIGINAL_WIND: &str = "audio/ice_layers/forest_wind.wav";
// E225 Foley round 4 #19: the approved snow stomp/crunch, not #53.
pub const ORIGINAL_SNOW_STEP: &str = "audio/world/step_ice.wav";
// E225 Foley round 4 #20: distinct dry ground footfall.
pub const ORIGINAL_GROUND_STEP: &str = "audio/world/step_ground.wav";
// E280 uses these existing approved source clips, not generated substitutes.
pub const ORIGINAL_IGNITION: &str = "audio/tools/feuerzeug_ignite.wav";
pub const ORIGINAL_MELT_HISS: &str = "audio/tools/ice_hiss.wav";

// E225 Foley round 4 #01–10: direct-heat tool bank. The preview has no
// implemented projectile mechanics; do not substitute a generic burner or
// replay the projectile sound on a direct receipt. E263 owns the ignition
// transition and separate projectile/impact routing.
pub const APPROVED_DIRECT_TOOLS: [(&str, &str); 10] = [
    ("atem", "audio/tools/atem.wav"),
    ("feuerstock", "audio/tools/feuerstock.wav"),
    ("feuerzeug", "audio/tools/feuerzeug.wav"),
    ("sturmfeuerzeug", "audio/tools/sturmfeuerzeug.wav"),
    ("bunsenbrenner", "audio/tools/bunsenbrenner.wav"),
    ("unkrautbrenner", "audio/tools/unkrautbrenner.wav"),
    (
        "doppel_unkrautbrenner",
        "audio/tools/doppel_unkrautbrenner.wav",
    ),
    ("flammenwerfer", "audio/tools/flammenwerfer.wav"),
    (
        "grosser_flammenwerfer",
        "audio/tools/grosser_flammenwerfer.wav",
    ),
    ("lava_gun", "audio/tools/lava_gun.wav"),
];

#[derive(Resource, Clone)]
pub struct GlobalAudioCues {
    pub wind: Handle<PcmClip>,
    pub snow: Handle<PcmClip>,
    pub ground: Handle<PcmClip>,
    pub ignition: Handle<PcmClip>,
    pub melt_hiss: Handle<PcmClip>,
    tools: BTreeMap<&'static str, Handle<PcmClip>>,
}
impl GlobalAudioCues {
    /// Load precisely the approved E225 tracked files from the same runtime
    /// asset root used by the local preview. Decode the complete required bank
    /// before inserting any handles so a missing/corrupt clip cannot leave a
    /// partially registered bank. No placeholder or external substitution.
    pub fn load_originals(root: &Path, clips: &mut Assets<PcmClip>) -> Result<Self, String> {
        let read = |path: &str| {
            let bytes = std::fs::read(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
            PcmClip::from_wav(&bytes).and_then(|clip| clip.with_variants(path)).map_err(|e| format!("{path}: {e}"))
        };
        let wind = read(ORIGINAL_WIND)?;
        let snow = read(ORIGINAL_SNOW_STEP)?;
        let ground = read(ORIGINAL_GROUND_STEP)?;
        let ignition = read(ORIGINAL_IGNITION)?;
        let melt_hiss = read(ORIGINAL_MELT_HISS)?;
        let tools = APPROVED_DIRECT_TOOLS
            .iter()
            .map(|&(id, path)| read(path).map(|p| (id, p)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            wind: clips.add(wind),
            snow: clips.add(snow),
            ground: clips.add(ground),
            ignition: clips.add(ignition),
            melt_hiss: clips.add(melt_hiss),
            tools: tools
                .into_iter()
                .map(|(id, clip)| (id, clips.add(clip)))
                .collect(),
        })
    }

    /// Exact profile ID, deliberately no generic fallback for unknown IDs.
    pub fn tool(&self, id: &str) -> Option<&Handle<PcmClip>> {
        self.tools.get(id)
    }
}
/// Native presentation group scales, excluding the existing GlobalVolume.
/// Historical callers leave this absent; none of their proof gains change.
#[derive(Clone,Copy,Debug)]
pub struct NativeWorldGains{pub tools:f32,pub ambience:f32}
impl NativeWorldGains{
    fn bounded(v:f32)->f32{if v.is_finite()&&(0. ..=1.).contains(&v){v}else{0.}}
}
/// Presentation settings, not speed/heat balancing. May be varied by movement
/// mode without changing actual motion or the canonical frost mask.
#[derive(Clone, Copy, Debug)]
pub struct GlobalAudioConfig {
    pub stride_m: f64,
    pub min_step_gap_s: f32,
    pub snow_threshold: u8,
    pub wind_gain: f32,
    pub step_gain: f32,
    pub heat_gain: f32,
    pub native_mix:Option<NativeWorldGains>,
}
impl Default for GlobalAudioConfig {
    fn default() -> Self {
        Self {
            stride_m: 1.35,
            min_step_gap_s: 0.16,
            snow_threshold: 102,
            wind_gain: 0.15,
            step_gain: 0.20,
            heat_gain: 0.12,
            native_mix:None,
        }
    }
}
impl GlobalAudioConfig{
    fn tool_scale(self)->f32{self.native_mix.map_or(1.,|g|NativeWorldGains::bounded(g.tools))}
    fn ambient_scale(self)->f32{self.native_mix.map_or(1.,|g|NativeWorldGains::bounded(g.ambience))}
    fn local_heat(self)->f32{self.heat_gain*self.tool_scale()}
    fn local_hiss(self,base:f32)->f32{base*self.tool_scale()}
    fn local_wind(self)->f32{self.wind_gain*self.ambient_scale()}
    fn local_step(self)->f32{self.step_gain*self.ambient_scale()}
}
#[derive(Clone, Copy, Debug)]
pub struct HeatContact<'a> {
    /// Actual confirmed authoritative frost revision. Remote/stale/invalid
    /// contact must set valid_contact=false, even if a key is still held.
    pub revision: u64,
    pub valid_contact: bool,
    pub tool_id: &'a str,
    pub pulse_s: f32,
    /// Optional handle hint; None selects the exact approved bank entry,
    /// while an explicitly supplied mismatching handle stops the voice.
    pub cue: Option<&'a Handle<PcmClip>>,
}
#[derive(Clone, Copy, Debug)]
pub struct GlobalAudioFrame<'a> {
    pub dt_s: f32,
    pub body_direction: DVec3,
    /// Monotonic cumulative *accepted* walk distance, not intended speed.
    pub distance_m: f64,
    pub grounded: bool,
    /// Increment only for a newly loaded/replaced world, never camera rebase.
    pub world_epoch: u64,
    pub heat: Option<HeatContact<'a>>,
}
/// Local input/activation, deliberately separate from authoritative frost
/// contact. Caller must disable controls in menu/shop, when driving, when
/// unfocused, or on spectator/remote input. No new gameplay or payment path.
#[derive(Clone, Copy, Debug)]
pub struct GlobalToolAudioInput<'a> {
    pub controls_enabled: bool,
    pub held: bool,
    pub selected_index: usize,
    pub tool_id: &'a str,
    pub pulse_s: f32,
    pub supported: bool,
    /// A newly confirmed, locally attributed positive-change receipt sequence.
    /// None on miss, air, exposed ground, remote changes or repeated/no-op heat.
    pub confirmed_change: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootSurface {
    Snow,
    Ground,
}
#[derive(Debug, Default)]
pub struct GlobalAudioDecision {
    pub wind_started: bool,
    pub step: Option<FootSurface>,
    pub heat: HeatAudioDecision,
}

#[derive(Default)]
struct FootstepCadence {
    previous: Option<(DVec3, f64, u64)>,
    stride_phase_m: f64,
    cooldown_s: f32,
}
#[derive(Default)]
struct FootstepDecision {
    point: Option<DVec3>,
    reset: bool,
}
impl FootstepCadence {
    fn tick(
        &mut self,
        frame: GlobalAudioFrame<'_>,
        radius: f64,
        cfg: GlobalAudioConfig,
    ) -> FootstepDecision {
        let valid_dt = frame.dt_s.is_finite() && frame.dt_s >= 0.;
        let direction = frame.body_direction.try_normalize();
        let valid = valid_dt
            && frame.distance_m.is_finite()
            && frame.distance_m >= 0.
            && direction.is_some()
            && radius.is_finite()
            && radius > 0.
            && cfg.stride_m.is_finite()
            && cfg.stride_m >= 0.1
            && cfg.stride_m <= 20.
            && cfg.min_step_gap_s.is_finite()
            && cfg.min_step_gap_s >= 0.05
            && cfg.min_step_gap_s <= 5.;
        self.cooldown_s = (self.cooldown_s - if valid_dt { frame.dt_s } else { 0. }).max(0.);
        if !valid {
            self.previous = None;
            self.stride_phase_m = 0.;
            return FootstepDecision {
                reset: true,
                ..Default::default()
            };
        }
        let d = direction.unwrap();
        let prev = self
            .previous
            .replace((d, frame.distance_m, frame.world_epoch));
        let Some((old, dist, epoch)) = prev else {
            self.stride_phase_m = 0.;
            return FootstepDecision {
                reset: true,
                ..Default::default()
            };
        };
        let walked = frame.distance_m - dist;
        // Reject cheap invalid transitions before evaluating the arc.
        // An identical normalized direction has exactly zero spherical arc;
        // no trigonometry is needed in the common standing/rebase frame.
        // Reject teleports, world resets and impossible direction/distance
        // disagreement. A camera-origin shift leaves both inputs untouched.
        // Tolerance allows numerical jitter and multiple accepted substeps.
        if epoch != frame.world_epoch
            || walked < 0.
            || !frame.grounded
            || walked > frame.dt_s as f64 * 20. + 0.20
        {
            self.stride_phase_m = 0.;
            return FootstepDecision {
                reset: true,
                ..Default::default()
            };
        }
        if old == d {
            return FootstepDecision::default();
        }
        let arc = old.cross(d).length().atan2(old.dot(d)) * radius;
        if arc > walked * 1.25 + 0.12 {
            self.stride_phase_m = 0.;
            return FootstepDecision { reset: true, ..Default::default() };
        }
        if walked <= 1e-8 || arc <= 1e-8 {
            return FootstepDecision::default();
        }
        let total = self.stride_phase_m + walked;
        if total < cfg.stride_m {
            self.stride_phase_m = total;
            return FootstepDecision::default();
        }
        // Coalesce all completed strides in a stalled frame to the latest
        // physical contact. No queued extra footfalls after stopping.
        self.stride_phase_m = total.rem_euclid(cfg.stride_m);
        if self.cooldown_s > 1e-5 {
            return FootstepDecision::default();
        }
        let fraction = (1. - self.stride_phase_m / walked).clamp(0., 1.);
        let point = old.lerp(d, fraction).try_normalize().unwrap_or(d);
        self.cooldown_s = cfg.min_step_gap_s;
        FootstepDecision {
            point: Some(point),
            reset: false,
        }
    }
}
fn surface_at(mask: &FrostSurface, dir: DVec3, threshold: u8) -> Option<FootSurface> {
    let f = mask.frost_at(dir)?;
    Some(if f > threshold {
        FootSurface::Snow
    } else {
        FootSurface::Ground
    })
}
fn valid_gain(gain: f32) -> bool {
    gain.is_finite() && gain > 0. && gain <= 1.
}
fn stop(commands: &mut Commands, entity: &mut Option<Entity>) {
    if let Some(e) = entity.take() {
        commands.entity(e).try_despawn();
    }
}

/// At most one ambient LOOP, one short step DESPAWN, and the shared one-voice
/// thermal controller. A changed/missing cue or mute can stop safely even if
/// an actual audio-thread one-shot already despawned its entity.
#[derive(Default)]
pub struct GlobalPreviewAudio {
    cadence: FootstepCadence,
    wind: Option<Entity>,
    wind_signature: Option<(AssetId<PcmClip>, f32)>,
    foot: Option<Entity>,
    heat: PreviewHeatAudio,
    action: ToolUse,
    melt: MeltVoice,
    melt_gain:f32,
    ignition: Option<Entity>,
    activation_mode: Option<bool>,
    confirmed_revision: Option<u64>,
    // Object marks are authoritative visual-only revisions, not paid ground
    // source sequences. Separate monotone frontier, same audible channels.
    confirmed_object_revision: Option<u64>,
    guest_action_serial:u64,
    guest_equipment_key:Option<(usize,u64)>,guest_equipment_tail_s:f32,
    epoch: Option<u64>,
}
impl GlobalPreviewAudio {
    /// Explicit teardown for actual world/session loss, even without a surface.
    /// Drop every owned entity, then reset local presentation history.
    pub fn stop_all(&mut self, commands:&mut Commands) {
        stop(commands,&mut self.wind);
        stop(commands,&mut self.foot);
        stop(commands,&mut self.ignition);
        self.heat.stop_all(commands);
        self.melt.stop_all(commands);
        *self=Self::default();
    }

    /// Absolute sink level remains a native output concern. Return only
    /// these five existing owned entities with their true LOCAL gains, not
    /// an extra voice, phase restart, or globally scanning mixer.
    pub(crate) fn live_targets(&self,cfg:GlobalAudioConfig)->[Option<(Entity,f32)>;5]{
        [self.wind.map(|e|(e,cfg.local_wind())),self.foot.map(|e|(e,cfg.local_step())),
            self.heat.voice_entity().map(|e|(e,cfg.local_heat())),
            self.melt.voice_entity().map(|e|(e,self.melt_gain)),self.ignition.map(|e|(e,cfg.local_heat()))]
    }
    pub fn tick(
        &mut self,
        commands: &mut Commands,
        clips: &Assets<PcmClip>,
        cues: &GlobalAudioCues,
        mask: &FrostSurface,
        frame: GlobalAudioFrame<'_>,
        cfg: GlobalAudioConfig,
    ) -> GlobalAudioDecision {
        let mut decision = self.tick_ambient(commands, clips, cues, mask, frame, cfg);
        let same_world = self.begin_tool_mode(commands, clips, cues, frame.world_epoch, false);
        let contact = frame.heat.unwrap_or(HeatContact {
            revision: 0,
            valid_contact: false,
            tool_id: "",
            pulse_s: 0.,
            cue: None,
        });
        let cue = cues
            .tool(contact.tool_id)
            .filter(|h| contact.cue.is_none_or(|hint| hint.id() == h.id()))
            .and_then(|h| clips.get(h).map(|p| (h, p.seconds())));
        decision.heat = self.heat.tick(
            commands,
            frame.dt_s,
            same_world && contact.valid_contact,
            contact.revision,
            contact.tool_id,
            contact.pulse_s,
            cue,
            cfg.local_heat(),
        );
        decision
    }

    /// Advance only actual locally attributed positive source frontiers. A
    /// temporarily unavailable presentation may consume a new revision silently;
    /// resuming never replays it or drives the physical activation clock.
    pub(crate) fn observe_local_revisions(&mut self,ground:Option<u64>,object:Option<u64>)->bool {
        let ground_changed=ground.is_some_and(|r|r>0&&self.confirmed_revision.is_none_or(|p|r>p));
        if let Some(rev)=ground{self.confirmed_revision=Some(self.confirmed_revision.map_or(rev,|old|old.max(rev)));}
        let object_changed=object.is_some_and(|r|r>0&&self.confirmed_object_revision.is_none_or(|p|r>p));
        if let Some(rev)=object{self.confirmed_object_revision=Some(self.confirmed_object_revision.map_or(rev,|old|old.max(rev)));}
        ground_changed||object_changed
    }

    /// E280 local activation/confirmed contact split. This is the native globe
    /// entry's preferred interface. Existing `tick` remains a compatibility
    /// path, with its intentionally old contact-gated semantics.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_active(
        &mut self,
        commands: &mut Commands,
        clips: &Assets<PcmClip>,
        cues: &GlobalAudioCues,
        mask: &FrostSurface,
        frame: GlobalAudioFrame<'_>,
        input: GlobalToolAudioInput<'_>,
        cfg: GlobalAudioConfig,
    ) -> GlobalAudioDecision {
        self.tick_active_with_object_revision(commands,clips,cues,mask,frame,input,None,cfg)
    }

    /// Same one direct activation and original melt voice. Only the native
    /// confirmed local-object adapter may provide a separate actual local
    /// positive mark revision. Old ground-only callers remain unchanged.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_active_with_object_revision(
        &mut self, commands:&mut Commands,clips:&Assets<PcmClip>,cues:&GlobalAudioCues,
        mask:&FrostSurface,frame:GlobalAudioFrame<'_>,input:GlobalToolAudioInput<'_>,
        confirmed_object_revision:Option<u64>,cfg:GlobalAudioConfig,
    )->GlobalAudioDecision{
        let mut decision = self.tick_ambient(commands, clips, cues, mask, frame, cfg);
        self.begin_tool_mode(commands, clips, cues, frame.world_epoch, true);
        self.clear_guest_equipment_mode(commands);
        let cue = cues
            .tool(input.tool_id)
            .and_then(|h| clips.get(h).map(|p| (h, p.seconds())));
        let enabled = input.controls_enabled
            && input.supported
            && cue.is_some()
            && valid_gain(cfg.local_heat())
            && frame.dt_s.is_finite()
            && frame.dt_s >= 0.
            && input.pulse_s.is_finite()
            && input.pulse_s > 0.;
        let changed=self.observe_local_revisions(input.confirmed_change,confirmed_object_revision);
        self.action.advance(
            input.selected_index,
            enabled && input.held,
            frame.dt_s as f64,
            input.pulse_s,
            changed && enabled && input.held,
        );
        if self.action.trigger {
            self.heat.confirm_local_pulse(self.action.serial);
        }
        let valid = enabled
            && (self.action.active()
                || self
                    .heat
                    .finishing_local_impulse(input.tool_id, self.action.serial));
        decision.heat = self.heat.tick(
            commands,
            frame.dt_s,
            valid,
            self.action.serial,
            input.tool_id,
            input.pulse_s,
            cue,
            cfg.local_heat(),
        );
        if decision.heat.stop || decision.heat.play.is_some() {
            stop(commands, &mut self.ignition);
        }
        if decision.heat.play == Some(HeatPlayback::ContinuousLoop)
            && input.tool_id == "feuerzeug"
            && clips.get(&cues.ignition).is_some()
        {
            self.ignition = Some(
                commands
                    .spawn((
                        AudioPlayer(cues.ignition.clone()),
                        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cfg.local_heat())),
                    ))
                    .id(),
            );
        }
        let hiss_duration = clips.get(&cues.melt_hiss).map_or(0., |p| p.seconds());
        let hiss_gain = match input.tool_id {
            "atem" => 0.013,
            "feuerstock" | "feuerzeug" => 0.026,
            _ => 0.046,
        };
        self.melt_gain=cfg.local_hiss(hiss_gain);
        self.melt.tick(
            commands,
            enabled && hiss_duration > 0.,
            input.selected_index,
            changed && input.held,
            frame.dt_s,
            &cues.melt_hiss,
            hiss_duration,
            self.melt_gain,
        );
        // The shared impulse may decay naturally on release; all channels
        // stop immediately on an actual disabled controls transition.
        decision
    }
    /// Actual confirmed V8 local Guest Hauch only. No ToolUse::advance,
    /// key-hold cadence, second owner, or action inferred from an ACK. One
    /// approved original impulse voice; only matched positive receiving
    /// geometry may additionally play the existing melt hiss.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_confirmed_guest_action(&mut self,commands:&mut Commands,clips:&Assets<PcmClip>,cues:&GlobalAudioCues,
        mask:&FrostSurface,frame:GlobalAudioFrame<'_>,enabled:bool,pulse_s:f32,accepted:Option<(u64,bool)>,cfg:GlobalAudioConfig)->GlobalAudioDecision{
        let mut decision=self.tick_ambient(commands,clips,cues,mask,frame,cfg);
        self.begin_tool_mode(commands,clips,cues,frame.world_epoch,true);
        self.clear_guest_equipment_mode(commands);
        let cue=cues.tool("atem").and_then(|h|clips.get(h).map(|p|(h,p.seconds())));
        let enabled=enabled&&cue.is_some()&&valid_gain(cfg.local_heat())&&frame.dt_s.is_finite()&&frame.dt_s>=0.
            &&pulse_s.is_finite()&&pulse_s>0.;
        let fresh=accepted.filter(|(serial,_)|*serial>self.guest_action_serial);
        if let Some((serial,_))=fresh{self.guest_action_serial=serial;}
        if enabled&&fresh.is_some(){self.heat.confirm_local_pulse(self.guest_action_serial);}
        let valid=enabled&&(fresh.is_some()||self.heat.finishing_local_impulse("atem",self.guest_action_serial));
        decision.heat=self.heat.tick(commands,frame.dt_s,valid,self.guest_action_serial,"atem",pulse_s,cue,cfg.local_heat());
        let duration=clips.get(&cues.melt_hiss).map_or(0.,|p|p.seconds());
        self.melt_gain=cfg.local_hiss(0.013);
        self.melt.tick(commands,enabled&&duration>0.,0,enabled&&fresh.is_some_and(|(_,changed)|changed),frame.dt_s,
            &cues.melt_hiss,duration,self.melt_gain);
        decision
    }
    /// V9 accepted direct tool on the actual current binding-owned mount.
    /// A looping original cue starts solely from a fresh Host decision. Its
    /// bounded tail can smooth packet gaps for an *already running* voice;
    /// keyhold never manufactures a command or starts another voice.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_confirmed_guest_equipment(&mut self,commands:&mut Commands,clips:&Assets<PcmClip>,cues:&GlobalAudioCues,
        mask:&FrostSurface,frame:GlobalAudioFrame<'_>,index:usize,generation:u64,tool_id:&str,pulse_s:f32,
        enabled:bool,held:bool,accepted:Option<(u64,bool)>,cfg:GlobalAudioConfig)->GlobalAudioDecision{
        let mut decision=self.tick_ambient(commands,clips,cues,mask,frame,cfg);
        self.begin_tool_mode(commands,clips,cues,frame.world_epoch,true);
        let key=(index,generation);
        if self.guest_equipment_key!=Some(key){
            self.heat.stop_all(commands);self.melt.stop_all(commands);stop(commands,&mut self.ignition);
            self.guest_equipment_key=Some(key);self.guest_action_serial=0;self.guest_equipment_tail_s=0.;
        }
        let cue=cues.tool(tool_id).and_then(|h|clips.get(h).map(|p|(h,p.seconds())));
        let enabled=enabled&&generation>0&&APPROVED_DIRECT_TOOLS.get(index).is_some_and(|(id,_)|*id==tool_id)
            &&cue.is_some()&&valid_gain(cfg.local_heat())&&frame.dt_s.is_finite()&&frame.dt_s>=0.&&pulse_s.is_finite()&&pulse_s>0.;
        let continuous=cue.is_some_and(|(_,duration)|f64::from(duration)>f64::from(pulse_s)+0.00001);
        let fresh=accepted.filter(|(serial,_)|*serial>self.guest_action_serial);
        if let Some((serial,_))=fresh{self.guest_action_serial=serial;}
        self.guest_equipment_tail_s=(self.guest_equipment_tail_s-frame.dt_s.max(0.)).max(0.);
        let audible=fresh.filter(|_|enabled&&(!continuous||held));
        if audible.is_some(){
            self.heat.confirm_local_pulse(self.guest_action_serial);
            if continuous{self.guest_equipment_tail_s=(pulse_s*2.5+0.10).clamp(0.10,0.35);}
        }
        if !enabled||continuous&&!held{self.guest_equipment_tail_s=0.;}
        let valid=enabled&&if continuous{held&&(audible.is_some()||self.guest_equipment_tail_s>0.)}
            else{audible.is_some()||self.heat.finishing_local_impulse(tool_id,self.guest_action_serial)};
        decision.heat=self.heat.tick(commands,frame.dt_s,valid,self.guest_action_serial,tool_id,pulse_s,cue,cfg.local_heat());
        if decision.heat.stop||decision.heat.play.is_some(){stop(commands,&mut self.ignition);}
        if decision.heat.play==Some(HeatPlayback::ContinuousLoop)&&tool_id=="feuerzeug"&&clips.get(&cues.ignition).is_some(){
            self.ignition=Some(commands.spawn((AudioPlayer(cues.ignition.clone()),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cfg.local_heat())))).id());
        }
        let duration=clips.get(&cues.melt_hiss).map_or(0.,|p|p.seconds());
        let gain=match tool_id{"atem"=>0.013,"feuerstock"|"feuerzeug"=>0.026,_=>0.046};
        self.melt_gain=cfg.local_hiss(gain);
        self.melt.tick(commands,enabled&&duration>0.,index,audible.is_some_and(|(_,changed)|changed),frame.dt_s,&cues.melt_hiss,duration,self.melt_gain);
        decision
    }
    fn clear_guest_equipment_mode(&mut self,commands:&mut Commands){
        if self.guest_equipment_key.take().is_some(){
            // A temporary missing V9 catalogue/pose must not let an old
            // already-stopped continuous voice reappear on return. A new V9
            // decision with exact fresh equipment/source is required again.
            self.heat.stop_all(commands);self.melt.stop_all(commands);stop(commands,&mut self.ignition);
            self.guest_action_serial=0;self.guest_equipment_tail_s=0.;self.action=ToolUse::default();
        }
    }
    fn begin_tool_mode(
        &mut self,
        commands: &mut Commands,
        clips: &Assets<PcmClip>,
        cues: &GlobalAudioCues,
        epoch: u64,
        activation: bool,
    ) -> bool {
        let same_world = self.epoch.replace(epoch) == Some(epoch);
        let same_mode = self.activation_mode.replace(activation) == Some(activation);
        if !same_world || !same_mode {
            self.heat.tick(commands, 0., false, 0, "", 0., None, 0.);
            self.heat = PreviewHeatAudio::default();
            self.action = ToolUse::default();
            stop(commands, &mut self.ignition);
            self.melt.tick(
                commands,
                false,
                0,
                false,
                0.,
                &cues.melt_hiss,
                clips.get(&cues.melt_hiss).map_or(0., |p| p.seconds()),
                0.,
            );
            self.confirmed_revision = None;self.confirmed_object_revision=None;self.guest_action_serial=0;self.guest_equipment_key=None;self.guest_equipment_tail_s=0.;
        }
        same_world && same_mode
    }
    fn tick_ambient(
        &mut self,
        commands: &mut Commands,
        clips: &Assets<PcmClip>,
        cues: &GlobalAudioCues,
        mask: &FrostSurface,
        frame: GlobalAudioFrame<'_>,
        cfg: GlobalAudioConfig,
    ) -> GlobalAudioDecision {
        let mut decision = GlobalAudioDecision::default();
        let wind_gain=cfg.local_wind();
        // In the native mix the separate local group value is NOT part of
        // the source identity; live gain is updated on the actual existing
        // sink without restarting its phase. Legacy signature unchanged.
        let wind_key = (valid_gain(wind_gain) && clips.get(&cues.wind).is_some())
            .then_some((cues.wind.id(), cfg.wind_gain));
        if wind_key != self.wind_signature {
            stop(commands, &mut self.wind);
            self.wind_signature = wind_key;
            if wind_key.is_some() {
                self.wind = Some(
                    commands
                        .spawn((
                            AudioPlayer(cues.wind.clone()),
                            PlaybackSettings::LOOP.with_volume(Volume::Linear(wind_gain)),
                        ))
                        .id(),
                );
                decision.wind_started = true;
            }
        }
        let step = self.cadence.tick(frame, mask.radius_m(), cfg);
        if step.reset || !valid_gain(cfg.local_step()) {
            stop(commands, &mut self.foot);
        }
        if valid_gain(cfg.local_step()) {
            if let Some(surface) = step
                .point
                .and_then(|d| surface_at(mask, d, cfg.snow_threshold))
            {
                let cue = match surface {
                    FootSurface::Snow => &cues.snow,
                    FootSurface::Ground => &cues.ground,
                };
                if clips.get(cue).is_some() {
                    stop(commands, &mut self.foot);
                    self.foot = Some(
                        commands
                            .spawn((
                                AudioPlayer(cue.clone()),
                                PlaybackSettings::DESPAWN
                                    .with_volume(Volume::Linear(cfg.local_step())),
                            ))
                            .id(),
                    );
                    decision.step = Some(surface);
                    info!(
                        "FOREST_GLOBAL_FOOTSTEP surface={surface:?} distance_m={:.3}",
                        frame.distance_m
                    );
                }
            }
        }
        decision
    }
}

#[cfg(test)]
mod pending_receipt_tests {
    use super::*;
    #[test]
    fn silently_consumed_real_revisions_are_not_fresh_again(){
        let mut audio=GlobalPreviewAudio::default();
        assert!(!audio.observe_local_revisions(None,None));
        assert!(audio.observe_local_revisions(Some(4),Some(2)));
        assert!(!audio.observe_local_revisions(Some(4),Some(2)));
        assert!(!audio.observe_local_revisions(Some(3),Some(1)));
        assert!(audio.observe_local_revisions(None,Some(3)));
        assert!(audio.observe_local_revisions(Some(5),None));
        assert!(audio.live_targets(GlobalAudioConfig::default()).iter().all(Option::is_none));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{audio::PlaybackMode, ecs::world::CommandQueue};

    const R: f64 = 2000.;
    fn dir(m: f64) -> DVec3 {
        let a = m / R;
        DVec3::new(a.sin(), a.cos(), 0.)
    }
    fn frame(m: f64, dt: f32) -> GlobalAudioFrame<'static> {
        GlobalAudioFrame {
            dt_s: dt,
            body_direction: dir(m),
            distance_m: m,
            grounded: true,
            world_epoch: 1,
            heat: None,
        }
    }

    #[test]
    fn actual_distance_only_no_backlog_rebase_or_teleport() {
        let mut c = FootstepCadence::default();
        let cfg = GlobalAudioConfig {
            stride_m: 1.,
            ..Default::default()
        };
        assert!(c.tick(frame(0., 0.1), R, cfg).point.is_none());
        for i in 1..=4 {
            let d = c.tick(frame(i as f64 * 0.25, 0.1), R, cfg);
            assert_eq!(d.point.is_some(), i == 4);
        }
        // Identical body direction and accepted distance despite repeated
        // origin/camera rebases, input hold against an obstacle or turning.
        for _ in 0..50 {
            assert!(c.tick(frame(1., 0.1), R, cfg).point.is_none());
        }
        let mut jump = frame(1., 0.1);
        jump.body_direction = dir(100.);
        assert!(c.tick(jump, R, cfg).reset);
        let mut load = frame(100., 0.1);
        load.world_epoch = 2;
        assert!(c.tick(load, R, cfg).reset);
        let mut long = load;
        long.body_direction = dir(108.);
        long.distance_m = 108.;
        long.dt_s = 2.;
        assert!(c.tick(long, R, cfg).point.is_some());
        // The caught-up frame emits one contact; eight more steps are never
        // queued and an idle frame never replays them.
        for _ in 0..10 {
            assert!(c.tick(long, R, cfg).point.is_none());
        }
        let mut fly = long;
        fly.grounded = false;
        fly.distance_m += 1.;
        fly.body_direction = dir(109.);
        assert!(c.tick(fly, R, cfg).reset);
    }

    #[test]
    fn unchanged_direction_does_not_skip_epoch_air_or_walked_distance_validation() {
        let mut c = FootstepCadence::default();
        let cfg = GlobalAudioConfig { stride_m: 1., ..Default::default() };
        c.tick(frame(0., 0.1), R, cfg);
        c.tick(frame(0.5, 0.1), R, cfg);
        let fixed = frame(0.5, 0.1);
        for _ in 0..120 {
            let idle = c.tick(fixed, R, cfg);
            assert!(!idle.reset && idle.point.is_none());
            assert_eq!(c.stride_phase_m, 0.5);
        }
        // A cumulative movement estimate inconsistent with frame time is
        // still rejected even if direction remains unchanged.
        let mut invalid = fixed;
        invalid.distance_m = 100.;
        assert!(c.tick(invalid, R, cfg).reset);
        invalid.world_epoch = 2;
        assert!(c.tick(invalid, R, cfg).reset);
        invalid.grounded = false;
        assert!(c.tick(invalid, R, cfg).reset);
        invalid.distance_m = 0.;
        invalid.grounded = true;
        assert!(c.tick(invalid, R, cfg).reset);
        assert_eq!(c.stride_phase_m, 0.);
    }

    #[test]
    fn exact_contact_point_uses_canonical_frost_not_camera() {
        let mut mask = FrostSurface::new(R, 8192).unwrap();
        let cfg = GlobalAudioConfig {
            stride_m: 1.,
            ..Default::default()
        };
        let mut c = FootstepCadence::default();
        c.tick(frame(0., 0.1), R, cfg);
        c.tick(frame(0.7, 0.25), R, cfg);
        let point = c.tick(frame(1.3, 0.25), R, cfg).point.unwrap();
        assert!(point.distance(dir(1.)) < 1e-9);
        assert_eq!(
            surface_at(&mask, point, cfg.snow_threshold),
            Some(FootSurface::Snow)
        );
        mask.apply_disc(dir(1.), 0.8, 255).unwrap();
        assert_eq!(
            surface_at(&mask, point, cfg.snow_threshold),
            Some(FootSurface::Ground)
        );
        assert_eq!(
            surface_at(&mask, dir(5.), cfg.snow_threshold),
            Some(FootSurface::Snow)
        );
    }

    #[test]
    fn approved_e225_bank_has_exact_distinct_sources_and_no_unknown_fallback() {
        use std::collections::BTreeSet;
        let root = std::env::var_os("FOREST_ASSET_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let mut clips = Assets::<PcmClip>::default();
        let cues = GlobalAudioCues::load_originals(&root, &mut clips).unwrap();
        let expected = [
            (ORIGINAL_WIND, &cues.wind, 131072),
            (ORIGINAL_SNOW_STEP, &cues.snow, 14880),
            (ORIGINAL_GROUND_STEP, &cues.ground, 9600),
        ];
        let mut ids = BTreeSet::new();
        for (path, handle, frames) in expected {
            assert!(ids.insert(handle.id()));
            let loaded = clips.get(handle).unwrap();
            let direct = PcmClip::from_wav(&std::fs::read(root.join(path)).unwrap()).unwrap();
            assert_eq!(loaded.sample_rate_hz(), 48000, "{path}");
            assert_eq!(loaded.frames(), frames, "{path}");
            assert!(loaded.original_samples() == direct.original_samples(), "{path}");
        }
        for (i, (id, path)) in APPROVED_DIRECT_TOOLS.into_iter().enumerate() {
            let handle = cues.tool(id).unwrap();
            assert!(ids.insert(handle.id()));
            let loaded = clips.get(handle).unwrap();
            let direct = PcmClip::from_wav(&std::fs::read(root.join(path)).unwrap()).unwrap();
            assert_eq!(loaded.sample_rate_hz(), 48000, "{path}");
            assert_eq!(
                loaded.frames(),
                [
                    24960, 9120, 62400, 62400, 62400, 62400, 62400, 62400, 62400, 62400
                ][i],
                "{path}"
            );
            assert!(loaded.original_samples() == direct.original_samples(), "{path}");
        }
        for (path, handle) in [
            (ORIGINAL_IGNITION, &cues.ignition),
            (ORIGINAL_MELT_HISS, &cues.melt_hiss),
        ] {
            assert!(ids.insert(handle.id()));
            let loaded = clips.get(handle).unwrap();
            let direct = PcmClip::from_wav(&std::fs::read(root.join(path)).unwrap()).unwrap();
            assert_eq!(loaded.sample_rate_hz(), 48000, "{path}");
            assert!(loaded.original_samples() == direct.original_samples(), "{path}");
        }
        assert_eq!(ids.len(), 15);
        assert!(cues.tool("unknown").is_none());
        assert!(cues.tool("plasmapistole").is_none());
        assert!(cues.tool("feuerzeug_ignite").is_none());
    }

    #[test]
    fn actual_original_pcm_and_ecs_voices_are_bounded() {
        let mut world = World::new();
        let mut clips = Assets::<PcmClip>::default();
        let root = std::env::var_os("FOREST_ASSET_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let cues = GlobalAudioCues::load_originals(&root, &mut clips).unwrap();
        assert!(clips.get(&cues.wind).unwrap().seconds() > 2.);
        assert!(clips.get(&cues.snow).unwrap().seconds() > 0.2);
        assert!(clips.get(&cues.ground).unwrap().seconds() > 0.1);
        let heat = cues.tool("bunsenbrenner").unwrap().clone();
        let mut mask = FrostSurface::new(R, 8192).unwrap();
        let cfg = GlobalAudioConfig {
            stride_m: 1.,
            ..Default::default()
        };
        let mut state = GlobalPreviewAudio::default();
        let run = |state: &mut GlobalPreviewAudio,
                   world: &mut World,
                   mask: &FrostSurface,
                   frame: GlobalAudioFrame<'_>,
                   cfg: GlobalAudioConfig| {
            let mut queue = CommandQueue::default();
            let d = {
                let mut commands = Commands::new(&mut queue, world);
                state.tick(&mut commands, &clips, &cues, mask, frame, cfg)
            };
            queue.apply(world);
            let mut q = world.query::<(&AudioPlayer<PcmClip>, &PlaybackSettings)>();
            let voices: Vec<_> = q.iter(world).map(|(h, s)| (h.0.id(), s.mode)).collect();
            assert!(voices.len() <= 3);
            assert!(voices.iter().filter(|(h, _)| *h == cues.wind.id()).count() <= 1);
            assert!(voices.iter().filter(|(h, _)| *h == heat.id()).count() <= 1);
            assert!(
                voices
                    .iter()
                    .filter(|(h, _)| *h == cues.snow.id() || *h == cues.ground.id())
                    .count()
                    <= 1
            );
            assert!(
                voices
                    .iter()
                    .filter(|(h, _)| *h == cues.wind.id())
                    .all(|(_, m)| matches!(m, PlaybackMode::Loop))
            );
            assert!(
                voices
                    .iter()
                    .filter(|(h, _)| *h == cues.snow.id() || *h == cues.ground.id())
                    .all(|(_, m)| matches!(m, PlaybackMode::Despawn))
            );
            d
        };
        let mut f = frame(0., 0.1);
        f.heat = Some(HeatContact {
            revision: 0,
            valid_contact: true,
            tool_id: "bunsenbrenner",
            pulse_s: 0.05,
            cue: Some(&cues.ground),
        });
        assert!(run(&mut state, &mut world, &mask, f, cfg).wind_started);
        let wind = state.wind.unwrap();
        for rev in 1..=8 {
            let mut f = frame(rev as f64 * 0.25, 0.1);
            f.heat = Some(HeatContact {
                revision: rev,
                valid_contact: true,
                tool_id: "bunsenbrenner",
                pulse_s: 0.05,
                cue: None,
            });
            let d = run(&mut state, &mut world, &mask, f, cfg);
            if rev == 1 {
                assert!(d.heat.play.is_some());
                let mut q = world.query::<&AudioPlayer<PcmClip>>();
                assert!(q.iter(&world).any(|p| p.0.id() == heat.id()));
            }
            if rev == 4 {
                assert_eq!(d.step, Some(FootSurface::Snow));
            }
            assert!(!d.wind_started);
        }
        let old_step = state.foot.unwrap();
        assert_eq!(
            world
                .get_entity(old_step)
                .unwrap()
                .get::<AudioPlayer<PcmClip>>()
                .unwrap()
                .0
                .id(),
            cues.snow.id()
        );
        mask.apply_disc(dir(3.), 0.8, 255).unwrap();
        for rev in 9..=12 {
            let mut f = frame(rev as f64 * 0.25, 0.1);
            f.heat = Some(HeatContact {
                revision: rev,
                valid_contact: true,
                tool_id: "bunsenbrenner",
                pulse_s: 0.05,
                cue: Some(&heat),
            });
            let d = run(&mut state, &mut world, &mask, f, cfg);
            if rev == 12 {
                assert_eq!(d.step, Some(FootSurface::Ground));
            }
        }
        assert!(world.get_entity(old_step).is_err());
        assert_eq!(state.wind, Some(wind));
        // Real ECS one-shot self-despawn simulation: stop/replacement must
        // tolerate the missing entity without a command error.
        world.despawn(state.foot.unwrap());
        let mut f = frame(3., 0.1);
        f.heat = Some(HeatContact {
            revision: 12,
            valid_contact: false,
            tool_id: "bunsenbrenner",
            pulse_s: 0.05,
            cue: Some(&heat),
        });
        let d = run(&mut state, &mut world, &mask, f, cfg);
        assert!(d.heat.stop && d.step.is_none() && !d.wind_started);
        f.world_epoch = 2;
        f.heat.as_mut().unwrap().valid_contact = true;
        assert!(
            run(&mut state, &mut world, &mask, f, cfg)
                .heat
                .play
                .is_none()
        );
        assert_eq!(state.wind, Some(wind));
        let mute = GlobalAudioConfig {
            wind_gain: 0.,
            step_gain: 0.,
            heat_gain: 0.,
            ..cfg
        };
        run(&mut state, &mut world, &mask, f, mute);
        assert!(state.wind.is_none() && state.foot.is_none());
        let mut q = world.query::<&AudioPlayer<PcmClip>>();
        assert_eq!(q.iter(&world).count(), 0);
    }
}

#[cfg(test)]
mod activation_tests {
    use super::*;
    use crate::{
        global_heat::tick_global_heat_with_receipt, preview_economy::ForestEconomy,
        terrain::ForestTerrain, thaw::FINE_FACE_RESOLUTION,
    };
    use bevy::{audio::PlaybackMode, ecs::world::CommandQueue};
    use std::path::PathBuf;
    #[test]
    fn actual_receipt_activation_hiss_and_lighter_lifecycle() {
        let root = PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
        let mut clips = Assets::<PcmClip>::default();
        let cues = GlobalAudioCues::load_originals(&root, &mut clips).unwrap();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let mut mask = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut eco = ForestEconomy::load(&root, true).unwrap();
        let mut state = GlobalPreviewAudio::default();
        let mut world = World::new();
        let cfg = GlobalAudioConfig {
            wind_gain: 0.,
            step_gain: 0.,
            ..default()
        };
        let run = |state: &mut GlobalPreviewAudio,
                   world: &mut World,
                   mask: &FrostSurface,
                   input: GlobalToolAudioInput<'_>,
                   dt: f32,
                   epoch: u64| {
            let mut queue = CommandQueue::default();
            let decision = {
                let mut commands = Commands::new(&mut queue, world);
                state.tick_active(
                    &mut commands,
                    &clips,
                    &cues,
                    mask,
                    GlobalAudioFrame {
                        dt_s: dt,
                        body_direction: DVec3::Y,
                        distance_m: 0.,
                        grounded: false,
                        world_epoch: epoch,
                        heat: None,
                    },
                    input,
                    cfg,
                )
            };
            queue.apply(world);
            let voices: Vec<_> = world
                .query::<(Entity, &AudioPlayer<PcmClip>, &PlaybackSettings)>()
                .iter(world)
                .map(|(e, p, s)| (e, p.0.id(), s.mode))
                .collect();
            assert!(voices.len() <= 3);
            assert!(
                voices
                    .iter()
                    .filter(
                        |(_, id, _)| APPROVED_DIRECT_TOOLS.iter().any(|(tool, _)| cues
                            .tool(tool)
                            .unwrap()
                            .id()
                            == *id)
                    )
                    .count()
                    <= 1
            );
            assert!(
                voices
                    .iter()
                    .filter(|(_, id, _)| *id == cues.melt_hiss.id())
                    .count()
                    <= 1
            );
            assert!(
                voices
                    .iter()
                    .filter(|(_, id, _)| *id == cues.ignition.id())
                    .count()
                    <= 1
            );
            (decision, voices)
        };
        let breath = eco.selected().clone();
        assert_eq!(breath.id, "atem");
        let mut input = GlobalToolAudioInput {
            controls_enabled: true,
            held: true,
            selected_index: eco.selected_index(),
            tool_id: &breath.id,
            pulse_s: breath.pulse_s,
            supported: breath.supported,
            confirmed_change: None,
        };
        // Actual aim into space: no contact/payment, yet first input plays Atem.
        let origin = terrain.ground_position(DVec3::Y).unwrap() + DVec3::Y * 0.35;
        let miss = tick_global_heat_with_receipt(
            &terrain,
            &mut mask,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            DVec3::Y,
            None,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(miss.newly_thawed_m2(), 0.);
        let (d, v) = run(&mut state, &mut world, &mask, input, 0.15, 1);
        assert_eq!(d.heat.play, Some(HeatPlayback::Impulse));
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, cues.tool("atem").unwrap().id());
        // Release lets exactly this impulse decay; menu/driver disables all.
        input.held = false;
        let (d, v) = run(&mut state, &mut world, &mask, input, 0.03, 1);
        assert!(d.heat.play.is_none());
        assert_eq!(v.len(), 1);
        input.controls_enabled = false;
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.03, 1);
        assert!(v.is_empty());
        // Actual paid ground contact from the canonical heat implementation.
        let hit = tick_global_heat_with_receipt(
            &terrain,
            &mut mask,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -DVec3::Y,
            None,
            |_, _| {},
        )
        .unwrap();
        assert!(hit.newly_thawed_m2() > 0.);
        let receipt = hit.newly_thawed_m2();
        let wallet = eco.balance();
        input.controls_enabled = true;
        input.held = true;
        input.confirmed_change = Some(1);
        let (d, v) = run(&mut state, &mut world, &mask, input, 0.15, 1);
        assert_eq!(d.heat.play, Some(HeatPlayback::Impulse));
        assert_eq!(
            v.iter()
                .filter(|(_, id, _)| *id == cues.melt_hiss.id())
                .count(),
            1
        );
        let old_hiss = v
            .iter()
            .find(|(_, id, _)| *id == cues.melt_hiss.id())
            .unwrap()
            .0;
        // Exposed ground/duplicate revision: no new hiss even after its duration.
        let repeat = tick_global_heat_with_receipt(
            &terrain,
            &mut mask,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -DVec3::Y,
            None,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(repeat.newly_thawed_m2(), 0.);
        world.despawn(old_hiss);
        let (_, v) = run(&mut state, &mut world, &mask, input, 1.1, 1);
        assert!(!v.iter().any(|(_, id, _)| *id == cues.melt_hiss.id()));
        assert_eq!(eco.balance(), wallet);
        assert_eq!(eco.area().to_bits(), receipt.to_bits());
        // Exact actual approved lighter bank, loop plus one ignition on onset.
        let lighter = eco
            .tools()
            .iter()
            .position(|t| t.id == "feuerzeug")
            .unwrap();
        let t = eco.tools()[lighter].clone();
        input.selected_index = lighter;
        input.tool_id = &t.id;
        input.pulse_s = t.pulse_s;
        input.confirmed_change = None;
        let (d, v) = run(&mut state, &mut world, &mask, input, 0.15, 1);
        assert_eq!(d.heat.play, Some(HeatPlayback::ContinuousLoop));
        assert_eq!(v.len(), 2);
        let loop_e = v
            .iter()
            .find(|(_, _, m)| matches!(m, PlaybackMode::Loop))
            .unwrap()
            .0;
        let ignition = v
            .iter()
            .find(|(_, id, _)| *id == cues.ignition.id())
            .unwrap()
            .0;
        world.despawn(ignition);
        for _ in 0..100 {
            let (d, v) = run(&mut state, &mut world, &mask, input, 0.05, 1);
            assert!(d.heat.play.is_none());
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].0, loop_e);
        }
        input.held = false;
        let (d, v) = run(&mut state, &mut world, &mask, input, 0.05, 1);
        assert!(d.heat.stop && v.is_empty());
        input.held = true;
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.1, 1);
        assert_eq!(v.len(), 2);
        input.controls_enabled = false;
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.05, 1);
        assert!(v.is_empty());
        // Disabled receives should be consumed, not queued for reactivation.
        input.confirmed_change = Some(2);
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.1, 1);
        assert!(v.is_empty());
        input.controls_enabled = true;
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.1, 1);
        assert_eq!(v.len(), 2);
        assert!(!v.iter().any(|(_, id, _)| *id == cues.melt_hiss.id()));
        input.supported = false;
        let (_, v) = run(&mut state, &mut world, &mask, input, 0.1, 2);
        assert!(v.is_empty());
        println!(
            "E270_GLOBAL_ACTIVATION actual_miss=0 actual_paid_area={receipt:.9} distinct_approved_tool=true duplicate_contact_silent=true lighter_one_loop=true release_ui_driver_stop=true wallet_unchanged=true"
        );
    }
}
