//! E113: optional, typed campaign settings at the TOML boundary.
//!
//! The positional Balancing DTO and existing session/V4 wire contracts stay
//! byte-identical. Freeze/persist this *separate* validated object with the
//! future campaign DTO; a joining client must not reload local prices.
use super::{Balancing, Check, catalog, strata::StrataSettings};
use crate::{planet::grid::PlanetGrid, session::types::UpgradePath};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug)]
pub struct CampaignBundle {
    pub values: Balancing,
    pub strata: Option<StrataSettings>,
    pub campaign: Option<CampaignSettings>,
}
impl CampaignBundle {
    pub fn require_campaign(&self) -> Result<&CampaignSettings, String> {
        self.campaign
            .as_ref()
            .ok_or_else(|| "kampagne: fehlt; erst ein explizites Kampagnenprofil laden".into())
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
