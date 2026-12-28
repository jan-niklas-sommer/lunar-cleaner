//! One canonical, versioned TOML profile for the spherical visual story.
//! Independent of legacy positional Balancing and native PreviewStory modules:
//! both binaries validate the exact same profile at their file boundary.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeSet, fs, path::Path};

const PROFILE_VERSION: u16 = 1;
const FRACTION_PPM: u32 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StoryProfile {
    version: u16,
    settings: StoryValues,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoryValues {
    village_region_extra_m: f64,
    village_milestones: Vec<VisualMilestone>,
    planet_completion_reward: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct VisualMilestone {
    id: u16,
    threshold_ppm: u32,
    status: VisualStatus,
    reward: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
enum VisualStatus {
    LightsOn,
    Habitable,
    Restored,
}

impl StoryProfile {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != PROFILE_VERSION {
            return Err("waldgeschichte.version: unsupported version".into());
        }
        let s = &self.settings;
        if !s.village_region_extra_m.is_finite() || s.village_region_extra_m < 0. {
            return Err("waldgeschichte.settings.village_region_extra_m: finite nonnegative metres required".into());
        }
        if s.village_milestones.len() != 3 {
            return Err(
                "waldgeschichte.settings.village_milestones: exactly three visual states required"
                    .into(),
            );
        }
        let mut ids = BTreeSet::new();
        let mut previous = 0;
        for (m, status) in s.village_milestones.iter().zip([
            VisualStatus::LightsOn,
            VisualStatus::Habitable,
            VisualStatus::Restored,
        ]) {
            if m.id == 0 || !ids.insert(m.id) {
                return Err("waldgeschichte.settings.village_milestones.id: nonzero unique stable IDs required".into());
            }
            if m.status != status || m.threshold_ppm <= previous || m.threshold_ppm > FRACTION_PPM {
                return Err("waldgeschichte.settings.village_milestones: canonical order LightsOn, Habitable, Restored with strictly increasing positive ppm thresholds required".into());
            }
            previous = m.threshold_ppm;
            // Deliberately do not bind story events to any new payout before an
            // approved shared, idempotent wallet policy is wired and verified.
            if m.reward != 0 {
                return Err("waldgeschichte.settings.village_milestones.reward: only zero permitted by visual-only profile v1".into());
            }
        }
        if s.planet_completion_reward != 0 {
            return Err("waldgeschichte.settings.planet_completion_reward: only zero permitted by visual-only profile v1".into());
        }
        Ok(())
    }

    /// Parse only the versioned story section from the shared balance file.
    /// Other sections are parsed by their established typed owners.
    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config {
            waldgeschichte: StoryProfile,
        }
        let config: Config = toml::from_str(source).map_err(|e| e.to_string())?;
        config.waldgeschichte.validate()?;
        Ok(config.waldgeschichte)
    }

    /// Strict bridge into the caller's existing StorySettings type. Using the
    /// same serde schema avoids a legacy binary depending on PreviewStory or
    /// maintaining its own copy of production balancing values. Actual native
    /// StorySettings deserialization is covered by the focused CPU contract.
    pub fn into_settings<T: DeserializeOwned>(self) -> Result<T, String> {
        self.validate()?;
        toml::Value::try_from(self.settings)
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|e| format!("waldgeschichte.settings: {e}"))
    }
}

/// Native use: let settings: crate::preview_story::StorySettings = load(asset_root)?;
/// Missing section/file and malformed or disallowed values are hard errors.
pub fn load<T: DeserializeOwned>(asset_root: &Path) -> Result<T, String> {
    let path = asset_root.join("balancing.toml");
    let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    from_toml(&source).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn from_toml<T: DeserializeOwned>(source: &str) -> Result<T, String> {
    StoryProfile::from_toml(source)?.into_settings()
}
