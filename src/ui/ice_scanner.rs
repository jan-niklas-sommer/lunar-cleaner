//! E106: read-only scanner from the authoritative radial depth field.
//! Level one exposes only the material currently visible; deeper information
//! is intentionally not returned to the HUD until the team unlocks it.
use crate::{
    balancing::strata::{MaterialId, ToolFamily},
    planet::{
        grid::PlanetGrid,
        surface_query::{ContactKind, DepthSurface, raycast},
        volume_round::VolumeRound,
    },
    shop::Inventory,
};
use bevy::math::DVec3;
use std::collections::BTreeSet;

pub const KEYS: [&str; 4] = ["scanner_2", "scanner_3", "scanner_4", "scanner_5"];
pub const LABELS: [&str; 4] = [
    "Tiefenscanner",
    "Schichtscanner",
    "Adernsensor",
    "Planetenscanner",
];
pub fn key_level(key: &str) -> Option<usize> {
    KEYS.iter().position(|k| *k == key).map(|i| i + 2)
}
pub fn level_from_keys(keys: &BTreeSet<String>) -> usize {
    1 + KEYS.iter().take_while(|k| keys.contains(**k)).count()
}
pub fn level(inventory: &Inventory) -> usize {
    level_from_keys(&inventory.tools)
}
pub fn valid_keys(keys: &BTreeSet<String>) -> bool {
    KEYS.iter()
        .skip(level_from_keys(keys) - 1)
        .all(|k| !keys.contains(*k))
}
pub fn price(volume: &VolumeRound, key: &str) -> Option<f64> {
    key_level(key).map(|n| volume.profile.strata.scanner_preise[n - 2])
}
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub material: Option<MaterialId>,
    pub efficiency: Option<f64>,
    pub tariff: Option<f64>,
    pub remaining: Option<f64>,
    pub layers: Vec<(MaterialId, f64)>,
    pub nearby: Vec<(MaterialId, u32)>,
}
/// A finite physical ray; no stale aim or hidden layer when looking at sky.
pub fn direction(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    eye: DVec3,
    look: DVec3,
) -> Option<DVec3> {
    let hit = raycast(
        &DepthSurface::new(grid, volume),
        eye,
        look,
        volume.profile.strata.scanner_reichweite_m,
    )
    .ok()??;
    (hit.kind != ContactKind::StartsInside).then_some(hit.direction)
}
fn column(
    volume: &VolumeRound,
    grid: &PlanetGrid,
    dir: DVec3,
) -> Option<crate::planet::excavation::SurfaceColumn> {
    let baseline = volume.strata.baseline(grid, &volume.relief);
    volume.excavation.sample_at(grid, &baseline, dir).ok()
}
pub fn read(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    dir: DVec3,
    tool: &str,
    level: usize,
) -> Option<Reading> {
    let c = column(volume, grid, dir)?;
    let material = c.exposed();
    let spec = material.and_then(|m| volume.profile.strata.materialien.get(&m));
    let efficiency = ToolFamily::for_tool_key(tool).and_then(|f| spec.map(|m| m.efficiency(f)));
    let tariff = spec.map(|v| v.erloes_pro_m3);
    let remaining = (level >= 2).then(|| c.remaining_m());
    let mut layers = Vec::new();
    if level >= 3 {
        let mut left = (c.remaining_m() * 1000.).round() as u32;
        for layer in c.baseline.layers() {
            let mm = left.min(layer.depth_mm);
            if mm > 0 {
                layers.push((
                    MaterialId::try_from(layer.material).ok()?,
                    mm as f64 / 1000.,
                ));
            }
            left -= mm;
            if left == 0 {
                break;
            }
        }
        layers.reverse();
    }
    let mut nearby = Vec::new();
    if level >= 4 {
        let dir = dir.try_normalize()?;
        let u = dir.any_orthonormal_vector();
        let v = dir.cross(u);
        let step = volume.profile.strata.scanner_ader_radius_m / grid.radius();
        let mut counts = [0u32; 8];
        for x in -2..=2 {
            for y in -2..=2 {
                let p = (dir + (u * x as f64 + v * y as f64) * (step / 2.)).normalize();
                if let Some(c) = column(volume, grid, p) {
                    let mut left = (c.remaining_m() * 1000.).round() as u32;
                    let mut seen = [false; 8];
                    for l in c.baseline.layers() {
                        let mm = left.min(l.depth_mm);
                        if mm > 0 && l.material < 8 {
                            seen[l.material as usize] = true;
                        }
                        left -= mm;
                        if left == 0 {
                            break;
                        }
                    }
                    for (i, found) in seen.into_iter().enumerate() {
                        if found {
                            counts[i] += 1;
                        }
                    }
                }
            }
        }
        nearby = MaterialId::ALL
            .into_iter()
            .filter_map(|m| (counts[m.index()] > 0).then_some((m, counts[m.index()])))
            .collect();
    }
    Some(Reading {
        material,
        efficiency,
        tariff,
        remaining,
        layers,
        nearby,
    })
}
/// Equal-angle global overview, bounded 24x12 samples; actual frozen columns,
/// not a fine raster or a fabricated heat map. Each entry is remaining mass
/// proxy in mm for a single deterministic grid direction, not exact global volume.
pub fn global_map(volume: &VolumeRound, grid: &PlanetGrid) -> Vec<[u32; 8]> {
    let mut map = Vec::with_capacity(288);
    for y in 0..12 {
        let lat = (y as f64 + 0.5) / 12. * std::f64::consts::PI - std::f64::consts::FRAC_PI_2;
        for x in 0..24 {
            let lon = (x as f64 + 0.5) / 24. * std::f64::consts::TAU;
            let p = DVec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            let mut mm = [0; 8];
            if let Some(c) = column(volume, grid, p) {
                let mut left = (c.remaining_m() * 1000.).round() as u32;
                for l in c.baseline.layers() {
                    let n = left.min(l.depth_mm);
                    if l.material < 8 {
                        mm[l.material as usize] += n;
                    }
                    left -= n;
                    if left == 0 {
                        break;
                    }
                }
            }
            map.push(mm);
        }
    }
    map
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scanner_unlocks_require_contiguous_team_levels() {
        let mut keys = BTreeSet::new();
        assert_eq!(level_from_keys(&keys), 1);
        keys.insert("scanner_3".into());
        assert!(!valid_keys(&keys));
        keys.insert("scanner_2".into());
        assert!(valid_keys(&keys));
        assert_eq!(level_from_keys(&keys), 3);
    }
}
