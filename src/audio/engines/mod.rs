//! Fahrzeugklangregelung vom Hostzustand, lokal und deterministisch.
//! Die vom Firing-Order-Prüfstand gerenderten Schleifen sind Offline-PCM.
//! Nur bereits dekodierte Daten gelangen an die Audioausgabe.
use crate::vehicles::fleet::VehicleKind;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub load_ref: f32,
    pub coast_ref: f32,
    pub hover_ref: f32,
    pub flight_ref: f32,
    pub lift_ref: f32,
    pub prop_ref: f32,
    pub gain: f32,
    pub fuel_idle: f32,
    pub blade_count: u8,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            idle_rpm: 800.,
            max_rpm: 4200.,
            load_ref: 2600.,
            coast_ref: 1900.,
            hover_ref: 952.,
            flight_ref: 3550.,
            lift_ref: 1957.5,
            prop_ref: 2250.,
            gain: 0.72,
            fuel_idle: 0.18,
            blade_count: 2,
        }
    }
}
impl Profile {
    pub fn clean(mut self) -> Self {
        fn limit(v: f32, d: f32, min: f32, max: f32) -> f32 {
            if v.is_finite() { v.clamp(min, max) } else { d }
        }
        let def = Self::default();
        self.idle_rpm = limit(self.idle_rpm, def.idle_rpm, 100., 4500.);
        self.max_rpm = limit(self.max_rpm, def.max_rpm, self.idle_rpm + 100., 12000.);
        self.load_ref = limit(self.load_ref, def.load_ref, 100., 12000.);
        self.coast_ref = limit(self.coast_ref, def.coast_ref, 100., 12000.);
        self.hover_ref = limit(self.hover_ref, def.hover_ref, 100., 12000.);
        self.flight_ref = limit(self.flight_ref, def.flight_ref, 100., 12000.);
        self.lift_ref = limit(self.lift_ref, def.lift_ref, 100., 12000.);
        self.prop_ref = limit(self.prop_ref, def.prop_ref, 100., 12000.);
        self.gain = limit(self.gain, def.gain, 0., 1.);
        self.fuel_idle = limit(self.fuel_idle, def.fuel_idle, 0.0, 1.0);
        self.blade_count = self.blade_count.clamp(1, 8);
        self
    }
}
#[derive(Clone, Debug, Deserialize, bevy::prelude::Resource)]
#[serde(default)]
pub struct EngineConfig {
    pub profile: BTreeMap<String, Profile>,
    pub near_m: f32,
    pub far_m: f32,
    pub doppler: bool,
    pub max_vehicles: usize,
}
impl Default for EngineConfig {
    fn default() -> Self {
        let mut profile = BTreeMap::new();
        for (key, idle, max, load, coast, gain) in [
            ("g_klasse", 720., 5200., 2600., 1900., 0.75),
            ("unimog", 650., 2700., 1550., 1150., 0.78),
            ("cessna", 730., 2700., 2250., 1750., 0.73),
            ("hovercraft", 1450., 4600., 3800., 2400., 0.72),
            ("raumschiff", 850., 4000., 3550., 1250., 0.74),
        ] {
            profile.insert(
                key.into(),
                Profile {
                    idle_rpm: idle,
                    max_rpm: max,
                    load_ref: load,
                    coast_ref: coast,
                    gain,
                    ..Default::default()
                },
            );
        }
        Self {
            profile,
            near_m: 45.,
            far_m: 180.,
            doppler: true,
            max_vehicles: 5,
        }
    }
}
impl EngineConfig {
    pub fn load() -> Self {
        let default = Self::default();
        let Ok(text) = std::fs::read_to_string("assets/audio/engines/mix.toml") else {
            return default;
        };
        let Ok(mut config) = toml::from_str::<Self>(&text) else {
            bevy::log::warn!("Motor-Mix ungültig, Standardwerte verwendet");
            return default;
        };
        for (key, p) in default.profile {
            config.profile.entry(key).or_insert(p);
        }
        for p in config.profile.values_mut() {
            *p = p.clone().clean();
        }
        if !config.near_m.is_finite() {
            config.near_m = 45.;
        }
        config.near_m = config.near_m.clamp(5., 180.);
        if !config.far_m.is_finite() {
            config.far_m = 180.;
        }
        config.far_m = config.far_m.clamp(config.near_m + 10., 220.);
        config.max_vehicles = config.max_vehicles.clamp(1, 8);
        config
    }
}
pub fn family(kind: VehicleKind) -> &'static str {
    match kind {
        VehicleKind::GKlasse | VehicleKind::Unimog => "road",
        VehicleKind::Cessna | VehicleKind::Hovercraft => "air",
        VehicleKind::Raumschiff => "plasma",
    }
}
pub fn file(kind: VehicleKind, state: &str, cabin: bool) -> String {
    format!(
        "audio/engines/{}/{}_{}_{}.wav",
        family(kind),
        kind.key(),
        state,
        if cabin { "cabin" } else { "outside" }
    )
}

#[derive(Clone, Debug)]
pub struct EngineState {
    pub rpm: f32,
    pub load: f32,
    pub gear: usize,
    pub active: bool,
    pub envelope: f32,
    pub cabin: f32,
    pub flight: f32,
    pub lift: f32,
    pub doppler: f32,
    pub shift_left: f32,
    last_speed: f32,
    last_distance: Option<f64>,
}
impl EngineState {
    pub fn new(
        p: &Profile,
        active: bool,
        speed: f32,
        distance: f64,
        cabin: bool,
        flying: bool,
    ) -> Self {
        Self {
            rpm: p.idle_rpm,
            load: p.fuel_idle,
            gear: 0,
            active,
            envelope: if active { 1. } else { 0. },
            cabin: if cabin { 1. } else { 0. },
            flight: if flying { 1. } else { 0. },
            lift: 0.,
            doppler: 1.,
            shift_left: 0.,
            last_speed: speed,
            last_distance: Some(distance),
        }
    }
    pub fn update(
        &mut self,
        profile: &Profile,
        kind: VehicleKind,
        speed: f32,
        max_speed: f32,
        throttle: f32,
        active: bool,
        occupied: bool,
        cabin: bool,
        flying: bool,
        distance: f64,
        use_doppler: bool,
        dt: f32,
    ) {
        let dt = dt.clamp(0.001, 0.1);
        let speed = speed.abs();
        let max_speed = max_speed.max(0.1);
        let speed_fraction = (speed / max_speed).clamp(0., 1.4);
        let throttle = throttle.abs().clamp(0., 1.);
        let accel = ((speed - self.last_speed) / dt).clamp(-40., 40.);
        self.last_speed = speed;
        self.shift_left = (self.shift_left - dt).max(0.);
        let road = matches!(kind, VehicleKind::GKlasse | VehicleKind::Unimog);
        let mut rpm_fraction = if road {
            // Redline-Geschwindigkeit je virtuellem Gang relativ zum
            // ausgebauten Fahrzeugtempo. Hysterese + Sperrzeit.
            const LIMIT: [f32; 5] = [0.24, 0.43, 0.63, 0.84, 1.08];
            if self.shift_left <= 0. {
                if self.gear + 1 < LIMIT.len() && speed_fraction > LIMIT[self.gear] * 0.91 {
                    self.gear += 1;
                    self.shift_left = 0.58;
                } else if self.gear > 0 && speed_fraction < LIMIT[self.gear - 1] * 0.68 {
                    self.gear -= 1;
                    self.shift_left = 0.52;
                }
            }
            (speed_fraction / LIMIT[self.gear]).max(throttle * 0.32)
        } else {
            match kind {
                VehicleKind::Cessna => {
                    (throttle * 0.82 + speed_fraction * 0.43).max(if flying { 0.33 } else { 0. })
                }
                VehicleKind::Hovercraft => 0.13 + throttle * 0.64 + speed_fraction * 0.31,
                VehicleKind::Raumschiff => {
                    if flying {
                        0.44 + throttle * 0.42 + speed_fraction * 0.20
                    } else {
                        0.14 + throttle * 0.55 + speed_fraction * 0.3
                    }
                }
                _ => speed_fraction,
            }
        };
        if !active {
            rpm_fraction = 0.;
        }
        let rpm_target =
            profile.idle_rpm + (profile.max_rpm - profile.idle_rpm) * rpm_fraction.clamp(0., 1.);
        let shift_cut = if self.shift_left > 0.42 { 0.5 } else { 1. };
        let load_target = if active {
            ((throttle * 0.72 + accel.max(0.) * 0.055 + profile.fuel_idle) * shift_cut)
                .clamp(0., 1.)
        } else {
            0.
        };
        let blend = |rate: f32| 1. - (-dt * rate).exp();
        self.rpm += (rpm_target - self.rpm) * blend(if self.shift_left > 0.42 { 9. } else { 5.5 });
        self.load += (load_target - self.load) * blend(5.0);
        self.envelope += ((if active { 1. } else { 0. }) - self.envelope)
            * blend(if active { 4.5 } else { 6.5 });
        self.cabin += ((if cabin { 1. } else { 0. }) - self.cabin) * blend(7.);
        self.flight += ((if flying { 1. } else { 0. }) - self.flight) * blend(2.5);
        let lift_target = if active && kind == VehicleKind::Hovercraft && (occupied || speed > 0.2)
        {
            0.42 + throttle * 0.22
        } else {
            0.
        };
        self.lift +=
            (lift_target - self.lift) * blend(if lift_target > self.lift { 1.8 } else { 2.8 });
        // Eine einzige Dopplerberechnung als absolute Distanzänderung; kein
        // zweites Doppler durch den Stereo-SpatialSink, keine Ursprungssprünge.
        let raw = self
            .last_distance
            .map(|d| ((distance - d) / dt as f64) as f32)
            .unwrap_or(0.);
        self.last_distance = Some(distance);
        let factor = if use_doppler && raw.abs() < 180. {
            (343. / (343. + raw)).clamp(0.85, 1.18)
        } else {
            1.
        };
        self.doppler += (factor - self.doppler) * blend(8.0);
        self.active = active;
    }
    pub fn layers(&self, p: &Profile) -> [(f32, f32); 3] {
        let fraction = ((self.rpm - p.idle_rpm) / (p.max_rpm - p.idle_rpm).max(1.)).clamp(0., 1.);
        let idle = (1. - fraction * 3.5).clamp(0., 1.) * (1. - self.load * 0.7);
        let rest = 1. - idle;
        [
            (idle, (self.rpm / p.idle_rpm).clamp(0.65, 1.9)),
            (rest * self.load, (self.rpm / p.load_ref).clamp(0.45, 2.4)),
            (
                rest * (1. - self.load),
                (self.rpm / p.coast_ref).clamp(0.45, 2.4),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_und_gaenge_sind_geglaettet_ohne_hektik() {
        let cfg = EngineConfig::default();
        let p = &cfg.profile["g_klasse"];
        let mut state = EngineState::new(p, true, 0., 10., false, false);
        let mut changes = 0;
        let mut prev = 0;
        let mut changed_at = -100;
        for i in 0..900i32 {
            let speed = if i < 450 {
                i as f32 / 450. * 20.
            } else {
                (900 - i) as f32 / 450. * 20.
            };
            state.update(
                p,
                VehicleKind::GKlasse,
                speed,
                20.,
                if i < 450 { 1. } else { 0. },
                true,
                true,
                false,
                false,
                10.,
                true,
                1. / 60.,
            );
            if state.gear != prev {
                assert!(i - changed_at >= 28);
                assert!(state.gear.abs_diff(prev) == 1);
                changes += 1;
                prev = state.gear;
                changed_at = i;
            }
            let layers = state.layers(p);
            let sum: f32 = layers.iter().map(|(w, _)| w).sum();
            assert!((sum - 1.).abs() < 1e-5);
            assert!(state.rpm.is_finite());
        }
        assert!(changes >= 4);
        println!("Virtuelle Gangwechsel in 15 s Rampe: {changes}");
    }
    #[test]
    fn fuenf_profile_und_volle_szene_cpu_und_mischgewichte() {
        let cfg = EngineConfig::default();
        let kinds = [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Cessna,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ];
        let mut states: Vec<_> = (0..32)
            .map(|i| {
                EngineState::new(
                    &cfg.profile[kinds[i % 5].key()],
                    true,
                    0.,
                    i as f64,
                    false,
                    false,
                )
            })
            .collect();
        let start = std::time::Instant::now();
        for tick in 0..600 {
            for (i, s) in states.iter_mut().enumerate() {
                let k = kinds[i % 5];
                let p = &cfg.profile[k.key()];
                let throttle = (tick as f32 / 50.).sin().abs();
                s.update(
                    p,
                    k,
                    throttle * 30.,
                    30.,
                    throttle,
                    true,
                    true,
                    i == 0,
                    tick % 240 > 120,
                    i as f64 * 5. + tick as f64 * 0.01,
                    true,
                    1. / 60.,
                );
                assert!(
                    s.layers(p)
                        .iter()
                        .all(|(g, r)| g.is_finite() && *g >= 0. && r.is_finite())
                );
            }
        }
        println!(
            "32 Fahrzeuge × 600 Updates, reine Klangregler-CPU: {:?}",
            start.elapsed()
        );
        assert!(
            states
                .iter()
                .all(|s| s.rpm.is_finite() && s.doppler.is_finite())
        );
    }
}
