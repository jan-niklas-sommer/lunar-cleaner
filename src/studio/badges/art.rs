//! The single E185 art manifest (not an achievement catalog). E164 may consume
//! its SVG/PNG paths directly. No duplicate copies in production assets.
use super::model::{Art, BadgeState};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
pub const MANIFEST: &str = include_str!("../../../assets/studio/badge_art/manifest.toml");
#[derive(Deserialize, Debug)]
pub struct Artwork {
    pub id: String,
    pub title_key: String,
    pub description_key: String,
    pub locked_svg: String,
    pub started_svg: String,
    pub earned_svg: String,
    pub raster_pattern: String,
}
#[derive(Deserialize, Debug)]
struct File {
    schema_version: u32,
    sizes: Vec<u32>,
    states: Vec<String>,
    badges: Vec<Artwork>,
}
#[derive(Debug)]
pub struct ArtManifest {
    by_id: BTreeMap<Art, Artwork>,
    pub sizes: Vec<u32>,
}
impl Artwork {
    pub fn svg(&self, state: BadgeState) -> &str {
        match state {
            BadgeState::Locked => &self.locked_svg,
            BadgeState::Started => &self.started_svg,
            BadgeState::Earned => &self.earned_svg,
        }
    }
    pub fn raster(&self, state: BadgeState, size: u32) -> String {
        self.raster_pattern
            .replace("{state}", state.key())
            .replace("{size}", &size.to_string())
    }
}
impl ArtManifest {
    pub fn load() -> Result<Self, String> {
        Self::parse(MANIFEST)
    }
    pub fn parse(text: &str) -> Result<Self, String> {
        let x: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if x.schema_version != 1
            || x.sizes != [24, 48, 96, 192]
            || x.states.iter().map(String::as_str).collect::<Vec<_>>()
                != BadgeState::ALL.map(BadgeState::key)
        {
            return Err("unexpected badge-art manifest version or variants".into());
        }
        let mut by_id = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for a in x.badges {
            let id = Art::parse(&a.id).ok_or_else(|| format!("unknown art ID {}", a.id))?;
            if a.title_key != format!("badges.motif.{}.title", a.id)
                || a.description_key != format!("badges.motif.{}.description", a.id)
                || a.raster_pattern
                    != format!("studio/badge_art/raster/{}-{{state}}-{{size}}.png", a.id)
            {
                return Err("unstable or unsafe badge asset path/label".into());
            }
            for s in BadgeState::ALL {
                let svg = a.svg(s);
                if svg != format!("studio/badge_art/svg/{}-{}.svg", a.id, s.key())
                    || !seen.insert(svg.to_string())
                {
                    return Err("unsafe or duplicate SVG".into());
                }
                for &size in &x.sizes {
                    if !seen.insert(a.raster(s, size)) {
                        return Err("duplicate raster".into());
                    }
                }
            }
            if by_id.insert(id, a).is_some() {
                return Err("duplicate art ID".into());
            }
        }
        if by_id.len() != Art::ALL.len() {
            return Err("missing badge artwork".into());
        }
        Ok(Self {
            by_id,
            sizes: x.sizes,
        })
    }
    pub fn artwork(&self, id: Art) -> &Artwork {
        self.by_id.get(&id).expect("validated art manifest")
    }
}
