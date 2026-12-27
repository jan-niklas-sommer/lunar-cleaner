//! E126 authoritative daylight; no ECS clock, world scheduler, second sky,
//! or camera-dependent sun. Read the actual saved/replicated Volume tick.
//! The existing E69 light and E235 Studio adapter are the only writers.
use crate::{
    balancing::campaign::DayNightSettings,
    session::TICK_HZ,
    studio::sky::{PaintedSky, RadialFrame, SkyInput, SkyLightSample},
};
use bevy::{math::DVec3, prelude::*};
pub(crate) mod review;

const TAU: f64 = std::f64::consts::TAU;
/// At f64's last integer precision step the phase is still deterministic.
/// Reject periods beyond this rather than silently saturating a u64 cast.
const MAX_PERIOD_TICKS: f64 = (1_u64 << 53) as f64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DaylightCycle {
    period_ticks: u64,
    start_phase: f64,
    /// Fixed effective declination for this frozen campaign/planet (no
    /// separate yearly cycles until the planet descriptor supplies that).
    declination: f64,
    /// One frozen, body-space noon meridian, from the agreed station anchor.
    meridian: DVec3,
    east: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolarInstant {
    pub tick: u64,
    /// Global rotational phase; zero = midnight on the reference meridian.
    pub phase: f64,
    /// Observer-independent, planet-body direction TO the sun.
    pub direction_to_sun: DVec3,
    reference_meridian: DVec3,
    reference_east: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub struct DaylightObserver {
    /// Local time at this radial position for HUD/clock displays only.
    pub local_phase: f64,
    pub sky: SkyInput,
    pub painted: PaintedSky,
    /// Same body sun direction as SolarInstant; colours/lux multipliers are
    /// about this observer's horizon and optical clarity, only presentation.
    pub light: SkyLightSample,
    /// 0..1, local contribution for exposure. Real biome/ice inputs only.
    pub forest_cover: f32,
    /// Relative to the camera's authored/base exposure. Negative brightens
    /// the darker forest/night, never multiply or accumulate into the base.
    pub target_ev100_offset: f32,
}

/// Latest local sample of the ONE campaign sun. This is presentation only,
/// not a second world clock. HUD/real station-lamp adapters may read it.
#[derive(Resource, Clone, Copy, Debug)]
pub struct CampaignDaylight {
    pub instant: SolarInstant,
    pub observer: DaylightObserver,
    /// Distinct tagged station fixtures can apply this to authored intensity.
    pub station_factor: f32,
}

fn checked_unit(v: DVec3) -> Option<DVec3> {
    let len = v.length_squared();
    if len.is_finite() && len > 1e-20 {
        v.try_normalize()
    } else {
        None
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn unit_interval(x: f32) -> bool {
    (0.0..=1.0).contains(&x)
}
/// Floating remainder of a tiny negative number can round up to exactly 1.
/// Midnight must remain in the canonical half-open domain after longitude
/// projection, sandbox rebase or a very long real tick history.
fn phase01(x: f64) -> f64 {
    let p = x.rem_euclid(1.0);
    if p == 1.0 || p == 0.0 { 0.0 } else { p }
}

/// Rebase only the existing frozen-cycle presentation phase at a confirmed
/// shared sandbox tick. Neither the simulation tick nor stored campaign
/// settings change. All real clients and station/sky consumers still use the
/// same DaylightCycle and actual advancing u64 tick.
pub fn sandbox_day_settings(
    settings: &DayNightSettings,
    station_radial: DVec3,
    tick: u64,
    phase: f64,
) -> Result<DayNightSettings, &'static str> {
    if !phase.is_finite() || !(0.0..1.0).contains(&phase) {
        return Err("invalid sandbox solar phase");
    }
    let cycle = DaylightCycle::from_settings(settings, station_radial)?;
    let period = cycle.period_ticks();
    let mut effective = settings.clone();
    effective.startphase = phase01(phase - (tick % period) as f64 / period as f64);
    DaylightCycle::from_settings(&effective, station_radial)?;
    Ok(effective)
}

impl DaylightCycle {
    /// Build once from the host-frozen E113 settings and the actual same
    /// HomeBase.anchor on both sides, never a camera or a guest-local TOML.
    pub fn from_settings(
        s: &DayNightSettings,
        station_radial: DVec3,
    ) -> Result<Self, &'static str> {
        let ticks = (s.tageslaenge_s * TICK_HZ).round();
        if !(1.0..=MAX_PERIOD_TICKS).contains(&ticks) {
            return Err(
                "kampagne.tag_nacht.tageslaenge_s: nicht als positive Simulationsperiode darstellbar",
            );
        }
        if !(0.0..1.0).contains(&s.startphase) {
            return Err("kampagne.tag_nacht.startphase: muss in [0,1) liegen");
        }
        if !(-90.0..=90.0).contains(&s.achsenneigung_grad) {
            return Err("kampagne.tag_nacht.achsenneigung_grad: muss in [-90,90] liegen");
        }
        let home = checked_unit(station_radial).ok_or("E126 invalid station radial")?;
        // Near a pole, the home longitude is intrinsically ill-defined.
        // Fall back to the fixed body +Z meridian for this planet (not to
        // a camera or animator), which is shared and stable after rejoin.
        let meridian = checked_unit(DVec3::new(home.x, 0.0, home.z)).unwrap_or(DVec3::Z);
        let east = DVec3::Y.cross(meridian).normalize();
        Ok(Self {
            period_ticks: ticks as u64,
            start_phase: s.startphase,
            declination: s.achsenneigung_grad.to_radians(),
            meridian,
            east,
        })
    }

    pub fn period_ticks(self) -> u64 {
        self.period_ticks
    }

    /// Keep the modulo in integer space. Directly converting a long-running
    /// save's u64 to f32/f64 would lose the final ticks and introduce drift.
    pub fn instant(self, simulation_tick: u64) -> SolarInstant {
        let phase = phase01(
            self.start_phase
                + (simulation_tick % self.period_ticks) as f64 / self.period_ticks as f64,
        );
        // East at sunrise (quarter phase), west at sunset. At exact polar
        // declinations, the body-space vector approaches the fixed pole.
        let (s, c) = (TAU * (phase - 0.5)).sin_cos();
        let (polar, equatorial) = self.declination.sin_cos();
        let direction = (self.meridian * c * equatorial - self.east * s * equatorial
            + DVec3::Y * polar)
            .normalize();
        SolarInstant {
            tick: simulation_tick,
            phase,
            direction_to_sun: direction,
            reference_meridian: self.meridian,
            reference_east: self.east,
        }
    }
}

impl SolarInstant {
    /// A truly local elevation from the shared solar vector. No special
    /// latitude table, no per-hex/per-player independently advancing phase.
    pub fn elevation_deg(self, radial: DVec3) -> Result<f32, &'static str> {
        let up = checked_unit(radial).ok_or("E126 invalid observer radial")?;
        Ok(self
            .direction_to_sun
            .dot(up)
            .clamp(-1.0, 1.0)
            .asin()
            .to_degrees() as f32)
    }

    pub fn local_phase(self, radial: DVec3) -> Result<f64, &'static str> {
        let up = checked_unit(radial).ok_or("E126 invalid observer radial")?;
        let eq = DVec3::new(up.x, 0.0, up.z);
        let longitude = if eq.length_squared() <= 1e-20 {
            0.0
        } else {
            eq.dot(self.reference_east)
                .atan2(eq.dot(self.reference_meridian))
        };
        Ok(phase01(self.phase + longitude / TAU))
    }

    /// A presentation multiplier for the actual station/work lamps, sampled
    /// at their own radial location. Existing warm hue and shadows stay with
    /// the original light rig. No dependence on host/guest camera route.
    pub fn station_light_factor(self, station_radial: DVec3) -> Result<f32, &'static str> {
        let daylight = smooth(-9., 10., self.elevation_deg(station_radial)?);
        Ok(0.28 + 0.72 * (1.0 - daylight))
    }

    /// Single source of input to the existing sky pass and the existing light
    /// rig. E127 later supplies *confirmed local weather optics*; clarity,
    /// cloud_cover, orbit and forest_cover are never inferred from local time.
    /// The absolute camera position may be provided directly; only its
    /// normalized radial matters for the light. Orbit must be normalized
    /// by the existing E235 actual-surface-height calculation.
    pub fn observer(
        self,
        radial: DVec3,
        clarity: f32,
        cloud_cover: f32,
        orbit: f32,
        forest_cover: f32,
    ) -> Result<DaylightObserver, &'static str> {
        if ![clarity, cloud_cover, orbit, forest_cover]
            .into_iter()
            .all(unit_interval)
        {
            return Err("E126 invalid normalized optical input");
        }
        let up = checked_unit(radial).ok_or("E126 invalid observer radial")?;
        let east = checked_unit(DVec3::Y.cross(up)).unwrap_or(self.reference_east);
        let frame = RadialFrame::from_up_east(up.as_vec3(), east.as_vec3())?;
        let sun = self.direction_to_sun.as_vec3();
        let elevation = self.elevation_deg(up)?;
        let azimuth = sun.dot(frame.east).atan2(sun.dot(frame.north)).to_degrees();
        let sky = SkyInput {
            radial_up: frame.up,
            east_hint: frame.east,
            latitude_deg: up.y.clamp(-1., 1.).asin().to_degrees() as f32,
            sun_elevation_deg: elevation,
            sun_azimuth_deg: azimuth,
            // E169 rotates the world-space stellar field around the true
            // spin axis; use the GLOBAL phase. Only the HUD uses local phase.
            day_phase: self.phase as f32,
            motion_phase: self.phase as f32,
            intensity: 1.0,
            clarity,
            aurora_intensity: 1.0,
        };
        let painted = PaintedSky::from_weather(sky, cloud_cover, orbit)?;
        let mut light = sky.lights()?;
        // E169 reconstructs the vector from local angles (sufficient for
        // pixels); for real directional-light transform use the common
        // authoritative vector, exactly, even at zenith or a pole.
        light.direction_to_sun = sun;
        let visual_night = 1.0 - smooth(-19.0, 8.0, elevation);
        let target_ev100_offset = (-0.6 * visual_night
            - 0.55 * forest_cover * (0.65 + 0.35 * clarity))
            * (1.0 - smooth(0.12, 0.85, orbit));
        Ok(DaylightObserver {
            local_phase: self.local_phase(up)?,
            sky,
            painted,
            light,
            forest_cover,
            target_ev100_offset,
        })
    }
}

/// A smooth, cheaply computed biome/thaw factor for the local exposure
/// adapter. Sample true E107 weight and E98 residual, not the mesh LOD,
/// animated textures, dormant objects, or a discontinuous dominant biome.
/// Art-only fade: the renderer must not use it to release nature or alter ice.
pub fn terrain_forest_cover(
    canopy_biome_weight: f32,
    remaining_ice_m: f64,
) -> Result<f32, &'static str> {
    if !unit_interval(canopy_biome_weight) || !remaining_ice_m.is_finite() || remaining_ice_m < 0.0
    {
        return Err("E126 invalid biome/residual");
    }
    Ok(canopy_biome_weight * (1.0 - smooth(0.0, 0.35, remaining_ice_m.min(1.0) as f32)))
}

/// Local camera presentation state only. It doesn't advance a solar phase,
/// change physics or get serialized/replicated. A newly active camera starts
/// from the correct sampled target; later movement blends exposure, never
/// resetting a night camera to noon while the host snapshot arrives.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExposureAdaptation {
    offset: Option<f32>,
}
impl ExposureAdaptation {
    pub fn sample(&mut self, target: f32, dt_s: f32) -> Result<f32, &'static str> {
        if !(-2.0..=0.0).contains(&target) || !dt_s.is_finite() || dt_s < 0.0 {
            return Err("E126 invalid exposure target/delta");
        }
        // Time constant is a local photographic presentation choice. A huge
        // frame gap (alt-tab/resume) cannot flash directly to a new exposure.
        let weight = 1.0 - (-dt_s.min(0.25) / 0.7).exp();
        let offset = self
            .offset
            .map_or(target, |previous| previous.lerp(target, weight));
        self.offset = Some(offset);
        Ok(offset)
    }

    pub fn reset(&mut self) {
        self.offset = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, campaign::CampaignSettings, strata::WorldSeed},
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{grid::PlanetGrid, volume_round::VolumeRound},
        save::format_v4::{SaveSnapshot, SavedWorld, VolumeSave, decode_payload, encode_payload},
        session::{RoundInfo, types::StateBlob},
    };

    fn settings(angle: f64, seconds: f64, start: f64) -> DayNightSettings {
        DayNightSettings {
            tageslaenge_s: seconds,
            achsenneigung_grad: angle,
            startphase: start,
        }
    }

    #[test]
    fn e126_equator_poles_and_hemispheres_share_one_sun_no_drift() {
        let c = DaylightCycle::from_settings(&settings(0., 120., 0.), DVec3::Z).unwrap();
        let n = c.period_ticks();
        for (tick, elevation, expected_sun) in [
            (0, -90., -DVec3::Z),
            (n / 4, 0., DVec3::X),
            (n / 2, 90., DVec3::Z),
            (3 * n / 4, 0., -DVec3::X),
            (n, -90., -DVec3::Z),
        ] {
            let solar = c.instant(tick);
            assert!(solar.direction_to_sun.distance(expected_sun) < 1e-12);
            assert!((solar.elevation_deg(DVec3::Z).unwrap() - elevation).abs() < 1e-5);
            let near = solar.observer(DVec3::Z, 1., 0.05, 0., 0.).unwrap();
            let far = solar.observer(-DVec3::Z, 1., 0.05, 0., 0.).unwrap();
            assert_eq!(near.light.direction_to_sun, far.light.direction_to_sun);
            assert!((near.sky.sun_elevation_deg + far.sky.sun_elevation_deg).abs() < 1e-5);
            assert!(((far.local_phase - near.local_phase).rem_euclid(1.) - 0.5).abs() < 1e-12);
            for local in [near, far] {
                assert!(
                    local
                        .sky
                        .sun_direction(local.sky.frame().unwrap())
                        .distance(solar.direction_to_sun.as_vec3())
                        < 1e-5
                );
            }
        }
        let polar = DaylightCycle::from_settings(&settings(23., 120., 0.), DVec3::Y).unwrap();
        for i in [
            0,
            1,
            n / 4,
            n / 2,
            3 * n / 4,
            u64::MAX - 2,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let instant = polar.instant(i);
            let north = instant.observer(DVec3::Y, 1., 0., 0., 0.).unwrap();
            let south = instant.observer(-DVec3::Y, 1., 0., 0., 0.).unwrap();
            assert!((north.sky.sun_elevation_deg - 23.).abs() < 1e-5);
            assert!((south.sky.sun_elevation_deg + 23.).abs() < 1e-5);
            assert_eq!(north.painted.night, 0.);
            assert_eq!(south.painted.night, 1.);
            assert!(
                north
                    .sky
                    .sun_direction(north.sky.frame().unwrap())
                    .distance(instant.direction_to_sun.as_vec3())
                    < 1e-5
            );
            assert!(
                south
                    .sky
                    .sun_direction(south.sky.frame().unwrap())
                    .distance(instant.direction_to_sun.as_vec3())
                    < 1e-5
            );
            assert_eq!(north.light.direction_to_sun, south.light.direction_to_sun);
            assert_eq!(
                instant.direction_to_sun,
                polar.instant(i % polar.period_ticks()).direction_to_sun
            );
        }
    }

    #[test]
    fn e126_dusk_sky_exposure_and_station_lights_have_no_discrete_jumps() {
        let c = DaylightCycle::from_settings(&settings(23., 120., 0.0), DVec3::Z).unwrap();
        let mut previous = c.instant(0).observer(DVec3::Z, 0.8, 0.2, 0., 0.4).unwrap();
        let mut last_light = c.instant(0).station_light_factor(DVec3::Z).unwrap();
        let mut maxima = [0.0_f32; 4];
        for i in 1..=c.period_ticks() {
            let instant = c.instant(i);
            let cur = instant.observer(DVec3::Z, 0.8, 0.2, 0., 0.4).unwrap();
            let station = instant.station_light_factor(DVec3::Z).unwrap();
            for (j, delta) in [
                (0, (cur.painted.night - previous.painted.night).abs()),
                (
                    1,
                    (cur.light.sun_multiplier - previous.light.sun_multiplier).abs(),
                ),
                (
                    2,
                    (cur.target_ev100_offset - previous.target_ev100_offset).abs(),
                ),
                (3, (station - last_light).abs()),
            ] {
                maxima[j] = maxima[j].max(delta);
            }
            assert!(cur.light.ambient_multiplier > 0.0);
            previous = cur;
            last_light = station;
        }
        assert!(maxima.into_iter().all(|d| d < 0.03), "{maxima:?}");
        assert!(maxima.into_iter().all(|d| d > 0.001), "{maxima:?}");
        let mut adap = ExposureAdaptation::default();
        assert_eq!(adap.sample(0., 0.).unwrap(), 0.0);
        let mut last = 0.0;
        for _ in 0..60 {
            let next = adap.sample(-1.0, 1.0 / 60.).unwrap();
            assert!(next < last && next > -1.0);
            last = next;
        }
        let mut split = ExposureAdaptation::default();
        split.sample(0., 0.).unwrap();
        for _ in 0..10 {
            split.sample(-1., 0.1).unwrap();
        }
        assert!((last - split.offset.unwrap()).abs() < 2e-6);
        let leaf = terrain_forest_cover(0.9, 0.).unwrap();
        let edge = terrain_forest_cover(0.9, 0.175).unwrap();
        let ice = terrain_forest_cover(0.9, 0.35).unwrap();
        assert!(leaf > edge && edge > ice && ice == 0.0);
        let noon = c.instant(c.period_ticks() / 2);
        let forest = noon.observer(DVec3::Z, 1., 0., 0., leaf).unwrap();
        let bare = noon.observer(DVec3::Z, 1., 0., 0., ice).unwrap();
        assert!(forest.target_ev100_offset < bare.target_ev100_offset);
        assert!(
            noon.observer(DVec3::Z, 1., 0., 1., leaf)
                .unwrap()
                .target_ev100_offset
                .abs()
                < 1e-6
        );
        adap.reset();
        assert_eq!(
            adap.sample(forest.target_ev100_offset, 0.).unwrap(),
            forest.target_ev100_offset
        );
        assert!(adap.sample(f32::NAN, 0.).is_err());
        assert!(adap.sample(0., f32::NAN).is_err());
        eprintln!(
            "E126 complete 120s/30Hz cycle: maximum one-tick night/sun/exposure/station deltas {maxima:?}; smooth exposure after one second {last:.6}"
        );
    }

    #[test]
    fn e126_rejoin_uses_real_volume_v4_tick_not_local_clock() {
        // Actual E113 frozen day/night policy. No runtime hard-coded default.
        let config = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let cycle = DaylightCycle::from_settings(&config.tag_nacht, home.anchor).unwrap();
        let mut host = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        // Advance the actual fixed Thaw phase from a late night resume
        // position. No synthetic f64 wall time; the same u64 is persisted.
        host.simulation_tick =
            ((1.0 - config.tag_nacht.startphase) * cycle.period_ticks() as f64).round() as u64 - 3;
        let mut ledger = Ledger::default();
        for _ in 0..3 {
            host.process(&grid, &values, &mut ledger, &[]).unwrap();
        }
        let before = cycle.instant(host.simulation_tick);
        let probe = -before.direction_to_sun;
        let scene = before.observer(probe, 0.98, 0.04, 0., 0.3).unwrap();
        assert_eq!(scene.painted.night, 1.0);
        let saved = VolumeSave::from_excavation(
            &profile,
            &host.excavation,
            &host.accounting,
            host.simulation_tick,
        )
        .unwrap();
        let payload = encode_payload(&SaveSnapshot {
            balancing: values.clone(),
            states: vec![StateBlob {
                key: "runde".into(),
                data: postcard::to_stdvec(&RoundInfo {
                    seed: profile.seed.0,
                })
                .unwrap(),
            }],
            world: SavedWorld::Volume(saved.clone()),
        })
        .unwrap();
        let decoded = decode_payload(&payload).unwrap();
        let SavedWorld::Volume(snapshot) = decoded.world else {
            panic!("volume lost")
        };
        let mut guest = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        guest.excavation = snapshot.stage_generated_excavation(&grid, &guest).unwrap();
        guest.accounting = snapshot.accounting;
        guest.simulation_tick = snapshot.simulation_tick;
        let agreed_config: CampaignSettings =
            postcard::from_bytes(&postcard::to_stdvec(&config).unwrap()).unwrap();
        // Explicit future host-frozen campaign DTO; not a new V4 field.
        agreed_config.validate().unwrap();
        let join_cycle =
            DaylightCycle::from_settings(&agreed_config.tag_nacht, home.anchor).unwrap();
        let after = join_cycle.instant(guest.simulation_tick);
        assert_eq!(before, after);
        let received_scene = after.observer(probe, 0.98, 0.04, 0., 0.3).unwrap();
        assert_eq!(scene.sky, received_scene.sky);
        assert_eq!(scene.painted, received_scene.painted);
        assert_eq!(
            scene.light.direction_to_sun,
            received_scene.light.direction_to_sun
        );
        assert_eq!(
            scene.target_ev100_offset,
            received_scene.target_ev100_offset
        );
        assert_eq!(
            before.station_light_factor(home.anchor),
            after.station_light_factor(home.anchor)
        );
        eprintln!(
            "E126 actual V4 seed42 saved tick {}: identical solar/body phase/sky at night after detached snapshot stage. Campaign settings decoded separately; no new V4 data or actual network session.",
            after.tick
        );
    }

    #[test]
    fn e126_midnight_fraction_never_rounds_outside_half_open_domain() {
        let epsilon = f64::EPSILON / 32.;
        assert_eq!((-epsilon).rem_euclid(1.), 1.);
        assert_eq!(phase01(-epsilon), 0.);
        let settings = settings(23., 720., 0.);
        let cycle = DaylightCycle::from_settings(&settings, DVec3::Z).unwrap();
        let time = 1. / cycle.period_ticks() as f64;
        let requested = f64::from_bits(time.to_bits() - 1);
        let effective = sandbox_day_settings(&settings, DVec3::Z, 1, requested).unwrap();
        assert!((0.0..1.0).contains(&effective.startphase));
        let actual = DaylightCycle::from_settings(&effective, DVec3::Z)
            .unwrap()
            .instant(1);
        assert!((actual.phase - requested).abs() < 1e-12);
        for tick in [0, 1, u64::MAX - 1, u64::MAX] {
            let instant = cycle.instant(tick);
            let almost_meridian = DVec3::new(-epsilon, 0., 1.);
            let local = instant.local_phase(almost_meridian).unwrap();
            assert!((0.0..1.0).contains(&local));
        }
    }

    #[test]
    fn e126_invalid_inputs_fail_closed_with_key() {
        for s in [
            settings(0., 0., 0.),
            settings(0., 1e60, 0.),
            settings(0., f64::NAN, 0.),
        ] {
            assert!(
                DaylightCycle::from_settings(&s, DVec3::Z)
                    .unwrap_err()
                    .contains("tageslaenge_s")
            );
        }
        assert!(
            DaylightCycle::from_settings(&settings(91., 120., 0.), DVec3::Z)
                .unwrap_err()
                .contains("achsenneigung_grad")
        );
        assert!(
            DaylightCycle::from_settings(&settings(0., 120., 1.), DVec3::Z)
                .unwrap_err()
                .contains("startphase")
        );
        assert!(DaylightCycle::from_settings(&settings(0., 120., 0.), DVec3::ZERO).is_err());
        let c = DaylightCycle::from_settings(&settings(0., 120., 0.), DVec3::Z).unwrap();
        let s = c.instant(1);
        assert!(s.observer(DVec3::ZERO, 1., 0., 0., 0.).is_err());
        assert!(s.observer(DVec3::Z, f32::NAN, 0., 0., 0.).is_err());
        assert!(s.observer(DVec3::Z, 1., 0., 1.001, 0.).is_err());
        assert!(terrain_forest_cover(1., -1.).is_err());
    }
}

/// A camera-independent presentation adapter for the existing authored station
/// fixtures. The E235 observer sample is published conditionally on a ready
/// camera; during camera replacement the same pure host-tick E126 calculation
/// supplies the *identical* station factor, never a local timer or extra sun.
/// Discard a sample from an old round/tick even when a replayed tick number
/// happens to match a new frozen profile.
pub(crate) fn station_factor_at_tick(
    settings: &DayNightSettings,
    station_radial: DVec3,
    tick: u64,
    published: Option<&CampaignDaylight>,
) -> Result<f32, &'static str> {
    let current = DaylightCycle::from_settings(settings, station_radial)?.instant(tick);
    let factor = current.station_light_factor(station_radial)?;
    if let Some(sample) =
        published.filter(|s| s.instant == current && s.station_factor.to_bits() == factor.to_bits())
    {
        Ok(sample.station_factor)
    } else {
        Ok(factor)
    }
}
