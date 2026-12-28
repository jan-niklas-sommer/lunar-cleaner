//! Local picking contract for the fictional woodland thaw interaction.
//! The caller supplies actual rendered surface contacts (not broad collision
//! proxy boxes) and the visible earth/snow height. Neither an occluded contact
//! nor a contact beyond the current tool's configured reach may thaw anything.

use bevy::math::{Vec2, Vec3};

/// Numerical resolution of the sampled continuous terrain, not a balance
/// value. A 12 mm sample also matches the earlier preview's terrain picker.
const TERRAIN_STEP_M: f32 = 0.012;
const MAX_TERRAIN_SAMPLES: usize = 5000;
const TERRAIN_REFINEMENT_STEPS: usize = 10;
const COINCIDENT_M: f32 = 0.0001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimRay {
    origin: Vec3,
    direction: Vec3,
    reach_m: f32,
}

impl AimRay {
    /// World-space camera origin, local viewing direction, and the actual
    /// configured reach (0.5 m for the starting breath in the current profile).
    pub fn new(origin: Vec3, forward: Vec3, reach_m: f32) -> Option<Self> {
        if !origin.is_finite() || !forward.is_finite() || !reach_m.is_finite() || reach_m <= 0. {
            return None;
        }
        let max_component = forward.abs().max_element();
        if max_component == 0. {
            return None;
        }
        let direction = (forward / max_component).try_normalize()?;
        if !(origin + direction * reach_m).is_finite() {
            return None;
        }
        Some(Self {
            origin,
            direction,
            reach_m,
        })
    }

    pub fn origin(self) -> Vec3 {
        self.origin
    }
    pub fn direction(self) -> Vec3 {
        self.direction
    }
    pub fn reach_m(self) -> f32 {
        self.reach_m
    }
    pub fn point_at(self, distance_m: f32) -> Vec3 {
        self.origin + self.direction * distance_m
    }
}

/// Stable local surface identity; the engine can use an entity ID or authored
/// patch ID. It must not be a shared identifier for both sides of a cabin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneKind {
    SnowSurface(u64),
    SolidBlocker,
}

/// Actual first-contact candidates from nearby render geometry only. Distance
/// is in meters along the normalized AimRay, not the camera's clip-space depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneHit {
    pub distance_m: f32,
    pub kind: SceneKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContactKind {
    GroundSnow,
    LocalSnow(u64),
    SolidBlocker,
    OutsidePatch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub point: Vec3,
    pub distance_m: f32,
    pub kind: ContactKind,
}

impl Contact {
    pub fn can_thaw(self) -> bool {
        matches!(
            self.kind,
            ContactKind::GroundSnow | ContactKind::LocalSnow(_)
        )
    }
}

/// Pick the earliest valid contact. Actual scene mesh candidates may be
/// unsorted; a solid contact wins a coincident tie. The height query returns
/// None outside the supported preview patch; invalid terrain fails closed.
/// Callers must supply the actual visible earth/snow surface (not the walking
/// support height which also includes authored cabin floors and stairs).
///
/// LocalSnow contacts retain 3D position and surface identity. Do not convert
/// these to an unrestricted XZ ground disc: only that local visible patch may
/// be affected. A ground contact is the only one eligible for the planet mask.
pub fn first_contact(
    ray: AimRay,
    mut surface_height: impl FnMut(Vec2) -> Option<f32>,
    scene_hits: impl IntoIterator<Item = SceneHit>,
) -> Option<Contact> {
    let mut local = None;
    let mut solid = None;
    for hit in scene_hits {
        if !hit.distance_m.is_finite() || hit.distance_m < 0. || hit.distance_m > ray.reach_m {
            continue;
        }
        let kind = match hit.kind {
            SceneKind::SnowSurface(id) => ContactKind::LocalSnow(id),
            SceneKind::SolidBlocker => ContactKind::SolidBlocker,
        };
        let contact = Contact {
            point: ray.point_at(hit.distance_m),
            distance_m: hit.distance_m,
            kind,
        };
        if kind == ContactKind::SolidBlocker {
            solid = nearest(solid, contact);
        } else {
            local = nearest(local, contact);
        }
    }
    let scene = combine(local, solid);
    // Search terrain only up to the nearest scene hit (with a tiny coincidence
    // window). A nearer scene blocker stops the continuous search immediately.
    let stop = scene.map_or(ray.reach_m, |hit| {
        (hit.distance_m + COINCIDENT_M).min(ray.reach_m)
    });
    let terrain = terrain_contact(ray, stop, &mut surface_height);
    combine(scene, terrain)
}

/// Only a visible, supported local snow contact within configured reach.
pub fn pick_thaw_surface(
    ray: AimRay,
    surface_height: impl FnMut(Vec2) -> Option<f32>,
    scene_hits: impl IntoIterator<Item = SceneHit>,
) -> Option<Contact> {
    first_contact(ray, surface_height, scene_hits).filter(|c| c.can_thaw())
}

fn priority(kind: ContactKind) -> (u8, u64) {
    match kind {
        ContactKind::OutsidePatch => (0, 0),
        ContactKind::SolidBlocker => (1, 0),
        ContactKind::LocalSnow(id) => (2, id),
        ContactKind::GroundSnow => (3, 0),
    }
}

fn nearest(old: Option<Contact>, next: Contact) -> Option<Contact> {
    let Some(old) = old else {
        return Some(next);
    };
    if next.distance_m < old.distance_m
        || (next.distance_m == old.distance_m && priority(next.kind) < priority(old.kind))
    {
        Some(next)
    } else {
        Some(old)
    }
}

fn combine(a: Option<Contact>, b: Option<Contact>) -> Option<Contact> {
    match (a, b) {
        (Some(a), Some(b)) => {
            if (a.distance_m - b.distance_m).abs() <= COINCIDENT_M && a.can_thaw() != b.can_thaw() {
                Some(if a.can_thaw() { b } else { a })
            } else {
                nearest(Some(a), b)
            }
        }
        (a, b) => a.or(b),
    }
}
enum SurfaceSample {
    Above,
    Inside,
    Outside,
}

fn sample(
    ray: AimRay,
    distance: f32,
    surface_height: &mut impl FnMut(Vec2) -> Option<f32>,
) -> SurfaceSample {
    let point = ray.point_at(distance);
    match surface_height(Vec2::new(point.x, point.z)) {
        Some(y) if y.is_finite() && point.y > y => SurfaceSample::Above,
        Some(y) if y.is_finite() => SurfaceSample::Inside,
        _ => SurfaceSample::Outside,
    }
}

fn terrain_contact(
    ray: AimRay,
    stop: f32,
    surface_height: &mut impl FnMut(Vec2) -> Option<f32>,
) -> Option<Contact> {
    let make = |distance_m, kind| Contact {
        point: ray.point_at(distance_m),
        distance_m,
        kind,
    };
    match sample(ray, 0., surface_height) {
        SurfaceSample::Outside => return Some(make(0., ContactKind::OutsidePatch)),
        // Camera embedded in terrain must not clear its way through terrain.
        SurfaceSample::Inside => return Some(make(0., ContactKind::SolidBlocker)),
        SurfaceSample::Above => {}
    }
    if stop == 0. {
        return None;
    }
    let n = (stop / TERRAIN_STEP_M).ceil() as usize;
    // Do not silently coarsen sampling when invalid/oversized reach arrives.
    // Current wider profile ranges are within the safe local patch budget.
    if n > MAX_TERRAIN_SAMPLES {
        return Some(make(0., ContactKind::OutsidePatch));
    }
    let n = n.max(1);
    let mut previous = 0.;
    for i in 1..=n {
        let distance = if i == n {
            stop
        } else {
            stop * i as f32 / n as f32
        };
        let status = sample(ray, distance, surface_height);
        if matches!(status, SurfaceSample::Above) {
            previous = distance;
            continue;
        }
        // Refine from previous known free point to the first non-free
        // sampled interval. Keep the final point on the contact side.
        let mut low = previous;
        let mut high = distance;
        let mut high_status = status;
        for _ in 0..TERRAIN_REFINEMENT_STEPS {
            let mid = low + (high - low) * 0.5;
            match sample(ray, mid, surface_height) {
                SurfaceSample::Above => low = mid,
                other => {
                    high = mid;
                    high_status = other;
                }
            }
        }
        let kind = match high_status {
            SurfaceSample::Inside => ContactKind::GroundSnow,
            SurfaceSample::Outside => ContactKind::OutsidePatch,
            SurfaceSample::Above => unreachable!(),
        };
        return Some(make(high, kind));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flat(_: Vec2) -> Option<f32> {
        Some(0.)
    }
    fn ray(origin: Vec3, forward: Vec3, reach: f32) -> AimRay {
        AimRay::new(origin, forward, reach).unwrap()
    }
    fn snow(d: f32, id: u64) -> SceneHit {
        SceneHit {
            distance_m: d,
            kind: SceneKind::SnowSurface(id),
        }
    }
    fn blocker(d: f32) -> SceneHit {
        SceneHit {
            distance_m: d,
            kind: SceneKind::SolidBlocker,
        }
    }

    #[test]
    fn exact_half_metre_limit_and_wider_configured_profile() {
        let down = Vec3::NEG_Y * 100.;
        assert!(pick_thaw_surface(ray(Vec3::Y * 0.5001, down, 0.5), flat, []).is_none());
        let exactly = pick_thaw_surface(ray(Vec3::Y * 0.5, down, 0.5), flat, []).unwrap();
        assert_eq!(exactly.distance_m, 0.5);
        assert!(exactly.point.y.abs() < 1e-5);
        let hit = pick_thaw_surface(ray(Vec3::Y * 4., down, 6.), flat, []).unwrap();
        assert!((hit.distance_m - 4.).abs() < 0.0001);
        assert_eq!(hit.kind, ContactKind::GroundSnow);
    }

    #[test]
    fn near_cabin_snow_and_solid_wall_prevent_far_side_contact() {
        let r = ray(Vec3::new(0., 2., 0.), Vec3::X, 10.);
        let near = pick_thaw_surface(r, flat, [snow(6., 22), snow(2., 11)]).unwrap();
        assert_eq!(near.kind, ContactKind::LocalSnow(11));
        assert_eq!(near.point, Vec3::new(2., 2., 0.));
        assert!(pick_thaw_surface(r, flat, [snow(6., 22), blocker(1.)]).is_none());
        assert!(pick_thaw_surface(r, flat, [snow(2., 11), blocker(2.)]).is_none());
    }

    #[test]
    fn grounded_visible_surface_obeys_first_contact() {
        let r = ray(Vec3::new(0., 2., 0.), Vec3::new(1., -1., 0.), 10.);
        let ground = first_contact(r, flat, [snow(8., 22)]).unwrap();
        assert_eq!(ground.kind, ContactKind::GroundSnow);
        let front = first_contact(r, flat, [snow(1., 11)]).unwrap();
        assert_eq!(front.kind, ContactKind::LocalSnow(11));
        let hill = |p: Vec2| Some(if p.x > 0.8 && p.x < 1.6 { 2.5 } else { 0. });
        let uphill = first_contact(r, hill, [snow(7., 22)]).unwrap();
        assert_eq!(uphill.kind, ContactKind::GroundSnow);
        assert!(uphill.point.x <= 0.801);
    }

    #[test]
    fn outside_patch_and_bad_input_fail_closed() {
        let r = ray(Vec3::Y, Vec3::X, 4.);
        let bounded = |p: Vec2| (p.x < 1.).then_some(0.);
        let cut = first_contact(r, bounded, [snow(3., 22)]).unwrap();
        assert_eq!(cut.kind, ContactKind::OutsidePatch);
        assert!(pick_thaw_surface(r, bounded, [snow(3., 22)]).is_none());
        assert!(
            pick_thaw_surface(
                r,
                flat,
                [snow(f32::NAN, 22), snow(-0.2, 22), snow(4.0002, 22)]
            )
            .is_none()
        );
        assert!(AimRay::new(Vec3::ZERO, Vec3::ZERO, 1.).is_none());
        assert!(AimRay::new(Vec3::ZERO, Vec3::X, f32::NAN).is_none());
        assert!(pick_thaw_surface(ray(Vec3::NEG_Y, Vec3::Y, 4.), flat, [snow(2., 22)]).is_none());
    }

    #[test]
    fn scene_limit_exact_and_occluded_ties_deterministic() {
        let r = ray(Vec3::Y, Vec3::X, 0.5);
        assert!(pick_thaw_surface(r, flat, [snow(0.50001, 2)]).is_none());
        let hit = pick_thaw_surface(r, flat, [snow(0.5, 3), snow(0.5, 2)]).unwrap();
        assert_eq!(hit.kind, ContactKind::LocalSnow(2));
        let hit2 = pick_thaw_surface(r, flat, [snow(0.5, 2), snow(0.5, 3)]).unwrap();
        assert_eq!(hit, hit2);
        let a = snow(0.49982, 9);
        let b = snow(0.49991, 2);
        let c = snow(0.5, 1);
        assert_eq!(
            pick_thaw_surface(r, flat, [a, b, c]),
            pick_thaw_surface(r, flat, [c, b, a])
        );
        assert_eq!(
            pick_thaw_surface(r, flat, [c, b, a]).unwrap().kind,
            ContactKind::LocalSnow(9)
        );
        assert!(pick_thaw_surface(r, flat, [blocker(0.5), snow(0.5, 2)]).is_none());
    }
}
