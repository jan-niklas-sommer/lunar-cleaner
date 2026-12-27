//! Spielanzeige: Fortschritt, Konto, Zielfeld, nächstes Werkzeug, Meldungen.
//! Liest nur gemeinsame Zustände und ist daher bei Host und Gast gleich.

use super::locale::{self, localized};
use super::status_icons::{self, StatusIcon};
use crate::preferences::LocalLanguage;
use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::{BuyError, Ledger},
    input::{
        CameraMode, HudLines, InputMode, Toasts,
        gamepad::{ControlAction, ControllerContext, ControllerFrame, GamepadConfig, InputGlyphs},
    },
    menu::{
        illustration::{IndustrialIcon, icon_node},
        shop::equipment_key,
        theme::TypeRole,
    },
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{
        GameState, LocalPlayer, Players, RoundSetup, SimSet, SnapshotEpoch, TickThaw, types::*,
    },
    shop::Inventory,
    vehicles::{
        cockpit::{CockpitSample, EnergyUnit, FlightMode, RoadReadout, WorkMode},
        drive::CockpitView,
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        gearbox::{RoadGearboxes, RoadTelemetry},
    },
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    math::DVec3,
    prelude::*,
    text::{DEFAULT_FONT_DATA, Font, LineBreak, LineHeight},
    window::PrimaryWindow,
};
use std::collections::VecDeque;

/// Zeitraum für „zuletzt eingenommen“
const RECENT_SECS: f64 = 10.0;
/// Mindestabstand zweier Popups; mit `POPUP_RISE` so gewählt, dass sie sich nicht überdecken
const POPUP_GAP: f32 = 0.7;
/// So lange darf sich weniger als `POPUP_AREA_M2` ansammeln, bevor es erscheint
const POPUP_WAIT: f32 = 0.5;
const POPUP_AREA_M2: f64 = 0.0099;
/// Distinct UI threshold for volume (100 cm³, not square meters).
const POPUP_VOLUME_M3: f64 = 0.0001;
const POPUP_LIFE: f32 = 1.4;
/// Pixel pro Sekunde
const POPUP_RISE: f32 = 42.0;
const TOAST_LIFE: f32 = 5.0;
const TOAST_MAX: usize = 5;
const FADE: f32 = 0.8;
const BANNER_LIFE: f32 = 6.0;
/// Abschlüsse kurz nacheinander erscheinen als eine Meldung.
const BANNER_MERGE: f32 = 2.0;

// Doti's approved Feldtasche paper/ink palette. The skin never formats a
// second account, scanner, vehicle or notification snapshot.
const PANEL_WIDTH: f32 = 270.0;
const BAR_WIDTH: f32 = 228.0;
const BAR_BACK: Color = Color::srgb_u8(185, 176, 144);
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const PRICE_PAPER: Color = Color::srgb_u8(241, 203, 144);
const TEAL_POCKET: Color = Color::srgb_u8(40, 82, 83);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MUTED: Color = Color::srgb_u8(44, 71, 63);
const RUST: Color = Color::srgb_u8(126, 65, 41);
const SEA: Color = Color::srgb_u8(242, 249, 232);
const TRACK_TEAL: Color = Color::srgb_u8(35, 91, 83);
const TOAST_WIDTH: f32 = 410.0;
// More room for real wrapped instructions, without expanding the progress
// cards, covering the reticle, or making a wide aspect fill the landscape.
const HINT_MAX_WIDTH: f32 = 318.0;
const EQUIPMENT_BADGE_PX: f32 = 36.0;

/// The exact runtime art contract; not a wildcard over Studio assets. Nine
/// slices preserve illustrated corners while labels can wrap to full length.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum HudArt {
    Pouch,
    Radio,
    Instrument,
    Scan,
    Notice,
    Price,
    Reticle,
    Track,
}
impl HudArt {
    fn path(self) -> &'static str {
        match self {
            Self::Pouch => "studio/cozy/hud/pouch.png",
            Self::Radio => "studio/cozy/hud/radio.png",
            Self::Instrument => "studio/cozy/hud/instrument.png",
            Self::Scan => "studio/cozy/hud/scan.png",
            Self::Notice => "studio/cozy/hud/notice.png",
            Self::Price => "studio/cozy/hud/price.png",
            Self::Reticle => "studio/cozy/hud/reticle.png",
            Self::Track => "studio/cozy/hud/track.png",
        }
    }
    fn mode(self) -> NodeImageMode {
        let insets = match self {
            // Source PNGs are 2x; preserve the pouch, radio and badge frames
            // on the left instead of distorting them to fit long text.
            // The old Radio centre was only six source pixels high and
            // intersected the lower embroidered stitch. Native a494da9
            // stretched it into vertical bright blades beneath the hint.
            // Stretch the broad interior instead; keep the entire lower
            // seam/edge in its fixed bottom slice (same original PNG).
            Self::Pouch => [132., 32., 40., 36.],
            Self::Radio => [105., 32., 31., 34.],
            Self::Instrument => [151., 30., 44., 40.],
            Self::Scan => [122., 35., 65., 27.],
            Self::Notice => [65., 38., 29., 25.],
            Self::Price => [66., 30., 21., 20.],
            Self::Reticle | Self::Track => return NodeImageMode::Stretch,
        };
        NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::from(insets),
            max_corner_scale: 0.5,
            ..default()
        })
    }
    fn fallback(self) -> Color {
        match self {
            Self::Radio | Self::Instrument => TEAL_POCKET,
            Self::Price => PRICE_PAPER,
            Self::Pouch | Self::Scan | Self::Notice => PAPER,
            Self::Reticle | Self::Track => Color::NONE,
        }
    }
}

#[derive(Component)]
struct HudSkin {
    fallback: Color,
    requested: bool,
}
#[derive(Component)]
struct ReticleFallback;

fn skin(
    server: Option<&AssetServer>,
    art: HudArt,
) -> (HudArt, HudSkin, ImageNode, BackgroundColor) {
    let mut image = ImageNode::default()
        .with_mode(art.mode())
        .with_visual_box(VisualBox::BorderBox);
    if let Some(server) = server {
        image.image = server.load(art.path());
    }
    (
        art,
        HudSkin {
            fallback: art.fallback(),
            requested: server.is_some(),
        },
        image,
        BackgroundColor(art.fallback()),
    )
}

/// Until the PNG has arrived, compatible solid-color backing keeps text
/// readable. The actual texture replaces it, not another layer of UI. Fade
/// uses the *same* Note age that drives the existing toast text.
fn refresh_skin_backings(
    images: Option<Res<Assets<Image>>>,
    mut skins: Query<(
        &HudArt,
        &HudSkin,
        &mut ImageNode,
        &mut BackgroundColor,
        Option<&Note>,
    )>,
    mut reticle: Query<&mut Visibility, With<ReticleFallback>>,
) {
    let mut reticle_ready = false;
    for (art, skin, mut image, mut background, note) in &mut skins {
        let ready = skin.requested
            && images
                .as_ref()
                .is_some_and(|images| images.get(&image.image).is_some());
        if *art == HudArt::Reticle {
            reticle_ready = ready;
        }
        let alpha = note.map_or(1., |note| ((note.life - note.age) / FADE).clamp(0., 1.));
        let mut fallback = skin.fallback;
        fallback.set_alpha(fallback.alpha() * alpha);
        background.set_if_neq(BackgroundColor(if ready { Color::NONE } else { fallback }));
        if image.color.alpha() != alpha {
            image.color.set_alpha(alpha);
        }
    }
    let visibility = if reticle_ready {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut fallback in &mut reticle {
        fallback.set_if_neq(visibility);
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudFeed>()
            .init_resource::<ScannerFrame>()
            .init_resource::<CockpitPresentation>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnEnter(GameState::Playing), spawn_hud)
            .add_systems(FixedUpdate, collect.in_set(SimSet::Output))
            .add_systems(
                Update,
                adapt_compact_hud
                    .after(refresh_nodes)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                (
                    (advance_banner, refresh_target, refresh_texts, refresh_nodes).chain(),
                    capture_cockpit_presentation
                        .after(crate::player::camera_motion::CameraLensSet)
                        .before(refresh_texts),
                    show_toasts,
                    sync_toast_visibility,
                    show_popups,
                    fade_notes,
                    refresh_skin_backings.after(fade_notes),
                    hide_world_hud,
                    refresh_equipment_badges,
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// Zusammengefasste Ereignisse für die Anzeige, nur lokal.
#[derive(Resource, Default)]
struct HudFeed {
    /// Zuletzt gesehene Gesamteinnahmen; `None` direkt nach Rundenbeginn oder Beitritt
    earned: Option<f64>,
    epoch: Option<u64>,
    recent: VecDeque<(f64, f64)>,
    recent_sum: f64,
    popup_area: f64,
    last_removed_m3: Option<f64>,
    last_completed: Option<u32>,
    volume_mode: bool,
    popup_money: f64,
    finished: Finished,
    banner: Option<Banner>,
}

#[derive(Default, Clone, Copy)]
struct Finished {
    count: u32,
    hex: HexId,
    area_money: f64,
    bonus: f64,
    next_bonus: f64,
}

struct Banner {
    age: f32,
    content: Finished,
}

fn reset(
    mut feed: ResMut<HudFeed>,
    mut toasts: ResMut<Toasts>,
    mut scan: ResMut<ScannerFrame>,
    mut cockpit: ResMut<CockpitPresentation>,
) {
    *cockpit = CockpitPresentation::default();
    *feed = HudFeed::default();
    toasts.0.clear();
    *scan = ScannerFrame::default();
}

/// `TickThaw` gilt nur in diesem Tick. Ein Snapshot enthält keine Ereignisse,
/// deshalb lösen Beitritt und Wiedereinstieg keine alten Meldungen aus.
fn collect(
    time: Res<Time>,
    thaw: Res<TickThaw>,
    ice: Option<Res<IceWorld>>,
    ledger: Res<Ledger>,
    values: Res<Balancing>,
    mut feed: ResMut<HudFeed>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
) {
    if let Some(epoch) = epoch
        && feed.epoch != Some(epoch.0)
    {
        *feed = HudFeed {
            epoch: Some(epoch.0),
            earned: Some(ledger.earned),
            last_removed_m3: ice
                .as_ref()
                .and_then(|i| i.volume())
                .map(|v| v.removed_m3()),
            last_completed: Some(ledger.completed),
            volume_mode: ice.as_ref().and_then(|i| i.volume()).is_some(),
            ..default()
        };
        return;
    }
    let now = time.elapsed_secs_f64();
    let earned = ledger.earned - feed.earned.unwrap_or(ledger.earned);
    feed.earned = Some(ledger.earned);
    let volume = ice.as_ref().and_then(|i| i.volume());
    // Never mix m² and m³ in a queued visual popup even across a mode
    // change with absent epoch (headless/system fixtures).
    if feed.volume_mode != volume.is_some() {
        feed.popup_area = 0.0;
        feed.popup_money = 0.0;
        feed.last_removed_m3 = volume.map(|v| v.removed_m3());
        feed.last_completed = Some(ledger.completed);
        feed.volume_mode = volume.is_some();
    }
    if let Some(volume) = volume {
        let removed = volume.removed_m3();
        let dv = (removed - feed.last_removed_m3.unwrap_or(removed)).max(0.0);
        let completed = ledger
            .completed
            .saturating_sub(feed.last_completed.unwrap_or(ledger.completed));
        feed.last_removed_m3 = Some(removed);
        feed.last_completed = Some(ledger.completed);
        if dv > 0.0 || earned > 0.0 {
            let bonus = completed_bonus(&ledger, &values, completed);
            feed.popup_area += dv;
            feed.popup_money += (earned - bonus).max(0.0);
            if earned > 0.0 {
                feed.recent.push_back((now, earned));
            }
            if completed > 0 {
                feed.finished.count += completed;
                feed.finished.bonus += bonus;
                feed.finished.area_money += (earned - bonus).max(0.0);
                feed.finished.hex = ledger.last_bonus.map_or(HexId(0), |v| v.0);
                feed.finished.next_bonus = ledger.next_bonus(&values);
            }
        }
    } else if !thaw.0.is_empty() {
        let completed = thaw.0.iter().filter(|d| d.completed).count() as u32;
        let bonus = completed_bonus(&ledger, &values, completed);
        feed.popup_area += thaw.0.iter().map(|d| d.direct_m2 + d.auto_m2).sum::<f64>();
        // Den Bonus nennt die Abschlussmeldung.
        feed.popup_money += (earned - bonus).max(0.0);
        if earned > 0.0 {
            feed.recent.push_back((now, earned));
        }
        if completed > 0 {
            let economy = &values.wirtschaft;
            let area_money: f64 = thaw
                .0
                .iter()
                .filter(|d| thaw.0.iter().any(|c| c.completed && c.hex == d.hex))
                .map(|d| {
                    let auto = if economy.restflaeche_bezahlen {
                        d.auto_m2
                    } else {
                        0.0
                    };
                    (d.direct_m2 + auto) * economy.geld_pro_m2
                })
                .sum();
            let finished = &mut feed.finished;
            finished.count += completed;
            finished.area_money += area_money;
            finished.bonus += bonus;
            finished.next_bonus = ledger.next_bonus(&values);
            if let Some(delta) = thaw.0.iter().rfind(|d| d.completed) {
                finished.hex = delta.hex;
            }
        }
    }
    while feed.recent.front().is_some_and(|r| now - r.0 > RECENT_SECS) {
        feed.recent.pop_front();
    }
    let sum = feed.recent.iter().map(|r| r.1).sum();
    feed.recent_sum = sum;
}

/// Summe der letzten `count` Abschlussboni. Das Konto hat sie bereits gezählt.
fn completed_bonus(ledger: &Ledger, values: &Balancing, count: u32) -> f64 {
    if let (1, Some((_, bonus))) = (count, ledger.last_bonus) {
        return bonus;
    }
    let mut before = Ledger::default();
    (ledger.completed.saturating_sub(count)..ledger.completed)
        .map(|completed| {
            before.completed = completed;
            before.next_bonus(values)
        })
        .sum()
}

// ---------------------------------------------------------------- Aufbau

#[derive(Component, Clone, Copy)]
enum HudText {
    Money,
    Recent,
    IncomeBreakdown,
    Planet,
    Area,
    Fields,
    Bonus,
    TargetTitle,
    TargetProgress,
    TargetHint,
    Scanner,
    ToolTitle,
    ToolPrice,
    Lines,
    Selected,
    VehicleName,
    Speed,
    Road,
    Load,
    VehicleEnergy,
    VehicleMode,
    JetReserve,
    JetHeight,
    JetMode,
    BannerTitle,
    BannerCredit,
    BannerNext,
}

#[derive(Component, Clone, Copy)]
enum HudCaption {
    Team,
    Planet,
    Tool,
    Road,
    Jet,
}

#[derive(Component, Clone, Copy)]
enum HudNode {
    StatsPanel,
    VolumeIncome,
    TargetFill,
    PlanetFill,
    TargetPanel,
    VehiclePanel,
    RoadPanel,
    RoadFill,
    EnergyPanel,
    EnergyFill,
    JetPanel,
    JetFill,
    TargetMark,
    ToolPanel,
    ToolFill,
    Lines,
    Selected,
    Banner,
    Crosshair,
}

/// Both badges read the same authoritative player/Fleet keys as the adjacent text.
/// No repeated image loads on movement, energy updates or unchanged inventory.
#[derive(Component)]
struct EquipmentBadge {
    vehicle_slot: bool,
    current: Option<String>,
}

fn badge(vehicle_slot: bool) -> impl Bundle {
    (
        EquipmentBadge {
            vehicle_slot,
            current: None,
        },
        icon_node(
            "equipment",
            if vehicle_slot { "g_klasse" } else { "atem" },
            EQUIPMENT_BADGE_PX,
        ),
    )
}

fn refresh_equipment_badges(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    mut badges: Query<(&mut EquipmentBadge, &mut IndustrialIcon, &mut Visibility)>,
) {
    let me = players.get(local.0);
    for (mut badge, mut icon, mut visible) in &mut badges {
        let key = if badge.vehicle_slot {
            me.and_then(|p| p.vehicle)
                .and_then(|id| fleet.all.get(&id))
                .map(|v| v.kind.key())
        } else {
            me.filter(|p| p.vehicle.is_none()).map(|p| p.tool.as_str())
        }
        .and_then(|k| equipment_key(k, &values));
        visible.set_if_neq(if key.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if key != badge.current.as_deref() {
            if let Some(k) = key {
                *icon = IndustrialIcon::new("equipment", k, EQUIPMENT_BADGE_PX);
            }
            badge.current = key.map(str::to_owned);
        }
    }
}

#[derive(Component)]
struct WorldHudRoot;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum HudDock {
    UpperLeft,
    LowerRight,
}
#[derive(Component, Clone, Copy)]
enum CockpitCard {
    Title,
    Details,
}
/// Local visible cockpit state, copied from the exact per-frame joint owner.
/// No host mutation, no new camera or duplicated target/fleet calculations.
#[derive(Resource, Default, Clone, Copy)]
struct CockpitPresentation {
    vehicle: Option<VehicleId>,
    sample: Option<CockpitSample>,
}
impl CockpitPresentation {
    fn active(&self, id: VehicleId) -> bool {
        self.vehicle == Some(id)
    }
}
fn capture_cockpit_presentation(
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    epoch: Option<Res<SnapshotEpoch>>,
    view: Option<Res<CockpitView>>,
    instruments: Option<Res<crate::models::transport::InstrumentSamples>>,
    mut out: ResMut<CockpitPresentation>,
) {
    *out = CockpitPresentation::default();
    let CameraMode::Vehicle(id) = *camera else {
        return;
    };
    if *mode != InputMode::Play
        || !epoch
            .as_ref()
            .zip(view.as_ref())
            .is_some_and(|(e, v)| v.confirmed_for(id, e.0))
        || !players
            .get(local.0)
            .is_some_and(|p| p.connected && p.vehicle == Some(id))
        || !fleet
            .all
            .get(&id)
            .is_some_and(|v| v.id == id && v.driver == Some(Driver::Player(local.0)))
    {
        return;
    }
    out.vehicle = Some(id);
    out.sample = instruments.as_deref().and_then(|i| i.get(id));
}
#[derive(Component)]
struct ToastList;
/// Original confirmed producer notice, retained only for the life of this
/// visual toast; changing local preferences re-renders without resetting age.
#[derive(Component)]
struct RawToast(String);

/// Review-only read: wait for actual notification queue and visible toast
/// entities to expire, never hide/remove a player's UI for a screenshot.
pub(crate) fn review_toasts_clear(world: &mut World) -> bool {
    if world
        .get_resource::<Toasts>()
        .is_some_and(|t| !t.0.is_empty())
    {
        return false;
    }
    let mut query = world.query_filtered::<Option<&Children>, With<ToastList>>();
    query
        .iter(world)
        .all(|c| c.is_none_or(|children| children.is_empty()))
}

/// Verblassender Text, wahlweise aufsteigend.
#[derive(Component)]
struct Note {
    age: f32,
    life: f32,
    rise: f32,
}

/// A consistent hierarchy across all 27 existing semantic values. Titles
/// deliberately use the existing FiraSans-Bold role, not just larger thin
/// glyphs. Keep short headings horizontal; long values stay complete.
fn hud_type(kind: HudText) -> (f32, TypeRole, Color) {
    use HudText::*;
    match kind {
        Money => (26., TypeRole::Heading, INK),
        Recent | IncomeBreakdown => (14., TypeRole::Body, MUTED),
        Planet | TargetTitle | ToolTitle => (16., TypeRole::Heading, INK),
        Area | Fields | TargetProgress => (16., TypeRole::Body, INK),
        Bonus => (16., TypeRole::Body, RUST),
        TargetHint => (14., TypeRole::Body, MUTED),
        Scanner | ToolPrice => (15., TypeRole::Body, INK),
        Lines => (16., TypeRole::Body, PAPER),
        Selected | VehicleName => (17., TypeRole::Heading, PAPER),
        Speed => (30., TypeRole::Heading, PAPER),
        Road => (16., TypeRole::Metric, RUST),
        Load => (15., TypeRole::Metric, MUTED),
        VehicleEnergy => (16., TypeRole::Metric, INK),
        VehicleMode => (15., TypeRole::Body, INK),
        JetReserve => (20., TypeRole::Metric, RUST),
        JetHeight => (15., TypeRole::Metric, INK),
        JetMode => (15., TypeRole::Body, MUTED),
        BannerTitle => (26., TypeRole::Heading, INK),
        BannerCredit => (17., TypeRole::Body, RUST),
        BannerNext => (16., TypeRole::Body, INK),
    }
}
// Reserve the icon and the original status_icons::row_node gap explicitly.
// A text child with WordOrCharacter/min_width=0 inside an auto-sized flex
// row used to collapse to a one-character lane (native e3b4204 at 720p).
// A fixed content lane makes intrinsic row sizing independent of glyphs,
// including the empty strings at spawn, without changing the icon adapter.
const HUD_STATUS_GAP: f32 = 7.;
const WALLET_CONTENT_WIDTH: f32 = PANEL_WIDTH - 76. - 16.;
const PAPER_CONTENT_WIDTH: f32 = PANEL_WIDTH - 21. - 21.;
const PRICE_CONTENT_WIDTH: f32 = PANEL_WIDTH - 28. - 14.;
fn status_text_lane(content: f32, icon: f32) -> f32 {
    if status_icons::enabled() {
        content - icon - HUD_STATUS_GAP
    } else {
        content
    }
}
fn fixed_text_lane(width: f32) -> Node {
    Node {
        width: px(width),
        min_width: px(width),
        max_width: px(width),
        flex_shrink: 0.,
        ..default()
    }
}
fn hud_linebreak(kind: HudText) -> LineBreak {
    match kind {
        HudText::TargetTitle => LineBreak::NoWrap,
        // Only genuine running text can fall back to character wrapping.
        HudText::Lines | HudText::Scanner | HudText::IncomeBreakdown | HudText::BannerNext => {
            LineBreak::WordOrCharacter
        }
        _ => LineBreak::WordBoundary,
    }
}
fn hud_label_node(kind: HudText) -> Node {
    let lane = match kind {
        HudText::ToolPrice => Some(status_text_lane(PRICE_CONTENT_WIDTH, 16.)),
        HudText::TargetTitle | HudText::VehicleEnergy => {
            Some(status_text_lane(PAPER_CONTENT_WIDTH, 18.))
        }
        _ => None,
    };
    if let Some(width) = lane {
        return fixed_text_lane(width);
    }
    Node {
        // Other labels are direct children of the bounded column cards (or
        // centred banner). Do not zero their intrinsic minimum indiscriminately.
        min_width: if hud_linebreak(kind) == LineBreak::WordOrCharacter {
            px(0)
        } else {
            auto()
        },
        flex_shrink: 0.,
        ..default()
    }
}
fn label(kind: HudText) -> impl Bundle {
    let (size, role, color) = hud_type(kind);
    (
        kind,
        role,
        Text::default(),
        TextFont::from_font_size(size),
        TextColor(color),
        TextLayout::linebreak(hud_linebreak(kind)),
        LineHeight::RelativeToFont(if matches!(kind, HudText::Lines) {
            1.28
        } else {
            1.20
        }),
        hud_label_node(kind),
        Pickable::IGNORE,
    )
}

fn panel_node(padding: UiRect) -> Node {
    Node {
        width: px(PANEL_WIDTH),
        padding,
        flex_direction: FlexDirection::Column,
        row_gap: px(2),
        flex_shrink: 0.,
        ..default()
    }
}
fn paper_panel(server: Option<&AssetServer>) -> impl Bundle {
    (
        panel_node(UiRect::new(px(21), px(21), px(15), px(10))),
        skin(server, HudArt::Scan),
        Pickable::IGNORE,
    )
}
fn caption_in_lane(text: &str, color: Color, lane: Option<f32>) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(13.),
        TextColor(color),
        TypeRole::Overline,
        TextLayout::linebreak(LineBreak::NoWrap),
        lane.map_or_else(
            || Node {
                flex_shrink: 0.,
                ..default()
            },
            fixed_text_lane,
        ),
        Pickable::IGNORE,
    )
}
fn caption(text: &str, color: Color) -> impl Bundle {
    caption_in_lane(text, color, None)
}

/// Vollflächige, unsichtbare Zeile zum Zentrieren.
fn centered(top: Val, bottom: Val) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top,
            bottom,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(4),
            ..default()
        },
        Pickable::IGNORE,
        DespawnOnExit(GameState::Playing),
    )
}

fn bar(
    parent: &mut ChildSpawnerCommands,
    server: Option<&AssetServer>,
    fill: HudNode,
    color: Color,
    mark: Option<HudNode>,
) {
    parent
        .spawn((
            Node {
                width: px(BAR_WIDTH),
                height: px(8),
                margin: UiRect::vertical(px(3)),
                border_radius: BorderRadius::all(px(3)),
                ..default()
            },
            BackgroundColor(BAR_BACK),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            let (art, mut backing, mut image, _) = skin(server, HudArt::Track);
            backing.fallback = color;
            image.color = color;
            bar.spawn((
                fill,
                art,
                backing,
                image,
                Node {
                    width: px(0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(color),
                Pickable::IGNORE,
            ));
            if let Some(mark) = mark {
                bar.spawn((
                    mark,
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(-2),
                        width: px(2),
                        height: px(12),
                        ..default()
                    },
                    BackgroundColor(RUST),
                    Pickable::IGNORE,
                ));
            }
        });
}

/// All old semantic text nodes remain exactly once. The Doti artwork is
/// attached to the same passive flex layout, not a second HUD or input stack.
fn spawn_hud(mut commands: Commands, server: Option<Res<AssetServer>>) {
    let server = server.as_deref();
    // Unter Shop, Karte und Menü, aber über der Welt.
    let below_menus = GlobalZIndex(-1);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(14),
                top: px(14),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            below_menus,
            WorldHudRoot,
            HudDock::UpperLeft,
            Visibility::Inherited,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|column| {
            column
                .spawn((
                    HudNode::StatsPanel,
                    Node {
                        width: px(PANEL_WIDTH),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|p| {
                    p.spawn((
                        Node {
                            min_height: px(84.),
                            ..panel_node(UiRect::new(px(76), px(16), px(12), px(14)))
                        },
                        skin(server, HudArt::Pouch),
                        Pickable::IGNORE,
                    ))
                    .with_children(|wallet| {
                        status_icons::label_row(
                            wallet,
                            StatusIcon::Money,
                            16.,
                            (
                                caption_in_lane(
                                    "TEAMKASSE",
                                    MUTED,
                                    Some(status_text_lane(WALLET_CONTENT_WIDTH, 16.)),
                                ),
                                HudCaption::Team,
                            ),
                        );
                        wallet.spawn(label(HudText::Money));
                        wallet.spawn(label(HudText::Recent));
                    });
                    p.spawn(paper_panel(server)).with_children(|details| {
                        status_icons::label_row(
                            details,
                            StatusIcon::Statistics,
                            16.,
                            (
                                caption_in_lane(
                                    "PLANET / FREIGELEGT",
                                    MUTED,
                                    Some(status_text_lane(PAPER_CONTENT_WIDTH, 16.)),
                                ),
                                HudCaption::Planet,
                            ),
                        );
                        details.spawn(label(HudText::Planet));
                        bar(details, server, HudNode::PlanetFill, TRACK_TEAL, None);
                        details.spawn(label(HudText::Area));
                        details.spawn(label(HudText::Fields));
                        details.spawn(label(HudText::Bonus));
                        details.spawn((label(HudText::IncomeBreakdown), HudNode::VolumeIncome));
                    });
                });
            column
                .spawn((
                    panel_node(UiRect::new(px(28), px(14), px(7), px(7))),
                    skin(server, HudArt::Price),
                    HudNode::ToolPanel,
                    Pickable::IGNORE,
                ))
                .with_children(|p| {
                    p.spawn(label(HudText::ToolTitle));
                    bar(p, server, HudNode::ToolFill, RUST, None);
                    status_icons::label_row(p, StatusIcon::Shop, 16., label(HudText::ToolPrice));
                });
        });

    // Radio-lined contextual hints and the selected tool remain on one edge
    // rather than stretching into the reticle or hands. Every hint survives.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(14),
                bottom: px(14),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Start,
                row_gap: px(4),
                ..default()
            },
            below_menus,
            WorldHudRoot,
            Visibility::Inherited,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|column| {
            column
                .spawn((
                    HudNode::Lines,
                    Node {
                        width: px(HINT_MAX_WIDTH),
                        // One contextual line fits the original sliced radio;
                        // longer safety or navigation messages may still grow.
                        min_height: px(64.),
                        ..panel_node(UiRect::new(px(64), px(18), px(12), px(12)))
                    },
                    skin(server, HudArt::Radio),
                    Pickable::IGNORE,
                ))
                .with_child(label(HudText::Lines));
            column
                .spawn((
                    HudNode::Selected,
                    Node {
                        min_height: px(81.),
                        ..panel_node(UiRect::new(px(82), px(18), px(11), px(13)))
                    },
                    skin(server, HudArt::Instrument),
                    Pickable::IGNORE,
                ))
                .with_children(|device| {
                    equipment_badge(device, false);
                    device.spawn((caption("WERKZEUG", SEA), HudCaption::Tool));
                    device.spawn(label(HudText::Selected));
                });
        });

    // Measurement paper stays below the empty upper-right companion slot.
    // It expands for the actual unlocked scanner layers, never truncates them.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(14),
                bottom: px(14),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            below_menus,
            WorldHudRoot,
            HudDock::LowerRight,
            Visibility::Inherited,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|column| {
            column
                .spawn((paper_panel(server), HudNode::TargetPanel))
                .with_children(|p| {
                    status_icons::label_row(p, StatusIcon::Map, 18., label(HudText::TargetTitle));
                    bar(
                        p,
                        server,
                        HudNode::TargetFill,
                        TRACK_TEAL,
                        Some(HudNode::TargetMark),
                    );
                    p.spawn(label(HudText::TargetProgress));
                    p.spawn(label(HudText::TargetHint));
                    p.spawn(label(HudText::Scanner));
                });
            column
                .spawn((
                    HudNode::VehiclePanel,
                    Node {
                        width: px(PANEL_WIDTH),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(3),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|vehicle| {
                    vehicle
                        .spawn((
                            Node {
                                min_height: px(81.),
                                ..panel_node(UiRect::new(px(82), px(18), px(10), px(15)))
                            },
                            skin(server, HudArt::Instrument),
                            CockpitCard::Title,
                            Pickable::IGNORE,
                        ))
                        .with_children(|p| {
                            equipment_badge(p, true);
                            p.spawn((caption("FAHRT / TELEMETRIE", SEA), HudCaption::Road));
                            p.spawn(label(HudText::VehicleName));
                            p.spawn(label(HudText::Speed));
                        });
                    vehicle.spawn((paper_panel(server),CockpitCard::Details)).with_children(|p| {
                        p.spawn((
                            HudNode::RoadPanel,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(1),
                                ..default()
                            },
                        ))
                        .with_children(|road| {
                            road.spawn(label(HudText::Road));
                            bar(road, server, HudNode::RoadFill, RUST, None);
                            road.spawn(label(HudText::Load));
                        });
                        p.spawn((
                            HudNode::EnergyPanel,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(1),
                                ..default()
                            },
                        ))
                        .with_children(|energy| {
                            status_icons::energy_row(energy, label(HudText::VehicleEnergy));
                            bar(energy, server, HudNode::EnergyFill, TRACK_TEAL, None);
                        });
                        p.spawn(label(HudText::VehicleMode));
                    });
                });
            column
                .spawn((paper_panel(server), HudNode::JetPanel))
                .with_children(|p| {
                    p.spawn((caption("JETPACK / FLUG", MUTED), HudCaption::Jet));
                    p.spawn(label(HudText::JetReserve));
                    bar(p, server, HudNode::JetFill, RUST, None);
                    p.spawn(label(HudText::JetHeight));
                    p.spawn(label(HudText::JetMode));
                });
        });

    // The global single toast owner remains above map/shop (shop hides and
    // pauses it as before). Completion banner remains a distinct world HUD.
    commands.spawn((centered(px(14), auto()), GlobalZIndex(100), ToastList));
    commands
        .spawn((
            centered(percent(27), auto()),
            below_menus,
            WorldHudRoot,
            Visibility::Inherited,
        ))
        .with_children(|row| {
            row.spawn((
                HudNode::Banner,
                Node {
                    display: Display::None,
                    max_width: percent(75),
                    padding: UiRect::new(px(39), px(24), px(11), px(11)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                },
                skin(server, HudArt::Notice),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn(label(HudText::BannerTitle));
                p.spawn(label(HudText::BannerCredit));
                p.spawn(label(HudText::BannerNext));
            });
        });

    // Exactly centered by the old percentage anchor, independent of dock
    // dimensions and DPI. Keep the old contrast cross as missing-art fallback.
    commands
        .spawn((
            HudNode::Crosshair,
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                ..default()
            },
            below_menus,
            WorldHudRoot,
            Visibility::Inherited,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|cross| {
            cross.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(-13.),
                    top: px(-13.),
                    width: px(26.),
                    height: px(26.),
                    ..default()
                },
                skin(server, HudArt::Reticle),
                Pickable::IGNORE,
            ));
            for (width, height, color) in [
                (18., 4., Color::BLACK),
                (4., 18., Color::BLACK),
                (16., 2., Color::WHITE),
                (2., 16., Color::WHITE),
            ] {
                cross.spawn((
                    ReticleFallback,
                    Visibility::Inherited,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(-width / 2.),
                        top: px(-height / 2.),
                        width: px(width),
                        height: px(height),
                        ..default()
                    },
                    BackgroundColor(color.with_alpha(0.8)),
                    Pickable::IGNORE,
                ));
            }
        });
}

fn equipment_badge(parent: &mut ChildSpawnerCommands, vehicle: bool) {
    // The instrument's illustrated square is preserved at 2x source/1x UI.
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(12.),
                top: px(11.),
                width: px(57.),
                height: px(50.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(badge(vehicle));
}

// ---------------------------------------------------------------- Anzeige

/// Das Feld am anvisierten Bodenpunkt (`true`), sonst das unter der Kamera.
fn target_hex(grid: &PlanetGrid, eye: DVec3, look: DVec3) -> (HexId, bool) {
    let along = eye.dot(look);
    let height = eye.length_squared() - grid.radius() * grid.radius();
    let discriminant = along * along - height;
    if height > 0.0 && along < 0.0 && discriminant >= 0.0 {
        let distance = -along - discriminant.sqrt();
        (grid.hex_at(eye + look * distance), true)
    } else {
        (grid.hex_at(eye), false)
    }
}

/// A single locally cached aim sample shared by text AND progress bar.
#[derive(Resource, Default)]
pub(crate) struct ScannerFrame {
    cache: super::ice_scanner::LocalScanCache,
    target: Option<(HexId, bool)>,
    level: usize,
    epoch: u64,
    tool: String,
    output: super::ice_scanner::ScanOutput,
}
impl ScannerFrame {
    /// For local contextual hints only. Compare the new snapshot and current
    /// held tool so a system executing before refresh_target cannot use old
    /// unlocked material data across a rejoin or equipment switch.
    pub(crate) fn reading(&self, epoch: u64, tool: &str) -> Option<&super::ice_scanner::Reading> {
        if self.epoch == epoch && self.tool == tool {
            self.output.reading.as_ref()
        } else {
            None
        }
    }
}

fn refresh_target(
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    origin: Res<WorldOrigin>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    local: Res<LocalPlayer>,
    inventory: Res<Inventory>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    mode: Res<InputMode>,
    camera: Query<&Transform, With<MainCamera>>,
    research: Option<Res<crate::economy::research::ResearchState>>,
    mut frame: ResMut<ScannerFrame>,
) {
    if *mode != InputMode::Play {
        *frame = ScannerFrame::default();
        return;
    }
    let Ok(cam) = camera.single() else {
        *frame = ScannerFrame::default();
        return;
    };
    let eye = origin.absolute(cam.translation);
    let look = cam.forward().as_dvec3();
    if eye == DVec3::ZERO || !eye.is_finite() || !look.is_finite() {
        *frame = ScannerFrame::default();
        return;
    }
    if let Some(volume) = ice.volume() {
        let level = super::ice_scanner::level(&inventory);
        frame.level = level;
        if let Some(me) = players.get(local.0) {
            frame.epoch = epoch.as_ref().map_or(0, |e| e.0);
            // The hand tool is holstered in a seat. Use the actual machine
            // profile (or no heat source for a missing/transport vehicle).
            let source = if let Some(id) = me.vehicle {
                fleet.all.get(&id).map_or("", |v| v.kind.key())
            } else {
                me.tool.as_str()
            };
            if frame.tool != source {
                frame.tool = source.to_owned();
            }
            let output = frame.cache.update_researched(
                time.elapsed_secs_f64(),
                epoch.as_ref().map_or(0, |e| e.0),
                &grid,
                volume,
                eye,
                look,
                source,
                level,
                research.as_deref(),
            );
            frame.target = Some(
                output
                    .direction
                    .map_or((grid.hex_at(eye), false), |d| (grid.hex_at(d), true)),
            );
            frame.output = output;
        } else {
            frame.cache.clear();
            frame.output = Default::default();
            frame.target = None;
        }
    } else {
        frame.cache.clear();
        frame.level = 0;
        frame.output = Default::default();
        frame.target = Some(target_hex(&grid, eye, look.normalize()));
    }
}

fn scan_text(lvl: usize, output: &super::ice_scanner::ScanOutput) -> String {
    scan_text_localized(LocalLanguage::De, lvl, output)
}
fn scan_text_localized(
    lang: LocalLanguage,
    lvl: usize,
    output: &super::ice_scanner::ScanOutput,
) -> String {
    let money = |v| locale::numeric_de(lang, money(v));
    let number = |v, d| locale::numeric_de(lang, number(v, d));

    let depth_amount = |v| locale::numeric_de(lang, depth_amount(v));

    let Some(r) = &output.reading else {
        return format!(
            "SCAN {lvl} | {}",
            if output.pending {
                lang.text("Zielsuche", "Seeking target")
            } else {
                lang.text("Kein Ziel", "No target")
            }
        );
    };
    let label = r
        .material
        .map_or(lang.text("Freier Boden", "Clear ground"), |m| {
            locale::material(lang, m)
        });
    let mut result = format!("SCAN {lvl} | {label}");
    if let Some(e) = r.efficiency {
        if e == 0.0 {
            result.push_str(lang.text(
                "\nUnwirksam – Werkzeug wechseln",
                "\nNo effect – change tool",
            ));
        } else {
            let decimals = usize::from(e < 0.10);
            result.push_str(&localized!(
                lang,
                "\nWirkung: {} %",
                "\nEffect: {} %",
                number(e * 100.0, decimals)
            ));
        }
    }
    if let Some(t) = r.tariff {
        result.push_str(&format!(" | {} / m³", money(t)));
    }
    // Defense in depth: no formerly permitted deep text can be printed
    // after a recovery snapshot temporarily reduces the unlocked level.
    if lvl >= 2 {
        if let Some(d) = r.remaining {
            result.push_str(&localized!(
                lang,
                "\nResttiefe: {}",
                "\nRemaining depth: {}",
                depth_amount(d)
            ));
        }
    }
    if lvl >= 3 && !r.layers.is_empty() {
        result.push_str(lang.text("\nSchichten:", "\nLayers:"));
        for (m, d) in &r.layers {
            result.push_str(&format!(
                "\n{} {}",
                locale::material(lang, *m),
                depth_amount(*d)
            ));
        }
    }
    if lvl >= 4 && r.nearby_samples > 0 {
        let rare = r
            .nearby
            .iter()
            .filter(|(m, _)| m.index() >= 3)
            .map(|(m, n)| format!("{} {n}/{}", locale::material(lang, *m), r.nearby_samples))
            .collect::<Vec<_>>();
        if !rare.is_empty() {
            result.push_str(&localized!(
                lang,
                "\nAdern: {}",
                "\nVeins: {}",
                rare.join(", ")
            ));
        }
    }
    if lvl >= 5 {
        result.push_str(lang.text("\nM / V: Vorkommen", "\nM / V: Deposits"));
    }
    result
}

fn finish_percent(ice: &IceWorld, values: &Balancing) -> f64 {
    ice.volume().map_or(values.welt.abschluss_prozent, |v| {
        v.profile.abschluss_prozent
    })
}

/// Nächstes Werkzeug oberhalb des bisher besten, sonst das günstigste ausgelassene.
fn next_tool(values: &Balancing, inventory: &Inventory) -> Option<(String, f64)> {
    let mut best_owned = f64::NEG_INFINITY;
    let mut open = Vec::new();
    for item in catalog::items(values, Category::Werkzeug) {
        let Some(price) = catalog::price(values, &item) else {
            continue;
        };
        if inventory.tools.contains(&item.key) {
            best_owned = best_owned.max(price);
        } else {
            open.push((item.key, price));
        }
    }
    let index = open.iter().position(|t| t.1 > best_owned).unwrap_or(0);
    (index < open.len()).then(|| open.swap_remove(index))
}

/// The same authoritative affordability decision as the Shop and host. Invalid
/// input must not look affordable or like a valid amount of money in the HUD.
fn tool_price_text(ledger: &Ledger, price: f64) -> String {
    tool_price_localized(LocalLanguage::De, ledger, price)
}
fn tool_price_localized(lang: LocalLanguage, ledger: &Ledger, price: f64) -> String {
    let money = |v| locale::numeric_de(lang, money(v));

    match ledger.affordability(price) {
        Ok(()) => localized!(
            lang,
            "{} · kaufbar im Shop (B)",
            "{} · available in shop (B)",
            money(price)
        ),
        Err(BuyError::InvalidPrice) => lang.text("Ungültiger Preis", "Invalid price").into(),
        Err(BuyError::NotEnoughMoney) if !ledger.money.is_finite() || ledger.money < 0.0 => {
            lang.text("Ungültiger Kontostand", "Invalid balance").into()
        }
        Err(_) => localized!(
            lang,
            "{} von {}",
            "{} of {}",
            money(ledger.money),
            money(price)
        ),
    }
}

/// Valid free offers are affordable even with zero balance; invalid values
/// always produce an empty, finite bar (no division by zero or NaN).
fn tool_fill_fraction(ledger: &Ledger, price: f64) -> f64 {
    match ledger.affordability(price) {
        Ok(()) => 1.0,
        Err(BuyError::NotEnoughMoney)
            if price.is_finite()
                && price > 0.0
                && ledger.money.is_finite()
                && ledger.money >= 0.0 =>
        {
            (ledger.money / price).clamp(0.0, 1.0)
        }
        Err(_) => 0.0,
    }
}

fn advance_banner(time: Res<Time>, mut feed: ResMut<HudFeed>) {
    let feed = &mut *feed;
    if let Some(banner) = &mut feed.banner {
        banner.age += time.delta_secs();
        if banner.age > BANNER_LIFE {
            feed.banner = None;
        }
    }
    if feed.finished.count == 0 {
        return;
    }
    let mut content = std::mem::take(&mut feed.finished);
    if let Some(banner) = &mut feed.banner
        && banner.age < BANNER_MERGE
    {
        content.count += banner.content.count;
        content.area_money += banner.content.area_money;
        content.bonus += banner.content.bonus;
        banner.content = content;
    } else {
        feed.banner = Some(Banner { age: 0.0, content });
    }
}

fn refresh_texts(
    (ledger, values, inventory): (Res<Ledger>, Res<Balancing>, Res<Inventory>),
    (grid, ice): (Res<PlanetGrid>, Res<IceWorld>),
    (players, local): (Res<Players>, Res<LocalPlayer>),
    lines: Res<HudLines>,
    feed: Res<HudFeed>,
    fonts: Res<Assets<Font>>,
    fleet: Res<Fleet>,
    gears: Option<Res<RoadGearboxes>>,
    jetpacks: Option<Res<Jetpacks>>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    scanner: Res<ScannerFrame>,
    (prefs,research,powertrain,cockpit):(Option<Res<Preferences>>,Option<Res<crate::economy::research::ResearchState>>,Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>,Option<Res<CockpitPresentation>>),
    (controller, controller_config): (Option<Res<ControllerFrame>>, Option<Res<GamepadConfig>>),
    mut texts: Query<(&HudText, &mut Text), Without<HudCaption>>,
    mut captions: Query<(&HudCaption, &mut Text), Without<HudText>>,
) {
    let lang = locale::active(prefs.as_deref());
    let pad = controller
        .as_deref()
        .zip(controller_config.as_deref())
        .filter(|(f, _)| matches!(f.glyphs, InputGlyphs::Controller(_)) && f.play_context());
    let money = |v| locale::numeric_de(lang, money(v));
    let number = |v, d| locale::numeric_de(lang, number(v, d));
    let area = |v| locale::numeric_de(lang, area(v));
    let volume_amount = |v| locale::numeric_de(lang, volume_amount(v));
    let percent_text = |v, c, d| locale::numeric_de(lang, percent_text(v, c, d));
    let plain = |v| locale::numeric_de(lang, plain(v));
    let ascii = ascii_only(&fonts);
    let target = scanner.target;
    let tool = next_tool(&values, &inventory);
    let me = players.get(local.0);
    let vehicle = me.and_then(|p| p.vehicle).and_then(|id| fleet.all.get(&id));
    let road = vehicle.and_then(|v| gears.as_ref().and_then(|g| g.get(v.id)));
    let in_cockpit=vehicle.is_some_and(|v|cockpit.as_ref().is_some_and(|c|c.active(v.id)));
    let actual=cockpit.as_ref().filter(|_|in_cockpit).and_then(|c|c.sample.as_ref());
    let compact_lines=if let (true,Some(sample))=(in_cockpit,actual){Some(cockpit_radio(&lines,sample))}else{None};
    let display_lines=compact_lines.as_ref().unwrap_or(&lines);
    let pack = me
        .filter(|p| p.vehicle.is_none())
        .and_then(|p| jetpacks.as_ref().and_then(|j| j.state(p.id)));
    let banner = feed.banner.as_ref().map(|b| b.content).unwrap_or_default();
    for (kind, mut text) in &mut captions {
        let new = match kind {
            HudCaption::Team => lang.text("TEAMKASSE", "TEAM ACCOUNT"),
            HudCaption::Planet if ice.volume().is_some() => lang.text("PLANET / FELDFORTSCHRITT", "PLANET / FIELD PROGRESS"),
            HudCaption::Planet => lang.text("PLANET / FREIGELEGT", "PLANET / THAWED"),
            HudCaption::Tool => lang.text("WERKZEUG", "TOOL"),
            HudCaption::Road => if in_cockpit{"COCKPIT"}else{lang.text("FAHRT / TELEMETRIE","DRIVE / TELEMETRY")},
            HudCaption::Jet => lang.text("JETPACK / FLUG", "JETPACK / FLIGHT"),
        };
        text.set_if_neq(Text::new(new));
    }
    for (kind, mut text) in &mut texts {
        let new = match kind {
            HudText::Money => money(ledger.money),
            HudText::Recent => {
                localized!(lang, "+{} / 10 s", "+{} / 10 s", money(feed.recent_sum))
            }
            HudText::IncomeBreakdown => ice.volume().map_or_else(String::new, |v| {
                let (direct, auto, bonus) = v.accounting.income_totals();
                localized!(
                    lang,
                    "Direkt {}\nRest {} · Bonus {}",
                    "Direct {}\nRemainder {} · Bonus {}",
                    money(direct),
                    money(auto),
                    money(bonus)
                )
            }),

            HudText::Planet => format!(
                "{}",
                percent_text(ice.total_progress(), ice.all_complete(), 4)
            ),
            HudText::Area => ice.volume().map_or_else(
                || localized!(lang, "Frei {}", "Thawed {}", area(ice.total_thawed_m2())),
                |v| {
                    localized!(
                        lang,
                        "Abtrag {}",
                        "Removed {}",
                        volume_amount(v.removed_m3())
                    )
                },
            ),
            HudText::Fields => localized!(
                lang,
                "Felder {} / {} fertig",
                "Fields {} / {} done",
                number(ice.completed_count() as f64, 0),
                number(grid.len() as f64, 0)
            ),
            HudText::Bonus => localized!(
                lang,
                "Nächster Bonus {}",
                "Next bonus {}",
                money(ledger.next_bonus(&values))
            ),
            HudText::TargetTitle => match target {
                Some((hex, true)) => localized!(lang, "Zielfeld {}", "Target field {}", hex.0),
                Some((hex, false)) => {
                    localized!(lang, "Feld unter dir {}", "Field beneath you {}", hex.0)
                }
                None => lang.text("Kein Zielfeld", "No target field").into(),
            },
            HudText::TargetProgress if ice.volume().is_some() => {
                target.map_or_else(String::new, |(hex, _)| {
                    let v = ice.volume().unwrap();
                    localized!(
                        lang,
                        "{} | {} entfernt",
                        "{} | {} removed",
                        percent_text(ice.progress(hex), ice.is_complete(hex), 2),
                        volume_amount(v.field_removed_m3(hex))
                    )
                })
            }
            HudText::TargetProgress => target.map_or_else(String::new, |(hex, _)| {
                localized!(
                    lang,
                    "{} · {} von {}",
                    "{} · {} of {}",
                    percent_text(ice.progress(hex), ice.is_complete(hex), 2),
                    area(ice.thawed_m2(hex)),
                    area(grid.area_m2(hex))
                )
            }),
            HudText::TargetHint => match target {
                Some((hex, _)) if ice.is_complete(hex) => lang
                    .text("FERTIG – Bonus ausgezahlt", "DONE – Bonus paid")
                    .into(),
                Some((hex, _)) if ice.progress(hex) > 0.88 => localized!(
                    lang,
                    "FAST FERTIG · Marke bei {} %",
                    "NEARLY DONE · Target {} %",
                    plain(finish_percent(&ice, &values))
                ),
                _ => localized!(
                    lang,
                    "Marke: fertig ab {} %",
                    "Target: done at {} %",
                    plain(finish_percent(&ice, &values))
                ),
            },
            HudText::Scanner => {
                if ice.volume().is_some() && scanner.level > 0 {
                    scan_text_localized(lang, scanner.level, &scanner.output)
                } else {
                    String::new()
                }
            }
            HudText::ToolTitle => tool.as_ref().map_or_else(String::new, |(key, _)| {
                localized!(
                    lang,
                    "Nächstes: {}",
                    "Next: {}",
                    locale::equipment(lang, key)
                )
            }),
            HudText::ToolPrice => tool.as_ref().map_or_else(String::new, |(_, price)| {
                let text = tool_price_localized(lang, &ledger, *price);
                // The exact same authoritative quote, paired with the current
                // local controller glyph instead of a misleading B key.
                if let Some((f,c))=pad {
                    text.replace("(B)", &format!("({})",f.ui_symbol(c,ControlAction::OpenShop,"B")))
                } else { text }
            }),
            HudText::Lines => visible_lines_device_mode(
                lang,
                display_lines,
                vehicle.is_some(),
                pack.is_some(),
                prefs
                    .as_ref()
                    .is_some_and(|p| p.walk_layout == crate::preferences::WalkLayout::Arrows),
                pad,
                prefs.as_ref().is_none_or(|p| p.hints),
            ),
            HudText::Selected => {
                let selected = selected_tool_localized(
                    lang,
                    &players,
                    local.0,
                    &inventory,
                    &fleet,
                    &values,
                    research.as_deref(),
                    powertrain.as_deref(),
                );
                // The instrument's caption already says TOOL / WERKZEUG.
                // Keep actual unavailable-equipment warnings intact.
                if vehicle.is_none() {
                    selected
                        .strip_prefix(lang.text("Werkzeug: ", "Tool: "))
                        .unwrap_or(&selected)
                        .to_owned()
                } else {
                    selected
                }
            }
            HudText::VehicleName => vehicle.map_or_else(String::new, |v| {
                locale::equipment(lang, v.kind.key()).into()
            }),
            HudText::Speed => vehicle.map_or_else(String::new, |v| {
                if in_cockpit{actual.map_or_else(||"— km/h".into(),|s|format!("{:03.0} km/h",s.speed_km_h))}
                else{format!("{:03.0} km/h",v.speed.abs()*3.6)}
            }),
            HudText::Road => if in_cockpit{actual.and_then(|s|s.road).map_or_else(
                ||lang.text("GANG — · — rpm","GEAR — · — rpm").into(),|r|cockpit_road_text(lang,r))}
                else{road.map_or_else(String::new,|r|road_text(lang,r))},
            HudText::Load => if in_cockpit{
                actual.and_then(|s|s.road).map_or_else(||lang.text("LAST —","LOAD —").into(),|r|
                    localized!(lang,"LAST {:02.0}%","LOAD {:02.0}%",r.load*100.))
            }else{road.map_or_else(String::new, |r| {
                localized!(
                    lang,
                    "LAST {:02.0}% · {:03.0} km/h",
                    "LOAD {:02.0}% · {:03.0} km/h",
                    r.load * 100.,
                    r.speed_m_s.abs() * 3.6
                )
            })},
            HudText::VehicleEnergy => vehicle.map_or_else(String::new, |v| {
                if in_cockpit{
                    return actual.and_then(|s|s.energy).map_or_else(
                        ||lang.text("Speicherwert nicht verfügbar","Storage reading unavailable").into(),|e|{
                            let (caption,unit)=match e.unit{EnergyUnit::Litres=>(lang.text("TANK","FUEL"),"l"),EnergyUnit::KWh=>(lang.text("AKKU","BATTERY"),"kWh")};
                            format!("{caption} {:3.0}% · {} / {} {unit}",e.fraction()*100.,locale::decimal(lang,e.amount,1),locale::decimal(lang,e.capacity,1))
                        });
                }
                let Ok(cap)=v.capacity_upgraded(&values,research.as_deref(),powertrain.as_deref()) else{return lang.text("Kapazität nicht verfügbar","Capacity unavailable").into();};
                format!(
                    "{} {:3.0}% · {} / {}",
                    if v.settings(&values).akku_kwh.is_some() {
                        lang.text("AKKU", "BATTERY")
                    } else {
                        lang.text("TANK", "FUEL")
                    },
                    if cap > 0. { v.energy / cap * 100. } else { 0. },
                    number(v.energy, 1),
                    number(cap, 1)
                )
            }),
            HudText::VehicleMode => vehicle.map_or_else(String::new, |v| {
                if in_cockpit{return actual.map_or_else(||lang.text("Telemetrie nicht verfügbar","Telemetry unavailable").into(),|s|cockpit_mode_text(lang,v,s,&values));}
                format!(
                    "{} · {}",
                    if v.flying {
                        lang.text("FLUG", "FLIGHT")
                    } else if v.working {
                        lang.text("AUFTAUEN", "THAWING")
                    } else {
                        lang.text("BODEN", "GROUND")
                    },
                    if v.width_m(&values) > 0. {
                        localized!(
                            lang,
                            "Spur {} m{}",
                            "Swath {} m{}",
                            locale::decimal(lang,v.width_m(&values),1),
                            if v.working {
                                ""
                            } else {
                                lang.text(" / AUS", " / OFF")
                            }
                        )
                    } else {
                        lang.text("Transport", "Transport").into()
                    }
                )
            }),
            HudText::JetReserve => pack.map_or_else(String::new, |p| {
                format!("{} / {} s", locale::decimal(lang,p.reserve_s,1), locale::decimal(lang,values.jetpack.reserve_s,1))
            }),
            HudText::JetHeight => me.map_or_else(String::new, |p| {
                let up = p.pose.pos.normalize_or(DVec3::Y);
                let height = p.pose.pos.length() - grid.radius();
                let terrain = ice
                    .volume()
                    .and_then(|v| v.outer_radius(&grid, up))
                    .map_or(0.0, |r| r - grid.radius());
                let floor = base.as_ref().map_or(terrain, |b| {
                    b.support_floor_on_terrain(up, up, height, terrain, terrain)
                });
                localized!(
                    lang,
                    "HÖHE {} m · VERT {}{} m/s",
                    "HEIGHT {} m · VERT {}{} m/s",
                    locale::decimal(lang,(height - floor).max(0.),1),
                    if p.motion.vertical_m_s.is_sign_negative(){"−"}else{"+"},
                    locale::decimal(lang,p.motion.vertical_m_s.abs(),1)
                )
            }),
            HudText::JetMode => match (me, pack) {
                (Some(p), Some(j)) if p.motion.grounded => {
                    if j.reserve_s < values.jetpack.reserve_s - 0.01 {
                        lang.text("Reserve lädt am Boden", "Reserve recharges on ground")
                            .into()
                    } else {
                        if let Some((f, c)) = pad {
                            localized!(
                                lang,
                                "{} halten nach dem Sprung",
                                "Hold {} after jumping",
                                f.ui_symbol(c, ControlAction::JumpJetpack, "Space")
                            )
                        } else {
                            lang.text(
                                "Leertaste halten nach dem Sprung",
                                "Hold Space after jumping",
                            )
                            .into()
                        }
                    }
                }
                (Some(_), Some(j)) if j.thrust > 0.0 => {
                    lang.text("SCHUB AKTIV", "THRUST ACTIVE").into()
                }
                (Some(p), Some(j)) if j.reserve_s <= 0.01 => localized!(
                    lang,
                    "RESERVE LEER · Landung vorbereiten ({:+.1} m/s)",
                    "RESERVE EMPTY · Prepare to land ({:+.1} m/s)",
                    p.motion.vertical_m_s
                ),
                (Some(_), Some(_)) => lang
                    .text(
                        "Schub aus · Landung vorbereiten",
                        "Thrust off · Prepare to land",
                    )
                    .into(),
                _ => String::new(),
            },
            HudText::BannerTitle => match banner.count {
                0 => continue,
                1 => localized!(lang, "Feld {} fertig!", "Field {} done!", banner.hex.0),
                count => localized!(lang, "{count} Felder fertig!", "{count} fields done!"),
            },
            HudText::BannerCredit => localized!(
                lang,
                "Gutschrift +{} (Bonus {} + Abtrag {})",
                "Credit +{} (bonus {} + removal {})",
                money(banner.bonus + banner.area_money),
                money(banner.bonus),
                money(banner.area_money)
            ),
            HudText::BannerNext => {
                localized!(
                    lang,
                    "Neuer Bonus fürs nächste Feld: {}",
                    "New bonus for next field: {}",
                    money(banner.next_bonus)
                )
            }
        };
        let new = printable(new, ascii);
        if text.0 != new {
            text.0 = new;
        }
    }
}

fn refresh_nodes(
    (ledger, values, inventory): (Res<Ledger>, Res<Balancing>, Res<Inventory>),
    ice: Res<IceWorld>,
    (players, local): (Res<Players>, Res<LocalPlayer>),
    lines: Res<HudLines>,
    feed: Res<HudFeed>,
    mode: Res<InputMode>,
    fleet: Res<Fleet>,
    gears: Option<Res<RoadGearboxes>>,
    jetpacks: Option<Res<Jetpacks>>,
    scanner: Res<ScannerFrame>,
    controller: Option<Res<ControllerFrame>>,
    (research,powertrain,cockpit,prefs):(Option<Res<crate::economy::research::ResearchState>>,Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>,Option<Res<CockpitPresentation>>,Option<Res<Preferences>>),
    mut nodes: Query<(&HudNode, &mut Node)>,
) {
    let target = scanner.target;
    let tool = next_tool(&values, &inventory);
    let me = players.get(local.0);
    let vehicle = me.and_then(|p| p.vehicle).and_then(|id| fleet.all.get(&id));
    let road = vehicle.and_then(|v| gears.as_ref().and_then(|g| g.get(v.id)));
    let in_cockpit=vehicle.is_some_and(|v|cockpit.as_ref().is_some_and(|c|c.active(v.id)));
    let actual=cockpit.as_ref().filter(|_|in_cockpit).and_then(|c|c.sample.as_ref());
    let compact_lines=if let (true,Some(sample))=(in_cockpit,actual){Some(cockpit_radio(&lines,sample))}else{None};
    let display_lines=compact_lines.as_ref().unwrap_or(&lines);
    let pack = me
        .filter(|p| p.vehicle.is_none())
        .and_then(|p| jetpacks.as_ref().and_then(|j| j.state(p.id)));
    // Ganze Pixel: Füllung ab-, Marke aufgerundet, also berührt sie sie nie zu früh.
    let filled = |fraction: f64| px((fraction.clamp(0.0, 1.0) * BAR_WIDTH as f64).floor() as f32);
    for (kind, mut node) in &mut nodes {
        let mut width = node.width;
        let mut left = node.left;
        let mut visible = true;
        match kind {
            HudNode::StatsPanel => {}
            HudNode::VolumeIncome => visible = ice.volume().is_some(),
            HudNode::PlanetFill => width = filled(ice.total_progress()),
            HudNode::TargetPanel => visible = vehicle.is_none_or(|v| !v.flying),
            HudNode::VehiclePanel => visible = vehicle.is_some() && *mode == InputMode::Play,
            HudNode::RoadPanel => visible=if in_cockpit{vehicle.is_some_and(|v|matches!(v.kind,VehicleKind::GKlasse|VehicleKind::Unimog))}else{road.is_some()},
            HudNode::RoadFill => {
                width=if in_cockpit{filled(actual.and_then(|s|s.road).map_or(0.,|r|f64::from(r.rpm/r.max_rpm)))}
                else{filled(
                    road.and_then(|r| {
                        vehicle.and_then(|v| {
                            values
                                .strassenantrieb
                                .get(v.kind.key())
                                .map(|s| r.rpm as f64 / s.max_rpm)
                        })
                    })
                    .unwrap_or(0.),
                )}
            }
            HudNode::EnergyPanel => visible=if in_cockpit{vehicle.is_some_and(|v|values.fahrzeuge.get(v.kind.key()).is_some_and(|s|s.tank_l.is_some()||s.akku_kwh.is_some()))}else{vehicle.is_some_and(|v|v.capacity_upgraded(&values,research.as_deref(),powertrain.as_deref()).is_ok_and(|c|c>0.))},
            HudNode::EnergyFill => {
                width=if in_cockpit{filled(actual.and_then(|s|s.energy).map_or(0.,|e|f64::from(e.fraction())))}
                else{filled(vehicle.map_or(0.,|v|v.capacity_upgraded(&values,research.as_deref(),powertrain.as_deref()).map_or(0.,|c|v.energy/c.max(0.001))))}
            }
            HudNode::JetPanel => visible = pack.is_some() && *mode == InputMode::Play,
            HudNode::JetFill => {
                width =
                    filled(pack.map_or(0., |p| p.reserve_s / values.jetpack.reserve_s.max(0.001)))
            }
            HudNode::TargetFill => {
                width = filled(target.map_or(0.0, |(hex, _)| {
                    if ice.is_complete(hex) {
                        1.0
                    } else {
                        ice.progress(hex)
                    }
                }));
            }
            HudNode::TargetMark => {
                let mark = finish_percent(&ice, &values) / 100.0 * BAR_WIDTH as f64;
                left = px(mark.ceil() as f32);
            }
            HudNode::ToolPanel => {
                visible = tool.is_some()
                    && prefs.as_ref().is_none_or(|p| p.hints)
                    && players.get(local.0).is_some_and(|p| p.vehicle.is_none())
            }
            HudNode::ToolFill => {
                width = filled(
                    tool.as_ref()
                        .map_or(0.0, |(_, price)| tool_fill_fraction(&ledger, *price)),
                );
            }
            HudNode::Lines => {
                visible = !visible_lines_context(display_lines, vehicle.is_some(), pack.is_some())
                    .is_empty()
                    || (*mode == InputMode::Play
                        && controller.as_ref().is_some_and(|f| {
                            f.play_context()
                                && matches!(f.glyphs, InputGlyphs::Controller(_))
                                && (f.context != ControllerContext::Walk
                                    || prefs.as_ref().is_none_or(|p| p.hints))
                        }))
            }
            HudNode::Selected => {
                visible = vehicle.is_none()
                    && !selected_tool(&players, local.0, &inventory, &fleet, &values).is_empty();
            }
            HudNode::Banner => visible = feed.banner.is_some(),
            HudNode::Crosshair => {
                visible = *mode == InputMode::Play && vehicle.is_none_or(|v| v.working)
            }
        }
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.width != width || node.left != left || node.display != display {
            node.width = width;
            node.left = left;
            node.display = display;
        }
    }
}

/// The goal tag uses the original compact reparenting rule. The left
/// account and hints never occupy the same vertical stack as the scanner;
/// keep the central view free. No new layout state or per-frame entity churn.
fn adapt_compact_hud(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    prefs: Res<Preferences>,
    cockpit: Option<Res<CockpitPresentation>>,
    mut docks: Query<
        (Entity, &HudDock, &mut Node),
        (
            Without<HudNode>,
            Without<HudArt>,
            Without<HudText>,
            Without<ToastList>,
        ),
    >,
    mut nodes: Query<(Entity, &HudNode, &mut Node, Option<&ChildOf>)>,
    mut art_cards: Query<
        (&HudArt, &mut Node, Option<&CockpitCard>),
        (Without<HudNode>, Without<HudDock>, Without<ToastList>),
    >,
    mut detail_labels: Query<
        (&HudText, &mut Node),
        (
            Without<HudArt>,
            Without<HudDock>,
            Without<HudNode>,
            Without<ToastList>,
        ),
    >,
    mut toast: Single<&mut Node, (With<ToastList>, Without<HudNode>, Without<HudDock>)>,
) {
    let (width, height) = (
        window.width() / prefs.ui_scale,
        window.height() / prefs.ui_scale,
    );
    let compact = height < 620.;
    let in_cockpit = cockpit.as_ref().is_some_and(|c| c.vehicle.is_some());
    // At very small logical heights only the non-driving planet breakdown
    // folds. Money, planet progress, goal/scanner and all real instruments
    // remain present; normal/exterior layout always restores all details.
    let tight_cockpit = in_cockpit && height < 455.;
    let mut left_dock = None;
    let mut right_dock = None;
    for (id, kind, mut node) in &mut docks {
        match kind {
            HudDock::UpperLeft => left_dock = Some(id),
            HudDock::LowerRight => {
                right_dock = Some(id);
                let (top, bottom) = if in_cockpit {
                    (px(14), auto())
                } else {
                    (auto(), px(14))
                };
                if node.top != top {
                    node.top = top;
                }
                if node.bottom != bottom {
                    node.bottom = bottom;
                }
            }
        }
    }
    let wanted = if compact {
        HudDock::LowerRight
    } else {
        HudDock::UpperLeft
    };
    if let Some(dock) = match wanted {
        HudDock::UpperLeft => left_dock,
        HudDock::LowerRight => right_dock,
    } {
        for (entity, kind, mut node, parent) in &mut nodes {
            match kind {
                HudNode::ToolPanel if parent.is_some_and(|p| p.parent() != dock) => {
                    commands.entity(entity).insert(ChildOf(dock));
                }
                HudNode::TargetPanel | HudNode::JetPanel => {
                    if matches!(kind, HudNode::TargetPanel) {
                        if let Some(target_dock) = if in_cockpit { left_dock } else { right_dock } {
                            if parent.is_some_and(|p| p.parent() != target_dock) {
                                if in_cockpit {
                                    commands.entity(target_dock).add_child(entity);
                                } else {
                                    commands.entity(target_dock).insert_children(0, &[entity]);
                                }
                            }
                        }
                    }
                    let padding = UiRect::new(
                        px(21),
                        px(21),
                        px(if compact { 11. } else { 15. }),
                        px(if compact { 9. } else { 10. }),
                    );
                    if node.padding != padding {
                        node.padding = padding;
                    }
                }
                HudNode::Lines => {
                    let w = px(hint_width(width));
                    let y = px(if compact || in_cockpit { 9. } else { 12. });
                    let padding = UiRect::new(px(64), px(18), y, y);
                    if node.width != w {
                        node.width = w;
                    }
                    if node.padding != padding {
                        node.padding = padding;
                    }
                }
                HudNode::VolumeIncome if tight_cockpit => {
                    node.display = Display::None;
                }
                HudNode::Selected => {
                    let min = px(if compact { 72. } else { 81. });
                    if node.min_height != min {
                        node.min_height = min;
                    }
                }
                _ => {}
            }
        }
    }
    // Reduce empty artwork margins rather than shrinking the requested
    // type at a compact logical height (UiScale remains user-controlled).
    for (kind, mut label) in &mut detail_labels {
        if matches!(kind, HudText::Area | HudText::Fields | HudText::Bonus) {
            let want = if tight_cockpit {
                Display::None
            } else {
                Display::Flex
            };
            if label.display != want {
                label.display = want;
            }
        }
    }
    for (art, mut card, cockpit_card) in &mut art_cards {
        if let Some(CockpitCard::Title) = cockpit_card {
            let height = px(if in_cockpit { 72. } else { 81. });
            if card.min_height != height {
                card.min_height = height;
            }
            let padding = UiRect::new(
                px(82),
                px(18),
                px(if in_cockpit { 7. } else { 10. }),
                px(if in_cockpit { 9. } else { 15. }),
            );
            if card.padding != padding {
                card.padding = padding;
            }
            continue;
        }
        let want = match art {
            HudArt::Pouch => UiRect::new(
                px(76),
                px(16),
                px(if compact { 8. } else { 12. }),
                px(if compact { 10. } else { 14. }),
            ),
            HudArt::Scan => UiRect::new(
                px(21),
                px(21),
                px(
                    if in_cockpit && matches!(cockpit_card, Some(CockpitCard::Details)) {
                        7.
                    } else if compact {
                        11.
                    } else {
                        15.
                    },
                ),
                px(
                    if in_cockpit && matches!(cockpit_card, Some(CockpitCard::Details)) {
                        7.
                    } else if compact {
                        9.
                    } else {
                        10.
                    },
                ),
            ),
            _ => continue,
        };
        if card.padding != want {
            card.padding = want;
        }
    }
    // Centre notices between the two docks when there is room. At short
    // logical widths wrap in the available centre; no fixed-width text clips.
    let (inset, top) = toast_bounds(width);
    if toast.left != inset {
        toast.left = inset;
    }
    if toast.right != inset {
        toast.right = inset;
    }
    if toast.top != top {
        toast.top = top;
    }
}

fn hint_width(width: f32) -> f32 {
    // Leave at least 180 logical pixels in the middle when the viewport
    // permits it; the edge measurement/vehicle paper keeps its fixed width.
    (width - PANEL_WIDTH - 28. - 180.).clamp(PANEL_WIDTH, HINT_MAX_WIDTH)
}

fn toast_bounds(width: f32) -> (Val, Val) {
    let side = hint_width(width) + 22.;
    if width >= side * 2. + 165. {
        (px(side.max((width - TOAST_WIDTH) * 0.5)), px(14.))
    } else {
        // Extremely narrow windows retain complete, wrapping notifications;
        // preserve the pouch header even if the remaining surface is small.
        (px((width * 0.18).max(8.)), px(96.))
    }
}

/// Actual map capture revealed ghosted HUD behind translucent map panels.
fn hide_world_hud(mode: Res<InputMode>, mut roots: Query<&mut Visibility, With<WorldHudRoot>>) {
    let want = if *mode == InputMode::Play && !status_icons::catalogue_requested() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut roots {
        visibility.set_if_neq(want);
    }
}
fn cockpit_road_text(lang: LocalLanguage, r: RoadReadout) -> String {
    let gear = |g: i8| match g {
        -1 => "R".into(),
        0 => "N".into(),
        n => n.to_string(),
    };
    if r.shifting {
        localized!(
            lang,
            "GANG {} > {} · {:04.0} rpm",
            "GEAR {} > {} · {:04.0} rpm",
            gear(r.gear),
            gear(r.target_gear),
            r.rpm
        )
    } else {
        localized!(
            lang,
            "GANG {} · {:04.0} rpm",
            "GEAR {} · {:04.0} rpm",
            gear(r.gear),
            r.rpm
        )
    }
}
fn cockpit_mode_text(
    lang: LocalLanguage,
    v: &Vehicle,
    s: &CockpitSample,
    values: &Balancing,
) -> String {
    let flight = match s.flight {
        FlightMode::Ground if s.kind == VehicleKind::Hovercraft => {
            lang.text("BODENNAH", "GROUND HOVER")
        }
        FlightMode::Ground => lang.text("BODEN", "GROUND"),
        FlightMode::Taxi => lang.text("ROLLEN", "TAXI"),
        FlightMode::Airborne | FlightMode::Flight => lang.text("FLUG", "FLIGHT"),
        FlightMode::Hover => lang.text("SCHWEBEN", "HOVER"),
        FlightMode::FlightRequested => lang.text("FLUG ANGEFORDERT", "FLIGHT REQUESTED"),
        FlightMode::ReturningToHover => lang.text("LANDEANFLUG", "LANDING"),
    };
    let work = match s.work {
        WorkMode::NotFitted if s.energy.is_none() => {
            lang.text("Transport ohne Verbrauch", "Transport without fuel use")
        }
        WorkMode::NotFitted => lang.text("Transport", "Transport"),
        WorkMode::Off => lang.text("Gerät aus", "Tool off"),
        WorkMode::Ready => lang.text("Bereit", "Ready"),
        WorkMode::WaitingForEnergy => lang.text("Energie leer", "No energy"),
        WorkMode::FlightInhibited => lang.text("Auftauen gesperrt", "Thaw inhibited"),
        WorkMode::Working => lang.text("Auftauen", "Thawing"),
    };
    let mut text = format!("{flight} · {work}");
    if !matches!(s.work, WorkMode::NotFitted) {
        text += &localized!(
            lang,
            " · Spur {} m",
            " · Swath {} m",
            locale::decimal(lang, v.width_m(values), 1)
        );
    }
    if matches!(s.kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
        text.push('\n');
        text += &format!(
            "{} {}",
            lang.text("HÖHE ÜBER GRUND", "HEIGHT AGL"),
            s.altitude_m.map_or_else(
                || "—".into(),
                |h| format!("{} m", locale::decimal(lang, h, 1))
            )
        );
    }
    text
}
/// Only trim exactly known duplicated producer phrases, and only when their
/// real equivalent was confirmed by the physical cockpit instrumentation.
fn cockpit_radio(lines: &HudLines, s: &CockpitSample) -> HudLines {
    let mut next = HudLines::default();
    for (&key, value) in &lines.0 {
        let text = match key {
            "transport"
                if s.kind == VehicleKind::GKlasse
                    && value == "G-Klasse: vorläufiger Transportbetrieb ohne Verbrauch" =>
            {
                continue;
            }
            "transport" if s.kind == VehicleKind::Cessna => {
                if let Some(rest) =
                    value.strip_prefix("Cessna: vorläufiger Transportbetrieb ohne Verbrauch\n")
                {
                    if rest.starts_with("Höhe ") {
                        rest.split_once(", ").map_or(rest, |(_, hint)| hint)
                    } else {
                        rest
                    }
                } else {
                    value
                }
            }
            "fahrzeug_tank" if s.energy.is_some() && value.starts_with("Tank ") => {
                if let Some((_, hint)) = value.split_once(" - ") {
                    hint
                } else if value == "Tank leer" {
                    value
                } else if value.contains(" / ") && value.ends_with(" l") {
                    continue;
                } else {
                    value
                }
            }
            "raumschiff" if s.energy.is_some() && value.starts_with("Raumschiff: ") => {
                if let Some((_, after)) = value.split_once(" · Akku ") {
                    if let Some((_, hint)) = after.split_once(" · ") {
                        hint
                    } else if after.ends_with(" %") {
                        continue;
                    } else {
                        value
                    }
                } else {
                    value
                }
            }
            _ => value,
        };
        if !text.is_empty() {
            next.set(key, text);
        }
    }
    next
}
/// Actual computed physical-pixel UI panels during the targeted native
/// E134 proof. No guessed layout, visibility spoofing or screenshot masking.
pub(crate) fn review_cockpit_panels(world: &World, id: VehicleId) -> Option<Vec<Rect>> {
    use bevy::text::TextLayoutInfo;
    use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
    let current = world.get_resource::<CockpitPresentation>()?;
    let sample = current.active(id).then_some(current.sample).flatten()?;
    if world
        .get_resource::<crate::models::transport::InstrumentSamples>()?
        .get(id)
        != Some(sample)
    {
        return None;
    }
    let actual_box = |node: &ComputedNode, tr: &UiGlobalTransform| -> Option<Rect> {
        let size = node.size();
        if !size.is_finite() || size.min_element() <= 0. {
            return None;
        }
        let m = tr.affine();
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        for p in [
            Vec2::new(-size.x, -size.y),
            Vec2::new(-size.x, size.y),
            Vec2::new(size.x, -size.y),
            size,
        ] {
            let p = m.transform_point2(p * 0.5);
            if !p.is_finite() {
                return None;
            }
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Some(Rect { min: lo, max: hi })
    };
    let mut panels = Vec::new();
    let mut instrument = None;
    let mut query = world.try_query::<(
        &HudNode,
        &Node,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>()?;
    for (kind, node, geometry, tr, visible) in query.iter(world) {
        if !matches!(
            kind,
            HudNode::StatsPanel | HudNode::TargetPanel | HudNode::VehiclePanel | HudNode::Lines
        ) || node.display == Display::None
            || !visible.get()
        {
            continue;
        }
        let rect = actual_box(geometry, tr)?;
        if matches!(kind, HudNode::VehiclePanel) {
            instrument = Some(rect);
        }
        panels.push(rect);
    }
    let instrument = instrument?;
    let mut windows = world.try_query_filtered::<&Window, With<PrimaryWindow>>()?;
    let window = windows.single(world).ok()?;
    if instrument.min.cmplt(Vec2::ZERO).any()
        || instrument
            .max
            .cmpgt(Vec2::new(
                window.physical_width() as f32,
                window.physical_height() as f32,
            ))
            .any()
    {
        return None;
    }
    // Check actual rendered glyph extents, not Text string lengths. Hidden
    // controls/energy panels are not required for incompatible classes.
    let mut texts = world.try_query::<(
        &HudText,
        &Text,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
        &TextLayoutInfo,
        Option<&CalculatedClip>,
    )>()?;
    let mut required = 0;
    for (kind, text, node, tr, visible, layout, clip) in texts.iter(world) {
        let want = match kind {
            HudText::VehicleName | HudText::Speed | HudText::VehicleMode => true,
            HudText::Road | HudText::Load => sample.road.is_some(),
            HudText::VehicleEnergy => sample.energy.is_some(),
            _ => false,
        };
        if !want {
            continue;
        }
        if !visible.get() || text.0.is_empty() || layout.glyphs.is_empty() {
            return None;
        }
        let affine = tr.affine();
        let own = actual_box(node, tr)?;
        for glyph in &layout.glyphs {
            let half = glyph.atlas_info.rect.size() * 0.5;
            if !half.is_finite() || half.min_element() < 0. {
                return None;
            }
            let position = node.content_box().min + glyph.position;
            for off in [
                Vec2::new(-half.x, -half.y),
                Vec2::new(-half.x, half.y),
                Vec2::new(half.x, -half.y),
                half,
            ] {
                let p = affine.transform_point2(position + off);
                if !p.is_finite()
                    || p.cmplt(instrument.min - Vec2::splat(2.)).any()
                    || p.cmpgt(instrument.max + Vec2::splat(2.)).any()
                    || p.cmplt(own.min - Vec2::splat(2.)).any()
                    || p.cmpgt(own.max + Vec2::splat(2.)).any()
                    || clip.is_some_and(|c| !c.contains_point(p))
                {
                    return None;
                }
            }
        }
        required += 1;
    }
    (required == 3 + usize::from(sample.road.is_some()) * 2 + usize::from(sample.energy.is_some()))
        .then_some(panels)
}
fn road_text(lang: LocalLanguage, r: &RoadTelemetry) -> String {
    let gear = |g: i8| match g {
        -1 => "R".into(),
        0 => "N".into(),
        n => n.to_string(),
    };
    if r.shift_remaining_s > 0. {
        localized!(
            lang,
            "GANG {} › {}  ·  {:04.0} rpm",
            "GEAR {} › {}  ·  {:04.0} rpm",
            gear(r.gear),
            gear(r.target_gear),
            r.rpm
        )
    } else {
        localized!(
            lang,
            "GANG {}  ·  {:04.0} rpm",
            "GEAR {}  ·  {:04.0} rpm",
            gear(r.gear),
            r.rpm
        )
    }
}
fn visible_lines_context(lines: &HudLines, in_vehicle: bool, jetpack: bool) -> String {
    lines
        .0
        .iter()
        .filter(|(key, value)| {
            !value.is_empty()
                && !(in_vehicle && matches!(**key, "fahrzeug_2_zustand" | "fahrzeug_3_geraet"))
                && !(jetpack && key.starts_with("jetpack"))
        })
        .map(|(_, value)| value.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}
fn visible_lines_context_localized(
    lang: LocalLanguage,
    lines: &HudLines,
    in_vehicle: bool,
    jetpack: bool,
    arrows: bool,
) -> String {
    lines
        .0
        .iter()
        .filter(|(key, value)| {
            !value.is_empty()
                && !(in_vehicle && matches!(**key, "fahrzeug_2_zustand" | "fahrzeug_3_geraet"))
                && !(jetpack && key.starts_with("jetpack"))
        })
        .map(|(key, value)| locale::hint(lang, key, value, arrows))
        .collect::<Vec<_>>()
        .join("\n")
}
/// Localized HUD text is still produced by existing game systems. Only their
/// known fixed key hints are adapted; no player content or IDs are modified.
fn visible_lines_device(
    lang: LocalLanguage,
    lines: &HudLines,
    in_vehicle: bool,
    jetpack: bool,
    arrows: bool,
    pad: Option<(&ControllerFrame, &GamepadConfig)>,
) -> String {
    visible_lines_device_mode(lang, lines, in_vehicle, jetpack, arrows, pad, true)
}
fn visible_lines_device_mode(
    lang: LocalLanguage,
    lines: &HudLines,
    in_vehicle: bool,
    jetpack: bool,
    arrows: bool,
    pad: Option<(&ControllerFrame, &GamepadConfig)>,
    walk_help: bool,
) -> String {
    let Some((f, c)) = pad else {
        return visible_lines_context_localized(lang, lines, in_vehicle, jetpack, arrows);
    };
    let symbol = |a| f.ui_symbol(c, a, "");
    let mut hints = Vec::new();
    for (&key, value) in &lines.0 {
        if value.is_empty()
            || (in_vehicle && matches!(key, "fahrzeug_2_zustand" | "fahrzeug_3_geraet"))
            || (jetpack && key.starts_with("jetpack"))
        {
            continue;
        }
        let mut text = locale::hint(lang, key, value, arrows);
        match key {
            "fahrzeug_4_tasten" => {
                text = format!(
                    "LS {} · RS {} · {} {}",
                    lang.text("Fahren", "Drive"),
                    lang.text("Blick", "look"),
                    symbol(ControlAction::CameraCycle),
                    lang.text("Kamera", "camera")
                );
                if matches!(
                    f.context,
                    ControllerContext::WorkTruck
                        | ControllerContext::Hovercraft
                        | ControllerContext::Ship
                ) {
                    text += &format!(
                        " · {} {}",
                        symbol(ControlAction::VehicleWork),
                        lang.text("Auftaugerät", "heat tool")
                    );
                }
                if matches!(
                    f.context,
                    ControllerContext::Plane | ControllerContext::Ship
                ) {
                    text += &format!(
                        " · {}/{} {}",
                        symbol(ControlAction::ClimbUp),
                        symbol(ControlAction::ClimbDown),
                        lang.text("Höhe", "altitude")
                    );
                }
                if f.context == ControllerContext::Ship {
                    text += &format!(
                        " · {} {}",
                        symbol(ControlAction::FlightToggle),
                        lang.text("Flugmodus", "flight mode")
                    );
                }
            }
            "fahrzeug_1_hinweis" => {
                if let Some(t) = text.strip_prefix("E · ") {
                    text = format!("{} · {t}", symbol(ControlAction::Interact));
                }
            }
            "homebase" => {
                text = text
                    .replace("F · ", &format!("{} · ", symbol(ControlAction::Workbench)))
                    .replace(
                        "B mobiler Shop",
                        &format!(
                            "{} {}",
                            symbol(ControlAction::OpenShop),
                            lang.text("mobiler Shop", "mobile shop")
                        ),
                    )
                    .replace(
                        "B mobile shop",
                        &format!("{} mobile shop", symbol(ControlAction::OpenShop)),
                    )
                    .replace(
                        "M Karte",
                        &format!("{} Karte", symbol(ControlAction::OpenMap)),
                    )
                    .replace("M map", &format!("{} map", symbol(ControlAction::OpenMap)));
            }
            "homebase_start" | "erste_schritte" => {
                let tool = symbol(ControlAction::Tool);
                text = text
                    .replace("linke Maustaste", &tool)
                    .replace("left mouse", &tool)
                    .replace("B →", &format!("{} →", symbol(ControlAction::OpenShop)))
                    .replace(
                        "2 drücken",
                        &format!("{} drücken", symbol(ControlAction::NextTool)),
                    )
                    .replace(
                        "press 2",
                        &format!("press {}", symbol(ControlAction::NextTool)),
                    );
            }
            "bau_2" => {
                text = text.replace(
                    "G · ",
                    &format!("{} · ", symbol(ControlAction::BuildConfirm)),
                );
            }
            "bau_3" => {
                text = text.replace(
                    "X · ",
                    &format!("{} · ", symbol(ControlAction::BuildCancel)),
                );
            }
            "transport" => {
                text = text
                    .replace(
                        "R steigen, F sinken",
                        &format!(
                            "{} steigen, {} sinken",
                            symbol(ControlAction::ClimbUp),
                            symbol(ControlAction::ClimbDown)
                        ),
                    )
                    .replace(
                        "R ascend, F descend",
                        &format!(
                            "{} ascend, {} descend",
                            symbol(ControlAction::ClimbUp),
                            symbol(ControlAction::ClimbDown)
                        ),
                    )
                    .replace(
                        "mit R ab",
                        &format!("mit {} ab", symbol(ControlAction::ClimbUp)),
                    )
                    .replace(
                        "with R at",
                        &format!("with {} at", symbol(ControlAction::ClimbUp)),
                    );
            }
            _ => {}
        }
        hints.push(text);
    }
    let controls = match f.context {
        ControllerContext::Walk => format!(
            "{} {} · {} {} · {}/{} {} · {} {} · {} {}",
            symbol(ControlAction::Tool),
            lang.text("Auftauen", "Thaw"),
            symbol(ControlAction::JumpJetpack),
            lang.text("Sprung", "jump"),
            symbol(ControlAction::PreviousTool),
            symbol(ControlAction::NextTool),
            lang.text("Werkzeug", "tool"),
            symbol(ControlAction::OpenMap),
            lang.text("Karte", "map"),
            symbol(ControlAction::OpenShop),
            lang.text("Shop", "shop")
        ),
        ControllerContext::Build => format!(
            "{} {} · {} {}",
            symbol(ControlAction::BuildConfirm),
            lang.text("Bauen", "build"),
            symbol(ControlAction::BuildCancel),
            lang.text("Abbrechen", "cancel")
        ),
        _ => format!(
            "{} {} · {} {}",
            symbol(ControlAction::OpenMap),
            lang.text("Karte", "map"),
            symbol(ControlAction::OpenShop),
            lang.text("Shop", "shop")
        ),
    };
    // Getting-started help is reversible via the existing preferences.
    // Never hide actual contextual interaction, safety, supply or navigation
    // lines, and never change the vehicle/flight control contract here.
    if f.context != ControllerContext::Walk || walk_help {
        hints.push(controls);
    }
    hints.join("\n")
}
#[cfg(test)]
#[test]
fn e121_hud_actual_active_device_hints_follow_rebound_buttons_and_disconnect() {
    use crate::input::gamepad::{PadControl, producer_fixture as f};
    let mut a = f::app(crate::session::Role::Guest);
    let mut prefs = Preferences::default();
    let before = prefs.controller.binding(ControlAction::OpenMap);
    let swap = prefs.controller.binding(ControlAction::OpenShop);
    prefs
        .controller
        .rebind(
            prefs.controller.revision,
            &[
                (ControlAction::OpenMap, swap),
                (ControlAction::OpenShop, before),
            ],
        )
        .unwrap();
    // OpenMap/Shop have the same gameplay scope and both remain reachable.
    a.insert_resource(prefs);
    let pad = f::connect(&mut a);
    f::button(&mut a, pad, PadControl::South, 1.);
    let mut lines = HudLines::default();
    lines.set("homebase", "F · Werkbank öffnen · B mobiler Shop");
    lines.set(
        "erste_schritte",
        "Auf Eis zielen und linke Maustaste halten.",
    );
    let frame = a.world().resource::<ControllerFrame>();
    let config = a.world().resource::<GamepadConfig>();
    let hint = visible_lines_device(
        LocalLanguage::De,
        &lines,
        false,
        false,
        false,
        Some((frame, config)),
    );
    assert!(hint.contains("D→ Karte") && hint.contains("D↑ Shop") && hint.contains("RT"));
    assert!(!hint.contains("linke Maustaste"));
    let compact = visible_lines_device_mode(LocalLanguage::De,&lines,false,false,false,Some((frame,config)),false);
    assert!(compact.contains("Werkbank") && compact.contains("RT"));
    assert!(!compact.contains("Sprung"),"optional generic help can be disabled; real contextual interaction remains");
    assert!(!compact.contains("linke Maustaste"));
    f::disconnect(&mut a, pad);
    let fallback = visible_lines_device(LocalLanguage::De, &lines, false, false, false, None);
    assert!(fallback.contains("linke Maustaste") && fallback.contains("B mobiler Shop"));
}

fn visible_lines(lines: &HudLines) -> String {
    let lines: Vec<_> = lines
        .0
        .values()
        .filter(|l| !l.is_empty())
        .map(String::as_str)
        .collect();
    lines.join("\n")
}

/// Leer im Fahrzeug, dort ruhen die Handwerkzeuge.
fn selected_tool(
    players: &Players,
    id: PlayerId,
    inventory: &Inventory,
    fleet: &Fleet,
    values: &Balancing,
) -> String {
    selected_tool_localized(LocalLanguage::De, players, id, inventory, fleet, values, None,None)
}
fn selected_tool_localized(
    lang: LocalLanguage,
    players: &Players,
    id: PlayerId,
    inventory: &Inventory,
    fleet: &Fleet,
    values: &Balancing,
    research: Option<&crate::economy::research::ResearchState>,
    powertrain:Option<&crate::vehicles::powertrain_parts::PowertrainState>,
) -> String {
    let number = |v, d| locale::numeric_de(lang, number(v, d));
    if let Some(vehicle) = players
        .get(id)
        .and_then(|p| p.vehicle)
        .and_then(|id| fleet.all.get(&id))
    {
        let Ok(cap)=vehicle.capacity_upgraded(values,research,powertrain)else{return lang.text("Kapazität nicht verfügbar","Capacity unavailable").into();};
        let energy = if cap > 0. {
            format!(
                "{} / {} {} · {}",
                number(vehicle.energy, 1),
                number(cap, 1),
                if vehicle.settings(values).akku_kwh.is_some() {
                    "kWh"
                } else {
                    "l"
                },
                if vehicle.energy <= 0. {
                    lang.text("LEER", "EMPTY")
                } else if vehicle.energy / cap < 0.2 {
                    lang.text("RESERVE", "RESERVE")
                } else {
                    lang.text("VERSORGT", "SUPPLIED")
                }
            )
        } else {
            lang.text("kein Tank erforderlich", "No tank required")
                .into()
        };
        return localized!(
            lang,
            "{} · {} · {} · {} m Spur",
            "{} · {} · {} · {} m swath",
            locale::equipment(lang, vehicle.kind.key()),
            if vehicle.flying {
                lang.text("FLUG", "FLIGHT")
            } else if vehicle.working {
                lang.text("AUFTAUEN", "THAWING")
            } else {
                lang.text("BODEN · GERÄT AUS", "GROUND · TOOL OFF")
            },
            energy,
            locale::decimal(lang,vehicle.width_m(values),1)
        );
    }
    match players.get(id) {
        Some(player) if player.vehicle.is_none() && !player.tool.is_empty() => {
            let name = locale::equipment(lang, &player.tool);
            if inventory.tools.contains(&player.tool) {
                localized!(lang, "Werkzeug: {name}", "Tool: {name}")
            } else {
                localized!(lang, "Nicht gekauft: {name}", "Not owned: {name}")
            }
        }
        _ => String::new(),
    }
}

/// The full-screen shop already has authoritative inline purchase feedback.
/// Keep global unlock notices queued rather than draw over the team wallet or
/// confirmation bar at 720p. Resume their remaining lifetime on return.
fn sync_toast_visibility(mode: Res<InputMode>, mut list: Single<&mut Visibility, With<ToastList>>) {
    list.set_if_neq(if *mode == InputMode::Shop {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
}

fn show_toasts(
    mut commands: Commands,
    mut toasts: ResMut<Toasts>,
    prefs: Option<Res<Preferences>>,
    fonts: Res<Assets<Font>>,
    server: Option<Res<AssetServer>>,
    list: Single<(Entity, Option<&Children>), With<ToastList>>,
    mut notes: Query<(&mut Note, &mut Text, &RawToast)>,
) {
    let relocalize = prefs.as_ref().is_some_and(|p|p.is_changed()) || fonts.is_changed();
    if toasts.0.is_empty() && !relocalize { return; }
    let ascii = ascii_only(&fonts);
    let lang = locale::active(prefs.as_deref());
    if relocalize {
        for (_,mut text,raw) in &mut notes {
            let translated=printable(locale::legacy_notice(lang,&raw.0),ascii);
            if text.0!=translated {text.0=translated;}
        }
    }
    let (list, children) = list.into_inner();
    let mut shown: VecDeque<Entity> = children.into_iter().flatten().copied().collect();
    let mut fresh: Vec<String> = Vec::new();
    for message in std::mem::take(&mut toasts.0) {
        // Repeat identity is the original producer message, not potentially
        // equal translated glyphs (different opaque request IDs stay distinct).
        let repeated = shown.iter().any(|&entity| {
            notes.get_mut(entity).is_ok_and(|(mut note, _, raw)| {
                let same = raw.0 == message;
                if same {
                    note.age = 0.0;
                }
                same
            })
        });
        if !message.is_empty() && !repeated && !fresh.contains(&message) {
            fresh.push(message);
        }
    }
    let skipped = fresh.len().saturating_sub(TOAST_MAX);
    for message in fresh.into_iter().skip(skipped) {
        if shown.len() >= TOAST_MAX
            && let Some(oldest) = shown.pop_front()
        {
            commands.entity(oldest).try_despawn();
        }
        let toast = commands
            .spawn((
                Note {
                    age: 0.0,
                    life: TOAST_LIFE,
                    rise: 0.0,
                },
                Text::new(printable(locale::legacy_notice(lang,&message),ascii)),
                RawToast(message),
                TextFont::from_font_size(17.0),
                TextColor(INK),
                TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
                LineHeight::RelativeToFont(1.22),
                skin(server.as_deref(), HudArt::Notice),
                Node {
                    max_width: percent(100),
                    padding: UiRect::new(px(39), px(18), px(10), px(9)),
                    ..default()
                },
                Pickable::IGNORE,
                ChildOf(list),
            ))
            .id();
        shown.push_back(toast);
    }
}

/// Fasst Fläche und Geld zusammen, statt jeden Tick eine Zahl zu zeigen.
fn show_popups(
    mut commands: Commands,
    time: Res<Time>,
    fonts: Res<Assets<Font>>,
    mut feed: ResMut<HudFeed>,
    mut since_last: Local<f32>,
    mut waited: Local<f32>,
    prefs: Option<Res<Preferences>>,
) {
    *since_last += time.delta_secs();
    if feed.popup_area <= 0.0 {
        *waited = 0.0;
        return;
    }
    *waited += time.delta_secs();
    let threshold = if feed.volume_mode {
        POPUP_VOLUME_M3
    } else {
        POPUP_AREA_M2
    };
    if *since_last < POPUP_GAP || (feed.popup_area < threshold && *waited < POPUP_WAIT) {
        return;
    }
    *since_last = 0.0;
    *waited = 0.0;
    let lang = locale::active(prefs.as_deref());
    let money = |v| locale::numeric_de(lang, money(v));
    let area = |v| locale::numeric_de(lang, area(v));
    let volume_amount = |v| locale::numeric_de(lang, volume_amount(v));
    let q = std::mem::take(&mut feed.popup_area);
    let mut text = if feed.volume_mode {
        format!("+{}", volume_amount(q))
    } else {
        format!("+{}", area(q))
    };
    let earned = std::mem::take(&mut feed.popup_money);
    if earned >= if feed.volume_mode { 1e-9 } else { 0.01 - 1e-6 } {
        text += &localized!(lang, "  +{} Geld", "  +{} money", money(earned));
    }
    commands.spawn((
        Note {
            age: 0.0,
            life: POPUP_LIFE,
            rise: if prefs.as_ref().is_some_and(|p| p.reduced_motion) {
                0.
            } else {
                POPUP_RISE
            },
        },
        Text::new(printable(text, ascii_only(&fonts))),
        TextFont::from_font_size(20.0),
        TextColor(palette::ACCENT_TEAL),
        TextLayout::no_wrap(),
        TextShadow {
            offset: Vec2::splat(1.5),
            color: Color::BLACK,
        },
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            margin: UiRect::new(px(30), px(0), px(24), px(0)),
            ..default()
        },
        GlobalZIndex(-1),
        Pickable::IGNORE,
        DespawnOnExit(GameState::Playing),
    ));
}

fn fade_notes(
    mut commands: Commands,
    time: Res<Time>,
    mode: Res<InputMode>,
    toast_lists: Query<(), With<ToastList>>,
    mut notes: Query<(
        Entity,
        Option<&ChildOf>,
        &mut Note,
        &mut Node,
        &mut TextColor,
        Option<&mut TextShadow>,
    )>,
) {
    for (entity, parent, mut note, mut node, mut color, shadow) in &mut notes {
        if *mode == InputMode::Shop && parent.is_some_and(|p| toast_lists.contains(p.parent())) {
            continue;
        }
        note.age += time.delta_secs();
        if note.age >= note.life {
            commands.entity(entity).try_despawn();
            continue;
        }
        if note.rise != 0.0 {
            node.margin.top = px(24.0 - note.rise * note.age);
        }
        let alpha = ((note.life - note.age) / FADE).min(1.0);
        if color.0.alpha() == alpha {
            continue;
        }
        color.0.set_alpha(alpha);
        if let Some(mut shadow) = shadow {
            shadow.color.set_alpha(alpha);
        }
    }
}

// ---------------------------------------------------------------- Texte

/// Bevys eingebaute Schrift enthält nur ASCII. Sobald das Projekt die
/// Standardschrift ersetzt, erscheinen Umlaute und ² unverändert.
fn ascii_only(fonts: &Assets<Font>) -> bool {
    fonts
        .get(&Handle::<Font>::default())
        .is_none_or(|font| font.data.as_ref().len() == DEFAULT_FONT_DATA.len())
}

fn printable(text: String, ascii: bool) -> String {
    if !ascii || text.is_ascii() {
        return text;
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            '²' => out.push('2'),
            '³' => out.push('3'),
            '€' => out.push_str("EUR"),
            '×' => out.push('x'),
            '…' => out.push_str("..."),
            '→' => out.push_str("->"),
            '←' => out.push_str("<-"),
            '↑' => out.push_str("up"),
            '↓' => out.push_str("down"),
            '·' | '–' | '—' | '•' | '−' => out.push('-'),
            '„' | '“' | '”' => out.push('"'),
            '‚' | '‘' | '’' => out.push('\''),
            '\u{a0}' | '\u{202f}' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// Deutsche Schreibweise mit Tausenderpunkten.
fn number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) && !out.ends_with('-') {
            out.push('.');
        }
        out.push(c);
    }
    if !fraction.is_empty() {
        out.push(',');
        out.push_str(fraction);
    }
    out
}

/// Ohne überflüssige Nachkommastellen
fn plain(value: f64) -> String {
    value.to_string().replace('.', ",")
}

/// Abgeschnitten, damit nie mehr angezeigt wird, als da ist.
/// Vorläufig, bis `economy::ledger::format_money` (E07) vorliegt.
fn money(value: f64) -> String {
    if value > 0. && value < 0.01 {
        let decimals = ((-value.log10()).ceil() as usize + 1).clamp(4, 10);
        let scale = 10f64.powi(decimals as i32);
        return number((value * scale + 1e-9).floor() / scale, decimals);
    }
    if value >= 100_000.0 {
        number((value + 1e-6).floor(), 0)
    } else {
        number((value.max(0.0) * 100.0 + 1e-6).floor() / 100.0, 2)
    }
}

/// The first breath is ~200 cm³, not "0.000 m³". Unlike area(), the
/// units remain cubic (L = dm³) all the way from a single quantized cell.
pub(crate) fn volume_amount(m3: f64) -> String {
    if !m3.is_finite() {
        return "– m³".into();
    }
    let m3 = m3.max(0.0);
    if m3 == 0.0 {
        return "0 m³".into();
    }
    let cm3 = m3 * 1_000_000.0;
    if cm3 < 1.0 {
        format!("{} mm³", number(m3 * 1_000_000_000.0, 0))
    } else if cm3 < 999.5 {
        format!("{} cm³", number(cm3, usize::from(cm3 < 10.0)))
    } else if m3 < 1.0 {
        format!("{} L", number(m3 * 1000.0, if m3 < 0.01 { 2 } else { 1 }))
    } else if m3 < 1000.0 {
        format!("{} m³", number(m3, 2))
    } else {
        format!("{} m³", number(m3, 0))
    }
}
fn depth_amount(m: f64) -> String {
    if !m.is_finite() {
        return "–".into();
    }
    if m <= 0.0 {
        "0 m".into()
    } else if m < 0.01 {
        format!("{} mm", number(m * 1000.0, 0))
    } else if m < 1.0 {
        format!("{} cm", number(m * 100.0, 1))
    } else {
        format!("{} m", number(m, 2))
    }
}

fn area(m2: f64) -> String {
    let cm2 = m2.max(0.0) * 10_000.0;
    if cm2 < 9_999.5 {
        let decimals = usize::from(cm2 > 0.0 && cm2 < 9.95);
        format!("{} cm²", number(cm2, decimals))
    } else if m2 < 1_000_000.0 {
        let decimals = match m2 {
            m if m < 1_000.0 => 2,
            m if m < 10_000.0 => 1,
            _ => 0,
        };
        format!("{} m²", number(m2, decimals))
    } else {
        format!("{} km²", number(m2 / 1_000_000.0, 4))
    }
}

/// Abgeschnitten statt gerundet: 97,999 % erscheinen nie als 98 %, und 100 %
/// gibt es nur bei `complete`. Kleine Werte bekommen mehr Nachkommastellen.
fn percent_text(fraction: f64, complete: bool, min_decimals: usize) -> String {
    if complete {
        return "100 %".into();
    }
    // Winziger Zuschlag gegen Darstellungsfehler wie 28,999999999999996
    let value = fraction * 100.0 * (1.0 + 1e-14);
    if value.is_nan() || value <= 0.0 {
        return "0 %".into();
    }
    // Die größere Welt macht frühe Prozentwerte winzig; der Flächenwert bleibt exakt sichtbar.
    if value < 0.0001 {
        return "< 0,0001 %".into();
    }
    let decimals = if value < 1.0 {
        ((-value.log10()).ceil() as usize + 1).clamp(min_decimals, 10)
    } else {
        min_decimals
    };
    let scale = 10f64.powi(decimals as i32);
    let cut = (value * scale).floor().min(100.0 * scale - 1.0) / scale;
    format!("{} %", number(cut, decimals))
}

#[cfg(test)]
mod volume_display_tests {
    use super::*;
    use crate::{
        balancing::strata::MaterialId,
        ui::ice_scanner::{Reading, ScanOutput},
    };
    #[test]
    fn cubic_quantity_and_thin_depth_do_not_round_first_breath_to_zero() {
        assert_eq!(volume_amount(0.0), "0 m³");
        assert_eq!(volume_amount(0.0002), "200 cm³");
        assert_eq!(volume_amount(0.000000625), "625 mm³");
        assert!(volume_amount(0.005).ends_with(" L"));
        assert!(volume_amount(1.0).ends_with(" m³"));
        assert_eq!(depth_amount(0.001), "1 mm");
        assert!(depth_amount(0.02).ends_with(" cm"));
        assert_eq!(area(0.01), "100 cm²");
    }
    #[test]
    fn downgraded_scanner_display_cannot_print_cached_deep_information() {
        let output = ScanOutput {
            direction: Some(DVec3::Y),
            pending: false,
            reading: Some(Reading {
                material: Some(MaterialId::Snow),
                efficiency: Some(1.0),
                tariff: Some(50.0),
                remaining: Some(0.061),
                layers: vec![(MaterialId::Snow, 0.001), (MaterialId::Crystal, 0.06)],
                nearby: vec![(MaterialId::Crystal, 3)],
                nearby_samples: 25,
            }),
        };
        let localized = scan_text_localized(LocalLanguage::En, 1, &output);
        assert!(
            localized.contains("Snow")
                && !localized.contains("Remaining depth")
                && !localized.contains("Veins")
        );
        assert!(scan_text_localized(LocalLanguage::En, 2, &output).contains("Remaining depth"));
        let first = scan_text(1, &output);
        assert!(
            first.contains("Schnee")
                && !first.contains("Kristall")
                && !first.contains("Resttiefe")
                && !first.contains("Adern")
        );
        assert!(scan_text(2, &output).contains("Resttiefe"));
        assert!(scan_text(3, &output).contains("1 mm"));
        assert!(scan_text(4, &output).contains("3/25"));
        assert!(scan_text(5, &output).contains("M / V"));
        assert!(
            scan_text(
                5,
                &ScanOutput {
                    pending: true,
                    ..Default::default()
                }
            )
            .contains("Zielsuche")
        );
    }
}

#[cfg(test)]
mod affordability_parity_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// Run the actual production HUD ECS systems against the real catalog and
    /// compare the text + actual Node width to a genuine Ledger::buy. The
    /// cloned purchase account is independent of the displayed one.
    fn hud_offer_case(key: &str, price_override: Option<f64>, balance: f64, expected: bool) {
        let mut values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        if let Some(price) = price_override {
            // Deliberately invalid/zero or explicit audit boundary in this
            // isolated test only; never modify the actual configured price.
            values.werkzeuge.get_mut(key).unwrap().preis = price;
        }
        let price = values.werkzeuge[key].preis;
        let inventory = Inventory {
            tools: values
                .werkzeuge
                .keys()
                .filter(|k| k.as_str() != key)
                .cloned()
                .collect(),
        };
        assert_eq!(next_tool(&values, &inventory).unwrap().0, key);
        let mut ledger = Ledger::default();
        ledger.money = balance;
        let mut host_booking = ledger.clone();
        assert_eq!(ledger.affordability(price).is_ok(), expected);
        assert_eq!(
            host_booking
                .buy(
                    OrderId {
                        player: PlayerId::HOST,
                        seq: 1
                    },
                    price
                )
                .is_ok(),
            expected
        );
        let grid = PlanetGrid::new(4.0, 12.0);
        let ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        let mut world = World::new();
        world.insert_resource(ledger);
        world.insert_resource(values);
        world.insert_resource(inventory);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.init_resource::<Players>();
        world.init_resource::<LocalPlayer>();
        world.init_resource::<HudLines>();
        world.init_resource::<HudFeed>();
        world.init_resource::<Assets<Font>>();
        world.init_resource::<Fleet>();
        world.init_resource::<ScannerFrame>();
        world.init_resource::<InputMode>();
        let text = world
            .spawn((HudText::ToolPrice, Text::new("unchanged")))
            .id();
        let fill = world.spawn((HudNode::ToolFill, Node::default())).id();
        world.run_system_once(refresh_texts).unwrap();
        world.run_system_once(refresh_nodes).unwrap();
        let shown = &world.get::<Text>(text).unwrap().0;
        let Val::Px(width) = world.get::<Node>(fill).unwrap().width else {
            panic!("HUD ToolFill must have explicit finite pixel width")
        };
        assert_eq!(
            shown.contains("kaufbar im Shop"),
            expected,
            "price={price:?} balance={balance:?} {shown}"
        );
        assert_eq!(
            width == BAR_WIDTH,
            expected,
            "price={price:?} balance={balance:?} width={width}"
        );
        assert!(width.is_finite() && (0.0..=BAR_WIDTH).contains(&width));
        if !price.is_finite() || price < 0.0 {
            assert_eq!(width, 0.0);
            assert_eq!(shown, "Ungueltiger Preis");
        } else if !balance.is_finite() || balance < 0.0 {
            assert_eq!(width, 0.0);
            assert_eq!(shown, "Ungueltiger Kontostand");
        } else if !expected {
            assert!(shown.contains(" von "));
            assert_eq!(
                width,
                ((balance / price).clamp(0.0, 1.0) * BAR_WIDTH as f64).floor() as f32
            );
        }
        // Refreshing display is read-only, even for deliberately invalid values.
        assert_eq!(
            world.resource::<Ledger>().money.to_bits(),
            balance.to_bits()
        );
    }

    #[test]
    fn actual_hud_tool_text_and_fill_match_real_small_large_host_bookings() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        for key in ["feuerstock", "plasmawerfer"] {
            let price = values.werkzeuge[key].preis;
            let tolerance = (price * 1e-12).max(1e-9);
            hud_offer_case(key, None, 0.0, false);
            hud_offer_case(key, None, price * 0.5, false);
            hud_offer_case(key, None, price - tolerance * 2.0, false);
            hud_offer_case(key, None, price - tolerance * 0.5, true);
            hud_offer_case(key, None, price, true);
            hud_offer_case(key, None, price + tolerance * 2.0, true);
        }
        // Explicit E232 audit price: difference 5e-5 was too large, and 5e-8
        // is accepted by the host but rejected by the former fixed-epsilon HUD.
        hud_offer_case("plasmawerfer", Some(150_000.0), 149_999.99995, false);
        hud_offer_case("plasmawerfer", Some(150_000.0), 150_000.0 - 5e-8, true);
    }

    #[test]
    fn actual_hud_free_offer_and_invalid_money_or_price_are_safe() {
        hud_offer_case("feuerstock", Some(0.0), 0.0, true);
        hud_offer_case("feuerstock", Some(0.0), 1.0, true);
        for balance in [-0.5e-9, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            hud_offer_case("feuerstock", None, balance, false);
            hud_offer_case("feuerstock", Some(0.0), balance, false);
        }
        for price in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            hud_offer_case("feuerstock", Some(price), 1.0, false);
        }
    }
}

#[cfg(test)]
mod cozy_hud_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::collections::HashSet;

    fn spawned() -> World {
        let mut world = World::new();
        world.run_system_once(spawn_hud).unwrap();
        world
    }

    #[test]
    fn cozy_walk_hud_optional_purchase_tip_can_be_restored_without_hiding_actual_instruments() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(4.,12.);
        let ice = IceWorld::new(&grid,values.welt.abschluss_prozent);
        let mut players=Players::default();
        players.join(PlayerId::HOST,PlayerPose{pos:DVec3::Y*4.,look:DVec3::Z});
        let stock=Inventory{tools:["atem".into()].into_iter().collect()};
        let mut world=spawned();
        world.insert_resource(values);world.insert_resource(grid);world.insert_resource(ice);
        world.insert_resource(stock);world.insert_resource(players);world.insert_resource(LocalPlayer(PlayerId::HOST));
        world.insert_resource(InputMode::Play);world.init_resource::<Preferences>();
        world.init_resource::<Ledger>();world.init_resource::<Fleet>();world.init_resource::<HudFeed>();
        world.init_resource::<HudLines>();world.init_resource::<ScannerFrame>();
        for hints in [true,false,true] {
            world.resource_mut::<Preferences>().hints=hints;
            world.run_system_once(refresh_nodes).unwrap();
            let shown=world.query::<(&HudNode,&Node)>().iter(&world).map(|(k,n)|(*k,n.display)).collect::<Vec<_>>();
            assert!(shown.iter().any(|(k,d)|matches!(k,HudNode::ToolPanel)&&*d==if hints {Display::Flex}else{Display::None}));
            for k in [HudNode::StatsPanel,HudNode::TargetPanel,HudNode::Selected,HudNode::Crosshair] {
                assert!(shown.iter().any(|(item,d)|std::mem::discriminant(item)==std::mem::discriminant(&k)&&*d==Display::Flex));
            }
        }
    }
    #[test]
    fn cozy_hud_has_one_existing_semantic_display_and_exact_approved_skin_paths() {
        let mut world = spawned();
        let mut text_query = world.query::<&HudText>();
        let texts: Vec<_> = text_query
            .iter(&world)
            .map(std::mem::discriminant)
            .collect();
        assert_eq!(texts.len(), 27);
        assert_eq!(texts.iter().collect::<HashSet<_>>().len(), texts.len());
        let mut node_query = world.query::<&HudNode>();
        let nodes: Vec<_> = node_query
            .iter(&world)
            .map(std::mem::discriminant)
            .collect();
        assert_eq!(nodes.len(), 19);
        assert_eq!(nodes.iter().collect::<HashSet<_>>().len(), nodes.len());
        let mut skins = world.query::<(&HudArt, &HudSkin, &Node, &Pickable)>();
        let paths: HashSet<_> = skins
            .iter(&world)
            .map(|(art, backing, node, pick)| {
                assert!(!backing.requested, "no headless asset server");
                assert!(!pick.should_block_lower && !pick.is_hoverable);
                if *art == HudArt::Reticle {
                    assert_eq!(node.left, px(-13.));
                    assert_eq!(node.top, px(-13.));
                    assert_eq!(node.width, px(26.));
                    assert_eq!(node.height, px(26.));
                }
                art.path()
            })
            .collect();
        assert_eq!(
            paths,
            HashSet::from([
                "studio/cozy/hud/pouch.png",
                "studio/cozy/hud/radio.png",
                "studio/cozy/hud/instrument.png",
                "studio/cozy/hud/scan.png",
                "studio/cozy/hud/notice.png",
                "studio/cozy/hud/price.png",
                "studio/cozy/hud/reticle.png",
                "studio/cozy/hud/track.png",
            ])
        );
        let mut root = world.query_filtered::<&Node, With<ToastList>>();
        assert_eq!(root.iter(&world).count(), 1);
        assert_eq!(BAR_WIDTH, PANEL_WIDTH - 42.);
    }

    #[test]
    fn cozy_readability_actual_semantic_typography_wrap_and_contrast() {
        use bevy::text::FontSize;
        let mut world = spawned();
        let mut labels = world.query::<(
            &HudText,
            &TextFont,
            &TypeRole,
            &TextColor,
            &TextLayout,
            &LineHeight,
            &Node,
        )>();
        let mut count = 0;
        for (kind, font, role, color, layout, line, node) in labels.iter(&world) {
            let (size, expected_role, expected_color) = hud_type(*kind);
            assert!(matches!(font.font_size, FontSize::Px(value) if value == size && value >= 14.));
            assert_eq!(*role, expected_role);
            assert_eq!(color.0, expected_color);
            let expected_break = match kind {
                HudText::TargetTitle => LineBreak::NoWrap,
                HudText::Lines
                | HudText::Scanner
                | HudText::IncomeBreakdown
                | HudText::BannerNext => LineBreak::WordOrCharacter,
                _ => LineBreak::WordBoundary,
            };
            assert_eq!(layout.linebreak, expected_break);
            assert_eq!(node.flex_shrink, 0.);
            if expected_break == LineBreak::WordOrCharacter {
                assert_eq!(node.min_width, px(0.));
            }
            assert_eq!(
                *line,
                LineHeight::RelativeToFont(if matches!(kind, HudText::Lines) {
                    1.28
                } else {
                    1.20
                })
            );
            match kind {
                HudText::Money => assert!(size >= 26. && *role == TypeRole::Heading),
                HudText::Planet | HudText::TargetTitle | HudText::ToolTitle | HudText::Selected => {
                    assert!(size >= 16. && *role == TypeRole::Heading)
                }
                HudText::Lines | HudText::TargetProgress | HudText::Area | HudText::Fields => {
                    assert!(size >= 16.)
                }
                _ => {}
            }
            count += 1;
        }
        assert_eq!(count, 27);
        let luminance = |c: Color| {
            let v = c.to_linear();
            0.2126 * v.red + 0.7152 * v.green + 0.0722 * v.blue
        };
        let contrast = |a: Color, b: Color| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        assert!(
            contrast(MUTED, PAPER) >= 8.0,
            "secondary ink must read clearly on warm paper"
        );
        assert!(contrast(INK, PRICE_PAPER) >= 7.0);
        // Lightest nominal linen gradient in the approved read-only radio
        // SVG. Contrast of selected pigment tokens, not a passed GPU image.
        let linen_light = Color::srgb_u8(70, 119, 115);
        assert!(contrast(PAPER, linen_light) >= 4.5 && contrast(SEA, linen_light) >= 4.5);
        // The observed six-source-pixel radio stretch band intersected a
        // bottom stitched seam. The new broad interior preserves this seam.
        let NodeImageMode::Sliced(slicer) = HudArt::Radio.mode() else {
            panic!("radio remains artwork-backed")
        };
        assert_eq!(slicer.border.min_inset.y, 31.);
        assert_eq!(slicer.border.max_inset.y, 34.);
        assert!(126. - slicer.border.min_inset.y - slicer.border.max_inset.y >= 60.);
    }

    #[test]
    fn cozy_readability_icon_rows_have_real_nonshrinking_horizontal_text_lanes() {
        let mut world = spawned();
        let mut rows = world.query::<(
            Entity,
            &Text,
            Option<&HudText>,
            &Node,
            &TextLayout,
            &ChildOf,
        )>();
        let mut found = 0;
        let with_icon = status_icons::enabled();
        for (entity, text, semantic, node, layout, parent) in rows.iter(&world) {
            // Fixed dimensions are the actual card content width, not the
            // glyph width. Empty dynamic text must reserve the same space.
            let (content, icon, no_wrap) = match (text.0.as_str(), semantic) {
                ("TEAMKASSE", _) => (178., 16., true),
                ("PLANET / FREIGELEGT", _) => (228., 16., true),
                (_, Some(HudText::TargetTitle)) => (228., 18., true),
                (_, Some(HudText::ToolPrice)) => (228., 16., false),
                (_, Some(HudText::VehicleEnergy)) => (228., 18., false),
                _ => continue,
            };
            let width = if with_icon {
                content - icon - 7.
            } else {
                content
            };
            assert_eq!(node.width, px(width));
            assert_eq!(node.min_width, px(width));
            assert_eq!(node.max_width, px(width));
            assert_eq!(node.flex_shrink, 0.);
            assert_eq!(
                layout.linebreak,
                if no_wrap {
                    LineBreak::NoWrap
                } else {
                    LineBreak::WordBoundary
                }
            );
            if with_icon {
                let row = world.get::<Node>(parent.parent()).unwrap();
                assert_eq!(row.flex_direction, FlexDirection::Row);
                assert_eq!(row.column_gap, px(7.));
                let children = world.get::<Children>(parent.parent()).unwrap();
                assert_eq!(children.len(), 2);
                let icon_node = children
                    .iter()
                    .find(|child| *child != entity)
                    .and_then(|child| world.get::<Node>(child))
                    .expect("existing status icon sibling");
                assert_eq!(icon_node.width, px(icon));
                assert_eq!(icon_node.min_width, px(icon));
                assert_eq!(icon_node.flex_shrink, 0.);
                // Icon + gap + label fit the original content width exactly.
                assert_eq!(icon + 7. + width, content);
                assert!(width >= 155.);
            }
            found += 1;
        }
        assert_eq!(found, 5, "all original icon rows reserve real text lanes");
    }

    #[test]
    fn cozy_readability_actual_adapted_docks_keep_full_long_values_and_center_space() {
        use bevy::window::WindowResolution;
        let mut world = spawned();
        world.init_resource::<Preferences>();
        let win = world.spawn((Window::default(), PrimaryWindow)).id();
        // Stress the *actual* semantic entities with long Unicode strings;
        // this is a layout-only test, not invented gameplay/scanner data.
        let mut text = world.query::<(&HudText, &mut Text)>();
        let long_de = "Feuerstein und Stahl: Energieversorgungstelemetrie – nächste Kaufmöglichkeit, vollständig lesbar";
        let long_en = "Next equipment: extraordinary long compound label with complete confirmed progress and available funds";
        for (kind, mut t) in text.iter_mut(&mut world) {
            t.0 = if matches!(kind, HudText::Lines | HudText::Scanner) {
                format!("{long_de}\n{long_en}")
            } else {
                long_de.into()
            };
        }
        for (w, h, dpi, scale) in [
            (1280, 720, 1., 1.),
            (1280, 720, 1., 1.3),
            (1280, 720, 1.5, 1.),
            (2560, 1080, 1., 1.3),
            (3440, 1440, 1., 1.3),
        ] {
            world.resource_mut::<Preferences>().ui_scale = scale;
            world.get_mut::<Window>(win).unwrap().resolution =
                WindowResolution::new(w, h).with_scale_factor_override(dpi);
            world.run_system_once(adapt_compact_hud).unwrap();
            let logical_w = w as f32 / dpi / scale;
            let logical_h = h as f32 / dpi / scale;
            let compact = logical_h < 620.;
            let mut query = world.query::<(&HudNode, &Node, Option<&ChildOf>)>();
            let mut seen = (false, false, false);
            for (kind, node, parent) in query.iter(&world) {
                match kind {
                    HudNode::Lines => {
                        let Val::Px(width) = node.width else {
                            panic!("bounded hint width")
                        };
                        assert_eq!(width, hint_width(logical_w));
                        assert!(
                            width <= HINT_MAX_WIDTH
                                && logical_w - width - PANEL_WIDTH - 28. >= 180.
                        );
                        assert_eq!(
                            node.padding,
                            UiRect::new(
                                px(64),
                                px(18),
                                px(if compact { 9. } else { 12. }),
                                px(if compact { 9. } else { 12. })
                            )
                        );
                        seen.0 = true;
                    }
                    HudNode::ToolPanel => {
                        let dock = world.get::<HudDock>(parent.unwrap().parent()).unwrap();
                        assert!(
                            *dock
                                == if compact {
                                    HudDock::LowerRight
                                } else {
                                    HudDock::UpperLeft
                                }
                        );
                        assert_eq!(node.width, px(PANEL_WIDTH));
                        seen.1 = true;
                    }
                    HudNode::Selected => {
                        assert_eq!(node.min_height, px(if compact { 72. } else { 81. }));
                        seen.2 = true;
                    }
                    _ => {}
                }
            }
            assert_eq!(seen, (true, true, true));
            assert!(
                text.iter_mut(&mut world).all(|(kind, t)| {
                    if matches!(kind, HudText::Lines | HudText::Scanner) {
                        t.0 == format!("{long_de}\n{long_en}")
                    } else {
                        t.0 == long_de
                    }
                }),
                "adapting layout must not truncate or edit actual label contents"
            );
            let mut toasts = world.query_filtered::<&Node, With<ToastList>>();
            let toast = toasts.single(&world).unwrap();
            let (inset, top) = toast_bounds(logical_w);
            assert_eq!(toast.left, inset);
            assert_eq!(toast.right, inset);
            assert_eq!(toast.top, top);
        }
    }

    #[test]
    fn e134_cockpit_cozy_actual_docks_move_restore_and_keep_one_hud() {
        use bevy::window::WindowResolution;
        let mut world = spawned();
        world.init_resource::<Preferences>();
        let win = world.spawn((Window::default(), PrimaryWindow)).id();
        let left = world
            .query::<(Entity, &HudDock)>()
            .iter(&world)
            .find_map(|(e, d)| (*d == HudDock::UpperLeft).then_some(e))
            .unwrap();
        let right = world
            .query::<(Entity, &HudDock)>()
            .iter(&world)
            .find_map(|(e, d)| (*d == HudDock::LowerRight).then_some(e))
            .unwrap();
        let target = world
            .query::<(Entity, &HudNode)>()
            .iter(&world)
            .find_map(|(e, n)| matches!(n, HudNode::TargetPanel).then_some(e))
            .unwrap();
        let vehicle = world
            .query::<(Entity, &HudNode)>()
            .iter(&world)
            .find_map(|(e, n)| matches!(n, HudNode::VehiclePanel).then_some(e))
            .unwrap();
        for (w, h, dpi, scale) in [
            (1280, 720, 1., 1.),
            (1280, 720, 1., 1.3),
            (1280, 720, 1.5, 1.3),
            (2560, 720, 1., 1.),
            (2560, 1080, 1., 1.3),
        ] {
            world.resource_mut::<Preferences>().ui_scale = scale;
            world.get_mut::<Window>(win).unwrap().resolution =
                WindowResolution::new(w, h).with_scale_factor_override(dpi);
            let tight = h as f32 / dpi / scale < 455.;
            // Layout-only witness: no invented confirmed sample or vehicle simulation.
            world.insert_resource(CockpitPresentation {
                vehicle: Some(VehicleId(7)),
                sample: None,
            });
            world.run_system_once(adapt_compact_hud).unwrap();
            let dock = world.get::<Node>(right).unwrap();
            assert_eq!((dock.top, dock.bottom), (px(14), auto()));
            assert_eq!(world.get::<ChildOf>(target).unwrap().parent(), left);
            assert_eq!(world.get::<ChildOf>(vehicle).unwrap().parent(), right);
            let mut labels = world.query::<(&HudText, &Node)>();
            for (kind, node) in labels.iter(&world) {
                if matches!(kind, HudText::Area | HudText::Fields | HudText::Bonus) {
                    assert_eq!(
                        node.display,
                        if tight { Display::None } else { Display::Flex }
                    );
                }
            }
            world.insert_resource(CockpitPresentation::default());
            world.run_system_once(adapt_compact_hud).unwrap();
            let dock = world.get::<Node>(right).unwrap();
            assert_eq!((dock.top, dock.bottom), (auto(), px(14)));
            assert_eq!(world.get::<ChildOf>(target).unwrap().parent(), right);
            assert_eq!(world.get::<Children>(right).unwrap()[0], target);
            assert!(
                labels
                    .iter(&world)
                    .filter(|(k, _)| matches!(k, HudText::Area | HudText::Fields | HudText::Bonus))
                    .all(|(_, n)| n.display == Display::Flex)
            );
            assert_eq!(world.query::<&HudText>().iter(&world).count(), 27);
            assert_eq!(world.query::<&HudNode>().iter(&world).count(), 19);
        }
    }

    #[test]
    fn e134_cockpit_real_sample_labels_and_radio_keep_actual_controls_and_supply() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let mut vehicle = Vehicle {
            id: VehicleId(7),
            kind: VehicleKind::Cessna,
            pos: DVec3::Y * 2010.,
            last_pos: DVec3::Y * 2010.,
            forward: DVec3::NEG_Z,
            speed: 18.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: Some(Driver::Player(PlayerId::HOST)),
            intent: DriveIntent::default(),
            energy: 0.,
            working: false,
            flying: true,
        };
        // Genuine production telemetry calculation with an explicit 2000m test floor.
        let plane = CockpitSample::from_vehicle(
            &vehicle,
            &values,
            &RoadGearboxes::default(),
            None,
            Some(2000.),
        )
        .unwrap();
        assert!((plane.speed_km_h - 64.8).abs() < 1e-8);
        assert_eq!(plane.altitude_m, Some(10.));
        assert!(
            cockpit_mode_text(LocalLanguage::De, &vehicle, &plane, &values)
                .contains("HÖHE ÜBER GRUND 10,0 m")
        );
        assert!(
            cockpit_mode_text(LocalLanguage::En, &vehicle, &plane, &values)
                .contains("HEIGHT AGL 10.0 m")
        );
        let mut radio = HudLines::default();
        radio.set("transport","Cessna: vorläufiger Transportbetrieb ohne Verbrauch\nHöhe 10 m, R steigen, F sinken und landen");
        radio.set("other", "unbekannter Hinweis");
        let compact = cockpit_radio(&radio, &plane);
        assert_eq!(compact.0["transport"], "R steigen, F sinken und landen");
        assert_eq!(compact.0["other"], "unbekannter Hinweis");
        assert!(
            visible_lines_context_localized(LocalLanguage::En, &compact, true, false, false)
                .contains("R ascend, F descend and land")
        );
        let no_floor =
            CockpitSample::from_vehicle(&vehicle, &values, &RoadGearboxes::default(), None, None)
                .unwrap();
        assert_eq!(
            cockpit_radio(&radio, &no_floor).0["transport"],
            "R steigen, F sinken und landen"
        );
        assert!(cockpit_mode_text(LocalLanguage::En, &vehicle, &no_floor, &values).contains("HEIGHT AGL —"));
        vehicle.kind = VehicleKind::Raumschiff;
        vehicle.intent.fly = true;
        vehicle.intent.work = true;
        vehicle.flying = false;
        vehicle.energy = vehicle.capacity(&values).max(0.001) * 0.1;
        let ship = CockpitSample::from_vehicle(
            &vehicle,
            &values,
            &RoadGearboxes::default(),
            None,
            Some(2000.),
        )
        .unwrap();
        assert_eq!(ship.flight, FlightMode::FlightRequested);
        assert_eq!(ship.work, WorkMode::FlightInhibited);
        assert!(
            cockpit_mode_text(LocalLanguage::En, &vehicle, &ship, &values)
                .contains("FLIGHT REQUESTED · Thaw inhibited")
        );
        assert_eq!(ship.energy.unwrap().fraction(), 0.1);
        radio = HudLines::default();
        radio.set(
            "raumschiff",
            "Raumschiff: Flugmodus · Akku 10 % · nächster Speicher 34 m",
        );
        assert_eq!(
            cockpit_radio(&radio, &ship).0["raumschiff"],
            "nächster Speicher 34 m"
        );
        radio.set("raumschiff", "Raumschiff: Flugmodus · Akku 10 %");
        assert!(cockpit_radio(&radio, &ship).0.is_empty());
    }

    #[test]
    fn cozy_hud_keeps_world_mode_gates_and_exact_reticle_fallback() {
        let mut world = spawned();
        for mode in [
            InputMode::Play,
            InputMode::Map,
            InputMode::Shop,
            InputMode::Menu,
            InputMode::Loading,
            InputMode::Photo,
        ] {
            world.insert_resource(mode);
            world.run_system_once(hide_world_hud).unwrap();
            world.run_system_once(sync_toast_visibility).unwrap();
            let mut roots = world.query_filtered::<&Visibility, With<WorldHudRoot>>();
            let wanted = if mode == InputMode::Play {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            assert!(roots.iter(&world).all(|v| *v == wanted));
            let mut toast = world.query_filtered::<&Visibility, With<ToastList>>();
            assert_eq!(
                *toast.single(&world).unwrap(),
                if mode == InputMode::Shop {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                }
            );
        }
        world.run_system_once(refresh_skin_backings).unwrap();
        let mut fallback = world.query_filtered::<&Visibility, With<ReticleFallback>>();
        assert_eq!(fallback.iter(&world).count(), 4);
        assert!(fallback.iter(&world).all(|v| *v == Visibility::Inherited));
        let mut art = world.query::<(&HudArt, &mut HudSkin, &mut ImageNode)>();
        let mut images = Assets::<Image>::default();
        let handle = images.add(Image::default());
        for (kind, mut skin, mut image) in art.iter_mut(&mut world) {
            if *kind == HudArt::Reticle {
                skin.requested = true;
                image.image = handle.clone();
            }
        }
        world.insert_resource(images);
        world.run_system_once(refresh_skin_backings).unwrap();
        assert!(fallback.iter(&world).all(|v| *v == Visibility::Hidden));
    }

    #[test]
    fn cozy_toast_still_consumes_once_preserves_repetition_and_fades_its_paper() {
        let mut world = spawned();
        world.init_resource::<Assets<Font>>();
        world.insert_resource(Toasts(vec![
            "Preis bestaetigt".into(),
            "Preis bestaetigt".into(),
        ]));
        world.run_system_once(show_toasts).unwrap();
        assert!(world.resource::<Toasts>().0.is_empty());
        let mut notes = world.query::<(&Note, &Text, &HudArt)>();
        assert_eq!(notes.iter(&world).count(), 1);
        let (note, text, art) = notes.single(&world).unwrap();
        assert_eq!(note.age, 0.);
        assert_eq!(note.life, TOAST_LIFE);
        assert_eq!(text.0, "Preis bestaetigt");
        assert_eq!(*art, HudArt::Notice);
        let mut note_query = world.query::<&mut Note>();
        note_query.single_mut(&mut world).unwrap().age = 3.;
        world
            .resource_mut::<Toasts>()
            .0
            .push("Preis bestaetigt".into());
        world.run_system_once(show_toasts).unwrap();
        assert_eq!(notes.single(&world).unwrap().0.age, 0.);
        assert!(world.resource::<Toasts>().0.is_empty());
        note_query.single_mut(&mut world).unwrap().age = TOAST_LIFE - FADE * 0.5;
        world.run_system_once(refresh_skin_backings).unwrap();
        let mut paper = world.query_filtered::<(&ImageNode, &BackgroundColor), With<Note>>();
        let (image, back) = paper.single(&world).unwrap();
        assert!((image.color.alpha() - 0.5).abs() < 1e-5);
        assert!((back.0.alpha() - 0.5).abs() < 1e-5);
    }

    #[test]
    fn e120_live_toast_changes_text_not_original_identity_or_age() {
        let mut world=spawned();
        world.init_resource::<Assets<Font>>();
        world.insert_resource(Preferences::default());
        let raw="Spielstand gespeichert: C:/eis/slot-A1B2.eis";
        world.insert_resource(Toasts(vec![raw.into()]));
        world.run_system_once(show_toasts).unwrap();
        let toast=world.query_filtered::<Entity,With<RawToast>>().single(&world).unwrap();
        assert_eq!(world.get::<Text>(toast).unwrap().0,raw);
        world.get_mut::<Note>(toast).unwrap().age=2.5;
        world.resource_mut::<Preferences>().language=LocalLanguage::En;
        world.run_system_once(show_toasts).unwrap();
        assert_eq!(world.get::<Text>(toast).unwrap().0,"Save game written: C:/eis/slot-A1B2.eis");
        assert_eq!(world.get::<RawToast>(toast).unwrap().0,raw);
        assert_eq!(world.get::<Note>(toast).unwrap().age,2.5);
        world.resource_mut::<Toasts>().0.push(raw.into());
        world.run_system_once(show_toasts).unwrap();
        assert_eq!(world.get::<Note>(toast).unwrap().age,0.);
        assert_eq!(world.query_filtered::<Entity,With<RawToast>>().iter(&world).count(),1);
        world.resource_mut::<Preferences>().language=LocalLanguage::De;
        world.run_system_once(show_toasts).unwrap();
        assert_eq!(world.get::<Text>(toast).unwrap().0,raw);
    }

    #[test]
    fn compact_notice_bounds_leave_room_between_docks_at_720p_and_ultrawide() {
        for width in [1280., 1280. / 1.3, 1280. / 1.5, 2560., 3440. / 1.3] {
            let (Val::Px(inset), Val::Px(top)) = toast_bounds(width) else {
                panic!("pixel bounds")
            };
            assert_eq!(top, 14.);
            assert!(inset >= PANEL_WIDTH + 22.);
            assert!((165. - 1e-3..=TOAST_WIDTH + 1e-3).contains(&(width - 2. * inset)));
        }
    }
}
