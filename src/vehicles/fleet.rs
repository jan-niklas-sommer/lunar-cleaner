//! Besitz, Fahrersitz und Ausbau aller Fahrzeuge.
//! STUB – Umsetzung in E20, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use crate::session::types::*;
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::balancing::{Balancing, VehicleSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Driver {
    Player(PlayerId),
    Helper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleKind {
    GKlasse,
    Cessna,
    Unimog,
    Hovercraft,
    Raumschiff,
}

impl VehicleKind {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "g_klasse" => Self::GKlasse,
            "cessna" => Self::Cessna,
            "unimog" => Self::Unimog,
            "hovercraft" => Self::Hovercraft,
            "raumschiff" => Self::Raumschiff,
            _ => return None,
        })
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::GKlasse => "g_klasse",
            Self::Cessna => "cessna",
            Self::Unimog => "unimog",
            Self::Hovercraft => "hovercraft",
            Self::Raumschiff => "raumschiff",
        }
    }
    /// Darf ein Helfer damit auftauen?
    pub fn is_worker(self) -> bool {
        matches!(self, Self::Unimog | Self::Hovercraft | Self::Raumschiff)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vehicle {
    pub id: VehicleId,
    pub kind: VehicleKind,
    /// Referenzpunkt unten am Fahrzeug, absolut
    pub pos: DVec3,
    /// Position vor diesem Tick, für lückenlose Spuren
    pub last_pos: DVec3,
    /// Tangentiale Fahrtrichtung, Einheitsvektor
    pub forward: DVec3,
    pub speed: f64,
    pub breite_stufe: u8,
    pub tempo_stufe: u8,
    pub driver: Option<Driver>,
    pub intent: DriveIntent,
    /// Liter Gas oder kWh
    pub energy: f64,
    /// Auftaugerät tatsächlich aktiv (Energie vorhanden, richtiger Modus)
    pub working: bool,
    /// In der Luft: Cessna fliegt, Raumschiff im Flugmodus
    pub flying: bool,
}

impl Vehicle {
    pub fn settings<'a>(&self, values: &'a Balancing) -> &'a VehicleSettings {
        &values.fahrzeuge[self.kind.key()]
    }
    pub fn width_m(&self, values: &Balancing) -> f64 {
        self.settings(values).breite_m[self.breite_stufe.min(3) as usize]
    }
    pub fn max_speed(&self, values: &Balancing) -> f64 {
        self.settings(values).tempo_m_pro_s[self.tempo_stufe.min(3) as usize]
    }
    /// Tank oder Akku voll: Liter oder kWh, 0 ohne Energiebedarf
    pub fn capacity(&self, values: &Balancing) -> f64 {
        let s = self.settings(values);
        s.tank_l.or(s.akku_kwh).unwrap_or(0.0)
    }
}

/// Repliziert als "flotte".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fleet {
    pub all: BTreeMap<VehicleId, Vehicle>,
    pub next: u32,
}

pub struct FleetPlugin;

impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fleet>();
    }
}
