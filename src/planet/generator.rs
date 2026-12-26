//! E91: terrain sampling in planet-centred coordinates, independent of the hex
//! chart, camera origin and renderer. The caller freezes the settings in the world
//! profile; E95 is responsible for metre scaling, home-base shaping and normals.
use bevy::math::DVec3;
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

/// Dimensionless spatial frequencies on the unit sphere; normally derived from
/// the frozen world radius divided by the corresponding wavelength in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorSettings {
    pub relief_frequency: f64,
    pub moisture_frequency: f64,
    pub detail_frequency: f64,
    pub detail_weight: f64,
}

impl GeneratorSettings {
    pub const MAX_FREQUENCY: f64 = 100_000.0;

    pub fn validate(self) -> Result<(), &'static str> {
        for (f, name) in [
            (self.relief_frequency, "relief_frequency"),
            (self.moisture_frequency, "moisture_frequency"),
            (self.detail_frequency, "detail_frequency"),
        ] {
            if !f.is_finite() || f <= 0.0 || f > Self::MAX_FREQUENCY {
                return Err(name);
            }
        }
        if !self.detail_weight.is_finite() || !(0.0..=1.0).contains(&self.detail_weight) {
            return Err("detail_weight");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratorSample {
    /// Signed relief in [-1, 1]; neither sea clipping nor ice thickness.
    pub relief_unit: f64,
    /// Independent moisture scalar in [0, 1].
    pub moisture_unit: f64,
}

/// Fold the entire world seed into the 32-bit API of the selected noise library.
/// Stable, deliberately versioned with the generator algorithm, not HashMap/RNG.
pub fn seed32(seed: u64) -> i32 {
    let z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as i32
}

fn fbm(seed: i32, octaves: i32) -> FastNoiseLite {
    let mut noise = FastNoiseLite::with_seed(seed);
    noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    noise.set_frequency(Some(1.0));
    noise.set_fractal_type(Some(FractalType::FBm));
    noise.set_fractal_octaves(Some(octaves));
    noise.set_fractal_lacunarity(Some(2.0));
    noise.set_fractal_gain(Some(0.5));
    noise
}

/// Pure persistent sampler. Three inexpensive cached noise recipes, no mesh,
/// no texture, no per-query allocation. All input coordinates use f64.
pub struct TerrainGenerator {
    settings: GeneratorSettings,
    relief: FastNoiseLite,
    moisture: FastNoiseLite,
    detail: FastNoiseLite,
}

impl TerrainGenerator {
    pub fn new(seed: u64, settings: GeneratorSettings) -> Self {
        if let Err(name) = settings.validate() {
            panic!("Ungültige Generator-Einstellung: {name}");
        }
        Self {
            settings,
            relief: fbm(seed32(seed), 4),
            moisture: fbm(seed32(seed ^ 0x1675_1b03_885a_bd77), 3),
            detail: fbm(seed32(seed ^ 0xde34_5d43_abce_f871), 3),
        }
    }

    /// Input is any finite nonzero body-space direction or radial position.
    /// No camera, world-origin shift or hex ID can affect this query.
    pub fn sample(&self, direction: DVec3) -> GeneratorSample {
        // Scale first so all finite nonzero vectors (including very large/small
        // radii) normalize without overflowing/underflowing a length squared.
        assert!(direction.is_finite(), "Generatorrichtung muss endlich sein");
        let scale = direction.abs().max_element();
        assert!(scale > 0.0, "Generatorrichtung darf nicht null sein");
        let dir = (direction / scale).normalize();
        // Nonintegral fixed lattice translation avoids forcing all cardinal
        // directions (e.g. poles at integer frequency) to the same zero height.
        let sample = |noise: &FastNoiseLite, frequency: f64| {
            let p = dir * frequency + DVec3::new(0.318_309_886, -0.714_285_714, 0.271_828_182);
            f64::from(noise.get_noise_3d(p.x, p.y, p.z)).clamp(-1.0, 1.0)
        };
        let coarse = sample(&self.relief, self.settings.relief_frequency);
        let detail = sample(&self.detail, self.settings.detail_frequency);
        let moisture = sample(&self.moisture, self.settings.moisture_frequency);
        GeneratorSample {
            relief_unit: (coarse * (1.0 - self.settings.detail_weight)
                + detail * self.settings.detail_weight)
                .clamp(-1.0, 1.0),
            moisture_unit: moisture * 0.5 + 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> GeneratorSettings {
        GeneratorSettings {
            relief_frequency: 6.0,
            moisture_frequency: 3.0,
            detail_frequency: 72.0,
            detail_weight: 0.18,
        }
    }

    #[test]
    fn sample_is_reproducible_normalized_and_bounded() {
        let a = TerrainGenerator::new(42, settings());
        let b = TerrainGenerator::new(42, settings());
        for dir in [
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::X,
            DVec3::new(1.0, -0.5, 0.25),
        ] {
            let result = a.sample(dir);
            assert_eq!(result, b.sample(dir));
            assert_eq!(result, a.sample(dir * 1.0e120));
            assert_eq!(result, a.sample(dir * 1.0e-120));
            assert!((-1.0..=1.0).contains(&result.relief_unit));
            assert!((0.0..=1.0).contains(&result.moisture_unit));
        }
    }

    #[test]
    fn upper_seed_bits_and_settings_matter() {
        let dir = DVec3::new(0.6, -0.8, 0.2);
        assert_ne!(
            TerrainGenerator::new(42, settings()).sample(DVec3::Y),
            TerrainGenerator::new(43, settings()).sample(DVec3::Y)
        );
        let a = TerrainGenerator::new(42, settings()).sample(dir);
        assert_ne!(
            a,
            TerrainGenerator::new((1 << 40) | 42, settings()).sample(dir)
        );
        assert_ne!(
            a,
            TerrainGenerator::new(
                42,
                GeneratorSettings {
                    relief_frequency: 4.0,
                    ..settings()
                }
            )
            .sample(dir)
        );
        assert_eq!(settings().validate(), Ok(()));
        assert_eq!(
            GeneratorSettings {
                detail_weight: f64::NAN,
                ..settings()
            }
            .validate(),
            Err("detail_weight")
        );
        assert_eq!(
            GeneratorSettings {
                relief_frequency: 0.0,
                ..settings()
            }
            .validate(),
            Err("relief_frequency")
        );
        assert_eq!(
            GeneratorSettings {
                detail_frequency: 100_001.0,
                ..settings()
            }
            .validate(),
            Err("detail_frequency")
        );
    }
}
