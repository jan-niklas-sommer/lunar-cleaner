//! Restflächensuche und Sieg.
//! STUB – Umsetzung in E18, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Repliziert als "sieg".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Victory {
    pub won: bool,
    /// Kontostand direkt nach der letzten Auszahlung
    pub final_money: f64,
}

pub struct VictoryPlugin;

impl Plugin for VictoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Victory>();
    }
}
