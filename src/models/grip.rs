//! Shared visual contact targets for decorative game props.
//! All coordinates are renderer-only. They never affect a tool's gameplay.
use super::{animation::MotionPose, early::ToolModelSpec};
use bevy::prelude::*;

pub const SHOULDER_Y: f32 = 1.37;
pub const UPPER: f32 = 0.31;
pub const LOWER: Vec3 = Vec3::new(0.0, -0.27, -0.015);
/// Real wrist inside the sleeve opening, seen from the right hand joint (which
/// sits in the palm, at the tool). Mirrored for the left hand.
pub const WRIST: Vec3 = Vec3::new(0.070, -0.047, 0.105);
pub const STRIKE_CONTACT_X: f32 = -0.083;

#[derive(Clone, Copy, Debug)]
pub struct HandGrip {
    pub local: Vec3,
    /// Pocket for middle, ring and little finger.
    pub curl: f32,
    /// Separate index finger; closes further while the trigger is pulled.
    pub index: f32,
}
pub fn shoulder(right: bool) -> Vec3 {
    Vec3::new(if right { 0.28 } else { -0.28 }, SHOULDER_Y, 0.0)
}
pub fn hand_grip(
    key: &str,
    spec: ToolModelSpec,
    right: bool,
    motion: MotionPose,
) -> Option<HandGrip> {
    let anchor = if right { Vec3::ZERO } else { spec.left_grip? };
    let stock = key == "feuerstock";
    let lighter = matches!(key, "feuerzeug" | "sturmfeuerzeug");
    let pressure = if stock {
        (motion.strike_x / STRIKE_CONTACT_X).clamp(0.0, 1.0)
    } else {
        0.0
    };
    // The glove closes around a vertical bar 39 mm beside the palm centre.
    // Wide blocks rest against the leather palm instead.
    let pad = match (right, stock, lighter) {
        (true, true, _) => Vec3::new(0.057 + motion.strike_x, 0.006, -0.026),
        (false, true, _) => Vec3::new(-0.066, -0.016, -0.026),
        (true, _, true) => Vec3::new(0.047, -0.020, -0.012),
        (true, ..) => Vec3::new(0.039, -0.062, 0.010),
        (false, ..) => Vec3::new(-0.039, -0.056, -0.008),
    };
    let curl = if stock {
        0.30 + 0.06 * pressure
    } else if lighter {
        0.44
    } else {
        0.62
    };
    Some(HandGrip {
        local: anchor + pad,
        curl,
        index: if stock || lighter || !right {
            curl
        } else {
            0.36 + 0.26 * motion.shot_flash
        },
    })
}
pub fn ego_origin(key: &str, motion: MotionPose) -> Vec3 {
    let base = if key == "feuerstock" {
        Vec3::new(0.12, -0.30, -0.52)
    } else {
        super::early::RIGHT_GRIP
    };
    base + motion.offset
}

fn far_grip(spec: ToolModelSpec) -> bool {
    spec.left_grip.is_some_and(|grip| grip.z < -0.28)
}
/// Steep looks are damped for the figure: arms cannot follow a tool straight
/// down or up without folding the forearm through the glove.
/// A far front grip leaves the left arm less room downwards.
pub fn held_pitch(spec: ToolModelSpec, pitch: f32) -> f32 {
    let free = pitch.clamp(if far_grip(spec) { -0.175 } else { -0.785 }, 0.785);
    free + (pitch - free) * 0.3
}
fn wrist(right: bool) -> Vec3 {
    Vec3::new(if right { WRIST.x } else { -WRIST.x }, WRIST.y, WRIST.z)
}
/// Pick a camera-independent position in front of the partner's chest,
/// within both padded-arm reach envelopes even if she looks up/down.
pub fn partner_origin(key: &str, spec: ToolModelSpec, rot: Quat, motion: MotionPose) -> Vec3 {
    let side = if key == "feuerstock" {
        0.11
    } else if far_grip(spec) {
        0.06 // closer to the middle, so the left arm reaches as well
    } else {
        0.18
    };
    let mut origin = Vec3::new(side, 1.08, -0.46) + motion.offset;
    // Looking down lowers the tool as well.
    origin.y -= 0.35 * (rot * Vec3::Z).y.max(0.0);
    // Alternating projections onto the two arm reach spheres, and keep
    // visual props outside the torso. No physical collision is changed.
    for _ in 0..24 {
        for right in [true, false] {
            let Some(grip) = hand_grip(key, spec, right, motion) else {
                continue;
            };
            let center = shoulder(right) - rot * (grip.local + wrist(right));
            let delta = origin - center;
            let length = delta.length();
            if length > 0.485 {
                origin = center + delta * (0.485 / length);
            }
        }
        origin.z = origin.z.min(-0.22);
    }
    origin
}

#[derive(Clone, Copy)]
pub struct ArmPose {
    pub shoulder: Quat,
    pub elbow: Quat,
    pub hand: Quat,
    /// Translation of the hand joint below the elbow joint.
    pub hand_at: Vec3,
}
/// Hand rotation of the modelled rest pose, relative to the forearm.
fn hand_rest() -> Quat {
    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
}
fn twist(rotation: Quat, axis: Vec3) -> f32 {
    let q = if rotation.w < 0.0 {
        -rotation
    } else {
        rotation
    };
    2.0 * q.xyz().dot(axis).atan2(q.w)
}
/// Rest translation of a hand joint, whatever tool pose it currently shows.
pub fn hand_rest_translation(right: bool, joint: &Transform) -> Vec3 {
    if joint.translation.distance(LOWER) < 0.001 {
        return joint.translation;
    }
    joint.translation + joint.rotation * wrist(right) - hand_rest() * wrist(right)
}
/// Two-bone pose for held tools. The forearm ends at the real wrist in the
/// sleeve opening and the hand turns there, so sleeve, fur cuff and glove stay
/// together. Forearm twist is shared evenly by elbow and wrist.
pub fn tool_arm(right: bool, target: Vec3, hand_rot: Quat) -> ArmPose {
    let start = shoulder(right);
    let wrist = wrist(right);
    let lower = LOWER + hand_rest() * wrist;
    let l2 = lower.length();
    let axis = lower / l2;
    let delta = target + hand_rot * wrist - start;
    let dir = delta.normalize_or(Vec3::NEG_Z);
    let d = delta
        .length()
        .clamp((UPPER - l2).abs() + 1e-4, UPPER + l2 - 1e-4);
    let down = (hand_rot * Vec3::Z).y.clamp(0.0, 1.0);
    let side = if right { 1.0 } else { -1.0 };
    // A hand close to the body sends the elbow outwards; otherwise the fur
    // cuff would end up inside the folded upper arm.
    let close = ((0.36 - d) / 0.10).clamp(0.0, 1.0);
    let pole = Vec3::new(side, 0.4 + 0.8 * down, 1.5)
        .lerp(Vec3::new(1.6 * side, 0.3, 0.2), close)
        .reject_from_normalized(dir)
        .normalize_or(dir.any_orthonormal_vector());
    let a = (UPPER * UPPER - l2 * l2 + d * d) / (2.0 * d);
    let h = (UPPER * UPPER - a * a).max(0.0).sqrt();
    let elbow = start + dir * a + pole * h;
    let shoulder_rot = Quat::from_rotation_arc(Vec3::NEG_Y, (elbow - start).normalize());
    let arc = Quat::from_rotation_arc(axis, (start + dir * d - elbow).normalize());
    let at_wrist = twist(arc.inverse() * hand_rot * hand_rest().inverse(), axis);
    let at_elbow = twist(shoulder_rot.inverse() * arc, axis);
    let lower_world = arc * Quat::from_axis_angle(axis, (at_wrist - at_elbow) * 0.5);
    let hand = lower_world.inverse() * hand_rot;
    ArmPose {
        shoulder: shoulder_rot,
        elbow: shoulder_rot.inverse() * lower_world,
        hand,
        hand_at: lower - hand * wrist,
    }
}
/// Analytic cosmetic two-bone pose; elbow bends outward/down rather than
/// cutting across the torso. Joint transforms retain original rest lengths.
pub fn arm_pose(right: bool, target: Vec3, hand_rot: Quat) -> ArmPose {
    let start = shoulder(right);
    let delta = target - start;
    let dir = delta.normalize_or(Vec3::NEG_Z);
    let l2 = LOWER.length();
    let d = delta
        .length()
        .clamp((UPPER - l2).abs() + 1e-4, UPPER + l2 - 1e-4);
    let pole = Vec3::new(if right { 1.0 } else { -1.0 }, -0.8, 0.32)
        .reject_from_normalized(dir)
        .normalize_or(dir.any_orthonormal_vector());
    let a = (UPPER * UPPER - l2 * l2 + d * d) / (2.0 * d);
    let h = (UPPER * UPPER - a * a).max(0.0).sqrt();
    let elbow = start + dir * a + pole * h;
    let wrist = start + dir * d;
    let shoulder_rot = Quat::from_rotation_arc(Vec3::NEG_Y, (elbow - start).normalize());
    let lower_world = Quat::from_rotation_arc(LOWER.normalize(), (wrist - elbow).normalize());
    ArmPose {
        shoulder: shoulder_rot,
        elbow: shoulder_rot.inverse() * lower_world,
        hand: lower_world.inverse() * hand_rot,
        hand_at: LOWER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::Balancing, models::early::model_spec};
    #[test]
    fn all_13_props_remain_within_arm_reach_and_preserve_contact() {
        let values = Balancing::try_load().unwrap();
        for key in values.werkzeuge.keys() {
            let Some(spec) = model_spec(key) else {
                assert_eq!(key, "atem");
                continue;
            };
            for pitch in [-85.0_f32, -60.0, -30.0, 0.0, 30.0, 60.0, 85.0] {
                for offset in [Vec3::ZERO, Vec3::new(0.015, -0.021, 0.045)] {
                    let motion = MotionPose {
                        offset,
                        rotate: Quat::from_rotation_x(0.057),
                        shot_flash: 0.0,
                        strike_x: if key == "feuerstock" {
                            STRIKE_CONTACT_X
                        } else {
                            0.0
                        },
                    };
                    let rot =
                        Quat::from_rotation_x(held_pitch(spec, pitch.to_radians())) * motion.rotate;
                    let origin = partner_origin(key, spec, rot, motion);
                    assert!(origin.z <= -0.22);
                    for right in [true, false] {
                        let Some(grip) = hand_grip(key, spec, right, motion) else {
                            continue;
                        };
                        let target = origin + rot * grip.local;
                        let pose = tool_arm(right, target, rot);
                        let elbow_world = pose.shoulder * pose.elbow;
                        let reached = shoulder(right)
                            + pose.shoulder * Vec3::NEG_Y * UPPER
                            + elbow_world * pose.hand_at;
                        assert!(
                            target.distance(reached) < 0.002,
                            "{key}, {pitch}, {right}: {target:?} != {reached:?}"
                        );
                        let joint =
                            Transform::from_translation(pose.hand_at).with_rotation(pose.hand);
                        assert!(hand_rest_translation(right, &joint).distance(LOWER) < 1e-4);
                        assert!((elbow_world * pose.hand).dot(rot).abs() > 0.99999);
                    }
                }
            }
        }
    }
    #[test]
    fn striker_right_hand_moves_exactly_with_confirmed_contact() {
        let spec = model_spec("feuerstock").unwrap();
        let idle = hand_grip("feuerstock", spec, true, MotionPose::default()).unwrap();
        let firing = hand_grip(
            "feuerstock",
            spec,
            true,
            MotionPose {
                strike_x: STRIKE_CONTACT_X,
                ..default()
            },
        )
        .unwrap();
        assert!(((firing.local - idle.local).x - STRIKE_CONTACT_X).abs() < 1e-6);
        assert!(firing.curl > idle.curl);
        let burner = model_spec("flammenwerfer").unwrap();
        let trigger = |shot_flash| {
            let motion = MotionPose {
                shot_flash,
                ..default()
            };
            hand_grip("flammenwerfer", burner, true, motion).unwrap()
        };
        assert!(trigger(1.0).index > trigger(0.0).index);
        assert_eq!(trigger(1.0).curl, trigger(0.0).curl);
        assert_eq!(spec.outlets[0].unwrap().x, -0.13);
    }
}
