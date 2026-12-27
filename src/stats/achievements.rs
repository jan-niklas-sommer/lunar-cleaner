//! E163 host-only observer of actual committed fictional game accounting.
//! No heat/hit logic, money, simulated achievements, account/Steam writes.
use crate::{
    balancing::strata::{MaterialId, ToolFamily},
    economy::volume::VolumeReceipt,
    planet::{ice::IceWorld, volume_round::VolumeRound},
    session::{
        Players, Role, SimSet, SnapshotEpoch, TickHits, TickVolume,
        mode::{ModeRecord, WorldMode},
        types::{Cause, PlayerId},
    },
    test_world::Context,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const VERSION: u16 = 1;
const MAX_BYTES: usize = 16 * 1024;
/// Supplied only by validated frozen expedition settings, not the current
/// local TOML on rejoin. Separate DTO preserves prior positional save bytes.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AchievementThresholds {
    pub mundgeruch_direct_m3: f64,
    pub final_max_covered_m2: f64,
}
impl AchievementThresholds {
    pub fn validate(self) -> Result<Self, String> {
        if [self.mundgeruch_direct_m3, self.final_max_covered_m2]
            .into_iter()
            .all(|v| v.is_finite() && v > 0.)
        {
            Ok(self)
        } else {
            Err("E163 invalid frozen achievement thresholds".into())
        }
    }
}
/// Stable catalog IDs, append new serial-encoded variants only. Existing art
/// keys are not award IDs; unsupported criteria remain explicitly locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AchievementId {
    Mundgeruch,
    LeichtUebertrieben,
    Breath,
    FirstVein,
    Coop,
    Fleet,
    Research,
    Orbit,
    Prestige,
}
impl AchievementId {
    pub const ALL: [Self; 9] = [
        Self::Mundgeruch,
        Self::LeichtUebertrieben,
        Self::Breath,
        Self::FirstVein,
        Self::Coop,
        Self::Fleet,
        Self::Research,
        Self::Orbit,
        Self::Prestige,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Mundgeruch => "campaign.mundgeruch",
            Self::LeichtUebertrieben => "campaign.leicht_uebertrieben",
            Self::Breath => "campaign.breath",
            Self::FirstVein => "campaign.first_vein",
            Self::Coop => "campaign.coop",
            Self::Fleet => "campaign.fleet",
            Self::Research => "campaign.research",
            Self::Orbit => "campaign.orbit",
            Self::Prestige => "campaign.prestige",
        }
    }
    pub const fn live_supported(self) -> bool {
        matches!(self, Self::Mundgeruch)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct StableAmount {
    sum: f64,
    carry: f64,
}
impl StableAmount {
    fn add(&mut self, v: f64) -> Result<(), String> {
        if !v.is_finite() || v < 0. {
            return Err("E163 invalid personal volume".into());
        }
        let n = self.sum + v;
        let e = if self.sum.abs() >= v.abs() {
            (self.sum - n) + v
        } else {
            (v - n) + self.sum
        };
        let c = self.carry + e;
        if !n.is_finite() || !c.is_finite() || !(n + c).is_finite() || n + c < self.value() {
            return Err("E163 personal volume overflow".into());
        }
        *self = Self { sum: n, carry: c };
        Ok(())
    }
    fn value(self) -> f64 {
        self.sum + self.carry
    }
    fn valid(self) -> bool {
        self.sum.is_finite()
            && self.carry.is_finite()
            && self.value().is_finite()
            && self.value() >= 0.
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwardReceipt {
    pub world: [u8; 16],
    pub player: PlayerId,
    pub id: AchievementId,
    pub serial: u64,
    pub volume_receipt: u64,
}
/// Closed, bounded authoritative per-world archive. Includes the threshold
/// values used by the host and the already consumed E101 receipt high-water.
/// Only trusted central save/host snapshot installation should decode this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AchievementSnapshot {
    version: u16,
    world: [u8; 16],
    thresholds: AchievementThresholds,
    receipt_floor: Option<u64>,
    revision: u64,
    breath: [StableAmount; 2],
    awards: Vec<AwardReceipt>,
}
fn player_index(p: PlayerId) -> Option<usize> {
    match p {
        PlayerId::HOST => Some(0),
        PlayerId::GUEST => Some(1),
        _ => None,
    }
}
impl AchievementSnapshot {
    fn fresh(record: &ModeRecord, thresholds: AchievementThresholds) -> Result<Self, String> {
        Ok(Self {
            version: VERSION,
            world: record.id().bytes(),
            thresholds: thresholds.validate()?,
            receipt_floor: None,
            revision: 0,
            breath: [StableAmount::default(); 2],
            awards: Vec::new(),
        })
    }
    pub fn world(&self) -> [u8; 16] {
        self.world
    }
    pub fn thresholds(&self) -> AchievementThresholds {
        self.thresholds
    }
    pub fn receipt_floor(&self) -> Option<u64> {
        self.receipt_floor
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn awards(&self) -> &[AwardReceipt] {
        &self.awards
    }
    pub fn unlock_floor(&self) -> u64 {
        self.awards.last().map_or(0, |r| r.serial)
    }
    pub fn breath_m3(&self, p: PlayerId) -> Option<f64> {
        player_index(p).map(|i| self.breath[i].value())
    }
    pub fn earned(&self, p: PlayerId, id: AchievementId) -> bool {
        self.awards.iter().any(|r| r.player == p && r.id == id)
    }
    fn validate(
        &self,
        record: &ModeRecord,
        thresholds: AchievementThresholds,
        receipt_floor: Option<u64>,
    ) -> Result<(), String> {
        if self.version != VERSION
            || self.world != record.id().bytes()
            || self.thresholds != thresholds.validate()?
            || self.receipt_floor != receipt_floor
            || self.awards.len() > 2
            || self.revision < self.awards.len() as u64
            || (self.receipt_floor.is_some() && self.revision == 0)
            || self.breath.iter().any(|b| !b.valid())
        {
            return Err(
                "E163 snapshot world, frozen thresholds, receipt floor or values do not match"
                    .into(),
            );
        }
        let mut ids = BTreeSet::new();
        for (i, r) in self.awards.iter().enumerate() {
            if r.world != self.world
                || r.id != AchievementId::Mundgeruch
                || player_index(r.player).is_none()
                || r.serial != (i + 1) as u64
                || Some(r.volume_receipt) > receipt_floor
                || !ids.insert(r.player)
                || i > 0 && r.volume_receipt < self.awards[i - 1].volume_receipt
            {
                return Err("E163 duplicate, unconfirmed or invalid award receipt".into());
            }
        }
        for (i, p) in [PlayerId::HOST, PlayerId::GUEST].into_iter().enumerate() {
            if (self.breath[i].value() >= thresholds.mundgeruch_direct_m3)
                != self.earned(p, AchievementId::Mundgeruch)
            {
                return Err("E163 unsupported earned badge or missing receipt".into());
            }
        }
        if self.receipt_floor.is_none()
            && (self.revision != 0
                || self.breath.iter().any(|b| b.value() != 0.)
                || !self.awards.is_empty())
        {
            return Err("E163 progress without committed baseline".into());
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let b = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        if b.len() > MAX_BYTES {
            return Err("E163 snapshot too large".into());
        }
        Ok(b)
    }
    pub fn decode(
        bytes: &[u8],
        record: &ModeRecord,
        thresholds: AchievementThresholds,
        receipt_floor: Option<u64>,
    ) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("E163 snapshot too large".into());
        }
        let (s, tail) = postcard::take_from_bytes::<Self>(bytes).map_err(|e| e.to_string())?;
        if !tail.is_empty() {
            return Err("E163 trailing snapshot bytes".into());
        }
        s.validate(record, thresholds, receipt_floor)?;
        Ok(s)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AchievementEligibility {
    Eligible,
    Freeplay,
    Sandbox,
    Developer,
    MissingThresholds,
    MissingMode,
    LockedOrigin,
    MissingBaseline,
    UnconfirmedGuest,
    #[default]
    NoWorld,
}
fn eligibility(
    record: Option<&ModeRecord>,
    ctx: Option<&Context>,
    thresholds: Option<AchievementThresholds>,
) -> AchievementEligibility {
    let Some(ctx) = ctx else {
        return AchievementEligibility::MissingMode;
    };
    if ctx.is_isolated() {
        return AchievementEligibility::Developer;
    }
    let Some(record) = record else {
        return AchievementEligibility::MissingMode;
    };
    match record.mode() {
        WorldMode::Freeplay => return AchievementEligibility::Freeplay,
        WorldMode::Sandbox => return AchievementEligibility::Sandbox,
        WorldMode::Campaign => {}
    }
    if !record.prospectively_eligible() {
        return AchievementEligibility::LockedOrigin;
    }
    if thresholds.is_none_or(|t| t.validate().is_err()) {
        return AchievementEligibility::MissingThresholds;
    }
    AchievementEligibility::Eligible
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Binding {
    world: [u8; 16],
    epoch: u64,
    role: Role,
}
#[derive(Clone, Copy, Debug)]
struct Before {
    binding: Binding,
    receipt_floor: Option<u64>,
}
/// One archive for this actual validated world; no parallel gameplay clock,
/// personal wallet, account-level assumptions, or startup unlocks.
#[derive(Resource, Default, Debug, Clone)]
pub struct AchievementState {
    binding: Option<Binding>,
    status: AchievementEligibility,
    archive: Option<AchievementSnapshot>,
    before: Option<Before>,
    live_awards: Vec<AwardReceipt>,
    pub rejected_receipts: u64,
}
impl AchievementState {
    pub fn status(&self) -> AchievementEligibility {
        self.status
    }
    pub fn snapshot(&self) -> Option<&AchievementSnapshot> {
        self.archive.as_ref()
    }
    pub fn world(&self) -> Option<[u8; 16]> {
        self.binding.map(|b| b.world)
    }
    pub fn epoch(&self) -> Option<u64> {
        self.binding.map(|b| b.epoch)
    }
    /// Ephemeral genuine awards from this live authority epoch ONLY, bounded
    /// to two; save/rejoin installs clear this list and never synthesize one.
    pub fn live_awards(&self) -> &[AwardReceipt] {
        &self.live_awards
    }
    /// Optional synchronous new-world hook for the central campaign setup.
    /// A guest or already committed world cannot synthesize a fresh baseline.
    pub fn start_fresh(
        &mut self,
        record: &ModeRecord,
        ctx: &Context,
        thresholds: AchievementThresholds,
        receipt_floor: Option<u64>,
        epoch: u64,
        role: Role,
    ) -> Result<(), String> {
        if role == Role::Guest
            || receipt_floor.is_some()
            || eligibility(Some(record), Some(ctx), Some(thresholds))
                != AchievementEligibility::Eligible
        {
            return Err("E163 not a fresh eligible authoritative world".into());
        }
        self.install_confirmed(
            AchievementSnapshot::fresh(record, thresholds)?,
            record,
            ctx,
            thresholds,
            None,
            epoch,
            role,
        )
    }
    /// Central validated save/host-snapshot hook. Explicit install, always
    /// silent, replaces old scope. Caller supplies actual frozen thresholds
    /// and matching authoritative accounting sequence for the same world.
    pub fn install_confirmed(
        &mut self,
        snapshot: AchievementSnapshot,
        record: &ModeRecord,
        ctx: &Context,
        thresholds: AchievementThresholds,
        receipt_floor: Option<u64>,
        epoch: u64,
        role: Role,
    ) -> Result<(), String> {
        snapshot.validate(record, thresholds, receipt_floor)?;
        self.binding = Some(Binding {
            world: record.id().bytes(),
            epoch,
            role,
        });
        self.archive = Some(snapshot);
        self.before = None;
        self.live_awards.clear();
        self.status = eligibility(Some(record), Some(ctx), Some(thresholds));
        Ok(())
    }
    /// Only call from already validated host-authoritative live replication.
    /// A guest cannot use local delta/clock to create progress. Earlier or
    /// incompatible, rollback, fake/replayed notices are rejected atomically.
    pub fn apply_guest_live(
        &mut self,
        snapshot: AchievementSnapshot,
        notices: &[AwardReceipt],
        record: &ModeRecord,
        ctx: &Context,
        thresholds: AchievementThresholds,
        confirmed_floor: Option<u64>,
        epoch: u64,
    ) -> Result<(), String> {
        if self.binding
            != Some(Binding {
                world: record.id().bytes(),
                epoch,
                role: Role::Guest,
            })
            || eligibility(Some(record), Some(ctx), Some(thresholds))
                != AchievementEligibility::Eligible
        {
            return Err("E163 no eligible guest baseline".into());
        }
        snapshot.validate(record, thresholds, confirmed_floor)?;
        let old = self
            .archive
            .as_ref()
            .ok_or("E163 no confirmed guest archive")?;
        if snapshot.receipt_floor < old.receipt_floor
            || snapshot.revision < old.revision
            || snapshot.revision == old.revision && snapshot != *old
            || !snapshot.awards.starts_with(&old.awards)
            || [0, 1]
                .into_iter()
                .any(|i| snapshot.breath[i].value() < old.breath[i].value())
            || notices.len() > 2
        {
            return Err("E163 stale guest archive".into());
        }
        let mut seen = BTreeSet::new();
        for r in notices {
            if !seen.insert(r.serial) || !snapshot.awards.contains(r) {
                return Err("E163 invalid explicit guest notice".into());
            }
        }
        let floor = old.unlock_floor();
        for r in notices.iter().filter(|r| r.serial > floor) {
            if !self.live_awards.contains(r) {
                self.live_awards.push(*r);
            }
        }
        self.archive = Some(snapshot);
        self.status = AchievementEligibility::Eligible;
        Ok(())
    }
    fn synchronize(
        &mut self,
        record: Option<&ModeRecord>,
        ctx: Option<&Context>,
        thresholds: Option<AchievementThresholds>,
        floor: Option<u64>,
        epoch: Option<u64>,
        role: Option<Role>,
        has_volume: bool,
    ) {
        let status = eligibility(record, ctx, thresholds);
        let Some((r, e, role)) = record
            .zip(epoch)
            .zip(role)
            .map(|((r, e), role)| (r, e, role))
            .filter(|_| has_volume)
        else {
            self.binding = None;
            self.archive = None;
            self.before = None;
            self.live_awards.clear();
            self.status = if has_volume {
                if status == AchievementEligibility::Eligible {
                    AchievementEligibility::MissingBaseline
                } else {
                    status
                }
            } else {
                AchievementEligibility::NoWorld
            };
            return;
        };
        let next = Binding {
            world: r.id().bytes(),
            epoch: e,
            role,
        };
        if self.binding != Some(next) {
            self.binding = Some(next);
            self.archive = None;
            self.before = None;
            self.live_awards.clear();
        }
        self.status = status;
        if status != AchievementEligibility::Eligible {
            self.before = None;
            return;
        }
        let t = thresholds.unwrap();
        if self
            .archive
            .as_ref()
            .is_some_and(|s| s.thresholds != t || s.world != next.world)
        {
            self.archive = None;
            self.live_awards.clear();
        }
        if role == Role::Guest {
            if self
                .archive
                .as_ref()
                .is_none_or(|a| a.receipt_floor > floor)
            {
                self.status = AchievementEligibility::UnconfirmedGuest;
            }
            return;
        }
        if self.archive.is_none() && floor.is_none() {
            self.archive = AchievementSnapshot::fresh(r, t).ok();
        }
        if self
            .archive
            .as_ref()
            .is_none_or(|a| a.receipt_floor != floor)
        {
            self.status = AchievementEligibility::MissingBaseline;
            self.before = None;
        }
    }
    fn begin(&mut self, floor: Option<u64>) {
        self.before = if self.status == AchievementEligibility::Eligible {
            self.binding
                .filter(|b| b.role != Role::Guest)
                .map(|binding| Before {
                    binding,
                    receipt_floor: floor,
                })
        } else {
            None
        };
    }
    fn observe(
        &mut self,
        record: &ModeRecord,
        ctx: &Context,
        thresholds: AchievementThresholds,
        round: &VolumeRound,
        tick: &TickVolume,
        hits: &TickHits,
        players: &Players,
        epoch: u64,
        role: Role,
    ) -> Result<Vec<AwardReceipt>, String> {
        let Some(before) = self.before.take() else {
            return Ok(Vec::new());
        };
        if role == Role::Guest
            || record.rules().seed() != round.profile.seed
            || record.rules().generator() != Some(round.profile.strata.generator_version)
            || before.binding
                != (Binding {
                    world: record.id().bytes(),
                    epoch,
                    role,
                })
            || eligibility(Some(record), Some(ctx), Some(thresholds))
                != AchievementEligibility::Eligible
        {
            return Ok(Vec::new());
        }
        let Some(r) = tick.receipt.as_ref() else {
            if round.accounting.last_seq() != before.receipt_floor {
                self.status = AchievementEligibility::MissingBaseline;
                return Err("E163 unobserved receipt".into());
            }
            return Ok(Vec::new());
        };
        if Some(r.seq) <= before.receipt_floor {
            return Ok(Vec::new());
        }
        let old = self.archive.as_ref().ok_or("E163 missing baseline")?;
        if old.receipt_floor != before.receipt_floor
            || old.thresholds != thresholds
            || round.accounting.last_seq() != Some(r.seq)
            || round.accounting.last_receipt.as_ref() != Some(r)
        {
            self.status = AchievementEligibility::MissingBaseline;
            return Err("E163 not the current committed accounting receipt".into());
        }
        let mut next = old.clone();
        next.receipt_floor = Some(r.seq);
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or("E163 revision overflow")?;
        // Validation failure does not count or later replay mass. E101 has
        // confirmed this high-water; consume it even if metadata is ambiguous.
        let counts = accepted_breath(round, tick, hits, players, r);
        let counts = match counts {
            Ok(v) => v,
            Err(e) => {
                self.archive = Some(next);
                self.rejected_receipts = self.rejected_receipts.saturating_add(1);
                return Err(e);
            }
        };
        let mut new = Vec::new();
        for (p, value) in counts {
            let i = player_index(p).ok_or("E163 invalid player")?;
            if next.earned(p, AchievementId::Mundgeruch) {
                continue;
            }
            next.breath[i].add(value)?;
            if next.breath[i].value() >= thresholds.mundgeruch_direct_m3 {
                let award = AwardReceipt {
                    world: next.world,
                    player: p,
                    id: AchievementId::Mundgeruch,
                    serial: next.unlock_floor() + 1,
                    volume_receipt: r.seq,
                };
                next.awards.push(award);
                new.push(award);
            }
        }
        next.validate(record, thresholds, Some(r.seq))?;
        self.archive = Some(next);
        self.live_awards.extend(new.iter().copied());
        Ok(new)
    }
}
fn close(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-10 + 2e-9 * a.abs().max(b.abs())
}
/// Only generic already-confirmed account deltas from E97/E101. The source
/// does not attribute mixed tool families to individual mm-cells; count a
/// player's positive direct mass ONLY when every actual offer is unanimously
/// breath. Unknown/mixed offers and automation/Dev never become personal mass.
fn accepted_breath(
    round: &VolumeRound,
    tick: &TickVolume,
    hits: &TickHits,
    players: &Players,
    r: &VolumeReceipt,
) -> Result<BTreeMap<PlayerId, f64>, String> {
    if tick.deltas.is_empty() {
        return Err("E163 receipt has no actual deltas".into());
    }
    let mut keys = BTreeSet::new();
    let mut total = [[0.; 2]; MaterialId::ALL.len()];
    let mut per = BTreeMap::<PlayerId, StableAmount>::new();
    let dev = hits.0.iter().any(|h| h.cause == Cause::Dev)
        || tick.deltas.iter().any(|d| d.cause == Cause::Dev);
    for d in &tick.deltas {
        let field = round
            .excavation
            .field(d.hex)
            .ok_or("E163 unknown committed field")?;
        if !keys.insert((d.hex, d.cause))
            || field.initial_mm_cells != d.initial_mm_cells
            || field.removed_mm_cells != d.hex_removed_mm_cells
            || field.reference_cell_area_m2.to_bits() != d.reference_cell_area_m2.to_bits()
            || !d.reference_cell_area_m2.is_finite()
            || d.reference_cell_area_m2 <= 0.
        {
            return Err("E163 invalid attribution delta".into());
        }
        for m in MaterialId::ALL {
            let a = d.direct_m3(m);
            let b = d.auto_m3(m);
            if !a.is_finite() || a < 0. || !b.is_finite() || b < 0. {
                return Err("E163 invalid material receipt".into());
            }
            total[m.index()][0] += a;
            total[m.index()][1] += b;
        }
        let Cause::Player(p) = d.cause else {
            continue;
        };
        if dev || player_index(p).is_none() || !players.get(p).is_some_and(|p| p.connected) {
            continue;
        }
        let mut offers = hits.0.iter().filter(|h| h.cause == d.cause).peekable();
        if offers.peek().is_none()
            || !offers.all(|h| h.thermal.is_some_and(|t| t.family == ToolFamily::Breath))
        {
            continue;
        }
        for m in MaterialId::ALL {
            per.entry(p).or_default().add(d.direct_m3(m))?;
        }
    }
    for m in MaterialId::ALL {
        let i = m.index();
        if !close(total[i][0], r.materials[i].direct_m3)
            || !close(total[i][1], r.materials[i].auto_m3)
        {
            return Err("E163 material receipt/delta mismatch".into());
        }
    }
    Ok(per
        .into_iter()
        .filter_map(|(p, a)| (a.value() > 0.).then_some((p, a.value())))
        .collect())
}
fn refresh_binding(
    record: Option<Res<ModeRecord>>,
    ctx: Option<Res<Context>>,
    thresholds: Option<Res<AchievementThresholds>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    mut state: ResMut<AchievementState>,
) {
    let volume = ice.as_deref().and_then(IceWorld::volume);
    state.synchronize(
        record.as_deref(),
        ctx.as_deref(),
        thresholds.as_deref().copied(),
        volume.and_then(|v| v.accounting.last_seq()),
        epoch.as_deref().map(|e| e.0),
        role.as_deref().copied(),
        volume.is_some(),
    );
}
fn before_tick(
    record: Option<Res<ModeRecord>>,
    ctx: Option<Res<Context>>,
    thresholds: Option<Res<AchievementThresholds>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    mut state: ResMut<AchievementState>,
) {
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let floor = volume.and_then(|v| v.accounting.last_seq());
    state.synchronize(
        record.as_deref(),
        ctx.as_deref(),
        thresholds.as_deref().copied(),
        floor,
        epoch.as_deref().map(|e| e.0),
        role.as_deref().copied(),
        volume.is_some(),
    );
    state.begin(floor);
}
fn after_tick(
    record: Option<Res<ModeRecord>>,
    ctx: Option<Res<Context>>,
    thresholds: Option<Res<AchievementThresholds>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    tick: Option<Res<TickVolume>>,
    hits: Option<Res<TickHits>>,
    players: Option<Res<Players>>,
    mut state: ResMut<AchievementState>,
) {
    let (
        Some(record),
        Some(ctx),
        Some(thresholds),
        Some(round),
        Some(epoch),
        Some(role),
        Some(tick),
        Some(hits),
        Some(players),
    ) = (
        record.as_deref(),
        ctx.as_deref(),
        thresholds.as_deref(),
        ice.as_deref().and_then(IceWorld::volume),
        epoch.as_deref(),
        role.as_deref(),
        tick.as_deref(),
        hits.as_deref(),
        players.as_deref(),
    )
    else {
        state.before = None;
        return;
    };
    if let Err(e) = state.observe(
        record,
        ctx,
        *thresholds,
        round,
        tick,
        hits,
        players,
        epoch.0,
        *role,
    ) {
        debug!("{e}");
    }
}
pub struct AchievementPlugin;
impl Plugin for AchievementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AchievementState>()
            .add_systems(PreUpdate, refresh_binding)
            .add_systems(FixedUpdate, before_tick.in_set(SimSet::Tools))
            .add_systems(FixedUpdate, after_tick.in_set(SimSet::AfterThaw));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, grid::PlanetGrid, patch::CELL_M},
        session::{
            FrozenCampaignProfile,
            mode::{ModePreview, Rules},
            types::{HitShape, PlayerPose, SurfaceHit},
        },
        tools::{breath, thermal::pulse_hit},
    };
    #[test]
    fn e163_actual_receipt_personal_only_rejoin_and_guest_silent() {
        let bundle =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let campaign =
            FrozenCampaignProfile::freeze(bundle.require_campaign().unwrap().clone()).unwrap();
        let profile = bundle
            .strata
            .as_ref()
            .unwrap()
            .freeze(WorldSeed(42), &bundle.values.welt)
            .unwrap();
        let ctx = Context::default();
        let rules = Rules {
            seed: profile.seed,
            balancing: &bundle.values,
            volume: Some(&profile),
            campaign: Some(&campaign),
        };
        let normal = ModeRecord::create(
            &ModePreview::inspect(WorldMode::Campaign, rules, &ctx).unwrap(),
            rules,
            &ctx,
        )
        .unwrap();
        let free = ModeRecord::create(
            &ModePreview::inspect(WorldMode::Freeplay, rules, &ctx).unwrap(),
            rules,
            &ctx,
        )
        .unwrap();
        assert!(normal.prospectively_eligible());
        // Test threshold merely allows the first real breath transaction to
        // cross the gate. Production values are frozen externally from TOML.
        let t = AchievementThresholds {
            mundgeruch_direct_m3: 1e-10,
            final_max_covered_m2: 1.,
        };
        assert_eq!(
            eligibility(Some(&normal), Some(&ctx), Some(t)),
            AchievementEligibility::Eligible
        );
        assert_eq!(
            eligibility(Some(&free), Some(&ctx), Some(t)),
            AchievementEligibility::Freeplay
        );
        assert_ne!(
            eligibility(None, Some(&ctx), Some(t)),
            AchievementEligibility::Eligible
        );
        assert_ne!(
            eligibility(Some(&normal), None, Some(t)),
            AchievementEligibility::Eligible
        );
        assert_ne!(
            eligibility(Some(&normal), Some(&ctx), None),
            AchievementEligibility::Eligible
        );
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &bundle.values.homebase);
        let mut round = VolumeRound::new(profile, &grid, &home).unwrap();
        let center = round.relief.start_direction();
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            players.join(
                id,
                PlayerPose {
                    pos: center * grid.radius(),
                    look: center.any_orthonormal_vector(),
                },
            );
        }
        let thermal = pulse_hit(&bundle.values, &round.profile, "atem").unwrap();
        let area = breath::pulse_area_m2(&bundle.values.werkzeuge["atem"]);
        let hit = SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center,
                radius_m: breath::pulse_radius_m(&bundle.values.werkzeuge["atem"])
                    + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
            },
            max_area_m2: Some(area),
            thermal: Some(thermal),
        };
        let hits = TickHits(vec![hit]);
        let mut wallet = Ledger::default();
        let mut host = AchievementState::default();
        host.synchronize(
            Some(&normal),
            Some(&ctx),
            Some(t),
            None,
            Some(1),
            Some(Role::Host),
            true,
        );
        let empty = host.snapshot().unwrap().clone();
        let mut confirmed = None;
        for _ in 0..64 {
            let floor = round.accounting.last_seq();
            host.synchronize(
                Some(&normal),
                Some(&ctx),
                Some(t),
                floor,
                Some(1),
                Some(Role::Host),
                true,
            );
            host.begin(floor);
            let (report, receipt) = round
                .process(
                    &grid,
                    &bundle.values,
                    &mut wallet,
                    &[VolumeHit {
                        surface: hit,
                        thermal,
                    }],
                )
                .unwrap();
            let tick = TickVolume {
                deltas: report.deltas,
                receipt,
                contacts: report.contacts,
            };
            let awards = host
                .observe(
                    &normal,
                    &ctx,
                    t,
                    &round,
                    &tick,
                    &hits,
                    &players,
                    1,
                    Role::Host,
                )
                .unwrap();
            if !awards.is_empty() {
                confirmed = Some((tick, awards));
                break;
            }
        }
        let (tick, awards) = confirmed.expect("real breath generated committed direct clearing");
        let r = tick.receipt.as_ref().unwrap();
        let credited = tick
            .deltas
            .iter()
            .filter(|d| d.cause == Cause::Player(PlayerId::HOST))
            .flat_map(|d| MaterialId::ALL.into_iter().map(move |m| d.direct_m3(m)))
            .sum::<f64>();
        let snap = host.snapshot().unwrap().clone();
        assert!(credited > 0.);
        assert!(close(snap.breath_m3(PlayerId::HOST).unwrap(), credited));
        assert_eq!(snap.breath_m3(PlayerId::GUEST), Some(0.));
        assert_eq!(awards.len(), 1);
        assert!(snap.earned(PlayerId::HOST, AchievementId::Mundgeruch));
        assert!(!snap.earned(PlayerId::GUEST, AchievementId::Mundgeruch));
        // Unknown/mixed offers, disconnects and dev action are conservative.
        // This is a classifier negative test on the real confirmed receipt.
        let mut ambiguous = hit;
        ambiguous.thermal = None;
        assert!(
            accepted_breath(&round, &tick, &TickHits(vec![hit, ambiguous]), &players, r)
                .unwrap()
                .is_empty()
        );
        let mut dev = hit;
        dev.cause = Cause::Dev;
        assert!(
            accepted_breath(&round, &tick, &TickHits(vec![hit, dev]), &players, r)
                .unwrap()
                .is_empty()
        );
        players.get_mut(PlayerId::HOST).unwrap().connected = false;
        assert!(
            accepted_breath(&round, &tick, &hits, &players, r)
                .unwrap()
                .is_empty()
        );
        players.get_mut(PlayerId::HOST).unwrap().connected = true;
        let floor = round.accounting.last_seq();
        host.synchronize(
            Some(&normal),
            Some(&ctx),
            Some(t),
            floor,
            Some(1),
            Some(Role::Host),
            true,
        );
        host.begin(floor);
        assert!(
            host.observe(
                &normal,
                &ctx,
                t,
                &round,
                &tick,
                &hits,
                &players,
                1,
                Role::Host
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(host.snapshot(), Some(&snap));
        let bytes = snap.encode().unwrap();
        let decoded = AchievementSnapshot::decode(&bytes, &normal, t, floor).unwrap();
        assert_eq!(decoded, snap);
        let mut malformed = bytes.clone();
        malformed.push(0);
        assert!(AchievementSnapshot::decode(&malformed, &normal, t, floor).is_err());
        assert!(AchievementSnapshot::decode(&bytes, &free, t, floor).is_err());
        assert!(
            AchievementSnapshot::decode(
                &bytes,
                &normal,
                AchievementThresholds {
                    mundgeruch_direct_m3: 2.,
                    ..t
                },
                floor
            )
            .is_err()
        );
        assert!(AchievementSnapshot::decode(&bytes, &normal, t, None).is_err());
        let mut restored = AchievementState::default();
        restored.synchronize(
            Some(&normal),
            Some(&ctx),
            Some(t),
            floor,
            Some(2),
            Some(Role::Host),
            true,
        );
        assert_eq!(restored.status(), AchievementEligibility::MissingBaseline);
        restored
            .install_confirmed(decoded.clone(), &normal, &ctx, t, floor, 2, Role::Host)
            .unwrap();
        assert!(restored.live_awards().is_empty());
        assert_eq!(restored.snapshot(), Some(&snap));
        let mut guest = AchievementState::default();
        guest
            .install_confirmed(empty, &normal, &ctx, t, None, 3, Role::Guest)
            .unwrap();
        guest.begin(None);
        assert!(
            guest
                .observe(
                    &normal,
                    &ctx,
                    t,
                    &round,
                    &tick,
                    &hits,
                    &players,
                    3,
                    Role::Guest
                )
                .unwrap()
                .is_empty()
        );
        assert!(guest.live_awards().is_empty());
        guest
            .apply_guest_live(decoded.clone(), &awards, &normal, &ctx, t, floor, 3)
            .unwrap();
        assert_eq!(guest.live_awards(), awards.as_slice());
        guest
            .apply_guest_live(decoded.clone(), &awards, &normal, &ctx, t, floor, 3)
            .unwrap();
        assert_eq!(guest.live_awards().len(), 1);
        guest
            .install_confirmed(decoded, &normal, &ctx, t, floor, 4, Role::Guest)
            .unwrap();
        assert!(guest.live_awards().is_empty());
        eprintln!(
            "E163 actual E101 seq {:?} credited direct personal breath {:.9}m3; one receipt; no guest/local replay",
            floor, credited
        );
    }
}
