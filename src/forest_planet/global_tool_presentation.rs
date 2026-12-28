//! E263 globe adapter for the single shared E226 model/VFX presenter. The
//! caller owns accepted input, current contact and receipt; this module never
//! creates heat, performs an economy mutation or selects a synthetic target.
#[path = "tool_vfx/runtime.rs"]
mod runtime;
use crate::{
    global_heat::{GroundContact, standing_ground_reach},
    preview_economy::ForestEconomy,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{math::DVec3, prelude::*};
pub use runtime::{Aim, Present, ToolView};
use std::path::PathBuf;

/// Installs the existing original models, hands, paint, depth and animations.
/// The same asset directory is already used by the globe AssetPlugin.
pub struct ToolPresentation(pub PathBuf);
impl Plugin for ToolPresentation {
    fn build(&self, app: &mut App) {
        app.add_plugins(runtime::ToolPresentation(self.0.clone()))
            .init_resource::<GlobalToolFrame>()
            .add_systems(
                Update,
                clear_rebased
                    .before(runtime::Stage::Animate)
                    .in_set(Present),
            );
    }
}
/// Tracks only the presentation coordinate frame, never a gameplay contact.
#[derive(Resource, Default)]
pub struct GlobalToolFrame {
    previous: Option<LocalFrame>,
    reset: bool,
}
fn clear_rebased(mut tracking: ResMut<GlobalToolFrame>, mut animated: ResMut<runtime::Frame>) {
    if std::mem::take(&mut tracking.reset) {
        let reduced = animated.reduced;
        *animated = runtime::Frame::default();
        animated.reduced = reduced;
    }
}

/// Real body-space geometry from the trusted current scene/ground picker.
/// A solid in the *extended* floor envelope may occlude ground but is not a
/// tool hit beyond the ordinary catalog reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolContact {
    Ground {
        contact: GroundContact,
        normal: DVec3,
        snow_present: bool,
    },
    Object {
        point: DVec3,
        normal: DVec3,
        confirmed: bool,
    },
    Blocked {
        surface: Option<(DVec3, DVec3)>,
    },
    Miss,
    Unavailable,
}
#[derive(Clone, Copy, Debug)]
pub struct ToolFrameInput {
    pub frame: LocalFrame,
    pub eye: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
    /// Existing accepted support/stance height and visual clearance.
    pub eye_height_m: f64,
    pub clearance_m: f32,
    pub controls_enabled: bool,
    pub shop_open: bool,
    pub driving: bool,
    pub held: bool,
    /// Current accepted impulse trigger, not a second tool clock.
    pub trigger: bool,
    /// True only for a fresh accepted thaw delta/confirmed object change
    /// belonging to this selected tool and current visible contact.
    pub fresh_pulse: bool,
    pub contact: ToolContact,
}
/// Prepared sample is also usable by CPU validation; all world data is in the
/// very same local frame as the rendered camera. No model or visual duplicate.
pub struct ToolSubmission {
    pub sample: runtime::Sample,
    pub surface: Option<(Vec3, Vec3)>,
    pub trigger: bool,
}
fn local_vec(v: DVec3) -> Option<Vec3> {
    let p = v.as_vec3();
    (v.is_finite() && p.is_finite()).then_some(p)
}
fn normalize(v: DVec3) -> Option<DVec3> {
    if !v.is_finite() {
        return None;
    }
    v.try_normalize()
}
fn actual_surface(
    input: &ToolFrameInput,
    forward: DVec3,
    point: DVec3,
    normal: DVec3,
    reach: f64,
) -> Option<(Vec3, Vec3)> {
    let delta = point - input.eye;
    let depth = delta.dot(forward);
    if !delta.is_finite()
        || !depth.is_finite()
        || depth <= 0.
        || depth > reach + 0.001
        || (delta - forward * depth).length() > 0.002
    {
        return None;
    }
    let normal = normalize(normal)?;
    Some((
        local_vec(input.frame.body_to_local(point))?,
        local_vec(input.frame.vector_to_local(normal))?,
    ))
}

/// Pure mapping. Invalid/missing contact never invents an actionable hit;
/// the shared runtime receives Blocked with no surface and cancels effects.
pub fn prepare_tool_view(economy: &ForestEconomy, input: ToolFrameInput) -> Option<ToolSubmission> {
    let tool = economy.selected();
    let id = *runtime::IDS.get(economy.selected_index())?;
    if tool.id != id
        || !input.eye_height_m.is_finite()
        || input.eye_height_m < 0.
        || !input.clearance_m.is_finite()
    {
        return None;
    }
    let base = f64::from(tool.reach_m);
    let forward = normalize(input.forward)?;
    let up = normalize(input.up)?;
    if forward.cross(up).length_squared() < 1e-8 {
        return None;
    }
    let eye = Transform::from_translation(local_vec(input.frame.body_to_local(input.eye))?)
        .looking_to(
            local_vec(input.frame.vector_to_local(forward))?,
            local_vec(input.frame.vector_to_local(up))?,
        );
    let equipped = input.controls_enabled && !input.shop_open && !input.driving && tool.supported;
    let mut surface = None;
    let aim = if !equipped || !input.held {
        Aim::Idle
    } else {
        match input.contact {
            ToolContact::Miss => Aim::Free,
            ToolContact::Unavailable => Aim::Blocked,
            ToolContact::Blocked {
                surface: Some((point, normal)),
            } => {
                if point.distance(input.eye) > base + 0.001 {
                    Aim::Free
                } else {
                    surface = actual_surface(&input, forward, point, normal, base);
                    Aim::Blocked
                }
            }
            ToolContact::Blocked { surface: None } => Aim::Blocked,
            ToolContact::Ground {
                contact,
                normal,
                snow_present,
            } => {
                let reach = standing_ground_reach(id, base, input.eye_height_m, input.eye, forward);
                let delta = contact.point - input.eye;
                if !contact.distance_m.is_finite()
                    || (delta.length() - contact.distance_m).abs() > 0.002
                    || normalize(contact.point).is_none_or(|d| d.distance(contact.direction) > 1e-6)
                {
                    Aim::Blocked
                } else {
                    surface = actual_surface(&input, forward, contact.point, normal, reach);
                    match surface {
                        Some((p, _)) if snow_present => Aim::Contact(p),
                        Some(_) => Aim::Exposed,
                        None => Aim::Blocked,
                    }
                }
            }
            ToolContact::Object {
                point,
                normal,
                confirmed,
            } => {
                if point.distance(input.eye) > base + 0.001 {
                    Aim::Free
                } else {
                    surface = actual_surface(&input, forward, point, normal, base);
                    match surface {
                        Some((p, _)) if confirmed => Aim::Contact(p),
                        Some(_) => Aim::Exposed,
                        None => Aim::Blocked,
                    }
                }
            }
        }
    };
    let pulse = equipped && input.fresh_pulse && matches!(aim, Aim::Contact(_));
    Some(ToolSubmission {
        sample: runtime::Sample {
            id,
            aim,
            eye,
            equipped,
            pulse,
            reach: tool.reach_m,
            width: tool.width_m,
            interval: tool.pulse_s,
            clearance: input.clearance_m,
        },
        surface,
        trigger: equipped && input.held && input.trigger,
    })
}
/// Invoke after the host frame and before Present. The reset occurs immediately
/// before shared Animate, so stale splash/endpoints cannot survive a rebase.
pub fn submit_tool_view(
    tracking: &mut GlobalToolFrame,
    view: &mut ToolView,
    economy: &ForestEconomy,
    input: ToolFrameInput,
) -> bool {
    if tracking.previous.is_some_and(|old| old != input.frame) {
        tracking.reset = true;
    }
    tracking.previous = Some(input.frame);
    let Some(s) = prepare_tool_view(economy, input) else {
        *view = ToolView::default();
        tracking.reset = true;
        return false;
    };
    view.submit(s.sample);
    view.set_surface(s.surface);
    view.set_trigger(s.trigger);
    true
}

#[cfg(test)]
mod adapter_tests {
    use super::*;
    #[test]
    fn rebase_resets_shared_world_endpoints_and_preserves_quality() {
        let mut app = App::new();
        let mut animator = runtime::Frame::default();
        animator.reduced = true;
        animator.end = Some(Vec3::new(0., 2., -3.));
        animator.splash = Some((Vec3::new(0., 2., -3.), 0.1));
        animator.active = true;
        app.insert_resource(animator)
            .insert_resource(GlobalToolFrame {
                previous: None,
                reset: true,
            })
            .add_systems(Update, clear_rebased);
        app.update();
        let animator = app.world().resource::<runtime::Frame>();
        assert!(
            animator.reduced
                && !animator.active
                && animator.end.is_none()
                && animator.splash.is_none()
        );
        assert!(!app.world().resource::<GlobalToolFrame>().reset);
    }
}
