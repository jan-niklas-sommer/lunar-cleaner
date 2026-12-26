//! Drehbare Planetenkarte.
//! STUB – Umsetzung in E17, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::prelude::*;

/// Lokaler Kartenzustand (nicht repliziert).
#[derive(Resource, Clone, Debug, Default)]
pub struct PlanetMap {
    pub selected: Option<HexId>,
    /// Feld, das in die Mitte gedreht werden soll
    pub focus: Option<HexId>,
    /// Zusätzlich hervorgehobene Stellen, etwa Restflächen aus E18
    pub markers: Vec<bevy::math::DVec3>,
}

impl PlanetMap {
    pub fn focus_hex(&mut self, hex: HexId) {
        self.selected = Some(hex);
        self.focus = Some(hex);
    }
}

pub struct PlanetMapPlugin;

impl Plugin for PlanetMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlanetMap>();
    }
}
