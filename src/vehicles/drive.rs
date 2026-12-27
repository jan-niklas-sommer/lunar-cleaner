//! Fahren: gemeinsame Bodenbewegung, lokale Bedienung, Verfolgerkamera und
//! weiche Darstellung aller Fahrzeuge.
//!
//! Fahrzeugmodule spawnen nur ihr Modell. Die Wurzel trägt [`VehicleVisual`],
//! `AbsolutePosition`, `Transform` und `Visibility`; vorne ist -Z, oben +Y,
//! der Ursprung liegt unten am Fahrzeug. Lage und Entfernen übernimmt
//! [`place_visuals`].

pub use super::fleet::begin_vehicle_tick;
use super::{
    cockpit::{self, CockpitLens, CockpitSettings},
    fleet::{Driver, Fleet, Vehicle, VehicleKind, tangent},
    gearbox::RoadGearboxes,
};
use crate::{
    balancing::{Balancing, catalog},
    input::{
        CameraMode, HudLines, InputMode,
        gamepad::{ControlAction, ControllerFrame},
    },
    models::{
        registry::{ModelReady, anchor},
        transport::{VehicleArtSet, VehicleModel},
    },
    planet::{grid::PlanetGrid, ice::IceWorld, surface_query::outer_radius_world},
    session::{
        GameState, LocalPlayer, Outbox, Players, RoundSetup, SnapshotEpoch, TICK_HZ, types::*,
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{input::mouse::AccumulatedMouseMotion, math::DVec3, prelude::*};
use std::collections::BTreeMap;

// Fahrgefühl. Zeiten gelten für 0 bis Höchsttempo.
const ACCELERATE_S: f64 = 1.8;
const BRAKE_S: f64 = 0.7;
const COAST_S: f64 = 1.4;
const REVERSE_FACTOR: f64 = 0.4;
const TURN_RADIUS_M: f64 = 5.0;
const MAX_YAW_PER_S: f64 = 1.2;
/// Bei hohem Tempo wird die Kurve weiter.
const MAX_LATERAL_M_PER_S2: f64 = 20.0;
/// Schwebende Fahrzeuge drehen auch auf der Stelle.
const HOVER_YAW_PER_S: f64 = 0.8;

/// Gemeinsame Bodenbewegung: lenkt nach `vehicle.intent`, beschleunigt weich bis
/// `max_speed` und folgt der Kugel. `altitude_m` ist die Höhe über dem Boden.
/// Setzt `pos`, `forward` und `speed`; `last_pos` setzt `begin_vehicle_tick`.
/// Im Stand bleibt das Fahrzeug bitgenau unverändert.
pub fn drive_surface(
    vehicle: &mut Vehicle,
    radius_m: f64,
    max_speed: f64,
    altitude_m: f64,
    dt: f64,
) {
    let throttle = vehicle.intent.throttle as f64;
    let factor = if throttle < 0.0 { REVERSE_FACTOR } else { 1.0 };
    let target = throttle * factor * max_speed;
    let speed = vehicle.speed;
    let seconds = if throttle == 0.0 {
        COAST_S
    } else if speed * target < 0.0 || target.abs() < speed.abs() {
        BRAKE_S
    } else {
        ACCELERATE_S
    };
    let step = max_speed.max(speed.abs()) / seconds * dt;
    let mut speed = speed + (target - speed).clamp(-step, step);
    if target == 0.0 && speed.abs() < 1e-3 {
        speed = 0.0;
    }

    advance_surface(vehicle, radius_m, altitude_m, speed, speed * dt, dt);
}

/// Straßenfahrzeuge verwenden das echte Radmoment und die bereits integrierte
/// Strecke des Getriebes. Die Kugelkinematik bleibt exakt dieselbe, damit
/// Fahrer, Helfer und Auftauspur keine unterschiedlichen Wege erhalten.
pub fn drive_road(
    vehicle: &mut Vehicle,
    radius_m: f64,
    values: &Balancing,
    gearboxes: &mut RoadGearboxes,
    dt: f64,
) -> bool {
    drive_road_upgraded(vehicle,radius_m,values,gearboxes,None,dt).expect("validated legacy road settings")
}
pub(crate) fn drive_road_upgraded(vehicle:&mut Vehicle,radius_m:f64,values:&Balancing,gearboxes:&mut RoadGearboxes,parts:Option<&super::powertrain_parts::PowertrainState>,dt:f64)->Result<bool,String>{
    let (speed,distance,changed)=gearboxes.step_upgraded(vehicle,values,parts,dt)?;
    advance_surface(vehicle,radius_m,0.,speed,distance,dt);
    Ok(changed)
}

/// Pure low-speed road probe using the exact same turning geometry as the
/// drivetrain. No engine state, fuel, actor pose or ledger is modified by
/// this check; it distinguishes a blocked requested step from normal gear
/// selection/acceleration at rest.
pub(crate) fn probe_road_motion(vehicle: &Vehicle, radius_m: f64) -> Vehicle {
    let mut candidate = vehicle.clone();
    let speed = f64::from(vehicle.intent.throttle.signum());
    const PROBE_SECONDS: f64 = 0.25;
    advance_surface(
        &mut candidate,
        radius_m,
        0.0,
        speed,
        speed * PROBE_SECONDS,
        PROBE_SECONDS,
    );
    candidate
}

fn advance_surface(
    vehicle: &mut Vehicle,
    radius_m: f64,
    altitude_m: f64,
    speed: f64,
    distance_m: f64,
    dt: f64,
) {
    let effective_speed = if dt > 0.0 { distance_m / dt } else { 0.0 };
    let fast = effective_speed.abs();
    let mut yaw = (fast / TURN_RADIUS_M)
        .min(MAX_YAW_PER_S)
        .min(MAX_LATERAL_M_PER_S2 / fast.max(1e-6));
    if matches!(
        vehicle.kind,
        VehicleKind::Hovercraft | VehicleKind::Raumschiff
    ) {
        if fast < MAX_LATERAL_M_PER_S2 / HOVER_YAW_PER_S {
            yaw = yaw.max(HOVER_YAW_PER_S);
        }
    } else if effective_speed < 0.0 {
        // Räder: rückwärts schwenkt das Heck zur Lenkseite.
        yaw = -yaw;
    }
    let turn = vehicle.intent.steer as f64 * yaw * dt;

    let height = radius_m + altitude_m;
    vehicle.speed = speed;
    if distance_m == 0.0 && turn == 0.0 && (vehicle.pos.length() - height).abs() < 1e-6 {
        return;
    }

    let up = vehicle.pos.normalize();
    let forward = tangent(vehicle.forward, up);
    let (sin, cos) = turn.sin_cos();
    let forward = forward * cos + forward.cross(up) * sin;
    // Exakt auf dem Großkreis weiter, die Richtung wird parallel transportiert.
    let (sin, cos) = (distance_m / height).sin_cos();
    let new_up = (up * cos + forward * sin).normalize();
    vehicle.pos = new_up * height;
    vehicle.forward = tangent(forward * cos - up * sin, new_up);
}

// Weiche Darstellung zwischen den 30-Hz-Ständen.
const CATCH_UP_PER_S: f64 = 12.0;
/// So lange wird ohne neuen Stand in Fahrtrichtung weitergezeichnet.
const EXTRAPOLATE_S: f64 = 0.15;
const SNAP_M: f64 = 40.0;

/// Wurzel eines Fahrzeugmodells. Lage und Entfernen übernimmt [`place_visuals`].
#[derive(Component, Clone, Copy, Debug)]
pub struct VehicleVisual(pub VehicleId);

/// Dargestellte Lage eines Fahrzeugs.
#[derive(Clone, Copy, Debug)]
pub struct SmoothVehicle {
    pub pos: DVec3,
    pub forward: DVec3,
    contact_up: DVec3,
    seen: DVec3,
    age: f64,
}

impl SmoothVehicle {
    fn new(vehicle: &Vehicle) -> Self {
        Self {
            pos: vehicle.pos,
            forward: vehicle.forward,
            contact_up: vehicle.pos.normalize(),
            seen: vehicle.pos,
            age: 0.0,
        }
    }

    fn advance(&mut self, vehicle: &Vehicle, dt: f64) {
        self.age += dt;
        if self.seen != vehicle.pos {
            self.seen = vehicle.pos;
            self.age = 0.0;
        }
        let velocity = (vehicle.pos - vehicle.last_pos) * TICK_HZ;
        if self.age < EXTRAPOLATE_S {
            self.pos += velocity * dt;
        }
        let target = vehicle.pos + velocity * self.age.min(EXTRAPOLATE_S);
        if self.pos.distance(target) > SNAP_M {
            *self = Self::new(vehicle);
            return;
        }
        let blend = 1.0 - (-CATCH_UP_PER_S * dt).exp();
        self.pos = self.pos.lerp(target, blend);
        self.forward = turn_towards(self.forward, vehicle.forward, self.up(), blend);
        self.contact_up = self.up();
    }

    fn advance_volume(
        &mut self,
        vehicle: &Vehicle,
        contact: &super::terrain_contact::VolumeContact<'_>,
        dt: f64,
    ) {
        let blend = 1.0 - (-CATCH_UP_PER_S * dt).exp();
        if self.pos.distance(vehicle.pos) > SNAP_M {
            *self = Self::new(vehicle);
        } else {
            // No extrapolation across an unverified wall. Only smooth between
            // accepted poses; check the intervening display support again.
            self.pos = self.pos.lerp(vehicle.pos, blend);
            self.forward = turn_towards(self.forward, vehicle.forward, self.up(), blend);
        }
        self.seen = vehicle.pos;
        self.age = 0.;
        self.contact_up = self.up();
        if !vehicle.flying {
            let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
            let grounded = super::terrain_contact::work_ready(contact, vehicle);
            if let Some(frame) = super::terrain_contact::vehicle_support_frame(
                contact,
                spec,
                vehicle.kind,
                self.pos,
                self.forward,
                f64::from(vehicle.intent.steer),
            )
            .filter(|f| f.obstruction(spec).is_none())
            {
                self.contact_up = frame.normal;
                if grounded {
                    self.pos = self.pos.normalize() * (frame.radius_m + spec.abstand_m);
                }
            } else {
                self.pos = vehicle.pos;
                self.forward = vehicle.forward;
                self.contact_up = super::terrain_contact::vehicle_support_frame(
                    contact,
                    spec,
                    vehicle.kind,
                    vehicle.pos,
                    vehicle.forward,
                    f64::from(vehicle.intent.steer),
                )
                .map_or_else(|| self.up(), |f| f.normal);
            }
        }
    }

    pub fn up(&self) -> DVec3 {
        self.pos.normalize()
    }

    /// Vorwärts = -Z, oben = tatsächliche Aufstandsebene in Volumenwelten.
    pub fn rotation(&self) -> Quat {
        Transform::default()
            .looking_to(
                tangent(self.forward, self.contact_up).as_vec3(),
                self.contact_up.as_vec3(),
            )
            .rotation
    }
}

fn turn_towards(from: DVec3, to: DVec3, up: DVec3, blend: f64) -> DVec3 {
    let (from, to) = (tangent(from, up), tangent(to, up));
    let angle = from.cross(to).dot(up).atan2(from.dot(to)) * blend;
    let (sin, cos) = angle.sin_cos();
    from * cos + up.cross(from) * sin
}

/// Dargestellte Lage aller Fahrzeuge, einmal je Bild nachgeführt.
#[derive(Resource, Default)]
pub struct SmoothFleet(pub BTreeMap<VehicleId, SmoothVehicle>);

fn smooth_fleet(
    time: Res<Time>,
    fleet: Res<Fleet>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    home: Option<Res<crate::game::home_base::HomeBase>>,
    mut smooth: ResMut<SmoothFleet>,
) {
    let contact = grid
        .as_deref()
        .and_then(|grid| super::terrain_contact::VolumeContact::new(grid, ice.as_deref()));
    smooth.0.retain(|id, _| fleet.all.contains_key(id));
    for vehicle in fleet.all.values() {
        let shown = smooth
            .0
            .entry(vehicle.id)
            .or_insert_with(|| SmoothVehicle::new(vehicle));
        if let Some(contact) = &contact {
            if super::terrain_contact::near_paid_station(contact,home.as_deref(),vehicle){
                // Narrow paid bays: display the accepted authoritative root,
                // never interpolate through a post or snap down to underlying ice.
                *shown=SmoothVehicle::new(vehicle);
                if !vehicle.flying{
                    shown.contact_up=super::terrain_contact::station_vehicle_frame(contact,home.as_deref(),vehicle)
                        .map_or_else(||shown.up(),|f|f.normal);
                }
            }else{
                shown.advance_volume(vehicle, contact, time.delta_secs_f64());
            }
        } else {
            shown.advance(vehicle, time.delta_secs_f64());
        }
    }
}

pub fn place_visuals(
    mut commands: Commands,
    smooth: Res<SmoothFleet>,
    mut visuals: Query<
        (
            Entity,
            &VehicleVisual,
            &mut AbsolutePosition,
            &mut Transform,
        ),
        Without<MainCamera>,
    >,
) {
    for (entity, visual, mut position, mut transform) in &mut visuals {
        let Some(vehicle) = smooth.0.get(&visual.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        if position.0 != vehicle.pos {
            position.0 = vehicle.pos;
        }
        let rotation = vehicle.rotation();
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
    }
}

// Verfolgerkamera.
const LOOK_SENSITIVITY: f64 = 0.0025;
const START_PITCH: f64 = -0.3;
const PITCH_RANGE: (f64, f64) = (-1.4, 0.4);
const HEADING_PER_S: f64 = 4.0;
/// Ohne Mausbewegung schwenkt die Kamera während der Fahrt hinter das Fahrzeug.
const RECENTER_AFTER_S: f64 = 2.5;
const RECENTER_PER_S: f64 = 1.5;
const MIN_CAMERA_HEIGHT_M: f64 = 0.6;

/// Abstand und Höhe des Blickpunkts über dem Referenzpunkt.
fn camera_size(vehicle: &Vehicle, values: &Balancing) -> (f64, f64) {
    let (distance, height) = match vehicle.kind {
        VehicleKind::GKlasse => (9.0, 2.0),
        VehicleKind::Cessna => (14.0, 2.5),
        VehicleKind::Unimog => (12.0, 3.0),
        VehicleKind::Hovercraft => (16.0, 3.0),
        VehicleKind::Raumschiff => (28.0, 4.0),
    };
    (distance + 0.4 * vehicle.width_m(values), height)
}

/// Local cockpit request and presentation state. No network/save or movement state.
#[derive(Resource, Default)]
pub struct CockpitView {
    requested: bool,
    pub active: bool,
    confirmed_lens: Option<CockpitLens>,
    epoch: Option<u64>,
    vehicle: Option<VehicleId>,
    yaw: f64,
    pitch: f64,
}

impl CockpitView {
    fn clear_active(&mut self) {
        self.active = false;
        self.confirmed_lens = None;
    }
    /// Read-only current local camera witness for HUD; an old generation
    /// (even with the same vehicle ID) is not a confirmed cockpit.
    pub(crate) fn confirmed_for(&self, id: VehicleId, epoch: u64) -> bool {
        self.epoch == Some(epoch) && self.lens_for(id).is_some()
    }
    pub(crate) fn lens_for(&self, id: VehicleId) -> Option<CockpitLens> {
        if self.active && self.vehicle == Some(id) {
            self.confirmed_lens
        } else {
            None
        }
    }
}

/// Bedienung des eigenen Fahrzeugs.
#[derive(Resource, Default)]
struct LocalDrive {
    epoch: Option<u64>,
    vehicle: Option<VehicleId>,
    work: bool,
    fly: bool,
    heading: DVec3,
    yaw: f64,
    pitch: f64,
    distance: f64,
    mouse_idle_s: f64,
    last_exterior: Option<(DVec3, Quat)>,
}

const LINE_HINT: &str = "fahrzeug_1_hinweis";
const LINE_STATE: &str = "fahrzeug_2_zustand";
const LINE_DEVICE: &str = "fahrzeug_3_geraet";
const LINE_KEYS: &str = "fahrzeug_4_tasten";

/// After this set, local cockpit visibility reflects the actual camera.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DriveCameraSet;

pub struct DrivePlugin;

impl Plugin for DrivePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalDrive>()
            .init_resource::<SmoothFleet>()
            .init_resource::<CockpitView>()
            .init_resource::<CockpitSettings>()
            // F9/mouse-mode changes from the existing ControllerSet settle first.
            // Only the controller module writes the actual lens after camera pose.
            .configure_sets(
                Update,
                DriveCameraSet.after(crate::player::controller::ControllerSet),
            )
            .add_systems(
                Update,
                crate::player::camera_motion::apply_lens
                    .in_set(crate::player::camera_motion::CameraLensSet)
                    .after(DriveCameraSet)
                    .after(crate::player::controller::ControllerSet)
                    .before(crate::local_presentation::LocalPresentationSet::Feed)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                OnExit(GameState::Playing),
                crate::player::camera_motion::restore_exterior_near,
            )
            .add_systems(RoundSetup, reset_local)
            .add_systems(OnExit(GameState::Playing), reset_local)
            .add_systems(
                Update,
                (
                    follow_seat.before(crate::player::controller::ControllerSet),
                    toggle_cockpit,
                    enter_or_exit,
                    send_drive,
                    show_state,
                    smooth_fleet,
                    place_visuals,
                    chase_camera.after(VehicleArtSet).in_set(DriveCameraSet),
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset_local(
    mut drive: ResMut<LocalDrive>,
    mut cockpit: ResMut<CockpitView>,
    mut smooth: ResMut<SmoothFleet>,
    mut camera: ResMut<CameraMode>,
    mut lines: ResMut<HudLines>,
) {
    *drive = LocalDrive::default();
    *cockpit = CockpitView::default();
    smooth.0.clear();
    if matches!(*camera, CameraMode::Vehicle(_)) {
        *camera = CameraMode::Walk;
    }
    for key in [LINE_HINT, LINE_STATE, LINE_DEVICE, LINE_KEYS] {
        lines.clear(key);
    }
}

/// Gleicht Kamera und Umschalter mit dem vom Host vergebenen Sitz ab.
fn follow_seat(
    local: Res<LocalPlayer>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut drive: ResMut<LocalDrive>,
    mut camera: ResMut<CameraMode>,
) {
    let vehicle = players
        .get(local.0)
        .filter(|p| p.connected)
        .and_then(|p| p.vehicle)
        .and_then(|id| fleet.all.get(&id))
        .filter(|v| v.driver == Some(Driver::Player(local.0)));
    let id = vehicle.map(|v| v.id);
    let epoch = epoch.as_ref().map(|e| e.0);
    if drive.vehicle != id || drive.epoch != epoch {
        *drive = match vehicle {
            Some(v) => LocalDrive {
                epoch,
                vehicle: id,
                work: v.intent.work,
                fly: v.intent.fly,
                heading: v.forward,
                pitch: START_PITCH,
                distance: camera_size(v, &values).0,
                ..default()
            },
            None => LocalDrive { epoch, ..default() },
        };
    }
    // Der Freiflug bleibt, bis er selbst zurückschaltet.
    let wanted = match (id, *camera) {
        (_, CameraMode::Fly) => CameraMode::Fly,
        (Some(id), _) => CameraMode::Vehicle(id),
        (None, _) => CameraMode::Walk,
    };
    if *camera != wanted {
        *camera = wanted;
    }
}

fn toggle_cockpit(
    keys: Res<ButtonInput<KeyCode>>,
    (controller, local, epoch): (
        Option<Res<ControllerFrame>>,
        Option<Res<LocalPlayer>>,
        Option<Res<SnapshotEpoch>>,
    ),
    input: Res<InputMode>,
    mode: Res<CameraMode>,
    drive: Res<LocalDrive>,
    mut cockpit: ResMut<CockpitView>,
) {
    if cockpit.vehicle != drive.vehicle || cockpit.epoch != drive.epoch {
        *cockpit = CockpitView {
            epoch: drive.epoch,
            vehicle: drive.vehicle,
            pitch: -0.32,
            ..default()
        };
    }
    if !matches!(*mode, CameraMode::Vehicle(_)) {
        cockpit.clear_active();
        return;
    }
    let requested = controller.as_deref().is_some_and(|frame| {
        local
            .as_ref()
            .is_some_and(|p| frame.current_for(p.0, epoch.as_ref().map_or(0, |e| e.0)))
            && frame.seat == drive.vehicle
            && frame.pressed(ControlAction::CameraCycle)
    });
    if *input == InputMode::Play && (keys.just_pressed(KeyCode::KeyC) || requested) {
        cockpit.requested = !cockpit.requested;
        cockpit.clear_active();
        cockpit.yaw = 0.0;
        cockpit.pitch = -0.32;
    }
}

fn set_line(lines: &mut ResMut<HudLines>, key: &'static str, text: Option<String>) {
    if lines.0.get(key) != text.as_ref() {
        match text {
            Some(text) => lines.set(key, text),
            None => lines.clear(key),
        }
    }
}

fn enter_or_exit(
    keys: Res<ButtonInput<KeyCode>>,
    controller: Option<Res<ControllerFrame>>,
    epoch: Option<Res<SnapshotEpoch>>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    mut outbox: ResMut<Outbox>,
    mut lines: ResMut<HudLines>,
) {
    let active = *mode == InputMode::Play && *camera != CameraMode::Fly;
    let mut hint = None;
    let mut action = None;
    if let Some(player) = players.get(local.0).filter(|_| active) {
        if let Some(id) = player.vehicle {
            hint = Some(match fleet.all.get(&id) {
                Some(v) if v.flying && v.kind == VehicleKind::Raumschiff => {
                    "Zum Aussteigen in den Schwebemodus wechseln".into()
                }
                Some(v) if v.flying => "Zum Aussteigen landen".into(),
                _ => "E · Aussteigen".into(),
            });
            action = Some(ActionKind::ExitVehicle);
        } else {
            // Freie Fahrzeuge zuerst, dann das nächste.
            let nearest = fleet
                .all
                .values()
                .map(|v| (v, v.reach_m(player.pose.pos, grid.radius())))
                .filter(|(_, reach)| *reach <= values.bewegung.interaktion_m)
                .min_by(|(a, x), (b, y)| {
                    (a.driver.is_some().cmp(&b.driver.is_some())).then(x.total_cmp(y))
                });
            if let Some((vehicle, _)) = nearest {
                let name = catalog::display_name(vehicle.kind.key());
                hint = Some(match vehicle.driver {
                    None => {
                        action = Some(ActionKind::EnterVehicle(vehicle.id));
                        format!("E · Einsteigen: {name}")
                    }
                    Some(Driver::Helper) => format!("{name}: Ein Helfer fährt"),
                    Some(Driver::Player(_)) => format!("{name}: Fahrersitz besetzt"),
                });
            }
        }
    }
    let pad_request = controller.as_deref().is_some_and(|frame| {
        frame.current_for(local.0, epoch.as_ref().map_or(0, |e| e.0))
            && players
                .get(local.0)
                .is_some_and(|p| p.vehicle == frame.seat)
            && frame.pressed(ControlAction::Interact)
    });
    if (keys.just_pressed(KeyCode::KeyE) || pad_request)
        && let Some(action) = action
    {
        outbox.push(action);
    }
    set_line(&mut lines, LINE_HINT, hint);
}

/// Schickt die Fahreingaben jedes Bild. In Menüs rollt das Fahrzeug aus.
fn send_drive(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    prefs: Option<Res<crate::preferences::Preferences>>,
    (controller, local, epoch): (
        Option<Res<ControllerFrame>>,
        Option<Res<LocalPlayer>>,
        Option<Res<SnapshotEpoch>>,
    ),
    window: Query<&bevy::window::Window, With<bevy::window::PrimaryWindow>>,
    mut drive: ResMut<LocalDrive>,
    mut outbox: ResMut<Outbox>,
) {
    let Some(vehicle) = drive.vehicle.and_then(|id| fleet.all.get(&id)) else {
        return;
    };
    let mut intent = DriveIntent::default();
    if *mode == InputMode::Play
        && *camera != CameraMode::Fly
        && window.single().is_ok_and(|w| w.focused)
    {
        let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
        let pad = controller.as_deref().filter(|frame| {
            local
                .as_ref()
                .is_some_and(|p| frame.current_for(p.0, epoch.as_ref().map_or(0, |e| e.0)))
                && frame.vehicle_context(vehicle.id, vehicle.kind)
        });
        let layout = prefs
            .as_ref()
            .map_or(crate::preferences::WalkLayout::Wasd, |p| p.walk_layout);
        let keyboard = crate::input::movement_axes(&keys, layout);
        let axes = pad.map_or(keyboard, |p| p.choose_move(keyboard));
        intent.throttle = axes.y;
        intent.steer = axes.x;
        let climb = axis(KeyCode::KeyR, KeyCode::KeyF);
        intent.climb = if climb != 0.0 {
            climb
        } else {
            pad.map_or(0.0, |p| p.climb)
        };
        if (keys.just_pressed(KeyCode::Space)
            || pad.is_some_and(|p| p.pressed(ControlAction::VehicleWork)))
            && vehicle.width_m(&values) > 0.0
        {
            drive.work = !drive.work;
        }
        if (keys.just_pressed(KeyCode::KeyQ)
            || pad.is_some_and(|p| p.pressed(ControlAction::FlightToggle)))
            && vehicle.kind == VehicleKind::Raumschiff
        {
            drive.fly = !drive.fly;
        }
    }
    intent.work = drive.work;
    intent.fly = drive.fly;
    outbox.push(ActionKind::Drive(intent));
}

fn show_state(
    drive: Res<LocalDrive>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    research: Option<Res<crate::economy::research::ResearchState>>,
    powertrain:Option<Res<super::powertrain_parts::PowertrainState>>,
    mut lines: ResMut<HudLines>,
) {
    let Some(vehicle) = drive.vehicle.and_then(|id| fleet.all.get(&id)) else {
        for key in [LINE_STATE, LINE_DEVICE, LINE_KEYS] {
            set_line(&mut lines, key, None);
        }
        return;
    };
    let mut state = format!(
        "{} · {:.0} km/h",
        catalog::display_name(vehicle.kind.key()),
        vehicle.speed.abs() * 3.6
    );
    let capacity=vehicle.capacity_upgraded(&values,research.as_deref(),powertrain.as_deref()).unwrap_or(0.);
    if capacity > 0.0 {
        let store = if vehicle.settings(&values).tank_l.is_some() {
            "Tank"
        } else {
            "Akku"
        };
        let percent = (vehicle.energy / capacity * 100.0).clamp(0.0, 100.0);
        state += &format!(" · {store} {percent:.0} %");
    }
    match (vehicle.kind, vehicle.flying) {
        (VehicleKind::Raumschiff, true) => state += " · Flugmodus",
        (VehicleKind::Raumschiff, false) => state += " · Schwebemodus",
        (VehicleKind::Cessna, true) => state += " · In der Luft",
        (VehicleKind::Cessna, false) => state += " · Am Boden",
        _ => {}
    }
    set_line(&mut lines, LINE_STATE, Some(state));

    let width = vehicle.width_m(&values);
    let device = (width > 0.0).then(|| {
        let status = if vehicle.working {
            "an"
        } else if !vehicle.intent.work {
            "aus"
        } else if vehicle.energy <= 0.0 {
            "wartet auf Energie"
        } else {
            "bereit"
        };
        let width = format!("{width:.1}").replace('.', ",");
        format!("Auftaugerät {status} · Breite {width} m")
    });
    set_line(&mut lines, LINE_DEVICE, device);

    let hint = match vehicle.kind {
        VehicleKind::GKlasse => "WASD · Fahren",
        VehicleKind::Cessna => "WASD · Steuern   R/F · Steigen/Sinken",
        VehicleKind::Unimog | VehicleKind::Hovercraft => "WASD · Fahren   Leertaste · Auftaugerät",
        VehicleKind::Raumschiff => {
            "WASD · Steuern   Leertaste · Auftaugerät   Q · Flug-/Schwebemodus"
        }
    };
    set_line(&mut lines, LINE_KEYS, Some(format!("{hint}   C · Kamera")));
}

/// The visible GLB anchor may be inside the moving road cab or Cessna tilt
/// group. Compose its local transforms up to and including the visual slot,
/// not stale world-space GlobalTransform from the previous render frame.
fn cockpit_anchor(
    id: VehicleId,
    models: &Query<(Entity, &VehicleModel), With<ModelReady>>,
    children: &Query<&Children>,
    names: &Query<(&Name, &InheritedVisibility)>,
    transforms: &Query<(&Transform, Option<&ChildOf>, Option<&Visibility>), Without<MainCamera>>,
) -> Option<(Vec3, Quat)> {
    let mut slots = models.iter().filter(|(_, m)| m.0 == id);
    let (slot, _) = slots.next()?;
    if slots.next().is_some() {
        return None;
    }
    let compose = |mut node: Entity| {
        let mut point = Vec3::ZERO;
        let mut orientation = Quat::IDENTITY;
        for _ in 0..24 {
            let (t, parent, visible) = transforms.get(node).ok()?;
            // Local Visibility is checked too: hidden pending/replaced LOD can
            // retain last frame's inherited state until PostUpdate propagation.
            if visible == Some(&Visibility::Hidden)
                || !t.translation.is_finite()
                || !t.rotation.is_finite()
                || (t.rotation.length_squared() - 1.).abs() > 0.01
                || (t.scale - Vec3::ONE).abs().max_element() > 0.001
            {
                return None;
            }
            point = t.transform_point(point);
            orientation = t.rotation * orientation;
            if node == slot {
                return Some((point, orientation));
            }
            node = parent?.parent();
        }
        None
    };
    let mut anchors = children
        .iter_descendants(slot)
        .filter(|node| {
            names
                .get(*node)
                .is_ok_and(|(name, visible)| visible.get() && name.as_str() == anchor::CAMERA)
        })
        .filter_map(compose);
    let anchor = anchors.next()?;
    if anchors.next().is_some() {
        return None;
    }
    Some(anchor)
}

/// Use the widest currently known viewport (including a freshly resized
/// primary window) when sizing the entire clipping plane. Never accept a
/// malformed projection or let last frame's narrow aspect clip this frame.
fn cockpit_aspect(
    projection: &Projection,
    camera: Option<&Camera>,
    window: Option<&bevy::window::Window>,
) -> Option<f32> {
    let Projection::Perspective(lens) = projection else {
        return None;
    };
    let mut aspect = lens.aspect_ratio;
    if !aspect.is_finite() || aspect <= 0. {
        return None;
    }
    if let Some(size) = camera
        .and_then(Camera::physical_viewport_size)
        .filter(|s| s.y > 0)
    {
        aspect = aspect.max(size.x as f32 / size.y as f32);
    }
    if let Some(w) = window.filter(|w| w.physical_height() > 0) {
        aspect = aspect.max(w.physical_width() as f32 / w.physical_height() as f32);
    }
    Some(aspect)
}

/// Absolute, support-checked chase pose. Retain the latest exterior pose
/// while inside so a failed/removed LOD or missing surface cannot leave the
/// camera stranded at an interior position with exterior optics.
fn exterior_pose(
    shown: &SmoothVehicle,
    drive: &LocalDrive,
    height: f64,
    grid: &PlanetGrid,
    ice: Option<&IceWorld>,
) -> Option<(DVec3, Quat)> {
    let up = shown.up();
    let (sin, cos) = drive.yaw.sin_cos();
    let heading = drive.heading * cos + drive.heading.cross(up) * sin;
    let (sin, cos) = drive.pitch.sin_cos();
    let anchor = shown.pos + up * height;
    let mut eye = anchor - (heading * cos + up * sin) * drive.distance;
    let lowest = outer_radius_world(grid, ice, eye)? + MIN_CAMERA_HEIGHT_M;
    if eye.length() < lowest {
        eye = eye.normalize() * lowest;
    }
    let rotation = Transform::IDENTITY
        .looking_to((anchor - eye).as_vec3(), up.as_vec3())
        .rotation;
    (eye.is_finite() && rotation.is_finite()).then_some((eye, rotation))
}

fn chase_camera(
    (time, motion, controller, local, epoch): (
        Res<Time>,
        Res<AccumulatedMouseMotion>,
        Option<Res<ControllerFrame>>,
        Option<Res<LocalPlayer>>,
        Option<Res<SnapshotEpoch>>,
    ),
    input: Res<InputMode>,
    mode: Res<CameraMode>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    (grid, ice): (Res<PlanetGrid>, Option<Res<IceWorld>>),
    (players, prefs, settings): (
        Res<Players>,
        Option<Res<crate::preferences::Preferences>>,
        Option<Res<CockpitSettings>>,
    ),
    origin: Res<WorldOrigin>,
    smooth: Res<SmoothFleet>,
    mut drive: ResMut<LocalDrive>,
    mut cockpit: ResMut<CockpitView>,
    (models, children, names, transforms): (
        Query<(Entity, &VehicleModel), With<ModelReady>>,
        Query<&Children>,
        Query<(&Name, &InheritedVisibility)>,
        Query<(&Transform, Option<&ChildOf>, Option<&Visibility>), Without<MainCamera>>,
    ),
    (projection, window): (
        Query<(&Projection, Option<&Camera>), With<MainCamera>>,
        Query<&bevy::window::Window, With<bevy::window::PrimaryWindow>>,
    ),
    mut camera: Single<&mut Transform, With<MainCamera>>,
    mut written: Option<ResMut<crate::planet::strategy_camera_runtime::OrdinaryCameraWrite>>,
) {
    cockpit.clear_active();
    let CameraMode::Vehicle(id) = *mode else {
        return;
    };
    let (Some(vehicle), Some(shown)) = (fleet.all.get(&id), smooth.0.get(&id)) else {
        return;
    };
    let confirmed_driver = local.as_ref().is_some_and(|p| {
        vehicle.driver == Some(Driver::Player(p.0))
            && players
                .get(p.0)
                .is_some_and(|s| s.connected && s.vehicle == Some(id))
    });
    if !confirmed_driver {
        return;
    }
    let dt = time.delta_secs_f64();
    let blend = |rate: f64| 1.0 - (-rate * dt).exp();

    let up = shown.up();
    let (distance, height) = camera_size(vehicle, &values);
    // Keep the outside camera ready during cockpit travel. Returning to chase
    // uses this frame's vehicle direction, not the heading from before entering.
    drive.distance += (distance - drive.distance) * blend(HEADING_PER_S);
    drive.heading = turn_towards(drive.heading, shown.forward, up, blend(HEADING_PER_S));
    let pad = controller.as_deref().filter(|frame| {
        local
            .as_ref()
            .is_some_and(|p| frame.current_for(p.0, epoch.as_ref().map_or(0, |e| e.0)))
            && frame.vehicle_context(id, vehicle.kind)
    });
    // Same camera heading/pitch clamps and existing cursor/mode owner. Mouse
    // displacement wins; analog look is angular velocity, not fake events.
    let delta = if motion.delta != Vec2::ZERO {
        motion.delta
    } else {
        pad.map_or(Vec2::ZERO, |p| {
            p.look_pixels(time.delta_secs(), LOOK_SENSITIVITY)
        })
    }
    .as_dvec2();
    let defaults = CockpitSettings::default();
    let settings = settings.as_deref().unwrap_or(&defaults);
    let aspect = projection
        .single()
        .ok()
        .and_then(|(p, c)| cockpit_aspect(p, c, window.single().ok()));
    if cockpit.requested && cockpit.vehicle == Some(id) {
        let mut look = (cockpit.yaw, cockpit.pitch);
        if *input == InputMode::Play {
            // Analog look already includes its controller sensitivity. Apply
            // the persisted mouse sensitivity only for actual mouse events.
            let rate = if motion.delta != Vec2::ZERO {
                LOOK_SENSITIVITY * f64::from(prefs.as_ref().map_or(1., |p| p.mouse_sensitivity))
            } else {
                LOOK_SENSITIVITY
            };
            look = cockpit::adjust_look(
                vehicle.kind,
                settings,
                cockpit.yaw,
                cockpit.pitch,
                delta,
                rate,
            );
        }
        if let Some((point, orientation)) =
            cockpit_anchor(id, &models, &children, &names, &transforms)
            && let Some(pose) =
                cockpit::resolved_pose(vehicle.kind, point, orientation, look.0, look.1, settings)
            && let Some(lens) = aspect.and_then(|a| {
                cockpit::lens(
                    vehicle.kind,
                    settings.requested_fov_deg(vehicle.kind, prefs.as_ref().map_or(60., |p| p.fov)),
                    a,
                    pose.trim_m,
                )
            })
        {
            if let Some(exterior) = exterior_pose(shown, &drive, height, &grid, ice.as_deref()) {
                drive.last_exterior = Some(exterior);
            }
            // No safe confirmed exit camera yet: stay outside until support
            // is available, even if the authored cockpit itself is valid.
            if drive.last_exterior.is_some() {
                camera.translation =
                    (shown.pos - origin.0).as_vec3() + shown.rotation() * pose.body_position;
                camera.rotation = shown.rotation() * pose.body_rotation;
                (cockpit.yaw, cockpit.pitch) = look;
                cockpit.confirmed_lens = Some(lens);
                cockpit.active = true;
                if let Some(s) = written.as_mut() { s.mark(CameraMode::Vehicle(id)); }
                return;
            }
        }
    }
    // Until the real scene is ready the chase camera remains usable (no inside
    // opaque blockout, no camera jump when the asset fails to load).
    if *input == InputMode::Play && delta != bevy::math::DVec2::ZERO {
        drive.yaw = (drive.yaw + delta.x * LOOK_SENSITIVITY + std::f64::consts::PI)
            .rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        drive.pitch =
            (drive.pitch - delta.y * LOOK_SENSITIVITY).clamp(PITCH_RANGE.0, PITCH_RANGE.1);
        drive.mouse_idle_s = 0.0;
    } else {
        drive.mouse_idle_s += dt;
        if drive.mouse_idle_s > RECENTER_AFTER_S && vehicle.speed.abs() > 1.0 {
            drive.yaw *= 1.0 - blend(RECENTER_PER_S);
        }
    }

    if let Some(exterior) = exterior_pose(shown, &drive, height, &grid, ice.as_deref()) {
        drive.last_exterior = Some(exterior);
    }
    if let Some((eye, rotation)) = drive.last_exterior {
        camera.translation = (eye - origin.0).as_vec3();
        camera.rotation = rotation;
        if let Some(s) = written.as_mut() { s.mark(CameraMode::Vehicle(id)); }
    }
}

#[cfg(test)]
mod controller_vehicle_producer_tests {
    use super::*;
    use crate::{
        input::gamepad::{PadControl, producer_fixture as f},
        session::Role,
    };
    use bevy::{ecs::system::RunSystemOnce, input::gamepad::GamepadAxis};
    #[test]
    fn e121_actual_vehicle_intents_and_stale_seat_reject_duplicate_controls() {
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Hovercraft,
            VehicleKind::Cessna,
            VehicleKind::Raumschiff,
        ] {
            let mut a = f::app(Role::Guest);
            let id = VehicleId(2);
            f::vehicle(&mut a, id, kind, true);
            a.world_mut().init_resource::<LocalDrive>();
            a.world_mut().run_system_once(follow_seat).unwrap();
            let pad = f::connect(&mut a);
            f::axis(&mut a, pad, GamepadAxis::LeftStickY, 1.0);
            f::button(&mut a, pad, PadControl::Rt, 1.0);
            // Both native edges in one frame; retain exact local action family.
            use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
            for control in [PadControl::South, PadControl::North] {
                a.world_mut().write_message(RawGamepadEvent::Button(
                    RawGamepadButtonChangedEvent::new(pad, control.button(), 1.0),
                ));
            }
            a.update();
            // The identical existing keyboard action in the same frame is an OR,
            // not two toggles; do not press a keyboard action for irrelevant kinds.
            {
                let mut k = a.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                if kind.is_worker() {
                    k.press(KeyCode::Space);
                }
                if kind == VehicleKind::Raumschiff {
                    k.press(KeyCode::KeyQ);
                }
            }
            a.world_mut().run_system_once(send_drive).unwrap();
            let actions = f::actions(&mut a);
            let [ActionKind::Drive(intent)] = actions.as_slice() else {
                panic!("one real drive intent, got {actions:?}")
            };
            assert!(intent.throttle > 0.8);
            assert_eq!(intent.work, kind.is_worker());
            assert_eq!(intent.fly, kind == VehicleKind::Raumschiff);
            assert_eq!(
                intent.climb,
                if matches!(kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
                    1.0
                } else {
                    0.0
                }
            );
            a.update();
            a.world_mut().run_system_once(send_drive).unwrap();
            let actions = f::actions(&mut a);
            let [ActionKind::Drive(next)] = actions.as_slice() else {
                panic!("one drive intent")
            };
            assert_eq!(next.work, intent.work);
            assert_eq!(next.fly, intent.fly);
            // Same vehicle *kind* changed after the PreUpdate frame was sampled:
            // a real host snapshot seat can not inherit the previous pad frame.
            f::vehicle(&mut a, VehicleId(3), kind, true);
            a.world_mut().run_system_once(follow_seat).unwrap();
            a.world_mut().run_system_once(send_drive).unwrap();
            let actions = f::actions(&mut a);
            let [ActionKind::Drive(neutral)] = actions.as_slice() else {
                panic!("neutral drive intent")
            };
            assert_eq!(*neutral, DriveIntent::default());
        }
    }

    #[test]
    fn e121_existing_chase_camera_accepts_real_right_stick_and_camera_toggle() {
        let mut a = f::app(Role::Guest);
        let id = VehicleId(19);
        f::vehicle(&mut a, id, VehicleKind::GKlasse, true);
        a.world_mut().init_resource::<LocalDrive>();
        a.world_mut().init_resource::<CockpitView>();
        a.world_mut().init_resource::<SmoothFleet>();
        a.world_mut()
            .insert_resource(PlanetGrid::new(300.0, 1000.0));
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.05));
        a.world_mut().insert_resource(time);
        a.world_mut().run_system_once(follow_seat).unwrap();
        // Existing SmoothFleet seeded from actual vehicle (no mesh required for chase).
        let vehicle = a.world().resource::<Fleet>().all[&id].clone();
        a.world_mut()
            .resource_mut::<SmoothFleet>()
            .0
            .insert(id, SmoothVehicle::new(&vehicle));
        let pad = f::connect(&mut a);
        f::axis(&mut a, pad, GamepadAxis::RightStickX, 1.0);
        a.world_mut().run_system_once(chase_camera).unwrap();
        assert!(a.world().resource::<LocalDrive>().yaw.abs() > 0.05);
        f::button(&mut a, pad, PadControl::Rs, 1.0);
        a.world_mut().run_system_once(toggle_cockpit).unwrap();
        assert!(a.world().resource::<CockpitView>().requested);
        a.update();
        a.world_mut().run_system_once(toggle_cockpit).unwrap();
        assert!(
            a.world().resource::<CockpitView>().requested,
            "held input must not toggle twice"
        );
        assert!(f::actions(&mut a).is_empty());
    }

    #[test]
    fn e134_live_anchor_lens_all_five_and_missing_hidden_duplicate_fallback() {
        use crate::player::camera_motion::{self, CameraMotion};
        for kind in cockpit::ALL_COCKPITS {
            let mut a = f::app(Role::Host);
            let id = VehicleId(31);
            f::vehicle(&mut a, id, kind, true);
            let w = a.world_mut();
            w.init_resource::<LocalDrive>();
            w.init_resource::<CockpitView>();
            w.init_resource::<SmoothFleet>();
            w.init_resource::<CockpitSettings>();
            w.init_resource::<CameraMotion>();
            w.insert_resource(PlanetGrid::new(300., 1000.));
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f32(0.05));
            w.insert_resource(time);
            let camera = w
                .query_filtered::<Entity, With<MainCamera>>()
                .single(w)
                .unwrap();
            w.entity_mut(camera)
                .insert(Projection::Perspective(PerspectiveProjection {
                    aspect_ratio: 32. / 9.,
                    ..default()
                }));
            w.run_system_once(follow_seat).unwrap();
            let v = w.resource::<Fleet>().all[&id].clone();
            w.resource_mut::<SmoothFleet>()
                .0
                .insert(id, SmoothVehicle::new(&v));
            let q = if kind == VehicleKind::Cessna {
                Quat::from_rotation_x(0.2) * Quat::from_rotation_z(-0.45)
            } else {
                Quat::IDENTITY
            };
            let root = w
                .spawn((
                    VehicleModel(id),
                    ModelReady,
                    Transform::from_rotation(q),
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                ))
                .id();
            let point = cockpit::spec(kind).camera_m;
            let anchor = w
                .spawn((
                    Name::new(anchor::CAMERA),
                    Transform::from_translation(point),
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                    ChildOf(root),
                ))
                .id();
            let trim = Vec3::new(0.01, 0.01, 0.01);
            w.resource_mut::<CockpitSettings>().set_trim_m(kind, trim);
            w.resource_mut::<CockpitSettings>()
                .set_fov_deg(kind, Some(105.));
            {
                let mut c = w.resource_mut::<CockpitView>();
                c.vehicle = Some(id);
                c.requested = true;
                c.pitch = -0.32;
            }
            w.run_system_once(chase_camera).unwrap();
            w.run_system_once(camera_motion::apply_lens).unwrap();
            let c = w.resource::<CockpitView>();
            assert!(c.active, "{kind:?}");
            let lens = c.lens_for(id).unwrap();
            assert!(
                lens.near_corner_radius_m + trim.length() + 0.030
                    <= cockpit::spec(kind).clearance_m + 1e-5
            );
            let shown = w.resource::<SmoothFleet>().0[&id];
            let actual = w.get::<Transform>(camera).unwrap().translation;
            let expected = shown.pos.as_vec3() + shown.rotation() * q * (point + trim);
            assert!(actual.distance(expected) < 1e-4);
            if let Projection::Perspective(l) = w.get::<Projection>(camera).unwrap() {
                assert_eq!(l.near, lens.near_m);
                assert_eq!(l.fov, lens.fov_rad);
            } else {
                panic!("Perspective")
            }
            let duplicate = w
                .spawn((
                    Name::new(anchor::CAMERA),
                    Transform::from_translation(point),
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                    ChildOf(root),
                ))
                .id();
            w.run_system_once(chase_camera).unwrap();
            w.run_system_once(camera_motion::apply_lens).unwrap();
            assert!(!w.resource::<CockpitView>().active);
            if let Projection::Perspective(l) = w.get::<Projection>(camera).unwrap() {
                assert_eq!(l.near, cockpit::CHASE_NEAR_M);
            }
            w.entity_mut(duplicate).insert(Visibility::Hidden);
            w.run_system_once(chase_camera).unwrap();
            assert!(
                w.resource::<CockpitView>().active,
                "hidden duplicate must not block visible LOD"
            );
            w.get_mut::<Transform>(anchor).unwrap().translation += Vec3::X * 0.2;
            w.run_system_once(chase_camera).unwrap();
            assert!(!w.resource::<CockpitView>().active);
            w.get_mut::<Transform>(anchor).unwrap().translation = point;
            w.run_system_once(chase_camera).unwrap();
            assert!(w.resource::<CockpitView>().active);
            w.insert_resource(CameraMode::Fly);
            w.run_system_once(chase_camera).unwrap();
            w.run_system_once(camera_motion::apply_lens).unwrap();
            assert!(!w.resource::<CockpitView>().active);
            if let Projection::Perspective(l) = w.get::<Projection>(camera).unwrap() {
                assert_eq!(l.near, cockpit::CHASE_NEAR_M);
            }
            // Explicit existing photo ownership retains its chosen lens.
            w.insert_resource(InputMode::Photo);
            if let Projection::Perspective(l) = &mut *w.get_mut::<Projection>(camera).unwrap() {
                l.fov = 1.1;
                l.near = 0.12;
            }
            w.run_system_once(camera_motion::apply_lens).unwrap();
            if let Projection::Perspective(l) = w.get::<Projection>(camera).unwrap() {
                assert_eq!(l.fov, 1.1);
                assert_eq!(l.near, 0.12);
            }
        }
    }

    #[test]
    fn e121_existing_interaction_producer_combines_controller_and_keyboard_once() {
        let mut a = f::app(Role::Guest);
        let id = VehicleId(2);
        f::vehicle(&mut a, id, VehicleKind::GKlasse, false);
        a.world_mut()
            .insert_resource(PlanetGrid::new(300.0, 1000.0));
        let pad = f::connect(&mut a);
        f::button(&mut a, pad, PadControl::West, 1.0);
        a.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        a.world_mut().run_system_once(enter_or_exit).unwrap();
        assert_eq!(f::actions(&mut a), vec![ActionKind::EnterVehicle(id)]);
        f::vehicle(&mut a, id, VehicleKind::GKlasse, true);
        a.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyE);
        a.update(); // held West cannot issue exit immediately across the seat switch.
        a.world_mut().run_system_once(enter_or_exit).unwrap();
        assert!(f::actions(&mut a).is_empty());
        f::button(&mut a, pad, PadControl::West, 0.0);
        a.update();
        f::button(&mut a, pad, PadControl::West, 1.0);
        a.world_mut().run_system_once(enter_or_exit).unwrap();
        assert_eq!(f::actions(&mut a), vec![ActionKind::ExitVehicle]);
    }
}
