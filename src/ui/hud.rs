//! Spielanzeige: Fortschritt, Konto, Zielfeld, nächstes Werkzeug, Meldungen.
//! Liest nur gemeinsame Zustände und ist daher bei Host und Gast gleich.

use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::Ledger,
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
            .add_systems(RoundSetup, reset)
            .add_systems(OnEnter(GameState::Playing), spawn_hud)
            .add_systems(FixedUpdate, collect.in_set(SimSet::Output))
            .add_systems(Update, adapt_compact_hud.after(refresh_nodes).run_if(in_state(GameState::Playing)))
            .add_systems(
                Update,
                (
                    (advance_banner, refresh_texts, refresh_nodes).chain(),
                    show_toasts,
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

fn reset(mut feed: ResMut<HudFeed>, mut toasts: ResMut<Toasts>) {
    *feed = HudFeed::default();
    toasts.0.clear();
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
            ..default()
        };
        return;
    }
    let now = time.elapsed_secs_f64();
    let earned = ledger.earned - feed.earned.unwrap_or(ledger.earned);
    feed.earned = Some(ledger.earned);
    if let Some(volume)=ice.as_ref().and_then(|i|i.volume()) {
        feed.volume_mode=true;
        let removed=volume.removed_m3();
        let dv=(removed-feed.last_removed_m3.unwrap_or(removed)).max(0.0);
        let completed=ledger.completed.saturating_sub(feed.last_completed.unwrap_or(ledger.completed));
        feed.last_removed_m3=Some(removed);feed.last_completed=Some(ledger.completed);
        if dv>0.0 || earned>0.0 {let bonus=completed_bonus(&ledger,&values,completed);feed.popup_area+=dv;feed.popup_money+=(earned-bonus).max(0.0);if earned>0.0 {feed.recent.push_back((now,earned));}if completed>0{feed.finished.count+=completed;feed.finished.bonus+=bonus;feed.finished.area_money+=(earned-bonus).max(0.0);feed.finished.hex=ledger.last_bonus.map_or(HexId(0),|v|v.0);feed.finished.next_bonus=ledger.next_bonus(&values);}}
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

fn camera_target(
    grid: &PlanetGrid,
    ice: &IceWorld,
    origin: &WorldOrigin,
    camera: &Query<&Transform, With<MainCamera>>,
) -> Option<(HexId, bool)> {
    let camera = camera.single().ok()?;
    let eye = origin.absolute(camera.translation);
    if eye == DVec3::ZERO || !eye.is_finite() {
        return None;
    }
    if let Some(volume) = ice.volume() {
        let dir = super::ice_scanner::direction(grid, volume, eye, camera.forward().as_dvec3());
        return Some(dir.map_or((grid.hex_at(eye),false),|d|(grid.hex_at(d),true)));
    }
    Some(target_hex(
        grid,
        eye,
        camera.forward().as_dvec3().normalize(),
    ))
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

/// Gleiche Toleranz wie beim Kauf, damit Rundungsreste nichts verstecken.
fn affordable(money: f64, price: f64) -> bool {
    money + 1e-9 >= price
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
    (grid, ice, origin): (Res<PlanetGrid>, Res<IceWorld>, Res<WorldOrigin>),
    (players, local): (Res<Players>, Res<LocalPlayer>),
    lines: Res<HudLines>,
    feed: Res<HudFeed>,
    fonts: Res<Assets<Font>>,
    fleet: Res<Fleet>,
    gears: Option<Res<RoadGearboxes>>,
    jetpacks: Option<Res<Jetpacks>>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    camera: Query<&Transform, With<MainCamera>>,
    mut texts: Query<(&HudText, &mut Text)>,
) {
    let ascii = ascii_only(&fonts);
    let target = camera_target(&grid, &ice, &origin, &camera);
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
            HudText::Planet if ice.volume().is_some() => format!("Feldfortschritt {}",percent_text(ice.total_progress(),ice.all_complete(),4)),
            HudText::Planet => format!(
                "{}",
                percent_text(ice.total_progress(), ice.all_complete(), 4)
            ),
            HudText::Area => ice.volume().map_or_else(||format!("Frei {}", area(ice.total_thawed_m2())), |v|format!("Abtrag {} m³",number(v.removed_m3(),3))),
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
            HudText::TargetProgress if ice.volume().is_some()=>target.map_or_else(String::new,|(hex,_)|{let v=ice.volume().unwrap();format!("{} | {} m³ entfernt",percent_text(ice.progress(hex),ice.is_complete(hex),2),number(v.field_removed_m3(hex),3))}),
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
                    plain(values.welt.abschluss_prozent)
                ),
                _ => format!(
                    "Marke: fertig ab {} %",
                    plain(values.welt.abschluss_prozent)
                ),
            },
            HudText::Scanner => {
                use super::ice_scanner as scan;
                if let (Some(v),Some(player),Ok(cam))=(ice.volume(),me,camera.single()) {
                    let lvl=scan::level(&inventory);
                    match scan::direction(&grid,v,origin.absolute(cam.translation),cam.forward().as_dvec3()).and_then(|d|scan::read(&grid,v,d,&player.tool,lvl)){
                        Some(r)=>{
                            let label=r.material.map_or("Freier Boden",|m|m.label());
                            let mut result=format!("SCAN {lvl} | {label}");
                            if let Some(e)=r.efficiency{result.push_str(&format!("\nWirkung: {:.0}%",e*100.));}
                            if let Some(t)=r.tariff{result.push_str(&format!(" | {} / m³",money(t)));}
                            if let Some(d)=r.remaining{result.push_str(&format!("\nResttiefe: {:.2} m",d));}
                            if !r.layers.is_empty(){result.push_str("\nSchichten:");for (m,d) in &r.layers{result.push_str(&format!("\n{} {:.2} m",m.label(),d));}}
                            if lvl>=4 && !r.nearby.is_empty(){let rare=r.nearby.iter().filter(|(m,_)|m.index()>=3).map(|(m,n)|format!("{} {n}/25",m.label())).collect::<Vec<_>>();if !rare.is_empty(){result.push_str(&format!("\nAdern: {}",rare.join(", ")));}}
                            if lvl>=5{result.push_str("\nM / V: Vorkommen");} result
                        },None=>format!("SCAN {lvl} | Kein Ziel"),
                    }
                }else{String::new()}
            }
            HudText::ToolTitle => tool.as_ref().map_or_else(String::new, |(key, _)| {
                format!("Als Nächstes: {}", catalog::display_name(key))
            }),
            HudText::ToolPrice => tool.as_ref().map_or_else(String::new, |(_, price)| {
                if affordable(ledger.money, *price) {
                    format!("Preis {} · kaufbar im Shop (B)", money(*price))
                } else {
                    format!("{} von {}", money(ledger.money), money(*price))
                }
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
                let height = (p.pose.pos.length() - grid.radius()).max(0.);
                let floor = base
                    .as_ref()
                    .map_or(0., |b| b.support_floor(up, up, height));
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
    (grid, ice, origin): (Res<PlanetGrid>, Res<IceWorld>, Res<WorldOrigin>),
    (players, local): (Res<Players>, Res<LocalPlayer>),
    lines: Res<HudLines>,
    feed: Res<HudFeed>,
    mode: Res<InputMode>,
    fleet: Res<Fleet>,
    gears: Option<Res<RoadGearboxes>>,
    jetpacks: Option<Res<Jetpacks>>,
    camera: Query<&Transform, With<MainCamera>>,
    mut nodes: Query<(&HudNode, &mut Node)>,
) {
    let target = camera_target(&grid, &ice, &origin, &camera);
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
                let mark = values.welt.abschluss_prozent / 100.0 * BAR_WIDTH as f64;
                left = px(mark.ceil() as f32);
            }
            HudNode::ToolPanel => {
                visible =
                    tool.is_some() && players.get(local.0).is_some_and(|p| p.vehicle.is_none())
            }
            HudNode::ToolFill => {
                width = filled(tool.as_ref().map_or(0.0, |(_, price)| {
                    if affordable(ledger.money, *price) {
                        1.0
                    } else {
                        ledger.money / price
                    }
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
    if *since_last < POPUP_GAP || (feed.popup_area < POPUP_AREA_M2 && *waited < POPUP_WAIT) {
        return;
    }
    *since_last = 0.0;
    *waited = 0.0;
    let q=std::mem::take(&mut feed.popup_area); let mut text=if feed.volume_mode{format!("+{} m³",number(q,3))}else{format!("+{}",area(q))};
    let earned = std::mem::take(&mut feed.popup_money);
    if earned >= 0.01 - 1e-6 {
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
    mut notes: Query<(
        Entity,
        &mut Note,
        &mut Node,
        &mut TextColor,
        Option<&mut TextShadow>,
        Option<&mut BackgroundColor>,
    )>,
) {
    for (entity, mut note, mut node, mut color, shadow, background) in &mut notes {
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
        return number(value, 4);
    }
    if value >= 100_000.0 {
        number((value + 1e-6).floor(), 0)
    } else {
        number((value.max(0.0) * 100.0 + 1e-6).floor() / 100.0, 2)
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
