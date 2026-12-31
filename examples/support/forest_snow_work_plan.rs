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
            pending.extend(old.dirty_visible_chunks(grid, visible)?);
        }
        batch = Some(DirtyFrostTiles::from_delta(delta)?);
    }
    if let Some(last) = batch {
        pending.extend(last.dirty_visible_chunks(grid, visible)?);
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
                    DirtyFrostTiles::from_delta(d)
                        .unwrap()
                        .dirty_visible_chunks(grid, &visible)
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
