//! Seat a rigid pair of tracks on the six *visible* support samples.
//! Inputs are already in the model's radial frame, centred on the paid pose.
//! The caller applies this correction only to the three scene instances.
use bevy::prelude::*;

/// Both models have two parallel tracks sampled at the front, middle and
/// rear axles. Find the lowest plane above every sample that touches both
/// tracks. This avoids averaging the chassis down through a raised snow edge.
/// On a slope the solution recovers the exact plane, with no yaw or XZ drift.
pub(crate) fn fit(pads: [Vec2; 6], heights: [f32; 6]) -> Option<Transform> {
    let mut samples: [(Vec2, f32); 6] = std::array::from_fn(|i| (pads[i], heights[i]));
    if samples
        .iter()
        .any(|(p, y)| !p.is_finite() || !y.is_finite())
    {
        return None;
    }
    // The configuration interleaves left/right, GLB wheels are side-major.
    samples.sort_unstable_by(|(a, _), (b, _)| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let dx = samples[5].0.x;
    let dz = samples[5].0.y;
    if dx <= 0. || dz <= 0. {
        return None;
    }
    for (i, (p, _)) in samples.iter().enumerate() {
        let expected = Vec2::new(if i < 3 { -dx } else { dx }, [-dz, 0., dz][i % 3]);
        if !p.abs_diff_eq(expected, 1e-5) {
            return None;
        }
    }

    // t is the height change over half a track. The minimum mounting height
    // of one side is max(front + t, middle, rear - t). Its minima form an
    // interval. The middle two endpoints of both intervals delimit all
    // minimizers of their sum, including disjoint intervals on uneven snow.
    let [fl, ml, rl, fr, mr, rr] = samples.map(|(_, y)| y);
    let bounds = |front: f32, middle: f32, rear: f32| {
        let low = middle.max(0.5 * (front + rear));
        [rear - low, low - front]
    };
    let [a, b] = bounds(fl, ml, rl);
    let [c, d] = bounds(fr, mr, rr);
    let mut ends = [a, b, c, d];
    ends.sort_unstable_by(f32::total_cmp);
    let t = (ends[1] + ends[2]) * 0.5;
    let left = ml.max(fl + t).max(rl - t);
    let right = mr.max(fr + t).max(rr - t);
    let y = (left + right) * 0.5;
    let up = Vec3::new((left - right) / (2. * dx), 1., -t / dz).try_normalize()?;
    // Minimal rotation from Y to up, retaining even very shallow slopes.
    let tilt = Quat::from_xyzw(up.z, 0., -up.x, 1. + up.y).normalize();
    y.is_finite()
        .then(|| Transform::from_xyz(0., y, 0.).with_rotation(tilt))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pads() -> [Vec2; 6] {
        std::array::from_fn(|i| {
            Vec2::new(
                if i % 2 == 0 { -0.52 } else { 0.52 },
                (i / 2) as f32 * 0.31 - 0.31,
            )
        })
    }

    #[test]
    fn level_and_compound_slopes_match_the_rotated_anchors_for_both_sizes() {
        for scale in [1., 3.] {
            let pads = pads().map(|p| p * scale);
            assert_eq!(fit(pads, [0.; 6]), Some(Transform::IDENTITY));
            for (sx, sz) in [(-0.02, 0.03), (0.079, -0.045), (0.00001, 0.)] {
                let plane = |x: f32, z: f32| sx * x + sz * z - 0.013;
                let pose = fit(pads, pads.map(|p| plane(p.x, p.y))).unwrap();
                for pad in pads {
                    let p = pose.transform_point(Vec3::new(pad.x, 0., pad.y));
                    assert!((plane(p.x, p.z) - p.y).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn every_combination_of_snow_steps_supports_both_tracks() {
        let pads = pads();
        for mask in 0..64 {
            let heights = std::array::from_fn(|i| if mask & (1 << i) != 0 { 0.15 } else { 0. });
            let pose = fit(pads, heights).unwrap();
            let n = pose.rotation * Vec3::Y;
            let mut touching = [false; 2];
            for (i, (pad, height)) in pads.into_iter().zip(heights).enumerate() {
                let gap = pose.translation.y - (n.x * pad.x + n.z * pad.y) / n.y - height;
                assert!(gap >= -1e-6);
                touching[i % 2] |= gap.abs() <= 1e-6;
            }
            assert_eq!(touching, [true; 2]);
            let reversed = [5, 3, 1, 4, 2, 0];
            assert_eq!(
                fit(reversed.map(|i| pads[i]), reversed.map(|i| heights[i])),
                Some(pose)
            );
        }
    }

    #[test]
    fn bad_or_partial_contact_data_never_produces_a_transform() {
        assert!(fit(pads(), [f32::NAN; 6]).is_none());
        assert!(fit([Vec2::ZERO; 6], [0.; 6]).is_none());
        let mut bad = pads();
        bad[1] = bad[0];
        assert!(fit(bad, [0.; 6]).is_none());
    }
}
