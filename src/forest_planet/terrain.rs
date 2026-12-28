//! E242: ForestSurfaceV1 immutable earth, in absolute planet-centred coordinates.
//!
//! This sampler owns the ground geometry, normals, moisture and water basins, and
//! knows nothing about frost, the camera, hex/face indexing, time or render LOD.
//! All consumers (including paths and foundations) query the same frozen profile.
use bevy::math::DVec3;
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

/// Bump before changing a seed recipe or sampling formula for persisted worlds.
pub const FOREST_TERRAIN_VERSION: u32 = 1;

/// Frozen world-profile data. Defaults are the provisional prototype tuning, not
/// an alternate runtime balancing owner. E247 must pass the saved, validated
/// values from the new world profile; updating defaults does not migrate a save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForestTerrainSettings {
    pub mean_elevation_m: f64,
    pub broad_wavelength_m: f64,
    pub broad_amplitude_m: f64,
    pub hill_wavelength_m: f64,
    pub hill_amplitude_m: f64,
    pub detail_wavelength_m: f64,
    pub detail_amplitude_m: f64,
    pub moisture_wavelength_m: f64,
    pub lake_level_m: f64,
    pub wetland_height_m: f64,
    pub wetland_min_moisture: f64,
    pub normal_probe_step_m: f64,
}

impl Default for ForestTerrainSettings {
    fn default() -> Self {
        Self {
            mean_elevation_m: 8.0,
            broad_wavelength_m: 800.0,
            broad_amplitude_m: 10.0,
            hill_wavelength_m: 260.0,
            hill_amplitude_m: 14.0,
            detail_wavelength_m: 55.0,
            detail_amplitude_m: 0.8,
            moisture_wavelength_m: 240.0,
            lake_level_m: 0.0,
            wetland_height_m: 2.4,
            wetland_min_moisture: 0.48,
            normal_probe_step_m: 1.0,
        }
    }
}

impl ForestTerrainSettings {
    pub fn elevation_bounds_m(self) -> (f64, f64) {
        let amplitude = self.broad_amplitude_m + self.hill_amplitude_m + self.detail_amplitude_m;
        (
            self.mean_elevation_m - amplitude,
            self.mean_elevation_m + amplitude,
        )
    }

    pub fn validate(self, radius_m: f64) -> Result<(), &'static str> {
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err("radius_m");
        }
        for (value, name) in [
            (self.mean_elevation_m, "mean_elevation_m"),
            (self.lake_level_m, "lake_level_m"),
        ] {
            if !value.is_finite() {
                return Err(name);
            }
        }
        for (value, name) in [
            (self.broad_amplitude_m, "broad_amplitude_m"),
            (self.hill_amplitude_m, "hill_amplitude_m"),
            (self.detail_amplitude_m, "detail_amplitude_m"),
            (self.wetland_height_m, "wetland_height_m"),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(name);
            }
        }
        for (value, name) in [
            (self.broad_wavelength_m, "broad_wavelength_m"),
            (self.hill_wavelength_m, "hill_wavelength_m"),
            (self.detail_wavelength_m, "detail_wavelength_m"),
            (self.moisture_wavelength_m, "moisture_wavelength_m"),
        ] {
            // Bound the octave-expanded 3D lattice coordinates far below i32
            // overflow and avoid silently accepting a collapsed frequency.
            if !value.is_finite()
                || value <= 0.0
                || !(1e-8..=100_000.0).contains(&(radius_m / value))
            {
                return Err(name);
            }
        }
        if !self.wetland_min_moisture.is_finite()
            || !(0.0..=1.0).contains(&self.wetland_min_moisture)
        {
            return Err("wetland_min_moisture");
        }
        if !self.normal_probe_step_m.is_finite()
            || !(1e-8..=0.1).contains(&(self.normal_probe_step_m / radius_m))
        {
            return Err("normal_probe_step_m");
        }
        let (min, max) = self.elevation_bounds_m();
        if !min.is_finite()
            || !max.is_finite()
            || !(radius_m + min).is_finite()
            || radius_m + min <= 0.0
            || !(radius_m + max).is_finite()
            || !(radius_m + self.lake_level_m).is_finite()
            || radius_m + self.lake_level_m <= 0.0
            || !(self.lake_level_m + self.wetland_height_m).is_finite()
        {
            return Err("ground_or_water_radius_m");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterKind {
    Dry,
    Wetland,
    Lake,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainSample {
    /// Unit vector in the global body frame, unaffected by camera-origin shifts.
    pub direction: DVec3,
    /// Signed EARTH height above the reference sphere; no snow or lake ice.
    pub elevation_m: f64,
    pub ground_radius_m: f64,
    pub normal: DVec3,
    /// Stable independent moisture, useful for forest density and wetland edges.
    pub moisture: f64,
    pub water: WaterKind,
    /// Hydrostatic lake level above the depression floor. Wetland and dry land
    /// do not invent a separate collision surface. Ice/support policy is E247.
    pub water_surface_radius_m: Option<f64>,
}

impl TerrainSample {
    pub fn ground_position(self) -> DVec3 {
        self.direction * self.ground_radius_m
    }

    /// Inclination of the ground, independent of planet curvature and direction.
    pub fn slope_radians(self) -> f64 {
        self.normal.dot(self.direction).clamp(-1.0, 1.0).acos()
    }
}

/// Persistent, pure sampler. Four fixed noise fields, no queries allocate,
/// and there are no per-face seeds or mutable height / voxel tables.
pub struct ForestTerrain {
    seed: u64,
    radius_m: f64,
    settings: ForestTerrainSettings,
    broad: FastNoiseLite,
    hill: FastNoiseLite,
    detail: FastNoiseLite,
    moisture: FastNoiseLite,
}

impl ForestTerrain {
    pub fn new(seed: u64, radius_m: f64) -> Result<Self, &'static str> {
        Self::with_settings(seed, radius_m, ForestTerrainSettings::default())
    }

    pub fn with_settings(
        seed: u64,
        radius_m: f64,
        settings: ForestTerrainSettings,
    ) -> Result<Self, &'static str> {
        settings.validate(radius_m)?;
        Ok(Self {
            seed,
            radius_m,
            settings,
            broad: layer(seed, 0x3867_6a2c_f2e6_81a1, 2),
            hill: layer(seed, 0x9ba5_c631_2d90_f3e7, 3),
            detail: layer(seed, 0x5d0c_8911_6590_325b, 2),
            moisture: layer(seed, 0x7cf2_1073_edc6_89b9, 3),
        })
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
    pub fn settings(&self) -> ForestTerrainSettings {
        self.settings
    }

    /// Height-only path/mesh query when moisture and a normal are not required.
    pub fn ground_radius_m(&self, direction: DVec3) -> Option<f64> {
        let dir = unit(direction)?;
        Some(self.radius_m + self.elevation_unit(dir))
    }

    pub fn ground_position(&self, direction: DVec3) -> Option<DVec3> {
        let dir = unit(direction)?;
        Some(self.position_unit(dir))
    }

    /// This complete query is the ground/support contract. It may be called
    /// with a unit direction or any finite nonzero body-space radial vector.
    pub fn sample(&self, direction: DVec3) -> Option<TerrainSample> {
        let direction = unit(direction)?;
        let elevation_m = self.elevation_unit(direction);
        let moisture = 0.5
            + 0.5
                * self.noise(
                    &self.moisture,
                    direction,
                    self.settings.moisture_wavelength_m,
                );
        let water = if elevation_m < self.settings.lake_level_m {
            WaterKind::Lake
        } else if elevation_m <= self.settings.lake_level_m + self.settings.wetland_height_m
            && moisture >= self.settings.wetland_min_moisture
        {
            WaterKind::Wetland
        } else {
            WaterKind::Dry
        };
        Some(TerrainSample {
            direction,
            elevation_m,
            ground_radius_m: self.radius_m + elevation_m,
            normal: self.normal_unit(direction),
            moisture,
            water,
            water_surface_radius_m: (water == WaterKind::Lake)
                .then_some(self.radius_m + self.settings.lake_level_m),
        })
    }

    fn noise(&self, field: &FastNoiseLite, dir: DVec3, wavelength_m: f64) -> f64 {
        let p = dir * (self.radius_m / wavelength_m)
            + DVec3::new(0.318_309_886, -0.714_285_714, 0.271_828_182);
        f64::from(field.get_noise_3d(p.x, p.y, p.z)).clamp(-1.0, 1.0)
    }

    fn elevation_unit(&self, dir: DVec3) -> f64 {
        let s = self.settings;
        s.mean_elevation_m
            + s.broad_amplitude_m * self.noise(&self.broad, dir, s.broad_wavelength_m)
            + s.hill_amplitude_m * self.noise(&self.hill, dir, s.hill_wavelength_m)
            + s.detail_amplitude_m * self.noise(&self.detail, dir, s.detail_wavelength_m)
    }

    fn position_unit(&self, dir: DVec3) -> DVec3 {
        dir * (self.radius_m + self.elevation_unit(dir))
    }

    /// Central differences along great-circle tangents with a metre-scale step.
    /// Using normalized local offsets and radial derivatives avoids subtracting
    /// huge positions; the radial term keeps this a true sphere-surface normal.
    fn normal_unit(&self, dir: DVec3) -> DVec3 {
        let axis = if dir.y.abs() < 0.9 {
            DVec3::Y
        } else {
            DVec3::X
        };
        let tangent = axis.cross(dir).normalize();
        let bitangent = dir.cross(tangent).normalize();
        let angle = self.settings.normal_probe_step_m / self.radius_m;
        let (sin, cos) = angle.sin_cos();
        let radial = self.radius_m + self.elevation_unit(dir);
        let derivative = |t: DVec3| {
            let a = (dir * cos - t * sin).normalize();
            let b = (dir * cos + t * sin).normalize();
            (self.elevation_unit(b) - self.elevation_unit(a)) / (2.0 * sin) / radial
        };
        (dir - tangent * derivative(tangent) - bitangent * derivative(bitangent)).normalize()
    }
}

fn unit(d: DVec3) -> Option<DVec3> {
    if !d.is_finite() {
        return None;
    }
    let scale = d.abs().max_element();
    if scale <= 0.0 {
        return None;
    }
    Some((d / scale).normalize())
}

fn layer(seed: u64, salt: u64, octaves: i32) -> FastNoiseLite {
    // Entire 64-bit seed matters even though the library accepts i32 seeds.
    let z = (seed ^ salt).wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let mut field = FastNoiseLite::with_seed((z ^ (z >> 31)) as i32);
    field.set_noise_type(Some(NoiseType::OpenSimplex2));
    field.set_frequency(Some(1.0));
    field.set_fractal_type(Some(FractalType::FBm));
    field.set_fractal_octaves(Some(octaves));
    field.set_fractal_gain(Some(0.38));
    field.set_fractal_lacunarity(Some(2.0));
    field
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directions(count: usize) -> impl Iterator<Item = DVec3> {
        // Spherical Fibonacci distribution for deterministic broad coverage.
        (0..count).map(move |i| {
            let y = 1.0 - 2.0 * (i as f64 + 0.5) / count as f64;
            let theta = i as f64 * 2.399_963_229_728_653;
            let r = (1.0 - y * y).sqrt();
            DVec3::new(r * theta.cos(), y, r * theta.sin())
        })
    }

    #[test]
    fn frozen_seed_reproducible_normalized_and_bounded() {
        let a = ForestTerrain::new(42, 2_000.0).unwrap();
        let b = ForestTerrain::new(42, 2_000.0).unwrap();
        let c = ForestTerrain::new(42 | (1 << 54), 2_000.0).unwrap();
        let (min, max) = a.settings().elevation_bounds_m();
        let mut changed = 0;
        for d in directions(256) {
            let s = a.sample(d).unwrap();
            assert_eq!(s, b.sample(d).unwrap());
            assert!((s.ground_radius_m - a.ground_radius_m(d * 1.0e120).unwrap()).abs() < 1e-9);
            assert!(
                (s.ground_position() - a.ground_position(d * 1.0e-120).unwrap()).length() < 1e-9
            );
            assert!((min..=max).contains(&s.elevation_m));
            assert!((0.0..=1.0).contains(&s.moisture));
            assert!(s.normal.is_finite() && (s.normal.length() - 1.0).abs() < 1e-12);
            assert!(
                s.normal.dot(s.direction) > 0.8,
                "steep prototype slope: {:?}",
                s
            );
            if s.elevation_m != c.sample(d).unwrap().elevation_m {
                changed += 1;
            }
        }
        assert_eq!(changed, 256);
        assert!(a.sample(DVec3::ZERO).is_none());
        assert!(a.sample(DVec3::new(f64::NAN, 1.0, 2.0)).is_none());
    }

    #[test]
    fn continuous_over_cube_seams_and_at_poles() {
        // Same underlying frame at edges/corners and no special pole formula.
        let t = ForestTerrain::new(95, 2_000.0).unwrap();
        for x in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                for y in [-1.0, -0.3, 0.0, 0.3, 1.0] {
                    let left = t.sample(DVec3::new(x * (1.0 + 1e-7), y, z)).unwrap();
                    let right = t.sample(DVec3::new(x, y, z * (1.0 + 1e-7))).unwrap();
                    assert!((left.ground_radius_m - right.ground_radius_m).abs() < 0.01);
                    assert!(left.normal.dot(right.normal) > 0.9999);
                }
            }
        }
        for pole in [DVec3::Y, DVec3::NEG_Y] {
            let centre = t.sample(pole).unwrap();
            for d in [DVec3::X, DVec3::NEG_X, DVec3::Z, DVec3::NEG_Z] {
                let other = t.sample(pole + d * 1e-7).unwrap();
                assert!((centre.ground_radius_m - other.ground_radius_m).abs() < 0.01);
                assert!(centre.normal.dot(other.normal) > 0.9999);
            }
        }
    }

    #[test]
    fn hills_and_sparse_water_exist_across_seeds() {
        for seed in [42, 95, 237] {
            let t = ForestTerrain::new(seed, 2_000.0).unwrap();
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut lake_count = 0;
            let mut wetland_count = 0;
            for d in directions(4_096) {
                let s = t.sample(d).unwrap();
                min = min.min(s.elevation_m);
                max = max.max(s.elevation_m);
                match s.water {
                    WaterKind::Lake => {
                        lake_count += 1;
                        assert_eq!(s.water_surface_radius_m, Some(2_000.0));
                        assert!(s.ground_radius_m < s.water_surface_radius_m.unwrap());
                    }
                    WaterKind::Wetland => {
                        wetland_count += 1;
                        assert!(s.water_surface_radius_m.is_none());
                    }
                    WaterKind::Dry => assert!(s.water_surface_radius_m.is_none()),
                }
            }
            assert!(max - min >= 12.0, "seed {seed}: no hills");
            assert!(
                (1..(4_096 / 3)).contains(&lake_count),
                "seed {seed}: {lake_count} lake points"
            );
            assert!(wetland_count > 0, "seed {seed}: no wetland points");
        }
    }

    #[test]
    fn unchanged_ground_and_flat_profile_normal() {
        let settings = ForestTerrainSettings {
            broad_amplitude_m: 0.0,
            hill_amplitude_m: 0.0,
            detail_amplitude_m: 0.0,
            ..Default::default()
        };
        let flat = ForestTerrain::with_settings(1, 100.0, settings).unwrap();
        for d in directions(32) {
            let before = flat.sample(d).unwrap();
            // Arbitrarily many local rendering/game queries cannot mutate the
            // sampled base radius, even with no snow inputs in this contract.
            for q in directions(17) {
                flat.sample(q).unwrap();
            }
            let after = flat.sample(d).unwrap();
            assert_eq!(before, after);
            assert_eq!(before.ground_radius_m, 108.0);
            assert!((before.normal - before.direction).length() < 1e-12);
        }
        assert!(ForestTerrain::new(1, f64::NAN).is_err());
        assert!(ForestTerrain::new(1, 1.0).is_err());
        assert!(
            ForestTerrain::with_settings(
                1,
                100.0,
                ForestTerrainSettings {
                    hill_wavelength_m: 0.0,
                    ..settings
                }
            )
            .is_err()
        );
    }
}
