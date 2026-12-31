use super::{ChunkId, ChunkMeshRequest, Entity, PendingSnowRefinement, SnowCandidate};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A completion from a retired source, lane, parent or local receipt can
/// never grant an asset/visibility permit. Camera heading and rebasing are
/// intentionally not identities: the exact mesh is chunk-local.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SnowJobKey {
    pub(super) epoch: u64,
    pub(super) staged: bool,
    pub(super) id: ChunkId,
    pub(super) parent: Entity,
    pub(super) request: ChunkMeshRequest,
    pub(super) frontier: u64,
}
impl SnowJobKey {
    pub(super) fn same_row(
        self,
        epoch: u64,
        active: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        staged: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
    ) -> bool {
        self.epoch == epoch
            && (if self.staged { staged } else { active }).get(&self.id)
                == Some(&(self.parent, self.request))
    }
    pub(super) fn current(
        self,
        epoch: u64,
        active: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        staged: &BTreeMap<ChunkId, (Entity, ChunkMeshRequest)>,
        frontier: u64,
        active_pending: bool,
    ) -> bool {
        self.same_row(epoch, active, staged)
            && frontier == self.frontier
            && (!self.staged || !active_pending)
    }
}

pub(super) struct SnowAsyncResult {
    pub(super) key: SnowJobKey,
    pub(super) candidate: Result<SnowCandidate, String>,
    pub(super) retry: PendingSnowRefinement,
    worker: Duration,
    submitted: Instant,
    snapshot: Duration,
}
impl SnowAsyncResult {
    pub(super) fn report(&self, current: bool) {
        if profile_enabled() {
            let (outcome, vertices, indices, refined) = match &self.candidate {
                Ok(SnowCandidate::Ready(mesh, refined)) => (
                    "ready",
                    mesh.as_ref().map_or(0, |m| m.count_vertices()),
                    mesh.as_ref()
                        .and_then(|m| m.indices())
                        .map_or(0, |i| i.len()),
                    refined.len(),
                ),
                Ok(SnowCandidate::Deferred(_)) => ("deferred", 0, 0, 0),
                Err(_) => ("error", 0, 0, 0),
            };
            bevy::log::info!(
                "E247_SNOW_ASYNC_RESULT id={:?} staged={} frontier={} current={} outcome={} snapshot_us={} worker_us={} wall_us={} cache_bytes={} vertices={} indices={} refined={}",
                self.key.id,
                self.key.staged,
                self.key.frontier,
                current,
                outcome,
                self.snapshot.as_micros(),
                self.worker.as_micros(),
                self.submitted.elapsed().as_micros(),
                self.retry.cache.allocated_payload_bytes(),
                vertices,
                indices,
                refined,
            );
        }
    }
}

fn profile_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("FOREST_SNOW_PROFILE").as_deref() == Ok("1"))
}

/// A single physical task even across reset. Invalidation does not drop a
/// running synchronous CPU closure then accidentally start another one.
/// No historical snapshot queue, no extra runtime, no blocking join.
#[derive(Default)]
pub(super) struct SnowAsync {
    epoch: u64,
    task: Option<Task<SnowAsyncResult>>,
}
impl SnowAsync {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub(super) fn enabled() -> bool {
        // Opt-out for exact same-build benchmarking; legacy/mask/proof
        // owners are independently gated by the caller.
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var("FOREST_SNOW_ASYNC").as_deref() != Ok("0"))
            && AsyncComputeTaskPool::try_get().is_some()
    }

    pub(super) fn submit(
        &mut self,
        key: SnowJobKey,
        snapshot: Duration,
        mut retry: PendingSnowRefinement,
        work: impl FnOnce(&mut PendingSnowRefinement) -> Result<SnowCandidate, String> + Send + 'static,
    ) {
        assert!(self.task.is_none() && key.epoch == self.epoch);
        let submitted = Instant::now();
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move {
            let start = Instant::now();
            let candidate =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut retry)))
                    .unwrap_or_else(|_| {
                        // A current failed worker follows the exact existing
                        // fatal visual path; a superseded failure stays stale.
                        retry.cache.clear();
                        Err("detached exact snow build panicked".into())
                    });
            SnowAsyncResult {
                key,
                candidate,
                retry,
                worker: start.elapsed(),
                submitted,
                snapshot,
            }
        }));
    }

    pub(super) fn poll(&mut self) -> Option<SnowAsyncResult> {
        // Identical nonblocking poll_once pattern as the existing ambient
        // life BVH worker. poll_once resolves after one poll, never waits for
        // the CPU job to finish.
        let result = block_on(poll_once(self.task.as_mut()?));
        if result.is_some() {
            self.task = None;
        }
        result
    }

    pub(super) fn invalidate(&mut self) {
        self.epoch = self
            .epoch
            .checked_add(1)
            .expect("snow source epoch exhausted");
        // Preserve the one physical running slot until genuinely finished.
        if let Some(result) = self.poll() {
            result.report(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preview_streaming_mesh::ChunkMeshSpec,
        streaming::{ChunkLod, ChunkTicket},
    };

    fn request(id: ChunkId, epoch: u64, generation: u64, segments: u16) -> ChunkMeshRequest {
        ChunkMeshRequest {
            ticket: ChunkTicket {
                chunk: id,
                stream_epoch: epoch,
                generation,
            },
            spec: ChunkMeshSpec {
                id,
                grid_side: 8,
                lod: ChunkLod::Near,
                segments,
                edge_segments: [8; 4],
            },
        }
    }
    #[test]
    fn completion_requires_source_parent_lane_ticket_and_local_frontier() {
        let id = ChunkId(1);
        let old = request(id, 1, 1, 16);
        let parent = Entity::PLACEHOLDER;
        let key = SnowJobKey {
            epoch: 7,
            staged: false,
            id,
            parent,
            request: old,
            frontier: 5,
        };
        let empty = BTreeMap::new();
        let mut active = BTreeMap::from([(id, (parent, old))]);
        assert!(key.current(7, &active, &empty, 5, true));
        assert!(!key.current(8, &active, &empty, 5, true));
        assert!(!key.current(7, &active, &empty, 6, true));
        assert!(!key.current(7, &empty, &active, 5, true));
        active.insert(id, (parent, request(id, 2, 1, 16)));
        assert!(!key.current(7, &active, &empty, 5, true));
        active.insert(id, (parent, request(id, 1, 2, 16)));
        assert!(!key.current(7, &active, &empty, 5, true));
        active.insert(id, (parent, request(id, 1, 1, 32)));
        assert!(!key.current(7, &active, &empty, 5, true));
        let mut altered = old;
        altered.spec.edge_segments[0] = 4;
        active.insert(id, (parent, altered));
        assert!(!key.current(7, &active, &empty, 5, true));
        let different_parent = bevy::prelude::World::new().spawn_empty().id();
        active.insert(id, (different_parent, old));
        assert!(!key.current(7, &active, &empty, 5, true));
        let staged = SnowJobKey {
            staged: true,
            ..key
        };
        let wanted = BTreeMap::from([(id, (parent, old))]);
        assert!(staged.current(7, &empty, &wanted, 5, false));
        // Active dirty row retains priority even if the staged result arrived.
        assert!(!staged.current(7, &empty, &wanted, 5, true));
        assert!(!staged.current(7, &empty, &wanted, 6, false));
    }

    #[test]
    fn unrelated_receipts_keep_a_current_job_and_local_receipts_retire_it() {
        let id = ChunkId(1);
        let parent = Entity::PLACEHOLDER;
        let request = request(id, 1, 1, 16);
        let mut pending = crate::forest_snow_work_plan::SnowDirtyQueue::default();
        pending.receipt([id]).unwrap();
        let wanted = BTreeMap::from([(id, (parent, request))]);
        let key = SnowJobKey {
            epoch: 1,
            staged: false,
            id,
            parent,
            request,
            frontier: pending.frontier(id),
        };
        pending.receipt([ChunkId(2)]).unwrap();
        assert!(key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
        pending.receipt([id]).unwrap();
        assert!(!key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
        assert!(key.same_row(1, &wanted, &BTreeMap::new())); // cache only, never mesh
        pending.clear();
        pending.receipt([id]).unwrap();
        assert!(!key.current(1, &wanted, &BTreeMap::new(), pending.frontier(id), true));
    }

    #[test]
    fn pinned_compact_view_survives_actual_authoritative_thaw_unchanged() {
        use crate::thaw::{FINE_FACE_RESOLUTION, FrostSurface};
        use bevy::math::DVec3;
        let mut live = FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap();
        let view = live.clone();
        let delta = live
            .apply_budgeted_disc(DVec3::Z, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        assert!(delta.changed_cells > 0);
        assert!(live.stored_tiles() > 0);
        assert_eq!(view.stored_tiles(), 0);
        assert_eq!(view.thawed_area_m2(), 0.);
    }

    #[test]
    fn invalidation_retires_slot_without_starting_another_physical_worker() {
        use bevy::tasks::TaskPool;
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let mut scheduler = SnowAsync::default();
        let id = ChunkId(1);
        let parent = Entity::PLACEHOLDER;
        let request = request(id, 1, 1, 16);
        let key = SnowJobKey {
            epoch: scheduler.epoch(),
            staged: false,
            id,
            parent,
            request,
            frontier: 1,
        };
        let retry = PendingSnowRefinement::take(None, parent, request, 1);
        let (send, receive) = std::sync::mpsc::channel();
        scheduler.submit(key, Duration::ZERO, retry, move |_| {
            receive
                .recv_timeout(Duration::from_secs(2))
                .map_err(|e| e.to_string())?;
            Ok(SnowCandidate::Ready(None, Vec::new()))
        });
        scheduler.invalidate();
        assert_ne!(scheduler.epoch(), key.epoch);
        assert!(scheduler.busy()); // no-drop/no-replacement while old closure waits
        send.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let result = loop {
            if let Some(result) = scheduler.poll() {
                break result;
            }
            assert!(
                Instant::now() < deadline,
                "detached test worker did not finish"
            );
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(!scheduler.busy());
        assert!(matches!(
            result.candidate,
            Ok(SnowCandidate::Ready(None, _))
        ));
        assert_ne!(result.key.epoch, scheduler.epoch());
    }
}
