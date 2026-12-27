//! E226 optional static atmosphere for the native candidate only. Uses the
//! handed-off E169 background in place of (not layered over) the old main
//! starfield. Not a day/night clock, weather or another global light rig.
use crate::{
    local_presentation::LocalPresentationSet,
    palette::{ArtSkyOwner, e226_preview_enabled},
    session::GameState,
    studio::{
        StudioInputs, StudioSet,
        sky::{self, RadialFrame, SkyInput, SkyPresentation},
    },
    world_origin::MainCamera,
};
use bevy::{camera::visibility::RenderLayers, light::Skybox, prelude::*};

fn static_sky(up: Vec3, sun: Vec3) -> Result<SkyInput, &'static str> {
    let up = up.try_normalize().ok_or("E226 invalid real radial up")?;
    let sun = sun
        .try_normalize()
        .ok_or("E226 invalid real light direction")?;
    // Canonical world axes provide a view-independent tangent; exact
    // poles fall back to another orthogonal world axis without singularity.
    let east = Vec3::Y.cross(up).try_normalize().unwrap_or(Vec3::X);
    let frame = RadialFrame::from_up_east(up, east)?;
    let input = SkyInput {
        radial_up: frame.up,
        east_hint: frame.east,
        latitude_deg: up.y.clamp(-1., 1.).asin().to_degrees(),
        sun_elevation_deg: up.dot(sun).clamp(-1., 1.).asin().to_degrees(),
        sun_azimuth_deg: sun.dot(frame.east).atan2(sun.dot(frame.north)).to_degrees(),
        // Fixed decorative render phase only, not a purported local time.
        day_phase: 0.5,
        motion_phase: 0.,
        intensity: 0.9,
        clarity: 1.,
        aurora_intensity: 0.,
    };
    input.frame()?;
    Ok(input)
}
#[derive(Component)]
struct PreviewSkyCamera;
fn feed(
    mut commands: Commands,
    state: Res<State<GameState>>,
    mut inputs: ResMut<StudioInputs>,
    suns: Query<&Transform, With<DirectionalLight>>,
    cameras: Query<
        (
            Entity,
            Option<&RenderLayers>,
            Has<Skybox>,
            Has<PreviewSkyCamera>,
        ),
        With<MainCamera>,
    >,
) {
    if *state.get() != GameState::Playing {
        inputs.sky = None;
        return;
    }
    let Some(c) = inputs.camera.filter(|c| c.valid()) else {
        inputs.sky = None;
        return;
    };
    let Ok((entity, layers, cubemap, owned)) = cameras.get(c.entity) else {
        inputs.sky = None;
        return;
    };
    // A single real directional world light is a prerequisite. Do not
    // silently select between multiple rigs or create a preview sun.
    let Ok(sun) = suns.single() else {
        inputs.sky = None;
        return;
    };
    let Ok(input) = static_sky(
        c.absolute_position.normalize_or_zero().as_vec3(),
        sun.rotation * Vec3::Z,
    ) else {
        inputs.sky = None;
        return;
    };
    if !owned {
        let mask = layers.cloned().unwrap_or_default().with(sky::SKY_LAYER);
        commands.entity(entity).insert((mask, PreviewSkyCamera));
        info!(
            "REVIEW E226 sole existing Studio E169 background: actual sun elevation_deg={:.3} azimuth_deg={:.3} fixed decorative phase; no weather/clock",
            input.sun_elevation_deg, input.sun_azimuth_deg
        );
    }
    if cubemap {
        commands.entity(entity).remove::<Skybox>();
    }
    inputs.sky = Some(SkyPresentation {
        enabled: true,
        input,
        reduced_motion: true,
        layer: sky::SKY_LAYER,
    });
}
pub struct ArtSkyPreviewPlugin;
impl Plugin for ArtSkyPreviewPlugin {
    fn build(&self, app: &mut App) {
        if !e226_preview_enabled() {
            return;
        }
        app.insert_resource(ArtSkyOwner).add_systems(
            Update,
            feed.after(LocalPresentationSet::Feed)
                .before(StudioSet::ApplyInputs),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_sun_reconstructed_at_poles_and_ordinary_radial_directions() {
        for up in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(0.3, 0.8, -0.5).normalize(),
        ] {
            let sun = (up * 0.68 + up.any_orthonormal_vector() * 0.72).normalize();
            let input = static_sky(up, sun).unwrap();
            let recovered = input.sun_direction(input.frame().unwrap());
            assert!(recovered.distance(sun) < 1e-5);
            assert_eq!(input.aurora_intensity, 0.);
            assert_eq!(input.motion_phase, 0.);
        }
        assert!(static_sky(Vec3::ZERO, Vec3::Y).is_err());
    }
}
