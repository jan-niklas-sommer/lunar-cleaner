//! STUB – Umsetzung in E13.

use crate::{planet::grid::PlanetGrid, session::types::*};
use bevy::{math::DVec3, prelude::*};

/// Startplatz auf der Oberfläche nahe einer Feldgrenze, Gast ein paar Meter daneben.
pub fn spawn_pose(grid: &PlanetGrid, _player: PlayerId) -> PlayerPose {
    PlayerPose {
        pos: DVec3::Z * grid.radius(),
        look: DVec3::X,
    }
}

pub struct RoundPlugin;

impl Plugin for RoundPlugin {
    fn build(&self, _app: &mut App) {}
}
