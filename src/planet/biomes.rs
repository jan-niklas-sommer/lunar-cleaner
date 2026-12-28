//! E107: frozen, body-space climate and nature types. All inputs derive from
//! the shared WorldProfile/ReliefSample; no camera/hex-local noise or RNG state.
//! Candidate spacing, clearance, exposure and lifetimes belong to E104.
use super::{generator::seed32, relief::ReliefSample};
use crate::balancing::strata::WorldProfile;
use bevy::math::DVec3;
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable biome indices are also the ordering of the frozen settings arrays
/// and future ground material palette. Do not reorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Biome {
    Conifer = 0,
    Coast = 1,
    Dryland = 2,
    Mountain = 3,
    Volcanic = 4,
    Fungal = 5,
}

impl Biome {
    pub const ALL: [Self; 6] = [
        Self::Conifer,
        Self::Coast,
        Self::Dryland,
        Self::Mountain,
        Self::Volcanic,
        Self::Fungal,
    ];
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn key(self) -> &'static str {
        match self {
            Self::Conifer => "nadelwald",
            Self::Coast => "kuesteninseln",
            Self::Dryland => "trockenland",
            Self::Mountain => "hochgebirge",
            Self::Volcanic => "vulkanregion",
            Self::Fungal => "pilzwald",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Conifer => "Nadelwald",
            Self::Coast => "Küsteninseln",
            Self::Dryland => "Trockenland",
            Self::Mountain => "Hochgebirge",
            Self::Volcanic => "Vulkanregion",
            Self::Fungal => "Pilzwald",
        }
    }
}

/// Frozen profile values. Height fractions are relative to the configured
/// natural relief interval, temperature/feuchte/region/density in [0,1].
/// Habitat category order: Moss, Grass, Rock, Tree, Bush (E104).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BiomeSettings {
    pub kuesten_uebergang_m: f64,
    pub berg_hoehe_start: f64,
    pub berg_hoehe_voll: f64,
    pub polar_start: f64,
    pub polar_voll: f64,
    pub temperatur_hoehen_abzug: f64,
    pub trocken_feuchte_start: f64,
    pub trocken_feuchte_ende: f64,
    pub pilz_feuchte_start: f64,
    pub pilz_feuchte_voll: f64,
    pub region_wellenlaenge_m: f64,
    pub vulkan_region_start: f64,
    pub vulkan_region_voll: f64,
    pub pilz_region_start: f64,
    pub pilz_region_voll: f64,
    pub vulkan_hoehe_start: f64,
    pub vulkan_hoehe_voll: f64,
    pub warm_start: f64,
    pub warm_voll: f64,
    pub habitat_gewichte: [[f64; 5]; 6],
    pub habitat_dichte: [f64; 6],
}

impl BiomeSettings {
    pub fn validate(&self) -> Result<(), String> {
        let prefix = "eisschichten.biome";
        for (name, value) in [
            ("kuesten_uebergang_m", self.kuesten_uebergang_m),
            ("region_wellenlaenge_m", self.region_wellenlaenge_m),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("{prefix}.{name}: muss endlich und positiv sein"));
            }
        }
        let interval = |name: &str, a: f64, b: f64| -> Result<(), String> {
            if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) || a >= b {
                return Err(format!(
                    "{prefix}.{name}: geordnetes, nichtleeres Intervall in 0..=1 nötig"
                ));
            }
            Ok(())
        };
        for (name, a, b) in [
            (
                "berg_hoehe_start/voll",
                self.berg_hoehe_start,
                self.berg_hoehe_voll,
            ),
            ("polar_start/voll", self.polar_start, self.polar_voll),
            (
                "trocken_feuchte_start/ende",
                self.trocken_feuchte_start,
                self.trocken_feuchte_ende,
            ),
            (
                "pilz_feuchte_start/voll",
                self.pilz_feuchte_start,
                self.pilz_feuchte_voll,
            ),
            (
                "vulkan_region_start/voll",
                self.vulkan_region_start,
                self.vulkan_region_voll,
            ),
            (
                "pilz_region_start/voll",
                self.pilz_region_start,
                self.pilz_region_voll,
            ),
            (
                "vulkan_hoehe_start/voll",
                self.vulkan_hoehe_start,
                self.vulkan_hoehe_voll,
            ),
            ("warm_start/voll", self.warm_start, self.warm_voll),
        ] {
            interval(name, a, b)?;
        }
        if !(0.0..=1.0).contains(&self.temperatur_hoehen_abzug) {
            return Err(format!(
                "{prefix}.temperatur_hoehen_abzug: muss in 0..=1 liegen"
            ));
        }
        for biome in Biome::ALL {
            let i = biome.index();
            let weights = self.habitat_gewichte[i];
            if weights.iter().any(|w| !(0.0..=1.0).contains(w))
                || (weights.iter().sum::<f64>() - 1.0).abs() > 1e-8
            {
                return Err(format!(
                    "{prefix}.habitat_gewichte[{i}] ({}): fünf Gewichte mit Summe 1 benötigt",
                    biome.key()
                ));
            }
            if !(0.0..=1.0).contains(&self.habitat_dichte[i]) {
                return Err(format!(
                    "{prefix}.habitat_dichte[{i}] ({}): muss in 0..=1 liegen",
                    biome.key()
                ));
            }
        }
        Ok(())
    }
}

/// Exact climate result; every weight is non-negative and their sum is one.
/// Ground shaders can blend all six, vegetation samples a stable region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeWeights {
    pub weights: [f64; 6],
    pub temperature: f64,
}

impl BiomeWeights {
    pub fn weight(&self, biome: Biome) -> f64 {
        self.weights[biome.index()]
    }
    pub fn dominant(&self) -> Biome {
        let mut i = 0;
        for j in 1..self.weights.len() {
            if self.weights[j] > self.weights[i] {
                i = j;
            }
        }
        Biome::ALL[i]
    }
    /// Candidate-specific selector (not frame RNG). Use a separate domain
    /// from E104 occupancy/kind/yaw and from manifest variant selection.
    pub fn choose(&self, selector: u64) -> Biome {
        let mut p = unit_hash(selector ^ 0x6269_6f6d_6573_0001);
        let mut last = Biome::Conifer;
        for b in Biome::ALL {
            let w = self.weight(b);
            if w <= 0. {
                continue;
            }
            last = b;
            if p < w {
                return b;
            }
            p -= w;
        }
        // Only floating-point summation at the upper endpoint can reach here.
        last
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HabitatWeights {
    pub kinds: [f64; 5],
    pub density: f64,
}

const fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn unit_hash(seed: u64) -> f64 {
    (mix64(seed) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn region(seed: u64) -> FastNoiseLite {
    let mut noise = FastNoiseLite::with_seed(seed32(seed));
    noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    noise.set_frequency(Some(1.0));
    noise.set_fractal_type(Some(FractalType::FBm));
    noise.set_fractal_octaves(Some(2));
    noise.set_fractal_lacunarity(Some(2.0));
    noise.set_fractal_gain(Some(0.5));
    noise
}

/// Continuous climate sampler using the decoration-domain seed. Neither
/// candidate ordering nor camera position is part of these spatial domains.
pub struct BiomeSampler {
    settings: BiomeSettings,
    radius_m: f64,
    height_min_m: f64,
    height_max_m: f64,
    coast_m: f64,
    frequency: f64,
    volcanic: FastNoiseLite,
    fungal: FastNoiseLite,
}

impl BiomeSampler {
    pub fn new(profile: &WorldProfile, settings: &BiomeSettings) -> Result<Self, String> {
        settings.validate()?;
        let r = profile.radius_m;
        let h = &profile.strata.relief;
        if !r.is_finite()
            || r <= 0.
            || !h.hoehe_min_m.is_finite()
            || !h.hoehe_max_m.is_finite()
            || h.hoehe_min_m >= h.hoehe_max_m
            || !h.kueste_hoehe_m.is_finite()
        {
            return Err("eisschichten.biome: ungültiges eingefrorenes Relief".into());
        }
        let frequency = r / settings.region_wellenlaenge_m;
        if !frequency.is_finite() || !(0.0..=100_000.0).contains(&frequency) || frequency == 0. {
            return Err(
                "eisschichten.biome.region_wellenlaenge_m: Frequenz außerhalb 0..100000".into(),
            );
        }
        let seed = profile.seed.decoration();
        Ok(Self {
            settings: settings.clone(),
            radius_m: r,
            height_min_m: h.hoehe_min_m,
            height_max_m: h.hoehe_max_m,
            coast_m: h.kueste_hoehe_m,
            frequency,
            volcanic: region(seed ^ 0x766f_6c63_616e_6f01),
            fungal: region(seed ^ 0x6675_6e67_616c_0002),
        })
    }

    pub fn weights(&self, sample: &ReliefSample) -> BiomeWeights {
        // ReliefWorld is the only production producer of samples. Reject an
        // invalid synthetic sample rather than hiding NaN behind a fall-back.
        assert!(
            sample.direction.is_finite()
                && sample.direction.length_squared() > 0.0
                && sample.ground_radius_m.is_finite()
                && sample.moisture.is_finite()
                && sample.latitude_abs.is_finite()
                && sample.start_weight.is_finite(),
            "Invalid ReliefSample in BiomeSampler"
        );
        let s = &self.settings;
        let height = sample.ground_radius_m - self.radius_m;
        let altitude =
            ((height - self.height_min_m) / (self.height_max_m - self.height_min_m)).clamp(0., 1.);
        let latitude = sample.latitude_abs.clamp(0., 1.);
        let moisture = sample.moisture.clamp(0., 1.);
        let temperature = (1. - latitude - s.temperatur_hoehen_abzug * altitude).clamp(0., 1.);
        let warm = smooth(s.warm_start, s.warm_voll, temperature);
        // Derive a smooth shore from the exact frozen coastline height;
        // below_coast_level is a useful diagnostic but deliberately NOT a
        // hard branch (crossing the isohypse must not step the biome weights).
        let coast = 1.
            - smooth(
                self.coast_m - s.kuesten_uebergang_m * 0.5,
                self.coast_m + s.kuesten_uebergang_m,
                height,
            );
        let p = sample.direction.normalize() * self.frequency + DVec3::new(0.163, -0.627, 0.381);
        let normalized_noise = |n: &FastNoiseLite| {
            (f64::from(n.get_noise_3d(p.x, p.y, p.z)) * 0.5 + 0.5).clamp(0., 1.)
        };
        let volcanic = smooth(
            s.vulkan_region_start,
            s.vulkan_region_voll,
            normalized_noise(&self.volcanic),
        ) * smooth(s.vulkan_hoehe_start, s.vulkan_hoehe_voll, altitude)
            * warm;
        let mountain = smooth(s.berg_hoehe_start, s.berg_hoehe_voll, altitude).max(smooth(
            s.polar_start,
            s.polar_voll,
            latitude,
        ));
        let dry = (1. - smooth(s.trocken_feuchte_start, s.trocken_feuchte_ende, moisture))
            * (0.25 + 0.75 * warm);
        let fungal = smooth(s.pilz_feuchte_start, s.pilz_feuchte_voll, moisture)
            * smooth(
                s.pilz_region_start,
                s.pilz_region_voll,
                normalized_noise(&self.fungal),
            )
            * warm;
        // Successive smooth partitions. Shore first; volcanic patches can
        // share mountain transitions, then dry/wet pockets, remainder conifer.
        // Each split consumes only its remaining share, no hard max label.
        let mut w = [0.; 6];
        let mut left = 1.;
        for (b, share) in [
            (Biome::Coast, coast),
            (Biome::Volcanic, volcanic),
            (Biome::Mountain, mountain),
            (Biome::Dryland, dry),
            (Biome::Fungal, fungal),
        ] {
            w[b.index()] = left * share;
            left *= 1. - share;
        }
        w[Biome::Conifer.index()] = left;
        // E95 already freezes the flat starter transition; guarantee an
        // approachable first woodland clearing without a second painted zone.
        let starter = sample.start_weight.clamp(0., 1.);
        for v in &mut w {
            *v *= 1. - starter;
        }
        w[Biome::Conifer.index()] += starter;
        let sum = w.iter().sum::<f64>();
        for v in &mut w {
            *v /= sum;
        }
        BiomeWeights {
            weights: w,
            temperature,
        }
    }

    /// Density and kind distribution blend continuously through ecotones.
    /// Expected occupancy by category equals sum(region * density * kind).
    pub fn habitat(&self, weights: &BiomeWeights) -> HabitatWeights {
        let mut kinds = [0.; 5];
        let mut density = 0.;
        for b in Biome::ALL {
            let i = b.index();
            let occupied = weights.weights[i] * self.settings.habitat_dichte[i];
            density += occupied;
            for (k, v) in kinds.iter_mut().enumerate() {
                *v += occupied * self.settings.habitat_gewichte[i][k];
            }
        }
        if density > 0. {
            for v in &mut kinds {
                *v /= density;
            }
        } else {
            // Nothing is released at density zero; a normalized kind vector
            // keeps E104's validator well-defined without choosing a species.
            kinds[0] = 1.;
        }
        HabitatWeights {
            kinds,
            density: density.clamp(0., 1.),
        }
    }
}

/// A manifest candidate's complete visual envelope. E104 uses the radius
/// directly (times chosen scale) before releasing the model through the ice.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NatureModel {
    pub key: String,
    pub kind: String,
    pub family: String,
    pub path: String,
    pub ground_anchor: String,
    pub height_m: f64,
    pub footprint_radius_m: f64,
    pub triangles: u32,
    #[serde(default)]
    pub lod1_path: Option<String>,
    #[serde(default)]
    pub lod2_path: Option<String>,
    /// Original discovery atlas proxy geometry; collision dimensions stay frozen.
    #[serde(default)]
    pub legacy_mask_triangles: Option<u32>,
}
impl NatureModel {
    pub fn path_for_lod(&self, lod: u8) -> &str {
        match lod {
            2 => self.lod2_path.as_deref().unwrap_or(&self.path),
            1 => self.lod1_path.as_deref().unwrap_or(&self.path),
            _ => &self.path,
        }
    }
}

#[derive(Deserialize)]
struct ManifestDocument {
    schema_version: u32,
    models: Vec<NatureModel>,
}

#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct NatureManifest {
    models: BTreeMap<String, NatureModel>,
}
impl NatureManifest {
    pub fn parse(toml_text: &str) -> Result<Self, String> {
        let manifest: ManifestDocument =
            toml::from_str(toml_text).map_err(|e| format!("assets/nature/manifest.toml: {e}"))?;
        if manifest.schema_version != 1 {
            return Err("Naturmanifest: unbekannte Schema-Version".into());
        }
        let mut models = BTreeMap::new();
        for m in manifest.models {
            if m.key.is_empty()
                || !m
                    .key
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                || !m.path.starts_with("nature/models/")
                || !m.path.ends_with(".glb")
                || m.path.contains('\\')
                || m.path.contains(':')
                || m.path
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
                || m.ground_anchor != "Ground"
                || !m.height_m.is_finite()
                || m.height_m <= 0.
                || !m.footprint_radius_m.is_finite()
                || m.footprint_radius_m <= 0.
                || m.triangles == 0
                || m.lod1_path
                    .as_ref()
                    .is_some_and(|p| p != &format!("nature/models/{}_lod1.glb", m.key))
                || m.lod2_path
                    .as_ref()
                    .is_some_and(|p| p != &format!("nature/models/{}_lod2.glb", m.key))
                || m.lod1_path.is_some() != m.lod2_path.is_some()
                || m.legacy_mask_triangles == Some(0)
            {
                return Err(format!(
                    "Naturmanifest: ungültige Geometrie, Pfad oder Anker für {}",
                    m.key
                ));
            }
            let key = m.key.clone();
            if models.insert(key.clone(), m).is_some() {
                return Err(format!("Naturmanifest: doppelter Schlüssel {key}"));
            }
        }
        for b in Biome::ALL {
            for k in 0..5 {
                for &key in variant_keys(b, k) {
                    let model = models.get(key).ok_or_else(|| {
                        format!("Naturmanifest: fehlendes Modell {key} ({})", b.key())
                    })?;
                    let expected = ["groundcover", "groundcover", "rock", "tree", "shrub"][k];
                    if model.kind != expected {
                        return Err(format!("Naturmanifest: {key} muss {expected} sein"));
                    }
                }
            }
        }
        Ok(Self { models })
    }
    pub fn by_key(&self, key: &str) -> Option<&NatureModel> {
        self.models.get(key)
    }
    pub fn models(&self) -> impl Iterator<Item = &NatureModel> {
        self.models.values()
    }
    /// Fully validated tables, so candidate selection never silently
    /// substitutes another size. The same key is used for clearance/render.
    pub fn variant(&self, kind_index: usize, biome: Biome, selector: u64) -> &NatureModel {
        let choices = variant_keys(biome, kind_index);
        let h = mix64(selector ^ 0x6d6f_6465_6c00_0003 ^ ((kind_index as u64) << 48));
        let i = (h % choices.len() as u64) as usize;
        &self.models[choices[i]]
    }
    pub fn habitat_radii(&self, biome: Biome, selector: u64) -> [f64; 5] {
        std::array::from_fn(|i| self.variant(i, biome, selector).footprint_radius_m)
    }
}

/// Regional sets use explicit stable keys; no sort order of a directory or
/// manifest entry can change a given candidate. New variants append only
/// through a coordinated generator version, not local random file discovery.
fn variant_keys(biome: Biome, kind: usize) -> &'static [&'static str] {
    use Biome::*;
    match (biome, kind) {
        (_, 0) => &["moss_patch_a"],
        (Conifer, 1) => &["grass_a", "grass_sparse", "plant_flowering"],
        (Conifer, 2) => &["stone_a", "stone_b", "stone_cluster"],
        (Conifer, 3) => &["pine_a", "pine_b", "pine_sapling", "pine_sparse", "birch_a"],
        (Conifer, 4) => &["bush_a", "bush_flowering"],
        (Coast, 1) => &["coastal_reed", "grass_sparse", "plant_flowering"],
        (Coast, 2) => &["stone_a", "stone_b", "stone_cluster"],
        (Coast, 3) => &["birch_a", "birch_b", "pine_sapling"],
        (Coast, 4) => &["bush_flowering", "bush_a"],
        (Dryland, 1) => &["dry_tuft", "grass_sparse"],
        (Dryland, 2) => &["stone_a", "stone_b", "stone_cluster"],
        (Dryland, 3) => &["pine_sparse", "pine_sapling"],
        (Dryland, 4) => &["bush_a"],
        (Mountain, 1) => &["grass_sparse"],
        (Mountain, 2) => &["stone_tall", "stone_cluster", "stone_b"],
        (Mountain, 3) => &["pine_sparse", "pine_sapling"],
        (Mountain, 4) => &["bush_a"],
        (Volcanic, 1) => &["dry_tuft"],
        (Volcanic, 2) => &["basalt_spire", "basalt_cluster"],
        (Volcanic, 3) => &["pine_sparse"],
        (Volcanic, 4) => &["bush_a"],
        (Fungal, 1) => &["plant_flowering", "grass_a"],
        (Fungal, 2) => &["stone_a", "stone_b"],
        (Fungal, 3) => &["fungus_spire", "fungus_canopy"],
        (Fungal, 4) => &["fungus_cluster"],
        _ => panic!("Ungültiger GrowthKind-Index {kind}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::{grid::PlanetGrid, relief::ReliefWorld},
    };
    fn settings() -> BiomeSettings {
        // A non-production fixture; host config is frozen by central wiring.
        BiomeSettings {
            kuesten_uebergang_m: 3.,
            berg_hoehe_start: 0.56,
            berg_hoehe_voll: 0.78,
            polar_start: 0.76,
            polar_voll: 0.97,
            temperatur_hoehen_abzug: 0.28,
            trocken_feuchte_start: 0.36,
            trocken_feuchte_ende: 0.49,
            pilz_feuchte_start: 0.53,
            pilz_feuchte_voll: 0.69,
            region_wellenlaenge_m: 440.,
            vulkan_region_start: 0.59,
            vulkan_region_voll: 0.71,
            pilz_region_start: 0.43,
            pilz_region_voll: 0.62,
            vulkan_hoehe_start: 0.40,
            vulkan_hoehe_voll: 0.61,
            warm_start: 0.22,
            warm_voll: 0.49,
            habitat_gewichte: [
                [0.19, 0.25, 0.12, 0.32, 0.12],
                [0.15, 0.28, 0.35, 0.08, 0.14],
                [0.04, 0.20, 0.63, 0.03, 0.10],
                [0.10, 0.12, 0.74, 0.03, 0.01],
                [0.05, 0.07, 0.83, 0.01, 0.04],
                [0.25, 0.18, 0.16, 0.29, 0.12],
            ],
            habitat_dichte: [0.78, 0.52, 0.28, 0.25, 0.23, 0.65],
        }
    }
    fn world(seed: u64) -> (WorldProfile, PlanetGrid, HomeBase, ReliefWorld) {
        let (b, s) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = s.unwrap().freeze(WorldSeed(seed), &b.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &b.homebase);
        let relief = ReliefWorld::new(&profile, &grid, &home).unwrap();
        (profile, grid, home, relief)
    }
    #[test]
    fn settings_reject_invalid_intervals_and_habitat() {
        let mut s = settings();
        s.validate().unwrap();
        s.pilz_feuchte_voll = s.pilz_feuchte_start;
        assert!(s.validate().unwrap_err().contains("pilz_feuchte"));
        let mut s = settings();
        s.habitat_gewichte[2][4] = 0.5;
        assert!(s.validate().unwrap_err().contains("habitat_gewichte[2]"));
        let mut s = settings();
        s.region_wellenlaenge_m = f64::NAN;
        assert!(s.validate().is_err());
    }
    #[test]
    fn same_body_space_sample_on_rejoin_and_across_hex_chart_has_same_weights() {
        let (p, g, h, r) = world(20261226);
        let a = BiomeSampler::new(&p, &settings()).unwrap();
        let b = BiomeSampler::new(&p, &settings()).unwrap();
        let starter = a.weights(&r.sample(h.anchor).unwrap());
        assert_eq!(starter.dominant(), Biome::Conifer);
        assert!(starter.weight(Biome::Conifer) > 0.999999);
        for id in g.ids().step_by(27).take(100) {
            for dir in [g.center(id), g.corners(id)[0]] {
                let s = r.sample(dir).unwrap();
                let w = a.weights(&s);
                assert_eq!(w, b.weights(&s));
                assert!(w.weights.iter().all(|v| (0.0..=1.0).contains(v)));
                assert!((w.weights.iter().sum::<f64>() - 1.).abs() < 1e-12);
                let habitat = a.habitat(&w);
                assert!((habitat.kinds.iter().sum::<f64>() - 1.).abs() < 1e-12);
                assert!((0.0..=1.0).contains(&habitat.density));
                let same = r.sample(g.from_local(id, g.to_local(id, dir))).unwrap();
                let rejoined = b.weights(&same);
                assert!(
                    w.weights
                        .iter()
                        .zip(rejoined.weights)
                        .all(|(x, y)| (x - y).abs() < 1e-6)
                );
                for seed in [0, 1, 1234, u64::MAX] {
                    assert_eq!(w.choose(seed), b.weights(&s).choose(seed));
                }
            }
        }
    }
    #[test]
    fn coast_boolean_is_not_a_biome_step_and_climate_interpolates() {
        let (p, _, _, r) = world(42);
        let a = BiomeSampler::new(&p, &settings()).unwrap();
        let mut s = r.sample(DVec3::X).unwrap();
        s.start_weight = 0.;
        s.ground_radius_m = p.radius_m + p.strata.relief.kueste_hoehe_m - 0.00001;
        s.below_coast_level = true;
        let low = a.weights(&s);
        s.ground_radius_m += 0.00002;
        s.below_coast_level = false;
        let high = a.weights(&s);
        assert!(
            low.weights
                .iter()
                .zip(high.weights)
                .all(|(x, y)| (x - y).abs() < 1e-4)
        );
        assert!(low.weight(Biome::Coast) > high.weight(Biome::Coast));
        s.ground_radius_m = p.radius_m + 0.5;
        s.moisture = 0.1;
        s.latitude_abs = 0.1;
        let dry = a.weights(&s);
        s.moisture = 0.6;
        let wet = a.weights(&s);
        assert!(dry.weight(Biome::Dryland) > wet.weight(Biome::Dryland));
        s.latitude_abs = 1.;
        assert!(a.weights(&s).weight(Biome::Mountain) > wet.weight(Biome::Mountain));
    }
    #[test]
    fn manifest_variants_have_exact_radius_and_deterministic_keys() {
        let m = NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        let n = NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        for b in Biome::ALL {
            for s in 0..128 {
                let radii = m.habitat_radii(b, s);
                for k in 0..5 {
                    let actual = m.variant(k, b, s);
                    assert_eq!(actual, n.variant(k, b, s));
                    assert_eq!(radii[k], actual.footprint_radius_m);
                    assert_eq!(actual.ground_anchor, "Ground");
                }
            }
        }
        let invalid = include_str!("../../assets/nature/manifest.toml")
            .replace("nature/models/pine_a.glb", "nature/models/../pine_a.glb");
        assert!(NatureManifest::parse(&invalid).is_err());
    }
    #[test]
    fn all_six_biomes_appear_as_dominant_across_real_relief_seeds() {
        let mut counts = [0usize; 6];
        for seed in [0, 42, 20261226] {
            let (p, g, _, r) = world(seed);
            let b = BiomeSampler::new(&p, &settings()).unwrap();
            for id in g.ids() {
                let w = b.weights(&r.sample(g.center(id)).unwrap());
                counts[w.dominant().index()] += 1;
            }
        }
        println!("Dominant sampled real relief biomes: {counts:?}");
        assert!(counts.iter().all(|n| *n > 0), "{counts:?}");
    }
}
