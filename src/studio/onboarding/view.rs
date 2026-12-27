//! E184 native Lunex mounted guide. No game actions, tutorial timers, save or network.
use super::super::locale::{Catalog, Language};
use super::model::*;
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    image::{TextureAtlas, TextureAtlasLayout},
    input_focus::{
        InputFocus,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    picking::hover::Hovered,
    prelude::*,
    text::TextLayoutInfo,
    ui::{ComputedNode, UiGlobalTransform},
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};

pub const SUPPLEMENT: &str = include_str!("labels.toml");
const PANEL: Color = Color::srgba(0.028, 0.063, 0.094, 0.97);
const CARD: Color = Color::srgb(0.062, 0.128, 0.166);
const ICE: Color = Color::srgb(0.54, 0.88, 0.94);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.66, 0.77, 0.81);
const LINE: Color = Color::srgb(0.23, 0.41, 0.44);
const WARM: Color = Color::srgb(1.0, 0.70, 0.36);
const GREEN: Color = Color::srgb(0.54, 0.78, 0.64);
const DARK: Color = Color::srgb(0.055, 0.091, 0.11);
#[derive(Resource)]
pub struct GuideView {
    guide: Guide,
    lang: Language,
    core: Catalog,
    local: Catalog,
    seq: u64,
}
impl GuideView {
    pub fn new(guide: Guide, lang: Language) -> Result<Self, String> {
        let core = Catalog::proposals()?;
        let local = Catalog::parse(SUPPLEMENT)?;
        for m in local.messages() {
            if core.get(&m.key).is_ok() {
                return Err(format!("Duplicate E170 key {}", m.key));
            }
        }
        Ok(Self {
            guide,
            lang,
            core,
            local,
            seq: 0,
        })
    }
    pub fn guide(&self) -> &Guide {
        &self.guide
    }
    pub fn language(&self) -> Language {
        self.lang
    }
    pub fn set_language(&mut self, lang: Language) {
        if self.lang != lang {
            self.lang = lang;
            self.seq += 1;
        }
    }
    pub fn deliver(&mut self, state: Delivered) {
        if self.guide.state() != state {
            self.guide.deliver(state);
            self.seq += 1;
        }
    }
    pub fn choose(&mut self, choice: Choice) {
        let before = self.guide.presentation();
        self.guide.choose(choice);
        if self.guide.presentation() != before {
            self.seq += 1;
        }
    }
    fn t(&self, k: &str) -> String {
        let key = format!("onboarding.guide.{k}");
        self.local
            .text(&key, self.lang)
            .unwrap_or_else(|e| panic!("{e}"))
    }
    fn core(&self, k: &str) -> String {
        self.core
            .text(k, self.lang)
            .unwrap_or_else(|e| panic!("{e}"))
            .trim()
            .to_owned()
    }
}
/// Local host-facing UI surface; supply authoritative snapshot explicitly each time.
#[derive(Resource)]
pub struct GuideAssets {
    pub body: Handle<Font>,
    pub bold: Handle<Font>,
    pub mono: Handle<Font>,
    pub heater: Handle<Image>,
    pub atlas: Handle<TextureAtlasLayout>,
    pub breath: Handle<Image>,
    pub payout: Handle<Image>,
    pub shop: Handle<Image>,
    pub home: Handle<Image>,
    pub field: Handle<Image>,
    pub link: Handle<Image>,
    pub workshop: Handle<Image>,
}
impl GuideAssets {
    pub fn handles(&self) -> [&Handle<Image>; 8] {
        [
            &self.heater,
            &self.breath,
            &self.payout,
            &self.shop,
            &self.home,
            &self.field,
            &self.link,
            &self.workshop,
        ]
    }
}
#[derive(Component)]
pub struct GuideRoot;
#[derive(Component)]
pub struct GuideShell;
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
pub struct GuideText(pub String);
#[derive(Component)]
pub struct GuideButton(pub Choice, pub String);
#[derive(Component)]
pub struct HeaterPose {
    pub bank: usize,
    pub frame: usize,
    elapsed: f32,
}
#[derive(Component)]
struct Paint;
#[derive(Resource, Default)]
struct Rendered(Option<u64>);
#[derive(Resource, Default)]
struct ChoiceQueue(Option<Choice>);

pub struct GuideViewPlugin;
impl Plugin for GuideViewPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        app.init_resource::<Rendered>()
            .init_resource::<ChoiceQueue>()
            .add_observer(activate)
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (choices, render, viewport, paint, animate_heater).chain(),
            )
            .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute));
    }
}
fn setup(mut c: Commands, s: Res<AssetServer>, mut atlases: ResMut<Assets<TextureAtlasLayout>>) {
    let layout =
        TextureAtlasLayout::from_grid(UVec2::splat(192), 8, 10, Some(UVec2::splat(2)), None);
    assert_eq!(layout.size, UVec2::new(1550, 1938));
    c.insert_resource(GuideAssets {
        body: s.load("fonts/FiraSans-Regular.ttf"),
        bold: s.load("fonts/FiraSans-Bold.ttf"),
        mono: s.load("fonts/FiraMono-Medium.ttf"),
        heater: s.load("ui/svg/heater/raster/heater-atlas.png"),
        atlas: atlases.add(layout),
        breath: s.load("ui/svg/equipment/raster/atem-96.png"),
        payout: s.load("ui/svg/status/raster/resource-money-96.png"),
        shop: s.load("ui/svg/status/raster/nav-shop-96.png"),
        home: s.load("ui/svg/status/raster/nav-homebase-96.png"),
        field: s.load("studio/e184/field.png"),
        link: s.load("studio/e184/link.png"),
        workshop: s.load("studio/e184/workshop.png"),
    });
    c.spawn((
        Viewport,
        UiLayoutRoot::new_2d(),
        Dimension::from((853., 480.)),
    ))
    .with_children(|p| {
        p.spawn((
            Bounds,
            UiLayout::boundary()
                .pos1(Ab(16.))
                .pos2(Rl(100.) - Ab(16.))
                .pack(),
        ));
    });
}
fn viewport(w: Query<&Window, With<PrimaryWindow>>, mut q: Query<&mut Dimension, With<Viewport>>) {
    if let (Ok(w), Ok(mut d)) = (w.single(), q.single_mut()) {
        **d = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(
    bounds: Query<&Dimension, With<Bounds>>,
    v: Res<GuideView>,
    mut q: Query<&mut Node, With<GuideShell>>,
) {
    if let Ok(b) = bounds.single() {
        if b.x > 100. && b.y > 100. {
            let max = match v.guide.presentation() {
                Presentation::Loading(_) => (((b.y - 176.) * 1200. / 560.) + 26.).clamp(480., 875.),
                Presentation::Resume => 420.,
                _ => 510.,
            };
            for mut n in &mut q {
                n.width = px(b.x.min(max));
                n.max_height = px(b.y);
            }
        }
    }
}
fn activate(event: On<Activate>, buttons: Query<&GuideButton>, mut q: ResMut<ChoiceQueue>) {
    if let Ok(b) = buttons.get(event.entity) {
        q.0 = Some(b.0);
    }
}
fn choices(mut q: ResMut<ChoiceQueue>, mut v: ResMut<GuideView>) {
    if let Some(c) = q.0.take() {
        v.choose(c);
    }
}
fn paint(f: Res<InputFocus>, mut q: Query<(Entity, &Hovered, &mut BorderColor), With<Paint>>) {
    for (e, i, mut b) in &mut q {
        *b = BorderColor::all(if f.get() == Some(e) || i.get() {
            WARM
        } else {
            LINE
        });
    }
}
fn animate_heater(
    v: Res<GuideView>,
    time: Res<Time>,
    mut q: Query<(&mut HeaterPose, &mut ImageNode)>,
) {
    for (mut p, mut im) in &mut q {
        p.elapsed += time.delta_secs();
        p.frame = if v.guide.state().reduce_motion {
            0
        } else {
            (p.elapsed * 12.) as usize % 16
        };
        if let Some(a) = im.texture_atlas.as_mut() {
            a.index = p.bank * 16 + p.frame;
        }
    }
}
fn row() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(9.),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn text(
    p: &mut ChildSpawnerCommands,
    f: &GuideAssets,
    s: String,
    size: f32,
    c: Color,
    bold: bool,
    wrap: bool,
) {
    p.spawn((
        GuideText(s.clone()),
        Pickable::IGNORE,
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
        TextColor(c),
        Node {
            width: if wrap { percent(100.) } else { Val::Auto },
            min_width: px(0.),
            flex_shrink: if wrap { 1. } else { 0. },
            ..default()
        },
    ));
}
fn mono(p: &mut ChildSpawnerCommands, f: &GuideAssets, s: String, size: f32, c: Color) {
    p.spawn((
        GuideText(s.clone()),
        Pickable::IGNORE,
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(f.mono.clone()),
        TextColor(c),
        Node {
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn icon(p: &mut ChildSpawnerCommands, h: Handle<Image>, size: f32) {
    p.spawn((
        ImageNode::new(h),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    ));
}
fn mascot(p: &mut ChildSpawnerCommands, f: &GuideAssets, bank: usize, size: f32) {
    p.spawn((
        ImageNode::from_atlas_image(
            f.heater.clone(),
            TextureAtlas {
                layout: f.atlas.clone(),
                index: bank * 16,
            },
        ),
        HeaterPose {
            bank,
            frame: 0,
            elapsed: 0.,
        },
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    ));
}
fn button(p: &mut ChildSpawnerCommands, f: &GuideAssets, s: String, choice: Choice, primary: bool) {
    p.spawn((
        Button,
        TabIndex(0),
        GuideButton(choice, s.clone()),
        Paint,
        Node {
            min_height: px(31.),
            padding: UiRect::axes(px(12.), px(5.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(5.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(if primary { WARM } else { CARD }),
        BorderColor::all(LINE),
    ))
    .with_children(|c| text(c, f, s, 15., if primary { DARK } else { INK }, false, false));
}
fn status_strip(p: &mut ChildSpawnerCommands, v: &GuideView, f: &GuideAssets) {
    let state = v.guide.state();
    p.spawn((row(), Pickable::IGNORE)).with_children(|r| {
        for (k, h, done) in [
            ("breath", f.breath.clone(), state.has_used_breath),
            ("payout", f.payout.clone(), state.first_payout_received),
            ("tool", f.shop.clone(), state.first_tool_purchased),
        ] {
            r.spawn((
                Node {
                    flex_grow: 1.,
                    flex_basis: px(0.),
                    min_width: px(0.),
                    padding: UiRect::axes(px(6.), px(4.)),
                    column_gap: px(4.),
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(5.)),
                    ..default()
                },
                BackgroundColor(CARD),
                BorderColor::all(if done { GREEN } else { LINE }),
                Pickable::IGNORE,
            ))
            .with_children(|s| {
                icon(s, h, 28.);
                s.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        min_width: px(0.),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|c| {
                    text(c, f, v.t(&format!("step.{k}")), 13., INK, true, false);
                    mono(
                        c,
                        f,
                        v.t(if done { "step.done" } else { "step.open" }),
                        10.,
                        if done { GREEN } else { MUTED },
                    );
                });
            });
        }
    });
}
fn render(
    mut c: Commands,
    v: Res<GuideView>,
    f: Option<Res<GuideAssets>>,
    mut rendered: ResMut<Rendered>,
    roots: Query<Entity, With<GuideRoot>>,
) {
    let Some(f) = f else { return };
    if rendered.0 == Some(v.seq) {
        return;
    }
    rendered.0 = Some(v.seq);
    for e in &roots {
        c.entity(e).despawn();
    }
    let show = v.guide.presentation();
    if show == Presentation::Hidden {
        return;
    }
    let loading = matches!(show, Presentation::Loading(_));
    let resume = show == Presentation::Resume;
    c.spawn((
        GuideRoot,
        Pickable::IGNORE,
        Node {
            width: percent(100.),
            height: percent(100.),
            position_type: PositionType::Absolute,
            align_items: if loading {
                AlignItems::Center
            } else {
                AlignItems::Start
            },
            justify_content: if loading {
                JustifyContent::Center
            } else {
                JustifyContent::End
            },
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(16.)),
            ..default()
        },
        BackgroundColor(if loading {
            Color::srgb(0.016, 0.036, 0.058)
        } else {
            Color::NONE
        }),
    ))
    .with_children(|p| {
        p.spawn((
            GuideShell,
            Pickable::IGNORE,
            TabGroup::default(),
            Node {
                width: px(if loading {
                    620.
                } else if resume {
                    420.
                } else {
                    510.
                }),
                max_height: px(448.),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.),
                padding: UiRect::all(px(12.)),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(9.)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(LINE),
        ))
        .with_children(|shell| match show {
            Presentation::Loading(phase) => loading_panel(shell, &v, &f, phase),
            Presentation::Hint(step) => hint(shell, &v, &f, step),
            Presentation::Resume => {
                shell.spawn((row(), Pickable::IGNORE)).with_children(|r| {
                    if v.guide.state().mascot_enabled {
                        mask_small(r, &f, 4);
                    }
                    r.spawn((
                        Node {
                            flex_grow: 1.,
                            flex_direction: FlexDirection::Column,
                            min_width: px(0.),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|t| {
                        mono(t, &f, v.t("caption"), 11., ICE);
                        text(t, &f, v.t("resume.title"), 17., INK, true, true);
                        button(t, &f, v.t("button.repeat"), Choice::Repeat, true);
                    });
                });
            }
            Presentation::Complete => {
                head(shell, &v, &f, "done", 2);
                status_strip(shell, &v, &f);
                button(shell, &f, v.t("button.close"), Choice::Skip, false);
            }
            Presentation::Hidden => {}
        });
    });
}
fn mask_small(p: &mut ChildSpawnerCommands, f: &GuideAssets, bank: usize) {
    mascot(p, f, bank, 66.);
}
fn head(p: &mut ChildSpawnerCommands, v: &GuideView, f: &GuideAssets, key: &str, bank: usize) {
    p.spawn((row(), Pickable::IGNORE)).with_children(|r| {
        if v.guide.state().mascot_enabled {
            r.spawn((
                Node {
                    width: px(89.),
                    height: px(89.),
                    flex_shrink: 0.,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(12.)),
                    ..default()
                },
                BackgroundColor(CARD),
                BorderColor::all(LINE),
                Pickable::IGNORE,
            ))
            .with_children(|m| mascot(m, f, bank, 87.));
        }
        r.spawn((
            Node {
                flex_grow: 1.,
                flex_basis: px(0.),
                min_width: px(0.),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|h| {
            mono(h, f, v.t("caption"), 11., ICE);
            text(h, f, v.t(&format!("{key}.title")), 22., INK, true, true);
            text(h, f, v.t(&format!("{key}.body")), 15., MUTED, false, true);
        });
    });
}
fn hint(p: &mut ChildSpawnerCommands, v: &GuideView, f: &GuideAssets, step: Step) {
    let (key, bank) = match step {
        Step::Breath => ("breath", 0),
        Step::Payout => ("payout", 1),
        Step::Purchase => ("purchase", 2),
        Step::CoopHost => ("host", 1),
        Step::CoopGuest => ("guest", 1),
    };
    head(p, v, f, key, bank);
    status_strip(p, v, f);
    p.spawn((row(), Pickable::IGNORE)).with_children(|r| {
        button(r, f, v.t("button.skip"), Choice::Skip, false);
        if matches!(step, Step::Breath | Step::Payout) {
            text(
                r,
                f,
                v.core("onboarding.clear_ground"),
                12.,
                ICE,
                false,
                false,
            );
        } else if matches!(step, Step::CoopHost | Step::CoopGuest) {
            icon(r, f.home.clone(), 22.);
            text(
                r,
                f,
                v.core(if step == Step::CoopGuest {
                    "coop.status.connected_guest"
                } else {
                    "coop.status.connected_host"
                }),
                12.,
                ICE,
                false,
                false,
            );
        }
        r.spawn((
            Node {
                flex_grow: 1.,
                ..default()
            },
            Pickable::IGNORE,
        ));
        if matches!(step, Step::CoopHost | Step::CoopGuest) {
            button(
                r,
                f,
                v.t("button.understood"),
                Choice::AcknowledgeCoop,
                true,
            );
        }
    });
}
fn loading_panel(p: &mut ChildSpawnerCommands, v: &GuideView, f: &GuideAssets, phase: Loading) {
    let (key, h, tip) = match phase {
        Loading::Terrain => ("terrain", f.field.clone(), "terrain_tip"),
        Loading::Assets => ("assets", f.workshop.clone(), "assets_tip"),
        Loading::HostSnapshot => ("host", f.link.clone(), "host_tip"),
    };
    mono(p, f, v.t("loading.caption"), 12., ICE);
    text(p, f, v.t(&format!("loading.{key}")), 26., INK, true, false);
    p.spawn((
        ImageNode::new(h),
        Node {
            width: percent(100.),
            aspect_ratio: Some(1200. / 560.),
            border_radius: BorderRadius::all(px(6.)),
            ..default()
        },
        Pickable::IGNORE,
    ));
    p.spawn((row(), Pickable::IGNORE)).with_children(|r| {
        if v.guide.state().mascot_enabled {
            mascot(r, f, 4, 57.);
        }
        r.spawn((
            Node {
                flex_grow: 1.,
                flex_basis: px(0.),
                flex_direction: FlexDirection::Column,
                min_width: px(0.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|t| {
            text(
                t,
                f,
                v.t(&format!("loading.{tip}")),
                16.,
                MUTED,
                false,
                true,
            )
        });
    });
}
/// Review real shaped UI geometry. Ignore unrelated host overlays. Hidden must remain empty.
pub fn geometry_errors(
    shell: &Query<(&ComputedNode, &UiGlobalTransform), With<GuideShell>>,
    text: &Query<(
        &GuideText,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: &Query<(&GuideButton, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: &Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    w: &Window,
    expected: Presentation,
) -> Vec<String> {
    let mut errors = Vec::new();
    if expected == Presentation::Hidden {
        if shell.iter().count() != 0 || controls.iter().count() != 0 || text.iter().count() != 0 {
            errors.push("hidden guide still mounts controls".into());
        }
        return errors;
    }
    let Ok((n, pos)) = shell.single() else {
        return vec!["no unique shell".into()];
    };
    let center = pos.affine().translation;
    let lo = center - n.size() * 0.5;
    let hi = lo + n.size();
    let ext = Vec2::new(w.physical_width() as f32, w.physical_height() as f32);
    let fit = |mn: Vec2, mx: Vec2, lo: Vec2, hi: Vec2| {
        mn.cmpge(lo - Vec2::splat(1.)).all() && mx.cmple(hi + Vec2::splat(1.)).all()
    };
    if !fit(lo, hi, Vec2::ZERO, ext) {
        errors.push("shell outside viewport".into());
    }
    if text.iter().count() == 0 {
        errors.push("empty text".into());
    }
    for (t, n, info, p) in text {
        let mn = p.affine().translation - n.size() * 0.5;
        if info.glyphs.is_empty() || !fit(mn, mn + n.size().max(info.size), lo, hi) {
            errors.push(format!("out of bounds text: {}", t.0));
        }
    }
    let expected_buttons = match expected {
        Presentation::Loading(_) => 0,
        Presentation::Hint(Step::CoopHost | Step::CoopGuest) => 2,
        _ => 1,
    };
    if controls.iter().count() != expected_buttons {
        errors.push(format!("wrong controls: expected {expected_buttons}"));
    }
    for (t, n, p, cs) in controls {
        let mn = p.affine().translation - n.size() * 0.5;
        let mx = mn + n.size();
        if !fit(mn, mx, lo, hi) {
            errors.push(format!("out of bounds control: {}", t.1));
        }
        for &e in cs {
            if let Ok((child, at, info)) = children.get(e) {
                let cm = at.affine().translation - child.size() * 0.5;
                let cx = cm + info.map_or(child.size(), |t| child.size().max(t.size));
                if !fit(cm, cx, mn, mx) {
                    errors.push(format!("control caption outside: {}", t.1));
                }
            }
        }
    }
    errors
}
