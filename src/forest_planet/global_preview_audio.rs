//! Native sphere-preview audio: original PCM ambience, actual movement contact
//! and the shared one-voice thermal adapter. No audio assets are generated here.
//! The caller owns movement/heat authority; there is no camera-space or key-hold
//! dependency and no artificial frost/thermal receipt.
use crate::{
    pcm::PcmClip,
    preview_audio::{HeatAudioDecision, PreviewHeatAudio},
    thaw::FrostSurface,
};
use bevy::{asset::AssetId, audio::Volume, math::DVec3, prelude::*};
use std::path::Path;

pub const ORIGINAL_WIND: &str = "audio/ice_layers/forest_wind.wav";
// E225 round 3 #19: the explicitly approved snow stomp/crunch.
pub const ORIGINAL_SNOW_STEP: &str = "audio/world/step_ice.wav";
pub const ORIGINAL_GROUND_STEP: &str = "audio/world/step_ground.wav";

#[derive(Resource, Clone)]
pub struct GlobalAudioCues {
    pub wind: Handle<PcmClip>,
    pub snow: Handle<PcmClip>,
    pub ground: Handle<PcmClip>,
}
impl GlobalAudioCues {
    /// Load precisely the original tracked files from the same runtime asset
    /// root used by the local preview. A missing file fails explicitly; no
    /// placeholder, synthesized cue or external provider is substituted.
    pub fn load_originals(root: &Path, clips: &mut Assets<PcmClip>) -> Result<Self, String> {
        let read = |path: &str| {
            let bytes = std::fs::read(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
            PcmClip::from_wav(&bytes).map_err(|e| format!("{path}: {e}"))
        };
        let wind = read(ORIGINAL_WIND)?;
        let snow = read(ORIGINAL_SNOW_STEP)?;
        let ground = read(ORIGINAL_GROUND_STEP)?;
        Ok(Self {
            wind: clips.add(wind),
            snow: clips.add(snow),
            ground: clips.add(ground),
        })
    }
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
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct HeatContact<'a> {
    /// Actual confirmed authoritative frost revision. Remote/stale/invalid
    /// contact must set valid_contact=false, even if a key is still held.
    pub revision: u64,
    pub valid_contact: bool,
    pub tool_id: &'a str,
    pub pulse_s: f32,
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
        let arc = old.cross(d).length().atan2(old.dot(d)) * radius;
        // Reject teleports, world resets and impossible direction/distance
        // disagreement. A camera-origin shift leaves both inputs untouched.
        // Tolerance allows numerical jitter and multiple accepted substeps.
        if epoch != frame.world_epoch
            || walked < 0.
            || !frame.grounded
            || arc > walked * 1.25 + 0.12
            || walked > frame.dt_s as f64 * 20. + 0.20
        {
            self.stride_phase_m = 0.;
            return FootstepDecision {
                reset: true,
                ..Default::default()
            };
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
    epoch: Option<u64>,
}
impl GlobalPreviewAudio {
    pub fn tick(
        &mut self,
        commands: &mut Commands,
        clips: &Assets<PcmClip>,
        cues: &GlobalAudioCues,
        mask: &FrostSurface,
        frame: GlobalAudioFrame<'_>,
        cfg: GlobalAudioConfig,
    ) -> GlobalAudioDecision {
        let mut decision = GlobalAudioDecision::default();
        let wind_key = (valid_gain(cfg.wind_gain) && clips.get(&cues.wind).is_some())
            .then_some((cues.wind.id(), cfg.wind_gain));
        if wind_key != self.wind_signature {
            stop(commands, &mut self.wind);
            self.wind_signature = wind_key;
            if wind_key.is_some() {
                self.wind = Some(
                    commands
                        .spawn((
                            AudioPlayer(cues.wind.clone()),
                            PlaybackSettings::LOOP.with_volume(Volume::Linear(cfg.wind_gain)),
                        ))
                        .id(),
                );
                decision.wind_started = true;
            }
        }
        let step = self.cadence.tick(frame, mask.radius_m(), cfg);
        if step.reset || !valid_gain(cfg.step_gain) {
            stop(commands, &mut self.foot);
        }
        if valid_gain(cfg.step_gain) {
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
                                    .with_volume(Volume::Linear(cfg.step_gain)),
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
        let same_world = self.epoch.replace(frame.world_epoch) == Some(frame.world_epoch);
        let contact = frame.heat.unwrap_or(HeatContact {
            revision: 0,
            valid_contact: false,
            tool_id: "",
            pulse_s: 0.,
            cue: None,
        });
        let cue = contact
            .cue
            .and_then(|h| clips.get(h).map(|p| (h, p.seconds())));
        decision.heat = self.heat.tick(
            commands,
            frame.dt_s,
            same_world && contact.valid_contact,
            contact.revision,
            contact.tool_id,
            contact.pulse_s,
            cue,
            cfg.heat_gain,
        );
        decision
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
        let heat = clips.add(
            PcmClip::from_wav(&std::fs::read(root.join("audio/tools/bunsenbrenner.wav")).unwrap())
                .unwrap(),
        );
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
            cue: Some(&heat),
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
                cue: Some(&heat),
            });
            let d = run(&mut state, &mut world, &mask, f, cfg);
            if rev == 1 {
                assert!(d.heat.play.is_some());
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
