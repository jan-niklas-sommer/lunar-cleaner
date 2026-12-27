//! E125: authoritative field-history capture and read-only orbital playback.
//! No FreshThaw FX sampling, render mesh cache, private sim clock or payouts.
use crate::{
    economy::volume::VolumeReceipt,
    planet::{
        excavation::{ExcavationReport, FieldLedger, MaterialAmounts, VolumeDelta},
        grid::PlanetGrid,
        ice::IceWorld,
        volume_round::VolumeRound,
    },
    session::{Role, RoundSetup, SimSet, SnapshotEpoch, TICK_HZ, TickVolume, types::HexId},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Separate history budget. The save adapter supplies *actual remaining*
/// bytes under its 256-MiB envelope to encode_bounded; no promise that an
/// existing near-full save always has room for a new history.
pub const MAX_HISTORY_BYTES: usize = 48 << 20;
const WORLD_PAYLOAD_LIMIT: usize = 256 << 20;
const HISTORY_VERSION: u16 = 1;
const MAGIC: &[u8; 4] = b"TL01";
const MAX_FIELDS: usize = 100_000;
const MAX_FRAMES: usize = 2048;
const SOFT_CHANGE_LIMIT: usize = 200_000;
const HARD_CHANGE_LIMIT: usize = 400_000;
const MAX_CHECKPOINTS: usize = 3;
const CHECKPOINT_FIELDS: usize = 200_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDescriptor {
    pub initial_mm_cells: MaterialAmounts,
    pub reference_cell_area_m2: f64,
    pub valid_count: u64,
}
impl FieldDescriptor {
    fn from_ledger(l: &FieldLedger) -> Self {
        Self {
            initial_mm_cells: l.initial_mm_cells,
            reference_cell_area_m2: l.reference_cell_area_m2,
            valid_count: l.valid_count,
        }
    }
    fn valid(&self) -> bool {
        self.reference_cell_area_m2.is_finite()
            && self.reference_cell_area_m2 > 0.
            && self.valid_count > 0
            && sum(self.initial_mm_cells).is_some()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldState {
    pub removed_mm_cells: MaterialAmounts,
    pub completed: bool,
}
impl FieldState {
    fn from_ledger(l: &FieldLedger) -> Self {
        Self {
            removed_mm_cells: l.removed_mm_cells,
            completed: l.completed,
        }
    }
    fn observed(self) -> bool {
        self.completed || self.removed_mm_cells.iter().any(|&v| v > 0)
    }

    fn valid(&self, meta: &FieldDescriptor) -> bool {
        sum(self.removed_mm_cells).is_some()
            && self
                .removed_mm_cells
                .iter()
                .zip(meta.initial_mm_cells)
                .all(|(&x, cap)| x <= cap)
            && (!self.completed || self.removed_mm_cells == meta.initial_mm_cells)
    }
}
fn sum(a: MaterialAmounts) -> Option<u128> {
    a.into_iter().try_fold(0u128, u128::checked_add)
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MapField {
    pub fraction_removed: f64,
    pub removed_m3: f64,
    pub completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MilestoneKind {
    ObservedBaseline,
    FirstRecordedThaw,
    FirstParallelFronts,
    FirstCompletedField,
    QuarterFields,
    HalfFields,
    ThreeQuarterFields,
    Victory,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub kind: MilestoneKind,
    pub tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    hex: HexId,
    state: FieldState,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Frame {
    tick: u64,
    receipt_seq: u64,
    changes: Vec<Change>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryArchive {
    version: u16,
    /// Guard against reusing history in a different frozen world. The caller
    /// additionally keeps the actual E114 campaign/planet identity.
    world_seed: u64,
    radius_bits: u64,
    field_count: u32,
    start_tick: u64,
    start_receipt: Option<u64>,
    latest_tick: u64,
    latest_receipt: Option<u64>,
    partial_start: bool,
    /// Adaptive sample spacing; every stored frame is an actual observed
    /// confirmed tick, not an interpolation of nonexistent history.
    resolution_ticks: u64,
    descriptors: BTreeMap<HexId, FieldDescriptor>,
    initial: BTreeMap<HexId, FieldState>,
    frames: Vec<Frame>,
    milestones: Vec<Milestone>,
}
pub type FieldStates = BTreeMap<HexId, FieldState>;

impl HistoryArchive {
    /// Saving an existing stable campaign cannot replace its real earlier
    /// history with a convenient later baseline. Adaptive compaction may
    /// merge non-milestone samples but every exact pinned state survives.
    pub(crate) fn extends_observations(&self, old: &Self) -> bool {
        self.world_seed == old.world_seed
            && self.radius_bits == old.radius_bits
            && self.field_count == old.field_count
            && self.start_tick == old.start_tick
            && self.start_receipt == old.start_receipt
            && self.partial_start == old.partial_start
            && self.initial == old.initial
            && self.latest_tick >= old.latest_tick
            && self.latest_receipt.unwrap_or(0) >= old.latest_receipt.unwrap_or(0)
            && old.milestones.iter().all(|m| {
                self.milestones.contains(m) && self.fields_at(m.tick) == old.fields_at(m.tick)
            })
    }
    pub fn first_tick(&self) -> u64 {
        self.start_tick
    }
    pub fn latest_tick(&self) -> u64 {
        self.latest_tick
    }
    pub fn observed_baseline(&self) -> bool {
        self.partial_start
    }
    pub fn resolution_ticks(&self) -> u64 {
        self.resolution_ticks
    }
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
    pub fn field_count(&self) -> u32 {
        self.field_count
    }
    pub fn milestones(&self) -> &[Milestone] {
        &self.milestones
    }
    pub fn descriptor(&self, h: HexId) -> Option<&FieldDescriptor> {
        self.descriptors.get(&h)
    }
    pub fn map_field(&self, fields: &FieldStates, h: HexId) -> MapField {
        let Some(meta) = self.descriptor(h) else {
            return MapField::default();
        };
        let state = fields.get(&h).copied().unwrap_or_default();
        let amount = sum(state.removed_mm_cells).unwrap_or(0) as f64;
        let total = sum(meta.initial_mm_cells).unwrap_or(0) as f64;
        MapField {
            fraction_removed: if total > 0. {
                amount / total
            } else if state.completed {
                1.
            } else {
                0.
            },
            removed_m3: amount * meta.reference_cell_area_m2 / 1000.,
            completed: state.completed,
        }
    }
    fn after(mut fields: FieldStates, frames: &[Frame]) -> FieldStates {
        for frame in frames {
            for c in &frame.changes {
                fields.insert(c.hex, c.state);
            }
        }
        fields
    }
    pub fn fields_at(&self, tick: u64) -> FieldStates {
        let i = self
            .frames
            .partition_point(|f| f.tick <= tick.clamp(self.start_tick, self.latest_tick));
        Self::after(self.initial.clone(), &self.frames[..i])
    }
    fn changes(&self) -> usize {
        self.frames.iter().map(|f| f.changes.len()).sum()
    }
    /// Merge chronological *absolute* field values by deterministic buckets.
    /// The observed starting state and all actual milestone frames are pinned.
    /// Preserve the last confirmed state exactly; skipped times are clearly
    /// unavailable and do not masquerade as per-tick measurements.
    fn compact_once(&mut self) -> bool {
        let before = (self.frames.len(), self.changes());
        self.resolution_ticks = self.resolution_ticks.saturating_mul(2).max(2);
        let pinned = self
            .milestones
            .iter()
            .map(|m| m.tick)
            .collect::<BTreeSet<_>>();
        let mut frames = Vec::<Frame>::new();
        for f in std::mem::take(&mut self.frames) {
            if let Some(last) = frames.last_mut().filter(|last| {
                !pinned.contains(&last.tick)
                    && !pinned.contains(&f.tick)
                    && last.tick / self.resolution_ticks == f.tick / self.resolution_ticks
            }) {
                let mut merged = std::mem::take(&mut last.changes)
                    .into_iter()
                    .map(|c| (c.hex, c.state))
                    .collect::<BTreeMap<_, _>>();
                for c in f.changes {
                    merged.insert(c.hex, c.state);
                }
                last.changes = merged
                    .into_iter()
                    .map(|(hex, state)| Change { hex, state })
                    .collect();
                last.tick = f.tick;
                last.receipt_seq = f.receipt_seq;
            } else {
                frames.push(f);
            }
        }
        self.frames = frames;
        before != (self.frames.len(), self.changes())
    }
    fn compact_limits(&mut self) -> Result<(), String> {
        while self.frames.len() > MAX_FRAMES || self.changes() > SOFT_CHANGE_LIMIT {
            let changed = self.compact_once();
            // Idle gaps may require several doublings before a bucket
            // merges; saturating span is the only true no-progress ceiling.
            if !changed && self.resolution_ticks == u64::MAX {
                break;
            }
        }
        if self.frames.len() > MAX_FRAMES || self.changes() > HARD_CHANGE_LIMIT {
            return Err("E125 history cannot fit pinned milestone frames".into());
        }
        Ok(())
    }
    fn encode_unchecked(&self) -> Result<Vec<u8>, String> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(postcard::to_stdvec(self).map_err(|e| format!("E125 history encoding: {e}"))?);
        Ok(bytes)
    }
    /// Serialize only the separately versioned archive. The owner chooses
    /// actual remaining bytes after measuring the real current save payload.
    /// Compaction runs on a private copy and never resets the live history.
    pub fn encode_bounded(&self, available_bytes: usize) -> Result<Vec<u8>, String> {
        self.validate()?;
        let limit = available_bytes
            .min(MAX_HISTORY_BYTES)
            .min(WORLD_PAYLOAD_LIMIT);
        let mut compact = self.clone();
        loop {
            let encoded = compact.encode_unchecked()?;
            if encoded.len() <= limit {
                return Ok(encoded);
            }
            let changed = compact.compact_once();
            if !changed && compact.resolution_ticks == u64::MAX {
                return Err(
                    "E125 not enough actual save space for baseline, confirmed milestones and tail"
                        .into(),
                );
            }
        }
    }

    /// A one-time guest preview uses the same exact pinned archive logic,
    /// but bounded serialization is attempted in at most twelve compaction
    /// rounds. Never allocate a full encoded 48MiB buffer just to reject
    /// it, and never compromise host archival precision or pinned history.
    pub(crate) fn encode_guest_preview(&self, limit: usize) -> Result<Vec<u8>, String> {
        use crate::save::depth::BoundedVec;
        self.validate()?;
        let limit = limit.min(MAX_HISTORY_BYTES);
        let budget = limit
            .checked_sub(MAGIC.len())
            .ok_or("E125 guest archive budget")?;
        let mut compact = self.clone();
        for pass in 0..=12 {
            if let Ok(encoded) = postcard::to_io(&compact, BoundedVec::new(budget)) {
                let body = encoded.into_inner();
                let mut bytes = Vec::with_capacity(MAGIC.len() + body.len());
                bytes.extend_from_slice(MAGIC);
                bytes.extend_from_slice(&body);
                return Ok(bytes);
            }
            if pass == 12 {
                break;
            }
            compact.compact_once();
        }
        Err("E125 guest archive cannot preserve pinned history within transfer budget".into())
    }

    pub(crate) fn latest_receipt(&self) -> Option<u64> {
        self.latest_receipt
    }

    /// Check exact stored field identity and tail against the actual installed
    /// host/guest volume. Read-only: unlike resume(), do not extend the end
    /// tick to a later heartbeat or otherwise change the shared archive.
    pub(crate) fn verified_world_tail(
        &self,
        grid: &PlanetGrid,
        world: &VolumeRound,
    ) -> Result<FieldStates, String> {
        self.validate()?;
        if self.world_seed != world.profile.seed.0
            || self.radius_bits != grid.radius().to_bits()
            || self.field_count as usize != grid.len()
            || self.latest_tick > world.simulation_tick
            || self.latest_receipt != world.accounting.last_seq()
        {
            return Err("E125 history does not match installed authoritative world".into());
        }
        let tail = self.fields_at(self.latest_tick);
        let actual = world
            .excavation
            .field_ledgers()
            .map(|(h, l)| (h, FieldState::from_ledger(l)))
            .filter(|(_, s)| s.observed())
            .collect::<FieldStates>();
        if tail != actual
            || world
                .excavation
                .field_ledgers()
                .filter(|(_, l)| FieldState::from_ledger(l).observed())
                .any(|(h, l)| self.descriptor(h) != Some(&FieldDescriptor::from_ledger(l)))
        {
            return Err("E125 replay tail differs from installed field ledger".into());
        }
        Ok(tail)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_HISTORY_BYTES || !bytes.starts_with(MAGIC) {
            return Err("E125 invalid/bounded archive header".into());
        }
        let (archive, rest): (HistoryArchive, &[u8]) =
            postcard::take_from_bytes(&bytes[MAGIC.len()..])
                .map_err(|e| format!("E125 history decode: {e}"))?;
        if !rest.is_empty() {
            return Err("E125 trailing archive bytes".into());
        }
        archive.validate()?;
        Ok(archive)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != HISTORY_VERSION
            || self.field_count == 0
            || self.field_count as usize > MAX_FIELDS
            || self.frames.len() > MAX_FRAMES
            || self.descriptors.len() > self.field_count as usize
            || self.initial.len() > self.descriptors.len()
            || self.changes() > HARD_CHANGE_LIMIT
            || !f64::from_bits(self.radius_bits).is_finite()
            || f64::from_bits(self.radius_bits) <= 0.
            || self.latest_tick < self.start_tick
            || self.resolution_ticks == 0
            || self.milestones.len() > 8
        {
            return Err("E125 invalid history bounds/version".into());
        }
        for (&hex, meta) in &self.descriptors {
            if hex.0 >= self.field_count || !meta.valid() {
                return Err(format!("E125 invalid descriptor {}", hex.0));
            }
        }
        let mut state = self.initial.clone();
        let mut tick = self.start_tick;
        let mut seq = self.start_receipt;
        for (&hex, val) in &state {
            if !self.descriptors.get(&hex).is_some_and(|m| val.valid(m)) {
                return Err("E125 invalid observed starting state".into());
            }
        }
        for frame in &self.frames {
            if frame.tick <= tick
                || frame.tick > self.latest_tick
                || seq.is_some_and(|s| frame.receipt_seq <= s)
                || frame.receipt_seq == 0
                || frame.changes.is_empty()
                || frame.changes.len() > self.field_count as usize
                || frame.changes.windows(2).any(|w| w[0].hex >= w[1].hex)
            {
                return Err("E125 nonmonotone/duplicate confirmed frame".into());
            }
            if self.resolution_ticks == 1
                && frame.receipt_seq
                    != seq.unwrap_or(0).checked_add(1).ok_or("E125 seq overflow")?
            {
                return Err("E125 sequence gap without declared history compaction".into());
            }
            for c in &frame.changes {
                let Some(meta) = self.descriptor(c.hex) else {
                    return Err("E125 change without descriptor".into());
                };
                let old = state.get(&c.hex).copied().unwrap_or_default();
                if !c.state.valid(meta)
                    || (old.completed && !c.state.completed)
                    || old
                        .removed_mm_cells
                        .iter()
                        .zip(c.state.removed_mm_cells)
                        .any(|(&a, b)| b < a)
                {
                    return Err("E125 regressive/impossible field change".into());
                }
                state.insert(c.hex, c.state);
            }
            tick = frame.tick;
            seq = Some(frame.receipt_seq);
        }
        if seq != self.latest_receipt {
            return Err("E125 archive tail receipt mismatch".into());
        }
        let mut kinds = BTreeSet::new();
        for m in &self.milestones {
            if !kinds.insert(m.kind)
                || m.tick < self.start_tick
                || m.tick > self.latest_tick
                || (m.kind != MilestoneKind::ObservedBaseline
                    && !self.frames.iter().any(|f| f.tick == m.tick))
            {
                return Err("E125 missing pinned milestone".into());
            }
        }
        if !self
            .milestones
            .iter()
            .any(|m| m.kind == MilestoneKind::ObservedBaseline && m.tick == self.start_tick)
        {
            return Err("E125 missing explicit baseline".into());
        }
        Ok(())
    }
}

#[derive(Resource, Clone, Debug)]
pub struct HistoryRecorder {
    archive: HistoryArchive,
    // Derived presentation cache rebuilt by replay when decoding history;
    // never replicated to gameplay, never used for payouts.
    tail: FieldStates,
    completed: usize,
}
impl HistoryRecorder {
    /// Old worlds begin honestly at this already observed state. For a new
    /// campaign call immediately after the validated volume world is created.
    pub fn begin(grid: &PlanetGrid, world: &VolumeRound) -> Result<Self, String> {
        if grid.len() == 0 || grid.len() > MAX_FIELDS {
            return Err("E125 invalid world field count".into());
        }
        let mut descriptors = BTreeMap::new();
        let mut initial = BTreeMap::new();
        for (h, meta) in world.excavation.field_ledgers() {
            let state = FieldState::from_ledger(meta);
            if state.observed() {
                descriptors.insert(h, FieldDescriptor::from_ledger(meta));
                initial.insert(h, state);
            }
        }
        let tick = world.simulation_tick;
        let seq = world.accounting.last_seq();
        let archive = HistoryArchive {
            version: HISTORY_VERSION,
            world_seed: world.profile.seed.0,
            radius_bits: grid.radius().to_bits(),
            field_count: grid.len() as u32,
            start_tick: tick,
            start_receipt: seq,
            latest_tick: tick,
            latest_receipt: seq,
            partial_start: tick > 0 || seq.is_some() || !initial.is_empty(),
            resolution_ticks: 1,
            descriptors,
            initial: initial.clone(),
            frames: Vec::new(),
            milestones: vec![Milestone {
                kind: MilestoneKind::ObservedBaseline,
                tick,
            }],
        };
        archive.validate()?;
        let completed = initial.values().filter(|s| s.completed).count();
        Ok(Self {
            archive,
            tail: initial,
            completed,
        })
    }
    /// After actual V4/next-version staged world load, verify the previously
    /// recorded tail against the entire authoritative sparse field ledger.
    /// Never append a guessed interval or silently replay a different world.
    pub fn resume(
        archive: HistoryArchive,
        grid: &PlanetGrid,
        world: &VolumeRound,
    ) -> Result<Self, String> {
        archive.validate()?;
        if archive.world_seed != world.profile.seed.0
            || archive.radius_bits != grid.radius().to_bits()
            || archive.field_count as usize != grid.len()
            || archive.latest_tick > world.simulation_tick
            || archive.latest_receipt != world.accounting.last_seq()
        {
            return Err("E125 history does not match loaded authoritative world".into());
        }
        let tail = archive.fields_at(archive.latest_tick);
        let actual = world
            .excavation
            .field_ledgers()
            .map(|(h, l)| (h, FieldState::from_ledger(l)))
            .filter(|(_, s)| s.observed())
            .collect::<FieldStates>();
        if tail != actual
            || world
                .excavation
                .field_ledgers()
                .filter(|(_, l)| FieldState::from_ledger(l).observed())
                .any(|(h, l)| archive.descriptor(h) != Some(&FieldDescriptor::from_ledger(l)))
        {
            return Err("E125 replay tail differs from loaded field ledger".into());
        }
        let completed = tail.values().filter(|s| s.completed).count();
        let mut archive = archive;
        archive.latest_tick = world.simulation_tick;
        Ok(Self {
            archive,
            tail,
            completed,
        })
    }
    pub fn archive(&self) -> &HistoryArchive {
        &self.archive
    }
    pub fn snapshot(&self) -> HistoryArchive {
        self.archive.clone()
    }
    fn add_milestone(&mut self, kind: MilestoneKind, tick: u64) {
        if !self.archive.milestones.iter().any(|m| m.kind == kind) {
            self.archive.milestones.push(Milestone { kind, tick });
        }
    }
    /// Feed precisely the successful post-E101 Receipt and E97 report, not
    /// render/net dirty queues (they are independent and may coalesce).
    /// Multiple causes on one field share final cumulative depths; sum only
    /// direct/auto deltas before checking that absolute final state once.
    pub fn record_confirmed(
        &mut self,
        world: &VolumeRound,
        report: &ExcavationReport,
        receipt: Option<&VolumeReceipt>,
    ) -> Result<bool, String> {
        self.record_deltas(world, &report.deltas, receipt)
    }
    fn record_deltas(
        &mut self,
        world: &VolumeRound,
        deltas: &[VolumeDelta],
        receipt: Option<&VolumeReceipt>,
    ) -> Result<bool, String> {
        let tick = world.simulation_tick;
        if tick < self.archive.latest_tick || world.profile.seed.0 != self.archive.world_seed {
            return Err("E125 wrong world/tick".into());
        }
        let Some(receipt) = receipt else {
            if !deltas.is_empty() || world.accounting.last_seq() != self.archive.latest_receipt {
                return Err("E125 unconfirmed history changes".into());
            }
            self.archive.latest_tick = tick;
            return Ok(false);
        };
        if world.accounting.last_seq() != Some(receipt.seq)
            || world.accounting.last_receipt.as_ref() != Some(receipt)
        {
            return Err("E125 receipt not confirmed by the real authoritative accounting".into());
        }
        if self.archive.latest_receipt == Some(receipt.seq) {
            return Ok(false);
        }
        if tick <= self.archive.latest_tick
            || receipt.seq
                != self
                    .archive
                    .latest_receipt
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("E125 seq overflow")?
            || deltas.is_empty()
        {
            return Err("E125 missing or nonmonotone receipt; do not invent history".into());
        }
        let mut amounts = BTreeMap::<HexId, MaterialAmounts>::new();
        let mut causes = BTreeSet::new();
        for d in deltas {
            let l = world
                .excavation
                .field(d.hex)
                .ok_or("E125 confirmed field missing")?;
            if d.hex.0 >= self.archive.field_count
                || d.hex_removed_mm_cells != l.removed_mm_cells
                || d.initial_mm_cells != l.initial_mm_cells
                || d.reference_cell_area_m2.to_bits() != l.reference_cell_area_m2.to_bits()
            {
                return Err("E125 receipt/report differs from real field ledger".into());
            }
            causes.insert(d.cause);
            let row = amounts.entry(d.hex).or_default();
            for ((target, a), b) in row.iter_mut().zip(d.direct_mm_cells).zip(d.auto_mm_cells) {
                *target = target
                    .checked_add(a)
                    .and_then(|v| v.checked_add(b))
                    .ok_or("E125 delta amount overflow")?;
            }
        }
        let mut descriptors = Vec::new();
        let mut changes = Vec::new();
        let mut newly_completed = 0;
        for (hex, m) in amounts {
            let l = world.excavation.field(hex).unwrap();
            let next = FieldState::from_ledger(l);
            let meta = FieldDescriptor::from_ledger(l);
            let old = self.tail.get(&hex).copied().unwrap_or_default();
            if !meta.valid()
                || !next.valid(&meta)
                || self.archive.descriptor(hex).is_some_and(|d| d != &meta)
                || old.completed
                || old
                    .removed_mm_cells
                    .iter()
                    .zip(m)
                    .zip(next.removed_mm_cells)
                    .any(|((&v, d), n)| v.checked_add(d) != Some(n))
            {
                return Err("E125 actual cumulative/incremental field mismatch".into());
            }
            if next.completed {
                newly_completed += 1;
            }
            descriptors.push((hex, meta));
            changes.push(Change { hex, state: next });
        }
        // A completed field must also be present in the actual booked E101
        // bonus receipt, exactly once. Visual history never issues a bonus.
        let completed_fields = changes
            .iter()
            .filter(|c| c.state.completed)
            .map(|c| c.hex)
            .collect::<BTreeSet<_>>();
        let paid = receipt
            .completed
            .iter()
            .map(|(h, _)| *h)
            .collect::<BTreeSet<_>>();
        if paid.len() != receipt.completed.len() || completed_fields != paid {
            return Err("E125 completed field/actual receipt mismatch".into());
        }
        let first = self.archive.frames.is_empty();
        let parallel = changes.len() > 1 && causes.len() > 1;
        let mut milestones = Vec::new();
        if first {
            milestones.push(MilestoneKind::FirstRecordedThaw);
        }
        if parallel {
            milestones.push(MilestoneKind::FirstParallelFronts);
        }
        let now_completed = self.completed + newly_completed;
        let total = self.archive.field_count as usize;
        if self.completed == 0 && now_completed > 0 {
            milestones.push(MilestoneKind::FirstCompletedField);
        }
        for (i, k) in [
            (1, MilestoneKind::QuarterFields),
            (2, MilestoneKind::HalfFields),
            (3, MilestoneKind::ThreeQuarterFields),
            (4, MilestoneKind::Victory),
        ] {
            if self.completed * 4 < total * i && now_completed * 4 >= total * i {
                milestones.push(k);
            }
        }
        // If a real game is already at an extreme history cap, perform the
        // bounded compaction on a staged copy, so failure cannot partially
        // alter the previously valid archive.
        if self.archive.frames.len() + 1 > MAX_FRAMES
            || self.archive.changes() + changes.len() > SOFT_CHANGE_LIMIT
        {
            let mut staged = self.clone();
            staged.install_frame(
                tick,
                receipt.seq,
                changes,
                descriptors,
                milestones,
                now_completed,
            );
            staged.archive.compact_limits()?;
            *self = staged;
        } else {
            self.install_frame(
                tick,
                receipt.seq,
                changes,
                descriptors,
                milestones,
                now_completed,
            );
        }
        Ok(true)
    }
    fn install_frame(
        &mut self,
        tick: u64,
        seq: u64,
        changes: Vec<Change>,
        descriptors: Vec<(HexId, FieldDescriptor)>,
        milestones: Vec<MilestoneKind>,
        complete: usize,
    ) {
        for (h, meta) in descriptors {
            self.archive.descriptors.entry(h).or_insert(meta);
        }
        for c in &changes {
            self.tail.insert(c.hex, c.state);
        }
        self.archive.frames.push(Frame {
            tick,
            receipt_seq: seq,
            changes,
        });
        self.archive.latest_tick = tick;
        self.archive.latest_receipt = Some(seq);
        self.completed = complete;
        for k in milestones {
            self.add_milestone(k, tick);
        }
    }
}

/// The host recorder owns only local presentation history. No network replica
/// or alternate world clock is registered. Epoch transitions never reuse a
/// recorder; a staged saved archive is installed after the new epoch is set.
#[derive(Resource, Default)]
pub struct HistoryRuntime {
    epoch: Option<u64>,
    recorder: Option<HistoryRecorder>,
    error: Option<String>,
    synthetic_review: bool,
}
impl HistoryRuntime {
    /// Direct excavation fixtures bypass the fixed-tick reporting stream.
    /// They are not a campaign time-lapse. Mark only an explicitly isolated
    /// Review/Solo world, immediately before its synthetic mutation.
    pub(crate) fn suspend_synthetic_review(world: &mut World) -> Result<(), String> {
        if crate::test_world::for_world(world).mode() != crate::test_world::Mode::Review
            || world.get_resource::<Role>() != Some(&Role::Solo)
        {
            return Err("E125 synthetic fixture requires a marked Solo Review world".into());
        }
        let epoch = world.resource::<SnapshotEpoch>().0;
        if let Some(mut runtime) = world.get_resource_mut::<Self>() {
            *runtime = Self {
                epoch: Some(epoch),
                synthetic_review: true,
                ..default()
            };
        }
        Ok(())
    }

    pub fn archive(&self, epoch: u64) -> Option<&HistoryArchive> {
        (self.epoch == Some(epoch) && self.error.is_none())
            .then(|| self.recorder.as_ref().map(HistoryRecorder::archive))
            .flatten()
    }
    pub fn error(&self, epoch: u64) -> Option<&str> {
        (self.epoch == Some(epoch))
            .then(|| self.error.as_deref())
            .flatten()
    }
    pub(crate) fn loaded(epoch: u64, recorder: Option<HistoryRecorder>) -> Self {
        Self {
            epoch: recorder.as_ref().map(|_| epoch),
            recorder,
            error: None,
            synthetic_review: false,
        }
    }
    /// Call from a save capture on the main world. Non-recording legacy
    /// clients keep their byte-exact old schema. A runtime fault on an active
    /// campaign is a save error, not permission to silently discard history.
    pub(crate) fn capture(world: &World) -> Result<Option<HistoryArchive>, String> {
        let Some(runtime) = world.get_resource::<Self>() else {
            return Ok(None);
        };
        let Some(volume) = world.get_resource::<IceWorld>().and_then(IceWorld::volume) else {
            return Ok(None);
        };
        if world.get_resource::<Role>() == Some(&Role::Guest) {
            return Err("E125 history capture belongs to the host".into());
        }
        let epoch = world.resource::<SnapshotEpoch>().0;
        if runtime.epoch == Some(epoch) && runtime.synthetic_review {
            if crate::test_world::for_world(world).mode() != crate::test_world::Mode::Review {
                return Err("E125 synthetic fixture history cannot enter a normal save".into());
            }
            return Ok(None);
        }
        if let Some(error) = runtime.error(epoch) {
            return Err(error.into());
        }
        let grid = world.resource::<PlanetGrid>();
        if let Some(archive) = runtime.archive(epoch) {
            // Validate actual cumulative tail in the detached save worker;
            // cheap receipt/tick/identity check here, never scan every field
            // on each frame in the live recorder.
            if archive.latest_receipt != volume.accounting.last_seq()
                || archive.latest_tick > volume.simulation_tick
                || archive.world_seed != volume.profile.seed.0
                || archive.radius_bits != grid.radius().to_bits()
                || archive.field_count as usize != grid.len()
            {
                return Err("E125 active archive differs from the world being saved".into());
            }
            return Ok(Some(archive.clone()));
        }
        // New round saved before the very first fixed tick; or genuinely
        // historical non-CP02 world. Exact observed baseline, not a replay.
        Ok(Some(HistoryRecorder::begin(grid, volume)?.snapshot()))
    }
    fn bind(&mut self, epoch: u64, role: Role, grid: Option<&PlanetGrid>, ice: Option<&IceWorld>) {
        let (Some(grid), Some(volume)) = (grid, ice.and_then(IceWorld::volume)) else {
            *self = Self::default();
            return;
        };
        if role == Role::Guest {
            *self = Self::default();
            return;
        }
        if self.epoch == Some(epoch) {
            return;
        }
        *self = Self {
            epoch: Some(epoch),
            ..default()
        };
        match HistoryRecorder::begin(grid, volume) {
            Ok(r) => self.recorder = Some(r),
            Err(e) => {
                error!("E125 baseline: {e}");
                self.error = Some(e);
            }
        }
    }
}

/// The ordinary SimSet chain applies gameplay, books actual E101 receipt and
/// only then records the result. Pre-thaw binding ensures the very first
/// actual hole is not lost to a post-thaw starting sample.
pub struct HistoryPlugin;
impl Plugin for HistoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HistoryRuntime>()
            .add_systems(RoundSetup, reset_history)
            .add_systems(
                FixedUpdate,
                (
                    bind_history.in_set(SimSet::Tools),
                    receive_history.in_set(SimSet::AfterThaw),
                ),
            );
    }
}
fn reset_history(mut runtime: ResMut<HistoryRuntime>) {
    *runtime = HistoryRuntime::default();
}
fn bind_history(
    mut runtime: ResMut<HistoryRuntime>,
    epoch: Res<SnapshotEpoch>,
    role: Res<Role>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
) {
    runtime.bind(epoch.0, *role, grid.as_deref(), ice.as_deref());
}
fn receive_history(
    mut runtime: ResMut<HistoryRuntime>,
    epoch: Res<SnapshotEpoch>,
    role: Res<Role>,
    ice: Option<Res<IceWorld>>,
    confirmed: Option<Res<TickVolume>>,
) {
    if *role == Role::Guest || runtime.epoch != Some(epoch.0) || runtime.error.is_some() {
        return;
    }
    let Some(volume) = ice.as_ref().and_then(|i| i.volume()) else {
        return;
    };
    let (Some(recorder), Some(tick)) = (runtime.recorder.as_mut(), confirmed) else {
        return;
    };
    if let Err(e) = recorder.record_deltas(volume, &tick.deltas, tick.receipt.as_ref()) {
        error!("E125 confirmed archive fault (retaining previous valid prefix): {e}");
        runtime.error = Some(e);
    }
}

#[derive(Clone, Debug)]
struct Checkpoint {
    index: usize,
    fields: FieldStates,
}
/// Independent, immutable snapshot for orbit/replay. It can coexist with a
/// live round, including in paused UI; no mutable IceWorld/Wallet/Clock access.
pub struct Playback {
    archive: HistoryArchive,
    fields: FieldStates,
    index: usize,
    tick: u64,
    fractional_ticks: f64,
    playing: bool,
    speed: f64,
    checkpoints: Vec<Checkpoint>,
}
impl Playback {
    pub fn new(archive: HistoryArchive) -> Result<Self, String> {
        archive.validate()?;
        let tick = archive.first_tick();
        let fields = archive.initial.clone();
        Ok(Self {
            archive,
            fields,
            index: 0,
            tick,
            fractional_ticks: 0.,
            playing: false,
            speed: 120.,
            checkpoints: Vec::new(),
        })
    }
    pub fn archive(&self) -> &HistoryArchive {
        &self.archive
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
    pub fn play(&mut self) {
        if self.tick < self.archive.latest_tick() {
            self.playing = true;
        }
    }
    pub fn pause(&mut self) {
        self.playing = false;
    }
    pub fn speed(&self) -> f64 {
        self.speed
    }
    pub fn set_speed(&mut self, speed: f64) -> Result<(), &'static str> {
        if !(0.25..=10_000.).contains(&speed) {
            return Err("E125 invalid replay speed");
        }
        self.speed = speed;
        Ok(())
    }
    pub fn field(&self, hex: HexId) -> MapField {
        self.archive.map_field(&self.fields, hex)
    }
    pub fn observed_fields(&self) -> impl Iterator<Item = HexId> + '_ {
        self.fields.keys().copied()
    }
    pub fn frame_revision(&self) -> usize {
        self.index
    }
    pub fn exact_field_state(&self, hex: HexId) -> FieldState {
        self.fields.get(&hex).copied().unwrap_or_default()
    }
    fn save_checkpoint(&mut self) {
        if self.index == 0
            || self.index % 64 != 0
            || self.fields.len() > CHECKPOINT_FIELDS
            || self.checkpoints.iter().any(|c| c.index == self.index)
        {
            return;
        }
        while self.checkpoints.len() >= MAX_CHECKPOINTS
            || self
                .checkpoints
                .iter()
                .map(|c| c.fields.len())
                .sum::<usize>()
                + self.fields.len()
                > CHECKPOINT_FIELDS
        {
            if self.checkpoints.is_empty() {
                return;
            }
            self.checkpoints.remove(0);
        }
        self.checkpoints.push(Checkpoint {
            index: self.index,
            fields: self.fields.clone(),
        });
    }
    pub fn seek(&mut self, tick: u64) {
        let target = tick.clamp(self.archive.start_tick, self.archive.latest_tick);
        let end = self.archive.frames.partition_point(|f| f.tick <= target);
        if end < self.index {
            if let Some(c) = self
                .checkpoints
                .iter()
                .filter(|c| c.index <= end)
                .max_by_key(|c| c.index)
            {
                self.index = c.index;
                self.fields = c.fields.clone();
            } else {
                self.index = 0;
                self.fields = self.archive.initial.clone();
            }
        }
        while self.index < end {
            for c in &self.archive.frames[self.index].changes {
                self.fields.insert(c.hex, c.state);
            }
            self.index += 1;
            self.save_checkpoint();
        }
        self.tick = target;
        self.fractional_ticks = 0.;
        if target == self.archive.latest_tick {
            self.pause();
        }
    }
    pub fn restart(&mut self) {
        self.seek(self.archive.start_tick);
        self.pause();
    }
    pub fn jump(&mut self, kind: MilestoneKind) -> bool {
        if let Some(tick) = self
            .archive
            .milestones
            .iter()
            .find(|m| m.kind == kind)
            .map(|m| m.tick)
        {
            self.seek(tick);
            true
        } else {
            false
        }
    }
    pub fn advance(&mut self, real_seconds: f64) -> Result<(), &'static str> {
        if !real_seconds.is_finite() || real_seconds < 0. {
            return Err("E125 invalid replay time");
        }
        if !self.playing || real_seconds == 0. {
            return Ok(());
        }
        let count = real_seconds * self.speed * TICK_HZ + self.fractional_ticks;
        let remain = self.archive.latest_tick - self.tick;
        if !count.is_finite() || count >= remain as f64 {
            self.seek(self.archive.latest_tick);
            return Ok(());
        }
        let whole = count.floor();
        let rest = count - whole;
        self.seek(self.tick.saturating_add(whole as u64));
        self.fractional_ticks = rest;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::excavation::VolumeHit,
        save::format_v4::{SaveSnapshot, SavedWorld, VolumeSave, decode_payload, encode_payload},
        session::{
            RoundInfo,
            types::{Cause, HitShape, PlayerId, StateBlob, SurfaceHit},
        },
        tools::thermal::ThermalHit,
    };
    use bevy::math::DVec3;
    fn heat(dir: DVec3, player: PlayerId, radius_m: f64, energy_uj: u64) -> VolumeHit {
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj,
        };
        VolumeHit {
            thermal,
            surface: SurfaceHit {
                cause: Cause::Player(player),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
        }
    }
    fn real_state(world: &VolumeRound) -> FieldStates {
        world
            .excavation
            .field_ledgers()
            .map(|(h, l)| (h, FieldState::from_ledger(l)))
            .filter(|(_, s)| s.observed())
            .collect()
    }
    #[test]
    fn e125_actual_parallel_fronts_v4_midgame_resume_and_read_only_playback() {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        // Existing E230/V4 small-world CPU fixture, actual production E97
        // geometry and E101 accounting, not hand-authored effect timestamps.
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut host = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let mut ledger = Ledger::default();
        let mut history = HistoryRecorder::begin(&grid, &host).unwrap();
        assert!(!history.archive().observed_baseline());
        let h = HexId(0);
        let j = grid.hex_at(-grid.center(h));
        let a = grid.center(h);
        let b = grid.center(j);
        let (r, receipt) = host
            .process(
                &grid,
                &values,
                &mut ledger,
                &[heat(a, PlayerId::HOST, 0.08, 1_000_000_000_000)],
            )
            .unwrap();
        assert!(receipt.is_some());
        assert!(
            history
                .record_confirmed(&host, &r, receipt.as_ref())
                .unwrap()
        );
        assert!(
            !history
                .record_confirmed(&host, &r, receipt.as_ref())
                .unwrap()
        ); // same paid sequence
        let first = real_state(&host);
        let first_tick = host.simulation_tick;
        for _ in 0..8 {
            let (r, receipt) = host.process(&grid, &values, &mut ledger, &[]).unwrap();
            assert!(
                !history
                    .record_confirmed(&host, &r, receipt.as_ref())
                    .unwrap()
            );
        }
        let (r, receipt) = host
            .process(
                &grid,
                &values,
                &mut ledger,
                &[
                    heat(a, PlayerId::HOST, 0.16, 1_000_000_000_000),
                    heat(b, PlayerId::GUEST, 0.12, 1_000_000_000_000),
                ],
            )
            .unwrap();
        assert!(receipt.is_some());
        assert!(
            history
                .record_confirmed(&host, &r, receipt.as_ref())
                .unwrap()
        );
        assert!(r.deltas.iter().any(|d| d.hex == h) && r.deltas.iter().any(|d| d.hex == j));
        let parallel_state = real_state(&host);
        let parallel_tick = host.simulation_tick;
        assert!(history.archive().milestones().contains(&Milestone {
            kind: MilestoneKind::FirstParallelFronts,
            tick: parallel_tick
        }));
        let saved = VolumeSave::from_excavation(
            &profile,
            &host.excavation,
            &host.accounting,
            host.simulation_tick,
        )
        .unwrap();
        let payload = encode_payload(&SaveSnapshot {
            balancing: values.clone(),
            states: vec![StateBlob {
                key: "runde".into(),
                data: postcard::to_stdvec(&RoundInfo {
                    seed: profile.seed.0,
                })
                .unwrap(),
            }],
            world: SavedWorld::Volume(saved),
        })
        .unwrap();
        let available = WORLD_PAYLOAD_LIMIT - payload.len();
        let bytes = history.archive().encode_bounded(available).unwrap();
        assert!(payload.len() + bytes.len() <= WORLD_PAYLOAD_LIMIT);
        let archive = HistoryArchive::decode(&bytes).unwrap();
        let decoded = decode_payload(&payload).unwrap();
        let SavedWorld::Volume(snapshot) = decoded.world else {
            panic!("volume lost")
        };
        let mut next = VolumeRound::new(profile, &grid, &home).unwrap();
        next.excavation = snapshot.stage_generated_excavation(&grid, &next).unwrap();
        next.accounting = snapshot.accounting;
        next.simulation_tick = snapshot.simulation_tick;
        let mut resumed = HistoryRecorder::resume(archive, &grid, &next).unwrap();
        assert_eq!(resumed.archive().fields_at(first_tick), first);
        assert_eq!(resumed.archive().fields_at(parallel_tick), parallel_state);
        let old_world_start = HistoryRecorder::begin(&grid, &next).unwrap();
        assert!(old_world_start.archive().observed_baseline());
        assert_eq!(old_world_start.archive().first_tick(), parallel_tick);
        assert_eq!(old_world_start.archive().fields_at(0), parallel_state);
        // Keep the actual loaded ledger and cumulative accounting unchanged,
        // then make a genuine completion in the first field.
        let radius = grid
            .corners(h)
            .iter()
            .map(|p| p.angle_between(a) * grid.radius())
            .fold(0., f64::max)
            + 0.02;
        let (r, receipt) = next
            .process(
                &grid,
                &values,
                &mut ledger,
                &[heat(a, PlayerId::HOST, radius, 10_000_000_000_000_000)],
            )
            .unwrap();
        assert!(receipt.is_some() && next.excavation.is_complete(h));
        assert!(
            resumed
                .record_confirmed(&next, &r, receipt.as_ref())
                .unwrap()
        );
        let final_state = real_state(&next);
        let end = next.simulation_tick;
        let before = (
            next.simulation_tick,
            next.removed_m3(),
            ledger.earned,
            next.net_dirty.clone(),
            next.render_dirty.clone(),
            next.accounting.clone(),
        );
        let mut replay = Playback::new(resumed.snapshot()).unwrap();
        assert!(replay.jump(MilestoneKind::FirstRecordedThaw));
        assert_eq!(replay.tick(), first_tick);
        assert_eq!(replay.fields, first);
        assert!(replay.jump(MilestoneKind::FirstParallelFronts));
        assert_eq!(replay.fields, parallel_state);
        replay.pause();
        replay.advance(30.).unwrap();
        assert_eq!(replay.tick(), parallel_tick);
        assert!(replay.jump(MilestoneKind::FirstCompletedField));
        assert!(replay.field(h).completed);
        replay.seek(end);
        assert_eq!(replay.fields, final_state);
        for (&hex, &state) in &final_state {
            let actual = next.excavation.field(hex).unwrap();
            assert_eq!(replay.exact_field_state(hex), state);
            assert_eq!(
                replay.field(hex).removed_m3.to_bits(),
                actual.removed_m3().to_bits()
            );
            assert_eq!(
                replay.field(hex).fraction_removed.to_bits(),
                actual.fraction_removed().to_bits()
            );
        }
        replay.restart();
        assert_eq!(replay.fields, BTreeMap::new());
        assert!(!replay.playing());
        replay.set_speed(120.).unwrap();
        replay.play();
        replay.advance(10.).unwrap();
        assert_eq!(replay.tick(), end);
        assert_eq!(replay.fields, final_state);
        assert_eq!(
            (
                next.simulation_tick,
                next.removed_m3(),
                ledger.earned,
                next.net_dirty.clone(),
                next.render_dirty.clone(),
                next.accounting.clone()
            ),
            before
        );
        eprintln!(
            "E125 actual E97 seed77 first={first_tick} parallel={parallel_tick} resumed={end}, {} real fields, V4 payload={} history={} bytes",
            final_state.len(),
            payload.len(),
            bytes.len()
        );
    }

    /// Compact synthetic high-frequency metadata stress only, not a second
    /// simulated game. Actual E97/V4 integration is covered above.
    #[test]
    fn e125_archive_compaction_pins_actual_sample_ticks_and_budget_has_no_lie() {
        let mut init = MaterialAmounts::default();
        init[0] = 10_000;
        let meta = FieldDescriptor {
            initial_mm_cells: init,
            reference_cell_area_m2: 0.000625,
            valid_count: 10,
        };
        let h = HexId(0);
        let j = HexId(1);
        let mut archive = HistoryArchive {
            version: HISTORY_VERSION,
            world_seed: 42,
            radius_bits: 2000_f64.to_bits(),
            field_count: 12,
            start_tick: 0,
            start_receipt: None,
            latest_tick: 6000,
            latest_receipt: Some(6000),
            partial_start: false,
            resolution_ticks: 1,
            descriptors: BTreeMap::from([(h, meta.clone()), (j, meta)]),
            initial: BTreeMap::new(),
            frames: Vec::new(),
            milestones: vec![
                Milestone {
                    kind: MilestoneKind::ObservedBaseline,
                    tick: 0,
                },
                Milestone {
                    kind: MilestoneKind::FirstRecordedThaw,
                    tick: 1,
                },
                Milestone {
                    kind: MilestoneKind::FirstParallelFronts,
                    tick: 3000,
                },
            ],
        };
        for tick in 1..=6000 {
            let mut a = MaterialAmounts::default();
            a[0] = tick as u128;
            let mut b = MaterialAmounts::default();
            b[0] = (tick / 2) as u128;
            archive.frames.push(Frame {
                tick,
                receipt_seq: tick,
                changes: vec![
                    Change {
                        hex: h,
                        state: FieldState {
                            removed_mm_cells: a,
                            completed: false,
                        },
                    },
                    Change {
                        hex: j,
                        state: FieldState {
                            removed_mm_cells: b,
                            completed: false,
                        },
                    },
                ],
            });
        }
        let first = archive.fields_at(1);
        let parallel = archive.fields_at(3000);
        let last = archive.fields_at(6000);
        archive.compact_limits().unwrap();
        assert!(archive.frame_count() <= MAX_FRAMES && archive.resolution_ticks() > 1);
        let raw = archive.encode_bounded(MAX_HISTORY_BYTES).unwrap();
        let bytes = archive.encode_bounded(raw.len() / 8).unwrap();
        assert!(bytes.len() <= raw.len() / 8);
        let read = HistoryArchive::decode(&bytes).unwrap();
        for (tick, state) in [(1, first), (3000, parallel), (6000, last.clone())] {
            assert_eq!(read.fields_at(tick), state);
        }
        // Exercise backward seek and lazily bounded checkpoints from the
        // denser compacted archive, then exact final replay from tighter file.
        let mut player = Playback::new(archive).unwrap();
        player.seek(5900);
        assert!(!player.checkpoints.is_empty());
        assert!(player.checkpoints.len() <= MAX_CHECKPOINTS);
        player.seek(1700);
        assert_eq!(player.fields, player.archive().fields_at(1700));
        player.seek(6000);
        assert_eq!(player.fields, last);
        assert!(read.encode_bounded(1).is_err());
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(HistoryArchive::decode(&bad).is_err());
        assert!(HistoryArchive::decode(b"oops").is_err());
        eprintln!(
            "E125 bounded history stress raw compact bytes={} tighter archive={}, pinned states exact",
            raw.len(),
            bytes.len()
        );
    }
}
