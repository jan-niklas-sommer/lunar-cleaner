//! E191 read-only E176 boundary. E127 remains open: there is no production
//! weather authority in the E190 handoff. A caller must explicitly supply the
//! real future host-sampled weather and E126 time. Missing data -> None, not
//! guessed clear sky/storm, synthetic time, random flashes or new authority.
use crate::studio::{
    CameraFeed,
    display::{Graphics, Level},
    weather_fx::{ShelterBox, WeatherGeometry, WeatherInput, WeatherPresentation, WeatherQuality},
};
use bevy::{math::DVec3, prelude::*};

/// One presentation sample delivered by the future existing E127 owner.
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
