//! E210 continuous local strategy camera over the *real* body-space world.
//! No spawned camera, new gameplay action, seat transfer, pause or world write.
//! Explicit exclusive input/camera lease; the existing camera owners publish
//! their current ordinary pose every frame and receive the handoff back.
use super::{
    grid::PlanetGrid,
    streaming::{ViewDemand, live_view_demands},
    surface_query::{RadialSurface, raycast, segment_cast},
};
use crate::{
    input::{
        CameraMode, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    session::{
        GameState, Players,
        types::{HexId, PlayerId, VehicleId},
    },
    vehicles::fleet::Fleet,
    world_origin::{WorldOrigin, render_translation},
};
use bevy::{
    math::{DMat3, DQuat, DVec2, DVec3},
    prelude::*,
};

const OUT_SECONDS: f64 = 2.2;
const BACK_SECONDS: f64 = 2.1;
const ORBIT_FOV: f64 = std::f64::consts::FRAC_PI_4;
const DEFAULT_HEIGHT_R: f64 = 1.9;
const MIN_HEIGHT_R: f64 = 0.02;
const MAX_HEIGHT_R: f64 = 3.5;
const MAX_STEP_DT: f64 = 0.10;
const FOCUS_RATE: f64 = 6.;
const ZOOM_RATE: f64 = 8.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub fov_rad: f64,
    pub near_m: f64,
    pub far_m: f64,
}
impl Lens {
    fn capture(projection: &Projection) -> Result<Self, String> {
        let Projection::Perspective(p) = projection else {
            return Err("E210 expected existing perspective camera".into());
        };
        let lens = Self {
            fov_rad: p.fov as f64,
            near_m: p.near as f64,
            far_m: p.far as f64,
        };
        if !lens.valid() {
            return Err("E210 invalid existing lens".into());
        }
        Ok(lens)
    }
    fn valid(self) -> bool {
        self.fov_rad.is_finite()
            && (0.001..std::f64::consts::PI - 0.001).contains(&self.fov_rad)
            && self.near_m.is_finite()
            && self.near_m > 0.
            && self.far_m.is_finite()
            && self.far_m > self.near_m
            && self.far_m <= f32::MAX as f64
    }
    fn blend(self, other: Self, t: f64) -> Self {
        Self {
            fov_rad: lerp(self.fov_rad, other.fov_rad, t),
            near_m: positive_lerp(self.near_m, other.near_m, t),
            far_m: positive_lerp(self.far_m, other.far_m, t),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyPose {
    pub eye: DVec3,
    pub rotation: DQuat,
    pub lens: Lens,
}
impl BodyPose {
    /// Capture the actual existing owner's camera, never derive a cockpit eye
    /// from a vehicle bounding box or frame zero. Projection remains ordinary
    /// owner's own intended lens, not the previous strategy lens.
    pub fn from_existing(
        transform: &Transform,
        projection: &Projection,
        origin: WorldOrigin,
    ) -> Result<Self, String> {
        let q = transform.rotation;
        let pose = Self {
            eye: origin.absolute(transform.translation),
            rotation: DQuat::from_xyzw(q.x as f64, q.y as f64, q.z as f64, q.w as f64).normalize(),
            lens: Lens::capture(projection)?,
        };
        pose.check()?;
        Ok(pose)
    }
    fn check(self) -> Result<(), String> {
        if !self.eye.is_finite()
            || !self.eye.length().is_finite()
            || self.eye.length() <= 0.
            || !self.rotation.is_finite()
            || (self.rotation.length_squared() - 1.).abs() > 1e-6
            || !self.lens.valid()
        {
            return Err("E210 invalid body-space camera".into());
        }
        Ok(())
    }
    pub fn forward(self) -> DVec3 {
        self.rotation * (-DVec3::Z)
    }
    pub fn up(self) -> DVec3 {
        self.rotation * DVec3::Y
    }
    /// Only call on the leased existing MainCamera after its ordinary owner
    /// writes the latest pose. Same f64 body space through floating recenter.
    pub(crate) fn write(
        self,
        origin: WorldOrigin,
        transform: &mut Transform,
        projection: &mut Projection,
    ) -> Result<(), String> {
        self.check()?;
        let Projection::Perspective(p) = projection else {
            return Err("E210 camera owner changed projection".into());
        };
        let t = render_translation(self.eye, origin.0);
        if !t.is_finite() {
            return Err("E210 floating origin translation out of range".into());
        }
        let q = self.rotation;
        transform.translation = t;
        transform.rotation =
            Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32).normalize();
        p.fov = self.lens.fov_rad as f32;
        p.near = self.lens.near_m as f32;
        p.far = self.lens.far_m as f32;
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub player: PlayerId,
    pub epoch: u64,
    pub camera: Entity,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerIdentity {
    pub mode: CameraMode,
    pub seat: Option<VehicleId>,
    pub cockpit: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnerFrame {
    pub binding: Binding,
    pub frame: u64,
    pub identity: OwnerIdentity,
    pub pose: BodyPose,
}
impl OwnerFrame {
    fn valid(self, players: &Players) -> bool {
        self.pose.check().is_ok()
            && players
                .get(self.binding.player)
                .is_some_and(|p| p.connected && p.vehicle == self.identity.seat)
            && match self.identity.mode {
                CameraMode::Walk => self.identity.seat.is_none() && !self.identity.cockpit,
                CameraMode::Vehicle(id) => self.identity.seat == Some(id),
                CameraMode::Fly => false,
            }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusFrame {
    pub dir: DVec3,
    pub up: DVec3,
}
impl FocusFrame {
    pub fn new(dir: DVec3, up_hint: DVec3, fallback: DVec3) -> Result<Self, String> {
        let dir = dir
            .try_normalize()
            .filter(|v| v.is_finite())
            .ok_or("E210 invalid focus direction")?;
        let tangent = |v: DVec3| {
            let v = v - dir * dir.dot(v);
            (v.is_finite() && v.length_squared() > 1e-12).then(|| v.normalize())
        };
        let up = tangent(up_hint)
            .or_else(|| tangent(fallback))
            .unwrap_or_else(|| dir.any_orthonormal_vector());
        Ok(Self { dir, up })
    }
    pub fn right(self) -> DVec3 {
        self.up.cross(self.dir).normalize()
    }
    pub fn rotation(self) -> DQuat {
        DQuat::from_mat3(&DMat3::from_cols(self.right(), self.up, self.dir)).normalize()
    }
    /// Parallel transport through a true great-circle rotation. For exact
    /// antipodes use the already transported screen-right meridian, never a
    /// discontinuous global north/south heuristic or a pole-dependent axis.
    pub fn toward(self, to: DVec3, share: f64) -> Result<Self, String> {
        let to = to
            .try_normalize()
            .filter(|t| t.is_finite())
            .ok_or("E210 invalid focus target")?;
        let t = share.clamp(0., 1.);
        if t == 0. {
            return Ok(self);
        }
        let c = self.dir.cross(to);
        let dot = self.dir.dot(to).clamp(-1., 1.);
        let (axis, angle) = if c.length_squared() > 1e-20 {
            (c.normalize(), c.length().atan2(dot))
        } else if dot < 0. {
            (self.right(), std::f64::consts::PI)
        } else {
            return Self::new(to, self.up, self.right());
        };
        let q = DQuat::from_axis_angle(axis, angle * t);
        let d = if t == 1. { to } else { q * self.dir };
        Self::new(d, q * self.up, q * self.right())
    }
    pub fn pan(self, rad: DVec2) -> Result<Self, String> {
        if !rad.is_finite() {
            return Err("E210 invalid pan".into());
        }
        let axis = self.up * rad.x + self.right() * (-rad.y);
        let angle = axis.length();
        if angle < 1e-12 {
            return Ok(self);
        }
        let q = DQuat::from_axis_angle(axis / angle, angle.min(0.35));
        Self::new(q * self.dir, q * self.up, q * self.right())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FocusRequest {
    Hex(HexId),
    Direction(DVec3),
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    pub pan_rad: DVec2,
    pub zoom_log: f64,
    pub focus: Option<FocusRequest>,
    pub back: bool,
}
impl Intent {
    fn valid(self) -> bool {
        self.pan_rad.is_finite()
            && self.zoom_log.is_finite()
            && self.focus.is_none_or(|f| match f {
                FocusRequest::Hex(_) => true,
                FocusRequest::Direction(d) => d.is_finite() && d.length_squared() > 0.,
            })
    }
    pub(crate) fn active(self) -> bool {
        self.pan_rad != DVec2::ZERO || self.zoom_log != 0. || self.focus.is_some() || self.back
    }
    /// Existing pointer/key producer supplies already resolved increments and
    /// UI blocking, not raw events. Controller uses the existing E121 frame
    /// only when assigned same player/epoch/seat and Map-context by adapter.
    /// Back is exclusive OR, never two toggles; if pointer active, no pad pan/zoom.
    pub fn merge(pointer: Self, pad: Self) -> Self {
        if pointer.back || pad.back {
            return Self {
                back: true,
                ..default()
            };
        }
        if pointer.active() { pointer } else { pad }
    }
    pub fn from_existing_controller(
        frame: &ControllerFrame,
        owner: OwnerFrame,
        dt: f64,
        zoom_height_r: f64,
        home: Option<HexId>,
        selected: Option<HexId>,
    ) -> Self {
        Self::from_existing_controller_claimed(
            frame,
            owner,
            dt,
            zoom_height_r,
            home,
            selected,
            false,
        )
    }
    /// A valid dispatch controller mode owns only the MapSelect edge. All
    /// ordinary Back/Home and continuous Pan/Zoom use exactly the same math.
    pub(crate) fn from_existing_controller_claimed(
        frame: &ControllerFrame,
        owner: OwnerFrame,
        dt: f64,
        zoom_height_r: f64,
        home: Option<HexId>,
        selected: Option<HexId>,
        claim_map_select: bool,
    ) -> Self {
        if !frame.current_for(owner.binding.player, owner.binding.epoch)
            || frame.seat != owner.identity.seat
            || frame.context != ControllerContext::Map
            || !dt.is_finite()
            || dt < 0.
        {
            return Self::default();
        }
        if frame.pressed(ControlAction::Back) {
            return Self {
                back: true,
                ..default()
            };
        }
        if frame.pressed(ControlAction::MapHome) {
            return Self {
                focus: home.map(FocusRequest::Hex),
                ..default()
            };
        }
        if !claim_map_select && frame.pressed(ControlAction::MapSelect) {
            return Self {
                focus: selected.map(FocusRequest::Hex),
                ..default()
            };
        }
        let dt = dt.min(MAX_STEP_DT);
        let z = zoom_height_r.clamp(0.25, MAX_HEIGHT_R);
        Self {
            pan_rad: DVec2::new(frame.map_pan.x as f64, frame.map_pan.y as f64) * (1.65 * dt * z),
            zoom_log: frame.map_zoom as f64 * 1.30 * dt,
            focus: None,
            back: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Outbound,
    Orbit,
    Returning,
    AwaitingNeutral,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub binding: Binding,
    pub frame: u64,
    pub stage: Stage,
    pub pose: BodyPose,
    pub focus: FocusFrame,
    pub selected: Option<HexId>,
    pub velocity_mps: DVec3,
    pub live_owner: OwnerIdentity,
}
impl Output {
    /// Existing presentation owner may use the same normalized map camera data
    /// if rendering field marks/overlay; no new camera or unit-sphere gameplay.
    pub fn normalized_globe(self, r: f64) -> Option<(DVec3, DQuat, f64)> {
        (r.is_finite() && r > 0.).then(|| {
            (
                self.pose.eye / r,
                self.pose.rotation,
                self.pose.eye.length() / r - 1.,
            )
        })
    }
    pub fn apply_to_main(
        self,
        camera: Entity,
        current_epoch: u64,
        origin: WorldOrigin,
        transform: &mut Transform,
        projection: &mut Projection,
    ) -> Result<(), String> {
        if camera != self.binding.camera || current_epoch != self.binding.epoch {
            return Err("E210 stale camera lease".into());
        }
        self.pose.write(origin, transform, projection)
    }
    /// E116 adapter: use actual rendered body camera eye/velocity, exactly one
    /// local demand and the existing separate connected peer's actual demand.
    /// The same bounded plan/terrain cache owners retain their normal limits.
    pub fn stream_demands(
        self,
        players: &Players,
        fleet: Option<&Fleet>,
        sight_m: f64,
    ) -> Vec<ViewDemand> {
        let mut views = live_view_demands(
            self.pose.eye,
            self.binding.player,
            Some(players),
            fleet,
            sight_m,
        );
        if let Some(local) = views
            .first_mut()
            .filter(|v| v.player == self.binding.player)
        {
            local.velocity_mps = self.velocity_mps;
        }
        views
    }
}
#[derive(Clone, Copy, Debug)]
enum Flight {
    Out {
        start: BodyPose,
        frame: FocusFrame,
        elapsed: f64,
    },
    Back {
        start: BodyPose,
        frame: FocusFrame,
        elapsed: f64,
        target: OwnerIdentity,
    },
}
#[derive(Clone, Copy, Debug)]
struct Active {
    binding: Binding,
    output: Output,
    route: Option<Flight>,
    orbit: FocusFrame,
    desired_focus: Option<DVec3>,
    height_m: f64,
    target_height_m: f64,
    radius: f64,
}
#[derive(Resource, Default, Debug)]
pub struct StrategyCamera {
    active: Option<Active>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abort {
    ModeTaken,
    WindowLost,
    EpochOrCameraChanged,
    PlayerOwnerMissing,
    InvalidActualSurface,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Running(Output),
    Handoff(Output),
    Aborted(Abort),
    Idle,
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn positive_lerp(a: f64, b: f64, t: f64) -> f64 {
    if t <= 0. {
        a
    } else if t >= 1. {
        b
    } else {
        lerp(a.ln(), b.ln(), t).exp()
    }
}
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * t * (10. + t * (-15. + 6. * t))
}
fn safe_radius(surface: &impl RadialSurface) -> Result<(f64, f64), String> {
    let r = surface.reference_radius_m();
    let b = surface.radial_bounds();
    if !r.is_finite()
        || r <= 0.
        || !b.min_m.is_finite()
        || !b.max_m.is_finite()
        || b.min_m <= 0.
        || b.max_m < b.min_m
    {
        return Err("E210 invalid authoritative surface bounds".into());
    }
    Ok((r, b.max_m + (0.005 * r).max(0.5)))
}
fn outside(surface: &impl RadialSurface, eye: DVec3) -> bool {
    let len = eye.length();
    eye.is_finite()
        && len.is_finite()
        && len > 0.
        && surface
            .outer_radius_m(eye / len)
            .is_some_and(|r| r.is_finite() && r > 0. && len + 1e-6 >= r)
}
fn orbital_lens(original: Lens, eye_radius: f64, safe: f64) -> Lens {
    let clearance = (eye_radius - safe).max(0.);
    let near = original.near_m.max(
        (clearance * 0.001)
            .min(clearance * 0.2)
            .max(original.near_m),
    );
    let far = original.far_m.max(eye_radius + safe * 1.15 + 1.);
    Lens {
        fov_rad: ORBIT_FOV,
        near_m: near.min(far * 0.25),
        far_m: far,
    }
}
fn body_at(frame: FocusFrame, radial: f64, lens: Lens) -> BodyPose {
    BodyPose {
        eye: frame.dir * radial,
        rotation: frame.rotation(),
        lens,
    }
}
fn frame_from_pose(p: BodyPose) -> Result<FocusFrame, String> {
    FocusFrame::new(p.eye, p.up(), p.forward())
}
fn safe_segment(surface: &impl RadialSurface, a: DVec3, b: DVec3, safe: f64) -> bool {
    let asq = a.length_squared();
    let bsq = b.length_squared();
    let delta = b - a;
    if delta.length_squared() < 1e-16 {
        return outside(surface, b);
    }
    let (ua, ub) = (a.try_normalize(), b.try_normalize());
    if let (Some(ua), Some(ub)) = (ua, ub) {
        // Along one exact body radial direction the actual solid is one
        // interval; endpoints outside are a proof for pure lift/descent.
        if ua.dot(ub) > 0. && ua.cross(ub).length_squared() < 1e-20 {
            return outside(surface, a) && outside(surface, b);
        }
    }
    // Prove complete chord is above conservative whole-world bound; otherwise
    // use existing actual E98 segment query. No fake reference-sphere contact.
    let t = (-a.dot(delta) / delta.length_squared()).clamp(0., 1.);
    let nearest = (a + delta * t).length();
    if nearest >= safe - 1e-7 {
        return true;
    }
    if !asq.is_finite() || !bsq.is_finite() || !outside(surface, b) {
        return false;
    }
    segment_cast(surface, a, b).is_ok_and(|h| h.is_none())
}
fn lens_guard(mut pose: BodyPose, safe: f64) -> BodyPose {
    pose.lens.far_m = pose.lens.far_m.max(pose.eye.length() + safe * 1.15 + 1.);
    pose
}
fn out_pose(
    start: BodyPose,
    start_frame: FocusFrame,
    focus: FocusFrame,
    safe: f64,
    height: f64,
    elapsed: f64,
) -> Result<BodyPose, String> {
    let t = (elapsed / OUT_SECONDS).clamp(0., 1.);
    if t == 0. {
        return Ok(start);
    }
    let target = safe + height;
    let p = if t < 0.42 {
        let u = smooth(t / 0.42);
        let rr = positive_lerp(start.eye.length(), safe.max(start.eye.length()), u);
        let target_lens = orbital_lens(start.lens, rr, safe);
        BodyPose {
            eye: start_frame.dir * rr,
            rotation: start.rotation.slerp(start_frame.rotation(), u).normalize(),
            lens: start.lens.blend(target_lens, u),
        }
    } else {
        let u = smooth((t - 0.42) / 0.58);
        let frame = start_frame.toward(focus.dir, u)?;
        let rr = positive_lerp(safe.max(start.eye.length()), target, u);
        body_at(frame, rr, orbital_lens(start.lens, rr, safe))
    };
    Ok(lens_guard(p, safe))
}
fn return_pose(
    start: BodyPose,
    start_frame: FocusFrame,
    live: BodyPose,
    safe: f64,
    elapsed: f64,
) -> Result<BodyPose, String> {
    let t = (elapsed / BACK_SECONDS).clamp(0., 1.);
    if t == 0. {
        return Ok(start);
    }
    if t == 1. {
        return Ok(live);
    }
    let dir = live
        .eye
        .try_normalize()
        .ok_or("E210 actual return eye invalid")?;
    // Give the great-circle return route genuine chord clearance, even when
    // leaving a close orbit or reversing during the initial radial lift.
    let high = (safe * 1.10).max(start.eye.length());
    let final_high = (safe * 1.10).max(live.eye.length());
    let p = if t < 0.24 {
        let u = smooth(t / 0.24);
        let rr = positive_lerp(start.eye.length(), high, u);
        BodyPose {
            eye: start_frame.dir * rr,
            rotation: start.rotation.slerp(start_frame.rotation(), u).normalize(),
            lens: start.lens.blend(orbital_lens(start.lens, rr, safe), u),
        }
    } else if t < 0.63 {
        let u = smooth((t - 0.24) / 0.39);
        let frame = start_frame.toward(dir, u)?;
        let rr = positive_lerp(high, final_high, u);
        body_at(frame, rr, orbital_lens(live.lens, rr, safe))
    } else {
        let u = smooth((t - 0.63) / 0.37);
        let frame = start_frame.toward(dir, 1.)?;
        let rr = positive_lerp(final_high, live.eye.length(), u);
        BodyPose {
            eye: dir * rr,
            rotation: frame.rotation().slerp(live.rotation, u).normalize(),
            lens: orbital_lens(live.lens, final_high, safe).blend(live.lens, u),
        }
    };
    Ok(if t < 0.63 { lens_guard(p, safe) } else { p })
}
impl StrategyCamera {
    pub fn owns_input(&self) -> bool {
        self.active.is_some()
    }
    pub fn output(&self) -> Option<Output> {
        self.active.as_ref().map(|a| a.output)
    }
    /// Picking a field does not force the camera to its centre. Existing E17
    /// home/remaining-field actions use FocusRequest to explicitly travel.
    pub(crate) fn select(&mut self, field: HexId, grid: &PlanetGrid) {
        if (field.0 as usize) < grid.len()
            && let Some(a) = self.active.as_mut()
            && a.output.stage == Stage::Orbit
        {
            a.output.selected = Some(field);
        }
    }
    /// Acquire exactly one local lease from Play. Existing Photo/Menu/Shop/Map
    /// owner, unconnected player, debug fly camera or missing real cockpit pose
    /// cannot be stolen. Adapter must certify no other writer claims strategy.
    pub fn begin(
        &mut self,
        game: GameState,
        input: InputMode,
        owners_free: bool,
        window_focused: bool,
        owner: OwnerFrame,
        players: &Players,
        grid: &PlanetGrid,
        surface: &impl RadialSurface,
        selected: Option<HexId>,
        actual_aim: Option<DVec3>,
    ) -> Result<Output, String> {
        if self.active.is_some()
            || game != GameState::Playing
            || input != InputMode::Play
            || !owners_free
            || !window_focused
            || !owner.valid(players)
            || !outside(surface, owner.pose.eye)
        {
            return Err("E210 existing input/camera owner unavailable".into());
        }
        let (r, _) = safe_radius(surface)?;
        if (grid.radius() - r).abs() > 1e-7 {
            return Err("E210 grid/surface mismatch".into());
        }
        let entry = frame_from_pose(owner.pose)?;
        let selected = selected.filter(|h| (h.0 as usize) < grid.len());
        let direction = if let Some(h) = selected {
            grid.center(h)
        } else if let Some(aim) = actual_aim
            .and_then(|d| d.try_normalize())
            .filter(|d| d.is_finite())
        {
            aim
        } else {
            // Bounded real E98 ray for ordinary eye when no selected/focused
            // marker exists. Sky look simply keeps current local radial focus.
            raycast(surface, owner.pose.eye, owner.pose.forward(), r.min(100.))
                .ok()
                .flatten()
                .map_or(entry.dir, |hit| hit.direction)
        };
        let orbit = entry.toward(direction, 1.)?;
        let height_m = r * DEFAULT_HEIGHT_R;
        let output = Output {
            binding: owner.binding,
            frame: owner.frame,
            stage: Stage::Outbound,
            pose: owner.pose,
            focus: orbit,
            selected,
            velocity_mps: DVec3::ZERO,
            live_owner: owner.identity,
        };
        self.active = Some(Active {
            binding: owner.binding,
            output,
            route: Some(Flight::Out {
                start: owner.pose,
                frame: entry,
                elapsed: 0.,
            }),
            orbit,
            desired_focus: None,
            height_m,
            target_height_m: height_m,
            radius: r,
        });
        Ok(output)
    }
    pub fn abort(&mut self, reason: Abort) -> Step {
        self.active = None;
        Step::Aborted(reason)
    }
    /// Frame stamp belongs to the existing owner/camera update. Repeated
    /// invocation of this exact frame consumes neither input nor time twice.
    /// During transition only the exclusive back edge is accepted. Return
    /// samples the *current* ordinary owner each frame, never forces old seat.
    pub fn step(
        &mut self,
        owner: OwnerFrame,
        players: &Players,
        grid: &PlanetGrid,
        surface: &impl RadialSurface,
        game: GameState,
        still_owns_input: bool,
        window_focused: bool,
        dt: f64,
        intent: Intent,
    ) -> Result<Step, String> {
        let Some(mut a) = self.active else {
            return Ok(Step::Idle);
        };
        if game != GameState::Playing || !still_owns_input {
            return Ok(self.abort(Abort::ModeTaken));
        }
        if !window_focused {
            return Ok(self.abort(Abort::WindowLost));
        }
        if owner.binding != a.binding {
            return Ok(self.abort(Abort::EpochOrCameraChanged));
        }
        if !owner.valid(players) {
            return Ok(self.abort(Abort::PlayerOwnerMissing));
        }
        if owner.frame < a.output.frame {
            return Err("E210 stale owner frame".into());
        }
        if owner.frame == a.output.frame {
            return Ok(if a.output.stage == Stage::AwaitingNeutral {
                Step::Handoff(a.output)
            } else {
                Step::Running(a.output)
            });
        }
        if !dt.is_finite() || dt < 0. || !intent.valid() {
            return Err("E210 invalid local input/timing".into());
        }
        let dt = dt.min(MAX_STEP_DT);
        let (r, safe) = safe_radius(surface)?;
        if (r - a.radius).abs() > 1e-7 || (grid.radius() - r).abs() > 1e-7 {
            return Ok(self.abort(Abort::InvalidActualSurface));
        }
        if !outside(surface, a.output.pose.eye) || !outside(surface, owner.pose.eye) {
            return Ok(self.abort(Abort::InvalidActualSurface));
        }
        let prior = a.output.pose;
        if a.output.stage == Stage::AwaitingNeutral {
            if !safe_segment(surface, prior.eye, owner.pose.eye, safe) {
                a.start_return(owner.identity)?;
            } else {
                a.output.pose = owner.pose;
                a.output.live_owner = owner.identity;
                a.output.frame = owner.frame;
                a.output.velocity_mps = velocity(prior, owner.pose, dt, r);
                self.active = Some(a);
                return Ok(Step::Handoff(a.output));
            }
        }
        if intent.back && matches!(a.output.stage, Stage::Outbound | Stage::Orbit) {
            a.start_return(owner.identity)?;
        }
        let proposed = match a.route {
            Some(Flight::Out {
                start,
                frame,
                elapsed,
            }) => {
                let elapsed = (elapsed + dt).min(OUT_SECONDS);
                let p = out_pose(start, frame, a.orbit, safe, a.height_m, elapsed)?;
                if elapsed >= OUT_SECONDS {
                    a.route = None;
                    a.output.stage = Stage::Orbit;
                } else {
                    a.route = Some(Flight::Out {
                        start,
                        frame,
                        elapsed,
                    });
                }
                p
            }
            Some(Flight::Back {
                start,
                frame,
                elapsed,
                target,
            }) => {
                let (start, frame, elapsed) = if target != owner.identity {
                    (prior, frame_from_pose(prior)?, 0.)
                } else {
                    (start, frame, elapsed)
                };
                let elapsed = (elapsed + dt).min(BACK_SECONDS);
                let p = return_pose(start, frame, owner.pose, safe, elapsed)?;
                if elapsed >= BACK_SECONDS {
                    a.route = None;
                    a.output.stage = Stage::AwaitingNeutral;
                } else {
                    a.route = Some(Flight::Back {
                        start,
                        frame,
                        elapsed,
                        target: owner.identity,
                    });
                }
                p
            }
            None => {
                if let Some(focus) = intent.focus {
                    match focus {
                        FocusRequest::Hex(h) if (h.0 as usize) < grid.len() => {
                            a.output.selected = Some(h);
                            a.desired_focus = Some(grid.center(h));
                        }
                        FocusRequest::Direction(d) => a.desired_focus = Some(d.normalize()),
                        _ => {}
                    }
                }
                // Keep the entire camera chord outside the conservative
                // world bound, even for an antipodal focus at minimum zoom
                // or a hitch. Current/next orbital height never below lower.
                let lower = (MIN_HEIGHT_R * r).max(0.5);
                let arc_limit = (2. * (safe / (safe + lower)).clamp(0., 1.).acos() * 0.9).min(0.30);
                if intent.pan_rad != DVec2::ZERO {
                    a.orbit = a.orbit.pan(intent.pan_rad.clamp_length_max(arc_limit))?;
                    a.desired_focus = None;
                }
                if let Some(target) = a.desired_focus {
                    let angle = a.orbit.dir.angle_between(target);
                    let share = if angle < 1e-5 {
                        1.
                    } else {
                        (1. - (-FOCUS_RATE * dt).exp()).min(arc_limit / angle)
                    };
                    a.orbit = a.orbit.toward(target, share)?;
                    if share == 1. {
                        a.desired_focus = None;
                    }
                }
                let desired = a.target_height_m * (-intent.zoom_log.clamp(-2., 2.)).exp();
                // Continue zooming inward past orbital minimum -> the same
                // continuous return curve (instead of a hard camera toggle).
                if desired < lower && a.height_m <= lower * 1.02 && intent.zoom_log > 0. {
                    a.start_return(owner.identity)?;
                    prior
                } else {
                    a.target_height_m = desired.clamp(lower, MAX_HEIGHT_R * r);
                    a.height_m =
                        positive_lerp(a.height_m, a.target_height_m, 1. - (-ZOOM_RATE * dt).exp());
                    let rr = safe + a.height_m;
                    body_at(a.orbit, rr, orbital_lens(owner.pose.lens, rr, safe))
                }
            }
        };
        proposed.check()?;
        if !safe_segment(surface, prior.eye, proposed.eye, safe) {
            // A moving return target can cross a new ice wall; do not jump
            // through it. Replan from last safe pose via whole-world clearance.
            if matches!(a.output.stage, Stage::Returning | Stage::AwaitingNeutral) {
                a.output.pose = prior;
                a.start_return(owner.identity)?;
            } else {
                return Ok(self.abort(Abort::InvalidActualSurface));
            }
        } else {
            a.output.pose = proposed;
        }
        a.output.frame = owner.frame;
        a.output.focus = a.orbit;
        a.output.velocity_mps = velocity(prior, a.output.pose, dt, r);
        a.output.live_owner = owner.identity;
        let out = a.output;
        let handoff = out.stage == Stage::AwaitingNeutral;
        self.active = Some(a);
        Ok(if handoff {
            Step::Handoff(out)
        } else {
            Step::Running(out)
        })
    }
    /// Existing cursor owner and E121 neutral barrier own the actual mode
    /// switch. Caller confirms both input sources neutral, same binding/frame;
    /// result is the *current* camera/seat identity, not a command to enter seat.
    pub fn acknowledge_release(
        &mut self,
        owner: OwnerFrame,
        neutral: bool,
    ) -> Option<OwnerIdentity> {
        let a = self.active?;
        if a.output.stage != Stage::AwaitingNeutral
            || !neutral
            || owner.binding != a.binding
            || owner.frame != a.output.frame
            || owner.identity != a.output.live_owner
        {
            return None;
        }
        self.active = None;
        Some(owner.identity)
    }
}
impl Active {
    fn start_return(&mut self, identity: OwnerIdentity) -> Result<(), String> {
        self.route = Some(Flight::Back {
            start: self.output.pose,
            frame: frame_from_pose(self.output.pose)?,
            elapsed: 0.,
            target: identity,
        });
        self.output.stage = Stage::Returning;
        Ok(())
    }
}
fn velocity(before: BodyPose, after: BodyPose, dt: f64, r: f64) -> DVec3 {
    if dt <= 1e-5 {
        return DVec3::ZERO;
    }
    let v = (after.eye - before.eye) / dt;
    if v.is_finite() {
        v.clamp_length_max(r * 6.)
    } else {
        DVec3::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{GeneratorVersion, WorldSeed},
        },
        game::home_base::HomeBase,
        planet::{
            streaming::{LiveStreamPlan, StreamKind, StreamLimits},
            surface_query::{DepthSurface, SphereSurface},
            volume_round::VolumeRound,
        },
        session::types::{DriveIntent, PlayerPose},
        vehicles::fleet::{Driver, Vehicle, VehicleKind},
        world_origin::{MainCamera, WorldOriginPlugin},
    };
    fn settings() -> (Balancing, PlanetGrid, VolumeRound) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut strata = strata.unwrap();
        strata.generator_version = GeneratorVersion::DEPOSITION;
        let profile = strata.freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        (values, grid, round)
    }
    fn pose_at(surface: &impl RadialSurface, direction: DVec3, alt: f64) -> BodyPose {
        let dir = direction.normalize();
        let eye = dir * (surface.outer_radius_m(dir).unwrap() + alt);
        let heading = dir.any_orthonormal_vector();
        let view = crate::player::controller::View::new(dir, heading, heading);
        let rotation = view.rotation();
        BodyPose {
            eye,
            rotation: DQuat::from_xyzw(
                rotation.x as f64,
                rotation.y as f64,
                rotation.z as f64,
                rotation.w as f64,
            )
            .normalize(),
            lens: Lens {
                fov_rad: 70_f64.to_radians(),
                near_m: 0.03,
                far_m: 8000.,
            },
        }
    }
    fn players(surface: &impl RadialSurface, dir: DVec3) -> Players {
        let mut p = Players::default();
        for (id, d) in [(PlayerId::HOST, dir), (PlayerId::GUEST, -dir)] {
            p.join(
                id,
                PlayerPose {
                    pos: d * surface.outer_radius_m(d).unwrap(),
                    look: d.any_orthonormal_vector(),
                },
            );
        }
        p
    }
    fn ordinary(binding: Binding, frame: u64, pose: BodyPose) -> OwnerFrame {
        OwnerFrame {
            binding,
            frame,
            identity: OwnerIdentity {
                mode: CameraMode::Walk,
                seat: None,
                cockpit: false,
            },
            pose,
        }
    }
    fn running(step: Step) -> Output {
        match step {
            Step::Running(o) | Step::Handoff(o) => o,
            other => panic!("expected actual local strategy output: {other:?}"),
        }
    }
    #[test]
    fn e210_real_volume_eye_to_antipodal_orbit_poles_and_unchanged_peer_stream_demands() {
        let (_values, grid, round) = settings();
        let surface = DepthSurface::new(&grid, &round);
        let initial_dir = grid.center(HexId(0));
        let eye = pose_at(&surface, initial_dir, 1.8);
        let p = players(&surface, initial_dir);
        let truth = p.0.clone();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(WorldOriginPlugin);
        let origin = WorldOrigin(eye.eye + DVec3::new(700., 5., -400.));
        app.insert_resource(origin);
        let camera = app
            .world_mut()
            .spawn((
                MainCamera,
                Transform::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: eye.lens.fov_rad as f32,
                    near: eye.lens.near_m as f32,
                    far: eye.lens.far_m as f32,
                    ..default()
                }),
            ))
            .id();
        {
            let mut e = app.world_mut().entity_mut(camera);
            let mut t = e.get_mut::<Transform>().unwrap();
            t.translation = render_translation(eye.eye, origin.0);
            let q = eye.rotation;
            t.rotation = Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32);
        }
        let e = app.world().entity(camera);
        let captured = BodyPose::from_existing(
            e.get::<Transform>().unwrap(),
            e.get::<Projection>().unwrap(),
            origin,
        )
        .unwrap();
        assert!(captured.eye.distance(eye.eye) < 0.001);
        let lease = Binding {
            camera,
            epoch: 17,
            player: PlayerId::HOST,
        };
        let mut owner = ordinary(lease, 0, captured);
        let selected = grid.hex_at(-initial_dir);
        let mut rig = StrategyCamera::default();
        assert!(
            rig.begin(
                GameState::Playing,
                InputMode::Menu,
                true,
                true,
                owner,
                &p,
                &grid,
                &surface,
                Some(selected),
                None
            )
            .is_err()
        );
        let begin = rig
            .begin(
                GameState::Playing,
                InputMode::Play,
                true,
                true,
                owner,
                &p,
                &grid,
                &surface,
                Some(selected),
                None,
            )
            .unwrap();
        assert_eq!(begin.pose, captured);
        let mut output = begin;
        let geo = (
            round.simulation_tick,
            round.removed_m3(),
            round.accounting.clone(),
        );
        let mut recentered = false;
        for frame in 1..=150 {
            owner.frame = frame;
            let previous = output;
            output = running(
                rig.step(
                    owner,
                    &p,
                    &grid,
                    &surface,
                    GameState::Playing,
                    true,
                    true,
                    1. / 60.,
                    Intent::default(),
                )
                .unwrap(),
            );
            assert!(output.pose.eye.is_finite());
            assert!(safe_segment(
                &surface,
                previous.pose.eye,
                output.pose.eye,
                safe_radius(&surface).unwrap().1
            ));
            assert!(
                previous.pose.rotation.dot(output.pose.rotation).abs() > 0.98,
                "no rotational jump"
            );
            let current_origin = *app.world().resource::<WorldOrigin>();
            {
                let mut e = app.world_mut().entity_mut(camera);
                let mut transform = *e.get::<Transform>().unwrap();
                let mut projection = e.get::<Projection>().unwrap().clone();
                output
                    .apply_to_main(
                        camera,
                        lease.epoch,
                        current_origin,
                        &mut transform,
                        &mut projection,
                    )
                    .unwrap();
                e.insert((transform, projection));
            }
            app.update();
            let origin = *app.world().resource::<WorldOrigin>();
            recentered |= origin.0 != current_origin.0;
            let actual = origin.absolute(app.world().get::<Transform>(camera).unwrap().translation);
            assert!(actual.distance(output.pose.eye) < 0.0015);
        }
        assert!(recentered);
        assert_eq!(output.stage, Stage::Orbit);
        assert_eq!(output.selected, Some(selected));
        assert!(output.pose.eye.normalize().distance(grid.center(selected)) < 1e-8);
        // Both actual poles and an antipodal turn: tangent horizon remains
        // continuous and the earlier selected HexId remains available.
        for pole in [DVec3::Y, -DVec3::Y] {
            for i in 0..180 {
                owner.frame += 1;
                let prev = output;
                let input = if i == 0 {
                    Intent {
                        focus: Some(FocusRequest::Direction(pole)),
                        ..default()
                    }
                } else {
                    Intent::default()
                };
                output = running(
                    rig.step(
                        owner,
                        &p,
                        &grid,
                        &surface,
                        GameState::Playing,
                        true,
                        true,
                        1. / 60.,
                        input,
                    )
                    .unwrap(),
                );
                assert!(prev.pose.rotation.dot(output.pose.rotation).abs() > 0.97);
                assert!(output.focus.dir.dot(output.focus.up).abs() < 1e-8);
            }
            assert!(output.pose.eye.normalize().distance(pole) < 1e-4);
            assert_eq!(output.selected, Some(selected));
        }
        // One frame consumed once even if two schedule/UI producers supplied it.
        owner.frame += 1;
        let pointer = Intent {
            pan_rad: DVec2::new(0.1, 0.02),
            zoom_log: 0.3,
            ..default()
        };
        let pad = Intent {
            pan_rad: DVec2::new(-0.2, 0.06),
            zoom_log: -0.8,
            ..default()
        };
        assert_eq!(Intent::merge(pointer, pad), pointer);
        output = running(
            rig.step(
                owner,
                &p,
                &grid,
                &surface,
                GameState::Playing,
                true,
                true,
                1. / 60.,
                Intent::merge(pointer, pad),
            )
            .unwrap(),
        );
        assert_eq!(
            running(
                rig.step(
                    owner,
                    &p,
                    &grid,
                    &surface,
                    GameState::Playing,
                    true,
                    true,
                    1. / 60.,
                    Intent {
                        back: true,
                        ..default()
                    }
                )
                .unwrap()
            ),
            output
        );
        let peer = live_view_demands(output.pose.eye, PlayerId::HOST, Some(&p), None, 35.)[1];
        let demands = output.stream_demands(&p, None, 35.);
        assert_eq!(demands.len(), 2);
        assert_eq!(demands[1], peer);
        assert_eq!(demands[0].eye, output.pose.eye);
        let mut stream = LiveStreamPlan::default();
        assert!(stream.refresh(&grid, 17, &demands, StreamLimits::default()));
        let plan = stream.get().unwrap();
        assert!(
            plan.order(StreamKind::Nature)
                .contains(&grid.hex_at(peer.eye))
        );
        let high = output.stream_demands(&p, None, 120.);
        assert!(stream.refresh(&grid, 17, &high, StreamLimits::default()));
        assert_eq!(p.0, truth);
        assert_eq!(
            (
                round.simulation_tick,
                round.removed_m3(),
                round.accounting.clone()
            ),
            geo
        );
        let count = {
            let w = app.world_mut();
            w.query_filtered::<Entity, With<MainCamera>>()
                .iter(w)
                .count()
        };
        assert_eq!(count, 1, "no duplicate camera created");
    }
    #[test]
    fn e210_return_to_current_seated_owner_and_neutral_handoff_not_old_pose() {
        let (_values, grid, round) = settings();
        let surface = DepthSurface::new(&grid, &round);
        let dir = grid.center(HexId(0));
        let mut p = players(&surface, dir);
        let pose = pose_at(&surface, dir, 1.8);
        let mut w = World::new();
        let camera = w.spawn_empty().id();
        let binding = Binding {
            player: PlayerId::HOST,
            epoch: 5,
            camera,
        };
        let mut owner = ordinary(binding, 0, pose);
        let mut rig = StrategyCamera::default();
        rig.begin(
            GameState::Playing,
            InputMode::Play,
            true,
            true,
            owner,
            &p,
            &grid,
            &surface,
            Some(grid.hex_at(-dir)),
            None,
        )
        .unwrap();
        let mut frame = 0;
        for i in 1..=150 {
            frame = i;
            owner.frame = frame;
            running(
                rig.step(
                    owner,
                    &p,
                    &grid,
                    &surface,
                    GameState::Playing,
                    true,
                    true,
                    1. / 60.,
                    Intent::default(),
                )
                .unwrap(),
            );
        }
        frame += 1;
        owner.frame = frame;
        let o = running(
            rig.step(
                owner,
                &p,
                &grid,
                &surface,
                GameState::Playing,
                true,
                true,
                1. / 60.,
                Intent {
                    back: true,
                    ..default()
                },
            )
            .unwrap(),
        );
        assert_eq!(o.stage, Stage::Returning);
        // The real host can change the local confirmed seat during the camera
        // return; the existing presentation owner will now supply the cockpit
        // pose. Never overwrite the host's seat or resurrect the old walk view.
        let vehicle = VehicleId(7);
        let new_dir = grid.center(grid.neighbors(grid.hex_at(dir))[0]);
        let seat_pose = pose_at(&surface, new_dir, 3.2);
        let driver = p.get_mut(PlayerId::HOST).unwrap();
        driver.vehicle = Some(vehicle);
        driver.pose.pos = new_dir * surface.outer_radius_m(new_dir).unwrap();
        driver.pose.look = new_dir.any_orthonormal_vector();
        let mut fleet = Fleet::default();
        fleet.all.insert(
            vehicle,
            Vehicle {
                id: vehicle,
                kind: VehicleKind::Unimog,
                pos: driver.pose.pos,
                last_pos: driver.pose.pos,
                forward: driver.pose.look,
                speed: 5.,
                breite_stufe: 1,
                tempo_stufe: 1,
                driver: Some(Driver::Player(PlayerId::HOST)),
                intent: DriveIntent::default(),
                energy: 20.,
                working: false,
                flying: false,
            },
        );
        fleet.next = 8;
        owner.identity = OwnerIdentity {
            mode: CameraMode::Vehicle(vehicle),
            seat: Some(vehicle),
            cockpit: true,
        };
        owner.pose = seat_pose;
        let truth = p.0.clone();
        let fleet_truth = fleet.all.clone();
        let mut last = o;
        for i in 0..180 {
            frame += 1;
            owner.frame = frame;
            // Live existing owner updates target to the confirmed current
            // position; the fixture doesn't modify any camera/seat from rig.
            let input = Intent::default();
            last = running(
                rig.step(
                    owner,
                    &p,
                    &grid,
                    &surface,
                    GameState::Playing,
                    true,
                    true,
                    1. / 60.,
                    input,
                )
                .unwrap(),
            );
            if last.stage == Stage::AwaitingNeutral {
                break;
            }
            if i == 179 {
                panic!("continuous return failed");
            }
        }
        assert_eq!(last.stage, Stage::AwaitingNeutral);
        assert_eq!(last.pose, seat_pose);
        assert_eq!(last.live_owner, owner.identity);
        assert!(rig.owns_input());
        assert_eq!(rig.acknowledge_release(owner, false), None);
        assert!(rig.owns_input());
        assert_eq!(rig.acknowledge_release(owner, true), Some(owner.identity));
        assert!(!rig.owns_input());
        assert_eq!(p.0, truth);
        assert_eq!(fleet.all, fleet_truth);
        assert_eq!(p.get(PlayerId::HOST).unwrap().vehicle, Some(vehicle));
    }
    #[test]
    fn e211_real_controller_map_select_claim_keeps_native_pan_zoom_back_and_home() {
        use crate::input::gamepad::{PadControl, producer_fixture as pad};
        use bevy::input::gamepad::GamepadAxis;
        let mut app = pad::app(crate::session::Role::Host);
        app.insert_resource(InputMode::Map);
        let device = pad::connect(&mut app);
        pad::axis(&mut app, device, GamepadAxis::LeftStickX, 0.8);
        pad::button(&mut app, device, PadControl::Rt, 1.);
        pad::button(&mut app, device, PadControl::South, 1.);
        let frame = app.world().resource::<ControllerFrame>().clone();
        assert!(frame.pressed(ControlAction::MapSelect));
        assert!(frame.map_pan.x > 0. && frame.map_zoom > 0.);
        let surface = SphereSurface::new(100.);
        let owner = ordinary(
            Binding {
                player: PlayerId::HOST,
                epoch: 7,
                camera: device,
            },
            0,
            pose_at(&surface, DVec3::Y, 1.8),
        );
        let h = HexId(2);
        let standard =
            Intent::from_existing_controller(&frame, owner, 1. / 60., 1., Some(h), Some(h));
        assert_eq!(standard.focus, Some(FocusRequest::Hex(h)));
        let claimed = Intent::from_existing_controller_claimed(
            &frame,
            owner,
            1. / 60.,
            1.,
            Some(h),
            Some(h),
            true,
        );
        assert_eq!(claimed.focus, None);
        assert!(claimed.pan_rad.x > 0. && claimed.zoom_log > 0.);
        pad::button(&mut app, device, PadControl::Select, 1.);
        let frame = app.world().resource::<ControllerFrame>();
        assert!(frame.pressed(ControlAction::MapHome));
        assert_eq!(
            Intent::from_existing_controller_claimed(
                frame,
                owner,
                1. / 60.,
                1.,
                Some(h),
                Some(h),
                true
            )
            .focus,
            Some(FocusRequest::Hex(h))
        );
        pad::button(&mut app, device, PadControl::East, 1.);
        let frame = app.world().resource::<ControllerFrame>();
        assert!(frame.pressed(ControlAction::Back));
        assert!(
            Intent::from_existing_controller_claimed(
                frame,
                owner,
                1. / 60.,
                1.,
                Some(h),
                Some(h),
                true
            )
            .back
        );
    }

    #[test]
    fn e210_stale_epoch_window_and_controller_context_do_not_take_other_camera_or_duplicate_input()
    {
        let grid = PlanetGrid::new(100., 50.);
        let surface = SphereSurface::new(100.);
        let dir = DVec3::Y;
        let p = players(&surface, dir);
        let mut w = World::new();
        let camera = w.spawn_empty().id();
        let other = w.spawn_empty().id();
        let binding = Binding {
            player: PlayerId::HOST,
            epoch: 7,
            camera,
        };
        let mut owner = ordinary(binding, 0, pose_at(&surface, dir, 1.8));
        let mut controller = ControllerFrame::default();
        controller.armed = true;
        controller.device = Some(other);
        controller.local_player = Some(PlayerId::HOST);
        controller.snapshot_epoch = 7;
        controller.context = ControllerContext::Map;
        controller.map_pan = Vec2::X;
        controller.map_zoom = 1.;
        let pad = Intent::from_existing_controller(&controller, owner, 1. / 60., 1., None, None);
        assert!(pad.active());
        controller.snapshot_epoch = 8;
        assert!(
            !Intent::from_existing_controller(&controller, owner, 1. / 60., 1., None, None)
                .active()
        );
        let pointer = Intent {
            pan_rad: DVec2::X * 0.02,
            zoom_log: 0.2,
            ..default()
        };
        assert_eq!(Intent::merge(pointer, pad), pointer);
        assert_eq!(
            Intent::merge(
                pointer,
                Intent {
                    back: true,
                    ..default()
                }
            ),
            Intent {
                back: true,
                ..default()
            }
        );
        let mut rig = StrategyCamera::default();
        let output = rig
            .begin(
                GameState::Playing,
                InputMode::Play,
                true,
                true,
                owner,
                &p,
                &grid,
                &surface,
                None,
                None,
            )
            .unwrap();
        let mut target = Transform::default();
        let mut projection = Projection::Perspective(PerspectiveProjection::default());
        assert!(
            output
                .apply_to_main(
                    other,
                    7,
                    WorldOrigin::default(),
                    &mut target,
                    &mut projection
                )
                .is_err()
        );
        assert!(
            output
                .apply_to_main(
                    camera,
                    8,
                    WorldOrigin::default(),
                    &mut target,
                    &mut projection
                )
                .is_err()
        );
        owner.binding.epoch = 8;
        owner.frame = 1;
        assert_eq!(
            rig.step(
                owner,
                &p,
                &grid,
                &surface,
                GameState::Playing,
                true,
                true,
                0.1,
                Intent::default()
            )
            .unwrap(),
            Step::Aborted(Abort::EpochOrCameraChanged)
        );
        assert!(!rig.owns_input());
        rig.begin(
            GameState::Playing,
            InputMode::Play,
            true,
            true,
            owner,
            &p,
            &grid,
            &surface,
            None,
            None,
        )
        .unwrap();
        owner.frame = 2;
        assert_eq!(
            rig.step(
                owner,
                &p,
                &grid,
                &surface,
                GameState::Playing,
                true,
                false,
                0.1,
                Intent::default()
            )
            .unwrap(),
            Step::Aborted(Abort::WindowLost)
        );
    }
}
