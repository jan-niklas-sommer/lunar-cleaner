//! E290: immutable, body-space climate and habitat palette for a NEW selected
//! world recipe. Nothing here owns terrain, water, frost, weather, rendering,
//! object identities or economy. Existing profiles must keep their old recipe.
//!
//! The seed shifts two low-frequency continuous metric fields; latitude is
//! planet-global and actual terrain height and moisture shape that climate.
//! There are no per-face/per-cell random biomes or per-camera state. Sampling
//! a single point does not allocate or depend on a global raster.
use super::{ForestTerrain, TerrainSample};
use bevy::math::DVec3;

/// Bind this number into the selected new-world layout identity. It is an
/// immutable recipe version (not a save schema or a second game mode). Its
/// frozen semantics include the selected habitat/palette and dune envelope.
pub const BIOME_RECIPE_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Biome {
    Conifer = 0,
    MixedWood,
    Meadow,
    Wetland,
    Highland,
    Tundra,
    Desert,
}

pub const ALL_BIOMES: [Biome; 7] = [
    Biome::Conifer,
    Biome::MixedWood,
    Biome::Meadow,
    Biome::Wetland,
    Biome::Highland,
    Biome::Tundra,
    Biome::Desert,
];

/// Habitat roles, not asset names. The existing deterministic placement owner
/// must map these to original, verified LOD families and retain its physical
/// road/village clearance checks. In particular Arid needs actual dry species,
/// Alpine and Tundra need their own low vegetation/rock silhouettes, and
/// no vegetation may be emitted inside the true water surface.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FloraRole {
    Conifer,
    Broadleaf,
    Birch,
    Understory,
    Deadwood,
    FlowerMeadow,
    Riparian,
    Alpine,
    Tundra,
    Arid,
}
const ALL_ROLES: [FloraRole; 10] = [
    FloraRole::Conifer,
    FloraRole::Broadleaf,
    FloraRole::Birch,
    FloraRole::Understory,
    FloraRole::Deadwood,
    FloraRole::FlowerMeadow,
    FloraRole::Riparian,
    FloraRole::Alpine,
    FloraRole::Tundra,
    FloraRole::Arid,
];

impl Biome {
    /// Multiplier on the existing local habitat density, not a new world-scale
    /// vegetation allocator. Caller clamps probability and retains its budget.
    pub const fn density_factor(self) -> f64 {
        match self {
            Self::Conifer => 1.26,
            Self::MixedWood => 1.12,
            Self::Meadow => 0.78,
            Self::Wetland => 0.82,
            Self::Highland => 0.52,
            Self::Tundra => 0.38,
            Self::Desert => 0.30,
        }
    }

    /// Linear RGB art-direction pigments, to blend into the existing detail
    /// material. They are NOT water-bed weights, light emission or PBR inputs.
    pub const fn tint_linear(self) -> [f32; 3] {
        match self {
            Self::Conifer => [0.105, 0.207, 0.056],
            Self::MixedWood => [0.211, 0.316, 0.086],
            Self::Meadow => [0.304, 0.420, 0.108],
            Self::Wetland => [0.140, 0.245, 0.133],
            Self::Highland => [0.315, 0.295, 0.247],
            Self::Tundra => [0.276, 0.320, 0.277],
            Self::Desert => [0.635, 0.272, 0.091],
        }
    }

    /// Conditional, artistic flora mixture. The second independent unit roll
    /// belongs to the caller's stable slot ID. It must not be a frame RNG.
    pub fn flora(self, unit_roll: f64) -> FloraRole {
        // CH, broadleaf, birch, brush, deadwood, flowers, shore, highland,
        // tundra, desert. Integer percentages preserve a readable palette.
        let weights: [f64; 10] = match self {
            Self::Conifer => [49., 4., 9., 20., 12., 6., 0., 0., 0., 0.],
            Self::MixedWood => [12., 36., 22., 20., 4., 6., 0., 0., 0., 0.],
            Self::Meadow => [6., 5., 8., 10., 3., 68., 0., 0., 0., 0.],
            Self::Wetland => [0., 10., 14., 10., 3., 8., 55., 0., 0., 0.],
            Self::Highland => [10., 0., 8., 7., 8., 4., 0., 58., 5., 0.],
            Self::Tundra => [4., 0., 7., 4., 4., 1., 0., 15., 65., 0.],
            Self::Desert => [0., 0., 0., 0., 0., 0., 0., 0., 0., 100.],
        };
        weighted_choice(&ALL_ROLES, &weights, unit_roll)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeMix {
    // Indexed by Biome as usize, each finite >=0; normalized sum 1.
    weights: [f64; 7],
}

impl BiomeMix {
    pub fn weights(self) -> [f64; 7] {
        self.weights
    }
    pub fn weight(self, biome: Biome) -> f64 {
        self.weights[biome as usize]
    }
    /// For UI/debug only. Vegetation and pigment should consume the blend.
    /// Ties use fixed palette order, never iteration or hash-map order.
    pub fn dominant(self) -> Biome {
        let mut best = ALL_BIOMES[0];
        for candidate in ALL_BIOMES.into_iter().skip(1) {
            if self.weight(candidate) > self.weight(best) {
                best = candidate;
            }
        }
        best
    }
    pub fn select(self, unit_roll: f64) -> Biome {
        weighted_choice(&ALL_BIOMES, &self.weights, unit_roll)
    }
    pub fn flora(self, biome_roll: f64, species_role_roll: f64) -> FloraRole {
        self.select(biome_roll).flora(species_role_roll)
    }
    pub fn density_factor(self) -> f64 {
        ALL_BIOMES.into_iter().map(|b| self.weight(b) * b.density_factor()).sum()
    }
    pub fn tint_linear(self) -> [f32; 3] {
        let mut out = [0.; 3];
        for b in ALL_BIOMES {
            for (dst, src) in out.iter_mut().zip(b.tint_linear()) {
                *dst += self.weight(b) as f32 * src;
            }
        }
        out
    }
    /// Visual share of arid dry-brush material only; not a moisture/water
    /// replacement, and MUST NOT drive melting, payment or weather simulation.
    pub fn dry_fraction(self) -> f64 {
        self.weight(Biome::Desert)
    }
}

fn weighted_choice<T: Copy, const N: usize>(items: &[T; N], weights: &[f64; N], unit_roll: f64) -> T {
    assert!(unit_roll.is_finite() && (0. ..=1.).contains(&unit_roll));
    let total: f64 = weights.iter().sum();
    let choice = unit_roll * total;
    let mut cumulative = 0.;
    let mut last_positive = items[0];
    for (&item, &weight) in items.iter().zip(weights) {
        if weight > 0. {
            last_positive = item;
            cumulative += weight;
            if choice < cumulative {
                return item;
            }
        }
    }
    // Roll exactly 1 or accumulated floating roundoff: select the last real
    // positive interval, never a zero-weight incompatible species.
    last_positive
}

fn seed_phase(seed: u64, salt: u64) -> f64 {
    let mut z = (seed ^ salt).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    ((z >> 11) as f64) * (std::f64::consts::TAU / ((1u64 << 53) as f64))
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Split the remaining weight without subtracting nearly equal floating values.
fn share(left: &mut f64, score: f64) -> f64 {
    let score = score.clamp(0., 1.);
    let taken = *left * score;
    *left *= 1. - score;
    taken
}

/// Independent immutable climate, shared by pigment/flora and the selected
/// lowland relief. No final elevation, normal or biome class feeds back into
/// this field. The unselected historical sampler never evaluates dune relief.
#[derive(Clone, Copy)]
struct ClimateFields { regional:f64, humidity:f64, latitude:f64 }
fn climate_fields(seed:u64,radius_m:f64,direction:DVec3,moisture:f64)->ClimateFields{
    let p = direction * radius_m;
    let a = seed_phase(seed, 0x6269_6f6d_652d_3930);
    let b = seed_phase(seed, 0x7761_726d_7468_2d31);
    // These are artistic spatial frequencies in reciprocal metres. Larger
    // planets retain the same regional detail, with more distinct districts;
    // latitude still gives coherent planet-scale cold/warm bands. Nonparallel
    // projections/warps avoid axis-aligned stripes, pole seams and tile borders.
    let warped = (p.dot(DVec3::new(0.00155, 0.00242, -0.00313)) + a).sin();
    let regional = 0.58 * (p.dot(DVec3::new(0.00305, -0.00143, 0.00271)) + b + 0.63 * warped).sin()
        + 0.42 * (p.dot(DVec3::new(-0.00237, 0.00302, 0.00134)) + a + 0.41 * warped).cos();
    let rain_shadow = 0.50 + 0.30 * warped + 0.20 * regional;
    let humidity = (0.77 * moisture + 0.23 * (1. - rain_shadow)).clamp(0., 1.);
    let latitude = (direction.y.abs() + 0.095 * regional).clamp(0., 1.);
    ClimateFields{regional,humidity,latitude}
}

/// Continuous envelope for real, gently wind-shaped arid lowland relief. It
/// uses the *pre-relief* earth height from the original terrain sampler, not
/// final elevation or final slope (which would recurse through normals). The
/// largest signed change from blending two bounded detail fields is twice the
/// existing detail amplitude, so leave a guaranteed dry buffer above even
/// the wetland band; the authored lake/shore positions and classification are
/// unchanged. High terrain remains the existing rocky relief.
pub(crate) fn dune_terrain_eligible(direction:DVec3,base_elevation_m:f64,lake_level_m:f64,
    wetland_height_m:f64,detail_amplitude_m:f64)->bool{
    let high=base_elevation_m-lake_level_m;
    let dry_floor=wetland_height_m+2.*detail_amplitude_m+0.30;
    detail_amplitude_m>0.&&direction.y.abs()<0.76&&high>dry_floor&&high<20.5
}
pub(crate) fn dune_influence(seed:u64,radius_m:f64,direction:DVec3,moisture:f64,
    base_elevation_m:f64,lake_level_m:f64,wetland_height_m:f64,detail_amplitude_m:f64)->f64{
    // Cheap exact zeros before trigonometric climate sampling. At |latitude|
    // >= .76 even the maximum regional warp leaves warmth zero; moisture
    // >= .72 guarantees humidity >= .5544 even in full rain shadow.
    if moisture>=0.72||!dune_terrain_eligible(direction,base_elevation_m,lake_level_m,wetland_height_m,detail_amplitude_m){return 0.;}
    let high=base_elevation_m-lake_level_m;
    let dry_floor=wetland_height_m+2.*detail_amplitude_m+0.30;
    let dry_land=smooth(dry_floor,dry_floor+3.8,high);
    let lowland=1.-smooth(12.5,20.5,high);
    if dry_land==0.||lowland==0.{return 0.;}
    let climate=climate_fields(seed,radius_m,direction,moisture);
    let cold=smooth(0.65,0.89,climate.latitude);
    let warmth=1.-smooth(0.26,0.66,climate.latitude);
    let aridity=1.-smooth(0.35,0.55,climate.humidity);
    let dry_climate=warmth*aridity*(1.-0.96*cold);
    dry_land*lowland*smooth(0.42,0.85,dry_climate)
}

/// Bounded, asymmetric dune crests in metres-space: a ~44m prevailing wave
/// bends/varies under two much broader nonparallel cross-warps. The rounded
/// lee and windward faces are intentional; no sawtooth, hard ridge sign,
/// cube-face local coordinate or per-cell random height. Returns a unit
/// detail field, NOT an additive new height/amplitude budget.
pub(crate) fn dune_detail(seed:u64,radius_m:f64,direction:DVec3)->f64{
    let p=direction*radius_m;
    let a=seed_phase(seed,0x6475_6e65_2d61_7269);
    let b=seed_phase(seed,0x6372_6f73_732d_7764);
    let bend=(p.dot(DVec3::new(0.018,0.011,-0.031))+a).sin();
    let cross=(p.dot(DVec3::new(-0.041,0.033,0.019))+b).sin();
    let envelope=(p.dot(DVec3::new(0.021,-0.028,0.012))+b+0.55*bend).cos();
    let phase=p.dot(DVec3::new(0.105,0.054,-0.082))+a+1.35*bend+0.65*envelope+0.30*cross;
    let amplitude=0.76+0.24*(0.5+0.5*envelope);
    (amplitude*(0.79*phase.sin()+0.16*(2.*phase+0.65).sin()+0.05*cross)).clamp(-1.,1.)
}

/// Exact shared read from the terrain owner. No additional normals are sampled
/// by the climate function itself.
pub fn mix(seed: u64, radius_m: f64, lake_level_m: f64, sample: &TerrainSample) -> BiomeMix {
    mix_fields(seed, radius_m, lake_level_m, sample.direction, sample.elevation_m, sample.moisture, sample.normal)
}

pub fn sample_mix(terrain: &ForestTerrain, direction: DVec3) -> Option<BiomeMix> {
    let sample = terrain.sample(direction)?;
    Some(mix(terrain.seed(), terrain.radius_m(), terrain.settings().lake_level_m, &sample))
}

/// Mesh painters which already possess the actual Earth height, moisture and
/// geometric normal needn't issue another full support query. `direction` and
/// `normal` are body-space, not cube-face or camera coordinates. The caller
/// must supply a true terrain read, not guess moisture from colour or a tile.
pub fn mix_fields(seed: u64, radius_m: f64, lake_level_m: f64, direction: DVec3, elevation_m: f64,
                  moisture: f64, normal: DVec3) -> BiomeMix {
    assert!(radius_m.is_finite() && radius_m > 0. && lake_level_m.is_finite());
    assert!(direction.is_finite() && normal.is_finite() && direction.is_normalized());
    assert!(elevation_m.is_finite() && moisture.is_finite() && (0. ..=1.).contains(&moisture));
    let ClimateFields {regional,humidity,latitude}=climate_fields(seed,radius_m,direction,moisture);
    let cold = smooth(0.65, 0.89, latitude);
    let warmth = 1. - smooth(0.26, 0.66, latitude);
    let high = elevation_m - lake_level_m;
    let incline = 1. - normal.dot(direction).clamp(0., 1.);

    // Hydrology is authored elsewhere. All visible shore weights approach
    // land/water smoothly using the identical saved lake level, not a hard
    // WaterKind step; below water the layout must still reject any flora.
    let lake = 1. - smooth(-0.45, 0.30, high);
    let bank = (1. - smooth(0.0, 3.8, high)) * (0.38 + 0.62 * smooth(0.30, 0.68, moisture));
    let wet = lake + (1. - lake) * bank;
    // Rocky districts grow with actual elevation and locally inclined ground,
    // not displaced geometry. This is purely a palette/placement influence.
    let stone = smooth(12., 20.5, high) * (0.80 + 0.20 * smooth(0.012, 0.15, incline));
    let aridity = 1. - smooth(0.35, 0.55, humidity);

    let mut left = 1.;
    let wetland = share(&mut left, wet);
    let tundra = share(&mut left, cold * 0.96);
    let desert = share(&mut left, warmth * aridity * (1. - 0.32 * stone));
    let highland = share(&mut left, stone);
    let woodland = share(&mut left, 0.12 + 0.85 * smooth(0.39, 0.68, humidity));
    let conifer = woodland * smooth(0.38, 0.77, latitude + 0.095 * regional);
    let mixed = woodland - conifer;
    let meadow = left;
    BiomeMix { weights: [conifer, mixed, meadow, wetland, highland, tundra, desert] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(mix: BiomeMix) {
        assert!(mix.weights().iter().all(|w| w.is_finite() && *w >= 0. && *w <= 1.));
        assert!((mix.weights().iter().sum::<f64>() - 1.).abs() <= 2e-15);
        assert!(mix.tint_linear().iter().all(|v| v.is_finite() && (0. ..=1.).contains(v)));
        assert!((0.30 - 1e-14..=1.26 + 1e-14).contains(&mix.density_factor()));
        for roll in [0., 0.2, 0.5, 0.9, 1.] {
            assert!(mix.weight(mix.select(roll)) > 0.);
        }
    }

    #[test]
    fn dune_climate_is_independent_of_final_height_and_keeps_shores_exact(){
        for radius in [1000.,2000.,6250.]{
            let influence=|direction,moisture,height|dune_influence(42,radius,direction,moisture,height,0.,2.4,0.8);
            assert!(influence(DVec3::X,0.,9.)>0.9);
            assert_eq!(influence(DVec3::X,1.,9.),0.);
            assert_eq!(influence(DVec3::Y,0.,9.),0.);
            assert_eq!(influence(DVec3::X,0.,-1.),0.);
            assert_eq!(influence(DVec3::X,0.,2.4),0.);
            assert_eq!(influence(DVec3::X,0.,4.0),0.);
            assert_eq!(influence(DVec3::X,0.,24.),0.);
            let a=influence(DVec3::X,0.,4.3-1e-5);
            let b=influence(DVec3::X,0.,4.3+1e-5);
            assert!((a-b).abs()<1e-6);
            let mut min=f64::INFINITY;let mut max=f64::NEG_INFINITY;
            for i in 0..=120{
                let angle=f64::from(i)/radius;
                let q=DVec3::new(angle.cos(),0.,angle.sin());
                let detail=dune_detail(42,radius,q);
                assert_eq!(detail,dune_detail(42,radius,q));
                assert!((-1. ..=1.).contains(&detail));
                min=min.min(detail);max=max.max(detail);
            }
            assert!(max-min>0.25);
        }
    }

    #[test]
    fn intended_extremes_use_actual_elevation_latitude_and_moisture() {
        let q = DVec3::X;
        let dry = mix_fields(42, 2000., 0., q, 7., 0.0, q);
        assert_eq!(dry.dominant(), Biome::Desert);
        assert_eq!(Biome::Desert.flora(0.0), FloraRole::Arid);
        assert_eq!(Biome::Desert.flora(1.0), FloraRole::Arid);
        let tropics = mix_fields(42, 2000., 0., q, 7., 1.0, q);
        assert_eq!(tropics.dominant(), Biome::MixedWood);
        let drowned = mix_fields(42, 2000., 5., q, 4., 0.0, q);
        assert_eq!(drowned.dominant(), Biome::Wetland);
        assert_eq!(drowned.weight(Biome::Wetland), 1.);
        let polar = mix_fields(42, 2000., 0., DVec3::Y, 8., 1.0, DVec3::Y);
        assert_eq!(polar.dominant(), Biome::Tundra);
        let high = mix_fields(42, 2000., 0., q, 25., 0.92, q);
        assert_eq!(high.dominant(), Biome::Highland);
        for m in [dry, tropics, drowned, polar, high] { valid(m); }
    }

    #[test]
    fn three_radii_real_sampler_and_repeatable_seeds() {
        for radius in [1000., 2000., 6250.] {
            for seed in [42, 95, 237] {
                let a = ForestTerrain::new(seed, radius).unwrap();
                let b = ForestTerrain::new(seed, radius).unwrap();
                for i in 0..192 {
                    let y = 1. - 2. * (f64::from(i) + 0.5) / 192.;
                    let r = (1. - y * y).sqrt();
                    let theta = f64::from(i) * 2.399963229728653;
                    let q = DVec3::new(r * theta.cos(), y, r * theta.sin());
                    let x = sample_mix(&a, q).unwrap();
                    let y = sample_mix(&b, q).unwrap();
                    valid(x);
                    assert_eq!(x, y);
                    assert_eq!(x.flora(0.42, 0.58), y.flora(0.42, 0.58));
                }
            }
        }
    }

    #[test]
    fn actual_cube_seam_and_poles_have_continuous_weights() {
        for radius in [1000., 2000., 6250.] {
            let t = ForestTerrain::new(95, radius).unwrap();
            for (a, b) in [
                (DVec3::new(1.+1e-8, 0.42, 1.), DVec3::new(1., 0.42, 1.+1e-8)),
                (DVec3::new(1., 1., 1.+1e-8), DVec3::new(1.+1e-8, 1., 1.)),
                (DVec3::new(1e-8, -1., 0.), DVec3::new(-1e-8, -1., 0.)),
            ] {
                let a = sample_mix(&t, a.normalize()).unwrap();
                let b = sample_mix(&t, b.normalize()).unwrap();
                for (&x, y) in a.weights().iter().zip(b.weights()) {
                    assert!((x - y).abs() < 0.002, "climate discontinuity {x} vs {y}");
                }
            }
        }
    }

    #[test]
    fn actual_metre_scale_climate_and_smooth_bank() {
        for radius in [1000., 2000., 6250.] {
            let a = DVec3::new(0.8, 0.55, 0.1).normalize();
            let axis = DVec3::Y.cross(a).normalize();
            let b = (a + axis / radius).normalize();
            let m = |q| mix_fields(237, radius, 0., q, 7., 0.51, q);
            for (x,y) in m(a).weights().into_iter().zip(m(b).weights()) {
                assert!((x - y).abs() < 0.03);
            }
            let low = mix_fields(42, radius, 2., a, 2.-1e-5, 0.56, a);
            let high = mix_fields(42, radius, 2., a, 2.+1e-5, 0.56, a);
            assert!((low.weight(Biome::Wetland)-high.weight(Biome::Wetland)).abs() < 0.001);
        }
    }
}
