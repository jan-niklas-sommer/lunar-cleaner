//! Alle Spielwerte aus `assets/balancing.toml`. Der Host gibt sie der Runde vor.

pub mod catalog;

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

pub const PATH: &str = "assets/balancing.toml";

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct Balancing {
    pub welt: WorldSettings,
    pub wirtschaft: EconomySettings,
    pub bewegung: MovementSettings,
    pub werkzeuge: BTreeMap<String, ToolSettings>,
    pub projektile: BTreeMap<String, ProjectileSettings>,
    pub upgrades: UpgradeSettings,
    pub fahrzeuge: BTreeMap<String, VehicleSettings>,
    pub versorgung: SupplySettings,
    pub automatisierung: AutomationSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldSettings {
    pub radius_m: f32,
    pub hex_ziel_m2: f64,
    pub abschluss_prozent: f64,
    pub gasfeld_chance_pro_hex: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EconomySettings {
    pub startgeld: f64,
    pub geld_pro_m2: f64,
    pub restflaeche_bezahlen: bool,
    pub bonus_grundwert: f64,
    pub bonus_anstieg: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementSettings {
    pub gehtempo_m_pro_s: f64,
    pub sprinttempo_m_pro_s: f64,
    pub augenhoehe_m: f64,
    /// Höchster Abstand zum Einsteigen, Tanken und Laden
    pub interaktion_m: f64,
}

/// Dauerwerkzeug (`m2_pro_s`) oder Projektilwerfer (`projektil`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolSettings {
    pub preis: f64,
    pub reichweite_m: f64,
    #[serde(default)]
    pub m2_pro_s: Option<f64>,
    #[serde(default)]
    pub breite_m: Option<f64>,
    #[serde(default)]
    pub intervall_s: Option<f64>,
    #[serde(default)]
    pub projektil: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectileSettings {
    pub flaeche_m2: f64,
    pub tempo_m_pro_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradeSettings {
    pub breite_preisanteil: [f64; 3],
    pub tempo_preisanteil: [f64; 3],
}

/// Listen: Basis, Upgrade 1, 2, 3.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleSettings {
    pub preis: f64,
    pub tempo_m_pro_s: [f64; 4],
    pub breite_m: [f64; 4],
    #[serde(default)]
    pub tank_l: Option<f64>,
    #[serde(default)]
    pub gas_l_pro_s: Option<f64>,
    #[serde(default)]
    pub flugtempo_m_pro_s: Option<f64>,
    #[serde(default)]
    pub flughoehe_m: Option<f64>,
    #[serde(default)]
    pub akku_kwh: Option<f64>,
    #[serde(default)]
    pub verbrauch_kw: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupplySettings {
    pub gasanschluss_preis: f64,
    pub pipeline_preis_pro_m: f64,
    pub gas_l_pro_s: f64,
    pub solarzelle_preis: f64,
    pub solarzelle_kw: f64,
    pub speicher_preis: f64,
    pub speicher_kwh: f64,
    pub ladeleistung_kw: f64,
    /// Abstand vom Spieler zum Bauort
    pub baureichweite_m: f64,
    /// Fahrzeuge tanken und laden innerhalb dieses Abstands
    pub versorgungsradius_m: f64,
    /// Freier Platz um jeden Bau
    pub bauabstand_m: f64,
    /// Höchste Kabellänge zwischen Solarzelle und Speicher
    pub kabel_max_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationSettings {
    pub kleiner_roboter: RobotSettings,
    pub grosser_roboter: RobotSettings,
    pub fahrzeughelfer: HelperSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotSettings {
    pub preis: f64,
    pub breite_m: f64,
    pub tempo_m_pro_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelperSettings {
    pub preis: f64,
}

impl Balancing {
    pub fn load() -> Self {
        let text = fs::read_to_string(Path::new(PATH))
            .unwrap_or_else(|e| panic!("{PATH} konnte nicht gelesen werden: {e}"));
        Self::parse(&text).unwrap_or_else(|e| panic!("Fehler in {PATH}: {e}"))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let values: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        values.validate()?;
        Ok(values)
    }

    /// E03 ergänzt die vollständige Prüfung. Fehler nennen den Schlüssel.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.welt.radius_m.is_finite() && self.welt.radius_m > 0.0) {
            return Err("welt.radius_m muss positiv und endlich sein".into());
        }
        Ok(())
    }
}
