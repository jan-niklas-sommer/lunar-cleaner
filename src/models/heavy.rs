//! Rein fiktionale Spielrequisiten der späteren Handwerkzeuge.
//! Keine funktionalen Bauteile: die Formen und Farben sind reine Darstellung.

use super::early::ToolModelSpec;
use bevy::prelude::*;

pub fn heavy_spec(key: &str) -> Option<ToolModelSpec> {
    let (asset, partner_lods, left, z) = match key {
        "flammenwerfer" => (
            "models/e226/flammenwerfer_lod0.glb",
            [
                ("models/e226/flammenwerfer_lod1.glb", 8.0),
                ("models/e226/flammenwerfer_lod2.glb", 24.0),
            ],
            Some(Vec3::new(-0.11, 0.02, -0.18)),
            -0.42,
        ),
        "grosser_flammenwerfer" => (
            "models/e226/grosser_flammenwerfer_lod0.glb",
            [
                ("models/e226/grosser_flammenwerfer_lod1.glb", 12.0),
                ("models/e226/grosser_flammenwerfer_lod2.glb", 36.0),
            ],
            Some(Vec3::new(-0.17, 0.04, -0.31)),
            -0.60,
        ),
        "lava_gun" => (
            "models/e226/lava_gun_lod0.glb",
            [
                ("models/e226/lava_gun_lod1.glb", 10.0),
                ("models/e226/lava_gun_lod2.glb", 30.0),
            ],
            Some(Vec3::new(-0.14, 0.03, -0.23)),
            -0.53,
        ),
        "lavawerfer" => (
            "models/e226/lavawerfer_lod0.glb",
            [
                ("models/e226/lavawerfer_lod1.glb", 10.0),
                ("models/e226/lavawerfer_lod2.glb", 30.0),
            ],
            Some(Vec3::new(-0.14, 0.03, -0.23)),
            -0.46,
        ),
        "plasmapistole" => (
            "models/e226/plasmapistole_lod0.glb",
            [
                ("models/e226/plasmapistole_lod1.glb", 6.0),
                ("models/e226/plasmapistole_lod2.glb", 18.0),
            ],
            None,
            -0.26,
        ),
        "plasmagewehr" => (
            "models/e226/plasmagewehr_lod0.glb",
            [
                ("models/e226/plasmagewehr_lod1.glb", 11.0),
                ("models/e226/plasmagewehr_lod2.glb", 33.0),
            ],
            Some(Vec3::new(-0.13, 0.03, -0.24)),
            -0.56,
        ),
        "plasmawerfer" => (
            "models/e226/plasmawerfer_lod0.glb",
            [
                ("models/e226/plasmawerfer_lod1.glb", 12.0),
                ("models/e226/plasmawerfer_lod2.glb", 36.0),
            ],
            Some(Vec3::new(-0.13, 0.03, -0.24)),
            -0.57,
        ),
        _ => return None,
    };
    Some(ToolModelSpec {
        asset,
        partner_lods: Some(partner_lods),
        left_grip: left,
        outlets: [Some(Vec3::new(0.0, 0.06, z)), None],
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn schwere_modelle_nutzen_drei_gelieferte_grafikstufen() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for key in [
            "flammenwerfer",
            "grosser_flammenwerfer",
            "lava_gun",
            "lavawerfer",
            "plasmapistole",
            "plasmagewehr",
            "plasmawerfer",
        ] {
            let spec = crate::models::early::model_spec(key).expect(key);
            let [(middle, d1), (far, d2)] = spec.partner_lods.expect(key);
            assert!(d1 > 0.0 && d2 > d1, "{key}");
            for (level, path) in [spec.asset, middle, far].into_iter().enumerate() {
                assert_eq!(path, format!("models/e226/{key}_lod{level}.glb"));
                let bytes = std::fs::read(root.join(path)).expect(path);
                assert_eq!(bytes.get(..4), Some(b"glTF".as_slice()), "{path}");
            }
        }
        assert!(super::heavy_spec("atem").is_none());
    }
}
