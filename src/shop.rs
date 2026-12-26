//! Textshop, Freischaltungen und Werkzeugwahl.
//! STUB – Umsetzung in E14, Typen und Signaturen stehen fest (Felder dürfen dazukommen).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Gemeinsame Freischaltungen. Repliziert als "bestand". Stückzahlen von
/// Fahrzeugen, Robotern und Bauten stehen bei deren Fachbereich.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Inventory {
    pub tools: BTreeSet<String>,
}

pub struct ShopPlugin;

impl Plugin for ShopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Inventory>();
    }
}
