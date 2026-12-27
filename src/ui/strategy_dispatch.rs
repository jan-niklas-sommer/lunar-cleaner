//! E211 real strategy controls on the live E210 MainCamera and automation
//! state. Right drag selects units; existing left drag/click remain camera
//! pan/field selection. No new camera, modal, player pose or input producer.
use crate::{
    automation::dispatch::{
        self as dispatch, DispatchCommand, DispatchRequest, DispatchResult, DispatchSnapshot,
        DispatchUnit, DispatchView, JobPhase, MAX_FIELDS, MAX_GROUP, UnitGroup,
    },
    input::{
        InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    net::sync::NetStatus,
    planet::{
        strategy_camera::{Output, Stage},
        strategy_camera_runtime::{StrategyCameraRuntime, StrategyCameraSet},
        surface_query::DepthSurface,
    },
    planet_map::PlanetMap,
    preferences::{LocalLanguage, Preferences},
    session::{
        GameState, LocalPlayer, Outbox, Role, RoundSetup, SnapshotEpoch,
        types::{ActionKind, HexId, PlayerId},
    },
};
use bevy::{
    ecs::{hierarchy::ChildSpawnerCommands, world::CommandQueue},
    input_focus::tab_navigation::TabIndex,
    math::DVec2,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use std::collections::{BTreeMap, BTreeSet};
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(126, 65, 41);
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchInputClaim(pub bool);
impl DispatchInputClaim {
    pub fn claims_map_select(self) -> bool {
        self.0
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Assign,
    Pause,
    Resume,
    Recall,
}
impl Mode {
    fn next(self) -> Option<Self> {
        match self {
            Self::Assign => Some(Self::Pause),
            Self::Pause => Some(Self::Resume),
            Self::Resume => Some(Self::Recall),
            Self::Recall => None,
        }
    }
    fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::Assign => l.text("Arbeit zuweisen", "Assign work"),
            Self::Pause => l.text("Pausieren", "Pause"),
            Self::Resume => l.text("Fortsetzen", "Resume"),
            Self::Recall => l.text("Auftrag zurückrufen", "Recall order"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiAction {
    Add,
    Priority,
    Ring,
    ClearFields,
    ClearUnits,
    Group,
    Command(Mode),
}
#[derive(Component, Clone, Copy)]
struct Control(UiAction);
#[derive(Resource)]
struct DispatchLocal {
    epoch: Option<u64>,
    selected: BTreeSet<DispatchUnit>,
    fields: Vec<HexId>,
    group: UnitGroup,
    controller: bool,
    mode: Mode,
    drag: Option<(Vec2, Vec2)>,
    action: Option<UiAction>,
    notice: Notice,
    last_visibility: f64,
    visible: BTreeSet<DispatchUnit>,
}
impl Default for DispatchLocal {
    fn default() -> Self {
        Self {
            epoch: None,
            selected: BTreeSet::new(),
            fields: Vec::new(),
            group: UnitGroup::All,
            controller: false,
            mode: Mode::Assign,
            drag: None,
            action: None,
            notice: Notice::None,
            last_visibility: -1.,
            visible: BTreeSet::new(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Notice {
    #[default]
    None,
    NoVisibleUnit,
    NoField,
    FieldBehind,
    Sent,
    Disconnected,
    FieldLimit,
}
impl Notice {
    fn label(self, l: LocalLanguage) -> Option<&'static str> {
        Some(match self {
            Self::None => return None,
            Self::NoVisibleUnit => l.text(
                "Keine sichtbare ausgewählte Maschine.",
                "No selected machine is visible.",
            ),
            Self::NoField => l.text(
                "Wähle zuerst ein Feld auf der sichtbaren Kugelseite.",
                "Select a field on the visible side first.",
            ),
            Self::FieldBehind => l.text(
                "Prioritätsfeld außerhalb der aktuellen Sicht; dreh die Kugel oder entferne es.",
                "Priority field left this view; rotate or remove it.",
            ),
            Self::Sent => l.text(
                "An Host gesendet – tatsächliche Bestätigung folgt.",
                "Sent to host – waiting for actual confirmation.",
            ),
            Self::Disconnected => l.text(
                "Kein bestätigter Spieler/Host verbunden.",
                "No confirmed player/host connection.",
            ),
            Self::FieldLimit => l.text(
                "Maximal 24 priorisierte Felder je Gruppe.",
                "At most 24 priority fields per group.",
            ),
        })
    }
}
#[derive(Component)]
struct DispatchPanel {
    key: PanelKey,
}
#[derive(Clone, Debug, PartialEq)]
struct PanelKey {
    epoch: u64,
    camera: Entity,
    l: LocalLanguage,
    actor: PlayerId,
    units: Vec<DispatchUnit>,
    visible: usize,
    fields: Vec<HexId>,
    group: UnitGroup,
    controller: bool,
    mode: Mode,
    notice: Notice,
    snapshot: DispatchSnapshot,
    access: bool,
}
#[derive(Component)]
struct Marker(DispatchUnit);
#[derive(Component)]
struct DragOutline;

fn activate(
    event: On<Activate>,
    buttons: Query<&Control, Without<InteractionDisabled>>,
    mode: Res<InputMode>,
    mut ui: ResMut<DispatchLocal>,
    mut signals: ResMut<UiSignals>,
) {
    if *mode != InputMode::Map {
        return;
    }
    if let Ok(c) = buttons.get(event.entity) {
        ui.action = Some(c.0);
        signals.emit(UiSignal::Activate);
    }
}
fn access(world: &World, actor: PlayerId) -> bool {
    world.get_resource::<Role>().is_some_and(|r| {
        *r != Role::Guest || world.get_resource::<NetStatus>() == Some(&NetStatus::Connected)
    }) && world
        .get_resource::<crate::session::Players>()
        .and_then(|p| p.get(actor))
        .is_some_and(|p| p.connected)
}
fn group_name(g: UnitGroup, l: LocalLanguage) -> &'static str {
    match g {
        UnitGroup::All => l.text("Alle sichtbaren", "All visible"),
        UnitGroup::Robots => l.text("Roboter", "Robots"),
        UnitGroup::Helpers => l.text("Arbeitsfahrzeuge", "Worker vehicles"),
    }
}
fn group_cycle(g: UnitGroup, previous: bool) -> UnitGroup {
    match (g, previous) {
        (UnitGroup::All, false) | (UnitGroup::Helpers, true) => UnitGroup::Robots,
        (UnitGroup::Robots, false) | (UnitGroup::All, true) => UnitGroup::Helpers,
        _ => UnitGroup::All,
    }
}
fn norm(p: Vec2, view: Rect) -> DVec2 {
    ((p - view.min) / view.size()).as_dvec2()
}
fn actual_output(world: &World) -> Option<(Output, DispatchView, Rect)> {
    if world.get_resource::<InputMode>() != Some(&InputMode::Map)
        || world
            .get_resource::<State<GameState>>()
            .is_none_or(|s| *s.get() != GameState::Playing)
    {
        return None;
    }
    let out = world.get_resource::<StrategyCameraRuntime>()?.output()?;
    let epoch = world.get_resource::<SnapshotEpoch>()?.0;
    let actor = world.get_resource::<LocalPlayer>()?.0;
    if out.stage != Stage::Orbit || out.binding.epoch != epoch || out.binding.player != actor {
        return None;
    }
    let camera = world.get::<Camera>(out.binding.camera)?;
    if !camera.is_active {
        return None;
    }
    let rect = camera.logical_viewport_rect()?;
    let c = dispatch::read_context(world)?;
    let view = DispatchView::from_output(out, rect.size(), c.grid.radius())?;
    Some((out, view, rect))
}
fn over_ui(world: &mut World, cursor: Option<Vec2>) -> bool {
    let Some(cursor) = cursor else {
        return true;
    };
    let mut q = world.query::<(
        &ComputedNode,
        &UiGlobalTransform,
        &BackgroundColor,
        &InheritedVisibility,
    )>();
    q.iter(world).any(|(node, place, color, vis)| {
        vis.get() && color.0.alpha() > 0.1 && node.contains_point(*place, cursor)
    })
}
fn position(c: &dispatch::Context, id: DispatchUnit) -> Option<bevy::math::DVec3> {
    match id {
        DispatchUnit::Robot(id) => c.robots.all.get(&id).map(|r| r.pos),
        DispatchUnit::Vehicle(id) => c
            .fleet
            .all
            .get(&id)
            .filter(|v| {
                v.kind.is_worker()
                    && !matches!(v.driver, Some(crate::vehicles::fleet::Driver::Player(_)))
            })
            .map(|v| v.pos),
    }
}
fn choose_group(c: &dispatch::Context, view: DispatchView, ui: &mut DispatchLocal) {
    ui.selected = dispatch::select_visible(c, view, ui.group, DVec2::ZERO, DVec2::ONE)
        .into_iter()
        .map(|p| p.id)
        .collect();
    ui.visible = ui.selected.clone();
    ui.notice = if ui.selected.is_empty() {
        Notice::NoVisibleUnit
    } else {
        Notice::None
    };
}
fn add_field(
    c: &dispatch::Context,
    view: DispatchView,
    ui: &mut DispatchLocal,
    h: HexId,
    priority: bool,
) {
    if !dispatch::field_visible(c, view, h) || c.ice.is_complete(h) {
        ui.notice = Notice::NoField;
        return;
    }
    if priority {
        ui.fields.retain(|f| *f != h);
        ui.fields.insert(0, h);
        ui.fields.truncate(MAX_FIELDS);
    } else if !ui.fields.contains(&h) {
        if ui.fields.len() == MAX_FIELDS {
            ui.notice = Notice::FieldLimit;
            return;
        }
        ui.fields.push(h);
    }
    ui.notice = Notice::None;
}
fn make_request(
    c: &dispatch::Context,
    view: DispatchView,
    ui: &mut DispatchLocal,
    mode: Mode,
    selected_field: Option<HexId>,
) -> Option<DispatchRequest> {
    let surface = DepthSurface::new(c.grid, c.ice.volume()?);
    let units: Vec<_> = ui
        .selected
        .iter()
        .copied()
        .filter(|u| position(c, *u).is_some_and(|p| view.visible(&surface, p)))
        .take(MAX_GROUP)
        .collect();
    if units.is_empty() {
        ui.notice = Notice::NoVisibleUnit;
        return None;
    }
    // Never secretly dispatch a unit after the visible hemisphere changes.
    if units.len() != ui.selected.len() {
        ui.selected = units.iter().copied().collect();
        ui.visible = ui.selected.clone();
        ui.notice = Notice::NoVisibleUnit;
        return None;
    }
    let command = match mode {
        Mode::Assign => {
            let mut fields = ui.fields.clone();
            if fields.is_empty() {
                if let Some(h) = selected_field {
                    fields.push(h);
                }
            }
            if fields.is_empty() {
                ui.notice = Notice::NoField;
                return None;
            }
            if fields.iter().any(|h| !dispatch::field_visible(c, view, *h)) {
                ui.notice = Notice::FieldBehind;
                return None;
            }
            DispatchCommand::Assign { fields }
        }
        Mode::Pause => DispatchCommand::Pause,
        Mode::Resume => DispatchCommand::Resume,
        Mode::Recall => DispatchCommand::Recall,
    };
    ui.notice = Notice::Sent;
    Some(DispatchRequest {
        view,
        units,
        command,
    })
}
fn update_input(world: &mut World) {
    let Some((out, view, rect)) = actual_output(world) else {
        if let Some(mut l) = world.get_resource_mut::<DispatchLocal>() {
            *l = DispatchLocal::default();
        }
        world
            .resource_mut::<DispatchInputClaim>()
            .set_if_neq(DispatchInputClaim(false));
        return;
    };
    let window = {
        let mut q = world.query_filtered::<&Window, With<PrimaryWindow>>();
        q.iter(world)
            .next()
            .map(|w| (w.focused, w.cursor_position(), w.physical_cursor_position()))
    };
    let Some((focused, cursor, physical)) = window else {
        world
            .resource_mut::<DispatchInputClaim>()
            .set_if_neq(DispatchInputClaim(false));
        world.resource_mut::<DispatchLocal>().controller = false;
        return;
    };
    let over = over_ui(world, physical);
    let (right_down, right_edge, shift, j, h, k, l) = {
        let m = world.resource::<ButtonInput<MouseButton>>();
        let keys = world.resource::<ButtonInput<KeyCode>>();
        (
            m.pressed(MouseButton::Right),
            m.just_pressed(MouseButton::Right),
            keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
            keys.just_pressed(KeyCode::KeyJ),
            keys.just_pressed(KeyCode::KeyH),
            keys.just_pressed(KeyCode::KeyK),
            keys.just_pressed(KeyCode::KeyL),
        )
    };
    let pad = world
        .get_resource::<ControllerFrame>()
        .filter(|p| {
            p.current_for(out.binding.player, out.binding.epoch)
                && p.context == ControllerContext::Map
                && p.seat == out.live_owner.seat
        })
        .map(|p| {
            (
                p.device,
                p.pressed(ControlAction::MapPrevious),
                p.pressed(ControlAction::MapNext),
                p.pressed(ControlAction::MapMode),
                p.pressed(ControlAction::MapSelect)
                    && !p.pressed(ControlAction::Back)
                    && !p.pressed(ControlAction::MapHome),
            )
        });
    let selected_field = world.get_resource::<PlanetMap>().and_then(|m| m.selected);
    let now = world
        .get_resource::<Time<Real>>()
        .map_or(0., |t| t.elapsed_secs_f64());
    let allowed = access(world, out.binding.player);
    let mut send = None;
    let mut capture = false;
    world.resource_scope(|world, mut ui: Mut<DispatchLocal>| {
        if ui.epoch != Some(out.binding.epoch) {
            *ui = DispatchLocal {
                epoch: Some(out.binding.epoch),
                ..default()
            };
        }
        if !focused {
            ui.drag = None;
            ui.controller = false;
            ui.action = None;
            return;
        }
        let Some(c) = dispatch::read_context(world) else {
            return;
        };
        if right_edge
            && !over
            && let Some(p) = cursor.filter(|p| rect.contains(*p))
        {
            ui.drag = Some((p, p));
        }
        if let Some((start, _)) = ui.drag
            && (right_down)
        {
            if let Some(p) = cursor {
                ui.drag = Some((start, p.clamp(rect.min, rect.max)));
            }
        }
        if !right_down && let Some((start, end)) = ui.drag.take() {
            if !over && cursor.is_some() {
                let distance = start.distance(end);
                let (a, b) = if distance < 4. {
                    (start - Vec2::splat(18.), start + Vec2::splat(18.))
                } else {
                    (start.min(end), start.max(end))
                };
                let result = dispatch::select_visible(
                    &c,
                    view,
                    UnitGroup::All,
                    norm(a, rect),
                    norm(b, rect),
                );
                if !shift {
                    ui.selected.clear();
                }
                ui.selected.extend(result.into_iter().map(|p| p.id));
                while ui.selected.len() > MAX_GROUP {
                    if let Some(last) = ui.selected.last().copied() {
                        ui.selected.remove(&last);
                    }
                }
                ui.last_visibility = -1.;
                ui.controller = false;
                ui.notice = if ui.selected.is_empty() {
                    Notice::NoVisibleUnit
                } else {
                    Notice::None
                };
            }
        }
        if pad.is_none_or(|p| p.0.is_none()) {
            ui.controller = false;
        }
        if let Some((Some(_), previous, next, mode, commit)) = pad {
            let was = ui.controller;
            if previous || next {
                ui.controller = true;
                ui.group = group_cycle(ui.group, previous);
                choose_group(&c, view, &mut ui);
            }
            if mode {
                if !ui.controller {
                    ui.controller = true;
                    ui.mode = Mode::Assign;
                    choose_group(&c, view, &mut ui);
                } else if let Some(m) = ui.mode.next() {
                    ui.mode = m;
                } else {
                    ui.controller = false;
                    ui.mode = Mode::Assign;
                }
            }
            // A remains E210 field pick when group control was not active at
            // start of this frame; the root camera hook skips it only in the
            // established dispatch capture. Never issue two A operations.
            if was && ui.controller && commit {
                let m = ui.mode;
                ui.action = Some(UiAction::Command(m));
            }
        }
        if h {
            ui.action = Some(UiAction::Command(if shift {
                Mode::Recall
            } else {
                Mode::Assign
            }));
        } else if j {
            ui.action = Some(UiAction::Command(Mode::Pause));
        } else if k {
            ui.action = Some(UiAction::Command(Mode::Resume));
        } else if l {
            ui.action = Some(UiAction::Command(Mode::Recall));
        }
        if let Some(action) = ui.action.take() {
            match action {
                UiAction::Add => {
                    if let Some(h) = selected_field {
                        add_field(&c, view, &mut ui, h, false)
                    } else {
                        ui.notice = Notice::NoField
                    }
                }
                UiAction::Priority => {
                    if let Some(h) = selected_field {
                        add_field(&c, view, &mut ui, h, true)
                    } else {
                        ui.notice = Notice::NoField
                    }
                }
                UiAction::Ring => {
                    if let Some(h) = selected_field {
                        if (h.0 as usize) < c.grid.len() {
                            for f in std::iter::once(h).chain(c.grid.neighbors(h).iter().copied()) {
                                if dispatch::field_visible(&c, view, f) && !c.ice.is_complete(f) {
                                    add_field(&c, view, &mut ui, f, false);
                                }
                            }
                        }
                    } else {
                        ui.notice = Notice::NoField
                    }
                }
                UiAction::ClearFields => {
                    ui.fields.clear();
                    ui.notice = Notice::None;
                }
                UiAction::ClearUnits => {
                    ui.selected.clear();
                    ui.visible.clear();
                    ui.notice = Notice::None;
                }
                UiAction::Group => {
                    ui.group = group_cycle(ui.group, false);
                    choose_group(&c, view, &mut ui);
                }
                UiAction::Command(m) => {
                    if allowed {
                        send = make_request(&c, view, &mut ui, m, selected_field);
                    } else {
                        ui.notice = Notice::Disconnected;
                    }
                }
            }
        }
        if now - ui.last_visibility >= 0.35 || ui.last_visibility < 0. {
            if let Some(vol) = c.ice.volume() {
                let surface = DepthSurface::new(c.grid, vol);
                ui.visible = ui
                    .selected
                    .iter()
                    .copied()
                    .filter(|u| position(&c, *u).is_some_and(|p| view.visible(&surface, p)))
                    .collect();
                ui.last_visibility = now;
            }
        }
        capture = ui.controller;
    });
    world
        .resource_mut::<DispatchInputClaim>()
        .set_if_neq(DispatchInputClaim(capture));
    if let Some(request) = send {
        world
            .resource_mut::<Outbox>()
            .push(ActionKind::Dispatch { request });
    }
}
fn label_unit(u: DispatchUnit, l: LocalLanguage) -> String {
    match u {
        DispatchUnit::Robot(id) => format!("{} #{}", l.text("Roboter", "Robot"), id.0),
        DispatchUnit::Vehicle(id) => format!("{} #{}", l.text("Fahrzeug", "Vehicle"), id.0),
    }
}
fn result(r: DispatchResult, l: LocalLanguage) -> &'static str {
    match r {
        DispatchResult::Accepted => l.text("Ziel bestätigt", "Task accepted"),
        DispatchResult::Paused => l.text("Auftrag pausiert", "Job paused"),
        DispatchResult::Recalled => l.text(
            "Auftrag zurückgerufen (Abstellen vor Ort)",
            "Order recalled (park in place)",
        ),
        DispatchResult::Queued => l.text("Vorgemerkt", "Queued"),
        DispatchResult::Finished => l.text("Erledigt", "Completed"),
        DispatchResult::Stalled => l.text(
            "Kein realer Fortschritt – angehalten",
            "No real progress – stopped",
        ),
        DispatchResult::Unauthorized | DispatchResult::Stale => {
            l.text("Auftrag nicht bestätigt", "Request not confirmed")
        }
        DispatchResult::Invisible => l.text(
            "Nicht sichtbar / hinter der Kugel",
            "Not visible / behind globe",
        ),
        DispatchResult::InvalidTarget => l.text(
            "Feld nicht sichtbar oder ungültig",
            "Field not visible or invalid",
        ),
        DispatchResult::AlreadyCleared => l.text("Bereits frei", "Already cleared"),
        DispatchResult::UnknownUnit => l.text("Einheit fehlt", "Unit missing"),
        DispatchResult::HumanDriver => l.text("Spieler fährt selbst", "Player is driving"),
        DispatchResult::NoHelper => l.text("Kein freier Helfer", "No free helper"),
        DispatchResult::NoEnergy => l.text("Energie leer", "No energy"),
        DispatchResult::UnsafeTerrain => l.text(
            "Kein sicherer E109-Zugang bestätigt",
            "No safe E109 route confirmed",
        ),
        DispatchResult::NoDistinctField => l.text(
            "Weiteres eigenes Feld auswählen",
            "Choose another distinct field",
        ),
        DispatchResult::Conflict => l.text(
            "Anderer Auftrag hat Vorrang",
            "Another order took precedence",
        ),
        DispatchResult::NoJob => l.text("Kein Auftrag zum Ändern", "No editable job"),
        DispatchResult::Capacity => l.text("Dispositionslimit erreicht", "Dispatch limit reached"),
        DispatchResult::RejectedByOwner => l.text(
            "Vom echten Maschinenowner nicht umgesetzt",
            "Not applied by machine owner",
        ),
    }
}
fn button(
    p: &mut ChildSpawnerCommands,
    caption: impl Into<String>,
    action: UiAction,
    enabled: bool,
) {
    let style = if enabled {
        ButtonStyle::Secondary
    } else {
        ButtonStyle::Quiet
    };
    let mut row = p.spawn((
        Button,
        Control(action),
        WidgetKey(format!("dispatch:{action:?}")),
        theme::button_node(style),
    ));
    if enabled {
        row.insert(TabIndex(0));
    } else {
        row.insert(InteractionDisabled);
    }
    let caption = caption.into();
    row.with_children(|c| theme::button_content(c, caption, None, style));
}
fn render(p: &mut ChildSpawnerCommands, key: &PanelKey) {
    let l = key.l;
    theme::label(p, l.text("Einsatzleitung", "Dispatch"), TypeRole::Heading);
    theme::label_color(
        p,
        l.text(
            "Rechts ziehen: Maschinen auswählen. Links: Karte / Feld.",
            "Right drag: select machines. Left: map / field.",
        ),
        TypeRole::Caption,
        INK,
    );
    theme::label(
        p,
        format!(
            "{} / {} {}",
            key.visible,
            key.units.len(),
            l.text("sichtbar", "visible")
        ),
        TypeRole::Metric,
    );
    button(
        p,
        format!(
            "{}: {}",
            l.text("Gruppe", "Group"),
            group_name(key.group, l)
        ),
        UiAction::Group,
        key.access,
    );
    if key.controller {
        theme::label_color(
            p,
            format!(
                "{} · A: {}",
                l.text("Controllergruppe", "Controller group"),
                key.mode.label(l)
            ),
            TypeRole::Caption,
            INK,
        );
    }
    if key.fields.is_empty() {
        theme::label(
            p,
            l.text(
                "Priorität: aktuell gewähltes Feld",
                "Priority: currently selected field",
            ),
            TypeRole::Caption,
        );
    } else {
        theme::label(
            p,
            format!(
                "{}: {}",
                l.text("Priorität", "Priority"),
                key.fields
                    .iter()
                    .map(|h| format!("#{}", h.0))
                    .collect::<Vec<_>>()
                    .join(" → ")
            ),
            TypeRole::Caption,
        );
    }
    button(p, l.text("+ Feld", "+ Field"), UiAction::Add, key.access);
    button(
        p,
        l.text("Feld zuerst", "Field first"),
        UiAction::Priority,
        key.access,
    );
    button(
        p,
        l.text("+ Nachbarfelder", "+ Neighbour fields"),
        UiAction::Ring,
        key.access,
    );
    button(
        p,
        l.text("Felder leeren", "Clear fields"),
        UiAction::ClearFields,
        key.access && !key.fields.is_empty(),
    );
    for m in [Mode::Assign, Mode::Pause, Mode::Resume, Mode::Recall] {
        button(
            p,
            m.label(l),
            UiAction::Command(m),
            key.access && key.visible > 0 && key.visible == key.units.len(),
        );
    }
    button(
        p,
        l.text("Auswahl aufheben", "Clear selection"),
        UiAction::ClearUnits,
        !key.units.is_empty(),
    );
    theme::label(
        p,
        l.text(
            "H zuweisen · J Pause · K weiter · L Rückruf. Rückruf beendet Arbeit, kein Teleport.",
            "H assign · J pause · K resume · L recall. Recall withdraws work, no teleport.",
        ),
        TypeRole::Caption,
    );
    if let Some(n) = key.notice.label(l) {
        theme::label_color(
            p,
            n,
            TypeRole::Caption,
            if key.notice == Notice::Sent {
                INK
            } else {
                RUST
            },
        );
    }
    for u in &key.units {
        if let Some(job) = key.snapshot.jobs.get(u) {
            let phase = match job.phase {
                JobPhase::Active => l.text("Arbeit", "Working"),
                JobPhase::Paused => l.text("Pause", "Paused"),
                JobPhase::Waiting => l.text("Wartet", "Waiting"),
                JobPhase::Stalled => l.text("Blockiert", "Stalled"),
                JobPhase::Finished => l.text("Fertig", "Done"),
            };
            theme::label(
                p,
                format!(
                    "{} · {}{}",
                    label_unit(*u, l),
                    phase,
                    job.current.map_or(String::new(), |h| format!(" #{}", h.0))
                ),
                TypeRole::Caption,
            );
            if job.phase == JobPhase::Stalled || job.phase == JobPhase::Waiting {
                theme::label_color(p, result(job.status, l), TypeRole::Caption, RUST);
            }
        }
    }
    if let Some(r) = key.snapshot.receipts.get(&key.actor) {
        theme::label(p, l.text("Host-Antwort", "Host reply"), TypeRole::Body);
        for row in r.results.iter().take(MAX_GROUP) {
            theme::label(
                p,
                format!("{}: {}", label_unit(row.unit, l), result(row.result, l)),
                TypeRole::Caption,
            );
        }
    }
}
fn clear_ui(world: &mut World) {
    let ids: Vec<_> = {
        let mut q = world
            .query_filtered::<Entity, Or<(With<DispatchPanel>, With<Marker>, With<DragOutline>)>>();
        q.iter(world).collect()
    };
    for id in ids {
        let _ = world.despawn(id);
    }
}
fn draw(world: &mut World) {
    let Some((out, view, rect)) = actual_output(world) else {
        clear_ui(world);
        return;
    };
    let l = world
        .get_resource::<Preferences>()
        .map_or(LocalLanguage::De, |p| p.language);
    let u = world.resource::<DispatchLocal>();
    let snapshot = world
        .get_resource::<DispatchSnapshot>()
        .cloned()
        .unwrap_or_default();
    let key = PanelKey {
        epoch: out.binding.epoch,
        camera: out.binding.camera,
        l,
        actor: out.binding.player,
        units: u.selected.iter().copied().collect(),
        visible: u.visible.len(),
        fields: u.fields.clone(),
        group: u.group,
        controller: u.controller,
        mode: u.mode,
        notice: u.notice,
        snapshot,
        access: access(world, out.binding.player),
    };
    let visible = u.visible.clone();
    let drag = u.drag;
    let markers: Vec<_> = dispatch::read_context(world).map_or(Vec::new(), |c| {
        visible
            .iter()
            .filter_map(|u| {
                position(&c, *u)
                    .and_then(|p| view.project(p))
                    .map(|uv| (*u, rect.min + uv.as_vec2() * rect.size()))
            })
            .collect()
    });
    let panel = {
        let mut q = world.query::<(Entity, &DispatchPanel)>();
        q.iter(world).next().map(|(e, p)| (e, p.key.clone()))
    };
    if panel.as_ref().is_none_or(|(_, old)| *old != key) {
        if let Some((old, _)) = panel {
            let _ = world.despawn(old);
        }
        let mut queue = CommandQueue::default();
        {
            let mut cmd = Commands::new(&mut queue, world);
            cmd.spawn((
                DispatchPanel { key: key.clone() },
                UiTargetCamera(out.binding.camera),
                GlobalZIndex(24),
                DespawnOnExit(GameState::Playing),
                Node {
                    position_type: PositionType::Absolute,
                    right: px(12.),
                    top: px(12.),
                    bottom: px(12.),
                    width: px(292.),
                    max_width: percent(37.),
                    padding: UiRect::all(px(14.)),
                    border: UiRect::all(px(2.)),
                    border_radius: BorderRadius::all(px(16.)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                BackgroundColor(PAPER),
                BorderColor::all(INK),
            ))
            .with_children(|c| render(c, &key));
        }
        queue.apply(world);
    }
    let existing: BTreeMap<_, _> = {
        let mut q = world.query::<(Entity, &Marker)>();
        q.iter(world).map(|(e, m)| (m.0, e)).collect()
    };
    for (&u, &e) in &existing {
        if !markers.iter().any(|(id, _)| *id == u) {
            let _ = world.despawn(e);
        }
    }
    for (u, p) in markers {
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(p.x - 12.),
            top: px(p.y - 12.),
            width: px(24.),
            height: px(24.),
            border: UiRect::all(px(3.)),
            border_radius: BorderRadius::all(px(8.)),
            ..default()
        };
        if let Some(&e) = existing.get(&u) {
            world.get_mut::<Node>(e).unwrap().set_if_neq(node);
        } else {
            world.spawn((
                Marker(u),
                UiTargetCamera(out.binding.camera),
                GlobalZIndex(22),
                Pickable::IGNORE,
                DespawnOnExit(GameState::Playing),
                node,
                BorderColor::all(APRICOT),
            ));
        }
    }
    let outline = {
        let mut q = world.query_filtered::<Entity, With<DragOutline>>();
        q.iter(world).next()
    };
    if let Some((a, b)) = drag {
        let lo = a.min(b);
        let hi = a.max(b);
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(lo.x),
            top: px(lo.y),
            width: px((hi.x - lo.x).max(1.)),
            height: px((hi.y - lo.y).max(1.)),
            border: UiRect::all(px(2.)),
            ..default()
        };
        if let Some(e) = outline {
            world.get_mut::<Node>(e).unwrap().set_if_neq(node);
        } else {
            world.spawn((
                DragOutline,
                UiTargetCamera(out.binding.camera),
                GlobalZIndex(22),
                Pickable::IGNORE,
                DespawnOnExit(GameState::Playing),
                node,
                BorderColor::all(MINT),
                BackgroundColor(Color::srgba(0.35, 0.7, 0.55, 0.08)),
            ));
        }
    } else if let Some(e) = outline {
        let _ = world.despawn(e);
    }
}
fn reset(world: &mut World) {
    world.insert_resource(DispatchLocal::default());
    world.insert_resource(DispatchInputClaim::default());
    clear_ui(world);
}
pub struct StrategyDispatchUiPlugin;
impl Plugin for StrategyDispatchUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DispatchLocal>()
            .init_resource::<DispatchInputClaim>()
            .add_observer(activate)
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(
                Update,
                (update_input, draw)
                    .chain()
                    .after(StrategyCameraSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
