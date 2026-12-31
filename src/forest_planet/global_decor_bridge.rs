//! E244 stable decor adapter for the existing native game's stream resource.
//! No terrain owner, second stream, second layout, or joined-road mesh owner.
use crate::{
    global_decor_render::{
        DecorApproachStep, DecorIdentity, DecorMaterials, DecorScene, DecorStepVisual,
    },
    global_decor_runtime::{
        DecorPresentationKey, DecorPresentationPatch, DecorRuntimeTick, GlobalDecorRuntime,
    },
    global_decor_stream::{DecorAnchor, DecorSettings},
    global_masonry,
    global_streaming_render::{GlobalStreamExclusiveClaim, GlobalStreamRender},
    layout::{ForestLayout, ForestLayoutSettings, VegetationId},
    preview_global_layout::{PatchBasis, PatchBounds, PublishedPatchAnchors, project_published_patch},
    preview_streaming_mesh::LocalFrame,
    preview_world_support::WorldSupport,
    terrain::{ForestTerrain, ForestTerrainSettings, SelectedPlanetRecipe},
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
// Exact same immutable typed identity as the runtime's private Profile.
#[derive(Clone, Debug, PartialEq)]
struct BridgeProfile {
    seed: u64,
    radius: u64,
    layout: ForestLayoutSettings,
    terrain: ForestTerrainSettings,
    selected_recipe: Option<SelectedPlanetRecipe>,
    // Published anchors depend on this one mutable layout input, too.
    exclusions: BTreeSet<VegetationId>,
}
impl BridgeProfile {
    fn new(layout: &ForestLayout, terrain: &ForestTerrain) -> Option<Self> {
        layout.matches_terrain(terrain).then(|| Self {
            seed: layout.seed(), radius: layout.radius_m().to_bits(),
            layout: layout.settings(), terrain: terrain.settings(),
            selected_recipe: terrain.selected_planet_recipe(),
            exclusions: layout.normal_homebase_exclusions().clone(),
        })
    }
    fn matches(&self, layout: &ForestLayout, terrain: &ForestTerrain) -> bool {
        layout.matches_terrain(terrain)
            && self.seed == layout.seed() && self.radius == layout.radius_m().to_bits()
            && self.layout == layout.settings() && self.terrain == terrain.settings()
            && self.selected_recipe == terrain.selected_planet_recipe()
            && &self.exclusions == layout.normal_homebase_exclusions()
    }
}

/// Stable existing-world decoration/support only, no additional terrain stream.
/// The native entry already owns GlobalStreamRender; this adapter only reads it.
#[derive(Resource)]
pub struct GlobalDecorBridge {
    decor: GlobalDecorRuntime,
    profile: BridgeProfile,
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
        let profile = BridgeProfile::new(layout, terrain).ok_or("decor bridge profile mismatch")?;
        let decor = GlobalDecorRuntime::new(layout, terrain, settings)?;
        world.insert_resource(Self {
            decor,
            profile,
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
        if !self.profile.matches(layout, terrain) {
            return Err("foreign decor bridge profile".into());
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
        self.project_current_single(layout, terrain)
    }
    /// Initial presentation and subsequent pending revisions use the same
    /// exact single-chart path. Split still uses its existing complete bundle.
    pub fn project_current_single(
        &self, layout: &ForestLayout, terrain: &ForestTerrain,
    ) -> Result<Option<DecorPresentationPatch>, String> {
        if self.decor.peer_presentation_key().is_some() {
            return Err("actual split decor requires the complete two-chart presenter".into());
        }
        if !self.profile.matches(layout, terrain) {
            return Err("foreign decor runtime profile".into());
        }
        let Some(key) = self.decor.presentation_key() else { return Ok(None); };
        let basis = PatchBasis::new(key.anchor, layout.radius_m()).ok_or("invalid decor presentation anchor")?;
        let bounds = PatchBounds::symmetric(key.half_width_m).ok_or("invalid decor presentation bounds")?;
        #[cfg(feature = "perf-chrome-trace")]
        let projection_span = bevy::log::info_span!("forest_decor_project_published").entered();
        #[cfg(feature = "perf-chrome-trace")]
        let collection_span = bevy::log::info_span!("forest_decor_published_anchor_collection").entered();
        let mut anchors = PublishedPatchAnchors {
            vegetation: BTreeMap::new(), roads: BTreeMap::new(),
            villages: self.decor.villages().collect(),
        };
        for resident in self.decor.residents() {
            if let DecorAnchor::Vegetation(anchor) = &resident.anchor {
                if anchors.vegetation.insert(anchor.id, *anchor).is_some() {
                    return Err("duplicate published vegetation".into());
                }
            }
        }
        for &road in self.decor.roads() {
            if anchors.roads.insert(road.id, road).is_some() {
                return Err("duplicate published road".into());
            }
        }
        #[cfg(feature = "perf-chrome-trace")]
        drop(collection_span);
        let local = project_published_patch(layout, terrain, basis, bounds, &anchors)?;
        #[cfg(feature = "perf-chrome-trace")]
        drop(projection_span);
        if !local.matches_layout(layout) { return Err("foreign decor presentation layout".into()); }
        let body = terrain.ground_position(key.anchor).ok_or("decor presentation ground")?;
        let frame = LocalFrame::from_radial(body, key.anchor).map_err(str::to_owned)?;
        Ok(Some(DecorPresentationPatch { key, layout: local, frame }))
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
