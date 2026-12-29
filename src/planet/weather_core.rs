//! Pure E127 deterministic weather front kernel shared by legacy Volume and
//! ForestSurfaceV1. No dependency on either terrain, balance profile,
//! renderer, weather authority or tick owner. Arithmetic/front recipe is
//! the original E127 code; callers provide the same confirmed rate/site.
use bevy::math::DVec3;

const TAU: f64 = std::f64::consts::TAU;
const MAX_TICKS: f64 = (1_u64 << 53) as f64;
const DOMAIN: u64 = 0x7765_6174_6865_7204; // independent of terrain and decoration

/// Local visual design constants, explicitly frozen from the same world
/// profile on both peers. No melt, fly speed, energy, or economy parameter.
/// No guest-local TOML settings or arbitrary wallclock-driven weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherSettings {
    pub front_count: u8,
    pub core_radius_m: f64,
    pub edge_m: f64,
    pub front_speed_mps: f64,
    pub fog_depth_m: f64,
    pub valley_probe_m: f64,
    pub advection_mps: f64,
    pub flash_max: f64,
}
impl WeatherSettings {
    /// Scale visual front sizes to the actual regional climate scale, with
    /// sane planet-relative limits on tiny worlds. World generation itself
    /// is unmodified. Version 1 defaults are part of the presentation contract.
    pub fn for_region(r: f64, region: f64) -> Result<Self, &'static str> {
        if !r.is_finite() || r <= 0. || !region.is_finite() || region <= 0. {
            return Err("E127 invalid frozen regional scale");
        }
        Ok(Self {
            front_count: 8,
            core_radius_m: (region * 1.52)
                .clamp(r * 0.14, r * 0.43),
            edge_m: (region * 0.42).clamp(r * 0.04, r * 0.12),
            front_speed_mps: 9.0,
            fog_depth_m: 24.0_f64.min(r * 0.12),
            valley_probe_m: 24.0_f64.min(r * 0.10),
            advection_mps: 6.5,
            flash_max: 0.62,
        })
    }
    pub(crate) fn validate(self, r: f64) -> Result<(), &'static str> {
        if !r.is_finite() || r <= 0. {
            return Err("E127 invalid planet radius");
        }
        if !(4..=12).contains(&self.front_count)
            || ![
                self.core_radius_m,
                self.edge_m,
                self.front_speed_mps,
                self.fog_depth_m,
                self.valley_probe_m,
                self.advection_mps,
            ]
            .into_iter()
            .all(|n| n.is_finite() && n > 0.)
            || self.core_radius_m <= self.edge_m
            || self.core_radius_m + self.edge_m >= r * 1.0
            || self.valley_probe_m >= r * 0.4
            || self.flash_max < 0.
            || self.flash_max > 0.8
            || !self.flash_max.is_finite()
        {
            return Err("E127 invalid visual weather settings");
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrontKind {
    Snow,
    Sleet,
    Fog,
    Storm,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Front {
    pub(crate) kind: FrontKind,
    pub(crate) axis: DVec3,
    pub(crate) radial0: DVec3,
    pub(crate) tangent0: DVec3,
    pub(crate) period_ticks: u64,
    pub(crate) phase_ticks: u64,
    pub(crate) inner_cos: f64,
    pub(crate) outer_cos: f64,
    pub(crate) amplitude: f64,
    pub(crate) lightning_period: u64,
    pub(crate) lightning_phase: u64,
    lightning_pulse_ticks: u64,
}
#[derive(Clone, Debug)]
pub struct WeatherCore {
    radius: f64,
    pub(crate) settings: WeatherSettings,
    prevailing_axis: DVec3,
    prevailing_second: DVec3,
    pub(crate) fronts: Vec<Front>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherSample {
    pub tick: u64,
    pub ground_absolute: DVec3,
    pub east_world: DVec3,
    /// Seed-stable local particle advection vector. E176 evaluates periodic
    /// advection using time*wind; no rapidly varying vector times long time.
    pub wind_world_mps: DVec3,
    /// Shared storm-dependent audible gust fraction; E180 applies its own
    /// slew, bus budget and shelter policy to this same front state.
    pub wind: f32,
    pub cloud_cover: f32,
    pub fog: f32,
    pub snow: f32,
    pub ice_rain: f32,
    pub storm: f32,
    pub thunder_flash: f32,
    /// Advisory optical transmission for landing/HUD; no control/physics.
    pub visibility_factor: f32,
    pub(crate) storm_anchor_absolute: Option<DVec3>,
}

fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
fn unit(seed: u64) -> f64 {
    (mix64(seed) >> 11) as f64 / (1_u64 << 53) as f64
}
fn sphere(seed: u64) -> DVec3 {
    let y = unit(seed ^ 0x2705_a7bc) * 2. - 1.;
    let phi = TAU * unit(seed ^ 0xd042_511a);
    let (s, c) = phi.sin_cos();
    let r = (1. - y * y).max(0.).sqrt();
    DVec3::new(r * c, y, r * s)
}
pub(crate) fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub(crate) fn clamp(x: f64) -> f64 {
    x.clamp(0., 1.)
}
pub(crate) fn valid_unit(v: DVec3) -> Option<DVec3> {
    let d = v.length_squared();
    if d.is_finite() && d > 1e-20 {
        v.try_normalize()
    } else {
        None
    }
}
fn period_ticks(seconds: f64, tick_hz: f64) -> Result<u64, &'static str> {
    let t = (seconds * tick_hz).round();
    if !(1.0..=MAX_TICKS).contains(&t) {
        Err("E127 invalid tick period")
    } else {
        Ok(t as u64)
    }
}
fn phase_tick(tick: u64, period: u64, offset: u64) -> u64 {
    // At most twice a 2^53-bound period, never overflow u64. Seed phase
    // and enormous save tick do not enter f64 before integer reduction.
    (tick % period + offset % period) % period
}
impl Front {
    pub(crate) fn center(self, tick: u64) -> DVec3 {
        let angle = TAU * phase_tick(tick, self.period_ticks, self.phase_ticks) as f64
            / self.period_ticks as f64;
        let (s, c) = angle.sin_cos();
        self.radial0 * c + self.tangent0 * s
    }
    pub(crate) fn strength(self, radial: DVec3, tick: u64) -> f64 {
        smooth(
            self.outer_cos,
            self.inner_cos,
            self.center(tick).dot(radial),
        ) * self.amplitude
    }
    pub(crate) fn flash(self, tick: u64) -> f64 {
        // A single rounded 1.1-second envelope per long seeded interval,
        // never a sequence of high-frequency pulses. Two observers sample
        // the SAME time phase before their local intensity/shelter policy.
        let pulse = self.lightning_pulse_ticks;
        let age = phase_tick(tick, self.lightning_period, self.lightning_phase);
        if age >= pulse {
            0.
        } else {
            (std::f64::consts::PI * age as f64 / pulse as f64)
                .sin()
                .powi(2)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherSite {
    pub radial: DVec3,
    pub ground: DVec3,
    pub altitude: f64,
    pub remaining: f64,
    pub temperature: f64,
    pub moisture: f64,
    pub valley: f64,
    /// Existing regional conifer + fungal fraction, independent of snow cap.
    pub forest_weight: f64,
}

impl WeatherCore {
    pub fn new(seed: u64, r: f64, settings: WeatherSettings, tick_hz: f64) -> Result<Self, &'static str> {
        settings.validate(r)?;
        if !tick_hz.is_finite() || !(1.0..=240.0).contains(&tick_hz) {
            return Err("E127 invalid shared tick rate");
        }
        let domain = mix64(seed ^ DOMAIN);
        let mut fronts = Vec::with_capacity(settings.front_count as usize);
        let kind_offset = (mix64(domain ^ 0x0249_ab31) % 4) as usize;
        for i in 0..settings.front_count {
            let key = mix64(domain ^ u64::from(i));
            let axis = sphere(key ^ 0x5738_1be2);
            let start = sphere(key ^ 0x2d0b_d397);
            let radial0 = valid_unit(start - axis * start.dot(axis))
                .unwrap_or_else(|| axis.any_orthonormal_vector());
            let tangent0 = axis.cross(radial0).normalize();
            let speed = settings.front_speed_mps * (0.78 + 0.44 * unit(key ^ 0x86bb_ac4f));
            let period = period_ticks(TAU * r / speed, tick_hz)?;
            let inner = (settings.core_radius_m * (0.78 + 0.39 * unit(key ^ 0x51b2_9c43))) / r;
            let outer = inner + settings.edge_m / r;
            let lightning = period_ticks(19. + 24. * unit(key ^ 0x9f4b_81dd), tick_hz)?;
            fronts.push(Front {
                kind: [
                    FrontKind::Snow,
                    FrontKind::Sleet,
                    FrontKind::Fog,
                    FrontKind::Storm,
                ][(usize::from(i) + kind_offset) % 4],
                axis,
                radial0,
                tangent0,
                period_ticks: period,
                phase_ticks: mix64(key ^ 0xa5cc_041f) % period,
                inner_cos: inner.cos(),
                outer_cos: outer.cos(),
                amplitude: 0.76 + 0.24 * unit(key ^ 0x3e7d_8f10),
                lightning_period: lightning,
                lightning_phase: mix64(key ^ 0x779c_016d) % lightning,
                lightning_pulse_ticks: (tick_hz * 1.1).round() as u64,
            });
        }
        Ok(Self {
            radius: r,
            settings,
            prevailing_axis: sphere(domain ^ 0x190a_90b8),
            prevailing_second: sphere(domain ^ 0x334b_ccd3),
            fronts,
        })
    }

    // Explicit rephasing of a genuine seed-selected front for old dev fixtures.
    pub(crate) fn rephase(&mut self, kind: Option<FrontKind>, radial: DVec3, start_tick: u64) -> Result<(), String> {
        if let Some(kind) = kind {
            // Preserve genuine front amplitude, speed/period, edge,
            // lightning period/phase and seed-specific prevailing wind.
            let mut front = self
                .fronts
                .iter()
                .copied()
                .find(|f| f.kind == kind)
                .ok_or("Missing E127 seeded front kind")?;
            let tangent = valid_unit(front.axis.cross(radial))
                .unwrap_or_else(|| radial.any_orthonormal_vector());
            let phase = TAU
                * phase_tick(start_tick, front.period_ticks, front.phase_ticks) as f64
                / front.period_ticks as f64;
            let (sin, cos) = phase.sin_cos();
            front.radial0 = radial * cos - tangent * sin;
            front.tangent0 = radial * sin + tangent * cos;
            front.axis = radial.cross(tangent);
            self.fronts = vec![front];
        } else {
            self.fronts.clear();
        }
        Ok(())
    }

    pub fn settings(&self) -> WeatherSettings { self.settings }

    pub fn sample_confirmed(&self, site: WeatherSite, tick: u64) -> Result<WeatherSample, &'static str> {
        if !site.radial.is_finite() || (site.radial.length_squared()-1.).abs()>1e-8
            || !site.ground.is_finite() || site.ground.length_squared() <= 0.
            || !site.altitude.is_finite() || site.altitude < 0.
            || !site.remaining.is_finite() || site.remaining < 0.
            || ![site.temperature,site.moisture,site.valley,site.forest_weight]
                .iter().all(|v| v.is_finite() && (0. ..=1.).contains(v))
        {
            return Err("E127 invalid confirmed weather site");
        }
        Ok(self.sample_site(site,tick))
    }

    pub(crate) fn sample_site(&self, site: WeatherSite, tick: u64) -> WeatherSample {
        let up = site.radial;
        let snow_cap = smooth(0.001, 0.26, site.remaining);
        let cold = clamp(1. - smooth(0.32, 0.82, site.temperature) + 0.25 * snow_cap);
        let wetness = clamp(0.40 + site.moisture * 0.60);
        let land_fade = 1.
            - smooth(
                self.settings.fog_depth_m * 0.12,
                self.settings.fog_depth_m,
                site.altitude,
            );
        let atmosphere = 1. - smooth(self.radius * 0.035, self.radius * 0.105, site.altitude);
        // Regional evergreen/fungal climate is more sheltered AFTER thaw;
        // completely icy terrain is still free. Not fake released foliage.
        let forest = site.forest_weight * (1. - snow_cap);
        let open = clamp(1. - 0.54 * forest);
        let mut cloud = 0.;
        let mut snow = 0.;
        let mut rain = 0.;
        let mut fog = 0.;
        let mut storm = 0.;
        let mut flash = 0.;
        let mut best_storm = 0.;
        let mut storm_offset = DVec3::ZERO;
        // Saturating union avoids hard switches at overlaps. Color and
        // visibility vary continuously across the same body's front zones.
        let add = |a: f64, b: f64| 1. - (1. - clamp(a)) * (1. - clamp(b));
        for front in &self.fronts {
            let f = front.strength(up, tick);
            if f <= 0. {
                continue;
            }
            match front.kind {
                FrontKind::Snow => {
                    cloud = add(cloud, 0.76 * f);
                    snow = add(snow, f * cold * (0.72 + 0.28 * wetness));
                    fog = add(fog, f * site.valley * wetness * 0.32);
                }
                FrontKind::Sleet => {
                    cloud = add(cloud, 0.82 * f);
                    // Freezing rain where there is remaining ice or cold,
                    // moist land, not in bare warm volcanic terrain.
                    let freeze = clamp(cold * 0.52 + snow_cap * 0.58);
                    rain = add(rain, f * wetness * freeze * (0.34 + 0.66 * (1. - cold)));
                    snow = add(snow, f * cold * cold * 0.40);
                    fog = add(fog, f * site.valley * wetness * 0.38);
                }
                FrontKind::Fog => {
                    cloud = add(cloud, 0.42 * f);
                    fog = add(fog, f * wetness * (0.17 + 0.83 * site.valley));
                }
                FrontKind::Storm => {
                    let strength = f * open * (0.68 + 0.32 * wetness);
                    cloud = add(cloud, f * 0.97);
                    storm = add(storm, strength);
                    snow = add(snow, strength * cold * 0.85);
                    rain = add(
                        rain,
                        strength
                            * wetness
                            * (1. - cold)
                            * 0.75
                            * smooth(0.02, 0.35, cold + snow_cap),
                    );
                    fog = add(fog, strength * wetness * (0.14 + 0.4 * site.valley));
                    flash = f64::max(
                        flash,
                        front.flash(tick) * strength * self.settings.flash_max,
                    );
                    // Smooth weighted direction rather than switching to
                    // one dominant centre (which could flip at overlap).
                    let center = front.center(tick);
                    storm_offset += (center - up * center.dot(up)) * strength;
                    best_storm += strength;
                }
            }
        }
        fog = clamp(fog * land_fade);
        cloud = clamp(cloud * atmosphere);
        snow = clamp(snow * atmosphere);
        rain = clamp(rain * atmosphere);
        storm = clamp(storm * atmosphere);
        flash = clamp(flash * atmosphere);
        let total = (snow + rain).max(1.);
        snow /= total;
        rain /= total;
        // Continuous, latitude-independent prevailing tangent. Unlike
        // instantaneous wind*long-runtime, advection cannot jump just
        // because a front passes. Existing particle shader owns motion.
        let advection = (self.prevailing_axis.cross(up) + 0.32 * self.prevailing_second.cross(up))
            * self.settings.advection_mps;
        let east = valid_unit(DVec3::Y.cross(up)).unwrap_or_else(|| up.any_orthonormal_vector());
        let wind = clamp((0.18 + 0.50 * storm + 0.13 * snow + 0.12 * rain) * atmosphere);
        let visibility =
            clamp(1. - (0.51 * fog + 0.31 * snow + 0.18 * rain + 0.24 * storm)).max(0.12);
        // Keep the existing storm clip's one actual key, but anchor its
        // lobe near the observer in the direction of the shared front.
        // Bounded 0..52m absolute tangent displacement, no second voice
        // and no duplicate listener-distance attenuation outside mixer.
        let anchor = if best_storm > 1e-8 && storm > 0.005 {
            let offset = storm_offset / (best_storm.max(1.0)) * 52.;
            valid_unit(site.ground + offset).map(|d| d * (site.ground.length() + 5.0))
        } else {
            None
        };
        WeatherSample {
            tick,
            ground_absolute: site.ground,
            east_world: east,
            wind_world_mps: advection * atmosphere,
            wind: wind as f32,
            cloud_cover: cloud as f32,
            fog: fog as f32,
            snow: snow as f32,
            ice_rain: rain as f32,
            storm: storm as f32,
            thunder_flash: flash as f32,
            visibility_factor: visibility as f32,
            storm_anchor_absolute: anchor,
        }
    }
}
