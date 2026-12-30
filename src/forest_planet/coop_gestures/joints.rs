//! Last, reversible joint layer on the real GLB. Never touches feet, avatar
//! root, camera, tool mount, physics components or player transforms.
use super::{
    ik::Chain,
    motion::{Fingers, Pose},
};
use crate::global_swim_pose::Arm;
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Joints {
    pub shoulder: Entity,
    pub elbow: Entity,
    pub hand: Entity,
    pub fingers: [Entity; 8],
}

#[derive(Clone, Copy)]
pub(crate) struct Solved {
    arms: [Option<Arm>; 2],
    fingers: [Fingers; 2],
    blend: f32,
    head: Quat,
}
fn side(i: usize) -> f32 {
    if i == 0 { 1. } else { -1. }
}

impl Solved {
    pub fn from_pose(p: Pose) -> Option<Self> {
        let mut arms = [None; 2];
        let mut fingers = [Fingers::Curl([0.; 2]); 2];
        for (i, h) in p.arms.into_iter().enumerate() {
            if let Some(h) = h {
                arms[i] = Some(Chain::original(side(i)).gesture(h, side(i), p.blend)?);
                fingers[i] = h.fingers;
            }
        }
        let head = Quat::IDENTITY.slerp(p.head, p.blend).normalize();
        Some(Self {
            arms,
            fingers,
            blend: p.blend,
            head,
        })
    }
    pub fn grips(self, base: Transform) -> [Option<Transform>; 2] {
        std::array::from_fn(|i| self.arms[i].map(|a| base * Chain::original(side(i)).grip(a)))
    }
}

#[derive(Clone, Copy)]
enum Digit {
    Index(bool),
    Pocket(bool),
    Thumb,
}

impl Digit {
    fn named(name: &str) -> Option<Self> {
        if name == "Joint_Thumb" {
            return Some(Self::Thumb);
        }
        let name = name.strip_prefix("Joint_Finger_")?;
        let joint = name.strip_suffix("_Tip").unwrap_or(name);
        match joint {
            "1" => Some(Self::Index(joint != name)),
            "2" | "3" | "4" => Some(Self::Pocket(joint != name)),
            _ => None,
        }
    }

    fn open(self, side: f32) -> Quat {
        // Absolute joint space of the open HandLeder surface. The avatar
        // tucks its thumb at rest, while the ego glove starts at identity.
        match self {
            Self::Index(tip) => Quat::from_rotation_y(side * if tip { -0.03 } else { -0.80 }),
            Self::Pocket(tip) => Quat::from_rotation_y(side * if tip { -0.06 } else { -0.77 }),
            Self::Thumb => {
                Quat::from_rotation_z(-1.28 * side) * Quat::from_rotation_y(-0.35 * side)
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Applied {
    // Entity generations are checked by Bevy. Restore only where this exact
    // transform still owns the joint, including the changing cuff offset.
    changed: Vec<(Entity, Transform, Transform)>,
}
impl Applied {
    fn write(&mut self, w: &mut World, id: Entity, edit: impl FnOnce(&mut Transform)) {
        if let Some(mut t) = w.get_mut::<Transform>(id) {
            let before = *t;
            edit(&mut t);
            self.changed.push((id, before, *t));
        }
    }

    pub fn restore(&mut self, w: &mut World) {
        for (e, before, after) in self.changed.drain(..).rev() {
            if let Some(mut t) = w.get_mut::<Transform>(e)
                && *t == after
            {
                *t = before;
            }
        }
    }

    fn bend(&mut self, w: &mut World, i: usize, id: Entity, digit: Digit, p: &Solved) {
        match p.fingers[i] {
            Fingers::HighFive => self.write(w, id, |t| {
                t.rotation = t.rotation.slerp(digit.open(side(i)), p.blend).normalize();
            }),
            Fingers::Curl([index, pocket]) => {
                let (angle, tip) = match digit {
                    Digit::Index(tip) => (index, tip),
                    Digit::Pocket(tip) => (pocket, tip),
                    Digit::Thumb => return,
                };
                let a = angle * p.blend * side(i) * if tip { 0.76 } else { 1. };
                self.write(w, id, |t| {
                    t.rotation = (t.rotation * Quat::from_rotation_y(a)).normalize();
                });
            }
        }
    }

    pub fn remote(&mut self, w: &mut World, joints: [Joints; 2], head: Entity, p: Solved) {
        self.write(w, head, |t| t.rotation = (t.rotation * p.head).normalize());
        for (i, j) in joints.into_iter().enumerate() {
            let Some(a) = p.arms[i] else {
                continue;
            };
            self.write(w, j.shoulder, |t| t.rotation = a.shoulder);
            self.write(w, j.elbow, |t| t.rotation = a.elbow);
            self.write(w, j.hand, |t| {
                t.translation = a.hand_at;
                t.rotation = a.hand;
            });
            for (f, id) in j.fingers.into_iter().enumerate() {
                let tip = f % 2 == 1;
                let digit = if f < 2 {
                    Digit::Index(tip)
                } else {
                    Digit::Pocket(tip)
                };
                self.bend(w, i, id, digit, &p);
            }
            if p.fingers[i] == Fingers::HighFive
                && let Some(thumb) = w.get::<Children>(j.hand).and_then(|children| {
                    children.iter().find(|&e| {
                        w.get::<Name>(e)
                            .is_some_and(|n| n.as_str() == "Joint_Thumb")
                    })
                })
            {
                self.bend(w, i, thumb, Digit::Thumb, &p);
            }
        }
    }

    pub fn ego(&mut self, w: &mut World, gloves: [Entity; 2], p: Solved) {
        // Each separate glove has its own Grip and duplicate finger names.
        // Match only descendants of that already selected, loaded root.
        for (i, root) in gloves.into_iter().enumerate() {
            if p.arms[i].is_none() {
                continue;
            }
            let mut query = w.query::<&Children>();
            let parts: Vec<_> = query
                .query(w)
                .iter_descendants(root)
                .filter_map(|e| Some((e, Digit::named(w.get::<Name>(e)?.as_str())?)))
                .collect();
            for (entity, digit) in parts {
                self.bend(w, i, entity, digit, &p);
            }
        }
    }
}

#[cfg(test)]
#[path = "glove_tests.rs"]
mod tests;
