//! Lokale Laufsteuerung auf der Kugel, Bodenkamera, Mausfang und F9.
//!
//! Der Host simuliert den Standort und die Sprunghöhe mit 30 Hz. Lokal werden
//! bestätigte Posen geglättet, der Mausblick bleibt sofort responsiv.
//! Der Blick wird als Tangente plus Neigung geführt und beim Gehen mitgedreht.
//! Dadurch gibt es weder Pole noch ein ausgezeichnetes Welt-Oben.

use bevy::{
    input::{InputSystems, mouse::AccumulatedMouseMotion},
    math::{DMat3, DQuat, DVec3},
    prelude::*,
    ui::UiSystems,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    balancing::Balancing,
    input::{CameraMode, InputMode},
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, LocalPlayer, Outbox, Players, RoundSetup, SnapshotEpoch, types::*},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};

/// Radiant je Mauspixel, auch für den Freiflug.
pub const SENSITIVITY: f64 = 0.0015;
/// Knapp unter 90°, damit Blick und Oben nie zusammenfallen.
const MAX_PITCH: f64 = 1.55;
/// So lange nach dem Einfangen zählen Mausklicks nicht als Aktion (der Klick
/// ins Fenster kann ein paar Bilder nach dem Fokus eintreffen).
const SWALLOW_CLICK_S: f32 = 0.15;

/// Laufen, Blick und Bodenkamera. Wer die aktuelle Kamera braucht: `.after(ControllerSet)`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ControllerSet;

pub struct ControllerPlugin;

impl Plugin for ControllerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalBody>()
            .init_resource::<super::camera_motion::CameraMotion>()
            .add_systems(RoundSetup, reset)
            .add_systems(
                PreUpdate,
                capture_mouse.after(InputSystems).before(UiSystems::Focus),
            )
            .add_systems(
                Update,
                (
                    follow_players,
                    toggle_fly,
                    walk,
                    super::camera_motion::update,
                    place_camera,
                )
                    .chain()
                    .in_set(ControllerSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// Augenpunkt über den Füßen.
pub fn eye_position(pose: &PlayerPose, augenhoehe_m: f64) -> DVec3 {
    pose.pos + pose.pos.normalize_or_zero() * augenhoehe_m
}

/// Erster Schnittpunkt des Blickstrahls mit dem Boden, absolut. `None` ins All.
pub fn aim_ground(from: DVec3, aim: DVec3, radius_m: f64) -> Option<DVec3> {
    if !from.is_finite() {
        return None;
    }
    let dir = aim.try_normalize()?;
    let outside = from.length_squared() - radius_m * radius_m;
    if outside <= 0.0 {
        // Auge auf oder im Boden: direkt darunter, nicht die Gegenseite.
        return from.try_normalize().map(|up| up * radius_m);
    }
    let along = from.dot(dir);
    let disc = along * along - outside;
    if along >= 0.0 || disc < 0.0 {
        return None;
    }
    // Stabile Form von -along - sqrt(disc)
    let distance = outside / (disc.sqrt() - along);
    Some((from + dir * distance).normalize() * radius_m)
}

/// Standrichtung und Blick relativ zum lokalen Boden.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Vom Planetenmittelpunkt weg
    pub up: DVec3,
    /// Blickrichtung in der Bodenebene, Einheitsvektor
    pub heading: DVec3,
    /// Neigung, positiv nach oben
    pub pitch: f64,
}

impl View {
    /// `fallback` gilt als Vorwärts, wenn der Blick senkrecht steht.
    pub fn new(up: DVec3, look: DVec3, fallback: DVec3) -> Self {
        let up = up.try_normalize().unwrap_or(DVec3::Y);
        let look = look.normalize_or_zero();
        let tangent = |v: DVec3| {
            let flat = v.reject_from_normalized(up);
            (flat.length_squared() > 1e-8).then(|| flat.normalize())
        };
        Self {
            up,
            heading: tangent(look)
                .or_else(|| tangent(fallback))
                .unwrap_or_else(|| up.any_orthonormal_vector()),
            pitch: look
                .dot(up)
                .clamp(-1.0, 1.0)
                .asin()
                .clamp(-MAX_PITCH, MAX_PITCH),
        }
    }

    pub fn look(&self) -> DVec3 {
        self.heading * self.pitch.cos() + self.up * self.pitch.sin()
    }

    pub fn right(&self) -> DVec3 {
        self.heading.cross(self.up)
    }

    /// Mausbewegung in Pixeln.
    pub fn turn(&mut self, mouse: Vec2) {
        let yaw = DQuat::from_axis_angle(self.up, -mouse.x as f64 * SENSITIVITY);
        self.heading = (yaw * self.heading)
            .reject_from_normalized(self.up)
            .normalize();
        self.pitch = (self.pitch - mouse.y as f64 * SENSITIVITY).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Geht `angle` rad auf dem Großkreis in Richtung `dir` (Tangente) und
    /// nimmt den Blick parallel mit.
    pub fn travel(&mut self, dir: DVec3, angle: f64) {
        let step = DQuat::from_axis_angle(self.up.cross(dir).normalize(), angle);
        self.up = (step * self.up).normalize();
        self.heading = (step * self.heading)
            .reject_from_normalized(self.up)
            .normalize();
    }

    /// Kamera- oder Figurendrehung (-Z nach vorn).
    pub fn rotation(&self) -> Quat {
        let (look, right) = (self.look(), self.right());
        DQuat::from_mat3(&DMat3::from_cols(right, right.cross(look), -look))
            .normalize()
            .as_quat()
    }
}

/// Exakter Zustand des lokalen Spielers. `None`, bis `Players` ihn kennt.
#[derive(Resource, Default)]
pub struct LocalBody {
    view: Option<View>,
    render_pos: DVec3,
    vehicle: Option<VehicleId>,
    epoch: u64,
    space_held: bool,
    pad_device: Option<Entity>,
    jetpack_armed: bool,
}

impl LocalBody {
    /// Explicit non-production review fixture camera snap. Only opt-in test
    /// scripts call this; normal camera authority remains unchanged.
    pub(crate) fn review_snap(&mut self, pose: PlayerPose, epoch: u64) {
        self.view = Some(View::new(pose.pos, pose.look, DVec3::ZERO));
        self.render_pos = pose.pos;
        self.epoch = epoch;
        self.vehicle = None;
        self.space_held = false;
        self.pad_device = None;
        self.jetpack_armed = false;
    }
    pub fn pose(&self, _radius_m: f64) -> Option<PlayerPose> {
        self.view.map(|view| PlayerPose {
            pos: self.render_pos,
            look: view.look(),
        })
    }
}

fn reset(
    mut body: ResMut<LocalBody>,
    mut camera: ResMut<CameraMode>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
) {
    *body = LocalBody {
        space_held: keys.is_some_and(|k| k.pressed(KeyCode::Space)),
        ..default()
    };
    *camera = CameraMode::Walk;
}

/// Startplatz sowie Ein- und Aussteigen.
fn follow_players(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    epoch: Res<SnapshotEpoch>,
    mut body: ResMut<LocalBody>,
    mut camera: ResMut<CameraMode>,
) {
    let Some(me) = players.get(local.0) else {
        return;
    };
    let left_vehicle = body.vehicle.is_some() && me.vehicle.is_none();
    let snap = body.view.is_none()
        || left_vehicle
        || body.epoch != epoch.0
        || body.render_pos.distance(me.pose.pos) > 20.0;
    if snap {
        body.view = Some(View::new(me.pose.pos, me.pose.look, DVec3::ZERO));
        body.render_pos = me.pose.pos;
        body.epoch = epoch.0;
        body.jetpack_armed = false;
    } else if let Some(mut view) = body.view {
        let blend = 1.0 - (-28.0 * time.delta_secs_f64()).exp();
        let goal = me.pose.pos.normalize_or(view.up);
        let mut up = view.up.lerp(goal, blend).normalize_or(goal);
        let r =
            body.render_pos.length() + (me.pose.pos.length() - body.render_pos.length()) * blend;
        let volume = ice.as_deref().and_then(IceWorld::volume);
        let mut radial = if me.vehicle.is_none() && me.motion.grounded {
            // Der autoritative Boden kann auch die begehbare Homebase sein.
            if volume.is_some() {
                me.pose.pos.length()
            } else {
                me.pose.pos.length().max(grid.radius())
            }
        } else if me.vehicle.is_none() && volume.is_none() {
            r.max(grid.radius())
        } else {
            r
        };
        if let Some(volume) = volume
            && me.vehicle.is_none()
            && volume
                .outer_radius(&grid, up)
                .is_none_or(|floor| radial < floor - 1e-6)
        {
            // Never lerp the eye through a taller neighboring column. Fall
            // back to the same valid authoritative pose for this frame,
            // rather than ramping the camera up to an obsolete sphere.
            up = goal;
            radial = me.pose.pos.length();
        }
        let q = DQuat::from_rotation_arc(view.up, up);
        view.heading = (q * view.heading)
            .reject_from_normalized(up)
            .normalize_or(up.any_orthonormal_vector());
        view.up = up;
        body.render_pos = up * radial;
        body.view = Some(view);
    }
    if body.vehicle != me.vehicle {
        body.vehicle = me.vehicle;
        // Freiflug bleibt, bis F9 ihn beendet.
        if *camera != CameraMode::Fly {
            camera.set_if_neq(ground_mode(me.vehicle));
        }
    }
}

fn ground_mode(vehicle: Option<VehicleId>) -> CameraMode {
    vehicle.map_or(CameraMode::Walk, CameraMode::Vehicle)
}

fn toggle_fly(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    body: Res<LocalBody>,
    mut camera: ResMut<CameraMode>,
) {
    if *mode == InputMode::Play && keys.just_pressed(KeyCode::F9) {
        *camera = if *camera == CameraMode::Fly {
            ground_mode(body.vehicle)
        } else {
            CameraMode::Fly
        };
    }
}

fn walk(
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    prefs: Option<Res<crate::preferences::Preferences>>,
    pads: Query<(Entity, &Gamepad)>,
    time: Res<Time<Real>>,
    mut body: ResMut<LocalBody>,
    mut outbox: ResMut<Outbox>,
) {
    use crate::input::{movement_axes, pad_axes, primary_pad, select_axes};
    let pad = primary_pad(&pads, prefs.as_ref().is_none_or(|p| p.gamepad));
    let device = pad.map(|(id, _)| id);
    let pad_held = pad.is_some_and(|(_, p)| p.pressed(GamepadButton::South));
    let key_held = keys.pressed(KeyCode::Space);
    let held = key_held || pad_held;
    // Hot connect or device switch must not synthesize a fresh jump from a
    // button already down. Existing held semantics remain unchanged.
    let pressed = held && !body.space_held && (key_held || device == body.pad_device);
    body.space_held = held;
    body.pad_device = device;
    let active = body.vehicle.is_none()
        && *mode == InputMode::Play
        && *camera == CameraMode::Walk
        && cursor.grab_mode != CursorGrabMode::None;
    if !active || !held {
        body.jetpack_armed = false;
    } else if pressed {
        body.jetpack_armed = true;
    }
    let jetpack_held = active && held && body.jetpack_armed;
    let Some(view) = &mut body.view else { return };
    if active {
        let sensitivity = prefs.as_ref().map_or(1.0, |p| p.mouse_sensitivity);
        if motion.delta != Vec2::ZERO {
            view.turn(motion.delta * sensitivity);
        } else if let Some((_, p)) = pad {
            // Right stick is an angular speed, not frame-rate-dependent
            // synthetic mouse events. 2rad/s at full deflection.
            let stick = pad_axes(p.right_stick());
            let pseudo = Vec2::new(stick.x, -stick.y)
                * (2.0 * time.delta_secs().min(0.05) / SENSITIVITY as f32);
            view.turn(pseudo * sensitivity);
        }
    }
    let axes = if active {
        let layout = prefs
            .as_ref()
            .map_or(crate::preferences::WalkLayout::Wasd, |p| p.walk_layout);
        select_axes(
            movement_axes(&keys, layout),
            pad.map_or(Vec2::ZERO, |(_, p)| p.left_stick()),
        )
    } else {
        Vec2::ZERO
    };
    outbox.push(ActionKind::Walk(WalkIntent {
        forward: axes.y,
        strafe: axes.x,
        sprint: active
            && (keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
                || pad.is_some_and(|(_, p)| p.pressed(GamepadButton::LeftThumb))),
        look: view.look(),
        enabled: active,
    }));
    outbox.push(ActionKind::JetpackHeld(jetpack_held));
    if active && pressed {
        outbox.push(ActionKind::Jump);
    }
}
fn place_camera(
    mode: Res<CameraMode>,
    body: Res<LocalBody>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    effects: Res<super::camera_motion::CameraMotion>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
) {
    if *mode != CameraMode::Walk || body.vehicle.is_some() {
        return;
    }
    let (Some(view), Some(pose)) = (&body.view, body.pose(grid.radius())) else {
        return;
    };
    let eye = eye_position(&pose, values.bewegung.augenhoehe_m) + view.up * effects.offset_m;
    camera.translation = render_translation(eye, origin.0);
    camera.rotation = view.rotation();
}

/// Einzige Stelle, die den Mauszeiger fängt und freigibt, für alle Modi.
fn capture_mouse(
    time: Res<Time<Real>>,
    state: Res<State<GameState>>,
    mode: Res<InputMode>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    window: Single<(&mut Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut swallow_s: Local<f32>,
) {
    let (mut window, mut cursor) = window.into_inner();
    let want = *state.get() == GameState::Playing && *mode == InputMode::Play && window.focused;
    let captured = cursor.grab_mode != CursorGrabMode::None;
    if want != captured {
        if want {
            // Ein gelockter Cursor bleibt, wo er ist; außerhalb des Fensters
            // gingen Klicks an andere Programme. Also: in die Mitte parken.
            let center = window.size() / 2.0;
            window.set_cursor_position(Some(center));
            *swallow_s = SWALLOW_CLICK_S;
        }
        cursor.grab_mode = if want {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        cursor.visible = !want;
    }
    // Ohne Fokus käme das Loslassen nicht mehr an.
    let lost_focus = captured && !window.focused;
    if (want && *swallow_s > 0.0) || lost_focus {
        // Als losgelassen melden, damit gedrückte UI-Knöpfe nicht hängen bleiben.
        mouse.release_all();
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            mouse.clear_just_pressed(button);
        }
        *swallow_s -= time.delta_secs();
    }
}
