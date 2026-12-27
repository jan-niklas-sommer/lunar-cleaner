//! Native Lunex presentation + edit transaction. Register only in Studio example
//! or on explicit E121 adapter ownership. No live action map, save or OS input config.
use super::super::locale::{Catalog, Language, Value};
use super::model::*;
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    prelude::*,
    text::TextLayoutInfo,
    ui::{ComputedNode, InteractionDisabled, UiGlobalTransform},
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::{BTreeMap, VecDeque};

pub const SUPPLEMENT: &str = include_str!("labels.toml");
#[derive(Clone, Debug)]
pub struct TokenChoice {
    pub token: Token,
    pub de: String,
    pub en: String,
}
impl TokenChoice {
    pub fn new(device: Device, code: &str, de: &str, en: &str) -> Self {
        Self {
            token: Token::new(device, code),
            de: de.into(),
            en: en.into(),
        }
    }
    fn label(&self, lang: Language) -> &str {
        if lang == Language::De {
            &self.de
        } else {
            &self.en
        }
    }
}
struct Labels {
    core: Catalog,
    local: Catalog,
}
impl Labels {
    fn new() -> Result<Self, String> {
        let core = Catalog::proposals()?;
        let local = Catalog::parse(SUPPLEMENT)?;
        for m in local.messages() {
            if core.get(&m.key).is_ok() {
                return Err(format!("E181 duplicates E170 key {}", m.key));
            }
        }
        Ok(Self { core, local })
    }
    fn text(&self, key: &str, lang: Language) -> Result<String, String> {
        if self.local.get(key).is_ok() {
            self.local.text(key, lang)
        } else {
            self.core.text(key, lang)
        }
    }
    fn tr(&self, key: &str, lang: Language, args: &[(&str, Value<'_>)]) -> Result<String, String> {
        if self.local.get(key).is_ok() {
            self.local.render(key, lang, args)
        } else {
            self.core.render(key, lang, args)
        }
    }
}
/// Host-side E121 consumes a Proposal then validates its revision against the
/// live map. The Studio view does not mark its draft as persisted on Confirm.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResultEvent {
    Proposal(Proposal),
    Discarded,
    Back,
}
#[derive(Clone, Debug, Eq, PartialEq, Component)]
pub enum Action {
    Device(Device),
    Capture(Slot),
    Pick(Token),
    Swap,
    Abort,
    Clear,
    Reset,
    Back,
    Confirm,
    Discard,
    PrevPage,
    NextPage,
}
#[derive(Resource)]
pub struct BindingView {
    editor: BindingEditor,
    choices: Vec<TokenChoice>,
    labels: Labels,
    lang: Language,
    page: usize,
    discard_modal: bool,
    status: &'static str,
    seq: u64,
    result: Option<ResultEvent>,
    focus: Option<Action>,
}
const PER_PAGE: usize = 5;
impl BindingView {
    pub fn new(
        editor: BindingEditor,
        choices: Vec<TokenChoice>,
        lang: Language,
    ) -> Result<Self, String> {
        let labels = Labels::new()?;
        let mut token_index = BTreeMap::new();
        for c in &choices {
            if c.de.trim().is_empty()
                || c.en.trim().is_empty()
                || token_index.insert(c.token.clone(), ()).is_some()
            {
                return Err("duplicate or blank adapter token label".into());
            }
        }
        for a in editor.actions() {
            labels.text(&a.label_key, lang)?;
            labels.text(&a.group_key, lang)?;
            for device in Device::ALL {
                for alt in Alternative::ALL {
                    let s = Slot::new(&a.id, device, alt);
                    for t in [
                        editor.current(&s).map_err(|e| format!("{e:?}"))?,
                        a.defaults[device.index()][alt.index()].as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if !token_index.contains_key(t) {
                            return Err(format!("missing supplied label for {}", t.code));
                        }
                    }
                }
            }
        }
        Ok(Self {
            editor,
            choices,
            labels,
            lang,
            page: 0,
            discard_modal: false,
            status: "bindings.status.clean",
            seq: 0,
            result: None,
            focus: None,
        })
    }
    pub fn editor(&self) -> &BindingEditor {
        &self.editor
    }
    pub fn take_result(&mut self) -> Option<ResultEvent> {
        self.result.take()
    }
    pub fn sequence(&self) -> u64 {
        self.seq
    }
    pub fn status_key(&self) -> &str {
        self.status
    }
    pub fn discard_open(&self) -> bool {
        self.discard_modal
    }
    pub fn pages(&self) -> usize {
        self.editor.actions().len().div_ceil(PER_PAGE)
    }
    pub fn language(&self) -> Language {
        self.lang
    }
    pub fn set_language(&mut self, lang: Language) {
        if self.lang != lang {
            self.lang = lang;
            self.seq += 1
        }
    }
    pub fn token_label(&self, token: &Token) -> String {
        self.choices
            .iter()
            .find(|c| &c.token == token)
            .map(|c| c.label(self.lang).to_owned())
            .unwrap_or_else(|| format!("[{}]", token.code))
    }
    fn t(&self, k: &str) -> String {
        self.labels
            .text(k, self.lang)
            .unwrap_or_else(|e| panic!("{e}"))
    }
    fn tr(&self, k: &str, args: &[(&str, Value<'_>)]) -> String {
        self.labels
            .tr(k, self.lang, args)
            .unwrap_or_else(|e| panic!("{e}"))
    }
    fn action_label(&self, id: &str) -> String {
        self.editor
            .actions()
            .iter()
            .find(|r| r.id == id)
            .map(|r| self.t(&r.label_key))
            .unwrap_or_else(|| id.to_owned())
    }
    fn set_error(&mut self, e: EditError) {
        self.status = match e {
            EditError::RequiredBinding => "bindings.error.required",
            EditError::ConflictingDraft | EditError::ConflictPending => "bindings.error.conflicts",
            _ => "bindings.error.invalid",
        };
    }
    pub fn dispatch(&mut self, a: Action) {
        // Modal guards: stale UI events or a device switch cannot silently clear
        // a conflict or discard a draft. Use explicit Cancel first.
        if self.discard_modal && !matches!(a, Action::Discard | Action::Abort | Action::Back) {
            return;
        }
        if self.editor.pending().is_some()
            && !matches!(a, Action::Swap | Action::Abort | Action::Back)
        {
            return;
        }
        if self.editor.capture_slot().is_some()
            && self.editor.pending().is_none()
            && !matches!(
                a,
                Action::Pick(_) | Action::Abort | Action::Back | Action::Clear
            )
        {
            return;
        }
        self.focus = Some(a.clone());
        self.result = None;
        match a {
            Action::Device(d) => {
                self.editor.switch_device(d);
                self.status = if self.editor.dirty() {
                    "bindings.status.changed"
                } else {
                    "bindings.status.clean"
                };
            }
            Action::Capture(slot) => {
                if let Err(e) = self.editor.begin_capture(slot) {
                    self.set_error(e)
                } else {
                    self.focus = Some(Action::Abort);
                }
            }
            Action::Pick(token) => {
                if !self.choices.iter().any(|c| c.token == token) {
                    self.set_error(EditError::InvalidToken)
                } else {
                    match self.editor.offer(token) {
                        Ok(CaptureResult::Applied) => {
                            self.status = "bindings.status.capture_applied"
                        }
                        Ok(CaptureResult::NoChange) => self.status = "bindings.status.canceled",
                        Ok(CaptureResult::Conflict(_)) => {
                            self.focus = Some(Action::Abort);
                        }
                        Err(e) => self.set_error(e),
                    }
                }
            }
            Action::Swap => match self.editor.swap() {
                Ok(()) => self.status = "bindings.status.swap",
                Err(e) => self.set_error(e),
            },
            Action::Abort => {
                self.discard_modal = false;
                self.editor.abort_capture();
                self.status = "bindings.status.canceled";
            }
            Action::Clear => {
                if let Some(slot) = self.editor.capture_slot().cloned() {
                    match self.editor.clear(&slot) {
                        Ok(()) => self.status = "bindings.status.capture_applied",
                        Err(e) => self.set_error(e),
                    }
                }
            }
            Action::Reset => match self.editor.reset_device() {
                Ok(()) => self.status = "bindings.status.reset",
                Err(e) => self.set_error(e),
            },
            Action::Back => {
                if self.discard_modal || self.editor.capture_slot().is_some() {
                    self.discard_modal = false;
                    self.editor.abort_capture();
                    self.status = "bindings.status.canceled";
                } else if self.editor.dirty() {
                    self.discard_modal = true;
                    self.focus = Some(Action::Abort);
                } else {
                    self.result = Some(ResultEvent::Back)
                }
            }
            Action::Confirm => match self.editor.propose() {
                Ok(p) => {
                    self.status = if p.changes.is_empty() {
                        "bindings.status.none_submitted"
                    } else {
                        "bindings.status.submitted"
                    };
                    self.result = Some(ResultEvent::Proposal(p));
                }
                Err(e) => self.set_error(e),
            },
            Action::Discard => {
                if self.discard_modal {
                    self.editor.discard();
                    self.discard_modal = false;
                    self.status = "bindings.status.discarded";
                    self.result = Some(ResultEvent::Discarded);
                }
            }
            Action::PrevPage => self.page = self.page.saturating_sub(1),
            Action::NextPage => self.page = (self.page + 1).min(self.pages() - 1),
        };
        self.seq = self.seq.wrapping_add(1)
    }
}

/// Captured native input is the responsibility of the calling E121 adapter.
/// This message accepts already normalized tokens only while a capture is open.
#[derive(Message, Clone)]
pub struct InputCandidate(pub Token);
#[derive(Default, Resource)]
struct Queue(VecDeque<Action>);
#[derive(Resource, Default)]
struct Rendered(Option<u64>);
#[derive(Resource, Clone)]
pub struct Fonts {
    pub body: Handle<Font>,
    pub bold: Handle<Font>,
    pub mono: Handle<Font>,
}
#[derive(Component)]
pub struct BindingRoot;
#[derive(Component)]
pub struct LayoutShell;
#[derive(Component)]
pub struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
pub struct LabelCheck(pub String);
#[derive(Component)]
pub struct ControlCheck(pub String);
#[derive(Component, Clone, Copy)]
struct Paint {
    base: Color,
    focus: Color,
    disabled: bool,
}
const SURFACE: Color = Color::srgba(0.028, 0.063, 0.094, 0.97);
const CARD: Color = Color::srgba(0.067, 0.128, 0.172, 0.96);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.66, 0.77, 0.83);
const ICE: Color = Color::srgb(0.50, 0.86, 0.96);
const WARM: Color = Color::srgb(1.0, 0.69, 0.34);
const LINE: Color = Color::srgb(0.21, 0.38, 0.45);
const DANGER: Color = Color::srgb(1.0, 0.58, 0.50);
const DARK: Color = Color::srgb(0.055, 0.091, 0.11);
const DISABLED: Color = Color::srgb(0.095, 0.135, 0.16);
const DISABLED_INK: Color = Color::srgb(0.52, 0.60, 0.64);

pub struct BindingViewPlugin;
impl Plugin for BindingViewPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        // This is an opt-in standalone view. If the integrating caller uses
        // Lunex already, it should add the view systems after its own Lunex registration.
        // The caller registers UiLunexPlugins once.
        app.init_resource::<Queue>()
            .init_resource::<Rendered>()
            .add_message::<InputCandidate>()
            .add_observer(activate)
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    adapter_input,
                    apply_actions,
                    render,
                    restore_focus,
                    paint,
                    viewport,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute));
    }
}
fn setup(mut cmd: Commands, s: Res<AssetServer>) {
    cmd.insert_resource(Fonts {
        body: s.load("fonts/FiraSans-Regular.ttf"),
        bold: s.load("fonts/FiraSans-Bold.ttf"),
        mono: s.load("fonts/FiraMono-Medium.ttf"),
    });
    cmd.spawn((
        UiLayoutRoot::new_2d(),
        Dimension::from((853., 480.)),
        Viewport,
    ))
    .with_children(|root| {
        root.spawn((
            Bounds,
            UiLayout::boundary()
                .pos1(Ab(14.))
                .pos2(Rl(100.) - Ab(14.))
                .pack(),
        ));
    });
}
fn activate(
    event: On<Activate>,
    buttons: Query<&Action, Without<InteractionDisabled>>,
    mut q: ResMut<Queue>,
) {
    if let Ok(a) = buttons.get(event.entity) {
        q.0.push_back(a.clone());
    }
}
fn adapter_input(
    mut r: MessageReader<InputCandidate>,
    view: Res<BindingView>,
    mut q: ResMut<Queue>,
) {
    if view.editor.capture_slot().is_none() || view.editor.pending().is_some() {
        r.clear();
        return;
    }
    if let Some(input) = r.read().next() {
        q.0.push_back(Action::Pick(input.0.clone()));
    }
    r.clear();
}
fn apply_actions(mut q: ResMut<Queue>, mut view: ResMut<BindingView>) {
    // One UI activation per frame; flush stale extra activations after a modal rebuild.
    if let Some(a) = q.0.pop_front() {
        view.dispatch(a);
        q.0.clear();
    }
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    mut root: Query<&mut Dimension, With<Viewport>>,
) {
    if let (Ok(w), Ok(mut r)) = (w.single(), root.single_mut()) {
        **r = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(
    bounds: Query<&Dimension, With<Bounds>>,
    mut panels: Query<&mut Node, With<LayoutShell>>,
) {
    if let Ok(b) = bounds.single() {
        if b.x > 100. && b.y > 100. {
            for mut n in &mut panels {
                n.width = px(b.x.min(1120.));
                n.max_height = px(b.y);
            }
        }
    }
}
fn restore_focus(
    view: Res<BindingView>,
    mut focus: ResMut<InputFocus>,
    mut seen: Local<Option<u64>>,
    b: Query<(Entity, &Action), Without<InteractionDisabled>>,
) {
    if *seen == Some(view.seq) {
        return;
    }
    if let Some((e, _)) = b
        .iter()
        .find(|(_, a)| view.focus.as_ref() == Some(*a))
        .or_else(|| {
            b.iter()
                .find(|(_, a)| matches!(a, Action::Abort | Action::Confirm))
        })
        .or_else(|| b.iter().next())
    {
        focus.set(e, FocusCause::Navigated);
        *seen = Some(view.seq);
    }
}
fn paint(focus: Res<InputFocus>, mut q: Query<(Entity, &Paint, &mut BorderColor)>) {
    for (e, p, mut border) in &mut q {
        *border = BorderColor::all(if !p.disabled && focus.get() == Some(e) {
            p.focus
        } else {
            p.base
        });
    }
}
fn row() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(7.),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn col() -> Node {
    Node {
        min_width: px(0.),
        width: percent(100.),
        flex_direction: FlexDirection::Column,
        row_gap: px(5.),
        ..default()
    }
}
fn label(
    p: &mut ChildSpawnerCommands,
    f: &Fonts,
    s: impl Into<String>,
    size: f32,
    color: Color,
    bold: bool,
    wrap: bool,
) {
    let s = s.into();
    p.spawn((
        LabelCheck(s.clone()),
        Text::new(s),
        if wrap {
            TextLayout::default()
        } else {
            TextLayout::no_wrap()
        },
        TextFont::from_font_size(size).with_font(if bold {
            f.bold.clone()
        } else {
            f.body.clone()
        }),
        TextColor(color),
        Node {
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn mono(p: &mut ChildSpawnerCommands, f: &Fonts, s: impl Into<String>, size: f32, color: Color) {
    let s = s.into();
    p.spawn((
        LabelCheck(s.clone()),
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(f.mono.clone()),
        TextColor(color),
        Node {
            flex_shrink: 0.,
            ..default()
        },
    ));
}
#[derive(Clone, Copy)]
enum Style {
    Neutral,
    Primary,
    Selected,
    Danger,
    Keycap,
}
fn button(
    p: &mut ChildSpawnerCommands,
    f: &Fonts,
    s: impl Into<String>,
    a: Action,
    style: Style,
    disabled: bool,
    weight: bool,
) {
    let s = s.into();
    let (fill, border, ink) = if disabled {
        (DISABLED, Color::srgb(0.20, 0.27, 0.31), DISABLED_INK)
    } else {
        match style {
            Style::Primary => (WARM, WARM, DARK),
            Style::Selected => (Color::srgb(0.10, 0.27, 0.31), ICE, INK),
            Style::Danger => (Color::srgb(0.23, 0.10, 0.10), DANGER, INK),
            Style::Keycap => (Color::srgb(0.035, 0.08, 0.12), LINE, INK),
            Style::Neutral => (CARD, LINE, INK),
        }
    };
    let mut node = Node {
        min_height: px(if matches!(style, Style::Keycap) {
            31.
        } else {
            35.
        }),
        min_width: px(44.),
        padding: UiRect::axes(px(10.), px(5.)),
        border: UiRect::all(px(2.)),
        border_radius: BorderRadius::all(px(4.)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_shrink: 0.,
        ..default()
    };
    if weight {
        node.flex_grow = 1.;
        node.flex_basis = px(0.);
    }
    let mut b = p.spawn((
        Button,
        TabIndex(0),
        a,
        ControlCheck(s.clone()),
        node,
        BackgroundColor(fill),
        BorderColor::all(border),
        Paint {
            base: border,
            focus: if matches!(style, Style::Primary) {
                INK
            } else {
                WARM
            },
            disabled,
        },
    ));
    if disabled {
        b.insert(InteractionDisabled);
    }
    b.with_children(|c| label(c, f, s, 16., ink, false, false));
}
fn panel_card() -> Node {
    Node {
        width: percent(100.),
        flex_direction: FlexDirection::Column,
        row_gap: px(7.),
        padding: UiRect::all(px(14.)),
        border: UiRect::all(px(1.)),
        border_radius: BorderRadius::all(px(6.)),
        ..default()
    }
}
fn render(
    mut cmd: Commands,
    view: Res<BindingView>,
    fonts: Option<Res<Fonts>>,
    mut rendered: ResMut<Rendered>,
    roots: Query<Entity, With<BindingRoot>>,
) {
    let Some(f) = fonts else { return };
    if rendered.0 == Some(view.seq) {
        return;
    }
    rendered.0 = Some(view.seq);
    for e in &roots {
        cmd.entity(e).despawn();
    }
    cmd.spawn((
        BindingRoot,
        Node {
            width: percent(100.),
            height: percent(100.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ))
    .with_children(|p| {
        p.spawn((
            LayoutShell,
            TabGroup::default(),
            Node {
                width: px(825.),
                max_height: px(452.),
                flex_direction: FlexDirection::Column,
                row_gap: px(7.),
                padding: UiRect::all(px(12.)),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(8.)),
                ..default()
            },
            BackgroundColor(SURFACE),
            BorderColor::all(LINE),
        ))
        .with_children(|shell| {
            header(shell, &f, &view);
            if view.discard_modal {
                discard_dialog(shell, &f, &view)
            } else if let Some(c) = view.editor.pending() {
                conflict_dialog(shell, &f, &view, c)
            } else if let Some(s) = view.editor.capture_slot() {
                capture_dialog(shell, &f, &view, s)
            } else {
                table(shell, &f, &view);
            }
        });
    });
}
fn header(p: &mut ChildSpawnerCommands, f: &Fonts, v: &BindingView) {
    p.spawn(row()).with_children(|r| {
        r.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.,
            row_gap: px(1.),
            min_width: px(0.),
            ..default()
        })
        .with_children(|h| {
            mono(h, f, v.t("bindings.caption"), 12., ICE);
            label(h, f, v.t("bindings.title"), 27., INK, true, false);
        });
        let modal = v.discard_modal || v.editor.capture_slot().is_some();
        for (device, k) in [
            (Device::KeyboardMouse, "bindings.device.keyboard_mouse"),
            (Device::Controller, "bindings.device.controller"),
        ] {
            button(
                r,
                f,
                v.t(k),
                Action::Device(device),
                if v.editor.active_device() == device {
                    Style::Selected
                } else {
                    Style::Neutral
                },
                modal,
                false,
            );
        }
    });
}
fn table(p: &mut ChildSpawnerCommands, f: &Fonts, v: &BindingView) {
    let dup = v.editor.duplicate_slots();
    p.spawn(Node {
        width: percent(100.),
        column_gap: px(7.),
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|r| {
        r.spawn(Node {
            width: percent(42.),
            min_width: px(0.),
            ..default()
        })
        .with_children(|c| mono(c, f, v.t("bindings.column.action"), 12., ICE));
        r.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            ..default()
        })
        .with_children(|c| mono(c, f, v.t("bindings.column.primary"), 12., ICE));
        r.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            ..default()
        })
        .with_children(|c| mono(c, f, v.t("bindings.column.alternative"), 12., ICE));
    });
    let device = v.editor.active_device();
    for a in v
        .editor
        .actions()
        .iter()
        .skip(v.page * PER_PAGE)
        .take(PER_PAGE)
    {
        p.spawn((
            Node {
                width: percent(100.),
                min_height: px(36.),
                column_gap: px(7.),
                padding: UiRect::axes(px(6.), px(3.)),
                align_items: AlignItems::Center,
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(4.)),
                ..default()
            },
            BackgroundColor(CARD),
            BorderColor::all(LINE),
        ))
        .with_children(|r| {
            r.spawn(Node {
                width: percent(42.),
                min_width: px(0.),
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|name| {
                label(name, f, v.t(&a.label_key), 16., INK, true, false);
                mono(name, f, v.t(&a.group_key), 11., MUTED);
            });
            for alternative in Alternative::ALL {
                let slot = Slot::new(&a.id, device, alternative);
                let text = v
                    .editor
                    .current(&slot)
                    .ok()
                    .flatten()
                    .map(|t| v.token_label(t))
                    .unwrap_or_else(|| v.t("bindings.unbound"));
                button(
                    r,
                    f,
                    text,
                    Action::Capture(slot.clone()),
                    if dup.contains(&slot) {
                        Style::Danger
                    } else {
                        Style::Keycap
                    },
                    false,
                    true,
                );
            }
        });
    }
    p.spawn(row()).with_children(|r| {
        button(
            r,
            f,
            v.t("bindings.button.previous"),
            Action::PrevPage,
            Style::Neutral,
            v.page == 0,
            false,
        );
        mono(
            r,
            f,
            v.tr(
                "bindings.page",
                &[
                    ("page", Value::Int((v.page + 1) as i64)),
                    ("total", Value::Int(v.pages() as i64)),
                ],
            ),
            13.,
            ICE,
        );
        button(
            r,
            f,
            v.t("bindings.button.next"),
            Action::NextPage,
            Style::Neutral,
            v.page + 1 == v.pages(),
            false,
        );
        if !dup.is_empty() {
            label(
                r,
                f,
                v.t("bindings.error.conflicts"),
                14.,
                DANGER,
                false,
                false,
            );
        }
    });
    label(
        p,
        f,
        v.t(v.status),
        14.,
        if v.status.starts_with("bindings.error.") {
            DANGER
        } else if v.editor.dirty() {
            WARM
        } else {
            ICE
        },
        false,
        false,
    );
    p.spawn(row()).with_children(|r| {
        button(
            r,
            f,
            v.t("common.button.back"),
            Action::Back,
            Style::Neutral,
            false,
            false,
        );
        button(
            r,
            f,
            v.t("bindings.button.reset"),
            Action::Reset,
            Style::Neutral,
            false,
            false,
        );
        r.spawn(Node {
            flex_grow: 1.,
            ..default()
        });
        button(
            r,
            f,
            v.t("confirm.button.confirm"),
            Action::Confirm,
            Style::Primary,
            !dup.is_empty(),
            false,
        );
    });
}
fn capture_dialog(p: &mut ChildSpawnerCommands, f: &Fonts, v: &BindingView, s: &Slot) {
    let alt = v.t(if s.alternative == Alternative::Primary {
        "bindings.capture.primary"
    } else {
        "bindings.capture.alternative"
    });
    p.spawn((panel_card(), BackgroundColor(CARD), BorderColor::all(ICE)))
        .with_children(|card| {
            label(
                card,
                f,
                v.t("bindings.capture.title"),
                24.,
                INK,
                true,
                false,
            );
            let action = v.action_label(&s.action);
            label(
                card,
                f,
                v.tr(
                    "bindings.capture.action",
                    &[
                        ("action", Value::Text(&action)),
                        ("slot", Value::Text(&alt)),
                    ],
                ),
                18.,
                ICE,
                true,
                false,
            );
            label(
                card,
                f,
                v.t(if s.device == Device::KeyboardMouse {
                    "bindings.capture.keyboard_help"
                } else {
                    "bindings.capture.controller_help"
                }),
                16.,
                MUTED,
                false,
                true,
            );
            card.spawn(Node {
                width: percent(100.),
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(7.),
                row_gap: px(5.),
                ..default()
            })
            .with_children(|r| {
                for c in v.choices.iter().filter(|c| c.token.device == s.device) {
                    button(
                        r,
                        f,
                        c.label(v.lang),
                        Action::Pick(c.token.clone()),
                        Style::Keycap,
                        false,
                        false,
                    );
                }
            });
            if v.status.starts_with("bindings.error.") {
                label(card, f, v.t(v.status), 15., DANGER, false, true);
            }
            card.spawn(row()).with_children(|r| {
                button(
                    r,
                    f,
                    v.t("common.button.cancel"),
                    Action::Abort,
                    Style::Neutral,
                    false,
                    false,
                );
                button(
                    r,
                    f,
                    v.t("bindings.button.clear"),
                    Action::Clear,
                    Style::Danger,
                    false,
                    false,
                );
            });
        });
}
fn conflict_dialog(p: &mut ChildSpawnerCommands, f: &Fonts, v: &BindingView, c: &Conflict) {
    let target = v.action_label(&c.target.action);
    let others = c
        .others
        .iter()
        .map(|s| {
            format!(
                "{} · {}",
                v.action_label(&s.action),
                v.t(if s.alternative == Alternative::Primary {
                    "bindings.capture.primary"
                } else {
                    "bindings.capture.alternative"
                })
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let token = v.token_label(&c.candidate);
    p.spawn((
        panel_card(),
        BackgroundColor(CARD),
        BorderColor::all(DANGER),
    ))
    .with_children(|card| {
        mono(card, f, v.t("bindings.conflict.title"), 18., DANGER);
        label(
            card,
            f,
            v.tr(
                "bindings.conflict.detail",
                &[
                    ("input", Value::Raw(&token)),
                    ("action", Value::Text(&others)),
                ],
            ),
            20.,
            INK,
            true,
            true,
        );
        label(
            card,
            f,
            v.tr(
                "bindings.conflict.target",
                &[("action", Value::Text(&target))],
            ),
            18.,
            ICE,
            false,
            true,
        );
        label(
            card,
            f,
            v.t(if c.can_swap {
                "bindings.conflict.swap_help"
            } else {
                "bindings.conflict.blocked_help"
            }),
            16.,
            MUTED,
            false,
            true,
        );
        card.spawn(row()).with_children(|r| {
            button(
                r,
                f,
                v.t("common.button.cancel"),
                Action::Abort,
                Style::Neutral,
                false,
                false,
            );
            button(
                r,
                f,
                v.t("bindings.button.swap"),
                Action::Swap,
                Style::Primary,
                !c.can_swap,
                false,
            );
        });
    });
}
fn discard_dialog(p: &mut ChildSpawnerCommands, f: &Fonts, v: &BindingView) {
    p.spawn((
        panel_card(),
        BackgroundColor(CARD),
        BorderColor::all(DANGER),
    ))
    .with_children(|card| {
        label(
            card,
            f,
            v.t("bindings.discard.title"),
            24.,
            INK,
            true,
            false,
        );
        label(
            card,
            f,
            v.t("bindings.discard.help"),
            17.,
            MUTED,
            false,
            true,
        );
        card.spawn(row()).with_children(|r| {
            button(
                r,
                f,
                v.t("common.button.cancel"),
                Action::Abort,
                Style::Neutral,
                false,
                false,
            );
            button(
                r,
                f,
                v.t("bindings.button.discard"),
                Action::Discard,
                Style::Danger,
                false,
                false,
            );
        });
    });
}

/// Native geometry check used by the example review. Uses actual Bevy
/// physical text/button rectangles and loaded text layouts, not mock dimensions.
pub fn geometry_errors(
    shell: &Query<(&ComputedNode, &UiGlobalTransform), With<LayoutShell>>,
    text: &Query<(
        &LabelCheck,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: &Query<(&ControlCheck, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: &Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    window: &Window,
) -> Vec<String> {
    let mut errors = Vec::new();
    let Ok((n, pos)) = shell.single() else {
        return vec!["no unique layout shell".into()];
    };
    let ext = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let center = pos.affine().translation;
    let lo = (center - n.size() * 0.5).max(Vec2::ZERO);
    let hi = (center + n.size() * 0.5).min(ext);
    let fit = |min: Vec2, max: Vec2, lo: Vec2, hi: Vec2| {
        min.cmpge(lo - Vec2::splat(1.)).all() && max.cmple(hi + Vec2::splat(1.)).all()
    };
    if text.iter().count() == 0 || controls.iter().count() == 0 {
        return vec!["empty UI".into()];
    }
    for (t, n, info, p) in text {
        let min = p.affine().translation - n.size() * 0.5;
        if info.glyphs.is_empty() || !fit(min, min + n.size().max(info.size), lo, hi) {
            errors.push(format!("text outside shell: {}", t.0));
        }
    }
    for (t, n, p, cs) in controls {
        let min = p.affine().translation - n.size() * 0.5;
        let max = min + n.size();
        if !fit(min, max, lo, hi) {
            errors.push(format!("control outside shell: {}", t.0));
        }
        for &e in cs {
            if let Ok((child, at, info)) = children.get(e) {
                let cmin = at.affine().translation - child.size() * 0.5;
                let cmax = cmin + info.map_or(child.size(), |text| child.size().max(text.size));
                if !fit(cmin, cmax, min, max) {
                    errors.push(format!("caption outside control: {}", t.0));
                }
            }
        }
    }
    errors
}
