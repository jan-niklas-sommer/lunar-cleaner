//! E163 host-only observer of actual committed fictional game accounting.
//! No heat/hit logic, money, simulated achievements, account/Steam writes.
use crate::{
    balancing::strata::{MaterialId, ToolFamily},
    economy::{
        research::{PurchaseStatus, ResearchFeedback, ResearchState, ResearchTrack},
        volume::VolumeReceipt,
    },
    planet::{ice::IceWorld, volume_round::VolumeRound},
    session::{
        Players, Role, SimSet, SnapshotEpoch, TickActions, TickHits, TickVolume,
        mode::{ModeRecord, WorldMode},
        types::{ActionKind, Category, Cause, OrderId, PlayerId, VehicleId},
    },
    shop::{PurchaseFeedback, PurchaseKind},
    test_world::Context,
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const VERSION: u16 = 1;
const MILESTONE_VERSION: u16 = 2;
const MAX_AWARDS: usize = AchievementId::ALL.len() * 2;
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
        matches!(
            self,
            Self::Mundgeruch
                | Self::Breath
                | Self::FirstVein
                | Self::Coop
                | Self::Fleet
                | Self::Research
        )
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
/// Explicit confirmed milestone witness. E101-only achievements keep an
/// actual positive volume receipt. Purchases NEVER invent an E101 sequence:
/// their AwardReceipt has volume_receipt=0, linked to this separate real
/// order/owner state and the actual optional volume high-water at award time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Milestone {
    Breath {
        direct_m3: f64,
    },
    Crystal {
        direct_m3: f64,
    },
    Coop {
        host_m3: f64,
        guest_m3: f64,
    },
    Fleet {
        order: OrderId,
        vehicle: VehicleId,
        kind: VehicleKind,
        before: u32,
        after: u32,
    },
    Research {
        order: OrderId,
        track: ResearchTrack,
        before: u8,
        resulting: u8,
        charged: f64,
    },
}
impl Milestone {
    fn id(self) -> AchievementId {
        match self {
            Self::Breath { .. } => AchievementId::Breath,
            Self::Crystal { .. } => AchievementId::FirstVein,
            Self::Coop { .. } => AchievementId::Coop,
            Self::Fleet { .. } => AchievementId::Fleet,
            Self::Research { .. } => AchievementId::Research,
        }
    }
    fn needs_volume(self) -> bool {
        matches!(
            self,
            Self::Breath { .. } | Self::Crystal { .. } | Self::Coop { .. }
        )
    }
    fn valid(self) -> bool {
        let positive = |x: f64| x.is_finite() && x > 0.;
        let auth = |o: OrderId| o.seq > 0 && player_index(o.player).is_some();
        match self {
            Self::Breath { direct_m3 } | Self::Crystal { direct_m3 } => positive(direct_m3),
            Self::Coop { host_m3, guest_m3 } => positive(host_m3) && positive(guest_m3),
            Self::Fleet {
                order,
                before,
                after,
                ..
            } => auth(order) && after >= 3 && after > before,
            Self::Research {
                order,
                before,
                resulting,
                charged,
                ..
            } => auth(order) && resulting > before && resulting <= 3 && positive(charged),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Witness {
    serial: u64,
    at_floor: Option<u64>,
    event: Milestone,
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
    // V1 bytes retain their positional schema. V2 alone adds a mandatory
    // separately encoded bounded typed event witness suffix.
    #[serde(skip)]
    witnesses: Vec<Witness>,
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
            witnesses: Vec::new(),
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
    /// Actual host-only observer uses the existing confirmed event source.
    /// No award derives from a UI state, restored count, or snapshot arrival.
    fn grant(
        &mut self,
        player: PlayerId,
        id: AchievementId,
        floor: Option<u64>,
        event: Option<Milestone>,
    ) -> Result<Option<AwardReceipt>, String> {
        if self.earned(player, id) {
            return Ok(None);
        }
        if player_index(player).is_none() || floor != self.receipt_floor || !id.live_supported() {
            return Err("E163 invalid milestone authority scope".into());
        }
        let volume_receipt = match event {
            Some(e) if e.id() == id && e.valid() => {
                if e.needs_volume() {
                    floor.ok_or("E163 actual E101 receipt required")?
                } else {
                    0
                }
            }
            None if id == AchievementId::Mundgeruch => {
                floor.ok_or("E163 actual breath receipt required")?
            }
            _ => return Err("E163 unsupported/missing milestone witness".into()),
        };
        let serial = self
            .unlock_floor()
            .checked_add(1)
            .ok_or("E163 award serial overflow")?;
        let award = AwardReceipt {
            world: self.world,
            player,
            id,
            serial,
            volume_receipt,
        };
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("E163 revision overflow")?;
        if let Some(e) = event {
            self.version = MILESTONE_VERSION;
            self.witnesses.push(Witness {
                serial,
                at_floor: floor,
                event: e,
            });
        }
        self.awards.push(award);
        Ok(Some(award))
    }
    /// Same-world snapshots may only extend independently confirmed event
    /// provenance. Old V1 is admitted and may prospectively upgrade once.
    pub(crate) fn extends(&self, old: &Self) -> Result<(), String> {
        if self.version < old.version
            || self.world != old.world
            || self.thresholds != old.thresholds
            || self.receipt_floor < old.receipt_floor
            || self.revision < old.revision
            || (self.revision == old.revision && self != old)
            || !self.awards.starts_with(&old.awards)
            || !self.witnesses.starts_with(&old.witnesses)
            || [0, 1]
                .into_iter()
                .any(|i| self.breath[i].value() < old.breath[i].value())
        {
            return Err("E163 stale or rewritten achievement provenance".into());
        }
        Ok(())
    }
    /// Optional central detached-source validation after actual Registry and
    /// E114 research staging, before publication. Owned vehicle identities and
    /// research ranks are monotone in this campaign. Do not compare against
    /// a guest's old state, or synthesize an award from restored inventory.
    pub(crate) fn validate_purchase_sources(
        &self,
        fleet: Option<&Fleet>,
        research: Option<&ResearchState>,
    ) -> Result<(), String> {
        for w in &self.witnesses {
            match w.event {
                Milestone::Fleet {
                    vehicle,
                    kind,
                    after,
                    ..
                } => {
                    let f = fleet.ok_or("E163 missing actual fleet for purchase witness")?;
                    if f.all.len() < after as usize
                        || !f
                            .all
                            .get(&vehicle)
                            .is_some_and(|v| v.kind == kind && v.id == vehicle)
                    {
                        return Err("E163 fleet witness not in actual owned fleet".into());
                    }
                }
                Milestone::Research {
                    track, resulting, ..
                } => {
                    if research.is_none_or(|r| r.rank(track) < resulting) {
                        return Err("E163 research witness beyond actual confirmed rank".into());
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn validate(
        &self,
        record: &ModeRecord,
        thresholds: AchievementThresholds,
        receipt_floor: Option<u64>,
    ) -> Result<(), String> {
        if !matches!(
            (self.version, self.witnesses.is_empty()),
            (VERSION, true) | (MILESTONE_VERSION, false)
        ) || self.world != record.id().bytes()
            || self.thresholds != thresholds.validate()?
            || self.receipt_floor != receipt_floor
            || self.awards.len() > MAX_AWARDS
            || self.witnesses.len() > MAX_AWARDS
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
        let mut previous_floor = None;
        let mut witness_index = 0usize;
        for (i, r) in self.awards.iter().enumerate() {
            if r.world != self.world
                || !r.id.live_supported()
                || player_index(r.player).is_none()
                || r.serial != (i + 1) as u64
                || !ids.insert((r.player, r.id))
            {
                return Err("E163 duplicate/unconfirmed award".into());
            }
            let at_floor = if r.id == AchievementId::Mundgeruch {
                if r.volume_receipt == 0 {
                    return Err("E163 missing Mundgeruch receipt".into());
                }
                Some(r.volume_receipt)
            } else {
                let w = self
                    .witnesses
                    .get(witness_index)
                    .ok_or("E163 missing milestone witness")?;
                witness_index += 1;
                if w.serial != r.serial
                    || w.event.id() != r.id
                    || !w.event.valid()
                    || if w.event.needs_volume() {
                        r.volume_receipt == 0 || w.at_floor != Some(r.volume_receipt)
                    } else {
                        r.volume_receipt != 0
                    }
                {
                    return Err("E163 milestone witness disagrees with award".into());
                }
                w.at_floor
            };
            if at_floor < previous_floor || at_floor > receipt_floor {
                return Err("E163 event beyond confirmed volume high-water".into());
            }
            previous_floor = at_floor;
        }
        if witness_index != self.witnesses.len() {
            return Err("E163 unmatched milestone witness".into());
        }
        let coop = self
            .awards
            .iter()
            .filter(|r| r.id == AchievementId::Coop)
            .collect::<Vec<_>>();
        if !coop.is_empty() {
            if coop.len() != 2
                || coop[0].player == coop[1].player
                || coop[0].volume_receipt != coop[1].volume_receipt
                || self
                    .witnesses
                    .iter()
                    .find(|w| w.serial == coop[0].serial)
                    .map(|w| w.event)
                    != self
                        .witnesses
                        .iter()
                        .find(|w| w.serial == coop[1].serial)
                        .map(|w| w.event)
            {
                return Err("E163 incomplete shared coop receipt".into());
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
            && (self.breath.iter().any(|b| b.value() != 0.)
                || self.awards.iter().any(|r| r.volume_receipt != 0)
                || (self.awards.is_empty() && self.revision != 0))
        {
            return Err("E163 progress without committed baseline".into());
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut b = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        if self.version == MILESTONE_VERSION {
            b.extend(postcard::to_stdvec(&self.witnesses).map_err(|e| e.to_string())?);
        }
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
        let (mut s, tail) = postcard::take_from_bytes::<Self>(bytes).map_err(|e| e.to_string())?;
        match s.version {
            VERSION if tail.is_empty() => {}
            MILESTONE_VERSION => {
                // Explicit bounded suffix count before decoding allocation.
                let (count, _) =
                    postcard::take_from_bytes::<usize>(tail).map_err(|e| e.to_string())?;
                if count == 0 || count > MAX_AWARDS {
                    return Err("E163 invalid witness count".into());
                }
                let (witnesses, rest) =
                    postcard::take_from_bytes::<Vec<Witness>>(tail).map_err(|e| e.to_string())?;
                if !rest.is_empty() {
                    return Err("E163 trailing witness bytes".into());
                }
                s.witnesses = witnesses;
            }
            _ => return Err("E163 unsupported/trailing snapshot bytes".into()),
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
#[derive(Clone, Debug)]
struct PurchaseBefore {
    binding: Binding,
    receipt_floor: Option<u64>,
    fleet: Option<BTreeSet<VehicleId>>,
    research: Option<[u8; 5]>,
}
/// One archive for this actual validated world; no parallel gameplay clock,
/// personal wallet, account-level assumptions, or startup unlocks.
#[derive(Resource, Default, Debug, Clone)]
pub struct AchievementState {
    binding: Option<Binding>,
    status: AchievementEligibility,
    archive: Option<AchievementSnapshot>,
    before: Option<Before>,
    purchase_before: Option<PurchaseBefore>,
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
    /// to supported unique catalog awards; save/rejoin installs clear this list and never synthesize one.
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
        self.purchase_before = None;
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
        snapshot.extends(old)?;
        if notices.len() > MAX_AWARDS {
            return Err("E163 too many notices".into());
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
            self.purchase_before = None;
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
            self.purchase_before = None;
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
        let counts = confirmed_personal(round, tick, hits, players, r);
        let counts = match counts {
            Ok(v) => v,
            Err(e) => {
                self.archive = Some(next);
                self.rejected_receipts = self.rejected_receipts.saturating_add(1);
                return Err(e);
            }
        };
        let mut new = Vec::new();
        for (&p, values) in &counts {
            let i = player_index(p).ok_or("E163 invalid player")?;
            if values.breath.value() > 0. {
                if let Some(a) = next.grant(
                    p,
                    AchievementId::Breath,
                    Some(r.seq),
                    Some(Milestone::Breath {
                        direct_m3: values.breath.value(),
                    }),
                )? {
                    new.push(a);
                }
                if !next.earned(p, AchievementId::Mundgeruch) {
                    next.breath[i].add(values.breath.value())?;
                    if next.breath[i].value() >= thresholds.mundgeruch_direct_m3 {
                        if let Some(a) =
                            next.grant(p, AchievementId::Mundgeruch, Some(r.seq), None)?
                        {
                            new.push(a);
                        }
                    }
                }
            }
            if values.crystal.value() > 0. {
                if let Some(a) = next.grant(
                    p,
                    AchievementId::FirstVein,
                    Some(r.seq),
                    Some(Milestone::Crystal {
                        direct_m3: values.crystal.value(),
                    }),
                )? {
                    new.push(a);
                }
            }
        }
        // Both actual connected people must contribute positive direct
        // confirmed material to the SAME E101 receipt. Joining, observing,
        // automatic remainder, bots, debugging and environment never count.
        if let (Some(host), Some(guest)) =
            (counts.get(&PlayerId::HOST), counts.get(&PlayerId::GUEST))
        {
            if role == Role::Host && host.direct.value() > 0. && guest.direct.value() > 0. {
                let event = Milestone::Coop {
                    host_m3: host.direct.value(),
                    guest_m3: guest.direct.value(),
                };
                for p in [PlayerId::HOST, PlayerId::GUEST] {
                    if let Some(a) = next.grant(p, AchievementId::Coop, Some(r.seq), Some(event))? {
                        new.push(a);
                    }
                }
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
#[derive(Clone, Copy, Debug, Default)]
struct PersonalConfirmed {
    direct: StableAmount,
    breath: StableAmount,
    crystal: StableAmount,
}
fn confirmed_personal(
    round: &VolumeRound,
    tick: &TickVolume,
    hits: &TickHits,
    players: &Players,
    r: &VolumeReceipt,
) -> Result<BTreeMap<PlayerId, PersonalConfirmed>, String> {
    if tick.deltas.is_empty() {
        return Err("E163 receipt has no actual deltas".into());
    }
    let mut keys = BTreeSet::new();
    let mut total = [[0.; 2]; MaterialId::ALL.len()];
    let mut per = BTreeMap::<PlayerId, PersonalConfirmed>::new();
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
        let offers = hits
            .0
            .iter()
            .filter(|h| h.cause == d.cause)
            .collect::<Vec<_>>();
        if offers.is_empty() || offers.iter().any(|h| h.thermal.is_none()) {
            continue;
        }
        let breath = offers
            .iter()
            .all(|h| h.thermal.is_some_and(|t| t.family == ToolFamily::Breath));
        for m in MaterialId::ALL {
            let value = d.direct_m3(m);
            let row = per.entry(p).or_default();
            row.direct.add(value)?;
            if breath {
                row.breath.add(value)?;
            }
            if m == MaterialId::Crystal {
                row.crystal.add(value)?;
            }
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
    per.retain(|_, a| a.direct.value() > 0.);
    Ok(per)
}
#[cfg(test)]
fn accepted_breath(
    round: &VolumeRound,
    tick: &TickVolume,
    hits: &TickHits,
    players: &Players,
    r: &VolumeReceipt,
) -> Result<BTreeMap<PlayerId, f64>, String> {
    Ok(confirmed_personal(round, tick, hits, players, r)?
        .into_iter()
        .filter_map(|(p, a)| (a.breath.value() > 0.).then_some((p, a.breath.value())))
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
/// Capture actual old owner state only on a relevant authenticated action
/// tick. No scan every normal frame, no stale state after a world switch.
fn before_purchases(
    record: Option<Res<ModeRecord>>,
    ctx: Option<Res<Context>>,
    thresholds: Option<Res<AchievementThresholds>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    actions: Option<Res<TickActions>>,
    fleet: Option<Res<Fleet>>,
    research: Option<Res<ResearchState>>,
    mut state: ResMut<AchievementState>,
) {
    state.purchase_before = None;
    let Some(actions) = actions else {
        return;
    };
    let has_fleet = actions
        .0
        .iter()
        .any(|a| matches!(&a.kind,ActionKind::Buy{item,..} if item.category==Category::Fahrzeug));
    let has_research = actions
        .0
        .iter()
        .any(|a| matches!(&a.kind, ActionKind::ResearchPurchase { .. }));
    if !(has_fleet || has_research) {
        return;
    }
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
    if state.status != AchievementEligibility::Eligible {
        return;
    }
    let Some(binding) = state.binding.filter(|b| b.role != Role::Guest) else {
        return;
    };
    state.purchase_before = Some(PurchaseBefore {
        binding,
        receipt_floor: floor,
        fleet: fleet
            .filter(|_| has_fleet)
            .map(|f| f.all.keys().copied().collect()),
        research: research
            .filter(|_| has_research)
            .map(|r| ResearchTrack::ALL.map(|t| r.rank(t))),
    });
}
/// Real post-owner confirmation; never treats existing inventory/ranks,
/// failed orders or replayed feedback as an event. Multiple ambiguous new
/// vehicle identities of a type are resolved only when the actual positive
/// order count matches the actual new fleet IDs for that same type.
fn confirmed_purchases(
    before: &PurchaseBefore,
    actions: &TickActions,
    players: &Players,
    fleet: Option<&Fleet>,
    feedback: Option<&PurchaseFeedback>,
    research: Option<&ResearchState>,
    research_feedback: Option<&ResearchFeedback>,
) -> Vec<Milestone> {
    let connected = |p| {
        player_index(p).is_some()
            && players.get(p).is_some_and(|p| p.connected)
            && (before.binding.role == Role::Host || p == PlayerId::HOST)
    };
    let mut result = Vec::new();
    if let (Some(old), Some(now), Some(feedback)) = (&before.fleet, fleet, feedback) {
        if now.all.len() >= 3
            && now.all.len() > old.len()
            && old.iter().all(|id| now.all.contains_key(id))
        {
            let new = now
                .all
                .iter()
                .filter(|(id, _)| !old.contains(id))
                .collect::<Vec<_>>();
            // Actual Fleet::buy assigns sequential IDs in TickActions order;
            // if a feedback slot was overwritten or ownership is ambiguous,
            // do not attribute an unproven order. Shared threshold requires
            // at least one uniquely witnessed positive purchase.
            for kind in [
                VehicleKind::GKlasse,
                VehicleKind::Cessna,
                VehicleKind::Unimog,
                VehicleKind::Hovercraft,
                VehicleKind::Raumschiff,
            ] {
                let same = new
                    .iter()
                    .filter(|(_, v)| v.kind == kind)
                    .collect::<Vec<_>>();
                let good = actions
                    .0
                    .iter()
                    .filter(|a| {
                        if a.seq == 0 || !connected(a.player) {
                            return false;
                        }
                        let ActionKind::Buy { item, .. } = &a.kind else {
                            return false;
                        };
                        item.category == Category::Fahrzeug
                            && VehicleKind::from_key(&item.key) == Some(kind)
                            && feedback.0.get(&a.player).is_some_and(|r| {
                                r.seq == a.seq
                                    && r.reason.is_none()
                                    && r.kind == PurchaseKind::Buy(item.clone())
                            })
                    })
                    .collect::<Vec<_>>();
                if !good.is_empty() && good.len() == same.len() {
                    if let (Ok(before), Ok(after)) =
                        (u32::try_from(old.len()), u32::try_from(now.all.len()))
                    {
                        result.push(Milestone::Fleet {
                            order: good[0].order(),
                            vehicle: *same[0].0,
                            kind,
                            before,
                            after,
                        });
                        break;
                    }
                }
            }
        }
    }
    if let (Some(old), Some(now), Some(feedback)) = (before.research, research, research_feedback) {
        for action in &actions.0 {
            if action.seq == 0 || !connected(action.player) {
                continue;
            }
            let ActionKind::ResearchPurchase { target } = action.kind else {
                continue;
            };
            let Some(r) = feedback.confirmed(action.order()) else {
                continue;
            };
            if r.request.order == action.order()
                && r.request.target == target
                && r.status == PurchaseStatus::Purchased
                && !r.replayed
                && r.charged.is_finite()
                && r.charged > 0.
                && r.resulting_rank == target.level
                && target.level > old[target.track.index()]
                && now.rank(target.track) >= target.level
            {
                result.push(Milestone::Research {
                    order: action.order(),
                    track: target.track,
                    before: old[target.track.index()],
                    resulting: r.resulting_rank,
                    charged: r.charged,
                });
                break;
            }
        }
    }
    result
}
fn after_purchases(
    record: Option<Res<ModeRecord>>,
    ctx: Option<Res<Context>>,
    thresholds: Option<Res<AchievementThresholds>>,
    ice: Option<Res<IceWorld>>,
    epoch: Option<Res<SnapshotEpoch>>,
    role: Option<Res<Role>>,
    actions: Option<Res<TickActions>>,
    players: Option<Res<Players>>,
    fleet: Option<Res<Fleet>>,
    feedback: Option<Res<PurchaseFeedback>>,
    research: Option<Res<ResearchState>>,
    research_feedback: Option<Res<ResearchFeedback>>,
    mut state: ResMut<AchievementState>,
) {
    let Some(before) = state.purchase_before.take() else {
        return;
    };
    let (
        Some(record),
        Some(ctx),
        Some(thresholds),
        Some(round),
        Some(epoch),
        Some(role),
        Some(actions),
        Some(players),
    ) = (
        record.as_deref(),
        ctx.as_deref(),
        thresholds.as_deref().copied(),
        ice.as_deref().and_then(IceWorld::volume),
        epoch.as_deref(),
        role.as_deref().copied(),
        actions.as_deref(),
        players.as_deref(),
    )
    else {
        return;
    };
    if role == Role::Guest
        || state.binding != Some(before.binding)
        || before.binding.role != role
        || before.binding.epoch != epoch.0
        || before.binding.world != record.id().bytes()
        || round.accounting.last_seq() != before.receipt_floor
        || record.rules().seed() != round.profile.seed
        || record.rules().generator() != Some(round.profile.strata.generator_version)
        || eligibility(Some(record), Some(ctx), Some(thresholds))
            != AchievementEligibility::Eligible
    {
        return;
    }
    let Some(old) = state
        .archive
        .as_ref()
        .filter(|a| a.receipt_floor == before.receipt_floor && a.thresholds == thresholds)
    else {
        return;
    };
    let events = confirmed_purchases(
        &before,
        actions,
        players,
        fleet.as_deref(),
        feedback.as_deref(),
        research.as_deref(),
        research_feedback.as_deref(),
    );
    if events.is_empty() {
        return;
    }
    let mut next = old.clone();
    let mut new = Vec::new();
    let grants = (|| -> Result<(), String> {
        for event in events {
            for p in [PlayerId::HOST, PlayerId::GUEST] {
                if players.get(p).is_some_and(|p| p.connected)
                    && (role == Role::Host || p == PlayerId::HOST)
                {
                    if let Some(a) = next.grant(p, event.id(), before.receipt_floor, Some(event))? {
                        new.push(a);
                    }
                }
            }
        }
        next.validate(record, thresholds, before.receipt_floor)?;
        next.validate_purchase_sources(fleet.as_deref(), research.as_deref())
    })();
    if let Err(e) = grants {
        debug!("{e}");
        return;
    }
    if !new.is_empty() {
        state.archive = Some(next);
        state.live_awards.extend(new);
    }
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
            .add_systems(
                FixedUpdate,
                before_purchases
                    .after(SimSet::Movement)
                    .before(SimSet::Systems)
                    .run_if(in_state(crate::session::GameState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (after_purchases, before_tick).chain().in_set(SimSet::Tools),
            )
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
        assert_eq!(awards.len(), 2);
        assert!(snap.earned(PlayerId::HOST, AchievementId::Breath));
        assert!(!snap.earned(PlayerId::GUEST, AchievementId::Breath));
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
        assert_eq!(guest.live_awards().len(), 2);
        guest
            .install_confirmed(decoded, &normal, &ctx, t, floor, 4, Role::Guest)
            .unwrap();
        assert!(guest.live_awards().is_empty());
        eprintln!(
            "E163 actual E101 seq {:?} credited direct personal breath {:.9}m3; two awards from one receipt; no guest/local replay",
            floor, credited
        );
    }

    #[test]
    fn e163_real_crystal_and_coop_receipt_no_dev_or_repeat() {
        use crate::{session::types::HexId, tools::thermal::ThermalHit};
        let bundle =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let frozen =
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
            campaign: Some(&frozen),
        };
        let mode = ModeRecord::create(
            &ModePreview::inspect(WorldMode::Campaign, rules, &ctx).unwrap(),
            rules,
            &ctx,
        )
        .unwrap();
        let t = AchievementThresholds {
            mundgeruch_direct_m3: 1000.,
            final_max_covered_m2: 1.,
        };
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &bundle.values.homebase);
        let mut round = VolumeRound::new(profile, &grid, &home).unwrap();
        // Sample actual deterministic generated columns (not fabricated vein
        // counters). Use one real existing Crystal-bearing lattice column.
        let vein = (0..grid.len())
            .step_by(2)
            .map(|i| grid.center(HexId(i as u32)))
            .find(|&dir| {
                round
                    .strata
                    .column_at(&round.relief, dir)
                    .layers()
                    .iter()
                    .any(|l| l.material == MaterialId::Crystal as u8)
            })
            .expect("seed42 natural Crystal column");
        let ordinary = round.relief.start_direction();
        let mut players = Players::default();
        for (p, dir) in [(PlayerId::HOST, vein), (PlayerId::GUEST, ordinary)] {
            players.join(
                p,
                PlayerPose {
                    pos: dir * grid.radius(),
                    look: dir.any_orthonormal_vector(),
                },
            );
        }
        let make = |cause, center, family| {
            let thermal = ThermalHit {
                family,
                energy_uj: 10_000_000,
            };
            SurfaceHit {
                cause,
                shape: HitShape::Disc {
                    center,
                    radius_m: 0.07,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            }
        };
        let mut wallet = Ledger::default();
        let mut state = AchievementState::default();
        state
            .start_fresh(&mode, &ctx, t, None, 1, Role::Host)
            .unwrap();
        let work = [
            make(Cause::Player(PlayerId::HOST), vein, ToolFamily::Plasma),
            make(Cause::Player(PlayerId::GUEST), ordinary, ToolFamily::Breath),
        ];
        let mut confirmed = None;
        for _ in 0..8 {
            let floor = round.accounting.last_seq();
            state.begin(floor);
            let offers = work.map(|surface| VolumeHit {
                surface,
                thermal: surface.thermal.unwrap(),
            });
            let (report, receipt) = round
                .process(&grid, &bundle.values, &mut wallet, &offers)
                .unwrap();
            let tick = TickVolume {
                deltas: report.deltas,
                receipt,
                contacts: report.contacts,
            };
            let hits = TickHits(work.to_vec());
            let awards = state
                .observe(
                    &mode,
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
            if state
                .snapshot()
                .unwrap()
                .earned(PlayerId::HOST, AchievementId::FirstVein)
            {
                confirmed = Some((tick, hits, awards));
                break;
            }
        }
        let (tick, hits, _) = confirmed.expect("actual confirmed direct Crystal material");
        let snapshot = state.snapshot().unwrap().clone();
        assert!(snapshot.earned(PlayerId::HOST, AchievementId::FirstVein));
        assert!(!snapshot.earned(PlayerId::GUEST, AchievementId::FirstVein));
        assert!(snapshot.earned(PlayerId::HOST, AchievementId::Coop));
        assert!(snapshot.earned(PlayerId::GUEST, AchievementId::Coop));
        assert!(snapshot.earned(PlayerId::GUEST, AchievementId::Breath));
        assert!(!snapshot.earned(PlayerId::HOST, AchievementId::Breath));
        assert!(
            snapshot
                .witnesses
                .iter()
                .any(|w| matches!(w.event,Milestone::Crystal{direct_m3} if direct_m3>0.))
        );
        assert!(snapshot.witnesses.iter().any(
            |w| matches!(w.event,Milestone::Coop{host_m3,guest_m3} if host_m3>0.&&guest_m3>0.)
        ));
        let actual = tick.receipt.as_ref().unwrap();
        let mut dev = hits.0.clone();
        dev.push(make(Cause::Dev, ordinary, ToolFamily::Breath));
        assert!(
            confirmed_personal(&round, &tick, &TickHits(dev), &players, actual)
                .unwrap()
                .is_empty()
        );
        state.begin(round.accounting.last_seq());
        assert!(
            state
                .observe(
                    &mode,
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
        assert_eq!(state.snapshot(), Some(&snapshot));
        let bytes = snapshot.encode().unwrap();
        assert_eq!(
            AchievementSnapshot::decode(&bytes, &mode, t, round.accounting.last_seq()).unwrap(),
            snapshot
        );
        let mut false_proof = snapshot.clone();
        let seen = false_proof
            .witnesses
            .iter_mut()
            .find(|w| matches!(w.event, Milestone::Crystal { .. }))
            .unwrap();
        seen.event = Milestone::Crystal { direct_m3: 0. };
        assert!(
            false_proof
                .validate(&mode, t, round.accounting.last_seq())
                .is_err()
        );
        let mut altered = snapshot.clone();
        altered.revision += 1;
        let seen = altered
            .witnesses
            .iter_mut()
            .find(|w| matches!(w.event, Milestone::Crystal { .. }))
            .unwrap();
        seen.event = Milestone::Crystal { direct_m3: 0.1 };
        assert!(altered.extends(&snapshot).is_err());
        // Rejoin projection carries genuine earned art but never notices.
        let mut guest = AchievementState::default();
        guest
            .install_confirmed(
                snapshot,
                &mode,
                &ctx,
                t,
                round.accounting.last_seq(),
                2,
                Role::Guest,
            )
            .unwrap();
        assert!(guest.live_awards().is_empty());
    }

    #[test]
    fn e163_actual_systems_purchase_milestones_no_e101_or_rejoin_credit() {
        use crate::{
            economy::{ledger::LedgerPlugin, research::ResearchNode},
            input::Toasts,
            session::types::ItemKey,
            session::{Outbox, SessionPlugin},
            vehicles::fleet::FleetPlugin,
        };
        use bevy::state::app::StatesPlugin;
        let bundle =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let config = bundle.require_campaign().unwrap().clone();
        let frozen = FrozenCampaignProfile::freeze(config.clone()).unwrap();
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
            campaign: Some(&frozen),
        };
        let mode = ModeRecord::create(
            &ModePreview::inspect(WorldMode::Campaign, rules, &ctx).unwrap(),
            rules,
            &ctx,
        )
        .unwrap();
        let t = AchievementThresholds {
            mundgeruch_direct_m3: 1000.,
            final_max_covered_m2: 1.,
        };
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            SessionPlugin,
            LedgerPlugin,
            FleetPlugin,
            AchievementPlugin,
        ))
        .init_resource::<Toasts>()
        .init_resource::<PurchaseFeedback>();
        crate::session::begin_campaign_volume_session(
            app.world_mut(),
            Role::Solo,
            PlayerId::HOST,
            bundle.values.clone(),
            profile,
            config,
        )
        .unwrap();
        app.world_mut().run_schedule(StateTransition);
        app.insert_resource(ctx.clone())
            .insert_resource(mode.clone())
            .insert_resource(t);
        let spawn = crate::game::home_base::spawn_for(app.world(), PlayerId::HOST);
        app.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        // Actual owner pricing/placement/paid research transaction. The
        // test funds this isolated CPU fixture; no production wallet is set.
        app.world_mut().resource_mut::<Ledger>().money = 1_000_000.;
        let research = ActionKind::ResearchPurchase {
            target: ResearchNode::new(ResearchTrack::Geology, 1),
        };
        app.world_mut()
            .resource_mut::<Outbox>()
            .push(research.clone());
        app.world_mut().run_schedule(FixedUpdate);
        let state = app.world().resource::<AchievementState>();
        assert!(
            state
                .snapshot()
                .unwrap()
                .earned(PlayerId::HOST, AchievementId::Research)
        );
        assert_eq!(state.snapshot().unwrap().receipt_floor(), None);
        assert_eq!(state.live_awards()[0].volume_receipt, 0);
        assert!(
            !state
                .snapshot()
                .unwrap()
                .earned(PlayerId::HOST, AchievementId::Fleet)
        );
        let before = state.snapshot().unwrap().clone();
        app.world_mut().resource_mut::<Outbox>().push(research);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            app.world().resource::<AchievementState>().snapshot(),
            Some(&before)
        );
        // Put the actual fixture actor outside the reserved station so each
        // normal owner purchase can allocate its real collision-safe bay.
        let at = {
            let w = app.world();
            let g = w.resource::<PlanetGrid>();
            let v = w.resource::<IceWorld>().volume().unwrap();
            let b = w.resource::<HomeBase>();
            let dir = crate::tools::use_tool::travel(b.anchor, b.forward, 30., g.radius());
            PlayerPose {
                pos: dir * v.outer_radius(g, dir).unwrap(),
                look: dir.any_orthonormal_vector(),
            }
        };
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .pose = at;
        for i in 1..=3 {
            app.world_mut()
                .resource_mut::<Outbox>()
                .push(ActionKind::Buy {
                    item: ItemKey {
                        category: Category::Fahrzeug,
                        key: "g_klasse".into(),
                    },
                    at: at.pos,
                });
            app.world_mut().run_schedule(FixedUpdate);
            let w = app.world();
            assert_eq!(
                w.resource::<Fleet>().all.len(),
                i,
                "actual Fleet owner purchase {:?}",
                w.resource::<PurchaseFeedback>().0.get(&PlayerId::HOST)
            );
            assert_eq!(
                w.resource::<AchievementState>()
                    .snapshot()
                    .unwrap()
                    .earned(PlayerId::HOST, AchievementId::Fleet),
                i == 3
            );
        }
        let w = app.world();
        let state = w.resource::<AchievementState>();
        let saved = state.snapshot().unwrap().clone();
        assert_eq!(saved.receipt_floor(), None);
        assert_eq!(saved.awards().len(), 2);
        assert!(saved.awards().iter().all(|r| r.volume_receipt == 0));
        assert_eq!(
            w.resource::<IceWorld>()
                .volume()
                .unwrap()
                .accounting
                .last_seq(),
            None
        );
        assert!(
            saved
                .witnesses
                .iter()
                .any(|w| matches!(w.event, Milestone::Fleet { after: 3, .. }))
        );
        assert!(
            saved.witnesses.iter().any(
                |w| matches!(w.event,Milestone::Research{resulting:1,charged,..} if charged>0.)
            )
        );
        saved
            .validate_purchase_sources(
                Some(w.resource::<Fleet>()),
                Some(w.resource::<ResearchState>()),
            )
            .unwrap();
        assert!(
            saved
                .validate_purchase_sources(None, Some(w.resource::<ResearchState>()))
                .is_err()
        );
        assert!(
            saved
                .validate_purchase_sources(Some(w.resource::<Fleet>()), None)
                .is_err()
        );
        let bytes = saved.encode().unwrap();
        let decoded = AchievementSnapshot::decode(&bytes, &mode, t, None).unwrap();
        assert_eq!(decoded, saved);
        let mut restored = AchievementState::default();
        restored
            .install_confirmed(decoded, &mode, &ctx, t, None, 2, Role::Solo)
            .unwrap();
        assert!(restored.live_awards().is_empty());
        let rows = crate::ui::achievement_runtime::entries(
            Some(&saved),
            Some(PlayerId::HOST),
            AchievementEligibility::Eligible,
        );
        assert!(rows.iter().any(|e| e.id == AchievementId::Fleet.key()
            && e.state == crate::ui::achievement_gallery::BadgeVisual::Earned));
        assert!(
            rows.iter()
                .filter(|e| [
                    AchievementId::Orbit.key(),
                    AchievementId::Prestige.key(),
                    AchievementId::LeichtUebertrieben.key()
                ]
                .contains(&e.id.as_str()))
                .all(
                    |e| e.state == crate::ui::achievement_gallery::BadgeVisual::Locked
                        && e.progress.is_none()
                )
        );
    }
}
