//! Geschosse von Lavawerfer bis Plasmawerfer.
//! STUB – Umsetzung in E16, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u32,
    pub key: String,
    pub owner: PlayerId,
    pub pos: DVec3,
    pub velocity: DVec3,
    pub remaining_m: f64,
}

/// Repliziert als "projektile".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Projectiles {
    pub flying: Vec<Projectile>,
    pub next: u32,
}

pub struct ProjectilesPlugin;

impl Plugin for ProjectilesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Projectiles>();
    }
}
