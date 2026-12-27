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
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc,atomic::{AtomicBool, Ordering}},
    thread::{self,JoinHandle},
};
use crate::{planet::{grid::PlanetGrid, relief::ReliefWorld, strata::StrataWorld, volume_round::VolumeRound},
    game::home_base::HomeBase, session::{ReplicateAppExt,mode::ModeRecord}};

const HZ: u64 = TICK_HZ as u64;
const RECENT_SECONDS: usize = 120;
const LONG_MINUTES: usize = 120;
const TRACKED_ACTORS: usize = 512;
const MARK_LIMIT:usize=64;
const WIRE_ACTORS:usize=32;
const REPORT_VERSION:u16=1;
const REPORT_MAX_LAG:u64=3*HZ;
const RECONCILE_FIELDS:usize=256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[default]
    SquareMetres,
    CubicMetres,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
#[derive(Resource, Default, Debug, Clone, Serialize, Deserialize)]
pub struct ProductionStats {
    epoch: Option<u64>,
    #[serde(skip)]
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
    personal_history: BTreeMap<PlayerId,History>,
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
    pub fn recent_for(&self, player:Option<PlayerId>)->Option<&VecDeque<HistorySpan>>{
        match player{None=>Some(&self.history.recent),Some(p)=>self.personal_history.get(&p).map(|h|&h.recent)}
    }
    pub fn minute_count_for(&self, player:Option<PlayerId>)->usize{
        match player{None=>self.history.archive.len(),Some(p)=>self.personal_history.get(&p).map_or(0,|h|h.archive.len())}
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
    volume_rows_with_geology(deltas,r,None)
}
fn volume_rows_with_geology(deltas:&[VolumeDelta],r:&VolumeReceipt,geology:Option<&crate::economy::geology_income::GeologyReceipt>)->Option<(Amounts,Rows)>{
    use crate::economy::geology_income::{eligible_cause,billable_cause};
    if geology.is_some_and(|g|g.seq!=r.seq){return None;}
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
        // Preserve the actual distinct geology payment by eligible cause;
        // raw per-material mass weights alone would hand a share of the
        // research premium to Dev/environment in a mixed receipt.
        let eligible: f64=materials.iter().filter(|(cause,_)|eligible_cause(**cause)).map(|(_,v)|v[i].0).sum();
        let billed_direct:f64=materials.iter().filter(|(c,_)|billable_cause(**c)).map(|(_,v)|v[i].0).sum();
        let billed_auto:f64=materials.iter().filter(|(c,_)|billable_cause(**c)).map(|(_,v)|v[i].1).sum();
        let natural_direct:f64=materials.iter().filter(|(c,_)|!billable_cause(**c)).map(|(_,v)|v[i].0).sum();
        let natural_auto:f64=materials.iter().filter(|(c,_)|!billable_cause(**c)).map(|(_,v)|v[i].1).sum();
        let (base_money,premium)=if let Some(g)=geology{
            let proof=g.materials[i];
            let(nd,na)=g.natural_m3(m);let(bd,ba)=g.billed_m3(m);
            if !close(nd,natural_direct)||!close(na,natural_auto)||!close(bd,billed_direct)||!close(ba,billed_auto)
                ||!close(proof.eligible_m3,eligible)||!close(proof.direct_m3,direct)||!close(proof.auto_m3,rest)
                ||!close(proof.direct_base+proof.premium,receipt.direct_money)||!close(proof.auto_base,receipt.auto_money)
                ||!proof.direct_base.is_finite()||proof.direct_base<0.||!proof.premium.is_finite()||proof.premium<0.||(eligible==0.&&proof.premium!=0.){return None;}
            (proof.direct_base,proof.premium)
        }else{if natural_direct!=0.||natural_auto!=0.{return None;}(receipt.direct_money,0.)};
        if (billed_direct==0.&&base_money!=0.)||(billed_auto==0.&&receipt.auto_money!=0.){return None;}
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
                if billable_cause(cause)&&billed_direct>0.{row.direct_money+=base_money*(a/billed_direct);}
                if premium>0. && eligible_cause(cause){row.direct_money+=premium*(a/eligible);}
            }
            if rest > 0. {
                row.remainder += receipt.auto_m3 * (b / rest);
                if billable_cause(cause)&&billed_auto>0.{row.remainder_money+=receipt.auto_money*(b/billed_auto);}
            }
        }
    }
    if r.completed.len() != completions.len() {
        return None;
    }
    let natural_completed=completions.values().filter(|&&c|!billable_cause(c)).count();
    if natural_completed!=geology.map_or(0,|g|g.natural_completed() as usize){return None;}
    for &(h, bonus) in &r.completed {
        let cause = completions.remove(&h)?;
        if !billable_cause(cause)&&bonus!=0.{return None;}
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
        Cause::Dev | Cause::Natural(_) => false,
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
                    if let Some(income)=v.geology_income.as_ref(){
                        income.latest_for(r.seq).and_then(|g|volume_rows_with_geology(&volume.deltas,r,Some(g)))
                    }else{volume_rows(&volume.deltas,r)}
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
    // Shared observation time; disconnected players have zero contribution,
    // but their separate productive/idle durations only count while connected.
    for p in [PlayerId::HOST,PlayerId::GUEST]{
        let a=personal.get(&p).copied().unwrap_or_default();
        stats.personal_history.entry(p).or_default().record(tick,a,a.money());
    }
    stats.elapsed_ticks = stats.elapsed_ticks.saturating_add(1);
}
fn safe_no_change(a: Before, b: Before) -> bool {
    a.receipt_seq == b.receipt_seq
        && a.completed == b.completed
        && a.earned == b.earned
        && a.removed == b.removed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum MarkerKind {
    Tool,
    Expansion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Marker {
    pub(crate) tick: u64,
    pub(crate) kind: MarkerKind,
}
/// View-level bounded annotations from actual host equipment state changes.
/// Not a second simulation observer, no income or volume bookkeeping here.
#[derive(Resource, Default, Clone, Debug)]
pub struct ProductionMarkers {
    pub(crate) epoch: Option<u64>,
    tick: u64,
    tools: BTreeMap<PlayerId, String>,
    owned: Option<(usize, usize)>,
    stages: BTreeMap<VehicleId, (u8, u8)>,
    pub(crate) recent: VecDeque<Marker>,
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

/// Immutable geometry/mass field index; leaves are regenerated using the
/// exact E96 clipped-cell denominator, never a sampled planet estimate.
#[derive(Clone)]
struct ExactField {
    mass:[u128;8],
    cell_area:f64,
}
struct RemainingIndex {
    fields:Vec<ExactField>,
    nodes:Vec<f64>,
    leaf:usize,
    // Reconcile current paid rows in bounded batches after background result.
    cursor:usize,
    confirmed:Option<u64>,
}
impl RemainingIndex {
    fn build(profile:crate::balancing::strata::WorldProfile,home:HomeBase,expected:usize,
        cancel:&AtomicBool)->Result<Self,String>{
        let grid=PlanetGrid::new(profile.radius_m,profile.hex_ziel_m2);
        if grid.len()!=expected || expected==0 || expected>100_000 {return Err("E124 invalid frozen grid size".into());}
        let relief=ReliefWorld::new(&profile,&grid,&home)?;
        let strata=StrataWorld::new(&profile)?;
        let baseline=strata.baseline(&grid,&relief);
        let leaf=expected.next_power_of_two();
        let mut nodes=vec![0.;leaf*2];
        let mut fields=Vec::with_capacity(expected);
        for id in grid.ids(){
            if cancel.load(Ordering::Acquire){return Err("E124 canceled".into());}
            let initial=baseline.initial_field(id);
            if initial.cells==0{return Err("E124 generated field has no counted cell".into());}
            let cell_area=grid.area_m2(id)/initial.cells as f64;
            let mm=initial.mm_cells.iter().try_fold(0u128,|a,&b|a.checked_add(b)).ok_or("E124 mass overflow")?;
            if !cell_area.is_finite()||cell_area<=0.||mm>u128::from(initial.cells)*u128::from(u32::MAX-1){
                return Err("E124 invalid actual field denominator".into());
            }
            nodes[leaf+id.0 as usize]=mm as f64*cell_area/1000.;
            fields.push(ExactField{mass:initial.mm_cells,cell_area});
        }
        for i in (1..leaf).rev(){nodes[i]=nodes[i*2]+nodes[i*2+1];}
        if !nodes[1].is_finite(){return Err("E124 nonfinite global mass".into());}
        Ok(Self{fields,nodes,leaf,cursor:0,confirmed:None})
    }
    fn update(&mut self,hex:HexId,round:&VolumeRound)->Result<(),String>{
        let i=hex.0 as usize;
        let f=self.fields.get(i).ok_or("E124 unknown paid field")?;
        let mm=if let Some(p)=round.accounting.fields().get(&hex){
            if p.initial_mm_cells!=f.mass || p.reference_cell_area_m2.to_bits()!=f.cell_area.to_bits(){
                return Err("E124 real paid ledger baseline disagrees".into());
            }
            f.mass.iter().zip(p.paid_mm_cells).try_fold(0u128,|a,(&b,c)|b.checked_sub(c).and_then(|v|a.checked_add(v)))
                .ok_or("E124 invalid paid mass")?
        }else{f.mass.iter().sum::<u128>()};
        let mut n=self.leaf+i;
        self.nodes[n]=mm as f64*f.cell_area/1000.;
        while n>1{n/=2;self.nodes[n]=self.nodes[2*n]+self.nodes[2*n+1];}
        Ok(())
    }
    fn apply_tick(&mut self,round:&VolumeRound,tick:&TickVolume)->Result<(),String>{
        let now=round.accounting.last_seq();
        let previous=self.confirmed;
        if previous!=now{
            // A real missed receipt requires a complete bounded reconcile.
            // Never retain an apparently known but stale denominator.
            if tick.receipt.as_ref().is_some_and(|r|Some(r.seq)==now &&
                round.accounting.last_receipt.as_ref()==Some(r) &&
                previous.unwrap_or(0).checked_add(1)==now && !tick.deltas.is_empty()) {
                for hex in tick.deltas.iter().map(|d|d.hex).collect::<BTreeSet<_>>() {self.update(hex,round)?;}
            } else {
                self.cursor=0;
            }
        }
        // Every pre-existing paid row, including those in a loaded save, is
        // reconciled exactly once. New receipt edits update previously visited
        // and not-yet visited leaves alike. No full map scan per frame.
        let end=(self.cursor+RECONCILE_FIELDS).min(self.fields.len());
        while self.cursor<end{self.update(HexId(self.cursor as u32),round)?;self.cursor+=1;}
        self.confirmed=now;
        Ok(())
    }
    fn known(&self,floor:Option<u64>)->Option<f64>{
        (self.cursor==self.fields.len() && self.confirmed==floor && self.nodes[1].is_finite()
            && self.nodes[1]>=0.).then_some(self.nodes[1])
    }
}
struct DenominatorJob {
    epoch:u64,
    canceled:Arc<AtomicBool>,
    handle:JoinHandle<Result<RemainingIndex,String>>,
}
#[derive(Resource,Default)]
pub struct RemainingVolume {
    epoch:Option<u64>,
    job:Option<DenominatorJob>,
    index:Option<RemainingIndex>,
    failed:bool,
    known:Option<f64>,
    revision:u64,
}
impl Drop for RemainingVolume{
    fn drop(&mut self){if let Some(job)=&self.job {job.canceled.store(true,Ordering::Release);}}
}
fn refresh_remaining(
    role:Res<Role>,epoch:Res<SnapshotEpoch>,grid:Option<Res<PlanetGrid>>,
    home:Option<Res<HomeBase>>,ice:Option<Res<IceWorld>>,tick:Option<Res<TickVolume>>,mut cache:ResMut<RemainingVolume>,
){
    let volume=ice.as_deref().and_then(IceWorld::volume);
    let target=if *role!=Role::Guest && volume.is_some() && grid.is_some() && home.is_some() && tick.is_some(){Some(epoch.0)}else{None};
    if cache.epoch!=target{
        if let Some(j)=&cache.job{j.canceled.store(true,Ordering::Release);}
        cache.epoch=target;cache.index=None;cache.failed=false;cache.known=None;cache.revision=cache.revision.wrapping_add(1);
    }
    if cache.job.as_ref().is_some_and(|j|j.handle.is_finished()){
        let j=cache.job.take().unwrap();
        let result=j.handle.join();
        if Some(j.epoch)==target && !j.canceled.load(Ordering::Acquire){
            match result{Ok(Ok(index))=>cache.index=Some(index),_=>{cache.failed=true;warn!("E124 exact remaining denominator unavailable");}}
        }
    }
    let Some(target)=target else{return};
    let round=volume.unwrap();let tick=tick.as_deref().unwrap();
    if cache.index.is_none() && cache.job.is_none() && !cache.failed{
        let profile=round.profile.clone();let home=home.as_deref().unwrap().clone();
        let expected=grid.as_deref().unwrap().len();
        let canceled=Arc::new(AtomicBool::new(false));let flag=canceled.clone();
        match thread::Builder::new().name("e124-exact-denominator".into()).spawn(move||RemainingIndex::build(profile,home,expected,&flag)){
            Ok(handle)=>cache.job=Some(DenominatorJob{epoch:target,canceled,handle}),
            Err(_)=>cache.failed=true,
        }
    }
    let known=if let Some(index)=&mut cache.index{
        match index.apply_tick(round,tick){
            Ok(())=>index.known(round.accounting.last_seq()),
            Err(e)=>{warn!("E124 fail closed: {e}");cache.failed=true;None}
        }
    }else{None};
    if cache.failed{cache.index=None;}
    if cache.known.is_some()!=known.is_some() {cache.revision=cache.revision.wrapping_add(1);}
    cache.known=known;
}
pub fn remaining_world(world:&World)->Option<f64>{
    let ice=world.get_resource::<IceWorld>()?;
    let grid=world.get_resource::<PlanetGrid>()?;
    if let Some(v)=ice.volume(){
        let cache=world.get_resource::<RemainingVolume>()?;
        let epoch=world.get_resource::<SnapshotEpoch>()?.0;
        if cache.epoch!=Some(epoch){return None;}
        cache.index.as_ref()?.known(v.accounting.last_seq())
    }else{Some((grid.total_area_m2()-ice.total_thawed_m2()).max(0.))}
}
pub fn remaining_revision(world:&World)->u64{world.get_resource::<RemainingVolume>().map_or(0,|r|r.revision)}

#[derive(Clone,Debug,Serialize,Deserialize)]
struct ReportData{
    version:u16,
    fingerprint:u64,
    seed:u64,
    mode:Option<[u8;16]>,
    confirmed_tick:u64,
    receipt:Option<u64>,
    stats:ProductionStats,
    remaining:Option<f64>,
    marks:VecDeque<Marker>,
}
fn valid_actor(a:&ActorStats,elapsed:u64)->bool{
    a.amounts.valid() && a.rates.current.valid() && a.rates.previous.valid()
        && a.rates.current_second<=elapsed/HZ
        && a.largest_direct_batch.is_finite() && a.largest_direct_batch>=0.
        && a.largest_income_batch.is_finite() && a.largest_income_batch>=0.
        && a.productive_ticks.saturating_add(a.idle_ticks)<=elapsed
        && a.running.sum.iter().chain(&a.running.carry).all(|v|v.is_finite())
}
fn valid_history(h:&History,elapsed:u64)->bool{
    if h.recent.len()>RECENT_SECONDS || h.archive.len()>LONG_MINUTES{return false}
    let mut previous=None;
    for s in h.archive.iter().chain(&h.recent).chain(std::iter::once(&h.open)){
        if s.from_tick>s.to_tick || s.to_tick>elapsed
            || previous.is_some_and(|p|p!=s.from_tick)
            || s.productive_ticks>s.to_tick-s.from_tick
            || !s.amounts.valid() || !s.credited_income.is_finite() || s.credited_income<0. {
            return false;
        }
        previous=Some(s.to_tick);
    }
    h.open.to_tick==elapsed
}
impl ReportData{
    fn valid(&self)->bool{
        let s=&self.stats;
        self.version==REPORT_VERSION && s.epoch.is_some() && self.confirmed_tick>0
            && s.unit==Unit::CubicMetres && s.elapsed_ticks>0 && s.elapsed_ticks<=self.confirmed_tick
            && s.rejected_ticks<=s.elapsed_ticks && s.last_receipt==self.receipt
            && [s.baseline_earned,s.account_earned,s.account_balance].into_iter().all(|n|n.is_finite()&&n>=0.)
            && s.account_earned>=s.baseline_earned
            && s.actors.len()<=WIRE_ACTORS && s.players.len()<=2 && s.personal_history.len()<=2
            && s.players.keys().chain(s.personal_history.keys()).all(|p|matches!(*p,PlayerId::HOST|PlayerId::GUEST))
            && valid_actor(&s.team,s.elapsed_ticks)
            && s.actors.values().chain(s.players.values()).all(|a|valid_actor(a,s.elapsed_ticks))
            && s.other_actors.amounts.valid()
            && valid_history(&s.history,s.elapsed_ticks)
            && s.personal_history.values().all(|h|valid_history(h,s.elapsed_ticks))
            && self.remaining.is_none_or(|v|v.is_finite()&&v>=0.)
            && self.marks.len()<=MARK_LIMIT && self.marks.iter().all(|m|m.tick<s.elapsed_ticks)
            && self.marks.iter().zip(self.marks.iter().skip(1)).all(|(a,b)|a.tick<=b.tick)
    }
}
/// Actual transient E103 report; saved world body excludes this registration.
/// Deserialization validates the complete bounded typed report BEFORE it can
/// enter the existing detached replication staging world.
#[derive(Resource,Default,Clone,Debug,Serialize)]
pub struct ProductionReportWire(Option<ReportData>);
/// Binds only a newly installed transient report to the current LOCAL
/// snapshot epoch. Host epoch values are intentionally never equated to
/// guest epoch counters. A new local epoch without fresh replicated bytes
/// is unavailable even if the same seed/profile was selected.
#[derive(Resource,Default)]
struct GuestReportBinding{
    epoch:Option<u64>,
    change:Option<bevy::ecs::change_detection::Tick>,
}
fn bind_guest_report(role:Res<Role>,epoch:Res<SnapshotEpoch>,wire:Res<ProductionReportWire>,mut binding:ResMut<GuestReportBinding>){
    let change=wire.last_changed();
    if *role!=Role::Guest{
        binding.epoch=None;binding.change=Some(change);return;
    }
    if binding.change!=Some(change) {
        binding.epoch=wire.0.as_ref().map(|_|epoch.0);
        binding.change=Some(change);
    }else if binding.epoch!=Some(epoch.0){binding.epoch=None;}
}
impl<'de> Deserialize<'de> for ProductionReportWire{
    fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
        let value=Option::<ReportData>::deserialize(d)?;
        if value.as_ref().is_some_and(|v|!v.valid()){return Err(serde::de::Error::custom("E124 invalid bounded host report"));}
        Ok(Self(value))
    }
}
fn fingerprint(world:&World)->Option<u64>{
    let v=world.get_resource::<IceWorld>()?.volume()?;
    let home=world.get_resource::<HomeBase>()?;
    let bytes=postcard::to_stdvec(&(&v.profile,home.anchor,home.forward,home.radius_m)).ok()?;
    Some(crate::save::depth::checksum(&bytes))
}
fn mode_id(world:&World)->Option<[u8;16]>{world.get_resource::<ModeRecord>().map(|m|m.id().bytes())}
impl ProductionReportWire{
    /// Cheap gate used by page refresh: current replicated terrain/receipt,
    /// exact ModeRecord (where present), and confirmed simulation age.
    fn current<'a>(&'a self,world:&World)->Option<&'a ReportData>{
        if world.get_resource::<Role>()!=Some(&Role::Guest){return None}
        if world.get_resource::<crate::net::sync::NetStatus>().is_some_and(|s|!matches!(s,crate::net::sync::NetStatus::Connected)){
            return None;
        }
        let binding=world.get_resource::<GuestReportBinding>()?;
        let epoch=world.get_resource::<SnapshotEpoch>()?.0;
        if binding.epoch!=Some(epoch) || binding.change!=Some(world.get_resource_ref::<ProductionReportWire>()?.last_changed()){
            return None;
        }
        let p=self.0.as_ref()?;
        let v=world.get_resource::<IceWorld>()?.volume()?;
        if p.seed!=v.profile.seed.0 || p.mode!=mode_id(world)
            || p.confirmed_tick>v.simulation_tick || v.simulation_tick-p.confirmed_tick>REPORT_MAX_LAG
            || p.receipt>v.accounting.last_seq()
            || p.confirmed_tick==v.simulation_tick && p.receipt!=v.accounting.last_seq(){
            return None;
        }
        Some(p)
    }
    pub fn elapsed_for(&self,world:&World)->Option<u64>{Some(self.current(world)?.stats.elapsed_ticks)}
    pub fn ready_remaining(&self,world:&World)->bool{self.current(world).is_some_and(|p|p.remaining.is_some())}
    pub(crate) fn report<'a>(&'a self,world:&World)->Option<(&'a ProductionStats,Option<f64>,ProductionMarkers)>{
        let p=self.current(world)?;
        if fingerprint(world)!=Some(p.fingerprint){return None;}
        Some((&p.stats,p.remaining,ProductionMarkers{epoch:p.stats.epoch,tick:p.stats.elapsed_ticks,recent:p.marks.clone(),..default()}))
    }
}
fn publish_report(world:&mut World){
    if world.get_resource::<Role>()!=Some(&Role::Host){return}
    let (Some(s),Some(v))=(world.get_resource::<ProductionStats>(),world.get_resource::<IceWorld>().and_then(IceWorld::volume)) else{return};
    let epoch=world.get_resource::<SnapshotEpoch>().map(|e|e.0);
    if s.observed_epoch()!=epoch || s.elapsed_ticks==0 || s.last_receipt!=v.accounting.last_seq(){return}
    let remaining=remaining_world(world);
    if world.resource::<ProductionReportWire>().0.as_ref().is_some_and(|p|
        p.stats.epoch==epoch && p.stats.elapsed_ticks/HZ==s.elapsed_ticks/HZ
        && p.remaining.is_some()==remaining.is_some()){
        return;
    }
    let Some(fingerprint)=fingerprint(world) else{return};
    let mut stats=s.clone();
    stats.before=None;
    // Keep only display-relevant machine rows. Never truncate team, personal
    // metrics, histories or receipts; full fleet count is already replicated.
    let mut rows=stats.actors.iter().filter(|(c,_)|matches!(c,Cause::Vehicle(_)|Cause::Robot(_)))
        .map(|(c,a)|(*c,a.amounts.removed())).collect::<Vec<_>>();
    rows.sort_by(|a,b|b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    rows.truncate(WIRE_ACTORS);
    let allowed=rows.into_iter().map(|(c,_)|c).collect::<BTreeSet<_>>();
    stats.actors.retain(|c,_|allowed.contains(c));
    let marks=world.get_resource::<ProductionMarkers>().filter(|m|m.epoch==epoch).map(|m|m.recent.clone()).unwrap_or_default();
    let data=ReportData{version:REPORT_VERSION,fingerprint,seed:v.profile.seed.0,mode:mode_id(world),
        confirmed_tick:v.simulation_tick,receipt:v.accounting.last_seq(),stats,remaining,marks};
    if data.valid(){
        world.insert_resource(ProductionReportWire(Some(data)));
    }
}

/// Register once alongside LedgerPlugin/IcePlugin. Production scheduling uses
/// the existing paused/authority-gated SimSet chain, not a second local clock.
pub struct ProductionStatsPlugin;
impl Plugin for ProductionStatsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProductionStats>()
            .init_resource::<RemainingVolume>()
            .init_resource::<ProductionMarkers>()
            .init_resource::<GuestReportBinding>()
            .replicate_transient::<ProductionReportWire>("production_report_v1")
            .add_systems(PreUpdate,bind_guest_report)
            .add_systems(FixedUpdate, before_tick.in_set(SimSet::Tools))
            .add_systems(FixedUpdate, after_tick.in_set(SimSet::AfterThaw))
            .add_systems(FixedUpdate,(observe_markers,refresh_remaining,publish_report,bind_guest_report).chain()
                .after(SimSet::AfterThaw).before(SimSet::Output));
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
    fn e124_exact_generated_remaining_and_confirmed_transient_guest_report(){
        use crate::{session::Replication,save::format_v4::VolumeSave};
        use std::{time::{Duration,Instant},sync::atomic::AtomicBool};
        let (mut values,strata)=Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut strata=strata.unwrap();
        values.welt.radius_m=12.;values.welt.hex_ziel_m2=100.;
        strata.relief.start_korridor_radius_m=1.;strata.relief.start_uebergang_m=2.;
        let profile=strata.freeze(WorldSeed(44),&values.welt).unwrap();
        let grid=PlanetGrid::new(profile.radius_m,profile.hex_ziel_m2);
        let home=HomeBase::preview(&grid,&values.homebase);
        let volume=VolumeRound::new(profile.clone(),&grid,&home).unwrap();
        let exact=RemainingIndex::build(profile.clone(),home.clone(),grid.len(),&AtomicBool::new(false)).unwrap();
        let initial: f64={
            let baseline=volume.strata.baseline(&grid,&volume.relief);
            grid.ids().map(|h|{
                let f=baseline.initial_field(h);
                f.mm_cells.iter().sum::<u128>() as f64*(grid.area_m2(h)/f.cells as f64)/1000.
            }).sum()
        };
        assert!(close(exact.nodes[1],initial)&&initial>0.);
        let thermal=pulse_hit(&values,&profile,"atem").unwrap();
        let radius=breath::pulse_radius_m(&values.werkzeuge["atem"])+CELL_M*std::f64::consts::FRAC_1_SQRT_2;
        let area=breath::pulse_area_m2(&values.werkzeuge["atem"]);
        let hit=SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:volume.relief.start_direction(),radius_m:radius},max_area_m2:Some(area),thermal:Some(thermal)};
        let mut ice=IceWorld::new(&grid,values.welt.abschluss_prozent);ice.install_volume(volume);
        let mut host=fixture(values.clone(),grid.clone(),ice);
        host.insert_resource(home.clone());
        let w=host.world_mut();
        // Actual FixedUpdate observer, actual E97/E101 receipts, real worker.
        for _ in 0..64{
            w.resource_mut::<TickHits>().0=vec![hit];w.run_schedule(FixedUpdate);
            if w.resource::<IceWorld>().volume().unwrap().accounting.last_seq().is_some(){break}
        }
        let deadline=Instant::now()+Duration::from_secs(8);
        while remaining_world(w).is_none(){
            assert!(Instant::now()<deadline,"actual denominator worker did not finish");
            w.run_system_once(refresh_remaining).unwrap();thread::sleep(Duration::from_millis(4));
        }
        let remaining=remaining_world(w).unwrap();
        let v=w.resource::<IceWorld>().volume().unwrap();
        assert!(v.accounting.last_seq().is_some()&&remaining<initial&&remaining>0.);
        let baseline=v.strata.baseline(&grid,&v.relief);
        let independent:f64=grid.ids().map(|h|{
            let f=baseline.initial_field(h);let p=v.accounting.fields().get(&h);
            let residual=f.mm_cells.iter().enumerate().map(|(i,&a)|a-p.map_or(0,|p|p.paid_mm_cells[i])).sum::<u128>();
            residual as f64*(grid.area_m2(h)/f.cells as f64)/1000.
        }).sum();
        assert!(close(remaining,independent));
        publish_report(w);
        assert!(w.resource::<ProductionReportWire>().0.as_ref().is_some_and(|r|r.remaining==Some(remaining)));
        let states=Replication::encode_all(w);
        let report_blob=states.iter().find(|b|b.key=="production_report_v1").unwrap().clone();
        assert!(report_blob.data.len()<128*1024);
        assert!(Replication::encode_persistent(w).iter().all(|b|b.key!="production_report_v1"));
        let v=w.resource::<IceWorld>().volume().unwrap();
        let saved=VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap();
        let mut guest_v=VolumeRound::new(profile,&grid,&home).unwrap();
        guest_v.excavation=saved.stage_generated_excavation(&grid,&guest_v).unwrap();
        guest_v.accounting=saved.accounting;guest_v.simulation_tick=saved.simulation_tick;
        let mut guest_ice=IceWorld::new(&grid,values.welt.abschluss_prozent);guest_ice.install_volume(guest_v);
        let mut guest=fixture(values,grid,guest_ice);
        guest.insert_resource(home).insert_resource(Role::Guest).insert_resource(SnapshotEpoch(99));
        let g=guest.world_mut();
        let prepared=Replication::prepare_changes(g,&[report_blob.clone()]).unwrap();
        Replication::install_changes(g,prepared);
        g.run_system_once(bind_guest_report).unwrap();
        let wire=g.resource::<ProductionReportWire>();let (observed,rem,_)=wire.report(g).unwrap();
        assert_eq!(rem,Some(remaining));
        assert_eq!(observed.team.amounts,w.resource::<ProductionStats>().team.amounts);
        assert!(observed.players[&PlayerId::HOST].amounts.direct>0.);
        assert_eq!(observed.players[&PlayerId::GUEST].amounts.direct,0.);
        assert_eq!(g.resource::<ProductionStats>().elapsed_ticks,0,"guest never collects host receipts locally");
        let mut bad=wire.clone();bad.0.as_mut().unwrap().version=99;
        let malformed=StateBlob{key:report_blob.key.clone(),data:postcard::to_stdvec(&bad).unwrap()};
        assert!(Replication::prepare_changes(g,&[malformed]).is_err());
        g.resource_mut::<SnapshotEpoch>().0+=1;
        assert!(g.resource::<ProductionReportWire>().report(g).is_none());
        let next=Replication::prepare_changes(g,&[report_blob.clone()]).unwrap();
        Replication::install_changes(g,next);g.run_system_once(bind_guest_report).unwrap();
        assert!(g.resource::<ProductionReportWire>().report(g).is_some());
        g.resource_mut::<IceWorld>().volume_mut().unwrap().simulation_tick+=REPORT_MAX_LAG+1;
        assert!(g.resource::<ProductionReportWire>().report(g).is_none());
        println!("E124 exact generated m3 initial={initial:.6} remaining={remaining:.6}; real transient {} bytes and stale guest rejected",report_blob.data.len());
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
    fn e128_geology_production_exact_team_and_dev_source_attribution(){
        use crate::economy::{volume::VolumeAccounting,research::{fixture_research,ResearchNode,ResearchTrack},geology_income::GeologyIncome};
        let(values,strata)=Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile=strata.unwrap().freeze(WorldSeed(42),&values.welt).unwrap();
        let config=crate::balancing::campaign::CampaignSettings::parse_fragment(include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")).unwrap();
        let research=fixture_research(&[ResearchNode::new(ResearchTrack::Geology,1)]);
        let q=|n|{let mut a=[0;8];a[MaterialId::Ice.index()]=n;a};
        let delta=|cause,direct,auto,completed|VolumeDelta{hex:HexId(0),cause,initial_mm_cells:q(10000),hex_removed_mm_cells:q(10000),direct_mm_cells:q(direct),auto_mm_cells:q(auto),reference_cell_area_m2:0.000625,completed};
        let rows=[delta(Cause::Player(PlayerId::HOST),4900,0,false),delta(Cause::Dev,4900,200,true)];
        let mut account=VolumeAccounting::default();let mut wallet=Ledger::default();let mut audit:Option<GeologyIncome>=None;
        let receipt=account.book_with_geology(&mut wallet,1,&rows,&values,&profile,&mut audit,Some(&config),Some(&research)).unwrap().unwrap();
        let proof=audit.as_ref().unwrap().latest_for(receipt.seq).unwrap();
        let (team,by_cause)=volume_rows_with_geology(&rows,&receipt,Some(proof)).unwrap();
        let m=proof.materials[MaterialId::Ice.index()];let p=by_cause[&Cause::Player(PlayerId::HOST)];let dev=by_cause[&Cause::Dev];
        assert!(m.premium>0.&&close(p.direct_money,m.direct_base*0.5+m.premium));
        assert!(close(dev.direct_money,m.direct_base*0.5));assert!(close(dev.remainder_money,receipt.auto_money));assert!(close(dev.bonus_money,receipt.bonus_money));
        assert!(close(team.money(),receipt.total_money()));assert!(close(team.money(),wallet.earned));
        let mut invalid=proof.clone();invalid.materials[MaterialId::Ice.index()].eligible_m3*=0.5;
        assert!(volume_rows_with_geology(&rows,&receipt,Some(&invalid)).is_none());
    }

    #[test]
    fn e202_nature_physical_team_progress_without_income_or_personal_credit(){
        use crate::{economy::{volume::VolumeAccounting,research::{fixture_research,ResearchNode,ResearchTrack}},planet::reactions::{RegionId,SourceId}};
        let(values,strata)=Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();let profile=strata.unwrap().freeze(WorldSeed(42),&values.welt).unwrap();
        let config=crate::balancing::campaign::CampaignSettings::parse_fragment(include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")).unwrap();let research=fixture_research(&[ResearchNode::new(ResearchTrack::Geology,1)]);
        let m=MaterialId::Ice;let q=|x|{let mut a=[0u128;8];a[m.index()]=x;a};
        let player=Cause::Player(PlayerId::HOST);let natural=Cause::Natural(SourceId{region:RegionId(7),slot:0});let make=|c,d,a,completed|VolumeDelta{hex:HexId(0),cause:c,initial_mm_cells:q(10000),hex_removed_mm_cells:q(10000),direct_mm_cells:q(d),auto_mm_cells:q(a),reference_cell_area_m2:0.000625,completed};
        let rows=[make(player,1000,0,false),make(Cause::Dev,3000,0,false),make(natural,5800,200,true)];let mut wallet=Ledger::default();let mut account=VolumeAccounting::default();let mut audit=None;
        let receipt=account.book_with_geology(&mut wallet,1,&rows,&values,&profile,&mut audit,Some(&config),Some(&research)).unwrap().unwrap();let proof=audit.as_ref().unwrap().latest_for(receipt.seq).unwrap();
        assert!(volume_rows(&rows,&receipt).is_none());let(team,actors)=volume_rows_with_geology(&rows,&receipt,Some(proof)).unwrap();let n=actors[&natural];let p=actors[&player];let dev=actors[&Cause::Dev];
        let rate=profile.material(m).erloes_pro_m3;let expected=rows[0].direct_m3(m)*rate;let premium=proof.premium_for(m);
        assert!(close(n.direct,rows[2].direct_m3(m))&&close(n.remainder,rows[2].auto_m3(m)));assert_eq!(n.money(),0.);assert_eq!(personal_owner(natural,None),None);assert!(!present_cause(natural,None,None,None));
        assert!(close(p.direct_money,expected+premium));assert!(close(dev.direct_money,rows[1].direct_m3(m)*rate));assert!(close(team.money(),wallet.earned));assert_eq!(team.bonus_money,0.);
        assert!(close(team.direct,receipt.materials[m.index()].direct_m3));assert!(close(team.remainder,receipt.materials[m.index()].auto_m3));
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
