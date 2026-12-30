//! Last, reversible joint layer on the real GLB. Never touches feet, avatar
//! root, camera, tool mount, physics components or player transforms.
use super::{ik::Chain, motion::Pose};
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
    curl: [[f32; 2]; 2],
    head: Quat,
}
fn side(i: usize) -> f32 {
    if i == 0 { 1. } else { -1. }
}

impl Solved {
    pub fn from_pose(p: Pose) -> Option<Self> {
        let mut arms = [None; 2];
        let mut curl = [[0.; 2]; 2];
        for (i, h) in p.arms.into_iter().enumerate() {
            if let Some(h) = h {
                arms[i] = Some(Chain::original(side(i)).gesture(h, side(i), p.blend)?);
                curl[i] = h.curl.map(|a| a * p.blend);
            }
        }
        let head = Quat::IDENTITY.slerp(p.head, p.blend).normalize();
        Some(Self { arms, curl, head })
    }
    pub fn grips(self, base: Transform) -> [Option<Transform>; 2] {
        std::array::from_fn(|i| self.arms[i].map(|a| base * Chain::original(side(i)).grip(a)))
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

    fn bend(
        &mut self,
        w: &mut World,
        i: usize,
        id: Entity,
        index: bool,
        tip: bool,
        angles: [f32; 2],
    ) {
        let a = angles[usize::from(!index)] * side(i) * if tip { 0.76 } else { 1. };
        self.write(w, id, |t| {
            t.rotation = (t.rotation * Quat::from_rotation_y(a)).normalize()
        });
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
                self.bend(w, i, id, f < 2, f % 2 == 1, p.curl[i]);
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
                .filter_map(|e| {
                    let name = w.get::<Name>(e)?.as_str().strip_prefix("Joint_Finger_")?;
                    let joint = name.strip_suffix("_Tip").unwrap_or(name);
                    matches!(joint, "1" | "2" | "3" | "4").then_some((
                        e,
                        joint == "1",
                        joint != name,
                    ))
                })
                .collect();
            for (entity, index, tip) in parts {
                self.bend(w, i, entity, index, tip, p.curl[i]);
            }
        }
    }
}
