//! E260. Original volumetric strokes for the visor and the stone edge.
//! Sample the current impulse directly, with no simulation or retained trail.
use super::volume::{Jet, Sculpt};
use bevy::prelude::*;

pub(super) fn emit(m: &mut Sculpt, j: &Jet) {
    let span = j.start.distance(j.end);
    if !span.is_finite() || span <= f32::EPSILON || j.alpha <= 0. || j.radius <= 0. {
        return;
    }
    match j.row {
        0 => breath(m, j, j.radius.min(span * 0.155)),
        1 => sparks(m, j, j.radius.min(span * 0.27)),
        _ => {}
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn breath(m: &mut Sculpt, j: &Jet, r: f32) {
    // The leading billow opens first. Smaller, unevenly spaced lobes
    // peel away from it instead of forming a train of identical spheres.
    let motion = if j.reduced { 0.48 } else { 1. };
    let normal = j.normal.unwrap_or(-j.dir);
    let tangent = j
        .side
        .reject_from_normalized(normal)
        .try_normalize()
        .unwrap_or_else(|| j.up.reject_from_normalized(normal).normalize_or(j.side));
    let rise = Vec3::Y.reject_from_normalized(normal);
    let detail = j.quality > 1 && !j.reduced;
    for (i, (delay, drift, size)) in [(0., 1., 1.), (0.068, -1., 0.84), (0.158, 0.55, 0.65)]
        .into_iter()
        .enumerate()
    {
        let t = (j.age + 0.046 - delay) / 0.46;
        if !(0.0..1.0).contains(&t) || t == 0. {
            continue;
        }
        let bloom = smooth(t / 0.66);
        let fade = smooth(t / 0.15) * (1. - smooth((t - 0.56) / 0.44));
        let opacity = j.alpha * fade;
        let radius = r * size * (0.21 + 0.73 * bloom + 0.21 * t);
        let bank = if j.normal.is_some() {
            smooth((t - 0.45) / 0.4)
        } else {
            0.
        };
        let path = (t * (1.6 - 0.6 * t)).min(1.);
        let wobble = (t * 5.2 + i as f32 * 2.1).sin() * motion;
        let mut center = j.start.lerp(j.end, path)
            + j.side * (radius * drift * (0.32 + 0.19 * wobble))
            + j.up * (radius * (0.18 * wobble + 0.41 * t));
        // Turn aside before the first surface, leaving the cleared centre
        // visible. The same normal works at slopes and vertical walls.
        if bank > 0. {
            let skirt = j.end
                + tangent * (drift * r * (0.7 + 0.94 * bank))
                + normal * (radius * 0.86)
                + rise * (r * t * motion);
            center = center.lerp(skirt, bank);
        }
        let roll = 0.41 * wobble;
        let (s, c) = roll.sin_cos();
        let wide = (j.side * c + j.up * s) * radius;
        let high = (j.up * c - j.side * s) * radius;
        let deep = j.dir * (radius * (1.34 - 0.56 * bloom));
        m.oval(
            center,
            wide,
            high * 0.79,
            deep,
            [0.61, 0.82, 0.98, 0.26 * opacity],
        );
        if i < 2 || detail {
            m.oval(
                center + high * 0.38 + wide * (0.33 * drift),
                wide * 0.72,
                high * 0.68,
                deep * 0.81,
                [0.90, 0.98, 1., 0.32 * opacity],
            );
        }
        if i < 2 && j.quality >= 3 && !j.reduced {
            m.oval(
                center - wide * (0.63 * drift) + high * 0.16,
                wide * 0.51,
                high * 0.48,
                deep * 0.58,
                [0.78, 0.92, 1., 0.23 * opacity],
            );
        }
    }

    // A tiny pair of curling lobes starts at the *receipt*, not a fixed
    // delay after pressing the button. Leave a gap over the first bare spot.
    if j.hot && j.normal.is_some() && j.flash > 0. {
        let lift = (normal + rise).normalize_or(normal);
        let across = tangent.reject_from_normalized(lift).normalize_or(j.side);
        let back = lift.cross(across);
        let age = 1. - j.flash;
        for (i, sign) in [1., -1.].into_iter().enumerate() {
            if i != 0 && !detail {
                break;
            }
            let t = (age - 0.18 * i as f32) / (1. - 0.18 * i as f32);
            if t < 0. {
                continue;
            }
            let opacity = j.alpha * (1. - smooth(t));
            let radius = r * (0.13 + 0.21 * t);
            let center = j.end
                + tangent * (sign * r * (0.64 + 0.46 * t))
                + lift * (radius + r * 0.79 * t * motion);
            m.oval(
                center,
                across * radius,
                lift * (radius * 1.17),
                back * (radius * 0.84),
                [0.52, 0.79, 0.97, 0.42 * opacity],
            );
            if detail {
                m.oval(
                    center + (lift * 0.64 - across * sign * 0.45) * radius,
                    across * (radius * 0.82),
                    lift * (radius * 0.89),
                    back * (radius * 0.73),
                    [0.94, 0.99, 1., 0.46 * opacity],
                );
            }
        }
    }
}

fn sparks(m: &mut Sculpt, j: &Jet, r: f32) {
    // Golden-angle fan. Each hot chip starts at the same actual edge, then
    // traces its own short ballistic arc. The target is never a particle.
    let count = if j.reduced || j.quality == 1 {
        10
    } else if j.quality == 2 {
        16
    } else {
        23
    };
    let motion = if j.reduced { 0.64 } else { 1. };
    for i in 0..count {
        let k = i as f32;
        let speed = (k * 0.618_034 + 0.28).fract();
        let delay = (k * 0.414_214).fract() * 0.028;
        let life = 0.112 + 0.104 * (k * 0.754_878 + 0.77).fract();
        let t = (j.age + 0.012 - delay) / life;
        if !(0.0..1.0).contains(&t) || t == 0. {
            continue;
        }
        let (s, c) = (k * 2.399_963 + 0.31).sin_cos();
        let spread = j.side * (1.66 * c) + j.up * (1.62 + 1.22 * s);
        let launch =
            (spread + j.dir * (0.73 + 0.66 * speed)) * (r * motion * (0.56 + 0.91 * speed));
        let fall = Vec3::NEG_Y * (r * motion * 63. * life * life);
        let arc = |u: f32| j.start + launch * (u * (1. - 0.26 * u)) + fall * (u * u);
        let fade = 1. - smooth((t - 0.43) / 0.57);
        let heat = 1. - smooth(t);
        let mut color = match i % 4 {
            0 => [1., 0.44 + 0.53 * heat, 0.12 + 0.67 * heat, 1.],
            1 => [1., 0.23 + 0.47 * heat, 0.055, 1.],
            2 => [1., 0.36 + 0.54 * heat, 0.07 + 0.18 * heat, 1.],
            _ => [1., 0.17 + 0.35 * heat, 0.09 + 0.12 * heat, 1.],
        };
        color[3] = j.alpha * fade;
        let radius = r * (0.014 + 0.015 * speed) * (0.55 + 0.45 * heat);
        let tail = (t - (0.16 + 0.09 * speed) * (1. - 0.65 * t)).max(0.);
        m.line(arc(tail), arc(t), radius, color);
    }

    // The stone strike stays at the tool. A separate, much smaller fan
    // rebounds from freshly hit snow, never from the open aim endpoint.
    let Some(n) = j.normal.filter(|_| j.hot && j.flash > 0.) else {
        return;
    };
    let side = j
        .side
        .reject_from_normalized(n)
        .normalize_or(n.any_orthonormal_vector());
    let forward = n.cross(side);
    let chips = if j.reduced { 2 } else { 2 + j.quality as usize };
    for i in 0..chips {
        let seed = i as f32;
        let t = (j.age + 0.016 - 0.007 * seed) / (0.14 + 0.019 * seed);
        if !(0.0..1.0).contains(&t) {
            continue;
        }
        let (s, c) = (2.40 * seed + 0.54).sin_cos();
        let outward = side * c + forward * s;
        let arc = |u: f32| {
            j.end
                + r * motion
                    * (outward * ((0.92 + 0.14 * seed) * u)
                        + n * (0.05 + (2.16 + 0.75 * c) * u * (1. - u)))
        };
        let alpha = j.alpha * j.flash * (1. - smooth(t));
        let color = if i % 2 == 0 {
            [1., 0.76 - 0.42 * t, 0.13, alpha]
        } else {
            [1., 0.95 - 0.36 * t, 0.53, alpha]
        };
        m.line(
            arc((t - 0.18).max(0.)),
            arc(t),
            r * (0.043 - 0.024 * t),
            color,
        );
    }
}
