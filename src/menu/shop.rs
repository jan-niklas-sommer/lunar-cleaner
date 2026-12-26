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
/// A preview keeps the current game key, not translated display text. Out-of-scope
/// equipment and infrastructure keep their shipped model renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogPreview {
    Illustration(String),
    Model(String),
}

pub fn equipment_key<'a>(key: &'a str, values: &crate::balancing::Balancing) -> Option<&'a str> {
    let safe = !key.is_empty()
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    (safe && (values.werkzeuge.contains_key(key) || values.fahrzeuge.contains_key(key)))
        .then_some(key)
}

pub fn catalog_preview(key: &str, values: &crate::balancing::Balancing) -> Option<CatalogPreview> {
    if let Some(key) = equipment_key(key, values) {
        return Some(CatalogPreview::Illustration(key.to_owned()));
    }
    if matches!(
        key,
        "gasanschluss"
            | "pipeline"
            | "speicher"
            | "solarzelle"
            | "kleiner_roboter"
            | "grosser_roboter"
            | "fahrzeughelfer"
    ) || key == "jetpack" && std::path::Path::new("assets/ui/catalog/jetpack.png").is_file()
    {
        return Some(CatalogPreview::Model(format!("ui/catalog/{key}.png")));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preis_deckung_und_modellzuordnung() {
        let quote = Quote::new(0.3, 0.12, 2., false);
        assert!((quote.missing - 0.18).abs() < 1e-10);
        assert!((quote.area_m2.unwrap() - 0.09).abs() < 1e-10);
        let values =
            crate::balancing::Balancing::parse(include_str!("../../assets/balancing.toml"))
                .unwrap();
        assert_eq!(
            catalog_preview("feuerstock", &values),
            Some(CatalogPreview::Illustration("feuerstock".into()))
        );
        assert_eq!(
            catalog_preview("jetpack", &values),
            Some(CatalogPreview::Model("ui/catalog/jetpack.png".into()))
        );
        assert!(catalog_preview("../x", &values).is_none());
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui/svg/equipment");
        for key in values.werkzeuge.keys().chain(values.fahrzeuge.keys()) {
            assert_eq!(equipment_key(key, &values), Some(key.as_str()));
            assert!(
                root.join(format!("{key}.svg")).is_file(),
                "missing master: {key}"
            );
            assert!(
                root.join("optical16").join(format!("{key}.svg")).is_file(),
                "missing optical master: {key}"
            );
            for size in crate::menu::illustration::TIERS {
                assert!(
                    root.join("raster")
                        .join(format!("{key}-{size}.png"))
                        .is_file(),
                    "missing {key}@{size}"
                );
            }
        }
    }
    #[test]
    fn fehlende_flaeche_aus_teamgeld() {
        assert!((missing_area(0.3, 0.1, 1.).unwrap() - 0.2).abs() < 1e-10);
        assert_eq!(missing_area(0.3, 0.5, 1.), Some(0.));
        assert_eq!(missing_area(0.3, 0.1, 0.), None);
    }
}
