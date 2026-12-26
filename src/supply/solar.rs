//! Solarstrom, Speicher und Laden.
//! STUB – Umsetzung in E24, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::placement::Buildings;
use crate::balancing::Balancing;

/// Repliziert als "strom".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct PowerNetwork {
    /// Gespeicherte kWh je Speicher
    pub stored_kwh: BTreeMap<BuildingId, f64>,
}

#[allow(unused_variables)]
impl PowerNetwork {
    /// Entnimmt höchstens `wanted_kwh` aus einem Speicher in Reichweite und
    /// liefert die übertragene Energie. Ladeleistung je Speicher und Tick begrenzt.
    pub fn request(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_kwh: f64,
        dt: f64,
    ) -> f64 {
        0.0
    }
}

pub struct SolarPlugin;

impl Plugin for SolarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PowerNetwork>();
    }
}
