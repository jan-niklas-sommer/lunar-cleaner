//! E96 - immutable body-space ice deposition on a fixed technical lattice.
//!
//! The baseline is the SAME quantized column for conservation, collision and
//! render queries. It is not a cache approximation. Each old 2.5 cm reference
//! cell belongs to a Cartesian cube in planet-centred metres; the cube's
//! normalised centre supplies the coherent 3D noise. Cubes do not follow the
//! hex charts. Only the exact starter cap is special. Querying the same
//! direction across a chart edge always means the same initial column.
use super::{
    depth_store::{Baseline, Column, DepthCell, Layer, MATERIAL_COUNT, Region},
    generator::seed32,
    grid::PlanetGrid,
    patch::{CELL_M, PATCH_M, PatchKey, Rows, cell_center},
    relief::ReliefWorld,
};
use crate::{
    balancing::strata::{GeneratorVersion, MaterialId, WorldProfile, quantize_depth_mm},
    session::types::HexId,
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::Resource,
};
use fastnoise_lite::{DomainWarpType, FastNoiseLite, FractalType, NoiseType};
use std::{collections::HashMap, sync::Mutex};

/// Generator-v1 technical deposition discretization, independent of the heat
/// simulation's 2.5 cm cells and camera LOD. Five patch widths = 8m. A single
/// lattice sample controls many exact reference cells; only actual queried
/// lattice columns are generated. Do not silently change this in old saves.
pub const BASELINE_BLOCK_M: f64 = PATCH_M * 5.0;
const CACHE_COLUMNS: usize = 4096;
const TIE_M: f64 = 1.0e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Starter,
    Cube([i64; 3]),
}
fn direction(d: DVec3) -> DVec3 {
    assert!(
        d.is_finite() && d.abs().max_element() > 0.0,
        "ungültige Schichtrichtung"
    );
    (d / d.abs().max_element()).normalize()
}
fn cube(p: DVec3) -> [i64; 3] {
    // Deterministic near-boundary convention; independent chart round-trips
    // are much smaller than this metre epsilon at the supported radius.
    ((p + DVec3::splat(TIE_M)) / BASELINE_BLOCK_M)
        .floor()
        .to_array()
        .map(|x| x as i64)
}
fn cube_direction(key: [i64; 3]) -> DVec3 {
    direction(DVec3::from_array(
        key.map(|x| (x as f64 + 0.5) * BASELINE_BLOCK_M),
    ))
}
fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn noise(seed: i32, fractal: bool) -> FastNoiseLite {
    let mut n = FastNoiseLite::with_seed(seed);
    n.set_noise_type(Some(NoiseType::OpenSimplex2));
    n.set_frequency(Some(1.0));
    if fractal {
        n.set_fractal_type(Some(FractalType::FBm));
        n.set_fractal_octaves(Some(3));
        n.set_fractal_gain(Some(0.5));
        n.set_fractal_lacunarity(Some(2.0));
    }
    n
}
fn evaluate(n: &FastNoiseLite, p: DVec3) -> f64 {
    f64::from(n.get_noise_3d(p.x, p.y, p.z)).clamp(-1.0, 1.0)
}

#[derive(Default)]
struct ColumnCache {
    anchor: Option<[u64; 3]>,
    columns: HashMap<Key, Column>,
}

/// Bounded generation cache is never a saved/replicated part of the world.
/// A caller must pair the identical frozen profile with its ReliefWorld.
#[derive(Resource)]
pub struct StrataWorld {
    profile: WorldProfile,
    starter: Column,
    thickness: [FastNoiseLite; MATERIAL_COUNT],
    presence: [FastNoiseLite; MATERIAL_COUNT],
    warp: FastNoiseLite,
    cache: Mutex<ColumnCache>,
}

impl StrataWorld {
    pub fn new(profile: &WorldProfile) -> Result<Self, String> {
        profile.validate()?;
        let d = &profile.strata.verteilung;
        // The FNL domain-warp API uses an f32 amplitude. Refuse values beyond
        // the safe lattice range instead of saturating a corrupt saved profile.
        let warp_amplitude = d.warp_amplitude_m / d.warp_wellenlaenge_m;
        // Coordinates (including the displaced/deep layer) must fit its
        // signed lattice integers including the 3-octave recipe.
        let extent = profile.radius_m
            + profile.strata.relief.hoehe_max_m
            + d.max_saeule_m * MATERIAL_COUNT as f64
            + d.warp_amplitude_m;
        if !warp_amplitude.is_finite()
            || warp_amplitude > 100_000.0
            || [
                d.schicht_wellenlaenge_m,
                d.ader_wellenlaenge_m,
                d.warp_wellenlaenge_m,
            ]
            .iter()
            .any(|w| !((extent / w).is_finite() && extent / w < 1_000_000.0))
        {
            return Err(
                "eisschichten.verteilung: Koordinaten/Domain-Warp außerhalb des 3D-Rauschbereichs"
                    .into(),
            );
        }
        let starter = Column::new(
            profile
                .strata
                .start
                .iter()
                .rev()
                .map(|l| Layer {
                    material: l.material as u8,
                    depth_mm: l.depth_mm(),
                })
                .collect(),
        )
        .map_err(|e| e.to_string())?;
        let seed = profile.seed.strata();
        let thickness = std::array::from_fn(|i| {
            noise(
                seed32(
                    seed ^ 0x857f_d1c6_334a_b261 ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                ),
                true,
            )
        });
        let presence = std::array::from_fn(|i| {
            noise(
                seed32(
                    seed ^ 0xf071_9872_f143_bd37 ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                ),
                false,
            )
        });
        let mut warp = noise(seed32(seed ^ 0x7d58_b1d5_afa4_073f), false);
        warp.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2));
        warp.set_fractal_type(Some(FractalType::DomainWarpProgressive));
        warp.set_fractal_octaves(Some(2));
        warp.set_domain_warp_amp(Some(warp_amplitude as f32));
        Ok(Self {
            profile: profile.clone(),
            starter,
            thickness,
            presence,
            warp,
            cache: Mutex::new(ColumnCache::default()),
        })
    }

    fn key_at(&self, relief: &ReliefWorld, dir: DVec3) -> Key {
        if dir.distance(relief.start_direction()) * relief.radius_m() <= relief.start_radius_m() {
            Key::Starter
        } else {
            Key::Cube(cube(dir * relief.radius_m()))
        }
    }

    /// The caller can query any finite radial direction; no HexId or camera
    /// parameter exists here. Bottom to top per E94's Column contract.
    pub fn column_at(&self, relief: &ReliefWorld, dir: DVec3) -> Column {
        let dir = direction(dir);
        self.column_for_key(relief, self.key_at(relief, dir))
    }
    /// Immutable E96 column for an actual Cartesian macro region identified
    /// by the terrain tessellator. Same cached generation as cell queries.
    /// Common frozen upper bound for the derived E227 geometric shoulder;
    /// the generator, column keys and accounted integer depths are unchanged.
    pub(crate) fn max_column_depth_m(&self) -> f64 {
        self.profile.strata.verteilung.max_saeule_m
    }
    pub(crate) fn macro_column(&self, relief: &ReliefWorld, key: [i64; 3]) -> Column {
        self.column_for_key(relief, Key::Cube(key))
    }

    pub fn baseline<'a>(
        &'a self,
        grid: &'a PlanetGrid,
        relief: &'a ReliefWorld,
    ) -> StrataBaseline<'a> {
        assert_eq!(self.profile.radius_m, grid.radius());
        assert_eq!(self.profile.radius_m, relief.radius_m());
        StrataBaseline {
            world: self,
            grid,
            relief,
        }
    }

    fn column_for_key(&self, relief: &ReliefWorld, key: Key) -> Column {
        if key == Key::Starter {
            return self.starter.clone();
        }
        let anchor = relief.start_direction().to_array().map(f64::to_bits);
        let mut cache = self.cache.lock().expect("Strata cache");
        if cache.anchor != Some(anchor) {
            cache.columns.clear();
            cache.anchor = Some(anchor);
        }
        if let Some(column) = cache.columns.get(&key) {
            return column.clone();
        }
        let Key::Cube(k) = key else { unreachable!() };
        let column = self.generate(relief, cube_direction(k));
        if cache.columns.len() >= CACHE_COLUMNS {
            cache.columns.clear();
        }
        cache.columns.insert(key, column.clone());
        column
    }

    fn generate(&self, relief: &ReliefWorld, dir: DVec3) -> Column {
        let settings = &self.profile.strata;
        let distribution = &settings.verteilung;
        let weight = relief.start_weight(dir).expect("unit direction");
        if weight == 1.0 {
            return self.starter.clone();
        }
        let (ground, moisture) = relief.ground_moisture(dir).expect("unit direction");
        // Body-space metres (including radial depth), not a 2D chart or UV.
        let p = dir * ground;
        let t = p / distribution.warp_wellenlaenge_m + DVec3::new(0.318, -0.714, 0.271);
        let q = self.warp.domain_warp_3d(t.x, t.y, t.z);
        let displacement = (DVec3::new(q.0, q.1, q.2) - t) * distribution.warp_wellenlaenge_m;
        let polar = smooth(
            (dir.y.abs() - distribution.polar_start_abs_y) / (1.0 - distribution.polar_start_abs_y),
        );
        let mut natural = [0.0; MATERIAL_COUNT];
        let mut z = 0.0;
        // Oldest substrate first, younger snow at the outside. Evaluate
        // coherent gates at each actual draft layer depth; there is no per-cell
        // RNG. Rare bands are iso-surfaces of warped 3D simplex noise.
        for material in MaterialId::ALL.into_iter().rev() {
            let i = material.index();
            let m = &settings.materialien[&material];
            if m.verteilungsgewicht == 0.0 {
                continue;
            }
            let point = p + displacement + dir * (z + m.dicke_min_m * 0.5);
            let broad = point / distribution.schicht_wellenlaenge_m;
            let fine = point / distribution.ader_wellenlaenge_m;
            let broad_shape = (evaluate(&self.thickness[i], broad) * 0.5 + 0.5).clamp(0.0, 1.0);
            let mut shape = broad_shape;
            let present = match material {
                MaterialId::Snow => {
                    shape = (broad_shape + moisture) * 0.5;
                    true
                }
                MaterialId::Ice => true,
                MaterialId::Glacier => {
                    // A broad warped simplex sheet, rather than a binary
                    // Voronoi-cell plateau. Taper toward the configured minimum
                    // at its edge, including in the polar transition.
                    let coverage = m.verteilungsgewicht + polar * (1.0 - m.verteilungsgewicht);
                    let gate = evaluate(&self.presence[i], broad).abs();
                    shape *= smooth(1.0 - gate / coverage);
                    gate < coverage
                }
                _ => {
                    let v = evaluate(&self.presence[i], fine).abs();
                    shape *= smooth(1.0 - v / m.verteilungsgewicht);
                    v < m.verteilungsgewicht
                }
            };
            if present {
                let mut thickness = m.dicke_min_m + (m.dicke_max_m - m.dicke_min_m) * shape;
                if material == MaterialId::Glacier {
                    // Increase the excess thickness toward the poles, not the
                    // minimum edge thickness; a vein can still terminate gently.
                    thickness = (m.dicke_min_m
                        + (thickness - m.dicke_min_m)
                            * (1.0 + polar * (distribution.polar_dickenfaktor - 1.0)))
                        .min(m.dicke_max_m);
                }
                natural[i] = thickness;
                z += thickness;
            }
        }
        let full_shell = settings.generator_version == GeneratorVersion::FULL_RADIAL_SHELL;
        let shell = settings.generator_version == GeneratorVersion::RADIAL_SHELL || full_shell;
        if shell {
            // Reserve the ordinary ice layer, but don't crowd out seeded veins:
            // first find the ACTUAL layers that fit the depth/slot budget.
            natural[MaterialId::Ice.index()] = settings.materialien[&MaterialId::Ice].dicke_min_m;
        }
        // An intentionally sparse custom weighting must still provide a
        // reachable column even if every gated vein is absent at this point.
        if natural.iter().all(|&x| x == 0.0) {
            let m = MaterialId::ALL
                .into_iter()
                .max_by(|a, b| {
                    settings.materialien[a]
                        .verteilungsgewicht
                        .total_cmp(&settings.materialien[b].verteilungsgewicht)
                })
                .unwrap();
            natural[m.index()] = settings.materialien[&m].dicke_min_m;
        }
        let mut starter_m = [0.0; MATERIAL_COUNT];
        for l in &settings.start {
            starter_m[l.material.index()] = f64::from(l.depth_mm()) / 1000.;
        }
        let mut layers = Vec::with_capacity(MATERIAL_COUNT);
        let mut available =
            quantize_depth_mm(distribution.max_saeule_m).expect("validated max depth");
        // Prioritise accessible surface material under the configured limits.
        // Transition separately fades each layer; only the final result
        // quantizes, so splitting the LOD cannot introduce sub-mm volume.
        for material in MaterialId::ALL {
            if layers.len() >= distribution.max_schichten as usize || available == 0 {
                break;
            }
            let i = material.index();
            let m = &settings.materialien[&material];
            let meters = natural[i] * (1.0 - weight) + starter_m[i] * weight;
            let proposed = (meters * 1000.).round() as u32;
            let mm = proposed.min(available);
            // Do not create a truncated virgin sliver just because the deeper
            // candidate fails the configured cap. Starter-transition layers
            // may taper to mm resolution by design.
            let min = if weight > 0.0 {
                1
            } else {
                quantize_depth_mm(m.dicke_min_m).expect("material min")
            };
            if mm >= min {
                layers.push(Layer {
                    material: material as u8,
                    depth_mm: mm,
                });
                available -= mm;
            }
        }
        if full_shell {
            // Frozen V3: true radial envelope without sacrificing genuine
            // rare bands to draw a prettier silhouette. Keep all actually
            // budgeted natural layers, then fill any deficit with common
            // ice. A naturally thicker real deposit is NOT truncated just
            // because it exceeds the nominal shell target at a high ridge.
            let outer_offset =
                settings.relief.hoehe_min_m + settings.materialien[&MaterialId::Ice].dicke_max_m;
            let target = relief.radius_m() + outer_offset * (1. - weight) - ground;
            let target_mm = ((target * 1000.).round() as u32).min(
                quantize_depth_mm(settings.materialien[&MaterialId::Ice].dicke_max_m)
                    .expect("validated V3 ordinary cap"),
            );
            let total = layers.iter().map(|l| l.depth_mm).sum::<u32>();
            let common = layers
                .iter_mut()
                .find(|l| l.material == MaterialId::Ice as u8)
                .expect("validated V3 ordinary layer reservation");
            let max = quantize_depth_mm(settings.materialien[&MaterialId::Ice].dicke_max_m)
                .expect("validated V3 ordinary cap");
            let deficit = target_mm.saturating_sub(total);
            debug_assert!(deficit <= available && deficit <= max.saturating_sub(common.depth_mm));
            common.depth_mm += deficit
                .min(available)
                .min(max.saturating_sub(common.depth_mm));
        } else if shell {
            // Frozen V2. Valleys fill toward a spherical level above the
            // coast, ridges retain a mantle, and deeper pre-existing deposits
            // need no infill. Work on actual committed integer millimetres;
            // otherwise a vein discarded by max_schichten could leave a hole.
            let ice = &settings.materialien[&MaterialId::Ice];
            let mantle = f64::midpoint(ice.dicke_min_m, ice.dicke_max_m);
            let basin =
                settings.relief.kueste_hoehe_m + ice.dicke_max_m - (ground - relief.radius_m());
            let target_m = mantle.max(basin) * (1.0 - weight)
                + f64::from(self.starter.total_depth_mm()) / 1000. * weight;
            let target = (target_m * 1000.).round() as u32;
            let total = layers.iter().map(|l| l.depth_mm).sum::<u32>();
            if let Some(common) = layers
                .iter_mut()
                .find(|l| l.material == MaterialId::Ice as u8)
            {
                let max = quantize_depth_mm(ice.dicke_max_m).expect("validated ice cap");
                common.depth_mm += target
                    .saturating_sub(total)
                    .min(available)
                    .min(max.saturating_sub(common.depth_mm));
            }
        }
        layers.reverse();
        Column::new(layers).expect("validated bounded E96 baseline")
    }
}

/// Exact initial integration in integer cell-mm. Multiply by reference area
/// per counted cell only at the E97 accounting boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitialField {
    pub cells: u64,
    pub mm_cells: [u128; MATERIAL_COUNT],
}

pub struct StrataBaseline<'a> {
    world: &'a StrataWorld,
    grid: &'a PlanetGrid,
    relief: &'a ReliefWorld,
}
impl StrataBaseline<'_> {
    fn key_at(&self, hex: HexId, x: i32, y: i32) -> Key {
        self.world
            .key_at(self.relief, self.grid.from_local(hex, cell_center(x, y)))
    }

    /// Return a key only if the entire square of sampled cell centres is known
    /// to be inside one starter cap or one Cartesian cube without starter
    /// override. Inverse Lambert projection in metres has largest singular
    /// value 1/sqrt(1-|p|²/(4R²)); integrate the conservative bound along any
    /// segment from centre to cell. No corner-only or sampled guess.
    fn uniform_key(&self, hex: HexId, x: i32, y: i32, size: i32) -> Option<Key> {
        if size == 1 {
            return Some(self.key_at(hex, x, y));
        }
        let centre = DVec2::new(
            f64::from(x) + f64::from(size) * 0.5,
            f64::from(y) + f64::from(size) * 0.5,
        ) * CELL_M;
        let half = f64::from(size - 1) * CELL_M * 0.5;
        let delta = half * std::f64::consts::SQRT_2;
        let r = self.grid.radius();
        let q = (centre.length() + delta) / (2. * r);
        if q >= 1.0 {
            return None;
        }
        let bound = delta / (1. - q * q).sqrt() + TIE_M * 2.0;
        let dir = self.grid.from_local(hex, centre);
        let chord = dir.distance(self.relief.start_direction()) * r;
        let start_r = self.relief.start_radius_m();
        if chord + bound < start_r {
            return Some(Key::Starter);
        }
        if chord - bound <= start_r {
            return None;
        }
        let p = dir * r;
        let lo = cube(p - DVec3::splat(bound));
        let hi = cube(p + DVec3::splat(bound));
        (lo == hi).then_some(Key::Cube(lo))
    }

    /// Lazy exact denominator; no need to build the full planetary mask or
    /// visit 80 billion cells at startup. Count clipped spans in a hierarchy
    /// larger than E94 patches, and evaluate each queried key only once here.
    pub fn initial_field(&self, hex: HexId) -> InitialField {
        let rows = Rows::of_hex(self.grid, hex);
        let mut result = InitialField::default();
        let mut memo = HashMap::<Key, [u64; MATERIAL_COUNT]>::new();
        let Some(x0) = rows.spans.iter().filter(|(a, b)| a < b).map(|p| p.0).min() else {
            return result;
        };
        let x1 = rows.spans.iter().map(|p| p.1).max().unwrap_or(x0);
        let y0 = rows.y0;
        let y1 = rows.end();
        let size = (x1 - x0)
            .max(y1 - y0)
            .max(1)
            .unsigned_abs()
            .next_power_of_two() as i32;
        self.integrate(hex, &rows, x0, y0, size, &mut memo, &mut result);
        assert_eq!(
            result.cells,
            rows.cells(),
            "exact baseline clipped cell coverage"
        );
        result
    }

    fn integrate(
        &self,
        hex: HexId,
        rows: &Rows,
        x: i32,
        y: i32,
        size: i32,
        memo: &mut HashMap<Key, [u64; MATERIAL_COUNT]>,
        out: &mut InitialField,
    ) {
        let mut cells = 0u64;
        for yy in y.max(rows.y0)..(y + size).min(rows.end()) {
            let (a, b) = rows.span(yy);
            cells += (b.min(x + size) - a.max(x)).max(0) as u64;
        }
        if cells == 0 {
            return;
        }
        if let Some(key) = self.uniform_key(hex, x, y, size) {
            let totals = memo.entry(key).or_insert_with(|| {
                self.world
                    .column_for_key(self.relief, key)
                    .material_mm(DepthCell::UNCHANGED)
            });
            out.cells += cells;
            for (dst, &mm) in out.mm_cells.iter_mut().zip(totals.iter()) {
                *dst += u128::from(cells) * u128::from(mm);
            }
            return;
        }
        debug_assert!(size > 1);
        let h = size / 2;
        for (dx, dy) in [(0, 0), (h, 0), (0, h), (h, h)] {
            self.integrate(hex, rows, x + dx, y + dy, h, memo, out);
        }
    }
}

impl Baseline for StrataBaseline<'_> {
    fn initial_field_totals(&self, hex: HexId) -> Option<(u64, [u128; MATERIAL_COUNT])> {
        let field = self.initial_field(hex);
        Some((field.cells, field.mm_cells))
    }
    fn column(&self, key: PatchKey, x: u8, y: u8) -> Column {
        let region = Region { x, y, size: 1 };
        let (gx, gy) = region.global_xy(key);
        self.world
            .column_for_key(self.relief, self.key_at(key.hex, gx, gy))
    }
    fn uniform(&self, key: PatchKey, region: Region) -> Option<Column> {
        let (gx, gy) = region.global_xy(key);
        self.uniform_key(key.hex, gx, gy, i32::from(region.size))
            .map(|k| self.world.column_for_key(self.relief, k))
    }
}

#[cfg(test)]
mod tests {
    use super::super::depth_store::DepthStore;
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
    };
    use std::{io::Write, path::PathBuf, time::Instant};

    fn fixture(seed: u64, tiny: bool) -> (PlanetGrid, HomeBase, ReliefWorld, StrataWorld) {
        let (mut b, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml"))
                .expect("bundled settings");
        let mut settings = settings.expect("volume settings");
        if tiny {
            b.welt.radius_m = 12.0;
            b.welt.hex_ziel_m2 = 100.0;
            settings.relief.start_korridor_radius_m = 1.0;
            settings.relief.start_uebergang_m = 2.0;
        }
        let profile = settings.freeze(WorldSeed(seed), &b.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &b.homebase);
        let relief = ReliefWorld::new(&profile, &grid, &home).unwrap();
        let strata = StrataWorld::new(&profile).unwrap();
        (grid, home, relief, strata)
    }

    #[test]
    fn exact_starter_reachable_and_cap_is_body_space() {
        let (grid, home, relief, strata) = fixture(42, false);
        for p in [
            home.anchor,
            home.point(DVec3::new(0.0, 0.0, home.ramp_front_z())),
            home.point(DVec3::new(2.0, 0.0, 2.0)),
        ] {
            let column = strata.column_at(&relief, p);
            assert_eq!(column, strata.starter);
            assert_eq!(
                column
                    .layers()
                    .iter()
                    .map(|l| l.material)
                    .collect::<Vec<_>>(),
                vec![1, 0]
            );
            assert_eq!(column.total_depth_mm(), 60);
            assert_eq!(
                relief.ground_radius(p).unwrap() + f64::from(column.total_depth_mm()) / 1000.,
                grid.radius()
            );
        }
    }

    fn v3_profile(p: &WorldProfile, transition: f64) -> WorldProfile {
        let mut p = p.clone();
        p.strata.generator_version = GeneratorVersion::FULL_RADIAL_SHELL;
        p.strata
            .materialien
            .get_mut(&MaterialId::Ice)
            .unwrap()
            .dicke_max_m = 34.;
        p.strata.verteilung.max_saeule_m = 34.;
        p.strata.relief.start_uebergang_m = transition;
        p.validate().unwrap();
        p
    }

    #[test]
    fn e227_v3_round_envelope_preserves_real_deep_deposits_and_ramp() {
        use super::super::volume_round::VolumeRound;
        for seed in [42, 43, 44] {
            let (g, home, _, base) = fixture(seed, false);
            let mut p1 = base.profile.clone();
            p1.strata.generator_version = GeneratorVersion::DEPOSITION;
            p1.strata
                .materialien
                .get_mut(&MaterialId::Ice)
                .unwrap()
                .dicke_max_m = 1.6;
            p1.strata.verteilung.max_saeule_m = 24.;
            p1.strata.relief.start_uebergang_m = 60.;
            let mut p2 = p1.clone();
            p2.strata.generator_version = GeneratorVersion::RADIAL_SHELL;
            p2.strata
                .materialien
                .get_mut(&MaterialId::Ice)
                .unwrap()
                .dicke_max_m = 6.;
            let p3 = v3_profile(&p1, 240.);
            let worlds =
                [p1.clone(), p2, p3.clone()].map(|p| VolumeRound::new(p, &g, &home).unwrap());
            let mut radial: [Vec<f64>; 3] = Default::default();
            let mut thickness: [Vec<f64>; 3] = Default::default();
            let mut materials = [[0u64; MATERIAL_COUNT]; 3];
            let mut outside = 0usize;
            let tick = Instant::now();
            let mut preserved = 0u64;
            for i in 0..4096 {
                let y = 1. - 2. * (f64::from(i) + 0.5) / 4096.;
                let a = f64::from(i) * 2.399963229728653;
                let xz = (1. - y * y).sqrt();
                let d = DVec3::new(xz * a.cos(), y, xz * a.sin());
                // Safety margin also excludes a neighbouring 8m cube's
                // centre touching the deliberate start transition.
                if d.distance(home.anchor) * g.radius()
                    < home.spec.deck_length_m.max(40.) + 240. + 16.
                {
                    continue;
                }
                outside += 1;
                let mut deposits = [[0u64; MATERIAL_COUNT]; 3];
                for (i, w) in worlds.iter().enumerate() {
                    let bed = w.relief.ground_radius(d).unwrap();
                    let outer = w.outer_radius(&g, d).unwrap();
                    radial[i].push(outer - g.radius());
                    thickness[i].push(outer - bed);
                    let baseline = w.strata.baseline(&g, &w.relief);
                    let col = w.excavation.sample_at(&g, &baseline, d).unwrap();
                    deposits[i] = col.baseline.material_mm(col.cell);
                    for (dst, m) in materials[i].iter_mut().zip(deposits[i]) {
                        *dst += m;
                    }
                    if i == 2 {
                        assert!(outer - bed >= 11.999, "real V3 mantle at natural direction");
                        assert!(outer - bed <= 34.001);
                        let old = worlds[0].relief.ground_radius(d).unwrap();
                        assert!(
                            (old - bed).abs() < 1e-8,
                            "bed shifted outside deliberate starter transition"
                        );
                    }
                }
                // V3 only increases common mantle and never removes already
                // represented deeper rare layers to force an ideal sphere.
                for mat in MaterialId::ALL.into_iter().skip(2) {
                    assert!(
                        deposits[2][mat.index()] >= deposits[1][mat.index()],
                        "seed {seed}: lost deeper material {mat:?}"
                    );
                    preserved += deposits[2][mat.index()];
                }
            }
            assert!(outside >= 4060 && preserved > 0);
            let mut spans = [0.; 3];
            for v in 0..3 {
                radial[v].sort_by(f64::total_cmp);
                thickness[v].sort_by(f64::total_cmp);
                let n = outside - 1;
                let r = [0, n * 5 / 100, n / 2, n * 95 / 100, n].map(|i| radial[v][i]);
                let t = [0, n / 10, n / 2, n * 9 / 10, n].map(|i| thickness[v][i]);
                spans[v] = r[3] - r[1];
                let mean = materials[v].iter().sum::<u64>() as f64 / (1000. * outside as f64);
                println!(
                    "E227 V3 envelope seed={seed} version={} samples={outside} outer_min/p05/med/p95/max={r:?} thickness_min/p10/med/p90/max={t:?} mean_m={mean:.6} inventory_mm={:?}",
                    v + 1,
                    materials[v]
                );
            }
            assert!(
                spans[2] < spans[1] * 0.5,
                "radial envelope must improve, spans {spans:?}"
            );
            // Real center and ramp-anchor contact, not a graphics plane.
            for d in [
                home.anchor,
                home.point(DVec3::new(0., 0., home.ramp_front_z())),
            ] {
                let s = worlds[2].sample(&g, d).unwrap();
                assert!((s.outer_radius_m - g.radius()).abs() < 1e-8);
                assert!((s.remaining_m - 0.06).abs() < 1e-8);
            }
            let mut steps = [[0f64; 3]; 3];
            // Actual 1m travel sampling across eight azimuths. Separately
            // report immediate cap, ramp and fully natural macro steps.
            let tangent = home.anchor.any_orthonormal_vector();
            let side = home.anchor.cross(tangent);
            for k in 0..8 {
                let a = f64::from(k) * std::f64::consts::TAU / 8.;
                let t = tangent * a.cos() + side * a.sin();
                let mut prev = [g.radius(); 3];
                for m in 1..=600 {
                    let rad = f64::from(m) / g.radius();
                    let d = home.anchor * rad.cos() + t * rad.sin();
                    for (v, w) in worlds.iter().enumerate() {
                        let r = w.outer_radius(&g, d).unwrap();
                        let group = if m <= 50 {
                            0
                        } else if m <= 300 {
                            1
                        } else {
                            2
                        };
                        steps[v][group] = steps[v][group].max((r - prev[v]).abs());
                        prev[v] = r;
                    }
                }
            }
            assert!(
                steps[2][0] < 0.35,
                "giant lip immediately outside starter {:?}",
                steps[2]
            );
            println!(
                "E227 V3 steps seed={seed} max adjacent 1m [cap+10m/ramp/natural] V1/V2/V3={steps:?}; bounded sample_ms={:.2}",
                tick.elapsed().as_secs_f64() * 1000.
            );
        }
    }

    #[test]
    fn e227_v3_coverage_of_actual_frozen_e107_assets() {
        use super::super::{
            biomes::NatureManifest,
            coast::water_sample,
            regrowth::{
                CandidateId, ExclusionZones, GrowthKind, Habitat, RegrowthEvaluator,
                RegrowthSampler,
            },
            volume_round::VolumeRound,
        };
        use std::collections::BTreeSet;
        let manifest =
            NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        for seed in [42, 43, 44] {
            let (g, home, _, base) = fixture(seed, false);
            let mut p2 = base.profile.clone();
            p2.strata.generator_version = GeneratorVersion::RADIAL_SHELL;
            p2.strata
                .materialien
                .get_mut(&MaterialId::Ice)
                .unwrap()
                .dicke_max_m = 6.;
            p2.strata.relief.start_uebergang_m = 60.;
            let p3 = v3_profile(&p2, 240.);
            let old = VolumeRound::new(p2, &g, &home).unwrap();
            let new = VolumeRound::new(p3.clone(), &g, &home).unwrap();
            let sampler =
                RegrowthSampler::new(p3.seed.decoration(), g.radius(), p3.strata.bewuchs.clone())
                    .unwrap();
            let ev = RegrowthEvaluator::new(&g, &new, Some(&home), &sampler);
            let old_ev = RegrowthEvaluator::new(&g, &old, Some(&home), &sampler);
            let zones = ExclusionZones::default();
            let mut fields = BTreeSet::new();
            // Distributed reference fields plus the highest actual sampled
            // relief locations, not just flat successful tree sites.
            let mut high = Vec::new();
            for i in 0..4096 {
                let y = 1. - 2. * (f64::from(i) + 0.5) / 4096.;
                let a = f64::from(i) * 2.399963229728653;
                let xz = (1. - y * y).sqrt();
                let d = DVec3::new(xz * a.cos(), y, xz * a.sin());
                if i % 137 == 0 {
                    fields.insert(g.hex_at(d));
                }
                high.push((new.relief.ground_radius(d).unwrap(), g.hex_at(d)));
            }
            high.sort_by(|a, b| b.0.total_cmp(&a.0));
            fields.extend(high.iter().take(24).map(|p| p.1));
            if seed == 42 {
                fields.insert(HexId(852));
            }
            let mut studied = 0usize;
            let mut covered = [0usize; 2];
            let mut tall = 0;
            let mut covered_tall = [0usize; 2];
            let mut worst = [f64::INFINITY; 2];
            let mut tallest = 0f64;
            let mut highest_bed = f64::NEG_INFINITY;
            let mut known = false;
            for hex in fields {
                let mut selected = Vec::new();
                for c in sampler.candidates(&g, hex).unwrap() {
                    let witness = seed == 42
                        && c.id
                            == (CandidateId {
                                face: 4,
                                x: 668,
                                y: 1157,
                            });
                    let chord = c.direction.distance(home.anchor) * g.radius();
                    // The independently proven E104/E107 pine is located
                    // in the expanded V3 starter transition. Resolve its
                    // actual ORIGINAL habitat and footprint separately;
                    // never let the generic natural-region filter hide it.
                    let original_witness = if witness {
                        let os = old.relief.sample(c.direction).unwrap();
                        let ow = old.biome.weights(&os);
                        let oh = old.biome.habitat(&ow);
                        let ob = ow.choose(c.selector);
                        let om = |k| manifest.variant(k, ob, c.selector);
                        let oi = Habitat {
                            weights: oh.kinds,
                            density: oh.density,
                            clear_radius_m: std::array::from_fn(|i| om(i).footprint_radius_m),
                            heights_m: std::array::from_fn(|i| om(i).height_m),
                        };
                        let original = old_ev
                            .review_site(c, oi, &zones)
                            .unwrap()
                            .expect("native E104 actual original site");
                        let asset = om(original.kind.index());
                        assert_eq!(asset.key, "pine_b");
                        let reference =
                            DVec3::new(3.1430826701811037, 1187.2157551954408, 1613.6731864190438);
                        assert!(
                            original.ground_pos.distance(reference) < 1e-5,
                            "actual original E104 ground anchor changed: {:?}",
                            original.ground_pos
                        );
                        let radius = original
                            .model_height_m
                            .hypot(asset.footprint_radius_m * original.scale);
                        Some((original, radius))
                    } else {
                        None
                    };
                    let s = new.relief.sample(c.direction).unwrap();
                    let weights = new.biome.weights(&s);
                    let habitat = new.biome.habitat(&weights);
                    let biome = weights.choose(c.selector);
                    let model = |k| manifest.variant(k, biome, c.selector);
                    let info = Habitat {
                        weights: habitat.kinds,
                        density: habitat.density,
                        clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
                        heights_m: std::array::from_fn(|i| model(i).height_m),
                    };
                    let Some(site) = ev.review_site(c, info, &zones).unwrap() else {
                        assert!(
                            !witness,
                            "actual V3 native candidate no longer eligible, chord={chord:.3}"
                        );
                        continue;
                    };
                    if !site.kind.upright() {
                        assert!(
                            !witness,
                            "actual V3 native candidate changed kind, chord={chord:.3}"
                        );
                        continue;
                    }
                    // Match E107's actual terrestrial eligibility check.
                    let mut surface = new.sample(&g, c.direction).unwrap();
                    surface.outer_radius_m = surface.ground_radius_m;
                    surface.remaining_m = 0.;
                    surface.removed_m = 0.;
                    surface.material = None;
                    if water_sample(
                        &new.profile,
                        new.relief.start_direction(),
                        c.direction,
                        &surface,
                    )
                    .is_some()
                    {
                        continue;
                    }
                    let asset = model(site.kind.index());
                    let radius = site
                        .model_height_m
                        .hypot(asset.footprint_radius_m * site.scale);
                    // The deliberate base/ramp opening is not a frozen
                    // nature region. Exclude only the actual transition
                    // plus complete model envelope and macro margin.
                    let in_transition = chord < new.relief.start_radius_m() + 240. + radius + 16.;
                    if in_transition && !witness {
                        continue;
                    }
                    let (old_site, old_radius) = if let Some(original) = original_witness {
                        original
                    } else {
                        (
                            old_ev
                                .review_site(c, info, &zones)
                                .unwrap()
                                .expect("same unchanged eligible bed"),
                            radius,
                        )
                    };
                    assert_eq!(site.kind, old_site.kind);
                    assert_eq!(site.scale.to_bits(), old_site.scale.to_bits());
                    assert_eq!(site.yaw_rad.to_bits(), old_site.yaw_rad.to_bits());
                    if !in_transition {
                        assert!(
                            site.ground_pos.distance(old_site.ground_pos) < 1e-8
                                && site.normal.distance(old_site.normal) < 1e-8
                        );
                    } else {
                        println!(
                            "E227 V3 ORIGINAL native candidate chord_m={chord:.3} old_ground={:?} actual_v3_ground={:?} old_radius={old_radius:.5} v3_radius={radius:.5}, original and new non-migrated starter transition",
                            old_site.ground_pos, site.ground_pos
                        );
                    }
                    selected.push((
                        site.ground_pos.length() + radius,
                        radius,
                        c,
                        site,
                        witness,
                        asset.key.clone(),
                        old_site.ground_pos.length() + old_radius,
                        old_radius,
                        in_transition,
                    ));
                }
                // Conservative high/top-envelope sample: keep the largest
                // three radial bounds per selected actual field, and the
                // already natively witnessed seed42 pine irrespective of size.
                selected.sort_by(|a, b| b.0.total_cmp(&a.0));
                for (
                    i,
                    (upper, radius, c, site, witness, key, old_upper, old_radius, in_transition),
                ) in selected.into_iter().enumerate()
                {
                    if i >= 3 && !witness {
                        continue;
                    }
                    if !in_transition {
                        studied += 1;
                        tallest = tallest.max(site.model_height_m);
                        highest_bed = highest_bed.max(site.ground_pos.length() - g.radius());
                    }
                    if witness {
                        known = true;
                        assert_eq!(key, "pine_b");
                    }
                    // Entire scaled model fits a conservative sphere at
                    // the physical anchor (height and footprint hypotenuse).
                    // Probe the angular projection of that sphere, not
                    // simply remaining thickness at its root.
                    let x = c.direction.any_orthonormal_vector();
                    let y = c.direction.cross(x);
                    let mut clearance = [f64::INFINITY; 2];
                    for (v, (w, r, bound)) in [(&old, old_radius, old_upper), (&new, radius, upper)]
                        .into_iter()
                        .enumerate()
                    {
                        let angle = (r / (bound - r)).asin() + CELL_M / g.radius();
                        for ri in 0..=4 {
                            let rad = angle * f64::from(ri) / 4.;
                            let sectors = if ri == 0 { 1 } else { 16 };
                            for k in 0..sectors {
                                let a = f64::from(k) * std::f64::consts::TAU / f64::from(sectors);
                                let d = c.direction * rad.cos()
                                    + (x * a.cos() + y * a.sin()) * rad.sin();
                                clearance[v] =
                                    clearance[v].min(w.outer_radius(&g, d).unwrap() - bound);
                            }
                        }
                    }
                    if witness {
                        println!(
                            "E227 V3 canonical E104 witness actual candidate {:?} key={key} in_transition={in_transition} conservative model_hull V2/V3={clearance:?}",
                            c.id
                        );
                    }
                    let is_tall = site.kind == GrowthKind::Tree && site.model_height_m >= 5.;
                    if !in_transition {
                        tall += usize::from(is_tall);
                        for v in 0..2 {
                            covered[v] += usize::from(clearance[v] > 0.);
                            if is_tall {
                                covered_tall[v] += usize::from(clearance[v] > 0.);
                            }
                            worst[v] = worst[v].min(clearance[v]);
                        }
                    }
                    assert!(
                        clearance[1] > 0.,
                        "V3 exposed sampled real asset {key} {:?}: {clearance:?}",
                        c.id
                    );
                }
            }
            assert!(
                studied > 30 && tall > 0,
                "seed {seed}: insufficient real nature samples"
            );
            if seed == 42 {
                assert!(known, "previous E107 native pine witness");
            }
            println!(
                "E227 V3 real nature seed={seed} selected={studied} tall={tall} covered V2/V3={covered:?} tall_covered={covered_tall:?} worst_margin_m={worst:?} tallest_m={tallest:.4} highest_bed_m={highest_bed:.4} known_pine={known}"
            );
        }
    }

    #[test]
    fn e227_v3_exact_field_integral_and_invalid_shell_profile() {
        let (g, _, relief, base) = fixture(9, true);
        let mut invalid = base.profile.clone();
        invalid.strata.generator_version = GeneratorVersion::FULL_RADIAL_SHELL;
        assert!(invalid.validate().unwrap_err().contains("dicke_max_m"));
        let p = v3_profile(&base.profile, 2.);
        check_exact_field(&g, &relief, &StrataWorld::new(&p).unwrap());
    }

    #[test]
    fn e227_shell_cannot_count_discarded_veins_as_cover() {
        let (_, _, relief, base) = fixture(43, false);
        let mut p = base.profile.clone();
        p.strata.generator_version = GeneratorVersion::RADIAL_SHELL;
        p.strata
            .materialien
            .get_mut(&MaterialId::Ice)
            .unwrap()
            .dicke_max_m = 6.0;
        // Two accessible surface layers only. Put the custom profile's deep
        // demonstration stack inside that budget too; no invalid fixture.
        p.strata.verteilung.max_schichten = 2;
        p.strata
            .tiefgletscher
            .retain(|l| matches!(l.material, MaterialId::Snow | MaterialId::Glacier));
        let shell = StrataWorld::new(&p).unwrap();
        for dir in [
            DVec3::X,
            DVec3::NEG_X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::Z,
            DVec3::NEG_Z,
        ] {
            if relief.start_weight(dir).unwrap() > 0.0 {
                continue;
            }
            let c = shell.column_at(&relief, dir);
            assert!(c.layers().len() <= 2 && c.total_depth_mm() >= 3020);
            assert_eq!(c.layers().last().unwrap().material, MaterialId::Snow as u8);
        }
        let removed = p
            .strata
            .materialien
            .get_mut(&MaterialId::Ice)
            .unwrap()
            .verteilungsgewicht;
        p.strata
            .materialien
            .get_mut(&MaterialId::Ice)
            .unwrap()
            .verteilungsgewicht = 0.0;
        p.strata
            .materialien
            .get_mut(&MaterialId::Snow)
            .unwrap()
            .verteilungsgewicht += removed;
        assert!(
            p.validate()
                .unwrap_err()
                .contains("eisschichten.materialien.eis.verteilungsgewicht")
        );
    }

    #[test]
    fn e227_shell_seed_envelope_manifest_coverage_and_material_volume() {
        use crate::planet::biomes::NatureManifest;
        let manifest =
            NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        for seed in [42, 43, 44] {
            let (g, home, r1, current) = fixture(seed, false);
            let mut profile = current.profile.clone();
            // The comparison remains V1 even if a future new-game profile
            // selects V2 by default; neither test migrates the V4 fixture.
            profile.strata.generator_version = GeneratorVersion::DEPOSITION;
            profile
                .strata
                .materialien
                .get_mut(&MaterialId::Ice)
                .unwrap()
                .dicke_max_m = 1.6;
            let base = StrataWorld::new(&profile).unwrap();
            profile.strata.generator_version = GeneratorVersion::RADIAL_SHELL;
            profile
                .strata
                .materialien
                .get_mut(&MaterialId::Ice)
                .unwrap()
                .dicke_max_m = 6.0;
            let r2 = ReliefWorld::new(&profile, &g, &home).unwrap();
            let shell = StrataWorld::new(&profile).unwrap();
            // The profile alone defines the same mass for a second peer.
            let wire = postcard::to_stdvec(&profile).unwrap();
            let remote: WorldProfile = postcard::from_bytes(&wire).unwrap();
            let remote = StrataWorld::new(&remote).unwrap();
            let scale = profile.strata.bewuchs.skala_max;
            let heights = ["basalt_spire", "pine_sapling", "pine_b"]
                .map(|k| manifest.by_key(k).unwrap().height_m * scale);
            let mut counts = [[0usize; 3]; 2];
            let mut sums = [[0u64; MATERIAL_COUNT]; 2];
            let mut envelopes: [Vec<f64>; 2] = Default::default();
            let mut thickness: [Vec<u32>; 2] = Default::default();
            for i in 0..4096 {
                let y = 1.0 - 2. * (f64::from(i) + 0.5) / 4096.;
                let a = f64::from(i) * 2.399963229728653;
                let xz = (1. - y * y).sqrt();
                let dir = DVec3::new(xz * a.cos(), y, xz * a.sin());
                let bed = r1.ground_radius(dir).unwrap();
                assert_eq!(bed.to_bits(), r2.ground_radius(dir).unwrap().to_bits());
                let c = shell.column_at(&r2, dir);
                assert_eq!(c, remote.column_at(&r2, dir));
                // Test the *natural macro sampling point* outside the ramp
                // transition. The V2 target is rounded after the material slot/depth budget.
                if r2
                    .start_weight(cube_direction(cube(dir * g.radius())))
                    .unwrap()
                    == 0.0
                {
                    assert!(c.total_depth_mm() >= 3020, "seed {seed}: {c:?}");
                }
                for (v, column) in [base.column_at(&r1, dir), c].iter().enumerate() {
                    let mm = column.total_depth_mm();
                    assert!(mm > 0 && mm <= 24000);
                    let depth = f64::from(mm) / 1000.;
                    let layers = column.material_mm(DepthCell::UNCHANGED);
                    assert_eq!(layers.iter().sum::<u64>(), u64::from(mm));
                    for (dst, m) in sums[v].iter_mut().zip(layers) {
                        *dst += m;
                    }
                    for (n, h) in counts[v].iter_mut().zip(heights) {
                        *n += usize::from(depth >= h);
                    }
                    thickness[v].push(mm);
                    envelopes[v].push(bed + depth - g.radius());
                }
            }
            // No height-only coverage claim for an actual placed tree:
            // those positions/lean/canopy margins belong to E107/E227 nature.
            assert!(counts[1][0] > counts[0][0]);
            assert!(counts[1][1] > counts[0][1]);
            for v in 0..2 {
                thickness[v].sort_unstable();
                envelopes[v].sort_by(f64::total_cmp);
                let m: u64 = sums[v].iter().sum();
                println!(
                    "E227 seed={seed} v={} thickness_mm[min/p10/median/p90/max]={:?} top_offset_m[p05/p95]={:?} mean_m={:.4} coverage_of_4096[rock/sapling/pine]={:?} material_mm={:?}",
                    v + 1,
                    [0, 409, 2048, 3686, 4095].map(|i| thickness[v][i]),
                    [204, 3891].map(|i| envelopes[v][i]),
                    m as f64 / 4_096_000.,
                    counts[v],
                    sums[v]
                );
            }
            // Exact home geometry and identical snow/ordinary-ice tariff at
            // the start. No price, time or radius assumptions in this check.
            for d in [
                home.anchor,
                home.point(DVec3::new(0., 0., home.ramp_front_z())),
            ] {
                assert_eq!(base.column_at(&r1, d), shell.column_at(&r2, d));
                assert_eq!(shell.column_at(&r2, d).total_depth_mm(), 60);
                assert_eq!(r2.ground_radius(d).unwrap() + 0.06, g.radius());
            }
        }
    }

    #[test]
    fn conservative_uniform_regions_match_every_cell_and_chart_edges() {
        let (g, _, relief, w) = fixture(42, false);
        let baseline = w.baseline(&g, &relief);
        let mut uniform = 0;
        let mut split = 0;
        for hex in [
            HexId(0),
            HexId(11),
            HexId(20),
            HexId(761),
            g.hex_at(relief.start_direction()),
        ] {
            for px in -3..=3 {
                for py in -2..=2 {
                    let k = PatchKey { hex, x: px, y: py };
                    if let Some(c) = baseline.uniform(k, Region::ROOT) {
                        uniform += 1;
                        for x in 0..64 {
                            for y in 0..64 {
                                assert_eq!(baseline.column(k, x, y), c);
                            }
                        }
                    } else {
                        split += 1;
                    }
                }
            }
        }
        assert!(uniform > 0 && split > 0);
        // All 14,520 edges, 72,600 independent two-chart reconstructions on
        // normal 2 km grid, including all pentagons.
        let mut samples = 0;
        for h in g.ids() {
            for (i, &n) in g.neighbors(h).iter().enumerate() {
                if h >= n {
                    continue;
                }
                let a = g.corners(h)[i];
                let b = g.corners(h)[(i + 1) % g.corners(h).len()];
                for t in 0..=4 {
                    let d = (a + (b - a) * f64::from(t) / 4.0).normalize();
                    let da = g.from_local(h, g.to_local(h, d));
                    let db = g.from_local(n, g.to_local(n, d));
                    assert_eq!(
                        w.column_at(&relief, da),
                        w.column_at(&relief, db),
                        "hex seam at {h:?}/{n:?}"
                    );
                    samples += 1;
                }
            }
        }
        println!(
            "E96 verified {uniform} all-cell uniform proofs, {split} split regions, {samples} chart-edge queries"
        );
    }

    #[test]
    fn field_integration_equals_actual_clipped_cells_and_depth_store() {
        let (g, _, relief, w) = fixture(9, true);
        check_exact_field(&g, &relief, &w);
    }

    #[test]
    fn e227_shell_exact_field_integral_matches_every_cell_and_store() {
        let (g, _, relief, base) = fixture(9, true);
        let mut p = base.profile.clone();
        p.strata.generator_version = GeneratorVersion::RADIAL_SHELL;
        p.strata
            .materialien
            .get_mut(&MaterialId::Ice)
            .unwrap()
            .dicke_max_m = 6.0;
        check_exact_field(&g, &relief, &StrataWorld::new(&p).unwrap());
    }

    fn check_exact_field(g: &PlanetGrid, relief: &ReliefWorld, w: &StrataWorld) {
        let baseline = w.baseline(g, relief);
        let h = HexId(0);
        let rows = Rows::of_hex(g, h);
        let start = Instant::now();
        let field = baseline.initial_field(h);
        let elapsed = start.elapsed();
        let mut explicit = InitialField::default();
        for (y, &(a, b)) in (rows.y0..).zip(&rows.spans) {
            for x in a..b {
                let col = w.column_at(relief, g.from_local(h, cell_center(x, y)));
                explicit.cells += 1;
                for (i, n) in col
                    .material_mm(DepthCell::UNCHANGED)
                    .into_iter()
                    .enumerate()
                {
                    explicit.mm_cells[i] += u128::from(n);
                }
            }
        }
        assert_eq!(field, explicit);
        let mut measured = InitialField::default();
        let store = DepthStore::new();
        rows.for_each_patch(None, |x, y, mask| {
            let count = store
                .measure_mask(PatchKey { hex: h, x, y }, mask, &baseline)
                .unwrap();
            measured.cells += u64::from(count.cells);
            for (i, n) in count.initial_mm_cells.into_iter().enumerate() {
                measured.mm_cells[i] += n;
            }
        });
        assert_eq!(field, measured);
        println!(
            "E96/E227 v{} exact tiny field {} cells {:?}, integration {:.3}ms",
            w.profile.strata.generator_version.0,
            field.cells,
            field.mm_cells,
            elapsed.as_secs_f64() * 1000.
        );
    }

    #[test]
    fn seeded_polar_glaciers_and_rare_veins_with_optional_review_export() {
        let out = std::env::var_os("EISPLANET_E96_REVIEW_DIR").map(PathBuf::from);
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
        }
        let mut summed = [0u128; MATERIAL_COUNT];
        for seed in [42, 43, 44] {
            let (g, _, relief, w) = fixture(seed, false);
            let fresh = StrataWorld::new(&w.profile).unwrap();
            let baseline = w.baseline(&g, &relief);
            let mut presence = [0u64; MATERIAL_COUNT];
            let mut amounts = [0u128; MATERIAL_COUNT];
            let (mut pole_mm, mut pole_count, mut equator_mm, mut equator_count) =
                (0u64, 0u64, 0u64, 0u64);
            // Equal-area direction set, report sample statistics, not exact
            // planet-wide mass. Exact accounting uses initial_field.
            for i in 0..4096 {
                let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / 4096.;
                let a = f64::from(i) * 2.399963229728653;
                let r = (1. - y * y).sqrt();
                let dir = DVec3::new(r * a.cos(), y, r * a.sin());
                let c = w.column_at(&relief, dir);
                assert!(
                    c.total_depth_mm() > 0
                        && c.total_depth_mm()
                            <= quantize_depth_mm(w.profile.strata.verteilung.max_saeule_m).unwrap()
                );
                assert!(c.layers().len() <= usize::from(w.profile.strata.verteilung.max_schichten));
                assert!(c.layers().windows(2).all(|p| p[0].material > p[1].material));
                if i % 101 == 0 {
                    assert_eq!(c, fresh.column_at(&relief, dir));
                }
                let m = c.material_mm(DepthCell::UNCHANGED);
                for (j, &mm) in m.iter().enumerate() {
                    presence[j] += u64::from(mm > 0);
                    amounts[j] += u128::from(mm);
                    summed[j] += u128::from(mm);
                }
                if y.abs() > 0.9 {
                    pole_mm += m[MaterialId::Glacier.index()];
                    pole_count += 1;
                }
                if y.abs() < 0.3 {
                    equator_mm += m[MaterialId::Glacier.index()];
                    equator_count += 1;
                }
            }
            let polar = pole_mm as f64 / pole_count as f64;
            let equator = equator_mm as f64 / equator_count as f64;
            assert!(polar > equator, "polar glacier is thicker seed {seed}");
            println!(
                "E96 seed={seed} 4096-sample presence={presence:?} material_mm={amounts:?} mean_glacier_mm polar={polar:.1} equatorial={equator:.1}"
            );
            if let Some(dir) = &out {
                let path = dir.join(format!("seed-{seed}-section.tsv"));
                let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
                writeln!(file,"distance_m\thex\tground_m\tsnow_mm\tice_mm\tglacier_mm\tblue_mm\tblack_mm\tcrystal_mm\tancient_mm\talien_mm").unwrap();
                // Fixed absolute camera path, starts in the actual home cap,
                // passes over natural fields; independent of hex and LOD.
                let origin = relief.start_direction();
                let tangent = origin.any_orthonormal_vector();
                for m in 0..=800 {
                    let a = f64::from(m) / g.radius();
                    let d = origin * a.cos() + tangent * a.sin();
                    let col = w.column_at(&relief, d);
                    let h = relief.ground_radius(d).unwrap() - g.radius();
                    let amounts = col.material_mm(DepthCell::UNCHANGED);
                    writeln!(
                        file,
                        "{m}\t{}\t{h:.6}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        g.hex_at(d).0,
                        amounts[0],
                        amounts[1],
                        amounts[2],
                        amounts[3],
                        amounts[4],
                        amounts[5],
                        amounts[6],
                        amounts[7]
                    )
                    .unwrap();
                }
                // Lazy exact field denominator benchmark on actual 2 km grid.
                let start = Instant::now();
                let h = if seed == 42 {
                    g.hex_at(origin)
                } else {
                    HexId(20)
                };
                let field = baseline.initial_field(h);
                println!(
                    "E96 normal denominator seed={seed} hex={} cells={} mass_mm_cells={:?} elapsed={:.3}ms",
                    h.0,
                    field.cells,
                    field.mm_cells,
                    start.elapsed().as_secs_f64() * 1000.
                );
                assert_eq!(field.cells, Rows::of_hex(&g, h).cells());
            }
        }
        assert!(
            summed.iter().all(|&n| n > 0),
            "all eight materials appear across actual seeds: {summed:?}"
        );
    }
}
