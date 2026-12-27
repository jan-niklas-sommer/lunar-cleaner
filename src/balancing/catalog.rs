//! Katalog: Reihenfolge, Anzeigenamen und Preise aller Artikel.

use super::Balancing;
use crate::session::types::{Category, ItemKey, UpgradePath};

/// Alle Artikel einer Kategorie, nach Preis aufsteigend.
pub fn items(values: &Balancing, category: Category) -> Vec<ItemKey> {
    let robots = &values.automatisierung;
    let mut priced: Vec<(f64, &str)> = match category {
        Category::Werkzeug => values
            .werkzeuge
            .iter()
            .map(|(key, tool)| (tool.preis, key.as_str()))
            .collect(),
        Category::Fahrzeug => values
            .fahrzeuge
            .iter()
            .map(|(key, vehicle)| (vehicle.preis, key.as_str()))
            .collect(),
        Category::Roboter => vec![
            (robots.kleiner_roboter.preis, "kleiner_roboter"),
            (robots.grosser_roboter.preis, "grosser_roboter"),
        ],
        Category::Helfer => vec![(robots.fahrzeughelfer.preis, "fahrzeughelfer")],
        Category::Ausruestung => vec![(values.jetpack.preis, "jetpack")],
    };
    priced.sort_by(|a, b| a.0.total_cmp(&b.0));
    priced
        .into_iter()
        .map(|(_, key)| ItemKey {
            category,
            key: key.to_owned(),
        })
        .collect()
}

/// Lesbarer deutscher Name, auch für `preis`-lose Schlüssel.
pub fn display_name(key: &str) -> String {
    let name = match key {
        "atem" => "Atem",
        "feuerstock" => "Feuerstein und Stahl",
        "feuerzeug" => "Feuerzeug",
        "sturmfeuerzeug" => "Sturmfeuerzeug",
        "bunsenbrenner" => "Bunsenbrenner",
        "unkrautbrenner" => "Unkrautbrenner",
        "doppel_unkrautbrenner" => "Doppelter Unkrautbrenner",
        "flammenwerfer" => "Flammenwerfer",
        "grosser_flammenwerfer" => "Großer Flammenwerfer",
        "lava_gun" => "Lava-Gun",
        "lavawerfer" => "Lavawerfer",
        "plasmapistole" => "Plasmapistole",
        "plasmagewehr" => "Plasmagewehr",
        "plasmawerfer" => "Plasmawerfer",
        "lava" => "Lavaball",
        "plasma" => "Plasmaschuss",
        "plasmaball" => "Plasmaball",
        "g_klasse" => "Geländewagen",
        "cessna" => "Cessna",
        "unimog" => "Unimog",
        "hovercraft" => "Hovercraft",
        "raumschiff" => "Plasma-Raumschiff",
        "kleiner_roboter" => "Kleiner Roboter",
        "grosser_roboter" => "Großer Roboter",
        "fahrzeughelfer" => "Fahrzeughelfer",
        "jetpack" => "Jetpack",
        "gasanschluss" => "Gasanschluss",
        "pipeline" => "Pipeline",
        "solarzelle" => "Solarzelle",
        "speicher" => "Stromspeicher",
        // Neu in der TOML ergänzte Werkzeuge bleiben lesbar.
        _ => {
            return key
                .split('_')
                .map(|word| {
                    let mut chars = word.chars();
                    chars
                        .next()
                        .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
    };
    name.to_owned()
}

/// Kaufpreis, `None` bei unbekanntem Schlüssel oder falscher Kategorie.
pub fn price(values: &Balancing, item: &ItemKey) -> Option<f64> {
    let robots = &values.automatisierung;
    match (item.category, item.key.as_str()) {
        (Category::Werkzeug, key) => values.werkzeuge.get(key).map(|t| t.preis),
        (Category::Fahrzeug, key) => values.fahrzeuge.get(key).map(|v| v.preis),
        (Category::Roboter, "kleiner_roboter") => Some(robots.kleiner_roboter.preis),
        (Category::Roboter, "grosser_roboter") => Some(robots.grosser_roboter.preis),
        (Category::Helfer, "fahrzeughelfer") => Some(robots.fahrzeughelfer.preis),
        (Category::Ausruestung, "jetpack") => Some(values.jetpack.preis),
        _ => None,
    }
}

/// Preis der nächsten Stufe bei aktueller Stufe 0..=3. `None`, wenn voll
/// ausgebaut oder der Pfad nichts bewirkt (Nullbreite).
pub fn upgrade_price(
    values: &Balancing,
    vehicle: &str,
    path: UpgradePath,
    level: u8,
) -> Option<f64> {
    let settings = values.fahrzeuge.get(vehicle)?;
    let (stages, shares) = match path {
        UpgradePath::Breite => (&settings.breite_m, &values.upgrades.breite_preisanteil),
        UpgradePath::Tempo => (&settings.tempo_m_pro_s, &values.upgrades.tempo_preisanteil),
    };
    let level = level as usize;
    let share = shares.get(level)?;
    (stages[level + 1] != stages[level]).then_some(settings.preis * share)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_the_real_file() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        for (category, count) in [
            (Category::Werkzeug, 14),
            (Category::Fahrzeug, 5),
            (Category::Roboter, 2),
            (Category::Helfer, 1),
            (Category::Ausruestung, 1),
        ] {
            let prices: Vec<f64> = items(&values, category)
                .iter()
                .map(|item| price(&values, item).unwrap())
                .collect();
            assert_eq!(prices.len(), count);
            assert!(prices.is_sorted());
        }
    }

    #[test]
    fn upgrades_end_at_level_three_and_skip_zero_width() {
        let mut values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        values.fahrzeuge.get_mut("unimog").unwrap().preis = 1_000.0;
        values.upgrades.breite_preisanteil = [0.25, 0.5, 0.75];
        let width = |key, level| upgrade_price(&values, key, UpgradePath::Breite, level);
        assert_eq!(width("unimog", 0), Some(250.0));
        assert_eq!(width("unimog", 2), Some(750.0));
        assert_eq!(width("unimog", 3), None);
        assert_eq!(width("g_klasse", 0), None);
        assert!(upgrade_price(&values, "g_klasse", UpgradePath::Tempo, 0).is_some());
    }
}
