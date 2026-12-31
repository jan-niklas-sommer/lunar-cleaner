//! E343: stable linear refinement priority and bounded frame admission.
//! Existing canonical frost, triangle-selection and seam rules are unchanged.
use std::time::{Duration, Instant};

const TARGET: u8 = 1;
const PRIOR: u8 = 2;

pub(super) struct SnowWorkPlan {
    order: Vec<usize>,
    flags: Vec<u8>,
}

impl SnowWorkPlan {
    /// Exactly the old keys (prior target, prior other, new target, other).
    /// The caller supplies the ORIGINAL spherical half-space target predicate.
    /// Each target is now computed once rather than on every sort comparison.
    pub(super) fn new(
        triangle_count: usize,
        prior_refined: &[usize],
        mut target_hit: impl FnMut(usize) -> bool,
    ) -> Self {
        let mut flags: Vec<u8> = (0..triangle_count)
            .map(|i| if target_hit(i) { TARGET } else { 0 })
            .collect();
        let mut order = Vec::with_capacity(triangle_count);
        let mut prior_other = Vec::with_capacity(prior_refined.len().min(triangle_count));
        // A duplicate prior index historically used its FIRST position.
        // An out-of-range prior never appears in the original order; the
        // separate regression check still reports it as missing.
        for &i in prior_refined {
            let Some(flag) = flags.get_mut(i) else {
                continue;
            };
            if *flag & PRIOR != 0 {
                continue;
            }
            *flag |= PRIOR;
            if *flag & TARGET != 0 {
                order.push(i);
            } else {
                prior_other.push(i);
            }
        }
        order.extend(prior_other);
        for (i, &flag) in flags.iter().enumerate() {
            if flag == TARGET {
                order.push(i);
            }
        }
        for (i, &flag) in flags.iter().enumerate() {
            if flag == 0 {
                order.push(i);
            }
        }
        debug_assert_eq!(order.len(), triangle_count);
        Self { order, flags }
    }

    /// The clean path never calls the target or prior-search predicates.
    pub(super) fn identity(triangle_count: usize) -> Self {
        Self {
            order: (0..triangle_count).collect(),
            flags: Vec::new(),
        }
    }

    pub(super) fn order(&self) -> &[usize] {
        &self.order
    }

    pub(super) fn was_refined(&self, original_triangle: usize) -> bool {
        self.flags
            .get(original_triangle)
            .is_some_and(|flag| flag & PRIOR != 0)
    }

    /// Same fail-closed regression result as old iter().any(!contains).
    /// Candidate IDs come from this same original request.
    pub(super) fn missing_prior(
        prior_refined: &[usize],
        refined_original: &[usize],
        triangle_count: usize,
    ) -> bool {
        let mut selected = vec![false; triangle_count];
        for &i in refined_original {
            if let Some(flag) = selected.get_mut(i) {
                *flag = true;
            }
        }
        prior_refined
            .iter()
            .any(|&i| !selected.get(i).copied().unwrap_or(false))
    }
}

/// Only the actual live active/staged logical chunks (one stamp shared by
/// their distinct parent/request rows). A real receipt advances its affected
/// IDs even when they were already pending or blocked. Deferred retries only
/// set the work bit; they MUST NOT advance the receipt frontier.
#[derive(Default)]
pub(super) struct SnowDirtyQueue {
    pending: std::collections::BTreeSet<crate::streaming::ChunkId>,
    frontiers: std::collections::BTreeMap<crate::streaming::ChunkId, u64>,
    next: u64,
}
impl std::ops::Deref for SnowDirtyQueue {
    type Target = std::collections::BTreeSet<crate::streaming::ChunkId>;
    fn deref(&self) -> &Self::Target {
        &self.pending
    }
}
impl SnowDirtyQueue {
    pub(super) fn frontier(&self, id: crate::streaming::ChunkId) -> u64 {
        self.frontiers.get(&id).copied().unwrap_or(0)
    }
    pub(super) fn receipt(
        &mut self,
        ids: impl IntoIterator<Item = crate::streaming::ChunkId>,
    ) -> Result<(), String> {
        let mut ids = ids.into_iter().peekable();
        if ids.peek().is_none() {
            return Ok(());
        }
        self.next = self
            .next
            .checked_add(1)
            .ok_or("local snow receipt frontier exhausted")?;
        for id in ids {
            self.pending.insert(id);
            self.frontiers.insert(id, self.next);
        }
        Ok(())
    }
    pub(super) fn insert(&mut self, id: crate::streaming::ChunkId) -> bool {
        self.pending.insert(id)
    }
    pub(super) fn remove(&mut self, id: &crate::streaming::ChunkId) -> bool {
        self.pending.remove(id)
    }
    /// Source refresh invalidates every retained stamp. Keep the monotone
    /// ordinal to prevent equal generations when the same request is rebuilt.
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.frontiers.clear();
    }
    pub(super) fn retain(&mut self, f: impl FnMut(&crate::streaming::ChunkId) -> bool) {
        self.pending.retain(f);
    }
    pub(super) fn retain_frontiers(
        &mut self,
        mut live: impl FnMut(crate::streaming::ChunkId) -> bool,
    ) {
        self.frontiers.retain(|id, _| live(*id));
    }
}
/// A shared-edge vertex can sample either of its incident chunks. Preserve
/// the canonical rectangle router's cross-face witnesses and include the
/// other same-face edge support. No lifetime tile history, global Frost scan,
/// or synthetic revision: only changed canonical keys from the current receipt.
pub(super) fn dirty_snow_chunks(
    changed: &crate::global_frost_render::DirtyFrostTiles,
    grid: crate::streaming::ChunkGrid,
    visible: &[crate::streaming::ChunkId],
) -> Result<std::collections::BTreeSet<crate::streaming::ChunkId>, String> {
    use crate::streaming::ChunkEdge;
    use std::collections::{BTreeMap, BTreeSet};
    // Original router validates the visible cap and all current IDs.
    let mut dirty: BTreeSet<_> = changed
        .dirty_visible_chunks(grid, visible)?
        .into_iter()
        .collect();
    // Cache neighbor intersections once per local receipt. A seam neighbor
    // already included in the original rectangle read is not queried twice.
    let mut adjacent = BTreeMap::new();
    for &id in visible {
        if dirty.contains(&id) {
            continue;
        }
        let (face, _, _) = grid.cell_coords(id).ok_or("foreign visible snow request")?;
        for edge in ChunkEdge::ALL {
            let Some(other) = grid.neighbor(id, edge) else {
                continue;
            };
            if grid.cell_coords(other).is_none_or(|(f, _, _)| f != face) {
                continue;
            }
            let hit = if let Some(&v) = adjacent.get(&other) {
                v
            } else {
                let v = changed.intersects_chunk(grid, other)?;
                adjacent.insert(other, v);
                v
            };
            if hit {
                dirty.insert(id);
                break;
            }
        }
    }
    Ok(dirty)
}

/// Coalesce the operation-local changed tile keys already issued by the
/// actual authority. Never copy payloads, mutate Frost or keep historic keys.
/// All valid same-profile operations normally use one visible-chunk scan.
/// If a union would overflow the existing cap, flush the old union and then
/// validate the current delta through the ORIGINAL constructor. Shape/invalid
/// errors therefore follow the original per-receipt path, never get swallowed.
pub(super) fn route_confirmed_receipts<'a>(
    pending: &mut std::collections::BTreeSet<crate::streaming::ChunkId>,
    grid: crate::streaming::ChunkGrid,
    visible: &[crate::streaming::ChunkId],
    deltas: impl IntoIterator<Item = &'a crate::thaw::ThawDelta>,
) -> Result<(), String> {
    use crate::global_frost_render::DirtyFrostTiles;
    let mut batch: Option<DirtyFrostTiles> = None;
    for delta in deltas {
        if delta.changed_cells == 0 {
            continue;
        }
        if let Some(old) = &mut batch {
            if old.merge_delta(delta).is_ok() {
                continue;
            }
        }
        if let Some(old) = batch.take() {
            pending.extend(dirty_snow_chunks(&old, grid, visible)?);
        }
        batch = Some(DirtyFrostTiles::from_delta(delta)?);
    }
    if let Some(last) = batch {
        pending.extend(dirty_snow_chunks(&last, grid, visible)?);
    }
    Ok(())
}

/// At least one real job is admitted when the owner has work and a nonzero
/// hard limit. An in-progress synchronous build CANNOT be preempted by this
/// timer; it only prevents subsequent same-frame build bursts. Keep the
/// existing active/staged priority and permit contracts unchanged.
pub(super) struct SnowFrameBudget {
    start: Instant,
    max_jobs: usize,
    soft_limit: Duration,
    attempts: usize,
}

impl SnowFrameBudget {
    pub(super) fn new(max_jobs: usize, soft_limit: Duration) -> Self {
        Self {
            start: Instant::now(),
            max_jobs,
            soft_limit,
            attempts: 0,
        }
    }

    pub(super) fn begin_job(&mut self) -> bool {
        self.begin_at(self.start.elapsed())
    }

    fn begin_at(&mut self, elapsed: Duration) -> bool {
        if self.attempts >= self.max_jobs || (self.attempts > 0 && elapsed >= self.soft_limit) {
            return false;
        }
        self.attempts += 1;
        true
    }

    pub(super) fn attempts(&self) -> usize {
        self.attempts
    }

    pub(super) fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
}

/// Optional low-cost phase telemetry. Caller measures consecutive CPU scopes
/// once per admitted build, not inside the fine-cell or per-vertex loop.
/// Upload submission is a separate scope; actual GPU duration requires a
/// real profiler and must not be inferred from this value.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SnowFrameWork {
    pub(super) geometry: Duration,
    pub(super) priority: Duration,
    pub(super) refinement: Duration,
    pub(super) tint_mesh: Duration,
    pub(super) publish_cpu: Duration,
    pub(super) vertices: u64,
    pub(super) indices: u64,
    pub(super) completed_builds: u64,
}
impl SnowFrameWork {
    pub(super) fn add_build(&mut self, other: Self) {
        self.geometry = self.geometry.saturating_add(other.geometry);
        self.priority = self.priority.saturating_add(other.priority);
        self.refinement = self.refinement.saturating_add(other.refinement);
        self.tint_mesh = self.tint_mesh.saturating_add(other.tint_mesh);
        self.publish_cpu = self.publish_cpu.saturating_add(other.publish_cpu);
        self.vertices = self.vertices.saturating_add(other.vertices);
        self.indices = self.indices.saturating_add(other.indices);
        self.completed_builds = self.completed_builds.saturating_add(other.completed_builds);
    }
}

/// Opt-in actual whole-stage spans. No per-vertex clocks or GPU inference.
/// Even early error/recovery returns are timed by Drop. Keep the existing
/// soft admission timer independent: tracing observes, never admits work.
#[derive(Clone, Copy)]
pub(super) enum SnowPhase {
    Selection = 0,
    Build = 1,
    Publication = 2,
    Permit = 3,
}
pub(super) struct SnowStageProfiler {
    lane: &'static str,
    tick: u64,
    start: Option<Instant>,
    last: Option<Instant>,
    phase: SnowPhase,
    scope: [Duration; 4],
    attempts: u32,
}
impl SnowStageProfiler {
    pub(super) fn new(lane: &'static str, tick: u64) -> Self {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let start = (*ENABLED
            .get_or_init(|| std::env::var("FOREST_SNOW_PROFILE").as_deref() == Ok("1")))
        .then(Instant::now);
        Self {
            lane,
            tick,
            start,
            last: start,
            phase: SnowPhase::Selection,
            scope: [Duration::ZERO; 4],
            attempts: 0,
        }
    }
    pub(super) fn phase(&mut self, next: SnowPhase) {
        if let Some(last) = self.last {
            let now = Instant::now();
            let elapsed = now.saturating_duration_since(last);
            self.scope[self.phase as usize] =
                self.scope[self.phase as usize].saturating_add(elapsed);
            self.last = Some(now);
        }
        self.phase = next;
    }
    pub(super) fn attempt(&mut self) {
        self.attempts = self.attempts.saturating_add(1);
    }
}
impl Drop for SnowStageProfiler {
    fn drop(&mut self) {
        let Some(start) = self.start else {
            return;
        };
        self.phase(self.phase);
        let whole = start.elapsed();
        // Keep idle trace bounded; every admitted work frame and unusually
        // expensive no-build phase is observable during explicit profiling.
        if self.attempts != 0 || self.tick % 120 == 0 || whole >= Duration::from_millis(3) {
            bevy::log::info!(
                "E343_SNOW_STAGE lane={} tick={} attempts={} whole_us={} selection_us={} build_us={} publication_cpu_us={} permit_us={}",
                self.lane,
                self.tick,
                self.attempts,
                whole.as_micros(),
                self.scope[0].as_micros(),
                self.scope[1].as_micros(),
                self.scope[2].as_micros(),
                self.scope[3].as_micros()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_partition_matches_old_key_even_for_duplicate_and_invalid_prior() {
        for n in 0..=7 {
            for mask in 0..(1usize << n) {
                let target = |i| (mask & (1usize << i)) != 0;
                let rows = [
                    Vec::new(),
                    (0..n).rev().collect::<Vec<_>>(),
                    vec![0, 3, 5, 3, 7, usize::MAX, 1, 0],
                    vec![usize::MAX, 4, 1, 5],
                ];
                for prior in rows {
                    let mut reference = (0..n).collect::<Vec<_>>();
                    reference.sort_by_key(|&i| {
                        match (prior.iter().position(|&old| old == i), target(i)) {
                            (Some(rank), true) => (0, rank),
                            (Some(rank), false) => (1, rank),
                            (None, true) => (2, i),
                            (None, false) => (3, i),
                        }
                    });
                    let mut calls = 0;
                    let plan = SnowWorkPlan::new(n, &prior, |i| {
                        calls += 1;
                        target(i)
                    });
                    assert_eq!(calls, n);
                    assert_eq!(plan.order(), reference);
                    for i in 0..n {
                        assert_eq!(plan.was_refined(i), prior.contains(&i));
                    }
                    assert!(!plan.was_refined(usize::MAX));
                    let selected = reference.iter().copied().take(n / 2).collect::<Vec<_>>();
                    assert_eq!(
                        SnowWorkPlan::missing_prior(&prior, &selected, n),
                        prior.iter().any(|i| !selected.contains(i))
                    );
                }
            }
        }
    }

    #[test]
    fn merged_receipts_match_per_receipt_route_with_actual_frost() {
        use crate::{
            global_frost_render::DirtyFrostTiles, streaming::ChunkGrid, thaw::FrostSurface,
        };
        use bevy::math::DVec3;
        use std::collections::BTreeSet;
        let grid = ChunkGrid::new(8).unwrap();
        let mut frost = FrostSurface::new(2000., 8192).unwrap();
        let visible = [DVec3::X, DVec3::Y, DVec3::NEG_X, DVec3::new(1., 1., 0.1)]
            .map(|q| grid.cell_for(q).unwrap());
        let deltas = [
            frost.apply_disc(DVec3::X, 2., 12).unwrap(),
            frost.apply_disc(DVec3::X, 2., 40).unwrap(),
            frost.apply_disc(DVec3::Y, 2., 60).unwrap(),
            frost.apply_disc(DVec3::Y, 0., 60).unwrap(),
        ];
        let mut separate = BTreeSet::new();
        for d in &deltas {
            if d.changed_cells != 0 {
                separate.extend(
                    dirty_snow_chunks(&DirtyFrostTiles::from_delta(d).unwrap(), grid, &visible)
                        .unwrap(),
                );
            }
        }
        let mut union = BTreeSet::new();
        route_confirmed_receipts(&mut union, grid, &visible, &deltas).unwrap();
        assert_eq!(union, separate);
        let mut corrupt = deltas[0].clone();
        corrupt.version = corrupt.version.wrapping_add(1);
        assert!(
            route_confirmed_receipts(&mut union, grid, &visible, [&deltas[0], &corrupt]).is_err()
        );
    }

    #[test]
    fn actual_local_receipts_change_only_the_living_support_frontier() {
        use crate::{
            global_frost_render::DirtyFrostTiles,
            streaming::{ChunkEdge, ChunkGrid},
            thaw::FrostSurface,
        };
        use bevy::math::DVec3;
        let grid = ChunkGrid::new(8).unwrap();
        let a = grid.cell_for(DVec3::new(1., 0.07, 0.07)).unwrap();
        let edge = grid.neighbor(a, ChunkEdge::UMax).unwrap();
        let b = grid.cell_for(DVec3::NEG_X).unwrap();
        let seam = grid.cell_for(DVec3::new(1., 0.97, 0.12)).unwrap();
        let across = ChunkEdge::ALL
            .into_iter()
            .filter_map(|edge| grid.neighbor(seam, edge))
            .find(|other| grid.cell_coords(*other).unwrap().0 != grid.cell_coords(seam).unwrap().0)
            .unwrap();
        let mut frost = FrostSurface::new(2000., 8192).unwrap();
        let mut q = SnowDirtyQueue::default();
        let visible = [a, edge, b, seam, across];
        let first = frost.apply_disc(grid.center(a).unwrap(), 1., 20).unwrap();
        q.receipt(
            dirty_snow_chunks(
                &DirtyFrostTiles::from_delta(&first).unwrap(),
                grid,
                &visible,
            )
            .unwrap(),
        )
        .unwrap();
        let a0 = q.frontier(a);
        assert!(a0 > 0);
        assert_eq!(q.frontier(edge), a0);
        assert_eq!(q.frontier(b), 0);
        // Active success consumes only the work bit; same-request staged
        // and completed caches still observe this true receipt frontier.
        q.remove(&a);
        q.insert(a);
        assert_eq!(q.frontier(a), a0);
        let remote = frost.apply_disc(grid.center(b).unwrap(), 1., 30).unwrap();
        q.receipt(
            dirty_snow_chunks(
                &DirtyFrostTiles::from_delta(&remote).unwrap(),
                grid,
                &visible,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(q.frontier(a), a0);
        assert!(q.frontier(b) > a0);
        let local = frost.apply_disc(grid.center(a).unwrap(), 1., 40).unwrap();
        q.receipt(
            dirty_snow_chunks(
                &DirtyFrostTiles::from_delta(&local).unwrap(),
                grid,
                &visible,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(q.frontier(a) > a0);
        let cross = frost
            .apply_disc(grid.center(across).unwrap(), 1., 50)
            .unwrap();
        q.receipt(
            dirty_snow_chunks(
                &DirtyFrostTiles::from_delta(&cross).unwrap(),
                grid,
                &visible,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(q.frontier(seam), q.frontier(across));
        assert!(q.frontier(seam) > 0);
        let latest = q.frontier(across);
        q.retain_frontiers(|id| id == across);
        assert_eq!(q.frontier(a), 0);
        assert_eq!(q.frontier(across), latest);
        q.receipt([a]).unwrap();
        assert!(q.frontier(a) > latest);
        let before_refresh = q.frontier(a);
        q.clear();
        assert_eq!(q.frontier(a), 0);
        q.receipt([a, across]).unwrap();
        assert!(q.frontier(a) > before_refresh);
        assert_eq!(q.frontier(across), q.frontier(a));
    }

    #[test]
    fn identity_and_admission_are_bounded_without_sleep_or_clock_dependence() {
        assert_eq!(SnowWorkPlan::identity(3).order(), &[0, 1, 2]);
        assert!(!SnowWorkPlan::identity(3).was_refined(1));
        let ms = Duration::from_millis;
        let mut budget = SnowFrameBudget::new(6, ms(3));
        assert!(budget.begin_at(ms(10))); // first real job: no starvation
        assert!(!budget.begin_at(ms(10)));
        assert_eq!(budget.attempts(), 1);
        let mut budget = SnowFrameBudget::new(6, ms(3));
        assert!(budget.begin_at(ms(0)));
        assert!(budget.begin_at(ms(2)));
        assert!(!budget.begin_at(ms(3)));
        assert_eq!(budget.attempts(), 2);
        let mut budget = SnowFrameBudget::new(2, ms(10));
        assert!(budget.begin_at(ms(0)));
        assert!(budget.begin_at(ms(0)));
        assert!(!budget.begin_at(ms(0)));
        assert!(!SnowFrameBudget::new(0, ms(10)).begin_at(ms(0)));
    }
}
