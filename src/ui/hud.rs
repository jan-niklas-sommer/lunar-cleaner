//! Spielanzeige: Fortschritt, Konto, Zielfeld, nächstes Werkzeug, Meldungen.
//! Liest nur gemeinsame Zustände und ist daher bei Host und Gast gleich.

use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::{BuyError, Ledger},
    input::{HudLines, InputMode, Toasts},
    menu::{
        illustration::{IndustrialIcon, icon_node},
        shop::equipment_key,
        theme::{self, TypeRole},
    },
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, RoundSetup, SimSet, TickThaw, types::*},
    shop::Inventory,
    vehicles::{
        fleet::Fleet,
        gearbox::{RoadGearboxes, RoadTelemetry},
    },
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    math::DVec3,
    prelude::*,
    text::{DEFAULT_FONT_DATA, Font},
    window::PrimaryWindow,
};
use std::collections::VecDeque;
use super::status_icons::{self, StatusIcon};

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

const PANEL_WIDTH: f32 = 290.0;
const BAR_WIDTH: f32 = 266.0;
const PANEL: Color = Color::srgba(0.022, 0.051, 0.075, 0.86);
const BAR_BACK: Color = Color::srgba(1.0, 1.0, 1.0, 0.16);
const TEXT: Color = Color::srgb(0.95, 0.97, 1.0);
const DIM: Color = Color::srgb(0.72, 0.78, 0.88);
const GOLD: Color = theme::WARM;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudFeed>()
            .init_resource::<ScannerFrame>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnEnter(GameState::Playing), spawn_hud)
            .add_systems(FixedUpdate, collect.in_set(SimSet::Output))
            .add_systems(Update, adapt_compact_hud.after(refresh_nodes).run_if(in_state(GameState::Playing)))
            .add_systems(
                Update,
                (
                    (advance_banner, refresh_target, refresh_texts, refresh_nodes).chain(),
                    show_toasts,
                    sync_toast_visibility,
                    show_popups,
                    fade_notes,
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

fn reset(mut feed: ResMut<HudFeed>, mut toasts: ResMut<Toasts>, mut scan: ResMut<ScannerFrame>) {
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
            24.,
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
                *icon = IndustrialIcon::new("equipment", k, 24.);
            }
            badge.current = key.map(str::to_owned);
        }
    }
}

#[derive(Component)]
struct WorldHudRoot;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum HudDock { UpperLeft, LowerRight }
#[derive(Component)]
struct ToastList;

/// Review-only read: wait for actual notification queue and visible toast
/// entities to expire, never hide/remove a player's UI for a screenshot.
pub(crate) fn review_toasts_clear(world:&mut World)->bool {
    if world.get_resource::<Toasts>().is_some_and(|t|!t.0.is_empty()){return false;}
    let mut query=world.query_filtered::<Option<&Children>,With<ToastList>>();
    query.iter(world).all(|c|c.is_none_or(|children|children.is_empty()))
}

/// Verblassender Text, wahlweise aufsteigend.
#[derive(Component)]
struct Note {
    age: f32,
    life: f32,
    rise: f32,
}

fn label(kind: HudText, size: f32, color: Color) -> impl Bundle {
    (
        kind,
        if size >= 24. {
            TypeRole::Heading
        } else if matches!(
            kind,
            HudText::Road
                | HudText::Load
                | HudText::JetReserve
                | HudText::JetHeight
                | HudText::VehicleEnergy
        ) {
            TypeRole::Metric
        } else {
            TypeRole::Body
        },
        Text::default(),
        TextFont::from_font_size(size),
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn panel() -> impl Bundle {
    (
        Node {
            width: px(PANEL_WIDTH),
            padding: UiRect::axes(px(12), px(8)),
            flex_direction: FlexDirection::Column,
            row_gap: px(3),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        BackgroundColor(PANEL),
        Pickable::IGNORE,
    )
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

fn bar(parent: &mut ChildSpawnerCommands, fill: HudNode, color: Color, mark: Option<HudNode>) {
    parent
        .spawn((
            Node {
                width: px(BAR_WIDTH),
                height: px(12),
                margin: UiRect::vertical(px(4)),
                ..default()
            },
            BackgroundColor(BAR_BACK),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            bar.spawn((
                fill,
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
                        top: px(-3),
                        width: px(2),
                        height: px(18),
                        ..default()
                    },
                    BackgroundColor(GOLD),
                    Pickable::IGNORE,
                ));
            }
        });
}

fn spawn_hud(mut commands: Commands) {
    // Unter Shop, Karte und Menü, aber über der Welt
    let below_menus = GlobalZIndex(-1);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(14),
                top: px(14),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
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
            column.spawn((panel(), HudNode::StatsPanel)).with_children(|p| {
                status_icons::heading(p, StatusIcon::Money, "TEAMGELD", TypeRole::Overline);
                p.spawn(label(HudText::Money, 25.0, GOLD));
                p.spawn(label(HudText::Recent, 14.0, DIM));
                p.spawn((
                    label(HudText::IncomeBreakdown, 12.0, DIM),
                    HudNode::VolumeIncome,
                ));
                status_icons::heading(p, StatusIcon::Statistics, "PLANET · FREIGELEGT", TypeRole::Overline);
                p.spawn(label(HudText::Planet, 18.0, TEXT));
                bar(p, HudNode::PlanetFill, palette::ACCENT_TEAL, None);
                p.spawn(label(HudText::Area, 16.0, TEXT));
                p.spawn(label(HudText::Fields, 16.0, TEXT));
                p.spawn(label(HudText::Bonus, 16.0, TEXT));
            });
            column
                .spawn((panel(), HudNode::TargetPanel))
                .with_children(|p| {
                    status_icons::label_row(p, StatusIcon::Map, 18., label(HudText::TargetTitle, 16.0, TEXT));
                    bar(
                        p,
                        HudNode::TargetFill,
                        palette::ACCENT_TEAL,
                        Some(HudNode::TargetMark),
                    );
                    p.spawn(label(HudText::TargetProgress, 14.0, TEXT));
                    p.spawn(label(HudText::TargetHint, 14.0, DIM));
                    p.spawn(label(HudText::Scanner, 14.0, palette::ACCENT_TEAL));
                });
            column
                .spawn((panel(), HudNode::ToolPanel))
                .with_children(|p| {
                    p.spawn(label(HudText::ToolTitle, 16.0, TEXT));
                    bar(p, HudNode::ToolFill, GOLD, None);
                    status_icons::label_row(p, StatusIcon::Shop, 18., label(HudText::ToolPrice, 14.0, DIM));
                });
        });

    commands
        .spawn((
            HudNode::Lines,
            Node {
                position_type: PositionType::Absolute,
                left: px(14),
                bottom: px(14),
                max_width: percent(32),
                padding: UiRect::axes(px(12), px(8)),
                border_radius: BorderRadius::all(px(7)),
                ..default()
            },
            BackgroundColor(PANEL),
            below_menus,
            WorldHudRoot,
            Visibility::Inherited,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_child(label(HudText::Lines, 16.0, TEXT));

    commands
        .spawn((
            centered(auto(), px(14)),
            below_menus,
            WorldHudRoot,
            Visibility::Inherited,
        ))
        .with_children(|row| {
            row.spawn((
                HudNode::Selected,
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(8.),
                    padding: UiRect::axes(px(14), px(7)),
                    border_radius: BorderRadius::all(px(7)),
                    ..default()
                },
                BackgroundColor(PANEL),
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                row.spawn(badge(false));
                row.spawn(label(HudText::Selected, 16.0, TEXT));
            });
        });

    // Compact contextual instrument cluster stays at the lower right, away
    // from the working edge, hands and reticle.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(14),
                bottom: px(14),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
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
                .spawn((panel(), HudNode::VehiclePanel))
                .with_children(|p| {
                    theme::label(p, "FAHRT / TELEMETRIE", TypeRole::Overline);
                    p.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: px(8.),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn(badge(true));
                        row.spawn(label(HudText::VehicleName, 18., TEXT));
                    });
                    p.spawn(label(HudText::Speed, 38., TEXT));
                    p.spawn((
                        HudNode::RoadPanel,
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(2),
                            ..default()
                        },
                    ))
                    .with_children(|road| {
                        road.spawn(label(HudText::Road, 17., GOLD));
                        bar(road, HudNode::RoadFill, GOLD, None);
                        road.spawn(label(HudText::Load, 14., DIM));
                    });
                    p.spawn((
                        HudNode::EnergyPanel,
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(2),
                            ..default()
                        },
                    ))
                    .with_children(|energy| {
                        status_icons::energy_row(energy, label(HudText::VehicleEnergy, 16., TEXT));
                        bar(energy, HudNode::EnergyFill, palette::ACCENT_TEAL, None);
                    });
                    p.spawn(label(HudText::VehicleMode, 15., DIM));
                });
            column
                .spawn((panel(), HudNode::JetPanel))
                .with_children(|p| {
                    theme::label(p, "JETPACK / FLUG", TypeRole::Overline);
                    p.spawn(label(HudText::JetReserve, 21., GOLD));
                    bar(p, HudNode::JetFill, GOLD, None);
                    p.spawn(label(HudText::JetHeight, 16., TEXT));
                    p.spawn(label(HudText::JetMode, 14., DIM));
                });
        });
    // Meldungen bleiben auch über Karte und Shop sichtbar.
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
                    padding: UiRect::axes(px(28), px(10)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(PANEL),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn(label(HudText::BannerTitle, 30.0, palette::ACCENT_TEAL));
                p.spawn(label(HudText::BannerCredit, 16.0, GOLD));
                p.spawn(label(HudText::BannerNext, 16.0, TEXT));
            });
        });

    // Fadenkreuz: dunkler Rand, damit es auf Eis sichtbar bleibt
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
            for (width, height, color) in [
                (18.0, 4.0, Color::BLACK),
                (4.0, 18.0, Color::BLACK),
                (16.0, 2.0, Color::WHITE),
                (2.0, 16.0, Color::WHITE),
            ] {
                cross.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(-width / 2.0),
                        top: px(-height / 2.0),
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
            let output = frame.cache.update(
                time.elapsed_secs_f64(),
                epoch.as_ref().map_or(0, |e| e.0),
                &grid,
                volume,
                eye,
                look,
                source,
                level,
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
    let Some(r) = &output.reading else {
        return format!(
            "SCAN {lvl} | {}",
            if output.pending {
                "Zielsuche"
            } else {
                "Kein Ziel"
            }
        );
    };
    let label = r.material.map_or("Freier Boden", |m| m.label());
    let mut result = format!("SCAN {lvl} | {label}");
    if let Some(e) = r.efficiency {
        if e == 0.0 {
            result.push_str("\nUnwirksam – Werkzeug wechseln");
        } else {
            let decimals = usize::from(e < 0.10);
            result.push_str(&format!("\nWirkung: {} %", number(e * 100.0, decimals)));
        }
    }
    if let Some(t) = r.tariff {
        result.push_str(&format!(" | {} / m³", money(t)));
    }
    // Defense in depth: no formerly permitted deep text can be printed
    // after a recovery snapshot temporarily reduces the unlocked level.
    if lvl >= 2 {
        if let Some(d) = r.remaining {
            result.push_str(&format!("\nResttiefe: {}", depth_amount(d)));
        }
    }
    if lvl >= 3 && !r.layers.is_empty() {
        result.push_str("\nSchichten:");
        for (m, d) in &r.layers {
            result.push_str(&format!("\n{} {}", m.label(), depth_amount(*d)));
        }
    }
    if lvl >= 4 && r.nearby_samples > 0 {
        let rare = r
            .nearby
            .iter()
            .filter(|(m, _)| m.index() >= 3)
            .map(|(m, n)| format!("{} {n}/{}", m.label(), r.nearby_samples))
            .collect::<Vec<_>>();
        if !rare.is_empty() {
            result.push_str(&format!("\nAdern: {}", rare.join(", ")));
        }
    }
    if lvl >= 5 {
        result.push_str("\nM / V: Vorkommen");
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
    match ledger.affordability(price) {
        Ok(()) => format!("Preis {} · kaufbar im Shop (B)", money(price)),
        Err(BuyError::InvalidPrice) => "Ungültiger Preis".into(),
        Err(BuyError::NotEnoughMoney) if !ledger.money.is_finite() || ledger.money < 0.0 => {
            "Ungültiger Kontostand".into()
        }
        Err(_) => format!("{} von {}", money(ledger.money), money(price)),
    }
}

/// Valid free offers are affordable even with zero balance; invalid values
/// always produce an empty, finite bar (no division by zero or NaN).
fn tool_fill_fraction(ledger: &Ledger, price: f64) -> f64 {
    match ledger.affordability(price) {
        Ok(()) => 1.0,
        Err(BuyError::NotEnoughMoney)
            if price.is_finite() && price > 0.0 && ledger.money.is_finite() && ledger.money >= 0.0 =>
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
    mut texts: Query<(&HudText, &mut Text)>,
) {
    let ascii = ascii_only(&fonts);
    let target = scanner.target;
    let tool = next_tool(&values, &inventory);
    let me = players.get(local.0);
    let vehicle = me.and_then(|p| p.vehicle).and_then(|id| fleet.all.get(&id));
    let road = vehicle.and_then(|v| gears.as_ref().and_then(|g| g.get(v.id)));
    let pack = me
        .filter(|p| p.vehicle.is_none())
        .and_then(|p| jetpacks.as_ref().and_then(|j| j.state(p.id)));
    let banner = feed.banner.as_ref().map(|b| b.content).unwrap_or_default();
    for (kind, mut text) in &mut texts {
        let new = match kind {
            HudText::Money => money(ledger.money),
            HudText::Recent => {
                format!("+{} in den letzten 10 s", money(feed.recent_sum))
            }
            HudText::IncomeBreakdown => ice.volume().map_or_else(String::new, |v| {
                let (direct, auto, bonus) = v.accounting.income_totals();
                format!(
                    "Direkt {} | Automatikrest {}\nBonus {}",
                    money(direct),
                    money(auto),
                    money(bonus)
                )
            }),
            HudText::Planet if ice.volume().is_some() => format!(
                "Feldfortschritt {}",
                percent_text(ice.total_progress(), ice.all_complete(), 4)
            ),
            HudText::Planet => format!(
                "{}",
                percent_text(ice.total_progress(), ice.all_complete(), 4)
            ),
            HudText::Area => ice.volume().map_or_else(
                || format!("Frei {}", area(ice.total_thawed_m2())),
                |v| format!("Abtrag {}", volume_amount(v.removed_m3())),
            ),
            HudText::Fields => format!(
                "Felder fertig {} / {}",
                number(ice.completed_count() as f64, 0),
                number(grid.len() as f64, 0)
            ),
            HudText::Bonus => format!("Nächster Bonus {}", money(ledger.next_bonus(&values))),
            HudText::TargetTitle => match target {
                Some((hex, true)) => format!("Zielfeld {}", hex.0),
                Some((hex, false)) => format!("Feld unter dir {}", hex.0),
                None => "Kein Zielfeld".into(),
            },
            HudText::TargetProgress if ice.volume().is_some() => {
                target.map_or_else(String::new, |(hex, _)| {
                    let v = ice.volume().unwrap();
                    format!(
                        "{} | {} entfernt",
                        percent_text(ice.progress(hex), ice.is_complete(hex), 2),
                        volume_amount(v.field_removed_m3(hex))
                    )
                })
            }
            HudText::TargetProgress => target.map_or_else(String::new, |(hex, _)| {
                format!(
                    "{} · {} von {}",
                    percent_text(ice.progress(hex), ice.is_complete(hex), 2),
                    area(ice.thawed_m2(hex)),
                    area(grid.area_m2(hex))
                )
            }),
            HudText::TargetHint => match target {
                Some((hex, _)) if ice.is_complete(hex) => "FERTIG – Bonus ausgezahlt".into(),
                Some((hex, _)) if ice.progress(hex) > 0.88 => format!(
                    "FAST FERTIG · Marke bei {} %",
                    plain(finish_percent(&ice, &values))
                ),
                _ => format!(
                    "Marke: fertig ab {} %",
                    plain(finish_percent(&ice, &values))
                ),
            },
            HudText::Scanner => {
                if ice.volume().is_some() && scanner.level > 0 {
                    scan_text(scanner.level, &scanner.output)
                } else {
                    String::new()
                }
            }
            HudText::ToolTitle => tool.as_ref().map_or_else(String::new, |(key, _)| {
                format!("Als Nächstes: {}", catalog::display_name(key))
            }),
            HudText::ToolPrice => tool.as_ref().map_or_else(String::new, |(_, price)| {
                tool_price_text(&ledger, *price)
            }),
            HudText::Lines => visible_lines_context(&lines, vehicle.is_some(), pack.is_some()),
            HudText::Selected => selected_tool(&players, local.0, &inventory, &fleet, &values),
            HudText::VehicleName => {
                vehicle.map_or_else(String::new, |v| catalog::display_name(v.kind.key()).into())
            }
            HudText::Speed => vehicle.map_or_else(String::new, |v| {
                format!("{:03.0} km/h", v.speed.abs() * 3.6)
            }),
            HudText::Road => road.map_or_else(String::new, road_text),
            HudText::Load => road.map_or_else(String::new, |r| {
                format!(
                    "LAST {:02.0}% · {:03.0} km/h",
                    r.load * 100.,
                    r.speed_m_s.abs() * 3.6
                )
            }),
            HudText::VehicleEnergy => vehicle.map_or_else(String::new, |v| {
                let cap = v.capacity(&values);
                format!(
                    "{} {:3.0}% · {} / {}",
                    if v.settings(&values).akku_kwh.is_some() {
                        "AKKU"
                    } else {
                        "TANK"
                    },
                    if cap > 0. { v.energy / cap * 100. } else { 0. },
                    number(v.energy, 1),
                    number(cap, 1)
                )
            }),
            HudText::VehicleMode => vehicle.map_or_else(String::new, |v| {
                format!(
                    "{} · {}",
                    if v.flying {
                        "FLUG"
                    } else if v.working {
                        "AUFTAUEN"
                    } else {
                        "BODEN"
                    },
                    if v.width_m(&values) > 0. {
                        format!(
                            "Spur {:.1} m{}",
                            v.width_m(&values),
                            if v.working { "" } else { " / AUS" }
                        )
                    } else {
                        "Transport".into()
                    }
                )
            }),
            HudText::JetReserve => pack.map_or_else(String::new, |p| {
                format!("{:.1} / {:.1} s", p.reserve_s, values.jetpack.reserve_s)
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
                format!(
                    "HÖHE {:.1} m · VERT {:+.1} m/s",
                    (height - floor).max(0.),
                    p.motion.vertical_m_s
                )
            }),
            HudText::JetMode => match (me, pack) {
                (Some(p), Some(j)) if p.motion.grounded => {
                    if j.reserve_s < values.jetpack.reserve_s - 0.01 {
                        "Reserve lädt am Boden".into()
                    } else {
                        "Leertaste halten nach dem Sprung".into()
                    }
                }
                (Some(_), Some(j)) if j.thrust > 0.0 => "SCHUB AKTIV".into(),
                (Some(p), Some(j)) if j.reserve_s <= 0.01 => format!(
                    "RESERVE LEER · Landung vorbereiten ({:+.1} m/s)",
                    p.motion.vertical_m_s
                ),
                (Some(_), Some(_)) => "Schub aus · Landung vorbereiten".into(),
                _ => String::new(),
            },
            HudText::BannerTitle => match banner.count {
                0 => continue,
                1 => format!("Feld {} fertig!", banner.hex.0),
                count => format!("{count} Felder fertig!"),
            },
            HudText::BannerCredit => format!(
                "Gutschrift +{} (Bonus {} + Abtrag {})",
                money(banner.bonus + banner.area_money),
                money(banner.bonus),
                money(banner.area_money)
            ),
            HudText::BannerNext => {
                format!(
                    "Neuer Bonus fürs nächste Feld: {}",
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
    mut nodes: Query<(&HudNode, &mut Node)>,
) {
    let target = scanner.target;
    let tool = next_tool(&values, &inventory);
    let me = players.get(local.0);
    let vehicle = me.and_then(|p| p.vehicle).and_then(|id| fleet.all.get(&id));
    let road = vehicle.and_then(|v| gears.as_ref().and_then(|g| g.get(v.id)));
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
            HudNode::StatsPanel => {},
            HudNode::VolumeIncome => visible = ice.volume().is_some(),
            HudNode::PlanetFill => width = filled(ice.total_progress()),
            HudNode::TargetPanel => visible = vehicle.is_none_or(|v| !v.flying),
            HudNode::VehiclePanel => visible = vehicle.is_some() && *mode == InputMode::Play,
            HudNode::RoadPanel => visible = road.is_some(),
            HudNode::RoadFill => {
                width = filled(
                    road.and_then(|r| {
                        vehicle.and_then(|v| {
                            values
                                .strassenantrieb
                                .get(v.kind.key())
                                .map(|s| r.rpm as f64 / s.max_rpm)
                        })
                    })
                    .unwrap_or(0.),
                )
            }
            HudNode::EnergyPanel => visible = vehicle.is_some_and(|v| v.capacity(&values) > 0.),
            HudNode::EnergyFill => {
                width = filled(vehicle.map_or(0., |v| v.energy / v.capacity(&values).max(0.001)))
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
                visible =
                    tool.is_some() && players.get(local.0).is_some_and(|p| p.vehicle.is_none())
            }
            HudNode::ToolFill => {
                width = filled(tool.as_ref().map_or(0.0, |(_, price)| {
                    tool_fill_fraction(&ledger, *price)
                }));
            }
            HudNode::Lines => {
                visible =
                    !visible_lines_context(&lines, vehicle.is_some(), pack.is_some()).is_empty()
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

/// At 720p with 150% desktop DPI the old tool panel sat on top of the
/// instruction block. Reparent it into the lower-right contextual dock only
/// on short logical viewports. The existing text/icon children and panel
/// identity stay unchanged; restoring a tall view restores the original dock.
fn adapt_compact_hud(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    prefs: Res<Preferences>,
    docks: Query<(Entity, &HudDock)>,
    mut nodes: Query<(Entity, &HudNode, &mut Node, Option<&ChildOf>)>,
) {
    let (width, height) = (window.width()/prefs.ui_scale, window.height()/prefs.ui_scale);
    let compact = height < 620.;
    let wanted = if compact { HudDock::LowerRight } else { HudDock::UpperLeft };
    let Some(dock) = docks.iter().find_map(|(id, kind)| (*kind == wanted).then_some(id)) else { return; };
    for (entity, kind, mut node, parent) in &mut nodes {
        match kind {
            HudNode::ToolPanel if parent.is_some_and(|p| p.parent() != dock) => {
                commands.entity(entity).insert(ChildOf(dock));
            }
            HudNode::StatsPanel | HudNode::TargetPanel => {
                let padding = UiRect::axes(px(12.), px(if compact {5.} else {8.}));
                let row_gap=px(if compact {2.} else {3.});
                if node.padding != padding { node.padding = padding; }
                if node.row_gap != row_gap { node.row_gap = row_gap; }
            }
            // Make the selected tool's centrally anchored chip wrap before it
            // can run underneath either side's instruments at narrow 720p.
            HudNode::Selected => {
                let want = if compact && width >= 780. { px((width - 2.*(PANEL_WIDTH+22.)).max(140.)) } else { Val::Auto };
                if node.max_width != want { node.max_width = want; }
            }
            _ => {}
        }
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
fn road_text(r: &RoadTelemetry) -> String {
    let gear = |g: i8| match g {
        -1 => "R".into(),
        0 => "N".into(),
        n => n.to_string(),
    };
    if r.shift_remaining_s > 0. {
        format!(
            "GANG {} › {}  ·  {:04.0} rpm",
            gear(r.gear),
            gear(r.target_gear),
            r.rpm
        )
    } else {
        format!("GANG {}  ·  {:04.0} rpm", gear(r.gear), r.rpm)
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
    if let Some(vehicle) = players
        .get(id)
        .and_then(|p| p.vehicle)
        .and_then(|id| fleet.all.get(&id))
    {
        let cap = vehicle.capacity(values);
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
                    "LEER"
                } else if vehicle.energy / cap < 0.2 {
                    "RESERVE"
                } else {
                    "VERSORGT"
                }
            )
        } else {
            "kein Tank erforderlich".into()
        };
        return format!(
            "{} · {} · {} · {:.1} m Spur",
            catalog::display_name(vehicle.kind.key()),
            if vehicle.flying {
                "FLUG"
            } else if vehicle.working {
                "AUFTAUEN"
            } else {
                "BODEN · GERÄT AUS"
            },
            energy,
            vehicle.width_m(values)
        );
    }
    match players.get(id) {
        Some(player) if player.vehicle.is_none() && !player.tool.is_empty() => {
            let name = catalog::display_name(&player.tool);
            if inventory.tools.contains(&player.tool) {
                format!("Werkzeug: {name}")
            } else {
                format!("Nicht gekauft: {name}")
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
    fonts: Res<Assets<Font>>,
    list: Single<(Entity, Option<&Children>), With<ToastList>>,
    mut notes: Query<(&mut Note, &Text)>,
) {
    if toasts.0.is_empty() {
        return;
    }
    let ascii = ascii_only(&fonts);
    let (list, children) = list.into_inner();
    let mut shown: VecDeque<Entity> = children.into_iter().flatten().copied().collect();
    let mut fresh: Vec<String> = Vec::new();
    for message in std::mem::take(&mut toasts.0) {
        let message = printable(message, ascii);
        // Wiederholungen verlängern die sichtbare Meldung.
        let repeated = shown.iter().any(|&entity| {
            notes.get_mut(entity).is_ok_and(|(mut note, text)| {
                let same = text.0 == message;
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
                Text::new(message),
                TextFont::from_font_size(17.0),
                TextColor(TEXT),
                TextLayout::justify(Justify::Center),
                BackgroundColor(PANEL),
                Node {
                    max_width: percent(42),
                    padding: UiRect::axes(px(14), px(5)),
                    border_radius: BorderRadius::all(px(7)),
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
    let q = std::mem::take(&mut feed.popup_area);
    let mut text = if feed.volume_mode {
        format!("+{}", volume_amount(q))
    } else {
        format!("+{}", area(q))
    };
    let earned = std::mem::take(&mut feed.popup_money);
    if earned >= if feed.volume_mode { 1e-9 } else { 0.01 - 1e-6 } {
        text += &format!("  +{} Geld", money(earned));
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
        Option<&mut BackgroundColor>,
    )>,
) {
    for (entity, parent, mut note, mut node, mut color, shadow, background) in &mut notes {
        if *mode == InputMode::Shop
            && parent.is_some_and(|p| toast_lists.contains(p.parent()))
        {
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
        if let Some(mut background) = background {
            background.0.set_alpha(PANEL.alpha() * alpha);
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
