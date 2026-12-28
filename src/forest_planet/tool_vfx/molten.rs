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

// The opaque material reads a moving, seam-free 3D coordinate in xyz and
// the heat of the skin in w. Carry the coordinates on the deforming rings,
// including the two closed ends, rather than projecting them from the camera.
fn liquid_loft(m: &mut Sculpt, steps: usize, sides: usize, f: impl Fn(f32) -> Ring) {
    m.loft_surface(steps, sides, f, |ring, c, s| {
        let [a, b, distance, heat] = ring.color;
        [a * c, b * s, distance, heat]
    });
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

// A dense core swells as it leaves the narrow E226 outlet. The bulges and
// cooling skin travel together. Even when stopping, reduce the cross section
// of the stream instead of making the mass transparent.
fn lava_gun(m: &mut Sculpt, j: &Jet, time: f32) {
    let length = j.start.distance(j.end);
    if length <= f32::EPSILON {
        return;
    }
    let scale = j.radius.min(0.20 * length);
    let r = scale * j.alpha.powf(0.7);
    let q = usize::from(j.quality.clamp(1, 3));
    let waves = (length / (7.4 * scale)).clamp(0.78, 8.);
    let travel = time * 1.12;
    let down = Vec3::NEG_Y.reject_from_normalized(j.dir);
    let path = |t: f32| {
        let flow = t * waves - travel;
        let shoulder = 4. * t * (1. - t);
        let side = j.side * (0.15 * (flow * 3.7).sin() + 0.06 * (flow * 7.1).cos());
        // The small ballistic arc starts and lands at the supplied endpoints.
        let bow = -down * (0.68 + 0.10 * (flow * 2.4).sin());
        j.start.lerp(j.end, t) + (side + bow) * (r * shoulder)
    };
    let steps = 30 + 16 * q + (waves * 3.) as usize;
    liquid_loft(m, steps, 10 + 4 * q, |x| {
        // Denser samples at the mouth and at the rounded leading end.
        let t = smooth(x);
        let flow = t * waves - travel;
        let angle = TAU * flow;
        let roll = angle + 0.61 * (angle * 0.57).sin();
        let lobe = (0.5 + 0.5 * roll.cos()).powi(2);
        let fold = (angle * 1.71 + 0.53).sin();
        let distance = t * length / scale;
        let opening = 0.065 + 0.935 * (1. - (-distance * 0.48).exp());
        let cap = ((1. - t) * length / scale).clamp(0., 1.);
        let head = (cap * (2. - cap)).sqrt();
        let taper = opening * head * (distance * 12.).min(1.).sqrt();
        let body = taper * (0.56 + 0.25 * lobe + 0.065 * fold + 0.10 * t);
        let a = body * (1. + 0.09 * (angle * 0.73).sin());
        let b = body * (0.95 - 0.07 * (angle * 0.73).sin());
        let guide = radial(j.side, j.up, 0.36 * (flow * 2.5).sin());
        let heat = 0.79 - 0.27 * t + 0.15 * lobe + 0.065 * fold;
        section(
            path(t),
            path(t + 0.001) - path(t - 0.001),
            guide,
            a * r,
            b * r,
            [2.4 * a, 2.4 * b, flow * 4.9, heat],
        )
    });
    if !j.reduced {
        eject_clumps(m, j, time, length, r, waves, path);
    }
    if let Some(n) = j.normal {
        lava_contact(m, j, n, r, time);
    }
}

// One irregular burst, then a quiet interval. Each rounded lump stretches
// from the side of the stream, detaches and falls under world-space gravity.
// It never selects its own target, triggers heat or animates behind a wall.
fn eject_clumps(
    m: &mut Sculpt,
    j: &Jet,
    time: f32,
    length: f32,
    r: f32,
    waves: f32,
    path: impl Fn(f32) -> Vec3,
) {
    let clock = time * 0.79 + 0.08;
    let burst = clock.floor();
    let side = if burst.rem_euclid(2.) < 1. { 1. } else { -1. };
    let stagger = 0.5 + 0.5 * (burst * 4.17).cos();
    for i in 0..j.quality.min(3) {
        let seed = i as f32;
        let life = (clock.fract() - 0.11 * seed - 0.055 * stagger) / (0.43 - 0.038 * seed);
        if !(0. ..1.).contains(&life) {
            continue;
        }
        let arc = |t: f32| {
            let sign = if i == 1 { -side } else { side };
            let drift = (0.45 + 0.09 * seed + 0.16 * stagger + 0.43 * t) / waves;
            let along = drift.min(0.26 + 0.10 * seed + 0.39 * t);
            let across = j.side * (sign * (0.37 + t * (2.36 - 0.30 * seed)));
            let rise = j.up * (t * (1.08 + 0.58 * (seed + burst).sin()));
            let fall = Vec3::NEG_Y * (2.85 * t * t);
            path(along) + (across + rise + fall) * r
        };
        let axis = (arc(life + 0.004) - arc(life - 0.004)).normalize_or(j.dir);
        let center = arc(life);
        let envelope = smooth(life * 6.) * smooth((1. - life) * 3.5);
        let size = r * (0.32 - 0.066 * seed) * envelope;
        let stretch = 1.15 + 0.63 * (1. - life);
        let heat = 0.97 - 0.68 * life;
        if size <= f32::EPSILON || (center - j.start).dot(j.dir) > length {
            continue;
        }
        liquid_loft(
            m,
            8 + 2 * j.quality as usize,
            8 + 2 * j.quality as usize,
            |x| {
                let width = (4. * x * (1. - x)).sqrt() * (0.68 + 0.59 * x);
                let a = size * width;
                section(
                    center + axis * ((2. * x - 1.) * size * stretch),
                    axis,
                    j.side,
                    a,
                    a * 0.91,
                    [width, width * 0.91, 13. * seed + burst + x * 2., heat],
                )
            },
        );
    }
}

// The first surface compresses the jet into a shallow, scalloped pool.
// Higher, short-lived beads appear only on an actual new melt receipt.
fn lava_contact(m: &mut Sculpt, j: &Jet, n: Vec3, r: f32, time: f32) {
    let u = j
        .side
        .reject_from_normalized(n)
        .normalize_or(n.any_orthonormal_vector());
    let v = n.cross(u);
    let drift = j.dir.reject_from_normalized(n);
    let heat = if j.hot { j.flash.clamp(0., 1.) } else { 0. };
    for i in 0..4 {
        let seed = i as f32;
        let phase = time * 3.2 + seed * 2.31;
        let d = (radial(u, v, seed * TAU / 4. + 0.14 * phase.cos()) + drift * 0.44).normalize_or(u);
        let span = 0.90 + 0.15 * phase.sin() + heat * 0.28;
        liquid_loft(m, 12, 12, |x| {
            let k = (4. * x * (1. - x)).sqrt();
            let center = j.end + (d * (x * span) + n * (0.21 - 0.09 * x)) * r;
            section(
                center,
                d,
                n,
                r * k * 0.20,
                r * k * 0.51,
                [
                    0.7 * k,
                    1.3 * k,
                    x * 1.6 + seed - time,
                    0.64 - 0.39 * x + 0.31 * heat,
                ],
            )
        });
        if heat <= 0. || j.reduced || i >= usize::from(j.quality) {
            continue;
        }
        let t = (time * 1.54 + 0.37 * seed).fract();
        let a = r * (PI * t).sin() * heat * 0.17;
        let p = j.end + (d * (0.66 + 1.21 * t) + n * (0.21 + 2.65 * t * (1. - t))) * r;
        liquid_loft(m, 8, 10, |x| {
            let k = (4. * x * (1. - x)).sqrt();
            section(
                p + d * (a * (2. * x - 1.)),
                d,
                n,
                a * k,
                a * k,
                [k, k, seed + x, 0.99 - 0.34 * t],
            )
        });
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
    let r = j.radius * 1.13;
    let phase = time * 4.7;
    let count = 5;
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
        9 => return lava_gun(m, j, time),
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
        if j.row == 10 {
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
