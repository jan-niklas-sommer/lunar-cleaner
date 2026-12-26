//! Gasfelder, Leitungen und Tanken.
//! STUB – Umsetzung in E22, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};

use super::placement::Buildings;
use crate::balancing::Balancing;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GasField {
    pub id: GasFieldId,
    pub hex: HexId,
    pub pos: DVec3,
    /// Startquelle oder freigeschmolzen
    pub revealed: bool,
}

/// Repliziert als "gas".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct GasNetwork {
    pub fields: Vec<GasField>,
}

#[allow(unused_variables)]
impl GasNetwork {
    /// Liefert tatsächlich getankte Liter für ein Fahrzeug bei `pos` in diesem
    /// Tick. 0 ohne Anschluss in Reichweite. Durchfluss je Netz und Tick begrenzt.
    pub fn request(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_l: f64,
        dt: f64,
    ) -> f64 {
        0.0
    }
}

pub struct GasPlugin;

impl Plugin for GasPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GasNetwork>();
    }
}
