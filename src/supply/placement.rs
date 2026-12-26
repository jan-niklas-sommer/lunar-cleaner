//! Versorgungsbauten kaufen und platzieren.
//! STUB – Umsetzung in E19, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub kind: BuildKind,
    /// Punkt auf der Oberfläche
    pub pos: DVec3,
    /// Tangentiale Ausrichtung, Einheitsvektor
    pub heading: DVec3,
}

/// Repliziert als "bauten".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Buildings {
    pub all: BTreeMap<BuildingId, Building>,
    pub next: u32,
}

/// Was der lokale Spieler gerade platziert. Shop setzt es, E19 zeigt die
/// Vorschau, wählt das passende Ziel (Gasfeld, Leitungsende, Speicher) und baut.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildMode {
    #[default]
    Off,
    Gasanschluss,
    Pipeline,
    Speicher,
    Solarzelle,
}

pub struct PlacementPlugin;

impl Plugin for PlacementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Buildings>()
            .init_resource::<BuildMode>();
    }
}
