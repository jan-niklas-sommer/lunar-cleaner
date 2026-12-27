//! E155: opt-in native menu-to-gate acceptance fixture; not a gameplay feature.
//! Never run against a live player profile; see the isolated profile guard below.
use super::{Capture, FirstMinuteReview, FirstMinuteScene};
use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    models::{registry::ModelReady, transport::VehicleModel},
    planet::grid::PlanetGrid,
    session::{GameState, LocalPlayer, Outbox, PlayerState, Players, Role, types::*},
    shop::{Inventory, PurchaseFeedback, PurchaseKind},
    vehicles::fleet::{Driver, Fleet, VehicleKind, tangent},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    input::{ButtonState, keyboard::Key, mouse::MouseMotion},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use std::{path::Path, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    WaitTool,
    Closing,
    Walk,
    FaceGate,
    ReadyBuy,
    BuySent,
    EnterSent,
    Drive,
    Done,
    Failed,
}

pub(super) struct GateRoute {
    phase: Phase,
    opened: Option<Instant>,
    last_aim: Option<Instant>,
    walking: bool,
    tool_receipt: Option<u32>,
    vehicle_receipt: Option<u32>,
    vehicle: Option<VehicleId>,
    drive_start: Option<DVec3>,
    drive_ready: Option<Instant>,
    last_log: Option<Instant>,
    moved_m: f64,
    speed_mps: f64,
}
impl GateRoute {
    fn new() -> Self {
        Self {
            phase: Phase::WaitTool,
            opened: None,
            last_aim: None,
            walking: false,
            tool_receipt: None,
            vehicle_receipt: None,
            vehicle: None,
            drive_start: None,
            drive_ready: None,
            last_log: None,
            moved_m: 0.0,
            speed_mps: 0.0,
        }
    }
    pub(super) fn done(&self) -> bool {
        self.phase == Phase::Done
    }
    pub(super) fn terminal(&self) -> bool {
        matches!(self.phase, Phase::Done | Phase::Failed)
    }
    pub(super) fn driving(&self) -> bool {
        self.phase == Phase::Drive
    }
    pub(super) fn report(&self) {
        info!(
            "REVIEW E155 route: tool_receipt={:?} vehicle_receipt={:?} vehicle={:?} distance_m={:.3} speed_m_s={:.3} complete={}",
            self.tool_receipt,
            self.vehicle_receipt,
            self.vehicle,
            self.moved_m,
            self.speed_mps,
            self.done()
        );
    }
    fn fail(&mut self, detail: &str) {
        warn!("REVIEW E155 route failed: {detail}");
        self.phase = Phase::Failed;
    }
}

/// Separate test-only opt-in flag and proof-directory/profile identity guard.
/// Never invent a gameplay wallet in a pre-existing, nonisolated profile.
pub(super) fn make(case: &str, capture: &Path) -> Option<GateRoute> {
    if case != "first-minute" || std::env::var("EISPLANET_REVIEW_E155_GATE").as_deref() != Ok("1") {
        return None;
    }
    let mut r = GateRoute::new();
    let guarded = (|| {
        let parent = capture.parent()?.canonicalize().ok()?;
        let profile = parent.join("userdata").canonicalize().ok()?;
        let local = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)?
            .canonicalize()
            .ok()?;
        let xdg = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)?
            .canonicalize()
            .ok()?;
        let tag = std::fs::read_to_string(profile.join("E155-ISOLATED-REVIEW")).ok()?;
        Some(local == profile && xdg == profile && tag.trim() == "E155 native isolated route")
    })() == Some(true);
    if !guarded {
        r.fail("fresh isolated proof profile marker/path missing; no budget, no route");
    }
    // This is the ordinary/default (legacy) first-round proof. Experimental
    // volume route owns different support surfaces and is intentionally not
    // mislabelled as identical to the pre-graphics baseline.
    if crate::session::volume_requested() {
        r.fail("explicit experimental volume mode needs its own route proof");
    }
    if std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--load-save" | "--save-and-exit" | "--host" | "--join"
        )
    }) {
        r.fail("must start a fresh local round from the native menu");
    }
    Some(r)
}

fn stage_target(base: &HomeBase) -> DVec3 {
    base.point(DVec3::new(0.0, 0.0, base.ramp_front_z() - 14.0))
        .normalize()
        * base.radius_m
}
fn gate_target(base: &HomeBase) -> DVec3 {
    base.point(DVec3::new(
        0.0,
        base.spec.deck_height_m + 1.6,
        -base.deck_half_length(),
    ))
}
fn angle(a: DVec3, b: DVec3, up: DVec3) -> f64 {
    a.cross(b).dot(up).atan2(a.dot(b))
}
fn correction(actor: &PlayerState, target: DVec3) -> (f64, f64) {
    let up = actor.pose.pos.normalize();
    let heading = tangent(actor.pose.look, up);
    let desired = tangent(target - actor.pose.pos, up);
    let yaw = angle(heading, desired, up);
    let pitch = actor.pose.look.normalize().dot(up).clamp(-1.0, 1.0).asin();
    (yaw, pitch)
}
/// Start on full native W and coast from walking speed. Hysteresis avoids
/// treating key repeat events as an analogue accelerator.
fn native_pedal(held: bool, speed_mps: f64) -> bool {
    if held {
        speed_mps < 2.35
    } else {
        speed_mps < 1.45
    }
}

fn toggle_walk(r: &mut GateRoute, w: bool, key: &mut impl FnMut(KeyCode, Key, ButtonState)) {
    if w != r.walking {
        key(
            KeyCode::KeyW,
            Key::Character("w".into()),
            if w {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
        );
        r.walking = w;
    }
}

/// Appends actual native key/mouse messages only after the existing first-tool
/// purchase completed. The old first-minute route handles all earning and shop.
pub(super) fn input(
    r: &mut GateRoute,
    bought_at: Instant,
    scene: &FirstMinuteScene,
    mode: InputMode,
    key: &mut impl FnMut(KeyCode, Key, ButtonState),
    motion: &mut MessageWriter<MouseMotion>,
) {
    if r.terminal() {
        toggle_walk(r, false, key);
        return;
    }
    let focused = scene.window_state.single().is_ok_and(|(w, _)| w.focused);
    if r.phase == Phase::WaitTool {
        if bought_at.elapsed().as_secs_f64() < 0.85 || !focused {
            return;
        }
        key(KeyCode::Enter, Key::Enter, ButtonState::Released);
        if mode == InputMode::Shop {
            key(
                KeyCode::KeyB,
                Key::Character("b".into()),
                ButtonState::Pressed,
            );
        }
        r.phase = Phase::Closing;
        r.opened = Some(Instant::now());
        return;
    }
    if r.phase == Phase::Closing {
        key(
            KeyCode::KeyB,
            Key::Character("b".into()),
            ButtonState::Released,
        );
        if mode == InputMode::Play && r.opened.is_some_and(|t| t.elapsed().as_secs_f64() > 0.40) {
            r.phase = Phase::Walk;
        } else if focused
            && mode == InputMode::Shop
            && r.opened.is_some_and(|t| t.elapsed().as_secs_f64() > 0.60)
        {
            // Focus may have been lost at the prior press; retry a real key only after release.
            if !scene.keyboard.pressed(KeyCode::KeyB) {
                key(
                    KeyCode::KeyB,
                    Key::Character("b".into()),
                    ButtonState::Pressed,
                );
                r.opened = Some(Instant::now());
            }
        }
        return;
    }
    if !matches!(r.phase, Phase::Walk | Phase::FaceGate | Phase::Drive) {
        return;
    }
    let native_play = mode == InputMode::Play
        && scene
            .window_state
            .single()
            .is_ok_and(|(w, c)| w.focused && c.grab_mode != CursorGrabMode::None);
    if !native_play {
        toggle_walk(r, false, key);
        return;
    }
    // The existing controller clears held keys on focus loss. Re-arm only
    // when the actual focused and grabbed window is back, never fake focus.
    if r.walking && !scene.keyboard.pressed(KeyCode::KeyW) {
        r.walking = false;
    }
    if r.phase == Phase::Drive {
        // Use the ordinary binding, not simultaneous Outbox drive messages.
        // Partial throttle from rest can stay below the gearbox stop threshold.
        let pedal = native_pedal(r.walking, r.speed_mps);
        toggle_walk(r, pedal, key);
        return;
    }
    let Some(actor) = scene.players.get(scene.local.0) else {
        return;
    };
    if !actor.connected || !actor.motion.grounded {
        toggle_walk(r, false, key);
        return;
    }
    let stage = stage_target(&scene.base);
    let distance = actor.pose.pos.distance(stage);
    if r.phase == Phase::FaceGate && distance > 1.10 {
        r.phase = Phase::Walk;
        toggle_walk(r, false, key);
        return;
    }
    if r.phase == Phase::Walk && distance < 0.7 {
        toggle_walk(r, false, key);
        if actor.motion.velocity.length() < 0.08 {
            r.phase = Phase::FaceGate;
        }
        return;
    }
    let target = if r.phase == Phase::Walk {
        stage
    } else {
        gate_target(&scene.base)
    };
    let (yaw, pitch) = correction(actor, target);
    let gain = crate::player::controller::SENSITIVITY * scene.prefs.mouse_sensitivity as f64;
    let desired_pitch = (-8.0_f64).to_radians();
    if r.last_aim.is_none_or(|t| t.elapsed().as_secs_f64() > 0.18) && gain > 0.0 {
        // Bounded mouse corrections while authoritative input catches up.
        motion.write(MouseMotion {
            delta: Vec2::new(
                (-yaw.clamp(-1.1, 1.1) / gain) as f32,
                ((pitch - desired_pitch).clamp(-0.75, 0.75) / gain) as f32,
            ),
        });
        r.last_aim = Some(Instant::now());
    }
    let walk = r.phase == Phase::Walk && yaw.abs() < 0.10 && distance > 0.7;
    toggle_walk(r, walk, key);
    if r.phase == Phase::FaceGate
        && yaw.abs() < 0.06
        && (pitch - desired_pitch).abs() < 0.06
        && actor.motion.velocity.length() < 0.08
        && (actor.pose.pos.length() - scene.base.radius_m).abs() < 0.15
        && distance < 1.10
    {
        r.phase = Phase::ReadyBuy;
        info!(
            "REVIEW E155 gate approach reached via actual walking, local={:?}",
            scene.base.local(actor.pose.pos)
        );
    }
}

/// Only E155 PostUpdate. No player pose, vehicle pose, camera or inventory
/// writes. The one explicit test-budget top-up comes after actual receipt.
pub(super) fn fixture(world: &mut World, r: &mut GateRoute, first_ready: bool) {
    if !first_ready
        || r.terminal()
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let Some(actor) = world.resource::<Players>().get(id) else {
        return;
    };
    let (pos, look, grounded, seat) = (
        actor.pose.pos,
        actor.pose.look,
        actor.motion.grounded,
        actor.vehicle,
    );
    let base = world.resource::<HomeBase>().clone();
    let radius = world.resource::<PlanetGrid>().radius();
    let item = ItemKey {
        category: Category::Fahrzeug,
        key: "g_klasse".into(),
    };
    let first_item = ItemKey {
        category: Category::Werkzeug,
        key: "feuerstock".into(),
    };
    let receipt = world.resource::<PurchaseFeedback>().0.get(&id).cloned();
    let actual_play = *world.resource::<InputMode>() == InputMode::Play
        && world
            .query_filtered::<(&Window, &CursorOptions), With<PrimaryWindow>>()
            .single(world)
            .is_ok_and(|(w, c)| w.focused && c.grab_mode != CursorGrabMode::None);
    if !actual_play
        && matches!(
            r.phase,
            Phase::ReadyBuy | Phase::BuySent | Phase::EnterSent | Phase::Drive
        )
    {
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::Drive(DriveIntent::default()));
        return;
    }
    if r.last_log.is_none_or(|t| t.elapsed().as_secs_f64() > 1.0) {
        info!(
            "REVIEW E155 route-state phase={:?} player_local={:?} speed_mps={:.3} grounded={grounded} seed={}",
            r.phase,
            base.local(pos),
            r.speed_mps,
            world.resource::<crate::session::RoundInfo>().seed
        );
        r.last_log = Some(Instant::now());
    }
    match r.phase {
        Phase::ReadyBuy => {
            let Some(receipt) =
                receipt.filter(|v| v.kind == PurchaseKind::Buy(first_item) && v.reason.is_none())
            else {
                r.fail("first native tool receipt absent");
                return;
            };
            if !world.resource::<Inventory>().tools.contains("feuerstock")
                || world.resource::<Ledger>().earned + 1e-8
                    < world.resource::<Balancing>().werkzeuge["feuerstock"].preis
                || !grounded
                || seat.is_some()
                || !base.enabled
                || base.reserves_surface(pos, 6.0)
            {
                r.fail("real first purchase / clear approach guard rejected");
                return;
            }
            let up = pos.normalize();
            let heading = tangent(look, up);
            let at = crate::tools::use_tool::travel(up, -heading, 3.8, radius) * radius;
            if base.reserves_surface(at, VehicleKind::GKlasse.hull_radius_m() + 1.0) {
                r.fail("wanted parking footprint on base");
                return;
            }
            let price = catalog::price(world.resource::<Balancing>(), &item).unwrap_or(f64::NAN);
            if !price.is_finite() || price <= 0.0 {
                r.fail("invalid live vehicle price");
                return;
            }
            r.tool_receipt = Some(receipt.seq);
            if !world.resource::<Fleet>().all.is_empty() {
                r.fail("fixture already has a vehicle");
                return;
            }
            let cash = world.resource::<Ledger>().money;
            world.resource_mut::<Ledger>().money = cash.max(price);
            info!(
                "REVIEW E155 genuine first tool receipt={} earned={:.5}; explicitly isolated test-budget top-up={:.5} for live vehicle price={price:.2}",
                receipt.seq,
                world.resource::<Ledger>().earned,
                (price - cash).max(0.0)
            );
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::Buy { item, at });
            r.phase = Phase::BuySent;
        }
        Phase::BuySent => {
            let Some(receipt) = receipt
                .filter(|v| Some(v.seq) != r.tool_receipt && v.kind == PurchaseKind::Buy(item))
            else {
                return;
            };
            if receipt.reason.is_some() {
                r.fail("authoritative vehicle Buy denied");
                return;
            }
            let Some(v) = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| v.kind == VehicleKind::GKlasse)
            else {
                return;
            };
            if !grounded
                || v.driver.is_some()
                || v.reach_m(pos, radius) > world.resource::<Balancing>().bewegung.interaktion_m
                || v.flying
                || base.reserves_surface(v.pos, VehicleKind::GKlasse.hull_radius_m() + 1.0)
            {
                r.fail("actual legal parked position / reach guard denied entry");
                return;
            }
            r.vehicle_receipt = Some(receipt.seq);
            r.vehicle = Some(v.id);
            r.drive_start = Some(v.pos);
            info!(
                "REVIEW E155 authoritative car purchase seq={} id={:?} local={:?} reach_m={:.3}",
                receipt.seq,
                v.id,
                base.local(v.pos),
                v.reach_m(pos, radius)
            );
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::EnterVehicle(r.vehicle.unwrap()));
            r.phase = Phase::EnterSent;
        }
        Phase::EnterSent | Phase::Drive => {
            let Some(vid) = r.vehicle else {
                return;
            };
            let Some(v) = world.resource::<Fleet>().all.get(&vid).cloned() else {
                r.fail("purchased car missing");
                return;
            };
            if seat != Some(vid) || v.driver != Some(Driver::Player(id)) {
                return;
            }
            // Confirm actual imported vehicle, native chase and uploaded fine
            // terrain under both wheels and camera. Keep the driver still
            // until those are stable; don't count a fallback or empty sky.
            let camera_mode = *world.resource::<CameraMode>();
            let origin = world.resource::<WorldOrigin>().0;
            let cam = world
                .query_filtered::<(&Transform, &Camera), With<MainCamera>>()
                .single(world)
                .ok()
                .map(|(tf, cam)| {
                    let gate = gate_target(&base);
                    let world_cam = origin + tf.translation.as_dvec3();
                    let global = GlobalTransform::from(*tf);
                    let gate_z = -base.deck_half_length();
                    let half = base.spec.ramp_width_m * 0.5;
                    let points = [
                        gate,
                        base.point(DVec3::new(
                            -half,
                            base.spec.deck_height_m + base.spec.hangar_clear_height_m,
                            gate_z,
                        )),
                        base.point(DVec3::new(
                            half,
                            base.spec.deck_height_m + base.spec.hangar_clear_height_m,
                            gate_z,
                        )),
                    ];
                    let visible = cam.logical_viewport_size().is_some_and(|size| {
                        points.iter().all(|p| {
                            cam.world_to_viewport(&global, (*p - origin).as_vec3())
                                .ok()
                                .is_some_and(|screen| {
                                    screen.x > size.x * 0.06
                                        && screen.x < size.x * 0.94
                                        && screen.y > size.y * 0.04
                                        && screen.y < size.y * 0.92
                                })
                        })
                    });
                    (world_cam, visible)
                });
            let Some((eye, gate_visible)) = cam else {
                return;
            };
            let grid = world.resource::<PlanetGrid>();
            let ground = [
                grid.hex_at(v.pos),
                grid.hex_at(eye),
                grid.hex_at(gate_target(&base)),
            ]
            .into_iter()
            .all(|h| crate::planet::view::review_near_surface_ready(world, h));
            let model_ready = world
                .query_filtered::<&VehicleModel, With<ModelReady>>()
                .iter(world)
                .any(|m| m.0 == vid);
            let ready = ground && model_ready && camera_mode == CameraMode::Vehicle(vid);
            if r.phase == Phase::EnterSent {
                if !ready {
                    r.drive_ready = None;
                    return;
                }
                if r.drive_ready
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_secs_f64()
                    < 1.0
                {
                    return;
                }
                info!(
                    "REVIEW E155 actual vehicle entry confirmed id={vid:?} owner={id:?} real_model=true fine_terrain=true camera_dwell=true"
                );
                r.phase = Phase::Drive;
            }
            let local = base.local(v.pos);
            let velocity = v.speed;
            r.speed_mps = velocity;
            r.moved_m = r.drive_start.unwrap().distance(v.pos);
            if local.z > base.ramp_front_z() - 5.0
                || local.x.abs() > 4.5
                || v.flying
                || (v.pos.length() - radius).abs() > 0.50
                || velocity.abs() > 4.5
            {
                r.fail("vehicle exceeded safe gate approach/speed envelope");
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::Drive(DriveIntent::default()));
                return;
            }

            if r.moved_m >= 5.0 && velocity >= 0.5 && velocity <= 3.5 && gate_visible && ready {
                info!(
                    "REVIEW E155 gate drive confirmed local={local:?} distance={:.3} speed={velocity:.3} gate_in_view=true native_chase=true",
                    r.moved_m
                );
                r.phase = Phase::Done;
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::Drive(DriveIntent::default()));
                return;
            }
            if r.moved_m > 7.5 {
                r.fail("gate view or native speed/terrain was not valid within approach");
            }
        }
        _ => {}
    }
}

/// Three native milestone stills. The final output remains the actual drive.
/// Does not repaint or use freeflight after the real route.
pub(super) fn milestones(
    mut commands: Commands,
    c: Res<Capture>,
    first: Res<FirstMinuteReview>,
    mut saved: Local<[bool; 3]>,
) {
    let Some(route) = &first.gate else {
        return;
    };
    if route.phase == Phase::Failed {
        return;
    }
    let states = [
        c.frames >= 500,
        first.bought.is_some(),
        route.phase == Phase::Drive,
    ];
    let names = ["01-menu.png", "02-tool-purchase.png", "03-car-entered.png"];
    for i in 0..3 {
        if states[i] && !saved[i] {
            let path = c.path.with_file_name(names[i]);
            if !path.exists() {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
            }
            saved[i] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::home_base::HomeBaseSettings;
    #[test]
    fn starts_above_gearbox_deadband_then_coasts_at_walking_speed() {
        assert!(native_pedal(false, 0.0));
        assert!(native_pedal(true, 1.7));
        assert!(!native_pedal(true, 2.35));
        assert!(!native_pedal(false, 1.7));
        assert!(native_pedal(false, 1.44));
    }
    #[test]
    fn intended_approach_and_backend_parking_are_clear_of_station() {
        let grid = PlanetGrid::new(1000., 10000.);
        let base = HomeBase::preview(&grid, &HomeBaseSettings::default());
        let player = stage_target(&base);
        assert!(!base.reserves_surface(player, 6.0));
        assert!(base.local(player).z < base.ramp_front_z() - 12.0);
        let forward = tangent(gate_target(&base) - player, player.normalize());
        let parked =
            crate::tools::use_tool::travel(player.normalize(), -forward, 3.8, grid.radius())
                * grid.radius();
        assert!(!base.reserves_surface(parked, VehicleKind::GKlasse.hull_radius_m() + 1.0));
        assert!((parked.length() - grid.radius()).abs() < 1e-8);
        assert!(base.local(parked).z < base.local(player).z);
    }
    #[test]
    fn native_mouse_and_steering_sign_agree_for_right_turn() {
        let yaw = angle(DVec3::NEG_Z, DVec3::X, DVec3::Y);
        assert!((yaw + std::f64::consts::FRAC_PI_2).abs() < 1e-8);
        assert!(-yaw / crate::player::controller::SENSITIVITY > 0.0);
        assert!(-yaw * 1.35 > 0.0);
    }
    #[test]
    fn route_new_and_failed_cannot_report_success() {
        let mut r = GateRoute::new();
        assert!(!r.done());
        assert!(!r.terminal());
        r.fail("isolated test");
        assert!(!r.done());
        assert!(r.terminal());
    }
}
