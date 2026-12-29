//! Shared pure E126 solar cycle; no ECS, clock, physics or save ownership.
use bevy::math::DVec3;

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
    pub(super) meridian: DVec3,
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
    pub(super) reference_east: DVec3,
}

pub(super) fn checked_unit(v: DVec3) -> Option<DVec3> {
    let len = v.length_squared();
    if len.is_finite() && len > 1e-20 {
        v.try_normalize()
    } else {
        None
    }
}

pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Floating remainder of a tiny negative number can round up to exactly 1.
/// Midnight must remain in the canonical half-open domain after longitude
/// projection, sandbox rebase or a very long real tick history.
pub(super) fn phase01(x: f64) -> f64 {
    let p = x.rem_euclid(1.0);
    if p == 1.0 || p == 0.0 { 0.0 } else { p }
}

impl DaylightCycle {
    /// Same E126 immutable terms, selected by the owning profile and exact
    /// shared station anchor. The caller supplies its actual confirmed tick
    /// frequency, never a second clock or a camera-local phase.
    pub fn from_terms(seconds:f64,declination_deg:f64,start_phase:f64,
        station_radial:DVec3,tick_hz:f64)->Result<Self,&'static str>{
        let ticks=(seconds*tick_hz).round();
        if !seconds.is_finite()||seconds<=0.||!tick_hz.is_finite()||tick_hz<=0.
            || !(1.0..=MAX_PERIOD_TICKS).contains(&ticks) {
            return Err(
                "kampagne.tag_nacht.tageslaenge_s: nicht als positive Simulationsperiode darstellbar",
            );
        }
        if !(0.0..1.0).contains(&start_phase) {
            return Err("kampagne.tag_nacht.startphase: muss in [0,1) liegen");
        }
        if !(-90.0..=90.0).contains(&declination_deg) {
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
            start_phase: start_phase,
            declination: declination_deg.to_radians(),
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

    /// Same exact E126 polar-safe body-space east supplied to a native
    /// presentation's existing radial frame; no camera/phase ownership.
    pub fn radial_east(self,radial:DVec3)->Result<DVec3,&'static str>{
        let up=checked_unit(radial).ok_or("E126 invalid observer radial")?;
        Ok(checked_unit(DVec3::Y.cross(up)).unwrap_or(self.reference_east))
    }
}
