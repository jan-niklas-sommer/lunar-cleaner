//! Anvisiertes Feld. Die Grenzlinien zeichnet der Oberflächen-Shader aus dem
//! Randabstand jedes Punktes, so bleiben sie nah wie fern lesbar.

use super::grid::PlanetGrid;
use crate::{
    input::InputMode,
    player::controller::{ControllerSet, aim_ground},
    session::{GameState, types::HexId},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::prelude::*;

/// Feld in der Bildmitte. `view` hebt es hervor.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimedHex(pub Option<HexId>);

pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AimedHex>().add_systems(
            Update,
            aim.after(ControllerSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

pub(super) fn aim(
    mode: Res<InputMode>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    camera: Single<&Transform, With<MainCamera>>,
    mut aimed: ResMut<AimedHex>,
) {
    let hex = (*mode == InputMode::Play)
        .then(|| {
            aim_ground(
                origin.absolute(camera.translation),
                camera.forward().as_dvec3(),
                grid.radius(),
            )
        })
        .flatten()
        .map(|point| grid.hex_at(point));
    aimed.set_if_neq(AimedHex(hex));
}
