//! Bahnplanung durch verbliebenes Eis eines Feldes.
//! STUB – Umsetzung in E26, Signaturen stehen fest.

use crate::{
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::types::HexId,
};
use bevy::math::DVec3;

/// Nächste Wegpunkte (Einheitsvektoren). Host-intern, nicht repliziert.
#[derive(Clone, Debug)]
pub struct SweepRoute {
    pub hex: HexId,
    pub width_m: f64,
}

#[allow(unused_variables)]
impl SweepRoute {
    pub fn new(hex: HexId, width_m: f64) -> Self {
        Self { hex, width_m }
    }
    /// Nächstes Ziel ab `pos`; überspringt freie Bahnen und plant bei Bedarf neu.
    /// `true`, wenn auf dem Weg dorthin aufgetaut werden soll. `None` = Feld fertig.
    pub fn target(
        &mut self,
        grid: &PlanetGrid,
        ice: &IceWorld,
        pos: DVec3,
    ) -> Option<(DVec3, bool)> {
        None
    }
}
