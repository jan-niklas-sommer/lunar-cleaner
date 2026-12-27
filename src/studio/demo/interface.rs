//! E189 integration adapter for the actual E170/E181/E184/E185 standalone views.
//! No production input mapping, locale preference, achievements, save, player,
//! camera, or second Lunex registration. All progress in this module is a
//! labelled host-supplied Studio fixture. E191 owns production integration.
use super::super::{
    badges::{model as badge_model, view as badge},
    bindings::{model as bind, view as binding},
    locale::{Catalog, Language},
    onboarding::{model as guide_model, view as guide},
};
use super::{DemoPanel, DemoSet, DemoState};
use bevy::{
    asset::LoadState,
    camera::visibility::VisibilitySystems,
    input::{ButtonState, InputSystems, keyboard::KeyboardInput, mouse::MouseButtonInput},
    input_focus::{FocusCause, InputFocus, tab_navigation::TabIndex},
    prelude::*,
    ui::{ComputedNode, InteractionDisabled, Pressed, UiGlobalTransform, UiSystems},
    window::PrimaryWindow,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InterfaceOwner {
    Bindings,
    Guide,
    Badges,
}
impl InterfaceOwner {
    fn current(panel: &DemoPanel) -> Option<Self> {
        match panel {
            DemoPanel::Bindings => Some(Self::Bindings),
            DemoPanel::Guide => Some(Self::Guide),
            DemoPanel::Badges => Some(Self::Badges),
            _ => None,
        }
    }
}
/// Read-only E170 text source for Studio-specific integration. Existing view
/// plugins use their own E170-compatible supplementary labels, never an active
/// game locale resource. No duplicate configuration.
#[derive(Resource)]
pub struct StudioTextCatalog(pub Catalog);
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct InterfaceAvailability {
    pub bindings: bool,
    pub guide: bool,
    pub badges: bool,
}
impl InterfaceAvailability {
    pub fn available(&self, o: InterfaceOwner) -> bool {
        match o {
            InterfaceOwner::Bindings => self.bindings,
            InterfaceOwner::Guide => self.guide,
            InterfaceOwner::Badges => self.badges,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuideFixture {
    New,
    BreathUsed,
    Payout,
    Purchased,
    Guest,
    LoadingTerrain,
    LoadingEquipment,
    LoadingGuest,
}
impl GuideFixture {
    pub const ALL: [Self; 8] = [
        Self::New,
        Self::BreathUsed,
        Self::Payout,
        Self::Purchased,
        Self::Guest,
        Self::LoadingTerrain,
        Self::LoadingEquipment,
        Self::LoadingGuest,
    ];
    fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|v| *v == self).unwrap() + 1) % Self::ALL.len()]
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BadgeFixture {
    Mixed,
    Locked,
    Started,
    Earned,
    Disabled,
}
impl BadgeFixture {
    pub const ALL: [Self; 5] = [
        Self::Mixed,
        Self::Locked,
        Self::Started,
        Self::Earned,
        Self::Disabled,
    ];
    fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|v| *v == self).unwrap() + 1) % Self::ALL.len()]
    }
}
/// The host/example may deliver fixture samples explicitly. G cycles the
/// current selected panel only. These aren't player progression events.
#[derive(Resource, Debug)]
pub struct InterfaceFixtures {
    pub guide: GuideFixture,
    pub badges: BadgeFixture,
    pub binding_last_proposal: Option<bind::Proposal>,
    pub binding_proposals: u64,
    prev_owner: Option<InterfaceOwner>,
    delivered_guide: Option<GuideFixture>,
    delivered_badges: Option<BadgeFixture>,
}
impl Default for InterfaceFixtures {
    fn default() -> Self {
        Self {
            guide: GuideFixture::New,
            badges: BadgeFixture::Mixed,
            binding_last_proposal: None,
            binding_proposals: 0,
            prev_owner: None,
            delivered_guide: None,
            delivered_badges: None,
        }
    }
}
/// For the combined native audit (actual roots and real native controls).
/// Hidden roots are kept warm for state continuity but never take layout space,
/// pick input or participate in Tab navigation while another panel is active.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct InterfaceWitness {
    pub active: Option<InterfaceOwner>,
    pub visible_roots: usize,
    pub active_controls: usize,
    pub suspended_controls: usize,
    pub inactive_tabbable: usize,
    pub hidden_focus: bool,
}
#[derive(Component)]
struct SuspendedTab(i32);
#[derive(Component)]
struct InterfaceDisabled;
#[derive(Resource, Default)]
struct FocusMemory {
    last_owner: Option<InterfaceOwner>,
    previous_focus: Option<Entity>,
}

const KEY: bind::Device = bind::Device::KeyboardMouse;
const PAD: bind::Device = bind::Device::Controller;
fn token_choices() -> Vec<binding::TokenChoice> {
    let mut list = Vec::new();
    for (code, de, en) in [
        ("KeyM", "M", "M"),
        ("KeyB", "B", "B"),
        ("MouseLeft", "Linke Maustaste", "Left mouse button"),
        ("KeyE", "E", "E"),
        ("KeyG", "G", "G"),
        ("KeyW", "W", "W"),
        ("ArrowUp", "Pfeil ↑", "Arrow ↑"),
        ("ShiftLeft", "Umschalt L", "Left Shift"),
        ("Space", "Leertaste", "Space"),
        ("KeyR", "R", "R"),
        ("KeyF", "F", "F"),
        ("KeyQ", "Q", "Q"),
        ("MouseRight", "Rechte Maustaste", "Right mouse button"),
        ("KeyH", "H", "H"),
        ("KeyT", "T", "T"),
        ("KeyX", "X", "X"),
    ] {
        list.push(binding::TokenChoice::new(KEY, code, de, en));
    }
    for (code, de, en) in [
        ("View", "Ansicht / View", "View"),
        ("Menu", "Menü / Menu", "Menu"),
        ("RT", "RT", "RT"),
        ("East", "B / Kreis", "B / Circle"),
        ("West", "X / Quadrat", "X / Square"),
        ("LStickUp", "L-Stick ↑", "L stick ↑"),
        ("LStickClick", "L-Stick drücken", "L stick click"),
        ("South", "A / Kreuz", "A / Cross"),
        ("DPadUp", "D-Pad ↑", "D-pad ↑"),
        ("DPadDown", "D-Pad ↓", "D-pad ↓"),
        ("RB", "RB / R1", "RB / R1"),
        ("DPadLeft", "D-Pad ←", "D-pad ←"),
        ("DPadRight", "D-Pad →", "D-pad →"),
        ("LB", "LB / L1", "LB / L1"),
    ] {
        list.push(binding::TokenChoice::new(PAD, code, de, en));
    }
    list
}
fn bind_action(
    id: &str,
    title: &str,
    group: &str,
    scope: u64,
    key: &str,
    alt: Option<&str>,
    pad: &str,
) -> bind::SuppliedAction {
    let defaults = [
        [
            Some(bind::Token::new(KEY, key)),
            alt.map(|v| bind::Token::new(KEY, v)),
        ],
        [Some(bind::Token::new(PAD, pad)), None],
    ];
    bind::SuppliedAction {
        spec: bind::ActionSpec {
            id: id.into(),
            label_key: title.into(),
            group_key: group.into(),
            scope: bind::Scope(scope),
            defaults: defaults.clone(),
            required: [true, true],
        },
        assigned: defaults,
    }
}
/// E181's same supplied sample actions. Keyboard labels derive from the
/// existing product inputs, while pad choices are expressly demonstration
/// tokens. This list must never become a production control map.
pub fn binding_fixture(lang: Language) -> Result<binding::BindingView, String> {
    let a = "bindings.group.shared";
    let b = "bindings.group.movement";
    let actions = vec![
        bind_action("map", "bindings.action.map", a, 3, "KeyM", None, "View"),
        bind_action("shop", "bindings.action.shop", a, 3, "KeyB", None, "Menu"),
        bind_action(
            "tool",
            "bindings.action.tool",
            a,
            1,
            "MouseLeft",
            None,
            "RT",
        ),
        bind_action(
            "interact",
            "bindings.action.interact",
            a,
            3,
            "KeyE",
            None,
            "East",
        ),
        bind_action("build", "bindings.action.build", a, 1, "KeyG", None, "West"),
        bind_action(
            "forward",
            "bindings.action.forward",
            b,
            3,
            "KeyW",
            Some("ArrowUp"),
            "LStickUp",
        ),
        bind_action(
            "sprint",
            "bindings.action.sprint",
            b,
            1,
            "ShiftLeft",
            None,
            "LStickClick",
        ),
        bind_action("jump", "bindings.action.jump", b, 1, "Space", None, "South"),
        bind_action(
            "vehicle_thaw",
            "bindings.action.vehicle_thaw",
            b,
            2,
            "Space",
            None,
            "South",
        ),
        bind_action(
            "ascend",
            "bindings.action.ascend",
            b,
            2,
            "KeyR",
            None,
            "DPadUp",
        ),
        bind_action(
            "descend",
            "bindings.action.descend",
            b,
            2,
            "KeyF",
            None,
            "DPadDown",
        ),
        bind_action("mode", "bindings.action.mode", b, 2, "KeyQ", None, "RB"),
    ];
    let editor = bind::BindingEditor::from_snapshot(181, actions).map_err(|e| format!("{e:?}"))?;
    binding::BindingView::new(editor, token_choices(), lang)
}
pub fn guide_fixture(fixture: GuideFixture) -> guide_model::Delivered {
    let mut s = guide_model::Delivered::default();
    match fixture {
        GuideFixture::New => {}
        GuideFixture::BreathUsed => s.has_used_breath = true,
        GuideFixture::Payout => {
            s.has_used_breath = true;
            s.first_payout_received = true;
        }
        GuideFixture::Purchased | GuideFixture::Guest | GuideFixture::LoadingGuest => {
            s.has_used_breath = true;
            s.first_payout_received = true;
            s.first_tool_purchased = true;
            if fixture != GuideFixture::Purchased {
                s.role = guide_model::Role::Guest;
                s.connected = true;
            }
            if fixture == GuideFixture::LoadingGuest {
                s.loading = Some(guide_model::Loading::HostSnapshot);
            }
        }
        GuideFixture::LoadingTerrain => s.loading = Some(guide_model::Loading::Terrain),
        GuideFixture::LoadingEquipment => s.loading = Some(guide_model::Loading::Assets),
    }
    s
}
pub fn badge_fixture(fixture: BadgeFixture) -> badge_model::Snapshot {
    use badge_model::{Art, BadgeState as S, Eligibility, Entry, LocalText, Snapshot};
    let mixed = [
        S::Earned,
        S::Started,
        S::Earned,
        S::Locked,
        S::Started,
        S::Locked,
        S::Locked,
    ];
    let all = match fixture {
        BadgeFixture::Locked => Some(S::Locked),
        BadgeFixture::Started => Some(S::Started),
        BadgeFixture::Earned => Some(S::Earned),
        _ => None,
    };
    let revision = 1891
        + BadgeFixture::ALL
            .iter()
            .position(|v| *v == fixture)
            .unwrap() as u64;
    Snapshot {
        revision,
        entries: Art::ALL
            .into_iter()
            .enumerate()
            .map(|(i, art)| Entry {
                art,
                state: all.unwrap_or(mixed[i]),
                detail: Some(LocalText::new(
                    "Studio-Beispielzustand, keine Vergabe.",
                    "Studio fixture state; no award.",
                )),
            })
            .collect(),
        eligibility: if fixture == BadgeFixture::Disabled {
            Eligibility::Disabled(LocalText::new(
                "Studio-Beispiel: In diesem Modus kein neuer Fortschritt.",
                "Studio example: no new progress in this mode.",
            ))
        } else {
            Eligibility::Eligible
        },
    }
}

pub struct InterfaceDemoPlugin;
impl Plugin for InterfaceDemoPlugin {
    fn build(&self, app: &mut App) {
        let lang = app
            .world()
            .get_resource::<DemoState>()
            .map_or(Language::De, |s| s.language);
        let mut available = InterfaceAvailability::default();
        match Catalog::proposals() {
            Ok(c) => {
                app.insert_resource(StudioTextCatalog(c));
            }
            Err(e) => warn!("E189 E170 locale unavailable: {e}"),
        }
        match binding_fixture(lang) {
            Ok(v) => {
                available.bindings = true;
                app.insert_resource(v)
                    .add_plugins(binding::BindingViewPlugin)
                    .add_systems(
                        Update,
                        binding_input.after(sync_views).in_set(DemoSet::Panels),
                    );
            }
            Err(e) => warn!("E189 E181 view disabled: {e}"),
        }
        match guide::GuideView::new(
            guide_model::Guide::from_snapshot(guide_fixture(GuideFixture::New), false),
            lang,
        ) {
            Ok(v) => {
                available.guide = true;
                app.insert_resource(v).add_plugins(guide::GuideViewPlugin);
            }
            Err(e) => warn!("E189 E184 view disabled: {e}"),
        }
        match badge_model::Gallery::new(badge_fixture(BadgeFixture::Mixed))
            .and_then(|g| badge::GalleryView::new(g, lang))
        {
            Ok(v) => {
                available.badges = true;
                app.insert_resource(v)
                    .add_plugins(badge::BadgeGalleryPlugin);
            }
            Err(e) => warn!("E189 E185 view disabled: {e}"),
        }
        app.insert_resource(available)
            .init_resource::<InterfaceFixtures>()
            .init_resource::<InterfaceWitness>()
            .init_resource::<FocusMemory>()
            .add_systems(PreUpdate, guard_before_input.before(InputSystems))
            .add_systems(
                Update,
                (check_assets, sync_views).chain().in_set(DemoSet::Panels),
            )
            // Run after all upstream Update render systems. Set real UI display,
            // visibility and TabIndex before the native layout/picking state is
            // prepared; do not rely on z-order or alpha to gate input.
            .add_systems(
                PostUpdate,
                gate_roots
                    .before(UiSystems::Prepare)
                    .before(VisibilitySystems::VisibilityPropagate),
            );
    }
}
fn is_failed(server: &AssetServer, h: &Handle<Font>) -> bool {
    matches!(server.load_state(h.id()), LoadState::Failed(_))
}
fn check_assets(
    server: Res<AssetServer>,
    mut av: ResMut<InterfaceAvailability>,
    b: Option<Res<binding::Fonts>>,
    g: Option<Res<guide::GuideAssets>>,
    a: Option<Res<badge::GalleryAssets>>,
) {
    if av.bindings
        && b.as_ref().is_some_and(|f| {
            [&f.body, &f.bold, &f.mono]
                .iter()
                .any(|h| is_failed(&server, h))
        })
    {
        av.bindings = false;
        warn!("E189 E181 view disabled: font asset failed");
    }
    if av.guide
        && g.as_ref().is_some_and(|f| {
            [&f.body, &f.bold, &f.mono]
                .iter()
                .any(|h| is_failed(&server, h))
                || f.handles()
                    .iter()
                    .any(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
        })
    {
        av.guide = false;
        warn!("E189 E184 view disabled: guide asset failed");
    }
    if av.badges
        && a.as_ref().is_some_and(|f| {
            [&f.body, &f.bold, &f.mono]
                .iter()
                .any(|h| is_failed(&server, h))
                || f.images
                    .values()
                    .any(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
        })
    {
        av.badges = false;
        warn!("E189 E185 view disabled: badge asset failed");
    }
}
fn active(s: &DemoState, av: &InterfaceAvailability) -> Option<InterfaceOwner> {
    InterfaceOwner::current(&s.panel).filter(|o| s.texts_available && av.available(*o))
}
fn sync_views(
    mut state: ResMut<DemoState>,
    av: Res<InterfaceAvailability>,
    keys: Res<ButtonInput<KeyCode>>,
    mut fixtures: ResMut<InterfaceFixtures>,
    mut bindings: Option<ResMut<binding::BindingView>>,
    mut guides: Option<ResMut<guide::GuideView>>,
    mut badges: Option<ResMut<badge::GalleryView>>,
) {
    let owner = active(&state, &av);
    if owner != Some(InterfaceOwner::Bindings)
        && fixtures.prev_owner == Some(InterfaceOwner::Bindings)
    {
        if let Some(b) = bindings.as_mut() {
            if b.editor().capture_slot().is_some() || b.discard_open() {
                b.dispatch(binding::Action::Abort);
            }
            let _ = b.take_result();
        } // Leave draft intact; never apply hidden input or silently confirm.
    }
    if InterfaceOwner::current(&state.panel).is_some() && owner.is_none() {
        warn!("E189 selected interface unavailable; returning to world");
        state.panel = DemoPanel::None;
    }
    match owner {
        Some(InterfaceOwner::Bindings) => {
            if let Some(b) = bindings.as_mut() {
                b.set_language(state.language);
                if keys.just_pressed(KeyCode::Escape) {
                    b.dispatch(binding::Action::Back);
                }
                if let Some(result) = b.take_result() {
                    match result {
                        binding::ResultEvent::Proposal(p) => {
                            info!(
                                "E189 E181 proposal only revision={} changes={}",
                                p.based_on_revision,
                                p.changes.len()
                            );
                            fixtures.binding_proposals += 1;
                            fixtures.binding_last_proposal = Some(p);
                        }
                        binding::ResultEvent::Back | binding::ResultEvent::Discarded => {
                            state.panel = DemoPanel::None;
                        }
                    }
                }
            }
        }
        Some(InterfaceOwner::Guide) => {
            if let Some(g) = guides.as_mut() {
                g.set_language(state.language);
                if keys.just_pressed(KeyCode::KeyG) && fixtures.prev_owner == owner {
                    fixtures.guide = fixtures.guide.next();
                }
                let mut delivered = guide_fixture(fixtures.guide);
                delivered.reduce_motion =
                    state.settings.access.reduce_motion || !state.motion_enabled;
                g.deliver(delivered);
                if fixtures.delivered_guide != Some(fixtures.guide) {
                    fixtures.delivered_guide = Some(fixtures.guide);
                    info!("E189 E184 delivered Studio fixture {:?}", fixtures.guide);
                }
            }
        }
        Some(InterfaceOwner::Badges) => {
            if let Some(b) = badges.as_mut() {
                b.set_language(state.language);
                if keys.just_pressed(KeyCode::KeyG) && fixtures.prev_owner == owner {
                    fixtures.badges = fixtures.badges.next();
                }
                if fixtures.delivered_badges != Some(fixtures.badges) {
                    if let Err(e) = b.deliver(badge_fixture(fixtures.badges)) {
                        warn!("E189 E185 rejected fixture {e}");
                    } else {
                        fixtures.delivered_badges = Some(fixtures.badges);
                        info!("E189 E185 delivered Studio fixture {:?}", fixtures.badges);
                    }
                }
            }
        }
        None => {}
    }
    fixtures.prev_owner = active(&state, &av);
}
/// Real Bevy input is accepted only in the currently active binding capture.
/// The actual E181 view/editor receives the normalized token through its own
/// dispatch API. Mouse events on the native controls are not accidentally
/// captured as MouseLeft; use the existing token picker, or click outside the
/// binding sheet while the capture dialog is open. No keyboard mapping changes.
fn binding_input(
    state: Res<DemoState>,
    av: Res<InterfaceAvailability>,
    mut v: ResMut<binding::BindingView>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut mouse: MessageReader<MouseButtonInput>,
    w: Query<&Window, With<PrimaryWindow>>,
    shell: Query<(&ComputedNode, &UiGlobalTransform), With<binding::LayoutShell>>,
) {
    let can_capture = active(&state, &av) == Some(InterfaceOwner::Bindings)
        && v.editor().pending().is_none()
        && !v.discard_open()
        && v.editor().capture_slot().is_some_and(|s| s.device == KEY);
    if !can_capture {
        keyboard.clear();
        mouse.clear();
        return;
    }
    let choice = keyboard
        .read()
        .find(|e| {
            e.state == ButtonState::Pressed
                && !e.repeat
                && !matches!(
                    e.key_code,
                    KeyCode::Escape
                        | KeyCode::Enter
                        | KeyCode::NumpadEnter
                        | KeyCode::Space // native Button activation: choose Space via the E181 token picker
                        | KeyCode::Tab
                        | KeyCode::F1
                        | KeyCode::F2
                        | KeyCode::F3
                        | KeyCode::F4
                        | KeyCode::F5
                        | KeyCode::F6
                        | KeyCode::F7
                        | KeyCode::F8
                        | KeyCode::F9
                        | KeyCode::F10
                        | KeyCode::F11
                        | KeyCode::F12
                )
        })
        .map(|e| format!("{:?}", e.key_code));
    keyboard.clear();
    let outside = if let (Ok(win), Ok((n, p))) = (w.single(), shell.single()) {
        win.cursor_position().is_some_and(|xy| {
            let xy = xy * (win.scale_factor() as f32);
            let lo = p.affine().translation - n.size() * 0.5;
            let hi = lo + n.size();
            !(xy.cmpge(lo).all() && xy.cmple(hi).all())
        })
    } else {
        false
    };
    let mouse_choice = mouse
        .read()
        .find(|e| {
            outside
                && e.state == ButtonState::Pressed
                && matches!(e.button, MouseButton::Left | MouseButton::Right)
        })
        .map(|e| {
            if e.button == MouseButton::Left {
                "MouseLeft".to_owned()
            } else {
                "MouseRight".to_owned()
            }
        });
    mouse.clear();
    if let Some(code) = choice.or(mouse_choice) {
        v.dispatch(binding::Action::Pick(bind::Token::new(KEY, code)));
    }
}
fn control_owner(
    binding: Option<&binding::Action>,
    guide: Option<&guide::GuideButton>,
    badge: Option<&badge::BadgeCard>,
) -> Option<InterfaceOwner> {
    if binding.is_some() {
        Some(InterfaceOwner::Bindings)
    } else if guide.is_some() {
        Some(InterfaceOwner::Guide)
    } else if badge.is_some() {
        Some(InterfaceOwner::Badges)
    } else {
        None
    }
}
fn guard_before_input(
    s: Res<DemoState>,
    av: Res<InterfaceAvailability>,
    mut focus: ResMut<InputFocus>,
    mut memory: ResMut<FocusMemory>,
    controls: Query<(
        Option<&binding::Action>,
        Option<&guide::GuideButton>,
        Option<&badge::BadgeCard>,
    )>,
) {
    let owner = active(&s, &av);
    memory.previous_focus = focus.get();
    if let Some(e) = focus.get() {
        if let Ok((b, g, a)) = controls.get(e) {
            if let Some(owned) = control_owner(b, g, a) {
                if Some(owned) != owner {
                    focus.clear();
                    memory.previous_focus = None;
                }
            }
        }
    }
}
#[allow(clippy::type_complexity)]
fn gate_roots(
    mut cmd: Commands,
    s: Res<DemoState>,
    av: Res<InterfaceAvailability>,
    mut witness: ResMut<InterfaceWitness>,
    mut memory: ResMut<FocusMemory>,
    mut focus: ResMut<InputFocus>,
    mut roots: Query<
        (
            &mut Node,
            &mut Visibility,
            Has<binding::BindingRoot>,
            Has<guide::GuideRoot>,
            Has<badge::GalleryRoot>,
        ),
        Or<(
            With<binding::BindingRoot>,
            With<guide::GuideRoot>,
            With<badge::GalleryRoot>,
        )>,
    >,
    mut controls: Query<
        (
            Entity,
            &mut TabIndex,
            Option<&SuspendedTab>,
            Has<InteractionDisabled>,
            Has<InterfaceDisabled>,
            Option<&binding::Action>,
            Option<&guide::GuideButton>,
            Option<&badge::BadgeCard>,
        ),
        Or<(
            With<binding::Action>,
            With<guide::GuideButton>,
            With<badge::BadgeCard>,
        )>,
    >,
    visible_nodes: Query<(), With<Node>>,
) {
    let owner = active(&s, &av);
    let old_owner = memory.last_owner;
    let mut next = InterfaceWitness {
        active: owner,
        ..default()
    };
    for (mut node, mut vis, b, g, a) in &mut roots {
        let current = if b {
            InterfaceOwner::Bindings
        } else if g {
            InterfaceOwner::Guide
        } else if a {
            InterfaceOwner::Badges
        } else {
            continue;
        };
        let enabled = Some(current) == owner;
        let display = if enabled {
            Display::Flex
        } else {
            Display::None
        };
        let visibility = if enabled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if node.display != display {
            node.display = display;
        }
        if *vis != visibility {
            *vis = visibility;
        }
        if enabled {
            next.visible_roots += 1;
        }
    }
    let mut candidates = Vec::new();
    let mut active_focus = false;
    let mut cleared_hidden = false;
    for (e, mut tab, suspended, disabled, ours, b, g, a) in &mut controls {
        let Some(current) = control_owner(b, g, a) else {
            continue;
        };
        let enabled = Some(current) == owner;
        if enabled {
            if let Some(saved) = suspended {
                tab.0 = saved.0;
                cmd.entity(e).remove::<SuspendedTab>();
            }
            if ours {
                cmd.entity(e)
                    .remove::<(InteractionDisabled, InterfaceDisabled)>();
            }
            if (!disabled || ours) && tab.0 >= 0 {
                next.active_controls += 1;
                let score = if matches!(b, Some(binding::Action::Capture(_))) || g.is_some() {
                    0
                } else if a.is_some() {
                    tab.0
                } else {
                    tab.0 + 10
                };
                candidates.push((score, e));
                if focus.get() == Some(e) {
                    active_focus = true;
                }
            }
        } else {
            if suspended.is_none() && tab.0 >= 0 {
                cmd.entity(e)
                    .insert(SuspendedTab(tab.0))
                    .remove::<Pressed>();
                tab.0 = -1;
            } else if tab.0 >= 0 {
                tab.0 = -1;
            }
            if !disabled {
                cmd.entity(e)
                    .insert((InteractionDisabled, InterfaceDisabled));
            }
            next.suspended_controls += 1;
            if tab.0 >= 0 {
                next.inactive_tabbable += 1;
            }
            if focus.get() == Some(e) {
                focus.clear();
                cleared_hidden = true;
            }
        }
    }
    if owner.is_some() && !active_focus && (old_owner != owner || cleared_hidden) {
        candidates.sort_by_key(|(score, _)| *score);
        if let Some((_, first)) = candidates.first() {
            focus.set(*first, FocusCause::Navigated);
        }
    }
    // If a hidden view's internal startup/rebuild focus briefly displaced a
    // non-Interface panel focus during the frame, restore only a still-live
    // node from the same external ownership period (never force another panel).
    if owner.is_none() && old_owner.is_none() && cleared_hidden {
        if let Some(previous) = memory
            .previous_focus
            .filter(|e| visible_nodes.get(*e).is_ok())
        {
            if !controls.get(previous).is_ok() {
                focus.set(previous, FocusCause::Navigated);
            }
        }
    }
    next.hidden_focus = focus
        .get()
        .and_then(|e| controls.get(e).ok())
        .and_then(|(_, _, _, _, _, b, g, a)| control_owner(b, g, a))
        .is_some_and(|current| Some(current) != owner);
    if old_owner != owner {
        info!(
            "E189 interface owner={owner:?} visible_roots={} enabled_controls={} inactive_tabbable={} hidden_focus={}",
            next.visible_roots, next.active_controls, next.inactive_tabbable, next.hidden_focus
        );
    }
    memory.last_owner = owner;
    *witness = next;
}
