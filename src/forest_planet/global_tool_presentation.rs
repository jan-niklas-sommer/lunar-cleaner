//! E263 globe adapter for the single shared E226 model/VFX presenter. The
//! caller owns accepted input, current contact and receipt; this module never
//! creates heat, performs an economy mutation or selects a synthetic target.
#[path = "tool_vfx/runtime.rs"]
mod runtime;
use crate::{
    global_heat::{GroundContact, standing_ground_reach},
    preview_economy::{ForestEconomy,ForestHeatEffect,ForestTool},
    preview_streaming_mesh::LocalFrame,
};
use bevy::{math::DVec3, prelude::*};
pub use runtime::{Aim, Present, ToolView};
// E256 live, visual-only detail of the exact same native paint pool.
pub(crate) use runtime::{PaintDetail,set_paint_detail};
// One fixed native paint pool for all supplied game-only effect poses.
pub use runtime::strokes::{Extra as SharedToolEffects, Stroke as SharedToolStroke};
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub struct ConfiguredPaint;
/// Native V10 configured Guest only: actual installed object/book visibility
/// precedes this producer, then the very same fixed E226 pool draws once.
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub struct LateConfiguredPaint;
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
struct LateConfiguredDraw;
pub(crate) fn set_late_configured_paint(world:&mut World,enabled:bool){
    // Configured/remote producer already chooses the existing single draw
    // after Animate/Mount. Actual local object geometry also requires that
    // same late phase, even when no configured/remote event exists.
    let enabled=enabled||runtime::native_object_draw_pending(world);
    if let Some(mut mode)=world.get_resource_mut::<runtime::LatePaint>(){mode.0=enabled;}
}
pub(crate) fn mark_native_object_receiver(view:&mut ToolView){view.set_native_object_receiver();}
pub(crate) fn mark_native_late_continuous(view:&mut ToolView){view.set_native_late_continuous();}
/// One current late optical read, exact frame and selection, no second clock.
pub(crate) fn resolve_late_continuous_tool_for(world:&mut World,tool:&ForestTool,index:usize,input:ToolFrameInput)->bool{
    if !input.held||input.trigger||input.fresh_pulse||!tool.supported
        ||!matches!(&tool.effect,ForestHeatEffect::Direct)||matches!(tool.id.as_str(),"atem"|"feuerstock")
        ||world.get_resource::<GlobalToolFrame>().is_none_or(|t|t.rendered!=Some(input.frame)){return false;}
    let object=matches!(input.contact,ToolContact::Object{..});
    let Some(prepared)=prepare_tool_view_for(tool,index,input)else{return false;};
    if !late_configured_paint_enabled(world){return false;}
    world.get_resource_mut::<runtime::Frame>().is_some_and(|mut f|f.resolve_late_continuous(prepared.sample,prepared.surface,object))
}
pub(crate) fn resolve_late_continuous_tool(world:&mut World,economy:&ForestEconomy,input:ToolFrameInput)->bool{
    resolve_late_continuous_tool_for(world,economy.selected(),economy.selected_index(),input)
}

pub(crate) use runtime::strokes::{NativeObjectStrokeRead,NativeObjectStrokePermit,NativeVisibleLocalStroke};
pub(crate) fn native_object_strokes(world:&World)->[Option<NativeObjectStrokeRead>;2]{runtime::native_object_strokes(world)}
pub(crate) fn native_visible_local_strokes(world:&World)->[Option<NativeVisibleLocalStroke>;2]{runtime::strokes::native_visible_local_strokes(world)}
pub(crate) fn authorize_native_object_stroke_paths(world:&mut World,allowed:[Option<NativeObjectStrokePermit>;2]){
    let current=runtime::native_object_draw_pending(world)&&late_configured_paint_enabled(world);
    if let Some(mut gate)=world.get_resource_mut::<runtime::ObjectPaintGate>(){gate.0=if current{allowed}else{[None;2]};}
}
pub(crate) fn authorize_native_object_strokes(world:&mut World,allowed:[bool;2]){
    authorize_native_object_stroke_paths(world,allowed.map(|a|a.then_some(NativeObjectStrokePermit::Full)));
}
pub(crate) fn late_configured_paint_enabled(world:&World)->bool{
    world.get_resource::<runtime::LatePaint>().is_some_and(|mode|mode.0)
}
use std::path::PathBuf;

/// Installs the existing original models, hands, paint, depth and animations.
/// The same asset directory is already used by the globe AssetPlugin.
pub struct ToolPresentation(pub PathBuf);
impl Plugin for ToolPresentation {
    fn build(&self, app: &mut App) {
        app.add_plugins(runtime::ToolPresentation(self.0.clone()))
            .init_resource::<GlobalToolFrame>()
            .init_resource::<MountedToolRead>()
            .configure_sets(Update,ConfiguredPaint.after(runtime::Stage::Mount).before(runtime::Stage::Paint).in_set(Present))
            .configure_sets(PostUpdate,LateConfiguredDraw.after(LateConfiguredPaint)
                .before(bevy::asset::AssetEventSystems).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility))
            .add_systems(Update,publish_mounted_read.after(runtime::Stage::Mount).before(ConfiguredPaint).in_set(Present))
            .add_systems(
                Update,
                rebase_before_animate
                    .before(runtime::Stage::Animate)
                    .in_set(Present),
            );
        runtime::install_late_paint(app,LateConfiguredDraw);
    }
}
/// Tracks only the presentation coordinate frame, never a gameplay contact.
#[derive(Resource, Default)]
pub struct GlobalToolFrame {
    rendered: Option<LocalFrame>,
    submitted: Option<LocalFrame>,
    reset: bool,
}

/// Actual currently mounted E226 outlet and Animate output. No camera-derived
/// substitute; callers still require a real unobstructed-volume witness.
#[derive(Resource,Default,Clone,Copy)]
pub struct MountedToolRead {
    pub id:Option<&'static str>,
    pub frame:Option<LocalFrame>,
    pub outlet_local:Option<Vec3>,
    pub opacity:f32,
}
/// Read only the actual selected original mount root, with the current
/// real outlet/frame and exact loaded visible rig witness. No synthetic
/// camera-derived mesh or a second model; thermal material presentation only.
pub(crate) fn actual_mounted_root(world:&World,id:&str)->Option<Entity>{
    let read=world.get_resource::<MountedToolRead>()?;
    if read.id!=Some(id)||read.frame.is_none()||read.outlet_local.is_none_or(|p|!p.is_finite()){return None;}
    runtime::mount::actual_mounted_root(world,id)
}
fn publish_mounted_read(tracking:Res<GlobalToolFrame>,frame:Res<runtime::Frame>,
    outlets:Option<Res<runtime::mount::Outlets>>,mut read:ResMut<MountedToolRead>) {
    *read=if frame.equipped&&!frame.id.is_empty()&&tracking.rendered.is_some() {
        MountedToolRead {id:Some(frame.id),frame:tracking.rendered,
            outlet_local:outlets.as_ref().and_then(|o|o.0[0]).filter(|p|p.is_finite()),
            opacity:if frame.opacity.is_finite(){frame.opacity.clamp(0.,1.)}else{0.}}
    }else{MountedToolRead::default()};
}
/// Keep the existing animation owner in sync with actual native reduced motion.
pub fn set_reduced_motion(world:&mut World,reduced:bool) {
    if let Some(mut frame)=world.get_resource_mut::<runtime::Frame>() {frame.reduced=reduced;}
}

// Vectors do not carry the floating origin. Reconstruct in double precision
// before mapping into the new basis. Position conversions use the full origin.
fn rebase_vector(old: LocalFrame, new: LocalFrame, v: Vec3) -> Option<Vec3> {
    local_vec(new.vector_to_local(old.local_to_body(v.as_dvec3()) - old.origin_body()))
}

fn rebase_point(old: LocalFrame, new: LocalFrame, p: Vec3) -> Option<Vec3> {
    local_vec(new.body_to_local(old.local_to_body(p.as_dvec3())))
}

fn rebase_animation(animated: &mut runtime::Frame, old: LocalFrame, new: LocalFrame) {
    // Animate uses the old eye for release-relative endpoint transport.
    // Transform that eye too: otherwise every moving origin would falsely
    // sweep the released paint across the camera.
    let old_eye = animated.eye;
    let eye = rebase_point(old, new, old_eye.translation)
        .zip(
            rebase_vector(old, new, old_eye.rotation * Vec3::X)
                .zip(rebase_vector(old, new, old_eye.rotation * Vec3::Y))
                .zip(rebase_vector(old, new, old_eye.rotation * Vec3::Z)),
        )
        .map(|(translation, ((x, y), z))| Transform {
            translation,
            rotation: Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize(),
            scale: old_eye.scale,
        });
    if let Some(eye) = eye.filter(|e| e.rotation.is_finite()) {
        animated.eye = eye;
        animated.end = animated.end.and_then(|p| rebase_point(old, new, p));
        animated.splash = animated.splash.and_then(|(p, n, t)| {
            Some((
                rebase_point(old, new, p)?,
                rebase_vector(old, new, n)?.try_normalize()?,
                t,
            ))
        });
        animated.surface = animated.surface.and_then(|(p, n)| {
            rebase_point(old, new, p).zip(rebase_vector(old, new, n)?.try_normalize())
        });
    } else {
        // Invalid coordinate cache cannot produce a stale world hit, but
        // motion of the origin alone never restarts the shared animation.
        animated.end = None;
        animated.splash = None;
        animated.surface = None;
    }
    if animated.splash.is_none() {
        animated.hot = false;
        animated.flash = 0.;
    }
}

fn rebase_before_animate(
    mut tracking: ResMut<GlobalToolFrame>,
    mut animated: ResMut<runtime::Frame>,
) {
    if std::mem::take(&mut tracking.reset) {
        let reduced = animated.reduced;
        *animated = runtime::Frame::default();
        animated.reduced = reduced;
        tracking.rendered = None;
    }
    let Some(new) = tracking.submitted.take() else {
        return;
    };
    if let Some(old) = tracking.rendered.filter(|old| *old != new) {
        rebase_animation(&mut animated, old, new);
    }
    tracking.rendered = Some(new);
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
    prepare_tool_view_for(economy.selected(),economy.selected_index(),input)
}
fn prepare_tool_view_for(tool:&ForestTool,index:usize,input:ToolFrameInput)->Option<ToolSubmission>{
    let id = *runtime::IDS.get(index)?;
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
/// Invoke after host frame and before Present. Cached world-space animation
/// data is transformed immediately before Animate, preserving its clock.
/// Invalid submissions still cancel all stale contact/activation.
pub fn submit_tool_view(
    tracking: &mut GlobalToolFrame,
    view: &mut ToolView,
    economy: &ForestEconomy,
    input: ToolFrameInput,
) -> bool {
    submit_tool_view_for(tracking,view,economy.selected(),economy.selected_index(),input)
}
/// Actual local Host controls may visibly breathe/strike into a genuinely
/// resolved miss or exposed earth even though no direct dry command is
/// admitted by its network authority. Reuse the existing purely optical
/// free-envelope transition in Frame; do not generate a pulse, trigger,
/// remote event, receipt, additional cadence owner or guessed endpoint.
/// Guest and other local adapters preserve their exact previous trigger path.
pub(crate) fn submit_host_local_tool_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,economy:&ForestEconomy,input:ToolFrameInput)->bool{
    submit_tool_view_with_neutral(tracking,view,economy.selected(),economy.selected_index(),input,true)
}
fn submit_tool_view_for(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,index:usize,input:ToolFrameInput)->bool{
    submit_tool_view_with_neutral(tracking,view,tool,index,input,false)
}
fn submit_tool_view_with_neutral(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,index:usize,input:ToolFrameInput,local_host_neutral:bool)->bool{
    tracking.submitted = Some(input.frame);
    let Some(s) = prepare_tool_view_for(tool,index,input) else {
        *view = ToolView::default();
        tracking.reset = true;
        return false;
    };
    // Only the local Host's genuine *non-contact* scene result may use the
    // existing visual free cadence. A Guest's accepted event, an unavailable
    ///blocked scene, or an actual accepted Contact must never fall back.
    let cosmetic_free=local_host_neutral&&input.held&&s.sample.equipped&&!s.sample.pulse&&!s.trigger
        &&matches!(&tool.effect,ForestHeatEffect::Direct)
        &&matches!(s.sample.aim,Aim::Free|Aim::Exposed)
        &&matches!(input.contact,ToolContact::Miss|ToolContact::Ground{snow_present:false,..});
    view.submit(s.sample);
    view.set_surface(s.surface);
    if !cosmetic_free{view.set_trigger(s.trigger);}
    true
}

// Authenticated Guest has only the immutable initial Hauch policy. Legacy
// idle calls cannot activate anything. V8's separate adapter below accepts
// only a current native authenticated action and real receiving geometry.
// A cumulative ACK never reaches either activation path.
fn guest_idle_input(tool:&ForestTool,mut input:ToolFrameInput)->Option<ToolFrameInput>{
    if tool.id!="atem"||!tool.supported||!matches!(&tool.effect,ForestHeatEffect::Direct){return None;}
    input.held=false;input.trigger=false;input.fresh_pulse=false;input.contact=ToolContact::Unavailable;
    Some(input)
}
pub(crate) fn prepare_guest_idle_view(tool:&ForestTool,input:ToolFrameInput)->Option<ToolSubmission>{
    prepare_tool_view_for(tool,0,guest_idle_input(tool,input)?)
}
pub(crate) fn submit_guest_idle_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,input:ToolFrameInput)->bool{
    let Some(input)=guest_idle_input(tool,input)else{*view=ToolView::default();tracking.reset=true;return false;};
    submit_tool_view_for(tracking,view,tool,0,input)
}
/// A V8 action is already consumed by the actual Host. This adapter does not
/// run a second cadence or infer a pulse from input. The caller verifies the
/// current exact binding, source, pose, and actual local receiving ray.
fn guest_action_input(tool:&ForestTool,input:ToolFrameInput,command:u64,contact:ToolContact,changed:bool)->Option<ToolFrameInput>{
    if command==0{return None;}
    let mut input=guest_idle_input(tool,input)?;
    input.held=true;input.trigger=true;
    input.fresh_pulse=changed&&matches!(contact,ToolContact::Ground{snow_present:true,..}|ToolContact::Object{confirmed:true,..});
    input.contact=contact;
    Some(input)
}
pub(crate) fn prepare_guest_action_view(tool:&ForestTool,input:ToolFrameInput,command:u64,contact:ToolContact,changed:bool)->Option<ToolSubmission>{
    prepare_tool_view_for(tool,0,guest_action_input(tool,input,command,contact,changed)?)
}
pub(crate) fn submit_guest_action_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,input:ToolFrameInput,
    command:u64,contact:ToolContact,changed:bool)->bool{
    let Some(input)=guest_action_input(tool,input,command,contact,changed)else{*view=ToolView::default();tracking.reset=true;return false;};
    submit_tool_view_for(tracking,view,tool,0,input)
}
/// V9 actual binding-owned selected ORIGINAL direct mount. The caller has
/// independently checked the equipment generation, catalogue and actual pose.
/// Idle has no input cadence or effect; only a genuine accepted command below
/// can set trigger and a separately verified exact positive contact sets pulse.
fn guest_equipment_input(tool:&ForestTool,index:usize,generation:u64,mut input:ToolFrameInput)->Option<ToolFrameInput>{
    if index>=10||generation==0||runtime::IDS.get(index).is_none_or(|id|*id!=tool.id.as_str())||!tool.supported
        ||!matches!(&tool.effect,ForestHeatEffect::Direct){return None;}
    input.held=false;input.trigger=false;input.fresh_pulse=false;input.contact=ToolContact::Unavailable;
    Some(input)
}
pub(crate) fn prepare_guest_equipment_idle_view(tool:&ForestTool,index:usize,generation:u64,input:ToolFrameInput)->Option<ToolSubmission>{
    prepare_tool_view_for(tool,index,guest_equipment_input(tool,index,generation,input)?)
}
pub(crate) fn submit_guest_equipment_idle_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,
    index:usize,generation:u64,input:ToolFrameInput)->bool{
    let Some(input)=guest_equipment_input(tool,index,generation,input)else{*view=ToolView::default();tracking.reset=true;return false;};
    submit_tool_view_for(tracking,view,tool,index,input)
}
/// V10 actual configured ORIGINAL mount only. The specialized accepted
/// owner lifecycle presenter exclusively owns all later effects/audio.
fn guest_configured_idle_input(tool:&ForestTool,index:usize,generation:u64,mut input:ToolFrameInput)->Option<ToolFrameInput>{
    if !(10..14).contains(&index)||generation==0||runtime::IDS.get(index).is_none_or(|id|*id!=tool.id.as_str())
        ||!tool.supported||!matches!(&tool.effect,ForestHeatEffect::Configured(_)){return None;}
    input.held=false;input.trigger=false;input.fresh_pulse=false;input.contact=ToolContact::Unavailable;
    Some(input)
}
pub(crate) fn prepare_guest_configured_idle_view(tool:&ForestTool,index:usize,generation:u64,input:ToolFrameInput)->Option<ToolSubmission>{
    prepare_tool_view_for(tool,index,guest_configured_idle_input(tool,index,generation,input)?)
}
pub(crate) fn submit_guest_configured_idle_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,
    index:usize,generation:u64,input:ToolFrameInput)->bool{
    let Some(input)=guest_configured_idle_input(tool,index,generation,input)else{*view=ToolView::default();tracking.reset=true;return false;};
    submit_tool_view_for(tracking,view,tool,index,input)
}
fn guest_equipment_action_input(tool:&ForestTool,index:usize,generation:u64,input:ToolFrameInput,
    command:u64,contact:ToolContact,changed:bool)->Option<ToolFrameInput>{
    if command==0{return None;}
    let mut input=guest_equipment_input(tool,index,generation,input)?;
    input.held=true;input.trigger=true;
    input.fresh_pulse=changed&&matches!(contact,ToolContact::Ground{snow_present:true,..}|ToolContact::Object{confirmed:true,..});
    input.contact=contact;Some(input)
}
pub(crate) fn prepare_guest_equipment_action_view(tool:&ForestTool,index:usize,generation:u64,input:ToolFrameInput,
    command:u64,contact:ToolContact,changed:bool)->Option<ToolSubmission>{
    prepare_tool_view_for(tool,index,guest_equipment_action_input(tool,index,generation,input,command,contact,changed)?)
}
pub(crate) fn submit_guest_equipment_action_view(tracking:&mut GlobalToolFrame,view:&mut ToolView,tool:&ForestTool,
    index:usize,generation:u64,input:ToolFrameInput,command:u64,contact:ToolContact,changed:bool)->bool{
    let Some(input)=guest_equipment_action_input(tool,index,generation,input,command,contact,changed)else{*view=ToolView::default();tracking.reset=true;return false;};
    submit_tool_view_for(tracking,view,tool,index,input)
}
/// A source/binding/camera replacement cannot carry old local-contact paint
/// into the new view. Idle still completes a valid same-scene breath naturally.
pub(crate) fn cancel_guest_action_tail(tracking:&mut GlobalToolFrame){tracking.reset=true;}
#[cfg(test)]
mod adapter_tests {
    use super::*;
    #[test]
    fn rebase_preserves_body_endpoints_animation_and_quality() {
        let old = LocalFrame::from_radial(DVec3::Y * 2008., DVec3::Y).unwrap();
        let mut app = App::new();
        let p = Vec3::new(0., 2., -3.);
        let n = Vec3::Y;
        let mut animator = runtime::Frame::default();
        animator.reduced = true;
        animator.eye = Transform::from_xyz(0.2, 1.68, 0.1).looking_to(Vec3::NEG_Z, Vec3::Y);
        animator.end = Some(p);
        animator.splash = Some((p, n, 0.1));
        animator.surface = Some((p, n));
        animator.active = true;
        animator.id = "feuerstock";
        animator.age = 0.07;
        animator.opacity = 0.75;
        animator.hot = true;
        animator.flash = 0.42;
        let body = old.local_to_body(p.as_dvec3());
        let eye_body = old.local_to_body(animator.eye.translation.as_dvec3());
        let normal_body = old.local_to_body(n.as_dvec3()) - old.origin_body();
        let forward_body = old.local_to_body(animator.eye.forward().as_dvec3()) - old.origin_body();
        app.insert_resource(animator)
            .insert_resource(GlobalToolFrame {
                rendered: Some(old),
                ..Default::default()
            })
            .add_systems(Update, rebase_before_animate);
        // Actual rotating radial frames while a player moves across a sphere.
        // Include multiple submissions before one Animate: final frame only.
        let mut max_error: f64 = 0.;
        for i in 1..=120 {
            let a = i as f64 * 0.03 / 2000.;
            let dir = DVec3::new(a.sin(), a.cos(), 0.);
            let f = LocalFrame::from_radial(dir * 2008., dir).unwrap();
            app.world_mut().resource_mut::<GlobalToolFrame>().submitted =
                Some(f.with_origin(f.origin_body() + DVec3::Z).unwrap());
            app.world_mut().resource_mut::<GlobalToolFrame>().submitted = Some(f);
            app.update();
            let a = app.world().resource::<runtime::Frame>();
            assert_eq!(a.id, "feuerstock");
            assert!(a.active && a.reduced && a.hot && a.splash.is_some());
            assert_eq!((a.age, a.opacity, a.flash), (0.07, 0.75, 0.42));
            assert_eq!(a.splash.unwrap().2, 0.1);
            let error = f.local_to_body(a.end.unwrap().as_dvec3()).distance(body);
            max_error = max_error.max(error);
            assert!(error < 2e-5);
            assert!(
                f.local_to_body(a.splash.unwrap().0.as_dvec3())
                    .distance(body)
                    < 2e-5
            );
            assert!(
                (f.local_to_body(a.splash.unwrap().1.as_dvec3()) - f.origin_body())
                    .distance(normal_body)
                    < 2e-5
            );
            let (point, normal) = a.surface.unwrap();
            assert!(f.local_to_body(point.as_dvec3()).distance(body) < 2e-5);
            assert!(
                (f.local_to_body(normal.as_dvec3()) - f.origin_body()).distance(normal_body) < 2e-5
            );
            assert!(
                f.local_to_body(a.eye.translation.as_dvec3())
                    .distance(eye_body)
                    < 2e-5
            );
            assert!(
                (f.local_to_body(a.eye.forward().as_dvec3()) - f.origin_body())
                    .distance(forward_body)
                    < 2e-5
            );
        }
        println!(
            "GLOBAL_TOOL_REBASE frames=120 max_body_error_m={max_error:.9} age_preserved=true impulse_preserved=true"
        );
        // Invalid submissions still clear active/old targets, preserving quality.
        app.world_mut().resource_mut::<GlobalToolFrame>().reset = true;
        app.update();
        let a = app.world().resource::<runtime::Frame>();
        assert!(
            a.reduced && !a.active && a.end.is_none() && a.splash.is_none() && a.surface.is_none()
        );
        assert!(!app.world().resource::<GlobalToolFrame>().reset);
    }
}
