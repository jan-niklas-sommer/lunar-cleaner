//! Native local player footstep cadence from accepted horizontal movement.
//! Original PCM cues remain untouched. No key-state timer, no gameplay or
//! frost state, and no new sound generation. One bounded audio entity.

use crate::pcm::PcmClip;
use bevy::{audio::Volume, prelude::*};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FootstepStance {
    Walk,
    Sprint,
    Crouch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootstepConfig {
    // Match the former preview cadence at its accepted movement speeds:
    // walk 5m/s * .47s, sprint 10m/s * .28s, crouch 1.8m/s * .64s.
    pub walk_stride_m: f32,
    pub sprint_stride_m: f32,
    pub crouch_stride_m: f32,
    pub walk_speed_mps: f32,
    pub sprint_speed_mps: f32,
    pub crouch_speed_mps: f32,
    /// Native control caps accepted motion to this numerical timestep.
    pub motion_dt_cap_s: f32,
    pub snow_threshold: f32,
    pub gain: f32,
    pub stride_variation: f32,
    pub pitch_variation: f32,
    pub gain_variation: f32,
}

impl Default for FootstepConfig {
    fn default() -> Self {
        Self {
            walk_stride_m: 2.35,
            sprint_stride_m: 2.8,
            crouch_stride_m: 1.152,
            walk_speed_mps: 5.,
            sprint_speed_mps: 10.,
            crouch_speed_mps: 1.8,
            motion_dt_cap_s: 0.05,
            snow_threshold: 0.4,
            gain: 0.20,
            stride_variation: 0.035,
            pitch_variation: 0.035,
            gain_variation: 0.05,
        }
    }
}

impl FootstepConfig {
    fn valid(self) -> bool {
        [
            self.walk_stride_m,
            self.sprint_stride_m,
            self.crouch_stride_m,
            self.walk_speed_mps,
            self.sprint_speed_mps,
            self.crouch_speed_mps,
            self.motion_dt_cap_s,
        ]
        .into_iter()
        .all(|v| v.is_finite() && v > 0.)
            && self.snow_threshold.is_finite()
            && (0. ..=1.).contains(&self.snow_threshold)
            && self.gain.is_finite()
            && (0. ..=1.).contains(&self.gain)
            && [
                self.stride_variation,
                self.pitch_variation,
                self.gain_variation,
            ]
            .into_iter()
            .all(|v| v.is_finite() && (0. ..=0.15).contains(&v))
    }

    fn stride(self, stance: FootstepStance) -> f32 {
        match stance {
            FootstepStance::Walk => self.walk_stride_m,
            FootstepStance::Sprint => self.sprint_stride_m,
            FootstepStance::Crouch => self.crouch_stride_m,
        }
    }
    fn speed(self, stance: FootstepStance) -> f32 {
        match stance {
            FootstepStance::Walk => self.walk_speed_mps,
            FootstepStance::Sprint => self.sprint_speed_mps,
            FootstepStance::Crouch => self.crouch_speed_mps,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootstepFrame {
    /// Accepted post-collision local horizontal player position, not input.
    pub position: Vec2,
    pub dt_s: f32,
    pub grounded: bool,
    /// Actual player control is active (not in shop, proof or lost focus).
    pub active: bool,
    pub stance: FootstepStance,
    /// Change on explicit teleport, restore or world-origin rebase, even if
    /// the change is shorter than one ordinary accepted movement frame.
    pub rebase_serial: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FootstepMaterial {
    Snow,
    Ground,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootstepEvent {
    /// Position along the accepted foot travel segment at the cadence crossing.
    pub world_xz: Vec2,
    pub material: FootstepMaterial,
    pub pitch: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FootstepDecision {
    pub event: Option<FootstepEvent>,
    /// A discontinuity must drop a stale previous voice. An ordinary stop or
    /// jump can let the already valid short cue finish naturally.
    pub stop_voice: bool,
}

#[derive(Clone, Copy, Debug)]
struct Observation {
    position: Vec2,
    walking: bool,
    stance: FootstepStance,
    rebase_serial: u64,
}

#[derive(Default, Debug)]
pub struct FootstepCadence {
    previous: Option<Observation>,
    accumulated_m: f32,
    index: u64,
    config: Option<FootstepConfig>,
}

fn variation(index: u64, salt: u64) -> f32 {
    let mut x = index.wrapping_add(1) ^ salt;
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    ((x >> 40) as f32 / ((1u32 << 24) - 1) as f32) * 2. - 1.
}

impl FootstepCadence {
    pub fn reset(&mut self) {
        self.previous = None;
        self.accumulated_m = 0.;
        self.config = None;
    }

    fn goal(&self, stance: FootstepStance, config: FootstepConfig) -> f32 {
        config.stride(stance) * (1. + variation(self.index, 0x53544550) * config.stride_variation)
    }

    /// The material query is invoked only for an emitted cadence crossing,
    /// using canonical frost at that actual accepted horizontal foot contact.
    /// Missing/invalid frost drops the step without building an audio backlog.
    pub fn tick(
        &mut self,
        frame: FootstepFrame,
        config: &FootstepConfig,
        mut frost_at: impl FnMut(Vec2) -> Option<f32>,
    ) -> FootstepDecision {
        let config = *config;
        if !config.valid()
            || !frame.position.is_finite()
            || !frame.dt_s.is_finite()
            || frame.dt_s < 0.
        {
            self.reset();
            return FootstepDecision {
                event: None,
                stop_voice: true,
            };
        }
        let current = Observation {
            position: frame.position,
            walking: frame.active && frame.grounded,
            stance: frame.stance,
            rebase_serial: frame.rebase_serial,
        };
        let old_config = self.config.replace(config);
        let previous = self.previous.replace(current);
        let Some(previous) = previous else {
            return FootstepDecision::default();
        };
        if previous.rebase_serial != current.rebase_serial || old_config != Some(config) {
            self.accumulated_m = 0.;
            return FootstepDecision {
                event: None,
                stop_voice: true,
            };
        }
        let distance = previous.position.distance(current.position);
        // Reject discontinuities rather than playing a burst of catch-up steps.
        // Tolerance only covers arithmetic noise / the camera's accepted motion.
        let max_motion = config
            .speed(current.stance)
            .max(config.speed(previous.stance))
            * frame.dt_s.min(config.motion_dt_cap_s)
            + 0.025;
        if !distance.is_finite() || distance > max_motion || (frame.dt_s == 0. && distance > 0.) {
            self.accumulated_m = 0.;
            return FootstepDecision {
                event: None,
                stop_voice: true,
            };
        }
        if !previous.walking || !current.walking {
            self.accumulated_m = 0.;
            return FootstepDecision::default();
        }
        let goal = self.goal(current.stance, config);
        if previous.stance != current.stance {
            // Preserve cadence phase, not raw meters, on a stance change.
            // A walk stride cannot instantly spill into several crouch steps.
            let prior_goal = self.goal(previous.stance, config);
            self.accumulated_m = (self.accumulated_m / prior_goal).clamp(0., 0.999) * goal;
        }
        if distance <= f32::EPSILON {
            // Held WASD against an actual wall never advances the stride.
            return FootstepDecision::default();
        }
        let before = self.accumulated_m;
        self.accumulated_m += distance;
        if self.accumulated_m < goal {
            return FootstepDecision::default();
        }
        let travel = ((goal - before) / distance).clamp(0., 1.);
        let world_xz = previous.position.lerp(current.position, travel);
        let index = self.index;
        self.index = self.index.wrapping_add(1);
        // At most one event per frame, even under a tiny custom stride. Keep
        // only a bounded small residual, never a delayed multi-step backlog.
        self.accumulated_m = (self.accumulated_m - goal)
            .max(0.)
            .min(self.goal(current.stance, config) * 0.25);
        let Some(frost) = frost_at(world_xz).filter(|v| v.is_finite() && (0. ..=1.).contains(v))
        else {
            return FootstepDecision::default();
        };
        let material = if frost > config.snow_threshold {
            FootstepMaterial::Snow
        } else {
            FootstepMaterial::Ground
        };
        let pitch = 1. + variation(index, 0x5049544348) * config.pitch_variation;
        let stance_gain = match current.stance {
            FootstepStance::Walk => 1.,
            FootstepStance::Sprint => 1.06,
            FootstepStance::Crouch => 0.90,
        };
        let gain = (config.gain
            * stance_gain
            * (1. + variation(index, 0x4741494e) * config.gain_variation))
            .clamp(0., 1.);
        FootstepDecision {
            event: Some(FootstepEvent {
                world_xz,
                material,
                pitch,
                gain,
            }),
            stop_voice: false,
        }
    }
}

/// Native Bevy playback adapter. Original authored snow/earth PCM samples only.
/// The short preceding cue may finish naturally on release; at a new accepted
/// step or explicit discontinuity it is replaced/stopped before another spawn.
#[derive(Default)]
pub struct PreviewLocalFootsteps {
    cadence: FootstepCadence,
    voice: Option<Entity>,
}

impl PreviewLocalFootsteps {
    fn stop_voice(&mut self, commands: &mut Commands) {
        if let Some(entity) = self.voice.take() {
            commands.entity(entity).try_despawn();
        }
    }

    pub fn reset(&mut self, commands: &mut Commands) {
        self.cadence.reset();
        self.stop_voice(commands);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        commands: &mut Commands,
        frame: FootstepFrame,
        config: &FootstepConfig,
        clips: &Assets<PcmClip>,
        snow: &Handle<PcmClip>,
        ground: &Handle<PcmClip>,
        frost_at: impl FnMut(Vec2) -> Option<f32>,
    ) -> FootstepDecision {
        let decision = self.cadence.tick(frame, config, frost_at);
        if decision.stop_voice {
            self.stop_voice(commands);
        }
        if let Some(event) = decision.event {
            let handle = match event.material {
                FootstepMaterial::Snow => snow,
                FootstepMaterial::Ground => ground,
            };
            let usable = clips.get(handle).is_some_and(|c| {
                let duration = c.seconds();
                duration.is_finite() && duration > 0. && duration <= 2.
            });
            if usable && event.gain > 0. {
                self.stop_voice(commands);
                self.voice = Some(
                    commands
                        .spawn((
                            AudioPlayer(handle.clone()),
                            PlaybackSettings::DESPAWN
                                .with_volume(Volume::Linear(event.gain))
                                .with_speed(event.pitch),
                        ))
                        .id(),
                );
                trace!(
                    "FOREST_LOCAL_STEP x={:.3} z={:.3} material={:?} stance={:?}",
                    event.world_xz.x, event.world_xz.y, event.material, frame.stance
                );
            }
        }
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    fn frame(x: f32, stance: FootstepStance) -> FootstepFrame {
        FootstepFrame {
            position: Vec2::new(x, 0.),
            dt_s: 0.05,
            grounded: true,
            active: true,
            stance,
            rebase_serial: 0,
        }
    }
    fn fixed() -> FootstepConfig {
        FootstepConfig {
            stride_variation: 0.,
            pitch_variation: 0.,
            gain_variation: 0.,
            ..default()
        }
    }

    #[test]
    fn held_input_against_wall_is_silent_and_material_at_actual_crossing() {
        let mut c = FootstepCadence::default();
        let config = fixed();
        for _ in 0..50 {
            assert!(
                c.tick(frame(0., FootstepStance::Walk), &config, |_| panic!(
                    "blocked motion sampled frost"
                ))
                .event
                .is_none()
            );
        }
        let mut events = Vec::new();
        for i in 1..=20 {
            let e = c
                .tick(frame(i as f32 * 0.25, FootstepStance::Walk), &config, |p| {
                    Some(if p.x < 3. { 1. } else { 0. })
                })
                .event;
            if let Some(e) = e {
                events.push(e);
            }
        }
        assert_eq!(events.len(), 2);
        assert!((events[0].world_xz.x - 2.35).abs() < 1e-5);
        assert!((events[1].world_xz.x - 4.7).abs() < 1e-5);
        assert_eq!(events[0].material, FootstepMaterial::Snow);
        assert_eq!(events[1].material, FootstepMaterial::Ground);
    }

    #[test]
    fn airborne_inactive_teleport_and_same_position_rebase_do_not_accumulate() {
        let mut c = FootstepCadence::default();
        let config = fixed();
        c.tick(frame(0., FootstepStance::Walk), &config, |_| Some(1.));
        for i in 1..=8 {
            assert!(
                c.tick(
                    frame(i as f32 * 0.25, FootstepStance::Walk),
                    &config,
                    |_| Some(1.)
                )
                .event
                .is_none()
            );
        }
        let mut f = frame(2.25, FootstepStance::Walk);
        f.grounded = false;
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
        f.position.x = 2.5;
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
        f.grounded = true;
        f.position.x = 2.75;
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
        f.position.x = 3.;
        f.active = false;
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
        f.active = true;
        f.position.x = 3.25;
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
        f.position.x = 50.;
        let d = c.tick(f, &config, |_| Some(1.));
        assert!(d.stop_voice && d.event.is_none());
        f.position.x = 50.02;
        f.rebase_serial += 1;
        let d = c.tick(f, &config, |_| Some(1.));
        assert!(d.stop_voice && d.event.is_none());
        assert!(c.tick(f, &config, |_| Some(1.)).event.is_none());
    }

    #[test]
    fn stance_cadence_uses_distance_not_frame_time_and_variation_bounded() {
        for (stance, speed, stride) in [
            (FootstepStance::Walk, 5., 2.35),
            (FootstepStance::Sprint, 10., 2.8),
            (FootstepStance::Crouch, 1.8, 1.152),
        ] {
            let mut c = FootstepCadence::default();
            let config = FootstepConfig::default();
            let x0 = 0.;
            c.tick(frame(x0, stance), &config, |_| Some(0.));
            let mut events = Vec::new();
            for i in 1..=100 {
                let p = i as f32 * speed * 0.05;
                if let Some(e) = c.tick(frame(p, stance), &config, |_| Some(0.)).event {
                    events.push(e);
                }
            }
            assert!(events.len() > 2);
            for (prev, next) in events.iter().zip(events.iter().skip(1)) {
                let d = next.world_xz.x - prev.world_xz.x;
                assert!((stride * 0.96..=stride * 1.04).contains(&d));
                assert!((0.965..=1.035).contains(&next.pitch));
            }
        }
    }

    #[test]
    fn missing_material_and_tiny_stride_never_queue_backlog() {
        let mut c = FootstepCadence::default();
        let config = FootstepConfig {
            walk_stride_m: 0.01,
            ..fixed()
        };
        c.tick(frame(0., FootstepStance::Walk), &config, |_| Some(1.));
        assert!(
            c.tick(frame(0.25, FootstepStance::Walk), &config, |_| None)
                .event
                .is_none()
        );
        assert!(
            c.tick(frame(0.25, FootstepStance::Walk), &config, |_| panic!(
                "backlog"
            ))
            .event
            .is_none()
        );
        assert!(
            c.tick(frame(0.5, FootstepStance::Walk), &config, |_| Some(1.))
                .event
                .is_some()
        );
        assert!(
            c.tick(frame(0.5, FootstepStance::Walk), &config, |_| panic!(
                "backlog"
            ))
            .event
            .is_none()
        );
    }

    // The development machine uses sparse worktrees for disk budget; obtain
    // the same already-authorized checked-in PCM blob if it is not expanded
    // in the test worktree. No external files or providers.
    fn original_pcm(relative: &str) -> Vec<u8> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Ok(bytes) = std::fs::read(root.join("assets").join(relative)) {
            return bytes;
        }
        let output = std::process::Command::new("git")
            .current_dir(root)
            .args(["show", &format!("HEAD:assets/{relative}")])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "original PCM missing from project: {}",
            relative
        );
        output.stdout
    }

    #[test]
    fn stance_change_without_motion_preserves_phase_not_meters() {
        let mut c = FootstepCadence::default();
        let config = fixed();
        c.tick(frame(0., FootstepStance::Walk), &config, |_| Some(1.));
        for i in 1..=4 {
            assert!(
                c.tick(
                    frame(i as f32 * 0.25, FootstepStance::Walk),
                    &config,
                    |_| Some(1.)
                )
                .event
                .is_none()
            );
        }
        assert!(
            c.tick(frame(1., FootstepStance::Crouch), &config, |_| panic!(
                "stance only"
            ))
            .event
            .is_none()
        );
        assert!(
            c.tick(frame(1.09, FootstepStance::Crouch), &config, |_| Some(1.))
                .event
                .is_none()
        );
    }
    #[test]
    fn actual_original_pcm_handles_one_bounded_ecs_voice() {
        let mut world = World::new();
        let mut clips = Assets::<PcmClip>::default();
        let snow = clips
            .add(PcmClip::from_wav(&original_pcm("audio/ice_layers/step_schnee.wav")).unwrap());
        let ground =
            clips.add(PcmClip::from_wav(&original_pcm("audio/world/step_ground.wav")).unwrap());
        assert!((0.20..0.25).contains(&clips.get(&snow).unwrap().seconds()));
        assert!((0.19..0.21).contains(&clips.get(&ground).unwrap().seconds()));
        let mut audio = PreviewLocalFootsteps::default();
        let mut state = SystemState::<Commands>::new(&mut world);
        let config = FootstepConfig {
            walk_stride_m: 0.25,
            ..fixed()
        };
        let mut observed = Vec::new();
        for i in 0..=4 {
            let mut commands = state.get_mut(&mut world).unwrap();
            let decision = audio.tick(
                &mut commands,
                frame(i as f32 * 0.25, FootstepStance::Walk),
                &config,
                &clips,
                &snow,
                &ground,
                |p| Some(if p.x < 0.5 { 1. } else { 0. }),
            );
            state.apply(&mut world);
            let mut q = world.query::<(&AudioPlayer<PcmClip>, &PlaybackSettings)>();
            let voices: Vec<_> = q.iter(&world).collect();
            assert!(voices.len() <= 1);
            if let Some(event) = decision.event {
                let (player, settings) = voices[0];
                assert_eq!(
                    player.0,
                    if event.material == FootstepMaterial::Snow {
                        snow.clone()
                    } else {
                        ground.clone()
                    }
                );
                assert_eq!(settings.speed, 1.);
                observed.push(event.material);
            }
        }
        assert_eq!(
            observed,
            [
                FootstepMaterial::Snow,
                FootstepMaterial::Ground,
                FootstepMaterial::Ground,
                FootstepMaterial::Ground
            ]
        );
        let mut commands = state.get_mut(&mut world).unwrap();
        audio.reset(&mut commands);
        state.apply(&mut world);
        assert_eq!(
            world.query::<&AudioPlayer<PcmClip>>().iter(&world).count(),
            0
        );
    }
}
