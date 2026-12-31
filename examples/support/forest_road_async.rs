//! One bounded CPU slot for the existing exact single-chart joined road mesh.
//! No world access, material/asset installation, terrain authority or split mesh work.
use super::global_decor_runtime::DecorPresentationPatch;
use super::{Arc, DecorPresentationKey, ForestLayout, ForestTerrain, Mesh, preview_global_roads};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

#[derive(Clone)]
pub(super) struct RoadSource {
    pub(super) key: DecorPresentationKey,
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
}
impl RoadSource {
    pub(super) fn new(
        key: DecorPresentationKey,
        terrain: &Arc<ForestTerrain>,
        layout: &Arc<ForestLayout>,
    ) -> Self {
        Self {
            key,
            terrain: terrain.clone(),
            layout: layout.clone(),
        }
    }
}
impl RoadSource {
    pub(super) fn same_world(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.terrain, &other.terrain) && Arc::ptr_eq(&self.layout, &other.layout)
    }
}
impl PartialEq for RoadSource {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.same_world(other)
    }
}

/// Separate logical owner from the physical slot. Invalidation never frees a
/// still-running task. Even A->B->A cannot resurrect an A completion.
struct RoadGeneration<K> {
    source: Option<K>,
    generation: u64,
    running: Option<u64>,
}
impl<K> Default for RoadGeneration<K> {
    fn default() -> Self {
        Self {
            source: None,
            generation: 0,
            running: None,
        }
    }
}
impl<K: PartialEq> RoadGeneration<K> {
    fn select(&mut self, source: Option<K>) {
        if self.source != source {
            self.generation = self
                .generation
                .checked_add(1)
                .expect("road source epoch exhausted");
            self.source = source;
        }
    }
    fn submit(&mut self) -> Option<u64> {
        if self.source.is_none() || self.running.is_some() {
            return None;
        }
        self.running = Some(self.generation);
        self.running
    }
    fn complete(&mut self, generation: u64) -> bool {
        if self.running != Some(generation) {
            return false;
        }
        self.running = None;
        self.source.is_some() && self.generation == generation
    }
}

pub(super) struct RoadResult {
    generation: u64,
    source: RoadSource,
    pub(super) patch: DecorPresentationPatch,
    pub(super) mesh: Result<Option<Mesh>, String>,
}
#[derive(Default)]
pub(super) struct RoadAsync {
    owner: RoadGeneration<RoadSource>,
    task: Option<Task<RoadResult>>,
}
// The opt-in/out is process-wide. The live local V2 mitigation changes
// only the absent-variable default; explicit 0/1 and historical other values
// preserve their previous meanings.
fn road_async_requested(override_value: Option<&std::ffi::OsStr>, live_v2_solo: bool) -> bool {
    override_value.map_or(!live_v2_solo, |v| v != "0")
}
impl RoadAsync {
    pub(super) fn enabled(live_v2_solo: bool) -> bool {
        static OVERRIDE: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
        road_async_requested(OVERRIDE.get_or_init(|| std::env::var_os("FOREST_ROAD_ASYNC")).as_deref(), live_v2_solo)
            && AsyncComputeTaskPool::try_get().is_some()
    }
    pub(super) fn select(&mut self, source: Option<RoadSource>) {
        self.owner.select(source);
    }
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub(super) fn invalidate(&mut self) {
        self.select(None);
        let _ = self.poll();
    }
    pub(super) fn submit(&mut self, patch: DecorPresentationPatch) -> Result<(), String> {
        let source = self
            .owner
            .source
            .as_ref()
            .filter(|s| s.key == patch.key)
            .ok_or("foreign road patch source")?
            .clone();
        let pool = AsyncComputeTaskPool::try_get().ok_or("road async pool unavailable")?;
        if self.task.is_some() {
            return Err("physical road slot already occupied".into());
        }
        let generation = self.owner.submit().ok_or("road slot already occupied")?;
        self.task=Some(pool.spawn(async move {
            #[cfg(all(feature="perf-chrome-trace",not(feature="shipping")))]
            let _span=crate::forest_perf_probe::trace_markers_enabled().then(||bevy::log::info_span!(target:"forest_planet_global_play","game_road_mesh_worker").entered());
            let mesh=build_exact(&source,&patch);
            RoadResult{generation,source,patch,mesh}
        }));
        Ok(())
    }
    pub(super) fn poll(&mut self) -> Option<RoadResult> {
        let result = block_on(poll_once(self.task.as_mut()?))?;
        self.task = None;
        let current = self.owner.complete(result.generation)
            && self.owner.source.as_ref() == Some(&result.source);
        current.then_some(result)
    }
}

pub(super) fn build_exact(
    source: &RoadSource,
    patch: &DecorPresentationPatch,
) -> Result<Option<Mesh>, String> {
    if source.key != patch.key {
        return Err("foreign road patch source".into());
    }
    let mesh = preview_global_roads::road_mesh(
        &source.terrain,
        &source.layout,
        &patch.layout,
        patch.frame,
    );
    classify_mesh(mesh, patch.layout.roads.is_empty())
}
fn classify_mesh<T>(mesh: Option<T>, empty_roads: bool) -> Result<Option<T>, String> {
    if mesh.is_none() && !empty_roads {
        return Err("joined road mesh failed for published road IDs".into());
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_v2_solo_only_changes_absent_override_default() {
        let v = |s| Some(std::ffi::OsStr::new(s));
        assert!(road_async_requested(None, false));
        assert!(!road_async_requested(None, true));
        for live in [false, true] {
            assert!(road_async_requested(v("1"), live));
            assert!(!road_async_requested(v("0"), live));
            assert!(road_async_requested(v("other"), live));
            assert!(road_async_requested(v(""), live));
        }
    }

    #[test]
    fn stale_a_b_a_cannot_publish_or_double_submit() {
        let mut g = RoadGeneration::default();
        g.select(Some(1));
        let a = g.submit().unwrap();
        assert_eq!(g.submit(), None);
        g.select(Some(2));
        g.select(Some(1));
        assert_eq!(g.submit(), None);
        assert!(!g.complete(a));
        let next = g.submit().unwrap();
        assert_ne!(a, next);
        assert!(g.complete(next));
        assert!(!g.complete(next));
    }
    #[test]
    fn tombstone_retires_slot_and_late_error_without_canceling_next() {
        let mut g = RoadGeneration::default();
        g.select(Some(1));
        let old = g.submit().unwrap();
        g.select(None);
        assert_eq!(g.submit(), None);
        assert!(!g.complete(old));
        assert_eq!(g.submit(), None);
        g.select(Some(2));
        let next = g.submit().unwrap();
        assert!(!g.complete(old));
        assert_eq!(g.submit(), None);
        assert!(g.complete(next));
    }
    #[test]
    fn only_a_genuinely_empty_patch_can_publish_without_mesh() {
        assert_eq!(classify_mesh::<u64>(None, true).unwrap(), None);
        assert!(classify_mesh::<u64>(None, false).is_err());
        assert_eq!(classify_mesh(Some(42), false).unwrap(), Some(42));
    }
    #[test]
    fn stable_desired_key_keeps_exact_running_slot() {
        let mut g = RoadGeneration::default();
        g.select(Some((1, 2)));
        let job = g.submit().unwrap();
        g.select(Some((1, 2)));
        assert!(g.complete(job));
        g.select(Some((1, 3)));
        let next = g.submit().unwrap();
        assert_ne!(job, next);
        assert!(g.complete(next));
    }
}
