//! Opt-in GPU timestamp bracket adapted from the accepted E154 real-renderer proof.
use bevy::{
    ecs::system::NonSendMarker,
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{
            DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, resolve_encoder,
        },
        render_resource::{CommandEncoderDescriptor, WgpuFeatures},
        renderer::{PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems},
    },
};
#[derive(Resource, Default)]
struct Bracket(Option<std::thread::ThreadId>);
/// Install after DefaultPlugins only when GPU profiling is desired. Leaves GPU value None
/// if no renderer/timestamp support is present. The reported interval is GPU RenderGraph time.
pub struct MetricsGpuTimer;
impl Plugin for MetricsGpuTimer {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderDiagnosticsPlugin>() {
            app.add_plugins(RenderDiagnosticsPlugin);
        }
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.init_resource::<Bracket>().add_systems(
                RenderGraph,
                (
                    begin.in_set(RenderGraphSystems::Begin),
                    end.after(RenderGraphSystems::Render)
                        .before(resolve_encoder)
                        .before(RenderGraphSystems::Submit),
                ),
            );
        }
    }
}
fn begin(
    _main: NonSendMarker,
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut bracket: ResMut<Bracket>,
) {
    if !device
        .features()
        .contains(WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    {
        return;
    }
    bracket.0 = Some(std::thread::current().id());
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("E172 graph begin"),
    });
    recorder.begin_time_span(&mut encoder, "e172_render_graph".into());
    pending.push_encoder(encoder, "E172 graph begin");
}
fn end(
    _main: NonSendMarker,
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut bracket: ResMut<Bracket>,
) {
    let Some(t) = bracket.0.take() else {
        return;
    };
    assert_eq!(
        t,
        std::thread::current().id(),
        "GPU timestamp bracket cross-thread"
    );
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("E172 graph end"),
    });
    recorder.end_time_span(&mut encoder);
    pending.push_encoder(encoder, "E172 graph end");
}
