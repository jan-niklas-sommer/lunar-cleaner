//! One native presentation entry for the existing shared forest world. The
//! local pilot (foot or vehicle) is the camera/decor observer; a second peer
//! may reserve terrain, but that is not a second local decor/collision world.
//! Caller keeps canonical gameplay, joined roads, habitat, frost and audio.
use crate::{
    global_decor_render::{
        DecorApproachStep, DecorIdentity, DecorMaterials, DecorScene, DecorStepVisual,
    },
    global_decor_runtime::{
        DecorPresentationKey, DecorPresentationPatch, DecorRuntimeTick, GlobalDecorRuntime,
    },
    global_decor_stream::DecorSettings,
    global_masonry,
    global_streaming_render::{
        GlobalStreamBudget, GlobalStreamChunkPart, GlobalStreamExclusiveClaim,
        GlobalStreamMaterials, GlobalStreamRender,
    },
    layout::ForestLayout,
    preview_streaming_mesh::LocalFrame,
    streaming::StreamingSettings,
    terrain::ForestTerrain,
};
use bevy::{math::DVec3, prelude::*};
use std::{collections::BTreeMap, sync::Arc};

/// The supplied function must verify actual prepared material/snow/contact
/// descendants. Runtime independently checks asset dependencies and WorldInstance.
pub type ScenePreparationGate = fn(&World, Entity, &DecorScene) -> bool;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalEntryView {
    local: DVec3,
    peer: Option<DVec3>,
    frame: LocalFrame,
}
impl GlobalEntryView {
    pub fn new(local: DVec3, peer: Option<DVec3>, frame: LocalFrame) -> Result<Self, &'static str> {
        let unit = |v: DVec3| {
            v.try_normalize()
                .filter(|v| v.is_finite())
                .ok_or("invalid entry observer")
        };
        let local = unit(local)?;
        let peer = peer.map(unit).transpose()?;
        Ok(Self { local, peer, frame })
    }
    pub fn local(&self) -> DVec3 {
        self.local
    }
    pub fn peer(&self) -> Option<DVec3> {
        self.peer
    }
    pub fn frame(&self) -> LocalFrame {
        self.frame
    }
    fn observers(&self) -> Vec<DVec3> {
        let mut v = vec![self.local];
        if let Some(peer) = self.peer.filter(|p| p.distance_squared(self.local) > 1e-20) {
            v.push(peer);
        }
        v
    }
}
#[derive(Clone, Debug, Default)]
pub struct GlobalEntryStatus {
    pub tick: u64,
    pub error: Option<String>,
    pub view: Option<GlobalEntryView>,
    pub decor: Option<DecorRuntimeTick>,
    pub road_habitat: Option<DecorPresentationKey>,
    pub local_terrain_ready: bool,
    pub peer_terrain_ready: Option<bool>,
}

/// This resource exclusively owns one renderer and one decor adapter. There
/// is deliberately no independent GlobalStreamRender resource in this mode.
#[derive(Resource)]
pub struct GlobalDecorEntry {
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    stream: GlobalStreamRender,
    decor: GlobalDecorRuntime,
    decor_materials: DecorMaterials,
    gate: ScenePreparationGate,
    view: GlobalEntryView,
    status: GlobalEntryStatus,
    applied_patch: Option<DecorPresentationKey>,
    authored_steps: BTreeMap<AssetId<Mesh>, Handle<Mesh>>,
}
impl GlobalDecorEntry {
    pub fn install(
        world: &mut World,
        epoch: u64,
        terrain: Arc<ForestTerrain>,
        layout: Arc<ForestLayout>,
        stream_settings: StreamingSettings,
        decor_settings: DecorSettings,
        budget: GlobalStreamBudget,
        view: GlobalEntryView,
        stream_materials: GlobalStreamMaterials,
        decor_materials: DecorMaterials,
        gate: ScenePreparationGate,
    ) -> Result<(), String> {
        if world.contains_resource::<Self>()
            || world.contains_resource::<GlobalStreamExclusiveClaim>()
            || world.contains_resource::<GlobalStreamRender>()
            || world.contains_resource::<GlobalDecorRuntime>()
        {
            return Err("a global presentation owner is already installed".into());
        }
        if world
            .query_filtered::<Entity, With<GlobalStreamChunkPart>>()
            .iter(world)
            .next()
            .is_some()
            || world
                .query_filtered::<Entity, With<DecorIdentity>>()
                .iter(world)
                .next()
                .is_some()
        {
            return Err("old global presentation roots must be torn down first".into());
        }
        if !layout.matches_terrain(&terrain)
            || layout.settings().graph_face_side != stream_settings.graph_face_side
        {
            return Err("entry terrain/layout/stream profile mismatch".into());
        }
        if !world.contains_resource::<Assets<Mesh>>() || !world.contains_resource::<AssetServer>() {
            return Err("entry requires mesh assets and real AssetServer".into());
        }
        if !budget.inline_builds {
            return Err("unified entry requires inline chunk jobs; external jobs still use standalone renderer".into());
        }
        let mut stream = GlobalStreamRender::new(
            epoch,
            terrain.clone(),
            stream_settings,
            view.frame,
            stream_materials,
            budget,
        )?;
        stream.set_observers(&view.observers())?;
        let decor = GlobalDecorRuntime::new(&layout, &terrain, decor_settings)?;
        world.insert_resource(GlobalStreamExclusiveClaim);
        world.insert_resource(Self {
            terrain,
            layout,
            stream,
            decor,
            decor_materials,
            gate,
            view,
            status: GlobalEntryStatus::default(),
            applied_patch: None,
            authored_steps: BTreeMap::new(),
        });
        Ok(())
    }
    pub fn stream(&self) -> &GlobalStreamRender {
        &self.stream
    }
    pub fn decor(&self) -> &GlobalDecorRuntime {
        &self.decor
    }
    pub fn status(&self) -> &GlobalEntryStatus {
        &self.status
    }
    pub fn view(&self) -> GlobalEntryView {
        self.view
    }
    /// Call after canonical movement/camera update. A frame or observer change
    /// immediately invalidates previous readiness until the ordered tick runs.
    pub fn set_view(&mut self, view: GlobalEntryView) -> Result<(), &'static str> {
        self.stream.set_observers(&view.observers())?;
        if self.view != view {
            self.status.view = None;
        }
        self.view = view;
        Ok(())
    }
    pub fn pending_presentation(&self) -> Result<Option<DecorPresentationPatch>, String> {
        if self.status.error.is_some() || self.status.view != Some(self.view) {
            return Ok(None);
        }
        if self.decor.presentation_key() == self.applied_patch {
            return Ok(None);
        }
        self.decor.project_presentation(&self.layout, &self.terrain)
    }
    /// Acknowledge only after caller atomically installed BOTH exact external
    /// joined-road/habitat revisions. Old/stale revision acknowledgement fails.
    pub fn acknowledge_presentation(&mut self, key: DecorPresentationKey) -> bool {
        if self.status.error.is_none()
            && self.status.view == Some(self.view)
            && self.decor.presentation_key() == Some(key)
        {
            self.applied_patch = Some(key);
            true
        } else {
            false
        }
    }
    /// Never implies remote building support. This host/peer's local visual
    /// clearance is exact current frame + earth mesh + near prepared scenes +
    /// the published external road/habitat presentation.
    pub fn local_ready(&self, radius_m: f64) -> bool {
        self.status.error.is_none()
            && self.status.view == Some(self.view)
            && self.status.local_terrain_ready
            && self.applied_patch.is_some()
            && self.applied_patch == self.decor.presentation_key()
            && self.decor.ready_within(self.view.local, radius_m)
    }
    pub fn peer_terrain_ready(&self) -> Option<bool> {
        self.view.peer.map(|_| {
            self.status.error.is_none()
                && self.status.view == Some(self.view)
                && self.status.peer_terrain_ready == Some(true)
        })
    }
    fn reap_steps(&mut self, world: &mut World) {
        let used: std::collections::BTreeSet<_> = world
            .query_filtered::<&Mesh3d, With<DecorApproachStep>>()
            .iter(world)
            .map(|h| h.0.id())
            .collect();
        let orphaned: Vec<_> = self
            .authored_steps
            .keys()
            .filter(|id| !used.contains(id))
            .copied()
            .collect();
        for id in orphaned {
            self.authored_steps.remove(&id);
            world.resource_mut::<Assets<Mesh>>().remove(id);
        }
    }
    fn tick(&mut self, world: &mut World) -> Result<(), String> {
        if world.contains_resource::<GlobalStreamRender>()
            || world.contains_resource::<GlobalDecorRuntime>()
        {
            return Err("competing global presentation owner".into());
        }
        self.stream.set_observers(&self.view.observers())?;
        self.stream.set_frame(self.view.frame);
        self.stream.tick_exclusive(world)?;
        let owned_steps = &mut self.authored_steps;
        let result = self.decor.tick_with(
            world,
            &self.layout,
            &self.terrain,
            self.view.local,
            self.view.frame,
            &self.decor_materials,
            |world, g| {
                let h = world
                    .resource_mut::<Assets<Mesh>>()
                    .add(global_masonry::step_mesh(g.size, g.center));
                owned_steps.insert(h.id(), h.clone());
                Ok(DecorStepVisual::authored(h))
            },
            self.gate,
        );
        self.reap_steps(world);
        let decor = result?;
        self.status.local_terrain_ready = self.stream.visible_earth_at(world, self.view.local);
        self.status.peer_terrain_ready = self
            .view
            .peer
            .map(|p| self.stream.visible_earth_at(world, p));
        self.status.road_habitat = decor.presentation;
        self.status.decor = Some(decor);
        self.status.view = Some(self.view);
        Ok(())
    }
    /// Teardown only owned roots and mesh assets. Caller separately drops
    /// its joined road/frost/habitat handles; don't destroy shared materials.
    pub fn uninstall(world: &mut World) -> Result<(), String> {
        if !world.contains_resource::<Self>() {
            return Ok(());
        }
        world.resource_scope(|world, mut entry: Mut<Self>| {
            let layout = entry.layout.clone();
            let terrain = entry.terrain.clone();
            entry.decor.reset(world, &layout, &terrain)?;
            entry.stream.deactivate();
            entry.stream.tick_exclusive(world)?;
            entry.reap_steps(world);
            Ok::<_, String>(())
        })?;
        world.remove_resource::<Self>();
        world.remove_resource::<GlobalStreamExclusiveClaim>();
        Ok(())
    }
}
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlobalDecorEntrySet;
#[derive(Default)]
pub struct GlobalDecorEntryPlugin;
impl Plugin for GlobalDecorEntryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, global_decor_entry_tick.in_set(GlobalDecorEntrySet));
    }
}
/// Schedule after accepted pilot/vehicle movement and before caller geometry,
/// road/habitat/frost consumers. Never also schedule the legacy stream tick.
pub fn global_decor_entry_tick(world: &mut World) {
    if !world.contains_resource::<GlobalDecorEntry>() {
        return;
    }
    world.resource_scope(|world, mut entry: Mut<GlobalDecorEntry>| {
        entry.status.tick = entry.status.tick.saturating_add(1);
        entry.status.view = None;
        entry.status.error = None;
        entry.status.local_terrain_ready = false;
        entry.status.peer_terrain_ready = entry.view.peer.map(|_| false);
        if let Err(error) = entry.tick(world) {
            entry.status.error = Some(error);
        }
    });
}
