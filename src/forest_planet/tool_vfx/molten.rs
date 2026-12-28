//! Sculpted molten glass and plasma. The endpoints and optional impact plane
//! belong to the caller. All motion here is local to the supplied pose.
use super::volume::{Jet, Ring, Sculpt};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

type Tint = [f32; 4];

fn paint(j: &Jet, rgb: Vec3, opacity: f32) -> Tint {
    [rgb.x, rgb.y, rgb.z, j.alpha * opacity]
}

fn radial(u: Vec3, v: Vec3, angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    u * c + v * s
}

// Construct elliptical sections perpendicular to the actual curve, including
// the sharply turning parts of a helix. The guide sets the broad axis.
fn section(center: Vec3, tangent: Vec3, guide: Vec3, a: f32, b: f32, color: Tint) -> Ring {
    let axis = tangent.normalize_or(Vec3::Z);
    let ordinate = axis
        .cross(guide)
        .normalize_or(axis.any_orthonormal_vector());
    Ring {
        center,
        u: ordinate.cross(axis) * a,
        v: ordinate * b,
        color,
    }
}

const CRUST: Vec3 = Vec3::new(0.69, 0.13, 0.12);
const MAGMA: Vec3 = Vec3::new(1.0, 0.37, 0.065);
const HONEY: Vec3 = Vec3::new(1.0, 0.83, 0.26);
const WHITE: Vec3 = Vec3::new(1.0, 0.97, 0.75);

// A load of viscous glass pulls into separate, uneven pear-shaped lobes.
// Advect the *shape*, including the crown highlight, along a common curved
// path. Nothing here changes the gameplay ray or schedules another impact.
fn lava_gun(m: &mut Sculpt, j: &Jet, time: f32) {
    let r = j.radius.min(0.20 * j.start.distance(j.end));
    let phase = time * 5.2;
    let path = |t: f32| {
        let w = 8.3 * t - phase;
        let bow = j.up * (0.87 + 0.30 * (w * 1.21).cos())
            + j.side * (0.57 * w.sin() + 0.16 * (w * 1.88).sin());
        j.start.lerp(j.end, t) + bow * (r * (PI * t).sin())
    };
    let q = usize::from(j.quality.clamp(1, 3));
    let pulse = |t: f32| {
        let wave = 17. * t - phase * 2.3;
        let swell = 0.5 + 0.5 * (wave + 0.64 * (wave * 0.57).sin()).cos();
        let base = (t * 13.).min(1.).sqrt() * (1. - t.powi(22)).sqrt();
        let radius = r * base * (0.12 + 0.29 * swell.powi(2) + 0.13 * t);
        (radius, swell)
    };
    // Copper-edged folding ribbon. The asymmetric cross section rolls over
    // as it moves so narrow connecting necks alternate with broad faces.
    let surface = |t: f32| {
        let a = 5.2 * t - phase * 0.52;
        let (width, swell) = pulse(t);
        let color = CRUST
            .lerp(MAGMA, 0.28 + 0.72 * swell)
            .lerp(HONEY, 0.27 * swell);
        section(
            path(t),
            path(t + 0.001) - path(t - 0.001),
            radial(j.side, j.up, a),
            width,
            width * 0.69,
            paint(j, color, 0.92),
        )
    };
    let steps = 20 + 10 * q;
    m.loft(steps, 8 + q * 2, surface);
    for side in [-1., 1.] {
        m.loft(steps, 6, |t| {
            let frame = surface(t);
            let (_, swell) = pulse(t);
            let (s, c) = (4.6 * t - phase * 0.68).sin_cos();
            let rim = (frame.u * c + frame.v * s) * side;
            let a = rim.length() * (0.12 + 0.11 * swell);
            section(
                frame.center + rim * 0.94,
                path(t + 0.001) - path(t - 0.001),
                rim,
                a,
                a * 1.52,
                paint(j, HONEY.lerp(WHITE, swell * 0.68), 0.93),
            )
        });
    }
    // Rounded heads swallow the folds, then break away into much smaller
    // cooling droplets. The envelope vanishes at both ends of each cycle.
    for i in 0..3 {
        let seed = i as f32 * TAU / 3.;
        let t = (time * 0.71 + i as f32 / 3.).fract();
        let life = (PI * t).sin().max(0.);
        if life < 0.01 {
            continue;
        }
        let d = radial(j.side, j.up, seed + 0.53 * phase);
        let size = r * life.sqrt() * (0.51 + 0.09 * seed.cos() + 0.12 * t);
        let center = path(t) + d * (size * 0.42);
        let axis = (path(t + 0.002) - path(t - 0.002)).normalize_or(j.dir);
        let u = d
            .reject_from_normalized(axis)
            .normalize_or(axis.any_orthonormal_vector());
        let v = axis.cross(u);
        let heat = MAGMA.lerp(HONEY, 0.29 + 0.27 * (phase + seed).cos());
        m.loft(6 + q * 2, 8 + q * 2, |x| {
            let k = (4. * x * (1. - x)).sqrt() * (0.44 + 0.98 * x);
            let tint = CRUST.lerp(heat, (PI * x).sin().max(0.).sqrt());
            Ring {
                center: center + (axis * ((x - 0.56) * 3.1) + u * (0.31 * k)) * size,
                u: u * (size * k),
                v: v * (size * k * 0.87),
                color: paint(j, tint, 0.99),
            }
        });
        let glint = center + u * (size * 1.19);
        m.drop(
            glint - axis * (0.52 * size),
            glint + axis * (0.46 * size),
            size * 0.20,
            paint(j, WHITE, 0.96),
        );
        if q > 1 && !j.reduced {
            let p = center + (d * 1.68 - j.up * (t * t * 1.1)) * size;
            m.drop(
                p - axis * size * 0.44,
                p + axis * size * 0.35,
                size * 0.26,
                paint(j, HONEY.lerp(MAGMA, t), life.sqrt()),
            );
        }
    }
}

fn lava_bomb(m: &mut Sculpt, j: &Jet, time: f32) {
    let r = j.radius;
    let phase = time * 4.1;
    let path = |t: f32| {
        let w = phase - 10.0 * t;
        let bow = j.side * (0.28 * w.sin()) - j.up * (0.42 + 0.16 * (w * 1.7).cos());
        j.start.lerp(j.end, t) + bow * (r * (PI * t).sin())
    };
    let flow = |t: f32| {
        let p = 24.0 * t - phase;
        let bead = (0.5 + 0.5 * (p + 0.76 * (p * 0.6).sin()).cos()).powi(2);
        let width = t * (0.18 + 0.42 * t + 0.23 * bead);
        (r * width, bead)
    };
    let steps = if j.quality == 1 { 36 } else { 56 };
    m.loft(steps, 12, |t| {
        let (width, bead) = flow(t);
        let color = CRUST
            .lerp(MAGMA, 0.58 + 0.42 * bead)
            .lerp(HONEY, bead * 0.57);
        section(
            path(t),
            path(t + 0.001) - path(t - 0.001),
            j.side,
            width,
            width * (0.92 + 0.12 * (14.0 * t - phase).cos()),
            paint(j, color, 0.97),
        )
    });
    // The bright veins follow the swelling surface, not a straight centreline.
    let veins = if j.quality == 1 { 1 } else { 2 };
    for i in 0..veins {
        let guide = |t| radial(j.side, j.up, i as f32 * PI + 5.3 * t - phase * 0.41);
        m.loft(steps, 6, |t| {
            let (width, bead) = flow(t);
            let d = guide(t);
            let a = width * (PI * t).sin().max(0.0).sqrt();
            section(
                path(t) + d * (width * 0.92),
                path(t + 0.001) - path(t - 0.001),
                d,
                a * 0.18,
                a * (0.19 + 0.17 * bead),
                paint(j, HONEY.lerp(WHITE, bead), 0.94),
            )
        });
    }
    {
        let angle = phase * 0.47;
        let u = radial(j.side, j.up, angle);
        let v = radial(j.side, j.up, angle + PI * 0.5);
        m.oval(
            j.end,
            u * r,
            v * (r * 0.86),
            j.dir * (r * 1.09),
            paint(j, MAGMA, 1.0),
        );
        m.oval(
            j.end + v * (r * 0.42),
            u * (r * 0.72),
            v * (r * 0.55),
            j.dir * (r * 0.82),
            paint(j, HONEY, 0.97),
        );
        for i in 0..3 {
            let d = radial(u, v, i as f32 * TAU / 3.0);
            let p = j.end + d * (r * 0.9);
            m.drop(
                p - j.dir * (r * 0.57),
                p + j.dir * (r * 0.43),
                r * 0.19,
                paint(j, CRUST, 0.94),
            );
        }
    }
    let t = (time * 0.62).fract();
    let k = (PI * t).sin();
    if k > 0.001 {
        let d = radial(j.side, j.up, phase * 0.18);
        let p = path(t) + (d * 0.79 - j.up * (t * 0.7)) * (r * k);
        let axis = (j.dir - j.up * (0.48 * t)) * (r * k);
        m.drop(
            p - axis * 0.42,
            p + axis * 0.2,
            r * k * 0.12,
            paint(j, MAGMA.lerp(HONEY, k), k),
        );
    }
}

// Pearlescent head, interleaved bands and a tilted orbit on the largest orb.
// The tail winds around the travel axis, so its volume survives an axial view.
fn plasma(m: &mut Sculpt, j: &Jet, time: f32) {
    let (shell, core, turns, size, strands) = match j.row {
        11 => (
            Vec3::new(0.04, 0.66, 0.79),
            Vec3::new(0.42, 1.0, 0.91),
            0.94,
            0.61,
            2,
        ),
        12 => (
            Vec3::new(0.30, 0.22, 0.91),
            Vec3::new(0.25, 0.95, 1.0),
            1.54,
            0.72,
            3,
        ),
        _ => (
            Vec3::new(0.57, 0.19, 0.88),
            Vec3::new(0.95, 0.57, 1.0),
            1.16,
            1.0,
            4,
        ),
    };
    let r = j.radius * size;
    let phase = time * if j.row == 12 { 5.1 } else { 3.2 };
    let steps = if j.quality == 1 { 22 } else { 36 };
    for i in 0..strands {
        let base = i as f32 * TAU / strands as f32;
        let axis = |t| radial(j.side, j.up, base + turns * TAU * t - phase);
        let curve = |t: f32| {
            let swell = (PI * t).sin().max(0.0);
            j.start.lerp(j.end, t) + axis(t) * (r * swell * (0.48 + 0.42 * t))
        };
        m.loft(steps, 8, |t| {
            let wave = 0.5 + 0.5 * (base + t * 11.0 - phase).cos();
            let a = r * (PI * t).sin().max(0.0).sqrt() * (0.14 + 0.12 * wave);
            section(
                curve(t),
                curve(t + 0.001) - curve(t - 0.001),
                axis(t),
                a * 0.53,
                a,
                paint(j, shell.lerp(core, 0.23 + wave * 0.77), 0.42 + 0.53 * t),
            )
        });
    }
    let elongation = if j.row == 12 { 1.45 } else { 1.0 };
    m.oval(
        j.end,
        j.side * r,
        j.up * r,
        j.dir * (r * elongation),
        paint(j, shell, 0.64),
    );
    m.oval(
        j.end,
        j.side * (r * 0.7),
        j.up * (r * 0.7),
        j.dir * (r * elongation * 0.87),
        paint(j, core.lerp(Vec3::ONE, 0.68), 1.0),
    );
    if j.row == 13 {
        let u = radial(j.side, j.up, phase * 0.38);
        let v = (u.cross(j.dir) * 0.67 + j.dir * 0.74).normalize();
        m.loft(36, 7, |t| {
            let a = t * TAU;
            let d = radial(u, v, a);
            let w = r * (0.062 + 0.029 * (3.0 * a - phase).cos());
            section(
                j.end + d * (r * 1.24),
                radial(u, v, a + PI * 0.5),
                d,
                w,
                w * 1.5,
                paint(j, Vec3::new(0.44, 1.0, 0.97), 0.9),
            )
        });
    }
    if j.quality > 1 && !j.reduced {
        for i in 0..3 {
            let a = phase * 0.73 + i as f32 * TAU / 3.0;
            let d = radial(j.side, j.up, a);
            let p = j.end + d * (r * 1.12);
            m.line(
                p - j.dir * (r * 0.41),
                p + j.dir * (r * 0.41),
                r * 0.08,
                paint(j, core, 0.86),
            );
        }
    }
}

// The dull toes are a physical deflection on any contacted surface.
// Only an actual heat receipt can light their tips and throw golden beads.
fn splash(m: &mut Sculpt, j: &Jet, n: Vec3, u: Vec3, time: f32, heat: f32) {
    let v = n.cross(u);
    let r = j.radius * if j.row == 9 { 0.86 } else { 1.13 };
    let phase = time * 4.7;
    let count = if j.row == 9 { 4 } else { 5 };
    let drift = j.dir.reject_from_normalized(n);
    for i in 0..count {
        let seed = i as f32 * TAU / count as f32;
        let pulse = 0.5 + 0.5 * (phase + seed * 2.35).sin();
        let d = (radial(u, v, seed + 0.16 * (phase + seed).cos()) + drift * 0.51).normalize_or(u);
        let reach = 0.62 + 0.39 * pulse + 0.36 * heat;
        let curl = n.cross(d);
        let curve = |x: f32| {
            let height = 0.19 - 0.11 * x + x.powi(4) * (0.16 + heat * 0.31);
            j.end + (d * (x * reach) + n * height + curl * (0.19 * (PI * x).sin())) * r
        };
        m.loft(10, 9, |x| {
            let a = r * (4. * x * (1. - x)).sqrt() * (0.26 + 0.10 * pulse);
            let color = CRUST.lerp(MAGMA, 0.86 - 0.61 * x).lerp(HONEY, heat * x);
            section(
                curve(x),
                curve(x + 0.001) - curve(x - 0.001),
                curl,
                a,
                a * 0.57,
                paint(j, color, 0.92),
            )
        });
        if !j.hot || heat <= 0. || j.reduced || i >= 1 + j.quality as usize {
            continue;
        }
        let t = (time * 1.61 + i as f32 * 0.382).fract();
        let k = (PI * t).sin();
        if k <= 0.01 {
            continue;
        }
        let arc = |a: f32| j.end + r * (d * (0.62 + 1.50 * a) + n * (0.14 + 3.46 * a * (1. - a)));
        m.drop(
            arc(t - 0.10 * k),
            arc(t + 0.047 * k),
            r * k * 0.15,
            paint(j, WHITE.lerp(MAGMA, t), heat * k.sqrt()),
        );
    }
}

// Plasma folds into scalloped, broken arcs rather than molten droplets.
// Bright diamond sparks rise only on fresh snow, leaving the centre readable.
fn corona(m: &mut Sculpt, j: &Jet, n: Vec3, u: Vec3, time: f32, heat: f32) {
    let (shell, core, count) = match j.row {
        11 => (Vec3::new(0.04, 0.66, 0.79), Vec3::new(0.42, 1., 0.91), 3),
        12 => (Vec3::new(0.30, 0.22, 0.91), Vec3::new(0.25, 0.95, 1.), 4),
        _ => (Vec3::new(0.57, 0.19, 0.88), Vec3::new(0.95, 0.57, 1.), 5),
    };
    let v = n.cross(u);
    let r = j.radius * (0.94 + 0.25 * heat);
    let pitch = TAU / count as f32;
    for i in 0..count {
        let seed = i as f32 * pitch;
        let a = seed + time * 1.37;
        m.loft(12, 7, |t| {
            let theta = a + pitch * t * 0.84;
            let radial_dir = radial(u, v, theta);
            let crest = (PI * t).sin().max(0.);
            let width = r * crest.sqrt() * 0.093;
            let p =
                j.end + (radial_dir * (0.92 + 0.22 * crest) + n * (0.13 + 0.14 * crest * heat)) * r;
            section(
                p,
                n.cross(radial_dir),
                radial_dir,
                width * 1.52,
                width,
                paint(j, shell.lerp(core, crest * (0.38 + heat * 0.62)), 0.78),
            )
        });
        if !j.hot || heat <= 0. || j.reduced {
            continue;
        }
        let k = 0.5 + 0.5 * (seed * 2.4 + time * 5.2).sin();
        let d = radial(u, v, a);
        let p = j.end + (d * (1.12 + 0.46 * k) + n * (0.2 + 0.68 * k)) * r;
        let tint = paint(j, core.lerp(Vec3::ONE, 0.67), heat * (0.43 + 0.56 * k));
        let axis = (n + d) * (r * (0.15 + 0.08 * k));
        m.line(p - axis, p + axis, r * 0.056, tint);
        if j.quality > 1 {
            let cross = n.cross(d) * (r * 0.135);
            m.line(p - cross, p + cross, r * 0.037, tint);
        }
    }
}

pub(super) fn emit(m: &mut Sculpt, j: &Jet) {
    if j.radius <= 0.0 || j.alpha <= 0.0 {
        return;
    }
    let time = j.age * if j.reduced { 0.35 } else { 1.0 };
    match j.row {
        9 => lava_gun(m, j, time),
        10 => lava_bomb(m, j, time),
        11..=13 => plasma(m, j, time),
        _ => return,
    }
    if let Some(n) = j.normal.and_then(|n| n.try_normalize()) {
        let u = j
            .side
            .reject_from_normalized(n)
            .normalize_or(n.any_orthonormal_vector());
        let heat = j.flash.clamp(0., 1.) * if j.reduced { 0.55 } else { 1. };
        if j.row <= 10 {
            splash(m, j, n, u, time, heat);
        } else {
            corona(m, j, n, u, time, heat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_contact_adds_a_crown_and_only_a_receipt_ejects_sparks() {
        for row in 9..=13 {
            let count = |normal, hot, flash| {
                let j = Jet {
                    row,
                    normal,
                    hot,
                    flash,
                    age: 0.15,
                    alpha: 1.,
                    reduced: false,
                    start: Vec3::Z,
                    end: Vec3::ZERO,
                    dir: Vec3::NEG_Z,
                    side: Vec3::X,
                    up: Vec3::Y,
                    quality: 3,
                    radius: 0.08,
                };
                let mut m = Sculpt::default();
                m.reset(normal.map(|n| (j.end, n)));
                emit(&mut m, &j);
                let mut mesh = Sculpt::mesh();
                m.upload(&mut mesh);
                mesh.count_vertices()
            };
            let free = count(None, false, 0.);
            let touch = count(Some(Vec3::Z), false, 0.);
            let confirmed = count(Some(Vec3::Z), true, 1.);
            assert_eq!(count(None, true, 1.), free);
            assert_eq!(count(Some(Vec3::Z), false, 0.25), touch);
            assert!(free < touch && touch < confirmed && confirmed < 8192);
        }
    }
}
