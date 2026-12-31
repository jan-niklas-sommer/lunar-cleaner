//! E289: explicit selected world-size contract. No legacy default or mutable
//! save/peer guessing. The configured geometry is read once before creating
//! a world; subsequent verification uses exact frozen terms and recipe identity.
use crate::{layout::ForestLayoutSettings, terrain::{ForestTerrain, ForestTerrainSettings, SelectedPlanetRecipe, biome::BIOME_RECIPE_VERSION}, thaw::{
    FINE_FACE_RESOLUTION, SMALL_FACE_RESOLUTION, LARGE_FACE_RESOLUTION,
    compact_frost_snapshot_version, FrostSurface,
}};
use serde::Deserialize;
use std::{fs, path::Path};

pub const PLANET_SIZE_PROFILE_VERSION: u32 = 1;
/// Explicit curated-world recipe. The TOML selector remains exactly V1.
pub const CURATED_PLANET_SIZE_PROFILE_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlanetSize {
    Small,
    #[default]
    Medium,
    Large,
}
impl PlanetSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
    pub const fn key(self) -> &'static str {
        match self { Self::Small => "small", Self::Medium => "medium", Self::Large => "large" }
    }
    pub const fn label_de(self) -> &'static str {
        match self { Self::Small => "Klein", Self::Medium => "Mittel", Self::Large => "Groß" }
    }
    pub const fn label_en(self) -> &'static str {
        match self { Self::Small => "Small", Self::Medium => "Medium", Self::Large => "Large" }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.key() == key)
    }
    const fn index(self) -> usize {
        match self { Self::Small => 0, Self::Medium => 1, Self::Large => 2 }
    }
    const fn raster(self) -> u32 {
        match self { Self::Small => SMALL_FACE_RESOLUTION, Self::Medium => FINE_FACE_RESOLUTION, Self::Large => LARGE_FACE_RESOLUTION }
    }
}

/// Validated immutable, privately constructed terms. No unchecked public fields
/// and no Deserialize on this type that could bypass the metric/profile guards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetSizeProfile {
    size: PlanetSize,
    version: u32,
    radius_m: f64,
    face_resolution: u32,
    layout: ForestLayoutSettings,
}
impl PlanetSizeProfile {
    pub const fn size(self) -> PlanetSize { self.size }
    pub const fn version(self) -> u32 { self.version }
    pub const fn radius_m(self) -> f64 { self.radius_m }
    pub const fn face_resolution(self) -> u32 { self.face_resolution }
    pub const fn layout_settings(self) -> ForestLayoutSettings { self.layout }
    pub fn diameter_m(self) -> f64 { self.radius_m * 2.0 }
    pub fn area_m2(self) -> f64 { 4.0 * std::f64::consts::PI * self.radius_m * self.radius_m }
    /// Maximum local projected cell width occurs at a cube-face centre.
    pub fn max_cell_width_m(self) -> f64 { self.diameter_m() / f64::from(self.face_resolution) }
    pub const fn compact_snapshot_version(self) -> u16 {
        compact_frost_snapshot_version(self.face_resolution)
    }
    pub fn matches_geometry(self, radius: f64, resolution: u32) -> bool {
        self.radius_m.to_bits() == radius.to_bits() && self.face_resolution == resolution
    }
    /// One actual terrain marker. It persists with the immutable sampler and
    /// is copied into layout provenance, never guessed from a nominal radius.
    pub(crate) fn terrain_recipe(self) -> SelectedPlanetRecipe {
        SelectedPlanetRecipe {
            size_id: self.size.index() as u8, version: self.version, face_resolution: self.face_resolution,
            graph_face_side: self.layout.graph_face_side, village_count: self.layout.village_count,
            additional_links: self.layout.additional_links, vegetation_subdivisions: self.layout.vegetation_subdivisions,
            biome_version: BIOME_RECIPE_VERSION,
        }
    }
    /// Opt-in only for an explicitly new curated world. Preserve the frozen
    /// physical size terms; never infer or upgrade a saved world by radius.
    pub fn with_curated_layout(self) -> Self {
        Self { version: CURATED_PLANET_SIZE_PROFILE_VERSION, ..self }
    }
    pub fn terrain(self, seed: u64) -> Result<ForestTerrain, String> {
        self.terrain_with_settings(seed, ForestTerrainSettings::default())
    }
    pub fn terrain_with_settings(self, seed: u64, settings: ForestTerrainSettings) -> Result<ForestTerrain, String> {
        ForestTerrain::with_selected_recipe(seed, self.radius_m, settings, self.terrain_recipe()).map_err(str::to_owned)
    }
    /// Rebuild the validated selected size from the actual sampler marker,
    /// without re-reading mutable TOML or inferring the size from the radius.
    pub(crate) fn from_terrain(terrain: &ForestTerrain) -> Result<Option<Self>, String> {
        let Some(recipe) = terrain.selected_planet_recipe() else { return Ok(None); };
        let size = *PlanetSize::ALL.get(recipe.size_id as usize).ok_or("invalid frozen size identifier")?;
        if !matches!(recipe.version, PLANET_SIZE_PROFILE_VERSION | CURATED_PLANET_SIZE_PROFILE_VERSION) || recipe.biome_version != BIOME_RECIPE_VERSION {
            return Err("unsupported frozen planet/biome recipe".into());
        }
        let p = SizeTerms {
            radius_m: terrain.radius_m(), face_resolution: recipe.face_resolution,
            graph_face_side: recipe.graph_face_side, village_count: recipe.village_count,
            additional_links: recipe.additional_links, vegetation_subdivisions: recipe.vegetation_subdivisions,
        }.validate(size, recipe.version)?;
        if p.terrain_recipe() != recipe { return Err("foreign frozen selected planet recipe".into()); }
        Ok(Some(p))
    }
    /// New selected worlds use the existing sparse compact storage. A large
    /// face must never materialize its full grid or legacy clear-tile map.
    pub fn new_frost(self) -> Result<FrostSurface, String> {
        FrostSurface::new_compact(self.radius_m, self.face_resolution)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeTerms {
    radius_m: f64,
    face_resolution: u32,
    graph_face_side: u16,
    village_count: u16,
    additional_links: u16,
    vegetation_subdivisions: u8,
}
impl SizeTerms {
    fn validate(self, size: PlanetSize, version: u32) -> Result<PlanetSizeProfile, String> {
        let error = |key| format!("waldplanet_sizes.{}.{}: ungültiges Weltgrößenprofil", size.key(), key);
        if !self.radius_m.is_finite() || !(500.0..=10_000.0).contains(&self.radius_m) {
            return Err(error("radius_m"));
        }
        if self.face_resolution != size.raster() {
            return Err(error("face_resolution"));
        }
        let layout = ForestLayoutSettings {
            graph_face_side: self.graph_face_side,
            village_count: self.village_count,
            additional_links: self.additional_links,
            vegetation_subdivisions: self.vegetation_subdivisions,
            // Preserve metres: roads, foundations, tools and vegetation do not
            // scale with the world radius. Only coarse density terms change.
            ..ForestLayoutSettings::default()
        };
        layout.validate(self.radius_m).map_err(error)?;
        let profile = PlanetSizeProfile {size, version, radius_m: self.radius_m, face_resolution: self.face_resolution, layout};
        // Bound resolution at the physical metre scale, not nominal cells per
        // face. Actual Hauch and ray/area acceptance is still a gameplay gate.
        if !(0.008..=0.020).contains(&profile.max_cell_width_m()) {
            return Err(error("radius_m / face_resolution"));
        }
        Ok(profile)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeConfig { version: u32, small: SizeTerms, medium: SizeTerms, large: SizeTerms }
#[derive(Deserialize)]
struct Config { waldplanet_sizes: SizeConfig }

/// The one configured profile table for the size selector. Missing/invalid
/// settings do not fall back silently. Legacy callers never load this table.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanetSizeProfiles { profiles: [PlanetSizeProfile; 3] }
impl PlanetSizeProfiles {
    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let path = asset_root.join("balancing.toml");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_toml(&source).map_err(|e| format!("{}: {e}", path.display()))
    }
    pub fn from_toml(source: &str) -> Result<Self, String> {
        let config: Config = toml::from_str(source).map_err(|e| format!("waldplanet_sizes: {e}"))?;
        let SizeConfig {version, small, medium, large} = config.waldplanet_sizes;
        if version != PLANET_SIZE_PROFILE_VERSION {
            return Err(format!("waldplanet_sizes.version: unbekannte Version {version}"));
        }
        let profiles = [small.validate(PlanetSize::Small, version)?, medium.validate(PlanetSize::Medium, version)?, large.validate(PlanetSize::Large, version)?];
        for p in profiles.windows(2) {
            let (a, b) = (p[0], p[1]);
            if !(a.radius_m < b.radius_m && a.layout.village_count < b.layout.village_count
                && a.layout.graph_face_side < b.layout.graph_face_side && a.layout.additional_links <= b.layout.additional_links) {
                return Err("waldplanet_sizes: Radien und Siedlungs-/Graphumfang müssen geordnet wachsen".into());
            }
        }
        Ok(Self {profiles})
    }
    pub fn get(&self, size: PlanetSize) -> PlanetSizeProfile { self.profiles[size.index()] }
    pub fn iter(&self) -> impl Iterator<Item = PlanetSizeProfile> + '_ { self.profiles.iter().copied() }
    /// Exact saved radius/raster lookup; a match is only a candidate, never
    /// permission to load. Rebuild and compare the old save/network recipe
    /// digest and storage schema before allocating the selected world.
    pub fn from_frozen_geometry(&self, radius: f64, resolution: u32) -> Result<PlanetSizeProfile, String> {
        self.iter().find(|p| p.matches_geometry(radius, resolution))
            .ok_or_else(|| "gespeicherte Planetengröße/Raster stimmt nicht mit einem ausgewählten Profil überein".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("../../assets/balancing.toml");

    #[test]
    fn curated_recipe_is_explicit_and_never_implicit_frozen_geometry_upgrade() {
        let table=PlanetSizeProfiles::from_toml(SOURCE).unwrap();
        for original in table.iter(){
            let curated=original.with_curated_layout();
            assert_ne!(curated,original);
            assert_eq!(curated.version(),CURATED_PLANET_SIZE_PROFILE_VERSION);
            assert_eq!(curated.with_curated_layout(),curated);
            assert_eq!(curated.radius_m(),original.radius_m());
            assert_eq!(curated.layout_settings(),original.layout_settings());
            assert_eq!(curated.face_resolution(),original.face_resolution());
            let a=original.terrain(42).unwrap();
            let b=curated.terrain(42).unwrap();
            assert_eq!(PlanetSizeProfile::from_terrain(&a).unwrap(),Some(original));
            assert_eq!(PlanetSizeProfile::from_terrain(&b).unwrap(),Some(curated));
            assert_eq!(table.from_frozen_geometry(b.radius_m(),curated.face_resolution()).unwrap(),original);
            for d in [bevy::math::DVec3::X,bevy::math::DVec3::Y,bevy::math::DVec3::NEG_Z]{
                assert_eq!(a.sample(d).unwrap().ground_position(),b.sample(d).unwrap().ground_position());
            }
        }
        assert!(PlanetSizeProfiles::from_toml(&SOURCE.replace("\r\n","\n").replacen("[waldplanet_sizes]\nversion = 1", "[waldplanet_sizes]\nversion = 2", 1)).is_err());
    }

    #[test]
    fn typed_presets_are_ordered_and_have_centimetre_resolution() {
        let table = PlanetSizeProfiles::from_toml(SOURCE).unwrap();
        assert_eq!(PlanetSize::default(), PlanetSize::Medium);
        let small = table.get(PlanetSize::Small);
        let medium = table.get(PlanetSize::Medium);
        let large = table.get(PlanetSize::Large);
        assert_eq!((small.radius_m(), small.face_resolution()), (1000.0, 131072));
        assert_eq!((medium.radius_m(), medium.face_resolution()), (2000.0, 262144));
        assert_eq!((large.radius_m(), large.face_resolution()), (6250.0, 1048576));
        assert_eq!(medium.layout_settings(), ForestLayoutSettings::default());
        assert!((large.area_m2()/medium.area_m2()-9.765625).abs()<1e-12);
        for p in table.iter() {
            assert_eq!(table.from_frozen_geometry(p.radius_m(),p.face_resolution()).unwrap(),p);
            let fresh=p.new_frost().unwrap();
            assert!(fresh.is_compact());
            assert_eq!(fresh.stored_tiles(),0);
            assert!(fresh.allocated_frost_bytes()<65536);
            assert_eq!(fresh.face_resolution(),p.face_resolution());
            assert!((fresh.total_area_m2()-p.area_m2()).abs() < 1e-6);
        }
        assert!(table.from_frozen_geometry(small.radius_m(),medium.face_resolution()).is_err());
        assert!(table.from_frozen_geometry(small.radius_m()+0.001,small.face_resolution()).is_err());
        assert!(table.from_frozen_geometry(f64::NAN,small.face_resolution()).is_err());
        assert!(PlanetSizeProfiles::from_toml("").is_err());
    }
}
