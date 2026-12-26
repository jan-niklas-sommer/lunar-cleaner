//! Gemeinsamer Ausbaupfad (E29): Preise und Kaufaktionen bleiben bei den
//! Fachsystemen. Hier wird beim Programmstart die vollständige Replikation
//! abgesichert, damit beim Koop kein Ausbauzustand stillschweigend fehlt.

use crate::session::Replication;
use bevy::prelude::*;

const REQUIRED_STATES: [&str; 12] = [
    "runde",
    "spieler",
    "konto",
    "bestand",
    "projektile",
    "bauten",
    "gas",
    "strom",
    "flotte",
    "roboter",
    "helfer",
    "sieg",
];

fn verify_progression(replication: Res<Replication>) {
    for key in REQUIRED_STATES {
        assert!(
            replication.0.iter().any(|state| state.key == key),
            "Ausbauzustand {key} wurde nicht für den Koop registriert"
        );
    }
}

pub struct ProgressionPlugin;

impl Plugin for ProgressionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, verify_progression);
    }
}

#[cfg(test)]
#[path = "progression_tests.rs"]
mod tests;
