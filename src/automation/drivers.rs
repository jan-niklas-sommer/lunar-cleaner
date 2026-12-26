//! Helfer fahren Arbeitsfahrzeuge.
//! STUB – Umsetzung in E27, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Repliziert als "helfer".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Helpers {
    /// Gekaufte Helfer insgesamt
    pub owned: u32,
    pub assigned: BTreeMap<VehicleId, HexId>,
}

pub struct DriversPlugin;

impl Plugin for DriversPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Helpers>();
    }
}
