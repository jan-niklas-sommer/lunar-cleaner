//! Shop-Vergleich aus denselben Host-Spielwerten wie die Wirtschaft.
pub fn missing_area(price: f64, balance: f64, rate: f64) -> Option<f64> {
    (price.is_finite() && balance.is_finite() && rate.is_finite() && rate > 0.)
        .then(|| ((price - balance).max(0.)) / rate)
}

/// Preis, aktuelle Deckung und fehlende neue Oberfläche stammen nur aus der
/// autoritativen Rundenwirtschaft; keine prognostizierten Feldboni einrechnen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quote {
    pub price: f64,
    pub missing: f64,
    pub area_m2: Option<f64>,
    pub per_meter: bool,
}
impl Quote {
    pub fn new(price: f64, balance: f64, rate: f64, per_meter: bool) -> Self {
        Self {
            price,
            missing: (price - balance).max(0.),
            area_m2: missing_area(price, balance, rate),
            per_meter,
        }
    }
}
/// Jeder vorhandene Eintrag wird aus einem tatsächlichen Bevy-GLB-Import
/// abgebildet. Keine Ersatzfotos; Atem zeigt den Astronauten (kein Gegenstand).
pub fn preview_path(key: &str) -> Option<String> {
    let known = matches!(
        key,
        "atem"
            | "feuerstock"
            | "feuerzeug"
            | "sturmfeuerzeug"
            | "bunsenbrenner"
            | "unkrautbrenner"
            | "doppel_unkrautbrenner"
            | "flammenwerfer"
            | "grosser_flammenwerfer"
            | "lava_gun"
            | "lavawerfer"
            | "plasmapistole"
            | "plasmagewehr"
            | "plasmawerfer"
            | "g_klasse"
            | "cessna"
            | "unimog"
            | "hovercraft"
            | "raumschiff"
            | "gasanschluss"
            | "pipeline"
            | "speicher"
            | "solarzelle"
            | "kleiner_roboter"
            | "grosser_roboter"
            | "fahrzeughelfer"
    );
    let path = format!("ui/catalog/{key}.png");
    // E84 can add its actual Jetpack render without a UI code change.
    (known || (key == "jetpack" && std::path::Path::new("assets").join(&path).is_file()))
        .then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preis_deckung_und_modellzuordnung() {
        let quote = Quote::new(0.3, 0.12, 2., false);
        assert!((quote.missing - 0.18).abs() < 1e-10);
        assert!((quote.area_m2.unwrap() - 0.09).abs() < 1e-10);
        assert_eq!(
            preview_path("feuerstock").as_deref(),
            Some("ui/catalog/feuerstock.png")
        );
        assert!(preview_path("../x").is_none());
        for p in [
            "atem",
            "feuerstock",
            "g_klasse",
            "unimog",
            "pipeline",
            "grosser_roboter",
        ] {
            assert!(
                std::path::Path::new("assets")
                    .join(preview_path(p).unwrap())
                    .is_file()
            );
        }
    }
    #[test]
    fn fehlende_flaeche_aus_teamgeld() {
        assert!((missing_area(0.3, 0.1, 1.).unwrap() - 0.2).abs() < 1e-10);
        assert_eq!(missing_area(0.3, 0.5, 1.), Some(0.));
        assert_eq!(missing_area(0.3, 0.1, 0.), None);
    }
}
