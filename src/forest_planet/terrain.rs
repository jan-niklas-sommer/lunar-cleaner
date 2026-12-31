//! E242: ForestSurfaceV1 immutable earth, in absolute planet-centred coordinates.
//!
//! This sampler owns the ground geometry, normals, moisture and water basins, and
//! knows nothing about frost, the camera, hex/face indexing, time or render LOD.
//! All consumers (including paths and foundations) query the same frozen profile.
use bevy::math::DVec3;
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};
#[path = "biome.rs"]
pub mod biome;

/// The selected immutable recipe marker is separate from the historical
/// terrain settings and scalar geometry. Terrain-only examples still require
/// no world/save/transport/layout dependency. Exactly selected new worlds
/// carry these terms; old samplers always carry None.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedPlanetRecipe {
    pub(crate) size_id: u8,
    pub(crate) version: u32,
    pub(crate) face_resolution: u32,
    pub(crate) graph_face_side: u16,
    pub(crate) village_count: u16,
    pub(crate) additional_links: u16,
    pub(crate) vegetation_subdivisions: u8,
    pub(crate) biome_version: u32,
}
impl SelectedPlanetRecipe {
    pub const fn face_resolution(self) -> u32 { self.face_resolution }
    pub const fn version(self) -> u32 { self.version }
    pub const fn biome_version(self) -> u32 { self.biome_version }
}

/// Bump before changing a seed recipe or sampling formula for persisted worlds.
pub const FOREST_TERRAIN_VERSION: u32 = 1;
/// Explicit selected-only physical relief version. Legacy terrain identity
/// above must never be bumped merely because this optional recipe changes.
pub const SELECTED_TERRAIN_RELIEF_VERSION: u32 = 1;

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
    selected_recipe: Option<SelectedPlanetRecipe>,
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
            selected_recipe: None,
            broad: layer(seed, 0x3867_6a2c_f2e6_81a1, 2),
            hill: layer(seed, 0x9ba5_c631_2d90_f3e7, 3),
            detail: layer(seed, 0x5d0c_8911_6590_325b, 2),
            moisture: layer(seed, 0x7cf2_1073_edc6_89b9, 3),
        })
    }

    /// Only the typed profile owner creates a selected non-legacy sampler.
    /// Mean heights, field wavelengths, water and normals retain the existing
    /// metre scale. Biomes add an immutable habitat classification and
    /// arid lowland detail relief inside the original elevation budget, not
    /// a second terrain/snow geometry.
    pub(crate) fn with_selected_recipe(seed: u64, radius_m: f64, settings: ForestTerrainSettings,
        recipe: SelectedPlanetRecipe) -> Result<Self, &'static str> {
        if !matches!(recipe.version, 1 | 2) || recipe.biome_version != biome::BIOME_RECIPE_VERSION
            || recipe.size_id > 2 || !recipe.face_resolution.is_power_of_two()
            || !(131_072..=1_048_576).contains(&recipe.face_resolution) {
            return Err("invalid selected terrain planet recipe");
        }
        let mut terrain = Self::with_settings(seed, radius_m, settings)?;
        terrain.selected_recipe = Some(recipe);
        Ok(terrain)
    }
    pub fn selected_planet_recipe(&self) -> Option<SelectedPlanetRecipe> { self.selected_recipe }
    pub fn biome_recipe_version(&self) -> Option<u32> { self.selected_recipe.map(SelectedPlanetRecipe::biome_version) }
    /// Existing water/ground policy is authoritative. Legacy samplers return
    /// None and callers must retain their exact prior flora/material recipe.
    pub fn biome_mix(&self, direction: DVec3) -> Option<biome::BiomeMix> {
        self.biome_recipe_version()?;
        biome::sample_mix(self, direction)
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

    /// One selected-world frost cell lives at the visible water surface over a
    /// submerged bed, on actual earth elsewhere. This is thermal support only,
    /// never terrain collision, swimming support or a different paid raster.
    /// Historical unselected worlds retain original bed-frost semantics.
    pub fn frost_support_radius_m(&self,direction:DVec3)->Option<f64>{
        let ground=self.ground_radius_m(direction)?;
        Some(if self.selected_recipe.is_some(){ground.max(self.radius_m+self.settings.lake_level_m)}else{ground})
    }

    pub fn ground_position(&self, direction: DVec3) -> Option<DVec3> {
        let dir = unit(direction)?;
        Some(self.position_unit(dir))
    }

    /// This complete query is the ground/support contract. It may be called
    /// with a unit direction or any finite nonzero body-space radial vector.
    pub fn sample(&self, direction: DVec3) -> Option<TerrainSample> {
        let direction = unit(direction)?;
        // The legacy pure sampler keeps its exact expression/order. Selected
        // queries share the actual moisture sample with the dune envelope;
        // the height-only/normal probes compute it only when eligible.
        let (elevation_m,moisture)=if self.selected_recipe.is_some(){
            let moisture=self.moisture_unit(direction);
            (self.elevation_unit_with_moisture(direction,Some(moisture)),moisture)
        }else{
            let elevation_m=self.elevation_unit(direction);
            (elevation_m,self.moisture_unit(direction))
        };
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
            normal: self.normal_unit(direction,elevation_m),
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

    fn moisture_unit(&self,dir:DVec3)->f64{
        0.5+0.5*self.noise(&self.moisture,dir,self.settings.moisture_wavelength_m)
    }
    fn elevation_unit(&self, dir: DVec3) -> f64 {
        self.elevation_unit_with_moisture(dir,None)
    }
    fn elevation_unit_with_moisture(&self,dir:DVec3,moisture:Option<f64>)->f64{
        let s = self.settings;
        // Exactly the previous left-associated mean/broad/hill/detail formula.
        // Do not change the legacy arithmetic or rescale the terrain.
        let macro_height=s.mean_elevation_m
            + s.broad_amplitude_m * self.noise(&self.broad, dir, s.broad_wavelength_m)
            + s.hill_amplitude_m * self.noise(&self.hill, dir, s.hill_wavelength_m);
        let detail=self.noise(&self.detail,dir,s.detail_wavelength_m);
        let base=macro_height+s.detail_amplitude_m*detail;
        if self.selected_recipe.is_none()||!biome::dune_terrain_eligible(dir,base,s.lake_level_m,
            s.wetland_height_m,s.detail_amplitude_m){return base;}
        let moisture=moisture.unwrap_or_else(||self.moisture_unit(dir));
        let weight=biome::dune_influence(self.seed,self.radius_m,dir,moisture,base,
            s.lake_level_m,s.wetland_height_m,s.detail_amplitude_m);
        if weight==0.{return base;}
        let dunes=biome::dune_detail(self.seed,self.radius_m,dir);
        // Convex blend of [-1,1] detail fields. The original maximum/minimum
        // earth height contract, broad hills and all measured lake levels
        // remain valid for streaming, collision, routes and ray traversal.
        let detail=(detail+(dunes-detail)*weight).clamp(-1.,1.);
        macro_height+s.detail_amplitude_m*detail
    }

    fn position_unit(&self, dir: DVec3) -> DVec3 {
        dir * (self.radius_m + self.elevation_unit(dir))
    }

    /// Central differences along great-circle tangents with a metre-scale step.
    /// Using normalized local offsets and radial derivatives avoids subtracting
    /// huge positions; the radial term keeps this a true sphere-surface normal.
    fn normal_unit(&self, dir: DVec3,elevation_m:f64) -> DVec3 {
        let axis = if dir.y.abs() < 0.9 {
            DVec3::Y
        } else {
            DVec3::X
        };
        let tangent = axis.cross(dir).normalize();
        let bitangent = dir.cross(tangent).normalize();
        let angle = self.settings.normal_probe_step_m / self.radius_m;
        let (sin, cos) = angle.sin_cos();
        let radial = self.radius_m + elevation_m;
        let derivative = |t: DVec3| {
            let a = (dir * cos - t * sin).normalize();
            let b = (dir * cos + t * sin).normalize();
            (self.elevation_unit(b) - self.elevation_unit(a)) / (2.0 * sin) / radial
        };
        (dir - tangent * derivative(tangent) - bitangent * derivative(bitangent)).normalize()
    }
}

// TERRAIN_WATER_QUERY_BEGIN
impl ForestTerrain {
    /// Exact classification from `sample`, but no normal probes. This is a
    /// read-only shortcut for callers that require neither position nor normal.
    /// Keep the original sample body intact for its frozen source identity.
    pub fn water_kind(&self, direction: DVec3) -> Option<WaterKind> {
        let direction = unit(direction)?;
        let (elevation_m,moisture)=if self.selected_recipe.is_some(){
            let moisture=self.moisture_unit(direction);
            (self.elevation_unit_with_moisture(direction,Some(moisture)),moisture)
        }else{
            let elevation_m=self.elevation_unit(direction);
            (elevation_m,self.moisture_unit(direction))
        };
        Some(if elevation_m < self.settings.lake_level_m {
            WaterKind::Lake
        } else if elevation_m <= self.settings.lake_level_m + self.settings.wetland_height_m
            && moisture >= self.settings.wetland_min_moisture
        {
            WaterKind::Wetland
        } else {
            WaterKind::Dry
        })
    }
}

#[cfg(test)]
mod water_query_tests {
    use super::*;

    fn recipe(radius:f64,version:u32)->SelectedPlanetRecipe{
        let (size_id,face_resolution,graph_face_side,village_count,additional_links,vegetation_subdivisions)=match radius as u32{
            1000=>(0,131072,28,6,2,8),
            2000=>(1,262144,56,24,5,8),
            6250=>(2,1048576,128,120,16,11),
            _=>panic!("fixture radius"),
        };
        SelectedPlanetRecipe{size_id,version,face_resolution,graph_face_side,village_count,
            additional_links,vegetation_subdivisions,biome_version:biome::BIOME_RECIPE_VERSION}
    }

    fn terrain(seed:u64,radius:f64,version:u32,settings:ForestTerrainSettings)->ForestTerrain{
        if version==0 {ForestTerrain::with_settings(seed,radius,settings).unwrap()}
        else{ForestTerrain::with_selected_recipe(seed,radius,settings,recipe(radius,version)).unwrap()}
    }

    #[test]
    fn water_kind_matches_complete_actual_samples_all_recipes_sizes_seeds(){
        let mut totals=[0_usize;3];
        let fixed=[DVec3::X,DVec3::Y,DVec3::Z,-DVec3::X,-DVec3::Y,-DVec3::Z,
            DVec3::new(1.,1.,0.),DVec3::new(1.,1.,1.),DVec3::new(-1.,1.,-1.),
            DVec3::new(f64::MAX,f64::MAX,f64::MAX/2.),
            DVec3::new(f64::MIN_POSITIVE,2.*f64::MIN_POSITIVE,f64::MIN_POSITIVE),
            DVec3::new(3.,-4.,5.),DVec3::new(1.,1_f64.next_down(),1_f64.next_up())];
        for radius in [1000.,2000.,6250.] {
            for seed in [42,95,237] {
                for version in [0,1,2] {
                    let t=terrain(seed,radius,version,ForestTerrainSettings::default());
                    for d in (0..2048).map(|i|{
                        let y=1.-2.*(i as f64+0.5)/2048.;
                        let theta=i as f64*2.399_963_229_728_653;
                        let r=(1.-y*y).sqrt();DVec3::new(r*theta.cos(),y,r*theta.sin())
                    }).chain(fixed){
                        let expected=t.sample(d).unwrap().water;
                        assert_eq!(t.water_kind(d),Some(expected),"{radius} {seed} {version} {d:?}");
                        totals[match expected{WaterKind::Dry=>0,WaterKind::Wetland=>1,WaterKind::Lake=>2}]+=1;
                    }
                    for d in [DVec3::ZERO,DVec3::new(f64::NAN,0.,0.),DVec3::new(1.,f64::INFINITY,0.),DVec3::new(0.,0.,f64::NEG_INFINITY)]{
                        assert_eq!(t.water_kind(d),None);assert_eq!(t.sample(d),None);
                    }
                }
            }
        }
        assert!(totals.into_iter().all(|n|n>0));
        println!("EXACT_WATER_KINDS dry={} wetland={} lake={}",totals[0],totals[1],totals[2]);
    }

    #[test]
    fn water_kind_preserves_exact_elevation_and_moisture_threshold_edges(){
        let direction=DVec3::new(1.,2.,3.);
        for version in [0,1,2] {
            let mut s=ForestTerrainSettings{mean_elevation_m:1.,broad_amplitude_m:0.,hill_amplitude_m:0.,detail_amplitude_m:0.,
                lake_level_m:1.,wetland_height_m:2.,wetland_min_moisture:0.,..ForestTerrainSettings::default()};
            for (height,expected) in [(1_f64.next_down(),WaterKind::Lake),(1.,WaterKind::Wetland),
                (1_f64.next_up(),WaterKind::Wetland),(3_f64.next_down(),WaterKind::Wetland),(3.,WaterKind::Wetland),
                (3_f64.next_up(),WaterKind::Dry)]{
                s.mean_elevation_m=height;
                let t=terrain(42,2000.,version,s);
                let original=t.sample(direction).unwrap();
                assert_eq!(original.elevation_m.to_bits(),height.to_bits());
                assert_eq!(original.water,expected);assert_eq!(t.water_kind(direction),Some(expected));
            }
            s.mean_elevation_m=2.;
            let moisture=terrain(42,2000.,version,s).sample(direction).unwrap().moisture;
            assert!(moisture>0.&&moisture<1.);
            for (threshold,expected) in [(moisture.next_down(),WaterKind::Wetland),(moisture,WaterKind::Wetland),
                (moisture.next_up(),WaterKind::Dry)]{
                s.wetland_min_moisture=threshold;
                let t=terrain(42,2000.,version,s);
                let original=t.sample(direction).unwrap();
                assert_eq!(original.moisture.to_bits(),moisture.to_bits());
                assert_eq!(original.water,expected);assert_eq!(t.water_kind(direction),Some(expected));
            }
        }
    }
}
// TERRAIN_WATER_QUERY_END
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

    fn selected(seed:u64,radius:f64)->ForestTerrain{
        let (size_id,face_resolution,graph_face_side,village_count,additional_links,vegetation_subdivisions)=match radius as u32{
            1000=>(0,131072,28,6,2,8),
            2000=>(1,262144,56,24,5,8),
            6250=>(2,1048576,128,120,16,11),
            _=>panic!("invalid regression radius"),
        };
        let recipe=SelectedPlanetRecipe{size_id,version:1,face_resolution,graph_face_side,village_count,
            additional_links,vegetation_subdivisions,biome_version:biome::BIOME_RECIPE_VERSION};
        ForestTerrain::with_selected_recipe(seed,radius,ForestTerrainSettings::default(),recipe).unwrap()
    }

    #[test]
    fn selected_dunes_preserve_legacy_exact_formula_hydrology_and_bounds(){
        let mut changed=0usize;
        let mut largest_change=0.0_f64;
        for radius in [1000.,2000.,6250.]{
            for seed in [42,95,237]{
                let legacy=ForestTerrain::new(seed,radius).unwrap();
                let live=selected(seed,radius);
                let s=legacy.settings();let (min,max)=s.elevation_bounds_m();
                for d in directions(1024){
                    let old=legacy.sample(d).unwrap();
                    let dir=old.direction;
                    // Original pre-selected code, including arithmetic order.
                    let historical=s.mean_elevation_m
                        + s.broad_amplitude_m*legacy.noise(&legacy.broad,dir,s.broad_wavelength_m)
                        + s.hill_amplitude_m*legacy.noise(&legacy.hill,dir,s.hill_wavelength_m)
                        + s.detail_amplitude_m*legacy.noise(&legacy.detail,dir,s.detail_wavelength_m);
                    assert_eq!(old.elevation_m.to_bits(),historical.to_bits());
                    let new=live.sample(d).unwrap();
                    assert!((min..=max).contains(&new.elevation_m));
                    assert_eq!(old.moisture.to_bits(),new.moisture.to_bits());
                    assert_eq!(old.water,new.water);
                    assert_eq!(old.water_surface_radius_m,new.water_surface_radius_m);
                    assert!(new.normal.is_finite()&&(new.normal.length()-1.).abs()<1e-12);
                    assert!((live.ground_radius_m(d).unwrap()-new.ground_radius_m).abs()<1e-10);
                    let difference=(new.elevation_m-old.elevation_m).abs();
                    assert!(difference<=2.*s.detail_amplitude_m+1e-10);
                    let influence=biome::dune_influence(seed,radius,dir,old.moisture,old.elevation_m,
                        s.lake_level_m,s.wetland_height_m,s.detail_amplitude_m);
                    if influence==0.{assert_eq!(old.elevation_m.to_bits(),new.elevation_m.to_bits());}
                    if difference>1e-9{
                        assert!(influence>0.&&old.water==WaterKind::Dry&&new.water==WaterKind::Dry);
                        changed+=1;largest_change=largest_change.max(difference);
                    }
                }
            }
        }
        // A selected relief feature must not degenerate into a palette-only
        // stub; actual sampled ground heights in the arid fields must differ.
        assert!(changed>0&&largest_change>0.02);
    }

    #[test]
    fn selected_relief_is_reproducible_and_continuous_across_cube_edges(){
        for radius in [1000.,2000.,6250.]{
            let a=selected(95,radius);let b=selected(95,radius);
            for (p,q) in [(DVec3::new(1.+1e-8,0.2,1.),DVec3::new(1.,0.2,1.+1e-8)),
                (DVec3::new(1.+1e-8,1.,1.),DVec3::new(1.,1.,1.+1e-8)),
                (DVec3::new(1e-8,-1.,0.),DVec3::new(-1e-8,-1.,0.))]{
                let p0=a.sample(p).unwrap();let q0=a.sample(q).unwrap();
                assert_eq!(p0,b.sample(p).unwrap());
                assert!((p0.ground_radius_m-q0.ground_radius_m).abs()<0.01);
                assert!(p0.normal.dot(q0.normal)>0.9998);
            }
        }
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
