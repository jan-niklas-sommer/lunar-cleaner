//! E248 preparation: deterministic, host-authoritative settlement progression.
//!
//! This module does not sample the renderer, pay a wallet, simulate NPCs, or
//! introduce production balancing. It consumes only already confirmed area
//! accounting from the E243 authority and E244 disjoint region partition.
//! A caller must persist progression and its economic ledger atomically, or
//! reconcile the stable reward keys with an idempotent wallet transaction.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const PROGRESSION_VERSION: u16 = 1;
/// Integer representation, not a balance setting: one unit = 1 mm² = 10^-6 m².
/// Host region partition/area receipts must share this accounting unit.
pub const AREA_UNITS_PER_M2: u64 = 1_000_000;
/// Exact rational threshold denominator, used instead of floating thresholds.
pub const FRACTION_PPM: u32 = 1_000_000;
pub type VillageId = u32; // Exactly E244 VillageId.0, never a render/entity ID.
pub type RewardAmount = u64; // Wallet unit chosen by the calling balance profile.

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct AreaUnits(pub u64);
impl AreaUnits {
    pub const ZERO: Self = Self(0);
    /// For an authoritative cumulative area, not for individual visual effects
    /// or independent rounded deltas. The partitioning authority must ensure
    /// village integer increments plus outside area equal the planet increment.
    pub fn from_cumulative_m2_floor(m2: f64) -> Result<Self, ProgressionError> {
        let scaled = m2 * AREA_UNITS_PER_M2 as f64;
        if !scaled.is_finite() || scaled < 0. || scaled >= u64::MAX as f64 {
            return Err(ProgressionError::InvalidArea);
        }
        Ok(Self(scaled.floor() as u64))
    }
    pub fn as_m2(self) -> f64 {
        self.0 as f64 / AREA_UNITS_PER_M2 as f64
    }
}

/// Must be bound to the immutable host world and its actual region partition.
/// Seed alone is not sufficient after a layout/version/region definition change.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProgressWorldId {
    pub seed: u64,
    pub layout_version: u32,
    pub layout_fingerprint: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VillageRegion {
    pub id: VillageId,
    pub total_area: AreaUnits,
}

/// Story/presentation state derived from confirmed area, never a second state
/// variable that could race with frost rendering or the economy. No NPC claim.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum VillageStatus {
    Frozen,
    Thawing,
    LightsOn,
    Habitable,
    Restored,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VillageMilestone {
    pub id: u16,
    pub threshold_ppm: u32,
    pub status: VillageStatus,
    pub reward: RewardAmount,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProgressionConfig {
    pub world: ProgressWorldId,
    /// Entire reference world extent, not the current loaded patch or villages.
    pub planet_total_area: AreaUnits,
    /// Nonoverlapping village/region territories. Unassigned area is still
    /// counted toward planet victory, and independently bounded.
    pub villages: Vec<VillageRegion>,
    /// Owner/balancing supplied rules common to villages. No defaults or
    /// prices embedded here. Stable IDs are the economic event identities.
    pub village_milestones: Vec<VillageMilestone>,
    pub planet_completion_reward: RewardAmount,
}

impl ProgressionConfig {
    pub fn validated(mut self) -> Result<Self, ProgressionError> {
        if self.world.layout_version == 0 || self.planet_total_area == AreaUnits::ZERO {
            return Err(ProgressionError::InvalidConfig(
                "world version or planet area",
            ));
        }
        if self.villages.is_empty() || self.village_milestones.is_empty() {
            return Err(ProgressionError::InvalidConfig(
                "missing villages or milestones",
            ));
        }
        self.villages.sort_by_key(|v| v.id);
        let mut previous = None;
        let mut sum = 0u128;
        for v in &self.villages {
            if previous == Some(v.id) || v.total_area == AreaUnits::ZERO {
                return Err(ProgressionError::InvalidConfig(
                    "duplicate village or zero region area",
                ));
            }
            previous = Some(v.id);
            sum += v.total_area.0 as u128;
        }
        if sum > self.planet_total_area.0 as u128 {
            return Err(ProgressionError::InvalidConfig(
                "regions exceed planet area",
            ));
        }
        self.village_milestones.sort_by_key(|m| m.threshold_ppm);
        let mut ids = BTreeSet::new();
        let mut previous_ppm = 0;
        let mut previous_status = VillageStatus::Thawing;
        let mut per_village_reward = 0u128;
        for m in &self.village_milestones {
            if !ids.insert(m.id)
                || m.threshold_ppm <= previous_ppm
                || m.threshold_ppm > FRACTION_PPM
            {
                return Err(ProgressionError::InvalidConfig(
                    "duplicate milestone, zero or invalid fraction",
                ));
            }
            if m.status <= VillageStatus::Thawing || m.status < previous_status {
                return Err(ProgressionError::InvalidConfig(
                    "invalid or regressing milestone status",
                ));
            }
            previous_ppm = m.threshold_ppm;
            previous_status = m.status;
            per_village_reward += m.reward as u128;
        }
        if previous_status != VillageStatus::Restored {
            return Err(ProgressionError::InvalidConfig(
                "missing restored milestone",
            ));
        }
        if per_village_reward * self.villages.len() as u128 + self.planet_completion_reward as u128
            > u64::MAX as u128
        {
            return Err(ProgressionError::InvalidConfig(
                "milestone reward ledger would overflow",
            ));
        }
        Ok(self)
    }
    fn village_total(&self, id: VillageId) -> Option<AreaUnits> {
        self.villages
            .binary_search_by_key(&id, |v| v.id)
            .ok()
            .map(|i| self.villages[i].total_area)
    }
    fn outside_total(&self) -> AreaUnits {
        // validated region sum fits under planet total.
        AreaUnits(
            self.planet_total_area.0 - self.villages.iter().map(|v| v.total_area.0).sum::<u64>(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VillageThawDelta {
    pub id: VillageId,
    pub newly_thawed: AreaUnits,
}

/// A contiguous host-issued sequence of nonempty confirmed area receipts.
/// The sums are actual disjoint regional increments of the same frost receipt,
/// not samples of rendered masks. Guests replaying changed tiles must not issue
/// another receipt. Sequence starts at one, independent for each immutable world.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfirmedThawReceipt {
    pub world: ProgressWorldId,
    pub sequence: u64,
    pub newly_thawed: AreaUnits,
    pub villages: Vec<VillageThawDelta>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum RewardKey {
    VillageMilestone { village: VillageId, milestone: u16 },
    PlanetRestored,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EarnedReward {
    pub key: RewardKey,
    pub amount: RewardAmount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReceiptDisposition {
    Applied,
    Replay,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReceiptOutcome {
    pub disposition: ReceiptDisposition,
    /// Only actual newly thawed world area: direct area income calculation is
    /// supplied by the existing economy separately, never counted as bonus.
    pub direct_income_area: AreaUnits,
    /// New milestone grants, keyed for exactly-once wallet application.
    pub new_rewards: Vec<EarnedReward>,
    pub planet_restored_now: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VillageProgress {
    pub id: VillageId,
    pub thawed_area: AreaUnits,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillageView {
    pub id: VillageId,
    pub thawed_area: AreaUnits,
    pub total_area: AreaUnits,
    pub fraction_ppm: u32,
    pub status: VillageStatus,
}

/// Explicit versioned save/replication representation. Vec rows intentionally
/// allow duplicate/missing/noncanonical keys to be detected at restore, rather
/// than silently collapsed by map deserialization. Save freezes the config and
/// latest receipt identity. Older sequences are bounded by the high-water mark.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProgressionSnapshot {
    pub version: u16,
    pub config: ProgressionConfig,
    pub planet_thawed: AreaUnits,
    pub villages: Vec<VillageProgress>,
    pub last_receipt: Option<ConfirmedThawReceipt>,
    pub earned: Vec<EarnedReward>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProgressionError {
    InvalidArea,
    InvalidConfig(&'static str),
    ForeignWorld,
    InvalidSequence,
    InvalidReceipt(&'static str),
    ReceiptGap { expected: u64, received: u64 },
    ReceiptConflict,
    UnknownVillage(VillageId),
    DuplicateVillage(VillageId),
    VillageOvercount(VillageId),
    PlanetOvercount,
    OutsideOvercount,
    UnsupportedSnapshotVersion(u16),
    ConfigMismatch,
    InvalidSnapshot(&'static str),
}
impl fmt::Display for ProgressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ProgressionError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Progression {
    // Derived only from validated partition and confirmed receipts; neither
    // value is serialized. Restore derives both from the canonical old rows.
    outside_total: AreaUnits,
    outside_thawed: AreaUnits,
    config: ProgressionConfig,
    planet_thawed: AreaUnits,
    villages: BTreeMap<VillageId, AreaUnits>,
    last_receipt: Option<ConfirmedThawReceipt>,
    earned: BTreeMap<RewardKey, RewardAmount>,
}

fn meets(area: AreaUnits, total: AreaUnits, ppm: u32) -> bool {
    area.0 as u128 * FRACTION_PPM as u128 >= total.0 as u128 * ppm as u128
}
fn fraction_ppm(area: AreaUnits, total: AreaUnits) -> u32 {
    // Validated nonzero total and capped area, so result fits in one million.
    (area.0 as u128 * FRACTION_PPM as u128 / total.0 as u128) as u32
}

impl Progression {
    pub fn new(config: ProgressionConfig) -> Result<Self, ProgressionError> {
        let config = config.validated()?;
        let villages = config
            .villages
            .iter()
            .map(|v| (v.id, AreaUnits::ZERO))
            .collect();
        Ok(Self {
            outside_total: config.outside_total(),
            outside_thawed: AreaUnits::ZERO,
            config,
            planet_thawed: AreaUnits::ZERO,
            villages,
            last_receipt: None,
            earned: BTreeMap::new(),
        })
    }
    pub fn config(&self) -> &ProgressionConfig {
        &self.config
    }
    pub fn planet_thawed(&self) -> AreaUnits {
        self.planet_thawed
    }
    pub fn planet_fraction_ppm(&self) -> u32 {
        fraction_ppm(self.planet_thawed, self.config.planet_total_area)
    }
    pub fn planet_restored(&self) -> bool {
        // Entire immutable planet budget, including outside-village area. A
        // loaded patch or a single restored village cannot complete the world.
        self.planet_thawed == self.config.planet_total_area
    }
    pub fn last_sequence(&self) -> u64 {
        self.last_receipt.as_ref().map_or(0, |r| r.sequence)
    }
    pub fn village(&self, id: VillageId) -> Option<VillageView> {
        let area = *self.villages.get(&id)?;
        let total = self.config.village_total(id)?;
        let mut status = if area == AreaUnits::ZERO {
            VillageStatus::Frozen
        } else {
            VillageStatus::Thawing
        };
        for m in &self.config.village_milestones {
            if meets(area, total, m.threshold_ppm) {
                status = m.status;
            }
        }
        Some(VillageView {
            id,
            thawed_area: area,
            total_area: total,
            fraction_ppm: fraction_ppm(area, total),
            status,
        })
    }
    /// Canonical earned/granted bonus identities, supports idempotent wallet
    /// reconciliation across saves; a caller does not pay these again blindly.
    pub fn earned_rewards(&self) -> impl Iterator<Item = EarnedReward> + '_ {
        self.earned
            .iter()
            .map(|(&key, &amount)| EarnedReward { key, amount })
    }

    fn receipt_shape(
        &self,
        mut receipt: ConfirmedThawReceipt,
    ) -> Result<(ConfirmedThawReceipt, u64), ProgressionError> {
        if receipt.world != self.config.world {
            return Err(ProgressionError::ForeignWorld);
        }
        if receipt.sequence == 0 {
            return Err(ProgressionError::InvalidSequence);
        }
        if receipt.newly_thawed == AreaUnits::ZERO {
            return Err(ProgressionError::InvalidReceipt("empty area receipt"));
        }
        if receipt.newly_thawed > self.config.planet_total_area {
            return Err(ProgressionError::PlanetOvercount);
        }
        receipt.villages.sort_by_key(|v| v.id);
        let mut sum = 0u128;
        let mut previous = None;
        for delta in &receipt.villages {
            let total = self
                .config
                .village_total(delta.id)
                .ok_or(ProgressionError::UnknownVillage(delta.id))?;
            if previous == Some(delta.id) {
                return Err(ProgressionError::DuplicateVillage(delta.id));
            }
            previous = Some(delta.id);
            if delta.newly_thawed == AreaUnits::ZERO {
                return Err(ProgressionError::InvalidReceipt("empty regional increment"));
            }
            if delta.newly_thawed > total {
                return Err(ProgressionError::VillageOvercount(delta.id));
            }
            sum += delta.newly_thawed.0 as u128;
        }
        if sum > receipt.newly_thawed.0 as u128 {
            return Err(ProgressionError::InvalidReceipt(
                "regional increments exceed world receipt",
            ));
        }
        let outside = receipt.newly_thawed.0 - sum as u64;
        if outside > self.outside_total.0 {
            return Err(ProgressionError::OutsideOvercount);
        }
        Ok((receipt, sum as u64))
    }
    fn expected_earned(&self) -> BTreeMap<RewardKey, RewardAmount> {
        let mut ledger = BTreeMap::new();
        for (&id, &area) in &self.villages {
            let total = self.config.village_total(id).expect("validated village");
            for m in &self.config.village_milestones {
                if meets(area, total, m.threshold_ppm) {
                    ledger.insert(
                        RewardKey::VillageMilestone {
                            village: id,
                            milestone: m.id,
                        },
                        m.reward,
                    );
                }
            }
        }
        if self.planet_restored() {
            ledger.insert(
                RewardKey::PlanetRestored,
                self.config.planet_completion_reward,
            );
        }
        ledger
    }
    /// Apply a host-confirmed receipt atomically. Invalid inputs leave state
    /// unchanged. Future gaps are rejected: wait for the missing trusted host
    /// receipt. For bounded memory, older IDs are a no-op after shape validation;
    /// their payload history is not retained. The most recent canonical receipt
    /// is retained and a conflicting replay of it is specifically rejected.
    pub fn apply(
        &mut self,
        receipt: ConfirmedThawReceipt,
    ) -> Result<ReceiptOutcome, ProgressionError> {
        let (receipt, regional_delta) = self.receipt_shape(receipt)?;
        let last = self.last_sequence();
        if receipt.sequence <= last {
            if receipt.sequence == last && self.last_receipt.as_ref() != Some(&receipt) {
                return Err(ProgressionError::ReceiptConflict);
            }
            return Ok(ReceiptOutcome {
                disposition: ReceiptDisposition::Replay,
                direct_income_area: AreaUnits::ZERO,
                new_rewards: Vec::new(),
                planet_restored_now: false,
            });
        }
        let expected = last
            .checked_add(1)
            .ok_or(ProgressionError::InvalidSequence)?;
        if receipt.sequence != expected {
            return Err(ProgressionError::ReceiptGap {
                expected,
                received: receipt.sequence,
            });
        }
        let world = self
            .planet_thawed
            .0
            .checked_add(receipt.newly_thawed.0)
            .ok_or(ProgressionError::PlanetOvercount)?;
        if world > self.config.planet_total_area.0 {
            return Err(ProgressionError::PlanetOvercount);
        }
        let mut updated = Vec::with_capacity(receipt.villages.len());
        for region in &receipt.villages {
            let old = self.villages[&region.id];
            let new = old
                .0
                .checked_add(region.newly_thawed.0)
                .ok_or(ProgressionError::VillageOvercount(region.id))?;
            if new
                > self
                    .config
                    .village_total(region.id)
                    .expect("validated village")
                    .0
            {
                return Err(ProgressionError::VillageOvercount(region.id));
            }
            updated.push((region.id, AreaUnits(new)));
        }
        // Check the complement partition too: a dishonest/incorrect receipt
        // cannot repeatedly credit unassigned terrain until the planet wins.
        let new_outside = self.outside_thawed.0
            .checked_add(receipt.newly_thawed.0 - regional_delta)
            .ok_or(ProgressionError::OutsideOvercount)?;
        if new_outside > self.outside_total.0 {
            return Err(ProgressionError::OutsideOvercount);
        }
        // Commit only after every conservation and boundary check passed.
        let was_restored = self.planet_restored();
        self.outside_thawed = AreaUnits(new_outside);
        self.planet_thawed = AreaUnits(world);
        let mut new_rewards = Vec::new();
        for (id, new) in updated {
            self.villages.insert(id, new);
            let total = self.config.village_total(id).expect("validated village");
            for m in &self.config.village_milestones {
                let key = RewardKey::VillageMilestone {
                    village: id,
                    milestone: m.id,
                };
                if meets(new, total, m.threshold_ppm) && !self.earned.contains_key(&key) {
                    self.earned.insert(key, m.reward);
                    new_rewards.push(EarnedReward {
                        key,
                        amount: m.reward,
                    });
                }
            }
        }
        let planet_restored_now = !was_restored && self.planet_restored();
        if planet_restored_now {
            let key = RewardKey::PlanetRestored;
            let amount = self.config.planet_completion_reward;
            self.earned.insert(key, amount);
            new_rewards.push(EarnedReward { key, amount });
        }
        let direct_income_area = receipt.newly_thawed;
        self.last_receipt = Some(receipt);
        Ok(ReceiptOutcome {
            disposition: ReceiptDisposition::Applied,
            direct_income_area,
            new_rewards,
            planet_restored_now,
        })
    }

    pub fn snapshot(&self) -> ProgressionSnapshot {
        ProgressionSnapshot {
            version: PROGRESSION_VERSION,
            config: self.config.clone(),
            planet_thawed: self.planet_thawed,
            villages: self
                .villages
                .iter()
                .map(|(&id, &thawed_area)| VillageProgress { id, thawed_area })
                .collect(),
            last_receipt: self.last_receipt.clone(),
            earned: self.earned_rewards().collect(),
        }
    }
    /// Restore a trusted saved world profile, validating every state invariant.
    /// For external/imported profiles prefer `from_snapshot_for`, requiring the
    /// expected immutable config already derived from the host world/layout.
    pub fn from_snapshot(snapshot: ProgressionSnapshot) -> Result<Self, ProgressionError> {
        if snapshot.version != PROGRESSION_VERSION {
            return Err(ProgressionError::UnsupportedSnapshotVersion(
                snapshot.version,
            ));
        }
        let mut state = Self::new(snapshot.config.clone())?;
        if state.config != snapshot.config {
            return Err(ProgressionError::InvalidSnapshot("noncanonical profile"));
        }
        if snapshot.planet_thawed > state.config.planet_total_area {
            return Err(ProgressionError::PlanetOvercount);
        }
        if snapshot.villages.len() != state.villages.len() {
            return Err(ProgressionError::InvalidSnapshot(
                "missing or extra village rows",
            ));
        }
        let mut previous = None;
        let mut sum = 0u128;
        for progress in &snapshot.villages {
            if previous.is_some_and(|id| id >= progress.id) {
                return Err(ProgressionError::InvalidSnapshot(
                    "unsorted or duplicate village row",
                ));
            }
            previous = Some(progress.id);
            let total = state
                .config
                .village_total(progress.id)
                .ok_or(ProgressionError::UnknownVillage(progress.id))?;
            if progress.thawed_area > total {
                return Err(ProgressionError::VillageOvercount(progress.id));
            }
            state.villages.insert(progress.id, progress.thawed_area);
            sum += progress.thawed_area.0 as u128;
        }
        if sum > snapshot.planet_thawed.0 as u128 {
            return Err(ProgressionError::InvalidSnapshot(
                "regional area exceeds world progress",
            ));
        }
        let outside = snapshot.planet_thawed.0 - sum as u64;
        if outside > state.outside_total.0 {
            return Err(ProgressionError::OutsideOvercount);
        }
        state.outside_thawed = AreaUnits(outside);
        state.planet_thawed = snapshot.planet_thawed;
        match snapshot.last_receipt {
            None if state.planet_thawed != AreaUnits::ZERO => {
                return Err(ProgressionError::InvalidSnapshot(
                    "credited area without receipt identity",
                ));
            }
            Some(r) => {
                let (canonical, last_regional) = state.receipt_shape(r.clone())?;
                if canonical != r {
                    return Err(ProgressionError::InvalidSnapshot(
                        "noncanonical latest receipt",
                    ));
                }
                if r.newly_thawed > state.planet_thawed
                    || r.sequence > state.planet_thawed.0
                    || state.planet_thawed.0.saturating_sub(r.newly_thawed.0) < r.sequence - 1
                    || (r.sequence == 1 && r.newly_thawed != state.planet_thawed)
                {
                    return Err(ProgressionError::InvalidSnapshot(
                        "impossible latest world increment or sequence",
                    ));
                }
                if r.newly_thawed.0 - last_regional > outside {
                    return Err(ProgressionError::InvalidSnapshot(
                        "latest outside increment exceeds saved outside progress",
                    ));
                }
                for delta in &r.villages {
                    if delta.newly_thawed > state.villages[&delta.id] {
                        return Err(ProgressionError::InvalidSnapshot(
                            "latest regional increment exceeds saved region",
                        ));
                    }
                }
                state.last_receipt = Some(r);
            }
            None => {}
        }
        let expected = state.expected_earned();
        let canonical: Vec<_> = expected
            .iter()
            .map(|(&key, &amount)| EarnedReward { key, amount })
            .collect();
        if snapshot.earned != canonical {
            return Err(ProgressionError::InvalidSnapshot(
                "missing, extra, duplicate or wrong milestone ledger",
            ));
        }
        state.earned = expected;
        Ok(state)
    }
    pub fn from_snapshot_for(
        snapshot: ProgressionSnapshot,
        expected: ProgressionConfig,
    ) -> Result<Self, ProgressionError> {
        let expected = expected.validated()?;
        if snapshot.config.world != expected.world {
            return Err(ProgressionError::ForeignWorld);
        }
        if snapshot.config != expected {
            return Err(ProgressionError::ConfigMismatch);
        }
        Self::from_snapshot(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> ProgressionConfig {
        ProgressionConfig {
            world: ProgressWorldId {
                seed: 42,
                layout_version: 1,
                layout_fingerprint: 0xd90a_48f7,
            },
            planet_total_area: AreaUnits(1000),
            // Deliberately unordered IDs: canonical order stable after creation.
            villages: vec![
                VillageRegion {
                    id: 8,
                    total_area: AreaUnits(99),
                },
                VillageRegion {
                    id: 3,
                    total_area: AreaUnits(101),
                },
            ],
            village_milestones: vec![
                VillageMilestone {
                    id: 90,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 40,
                },
                VillageMilestone {
                    id: 12,
                    threshold_ppm: 250_000,
                    status: VillageStatus::LightsOn,
                    reward: 5,
                },
                VillageMilestone {
                    id: 6,
                    threshold_ppm: 500_000,
                    status: VillageStatus::Habitable,
                    reward: 15,
                },
            ],
            planet_completion_reward: 200,
        }
    }
    fn receipt(
        state: &Progression,
        sequence: u64,
        area: u64,
        regions: &[(VillageId, u64)],
    ) -> ConfirmedThawReceipt {
        ConfirmedThawReceipt {
            world: state.config().world,
            sequence,
            newly_thawed: AreaUnits(area),
            villages: regions
                .iter()
                .map(|&(id, a)| VillageThawDelta {
                    id,
                    newly_thawed: AreaUnits(a),
                })
                .collect(),
        }
    }
    fn reward(village: VillageId, milestone: u16, amount: u64) -> EarnedReward {
        EarnedReward {
            key: RewardKey::VillageMilestone { village, milestone },
            amount,
        }
    }
    fn apply(
        state: &mut Progression,
        seq: u64,
        area: u64,
        regions: &[(VillageId, u64)],
    ) -> ReceiptOutcome {
        state.apply(receipt(state, seq, area, regions)).unwrap()
    }
    fn fails_unchanged(state: &mut Progression, r: ConfirmedThawReceipt, error: ProgressionError) {
        let before = state.snapshot();
        assert_eq!(state.apply(r), Err(error));
        assert_eq!(state.snapshot(), before, "invalid receipt was not atomic");
    }

    #[test]
    fn exact_rational_milestones_and_replay_high_water() {
        let mut state = Progression::new(config()).unwrap();
        assert_eq!(state.village(3).unwrap().status, VillageStatus::Frozen);
        let first = receipt(&state, 1, 25, &[(3, 25)]);
        let outcome = state.apply(first.clone()).unwrap();
        assert_eq!(outcome.direct_income_area, AreaUnits(25));
        assert!(outcome.new_rewards.is_empty());
        assert_eq!(state.village(3).unwrap().status, VillageStatus::Thawing);
        assert_eq!(state.village(3).unwrap().fraction_ppm, 247_524);
        // 25/101 is BELOW 25%; 26/101 crosses it exactly by rational comparison.
        let second = receipt(&state, 2, 1, &[(3, 1)]);
        let out = state.apply(second.clone()).unwrap();
        assert_eq!(out.new_rewards, vec![reward(3, 12, 5)]);
        assert_eq!(state.village(3).unwrap().status, VillageStatus::LightsOn);
        for replay in [first, second.clone()] {
            let before = state.snapshot();
            let duplicate = state.apply(replay).unwrap();
            assert_eq!(duplicate.disposition, ReceiptDisposition::Replay);
            assert_eq!(duplicate.direct_income_area, AreaUnits::ZERO);
            assert!(duplicate.new_rewards.is_empty() && !duplicate.planet_restored_now);
            assert_eq!(state.snapshot(), before);
        }
        let mut conflict = second;
        conflict.newly_thawed = AreaUnits(2);
        fails_unchanged(&mut state, conflict, ProgressionError::ReceiptConflict);
        assert!(apply(&mut state, 3, 24, &[(3, 24)]).new_rewards.is_empty()); // 50/101 < half
        assert_eq!(
            apply(&mut state, 4, 1, &[(3, 1)]).new_rewards,
            vec![reward(3, 6, 15)]
        );
        assert_eq!(state.village(3).unwrap().status, VillageStatus::Habitable);
        assert_eq!(
            apply(&mut state, 5, 50, &[(3, 50)]).new_rewards,
            vec![reward(3, 90, 40)]
        );
        assert_eq!(state.village(3).unwrap().status, VillageStatus::Restored);
        assert!(!state.planet_restored());
    }

    #[test]
    fn many_milestones_once_and_whole_planet_not_just_villages() {
        let mut state = Progression::new(config()).unwrap();
        let out = apply(&mut state, 1, 200, &[(8, 99), (3, 101)]);
        assert_eq!(out.direct_income_area, AreaUnits(200));
        assert_eq!(
            out.new_rewards,
            vec![
                reward(3, 12, 5),
                reward(3, 6, 15),
                reward(3, 90, 40),
                reward(8, 12, 5),
                reward(8, 6, 15),
                reward(8, 90, 40)
            ]
        );
        assert_eq!(state.planet_fraction_ppm(), 200_000);
        assert!(!state.planet_restored() && !out.planet_restored_now);
        // A replay with a different input ordering is the same canonical receipt.
        let reordered = receipt(&state, 1, 200, &[(3, 101), (8, 99)]);
        assert_eq!(
            state.apply(reordered).unwrap().disposition,
            ReceiptDisposition::Replay
        );
        assert_eq!(apply(&mut state, 2, 799, &[]).new_rewards, vec![]);
        assert_eq!(state.planet_fraction_ppm(), 999_000);
        assert!(!state.planet_restored());
        let exact_final = receipt(&state, 3, 1, &[]);
        let won = state.apply(exact_final.clone()).unwrap();
        assert_eq!(won.direct_income_area, AreaUnits(1));
        assert_eq!(
            won.new_rewards,
            vec![EarnedReward {
                key: RewardKey::PlanetRestored,
                amount: 200
            }]
        );
        assert!(won.planet_restored_now && state.planet_restored());
        assert_eq!(state.planet_fraction_ppm(), FRACTION_PPM);
        assert_eq!(state.earned_rewards().count(), 7);
        let replay = state.apply(exact_final).unwrap();
        assert_eq!(replay.disposition, ReceiptDisposition::Replay);
        assert!(replay.new_rewards.is_empty() && !replay.planet_restored_now);
        let over = receipt(&state, 4, 1, &[]);
        fails_unchanged(&mut state, over, ProgressionError::PlanetOvercount);
    }

    #[test]
    fn outside_cache_matches_canonical_full_scan_on_restore_replay_and_failure() {
        let mut state = Progression::new(config()).unwrap();
        let check = |state: &Progression| {
            let consumed: u64 = state.villages.values().map(|v| v.0).sum();
            assert_eq!(state.outside_thawed.0, state.planet_thawed.0 - consumed);
            assert_eq!(state.outside_total, state.config.outside_total());
            assert_eq!(Progression::from_snapshot(state.snapshot()).unwrap(), *state);
        };
        check(&state);
        for (i, (area, rows)) in [(40, vec![(3, 10), (8, 15)]), (50, vec![]), (100, vec![(8, 50)])]
            .into_iter().enumerate()
        {
            let r = receipt(&state, i as u64 + 1, area, &rows);
            state.apply(r.clone()).unwrap();
            check(&state);
            assert_eq!(state.apply(r).unwrap().disposition, ReceiptDisposition::Replay);
            check(&state);
        }
        let r = receipt(&state, 4, 700, &[]);
        assert_eq!(state.apply(r), Err(ProgressionError::OutsideOvercount));
        check(&state);
    }

    #[test]
    fn invalid_receipts_cannot_mint_area_or_bonus() {
        let mut state = Progression::new(config()).unwrap();
        let mut r = receipt(&state, 1, 1, &[]);
        r.world.layout_fingerprint ^= 1;
        fails_unchanged(&mut state, r, ProgressionError::ForeignWorld);
        let r = receipt(&state, 0, 1, &[]);
        fails_unchanged(&mut state, r, ProgressionError::InvalidSequence);
        let r = receipt(&state, 2, 10, &[]);
        fails_unchanged(
            &mut state,
            r,
            ProgressionError::ReceiptGap {
                expected: 1,
                received: 2,
            },
        );
        let r = receipt(&state, 1, 0, &[]);
        fails_unchanged(
            &mut state,
            r,
            ProgressionError::InvalidReceipt("empty area receipt"),
        );
        let r = receipt(&state, 1, 10, &[(99, 1)]);
        fails_unchanged(&mut state, r, ProgressionError::UnknownVillage(99));
        let r = receipt(&state, 1, 10, &[(3, 4), (3, 5)]);
        fails_unchanged(&mut state, r, ProgressionError::DuplicateVillage(3));
        let r = receipt(&state, 1, 10, &[(3, 7), (8, 5)]);
        fails_unchanged(
            &mut state,
            r,
            ProgressionError::InvalidReceipt("regional increments exceed world receipt"),
        );
        let r = receipt(&state, 1, 102, &[(3, 102)]);
        fails_unchanged(&mut state, r, ProgressionError::VillageOvercount(3));
        let r = receipt(&state, 1, 801, &[]);
        fails_unchanged(&mut state, r, ProgressionError::OutsideOvercount);
        let r = receipt(&state, 1, 1001, &[]);
        fails_unchanged(&mut state, r, ProgressionError::PlanetOvercount);
        apply(&mut state, 1, 100, &[(3, 100)]);
        let r = receipt(&state, 2, 2, &[(3, 2)]);
        fails_unchanged(&mut state, r, ProgressionError::VillageOvercount(3));
        apply(&mut state, 2, 800, &[]);
        let r = receipt(&state, 3, 1, &[]);
        fails_unchanged(&mut state, r, ProgressionError::OutsideOvercount);
        assert_eq!(state.planet_fraction_ppm(), 900_000);
        assert!(!state.planet_restored());
    }

    #[test]
    fn canonical_saved_world_and_rewards_roundtrip_no_duplicate_after_load() {
        let mut state = Progression::new(config()).unwrap();
        let r = receipt(&state, 1, 65, &[(8, 30), (3, 35)]);
        state.apply(r.clone()).unwrap();
        let original = state.snapshot();
        let bytes = postcard::to_stdvec(&original).unwrap();
        let saved = postcard::from_bytes(&bytes).unwrap();
        let mut restore = Progression::from_snapshot_for(saved, config()).unwrap();
        assert_eq!(restore, state);
        assert_eq!(postcard::to_stdvec(&restore.snapshot()).unwrap(), bytes);
        let again = restore.apply(r).unwrap();
        assert_eq!(again.disposition, ReceiptDisposition::Replay);
        assert!(again.new_rewards.is_empty());
        assert_eq!(restore.snapshot(), original);
        let future = receipt(&restore, 2, 135, &[(3, 66), (8, 69)]);
        let out = restore.apply(future.clone()).unwrap();
        assert_eq!(
            out.new_rewards,
            vec![
                reward(3, 6, 15),
                reward(3, 90, 40),
                reward(8, 6, 15),
                reward(8, 90, 40)
            ]
        );
        assert_eq!(restore.earned_rewards().count(), 6);
        assert_eq!(
            restore.apply(future).unwrap().disposition,
            ReceiptDisposition::Replay
        );
        let mut changed = config();
        changed.planet_completion_reward += 1;
        assert_eq!(
            Progression::from_snapshot_for(original.clone(), changed),
            Err(ProgressionError::ConfigMismatch)
        );
        let mut foreign = config();
        foreign.world.seed += 1;
        assert_eq!(
            Progression::from_snapshot_for(original.clone(), foreign),
            Err(ProgressionError::ForeignWorld)
        );
        let mut tampered = original.clone();
        tampered.earned.pop();
        assert_eq!(
            Progression::from_snapshot(tampered),
            Err(ProgressionError::InvalidSnapshot(
                "missing, extra, duplicate or wrong milestone ledger"
            ))
        );
        let mut bad = original.clone();
        bad.villages[0].thawed_area = AreaUnits(102);
        assert_eq!(
            Progression::from_snapshot(bad),
            Err(ProgressionError::VillageOvercount(3))
        );
        let mut bad = original.clone();
        bad.last_receipt.as_mut().unwrap().sequence = 2;
        assert_eq!(
            Progression::from_snapshot(bad),
            Err(ProgressionError::InvalidSnapshot(
                "impossible latest world increment or sequence"
            ))
        );
        let mut bad = original;
        bad.version += 1;
        assert_eq!(
            Progression::from_snapshot(bad),
            Err(ProgressionError::UnsupportedSnapshotVersion(
                PROGRESSION_VERSION + 1
            ))
        );
    }

    #[test]
    fn invalid_config_and_nonfinite_area_rejected() {
        let mut c = config();
        c.villages[0].id = c.villages[1].id;
        assert!(Progression::new(c).is_err());
        let mut c = config();
        c.villages[0].total_area = AreaUnits(1000);
        assert!(Progression::new(c).is_err());
        let mut c = config();
        c.planet_total_area = AreaUnits::ZERO;
        assert!(Progression::new(c).is_err());
        let mut c = config();
        c.village_milestones[0].threshold_ppm = 0;
        assert!(Progression::new(c).is_err());
        let mut c = config();
        c.village_milestones[0].id = c.village_milestones[1].id;
        assert!(Progression::new(c).is_err());
        let mut c = config();
        c.village_milestones[0].status = VillageStatus::LightsOn;
        assert!(Progression::new(c).is_err());
        for area in [f64::NAN, f64::INFINITY, -0.01, 1e30] {
            assert_eq!(
                AreaUnits::from_cumulative_m2_floor(area),
                Err(ProgressionError::InvalidArea)
            );
        }
        assert_eq!(
            AreaUnits::from_cumulative_m2_floor(1.25).unwrap(),
            AreaUnits(1_250_000)
        );
        assert_eq!(
            AreaUnits::from_cumulative_m2_floor(0.0000008).unwrap(),
            AreaUnits::ZERO
        );
    }

    #[test]
    fn exact_thresholds_do_not_overflow_large_planet_area() {
        let mut c = config();
        c.planet_total_area = AreaUnits(u64::MAX);
        c.villages = vec![VillageRegion {
            id: 3,
            total_area: AreaUnits(u64::MAX),
        }];
        let mut state = Progression::new(c).unwrap();
        let below = u64::MAX / 2;
        let out = apply(&mut state, 1, below, &[(3, below)]);
        assert_eq!(out.new_rewards, vec![reward(3, 12, 5)]);
        assert_eq!(state.planet_fraction_ppm(), 499_999);
        assert_eq!(
            apply(&mut state, 2, 1, &[(3, 1)]).new_rewards,
            vec![reward(3, 6, 15)]
        );
        assert!(!state.planet_restored());
        let remaining = u64::MAX - below - 1;
        let complete = apply(&mut state, 3, remaining, &[(3, remaining)]);
        assert_eq!(
            complete.new_rewards,
            vec![
                reward(3, 90, 40),
                EarnedReward {
                    key: RewardKey::PlanetRestored,
                    amount: 200
                }
            ]
        );
        assert!(state.planet_restored());
    }
}
