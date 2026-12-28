//! E281 measured original art/vegetation anchor geometry shared by both
//! forest entries. The stdlib source-GLB audit is the provenance; this is
//! display data, never a contact or object-mark authority.
use bevy::prelude::*;

pub const ICE_CONE_RADIUS_M: f32 = 0.060;
pub const ICE_LENGTH_MIN_M: f32 = 0.22;
pub const ICE_LENGTH_SPAN_M: f32 = 0.23;
// Rooted woody trunk shell + nonsteppable buttress contacts measured directly
// from the approved original art/vegetation GLBs (all three LODs). Each
// ice entry is the measured base center XYZ and supported disk radius in m,
// including the small actual embed. Broadleaf contact exists only on LOD0;
// its lower-detail leaves are materially different. See tree-anchor CPU audit.
pub const TREES: &[(&str, f32, bool, &[[f32; 4]])] = &[
    (
        "conifers/pine_a",
        0.16,
        false,
        &[
            [1.575, 0.8992, -0.07, 0.039],
            [-0.525, 1.015, 1.295, 0.039],
            [-0.7, 0.8223, -1.015, 0.039],
        ],
    ),
    (
        "conifers/pine_b",
        0.24,
        false,
        &[
            [1.82, 3.015, 0.175, 0.039],
            [-0.945, 2.8688, 1.505, 0.039],
            [-0.735, 2.2373, -1.26, 0.039],
        ],
    ),
    (
        "conifers/pine_sparse",
        0.17,
        false,
        &[
            [1.085, 2.6629, 0.385, 0.039],
            [-0.63, 2.55, 0.665, 0.039],
            [-0.35, 2.4637, -1.015, 0.039],
        ],
    ),
    (
        "trees/birch_a",
        0.27,
        true,
        &[
            [0.84, 2.7595, 0., 0.03],
            [-0.735, 2.6445, 0.63, 0.039],
            [-1.085, 2.3053, -0.035, 0.039],
        ],
    ),
    (
        "trees/birch_b",
        0.41,
        true,
        &[
            [1.645, 3.3398, 0.525, 0.039],
            [-1.19, 3.1609, 1.015, 0.039],
            [0.28, 3.951, -1.68, 0.039],
        ],
    ),
    (
        "trees/broadleaf_canopy",
        0.53,
        true,
        &[
            [2.765, 2.9052, 0.455, 0.039],
            [-1.47, 2.7962, 1.61, 0.039],
            [-0.14, 3.379, -2.52, 0.039],
        ],
    ),
    ("trees/dead_tree", 0.44, false, &[]),
];

/// Exact same opaque authored ice look used in the existing local preview.
pub fn ice_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb(0.67, 0.85, 0.94),
        perceptual_roughness: 0.31,
        metallic: 0.08,
        ..default()
    }
}
/// Bevy cone's centered +Y tip is rotated downward; base remains at `base`
/// as the vertical length retracts. Width stays at measured support radius.
pub fn hanging_transform(base: Vec3, radius: f32, length: f32, fraction: f32) -> Transform {
    let h = length * fraction;
    Transform::from_translation(base - Vec3::Y * h * 0.5)
        .with_rotation(Quat::from_rotation_x(std::f32::consts::PI))
        .with_scale(Vec3::new(
            radius / ICE_CONE_RADIUS_M,
            h,
            radius / ICE_CONE_RADIUS_M,
        ))
}
