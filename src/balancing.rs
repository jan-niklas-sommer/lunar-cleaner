//! Alle Spielwerte aus `assets/balancing.toml`. Der Host gibt sie der Runde vor.

pub mod freeplay;
pub mod campaign;
pub mod catalog;
pub mod strata;
#[path = "forest_planet/fleet_profiles.rs"]
pub mod fleet_profiles;
#[path = "forest_planet/global_story_settings.rs"]
pub mod global_story_settings;
#[path = "forest_planet/global_swim_settings.rs"]
pub mod global_swim_settings;
#[path = "forest_planet/ice_shell/settings.rs"]
pub mod ice_shell_settings;
#[path = "forest_planet/ambient_life/settings.rs"]
pub mod life_settings;

use crate::{game::home_base::HomeBaseSettings, planet::grid::PlanetGrid};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

pub const PATH: &str = "assets/balancing.toml";

/// Nur für die Migration eines Spielstands vor E32; neue Werte stehen in der TOML.
pub const LEGACY_STRIKE_INTERVAL_S: f64 = 0.25;

const REQUIRED_TOOLS: [&str; 14] = [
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
];
const REQUIRED_PROJECTILES: [&str; 3] = ["lava", "plasma", "plasmaball"];
const VEHICLES: [&str; 5] = ["g_klasse", "cessna", "unimog", "hovercraft", "raumschiff"];

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    pub strassenantrieb: BTreeMap<String, RoadSettings>,
    pub jetpack: JetpackSettings,
    #[serde(default)]
    pub homebase: HomeBaseSettings,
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
    pub sprung_hoehe_m: f64,
    pub schwerkraft_m_pro_s2: f64,
    pub sprung_puffer_s: f64,
    pub boden_beschleunigung_m_pro_s2: f64,
    pub boden_bremse_m_pro_s2: f64,
    pub luft_beschleunigung_m_pro_s2: f64,
    pub schrittweite_m: f64,
    pub sprint_schrittweite_m: f64,
    /// Höchster Abstand zum Einsteigen, Tanken und Laden
    pub interaktion_m: f64,
}

/// Rein fiktive Spielwerte für kurze Ortswechsel, keine realen Flugdaten.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JetpackSettings {
    pub preis: f64,
    pub reserve_s: f64,
    /// Sekunden verfügbare Schubreserve je Sekunde Kontakt zum Boden.
    pub regeneration_s_pro_s: f64,
    pub zuendverzoegerung_s: f64,
    pub schub_m_pro_s2: f64,
    pub max_steigrate_m_pro_s: f64,
    pub lufttempo_m_pro_s: f64,
    pub luft_beschleunigung_m_pro_s2: f64,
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

/// Fahrzeugbezogene Antriebskurve für rein simulierte Straßenfahrzeuge.
/// Referenztempo: Nenngeschwindigkeit der Achsübersetzung; Ausbaustufen skalieren sie.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadSettings {
    pub masse_kg: f64,
    pub rad_radius_m: f64,
    pub gaenge: [f64; 6],
    pub achse: f64,
    pub referenztempo_m_pro_s: f64,
    pub rueckwaerts: f64,
    pub wirkungsgrad: f64,
    pub drehmoment_rpm: [f64; 4],
    pub drehmoment_nm: [f64; 4],
    pub rollkoeffizient: f64,
    pub luftwiderstand_n_pro_mps2: f64,
    pub zugkraft_limit_m_pro_s2: f64,
    pub brems_m_pro_s2: f64,
    pub motorbremse_m_pro_s2: f64,
    pub leerlauf_rpm: f64,
    pub max_rpm: f64,
    pub hochschalten_rpm: f64,
    pub runterschalten_rpm: f64,
    pub schaltpause_s: f64,
    pub gang_halten_s: f64,
    pub kickdown_last: f64,
    pub rpm_reaktion_s: f64,
    pub rueckwaerts_max_m_pro_s: f64,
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
    /// Für den Programmstart: meldet Fehler verständlich und beendet das Spiel.
    pub fn load() -> Self {
        Self::try_load().unwrap_or_else(|e| {
            eprintln!("\nEisplanet kann nicht starten.\n{e}\n");
            std::process::exit(1)
        })
    }

    /// Liest die Datei neu ein, etwa vor einer neuen Runde.
    pub fn try_load() -> Result<Self, String> {
        Self::load_bundle(Path::new(PATH)).map(|(values, _)| values)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_with_strata(text).map(|(values, _)| values)
    }

    /// The depth profile is a separate, optional TOML section: no positional
    /// Postcard field is added to Balancing in E93. Old config files remain
    /// surface-mode only. New rounds must explicitly freeze a profile.
    pub fn load_bundle(
        path: impl AsRef<Path>,
    ) -> Result<(Self, Option<strata::StrataSettings>), String> {
        Self::load_campaign_bundle(path).map(|b| (b.values, b.strata))
    }
    /// Same canonical file boundary, including the optional typed campaign.
    /// Only a new host campaign should select a different local profile.
    pub fn load_campaign_bundle(
        path: impl AsRef<Path>,
    ) -> Result<campaign::CampaignBundle, String> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|e| {
            format!(
                "{} konnte nicht gelesen werden (Start im Projektordner?): {e}",
                path.display()
            )
        })?;
        Self::parse_campaign_bundle(&text)
            .map_err(|e| format!("Fehler in {}:\n{e}", path.display()))
    }
    pub fn parse_with_strata(text: &str) -> Result<(Self, Option<strata::StrataSettings>), String> {
        Self::parse_campaign_bundle(text).map(|b| (b.values, b.strata))
    }
    pub fn parse_campaign_bundle(text: &str) -> Result<campaign::CampaignBundle, String> {
        // Only the TOML boundary knows this wrapper. Balancing's legacy
        // serialization and validation on received/loaded DTOs stay exact.
        #[derive(Deserialize)]
        struct Bundle {
            #[serde(rename = "eisschichten", default)]
            strata: Option<strata::StrataSettings>,
            #[serde(rename = "kampagne", default)]
            campaign: Option<campaign::CampaignSettings>,
            #[serde(default)]
            expedition: Option<campaign::ExpeditionSettings>,
            // Versioned at the TOML boundary. Do not change positional save or wire fields.
            #[serde(default)]
            waldflotte: Option<fleet_profiles::FleetProfiles>,
            // Legacy files may omit the separate visual-story profile. The
            // native forest entry requires it, while old positional DTOs stay exact.
            #[serde(default)]
            waldgeschichte: Option<global_story_settings::StoryProfile>,
            #[serde(default)]
            schwimmen: Option<global_swim_settings::SwimProfile>,
            // Graphics only. Old TOML and positional save/network data stay valid.
            #[serde(default)]
            eishaut: Option<ice_shell_settings::IceSettings>,
            // Presentation only (E330). Read by its own typed loader; checked here
            // so a broken section names its key at the first load as well.
            #[serde(default)]
            waldleben: Option<life_settings::LifeSettings>,
            #[serde(flatten)]
            legacy: toml::Table,
        }
        let bundle: Bundle = toml::from_str(text).map_err(|e| e.to_string())?;
        let values: Self = bundle.legacy.try_into().map_err(|e| e.to_string())?;
        values.validate()?;
        if let Some(settings) = &bundle.strata {
            settings.validate()?;
            settings.validate_homebase(&values.homebase)?;
            settings.validate_catalog(&values)?;
        }
        if let Some(settings) = &bundle.campaign {
            settings.validate()?;
        }
        if let Some(settings) = &bundle.expedition {
            settings.validate(f64::from(values.welt.radius_m))?;
        }
        if let Some(settings) = &bundle.waldflotte {
            settings.validate()?;
        }
        if let Some(settings) = &bundle.waldgeschichte {
            settings.validate()?;
        }
        if let Some(settings) = &bundle.schwimmen {
            settings.validate()?;
        }
        if let Some(settings) = &bundle.eishaut {
            settings.validate()?;
        }
        if let Some(settings) = &bundle.waldleben {
            settings.validate()?;
        }
        Ok(campaign::CampaignBundle {
            values,
            strata: bundle.strata,
            campaign: bundle.campaign,
            expedition: bundle.expedition,
        })
    }

    /// Sammelt alle Fehler, einen je Zeile, jeweils mit Schlüsselpfad.
    pub fn validate(&self) -> Result<(), String> {
        let mut check = Check::default();
        self.check_world(&mut check);
        self.check_tools(&mut check);
        self.check_vehicles(&mut check);
        self.check_road(&mut check);
        self.check_supply(&mut check);
        self.check_automation(&mut check);
        self.check_jetpack(&mut check);
        if let Err(reason) = self.homebase.validate() {
            check.0.push(reason);
        }
        if check.0.is_empty() {
            Ok(())
        } else {
            Err(check.0.join("\n"))
        }
    }

    fn check_jetpack(&self, check: &mut Check) {
        let j = &self.jetpack;
        for (key, value) in [
            ("preis", j.preis),
            ("reserve_s", j.reserve_s),
            ("regeneration_s_pro_s", j.regeneration_s_pro_s),
            ("zuendverzoegerung_s", j.zuendverzoegerung_s),
            ("schub_m_pro_s2", j.schub_m_pro_s2),
            ("max_steigrate_m_pro_s", j.max_steigrate_m_pro_s),
            ("lufttempo_m_pro_s", j.lufttempo_m_pro_s),
            (
                "luft_beschleunigung_m_pro_s2",
                j.luft_beschleunigung_m_pro_s2,
            ),
        ] {
            check.positive(format!("jetpack.{key}"), value);
        }
        if j.schub_m_pro_s2 <= self.bewegung.schwerkraft_m_pro_s2 {
            check.fail(
                "jetpack.schub_m_pro_s2",
                "muss die Spielschwerkraft übersteigen",
            );
        }
        if j.zuendverzoegerung_s
            >= 2.0
                * (2.0 * self.bewegung.sprung_hoehe_m / self.bewegung.schwerkraft_m_pro_s2).sqrt()
        {
            check.fail(
                "jetpack.zuendverzoegerung_s",
                "muss innerhalb eines normalen Sprungs liegen",
            );
        }
        if j.lufttempo_m_pro_s < self.bewegung.gehtempo_m_pro_s {
            check.fail(
                "jetpack.lufttempo_m_pro_s",
                "mindestens gewöhnliches Gehtempo",
            );
        }
    }

    fn check_world(&self, check: &mut Check) {
        let w = &self.welt;
        let radius = w.radius_m as f64;
        let radius_ok = check.positive("welt.radius_m", radius);
        let target_ok = check.positive("welt.hex_ziel_m2", w.hex_ziel_m2);
        if radius_ok
            && target_ok
            && let Err(error) = PlanetGrid::checked_field_count(radius, w.hex_ziel_m2)
        {
            check.fail("welt.hex_ziel_m2", error);
        }
        if !(w.abschluss_prozent > 0.0 && w.abschluss_prozent <= 100.0) {
            check.fail(
                "welt.abschluss_prozent",
                "muss über 0 und höchstens 100 sein",
            );
        }
        if !(0.0..=1.0).contains(&w.gasfeld_chance_pro_hex) {
            check.fail(
                "welt.gasfeld_chance_pro_hex",
                "muss zwischen 0 und 1 liegen",
            );
        }

        let e = &self.wirtschaft;
        check.positive("wirtschaft.startgeld", e.startgeld);
        check.positive("wirtschaft.geld_pro_m2", e.geld_pro_m2);
        check.not_negative("wirtschaft.bonus_grundwert", e.bonus_grundwert);
        check.not_negative("wirtschaft.bonus_anstieg", e.bonus_anstieg);
        if let Some(breath) = self.werkzeuge.get("atem")
            && e.startgeld < breath.preis
        {
            check.fail(
                "wirtschaft.startgeld",
                format!("reicht nicht für werkzeuge.atem.preis ({})", breath.preis),
            );
        }

        let m = &self.bewegung;
        check.positive("bewegung.gehtempo_m_pro_s", m.gehtempo_m_pro_s);
        check.positive("bewegung.sprinttempo_m_pro_s", m.sprinttempo_m_pro_s);
        check.positive("bewegung.augenhoehe_m", m.augenhoehe_m);
        check.positive("bewegung.interaktion_m", m.interaktion_m);
        for (key, value) in [
            ("bewegung.sprung_hoehe_m", m.sprung_hoehe_m),
            ("bewegung.schwerkraft_m_pro_s2", m.schwerkraft_m_pro_s2),
            ("bewegung.sprung_puffer_s", m.sprung_puffer_s),
            (
                "bewegung.boden_beschleunigung_m_pro_s2",
                m.boden_beschleunigung_m_pro_s2,
            ),
            ("bewegung.boden_bremse_m_pro_s2", m.boden_bremse_m_pro_s2),
            (
                "bewegung.luft_beschleunigung_m_pro_s2",
                m.luft_beschleunigung_m_pro_s2,
            ),
            ("bewegung.schrittweite_m", m.schrittweite_m),
            ("bewegung.sprint_schrittweite_m", m.sprint_schrittweite_m),
        ] {
            check.positive(key, value);
        }
        if m.sprung_puffer_s > 0.5 {
            check.fail(
                "bewegung.sprung_puffer_s",
                "muss höchstens 0,5 Sekunden betragen",
            );
        }
        if m.sprinttempo_m_pro_s < m.gehtempo_m_pro_s {
            check.fail(
                "bewegung.sprinttempo_m_pro_s",
                "darf nicht kleiner als gehtempo_m_pro_s sein",
            );
        }
    }

    fn check_tools(&self, check: &mut Check) {
        for key in REQUIRED_TOOLS {
            if !self.werkzeuge.contains_key(key) {
                check.fail(format!("werkzeuge.{key}"), "fehlt");
            }
        }
        for key in REQUIRED_PROJECTILES {
            if !self.projektile.contains_key(key) {
                check.fail(format!("projektile.{key}"), "fehlt");
            }
        }
        for (key, tool) in &self.werkzeuge {
            let path = |field: &str| format!("werkzeuge.{key}.{field}");
            check.positive(path("preis"), tool.preis);
            check.positive(path("reichweite_m"), tool.reichweite_m);
            for (field, value) in [
                ("m2_pro_s", tool.m2_pro_s),
                ("breite_m", tool.breite_m),
                ("intervall_s", tool.intervall_s),
            ] {
                if let Some(value) = value {
                    check.positive(path(field), value);
                }
            }
            match (&tool.projektil, tool.m2_pro_s) {
                (Some(_), Some(_)) => check.fail(
                    path("m2_pro_s"),
                    "nicht zusammen mit projektil verwenden, die Leistung folgt aus dem Projektil",
                ),
                (None, None) => {
                    check.fail(path("m2_pro_s"), "fehlt (oder projektil und intervall_s)");
                }
                (Some(projectile), None) => {
                    if !self.projektile.contains_key(projectile) {
                        check.fail(
                            path("projektil"),
                            format!("unbekanntes Projektil \"{projectile}\""),
                        );
                    }
                    if tool.intervall_s.is_none() {
                        check.fail(path("intervall_s"), "fehlt");
                    }
                    if tool.breite_m.is_some() {
                        check.fail(
                            path("breite_m"),
                            "bei Projektilen ohne Wirkung, bitte entfernen",
                        );
                    }
                }
                (None, Some(_)) if matches!(key.as_str(), "atem" | "feuerstock") => {
                    if tool.intervall_s.is_none() {
                        check.fail(path("intervall_s"), "fehlt");
                    }
                    if key == "feuerstock" {
                        if tool.breite_m.is_none() {
                            check.fail(path("breite_m"), "fehlt");
                        }
                        if tool
                            .intervall_s
                            .is_some_and(|s| s < 1.0 / crate::session::TICK_HZ)
                        {
                            check.fail(path("intervall_s"), "mindestens ein Simulationstick");
                        }
                    }
                }
                (None, Some(_)) => {
                    if tool.breite_m.is_none() {
                        check.fail(path("breite_m"), "fehlt");
                    }
                    if tool.intervall_s.is_some() {
                        check.fail(
                            path("intervall_s"),
                            "bei Dauerwerkzeugen ohne Wirkung, bitte entfernen",
                        );
                    }
                }
            }
        }
        for (key, projectile) in &self.projektile {
            check.positive(
                format!("projektile.{key}.flaeche_m2"),
                projectile.flaeche_m2,
            );
            check.positive(
                format!("projektile.{key}.tempo_m_pro_s"),
                projectile.tempo_m_pro_s,
            );
        }
    }

    fn check_vehicles(&self, check: &mut Check) {
        for (field, shares) in [
            ("breite_preisanteil", &self.upgrades.breite_preisanteil),
            ("tempo_preisanteil", &self.upgrades.tempo_preisanteil),
        ] {
            for (i, share) in shares.iter().enumerate() {
                check.positive(format!("upgrades.{field}[{i}]"), *share);
            }
        }
        for key in VEHICLES {
            if !self.fahrzeuge.contains_key(key) {
                check.fail(format!("fahrzeuge.{key}"), "fehlt");
            }
        }
        for (key, vehicle) in &self.fahrzeuge {
            if !VEHICLES.contains(&key.as_str()) {
                check.fail(format!("fahrzeuge.{key}"), "unbekanntes Fahrzeug");
                continue;
            }
            let path = |field: &str| format!("fahrzeuge.{key}.{field}");
            check.positive(path("preis"), vehicle.preis);
            check.stages(&path("tempo_m_pro_s"), &vehicle.tempo_m_pro_s, false);
            let transport = matches!(key.as_str(), "g_klasse" | "cessna");
            check.stages(&path("breite_m"), &vehicle.breite_m, transport);

            let gas = matches!(key.as_str(), "unimog" | "hovercraft");
            let plasma = key == "raumschiff";
            for (field, value, needed) in [
                ("tank_l", vehicle.tank_l, gas),
                ("gas_l_pro_s", vehicle.gas_l_pro_s, gas),
                ("akku_kwh", vehicle.akku_kwh, plasma),
                ("verbrauch_kw", vehicle.verbrauch_kw, plasma),
                ("flugtempo_m_pro_s", vehicle.flugtempo_m_pro_s, plasma),
                (
                    "flughoehe_m",
                    vehicle.flughoehe_m,
                    plasma || key == "cessna",
                ),
            ] {
                match value {
                    Some(value) if needed => {
                        check.positive(path(field), value);
                    }
                    Some(_) => check.fail(path(field), "passt nicht zu diesem Fahrzeug"),
                    None if needed => check.fail(path(field), "fehlt"),
                    None => {}
                }
            }
        }
    }

    fn check_road(&self, check: &mut Check) {
        for key in ["g_klasse", "unimog"] {
            if !self.strassenantrieb.contains_key(key) {
                check.fail(format!("strassenantrieb.{key}"), "fehlt");
            }
        }
        for (key, r) in &self.strassenantrieb {
            if !matches!(key.as_str(), "g_klasse" | "unimog") {
                check.fail(
                    format!("strassenantrieb.{key}"),
                    "nur Straßenfahrzeuge haben ein Getriebe",
                );
                continue;
            }
            let path = |field: &str| format!("strassenantrieb.{key}.{field}");
            for (name, value) in [
                ("masse_kg", r.masse_kg),
                ("rad_radius_m", r.rad_radius_m),
                ("achse", r.achse),
                ("referenztempo_m_pro_s", r.referenztempo_m_pro_s),
                ("rueckwaerts", r.rueckwaerts),
                ("wirkungsgrad", r.wirkungsgrad),
                ("zugkraft_limit_m_pro_s2", r.zugkraft_limit_m_pro_s2),
                ("brems_m_pro_s2", r.brems_m_pro_s2),
                ("leerlauf_rpm", r.leerlauf_rpm),
                ("max_rpm", r.max_rpm),
                ("hochschalten_rpm", r.hochschalten_rpm),
                ("runterschalten_rpm", r.runterschalten_rpm),
                ("schaltpause_s", r.schaltpause_s),
                ("gang_halten_s", r.gang_halten_s),
                ("kickdown_last", r.kickdown_last),
                ("rpm_reaktion_s", r.rpm_reaktion_s),
                ("rueckwaerts_max_m_pro_s", r.rueckwaerts_max_m_pro_s),
            ] {
                check.positive(path(name), value);
            }
            for (name, value) in [
                ("rollkoeffizient", r.rollkoeffizient),
                ("luftwiderstand_n_pro_mps2", r.luftwiderstand_n_pro_mps2),
                ("motorbremse_m_pro_s2", r.motorbremse_m_pro_s2),
            ] {
                check.not_negative(path(name), value);
            }
            for (name, value) in [
                ("wirkungsgrad", r.wirkungsgrad),
                ("kickdown_last", r.kickdown_last),
                ("rollkoeffizient", r.rollkoeffizient),
            ] {
                if !(0.0..=1.0).contains(&value) {
                    check.fail(path(name), "muss zwischen 0 und 1 liegen");
                }
            }
            if !(r.leerlauf_rpm < r.runterschalten_rpm
                && r.runterschalten_rpm < r.hochschalten_rpm
                && r.hochschalten_rpm < r.max_rpm)
            {
                check.fail(
                    path("hochschalten_rpm"),
                    "erwartet Leerlauf < Rückschalt- < Hochschalt- < Maximaldrehzahl",
                );
            }
            for (i, &g) in r.gaenge.iter().enumerate() {
                check.positive(path(&format!("gaenge[{i}]")), g);
            }
            if !r.gaenge.windows(2).all(|g| g[0] > g[1]) {
                check.fail(path("gaenge"), "Übersetzungen müssen mit jedem Gang fallen");
            }
            for (i, &rpm) in r.drehmoment_rpm.iter().enumerate() {
                check.positive(path(&format!("drehmoment_rpm[{i}]")), rpm);
            }
            for (i, &nm) in r.drehmoment_nm.iter().enumerate() {
                check.positive(path(&format!("drehmoment_nm[{i}]")), nm);
            }
            if !r.drehmoment_rpm.windows(2).all(|x| x[0] < x[1])
                || r.drehmoment_rpm[0] > r.leerlauf_rpm
                || r.drehmoment_rpm[3] < r.max_rpm
            {
                check.fail(
                    path("drehmoment_rpm"),
                    "streng ansteigend, muss Leerlauf bis Maximaldrehzahl abdecken",
                );
            }
            // Im fünften Gang muss die Hochschaltgrenze vor dem Referenztempo liegen,
            // im höchsten Gang muss das Referenztempo ohne Überdrehen erreichbar sein.
            if r.rad_radius_m > 0.0 {
                let wheel = r.referenztempo_m_pro_s / r.rad_radius_m * 60.0 / std::f64::consts::TAU;
                if wheel * r.achse * r.gaenge[4] <= r.hochschalten_rpm
                    || wheel * r.achse * r.gaenge[5] >= r.max_rpm
                {
                    check.fail(path("achse"),"Hochschalten in den letzten Gang vor Referenztempo ermöglichen, ohne Überdrehen");
                }
            }
        }
    }

    fn check_supply(&self, check: &mut Check) {
        let s = &self.versorgung;
        for (field, value) in [
            ("gasanschluss_preis", s.gasanschluss_preis),
            ("pipeline_preis_pro_m", s.pipeline_preis_pro_m),
            ("gas_l_pro_s", s.gas_l_pro_s),
            ("solarzelle_preis", s.solarzelle_preis),
            ("solarzelle_kw", s.solarzelle_kw),
            ("speicher_preis", s.speicher_preis),
            ("speicher_kwh", s.speicher_kwh),
            ("ladeleistung_kw", s.ladeleistung_kw),
            ("baureichweite_m", s.baureichweite_m),
            ("versorgungsradius_m", s.versorgungsradius_m),
            ("bauabstand_m", s.bauabstand_m),
            ("kabel_max_m", s.kabel_max_m),
        ] {
            check.positive(format!("versorgung.{field}"), value);
        }
        if s.kabel_max_m < s.bauabstand_m {
            check.fail(
                "versorgung.kabel_max_m",
                "darf nicht kleiner als bauabstand_m sein, sonst lässt sich keine Solarzelle anschließen",
            );
        }
    }

    fn check_automation(&self, check: &mut Check) {
        let a = &self.automatisierung;
        for (key, robot) in [
            ("kleiner_roboter", &a.kleiner_roboter),
            ("grosser_roboter", &a.grosser_roboter),
        ] {
            let path = |field: &str| format!("automatisierung.{key}.{field}");
            check.positive(path("preis"), robot.preis);
            check.positive(path("breite_m"), robot.breite_m);
            check.positive(path("tempo_m_pro_s"), robot.tempo_m_pro_s);
        }
        check.positive(
            "automatisierung.fahrzeughelfer.preis",
            a.fahrzeughelfer.preis,
        );
    }
}

/// Gesammelte Meldungen der Form `schlüssel.pfad: Grund`.
#[derive(Default)]
struct Check(Vec<String>);

impl Check {
    fn fail(&mut self, key: impl AsRef<str>, reason: impl AsRef<str>) {
        self.0
            .push(format!("{}: {}", key.as_ref(), reason.as_ref()));
    }

    fn positive(&mut self, key: impl AsRef<str>, value: f64) -> bool {
        let ok = value.is_finite() && value > 0.0;
        if !ok {
            self.fail(
                key,
                format!("muss positiv und endlich sein, ist aber {value}"),
            );
        }
        ok
    }

    fn not_negative(&mut self, key: impl AsRef<str>, value: f64) {
        if !(value.is_finite() && value >= 0.0) {
            self.fail(
                key,
                format!("muss endlich und mindestens 0 sein, ist aber {value}"),
            );
        }
    }

    /// Alle Stufen gleich (nicht ausbaubar) oder jede besser als die vorige.
    /// So bleibt kein Ausbau an einer wirkungslosen Stufe hängen.
    fn stages(&mut self, key: &str, values: &[f64; 4], may_be_zero: bool) {
        if may_be_zero && values.iter().all(|v| *v == 0.0) {
            return;
        }
        let mut valid = true;
        for (i, value) in values.iter().enumerate() {
            valid &= self.positive(format!("{key}[{i}]"), *value);
        }
        let constant = values.windows(2).all(|w| w[0] == w[1]);
        let rising = values.windows(2).all(|w| w[0] < w[1]);
        if valid && !constant && !rising {
            self.fail(
                key,
                "Stufen müssen durchgehend steigen oder alle gleich sein",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = include_str!("../assets/balancing.toml");

    fn error_after(change: impl FnOnce(&mut Balancing)) -> String {
        let mut values = Balancing::parse(TEXT).unwrap();
        change(&mut values);
        values.validate().unwrap_err()
    }

    #[test]
    fn real_file_is_valid() {
        Balancing::parse(TEXT).unwrap();
    }

    #[test]
    fn ice_settings_are_validated_without_changing_the_positional_profile() {
        let mut file: toml::Table = toml::from_str(TEXT).unwrap();
        let mut ice = file.remove("eishaut").unwrap();
        let old = Balancing::parse(&toml::to_string(&file).unwrap()).unwrap();
        let current = Balancing::parse(TEXT).unwrap();
        assert_eq!(
            postcard::to_stdvec(&old).unwrap(),
            postcard::to_stdvec(&current).unwrap()
        );
        ice["deckkraft"] = toml::Value::Float(0.);
        file.insert("eishaut".into(), ice);
        let err = Balancing::parse(&toml::to_string(&file).unwrap()).unwrap_err();
        assert!(err.contains("eishaut.deckkraft"), "{err}");
    }

    #[test]
    fn errors_name_the_key() {
        let error = error_after(|v| {
            v.werkzeuge.get_mut("lavawerfer").unwrap().projektil = Some("x".into());
            v.werkzeuge.get_mut("feuerzeug").unwrap().breite_m = None;
            v.werkzeuge.remove("feuerstock");
            v.fahrzeuge.remove("cessna");
            v.fahrzeuge.get_mut("unimog").unwrap().tank_l = None;
            v.fahrzeuge.get_mut("raumschiff").unwrap().tank_l = Some(1.0);
            v.fahrzeuge.get_mut("hovercraft").unwrap().breite_m[2] = 12.0;
            v.wirtschaft.startgeld = 0.005;
            v.welt.gasfeld_chance_pro_hex = f64::NAN;
            v.versorgung.speicher_kwh = 0.0;
        });
        for line in [
            "werkzeuge.lavawerfer.projektil: unbekanntes Projektil \"x\"",
            "werkzeuge.feuerzeug.breite_m: fehlt",
            "werkzeuge.feuerstock: fehlt",
            "fahrzeuge.cessna: fehlt",
            "fahrzeuge.unimog.tank_l: fehlt",
            "fahrzeuge.raumschiff.tank_l: passt nicht",
            "fahrzeuge.hovercraft.breite_m: Stufen",
            "wirtschaft.startgeld: reicht nicht",
            "welt.gasfeld_chance_pro_hex: ",
            "versorgung.speicher_kwh: ",
        ] {
            assert!(error.contains(line), "{line} fehlt in:\n{error}");
        }
        assert_eq!(error.lines().count(), 10, "{error}");
    }

    /// Andere Module greifen auf diese Felder ohne Rückfallwert zu.
    #[test]
    fn fields_used_without_fallback_are_required() {
        let error = error_after(|v| {
            let breath = v.werkzeuge.get_mut("atem").unwrap();
            breath.m2_pro_s = None;
            breath.intervall_s = None;
            for vehicle in v.fahrzeuge.values_mut() {
                vehicle.tank_l = None;
                vehicle.gas_l_pro_s = None;
                vehicle.akku_kwh = None;
                vehicle.verbrauch_kw = None;
                vehicle.flugtempo_m_pro_s = None;
                vehicle.flughoehe_m = None;
            }
        });
        for key in [
            "werkzeuge.atem.m2_pro_s",
            "fahrzeuge.cessna.flughoehe_m",
            "fahrzeuge.unimog.tank_l",
            "fahrzeuge.unimog.gas_l_pro_s",
            "fahrzeuge.hovercraft.tank_l",
            "fahrzeuge.hovercraft.gas_l_pro_s",
            "fahrzeuge.raumschiff.flughoehe_m",
            "fahrzeuge.raumschiff.flugtempo_m_pro_s",
            "fahrzeuge.raumschiff.akku_kwh",
            "fahrzeuge.raumschiff.verbrauch_kw",
        ] {
            assert!(error.contains(&format!("{key}: fehlt")), "{key}:\n{error}");
        }
        let error = error_after(|v| v.werkzeuge.get_mut("atem").unwrap().intervall_s = None);
        assert_eq!(error, "werkzeuge.atem.intervall_s: fehlt");
    }

    #[test]
    fn e232_config_and_frozen_profile_agree_on_exact_rounded_bound() {
        let (mut values, strata) = Balancing::parse_with_strata(TEXT).unwrap();
        let settings = strata.unwrap();
        let r = f64::from(values.welt.radius_m);
        let area = 4. * std::f64::consts::PI * r * r;
        let profile = settings.freeze(strata::WorldSeed(42), &values.welt).unwrap();
        assert_eq!(
            PlanetGrid::checked_field_count(r, values.welt.hex_ziel_m2),
            Ok(4_842)
        );
        values.welt.hex_ziel_m2 = area / 99_004.49;
        values.validate().unwrap();
        let accepted = settings.freeze(strata::WorldSeed(42), &values.welt).unwrap();
        assert_eq!(
            PlanetGrid::checked_field_count(accepted.radius_m, accepted.hex_ziel_m2),
            Ok(98_012)
        );
        for wanted in [99_004.5, 99_004.51, 99_800.] {
            values.welt.hex_ziel_m2 = area / wanted;
            let error = values.validate().unwrap_err();
            assert!(
                error.contains("welt.hex_ziel_m2: ergibt 100002 geodätische Felder"),
                "{error}"
            );
            let error = settings.freeze(strata::WorldSeed(42), &values.welt).unwrap_err();
            assert!(
                error.contains("weltprofil.hex_ziel_m2: ergibt 100002 geodätische Felder"),
                "{error}"
            );
            // A separately decoded frozen profile must not bypass the TOML
            // gate on Save/Load or on a guest; serialized schema stays intact.
            let mut received = profile.clone();
            received.hex_ziel_m2 = values.welt.hex_ziel_m2;
            let bytes = postcard::to_stdvec(&received).unwrap();
            let decoded: strata::WorldProfile = postcard::from_bytes(&bytes).unwrap();
            assert!(decoded.validate().unwrap_err().contains("weltprofil.hex_ziel_m2"));
        }
    }

    #[test]
    fn field_count_is_limited() {
        let error = error_after(|v| v.welt.hex_ziel_m2 = 1.0);
        assert!(error.starts_with("welt.hex_ziel_m2: "), "{error}");
    }
}
