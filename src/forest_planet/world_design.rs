//! Versioned, immutable display labels for a curated existing selected world.
//! Nothing here builds terrain, changes VillageIds, pays frost progress, or
//! introduces a second map/route system. All names bind to actual layout data.
use crate::{
    layout::{VillageAnchor, VillageId},
    terrain::{ForestTerrainSettings, SelectedPlanetRecipe, biome::BIOME_RECIPE_VERSION},
};
use bevy::math::DVec3;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub const WORLD_DESIGN_VERSION: u32 = 1;
// File schema and actual frozen terrain recipe versions are different contracts.
const CURATED_SEED: u64 = 42;
const SELECTED_RECIPE_V1: u32 = 1;
const SELECTED_RECIPE_V2_CURATED: u32 = 2;
const MAX_BYTES: usize = 256 * 1024;
const MAX_VILLAGES: usize = 128;
const MAX_LANDMARKS: usize = 384;
const MAX_NAME_CHARS: usize = 96;
const MAX_ROLE_CHARS: usize = 64;
const MAX_DESCRIPTION_CHARS: usize = 1200;
// Rounding 15-decimal body coordinates from the design witness to TOML is
// harmless. Never silently accept a large vector error or a different location.
const UNIT_SQUARED_TOLERANCE: f64 = 1e-8;
const ANCHOR_DIRECTION_TOLERANCE: f64 = 1e-8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesignSize {
    Small,
    Medium,
    Large,
}
impl DesignSize {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }
    /// Immutable witness coordinates were authored for these exact selected
    /// profile terms. This is only an atlas-compatibility check; the generator
    /// continues to obtain its own physical settings from the frozen profile.
    fn witnessed_recipe(self, recipe: SelectedPlanetRecipe, radius_m: f64) -> bool {
        let (radius, graph, villages, links, subdivisions, resolution) = match self {
            Self::Small => (1000.0, 28, 6, 2, 8, 131_072),
            Self::Medium => (2000.0, 56, 24, 5, 8, 262_144),
            Self::Large => (6250.0, 128, 120, 16, 11, 1_048_576),
        };
        recipe.size_id == self.recipe_id()
            && matches!(
                recipe.version,
                SELECTED_RECIPE_V1 | SELECTED_RECIPE_V2_CURATED
            )
            && recipe.biome_version == BIOME_RECIPE_VERSION
            && radius_m == radius
            && recipe.graph_face_side == graph
            && recipe.village_count == villages
            && recipe.additional_links == links
            && recipe.vegetation_subdivisions == subdivisions
            && recipe.face_resolution == resolution
    }
    const fn recipe_id(self) -> u8 {
        match self {
            Self::Small => 0,
            Self::Medium => 1,
            Self::Large => 2,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VillageFile {
    id: u32,
    name: String,
    role: String,
    description: String,
    direction: Option<[f64; 3]>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LandmarkFile {
    name: String,
    kind: String,
    description: String,
    direction: [f64; 3],
    village_id: Option<u32>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignFile {
    version: u32,
    size: DesignSize,
    seed: u64,
    radius_m: f64,
    village_count: usize,
    title: String,
    theme: String,
    villages: Vec<VillageFile>,
    #[serde(default)]
    landmarks: Vec<LandmarkFile>,
}

/// Parsed file whose structural invariants are checked. Actual layout identity
/// is still checked once by the map adapter before exposing any of these labels.
#[derive(Debug)]
pub struct WorldDesign(DesignFile);

#[derive(Clone, Debug, PartialEq)]
pub struct VillageDesign {
    pub id: VillageId,
    pub name: String,
    pub role: String,
    pub description: String,
    /// Original actual anchor, not the possibly rounded TOML representation.
    pub direction: DVec3,
    /// True only for the existing generated home-village anchor, not a detached Main Base.
    pub is_generated_home: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LandmarkDesign {
    pub name: String,
    pub kind: String,
    pub description: String,
    pub direction: DVec3,
    pub village_id: Option<VillageId>,
}

/// Display-only data validated against the real selected layout and its seed.
/// No Deserialize or mutable slice access: UI reads borrowed immutable metadata.
#[derive(Debug)]
pub struct BoundWorldDesign {
    size: DesignSize,
    seed: u64,
    radius_m: f64,
    title: String,
    theme: String,
    villages: Box<[VillageDesign]>,
    landmarks: Box<[LandmarkDesign]>,
}
impl BoundWorldDesign {
    pub fn size(&self) -> DesignSize {
        self.size
    }
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn theme(&self) -> &str {
        &self.theme
    }
    pub fn villages(&self) -> &[VillageDesign] {
        &self.villages
    }
    pub fn landmarks(&self) -> &[LandmarkDesign] {
        &self.landmarks
    }
    /// Binary search over actual VillageIds, no copies/allocations or full planet scan.
    pub fn village(&self, id: VillageId) -> Option<&VillageDesign> {
        self.villages
            .binary_search_by_key(&id, |v| v.id)
            .ok()
            .map(|i| &self.villages[i])
    }
}

fn text(value: &str, max_chars: usize, context: &str) -> Result<(), String> {
    if value.is_empty()
        || value.trim() != value
        || value.chars().count() > max_chars
        || value.chars().any(char::is_control)
    {
        return Err(format!("world design: invalid/empty {context}"));
    }
    Ok(())
}
fn unit(raw: [f64; 3], label: &str) -> Result<DVec3, String> {
    let v = DVec3::from_array(raw);
    if !v.is_finite() || (v.length_squared() - 1.).abs() > UNIT_SQUARED_TOLERANCE {
        return Err(format!("world design: non-unit body direction for {label}"));
    }
    Ok(v.normalize())
}

impl WorldDesign {
    pub fn from_toml(source: &str) -> Result<Self, String> {
        if source.len() > MAX_BYTES {
            return Err("world design: source exceeds bounded size".into());
        }
        let d: DesignFile =
            toml::from_str(source).map_err(|e| format!("world design TOML: {e}"))?;
        if d.version != WORLD_DESIGN_VERSION {
            return Err(format!("world design: unsupported version {}", d.version));
        }
        if !d.radius_m.is_finite()
            || !(500. ..=10_000.).contains(&d.radius_m)
            || !(2..=MAX_VILLAGES).contains(&d.village_count)
            || d.villages.len() != d.village_count
            || d.landmarks.len() > MAX_LANDMARKS
        {
            return Err("world design: invalid radius/village count/landmark bound".into());
        }
        text(&d.title, MAX_NAME_CHARS, "title")?;
        text(&d.theme, MAX_DESCRIPTION_CHARS, "theme")?;
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for v in &d.villages {
            text(&v.name, MAX_NAME_CHARS, "village name")?;
            text(&v.role, MAX_ROLE_CHARS, "village role")?;
            text(&v.description, MAX_DESCRIPTION_CHARS, "village description")?;
            if !ids.insert(v.id) || !names.insert(v.name.to_lowercase()) {
                return Err(format!("world design: duplicate village ID/name {}", v.id));
            }
            if let Some(raw) = v.direction {
                unit(raw, &v.name)?;
            }
        }
        for l in &d.landmarks {
            text(&l.name, MAX_NAME_CHARS, "landmark name")?;
            text(&l.kind, MAX_ROLE_CHARS, "landmark kind")?;
            text(
                &l.description,
                MAX_DESCRIPTION_CHARS,
                "landmark description",
            )?;
            unit(l.direction, &l.name)?;
            if !names.insert(l.name.to_lowercase()) {
                return Err(format!("world design: duplicate map label {}", l.name));
            }
            if l.village_id.is_some_and(|id| !ids.contains(&id)) {
                return Err(format!(
                    "world design: unknown landmark village for {}",
                    l.name
                ));
            }
        }
        Ok(Self(d))
    }
    pub fn size(&self) -> DesignSize {
        self.0.size
    }
    pub fn seed(&self) -> u64 {
        self.0.seed
    }

    /// None means not the selected design world (legacy, different size/seed).
    /// For an applicable design, bad profile/ID/coordinate data returns Err;
    /// binding is atomic, never a partial list or an invented fallback label.
    pub(super) fn bind(
        &self,
        selected: Option<SelectedPlanetRecipe>,
        seed: u64,
        radius_m: f64,
        terrain_settings: ForestTerrainSettings,
        actual: &[VillageAnchor],
    ) -> Result<Option<BoundWorldDesign>, String> {
        let d = &self.0;
        let Some(recipe) = selected else {
            return Ok(None);
        };
        if recipe.size_id != d.size.recipe_id() || seed != d.seed {
            return Ok(None);
        }
        if !d.size.witnessed_recipe(recipe, radius_m)
            || radius_m.to_bits() != d.radius_m.to_bits()
            || usize::from(recipe.village_count) != d.village_count
            || actual.len() != d.village_count
            || terrain_settings != ForestTerrainSettings::default()
        {
            return Err(
                "world design: matching selector but foreign selected terrain/profile/count".into(),
            );
        }
        // Metadata is keyed by the actual immutable VillageId, not UI-list order.
        let actual: BTreeMap<_, _> = actual.iter().map(|v| (v.id, v)).collect();
        if actual.len() != d.village_count || actual.values().filter(|v| v.is_homebase).count() != 1
        {
            return Err("world design: actual anchors are not unique/complete".into());
        }
        let mut villages = Vec::with_capacity(d.village_count);
        for v in &d.villages {
            let id = VillageId(v.id);
            let anchor = actual
                .get(&id)
                .ok_or_else(|| format!("world design: unknown actual VillageId {}", v.id))?;
            if !anchor.direction.is_finite()
                || (anchor.direction.length_squared() - 1.).abs() > UNIT_SQUARED_TOLERANCE
            {
                return Err(format!("world design: invalid actual body anchor {}", v.id));
            }
            if let Some(raw) = v.direction {
                if unit(raw, &v.name)?.distance(anchor.direction) > ANCHOR_DIRECTION_TOLERANCE {
                    return Err(format!(
                        "world design: direction differs from actual village {}",
                        v.id
                    ));
                }
            }
            // The authored role remains text, not navigation authority. Reject
            // the explicit homebase label on a non-home anchor, and expose the
            // actual generated home flag separately (never the detached base).
            if v.role == "homebase" && !anchor.is_homebase {
                return Err(format!(
                    "world design: homebase role differs from actual village {}",
                    v.id
                ));
            }
            villages.push(VillageDesign {
                id,
                name: v.name.clone(),
                role: v.role.clone(),
                description: v.description.clone(),
                direction: anchor.direction,
                is_generated_home: anchor.is_homebase,
            });
        }
        // Complete bijection follows from checked equal counts and unique IDs.
        villages.sort_by_key(|v| v.id);
        let mut landmarks = Vec::with_capacity(d.landmarks.len());
        for l in &d.landmarks {
            let village_id = l.village_id.map(VillageId);
            if village_id.is_some_and(|id| !actual.contains_key(&id)) {
                return Err(format!(
                    "world design: unknown actual landmark village for {}",
                    l.name
                ));
            }
            landmarks.push(LandmarkDesign {
                name: l.name.clone(),
                kind: l.kind.clone(),
                description: l.description.clone(),
                direction: unit(l.direction, &l.name)?,
                village_id,
            });
        }
        Ok(Some(BoundWorldDesign {
            size: d.size,
            seed: d.seed,
            radius_m,
            title: d.title.clone(),
            theme: d.theme.clone(),
            villages: villages.into_boxed_slice(),
            landmarks: landmarks.into_boxed_slice(),
        }))
    }
}

// Assets are embedded into the executable so runtime stage recipes do not need
// another mutable-file lookup. Only parse the one actual selected size once at
// map construction; a legacy/foreign profile does not even parse the catalogue.
impl DesignSize {
    fn embedded(self) -> &'static str {
        match self {
            Self::Small => include_str!("../../assets/world_design/planet_small.toml"),
            Self::Medium => include_str!("../../assets/world_design/planet_medium.toml"),
            Self::Large => include_str!("../../assets/world_design/planet_large.toml"),
        }
    }
}

/// Bind an embedded catalogue only for the witnessed seed42 and exact selected
/// physical terms, V1 or the explicit unchanged-geography V2 curated marker.
/// Same-size arbitrary historical profiles continue to get no labels. Validate
/// every real village ID/coordinate even on V2 before exposing any metadata.
pub(super) fn bind_embedded(
    selected: Option<SelectedPlanetRecipe>,
    seed: u64,
    radius_m: f64,
    terrain_settings: ForestTerrainSettings,
    actual: &[VillageAnchor],
) -> Result<Option<BoundWorldDesign>, String> {
    let Some(recipe) = selected else {
        return Ok(None);
    };
    if seed != CURATED_SEED || terrain_settings != ForestTerrainSettings::default() {
        return Ok(None);
    }
    let size = match recipe.size_id {
        0 => DesignSize::Small,
        1 => DesignSize::Medium,
        2 => DesignSize::Large,
        _ => return Ok(None),
    };
    if !size.witnessed_recipe(recipe, radius_m) {
        return Ok(None);
    }
    let source = WorldDesign::from_toml(size.embedded())?;
    if source.size() != size || source.seed() != CURATED_SEED {
        return Err(
            "world design: embedded catalogue identity differs from witnessed size/seed".into(),
        );
    }
    source.bind(selected, seed, radius_m, terrain_settings, actual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout::{ForestLayout, ForestLayoutSettings},
        terrain::ForestTerrain,
    };
    use std::{fmt::Write, sync::OnceLock};

    fn fixture() -> &'static ForestLayout {
        static LAYOUT: OnceLock<ForestLayout> = OnceLock::new();
        LAYOUT.get_or_init(|| {
            let settings = ForestLayoutSettings {
                graph_face_side: 28,
                village_count: 6,
                additional_links: 2,
                ..ForestLayoutSettings::default()
            };
            let recipe = SelectedPlanetRecipe {
                size_id: 0,
                version: 1,
                face_resolution: crate::thaw::SMALL_FACE_RESOLUTION,
                graph_face_side: settings.graph_face_side,
                village_count: settings.village_count,
                additional_links: settings.additional_links,
                vegetation_subdivisions: settings.vegetation_subdivisions,
                biome_version: BIOME_RECIPE_VERSION,
            };
            let terrain = ForestTerrain::with_selected_recipe(
                42,
                1000.,
                ForestTerrainSettings::default(),
                recipe,
            )
            .unwrap();
            ForestLayout::new(&terrain, settings).unwrap()
        })
    }
    fn text() -> String {
        let l = fixture();
        let mut s = "version = 1\nsize = \"small\"\nseed = 42\nradius_m = 1000.0\nvillage_count = 6\ntitle = \"Fixture\"\ntheme = \"Layout fixture\"\n".to_owned();
        for (i, v) in l.villages().iter().rev().enumerate() {
            write!(s, "\n[[villages]]\nid = {}\nname = \"Village {}\"\nrole = \"{}\"\ndescription = \"A descriptive fixture\"\n", v.id.0, v.id.0, if v.is_homebase {"homebase"} else {"calm meadow"}).unwrap();
            // Optional direction intentionally absent on one row.
            if i != 0 {
                writeln!(
                    s,
                    "direction = [{:.15}, {:.15}, {:.15}]",
                    v.direction.x, v.direction.y, v.direction.z
                )
                .unwrap();
            }
        }
        write!(s, "\n[[landmarks]]\nname = \"Lookout\"\nkind = \"real route shoulder\"\ndescription = \"Display only\"\nkey_to_remove = \"not allowed\"\ndirection = [0.0, 0.0, 1.0]\nvillage_id = {}\n",l.villages()[0].id.0).unwrap();
        s.replace("key_to_remove = \"not allowed\"\n", "")
    }
    fn bind(d: &WorldDesign) -> Result<Option<BoundWorldDesign>, String> {
        let l = fixture();
        d.bind(
            l.selected_planet_recipe(),
            l.seed(),
            l.radius_m(),
            l.terrain_settings(),
            l.villages(),
        )
    }

    #[test]
    fn actual_layout_complete_ids_exact_anchors_and_borrowed_lookup() {
        let l = fixture();
        let d = WorldDesign::from_toml(&text()).unwrap();
        let bound = bind(&d).unwrap().unwrap();
        assert_eq!(bound.villages().len(), l.villages().len());
        assert_eq!(bound.landmarks().len(), 1);
        assert_eq!(bound.title(), "Fixture");
        assert_eq!(bound.seed(), 42);
        assert!(bound.villages().windows(2).all(|p| p[0].id < p[1].id));
        for v in l.villages() {
            let actual = bound.village(v.id).unwrap();
            assert_eq!(actual.direction, v.direction);
            assert_eq!(actual.is_generated_home, v.is_homebase);
            assert_eq!(actual as *const _, bound.village(v.id).unwrap() as *const _);
        }
        assert!(bound.village(VillageId(u32::MAX)).is_none());
    }
    #[test]
    fn malformed_schema_unknown_fields_version_and_count_fail() {
        let s = text();
        assert!(WorldDesign::from_toml(&s.replace("version = 1", "version = 2")).is_err());
        assert!(
            WorldDesign::from_toml(&s.replace("village_count = 6", "village_count = 5")).is_err()
        );
        assert!(WorldDesign::from_toml(&s.replace("theme =", "unknown =")).is_err());
        assert!(WorldDesign::from_toml(&s.replace("radius_m = 1000.0", "radius_m = nan")).is_err());
        assert!(
            WorldDesign::from_toml(&s.replace("size = \"small\"", "size = \"unknown\"")).is_err()
        );
        assert!(WorldDesign::from_toml(&s.replace("role = \"homebase\"", "role = \"\"")).is_err());
        assert!(
            WorldDesign::from_toml(&s.replace("kind = \"real route shoulder\"", "kind = \"\""))
                .is_err()
        );
    }
    #[test]
    fn duplicate_ids_or_labels_and_unknown_landmark_village_fail() {
        let s = text();
        let a = fixture().villages()[0].id.0;
        let b = fixture().villages()[1].id.0;
        assert!(
            WorldDesign::from_toml(&s.replacen(&format!("id = {b}"), &format!("id = {a}"), 1))
                .is_err()
        );
        assert!(
            WorldDesign::from_toml(&s.replace(&format!("Village {b}"), &format!("village {a}")))
                .is_err()
        );
        assert!(
            WorldDesign::from_toml(
                &s.replace("name = \"Lookout\"", &format!("name = \"Village {a}\""))
            )
            .is_err()
        );
        assert!(
            WorldDesign::from_toml(
                &s.replace(&format!("village_id = {a}"), "village_id = 4294967295")
            )
            .is_err()
        );
    }
    #[test]
    fn nonunit_and_other_unit_direction_fail_in_correct_phase() {
        let s = text();
        assert!(WorldDesign::from_toml(&s.replace("[0.0, 0.0, 1.0]", "[0.0, 0.0, 2.0]")).is_err());
        assert!(WorldDesign::from_toml(&s.replace("[0.0, 0.0, 1.0]", "[inf, 0.0, 1.0]")).is_err());
        let mut d = WorldDesign::from_toml(&s).unwrap();
        d.0.villages[0].direction = Some([0., 0., 1.]);
        assert!(bind(&d).is_err());
    }
    #[test]
    fn legacy_other_size_or_seed_unlabeled_without_error() {
        let d = WorldDesign::from_toml(&text()).unwrap();
        let l = fixture();
        assert!(
            d.bind(
                None,
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
        assert!(
            d.bind(
                l.selected_planet_recipe(),
                43,
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
        let mut foreign = l.selected_planet_recipe().unwrap();
        foreign.size_id = 1;
        assert!(
            d.bind(
                Some(foreign),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
    }
    #[test]
    fn embedded_catalogues_are_bounded_unique_and_actual_small_v1_v2_match() {
        let sizes = [
            (DesignSize::Small, 6, 7),
            (DesignSize::Medium, 24, 10),
            (DesignSize::Large, 120, 41),
        ];
        for (size, n, landmarks) in sizes {
            let d = WorldDesign::from_toml(size.embedded()).unwrap();
            assert_eq!(d.size(), size);
            assert_eq!(d.seed(), 42);
            assert_eq!(d.0.villages.len(), n);
            assert_eq!(d.0.landmarks.len(), landmarks);
        }
        let l = fixture();
        let mut recipe = l.selected_planet_recipe().unwrap();
        let v1 = bind_embedded(
            Some(recipe),
            l.seed(),
            l.radius_m(),
            l.terrain_settings(),
            l.villages(),
        )
        .unwrap()
        .unwrap();
        recipe.version = SELECTED_RECIPE_V2_CURATED;
        let v2 = bind_embedded(
            Some(recipe),
            l.seed(),
            l.radius_m(),
            l.terrain_settings(),
            l.villages(),
        )
        .unwrap()
        .unwrap();
        // Both recipe markers must verify these same actual source anchors;
        // this check is metadata-only, the live V2 generation is separately proved.
        assert_eq!(v1.villages(), v2.villages());
        assert_eq!(v1.landmarks(), v2.landmarks());
        assert_eq!(v1.title(), "Funkeltau");
        for v in l.villages() {
            assert_eq!(v2.village(v.id).unwrap().direction, v.direction);
        }
        recipe.additional_links += 1;
        assert!(
            bind_embedded(
                Some(recipe),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
        recipe.additional_links -= 1;
        assert!(
            bind_embedded(
                Some(recipe),
                43,
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
        assert!(
            bind_embedded(
                None,
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .unwrap()
            .is_none()
        );
        let mut bad_l = l.villages().to_vec();
        bad_l[0].id = VillageId(u32::MAX);
        assert!(
            bind_embedded(
                Some(recipe),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                &bad_l
            )
            .is_err()
        );
    }
    #[test]
    fn applicable_wrong_radius_recipe_count_and_actual_id_fail() {
        let l = fixture();
        let s = text();
        let d =
            WorldDesign::from_toml(&s.replace("radius_m = 1000.0", "radius_m = 1001.0")).unwrap();
        assert!(bind(&d).is_err());
        let d = WorldDesign::from_toml(&s).unwrap();
        let mut bad = l.selected_planet_recipe().unwrap();
        bad.version = 3;
        assert!(
            d.bind(
                Some(bad),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                l.villages()
            )
            .is_err()
        );
        assert!(
            d.bind(
                l.selected_planet_recipe(),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                &l.villages()[1..]
            )
            .is_err()
        );
        let mut wrong = l.villages().to_vec();
        wrong[0].id = VillageId(u32::MAX);
        assert!(
            d.bind(
                l.selected_planet_recipe(),
                l.seed(),
                l.radius_m(),
                l.terrain_settings(),
                &wrong
            )
            .is_err()
        );
        let mut bad_settings = l.terrain_settings();
        bad_settings.mean_elevation_m += 1.;
        assert!(
            d.bind(
                l.selected_planet_recipe(),
                l.seed(),
                l.radius_m(),
                bad_settings,
                l.villages()
            )
            .is_err()
        );
    }
}
