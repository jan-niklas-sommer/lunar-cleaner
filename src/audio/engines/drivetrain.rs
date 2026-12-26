//! E86: genau die E85-Hosttelemetrie regelt den Strassenmotor.
//! Die Bandwerte sind einzig Referenzdrehzahlen der aufgenommenen Synthese,
//! keine zweite Ganglogik und keine Geschwindigkeitsschaetzung.
use crate::vehicles::{fleet::VehicleKind, gearbox::RoadTelemetry};

pub const G_BANDS: [u32; 6] = [750, 1200, 1900, 2800, 4100, 5800];
pub const U_BANDS: [u32; 6] = [650, 900, 1250, 1700, 2200, 2600];

pub fn bands(kind: VehicleKind) -> Option<&'static [u32; 6]> {
    match kind {
        VehicleKind::GKlasse => Some(&G_BANDS),
        VehicleKind::Unimog => Some(&U_BANDS),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RoadSound {
    pub rpm: f32,
    pub load: f32,
    pub gear: i8,
    pub target_gear: i8,
    pub shift_remaining_s: f32,
    last_seq: Option<u32>,
}
impl RoadSound {
    pub fn update(
        &mut self,
        telemetry: Option<&RoadTelemetry>,
        idle: f32,
        active: bool,
        dt: f32,
    ) -> bool {
        let dt = dt.clamp(0.001, 0.1);
        let mut cue = false;
        let mut rpm = idle;
        let mut load = 0.;
        let first = self.last_seq.is_none();
        if let Some(t) = telemetry {
            let advance = self.last_seq.map(|old| t.shift_seq.wrapping_sub(old));
            // Rejoin/round start never replays an old selector impulse.
            // Repeated or reordered packets cannot recreate historical shifts.
            if advance.is_some_and(|d| d >= (1 << 31)) {
                return false;
            }
            cue = active && advance.is_some_and(|d| d > 0);
            self.last_seq = Some(t.shift_seq);
            self.gear = t.gear;
            self.target_gear = t.target_gear;
            self.shift_remaining_s = t.shift_remaining_s.max(0.);
            if active {
                rpm = if t.rpm.is_finite() {
                    t.rpm.max(100.)
                } else {
                    idle
                };
                load = if t.load.is_finite() {
                    t.load.clamp(0., 1.)
                } else {
                    0.
                };
                if t.shifting() {
                    load = 0.;
                }
            }
        } else {
            // Missing telemetry after restore: neutral acoustic idle, no fake
            // shift sequence from speed or throttle. Next sample baselines.
            self.last_seq = None;
            self.gear = 0;
            self.target_gear = 0;
            self.shift_remaining_s = 0.;
        }
        if first || self.rpm <= 0. {
            self.rpm = rpm;
            self.load = load;
        } else {
            // E85 itself already smooths RPM over the physical shift interval.
            // Tiny audio interpolation only, responsive to the real 0.20/0.33s cut.
            self.rpm += (rpm - self.rpm) * (1. - (-dt * 30.).exp());
            self.load += (load - self.load)
                * (1.
                    - (-dt
                        * if self.shift_remaining_s > 0. {
                            45.
                        } else {
                            22.
                        })
                    .exp());
        }
        cue
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BandLayer {
    pub rpm_ref: u32,
    pub loaded: bool,
    pub gain: f32,
    pub rate: f32,
}
impl BandLayer {
    pub fn key(self) -> String {
        format!(
            "rpm{}_{}",
            self.rpm_ref,
            if self.loaded { "load" } else { "coast" }
        )
    }
}

pub fn layers(kind: VehicleKind, rpm: f32, load: f32) -> Option<[BandLayer; 4]> {
    let b = bands(kind)?;
    let rpm = if rpm.is_finite() {
        rpm.max(100.)
    } else {
        b[0] as f32
    };
    let load = if load.is_finite() {
        load.clamp(0., 1.)
    } else {
        0.
    };
    let upper = b
        .iter()
        .position(|&x| x as f32 >= rpm)
        .unwrap_or(b.len() - 1)
        .max(1);
    let lo = b[upper - 1];
    let hi = b[upper];
    let t = ((rpm - lo as f32) / (hi - lo) as f32).clamp(0., 1.);
    // Interpolate neighbouring physical operating points with the same
    // instantaneous effective RPM on BOTH voices. At a band boundary the
    // surviving voice has exactly the same reference/rate/key as before.
    // Linear gains keep the per-vehicle sum bounded, even during load/cabin
    // blends. For coasting a genuinely lower-gas Firing Order render plays.
    let layer = |rpm_ref, loaded, gain| BandLayer {
        rpm_ref,
        loaded,
        gain,
        rate: (rpm / rpm_ref as f32).clamp(0.40, 2.4),
    };
    Some([
        layer(lo, false, (1. - t) * (1. - load)),
        layer(lo, true, (1. - t) * load),
        layer(hi, false, t * (1. - load)),
        layer(hi, true, t * load),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::Balancing,
        session::{
            TICK_HZ,
            types::{PlayerId, VehicleId},
        },
        vehicles::{
            fleet::{Driver, Vehicle},
            gearbox::RoadGearboxes,
        },
    };
    use bevy::math::DVec3;

    #[test]
    fn e86_gangimpulse_nur_bestaetigt_keine_alten_pakete() {
        let mut s = RoadSound::default();
        let mut t = RoadTelemetry::default();
        t.rpm = 2300.;
        t.load = 0.;
        t.shift_seq = 8;
        t.gear = 2;
        t.target_gear = 3;
        t.shift_remaining_s = 0.1;
        assert!(!s.update(Some(&t), 750., true, 1. / 60.));
        assert_eq!(s.rpm, 2300.);
        t.shift_seq = 9;
        t.rpm = 1800.;
        assert!(s.update(Some(&t), 750., true, 1. / 60.));
        for _ in 0..30 {
            assert!(!s.update(Some(&t), 750., true, 1. / 60.));
        }
        let mut stale = t;
        stale.shift_seq = 8;
        assert!(!s.update(Some(&stale), 750., true, 1. / 60.));
        assert!(!s.update(Some(&t), 750., true, 1. / 60.));
        assert!(!s.update(None, 750., true, 1. / 60.));
        assert!(!s.update(Some(&t), 750., true, 1. / 60.));
        let mut wrap = RoadSound::default();
        t.shift_seq = u32::MAX;
        assert!(!wrap.update(Some(&t), 750., true, 1. / 60.));
        t.shift_seq = 0;
        assert!(wrap.update(Some(&t), 750., true, 1. / 60.));
    }

    #[test]
    fn e86_bandgrenzen_gleiche_effektive_drehzahl_und_gewicht() {
        for kind in [VehicleKind::GKlasse, VehicleKind::Unimog] {
            let b = bands(kind).unwrap();
            for rpm in b[0]..=b[5] {
                for load in [0., 0.17, 0.5, 0.92, 1.] {
                    let ls = layers(kind, rpm as f32, load).unwrap();
                    assert!((ls.iter().map(|l| l.gain).sum::<f32>() - 1.).abs() < 1e-5);
                    for l in ls.iter().filter(|l| l.gain > 0.) {
                        assert!((l.rate * l.rpm_ref as f32 - rpm as f32).abs() < 0.002);
                        assert!(l.gain >= 0.);
                    }
                }
            }
            for band in &b[1..5] {
                // Both sides converge to the SAME physical loop: no discrete
                // pitch reset as the reference changes.
                for rpm in [*band as f32 - 0.01, *band as f32, *band as f32 + 0.01] {
                    let layer = layers(kind, rpm, 0.5).unwrap();
                    let at_band = layer
                        .iter()
                        .filter(|l| l.rpm_ref == *band)
                        .map(|l| l.gain)
                        .sum::<f32>();
                    assert!(at_band > 0.9999);
                }
            }
        }
        assert!(layers(VehicleKind::Cessna, 2500., 0.5).is_none());
    }

    #[test]
    fn e86_echte_30hz_fahrtelemetrie_fahrer_helfer_richtung_und_schub() {
        let bal = Balancing::parse(include_str!("../../../assets/balancing.toml")).unwrap();
        let dt = 1. / TICK_HZ;
        for kind in [VehicleKind::GKlasse, VehicleKind::Unimog] {
            let idle = bal.strassenantrieb[kind.key()].leerlauf_rpm as f32;
            let mut v = Vehicle {
                id: VehicleId(1),
                kind,
                pos: DVec3::Y * 1000.,
                last_pos: DVec3::Y * 1000.,
                forward: DVec3::X,
                speed: 0.,
                breite_stufe: 0,
                tempo_stufe: 3,
                driver: Some(Driver::Player(PlayerId(0))),
                intent: Default::default(),
                energy: 100.,
                working: false,
                flying: false,
            };
            let mut tr = RoadGearboxes::default();
            let mut sound = RoadSound::default();
            let mut last_seq = None;
            let mut cues = 0;
            let mut observed = 0;
            let mut cut_ticks = 0;
            let mut roll_ticks = 0;
            let mut reverse_ticks = 0;
            let mut helper_load_ticks = 0;
            let mut max_error = 0f32;
            for tick in 0..3000 {
                v.intent.throttle = match tick {
                    0..=1399 => 1.,
                    1400..=1519 => 0.,
                    1520..=1899 => -1.,
                    _ => 0.52,
                };
                if tick == 1900 {
                    v.driver = Some(Driver::Helper);
                }
                v.speed = tr.step(&v, &bal, dt).0;
                let t = tr.get(v.id).unwrap();
                if last_seq.is_some_and(|seq| seq != t.shift_seq) {
                    observed += 1;
                }
                last_seq = Some(t.shift_seq);
                if sound.update(Some(t), idle, true, dt as f32 / 2.) {
                    cues += 1;
                }
                assert!(!sound.update(Some(t), idle, true, dt as f32 / 2.));
                assert_eq!(sound.gear, t.gear);
                assert_eq!(sound.target_gear, t.target_gear);
                assert_eq!(sound.shift_remaining_s, t.shift_remaining_s);
                max_error = max_error.max((sound.rpm - t.rpm).abs());
                if t.shifting() {
                    cut_ticks += 1;
                    assert_eq!(t.load, 0.);
                }
                if tick >= 1400 && tick < 1520 && v.speed > 0.1 && t.load == 0. {
                    roll_ticks += 1;
                }
                if t.gear == -1 && v.speed < -0.1 {
                    reverse_ticks += 1;
                }
                if tick > 1900 && t.load > 0.05 && v.speed > 0. {
                    helper_load_ticks += 1;
                }
            }
            assert_eq!(cues, observed, "exactly one cue for each fresh sequence");
            assert!(
                cues >= 6
                    && cut_ticks > 0
                    && roll_ticks > 0
                    && reverse_ticks > 0
                    && helper_load_ticks > 0
            );
            println!(
                "{:?}: {cues} fresh shifts; cut {cut_ticks}, coast {roll_ticks}, reverse {reverse_ticks}, helper load {helper_load_ticks} ticks; max audio-vs-host rpm lag {max_error:.1}",
                kind
            );
        }
    }
}
