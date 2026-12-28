//! One compact spherical filter for both opaque snow surfaces. Integrate the
//! original partial frost bytes over their own solid angles; no brush centre,
//! guessed circle, or camera-dependent radius enters the reconstruction.
use crate::thaw::{FrostCell, FrostSurface};
use bevy::math::DVec3;
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Deposit {
    point: DVec3,
    mass: f64,
    loss: f64,
}

#[derive(Default)]
pub(super) struct Shoulder {
    bins: HashMap<[i32; 3], Vec<Deposit>>,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    // Positive on the snow side. The level, not opacity, clips triangles.
    pub level: f64,
    pub depth: f64,
    pub slope: DVec3,
}

impl Sample {
    pub const FULL: Self = Self {
        level: 0.53,
        depth: 1.,
        slope: DVec3::ZERO,
    };
}

// ~1.8 cm standard deviation; support fits inside the existing search halo.
// The fourth-power radial kernel has zero first and second derivatives at
// its support boundary. Its integral on a sphere in chord coordinates is
// exactly PI * R^2 / 5. All distances and gradients use reference metres.
pub(super) const R: f64 = 0.063;
fn bin(p: DVec3) -> [i32; 3] {
    (p / (2. * R)).floor().as_ivec3().to_array()
}

impl Shoulder {
    pub fn add(&mut self, frost: &FrostSurface, id: FrostCell, depth: u8) {
        if depth == 255 {
            return;
        }
        let Some(dir) = frost.cell_direction(id) else {
            return;
        };
        let Some(area) = frost.cell_area_m2(id) else {
            return;
        };
        let point = dir * frost.radius_m();
        let loss = 1. - depth as f64 / 255.;
        let mass = area * loss * (5. / (std::f64::consts::PI * R * R));
        let [x0, y0, z0] = bin(point - DVec3::splat(R));
        let [x1, y1, z1] = bin(point + DVec3::splat(R));
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    self.bins
                        .entry([x, y, z])
                        .or_default()
                        .push(Deposit { point, mass, loss });
                }
            }
        }
    }

    pub fn at(&self, p: DVec3) -> Sample {
        let Some(deposits) = self.bins.get(&bin(p)) else {
            return Sample::FULL;
        };
        let mut removed = 0.;
        let mut slope = DVec3::ZERO;
        let mut peak: f64 = 0.;
        let mut clear = 0.;
        for c in deposits {
            let d = p - c.point;
            let u = 1. - d.length_squared() / (R * R);
            if u <= 0. {
                continue;
            }
            let w = c.mass * u * u * u;
            removed += w * u;
            if c.loss == 1. {
                clear += w * u;
            }
            peak = peak.max(c.loss);
            slope += d * w;
        }
        if removed <= 1e-10 {
            return Sample::FULL;
        }
        // A partial-only depression always retains an opaque floor. Opening
        // requires both a majority of removed mass AND settled zero bytes.
        let level = (0.53 - removed).max(0.20 - clear);
        let x = (1. - removed / (0.53 * peak)).clamp(0., 1.);
        let h = (1. - peak) + peak * x * x * (3. - 2. * x);
        let depth = if level <= 0. {
            0.
        } else {
            h.max((level * 0.012).min(1. / 255.))
        };
        Sample {
            level,
            depth,
            slope: slope * (8. * 6. * x * (1. - x) / (R * R * 0.53)),
        }
    }
}

/// Clip a triangle to its positive scalar half-space, retaining winding.
/// Choose the same interpolation order on the neighbouring reversed edge.
/// A generated vertex lies exactly on the fixed earth, closing the coating.
pub(super) fn clip<P: Copy>(
    p: [P; 3],
    values: [Sample; 3],
    lerp: impl Fn(P, P, f64) -> P,
    mut emit: impl FnMut(P, f64),
) {
    for i in 0..3 {
        let j = (i + 1) % 3;
        let a = values[i].level;
        let b = values[j].level;
        if a > 0. {
            emit(p[i], values[i].depth);
        }
        if (a > 0.) != (b > 0.) {
            let (lo, hi) = if a > 0. { (j, i) } else { (i, j) };
            let t = -values[lo].level / (values[hi].level - values[lo].level);
            emit(lerp(p[lo], p[hi], t), 0.);
        }
    }
}
