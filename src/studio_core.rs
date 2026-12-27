//! E191: single local bridge to the delivered presentation package.
//! No new world clock, weather simulation, network state, camera or economy.
use bevy::prelude::*;

use crate::{
    input::InputMode,
    local_presentation::LocalPresentationSet,
    preferences::Preferences,
    session::{GameState, SnapshotEpoch},
    studio::{DiagnosticsRequest, StudioInputs, StudioSet, metrics::MetricsNetwork},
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
                .after(LocalPresentationSet::Feed)
                .before(StudioSet::ApplyInputs),
        );
    }
}

fn publish_core(
    state: Res<State<GameState>>,
    mode: Res<InputMode>,
    epoch: Res<SnapshotEpoch>,
    prefs: Res<Preferences>,
    keys: Res<ButtonInput<KeyCode>>,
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
    inputs.diagnostics = Some(DiagnosticsRequest {
        visible: active && diagnostics.visible && inputs.camera.is_some(),
        scale: prefs.ui_scale,
    });
    // E126/E127 will publish real time/weather state. The delivered effects
    // must not synthesize world state or replace the current sky yet.
}
