//! E108: coast water derives exclusively from the frozen volume profile and
//! actual released columns. Water is not ice, terrain support or a new ledger
//! source. Walking always uses the real signed bed including underwater;
//! vehicles may apply their own configured ford/clearance against this sample.
use super::volume_round::VolumeSurfaceSample;
use crate::balancing::strata::WorldProfile;
use bevy::math::DVec3;

mod fx;
mod render;
mod review;
mod runoff_review;
pub use render::CoastPlugin;
pub(crate) use review::step as review_step;

/// Strictly positive water depth, relative to the *actual* exposed bed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterSample {
    pub water_radius_m: f64,
    pub depth_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterTraversal {
    Dry,
    Wading,
    Submerged,
}

/// Read-only eligibility shared by render, vegetation and vehicle traversal.
/// Only a fully cleared column may receive water; a single remaining
/// millimeter still excludes it. The protected start corridor is always dry,
/// even if a playtest raises the coastline level in its frozen TOML.
pub fn water_sample(
    profile: &WorldProfile,
    start_direction: DVec3,
    direction: DVec3,
    surface: &VolumeSurfaceSample,
) -> Option<WaterSample> {
    if surface.remaining_m != 0.0
        || surface.material.is_some()
        || !surface.ground_radius_m.is_finite()
        || surface.ground_radius_m <= 0.0
        || !surface.outer_radius_m.is_finite()
        || (surface.outer_radius_m - surface.ground_radius_m).abs() > 1e-6
    {
        return None;
    }
    let spec = CoastSpec::from_profile(profile, start_direction)?;
    let dir = direction.try_normalize()?;
    if !dir.is_finite() || spec.protected(dir) {
        return None;
    }
    let depth_m = spec.sea_radius_m - surface.ground_radius_m;
    if depth_m > 0.0 && depth_m.is_finite() {
        Some(WaterSample {
            water_radius_m: spec.sea_radius_m,
            depth_m,
        })
    } else {
        None
    }
}

/// Presentation ownership shared by E108/E110. Actual confirmed contact
/// validation remains with E110; this only chooses the near-shore vapour
/// variant so a material fracture and a coast steam event cannot double up.
pub(crate) fn coastal_steam_eligible(
    profile: &WorldProfile,
    start_direction: DVec3,
    direction: DVec3,
    surface: &VolumeSurfaceSample,
    patch_m3: f64,
) -> bool {
    let Some(spec) = CoastSpec::from_profile(profile, start_direction) else {
        return false;
    };
    let Some(dir) = direction.try_normalize() else {
        return false;
    };
    patch_m3.is_finite()
        && patch_m3 > 0.0008
        && surface.removed_m.is_finite()
        && surface.removed_m > 0.0
        && surface.ground_radius_m.is_finite()
        && surface.ground_radius_m > 0.0
        && surface.outer_radius_m.is_finite()
        && surface.outer_radius_m >= surface.ground_radius_m
        && surface.ground_radius_m <= spec.sea_radius_m + 0.55
        && dir.is_finite()
        && !spec.protected(dir)
}

/// No new hazard, buoyancy, drowning, teleport, or tool disable. Walking
/// characters move on the actual exposed terrain and can walk back ashore.
/// The local status simply distinguishes feet versus camera immersion.
pub fn water_traversal(
    water: Option<WaterSample>,
    foot_radius_m: f64,
    eye_height_m: f64,
) -> WaterTraversal {
    let Some(water) = water else {
        return WaterTraversal::Dry;
    };
    if !foot_radius_m.is_finite()
        || !eye_height_m.is_finite()
        || eye_height_m < 0.0
        || !water.water_radius_m.is_finite()
        || !water.depth_m.is_finite()
        || water.depth_m <= 0.0
        || foot_radius_m >= water.water_radius_m
    {
        return WaterTraversal::Dry;
    }
    if foot_radius_m + eye_height_m <= water.water_radius_m {
        WaterTraversal::Submerged
    } else {
        WaterTraversal::Wading
    }
}

#[derive(Clone, Copy)]
struct CoastSpec {
    reference_radius_m: f64,
    sea_radius_m: f64,
    starter: DVec3,
    protected_radius_m: f64,
}
impl CoastSpec {
    fn from_profile(profile: &WorldProfile, start_direction: DVec3) -> Option<Self> {
        let starter = start_direction.try_normalize()?;
        let reference_radius_m = profile.radius_m;
        let sea_radius_m = reference_radius_m + profile.strata.relief.kueste_hoehe_m;
        let protected_radius_m = profile.strata.relief.start_korridor_radius_m;
        if !reference_radius_m.is_finite()
            || reference_radius_m <= 0.0
            || !sea_radius_m.is_finite()
            || sea_radius_m <= 0.0
            || !starter.is_finite()
            || !protected_radius_m.is_finite()
            || protected_radius_m < 0.0
        {
            return None;
        }
        Some(Self {
            reference_radius_m,
            sea_radius_m,
            starter,
            protected_radius_m,
        })
    }
    fn protected(self, dir: DVec3) -> bool {
        dir.distance(self.starter) * self.reference_radius_m <= self.protected_radius_m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{MaterialId, WorldSeed},
        },
        planet::volume_round::VolumeSurfaceSample,
    };

    fn profile() -> WorldProfile {
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("bundled coast profile missing");
        };
        strata.freeze(WorldSeed(42), &values.welt).unwrap()
    }
    fn released(profile: &WorldProfile, depth_below_sea: f64) -> VolumeSurfaceSample {
        let bed = profile.radius_m + profile.strata.relief.kueste_hoehe_m - depth_below_sea;
        VolumeSurfaceSample {
            ground_radius_m: bed,
            outer_radius_m: bed,
            remaining_m: 0.0,
            removed_m: 1.0,
            material: None,
            normal: DVec3::X,
        }
    }

    #[test]
    fn only_exposed_low_ground_outside_start_has_water() {
        let p = profile();
        let mut sample = released(&p, 1.0);
        let wet = water_sample(&p, DVec3::Y, DVec3::X, &sample).unwrap();
        assert_eq!(wet.depth_m, 1.0);
        assert!(water_sample(&p, DVec3::Y, DVec3::Y, &sample).is_none());
        let next_to_start = (DVec3::Y + DVec3::X * (1.0 / p.radius_m)).normalize();
        assert!(water_sample(&p, DVec3::Y, next_to_start, &sample).is_none());
        sample.remaining_m = 0.001;
        sample.outer_radius_m += 0.001;
        sample.material = Some(MaterialId::Ice);
        assert!(water_sample(&p, DVec3::Y, DVec3::X, &sample).is_none());
        sample = released(&p, -0.01);
        assert!(water_sample(&p, DVec3::Y, DVec3::X, &sample).is_none());
        sample = released(&p, 2.0);
        assert!(water_sample(&p, DVec3::Y, DVec3::ZERO, &sample).is_none());
        sample.ground_radius_m = f64::NAN;
        assert!(water_sample(&p, DVec3::Y, DVec3::X, &sample).is_none());
    }

    #[test]
    fn coast_variant_only_owns_positive_hot_near_shore_contacts() {
        let p = profile();
        let mut sample = released(&p, 0.2);
        assert!(coastal_steam_eligible(
            &p,
            DVec3::Y,
            DVec3::X,
            &sample,
            0.001
        ));
        assert!(!coastal_steam_eligible(
            &p,
            DVec3::Y,
            DVec3::X,
            &sample,
            0.0007
        ));
        assert!(!coastal_steam_eligible(
            &p,
            DVec3::Y,
            DVec3::Y,
            &sample,
            0.001
        ));
        sample = released(&p, -0.7);
        assert!(!coastal_steam_eligible(
            &p,
            DVec3::Y,
            DVec3::X,
            &sample,
            0.001
        ));
        sample = released(&p, 0.2);
        sample.removed_m = 0.;
        assert!(!coastal_steam_eligible(
            &p,
            DVec3::Y,
            DVec3::X,
            &sample,
            0.001
        ));
    }

    #[test]
    fn underwater_status_has_no_effect_on_bed_or_navigation() {
        let p = profile();
        let sample = released(&p, 2.5);
        let water = water_sample(&p, DVec3::Y, DVec3::X, &sample).unwrap();
        assert_eq!(
            water_traversal(Some(water), sample.ground_radius_m, 1.7),
            WaterTraversal::Submerged
        );
        assert_eq!(
            water_traversal(Some(water), water.water_radius_m - 0.5, 1.7),
            WaterTraversal::Wading
        );
        assert_eq!(
            water_traversal(Some(water), water.water_radius_m + 0.1, 1.7),
            WaterTraversal::Dry
        );
        assert_eq!(
            water_traversal(None, sample.ground_radius_m, 1.7),
            WaterTraversal::Dry
        );
        assert_eq!(sample.outer_radius_m, sample.ground_radius_m);
    }
}
