//! Optional page for the existing Lunex fieldbook. The caller owns focus,
//! key bindings, simulation and camera. This page never pauses another player.
#[allow(dead_code)]
#[path = "../../menu/brand.rs"]
mod brand;
use super::{Family, FindId, MuseumCase, notes};
use bevy::{prelude::*, window::PrimaryWindow};
use bevy_lunex::prelude::{Ab, Dimension, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;

const SIZE: Vec2 = Vec2::new(1160., 660.);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MOSS: Color = Color::srgb_u8(50, 93, 82);
const RUST: Color = Color::srgb_u8(150, 65, 38);

#[derive(Component)]
pub struct BookCamera;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageAction {
    Close,
    Family(Family),
    Turn(i32),
    OtherFind,
    Study,
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Journal {
    pub open: bool,
    pub study: bool,
    pub family: Family,
    pub selected: Option<FindId>,
    pub hover: Option<PageAction>,
    /// Set only for a render texture or an integration with its own UI viewport.
    pub viewport: Option<Vec2>,
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            open: false,
            study: false,
            family: Family::Fossil,
            selected: None,
            hover: None,
            viewport: None,
        }
    }
}

fn first(case: &MuseumCase, family: Family) -> Option<FindId> {
    case.catalog
        .sites()
        .iter()
        .map(|s| s.id)
        .find(|&id| id.family == family && case.book.contains(id))
}

fn slot(f: Family) -> Vec2 {
    let n = f as usize;
    Vec2::new(78. + (n % 4) as f32 * 112., 179. + (n / 4) as f32 * 143.)
}

fn fit(viewport: Vec2) -> (Vec2, f32) {
    let room = (viewport / SIZE).min_element() * 0.965;
    // Keep the 720p page on whole pixels for Fira's small print.
    let zoom = if (1.0..1.12).contains(&room) {
        1.
    } else {
        room
    };
    ((viewport - SIZE * zoom) * 0.5, zoom)
}

impl Journal {
    /// Reconcile local focus with the current confirmed snapshot. An empty
    /// or detached session must release keyboard and pointer focus as well.
    pub fn reconcile(&mut self, case: Option<&MuseumCase>) {
        let Some(case) = case.filter(|case| case.confirmed().is_some()) else {
            self.open = false;
            self.study = false;
            self.selected = None;
            self.hover = None;
            return;
        };
        if !self.open {
            return;
        }
        let visible = self
            .selected
            .filter(|id| id.family == self.family && case.book.contains(*id))
            .or_else(|| first(case, self.family));
        if self.selected != visible {
            self.study = false;
            self.selected = visible;
            self.hover = None;
        }
    }

    pub fn show(&mut self, case: &MuseumCase, recent: Option<FindId>) {
        if !case.book.available() {
            self.reconcile(None);
            return;
        }
        self.open = true;
        self.study = false;
        self.hover = None;
        if let Some(id) = recent.filter(|id| case.book.contains(*id)) {
            self.family = id.family;
            self.selected = Some(id);
        } else {
            self.selected = first(case, self.family);
        }
    }

    pub fn study_id(&self, case: &MuseumCase) -> Option<FindId> {
        (self.open && self.study)
            .then(|| {
                self.selected
                    .filter(|id| id.family == self.family && case.book.contains(*id))
            })
            .flatten()
    }

    pub fn navigate(&mut self, case: &MuseumCase, action: PageAction) {
        match action {
            PageAction::Close => {
                self.open = false;
                self.hover = None;
                self.study = false;
            }
            PageAction::Study => {
                let known = self
                    .selected
                    .filter(|id| id.family == self.family && case.book.contains(*id))
                    .or_else(|| first(case, self.family));
                if self.open && known.is_some() {
                    self.selected = known;
                    self.study = !self.study;
                }
            }
            PageAction::Family(family) => {
                self.study = false;
                self.family = family;
                self.selected = first(case, family);
            }
            PageAction::Turn(step) => {
                let index = (self.family as i32 + step).rem_euclid(Family::ALL.len() as i32);
                self.navigate(case, PageAction::Family(Family::ALL[index as usize]));
            }
            PageAction::OtherFind => {
                let mut known = case
                    .catalog
                    .sites()
                    .iter()
                    .map(|s| s.id)
                    .filter(|&id| id.family == self.family && case.book.contains(id));
                let next = known
                    .find(|&id| Some(id) == self.selected)
                    .and_then(|_| known.next());
                self.selected = next.or_else(|| first(case, self.family));
            }
        }
    }

    /// Same dimensions, centering and scale as the Lunex sheet. Cursor and
    /// viewport are logical pixels, after division by the owner's UiScale.
    pub fn on_plate(viewport: Vec2, cursor: Vec2) -> bool {
        let (origin, zoom) = fit(viewport);
        zoom.is_finite()
            && zoom > 0.
            && cursor.is_finite()
            && Rect::new(713., 94., 979., 360.).contains((cursor - origin) / zoom)
    }

    pub fn hit(viewport: Vec2, cursor: Vec2) -> Option<PageAction> {
        let (origin, zoom) = fit(viewport);
        if !zoom.is_finite() || zoom <= 0. || !cursor.is_finite() {
            return None;
        }
        let p = (cursor - origin) / zoom;
        for family in Family::ALL {
            if Rect::from_corners(slot(family), slot(family) + Vec2::new(108., 138.)).contains(p) {
                return Some(PageAction::Family(family));
            }
        }
        if Rect::new(979., 140., 1074., 249.).contains(p) {
            return Some(PageAction::Study);
        }
        if Rect::new(630., 532., 924., 596.).contains(p) {
            return Some(PageAction::OtherFind);
        }
        if Rect::new(924., 532., 1096., 596.).contains(p) {
            return Some(PageAction::Close);
        }
        if Rect::new(82., 550., 260., 601.).contains(p) {
            return Some(PageAction::Turn(-1));
        }
        if Rect::new(298., 550., 523., 601.).contains(p) {
            return Some(PageAction::Turn(1));
        }
        None
    }
}

#[derive(Resource)]
pub(crate) struct Art {
    pub paper: BTreeMap<&'static str, Handle<Image>>,
    plates: BTreeMap<(Family, bool), Handle<Image>>,
    details: BTreeMap<(Family, u16), Handle<Image>>,
    fonts: [Handle<Font>; 3],
}

impl Art {
    pub(crate) fn ready(&self, server: &AssetServer) -> bool {
        self.paper
            .values()
            .chain(self.plates.values())
            .chain(self.details.values())
            .all(|i| server.is_loaded_with_dependencies(i.id()))
            && self
                .fonts
                .iter()
                .all(|f| server.is_loaded_with_dependencies(f.id()))
    }
    pub(crate) fn font(&self, size: f32, bold: bool) -> TextFont {
        // Page titles share the main menu's display face.
        let face = if bold && size >= 34. { 2 } else { usize::from(bold) };
        TextFont {
            font: self.fonts[face].clone().into(),
            ..TextFont::from_font_size(size)
        }
    }
}

pub struct MuseumBookPlugin;
/// Order the session owner before this set and its book input after it.
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Hash)]
pub struct SyncJournal;

fn reconcile(mut journal: ResMut<Journal>, case: Option<Res<MuseumCase>>) {
    journal.reconcile(case.as_deref());
}
#[derive(Component)]
struct View;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Paper;
#[derive(Component)]
struct Page;

impl Plugin for MuseumBookPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Journal>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                reconcile
                    .in_set(SyncJournal)
                    .before(super::vitrine::PrepareVitrine),
            )
            .add_systems(PostUpdate, resize.before(UiSystems::Compute))
            .add_systems(
                PostUpdate,
                (draw, position)
                    .chain()
                    .after(UiSystems::Compute)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

fn prepare(mut c: Commands, s: Res<AssetServer>) {
    let mut plates = BTreeMap::new();
    for family in Family::ALL {
        for known in [false, true] {
            let suffix = if known { "" } else { "_unknown" };
            plates.insert(
                (family, known),
                s.load(format!("museum/illustrations/{}{suffix}.png", family.key())),
            );
        }
    }
    // These are authored story plates, independent of how many objects
    // the world owner permits. Extra tuning slots use the family's plate.
    let details = notes::DETAIL_PLATES
        .into_iter()
        .map(|(f, slot)| {
            let handle = s.load(format!("museum/illustrations/{}_{slot}.png", f.key()));
            ((f, slot), handle)
        })
        .collect();
    c.insert_resource(Art {
        details,
        paper: [
            "book",
            "seal",
            "slot",
            "selection",
            "label",
            "lens",
            "pen",
            "stand",
        ]
        .into_iter()
        .map(|name| {
            // The album lies in the main menu's painted ivory frame.
            let path = if name == "book" {
                brand::SHEET_IVORY.to_owned()
            } else {
                format!("museum/paper/{name}.png")
            };
            (name, s.load(path))
        })
        .collect(),
        plates,
        fonts: [
            s.load("fonts/FiraSans-Regular.ttf"),
            s.load(brand::FONT_ACTION),
            s.load(brand::FONT_DISPLAY),
        ],
    });
    c.spawn((
        UiLayoutRoot::new_2d(),
        View,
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
    ui: Res<UiScale>,
    page: Res<Journal>,
    mut viewport: Single<&mut Dimension, With<View>>,
) {
    if let Some(size) = page
        .viewport
        .or_else(|| windows.single().ok().map(Window::size))
    {
        let size = size / ui.0.max(0.01);
        if ***viewport != size {
            ***viewport = size;
        }
    }
}

fn position(
    view: Single<&Dimension, With<View>>,
    bounds: Single<&Dimension, With<Bounds>>,
    mut sheets: Query<(&mut Node, &mut UiTransform), With<Paper>>,
) {
    if bounds.x < 1. || bounds.y < 1. {
        return;
    }
    let size = Vec2::new(bounds.x, bounds.y);
    let viewport = Vec2::new(view.x, view.y);
    let (_, zoom) = fit(viewport);
    // Bevy scales about the centre, so place the unscaled sheet there first.
    let top = (viewport - size) * 0.5;
    for (mut node, mut transform) in &mut sheets {
        node.set_if_neq(rect(top.x, top.y, size.x, size.y));
        transform.set_if_neq(UiTransform::from_scale(Vec2::splat(zoom)));
    }
}

pub(crate) fn rect(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(width),
        height: px(height),
        ..default()
    }
}

pub(crate) fn picture(
    c: &mut Commands,
    parent: Entity,
    image: &Handle<Image>,
    node: Node,
) -> Entity {
    c.spawn((
        ChildOf(parent),
        Pickable::IGNORE,
        ImageNode::new(image.clone()).with_mode(NodeImageMode::Stretch),
        node,
    ))
    .id()
}

pub(crate) fn text(
    c: &mut Commands,
    parent: Entity,
    a: &Art,
    value: impl Into<String>,
    node: Node,
    size: f32,
    bold: bool,
    color: Color,
) -> Entity {
    c.spawn((
        ChildOf(parent),
        Pickable::IGNORE,
        Text::new(value),
        a.font(size, bold),
        TextColor(color),
        Node {
            height: Val::Auto,
            ..node
        },
    ))
    .id()
}

fn draw(
    mut c: Commands,
    s: Res<Journal>,
    art: Res<Art>,
    case: Option<Res<MuseumCase>>,
    cam: Query<Entity, With<BookCamera>>,
    old: Query<Entity, With<Page>>,
    vitrine: Option<Res<super::vitrine::Vitrine>>,
    mut previous: Local<Option<(Journal, u128, super::CatalogueKey, Entity, bool)>>,
) {
    let Some((case, camera)) = case
        .zip(cam.single().ok())
        .filter(|(case, _)| s.open && case.book.available())
    else {
        for e in &old {
            c.entity(e).despawn();
        }
        *previous = None;
        return;
    };
    let book = &case.book;
    let studio = s
        .study_id(&case)
        .and_then(|id| vitrine.as_deref()?.image(id));
    let stamp = (
        *s,
        case.displayed(),
        case.catalog.key(),
        camera,
        studio.is_some(),
    );
    if previous.as_ref() == Some(&stamp) && !old.is_empty() {
        return;
    }
    *previous = Some(stamp);
    for e in &old {
        c.entity(e).despawn();
    }
    let a = art.as_ref();
    let curtain = c
        .spawn((
            Page,
            Name::new("Fundbuch"),
            UiTargetCamera(camera),
            GlobalZIndex(80),
            Pickable::IGNORE,
            BackgroundColor(Color::srgba(0.027, 0.093, 0.114, 0.65)),
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
        ))
        .id();
    let p = picture(
        &mut c,
        curtain,
        &a.paper["book"],
        rect(0., 0., SIZE.x, SIZE.y),
    );
    c.entity(p).insert((
        Paper,
        ImageNode::new(a.paper["book"].clone()).with_mode(brand::sheet_mode()),
    ));
    let known = s
        .selected
        .filter(|id| id.family == s.family && book.contains(*id))
        .or_else(|| first(&case, s.family));
    let count = book.recovered();
    let total = book.total();
    let types = Family::ALL
        .iter()
        .filter(|&&f| book.counts(f).0 > 0)
        .count();
    let most = Family::ALL
        .iter()
        .map(|&f| book.counts(f).1)
        .max()
        .unwrap_or(0);
    let kinds = Family::ALL
        .iter()
        .filter(|&&f| book.counts(f).1 > 0)
        .count();
    let label = notes::label(s.family, known);
    let (n, family_total) = book.counts(s.family);
    let hot = |act| if s.hover == Some(act) { RUST } else { MOSS };

    text(
        &mut c,
        p,
        a,
        "W A L D P L A N E T     /     F U N D B U C H",
        rect(88., 55., 404., 22.),
        15.,
        true,
        RUST,
    );
    text(
        &mut c,
        p,
        a,
        "Heimatmuseum",
        rect(85., 74., 398., 52.),
        41.,
        true,
        INK,
    );
    text(
        &mut c,
        p,
        a,
        format!("{count} von {total} geborgen"),
        rect(88., 141., 228., 24.),
        20.,
        true,
        MOSS,
    );
    let bar = c
        .spawn((
            ChildOf(p),
            Pickable::IGNORE,
            rect(300., 149., 215., 9.),
            BackgroundColor(Color::srgb_u8(220, 201, 158)),
        ))
        .id();
    if count > 0 {
        c.spawn((
            ChildOf(bar),
            Pickable::IGNORE,
            rect(0., 0., 215. * count as f32 / total as f32, 9.),
            BackgroundColor(Color::srgb_u8(54, 128, 112)),
        ));
    }
    for f in Family::ALL {
        let (found, available) = book.counts(f);
        let q = slot(f);
        let item = picture(&mut c, p, &a.paper["slot"], rect(q.x, q.y, 108., 138.));
        picture(
            &mut c,
            item,
            &a.plates[&(f, found > 0)],
            rect(11., 12., 86., 86.),
        );
        let txt = text(
            &mut c,
            item,
            a,
            format!("{found} / {available}"),
            rect(8., 102., 94., 26.),
            19.,
            true,
            if found > 0 {
                MOSS
            } else {
                Color::srgb_u8(103, 97, 77)
            },
        );
        c.entity(txt).insert(TextLayout::justify(Justify::Center));
        if f == s.family {
            picture(
                &mut c,
                item,
                &a.paper["selection"],
                rect(-3., -3., 114., 144.),
            );
        }
        if s.hover == Some(PageAction::Family(f)) {
            c.entity(item)
                .insert(UiTransform::from_scale(Vec2::splat(1.05)));
        }
    }
    picture(&mut c, p, &a.paper["seal"], rect(424., 341., 88., 88.));
    text(
        &mut c,
        p,
        a,
        format!("{types} von {kinds} Tafeln"),
        rect(301., 477., 237., 32.),
        24.,
        true,
        INK,
    );
    text(
        &mut c,
        p,
        a,
        if count == total {
            "Sammlung vollständig"
        } else {
            "im Haus am Waldweg"
        },
        rect(302., 508., 238., 26.),
        18.,
        false,
        MOSS,
    );
    text(
        &mut c,
        p,
        a,
        "‹   Zurück",
        rect(91., 564., 150., 25.),
        20.,
        true,
        hot(PageAction::Turn(-1)),
    );
    text(
        &mut c,
        p,
        a,
        "Weiter   ›",
        rect(420., 564., 120., 25.),
        20.,
        true,
        hot(PageAction::Turn(1)),
    );

    text(
        &mut c,
        p,
        a,
        format!(
            "TAFEL {:02}    /    {}",
            s.family as u8 + 1,
            label.section.to_uppercase()
        ),
        rect(635., 64., 313., 26.),
        17.,
        true,
        RUST,
    );
    let tier = text(
        &mut c,
        p,
        a,
        notes::rarity(family_total, most),
        rect(910., 62., 155., 28.),
        20.,
        true,
        MOSS,
    );
    c.entity(tier).insert(TextLayout::justify(Justify::Right));
    let illustration = known
        .and_then(|id| a.details.get(&(id.family, id.slot)))
        .unwrap_or(&a.plates[&(s.family, known.is_some())]);
    if let Some(model) = studio {
        picture(&mut c, p, &a.paper["stand"], rect(711., 91., 270., 270.));
        picture(&mut c, p, model, rect(727., 105., 238., 238.));
    } else {
        picture(&mut c, p, illustration, rect(713., 94., 266., 266.));
    }
    if known.is_some() && vitrine.is_some() {
        let study = studio.is_some();
        let symbol = picture(
            &mut c,
            p,
            &a.paper[if study { "pen" } else { "lens" }],
            rect(993., 148., 61., 61.),
        );
        if s.hover == Some(PageAction::Study) {
            c.entity(symbol)
                .insert(UiTransform::from_scale(Vec2::splat(1.09)));
        }
        let title = text(
            &mut c,
            p,
            a,
            if study { "Bild  [V]" } else { "3D  [V]" },
            rect(982., 209., 85., 25.),
            17.,
            true,
            hot(PageAction::Study),
        );
        c.entity(title).insert(TextLayout::justify(Justify::Center));
        if study {
            let rotate = text(
                &mut c,
                p,
                a,
                "A / D",
                rect(984., 247., 80., 25.),
                16.,
                true,
                RUST,
            );
            c.entity(rotate)
                .insert(TextLayout::justify(Justify::Center));
            let hint = text(
                &mut c,
                p,
                a,
                "drehen",
                rect(980., 269., 88., 25.),
                16.,
                false,
                MOSS,
            );
            c.entity(hint).insert(TextLayout::justify(Justify::Center));
        }
    }
    text(
        &mut c,
        p,
        a,
        label.title,
        rect(637., 353., 445., 45.),
        33.,
        true,
        INK,
    );
    text(
        &mut c,
        p,
        a,
        label.story,
        rect(639., 402., 427., 90.),
        19.,
        false,
        INK,
    );
    text(
        &mut c,
        p,
        a,
        notes::caption(&case.catalog, book, known),
        rect(639., 499., 437., 26.),
        17.,
        true,
        MOSS,
    );
    if n > 1 {
        let ordinal = case
            .catalog
            .sites()
            .iter()
            .map(|x| x.id)
            .filter(|&id| id.family == s.family && book.contains(id))
            .position(|id| Some(id) == known)
            .unwrap_or(0)
            + 1;
        text(
            &mut c,
            p,
            a,
            format!("Fund {ordinal} / {n}   ·   Blättern   ›"),
            rect(639., 549., 284., 28.),
            19.,
            true,
            hot(PageAction::OtherFind),
        );
    } else {
        text(
            &mut c,
            p,
            a,
            if n > 0 {
                "In der Sammlung"
            } else {
                "Spur im Schnee"
            },
            rect(639., 550., 254., 28.),
            19.,
            true,
            MOSS,
        );
    }
    text(
        &mut c,
        p,
        a,
        "Schließen   ×",
        rect(941., 549., 146., 30.),
        20.,
        true,
        hot(PageAction::Close),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lunex_sheet_and_pointer_agree_at_720p_ultrawide_and_dpi() {
        for viewport in [
            Vec2::new(1280., 720.),
            Vec2::new(2560., 1080.),
            Vec2::new(1024., 576.),
        ] {
            let (origin, z) = fit(viewport);
            assert!(origin.min_element() >= 0. && (origin + SIZE * z).cmple(viewport).all());
            for f in Family::ALL {
                let p = origin + (slot(f) + Vec2::new(54., 69.)) * z;
                assert_eq!(Journal::hit(viewport, p), Some(PageAction::Family(f)));
            }
            assert_eq!(Journal::hit(viewport, Vec2::ZERO), None);
            assert_eq!(
                Journal::hit(viewport, origin + Vec2::new(1020., 171.) * z),
                Some(PageAction::Study)
            );
            assert!(Journal::on_plate(
                viewport,
                origin + Vec2::new(838., 256.) * z
            ));
            assert!(!Journal::on_plate(
                viewport,
                origin + Vec2::new(1020., 171.) * z
            ));
            assert_eq!(
                Journal::hit(viewport, origin + Vec2::new(989., 558.) * z),
                Some(PageAction::Close)
            );
        }
    }
}
