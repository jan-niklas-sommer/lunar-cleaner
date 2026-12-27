//! E120 presentation boundary. Stable gameplay keys and host receipts never use translated text.
use crate::{
    balancing::{catalog, strata::MaterialId},
    preferences::LocalLanguage,
};
use std::sync::OnceLock;

pub fn active(prefs: Option<&crate::preferences::Preferences>) -> LocalLanguage {
    prefs.map_or(LocalLanguage::De, |p| p.language)
}
/// Match arms keep both formatting templates compiler checked, including captured arguments.
macro_rules! localized {
    ($lang:expr,$de:literal,$en:literal $(,$arg:expr)* $(,)?) => {
        match $lang {
            crate::preferences::LocalLanguage::De => format!($de $(,$arg)*),
            crate::preferences::LocalLanguage::En => format!($en $(,$arg)*),
        }
    };
}
pub(crate) use localized;

/// Legacy numeric presentation adapters know that their input was formatted with
/// German decimal separators; never call this on arbitrary messages, IDs or invitation codes.
pub fn numeric_de(lang: LocalLanguage, value: String) -> String {
    if lang == LocalLanguage::De {
        value
    } else {
        value
            .chars()
            .map(|c| match c {
                '.' => ',',
                ',' => '.',
                _ => c,
            })
            .collect()
    }
}
pub fn decimal(lang: LocalLanguage, value: f64, precision: usize) -> String {
    let output = format!("{value:.precision$}");
    if lang == LocalLanguage::De {
        output.replace('.', ",")
    } else {
        output
    }
}
/// Stable catalogue keys, independent of price, label, character locale or network.
pub fn equipment(lang: LocalLanguage, key: &str) -> String {
    let en = match key {
        "atem" => "Breath",
        "feuerstock" => "Flint and steel",
        "feuerzeug" => "Lighter",
        "sturmfeuerzeug" => "Storm lighter",
        "bunsenbrenner" => "Bunsen burner",
        "unkrautbrenner" => "Weed burner",
        "doppel_unkrautbrenner" => "Twin weed burner",
        "flammenwerfer" => "Flamethrower",
        "grosser_flammenwerfer" => "Large flamethrower",
        "lava_gun" => "Lava gun",
        "lavawerfer" => "Lava launcher",
        "plasmapistole" => "Plasma pistol",
        "plasmagewehr" => "Plasma rifle",
        "plasmawerfer" => "Plasma launcher",
        "lava" => "Lava ball",
        "plasma" => "Plasma shot",
        "plasmaball" => "Plasma ball",
        "g_klasse" => "Off-roader",
        "cessna" => "Cessna",
        "unimog" => "Unimog",
        "hovercraft" => "Hovercraft",
        "raumschiff" => "Plasma spacecraft",
        "kleiner_roboter" => "Small robot",
        "grosser_roboter" => "Large robot",
        "fahrzeughelfer" => "Vehicle operator",
        "jetpack" => "Jetpack",
        "gasanschluss" => "Gas connection",
        "pipeline" => "Pipeline",
        "solarzelle" => "Solar panel",
        "speicher" => "Battery bank",
        "scanner_2" => "Depth scanner",
        "scanner_3" => "Layer scanner",
        "scanner_4" => "Vein sensor",
        "scanner_5" => "Planet scanner",
        _ => {
            missing("equipment", key);
            return catalog::display_name(key);
        }
    };
    if lang == LocalLanguage::En {
        en.into()
    } else {
        match key {
            "scanner_2" => "Tiefenscanner".into(),
            "scanner_3" => "Schichtscanner".into(),
            "scanner_4" => "Adernsensor".into(),
            "scanner_5" => "Planetenscanner".into(),
            _ => catalog::display_name(key),
        }
    }
}
pub fn material(lang: LocalLanguage, id: MaterialId) -> &'static str {
    lang.text(
        id.label(),
        match id {
            MaterialId::Snow => "Snow",
            MaterialId::Ice => "Regular ice",
            MaterialId::Glacier => "Glacier ice",
            MaterialId::Blue => "Blue ice",
            MaterialId::Black => "Black ice",
            MaterialId::Crystal => "Crystal ice",
            MaterialId::Ancient => "Ancient ice",
            MaterialId::Alien => "Alien ice",
        },
    )
}
/// The E170 catalogue supplies stable named messages. Existing paired UI copy
/// remains valid even when a studio proposal is missing or outdated.
static CATALOG: OnceLock<Option<crate::studio::locale::Catalog>> = OnceLock::new();
fn missing(scope: &str, key: &str) {
    #[cfg(debug_assertions)]
    {
        static SEEN: OnceLock<std::sync::Mutex<std::collections::BTreeSet<String>>> =
            OnceLock::new();
        if let Ok(mut seen) = SEEN.get_or_init(Default::default).lock() {
            if seen.insert(format!("{scope}:{key}")) {
                bevy::log::warn!("Missing E120 localization key {scope}:{key}");
            }
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = (scope, key);
}
pub fn catalogue_text(lang: LocalLanguage, key: &str, fallback: &str) -> String {
    let cat = CATALOG.get_or_init(|| crate::studio::locale::Catalog::proposals().ok());
    if let Some(message) = cat.as_ref().and_then(|cat| cat.get(key).ok()) {
        if message.variables.is_empty() {
            return lang.text(&message.de, &message.en).to_owned();
        }
    }
    missing("message", key);
    fallback.to_owned()
}

const EQUIPMENT_KEYS: &[&str] = &[
    "atem",
    "feuerstock",
    "feuerzeug",
    "sturmfeuerzeug",
    "bunsenbrenner",
    "unkrautbrenner",
    "doppel_unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
    "lava_gun",
    "lavawerfer",
    "plasmapistole",
    "plasmagewehr",
    "plasmawerfer",
    "lava",
    "plasma",
    "plasmaball",
    "g_klasse",
    "cessna",
    "unimog",
    "hovercraft",
    "raumschiff",
    "kleiner_roboter",
    "grosser_roboter",
    "fahrzeughelfer",
    "jetpack",
    "gasanschluss",
    "pipeline",
    "solarzelle",
    "speicher",
    "scanner_2",
    "scanner_3",
    "scanner_4",
    "scanner_5",
];
/// Known equipment display names only; leave an appended entity number
/// and receipt/correlation ID intact. No replacement inside unknown text.
fn equipment_display(notice: &str) -> Option<String> {
    static NAMES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        EQUIPMENT_KEYS
            .iter()
            .map(|key| {
                (
                    equipment(LocalLanguage::De, key),
                    equipment(LocalLanguage::En, key),
                )
            })
            .collect()
    });
    for (de, en) in names {
        if notice == de {
            return Some(en.clone());
        }
        if let Some(tail) = notice
            .strip_prefix(de.as_str())
            .and_then(|s| s.strip_prefix(' '))
        {
            if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
                return Some(format!("{en} {tail}"));
            }
        }
    }
    None
}

/// Only established game-generated messages at UI boundaries. An unknown
/// host notice remains verbatim (the payload may carry a required error code).
pub fn legacy_notice(lang: LocalLanguage, notice: &str) -> String {
    if lang == LocalLanguage::De || notice.is_empty() {
        return notice.to_owned();
    }
    if let Some(label) = equipment_display(notice) {
        return label;
    }
    if let Some((title, reason)) = notice.split_once(": ") {
        if let Some(title) = equipment_display(title) {
            return format!("{title}: {}", legacy_notice(lang, reason));
        }
    }
    // Preserve request serials and unknown payloads rather than parsing or
    // normalizing them as numbers. The surrounds are fixed owned templates.
    for (de_pre, de_end, en_pre, en_end) in [
        (
            "Verbindung/Welt gewechselt: Ausgang für ",
            " unbekannt. Bestand prüfen; nicht automatisch erneut kaufen.",
            "Connection or world changed: outcome for ",
            " unknown. Check inventory; do not buy again automatically.",
        ),
        (
            "Vorherige Verbindung: Ausgang für ",
            " unbekannt. Bestand prüfen; kein automatischer Wiederkauf.",
            "Previous connection: outcome for ",
            " unknown. Check inventory; no automatic repeat purchase.",
        ),
        (
            "Ausgang für ",
            " weiterhin unbekannt. Bestand/Konto prüfen. Ein neuer Kauf ist ein zusätzlicher neuer Auftrag.",
            "Outcome for ",
            " still unknown. Check inventory / balance. Buying again creates a new order.",
        ),
        (
            "Ausgang unbekannt: ",
            ". Bestand prüfen. Keine Ablehnung bestätigt.",
            "Outcome unknown: ",
            ". Check inventory. Rejection not confirmed.",
        ),
        (
            "",
            " noch nicht nummeriert. Kein neuer Auftrag gesendet; Abbrechen möglich.",
            "",
            " not numbered yet. No new order sent; cancellation possible.",
        ),
        (
            "Gleiche Anfrage #",
            " erneut vorgemerkt. Ausgang weiterhin unbekannt; kein neuer Kauf.",
            "Same request #",
            " queued again. Outcome still unknown; no new purchase.",
        ),
    ] {
        if let Some(payload) = notice
            .strip_prefix(de_pre)
            .and_then(|s| s.strip_suffix(de_end))
        {
            let payload = if let Some((title, serial)) = payload.split_once(" (#") {
                format!(
                    "{} (#{serial}",
                    equipment_display(title).unwrap_or_else(|| title.to_owned())
                )
            } else {
                equipment_display(payload).unwrap_or_else(|| payload.to_owned())
            };
            return format!("{en_pre}{payload}{en_end}");
        }
    }
    let exact = match notice {
        "F · Werkbank öffnen · B mobiler Shop" => "F · Open workbench · B mobile shop",
        "Erster Einsatz: durch das offene Tor die Rampe hinunter; auf Eis zielen und linke Maustaste halten." => {
            "First mission: head down the ramp through the open gate, aim at ice and hold the left mouse button."
        }
        "Schmelzwasser · fester Grund, Werkzeuge nutzbar" => {
            "Meltwater · solid ground, tools available"
        }
        "Unter Wasser · zum Ufer am Boden laufen" => {
            "Underwater · walk along the ground to the shore"
        }
        "Nicht genug Teamgeld." => "Not enough team funds.",
        "Dafür reicht das Geld nicht." => "Not enough funds.",
        "Ungültiger Preis." => "Invalid price.",
        "Ungültiger Scannerpreis." => "Invalid scanner price.",
        "Scanner nur in Volumenwelten verfügbar." => {
            "Scanners are available only in volume worlds."
        }
        "Werkzeug hat keinen gültigen Preis." => "Tool has no valid price.",
        "Einstellungen gespeichert." => "Settings saved.",
        "Kopiert." => "Copied.",
        "Der Port muss eine Zahl von 0 bis 65535 sein." => "Port must be a number from 0 to 65535.",
        "Bitte Adresse und Code des Hosts eingeben." => {
            "Enter both the host address and invite code."
        }
        "Die Zwischenablage ließ sich nicht lesen." => "Could not read the clipboard.",
        "Einladung konnte nicht in die Zwischenablage kopiert werden." => {
            "Could not copy the invitation."
        }
        "Zwischenablage konnte nicht geschrieben werden." => "Could not write to the clipboard.",
        "Verbindung nicht bereit. Kein Kaufauftrag gesendet." => {
            "Connection not ready. No purchase sent."
        }
        "Vorigen Auftrag mit unbekanntem Ausgang zuerst klären." => {
            "Resolve the previous uncertain order first."
        }
        "Vorherigen Auftrag abwarten." => "Wait for the previous order.",
        "Kaufauftrag konnte lokal nicht vorbereitet werden. Nichts gesendet." => {
            "Could not prepare the purchase locally. Nothing was sent."
        }
        "Nicht nummerierte Anfrage abgebrochen. Kein Auftrag gesendet." => {
            "Unnumbered request cancelled. No order sent."
        }
        _ => "",
    };
    if !exact.is_empty() {
        return exact.to_owned();
    }
    static EXACT: OnceLock<std::collections::BTreeMap<String, String>> = OnceLock::new();
    let lookup = EXACT.get_or_init(|| {
        let mut map = std::collections::BTreeMap::new();
        if let Some(cat) = CATALOG.get_or_init(|| crate::studio::locale::Catalog::proposals().ok())
        {
            for msg in cat.messages().filter(|m| m.variables.is_empty()) {
                map.insert(msg.de.clone(), msg.en.clone());
                map.insert(msg.source_text.clone(), msg.en.clone());
            }
        }
        map
    });
    if let Some(message) = lookup.get(notice) {
        return message.clone();
    }
    for (de, en) in [
        ("Bestätigt: ", "Confirmed: "),
        ("Ausrüsten angefragt: ", "Equip requested: "),
        ("Kauf angefragt: ", "Purchase requested: "),
        ("Ausbau angefragt: ", "Upgrade requested: "),
        ("Bau abgelehnt: ", "Construction rejected: "),
        ("Neu für euch beide: ", "New for both players: "),
        ("Einstellungen: ", "Settings: "),
    ] {
        if let Some(rest) = notice.strip_prefix(de) {
            // Preserve a receipt's exact payload unless it matches a known
            // message. Never change host receipt identity or the wire schema.
            let (tail, waiting) = rest
                .strip_suffix(" · warte auf Host")
                .map_or((rest, false), |s| (s, true));
            let tail = legacy_notice(lang, tail);
            return format!(
                "{en}{tail}{}",
                if waiting { " · waiting for host" } else { "" }
            );
        }
    }
    notice.to_owned()
}

/// These legacy HudLines keys are fixed in the gameplay modules. Translation
/// is intentionally scoped to the corresponding generated hints and their
/// known words. No clipboard, player-entered text, raw error or invite path.
pub fn hint(lang: LocalLanguage, key: &str, value: &str, arrows: bool) -> String {
    let mut text = legacy_notice(lang, value);
    if lang == LocalLanguage::En {
        let pairs: &[(&str, &str)] = match key {
            "homebase" => &[
                (
                    "Homebase · Werkbank im Hangar, Ausgang über die Rampe",
                    "Home base · Workbench in hangar, exit via ramp",
                ),
                ("Homebase · hier", "Home base · here"),
                ("Homebase", "Home base"),
                ("gegenüberliegende Planetenseite", "opposite side of planet"),
                ("geradeaus", "straight ahead"),
                ("hinter dir", "behind you"),
                ("rechts", "right"),
                ("links", "left"),
                ("M Karte", "M map"),
            ],
            "koop_ping" => &[
                ("Eigene Marke", "Your marker"),
                ("Partner-Marke", "Partner marker"),
                (
                    "andere Planetenseite · Karte öffnen",
                    "opposite side · open map",
                ),
                ("geradeaus", "straight ahead"),
                ("hinter dir", "behind you"),
                ("rechts", "right"),
                ("links", "left"),
                ("hier", "here"),
            ],
            "projektil" => &[
                ("Einschlag in ", "Impact at "),
                ("Kein Treffer in Reichweite", "No hit in range"),
            ],
            "fahrzeug_1_hinweis" => &[
                (
                    "Zum Aussteigen in den Schwebemodus wechseln",
                    "Switch to hover to exit",
                ),
                ("Zum Aussteigen landen", "Land to exit"),
                ("E · Aussteigen", "E · Exit"),
                ("E · Einsteigen: ", "E · Enter: "),
                ("Fahrersitz besetzt", "driver seat occupied"),
            ],
            "fahrzeug_4_tasten" => &[
                ("Flug-/Schwebemodus", "Flight / hover mode"),
                ("Steigen/Sinken", "Ascend / descend"),
                ("Auftaugerät", "Heat tool"),
                ("Leertaste", "Space"),
                ("Fahren", "Drive"),
                ("Steuern", "Steer"),
                ("Kamera", "Camera"),
            ],
            "fahrzeug_tank" => &[
                ("Tank leer", "Tank empty"),
                ("zum Tanken anhalten", "stop to refuel"),
                ("an der Zapfstelle", "at refuelling point"),
                ("Zapfstelle ansteuern", "head to refuelling point"),
                ("Gasanschluss bauen", "build gas connection"),
                ("Gasfeld", "gas field"),
                ("Tank", "Fuel"),
            ],
            "transport" => &[
                (
                    "vorläufiger Transportbetrieb ohne Verbrauch",
                    "transport mode without fuel consumption",
                ),
                ("Höhe", "Altitude"),
                (
                    "R steigen, F sinken und landen",
                    "R ascend, F descend and land",
                ),
                ("Abheben mit R ab", "Lift off with R at"),
            ],
            "raumschiff" => &[
                ("Raumschiff", "Spacecraft"),
                ("Flugmodus", "Flight mode"),
                ("Landeanflug", "Landing"),
                ("Schwebemodus", "Hover mode"),
                ("Akku", "Battery"),
                ("nächster Speicher", "nearest battery"),
                ("kein Speicher gebaut", "no battery built"),
            ],
            "strom" => &[
                ("Speicher", "Battery bank"),
                ("Solarzellen", "Solar panels"),
                ("Solarzelle", "Solar panel"),
                (" · voll", " · full"),
                ("Abgabe", "Output"),
            ],
            _ => &[],
        };
        for (de, en) in pairs {
            text = text.replace(de, en);
        }
        if key == "fahrzeug_1_hinweis" {
            if let Some(name) = text.strip_prefix("E · Enter: ").and_then(equipment_display) {
                text = format!("E · Enter: {name}");
            }
        }
    }
    if key == "fahrzeug_4_tasten" && arrows {
        text = text.replace("WASD", lang.text("Pfeiltasten", "Arrow keys"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_equipment_and_materials_keep_identity() {
        let v = crate::balancing::Balancing::parse(include_str!("../../assets/balancing.toml"))
            .unwrap();
        for key in v.werkzeuge.keys().chain(v.fahrzeuge.keys()) {
            assert!(!equipment(LocalLanguage::De, key).is_empty());
            assert!(!equipment(LocalLanguage::En, key).is_empty());
        }
        assert_eq!(
            equipment(LocalLanguage::De, "feuerstock"),
            "Feuerstein und Stahl"
        );
        assert_eq!(
            equipment(LocalLanguage::En, "feuerstock"),
            "Flint and steel"
        );
        assert_eq!(numeric_de(LocalLanguage::En, "1.234,56".into()), "1,234.56");
        assert_eq!(
            catalogue_text(LocalLanguage::En, "common.button.settings", "fallback"),
            "Settings"
        );
        assert_eq!(
            catalogue_text(LocalLanguage::En, "test.nonexistent", "fallback"),
            "fallback"
        );
    }
}
