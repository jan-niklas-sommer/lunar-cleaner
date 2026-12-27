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
            .add_observer(select)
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
