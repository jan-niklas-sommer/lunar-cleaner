//! E191/E127 read-only E176 boundary. A caller explicitly supplies the actual
//! shared weather field sampled at the real volume tick and local camera.
//! Missing data -> None, not guessed clear sky/storm, synthetic time, random
//! flashes or a second simulation.
use crate::{
    game::home_base::HomeBase,
    planet::weather::WeatherSample,
    studio::{
        CameraFeed,
        display::{Graphics, Level},
        sky::RadialFrame,
        weather_fx::{
            ShelterBox, WeatherGeometry, WeatherInput, WeatherPresentation, WeatherQuality,
        },
    },
};
use bevy::{math::DVec3, prelude::*};

/// One read-only local view of the authoritative E127 field, shared by E235,
/// E176 and E180. No serialized resource, timer or separate weather owner.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct CampaignWeather {
    pub sample: WeatherSample,
    pub camera: Entity,
    pub observer: DVec3,
    pub shelter: f32,
    pub exterior: bool,
}
impl CampaignWeather {
    pub fn matches(self, camera: CameraFeed) -> bool {
        self.camera == camera.entity && self.observer == camera.absolute_position
    }
}

/// The real E81 open hangar roof/deck volume, including smooth edge fade.
/// Shared by the visual adapter and the existing E180 owner. No fake sealed
/// building, ventilation position or guessed door state.
pub(crate) fn station_shelter(home: &HomeBase, eye: DVec3) -> f32 {
    if !home.initialized || !home.enabled || !eye.is_finite() {
        return 0.;
    }
    let p = home.local(eye);
    let half_w = home.deck_half_width();
    let half_l = home.deck_half_length();
    let bottom = home.spec.deck_height_m;
    let top = bottom + home.spec.hangar_clear_height_m;
    if p.y < bottom || p.y > top || !p.is_finite() || half_w <= 0. || half_l <= 0. {
        return 0.;
    }
    let margin = (half_w - p.x.abs()).min(half_l - p.z.abs());
    let weight = (margin / (0.5 * half_w.min(half_l))).clamp(0., 1.);
    (0.65 * weight * weight * (3. - 2. * weight)) as f32
}

/// Conservatively exclude precip from the actual covered station deck and
/// roof in E176's E/up/S frame. Use all eight real corners, not a local guessed
/// axis-aligned home orientation; skip distant structures outside the patch.
pub(crate) fn station_precip_shelter(home: &HomeBase, sample: WeatherSample) -> Vec<ShelterBox> {
    if !home.initialized || !home.enabled || home.origin().distance(sample.ground_absolute) > 160. {
        return vec![];
    }
    let Ok(frame) = RadialFrame::from_up_east(
        sample.ground_absolute.normalize().as_vec3(),
        sample.east_world.as_vec3(),
    ) else {
        return vec![];
    };
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for x in [-home.deck_half_width(), home.deck_half_width()] {
        for z in [-home.deck_half_length(), home.deck_half_length()] {
            for y in [home.spec.deck_height_m, home.roof_top_y()] {
                let delta = (home.point(DVec3::new(x, y, z)) - sample.ground_absolute).as_vec3();
                let local = Vec3::new(
                    delta.dot(frame.east),
                    delta.dot(frame.up),
                    -delta.dot(frame.north),
                );
                lo = lo.min(local);
                hi = hi.max(local);
            }
        }
    }
    let box_ = ShelterBox {
        center_local: (lo + hi) * 0.5,
        half_extents: (hi - lo) * 0.5,
    };
    if box_.center_local.is_finite()
        && box_.half_extents.is_finite()
        && box_.half_extents.min_element() > 0.
    {
        vec![box_]
    } else {
        vec![]
    }
}

/// One presentation sample delivered by the existing E127 field.
/// Deliberately *not* an ECS Resource, simulation, replicated state or clock.
#[derive(Clone, Debug)]
pub struct AuthoritativeWeatherSample {
    /// Actual current snow/terrain surface anchor in planet-body metres.
    pub ground_absolute: DVec3,
    pub east_world: DVec3,
    pub wind_world_mps: DVec3,
    pub visual_time_s: f64,
    pub fog: f32,
    pub snow: f32,
    pub ice_rain: f32,
    pub storm: f32,
    pub thunder_flash: f32,
    /// Actual camera/shelter context supplied by gameplay, not a local guess.
    pub exterior: bool,
    pub shelters: Vec<ShelterBox>,
}
/// E176 uses one shared bounded quality for fog and precip. Honour the lower
/// active local cap when the independent settings disagree. OFF never adds
/// fog or particles; reduce-flashes is local and never changes host weather.
pub fn presentation(
    sample: Option<&AuthoritativeWeatherSample>,
    camera: Option<CameraFeed>,
    graphics: Graphics,
    reduced_motion: bool,
    reduce_flashes: bool,
) -> Option<WeatherPresentation> {
    let source = sample?;
    let camera = camera.filter(|c| c.valid())?;
    if !(source.ground_absolute.is_finite()
        && source.ground_absolute.length() > 0.
        && source.east_world.is_finite()
        && source.wind_world_mps.is_finite()
        && source.visual_time_s.is_finite()
        && [
            source.fog,
            source.snow,
            source.ice_rain,
            source.storm,
            source.thunder_flash,
        ]
        .into_iter()
        .all(|x| x.is_finite() && (0. ..=1.).contains(&x)))
    {
        return None;
    }
    let origin = camera.render_origin;
    if (camera.absolute_position - (origin + camera.authoritative.translation.as_dvec3())).length()
        > 0.05
    {
        return None;
    }
    let fog = graphics.fog != Level::Off;
    let precip = graphics.particles != Level::Off;
    let low = graphics.fog == Level::Low || graphics.particles == Level::Low;
    let ext = source.exterior;
    let half = (f32::from(graphics.sight_m) * 0.75).clamp(8., 58.);
    let p = WeatherPresentation {
        enabled: ext && (fog || precip),
        precipitation: precip,
        reduced_motion,
        reduce_flashes,
        quality: if low {
            WeatherQuality::GroundLow
        } else {
            WeatherQuality::VolumeHigh
        },
        geometry: WeatherGeometry {
            half_east_m: half,
            half_south_m: half,
            planet_radius_m: source.ground_absolute.length() as f32,
        },
        input: WeatherInput {
            origin_world: (source.ground_absolute - origin).as_vec3(),
            radial_up_world: source.ground_absolute.normalize().as_vec3(),
            east_hint_world: source.east_world.as_vec3(),
            camera_world: camera.authoritative.translation,
            camera_right_world: camera.authoritative.right().as_vec3(),
            camera_up_world: camera.authoritative.up().as_vec3(),
            wind_world_mps: source.wind_world_mps.as_vec3(),
            visual_time_s: source.visual_time_s,
            fog: if fog { source.fog } else { 0. },
            snow: if precip { source.snow } else { 0. },
            ice_rain: if precip { source.ice_rain } else { 0. },
            storm: source.storm,
            thunder_flash: if reduce_flashes {
                0.
            } else {
                source.thunder_flash
            },
            exterior: ext,
            shelters: source.shelters.clone(),
        },
        ..default()
    };
    p.validate().ok()?;
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::display::Profile;
    #[test]
    fn absent_authority_never_activates_weather_and_local_policy_fails_closed() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let origin = DVec3::new(0., 2000., 0.);
        let camera = CameraFeed {
            entity,
            authoritative: Transform::from_xyz(0., 2., 0.),
            absolute_position: origin + DVec3::Y * 2.,
            render_origin: origin,
        };
        let mut graphics = Graphics::profile(Profile::Balanced).unwrap();
        assert!(presentation(None, Some(camera), graphics, false, false).is_none());
        // Contract validation only, explicitly not evidence of live E127.
        let mut source = AuthoritativeWeatherSample {
            ground_absolute: origin,
            east_world: DVec3::X,
            wind_world_mps: DVec3::X * 7.,
            visual_time_s: 42.,
            fog: 0.6,
            snow: 0.7,
            ice_rain: 0.2,
            storm: 0.8,
            thunder_flash: 0.8,
            exterior: true,
            shelters: vec![],
        };
        graphics.fog = Level::Off;
        graphics.particles = Level::Low;
        let p = presentation(Some(&source), Some(camera), graphics, false, true).unwrap();
        assert_eq!(p.input.fog, 0.);
        assert_eq!(p.input.snow, 0.7);
        assert_eq!(p.input.thunder_flash, 0.);
        assert_eq!(p.quality, WeatherQuality::GroundLow);
        source.exterior = false;
        assert!(
            !presentation(Some(&source), Some(camera), graphics, false, false)
                .unwrap()
                .active()
        );
        source.fog = f32::NAN;
        assert!(presentation(Some(&source), Some(camera), graphics, false, false).is_none());
    }
}
