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

/// Stable UI-only message identity; legacy producers still own the wire/save
/// strings. Match whole known phrases (including their exact punctuation),
/// not individual words inside arbitrary host/OS/user text. English-only
/// producer strings have a German counterpart here as well.
#[derive(Clone, Copy)]
struct NoticePhrase { key: &'static str, de: &'static str, en: &'static str }
const OWNED_PHRASES: &[NoticePhrase] = &[
    NoticePhrase { key: "net.invite_invalid", de: "Der Einladungscode ist falsch.", en: "The invite code is incorrect." },
    NoticePhrase { key: "net.invite_locked", de: "Der Einladungscode ist gesperrt. Der Host muss einen neuen erstellen.", en: "The invite code is locked. The host must create a new one." },
    NoticePhrase { key: "net.invite_expired", de: "Der Einladungscode ist abgelaufen. Der Host muss einen neuen erstellen.", en: "The invite code has expired. The host must create a new one." },
    NoticePhrase { key: "net.invite_many", de: "Zu viele falsche Einladungscodes. Bitte einen neuen Code erstellen.", en: "Too many incorrect invite codes. Please create a new one." },
    NoticePhrase { key: "net.invite_format", de: "Der Einladungscode besteht aus 8 Zeichen (ohne 0/O, 1/I/L).", en: "The invite code has 8 characters (not 0/O, 1/I/L)." },
    NoticePhrase { key: "net.invite_length", de: "Der Einladungscode muss 8 Zeichen haben.", en: "The invite code must have 8 characters." },
    NoticePhrase { key: "net.address_invalid", de: "Die Host-Adresse ist ungültig.", en: "The host address is invalid." },
    NoticePhrase { key: "net.address_missing", de: "Bitte die Adresse des Hosts eingeben.", en: "Enter the host address." },
    NoticePhrase { key: "net.version", de: "Der Host verwendet eine andere Spielversion.", en: "The host is using a different game version." },
    NoticePhrase { key: "net.full", de: "Es spielt bereits ein Gast mit. Der Platz ist belegt.", en: "A guest is already playing. The slot is occupied." },
    NoticePhrase { key: "net.host_ended", de: "Der Host hat die Sitzung beendet.", en: "The host ended the session." },
    NoticePhrase { key: "net.too_many", de: "Gerade gibt es zu viele Beitrittsversuche. Bitte gleich noch einmal versuchen.", en: "Too many join attempts right now. Please try again shortly." },
    NoticePhrase { key: "net.no_game", de: "Unter dieser Adresse läuft kein passendes Eisplanet-Spiel.", en: "No compatible Eisplanet game is running at this address." },
    NoticePhrase { key: "net.no_response", de: "Der Host antwortet nicht.", en: "The host is not responding." },
    NoticePhrase { key: "net.timeout", de: "Der Host hat nicht rechtzeitig geantwortet.", en: "The host did not respond in time." },
    NoticePhrase { key: "net.interrupted", de: "Die Verbindung wurde unterbrochen.", en: "The connection was interrupted." },
    NoticePhrase { key: "net.remote_end", de: "Die Gegenseite hat die Sitzung beendet.", en: "The other player ended the session." },
    NoticePhrase { key: "net.remote_close", de: "Die Gegenseite hat die Verbindung beendet.", en: "The other player closed the connection." },
    NoticePhrase { key: "net.replaced", de: "Die Verbindung wurde durch eine neue ersetzt.", en: "The connection was replaced by a new one." },
    NoticePhrase { key: "net.reconnect", de: "Der Gast war nicht mehr erreichbar und verbindet sich neu.", en: "The guest became unreachable and is reconnecting." },
    NoticePhrase { key: "net.slow_queue", de: "Die Verbindung ist zu langsam, es haben sich zu viele Daten angestaut.", en: "The connection is too slow; too much data has queued up." },
    NoticePhrase { key: "net.slow_close", de: "Die Verbindung ist zu langsam und wurde getrennt.", en: "The connection was too slow and was closed." },
    NoticePhrase { key: "net.timed_out", de: "Die Verbindung hat zu lange nicht geantwortet.", en: "The connection did not respond in time." },
    NoticePhrase { key: "net.local_overrun", de: "Das Spiel kam mit den empfangenen Daten nicht hinterher.", en: "The game could not keep up with incoming data." },
    NoticePhrase { key: "net.remote_overrun", de: "Die Gegenseite kam mit den Daten nicht hinterher.", en: "The other player could not keep up with the data." },
    NoticePhrase { key: "net.oversize", de: "Die Gegenseite hat eine zu große Nachricht geschickt.", en: "The other player sent an oversized message." },
    NoticePhrase { key: "net.test_local", de: "Testwelten erlauben nur lokale Koop-Verbindungen.", en: "Test worlds allow local co-op connections only." },
    NoticePhrase { key: "net.bad_msg", de: "Unverständliche Nachricht der Gegenseite", en: "Invalid message from the other player" },
    NoticePhrase { key: "net.extra_msg", de: "Überzählige Daten in der Netznachricht.", en: "Unexpected extra data in the network message." },
    NoticePhrase { key: "net.mode_switch", de: "Moduswechsel innerhalb derselben Verbindung.", en: "Game mode changed within the same connection." },
    NoticePhrase { key: "net.area_volume", de: "Flächendelta in Volumenverbindung.", en: "Unexpected area update in a volume-world connection." },
    NoticePhrase { key: "net.area_invalid", de: "Ungültige Flächenbilanz.", en: "Invalid area accounting." },
    NoticePhrase { key: "net.roles", de: "Unerwartete Rollenzuweisung vom Host.", en: "Unexpected role assignment from the host." },
    NoticePhrase { key: "net.host_join_elsewhere", de: "Der Host tritt woanders bei", en: "The host is joining another game" },
    NoticePhrase { key: "net.peer_joined", de: "Mitspieler ist beigetreten", en: "Your partner joined" },
    NoticePhrase { key: "net.mode_needs_menu", de: "Der Weltmodus kann nur im Hauptmenü gestartet werden.", en: "World mode can only be started from the main menu." },
    NoticePhrase { key: "net.plan_missing", de: "Keine geprüfte Host-Welt ausgewählt.", en: "No validated world selected for hosting." },
    NoticePhrase { key: "net.plan_stale", de: "Die Host-Weltauswahl ist nicht mehr aktuell.", en: "Host world selection is outdated." },
    NoticePhrase { key: "save.need_menu", de: "Zum Laden zuerst ins Hauptmenü zurückkehren.", en: "Return to the main menu before loading a saved game." },
    NoticePhrase { key: "save.only_owner", de: "Nur der Host oder Solo-Spieler kann eine laufende Runde speichern.", en: "Only the host or solo player can save a running game." },
    NoticePhrase { key: "save.worker_exit", de: "Speichervorgang bei Spielende abgebrochen.", en: "Saving was cancelled on exit." },
    NoticePhrase { key: "save.worker_round", de: "Speichervorgang beim Rundenwechsel abgebrochen.", en: "Saving was cancelled when the world changed." },
    NoticePhrase { key: "save.worker_busy", de: "Ein vorheriger Speichervorgang läuft noch.", en: "A previous save is still running." },
    NoticePhrase { key: "save.worker_cancel", de: "Speichervorgang abgebrochen.", en: "Saving was cancelled." },
    NoticePhrase { key: "save.worker_stopped", de: "Speicher-Worker abgebrochen.", en: "The save worker was cancelled." },
    NoticePhrase { key: "save.worker_background", de: "Spielstand wird im Hintergrund geprüft und gespeichert …", en: "The game is being checked and saved in the background …" },
    NoticePhrase { key: "save.bad_path", de: "Ungültiger Spielstandpfad.", en: "Invalid save path." },
    NoticePhrase { key: "save.empty_path", de: "Der Spielstandpfad ist leer.", en: "The save path is empty." },
    NoticePhrase { key: "save.bad_type", de: "Keine gültige Eisplanet-Spielstanddatei.", en: "Not a valid Eisplanet save file." },
    NoticePhrase { key: "save.bad_checksum", de: "Spielstand beschädigt (Prüfsumme falsch).", en: "Save is damaged (checksum mismatch)." },
    NoticePhrase { key: "save.bad_regular_file", de: "Spielstand ist keine reguläre Datei.", en: "The save is not a regular file." },
    NoticePhrase { key: "save.old_new", de: "Altes Spielstandformat enthält unerwarteten neuen Zustand.", en: "Old save format contains unexpected new state." },
    NoticePhrase { key: "save.memory", de: "Zu wenig Speicher für Spielstand.", en: "Not enough memory for the save." },
    NoticePhrase { key: "save.tiles_memory", de: "Zu wenig Speicher für Tiefenkachel-Snapshot.", en: "Not enough memory for the depth tile snapshot." },
    NoticePhrase { key: "save.tiles_limit", de: "Zu viele Tiefenkacheln für Spielstand.", en: "Too many depth tiles for the save." },
    NoticePhrase { key: "save.station_anchor", de: "Volumen-Spielstand enthält keinen eingefrorenen Stationsanker.", en: "Volume save has no frozen station anchor." },
    NoticePhrase { key: "save.profile_mismatch", de: "Volumenprofil passt nicht zur gespeicherten Runde.", en: "Volume profile does not match the saved game." },
    NoticePhrase { key: "save.invalid_account", de: "Kontostand oder Feldabrechnung im Spielstand ist ungültig.", en: "Invalid balance or field accounting in the save." },
    NoticePhrase { key: "save.invalid_inventory", de: "Werkzeugbestand im Spielstand ist ungültig.", en: "Invalid tool inventory in the save." },
    NoticePhrase { key: "save.invalid_player", de: "Spielerzustand im Spielstand ist ungültig.", en: "Invalid player state in the save." },
    NoticePhrase { key: "save.host_missing", de: "Im Spielstand fehlt der Host.", en: "The host is missing from the save." },
    NoticePhrase { key: "save.invalid_fleet", de: "Fahrzeugbestand im Spielstand ist ungültig.", en: "Invalid vehicle inventory in the save." },
    NoticePhrase { key: "save.preview", de: "Spielstand vorhanden. Wird erst beim Laden geprüft.", en: "Save found. It will be verified when loaded." },
    NoticePhrase { key: "save.mode_required", de: "Benannter Speicherplatz benötigt einen bestätigten Weltmodus.", en: "Named save slot requires a confirmed world mode." },
    NoticePhrase { key: "save.foreign_slot", de: "Eine andere Welt darf in diesem benannten Speicherplatz nicht gespeichert werden.", en: "Cannot save a different world in this named slot." },
    NoticePhrase { key: "save.exp_profile", de: "Das Expeditionsprofil eines bestehenden Speicherplatzes darf nicht geändert oder verworfen werden.", en: "The expedition profile of an existing slot cannot be changed or discarded." },
    NoticePhrase { key: "save.slot_mismatch", de: "Weltmodus/Identität stimmen nicht überein; im eigenen Speicherplatz speichern.", en: "World mode or identity does not match. Save in its own world slot." },
    NoticePhrase { key: "save.unverified_slot", de: "Benannter Speicherplatz enthält keine geprüfte Weltidentität.", en: "Named world slot has no verified world identity." },
    NoticePhrase { key: "save.file_mismatch", de: "Dateiname und geprüfte Weltidentität stimmen nicht überein.", en: "Save filename and verified world identity differ." },
    NoticePhrase { key: "save.frozen_campaign", de: "Eingefrorene Kampagnen nur in explizite .campaign.eis-Datei speichern; kein Profilverlust im V4-Einzelstand.", en: "Save frozen campaigns in a named .campaign.eis file to preserve their profiles." },
    NoticePhrase { key: "save.research_profile", de: "Kampagnenprofil und Forschungsstand muessen gemeinsam vorliegen", en: "Campaign profile and research progress must both be present" },
    NoticePhrase { key: "buy.duplicate", de: "Auftrag bereits verbucht", en: "Order already recorded" },
    NoticePhrase { key: "buy.duplicate_purchase", de: "Kaufauftrag bereits verbucht", en: "Purchase already recorded" },
    NoticePhrase { key: "buy.no_funds", de: "Nicht genug Geld", en: "Not enough funds" },
    NoticePhrase { key: "buy.no_team_funds", de: "Nicht genug Teamgeld", en: "Not enough team funds" },
    NoticePhrase { key: "buy.price", de: "Ungültiger Preis", en: "Invalid price" },
    NoticePhrase { key: "build.price_invalid", de: "Kein gültiger Preis", en: "No valid price" },
    NoticePhrase { key: "build.invalid_price", de: "Ungültiger Baupreis", en: "Invalid construction price" },
    NoticePhrase { key: "buy.player_offline", de: "Spieler nicht verbunden", en: "Player not connected" },
    NoticePhrase { key: "buy.player_offline_period", de: "Spieler nicht verbunden.", en: "Player not connected." },
    NoticePhrase { key: "vehicle.unknown", de: "Unbekanntes Fahrzeug", en: "Unknown vehicle" },
    NoticePhrase { key: "vehicle.invalid_stall", de: "Ungültiger Stellplatz", en: "Invalid parking spot" },
    NoticePhrase { key: "vehicle.no_stall", de: "Kein freier Stellplatz", en: "No free parking spot" },
    NoticePhrase { key: "vehicle.id_exhausted", de: "Keine Fahrzeugnummer frei", en: "No vehicle ID available" },
    NoticePhrase { key: "vehicle.id_taken", de: "Fahrzeugnummer bereits vergeben", en: "Vehicle ID already assigned" },
    NoticePhrase { key: "vehicle.in_seat", de: "Du sitzt bereits in einem Fahrzeug", en: "You are already in a vehicle" },
    NoticePhrase { key: "vehicle.enter_ground", de: "Erst auf dem Boden einsteigen", en: "Get back on the ground before entering" },
    NoticePhrase { key: "vehicle.not_found", de: "Fahrzeug nicht vorhanden", en: "Vehicle not found" },
    NoticePhrase { key: "vehicle.helper_driving", de: "Ein Helfer fährt dieses Fahrzeug", en: "An operator is driving this vehicle" },
    NoticePhrase { key: "vehicle.occupied", de: "Der Fahrersitz ist besetzt", en: "The driver seat is occupied" },
    NoticePhrase { key: "vehicle.land_enter", de: "Erst landen, dann einsteigen", en: "Land before entering" },
    NoticePhrase { key: "vehicle.too_far", de: "Zu weit vom Fahrzeug entfernt", en: "Too far from the vehicle" },
    NoticePhrase { key: "vehicle.not_in", de: "Du sitzt in keinem Fahrzeug", en: "You are not in a vehicle" },
    NoticePhrase { key: "vehicle.hover_exit", de: "Erst in den Schwebemodus wechseln", en: "Switch to hover mode first" },
    NoticePhrase { key: "vehicle.land_exit", de: "Erst landen, dann aussteigen", en: "Land before exiting" },
    NoticePhrase { key: "vehicle.unsafe_exit", de: "Kein sicherer Ausstieg auf diesem Boden", en: "No safe exit on this ground" },
    NoticePhrase { key: "vehicle.upgrade_limit", de: "Kein weiterer Ausbau möglich", en: "No further upgrade available" },
    NoticePhrase { key: "robot.no_stall", de: "Kein freier, tragfähiger Roboter-Stellplatz in Reichweite. Geh ein Stück weiter.", en: "No free, stable parking spot for the robot in range. Move a little farther." },
    NoticePhrase { key: "robot.no_job", de: "Kein aktiver Auftrag.", en: "No active assignment." },
    NoticePhrase { key: "robot.no_helper", de: "Kein freier Roboter oder Fahrzeughelfer.", en: "No available robot or vehicle operator." },
    NoticePhrase { key: "build.invalid_location", de: "Ungültiger Bauort", en: "Invalid build site" },
    NoticePhrase { key: "build.gas_unreleased", de: "Gasfeld ist nicht freigelegt", en: "Gas field is still covered" },
    NoticePhrase { key: "build.gas_connected", de: "Gasfeld ist schon angeschlossen", en: "Gas field is already connected" },
    NoticePhrase { key: "build.no_connection", de: "Kein Anschluss für die Leitung", en: "No connection for the pipe" },
    NoticePhrase { key: "build.pipe_short", de: "Leitung ist zu kurz", en: "Pipe is too short" },
    NoticePhrase { key: "build.opposite", de: "Ziel liegt genau gegenüber", en: "Target is on the opposite side" },
    NoticePhrase { key: "build.no_battery", de: "Kein Speicher für die Solarzelle", en: "No battery bank for the solar panel" },
    NoticePhrase { key: "build.battery_far", de: "Speicher ist zu weit entfernt", en: "Battery bank is too far away" },
    NoticePhrase { key: "build.too_far", de: "Bauort ist zu weit entfernt", en: "Build site is too far away" },
    NoticePhrase { key: "build.near_building", de: "Zu nah an einem anderen Bau", en: "Too close to another structure" },
    NoticePhrase { key: "build.gas_keep_clear", de: "Platz für den Gasanschluss freihalten", en: "Keep the gas connection area clear" },
    NoticePhrase { key: "build.unstable", de: "Kein tragfähiger Boden am Bauort", en: "No stable ground at the build site" },
    NoticePhrase { key: "build.thaw_foundation", de: "Fundament vollständig bis zum Grund freilegen", en: "Fully uncover the foundation down to the ground" },
    NoticePhrase { key: "build.dry_foundation", de: "Fundament braucht trockenen, ausreichend ebenen Grund", en: "Foundation needs dry, sufficiently level ground" },
    NoticePhrase { key: "build.bad_route", de: "Ungültiger Leitungsverlauf", en: "Invalid pipe route" },
    NoticePhrase { key: "build.shorter_route", de: "Leitung in kürzeren Abschnitten bauen", en: "Build the pipe in shorter sections" },
    NoticePhrase { key: "build.steep_route", de: "Leitungsverlauf über zu steile Stufe", en: "Pipe route crosses a step that is too steep" },
    NoticePhrase { key: "build.outside_home", de: "Freien Bereich außerhalb der Homebase wählen.", en: "Choose a clear area outside the home base." },
    NoticePhrase { key: "build.route_home", de: "Leitung oder Kabel darf nicht durch die Homebase führen.", en: "Pipe or cable cannot pass through the home base." },
    NoticePhrase { key: "build.invalid_direction", de: "Ungültige Baurichtung", en: "Invalid build orientation" },
    NoticePhrase { key: "build.id_exhausted", de: "Keine Gebäudenummer frei", en: "No building ID available" },
    NoticePhrase { key: "build.duplicate", de: "Bau bereits verbucht", en: "Construction already recorded" },
    NoticePhrase { key: "build.no_gas", de: "Kein freies Gasfeld bekannt", en: "No known free gas field" },
    NoticePhrase { key: "build.first_gas", de: "Zuerst einen Gasanschluss bauen", en: "Build a gas connection first" },
    NoticePhrase { key: "build.first_battery", de: "Zuerst einen Speicher bauen", en: "Build a battery bank first" },
    NoticePhrase { key: "build.aim_ground", de: "Auf den Boden zielen", en: "Aim at the ground" },
    NoticePhrase { key: "build.confirm", de: "G · Bauen", en: "G · Build" },
    NoticePhrase { key: "build.cancel", de: "X · Abbrechen", en: "X · Cancel" },
    NoticePhrase { key: "gas.discovered.one", de: "Gasfeld entdeckt", en: "Gas field discovered" },
    NoticePhrase { key: "assign.recall", de: "abberufen", en: "recalled" },
    NoticePhrase { key: "menu.seed_invalid", de: "Seed muss eine vorzeichenlose 64-Bit-Ganzzahl sein.", en: "Seed must be an unsigned 64-bit integer" },
    NoticePhrase { key: "mode.id_empty", de: "Welt-ID ist leer.", en: "World ID is empty." },
    NoticePhrase { key: "mode.profile_size", de: "Regelprofil ist zu groß.", en: "The rules profile is too large." },
    NoticePhrase { key: "mode.volume_required", de: "Kampagnenregeln erfordern ein echtes Volumenprofil.", en: "Campaign rules require a volume-world profile." },
    NoticePhrase { key: "mode.profile_mismatch", de: "Weltprofil passt nicht zu Seed und autoritativen Regelwerten.", en: "World profile does not match the seed and authoritative rules." },
    NoticePhrase { key: "mode.official_version", de: "Offizielles Kampagnenprofil nicht eindeutig versioniert.", en: "Official campaign profile has no unambiguous version." },
    NoticePhrase { key: "mode.official_rules_missing", de: "Offizielle Volumenregeln fehlen.", en: "Official volume rules are missing." },
    NoticePhrase { key: "mode.origin_mismatch", de: "Welt-Herkunft und Eltern-ID widersprechen sich.", en: "World origin and parent ID do not match." },
    NoticePhrase { key: "mode.lock_mismatch", de: "Welt-Erfolgssperre fehlt oder ist widersprüchlich.", en: "Achievement eligibility lock is missing or inconsistent." },
    NoticePhrase { key: "mode.campaign_origin", de: "Kampagne ohne bestätigte originale Kampagnen-Herkunft.", en: "Campaign has no confirmed original campaign identity." },
    NoticePhrase { key: "mode.campaign_profile", de: "Kampagne ohne eingefrorenes Profil.", en: "Campaign has no frozen profile." },
    NoticePhrase { key: "mode.preview_changed", de: "Regeln seit Modusvorschau verändert. Neu bestätigen.", en: "Rules changed after the mode preview. Confirm again." },
    NoticePhrase { key: "mode.explicit_freeplay", de: "Eigene Werte erfordern ausdrücklich eine getrennte Freeplay-Welt.", en: "Custom rules require a separate, explicitly chosen Freeplay world." },
    NoticePhrase { key: "mode.metadata_size", de: "Weltmodus-Metadaten zu groß.", en: "World-mode metadata is too large." },
    NoticePhrase { key: "mode.metadata_version", de: "Unbekannte Weltmodus-Version oder Größe.", en: "Unknown world-mode metadata version or size." },
    NoticePhrase { key: "mode.snapshot_mismatch", de: "Weltmodus-Regelprofil passt nicht zum tatsächlichen Snapshot.", en: "World-mode rules do not match the actual snapshot." },
    NoticePhrase { key: "mode.sandbox_only", de: "Sandbox-Snapshot gehört ausschließlich in markierte Testwelt.", en: "A Sandbox snapshot belongs only in a marked test world." },
    NoticePhrase { key: "mode.rejoin_identity", de: "Rejoin darf Welt-ID, Herkunft, Regeln oder Erfolgssperre nicht austauschen.", en: "Rejoining cannot change world ID, origin, rules or achievement eligibility." },
    NoticePhrase { key: "mode.no_sandbox_export", de: "Sandbox-Welten dürfen nicht in normale Profile abgeleitet werden.", en: "Sandbox worlds cannot be used to create normal profiles." },
    NoticePhrase { key: "mode.campaign_copy", de: "Geänderte Kampagnenregeln nur als getrennte Freeplay-Kopie.", en: "Changed campaign rules require a separate Freeplay copy." },
    NoticePhrase { key: "mode.metadata_duplicate", de: "Weltmodus-Metadaten sind doppelt vorhanden.", en: "Duplicate world-mode metadata." },
    NoticePhrase { key: "mode.frozen_round", de: "Weltmodus ohne eingefrorene Runde.", en: "World mode has no frozen round." },
    NoticePhrase { key: "mode.metadata_unsupported", de: "Weltmodus-Metadaten sind unbekannt oder doppelt.", en: "Unsupported or duplicate world-mode metadata." },
    NoticePhrase { key: "mode.actual_volume", de: "Expliziter Weltmodus benötigt echtes Volumenprofil.", en: "Explicit world mode requires a volume profile." },
 ];

#[derive(Clone, Copy)]
enum ParameterKind { Opaque, Digits, Endpoint, Nested, Scheme, PluralCount }
#[derive(Clone, Copy)]
struct NoticeTemplate {
    key: &'static str,
    de: (&'static str, &'static str),
    en: (&'static str, &'static str),
    kind: ParameterKind,
}
const OWNED_TEMPLATES: &[NoticeTemplate] = &[
    NoticeTemplate { key: "save.saved", de: ("Spielstand gespeichert: ", ""), en: ("Save game written: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.loaded", de: ("Spielstand geladen: ", ""), en: ("Save game loaded: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.dir", de: ("Speicherordner: ", ""), en: ("Save directory: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.file", de: ("Spielstanddatei: ", ""), en: ("Save file: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.read", de: ("Spielstand konnte nicht gelesen werden: ", ""), en: ("Could not read the save: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.worker_start", de: ("Speicher-Worker konnte nicht starten: ", ""), en: ("Could not start the save worker: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.version", de: ("Inkompatible Spielstandversion ", "."), en: ("Incompatible save version ", "."), kind: ParameterKind::Digits },
    NoticeTemplate { key: "save.invalid_round", de: ("Ungültige Rundenwerte: ", ""), en: ("Invalid world rules: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "save.invalid_ice", de: ("Ungültiger Eisstand: ", ""), en: ("Invalid ice state: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.server_start", de: ("Der Koop-Server konnte nicht starten: ", ""), en: ("Could not start the co-op server: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.start", de: ("Die Verbindung konnte nicht starten: ", ""), en: ("Could not start the connection: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.no_code", de: ("Es konnte kein sicherer Einladungscode erzeugt werden: ", ""), en: ("Could not create a secure invite code: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.port_busy", de: ("Port ", " ist bereits belegt. Läuft das Spiel schon?"), en: ("Port ", " is already in use. Is the game already running?"), kind: ParameterKind::Digits },
    NoticeTemplate { key: "net.addr_bad", de: ("Die Adresse „", "“ ist ungültig."), en: ("The address “", "” is invalid."), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.host_missing", de: ("„", "“ wurde nicht gefunden. Stimmt die Adresse?"), en: ("“", "” was not found. Is the address correct?"), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.refused", de: ("Unter ", " nimmt niemand Verbindungen an. Läuft der Host schon?"), en: ("No one is accepting connections at ", ". Is the host running?"), kind: ParameterKind::Endpoint },
    NoticeTemplate { key: "net.unreachable", de: ("", " ist nicht erreichbar."), en: ("", " is unreachable."), kind: ParameterKind::Endpoint },
    NoticeTemplate { key: "net.scheme", de: ("Adressen mit „", "://“ werden nicht unterstützt."), en: ("Addresses using “", "://” are not supported."), kind: ParameterKind::Scheme },
    NoticeTemplate { key: "net.tls_cert", de: ("Die sichere Verbindung wurde abgelehnt, etwa wegen eines ungültigen Zertifikats: ", ""), en: ("Secure connection rejected, for example due to an invalid certificate: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.tls", de: ("Die sichere Verbindung ist fehlgeschlagen: ", ""), en: ("Secure connection failed: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.proxy", de: ("Der Tunnel ist erreichbar, der Host dahinter nicht (HTTP ", "). Läuft das Spiel beim Host noch?"), en: ("The tunnel is reachable, but the host behind it is not (HTTP ", "). Is the host still running?"), kind: ParameterKind::Digits },
    NoticeTemplate { key: "net.no_host", de: ("Unter dieser Adresse läuft kein Eisplanet-Host (HTTP ", ")."), en: ("No Eisplanet host is running at this address (HTTP ", ")."), kind: ParameterKind::Digits },
    NoticeTemplate { key: "net.unknown_transport", de: ("Die Verbindung ist gestört: ", ""), en: ("Connection error: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.timeout_seconds", de: ("Die Gegenseite antwortet seit ", " Sekunden nicht."), en: ("No response from the other player for ", " seconds."), kind: ParameterKind::Digits },
    NoticeTemplate { key: "net.bad_message_details", de: ("Unverständliche Nachricht (", "). Haben beide dieselbe Version des Spiels?"), en: ("Invalid message (", "). Are both players using the same game version?"), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.peer_left", de: ("Mitspieler getrennt: ", ""), en: ("Partner disconnected: ", ""), kind: ParameterKind::Nested },
    NoticeTemplate { key: "net.volume_sync", de: ("Volumen-Synchronisation: ", ""), en: ("Volume synchronization: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.volume_sync_failed", de: ("Volumensynchronisation fehlgeschlagen: ", ""), en: ("Volume synchronization failed: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "net.rules", de: ("Ungültige Rundenwerte des Hosts: ", ""), en: ("Invalid host world rules: ", ""), kind: ParameterKind::Opaque },
    NoticeTemplate { key: "gas.discovered.many", de: ("", " Gasfelder entdeckt"), en: ("", " gas fields discovered"), kind: ParameterKind::PluralCount },
    NoticeTemplate { key: "assign.field", de: ("Auftrag für Feld ", ""), en: ("Assignment for field ", ""), kind: ParameterKind::Digits },
 ];

fn digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit())
}
impl ParameterKind {
    fn accepts(self, value: &str) -> bool {
        !value.is_empty() && match self {
            Self::Opaque | Self::Nested => true,
            Self::Digits => digits(value),
            Self::PluralCount => digits(value) && value.parse::<u32>().is_ok_and(|n|n >= 2),
            Self::Endpoint => value.rsplit_once(':').is_some_and(|(host, port)| {
                !host.is_empty() && !host.chars().any(char::is_whitespace)
                    && digits(port) && port.parse::<u16>().is_ok()
            }),
            Self::Scheme => value.bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)),
        }
    }
}
/// A recognized producer's message has a stable key and an optional borrowed
/// payload. Raw paths, codes, endpoints, diagnostics and numeric identifiers
/// are presentation data, never rewritten or stored back into game state.
enum OwnedNotice<'a> {
    Exact(&'static NoticePhrase),
    Template(&'static NoticeTemplate, &'a str),
    Protocol { remote: &'a str, local: &'a str },
    PortError { port: &'a str, reason: &'a str },
}
impl<'a> OwnedNotice<'a> {
    fn parse(value: &'a str) -> Option<Self> {
        // A handful of newly integrated producers still emit technical
        // English source keys. Recognize the entire exact source string;
        // never infer meaning from a substring of an arbitrary reason.
        let source_key = match value {
            "native world mode start requires main menu" => Some("net.mode_needs_menu"),
            "no validated host plan" => Some("net.plan_missing"),
            "stale host mode selection" => Some("net.plan_stale"),
            "mode slot requires confirmed mode record" => Some("save.mode_required"),
            "cannot write a different world into a named mode slot" => Some("save.foreign_slot"),
            "expedition profile may not be changed or discarded in existing world slot" => Some("save.exp_profile"),
            "world mode/identity mismatch: save to its own world slot" => Some("save.slot_mismatch"),
            "named mode slot has no verified mode identity" => Some("save.unverified_slot"),
            "world slot filename and validated mode identity differ" => Some("save.file_mismatch"),
            "duplicate world mode metadata" => Some("mode.metadata_duplicate"),
            "world mode without actual frozen round" => Some("mode.frozen_round"),
            "unsupported or duplicate world mode metadata" => Some("mode.metadata_unsupported"),
            "explicit world mode requires actual volume profile" => Some("mode.actual_volume"),
            _ => None,
        };
        if let Some(p) = OWNED_PHRASES.iter().find(|p| value == p.de || value == p.en || source_key==Some(p.key)) {
            return Some(Self::Exact(p));
        }
        for (prefix, separator, suffix) in [
            ("Die Spielversionen passen nicht zusammen (Protokoll ", ", hier ", "). Bitte bei beiden dieselbe Version starten."),
            ("Game versions do not match (protocol ", ", local ", "). Start the same version on both computers."),
        ] {
            if let Some((remote, local)) = value.strip_prefix(prefix).and_then(|v| v.strip_suffix(suffix)).and_then(|v| v.split_once(separator)) {
                if digits(remote) && digits(local) { return Some(Self::Protocol { remote, local }); }
            }
        }
        for (prefix, separator) in [("Port ", " lässt sich nicht öffnen: "), ("Could not open port ", ": ")] {
            if let Some((port, reason)) = value.strip_prefix(prefix).and_then(|v| v.split_once(separator)) {
                if digits(port) && port.parse::<u16>().is_ok() && !reason.is_empty() {
                    return Some(Self::PortError { port, reason });
                }
            }
        }
        for p in OWNED_TEMPLATES {
            for (prefix,suffix) in [p.de,p.en] {
                if let Some(payload) = value.strip_prefix(prefix).and_then(|v|v.strip_suffix(suffix)).filter(|v|p.kind.accepts(v)) {
                    return Some(Self::Template(p,payload));
                }
            }
        }
        None
    }
    fn key(&self) -> &'static str {
        match self { Self::Exact(p)=>p.key, Self::Template(p,_)=>p.key, Self::Protocol{..}=>"net.protocol_mismatch", Self::PortError{..}=>"net.port_error" }
    }
    fn render(self, lang: LocalLanguage, depth: u8) -> String {
        match self {
            Self::Exact(p)=> lang.text(p.de,p.en).into(),
            Self::Template(p,value)=> {
                let (prefix,suffix)=match lang { LocalLanguage::De=>p.de, LocalLanguage::En=>p.en };
                if matches!(p.kind,ParameterKind::Nested) {format!("{prefix}{}{suffix}",legacy_notice_inner(lang,value,depth+1))} else {format!("{prefix}{value}{suffix}")}
            }
            Self::Protocol { remote, local } => localized!(lang,"Die Spielversionen passen nicht zusammen (Protokoll {remote}, hier {local}). Bitte bei beiden dieselbe Version starten.","Game versions do not match (protocol {remote}, local {local}). Start the same version on both computers."),
            Self::PortError { port, reason } => localized!(lang,"Port {port} lässt sich nicht öffnen: {reason}","Could not open port {port}: {reason}"),
        }
    }
}
/// Expose a recognized stable identity without exposing or logging payloads.
/// Unknown host notices and unrelated user text have no inferred identity.
pub fn known_notice_key(value: &str) -> Option<&'static str> { OwnedNotice::parse(value).map(|p|p.key()) }

/// Only established game-generated messages at UI boundaries. An unknown
/// host notice remains verbatim (the payload may carry a required error code).
pub fn legacy_notice(lang: LocalLanguage, notice: &str) -> String {
    legacy_notice_inner(lang,notice,0)
}
fn legacy_notice_inner(lang: LocalLanguage, notice: &str, depth:u8) -> String {
    // Legacy envelopes can contain an untrusted host reason. Limit recursive
    // recognition instead of treating arbitrary deeply nested strings as grammar.
    if notice.is_empty() || depth >= 8 { return notice.to_owned(); }
    if let Some(known)=OwnedNotice::parse(notice){return known.render(lang,depth);}
    if let Some(label)=notice.strip_prefix("Schwebearbeit bestätigt: ").and_then(|s|s.strip_suffix(" direkt abgetragen")) {
        if let Some(id)=MaterialId::ALL.into_iter().find(|id|crate::ui::status_icons::for_material_key(id.key()).is_some_and(|icon|icon.label()==label)){
            return if lang==LocalLanguage::De{notice.to_owned()}else{format!("Hover work confirmed: {} directly removed",material(lang,id))};
        }
    }
    if lang == LocalLanguage::De { return notice.to_owned(); }
    if let Some(label) = equipment_display(notice) {
        return label;
    }
    if let Some((title, reason)) = notice.split_once(": ") {
        if let Some(title) = equipment_display(title) {
            return format!("{title}: {}", legacy_notice_inner(lang, reason,depth+1));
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
        "Werkbank im Hangar · Ausgang: Rampe" => "Workbench in hangar · Exit: ramp",
        "Rampe hinunter. Auf Eis zielen und linke Maustaste halten." => "Go down the ramp. Aim at ice and hold left mouse.",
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
            let tail = legacy_notice_inner(lang, tail,depth+1);
            return format!(
                "{en}{tail}{}",
                if waiting { " · waiting for host" } else { "" }
            );
        }
    }
    notice.to_owned()
}

/// A short scalar emitted by a known HUD producer, with no thousands
/// separator or surrounding ID/code text. Avoiding generic punctuation swaps
/// is important for endpoint/price distinctions.
fn decimal_literal(lang:LocalLanguage, value:&str)->Option<String>{
    let (a,b)=value.split_once(['.',',']).map_or((value,None),|(a,b)|(a,Some(b)));
    if !digits(a)||b.is_some_and(|b|!digits(b)){return None;}
    Some(match b{Some(tail)=>format!("{a}{}{tail}",lang.text(",",".")),None=>a.into()})
}
fn build_title(lang:LocalLanguage,value:&str)->Option<String>{
    let mut parts=value.split(" · ");let base=parts.next()?;
    let key=match base{"Gasanschluss"=>"gasanschluss","Pipeline"=>"pipeline","Speicher"=>"speicher","Solarzelle"=>"solarzelle",_=>return None};
    let mut out=if lang==LocalLanguage::De{base.into()}else{equipment(lang,key)};
    for part in parts{
        let (prefix,n)=if let Some(n)=part.strip_prefix("Preis "){(lang.text("Preis ","Price "),n)}else if let Some(n)=part.strip_prefix("Länge "){(lang.text("Länge ","Length "),n)}else if let Some(n)=part.strip_prefix("Kabel "){
            let (a,b)=n.strip_suffix(" m")?.split_once(" von ")?;
            out.push_str(&format!(" · {}{} {} {} m",lang.text("Kabel ","Cable "),decimal_literal(lang,a)?,lang.text("von","of"),decimal_literal(lang,b)?));continue;
        }else{return None;};
        let (num,unit)=if let Some(n)=n.strip_suffix(" pro m"){(n,lang.text(" pro m"," per m"))}else if let Some(n)=n.strip_suffix(" m"){(n," m")}else{(n,"")};
        out.push_str(&format!(" · {prefix}{}{unit}",decimal_literal(lang,num)?));
    }
    Some(out)
}
fn solar_number(lang:LocalLanguage,text:&str)->Option<String>{
    let (stored,rest)=text.strip_prefix("Speicher · ")?.split_once(" / ")?;
    Some(format!("Speicher · {} / {rest}",decimal_literal(lang,stored)?))
}

/// These legacy HudLines keys are fixed in the gameplay modules. Translation
/// is intentionally scoped to the corresponding generated hints and their
/// known words. No clipboard, player-entered text, raw error or invite path.
pub fn hint(lang: LocalLanguage, key: &str, value: &str, arrows: bool) -> String {
    if key=="bau_1" && let Some(title)=build_title(lang,value){return title;}
    let mut text = if key=="strom" {solar_number(lang,value).unwrap_or_else(||legacy_notice(lang,value))}else{legacy_notice(lang,value)};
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
            "jetpack" => &[("Regeneriert am Boden","Recharging on the ground"),("Leer · landen","Empty · land"),("Leertaste halten","Hold Space"),("Schub","Thrust")],
            "transport" => &[
                ("G-Klasse:","Off-roader:"),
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
    fn e120_known_transport_errors_and_raw_parameters_remain_exact() {
        use LocalLanguage::{De,En};
        let actual=crate::net::transport::checked_code("bad!").unwrap_err();
        assert_eq!(known_notice_key(&actual),Some("net.invite_format"));
        assert_eq!(legacy_notice(En,&actual),"The invite code has 8 characters (not 0/O, 1/I/L).");
        assert_eq!(legacy_notice(De,&actual),actual);
        let actual=crate::net::transport::checked_address("ftp://example.invalid").unwrap_err();
        assert_eq!(known_notice_key(&actual),Some("net.scheme"));
        assert_eq!(legacy_notice(En,&actual),"Addresses using “ftp://” are not supported.");
        let path=r"C:\Games\Kauf bestätigt\slot-AB12.345.eis";
        let source=format!("Spielstand gespeichert: {path}");
        let en=legacy_notice(En,&source);
        assert_eq!(known_notice_key(&source),Some("save.saved"));
        assert_eq!(en,format!("Save game written: {path}"));
        assert_eq!(legacy_notice(De,&en),source);
        let endpoint="[2001:db8::1]:0043";
        let raw=format!("Unter {endpoint} nimmt niemand Verbindungen an. Läuft der Host schon?");
        let en=legacy_notice(En,&raw);
        assert_eq!(en,format!("No one is accepting connections at {endpoint}. Is the host running?"));
        assert_eq!(legacy_notice(De,&en),raw);
        let raw="Die Spielversionen passen nicht zusammen (Protokoll 0042, hier 5). Bitte bei beiden dieselbe Version starten.";
        assert_eq!(known_notice_key(raw),Some("net.protocol_mismatch"));
        let en=legacy_notice(En,raw);
        assert_eq!(en,"Game versions do not match (protocol 0042, local 5). Start the same version on both computers.");
        assert_eq!(legacy_notice(De,&en),raw);
        let raw="Port 00123 lässt sich nicht öffnen: opaque-DE: Einladung A1B2-C3D4";
        assert_eq!(legacy_notice(En,raw),"Could not open port 00123: opaque-DE: Einladung A1B2-C3D4");
        assert_eq!(legacy_notice(En,"Inkompatible Spielstandversion 0006."),"Incompatible save version 0006.");
        assert_eq!(legacy_notice(De,"stale host mode selection"),"Die Host-Weltauswahl ist nicht mehr aktuell.");
        assert_eq!(legacy_notice(En,"stale host mode selection"),"Host world selection is outdated.");
        // Invitations, foreign diagnostics, unknown values and delimiter-like
        // private payloads must not be reinterpreted as localized numbers.
        for raw in ["A1B2-C3D4","ABCDEF23 / Port 0.1,2","opaque unknown: Nicht genug Geld","far away ist nicht erreichbar.","Netz Protokoll !0042", "1 Gasfelder entdeckt"] {
            assert_eq!(known_notice_key(raw),None, "{raw}");
            assert_eq!(legacy_notice(De,raw),raw);
            assert_eq!(legacy_notice(En,raw),raw);
        }
        let nested="Mitspieler getrennt: Der Einladungscode ist abgelaufen. Der Host muss einen neuen erstellen.";
        assert_eq!(legacy_notice(En,nested),"Partner disconnected: The invite code has expired. The host must create a new one.");
        let deep=format!("{}A1B2-C3D4","Mitspieler getrennt: ".repeat(20));
        let rendered=legacy_notice(En,&deep);
        assert_eq!(rendered.matches("Partner disconnected: ").count(),8);
        assert!(rendered.ends_with("A1B2-C3D4"));
        assert_eq!(legacy_notice(En,"Gasfeld entdeckt"),"Gas field discovered");
        assert_eq!(legacy_notice(En,"4 Gasfelder entdeckt"),"4 gas fields discovered");
    }

    #[test]
    fn e120_stable_notice_keys_unique_and_known_hint_numbers_localized() {
        use LocalLanguage::{De,En};
        let mut keys=std::collections::BTreeSet::new();
        for key in OWNED_PHRASES.iter().map(|p|p.key).chain(OWNED_TEMPLATES.iter().map(|p|p.key)) {assert!(keys.insert(key),"duplicate identity {key}");}
        assert_eq!(hint(En,"bau_1","Speicher · Preis 900",false),"Battery bank · Price 900");
        assert_eq!(hint(De,"bau_1","Pipeline · Preis 12.5 pro m · Länge 27 m",false),"Pipeline · Preis 12,5 pro m · Länge 27 m");
        assert_eq!(hint(En,"bau_1","Pipeline · Preis 12.5 pro m · Länge 27 m",false),"Pipeline · Price 12.5 per m · Length 27 m");
        assert_eq!(hint(En,"bau_1","Solarzelle · Preis 320 · Kabel 3 von 20 m",false),"Solar panel · Price 320 · Cable 3 of 20 m");
        assert_eq!(hint(En,"bau_2","Fundament braucht trockenen, ausreichend ebenen Grund",false),"Foundation needs dry, sufficiently level ground");
        assert_eq!(hint(En,"bau_3","X · Abbrechen",false),"X · Cancel");
        assert_eq!(hint(En,"strom","Speicher · 15,2 / 90 kWh · 2 Solarzellen · 8 kW",false),"Battery bank · 15.2 / 90 kWh · 2 Solar panels · 8 kW");
        assert_eq!(hint(De,"strom","Speicher · 15,2 / 90 kWh · 2 Solarzellen · 8 kW",false),"Speicher · 15,2 / 90 kWh · 2 Solarzellen · 8 kW");
        let unknown="Speicher · Preis ABC-123,45";
        assert_eq!(hint(En,"bau_1",unknown,false),unknown);
        assert_eq!(decimal(De,1.25,2),"1,25");
        assert_eq!(decimal(En,1.25,2),"1.25");
    }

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
