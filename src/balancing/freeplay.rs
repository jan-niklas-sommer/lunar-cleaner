//! E157: editable per-world draft of the actual typed balancing bundle.
//! Canonical TOML stays immutable. No live world mutation, account data,
//! save identity, achievement policy or fabricated climate.
use crate::balancing::{
    Balancing,
    campaign::{CampaignBundle, ExpeditionSettings},
    strata::{MaterialId, WorldProfile, WorldSeed, quantize_depth_mm},
};
use crate::{
    planet::{
        depth_store::MAX_PATCH_BYTES,
        grid::PlanetGrid,
        patch::{CELLS_PER_M2, PATCH_M},
        regrowth::RegrowthSampler,
    },
    save::{depth::MAX_SAVE_PAYLOAD, format_v4::DepthFieldV1},
    session::FrozenCampaignProfile,
};
use std::collections::{BTreeMap, BTreeSet};
use toml::{Table, Value};

const STANDARD: &str = include_str!("../../assets/balancing.toml");
/// Lambert projection reaches 2R; signed patch indices are i16. Keep
/// full margin for edge cells, never depend on saturating casts.
const MAX_RADIUS_M: f64 = (i16::MAX as f64 - 2.) * PATCH_M / 2.;
/// Conservative editor safety bound for one lazily measured reference field,
/// in addition to the actual grid limit; not a new game balancing constant.
const MAX_MEAN_FIELD_M2: f64 = 250_000.;
const MIN_POS: f64 = 0.000001;
const MAX_MONEY: f64 = 1e12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    BeforeCreation,
    /// Requires future E159/E161 host-tick admission; never applied live here.
    FutureHostActionCandidate,
    Locked,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Range {
    Number { min: f64, max: f64 },
    Integer { min: i64, max: i64 },
    Toggle,
    Seed,
    Fixed,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ParameterValue {
    Number(f64),
    Integer(i64),
    Toggle(bool),
    Seed(u64),
    Text(String),
    Unavailable,
}
#[derive(Clone, Debug)]
pub struct Parameter {
    /// Stable canonical schema path, arrays use [index].
    pub key: String,
    pub category: &'static str,
    pub unit: &'static str,
    pub range: Range,
    pub timing: Timing,
    pub dependencies: &'static [&'static str],
    pub locked_reason: Option<&'static str>,
    pub value: ParameterValue,
    path: Vec<Part>,
}
impl Parameter {
    pub fn editable(&self) -> bool {
        self.locked_reason.is_none()
    }
    pub fn reason_text(&self, lang: crate::preferences::LocalLanguage) -> Option<&'static str> {
        self.locked_reason.map(|reason|lang.text(match reason{
            IDENTITY=>"Stabile Katalog-/Material-/Modell-ID oder unveränderliches Schema.",
            ANCHORS=>"An geprüfte Modell-, Kollisions- oder Animationsanker gebunden.",
            DRIVE=>"Geprüfter Fahrzeug-Antrieb und Klang. Stattdessen Spieltempo und Verbrauch ändern.",
            EXPEDITION_LOCK=>"Expeditionswerte und Erfolgsschwellen werden getrennt im neuen Weltprofil eingefroren; der Editor darf sie noch nicht ändern.",
            FOLLOW_ON=>"Folgeplaneten: erst tatsächliche Erzeugung und Prüfung nach E142/E143.",
            "Transport-only vehicle has no work attachment."=>"Transportfahrzeug ohne Arbeitsgerät.",
            "Baseline effect is exactly 1; stage upgrades are separate."=>"Grundwirkung exakt 1; Ausbaustufen separat.",
            "Not applicable to this existing equipment archetype."=>"Für diesen bestehenden Ausrüstungstyp nicht anwendbar.",
            _=>reason,
        },reason))
    }
}
pub fn category_label(category: &str, lang: crate::preferences::LocalLanguage) -> &str {
    let (de, en) = match category {
        "planet" => ("Planet", "Planet"),
        "economy" => ("Wirtschaft", "Economy"),
        "movement" => ("Bewegung", "Movement"),
        "jetpack" => ("Jetpack", "Jetpack"),
        "tools" => ("Werkzeuge", "Tools"),
        "vehicles" => ("Fahrzeuge", "Vehicles"),
        "roads" => ("Antrieb", "Road drivetrain"),
        "supply" => ("Versorgung", "Supply"),
        "automation" => ("Automatik", "Automation"),
        "base" => ("Homebase", "Home base"),
        "ice" => ("Eisschichten", "Ice layers"),
        "climate" => ("Klima und Biome", "Climate and biomes"),
        "nature" => ("Bewuchs", "Regrowth"),
        "contacts" => ("Kontaktgeometrie", "Contact geometry"),
        "campaign" => ("Profilkennung", "Profile identity"),
        "research" => ("Forschung", "Research"),
        "campaign_vehicles" => ("Fahrzeug-Upgrades", "Vehicle upgrades"),
        "station" => ("Ausbau", "Station"),
        "orbit" => ("Orbit", "Orbit"),
        "daynight" => ("Tag und Nacht", "Day and night"),
        "future_planets" => ("Folgeplaneten", "Follow-on planets"),
        "expedition" => ("Expedition und Erfolge", "Expedition and achievements"),
        _ => (category, category),
    };
    lang.text(de, en)
}
#[derive(Clone, Debug)]
pub struct Edit {
    pub key: String,
    pub value: ParameterValue,
}
impl Edit {
    pub fn number(key: &str, value: f64) -> Self {
        Self {
            key: key.into(),
            value: ParameterValue::Number(value),
        }
    }
    pub fn seed(value: u64) -> Self {
        Self {
            key: "seed".into(),
            value: ParameterValue::Seed(value),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Key(String),
    Index(usize),
}
fn path_name(path: &[Part]) -> String {
    let mut out = String::new();
    for p in path {
        match p {
            Part::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(k);
            }
            Part::Index(i) => out.push_str(&format!("[{i}]")),
        }
    }
    out
}
fn walk(value: &Value, path: &mut Vec<Part>, out: &mut Vec<(Vec<Part>, ParameterValue)>) {
    match value {
        Value::Table(t) => {
            for (k, v) in t {
                path.push(Part::Key(k.clone()));
                walk(v, path, out);
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                path.push(Part::Index(i));
                walk(v, path, out);
                path.pop();
            }
        }
        Value::Float(x) => out.push((path.clone(), ParameterValue::Number(*x))),
        Value::Integer(x) => out.push((path.clone(), ParameterValue::Integer(*x))),
        Value::Boolean(x) => out.push((path.clone(), ParameterValue::Toggle(*x))),
        Value::String(x) => out.push((path.clone(), ParameterValue::Text(x.clone()))),
        Value::Datetime(x) => out.push((path.clone(), ParameterValue::Text(x.to_string()))),
    }
}
fn leaves(table: &Table) -> Vec<(Vec<Part>, ParameterValue)> {
    let mut out = Vec::new();
    walk(&Value::Table(table.clone()), &mut Vec::new(), &mut out);
    out
}
fn set_value(root: &mut Table, path: &[Part], value: Value) -> Result<(), String> {
    let Some((Part::Key(key), rest)) = path.split_first() else {
        return Err("Ungültiger Profilpfad.".into());
    };
    let mut at = root
        .get_mut(key)
        .ok_or_else(|| format!("Unbekannt: {key}"))?;
    for part in rest {
        at = match part {
            Part::Key(k) => at.as_table_mut().and_then(|t| t.get_mut(k)),
            Part::Index(i) => at.as_array_mut().and_then(|a| a.get_mut(*i)),
        }
        .ok_or_else(|| format!("Pfad fehlt: {}", path_name(path)))?;
    }
    *at = value;
    Ok(())
}

const WORLD: &[&str] = &[
    "welt.radius_m",
    "welt.hex_ziel_m2",
    "eisschichten.relief",
    "eisschichten.verteilung",
    "eisschichten.bewuchs",
];
const ECON: &[&str] = &[
    "wirtschaft.startgeld",
    "werkzeuge.atem.preis",
    "wirtschaft.bonus_grundwert",
    "wirtschaft.bonus_anstieg",
];
const MOVE: &[&str] = &[
    "bewegung.gehtempo_m_pro_s",
    "bewegung.sprinttempo_m_pro_s",
    "bewegung.sprung_hoehe_m",
    "bewegung.schwerkraft_m_pro_s2",
    "jetpack.schub_m_pro_s2",
    "jetpack.zuendverzoegerung_s",
    "jetpack.lufttempo_m_pro_s",
];
const HEAT: &[&str] = &[
    "werkzeuge.*",
    "projektile.*",
    "eisschichten.thermal",
    "eisschichten.materialien",
    "session.TICK_HZ",
];
const VEHICLE: &[&str] = &[
    "fahrzeuge.*.tempo_m_pro_s",
    "fahrzeuge.*.breite_m",
    "upgrades",
    "eisschichten.fahrwerk",
    "strassenantrieb",
];
const SUPPLY: &[&str] = &[
    "versorgung",
    "fahrzeuge.*.tank_l",
    "fahrzeuge.*.gas_l_pro_s",
    "fahrzeuge.*.akku_kwh",
];
const BASE: &[&str] = &[
    "homebase",
    "eisschichten.relief.start_korridor_radius_m",
    "assets/model anchors",
];
const ICE: &[&str] = &[
    "eisschichten.verteilung.max_saeule_m",
    "eisschichten.verteilung.max_schichten",
    "eisschichten.materialien.*.dicke_min_m",
    "eisschichten.materialien.*.dicke_max_m",
    "eisschichten.start",
];
const WEIGHT: &[&str] = &["eisschichten.materialien.*.verteilungsgewicht (sum=1)"];
const CLIMATE: &[&str] = &[
    "eisschichten.relief.hoehe_min_m",
    "eisschichten.relief.hoehe_max_m",
    "eisschichten.relief.kueste_hoehe_m",
    "eisschichten.biome (ordered thresholds)",
];
const NATURE: &[&str] = &[
    "welt.radius_m",
    "eisschichten.bewuchs.abstand_m",
    "eisschichten.bewuchs.mindestabstand_m",
    "eisschichten.bewuchs.skala_min",
    "eisschichten.bewuchs.skala_max",
];
const CONTACT: &[&str] = &[
    "eisschichten.fahrwerk",
    "actual model contact anchors",
    "terrain collision",
];
const CURVE: &[&str] = &[
    "basis_preis",
    "preisfaktoren[0..3]",
    "wirkungsfaktoren[0..4] (base=1)",
];
const DAY: &[&str] = &[
    "kampagne.tag_nacht.tageslaenge_s",
    "kampagne.tag_nacht.achsenneigung_grad",
    "kampagne.tag_nacht.startphase",
];
const NEXT: &[&str] = &[
    "kampagne.folgeplaneten",
    "actual follow-on planet creation (E142/E143)",
];
const EXPEDITION: &[&str] = &[
    "expedition.discovery",
    "expedition.achievements",
    "E199 frozen layout and actual E200 model envelopes",
    "E163 confirmed eligible receipts",
];
const EXPEDITION_LOCK: &str = "Expedition layout and achievement thresholds are frozen separately; editor support is intentionally locked.";
const IDENTITY: &str =
    "Stable catalog/material/model identity or immutable schema; not an editable rule.";
const ANCHORS: &str =
    "Bound to the accepted model, collision or animation anchors; no geometry substitution.";
const DRIVE: &str = "Tested road drivetrain/model/audio contract; use the exposed game vehicle speed and consumption instead.";
const FOLLOW_ON: &str = "Future follow-on planet settings are frozen; actual E142/E143 generation must own edits and validation.";
#[derive(Clone, Copy)]
struct Spec {
    category: &'static str,
    unit: &'static str,
    range: Range,
    timing: Timing,
    deps: &'static [&'static str],
    reason: Option<&'static str>,
}
fn number(
    category: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    timing: Timing,
    deps: &'static [&'static str],
) -> Spec {
    Spec {
        category,
        unit,
        range: Range::Number { min, max },
        timing,
        deps,
        reason: None,
    }
}
fn toggle(category: &'static str, timing: Timing, deps: &'static [&'static str]) -> Spec {
    Spec {
        category,
        unit: "bool",
        range: Range::Toggle,
        timing,
        deps,
        reason: None,
    }
}
fn locked(
    category: &'static str,
    unit: &'static str,
    deps: &'static [&'static str],
    reason: &'static str,
) -> Spec {
    Spec {
        category,
        unit,
        range: Range::Fixed,
        timing: Timing::Locked,
        deps,
        reason: Some(reason),
    }
}
/// Explicit schema knowledge. Unknown future fields are an audit error.
fn spec(path: &[Part]) -> Option<Spec> {
    use Timing::{BeforeCreation as B, FutureHostActionCandidate as F};
    let keys = path
        .iter()
        .filter_map(|p| match p {
            Part::Key(k) => Some(k.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let top = *keys.first()?;
    let field = *keys.last()?;
    let subgroup = *keys.get(1).unwrap_or(&"");
    let n = |c, u, min, max, deps| number(c, u, min, max, B, deps);
    let future = |c, u, min, max, deps| number(c, u, min, max, F, deps);
    let money = |c, deps| future(c, "credits", MIN_POS, MAX_MONEY, deps);
    Some(match top {
        "welt" => match field {
            "radius_m" => n("planet", "m", 50., MAX_RADIUS_M, WORLD),
            "hex_ziel_m2" => n("planet", "m²", 50., MAX_MEAN_FIELD_M2, WORLD),
            "abschluss_prozent" => n("economy", "%", 0.1, 100., ICE),
            "gasfeld_chance_pro_hex" => n("planet", "fraction", 0., 1., WORLD),
            _ => return None,
        },
        "wirtschaft" => match field {
            "startgeld" => n("economy", "credits", MIN_POS, MAX_MONEY, ECON),
            "geld_pro_m2" => future("economy", "credits/m²", MIN_POS, MAX_MONEY, ECON),
            "bonus_grundwert" | "bonus_anstieg" => {
                future("economy", "credits", 0., MAX_MONEY, ECON)
            }
            "restflaeche_bezahlen" => toggle("economy", B, ECON),
            _ => return None,
        },
        "bewegung" => match field {
            "gehtempo_m_pro_s" | "sprinttempo_m_pro_s" => {
                future("movement", "m/s", 0.1, 100., MOVE)
            }
            "boden_beschleunigung_m_pro_s2"
            | "boden_bremse_m_pro_s2"
            | "luft_beschleunigung_m_pro_s2" => future("movement", "m/s²", 0.1, 300., MOVE),
            "sprung_hoehe_m" => n("movement", "m", 0.05, 30., MOVE),
            "schwerkraft_m_pro_s2" => n("movement", "m/s²", 0.1, 50., MOVE),
            "sprung_puffer_s" => n("movement", "s", 0.001, 0.5, MOVE),
            "interaktion_m" => future("movement", "m", 0.1, 100., MOVE),
            "augenhoehe_m" | "schrittweite_m" | "sprint_schrittweite_m" => {
                locked("movement", "m", MOVE, ANCHORS)
            }
            _ => return None,
        },
        "jetpack" => match field {
            "preis" => money("jetpack", MOVE),
            "reserve_s" => n("jetpack", "s", 0.1, 600., MOVE),
            "regeneration_s_pro_s" => n("jetpack", "s/s", 0.001, 10., MOVE),
            "zuendverzoegerung_s" => n("jetpack", "s", 0.001, 5., MOVE),
            "schub_m_pro_s2" | "luft_beschleunigung_m_pro_s2" => {
                n("jetpack", "m/s²", 0.1, 150., MOVE)
            }
            "max_steigrate_m_pro_s" | "lufttempo_m_pro_s" => n("jetpack", "m/s", 0.1, 200., MOVE),
            _ => return None,
        },
        "werkzeuge" => match field {
            "preis" => money("tools", ECON),
            "reichweite_m" => n("tools", "m", 0.01, 200., HEAT),
            "m2_pro_s" => n("tools", "m²/s", MIN_POS, 1000., HEAT),
            "breite_m" => n("tools", "m", 0.01, 50., HEAT),
            "intervall_s" => n("tools", "s", 1. / crate::session::TICK_HZ, 120., HEAT),
            "projektil" => locked("tools", "catalog ID", HEAT, IDENTITY),
            _ => return None,
        },
        "projektile" => match field {
            "flaeche_m2" => n("tools", "m² (game thaw)", 0.01, 2000., HEAT),
            "tempo_m_pro_s" => n("tools", "m/s (game motion)", 0.01, 400., HEAT),
            _ => return None,
        },
        "upgrades" => match field {
            "breite_preisanteil" | "tempo_preisanteil" => {
                future("vehicles", "factor", MIN_POS, 100., VEHICLE)
            }
            _ => return None,
        },
        "fahrzeuge" => match field {
            "preis" => money("vehicles", VEHICLE),
            "tempo_m_pro_s" | "flugtempo_m_pro_s" => n("vehicles", "m/s", 0.1, 350., VEHICLE),
            "breite_m" if matches!(subgroup, "g_klasse" | "cessna") => locked(
                "vehicles",
                "m",
                VEHICLE,
                "Transport-only vehicle has no work attachment.",
            ),
            "breite_m" => n("vehicles", "m", 0.1, 100., VEHICLE),
            "tank_l" => n("vehicles", "L", 0.01, 100_000., SUPPLY),
            "gas_l_pro_s" => n("vehicles", "L/s", 0.0001, 100., SUPPLY),
            "flughoehe_m" => n("vehicles", "m", 0.1, 1000., VEHICLE),
            "akku_kwh" => n("vehicles", "kWh", 0.01, 100_000., SUPPLY),
            "verbrauch_kw" => n("vehicles", "kW", 0.001, 100_000., SUPPLY),
            _ => return None,
        },
        "strassenantrieb" => {
            let unit = match field {
                "masse_kg" => "kg",
                "rad_radius_m" => "m",
                "gaenge" | "achse" | "rueckwaerts" | "wirkungsgrad" | "rollkoeffizient"
                | "kickdown_last" => "factor",
                "referenztempo_m_pro_s" | "rueckwaerts_max_m_pro_s" => "m/s",
                "drehmoment_rpm" | "leerlauf_rpm" | "max_rpm" | "hochschalten_rpm"
                | "runterschalten_rpm" => "rpm",
                "drehmoment_nm" => "N·m",
                "luftwiderstand_n_pro_mps2" => "N/(m/s)²",
                "zugkraft_limit_m_pro_s2" | "brems_m_pro_s2" | "motorbremse_m_pro_s2" => "m/s²",
                "schaltpause_s" | "gang_halten_s" | "rpm_reaktion_s" => "s",
                _ => return None,
            };
            locked("roads", unit, VEHICLE, DRIVE)
        }
        "versorgung" => match field {
            "gasanschluss_preis" | "solarzelle_preis" | "speicher_preis" => money("supply", SUPPLY),
            "pipeline_preis_pro_m" => future("supply", "credits/m", MIN_POS, MAX_MONEY, SUPPLY),
            "gas_l_pro_s" => n("supply", "L/s", 0.001, 1000., SUPPLY),
            "solarzelle_kw" | "ladeleistung_kw" => n("supply", "kW", 0.001, 100_000., SUPPLY),
            "speicher_kwh" => n("supply", "kWh", 0.001, 100_000., SUPPLY),
            "baureichweite_m" | "versorgungsradius_m" | "bauabstand_m" | "kabel_max_m" => {
                n("supply", "m", 0.1, 1000., SUPPLY)
            }
            _ => return None,
        },
        "automatisierung" => match field {
            "preis" => money("automation", VEHICLE),
            "breite_m" => n("automation", "m", 0.1, 50., VEHICLE),
            "tempo_m_pro_s" => n("automation", "m/s", 0.1, 100., VEHICLE),
            _ => return None,
        },
        "homebase" => match field {
            "deck_width_m"
            | "deck_length_m"
            | "deck_height_m"
            | "deck_thickness_m"
            | "ramp_width_m"
            | "ramp_length_m"
            | "post_width_m"
            | "collision_radius_m"
            | "step_height_m"
            | "hangar_clear_height_m"
            | "roof_thickness_m"
            | "rail_height_m"
            | "rail_thickness_m"
            | "bench_width_m"
            | "bench_depth_m"
            | "bench_height_m" => locked("base", "m", BASE, ANCHORS),
            _ => return None,
        },
        "eisschichten" => match subgroup {
            "generator_version" => locked("planet", "version", WORLD, IDENTITY),
            "scanner_preise" => money("tools", ECON),
            "scanner_reichweite_m" | "scanner_ader_radius_m" => n("tools", "m", 0.1, 1000., ICE),
            "rest_bezahlen" => toggle("economy", B, ICE),
            "rest_basis_erloes_pro_m3" => n("economy", "credits/m³", 0., MAX_MONEY, ICE),
            "start" | "tiefgletscher" => match field {
                "material" => locked("ice", "material ID", ICE, IDENTITY),
                "dicke_m" => n("ice", "m", 0.001, 100., ICE),
                _ => return None,
            },
            "relief" => match field {
                "hoehe_min_m" | "hoehe_max_m" | "kueste_hoehe_m" => {
                    n("planet", "m", -500., 500., CLIMATE)
                }
                "grob_wellenlaenge_m" | "fein_wellenlaenge_m" | "feuchte_wellenlaenge_m" => {
                    n("planet", "m", 0.1, 5000., WORLD)
                }
                "fein_anteil" => n("planet", "fraction", 0., 1., CLIMATE),
                "start_korridor_radius_m" | "start_uebergang_m" => {
                    n("planet", "m", 0.1, 3000., BASE)
                }
                "start_relief_max_m" => n("planet", "m", 0., 10., BASE),
                "start_max_steigung" => n("planet", "ratio", 0., 1., BASE),
                _ => return None,
            },
            "verteilung" => match field {
                "schicht_wellenlaenge_m" | "ader_wellenlaenge_m" | "warp_wellenlaenge_m" => {
                    n("ice", "m", 0.1, 5000., ICE)
                }
                "warp_amplitude_m" => n("ice", "m", 0., 500., ICE),
                "polar_start_abs_y" => n("ice", "fraction", 0., 0.99999, ICE),
                "polar_dickenfaktor" => n("ice", "factor", 1., 20., ICE),
                "max_saeule_m" => n("ice", "m", 0.001, 100., ICE),
                "max_schichten" => Spec {
                    category: "ice",
                    unit: "count",
                    range: Range::Integer { min: 2, max: 32 },
                    timing: B,
                    deps: ICE,
                    reason: None,
                },
                _ => return None,
            },
            "materialien" => {
                if keys.contains(&"effizienz") {
                    n("ice", "fraction", 0., 1., HEAT)
                } else {
                    match field {
                        "dicke_min_m" | "dicke_max_m" => n("ice", "m", 0.001, 100., ICE),
                        "verteilungsgewicht" => n("ice", "fraction", 0., 1., WEIGHT),
                        "waerme_pro_m3" => n("ice", "game heat/m³", MIN_POS, 100_000., HEAT),
                        "erloes_pro_m3" => n("ice", "credits/m³", MIN_POS, MAX_MONEY, ICE),
                        _ => return None,
                    }
                }
            }
            "thermal" => {
                if field == "referenzmaterial" {
                    locked("tools", "material ID", HEAT, IDENTITY)
                } else if matches!(
                    keys.get(2).copied(),
                    Some("handwerkzeug_tiefe_m" | "projektil_tiefe_m" | "maschinen_tiefe_m")
                ) {
                    n("tools", "m (game heat reference)", 0.001, 100., HEAT)
                } else {
                    return None;
                }
            }
            "biome" => match field {
                "kuesten_uebergang_m" | "region_wellenlaenge_m" => {
                    n("climate", "m", 0.1, 5000., CLIMATE)
                }
                "berg_hoehe_start"
                | "berg_hoehe_voll"
                | "polar_start"
                | "polar_voll"
                | "temperatur_hoehen_abzug"
                | "trocken_feuchte_start"
                | "trocken_feuchte_ende"
                | "pilz_feuchte_start"
                | "pilz_feuchte_voll"
                | "vulkan_region_start"
                | "vulkan_region_voll"
                | "pilz_region_start"
                | "pilz_region_voll"
                | "vulkan_hoehe_start"
                | "vulkan_hoehe_voll"
                | "warm_start"
                | "warm_voll"
                | "habitat_dichte" => n("climate", "fraction", 0., 1., CLIMATE),
                "habitat_gewichte" => n("climate", "fraction (row sum=1)", 0., 1., CLIMATE),
                _ => return None,
            },
            "bewuchs" => match field {
                "abstand_m" | "mindestabstand_m" | "boden_toleranz_m" => {
                    n("nature", "m", 0.1, 100., NATURE)
                }
                "dichte" => n("nature", "fraction", 0., 1., NATURE),
                "toenung_rest_m" | "basis_abstand_m" | "spieler_abstand_m"
                | "fahrzeug_abstand_m" | "fahrweg_reserve_m" => n("nature", "m", 0., 100., NATURE),
                "max_steigung_grad" => n("nature", "°", 0., 89., NATURE),
                "skala_min" | "skala_max" => n("nature", "factor", 0.1, 5., NATURE),
                _ => return None,
            },
            "fahrwerk" => {
                let u = match field {
                    "aufstand_m" | "umweg_m" | "leitungsauflager_m" | "stufe_m"
                    | "unebenheit_m" | "waten_m" | "abstand_m" | "modell_breite_m" => "m",
                    "absinken_m_pro_s" => "m/s",
                    "neigung_grad" => "°",
                    "schwebend" => "bool",
                    _ => return None,
                };
                locked("contacts", u, CONTACT, ANCHORS)
            }
            _ => return None,
        },
        "finite_gas"=>{
            let unit=match (keys.len(),field){
                (2,"enabled")=>"bool",
                (2,"initial_game_l"|"action_cost_game_l")=>"game l",
                (2,"preview_radius_m"|"confirmation_distance_m")=>"m",
                (2,"cooldown_ticks")=>"ticks",
                _=>return None,
            };
            locked("expedition",unit,EXPEDITION,EXPEDITION_LOCK)
        }
        "natural_reactions"=>{
            let unit=match (subgroup,keys.len(),field){
                (_,2,"active_ticks")|("config",3,"interval_ticks")=>"ticks",
                ("config",3,"region_radius_m"|"pulse_radius_m")=>"m",
                ("config",3,"reveal_cover_mm")=>"mm",
                ("config",3,"min_volcanic_weight")=>"fraction",
                ("config",3,"max_regions"|"sources_per_region"|"max_offers_per_tick")=>"count",
                ("config",3,"source_budget_uj"|"pulse_uj"|"max_budget_per_tick_uj")=>"game budget",
                _=>return None,
            };
            locked("expedition",unit,EXPEDITION,EXPEDITION_LOCK)
        }
        "expedition" => {
            // Every actual scalar is shown as intentionally locked. No broad
            // catch-all for unknown future keys: the full catalog still audits
            // exactly the typed schema, including family and biome array leaves.
            let unit = match (subgroup, keys.len(), field) {
                ("discovery", 3, "min_gap_m") => "m",
                ("discovery", 3, "attempts_per_family") => "attempts",
                ("discovery", 4, "family") if keys[2] == "family" => "family ID",
                ("discovery", 4, "count") if keys[2] == "family" => "items",
                (
                    "discovery",
                    4,
                    "footprint_radius_m" | "model_height_m" | "burial_cover_m" | "outline_cover_m"
                    | "bed_tolerance_m",
                ) if keys[2] == "family" => "m",
                ("discovery", 4, "max_slope_deg") if keys[2] == "family" => "°",
                ("discovery", 4, "min_biome_weight") if keys[2] == "family" => "fraction",
                ("discovery", 4, "biomes" | "dry_bed") if keys[2] == "family" => "bool",
                ("discovery", 4, "scanner_min_level") if keys[2] == "family" => "level",
                ("achievements", 3, "mundgeruch_direct_m3") => "m³",
                ("achievements", 3, "final_max_covered_m2") => "m²",
                _ => return None,
            };
            locked("expedition", unit, EXPEDITION, EXPEDITION_LOCK)
        }
        "kampagne" => match subgroup {
            "profil_id" => locked("campaign", "profile ID", CURVE, IDENTITY),
            "forschung" | "fahrzeuge" => {
                let cat = if subgroup == "forschung" {
                    "research"
                } else {
                    "campaign_vehicles"
                };
                match field {
                    "basis_preis" => money(cat, CURVE),
                    "preisfaktoren" => future(cat, "factor", MIN_POS, 100., CURVE),
                    "wirkungsfaktoren" if path.last() == Some(&Part::Index(0)) => locked(
                        cat,
                        "factor",
                        CURVE,
                        "Baseline effect is exactly 1; stage upgrades are separate.",
                    ),
                    "wirkungsfaktoren" => n(cat, "factor", 1., 25., CURVE),
                    _ => return None,
                }
            }
            "station" => match field {
                "werkstatt_preis" | "hangar_preis" | "industrie_preis" | "raumhafen_preis" => {
                    money("station", ECON)
                }
                _ => return None,
            },
            "orbit" => match field {
                "laser_preis" | "mini_sonne_preis" => money("orbit", ECON),
                "laser_aufladung_s" | "mini_sonne_laufzeit_s" => {
                    n("orbit", "s", 0.1, 10000., CURVE)
                }
                _ => return None,
            },
            "tag_nacht" => match field {
                "tageslaenge_s" => n("daynight", "s", 1., 86_400., DAY),
                "achsenneigung_grad" => n("daynight", "°", -90., 90., DAY),
                "startphase" => n("daynight", "fraction", 0., 0.99999, DAY),
                _ => return None,
            },
            "folgeplaneten" => {
                let u = match field {
                    "prestige_faktor" | "eisdicke_faktor" => "factor",
                    "radius_m" => "m",
                    "hex_ziel_m2" => "m²",
                    "schwerkraft_m_pro_s2" => "m/s²",
                    "mittlere_temperatur_k" => "K",
                    _ => return None,
                };
                locked("future_planets", u, NEXT, FOLLOW_ON)
            }
            _ => return None,
        },
        _ => return None,
    })
}
fn make_entry(path: Vec<Part>, value: ParameterValue, s: Spec) -> Parameter {
    Parameter {
        key: path_name(&path),
        category: s.category,
        unit: s.unit,
        range: s.range,
        timing: s.timing,
        dependencies: s.deps,
        locked_reason: s.reason,
        value,
        path,
    }
}
fn table_from(bundle: &CampaignBundle) -> Result<Table, String> {
    let mut table = Table::try_from(&bundle.values).map_err(|e| e.to_string())?;
    if let Some(strata) = bundle.strata.as_ref() {
        table.insert(
            "eisschichten".into(),
            Value::Table(Table::try_from(strata).map_err(|e| e.to_string())?),
        );
    }
    if let Some(campaign) = bundle.campaign.as_ref() {
        table.insert(
            "kampagne".into(),
            Value::Table(Table::try_from(campaign).map_err(|e| e.to_string())?),
        );
    }
    if let Some(expedition) = bundle.expedition.as_ref() {
        table.insert(
            "expedition".into(),
            Value::Table(Table::try_from(expedition).map_err(|e| e.to_string())?),
        );
    }
    if let Some(reactions)=bundle.natural_reactions.as_ref(){
        table.insert("natural_reactions".into(),Value::Table(Table::try_from(reactions).map_err(|e|e.to_string())?));
    }
    if let Some(policy)=bundle.finite_gas.as_ref(){
        table.insert("finite_gas".into(),Value::Table(Table::try_from(policy).map_err(|e|e.to_string())?));
    }
    Ok(table)
}
fn parse_table(table: &Table) -> Result<CampaignBundle, String> {
    Balancing::parse_campaign_bundle(&toml::to_string(table).map_err(|e| e.to_string())?)
}
#[derive(Clone, Debug, Default)]
pub struct Coverage {
    pub source_values: usize,
    pub effective_values: usize,
    pub editable_values: usize,
    pub locked_values: usize,
    pub unavailable_values: usize,
    pub missing: Vec<String>,
    pub source_only: Vec<String>,
    pub typed_defaults: Vec<String>,
}
impl Coverage {
    pub fn complete(&self) -> bool {
        self.missing.is_empty() && self.source_only.is_empty()
    }
}
fn catalog_table(table: &Table, seed: WorldSeed) -> (BTreeMap<String, Parameter>, Vec<String>) {
    let mut entries = BTreeMap::new();
    let mut missing = Vec::new();
    let seed_entry = Parameter {
        key: "seed".into(),
        category: "planet",
        unit: "u64",
        range: Range::Seed,
        timing: Timing::BeforeCreation,
        dependencies: WORLD,
        locked_reason: None,
        value: ParameterValue::Seed(seed.0),
        path: Vec::new(),
    };
    entries.insert(seed_entry.key.clone(), seed_entry);
    for (path, value) in leaves(table) {
        let key = path_name(&path);
        if let Some(s) = spec(&path) {
            entries.insert(key, make_entry(path, value, s));
        } else {
            missing.push(key);
        }
    }
    // Explicitly account for absent typed Option slots: wrong archetype,
    // not silently missing configuration.
    for (group, fields) in [
        (
            "werkzeuge",
            &["m2_pro_s", "breite_m", "intervall_s", "projektil"][..],
        ),
        (
            "fahrzeuge",
            &[
                "tank_l",
                "gas_l_pro_s",
                "flugtempo_m_pro_s",
                "flughoehe_m",
                "akku_kwh",
                "verbrauch_kw",
            ][..],
        ),
    ] {
        if let Some(items) = table.get(group).and_then(Value::as_table) {
            for (id, item) in items {
                if let Some(t) = item.as_table() {
                    for field in fields {
                        if !t.contains_key(*field) {
                            let path = vec![
                                Part::Key(group.into()),
                                Part::Key(id.clone()),
                                Part::Key((*field).into()),
                            ];
                            let unit = spec(&path).map_or("n/a", |s| s.unit);
                            let e = make_entry(
                                path,
                                ParameterValue::Unavailable,
                                locked(
                                    if group == "werkzeuge" {
                                        "tools"
                                    } else {
                                        "vehicles"
                                    },
                                    unit,
                                    if group == "werkzeuge" { HEAT } else { VEHICLE },
                                    "Not applicable to this existing equipment archetype.",
                                ),
                            );
                            entries.insert(e.key.clone(), e);
                        }
                    }
                }
            }
        }
    }
    (entries, missing)
}
fn valid_range(entry: &Parameter) -> bool {
    if !entry.editable() {
        return true;
    }
    match (&entry.value, entry.range) {
        (ParameterValue::Number(x), Range::Number { min, max }) => {
            x.is_finite() && *x >= min && *x <= max
        }
        (ParameterValue::Integer(x), Range::Integer { min, max }) => *x >= min && *x <= max,
        (ParameterValue::Toggle(_), Range::Toggle) | (ParameterValue::Seed(_), Range::Seed) => true,
        _ => false,
    }
}
pub fn standard_coverage() -> Result<Coverage, String> {
    let source: Table = toml::from_str(STANDARD).map_err(|e| e.to_string())?;
    let bundle = Balancing::parse_campaign_bundle(STANDARD)?;
    let table = table_from(&bundle)?;
    let source_keys = leaves(&source)
        .into_iter()
        .map(|(p, _)| path_name(&p))
        .collect::<BTreeSet<_>>();
    let actual_keys = leaves(&table)
        .into_iter()
        .map(|(p, _)| path_name(&p))
        .collect::<BTreeSet<_>>();
    let (entries, missing) = catalog_table(&table, WorldSeed(0));
    Ok(Coverage {
        source_values: source_keys.len(),
        effective_values: actual_keys.len(),
        editable_values: entries.values().filter(|e| e.editable()).count(),
        locked_values: entries
            .values()
            .filter(|e| !e.editable() && e.value != ParameterValue::Unavailable)
            .count(),
        unavailable_values: entries
            .values()
            .filter(|e| e.value == ParameterValue::Unavailable)
            .count(),
        missing,
        source_only: source_keys.difference(&actual_keys).cloned().collect(),
        typed_defaults: actual_keys.difference(&source_keys).cloned().collect(),
    })
}

#[derive(Clone, Debug)]
pub struct Derived {
    pub radius_m: f64,
    pub area_m2: f64,
    pub circumference_m: f64,
    pub actual_field_count: usize,
    pub mean_field_m2: f64,
    pub estimated_reference_cells: u64,
    pub estimated_cells_per_field: u64,
    pub static_grid_bytes_lower_bound: u64,
    pub worst_patch_payload_bytes: usize,
    pub mandatory_field_records_bytes: u64,
    pub save_payload_limit_bytes: usize,
    pub starter_total_mm: u32,
    pub max_column_mm: u32,
    pub material_weight_sum: f64,
    pub climate_is_normalized: bool,
    pub price_table: BTreeMap<String, f64>,
    /// Same nominal width * speed product as the existing shop, indexed
    /// independently by work-width level and maximum-speed level. Not an
    /// estimate of actual melting through a material or completed field.
    pub nominal_vehicle_swath_m2_s: BTreeMap<String, [[f64; 4]; 4]>,
    pub warnings: Vec<String>,
}
fn technical(profile: &WorldProfile, bundle: &CampaignBundle) -> Result<Derived, String> {
    let r = profile.radius_m;
    if r > MAX_RADIUS_M || r < 50. {
        return Err(format!(
            "welt.radius_m: Freeplay-Projektionsgrenze 50..={MAX_RADIUS_M:.1} m."
        ));
    }
    let fields = PlanetGrid::checked_field_count(r, profile.hex_ziel_m2)?;
    let area = 4. * std::f64::consts::PI * r * r;
    let mean = area / fields as f64;
    if !mean.is_finite() || mean > MAX_MEAN_FIELD_M2 {
        return Err(format!(
            "welt.hex_ziel_m2: effektive mittlere Feldfläche {mean:.0} m² über Editor-Sicherheitsgrenze {MAX_MEAN_FIELD_M2:.0} m²."
        ));
    }
    let convert = |x: f64| -> Result<u64, String> {
        if !x.is_finite() || x < 0. || x >= u64::MAX as f64 {
            Err("Referenzzellzahl außerhalb u64.".into())
        } else {
            Ok(x.ceil() as u64)
        }
    };
    let cells = convert(area * CELLS_PER_M2)?;
    let cells_per_field = convert(mean * CELLS_PER_M2)?;
    // Actual E104 candidate lattice constructor checks the face-ID budget
    // with radius/spacing before any native scene or patch allocation.
    let _ = RegrowthSampler::new(profile.seed.decoration(), r, profile.strata.bewuchs.clone())?;
    let max_column_mm = quantize_depth_mm(profile.strata.verteilung.max_saeule_m)
        .ok_or("Ungültige Maximalsäule.")?;
    // Lower bound for the actual geodesic grid's persistent arrays.
    // Includes cube lookup; not a full RAM/GPU prediction or dense voxel alloc.
    use crate::session::types::HexId;
    use bevy::math::DVec3;
    let lookup_size = (fields as f64).sqrt().ceil() as u64;
    let per_field = (std::mem::size_of::<DVec3>() * 9
        + std::mem::size_of::<[HexId; 6]>()
        + std::mem::size_of::<f64>()) as u64;
    let grid_bytes = (fields as u64)
        .checked_mul(per_field)
        .and_then(|n| {
            n.checked_add(6 * lookup_size * lookup_size * std::mem::size_of::<HexId>() as u64)
        })
        .ok_or("Raster-Speicherüberlauf.")?;
    // Conservative fixed per-field DTO memory estimate; sparse patches
    // are not all allocated at world creation.
    let field_bytes = (fields as u64)
        .checked_mul(std::mem::size_of::<DepthFieldV1>() as u64)
        .ok_or("Feldsatz-Überlauf.")?;
    if field_bytes >= MAX_SAVE_PAYLOAD as u64 {
        return Err("Feldsätze über Save-Limit.".into());
    }
    let mut warnings = Vec::new();
    if fields > 25_000 {
        warnings.push(
            "Großes geodätisches Raster; Start, CPU und Patch-Verwaltung können teurer werden."
                .into(),
        );
    }
    if mean > 30_000. {
        warnings
            .push("Große Referenzfelder; erstmalige exakte Feldmessung kann länger dauern.".into());
    }
    if profile.strata.verteilung.max_saeule_m > 24. {
        warnings.push(
            "Dicke Eissäule; die Abtragszeit und das Volumen können deutlich steigen.".into(),
        );
    }
    warnings.push("Referenzzellen sind eine theoretische Flächenrechnung; echte Schmelzdaten bleiben sparse. Ein voll veränderter Spielstand kann das 256-MiB-Dateilimit erreichen.".into());
    let weight = MaterialId::ALL
        .into_iter()
        .map(|id| profile.material(id).verteilungsgewicht)
        .sum();
    let price_table = bundle
        .campaign
        .as_ref()
        .map_or_else(BTreeMap::new, |c| c.price_table(&bundle.values));
    let nominal_vehicle_swath_m2_s = bundle
        .values
        .fahrzeuge
        .iter()
        .map(|(key, v)| {
            (
                key.clone(),
                std::array::from_fn(|w| {
                    std::array::from_fn(|t| v.breite_m[w] * v.tempo_m_pro_s[t])
                }),
            )
        })
        .collect();
    Ok(Derived {
        radius_m: r,
        area_m2: area,
        circumference_m: 2. * std::f64::consts::PI * r,
        actual_field_count: fields,
        mean_field_m2: mean,
        estimated_reference_cells: cells,
        estimated_cells_per_field: cells_per_field,
        static_grid_bytes_lower_bound: grid_bytes,
        worst_patch_payload_bytes: MAX_PATCH_BYTES,
        mandatory_field_records_bytes: field_bytes,
        save_payload_limit_bytes: MAX_SAVE_PAYLOAD,
        starter_total_mm: profile.starter_total_mm(),
        max_column_mm,
        material_weight_sum: weight,
        climate_is_normalized: true,
        price_table,
        nominal_vehicle_swath_m2_s,
        warnings,
    })
}

/// Validated candidate only. Root begins the real simulation with these
/// exact frozen values and the E156 permanent Freeplay/Sandbox lock.
#[derive(Clone, Debug)]
pub struct FrozenFreeplayProfile {
    balancing: Balancing,
    volume: WorldProfile,
    campaign: Option<FrozenCampaignProfile>,
    expedition: Option<ExpeditionSettings>,
    natural_reactions:Option<crate::planet::reaction_runtime::NaturalReactionSettings>,
    finite_gas:Option<crate::supply::gas_pulse::GasReservePolicy>,
    derived: Derived,
}
impl FrozenFreeplayProfile {
    pub fn balancing(&self) -> &Balancing {
        &self.balancing
    }
    pub fn volume(&self) -> &WorldProfile {
        &self.volume
    }
    pub fn campaign(&self) -> Option<&FrozenCampaignProfile> {
        self.campaign.as_ref()
    }
    pub fn expedition(&self) -> Option<&ExpeditionSettings> {
        self.expedition.as_ref()
    }
    pub fn natural_reactions(&self)->Option<&crate::planet::reaction_runtime::NaturalReactionSettings>{self.natural_reactions.as_ref()}
    pub fn finite_gas(&self)->Option<&crate::supply::gas_pulse::GasReservePolicy>{self.finite_gas.as_ref()}
    /// Conservative new-world UI preflight for E199's actual protected
    /// starter/base disk. The real layout generator still validates all
    /// region, cover and placement constraints before installation.
    pub fn expedition_preflight(&self) -> Result<(), String> {
        if self.expedition.is_none() {
            return Ok(());
        }
        let starter = &self.volume.strata.relief;
        let home = &self.balancing.homebase;
        let protected = (starter.start_korridor_radius_m + starter.start_uebergang_m)
            .max(home.deck_width_m.max(home.deck_length_m + 2. * home.ramp_length_m));
        if protected >= 0.5 * self.volume.radius_m {
            return Err(format!("E199 protected base radius {protected:.1} m must be smaller than half the planet radius ({:.1} m). Increase radius or choose the explicit no-expedition Tiny World / Only Breath preset.", self.volume.radius_m * 0.5));
        }
        Ok(())
    }
    pub fn seed(&self) -> WorldSeed {
        self.volume.seed
    }
    pub fn derived(&self) -> &Derived {
        &self.derived
    }
    /// Legacy-only consumers keep the same exact positional rules. A new
    /// expedition-aware world creation must use `into_parts_with_expedition`.
    pub fn into_parts(self) -> (Balancing, WorldProfile, Option<FrozenCampaignProfile>) {
        (self.balancing, self.volume, self.campaign)
    }
    pub fn into_parts_with_expedition(
        self,
    ) -> (
        Balancing,
        WorldProfile,
        Option<FrozenCampaignProfile>,
        Option<ExpeditionSettings>,
    ) {
        (self.balancing, self.volume, self.campaign, self.expedition)
    }
}
fn frozen(bundle: &CampaignBundle, seed: WorldSeed) -> Result<FrozenFreeplayProfile, String> {
    bundle.values.validate()?;
    let strata = bundle
        .strata
        .as_ref()
        .ok_or("Freeplay-Neuwelt benötigt [eisschichten].")?;
    strata.validate_homebase(&bundle.values.homebase)?;
    strata.validate_catalog(&bundle.values)?;
    let volume = strata.freeze(seed, &bundle.values.welt)?;
    let campaign = bundle
        .campaign
        .clone()
        .map(FrozenCampaignProfile::freeze)
        .transpose()?;
    let expedition = bundle
        .expedition
        .as_ref()
        .map(|settings| settings.validated_canonical(volume.radius_m))
        .transpose()?;
    let derived = technical(&volume, bundle)?;
    Ok(FrozenFreeplayProfile {
        balancing: bundle.values.clone(),
        volume,
        campaign,
        expedition,
        natural_reactions:bundle.natural_reactions.clone(),
        finite_gas:bundle.finite_gas.clone(),
        derived,
    })
}

/// Every edit roundtrips through the actual typed Balancing/Strata/Campaign
/// parsers. Failed candidates never modify the draft/seed/revision. Published
/// Freeze gives a separate immutable candidate; no changes to a running World.
#[derive(Clone, Debug)]
pub struct FreeplayDraft {
    seed: WorldSeed,
    table: Table,
    baseline_seed: WorldSeed,
    baseline: Table,
    candidate: FrozenFreeplayProfile,
    revision: u64,
}
impl FreeplayDraft {
    pub fn standard(seed: WorldSeed) -> Result<Self, String> {
        Self::standard_with_expedition(seed, true)
    }
    /// For an explicitly chosen small/thin Freeplay preset only. The optional
    /// frozen expansion section is absent by design, not an altered layout
    /// validator or a stock achievement/permission override.
    pub fn standard_with_expedition(seed: WorldSeed, expedition: bool) -> Result<Self, String> {
        let coverage = standard_coverage()?;
        if !coverage.complete() {
            return Err(format!(
                "Freeplay-Katalog unvollständig: {:?}, {:?}",
                coverage.missing, coverage.source_only
            ));
        }
        let mut bundle = Balancing::parse_campaign_bundle(STANDARD)?;
        if !expedition {
            bundle.expedition = None;
            bundle.natural_reactions=None;
            bundle.finite_gas=None;
        }
        Self::new(bundle, seed)
    }
    fn new(bundle: CampaignBundle, seed: WorldSeed) -> Result<Self, String> {
        let table = table_from(&bundle)?;
        let (entries, missing) = catalog_table(&table, seed);
        if let Some(e) = entries.values().find(|e| !valid_range(e)) {
            return Err(format!(
                "{}: effektiver Wert außerhalb Editor-Grenze {:?}",
                e.key, e.range
            ));
        }
        if !missing.is_empty() {
            return Err(format!("Freeplay-Katalog ohne Metadaten: {missing:?}"));
        }
        let candidate = frozen(&bundle, seed)?;
        Ok(Self {
            seed,
            baseline_seed: seed,
            baseline: table.clone(),
            table,
            candidate,
            revision: 0,
        })
    }
    /// Only call with facts of an already validated world. This is a new
    /// Freeplay candidate, not an alteration/upgrade of that saved world.
    pub fn from_frozen_copy(
        balancing: &Balancing,
        volume: &WorldProfile,
        campaign: Option<&FrozenCampaignProfile>,
    ) -> Result<Self, String> {
        // Missing in legacy saved/received worlds means absent, not current
        // local defaults. Explicit new expansion copy uses the next method.
        Self::from_frozen_copy_with_expedition(balancing, volume, campaign, None)
    }
    pub fn from_frozen_copy_with_expedition(
        balancing: &Balancing,
        volume: &WorldProfile,
        campaign: Option<&FrozenCampaignProfile>,
        expedition: Option<&ExpeditionSettings>,
    ) -> Result<Self, String> {
        let bundle = CampaignBundle {
            values: balancing.clone(),
            strata: Some(volume.strata.clone()),
            campaign: campaign.map(|c| c.settings().clone()),
            expedition: expedition.cloned(),
            natural_reactions:None,
            finite_gas:None,
        };
        let candidate = Self::new(bundle, volume.seed)?;
        if candidate.candidate.volume() != volume {
            return Err("Quell-Volumenprofil widerspricht echten Weltwerten.".into());
        }
        Ok(candidate)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn seed(&self) -> WorldSeed {
        self.seed
    }
    pub fn catalog(&self) -> BTreeMap<String, Parameter> {
        catalog_table(&self.table, self.seed).0
    }
    pub fn derived(&self) -> &Derived {
        self.candidate.derived()
    }
    pub fn freeze(&self) -> FrozenFreeplayProfile {
        self.candidate.clone()
    }
    pub fn baseline_catalog(&self) -> BTreeMap<String, Parameter> {
        catalog_table(&self.baseline, self.baseline_seed).0
    }
    fn replace(&mut self, table: Table, seed: WorldSeed) -> Result<(), String> {
        let bundle = parse_table(&table)?;
        let normalized = table_from(&bundle)?;
        let (entries, missing) = catalog_table(&normalized, seed);
        if let Some(e) = entries.values().find(|e| !valid_range(e)) {
            return Err(format!(
                "{}: effektiver Wert außerhalb Editor-Grenze {:?}",
                e.key, e.range
            ));
        }
        if !missing.is_empty() {
            return Err(format!("Unbekannte Regelpfade: {missing:?}"));
        }
        let candidate = frozen(&bundle, seed)?;
        if seed != self.seed || normalized != self.table {
            let revision = self
                .revision
                .checked_add(1)
                .ok_or("Freeplay-Entwurfsrevision erschöpft.")?;
            self.table = normalized;
            self.seed = seed;
            self.candidate = candidate;
            self.revision = revision;
        }
        Ok(())
    }
    pub fn edit_batch(&mut self, expected_revision: u64, edits: &[Edit]) -> Result<(), String> {
        if self.revision != expected_revision {
            return Err("Veralteter Freeplay-Entwurf.".into());
        }
        let catalog = self.catalog();
        let mut table = self.table.clone();
        let mut seed = self.seed;
        let mut touched = BTreeSet::new();
        for edit in edits {
            if !touched.insert(&edit.key) {
                return Err(format!("Doppelte Änderung: {}", edit.key));
            }
            let entry = catalog
                .get(&edit.key)
                .ok_or_else(|| format!("Unbekannter Profilwert: {}", edit.key))?;
            if let Some(reason) = entry.locked_reason {
                return Err(format!("{}: {reason}", edit.key));
            }
            let value = match (&edit.value, entry.range) {
                (ParameterValue::Number(x), Range::Number { min, max })
                    if x.is_finite() && *x >= min && *x <= max =>
                {
                    Value::Float(*x)
                }
                (ParameterValue::Integer(x), Range::Integer { min, max })
                    if *x >= min && *x <= max =>
                {
                    Value::Integer(*x)
                }
                (ParameterValue::Toggle(x), Range::Toggle) => Value::Boolean(*x),
                (ParameterValue::Seed(x), Range::Seed) => {
                    seed = WorldSeed(*x);
                    continue;
                }
                _ => {
                    return Err(format!(
                        "{}: falscher Typ oder außerhalb {:?}",
                        edit.key, entry.range
                    ));
                }
            };
            set_value(&mut table, &entry.path, value)?;
        }
        self.replace(table, seed)
    }
    pub fn reset_field(&mut self, key: &str) -> Result<(), String> {
        let entry = self
            .baseline_catalog()
            .remove(key)
            .ok_or_else(|| format!("Unbekannter Profilwert: {key}"))?;
        if let ParameterValue::Number(x) = &entry.value {
            for id in MaterialId::ALL {
                if key == format!("eisschichten.materialien.{}.verteilungsgewicht", id.key()) {
                    return self.set_material_weight(self.revision, id, *x);
                }
            }
            if entry.path.len() == 5
                && matches!(entry.path.get(2),Some(Part::Key(k)) if k=="habitat_gewichte")
            {
                if let (Part::Index(biome), Part::Index(kind)) = (&entry.path[3], &entry.path[4]) {
                    return self.set_habitat_weight(self.revision, *biome, *kind, *x);
                }
            }
        }
        self.edit_batch(
            self.revision,
            &[Edit {
                key: key.into(),
                value: entry.value,
            }],
        )
    }
    pub fn reset_category(&mut self, category: &str) -> Result<(), String> {
        let edits = self
            .baseline_catalog()
            .into_values()
            .filter(|e| e.category == category && e.editable())
            .map(|e| Edit {
                key: e.key,
                value: e.value,
            })
            .collect::<Vec<_>>();
        if edits.is_empty() {
            return Err(format!("Kategorie ohne editierbare Werte: {category}"));
        }
        self.edit_batch(self.revision, &edits)
    }
    pub fn reset_profile(&mut self) -> Result<(), String> {
        self.replace(self.baseline.clone(), self.baseline_seed)
    }
    /// A one-slider change of distribution weight modifies the other seven
    /// proportionally in the same validated transaction.
    pub fn set_material_weight(
        &mut self,
        revision: u64,
        id: MaterialId,
        value: f64,
    ) -> Result<(), String> {
        let weights = MaterialId::ALL.map(|k| self.candidate.volume.material(k).verteilungsgewicht);
        let next = normalized_weights(&weights, id.index(), value)?;
        let edits = MaterialId::ALL
            .into_iter()
            .zip(next)
            .map(|(k, x)| {
                Edit::number(
                    &format!("eisschichten.materialien.{}.verteilungsgewicht", k.key()),
                    x,
                )
            })
            .collect::<Vec<_>>();
        self.edit_batch(revision, &edits)
    }
    pub fn set_habitat_weight(
        &mut self,
        revision: u64,
        biome: usize,
        kind: usize,
        value: f64,
    ) -> Result<(), String> {
        let old = self
            .candidate
            .volume
            .strata
            .biome
            .habitat_gewichte
            .get(biome)
            .ok_or("Unbekanntes Biom.")?;
        let next = normalized_weights(old, kind, value)?;
        let edits = next
            .into_iter()
            .enumerate()
            .map(|(k, x)| {
                Edit::number(
                    &format!("eisschichten.biome.habitat_gewichte[{biome}][{k}]"),
                    x,
                )
            })
            .collect::<Vec<_>>();
        self.edit_batch(revision, &edits)
    }
}
fn normalized_weights<const N: usize>(
    old: &[f64; N],
    index: usize,
    value: f64,
) -> Result<[f64; N], String> {
    if N < 2 || index >= N || !(0.0..=1.0).contains(&value) {
        return Err("Gewicht muss zwischen 0 und 1 liegen.".into());
    }
    let others = old
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, x)| *x)
        .sum::<f64>();
    Ok(std::array::from_fn(|i| {
        if i == index {
            value
        } else if others > 0. {
            old[i] / others * (1. - value)
        } else {
            (1. - value) / (N - 1) as f64
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bytes(p: &FrozenFreeplayProfile) -> (Vec<u8>, Vec<u8>, Option<Vec<u8>>) {
        (
            postcard::to_stdvec(p.balancing()).unwrap(),
            postcard::to_stdvec(p.volume()).unwrap(),
            p.campaign().map(|c| c.encode().unwrap()),
        )
    }
    #[test]
    fn e157_standard_catalog_every_source_effective_value_and_intentional_lock() {
        let coverage = standard_coverage().unwrap();
        println!("E157 COVERAGE {coverage:?}");
        assert!(coverage.complete());
        assert!(coverage.source_values >= 752);
        assert!(coverage.effective_values >= coverage.source_values);
        assert!(
            coverage.locked_values > 100
                && coverage.editable_values > 300
                && coverage.unavailable_values > 0
        );
        let draft = FreeplayDraft::standard(WorldSeed(42)).unwrap();
        let fields = draft.catalog();
        assert_eq!(
            fields.len(),
            coverage.editable_values + coverage.locked_values + coverage.unavailable_values
        );
        assert!(
            fields
                .values()
                .all(|e| valid_range(e) && !e.unit.is_empty() && !e.dependencies.is_empty())
        );
        assert!(fields["welt.radius_m"].editable());
        assert_eq!(fields["homebase.deck_height_m"].timing, Timing::Locked);
        assert!(
            fields["homebase.deck_height_m"]
                .reason_text(crate::preferences::LocalLanguage::De)
                .is_some()
        );
        assert!(!fields["werkzeuge.atem.projektil"].editable());
        assert_eq!(
            fields["werkzeuge.atem.projektil"].value,
            ParameterValue::Unavailable
        );
        assert_eq!(
            fields["kampagne.folgeplaneten.planeten.nordlicht.mittlere_temperatur_k"].timing,
            Timing::Locked
        );
        assert!(draft.derived().climate_is_normalized);
        assert_eq!(
            draft.derived().actual_field_count,
            PlanetGrid::checked_field_count(2000., 10000.).unwrap()
        );
        assert_eq!(draft.derived().starter_total_mm, 60);
        assert_eq!(
            draft.derived().nominal_vehicle_swath_m2_s["unimog"][0][0],
            5. * 13.
        );
    }

    #[test]
    fn e157_expedition_leaves_locked_roundtrip_and_explicit_frozen_copy() {
        let mut draft = FreeplayDraft::standard(WorldSeed(42)).unwrap();
        let entries = draft.catalog();
        let new = entries
            .values()
            .filter(|e| e.key.starts_with("expedition."))
            .collect::<Vec<_>>();
        assert_eq!(new.len(), 123);
        assert!(new.iter().all(|e| e.timing == Timing::Locked
            && !e.editable()
            && !e.unit.is_empty()
            && !e.dependencies.is_empty()
            && e.locked_reason == Some(EXPEDITION_LOCK)));
        let stock = draft.freeze().expedition().unwrap().clone();
        let before = bytes(&draft.freeze());
        assert!(
            draft
                .edit_batch(
                    0,
                    &[Edit::number(
                        "expedition.achievements.mundgeruch_direct_m3",
                        1.
                    )]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 0);
        assert_eq!(bytes(&draft.freeze()), before);
        draft.edit_batch(0, &[Edit::seed(43)]).unwrap();
        let frozen = draft.freeze();
        assert_eq!(frozen.expedition(), Some(&stock));
        let explicit = FreeplayDraft::from_frozen_copy_with_expedition(
            frozen.balancing(),
            frozen.volume(),
            frozen.campaign(),
            frozen.expedition(),
        )
        .unwrap();
        assert_eq!(explicit.freeze().expedition(), Some(&stock));
        assert_eq!(bytes(&explicit.freeze()), bytes(&frozen));
        let legacy =
            FreeplayDraft::from_frozen_copy(frozen.balancing(), frozen.volume(), frozen.campaign())
                .unwrap();
        assert!(legacy.freeze().expedition().is_none());
        assert_eq!(bytes(&legacy.freeze()), bytes(&frozen));
        let (_, _, _, exp) = explicit.freeze().into_parts_with_expedition();
        assert_eq!(exp, Some(stock));
        assert!(standard_coverage().unwrap().complete());
    }
    #[test]
    fn e157_atomic_world_edits_and_resets_never_touch_official_toml_or_published_profile() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/balancing.toml");
        let unchanged = std::fs::read(&path).unwrap();
        let mut draft = FreeplayDraft::standard(WorldSeed(77)).unwrap();
        let initial = bytes(&draft.freeze());
        draft
            .edit_batch(
                0,
                &[
                    Edit::number("welt.radius_m", 1000.),
                    Edit::number("welt.hex_ziel_m2", 3000.),
                    Edit::number("bewegung.schwerkraft_m_pro_s2", 5.),
                    Edit::seed(u64::MAX),
                ],
            )
            .unwrap();
        assert_eq!(draft.revision(), 1);
        assert_eq!(draft.seed(), WorldSeed(u64::MAX));
        assert_eq!(
            draft.derived().actual_field_count,
            PlanetGrid::checked_field_count(1000., 3000.).unwrap()
        );
        let published = draft.freeze();
        assert_eq!(published.balancing().welt.radius_m, 1000.);
        assert_eq!(published.volume().radius_m, 1000.);
        assert_eq!(published.volume().seed, WorldSeed(u64::MAX));
        assert!(
            draft
                .edit_batch(0, &[Edit::number("welt.radius_m", 1200.)])
                .is_err()
        );
        draft
            .set_material_weight(draft.revision(), MaterialId::Snow, 0.5)
            .unwrap();
        assert!((draft.derived().material_weight_sum - 1.).abs() < 1e-10);
        assert_eq!(
            draft
                .freeze()
                .volume()
                .material(MaterialId::Snow)
                .verteilungsgewicht,
            0.5
        );
        draft
            .reset_field("eisschichten.materialien.schnee.verteilungsgewicht")
            .unwrap();
        assert!((draft.derived().material_weight_sum - 1.).abs() < 1e-10);
        assert!(
            (draft
                .freeze()
                .volume()
                .material(MaterialId::Snow)
                .verteilungsgewicht
                - 0.22)
                .abs()
                < 1e-12
        );
        draft
            .set_habitat_weight(draft.revision(), 0, 1, 0.6)
            .unwrap();
        assert!(
            (draft.freeze().volume().strata.biome.habitat_gewichte[0]
                .iter()
                .sum::<f64>()
                - 1.)
                .abs()
                < 1e-10
        );
        draft
            .reset_field("eisschichten.biome.habitat_gewichte[0][1]")
            .unwrap();
        assert!((draft.freeze().volume().strata.biome.habitat_gewichte[0][1] - 0.25).abs() < 1e-12);
        draft.reset_category("planet").unwrap();
        assert_eq!(draft.seed(), WorldSeed(77));
        assert_eq!(draft.freeze().volume().radius_m, 2000.);
        draft.reset_profile().unwrap();
        assert_eq!(bytes(&draft.freeze()), initial);
        assert_eq!(published.volume().radius_m, 1000.); // copy unaffected by later draft edits
        assert_eq!(std::fs::read(path).unwrap(), unchanged);
    }

    #[test]
    fn e157_invalid_finite_grid_dependencies_and_unknowns_are_atomic() {
        let mut draft = FreeplayDraft::standard(WorldSeed(1)).unwrap();
        let original = bytes(&draft.freeze());
        for edits in [
            vec![Edit::number("welt.radius_m", f64::NAN)],
            vec![Edit::number("wirtschaft.startgeld", f64::INFINITY)],
            vec![Edit::number("welt.hex_ziel_m2", 50.)], // real grid exceeds its 100k bound
            vec![Edit::number("bewegung.schwerkraft_m_pro_s2", 20.)], // jetpack would not lift
            vec![Edit::number(
                "eisschichten.materialien.schnee.verteilungsgewicht",
                0.9,
            )], // weight sum
            vec![Edit::number("eisschichten.bewuchs.abstand_m", 0.1)], // violates minimum spacing
            vec![Edit::number("homebase.deck_height_m", 3.)],
            vec![Edit::number("werkzeuge.atem.projektil", 1.)],
            vec![Edit::number("not_a_real_field", 1.)],
            vec![
                Edit::number("wirtschaft.startgeld", 2.),
                Edit::number("wirtschaft.startgeld", 3.),
            ],
        ] {
            assert!(
                draft.edit_batch(0, &edits).is_err(),
                "unexpected acceptance {edits:?}"
            );
            assert_eq!(draft.revision(), 0);
            assert_eq!(bytes(&draft.freeze()), original);
        }
        // Both valid dependent values may be changed atomically.
        draft
            .edit_batch(
                0,
                &[
                    Edit::number("bewegung.schwerkraft_m_pro_s2", 20.),
                    Edit::number("jetpack.schub_m_pro_s2", 35.),
                ],
            )
            .unwrap();
        assert_eq!(
            draft.freeze().balancing().bewegung.schwerkraft_m_pro_s2,
            20.
        );
        let mut changed = draft.table.clone();
        changed.insert("unclassified_value".into(), Value::Float(1.));
        assert_eq!(
            catalog_table(&changed, draft.seed()).1,
            vec!["unclassified_value"]
        );
        assert!(parse_table(&changed).is_err());
    }

    #[test]
    fn e157_frozen_candidate_starts_real_small_volume_and_matches_seed_landmarks() {
        use crate::{game::home_base::HomeBase, planet::volume_round::VolumeRound};
        use bevy::math::DVec3;
        let mut draft = FreeplayDraft::standard(WorldSeed(88)).unwrap();
        draft
            .edit_batch(
                0,
                &[
                    Edit::number("welt.radius_m", 120.),
                    Edit::number("welt.hex_ziel_m2", 1500.),
                    Edit::number("eisschichten.relief.kueste_hoehe_m", -2.),
                ],
            )
            .unwrap();
        let frozen = draft.freeze();
        let grid = PlanetGrid::new(frozen.volume().radius_m, frozen.volume().hex_ziel_m2);
        assert_eq!(grid.len(), frozen.derived().actual_field_count);
        let home = HomeBase::preview(&grid, &frozen.balancing().homebase);
        let round = VolumeRound::new(frozen.volume().clone(), &grid, &home).unwrap();
        let copy =
            FreeplayDraft::from_frozen_copy(frozen.balancing(), frozen.volume(), frozen.campaign())
                .unwrap();
        assert_eq!(bytes(&copy.freeze()), bytes(&frozen));
        let other = VolumeRound::new(copy.freeze().volume().clone(), &grid, &home).unwrap();
        for direction in [DVec3::X, DVec3::Y, DVec3::Z, home.anchor] {
            let a = round.sample_full(&grid, direction).unwrap();
            let b = other.sample_full(&grid, direction).unwrap();
            assert_eq!(
                a.surface.ground_radius_m.to_bits(),
                b.surface.ground_radius_m.to_bits()
            );
            assert_eq!(
                a.surface.outer_radius_m.to_bits(),
                b.surface.outer_radius_m.to_bits()
            );
            assert_eq!(a.surface.material, b.surface.material);
        }
    }
}
