//! Poses for the imported winter figures. The host chooses one E208 glove
//! contact in body-space metres. A renderer samples the same curve using its
//! existing, rebased figure and the existing two-bone arm solver. No clock,
//! camera, foot movement, randomness or gameplay state lives here.
use bevy::math::{DMat3, DVec3, Mat3, Quat, Vec3};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    pub foot: DVec3,
    pub heading: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact {
    pub point: DVec3,
    /// Outward normal of the host's mitten. The guest uses its negative.
    pub normal: DVec3,
    pub up: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Move {
    Wave,
    Point(DVec3),
    Cheer,
    Village,
    Discovery,
    HighFive(Contact),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    /// Right, left. None leaves the normal gait alone.
    pub arms: [Option<Hand>; 2],
    pub head: Quat,
    /// Apply to the ordinary pose, including the additive head rotation.
    pub blend: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hand {
    /// Origin and orientation of the GLB hand node (Grip in first person),
    /// both relative to the figure, +Y up, -Z forward.
    pub wrist: Vec3,
    pub rotation: Quat,
    /// Signed twist about the local elbow-to-cuff axis. Keeps the parka
    /// sleeve aligned while the index and mitten turn towards their goal.
    pub forearm_roll: f32,
    pub fingers: Fingers,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fingers {
    /// Add to the authored rest of the index and mitten pocket.
    Curl([f32; 2]),
    /// The two original rigs have different thumb rests. Both must open
    /// to the same absolute finger angles before the hands approach.
    HighFive,
}

// HandLeder on the heel of the open right palm. Mirror local X for the
// left glove. Shared by the three body LODs and the separate Grip models.
// The padded fabric on the back of the hand is on the opposite side.
const SUPPORT: Vec3 = Vec3::new(-0.001_699_399, -0.013_289_217, 0.005_864_718);
const NORMAL: Vec3 = Vec3::new(-0.962_919_35, 0.154_067_1, -0.221_471_46);
const LEATHER: Vec3 = Vec3::new(-0.80, 0., 0.524);
const INDEX_BASE: Vec3 = Vec3::new(0.047, 0.046, -0.024);
// Measured open index axis from its joint towards the tip of the leather.
const INDEX: Vec3 = Vec3::new(-0.066, 0.004, -0.084);
const SHOULDER: Vec3 = Vec3::new(0.28, 1.37, 0.);
const CUFF: Vec3 = Vec3::new(0.070, -0.047, 0.105);
const READY: Vec3 = Vec3::new(0.32, 1.58, -0.30);
/// First touch. The hold gives both renderers time to show the same beat.
pub(crate) const CLAP_PHASE: f32 = 0.46;
pub(crate) const RELEASE: f32 = 0.58;
const LIFT: f32 = 0.24;

impl Body {
    fn axes(self) -> Option<DMat3> {
        let up = self.foot.try_normalize()?;
        let right = self.heading.cross(up).try_normalize()?;
        Some(DMat3::from_cols(right, up, right.cross(up)))
    }

    /// The two players face one another. Host right and guest left line
    /// up on the same side, independent of which player sent the invite.
    pub(super) fn clap_shoulder(self, actor: usize) -> Option<DVec3> {
        Some(self.foot + self.axes()? * (SHOULDER * side(actor)).as_dvec3())
    }
}

fn basis(normal: Vec3, fingers: Vec3) -> Option<Mat3> {
    let z = normal.try_normalize()?;
    let x = fingers.cross(z).try_normalize()?;
    Some(Mat3::from_cols(x, z.cross(x), z))
}

fn side(i: usize) -> Vec3 {
    Vec3::new(if i == 0 { 1. } else { -1. }, 1., 1.)
}

impl Hand {
    fn reachable(self, i: usize) -> bool {
        // Both contracts matter. The original held-tool IK limits the grip,
        // the winter sleeve ends at the anatomical wrist inside the cuff.
        let mirror = side(i);
        let grip = self.wrist - SHOULDER * mirror;
        let cuff = grip + self.rotation * (CUFF * mirror);
        let lower = Vec3::new(0., -0.27, -0.015);
        let lower_to_cuff = lower + Vec3::new(CUFF.x, CUFF.z, -CUFF.y);
        self.rotation.is_normalized()
            && self.forearm_roll.is_finite()
            && (0.13..=0.31 + lower.length() - 0.012).contains(&grip.length())
            // Leave enough bend at full extension for the jacket seam.
            && (0.14..=0.31 + lower_to_cuff.length() - 0.015).contains(&cuff.length())
    }
}

impl Contact {
    fn hand(self, body: Body, axes: DMat3, actor: usize, extension: f32) -> Option<Hand> {
        if !self.normal.is_normalized() || !self.up.is_normalized() {
            return None;
        }
        let to_local = axes.transpose();
        let outward = if actor == 0 {
            self.normal
        } else {
            -self.normal
        };
        let normal = (to_local * outward).as_vec3();
        let contact = basis(normal, (to_local * self.up).as_vec3())?;
        let mirror = side(actor);
        let glove = basis(NORMAL * mirror, Vec3::NEG_Z)?;
        // A little splay within the common plane reveals the other mitten
        // beyond one's own fingers. The two outward axes point opposite ways.
        let at_contact = Quat::from_axis_angle(normal.normalize(), 0.17)
            * Quat::from_mat3(&(contact * glove.transpose())).normalize();
        // Subtract in f64 before converting to the active figure's coordinates.
        let touch =
            (to_local * (self.point - body.foot)).as_vec3() - at_contact * (SUPPORT * mirror);
        let ready = READY * mirror;
        // The GLB hood flares around the scarf. The sleeve needs the most
        // clearance near the centre line below the brow. Reject a contact
        // that crosses this envelope or starts on the far side of the plane.
        let lateral = touch.x * mirror.x;
        let hood = 0.364 - 0.3 * lateral - 0.40 * (touch.y - 1.60).max(0.);
        let travel = (touch - ready).dot(normal);
        if lateral < 0. || touch.z > -hood.max(0.30) || travel < 0.04 {
            return None;
        }
        // On a short, oblique approach a full wrist bend would swing the
        // first-person sleeve past the meeting plane before the palms arrive.
        // Ease it out within one cuff depth. The actual contact is unchanged.
        let wind_up = (travel / CUFF.z).min(1.) * (1. - extension);
        let hand = Hand {
            wrist: ready.lerp(touch, extension),
            rotation: Quat::from_rotation_x(0.4 * wind_up)
                * Quat::from_rotation_y(0.3 * mirror.x * wind_up)
                * at_contact,
            forearm_roll: -0.60 * mirror.x,
            fingers: Fingers::HighFive,
        };
        hand.reachable(actor).then_some(hand)
    }
}

pub(crate) fn facing(pair: [Body; 2]) -> bool {
    for i in 0..2 {
        let Some(axes) = pair[i].axes() else {
            return false;
        };
        let delta = pair[1 - i].foot - pair[i].foot;
        // Aiming past the raised shoulder puts the partner directly in
        // the lateral swing. Use the existing face-each-other hint.
        if delta.dot(axes.x_axis) * f64::from(side(i).x) > f64::from(SHOULDER.x) {
            return false;
        }
        if delta
            .reject_from_normalized(axes.y_axis)
            .try_normalize()
            .is_none_or(|along| along.dot(-axes.z_axis) < 0.5)
        {
            return false;
        }
    }
    true
}

/// Candidate heights along the shared vertical are tried in descending
/// order. Distance, solid obstructions and locomotion are the caller's gates.
pub(crate) fn plan(pair: [Body; 2]) -> Option<Contact> {
    if !facing(pair) {
        return None;
    }
    let axes = [pair[0].axes()?, pair[1].axes()?];
    let up = (axes[0].y_axis + axes[1].y_axis).try_normalize()?;
    let (a, b) = (pair[0].clap_shoulder(0)?, pair[1].clap_shoulder(1)?);
    let normal = (b - a).try_normalize()?;
    // Both arms reach slightly inward to keep the gesture in view without
    // turning the camera or hiding the partner behind the mittens.
    let centre = a.lerp(b, 0.5) - normal.cross(up).try_normalize()? * 0.09;
    for rise in [0.235, 0.20, 0.16, 0.12, 0.08] {
        let c = Contact {
            point: centre + up * rise,
            normal,
            up,
        };
        // The wrist travels on a segment. Check the turning cuff during
        // the stroke, too, before offering this contact to either player.
        if (0..2).all(|i| {
            [0., 0.25, 0.5, 0.75, 1.]
                .into_iter()
                .all(|t| c.hand(pair[i], axes[i], i, t).is_some())
        }) {
            return Some(c);
        }
    }
    None
}

fn ease(from: f32, to: f32, phase: f32) -> f32 {
    let t = ((phase - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn open(i: usize, wrist: Vec3, roll: f32, forearm_roll: f32) -> Hand {
    let mirror = side(i);
    let front = basis(Vec3::NEG_Z, Vec3::Y).unwrap();
    let glove = basis(LEATHER * mirror, INDEX * mirror).unwrap();
    Hand {
        wrist: wrist * mirror,
        rotation: Quat::from_rotation_z(mirror.x * roll)
            * Quat::from_rotation_x(-0.62)
            * Quat::from_rotation_y(-0.62 * mirror.x)
            * Quat::from_mat3(&(front * glove.transpose())).normalize(),
        forearm_roll: mirror.x * forearm_roll,
        fingers: Fingers::Curl([0.; 2]),
    }
}

fn point(body: Body, axes: DMat3, target: DVec3, t: f32) -> Option<([Option<Hand>; 2], Quat)> {
    let local = (axes.transpose() * (target - body.foot)).as_vec3();
    if !local.is_finite() || local.z >= 0. {
        return None;
    }
    // Use the near arm. The finger ray starts in front of the parka even
    // when the marked object lies at our feet. Keep it aimed at the same
    // world point during both the extension and the little second nudge.
    let i = usize::from(local.x < 0.);
    let mirror = side(i);
    let aim = (local - Vec3::new(0.35, 1.37, -0.20) * mirror).try_normalize()?;
    let down = (-aim.y).max(0.);
    let up = aim.y.max(0.);
    let out = (aim.x * mirror.x).max(0.);
    // Bring an in-line point into the actual first-person frustum. The
    // raised index is re-aimed at the same hit, with no camera offset.
    let front = (1. - aim.x.abs()).powi(3) * (1. - up) * (-aim.z).max(0.);
    let pivot = Vec3::new(
        0.4 + 0.17 * out - 0.068 * front,
        1.36 - 0.26 * down + 0.27 * up + 0.14 * front,
        -0.32 + 0.19 * down + 0.09 * out + 0.15 * up - 0.043 * front,
    ) * mirror;
    let delta = local - pivot;
    let direction = delta.try_normalize()?;
    // At our boots the index can point a little back. Near the hood it
    // must stay in front. Unsafe poses leave just the regular world ping.
    let back_limit = if direction.y < -0.75 {
        0.40
    } else {
        -0.15 - 0.30 * up
    };
    if delta.length() < 0.30 || direction.z > back_limit {
        return None;
    }
    // Roll the mitten inwards when pointing just across the chest instead
    // of twisting the sleeve over the glove. The index ray stays fixed.
    let inward = (-direction.x * mirror.x).max(0.);
    let roll = -1.5 + 0.45 * down - 0.7 * out - 1.1 * up + 0.9 * inward * (1. - down);
    let rotation = Quat::from_axis_angle(direction, roll * mirror.x)
        * Quat::from_rotation_arc(Vec3::NEG_Z, direction)
        * Quat::from_rotation_arc((INDEX * mirror).normalize(), Vec3::NEG_Z);
    let reach = 0.13 + 0.045 * ease(0.10, 0.34, t)
        - 0.033 * (ease(0.40, 0.52, t) - ease(0.52, 0.63, t))
        - 0.035 * ease(0.75, 0.94, t);
    let mut arms = [None; 2];
    arms[i] = Some(Hand {
        wrist: pivot + direction * reach - rotation * (INDEX_BASE * mirror),
        rotation,
        forearm_roll: (-0.5 + 2.25 * down * out) * mirror.x,
        fingers: Fingers::Curl([0., 0.62]),
    });
    let head = Quat::from_rotation_y(-0.48 * aim.x) * Quat::from_rotation_x(0.34 * aim.y);
    Some((arms, head))
}

fn both(f: impl Fn(usize) -> Hand) -> [Option<Hand>; 2] {
    [Some(f(0)), Some(f(1))]
}

/// Normalized host phase only. Missing or out-of-range data relinquishes
/// the pose to ordinary movement. No clamped, indefinitely held animation.
pub(crate) fn sample(body: Body, actor: usize, kind: Move, phase: f32) -> Option<Pose> {
    if actor > 1 || !(0.0..=1.0).contains(&phase) {
        return None;
    }
    let axes = body.axes()?;
    let t = phase;
    let (arms, head) = match kind {
        Move::Wave => {
            // Two supple passes. The wrist leads the head and the second
            // pass settles into a smaller wave before the hand comes down.
            let beat = 2. * TAU * ease(0.1, 0.9, t);
            let sway = beat.sin() * (1. - 0.3 * t);
            let wrist = Vec3::new(0.315 + 0.115 * sway, 1.68 - 0.055 * sway * sway, -0.385);
            (
                [Some(open(0, wrist, 0.2 - 0.44 * sway, -0.4)), None],
                Quat::from_rotation_z(-0.08 + 0.05 * (beat - 0.4).sin()),
            )
        }
        Move::Point(target) => point(body, axes, target, t)?,
        Move::Cheer => {
            // A shared double pump, with opposite leading arms.
            let pump = |i| {
                let p = t - if actor == i { 0. } else { 0.055 };
                let lift = ease(0.06, 0.31, p) - 0.62 * ease(0.34, 0.49, p)
                    + 0.52 * ease(0.49, 0.64, p)
                    - 0.90 * ease(0.68, 0.90, p);
                let mut hand = open(
                    i,
                    Vec3::new(0.28, 1.43, -0.39).lerp(Vec3::new(0.295, 1.765, -0.358), lift),
                    0.28 - 0.30 * lift,
                    0.,
                );
                hand.fingers = Fingers::Curl([0.56, 0.62]);
                hand
            };
            (
                both(pump),
                Quat::from_rotation_x(0.07 - 0.10 * (2. * TAU * t).cos()),
            )
        }
        Move::Village => {
            // Trace a little pitched roof above the brow, then open it out
            // towards the village. The tips never cross the centre seam.
            let open_out = ease(0.37, 0.69, t);
            let wrist = Vec3::new(0.17, 1.76, -0.34).lerp(Vec3::new(0.56, 1.765, -0.18), open_out);
            (
                both(|i| open(i, wrist, 0.74 - 1.17 * open_out, -0.25)),
                Quat::from_rotation_x(-0.06 + 0.20 * open_out),
            )
        }
        Move::Discovery => {
            // Hold both mittens near the scarf, then lift one index finger
            // with a surprised head tilt. Nothing is spawned or collected.
            let aha = ease(0.33, 0.54, t) - 0.23 * ease(0.58, 0.74, t);
            let offer = |i| {
                let lift = if i == actor { aha } else { 0. };
                let wrist = Vec3::new(0.235, 1.51, -0.37).lerp(Vec3::new(0.35, 1.73, -0.35), lift);
                let mut h = open(i, wrist, 0.58 - 0.5 * lift, -0.65);
                h.fingers = Fingers::Curl([0.18 * (1. - lift), 0.62 - 0.20 * (1. - lift)]);
                h
            };
            (
                both(offer),
                Quat::from_rotation_z(side(actor).x * 0.13 * aha)
                    * Quat::from_rotation_x(-0.13 + 0.25 * aha),
            )
        }
        Move::HighFive(contact) => {
            let extend = ease(LIFT, CLAP_PHASE, t) - ease(RELEASE, 1. - LIFT, t);
            let hand = contact.hand(body, axes, actor, extend)?;
            let mut arms = [None; 2];
            arms[actor] = Some(hand);
            (arms, Quat::from_rotation_x(0.08 * extend - 0.04))
        }
    };
    for (i, hand) in arms.iter().enumerate() {
        if hand.is_some_and(|h| !h.reachable(i)) {
            return None;
        }
    }
    let lift = if matches!(kind, Move::HighFive(_)) {
        LIFT
    } else {
        0.20
    };
    Some(Pose {
        arms,
        head,
        blend: ease(0., lift, t) - ease(1. - lift, 1., t),
    })
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
