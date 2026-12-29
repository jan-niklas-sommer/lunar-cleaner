//! Small, read-only view over the existing E199 tuning and paired Cozy E200 artwork.
//! No Volume types in the ForestSurfaceV1 build. The mask is the authored
//! projection without the display plinth, not an arbitrary circle.
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, Image, ImageSampler, ImageType},
};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize)]
#[repr(u8)]
pub enum Family {
    Fossil,
    Dinosaur,
    GiantCreature,
    Treasure,
    Wreck,
    ResearchStation,
    AlienTechnology,
}

impl Family {
    pub const ALL: [Self; 7] = [
        Self::Fossil,
        Self::Dinosaur,
        Self::GiantCreature,
        Self::Treasure,
        Self::Wreck,
        Self::ResearchStation,
        Self::AlienTechnology,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Fossil => "fossil",
            Self::Dinosaur => "dinosaur",
            Self::GiantCreature => "giant_creature",
            Self::Treasure => "treasure",
            Self::Wreck => "wreck",
            Self::ResearchStation => "research_station",
            Self::AlienTechnology => "alien_technology",
        }
    }

    pub fn model(self) -> String {
        format!("art://{}", self.model_path())
    }
    fn model_path(self) -> String {
        format!("claude-cozy/discoveries/{}_lod0.glb", self.key())
    }
    pub fn mask(self) -> String {
        format!(
            "claude-cozy/discoveries/masken/{}_silhouette.png",
            self.key()
        )
    }
}

// Read only fields with a meaning on the fixed forest. E199 burial depth,
// scanner levels and the six obsolete volume biomes have no forest meaning.
#[derive(Deserialize, Clone, Copy, Debug)]
pub(super) struct Spec {
    pub family: Family,
    pub count: u16,
    pub footprint_radius_m: f64,
    pub model_height_m: f64,
    pub max_slope_deg: f64,
    pub bed_tolerance_m: f64,
}

#[derive(Deserialize)]
struct Source {
    welt: Planet,
    expedition: Expedition,
}

#[derive(Deserialize)]
struct Planet {
    radius_m: f64,
    abschluss_prozent: f64,
}

#[derive(Deserialize)]
struct Expedition {
    discovery: Recipe,
}

#[derive(Deserialize)]
struct Recipe {
    min_gap_m: f64,
    attempts_per_family: u32,
    family: Vec<Spec>,
}

pub(super) struct FamilyArt {
    pub spec: Spec,
    pub alpha: Vec<u8>,
}

pub struct MuseumProfile {
    pub(super) gap_m: f64,
    pub(super) attempts: u32,
    pub(super) release_percent: f64,
    pub(super) radius_m: f64,
    pub(super) families: BTreeMap<Family, FamilyArt>,
}

pub(super) const MASK_SIDE: usize = 256;

impl MuseumProfile {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("balancing.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(root, &text)
    }

    pub fn parse(root: &Path, text: &str) -> Result<Self, String> {
        let art = root
            .parent()
            .ok_or("expected an assets directory beside art")?
            .join("art");
        Self::from_sources(&art, text)
    }

    /// The caller can supply a pinned art source in a packaged build. Always
    /// take LOD0 and the artist's matching Ground-space mask as one pair.
    pub fn from_sources(art: &Path, text: &str) -> Result<Self, String> {
        let src: Source = toml::from_str(text).map_err(|e| format!("balancing.toml: {e}"))?;
        let recipe = src.expedition.discovery;
        let r = src.welt.radius_m;
        if !r.is_finite() || r <= 0. {
            return Err("welt.radius_m".into());
        }
        let release_percent = src.welt.abschluss_prozent;
        if !(release_percent > 0. && release_percent <= 100.) {
            return Err("welt.abschluss_prozent".into());
        }
        if !recipe.min_gap_m.is_finite() || recipe.min_gap_m < 0. {
            return Err("expedition.discovery.min_gap_m".into());
        }
        // Upper bounds protect CPU/memory, never silently thin a requested set.
        if !(1..=65_536).contains(&recipe.attempts_per_family) {
            return Err("expedition.discovery.attempts_per_family".into());
        }
        let count = recipe
            .family
            .iter()
            .map(|s| usize::from(s.count))
            .sum::<usize>();
        if !(1..=128).contains(&count) {
            return Err("expedition.discovery.family.count exceeds museum footprint budget".into());
        }
        let mut families = BTreeMap::new();
        for spec in recipe.family {
            let f = spec.family;
            let key = format!("expedition.discovery.family.{}", f.key());
            if families.contains_key(&f) {
                return Err(format!("{key} duplicate"));
            }
            for (field, value) in [
                ("footprint_radius_m", spec.footprint_radius_m),
                ("model_height_m", spec.model_height_m),
                ("bed_tolerance_m", spec.bed_tolerance_m),
            ] {
                if !(value > 0. && value < r * 0.25) {
                    return Err(format!("{key}.{field}"));
                }
            }
            if !(0. ..=90.).contains(&spec.max_slope_deg) {
                return Err(format!("{key}.max_slope_deg"));
            }
            if spec.footprint_radius_m + spec.model_height_m + recipe.min_gap_m >= r * 0.25 {
                return Err(format!(
                    "{key} incompatible with expedition.discovery.min_gap_m"
                ));
            }
            let path = art.join(f.mask());
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let img = Image::from_buffer(
                &bytes,
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                false,
                ImageSampler::nearest(),
                RenderAssetUsages::MAIN_WORLD,
            )
            .map_err(|e| format!("{}: {e}", path.display()))?;
            if img.width() as usize != MASK_SIDE || img.height() as usize != MASK_SIDE {
                return Err(format!(
                    "{}: unexpected E200 mask dimensions",
                    path.display()
                ));
            }
            let rgba = img
                .data
                .filter(|v| v.len() == MASK_SIDE * MASK_SIDE * 4)
                .ok_or_else(|| format!("{}: RGBA required", path.display()))?;
            let alpha: Vec<_> = rgba.chunks_exact(4).map(|p| p[3]).collect();
            if !alpha.contains(&255) || !alpha.contains(&0) {
                return Err(format!("{}: missing silhouette", path.display()));
            }
            let model = art.join(f.model_path());
            if !model.is_file() {
                return Err(format!("{}: missing E200 model", model.display()));
            }
            families.insert(f, FamilyArt { spec, alpha });
        }
        for f in Family::ALL {
            if !families.contains_key(&f) {
                return Err(format!("expedition.discovery.family.{} missing", f.key()));
            }
        }
        Ok(Self {
            families,
            radius_m: r,
            release_percent,
            gap_m: recipe.min_gap_m,
            attempts: recipe.attempts_per_family,
        })
    }

    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
}
