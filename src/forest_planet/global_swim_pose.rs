//! Pure figure poses on foot and in the buoyancy ring, shared by the own body,
//! the partner and the first-person view. Same arithmetic as
//! `art/claude-cozy/figur/schwimmposen.py`, which proves the clearance between
//! ring, jacket, backpack, sleeves and gloves over a whole stroke.
//! Figure space: metres, sole at zero, +Y up, -Z forward, side +1 = right.
use bevy::math::{Mat3, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// Centre of the ring on the standing figure.
pub const ANCHOR: Vec3 = Vec3::new(0., 1., 0.055);
const RING_LEAN: [f32; 2] = [0.026_179_94, 0.122_173_05];
/// In first person the own chest stays lower than the partner sees it.
const EGO_LEAN_MAX: f32 = 0.157_079_63;
const WRIST: Vec3 = Vec3::new(0.070, -0.047, 0.105);
const LOWER: Vec3 = Vec3::new(0., -0.27, -0.015);
const UPPER: f32 = 0.31;
const ELBOW_POLE: Vec3 = Vec3::new(1.1, 1.15, 0.75);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    pub shoulder: Quat,
    pub elbow: Quat,
    pub hand: Quat,
    pub hand_at: Vec3,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub head: Quat,
    /// Right, left.
    pub arms: [Arm; 2],
    pub hips: [Quat; 2],
    pub knees: [Quat; 2],
    /// Whole body tilt about [`ANCHOR`], positive forwards.
    pub lean: f32,
    pub ring_lean: f32,
    /// Lowering of the whole figure for a crouch.
    pub drop_m: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EgoPose {
    /// Common shift of ring and hands towards the view. The chest only
    /// follows its horizontal part.
    pub shift: Vec3,
    pub lean: f32,
    pub ring_lean: f32,
    /// Grip origin and rotation of the right and left glove.
    pub hands: [(Vec3, Quat); 2],
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub(crate) fn wrist(side: f32) -> Vec3 {
    WRIST * Vec3::new(side, 1., 1.)
}
fn hand_rest() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}
fn twist(q: Quat, axis: Vec3) -> f32 {
    let q = if q.w < 0. { -q } else { q };
    2. * q.xyz().dot(axis).atan2(q.w)
}

/// Wrist and glove rotation before the body leans. Paddling: dip in front,
/// push back beside the ring, return above the surface. Floating: both hands
/// sway gently on the water.
fn hand(side: f32, phase: f32, stroke: f32) -> (Vec3, Quat) {
    let (s, c) = (phase + if side < 0. { PI } else { 0. } * stroke).sin_cos();
    let float = Vec3::new(0.645 + 0.015 * c, 1.130 + 0.015 * c, -0.120 + 0.105 * s);
    let paddle = Vec3::new(
        0.615 - 0.065 * s - 0.020 * c,
        1.118 + 0.068 * c,
        -0.235 - 0.170 * s,
    );
    let mut at = float.lerp(paddle, stroke);
    at.x *= side;
    let down = mix(0.50 + 0.10 * c, 0.62 - 0.34 * s - 0.10 * c, stroke);
    let yaw = mix(0.55 - 0.30 * s, 0.16 + 0.10 * s, stroke);
    let roll = mix(1.15 + 0.25 * s, 1.30, stroke);
    (
        at,
        Quat::from_rotation_y(-side * yaw)
            * Quat::from_rotation_x(-down)
            * Quat::from_rotation_z(side * roll),
    )
}

/// Two-bone arm with a raised elbow so the sleeve stays above the ring.
fn water_arm(side: f32, target: Vec3, hand_rot: Quat) -> Arm {
    let wrist = wrist(side);
    let lower = LOWER + hand_rest() * wrist;
    let l2 = lower.length();
    let axis = lower / l2;
    let start = Vec3::new(side * 0.28, 1.37, 0.);
    let delta = target - start;
    let dir = delta.normalize();
    let d = delta
        .length()
        .clamp((UPPER - l2).abs() + 1e-4, UPPER + l2 - 1e-4);
    let pole = (ELBOW_POLE * Vec3::new(side, 1., 1.))
        .reject_from_normalized(dir)
        .normalize();
    let a = (UPPER * UPPER - l2 * l2 + d * d) / (2. * d);
    let elbow = start + dir * a + pole * (UPPER * UPPER - a * a).max(0.).sqrt();
    let shoulder = Quat::from_rotation_arc(Vec3::NEG_Y, (elbow - start).normalize());
    let arc = Quat::from_rotation_arc(axis, (start + dir * d - elbow).normalize());
    let at_wrist = twist(arc.inverse() * hand_rot * hand_rest().inverse(), axis);
    let at_elbow = twist(shoulder.inverse() * arc, axis);
    let lower_world = arc * Quat::from_axis_angle(axis, (at_wrist - at_elbow) * 0.5);
    let hand = lower_world.inverse() * hand_rot;
    Arm {
        shoulder,
        elbow: shoulder.inverse() * lower_world,
        hand,
        hand_at: lower - hand * wrist,
    }
}

/// `stroke` 0 floats, 1 paddles; `lean` are both leans in radians.
pub fn swim(phase: f32, stroke: f32, lean: [f32; 2]) -> Pose {
    let tilt = mix(lean[0], lean[1], stroke);
    let back = Quat::from_rotation_x(tilt);
    let side_pose = |side: f32| {
        let (at, rot) = hand(side, phase, stroke);
        let arm = water_arm(side, back * (at - ANCHOR) + ANCHOR, back * rot);
        let (s, c) = (phase + if side < 0. { PI } else { 0. }).sin_cos();
        let hip = Quat::from_rotation_z(side * mix(0.10, 0.03, stroke))
            * Quat::from_rotation_x(mix(0.26 + 0.20 * s, -0.16 + 0.26 * s, stroke));
        let knee = Quat::from_rotation_x(-mix(0.62 + 0.24 * c, 0.34 + 0.22 * c, stroke));
        (arm, hip, knee)
    };
    let (right, left) = (side_pose(1.), side_pose(-1.));
    Pose {
        head: Quat::from_rotation_x(tilt * 0.80)
            * Quat::from_rotation_y(0.10 * (phase * 0.5).sin() * (1. - stroke)),
        arms: [right.0, left.0],
        hips: [right.1, left.1],
        knees: [right.2, left.2],
        lean: tilt,
        ring_lean: mix(RING_LEAN[0], RING_LEAN[1], stroke),
        drop_m: 0.,
    }
}

/// Same swing as the established walking figure. `amount` 0 stands still.
pub fn walk(phase: f32, amount: f32, crouch: f32) -> Pose {
    let swing = phase.sin() * 0.43 * amount;
    let arm = |side: f32| Arm {
        shoulder: Quat::from_rotation_z(side * 0.16) * Quat::from_rotation_x(side * swing),
        elbow: Quat::from_rotation_x(0.23 + swing.abs() * 0.25),
        hand: hand_rest(),
        hand_at: LOWER,
    };
    let (hip, knee) = (0.95 * crouch, 1.60 * crouch);
    let leg = |side: f32| {
        let s = side * swing;
        (
            Quat::from_rotation_x(hip - s),
            Quat::from_rotation_x(-knee - s.max(0.) * 0.7),
        )
    };
    let (right, left) = (leg(1.), leg(-1.));
    Pose {
        head: Quat::IDENTITY,
        arms: [arm(1.), arm(-1.)],
        hips: [right.0, left.0],
        knees: [right.1, left.1],
        lean: 0.,
        ring_lean: 0.,
        // Both 0.46 m leg bones, folded.
        drop_m: 0.92 - 0.46 * hip.cos() - 0.46 * (knee - hip).cos(),
    }
}

pub fn blend(a: Pose, b: Pose, t: f32) -> Pose {
    let arm = |i: usize| Arm {
        shoulder: a.arms[i].shoulder.slerp(b.arms[i].shoulder, t),
        elbow: a.arms[i].elbow.slerp(b.arms[i].elbow, t),
        hand: a.arms[i].hand.slerp(b.arms[i].hand, t),
        hand_at: a.arms[i].hand_at.lerp(b.arms[i].hand_at, t),
    };
    let both = |a: [Quat; 2], b: [Quat; 2]| [a[0].slerp(b[0], t), a[1].slerp(b[1], t)];
    Pose {
        head: a.head.slerp(b.head, t),
        arms: [arm(0), arm(1)],
        hips: both(a.hips, b.hips),
        knees: both(a.knees, b.knees),
        lean: mix(a.lean, b.lean, t),
        ring_lean: mix(a.ring_lean, b.ring_lean, t),
        drop_m: mix(a.drop_m, b.drop_m, t),
    }
}

/// Keeps the paddling grip so the open sleeve never faces the camera. While
/// floating both hands sway gently and together.
fn ego_hand(side: f32, phase: f32, stroke: f32, level: f32) -> (Vec3, Quat) {
    let (s, c) = (phase + if side < 0. { PI } else { 0. } * stroke).sin_cos();
    let float = Vec3::new(0.600 - 0.030 * s, 1.150 + 0.018 * c, -0.375 - 0.060 * s);
    let paddle = Vec3::new(
        0.615 - 0.065 * s - 0.020 * c,
        1.118 + 0.068 * c - 0.01 * level,
        -0.355 - 0.170 * s,
    );
    let mut at = float.lerp(paddle, stroke);
    at.x *= side;
    let yaw = mix(0.16 + 0.12 * s, 0.16 + 0.10 * s, stroke) - 0.62;
    let down = mix(0.50 - 0.10 * s - 0.05 * c, 0.62 - 0.34 * s - 0.10 * c, stroke);
    (
        at,
        Quat::from_rotation_y(-side * yaw)
            * Quat::from_rotation_x(-down)
            * Quat::from_rotation_z(side * 1.30),
    )
}

/// With a level gaze ring and hands move up into the 45° view; looking down
/// they settle at their true place around the hip.
pub fn ego(phase: f32, stroke: f32, look_pitch: f32, lean: [f32; 2]) -> EgoPose {
    let f = (-look_pitch / 38_f32.to_radians()).clamp(0., 1.);
    let level = 1. - f * f * (3. - 2. * f);
    let shift = Vec3::new(0., 0.20, -0.32) * level;
    let glove = |side: f32| {
        let (at, rot) = ego_hand(side, phase, stroke, level);
        (at - rot * wrist(side) + shift, rot)
    };
    EgoPose {
        shift,
        lean: mix(lean[0], lean[1], stroke).min(EGO_LEAN_MAX),
        ring_lean: mix(RING_LEAN[0], RING_LEAN[1], stroke),
        hands: [glove(1.), glove(-1.)],
    }
}

/// Rotation about the ring centre instead of the sole.
pub fn about_anchor(rotation: Quat) -> (Vec3, Quat) {
    (ANCHOR - Mat3::from_quat(rotation) * ANCHOR, rotation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    const LEAN: [f32; 2] = [0.069_813_17, 0.366_519_14];

    #[test]
    fn hands_reach_their_target_without_stretching_an_arm() {
        for k in 0..=4 {
            let stroke = k as f32 / 4.;
            for i in 0..48 {
                let phase = TAU * i as f32 / 48.;
                let pose = swim(phase, stroke, LEAN);
                let back = Quat::from_rotation_x(pose.lean);
                for (arm, side) in pose.arms.iter().zip([1., -1.]) {
                    let (at, rot) = hand(side, phase, stroke);
                    let target = back * (at - ANCHOR) + ANCHOR;
                    let lower = arm.shoulder * arm.elbow;
                    let hand_world = lower * arm.hand;
                    let reached = Vec3::new(side * 0.28, 1.37, 0.)
                        + arm.shoulder * Vec3::NEG_Y * UPPER
                        + lower * arm.hand_at
                        + hand_world * wrist(side);
                    assert!(reached.distance(target) < 0.002, "{stroke} {i} {side}");
                    assert!(hand_world.dot(back * rot).abs() > 0.9999);
                }
            }
        }
    }

    #[test]
    fn stroke_is_seamless_alternating_and_never_horizontal() {
        let a = swim(0., 1., LEAN);
        let b = swim(TAU, 1., LEAN);
        assert!(a.arms[0].shoulder.dot(b.arms[0].shoulder).abs() > 0.99999);
        assert!(a.lean < 25_f32.to_radians() && a.ring_lean < a.lean);
        // Opposite arms while paddling, both together while floating.
        let z = |p: f32, s: f32, side: f32| hand(side, p, s).0.z;
        assert!((z(1.2, 1., 1.) - z(1.2 + PI, 1., -1.)).abs() < 1e-5);
        assert!((z(1.2, 0., 1.) - z(1.2, 0., -1.)).abs() < 1e-5);
        // Smooth from frame to frame, also through both blends.
        for stroke in [0., 0.5, 1.] {
            for i in 0..240 {
                let p = |i: i32| swim(TAU * i as f32 / 240., stroke, LEAN);
                let (a, b) = (p(i), p(i + 1));
                for k in 0..2 {
                    assert!(a.arms[k].elbow.angle_between(b.arms[k].elbow) < 0.12);
                    assert!(a.hips[k].angle_between(b.hips[k]) < 0.05);
                }
            }
        }
    }

    #[test]
    fn crouch_keeps_the_sole_height_consistent() {
        assert_eq!(walk(0., 0., 0.).drop_m, 0.);
        let low = walk(0., 0., 1.).drop_m;
        assert!((0.2..0.4).contains(&low));
        let half = blend(walk(0., 0., 0.), walk(0., 0., 1.), 0.5);
        assert!((half.drop_m - low / 2.).abs() < 1e-6);
    }
}
