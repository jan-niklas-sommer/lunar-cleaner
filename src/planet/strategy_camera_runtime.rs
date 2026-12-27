//! E210 live adapter. One existing MainCamera; ordinary producers stamp their
//! successful final pose, then the local presentation lease takes over only
//! Transform/Perspective. The authoritative player and seat are never written.
use super::{
    grid::PlanetGrid,
    ice::IceWorld,
    strategy_camera::{
        Abort, Binding, BodyPose, FocusRequest, Intent, Output, OwnerFrame, OwnerIdentity, Stage,
        Step, StrategyCamera,
    },
    surface_query::{DepthSurface, RadialSurface, raycast},
};
use crate::{
    game::home_base::HomeBase,
    input::{
        CameraMode, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    local_presentation::LocalPresentationSet,
    planet_map::PlanetMap,
    player::{camera_motion::CameraLensSet, controller::ControllerSet},
    session::{GameState, LocalPlayer, Players, SnapshotEpoch},
    vehicles::drive::{CockpitView, DriveCameraSet},
    victory::{Victory, VictoryPanel},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    math::{DVec2, DVec3},
    prelude::*,
    window::PrimaryWindow,
};

/// One stamp per real owner success. Cleared before ordinary camera systems.
/// A double mark indicates a contradictory owner assignment, not a valid pose.
#[derive(Resource, Default, Debug)]
pub(crate) struct OrdinaryCameraWrite {
    mode: Option<CameraMode>,
    ambiguous: bool,
}
impl OrdinaryCameraWrite {
    pub(crate) fn mark(&mut self, mode: CameraMode) {
        if self.mode.replace(mode).is_some() {
            self.ambiguous = true;
        }
    }
    fn current(&self, mode: CameraMode) -> bool {
        !self.ambiguous && self.mode == Some(mode)
    }
}
/// All production camera/streaming presentation readers must run after this.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StrategyCameraSet;
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct BeforeOrdinaryCamera;

#[derive(Clone, Copy)]
struct Press {
    start: Vec2,
    last: Vec2,
    dragged: bool,
}
#[derive(Resource, Default)]
pub(crate) struct StrategyCameraRuntime {
    rig: StrategyCamera,
    ordinary: Option<OwnerFrame>,
    frame: u64,
    press: Option<Press>,
    closing: bool,
    release_wait: bool,
    handled_open: bool,
}
impl StrategyCameraRuntime {
    /// Remains claimed briefly after a focus/owner failure until input returns
    /// neutral. The legacy map must not flash for that interim frame.
    pub(crate) fn claims_map(&self) -> bool {
        self.rig.owns_input() || self.release_wait
    }
    pub(crate) fn output(&self) -> Option<Output> {
        self.rig.output()
    }
    pub(crate) fn handled_open(&self) -> bool {
        self.handled_open
    }
    pub(crate) fn request_close(&mut self) {
        self.closing = true;
    }
    fn clear(&mut self) {
        self.rig.abort(Abort::ModeTaken);
        self.ordinary = None;
        self.press = None;
        self.closing = false;
        self.release_wait = false;
    }
    fn abort(&mut self, reason: Abort, retain_map: bool) {
        self.rig.abort(reason);
        self.press = None;
        self.closing = false;
        self.release_wait = retain_map;
    }
}
pub(crate) struct StrategyCameraPlugin;
impl Plugin for StrategyCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OrdinaryCameraWrite>()
            .init_resource::<StrategyCameraRuntime>()
            .add_systems(
                Update,
                prepare
                    .in_set(BeforeOrdinaryCamera)
                    .before(ControllerSet)
                    .before(DriveCameraSet)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                cycle
                    .in_set(StrategyCameraSet)
                    .after(ControllerSet)
                    .after(DriveCameraSet)
                    .after(CameraLensSet)
                    .before(LocalPresentationSet::Feed)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), leave);
    }
}

/// Restore the *ordinary* pose before its actual producers run. This is
/// crucial because chase can early-return while an anchor/snapshot is absent,
/// and the normal far value is independent from our far-plane extension.
fn prepare(
    mut runtime: ResMut<StrategyCameraRuntime>,
    mut stamp: ResMut<OrdinaryCameraWrite>,
    epoch: Res<SnapshotEpoch>,
    origin: Res<WorldOrigin>,
    mut camera: Query<(Entity, &mut Transform, &mut Projection), With<MainCamera>>,
) {
    *stamp = OrdinaryCameraWrite::default();
    runtime.handled_open = false;
    if !(runtime.claims_map() || runtime.ordinary.is_some()) {
        return;
    }
    let Some(last) = runtime.ordinary.take() else {
        return;
    };
    if let Ok((entity, mut t, mut p)) = camera.single_mut()
        && entity == last.binding.camera
    {
        if epoch.0 == last.binding.epoch {
            let _ = last.pose.write(*origin, &mut t, &mut p);
        } else if let Projection::Perspective(lens) = &mut *p {
            lens.far = last.pose.lens.far_m as f32;
        }
    }
}
fn leave(
    mut runtime: ResMut<StrategyCameraRuntime>,
    origin: Res<WorldOrigin>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut camera: Query<(Entity, &mut Transform, &mut Projection), With<MainCamera>>,
) {
    if let Some(last) = runtime.ordinary.take()
        && let Ok((e, mut t, mut p)) = camera.single_mut()
        && e == last.binding.camera
    {
        if epoch
            .as_ref()
            .is_some_and(|epoch| epoch.0 == last.binding.epoch)
        {
            let _ = last.pose.write(*origin, &mut t, &mut p);
        } else if let Projection::Perspective(lens) = &mut *p {
            lens.far = last.pose.lens.far_m as f32;
        }
    }
    runtime.clear();
}
fn neutral(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    scroll: Vec2,
    frame: Option<&ControllerFrame>,
) -> bool {
    keys.get_pressed().next().is_none()
        && mouse.get_pressed().next().is_none()
        && scroll == Vec2::ZERO
        && frame.is_none_or(|f| {
            f.device.is_none()
                || (f.armed
                    && f.context == ControllerContext::Map
                    && f.map_pan == Vec2::ZERO
                    && f.map_zoom == 0.
                    && ControlAction::ALL
                        .iter()
                        .all(|&a| !f.held(a) && !f.pressed(a)))
        })
}
fn finish_release(
    mode: &mut InputMode,
    keys: &mut ButtonInput<KeyCode>,
    mouse: &mut ButtonInput<MouseButton>,
) {
    // Never steal Menu/Loading/Photo. Existing PreUpdate mouse capture and
    // raw pad gate perform their own deliberate new-Play neutral swallow.
    if *mode == InputMode::Map {
        *mode = InputMode::Play;
    }
    for key in [KeyCode::Escape, KeyCode::KeyM] {
        keys.clear_just_pressed(key);
    }
    mouse.reset(MouseButton::Left);
}
fn hit_field(
    surface: &impl RadialSurface,
    grid: &PlanetGrid,
    output: Output,
    view: Rect,
    point: Vec2,
) -> Option<crate::session::types::HexId> {
    let size = view.size();
    if size.x <= 0. || size.y <= 0. || !size.is_finite() || !view.contains(point) {
        return None;
    }
    let uv = (point - view.min) / size;
    let half = (output.pose.lens.fov_rad * 0.5).tan();
    let local = DVec3::new(
        (uv.x as f64 * 2. - 1.) * half * size.x as f64 / size.y as f64,
        (1. - uv.y as f64 * 2.) * half,
        -1.,
    );
    let world = (output.pose.rotation * local).normalize();
    // The global bounded E98 path queries real volume, never the thematic globe
    // or a unit-sphere stand-in. If query budget fails, do not invent selection.
    raycast(surface, output.pose.eye, world, output.pose.lens.far_m)
        .ok()
        .flatten()
        .map(|hit| grid.hex_at(hit.direction))
}
fn pointer_intent(
    press: &mut Option<Press>,
    mouse: &ButtonInput<MouseButton>,
    scroll: &AccumulatedMouseScroll,
    window: &Window,
    over_ui: bool,
    output: Output,
    r: f64,
) -> (Intent, Option<Vec2>) {
    let mut intent = Intent::default();
    let mut click = None;
    if output.stage != Stage::Orbit {
        *press = None;
        return (intent, click);
    }
    let alt = (output.pose.eye.length() / r - 1.).clamp(0.02, 3.5);
    if !over_ui {
        let ticks = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / 40.,
        };
        intent.zoom_log = f64::from(ticks) * 0.1625189295; // previous 0.85 zoom per tick
    }
    if let Some(cursor) = window.cursor_position() {
        if mouse.just_pressed(MouseButton::Left) && !over_ui {
            *press = Some(Press {
                start: cursor,
                last: cursor,
                dragged: false,
            });
        }
        if let Some(p) = press.as_mut() {
            p.dragged |= p.start.distance(cursor) > 5.;
            if p.dragged && cursor != p.last {
                let scale = 2. * (output.pose.lens.fov_rad * 0.5).tan() * alt
                    / window.height().max(1.) as f64;
                let delta = (cursor - p.last).as_dvec2();
                intent.pan_rad = DVec2::new(-delta.x, delta.y) * scale;
                p.last = cursor;
            }
        }
    } else {
        *press = None;
    }
    if !mouse.pressed(MouseButton::Left)
        && let Some(p) = press.take()
        && !p.dragged
        && !over_ui
    {
        click = Some(p.start);
    }
    (intent, click)
}

#[allow(clippy::too_many_arguments)]
fn cycle(
    mut runtime: ResMut<StrategyCameraRuntime>,
    stamp: Res<OrdinaryCameraWrite>,
    mut mode: ResMut<InputMode>,
    cam_mode: Res<CameraMode>,
    epoch: Res<SnapshotEpoch>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    ice: Res<IceWorld>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    (time, window, mut keys, mut mouse, scroll, pad): (
        Res<Time>,
        Single<&Window, With<PrimaryWindow>>,
        ResMut<ButtonInput<KeyCode>>,
        ResMut<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseScroll>,
        Option<Res<ControllerFrame>>,
    ),
    (cockpit, base, victory, results): (
        Option<Res<CockpitView>>,
        Option<Res<HomeBase>>,
        Option<Res<Victory>>,
        Query<(), With<VictoryPanel>>,
    ),
    mut camera: Query<(Entity, &Camera, &mut Transform, &mut Projection), With<MainCamera>>,
    panels: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &BackgroundColor,
        &InheritedVisibility,
    )>,
    mut map: ResMut<PlanetMap>,
    dispatch_claim: Option<Res<crate::ui::strategy_dispatch::DispatchInputClaim>>,
) {
    let in_map = *mode == InputMode::Map;
    let is_neutral = neutral(&keys, &mouse, scroll.delta, pad.as_deref());
    let victory_map = !results.is_empty() || victory.as_ref().is_some_and(|v| v.won);
    if runtime.claims_map() && (!in_map || victory_map) {
        runtime.clear();
        return;
    }
    if runtime.release_wait {
        if window.focused && is_neutral {
            runtime.release_wait = false;
            finish_release(&mut mode, &mut keys, &mut mouse);
        }
        return;
    }
    let original = runtime.rig.owns_input();
    let opening = !original
        && *mode == InputMode::Play
        && !victory_map
        && *cam_mode != CameraMode::Fly
        && (keys.just_pressed(KeyCode::KeyM)
            || pad.as_deref().is_some_and(|f| {
                f.play_context()
                    && f.current_for(local.0, epoch.0)
                    && f.pressed(ControlAction::OpenMap)
            }));
    if !original && !opening {
        return;
    }
    let Some(volume) = ice.volume() else {
        if original {
            runtime.abort(Abort::InvalidActualSurface, in_map);
        }
        return;
    };
    runtime.handled_open = opening;
    let surface = DepthSurface::new(&grid, volume);
    let Ok((entity, cam, mut transform, mut projection)) = camera.single_mut() else {
        if original {
            runtime.abort(Abort::EpochOrCameraChanged, in_map);
        }
        return;
    };
    let Some(player) = players.get(local.0).filter(|p| p.connected) else {
        if original {
            runtime.abort(Abort::PlayerOwnerMissing, in_map);
        }
        return;
    };
    if !cam.is_active || !stamp.current(*cam_mode) {
        // Missing successful owner write is never a new valid camera stamp.
        if original {
            runtime.abort(Abort::PlayerOwnerMissing, in_map);
        }
        return;
    }
    let Ok(pose) = BodyPose::from_existing(&transform, &projection, *origin) else {
        if original {
            runtime.abort(Abort::PlayerOwnerMissing, in_map);
        }
        return;
    };
    runtime.frame = runtime.frame.wrapping_add(1);
    let owner = OwnerFrame {
        binding: Binding {
            player: local.0,
            epoch: epoch.0,
            camera: entity,
        },
        frame: runtime.frame,
        identity: OwnerIdentity {
            mode: *cam_mode,
            seat: player.vehicle,
            cockpit: cockpit.as_ref().is_some_and(|c| c.active)
                && matches!(*cam_mode, CameraMode::Vehicle(_)),
        },
        pose,
    };
    if opening {
        if let Ok(out) = runtime.rig.begin(
            GameState::Playing,
            *mode,
            true,
            window.focused,
            owner,
            &players,
            &grid,
            &surface,
            map.selected,
            None,
        ) {
            runtime.ordinary = Some(owner);
            runtime.press = None;
            *mode = InputMode::Map;
            let _ = out.apply_to_main(entity, epoch.0, *origin, &mut transform, &mut projection);
        }
        return;
    }
    let Some(previous) = runtime.rig.output() else {
        return;
    };
    let back =
        runtime.closing || keys.just_pressed(KeyCode::KeyM) || keys.just_pressed(KeyCode::Escape);
    runtime.closing = false;
    let over_ui = window.physical_cursor_position().is_some_and(|cursor| {
        panels.iter().any(|(node, place, color, vis)| {
            vis.get() && color.0.alpha() > 0.1 && node.contains_point(*place, cursor)
        })
    });
    let (pointer, click) = pointer_intent(
        &mut runtime.press,
        &mouse,
        &scroll,
        &window,
        over_ui,
        previous,
        grid.radius(),
    );
    let pad_action = pad.as_deref().filter(|f| {
        f.current_for(local.0, epoch.0)
            && f.seat == owner.identity.seat
            && f.context == ControllerContext::Map
    });
    let home = base
        .as_ref()
        .filter(|b| b.enabled)
        .map(|b| grid.hex_at(b.anchor));
    let claims_select = previous.stage == Stage::Orbit
        && dispatch_claim
            .as_deref()
            .is_some_and(|c| c.claims_map_select());
    let pad_input = pad_action.map_or(Intent::default(), |f| {
        Intent::from_existing_controller_claimed(
            f,
            owner,
            time.delta_secs_f64(),
            (previous.pose.eye.length() / grid.radius() - 1.).max(0.02),
            home,
            None,
            claims_select,
        )
    });
    // A held pointer/field click also owns this map interaction even when
    // its instantaneous angular increment is zero. Back remains an OR-edge.
    let pointer_owns = pointer.active() || click.is_some() || runtime.press.is_some();
    let mut intent = if pointer_owns && !pad_input.back {
        pointer
    } else {
        Intent::merge(pointer, pad_input)
    };
    if back {
        intent = Intent {
            back: true,
            ..default()
        };
    }
    if previous.stage == Stage::Orbit && !intent.back {
        let view = cam.logical_viewport_rect();
        let pick = if let Some(click) = click {
            view.and_then(|v| hit_field(&surface, &grid, previous, v, click))
        } else if !pointer_owns
            && !claims_select
            && pad_action.is_some_and(|f| f.pressed(ControlAction::MapSelect))
        {
            view.and_then(|v| hit_field(&surface, &grid, previous, v, v.center()))
        } else {
            None
        };
        if let Some(hex) = pick {
            map.selected = Some(hex);
            map.focus = None;
            runtime.rig.select(hex, &grid);
        }
        if intent.pan_rad != DVec2::ZERO {
            map.focus = None;
        }
        if !pointer_owns && let Some(FocusRequest::Hex(hex)) = intent.focus {
            map.selected = Some(hex);
            map.focus = None;
        }
        if intent.focus.is_none()
            && intent.pan_rad == DVec2::ZERO
            && let Some(hex) = map.focus.take()
        {
            intent.focus = Some(FocusRequest::Hex(hex));
        }
    }
    let result = runtime.rig.step(
        owner,
        &players,
        &grid,
        &surface,
        GameState::Playing,
        in_map,
        window.focused,
        time.delta_secs_f64(),
        intent,
    );
    match result {
        Ok(Step::Running(out)) | Ok(Step::Handoff(out)) => {
            if out
                .apply_to_main(entity, epoch.0, *origin, &mut transform, &mut projection)
                .is_err()
            {
                runtime.abort(Abort::EpochOrCameraChanged, in_map);
                return;
            }
            runtime.ordinary = Some(owner);
            if out.stage == Stage::AwaitingNeutral
                && runtime.rig.acknowledge_release(owner, is_neutral).is_some()
            {
                runtime.ordinary = None;
                runtime.press = None;
                finish_release(&mut mode, &mut keys, &mut mouse);
            }
        }
        Ok(Step::Aborted(reason)) => runtime.abort(reason, in_map),
        Ok(Step::Idle) => runtime.abort(Abort::ModeTaken, in_map),
        Err(err) => {
            warn!("E210 strategy camera released: {err}");
            runtime.abort(Abort::InvalidActualSurface, in_map);
        }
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
        planet::{
            streaming::{live_view_demands, live_view_demands_with_strategy},
            volume_round::VolumeRound,
        },
        player::controller::View,
        session::types::{PlayerId, PlayerPose},
    };
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;
    fn fixture() -> (World, Entity, BodyPose) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut strata = strata.unwrap();
        strata.generator_version = GeneratorVersion::DEPOSITION;
        let profile = strata.freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let surface = DepthSurface::new(&grid, &volume);
        let dir = grid.center(crate::session::types::HexId(0));
        let mut players = Players::default();
        for (id, d) in [(PlayerId::HOST, dir), (PlayerId::GUEST, -dir)] {
            players.join(
                id,
                PlayerPose {
                    pos: d * surface.outer_radius_m(d).unwrap(),
                    look: d.any_orthonormal_vector(),
                },
            );
        }
        let eye = dir * (surface.outer_radius_m(dir).unwrap() + values.bewegung.augenhoehe_m);
        let orientation = View::new(dir, dir.any_orthonormal_vector(), DVec3::ZERO).rotation();
        let transform = Transform::from_translation(eye.as_vec3()).with_rotation(orientation);
        let lens = Projection::Perspective(PerspectiveProjection {
            fov: 67_f32.to_radians(),
            near: 0.03,
            far: 120.,
            ..default()
        });
        let ordinary = BodyPose::from_existing(&transform, &lens, WorldOrigin::default()).unwrap();
        let mut ice = IceWorld::new(&grid, 98.);
        ice.install_volume(volume);
        let mut world = World::new();
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(players);
        world.insert_resource(home);
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        world.insert_resource(SnapshotEpoch(8));
        world.insert_resource(WorldOrigin::default());
        world.insert_resource(CameraMode::Walk);
        world.insert_resource(InputMode::Play);
        world.init_resource::<PlanetMap>();
        world.init_resource::<StrategyCameraRuntime>();
        world.init_resource::<OrdinaryCameraWrite>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<AccumulatedMouseScroll>();
        world.init_resource::<Time>();
        world.spawn((
            Window {
                focused: true,
                ..default()
            },
            PrimaryWindow,
        ));
        let camera = world
            .spawn((MainCamera, Camera::default(), transform, lens))
            .id();
        (world, camera, ordinary)
    }
    fn frame(world: &mut World, camera: Entity, ordinary: BodyPose, mark: bool) {
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / 60.));
        world.run_system_once(prepare).unwrap();
        let origin = *world.resource::<WorldOrigin>();
        // Fixture feeds the real E05 pose contract through the exact live
        // writer stamp. It does not claim integration of the private E05/E20
        // producers until their tiny central mark hooks are installed.
        let mut place = *world.get::<Transform>(camera).unwrap();
        let mut projection = world.get::<Projection>(camera).unwrap().clone();
        ordinary.write(origin, &mut place, &mut projection).unwrap();
        world.entity_mut(camera).insert((place, projection));
        if mark {
            world
                .resource_mut::<OrdinaryCameraWrite>()
                .mark(CameraMode::Walk);
        }
        world.run_system_once(cycle).unwrap();
    }
    #[test]
    fn e210_live_adapter_single_owner_real_volume_focus_stream_and_neutral_return() {
        let (mut world, camera, ordinary) = fixture();
        let truth = world.resource::<Players>().0.clone();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        frame(&mut world, camera, ordinary, true);
        assert_eq!(*world.resource::<InputMode>(), InputMode::Map);
        assert_eq!(
            world
                .resource::<StrategyCameraRuntime>()
                .output()
                .unwrap()
                .binding
                .camera,
            camera
        );
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyM);
        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        for _ in 0..145 {
            frame(&mut world, camera, ordinary, true);
        }
        let output = world.resource::<StrategyCameraRuntime>().output().unwrap();
        assert_eq!(output.stage, Stage::Orbit);
        assert!(output.pose.lens.far_m > ordinary.lens.far_m);
        let grid = world.resource::<PlanetGrid>();
        let field = grid.hex_at(output.focus.dir);
        let next = grid.neighbors(field)[0];
        world.resource_mut::<PlanetMap>().focus_hex(next);
        for _ in 0..70 {
            frame(&mut world, camera, ordinary, true);
        }
        let runtime = world.resource::<StrategyCameraRuntime>();
        let output = runtime.output().unwrap();
        assert_eq!(output.selected, Some(next));
        let players = world.resource::<Players>();
        let local = PlayerId::HOST;
        let views = live_view_demands_with_strategy(
            output.pose.eye,
            local,
            Some(players),
            None,
            35.,
            8,
            Some(runtime),
        );
        assert_eq!(views[0].velocity_mps, output.velocity_mps);
        assert_eq!(
            views[1],
            live_view_demands(output.pose.eye, local, Some(players), None, 35.)[1]
        );
        assert_eq!(
            live_view_demands_with_strategy(
                output.pose.eye,
                local,
                Some(players),
                None,
                35.,
                9,
                Some(runtime)
            )[0]
            .velocity_mps,
            DVec3::ZERO
        );
        let grid = world.resource::<PlanetGrid>();
        let volume = world.resource::<IceWorld>().volume().unwrap();
        let surface = DepthSurface::new(grid, volume);
        let rect = Rect::new(0., 0., 1280., 720.);
        assert_eq!(
            hit_field(&surface, grid, output, rect, rect.center()),
            Some(next)
        );
        world
            .resource_mut::<StrategyCameraRuntime>()
            .request_close();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        for _ in 0..140 {
            frame(&mut world, camera, ordinary, true);
        }
        assert_eq!(
            world
                .resource::<StrategyCameraRuntime>()
                .output()
                .unwrap()
                .stage,
            Stage::AwaitingNeutral
        );
        assert_eq!(*world.resource::<InputMode>(), InputMode::Map);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        frame(&mut world, camera, ordinary, true);
        assert_eq!(*world.resource::<InputMode>(), InputMode::Play);
        assert!(!world.resource::<StrategyCameraRuntime>().claims_map());
        let pose = BodyPose::from_existing(
            world.get::<Transform>(camera).unwrap(),
            world.get::<Projection>(camera).unwrap(),
            WorldOrigin::default(),
        )
        .unwrap();
        assert!(pose.eye.distance(ordinary.eye) < 1e-4);
        assert_eq!(pose.lens, ordinary.lens);
        assert_eq!(world.resource::<Players>().0, truth);
        assert_eq!(
            world
                .query_filtered::<Entity, With<MainCamera>>()
                .iter(&world)
                .count(),
            1
        );
    }
    #[test]
    fn e210_live_adapter_missing_owner_stamp_never_reads_previous_strategy_pose() {
        let (mut world, camera, ordinary) = fixture();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        frame(&mut world, camera, ordinary, true);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyM);
        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        for _ in 0..35 {
            frame(&mut world, camera, ordinary, true);
        }
        assert!(world.resource::<StrategyCameraRuntime>().output().is_some());
        // Actual prepare restores ordinary camera even if this frame the
        // successful owner writer doesn't publish (slow asset/seat transition).
        world.run_system_once(prepare).unwrap();
        world.run_system_once(cycle).unwrap();
        let runtime = world.resource::<StrategyCameraRuntime>();
        assert!(runtime.claims_map());
        assert!(runtime.output().is_none());
        let pose = BodyPose::from_existing(
            world.get::<Transform>(camera).unwrap(),
            world.get::<Projection>(camera).unwrap(),
            WorldOrigin::default(),
        )
        .unwrap();
        assert_eq!(pose.lens, ordinary.lens);
        assert!(pose.eye.distance(ordinary.eye) < 1e-4);
        frame(&mut world, camera, ordinary, true);
        assert_eq!(*world.resource::<InputMode>(), InputMode::Play);
        let mut stamp = OrdinaryCameraWrite::default();
        stamp.mark(CameraMode::Walk);
        stamp.mark(CameraMode::Walk);
        assert!(!stamp.current(CameraMode::Walk));
    }
}
