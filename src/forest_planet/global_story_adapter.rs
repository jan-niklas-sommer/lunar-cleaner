//! E248 glue between the real E247 host frost receipts and existing
//! PreviewStory. There is deliberately no new frost, progression or wallet
//! authority. The host already credits direct income exactly once per newly
//! thawed square metre. Milestone keys are returned for presentation and a
//! future explicit keyed bonus wallet integration; never re-credit story area.
use crate::{
    global_heat::GlobalHeatReceipt,
    layout::ForestLayout,
    preview_story::{
        PreviewStory, StoryError, StoryHud, StoryReceiptOutcome, StorySettings, StorySnapshot,
        VillagePresentation,
    },
    progression::ProgressWorldId,
    thaw::{BeforeTiles, FrostSurface, ThawDelta},
};
use bevy::{math::DVec3, prelude::Resource};
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum GlobalStoryError {
    Story(StoryError),
    InvalidReceipt(&'static str),
    SourceSequenceOverflow,
    /// A mutation/replay or missed callback cannot be disguised by assigning
    /// a different source sequence; reconcile against the one host frontier.
    AuthorityFrontier {
        expected_m2: f64,
        supplied_m2: f64,
    },
    FrostPaidMismatch {
        frost_m2: f64,
        paid_m2: f64,
    },
    QuantizedAreaMismatch {
        credited_m2: f64,
        paid_m2: f64,
    },
    ForeignSurface,
}
impl From<StoryError> for GlobalStoryError {
    fn from(e: StoryError) -> Self {
        Self::Story(e)
    }
}
impl fmt::Display for GlobalStoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for GlobalStoryError {}

// Same narrow physical-area tolerance as the E249 preview wallet adapter.
// This compares two sums over the same authoritative receipts, not currency.
fn area_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && a >= 0.
        && b >= 0.
        && (a - b).abs() <= (a.abs().max(b.abs()) * 2e-12).clamp(1e-10, 1e-4)
}
fn frost_paid_matches(surface: &FrostSurface, paid_m2: f64) -> Result<(), GlobalStoryError> {
    let frost_m2 = surface.thawed_area_m2();
    if !area_matches(frost_m2, paid_m2) {
        return Err(GlobalStoryError::FrostPaidMismatch { frost_m2, paid_m2 });
    }
    Ok(())
}
fn quantized_area_matches(story: &PreviewStory, paid_m2: f64) -> Result<(), GlobalStoryError> {
    let view = story.planet_counters();
    let credited_m2 = view.planet_thawed.as_m2();
    // Existing partition maintains one fractional unit remainder (up to two
    // near completion) per region, plus one outside bucket. Do not quantize
    // each pulse independently or reconstruct by rounded HUD percentage.
    let residue = (view.villages_total as f64 + 1.) * 2e-6;
    let numeric = paid_m2.abs().max(credited_m2.abs()) * 1e-8 + 1e-8;
    if !paid_m2.is_finite()
        || paid_m2 < credited_m2 - numeric
        || paid_m2 - credited_m2 > residue + numeric
    {
        return Err(GlobalStoryError::QuantizedAreaMismatch {
            credited_m2,
            paid_m2,
        });
    }
    Ok(())
}

/// Host-only resource, backed by the existing PreviewStory and its exact
/// persisted source/reward ledgers. paid_frontier is a checked *mirror* of
/// the host's confirmed area, never a source of payouts or independent save
/// datum. Restore reconstructs it from the real FrostSurface and wallet.
#[derive(Resource)]
pub struct GlobalStoryAdapter {
    story: PreviewStory,
    paid_frontier: f64,
    radius_bits: u64,
    resolution: u32,
}
impl GlobalStoryAdapter {
    pub fn new(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
    ) -> Result<Self, GlobalStoryError> {
        let story = PreviewStory::new(layout, surface, settings)?;
        Ok(Self {
            story,
            paid_frontier: 0.,
            radius_bits: surface.radius_m().to_bits(),
            resolution: surface.face_resolution(),
        })
    }
    pub fn restore_host(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
        snapshot: StorySnapshot,
        paid_m2: f64,
    ) -> Result<Self, GlobalStoryError> {
        frost_paid_matches(surface, paid_m2)?;
        let story = PreviewStory::restore(layout, surface, settings, snapshot)?;
        quantized_area_matches(&story, paid_m2)?;
        Ok(Self {
            story,
            paid_frontier: paid_m2,
            radius_bits: surface.radius_m().to_bits(),
            resolution: surface.face_resolution(),
        })
    }
    pub fn world(&self) -> ProgressWorldId {
        self.story.world()
    }
    pub fn last_source_sequence(&self) -> u64 {
        self.story.last_source_sequence()
    }
    pub fn next_source_sequence(&self) -> Result<u64, GlobalStoryError> {
        self.last_source_sequence()
            .checked_add(1)
            .ok_or(GlobalStoryError::SourceSequenceOverflow)
    }
    pub(crate) fn planet_counters(&self) -> crate::preview_story::PlanetCounters {
        self.story.planet_counters()
    }
    pub fn hud(&self, direction: DVec3) -> StoryHud {
        self.story.hud(direction)
    }
    pub fn village(&self, id: u32) -> Option<VillagePresentation> {
        self.story.village(id)
    }
    pub fn village_at(&self, direction: DVec3) -> Option<VillagePresentation> {
        self.story.village_at(direction)
    }
    fn check_profile(&self, surface: &FrostSurface) -> Result<(), GlobalStoryError> {
        if self.radius_bits != surface.radius_m().to_bits()
            || self.resolution != surface.face_resolution()
        {
            return Err(GlobalStoryError::ForeignSurface);
        }
        Ok(())
    }

    /// Safe initial/native bridge: canonical surface is still the exact
    /// synchronous after-state of this individual receipt. Computes full
    /// sparse physical area to verify the source frontier; for high-frequency
    /// runtime use the paid-frontier variant after the same validation contract.
    pub fn accept_global_receipt(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        receipt: &GlobalHeatReceipt,
    ) -> Result<StoryReceiptOutcome, GlobalStoryError> {
        validate_pulse(receipt)?;
        self.accept_host_delta(sequence, after, &receipt.delta, &receipt.before)
    }
    /// O(changed cells + existing regional buckets), no global sparse area
    /// rescan. Pass ONLY the actual authoritative cumulative paid area (e.g.
    /// economy.area before the tick plus the sum of confirmed callbacks);
    /// validate it against the real economy after the tick, never increment
    /// or spend money here. Source IDs must be stable for retries.
    pub fn accept_global_receipt_with_frontier(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        receipt: &GlobalHeatReceipt,
        paid_after_m2: f64,
    ) -> Result<StoryReceiptOutcome, GlobalStoryError> {
        validate_pulse(receipt)?;
        self.accept_host_delta_with_frontier(
            sequence,
            after,
            &receipt.delta,
            &receipt.before,
            paid_after_m2,
        )
    }
    /// Convenience for the single, synchronous local host observer where
    /// each actual receipt is visited exactly once. Replays use the explicit
    /// original sequence API instead. Zero-area accepted commands advance the
    /// source frontier only, not story area or milestone income.
    pub fn observe_next(
        &mut self,
        after: &FrostSurface,
        receipt: &GlobalHeatReceipt,
    ) -> Result<StoryReceiptOutcome, GlobalStoryError> {
        let sequence = self.next_source_sequence()?;
        self.accept_global_receipt(sequence, after, receipt)
    }
    /// Coop/other canonical host action adapter: requires the *exact prior
    /// changed-tile witness* from apply_*_with_before. An after-only replica
    /// delta is insufficient. Neither guest command nor rendered mask valid.
    pub fn accept_host_delta(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        delta: &ThawDelta,
        before: &BeforeTiles,
    ) -> Result<StoryReceiptOutcome, GlobalStoryError> {
        let paid = if sequence > self.last_source_sequence() {
            after.thawed_area_m2()
        } else {
            self.paid_frontier
        };
        self.accept_host_delta_with_frontier(sequence, after, delta, before, paid)
    }
    pub fn accept_host_delta_with_frontier(
        &mut self,
        sequence: u64,
        after: &FrostSurface,
        delta: &ThawDelta,
        before: &BeforeTiles,
        paid_after_m2: f64,
    ) -> Result<StoryReceiptOutcome, GlobalStoryError> {
        self.check_profile(after)?;
        if !delta.newly_thawed_m2.is_finite()
            || delta.newly_thawed_m2 < 0.
            || before.len() != delta.changed_tiles.len()
        {
            return Err(GlobalStoryError::InvalidReceipt(
                "invalid canonical delta/before witness",
            ));
        }
        // Existing PreviewStory validates source gaps and exact latest replay,
        // uses exact paired tile/cell evidence and publishes ledgers atomically.
        // A newly labelled duplicate cannot grow the mirrored paid frontier.
        let fresh = sequence > self.last_source_sequence();
        if fresh {
            let expected_m2 = self.paid_frontier + delta.newly_thawed_m2;
            if !area_matches(expected_m2, paid_after_m2) {
                return Err(GlobalStoryError::AuthorityFrontier {
                    expected_m2,
                    supplied_m2: paid_after_m2,
                });
            }
        }
        let outcome = self
            .story
            .accept_authority_with_before(sequence, after, delta, before)?;
        if !outcome.replay {
            self.paid_frontier = paid_after_m2;
        }
        Ok(outcome)
    }
    /// Call after the actual runtime/coop tick. Detect a skipped/duplicated
    /// observer before advertising valid HUD progress or writing a checkpoint.
    pub fn validate_confirmed_area(&self, paid_m2: f64) -> Result<(), GlobalStoryError> {
        if !area_matches(self.paid_frontier, paid_m2) {
            return Err(GlobalStoryError::AuthorityFrontier {
                expected_m2: self.paid_frontier,
                supplied_m2: paid_m2,
            });
        }
        quantized_area_matches(&self.story, paid_m2)
    }
    /// Existing versioned story snapshot. Capture in the SAME atomic save as
    /// exact authoritative frost, wallet and host frontier; not a new file,
    /// balance, reward receipt serialization or separately restorable save.
    pub fn checkpoint(
        &self,
        surface: &FrostSurface,
        paid_m2: f64,
    ) -> Result<StorySnapshot, GlobalStoryError> {
        self.check_profile(surface)?;
        self.validate_confirmed_area(paid_m2)?;
        frost_paid_matches(surface, paid_m2)?;
        Ok(self.story.snapshot())
    }
}
fn validate_pulse(receipt: &GlobalHeatReceipt) -> Result<(), GlobalStoryError> {
    let p = receipt.pulse;
    let c = receipt.contact;
    if !p.budget_m2.is_finite()
        || p.budget_m2 <= 0.
        || !p.radius_m.is_finite()
        || p.radius_m <= 0.
        || !p.reach_m.is_finite()
        || p.reach_m <= 0.
        || !c.distance_m.is_finite()
        || c.distance_m < 0.
        || !receipt.ground_reach.validates(p, c)
        || !c.point.is_finite()
        || !c.direction.is_finite()
        || (c.direction.length_squared() - 1.).abs() > 1e-8
        || receipt.delta.newly_thawed_m2 > p.budget_m2 + 1e-10
    {
        return Err(GlobalStoryError::InvalidReceipt(
            "invalid accepted heat pulse",
        ));
    }
    Ok(())
}

/// Read-only guest/rejoin presentation from the authenticated host checkpoint
/// and matching frost snapshot. No host accept, currency or reward API.
#[derive(Resource)]
pub struct GlobalStoryView {
    story: PreviewStory,
}
impl GlobalStoryView {
    pub fn from_host_snapshot(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
        snapshot: StorySnapshot,
    ) -> Result<Self, GlobalStoryError> {
        if surface.is_compact(){return Err(GlobalStoryError::ForeignSurface);}
        Ok(Self {
            story: PreviewStory::restore(layout, surface, settings, snapshot)?,
        })
    }
    /// Only the explicit selected compact story context calls this with its
    /// independently frozen actual layout/region recipe. Restore validates
    /// exact physical per-bucket scalar projection, not just planet area.
    pub(crate) fn from_compact_host_snapshot(
        partition:crate::receipt_regions::RegionPartition,surface:&FrostSurface,
        settings:&StorySettings,snapshot:StorySnapshot,
    )->Result<Self,GlobalStoryError>{
        Ok(Self{story:PreviewStory::restore_compact_partition(partition,surface,settings,snapshot)?})
    }
    /// Advance the detached/read-only selected StoryView using the exact
    /// accepted canonical guest delta and its real pre-merge tile witness.
    /// No wallet, payout or synthetic receipt; never scan all prior frost.
    pub(crate) fn advance_paged_confirmed(&mut self,sequence:u64,after:&FrostSurface,
        delta:&ThawDelta,before:&BeforeTiles)->Result<(),GlobalStoryError>{
        if !after.is_compact()||self.last_source_sequence().checked_add(1)!=Some(sequence)
            ||before.len()!=delta.changed_tiles.len(){return Err(GlobalStoryError::InvalidReceipt("paged Story frontier/witness"));}
        let result=self.story.accept_authority_with_before(sequence,after,delta,before)?;
        if result.replay{return Err(GlobalStoryError::InvalidReceipt("paged Story replay"));}
        Ok(())
    }
    pub fn world(&self) -> ProgressWorldId {
        self.story.world()
    }
    pub fn last_source_sequence(&self) -> u64 {
        self.story.last_source_sequence()
    }
    pub(crate) fn planet_counters(&self) -> crate::preview_story::PlanetCounters {
        self.story.planet_counters()
    }
    pub fn hud(&self, direction: DVec3) -> StoryHud {
        self.story.hud(direction)
    }
    pub fn village(&self, id: u32) -> Option<VillagePresentation> {
        self.story.village(id)
    }
    pub fn village_at(&self, direction: DVec3) -> Option<VillagePresentation> {
        self.story.village_at(direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_heat::{
            GroundContact, GroundReachWitness, tick_global_heat_with_receipt,
            tick_global_heat_with_standing_receipt,
        },
        layout::ForestLayoutSettings,
        preview_economy::{ForestEconomy, HeatPulse},
        progression::{RewardKey, VillageMilestone, VillageStatus},
        terrain::ForestTerrain,
        thaw::{FINE_FACE_RESOLUTION, FULL_FROST},
    };
    use std::{path::PathBuf, sync::OnceLock};

    const R: f64 = 2000.;
    fn world() -> &'static (ForestTerrain, ForestLayout) {
        static WORLD: OnceLock<(ForestTerrain, ForestLayout)> = OnceLock::new();
        WORLD.get_or_init(|| {
            let terrain = ForestTerrain::new(42, R).unwrap();
            let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
            (terrain, layout)
        })
    }
    fn economy() -> ForestEconomy {
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        ForestEconomy::load(&assets, false).expect("actual tracked balancing.toml")
    }
    // Explicit deterministic test-only thresholds and keyed bonuses. No new
    // runtime balancing defaults, no monetary bonus is paid by this adapter.
    // The true E244 village footprint is unchanged (24m clearing radius).
    fn settings() -> StorySettings {
        StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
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
    fn nearby(layout: &ForestLayout) -> crate::layout::VillageAnchor {
        *layout.villages().iter().find(|v| v.is_homebase).unwrap()
    }
    #[test]
    fn standing_breath_story_accepts_ground_only_checked_reach() {
        let (terrain, layout) = world();
        let home = nearby(layout);
        let settings = settings();
        let mut frost = FrostSurface::new(R, FINE_FACE_RESOLUTION).unwrap();
        let mut eco = economy();
        let start = eco.balance();
        let mut story = GlobalStoryAdapter::new(layout, &frost, &settings).unwrap();
        let height = 1.68;
        let origin = terrain.ground_position(home.direction).unwrap() + home.direction * height;
        let forward = -home.direction;
        let nominal = tick_global_heat_with_receipt(
            terrain,
            &mut frost,
            &mut eco,
            0.11,
            1.,
            true,
            origin,
            forward,
            None,
            |_, _| panic!("nominal reach must miss"),
        )
        .unwrap();
        assert!(nominal.receipts.is_empty());
        let result = tick_global_heat_with_standing_receipt(
            terrain,
            &mut frost,
            &mut eco,
            0.11,
            1.,
            true,
            origin,
            forward,
            None,
            height,
            |after, receipt| {
                story.observe_next(after, receipt).unwrap();
            },
        )
        .unwrap();
        assert_eq!(result.receipts.len(), 1);
        let mut receipt = result.receipts.into_iter().next().unwrap();
        let pulse = receipt.pulse;
        let contact = receipt.contact;
        assert!(contact.distance_m > f64::from(pulse.reach_m));
        assert!(receipt.ground_reach.validates(pulse, contact));
        assert!((0.0099..=0.01).contains(&eco.area()));
        assert_eq!(
            eco.area().to_bits(),
            receipt.delta.newly_thawed_m2.to_bits()
        );
        assert!((eco.balance() - start - eco.area() * eco.persistence_terms().1).abs() < 1e-12);
        let snapshot = story.checkpoint(&frost, eco.area()).unwrap();
        let witness = receipt.ground_reach;
        // A nominal-only receipt with that contact is invalid even at replay.
        receipt.ground_reach = GroundReachWitness::nominal();
        assert!(matches!(
            story.accept_global_receipt(1, &frost, &receipt),
            Err(GlobalStoryError::InvalidReceipt(_))
        ));
        receipt.ground_reach = witness;
        // No arbitrary offset, upward ray, unsupported tool or changed catalog
        // reach can masquerade as the same accepted downward standing contact.
        assert!(
            GroundReachWitness::for_contact(
                "unsupported",
                pulse,
                contact,
                Some(height),
                origin,
                forward
            )
            .is_none()
        );
        assert!(
            GroundReachWitness::for_contact("atem", pulse, contact, Some(height), origin, -forward)
                .is_none()
        );
        assert!(
            GroundReachWitness::for_contact(
                "atem",
                pulse,
                contact,
                Some(f64::NAN),
                origin,
                forward
            )
            .is_none()
        );
        receipt.contact.point += home.access_heading * 0.01;
        assert!(matches!(
            story.accept_global_receipt(1, &frost, &receipt),
            Err(GlobalStoryError::InvalidReceipt(_))
        ));
        receipt.contact = contact;
        receipt.pulse.reach_m *= 1.01;
        assert!(matches!(
            story.accept_global_receipt(1, &frost, &receipt),
            Err(GlobalStoryError::InvalidReceipt(_))
        ));
        receipt.pulse = pulse;
        receipt.contact.distance_m = 100.;
        assert!(matches!(
            story.accept_global_receipt(1, &frost, &receipt),
            Err(GlobalStoryError::InvalidReceipt(_))
        ));
        receipt.contact = contact;
        let replay = story.accept_global_receipt(1, &frost, &receipt).unwrap();
        assert!(replay.replay && replay.authority_new_area_m2 == 0.);
        assert_eq!(story.checkpoint(&frost, eco.area()).unwrap(), snapshot);
        println!(
            "E278_STANDING_STORY nominal_m={} contact_m={:.9} paid_area_m2={:.9} story_sequence={} forged_rejected=true replay_zero=true",
            pulse.reach_m,
            contact.distance_m,
            eco.area(),
            story.last_source_sequence()
        );
    }

    #[test]
    fn real_host_breath_first_village_repeat_and_atomic_rejoin() {
        let (terrain, layout) = world();
        let home = nearby(layout);
        let other = layout.villages().iter().find(|v| v.id != home.id).unwrap();
        let settings = settings();
        let mut frost = FrostSurface::new(R, FINE_FACE_RESOLUTION).unwrap();
        let mut eco = economy();
        let start = eco.balance();
        let mut adapter = GlobalStoryAdapter::new(layout, &frost, &settings).unwrap();
        assert_eq!(
            adapter.hud(home.direction).villages_total,
            layout.villages().len()
        );
        assert_eq!(
            adapter.village_at(home.direction).unwrap().progress.id,
            home.id.0
        );
        assert_eq!(
            adapter.village(home.id.0).unwrap().progress.status,
            VillageStatus::Frozen
        );
        let origin = terrain.ground_position(home.direction).unwrap() + home.direction * 0.35;
        let mut outcomes = Vec::new();
        // Exactly the same actual E247 host heat path as the interactive
        // sphere: selected configured Atem, radial hit and actual prior tiles.
        let first = tick_global_heat_with_receipt(
            terrain,
            &mut frost,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -home.direction,
            None,
            |after, r| outcomes.push(adapter.observe_next(after, r).unwrap()),
        )
        .unwrap();
        assert_eq!(first.receipts.len(), 1);
        assert!(first.rejected.is_none());
        let area = first.newly_thawed_m2();
        assert!((0.0099..=0.01).contains(&area));
        assert_eq!(outcomes.len(), 1);
        let a = &outcomes[0];
        assert_eq!(a.source_sequence, 1);
        assert_eq!(a.authority_new_area_m2.to_bits(), area.to_bits());
        assert_eq!(a.new_rewards.len(), 1);
        assert_eq!(
            a.new_rewards[0].key,
            RewardKey::VillageMilestone {
                village: home.id.0,
                milestone: 8
            }
        );
        assert_eq!(
            adapter.village(home.id.0).unwrap().progress.status,
            VillageStatus::LightsOn
        );
        assert!(!adapter.village(other.id.0).unwrap().warm_lights);
        assert_eq!(eco.area().to_bits(), area.to_bits());
        assert!((eco.balance() - start - area * eco.persistence_terms().1).abs() < 1e-12);
        adapter.validate_confirmed_area(eco.area()).unwrap();
        let before = adapter.checkpoint(&frost, eco.area()).unwrap();
        // Retrying the identical host sequence is an idempotent no-op; even
        // re-labelling it as a new sequence cannot grow authority frontier.
        let replay = adapter
            .accept_global_receipt(1, &frost, &first.receipts[0])
            .unwrap();
        assert!(
            replay.replay && replay.new_rewards.is_empty() && replay.authority_new_area_m2 == 0.
        );
        assert!(matches!(
            adapter.accept_global_receipt(2, &frost, &first.receipts[0]),
            Err(GlobalStoryError::AuthorityFrontier { .. })
        ));
        assert_eq!(adapter.checkpoint(&frost, eco.area()).unwrap(), before);
        // Repeat the actual aim: canonical receipt is empty, nothing earned.
        let repeated = tick_global_heat_with_receipt(
            terrain,
            &mut frost,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -home.direction,
            None,
            |after, r| outcomes.push(adapter.observe_next(after, r).unwrap()),
        )
        .unwrap();
        assert_eq!(repeated.newly_thawed_m2(), 0.);
        assert!(
            outcomes
                .iter()
                .skip(1)
                .all(|r| r.new_rewards.is_empty() && r.authority_new_area_m2 == 0.)
        );
        assert_eq!(eco.area().to_bits(), area.to_bits());
        // The second distinct, physically accepted local breath stays in the
        // same real village. Demonstrate bounded fast frontier entry using
        // actual paid area before the tick plus accepted synchronous receipts.
        let q = (home.direction + home.access_heading * (0.25 / R)).normalize();
        let origin2 = terrain.ground_position(q).unwrap() + q * 0.35;
        let before_second = eco.area();
        let mut paid = before_second;
        let mut second_outcomes = Vec::new();
        let second = tick_global_heat_with_receipt(
            terrain,
            &mut frost,
            &mut eco,
            0.15,
            1.,
            true,
            origin2,
            -q,
            None,
            |after, r| {
                paid += r.delta.newly_thawed_m2;
                let seq = adapter.next_source_sequence().unwrap();
                second_outcomes.push(
                    adapter
                        .accept_global_receipt_with_frontier(seq, after, r, paid)
                        .unwrap(),
                );
            },
        )
        .unwrap();
        assert_eq!(second.receipts.len(), 1);
        assert!((0.0099..=0.01).contains(&second.newly_thawed_m2()));
        assert_eq!(paid.to_bits(), eco.area().to_bits());
        assert_eq!(
            second_outcomes[0].new_rewards[0].key,
            RewardKey::VillageMilestone {
                village: home.id.0,
                milestone: 9
            }
        );
        assert_eq!(
            adapter.village(home.id.0).unwrap().progress.status,
            VillageStatus::Habitable
        );
        assert!(!adapter.hud(home.direction).planet_restored);
        adapter.validate_confirmed_area(eco.area()).unwrap();
        let snapshot = adapter.checkpoint(&frost, eco.area()).unwrap();
        let bytes = postcard::to_stdvec(&snapshot).unwrap();
        let frost_bytes = postcard::to_stdvec(&frost.snapshot()).unwrap();
        let restored_frost =
            FrostSurface::from_snapshot(postcard::from_bytes(&frost_bytes).unwrap()).unwrap();
        // Existing canonical wallet's restore hook, no story amount or earned
        // milestone sum enters this paid-area ledger.
        let mut restored_eco = economy();
        let owned: Vec<_> = (0..eco.tools().len())
            .filter(|&i| eco.is_owned(i))
            .collect();
        restored_eco
            .restore_persisted_state(
                eco.area(),
                eco.persistence_terms().2,
                &owned,
                eco.selected_index(),
            )
            .unwrap();
        assert_eq!(restored_eco.balance().to_bits(), eco.balance().to_bits());
        let mut restored = GlobalStoryAdapter::restore_host(
            layout,
            &restored_frost,
            &settings,
            postcard::from_bytes(&bytes).unwrap(),
            restored_eco.area(),
        )
        .unwrap();
        let guest = GlobalStoryView::from_host_snapshot(
            layout,
            &restored_frost,
            &settings,
            postcard::from_bytes(&bytes).unwrap(),
        )
        .unwrap();
        assert_eq!(guest.world(), restored.world());
        assert_eq!(
            guest.last_source_sequence(),
            restored.last_source_sequence()
        );
        assert_eq!(guest.hud(home.direction), adapter.hud(home.direction));
        assert_eq!(restored.hud(home.direction), adapter.hud(home.direction));
        let last = restored.last_source_sequence();
        let replay = restored
            .accept_global_receipt(last, &restored_frost, &second.receipts[0])
            .unwrap();
        assert!(replay.replay && replay.new_rewards.is_empty());
        assert_eq!(
            postcard::to_stdvec(
                &restored
                    .checkpoint(&restored_frost, restored_eco.area())
                    .unwrap()
            )
            .unwrap(),
            bytes
        );
        assert!(
            GlobalStoryAdapter::restore_host(
                layout,
                &restored_frost,
                &settings,
                snapshot.clone(),
                eco.area() + 0.01
            )
            .is_err()
        );
        let fresh = FrostSurface::new(R, FINE_FACE_RESOLUTION).unwrap();
        assert!(GlobalStoryView::from_host_snapshot(layout, &fresh, &settings, snapshot).is_err());
        println!(
            "E248_GLOBAL_REAL_RECEIPTS village={} villages={} sequence={} authority_m2={:.9} story_m2={:.9} wallet={:.9} first_lights=true habitable=true replay_zero=true rejoin=true",
            home.id.0,
            layout.villages().len(),
            last,
            eco.area(),
            guest.hud(home.direction).planet_thawed.as_m2(),
            eco.balance()
        );
    }
    #[test]
    fn real_host_delta_bridge_actual_full_village_and_fail_closed_source() {
        let (_, layout) = world();
        let home = nearby(layout);
        let settings = settings();
        // A separate coarser CPU fixture, same actual R2000 layout and stable
        // village IDs, permits a complete cap in bounded work. It checks full
        // milestone progression, not production direct tool balance.
        let mut frost = FrostSurface::new(R, 2048).unwrap();
        let mut eco = economy();
        let start = eco.balance();
        let mut adapter = GlobalStoryAdapter::new(layout, &frost, &settings).unwrap();
        let initial = adapter.checkpoint(&frost, eco.area()).unwrap();
        let (delta, before) = frost
            .apply_disc_with_before(home.direction, home.clearing_radius_m + 4., FULL_FROST)
            .unwrap();
        // BeforeTiles for a real unrelated zero-area command cannot stand in
        // for the original witness, and a skipped source is rejected.
        let (_, wrong) = frost
            .apply_disc_with_before(home.direction, home.clearing_radius_m + 4., FULL_FROST)
            .unwrap();
        assert!(
            adapter
                .accept_host_delta(1, &frost, &delta, &wrong)
                .is_err()
        );
        assert!(
            adapter
                .accept_host_delta(2, &frost, &delta, &before)
                .is_err()
        );
        assert_eq!(adapter.next_source_sequence().unwrap(), 1);
        assert_eq!(
            adapter.village(home.id.0).unwrap().progress.status,
            VillageStatus::Frozen
        );
        assert!(adapter.checkpoint(&frost, eco.area()).is_err());
        // Only the canonical host credits actual new area. Story receives
        // the contemporaneous after-state and the exact changed tiles before.
        eco.record_area(delta.newly_thawed_m2);
        let result = adapter
            .accept_host_delta_with_frontier(1, &frost, &delta, &before, eco.area())
            .unwrap();
        assert_eq!(result.new_rewards.len(), 3);
        assert_eq!(
            adapter.village(home.id.0).unwrap().progress.status,
            VillageStatus::Restored
        );
        assert_eq!(adapter.hud(home.direction).villages_restored, 1);
        assert!(!adapter.hud(home.direction).planet_restored);
        assert!((eco.balance() - start - eco.area() * eco.persistence_terms().1).abs() < 1e-12);
        let snap = adapter.checkpoint(&frost, eco.area()).unwrap();
        assert_ne!(snap, initial);
        let again = adapter
            .accept_host_delta(1, &frost, &delta, &before)
            .unwrap();
        assert!(again.replay && again.new_rewards.is_empty());
        assert!(
            adapter
                .accept_host_delta(2, &frost, &delta, &before)
                .is_err()
        );
        assert_eq!(adapter.checkpoint(&frost, eco.area()).unwrap(), snap);
        // A malformed budget cannot be presented as a true heat receipt.
        let invalid = GlobalHeatReceipt {
            contact: GroundContact {
                point: home.ground_position,
                direction: home.direction,
                distance_m: 0.1,
            },
            pulse: HeatPulse {
                budget_m2: 0.01,
                reach_m: 0.5,
                radius_m: 0.05,
            },
            ground_reach: GroundReachWitness::nominal(),
            delta,
            before,
            tool_index:eco.selected_index(),
            paid_after_m2:eco.area(),
            credited_euros:0.0, // malformed-budget negative fixture only
        };
        assert!(adapter.accept_global_receipt(2, &frost, &invalid).is_err());
        println!(
            "E248_GLOBAL_VILLAGE_RESTORED village={} area_m2={:.9} confirmed_milestone_keys=3 wallet_area_only=true",
            home.id.0,
            eco.area()
        );
    }
}
