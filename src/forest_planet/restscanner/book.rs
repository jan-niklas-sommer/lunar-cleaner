//! Additional page within the existing E265 map lease. The book never owns a
//! gameplay focus flag. M/Esc, pause, disconnect and rearm stay with E265.
pub(crate) use crate::restscanner::page::*;
use crate::{
    cozy_menu::{FieldbookCamera, brand},
    restscanner::{areas::Scope, chart, survey::Order},
};
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, UiLayout, UiLayoutRoot, UiSystems};

const INK: Color = Color::srgb_u8(23, 61, 66);
const MOSS: Color = Color::srgb_u8(48, 96, 81);
const RUST: Color = Color::srgb_u8(147, 62, 34);
const PAPER: Color = Color::srgb_u8(255, 244, 213);

#[derive(Resource)]
pub struct Art {
    pub regular: Handle<Font>,
    pub bold: Handle<Font>,
    pub map: Handle<Image>,
    paper: Handle<Image>,
    pub lens: Handle<Image>,
    display: Handle<Font>,
    plaque: [Handle<Image>; 2],
    rest: [Handle<Image>; 2],
    pub slip: Handle<Image>,
}
impl Art {
    pub fn font(&self, size: f32, bold: bool) -> TextFont {
        // Page titles share the main menu's display face.
        TextFont::from_font_size(size).with_font(if bold && size >= 34. {
            self.display.clone()
        } else if bold {
            self.bold.clone()
        } else {
            self.regular.clone()
        })
    }
    pub fn ready(&self, server: &AssetServer) -> bool {
        [&self.regular, &self.bold, &self.display]
            .iter()
            .all(|h| server.is_loaded_with_dependencies(h.id()))
            && [&self.lens, &self.slip]
                .into_iter()
                .chain(&self.plaque)
                .chain(&self.rest)
                .all(|h| server.is_loaded_with_dependencies(h.id()))
    }
}

pub fn install(app: &mut App) -> Result<(), String> {
    // The main menu's painted frame in its ivory reading version, embedded
    // so the sealed E247 asset inventory stays untouched.
    let paper = Image::from_buffer(
        include_bytes!("../../../assets/ui/alw/foundation/sheet-ivory.png"),
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| format!("ui/alw/foundation/sheet-ivory.png: {e}"))?;
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let book = images.add(paper);
    let map = images.add(chart::texture(
        chart::SIDE,
        vec![0; 4 * chart::SIDE * chart::SIDE],
    ));
    let server = app.world().resource::<AssetServer>();
    let art = Art {
        regular: server.load("fonts/FiraSans-Regular.ttf"),
        bold: server.load(brand::FONT_ACTION),
        display: server.load(brand::FONT_DISPLAY),
        map,
        paper: book,
        lens: server.load("ui/alw/icons/raster/ice-snow-96.png"),
        plaque: [brand::Plaque::Long, brand::Plaque::Short].map(|p| server.load(p.path())),
        rest: [brand::State::Normal, brand::State::Disabled].map(|state| {
            server.load(
                brand::material(brand::SurfaceKind::Button, brand::Tone::Secondary, state).path,
            )
        }),
        slip: server.load(brand::PLAQUE),
    };
    app.insert_resource(art)
        .init_resource::<Page>()
        .add_systems(Startup, setup)
        .add_systems(PostUpdate, resize.before(UiSystems::Compute))
        .add_systems(
            PostUpdate,
            (draw, position)
                .chain()
                .after(super::update)
                .after(UiSystems::Compute)
                .before(bevy::ui::UiSystems::Layout),
        );
    Ok(())
}

#[derive(Component)]
struct Layout;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Layer;
fn setup(mut c: Commands) {
    c.spawn((
        UiLayoutRoot::new_2d(),
        Layout,
        Dimension::from((SIZE.x, SIZE.y)),
        Pickable::IGNORE,
    ))
    .with_children(|v| {
        v.spawn((
            Bounds,
            Pickable::IGNORE,
            UiLayout::boundary()
                .pos1(Ab((0., 0.)))
                .pos2(Ab((SIZE.x, SIZE.y)))
                .pack(),
        ));
    });
}
fn resize(
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut layout: Single<&mut Dimension, With<Layout>>,
) {
    if let Ok(w) = windows.single() {
        let size = w.size() / scale.0;
        if ***layout != size {
            ***layout = size;
        }
    }
}
fn position(
    view: Single<&Dimension, With<Layout>>,
    bounds: Single<&Dimension, With<Bounds>>,
    mut sheets: Query<(&mut Node, &mut UiTransform), With<Sheet>>,
) {
    if bounds.x < 1. || bounds.y < 1. {
        return;
    }
    let v = Vec2::new(view.x, view.y);
    let size = Vec2::new(bounds.x, bounds.y);
    let (_, zoom) = fit(v);
    let top = (v - size) * 0.5;
    for (mut node, mut transform) in &mut sheets {
        node.set_if_neq(rect(top.x, top.y, size.x, size.y));
        transform.set_if_neq(UiTransform::from_scale(Vec2::splat(zoom)));
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}
fn picture(c: &mut Commands, parent: Entity, image: &Handle<Image>, n: Node) -> Entity {
    c.spawn((
        ChildOf(parent),
        Pickable::IGNORE,
        ImageNode::new(image.clone()).with_mode(NodeImageMode::Stretch),
        n,
    ))
    .id()
}
fn line(c: &mut Commands, root: Entity, p: Vec2, q: Vec2, color: Color, w: f32) {
    let mid = (p + q) * 0.5;
    let length = p.distance(q);
    if length < 0.1 {
        return;
    }
    c.spawn((
        ChildOf(root),
        Pickable::IGNORE,
        BackgroundColor(color),
        rect(mid.x - length * 0.5, mid.y - w * 0.5, length, w),
        UiTransform::from_rotation(Rot2::radians((q - p).to_angle())),
    ));
}
fn text(
    c: &mut Commands,
    parent: Entity,
    a: &Art,
    value: impl Into<String>,
    x: f32,
    y: f32,
    width: f32,
    size: f32,
    bold: bool,
    color: Color,
    align: Justify,
) {
    c.spawn((
        ChildOf(parent),
        Pickable::IGNORE,
        Text::new(value),
        a.font(size, bold),
        TextColor(color),
        TextLayout::justify(align),
        Node {
            height: Val::Auto,
            ..rect(x, y, width, 0.)
        },
    ));
}
fn number(c: &mut Commands, parent: Entity, a: &Art, n: usize, xy: Vec2, selected: bool) {
    let d = if selected { 30. } else { 26. };
    let chip = c
        .spawn((
            ChildOf(parent),
            Pickable::IGNORE,
            Node {
                border: UiRect::all(px(2.)),
                border_radius: BorderRadius::all(px(99.)),
                ..rect(xy.x - d / 2., xy.y - d / 2., d, d)
            },
            BackgroundColor(if selected { RUST } else { INK }),
            BorderColor::all(PAPER),
        ))
        .id();
    text(
        c,
        chip,
        a,
        (n + 1).to_string(),
        -2.,
        d * 0.5 - 12.5,
        d,
        16.,
        true,
        PAPER,
        Justify::Center,
    );
}

fn button(
    c: &mut Commands,
    parent: Entity,
    page: &Page,
    a: &Art,
    b: Action,
    r: Rect,
    caption: String,
    active: bool,
) {
    let on = page.enabled(b);
    let focus = on && page.hover == Some(b);
    let lit = focus || active;
    // Same rule as the main menu: the plaque marks the choice. Square page
    // arrows are too narrow for it and use the warm button instead.
    let shape = brand::Plaque::for_size(r.width(), r.height());
    let plain = |image: &Handle<Image>, tone, state| {
        brand::material(brand::SurfaceKind::Button, tone, state).image(image.clone())
    };
    let image = match (lit, shape) {
        (true, Some(shape)) => {
            ImageNode::new(a.plaque[usize::from(shape == brand::Plaque::Short)].clone())
                .with_mode(shape.mode())
        }
        (true, None) => {
            let mut image = plain(&a.rest[0], brand::Tone::Secondary, brand::State::Normal);
            image.color = Color::srgb(1.35, 1.25, 1.05);
            image
        }
        (false, _) if on => plain(&a.rest[0], brand::Tone::Secondary, brand::State::Normal),
        (false, _) => plain(&a.rest[1], brand::Tone::Secondary, brand::State::Disabled),
    };
    let id = c
        .spawn((
            ChildOf(parent),
            Pickable::IGNORE,
            image,
            rect(r.min.x, r.min.y, r.width(), r.height()),
        ))
        .id();
    let color = match (lit && shape.is_some(), on) {
        (true, true) if focus => RUST,
        (true, true) => INK,
        (true, false) => MOSS,
        (false, true) => brand::CREAM,
        (false, false) => brand::MUTED,
    };
    text(
        c,
        id,
        a,
        caption,
        1.,
        r.height() * 0.5 - 13.,
        r.width() - 2.,
        19.,
        on,
        color,
        Justify::Center,
    );
    if focus {
        line(
            c,
            id,
            Vec2::new(0.35 * r.width(), r.height() - 8.),
            Vec2::new(0.65 * r.width(), r.height() - 8.),
            color,
            2.,
        );
    }
}
fn draw(
    mut c: Commands,
    page: Res<Page>,
    art: Res<Art>,
    server: Res<AssetServer>,
    camera: Query<Entity, With<FieldbookCamera>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    old: Query<Entity, With<Layer>>,
    mut last: Local<Option<(Page, Vec2, Entity)>>,
) {
    let visible = camera
        .single()
        .ok()
        .zip(windows.single().ok())
        .filter(|_| page.map && art.ready(&server));
    let Some((camera, w)) = visible else {
        if last.take().is_some() {
            for e in &old {
                c.entity(e).despawn();
            }
        }
        return;
    };
    let size = w.size() / scale.0;
    if last
        .as_ref()
        .is_some_and(|(p, s, k)| *p == *page && *s == size && *k == camera)
    {
        return;
    }
    *last = Some((page.clone(), size, camera));
    for e in &old {
        c.entity(e).despawn();
    }
    let l = page.lang;
    let a = &*art;
    let root = c
        .spawn((
            Layer,
            GlobalZIndex(125),
            UiTargetCamera(camera),
            Pickable::IGNORE,
            rect(0., 0., size.x, size.y),
        ))
        .id();
    if !page.open {
        let s = if page.shortcut {
            l.text("V    Frostspuren", "V    Frost traces")
        } else {
            l.text("Frostspuren", "Frost traces")
        };
        button(
            &mut c,
            root,
            &page,
            a,
            Action::Toggle,
            tab(size),
            s.into(),
            false,
        );
        return;
    }
    let book = picture(&mut c, root, &a.paper, rect(0., 0., SIZE.x, SIZE.y));
    c.entity(book).insert((
        Sheet,
        UiTransform::default(),
        ImageNode::new(a.paper.clone()).with_mode(brand::sheet_mode()),
    ));
    // Quiet separation between chart and list instead of a ring binding.
    line(
        &mut c,
        book,
        Vec2::new(580., 62.),
        Vec2::new(580., 604.),
        INK.with_alpha(0.16),
        2.,
    );
    let c = &mut c;
    text(
        c,
        book,
        a,
        l.text(
            "WALDPLANET     /     FELDBUCH",
            "FOREST PLANET     /     FIELDBOOK",
        ),
        87.,
        53.,
        373.,
        15.,
        true,
        RUST,
        Justify::Left,
    );
    text(
        c,
        book,
        a,
        l.text("Frostspuren", "Frost traces"),
        85.,
        71.,
        347.,
        38.,
        true,
        INK,
        Justify::Left,
    );
    if page.chart {
        picture(
            c,
            book,
            &a.map,
            rect(
                MAP.x - DIAMETER / 2.,
                MAP.y - DIAMETER / 2.,
                DIAMETER,
                DIAMETER,
            ),
        );
        let pins = page.pins();
        for &(i, point, at) in &pins {
            if point.distance(at) < 1. {
                continue;
            }
            line(c, book, point, at, PAPER, 4.);
            let color = if i == page.selected { RUST } else { INK };
            line(c, book, point, at, color, 1.8);
            c.spawn((
                ChildOf(book),
                Pickable::IGNORE,
                BackgroundColor(color),
                Node {
                    border_radius: BorderRadius::all(px(5.)),
                    ..rect(point.x - 2.5, point.y - 2.5, 5., 5.)
                },
            ));
        }
        for (i, _, at) in pins {
            number(c, book, a, i, at, i == page.selected);
        }
    } else {
        picture(c, book, &a.lens, rect(MAP.x - 24., MAP.y - 58., 48., 48.));
        text(
            c,
            book,
            a,
            l.text("Zeichne Karte …", "Drawing map …"),
            84.,
            MAP.y + 5.,
            432.,
            21.,
            true,
            MOSS,
            Justify::Center,
        );
    }
    text(
        c,
        book,
        a,
        &page.radius,
        84.,
        131.,
        172.,
        16.,
        true,
        RUST,
        Justify::Left,
    );
    if page.detail {
        text(
            c,
            book,
            a,
            l.text("LUPE", "DETAIL"),
            401.,
            131.,
            120.,
            15.,
            true,
            MOSS,
            Justify::Right,
        );
    }
    for (b, r) in buttons() {
        let (s, highlight) = match b {
            Action::Area => (
                format!(
                    "O    {}  ›",
                    match page.scope {
                        Scope::Here => l.text("Standort", "My position").into(),
                        Scope::Pin => l.text("Wegmarke", "Map pin").into(),
                        Scope::Village(i) => format!("{} {i}", l.text("Dorf", "Village")),
                        Scope::Witness(_) => l.text("Fernfund", "Distant frost").into(),
                    }
                ),
                page.scope != Scope::Here,
            ),
            Action::Order if page.route && page.route_count > 0 => {
                (l.text("Route   ·   Tab", "Route   ·   Tab").into(), true)
            }
            Action::Order => (
                format!(
                    "{}   ·   Tab",
                    match page.order {
                        Order::Remnants => l.text("Reste zuerst", "Remnants first"),
                        Order::Nearest => l.text("Nächste zuerst", "Nearest first"),
                        Order::Objects => l.text("Nur Objekte", "Objects only"),
                    }
                ),
                false,
            ),
            Action::Radius => (
                if page.near {
                    l.text("N    Weitblick", "N    Widen")
                } else {
                    l.text("N    Nahbereich", "N    Nearby")
                }
                .into(),
                page.near,
            ),
            Action::Zoom => (
                if page.detail {
                    l.text("Z    Übersicht", "Z    Overview")
                } else {
                    l.text("Z    Lupe", "Z    Detail")
                }
                .into(),
                page.detail,
            ),
            Action::Toggle => (
                (if page.shortcut {
                    l.text("V    Weltkarte", "V    World map")
                } else {
                    l.text("Weltkarte", "World map")
                })
                .into(),
                false,
            ),
            Action::Route => (
                if page.route {
                    l.text("R    Weg aus", "R    Hide path")
                } else {
                    l.text("R    Weg", "R    Plan path")
                }
                .into(),
                page.route,
            ),
            Action::Prev => ("‹".into(), false),
            Action::Next => ("›".into(), false),
            Action::Pick(_) => unreachable!(),
        };
        if matches!(b, Action::Prev | Action::Next) {
            let h = page.hover == Some(b);
            let fill = if h {
                RUST
            } else if page.enabled(b) {
                INK
            } else {
                MOSS
            };
            let pos = r.center();
            let id = c
                .spawn((
                    ChildOf(book),
                    Pickable::IGNORE,
                    BackgroundColor(fill),
                    Node {
                        border_radius: BorderRadius::all(px(23.)),
                        ..rect(pos.x - 20., pos.y - 20., 40., 40.)
                    },
                ))
                .id();
            let sign = if b == Action::Prev { -1. } else { 1. };
            for dy in [-8., 8.] {
                line(
                    c,
                    id,
                    Vec2::new(20. - 3. * sign, 20. + dy),
                    Vec2::new(20. + 4. * sign, 20.),
                    PAPER,
                    2.7,
                );
            }
        } else {
            button(c, book, &page, a, b, r, s, highlight);
        }
    }
    text(
        c,
        book,
        a,
        &page.context,
        637.,
        114.,
        357.,
        17.,
        true,
        if page.route || page.limited {
            RUST
        } else {
            MOSS
        },
        Justify::Left,
    );
    for (i, item) in page.lines.iter().enumerate() {
        let r = row(i);
        let selected = item.id == page.selected;
        let hover = page.hover == Some(Action::Pick(item.id));
        if selected || hover {
            let mut plaque = ImageNode::new(a.plaque[0].clone())
                .with_mode(brand::Plaque::Long.mode());
            if !selected {
                plaque.color = Color::WHITE.with_alpha(0.45);
            }
            c.spawn((
                ChildOf(book),
                Pickable::IGNORE,
                plaque,
                rect(r.min.x - 5., r.min.y - 2., r.width() + 9., r.height() + 5.),
            ));
        } else {
            line(
                c,
                book,
                r.min + Vec2::new(4., r.height()),
                r.max - Vec2::X * 4.,
                Color::srgba(0.27, 0.27, 0.18, 0.28),
                1.,
            );
        }
        number(c, book, a, item.id, Vec2::new(656., r.center().y), selected);
        let color = INK;
        text(
            c,
            book,
            a,
            &item.title,
            681.,
            r.min.y + 8.,
            249.,
            20.,
            true,
            color,
            Justify::Left,
        );
        text(
            c,
            book,
            a,
            &item.right,
            924.,
            r.min.y + 9.,
            126.,
            18.,
            true,
            INK,
            Justify::Right,
        );
        text(
            c,
            book,
            a,
            &item.note,
            681.,
            r.min.y + 32.,
            368.,
            17.,
            false,
            INK,
            Justify::Left,
        );
    }
    if page.lines.is_empty() {
        picture(c, book, &a.lens, rect(819., 215., 56., 56.));
        let empty = page.empty_label();
        text(
            c,
            book,
            a,
            empty,
            630.,
            282.,
            438.,
            21.,
            true,
            INK,
            Justify::Center,
        );
        text(
            c,
            book,
            a,
            l.text(
                "Standort oder Blickwinkel ändern",
                "Try a different position or angle",
            ),
            630.,
            316.,
            438.,
            17.,
            false,
            MOSS,
            Justify::Center,
        );
    }
    let note = if page.route && !page.route_checked {
        l.text("Keine aktuelle Weggrundlage", "Current path data unavailable")
    } else if page.route {
        l.text(
            "Nur Orientierung · Vor Ort prüfen",
            "Guide only · Check the ground as you go",
        )
    } else if page.detail {
        l.text(
            "Weiß   Eis      Blau   Rest      Grün   frei",
            "White   ice     Blue   frost     Green   clear",
        )
    } else if page.scope != Scope::Here {
        l.text(
            "Entfernung ab Standort · Nur Boden",
            "Distance from you · Ground only",
        )
    } else if !page.objects_ready {
        l.text("Objektprüfung ausstehend", "Awaiting object checks")
    } else if page.count > 0 && !page.can_zoom {
        l.text(
            "Belag nur am Kontaktpunkt · keine Bodenfläche",
            "Local coating only · no ground area",
        )
    } else {
        l.text(
            "Objekte im Werkzeugbereich · Winkel prüfen",
            "Objects in tool range · Check angle",
        )
    };
    text(
        c,
        book,
        a,
        &page.footer,
        635.,
        425.,
        438.,
        17.,
        true,
        RUST,
        Justify::Left,
    );
    text(
        c,
        book,
        a,
        note,
        635.,
        451.,
        438.,
        16.,
        false,
        MOSS,
        Justify::Left,
    );
    text(
        c,
        book,
        a,
        &page.progress,
        635.,
        488.,
        438.,
        18.,
        true,
        INK,
        Justify::Left,
    );
    if page.count > 0 {
        text(
            c,
            book,
            a,
            format!("{} / {}", page.selected + 1, page.count),
            934.,
            113.,
            125.,
            17.,
            true,
            INK,
            Justify::Right,
        );
    }
}
