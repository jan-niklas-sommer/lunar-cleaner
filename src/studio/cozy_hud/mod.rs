//! Glütchens Feldtasche: a passive local HUD skin. No gameplay events or authority.
//! Install UiLunexPlugins first. Feed a fresh HudSnapshot from the current local
//! player's confirmed data and supply the camera's logical UI target size.
use bevy::prelude::*;
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;

const INK: Color = Color::srgb_u8(23, 61, 66);
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const SEA: Color = Color::srgb_u8(213, 232, 217);
const MUTED: Color = Color::srgb_u8(66, 90, 81);
const RUST: Color = Color::srgb_u8(126, 65, 41);
const ROOT: &str = "studio/cozy/hud";
const PIECES: [&str; 8] = [
    "pouch",
    "radio",
    "instrument",
    "scan",
    "notice",
    "price",
    "reticle",
    "track",
];

#[derive(Resource, Clone, Copy, PartialEq)]
pub struct HudViewport(pub Vec2);
impl Default for HudViewport {
    fn default() -> Self {
        Self(Vec2::new(1280., 720.))
    }
}
/// Strings are localized, formatted by the gameplay/UI adapter. No mission,
/// money, unlock or heat arithmetic is performed here. None hides that detail.
#[derive(Resource, Clone, PartialEq, Default)]
pub struct HudSnapshot {
    pub active: bool,
    pub wallet: Option<String>,
    pub next_goal: Option<String>,
    pub radio: Option<String>,
    pub device: Option<DeviceView>,
    pub scan: Option<ScanView>,
    pub notice: Option<NoticeView>,
    pub reticle: bool,
    pub reduced_motion: bool,
}
#[derive(Clone, PartialEq)]
pub struct DeviceView {
    pub category: String,
    pub name: String,
    /// Relative Bevy asset path of an approved equipment icon.
    pub icon: String,
    pub meter: Option<MeterView>,
}
#[derive(Clone, PartialEq)]
pub struct MeterView {
    /// Already formatted by caller: e.g. "Tank · 18 %" or "Feld · 61 %".
    pub label: String,
    pub fraction: f32,
}
#[derive(Clone, PartialEq)]
pub struct ScanView {
    pub title: String, // "Bodenprobe · 042"
    pub material: String,
    pub detail: String,
    /// Absent for undiscovered or unreadable strata.
    pub icon: Option<String>,
}
#[derive(Clone, PartialEq)]
pub struct NoticeView {
    /// Unique within the local epoch; change ID to play a new reveal.
    pub id: u64,
    pub text: String,
}
fn fraction(f: f32) -> f32 {
    if f.is_finite() { f.clamp(0., 1.) } else { 0. }
}
fn short(s: &str, limit: usize) -> String {
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= limit {
        clean
    } else {
        let mut v: String = clean.chars().take(limit.saturating_sub(1)).collect();
        v.push('…');
        v
    }
}
#[derive(Resource)]
pub struct HudArt {
    pieces: BTreeMap<&'static str, Handle<Image>>,
    normal: Handle<Font>,
    bold: Handle<Font>,
}
impl HudArt {
    pub fn loaded(&self, srv: &AssetServer) -> bool {
        self.pieces
            .values()
            .all(|h| srv.is_loaded_with_dependencies(h.id()))
            && srv.is_loaded_with_dependencies(self.normal.id())
            && srv.is_loaded_with_dependencies(self.bold.id())
    }
}
#[derive(Component)]
struct LayoutRoot;
#[derive(Component)]
struct SafeArea;
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Dock {
    Wallet,
    Goal,
    Radio,
    Device,
    Scan,
    Notice,
    Aim,
}
impl Dock {
    fn size(self) -> Vec2 {
        let (w, h) = match self {
            Self::Wallet => (231., 71.),
            Self::Goal => (218., 32.),
            Self::Radio => (191., 63.),
            Self::Device => (258., 81.),
            Self::Scan => (245., 99.),
            Self::Notice => (269., 51.),
            Self::Aim => (23., 23.),
        };
        Vec2::new(w, h)
    }
    fn visible(self, v: &HudSnapshot) -> bool {
        v.active
            && match self {
                Self::Wallet => v.wallet.is_some(),
                Self::Goal => v.wallet.is_some() && v.next_goal.is_some(),
                Self::Radio => v.radio.is_some(),
                Self::Device => v.device.is_some(),
                Self::Scan => v.scan.is_some(),
                Self::Notice => v.notice.is_some(),
                Self::Aim => v.reticle,
            }
    }
}
#[derive(Component, Clone, Copy)]
enum Label {
    Wallet,
    Goal,
    Radio,
    DeviceCategory,
    DeviceName,
    DeviceMeter,
    ScanTitle,
    Material,
    Detail,
    Notice,
}
#[derive(Component)]
struct Gauge;
#[derive(Component)]
struct HudIcon {
    scan: bool,
    path: String,
}
#[derive(Resource, Default)]
struct Reveal {
    id: Option<u64>,
    t: f32,
}
/// Nothing is drawn until the adapter explicitly activates a snapshot.
pub struct FieldHudPlugin;
/// Native adapter publishes confirmed data before this existing presentation
/// chain. Studio callers need no extra scheduling or marker.
#[derive(SystemSet,Clone,Copy,Debug,Eq,PartialEq,Hash)]
pub struct FieldHudContentSet;
impl Plugin for FieldHudPlugin {
    fn build(&self, a: &mut App) {
        a.init_resource::<HudSnapshot>()
            .init_resource::<HudViewport>()
            .init_resource::<Reveal>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (viewport, update_content, update_reveal).chain().in_set(FieldHudContentSet))
            .add_systems(
                PostUpdate,
                layout
                    .after(UiSystems::Compute)
                    .before(bevy::ui::UiSystems::Prepare),
            );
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
fn img(
    c: &mut Commands,
    p: Entity,
    handle: Handle<Image>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Entity {
    c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        ImageNode::new(handle),
        pos(x, y, w, h),
    ))
    .id()
}
#[allow(clippy::too_many_arguments)]
fn label(
    c: &mut Commands,
    p: Entity,
    a: &HudArt,
    k: Option<Label>,
    s: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fs: f32,
    bold: bool,
    color: Color,
) {
    let mut e = c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont {
            font: if bold {
                a.bold.clone()
            } else {
                a.normal.clone()
            }
            .into(),
            ..TextFont::from_font_size(fs)
        },
        TextColor(color),
        Node {
            overflow: Overflow::clip(),
            ..pos(x, y, w, h)
        },
    ));
    if let Some(k) = k {
        e.insert(k);
    }
}
fn spawn(mut c: Commands, srv: Res<AssetServer>) {
    let a = HudArt {
        pieces: PIECES
            .iter()
            .map(|&s| (s, srv.load(format!("{ROOT}/{s}.png"))))
            .collect(),
        normal: srv.load("fonts/FiraSans-Regular.ttf"),
        bold: srv.load("fonts/FiraSans-Bold.ttf"),
    };
    c.spawn((
        Name::new("Feldtasche: Lunex-Sichtfeld"),
        LayoutRoot,
        UiLayoutRoot::new_2d(),
        Dimension::from((1280., 720.)),
        Pickable::IGNORE,
    ))
    .with_child((
        SafeArea,
        UiLayout::boundary()
            .pos1(Ab(14.))
            .pos2(Rl(100.) - Ab(14.))
            .pack(),
        Pickable::IGNORE,
    ));
    for (dock, key) in [
        (Dock::Wallet, "pouch"),
        (Dock::Goal, "price"),
        (Dock::Radio, "radio"),
        (Dock::Device, "instrument"),
        (Dock::Scan, "scan"),
        (Dock::Notice, "notice"),
        (Dock::Aim, "reticle"),
    ] {
        let sz = dock.size();
        let p = c
            .spawn((
                Name::new(format!("Feldtasche {dock:?}")),
                dock,
                Pickable::IGNORE,
                Visibility::Hidden,
                GlobalZIndex(-1),
                pos(0., 0., sz.x, sz.y),
            ))
            .id();
        img(&mut c, p, a.pieces[key].clone(), 0., 0., sz.x, sz.y);
        match dock {
            Dock::Wallet => {
                label(
                    &mut c,
                    p,
                    &a,
                    None,
                    "TEAMKASSE",
                    74.,
                    14.,
                    125.,
                    16.,
                    12.,
                    true,
                    MUTED,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::Wallet),
                    "",
                    73.,
                    28.,
                    138.,
                    30.,
                    22.,
                    true,
                    INK,
                );
            }
            Dock::Goal => {
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::Goal),
                    "",
                    26.,
                    8.,
                    177.,
                    17.,
                    13.,
                    true,
                    RUST,
                );
            }
            Dock::Radio => {
                label(
                    &mut c,
                    p,
                    &a,
                    None,
                    "STATIONSFUNK",
                    59.,
                    13.,
                    121.,
                    15.,
                    11.,
                    true,
                    SEA,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::Radio),
                    "",
                    59.,
                    27.,
                    120.,
                    22.,
                    16.,
                    true,
                    PAPER,
                );
            }
            Dock::Device => {
                let e = c
                    .spawn((
                        ChildOf(p),
                        HudIcon {
                            scan: false,
                            path: String::new(),
                        },
                        ImageNode::default(),
                        Pickable::IGNORE,
                        pos(25., 22., 37., 36.),
                        Visibility::Hidden,
                    ))
                    .id();
                let _ = e;
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::DeviceCategory),
                    "",
                    81.,
                    11.,
                    150.,
                    14.,
                    11.,
                    true,
                    SEA,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::DeviceName),
                    "",
                    80.,
                    23.,
                    156.,
                    24.,
                    18.,
                    true,
                    PAPER,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::DeviceMeter),
                    "",
                    81.,
                    44.,
                    147.,
                    14.,
                    11.,
                    true,
                    SEA,
                );
                // Clip the whole master instead of stretching its pigment and pencil edge.
                let g = c
                    .spawn((
                        ChildOf(p),
                        Gauge,
                        Pickable::IGNORE,
                        Node {
                            overflow: Overflow::clip(),
                            ..pos(80., 55., 0., 7.)
                        },
                    ))
                    .id();
                img(&mut c, g, a.pieces["track"].clone(), 0., 0., 144., 7.);
            }
            Dock::Scan => {
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::ScanTitle),
                    "",
                    20.,
                    17.,
                    207.,
                    16.,
                    12.,
                    true,
                    MUTED,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::Material),
                    "",
                    57.,
                    36.,
                    175.,
                    24.,
                    19.,
                    true,
                    INK,
                );
                label(
                    &mut c,
                    p,
                    &a,
                    Some(Label::Detail),
                    "",
                    22.,
                    66.,
                    205.,
                    19.,
                    14.,
                    false,
                    MUTED,
                );
                c.spawn((
                    ChildOf(p),
                    HudIcon {
                        scan: true,
                        path: String::new(),
                    },
                    ImageNode::default(),
                    Pickable::IGNORE,
                    pos(17., 31., 35., 34.),
                    Visibility::Hidden,
                ));
            }
            Dock::Notice => label(
                &mut c,
                p,
                &a,
                Some(Label::Notice),
                "",
                33.,
                14.,
                213.,
                22.,
                16.,
                true,
                INK,
            ),
            Dock::Aim => {}
        }
    }
    c.insert_resource(a);
}
fn viewport(v: Res<HudViewport>, mut d: Single<&mut Dimension, With<LayoutRoot>>) {
    let size = v.0;
    if size.is_finite() && size.min_element() > 0. && ***d != size {
        ***d = size;
    }
}
fn update_content(
    v: Res<HudSnapshot>,
    srv: Res<AssetServer>,
    mut txt: Query<(&Label, &mut Text, &mut TextFont)>,
    mut bars: Query<&mut Node, With<Gauge>>,
    mut boxes: Query<(&Dock, &mut Visibility), Without<HudIcon>>,
    mut icons: Query<(&mut HudIcon, &mut ImageNode, &mut Visibility), Without<Dock>>,
) {
    if !v.is_changed() {
        return;
    }
    for (d, mut vis) in &mut boxes {
        vis.set_if_neq(if d.visible(&v) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (kind, mut s, mut font) in &mut txt {
        let (value, limit, normal, small) = match kind {
            Label::Wallet => (v.wallet.as_deref().unwrap_or(""), 18, 22., 15.),
            Label::Goal => (v.next_goal.as_deref().unwrap_or(""), 29, 13., 11.),
            Label::Radio => (v.radio.as_deref().unwrap_or(""), 18, 16., 12.),
            Label::DeviceCategory => (
                v.device.as_ref().map_or("", |d| d.category.as_str()),
                23,
                11.,
                10.,
            ),
            Label::DeviceName => (
                v.device.as_ref().map_or("", |d| d.name.as_str()),
                27,
                18.,
                12.,
            ),
            Label::DeviceMeter => (
                v.device
                    .as_ref()
                    .and_then(|d| d.meter.as_ref())
                    .map_or("", |m| m.label.as_str()),
                26,
                11.,
                10.,
            ),
            Label::ScanTitle => (
                v.scan.as_ref().map_or("", |d| d.title.as_str()),
                28,
                12.,
                11.,
            ),
            Label::Material => (
                v.scan.as_ref().map_or("", |d| d.material.as_str()),
                25,
                19.,
                13.,
            ),
            Label::Detail => (
                v.scan.as_ref().map_or("", |d| d.detail.as_str()),
                31,
                14.,
                11.,
            ),
            Label::Notice => (
                v.notice.as_ref().map_or("", |d| d.text.as_str()),
                31,
                16.,
                12.,
            ),
        };
        let output = short(value, limit);
        let chars = output.chars().count();
        let pt = if chars > limit * 2 / 3 { small } else { normal };
        if font.font_size != bevy::text::FontSize::Px(pt) {
            font.font_size = bevy::text::FontSize::Px(pt);
        }
        if s.0 != output {
            s.0 = output;
        }
    }
    let meter = v.device.as_ref().and_then(|d| d.meter.as_ref());
    for mut b in &mut bars {
        let w = px(144. * meter.map_or(0., |m| fraction(m.fraction)));
        if b.width != w {
            b.width = w;
        }
    }
    for (mut icon, mut img, mut vis) in &mut icons {
        let next = if icon.scan {
            v.scan.as_ref().and_then(|s| s.icon.as_deref())
        } else {
            v.device.as_ref().map(|d| d.icon.as_str())
        }
        .filter(|s| !s.is_empty());
        vis.set_if_neq(if next.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(path) = next {
            if path != icon.path {
                img.image = srv.load(path.to_owned());
                icon.path = path.into();
            }
        }
    }
}
fn update_reveal(v: Res<HudSnapshot>, time: Res<Time>, mut r: ResMut<Reveal>) {
    let id = v.active.then(|| v.notice.as_ref().map(|n| n.id)).flatten();
    if id != r.id {
        r.id = id;
        r.t = 0.;
    }
    if r.t < 1. {
        r.t = if v.reduced_motion {
            1.
        } else {
            (r.t + time.delta_secs() / 0.18).min(1.)
        };
    }
}
/// Anchor cards to the *actual* Lunex safe area. The aiming point remains exact
/// target centre; closing a menu cannot reposition the aim or alter input.
fn layout(
    v: Res<HudViewport>,
    safe: Single<&Dimension, With<SafeArea>>,
    r: Res<Reveal>,
    mut roots: Query<(&Dock, &mut Node)>,
) {
    let wh = v.0;
    let safe = Vec2::new(safe.x, safe.y);
    if safe.x < 1. || safe.y < 1. {
        return;
    }
    let inset = (wh - safe) * 0.5;
    for (dock, mut node) in &mut roots {
        let size = dock.size();
        let (x, y) = match dock {
            Dock::Wallet => (inset.x, inset.y),
            Dock::Goal => (inset.x + 6., inset.y + 68.),
            Dock::Radio => (wh.x - inset.x - size.x, inset.y),
            Dock::Device => (inset.x, wh.y - inset.y - size.y),
            Dock::Scan => (wh.x - inset.x - size.x, wh.y - inset.y - size.y),
            Dock::Notice => (
                (wh.x - size.x) * 0.5,
                if safe.x < 815. {
                    inset.y + 111.
                } else {
                    inset.y
                } - (1. - r.t).powi(2) * 4.,
            ),
            Dock::Aim => ((wh.x - size.x) * 0.5, (wh.y - size.y) * 0.5),
        };
        let p = (px(x.round()), px(y.round()));
        if (node.left, node.top) != p {
            node.left = p.0;
            node.top = p.1;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_nan_or_negative_bars() {
        assert_eq!(fraction(f32::NAN), 0.);
        assert_eq!(fraction(4.), 1.);
        assert_eq!(fraction(-4.), 0.);
    }
    #[test]
    fn no_ghost_or_locked_data() {
        let mut s = HudSnapshot::default();
        s.active = true;
        s.wallet = Some("0,00".into());
        assert!(!Dock::Goal.visible(&s));
        assert!(!Dock::Scan.visible(&s));
        s.next_goal = Some("Feuerzeug".into());
        assert!(Dock::Goal.visible(&s));
        s.active = false;
        assert!(!Dock::Goal.visible(&s));
    }
    #[test]
    fn long_umlauts_do_not_split_utf8() {
        assert_eq!(
            short(
                "Äther   über
Öl",
                40
            ),
            "Äther über Öl"
        );
        assert_eq!(short("ÄÖÜüß", 4), "ÄÖÜ…");
    }
}
