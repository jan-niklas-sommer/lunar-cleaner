//! Same imported two-bone chain for the held tool, land gestures and their ego grips.
//! A tool is solved at its immutable mount. A free hand turns around the cuff,
//! like the existing swim pose, to keep the mitten attached to the sleeve.
use super::motion::{Fingers, Hand};
use crate::global_swim_pose::{self, Arm};
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Chain {
    pub shoulder: Transform,
    pub elbow: Transform,
    pub hand: Transform,
}

impl Chain {
    /// The rest pose checked against the real transforms by ArmRig::bind.
    pub fn original(side: f32) -> Self {
        Self {
            shoulder: Transform::from_xyz(0.28 * side, 1.37, 0.)
                .with_rotation(Quat::from_rotation_z(0.16 * side)),
            elbow: Transform::from_xyz(0., -0.31, 0.).with_rotation(Quat::from_rotation_x(0.23)),
            hand: Transform::from_xyz(0., -0.27, -0.015)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        }
    }

    fn lower(self, cuff: Vec3) -> Vec3 {
        self.hand.translation + self.hand.rotation * cuff
    }

    fn solve(
        self,
        grip: Vec3,
        orientation: Quat,
        elbow_side: f32,
        cuff: Vec3,
        roll: f32,
    ) -> Option<Arm> {
        let at = self.shoulder.translation;
        let up = self.elbow.translation;
        let fore = self.lower(cuff);
        let target = grip + orientation * cuff;
        let (l, r) = (up.length(), fore.length());
        let to = target - at;
        let d = to.length();
        let axis = to.try_normalize()?;
        let clearance = if cuff == Vec3::ZERO { 0.012 } else { 0.006 };
        if !d.is_finite() || d < 0.13 || d > l + r - clearance {
            return None;
        }
        let pole = Vec3::new(elbow_side * 0.9, -1., 0.22);
        let bend = (pole - axis * pole.dot(axis)).try_normalize()?;
        let along = (d * d + l * l - r * r) / (2. * d);
        let h = (l * l - along * along).max(0.).sqrt();
        let elbow = at + axis * along + bend * h;
        let shoulder = (Quat::from_rotation_arc(
            self.shoulder.rotation * up.try_normalize()?,
            (elbow - at).try_normalize()?,
        ) * self.shoulder.rotation)
            .normalize();
        let neutral = shoulder * self.elbow.rotation;
        let lower_axis = fore.try_normalize()?;
        let mut elbow_root =
            (Quat::from_rotation_arc(neutral * lower_axis, (target - elbow).try_normalize()?)
                * neutral)
                .normalize();
        if roll != 0. {
            elbow_root = (elbow_root * Quat::from_axis_angle(lower_axis, roll)).normalize();
        }
        let elbow = (shoulder.inverse() * elbow_root).normalize();
        let hand = (elbow_root.inverse() * orientation).normalize();
        let actual = at + shoulder * up + elbow_root * fore;
        if ![shoulder, elbow, hand]
            .into_iter()
            .all(|q| q.is_finite() && (q.length_squared() - 1.).abs() < 1e-4)
            || actual.distance_squared(target) > 1e-8
        {
            return None;
        }
        Some(Arm {
            shoulder,
            elbow,
            hand,
            hand_at: fore - hand * cuff,
        })
    }

    pub fn tool(self, grip: Vec3, orientation: Quat, side: f32) -> Option<Arm> {
        self.solve(grip, orientation, side, Vec3::ZERO, 0.)
    }

    pub fn gesture(self, h: Hand, side: f32, blend: f32) -> Option<Arm> {
        if !(0. ..=1.).contains(&blend) {
            return None;
        }
        let cuff = global_swim_pose::wrist(side);
        // When pressing palms, drop the elbow under the hand. Flaring it
        // out as for a held tool turns the parka into the other player's cuff.
        let elbow_side = if h.fingers == Fingers::HighFive {
            0.
        } else {
            side
        };
        let solved = self.solve(h.wrist, h.rotation, elbow_side, cuff, h.forearm_roll)?;
        let hand = self.hand.rotation.slerp(solved.hand, blend).normalize();
        let mut shoulder = self
            .shoulder
            .rotation
            .slerp(solved.shoulder, blend)
            .normalize();
        let mut elbow = self.elbow.rotation.slerp(solved.elbow, blend).normalize();
        if h.fingers == Fingers::HighFive {
            // Fold the elbow before lifting the upper arm. A straight blend
            // swings both mittens through each other at waist height. The
            // paired rotations retract the elbow without twisting the wrist.
            let arc = 4. * blend * (1. - blend) * (0.72 + 0.56 * blend);
            let fold = Quat::from_rotation_x(0.73 * arc);
            let outward = Quat::from_rotation_y(-0.68 * side * arc);
            shoulder = (outward * shoulder * fold.inverse()).normalize();
            elbow = (fold * elbow).normalize();
        }
        Some(Arm {
            shoulder,
            elbow,
            hand,
            hand_at: self.lower(cuff) - hand * cuff,
        })
    }

    pub fn grip(self, p: Arm) -> Transform {
        let root = p.shoulder * p.elbow;
        Transform::from_translation(
            self.shoulder.translation + p.shoulder * self.elbow.translation + root * p.hand_at,
        )
        .with_rotation((root * p.hand).normalize())
    }
}

#[cfg(test)]
#[path = "ik_tests.rs"]
mod tests;
