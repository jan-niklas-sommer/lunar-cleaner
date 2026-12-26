//! Flammenwerfer-Roboter.
//! STUB – Umsetzung in E26, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Robot {
    pub id: RobotId,
    /// "kleiner_roboter" oder "grosser_roboter"
    pub key: String,
    pub pos: DVec3,
    pub forward: DVec3,
    pub hex: Option<HexId>,
    pub working: bool,
}

/// Repliziert als "roboter".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Robots {
    pub all: BTreeMap<RobotId, Robot>,
    pub next: u32,
}

pub struct RobotsPlugin;

impl Plugin for RobotsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Robots>();
    }
}
