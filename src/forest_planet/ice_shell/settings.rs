//! Presentation only. The native renderer requires this section of the shared
//! balance file. No fields are added to the host's positional gameplay profile.
use serde::Deserialize;
use std::{fs, path::Path};

// Keep the blend inside the E244 village LOD0 band (DecorSettings::globe_preview).
const MAX_TRANSPARENT_M: f32 = 45.;
const MAX_MODEL_COAT_M: f32 = 0.1;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IceSettings {
    // Maximum thickness in the unscaled original's metres. The instance
    // transform scales the ice together with its underlying surface.
    pub baum_m: f32,
    pub fels_m: f32,
    pub haus_m: f32,
    pub schmelze_s: f32,
    pub deckkraft: f32,
    pub rauheit: f32,
    pub kristalle: f32,
    // Low, Medium, High. Only dithered coverage remains beyond their sum.
    #[serde(deserialize_with = "quality_values")]
    pub nah_m: [f32; 3],
    #[serde(deserialize_with = "quality_values")]
    pub blende_m: [f32; 3],
}

// A fixed-size tuple visitor can leave a fourth TOML item unread. Consume
// the whole sequence before accepting exactly Low / Balanced / High.
fn quality_values<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[f32; 3], D::Error> {
    Vec::<f32>::deserialize(d)?
        .try_into()
        .map_err(|_: Vec<f32>| {
            serde::de::Error::custom("genau drei Werte für Niedrig, Mittel und Hoch erwartet")
        })
}

impl IceSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value) in [
            ("baum_m", self.baum_m),
            ("fels_m", self.fels_m),
            ("haus_m", self.haus_m),
        ] {
            if !(value > 0. && value <= MAX_MODEL_COAT_M) {
                return Err(format!(
                    "eishaut.{key} muss über 0 und höchstens {MAX_MODEL_COAT_M} m sein"
                ));
            }
        }
        if !self.schmelze_s.is_finite() || self.schmelze_s <= 0. {
            return Err("eishaut.schmelze_s muss endlich und positiv sein".into());
        }
        if !(self.deckkraft > 0. && self.deckkraft < 1.) {
            return Err("eishaut.deckkraft muss über 0 und unter 1 liegen".into());
        }
        for (key, value) in [("rauheit", self.rauheit), ("kristalle", self.kristalle)] {
            if !(0. ..=1.).contains(&value) {
                return Err(format!("eishaut.{key} muss zwischen 0 und 1 liegen"));
            }
        }
        for (i, near) in self.nah_m.into_iter().enumerate() {
            if !(near > 0. && near < MAX_TRANSPARENT_M) {
                return Err(format!(
                    "eishaut.nah_m[{i}] muss über 0 und unter {MAX_TRANSPARENT_M} m liegen"
                ));
            }
            // Even a positive width can round back to the start in a GPU float.
            let end = near + self.blende_m[i];
            if !(end > near && end <= MAX_TRANSPARENT_M) {
                return Err(format!(
                    "eishaut.blende_m[{i}] muss eishaut.nah_m[{i}] auf höchstens {MAX_TRANSPARENT_M} m verlängern"
                ));
            }
        }
        Ok(())
    }

    fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config {
            eishaut: IceSettings,
        }
        let config: Config = toml::from_str(source).map_err(|e| format!("eishaut: {e}"))?;
        config.eishaut.validate()?;
        Ok(config.eishaut)
    }

    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let path = asset_root.join("balancing.toml");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_toml(&source).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = include_str!("../../../assets/balancing.toml");

    #[test]
    fn shipped_profile_has_no_implicit_section_fields_or_lod_defaults() {
        IceSettings::from_toml(FILE).unwrap();
        let file: toml::Table = toml::from_str(FILE).unwrap();
        let table = file["eishaut"].as_table().unwrap();
        assert!(IceSettings::from_toml("").unwrap_err().contains("eishaut"));
        let reject = |key: &str, replacement: &str| {
            let mut bad = table.clone();
            bad.remove(key);
            let source = format!(
                "[eishaut]\n{}\n{replacement}",
                toml::to_string(&bad).unwrap()
            );
            let err = IceSettings::from_toml(&source).unwrap_err();
            assert!(err.contains(key), "{key} missing in {err}");
        };
        for key in table.keys() {
            reject(key, "");
        }
        for (key, value) in [
            ("baum_m", "nan"),
            ("fels_m", "0.0"),
            ("haus_m", "0.2"),
            ("schmelze_s", "inf"),
            ("deckkraft", "1.0"),
            ("deckkraft", "false"),
            ("rauheit", "-0.1"),
            ("kristalle", "1.1"),
            ("nah_m", "[1, 2]"),
            ("blende_m", "[1, 2, 3, 4]"),
            ("unbekannt", "0"),
        ] {
            reject(key, &format!("{key} = {value}"));
        }
    }

    #[test]
    fn blend_intervals_must_be_nonempty_and_stay_inside_the_near_budget() {
        let mut settings = IceSettings::from_toml(FILE).unwrap();
        settings.nah_m[1] = MAX_TRANSPARENT_M - 1.;
        settings.blende_m[1] = 1.;
        settings.validate().unwrap();
        for bad in [0., f32::EPSILON, 2., f32::NAN] {
            settings.blende_m[1] = bad;
            assert!(
                settings
                    .validate()
                    .unwrap_err()
                    .contains("eishaut.blende_m[1]")
            );
        }
        settings.nah_m[1] = f32::INFINITY;
        assert!(
            settings
                .validate()
                .unwrap_err()
                .contains("eishaut.nah_m[1]")
        );
    }
}
