//! E180 presentation planner only. No AudioPlayer, event bus, playback thread,
//! weather clock, ECS registration or simulation ownership in this module.
//! The existing mixer/voice budget E118 owns cursor, allocation and output.
pub const RATE_HZ: u32 = 48_000;
pub const AMBIENCE_BUS_BUDGET: f32 = 0.12;
pub const MACHINE_BUS_BUDGET: f32 = 0.25;
pub const UI_BUS_BUDGET: f32 = 0.29;
pub const WARNING_PATH: &str = "audio/world/motion_reserve.wav";
pub const CALL_PATHS: [&str; 3] = [
    "audio/ice_layers/forest_call_0.wav",
    "audio/ice_layers/forest_call_1.wav",
    "audio/ice_layers/forest_call_2.wav",
];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layer {
    Ice,
    Hangar,
    Forest,
    Storm,
}
pub const LAYERS: [Layer; 4] = [Layer::Ice, Layer::Hangar, Layer::Forest, Layer::Storm];
#[derive(Clone, Copy, Debug)]
pub struct ClipDef {
    pub key: &'static str,
    pub asset: &'static str,
    pub frames: u32,
    /// Relative preference within Ambience. Never outranks confirmed UI,
    /// own machine or partner; lower values can remain fully virtual.
    pub priority: u8,
}
impl Layer {
    pub const fn def(self) -> ClipDef {
        match self {
            Self::Ice => ClipDef {
                key: "e180/ice",
                asset: "studio/ambience/ice_wind.wav",
                frames: 864_000,
                priority: 10,
            },
            Self::Hangar => ClipDef {
                key: "e180/hangar",
                asset: "studio/ambience/hangar_air.wav",
                frames: 768_000,
                priority: 20,
            },
            Self::Forest => ClipDef {
                key: "e180/forest",
                asset: "studio/ambience/released_forest.wav",
                frames: 917_504,
                priority: 22,
            },
            Self::Storm => ClipDef {
                key: "e180/storm",
                asset: "studio/ambience/ice_storm.wav",
                frames: 1_056_000,
                priority: 16,
            },
        }
    }
    pub const fn index(self) -> usize {
        match self {
            Self::Ice => 0,
            Self::Hangar => 1,
            Self::Forest => 2,
            Self::Storm => 3,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct AmbienceInput {
    /// Local presentation context. Reset only on actual world/round epoch, not room changes.
    pub epoch: u64,
    /// Independently provided continuous local epoch time in seconds.
    pub since_epoch_s: f64,
    pub enabled: bool,
    /// Confirmed enclosure/door acoustic coverage: 0 outside, 1 sealed.
    pub shelter: f32,
    /// E126/E127 externally supplied wind and storm fractions.
    pub wind: f32,
    pub storm: f32,
    /// Only actual released nearby nature; completely frozen trees are zero.
    pub released_forest: f32,
    /// Metres to a confirmed released group. Relevance fade, not duplicate inverse-square loss.
    pub forest_distance_m: f32,
    pub forest_anchor_abs_m: Option<[f64; 3]>,
    /// Confirmed world-space interior ventilation point if available.
    pub hangar_anchor_abs_m: Option<[f64; 3]>,
    /// A confirmed active warning from the existing event bus, not synthesized here.
    pub warning_active: bool,
}
impl Default for AmbienceInput {
    fn default() -> Self {
        Self {
            epoch: 0,
            since_epoch_s: 0.0,
            enabled: true,
            shelter: 0.0,
            wind: 0.2,
            storm: 0.0,
            released_forest: 0.0,
            forest_distance_m: 1000.0,
            forest_anchor_abs_m: None,
            hangar_anchor_abs_m: None,
            warning_active: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct AmbienceCue {
    pub layer: Layer,
    pub clip: ClipDef,
    /// Relative, *pre-bus* target gain after soft fades and warning duck.
    pub gain: f32,
    /// Atmosphere and ice/storm air are diffuse; trees and ventilation can be anchored.
    pub absolute_position_m: Option<[f64; 3]>,
    /// Start frame when E118 first allocates or resumes a previously virtual source.
    /// This does not instruct a continuously running loop to seek on every update.
    pub resume_frame: u32,
}
#[derive(Clone, Debug)]
pub struct AmbiencePlanner {
    epoch: Option<u64>,
    gains: [f32; 4],
    anchors: [Option<[f64; 3]>; 4],
}
impl Default for AmbiencePlanner {
    fn default() -> Self {
        Self {
            epoch: None,
            gains: [0.0; 4],
            anchors: [None; 4],
        }
    }
}
fn unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
fn smooth(x: f32) -> f32 {
    let t = unit(x);
    t * t * (3.0 - 2.0 * t)
}
fn position(p: Option<[f64; 3]>) -> Option<[f64; 3]> {
    p.filter(|v| v.iter().all(|x| x.is_finite()))
}
fn phase(t: f64, frames: u32) -> u32 {
    if !t.is_finite() || t <= 0.0 {
        return 0;
    }
    let period = frames as f64 / RATE_HZ as f64;
    ((t.rem_euclid(period) * RATE_HZ as f64).floor() as u32).min(frames - 1)
}
impl AmbiencePlanner {
    pub fn update(&mut self, input: AmbienceInput, dt: f32) -> [AmbienceCue; 4] {
        if self.epoch != Some(input.epoch) {
            self.epoch = Some(input.epoch);
            self.gains = [0.0; 4];
            self.anchors = [None; 4];
        }
        let shelter = unit(input.shelter);
        let storm = unit(input.storm);
        let outdoors = 1.0 - shelter;
        let forest = position(input.forest_anchor_abs_m).map_or(0.0, |_| {
            if !input.forest_distance_m.is_finite() || input.forest_distance_m < 0.0 {
                return 0.0;
            }
            unit(input.released_forest) * smooth((90.0 - input.forest_distance_m) / 65.0)
        });
        // Shelter uses an actual muffled asset instead of lowering a treble-rich wind alone.
        // Storm suppresses leaf/wind details rather than stacking three full-level beds.
        let mut target = if input.enabled {
            [
                (0.32 + 0.58 * unit(input.wind))
                    * (1.0 - 0.75 * storm)
                    * (1.0 - 0.72 * forest)
                    * outdoors,
                (0.68 + 0.22 * storm) * shelter,
                0.82 * forest * (1.0 - 0.58 * storm) * outdoors,
                0.93 * storm * (outdoors + 0.08 * shelter),
            ]
        } else {
            [0.0; 4]
        };
        let scale = target.iter().sum::<f32>().max(1.0);
        let duck = if input.warning_active { 0.35 } else { 1.0 };
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };
        for i in 0..4 {
            target[i] *= duck / scale;
            // Faster warning duck, gentle door crossings and recovery.
            let tau = if input.warning_active && target[i] < self.gains[i] {
                0.055
            } else if !input.enabled {
                0.075
            } else if target[i] > self.gains[i] {
                0.57
            } else {
                0.38
            };
            self.gains[i] += (target[i] - self.gains[i]) * (1.0 - (-dt / tau).exp());
        }
        // A missing anchor fades at the last known point instead of teleporting the tail
        // to the listener. E118 can safely retire at the virtual threshold.
        for (i, p) in [
            (1, input.hangar_anchor_abs_m),
            (2, input.forest_anchor_abs_m),
        ] {
            if let Some(p) = position(p) {
                self.anchors[i] = Some(p);
            } else if self.gains[i] < 0.0001 {
                self.anchors[i] = None;
            }
        }
        let sum = self.gains.iter().sum::<f32>().max(1.0);
        std::array::from_fn(|i| {
            let layer = LAYERS[i];
            let clip = layer.def();
            let abs = self.anchors[i];
            AmbienceCue {
                layer,
                clip,
                gain: self.gains[i] / sum,
                absolute_position_m: abs,
                resume_frame: phase(input.since_epoch_s, clip.frames),
            }
        })
    }
}

/// Fixture only. This continuous acoustic route is shared by the standalone
/// native example and CSV/offline verification. The game supplies its own
/// state and epoch instead: do not call this from productive gameplay.
pub mod audition {
    use super::*;
    pub const DURATION_S: f64 = 37.0;
    pub const WARNINGS: [f64; 4] = [11.65, 20.95, 28.80, 34.75];
    pub const CALLS: [(f64, usize, [f64; 3]); 2] =
        [(16.15, 0, [35.0, 1.4, -3.0]), (19.15, 2, [46.0, 1.6, -4.0])];
    pub const ENGINE_OUT: &str = "audio/engines/road/g_klasse_rpm1900_load_outside.wav";
    pub const ENGINE_IN: &str = "audio/engines/road/g_klasse_rpm1900_load_cabin.wav";
    #[derive(Clone, Copy, Debug)]
    pub struct Route {
        pub input: AmbienceInput,
        pub engine_out: f32,
        pub engine_in: f32,
        pub position: [f64; 3],
        pub label: &'static str,
    }
    fn fade(t: f64, a: f64, b: f64) -> f32 {
        smooth(((t - a) / (b - a)) as f32)
    }
    pub fn at(t: f64) -> Route {
        let shelter = fade(t, 4.5, 6.0) * (1.0 - fade(t, 12.5, 14.2)) + fade(t, 31.7, 33.2);
        let forest = fade(t, 12.5, 14.3) * (1.0 - fade(t, 22.0, 24.0));
        let storm = fade(t, 22.0, 24.0);
        let motor = fade(t, 9.0, 9.7) * (1.0 - fade(t, 12.0, 12.8))
            + fade(t, 17.1, 17.8) * (1.0 - fade(t, 22.2, 23.0))
            + fade(t, 26.1, 26.8) * (1.0 - fade(t, 36.1, 36.9));
        let warning = WARNINGS.iter().any(|w| t >= *w && t < *w + 0.24);
        // Keep the frame of the acoustic scene stable. The camera physically
        // moves through the door at each transition; forest anchor is left.
        let z = 8.0 - 10.0 * shelter;
        let forest_travel = fade(t, 13.55, 14.7) * (1.0 - fade(t, 22.0, 24.0));
        let x = 40.0 * forest_travel + 80.0 * storm * (1.0 - fade(t, 30.2, 31.7));
        let forest_distance = ((x - 35.0).powi(2) + (z + 3.0).powi(2)).sqrt();
        let label = if t < 4.5 {
            "01 / ICE FIELD - quiet"
        } else if t < 9.0 {
            "02 / HANGAR - quiet"
        } else if t < 13.0 {
            "03 / HANGAR - engine"
        } else if t < 17.1 {
            "04 / THAWED FOREST - quiet"
        } else if t < 22.0 {
            "05 / THAWED FOREST - engine"
        } else if t < 26.1 {
            "06 / STORM - quiet"
        } else if t < 31.0 {
            "07 / STORM - engine"
        } else {
            "08 / SHELTER IN STORM - engine"
        };
        Route {
            input: AmbienceInput {
                epoch: 1,
                since_epoch_s: t,
                enabled: t < 36.7,
                shelter,
                wind: 0.46 + 0.47 * storm,
                storm,
                released_forest: forest,
                forest_distance_m: forest_distance,
                forest_anchor_abs_m: Some([35.0, 2.0, -3.0]),
                hangar_anchor_abs_m: Some([1.5, 2.4, -4.0]),
                warning_active: warning,
            },
            engine_out: motor * (1.0 - shelter) * if warning { 0.70 } else { 1.0 },
            engine_in: motor * shelter * if warning { 0.70 } else { 1.0 },
            position: [x as f64, 1.7, z as f64],
            label,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_and_continuous_resume() {
        let mut p = AmbiencePlanner::default();
        for n in 0..3700 {
            let t = n as f64 / 100.0;
            let c = p.update(audition::at(t).input, 0.01);
            assert!(c.iter().map(|x| x.gain).sum::<f32>() <= 1.00001);
            for cue in c {
                assert!(cue.gain >= 0.0 && cue.gain <= 1.0);
                assert!(cue.resume_frame < cue.clip.frames);
                assert_eq!(cue.resume_frame, phase(t, cue.clip.frames));
            }
        }
    }
    #[test]
    fn unreleased_and_far_forest_stays_silent() {
        let mut p = AmbiencePlanner::default();
        let mut i = AmbienceInput {
            released_forest: 1.0,
            forest_anchor_abs_m: None,
            forest_distance_m: 2.0,
            ..default_input()
        };
        for _ in 0..60 {
            assert_eq!(p.update(i, 0.1)[2].gain, 0.0);
        }
        i.forest_anchor_abs_m = Some([0.0, 0.0, 0.0]);
        i.forest_distance_m = 91.0;
        for _ in 0..60 {
            assert_eq!(p.update(i, 0.1)[2].gain, 0.0);
        }
        i.forest_distance_m = 1.0;
        i.released_forest = 0.0;
        for _ in 0..60 {
            assert_eq!(p.update(i, 0.1)[2].gain, 0.0);
        }
    }
    fn default_input() -> AmbienceInput {
        AmbienceInput::default()
    }
    #[test]
    fn warning_ducks_fast_and_recovery_does_not_restart() {
        let mut p = AmbiencePlanner::default();
        let mut i = AmbienceInput {
            storm: 1.0,
            wind: 1.0,
            ..default_input()
        };
        for n in 0..100 {
            i.since_epoch_s = n as f64 * 0.01;
            p.update(i, 0.01);
        }
        let before = p.update(i, 0.01)[3].gain;
        i.warning_active = true;
        for n in 0..10 {
            i.since_epoch_s = 1.0 + n as f64 * 0.01;
            p.update(i, 0.01);
        }
        let ducked = p.update(i, 0.01)[3].gain;
        assert!(ducked < before * 0.6);
        i.warning_active = false;
        i.since_epoch_s = 1.5;
        let c = p.update(i, 0.01)[3];
        assert!((c.gain - ducked) < 0.03);
        assert_eq!(c.resume_frame, 72_000);
    }
    #[test]
    fn epoch_reset_gates_stale_layers() {
        let mut p = AmbiencePlanner::default();
        let mut i = AmbienceInput {
            storm: 1.0,
            ..default_input()
        };
        for _ in 0..50 {
            p.update(i, 0.1);
        }
        i.epoch = 2;
        i.storm = 0.0;
        i.since_epoch_s = 0.0;
        let c = p.update(i, 0.01);
        assert_eq!(c[3].gain, 0.0);
        assert_eq!(c[3].resume_frame, 0);
    }
    #[test]
    fn nonfinite_values_fail_closed() {
        let mut p = AmbiencePlanner::default();
        let i = AmbienceInput {
            wind: f32::NAN,
            storm: f32::INFINITY,
            shelter: f32::NAN,
            forest_distance_m: f32::NAN,
            forest_anchor_abs_m: Some([f64::NAN, 0.0, 0.0]),
            since_epoch_s: f64::INFINITY,
            ..default_input()
        };
        for c in p.update(i, f32::NAN) {
            assert_eq!(c.resume_frame, 0);
            assert_eq!(c.gain, 0.0);
        }
    }
}
