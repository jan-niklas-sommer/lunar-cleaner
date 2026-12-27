//! E185 standalone native Lunex artwork browser. E163/E164 own the game.
use super::super::locale::{Catalog, Language};
use super::{art::ArtManifest, model::*};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{
        FocusCause, InputFocus,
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
use std::collections::BTreeMap;
pub const LABELS: &str = include_str!("labels.toml");
const PANEL: Color = Color::srgb(0.028, 0.063, 0.094);
const CARD: Color = Color::srgb(0.062, 0.128, 0.166);
const ACTIVE: Color = Color::srgb(0.10, 0.23, 0.27);
const ICE: Color = Color::srgb(0.55, 0.88, 0.94);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.66, 0.77, 0.81);
const LINE: Color = Color::srgb(0.23, 0.41, 0.44);
const WARM: Color = Color::srgb(1.0, 0.70, 0.36);
#[derive(Resource)]
pub struct GalleryView {
    gallery: Gallery,
    lang: Language,
    labels: Catalog,
    manifest: ArtManifest,
    seq: u64,
    pending_focus: Option<Art>,
}
impl GalleryView {
    pub fn new(gallery: Gallery, lang: Language) -> Result<Self, String> {
        let core = Catalog::proposals()?;
        let labels = Catalog::parse(LABELS)?;
        let manifest = ArtManifest::load()?;
        for m in labels.messages() {
            if core.get(&m.key).is_ok() {
                return Err(format!("E170 key duplicated: {}", m.key));
            }
        }
        for art in Art::ALL {
            let a = manifest.artwork(art);
            for l in [Language::De, Language::En] {
                labels.text(&a.title_key, l)?;
                labels.text(&a.description_key, l)?;
            }
        }
        Ok(Self {
            gallery,
            lang,
            labels,
            manifest,
            seq: 0,
            pending_focus: None,
        })
    }
    pub fn gallery(&self) -> &Gallery {
        &self.gallery
    }
    pub fn language(&self) -> Language {
        self.lang
    }
    pub fn manifest(&self) -> &ArtManifest {
        &self.manifest
    }
    pub fn set_language(&mut self, lang: Language) {
        if self.lang != lang {
            self.lang = lang;
            self.seq += 1;
        }
    }
    pub fn deliver(&mut self, snapshot: Snapshot) -> Result<(), String> {
        if self.gallery.snapshot() != &snapshot {
            self.gallery.deliver(snapshot)?;
            self.seq += 1;
        }
        Ok(())
    }
    fn select(&mut self, art: Art) {
        if self.gallery.select(art) {
            self.seq += 1;
            self.pending_focus = Some(art);
        }
    }
    fn t(&self, key: &str) -> String {
        self.labels
            .text(&format!("badges.{key}"), self.lang)
            .expect("validated E185 label")
    }
    fn title(&self, art: Art) -> String {
        self.labels
            .text(&self.manifest.artwork(art).title_key, self.lang)
            .expect("valid title")
    }
    fn description(&self, art: Art) -> String {
        self.labels
            .text(&self.manifest.artwork(art).description_key, self.lang)
            .expect("valid description")
    }
    fn local(&self, value: &LocalText) -> String {
        match self.lang {
            Language::De => value.de.clone(),
            Language::En => value.en.clone(),
        }
    }
    fn state_text(&self, row: &Entry) -> String {
        self.t(&format!(
            "state.{}",
            if self.gallery.unavailable(row) {
                "unavailable"
            } else {
                self.gallery.shown_state(row).key()
            }
        ))
    }
}
#[derive(Resource)]
pub struct GalleryAssets {
    pub body: Handle<Font>,
    pub bold: Handle<Font>,
    pub mono: Handle<Font>,
    pub images: BTreeMap<(Art, BadgeState, u32), Handle<Image>>,
}
impl GalleryAssets {
    pub fn image(&self, art: Art, state: BadgeState, size: u32) -> Handle<Image> {
        self.images[&(art, state, size)].clone()
    }
}
#[derive(Component)]
pub struct GalleryRoot;
#[derive(Component)]
pub struct GalleryShell;
#[derive(Component)]
pub struct BadgeCard {
    pub art: Art,
    pub displayed: BadgeState,
}
#[derive(Component)]
pub struct GalleryText(pub String);
#[derive(Component)]
pub struct SmallArt(pub u32);
#[derive(Component)]
pub struct SelectedDetail(pub Art);
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Resource, Default)]
struct Rendered(Option<u64>);
#[derive(Resource, Default)]
struct Queue(Option<Art>);
pub struct BadgeGalleryPlugin;
impl Plugin for BadgeGalleryPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        app.init_resource::<Rendered>()
            .init_resource::<Queue>()
            .add_observer(activate)
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (apply, render, restore_focus, paint, viewport).chain(),
            )
            .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute));
    }
}
fn setup(mut c: Commands, s: Res<AssetServer>, v: Res<GalleryView>) {
    let mut images = BTreeMap::new();
    for art in Art::ALL {
        for state in BadgeState::ALL {
            for &size in &v.manifest.sizes {
                images.insert(
                    (art, state, size),
                    s.load(v.manifest.artwork(art).raster(state, size)),
                );
            }
        }
    }
    c.insert_resource(GalleryAssets {
        body: s.load("fonts/FiraSans-Regular.ttf"),
        bold: s.load("fonts/FiraSans-Bold.ttf"),
        mono: s.load("fonts/FiraMono-Medium.ttf"),
        images,
    });
    c.spawn((
        Viewport,
        UiLayoutRoot::new_2d(),
        Dimension::from((853., 480.)),
    ))
    .with_children(|c| {
        c.spawn((
            Bounds,
            UiLayout::boundary()
                .pos1(Ab(14.))
                .pos2(Rl(100.) - Ab(14.))
                .pack(),
        ));
    });
}
fn activate(event: On<Activate>, cards: Query<&BadgeCard>, mut q: ResMut<Queue>) {
    if let Ok(card) = cards.get(event.entity) {
        q.0 = Some(card.art);
    }
}
fn apply(mut q: ResMut<Queue>, mut v: ResMut<GalleryView>) {
    if let Some(art) = q.0.take() {
        v.select(art);
    }
}
fn viewport(w: Query<&Window, With<PrimaryWindow>>, mut q: Query<&mut Dimension, With<Viewport>>) {
    if let (Ok(w), Ok(mut d)) = (w.single(), q.single_mut()) {
        **d = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(
    bounds: Query<&Dimension, With<Bounds>>,
    mut q: Query<&mut Node, With<GalleryShell>>,
) {
    if let Ok(b) = bounds.single() {
        if b.x > 100. && b.y > 100. {
            for mut n in &mut q {
                n.width = px(b.x.min(1080.));
                n.max_height = px(b.y);
            }
        }
    }
}
fn restore_focus(
    mut v: ResMut<GalleryView>,
    mut focus: ResMut<InputFocus>,
    cards: Query<(Entity, &BadgeCard)>,
) {
    if let Some(wanted) = v.pending_focus {
        if let Some((e, _)) = cards.iter().find(|(_, card)| card.art == wanted) {
            focus.set(e, FocusCause::Navigated);
            v.pending_focus = None;
        }
    }
}
fn paint(
    v: Res<GalleryView>,
    f: Res<InputFocus>,
    mut cards: Query<(
        Entity,
        &BadgeCard,
        &Hovered,
        &mut BorderColor,
        &mut BackgroundColor,
    )>,
) {
    for (e, card, h, mut border, mut bg) in &mut cards {
        let selected = v.gallery.selected() == card.art;
        *border = BorderColor::all(if f.get() == Some(e) {
            INK
        } else if h.get() || selected {
            WARM
        } else {
            LINE
        });
        bg.0 = if h.get() || selected { ACTIVE } else { CARD };
    }
}
fn row() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(8.),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn label(
    p: &mut ChildSpawnerCommands,
    f: &GalleryAssets,
    s: String,
    size: f32,
    c: Color,
    bold: bool,
    wrap: bool,
) {
    p.spawn((
        GalleryText(s.clone()),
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
fn mono(p: &mut ChildSpawnerCommands, f: &GalleryAssets, s: String, size: f32, c: Color) {
    p.spawn((
        GalleryText(s.clone()),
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
fn image(p: &mut ChildSpawnerCommands, h: Handle<Image>, size: f32) {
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
fn card(
    p: &mut ChildSpawnerCommands,
    v: &GalleryView,
    f: &GalleryAssets,
    row: &Entry,
    index: usize,
) {
    let state = v.gallery.shown_state(row);
    let selected = row.art == v.gallery.selected();
    p.spawn((
        Button,
        Hovered::default(),
        TabIndex(index as i32),
        BadgeCard {
            art: row.art,
            displayed: state,
        },
        Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            min_width: px(0.),
            height: px(121.),
            padding: UiRect::all(px(5.)),
            flex_direction: FlexDirection::Column,
            row_gap: px(1.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(7.)),
            ..default()
        },
        BackgroundColor(if selected { ACTIVE } else { CARD }),
        BorderColor::all(if selected { WARM } else { LINE }),
    ))
    .with_children(|c| {
        image(c, f.image(row.art, state, 192), 70.);
        label(c, f, v.title(row.art), 17., INK, true, false);
        mono(
            c,
            f,
            v.state_text(row),
            12.,
            if state == BadgeState::Earned {
                WARM
            } else if state == BadgeState::Started {
                ICE
            } else {
                MUTED
            },
        );
    });
}
fn detail(p: &mut ChildSpawnerCommands, v: &GalleryView, f: &GalleryAssets, dpi: f32) {
    let row_data = v.gallery.selected_entry();
    let art = row_data.art;
    let state = v.gallery.shown_state(row_data);
    p.spawn((
        SelectedDetail(art),
        Node {
            width: percent(100.),
            column_gap: px(11.),
            align_items: AlignItems::Center,
            padding: UiRect::all(px(9.)),
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::all(px(6.)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.041, 0.094, 0.129)),
        BorderColor::all(LINE),
    ))
    .with_children(|r| {
        image(r, f.image(art, state, 192), 80.);
        r.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(2.),
            ..default()
        })
        .with_children(|t| {
            mono(
                t,
                f,
                format!("{} / {}", v.t("gallery.detail"), v.state_text(row_data)),
                11.,
                ICE,
            );
            label(t, f, v.title(art), 21., INK, true, false);
            label(t, f, v.description(art), 14., MUTED, false, true);
            if let Eligibility::Disabled(reason) = &v.gallery.snapshot().eligibility {
                label(t, f, v.local(reason), 13., WARM, false, true);
            } else if let Some(detail) = v.gallery.visible_detail(row_data) {
                label(t, f, v.local(detail), 13., ICE, false, true);
            }
        });
        r.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4.),
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|s| {
            mono(s, f, v.t("gallery.small"), 10., MUTED);
            s.spawn(Node {
                column_gap: px(6.),
                align_items: AlignItems::End,
                ..default()
            })
            .with_children(|sizes| {
                for n in [24, 48, 96] {
                    sizes.spawn((
                        SmallArt(n),
                        ImageNode::new(f.image(art, state, n)),
                        Node {
                            width: px(n as f32 / dpi),
                            height: px(n as f32 / dpi),
                            flex_shrink: 0.,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                }
            });
        });
    });
}
fn render(
    mut c: Commands,
    mut v: ResMut<GalleryView>,
    f: Option<Res<GalleryAssets>>,
    mut rendered: ResMut<Rendered>,
    roots: Query<Entity, With<GalleryRoot>>,
    cards: Query<(Entity, &BadgeCard)>,
    focus: Res<InputFocus>,
    w: Query<&Window, With<PrimaryWindow>>,
) {
    let Some(f) = f else { return };
    if rendered.0 == Some(v.seq) {
        return;
    }
    rendered.0 = Some(v.seq);
    if let Some((_, card)) = cards.iter().find(|(e, _)| focus.get() == Some(*e)) {
        if v.pending_focus.is_none() {
            v.pending_focus = Some(
                if v.gallery
                    .snapshot()
                    .entries
                    .iter()
                    .any(|e| e.art == card.art)
                {
                    card.art
                } else {
                    v.gallery.selected()
                },
            );
        }
    }
    for e in &roots {
        c.entity(e).despawn();
    }
    let dpi = w
        .single()
        .map_or(1.5, |w| w.scale_factor() as f32)
        .max(0.75);
    let v = &*v;
    c.spawn((
        GalleryRoot,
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
            GalleryShell,
            TabGroup::default(),
            Node {
                width: px(825.),
                max_height: px(452.),
                padding: UiRect::all(px(12.)),
                row_gap: px(7.),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(8.)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(LINE),
        ))
        .with_children(|shell| {
            shell.spawn(row()).with_children(|r| {
                r.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.,
                    row_gap: px(1.),
                    min_width: px(0.),
                    ..default()
                })
                .with_children(|h| {
                    mono(h, &f, v.t("gallery.caption"), 12., ICE);
                    label(h, &f, v.t("gallery.title"), 26., INK, true, false);
                });
                r.spawn((
                    Node {
                        padding: UiRect::axes(px(10.), px(7.)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::End,
                        border: UiRect::all(px(1.)),
                        border_radius: BorderRadius::all(px(4.)),
                        ..default()
                    },
                    BackgroundColor(CARD),
                    BorderColor::all(LINE),
                ))
                .with_children(|h| {
                    mono(h, &f, v.t("gallery.preview"), 11., WARM);
                    label(h, &f, v.t("gallery.subtitle"), 13., MUTED, false, false);
                });
            });
            let entries = &v.gallery.snapshot().entries;
            for (ri, list) in entries.chunks(4).enumerate() {
                shell.spawn(row()).with_children(|r| {
                    for (i, entry) in list.iter().enumerate() {
                        card(r, v, &f, entry, ri * 4 + i);
                    }
                    for _ in list.len()..4 {
                        // Same transparent flex box model as real cards; the
                        // empty last slot must not stretch the three neighbours.
                        r.spawn((
                            Node {
                                flex_grow: 1.,
                                flex_basis: px(0.),
                                min_width: px(0.),
                                padding: UiRect::all(px(5.)),
                                border: UiRect::all(px(2.)),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ));
                    }
                });
            }
            detail(shell, v, &f, dpi);
        });
    });
}
/// Native proof geometry, physical small-image dimensions and actual card content.
pub fn geometry_errors(
    shell: &Query<(&ComputedNode, &UiGlobalTransform), With<GalleryShell>>,
    text: &Query<(
        &GalleryText,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: &Query<(&BadgeCard, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: &Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    smalls: &Query<(&SmallArt, &ComputedNode)>,
    w: &Window,
    expected: usize,
) -> Vec<String> {
    let mut errors = Vec::new();
    let Ok((n, pos)) = shell.single() else {
        return vec!["missing gallery shell".into()];
    };
    let c = pos.affine().translation;
    let lo = c - n.size() * 0.5;
    let hi = lo + n.size();
    let ext = Vec2::new(w.physical_width() as f32, w.physical_height() as f32);
    let fit = |mn: Vec2, mx: Vec2, lo: Vec2, hi: Vec2| {
        mn.cmpge(lo - Vec2::splat(1.)).all() && mx.cmple(hi + Vec2::splat(1.)).all()
    };
    if !fit(lo, hi, Vec2::ZERO, ext) {
        errors.push("gallery shell outside viewport".into());
    }
    if controls.iter().count() != expected {
        errors.push("wrong number of gallery controls".into());
    }
    for (t, n, layout, p) in text {
        let mn = p.affine().translation - n.size() * 0.5;
        if layout.glyphs.is_empty() || !fit(mn, mn + n.size().max(layout.size), lo, hi) {
            errors.push(format!("gallery text out of bounds {}", t.0));
        }
    }
    for (card, n, p, cs) in controls {
        let mn = p.affine().translation - n.size() * 0.5;
        let mx = mn + n.size();
        if !fit(mn, mx, lo, hi) {
            errors.push(format!("card clipped {:?}", card.art));
        }
        for &e in cs {
            if let Ok((child, at, layout)) = children.get(e) {
                let cm = at.affine().translation - child.size() * 0.5;
                let cx = cm + layout.map_or(child.size(), |text| child.size().max(text.size));
                if !fit(cm, cx, mn, mx) {
                    errors.push(format!("caption/image outside card {:?}", card.art));
                }
            }
        }
    }
    // Actual computed geometry: ensure the partial second row aligns with
    // the same columns of the complete row, to within one physical pixel.
    if expected == 7 && controls.iter().count() == 7 {
        let mut measured: Vec<_> = controls
            .iter()
            .map(|(_, n, p, _)| (p.affine().translation, n.size()))
            .collect();
        measured.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        let (first, second) = measured.split_at_mut(4);
        first.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        second.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        for (i, (a, b)) in first.iter().zip(second.iter()).enumerate() {
            if (a.0.x - b.0.x).abs() > 1.1 || (a.1.x - b.1.x).abs() > 1.1 {
                errors.push(format!("gallery column {} not aligned", i + 1));
            }
        }
    }
    if smalls.iter().count() != 3 {
        errors.push("missing small art".into());
    }
    for (s, n) in smalls {
        if (n.size() - Vec2::splat(s.0 as f32)).abs().max_element() > 1.1 {
            errors.push(format!(
                "small source {} not native pixel size: {:?}",
                s.0,
                n.size()
            ));
        }
    }
    errors
}
