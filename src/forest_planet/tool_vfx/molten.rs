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

fn lava(m: &mut Sculpt, j: &Jet, time: f32) {
    let bomb = j.row == 10;
    let r = j.radius;
    let phase = time * if bomb { 4.1 } else { 6.4 };
    let path = |t: f32| {
        let w = phase - 10.0 * t;
        let bow = j.side * (0.28 * w.sin()) - j.up * (0.42 + 0.16 * (w * 1.7).cos());
        j.start.lerp(j.end, t) + bow * (r * (PI * t).sin())
    };
    let flow = |t: f32| {
        let p = 24.0 * t - phase;
        let bead = (0.5 + 0.5 * (p + 0.76 * (p * 0.6).sin()).cos()).powi(2);
        let width = if bomb {
            t * (0.18 + 0.42 * t + 0.23 * bead)
        } else {
            (0.22 + 0.12 * t + 0.24 * bead) * (1.0 - t.powi(18))
        };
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
    if bomb {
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
    let count = if j.reduced || bomb {
        1
    } else {
        1 + j.quality as usize
    };
    for i in 0..count {
        let seed = i as f32;
        let t = (time * 0.62 + seed * 0.382).fract();
        let k = (PI * t).sin();
        if k <= 0.001 {
            continue;
        }
        let d = radial(j.side, j.up, seed * 2.4 + phase * 0.18);
        let p = path(t) + (d * 0.79 - j.up * (t * 0.7)) * (r * k);
        let axis = (j.dir - j.up * (0.48 * t)) * (r * k);
        m.drop(
            p - axis * 0.42,
            p + axis * 0.2,
            r * k * (0.12 + seed * 0.021),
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

// The annulus lies in the contacted surface. Droplets peel out along the
// tangent plane and curl toward the incoming side, including vertical walls.
fn impact(m: &mut Sculpt, j: &Jet, n: Vec3, time: f32) {
    let u = n.cross(j.up).normalize_or(n.any_orthonormal_vector());
    let v = n.cross(u).normalize_or(j.up);
    let r = j.radius;
    let (edge, center) = match j.row {
        11 | 12 => (Vec3::new(0.18, 0.53, 0.94), Vec3::new(0.52, 1.0, 0.91)),
        13 => (Vec3::new(0.65, 0.25, 0.88), Vec3::new(0.98, 0.75, 1.0)),
        _ => (MAGMA, HONEY),
    };
    let tint = if j.hot {
        center
    } else {
        edge.lerp(center, 0.32)
    };
    let phase = time * 4.1;
    let width = if j.hot { 1.0 } else { 0.74 };
    m.loft(36, 7, |t| {
        let a = TAU * t;
        let d = radial(u, v, a);
        let crest = 0.5 + 0.5 * (5.0 * a - phase + 0.38 * (3.0 * a).sin()).cos();
        let p = j.end + (d * (0.74 + 0.25 * crest) + n * (0.11 + 0.09 * crest)) * (r * width);
        let w = r * width * (0.12 + 0.085 * crest);
        section(
            p,
            radial(u, v, a + PI * 0.5),
            d,
            w,
            w * 0.76,
            paint(j, edge.lerp(tint, crest), 0.82),
        )
    });
    let count = if j.reduced { 2 } else { 2 + j.quality as usize };
    for i in 0..count {
        let seed = i as f32;
        let t = (time * 1.65 + 0.618 * seed).fract();
        let d = radial(u, v, seed * 2.4 + 0.23 * (phase + seed).sin());
        let loft = 0.54 + 0.26 * (seed * 1.7).cos();
        let k = (PI * t).sin();
        if k <= 0.001 {
            continue;
        }
        let p = j.end + (d * (0.72 + 1.54 * t) + n * (0.13 + loft * k)) * (r * width);
        let drift = (d * 1.54 + n * (PI * loft * (PI * t).cos())).normalize();
        let half = drift * (r * width * k * 0.25);
        m.drop(
            p - half,
            p + half,
            r * width * k * 0.15,
            paint(j, tint.lerp(edge, t), k.sqrt()),
        );
    }
}

pub(super) fn emit(m: &mut Sculpt, j: &Jet) {
    if j.radius <= 0.0 || j.alpha <= 0.0 {
        return;
    }
    let time = j.age * if j.reduced { 0.35 } else { 1.0 };
    match j.row {
        9 | 10 => lava(m, j, time),
        11..=13 => plasma(m, j, time),
        _ => return,
    }
    if let Some(n) = j.normal.and_then(|n| n.try_normalize()) {
        impact(m, j, n, time);
    }
}
