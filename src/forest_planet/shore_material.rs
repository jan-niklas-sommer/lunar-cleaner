//! Static sediment masks for the preview. Only the existing wet samples
//! contribute. The material never classifies a sample as water or moves it.
use super::{CELLS, STEP_M, Sample, grain, smooth};

/// Linear gravel, sand, clay/silt and organic fractions. The remainder is
/// the dry E257 blend. Evaluate on the shared field, before splitting tiles.
pub(super) fn weights(field: &[Sample], k: usize) -> [f32; 4] {
    let Sample { p, water } = field[k];
    let (depth, contact) = if let Some(level) = water {
        ((level - p.y).max(0.0), 1.0)
    } else {
        // Fade above the actual lake on a low bank. Keep the kernel local
        // so a nearby cliff or a disconnected depression stays dry.
        let stride = CELLS + 1;
        let (x, z) = (k % stride, k / stride);
        let mut contact = 0.0_f32;
        for row in z.saturating_sub(3)..=(z + 3).min(CELLS) {
            for col in x.saturating_sub(3)..=(x + 3).min(CELLS) {
                let s = field[row * stride + col];
                let Some(level) = s.water else { continue };
                let d2 = (p.x - s.p.x).powi(2) + (p.z - s.p.z).powi(2);
                // Same tangent-plane projection as clipped_water_triangle.
                let r = crate::RADIUS as f32;
                let local = (level + r)
                    * ((r * r + s.p.x * s.p.x + s.p.z * s.p.z) / (r * r + p.x * p.x + p.z * p.z))
                        .sqrt()
                    - r;
                let height_fade = 1.0 - smooth(0.03, 0.73, p.y - local);
                let reach = 1.0 - smooth(0.0, 3.5 * STEP_M, d2.sqrt());
                contact = contact.max(height_fade * reach);
            }
        }
        if contact == 0.0 {
            return [0.0; 4];
        }
        (0.0, contact)
    };

    // Broad gravel bars, smaller pockets of detritus in the shallows,
    // a warmer sand shelf and fine silt settling at depth. These mask
    // curves describe pigments only, independent of dynamic E251 wetness.
    let bar = grain(p.x + 39.4, p.z - 81.7, 7.3);
    let pockets = grain(p.x - 12.6, p.z + 75.1, 2.8);
    let deep = smooth(0.25, 1.65, depth);
    let fringe = 1.0 - smooth(0.0, 0.4, depth);
    let gravel = smooth(0.19, 0.79, 0.72 * bar + 0.28 * pockets);
    let litter = smooth(0.34, 0.86, pockets) * fringe;
    let coverage = contact * (1.0 - (1.0 - contact) * (1.0 - pockets) * 0.57);
    let raw = [
        (0.09 + 0.91 * gravel) * (1.0 - 0.82 * deep),
        (0.12 + 0.76 * (1.0 - gravel)) * (1.0 - 0.62 * fringe),
        0.06 + 0.92 * deep + 0.40 * fringe * (1.0 - gravel),
        0.92 * litter,
    ];
    // Reserve a few ulps for rounding so even a fully submerged vertex
    // has a nonnegative dry remainder in the shader.
    let scale = coverage.min(1.0 - 4.0 * f32::EPSILON) / raw.iter().sum::<f32>();
    raw.map(|w| w * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::{Vec2, Vec3};

    fn flat_field() -> Vec<Sample> {
        (0..(CELLS + 1).pow(2))
            .map(|k| Sample {
                p: Vec3::new(
                    (k % (CELLS + 1)) as f32 * STEP_M,
                    0.0,
                    (k / (CELLS + 1)) as f32 * STEP_M,
                ),
                water: None,
            })
            .collect()
    }

    #[test]
    fn bank_fades_without_row_wrap_or_cliff_bleed() {
        let mut field = flat_field();
        field[CELLS].water = Some(0.0);
        let sum = |w: [f32; 4]| w.iter().sum::<f32>();
        let bank = sum(weights(&field, CELLS - 1));
        assert!(bank > sum(weights(&field, CELLS - 2)) && bank < 1.0);
        assert_eq!(weights(&field, CELLS + 1), [0.0; 4]);
        assert_eq!(weights(&field, CELLS - 4), [0.0; 4]);
        field[CELLS - 1].p.y = 2.0;
        assert_eq!(weights(&field, CELLS - 1), [0.0; 4]);
        field[CELLS].p.y = -2.0;
        let deep = weights(&field, CELLS);
        assert!(deep[2] > deep[0] && deep[3] == 0.0);
    }

    #[test]
    fn seed42_thaw_keeps_lake_anchors_and_sediment() {
        let mut patch = crate::Patch::new(crate::default_up());
        let mut field = flat_field();
        let k = (CELLS + 1) * (CELLS / 2) + CELLS / 2;
        let x = -70.0;
        let z = [-90.0, -105.0]
            .into_iter()
            .find(|&z| patch.water_height(x, z).is_some())
            .unwrap();
        let sample = |patch: &crate::Patch| Sample {
            p: Vec3::new(x, patch.height(x, z), z),
            water: patch.water_height(x, z),
        };
        let before = sample(&patch);
        field[k] = before;
        let w = weights(&field, k);
        assert!(w.iter().all(|&a| (0.0..=1.0).contains(&a)));
        assert!((1.0 - 1e-6..=1.0).contains(&w.iter().sum::<f32>()));
        assert!(patch.heat(Vec2::new(x, z), 0.25, 255) > 0.0);
        field[k] = sample(&patch);
        assert_eq!(before.p, field[k].p);
        assert_eq!(before.water, field[k].water);
        assert_eq!(w, weights(&field, k));
    }
}
