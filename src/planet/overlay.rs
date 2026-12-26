//! Anvisiertes Feld. Die Grenzlinien zeichnet der Oberflächen-Shader aus dem
//! Randabstand jedes Punktes, so bleiben sie nah wie fern lesbar.

use super::grid::PlanetGrid;
use crate::{
    input::InputMode,
    session::{GameState, types::HexId},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*};

/// Feld in der Bildmitte. `view` hebt es hervor.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimedHex(pub Option<HexId>);

pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AimedHex>()
            .add_systems(Update, aim.run_if(in_state(GameState::Playing)));
    }
}

fn aim(
    mode: Res<InputMode>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    camera: Single<&Transform, With<MainCamera>>,
    mut aimed: ResMut<AimedHex>,
) {
    let hex = (*mode == InputMode::Play)
        .then(|| {
            ground_hit(
                origin.absolute(camera.translation),
                camera.forward().as_dvec3(),
                grid.radius(),
            )
        })
        .flatten()
        .map(|point| grid.hex_at(point));
    aimed.set_if_neq(AimedHex(hex));
}

/// Erster Schnittpunkt des Blicks mit der Planetenkugel.
fn ground_hit(eye: DVec3, look: DVec3, radius: f64) -> Option<DVec3> {
    let along = eye.dot(look);
    let height = eye.length_squared() - radius * radius;
    let root = along * along - height;
    if height <= 0.0 || along >= 0.0 || root < 0.0 {
        return None;
    }
    Some(eye + look * (-along - root.sqrt()))
}
