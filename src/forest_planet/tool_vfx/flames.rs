//! Sculpted flame jets, in outlet space. No independent emitter state:
//! every crest, contact curl and ember belongs to this frame's clipped jet.
use super::volume::{Jet, Ring, Sculpt};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// Visual proportions in units of the supplied stroke radius. The twin weed
/// burner gets one narrow, scalloped crown per actual nozzle.
struct Crown {
    belly: f32,
    lift: f32,
    sweep: f32,
    // Root, reach, clock angle, flare, thickness, curl.
    petals: &'static [(f32, f32, f32, f32, f32, f32)],
}

fn crown(row: usize) -> Crown {
    match row {
        2 => Crown {
            belly: 0.81,
            lift: 0.64,
            sweep: 0.37,
            petals: &[(0.20, 0.74, 2.67, 0.90, 0.38, 0.66)],
        },
        3 => Crown {
            belly: 0.50,
            lift: 0.12,
            sweep: 0.13,
            petals: &[(0.18, 0.64, 0.93, 0.53, 0.21, -0.46)],
        },
        4 => Crown {
            belly: 0.65,
            lift: 0.28,
            sweep: 0.21,
            petals: &[
                (0.32, 0.79, 1.77, 0.70, 0.32, -0.52),
                (0.16, 0.57, 4.52, 0.59, 0.25, 0.35),
            ],
        },
        5 => Crown {
            belly: 0.72,
            lift: 0.25,
            sweep: 0.27,
            petals: &[
                (0.09, 0.85, 0.04, 1.54, 0.50, 0.57),
                (0.13, 0.90, 3.09, 1.45, 0.53, -0.49),
                (0.29, 0.72, 1.32, 0.85, 0.39, 0.83),
            ],
        },
        6 => Crown {
            belly: 0.75,
            lift: 0.39,
            sweep: 0.29,
            petals: &[
                (0.10, 0.86, 1.15, 1.15, 0.54, -0.86),
                (0.22, 0.78, 4.31, 0.93, 0.42, 0.68),
            ],
        },
        7 => Crown {
            belly: 0.92,
            lift: 0.41,
            sweep: 0.40,
            petals: &[
                (0.12, 0.75, 0.92, 1.33, 0.59, 0.96),
                (0.19, 0.91, 3.20, 1.42, 0.52, -0.98),
                (0.32, 0.88, 5.19, 1.15, 0.44, 0.50),
            ],
        },
        _ => Crown {
            belly: 1.12,
            lift: 0.51,
            sweep: 0.49,
            petals: &[
                (0.08, 0.66, 2.49, 1.39, 0.69, -0.96),
                (0.12, 0.81, 5.56, 1.67, 0.67, 0.80),
                (0.22, 0.92, 0.99, 1.58, 0.64, 0.73),
                (0.29, 0.89, 3.84, 1.40, 0.59, -1.02),
            ],
        },
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// End-on views see the cool heel and a bright crescent around it. The storm
/// lighter keeps its blue mantle almost to the tip, with a warmer outer lip.
fn pigment(j: &Jet, t: f32, core: bool, opacity: f32) -> [f32; 4] {
    let (blue, gold, orange, heel) = match (j.row, core) {
        (3, true) => (0xa5edff, 0xe7ffff, 0x9fe5ff, 0.18),
        (3, false) => (0x385bda, 0x49baff, 0xff9852, 0.32),
        (_, true) => (0x93deff, 0xfffbc3, 0xffbc48, 0.19),
        (_, false) => (0x4954ca, 0xffae2e, 0xf34220, 0.19),
    };
    let rgb = |hex: u32| {
        Vec3::new(
            (hex >> 16) as f32,
            ((hex >> 8) & 255) as f32,
            (hex & 255) as f32,
        ) / 255.
    };
    let heel = match j.row {
        2 => 0.08,
        4 => 0.34,
        _ => heel,
    };
    let c = rgb(blue).lerp(rgb(gold), smooth(t / heel)).lerp(
        rgb(orange),
        smooth((t - if j.row == 3 { 0.79 } else { 0.37 }) * 2.1),
    );
    [c.x, c.y, c.z, opacity * j.alpha]
}

/// Follow a curved spine with a stable cross-section even when its tangent
/// passes through vertical. The reference axis is fixed along each spine.
fn section(
    spine: impl Fn(f32) -> Vec3,
    t: f32,
    reference: Vec3,
    radius: f32,
    aspect: f32,
    color: [f32; 4],
) -> Ring {
    let d = spine((t + 0.008).min(1.)) - spine((t - 0.008).max(0.));
    let axis = d.normalize_or(reference);
    let u = Quat::from_rotation_arc(reference, axis) * reference.any_orthonormal_vector();
    Ring {
        center: spine(t),
        u: u * radius,
        v: axis.cross(u) * (radius * aspect),
        color,
    }
}

/// A rounded emerging base and a drawn-out pointed tip. Keeping the last
/// section tiny but finite avoids singular surface normals.
fn taper(t: f32) -> f32 {
    ((t * 15.).min(1.).sqrt() * (1. - t).powf(0.72) * (0.35 + 2.52 * t)).max(0.004)
}

pub(super) fn emit(m: &mut Sculpt, j: &Jet) {
    let length = j.end.distance(j.start);
    let r = j.radius.min(0.29 * length);
    if r <= 0. || j.alpha <= 0. {
        return;
    }
    let shape = crown(j.row);
    let rate = if j.reduced { 0.42 } else { 1. };
    let phase = j.age * rate * (9.5 + j.row as f32 * 0.39);
    let amplitude = if j.reduced { 0.44 } else { 1. };
    let q = usize::from(j.quality.clamp(1, 3));
    let spine = |t: f32| {
        let wave = t * 8.7 - phase;
        let drift =
            j.side * (wave.sin() + 0.29 * (wave * 1.76).sin()) + j.up * (wave * 0.79 + 0.8).cos();
        let arch = (PI * t).sin() * (0.50 + 0.50 * t.sqrt());
        let offset = drift * (shape.sweep * amplitude) + j.up * shape.lift;
        j.start.lerp(j.end, t) + offset * (r * arch)
    };

    // Nested hot heart and translucent mantle. A traveling pinch between
    // successive bellies breaks up the silhouette in both axial views.
    for core in [true, false] {
        let extent = if core {
            0.84 + 0.045 * phase.sin() * amplitude
        } else {
            1.
        };
        let scale = if core { 0.62 } else { 1. };
        let alpha = if core { 0.97 } else { 0.54 };
        m.loft(14 + 6 * q, 7 + 2 * q, |t| {
            let x = t * extent;
            let pulse = (x * 15. - phase * 1.32).sin() + 0.49 * (x * 24. - phase * 1.83).cos();
            let throat = 0.33 + 0.67 * smooth(x / 0.26);
            let width =
                r * shape.belly * scale * throat * taper(t) * (1. + 0.14 * amplitude * pulse);
            section(
                |u| spine(u * extent),
                t,
                j.dir,
                width,
                0.91,
                pigment(j, t, core, alpha),
            )
        });
    }

    for &(root, reach, angle, spread, size, curl) in shape.petals {
        let beat = phase + 1.71 * angle;
        let tip = reach + 0.049 * beat.sin() * amplitude;
        let petal = |t: f32| {
            let bend = angle + curl * (t - 0.5) + 0.25 * amplitude * (t * TAU - beat).sin();
            let (s, c) = bend.sin_cos();
            let flare = spread * smooth(t * 1.23) * (1. - 0.24 * smooth((t - 0.7) / 0.3));
            spine(root + t * (tip - root)) + (j.side * c + j.up * s) * (r * flare)
        };
        m.loft(9 + 3 * q, 5 + q, |t| {
            let width = r * size * taper(t) * (1. + 0.17 * amplitude * (t * 10. - beat).sin());
            section(
                petal,
                t,
                j.dir,
                width,
                0.80,
                pigment(j, 0.21 + 0.79 * t, false, 0.77),
            )
        });
    }

    if let Some(n) = j.normal {
        deflect(m, j, n, r * shape.belly, phase, q);
    }
    if q > 1 && !j.reduced {
        for i in 0..q + usize::from(j.row >= 7) {
            let seed = i as f32 * 2.40;
            let t = (phase * 0.135 + seed).fract();
            let life = (t * PI).sin();
            if life < 0.09 {
                continue;
            }
            let radial = j.side * seed.cos() + j.up * seed.sin();
            let a = spine(0.23 + t * 0.69)
                + (radial * (0.49 + 1.24 * t) + j.up * (0.54 * t * t)) * (r * shape.belly);
            let b = a + (j.dir + radial * 0.24) * (r * 0.23 * life);
            m.line(a, b, r * 0.037 * life, pigment(j, t, true, life));
        }
    }
}

/// The outlet stroke ends at the supplied contact. Side lobes turn through
/// the surface tangent and recoil along the normal. Wall contact bends the
/// plume too, but only confirmed heating produces incandescent ejecta.
fn deflect(m: &mut Sculpt, j: &Jet, n: Vec3, r: f32, phase: f32, q: usize) {
    let tangent = j.dir - n * j.dir.dot(n);
    let axis = j
        .side
        .reject_from_normalized(n)
        .normalize_or(n.any_orthonormal_vector());
    let cross = n.cross(axis);
    let count = if j.row < 5 {
        2
    } else if j.row < 8 {
        3
    } else {
        4
    };
    for i in 0..count {
        let a = TAU * i as f32 / count as f32 + 0.33;
        let beat = phase + a * 2.7;
        let (s, c) = (a + 0.18 * beat.sin()).sin_cos();
        let radial = (axis * c + cross * s + tangent * 0.67).normalize_or(axis);
        let reach = 1.46 + 0.34 * (beat * 0.82).cos();
        let bounce = 0.65 + 0.31 * (beat * 1.29).sin();
        let arc = |t: f32| {
            let root = 1. - t;
            let turn = radial * (reach * t * t)
                + n * (0.16 + bounce * t.powi(4))
                + n.cross(radial) * (0.25 * (t * PI).sin() * c);
            j.end + (turn - j.dir * (0.99 * root.powi(3))) * r
        };
        m.loft(7 + 2 * q, 5 + q, |t| {
            section(
                arc,
                t,
                radial,
                r * 0.46 * taper(t),
                0.78,
                pigment(j, 0.25 + 0.75 * t, false, 0.81),
            )
        });
        if j.hot && j.flash > 0. && !j.reduced && q > 1 {
            let t = (phase * 0.19 + a * 0.64).fract();
            let life = (t * PI).sin();
            if life > 0.09 {
                let flight = |u: f32| {
                    j.end + r * (radial * (0.26 + 2.22 * u) + n * (0.16 + 5.3 * u * (1. - u)))
                };
                m.line(
                    flight(t),
                    flight(t + 0.08 * life),
                    r * 0.059 * life,
                    pigment(j, 0.32 + t * 0.68, true, life * j.flash),
                );
            }
        }
    }

    // A dry wall only redirects the existing tongues. Fresh snow receives
    // short crescents around the point of contact and a few wisps above it.
    if !j.hot || j.flash <= 0. {
        return;
    }
    let lift = (n + Vec3::Y.reject_from_normalized(n)).normalize_or(n);
    let strength = j.alpha * j.flash * if j.reduced { 0.52 } else { 1. };
    let age = 1. - j.flash;
    let pitch = TAU / count as f32;
    for i in 0..count {
        let seed = i as f32;
        let angle = seed * pitch + 0.36 + 0.12 * (phase * 0.51 + seed).sin();
        let extent = r * (0.74 + 0.31 * age + 0.08 * (seed * 2.9).cos());
        let edge = |t: f32| {
            let (s, c) = (angle + pitch * (0.11 + 0.60 * t)).sin_cos();
            let crest = (PI * t).sin();
            j.end
                + (axis * c + cross * s) * (extent * (1. + 0.19 * crest))
                + n * (r * (0.055 + 0.038 * crest))
        };
        let tangent = n.cross(edge(0.5) - j.end).normalize_or(cross);
        m.loft(8 + q * 2, 6, |t| {
            let crest = (PI * t).sin().max(0.);
            let width = r * (0.007 + 0.083 * crest);
            section(
                edge,
                t,
                tangent,
                width,
                0.60,
                [
                    1.,
                    0.44 + 0.40 * crest,
                    0.12 + 0.33 * crest,
                    0.89 * strength * crest,
                ],
            )
        });
        if i >= q || (i != 0 && (j.reduced || j.row < 4)) {
            continue;
        }
        let cycle = (phase * 0.102 + 0.39 * seed + 0.19).fract();
        let fade = (cycle * PI).sin().max(0.);
        let (s, c) = (angle + 0.40 * pitch).sin_cos();
        let outward = axis * c + cross * s;
        let bend = n.cross(outward);
        let rise = if j.reduced { 0.46 } else { 1. };
        let wisp = |t: f32| {
            let scroll = t * 5.7 - 3.2 * cycle + seed;
            let drift =
                outward * (0.92 + 0.28 * t + 0.26 * cycle) + bend * (0.17 * t * scroll.sin());
            let height = 0.08 + rise * (0.69 * cycle + t * (0.76 + 0.36 * fade));
            j.end + (drift + lift * height) * r
        };
        m.loft(9 + q * 2, 7, |t| {
            let taper = (PI * t).sin().max(0.);
            let width = r * (0.005 + (0.079 + 0.17 * t) * taper);
            section(
                wisp,
                t,
                lift,
                width,
                0.76,
                [
                    0.79 + 0.18 * t,
                    0.88 + 0.10 * t,
                    1.,
                    strength * fade * taper * 0.47,
                ],
            )
        });
    }
}
