//! Native input and layout for the isolated fieldbook. No game/host/network API.
use super::{Fixture, reference::ProofCamera};
use bevy::{
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui::{InteractionDisabled, Pressed},
    ui_widgets::{Activate, Button, TextInput},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;
const INK: Color = Color::srgb_u8(23, 61, 66);
const SECONDARY: Color = Color::srgb_u8(54, 85, 81);
const RUST: Color = Color::srgb_u8(131, 57, 38);
const ROOT: &str = "studio/cozy-ui-probe";
const ART: [&str; 15] = [
    "fieldbook",
    "button-primary",
    "button-rest",
    "button-hot",
    "button-down",
    "button-disabled",
    "focus-ring",
    "error-ring",
    "icon-solo",
    "icon-duo",
    "icon-settings",
    "icon-back",
    "glutchen-sticker",
    "@bold",
    "@regular",
];
#[derive(Resource)]
pub(super) struct Art {
    imgs: BTreeMap<&'static str, Handle<Image>>,
    bold: Handle<Font>,
    regular: Handle<Font>,
}
impl Art {
    pub fn loaded(&self, s: &AssetServer) -> bool {
        self.imgs
            .values()
            .all(|h| s.is_loaded_with_dependencies(h.id()))
            && s.is_loaded_with_dependencies(self.bold.id())
            && s.is_loaded_with_dependencies(self.regular.id())
    }
    fn img(&self, k: &str) -> ImageNode {
        ImageNode::new(self.imgs[k].clone())
    }
    fn font(&self, size: f32, bold: bool) -> TextFont {
        TextFont {
            font: if bold {
                self.bold.clone()
            } else {
                self.regular.clone()
            }
            .into(),
            ..TextFont::from_font_size(size)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Page {
    #[default]
    Home,
    Invite,
    Settings,
    Solo,
    Host,
    Joined,
}
#[derive(Resource, Default)]
pub(super) struct FieldState {
    pub page: Page,
    pub dusk: bool,
    pub quiet: bool,
    address: String,
    code: String,
    drawn: Option<Page>,
    restore: Option<Action>,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Solo,
    Host,
    Invite,
    Settings,
    Back,
    Join,
    Quiet,
    Dusk,
}
#[derive(Component)]
pub(super) struct Code;
#[derive(Component)]
struct Address;
#[derive(Component)]
struct View;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Sticker;
#[derive(Component)]
struct Ring(Entity);
#[derive(Component)]
struct ErrRing;
#[derive(Component)]
struct Hint;
#[derive(Component)]
struct OptionLabel(Action);
pub(super) struct FieldbookPlugin;
impl Plugin for FieldbookPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldState>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (viewport, escape, rebuild, validate, style, animate).chain(),
            )
            .add_systems(PostUpdate, apply_lunex.after(UiSystems::Compute))
            .add_observer(activated);
    }
}
fn setup(mut c: Commands, s: Res<AssetServer>) {
    let imgs = ART[..13]
        .iter()
        .map(|&k| (k, s.load(format!("{ROOT}/{k}.png"))))
        .collect();
    c.insert_resource(Art {
        imgs,
        bold: s.load("fonts/FiraSans-Bold.ttf"),
        regular: s.load("fonts/FiraSans-Regular.ttf"),
    });
    c.spawn((
        UiLayoutRoot::new_2d(),
        Viewport,
        Dimension::from((1463., 823.)),
        Pickable::IGNORE,
    ))
    .with_children(|v| {
        v.spawn((
            Bounds,
            Pickable::IGNORE,
            UiLayout::boundary()
                .pos1(Ab((0., 0.)))
                .pos2(Ab((600., 704.)))
                .pack(),
        ));
    });
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    f: Res<Fixture>,
    mut ui: ResMut<UiScale>,
    mut dim: Single<&mut Dimension, With<Viewport>>,
) {
    let size = if f.out.is_some() {
        Vec2::new(1280., 720.)
    } else if let Ok(w) = w.single() {
        Vec2::new(w.width(), w.height())
    } else {
        return;
    };
    let scale = (size.y / 820.).min(size.x / 660.).clamp(0.35, 2.4);
    if ui.0 != scale {
        ui.0 = scale;
    }
    let d = size / scale;
    if ***dim != d {
        ***dim = d;
    }
}
fn apply_lunex(
    dim: Single<&Dimension, With<Viewport>>,
    bounds: Single<&Dimension, With<Bounds>>,
    mut sheet: Query<&mut Node, With<Sheet>>,
) {
    if bounds.x < 550. {
        return;
    }
    for mut n in &mut sheet {
        let left = (dim.x * 0.03).clamp(8., 64.);
        let y = (dim.y - bounds.y) * 0.5;
        let next = (px(bounds.x), px(bounds.y), px(left), px(y));
        if (n.width, n.height, n.left, n.top) != next {
            n.width = next.0;
            n.height = next.1;
            n.left = next.2;
            n.top = next.3;
        }
    }
}
fn pos(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}
fn image(c: &mut Commands, p: Entity, a: &Art, k: &str, x: f32, y: f32, w: f32, h: f32) -> Entity {
    c.spawn((ChildOf(p), Pickable::IGNORE, a.img(k), pos(x, y, w, h)))
        .id()
}
#[allow(clippy::too_many_arguments)]
fn text(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    v: &str,
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    bold: bool,
    ink: Color,
) -> Entity {
    c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        Text::new(v),
        a.font(size, bold),
        TextColor(ink),
        Node {
            height: Val::Auto,
            ..pos(x, y, w, 54.)
        },
    ))
    .id()
}
fn action(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    key: Action,
    caption: &str,
    icon: &str,
    y: f32,
    primary: bool,
    order: i32,
) -> Entity {
    let e = c
        .spawn((
            ChildOf(p),
            Name::new(caption.to_owned()),
            Button,
            key,
            Hovered::default(),
            TabIndex(order),
            a.img(if primary {
                "button-primary"
            } else {
                "button-rest"
            }),
            pos(74., y, 442., 70.),
        ))
        .id();
    image(c, e, a, icon, 18., 13., 42., 42.);
    let label = text(c, e, a, caption, 76., 15., 338., 26., true, INK);
    if matches!(key, Action::Dusk | Action::Quiet) {
        c.entity(label).insert(OptionLabel(key));
    }
    let ring = image(c, e, a, "focus-ring", -1., -1., 444., 72.);
    c.entity(ring).insert((Ring(e), Visibility::Hidden));
    e
}
fn code_valid(s: &str) -> bool {
    let s = s.trim().to_ascii_uppercase();
    s.len() == 8
        && s.bytes()
            .all(|v| b"23456789ABCDEFGHJKMNPQRSTUVWXYZ".contains(&v))
}
fn draft_ready(s: &FieldState) -> bool {
    !s.address.trim().is_empty() && code_valid(&s.code)
}
fn edit(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    label: &str,
    val: &str,
    y: f32,
    code: bool,
) -> Entity {
    text(c, p, a, label, 85., y, 415., 19., true, SECONDARY);
    let casing = c
        .spawn((
            ChildOf(p),
            a.img("button-rest"),
            pos(74., y + 26., 442., 64.),
            Pickable::IGNORE,
        ))
        .id();
    let mut field = c.spawn((
        ChildOf(casing),
        Name::new(label.to_owned()),
        TextInput,
        EditableText {
            max_characters: Some(if code { 16 } else { 180 }),
            ..EditableText::new(val)
        },
        a.font(26., true),
        TextCursorStyle::default(),
        TextLayout::no_wrap(),
        TextColor(INK),
        TabIndex(if code { 1 } else { 0 }),
        Node {
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(11.)),
            ..pos(39., 12., 368., 44.)
        },
    ));
    let e = if code {
        field.insert(Code).id()
    } else {
        field.insert(Address).id()
    };
    if code {
        let err = image(c, casing, a, "error-ring", 1., 0., 440., 64.);
        c.entity(err).insert((ErrRing, Visibility::Hidden));
    }
    let ring = image(c, casing, a, "focus-ring", -3., -4., 448., 72.);
    c.entity(ring).insert((Ring(e), Visibility::Hidden));
    e
}
fn escape(keys: Res<ButtonInput<KeyCode>>, mut state: ResMut<FieldState>) {
    if keys.just_pressed(KeyCode::Escape) && state.page != Page::Home {
        go_back(&mut state);
    }
}
fn go_back(s: &mut FieldState) {
    s.restore = Some(match s.page {
        Page::Invite | Page::Joined => Action::Invite,
        Page::Settings => Action::Settings,
        Page::Host => Action::Host,
        _ => Action::Solo,
    });
    s.page = Page::Home;
}
fn activated(
    ev: On<Activate>,
    btn: Query<&Action, Without<InteractionDisabled>>,
    mut state: ResMut<FieldState>,
) {
    let Ok(a) = btn.get(ev.entity) else { return };
    match *a {
        Action::Solo => state.page = Page::Solo,
        Action::Host => state.page = Page::Host,
        Action::Invite => state.page = Page::Invite,
        Action::Settings => state.page = Page::Settings,
        Action::Back => go_back(&mut state),
        Action::Join if draft_ready(&state) => state.page = Page::Joined,
        Action::Dusk => state.dusk = !state.dusk,
        Action::Quiet => state.quiet = !state.quiet,
        _ => {}
    }
}
fn rebuild(
    mut c: Commands,
    a: Res<Art>,
    mut s: ResMut<FieldState>,
    old: Query<Entity, With<View>>,
    cam: Single<Entity, With<ProofCamera>>,
    mut focus: ResMut<InputFocus>,
) {
    if s.drawn == Some(s.page) {
        return;
    }
    s.drawn = Some(s.page);
    for e in &old {
        c.entity(e).despawn();
    }
    let root = c
        .spawn((
            View,
            Name::new("Feldbuch"),
            TabGroup::modal(),
            UiTargetCamera(*cam),
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    let p = c
        .spawn((
            ChildOf(root),
            Sheet,
            Name::new("Leinenband mit Papierlage"),
            a.img("fieldbook"),
            pos(45., 58., 600., 704.),
            Pickable::IGNORE,
        ))
        .id();
    let (page_no, title, sub, first) = match s.page {
        Page::Home => (
            "01",
            "Eisplanet",
            "Aufbrechen. Auftauen. Zusammen.",
            Action::Solo,
        ),
        Page::Invite => (
            "02",
            "Einladung",
            "Zu zweit taut es sich leichter.",
            Action::Join,
        ),
        Page::Settings => (
            "03",
            "Einstellungen",
            "Mach es dir gemütlich.",
            Action::Quiet,
        ),
        Page::Solo => (
            "04",
            "Allein ins Eis",
            "Dein Feldbuch ist gepackt.",
            Action::Back,
        ),
        Page::Host => (
            "04",
            "Gemeinsam los",
            "Ein Platz für dich und deinen Gast.",
            Action::Back,
        ),
        Page::Joined => (
            "04",
            "Alles bereit",
            "Die Einladung ist vollständig.",
            Action::Back,
        ),
    };
    text(
        &mut c,
        p,
        &a,
        &format!("STATION  N° 01     /     FELDBUCH   {page_no}"),
        80.,
        78.,
        416.,
        17.,
        true,
        RUST,
    );
    text(
        &mut c,
        p,
        &a,
        title,
        77.,
        109.,
        439.,
        if s.page == Page::Settings { 53. } else { 66. },
        true,
        INK,
    );
    text(&mut c, p, &a, sub, 81., 196., 435., 23., false, SECONDARY);
    let sticker = image(&mut c, p, &a, "glutchen-sticker", 443., 26., 99., 99.);
    c.entity(sticker).insert(Sticker);
    let restore = s.restore.take().unwrap_or(first);
    let mut buttons = vec![];
    let mut field_focus = None;
    match s.page {
        Page::Home => {
            for (i, (k, l, ico)) in [
                (Action::Solo, "Solo spielen", "icon-solo"),
                (Action::Host, "Runde hosten", "icon-duo"),
                (Action::Invite, "Einladung einlösen", "icon-duo"),
                (Action::Settings, "Einstellungen", "icon-settings"),
            ]
            .into_iter()
            .enumerate()
            {
                buttons.push((
                    k,
                    action(
                        &mut c,
                        p,
                        &a,
                        k,
                        l,
                        ico,
                        249. + (i as f32) * 83.,
                        i == 0,
                        i as i32,
                    ),
                ));
            }
        }
        Page::Invite => {
            let _ = edit(
                &mut c,
                p,
                &a,
                "Adresse der Station",
                &s.address,
                242.,
                false,
            );
            field_focus = Some(edit(&mut c, p, &a, "Einladungscode", &s.code, 345., true));
            let h = text(
                &mut c,
                p,
                &a,
                "8 Zeichen von deinem Mitspieler",
                82.,
                441.,
                475.,
                18.,
                false,
                SECONDARY,
            );
            c.entity(h).insert(Hint);
            buttons.push((
                Action::Join,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Join,
                    "Beitreten",
                    "icon-duo",
                    480.,
                    true,
                    2,
                ),
            ));
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    "Zurück",
                    "icon-back",
                    555.,
                    false,
                    3,
                ),
            ));
        }
        Page::Settings => {
            text(
                &mut c,
                p,
                &a,
                "DARSTELLUNG",
                83.,
                251.,
                420.,
                18.,
                true,
                RUST,
            );
            for (i, (k, l, ico)) in [
                (Action::Quiet, "Ruhige Bewegung: Aus", "icon-settings"),
                (Action::Dusk, "Himmel: Eistag", "icon-solo"),
                (Action::Back, "Zurück", "icon-back"),
            ]
            .into_iter()
            .enumerate()
            {
                buttons.push((
                    k,
                    action(
                        &mut c,
                        p,
                        &a,
                        k,
                        l,
                        ico,
                        288. + (i as f32) * 89.,
                        false,
                        i as i32,
                    ),
                ));
            }
        }
        _ => {
            text(
                &mut c,
                p,
                &a,
                "Du hast diesen Eintrag ausgewählt. Die Feldbuch-Probe startet keine Spielrunde.",
                84.,
                278.,
                417.,
                28.,
                false,
                INK,
            );
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    "Zurück zum Feldbuch",
                    "icon-back",
                    455.,
                    false,
                    0,
                ),
            ));
        }
    }
    text(
        &mut c,
        p,
        &a,
        if s.page == Page::Home {
            "TAB   AUSWÄHLEN     ·     ENTER   ÖFFNEN"
        } else {
            "ESC   ZURÜCK      ·      TAB   WEITER"
        },
        83.,
        642.,
        432.,
        16.,
        true,
        SECONDARY,
    );
    if let Some(e) =
        field_focus.or_else(|| buttons.iter().find(|(k, _)| *k == restore).map(|p| p.1))
    {
        focus.set(e, FocusCause::Navigated);
    }
}
#[allow(clippy::type_complexity)]
fn validate(
    mut c: Commands,
    fields: Query<(&EditableText, Has<Code>), Or<(With<Address>, With<Code>)>>,
    mut s: ResMut<FieldState>,
    btn: Query<(Entity, &Action, Has<InteractionDisabled>)>,
    mut hints: Query<(&mut Text, &mut TextColor), With<Hint>>,
    mut err: Query<&mut Visibility, With<ErrRing>>,
) {
    if s.page != Page::Invite {
        return;
    }
    for (text, code) in &fields {
        let value = text.value().to_string();
        let current = if code { &s.code } else { &s.address };
        if value != *current {
            if code {
                s.code = value
            } else {
                s.address = value
            }
        }
    }
    let invalid = !s.code.is_empty() && !code_valid(&s.code);
    for mut v in &mut err {
        v.set_if_neq(if invalid {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (mut h, mut ink) in &mut hints {
        let content = if invalid {
            "Noch kein gültiger Code · 8 Zeichen nötig"
        } else {
            "8 Zeichen von deinem Mitspieler"
        };
        if h.0 != content {
            h.0 = content.into();
        }
        ink.set_if_neq(TextColor(if invalid { RUST } else { SECONDARY }));
    }
    for (e, _, off) in btn.iter().filter(|(_, key, _)| **key == Action::Join) {
        if off == draft_ready(&s) {
            if off {
                c.entity(e)
                    .remove::<InteractionDisabled>()
                    .insert(TabIndex(2));
            } else {
                c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
            }
        }
    }
}
fn style(
    a: Res<Art>,
    s: Res<FieldState>,
    focus: Res<InputFocus>,
    mut buttons: Query<(
        &Action,
        &Hovered,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &mut ImageNode,
    )>,
    mut rings: Query<(&Ring, &mut Visibility)>,
    mut captions: Query<(&OptionLabel, &mut Text)>,
) {
    for (key, hover, press, off, mut img) in &mut buttons {
        let name = if off {
            "button-disabled"
        } else if press {
            "button-down"
        } else if hover.get() {
            "button-hot"
        } else if matches!(key, Action::Solo | Action::Join) {
            "button-primary"
        } else {
            "button-rest"
        };
        if img.image != a.imgs[name] {
            img.image = a.imgs[name].clone();
        }
    }
    for (r, mut v) in &mut rings {
        v.set_if_neq(if focus.get() == Some(r.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (k, mut t) in &mut captions {
        let label = match k.0 {
            Action::Quiet => {
                if s.quiet {
                    "Ruhige Bewegung: Ein"
                } else {
                    "Ruhige Bewegung: Aus"
                }
            }
            Action::Dusk => {
                if s.dusk {
                    "Himmel: Aprikosenabend"
                } else {
                    "Himmel: Eistag"
                }
            }
            _ => continue,
        };
        if t.0 != label {
            t.0 = label.into();
        }
    }
}
fn animate(t: Res<Time>, s: Res<FieldState>, mut q: Query<&mut UiTransform, With<Sticker>>) {
    for mut tr in &mut q {
        let angle = if s.quiet {
            0.
        } else {
            (t.elapsed_secs() * 1.4).sin() * 0.017
        };
        tr.rotation = Rot2::radians(angle);
    }
}
