//! E191: single local bridge to the delivered presentation package.
//! No new world clock, weather simulation, network state, camera or economy.
use bevy::prelude::*;

use crate::{
    input::InputMode,
    player::controller::ControllerSet,
    preferences::Preferences,
    session::{GameState, SnapshotEpoch},
    studio::{CameraFeed, DiagnosticsRequest, StudioInputs, StudioSet, metrics::MetricsNetwork},
    world_origin::{MainCamera, WorldOrigin},
};

#[derive(SystemSet, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct CorePresentationSet;

#[derive(Resource, Default)]
struct LocalDiagnostics {
    visible: bool,
    epoch: Option<u64>,
}

pub struct StudioCorePlugin;
impl Plugin for StudioCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalDiagnostics>().add_systems(
            Update,
            publish_core
                .in_set(CorePresentationSet)
                .after(ControllerSet)
                .before(StudioSet::ApplyInputs),
        );
    }
}

fn publish_core(
    state: Res<State<GameState>>,
    mode: Res<InputMode>,
    epoch: Res<SnapshotEpoch>,
    origin: Res<WorldOrigin>,
    prefs: Res<Preferences>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Query<(Entity, &Transform, &Camera), With<MainCamera>>,
    mut inputs: ResMut<StudioInputs>,
    mut metrics: ResMut<MetricsNetwork>,
    mut diagnostics: ResMut<LocalDiagnostics>,
) {
    let playing = *state.get() == GameState::Playing;
    if diagnostics.epoch != Some(epoch.0) || !playing {
        diagnostics.epoch = Some(epoch.0);
        diagnostics.visible = false;
        // Clear stale measured network samples on load/disconnect. Until the
        // real transport exports a measurement, network fields remain N/A.
        metrics.clear();
    }
    let active = playing && *mode == InputMode::Play;
    if active && keys.just_pressed(KeyCode::F3) {
        diagnostics.visible = !diagnostics.visible;
    }
    inputs.camera = playing
        .then(|| camera.single().ok())
        .flatten()
        .filter(|(_, _, camera)| camera.is_active)
        .map(|(entity, transform, _)| CameraFeed {
            entity,
            authoritative: *transform,
            absolute_position: origin.absolute(transform.translation),
            render_origin: origin.0,
        })
        .filter(|feed| feed.valid());
    inputs.diagnostics = Some(DiagnosticsRequest {
        visible: active && diagnostics.visible && inputs.camera.is_some(),
        scale: prefs.ui_scale,
    });
    // E126/E127 will publish real time/weather state. The delivered effects
    // must not synthesize world state or replace the current sky yet.
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    #[test]
    fn actual_main_camera_is_only_valid_absolute_feed() {
        let origin = WorldOrigin(DVec3::new(10000., -20000., 30000.));
        let transform = Transform::from_xyz(3., 4., 5.);
        let mut world = World::new();
        let entity = world.spawn((MainCamera, transform)).id();
        let feed = CameraFeed {
            entity,
            authoritative: transform,
            absolute_position: origin.absolute(transform.translation),
            render_origin: origin.0,
        };
        assert!(feed.valid());
        assert_eq!(feed.absolute_position, origin.0 + DVec3::new(3., 4., 5.));
    }
}
