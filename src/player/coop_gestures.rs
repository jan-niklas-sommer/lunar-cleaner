//! E208: host-authoritative transient context on E57 waypoints and
//! consensual cosmetic gestures. No save/ledger/physics mutation, replicated
//! camera, second clock, automatic reward or new player locomotion authority.
use crate::{
    balancing::Balancing,
    game::{
        home_base::HomeBase,
        pings::{LIFETIME_S, Ping, Pings},
    },
    input::{
        CameraMode, InputMode,
        gamepad::{ControlAction, ControllerFrame},
    },
    models::grip::{self, ArmPose},
    planet::{grid::PlanetGrid, ice::IceWorld, surface_query::outer_radius_world},
    preferences::LocalLanguage,
    session::{
        PlayerState, Players, Role, TICK_HZ,
        types::{GasFieldId, HexId, OrderId, PlayerId, VehicleId},
    },
    supply::gas::GasNetwork,
    vehicles::fleet::Fleet,
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    math::{DMat3, DQuat, DVec3},
    prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// Cosmetic animation/interaction timings and numerical art tolerances only;
// world interaction radius is the existing Balancing value, physical arms
// are the existing measured rig. Nothing tunes movement, heat or economy.
const OFFER_TICKS: u64 = 3 * 30;
const HIGH_FIVE_TICKS: u64 = 30;
const WAVE_TICKS: u64 = 36;
const DONE_TICKS: u64 = 45;
const STATIONARY_SPEED: f64 = 0.10;
const FOOT_TOLERANCE: f64 = 0.08;
const DRIFT_TOLERANCE: f64 = 0.035;
const PALM_LOCAL: DVec3 = DVec3::new(
    0.10865254461765289,
    0.014874422699213028,
    0.0024436505809426294,
);
const PALM_NORMAL: DVec3 = DVec3::new(0.8, 0.3, -0.5196152422706632);
/// Same padded palm support point on both actual world suit GLBs. The
/// measured angled open-palm plane is 6.0673 mm ahead of every OTHER glove
/// vertex when finger joints are open, so the two touching half-spaces do
/// not overlap. This is not a guessed hand root or a stretched arm.
pub fn measured_palm() -> (DVec3, DVec3) {
    (PALM_LOCAL, PALM_NORMAL)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskIntent {
    Meet,
    Thaw,
    Gas,
    Vehicle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskTarget {
    Meet,
    Thaw(HexId),
    Gas(GasFieldId),
    Vehicle(VehicleId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskPhase {
    Offered,
    Acknowledged(PlayerId),
    Completed,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskMarker {
    /// Existing accepted actor and discrete action order, never a client ID.
    pub id: OrderId,
    pub direction: DVec3,
    pub target: TaskTarget,
    pub phase: TaskPhase,
    pub expires_tick: u64,
}
impl TaskMarker {
    /// Existing E57 HUD/map can render this text above their own waypoint.
    /// No secondary waypoint position or independent expiry clock.
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self.target {
            TaskTarget::Meet => l.text("Treffpunkt", "Meet up"),
            TaskTarget::Thaw(_) => l.text("Auftauen", "Thaw"),
            TaskTarget::Gas(_) => l.text("Gasfeld", "Gas field"),
            TaskTarget::Vehicle(_) => l.text("Fahrzeug", "Vehicle"),
        }
    }
    pub fn phase_label(self, l: LocalLanguage) -> &'static str {
        match self.phase {
            TaskPhase::Offered => l.text("Vorgeschlagen", "Suggested"),
            TaskPhase::Acknowledged(_) => l.text("Bestätigt", "Acknowledged"),
            TaskPhase::Completed => l.text("Erledigt", "Done"),
        }
    }
    pub fn seconds_left(self, tick: u64) -> u64 {
        self.expires_tick
            .saturating_sub(tick)
            .div_ceil(TICK_HZ as u64)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StationaryPose {
    pub pos: DVec3,
    pub heading: DVec3,
    pub jump_seq: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighFivePlan {
    pub actors: [PlayerId; 2],
    pub baseline: [StationaryPose; 2],
    pub contact_absolute: DVec3,
    pub contact_normal: DVec3,
    pub upright: DVec3,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighFiveOffer {
    pub id: OrderId,
    pub to: PlayerId,
    pub baseline: [StationaryPose; 2],
    pub expires_tick: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighFive {
    pub id: OrderId,
    pub start_tick: u64,
    pub end_tick: u64,
    pub plan: HighFivePlan,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wave {
    pub id: OrderId,
    pub baseline: StationaryPose,
    pub start_tick: u64,
    pub end_tick: u64,
}
/// Publish with the existing `replicate_transient`, never persist in V4/save.
/// No per-frame tick replication; consumes the existing host fixed tick.
#[derive(Resource, Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "CoopSnapshotWire")]
pub struct CoopSnapshot {
    pub revision: u64,
    /// Authoritative observation tick, only published with a changed value.
    pub sample_tick: u64,
    pub tasks: BTreeMap<PlayerId, TaskMarker>,
    pub offer: Option<HighFiveOffer>,
    pub high_five: Option<HighFive>,
    pub waves: BTreeMap<PlayerId, Wave>,
    pub feedback: BTreeMap<PlayerId, CoopFeedback>,
}
#[derive(Deserialize)]
struct CoopSnapshotWire {
    revision: u64,
    sample_tick: u64,
    tasks: BTreeMap<PlayerId, TaskMarker>,
    offer: Option<HighFiveOffer>,
    high_five: Option<HighFive>,
    waves: BTreeMap<PlayerId, Wave>,
    feedback: BTreeMap<PlayerId, CoopFeedback>,
}
impl TryFrom<CoopSnapshotWire> for CoopSnapshot {
    type Error = String;
    fn try_from(w: CoopSnapshotWire) -> Result<Self, Self::Error> {
        let s = Self {
            revision: w.revision,
            sample_tick: w.sample_tick,
            tasks: w.tasks,
            offer: w.offer,
            high_five: w.high_five,
            waves: w.waves,
            feedback: w.feedback,
        };
        s.validate()?;
        Ok(s)
    }
}
impl CoopSnapshot {
    pub fn validate(&self) -> Result<(), String> {
        let actor = |id| matches!(id, PlayerId::HOST | PlayerId::GUEST);
        let order = |o: OrderId| actor(o.player) && o.seq > 0;
        let unit = |v: DVec3| v.is_finite() && (v.length_squared() - 1.).abs() < 1e-6;
        let stationary =
            |p: StationaryPose| p.pos.is_finite() && p.pos.length_squared() > 0. && unit(p.heading);
        if self.tasks.len() > 2 || self.waves.len() > 2 || self.feedback.len() > 2 {
            return Err("E208 invalid transient count".into());
        }
        for (id, f) in &self.feedback {
            if *id != f.receipt.request.order.player
                || !order(f.receipt.request.order)
                || f.tick > self.sample_tick
            {
                return Err("E208 invalid feedback".into());
            }
        }
        for (id, m) in &self.tasks {
            if *id != m.id.player
                || !order(m.id)
                || !unit(m.direction)
                || m.expires_tick == 0
                || matches!(m.phase,TaskPhase::Acknowledged(by) if !actor(by)||by==*id)
            {
                return Err("E208 invalid task marker".into());
            }
        }
        for (id, w) in &self.waves {
            if *id != w.id.player
                || !order(w.id)
                || !stationary(w.baseline)
                || w.end_tick.checked_sub(w.start_tick) != Some(WAVE_TICKS)
            {
                return Err("E208 invalid wave".into());
            }
        }
        if let Some(o) = self.offer {
            if !order(o.id)
                || !actor(o.to)
                || o.to == o.id.player
                || !o.baseline.into_iter().all(stationary)
                || o.expires_tick == 0
            {
                return Err("E208 invalid offer".into());
            }
        }
        if let Some(h) = self.high_five {
            let p = h.plan;
            if !order(h.id)
                || p.actors[0] != h.id.player
                || p.actors[0] == p.actors[1]
                || !actor(p.actors[1])
                || !p.baseline.into_iter().all(stationary)
                || !p.contact_absolute.is_finite()
                || !unit(p.contact_normal)
                || !unit(p.upright)
                || h.end_tick.checked_sub(h.start_tick) != Some(HIGH_FIVE_TICKS)
                || self.offer.is_some()
                || !self.waves.is_empty()
            {
                return Err("E208 invalid shared gesture".into());
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoopCommand {
    /// Attach metadata to the actor's current *accepted E57 ping* only.
    TaskFromPing(TaskIntent),
    Acknowledge(OrderId),
    Complete(OrderId),
    CancelTask(OrderId),
    Wave,
    OfferHighFive,
    AcceptHighFive(OrderId),
    CancelGesture,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopRequest {
    pub order: OrderId,
    pub command: CoopCommand,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultCode {
    Accepted,
    AlreadyApplied,
    Unauthorized,
    Stale,
    MissingPing,
    InvalidContext,
    NotPartner,
    NoOffer,
    NotReachable,
    Busy,
    NotComplete,
    MissingTask,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopReceipt {
    pub request: CoopRequest,
    pub result: ResultCode,
}

/// The same real fixed-tick resources that already own gameplay. Authority
/// transport supplies accepted OrderId and accepted E57 replacement actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopFeedback {
    pub receipt: CoopReceipt,
    pub tick: u64,
}

pub struct CoopContext<'a> {
    pub tick: u64,
    pub grid: &'a PlanetGrid,
    pub ice: &'a IceWorld,
    pub home: Option<&'a HomeBase>,
    pub values: &'a Balancing,
    pub players: &'a Players,
    pub pings: &'a Pings,
    pub gas: &'a GasNetwork,
    pub fleet: &'a Fleet,
}
fn partner(id: PlayerId) -> Option<PlayerId> {
    match id {
        PlayerId::HOST => Some(PlayerId::GUEST),
        PlayerId::GUEST => Some(PlayerId::HOST),
        _ => None,
    }
}
fn connected(ctx: &CoopContext, id: PlayerId) -> bool {
    ctx.players.get(id).is_some_and(|p| p.connected)
}
fn meter_distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    match (a.try_normalize(), b.try_normalize()) {
        (Some(a), Some(b)) => a.cross(b).length().atan2(a.dot(b)) * r,
        _ => f64::INFINITY,
    }
}
pub(crate) fn stationary(p: &PlayerState) -> Option<StationaryPose> {
    if !p.connected
        || p.vehicle.is_some()
        || p.using_tool
        // A selected held prop would otherwise intersect the open glove.
        || p.tool != "atem"
        || !p.motion.grounded
        || p.motion.sprinting
        || !p.motion.velocity.is_finite()
        || p.motion.velocity.length() > STATIONARY_SPEED
        || !p.motion.vertical_m_s.is_finite()
        || p.motion.vertical_m_s.abs() > STATIONARY_SPEED
    {
        return None;
    }
    let up = p.pose.pos.try_normalize()?;
    let heading = p.pose.look.reject_from_normalized(up).try_normalize()?;
    p.pose.pos.is_finite().then_some(StationaryPose {
        pos: p.pose.pos,
        heading,
        jump_seq: p.motion.jump_seq,
    })
}
fn still_matches(p: &PlayerState, base: StationaryPose) -> bool {
    stationary(p).is_some_and(|s| {
        s.jump_seq == base.jump_seq
            && s.pos.distance(base.pos) <= DRIFT_TOLERANCE
            && s.heading.dot(base.heading) >= 0.995
    })
}
fn actual_floor(ctx: &CoopContext, p: StationaryPose) -> Option<f64> {
    let terrain = outer_radius_world(ctx.grid, Some(ctx.ice), p.pos)?;
    let r = ctx.grid.radius();
    let dir = p.pos.normalize();
    let h = p.pos.length() - r;
    let floor = ctx.home.map_or(terrain, |home| {
        r + home.support_floor_on_terrain(dir, dir, h, terrain - r, terrain - r)
    });
    if (p.pos.length() - floor).abs() > FOOT_TOLERANCE {
        return None;
    }
    Some(floor)
}
fn body_rotation(p: StationaryPose) -> DQuat {
    let up = p.pos.normalize();
    let right = p.heading.cross(up).normalize();
    DQuat::from_mat3(&DMat3::from_cols(right, up, -p.heading)).normalize()
}
fn tangent_basis(normal: DVec3, up_hint: DVec3) -> Option<DMat3> {
    let z = normal.try_normalize()?;
    let y = up_hint.reject_from_normalized(z).try_normalize()?;
    let x = y.cross(z).try_normalize()?;
    Some(DMat3::from_cols(x, y, z))
}
fn palm_rotation(normal: DVec3, up: DVec3) -> Option<DQuat> {
    // Existing fingers extend primarily along local -X when opened. Map
    // measured palm support normal to the opponent, fingers to common up.
    let local = tangent_basis(PALM_NORMAL, -DVec3::X)?;
    let world = tangent_basis(normal, up)?;
    Some(DQuat::from_mat3(&(world * local.transpose())).normalize())
}
#[derive(Clone, Copy, Debug)]
pub struct RenderBody {
    pub absolute_position: DVec3,
    pub rotation: Quat,
}
impl RenderBody {
    pub(crate) fn from_stationary(p: StationaryPose) -> Self {
        Self {
            absolute_position: p.pos,
            rotation: body_rotation(p).as_quat(),
        }
    }
}
#[derive(Clone, Copy)]
pub struct GesturePose {
    pub arm: ArmPose,
    pub blend: f32,
    /// Actual existing Joint_Finger_* rotation override to straight/open;
    /// existing Joint_Thumb rest stays unchanged. Native animator blends
    /// back to baseline with the same weight, never a persisted pose.
    pub open_fingers: bool,
    pub palm_absolute: DVec3,
}
fn pose_at(
    body: RenderBody,
    target: DVec3,
    normal: DVec3,
    up: DVec3,
    blend: f32,
) -> Option<GesturePose> {
    if !body.absolute_position.is_finite()
        || !body.rotation.is_finite()
        || !target.is_finite()
        || !blend.is_finite()
    {
        return None;
    }
    let world = palm_rotation(normal, up)?.as_quat();
    let local_hand = body.rotation.inverse() * world;
    let wrist = body.rotation.inverse() * (target - body.absolute_position).as_vec3()
        - local_hand * PALM_LOCAL.as_vec3();
    let reach = wrist.distance(grip::shoulder(true));
    let min = (grip::UPPER - grip::LOWER.length()).abs();
    let max = grip::UPPER + grip::LOWER.length();
    // Match the exact established two-bone rig. Do not rely on the solver's
    // clamping as a substitute for actually reachable palm-to-palm contact.
    if !reach.is_finite() || reach < min + 0.006 || reach > max - 0.006 || wrist.z > -0.07 {
        return None;
    }
    let arm = grip::arm_pose(true, wrist, local_hand);
    let lower = arm.shoulder * arm.elbow;
    let actual_wrist =
        grip::shoulder(true) + arm.shoulder * Vec3::NEG_Y * grip::UPPER + lower * grip::LOWER;
    let actual = actual_wrist + lower * arm.hand * PALM_LOCAL.as_vec3();
    let palm = body.absolute_position + (body.rotation * actual).as_dvec3();
    if palm.distance(target) > 0.001 {
        return None;
    }
    Some(GesturePose {
        arm,
        blend: blend.clamp(0., 1.),
        open_fingers: true,
        palm_absolute: palm,
    })
}
/// Actual loaded hand hierarchy measurement. The resolver must inspect the
/// real ModelReady nodes/geometry; no fallback capsule receives an override.
#[derive(Clone, Copy, Debug)]
pub struct HandRigMeasurement {
    pub shoulder: Vec3,
    pub elbow_child: Vec3,
    pub wrist_child: Vec3,
    pub palm_support: DVec3,
    pub support_normal: DVec3,
    pub other_mesh_clearance_m: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct VerifiedHandRig(());
impl VerifiedHandRig {
    pub fn from_loaded(m: HandRigMeasurement) -> Option<Self> {
        (m.shoulder.distance(grip::shoulder(true)) < 0.001
            && m.elbow_child.distance(Vec3::NEG_Y * grip::UPPER) < 0.001
            && m.wrist_child.distance(grip::LOWER) < 0.001
            && m.palm_support.distance(PALM_LOCAL) < 0.001
            && m.support_normal.distance(PALM_NORMAL) < 0.001
            && m.other_mesh_clearance_m.is_finite()
            && m.other_mesh_clearance_m > 0.004)
            .then_some(Self(()))
    }
}
/// Local ego-hand adapter uses that *same* existing glove root and same
/// computed world wrist; only camera-relative presentation, not body motion.
/// Blend over existing pose_hands each frame and restore normal owner when
/// absent. The native solver doesn't invent a second hand model or camera.
pub fn ego_hand_transform(
    body: RenderBody,
    pose: GesturePose,
    camera_absolute: DVec3,
    camera_rotation: Quat,
    _rig: VerifiedHandRig,
) -> Option<Transform> {
    if !body.absolute_position.is_finite()
        || !camera_absolute.is_finite()
        || !camera_rotation.is_finite()
        || camera_rotation.length_squared() < 0.5
    {
        return None;
    }
    let lower = pose.arm.shoulder * pose.arm.elbow;
    let wrist =
        grip::shoulder(true) + pose.arm.shoulder * Vec3::NEG_Y * grip::UPPER + lower * grip::LOWER;
    let abs = body.absolute_position + (body.rotation * wrist).as_dvec3();
    let root_rot = body.rotation * lower * pose.arm.hand;
    Some(
        Transform::from_translation(camera_rotation.inverse() * (abs - camera_absolute).as_vec3())
            .with_rotation(camera_rotation.inverse() * root_rot),
    )
}
fn clear_arm_space(ctx: &CoopContext, shoulder: DVec3, contact: DVec3) -> bool {
    // Conservative short segment checks against actual E98 solid volume;
    // native avatar collision still owns walking and player separation.
    for i in 0..=12 {
        let p = shoulder.lerp(contact, i as f64 / 12.);
        if outer_radius_world(ctx.grid, Some(ctx.ice), p).is_none_or(|r| p.length() < r + 0.10) {
            return false;
        }
    }
    true
}
fn high_five_plan(ctx: &CoopContext, a: PlayerId, b: PlayerId) -> Option<HighFivePlan> {
    let pa = stationary(ctx.players.get(a)?)?;
    let pb = stationary(ctx.players.get(b)?)?;
    let fa = actual_floor(ctx, pa)?;
    let fb = actual_floor(ctx, pb)?;
    let ua = pa.pos.normalize();
    let ub = pb.pos.normalize();
    let d = pb.pos - pa.pos;
    // The true game avatar radius is existing HomeBase collision clearance;
    // don't let two bodies already overlapping receive a cosmetic pose.
    if d.length() < ctx.values.homebase.collision_radius_m * 2.
        || pa
            .heading
            .dot(d.reject_from_normalized(ua).try_normalize()?)
            < 0.5
        || pb
            .heading
            .dot((-d).reject_from_normalized(ub).try_normalize()?)
            < 0.5
    {
        return None;
    }
    if let Some(home) = ctx.home {
        let r = ctx.grid.radius();
        let h = ctx.values.bewegung.augenhoehe_m + 0.15;
        if home.blocks_horizontal_on_terrain(
            ua,
            ub,
            fa - r,
            h,
            outer_radius_world(ctx.grid, Some(ctx.ice), ua)? - r,
        ) || home.blocks_horizontal_on_terrain(
            ub,
            ua,
            fb - r,
            h,
            outer_radius_world(ctx.grid, Some(ctx.ice), ub)? - r,
        ) {
            return None;
        }
    }
    let ba = RenderBody::from_stationary(pa);
    let bb = RenderBody::from_stationary(pb);
    let shoulder =
        |p: RenderBody| p.absolute_position + (p.rotation * grip::shoulder(true)).as_dvec3();
    let sa = shoulder(ba);
    let sb = shoulder(bb);
    let upright = (ua + ub).try_normalize()?;
    let normal = (sb - sa).try_normalize()?;
    // Try several fixed cosmetic elevations, highest reasonable first. The
    // exact measured contact is chosen once by the host, never sent by guest.
    for rise in [0.30, 0.25, 0.20, 0.15, 0.10] {
        let contact = (sa + sb) * 0.5 + upright * rise;
        if !clear_arm_space(ctx, sa, contact) || !clear_arm_space(ctx, sb, contact) {
            continue;
        }
        let valid = [(ba, normal), (bb, -normal)].into_iter().all(|(body, n)| {
            pose_at(body, contact, n, upright, 1.).is_some()
                && pose_at(body, contact - n * 0.16 - upright * 0.08, n, upright, 1.).is_some()
        });
        if valid {
            return Some(HighFivePlan {
                actors: [a, b],
                baseline: [pa, pb],
                contact_absolute: contact,
                contact_normal: normal,
                upright,
            });
        }
    }
    None
}
fn localized_phase(t: f64) -> f64 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}
impl HighFive {
    /// Host-planned common palm point; solve each actual *rendered* Avatar
    /// root (including its existing smoothing) into fixed-length joints.
    /// A delayed root outside reach yields no override, not rubber arms.
    pub fn pose(self, actor: PlayerId, body: RenderBody, tick: f64) -> Option<GesturePose> {
        if !tick.is_finite() || tick < self.start_tick as f64 || tick >= self.end_tick as f64 {
            return None;
        }
        let i = self.plan.actors.iter().position(|id| *id == actor)?;
        let n = if i == 0 {
            self.plan.contact_normal
        } else {
            -self.plan.contact_normal
        };
        let age = tick - self.start_tick as f64;
        let phase = if age < 12. {
            localized_phase(age / 12.)
        } else if age < 17. {
            1.
        } else {
            localized_phase((HIGH_FIVE_TICKS as f64 - age) / 13.)
        };
        let target = self.plan.contact_absolute
            - n * 0.16 * (1. - phase)
            - self.plan.upright * 0.08 * (1. - phase);
        let blend = localized_phase((age / 5.).min((HIGH_FIVE_TICKS as f64 - age) / 5.)) as f32;
        pose_at(body, target, n, self.plan.upright, blend)
    }
}
impl Wave {
    pub fn pose(self, body: RenderBody, tick: f64) -> Option<GesturePose> {
        if !tick.is_finite() || tick < self.start_tick as f64 || tick >= self.end_tick as f64 {
            return None;
        }
        let age = tick - self.start_tick as f64;
        let blend = localized_phase((age / 7.).min((WAVE_TICKS as f64 - age) / 7.)) as f32;
        let local = Vec3::new(0.46 + (age * 0.47).sin() as f32 * 0.035, 1.78, -0.13);
        let up = (body.rotation * Vec3::Y).as_dvec3();
        let normal = (body.rotation * Vec3::NEG_Z).as_dvec3();
        // local target is a wrist point; orient measured palm, then evaluate
        // actual visual two-bone pose at the corresponding contact point.
        let world = palm_rotation(normal, up)?;
        let target =
            body.absolute_position + (body.rotation * local).as_dvec3() + world * PALM_LOCAL;
        pose_at(body, target, normal, up, blend)
    }
}

fn choose_target(ctx: &CoopContext, d: DVec3, task: TaskIntent) -> Option<TaskTarget> {
    let r = ctx.grid.radius();
    let range = ctx.values.bewegung.interaktion_m;
    match task {
        TaskIntent::Meet => Some(TaskTarget::Meet),
        TaskIntent::Thaw => {
            let hex = ctx.grid.hex_at(d);
            (!ctx.ice.is_complete(hex)).then_some(TaskTarget::Thaw(hex))
        }
        TaskIntent::Gas => ctx
            .gas
            .fields
            .iter()
            .filter(|f| f.revealed)
            .filter_map(|f| {
                let dist = meter_distance(d, f.pos, r);
                (dist <= range).then_some((dist, f.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| TaskTarget::Gas(id)),
        TaskIntent::Vehicle => ctx
            .fleet
            .all
            .iter()
            .filter_map(|(id, v)| {
                let dist = meter_distance(d, v.pos, r);
                (dist <= range && !v.flying).then_some((dist, *id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| TaskTarget::Vehicle(id)),
    }
}
fn target_exists(ctx: &CoopContext, m: &TaskMarker) -> bool {
    let range = ctx.values.bewegung.interaktion_m;
    let r = ctx.grid.radius();
    match m.target {
        TaskTarget::Meet => true,
        TaskTarget::Thaw(h) => (h.0 as usize) < ctx.grid.len() && ctx.grid.hex_at(m.direction) == h,
        TaskTarget::Gas(id) => ctx
            .gas
            .fields
            .iter()
            .any(|g| g.id == id && g.revealed && meter_distance(m.direction, g.pos, r) <= range),
        TaskTarget::Vehicle(id) => ctx
            .fleet
            .all
            .get(&id)
            .is_some_and(|v| !v.flying && meter_distance(m.direction, v.pos, r) <= range),
    }
}
fn task_satisfied(ctx: &CoopContext, m: &TaskMarker) -> bool {
    let TaskPhase::Acknowledged(other) = m.phase else {
        return false;
    };
    if !connected(ctx, m.id.player) || !connected(ctx, other) || !target_exists(ctx, m) {
        return false;
    }
    if let TaskTarget::Thaw(hex) = m.target {
        return ctx.ice.is_complete(hex);
    }
    let d = match m.target {
        TaskTarget::Gas(id) => ctx
            .gas
            .fields
            .iter()
            .find(|f| f.id == id)
            .map_or(m.direction, |g| g.pos),
        TaskTarget::Vehicle(id) => ctx.fleet.all.get(&id).map_or(m.direction, |v| v.pos),
        _ => m.direction,
    };
    [m.id.player, other].into_iter().all(|p| {
        ctx.players.get(p).is_some_and(|s| {
            meter_distance(s.pose.pos, d, ctx.grid.radius()) <= ctx.values.bewegung.interaktion_m
        })
    })
}
fn alive_ping(ctx: &CoopContext, id: PlayerId, m: &TaskMarker) -> bool {
    ctx.pings
        .0
        .get(&id)
        .is_some_and(|p| p.seconds > 0 && p.direction.distance(m.direction) < 1e-7)
}
#[derive(Resource, Default)]
pub struct CoopAuthority {
    view: CoopSnapshot,
    last: BTreeMap<PlayerId, CoopReceipt>,
    last_tick: Option<u64>,
}
impl CoopAuthority {
    pub fn snapshot(&self) -> &CoopSnapshot {
        &self.view
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn forget_player(&mut self, id: PlayerId) {
        self.last.remove(&id);
        self.view.feedback.remove(&id);
        self.view.tasks.remove(&id);
        self.view
            .tasks
            .retain(|_, m| !matches!(m.phase,TaskPhase::Acknowledged(p) if p==id));
        self.view.waves.remove(&id);
        if self
            .view
            .offer
            .is_some_and(|o| o.id.player == id || o.to == id)
        {
            self.view.offer = None;
        }
        if self
            .view
            .high_five
            .is_some_and(|h| h.plan.actors.contains(&id))
        {
            self.view.high_five = None;
        }
        self.view.revision = self.view.revision.wrapping_add(1);
    }
    fn changed(&mut self, old: CoopSnapshot) {
        if old != self.view {
            self.view.revision = old.revision.wrapping_add(1);
            self.view.sample_tick = self.last_tick.unwrap_or(0);
        }
    }
    /// Call once after E57 accepted the real ping batch and authoritative
    /// movement. `replaced` are confirmed accepted replacement owners even
    /// if E57 received exactly the same direction. Never derive from raw guest
    /// claims. TaskFromPing can then attach to that new marker in the same tick.
    pub fn tick(&mut self, ctx: &CoopContext, role: Role, replaced: &[PlayerId]) {
        if role == Role::Guest {
            return;
        }
        if self.last_tick.is_some_and(|t| ctx.tick < t) {
            self.reset();
        }
        self.last_tick = Some(ctx.tick);
        self.last.retain(|id, _| connected(ctx, *id));
        let old = self.view.clone();
        self.view.tasks.retain(|id, m| {
            if !connected(ctx, *id)
                || replaced.contains(id)
                || ctx.tick >= m.expires_tick
                || !alive_ping(ctx, *id, m)
                || !target_exists(ctx, m)
            {
                return false;
            }
            if matches!(m.phase,TaskPhase::Acknowledged(p) if !connected(ctx,p)) {
                return false;
            }
            if task_satisfied(ctx, m) {
                m.phase = TaskPhase::Completed;
                m.expires_tick = m.expires_tick.min(ctx.tick.saturating_add(DONE_TICKS));
            }
            true
        });
        self.view
            .feedback
            .retain(|id, f| connected(ctx, *id) && ctx.tick.saturating_sub(f.tick) < 90);
        self.view.waves.retain(|id, w| {
            ctx.tick < w.end_tick
                && ctx
                    .players
                    .get(*id)
                    .is_some_and(|p| still_matches(p, w.baseline))
                && actual_floor(ctx, w.baseline).is_some()
        });
        if self.view.offer.is_some_and(|o| {
            ctx.tick >= o.expires_tick
                || !connected(ctx, o.id.player)
                || !connected(ctx, o.to)
                || [o.id.player, o.to]
                    .into_iter()
                    .zip(o.baseline)
                    .any(|(id, p)| {
                        ctx.players.get(id).is_none_or(|s| !still_matches(s, p))
                            || actual_floor(ctx, p).is_none()
                    })
        }) {
            self.view.offer = None;
        }
        if self.view.high_five.is_some_and(|h| {
            ctx.tick >= h.end_tick
                || h.plan.actors.iter().zip(h.plan.baseline).any(|(id, p)| {
                    ctx.players.get(*id).is_none_or(|s| !still_matches(s, p))
                        || actual_floor(ctx, p).is_none()
                })
        }) {
            self.view.high_five = None;
        }
        self.changed(old);
    }
    pub fn accept(&mut self, ctx: &CoopContext, role: Role, request: CoopRequest) -> CoopReceipt {
        let id = request.order.player;
        let reply = |result| CoopReceipt { request, result };
        if role == Role::Guest
            || partner(id).is_none()
            || (role == Role::Solo && id != PlayerId::HOST)
            || !connected(ctx, id)
        {
            return reply(ResultCode::Unauthorized);
        }
        if request.order.seq == 0 || self.last_tick != Some(ctx.tick) {
            return reply(ResultCode::Stale);
        }
        if let Some(last) = self.last.get(&id) {
            if last.request == request {
                return reply(match last.result {
                    ResultCode::Accepted => ResultCode::AlreadyApplied,
                    result => result,
                });
            }
            if request.order.seq <= last.request.order.seq {
                return reply(ResultCode::Stale);
            }
        }
        let old = self.view.clone();
        let result = self.command(ctx, id, request);
        let r = reply(result);
        self.view.feedback.insert(
            id,
            CoopFeedback {
                receipt: r,
                tick: ctx.tick,
            },
        );
        self.changed(old);
        self.last.insert(id, r);
        r
    }
    fn command(&mut self, ctx: &CoopContext, id: PlayerId, request: CoopRequest) -> ResultCode {
        let other = partner(id).unwrap();
        match request.command {
            CoopCommand::TaskFromPing(intent) => {
                let Some(Ping { direction, seconds }) = ctx.pings.0.get(&id).copied() else {
                    return ResultCode::MissingPing;
                };
                let Some(direction) = direction.try_normalize() else {
                    return ResultCode::InvalidContext;
                };
                if seconds == 0 || seconds > LIFETIME_S {
                    return ResultCode::MissingPing;
                }
                let Some(target) = choose_target(ctx, direction, intent) else {
                    return ResultCode::InvalidContext;
                };
                self.view.tasks.insert(
                    id,
                    TaskMarker {
                        id: request.order,
                        direction,
                        target,
                        phase: TaskPhase::Offered,
                        expires_tick: ctx.tick.saturating_add(seconds as u64 * TICK_HZ as u64),
                    },
                );
                ResultCode::Accepted
            }
            CoopCommand::Acknowledge(marker) => {
                if marker.player != other {
                    return ResultCode::NotPartner;
                }
                let Some(m) = self
                    .view
                    .tasks
                    .get_mut(&marker.player)
                    .filter(|m| m.id == marker)
                else {
                    return ResultCode::MissingTask;
                };
                if m.phase != TaskPhase::Offered {
                    return ResultCode::AlreadyApplied;
                }
                if !alive_ping(ctx, marker.player, m) || ctx.tick >= m.expires_tick {
                    return ResultCode::MissingPing;
                }
                m.phase = TaskPhase::Acknowledged(id);
                ResultCode::Accepted
            }
            CoopCommand::Complete(marker) => {
                let Some(m) = self
                    .view
                    .tasks
                    .get_mut(&marker.player)
                    .filter(|m| m.id == marker)
                else {
                    return ResultCode::MissingTask;
                };
                if m.id.player != id && !matches!(m.phase,TaskPhase::Acknowledged(p) if p==id) {
                    return ResultCode::NotPartner;
                }
                if m.phase == TaskPhase::Completed {
                    return ResultCode::AlreadyApplied;
                }
                if !task_satisfied(ctx, m) {
                    return ResultCode::NotComplete;
                }
                m.phase = TaskPhase::Completed;
                m.expires_tick = m.expires_tick.min(ctx.tick.saturating_add(DONE_TICKS));
                ResultCode::Accepted
            }
            CoopCommand::CancelTask(marker) => {
                if marker.player != id {
                    return ResultCode::NotPartner;
                }
                if self.view.tasks.get(&id).is_none_or(|m| m.id != marker) {
                    return ResultCode::MissingTask;
                }
                self.view.feedback.remove(&id);
                self.view.tasks.remove(&id);
                ResultCode::Accepted
            }
            CoopCommand::Wave => {
                if self.view.high_five.is_some() {
                    return ResultCode::Busy;
                }
                let Some(p) = ctx.players.get(id).and_then(stationary) else {
                    return ResultCode::InvalidContext;
                };
                if actual_floor(ctx, p).is_none() {
                    return ResultCode::InvalidContext;
                }
                self.view.waves.insert(
                    id,
                    Wave {
                        id: request.order,
                        baseline: p,
                        start_tick: ctx.tick,
                        end_tick: ctx.tick.saturating_add(WAVE_TICKS),
                    },
                );
                ResultCode::Accepted
            }
            CoopCommand::OfferHighFive => {
                if self.view.high_five.is_some() || self.view.offer.is_some() {
                    return ResultCode::Busy;
                }
                let Some(plan) = high_five_plan(ctx, id, other) else {
                    return ResultCode::NotReachable;
                };
                self.view.offer = Some(HighFiveOffer {
                    id: request.order,
                    to: other,
                    baseline: plan.baseline,
                    expires_tick: ctx.tick.saturating_add(OFFER_TICKS),
                });
                ResultCode::Accepted
            }
            CoopCommand::AcceptHighFive(token) => {
                let Some(offer) = self
                    .view
                    .offer
                    .filter(|o| o.id == token && o.expires_tick > ctx.tick)
                else {
                    return ResultCode::NoOffer;
                };
                if offer.to != id || offer.id.player != other {
                    return ResultCode::NotPartner;
                }
                let Some(plan) = high_five_plan(ctx, other, id) else {
                    return ResultCode::NotReachable;
                };
                self.view.offer = None;
                self.view.waves.clear();
                self.view.high_five = Some(HighFive {
                    id: token,
                    plan,
                    start_tick: ctx.tick,
                    end_tick: ctx.tick.saturating_add(HIGH_FIVE_TICKS),
                });
                ResultCode::Accepted
            }
            CoopCommand::CancelGesture => {
                self.view.waves.remove(&id);
                if self
                    .view
                    .offer
                    .is_some_and(|o| o.id.player == id || o.to == id)
                {
                    self.view.offer = None;
                }
                if self
                    .view
                    .high_five
                    .is_some_and(|h| h.plan.actors.contains(&id))
                {
                    self.view.high_five = None;
                }
                ResultCode::Accepted
            }
        }
    }
}

/// Local interpolation epoch gate: on actual SnapshotEpoch transition,
/// initialize with that installed baseline (including any in-flight offer).
/// Never animate previous high-five/wave on join. Subsequent true host
/// gestures may be evaluated using actual live pose and host tick.
#[derive(Default)]
pub struct GestureRenderGate {
    epoch: Option<u64>,
    baseline: BTreeSet<OrderIdKey>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct OrderIdKey(PlayerId, u32, u64);
impl OrderIdKey {
    fn new(id: OrderId, start: u64) -> Self {
        Self(id.player, id.seq, start)
    }
}
impl GestureRenderGate {
    pub fn install(&mut self, epoch: u64, s: &CoopSnapshot) {
        self.epoch = Some(epoch);
        self.baseline.clear();
        if let Some(h) = s.high_five {
            self.baseline.insert(OrderIdKey::new(h.id, h.start_tick));
        }
        for w in s.waves.values() {
            self.baseline.insert(OrderIdKey::new(w.id, w.start_tick));
        }
    }
    pub fn pose(
        &self,
        epoch: u64,
        s: &CoopSnapshot,
        p: &PlayerState,
        body: RenderBody,
        tick: f64,
        _rig: VerifiedHandRig,
    ) -> Option<GesturePose> {
        if self.epoch != Some(epoch) || stationary(p).is_none() || s.validate().is_err() {
            return None;
        }
        if let Some(h) = s.high_five.filter(|h| {
            h.plan.actors.contains(&p.id)
                && !self.baseline.contains(&OrderIdKey::new(h.id, h.start_tick))
        }) {
            let index = h.plan.actors.iter().position(|id| *id == p.id)?;
            if !still_matches(p, h.plan.baseline[index]) {
                return None;
            }
            return h.pose(p.id, body, tick);
        }
        if let Some(w) = s.waves.get(&p.id).filter(|w| {
            !self.baseline.contains(&OrderIdKey::new(w.id, w.start_tick))
                && still_matches(p, w.baseline)
        }) {
            return w.pose(body, tick);
        }
        None
    }
}

/// Local tap/hold radial arbitration, uses existing keyboard P and the
/// configured controller Ping action (no new competing hardware binding).
/// The owning controller must defer ordinary E57 ping until tap result and
/// gate movement/look/tool input while `captures_play_input()` is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelChoice {
    Ping,
    Meet,
    Thaw,
    Gas,
    Vehicle,
    Wave,
    HighFive,
    Cancel,
}
impl WheelChoice {
    pub const ALL: [Self; 8] = [
        Self::Ping,
        Self::Meet,
        Self::Thaw,
        Self::Gas,
        Self::Vehicle,
        Self::Wave,
        Self::HighFive,
        Self::Cancel,
    ];
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::Ping => l.text("Markieren", "Ping"),
            Self::Meet => l.text("Treffpunkt", "Meet"),
            Self::Thaw => l.text("Auftauen", "Thaw"),
            Self::Gas => l.text("Gasfeld", "Gas field"),
            Self::Vehicle => l.text("Fahrzeug", "Vehicle"),
            Self::Wave => l.text("Winken", "Wave"),
            Self::HighFive => l.text("High Five", "High five"),
            Self::Cancel => l.text("Abbrechen", "Cancel"),
        }
    }
    pub fn task(self) -> Option<TaskIntent> {
        match self {
            Self::Meet => Some(TaskIntent::Meet),
            Self::Thaw => Some(TaskIntent::Thaw),
            Self::Gas => Some(TaskIntent::Gas),
            Self::Vehicle => Some(TaskIntent::Vehicle),
            _ => None,
        }
    }
    pub fn gesture(self, actor: PlayerId, s: &CoopSnapshot) -> Option<CoopCommand> {
        match self {
            Self::Wave => Some(CoopCommand::Wave),
            Self::HighFive => Some(
                s.offer
                    .filter(|o| o.to == actor)
                    .map_or(CoopCommand::OfferHighFive, |o| {
                        CoopCommand::AcceptHighFive(o.id)
                    }),
            ),
            Self::Ping => s
                .tasks
                .values()
                .find(|m| m.id.player != actor && m.phase == TaskPhase::Offered)
                .map(|m| CoopCommand::Acknowledge(m.id)),
            Self::Cancel => Some(
                if s.offer.is_some() || s.high_five.is_some() || s.waves.contains_key(&actor) {
                    CoopCommand::CancelGesture
                } else if let Some(task) = s.tasks.get(&actor) {
                    CoopCommand::CancelTask(task.id)
                } else {
                    CoopCommand::CancelGesture
                },
            ),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WheelSource {
    Keyboard,
    Pad(Entity),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelOutput {
    None,
    TapPing,
    Opened,
    Commit(WheelChoice),
    Cancelled,
}
#[derive(Default, Resource)]
pub struct GestureWheel {
    epoch: Option<u64>,
    source: Option<WheelSource>,
    held_time: f32,
    open: bool,
    selection: Option<WheelChoice>,
    pointer: Vec2,
}
impl GestureWheel {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn captures_play_input(&self) -> bool {
        self.open
    }
    pub fn selection(&self) -> Option<WheelChoice> {
        self.selection
    }
    pub(crate) fn cancel(&mut self) -> WheelOutput {
        let was = self.source.take().is_some() || self.open;
        self.open = false;
        self.selection = None;
        self.pointer = Vec2::ZERO;
        self.held_time = 0.;
        if was {
            WheelOutput::Cancelled
        } else {
            WheelOutput::None
        }
    }
    pub fn update(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        pad: Option<&ControllerFrame>,
        actor: PlayerId,
        epoch: u64,
        mode: InputMode,
        camera: CameraMode,
        mouse_delta: Vec2,
        dt: f32,
    ) -> WheelOutput {
        if self.epoch != Some(epoch) {
            self.cancel();
            self.epoch = Some(epoch);
        }
        if mode != InputMode::Play
            || camera != CameraMode::Walk
            || keys.just_pressed(KeyCode::Escape)
            || keys.just_pressed(KeyCode::Space)
            || !dt.is_finite()
            || dt < 0.
        {
            return self.cancel();
        }
        let pad = pad.filter(|f| f.current_for(actor, epoch) && f.walk_context());
        if self.open
            && ([
                KeyCode::KeyW,
                KeyCode::KeyA,
                KeyCode::KeyS,
                KeyCode::KeyD,
                KeyCode::ArrowUp,
                KeyCode::ArrowDown,
                KeyCode::ArrowLeft,
                KeyCode::ArrowRight,
            ]
            .into_iter()
            .any(|k| keys.pressed(k))
                || pad.is_some_and(|p| p.move_axes.length() > 0.35))
        {
            return self.cancel();
        }
        if self.source.is_none() {
            if keys.just_pressed(KeyCode::KeyP) {
                self.source = Some(WheelSource::Keyboard);
            } else if let Some(f) = pad.filter(|f| f.pressed(ControlAction::Ping)) {
                if let Some(device) = f.device {
                    self.source = Some(WheelSource::Pad(device));
                }
            }
            if self.source.is_none() {
                return WheelOutput::None;
            }
            self.held_time = 0.;
            self.pointer = Vec2::ZERO;
        }
        let held = match self.source.unwrap() {
            WheelSource::Keyboard => keys.pressed(KeyCode::KeyP),
            WheelSource::Pad(device) => {
                let Some(f) = pad.filter(|f| f.device == Some(device)) else {
                    return self.cancel();
                };
                if f.pressed(ControlAction::JumpJetpack) || f.pressed(ControlAction::Back) {
                    return self.cancel();
                }
                f.held(ControlAction::Ping)
            }
        };
        if !held {
            let choice = self.selection.take();
            let open = self.open;
            self.cancel();
            return if open {
                choice.map_or(WheelOutput::Cancelled, WheelOutput::Commit)
            } else {
                WheelOutput::TapPing
            };
        }
        self.held_time += dt.min(0.1);
        let opened = !self.open && self.held_time >= 0.32;
        if opened {
            self.open = true;
        }
        if self.open {
            let v = match self.source.unwrap() {
                WheelSource::Keyboard => {
                    if mouse_delta.is_finite() {
                        self.pointer = (self.pointer + mouse_delta * Vec2::new(1., -1.))
                            .clamp_length_max(100.);
                    }
                    self.pointer / 100.
                }
                WheelSource::Pad(_) => pad.map_or(Vec2::ZERO, |f| f.look_axes),
            };
            if v.is_finite() && v.length() >= 0.25 {
                let angle = v.y.atan2(v.x).rem_euclid(std::f32::consts::TAU);
                self.selection = Some(
                    WheelChoice::ALL[((angle / std::f32::consts::FRAC_PI_4).round() as usize) % 8],
                );
            }
        }
        if opened {
            WheelOutput::Opened
        } else {
            WheelOutput::None
        }
    }
}
/// Mount only in the active shared HUD/overlay owner. No new camera, screen
/// root, gamepad handler or gameplay resource. Rebuild when wheel opens or
/// changes selected sector. Design uses actual Cozy palette, bilingual text.
pub fn build_wheel(
    parent: &mut ChildSpawnerCommands,
    wheel: &GestureWheel,
    l: LocalLanguage,
    actor: PlayerId,
    snapshot: &CoopSnapshot,
) {
    if !wheel.is_open() {
        return;
    }
    let ink = Color::srgb_u8(23, 61, 66);
    let paper = Color::srgb_u8(255, 241, 207);
    let warm = Color::srgb_u8(245, 178, 114);
    let mint = Color::srgb_u8(213, 232, 217);
    parent
        .spawn((
            Node {
                width: px(490.),
                height: px(360.),
                position_type: PositionType::Absolute,
                align_self: AlignSelf::Center,
                justify_self: JustifySelf::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                Node {
                    width: px(170.),
                    height: px(90.),
                    left: px(160.),
                    top: px(135.),
                    position_type: PositionType::Absolute,
                    border: UiRect::all(px(2.)),
                    border_radius: BorderRadius::all(px(18.)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(paper),
                BorderColor::all(ink),
                Pickable::IGNORE,
            ))
            .with_child((
                Text::new(l.text("TEAM\nLoslassen zum Wählen", "TEAM\nRelease to choose")),
                TextFont::from_font_size(15.),
                TextColor(ink),
                Pickable::IGNORE,
            ));
            for (i, choice) in WheelChoice::ALL.into_iter().enumerate() {
                let t = i as f32 * std::f32::consts::FRAC_PI_4;
                let x = 245. + 167. * t.cos() - 57.;
                let y = 180. - 145. * t.sin() - 23.;
                let selected = wheel.selection() == Some(choice);
                c.spawn((
                    Node {
                        width: px(114.),
                        height: px(46.),
                        left: px(x),
                        top: px(y),
                        position_type: PositionType::Absolute,
                        border: UiRect::all(px(if selected { 3. } else { 1. })),
                        border_radius: BorderRadius::all(px(12.)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(if selected { warm } else { mint }),
                    BorderColor::all(ink),
                    Pickable::IGNORE,
                ))
                .with_child((
                    Text::new(match choice.gesture(actor, snapshot) {
                        Some(CoopCommand::Acknowledge(_)) => l.text("Bestätigen", "Acknowledge"),
                        Some(CoopCommand::AcceptHighFive(_)) => {
                            l.text("Abklatschen", "Accept five")
                        }
                        Some(CoopCommand::CancelTask(_)) => l.text("Marke löschen", "Clear task"),
                        _ => choice.label(l),
                    }),
                    TextFont::from_font_size(15.),
                    TextColor(ink),
                    Pickable::IGNORE,
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed, planet::volume_round::VolumeRound, session::types::PlayerPose,
    };
    struct Fixture {
        values: Balancing,
        grid: PlanetGrid,
        home: HomeBase,
        ice: IceWorld,
        players: Players,
        pings: Pings,
        gas: GasNetwork,
        fleet: Fleet,
        tick: u64,
    }
    impl Fixture {
        fn new() -> Self {
            let (values, strata) =
                Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
            let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
            let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
            let home = HomeBase::preview(&grid, &values.homebase);
            let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
            ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
            let mut f = Self {
                values,
                grid,
                home,
                ice,
                players: Players::default(),
                pings: Pings::default(),
                gas: GasNetwork::default(),
                fleet: Fleet::default(),
                tick: 100,
            };
            let a = 30. / f.grid.radius();
            let center = f.home.anchor * a.cos() + f.home.forward * a.sin();
            f.pair(center, f.home.right());
            f
        }
        fn pair(&mut self, center: DVec3, tangent: DVec3) {
            let center = center.normalize();
            let tangent = tangent.reject_from_normalized(center).normalize();
            let a = 0.425 / self.grid.radius();
            let da = (center * a.cos() - tangent * a.sin()).normalize();
            let db = (center * a.cos() + tangent * a.sin()).normalize();
            let ra = outer_radius_world(&self.grid, Some(&self.ice), da).unwrap();
            let rb = outer_radius_world(&self.grid, Some(&self.ice), db).unwrap();
            let pa = da * ra;
            let pb = db * rb;
            self.players = Players::default();
            for (id, pos, look) in [
                (
                    PlayerId::HOST,
                    pa,
                    (pb - pa).reject_from_normalized(da).normalize(),
                ),
                (
                    PlayerId::GUEST,
                    pb,
                    (pa - pb).reject_from_normalized(db).normalize(),
                ),
            ] {
                self.players.join(id, PlayerPose { pos, look });
            }
        }
        fn ctx(&self) -> CoopContext<'_> {
            CoopContext {
                tick: self.tick,
                grid: &self.grid,
                ice: &self.ice,
                home: Some(&self.home),
                values: &self.values,
                players: &self.players,
                pings: &self.pings,
                gas: &self.gas,
                fleet: &self.fleet,
            }
        }
        fn marker(&mut self, actor: PlayerId, dir: DVec3) {
            self.pings.0.insert(
                actor,
                Ping {
                    direction: dir.normalize(),
                    seconds: LIFETIME_S,
                },
            );
        }
        fn req(
            &self,
            s: &mut CoopAuthority,
            id: PlayerId,
            seq: u32,
            command: CoopCommand,
        ) -> ResultCode {
            s.accept(
                &self.ctx(),
                Role::Host,
                CoopRequest {
                    order: OrderId { player: id, seq },
                    command,
                },
            )
            .result
        }
    }
    fn measured_rig() -> VerifiedHandRig {
        // Exact actual host+guest loaded asset measurement performed on both
        // original GLBs. Unit test verifies checked API; renderer still must
        // confirm the real active ModelReady instance before using it.
        VerifiedHandRig::from_loaded(HandRigMeasurement {
            shoulder: Vec3::new(0.28, 1.37, 0.),
            elbow_child: Vec3::new(0., -0.31, 0.),
            wrist_child: Vec3::new(0., -0.27, -0.015),
            palm_support: PALM_LOCAL,
            support_normal: PALM_NORMAL,
            other_mesh_clearance_m: 0.006067302168,
        })
        .unwrap()
    }
    #[test]
    fn e208_actual_seed_two_suit_palm_contact_consent_and_abort_rejoin() {
        let mut f = Fixture::new();
        let mut authority = CoopAuthority::default();
        authority.tick(&f.ctx(), Role::Host, &[]);
        let token = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::HOST,
                1,
                CoopCommand::OfferHighFive
            ),
            ResultCode::Accepted
        );
        assert!(authority.snapshot().high_five.is_none());
        let mut gate = GestureRenderGate::default();
        gate.install(7, authority.snapshot());
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::HOST,
                2,
                CoopCommand::AcceptHighFive(token)
            ),
            ResultCode::NotPartner
        );
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::GUEST,
                1,
                CoopCommand::AcceptHighFive(token)
            ),
            ResultCode::Accepted
        );
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::GUEST,
                1,
                CoopCommand::AcceptHighFive(token)
            ),
            ResultCode::AlreadyApplied
        );
        let h = authority.snapshot().high_five.unwrap();
        authority.snapshot().validate().unwrap();
        let hit = (h.start_tick + 14) as f64;
        let mut palms = Vec::new();
        for (i, id) in h.plan.actors.into_iter().enumerate() {
            let p = f.players.get(id).unwrap();
            let body = RenderBody::from_stationary(h.plan.baseline[i]);
            let pose = gate
                .pose(7, authority.snapshot(), p, body, hit, measured_rig())
                .unwrap();
            assert_eq!(pose.blend, 1.);
            palms.push(pose.palm_absolute);
            let ego = ego_hand_transform(
                body,
                pose,
                body.absolute_position + body.absolute_position.normalize() * 1.7,
                body.rotation,
                measured_rig(),
            )
            .unwrap();
            assert!(ego.translation.is_finite() && ego.rotation.is_finite());
            assert!(
                h.pose(
                    id,
                    RenderBody {
                        absolute_position: body.absolute_position
                            + body.absolute_position.normalize().any_orthonormal_vector() * 4.,
                        rotation: body.rotation
                    },
                    hit
                )
                .is_none()
            );
        }
        assert!(palms[0].distance(palms[1]) < 0.001);
        assert!(palms[0].distance(h.plan.contact_absolute) < 0.001);
        let bytes = postcard::to_stdvec(authority.snapshot()).unwrap();
        let received: CoopSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(&received, authority.snapshot());
        received.validate().unwrap();
        let mut rejoin = GestureRenderGate::default();
        rejoin.install(8, &received);
        let host = f.players.get(PlayerId::HOST).unwrap();
        assert!(
            rejoin
                .pose(
                    8,
                    &received,
                    host,
                    RenderBody::from_stationary(h.plan.baseline[0]),
                    hit,
                    measured_rig()
                )
                .is_none()
        );
        // Actual post-movement velocity cancels promptly, not a local animation timeout.
        f.players.get_mut(PlayerId::GUEST).unwrap().motion.velocity = DVec3::X;
        f.tick += 1;
        authority.tick(&f.ctx(), Role::Host, &[]);
        assert!(authority.snapshot().high_five.is_none());
        f.players.get_mut(PlayerId::GUEST).unwrap().motion.velocity = DVec3::ZERO;
        assert_eq!(
            f.req(&mut authority, PlayerId::HOST, 3, CoopCommand::Wave),
            ResultCode::Accepted
        );
        let w = authority.snapshot().waves[&PlayerId::HOST];
        assert!(
            w.pose(
                RenderBody::from_stationary(w.baseline),
                (w.start_tick + 10) as f64
            )
            .is_some()
        );
        f.players.get_mut(PlayerId::HOST).unwrap().motion.jump_seq += 1;
        f.players.get_mut(PlayerId::HOST).unwrap().motion.grounded = false;
        f.tick += 1;
        authority.tick(&f.ctx(), Role::Host, &[]);
        assert!(authority.snapshot().waves.is_empty());
        {
            let p = f.players.get_mut(PlayerId::HOST).unwrap();
            p.motion.grounded = true;
            p.motion.vertical_m_s = 0.;
        }
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::HOST,
                4,
                CoopCommand::OfferHighFive
            ),
            ResultCode::Accepted
        );
        assert_eq!(
            f.req(
                &mut authority,
                PlayerId::GUEST,
                2,
                CoopCommand::AcceptHighFive(OrderId {
                    player: PlayerId::HOST,
                    seq: 4
                })
            ),
            ResultCode::Accepted
        );
        f.players.get_mut(PlayerId::GUEST).unwrap().vehicle = Some(VehicleId(8));
        f.tick += 1;
        authority.tick(&f.ctx(), Role::Host, &[]);
        assert!(authority.snapshot().high_five.is_none());
        // Rejected geometry never stretches arms or moves bodies closer.
        let pos = f.players.get(PlayerId::HOST).unwrap().pose.pos;
        assert_eq!(pos, h.plan.baseline[0].pos);
        println!(
            "E208 actual Seed42 flat palm separation {:.6} m, {} bytes transient, movement/jump/vehicle and rejoin aborted",
            palms[0].distance(palms[1]),
            bytes.len()
        );
    }
    #[test]
    fn e208_actual_generated_slope_and_true_hand_pose() {
        let mut f = Fixture::new();
        let mut witness = None;
        'search: for meters in [96., 110., 135., 170., 210., 250., 320., 380.] {
            for j in 0..24 {
                let angle = std::f64::consts::TAU * j as f64 / 24.;
                let tangent = f.home.forward * angle.cos() + f.home.right() * angle.sin();
                let a = meters / f.grid.radius();
                let center = (f.home.anchor * a.cos() + tangent * a.sin()).normalize();
                let along = tangent.reject_from_normalized(center).normalize();
                f.pair(center, along);
                let pa = f.players.get(PlayerId::HOST).unwrap().pose.pos;
                let pb = f.players.get(PlayerId::GUEST).unwrap().pose.pos;
                let dh = (pa.length() - pb.length()).abs();
                if dh > 0.025 && dh < 0.28 {
                    if let Some(plan) = high_five_plan(&f.ctx(), PlayerId::HOST, PlayerId::GUEST) {
                        witness = Some((plan, dh));
                        break 'search;
                    }
                }
            }
        }
        let (plan, dh) =
            witness.expect("real Seed42 non-level terrain pair with actual valid high-five reach");
        let h = HighFive {
            id: OrderId {
                player: PlayerId::HOST,
                seq: 1,
            },
            start_tick: 100,
            end_tick: 100 + HIGH_FIVE_TICKS,
            plan,
        };
        let a = h
            .pose(
                PlayerId::HOST,
                RenderBody::from_stationary(plan.baseline[0]),
                114.,
            )
            .unwrap();
        let b = h
            .pose(
                PlayerId::GUEST,
                RenderBody::from_stationary(plan.baseline[1]),
                114.,
            )
            .unwrap();
        assert!(a.palm_absolute.distance(b.palm_absolute) < 0.001);
        assert!(plan.baseline[0].pos.normalize() != plan.baseline[1].pos.normalize());
        // Same confirmed target is used despite different foot elevations;
        // no terrain edits, lowering platform, moving avatar or IK scaling.
        assert_eq!(
            f.players.get(PlayerId::HOST).unwrap().pose.pos,
            plan.baseline[0].pos
        );
        assert_eq!(
            f.players.get(PlayerId::GUEST).unwrap().pose.pos,
            plan.baseline[1].pos
        );
        println!(
            "E208 real Seed42 slope elevation difference {:.4} m, actual measured palm residual {:.6} m",
            dh,
            a.palm_absolute.distance(b.palm_absolute)
        );
    }
    #[test]
    fn e208_context_tasks_use_existing_confirmed_ping_joint_completion_expiry_replacement() {
        let mut f = Fixture::new();
        let d = f.players.get(PlayerId::HOST).unwrap().pose.pos.normalize();
        f.marker(PlayerId::HOST, d);
        let mut s = CoopAuthority::default();
        s.tick(&f.ctx(), Role::Host, &[]);
        let id = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        assert_eq!(
            f.req(
                &mut s,
                PlayerId::HOST,
                1,
                CoopCommand::TaskFromPing(TaskIntent::Meet)
            ),
            ResultCode::Accepted
        );
        f.tick += 1;
        s.tick(&f.ctx(), Role::Host, &[]);
        assert_eq!(
            s.snapshot().tasks[&PlayerId::HOST].phase,
            TaskPhase::Offered
        );
        assert_eq!(
            f.req(&mut s, PlayerId::HOST, 2, CoopCommand::Acknowledge(id)),
            ResultCode::NotPartner
        );
        assert_eq!(
            f.req(&mut s, PlayerId::GUEST, 1, CoopCommand::Acknowledge(id)),
            ResultCode::Accepted
        );
        f.tick += 1;
        s.tick(&f.ctx(), Role::Host, &[]);
        assert_eq!(
            s.snapshot().tasks[&PlayerId::HOST].phase,
            TaskPhase::Completed
        );
        f.tick += DONE_TICKS;
        s.tick(&f.ctx(), Role::Host, &[]);
        assert!(s.snapshot().tasks.is_empty());
        let before = f.ice.volume().unwrap().removed_m3();
        f.marker(PlayerId::HOST, d);
        s.tick(&f.ctx(), Role::Host, &[PlayerId::HOST]);
        let melt = OrderId {
            player: PlayerId::HOST,
            seq: 3,
        };
        assert_eq!(
            f.req(
                &mut s,
                PlayerId::HOST,
                3,
                CoopCommand::TaskFromPing(TaskIntent::Thaw)
            ),
            ResultCode::Accepted
        );
        assert_eq!(
            f.req(&mut s, PlayerId::GUEST, 2, CoopCommand::Acknowledge(melt)),
            ResultCode::Accepted
        );
        assert_eq!(
            f.req(&mut s, PlayerId::GUEST, 3, CoopCommand::Complete(melt)),
            ResultCode::NotComplete
        );
        assert_eq!(f.ice.volume().unwrap().removed_m3(), before);
        // Even a confirmed replacement to EXACTLY the same direction removes
        // the old task metadata, so old partner acknowledgements cannot attach.
        f.marker(PlayerId::HOST, d);
        s.tick(&f.ctx(), Role::Host, &[PlayerId::HOST]);
        assert!(s.snapshot().tasks.is_empty());
        assert_eq!(
            f.req(&mut s, PlayerId::GUEST, 4, CoopCommand::Acknowledge(melt)),
            ResultCode::MissingTask
        );
        assert_eq!(
            f.req(
                &mut s,
                PlayerId::HOST,
                4,
                CoopCommand::TaskFromPing(TaskIntent::Gas)
            ),
            ResultCode::InvalidContext
        );
        assert_eq!(
            f.req(
                &mut s,
                PlayerId::HOST,
                5,
                CoopCommand::TaskFromPing(TaskIntent::Meet)
            ),
            ResultCode::Accepted
        );
        f.tick += u64::from(LIFETIME_S) * TICK_HZ as u64;
        s.tick(&f.ctx(), Role::Host, &[]);
        assert!(s.snapshot().tasks.is_empty());
        let before = s.snapshot().clone();
        assert_eq!(
            s.accept(
                &f.ctx(),
                Role::Guest,
                CoopRequest {
                    order: OrderId {
                        player: PlayerId::GUEST,
                        seq: 5
                    },
                    command: CoopCommand::Wave
                }
            )
            .result,
            ResultCode::Unauthorized
        );
        assert_eq!(&before, s.snapshot());
    }
    #[test]
    fn e208_existing_keyboard_and_gamepad_ping_tap_hold_cancel_single_commit() {
        let mut wheel = GestureWheel::default();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyP);
        let read = |w: &mut GestureWheel, k: &ButtonInput<KeyCode>, motion: Vec2| {
            w.update(
                k,
                None,
                PlayerId::HOST,
                7,
                InputMode::Play,
                CameraMode::Walk,
                motion,
                0.1,
            )
        };
        assert_eq!(read(&mut wheel, &keys, Vec2::ZERO), WheelOutput::None);
        keys.release(KeyCode::KeyP);
        assert_eq!(read(&mut wheel, &keys, Vec2::ZERO), WheelOutput::TapPing);
        keys.clear();
        keys.press(KeyCode::KeyP);
        for _ in 0..3 {
            read(&mut wheel, &keys, Vec2::ZERO);
        }
        assert_eq!(
            read(&mut wheel, &keys, Vec2::new(0., -80.)),
            WheelOutput::Opened
        );
        assert!(wheel.captures_play_input());
        assert_eq!(wheel.selection(), Some(WheelChoice::Thaw));
        keys.release(KeyCode::KeyP);
        assert_eq!(
            read(&mut wheel, &keys, Vec2::ZERO),
            WheelOutput::Commit(WheelChoice::Thaw)
        );
        keys.clear();
        assert_eq!(read(&mut wheel, &keys, Vec2::ZERO), WheelOutput::None);
        use crate::input::gamepad::{PadControl, producer_fixture as f};
        let mut app = f::app(Role::Host);
        let device = f::connect(&mut app);
        let keys = ButtonInput::<KeyCode>::default();
        let drive = |w: &mut GestureWheel, a: &App| {
            w.update(
                &keys,
                Some(a.world().resource::<ControllerFrame>()),
                PlayerId::HOST,
                7,
                InputMode::Play,
                CameraMode::Walk,
                Vec2::ZERO,
                0.1,
            )
        };
        f::button(&mut app, device, PadControl::Down, 1.);
        assert_eq!(drive(&mut wheel, &app), WheelOutput::None);
        f::button(&mut app, device, PadControl::Down, 0.);
        assert_eq!(drive(&mut wheel, &app), WheelOutput::TapPing);
        f::button(&mut app, device, PadControl::Down, 1.);
        for _ in 0..3 {
            drive(&mut wheel, &app);
            app.update();
        }
        assert_eq!(drive(&mut wheel, &app), WheelOutput::Opened);
        f::disconnect(&mut app, device);
        assert_eq!(drive(&mut wheel, &app), WheelOutput::Cancelled);
        assert!(!wheel.is_open());
    }
}
