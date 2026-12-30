//! Frostspuren – a disposable, read-only view over the existing ForestSurfaceV1
//! session. No save, command, world clock, award, or renderer-owned frost.
pub mod areas;
pub mod chart;
pub mod ground;
pub mod objects;
pub mod page;
pub mod route;
pub mod session;
pub mod sight;
pub mod survey;

use serde::Deserialize;
use std::path::Path;

/// Reuse only the two E106 distances from balancing.toml. No strata, scanner
/// purchases or volume profile are constructed. These are maximum display
/// windows, never additional reach for a tool or a collision query.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Range {
    #[serde(rename = "scanner_reichweite_m")]
    pub outer_m: f64,
    #[serde(rename = "scanner_ader_radius_m")]
    pub near_m: f64,
}
impl Range {
    pub fn load(root: &Path) -> Result<Self, String> {
        let p = root.join("balancing.toml");
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Self::parse(&text)
    }
    fn parse(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Existing {
            eisschichten: Range,
        }
        let range = toml::from_str::<Existing>(text)
            .map_err(|e| format!("balancing.toml: {e}"))?
            .eisschichten;
        if !range.outer_m.is_finite() || range.outer_m <= 0. {
            return Err("eisschichten.scanner_reichweite_m muss positiv und endlich sein".into());
        }
        if !range.near_m.is_finite() || range.near_m <= 0. || range.near_m > range.outer_m {
            return Err("eisschichten.scanner_ader_radius_m muss positiv und höchstens scanner_reichweite_m sein".into());
        }
        Ok(range)
    }
}

#[cfg(test)]
mod tests;
