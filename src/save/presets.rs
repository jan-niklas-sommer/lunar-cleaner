//! E160: parameter-only, versioned Freeplay files. Never deserialize a save,
//! account, wallet, research progress, permissions, mode ID or local settings.
use crate::{
    balancing::{
        freeplay::{Edit, FreeplayDraft, Parameter, ParameterValue, Range},
        strata::{MaterialId, ToolFamily, WorldSeed},
    },
    preferences::LocalLanguage,
    test_world::Context,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use toml::Value;

pub const VERSION: u32 = 2;
pub const MAX_PRESET_BYTES: usize = 128 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetKind {
    CozyPlanet,
    HardcoreGlacier,
    Millionaire,
    TinyWorld,
    IceGiant,
    LowGravity,
    AutomationHeaven,
    OnlyBreath,
}
impl PresetKind {
    pub const ALL: [Self; 8] = [
        Self::CozyPlanet,
        Self::HardcoreGlacier,
        Self::Millionaire,
        Self::TinyWorld,
        Self::IceGiant,
        Self::LowGravity,
        Self::AutomationHeaven,
        Self::OnlyBreath,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::CozyPlanet => "cozy-planet",
            Self::HardcoreGlacier => "hardcore-glacier",
            Self::Millionaire => "millionaire",
            Self::TinyWorld => "tiny-world",
            Self::IceGiant => "ice-giant",
            Self::LowGravity => "low-gravity",
            Self::AutomationHeaven => "automation-heaven",
            Self::OnlyBreath => "only-breath",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::CozyPlanet => "Cozy Planet",
            Self::HardcoreGlacier => "Hardcore Glacier",
            Self::Millionaire => "Millionaire",
            Self::TinyWorld => "Tiny World",
            Self::IceGiant => "Ice Giant",
            Self::LowGravity => "Low Gravity",
            Self::AutomationHeaven => "Automation Heaven",
            Self::OnlyBreath => "Only Breath",
        }
    }
    pub fn expedition_enabled(self) -> bool {
        !matches!(self, Self::TinyWorld | Self::OnlyBreath)
    }
    pub fn description(self, l: LocalLanguage) -> &'static str {
        match self{
            Self::CozyPlanet=>l.text("Kleinere Welt, sanftere Eissorten, mehr Startgeld und längerer Tag.","Smaller world, gentler ice, more starting credits and longer days."),
            Self::HardcoreGlacier=>l.text("Großer, tiefer und wärmehungriger Gletscher; kleinere Feldboni.","Large, deep, heat-hungry glacier with smaller field bonuses."),
            Self::Millionaire=>l.text("Genau 1.000.000 Startcredits. Preise und Konto bleiben echte endliche Werte.","Exactly 1,000,000 starting credits. Prices and balance stay finite and real."),
            Self::TinyWorld=>l.text("100 m Radius, 500 m² Zielfeld, echte Homebase. Keine Expeditionsfunde: der geschützte Startbereich ist für diese Welt zu groß.","100 m radius, 500 m² target field, actual homebase. No expedition finds: the protected startup region is too large for this world."),
            Self::IceGiant=>l.text("4 km Radius, deutlich dickere polare Eisschichten und große Felder.","4 km radius, much thicker polar ice and large fields."),
            Self::LowGravity=>l.text("2,45 m/s² Gravitation, angepasste Sprunghöhe und Jetpack-Schub.","2.45 m/s² gravity, adjusted jump height and jetpack thrust."),
            Self::AutomationHeaven=>l.text("Günstigere, leistungsfähigere Roboter und Versorgung; keine erfundene unbegrenzte Flotte.","Cheaper, stronger robots and supply; no fictitious unlimited fleet."),
            Self::OnlyBreath=>l.text("Nur Atem erzeugt Abtrag: echte Wärmeeffizienz aller anderen Familien 0. Dünne atmungsaktive Schichten. Keine Expeditionsfunde in dieser winzigen, dünn vereisten Welt. Andere Geräte können noch kaufbar sein, schmelzen aber kein Eis.","Only Breath removes ice: actual thermal efficiency of every other family is 0. Thin, breath-meltable layers. No expedition finds in this tiny, thin-ice world. Other gear may still be purchasable but cannot thaw ice."),
        }
    }
}
fn number(catalog: &BTreeMap<String, Parameter>, key: &str) -> Result<f64, String> {
    match catalog.get(key).map(|p| &p.value) {
        Some(ParameterValue::Number(x)) => Ok(*x),
        _ => Err(format!("{key}: expected canonical numeric parameter")),
    }
}
fn add(edits: &mut Vec<Edit>, pairs: &[(&str, f64)]) {
    edits.extend(pairs.iter().map(|(key, n)| Edit::number(key, *n)));
}
/// A named preset is a precise transaction against today's typed canonical
/// catalogue, not a local overlay of shop/save state. The seed belongs to
/// the user's new world and is passed explicitly; nothing touches global TOML.
pub fn build(kind: PresetKind, seed: WorldSeed) -> Result<FreeplayDraft, String> {
    let mut draft = FreeplayDraft::standard_with_expedition(seed, kind.expedition_enabled())?;
    let c = draft.catalog();
    let mut edits = Vec::new();
    match kind {
        PresetKind::CozyPlanet => {
            add(
                &mut edits,
                &[
                    ("welt.radius_m", 1000.),
                    ("welt.hex_ziel_m2", 15_000.),
                    ("wirtschaft.startgeld", 100.),
                    ("wirtschaft.bonus_grundwert", 150.),
                    ("wirtschaft.bonus_anstieg", 35.),
                    ("kampagne.tag_nacht.tageslaenge_s", 900.),
                    ("jetpack.reserve_s", 7.),
                ],
            );
            for id in MaterialId::ALL {
                let k = format!("eisschichten.materialien.{}.waerme_pro_m3", id.key());
                edits.push(Edit::number(&k, number(&c, &k)? * 0.65));
            }
        }
        PresetKind::HardcoreGlacier => {
            add(
                &mut edits,
                &[
                    ("welt.radius_m", 2500.),
                    ("welt.hex_ziel_m2", 10_000.),
                    ("wirtschaft.bonus_grundwert", 75.),
                    ("wirtschaft.bonus_anstieg", 10.),
                    ("eisschichten.verteilung.max_saeule_m", 32.),
                ],
            );
            for id in MaterialId::ALL {
                for (field, factor) in [("dicke_max_m", 1.25), ("waerme_pro_m3", 1.25)] {
                    let k = format!("eisschichten.materialien.{}.{field}", id.key());
                    edits.push(Edit::number(&k, number(&c, &k)? * factor));
                }
            }
        }
        PresetKind::Millionaire => add(&mut edits, &[("wirtschaft.startgeld", 1_000_000.)]),
        PresetKind::TinyWorld => add(
            &mut edits,
            &[("welt.radius_m", 100.), ("welt.hex_ziel_m2", 500.)],
        ),
        PresetKind::IceGiant => {
            add(
                &mut edits,
                &[
                    ("welt.radius_m", 4000.),
                    ("welt.hex_ziel_m2", 22_000.),
                    ("eisschichten.verteilung.max_saeule_m", 40.),
                    ("eisschichten.verteilung.polar_dickenfaktor", 3.),
                ],
            );
            for id in MaterialId::ALL {
                let k = format!("eisschichten.materialien.{}.dicke_max_m", id.key());
                edits.push(Edit::number(&k, number(&c, &k)? * 1.5));
            }
        }
        PresetKind::LowGravity => add(
            &mut edits,
            &[
                ("bewegung.schwerkraft_m_pro_s2", 2.45),
                ("bewegung.sprung_hoehe_m", 1.8),
                ("jetpack.schub_m_pro_s2", 8.),
            ],
        ),
        PresetKind::AutomationHeaven => add(
            &mut edits,
            &[
                ("wirtschaft.startgeld", 150.),
                ("automatisierung.kleiner_roboter.preis", 300.),
                ("automatisierung.grosser_roboter.preis", 2500.),
                ("automatisierung.kleiner_roboter.breite_m", 2.),
                ("automatisierung.grosser_roboter.breite_m", 5.),
                ("automatisierung.kleiner_roboter.tempo_m_pro_s", 3.),
                ("automatisierung.grosser_roboter.tempo_m_pro_s", 6.),
                ("versorgung.pipeline_preis_pro_m", 0.5),
            ],
        ),
        PresetKind::OnlyBreath => {
            // A real freeze of the heat table disables *all* non-breath
            // melting, including machines and robots, rather than hiding icons
            // or charging a fictitious huge price. A hard action/shop gate is
            // separate and cannot be claimed until centrally implemented.
            add(
                &mut edits,
                &[
                    ("welt.radius_m", 100.),
                    ("welt.hex_ziel_m2", 500.),
                    ("werkzeuge.atem.m2_pro_s", 5.),
                    ("werkzeuge.atem.reichweite_m", 3.),
                    ("werkzeuge.atem.intervall_s", 0.5),
                    ("eisschichten.thermal.handwerkzeug_tiefe_m.atem", 0.12),
                ],
            );
            for id in MaterialId::ALL {
                let base = format!("eisschichten.materialien.{}", id.key());
                add(
                    &mut edits,
                    &[
                        (&format!("{base}.dicke_min_m"), 0.01),
                        (&format!("{base}.dicke_max_m"), 0.08),
                        (&format!("{base}.waerme_pro_m3"), 1.),
                    ],
                );
                for family in ToolFamily::ALL {
                    edits.push(Edit::number(
                        &format!("{base}.effizienz.{}", family.key()),
                        if family == ToolFamily::Breath { 1. } else { 0. },
                    ));
                }
            }
            for i in 0..8 {
                edits.push(Edit::number(
                    &format!("eisschichten.tiefgletscher[{i}].dicke_m"),
                    0.04,
                ));
            }
        }
    }
    draft.edit_batch(draft.revision(), &edits)?;
    draft.freeze().expedition_preflight()?;
    Ok(draft)
}

/// Only primitive typed parameters in a map keyed by the stable schema.
/// The complete effective *editable* set is required: omissions, stale
/// versions and unknown/locked keys fail rather than reintroduce defaults.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    // Required in v2. V1 had no selector and means canonical stock, subject
    // to exact schema compatibility. This is a new-world parameter only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expedition_enabled: Option<bool>,
    rule_schema: String,
    parameters: BTreeMap<String, Value>,
}
fn schema(draft: &FreeplayDraft) -> String {
    // Stable technical fingerprint of the catalogue and its locked values;
    // not a user identity, an authorization or a cryptographic claim.
    let mut h = 0xcbf29ce484222325u64;
    for p in draft.catalog().into_values() {
        let entry = format!(
            "{}\n{:?}\n{:?}\n{}\n{:?}\n",
            p.key,
            p.range,
            p.timing,
            p.unit,
            if p.editable() { None } else { Some(p.value) }
        );
        for b in entry.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}
fn map(draft: &FreeplayDraft) -> Result<BTreeMap<String, Value>, String> {
    let mut params = BTreeMap::new();
    for p in draft.catalog().into_values().filter(Parameter::editable) {
        let v = match p.value {
            ParameterValue::Number(n) if n.is_finite() => Value::Float(n),
            ParameterValue::Integer(n) => Value::Integer(n),
            ParameterValue::Toggle(n) => Value::Boolean(n),
            // TOML integer is signed 64-bit; keep the exact world seed decimal.
            ParameterValue::Seed(n) => Value::String(n.to_string()),
            _ => return Err(format!("{}: not an exportable rule parameter", p.key)),
        };
        params.insert(p.key, v);
    }
    Ok(params)
}
pub fn export_text(draft: &FreeplayDraft) -> Result<String, String> {
    draft.freeze().expedition_preflight()?;
    let doc = Document {
        version: VERSION,
        expedition_enabled: Some(draft.freeze().expedition().is_some()),
        rule_schema: schema(draft),
        parameters: map(draft)?,
    };
    let text = toml::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    if text.len() > MAX_PRESET_BYTES {
        return Err("preset exceeds byte limit".into());
    }
    Ok(text)
}
pub fn import_text(bytes: &[u8]) -> Result<FreeplayDraft, String> {
    if bytes.len() > MAX_PRESET_BYTES {
        return Err("preset exceeds 128 KiB".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "preset must be UTF-8 TOML")?;
    let doc: Document = toml::from_str(text).map_err(|e| e.to_string())?;
    let expedition = match (doc.version, doc.expedition_enabled) {
        (1, None) => true,
        (VERSION, Some(enabled)) => enabled,
        (VERSION, None) => return Err("expedition_enabled: explicit boolean required in v2".into()),
        (1, Some(_)) => return Err("expedition_enabled: v1 did not support selector; use v2".into()),
        (v, _) => return Err(format!("version: unsupported preset schema {v}")),
    };
    let seed = doc
        .parameters
        .get("seed")
        .and_then(Value::as_str)
        .ok_or("seed: exact decimal string required")?;
    if seed.is_empty() || !seed.as_bytes().iter().all(u8::is_ascii_digit) {
        return Err("seed: unsigned decimal string required".into());
    }
    let seed = WorldSeed(seed.parse::<u64>().map_err(|_| "seed: outside u64")?);
    let mut draft = FreeplayDraft::standard_with_expedition(seed, expedition)?;
    if draft.freeze().expedition().is_some() != expedition {
        return Err("expedition_enabled: canonical expansion unavailable".into());
    }
    if doc.rule_schema != schema(&draft) {
        return Err("rule_schema: locked rules or parameter catalogue no longer match; explicit migration required".into());
    }
    let catalog = draft.catalog();
    let expected = catalog
        .values()
        .filter(|p| p.editable())
        .map(|p| p.key.clone())
        .collect::<BTreeSet<_>>();
    for key in doc.parameters.keys() {
        if !expected.contains(key) {
            return Err(format!("{key}: unknown, non-parameter or locked key"));
        }
    }
    for key in &expected {
        if !doc.parameters.contains_key(key) {
            return Err(format!("{key}: required effective parameter missing"));
        }
    }
    let mut edits = Vec::new();
    for (key, value) in doc.parameters {
        let p = &catalog[&key];
        let value = match (p.range, value) {
            (Range::Seed, Value::String(_)) => ParameterValue::Seed(seed.0),
            (Range::Number { .. }, Value::Float(x)) if x.is_finite() => ParameterValue::Number(x),
            (Range::Number { .. }, Value::Integer(x)) if x.unsigned_abs() <= 1u64 << 53 => {
                ParameterValue::Number(x as f64)
            }
            (Range::Integer { .. }, Value::Integer(x)) => ParameterValue::Integer(x),
            (Range::Toggle, Value::Boolean(x)) => ParameterValue::Toggle(x),
            _ => return Err(format!("{key}: invalid or non-finite typed value")),
        };
        if value != p.value {
            edits.push(Edit { key, value });
        }
    }
    draft.edit_batch(draft.revision(), &edits)?;
    draft.freeze().expedition_preflight()?;
    Ok(draft)
}
/// Local user-selected path. For a marked test profile, canonical directory
/// containment remains mandatory even though this is not an .eis save.
fn check_path(path: &Path, ctx: &Context, write: bool) -> Result<std::path::PathBuf, String> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_none_or(|s| !s.eq_ignore_ascii_case("toml"))
    {
        return Err("preset path must end in .toml".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).map_err(|e| format!("preset directory: {e}"))?;
    if ctx.is_isolated() {
        let root = ctx
            .data_root()
            .ok_or("isolated preset profile directory unavailable")?;
        let root = fs::canonicalize(root).map_err(|e| format!("isolated preset directory: {e}"))?;
        if !parent.starts_with(root) {
            return Err("preset path leaves marked isolated profile".into());
        }
    }
    let path = parent.join(path.file_name().ok_or("preset filename missing")?);
    match fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_file() => {
            Err("preset path must be a regular file, not a link".into())
        }
        Ok(_) if write => Err("preset export never overwrites an existing file".into()),
        Ok(_) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && write => Ok(path),
        Err(e) => Err(format!("preset file: {e}")),
    }
}
pub fn read_preview(path: &Path, ctx: &Context) -> Result<FreeplayDraft, String> {
    let checked = check_path(path, ctx, false)?;
    let f = File::open(checked).map_err(|e| format!("preset file: {e}"))?;
    let mut bytes = Vec::new();
    f.take((MAX_PRESET_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("preset read: {e}"))?;
    import_text(&bytes)
}
pub fn write_new(path: &Path, ctx: &Context, draft: &FreeplayDraft) -> Result<(), String> {
    let text = export_text(draft)?;
    let checked = check_path(path, ctx, true)?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(checked)
        .map_err(|e| format!("preset create: {e}"))?;
    f.write_all(text.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("preset write incomplete: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::home_base::HomeBase,
        planet::{grid::PlanetGrid, volume_round::VolumeRound},
    };
    use bevy::math::DVec3;
    #[test]
    fn e160_all_eight_exact_effective_roundtrip_and_real_generator() {
        for kind in PresetKind::ALL {
            let d = build(kind, WorldSeed(u64::MAX - 5))
                .unwrap_or_else(|e| panic!("{}: {e}", kind.name()));
            let text = export_text(&d).unwrap();
            assert!(text.len() < MAX_PRESET_BYTES);
            let restored = import_text(text.as_bytes()).unwrap();
            assert_eq!(map(&d).unwrap(), map(&restored).unwrap(), "{kind:?}");
            let a = d.freeze();
            let b = restored.freeze();
            assert_eq!(a.volume(), b.volume());
            assert_eq!(a.campaign(), b.campaign());
            assert_eq!(a.expedition(), b.expedition());
            assert_eq!(a.expedition().is_some(), kind.expedition_enabled());
            assert_eq!(
                postcard::to_stdvec(a.balancing()).unwrap(),
                postcard::to_stdvec(b.balancing()).unwrap()
            );
            assert_eq!(a.seed(), WorldSeed(u64::MAX - 5));
            let values = b.balancing();
            let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
            let home = HomeBase::preview(&grid, &values.homebase);
            let volume = VolumeRound::new(b.volume().clone(), &grid, &home).unwrap();
            assert_eq!(grid.len(), b.derived().actual_field_count);
            for dir in [home.anchor, -home.anchor, DVec3::X, DVec3::Y, DVec3::Z] {
                let s = volume.sample_full(&grid, dir).unwrap();
                assert!(s.surface.remaining_m.is_finite() && s.surface.remaining_m >= 0.);
            }
            if kind == PresetKind::Millionaire {
                assert_eq!(values.wirtschaft.startgeld, 1_000_000.);
            }
        }
    }
    #[test]
    fn e160_tiny_templates_explicit_absent_expedition_roundtrip_and_actual_world_start() {
        use crate::{session::{LocalRoundPlan,SessionPlugin,Role,ReplicateAppExt,mode::{ModeRecord,WorldMode}},
            planet::ice::IceWorld,economy::ledger::Ledger,shop::Inventory,vehicles::fleet::Fleet};
        use bevy::prelude::*;
        let canonical=FreeplayDraft::standard(WorldSeed(42)).unwrap();
        assert!(canonical.freeze().expedition().is_some(),"stock ordinary expedition unchanged");
        let mut infeasible=canonical.clone();
        infeasible.edit_batch(infeasible.revision(),&[Edit::number("welt.radius_m",100.),Edit::number("welt.hex_ziel_m2",500.)]).unwrap();
        assert!(infeasible.freeze().expedition_preflight().unwrap_err().contains("protected base"));
        assert!(export_text(&infeasible).is_err());
        for kind in [PresetKind::TinyWorld,PresetKind::OnlyBreath]{
            let d=build(kind,WorldSeed(42)).unwrap();
            let text=export_text(&d).unwrap();
            let doc:Document=toml::from_str(&text).unwrap();
            assert_eq!(doc.expedition_enabled,Some(false));
            assert_eq!(doc.version,VERSION);
            let restored=import_text(text.as_bytes()).unwrap();
            let f=restored.freeze();
            assert!(f.expedition().is_none()&&f.expedition_preflight().is_ok());
            let mut a=App::new();
            a.add_plugins((MinimalPlugins,bevy::state::app::StatesPlugin,SessionPlugin))
                .insert_resource(crate::test_world::Context::default())
                .replicate::<Ledger>("konto").replicate::<Inventory>("bestand").replicate::<Fleet>("flotte");
            let plan=LocalRoundPlan::prepare_mode(f.clone(),WorldMode::Freeplay,crate::test_world::for_world(a.world())).unwrap();
            plan.install(a.world_mut(),Role::Solo).unwrap();
            a.world_mut().run_schedule(StateTransition);
            assert_eq!(a.world().resource::<IceWorld>().volume().unwrap().profile,*f.volume());
            assert!(!a.world().resource::<ModeRecord>().prospectively_eligible());
            assert!(!a.world().contains_resource::<crate::balancing::campaign::ExpeditionSettings>());
            // Versioned selector is not a permission and may not silently be
            // omitted or changed while the technical schema stays identical.
            let mut bad:Document=toml::from_str(&text).unwrap();
            bad.expedition_enabled=None;
            assert!(import_text(toml::to_string(&bad).unwrap().as_bytes()).unwrap_err().contains("expedition_enabled"));
            bad.expedition_enabled=Some(true);
            assert!(import_text(toml::to_string(&bad).unwrap().as_bytes()).unwrap_err().contains("rule_schema"));
        }
        let text=export_text(&canonical).unwrap();
        let mut v1:Document=toml::from_str(&text).unwrap();
        v1.version=1; v1.expedition_enabled=None;
        let reread=import_text(toml::to_string(&v1).unwrap().as_bytes()).unwrap().freeze();
        assert_eq!(reread.expedition(),canonical.freeze().expedition());
    }
    #[test]
    fn e160_only_breath_real_thermal_pipeline_blocks_every_other_family() {
        use crate::{
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let candidate = build(PresetKind::OnlyBreath, WorldSeed(69))
            .unwrap()
            .freeze();
        for id in MaterialId::ALL {
            for family in ToolFamily::ALL {
                assert_eq!(
                    candidate.volume().material(id).efficiency(family),
                    if family == ToolFamily::Breath { 1. } else { 0. }
                );
            }
        }
        let b = candidate.balancing();
        let grid = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &b.homebase);
        let mut round = VolumeRound::new(candidate.volume().clone(), &grid, &home).unwrap();
        let dir = crate::tools::use_tool::travel(home.anchor, home.forward, 25., grid.radius());
        let mut ledger = Ledger::default();
        for family in ToolFamily::ALL
            .into_iter()
            .filter(|f| *f != ToolFamily::Breath)
        {
            let h = ThermalHit {
                family,
                energy_uj: 200_000,
            };
            round
                .process(
                    &grid,
                    b,
                    &mut ledger,
                    &[VolumeHit {
                        surface: SurfaceHit {
                            cause: Cause::Player(PlayerId::HOST),
                            shape: HitShape::Disc {
                                center: dir,
                                radius_m: 0.07,
                            },
                            thermal: Some(h),
                            max_area_m2: None,
                        },
                        thermal: h,
                    }],
                )
                .unwrap();
        }
        assert_eq!(round.removed_m3(), 0.);
        assert_eq!(ledger.earned, 0.);
        let h = ThermalHit {
            family: ToolFamily::Breath,
            energy_uj: 200_000,
        };
        round
            .process(
                &grid,
                b,
                &mut ledger,
                &[VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: dir,
                            radius_m: 0.07,
                        },
                        thermal: Some(h),
                        max_area_m2: None,
                    },
                    thermal: h,
                }],
            )
            .unwrap();
        assert!(round.removed_m3() > 0. && ledger.earned > 0.);
    }
    #[test]
    fn e160_import_rejects_unknown_locked_missing_nonfinite_and_bad_version() {
        let d = build(PresetKind::LowGravity, WorldSeed(u64::MAX)).unwrap();
        let text = export_text(&d).unwrap();
        let original: Document = toml::from_str(&text).unwrap();
        for key in [
            "wallet",
            "permissions",
            "eisschichten.generator_version",
            "player.account",
        ] {
            let mut doc: Document = toml::from_str(&text).unwrap();
            doc.parameters.insert(key.into(), Value::Integer(1));
            let error = import_text(toml::to_string(&doc).unwrap().as_bytes()).unwrap_err();
            assert!(error.contains(key), "{error}");
        }
        let mut doc: Document = toml::from_str(&text).unwrap();
        doc.parameters.remove("welt.radius_m");
        assert!(
            import_text(toml::to_string(&doc).unwrap().as_bytes())
                .unwrap_err()
                .contains("welt.radius_m")
        );
        let mut doc: Document = toml::from_str(&text).unwrap();
        doc.parameters
            .insert("wirtschaft.startgeld".into(), Value::Float(f64::INFINITY));
        assert!(import_text(toml::to_string(&doc).unwrap().as_bytes()).is_err());
        let mut doc: Document = toml::from_str(&text).unwrap();
        doc.version = 99;
        assert!(
            import_text(toml::to_string(&doc).unwrap().as_bytes())
                .unwrap_err()
                .contains("version")
        );
        let mut doc: Document = toml::from_str(&text).unwrap();
        doc.rule_schema = "different".into();
        assert!(
            import_text(toml::to_string(&doc).unwrap().as_bytes())
                .unwrap_err()
                .contains("rule_schema")
        );
        assert!(import_text(&vec![b'x'; MAX_PRESET_BYTES + 1]).is_err());
        assert_eq!(map(&d).unwrap(), original.parameters);
    }
    #[test]
    fn e160_explicit_local_file_never_overwrites_or_escapes_test_profile() {
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Sandbox);
        let ctx = f.context();
        let path = ctx.data_root().unwrap().join("E160-only-parameters.toml");
        let d = build(PresetKind::TinyWorld, WorldSeed(12)).unwrap();
        write_new(&path, &ctx, &d).unwrap();
        let original = fs::read(&path).unwrap();
        assert_eq!(
            map(&read_preview(&path, &ctx).unwrap()).unwrap(),
            map(&d).unwrap()
        );
        assert!(write_new(&path, &ctx, &d).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(
            write_new(
                &std::env::temp_dir().join("E160-outside-test-profile.toml"),
                &ctx,
                &d
            )
            .is_err()
        );
    }
}
