//! The one typed `[waldleben]` profile of the shared balance file. Atmosphere
//! only: nothing in here pays, heats, thaws or is written to a save.
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shyness {
    pub aufmerken_m: f64,
    pub flucht_m: f64,
    pub schreck_s: f64,
    pub tempo_m_pro_s: f64,
    pub wendung_grad_pro_s: f64,
    /// After this distance without cover it calms down where it is.
    pub ausdauer_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifeSettings {
    pub rueckkehr_unbeobachtet_s: f64,
    pub flucht_verdeckt_s: f64,
    pub flucht_pause_s: f64,
    pub laengstes_bild_s: f64,
    pub sichtrand_grad: f64,
    pub fremde_sicht_halbwinkel_grad: f64,
    pub sichtraster: usize,
    pub pruefungen_pro_bild: usize,
    pub schatten_max_m: f64,
    pub vorladen_m: f64,
    pub entladen_m: f64,
    pub hoechstens_bewohner: usize,
    pub hoechstens_wildtiere: usize,
    pub taubreite_m: f64,
    pub feuer_lumen: f64,
    pub feuer_reichweite_m: f64,
    pub fuchs: Shyness,
    pub hase: Shyness,
    pub reh: Shyness,
}

impl LifeSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value, lo, hi) in [
            ("rueckkehr_unbeobachtet_s", self.rueckkehr_unbeobachtet_s, 0.25, 30.),
            ("flucht_verdeckt_s", self.flucht_verdeckt_s, 0.1, 5.),
            ("flucht_pause_s", self.flucht_pause_s, 10., 7200.),
            ("laengstes_bild_s", self.laengstes_bild_s, 0.034, 0.2),
            ("sichtrand_grad", self.sichtrand_grad, 2., 60.),
            ("fremde_sicht_halbwinkel_grad", self.fremde_sicht_halbwinkel_grad, 60., 180.),
            ("schatten_max_m", self.schatten_max_m, 0., 60.),
            ("vorladen_m", self.vorladen_m, 20., 400.),
            ("entladen_m", self.entladen_m, 30., 600.),
            ("taubreite_m", self.taubreite_m, 0.2, 10.),
            ("feuer_lumen", self.feuer_lumen, 0., 500_000.),
            ("feuer_reichweite_m", self.feuer_reichweite_m, 1., 40.),
        ] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                return Err(format!("waldleben.{key}: {lo} bis {hi} nötig"));
            }
        }
        for (key, value, lo, hi) in [
            ("sichtraster", self.sichtraster, 3, 8),
            ("pruefungen_pro_bild", self.pruefungen_pro_bild, 1, 8),
            ("hoechstens_bewohner", self.hoechstens_bewohner, 0, 64),
            ("hoechstens_wildtiere", self.hoechstens_wildtiere, 0, 24),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("waldleben.{key}: {lo} bis {hi} nötig"));
            }
        }
        if self.entladen_m < self.vorladen_m + 10. {
            return Err("waldleben.entladen_m: mindestens 10 m über vorladen_m, sonst flackert der Rand".into());
        }
        for (name, s) in [("fuchs", self.fuchs), ("hase", self.hase), ("reh", self.reh)] {
            for (key, value, lo, hi) in [
                ("aufmerken_m", s.aufmerken_m, 2., 80.),
                ("flucht_m", s.flucht_m, 1., 60.),
                ("schreck_s", s.schreck_s, 0.1, 5.),
                ("tempo_m_pro_s", s.tempo_m_pro_s, 0.5, 16.),
                ("wendung_grad_pro_s", s.wendung_grad_pro_s, 30., 720.),
                ("ausdauer_m", s.ausdauer_m, 5., 300.),
            ] {
                if !value.is_finite() || !(lo..=hi).contains(&value) {
                    return Err(format!("waldleben.{name}.{key}: {lo} bis {hi} nötig"));
                }
            }
            if s.flucht_m >= s.aufmerken_m {
                return Err(format!("waldleben.{name}.flucht_m: kleiner als aufmerken_m nötig"));
            }
        }
        Ok(())
    }
    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct File {
            waldleben: LifeSettings,
        }
        let file: File = toml::from_str(source).map_err(|e| e.to_string())?;
        file.waldleben.validate()?;
        Ok(file.waldleben)
    }
    /// Missing file, section or key is an error, never a silent default.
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
    fn the_shipped_file_is_valid() {
        LifeSettings::from_toml(FILE).unwrap();
    }
    #[test]
    fn errors_name_the_key() {
        let broken = FILE.replace("flucht_verdeckt_s = ", "flucht_verdeckt_s = 90");
        assert!(LifeSettings::from_toml(&broken).unwrap_err().contains("waldleben.flucht_verdeckt_s"));
        assert!(LifeSettings::from_toml("[welt]\nradius_m = 1.0").unwrap_err().contains("waldleben"));
    }
}
