//! E244 stable decor adapter for the existing native game's stream resource.
//! No terrain owner, second stream, second layout, or joined-road mesh owner.
use crate::{
    global_decor_render::{
        DecorApproachStep, DecorIdentity, DecorMaterials, DecorScene, DecorStepVisual,
    },
    global_decor_runtime::{
        DecorPresentationKey, DecorPresentationPatch, DecorRuntimeTick, GlobalDecorRuntime,
    },
    global_decor_stream::DecorSettings,
    global_masonry,
    global_streaming_render::{GlobalStreamExclusiveClaim, GlobalStreamRender},
    layout::ForestLayout,
    preview_streaming_mesh::LocalFrame,
    preview_world_support::WorldSupport,
    terrain::ForestTerrain,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorBridgeView {
    pub observer: DVec3,
    pub frame: LocalFrame,
    pub stream_tick: u64,
}
#[derive(Clone, Debug, Default)]
pub struct DecorBridgeStatus {
    pub view: Option<DecorBridgeView>,
    pub error: Option<String>,
    pub terrain_ready: bool,
    pub decor: Option<DecorRuntimeTick>,
}
/// Stable existing-world decoration/support only, no additional terrain stream.
/// The native entry already owns GlobalStreamRender; this adapter only reads it.
#[derive(Resource)]
pub struct GlobalDecorBridge {
    decor: GlobalDecorRuntime,
    materials: DecorMaterials,
    status: DecorBridgeStatus,
    applied_patch: Option<DecorPresentationKey>,
    owned_steps: BTreeMap<AssetId<Mesh>, Handle<Mesh>>,
    last_stream_view: Option<DecorBridgeView>,
}
impl GlobalDecorBridge {
    /// Install after native setup inserts its ONE GlobalStreamRender. Remove
    /// legacy refresh_decor/rebase_decor systems and roots before installation.
    pub fn install(
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        settings: DecorSettings,
        materials: DecorMaterials,
    ) -> Result<(), String> {
        if world.contains_resource::<Self>()
            || world.contains_resource::<GlobalDecorRuntime>()
            || world.contains_resource::<GlobalStreamExclusiveClaim>()
        {
            return Err("competing global decor/presentation owner".into());
        }
        Self::verify_stream(world, layout, terrain)?;
        if !world.contains_resource::<Assets<Mesh>>() || !world.contains_resource::<AssetServer>() {
            return Err("decor bridge requires real mesh assets and AssetServer".into());
        }
        if world
            .query_filtered::<Entity, With<DecorIdentity>>()
            .iter(world)
            .next()
            .is_some()
            || world
                .query_filtered::<Entity, With<DecorApproachStep>>()
                .iter(world)
                .next()
                .is_some()
        {
            return Err("old decor roots must be torn down first".into());
        }
        let decor = GlobalDecorRuntime::new(layout, terrain, settings)?;
        world.insert_resource(Self {
            decor,
            materials,
            status: Default::default(),
            applied_patch: None,
            owned_steps: BTreeMap::new(),
            last_stream_view: None,
        });
        Ok(())
    }
    fn verify_stream<'a>(
        world: &'a World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
    ) -> Result<&'a GlobalStreamRender, String> {
        let stream = world
            .get_resource::<GlobalStreamRender>()
            .ok_or("decor bridge requires existing stream")?;
        if !layout.matches_terrain(terrain)
            || !layout.matches_terrain(stream.terrain())
            || layout.settings().graph_face_side != stream.state().settings().graph_face_side
        {
            return Err("decor bridge existing stream/terrain/layout profile mismatch".into());
        }
        Ok(stream)
    }
    pub fn decor(&self) -> &GlobalDecorRuntime {
        &self.decor
    }
    pub fn support(&self) -> &WorldSupport {
        self.decor.support()
    }
    pub fn status(&self) -> &DecorBridgeStatus {
        &self.status
    }
    pub fn applied_presentation(&self) -> Option<DecorPresentationKey> {
        self.applied_patch
    }
    /// Caller supplies the identical current observer/frame after its existing
    /// GlobalStreamingRenderSet has executed. Do not schedule another stream
    /// tick; the bridge owns neither observers nor terrain state.
    pub fn tick_existing(
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        observer: DVec3,
        frame: LocalFrame,
        gate: impl Fn(&World, Entity, &DecorScene) -> bool,
    ) -> Result<DecorRuntimeTick, String> {
        if !world.contains_resource::<Self>() {
            return Err("decor bridge not installed".into());
        }
        world.resource_scope(|world, mut bridge: Mut<Self>| {
            bridge.status = DecorBridgeStatus::default();
            let result = bridge.tick_inner(world, layout, terrain, observer, frame, gate);
            if let Err(e) = &result {
                bridge.status.error = Some(e.clone());
            }
            result
        })
    }
    fn tick_inner(
        &mut self,
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        observer: DVec3,
        frame: LocalFrame,
        gate: impl Fn(&World, Entity, &DecorScene) -> bool,
    ) -> Result<DecorRuntimeTick, String> {
        if world.contains_resource::<GlobalDecorRuntime>()
            || world.contains_resource::<GlobalStreamExclusiveClaim>()
        {
            return Err("competing decor/presentation owner".into());
        }
        let observer = observer
            .try_normalize()
            .filter(|v| v.is_finite())
            .ok_or("invalid decor observer")?;
        let stream = Self::verify_stream(world, layout, terrain)?;
        let stream_tick = stream.stats().ticks;
        if stream_tick == 0
            || stream.frame() != frame
            || stream.stats().last_error.is_some()
            || self.last_stream_view.is_some_and(|last| {
                last.stream_tick > stream_tick
                    || (last.stream_tick == stream_tick
                        && (last.frame != frame
                            || last.observer.distance_squared(observer) > 1e-20))
            })
        {
            return Err("existing terrain stream must tick in current frame before decor".into());
        }
        let terrain_ready = stream.visible_earth_at(world, observer);
        let view = DecorBridgeView {
            observer,
            frame,
            stream_tick,
        };
        self.last_stream_view = Some(view);
        let owned_steps = &mut self.owned_steps;
        let result = self.decor.tick_with(
            world,
            layout,
            terrain,
            observer,
            frame,
            &self.materials,
            |world, g| {
                let h = world
                    .resource_mut::<Assets<Mesh>>()
                    .add(global_masonry::step_mesh(g.size, g.center));
                owned_steps.insert(h.id(), h.clone());
                Ok(DecorStepVisual::authored(h))
            },
            gate,
        );
        self.reap_steps(world);
        let result = result?;
        self.status = DecorBridgeStatus {
            view: Some(view),
            error: None,
            terrain_ready,
            decor: Some(result.clone()),
        };
        Ok(result)
    }
    fn reap_steps(&mut self, world: &mut World) {
        let used: BTreeSet<_> = world
            .query_filtered::<&Mesh3d, With<DecorApproachStep>>()
            .iter(world)
            .map(|h| h.0.id())
            .collect();
        let orphaned: Vec<_> = self
            .owned_steps
            .keys()
            .filter(|id| !used.contains(id))
            .copied()
            .collect();
        for id in orphaned {
            self.owned_steps.remove(&id);
            world.resource_mut::<Assets<Mesh>>().remove(id);
        }
    }
    /// Read exact published road/habitat selection; no second geometry owner.
    /// Caller creates its joined road mesh and habitat material on this patch.
    pub fn pending_presentation(
        &self,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
    ) -> Result<Option<DecorPresentationPatch>, String> {
        if self.status.error.is_some()
            || self.status.view.is_none()
            || self.decor.presentation_key() == self.applied_patch
        {
            return Ok(None);
        }
        self.decor.project_presentation(layout, terrain)
    }
    /// Acknowledge only after caller successfully installed BOTH exact external
    /// revisions. Never acknowledge solely for generating the patch or road.
    pub fn acknowledge_presentation(
        &mut self,
        key: DecorPresentationKey,
        frame: LocalFrame,
    ) -> bool {
        if self.status.error.is_none()
            && self.status.view.is_some_and(|v| v.frame == frame)
            && self.decor.presentation_key() == Some(key)
        {
            self.applied_patch = Some(key);
            true
        } else {
            false
        }
    }
    /// Movement/heat can only use published real scene readiness and support.
    /// Pass the exact current observer and frame rather than a stale ready flag.
    pub fn local_ready(&self, observer: DVec3, frame: LocalFrame, radius_m: f64) -> bool {
        let Some(observer) = observer.try_normalize().filter(|v| v.is_finite()) else {
            return false;
        };
        self.status.error.is_none()
            && self.status.terrain_ready
            && self
                .status
                .view
                .is_some_and(|v| v.frame == frame && v.observer.distance_squared(observer) < 1e-20)
            && self.applied_patch.is_some()
            && self.applied_patch == self.decor.presentation_key()
            && self.decor.ready_within(observer, radius_m)
    }
    /// Exclusive callers can additionally re-check actual current terrain ECS
    /// state, guarding later external stream invalidation/replacement.
    pub fn local_ready_current(
        &self,
        world: &World,
        observer: DVec3,
        frame: LocalFrame,
        radius_m: f64,
    ) -> bool {
        self.local_ready(observer, frame, radius_m)
            && world.get_resource::<GlobalStreamRender>().is_some_and(|s| {
                s.frame() == frame
                    && s.stats().last_error.is_none()
                    && self
                        .status
                        .view
                        .is_some_and(|v| v.stream_tick == s.stats().ticks)
                    && s.visible_earth_at(world, observer)
            })
    }
    /// Remove only owned decor roots and step meshes. Existing terrain stream,
    /// shared materials and caller-owned joined road/habitat remain untouched.
    pub fn uninstall(
        world: &mut World,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
    ) -> Result<(), String> {
        if !world.contains_resource::<Self>() {
            return Ok(());
        }
        world.resource_scope(|world, mut bridge: Mut<Self>| {
            bridge.decor.reset(world, layout, terrain)?;
            bridge.reap_steps(world);
            Ok::<_, String>(())
        })?;
        world.remove_resource::<Self>();
        Ok(())
    }
}
