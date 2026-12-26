//! Gemeinsame Werte für Blockout und spätere Spielsysteme.
//! Die Vorschau liest bisher nur den Weltradius aus der Designdatei.

use bevy::prelude::Resource;
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Resource, Deserialize)]
pub struct Balancing {
    pub welt: WorldSettings,
}

#[derive(Deserialize)]
pub struct WorldSettings {
    pub radius_m: f32,
}

impl Balancing {
    pub fn load() -> Self {
        let path = Path::new("assets/balancing.toml");
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("{} konnte nicht gelesen werden: {e}", path.display()));
        let values: Self =
            toml::from_str(&text).unwrap_or_else(|e| panic!("Fehler in {}: {e}", path.display()));
        let radius = values.welt.radius_m;
        assert!(
            radius.is_finite() && radius > 0.0,
            "assets/balancing.toml: welt.radius_m muss positiv und endlich sein"
        );
        values
    }
}
