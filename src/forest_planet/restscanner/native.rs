//! Thin adapter for the existing E247 session. The scanner owns no input
//! lease, simulation command, progress counter, world data, or asset pipeline.
use crate::*;
use bevy::{input::InputSystems, window::PrimaryWindow};
use book::{Action, Art, Page};
use control_settings::{BindingDevice, ControlContext, KeyboardBinding};
use global_decor_runtime::DecorPresentationKey;
use global_map_adapter::{GlobalMapFrame, MapPlayerPose};
use global_map_ui::GlobalMapUi;
use restscanner::{
    Range as ScanRange,
    areas::{Centre, Scope},
    objects::ObjectScan,
    session::{self, Survey},
    sight::{Advice, Sight},
    survey::{Key, List, Order, Source, Target, ToolRate},
};
#[path = "book.rs"]
mod book;
use restscanner::chart;
#[path = "proof.rs"]
mod proof;
#[path = "pulse.rs"]
mod pulse;
#[path = "walk.rs"]
mod walk;

pub(super) fn install(app: &mut App, root: &Path, development_proof: bool) -> Result<(), String> {
    let range = ScanRange::load(root)?;
    book::install(app)?;
    pulse::install(app);
    app.insert_resource(Scanner::new(range))
        .add_systems(
            PreUpdate,
            input
                .after(InputSystems)
                .after(native_control_capture)
                .before(native_interface::map_tick),
        )
        .add_systems(
            PostUpdate,
            update
                .after(native_object_scene)
                .after(native_owner_trees::NativeOwnerTreeReadReady),
        );
    if development_proof { proof::install(app)?; }
    Ok(())
}

/// Called on the exact successful dispatch, before consuming the receipts.
/// A gap/failed tick also invalidates the read at the next bridge access.
pub(super) fn confirmed(
    world: &mut World,
    play: &mut NativeSessionPlay,
    tick: &global_session_bridge::SessionTick,
) {
    drain_external(world, play);
    let bridge = &play.bridge;
    let Some(mut scanner) = world.get_resource_mut::<Scanner>() else {
        return;
    };
    let prior = scanner.survey.as_ref().map(Survey::local_revision);
    if Survey::observe(&mut scanner.survey, bridge, tick) {
        scanner.frame = None;
        if scanner.survey.as_ref().map(Survey::local_revision) != prior {
            scanner.dirty = true;
            scanner.sight.clear();
        }
        if scanner.survey.is_none() {
            scanner.reset();
            scanner.centre = None;
        }
    }
}

// Consume only canonical accepted external receipts before reading the view.
// A missing/gapped/over-budget update discards the view, never invents frost.
fn drain_external(world: &mut World, play: &mut NativeSessionPlay) {
    let pending = std::mem::take(&mut play.scanner_external);
    if let Some(mut scanner) = world.get_resource_mut::<Scanner>() {
        if pending.apply(&mut scanner.survey, &play.bridge) {
            scanner.frame = None;
            scanner.dirty = true;
            scanner.sight.clear();
            if scanner.survey.is_none() {
                scanner.reset();
                scanner.centre = None;
            }
        }
    }
}

#[derive(Resource)]
struct Scanner {
    range: ScanRange,
    survey: Option<Survey>,
    objects: ObjectScan,
    sight: Sight,
    list: List,
    ground: List,
    centre: Option<Centre>,
    next_area: bool,
    frame: Option<GlobalMapFrame>,
    selected: Option<Key>,
    point: Option<thaw::FrostCell>,
    point_cleared: bool,
    lens_pointer: Option<Vec2>,
    pinned: bool,
    dirty: bool,
    near: bool,
    local: bool,
    detail: bool,
    order: Order,
    chart: Option<chart::Chart>,
    stamp: Option<DecorPresentationKey>,
    planned: Option<PathHint>,
    request_route: bool,
    refresh: bool,
    hover: Option<Action>,
    previous_pointer: Option<Vec2>,
    pointer_active: bool,
    pulse: Option<f32>,
    paused: Option<(Entity, Visibility)>,
    issue: Option<String>,
    last_pose: Option<MapPlayerPose>,
    work_frames: usize,
}
struct PathHint {
    path: Vec<DVec3>,
    stops: Vec<Target>,
    distance_m: f64,
    stamp: Option<walk::Stamp>,
}
impl Scanner {
    fn new(range: ScanRange) -> Self {
        Self {
            range,
            survey: None,
            objects: default(),
            sight: default(),
            list: default(),
            ground: default(),
            centre: None,
            next_area: false,
            frame: None,
            selected: None,
            point: None,
            point_cleared: false,
            lens_pointer: None,
            pinned: false,
            dirty: true,
            near: false,
            local: false,
            detail: false,
            order: default(),
            chart: None,
            stamp: None,
            planned: None,
            request_route: false,
            refresh: false,
            hover: None,
            previous_pointer: None,
            pointer_active: false,
            pulse: None,
            paused: None,
            issue: None,
            last_pose: None,
            work_frames: 0,
        }
    }
    fn radius(&self) -> f64 {
        if self.near {
            self.range.near_m
        } else {
            self.range.outer_m
        }
    }
    fn reset(&mut self) {
        self.survey = None;
        self.chart = None;
        self.sight.clear();
        self.objects.clear();
        self.dirty = true;
        self.list = default();
        self.ground = default();
        self.selected = None;
        self.point = None;
        self.point_cleared = false;
        self.lens_pointer = None;
        self.pinned = false;
        self.planned = None;
        self.request_route = false;
        self.detail = false;
        self.stamp = None;
        self.last_pose = None;
        self.work_frames = 0;
    }
    fn shown(&self) -> &[Target] {
        self.planned
            .as_ref()
            .map(|p| p.stops.as_slice())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.list.rows)
    }
    fn index(&self) -> usize {
        self.shown()
            .iter()
            .position(|t| Some(t.key()) == self.selected)
            .unwrap_or_default()
    }
    fn focus(&self) -> Option<Target> {
        self.shown().get(self.index()).copied()
    }
    fn pick(&mut self, i: usize) {
        if let Some(t) = self.shown().get(i).copied() {
            self.pinned = true;
            self.selected = Some(t.key());
            self.detail &= matches!(t.source, Source::Soil(_));
        }
    }
    fn handle(&mut self, open: bool, action: Action) {
        self.point_cleared = false;
        let n = self.shown().len();
        match action {
            Action::Area => self.next_area = true,
            Action::Toggle if !open => {
                if self.centre.is_some_and(|c| !c.local()) {
                    self.reset();
                    self.centre = None;
                }
                self.pulse = Some(0.);
                self.dirty = true;
            }
            Action::Toggle => {
                self.local = !self.local;
                self.dirty = true;
                self.pulse = None;
                self.planned = None;
                self.refresh = true;
            }
            Action::Order => {
                self.order = self.order.next();
                self.point = None;
                if self.order == Order::Objects && self.centre.is_some_and(|c| !c.local()) {
                    self.order = Order::Remnants;
                }
                self.pinned = false;
                self.detail = false;
                self.dirty = true;
                self.planned = None;
                self.refresh = true;
            }
            Action::Radius => {
                self.near = !self.near;
                self.reset();
            }
            Action::Zoom => {
                if self
                    .focus()
                    .is_some_and(|t| matches!(t.source, Source::Soil(_)))
                {
                    self.detail = !self.detail;
                    self.pinned = true;
                    self.planned = None;
                }
            }
            Action::Route if !self.detail && self.centre.is_some_and(Centre::local) => {
                self.refresh = true;
                self.request_route = self.planned.take().is_none();
            }
            Action::Pick(i) => self.pick(i),
            Action::Prev if n > 1 => self.pick((self.index() + n - 1) % n),
            Action::Next if n > 1 => self.pick((self.index() + 1) % n),
            _ => {}
        }
    }
    fn warn(&mut self, msg: String) {
        if self.issue.as_ref() != Some(&msg) {
            warn!("Frostspuren: {msg}");
            self.issue = Some(msg);
        }
    }
}

fn is_open(world: &World) -> bool {
    world
        .get_resource::<GlobalMapUi>()
        .is_some_and(GlobalMapUi::is_open)
}
fn active_foot(world: &World, p: &NativeSessionPlay) -> bool {
    !p.bridge.station_solo_pending()
        && !p.bridge.local_split_selected()
        && !world
            .get_resource::<native_fleet::NativeFleetFrame>()
            .zip(world.get_resource::<fleet::Fleet>())
            .is_some_and(|(gate, fleet)| {
                gate.owns_seat(p, fleet) || (gate.is_active(p) && fleet.garage_open())
            })
}
fn keyboard(world: &World) -> Option<&ControlSettings> {
    world.get_resource::<ControlSettings>().filter(|s| {
        s.allows_keyboard()
            && !s.blocked()
            && !world
                .get_resource::<NativeControlGate>()
                .is_some_and(NativeControlGate::blocked)
    })
}
fn shortcut(settings: &ControlSettings) -> bool {
    !ControlAction::ALL.into_iter().any(|a| {
        (a.context() == ControlContext::Foot
            || matches!(
                a,
                ControlAction::MenuBack | ControlAction::FleetBoard | ControlAction::FleetGarage
            ))
            && settings
                .keys(a)
                .contains(&KeyboardBinding::Key(KeyCode::KeyV))
    })
}
fn available(world: &World) -> bool {
    world
        .get_resource::<cozy_menu::FieldState>()
        .is_some_and(|s| s.is_hidden())
        && world.get_resource::<NativeSessionPlay>().is_some_and(|p| {
            active_foot(world, p)
                && !p.shop
                && !p.fatal_visual
                && p.history_ready
                && p.snow_ready
                && !p.bridge.hd_network_quarantined()
                && session::confirmed(&p.bridge).is_some()
        })
}

fn input(world: &mut World) {
    let Ok(w) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
    else {
        return;
    };
    if !w.focused || !available(world) {
        return;
    }
    let open = is_open(world);
    let scale = world.resource::<UiScale>().0;
    let size = w.size() / scale;
    let ui = world.resource::<Page>();
    let local = open && ui.open;
    let pointer = proof::pointer(world)
        .or_else(|| w.cursor_position())
        .map(|p| p / scale);
    let hover = pointer.and_then(|p| ui.hit(size, p));
    let buttons = world.resource::<ButtonInput<MouseButton>>();
    let left = buttons.just_pressed(MouseButton::Left);
    let right = buttons.just_pressed(MouseButton::Right);
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let Some(settings) = keyboard(world) else {
        return;
    };
    if settings.just_pressed(ControlAction::OpenMap, keys, buttons)
        || settings.just_pressed(ControlAction::OpenJournal, keys, buttons)
        || settings.just_pressed(ControlAction::OpenShop, keys, buttons)
        || settings.just_pressed(
            if open {
                ControlAction::MenuBack
            } else {
                ControlAction::Pause
            },
            keys,
            buttons,
        )
        || world
            .get_resource::<bevy::input_focus::InputFocus>()
            .and_then(|f| f.get())
            .is_some_and(|e| world.get::<bevy::text::EditableText>(e).is_some())
    {
        return;
    }
    if !open
        && world
            .get_resource::<native_interface::NativeMapFrame>()
            .is_some_and(|f| f.blocks_input())
    {
        return;
    }
    let from_key = if shortcut(settings)
        && keys.just_pressed(KeyCode::KeyV)
        && (open || world.resource::<Pilot>().captured)
    {
        Some(Action::Toggle)
    } else if local {
        [
            (KeyCode::Tab, Action::Order),
            (KeyCode::KeyN, Action::Radius),
            (KeyCode::KeyO, Action::Area),
            (KeyCode::KeyZ, Action::Zoom),
            (KeyCode::KeyR, Action::Route),
            (KeyCode::ArrowUp, Action::Prev),
            (KeyCode::ArrowDown, Action::Next),
            (KeyCode::ArrowLeft, Action::Prev),
            (KeyCode::ArrowRight, Action::Next),
        ]
        .into_iter()
        .find(|(k, a)| keys.just_pressed(*k) && ui.enabled(*a))
        .map(|(_, a)| a)
    } else {
        None
    };
    let clicked = open && left && !right;
    let action = from_key.or(if clicked { hover } else { None });
    let pixel = pointer.and_then(|p| ui.lens_pixel(size, p));
    let sight = pixel
        .filter(|_| clicked && action.is_none() && local)
        .and_then(|at| {
            let scanner = world.resource::<Scanner>();
            let bridge = &world.resource::<NativeSessionPlay>().bridge;
            let surface = session::confirmed(bridge)?;
            let scan = scanner.survey.as_ref()?.read(bridge)?;
            let chart = scanner.chart.as_ref().filter(|v| v.ready())?;
            let cell = chart.view.lens_cell(surface, at)?;
            let (sector, _, _) = scan.point(surface, cell)?;
            Some((cell, Key::Ground(sector.id)))
        });
    if open && (local || hover.is_some()) && (left || right) {
        // Consume only these map click edges before E265 pings. The existing
        // controller still sees held buttons and performs its release gate.
        let mut b = world.resource_mut::<ButtonInput<MouseButton>>();
        b.clear_just_pressed(MouseButton::Left);
        b.clear_just_pressed(MouseButton::Right);
    }
    let mut state = world.resource_mut::<Scanner>();
    if !open || from_key.is_some() {
        state.pointer_active = false;
    } else if left
        || state
            .previous_pointer
            .zip(pointer)
            .is_some_and(|(a, b)| a.distance_squared(b) > 0.25)
    {
        state.pointer_active = true;
    }
    state.previous_pointer = pointer;
    state.hover = if state.pointer_active { hover } else { None };
    state.lens_pointer = if state.pointer_active { pixel } else { None };
    if let Some((cell, key)) = sight {
        state.point = Some(cell);
        state.point_cleared = false;
        state.selected = Some(key);
        state.pinned = true;
        state.dirty = true;
        state.planned = None;
    }
    if let Some(a) = action {
        state.handle(open, a);
    }
}

/// E265's backdrop, camera, M/Esc controller, story read and input ownership
/// remain in place. Only its paper panel is covered by the local page.
fn panel(world: &mut World, state: &mut Scanner, hide: bool) {
    let id = world.get_resource::<GlobalMapUi>().and_then(|ui| {
        world
            .get::<ChildOf>(ui.map_image_entity())
            .map(ChildOf::parent)
    });
    if let Some((entity, previous)) = state.paused {
        if hide && Some(entity) == id {
            return;
        }
        if let Some(mut v) = world.get_mut::<Visibility>(entity) {
            if *v == Visibility::Hidden {
                *v = previous;
            }
        }
        state.paused = None;
    }
    if hide
        && let Some(e) = id
        && let Some(mut v) = world.get_mut::<Visibility>(e)
    {
        state.paused = Some((e, *v));
        *v = Visibility::Hidden;
    }
}

struct Status {
    pulse: bool,
    map_open: bool,
    local: bool,
    settled: bool,
    rows: usize,
    chart: bool,
    detail: bool,
    route: usize,
    visible: bool,
}
fn status(world: &World) -> Status {
    let p = world.resource::<Page>();
    let s = world.resource::<Scanner>();
    let pulse = world.resource::<pulse::Echo>().active;
    Status {
        pulse,
        map_open: p.map,
        local: p.open,
        settled: s.list.settled,
        rows: s.list.rows.len(),
        chart: p.chart,
        detail: p.detail,
        route: p.route_count,
        visible: (pulse || p.map)
            && world
                .resource::<Art>()
                .ready(world.resource::<AssetServer>()),
    }
}

fn update(world: &mut World, contacts: &mut bevy::ecs::system::SystemState<SceneContactQuery>) {
    if world.contains_resource::<NativeSessionPlay>() {
        world.resource_scope(|world, mut play: Mut<NativeSessionPlay>| drain_external(world, &mut play));
    }
    let focused = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .is_ok_and(|w| w.focused);
    let ok = focused && available(world);
    let open = ok && is_open(world);
    let art = world
        .resource::<Art>()
        .ready(world.resource::<AssetServer>());
    world.resource_scope(|world, mut state: Mut<Scanner>| {
        let lang = native_language::selected(world);
        let mut page = Page {
            map: open && keyboard(world).is_some(),
            lang,
            hover: state.hover,
            shortcut: open && keyboard(world).is_some_and(shortcut),
            ..default()
        };
        let mut echo = pulse::Echo::default();
        if !ok {
            state.local = false;
            state.pulse = None;
            state.reset();
            state.centre = None;
            state.next_area = false;
            state.frame = None;
        } else if !open {
            if state.local {
                // Closing the map presents one brief bearing, without changing
                // the base controller's movement or release decision.
                state.local = false;
                state.pulse = Some(0.);
                state.planned = None;
                state.request_route = false;
            }
            if state.pulse.is_some_and(pulse::finished) {
                state.pulse = None;
            }
        } else {
            state.pulse = None;
        }
        let mut pixels = None;
        if art && ok && (state.local || state.pulse.is_some()) {
            let start = proof::start(world);
            let result = state.project(world, contacts, &mut page, &mut echo, &mut pixels);
            proof::end(world, start);
            if let Err(message) = result {
                state.reset();
                state.frame = None;
                state.centre = None;
                state.warn(message);
                page.open = false;
                state.local = false;
                state.pulse = None;
                echo = default();
            }
        }
        if let Some(data) = pixels {
            let handle = world.resource::<Art>().map.id();
            if let Some(mut texture) = world.resource_mut::<Assets<Image>>().get_mut(handle) {
                texture.data = Some(data);
            } else {
                state.warn("missing local map texture".into());
                page.chart = false;
            }
        }
        if let Some(t) = &mut state.pulse {
            *t += world.resource::<Time>().delta_secs();
        }
        panel(world, &mut state, open && page.open);
        world.resource_mut::<Page>().set_if_neq(page);
        world.resource_mut::<pulse::Echo>().set_if_neq(echo);
    });
}

fn direct_pulse(play: &NativeSessionPlay) -> Option<preview_economy::HeatPulse> {
    if play.bridge.role() == SessionRole::Guest {
        let (_, t, offer) = play.controls.guest_equipped_tool(&play.bridge)?;
        return matches!(&t.effect, preview_economy::ForestHeatEffect::Direct).then_some(
            preview_economy::HeatPulse {
                reach_m: offer.reach_m,
                radius_m: offer.radius_m,
                budget_m2: offer.budget_m2,
            },
        );
    }
    let owner = play.bridge.economy()?;
    owner
        .server_pulse_profile(owner.selected_index())
        .map(|(pulse, _)| pulse)
}

fn equipment(play: &NativeSessionPlay) -> (Option<&preview_economy::ForestTool>, Option<ToolRate>) {
    if play.bridge.role() == SessionRole::Guest {
        if let Some((_, tool, spec)) = play.controls.guest_equipped_tool(&play.bridge) {
            return (Some(tool), ToolRate::new(spec.budget_m2, spec.step_s));
        }
        return (play.controls.guest_idle_tool(&play.bridge), None);
    }
    let Some(e) = play.bridge.economy() else {
        return (None, None);
    };
    (Some(e.selected()), ToolRate::from_owner(e))
}

impl Scanner {
    fn project(
        &mut self,
        world: &World,
        contacts: &mut bevy::ecs::system::SystemState<SceneContactQuery>,
        page: &mut Page,
        echo: &mut pulse::Echo,
        pixels: &mut Option<Vec<u8>>,
    ) -> Result<(), String> {
        let play = world.resource::<NativeSessionPlay>();
        let pilot = world.resource::<Pilot>();
        let view = world.resource::<WorldView>();
        let decor = world
            .get_resource::<GlobalDecorBridge>()
            .ok_or("no current decor bridge")?;
        let bridge = &play.bridge;
        let surface = session::confirmed(bridge).ok_or("confirmation unavailable")?;
        let body = play
            .controls
            .hud(bridge)?
            .confirmed_local_pose
            .ok_or("no confirmed player pose")?;
        let pose = MapPlayerPose::new(
            DVec3::from_array(body.foot_body),
            DVec3::from_array(body.heading),
        )?;
        let radius = self.radius();
        let depth = bridge.runtime().snow_depth_m();
        let (tool, rate) = equipment(play);
        let stamp = decor.applied_presentation();
        let shifted = self.last_pose.is_some_and(|p| p != pose);
        let moved = self
            .last_pose
            .is_some_and(|p| p.direction != pose.direction);
        let mut centre = self.centre.unwrap_or(Centre::here(pose));
        if self.local {
            let available = if bridge.role() == SessionRole::Guest {
                bridge.guest_story_view().map(|s| s.last_source_sequence())
            } else {
                bridge.story().map(|s| s.last_source_sequence())
            };
            let adapter = play.map_adapter.as_ref().ok_or("E265 map unavailable")?;
            if available.is_none() || available != bridge.source_sequence() {
                return Err("E265 story is not on the current frost frontier".into());
            }
            if self
                .frame
                .as_ref()
                .is_none_or(|f| Some(f.source_sequence) != available || f.player != pose)
                || self.survey.as_ref().is_none_or(|s| !s.is_current(bridge))
            {
                self.frame = session::map_frame(adapter, bridge, pose);
            }
            let frame = self
                .frame
                .as_ref()
                .ok_or("missing current E265 map frame")?;
            let pin = world
                .get_resource::<GlobalMapUi>()
                .and_then(|u| u.local_ping())
                .map(|p| p.direction());
            centre = if self.next_area {
                self.next_area = false;
                Centre::next(centre.scope, frame, pin, surface)?
            } else {
                Centre::resolve(centre.scope, frame, pin, surface).unwrap_or(Centre::here(pose))
            };
        } else if self.pulse == Some(0.) && centre.local() {
            centre = Centre::here(pose);
        }
        let old = self.survey.as_ref().and_then(|s| s.read(bridge));
        if old.is_none_or(|s| {
            s.radius_m() != radius || s.center().distance_squared(centre.point) > 1e-20
        }) || self.centre.is_some_and(|c| c.scope != centre.scope)
        {
            self.reset();
            self.survey = Some(Survey::new(bridge, centre.point, radius)?);
        }
        self.centre = Some(centre);
        if !centre.local() && self.order == Order::Objects {
            self.order = Order::Remnants;
            self.dirty = true;
        }
        if stamp != self.stamp || self.pulse == Some(0.) {
            self.sight.clear();
        }
        if stamp != self.stamp || shifted {
            self.stamp = stamp;
            self.chart = None;
            self.planned = None;
        }
        self.last_pose = Some(pose);
        let pinned_cell = match self.focus().map(|t| t.source) {
            Some(Source::Soil(p)) if self.pinned && p.exact.is_some() => Some(p.cell),
            _ => None,
        };
        let survey = self.survey.as_mut().expect("confirmed survey");
        let work = survey.step(bridge)?;
        let scan = survey.read(bridge).ok_or("lost E243 frontier")?;
        self.work_frames = self.work_frames.wrapping_add(1);

        let read = bridge.confirmed_object_read();
        let current = read.and_then(|m| m.presentation_stamp());
        let published = centre.local()
            && play.object_scene_frame == Some(pilot.frame)
            && current.is_some()
            && current == play.object_stamp
            && play.object_guest_session == bridge.guest_session()
            && view.center.is_some()
            && (bridge.role() != SessionRole::Guest
                || play.guest_camera_frame == Some(pilot.frame))
            && world
                .get_resource::<GlobalStreamRender>()
                .is_some_and(|s| s.observers_ready());
        let ready=published&&tool.is_some_and(|t|t.supported)&&world.get_resource::<GlobalStreamRender>().is_some_and(|stream|
            normal_body_current(play,pilot,stream,Some(decor),
                world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),
                world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
                world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),
                world.get_resource::<native_fleet::NativeFleetOriginals>()));
        let mut issue = None;
        let before = self.objects.signature();
        if let (Some(tool), Some(read)) = (tool.filter(|_| ready), read) {
            let aim = global_object_heat::BodyHeatAim {
                frame: pilot.frame,
                origin: DVec3::from_array(body.camera_origin),
                forward: DVec3::from_array(body.camera_forward),
                eye_height_m: 0., // no bonus reach for an object
            };
            let scene = contacts
                .get(world)
                .map_err(|e| format!("scene contact query: {e:?}"))?;
            // One existing first-hit query on a probe frame. Other frames
            // validate the at-most-eight sites and their current bindings.
            let probe =
                self.work_frames % 4 == 1 || self.pulse == Some(0.) || self.order == Order::Objects;
            if let Some(Key::Object(id)) = self.selected {
                self.objects.keep_visible(id);
            }
            if self.pulse == Some(0.) {
                self.objects.request_aim();
            }
            if let Err(e) = self.objects.advance(
                world,
                &scene,
                &view.terrain,
                surface,
                read,
                tool,
                aim,
                depth,
                radius,
                probe,
            ) {
                self.objects.clear();
                issue = Some(e);
            }
        } else {
            self.objects.clear();
        }
        page.objects_ready = ready && issue.is_none();
        let rerank = self.dirty
            || self.list.settled != scan.complete()
            || self.list.limited != scan.limited()
            || work > 0 && (self.list.rows.is_empty() || self.work_frames.is_multiple_of(8));
        if rerank {
            self.ground = List::ground(scan, surface, pose, self.order);
            self.dirty = false;
        }
        if rerank || moved || before != self.objects.signature() {
            let mut list = self.ground.combine(
                scan,
                surface,
                &self.objects,
                pose,
                self.order,
                centre.local(),
            );
            list.describe(&self.list, decor.decor().residents());
            if let Some(cell) = self.point
                && list
                    .select_cell(scan, surface, pose, cell, centre.local())
                    .is_none()
            {
                self.point = None;
                // A paid change can be made by either player. A loss of
                // visibility or an out-of-range target is never a success.
                if pinned_cell == Some(cell) && surface.frost_cell(cell) == Some(0) {
                    self.pinned = false;
                    self.detail = false;
                    self.planned = None;
                    self.point_cleared = self.local || self.pulse.is_some_and(|t| t > 0.);
                    if self.point_cleared && !self.local {
                        self.pulse = Some(0.);
                    }
                }
            }
            if !self.pinned || !list.rows.iter().any(|t| Some(t.key()) == self.selected) {
                self.selected = list.rows.first().map(|t| t.key());
                self.pinned = false;
                self.detail = false;
            }
            if self
                .planned
                .as_ref()
                .is_some_and(|route| route.stops.iter().any(|t| !list.rows.contains(t)))
            {
                self.planned = None;
                self.refresh = true;
            }
            self.list = list;
        }
        if let Some(e) = issue {
            self.warn(e);
        }
        let l = page.lang;
        let target = self.focus();
        if !self.local {
            let elapsed = self.pulse.unwrap_or_default();
            let mut at = target.and_then(|t| t.body(surface, &view.terrain, depth).map(|p| (t, p)));
            let mut advice = Advice::Bearing;
            if let Some((t, _)) = at
                && matches!(t.source,Source::Soil(p) if p.detail)
                && centre.local()
                && !self.point_cleared
                && page.objects_ready
                && body.grounded
                && let (Some(tool), Some(pulse)) = (tool, direct_pulse(play))
            {
                let scene = contacts
                    .get(world)
                    .map_err(|e| format!("ground contact query: {e:?}"))?;
                let aim = global_object_heat::BodyHeatAim {
                    frame: pilot.frame,
                    origin: DVec3::from_array(body.camera_origin),
                    forward: DVec3::from_array(body.camera_forward),
                    eye_height_m: walk::standing_height(world, play, &body),
                };
                let q = restscanner::sight::Query {
                    world,
                    scene: &scene,
                    terrain: &view.terrain,
                    surface,
                    tool,
                    pulse,
                    aim,
                    depth_m: depth,
                    max_pitch_rad: bridge.runtime().settings().max_pitch_rad,
                };
                match self.sight.step(q, t, self.objects.last_work().rays == 0) {
                    Ok(found) => {
                        advice = found;
                        if let Advice::Contact { point, .. } = found {
                            at = Some((t, point));
                        }
                    }
                    Err(e) => {
                        self.sight.clear();
                        self.warn(e);
                        advice = Advice::CheckAngle;
                    }
                }
            } else {
                self.sight.clear();
            }
            let map = keyboard(world).map(|s| {
                if l == locale::Language::En {
                    s.label_en(ControlAction::OpenMap, BindingDevice::KeyboardMouse)
                } else {
                    s.label(ControlAction::OpenMap, BindingDevice::KeyboardMouse)
                }
            });
            *echo = pulse::Echo::new(
                at,
                body,
                l,
                elapsed,
                world.resource::<cozy_menu::FieldState>().quiet,
                self.list.settled,
                self.list.limited,
                page.objects_ready,
                self.order,
                centre.local(),
                map,
            );
            echo.approach(advice, l);
            if self.point_cleared {
                echo.cell_cleared(l);
            }
            return Ok(());
        }
        let frame = self.frame.as_ref().ok_or("lost current story")?;
        let survey = self.survey.as_mut().expect("current survey");
        let focus = target.and_then(|t| match t.source {
            Source::Soil(p) if self.detail => Some((p.cell, survey.lens_revision())),
            _ => None,
        });
        self.detail = focus.is_some();
        let origin = centre.projection(pose).ok_or("invalid chart centre")?;
        let mut window =
            chart::View::new(origin, radius, surface, focus).ok_or("invalid chart viewport")?;
        window.remote = !centre.local();
        window.revision = if self.detail {
            survey.lens_revision()
        } else {
            survey.local_revision()
        };
        // An unsuccessful or unavailable route is also tied to its exact
        // collision frontier; don't retain a negative result after a change.
        if self.planned.as_ref().is_some_and(|hint| {
            let current = body.grounded.then(|| walk::current(world, play, pose, radius)).flatten();
            current != hint.stamp
        }) {
            self.planned = None;
            self.refresh = true;
        }
        if self.request_route {
            self.request_route = false;
            if self.list.settled && !self.detail && centre.local() {
                let check = body.grounded.then(|| walk::current(world, play, pose, radius)).flatten();
                let mut hint = PathHint {
                    path: vec![pose.direction],
                    stops: vec![],
                    distance_m: 0.,
                    stamp: check,
                };
                if body.grounded && check.is_some() {
                    let ground = self
                        .list
                        .rows
                        .iter()
                        .filter(|t| matches!(t.source, Source::Soil(_)))
                        .collect::<Vec<_>>();
                    let points = ground.iter().map(|t| t.dir).collect::<Vec<_>>();
                    for leg in walk::plan(world, play, pose, radius, &points) {
                        if let Some(bend) = leg.via {
                            hint.path.push(bend);
                        }
                        hint.stops.push(*ground[leg.target]);
                        hint.path.push(ground[leg.target].dir);
                        hint.distance_m += leg.distance_m;
                    }
                }
                if let Some(first) = hint.stops.first() {
                    self.selected = Some(first.key());
                    self.pinned = true;
                }
                self.planned = Some(hint);
                self.refresh = true;
            }
        }
        // Fit the chart to all checked bends as well as stops. Do not
        // change the search window or omit a stop on another results page.
        if let Some(plan) = &self.planned
            && !plan.stops.is_empty()
        {
            let far = plan
                .path
                .iter()
                .map(|&d| restscanner::survey::arc_m(pose.direction, d, surface.radius_m()))
                .fold(0., f64::max);
            window.window_m = (far * 1.35).min(radius).max(far);
        }
        if self.chart.as_ref().is_none_or(|c| c.view != window) {
            survey.watch(
                surface,
                self.detail
                    .then_some((window.pose.direction, window.window_m)),
            )?;
            self.chart = Some(chart::Chart::new(window));
        }
        page.scope = centre.scope;
        let drawn = self.chart.as_mut().expect("valid chart");
        self.refresh |= drawn.step(&view.terrain, surface, decor.decor().residents())?;
        if self.refresh && drawn.ready() {
            let path = self.planned.as_ref().map_or(&[][..], |p| p.path.as_slice());
            *pixels = Some(drawn.compose(path));
            self.refresh = false;
        }
        page.open = true;
        page.near = self.near;
        page.detail = self.detail;
        page.order = self.order;
        page.chart = drawn.ready();
        page.radius = format!(
            "{} {}",
            l.text("Radius", "Radius"),
            book::distance(l, window.window_m)
        );
        page.progress = match centre.scope {
            Scope::Here => book::progress(frame, l),
            Scope::Village(id) => frame
                .villages
                .iter()
                .find(|v| v.anchor.id.0 == id)
                .map(|v| {
                    format!(
                        "{} {id}   ·   {} {}",
                        l.text("Dorf", "Village"),
                        book::area(l, v.remaining.as_m2()),
                        l.text("übrig", "left")
                    )
                })
                .ok_or("lost E265 village")?,
            _ => format!(
                "{}   ·   {} {}",
                l.text("Waldplanet", "Forest planet"),
                book::area(l, frame.remaining.as_m2()),
                l.text("übrig", "left")
            ),
        };
        page.route = self.planned.is_some();
        page.route_count = self.planned.as_ref().map_or(0, |p| p.stops.len());
        page.route_checked = self.planned.as_ref().is_some_and(|p| p.stamp.is_some());
        page.footer = if self.point_cleared {
            l.text("Zielzelle frei", "Target cell clear").into()
        } else if self.detail {
            let at = self
                .lens_pointer
                .filter(|_| page.chart)
                .and_then(|p| window.lens_cell(surface, p));
            let amount = at.and_then(|cell| surface.frost_cell(cell));
            match (at, amount) {
                (Some(_), Some(0)) => l
                    .text(
                        "Schon frei · Ziel bleibt",
                        "Already clear · Target unchanged",
                    )
                    .into(),
                (Some(cell), Some(_))
                    if survey
                        .read(bridge)
                        .and_then(|scan| scan.point(surface, cell))
                        .is_none() =>
                {
                    l.text("Außerhalb der geprüften Fläche", "Outside surveyed area")
                        .into()
                }
                (Some(cell), Some(value)) if Some(cell) == self.point => format!(
                    "{}   ·   {value}/{} {}",
                    l.text("Zielzelle", "Target cell"),
                    thaw::FULL_FROST,
                    l.text("Frost", "frost")
                ),
                (Some(_), Some(value)) => format!(
                    "{value}/{} {}   ·   {}",
                    thaw::FULL_FROST,
                    l.text("Frost", "frost"),
                    l.text("Klick zum Anpeilen", "Click to aim")
                ),
                _ => l
                    .text(
                        "Eis anklicken, um eine Zelle anzupeilen",
                        "Click the ice to aim at one cell",
                    )
                    .into(),
            }
        } else if let Some(hint) = &self.planned {
            if hint.stops.is_empty() {
                l.text("Standort und Gelände prüfen", "Check position and terrain")
                    .into()
            } else {
                let ids = (1..=hint.stops.len())
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(" › ");
                format!(
                    "{}   ·   {} {}",
                    book::distance(l, hint.distance_m),
                    l.text("Folge", "Order"),
                    ids
                )
            }
        } else if let Some(Target {
            source: Source::Soil(p),
            ..
        }) = target
        {
            if let Some(area) = p.sector_m2 {
                format!(
                    "{} {}   ·   {}",
                    l.text("Sektor", "Sector"),
                    book::area(l, area),
                    l.text("Zeit bei idealem Treffer", "Ideal tool time")
                )
            } else {
                l.text("Sektor wird aktualisiert …", "Updating sector …")
                    .into()
            }
        } else if target.is_some() {
            l.text(
                "Peilung beim Schließen der Karte",
                "Bearing when the map closes",
            )
            .into()
        } else {
            String::new()
        };
        page.selected = self.index();
        page.fill(self.shown(), &self.list, rate, page.chart.then_some(window));
        Ok(())
    }
}
