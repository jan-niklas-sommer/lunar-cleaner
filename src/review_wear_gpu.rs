//! E154 optional whole native render-graph GPU interval. Measured render-graph diagnostic.
//! Copy only after E151–153 integrated; coordinate main.rs hook with root.
//!
//! Bevy 0.20.1 DiagnosticsRecorder closes spans by caller ThreadId.
//! Use NonSendMarker in *both* systems to execute on the schedule's main thread.
//! Do NOT begin/end the guard across arbitrary parallel systems. Only this
//! render-graph bracket is aggregated; nested CPU/GPU pass spans are diagnostic.
use bevy::{
    diagnostic::{DiagnosticsStore, FrameCount},
    ecs::system::NonSendMarker,
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, resolve_encoder},
        render_resource::{CommandEncoderDescriptor, WgpuFeatures},
        renderer::{PendingCommandBuffers, RenderAdapterInfo, RenderDevice, RenderGraph, RenderGraphSystems},
    },
    time::TimeUpdateStrategy,
};
use std::time::{Duration, Instant};

#[derive(Resource, Default)]
struct BracketThread(Option<std::thread::ThreadId>);

/// Only the test fixture may mark this ready. Require actual layout/model
/// import and active workers. Never set in production. No gameplay mutation.
#[derive(Resource, Default)]
pub struct WearPerfReady(pub bool, pub u32);

pub(super) fn opted_in() -> bool {
    super::wear_review::enabled() && std::env::var("EISPLANET_WEAR_PERF").as_deref() == Ok("1")
        && std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok("machines:network")
        && std::env::args().skip(1).eq(["--solo".to_string()])
        && std::env::var_os("EISPLANET_REVIEW_PNG")
            .is_some_and(|p| !std::path::Path::new(&p).exists())
        && std::env::var_os("EISPLANET_REVIEW_SEQUENCE").is_none()
}

/// Call before main app.run(), after DefaultPlugins; only in valid fresh
/// isolated review. In WindowPlugin choose AutoNoVsync *only* if opted_in().
pub fn install(app: &mut App) {
    if !opted_in() {
        return;
    }
    app.init_resource::<WearPerfReady>();
    // Same 60 Hz simulation time per app frame for A/B, independently of
    // renderer throughput. Review-only. Do NOT report manual frame time
    // as measured performance. WGPU GPU timestamps are the metric.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    if !app.is_plugin_added::<RenderDiagnosticsPlugin>() {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .init_resource::<BracketThread>()
            .add_systems(
                RenderGraph,
                (
                    start_bracket.in_set(RenderGraphSystems::Begin),
                    finish_bracket
                        .after(RenderGraphSystems::Render)
                        .before(resolve_encoder)
                        .before(RenderGraphSystems::Submit),
                ),
            );
    }
    app.add_systems(Startup, set_no_vsync).add_systems(Update, read_gpu);
}

fn capable(device: &RenderDevice) -> bool {
    device.features().contains(
        WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
    )
}

fn start_bracket(
    _main: NonSendMarker,
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    adapter: Res<RenderAdapterInfo>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut thread: ResMut<BracketThread>,
    mut reported: Local<bool>,
) {
    if !*reported {
        info!(
            "E154_GPU_CAPS backend={:?} adapter={:?} timestamp_query={} inside_encoders={}",
            adapter.backend,
            adapter.name,
            device.features().contains(WgpuFeatures::TIMESTAMP_QUERY),
            device.features().contains(WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS),
        );
        *reported = true;
    }
    if !capable(&device) { return; }
    thread.0 = Some(std::thread::current().id());
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("E154 native scene GPU begin")
    });
    recorder.begin_time_span(&mut encoder, "e154_scene_total".into());
    pending.push_encoder(encoder, "E154 native scene GPU begin");
}

fn finish_bracket(
    _main: NonSendMarker,
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut thread: ResMut<BracketThread>,
) {
    let Some(caller) = thread.0.take() else { return };
    assert_eq!(caller, std::thread::current().id(), "E154 diagnostic bracket must close on its opening thread");
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("E154 native scene GPU end")
    });
    recorder.end_time_span(&mut encoder);
    pending.push_encoder(encoder, "E154 native scene GPU end");
    // Ordered before Bevy's resolve_encoder, then Submit. PendingCommandBuffers
    // preserves ordering even if wgpu build tasks finish encoders in parallel.
    // Includes RenderGraph passes (camera, shadow, scene, UI) but not final
    // swap-chain present/CPU, screenshots or readbacks after RenderGraph.
}

#[derive(Default)]
struct SampleState {
    ready_frame: Option<u32>,
    last_time: Option<Instant>,
    n: u32,
}

fn read_gpu(
    mut ready: ResMut<WearPerfReady>,
    store: Res<DiagnosticsStore>,
    frame: Res<FrameCount>,
    mut s: Local<SampleState>,
) {
    if !ready.0 || ready.1 >= 210 {
        return;
    }
    let warmup_from = *s.ready_frame.get_or_insert(frame.0);
    if frame.0.saturating_sub(warmup_from) < 120 {
        return;
    }
    // Only the *single* named enclosing GPU diagnostic, not summed nested
    // spans. Do not silently substitute elapsed_cpu or stale values.
    let Some(d) = store.iter().find(|d| d.path().as_str() == "render/e154_scene_total/elapsed_gpu") else { return };
    let Some(m) = d.measurement() else { return };
    if s.last_time == Some(m.time) || !m.value.is_finite() || m.value <= 0.0 {
        return;
    }
    s.last_time = Some(m.time);
    s.n += 1; ready.1 = s.n;
    info!("E154_GPU_SAMPLE sample={} read_frame={} elapsed_gpu_ms={:.6}", s.n, frame.0, m.value);
}

fn set_no_vsync(mut window:Query<&mut Window,With<bevy::window::PrimaryWindow>>) {
    if let Ok(mut window)=window.single_mut(){window.present_mode=bevy::window::PresentMode::AutoNoVsync;}
}