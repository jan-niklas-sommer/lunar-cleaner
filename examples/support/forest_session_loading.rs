//! E341 read-only adapter for the ONE existing fieldbook/session. No save,
//! socket, world, collision cache, terrain generation or simulation is owned here.
use super::*;
use bevy::camera::visibility::RenderLayers;
use cozy_menu::loading::{Gates, LoadingPlugin, LoadingScreen, Paint, Problem, Route};

/// Use from the enclosing native fieldbook app, after registering its existing UI plugin.
pub(super) fn install(app: &mut App) {
    app.add_plugins(LoadingPlugin).add_systems(
        PostUpdate,
        sample
            .after(native_book::NativeBookVisibilityReady)
            .after(native_split::sync_camera)
            .before(Paint),
    );
}
pub(super) fn route(request: &NativeSessionRequest) -> Route {
    match request {
        NativeSessionRequest::Solo { resume: None } => Route::New,
        NativeSessionRequest::Solo { resume: Some(_) } => Route::Continue,
        NativeSessionRequest::Host { .. } => Route::Host,
        NativeSessionRequest::Guest { .. } => Route::Guest,
        NativeSessionRequest::LocalSplit { .. } => Route::Split,
    }
}
/// Start at intent acceptance, never after expensive construction. Call apply only after
/// cover_submitted below: it is acknowledged by the actual window render pass, not a timer.
pub(super) fn begin(world: &mut World, route: Route) -> Result<u64, String> {
    world
        .get_resource_mut::<LoadingScreen>()
        .and_then(|mut s| s.begin(route))
        .ok_or_else(|| "Loading presentation unavailable or already active".into())
}
pub(super) fn cover_submitted(world: &World, epoch: u64) -> bool {
    world
        .get_resource::<LoadingScreen>()
        .is_some_and(|s| s.pending() && s.cover_submitted(epoch))
}
pub(super) fn input_blocked(world: &World) -> bool {
    world
        .get_resource::<LoadingScreen>()
        .is_some_and(|s| s.blocks_input())
}
pub(super) fn take_back(world: &mut World) -> bool {
    world
        .get_resource_mut::<LoadingScreen>()
        .is_some_and(|mut s| s.take_back())
}
pub(super) fn cancel(world: &mut World, epoch: u64) {
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        s.dismiss(epoch);
    }
}
pub(super) fn fail(world: &mut World, epoch: u64) {
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        s.fail(epoch, Problem::Source);
    }
}

fn sample(world: &mut World) {
    let Some((id, route)) = world
        .get_resource::<LoadingScreen>()
        .filter(|s| s.pending())
        .and_then(|s| s.epoch().map(|id| (id, s.route())))
    else {
        return;
    };
    let read = read(world, route);
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        match read {
            Ok(g) => s.observe(id, g),
            Err(problem) => s.fail(id, problem),
        }
    }
}
fn read(world: &World, route: Route) -> Result<Gates, Problem> {
    let mut g = Gates::default();
    let Some(p) = world.get_resource::<NativeSessionPlay>() else {
        return Ok(g);
    };
    if p.fatal_visual {
        return Err(Problem::Scene);
    }
    if p.bridge.fault().is_some() {
        return Err(Problem::Session);
    }
    let expected = match route {
        Route::New | Route::Continue => SessionRole::Solo,
        Route::Host | Route::Split => SessionRole::Host,
        Route::Guest => SessionRole::Guest,
    };
    if p.bridge.role() != expected || p.bridge.local_split_selected() != (route == Route::Split) {
        return Err(Problem::Session);
    }
    // Actual assigned device loss invalidates the initial local pair. The existing
    // membership owner may have revoked its one-time initial P2 admission; do not
    // wait for a Join edge that is deliberately barred during the modal.
    if route == Route::Split {
        if !world
            .get_resource::<native_split_input::NativeSplitInput>()
            .is_some_and(|devices| devices.devices_current(world))
        {
            return Err(Problem::SplitDevice);
        }
    }
    if p.bridge.hd_network_quarantined() || p.bridge.station_solo_pending() {
        return Ok(g);
    }
    // Host need not wait for a remote player; Guest must have its actual local authoritative body.
    let Ok(hud) = p.controls.hud(&p.bridge) else {
        return Ok(g);
    };
    if matches!(
        hud.phase,
        global_session_controls::SessionPhase::GuestDisconnected
            | global_session_controls::SessionPhase::Faulted
    ) {
        return Err(Problem::Session);
    }
    let Some(body) = hud.confirmed_local_pose else {
        return Ok(g);
    };
    g.session = expected != SessionRole::Guest
        || (hud.phase == global_session_controls::SessionPhase::GuestReady
            && p.bridge.confirmed_guest_body_pose() == Some(&body));
    let (Some(stream), Some(view), Some(pilot)) = (
        world.get_resource::<GlobalStreamRender>(),
        world.get_resource::<WorldView>(),
        world.get_resource::<Pilot>(),
    ) else {
        return Ok(g);
    };
    g.terrain = native_split::primary_scene_ready(&p.bridge, stream);
    g.snow = p.history_ready && p.snow_ready;
    let stamp = p
        .bridge
        .confirmed_object_read()
        .and_then(|r| r.presentation_stamp());
    g.near_objects = view.center.is_some()
        && stamp.is_some()
        && stamp == p.object_stamp
        && p.object_scene_frame == Some(pilot.frame)
        && p.object_guest_session == p.bridge.guest_session();
    let combined_current = p.bridge.hd_combined_network_terms().is_none()
        || world
            .get_resource::<native_hd_combined_activation::CombinedStaticRead>()
            .is_some_and(|r| r.matches(p, pilot.frame));
    let fleet = world.get_resource::<fleet::Fleet>();
    let gate = world.get_resource::<native_fleet::NativeFleetFrame>();
    let seat = fleet.zip(gate).is_some_and(|(f, g)| g.owns_seat(p, f));
    g.collision_spawn = view.center.is_some()
        && combined_current
        && normal_body_current(
            p,
            pilot,
            stream,
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            gate,
            fleet,
            world.get_resource(),
            world.get_resource(),
        );
    if !seat {
        let foot = DVec3::from_array(body.foot_body);
        // Airborne saved poses are allowed: don't force a grounded bit on continued games.
        g.collision_spawn &= foot
            .try_normalize()
            .zip(view.center)
            .is_some_and(|(dir, anchor)| dir.distance_squared(anchor) < 1e-14)
            && (route != Route::New || body.grounded);
    }
    let primary = active_camera::<GlobalCamera>(world);
    let guest_current = expected != SessionRole::Guest || p.guest_camera_frame == Some(pilot.frame);
    g.cameras = guest_current
        && primary.is_some_and(|(camera, transform)| {
            if (route == Route::Split) != camera.viewport.is_some() {
                return false;
            }
            if seat {
                return g.collision_spawn && gate.is_some_and(|g| g.current_seat_rig().is_some());
            }
            aligned(pilot.frame, &body, transform)
        });
    if route == Route::Split {
        let current =
            native_split::partner_scene_ready(world, p) && p.bridge.local_partner_controls_ready();
        g.collision_spawn &= current;
        let partner = p.controls.local_partner_observer_pose(&p.bridge);
        g.cameras &= current
            && partner.is_some_and(|b| {
                active_camera::<native_split_camera::SplitPartnerCamera>(world)
                    .is_some_and(|(cam, tr)| cam.viewport.is_some() && aligned(pilot.frame, &b, tr))
            });
    }
    Ok(g)
}
fn active_camera<C: Component>(world: &World) -> Option<(&Camera, &Transform)> {
    let mut q =
        world.try_query_filtered::<(&Camera, &Transform, Option<&RenderLayers>), With<C>>()?;
    let (cam, tr, layers) = q.single(world).ok()?;
    (cam.is_active
        && layers.is_none_or(|l| l.intersects(&RenderLayers::layer(0)))
        && tr.translation.is_finite()
        && tr.rotation.is_finite())
    .then_some((cam, tr))
}
fn aligned(frame: LocalFrame, body: &transport::BodyPose, tr: &Transform) -> bool {
    let p = global_coop_adapter::body_pose_camera(body);
    let eye = frame.body_to_local(p.origin_body).as_vec3();
    let f = frame.vector_to_local(p.forward).as_vec3();
    let up = frame.vector_to_local(p.up).as_vec3();
    // The existing camera's looking_to orthogonalizes up. Compare the constructed basis rather
    // than comparing its projected up against an unprojected up while looking down.
    if !eye.is_finite() || !f.is_finite() || !up.is_finite() || f.cross(up).length_squared() < 1e-8
    {
        return false;
    }
    let expected = Transform::from_translation(eye).looking_to(f, up);
    tr.translation.distance_squared(eye) < 1e-5
        && tr.rotation.dot(expected.rotation).abs() > 0.99999
}

/// Owns the ONE not-yet-consumed request, potentially including a private ticket (no Debug,
/// Clone or serialization). The fieldbook's private OwnedSlot can be part of T without
/// leaking its layout into the UI. A cancelled old generation cannot be replayed.
pub(super) struct DeferredEntry<T> {
    epoch: u64,
    payload: Option<T>,
}
impl<T> DeferredEntry<T> {
    pub(super) fn enqueue(world: &mut World, selected: Route, payload: T) -> Result<Self, String> {
        let epoch = begin(world, selected)?;
        Ok(Self {
            epoch,
            payload: Some(payload),
        })
    }
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn take_when_covered(&mut self, world: &World) -> Option<T> {
        if !cover_submitted(world, self.epoch) {
            return None;
        }
        self.payload.take()
    }
}

/// Read the user's actual primary keyboard/mouse or assigned controller binding. P2 and
/// unrelated pads do not cancel P1's split startup. This only records the request;
/// the existing fieldbook owns safe cancellation, network teardown and the return page.
pub(super) fn back_pressed(world: &mut World) -> bool {
    if !input_blocked(world) {
        return false;
    }
    let focused = world
        .try_query_filtered::<&Window, With<PrimaryWindow>>()
        .is_some_and(|mut q| q.single(world).is_ok_and(|w| w.focused));
    if !focused {
        return false;
    }
    let pad = native_interface::control_capture_pad(world);
    let Some(settings) = world.get_resource::<control_settings::ControlSettings>() else {
        return false;
    };
    if settings.blocked() {
        return false;
    }
    let split = world.get_resource::<native_split_input::NativeSplitInput>().filter(|s| s.assigned());
    let action = control_settings::ControlAction::MenuBack;
    // The local non-split fieldbook always has keyboard recovery, even
    // when gameplay uses only a pad. Failed cover/scene receipt may not
    // have a drawable Back button at all: physical Escape then remains a
    // local abort, never a game/control or remote membership command.
    let failed=world.get_resource::<LoadingScreen>().is_some_and(|s|s.blocks_input()&&!s.pending());
    let key = world
        .get_resource::<ButtonInput<KeyCode>>()
        .zip(world.get_resource::<ButtonInput<MouseButton>>())
        .is_some_and(|(k, m)| {
            (failed&&k.just_pressed(KeyCode::Escape))
                || split.is_none_or(|s|s.primary_keyboard_mouse_enabled())&&settings.just_pressed(action,k,m)
        });
    let pad_allowed = split.map_or_else(
        || settings.allows_pad(),
        |s| !s.primary_keyboard_mouse_enabled(),
    );
    key || (pad_allowed
        && pad
            .and_then(|e| world.get::<Gamepad>(e))
            .is_some_and(|p| settings.pad_just_pressed(action, p)))
}
