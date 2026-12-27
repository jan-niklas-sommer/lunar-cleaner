//! Rein fiktionale Blockout-Requisiten der späteren Handwerkzeuge.
//! Keine funktionalen Bauteile: die Formen und Farben sind reine Darstellung.

use super::early::ToolModelSpec;
use bevy::prelude::*;

pub fn heavy_spec(key: &str) -> Option<ToolModelSpec> {
    let (asset, left, z) = match key {
        "flammenwerfer" => (
            "models/heavy/flammenwerfer.glb",
            Some(Vec3::new(-0.11, 0.02, -0.18)),
            -0.42,
        ),
        "grosser_flammenwerfer" => (
            "models/heavy/grosser_flammenwerfer.glb",
            Some(Vec3::new(-0.17, 0.04, -0.31)),
            -0.60,
        ),
        "lava_gun" => (
            "models/heavy/lava_gun.glb",
            Some(Vec3::new(-0.14, 0.03, -0.23)),
            -0.53,
        ),
        "lavawerfer" => (
            "models/heavy/lavawerfer.glb",
            Some(Vec3::new(-0.14, 0.03, -0.23)),
            -0.46,
        ),
        "plasmapistole" => ("models/heavy/plasmapistole.glb", None, -0.26),
        "plasmagewehr" => (
            "models/heavy/plasmagewehr.glb",
            Some(Vec3::new(-0.13, 0.03, -0.24)),
            -0.56,
        ),
        "plasmawerfer" => (
            "models/heavy/plasmawerfer.glb",
            Some(Vec3::new(-0.13, 0.03, -0.24)),
            -0.57,
        ),
        _ => return None,
    };
    Some(ToolModelSpec {
        asset,
        partner_lods: None,
        left_grip: left,
        outlets: [Some(Vec3::new(0.0, 0.06, z)), None],
    })
}
