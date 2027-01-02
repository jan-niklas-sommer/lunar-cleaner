//! E248 native-facing story state. This is a conservative adapter, not a
//! second frost authority or wallet. Only host-accepted E243 deltas advance it.
//! Keep the story snapshot in the same atomic save as frost, economy and host
//! receipt sequence; apply new reward keys to that wallet exactly once.
use crate::layout::ForestLayout;
use crate::progression::{
    AreaUnits, EarnedReward, ProgressWorldId, Progression, ProgressionConfig, ProgressionError,
    ProgressionSnapshot, RewardAmount, VillageMilestone, VillageStatus, VillageView,
};
use crate::receipt_regions::{
    RegionAccumulator, RegionAccumulatorSnapshot, RegionError, RegionOwner, RegionPartition, RegionalDelta,
};
use crate::thaw::{BeforeTiles, FrostCell, FrostSurface, ThawDelta};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const STORY_VERSION: u16 = 1;

/// Supplied by the immutable world/balance profile. No default game values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorySettings {
    pub village_region_extra_m: f64,
    pub village_milestones: Vec<VillageMilestone>,
    pub planet_completion_reward: RewardAmount,
}

/// Persist both ledgers together. Region accumulation retains fractional area
/// remainders and source frontier; progression retains exactly-once reward keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StorySnapshot {
    pub version: u16,
    pub regions: RegionAccumulatorSnapshot,
    pub progression: ProgressionSnapshot,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StoryError {
    Region(RegionError),
    Progression(ProgressionError),
    UnsupportedSnapshotVersion(u16),
    LedgerMismatch(&'static str),
    NonPristineSurface,
    FrostAreaMismatch { authority_m2: f64, credited_m2: f64 },
}
impl From<RegionError> for StoryError {
    fn from(e: RegionError) -> Self {
        Self::Region(e)
    }
}
impl From<ProgressionError> for StoryError {
    fn from(e: ProgressionError) -> Self {
        Self::Progression(e)
    }
}
impl fmt::Display for StoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StoryError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillagePresentation {
    pub progress: VillageView,
    /// A discrete authored milestone, not an independent light simulation.
    /// Local surface frost must still govern each window/material animation.
    pub warm_lights: bool,
    pub habitable: bool,
    pub restored: bool,
}
impl From<VillageView> for VillagePresentation {
    fn from(progress: VillageView) -> Self {
        let status = progress.status;
        Self {
            progress,
            warm_lights: status >= VillageStatus::LightsOn,
            habitable: status >= VillageStatus::Habitable,
            restored: status == VillageStatus::Restored,
        }
    }
}

/// The authoritative integer counters already owned by Progression.
/// No village status loop, nearest-territory query, snapshot or allocation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PlanetCounters {
    pub(crate) planet_thawed: AreaUnits,
    pub(crate) planet_total: AreaUnits,
    pub(crate) villages_total: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoryHud {
    pub world: ProgressWorldId,
    pub planet_thawed: AreaUnits,
    pub planet_total: AreaUnits,
    pub planet_fraction_ppm: u32,
    pub villages_total: usize,
    pub villages_restored: usize,
    pub planet_restored: bool,
    pub nearby: Option<VillagePresentation>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoryReceiptOutcome {
    pub source_sequence: u64,
    pub replay: bool,
    /// Canonical receipt area (existing E247 economy remains authoritative for
    /// direct payments); 0 for replay. Never pay this and area_units together.
    pub authority_new_area_m2: f64,
    /// Quantized cumulative progress increment, NOT a second economy payment.
    pub area_units: AreaUnits,
    pub new_rewards: Vec<EarnedReward>,
    pub planet_restored_now: bool,
}

pub struct PreviewStory {
    regions: RegionAccumulator,
    progression: Progression,
    // Derived presentation only: restore from the validated ledger, never save it.
    restored_count:usize,
}

fn configuration(
    partition: &RegionPartition,
    settings: &StorySettings,
) -> Result<ProgressionConfig, StoryError> {
    if !settings.village_region_extra_m.is_finite() || settings.village_region_extra_m < 0. {
        return Err(StoryError::Region(RegionError::InvalidPartition(
            "invalid village region reach",
        )));
    }
    Ok(ProgressionConfig {
        world: partition.world(),
        planet_total_area: partition.planet_total_units(),
        villages: partition.village_regions(),
        village_milestones: settings.village_milestones.clone(),
        planet_completion_reward: settings.planet_completion_reward,
    }
    .validated()?)
}

impl PreviewStory {
    pub fn new(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
    ) -> Result<Self, StoryError> {
        if surface.stored_tiles() != 0 {
            return Err(StoryError::NonPristineSurface);
        }
        let partition =
            RegionPartition::from_layout(layout, surface, settings.village_region_extra_m)?;
        Self::new_partition(partition, settings)
    }
    fn new_partition(
        partition: RegionPartition,
        settings: &StorySettings,
    ) -> Result<Self, StoryError> {
        let progression = Progression::new(configuration(&partition, settings)?)?;
        Ok(Self {
            progression,
            regions: RegionAccumulator::new(partition),
            restored_count:0,
        })
    }
    pub fn world(&self) -> ProgressWorldId {
        self.progression.config().world
    }
    pub fn last_source_sequence(&self) -> u64 {
        self.regions.last_source_sequence()
    }
    pub fn village(&self, id: u32) -> Option<VillagePresentation> {
        self.progression.village(id).map(Into::into)
    }
    pub fn village_at(&self, direction: DVec3) -> Option<VillagePresentation> {
        match self.regions.partition().owner_at(direction)? {
            RegionOwner::Village(id) => self.village(id),
            RegionOwner::Outside => None,
        }
    }
    pub(crate) fn planet_counters(&self) -> PlanetCounters {
        let config = self.progression.config();
        PlanetCounters {
            planet_thawed: self.progression.planet_thawed(),
            planet_total: config.planet_total_area,
            villages_total: config.villages.len(),
        }
    }
    pub fn hud(&self, direction: DVec3) -> StoryHud {
        let config = self.progression.config();
        StoryHud {
            world: self.world(),
            planet_thawed: self.progression.planet_thawed(),
            planet_total: config.planet_total_area,
            planet_fraction_ppm: self.progression.planet_fraction_ppm(),
            villages_total: config.villages.len(),
            villages_restored: self.restored_count,
            planet_restored: self.progression.planet_restored(),
            nearby: self.village_at(direction),
        }
    }
    /// Ledger for idempotent wallet reconciliation. Do not issue all entries
    /// anew on restore; the wallet must persist applied RewardKeys atomically.
    pub fn earned_rewards(&self) -> impl Iterator<Item = EarnedReward> + '_ {
        self.progression.earned_rewards()
    }

    fn compatible(
        regions: &RegionAccumulator,
        progression: &Progression,
    ) -> Result<(), StoryError> {
        if regions.partition().world() != progression.config().world
            || regions.last_progression_sequence() != progression.last_sequence()
            || regions.credited_units() != progression.planet_thawed()
        {
            return Err(StoryError::LedgerMismatch("world, sequence or planet area"));
        }
        let mut sum = 0u64;
        for v in &progression.config().villages {
            let actual = progression
                .village(v.id)
                .ok_or(StoryError::LedgerMismatch("missing village"))?
                .thawed_area;
            if regions.region_credited(RegionOwner::Village(v.id)) != Some(actual) {
                return Err(StoryError::LedgerMismatch("village area"));
            }
            sum = sum
                .checked_add(actual.0)
                .ok_or(StoryError::LedgerMismatch("region overflow"))?;
        }
        let outside = progression
            .planet_thawed()
            .0
            .checked_sub(sum)
            .ok_or(StoryError::LedgerMismatch("outside overflow"))?;
        if regions
            .region_credited(RegionOwner::Outside)
            .unwrap_or(AreaUnits::ZERO)
            != AreaUnits(outside)
        {
            return Err(StoryError::LedgerMismatch("outside area"));
        }
        Ok(())
    }

    /// Accept a freshly applied authoritative host delta. `previous_frost`
    /// must return the old scalar for every cell of each changed tile, including
    /// unchanged cells in those tiles. Capture before mutation (or record the
    /// exact authoritative pre-values); after-only reconstruction is invalid.
    /// This method only consumes accepted host receipts, never guest deltas.
    /// The two accounting ledgers publish together or not at all. Older exact
    /// source sequences are ignored because they may no longer match current
    /// frost; latest replay validates its exact regional receipt identity.
    pub fn accept_authority(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        delta: &ThawDelta,
        previous_frost: impl FnMut(FrostCell) -> Option<u8>,
    ) -> Result<StoryReceiptOutcome, StoryError> {
        self.accept_partitioned(sequence, delta, |regions| {
            regions.partition().partition_delta(after, delta, previous_frost)
        })
    }

    /// Native receipt path with actual E243 tile preimages, not an arbitrary
    /// closure claiming they were pristine. Historical V1 snapshots retained
    /// their exact cell-summed last delta; accept its genuine latest replay
    /// only by reproducing the old exact calculation if the fast bits differ.
    pub(crate) fn accept_authority_with_before(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        delta: &ThawDelta,
        before: &BeforeTiles,
    ) -> Result<StoryReceiptOutcome, StoryError> {
        self.accept_partitioned(sequence, delta, |regions| {
            let local = regions.partition().partition_delta_with_before(after, delta, before)?;
            if sequence == regions.last_source_sequence()
                && !regions.matches_latest_delta(sequence, &local)
            {
                // No fuzzy replay matching or ledger change. RegionAccumulator
                // still compares the old receipt exactly, or rejects it.
                regions.partition().partition_delta(after, delta, |c| before.frost_cell(c))
            } else {
                Ok(local)
            }
        })
    }

    fn accept_partitioned(
        &mut self,
        sequence: u64,
        delta: &ThawDelta,
        partition: impl FnOnce(&RegionAccumulator) -> Result<RegionalDelta, RegionError>,
    ) -> Result<StoryReceiptOutcome, StoryError> {
        if sequence == 0 {
            return Err(RegionError::InvalidSequence.into());
        }
        let mut out = StoryReceiptOutcome {
            source_sequence: sequence,
            replay: false,
            authority_new_area_m2: 0.,
            area_units: AreaUnits::ZERO,
            new_rewards: Vec::new(),
            planet_restored_now: false,
        };
        if sequence < self.last_source_sequence() {
            out.replay = true;
            return Ok(out);
        }
        let local = partition(&self.regions)?;
        // Both ledgers are already valid live state. Stage them privately;
        // never serialize, re-parse or revalidate a historic snapshot for an
        // ordinary hit. Immutable geometry is shared, changed sums are not.
        let mut regions=self.regions.clone();
        let mut progression = self.progression.clone();
        let applied = regions.apply(sequence, local)?;
        if applied.replay {
            out.replay = true;
            return Ok(out);
        }
        out.authority_new_area_m2 = delta.newly_thawed_m2;
        if let Some(r) = applied.progression_receipt {
            let p = progression.apply(r)?;
            out.area_units = p.direct_income_area;
            out.new_rewards = p.new_rewards;
            out.planet_restored_now = p.planet_restored_now;
        }
        Self::compatible(&regions, &progression)?;
        // Reward keys are exactly-once and the sorted status thresholds are
        // monotonic. Only the FIRST Restored milestone counts a village, even
        // for a valid profile with several successive Restored milestones.
        if !out.new_rewards.is_empty() {
            if let Some(first)=progression.config().village_milestones.iter().find(|m|m.status==VillageStatus::Restored){
                self.restored_count+=out.new_rewards.iter().filter(|r|matches!(r.key,
                    crate::progression::RewardKey::VillageMilestone{milestone,..} if milestone==first.id)).count();
            }
        }
        self.regions = regions;
        self.progression = progression;
        Ok(out)
    }

    pub fn snapshot(&self) -> StorySnapshot {
        StorySnapshot {
            version: STORY_VERSION,
            regions: self.regions.snapshot(),
            progression: self.progression.snapshot(),
        }
    }

    /// Load only from the same atomic save's authoritative frost. The expected
    /// config/layout is regenerated, then the two exact ledgers cross-checked.
    /// The final physical-area check permits only per-bucket fractional-unit
    /// residue and floating summation error, not replayed area/milestones.
    pub fn restore(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
        snapshot: StorySnapshot,
    ) -> Result<Self, StoryError> {
        let partition =
            RegionPartition::from_layout(layout, surface, settings.village_region_extra_m)?;
        Self::restore_partition(partition, surface, settings, snapshot)
    }
    /// Compact read-only StoryView restore uses the already independently
    /// verified frozen region recipe. Compare exact canonical scalar buckets
    /// first, then the original immutable progression/total-area rules.
    /// No synthetic source receipt or legacy leaf list.
    pub(crate) fn restore_compact_partition(
        partition:RegionPartition,surface:&FrostSurface,settings:&StorySettings,snapshot:StorySnapshot,
    )->Result<Self,StoryError>{
        let physical=partition.project_compact_regions(surface)?;
        snapshot.regions.validate_compact_projection(&physical)?;
        Self::restore_partition(partition,surface,settings,snapshot)
    }

    fn restore_partition(
        partition: RegionPartition,
        surface: &FrostSurface,
        settings: &StorySettings,
        snapshot: StorySnapshot,
    ) -> Result<Self, StoryError> {
        if snapshot.version != STORY_VERSION {
            return Err(StoryError::UnsupportedSnapshotVersion(snapshot.version));
        }
        let expected = configuration(&partition, settings)?;
        let progression = Progression::from_snapshot_for(snapshot.progression, expected)?;
        let regions = RegionAccumulator::restore(partition, snapshot.regions)?;
        Self::compatible(&regions, &progression)?;
        let authority_m2 = surface.thawed_area_m2();
        let credited_m2 = regions.credited_units().as_m2();
        let bucket_residual = regions.partition().capacities().count() as f64 * 2e-6;
        // Canonical surface sums sparse tile/cell quadrilaterals; tolerate
        // numeric reduction order, not an arbitrary balance percentage.
        let numeric = authority_m2.abs().max(credited_m2.abs()) * 1e-8 + 1e-8;
        if !authority_m2.is_finite()
            || authority_m2 < credited_m2 - numeric
            || authority_m2 - credited_m2 > bucket_residual + numeric
        {
            return Err(StoryError::FrostAreaMismatch {
                authority_m2,
                credited_m2,
            });
        }
        let restored_count=progression.config().villages.iter()
            .filter(|v|progression.village(v.id).is_some_and(|p|p.status==VillageStatus::Restored)).count();
        Ok(Self {
            regions,
            progression,
            restored_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::RewardKey;
    use crate::{receipt_regions::RegionTerritory, thaw::FULL_FROST};
    fn settings() -> StorySettings {
        StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 200_000,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 600_000,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        }
    }
    fn make(surface: &FrostSurface) -> RegionPartition {
        RegionPartition::from_territories(
            42,
            1,
            surface,
            vec![
                RegionTerritory {
                    id: 12,
                    direction: DVec3::X,
                    radius_m: 3.,
                },
                RegionTerritory {
                    id: 31,
                    direction: DVec3::Z,
                    radius_m: 3.,
                },
            ],
        )
        .unwrap()
    }
    #[test]
    fn one_village_lights_and_rewards_once_then_whole_world_completion() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = make(&frost);
        let mut story = PreviewStory::new_partition(p.clone(), &settings()).unwrap();
        let before = frost.clone();
        let d = frost.apply_disc(DVec3::X, 3.01, FULL_FROST).unwrap();
        let r = story
            .accept_authority(1, &frost, &d, |c| before.frost_cell(c))
            .unwrap();
        assert_eq!(r.new_rewards.len(), 3);
        assert_eq!(r.authority_new_area_m2, d.newly_thawed_m2);
        let first = story.hud(DVec3::X);
        assert_eq!(story.planet_counters(), PlanetCounters{planet_thawed:first.planet_thawed,
            planet_total:first.planet_total,villages_total:first.villages_total});
        assert_eq!(first.villages_restored, 1);
        assert!(first.nearby.unwrap().warm_lights);
        assert!(!first.planet_restored);
        assert!(!story.hud(DVec3::Z).nearby.unwrap().warm_lights);
        assert!(story.hud(DVec3::NEG_X).nearby.is_none());
        assert!(
            story
                .accept_authority(1, &frost, &d, |c| before.frost_cell(c))
                .unwrap()
                .replay
        );
        let bytes = postcard::to_stdvec(&story.snapshot()).unwrap();
        story = PreviewStory::restore_partition(
            p.clone(),
            &frost,
            &settings(),
            postcard::from_bytes(&bytes).unwrap(),
        )
        .unwrap();
        assert_eq!(postcard::to_stdvec(&story.snapshot()).unwrap(), bytes);
        assert_eq!(story.hud(DVec3::X), first);
        let before = frost.clone();
        let d2 = frost
            .apply_disc(DVec3::X, std::f64::consts::PI * 20., FULL_FROST)
            .unwrap();
        let r = story
            .accept_authority(2, &frost, &d2, |c| before.frost_cell(c))
            .unwrap();
        assert!(r.planet_restored_now);
        assert_eq!(r.new_rewards.len(), 4);
        assert!(
            r.new_rewards
                .iter()
                .any(|r| r.key == RewardKey::PlanetRestored)
        );
        assert_eq!(story.earned_rewards().count(), 7);
        assert_eq!(story.hud(DVec3::X).planet_thawed, p.planet_total_units());
        let replay = story.accept_authority(1, &frost, &d, |_| None).unwrap();
        assert!(
            replay.replay && replay.new_rewards.is_empty() && replay.authority_new_area_m2 == 0.
        );
        println!(
            "STORY_EXACT_WIN_OK {} units, 7 distinct rewards",
            p.planet_total_units().0
        );
    }
    #[test]
    fn paired_full_tile_receipt_replays_exact_old_or_new_latest_ledger() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = make(&frost);
        let old = frost.clone();
        let (delta, before) = frost.apply_budgeted_disc_with_before(
            DVec3::X, std::f64::consts::PI * 20., old.total_area_m2() + 1.,
        ).unwrap();
        // Old snapshots contain the original cell-summed last receipt.
        let mut legacy = PreviewStory::new_partition(p.clone(), &settings()).unwrap();
        let old_outcome = legacy.accept_authority(1, &frost, &delta, |c| old.frost_cell(c)).unwrap();
        assert!(old_outcome.planet_restored_now);
        let restored_villages=legacy.hud(DVec3::X).villages_restored;
        let legacy_bytes = postcard::to_stdvec(&legacy.snapshot()).unwrap();
        let mut restored = PreviewStory::restore_partition(p.clone(), &frost, &settings(),
            postcard::from_bytes(&legacy_bytes).unwrap()).unwrap();
        let replay = restored.accept_authority_with_before(1, &frost, &delta, &before).unwrap();
        assert!(replay.replay && replay.new_rewards.is_empty() && replay.authority_new_area_m2 == 0.);
        assert_eq!(postcard::to_stdvec(&restored.snapshot()).unwrap(), legacy_bytes);
        assert_eq!(restored.hud(DVec3::X).villages_restored,restored_villages);
        // New receipts and their replays use the same paired tile arithmetic.
        let mut fast = PreviewStory::new_partition(p.clone(), &settings()).unwrap();
        let out = fast.accept_authority_with_before(1, &frost, &delta, &before).unwrap();
        assert!(out.planet_restored_now);
        assert_eq!(out.authority_new_area_m2, delta.newly_thawed_m2);
        assert_eq!(fast.hud(DVec3::X).planet_thawed, p.planet_total_units());
        let snap = fast.snapshot();
        assert!(fast.accept_authority_with_before(1, &frost, &delta, &before).unwrap().replay);
        assert_eq!(fast.snapshot(), snap);
        let mut wrong = delta.clone();
        wrong.changed_cells += 1;
        assert!(fast.accept_authority_with_before(1, &frost, &wrong, &before).is_err());
        assert_eq!(fast.snapshot(), snap);
    }
    #[test]
    fn errors_atomic_and_tampered_snapshot_rejected() {
        let mut frost = FrostSurface::new(20., 32).unwrap();
        let p = make(&frost);
        let mut story = PreviewStory::new_partition(p.clone(), &settings()).unwrap();
        let before = frost.clone();
        let d = frost.apply_disc(DVec3::X, 2., FULL_FROST).unwrap();
        let initial = story.snapshot();
        assert!(story.accept_authority(1, &frost, &d, |_| None).is_err());
        assert!(
            story
                .accept_authority(2, &frost, &d, |c| before.frost_cell(c))
                .is_err()
        );
        assert_eq!(story.snapshot(), initial);
        story
            .accept_authority(1, &frost, &d, |c| before.frost_cell(c))
            .unwrap();
        let snap = story.snapshot();
        let mut tampered = snap.clone();
        tampered.regions = initial.regions;
        assert!(matches!(
            PreviewStory::restore_partition(p.clone(), &frost, &settings(), tampered),
            Err(StoryError::LedgerMismatch(_))
        ));
        assert!(matches!(
            PreviewStory::restore_partition(p.clone(), &before, &settings(), snap.clone()),
            Err(StoryError::FrostAreaMismatch { .. })
        ));
        let mut changed = settings();
        changed.planet_completion_reward += 1;
        assert!(
            PreviewStory::restore_partition(p.clone(), &frost, &changed, snap.clone()).is_err()
        );
        let mut invalid = settings();
        invalid.village_milestones.clear();
        assert!(PreviewStory::new_partition(p, &invalid).is_err());
        assert_eq!(story.snapshot(), snap);
    }
    #[test]
    fn fine_frost_fraction_roundtrip_conserves_progress() {
        let mut frost = FrostSurface::new(2000., 262144).unwrap();
        let p = make(&frost);
        let mut story = PreviewStory::new_partition(p.clone(), &settings()).unwrap();
        let mut physical = 0.;
        for seq in 1..=4 {
            let before = frost.clone();
            let d = frost.apply_budgeted_disc(DVec3::X, 0.35, 0.06).unwrap();
            let r = story
                .accept_authority(seq, &frost, &d, |c| before.frost_cell(c))
                .unwrap();
            physical += r.authority_new_area_m2;
            assert!(r.new_rewards.is_empty());
        }
        assert!((physical - story.hud(DVec3::X).planet_thawed.as_m2()).abs() < 2e-6);
        let bytes = postcard::to_stdvec(&story.snapshot()).unwrap();
        let restored = PreviewStory::restore_partition(
            p,
            &frost,
            &settings(),
            postcard::from_bytes(&bytes).unwrap(),
        )
        .unwrap();
        assert_eq!(restored.last_source_sequence(), 4);
        assert_eq!(postcard::to_stdvec(&restored.snapshot()).unwrap(), bytes);
        assert!(!restored.hud(DVec3::X).planet_restored);
    }
}
