//! E113: optional, typed campaign settings at the TOML boundary.
//!
//! The positional Balancing DTO and existing session/V4 wire contracts stay
//! byte-identical. Freeze/persist this *separate* validated object with the
//! future campaign DTO; a joining client must not reload local prices.
use super::{Balancing, Check, catalog, strata::StrataSettings};
use crate::{
    models::discoveries::asset_spec,
    planet::{discoveries::DiscoveryConfig, grid::PlanetGrid},
    session::types::UpgradePath,
    stats::achievements::AchievementThresholds,
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug)]
pub struct CampaignBundle {
    pub values: Balancing,
    pub strata: Option<StrataSettings>,
    pub campaign: Option<CampaignSettings>,
    /// Independent expansion config. None is an actual old TOML, never a default.
    pub expedition: Option<ExpeditionSettings>,
    pub natural_reactions: Option<crate::planet::reaction_runtime::NaturalReactionSettings>,
    pub finite_gas:Option<crate::supply::gas_pulse::GasReservePolicy>,
}
impl CampaignBundle {
    pub fn require_campaign(&self) -> Result<&CampaignSettings, String> {
        self.campaign
            .as_ref()
            .ok_or_else(|| "kampagne: fehlt; erst ein explizites Kampagnenprofil laden".into())
    }

    pub fn require_expedition(&self) -> Result<&ExpeditionSettings, String> {
        self.expedition.as_ref().ok_or_else(||"expedition: fehlt; nur ein explizit konfiguriertes neues Expeditionsprofil aktivieren".into())
    }
    /// Explicit local playtest profile switch. It replaces only the optional
    /// new campaign settings, not established tool/vehicle/economy prices.
    /// This is used only before creation of a new campaign. Never re-read on
    /// a received snapshot or to change an already running campaign.
    pub fn with_campaign_profile(mut self, path: impl AsRef<Path>) -> Result<Self, String> {
        self.campaign = Some(CampaignSettings::load_fragment(path)?);
        Ok(self)
    }
}

/// E199/E163 optional separate design configuration. Do not insert this in
/// the positional legacy Balancing/CampaignSettings/FrozenCampaignProfile.
/// The central expansion state must carry the actual validated frozen copy.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpeditionSettings {
    pub discovery: DiscoveryConfig,
    pub achievements: AchievementThresholds,
}
impl ExpeditionSettings {
    pub fn validate(&self, radius_m: f64) -> Result<(), String> {
        self.discovery
            .validate(radius_m)
            .map_err(|e| format!("expedition.discovery: {e}"))?;
        self.achievements
            .validate()
            .map_err(|e| format!("expedition.achievements: {e}"))?;
        for (i, s) in self.discovery.family.iter().enumerate() {
            let key = format!("expedition.discovery.family[{i}].{}", s.family.key());
            let a = asset_spec(s.family);
            if s.count == 0 {
                return Err(format!(
                    "{key}.count: alle sieben Fundfamilien muessen explizit vertreten sein"
                ));
            }
            // Actual E200 imported authored envelope, not a rescale knob. The
            // E199 fresh layout normalizer agrees exactly; never silently
            // change a valid custom count or placement profile's geometry.
            if s.footprint_radius_m.to_bits() != a.footprint_radius_m.to_bits() {
                return Err(format!(
                    "{key}.footprint_radius_m: muss der gemessenen E200-Huelle entsprechen ({})",
                    a.footprint_radius_m
                ));
            }
            if s.model_height_m.to_bits() != a.model_height_m.to_bits() {
                return Err(format!(
                    "{key}.model_height_m: muss der gemessenen E200-Huelle entsprechen ({})",
                    a.model_height_m
                ));
            }
            if !(1..=5).contains(&s.scanner_min_level) {
                return Err(format!(
                    "{key}.scanner_min_level: vorhandene Scannerstufen 1..=5"
                ));
            }
        }
        Ok(())
    }
    /// Canonical family order for a NEW authority DTO, not for transforming an
    /// older installed layout or changing its original frozen signature.
    pub fn validated_canonical(&self, radius_m: f64) -> Result<Self, String> {
        self.validate(radius_m)?;
        let mut s = self.clone();
        s.discovery.family.sort_by_key(|f| f.family);
        Ok(s)
    }
    /// Existing E156 positional rule identity intentionally excludes this
    /// optional extension. The central achievement admission must ALSO compare
    /// the actual frozen expedition profile with this compiled stock source.
    /// Never reload the guest's or saved world's local TOML for eligibility.
    pub fn is_official_stock(&self, radius_m: f64) -> Result<bool, String> {
        let t: toml::Table = toml::from_str(include_str!("../../assets/balancing.toml"))
            .map_err(|e| e.to_string())?;
        let stock: Self = t
            .get("expedition")
            .cloned()
            .ok_or("expedition: compiled stock section missing")?
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        Ok(self.validated_canonical(radius_m)? == stock.validated_canonical(radius_m)?)
    }
}

/// Each attempted upgrade consumes the cost of the *next* stage (index 0â€“2);
/// baseline is stage 0 at factor 1. No cumulative multiplication or rounding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PurchaseCurve {
    pub basis_preis: f64,
    pub preisfaktoren: [f64; 3],
    pub wirkungsfaktoren: [f64; 4],
}
impl PurchaseCurve {
    pub fn upgrade_price(&self, current_level: u8) -> Option<f64> {
        self.preisfaktoren
            .get(usize::from(current_level))
            .map(|&factor| self.basis_preis * factor)
            .filter(|cost| cost.is_finite() && *cost > 0.0)
    }
    pub fn effect(&self, level: u8) -> Option<f64> {
        self.wirkungsfaktoren.get(usize::from(level)).copied()
    }
    fn check(&self, key: &str, check: &mut Check) {
        let base = check.positive(format!("{key}.basis_preis"), self.basis_preis);
        increasing_positive(&format!("{key}.preisfaktoren"), &self.preisfaktoren, check);
        increasing_positive(
            &format!("{key}.wirkungsfaktoren"),
            &self.wirkungsfaktoren,
            check,
        );
        if self.wirkungsfaktoren[0] != 1.0 {
            check.fail(
                format!("{key}.wirkungsfaktoren[0]"),
                "Basiswirkung muss 1 sein",
            );
        }
        if base {
            for i in 0..3 {
                if self.upgrade_price(i).is_none() {
                    check.fail(
                        format!("{key}.preisfaktoren[{i}]"),
                        "berechneter Stufenpreis nicht endlich und positiv",
                    );
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchSettings {
    pub thermodynamik: PurchaseCurve,
    pub geologie: PurchaseCurve,
    pub maschinenbau: PurchaseCurve,
    pub robotik: PurchaseCurve,
    pub plasmatechnologie: PurchaseCurve,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationSettings {
    pub werkstatt_preis: f64,
    pub hangar_preis: f64,
    pub industrie_preis: f64,
    pub raumhafen_preis: f64,
}
impl StationSettings {
    pub fn expansion_price(&self, current_level: u8) -> Option<f64> {
        [
            self.werkstatt_preis,
            self.hangar_preis,
            self.industrie_preis,
            self.raumhafen_preis,
        ]
        .get(usize::from(current_level))
        .copied()
    }
}

/// These are future component paths, NOT replacements for the two E28
/// legacy speed/width paths. Compatibility checks belong to E132/E133.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleCampaignSettings {
    pub motor: PurchaseCurve,
    pub turbo: PurchaseCurve,
    pub tank: PurchaseCurve,
    pub anbau: PurchaseCurve,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrbitSettings {
    pub laser_preis: f64,
    pub laser_aufladung_s: f64,
    pub mini_sonne_preis: f64,
    pub mini_sonne_laufzeit_s: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayNightSettings {
    pub tageslaenge_s: f64,
    pub achsenneigung_grad: f64,
    /// Initial normalized phase; the authoritative clock consumes it on
    /// new worlds only. E126 owns actual progression and replication.
    pub startphase: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowOnPlanet {
    pub radius_m: f32,
    pub hex_ziel_m2: f64,
    pub schwerkraft_m_pro_s2: f64,
    pub mittlere_temperatur_k: f64,
    /// A positive dimensionless scale for the new world's ice thickness.
    pub eisdicke_faktor: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowOnSettings {
    pub prestige_faktor: f64,
    pub planeten: BTreeMap<String, FollowOnPlanet>,
}
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignSettings {
    pub profil_id: String,
    pub forschung: ResearchSettings,
    pub station: StationSettings,
    pub fahrzeuge: VehicleCampaignSettings,
    pub orbit: OrbitSettings,
    pub folgeplaneten: FollowOnSettings,
    pub tag_nacht: DayNightSettings,
}

fn increasing_positive(key: &str, items: &[f64], check: &mut Check) {
    for (i, &item) in items.iter().enumerate() {
        check.positive(format!("{key}[{i}]"), item);
        if i > 0 && item <= items[i - 1] {
            check.fail(
                format!("{key}[{i}]"),
                "jede Stufe muss groesser als die vorherige sein",
            );
        }
    }
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}
impl CampaignSettings {
    /// A checked campaign-only TOML fragment, intended to be appended to the
    /// main TOML or loaded explicitly for a local new-world playtest. Reject
    /// unrelated top-level fields rather than silently ignoring them.
    pub fn parse_fragment(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fragment {
            kampagne: CampaignSettings,
        }
        let s: Fragment = toml::from_str(text).map_err(|e| format!("kampagne: {e}"))?;
        s.kampagne.validate()?;
        Ok(s.kampagne)
    }
    pub fn load_fragment(path: impl AsRef<Path>) -> Result<Self, String> {
        let p = path.as_ref();
        let data = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Self::parse_fragment(&data).map_err(|e| format!("{}: {e}", p.display()))
    }
    pub fn curves(&self) -> [(&'static str, &PurchaseCurve); 9] {
        let r = &self.forschung;
        let v = &self.fahrzeuge;
        [
            ("kampagne.forschung.thermodynamik", &r.thermodynamik),
            ("kampagne.forschung.geologie", &r.geologie),
            ("kampagne.forschung.maschinenbau", &r.maschinenbau),
            ("kampagne.forschung.robotik", &r.robotik),
            ("kampagne.forschung.plasmatechnologie", &r.plasmatechnologie),
            ("kampagne.fahrzeuge.motor", &v.motor),
            ("kampagne.fahrzeuge.turbo", &v.turbo),
            ("kampagne.fahrzeuge.tank", &v.tank),
            ("kampagne.fahrzeuge.anbau", &v.anbau),
        ]
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut c = Check::default();
        if !valid_id(&self.profil_id) {
            c.fail("kampagne.profil_id", "ungueltige stabile ID");
        }
        for (key, curve) in self.curves() {
            curve.check(key, &mut c);
        }
        let st = &self.station;
        let station_prices = [
            ("werkstatt_preis", st.werkstatt_preis),
            ("hangar_preis", st.hangar_preis),
            ("industrie_preis", st.industrie_preis),
            ("raumhafen_preis", st.raumhafen_preis),
        ];
        for (i, (key, val)) in station_prices.iter().enumerate() {
            let path = format!("kampagne.station.{key}");
            c.positive(&path, *val);
            if i > 0 && *val <= station_prices[i - 1].1 {
                c.fail(path, "Ausbaustufen muessen teurer werden");
            }
        }
        let o = &self.orbit;
        for (key, val) in [
            ("laser_preis", o.laser_preis),
            ("laser_aufladung_s", o.laser_aufladung_s),
            ("mini_sonne_preis", o.mini_sonne_preis),
            ("mini_sonne_laufzeit_s", o.mini_sonne_laufzeit_s),
        ] {
            c.positive(format!("kampagne.orbit.{key}"), val);
        }
        if o.mini_sonne_preis <= o.laser_preis {
            c.fail(
                "kampagne.orbit.mini_sonne_preis",
                "muss den Laserpreis uebersteigen",
            );
        }
        let d = &self.tag_nacht;
        c.positive("kampagne.tag_nacht.tageslaenge_s", d.tageslaenge_s);
        if !(-90.0..=90.0).contains(&d.achsenneigung_grad) {
            c.fail(
                "kampagne.tag_nacht.achsenneigung_grad",
                "muss in [-90,90] liegen",
            );
        }
        if !(0.0..1.0).contains(&d.startphase) {
            c.fail("kampagne.tag_nacht.startphase", "muss in [0,1) liegen");
        }
        let folge = &self.folgeplaneten;
        c.positive(
            "kampagne.folgeplaneten.prestige_faktor",
            folge.prestige_faktor,
        );
        if folge.prestige_faktor < 1.0 {
            c.fail(
                "kampagne.folgeplaneten.prestige_faktor",
                "darf den Spielerfortschritt nicht reduzieren",
            );
        }
        if folge.planeten.is_empty() {
            c.fail(
                "kampagne.folgeplaneten.planeten",
                "mindestens ein Folgeplanet notwendig",
            );
        }
        for (id, p) in &folge.planeten {
            let key = format!("kampagne.folgeplaneten.planeten.{id}");
            if !valid_id(id) {
                c.fail(&key, "ungueltige stabile ID");
            }
            let radius_ok = c.positive(format!("{key}.radius_m"), f64::from(p.radius_m));
            let field_ok = c.positive(format!("{key}.hex_ziel_m2"), p.hex_ziel_m2);
            if radius_ok
                && field_ok
                && let Err(e) =
                    PlanetGrid::checked_field_count(f64::from(p.radius_m), p.hex_ziel_m2)
            {
                c.fail(format!("{key}.hex_ziel_m2"), e);
            }
            c.positive(
                format!("{key}.schwerkraft_m_pro_s2"),
                p.schwerkraft_m_pro_s2,
            );
            c.positive(
                format!("{key}.mittlere_temperatur_k"),
                p.mittlere_temperatur_k,
            );
            c.positive(format!("{key}.eisdicke_faktor"), p.eisdicke_faktor);
        }
        if c.0.is_empty() {
            Ok(())
        } else {
            Err(c.0.join("\n"))
        }
    }
    /// Exact new quotes and established, effective E28 quotes from the same
    /// functions used by the shop. Only useful steps, no invented zero price.
    /// Stable row IDs enable identical calculation checks in the Python tool.
    pub fn price_table(&self, values: &Balancing) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        for (key, c) in self.curves() {
            for i in 0..3 {
                if let Some(price) = c.upgrade_price(i) {
                    out.insert(format!("{key}[{}]", i + 1), price);
                }
            }
        }
        for i in 0..4 {
            if let Some(price) = self.station.expansion_price(i) {
                out.insert(format!("kampagne.station[{}]", i + 1), price);
            }
        }
        out.insert("kampagne.orbit.laser_preis".into(), self.orbit.laser_preis);
        out.insert(
            "kampagne.orbit.mini_sonne_preis".into(),
            self.orbit.mini_sonne_preis,
        );
        for id in values.fahrzeuge.keys() {
            for (name, path) in [
                ("breite", UpgradePath::Breite),
                ("tempo", UpgradePath::Tempo),
            ] {
                for i in 0..3 {
                    if let Some(price) = catalog::upgrade_price(values, id, path, i) {
                        out.insert(format!("upgrades.{id}.{name}[{}]", i + 1), price);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, process::Command};

    fn base_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/balancing.toml")
    }
    fn profile_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/campaign-profiles")
            .join(format!("{name}.toml"))
    }
    fn checked_profile(name: &str) -> CampaignBundle {
        Balancing::load_campaign_bundle(base_path())
            .unwrap()
            .with_campaign_profile(profile_path(name))
            .unwrap()
    }
    fn python_price_table(name: &str) -> BTreeMap<String, f64> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/balancing.py");
        let o = Command::new("python")
            .arg("-B")
            .arg(path)
            .arg("--datei")
            .arg(base_path())
            .arg("--kampagne-profil")
            .arg(profile_path(name))
            .arg("--kampagne-preise")
            .output()
            .expect("Python 3.11+ required for the E113 pricing parity gate");
        assert!(
            o.status.success(),
            "Python E113: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                let (key, value) = line.split_once('\t').unwrap();
                (key.into(), value.parse::<f64>().unwrap())
            })
            .collect()
    }

    #[test]
    fn e199_e163_expedition_optional_keeps_legacy_rules_and_stock_admission() {
        use crate::{
            balancing::strata::WorldSeed, planet::discoveries::DiscoveryFamily,
            session::FrozenCampaignProfile,
        };
        let source = include_str!("../../assets/balancing.toml");
        let bundle = Balancing::parse_campaign_bundle(source).unwrap();
        let exp = bundle.require_expedition().unwrap();
        let radius = f64::from(bundle.values.welt.radius_m);
        assert!(exp.is_official_stock(radius).unwrap());
        assert_eq!(
            exp.discovery
                .family
                .iter()
                .map(|f| f.family)
                .collect::<Vec<_>>(),
            DiscoveryFamily::ALL
        );
        assert_eq!(
            exp.discovery
                .family
                .iter()
                .map(|f| f.count)
                .collect::<Vec<_>>(),
            [4, 2, 1, 4, 2, 2, 1]
        );
        assert_eq!(
            exp.discovery
                .family
                .iter()
                .map(|f| usize::from(f.count))
                .sum::<usize>(),
            16
        );
        assert_eq!(
            (
                exp.achievements.mundgeruch_direct_m3,
                exp.achievements.final_max_covered_m2
            ),
            (1000., 1.)
        );
        let mut old: toml::Table = toml::from_str(source).unwrap();
        old.remove("expedition");
        let legacy = Balancing::parse_campaign_bundle(&toml::to_string(&old).unwrap()).unwrap();
        assert!(legacy.expedition.is_none() && legacy.require_expedition().is_err());
        assert_eq!(
            postcard::to_stdvec(&bundle.values).unwrap(),
            postcard::to_stdvec(&legacy.values).unwrap()
        );
        let volume = |b: &CampaignBundle| {
            b.strata
                .as_ref()
                .unwrap()
                .freeze(WorldSeed(42), &b.values.welt)
                .unwrap()
        };
        assert_eq!(
            postcard::to_stdvec(&volume(&bundle)).unwrap(),
            postcard::to_stdvec(&volume(&legacy)).unwrap()
        );
        let frozen = |b: &CampaignBundle| {
            FrozenCampaignProfile::freeze(b.require_campaign().unwrap().clone())
                .unwrap()
                .encode()
                .unwrap()
        };
        assert_eq!(frozen(&bundle), frozen(&legacy));
        let canonical = exp.validated_canonical(radius).unwrap();
        let detached: ExpeditionSettings =
            postcard::from_bytes(&postcard::to_stdvec(&canonical).unwrap()).unwrap();
        assert_eq!(canonical, detached);
        let mut reversed = detached.clone();
        reversed.discovery.family.reverse();
        assert!(reversed.is_official_stock(radius).unwrap());
        assert_eq!(reversed.validated_canonical(radius).unwrap(), canonical);
        let mut custom = detached.clone();
        custom.achievements.mundgeruch_direct_m3 = 999.;
        custom.validate(radius).unwrap();
        assert!(!custom.is_official_stock(radius).unwrap());
        let mut another = detached.clone();
        another.discovery.family[0].count += 1;
        another.validate(radius).unwrap();
        assert!(!another.is_official_stock(radius).unwrap());
    }
    #[test]
    fn e199_e163_expedition_rejects_bad_schema_keys_geometry_and_thresholds() {
        let source = include_str!("../../assets/balancing.toml");
        for (old, new, key) in [
            (
                "mundgeruch_direct_m3 = 1000.0",
                "mundgeruch_direct_m3 = 0.0",
                "expedition.achievements",
            ),
            (
                "final_max_covered_m2 = 1.0",
                "final_max_covered_m2 = nan",
                "expedition.achievements",
            ),
            (
                "scanner_min_level = 1",
                "scanner_min_level = 6",
                "scanner_min_level",
            ),
            (
                "model_height_m = 0.35",
                "model_height_m = 0.10",
                "model_height_m",
            ),
            (
                "family = \"Fossil\"",
                "family = \"Dinosaur\"",
                "expedition.discovery",
            ),
            (
                "attempts_per_family = 1800",
                "attempts_per_family = 0",
                "expedition.discovery",
            ),
            (
                "min_gap_m = 4.0",
                "min_gap_m = -4.0",
                "expedition.discovery",
            ),
            (
                "scanner_min_level = 1",
                "scanner_min_level = 1\nunknown_field = true",
                "unknown_field",
            ),
            (
                "mundgeruch_direct_m3 = 1000.0",
                "some_unknown_achievement = 1000.0",
                "some_unknown_achievement",
            ),
        ] {
            assert!(source.contains(old), "fixture missing {old}");
            let text = source.replacen(old, new, 1);
            let error = Balancing::parse_campaign_bundle(&text).unwrap_err();
            assert!(error.contains(key), "{key}: {error}");
        }
    }
    #[test]
    fn e199_proposed_expedition_actual_seed_layouts_are_complete() {
        use crate::{
            balancing::strata::WorldSeed,
            game::home_base::HomeBase,
            planet::{
                discoveries::{DiscoveryLayout, RevealStage},
                volume_round::VolumeRound,
            },
        };
        let b =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        for seed in [42, 1729, 991] {
            let p = b
                .strata
                .as_ref()
                .unwrap()
                .freeze(WorldSeed(seed), &b.values.welt)
                .unwrap();
            let g = PlanetGrid::new(p.radius_m, p.hex_ziel_m2);
            let h = HomeBase::preview(&g, &b.values.homebase);
            let v = VolumeRound::new(p, &g, &h).unwrap();
            let config = b
                .require_expedition()
                .unwrap()
                .validated_canonical(g.radius())
                .unwrap()
                .discovery;
            // Actual frozen terrain, biome and HomeBase placement. Productive
            // gas exclusions are independently verified by E199 runtime QA.
            let layout = DiscoveryLayout::generate(&v, &g, &h, config.clone(), &[])
                .unwrap_or_else(|e| panic!("production proposed expedition seed {seed}: {e}"));
            assert_eq!(layout.sites().count(), 16);
            for family in &config.family {
                assert_eq!(
                    layout
                        .sites()
                        .filter(|s| s.id.family == family.family)
                        .count(),
                    usize::from(family.count)
                );
            }
            assert!(
                layout
                    .sites()
                    .all(|s| s.stage(&v, &g).unwrap() == RevealStage::Buried)
            );
            eprintln!(
                "E199 proposed expedition actual terrain seed {seed}: 16/16 configured sites buried, 7 authored families"
            );
        }
    }
    #[test]
    fn e113_profiles_same_shop_bytes_and_rust_python_price_parity() {
        let main_text = fs::read_to_string(base_path()).unwrap();
        let mut old: toml::Table = toml::from_str(&main_text).unwrap();
        old.remove("kampagne");
        let old_text = toml::to_string(&old).unwrap();
        let legacy = Balancing::parse_campaign_bundle(&old_text).unwrap();
        assert!(legacy.require_campaign().is_err());
        let original = postcard::to_stdvec(&legacy.values).unwrap();
        for name in ["standard", "playtest_kompakt"] {
            let from_file = checked_profile(name);
            let host = from_file.require_campaign().unwrap();
            assert_eq!(host.profil_id, name);
            let fragment = fs::read_to_string(profile_path(name)).unwrap();
            let together =
                Balancing::parse_campaign_bundle(&format!("{old_text}\n{fragment}")).unwrap();
            assert_eq!(together.require_campaign().unwrap(), host);
            // Old network/profile bytes are literally the same. A separate
            // future host campaign payload must not add positional fields.
            assert_eq!(postcard::to_stdvec(&from_file.values).unwrap(), original);
            assert_eq!(postcard::to_stdvec(&together.values).unwrap(), original);
            let guest_old: Balancing = postcard::from_bytes(&original).unwrap();
            guest_old.validate().unwrap();
            let campaign_bytes = postcard::to_stdvec(host).unwrap();
            let guest: CampaignSettings = postcard::from_bytes(&campaign_bytes).unwrap();
            guest.validate().unwrap();
            assert_eq!(&guest, host);
            let rust = host.price_table(&from_file.values);
            let guest_prices = guest.price_table(&guest_old);
            assert_eq!(rust.len(), 57);
            assert_eq!(rust, guest_prices);
            let python = python_price_table(name);
            assert_eq!(
                rust.keys().collect::<Vec<_>>(),
                python.keys().collect::<Vec<_>>()
            );
            for (key, value) in &rust {
                assert_eq!(value.to_bits(), python[key].to_bits(), "{name} {key}");
            }
            eprintln!(
                "E113 {name}: {} exact Rust/decoded-host-payload/Python prices; {} unchanged legacy bytes; no live-network or save ownership change",
                rust.len(),
                original.len()
            );
        }
        let a = checked_profile("standard");
        let b = checked_profile("playtest_kompakt");
        let p = a.require_campaign().unwrap();
        let q = b.require_campaign().unwrap();
        assert!(
            p.forschung.geologie.upgrade_price(2).unwrap()
                > q.forschung.geologie.upgrade_price(2).unwrap()
        );
        assert_ne!(p.tag_nacht.tageslaenge_s, q.tag_nacht.tageslaenge_s);
        assert!(p.forschung.geologie.upgrade_price(3).is_none());
        assert_eq!(p.forschung.geologie.effect(0), Some(1.));
        assert!(p.station.expansion_price(4).is_none());
        assert!(catalog::upgrade_price(&a.values, "g_klasse", UpgradePath::Breite, 0).is_none());
    }

    #[test]
    fn e113_invalid_curves_and_rounded_planet_bounds_name_key() {
        let original = checked_profile("standard");
        let cfg = original.require_campaign().unwrap();
        let mut bad = cfg.clone();
        bad.forschung.thermodynamik.preisfaktoren[1] = 0.5;
        bad.forschung.robotik.wirkungsfaktoren[0] = 0.8;
        bad.fahrzeuge.tank.basis_preis = f64::MAX;
        let error = bad.validate().unwrap_err();
        for key in [
            "kampagne.forschung.thermodynamik.preisfaktoren[1]",
            "kampagne.forschung.robotik.wirkungsfaktoren[0]",
            "kampagne.fahrzeuge.tank.preisfaktoren[1]",
        ] {
            assert!(error.contains(key), "{key}: {error}");
        }
        let mut bad = cfg.clone();
        let world = bad.folgeplaneten.planeten.get_mut("nordlicht").unwrap();
        let r = f64::from(world.radius_m);
        world.hex_ziel_m2 = 4. * std::f64::consts::PI * r * r / 99800.;
        assert!(
            bad.validate()
                .unwrap_err()
                .contains("kampagne.folgeplaneten.planeten.nordlicht.hex_ziel_m2")
        );
        let text = fs::read_to_string(profile_path("standard")).unwrap();
        let invalid = text.replace(
            "preisfaktoren = [1.0, 1.8, 3.2]",
            "preisfaktoren = [1.0, 0.8, 3.2]",
        );
        assert!(
            CampaignSettings::parse_fragment(&invalid)
                .unwrap_err()
                .contains("kampagne.forschung.thermodynamik.preisfaktoren[1]")
        );
        // Test the same invalid TOML in both tools without writing files or
        // interfering with the shared asset. Python reads the fragment on stdin.
        let mut child=Command::new("python").arg("-B").arg("-c")
            .arg("import sys,tomllib;from balancing import validate_campaign;validate_campaign(tomllib.loads(sys.stdin.read())['kampagne'])")
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools"))
            .stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(invalid.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        let errors = String::from_utf8_lossy(&result.stderr);
        assert!(
            errors.contains("kampagne.forschung.thermodynamik.preisfaktoren[1]"),
            "{errors}"
        );
    }
}
