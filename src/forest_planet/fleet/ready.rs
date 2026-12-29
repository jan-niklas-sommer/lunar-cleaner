//! Wait for the real streamed earth material in this camera before the
//! first footprint. A resident CPU chunk alone may still show sky through
//! a newly cut opening while the extended ground shader compiles.
use super::*;
use bevy::{
    pbr::SpecializedMaterialPipelineCache,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::PipelineCache,
        sync_world::MainEntity,
        view::RetainedViewEntity,
    },
};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Resource, Default, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct FirstGround {
    camera: Option<Entity>,
    earth: Vec<Entity>,
    ack: Arc<AtomicBool>,
}

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        app.world_mut().resource_mut::<Fleet>().ready = true;
        return;
    }
    app.init_resource::<FirstGround>()
        .add_plugins(ExtractResourcePlugin::<FirstGround>::default())
        .add_systems(PostUpdate, request);
    app.get_sub_app_mut(RenderApp).unwrap().add_systems(
        Render,
        rendered
            .after(RenderSystems::Render)
            .before(RenderSystems::Cleanup),
    );
}
/// Never reuse a previous world's render-thread acknowledgement. A delayed
/// extraction may still set the retired Arc, but cannot open the new gate.
pub(super) fn reset(world: &mut World) {
    let headless = !world.contains_resource::<FirstGround>();
    if !headless { world.insert_resource(FirstGround::default()); }
    // A V17 Guest has no mutable Fleet, so also retire the old ACK without
    // constructing a local Garage solely to receive it.
    if let Some(mut f) = world.get_resource_mut::<Fleet>() { f.ready = headless; }
}
fn request(
    mut target: ResMut<FirstGround>,
    f: Option<ResMut<Fleet>>,
    play: PlayRead,
    camera: Single<Entity, With<GlobalCamera>>,
    ground: Query<(Entity, &GlobalStreamChunkPart), With<MeshMaterial3d<global_materials::Ground>>>,
) {
    let Some(mut f) = f else { return; };
    let Some(play) = play.view() else { return; };
    if f.ready || !play.snow_ready {
        return;
    }
    if target.ack.load(Ordering::Acquire) {
        f.ready = true;
        target.earth.clear();
        info!("WALDFLOTTE Bodenmaterial gezeichnet");
        return;
    }
    target.camera = Some(*camera);
    target.earth.clear();
    target.earth.extend(
        ground
            .iter()
            .filter(|(_, part)| !part.staged && part.layer == StreamSurfaceLayer::Earth)
            .map(|(e, _)| e),
    );
}
fn rendered(
    probe: Option<Res<FirstGround>>,
    special: Option<Res<SpecializedMaterialPipelineCache>>,
    cache: Res<PipelineCache>,
) {
    let (Some(probe), Some(special)) = (probe, special) else {
        return;
    };
    if probe.ack.load(Ordering::Relaxed) {
        return;
    }
    let Some(camera) = probe.camera else { return };
    let key = RetainedViewEntity::new(MainEntity::from(camera), None, 0);
    let Some(view) = special.get(&key) else {
        return;
    };
    if probe.earth.iter().any(|e| {
        view.get(&MainEntity::from(*e))
            .is_some_and(|id| cache.get_render_pipeline(*id).is_some())
    }) {
        probe.ack.store(true, Ordering::Release)
    }
}
