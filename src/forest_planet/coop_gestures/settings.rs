//! Forest-only TOML boundary. Nothing here enters a positional save or a wallet.
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub einladung_s: f64,
    pub winken_s: f64,
    pub abklatschen_s: f64,
    pub jubel_s: f64,
    pub zeigen_s: f64,
    pub markierung_s: f64,
    pub hinweis_s: f64,
    pub anlass_s: f64,
    pub pause_s: f64,
    pub zielweite_m: f64,
    pub bewegung_m: f64,
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        const MIN_WINDOW_S: f64 = 1. / 30.;
        for (key, value) in [
            ("einladung_s", self.einladung_s),
            ("winken_s", self.winken_s),
            ("abklatschen_s", self.abklatschen_s),
            ("jubel_s", self.jubel_s),
            ("zeigen_s", self.zeigen_s),
            ("markierung_s", self.markierung_s),
            ("hinweis_s", self.hinweis_s),
            ("anlass_s", self.anlass_s),
            ("pause_s", self.pause_s),
        ] {
            // Fixed wire windows use whole ticks. A fraction of a tick must
            // never turn a timeout into an empty or unbounded interval.
            if !value.is_finite() || !(MIN_WINDOW_S..=600.).contains(&value) {
                return Err(format!(
                    "waldgesten.{key} muss zwischen 1/30 und 600 s liegen"
                ));
            }
        }
        // first_ground_contact supports at most 5,000 samples at 12 mm.
        if !(self.zielweite_m > 0. && self.zielweite_m <= 60.) {
            return Err("waldgesten.zielweite_m muss über 0 und höchstens 60 m betragen".into());
        }
        if !(self.bewegung_m > 0. && self.bewegung_m <= 0.05) {
            return Err("waldgesten.bewegung_m muss über 0 und höchstens 0,05 m betragen".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Rules {
    pub waldgesten: Settings,
    pub bewegung: Movement,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Movement {
    pub interaktion_m: f64,
}
impl Rules {
    pub(crate) fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("balancing.toml");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rules: Self =
            toml::from_str(&text).map_err(|e| format!("{} [waldgesten]: {e}", path.display()))?;
        rules.waldgesten.validate()?;
        if !rules.bewegung.interaktion_m.is_finite() || rules.bewegung.interaktion_m <= 0. {
            return Err("bewegung.interaktion_m muss endlich und positiv sein".into());
        }
        Ok(rules)
    }
}
