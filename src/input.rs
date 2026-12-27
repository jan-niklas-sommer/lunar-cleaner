//! Lokale Bedienung: wer bekommt gerade Maus und Tastatur, welche Kamera gilt.

use crate::session::types::VehicleId;
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Vergibt Maus und Tastatur. Spielsteuerung nur bei `Play`.
/// Umschalten nur per Taste des jeweiligen Fensters; Escape führt zu `Play`,
/// von dort ins Pausenmenü. Der Controller (E05) fängt die Maus bei `Play` ein.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Play,
    /// Pausen- und Verbindungsmenü (Escape), E12
    Menu,
    /// Shop (B), E14
    Shop,
    /// Planetenkarte (M), E17
    Map,
    /// Kurze lokale Gast-Darstellung nach einem geprüften Snapshot. Kein
    /// neuer Netzwerkzustand; normale lokale Eingaben bleiben bis Play aus.
    Loading,
}

/// Welche Steuerung die `MainCamera` führt.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMode {
    /// Bodenkamera, E05
    #[default]
    Walk,
    /// Verfolger-Kamera im eigenen Fahrzeug, E20
    Vehicle(VehicleId),
    /// Freiflug für die Entwicklung (F9)
    Fly,
}

/// Kurze lokale Meldungen. Jeder darf anhängen, das HUD (E10) zeigt und leert sie.
#[derive(Resource, Default)]
pub struct Toasts(pub Vec<String>);

/// Dauerhafte Hinweiszeilen, etwa "E · Einsteigen". Jedes Modul pflegt seinen
/// eigenen Schlüssel, das HUD zeigt alle nichtleeren Zeilen nach Schlüssel sortiert.
#[derive(Resource, Default)]
pub struct HudLines(pub BTreeMap<&'static str, String>);

impl HudLines {
    pub fn set(&mut self, key: &'static str, text: impl Into<String>) {
        self.0.insert(key, text.into());
    }
    pub fn clear(&mut self, key: &'static str) {
        self.0.remove(key);
    }
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputMode>()
            .init_resource::<CameraMode>()
            .init_resource::<Toasts>()
            .init_resource::<HudLines>();
    }
}
