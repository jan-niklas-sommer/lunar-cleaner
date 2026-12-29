//! Small render adapter for E244. Attach a model and a Drape under the same
//! Ground-local parent. The caller owns residency, the active frame and time.
//! No world placement or mutable frost is stored in this layer.
use super::{FindId, Site};
use crate::{global_decor_render::DecorBodyPose, preview_streaming_mesh::LocalFrame};
use bevy::{prelude::*, world_serialization::WorldInstanceReady};

impl Site {
    /// Pose for the shared render parent. Recompute on a floating-origin
    /// change, not from the camera direction or the current LOD.
    pub fn transform(&self, active: LocalFrame) -> Transform {
        DecorBodyPose::from_frame(self.frame).transform(active)
    }

    /// The caller loads family.model() under this parent and attaches this
    /// observer to the actual WorldAssetRoot before the model can render.
    pub fn bind(&self, commands: &mut Commands, model: Entity, recovered: bool) {
        commands
            .entity(model)
            .insert((
                Pending {
                    id: self.id,
                    recovered,
                },
                Visibility::Hidden,
            ))
            .observe(bind_parts);
    }
}

#[derive(Component)]
struct Pending {
    id: FindId,
    recovered: bool,
}

#[derive(Component)]
pub struct InvalidExhibit(pub FindId);

#[derive(Component)]
pub struct Specimen {
    pub id: FindId,
    rest: Transform,
}

pub(super) struct Exhibit {
    pub substrate: Entity,
    pub parts: Vec<(Entity, Transform)>,
}

/// Use the same authored Ground hierarchy for both the lift and the book.
/// An invalid model remains hidden in either view.
pub(super) fn split(
    root: Entity,
    nodes: &Query<(&Name, &Transform)>,
    children: &Query<&Children>,
) -> Option<Exhibit> {
    let ground = children.iter_descendants(root).find(|&e| {
        nodes
            .get(e)
            .is_ok_and(|(name, _)| name.as_str() == "Ground")
    });
    let mut stationary = None;
    let mut parts = Vec::new();
    if let Some(nodes_at_origin) = ground.and_then(|g| children.get(g).ok()) {
        for e in nodes_at_origin.iter() {
            if let Ok((name, transform)) = nodes.get(e) {
                if name.as_str() == "Untergrund" {
                    if stationary.replace(e).is_some() {
                        return None;
                    }
                } else {
                    parts.push((e, *transform));
                }
            }
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(Exhibit {
        substrate: stationary?,
        parts,
    })
}

fn bind_parts(
    ready: On<WorldInstanceReady>,
    roots: Query<&Pending>,
    nodes: Query<(&Name, &Transform)>,
    children: Query<&Children>,
    mut c: Commands,
) {
    let Ok(pending) = roots.get(ready.entity) else {
        return;
    };
    let Some(Exhibit { parts, .. }) = split(ready.entity, &nodes, &children) else {
        error!(
            "{} · expected Ground with Untergrund and specimen",
            pending.id.family.model()
        );
        c.entity(ready.entity).insert(InvalidExhibit(pending.id));
        return;
    };
    // Preserve Deckel, Windrad, Kapsel and Ring_innen as intact hierarchies.
    // The mask excludes Untergrund, so moving its loose rocks, earth or stand
    // with the find would misrepresent which object was actually recovered.
    for (entity, rest) in parts {
        let visibility = if pending.recovered {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        c.entity(entity)
            .insert((Specimen::new(pending.id, rest), visibility));
    }
    c.entity(ready.entity).insert(Visibility::Inherited);
}

impl Specimen {
    pub(crate) fn new(id: FindId, rest: Transform) -> Self {
        Self { id, rest }
    }

    /// Normalised presentation time. 0 = at rest, 1 = already in the book.
    /// The caller must pass 0 until recovery, and 1 on load/rejoin or when
    /// reduced motion is enabled. There is no timer gating gameplay.
    pub fn pose(&self, site: &Site, t: f32, screen_left: Vec3) -> (Transform, Visibility) {
        if t >= 1. {
            return (self.rest, Visibility::Hidden);
        }
        if t <= 0. {
            return (self.rest, Visibility::Inherited);
        }
        let r = site.radius_m as f32;
        let progress = ease(t);
        // Scale around the exhibit's mid-height. The entire lid/mast stays
        // inside the close-up throughout the lift, even from the far side.
        let rise = (site.height_m as f32 * 0.5 + r * 0.51) * progress
            + r * 0.16 * (t * std::f32::consts::PI).sin();
        let delta = screen_left * (r * progress.powi(2) * 1.5) + Vec3::Y * rise;
        let pose = Transform::from_translation(delta)
            .with_rotation(Quat::from_rotation_y(progress * 0.79))
            .with_scale(Vec3::splat(1. - progress));
        (pose.mul_transform(self.rest), Visibility::Inherited)
    }
}

pub fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
