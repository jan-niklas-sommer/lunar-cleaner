//! E247 preview-only bounded tool sound control. This module owns only playback
//! cadence and the one heat voice, not heat, rewards, tool stats or sound files.
//!
//! The delivered short Atem/Feuerstock clips are shorter than their respective
//! pulse intervals. The delivered longer direct-heat clips exceed the 50-ms
//! numerical heat step; replaying them per revision stacked up to 26 voices.
//! The local caller supplies ToolUse serials for tool playback, and confirmed
//! surface changes only for the separate one-shot melt channel. A world
//! adapter can instead supply its own authority sequence to the same mixer.
//! Runtime mix/loop-seam listening remains a separate verification gate.

use crate::pcm::PcmClip;
use bevy::{audio::Volume, prelude::*};

// Presentation guard for pathological rapid tool switches, not a heat stat.
const MIN_START_GAP_S: f64 = 0.05;
const TIME_EPS: f64 = 0.00001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatPlayback {
    Impulse,
    ContinuousLoop,
}

impl HeatPlayback {
    /// An actual cue which lasts longer than a nominal pulse spacing must not
    /// be replayed for every numerical heat step. This avoids duplicating the
    /// gameplay catalog in audio code, using the loaded clip and configured
    /// tool cadence instead.
    fn from_cadence(duration_s: f32, pulse_s: f32) -> Self {
        if duration_s as f64 > pulse_s as f64 + TIME_EPS {
            Self::ContinuousLoop
        } else {
            Self::Impulse
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Impulse => "impulse",
            Self::ContinuousLoop => "continuous_loop",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeatAudioDecision {
    /// Stop the previous voice if it still exists; one-shots may have already
    /// finished naturally. A start can accompany a stop on a tool switch.
    pub stop: bool,
    pub play: Option<HeatPlayback>,
}

/// Pure deterministic state machine. One increasing input event serial per
/// source. Multiple missed events are coalesced, never replayed as a backlog.
#[derive(Default, Debug)]
pub struct HeatCadence {
    observed_revision: Option<u64>,
    tool_id: Option<String>,
    mode: Option<HeatPlayback>,
    voice_started: bool,
    global_wait_s: f64,
    impulse_wait_s: f64,
}

impl HeatCadence {
    fn clear_voice(&mut self, decision: &mut HeatAudioDecision) {
        decision.stop |= self.voice_started;
        self.tool_id = None;
        self.mode = None;
        self.voice_started = false;
        self.impulse_wait_s = 0.0;
        // Keep the small global rate guard across rapid stop/start/switch.
    }

    /// `valid_contact` must only be true for a selected, supported tool with
    /// active input and in-reach contact. Missing cue/invalid timing is treated
    /// as invalid contact. Revision jumps are coalesced, never replayed later.
    ///
    /// The very first observation of a world establishes a baseline (no
    /// sound for earlier receipts from a loaded state). A reset likewise
    /// clears playback; subsequent confirmed new receipts can start it.
    pub fn tick(
        &mut self,
        dt_s: f32,
        valid_contact: bool,
        revision: u64,
        tool_id: &str,
        pulse_s: f32,
        duration_s: f32,
    ) -> HeatAudioDecision {
        let mut decision = HeatAudioDecision::default();
        let valid_dt = dt_s.is_finite() && dt_s >= 0.0;
        let dt = if valid_dt { dt_s as f64 } else { 0.0 };
        self.global_wait_s = (self.global_wait_s - dt).max(0.0);
        self.impulse_wait_s = (self.impulse_wait_s - dt).max(0.0);
        let last = self.observed_revision.replace(revision);
        let new_receipt = last.is_some_and(|r| revision > r);
        let reset = last.is_some_and(|r| revision < r);
        if reset
            || !valid_contact
            || !valid_dt
            || tool_id.is_empty()
            || !pulse_s.is_finite()
            || pulse_s <= 0.0
            || !duration_s.is_finite()
            || duration_s <= 0.0
            || duration_s > 120.0
        {
            self.clear_voice(&mut decision);
            return decision;
        }

        let mode = HeatPlayback::from_cadence(duration_s, pulse_s);
        if self.tool_id.as_deref() != Some(tool_id) || self.mode != Some(mode) {
            self.clear_voice(&mut decision);
            self.tool_id = Some(tool_id.to_owned());
            self.mode = Some(mode);
        }
        // Never start from an old receipt after release/contact loss/switch.
        // Never queue a pending extra onset after a stalled game frame.
        if !new_receipt || self.global_wait_s > TIME_EPS {
            return decision;
        }

        match mode {
            HeatPlayback::ContinuousLoop if self.voice_started => return decision,
            HeatPlayback::Impulse if self.impulse_wait_s > TIME_EPS => return decision,
            _ => {}
        }

        // Even if an impulse's natural end lags on the audio thread, replace
        // its only entity before starting the next one.
        decision.stop |= self.voice_started;
        decision.play = Some(mode);
        self.voice_started = true;
        self.global_wait_s = MIN_START_GAP_S;
        if mode == HeatPlayback::Impulse {
            self.impulse_wait_s = MIN_START_GAP_S.max(pulse_s as f64).max(duration_s as f64);
        }
        decision
    }
}

/// Bevy integration. One optional entity, with a stop queued before any
/// replacement spawn. Despawning drops the actual audio sink; LOOP is used
/// only for the held cue. Impulse entities can also self-despawn normally,
/// hence try_despawn is required to avoid stale entity errors on release.
#[derive(Default)]
pub struct PreviewHeatAudio {
    cadence: HeatCadence,
    voice: Option<Entity>,
}

impl PreviewHeatAudio {
    /// Existing sole owned sink, for presentation-only live level updates.
    pub(crate) fn voice_entity(&self)->Option<Entity>{self.voice}
    /// Native session disappeared; do not retain its last loop or cadence.
    pub fn stop_all(&mut self, commands:&mut Commands) {
        if let Some(entity)=self.voice.take() {
            commands.entity(entity).try_despawn();
        }
        *self=Self::default();
    }

    /// The local heat authority already spaced these pulses. At 30 Hz a
    /// quarter-second interval alternates between 7 and 8 frames. Waiting
    /// another 0.25 s from the rounded first frame would drop every other
    /// strike. Only a fresh, directly attributed pulse may bypass that
    /// second clock. The global start guard and single-voice replacement
    /// still apply. A plain revision observation retains the full guard.
    pub fn confirm_local_pulse(&mut self, revision: u64) {
        // The first input after loading is already an action, never an old
        // saved receipt. Only the local action source primes this baseline.
        self.cadence.observed_revision.get_or_insert(0);
        if self
            .cadence
            .observed_revision
            .is_some_and(|last| revision > last)
        {
            self.cadence.impulse_wait_s = 0.;
        }
    }

    /// On release, let a confirmed single shot decay via DESPAWN. In
    /// particular the opening of a breath is quiet and a one-frame tap
    /// would otherwise cut it off. This cannot produce another onset:
    /// the selected tool and revision must still match exactly.
    pub fn finishing_local_impulse(&self, tool_id: &str, revision: u64) -> bool {
        self.cadence.mode == Some(HeatPlayback::Impulse)
            && self.cadence.voice_started
            && self.cadence.tool_id.as_deref() == Some(tool_id)
            && self.cadence.observed_revision == Some(revision)
            && self.cadence.impulse_wait_s > TIME_EPS
    }

    /// Pass the loaded original PCM handle and its actual `seconds()`.
    /// `None` is a safe stop if the clip is missing; a caller may select the
    /// pre-existing burner fallback before invoking this method.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        commands: &mut Commands,
        dt_s: f32,
        valid_contact: bool,
        revision: u64,
        tool_id: &str,
        pulse_s: f32,
        cue: Option<(&Handle<PcmClip>, f32)>,
        gain: f32,
    ) -> HeatAudioDecision {
        let usable = cue.is_some() && gain.is_finite() && gain > 0.0 && gain <= 1.0;
        let duration = cue.map_or(0.0, |(_, seconds)| seconds);
        let decision = self.cadence.tick(
            dt_s,
            valid_contact && usable,
            revision,
            tool_id,
            pulse_s,
            duration,
        );
        if decision.stop || decision.play.is_some() {
            if let Some(entity) = self.voice.take() {
                commands.entity(entity).try_despawn();
                info!(
                    "FOREST_PREVIEW_TOOL_AUDIO_STOP revision={revision} replacement={}",
                    decision.play.is_some()
                );
            }
        }
        if let (Some(mode), Some((handle, _))) = (decision.play, cue) {
            let settings = match mode {
                HeatPlayback::Impulse => PlaybackSettings::DESPAWN,
                HeatPlayback::ContinuousLoop => PlaybackSettings::LOOP,
            };
            self.voice = Some(
                commands
                    .spawn((
                        AudioPlayer(handle.clone()),
                        settings.with_volume(Volume::Linear(gain)),
                    ))
                    .id(),
            );
            info!(
                "FOREST_PREVIEW_TOOL_AUDIO_START tool={tool_id} mode={} revision={revision} pulse_s={pulse_s:.4} cue_s={duration:.4}",
                mode.label()
            );
        }
        decision
    }
}

/// One independent, bounded hiss voice for actual changes only. The original
/// PCM envelope is allowed to decay naturally, with no loop on dry ground.
#[derive(Default)]
pub struct MeltVoice {
    voice: Option<Entity>,
    tool: Option<usize>,
    remaining: f32,
}
impl MeltVoice {
    /// Existing sole owned hiss sink, never a new receipt or playback owner.
    pub(crate) fn voice_entity(&self)->Option<Entity>{self.voice}
    pub fn stop_all(&mut self, commands:&mut Commands) {
        if let Some(entity)=self.voice.take() {
            commands.entity(entity).try_despawn();
        }
        *self=Self::default();
    }

    pub fn tick(
        &mut self,
        commands: &mut Commands,
        enabled: bool,
        index: usize,
        changed: bool,
        dt: f32,
        clip: &Handle<PcmClip>,
        duration: f32,
        gain: f32,
    ) {
        if !enabled || self.tool != Some(index) || !dt.is_finite() {
            if let Some(old) = self.voice.take() {
                commands.entity(old).try_despawn();
            }
            self.remaining = 0.;
            self.tool = enabled.then_some(index);
        }
        if !enabled || !dt.is_finite() || duration <= 0. || !duration.is_finite() {
            return;
        }
        self.remaining = (self.remaining - dt.max(0.)).max(0.);
        if changed && self.remaining <= 0. {
            if let Some(old) = self.voice.take() {
                commands.entity(old).try_despawn();
            }
            self.voice = Some(
                commands
                    .spawn((
                        AudioPlayer(clip.clone()),
                        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),
                    ))
                    .id(),
            );
            self.remaining = duration;
            info!("FOREST_MELT_CUE tool={index}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn continuous(c: &mut HeatCadence, dt: f32, active: bool, revision: u64) -> HeatAudioDecision {
        c.tick(dt, active, revision, "bunsenbrenner", 0.05, 1.30)
    }

    #[test]
    fn continuous_twenty_hz_one_loop_no_twenty_six_voice_stack() {
        let mut s = HeatCadence::default();
        assert_eq!(
            continuous(&mut s, 0.05, true, 0),
            HeatAudioDecision::default()
        );
        let first = continuous(&mut s, 0.05, true, 1);
        assert_eq!(first.play, Some(HeatPlayback::ContinuousLoop));
        assert!(!first.stop);
        // Much longer than one original cue; the entity loops instead of
        // restarting every revision or every clip period.
        for revision in 2..=400 {
            assert_eq!(
                continuous(&mut s, 0.05, true, revision),
                HeatAudioDecision::default()
            );
        }
        assert_eq!(
            continuous(&mut s, 0.01, false, 400),
            HeatAudioDecision {
                stop: true,
                play: None
            }
        );
        assert_eq!(
            continuous(&mut s, 0.06, false, 400),
            HeatAudioDecision::default()
        );
        assert_eq!(
            continuous(&mut s, 0.05, true, 400),
            HeatAudioDecision::default()
        );
        assert_eq!(
            continuous(&mut s, 0.05, true, 401).play,
            Some(HeatPlayback::ContinuousLoop)
        );
    }

    #[test]
    fn tap_keeps_only_the_confirmed_short_clip_without_retrigger_or_switch_bleed() {
        let mut a = PreviewHeatAudio::default();
        for (id, interval, duration) in [("atem", 1., 0.52), ("feuerstock", 0.25, 0.19)] {
            a.cadence.tick(0.1, false, 0, id, interval, duration);
            assert!(!a.finishing_local_impulse(id, 0));
            let hit = a.cadence.tick(0.1, true, 1, id, interval, duration);
            assert_eq!(hit.play, Some(HeatPlayback::Impulse));
            assert!(!a.finishing_local_impulse("feuerzeug", 1));
            assert!(!a.finishing_local_impulse(id, 0));
            assert!(!a.finishing_local_impulse(id, 2));
            for _ in 0..3 {
                let tail = a.finishing_local_impulse(id, 1);
                assert!(tail);
                assert_eq!(
                    a.cadence.tick(0.05, tail, 1, id, interval, duration),
                    HeatAudioDecision::default()
                );
            }
            a.cadence.tick(interval, true, 1, id, interval, duration);
            assert!(!a.finishing_local_impulse(id, 1));
        }
        continuous(&mut a.cadence, 0.1, true, 2);
        assert!(!a.finishing_local_impulse("bunsenbrenner", 2));
        assert!(continuous(&mut a.cadence, 0.01, false, 2).stop);
    }

    #[test]
    fn confirmed_strikes_survive_fractional_frame_cadence() {
        let mut audio = PreviewHeatAudio::default();
        let mut revision = 0;
        let dt = 1. / 30.;
        audio.cadence.tick(dt, false, 0, "feuerstock", 0.25, 0.19);
        let mut starts = Vec::new();
        for frame in 0..31 {
            if [0, 7, 15, 22, 30].contains(&frame) {
                revision += 1;
                audio.confirm_local_pulse(revision);
            }
            let cue = audio
                .cadence
                .tick(dt, true, revision, "feuerstock", 0.25, 0.19);
            if cue.play == Some(HeatPlayback::Impulse) {
                assert_eq!(cue.stop, !starts.is_empty());
                starts.push(frame);
            }
        }
        assert_eq!(starts, [0, 7, 15, 22, 30]);
        audio.confirm_local_pulse(revision + 1);
        assert_eq!(
            audio
                .cadence
                .tick(dt, true, revision + 1, "feuerstock", 0.25, 0.19)
                .play,
            None
        );
    }

    #[test]
    fn actual_short_cues_are_impulses_with_exact_cadence_and_replacement() {
        for (tool, pulse_s, duration) in [("atem", 1.0, 0.52), ("feuerstock", 0.25, 0.19)] {
            let mut s = HeatCadence::default();
            s.tick(0.0, false, 0, tool, pulse_s, duration);
            let first = s.tick(0.0, true, 1, tool, pulse_s, duration);
            assert_eq!(first.play, Some(HeatPlayback::Impulse));
            assert!(!first.stop);
            // Simulate nominal 60 Hz render cadence, with early unrelated
            // revision receipts. No more than one voice per declared pulse.
            let frames = (pulse_s * 60.0) as u64;
            for n in 1..frames {
                assert_eq!(
                    s.tick(1.0 / 60.0, true, n + 1, tool, pulse_s, duration),
                    HeatAudioDecision::default()
                );
            }
            assert_eq!(
                s.tick(1.0 / 60.0, true, frames + 1, tool, pulse_s, duration),
                HeatAudioDecision {
                    stop: true,
                    play: Some(HeatPlayback::Impulse)
                }
            );
        }
    }

    #[test]
    fn tool_selection_stops_the_old_loop_and_waits_for_confirmed_new_receipt() {
        let mut s = HeatCadence::default();
        continuous(&mut s, 0.0, false, 0);
        continuous(&mut s, 0.10, true, 1);
        let swapped = s.tick(0.10, true, 1, "feuerstock", 0.25, 0.19);
        assert_eq!(
            swapped,
            HeatAudioDecision {
                stop: true,
                play: None
            }
        );
        assert_eq!(
            s.tick(0.10, true, 2, "feuerstock", 0.25, 0.19).play,
            Some(HeatPlayback::Impulse)
        );
        let switched_with_receipt = continuous(&mut s, 0.10, true, 3);
        assert_eq!(
            switched_with_receipt,
            HeatAudioDecision {
                stop: true,
                play: Some(HeatPlayback::ContinuousLoop),
            }
        );
    }

    #[test]
    fn invalid_contact_consumes_receipt_without_stale_replay_or_stuck_voice() {
        let mut s = HeatCadence::default();
        continuous(&mut s, 0.0, false, 0);
        continuous(&mut s, 0.10, true, 1);
        assert_eq!(
            continuous(&mut s, 0.10, false, 2),
            HeatAudioDecision {
                stop: true,
                play: None
            }
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 2),
            HeatAudioDecision::default()
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 3).play,
            Some(HeatPlayback::ContinuousLoop)
        );
        // Missing/unsupported clip or invalid numbers fails closed.
        assert_eq!(
            s.tick(0.10, true, 4, "bunsenbrenner", 0.05, f32::NAN),
            HeatAudioDecision {
                stop: true,
                play: None
            }
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 4),
            HeatAudioDecision::default()
        );
    }

    #[test]
    fn stalling_skips_backlog_and_world_reset_clears_loop() {
        let mut s = HeatCadence::default();
        assert_eq!(
            continuous(&mut s, 0.0, true, 72),
            HeatAudioDecision::default()
        );
        assert_eq!(
            continuous(&mut s, 5.0, true, 172).play,
            Some(HeatPlayback::ContinuousLoop)
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 172),
            HeatAudioDecision::default()
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 0),
            HeatAudioDecision {
                stop: true,
                play: None
            }
        );
        assert_eq!(
            continuous(&mut s, 0.10, true, 1).play,
            Some(HeatPlayback::ContinuousLoop)
        );
    }

    #[test]
    fn rapid_switches_respect_global_source_start_cap() {
        let mut s = HeatCadence::default();
        s.tick(0., false, 0, "a", 0.05, 1.3);
        let mut starts = 0;
        for revision in 1..=100 {
            let tool = if revision % 2 == 0 { "a" } else { "b" };
            let decision = s.tick(0.01, true, revision, tool, 0.05, 1.3);
            starts += usize::from(decision.play.is_some());
        }
        assert!(
            starts > 0 && starts <= 21,
            "too many starts in one second: {starts}"
        );
        assert_eq!(s.tick(0.01, false, 100, "a", 0.05, 1.3).play, None);
    }
    #[test]
    fn bevy_adapter_has_one_entity_and_handles_already_finished_impulse() {
        use bevy::{audio::PlaybackMode, ecs::world::CommandQueue};
        // Actual Bevy ECS components/commands, but deliberately no AudioPlugin
        // or GPU/device. We only verify the lifecycle/voice-count contract.
        let mut world = World::new();
        let mut state = PreviewHeatAudio::default();
        let cue = Handle::<PcmClip>::default();
        let step = |world: &mut World,
                    state: &mut PreviewHeatAudio,
                    active,
                    revision,
                    tool,
                    pulse,
                    seconds| {
            let mut queue = CommandQueue::default();
            {
                let mut commands = Commands::new(&mut queue, world);
                state.tick(
                    &mut commands,
                    0.1,
                    active,
                    revision,
                    tool,
                    pulse,
                    Some((&cue, seconds)),
                    0.12,
                );
            }
            queue.apply(world);
            let mut q = world.query::<(&AudioPlayer<PcmClip>, &PlaybackSettings)>();
            let voices: Vec<_> = q.iter(world).map(|(_, settings)| settings.mode).collect();
            assert!(voices.len() <= 1, "overlapping heat playback entities");
            voices.first().copied()
        };
        assert!(step(&mut world, &mut state, false, 0, "bunsenbrenner", 0.05, 1.3).is_none());
        for revision in 1..=35 {
            assert!(matches!(
                step(
                    &mut world,
                    &mut state,
                    true,
                    revision,
                    "bunsenbrenner",
                    0.05,
                    1.3
                ),
                Some(PlaybackMode::Loop)
            ));
        }
        let old_loop = state.voice.unwrap();
        assert!(matches!(
            step(&mut world, &mut state, true, 36, "feuerstock", 0.25, 0.19),
            Some(PlaybackMode::Despawn)
        ));
        assert!(world.get_entity(old_loop).is_err());
        let impulse = state.voice.unwrap();
        // Mimic naturally finished short cue's DESPAWN before input release.
        world.despawn(impulse);
        assert!(step(&mut world, &mut state, false, 36, "feuerstock", 0.25, 0.19).is_none());
        assert!(state.voice.is_none());
    }
}
