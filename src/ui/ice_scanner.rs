//! E106: read-only scanner from the authoritative radial depth field.
//! Level one exposes only the material currently visible; deeper information
//! is intentionally not returned to the HUD until the team unlocks it.
use crate::{
    balancing::strata::{MaterialId, ToolFamily},
    planet::{
        grid::PlanetGrid,
        surface_query::{ContactKind, DepthSurface, SurfaceHit, raycast},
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
    /// Number of successfully sampled columns; zero until level four.
    pub nearby_samples: u32,
}
/// A finite physical ray; no stale aim or hidden layer when looking at sky.
fn physical_hit(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    eye: DVec3,
    look: DVec3,
    range_m: f64,
) -> Option<SurfaceHit> {
    let hit = raycast(&DepthSurface::new(grid, volume), eye, look, range_m).ok()??;
    (hit.kind != ContactKind::StartsInside).then_some(hit)
}

pub fn direction(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    eye: DVec3,
    look: DVec3,
) -> Option<DVec3> {
    physical_hit(
        grid,
        volume,
        eye,
        look,
        volume.profile.strata.scanner_reichweite_m,
    )
    .map(|h| h.direction)
}
fn column(
    volume: &VolumeRound,
    grid: &PlanetGrid,
    dir: DVec3,
) -> Option<crate::planet::excavation::SurfaceColumn> {
    let baseline = volume.strata.baseline(grid, &volume.relief);
    volume.excavation.sample_at(grid, &baseline, dir).ok()
}
fn read_basic(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    dir: DVec3,
    tool: &str,
    level: usize,
) -> Option<Reading> {
    let c = column(volume, grid, dir)?;
    let material = c.exposed();
    let spec = material.and_then(|m| volume.profile.strata.materialien.get(&m));
    let family = ToolFamily::for_tool_key(tool).or_else(|| ToolFamily::for_vehicle_key(tool));
    let efficiency = family.and_then(|f| spec.map(|m| m.efficiency(f)));
    let tariff = spec.map(|v| v.erloes_pro_m3);
    let remaining = (level >= 2).then(|| c.remaining_m());
    let mut layers = Vec::new();
    if level >= 3 {
        for layer in c.baseline.remaining_layers(c.cell).into_iter().rev() {
            layers.push((
                MaterialId::try_from(layer.material).ok()?,
                f64::from(layer.depth_mm) / 1000.0,
            ));
        }
    }
    Some(Reading {
        material,
        efficiency,
        tariff,
        remaining,
        layers,
        nearby: Vec::new(),
        nearby_samples: 0,
    })
}

/// 25 genuine reference-column samples, all *within* the configured radius.
/// Clamp the square corners to the disk instead of quietly reporting beyond it.
fn read_nearby(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    dir: DVec3,
) -> (Vec<(MaterialId, u32)>, u32) {
    let Some(dir) = dir.try_normalize() else {
        return (Vec::new(), 0);
    };
    let u = dir.any_orthonormal_vector();
    let v = dir.cross(u);
    let step = volume.profile.strata.scanner_ader_radius_m / grid.radius();
    let mut counts = [0u32; 8];
    let mut samples = 0;
    for x in -2..=2 {
        for y in -2..=2 {
            let offset = u * f64::from(x) + v * f64::from(y);
            let offset = offset / offset.length().max(2.0);
            let p = (dir + offset * step).normalize();
            if let Some(c) = column(volume, grid, p) {
                samples += 1;
                for (i, n) in c.baseline.material_mm(c.cell).into_iter().enumerate() {
                    if n > 0 {
                        counts[i] += 1;
                    }
                }
            }
        }
    }
    let nearby = MaterialId::ALL
        .into_iter()
        .filter_map(|m| (counts[m.index()] > 0).then_some((m, counts[m.index()])))
        .collect();
    (nearby, samples)
}

/// Immediate exact reading for tests and explicitly requested snapshots.
pub fn read(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    dir: DVec3,
    tool: &str,
    level: usize,
) -> Option<Reading> {
    let mut reading = read_basic(grid, volume, dir, tool, level)?;
    if level >= 4 {
        (reading.nearby, reading.nearby_samples) = read_nearby(grid, volume, dir);
    }
    Some(reading)
}

/// Rendering cache limits: fixed UI refresh cadence, not gameplay latency.
/// Same pose and unchanged geometry require no new physical ray. A changing
/// view is refreshed at most every 75 ms; 25 deep probes at most every 250 ms.
const AIM_REFRESH_S: f64 = 0.075;
const NEAR_REFRESH_S: f64 = 0.250;
const POSE_EPS_M: f64 = 0.001;
const LOOK_EPS: f64 = 1e-8;
const HIT_APERTURE_M: f64 = 0.075;
const NEAR_REUSE_M: f64 = 0.15;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Context {
    epoch: u64,
    seed: u64,
    level: usize,
    range_bits: u64,
    tool: String,
}
#[derive(Clone, Debug)]
struct RayReading {
    eye: DVec3,
    look: DVec3,
    seq: Option<u64>,
    at: f64,
    hit: Option<SurfaceHit>,
    reading: Option<Reading>,
}
#[derive(Clone, Debug)]
struct NearbyReading {
    dir: DVec3,
    seq: Option<u64>,
    at: f64,
    materials: Vec<(MaterialId, u32)>,
    samples: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ScanOutput {
    pub direction: Option<DVec3>,
    pub reading: Option<Reading>,
    /// Aim changed substantially before the next bounded refresh. Do not
    /// show yesterday's material at this new reticle position.
    pub pending: bool,
}

#[derive(Default)]
pub struct LocalScanCache {
    context: Option<Context>,
    ray: Option<RayReading>,
    near: Option<NearbyReading>,
    #[cfg(test)]
    rays: u32,
    #[cfg(test)]
    probe_batches: u32,
}
impl LocalScanCache {
    pub fn clear(&mut self) {
        self.context = None;
        self.ray = None;
        self.near = None;
    }

    pub fn update(
        &mut self,
        now: f64,
        epoch: u64,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        eye: DVec3,
        look: DVec3,
        tool: &str,
        level: usize,
    ) -> ScanOutput {
        self.update_researched(now, epoch, grid, volume, eye, look, tool, level, None)
    }
    /// Physical scan distance of the selected frozen Geology path. This does
    /// not unlock deeper strata, nearby-vein fields or another scanner rank.
    pub fn update_researched(
        &mut self,
        now: f64,
        epoch: u64,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        eye: DVec3,
        look: DVec3,
        tool: &str,
        level: usize,
        research: Option<&crate::economy::research::ResearchState>,
    ) -> ScanOutput {
        let range_m = crate::economy::research::checked_scale(
            volume.profile.strata.scanner_reichweite_m,
            crate::economy::research::ResearchEffects::from_state(research).scanner_range,
            "Scannerreichweite",
        );
        let Some(look) = look.try_normalize() else {
            self.clear();
            return ScanOutput::default();
        };
        if !eye.is_finite() || eye.length_squared() < 1e-20 || !now.is_finite() {
            self.clear();
            return ScanOutput::default();
        }
        let seq = volume.accounting.last_seq();
        let same_context = self.context.as_ref().is_some_and(|c| {
            c.epoch == epoch
                && c.seed == volume.profile.seed.0
                && c.level == level
                && c.range_bits == range_m.to_bits()
                && c.tool == tool
        });
        let rewind = self.ray.as_ref().is_some_and(|r| now < r.at || seq < r.seq);
        if !same_context || rewind {
            // A new/changed unlock, selected tool, or snapshot must never
            // inherit a formerly permitted deep reading. Refresh immediately.
            self.clear();
            self.context = Some(Context {
                epoch,
                seed: volume.profile.seed.0,
                level,
                range_bits: range_m.to_bits(),
                tool: tool.into(),
            });
        }
        let moved = self.ray.as_ref().is_none_or(|r| {
            r.eye.distance_squared(eye) > POSE_EPS_M * POSE_EPS_M
                || r.look.distance_squared(look) > LOOK_EPS
        });
        let changed = self.ray.as_ref().is_none_or(|r| r.seq != seq);
        let due = self
            .ray
            .as_ref()
            .is_none_or(|r| now - r.at >= AIM_REFRESH_S);
        if due && (moved || changed) {
            let hit = physical_hit(grid, volume, eye, look, range_m);
            #[cfg(test)]
            {
                self.rays += 1;
            }
            let reading = hit.and_then(|h| read_basic(grid, volume, h.direction, tool, level));
            self.ray = Some(RayReading {
                eye,
                look,
                seq,
                at: now,
                hit,
                reading,
            });
        }
        let Some(ray) = self.ray.as_ref() else {
            return ScanOutput::default();
        };
        let Some(hit) = ray.hit else {
            return ScanOutput {
                pending: moved && !due,
                ..Default::default()
            };
        };
        // Current ray must still point at the cached physical contact.
        // On rapid rotation/sky/behind/range exit, suppress old readings
        // immediately rather than pretending a different surface is under aim.
        let to = hit.point - eye;
        let along = to.dot(look);
        let lateral = (to - look * along).length_squared();
        if along < 0.0 || along > range_m || lateral > HIT_APERTURE_M * HIT_APERTURE_M {
            return ScanOutput {
                pending: true,
                ..Default::default()
            };
        }
        let mut reading = ray.reading.clone();
        if level >= 4 && reading.is_some() {
            let near_moved = self.near.as_ref().is_none_or(|n| {
                n.dir.distance_squared(hit.direction) * grid.radius().powi(2) > NEAR_REUSE_M.powi(2)
            });
            let near_changed = self.near.as_ref().is_none_or(|n| n.seq != seq);
            let near_due = self
                .near
                .as_ref()
                .is_none_or(|n| now - n.at >= NEAR_REFRESH_S);
            if near_due && (near_moved || near_changed) {
                let (materials, samples) = read_nearby(grid, volume, hit.direction);
                #[cfg(test)]
                {
                    self.probe_batches += 1;
                }
                self.near = Some(NearbyReading {
                    dir: hit.direction,
                    seq,
                    at: now,
                    materials,
                    samples,
                });
            }
            if let (Some(read), Some(near)) = (&mut reading, &self.near) {
                // If aim has travelled beyond this local neighborhood's
                // reuse tolerance, omit the old veins while the next batch
                // is pending. Never send this field before level four.
                if near.dir.distance_squared(hit.direction) * grid.radius().powi(2)
                    <= NEAR_REUSE_M.powi(2)
                {
                    read.nearby = near.materials.clone();
                    read.nearby_samples = near.samples;
                }
            }
        }
        ScanOutput {
            direction: Some(hit.direction),
            reading,
            pending: false,
        }
    }
}

/// Read-only 24×12 global overview, bounded 288 actual frozen columns; not
/// a global fine raster. Invalid samples are distinct from truly bare ground.
pub const MAP_WIDTH: usize = 24;
pub const MAP_HEIGHT: usize = 12;
pub type GlobalSample = Option<[u32; 8]>;

pub fn global_direction(index: usize) -> Option<DVec3> {
    if index >= MAP_WIDTH * MAP_HEIGHT {
        return None;
    }
    let y = index / MAP_WIDTH;
    let x = index % MAP_WIDTH;
    let lat =
        (y as f64 + 0.5) / MAP_HEIGHT as f64 * std::f64::consts::PI - std::f64::consts::FRAC_PI_2;
    let lon = (x as f64 + 0.5) / MAP_WIDTH as f64 * std::f64::consts::TAU;
    Some(DVec3::new(
        lat.cos() * lon.cos(),
        lat.sin(),
        lat.cos() * lon.sin(),
    ))
}
pub fn global_index(dir: DVec3) -> Option<usize> {
    let d = dir.try_normalize()?;
    let y = ((d.y.clamp(-1.0, 1.0).asin() + std::f64::consts::FRAC_PI_2) / std::f64::consts::PI
        * MAP_HEIGHT as f64)
        .floor()
        .clamp(0.0, (MAP_HEIGHT - 1) as f64) as usize;
    let x = (d.z.atan2(d.x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
        * MAP_WIDTH as f64)
        .floor()
        .clamp(0.0, (MAP_WIDTH - 1) as f64) as usize;
    Some(y * MAP_WIDTH + x)
}

/// Deny the global data itself before full contiguous team unlock.
pub fn global_map(
    volume: &VolumeRound,
    grid: &PlanetGrid,
    level: usize,
) -> Option<Vec<GlobalSample>> {
    if level < 5 {
        return None;
    }
    Some(
        (0..MAP_WIDTH * MAP_HEIGHT)
            .map(|i| {
                let p = global_direction(i)?;
                let c = column(volume, grid, p)?;
                let mm = c.baseline.material_mm(c.cell);
                let mut out = [0u32; 8];
                for (i, n) in mm.into_iter().enumerate() {
                    out[i] = u32::try_from(n).ok()?;
                }
                Some(out)
            })
            .collect(),
    )
}

/// Level five depicts the rarest remaining material in each real sampled
/// column (not just thickest, which could hide thin rare veins indefinitely).
/// The panel explicitly states this occurrence rule and its sparse coverage.
pub fn rarest_present(volume: &VolumeRound, mm: &[u32; 8]) -> Option<MaterialId> {
    MaterialId::ALL
        .into_iter()
        .filter(|m| mm[m.index()] > 0)
        .min_by(|a, b| {
            volume
                .profile
                .material(*a)
                .verteilungsgewicht
                .total_cmp(&volume.profile.material(*b).verteilungsgewicht)
                .then_with(|| b.index().cmp(&a.index()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::{
            depth_store::DepthCell,
            patch::{PATCH_CELLS, PatchBits},
        },
    };

    fn fixture() -> (Balancing, PlanetGrid, VolumeRound) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        (values, grid, volume)
    }

    #[test]
    fn e128_geology_extends_real_scanner_ray_without_unlocking_levels_and_invalidates_cache() {
        use crate::economy::research::{ResearchNode, ResearchTrack, fixture_research};
        let (_, grid, volume) = fixture();
        let geo = fixture_research(&[ResearchNode::new(ResearchTrack::Geology, 1)]);
        let therm = fixture_research(&[ResearchNode::new(ResearchTrack::Thermodynamics, 1)]);
        let zero = fixture_research(&[]);
        let dir = volume.relief.start_direction();
        let outer = volume.outer_radius(&grid, dir).unwrap();
        let base = volume.profile.strata.scanner_reichweite_m;
        let eye = dir * (outer + base * 1.04);
        let mut cache = LocalScanCache::default();
        assert!(
            cache
                .update(1., 1, &grid, &volume, eye, -dir, "atem", 1)
                .reading
                .is_none()
        );
        assert!(
            cache
                .update_researched(1.001, 1, &grid, &volume, eye, -dir, "atem", 1, Some(&zero))
                .reading
                .is_none()
        );
        assert!(
            cache
                .update_researched(1.002, 1, &grid, &volume, eye, -dir, "atem", 1, Some(&therm))
                .reading
                .is_none()
        );
        let result =
            cache.update_researched(1.003, 1, &grid, &volume, eye, -dir, "atem", 1, Some(&geo));
        let reading = result
            .reading
            .expect("actual physical ray into Geology extra range");
        assert!(reading.material.is_some());
        assert!(reading.remaining.is_none());
        assert!(reading.layers.is_empty());
        assert_eq!(reading.nearby_samples, 0);
        // Same epoch, position, clock cadence and unlock. Losing the rank
        // must immediately discard now out-of-range data, not wait 75 ms.
        assert!(
            cache
                .update_researched(1.004, 1, &grid, &volume, eye, -dir, "atem", 1, Some(&zero))
                .reading
                .is_none()
        );
        let close = dir * (outer + base * 0.9);
        let ordinary = cache.update(1.2, 2, &grid, &volume, close, -dir, "atem", 3);
        let rank0 =
            cache.update_researched(1.2, 3, &grid, &volume, close, -dir, "atem", 3, Some(&zero));
        assert_eq!(ordinary.reading, rank0.reading);
        println!(
            "E128 true scanner ray: base {base:.1}m, geology rank1 {:.2}m, tested outside base with unchanged rank1 information",
            base * geo.effects().scanner_range
        );
    }

    #[test]
    fn scanner_uses_vehicle_heat_not_holstered_hand_tool_and_transport_has_no_heat() {
        let (_, grid, volume) = fixture();
        let dir = volume.relief.start_direction();
        let snow = volume.profile.material(MaterialId::Snow);
        let breath = read(&grid, &volume, dir, "atem", 1).unwrap();
        assert_eq!(breath.material, Some(MaterialId::Snow));
        assert_eq!(breath.efficiency, Some(snow.efficiency(ToolFamily::Breath)));
        for (key, family) in [
            ("unimog", ToolFamily::GasMachine),
            ("hovercraft", ToolFamily::GasMachine),
            ("raumschiff", ToolFamily::Plasma),
        ] {
            let reading = read(&grid, &volume, dir, key, 1).unwrap();
            assert_eq!(reading.material, breath.material);
            assert_eq!(reading.tariff, breath.tariff);
            assert_eq!(reading.efficiency, Some(snow.efficiency(family)));
            assert!(reading.layers.is_empty() && reading.nearby.is_empty());
        }
        for key in ["g_klasse", "cessna", ""] {
            let reading = read(&grid, &volume, dir, key, 1).unwrap();
            assert_eq!(reading.efficiency, None);
            assert_eq!(reading.material, breath.material);
            assert_eq!(reading.tariff, breath.tariff);
        }
        let eye = dir * (volume.outer_radius(&grid, dir).unwrap() + 1.5);
        let mut cache = LocalScanCache::default();
        for (i, key, eff) in [
            (0, "atem", breath.efficiency),
            (1, "unimog", Some(snow.efficiency(ToolFamily::GasMachine))),
            (2, "g_klasse", None),
            (3, "atem", breath.efficiency),
        ] {
            let result = cache.update(f64::from(i) * 0.001, 1, &grid, &volume, eye, -dir, key, 1);
            assert_eq!(result.reading.unwrap().efficiency, eff);
        }
        assert_eq!(
            cache.rays, 4,
            "seat changes invalidate prior cached heat source immediately"
        );
    }

    #[test]
    fn actual_thin_snow_over_generated_crystal_and_active_material_switch() {
        let (_, grid, mut volume) = fixture();
        // Coarse generated samples only, not a fine-cell/global search.
        // Choose a real E96 column containing a hidden crystal vein.
        let (index, dir, initial) = (0..MAP_WIDTH * MAP_HEIGHT)
            .find_map(|i| {
                let p = global_direction(i)?;
                let c = column(&volume, &grid, p)?;
                (c.exposed() == Some(MaterialId::Snow)
                    && c.baseline.material_mm(c.cell)[MaterialId::Crystal.index()] > 0)
                    .then_some((i, p, c))
            })
            .expect("actual seeded crystal-bearing snow column");
        let top = initial.baseline.layers().last().unwrap();
        assert_eq!(top.material, MaterialId::Snow as u8);
        let mut mask: PatchBits = [0; PATCH_CELLS];
        mask[usize::from(initial.y)] = 1u64 << initial.x;
        // Exact controlled depth state, not free economy or runtime producer.
        let baseline = volume.strata.baseline(&grid, &volume.relief);
        volume
            .excavation
            .depth_mut()
            .edit_mask(initial.key, &mask, &baseline, |_, _, _| DepthCell {
                removed_mm: top.depth_mm - 1,
                residual_heat_uj: 0,
            })
            .unwrap();
        let first = read(&grid, &volume, dir, "atem", 1).unwrap();
        assert_eq!(first.material, Some(MaterialId::Snow));
        assert_eq!(
            first.efficiency,
            Some(
                volume
                    .profile
                    .material(MaterialId::Snow)
                    .efficiency(ToolFamily::Breath)
            )
        );
        assert_eq!(
            first.tariff,
            Some(volume.profile.material(MaterialId::Snow).erloes_pro_m3)
        );
        assert_eq!(first.remaining, None);
        assert!(first.layers.is_empty());
        assert!(first.nearby.is_empty());
        assert_eq!(first.nearby_samples, 0);
        let second = read(&grid, &volume, dir, "atem", 2).unwrap();
        assert!(second.remaining.unwrap() > 0.0);
        assert!(second.layers.is_empty());
        let third = read(&grid, &volume, dir, "atem", 3).unwrap();
        assert_eq!(third.layers[0], (MaterialId::Snow, 0.001));
        assert!(third.layers.iter().any(|(m, _)| *m == MaterialId::Crystal));
        assert!(third.nearby.is_empty());
        let fourth = read(&grid, &volume, dir, "atem", 4).unwrap();
        assert_eq!(fourth.nearby_samples, 25);
        assert!(
            fourth
                .nearby
                .iter()
                .any(|(m, n)| *m == MaterialId::Crystal && *n > 0)
        );
        assert!(global_map(&volume, &grid, 4).is_none());
        let before = global_map(&volume, &grid, 5).unwrap();
        assert_eq!(before[index].unwrap()[MaterialId::Snow.index()], 1);
        assert_eq!(before.len(), 288);
        for (i, sample) in before.iter().enumerate() {
            let p = global_direction(i).unwrap();
            assert_eq!(global_index(p), Some(i));
            let exact = column(&volume, &grid, p)
                .map(|c| c.baseline.material_mm(c.cell).map(|mm| mm as u32));
            assert_eq!(*sample, exact);
        }
        let above: u32 = initial
            .baseline
            .layers()
            .iter()
            .rev()
            .take_while(|l| l.material != MaterialId::Crystal as u8)
            .map(|l| l.depth_mm)
            .sum();
        let baseline = volume.strata.baseline(&grid, &volume.relief);
        volume
            .excavation
            .depth_mut()
            .edit_mask(initial.key, &mask, &baseline, |_, _, _| DepthCell {
                removed_mm: above,
                residual_heat_uj: 0,
            })
            .unwrap();
        let changed = read(&grid, &volume, dir, "atem", 1).unwrap();
        assert_eq!(changed.material, Some(MaterialId::Crystal));
        assert_eq!(
            changed.efficiency,
            Some(
                volume
                    .profile
                    .material(MaterialId::Crystal)
                    .efficiency(ToolFamily::Breath)
            )
        );
        assert_eq!(
            changed.tariff,
            Some(volume.profile.material(MaterialId::Crystal).erloes_pro_m3)
        );
        assert!(changed.layers.is_empty() && changed.nearby.is_empty());
        let detailed = read(&grid, &volume, dir, "plasmapistole", 3).unwrap();
        assert_eq!(detailed.layers[0].0, MaterialId::Crystal);
        assert_eq!(
            detailed.efficiency,
            Some(
                volume
                    .profile
                    .material(MaterialId::Crystal)
                    .efficiency(ToolFamily::Plasma)
            )
        );
        let after = global_map(&volume, &grid, 5).unwrap();
        assert_ne!(before[index], after[index]);
        assert_eq!(after[index].unwrap()[MaterialId::Snow.index()], 0);
        println!(
            "E106 actual seeded global sample {index}: thin snow 1 mm, crystal exposed, levels hidden correctly"
        );
    }

    #[test]
    fn local_aim_and_nearby_cache_refresh_on_unlock_epoch_geometry_and_sky() {
        use crate::{
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit as HeatShape},
            tools::{
                breath,
                thermal::{self, ToolEmission},
            },
        };
        let (values, grid, mut volume) = fixture();
        let dir = volume.relief.start_direction();
        let eye = dir * (volume.outer_radius(&grid, dir).unwrap() + 1.5);
        let mut cache = LocalScanCache::default();
        for frame in 0..120 {
            let r = cache.update(
                frame as f64 / 120.0,
                1,
                &grid,
                &volume,
                eye,
                -dir,
                "atem",
                4,
            );
            assert!(r.reading.as_ref().is_some_and(|r| r.nearby_samples == 25));
        }
        assert_eq!(
            (cache.rays, cache.probe_batches),
            (1, 1),
            "static aim 120 frames avoids repeated ray/probes"
        );
        let low = cache
            .update(1.001, 1, &grid, &volume, eye, -dir, "atem", 1)
            .reading
            .unwrap();
        assert!(low.layers.is_empty() && low.nearby.is_empty() && low.remaining.is_none());
        assert_eq!((cache.rays, cache.probe_batches), (2, 1));
        assert!(
            cache
                .update(1.002, 1, &grid, &volume, eye, -dir, "atem", 4)
                .reading
                .unwrap()
                .nearby_samples
                == 25
        );
        assert_eq!((cache.rays, cache.probe_batches), (3, 2));
        // Rejoin with identical view and same seed/level must still refresh.
        cache.update(1.003, 2, &grid, &volume, eye, -dir, "atem", 4);
        assert_eq!((cache.rays, cache.probe_batches), (4, 3));
        let away = cache.update(1.004, 2, &grid, &volume, eye, dir, "atem", 4);
        assert!(
            away.reading.is_none() && away.direction.is_none(),
            "no old material immediately on sky turn"
        );
        let sky = cache.update(1.1, 2, &grid, &volume, eye, dir, "atem", 4);
        assert!(sky.reading.is_none());
        let before = cache.rays;
        // New actual successful heat offer changes E101 geometry revision.
        let ToolEmission::Pulse { hit: offer, .. } =
            thermal::tool_emission(&values, &volume.profile, "atem").unwrap()
        else {
            panic!("pulse");
        };
        let atem = &values.werkzeuge["atem"];
        let hit = VolumeHit {
            surface: HeatShape {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: breath::pulse_radius_m(atem)
                        + crate::planet::patch::CELL_M * std::f64::consts::FRAC_1_SQRT_2,
                },
                thermal: Some(offer),
                max_area_m2: Some(breath::pulse_area_m2(atem)),
            },
            thermal: offer,
        };
        let mut ledger = Ledger::default();
        volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(volume.accounting.last_seq().is_some());
        assert!(
            cache
                .update(1.2, 2, &grid, &volume, eye, -dir, "atem", 4)
                .reading
                .is_some()
        );
        assert!(cache.rays > before);
        // Tool selection invalidates current material efficiency immediately.
        let switched = cache
            .update(1.201, 2, &grid, &volume, eye, -dir, "plasmapistole", 1)
            .reading
            .unwrap();
        assert_eq!(
            switched.efficiency,
            switched
                .material
                .map(|m| volume.profile.material(m).efficiency(ToolFamily::Plasma))
        );
        assert!(switched.layers.is_empty() && switched.nearby.is_empty());
    }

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
