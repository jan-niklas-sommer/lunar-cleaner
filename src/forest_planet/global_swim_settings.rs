//! The one typed `[schwimmen]` profile of the shared balance file. Wading and
//! floating (authoritative) and the paddling cadence (presentation) come from
//! here, so a lake never needs a rebuild to feel different.
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Largest lean for which the figure's clearance to its ring is proven
/// (`art/claude-cozy/figur/schwimmposen.py`).
const MAX_LEAN_DEG: f64 = 21.0;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SwimProfile {
    pub schwimmtiefe_m: f64,
    pub schwimmtempo_m_pro_s: f64,
    pub sprint_schwimmtempo_m_pro_s: f64,
    pub auftrieb_pro_s2: f64,
    pub daempfung_pro_s: f64,
    pub zuglaenge_m: f64,
    pub treibzyklus_s: f64,
    pub neigung_treiben_grad: f64,
    pub neigung_schwimmen_grad: f64,
    pub wippen_m: f64,
    pub aufblasen_s: f64,
    pub schrittlaenge_m: f64,
}

impl SwimProfile {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value) in [
            ("schwimmtiefe_m", self.schwimmtiefe_m),
            ("schwimmtempo_m_pro_s", self.schwimmtempo_m_pro_s),
            ("sprint_schwimmtempo_m_pro_s", self.sprint_schwimmtempo_m_pro_s),
            ("auftrieb_pro_s2", self.auftrieb_pro_s2),
            ("daempfung_pro_s", self.daempfung_pro_s),
            ("zuglaenge_m", self.zuglaenge_m),
            ("treibzyklus_s", self.treibzyklus_s),
            ("aufblasen_s", self.aufblasen_s),
            ("schrittlaenge_m", self.schrittlaenge_m),
        ] {
            if !value.is_finite() || value <= 0. {
                return Err(format!("schwimmen.{key}: endlicher Wert über 0 nötig"));
            }
        }
        // The ring is modelled around the hip; the surface has to meet it.
        if !(0.88..=1.10).contains(&self.schwimmtiefe_m) {
            return Err(
                "schwimmen.schwimmtiefe_m: 0,88 bis 1,10 m, sonst liegt der Ring nicht auf dem Wasser"
                    .into(),
            );
        }
        if self.sprint_schwimmtempo_m_pro_s < self.schwimmtempo_m_pro_s {
            return Err(
                "schwimmen.sprint_schwimmtempo_m_pro_s: mindestens schwimmtempo_m_pro_s".into(),
            );
        }
        if !self.wippen_m.is_finite() || !(0. ..=0.06).contains(&self.wippen_m) {
            return Err("schwimmen.wippen_m: 0 bis 0,06 m".into());
        }
        if !self.neigung_treiben_grad.is_finite()
            || !self.neigung_schwimmen_grad.is_finite()
            || self.neigung_treiben_grad < 0.
            || self.neigung_treiben_grad > self.neigung_schwimmen_grad
            || self.neigung_schwimmen_grad > MAX_LEAN_DEG
        {
            return Err(format!(
                "schwimmen.neigung_*_grad: 0 <= treiben <= schwimmen <= {MAX_LEAN_DEG}, sonst drückt der Körper in den Ring"
            ));
        }
        Ok(())
    }

    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config {
            schwimmen: SwimProfile,
        }
        let config: Config = toml::from_str(source).map_err(|e| e.to_string())?;
        config.schwimmen.validate()?;
        Ok(config.schwimmen)
    }

    /// Missing file, section or key is an error; there is no built-in lake.
    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let path = asset_root.join("balancing.toml");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_toml(&source).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shipped_profile_is_valid_and_every_bad_value_names_its_key() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let shipped = SwimProfile::load(&root).unwrap();
        for (bad, key) in [
            (SwimProfile { schwimmtiefe_m: 0.4, ..shipped }, "schwimmtiefe_m"),
            (SwimProfile { schwimmtempo_m_pro_s: f64::NAN, ..shipped }, "schwimmtempo_m_pro_s"),
            (SwimProfile { sprint_schwimmtempo_m_pro_s: 0.1, ..shipped }, "sprint_schwimmtempo"),
            (SwimProfile { neigung_schwimmen_grad: 40., ..shipped }, "neigung"),
            (SwimProfile { wippen_m: -1., ..shipped }, "wippen_m"),
        ] {
            assert!(bad.validate().unwrap_err().contains(key), "{key}");
        }
        assert!(SwimProfile::from_toml("[welt]\nradius_m = 1.0").is_err());
    }
}
