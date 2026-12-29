//! E127: deterministic presentation weather on the actual frozen planet.
//! Read-only WorldProfile/VolumeRound + fixed simulation_tick, no weather
//! physics, ECS clock, save mutation, extra sky, or second audio owner.
use super::{
    biomes::Biome,
    grid::PlanetGrid,
    volume_round::VolumeRound,
};
use crate::{
    balancing::strata::{WorldProfile, WorldSeed},
    session::TICK_HZ,
    studio::{
        ambience::{AmbienceCue, AmbienceInput, Layer},
        weather_fx::ShelterBox,
    },
    studio_weather_adapter::AuthoritativeWeatherSample,
};
use bevy::math::DVec3;

#[path = "weather_core.rs"]
mod weather_core;
pub use weather_core::{WeatherSettings, WeatherSample};
use weather_core::{WeatherCore, WeatherSite, FrontKind, valid_unit, smooth, clamp};

#[derive(Clone, Debug)]
pub struct WeatherField {
    seed: WorldSeed,
    radius: f64,
    climate_key: (f64, f64, f64),
    core: WeatherCore,
}
impl WeatherSettings {
    pub fn from_profile(profile: &WorldProfile) -> Result<Self, &'static str> {
        Self::for_region(profile.radius_m, profile.strata.biome.region_wellenlaenge_m)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SandboxWeatherPreset {
    Clear,
    Snow,
    Sleet,
    Fog,
    Storm,
}
impl SandboxWeatherPreset {
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "clear" => Some(Self::Clear),
            "snow" => Some(Self::Snow),
            "sleet" => Some(Self::Sleet),
            "fog" => Some(Self::Fog),
            "storm" => Some(Self::Storm),
            _ => None,
        }
    }
    fn kind(self) -> Option<FrontKind> {
        match self {
            Self::Clear => None,
            Self::Snow => Some(FrontKind::Snow),
            Self::Sleet => Some(FrontKind::Sleet),
            Self::Fog => Some(FrontKind::Fog),
            Self::Storm => Some(FrontKind::Storm),
        }
    }
}


impl WeatherField {
    pub fn from_profile(profile: &WorldProfile) -> Result<Self, &'static str> {
        Self::with_settings(profile, WeatherSettings::from_profile(profile)?)
    }
    /// Explicit variation for deterministic tests or a future descriptor;
    /// production must always use the same host-frozen settings on both sides.
    pub fn with_settings(
        profile: &WorldProfile,
        settings: WeatherSettings,
    ) -> Result<Self, &'static str> {
        let r = profile.radius_m;
        settings.validate(r)?;
        let terrain = &profile.strata.relief;
        if !terrain.hoehe_min_m.is_finite()
            || !terrain.hoehe_max_m.is_finite()
            || terrain.hoehe_min_m > terrain.hoehe_max_m
        {
            return Err("E127 invalid frozen relief range");
        }
        let core = WeatherCore::new(profile.seed.0, r, settings, TICK_HZ)?;
        Ok(Self {
            seed: profile.seed,
            radius: r,
            climate_key: (
                terrain.hoehe_min_m,
                terrain.hoehe_max_m,
                profile.strata.biome.region_wellenlaenge_m,
            ),
            core,
        })
    }

    /// The exact E115 deterministic front selection reused by explicit shared
    /// sandbox commands. The host chooses only a finite predefined mood
    /// and actual radial anchor at a common start tick. Guest reconstructs
    /// same seeded front, amplitude, periods and wind from validated record.
    /// This pure method grants no authority, physics or save mutation.
    pub fn sandbox_override(
        profile:&WorldProfile, anchor:DVec3,start_tick:u64,preset:SandboxWeatherPreset
    )->Result<Self,String>{
        let radial=valid_unit(anchor).ok_or("Missing valid actual player anchor")?;
        let mut field = WeatherField::from_profile(profile)?;
        field.core.rephase(preset.kind(), radial, start_tick)?;
        Ok(field)
    }

    /// The caller stores this field for its round/epoch and passes the real
    /// absolute camera or observer position. No relative-render-coordinate
    /// dependence and no synthetic tick advancing if a guest awaits a packet.
    pub fn sample_at(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        absolute_observer: DVec3,
    ) -> Result<WeatherSample, String> {
        let terrain = &round.profile.strata.relief;
        if self.seed != round.profile.seed
            || self.radius != round.profile.radius_m
            || self.radius != grid.radius()
            || self.climate_key
                != (
                    terrain.hoehe_min_m,
                    terrain.hoehe_max_m,
                    round.profile.strata.biome.region_wellenlaenge_m,
                )
        {
            return Err("E127 weather field belongs to another frozen profile".into());
        }
        let radial = valid_unit(absolute_observer).ok_or("E127 invalid world observer")?;
        let bed = round
            .relief
            .sample(radial)
            .ok_or("E127 invalid terrain sample")?;
        let outer = round
            .outer_radius(grid, radial)
            .ok_or("E127 invalid actual ice support")?;
        let climate = round.biome.weights(&bed);
        // Compare the actual frozen bed with six nearby radial samples.
        // Fixed global axes with squared tangent weights avoid a chart seam
        // or sudden ring orientation change at poles; only read height.
        let (sn, cs) = (self.core.settings().valley_probe_m / self.radius).sin_cos();
        let mut height_sum = 0.;
        let mut weights = 0.;
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            let tangent = axis - radial * radial.dot(axis);
            let weight = tangent.length_squared();
            if weight <= 1e-14 {
                continue;
            }
            let tangent = tangent / weight.sqrt();
            let a = round
                .relief
                .ground_radius(radial * cs + tangent * sn)
                .ok_or("E127 valley sample failed")?;
            let b = round
                .relief
                .ground_radius(radial * cs - tangent * sn)
                .ok_or("E127 valley sample failed")?;
            height_sum += weight * (a + b) * 0.5;
            weights += weight;
        }
        let depression = (height_sum / weights.max(1e-9) - bed.ground_radius_m).max(0.);
        let low = if self.climate_key.0 == self.climate_key.1 {
            0.5
        } else {
            1. - smooth(
                self.climate_key.0,
                self.climate_key.1,
                bed.ground_radius_m - self.radius,
            )
        };
        let valley = clamp(smooth(0.08, 1.8, depression) * 0.73 + low * 0.27);
        let site = WeatherSite {
            radial,
            ground: radial * outer,
            altitude: (absolute_observer.length() - outer).max(0.),
            remaining: (outer - bed.ground_radius_m).max(0.),
            temperature: climate.temperature,
            moisture: bed.moisture,
            valley,
            forest_weight: climate.weight(Biome::Conifer) + climate.weight(Biome::Fungal),
        };
        Ok(self.core.sample_site(site, round.simulation_tick))
    }
}
/// Only compiled for tests and explicitly selected debug developer builds.
/// The dev console does not create weather samples of its own: a temporary
/// copy of the real E127 field contains one genuine seeded front, rephased
/// to the test player at the current confirmed tick. All terrain, altitude,
/// temperature and storm/precipitation/audio formulas remain the same.
#[cfg(any(test, all(debug_assertions, feature = "dev-tools")))]
pub(crate) mod developer {
    use super::*;
    use crate::{
        net::sync::{NetRequests, NetStatus},
        session::{LocalPlayer, Role, SnapshotEpoch, types::PlayerId},
        test_world::{self, Context, Mode},
    };
    use bevy::{ecs::system::SystemParam, prelude::*};

    pub const DEFAULT_SECONDS: u16 = 30;
    pub const MAX_SECONDS: u16 = 60;
    pub const ENABLE: &str = "EISPLANET_DEV_CONSOLE";

    pub use super::SandboxWeatherPreset as Preset;

    /// Separate transient developer-only resource. Never registered for
    /// replication, never included in the world/profile or ordinary save.
    #[derive(Resource)]
    pub struct Override {
        profile: WorldProfile,
        epoch: u64,
        start_tick: u64,
        end_tick: u64,
        preset: Preset,
        field: WeatherField,
    }
    impl Override {
        pub fn new(
            volume: &VolumeRound,
            anchor: DVec3,
            epoch: u64,
            preset: Preset,
            seconds: u16,
        ) -> Result<Self, String> {
            if !(1..=MAX_SECONDS).contains(&seconds) {
                return Err(format!(
                    "Weather duration must be 1..={MAX_SECONDS} seconds"
                ));
            }
            let start_tick = volume.simulation_tick;
            let end_tick = start_tick
                .checked_add((f64::from(seconds) * TICK_HZ).round() as u64)
                .ok_or("Weather duration exceeds authoritative tick range")?;
            let field = WeatherField::sandbox_override(&volume.profile, anchor, start_tick, preset)?;
            Ok(Self {
                profile: volume.profile.clone(),
                epoch,
                start_tick,
                end_tick,
                preset,
                field,
            })
        }
        pub fn active_field(&self, round: &VolumeRound, epoch: u64) -> Option<&WeatherField> {
            (self.epoch == epoch
                && self.profile == round.profile
                && (self.start_tick..self.end_tick).contains(&round.simulation_tick))
            .then_some(&self.field)
        }
        pub fn status(&self, round: &VolumeRound, epoch: u64) -> Option<(Preset, u64)> {
            self.active_field(round, epoch)?;
            Some((self.preset, self.end_tick - round.simulation_tick))
        }
    }

    pub fn authority(
        explicit: bool,
        leased_sandbox: bool,
        role: Option<Role>,
        local: Option<PlayerId>,
        status: Option<&NetStatus>,
        requests: Option<&NetRequests>,
    ) -> bool {
        explicit
            && leased_sandbox
            && role == Some(Role::Solo)
            && local == Some(PlayerId::HOST)
            && status == Some(&NetStatus::Offline)
            && requests.is_some_and(|r| r.0.is_empty())
    }

    #[derive(SystemParam)]
    pub(crate) struct Gate<'w> {
        override_: Option<Res<'w, Override>>,
        context: Option<Res<'w, Context>>,
        role: Option<Res<'w, Role>>,
        local: Option<Res<'w, LocalPlayer>>,
        status: Option<Res<'w, NetStatus>>,
        requests: Option<Res<'w, NetRequests>>,
        epoch: Option<Res<'w, SnapshotEpoch>>,
    }
    impl Gate<'_> {
        /// Guard at the actual consumer as well as command dispatch: no stale
        /// override survives even a same-frame networking or round transition.
        pub(crate) fn field(&self, round: &VolumeRound) -> Option<&WeatherField> {
            let active = test_world::active();
            let leased = self.context.as_deref().is_some_and(|ctx| {
                ctx.mode() == Mode::Sandbox
                    && active.mode() == Mode::Sandbox
                    && ctx.root().is_some()
                    && ctx.root() == active.root()
                    && ctx.data_root() == active.data_root()
            });
            if !authority(
                std::env::var(ENABLE).is_ok_and(|s| s == "1"),
                leased,
                self.role.as_deref().copied(),
                self.local.as_deref().map(|p| p.0),
                self.status.as_deref(),
                self.requests.as_deref(),
            ) {
                return None;
            }
            self.override_
                .as_deref()?
                .active_field(round, self.epoch.as_deref()?.0)
        }
    }
}

impl WeatherSample {
    /// Existing E191/E176 adapter contract; graphics caps and optical
    /// multipliers remain with E176. Reduced flashes are local only.
    pub fn presentation(
        self,
        exterior: bool,
        shelters: Vec<ShelterBox>,
        reduce_flashes: bool,
    ) -> AuthoritativeWeatherSample {
        AuthoritativeWeatherSample {
            ground_absolute: self.ground_absolute,
            east_world: self.east_world,
            wind_world_mps: self.wind_world_mps,
            // E176 validates up to 1e12 s. At ordinary game durations this
            // is the unchanged authoritative tick. For absurd centuries-
            // long sessions, saturate decorative particle time, never zone time.
            visual_time_s: (self.tick as f64 / TICK_HZ).min(1.0e12),
            fog: self.fog,
            snow: self.snow,
            ice_rain: self.ice_rain,
            storm: self.storm,
            thunder_flash: if exterior && !reduce_flashes {
                self.thunder_flash
            } else {
                0.
            },
            exterior,
            shelters,
        }
    }
    /// Supply the existing E180/E118 planner, preserving its actual epoch,
    /// shelter, time, forest and confirmed warning. No second storm source.
    pub fn apply_ambience(self, input: &mut AmbienceInput) {
        input.wind = self.wind;
        input.storm = self.storm;
    }
    /// Apply to the EXISTING E180 storm cue after its mixer-planned gains.
    /// No gain changes, no fabricated thunder source, no seek or extra cue.
    pub fn anchor_storm_cue(self, cue: &mut AmbienceCue) {
        if cue.layer == Layer::Storm {
            cue.absolute_position_m = self.storm_anchor_absolute.map(|p| p.to_array());
        }
    }
}

/// Real deterministic scene witness for the E127 production-app adapter
/// tests. No fabricated weather injection: both positions derive from the
/// same seeded storm front, actual generated terrain and confirmed tick.
#[cfg(test)]
pub(crate) fn adapter_front_witness(
    round: &mut VolumeRound,
    grid: &PlanetGrid,
) -> (u64, DVec3, DVec3) {
    let field = WeatherField::from_profile(&round.profile).unwrap();
    let original_tick = round.simulation_tick;
    for front in field.core.fronts.iter().filter(|f| f.kind == FrontKind::Storm) {
        let peak = (TICK_HZ * 1.1).round() as u64 / 2;
        let flash_tick =
            (front.lightning_period - front.lightning_phase + peak) % front.lightning_period;
        for k in 0..24 {
            let tick = flash_tick + k * front.lightning_period;
            round.simulation_tick = tick;
            let center = front.center(tick);
            let angle = front.outer_cos.acos() + 0.09;
            let a = center * (round.outer_radius(grid, center).unwrap() + 2.);
            for side in [-1., 1.] {
                let other = center * angle.cos() + front.axis * (angle.sin() * side);
                let b = other * (round.outer_radius(grid, other).unwrap() + 2.);
                let sa = field.sample_at(round, grid, a).unwrap();
                let sb = field.sample_at(round, grid, b).unwrap();
                if sa.storm - sb.storm > 0.30 && sa.fog > 0.001 && sa.thunder_flash > 0.1 {
                    round.simulation_tick = original_tick;
                    return (tick, a, b);
                }
            }
        }
    }
    round.simulation_tick = original_tick;
    panic!("expected a real Seed42 storm/clear front witness with fog and flash");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::Balancing,
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, patch::CELL_M},
        session::types::{Cause, HitShape, PlayerId, SurfaceHit},
        studio::{
            CameraFeed,
            ambience::AmbiencePlanner,
            display::{Graphics, Profile},
        },
        studio_weather_adapter,
        tools::{
            breath,
            thermal::{self, ToolEmission},
        },
    };
    use bevy::prelude::{Transform, World};

    fn fixture() -> (
        Balancing,
        PlanetGrid,
        HomeBase,
        VolumeRound,
        VolumeRound,
        WeatherField,
    ) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let host = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let guest = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let weather = WeatherField::from_profile(&profile).unwrap();
        (values, grid, home, host, guest, weather)
    }
    fn eye(round: &VolumeRound, grid: &PlanetGrid, d: DVec3, alt: f64) -> DVec3 {
        let d = d.normalize();
        d * (round.outer_radius(grid, d).unwrap() + alt)
    }
    fn valid(sample: WeatherSample) {
        assert!(
            [
                sample.wind,
                sample.cloud_cover,
                sample.fog,
                sample.snow,
                sample.ice_rain,
                sample.storm,
                sample.thunder_flash,
                sample.visibility_factor
            ]
            .into_iter()
            .all(|n| (0.0..=1.0).contains(&n))
        );
        assert!(sample.snow + sample.ice_rain <= 1.00001);
        assert!(
            sample.ground_absolute.is_finite()
                && sample.wind_world_mps.is_finite()
                && sample.east_world.is_finite()
        );
        assert!(
            sample
                .wind_world_mps
                .dot(sample.ground_absolute.normalize())
                .abs()
                < 1e-8
        );
    }

    #[test]
    fn e127_seed42_two_real_surface_observers_front_crossing_and_immutable_round() {
        let (values, grid, home, mut host, mut guest, weather) = fixture();
        let dir = home
            .point(DVec3::new(0., 0., home.ramp_front_z() - 2.5))
            .normalize();
        let ToolEmission::Pulse { hit: offer, .. } =
            thermal::tool_emission(&values, &host.profile, "atem").unwrap()
        else {
            panic!("actual pulse")
        };
        let tool = &values.werkzeuge["atem"];
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: breath::pulse_radius_m(tool)
                        + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
                },
                thermal: Some(offer),
                max_area_m2: Some(breath::pulse_area_m2(tool)),
            },
            thermal: offer,
        };
        let mut wallet = Ledger::default();
        let mut other_wallet = Ledger::default();
        host.process(&grid, &values, &mut wallet, &[hit.clone()])
            .unwrap();
        guest
            .process(&grid, &values, &mut other_wallet, &[hit])
            .unwrap();
        assert!(host.removed_m3() > 0. && wallet.earned > 0.);
        let frozen = (
            host.removed_m3().to_bits(),
            host.sample(&grid, dir).unwrap(),
            wallet.money.to_bits(),
            wallet.earned.to_bits(),
            wallet.completed,
            host.excavation.depth().stats().patches,
            host.net_dirty.clone(),
            host.render_dirty.clone(),
            host.net_dirty_fields.clone(),
        );
        let mut pair = None;
        'search: for front in weather.core.fronts.iter().filter(|f| f.kind == FrontKind::Storm) {
            for k in 0..24u64 {
                let tick = k * 1800;
                host.simulation_tick = tick;
                guest.simulation_tick = tick;
                let center = front.center(tick);
                let angle = front.outer_cos.acos() + 0.09;
                for side in [-1., 1.] {
                    let outside = center * angle.cos() + front.axis * (angle.sin() * side);
                    let a = eye(&host, &grid, center, 2.);
                    let b = eye(&guest, &grid, outside, 2.);
                    let sa = weather.sample_at(&host, &grid, a).unwrap();
                    let sb = weather.sample_at(&guest, &grid, b).unwrap();
                    if sa.storm - sb.storm > 0.30 {
                        assert_eq!(sa, weather.sample_at(&guest, &grid, a).unwrap());
                        assert_eq!(sb, weather.sample_at(&host, &grid, b).unwrap());
                        pair = Some((a, b, sa, sb, front.period_ticks));
                        break 'search;
                    }
                }
            }
        }
        let (a, b, sa, sb, period) = pair.expect("seed42 genuine contrasting front positions");
        valid(sa);
        valid(sb);
        println!(
            "E127 Seed42 shared tick={} host/storm={:.4} guest/storm={:.4} host/vis={:.4} guest/vis={:.4} surface chord={:.1}m",
            sa.tick,
            sa.storm,
            sb.storm,
            sa.visibility_factor,
            sb.visibility_factor,
            a.distance(b)
        );
        let mut span = 0.;
        let mut previous = sa;
        for i in 1..=90 {
            host.simulation_tick = sa.tick + i;
            let now = weather.sample_at(&host, &grid, a).unwrap();
            let delta = (now.storm - previous.storm)
                .abs()
                .max((now.fog - previous.fog).abs())
                .max((now.cloud_cover - previous.cloud_cover).abs());
            assert!(delta < 0.03, "temporal discontinuity {delta}");
            previous = now;
        }
        for i in 1..=10 {
            host.simulation_tick = sa.tick + period * i / 10;
            let now = weather.sample_at(&host, &grid, a).unwrap();
            valid(now);
            span = f32::max(span, (now.storm - sa.storm).abs());
        }
        assert!(span > 0.15, "front did not pass");
        assert_eq!(
            frozen,
            (
                host.removed_m3().to_bits(),
                host.sample(&grid, dir).unwrap(),
                wallet.money.to_bits(),
                wallet.earned.to_bits(),
                wallet.completed,
                host.excavation.depth().stats().patches,
                host.net_dirty.clone(),
                host.render_dirty.clone(),
                host.net_dirty_fields.clone()
            )
        );
        assert_eq!(host.removed_m3(), guest.removed_m3());
        assert_eq!(wallet.money, other_wallet.money);
        println!(
            "E127 front passage span={span:.4}, unchanged real removed_m3={} wallet={} completed={}",
            host.removed_m3(),
            wallet.money,
            wallet.completed
        );
    }

    #[test]
    fn e127_chart_boundary_poles_and_long_tick_modulo() {
        let (_, grid, _, mut host, _, weather) = fixture();
        host.simulation_tick = 9_365_234_123;
        let hex = grid.ids().next().unwrap();
        let other = grid.neighbors(hex)[0];
        let a = grid.center(hex);
        let b = grid.center(other);
        let mid = (a + b).normalize();
        let tangent = (a - b).normalize();
        let d = 0.01 / grid.radius();
        let pa = eye(&host, &grid, (mid + tangent * d).normalize(), 2.);
        let pb = eye(&host, &grid, (mid - tangent * d).normalize(), 2.);
        assert_ne!(grid.hex_at(pa), grid.hex_at(pb));
        let s = weather.sample_at(&host, &grid, pa).unwrap();
        let t = weather.sample_at(&host, &grid, pb).unwrap();
        for (x, y) in [
            (s.fog, t.fog),
            (s.cloud_cover, t.cloud_cover),
            (s.storm, t.storm),
            (s.snow, t.snow),
            (s.ice_rain, t.ice_rain),
        ] {
            assert!((x - y).abs() < 0.03, "hex seam {x} / {y}");
        }
        for d in [DVec3::Y, DVec3::NEG_Y, DVec3::X, DVec3::NEG_X] {
            let p = eye(&host, &grid, d, 2.);
            valid(weather.sample_at(&host, &grid, p).unwrap());
        }
        for f in &weather.core.fronts {
            assert!(
                f.center(u64::MAX)
                    .distance(f.center(u64::MAX % f.period_ticks))
                    < 1e-12
            );
            assert!(f.center(0).distance(f.center(f.period_ticks)) < 1e-12);
            let mut last = f.flash(0);
            for tick in 1..=f.lightning_period {
                let x = f.flash(tick);
                assert!((x - last).abs() < 0.12);
                last = x;
            }
        }
        host.simulation_tick = u64::MAX;
        valid(weather.sample_at(&host, &grid, pa).unwrap());
    }

    #[test]
    fn e127_real_adapter_reduced_flash_altitude_and_existing_storm_cue() {
        let (_, grid, _, mut host, _, weather) = fixture();
        let front = weather
            .core.fronts
            .iter()
            .find(|f| f.kind == FrontKind::Storm)
            .unwrap();
        let peak = (TICK_HZ * 1.1).round() as u64 / 2;
        host.simulation_tick =
            (front.lightning_period - front.lightning_phase + peak) % front.lightning_period;
        let d = front.center(host.simulation_tick);
        let p = eye(&host, &grid, d, 2.);
        let sample = weather.sample_at(&host, &grid, p).unwrap();
        valid(sample);
        assert!(sample.storm > 0.3 && sample.thunder_flash > 0.1);
        let high = weather
            .sample_at(&host, &grid, eye(&host, &grid, d, grid.radius() * 0.13))
            .unwrap();
        assert_eq!(high.fog, 0.);
        assert_eq!(high.storm, 0.);
        assert_eq!(high.snow, 0.);
        assert!(sample.visibility_factor < high.visibility_factor);
        let mut w = World::new();
        let entity = w.spawn_empty().id();
        let camera = CameraFeed {
            entity,
            authoritative: Transform::from_translation((p - sample.ground_absolute).as_vec3()),
            absolute_position: p,
            render_origin: sample.ground_absolute,
        };
        let graphics = Graphics::profile(Profile::Quality).unwrap();
        let full = sample.presentation(true, vec![], false);
        let reduced = sample.presentation(true, vec![], true);
        assert_eq!(reduced.thunder_flash, 0.);
        assert_eq!(full.storm, reduced.storm);
        let normal =
            studio_weather_adapter::presentation(Some(&full), Some(camera), graphics, false, false)
                .unwrap();
        let safe = studio_weather_adapter::presentation(
            Some(&reduced),
            Some(camera),
            graphics,
            false,
            true,
        )
        .unwrap();
        assert!(normal.optics().flash > 0.);
        assert_eq!(safe.optics().flash, 0.);
        assert_eq!(
            normal.optics().sun_key_multiplier,
            safe.optics().sun_key_multiplier
        );
        assert_eq!(sample.presentation(false, vec![], false).thunder_flash, 0.);
        let mut input = AmbienceInput {
            epoch: 9,
            since_epoch_s: 42.,
            warning_active: true,
            ..Default::default()
        };
        sample.apply_ambience(&mut input);
        assert_eq!(input.epoch, 9);
        assert!(input.warning_active);
        assert_eq!(input.since_epoch_s, 42.);
        let mut planner = AmbiencePlanner::default();
        let mut cues = planner.update(input, 0.1);
        let original = cues;
        for c in &mut cues {
            sample.anchor_storm_cue(c);
        }
        for (before, after) in original.iter().zip(cues.iter()) {
            assert_eq!(before.clip.key, after.clip.key);
            assert_eq!(before.resume_frame, after.resume_frame);
            assert_eq!(before.gain, after.gain);
            if after.layer == Layer::Storm {
                assert!(DVec3::from_array(after.absolute_position_m.unwrap()).distance(p) < 57.);
            } else {
                assert_eq!(before.absolute_position_m, after.absolute_position_m);
            }
        }
    }

    #[test]
    fn e115_weather_actual_fronts_are_transient_and_preserve_frozen_world() {
        use super::developer::{Override, Preset};
        let (_, grid, home, mut host, mut other, normal) = fixture();
        host.simulation_tick = 1234;
        let tick = host.simulation_tick;
        let pos = eye(&host, &grid, home.anchor, 2.);
        let saved_profile = postcard::to_stdvec(&host.profile).unwrap();
        let before = (
            host.removed_m3().to_bits(),
            host.excavation.depth().stats().patches,
            host.net_dirty.clone(),
            host.render_dirty.clone(),
            host.net_dirty_fields.clone(),
        );
        let ordinary = normal.sample_at(&host, &grid, pos).unwrap();
        let ordinary_fronts = normal.core.fronts.clone();
        for (preset, min_cloud) in [
            (Preset::Clear, 0.),
            (Preset::Snow, 0.50),
            (Preset::Sleet, 0.50),
            (Preset::Fog, 0.25),
            (Preset::Storm, 0.60),
        ] {
            let o = Override::new(&host, pos, 9, preset, 30).unwrap();
            assert_eq!(o.status(&host, 9), Some((preset, 900)));
            let field = o.active_field(&host, 9).unwrap();
            let sample = field.sample_at(&host, &grid, pos).unwrap();
            valid(sample);
            assert_eq!(sample.tick, tick);
            assert!(sample.cloud_cover >= min_cloud);
            assert_eq!(field.sample_at(&host, &grid, pos).unwrap(), sample);
            assert_eq!(sample.ground_absolute, ordinary.ground_absolute);
            assert_eq!(sample.wind_world_mps, ordinary.wind_world_mps);
            if preset == Preset::Clear {
                assert_eq!(sample.cloud_cover, 0.);
                assert_eq!(
                    sample.fog + sample.snow + sample.ice_rain + sample.storm,
                    0.
                );
                assert_eq!(sample.visibility_factor, 1.);
            }
            if preset == Preset::Storm {
                assert!(sample.storm > 0.2 && sample.visibility_factor < 1.);
                let mut sound = AmbienceInput::default();
                sample.apply_ambience(&mut sound);
                assert_eq!(sound.storm, sample.storm);
                assert_eq!(sample.presentation(true, vec![], true).thunder_flash, 0.);
                let opposite = eye(&host, &grid, -home.anchor, 2.);
                assert_eq!(field.sample_at(&host, &grid, opposite).unwrap().storm, 0.);
                let high = eye(&host, &grid, home.anchor, grid.radius() * 0.13);
                assert_eq!(field.sample_at(&host, &grid, high).unwrap().storm, 0.);
            }
            assert!(o.active_field(&host, 10).is_none());
            other.profile.seed = WorldSeed(43);
            other.simulation_tick = tick;
            assert!(o.active_field(&other, 9).is_none());
            host.simulation_tick = tick - 1;
            assert!(o.active_field(&host, 9).is_none());
            host.simulation_tick = tick + 899;
            assert!(o.active_field(&host, 9).is_some());
            host.simulation_tick = tick + 900;
            assert!(o.active_field(&host, 9).is_none());
            host.simulation_tick = tick;
            println!(
                "E115 real E127 {preset:?} tick={} cloud={:.4} fog={:.4} snow={:.4} ice_rain={:.4} storm={:.4} vis={:.4}",
                sample.tick,
                sample.cloud_cover,
                sample.fog,
                sample.snow,
                sample.ice_rain,
                sample.storm,
                sample.visibility_factor
            );
        }
        assert_eq!(postcard::to_stdvec(&host.profile).unwrap(), saved_profile);
        assert_eq!(
            before,
            (
                host.removed_m3().to_bits(),
                host.excavation.depth().stats().patches,
                host.net_dirty.clone(),
                host.render_dirty.clone(),
                host.net_dirty_fields.clone()
            )
        );
        assert_eq!(normal.core.fronts, ordinary_fronts);
        assert_eq!(normal.sample_at(&host, &grid, pos).unwrap(), ordinary);
        assert!(Override::new(&host, DVec3::splat(f64::NAN), 9, Preset::Clear, 30).is_err());
        assert!(Override::new(&host, pos, 9, Preset::Clear, 0).is_err());
        assert!(Override::new(&host, pos, 9, Preset::Clear, 61).is_err());
        host.simulation_tick = u64::MAX - 10;
        assert!(Override::new(&host, pos, 9, Preset::Clear, 1).is_err());
    }

    #[test]
    fn e115_weather_consumer_authority_requires_actual_local_offline_lease() {
        use super::developer::authority;
        use crate::{
            net::sync::{NetRequest, NetRequests, NetStatus},
            session::Role,
        };
        let empty = NetRequests::default();
        let pending = NetRequests(vec![NetRequest::Leave]);
        let allowed = |explicit, leased, role, local, status, req| {
            authority(explicit, leased, role, local, status, req)
        };
        for explicit in [false, true] {
            for lease in [false, true] {
                for role in [None, Some(Role::Solo), Some(Role::Host), Some(Role::Guest)] {
                    for local in [None, Some(PlayerId::HOST), Some(PlayerId::GUEST)] {
                        for status in [
                            None,
                            Some(&NetStatus::Offline),
                            Some(&NetStatus::Connected),
                            Some(&NetStatus::Connecting),
                            Some(&NetStatus::Waiting),
                        ] {
                            for req in [None, Some(&empty), Some(&pending)] {
                                assert_eq!(
                                    allowed(explicit, lease, role, local, status, req),
                                    explicit
                                        && lease
                                        && role == Some(Role::Solo)
                                        && local == Some(PlayerId::HOST)
                                        && status == Some(&NetStatus::Offline)
                                        && req.is_some_and(|r| r.0.is_empty())
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn e127_invalid_profile_and_observer_fail_closed() {
        let (_, grid, _, host, _, weather) = fixture();
        assert!(weather.sample_at(&host, &grid, DVec3::ZERO).is_err());
        assert!(
            weather
                .sample_at(&host, &grid, DVec3::splat(f64::NAN))
                .is_err()
        );
        let mut profile = host.profile.clone();
        profile.seed = WorldSeed(43);
        assert_ne!(
            weather.core.fronts,
            WeatherField::from_profile(&profile).unwrap().core.fronts
        );
        let mut bad = weather.core.settings;
        bad.flash_max = 1.4;
        assert!(WeatherField::with_settings(&host.profile, bad).is_err());
    }
}
