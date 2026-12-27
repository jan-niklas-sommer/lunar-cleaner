//! E93: immutable volume-world generation values, deliberately separate from
//! the legacy surface-mode Balancing wire schema. All configurable values are
//! read from the central TOML. Geometry and material identity survive rejoin.
use super::{Balancing, Check, WorldSettings};
use crate::{game::home_base::HomeBaseSettings, planet::grid::PlanetGrid};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable material IDs; both explicit byte IDs and serde variant order are
/// part of the future depth-save contract. Never reorder or insert variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum MaterialId {
    #[serde(rename = "schnee")]
    Snow = 0,
    #[serde(rename = "eis")]
    Ice = 1,
    #[serde(rename = "gletschereis")]
    Glacier = 2,
    #[serde(rename = "blaueis")]
    Blue = 3,
    #[serde(rename = "schwarzeis")]
    Black = 4,
    #[serde(rename = "kristalleis")]
    Crystal = 5,
    #[serde(rename = "uralt_eis")]
    Ancient = 6,
    #[serde(rename = "alien_eis")]
    Alien = 7,
}

impl MaterialId {
    pub const ALL: [Self; 8] = [
        Self::Snow,
        Self::Ice,
        Self::Glacier,
        Self::Blue,
        Self::Black,
        Self::Crystal,
        Self::Ancient,
        Self::Alien,
    ];
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn key(self) -> &'static str {
        match self {
            Self::Snow => "schnee",
            Self::Ice => "eis",
            Self::Glacier => "gletschereis",
            Self::Blue => "blaueis",
            Self::Black => "schwarzeis",
            Self::Crystal => "kristalleis",
            Self::Ancient => "uralt_eis",
            Self::Alien => "alien_eis",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Snow => "Schnee",
            Self::Ice => "Normales Eis",
            Self::Glacier => "Gletschereis",
            Self::Blue => "Blaueis",
            Self::Black => "Schwarzeis",
            Self::Crystal => "Kristalleis",
            Self::Ancient => "Uraltes Eis",
            Self::Alien => "Alien-Eis",
        }
    }
}
impl TryFrom<u8> for MaterialId {
    type Error = String;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::ALL
            .get(value as usize)
            .copied()
            .ok_or_else(|| format!("Unbekannte Eismaterial-ID {value}"))
    }
}

/// Stable tool families, including all currently heat-producing machines.
/// Heat power is kept distinct from efficiency and beam footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ToolFamily {
    #[serde(rename = "atem")]
    Breath = 0,
    #[serde(rename = "funke")]
    Spark = 1,
    #[serde(rename = "flamme")]
    Flame = 2,
    #[serde(rename = "lava")]
    Lava = 3,
    #[serde(rename = "plasma")]
    Plasma = 4,
    #[serde(rename = "gasmaschine")]
    GasMachine = 5,
    #[serde(rename = "roboter")]
    Robot = 6,
}
impl ToolFamily {
    pub const ALL: [Self; 7] = [
        Self::Breath,
        Self::Spark,
        Self::Flame,
        Self::Lava,
        Self::Plasma,
        Self::GasMachine,
        Self::Robot,
    ];
    pub const HAND: [Self; 5] = [
        Self::Breath,
        Self::Spark,
        Self::Flame,
        Self::Lava,
        Self::Plasma,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Breath => "atem",
            Self::Spark => "funke",
            Self::Flame => "flamme",
            Self::Lava => "lava",
            Self::Plasma => "plasma",
            Self::GasMachine => "gasmaschine",
            Self::Robot => "roboter",
        }
    }
    pub fn for_tool_key(key: &str) -> Option<Self> {
        Some(match key {
            "atem" => Self::Breath,
            "feuerstock" => Self::Spark,
            "feuerzeug"
            | "sturmfeuerzeug"
            | "bunsenbrenner"
            | "unkrautbrenner"
            | "doppel_unkrautbrenner"
            | "flammenwerfer"
            | "grosser_flammenwerfer" => Self::Flame,
            "lava_gun" | "lavawerfer" => Self::Lava,
            "plasmapistole" | "plasmagewehr" | "plasmawerfer" => Self::Plasma,
            _ => return None,
        })
    }
    pub fn for_projectile_key(key: &str) -> Option<Self> {
        Some(match key {
            "lava" => Self::Lava,
            "plasma" | "plasmaball" => Self::Plasma,
            _ => return None,
        })
    }
    pub fn for_vehicle_key(key: &str) -> Option<Self> {
        Some(match key {
            "unimog" | "hovercraft" => Self::GasMachine,
            "raumschiff" => Self::Plasma,
            _ => return None, // G-Klasse and Cessna do not heat.
        })
    }
    pub fn for_robot_key(key: &str) -> Option<Self> {
        Some(match key {
            "kleiner_roboter" | "grosser_roboter" => Self::Robot,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum WorldMode {
    #[serde(rename = "flaeche")]
    SurfaceLegacy = 0,
    #[serde(rename = "volumen")]
    Volume = 1,
}

/// Algorithm version, independent of save/network schema versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GeneratorVersion(pub u32);
impl GeneratorVersion {
    pub const DEPOSITION: Self = Self(1);
    /// E227: common ice fills relief basins, with the old stratigraphy, bed
    /// and exact starter retained. This value is already frozen in V4.
    pub const RADIAL_SHELL: Self = Self(2);
    /// E227 V3 is a true volume-filled radial envelope. The V1 and V2
    /// recipes remain separate immutable save/replication contracts.
    pub const FULL_RADIAL_SHELL: Self = Self(3);

}

/// The round seed is stored exactly once. Stable domains keep vegetation
/// generation from shifting the bed or material deposit when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorldSeed(pub u64);
impl WorldSeed {
    pub const fn terrain(self) -> u64 {
        mix_seed(self.0 ^ 0x7465_7272_6169_6e01)
    }
    pub const fn decoration(self) -> u64 {
        mix_seed(self.0 ^ 0x6465_636f_7200_0002)
    }
    pub const fn strata(self) -> u64 {
        mix_seed(self.terrain() ^ 0x7374_7261_7461_0003)
    }
}
const fn mix_seed(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Depth-store protocol uses positive integer millimeters. MAX is reserved
/// by the depth store; conversion happens once, not once per LOD transition.
pub const DEPTH_UNITS_PER_M: u32 = 1000;
/// Stable micro-heat protocol unit, not a balanceable power setting.
pub const MICRO_HEAT_PER_UNIT: u64 = 1_000_000;
pub fn quantize_depth_mm(meters: f64) -> Option<u32> {
    let mm = (meters * f64::from(DEPTH_UNITS_PER_M)).round();
    if meters.is_finite()
        && meters >= 1.0 / f64::from(DEPTH_UNITS_PER_M)
        && mm >= 1.0
        && mm < f64::from(u32::MAX)
    {
        Some(mm as u32)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerSpec {
    pub material: MaterialId,
    pub dicke_m: f64,
}
impl LayerSpec {
    /// Call on a validated profile. Individual layers round separately.
    pub fn depth_mm(&self) -> u32 {
        quantize_depth_mm(self.dicke_m).expect("validated Eisschichtdicke")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialSettings {
    pub dicke_min_m: f64,
    pub dicke_max_m: f64,
    /// Relative material share, normalized across the eight materials.
    pub verteilungsgewicht: f64,
    /// Abstract game heat units (SWE) per m³, not physical joules.
    pub waerme_pro_m3: f64,
    pub erloes_pro_m3: f64,
    /// Dimensionless fraction in [0,1] of incident heat that acts.
    pub effizienz: BTreeMap<ToolFamily, f64>,
}
impl MaterialSettings {
    /// All families are required; validate before instantiating the world.
    pub fn efficiency(&self, family: ToolFamily) -> f64 {
        self.effizienz[&family]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReliefSettings {
    pub hoehe_min_m: f64,
    pub hoehe_max_m: f64,
    pub grob_wellenlaenge_m: f64,
    pub fein_wellenlaenge_m: f64,
    pub feuchte_wellenlaenge_m: f64,
    pub fein_anteil: f64,
    pub kueste_hoehe_m: f64,
    /// Inner radius in which initial ice surface agrees with the existing
    /// HomeBase deck/ramp anchor. The next field is the transition *width*.
    pub start_korridor_radius_m: f64,
    pub start_uebergang_m: f64,
    pub start_relief_max_m: f64,
    /// Maximum rise divided by run in the traversable starter transition.
    pub start_max_steigung: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistributionSettings {
    pub schicht_wellenlaenge_m: f64,
    pub ader_wellenlaenge_m: f64,
    pub warp_wellenlaenge_m: f64,
    pub warp_amplitude_m: f64,
    pub polar_start_abs_y: f64,
    pub polar_dickenfaktor: f64,
    pub max_saeule_m: f64,
    pub max_schichten: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalSettings {
    pub referenzmaterial: MaterialId,
    /// Equivalent depth in meters on the reference material at the existing
    /// nominal area rate. For projectile entries this is per nominal hit area.
    pub handwerkzeug_tiefe_m: BTreeMap<String, f64>,
    pub projektil_tiefe_m: BTreeMap<String, f64>,
    pub maschinen_tiefe_m: BTreeMap<ToolFamily, f64>,
}
const HAND_TOOLS: [&str; 10] = [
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
];
const PROJECTILES: [&str; 3] = ["lava", "plasma", "plasmaball"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrataSettings {
    pub generator_version: GeneratorVersion,
    /// Optional payout of the local automatically closed remainder in volume
    /// mode, independent of the legacy surface-mode toggle.
    pub rest_bezahlen: bool,
    /// Maximum automatic remainder tariff; E101 additionally caps it at
    /// each material's own direct payout rate.
    pub rest_basis_erloes_pro_m3: f64,
    pub relief: ReliefSettings,
    pub biome: crate::planet::biomes::BiomeSettings,
    pub bewuchs: crate::planet::regrowth::RegrowthSettings,
    pub scanner_preise: [f64;4],
    pub scanner_reichweite_m: f64,
    pub scanner_ader_radius_m: f64,
    pub verteilung: DistributionSettings,
    pub materialien: BTreeMap<MaterialId, MaterialSettings>,
    pub thermal: ThermalSettings,
    pub fahrwerk: crate::vehicles::terrain_contact::TerrainContactSettings,
    /// Fixed accessible start column from top to bottom. Generator may blend
    /// toward natural columns only outside the flattened starter zone.
    pub start: Vec<LayerSpec>,
    /// Deep glacier example, also top to bottom (not a mandatory global stack).
    pub tiefgletscher: Vec<LayerSpec>,
}

/// All geometry, generation and material values that must be frozen per
/// volume world. Legacy surface saves carry *no* such profile, not a default
/// generated later from the user or guest's local TOML.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldProfile {
    pub seed: WorldSeed,
    pub radius_m: f64,
    pub hex_ziel_m2: f64,
    pub abschluss_prozent: f64,
    pub gasfeld_chance_pro_hex: f64,
    pub strata: StrataSettings,
}

fn finish(check: Check) -> Result<(), String> {
    if check.0.is_empty() {
        Ok(())
    } else {
        Err(check.0.join("\n"))
    }
}

fn fraction(check: &mut Check, path: &str, value: f64) {
    if !(0.0..=1.0).contains(&value) {
        check.fail(path, "muss endlich zwischen 0 und 1 liegen");
    }
}
fn valid_depth(check: &mut Check, path: &str, length_m: f64, max_m: f64) {
    if quantize_depth_mm(length_m).is_none() || length_m > max_m {
        check.fail(
            path,
            format!("muss quantisierbar, mindestens 0,001 m und höchstens {max_m} m sein"),
        );
    }
}

impl StrataSettings {
    pub fn freeze(&self, seed: WorldSeed, world: &WorldSettings) -> Result<WorldProfile, String> {
        let profile = WorldProfile {
            seed,
            radius_m: f64::from(world.radius_m),
            hex_ziel_m2: world.hex_ziel_m2,
            abschluss_prozent: world.abschluss_prozent,
            gasfeld_chance_pro_hex: world.gasfeld_chance_pro_hex,
            strata: self.clone(),
        };
        profile.validate()?;
        Ok(profile)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut check = Check::default();
        self.check(&mut check);
        finish(check)
    }

    /// The depth-side starter corridor needs to include the entire station
    /// and ramp, even when the station sizes are changed independently.
    pub fn validate_homebase(&self, home: &HomeBaseSettings) -> Result<(), String> {
        let required = (0.5 * home.deck_width_m)
            .hypot(0.5 * home.deck_length_m + home.ramp_length_m)
            + home.collision_radius_m;
        if self.relief.start_korridor_radius_m < required {
            return Err(format!(
                "eisschichten.relief.start_korridor_radius_m: Basis und Rampe benötigen mindestens {required:.3} m"
            ));
        }
        Ok(())
    }

    /// Verify that the legacy equipment catalog and the new thermal table
    /// agree while the legacy wire types remain unchanged.
    pub fn validate_catalog(&self, values: &Balancing) -> Result<(), String> {
        let mut check = Check::default();
        for (key, tool) in &values.werkzeuge {
            let Some(family) = ToolFamily::for_tool_key(key) else {
                check.fail(
                    format!("eisschichten.thermal.{key}"),
                    "Werkzeugfamilie fehlt",
                );
                continue;
            };
            match tool.projektil.as_deref() {
                Some(projectile) => {
                    if ToolFamily::for_projectile_key(projectile) != Some(family)
                        || !self.thermal.projektil_tiefe_m.contains_key(projectile)
                        || HAND_TOOLS.contains(&key.as_str())
                    {
                        check.fail(
                            format!("eisschichten.thermal.projektil_tiefe_m.{projectile}"),
                            format!("Material-/Werkzeugzuordnung für {key} unpassend"),
                        );
                    }
                }
                None if !self.thermal.handwerkzeug_tiefe_m.contains_key(key) => {
                    check.fail(
                        format!("eisschichten.thermal.handwerkzeug_tiefe_m.{key}"),
                        "fehlt",
                    );
                }
                _ => {}
            }
        }
        for key in values.projektile.keys() {
            if !self.thermal.projektil_tiefe_m.contains_key(key) {
                check.fail(
                    format!("eisschichten.thermal.projektil_tiefe_m.{key}"),
                    "fehlt",
                );
            }
        }
        // A mathematically unpayable initial pulse must not be accepted just
        // because all seven efficiency table entries happen to exist.
        if let (Some(tool), Some(&depth), Some(reference)) = (
            values.werkzeuge.get("atem"),
            self.thermal.handwerkzeug_tiefe_m.get("atem"),
            self.materialien.get(&self.thermal.referenzmaterial),
        ) && let (Some(rate), Some(interval)) = (tool.m2_pro_s, tool.intervall_s)
        {
            let micro =
                (rate * interval * depth * reference.waerme_pro_m3 * MICRO_HEAT_PER_UNIT as f64)
                    .round();
            if !micro.is_finite() || micro < 1.0 || micro >= u64::MAX as f64 {
                check.fail(
                    "eisschichten.thermal.handwerkzeug_tiefe_m.atem",
                    "Atemimpuls muss mindestens eine darstellbare Mikro-SWE ergeben",
                );
            } else {
                for layer in &self.start {
                    if let Some(material) = self.materialien.get(&layer.material)
                        && let Some(&eff) = material.effizienz.get(&ToolFamily::Breath)
                    {
                        let pay = micro / MICRO_HEAT_PER_UNIT as f64 * eff / material.waerme_pro_m3
                            * material.erloes_pro_m3;
                        if !pay.is_finite() || pay <= 0.0 {
                            check.fail(
                                "eisschichten.start",
                                format!(
                                    "{} ergibt keinen positiven endlichen Atemerlös",
                                    layer.material.key()
                                ),
                            );
                        }
                    }
                }
            }
        }
        finish(check)
    }

    fn check(&self, check: &mut Check) {
        if let Err(error)=self.fahrwerk.validate(){check.fail("eisschichten.fahrwerk",error);}
        if let Err(error) = self.biome.validate() { check.fail("eisschichten.biome", error); }
        if let Err(error) = self.bewuchs.validate() { check.fail("eisschichten.bewuchs", error); }
        if self.scanner_preise.iter().any(|p| !p.is_finite() || *p <= 0.) || !self.scanner_preise.is_sorted() {check.fail("eisschichten.scanner_preise", "vier positive aufsteigende Preise");}
        check.positive("eisschichten.scanner_reichweite_m", self.scanner_reichweite_m);
        check.positive("eisschichten.scanner_ader_radius_m", self.scanner_ader_radius_m);
        if !matches!(self.generator_version, GeneratorVersion::DEPOSITION | GeneratorVersion::RADIAL_SHELL | GeneratorVersion::FULL_RADIAL_SHELL) {
            check.fail(
                "eisschichten.generator_version",
                format!(
                    "Version {} wird nicht unterstützt; erwartet {}, {} oder {}",
                    self.generator_version.0,
                    GeneratorVersion::DEPOSITION.0, GeneratorVersion::RADIAL_SHELL.0, GeneratorVersion::FULL_RADIAL_SHELL.0
                ),
            );
        }

        if matches!(self.generator_version, GeneratorVersion::RADIAL_SHELL | GeneratorVersion::FULL_RADIAL_SHELL)
            && self.materialien.get(&MaterialId::Ice).is_some_and(|ice| ice.verteilungsgewicht <= 0.0)
        {
            check.fail("eisschichten.materialien.eis.verteilungsgewicht",
                "Radialschalen benoetigen gewoehnliches Eis");
        }

        check.not_negative(
            "eisschichten.rest_basis_erloes_pro_m3",
            self.rest_basis_erloes_pro_m3,
        );
        let r = &self.relief;
        if !r.hoehe_min_m.is_finite()
            || !r.hoehe_max_m.is_finite()
            || r.hoehe_min_m > 0.0
            || r.hoehe_max_m < 0.0
            || r.hoehe_min_m > r.hoehe_max_m
        {
            check.fail(
                "eisschichten.relief.hoehe_min_m/hoehe_max_m",
                "müssen endlich aufsteigend sein und den Basisradius (0 m) einschließen",
            );
        }
        if !r.kueste_hoehe_m.is_finite()
            || r.kueste_hoehe_m < r.hoehe_min_m
            || r.kueste_hoehe_m > r.hoehe_max_m
        {
            check.fail(
                "eisschichten.relief.kueste_hoehe_m",
                "muss innerhalb des Relief-Höhenintervalls liegen",
            );
        }
        for (key, value) in [
            ("grob_wellenlaenge_m", r.grob_wellenlaenge_m),
            ("fein_wellenlaenge_m", r.fein_wellenlaenge_m),
            ("feuchte_wellenlaenge_m", r.feuchte_wellenlaenge_m),
            ("start_korridor_radius_m", r.start_korridor_radius_m),
            ("start_uebergang_m", r.start_uebergang_m),
            ("start_max_steigung", r.start_max_steigung),
        ] {
            check.positive(format!("eisschichten.relief.{key}"), value);
        }
        fraction(check, "eisschichten.relief.fein_anteil", r.fein_anteil);
        fraction(
            check,
            "eisschichten.relief.start_max_steigung",
            r.start_max_steigung,
        );
        check.not_negative(
            "eisschichten.relief.start_relief_max_m",
            r.start_relief_max_m,
        );

        let d = &self.verteilung;
        for (key, value) in [
            ("schicht_wellenlaenge_m", d.schicht_wellenlaenge_m),
            ("ader_wellenlaenge_m", d.ader_wellenlaenge_m),
            ("warp_wellenlaenge_m", d.warp_wellenlaenge_m),
        ] {
            check.positive(format!("eisschichten.verteilung.{key}"), value);
        }
        check.not_negative(
            "eisschichten.verteilung.warp_amplitude_m",
            d.warp_amplitude_m,
        );
        fraction(
            check,
            "eisschichten.verteilung.polar_start_abs_y",
            d.polar_start_abs_y,
        );
        if d.polar_start_abs_y >= 1.0 {
            check.fail(
                "eisschichten.verteilung.polar_start_abs_y",
                "muss unter 1 liegen, sonst gibt es keine Polarregion",
            );
        }
        if !d.polar_dickenfaktor.is_finite() || d.polar_dickenfaktor < 1.0 {
            check.fail(
                "eisschichten.verteilung.polar_dickenfaktor",
                "muss endlich mindestens 1 sein",
            );
        }
        valid_depth(
            check,
            "eisschichten.verteilung.max_saeule_m",
            d.max_saeule_m,
            f64::from(u32::MAX - 1) / f64::from(DEPTH_UNITS_PER_M),
        );
        if !(2..=32).contains(&d.max_schichten) {
            check.fail(
                "eisschichten.verteilung.max_schichten",
                "2 bis 32 Schichten pro Säule sind zulässig",
            );
        }

        let mut sum = 0.0;
        for id in MaterialId::ALL {
            let prefix = format!("eisschichten.materialien.{}", id.key());
            let Some(m) = self.materialien.get(&id) else {
                check.fail(prefix, "Material fehlt");
                continue;
            };
            valid_depth(
                check,
                &format!("{prefix}.dicke_min_m"),
                m.dicke_min_m,
                d.max_saeule_m,
            );
            valid_depth(
                check,
                &format!("{prefix}.dicke_max_m"),
                m.dicke_max_m,
                d.max_saeule_m,
            );
            if m.dicke_min_m > m.dicke_max_m {
                check.fail(
                    format!("{prefix}.dicke_max_m"),
                    "darf nicht kleiner als dicke_min_m sein",
                );
            }
            fraction(
                check,
                &format!("{prefix}.verteilungsgewicht"),
                m.verteilungsgewicht,
            );
            sum += m.verteilungsgewicht;
            check.positive(format!("{prefix}.waerme_pro_m3"), m.waerme_pro_m3);
            // Reject implausibly overflowing fixed-point heat even for one m²
            // of an entire column, before simulation/allocation.
            if !(m.waerme_pro_m3 * d.max_saeule_m * (MICRO_HEAT_PER_UNIT as f64) < u64::MAX as f64)
            {
                check.fail(
                    format!("{prefix}.waerme_pro_m3"),
                    "Wärmemenge der Maximalsäule überläuft das Mikro-Wärmeraster",
                );
            }
            check.positive(format!("{prefix}.erloes_pro_m3"), m.erloes_pro_m3);
            for family in ToolFamily::ALL {
                let key = format!("{prefix}.effizienz.{}", family.key());
                match m.effizienz.get(&family) {
                    Some(&eff) => fraction(check, &key, eff),
                    None => check.fail(key, "Werkzeugfamilie fehlt"),
                }
            }
            if !ToolFamily::HAND.iter().any(|family| {
                m.effizienz
                    .get(family)
                    .is_some_and(|&e| e.is_finite() && e > 0.0 && e <= 1.0)
            }) {
                check.fail(
                    format!("{prefix}.effizienz"),
                    "Material mit keinem Handwerkzeug abbaubar",
                );
            }
        }
        if !sum.is_finite() || (sum - 1.0).abs() > 1e-6 {
            check.fail(
                "eisschichten.materialien.verteilungsgewicht",
                format!("Summe der acht Gewichte muss 1 sein, ist {sum}"),
            );
        }
        self.check_column(check, "start", &self.start);
        self.check_column(check, "tiefgletscher", &self.tiefgletscher);
        if self.start.iter().map(|l| l.material).collect::<Vec<_>>()
            != [MaterialId::Snow, MaterialId::Ice]
        {
            check.fail(
                "eisschichten.start",
                "der sichere Einstieg braucht Schnee über normalem Eis",
            );
        }
        for layer in &self.start {
            if !self
                .materialien
                .get(&layer.material)
                .and_then(|m| m.effizienz.get(&ToolFamily::Breath))
                .is_some_and(|&e| e.is_finite() && e > 0.0 && e <= 1.0)
            {
                check.fail(
                    "eisschichten.start",
                    format!("{} ist mit Atem nicht abbaubar", layer.material.key()),
                );
            }
        }
        if !self
            .tiefgletscher
            .iter()
            .any(|l| l.material == MaterialId::Glacier)
            || self.tiefgletscher.iter().map(|l| l.dicke_m).sum::<f64>()
                <= self.start.iter().map(|l| l.dicke_m).sum::<f64>()
        {
            check.fail(
                "eisschichten.tiefgletscher",
                "muss Gletschereis enthalten und tiefer als der Start sein",
            );
        }

        if self.generator_version == GeneratorVersion::FULL_RADIAL_SHELL {
            // Frozen V3 has to be capable of reaching its radial target at
            // ANY allowed natural bed, even without any optional rare band.
            // These are derived feasibility conditions, not new game costs.
            if let (Some(ice), Some(snow)) = (self.materialien.get(&MaterialId::Ice), self.materialien.get(&MaterialId::Snow)) {
                let min_cover = ice.dicke_max_m - (self.relief.hoehe_max_m - self.relief.hoehe_min_m);
                let starter: f64 = self.start.iter().map(|l| l.dicke_m).sum();
                // Reserve the ordinary layer after surface snow including
                // two mm of integer-layer quantisation safety.
                if !min_cover.is_finite() || min_cover < snow.dicke_max_m + ice.dicke_min_m + 0.002
                    || ice.dicke_max_m < starter + 0.002
                {
                    check.fail("eisschichten.materialien.eis.dicke_max_m",
                        "Version 3: noetige volle Schale ueber dem gesamten Relief plus Schnee/Normaleis nicht darstellbar");
                }
            }
        }

        self.check_thermal(check);
    }

    fn check_column(&self, check: &mut Check, key: &str, layers: &[LayerSpec]) {
        let prefix = format!("eisschichten.{key}");
        if layers.is_empty() || layers.len() > self.verteilung.max_schichten as usize {
            check.fail(
                &prefix,
                "Anzahl Schichten außerhalb der erlaubten Säulengrenze",
            );
        }
        let mut total_mm = 0_u64;
        for (i, layer) in layers.iter().enumerate() {
            let path = format!("{prefix}[{i}].dicke_m");
            if let Some(mm) = quantize_depth_mm(layer.dicke_m) {
                total_mm += u64::from(mm);
            } else {
                check.fail(
                    &path,
                    "muss positiv in mindestens einem Millimeter darstellbar sein",
                );
            }
            if let Some(m) = self.materialien.get(&layer.material) {
                if layer.dicke_m < m.dicke_min_m || layer.dicke_m > m.dicke_max_m {
                    check.fail(
                        path,
                        format!("außerhalb der Dickenparameter für {}", layer.material.key()),
                    );
                }
            } else {
                check.fail(path, format!("fehlendes Material {}", layer.material.key()));
            }
            if i > 0 && layers[i - 1].material == layer.material {
                check.fail(
                    &prefix,
                    "direkt benachbarte gleiche Materialien zusammenfassen",
                );
            }
        }
        if total_mm == 0
            || total_mm >= u64::from(u32::MAX)
            || quantize_depth_mm(self.verteilung.max_saeule_m)
                .is_none_or(|limit| total_mm > u64::from(limit))
        {
            check.fail(
                prefix,
                "quantisierte Gesamtdicke außerhalb der erlaubten Säulengrenze",
            );
        }
    }

    fn check_thermal(&self, check: &mut Check) {
        let t = &self.thermal;
        if !self.materialien.contains_key(&t.referenzmaterial) {
            check.fail(
                "eisschichten.thermal.referenzmaterial",
                "fehlendes Referenzmaterial",
            );
        }
        for (section, expected, actual) in [
            (
                "handwerkzeug_tiefe_m",
                &HAND_TOOLS[..],
                &t.handwerkzeug_tiefe_m,
            ),
            ("projektil_tiefe_m", &PROJECTILES[..], &t.projektil_tiefe_m),
        ] {
            for key in expected {
                if !actual.contains_key(*key) {
                    check.fail(format!("eisschichten.thermal.{section}.{key}"), "fehlt");
                }
            }
            for (key, &depth) in actual {
                let path = format!("eisschichten.thermal.{section}.{key}");
                if !expected.contains(&key.as_str()) {
                    check.fail(&path, "unbekannte oder nicht passende Ausrüstung");
                }
                if !depth.is_finite() || depth <= 0.0 || depth > self.verteilung.max_saeule_m {
                    check.fail(path, "äquivalente Tiefe muss positiv, endlich und innerhalb der Säulengrenze sein");
                }
            }
        }
        let machines = [
            ToolFamily::GasMachine,
            ToolFamily::Plasma,
            ToolFamily::Robot,
        ];
        for family in machines {
            if !t.maschinen_tiefe_m.contains_key(&family) {
                check.fail(
                    format!("eisschichten.thermal.maschinen_tiefe_m.{}", family.key()),
                    "fehlt",
                );
            }
        }
        for (&family, &depth) in &t.maschinen_tiefe_m {
            let path = format!("eisschichten.thermal.maschinen_tiefe_m.{}", family.key());
            if !machines.contains(&family) {
                check.fail(&path, "keine Maschinenfamilie");
            }
            if !depth.is_finite() || depth <= 0.0 || depth > self.verteilung.max_saeule_m {
                check.fail(
                    path,
                    "äquivalente Tiefe muss positiv, endlich und innerhalb der Säulengrenze sein",
                );
            }
        }
    }
}
impl WorldProfile {
    /// Validate saved or remote profiles *before* using them to create terrain.
    pub fn validate(&self) -> Result<(), String> {
        let mut check = Check::default();
        self.strata.check(&mut check);
        let radius_ok = check.positive("weltprofil.radius_m", self.radius_m);
        let area_ok = check.positive("weltprofil.hex_ziel_m2", self.hex_ziel_m2);
        if radius_ok && area_ok {
            if let Err(error) = PlanetGrid::checked_field_count(self.radius_m, self.hex_ziel_m2) {
                check.fail("weltprofil.hex_ziel_m2", error);
            }
            if self.radius_m + self.strata.relief.hoehe_min_m <= 0.0 {
                check.fail(
                    "weltprofil.radius_m",
                    "Reliefboden darf nicht durch das Planetenzentrum reichen",
                );
            }
            if self.radius_m <= self.strata.start.iter().map(|l| l.dicke_m).sum::<f64>() {
                check.fail(
                    "weltprofil.radius_m",
                    "Starterbett darf nicht durch das Planetenzentrum reichen",
                );
            }
            let relief = &self.strata.relief;
            if relief.start_korridor_radius_m + relief.start_uebergang_m
                >= std::f64::consts::PI * self.radius_m
            {
                check.fail(
                    "eisschichten.relief.start_uebergang_m",
                    "Starterzone darf nicht die gesamte Kugel bedecken",
                );
            }
            for (key, wavelength) in [
                ("relief.grob_wellenlaenge_m", relief.grob_wellenlaenge_m),
                ("relief.fein_wellenlaenge_m", relief.fein_wellenlaenge_m),
                (
                    "relief.feuchte_wellenlaenge_m",
                    relief.feuchte_wellenlaenge_m,
                ),
                (
                    "verteilung.schicht_wellenlaenge_m",
                    self.strata.verteilung.schicht_wellenlaenge_m,
                ),
                (
                    "verteilung.ader_wellenlaenge_m",
                    self.strata.verteilung.ader_wellenlaenge_m,
                ),
                (
                    "verteilung.warp_wellenlaenge_m",
                    self.strata.verteilung.warp_wellenlaenge_m,
                ),
            ] {
                let ratio = self.radius_m / wavelength;
                if !ratio.is_finite() || ratio <= 0.0 || ratio > 100_000.0 {
                    check.fail(
                        format!("eisschichten.{key}"),
                        "normierte Rauschfrequenz muss endlich, positiv und höchstens 100.000 sein",
                    );
                }
            }
            for (id, m) in &self.strata.materialien {
                let mass = 4.0
                    * std::f64::consts::PI
                    * self.radius_m.powi(2)
                    * self.strata.verteilung.max_saeule_m;
                if !(mass * m.erloes_pro_m3).is_finite() {
                    check.fail(
                        format!("eisschichten.materialien.{}.erloes_pro_m3", id.key()),
                        "Planetengesamterlös nicht endlich",
                    );
                }
            }
        }
        if !(0.0 < self.abschluss_prozent && self.abschluss_prozent <= 100.0) {
            check.fail(
                "weltprofil.abschluss_prozent",
                "muss zwischen 0 (exklusiv) und 100 liegen",
            );
        }
        fraction(
            &mut check,
            "weltprofil.gasfeld_chance_pro_hex",
            self.gasfeld_chance_pro_hex,
        );
        finish(check)
    }
    pub fn material(&self, id: MaterialId) -> &MaterialSettings {
        &self.strata.materialien[&id]
    }
    /// Exact sum of rounded individual layers, same units as depth_store.
    pub fn starter_total_mm(&self) -> u32 {
        self.strata.start.iter().map(LayerSpec::depth_mm).sum()
    }
    pub fn validate_homebase(&self, home: &HomeBaseSettings) -> Result<(), String> {
        self.strata.validate_homebase(home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &str = include_str!("../../assets/balancing.toml");
    fn bundle() -> (Balancing, StrataSettings) {
        let (values, strata) = Balancing::parse_with_strata(TEXT).unwrap();
        (values, strata.unwrap())
    }

    #[test]
    fn stable_ids_and_wire_order() {
        for (index, id) in MaterialId::ALL.into_iter().enumerate() {
            assert_eq!(id.index(), index);
            assert_eq!(MaterialId::try_from(index as u8), Ok(id));
            // Postcard variant order is a separately guarded wire contract.
            let bytes = postcard::to_stdvec(&id).unwrap();
            assert_eq!(bytes, [index as u8]);
            assert_eq!(postcard::from_bytes::<MaterialId>(&bytes).unwrap(), id);
        }
        assert!(MaterialId::try_from(8).is_err());
    }

    #[test]
    fn frozen_profile_round_trip_and_local_toml_changes_do_not_mutate_it() {
        let (mut values, mut strata) = bundle();
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        assert_eq!(profile.starter_total_mm(), 60);
        assert!(
            profile
                .strata
                .tiefgletscher
                .iter()
                .map(LayerSpec::depth_mm)
                .sum::<u32>()
                > 10_000
        );
        let data = postcard::to_stdvec(&profile).unwrap();
        let frozen: WorldProfile = postcard::from_bytes(&data).unwrap();
        frozen.validate().unwrap();
        assert_eq!(frozen, profile);
        assert_ne!(profile.seed.terrain(), profile.seed.decoration());
        assert_ne!(profile.seed.terrain(), profile.seed.strata());
        assert_eq!(frozen.seed.terrain(), profile.seed.terrain());
        strata
            .materialien
            .get_mut(&MaterialId::Snow)
            .unwrap()
            .erloes_pro_m3 *= 2.0;
        values.welt.radius_m *= 2.0;
        assert_ne!(
            profile.material(MaterialId::Snow).erloes_pro_m3,
            strata.materialien[&MaterialId::Snow].erloes_pro_m3
        );
        assert_ne!(profile.radius_m, f64::from(values.welt.radius_m));
        assert_eq!(postcard::to_stdvec(&profile).unwrap(), data);
    }

    #[test]
    fn invalid_weights_depths_families_and_starter_combination_report_paths() {
        let (_, mut strata) = bundle();
        strata.materialien.remove(&MaterialId::Alien);
        strata
            .materialien
            .get_mut(&MaterialId::Snow)
            .unwrap()
            .dicke_min_m = -0.1;
        strata
            .materialien
            .get_mut(&MaterialId::Glacier)
            .unwrap()
            .verteilungsgewicht = -0.3;
        let crystal = strata.materialien.get_mut(&MaterialId::Crystal).unwrap();
        crystal.effizienz.remove(&ToolFamily::Lava);
        for family in ToolFamily::HAND {
            if let Some(value) = crystal.effizienz.get_mut(&family) {
                *value = 0.0;
            }
        }
        strata.start[0].material = MaterialId::Black;
        let err = strata.validate().unwrap_err();
        for path in [
            "eisschichten.materialien.alien_eis",
            "eisschichten.materialien.schnee.dicke_min_m",
            "eisschichten.materialien.gletschereis.verteilungsgewicht",
            "eisschichten.materialien.kristalleis.effizienz.lava",
            "eisschichten.materialien.kristalleis.effizienz: Material mit keinem Handwerkzeug",
            "eisschichten.materialien.verteilungsgewicht",
            "eisschichten.start",
        ] {
            assert!(err.contains(path), "{path} fehlt:\n{err}");
        }
    }

    #[test]
    fn catalog_and_geometry_are_checked_before_freezing() {
        let (mut values, mut strata) = bundle();
        assert!(strata.validate_catalog(&values).is_ok());
        assert!(strata.validate_homebase(&values.homebase).is_ok());
        values.werkzeuge.get_mut("lavawerfer").unwrap().projektil = Some("plasma".into());
        assert!(
            strata
                .validate_catalog(&values)
                .unwrap_err()
                .contains("lavawerfer")
        );
        strata.thermal.handwerkzeug_tiefe_m.remove("atem");
        assert!(
            strata
                .validate()
                .unwrap_err()
                .contains("thermal.handwerkzeug_tiefe_m.atem")
        );
        let (_, mut strata) = bundle();
        strata.generator_version = GeneratorVersion(999);
        assert!(
            strata
                .freeze(WorldSeed(0), &values.welt)
                .unwrap_err()
                .contains("generator_version")
        );
        let (_, mut strata) = bundle();
        strata.relief.fein_wellenlaenge_m = 0.0001;
        assert!(
            strata
                .freeze(WorldSeed(0), &values.welt)
                .unwrap_err()
                .contains("fein_wellenlaenge_m")
        );
        strata.relief.start_korridor_radius_m = 1.0;
        assert!(
            strata
                .validate_homebase(&values.homebase)
                .unwrap_err()
                .contains("start_korridor_radius_m")
        );
    }

    #[test]
    fn volume_rest_tariff_and_starter_quantization_are_validated() {
        let (values, mut strata) = bundle();
        let profile = strata.freeze(WorldSeed(44), &values.welt).unwrap();
        assert!(profile.strata.rest_bezahlen);
        assert!(profile.strata.rest_basis_erloes_pro_m3 > 0.0);
        strata.rest_basis_erloes_pro_m3 = -1.0;
        assert!(
            strata
                .validate()
                .unwrap_err()
                .contains("eisschichten.rest_basis_erloes_pro_m3")
        );
        strata
            .thermal
            .handwerkzeug_tiefe_m
            .insert("atem".into(), 1e-15);
        assert!(
            strata
                .validate_catalog(&values)
                .unwrap_err()
                .contains("Mikro-SWE")
        );
        assert_ne!(
            profile.strata.rest_basis_erloes_pro_m3,
            strata.rest_basis_erloes_pro_m3
        );
    }

    #[test]
    fn actual_loader_and_invalid_toml_report_named_keys() {
        let (values, Some(strata)) = Balancing::load_bundle(super::super::PATH).unwrap() else {
            panic!("bundled depth section missing");
        };
        strata.freeze(WorldSeed(7), &values.welt).unwrap();
        let bad = TEXT.replacen(
            "verteilungsgewicht = 0.220",
            "verteilungsgewicht = -0.220",
            1,
        );
        assert!(
            Balancing::parse_with_strata(&bad)
                .unwrap_err()
                .contains("eisschichten.materialien.schnee.verteilungsgewicht")
        );
        let bad = TEXT.replacen("dicke_min_m = 0.020", "dicke_min_m = -0.020", 1);
        assert!(
            Balancing::parse_with_strata(&bad)
                .unwrap_err()
                .contains("eisschichten.materialien.schnee.dicke_min_m")
        );
        let bad = TEXT.replacen("atem = 1.0, funke = 0.75", "funke = 0.75", 1);
        assert!(
            Balancing::parse_with_strata(&bad)
                .unwrap_err()
                .contains("eisschichten.materialien.schnee.effizienz.atem")
        );
        let bad = TEXT.replacen(
            "referenzmaterial = \"schnee\"",
            "referenzmaterial = \"unbekannt\"",
            1,
        );
        assert!(
            Balancing::parse_with_strata(&bad)
                .unwrap_err()
                .contains("unbekannt")
        );
    }

    #[test]
    fn old_toml_and_legacy_balancing_bytes_stay_unchanged() {
        let (values, _) = bundle();
        let split = TEXT.find("[eisschichten]").unwrap();
        let (legacy, no_profile) = Balancing::parse_with_strata(&TEXT[..split]).unwrap();
        assert!(no_profile.is_none());
        assert_eq!(
            postcard::to_stdvec(&values).unwrap(),
            postcard::to_stdvec(&legacy).unwrap()
        );
    }
}
