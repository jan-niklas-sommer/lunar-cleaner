//! Host-only E123 production observer; no wallet, gameplay, Save or wire owner.
use crate::{
    automation::robots::Robots,
    balancing::{Balancing, strata::MaterialId},
    economy::{ledger::Ledger, volume::VolumeReceipt},
    input::InputMode,
    planet::{excavation::VolumeDelta, ice::IceWorld},
    session::{Players, Role, SimSet, SnapshotEpoch, TICK_HZ, TickThaw, TickVolume, types::*},
    vehicles::fleet::{Driver, Fleet},
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const HZ: u64 = TICK_HZ as u64;
const RECENT_SECONDS: usize = 120;
const LONG_MINUTES: usize = 120;
const TRACKED_ACTORS: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    SquareMetres,
    CubicMetres,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amounts {
    pub direct: f64,
    pub remainder: f64,
    pub direct_money: f64,
    pub remainder_money: f64,
    pub bonus_money: f64,
}
impl Amounts {
    pub fn money(self) -> f64 {
        self.direct_money + self.remainder_money + self.bonus_money
    }
    pub fn removed(self) -> f64 {
        self.direct + self.remainder
    }
    fn add(&mut self, b: Self) {
        self.direct += b.direct;
        self.remainder += b.remainder;
        self.direct_money += b.direct_money;
        self.remainder_money += b.remainder_money;
        self.bonus_money += b.bonus_money;
    }
    fn valid(self) -> bool {
        [
            self.direct,
            self.remainder,
            self.direct_money,
            self.remainder_money,
            self.bonus_money,
            self.money(),
            self.removed(),
        ]
        .into_iter()
        .all(|v| v.is_finite() && v >= 0.)
    }
    fn productive(self) -> bool {
        self.removed() > 0.
    }
}

/// Same numerical intent as E101's compensated accounting: tiny receipts
/// must not disappear merely because a long-running total is already large.
/// No rounding, credit or balance change occurs in the observer.
#[derive(Clone, Debug, Default)]
struct RunningAmounts {
    sum: [f64; 5],
    carry: [f64; 5],
}
impl RunningAmounts {
    fn add(&mut self, a: Amounts) -> Amounts {
        let v = [
            a.direct,
            a.remainder,
            a.direct_money,
            a.remainder_money,
            a.bonus_money,
        ];
        let mut out = [0.; 5];
        for i in 0..5 {
            let old = self.sum[i];
            let next = old + v[i];
            self.carry[i] += if old.abs() >= v[i].abs() {
                (old - next) + v[i]
            } else {
                (v[i] - next) + old
            };
            self.sum[i] = next;
            out[i] = next + self.carry[i];
        }
        Amounts {
            direct: out[0],
            remainder: out[1],
            direct_money: out[2],
            remainder_money: out[3],
            bonus_money: out[4],
        }
    }
}
#[derive(Clone, Debug, Default)]
struct RateBins {
    current_second: u64,
    current: Amounts,
    previous: Amounts,
}
impl RateBins {
    fn record(&mut self, second: u64, a: Amounts) {
        if second > self.current_second {
            self.previous = if second == self.current_second + 1 {
                self.current
            } else {
                Amounts::default()
            };
            self.current = Amounts::default();
            self.current_second = second;
        }
        self.current.add(a);
    }
    fn last_complete_second(&self, elapsed_ticks: u64) -> Amounts {
        let next = elapsed_ticks / HZ;
        if next == self.current_second && next != 0 {
            self.previous
        } else if next == self.current_second + 1 {
            self.current
        } else {
            Amounts::default()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ActorStats {
    pub amounts: Amounts,
    /// Largest *confirmed cause batch in one tick*, not a guessed projectile.
    pub largest_direct_batch: f64,
    pub largest_income_batch: f64,
    /// Only actual production ticks for connected people / owned machines.
    pub productive_ticks: u64,
    pub idle_ticks: u64,
    rates: RateBins,
    running: RunningAmounts,
}
impl ActorStats {
    fn add(&mut self, a: Amounts, second: u64) {
        self.amounts = self.running.add(a);
        self.largest_direct_batch = self.largest_direct_batch.max(a.direct);
        self.largest_income_batch = self.largest_income_batch.max(a.money());
        self.rates.record(second, a);
    }
    fn present(&mut self, active: bool) {
        if active {
            self.productive_ticks = self.productive_ticks.saturating_add(1);
        } else {
            self.idle_ticks = self.idle_ticks.saturating_add(1);
        }
    }
    pub fn work_s(&self) -> f64 {
        self.productive_ticks as f64 / HZ as f64
    }
    pub fn idle_s(&self) -> f64 {
        self.idle_ticks as f64 / HZ as f64
    }
    /// Last completed simulation-second in the exact displayed unit.
    pub fn per_second(&self, elapsed_ticks: u64) -> Amounts {
        self.rates.last_complete_second(elapsed_ticks)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HistorySpan {
    /// Half-open observed simulation tick interval.
    pub from_tick: u64,
    pub to_tick: u64,
    pub amounts: Amounts,
    pub credited_income: f64,
    pub productive_ticks: u64,
}
impl HistorySpan {
    fn append(&mut self, b: Self) {
        self.to_tick = b.to_tick;
        self.amounts.add(b.amounts);
        self.credited_income += b.credited_income;
        self.productive_ticks += b.productive_ticks;
    }
}
#[derive(Clone, Debug, Default)]
struct History {
    pub recent: VecDeque<HistorySpan>,
    pub archive: VecDeque<HistorySpan>,
    pub open: HistorySpan,
}
impl History {
    fn record(&mut self, tick: u64, a: Amounts, credited: f64) {
        if tick == self.open.to_tick {
            self.open.append(HistorySpan {
                from_tick: tick,
                to_tick: tick + 1,
                amounts: a,
                credited_income: credited,
                productive_ticks: u64::from(a.productive()),
            });
        }
        if self.open.to_tick % HZ == 0 {
            self.recent.push_back(self.open);
            self.open = HistorySpan {
                from_tick: tick + 1,
                to_tick: tick + 1,
                ..default()
            };
        }
        while self.recent.len() > RECENT_SECONDS {
            let oldest = self.recent.pop_front().unwrap();
            let minute = oldest.from_tick / (HZ * 60);
            if let Some(tail) = self
                .archive
                .back_mut()
                .filter(|s| s.from_tick / (HZ * 60) == minute)
            {
                tail.append(oldest);
            } else {
                self.archive.push_back(oldest);
            }
            if self.archive.len() > LONG_MINUTES {
                self.archive.pop_front();
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Before {
    epoch: u64,
    earned: f64,
    completed: u32,
    removed: f64,
    receipt_seq: Option<u64>,
    unit: Unit,
}
#[derive(Resource, Default, Debug)]
pub struct ProductionStats {
    epoch: Option<u64>,
    before: Option<Before>,
    pub unit: Unit,
    pub elapsed_ticks: u64,
    pub baseline_earned: f64,
    pub account_earned: f64,
    pub account_balance: f64,
    pub team: ActorStats,
    /// Disjoint contributions: hand tool/player, vehicle ID, robot ID or Dev.
    pub actors: BTreeMap<Cause, ActorStats>,
    /// Overflow preserves totals without inventing identities or idle seconds.
    pub other_actors: ActorStats,
    /// Separate personal view: own direct + machines actually driven that tick.
    /// Do not add these again to team. Helper/robot/Dev remain unattributed.
    pub players: BTreeMap<PlayerId, ActorStats>,
    pub rejected_ticks: u64,
    last_receipt: Option<u64>,
    history: History,
}
impl ProductionStats {
    /// Snapshot identity for presentation to avoid showing stale prior-round data.
    pub fn observed_epoch(&self) -> Option<u64> { self.epoch }

    pub fn recent_history(&self) -> &VecDeque<HistorySpan> {
        &self.history.recent
    }
    pub fn minute_history(&self) -> &VecDeque<HistorySpan> {
        &self.history.archive
    }
    pub fn current_history(&self) -> HistorySpan {
        self.history.open
    }
    /// Receipt amounts can exceed actual credited cents until the original E101
    /// floating carry is booked. Also exposes any skipped/unobserved tick instead
    /// of pretending to have lifetime personal attribution after reload.
    pub fn account_difference(&self) -> f64 {
        self.account_earned - self.baseline_earned - self.team.amounts.money()
    }
    fn baseline(&mut self, b: Before, ledger: &Ledger) {
        *self = Self {
            epoch: Some(b.epoch),
            unit: b.unit,
            baseline_earned: ledger.earned,
            account_earned: ledger.earned,
            account_balance: ledger.money,
            last_receipt: b.receipt_seq,
            ..default()
        };
    }
    fn actor(&mut self, cause: Cause) -> &mut ActorStats {
        if self.actors.contains_key(&cause) || self.actors.len() < TRACKED_ACTORS {
            self.actors.entry(cause).or_default()
        } else {
            &mut self.other_actors
        }
    }
}

fn close(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-10 + 2e-9 * a.abs().max(b.abs())
}
fn close_counter(actual: f64, expected: f64, base: f64) -> bool {
    actual.is_finite()
        && expected.is_finite()
        && base.is_finite()
        && ((actual - expected).abs()
            <= 1e-10 + 64. * f64::EPSILON * base.abs().max(expected.abs()))
}
type Rows = BTreeMap<Cause, Amounts>;

fn volume_rows(deltas: &[VolumeDelta], r: &VolumeReceipt) -> Option<(Amounts, Rows)> {
    let mut rows = Rows::new();
    let mut completions = BTreeMap::new();
    let mut materials: BTreeMap<Cause, [(f64, f64); 8]> = BTreeMap::new();
    let mut unique = BTreeSet::new();
    for d in deltas {
        if !unique.insert((d.hex, d.cause)) {
            return None;
        }
        if d.completed && completions.insert(d.hex, d.cause).is_some() {
            return None;
        }
        let local = materials.entry(d.cause).or_default();
        for m in MaterialId::ALL {
            let a = d.direct_m3(m);
            let b = d.auto_m3(m);
            if !a.is_finite() || a < 0. || !b.is_finite() || b < 0. {
                return None;
            }
            local[m.index()].0 += a;
            local[m.index()].1 += b;
        }
    }
    let mut team = Amounts {
        direct_money: r.direct_money,
        remainder_money: r.auto_money,
        bonus_money: r.bonus_money,
        ..default()
    };
    for m in MaterialId::ALL {
        let i = m.index();
        let receipt = r.materials[i];
        let direct: f64 = materials.values().map(|v| v[i].0).sum();
        let rest: f64 = materials.values().map(|v| v[i].1).sum();
        if !close(direct, receipt.direct_m3) || !close(rest, receipt.auto_m3) {
            return None;
        }
        if (direct == 0. && receipt.direct_money != 0.) || (rest == 0. && receipt.auto_money != 0.)
        {
            return None;
        }
        team.direct += receipt.direct_m3;
        team.remainder += receipt.auto_m3;
        // E101 has already computed the money including caps/rare materials.
        // Distribute that *actual* receipt quantity and cash by confirmed
        // per-cause material weights, never a second independent price table.
        for (&cause, v) in &materials {
            let (a, b) = v[i];
            let row = rows.entry(cause).or_default();
            if direct > 0. {
                row.direct += receipt.direct_m3 * (a / direct);
                row.direct_money += receipt.direct_money * (a / direct);
            }
            if rest > 0. {
                row.remainder += receipt.auto_m3 * (b / rest);
                row.remainder_money += receipt.auto_money * (b / rest);
            }
        }
    }
    if r.completed.len() != completions.len() {
        return None;
    }
    for &(h, bonus) in &r.completed {
        let cause = completions.remove(&h)?;
        rows.entry(cause).or_default().bonus_money += bonus;
    }
    validate_rows(team, rows)
}
fn validate_rows(team: Amounts, rows: Rows) -> Option<(Amounts, Rows)> {
    let mut total = Amounts::default();
    for v in rows.values() {
        if !v.valid() {
            return None;
        }
        total.add(*v);
    }
    (team.valid()
        && close(team.direct, total.direct)
        && close(team.remainder, total.remainder)
        && close(team.direct_money, total.direct_money)
        && close(team.remainder_money, total.remainder_money)
        && close(team.bonus_money, total.bonus_money))
    .then_some((team, rows))
}

fn legacy_rows(
    thaw: &[ThawDelta],
    values: &Balancing,
    prior_completed: u32,
    ledger: &Ledger,
    prior: Before,
    removed: f64,
) -> Option<(Amounts, Rows)> {
    let mut rows = Rows::new();
    let mut completions = BTreeMap::new();
    for d in thaw {
        if !d.direct_m2.is_finite() || d.direct_m2 < 0. || !d.auto_m2.is_finite() || d.auto_m2 < 0.
        {
            return None;
        }
        if d.completed && completions.insert(d.hex, d.cause).is_some() {
            return None;
        }
        let a = rows.entry(d.cause).or_default();
        a.direct += d.direct_m2;
        a.remainder += d.auto_m2;
        a.direct_money += d.direct_m2 * values.wirtschaft.geld_pro_m2;
        if values.wirtschaft.restflaeche_bezahlen {
            a.remainder_money += d.auto_m2 * values.wirtschaft.geld_pro_m2;
        }
    }
    if prior_completed.checked_add(u32::try_from(completions.len()).ok()?)? != ledger.completed {
        return None;
    }
    for (i, cause) in completions.into_values().enumerate() {
        rows.entry(cause).or_default().bonus_money += values.wirtschaft.bonus_grundwert
            + f64::from(prior_completed + u32::try_from(i).ok()?) * values.wirtschaft.bonus_anstieg;
    }
    let mut team = Amounts::default();
    for a in rows.values() {
        team.add(*a);
    }
    if !close_counter(removed - prior.removed, team.removed(), prior.removed)
        || !close_counter(ledger.earned - prior.earned, team.money(), prior.earned)
    {
        return None;
    }
    validate_rows(team, rows)
}

fn snapshot(ice: &IceWorld, ledger: &Ledger, epoch: u64) -> Before {
    let (unit, removed, receipt_seq) = ice.volume().map_or_else(
        || (Unit::SquareMetres, ice.total_thawed_m2(), None),
        |v| (Unit::CubicMetres, v.removed_m3(), v.accounting.last_seq()),
    );
    Before {
        epoch,
        earned: ledger.earned,
        completed: ledger.completed,
        removed,
        receipt_seq,
        unit,
    }
}

fn observing(role: Role, mode: Option<&InputMode>) -> bool {
    role != Role::Guest && !(role == Role::Solo && mode == Some(&InputMode::Menu))
}
fn before_tick(
    role: Res<Role>,
    mode: Option<Res<InputMode>>,
    epoch: Res<SnapshotEpoch>,
    ledger: Res<Ledger>,
    ice: Res<IceWorld>,
    mut stats: ResMut<ProductionStats>,
) {
    if !observing(*role, mode.as_deref()) {
        stats.before = None;
        return;
    }
    let current = snapshot(&ice, &ledger, epoch.0);
    if stats.epoch != Some(epoch.0) || stats.unit != current.unit {
        stats.baseline(current, &ledger);
    }
    stats.before = Some(current);
}

fn personal_owner(cause: Cause, fleet: Option<&Fleet>) -> Option<PlayerId> {
    match cause {
        Cause::Player(p) => Some(p),
        Cause::Vehicle(id) => match fleet?.all.get(&id)?.driver {
            Some(Driver::Player(p)) => Some(p),
            _ => None,
        },
        _ => None,
    }
}
fn present_cause(
    cause: Cause,
    players: Option<&Players>,
    fleet: Option<&Fleet>,
    robots: Option<&Robots>,
) -> bool {
    match cause {
        Cause::Player(id) => players.and_then(|p| p.get(id)).is_some_and(|p| p.connected),
        Cause::Vehicle(id) => fleet.is_some_and(|f| f.all.contains_key(&id)),
        Cause::Robot(id) => robots.is_some_and(|r| r.all.contains_key(&id)),
        Cause::Dev => false,
    }
}

fn after_tick(
    role: Res<Role>,
    mode: Option<Res<InputMode>>,
    epoch: Res<SnapshotEpoch>,
    ledger: Res<Ledger>,
    ice: Res<IceWorld>,
    values: Res<Balancing>,
    volume: Res<TickVolume>,
    thaw: Res<TickThaw>,
    players: Option<Res<Players>>,
    fleet: Option<Res<Fleet>>,
    robots: Option<Res<Robots>>,
    mut stats: ResMut<ProductionStats>,
) {
    if !observing(*role, mode.as_deref()) {
        stats.before = None;
        return;
    }
    let Some(prior) = stats.before.take() else {
        return;
    }; // exactly one sample per advancing tick
    if prior.epoch != epoch.0 {
        return;
    }
    let now = snapshot(&ice, &ledger, epoch.0);
    if prior.unit != now.unit {
        return;
    }
    let data = if let Some(v) = ice.volume() {
        match &volume.receipt {
            Some(r)
                if prior.receipt_seq.is_some_and(|seq| r.seq <= seq)
                    || stats.last_receipt.is_some_and(|seq| r.seq <= seq) =>
            {
                (safe_no_change(prior, now)).then_some((Amounts::default(), Rows::new()))
            }
            Some(r)
                if now.receipt_seq == Some(r.seq)
                    && v.accounting.last_receipt.as_ref() == Some(r) =>
            {
                // A receipt's total can differ from f64 account increase by
                // E101's carried fractional representability. Do not book or
                // "fix" that carry here.
                if prior
                    .completed
                    .checked_add(u32::try_from(r.completed.len()).unwrap_or(u32::MAX))
                    != Some(now.completed)
                {
                    None
                } else {
                    stats.last_receipt = Some(r.seq);
                    volume_rows(&volume.deltas, r)
                }
            }
            None if safe_no_change(prior, now) => Some((Amounts::default(), Rows::new())),
            _ => None,
        }
    } else {
        legacy_rows(
            &thaw.0,
            &values,
            prior.completed,
            &ledger,
            prior,
            now.removed,
        )
    };
    let (team, rows) = data.unwrap_or_else(|| {
        stats.rejected_ticks = stats.rejected_ticks.saturating_add(1);
        (Amounts::default(), Rows::new())
    });
    let second = stats.elapsed_ticks / HZ;
    let tick = stats.elapsed_ticks;
    let credited = (ledger.earned - prior.earned).max(0.);
    stats.account_earned = ledger.earned;
    stats.account_balance = ledger.money;
    stats.team.add(team, second);
    stats.team.present(team.productive());
    for (cause, a) in &rows {
        stats.actor(*cause).add(*a, second);
    }
    let mut personal: BTreeMap<PlayerId, Amounts> = BTreeMap::new();
    for (&cause, a) in &rows {
        if let Some(p) = personal_owner(cause, fleet.as_deref()) {
            personal.entry(p).or_default().add(*a);
        }
    }
    for (id, a) in &personal {
        stats.players.entry(*id).or_default().add(*a, second);
    }
    // Keep individual roster bookkeeping bounded even with huge automation
    // fleets. All confirmed monetary/mass output still goes into team and
    // disjoint causes; untracked contributors go into the explicit overflow.
    if let Some(p) = players.as_deref() {
        for player in p.0.iter().filter(|p| p.connected) {
            stats.actor(Cause::Player(player.id));
            stats
                .players
                .entry(player.id)
                .or_default()
                .present(personal.get(&player.id).is_some_and(|a| a.productive()));
        }
    }
    let slots = TRACKED_ACTORS.saturating_sub(stats.actors.len());
    if let Some(f) = fleet.as_deref() {
        let additions: Vec<_> = f
            .all
            .keys()
            .map(|&id| Cause::Vehicle(id))
            .filter(|id| !stats.actors.contains_key(id))
            .take(slots)
            .collect();
        for id in additions {
            stats.actor(id);
        }
    }
    let slots = TRACKED_ACTORS.saturating_sub(stats.actors.len());
    if let Some(r) = robots.as_deref() {
        let additions: Vec<_> = r
            .all
            .keys()
            .map(|&id| Cause::Robot(id))
            .filter(|id| !stats.actors.contains_key(id))
            .take(slots)
            .collect();
        for id in additions {
            stats.actor(id);
        }
    }
    for (&cause, row) in &mut stats.actors {
        if present_cause(
            cause,
            players.as_deref(),
            fleet.as_deref(),
            robots.as_deref(),
        ) {
            row.present(rows.get(&cause).is_some_and(|v| v.productive()));
        }
    }
    stats.history.record(tick, team, credited);
    stats.elapsed_ticks = stats.elapsed_ticks.saturating_add(1);
}
fn safe_no_change(a: Before, b: Before) -> bool {
    a.receipt_seq == b.receipt_seq
        && a.completed == b.completed
        && a.earned == b.earned
        && a.removed == b.removed
}

/// Register once alongside LedgerPlugin/IcePlugin. Production scheduling uses
/// the existing paused/authority-gated SimSet chain, not a second local clock.
pub struct ProductionStatsPlugin;
impl Plugin for ProductionStatsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProductionStats>()
            .add_systems(FixedUpdate, before_tick.in_set(SimSet::Tools))
            .add_systems(FixedUpdate, after_tick.in_set(SimSet::AfterThaw));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        economy::ledger::LedgerPlugin,
        game::home_base::HomeBase,
        planet::{grid::PlanetGrid, ice::IcePlugin, patch::CELL_M, volume_round::VolumeRound},
        session::TickHits,
        tools::{
            breath,
            thermal::{pulse_hit, vehicle_hit},
            use_tool::travel,
        },
        vehicles::fleet::{VehicleKind, vehicle_supply_tests::vehicle},
    };
    use bevy::ecs::system::RunSystemOnce;

    fn fixture(values: Balancing, grid: PlanetGrid, ice: IceWorld) -> App {
        let mut a = App::new();
        let host = grid.center(HexId(0));
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                id,
                PlayerPose {
                    pos: host * grid.radius(),
                    look: host.any_orthonormal_vector(),
                },
            );
        }
        a.add_plugins((IcePlugin, LedgerPlugin, ProductionStatsPlugin))
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Tools,
                    SimSet::Thaw,
                    SimSet::Ledger,
                    SimSet::AfterThaw,
                )
                    .chain(),
            )
            .insert_resource(values)
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(players)
            .init_resource::<Fleet>()
            .init_resource::<Robots>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<TickVolume>()
            .insert_resource(Role::Host)
            .insert_resource(SnapshotEpoch(1));
        a
    }
    fn check_totals(stats: &ProductionStats, ledger: &Ledger) {
        let mut summed = stats.other_actors.amounts;
        for a in stats.actors.values() {
            summed.add(a.amounts);
        }
        assert!(close(summed.removed(), stats.team.amounts.removed()));
        assert!(close(summed.money(), stats.team.amounts.money()));
        assert!(close_counter(
            ledger.earned - stats.baseline_earned,
            stats.team.amounts.money(),
            ledger.earned
        ));
        assert_eq!(stats.account_balance, ledger.money);
        assert_eq!(stats.rejected_ticks, 0);
    }
    #[test]
    fn e123_actual_volume_two_simultaneous_receipts_replay_and_driver_switch() {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut strata = strata.unwrap();
        values.welt.radius_m = 12.;
        values.welt.hex_ziel_m2 = 100.;
        strata.relief.start_korridor_radius_m = 1.;
        strata.relief.start_uebergang_m = 2.;
        let profile = strata.freeze(WorldSeed(44), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let center = volume.relief.start_direction();
        let tangent = center.any_orthonormal_vector();
        let thermal = pulse_hit(&values, &volume.profile, "atem").unwrap();
        let radius = breath::pulse_radius_m(&values.werkzeuge["atem"])
            + CELL_M * std::f64::consts::FRAC_1_SQRT_2;
        let area = breath::pulse_area_m2(&values.werkzeuge["atem"]);
        let vehicle_thermal = vehicle_hit(&volume.profile, "unimog", area).unwrap();

        let hit = |cause, dir| SurfaceHit {
            cause,
            shape: HitShape::Disc {
                center: dir,
                radius_m: radius,
            },
            max_area_m2: Some(area),
            thermal: Some(thermal),
        };
        let d1 = travel(center, tangent, -0.43, grid.radius());
        let d2 = travel(center, tangent, 0.43, grid.radius());
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut a = fixture(values, grid, ice);
        let w = a.world_mut();
        let left = Cause::Player(PlayerId::HOST);
        let right = Cause::Player(PlayerId::GUEST);
        let mut simultaneous = false;
        for _ in 0..24 {
            w.resource_mut::<TickHits>().0 = vec![hit(left, d1), hit(right, d2)];
            w.run_schedule(FixedUpdate);
            let e = w.resource::<TickVolume>();
            if e.receipt.is_some()
                && e.deltas.iter().any(|d| d.cause == left)
                && e.deltas.iter().any(|d| d.cause == right)
            {
                simultaneous = true;
                break;
            }
        }
        assert!(
            simultaneous,
            "no real same-tick receipt for two direct causes"
        );
        let s = w.resource::<ProductionStats>();
        assert_eq!(s.unit, Unit::CubicMetres);
        assert!(s.actors[&left].amounts.direct > 0. && s.actors[&right].amounts.direct > 0.);
        check_totals(s, w.resource::<Ledger>());
        let original = s.team.amounts;
        // Exact old TickVolume (actual host receipt) is still present. Running
        // observer again without an actual authoritative removal must not create
        // new money or a new largest event.
        let record = s.team.largest_direct_batch;
        w.run_system_once(before_tick).unwrap();
        w.run_system_once(after_tick).unwrap();
        assert_eq!(w.resource::<ProductionStats>().team.amounts, original);
        assert_eq!(
            w.resource::<ProductionStats>().team.largest_direct_batch,
            record
        );
        // Guest role cannot collect replayed replicated feedback.
        w.insert_resource(Role::Guest);
        let elapsed = w.resource::<ProductionStats>().elapsed_ticks;
        w.run_system_once(before_tick).unwrap();
        w.run_system_once(after_tick).unwrap();
        assert_eq!(w.resource::<ProductionStats>().elapsed_ticks, elapsed);
        w.insert_resource(Role::Solo);
        w.insert_resource(InputMode::Menu);
        w.run_system_once(before_tick).unwrap();
        w.run_system_once(after_tick).unwrap();
        assert_eq!(
            w.resource::<ProductionStats>().elapsed_ticks,
            elapsed,
            "paused solo"
        );
        w.insert_resource(InputMode::Play);
        w.insert_resource(Role::Host);
        // A guest disconnect and ordinary rejoin leave the host epoch and
        // previous records intact. No disconnected-player idle time accrues.
        w.resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .connected = false;
        let idle = w.resource::<ProductionStats>().players[&PlayerId::GUEST].idle_ticks;
        w.resource_mut::<TickHits>().0.clear();
        w.run_schedule(FixedUpdate);
        assert_eq!(
            w.resource::<ProductionStats>().players[&PlayerId::GUEST].idle_ticks,
            idle
        );
        w.resource_mut::<Players>()
            .get_mut(PlayerId::GUEST)
            .unwrap()
            .connected = true;
        // Simulate ordinary machine receipt ownership changing at the exact
        // tick. The amounts themselves still come from IcePlugin/E101.
        let id = VehicleId(7);
        let mut machine = vehicle(VehicleKind::Unimog, center * 12.);
        machine.id = id;
        machine.driver = Some(Driver::Player(PlayerId::HOST));
        w.resource_mut::<Fleet>().all.insert(id, machine);
        let cause = Cause::Vehicle(id);
        let produce = |w: &mut World, dir| {
            for _ in 0..24 {
                let mut offer = hit(cause, dir);
                offer.thermal = Some(vehicle_thermal);
                w.resource_mut::<TickHits>().0 = vec![offer];
                w.run_schedule(FixedUpdate);
                if w.resource::<TickVolume>().receipt.is_some() {
                    return;
                }
            }
            panic!("machine did not produce confirmed volume");
        };
        let host_before = w.resource::<ProductionStats>().players[&PlayerId::HOST]
            .amounts
            .direct;
        let d3 = travel(center, tangent, 1.3, 12.);
        produce(w, d3);
        let host_driven = w.resource::<ProductionStats>().players[&PlayerId::HOST]
            .amounts
            .direct;
        assert!(host_driven > host_before);
        let machine_first = w.resource::<ProductionStats>().actors[&cause]
            .amounts
            .direct;
        w.resource_mut::<Fleet>().all.get_mut(&id).unwrap().driver = Some(Driver::Helper);
        produce(w, d3);
        let s = w.resource::<ProductionStats>();
        assert_eq!(s.players[&PlayerId::HOST].amounts.direct, host_driven);
        assert!(s.actors[&cause].amounts.direct > machine_first);
        check_totals(s, w.resource::<Ledger>());
        // New loaded epoch baselines the existing accounting rather than
        // re-enrolling the historical last receipt as a new record.
        w.resource_mut::<SnapshotEpoch>().0 += 1;
        w.run_system_once(before_tick).unwrap();
        w.run_system_once(after_tick).unwrap();
        let s = w.resource::<ProductionStats>();
        assert_eq!(s.team.amounts, Amounts::default());
        assert_eq!(s.baseline_earned, w.resource::<Ledger>().earned);
    }

    #[test]
    fn e123_actual_legacy_area_and_bounded_history_keep_dimension() {
        let mut values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 4.;
        values.welt.hex_ziel_m2 = 12.;
        let grid = PlanetGrid::new(4., 12.);
        let ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        let center = grid.center(HexId(0));
        let mut a = fixture(values, grid, ice);
        let w = a.world_mut();
        w.resource_mut::<TickHits>().0 = vec![SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center,
                radius_m: 0.11,
            },
            max_area_m2: None,
            thermal: None,
        }];
        w.run_schedule(FixedUpdate);
        let s = w.resource::<ProductionStats>();
        assert_eq!(s.unit, Unit::SquareMetres);
        assert!(s.team.amounts.direct > 0.);
        check_totals(s, w.resource::<Ledger>());
        let removed = s.team.amounts.removed();
        let tick = s.elapsed_ticks;
        for _ in 0..10 {
            w.run_schedule(FixedUpdate);
        }
        let s = w.resource::<ProductionStats>();
        assert_eq!(s.team.amounts.removed(), removed);
        assert_eq!(s.elapsed_ticks, tick + 10);
        // No simulation tick during the solo pause: zero real-time samples
        // enter the history. Advancing ticks only come from the SimSet chain.
        let mut history = History::default();
        let elapsed = (RECENT_SECONDS as u64 + LONG_MINUTES as u64 * 60 + 100) * HZ;
        for t in 0..elapsed {
            history.record(
                t,
                Amounts {
                    direct: 1.,
                    direct_money: 2.,
                    ..default()
                },
                2.,
            );
        }
        assert_eq!(history.recent.len(), RECENT_SECONDS);
        assert_eq!(history.archive.len(), LONG_MINUTES);
        assert_eq!(history.open.from_tick, elapsed);
        assert!(
            history
                .archive
                .iter()
                .chain(&history.recent)
                .all(|s| { s.amounts.direct == (s.to_tick - s.from_tick) as f64 })
        );
    }

    #[test]
    fn e123_actual_e101_bonus_and_unpaid_remainder_belong_to_completion_cause() {
        use crate::economy::volume::VolumeAccounting;
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let q = |m: MaterialId, n: u128| {
            let mut a = [0; 8];
            a[m.index()] = n;
            a
        };
        let delta =
            |hex: u32, p: PlayerId, m: MaterialId, initial, removed, direct, auto, completed| {
                VolumeDelta {
                    hex: HexId(hex),
                    cause: Cause::Player(p),
                    initial_mm_cells: q(m, initial),
                    hex_removed_mm_cells: q(m, removed),
                    direct_mm_cells: q(m, direct),
                    auto_mm_cells: q(m, auto),
                    reference_cell_area_m2: 0.000625,
                    completed,
                }
            };
        for rest in [false, true] {
            profile.strata.rest_bezahlen = rest;
            let mut account = VolumeAccounting::default();
            let mut ledger = Ledger::default();
            let prior = delta(
                2,
                PlayerId::HOST,
                MaterialId::Crystal,
                10000,
                9700,
                9700,
                0,
                false,
            );
            account
                .book(&mut ledger, 1, &[prior], &values, &profile)
                .unwrap()
                .unwrap();
            let deltas = [
                delta(
                    2,
                    PlayerId::GUEST,
                    MaterialId::Crystal,
                    10000,
                    10000,
                    100,
                    200,
                    true,
                ),
                delta(
                    1,
                    PlayerId::HOST,
                    MaterialId::Snow,
                    1000,
                    1000,
                    1000,
                    0,
                    true,
                ),
            ];
            let r = account
                .book(&mut ledger, 2, &deltas, &values, &profile)
                .unwrap()
                .unwrap();
            let (team, rows) = volume_rows(&deltas, &r).unwrap();
            let guest = rows[&Cause::Player(PlayerId::GUEST)];
            assert!(close(
                guest.bonus_money,
                values.wirtschaft.bonus_grundwert + values.wirtschaft.bonus_anstieg
            ));
            assert!(guest.remainder > 0.);
            assert_eq!(guest.remainder_money > 0., rest);
            assert!(close(team.money(), r.total_money()));
            assert!(close(team.remainder_money, r.auto_money));
            assert!(volume_rows(&deltas[..1], &r).is_none());
        }
    }

    #[test]
    fn e123_rate_bins_and_compensated_sums_do_not_lose_small_receipts() {
        let mut row = ActorStats::default();
        row.add(
            Amounts {
                direct_money: 1e16,
                ..default()
            },
            0,
        );
        for _ in 0..4 {
            row.add(
                Amounts {
                    direct_money: 0.5,
                    ..default()
                },
                0,
            );
        }
        assert_eq!(row.amounts.direct_money, 1e16 + 2.);
        let mut bins = ActorStats::default();
        bins.add(
            Amounts {
                direct: 2.,
                direct_money: 3.,
                ..default()
            },
            0,
        );
        assert_eq!(bins.per_second(HZ).direct, 2.);
        bins.add(
            Amounts {
                direct: 7.,
                ..default()
            },
            1,
        );
        assert_eq!(bins.per_second(HZ).direct, 2.);
        assert_eq!(bins.per_second(2 * HZ).direct, 7.);
        assert_eq!(bins.per_second(3 * HZ).direct, 0.);
    }
}
