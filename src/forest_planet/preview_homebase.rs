//! Local colliders for the *log house* exported by
//! art/claude-cozy/infrastructure/base/build.py, not the older open E81 hangar.
//! +Y up, -Z entrance. Coordinates are authored metres in Ground space.
use super::{BODY_RADIUS, DoorData, circle_rect};
use bevy::prelude::*;

pub(super) const MODEL: &str = "infrastructure/base/models/homebase";
pub(super) const DECK: f32 = 2.8;
pub(super) const TOE: f32 = -17.;
const JOIN: f32 = -7.;
const FOOT: f32 = -0.10;
pub(super) const ENTRY: [f32; 6] = [-1.76, 1.76, -0.32, FOOT, TOE, JOIN];

// Exact node pivots, Y rotations and local POSITION extrema (incl. handles)
// of Haustuer_0/1 and Schlafzimmertuer in homebase_lod0.glb. Side doors open
// onto a drop without a landing and remain shut as authored.
pub(super) const DOORS: &[DoorData] = &[
    DoorData {
        name: "Haustuer_0",
        hinge: [-1.33, 2.82, -5.20],
        closed_degrees: 0.,
        open_degrees: -1.72_f32.to_degrees(),
        leaf: [-0.0341, 1.244, 0.015, 2.285],
        depth: [-0.1476, 0.1476],
    },
    DoorData {
        name: "Haustuer_1",
        hinge: [1.33, 2.82, -5.20],
        closed_degrees: 0.,
        open_degrees: 1.72_f32.to_degrees(),
        leaf: [-1.244, 0.0341, 0.015, 2.285],
        depth: [-0.1476, 0.1476],
    },
    DoorData {
        name: "Schlafzimmertuer",
        hinge: [2.86, 2.82, 3.0],
        closed_degrees: 0.,
        open_degrees: 1.75_f32.to_degrees(),
        leaf: [-0.924, 0.0341, 0.015, 2.005],
        depth: [-0.1476, 0.1476],
    },
];

pub(super) fn support(p: Vec2) -> Option<f32> {
    if (TOE..JOIN).contains(&p.y) && p.x.abs() <= 1.995 {
        Some(FOOT + (DECK - FOOT) * ((p.y - TOE) / (JOIN - TOE)))
    } else if (JOIN..=7.12).contains(&p.y) && p.x.abs() <= 6.12 {
        Some(DECK)
    } else {
        None
    }
}

// Xmin, Xmax, Zmin, Zmax. Only solid parts intersecting the walking
// envelope. Keep passages under the gallery and past the workbench.
const INTERIOR: &[[f32; 4]] = &[
    [-5.62, -3.88, -6.08, -5.68], // logs
    [3.86, 5.04, -6.80, -5.66],   // COL_Lavatopf
    [-5.66, -5.20, -5.02, -4.12],
    [4.25, 5.51, -5.13, -4.37],
    [5.02, 5.55, 0.72, 2.77],   // bookcase
    [-4.88, -4.32, 1.87, 2.37], // ladder up to head height
    [-1.62, -1.36, 2.78, 3.04], // gallery post
    [-1.32, 1.32, 3.86, 5.47],  // hearth
    [-1.48, 1.48, 3.68, 4.22],  // mantel
    [-5.53, -1.49, 5.90, 6.63], // kitchen
    [-5.40, -3.40, 4.07, 4.90], // workbench
    [1.39, 1.92, 2.79, 3.01],   // bedroom opening
    [2.88, 5.66, 2.79, 3.01],
    [1.39, 1.51, 2.97, 6.66],
    [1.88, 2.96, 4.47, 6.56], // beds
    [4.28, 5.36, 4.47, 6.56],
    [3.30, 3.94, 6.06, 6.55],
    [4.42, 5.58, 3.02, 3.58],
];
const ROUND: &[(f32, f32, f32)] = &[
    (0., -1.25, 1.10), // globe
    (-4., 0.30, 0.66), // dining table and stools
    (-3.19, 0.85, 0.23),
    (-4.79, 0.89, 0.23),
    (-4.30, -0.63, 0.23),
    (4.75, 1.15, 0.54),
    (4.85, -0.45, 0.54),
    (4.98, 0.36, 0.27),
    (0.95, 3.02, 0.27), // cat basket
    (-4.10, -8.75, 0.52), // snowman below veranda
];

pub(super) fn blocked(p: Vec2) -> bool {
    let q = Vec2::new(p.x.abs(), p.y);
    let rect = |x0, x1, z0, z1| circle_rect(q, x0, x1, z0, z1, BODY_RADIUS);
    // Handrails at x=±2.10 continue across the veranda edge. The centre
    // stays open right through the ramp/deck seam.
    if rect(2.045, 2.155, TOE - 0.055, JOIN)
        || rect(2.045, 6.055, -7.055, -6.945)
        || rect(5.925, 6.035, -6.95, -5.55)
        || rect(2.24, 2.48, -6.80, -6.56)
        || rect(5.50, 5.80, -6.80, -6.50)
        || rect(1.30, 6.0, -5.68, -5.12)
        || rect(5.64, 6.00, -5.40, 6.82)
        || rect(0., 6.0, 6.64, 7.0)
    {
        return true;
    }
    // Flared masonry below the deck, never an invisible box across the
    // porch. The cellar door is a relief set against a solid foundation.
    if support(p).is_none()
        && (rect(2., 6.46, -7.46, 7.46)
            || rect(0., 2., 6.82, 7.46)
            || circle_rect(p, 3.35, 4.75, -7.70, -7., BODY_RADIUS)
            || circle_rect(p, 4.69, 6.01, -8.23, -7.67, BODY_RADIUS))
    {
        return true;
    }
    INTERIOR
        .iter()
        .any(|&[x0, x1, z0, z1]| circle_rect(p, x0, x1, z0, z1, BODY_RADIUS))
        || ROUND
            .iter()
            .any(|&(x, z, r)| p.distance_squared(Vec2::new(x, z)) < (r + BODY_RADIUS).powi(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_ramp_and_porch_have_a_continuous_central_lane() {
        for x in [-0.85, 0., 0.85] {
            for i in 0..=137 {
                let p = Vec2::new(x, TOE + i as f32 * 0.1);
                assert!(!blocked(p), "{p:?}");
                let expected = (FOOT + i as f32 * 0.029).min(DECK);
                assert!((support(p).unwrap() - expected).abs() < 1e-5);
            }
        }
        assert_eq!(support(Vec2::new(2.50, -11.)), None);
        for p in [
            (1.81, -12.),
            (2.36, -6.7),
            (3., -5.4),
            (4.45, -6.22),
            (0., -1.25),
            (-4.4, 4.5),
            (1.45, 4.),
            (5.82, -2.95),
            (-4.1, -8.75),
        ] {
            assert!(blocked(Vec2::from(p)), "{p:?}");
        }
        for p in [
            (2.4, 2.9),
            (2.4, 3.8),
            (-2.2, 4.6),
            (-4., 5.42),
            (3.1, -6.28),
        ] {
            assert!(!blocked(Vec2::from(p)), "{p:?}");
        }
    }
}
