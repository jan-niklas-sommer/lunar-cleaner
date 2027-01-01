//! E341 read-only adapter for the ONE existing fieldbook/session. No save,
//! socket, world, collision cache, terrain generation or simulation is owned here.
use super::*;
use bevy::{
    asset::{
        AssetId, DependencyLoadState, LoadState, RecursiveDependencyLoadState, UntypedAssetId,
    },
    camera::visibility::RenderLayers,
    pbr::{PreparedMaterial, RenderMaterialInstances, SpecializedMaterialPipelineCache},
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::PipelineCache,
        sync_world::MainEntity,
        texture::GpuImage,
        view::{ExtractedView, RenderVisibleEntities, RetainedViewEntity},
    },
};
use cozy_menu::loading::{Gates, LoadingPlugin, LoadingScreen, Paint, Problem, Route};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// Use from the enclosing native fieldbook app, after registering its existing UI plugin.
pub(super) fn install(app: &mut App) {
    app.add_plugins(LoadingPlugin);
    if app.get_sub_app(RenderApp).is_some() {
        app.init_resource::<SpawnAssetProbe>()
            .add_plugins(ExtractResourcePlugin::<SpawnAssetProbe>::default());
        app.get_sub_app_mut(RenderApp)
            .expect("actual native render app")
            .add_systems(
                Render,
                acknowledge_spawn_assets
                    .after(RenderSystems::Render)
                    .before(RenderSystems::Cleanup),
            );
    }
    app.add_systems(
        PostUpdate,
        sample
            .after(native_book::NativeBookVisibilityReady)
            .after(native_split::sync_camera)
            .before(Paint),
    );
}
pub(super) fn route(request: &NativeSessionRequest) -> Route {
    match request {
        NativeSessionRequest::Solo { resume: None } => Route::New,
        NativeSessionRequest::Solo { resume: Some(_) } => Route::Continue,
        NativeSessionRequest::Host { .. } => Route::Host,
        NativeSessionRequest::Guest { .. } => Route::Guest,
        NativeSessionRequest::LocalSplit { .. } => Route::Split,
    }
}
/// Start at intent acceptance, never after expensive construction. Call apply only after
/// cover_submitted below: it is acknowledged by the actual window render pass, not a timer.
pub(super) fn begin(world: &mut World, route: Route) -> Result<u64, String> {
    world
        .get_resource_mut::<LoadingScreen>()
        .and_then(|mut s| s.begin(route))
        .ok_or_else(|| "Loading presentation unavailable or already active".into())
}
pub(super) fn cover_submitted(world: &World, epoch: u64) -> bool {
    world
        .get_resource::<LoadingScreen>()
        .is_some_and(|s| s.pending() && s.cover_submitted(epoch))
}
pub(super) fn input_blocked(world: &World) -> bool {
    world
        .get_resource::<LoadingScreen>()
        .is_some_and(|s| s.blocks_input())
}
pub(super) fn take_back(world: &mut World) -> bool {
    world
        .get_resource_mut::<LoadingScreen>()
        .is_some_and(|mut s| s.take_back())
}
pub(super) fn cancel(world: &mut World, epoch: u64) {
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        s.dismiss(epoch);
    }
}
pub(super) fn fail(world: &mut World, epoch: u64) {
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        s.fail(epoch, Problem::Source);
    }
}

fn sample(world: &mut World) {
    let Some((id, route)) = world
        .get_resource::<LoadingScreen>()
        .filter(|s| s.pending())
        .and_then(|s| s.epoch().map(|id| (id, s.route())))
    else {
        // Leave the last immutable token available to the first post-reveal
        // proof read, but stop all render-side readiness work during play.
        if let Some(mut probe) = world.get_resource_mut::<SpawnAssetProbe>() {
            if probe.active {
                probe.active = false;
            }
        }
        return;
    };
    let assets = refresh_spawn_assets(world, id);
    let read = match assets {
        Ok(ready) => read(world, route, ready),
        Err(error) => {
            if let Some(mut probe) = world.get_resource_mut::<SpawnAssetProbe>() {
                let _ = probe.stage(id, None);
            }
            eprintln!("NATIVE_SPAWN_ASSETS failure: {error}");
            Err(Problem::Scene)
        }
    };
    if let Some(mut s) = world.get_resource_mut::<LoadingScreen>() {
        match read {
            Ok(g) => s.observe(id, g),
            Err(problem) => s.fail(id, problem),
        }
    }
}
fn read(world: &World, route: Route, spawn_assets: bool) -> Result<Gates, Problem> {
    let mut g = Gates::default();
    let Some(p) = world.get_resource::<NativeSessionPlay>() else {
        return Ok(g);
    };
    if p.fatal_visual {
        return Err(Problem::Scene);
    }
    if p.bridge.fault().is_some() {
        return Err(Problem::Session);
    }
    let expected = match route {
        Route::New | Route::Continue => SessionRole::Solo,
        Route::Host | Route::Split => SessionRole::Host,
        Route::Guest => SessionRole::Guest,
    };
    if p.bridge.role() != expected || p.bridge.local_split_selected() != (route == Route::Split) {
        return Err(Problem::Session);
    }
    // Actual assigned device loss invalidates the initial local pair. The existing
    // membership owner may have revoked its one-time initial P2 admission; do not
    // wait for a Join edge that is deliberately barred during the modal.
    if route == Route::Split {
        if !world
            .get_resource::<native_split_input::NativeSplitInput>()
            .is_some_and(|devices| devices.devices_current(world))
        {
            return Err(Problem::SplitDevice);
        }
    }
    if p.bridge.hd_network_quarantined() || p.bridge.station_solo_pending() {
        return Ok(g);
    }
    // Host need not wait for a remote player; Guest must have its actual local authoritative body.
    let Ok(hud) = p.controls.hud(&p.bridge) else {
        return Ok(g);
    };
    if matches!(
        hud.phase,
        global_session_controls::SessionPhase::GuestDisconnected
            | global_session_controls::SessionPhase::Faulted
    ) {
        return Err(Problem::Session);
    }
    let Some(body) = hud.confirmed_local_pose else {
        return Ok(g);
    };
    g.session = expected != SessionRole::Guest
        || (hud.phase == global_session_controls::SessionPhase::GuestReady
            && p.bridge.confirmed_guest_body_pose() == Some(&body));
    let (Some(stream), Some(view), Some(pilot)) = (
        world.get_resource::<GlobalStreamRender>(),
        world.get_resource::<WorldView>(),
        world.get_resource::<Pilot>(),
    ) else {
        return Ok(g);
    };
    g.terrain = native_split::primary_scene_ready(&p.bridge, stream);
    g.snow = p.history_ready && p.snow_ready;
    let stamp = p
        .bridge
        .confirmed_object_read()
        .and_then(|r| r.presentation_stamp());
    g.near_objects = view.center.is_some()
        && stamp.is_some()
        && stamp == p.object_stamp
        && p.object_scene_frame == Some(pilot.frame)
        && p.object_guest_session == p.bridge.guest_session()
        && spawn_assets;
    let combined_current = p.bridge.hd_combined_network_terms().is_none()
        || world
            .get_resource::<native_hd_combined_activation::CombinedStaticRead>()
            .is_some_and(|r| r.matches(p, pilot.frame));
    let fleet = world.get_resource::<fleet::Fleet>();
    let gate = world.get_resource::<native_fleet::NativeFleetFrame>();
    let seat = fleet.zip(gate).is_some_and(|(f, g)| g.owns_seat(p, f));
    g.collision_spawn = view.center.is_some()
        && combined_current
        && normal_body_current(
            p,
            pilot,
            stream,
            world.get_resource(),
            world.get_resource(),
            world.get_resource(),
            gate,
            fleet,
            world.get_resource(),
            world.get_resource(),
        );
    if !seat {
        let foot = DVec3::from_array(body.foot_body);
        // Airborne saved poses are allowed: don't force a grounded bit on continued games.
        g.collision_spawn &= foot
            .try_normalize()
            .zip(view.center)
            .is_some_and(|(dir, anchor)| dir.distance_squared(anchor) < 1e-14)
            && (route != Route::New || body.grounded);
    }
    let primary = active_camera::<GlobalCamera>(world);
    let guest_current = expected != SessionRole::Guest || p.guest_camera_frame == Some(pilot.frame);
    g.cameras = guest_current
        && primary.is_some_and(|(camera, transform)| {
            if (route == Route::Split) != camera.viewport.is_some() {
                return false;
            }
            if seat {
                return g.collision_spawn && gate.is_some_and(|g| g.current_seat_rig().is_some());
            }
            aligned(pilot.frame, &body, transform)
        });
    if route == Route::Split {
        let current =
            native_split::partner_scene_ready(world, p) && p.bridge.local_partner_controls_ready();
        g.collision_spawn &= current;
        let partner = p.controls.local_partner_observer_pose(&p.bridge);
        g.cameras &= current
            && partner.is_some_and(|b| {
                active_camera::<native_split_camera::SplitPartnerCamera>(world)
                    .is_some_and(|(cam, tr)| cam.viewport.is_some() && aligned(pilot.frame, &b, tr))
            });
    }
    Ok(g)
}
// The authoritative terrain/contact/Koop gates above remain independent.
// Only the existing local loading cover observes this bounded presentation
// witness. No request on normal play; render preparation does not imply
// completed GPU execution, shader perfection or displayed pixels.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct SpawnAssetSet {
    meshes: BTreeSet<AssetId<Mesh>>,
    materials: BTreeSet<UntypedAssetId>,
    images: BTreeSet<AssetId<Image>>,
    // The entity and its actual selected mesh/material identify the current
    // scene binding. Some custom materials (e.g. water) are private owners:
    // the real render-world material instance supplies that identity only
    // for an actual visible entry of a selected camera.
    entities: BTreeMap<Entity, (AssetId<Mesh>, Option<UntypedAssetId>)>,
    cameras: BTreeSet<Entity>,
}
#[derive(Clone)]
struct SpawnAssetRequest {
    epoch: u64,
    token: u64,
    set: Arc<SpawnAssetSet>,
}
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
struct SpawnAssetProbe {
    request: Option<SpawnAssetRequest>,
    next_token: u64,
    active: bool,
    ack: Arc<AtomicU64>,
}
impl SpawnAssetProbe {
    fn stage(&mut self, epoch: u64, set: Option<SpawnAssetSet>) -> Result<bool, String> {
        self.active = true;
        let Some(set) =
            set.filter(|s| !s.meshes.is_empty() && !s.entities.is_empty() && !s.cameras.is_empty())
        else {
            self.request = None;
            self.ack.store(0, Ordering::Release);
            return Ok(false);
        };
        if !self
            .request
            .as_ref()
            .is_some_and(|r| r.epoch == epoch && r.set.as_ref() == &set)
        {
            self.next_token = self
                .next_token
                .checked_add(1)
                .ok_or("spawn asset token overflow")?;
            self.ack.store(0, Ordering::Release);
            self.request = Some(SpawnAssetRequest {
                epoch,
                token: self.next_token,
                set: Arc::new(set),
            });
        }
        Ok(self
            .request
            .as_ref()
            .is_some_and(|r| self.ack.load(Ordering::Acquire) == r.token))
    }
}
#[cfg(test)]
mod spawn_asset_tests {
    use super::*;
    fn set(world: &mut World) -> SpawnAssetSet {
        let e = world.spawn_empty().id();
        let c = world.spawn_empty().id();
        let mesh = Handle::<Mesh>::default().id();
        SpawnAssetSet {
            meshes: BTreeSet::from([mesh]),
            entities: BTreeMap::from([(e, (mesh, None))]),
            cameras: BTreeSet::from([c]),
            ..default()
        }
    }
    #[test]
    fn generation_and_entity_changes_invalidate_previous_render_ack() {
        let mut world = World::new();
        let a = set(&mut world);
        let b = set(&mut world);
        let mut p = SpawnAssetProbe::default();
        assert!(!p.stage(1, Some(a.clone())).unwrap());
        let first = p.next_token;
        p.ack.store(first, Ordering::Release);
        assert!(p.stage(1, Some(a.clone())).unwrap());
        assert!(!p.stage(2, Some(a)).unwrap());
        let second = p.next_token;
        assert!(second > first);
        p.ack.store(first, Ordering::Release);
        assert!(!p.stage(2, Some(b.clone())).unwrap());
        let third = p.next_token;
        assert!(third > second);
        p.ack.store(third, Ordering::Release);
        assert!(p.stage(2, Some(b)).unwrap());
        assert!(!p.stage(2, None).unwrap());
        assert_eq!(p.ack.load(Ordering::Acquire), 0);
        assert!(!p.stage(2, Some(SpawnAssetSet::default())).unwrap());
        assert!(p.request.is_none());
    }
}
fn loaded_asset(
    server: &AssetServer,
    id: UntypedAssetId,
    require_tracked: bool,
) -> Result<bool, String> {
    match server.get_load_states(id) {
        Some((LoadState::Failed(e), _, _))
        | Some((_, DependencyLoadState::Failed(e), _))
        | Some((_, _, RecursiveDependencyLoadState::Failed(e))) => {
            Err(format!("spawn asset {:?}: {e}", server.get_path(id)))
        }
        Some(_) => Ok(server.is_loaded_with_dependencies(id)),
        None => Ok(!require_tracked), // procedurally owned asset: render cache must still prove it
    }
}
fn add_spawn_material<M: bevy::asset::Asset>(
    world: &World,
    server: &AssetServer,
    id: AssetId<M>,
    set: &mut SpawnAssetSet,
) -> Result<bool, String> {
    if !loaded_asset(server, id.untyped(), false)? {
        return Ok(false);
    }
    set.materials.insert(id.untyped());
    if let Some(asset) = world.get_resource::<Assets<M>>().and_then(|a| a.get(id)) {
        let mut deps = Vec::new();
        asset.visit_dependencies(&mut |dep| deps.push(dep));
        for dependency in deps {
            // The currently authored supported PBR texture dependencies are
            // Image handles. A prepared material is also mandatory below.
            if let Ok(image) = dependency.try_typed::<Image>() {
                if !loaded_asset(server, dependency, false)? {
                    return Ok(false);
                }
                set.images.insert(image);
            }
        }
    }
    Ok(true)
}
fn add_spawn_mesh(
    world: &World,
    server: &AssetServer,
    e: Entity,
    set: &mut SpawnAssetSet,
) -> Result<bool, String> {
    let Some(mesh) = world.get::<Mesh3d>(e) else {
        return Ok(false);
    };
    if !loaded_asset(server, mesh.id().untyped(), false)? {
        return Ok(false);
    }
    let material = if let Some(m) = world.get::<MeshMaterial3d<StandardMaterial>>(e) {
        if !add_spawn_material(world, server, m.id(), set)? {
            return Ok(false);
        }
        Some(m.id().untyped())
    } else if let Some(m) = world.get::<MeshMaterial3d<global_materials::Ground>>(e) {
        if !add_spawn_material(world, server, m.id(), set)? {
            return Ok(false);
        }
        Some(m.id().untyped())
    } else if let Some(m) =
        world.get::<MeshMaterial3d<global_decor_render::ice_material::IceMaterial>>(e)
    {
        if !add_spawn_material(world, server, m.id(), set)? {
            return Ok(false);
        }
        Some(m.id().untyped())
    } else {
        None
    };
    set.meshes.insert(mesh.id());
    set.entities.insert(e, (mesh.id(), material));
    Ok(true)
}
fn add_spawn_tree(
    world: &World,
    server: &AssetServer,
    root: Entity,
    set: &mut SpawnAssetSet,
) -> Result<bool, String> {
    // Traversal is exactly the current owned scene tree, not every asset in
    // the global library or any distant planet source. Skip real hidden
    // authored collider or retired visuals, not camera-frustum culling.
    let mut stack = vec![root];
    let mut seen = BTreeSet::new();
    let mut any = false;
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        if seen.len() > 65_536 {
            return Err("oversized current spawn scene hierarchy".into());
        }
        let Ok(er) = world.get_entity(e) else {
            return Ok(false);
        };
        if er.get::<Visibility>() == Some(&Visibility::Hidden)
            || er.get::<InheritedVisibility>().is_some_and(|v| !v.get())
        {
            continue;
        }
        if let Some(scene) = er.get::<bevy::world_serialization::WorldAssetRoot>() {
            if !loaded_asset(server, scene.0.id().untyped(), true)? {
                return Ok(false);
            }
            if !er
                .get::<bevy::world_serialization::WorldInstance>()
                .is_some_and(|i| {
                    world
                        .get_resource::<bevy::world_serialization::WorldInstanceSpawner>()
                        .is_some_and(|spawner| spawner.instance_is_ready(**i))
                })
            {
                return Ok(false);
            }
        }
        if er.contains::<Mesh3d>() {
            if !add_spawn_mesh(world, server, e, set)? {
                return Ok(false);
            }
            any = true;
        }
        if let Some(children) = er.get::<Children>() {
            stack.extend(children.iter());
        }
    }
    Ok(any)
}
fn collect_spawn_assets(
    world: &World,
    p: &NativeSessionPlay,
) -> Result<Option<SpawnAssetSet>, String> {
    let (Some(stream), Some(snow), Some(decor), Some(pilot), Some(server)) = (
        world.get_resource::<GlobalStreamRender>(),
        world.get_resource::<GlobeSnow>(),
        world.get_resource::<GlobalDecorBridge>(),
        world.get_resource::<Pilot>(),
        world.get_resource::<AssetServer>(),
    ) else {
        return Ok(None);
    };
    // Existing stream/bridge owners can retry a current publication; use
    // their established fatal state/watchdog instead of labeling a transient
    // chart mismatch a failed asset.
    if stream.stats().last_error.is_some() || decor.status().error.is_some() {
        return Ok(None);
    }
    if p.fatal_visual || p.bridge.fault().is_some() {
        return Err("current spawn scene fault".into());
    }
    // Check failures in the actual active and pending scene handles even
    // before waiting for a fully settled selection. Retired hidden pairs
    // cannot block a different/current selection.
    let mut roots = BTreeSet::new();
    if let Some(mut query) = world.try_query::<(Entity, &global_decor_render::DecorIdentity)>() {
        for (root, identity) in query.iter(world) {
            let Some(presence) = decor
                .decor()
                .presence(identity.0)
                .filter(|r| r.root == root)
            else {
                continue;
            };
            for e in [
                presence.active_main,
                presence.active_frost,
                presence.pending_main,
                presence.pending_frost,
            ]
            .into_iter()
            .flatten()
            {
                if let Some(scene) = world.get::<bevy::world_serialization::WorldAssetRoot>(e) {
                    let _ = loaded_asset(server, scene.0.id().untyped(), true)?;
                }
            }
            if presence.visible.is_some() && presence.active_main.is_some() {
                roots.insert(root);
            }
        }
    }
    let stats = stream.stats();
    let Some(observers) = stream.published_observers().filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if stream.frame() != pilot.frame
        || !stream.observers_ready()
        || stats.desired_chunks == 0
        || stats.active_chunks != stats.desired_chunks
        || stats.pending_logical_loads != 0
        || stats.pending_logical_lod_changes != 0
        || stream.staged_count() != 0
        || stats.inflight_chunks != 0
        || stats.finished_cpu_chunks != 0
        || !p.history_ready
        || !p.snow_ready
        || decor.decor().has_pending_transaction()
        || decor.decor().pending_scenes() != 0
        || !decor.status().terrain_ready
        || decor.applied_presentation().is_none()
        || decor.applied_presentation() != decor.decor().presentation_key()
        || !decor
            .status()
            .view
            .is_some_and(|v| v.frame == pilot.frame && v.stream_tick == stats.ticks)
    {
        return Ok(None);
    }
    let mut set = SpawnAssetSet::default();
    let owner = SnowFrostOwner::Native {
        frontier: SessionWetnessFrontier::from_session(&p.bridge),
        extended: p.bridge.scene_world_identity(),
    };
    if snow.frost_owner.is_none_or(|old| owner.replaces(old)) {
        return Ok(None);
    }
    if !observers.iter().all(|&d| stream.visible_earth_at(world, d)) {
        return Ok(None);
    }
    for resident in stream.state().residents() {
        let id = resident.id();
        let Some(request) = ChunkMeshRequest::from_streaming(stream.state(), id) else {
            return Ok(None);
        };
        let Some((earth, water)) = stream.active_entities(id) else {
            return Ok(None);
        };
        if stream.active_request(id) != Some(request) || p.pending.contains(&id) {
            return Ok(None);
        }
        let Some(row) = snow
            .resident
            .get(&id)
            .filter(|row| row.parent == earth && row.request == request)
        else {
            return Ok(None);
        };
        if !world.get::<GlobalStreamChunkPart>(earth).is_some_and(|m| {
            !m.staged && m.request == request && m.layer == StreamSurfaceLayer::Earth
        }) || world.get::<Visibility>(earth) != Some(&Visibility::Visible)
            || !add_spawn_mesh(world, server, earth, &mut set)?
        {
            return Ok(None);
        }
        if let Some(water) = water {
            if !world.get::<GlobalStreamChunkPart>(water).is_some_and(|m| {
                !m.staged && m.request == request && m.layer == StreamSurfaceLayer::Water
            }) || world.get::<Visibility>(water) != Some(&Visibility::Visible)
                || !add_spawn_mesh(world, server, water, &mut set)?
            {
                return Ok(None);
            }
        }
        // None is a genuine canonical all-clear snow row; a missing row
        // never becomes a fake thaw/empty scene.
        if let Some((e, mesh)) = &row.part {
            if !world
                .get::<ChildOf>(*e)
                .is_some_and(|parent| parent.parent() == earth)
                || !world.get::<Mesh3d>(*e).is_some_and(|m| m.0 == *mesh)
                || world.get::<Visibility>(*e) != Some(&Visibility::Inherited)
                || !add_spawn_mesh(world, server, *e, &mut set)?
            {
                return Ok(None);
            }
        }
    }
    // Require every published visual root, not just the short collision
    // radius. An actually empty vegetation/structure selection is legitimate
    // only after the current decor selection/presentation was acknowledged.
    for resident in decor.decor().residents() {
        if matches!(&resident.anchor, global_decor_stream::DecorAnchor::Road(_)) {
            continue;
        }
        let Some(presence) = decor.decor().presence(resident.id()) else {
            return Ok(None);
        };
        if presence.visible != Some(presence.requested)
            || presence.active_main.is_none()
            || !roots.contains(&presence.root)
        {
            return Ok(None);
        }
    }
    for root in roots {
        if !add_spawn_tree(world, server, root, &mut set)? {
            return Ok(None);
        }
    }
    if let Some(road) = world.get_resource::<NativeDecorRoad>() {
        if road.applied != decor.applied_presentation() {
            return Ok(None);
        }
        for (e, _, _) in road.joined.iter().chain(road.peer_joined.iter()) {
            if !add_spawn_mesh(world, server, *e, &mut set)? {
                return Ok(None);
            }
        }
    }
    // Native original Homebase/station already owns exact collision/source
    // validation. Read its current visible scene and GPU assets here too.
    if p.normal_tree_tag.is_some() && native_homebase::ready_plan(world, &p.bridge).is_none() {
        return Ok(None);
    }
    if let Some(mut query) = world.try_query_filtered::<Entity, With<SolidSceneRoot>>() {
        for root in query.iter(world) {
            if world
                .get::<InheritedVisibility>(root)
                .is_some_and(|v| !v.get())
                || world.get::<Visibility>(root) == Some(&Visibility::Hidden)
            {
                continue;
            }
            if world
                .get::<bevy::world_serialization::WorldAssetRoot>(root)
                .is_some()
                && !add_spawn_tree(world, server, root, &mut set)?
            {
                return Ok(None);
            }
        }
    }
    if let Some(mut q) = world.try_query_filtered::<Entity, With<GlobalCamera>>() {
        set.cameras.extend(
            q.iter(world)
                .filter(|&e| world.get::<Camera>(e).is_some_and(|c| c.is_active)),
        );
    }
    if p.bridge.local_split_selected() {
        if let Some(mut q) =
            world.try_query_filtered::<Entity, With<native_split_camera::SplitPartnerCamera>>()
        {
            set.cameras.extend(
                q.iter(world)
                    .filter(|&e| world.get::<Camera>(e).is_some_and(|c| c.is_active)),
            );
        }
        if set.cameras.len() != 2 {
            return Ok(None);
        }
    } else if set.cameras.len() != 1 {
        return Ok(None);
    }
    // No empty request can become ready. Bound scene work to the selected
    // resident world; a malformed oversized hierarchy fails rather than
    // releasing a partial snapshot.
    if set.meshes.is_empty() || set.entities.is_empty() {
        return Ok(None);
    }
    if set.entities.len() > 65_536 || set.images.len() > 16_384 || set.materials.len() > 16_384 {
        return Err("oversized current spawn render asset set".into());
    }
    Ok(Some(set))
}
fn refresh_spawn_assets(world: &mut World, epoch: u64) -> Result<bool, String> {
    let set = match world.get_resource::<NativeSessionPlay>() {
        Some(play) => collect_spawn_assets(world, play)?,
        None => None,
    };
    let Some(mut probe) = world.get_resource_mut::<SpawnAssetProbe>() else {
        return Ok(false);
    };
    probe.stage(epoch, set)
}
/// Read-only exact current snapshot/ack, also called by the real native proof
/// immediately on reveal. No timer or remembered successful previous epoch
/// can replace the actual current entity/mesh/material witnesses.
pub(crate) fn native_spawn_scene_assets(
    world: &World,
    p: &NativeSessionPlay,
) -> Result<bool, String> {
    let Some(set) = collect_spawn_assets(world, p)? else {
        return Ok(false);
    };
    let Some(probe) = world.get_resource::<SpawnAssetProbe>() else {
        return Ok(false);
    };
    Ok(probe
        .request
        .as_ref()
        .is_some_and(|r| r.set.as_ref() == &set && probe.ack.load(Ordering::Acquire) == r.token))
}
fn acknowledge_spawn_assets(
    probe: Option<Res<SpawnAssetProbe>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
    images: Option<Res<RenderAssets<GpuImage>>>,
    materials: Option<Res<ErasedRenderAssets<PreparedMaterial>>>,
    instances: Option<Res<RenderMaterialInstances>>,
    specialized: Option<Res<SpecializedMaterialPipelineCache>>,
    cache: Option<Res<PipelineCache>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
) {
    let Some(probe) = probe.filter(|p| p.active) else {
        return;
    };
    let Some(req) = probe.request.as_ref() else {
        return;
    };
    let set = req.set.as_ref();
    let ready = (|| {
        let (
            Some(meshes),
            Some(images),
            Some(materials),
            Some(instances),
            Some(specialized),
            Some(cache),
        ) = (meshes, images, materials, instances, specialized, cache)
        else {
            return false;
        };
        if !set.meshes.iter().all(|id| meshes.get(*id).is_some())
            || !set.images.iter().all(|id| images.get(*id).is_some())
            || !set.materials.iter().all(|id| materials.get(*id).is_some())
        {
            return false;
        }
        // Require the real current camera view(s), and the actual prepared
        // material/pipeline for every selected resident mesh visible there.
        // Behind-camera assets need prepared assets, not fake visibility.
        for camera in &set.cameras {
            let key = RetainedViewEntity::new(MainEntity::from(*camera), None, 0);
            let Some((_, visible)) = views
                .iter()
                .find(|(view, _)| view.retained_view_entity == key)
            else {
                return false;
            };
            let visible_ids: HashSet<_> = visible
                .classes
                .values()
                .flat_map(|class| {
                    class
                        .entities_cpu_culling
                        .iter()
                        .map(|(_, main)| *main)
                        .chain(class.entities_gpu_culling.keys().copied())
                })
                .collect();
            for (e, (_, material)) in &set.entities {
                let entity = MainEntity::from(*e);
                if !visible_ids.contains(&entity) {
                    continue;
                }
                let Some(instance) = instances.instances.get(&entity) else {
                    return false;
                };
                if material.is_some_and(|id| id != instance.asset_id)
                    || materials.get(instance.asset_id).is_none()
                {
                    return false;
                }
                if specialized
                    .get(&key)
                    .and_then(|s| s.get(&entity))
                    .and_then(|id| cache.get_render_pipeline(*id))
                    .is_none()
                {
                    return false;
                }
            }
        }
        true
    })();
    if ready {
        probe.ack.store(req.token, Ordering::Release);
    } else {
        // A late extraction from a replaced request cannot clear a newer ack.
        let _ = probe
            .ack
            .compare_exchange(req.token, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

fn active_camera<C: Component>(world: &World) -> Option<(&Camera, &Transform)> {
    let mut q =
        world.try_query_filtered::<(&Camera, &Transform, Option<&RenderLayers>), With<C>>()?;
    let (cam, tr, layers) = q.single(world).ok()?;
    (cam.is_active
        && layers.is_none_or(|l| l.intersects(&RenderLayers::layer(0)))
        && tr.translation.is_finite()
        && tr.rotation.is_finite())
    .then_some((cam, tr))
}
fn aligned(frame: LocalFrame, body: &transport::BodyPose, tr: &Transform) -> bool {
    let p = global_coop_adapter::body_pose_camera(body);
    let eye = frame.body_to_local(p.origin_body).as_vec3();
    let f = frame.vector_to_local(p.forward).as_vec3();
    let up = frame.vector_to_local(p.up).as_vec3();
    // The existing camera's looking_to orthogonalizes up. Compare the constructed basis rather
    // than comparing its projected up against an unprojected up while looking down.
    if !eye.is_finite() || !f.is_finite() || !up.is_finite() || f.cross(up).length_squared() < 1e-8
    {
        return false;
    }
    let expected = Transform::from_translation(eye).looking_to(f, up);
    tr.translation.distance_squared(eye) < 1e-5
        && tr.rotation.dot(expected.rotation).abs() > 0.99999
}

/// Owns the ONE not-yet-consumed request, potentially including a private ticket (no Debug,
/// Clone or serialization). The fieldbook's private OwnedSlot can be part of T without
/// leaking its layout into the UI. A cancelled old generation cannot be replayed.
pub(super) struct DeferredEntry<T> {
    epoch: u64,
    payload: Option<T>,
}
impl<T> DeferredEntry<T> {
    pub(super) fn enqueue(world: &mut World, selected: Route, payload: T) -> Result<Self, String> {
        let epoch = begin(world, selected)?;
        Ok(Self {
            epoch,
            payload: Some(payload),
        })
    }
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn take_when_covered(&mut self, world: &World) -> Option<T> {
        if !cover_submitted(world, self.epoch) {
            return None;
        }
        self.payload.take()
    }
}

/// Read the user's actual primary keyboard/mouse or assigned controller binding. P2 and
/// unrelated pads do not cancel P1's split startup. This only records the request;
/// the existing fieldbook owns safe cancellation, network teardown and the return page.
pub(super) fn back_pressed(world: &mut World) -> bool {
    if !input_blocked(world) {
        return false;
    }
    let focused = world
        .try_query_filtered::<&Window, With<PrimaryWindow>>()
        .is_some_and(|mut q| q.single(world).is_ok_and(|w| w.focused));
    if !focused {
        return false;
    }
    let pad = native_interface::control_capture_pad(world);
    let Some(settings) = world.get_resource::<control_settings::ControlSettings>() else {
        return false;
    };
    if settings.blocked() {
        return false;
    }
    let split = world
        .get_resource::<native_split_input::NativeSplitInput>()
        .filter(|s| s.assigned());
    let action = control_settings::ControlAction::MenuBack;
    // The local non-split fieldbook always has keyboard recovery, even
    // when gameplay uses only a pad. Failed cover/scene receipt may not
    // have a drawable Back button at all: physical Escape then remains a
    // local abort, never a game/control or remote membership command.
    let failed = world
        .get_resource::<LoadingScreen>()
        .is_some_and(|s| s.blocks_input() && !s.pending());
    let key = world
        .get_resource::<ButtonInput<KeyCode>>()
        .zip(world.get_resource::<ButtonInput<MouseButton>>())
        .is_some_and(|(k, m)| {
            (failed && k.just_pressed(KeyCode::Escape))
                || split.is_none_or(|s| s.primary_keyboard_mouse_enabled())
                    && settings.just_pressed(action, k, m)
        });
    let pad_allowed = split.map_or_else(
        || settings.allows_pad(),
        |s| !s.primary_keyboard_mouse_enabled(),
    );
    key || (pad_allowed
        && pad
            .and_then(|e| world.get::<Gamepad>(e))
            .is_some_and(|p| settings.pad_just_pressed(action, p)))
}

/// Presentation-only witness rooted in a fully admitted local Solo frame.
/// The camera may restore its world layers via deferred commands after that
/// admission; the actual published terrain is revalidated on every renewal.
/// Never supplies a canonical/readiness stamp or an input.
#[derive(Default)]
pub(super) struct SnowOpticalLease(Option<SnowOpticalWitness>);
#[derive(Clone, Copy)]
struct SnowOpticalWitness {
    owner: SnowFrostOwner,
    epoch: u64,
    frame: LocalFrame,
    foot: DVec3,
    cell: ChunkId,
    earth: Entity,
    request: ChunkMeshRequest,
    shell: Option<Entity>,
}
/// Prior fully admitted visible local owner, advanced only after the actual
/// rollback-safe movement-only integrator returns its committed body.
#[derive(Clone,Copy)]
pub(super) struct SnowMotionPrior {
    owner:SnowFrostOwner,epoch:u64,frame:LocalFrame,foot:DVec3,
}
impl SnowMotionPrior {
    pub(super) fn matches(self,owner:SnowFrostOwner,epoch:u64,frame:LocalFrame,foot:DVec3)->bool {
        !owner.replaces(self.owner)&&self.epoch==epoch&&self.frame==frame&&self.foot==foot
    }
    pub(super) fn advance(&mut self,frame:LocalFrame,foot:DVec3){self.frame=frame;self.foot=foot;}
}
/// Exact physical-preparation gate used only by the original owner-tree reader
/// and movement dispatcher. The old snow shell is visual only, but the live
/// Earth, existing canonical history and actual current collider source are
/// independent. No equality here claims a completed new snow contour.
pub(super) fn pending_snow_motion_pair(world:&World,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender)->bool {
    (|| {
        let prior=play.snow_motion_prior?;
        let view=world.get_resource::<WorldView>()?;let snow=world.get_resource::<GlobeSnow>()?;
        let loading=world.get_resource::<LoadingScreen>()?;
        let fleet=world.get_resource::<fleet::Fleet>()?;
        if play.snow_ready||loading.blocks_input()||loading.pending()||play.shop||play.fatal_visual
            ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||play.bridge.fault().is_some()
            ||play.bridge.role()!=SessionRole::Solo||play.bridge.local_split_selected()
            ||play.bridge.station_solo_pending()||play.bridge.station_solo_seated()
            ||play.normal_tree_tag.is_none()||play.bridge.hd_sandbox_world().is_some()
            ||fleet.seated()||fleet.garage_open()||!play.history_ready
            ||play.bridge.surface().is_none_or(|f|!f.is_compact()||!play.bridge.profile().matches_frost_geometry(f))
            ||view.center.is_none()||!native_split::primary_scene_ready(&play.bridge,stream)
            ||!view.terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)
            ||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
            ||play.bridge.guest_session()!=play.object_guest_session{return None;}
        let identity=play.bridge.scene_world_identity()?;
        if play.bridge.station_solo_world()!=Some(identity){return None;}
        let owner=SnowFrostOwner::Native{frontier:SessionWetnessFrontier::from_session(&play.bridge),extended:Some(identity)};
        let old=snow.frost_owner?;let foot=play.bridge.runtime().movement().foot_body();
        if owner.replaces(old)||old.replaces(owner)||!prior.matches(owner,snow.async_snow.epoch(),pilot.frame,foot)
            ||!foot.is_finite()||foot.try_normalize()?.distance_squared(pilot.dir)>1e-20{return None;}
        let cell=stream.state().grid().cell_for(pilot.dir)?;
        // A selected tool may change another resident chunk while the local
        // physical body stays on the unchanged committed Earth/snow pair.
        // Never require that the changed chunk is the chunk under the player.
        if play.pending.is_empty()||!stream.visible_earth_at(world,pilot.dir){return None;}
        let row=snow.resident.get(&cell)?;let earth=stream.active_entities(cell)?.0;
        if row.parent!=earth||Some(row.request)!=stream.active_request(cell){return None;}
        // None is a real published clear row, not an absent or staged row.
        // For a nonempty shell require the actual inherited child and asset.
        if let Some((shell,handle))=row.part.as_ref(){
            if world.get::<ChildOf>(*shell)?.parent()!=earth||world.get::<Visibility>(*shell)!=Some(&Visibility::Inherited)
                ||world.get::<Mesh3d>(*shell)?.0!=*handle||world.get_resource::<Assets<Mesh>>()?.get(handle).is_none(){return None;}
        }
        Some(())
    })().is_some()
}
/// Require the actual same active pair, not a queued candidate or staged LOD.
/// The dirty shell stays old visually; no current snow or contact claim.
impl SnowOpticalLease {
    pub(super) fn motion_prior(&self)->Option<SnowMotionPrior>{self.0.map(|w|SnowMotionPrior{owner:w.owner,epoch:w.epoch,frame:w.frame,foot:w.foot})}
    pub(super) fn observe(
        &mut self, play: Option<&NativeSessionPlay>, pilot:&Pilot, view:&WorldView,
        stream:&GlobalStreamRender, snow:Option<&GlobeSnow>, loading:Option<&LoadingScreen>,
        rows:&Query<(&Visibility,&Mesh3d,Option<&ChildOf>,Option<&GlobalStreamChunkPart>),(Without<GlobalHudPanel>,Without<GlobeCrosshair>)>,
        meshes:&Assets<Mesh>, fleet:Option<&fleet::Fleet>, camera:&Transform,
        menu:bool, normal_ready:bool,
    )->bool {
        let current=(|| {
            let play=play?;let snow=snow?;let loading=loading?;
            if menu||loading.blocks_input()||loading.pending()||play.shop||play.fatal_visual
                ||play.bridge.fault().is_some()||play.bridge.role()!=SessionRole::Solo
                ||play.bridge.local_split_selected()||play.bridge.station_solo_pending()
                ||play.normal_tree_tag.is_none()||play.bridge.hd_sandbox_world().is_some()
                ||fleet.is_some_and(|f|f.seated())||!play.history_ready
                ||!view.terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)
                ||stream.frame()!=pilot.frame
                ||!stream.published_observers().is_some_and(|dirs|dirs.len()==1&&dirs[0].distance_squared(pilot.dir)<1e-20)
                ||!camera.translation.is_finite()||!camera.rotation.is_finite()||!camera.scale.is_finite(){return None;}
            // The former normal frame must already have been admitted. A
            // pending exact object/decor/support read is an input/physics gate,
            // not a reason to clear the actual previously drawable scene.
            let identity=play.bridge.scene_world_identity()?;
            if play.bridge.station_solo_world()!=Some(identity){return None;}
            let frontier=SessionWetnessFrontier::from_session(&play.bridge);
            let owner=SnowFrostOwner::Native{frontier,extended:Some(identity)};
            let old=snow.frost_owner?;
            // Allow monotone canonical melt progress with an old visible mesh.
            // Source epoch/world change or rollback always revokes the lease.
            if owner.replaces(old){return None;}
            let foot=play.bridge.runtime().movement().foot_body();
            if !foot.is_finite()||foot.try_normalize()?.distance_squared(pilot.dir)>1e-20{return None;}
            let cell=stream.state().grid().cell_for(pilot.dir)?;
            let(row,request,earth)=(snow.resident.get(&cell)?,stream.active_request(cell)?,stream.active_entities(cell)?.0);
            if row.parent!=earth||row.request!=request{return None;}
            let (visibility,mesh,_,marker)=rows.get(earth).ok()?;
            if *visibility!=Visibility::Visible||meshes.get(&mesh.0).is_none()
                ||marker.is_none_or(|m|m.staged||m.layer!=StreamSurfaceLayer::Earth||m.request!=request){return None;}
            let shell=if let Some((shell,handle))=row.part.as_ref(){
                let (visibility,mesh,parent,_)=rows.get(*shell).ok()?;
                if *visibility!=Visibility::Inherited||parent.is_none_or(|p|p.parent()!=earth)
                    ||mesh.0!=*handle||meshes.get(handle).is_none(){return None;}
                Some(*shell)
            }else{None};
            Some(SnowOpticalWitness{owner,epoch:snow.async_snow.epoch(),frame:pilot.frame,
                foot,cell,earth,request,shell})
        })();
        let Some(now)=current else{self.0=None;return false;};
        if normal_ready {
            // Exact admission and a real published parent/row are sufficient
            // to seed: deferred layer restoration is not a new physics proof.
            self.0=Some(now);
            return false;
        }
        // A canonical or rollback-safe motion tick advances this separate
        // prior only after committing its actual body. A stationary camera
        // can also turn while retaining the same admitted physical pose.
        let advanced=play.and_then(|p|p.snow_motion_prior);
        let keep=self.0.is_some_and(|prior|prior.can_retain(now,advanced));
        if keep {self.0=Some(now);}else{self.0=None;}
        keep
    }
}
impl SnowOpticalWitness {
    fn can_retain(self,now:Self,advanced:Option<SnowMotionPrior>)->bool {
        // Both actual render rows were checked at the point of observation.
        // A replacement may have a different shell/entity/request, including
        // an explicitly empty published row. Do not equate render residency
        // with confirmed current Frost, or require the target/foot chunk to
        // be dirty. Only an admitted pose or independently committed body
        // in the same live epoch can renew this presentation-only lease.
        !now.owner.replaces(self.owner)&&self.epoch==now.epoch
            && ((self.frame==now.frame&&self.foot==now.foot)
                ||advanced.is_some_and(|p|p.matches(now.owner,now.epoch,now.frame,now.foot)))
    }
}

#[cfg(test)]
mod snow_optical_lease_tests {
    use super::*;
    use crate::streaming::{ChunkLod, ChunkTicket};
    use crate::preview_streaming_mesh::ChunkMeshSpec;

    #[test]
    fn movement_prior_requires_actual_advanced_body_and_same_nonrollback_owner() {
        let foot=DVec3::Y*2000.;let frame=LocalFrame::from_radial(foot,DVec3::Y).unwrap();
        let mut prior=SnowMotionPrior{owner:SnowFrostOwner::Legacy{revision:2},epoch:3,frame,foot};
        let newer=SnowFrostOwner::Legacy{revision:3};
        let next=foot+DVec3::X;let next_frame=LocalFrame::from_radial(next,next.normalize()).unwrap();
        assert!(prior.matches(newer,3,frame,foot));assert!(!prior.matches(newer,3,next_frame,next));
        prior.advance(next_frame,next);
        assert!(prior.matches(newer,3,next_frame,next));assert!(!prior.matches(newer,3,frame,foot));
        assert!(!prior.matches(newer,4,next_frame,next));
        assert!(!prior.matches(SnowFrostOwner::Legacy{revision:1},3,next_frame,next));
    }
    #[test]
    fn optical_lease_accepts_actual_row_swaps_and_committed_motion_but_not_rollback() {
        let cell=ChunkId(1);
        let request=ChunkMeshRequest{ticket:ChunkTicket{chunk:cell,stream_epoch:1,generation:2},
            spec:ChunkMeshSpec{id:cell,grid_side:8,lod:ChunkLod::Near,segments:16,edge_segments:[16;4]}};
        let mut world=World::new();let earth=world.spawn_empty().id();let shell=world.spawn_empty().id();
        let foot=DVec3::Y*2000.;
        let prior=SnowOpticalWitness{owner:SnowFrostOwner::Legacy{revision:2},epoch:3,
            frame:LocalFrame::from_radial(foot,DVec3::Y).unwrap(),foot,
            cell,earth,request,shell:Some(shell)};
        assert!(prior.can_retain(SnowOpticalWitness{owner:SnowFrostOwner::Legacy{revision:3},..prior},None));
        assert!(!prior.can_retain(SnowOpticalWitness{owner:SnowFrostOwner::Legacy{revision:1},..prior},None));
        assert!(!prior.can_retain(SnowOpticalWitness{epoch:4,..prior},None));
        assert!(!prior.can_retain(SnowOpticalWitness{foot:foot+DVec3::X,..prior},None));
        // These are actual-row observations, not permission to invent
        // render handles. A fully cleared row or a proven replacement is
        // legal without a visual discontinuity.
        assert!(prior.can_retain(SnowOpticalWitness{shell:None,..prior},None));
        assert!(prior.can_retain(SnowOpticalWitness{request:ChunkMeshRequest{
            ticket:ChunkTicket{generation:3,..request.ticket},..request},..prior},None));
        let next=foot+DVec3::X;
        let next_frame=LocalFrame::from_radial(next,next.normalize()).unwrap();
        let moved=SnowOpticalWitness{foot:next,frame:next_frame,..prior};
        let mut advanced=SnowMotionPrior{owner:prior.owner,epoch:prior.epoch,frame:prior.frame,foot};
        assert!(!prior.can_retain(moved,Some(advanced)));
        advanced.advance(next_frame,next);
        assert!(prior.can_retain(moved,Some(advanced)));
        assert!(!prior.can_retain(SnowOpticalWitness{epoch:4,..moved},Some(advanced)));
    }
}
