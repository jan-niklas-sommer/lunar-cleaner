//! E124 production fieldbook page. Rendered inside the existing Lunex book
//! shell; no modal/input mode, simulation, independent ledger or network.
use crate::{
    automation::robots::Robots,
    input::InputMode,
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{ResponsiveGroup, UiSignal, UiSignals, WidgetKey},
    },
    planet::{grid::PlanetGrid, ice::IceWorld},
    preferences::{LocalLanguage, Preferences},
    session::{GameState, Players, Role, SimSet, SnapshotEpoch, TICK_HZ, types::*},
    stats::production::{ActorStats, Amounts, HistorySpan, ProductionStats, Unit},
    vehicles::fleet::{Driver, Fleet, Vehicle, VehicleKind},
};
use bevy::{
    ecs::{hierarchy::ChildSpawnerCommands, world::CommandQueue},
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use std::collections::{BTreeMap, VecDeque};

const HZ: u64 = TICK_HZ as u64;
const RATE_SECONDS: usize = 30;
const MARK_LIMIT: usize = 64;
const MACHINE_ROWS: usize = 8;
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const SECONDARY: Color = Color::srgb_u8(54, 85, 81);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(131, 57, 38);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Team,
    Player(PlayerId),
}
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionSelection(pub Scope);
#[derive(Component, Clone, Copy)]
pub(super) struct Select(pub Scope);
fn select(
    event: On<Activate>,
    buttons: Query<&Select, Without<bevy::ui::InteractionDisabled>>,
    mode: Option<Res<InputMode>>,
    game: Option<Res<State<GameState>>>,
    mut selected: ResMut<ProductionSelection>,
    mut signals: ResMut<UiSignals>,
) {
    if mode.as_deref() != Some(&InputMode::Menu)
        || game.as_ref().is_none_or(|g| *g.get() != GameState::Playing)
    {
        return;
    }
    let Ok(button) = buttons.get(event.entity) else {
        return;
    };
    if selected.0 != button.0 {
        selected.0 = button.0;
        signals.emit(UiSignal::Activate);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkerKind {
    Tool,
    Expansion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Marker {
    tick: u64,
    kind: MarkerKind,
}
/// View-level bounded annotations from actual host equipment state changes.
/// Not a second simulation observer, no income or volume bookkeeping here.
#[derive(Resource, Default)]
pub struct ProductionMarkers {
    epoch: Option<u64>,
    tick: u64,
    tools: BTreeMap<PlayerId, String>,
    owned: Option<(usize, usize)>,
    stages: BTreeMap<VehicleId, (u8, u8)>,
    recent: VecDeque<Marker>,
}
fn observe_markers(
    role: Res<Role>,
    epoch: Res<SnapshotEpoch>,
    stats: Option<Res<ProductionStats>>,
    players: Option<Res<Players>>,
    fleet: Option<Res<Fleet>>,
    robots: Option<Res<Robots>>,
    mut marks: ResMut<ProductionMarkers>,
) {
    if *role == Role::Guest {
        return;
    }
    let Some(s) = stats else {
        return;
    };
    if marks.epoch != Some(epoch.0) || marks.tick > s.elapsed_ticks {
        *marks = ProductionMarkers {
            epoch: Some(epoch.0),
            ..default()
        };
    }
    if s.observed_epoch() != Some(epoch.0) {
        return;
    }
    if marks.tick == s.elapsed_ticks {
        return;
    }
    marks.tick = s.elapsed_ticks;
    let tick = s.elapsed_ticks.saturating_sub(1);
    let mut tool_changed = false;
    if let Some(players) = players.as_deref() {
        for p in players.0.iter().filter(|p| p.connected) {
            if let Some(old) = marks.tools.get_mut(&p.id) {
                if *old != p.tool {
                    old.clone_from(&p.tool);
                    tool_changed = true;
                }
            } else {
                marks.tools.insert(p.id, p.tool.clone());
            }
        }
        marks
            .tools
            .retain(|id, _| players.get(*id).is_some_and(|p| p.connected));
    }
    let counts = (
        fleet.as_ref().map_or(0, |f| f.all.len()),
        robots.as_ref().map_or(0, |r| r.all.len()),
    );
    let mut expansion = marks
        .owned
        .is_some_and(|old| counts.0 > old.0 || counts.1 > old.1);
    marks.owned = Some(counts);
    // Inspect only the bounded tracked vehicle set. This view annotation
    // must not introduce a full fleet-wide per-tick copy after E230.
    for cause in s.actors.keys() {
        if let Cause::Vehicle(id) = *cause
            && let Some(v) = fleet.as_ref().and_then(|f| f.all.get(&id))
        {
            let stages = (v.breite_stufe, v.tempo_stufe);
            if let Some(old) = marks.stages.insert(id, stages) {
                expansion |= stages.0 > old.0 || stages.1 > old.1;
            }
        }
    }
    if let Some(f) = fleet.as_ref() {
        marks.stages.retain(|id, _| f.all.contains_key(id));
    }
    for (yes, kind) in [
        (tool_changed, MarkerKind::Tool),
        (expansion, MarkerKind::Expansion),
    ] {
        if yes {
            marks.recent.push_back(Marker { tick, kind });
            if marks.recent.len() > MARK_LIMIT {
                marks.recent.pop_front();
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    Learning { seconds: usize },
    Idle,
    Unstable,
    Stable(f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eta {
    UnknownRemaining,
    Waiting,
    Stopped,
    Unstable,
    Complete,
    Estimate { seconds: f64 },
}
/// Last six five-second bins, avoiding quantized per-tick and per-cell spikes.
/// Never use a single burst/completion bonus or a guess from area percentages.
fn stable_rate(history: &VecDeque<HistorySpan>) -> Rate {
    let samples: Vec<_> = history.iter().rev().take(RATE_SECONDS).rev().collect();
    if samples.len() < RATE_SECONDS {
        return Rate::Learning {
            seconds: samples.len(),
        };
    }
    if samples.iter().any(|s| s.to_tick != s.from_tick + HZ)
        || samples.windows(2).any(|p| p[0].to_tick != p[1].from_tick)
    {
        return Rate::Unstable;
    }
    let mut windows = [0.; 6];
    for (i, chunk) in samples.chunks_exact(5).enumerate() {
        windows[i] = chunk.iter().map(|s| s.amounts.removed()).sum::<f64>() / 5.;
    }
    if windows.iter().any(|r| !r.is_finite() || *r < 0.) {
        return Rate::Unstable;
    }
    if windows[5] <= 0. {
        return Rate::Idle;
    }
    let mut sorted = windows;
    sorted.sort_by(f64::total_cmp);
    let middle = (sorted[2] + sorted[3]) * 0.5;
    if sorted[0] <= 0. || middle <= 0. || sorted[5] > 2.5 * middle || sorted[0] < 0.45 * middle {
        return Rate::Unstable;
    }
    let trimmed = sorted[1..5].iter().sum::<f64>() / 4.;
    let dispersion =
        (windows.iter().map(|r| (r - trimmed).powi(2)).sum::<f64>() / 6.).sqrt() / trimmed;
    if !trimmed.is_finite() || dispersion > 0.38 {
        Rate::Unstable
    } else {
        Rate::Stable(trimmed)
    }
}
fn estimate(rate: Rate, remaining: Option<f64>) -> Eta {
    let Some(remaining) = remaining.filter(|r| r.is_finite() && *r >= 0.) else {
        return Eta::UnknownRemaining;
    };
    if remaining == 0. {
        return Eta::Complete;
    }
    match rate {
        Rate::Learning { .. } => Eta::Waiting,
        Rate::Idle => Eta::Stopped,
        Rate::Unstable => Eta::Unstable,
        Rate::Stable(r) if r.is_finite() && r > 0. => {
            let seconds = remaining / r;
            if seconds.is_finite() {
                Eta::Estimate { seconds }
            } else {
                Eta::Unstable
            }
        }
        _ => Eta::Unstable,
    }
}
/// The exact global denominator of untouched volume fields is not present in
/// E101. Do not equate complete-field percentages or already visited strata
/// with all remaining m³. A later exact global volume index may supply that
/// number directly to Report::capture. This path does not generate terrain.
pub fn remaining_for_world(grid: &PlanetGrid, ice: &IceWorld) -> Option<f64> {
    if let Some(v) = ice.volume() {
        if v.accounting.fields().len() != grid.len() {
            return None;
        }
        let remaining: f64 = v
            .accounting
            .fields()
            .values()
            .map(|f| {
                f.initial_mm_cells
                    .iter()
                    .zip(f.paid_mm_cells)
                    .map(|(&i, p)| i.saturating_sub(p) as f64)
                    .sum::<f64>()
                    * f.reference_cell_area_m2
                    / 1000.
            })
            .sum();
        remaining.is_finite().then_some(remaining)
    } else {
        Some((grid.total_area_m2() - ice.total_thawed_m2()).max(0.))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Metric {
    amounts: Amounts,
    current: Amounts,
    largest: f64,
    largest_money: f64,
    work: f64,
    idle: f64,
}
impl Metric {
    fn from(a: &ActorStats, tick: u64) -> Self {
        Self {
            amounts: a.amounts,
            current: a.per_second(tick),
            largest: a.largest_direct_batch,
            largest_money: a.largest_income_batch,
            work: a.work_s(),
            idle: a.idle_s(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MachineState {
    Unassigned,
    Empty,
    Confirming,
    NoConfirmedWork,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MachineName {
    Vehicle(VehicleKind, VehicleId),
    Robot(RobotId),
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Machine {
    name: MachineName,
    metric: Option<Metric>,
    state: MachineState,
}
fn vehicle_state(v: &Vehicle) -> MachineState {
    if v.driver.is_none() {
        MachineState::Unassigned
    } else if v.energy <= 0. {
        MachineState::Empty
    } else if v.working {
        MachineState::Confirming
    } else {
        MachineState::NoConfirmedWork
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    direct: f64,
    rest: f64,
    tool: bool,
    expansion: bool,
}
fn chart_columns(width: Option<f32>) -> usize {
    let valid = width.filter(|w| w.is_finite() && *w > 0.).unwrap_or(320.);
    (valid / 16.).floor().clamp(1., 30.) as usize
}
fn chart(history: &VecDeque<HistorySpan>, marks: &[Marker], width: Option<f32>) -> Vec<Bar> {
    let columns = chart_columns(width);
    let n = history.len().div_ceil(columns).max(1);
    let samples: Vec<_> = history.iter().collect();
    samples
        .chunks(n)
        .filter_map(|chunk| {
            let first = chunk.first()?;
            let last = chunk.last()?;
            let seconds = (last.to_tick.checked_sub(first.from_tick)? as f64) / HZ as f64;
            if seconds <= 0. {
                return None;
            }
            let direct = chunk.iter().map(|s| s.amounts.direct).sum::<f64>() / seconds;
            let rest = chunk.iter().map(|s| s.amounts.remainder).sum::<f64>() / seconds;
            if !direct.is_finite() || direct < 0. || !rest.is_finite() || rest < 0. {
                return None;
            }
            Some(Bar {
                direct,
                rest,
                tool: marks.iter().any(|m| {
                    m.kind == MarkerKind::Tool && m.tick >= first.from_tick && m.tick < last.to_tick
                }),
                expansion: marks.iter().any(|m| {
                    m.kind == MarkerKind::Expansion
                        && m.tick >= first.from_tick
                        && m.tick < last.to_tick
                }),
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    available: bool,
    unit: Unit,
    tick: u64,
    scope: Scope,
    metric: Option<Metric>,
    selectors: Vec<PlayerId>,
    account_balance: f64,
    baseline_earned: f64,
    discrepancy: f64,
    rejected: u64,
    rate: Rate,
    eta: Eta,
    bars: Vec<Bar>,
    history_seconds: usize,
    old_minutes: usize,
    machines: Vec<Machine>,
    omitted_machines: usize,
}
impl Report {
    /// Call on panel open/selection and at most when the host second changes.
    /// This is a lightweight immutable page model, never a renderer-side
    /// authoritative ledger. The caller supplies the exact remaining total
    /// or None when no global denominator has been established.
    pub fn capture(
        role: Role,
        stats: Option<&ProductionStats>,
        selected: Scope,
        players: Option<&Players>,
        fleet: Option<&Fleet>,
        robots: Option<&Robots>,
        marks: Option<&ProductionMarkers>,
        remaining: Option<f64>,
        width: Option<f32>,
    ) -> Self {
        let mut selectors = Vec::new();
        if role != Role::Guest {
            selectors.push(PlayerId::HOST);
        }
        if role == Role::Host {
            selectors.push(PlayerId::GUEST);
        }
        if let Some(p) = players {
            selectors.extend(p.0.iter().map(|p| p.id));
        }
        if let Some(s) = stats {
            selectors.extend(s.players.keys().copied());
        }
        selectors.sort();
        selectors.dedup();
        selectors.truncate(8);
        let scope = match selected {
            Scope::Player(p) if !selectors.contains(&p) => Scope::Team,
            _ => selected,
        };
        let available = role != Role::Guest && stats.is_some_and(|s| s.elapsed_ticks > 0);
        let mut result = Self {
            available,
            unit: Unit::default(),
            tick: 0,
            scope,
            metric: None,
            selectors,
            account_balance: 0.,
            baseline_earned: 0.,
            discrepancy: 0.,
            rejected: 0,
            rate: Rate::Learning { seconds: 0 },
            eta: Eta::Waiting,
            bars: Vec::new(),
            history_seconds: 0,
            old_minutes: 0,
            machines: Vec::new(),
            omitted_machines: 0,
        };
        if !available {
            return result;
        }
        let s = stats.unwrap();
        result.tick = s.elapsed_ticks;
        result.unit = s.unit;
        result.metric = match scope {
            Scope::Team => Some(Metric::from(&s.team, s.elapsed_ticks)),
            Scope::Player(id) => s.players.get(&id).map(|p| Metric::from(p, s.elapsed_ticks)),
        };
        result.account_balance = s.account_balance;
        result.baseline_earned = s.baseline_earned;
        result.discrepancy = s.account_difference();
        result.rejected = s.rejected_ticks;
        result.rate = stable_rate(s.recent_history());
        result.eta = estimate(result.rate, remaining);
        let recent = marks
            .map(|m| m.recent.iter().copied().collect::<Vec<_>>())
            .unwrap_or_default();
        result.bars = chart(s.recent_history(), &recent, width);
        result.history_seconds = s.recent_history().len();
        result.old_minutes = s.minute_history().len();
        if let Some(f) = fleet {
            // Exact tracked rows first; for the remainder show the number
            // outside this bounded display instead of inventing utilization.
            for c in s.actors.keys() {
                if let Cause::Vehicle(id) = *c
                    && let Some(v) = f.all.get(&id)
                {
                    result.machines.push(Machine {
                        name: MachineName::Vehicle(v.kind, id),
                        metric: s.actors.get(c).map(|m| Metric::from(m, s.elapsed_ticks)),
                        state: vehicle_state(v),
                    });
                }
            }
        }
        if let Some(r) = robots {
            for c in s.actors.keys() {
                if let Cause::Robot(id) = *c
                    && let Some(b) = r.all.get(&id)
                {
                    let state = if b.hex.is_none() {
                        MachineState::Unassigned
                    } else if b.working {
                        MachineState::Confirming
                    } else {
                        MachineState::NoConfirmedWork
                    };
                    result.machines.push(Machine {
                        name: MachineName::Robot(id),
                        metric: s.actors.get(c).map(|m| Metric::from(m, s.elapsed_ticks)),
                        state,
                    });
                }
            }
        }
        result.machines.sort_by(|a, b| {
            b.metric
                .map_or(0., |m| m.amounts.removed())
                .total_cmp(&a.metric.map_or(0., |m| m.amounts.removed()))
        });
        result.machines.truncate(MACHINE_ROWS);
        result.omitted_machines = fleet
            .map_or(0, |f| f.all.len())
            .saturating_add(robots.map_or(0, |r| r.all.len()))
            .saturating_sub(result.machines.len());
        result
    }
}

/// Convenient root-menu adapter. Invoke when opening the page, changing its
/// selected scope/language/width, or when host elapsed_ticks / TICK_HZ changes.
pub fn capture_world(world: &World, width: Option<f32>) -> Report {
    let role = world.get_resource::<Role>().copied().unwrap_or_default();
    let epoch = world.get_resource::<SnapshotEpoch>().map(|e| e.0);
    let stats = world
        .get_resource::<ProductionStats>()
        .filter(|s| epoch.is_some() && s.observed_epoch() == epoch && role != Role::Guest);
    let remaining = stats.and_then(|_| {
        world
            .get_resource::<PlanetGrid>()
            .zip(world.get_resource::<IceWorld>())
            .and_then(|(g, i)| remaining_for_world(g, i))
    });
    Report::capture(
        role,
        stats,
        world
            .get_resource::<ProductionSelection>()
            .copied()
            .unwrap_or_default()
            .0,
        world.get_resource::<Players>(),
        world.get_resource::<Fleet>(),
        world.get_resource::<Robots>(),
        world
            .get_resource::<ProductionMarkers>()
            .filter(|m| m.epoch == epoch),
        remaining,
        width,
    )
}
fn tr(l: LocalLanguage, de: &'static str, en: &'static str) -> &'static str {
    l.text(de, en)
}
fn unit(u: Unit) -> &'static str {
    match u {
        Unit::CubicMetres => "m³",
        Unit::SquareMetres => "m²",
    }
}
fn number(l: LocalLanguage, n: f64) -> String {
    if !n.is_finite() {
        return "–".into();
    }
    let s = if n.abs() >= 10000. {
        format!("{n:.0}")
    } else if n.abs() >= 1. {
        format!("{n:.2}")
    } else if n.abs() >= 0.001 {
        format!("{n:.4}")
    } else if n == 0. {
        "0".into()
    } else {
        "<0.001".into()
    };
    if l == LocalLanguage::De {
        s.replace('.', ",")
    } else {
        s
    }
}
fn duration(l: LocalLanguage, s: f64) -> String {
    if !s.is_finite() || s < 0. {
        return "–".into();
    }
    if s >= 86400. {
        format!("{} {}", number(l, s / 86400.), tr(l, "Tage", "days"))
    } else if s >= 3600. {
        format!(
            "{:.0} h {:02.0} min",
            (s / 3600.).floor(),
            (s % 3600. / 60.).floor()
        )
    } else if s >= 60. {
        format!("{:.0} min", (s / 60.).ceil())
    } else {
        format!("{:.0} s", s.ceil())
    }
}
fn eta_label(l: LocalLanguage, e: Eta) -> String {
    match e {
        Eta::UnknownRemaining => tr(
            l,
            "Restmenge noch nicht exakt bekannt",
            "Exact remaining mass not known yet",
        )
        .into(),
        Eta::Waiting => tr(
            l,
            "Mindestens 30 s Messzeit nötig",
            "At least 30 s of measurement needed",
        )
        .into(),
        Eta::Stopped => tr(
            l,
            "Stillstand – keine belastbare Restzeit",
            "Idle – no reliable time estimate",
        )
        .into(),
        Eta::Unstable => tr(
            l,
            "Leistung schwankt – keine belastbare Restzeit",
            "Unstable rate – no reliable time estimate",
        )
        .into(),
        Eta::Complete => tr(l, "Freigelegt", "Cleared").into(),
        Eta::Estimate { seconds } => format!("≈ {}", duration(l, seconds)),
    }
}
fn rate_label(l: LocalLanguage, r: Rate, u: Unit) -> String {
    match r {
        Rate::Learning { seconds } => format!(
            "{} {seconds}/{RATE_SECONDS} s",
            tr(l, "Messfenster", "Sampling")
        ),
        Rate::Idle => tr(
            l,
            "Letzte 5 s ohne bestätigten Abtrag",
            "No confirmed removal in the last 5 s",
        )
        .into(),
        Rate::Unstable => tr(
            l,
            "Ausreißer / wechselnde Leistung",
            "Outliers / changing output",
        )
        .into(),
        Rate::Stable(v) => format!(
            "{} {}/s {}",
            number(l, v),
            unit(u),
            tr(l, "geglättet", "smoothed")
        ),
    }
}
fn player_name(l: LocalLanguage, p: PlayerId) -> String {
    if p == PlayerId::HOST {
        tr(l, "Host", "Host").into()
    } else if p == PlayerId::GUEST {
        tr(l, "Mitspieler", "Partner").into()
    } else {
        format!("{} {}", tr(l, "Spieler", "Player"), p.0)
    }
}
fn button(parent: &mut ChildSpawnerCommands, label: String, choice: Scope, active: bool) {
    let style = if active {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Quiet
    };
    parent
        .spawn((
            Button,
            Select(choice),
            WidgetKey(format!("production:{choice:?}")),
            TabIndex(0),
            theme::button_node(style),
        ))
        .with_children(|c| theme::button_content(c, label, None, style));
}
fn card(parent: &mut ChildSpawnerCommands, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn((
            Node {
                width: percent(100.),
                min_width: px(0.),
                max_width: percent(100.),
                padding: px(9.).all(),
                row_gap: px(5.),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::px(5., 5., 5., 5.),
                ..default()
            },
            BackgroundColor(MINT),
            BorderColor::all(SECONDARY),
        ))
        .with_children(content);
}
fn label(p: &mut ChildSpawnerCommands, s: impl Into<String>, role: TypeRole) {
    theme::label_color(p, s, role, INK);
}
fn soft(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    theme::label_color(p, s, TypeRole::Caption, SECONDARY);
}
fn metric(p: &mut ChildSpawnerCommands, title: &str, v: String, detail: String) {
    card(p, |c| {
        soft(c, title);
        label(c, v, TypeRole::Heading);
        soft(c, detail);
    });
}
fn section_title(p: &mut ChildSpawnerCommands, title: &str) {
    label(p, title, TypeRole::Heading);
}
fn render_chart(p: &mut ChildSpawnerCommands, report: &Report, l: LocalLanguage) {
    section_title(p, tr(l, "Gemeinsamer Verlauf", "Team history"));
    if report.bars.is_empty() {
        soft(
            p,
            tr(
                l,
                "Noch keine vollständige Messsekunde.",
                "No complete measurement second yet.",
            ),
        );
        return;
    }
    let peak = report
        .bars
        .iter()
        .map(|b| b.direct + b.rest)
        .fold(0., f64::max);
    soft(
        p,
        format!(
            "{} {} {}/s",
            tr(l, "Achse: 0 bis", "Scale: 0 to"),
            number(l, peak),
            unit(report.unit)
        ),
    );
    p.spawn((
        Node {
            width: percent(100.),
            min_width: px(0.),
            height: px(116.),
            padding: px(4.).all(),
            align_items: AlignItems::FlexEnd,
            column_gap: px(2.),
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::px(4., 4., 4., 4.),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(PAPER),
        BorderColor::all(SECONDARY),
        Pickable::IGNORE,
    ))
    .with_children(|chart| {
        for bar in &report.bars {
            chart
                .spawn((
                    Node {
                        height: percent(100.),
                        min_width: px(0.),
                        flex_basis: px(0.),
                        flex_grow: 1.,
                        flex_direction: FlexDirection::ColumnReverse,
                        justify_content: JustifyContent::FlexStart,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|column| {
                    if peak > 0. && bar.direct > 0. {
                        column.spawn((
                            Node {
                                height: percent((100. * bar.direct / peak) as f32),
                                width: percent(100.),
                                flex_shrink: 0.,
                                ..default()
                            },
                            BackgroundColor(SECONDARY),
                            Pickable::IGNORE,
                        ));
                    }
                    if peak > 0. && bar.rest > 0. {
                        column.spawn((
                            Node {
                                height: percent((100. * bar.rest / peak) as f32),
                                width: percent(100.),
                                flex_shrink: 0.,
                                ..default()
                            },
                            BackgroundColor(APRICOT),
                            Pickable::IGNORE,
                        ));
                    }
                    if bar.tool || bar.expansion {
                        column.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                top: px(0.),
                                width: percent(100.),
                                height: px(4.),
                                ..default()
                            },
                            BackgroundColor(if bar.expansion { RUST } else { INK }),
                            Pickable::IGNORE,
                        ));
                    }
                });
        }
    });
    soft(
        p,
        format!(
            "-{} s  ·  {}",
            report.history_seconds,
            tr(l, "jetzt", "now")
        ),
    );
    soft(
        p,
        tr(
            l,
            "Dunkelgrün: direkt · Apricot: Rest · obere Markierung: Werkzeug / Ausbau",
            "Dark green: direct · Apricot: remainder · top marks: tool / expansion",
        ),
    );
    if report.old_minutes > 0 {
        soft(
            p,
            format!(
                "{}: {}",
                tr(l, "Verdichtete ältere Minuten", "Compacted earlier minutes"),
                report.old_minutes
            ),
        );
    }
}
fn machine_name(l: LocalLanguage, m: MachineName) -> String {
    match m {
        MachineName::Vehicle(kind, id) => {
            let name = match kind {
                VehicleKind::GKlasse => tr(l, "Geländewagen", "Off-road vehicle"),
                VehicleKind::Cessna => tr(l, "Buschflugzeug", "Bush plane"),
                VehicleKind::Unimog => "Unimog",
                VehicleKind::Hovercraft => "Hovercraft",
                VehicleKind::Raumschiff => tr(l, "Raumschiff", "Spacecraft"),
            };
            format!("{name} #{}", id.0)
        }
        MachineName::Robot(id) => format!("{} #{}", tr(l, "Roboter", "Robot"), id.0),
    }
}
fn machine_state(l: LocalLanguage, m: MachineState) -> &'static str {
    match m {
        MachineState::Unassigned => tr(l, "Kein Fahrer / Auftrag", "No driver / assignment"),
        MachineState::Empty => tr(l, "Energie leer", "No energy"),
        MachineState::Confirming => tr(l, "Arbeitsgerät aktiv", "Tool active"),
        MachineState::NoConfirmedWork => tr(
            l,
            "Gerade kein aktiver Arbeitszustand",
            "No active work state now",
        ),
    }
}
fn utilization(m: Metric) -> Option<f32> {
    let elapsed = m.work + m.idle;
    (elapsed.is_finite() && elapsed > 0.).then(|| (m.work / elapsed * 100.).clamp(0., 100.) as f32)
}
fn render_machines(p: &mut ChildSpawnerCommands, r: &Report, l: LocalLanguage) {
    section_title(p, tr(l, "Maschinen & Stillstand", "Machines & downtime"));
    if r.machines.is_empty() {
        soft(
            p,
            tr(
                l,
                "Noch keine gemessenen Maschinen.",
                "No observed machines yet.",
            ),
        );
    }
    for m in &r.machines {
        card(p, |c| {
            label(c, machine_name(l, m.name), TypeRole::Body);
            soft(c, machine_state(l, m.state));
            if let Some(q) = m.metric {
                let use_pct = utilization(q);
                if let Some(percent_value) = use_pct {
                    c.spawn((
                        Node {
                            width: percent(100.),
                            height: px(9.),
                            overflow: Overflow::clip(),
                            border: UiRect::all(px(1.)),
                            border_radius: BorderRadius::px(3., 3., 3., 3.),
                            ..default()
                        },
                        BackgroundColor(PAPER),
                        BorderColor::all(SECONDARY),
                        Pickable::IGNORE,
                    ))
                    .with_children(|meter| {
                        meter.spawn((
                            Node {
                                width: percent(percent_value),
                                height: percent(100.),
                                ..default()
                            },
                            BackgroundColor(SECONDARY),
                            Pickable::IGNORE,
                        ));
                    });
                    soft(
                        c,
                        format!(
                            "{percent_value:.0}% {} · {} {} / {} {}",
                            tr(l, "produktiv", "productive"),
                            duration(l, q.work),
                            tr(l, "Arbeit", "work"),
                            duration(l, q.idle),
                            tr(l, "Stillstand", "idle")
                        ),
                    );
                } else {
                    soft(
                        c,
                        tr(
                            l,
                            "Noch keine beobachtete Nutzungsdauer",
                            "No observed utilisation duration",
                        ),
                    );
                }
                label(
                    c,
                    format!(
                        "{} {} · {} {}/s",
                        number(l, q.amounts.removed()),
                        unit(r.unit),
                        number(l, q.current.removed()),
                        unit(r.unit)
                    ),
                    TypeRole::Metric,
                );
            } else {
                soft(
                    c,
                    tr(l, "Nicht einzeln erfasst", "Not tracked individually"),
                );
            }
        });
    }
    if r.omitted_machines > 0 {
        soft(
            p,
            format!(
                "+{} {}",
                r.omitted_machines,
                tr(
                    l,
                    "weitere Maschinen im Teamwert",
                    "more machines in team totals"
                )
            ),
        );
    }
}
fn heading(p: &mut ChildSpawnerCommands, l: LocalLanguage) {
    section_title(
        p,
        tr(
            l,
            "Stationsjournal · Produktion",
            "Station journal · production",
        ),
    );
    soft(
        p,
        tr(
            l,
            "Bestätigte Hostquittungen seit Beginn dieser Messung.",
            "Confirmed host receipts since this observation began.",
        ),
    );
}
fn tabs(p: &mut ChildSpawnerCommands, selectors: &[PlayerId], scope: Scope, l: LocalLanguage) {
    p.spawn(theme::row_node()).with_children(|row| {
        button(
            row,
            tr(l, "Team", "Team").into(),
            Scope::Team,
            scope == Scope::Team,
        );
        for id in selectors {
            button(
                row,
                player_name(l, *id),
                Scope::Player(*id),
                scope == Scope::Player(*id),
            );
        }
    });
}
/// One static native-control tree, used for the CPU page proof.
#[cfg(test)]
pub fn build_page(p: &mut ChildSpawnerCommands, r: &Report, l: LocalLanguage) {
    heading(p, l);
    if r.available {
        tabs(p, &r.selectors, r.scope, l);
    }
    render_body(p, r, l);
}
fn render_body(p: &mut ChildSpawnerCommands, r: &Report, l: LocalLanguage) {
    if !r.available {
        card(p, |c| {
            soft(
                c,
                tr(
                    l,
                    "Produktionsdaten auf dem Host öffnen oder erst einen Spieltick abwarten.",
                    "Open production on the host or wait for the first simulation tick.",
                ),
            )
        });
        return;
    }
    let selected_title = match r.scope {
        Scope::Team => tr(l, "Teamwerte", "Team metrics").into(),
        Scope::Player(id) => player_name(l, id),
    };
    section_title(p, &selected_title);
    if let Some(m) = r.metric {
        p.spawn((
            ResponsiveGroup {
                min_column_width: 174.,
            },
            ResponsiveGroup::node(),
        ))
        .with_children(|grid| {
            metric(
                grid,
                tr(l, "Freigelegt", "Removed"),
                format!("{} {}", number(l, m.amounts.removed()), unit(r.unit)),
                format!("{} {}/s", number(l, m.current.removed()), unit(r.unit)),
            );
            metric(
                grid,
                tr(l, "Erwirtschaftet", "Earned"),
                number(l, m.amounts.money()),
                format!("{} /s", number(l, m.current.money())),
            );
            metric(
                grid,
                tr(l, "Rekord · Tickbatch", "Record · tick batch"),
                format!("{} {}", number(l, m.largest), unit(r.unit)),
                format!(
                    "{}: {}",
                    tr(l, "Geldrekord", "Income record"),
                    number(l, m.largest_money)
                ),
            );
            metric(
                grid,
                tr(l, "Produktive Zeit", "Productive time"),
                duration(l, m.work),
                format!("{}: {}", tr(l, "Stillstand", "Idle"), duration(l, m.idle)),
            );
        });
        card(p, |c| {
            soft(c, tr(l, "Buchungsaufteilung", "Receipt breakdown"));
            label(
                c,
                format!(
                    "{}: {} {} · {}",
                    tr(l, "Direkt", "Direct"),
                    number(l, m.amounts.direct),
                    unit(r.unit),
                    number(l, m.amounts.direct_money)
                ),
                TypeRole::Metric,
            );
            label(
                c,
                format!(
                    "{}: {} {} · {}",
                    tr(l, "Restmenge", "Remainder"),
                    number(l, m.amounts.remainder),
                    unit(r.unit),
                    number(l, m.amounts.remainder_money)
                ),
                TypeRole::Metric,
            );
            label(
                c,
                format!(
                    "{}: {}",
                    tr(l, "Feldboni", "Field bonuses"),
                    number(l, m.amounts.bonus_money)
                ),
                TypeRole::Metric,
            );
        });
    } else {
        soft(
            p,
            tr(
                l,
                "Für diese Person noch keine belegten Werte.",
                "No observed values for this person yet.",
            ),
        );
    }
    card(p, |c| {
        soft(c, tr(l, "Gemeinsames Konto", "Team account"));
        label(c, number(l, r.account_balance), TypeRole::Heading);
        soft(
            c,
            format!(
                "{}: {}",
                tr(l, "Einnahmen vor Messbeginn", "Income before observation"),
                number(l, r.baseline_earned)
            ),
        );
        if r.rejected > 0 {
            theme::label_color(
                c,
                format!(
                    "{}: {}",
                    tr(l, "Nicht zuordenbare Ticks", "Unattributed ticks"),
                    r.rejected
                ),
                TypeRole::Caption,
                RUST,
            );
        }
        if r.discrepancy.abs() > 1e-8 {
            soft(
                c,
                format!(
                    "{}: {:+.6}",
                    tr(
                        l,
                        "Kontodifferenz / Rundungsrest",
                        "Account difference / carry"
                    ),
                    r.discrepancy
                ),
            );
        }
    });
    render_chart(p, r, l);
    card(p, |c| {
        soft(
            c,
            tr(
                l,
                "Zeit bis zur vollständigen Freilegung · Team",
                "Estimated time to clear · Team",
            ),
        );
        label(c, eta_label(l, r.eta), TypeRole::Heading);
        soft(c, rate_label(l, r.rate, r.unit));
        soft(
            c,
            tr(
                l,
                "Schätzung, keine garantierte Zielzeit.",
                "Estimate, not a guaranteed finish time.",
            ),
        );
    });
    render_machines(p, r, l);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RefreshKey {
    epoch: u64,
    full_second: u64,
    available: bool,
    role: Role,
    selected: Scope,
    lang: LocalLanguage,
    columns: usize,
}
#[derive(Component, Default)]
pub(super) struct LiveBody {
    key: Option<RefreshKey>,
}
/// Static section controls are mounted once per actual menu lifecycle. Only
/// the noninteractive report body will be replaced by refresh_page.
pub(super) fn mount_page(p: &mut ChildSpawnerCommands, role: Role, l: LocalLanguage) {
    heading(p, l);
    mount_garage(p);
    if role != Role::Guest {
        let selectors = if role == Role::Host {
            vec![PlayerId::HOST, PlayerId::GUEST]
        } else {
            vec![PlayerId::HOST]
        };
        tabs(p, &selectors, Scope::Team, l);
    }
    p.spawn((
        LiveBody::default(),
        Node {
            min_width: px(0.),
            width: percent(100.),
            flex_shrink: 0.,
            flex_direction: FlexDirection::Column,
            row_gap: px(10.),
            ..default()
        },
    ));
}
/// Runs between the existing menu rebuild and its Cozy decoration. Native
/// scope buttons/Back, InputFocus, the scroll owner and book remain the exact
/// same entities while new confirmed values refresh at a completed second.
pub(super) fn refresh_page(world: &mut World) {
    refresh_garage(world);
    let targets: Vec<_> = world
        .query::<(Entity, &LiveBody, Option<&ComputedNode>)>()
        .iter(world)
        .map(|(e, b, n)| {
            (
                e,
                b.key,
                n.map(|x| x.size().x * x.inverse_scale_factor())
                    .filter(|w| *w > 0.),
            )
        })
        .collect();
    if targets.is_empty() {
        return;
    }
    if world.get_resource::<InputMode>() != Some(&InputMode::Menu)
        || world
            .get_resource::<State<GameState>>()
            .is_none_or(|g| *g.get() != GameState::Playing)
    {
        return;
    }
    let lang = world
        .get_resource::<Preferences>()
        .map(|p| p.language)
        .unwrap_or_default();
    let role = world.get_resource::<Role>().copied().unwrap_or_default();
    let selected = world
        .get_resource::<ProductionSelection>()
        .copied()
        .unwrap_or_default()
        .0;
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
    let elapsed = world
        .get_resource::<ProductionStats>()
        .filter(|p| role != Role::Guest && p.observed_epoch() == Some(epoch))
        .map_or(0, |p| p.elapsed_ticks);
    for (entity, old, width) in targets {
        let key = RefreshKey {
            epoch,
            full_second: elapsed / HZ,
            available: role != Role::Guest && elapsed > 0,
            role,
            selected,
            lang,
            columns: chart_columns(width),
        };
        if old == Some(key) {
            continue;
        }
        let report = capture_world(world, width);
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, world);
            commands
                .entity(entity)
                .despawn_children()
                .insert(LiveBody { key: Some(key) })
                .with_children(|p| render_body(p, &report, lang));
        }
        queue.apply(world);
    }
}
pub struct ProductionUiPlugin;
impl Plugin for ProductionUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProductionSelection>()
            .init_resource::<ProductionMarkers>()
            .init_resource::<GarageSelection>()
            .add_observer(select)
            .add_observer(garage_activate)
            .add_systems(
                FixedUpdate,
                observe_markers
                    .after(SimSet::AfterThaw)
                    .before(SimSet::Output),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    fn samples(rates: &[f64]) -> VecDeque<HistorySpan> {
        rates
            .iter()
            .enumerate()
            .map(|(i, &r)| HistorySpan {
                from_tick: i as u64 * HZ,
                to_tick: (i as u64 + 1) * HZ,
                amounts: Amounts {
                    direct: r,
                    ..default()
                },
                credited_income: r * 2.,
                productive_ticks: HZ,
            })
            .collect()
    }
    #[test]
    fn e124_eta_waits_for_stable_confirmed_positive_history() {
        assert_eq!(
            stable_rate(&samples(&[1.; 29])),
            Rate::Learning { seconds: 29 }
        );
        let stable = stable_rate(&samples(&[2.; 30]));
        assert_eq!(stable, Rate::Stable(2.));
        assert_eq!(
            estimate(stable, Some(300.)),
            Eta::Estimate { seconds: 150. }
        );
        assert_eq!(estimate(stable, None), Eta::UnknownRemaining);
        assert_eq!(estimate(stable, Some(f64::NAN)), Eta::UnknownRemaining);
        assert_eq!(estimate(stable, Some(0.)), Eta::Complete);
        let mut idle = [2.; 30];
        idle[25..].fill(0.);
        assert_eq!(
            estimate(stable_rate(&samples(&idle)), Some(300.)),
            Eta::Stopped
        );
        let mut outlier = [2.; 30];
        outlier[10] = 100.;
        assert_eq!(
            estimate(stable_rate(&samples(&outlier)), Some(300.)),
            Eta::Unstable
        );
        let mut gap = samples(&[2.; 30]);
        gap[15].from_tick += 1;
        assert_eq!(stable_rate(&gap), Rate::Unstable);
        assert_eq!(estimate(Rate::Stable(0.), Some(100.)), Eta::Unstable);
    }
    #[test]
    fn e124_chart_missing_narrow_width_and_real_change_markers() {
        let h = samples(&[2.; 120]);
        let marks = [
            Marker {
                tick: 21 * HZ,
                kind: MarkerKind::Tool,
            },
            Marker {
                tick: 73 * HZ,
                kind: MarkerKind::Expansion,
            },
        ];
        for width in [
            None,
            Some(f32::NAN),
            Some(1.),
            Some(80.),
            Some(300.),
            Some(2200.),
        ] {
            let bars = chart(&h, &marks, width);
            assert!(!bars.is_empty() && bars.len() <= chart_columns(width));
            assert!(bars.iter().all(|b| b.direct == 2. && b.rest == 0.));
            assert_eq!(bars.iter().filter(|b| b.tool).count(), 1);
            assert_eq!(bars.iter().filter(|b| b.expansion).count(), 1);
            assert!(chart_columns(width) >= 1 && chart_columns(width) <= 30);
        }
        assert!(chart(&VecDeque::new(), &marks, None).is_empty());
        assert!(utilization(Metric::default()).is_none());
        assert_eq!(
            utilization(Metric {
                work: 10.,
                idle: 30.,
                ..default()
            }),
            Some(25.)
        );
    }
    #[test]
    fn e124_real_page_nodes_empty_locale_and_compact_tabs() {
        for lang in [LocalLanguage::De, LocalLanguage::En] {
            let empty = Report::capture(
                Role::Guest,
                None,
                Scope::Team,
                None,
                None,
                None,
                None,
                None,
                None,
            );
            let mut world = World::new();
            world
                .run_system_once(move |mut commands: Commands| {
                    commands
                        .spawn(Node::default())
                        .with_children(|c| build_page(c, &empty, lang));
                })
                .unwrap();
            let labels = world
                .query::<&Text>()
                .iter(&world)
                .map(|t| t.0.as_str())
                .collect::<Vec<_>>();
            assert!(labels.contains(&tr(
                lang,
                "Stationsjournal · Produktion",
                "Station journal · production"
            )));
            assert!(
                labels
                    .iter()
                    .any(|t| t.contains(tr(lang, "auf dem Host", "on the host")))
            );
            assert!(!labels.iter().any(|t| t.contains("NaN")));
            let mut s = ProductionStats::default();
            s.elapsed_ticks = HZ;
            s.unit = Unit::CubicMetres;
            s.players.insert(PlayerId::HOST, ActorStats::default());
            s.team.amounts = Amounts {
                direct: 1.5,
                direct_money: 20.,
                ..default()
            };
            let r = Report::capture(
                Role::Host,
                Some(&s),
                Scope::Team,
                None,
                None,
                None,
                None,
                None,
                Some(150.),
            );
            let mut page = World::new();
            page.run_system_once(move |mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|c| build_page(c, &r, lang));
            })
            .unwrap();
            assert!(
                page.query::<&ResponsiveGroup>()
                    .iter(&page)
                    .any(|g| g.min_column_width == 174.)
            );
            assert_eq!(page.query::<&Select>().iter(&page).count(), 3);
            let labels = page
                .query::<&Text>()
                .iter(&page)
                .map(|t| t.0.as_str())
                .collect::<Vec<_>>();
            assert!(labels.contains(&tr(
                lang,
                "Restmenge noch nicht exakt bekannt",
                "Exact remaining mass not known yet"
            )));
            assert!(
                labels
                    .iter()
                    .any(|t| t.contains(if lang == LocalLanguage::De {
                        "1,50 m³"
                    } else {
                        "1.50 m³"
                    }))
            );
            assert!(!labels.iter().any(|t| t.contains("NaN")));
        }
    }
}

// E132/E133 campaign-only garage book. Same actual native widget/focus and
// existing UI shell; separate controls from the once-per-second report body.
use crate::vehicles::{
    attachments::{self, AttachmentState, Paint},
    powertrain_parts::{self, Part, PowertrainState, Preview, Quote, Status, Target},
    upgrade_runtime::{
        self, GarageBlock, GarageGate, LocalOutcome, LocalPaintPreview, UpgradeStatus,
        VehicleCustomizationCommand, VehicleUpgradeIntent, VehicleUpgradeOutcomes,
    },
};
#[derive(Resource, Default)]
struct GarageSelection {
    epoch: Option<u64>,
    vehicle: Option<VehicleId>,
    draft: Option<Paint>,
    pending: Option<u64>,
    next_token: u64,
    last: Option<LocalOutcome>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct GarageKey {
    epoch: u64,
    vehicle: Option<VehicleId>,
    previous: Option<VehicleId>,
    next: Option<VehicleId>,
    block: GarageBlock,
    rows: Vec<(Target, Status, u8, Option<u64>)>,
    applied: Paint,
    draft: Paint,
    busy: bool,
    ready: bool,
    last: Option<String>,
    lang: LocalLanguage,
}
#[derive(Component, Default)]
struct GarageBody {
    key: Option<GarageKey>,
}
#[derive(Component, Clone, Copy)]
enum GarageButton {
    Select(VehicleId),
    Preview(Paint),
    Buy(Target),
    Apply(VehicleId, Paint),
}
#[derive(Component, Clone, Copy)]
enum GarageMetric {
    Overview,
    Part(Part),
}
struct GarageReport {
    key: GarageKey,
    kind: Option<VehicleKind>,
    current: Option<Preview>,
    quotes: Vec<Quote>,
}
fn pic_name(l: LocalLanguage, p: Paint) -> &'static str {
    match p {
        Paint::Factory => tr(l, "Werk", "Factory"),
        Paint::MineralMint => tr(l, "Minze", "Mint"),
        Paint::Apricot => tr(l, "Aprikose", "Apricot"),
        Paint::Petrol => tr(l, "Petrol", "Petrol"),
        Paint::Glacier => tr(l, "Gletscher", "Glacier"),
        Paint::Plum => tr(l, "Pflaume", "Plum"),
    }
}
fn part_name(l: LocalLanguage, p: Part) -> &'static str {
    match p {
        Part::Motor => tr(l, "Antrieb", "Motor"),
        Part::Turbo => tr(l, "Turbo", "Turbo"),
        Part::Tank => tr(l, "Speicher", "Storage"),
    }
}
fn lock_reason(l: LocalLanguage, b: GarageBlock) -> &'static str {
    match b {
        GarageBlock::Available => tr(
            l,
            "Abgestellt · Werkstatt bereit",
            "Parked · workshop ready",
        ),
        GarageBlock::NotUnlocked => tr(
            l,
            "Werkstatt zuerst freischalten.",
            "Unlock the workshop first.",
        ),
        GarageBlock::ProofMissing => tr(
            l,
            "Werkstattmodell/Kollision noch nicht bestätigt.",
            "Workshop model/collision not verified yet.",
        ),
        GarageBlock::UnknownVehicle => tr(l, "Kein Fahrzeug ausgewählt.", "No vehicle selected."),
        GarageBlock::OutsideBay => tr(
            l,
            "Fahrzeug passt nicht oder steht nicht im Stellplatz.",
            "Vehicle does not fit or is not in the service bay.",
        ),
        GarageBlock::Unsafe => tr(
            l,
            "Abstellen, aussteigen und den Stellplatz freihalten.",
            "Park, exit and clear the bay.",
        ),
        GarageBlock::TooFar => tr(
            l,
            "Geh zu Fuß zum Fahrzeug.",
            "Approach the vehicle on foot.",
        ),
        GarageBlock::MissingState => tr(
            l,
            "Werkstattdaten noch nicht verfügbar.",
            "Workshop data not available yet.",
        ),
    }
}
fn part_status(l: LocalLanguage, s: Status) -> &'static str {
    match s {
        Status::Ready => tr(l, "Bereit", "Ready"),
        Status::Purchased => tr(l, "Gekauft", "Purchased"),
        Status::AlreadyOwned => tr(l, "Maximal / installiert", "Max / installed"),
        Status::PreviousRank => tr(l, "Vorherige Stufe nötig", "Previous rank required"),
        Status::InvalidRank => tr(l, "Ungültige Stufe", "Invalid rank"),
        Status::UnknownVehicle => tr(l, "Fahrzeug fehlt", "Vehicle missing"),
        Status::Incompatible => tr(
            l,
            "Für diesen Fahrzeugtyp nicht verfügbar",
            "Not compatible with this vehicle",
        ),
        Status::GarageLocked | Status::NotInBay | Status::Unsafe => {
            tr(l, "Werkstatt nicht bereit", "Workshop not ready")
        }
        Status::InvalidState | Status::InvalidPrice => tr(
            l,
            "Profil oder Zustand ungültig",
            "Invalid profile or state",
        ),
        Status::InsufficientFunds => tr(l, "Nicht genug Geld", "Not enough money"),
        Status::DuplicateOrder => tr(l, "Auftrag schon verbucht", "Order already booked"),
        Status::Unauthorized => tr(l, "Nicht berechtigt", "Not authorized"),
        Status::CapacityLimit => tr(l, "Speichergrenze erreicht", "Storage limit reached"),
    }
}
fn receipt_text(l: LocalLanguage, out: LocalOutcome) -> String {
    match out {
        LocalOutcome::Rejected => tr(
            l,
            "Auftrag konnte nicht übermittelt werden.",
            "Request could not be submitted.",
        )
        .into(),
        LocalOutcome::Confirmed(r) => match r.status {
            UpgradeStatus::Part(s) => format!(
                "{}{}",
                part_status(l, s),
                if s == Status::Purchased {
                    format!(" · −{}", number(l, r.charged))
                } else {
                    String::new()
                }
            ),
            UpgradeStatus::Paint(attachments::Status::Applied) => {
                tr(l, "Lackierung bestätigt.", "Paint confirmed.").into()
            }
            UpgradeStatus::Paint(attachments::Status::AlreadySelected) => tr(
                l,
                "Lackierung bereits installiert.",
                "Paint already installed.",
            )
            .into(),
            UpgradeStatus::Paint(_) => tr(
                l,
                "Lackierung nicht angewendet. Prüfe Werkstattstatus.",
                "Paint not applied. Check workshop status.",
            )
            .into(),
            UpgradeStatus::ServiceUnavailable => tr(
                l,
                "Werkstattdaten nicht verfügbar.",
                "Workshop data unavailable.",
            )
            .into(),
            UpgradeStatus::Unauthorized | UpgradeStatus::OrderConflict => {
                tr(l, "Auftrag abgelehnt.", "Request rejected.").into()
            }
        },
    }
}
fn garage_capture(world: &World, s: &GarageSelection, l: LocalLanguage) -> GarageReport {
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
    let fleet = world.get_resource::<Fleet>();
    let vehicle = s
        .vehicle
        .and_then(|id| fleet?.all.get(&id))
        .or_else(|| fleet?.all.values().next());
    let id = vehicle.map(|v| v.id);
    let previous = id.and_then(|id| fleet?.all.range(..id).next_back().map(|(i, _)| *i));
    let next = id.and_then(|id| {
        fleet?
            .all
            .range((std::ops::Bound::Excluded(id), std::ops::Bound::Unbounded))
            .next()
            .map(|(i, _)| *i)
    });
    let gate = id.map_or(
        GarageGate {
            readiness: powertrain_parts::GarageReadiness::GarageLocked,
            block: GarageBlock::UnknownVehicle,
        },
        |id| {
            upgrade_runtime::garage_gate(
                world,
                id,
                world
                    .get_resource::<crate::session::LocalPlayer>()
                    .map_or(PlayerId::HOST, |p| p.0),
            )
        },
    );
    let state = world.get_resource::<PowertrainState>();
    let values = world.get_resource::<crate::balancing::Balancing>();
    let ledger = world.get_resource::<crate::economy::ledger::Ledger>();
    let research = upgrade_runtime::machine_factors(
        world.get_resource::<crate::economy::research::ResearchState>(),
    );
    let current = vehicle
        .zip(state)
        .zip(values)
        .and_then(|((v, p), values)| p.preview(v, values, research).ok());
    let mut quotes = Vec::new();
    if let (Some(v), Some(state), Some(values), Some(fleet), Some(ledger)) =
        (vehicle, state, values, fleet, ledger)
    {
        for part in Part::ALL {
            let rank = state.ranks(v.id).rank(part);
            let target = Target {
                vehicle: v.id,
                part,
                rank: (rank + 1).min(3),
            };
            quotes.push(state.quote(target, gate.readiness, fleet, ledger, values, research));
        }
    }
    let applied = id
        .and_then(|id| {
            world
                .get_resource::<AttachmentState>()
                .map(|a| a.selection(id).paint)
        })
        .unwrap_or_default();
    let draft = if s.vehicle == id {
        s.draft.unwrap_or(applied)
    } else {
        applied
    };
    let ready = upgrade_runtime::ready(world)
        && world.contains_resource::<VehicleUpgradeOutcomes>()
        && world.contains_resource::<Messages<VehicleUpgradeIntent>>()
        && world.get_resource::<Role>().is_some_and(|role| {
            *role != Role::Guest
                || world.get_resource::<crate::net::sync::NetStatus>()
                    == Some(&crate::net::sync::NetStatus::Connected)
        });
    let key = GarageKey {
        epoch,
        vehicle: id,
        previous,
        next,
        block: gate.block,
        rows: quotes
            .iter()
            .map(|q| {
                (
                    q.target,
                    q.status,
                    q.current_rank,
                    q.price.map(f64::to_bits),
                )
            })
            .collect(),
        applied,
        draft,
        busy: s.pending.is_some(),
        ready,
        last: s.last.map(|o| receipt_text(l, o)),
        lang: l,
    };
    GarageReport {
        key,
        kind: vehicle.map(|v| v.kind),
        current,
        quotes,
    }
}
fn overview_text(l: LocalLanguage, p: Option<Preview>) -> String {
    let Some(p) = p else {
        return tr(l, "Keine verifizierte Vorschau.", "No verified preview.").into();
    };
    let mut text = format!(
        "{} {} km/h · {} {} / 3 · {} {} / 3",
        tr(l, "Tempo", "Speed"),
        number(l, p.max_speed_m_s * 3.6),
        tr(l, "Tempo-Stufe", "Speed rank"),
        p.existing_tempo_rank,
        tr(l, "Breiten-Stufe", "Width rank"),
        p.existing_width_rank
    );
    if let Some(f) = p.special_flight_speed_m_s {
        text.push_str(&format!(
            "\n{} {} km/h",
            tr(l, "Flug", "Flight"),
            number(l, f * 3.6)
        ));
    }
    if let Some(s) = p.storage {
        let u = match s.kind {
            powertrain_parts::StorageKind::GasLiters => "L",
            powertrain_parts::StorageKind::BatteryKwh => "kWh",
        };
        text.push_str(&format!(
            "\n{} {} / {} {u} · {} {}",
            tr(l, "Speicher", "Store"),
            number(l, s.remaining),
            number(l, s.capacity),
            tr(
                l,
                "Arbeitszeit bei voller Füllung",
                "Full-store operating time"
            ),
            duration(l, s.full_work_seconds)
        ));
    }
    text.push_str(match p.compatibility.acoustic {
        powertrain_parts::AcousticKind::RoadFiringOrder => "\nFiring Order (RPM / load)",
        powertrain_parts::AcousticKind::Hover => "\nHover",
        powertrain_parts::AcousticKind::Propeller => "\nPropeller",
        powertrain_parts::AcousticKind::ElectricShip => "\nElectric",
    });
    text
}
fn quote_text(l: LocalLanguage, q: &Quote) -> String {
    let mut line = format!(
        "{} {}/3 · {}",
        tr(l, "Stufe", "Rank"),
        q.current_rank,
        part_status(l, q.status)
    );
    if let Some(price) = q.price {
        line.push_str(&format!(" · {}", number(l, price)));
    }
    if let Some((before, after)) = q.current.zip(q.proposed) {
        if q.target.part != Part::Tank {
            line.push_str(&format!(
                "\n{} → {} km/h",
                number(l, before.max_speed_m_s * 3.6),
                number(l, after.max_speed_m_s * 3.6)
            ));
        } else if let Some((b, a)) = before.storage.zip(after.storage) {
            let u = match a.kind {
                powertrain_parts::StorageKind::GasLiters => "L",
                powertrain_parts::StorageKind::BatteryKwh => "kWh",
            };
            line.push_str(&format!(
                "\n{} → {} {u} · {} {} {u}\n{} → {}",
                number(l, b.capacity),
                number(l, a.capacity),
                tr(l, "Rest unverändert", "Remaining unchanged"),
                number(l, a.remaining),
                duration(l, b.full_work_seconds),
                duration(l, a.full_work_seconds)
            ));
        }
    }
    line
}
fn garage_button(
    p: &mut ChildSpawnerCommands,
    key: String,
    text: String,
    act: GarageButton,
    enabled: bool,
    selected: bool,
    swatch: Option<Paint>,
) {
    let style = if selected {
        ButtonStyle::Selected
    } else {
        ButtonStyle::Secondary
    };
    let mut button = p.spawn((
        Button,
        act,
        WidgetKey(key),
        TabIndex(0),
        theme::button_node(style),
    ));
    if !enabled {
        button.insert(bevy::ui::InteractionDisabled);
    }
    button.with_children(|c| {
        if let Some(p) = swatch {
            let rgb = p.rgb().unwrap_or([225, 223, 214]);
            c.spawn((
                Node {
                    width: px(18.),
                    height: px(18.),
                    flex_shrink: 0.,
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(3.)),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(rgb[0], rgb[1], rgb[2])),
                BorderColor::all(INK),
            ));
        }
        theme::button_content(c, text, None, style);
    });
}
fn render_garage(p: &mut ChildSpawnerCommands, r: &GarageReport, l: LocalLanguage) {
    let k = &r.key;
    section_title(p, tr(l, "Fahrzeugwerkstatt", "Vehicle workshop"));
    card(p, |c| {
        theme::label_color(
            c,
            lock_reason(l, k.block),
            TypeRole::Caption,
            if k.block == GarageBlock::Available {
                INK
            } else {
                RUST
            },
        );
        if !k.ready {
            soft(
                c,
                tr(
                    l,
                    "Kaufdienst wartet auf die bestätigten Kampagnendaten.",
                    "Purchase service awaits confirmed campaign data.",
                ),
            );
        }
        let Some(id) = k.vehicle else {
            soft(
                c,
                tr(l, "Kaufe zuerst ein Fahrzeug.", "Buy a vehicle first."),
            );
            return;
        };
        c.spawn((Node {
            width: percent(100.),
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(5.),
            row_gap: px(5.),
            align_items: AlignItems::Center,
            ..default()
        },))
            .with_children(|row| {
                if let Some(prev) = k.previous {
                    garage_button(
                        row,
                        "garage:prev".into(),
                        "<".into(),
                        GarageButton::Select(prev),
                        !k.busy,
                        false,
                        None,
                    );
                }
                label(
                    row,
                    r.kind.map_or_else(
                        || format!("#{}", id.0),
                        |kind| machine_name(l, MachineName::Vehicle(kind, id)),
                    ),
                    TypeRole::Heading,
                );
                if let Some(next) = k.next {
                    garage_button(
                        row,
                        "garage:next".into(),
                        ">".into(),
                        GarageButton::Select(next),
                        !k.busy,
                        false,
                        None,
                    );
                }
            });
        c.spawn((
            Text::new(overview_text(l, r.current)),
            TextFont::from_font_size(15.),
            TextColor(INK),
            GarageMetric::Overview,
        ));
        if k.busy {
            soft(
                c,
                tr(
                    l,
                    "Warte auf Host-Bestätigung. Im Solo-Pausenmenü: Spiel fortsetzen.",
                    "Waiting for host confirmation. In solo pause: resume play.",
                ),
            );
        }
        if let Some(last) = &k.last {
            soft(c, last.clone());
        }
    });
    for q in &r.quotes {
        card(p, |c| {
            section_title(c, part_name(l, q.target.part));
            c.spawn((
                Text::new(quote_text(l, q)),
                TextFont::from_font_size(15.),
                TextColor(INK),
                GarageMetric::Part(q.target.part),
            ));
            garage_button(
                c,
                format!("garage:part:{:?}", q.target.part),
                tr(l, "Kaufen", "Purchase").into(),
                GarageButton::Buy(q.target),
                !k.busy && k.ready && q.status == Status::Ready,
                false,
                None,
            );
        });
    }
    let Some(id) = k.vehicle else {
        return;
    };
    card(p, |c| {
        section_title(c, tr(l, "Lackierung", "Paint"));
        soft(
            c,
            format!(
                "{}: {} · {}: {}",
                tr(l, "Installiert", "Installed"),
                pic_name(l, k.applied),
                tr(l, "Vorschau", "Preview"),
                pic_name(l, k.draft)
            ),
        );
        c.spawn((
            ResponsiveGroup {
                min_column_width: 105.,
            },
            ResponsiveGroup::node(),
        ))
        .with_children(|row| {
            for p in Paint::ALL {
                garage_button(
                    row,
                    format!("garage:paint:{p:?}"),
                    pic_name(l, p).into(),
                    GarageButton::Preview(p),
                    !k.busy,
                    p == k.draft,
                    Some(p),
                );
            }
        });
        soft(
            c,
            tr(
                l,
                "Lokale Vorschau auf dem echten Fahrzeug; keine Modell- oder Spielwertänderung.",
                "Local preview on the actual vehicle; no change to model or stats.",
            ),
        );
        garage_button(
            c,
            "garage:apply-paint".into(),
            tr(l, "Lackierung anwenden · gratis", "Apply paint · free").into(),
            GarageButton::Apply(id, k.draft),
            !k.busy && k.ready && k.block == GarageBlock::Available && k.applied != k.draft,
            false,
            None,
        );
        if r.kind.is_some_and(VehicleKind::is_worker) {
            soft(
                c,
                tr(
                    l,
                    "Wechselköpfe: separate Originalmodelle und Spielintegration ausstehend; kein Kauf.",
                    "Interchangeable heads: original art and game integration pending; no purchase.",
                ),
            );
        }
    });
}
pub(super) fn mount_garage(p: &mut ChildSpawnerCommands) {
    p.spawn((
        GarageBody::default(),
        Node {
            display: Display::None,
            width: percent(100.),
            min_width: px(0.),
            flex_shrink: 0.,
            flex_direction: FlexDirection::Column,
            row_gap: px(8.),
            ..default()
        },
    ));
}
fn garage_activate(
    event: On<Activate>,
    buttons: Query<&GarageButton, Without<bevy::ui::InteractionDisabled>>,
    mode: Option<Res<InputMode>>,
    game: Option<Res<State<GameState>>>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut state: ResMut<GarageSelection>,
    preview: Option<ResMut<LocalPaintPreview>>,
    writer: Option<MessageWriter<VehicleUpgradeIntent>>,
    mut signals: ResMut<UiSignals>,
) {
    if mode
        .as_deref()
        .is_none_or(|m| !matches!(*m, InputMode::Menu | InputMode::Shop))
        || game.as_ref().is_none_or(|s| *s.get() != GameState::Playing)
        || state.pending.is_some()
    {
        return;
    }
    let (Ok(button), Some(epoch)) = (buttons.get(event.entity), epoch) else {
        return;
    };
    if state.epoch != Some(epoch.0) {
        return;
    }
    let Some(mut preview) = preview else {
        return;
    };
    let command = match *button {
        GarageButton::Select(id) => {
            state.vehicle = Some(id);
            state.draft = None;
            state.last = None;
            preview.choice = None;
            signals.emit(UiSignal::Activate);
            return;
        }
        GarageButton::Preview(p) => {
            if let Some(id) = state.vehicle {
                state.draft = Some(p);
                preview.choice = Some((epoch.0, id, p));
                signals.emit(UiSignal::Activate);
            }
            return;
        }
        GarageButton::Buy(t) if state.vehicle == Some(t.vehicle) => {
            VehicleCustomizationCommand::BuyPart(t)
        }
        GarageButton::Apply(id, p) if state.vehicle == Some(id) && state.draft == Some(p) => {
            VehicleCustomizationCommand::Paint {
                vehicle: id,
                paint: p,
            }
        }
        _ => return,
    };
    if let Some(mut writer) = writer {
        state.next_token = state.next_token.wrapping_add(1).max(1);
        let token = state.next_token;
        state.pending = Some(token);
        state.last = None;
        writer.write(VehicleUpgradeIntent {
            command,
            epoch: epoch.0,
            token,
        });
        signals.emit(UiSignal::Activate);
    }
}
/// Maintains a separate stable native workshop subtree. Only meaningful quote,
/// status, selection or receipt changes remount controls; numeric labels update
/// in place. The pending token outlives the Pause page (Solo runs next on resume).
pub(super) fn refresh_garage(world: &mut World) {
    let targets = world
        .query::<(Entity, &GarageBody)>()
        .iter(world)
        .map(|(e, b)| (e, b.key.clone()))
        .collect::<Vec<_>>();
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
    let campaign = world.contains_resource::<crate::session::FrozenCampaignProfile>();
    let open = !targets.is_empty()
        && campaign
        && world
            .get_resource::<InputMode>()
            .is_some_and(|m| matches!(*m, InputMode::Menu | InputMode::Shop));
    let Some(mut selection) = world.remove_resource::<GarageSelection>() else {
        return;
    };
    if selection.epoch != Some(epoch) {
        selection.epoch = Some(epoch);
        selection.vehicle = None;
        selection.draft = None;
        selection.pending = None;
        selection.last = None;
    }
    if let Some(token) = selection.pending
        && let Some(result) = world
            .get_resource_mut::<VehicleUpgradeOutcomes>()
            .and_then(|mut o| o.take(token, epoch))
    {
        selection.pending = None;
        selection.last = Some(result);
        selection.draft = None;
        if let Some(mut p) = world.get_resource_mut::<LocalPaintPreview>() {
            p.choice = None;
        }
    }
    if !open {
        // A profile/snapshot or menu departure must not leave interactive old
        // campaign controls in a surviving root UI subtree.
        for (entity, old) in &targets {
            if old.is_some() {
                let mut queue = CommandQueue::default();
                {
                    let mut cmd = Commands::new(&mut queue, world);
                    cmd.entity(*entity)
                        .despawn_children()
                        .insert(GarageBody::default());
                }
                queue.apply(world);
                if let Some(mut n) = world.get_mut::<Node>(*entity) {
                    n.display = Display::None;
                }
            }
        }
        if let Some(mut p) = world.get_resource_mut::<LocalPaintPreview>() {
            p.choice = None;
        }
        selection.draft = None;
        world.insert_resource(selection);
        return;
    }
    let lang = world
        .get_resource::<Preferences>()
        .map_or(LocalLanguage::default(), |p| p.language);
    let report = garage_capture(world, &selection, lang);
    if selection.vehicle != report.key.vehicle {
        selection.vehicle = report.key.vehicle;
        selection.draft = None;
        if let Some(mut p) = world.get_resource_mut::<LocalPaintPreview>() {
            p.choice = None;
        }
    }
    world.insert_resource(selection);
    for (entity, old) in targets {
        if old.as_ref() != Some(&report.key) {
            let mut queue = CommandQueue::default();
            {
                let mut cmd = Commands::new(&mut queue, world);
                cmd.entity(entity)
                    .despawn_children()
                    .insert(GarageBody {
                        key: Some(report.key.clone()),
                    })
                    .with_children(|p| render_garage(p, &report, lang));
            }
            queue.apply(world);
            if let Some(mut n) = world.get_mut::<Node>(entity) {
                n.display = Display::Flex;
            }
        }
    }
    let mut labels = world.query::<(&GarageMetric, &mut Text)>();
    for (metric, mut text) in labels.iter_mut(world) {
        let next = match *metric {
            GarageMetric::Overview => overview_text(lang, report.current),
            GarageMetric::Part(p) => report
                .quotes
                .iter()
                .find(|q| q.target.part == p)
                .map_or_else(String::new, |q| quote_text(lang, q)),
        };
        if text.0 != next {
            text.0 = next;
        }
    }
}

#[cfg(test)]
mod garage_ui_tests {
    use super::*;
    #[test]
    fn e132_e133_garage_native_ui_exact_quotes_and_disabled_real_missing_proof() {
        let (mut a, _cfg, id, _measurement) = upgrade_runtime::tests::scenario();
        let w = a.world_mut();
        let epoch = w.resource::<SnapshotEpoch>().0;
        let state = GarageSelection {
            epoch: Some(epoch),
            vehicle: Some(id),
            ..default()
        };
        let report = garage_capture(w, &state, LocalLanguage::De);
        assert_eq!(report.key.block, GarageBlock::ProofMissing);
        assert!(report.current.is_some());
        assert_eq!(report.quotes.len(), 3);
        let q = report
            .quotes
            .iter()
            .find(|q| q.target.part == Part::Motor)
            .unwrap();
        assert_eq!(q.status, Status::GarageLocked);
        assert!(q.price.is_some_and(|p| p > 0.));
        assert!(q.proposed.is_some());
        assert_eq!(
            report
                .quotes
                .iter()
                .find(|q| q.target.part == Part::Tank)
                .unwrap()
                .status,
            Status::Incompatible
        );
        // Actual native button/entity hierarchy; no render/GPU claim.
        let mut queue = CommandQueue::default();
        {
            let mut cmd = Commands::new(&mut queue, w);
            cmd.spawn(Node::default())
                .with_children(|c| render_garage(c, &report, LocalLanguage::De));
        }
        queue.apply(w);
        let q = w
            .query::<(&GarageButton, Has<bevy::ui::InteractionDisabled>)>()
            .iter(w)
            .filter(|(b, _)| matches!(b, GarageButton::Buy(_) | GarageButton::Apply(..)))
            .map(|(_, disabled)| disabled)
            .collect::<Vec<_>>();
        assert_eq!(q.len(), 4);
        assert!(q.iter().all(|d| *d));
        assert!(w.query::<&Text>().iter(w).any(|t| {
            t.0.contains("Werkstattmodell/Kollision noch nicht bestätigt")
        }));
        assert_eq!(
            lock_reason(LocalLanguage::En, report.key.block),
            "Workshop model/collision not verified yet."
        );
    }
}
