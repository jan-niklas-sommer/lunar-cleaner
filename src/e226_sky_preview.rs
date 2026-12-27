//! E226 optional static atmosphere using the handed-off E235 painting in the
//! one existing E169 pass, source-over the unchanged native starfield cubemap.
//! No day/night clock, weather simulation or second global light rig.
use crate::{
    local_presentation::LocalPresentationSet,
    palette::e226_preview_enabled,
    planet::{grid::PlanetGrid, ice::IceWorld, surface_query::outer_radius_world},
    session::GameState,
    studio::{
        StudioInputs, StudioSet,
        sky::{self, PaintedSky, RadialFrame, SkyInput, SkyMood, SkyPresentation},
    },
    world_origin::MainCamera,
};
use bevy::{camera::visibility::RenderLayers, light::Skybox, math::DVec3, prelude::*};

// Artistic presentation distances on the existing small game planet, not
// atmospheric physics or vehicle limits. E226's low 14 m flight stays fully
// atmospheric, the configured 60 m ship flight can reach the original stars.
const FULL_ATMOSPHERE_M: f64 = 18.;
const FULL_ORBIT_M: f64 = 60.;

fn orbit_at(camera: DVec3, surface_radius_m: f64) -> Result<f32, &'static str> {
    let radius = camera.length();
    if !radius.is_finite()
        || radius <= 0.
        || !surface_radius_m.is_finite()
        || surface_radius_m <= 0.
    {
        return Err("E226 invalid real radial camera/surface radius");
    }
    let height = radius - surface_radius_m;
    // The E235 shader applies its own continuous smoothstep to this normalized
    // parameter. Do not quantize altitude or apply a second optical easing.
    Ok(((height - FULL_ATMOSPHERE_M) / (FULL_ORBIT_M - FULL_ATMOSPHERE_M)).clamp(0., 1.) as f32)
}

fn static_sky(
    camera: DVec3,
    surface_radius_m: f64,
    sun: Vec3,
) -> Result<(SkyInput, PaintedSky), &'static str> {
    let orbit = orbit_at(camera, surface_radius_m)?;
    let up = camera
        .try_normalize()
        .ok_or("E226 invalid real radial up")?
        .as_vec3();
    let sun = sun
        .try_normalize()
        .ok_or("E226 invalid real light direction")?;
    // Canonical world axes provide a view-independent tangent; exact poles
    // fall back to another orthogonal world axis without singularity.
    let east = Vec3::Y.cross(up).try_normalize().unwrap_or(Vec3::X);
    let frame = RadialFrame::from_up_east(up, east)?;
    // The approved clear reference supplies optical/decorative values only.
    // Reconstruct the genuine existing E69 direction in this radial frame.
    // Neither reference_rig nor weather-derived time is applied here.
    let (mut input, mut art) = SkyMood::ClearIceDay.reference();
    input.radial_up = frame.up;
    input.east_hint = frame.east;
    input.latitude_deg = frame.up.y.clamp(-1., 1.).asin().to_degrees();
    input.sun_elevation_deg = frame.up.dot(sun).clamp(-1., 1.).asin().to_degrees();
    input.sun_azimuth_deg = sun.dot(frame.east).atan2(sun.dot(frame.north)).to_degrees();
    art.orbit = orbit;
    input.frame()?;
    art.validate()?;
    Ok((input, art))
}

fn camera_sky(
    grid: &PlanetGrid,
    ice: &IceWorld,
    camera: DVec3,
    sun: Vec3,
) -> Result<(SkyInput, PaintedSky), &'static str> {
    // One exact gameplay column sample, not the current render LOD, nominal
    // planet radius, camera-relative origin or a visual depth approximation.
    // The existing helper deliberately refuses failed volume samples. Only
    // actual legacy/sphere mode uses the original exact spherical surface.
    let surface =
        outer_radius_world(grid, Some(ice), camera).ok_or("E226 missing real radial surface")?;
    static_sky(camera, surface, sun)
}

#[derive(Component)]
struct PreviewSkyCamera;
fn feed(
    mut commands: Commands,
    state: Res<State<GameState>>,
    mut inputs: ResMut<StudioInputs>,
    mut painted: ResMut<PaintedSky>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    suns: Query<&Transform, With<DirectionalLight>>,
    cameras: Query<
        (
            Entity,
            Option<&RenderLayers>,
            Option<&Skybox>,
            Has<PreviewSkyCamera>,
        ),
        With<MainCamera>,
    >,
) {
    inputs.sky = None;
    if *state.get() != GameState::Playing {
        return;
    }
    let Some(c) = inputs.camera.filter(|c| c.valid()) else {
        return;
    };
    let Ok((entity, layers, cubemap, owned)) = cameras.get(c.entity) else {
        return;
    };
    // Wait for the real existing native cubemap. Never remove/replace it; the
    // E235 pass fades over that exact skybox and hides itself at full orbit.
    if cubemap.is_none_or(|sky| sky.image.is_none()) {
        return;
    }
    // A single real directional world light is a prerequisite. Do not
    // silently select between multiple rigs or create a preview sun.
    let (Ok(sun), Some(grid), Some(ice)) = (suns.single(), grid, ice) else {
        return;
    };
    let Ok((input, art)) = camera_sky(&grid, &ice, c.absolute_position, sun.rotation * Vec3::Z)
    else {
        return;
    };
    if layers.is_none_or(|mask| !mask.iter().any(|i| i == sky::SKY_LAYER)) {
        let mask = layers.cloned().unwrap_or_default().with(sky::SKY_LAYER);
        commands.entity(entity).insert(mask);
    }
    if !owned {
        commands.entity(entity).insert(PreviewSkyCamera);
        info!(
            "REVIEW E226 existing Studio E235 clear reference over original Skybox: actual sun elevation_deg={:.3} azimuth_deg={:.3} radial orbit={:.4} fixed decorative phase; no weather/clock",
            input.sun_elevation_deg, input.sun_azimuth_deg, art.orbit
        );
    }
    painted.set_if_neq(art);
    // One writer to the already registered Studio integration. E176 optics,
    // when genuinely supplied in the future, remain Studio's responsibility.
    inputs.sky = Some(SkyPresentation {
        enabled: true,
        input,
        reduced_motion: true,
        layer: sky::SKY_LAYER,
    });
}
pub struct ArtSkyPreviewPlugin;
impl ArtSkyPreviewPlugin {
    fn install(app: &mut App, enabled: bool) {
        if !enabled {
            return;
        }
        app.insert_resource(SkyMood::ClearIceDay.reference().1)
            .add_systems(
                Update,
                feed.after(LocalPresentationSet::Feed)
                    .before(StudioSet::ApplyInputs),
            );
    }
}
impl Plugin for ArtSkyPreviewPlugin {
    fn build(&self, app: &mut App) {
        Self::install(app, e226_preview_enabled());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::volume_round::VolumeRound,
        studio::CameraFeed,
    };

    #[test]
    fn actual_sun_reconstructed_at_poles_and_ordinary_radial_directions() {
        let (reference, reference_art) = SkyMood::ClearIceDay.reference();
        for up in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(0.3, 0.8, -0.5).normalize(),
        ] {
            let sun = (up * 0.68 + up.any_orthonormal_vector() * 0.72).normalize();
            let (input, art) = static_sky(up.as_dvec3() * 2002., 2000., sun).unwrap();
            let recovered = input.sun_direction(input.frame().unwrap());
            assert!(recovered.distance(sun) < 1e-5);
            assert_eq!(input.motion_phase, reference.motion_phase);
            assert_eq!(input.day_phase, reference.day_phase);
            assert_eq!(input.intensity, reference.intensity);
            assert_eq!(input.clarity, reference.clarity);
            assert_eq!(input.aurora_intensity, reference.aurora_intensity);
            assert_eq!(art, reference_art);
        }
        assert!(static_sky(DVec3::ZERO, 2000., Vec3::Y).is_err());
        assert!(static_sky(DVec3::Y * 2000., f64::NAN, Vec3::Y).is_err());
        assert!(static_sky(DVec3::Y * 2000., 2000., Vec3::ZERO).is_err());
    }

    fn volume_world() -> (PlanetGrid, IceWorld) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        (grid, ice)
    }

    #[test]
    fn e235_orbit_is_continuous_relative_to_real_generated_column_not_nominal_radius() {
        let (grid, ice) = volume_world();
        let volume = ice.volume().unwrap();
        let (dir, surface) = grid
            .ids()
            .filter_map(|id| {
                let dir = grid.center(id).normalize();
                let surface = volume.outer_radius(&grid, dir)?;
                ((surface - grid.radius()).abs() > 0.5).then_some((dir, surface))
            })
            .next()
            .expect("actual non-spherical generated ice");
        let sun = Vec3::new(0.4, 0.8, -0.3).normalize();
        for (height, expected) in [
            (0., 0.),
            (14., 0.),
            (18., 0.),
            (28.5, 0.25),
            (39., 0.5),
            (49.5, 0.75),
            (60., 1.),
            (120., 1.),
        ] {
            let (input, art) = camera_sky(&grid, &ice, dir * (surface + height), sun).unwrap();
            assert!(
                (art.orbit - expected).abs() < 1e-6,
                "actual height {height}, orbit {}",
                art.orbit
            );
            assert!(input.sun_direction(input.frame().unwrap()).distance(sun) < 1e-5);
        }
        assert!((orbit_at(dir * (surface + 39.), grid.radius()).unwrap() - 0.5).abs() > 0.01);
        // Signed support/floating-origin invariance is based on the absolute
        // radial position, never a camera-local offset or planet centre.
        let before = orbit_at(dir * (surface + 38.99), surface).unwrap();
        let after = orbit_at(dir * (surface + 39.01), surface).unwrap();
        assert!(before < 0.5 && after > 0.5 && after - before < 0.001);
    }

    #[test]
    fn e235_core_gate_preserves_existing_cubemap_and_default_camera_layers() {
        for enabled in [false, true] {
            let (grid, ice) = volume_world();
            let dir = DVec3::Y;
            let ground = outer_radius_world(&grid, Some(&ice), dir).unwrap();
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(State::new(GameState::Playing))
                .insert_resource(grid)
                .insert_resource(ice)
                .init_resource::<StudioInputs>()
                .init_resource::<Assets<Image>>();
            let w = app.world_mut();
            let original = w.resource_mut::<Assets<Image>>().add(Image::default());
            let box_component = Skybox {
                image: Some(original.clone()),
                brightness: crate::starfield::SKY_BRIGHTNESS,
                ..default()
            };
            let base_layers = RenderLayers::from_layers(&[0, 28]);
            let camera = w
                .spawn((MainCamera, box_component.clone(), base_layers.clone()))
                .id();
            let other = w.spawn((box_component, RenderLayers::layer(0))).id();
            w.spawn((DirectionalLight::default(), Transform::IDENTITY));
            let mut c = CameraFeed {
                entity: camera,
                authoritative: Transform::IDENTITY,
                absolute_position: dir * (ground + 39.),
                render_origin: dir * (ground + 39.),
            };
            w.resource_mut::<StudioInputs>().camera = Some(c);
            ArtSkyPreviewPlugin::install(&mut app, enabled);
            app.update();
            let w = app.world_mut();
            assert_eq!(w.resource::<StudioInputs>().sky.is_some(), enabled);
            assert_eq!(w.contains_resource::<PaintedSky>(), enabled);
            let expected = if enabled {
                base_layers.clone().with(sky::SKY_LAYER)
            } else {
                base_layers.clone()
            };
            assert_eq!(*w.get::<RenderLayers>(camera).unwrap(), expected);
            assert_eq!(
                *w.get::<RenderLayers>(other).unwrap(),
                RenderLayers::layer(0)
            );
            assert_eq!(
                w.get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
            assert_eq!(
                w.get::<Skybox>(other).unwrap().image.as_ref(),
                Some(&original)
            );
            if enabled {
                assert!((w.resource::<PaintedSky>().orbit - 0.5).abs() < 1e-6);
                c.absolute_position = dir * (ground + 120.);
                // Actual world position changes, render-relative camera remains zero.
                c.render_origin = c.absolute_position;
                w.resource_mut::<StudioInputs>().camera = Some(c);
                app.update();
                let w = app.world_mut();
                assert_eq!(w.resource::<PaintedSky>().orbit, 1.);
                assert_eq!(
                    w.get::<Skybox>(camera).unwrap().image.as_ref(),
                    Some(&original)
                );
                w.resource_mut::<StudioInputs>().camera = None;
                app.update();
                assert!(app.world().resource::<StudioInputs>().sky.is_none());
                assert_eq!(
                    app.world().get::<Skybox>(camera).unwrap().image.as_ref(),
                    Some(&original)
                );
            }
        }
    }
}
