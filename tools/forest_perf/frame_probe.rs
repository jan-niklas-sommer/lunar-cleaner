//! Opt-in wall-clock instrumentation for the actual native entry. No simulation writes.
//! File schema and interpretation: docs/abnahme/performance-sprint/benchmark.md.
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    time::Instant,
    sync::atomic::{AtomicBool,AtomicU64,Ordering},
};

// Only installed for an explicit trace+CSV diagnostic run. In ordinary play
// the existing frame probe installs no systems, and marker callers return
// after one relaxed atomic load (no clocks, allocation, span or ID creation).
static MARKERS:AtomicBool=AtomicBool::new(false);
static CURRENT_FRAME:AtomicU64=AtomicU64::new(0);
static NEXT_PULSE:AtomicU64=AtomicU64::new(0);
static NEXT_JOB:AtomicU64=AtomicU64::new(0);

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct TracePulseId(u64);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum TracePulseStage{Input,Enqueue,WorkerBegin,WorkerEnd,Publish,Hud,ToolVisible}
impl TracePulseStage{
    const fn label(self)->&'static str{match self{
        Self::Input=>"input",Self::Enqueue=>"enqueue",Self::WorkerBegin=>"worker_begin",
        Self::WorkerEnd=>"worker_end",Self::Publish=>"publish",Self::Hud=>"hud",Self::ToolVisible=>"tool_visible",
    }}
}
/// Caller must supply the actual admitted job/frontier; no diagnostic ID is
/// permitted to grant authority. `None` is unbound (job_id=0), not a guessed
/// first job. Frontier 0 is valid; explicit `frontier_known` distinguishes it.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct TraceJob{job_id:u64,frontier:u64}

pub(crate) fn trace_markers_enabled()->bool{MARKERS.load(Ordering::Relaxed)}

/// Call only at a real observed input event. Copy the returned trace-only ID
/// through the existing receipt and accepted async job; never mint a second
/// ID to fill a missing stage, and never write it into gameplay/save state.
pub(crate) fn trace_input()->Option<TracePulseId>{
    if !trace_markers_enabled()||CURRENT_FRAME.load(Ordering::Relaxed)==0{return None;}
    let previous=NEXT_PULSE.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|v|v.checked_add(1)).ok()?;
    let pulse=TracePulseId(previous+1);
    trace_pulse(Some(pulse),TracePulseStage::Input,None);
    Some(pulse)
}

/// Mint a bounded, process-local diagnostic job ID only at a real admitted
/// enqueue (not on candidate selection). Copy the actual frontier directly
/// from the existing accepted SnowJobKey. No pulse association => no marker.
pub(crate) fn trace_enqueue(pulse:Option<TracePulseId>,frontier:u64)->Option<TraceJob>{
    if !trace_markers_enabled()||pulse.is_none()||CURRENT_FRAME.load(Ordering::Relaxed)==0{return None;}
    let previous=NEXT_JOB.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|v|v.checked_add(1)).ok()?;
    let job=TraceJob{job_id:previous+1,frontier};
    trace_pulse(pulse,TracePulseStage::Enqueue,Some(job));
    Some(job)
}

/// Trace-only instant witness represented by a very short entered INFO span:
/// Bevy 0.20.1 ChromeLayer names spans with formatted fields (unlike events).
/// Async worker may cross frame boundary; ID is the last STARTED native probe
/// frame at the instant of observation, not a render-complete/display timestamp.
/// No payload text, coordinates, secret, unbounded collections or allocations
/// before the explicit flag and valid trace-only ID check.
pub(crate) fn trace_pulse(pulse:Option<TracePulseId>,stage:TracePulseStage,job:Option<TraceJob>){
    if !trace_markers_enabled(){return;}
    let Some(pulse)=pulse else{return;};
    let frame_id=CURRENT_FRAME.load(Ordering::Relaxed);
    if frame_id==0{return;}
    let (job_id,frontier,frontier_known)=match job{
        Some(job) if job.job_id!=0=>(job.job_id,job.frontier,true),
        Some(_)=>return, // zero reserved for unbound; never fabricate linkage
        None=>(0,0,false),
    };
    let _entered=bevy::log::info_span!("forest_perf_pulse",pulse_id=pulse.0,frame_id,
        stage=stage.label(),job_id,frontier,frontier_known).entered();
}

/// Runs only in marker mode and only in the same main App as the CSV probe.
/// First establishes the current frame ID; existing Last closes that exact
/// interval. Workers read the same atomic instead of a separate FrameCount.
fn begin_trace_frame(trace:Res<FrameTrace>){
    if !trace_markers_enabled(){return;}
    let next=trace.frame.checked_add(1).unwrap_or(0);
    CURRENT_FRAME.store(next,Ordering::Relaxed);
}

fn trace_frame_marker(frame_id:u64,elapsed_ns:u128,app_gap_ns:u128,phase:&'static str){
    if !trace_markers_enabled(){return;}
    if CURRENT_FRAME.load(Ordering::Relaxed)!=frame_id{return;}
    let (Ok(elapsed_ns),Ok(app_gap_ns))=(u64::try_from(elapsed_ns),u64::try_from(app_gap_ns))else{return;};
    let _entered=bevy::log::info_span!("forest_perf_frame",frame_id,elapsed_ns,app_gap_ns,phase).entered();
}

#[derive(Resource)]
struct FrameTrace {
    out: BufWriter<std::fs::File>,
    start: Instant,
    previous: Option<Instant>,
    frame: u64,
    failed: bool,
}

/// Install after all other native application plugins, before `app.run()`.
/// No extra systems or allocation in ordinary play (env flag absent).
pub(super) fn install(app: &mut App) {
    install_render(app);
    install_occlusion(app);
    let requested_markers=matches!(std::env::var("FOREST_PERF_TRACE_MARKERS").as_deref(),Ok("1")|Ok("true"));
    let Some(path) = std::env::var_os("FOREST_PERF_FRAMES") else {
        if requested_markers{eprintln!("FOREST_PERF trace markers require explicit FOREST_PERF_FRAMES");}
        return;
    };
    let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => file,
        Err(err) => {
            eprintln!("FOREST_PERF frames unavailable: {err}");
            return;
        }
    };
    let mut out = BufWriter::with_capacity(64 * 1024, file);
    if let Err(err) = writeln!(
        out,
        "frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode"
    ) {
        eprintln!("FOREST_PERF header unavailable: {err}");
        return;
    }
    app.insert_resource(FrameTrace {
        out,
        start: Instant::now(),
        previous: None,
        frame: 0,
        failed: false,
    })
    .add_systems(Last, frame);
    if requested_markers{
        CURRENT_FRAME.store(0,Ordering::Relaxed);
        NEXT_PULSE.store(0,Ordering::Relaxed);
        NEXT_JOB.store(0,Ordering::Relaxed);
        MARKERS.store(true,Ordering::Relaxed);
        app.add_systems(First,begin_trace_frame);
    }
}

fn frame(
    mut trace: ResMut<FrameTrace>,
    window: Query<&Window, With<PrimaryWindow>>,
    play: Option<Res<crate::NativeSessionPlay>>,
    field: Option<Res<crate::cozy_menu::FieldState>>,
) {
    if trace.failed {
        return;
    }
    let now = Instant::now();
    let previous = trace.previous.replace(now);
    trace.frame += 1;
    let Some(previous) = previous else {
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    // Phase is a read of actual native presentation state, NOT proof of a displayed
    // frame. The first interval spanning a phase transition is excluded by analyzer.
    let phase = match play.as_deref() {
        Some(play) if play.fatal_visual => "fatal",
        Some(_) if field.as_deref().is_some_and(|s| !s.is_hidden()) => "menu",
        Some(play) if play.snow_ready => "play",
        Some(_) => "loading",
        None => "menu",
    };
    let index = trace.frame;
    let elapsed = now.duration_since(trace.start).as_nanos();
    let gap = now.duration_since(previous).as_nanos();
    trace_frame_marker(index,elapsed,gap,phase);
    let result = writeln!(
        trace.out,
        "{index},{elapsed},{gap},{phase},{},{},{},{:?}",
        window.resolution.physical_width(),
        window.resolution.physical_height(),
        window.focused,
        window.present_mode
    )
    .and_then(|_| {
        if index % 120 == 0 {
            trace.out.flush()
        } else {
            Ok(())
        }
    });
    if let Err(err) = result {
        trace.failed = true;
        MARKERS.store(false,Ordering::Relaxed);
        eprintln!("FOREST_PERF frames stopped: {err}");
    }
}

/// Separate diagnostic run: actual Bevy render spans, not inferred from app FPS.
/// Timestamp queries/readback can perturb timings; disable for the A/B pacing run.
#[derive(Resource)]
struct RenderTrace {
    out: BufWriter<std::fs::File>,
    start: Instant,
    last: std::collections::HashMap<String, bevy::platform::time::Instant>,
    frame: u64,
    failed: bool,
}

fn install_render(app: &mut App) {
    use bevy::render::diagnostic::RenderDiagnosticsPlugin;
    let Some(path) = std::env::var_os("FOREST_PERF_RENDER") else {
        return;
    };
    let file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(f) => f,
        Err(err) => {
            eprintln!("FOREST_PERF render diagnostics unavailable: {err}");
            return;
        }
    };
    let mut out = BufWriter::with_capacity(64 * 1024, file);
    if let Err(err) = writeln!(out, "read_frame,elapsed_ns,path,span_ms") {
        eprintln!("FOREST_PERF render diagnostic header unavailable: {err}");
        return;
    }
    if !app.is_plugin_added::<RenderDiagnosticsPlugin>() {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render_app.add_systems(bevy::render::Render, report_timestamp_features);
    } else {
        eprintln!("FOREST_PERF_GPU no RenderApp; GPU timing unavailable");
    }
    app.insert_resource(RenderTrace {
        out,
        start: Instant::now(),
        last: Default::default(),
        frame: 0,
        failed: false,
    })
    .add_systems(Last, render_spans);
}

fn render_spans(
    mut trace: ResMut<RenderTrace>,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
) {
    if trace.failed {
        return;
    }
    trace.frame += 1;
    let frame = trace.frame;
    let elapsed = trace.start.elapsed().as_nanos();
    for diagnostic in diagnostics.iter() {
        let path = diagnostic.path().as_str();
        if !path.starts_with("render/")
            || !(path.ends_with("/elapsed_gpu") || path.ends_with("/elapsed_cpu"))
        {
            continue;
        }
        let Some(m) = diagnostic.measurement() else {
            continue;
        };
        if !m.value.is_finite() || m.value < 0. {
            continue;
        }
        if let Some(last) = trace.last.get_mut(path) {
            if *last == m.time {
                continue;
            }
            *last = m.time;
        } else {
            trace.last.insert(path.to_owned(), m.time);
        }
        // Paths are engine labels, but quote them as normal CSV regardless.
        if let Err(err) = writeln!(
            trace.out,
            "{frame},{elapsed},\"{}\",{}",
            path.replace('"', "\"\""),
            m.value
        ) {
            trace.failed = true;
            eprintln!("FOREST_PERF render diagnostics stopped: {err}");
            return;
        }
    }
    if frame % 120 == 0 {
        if let Err(err) = trace.out.flush() {
            trace.failed = true;
            eprintln!("FOREST_PERF render diagnostics flush stopped: {err}");
        }
    }
}

fn report_timestamp_features(
    device: Res<bevy::render::renderer::RenderDevice>,
    mut reported: Local<bool>,
) {
    if *reported {
        return;
    }
    *reported = true;
    use bevy::render::render_resource::WgpuFeatures as F;
    let features = device.features();
    eprintln!(
        "FOREST_PERF_GPU timestamp_query={} inside_passes={} inside_encoders={}",
        features.contains(F::TIMESTAMP_QUERY),
        features.contains(F::TIMESTAMP_QUERY_INSIDE_PASSES),
        features.contains(F::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    );
}

// Explicit A/B experiment only: absent flag means the shipping/default camera
// owner is untouched. Keep DepthPrepass-only separate from GPU occlusion.
use bevy::core_pipeline::prepass::{DepthPrepass, DeferredPrepass};
use bevy::render::{
    batching::gpu_preprocessing::GpuPreprocessingSupport,
    occlusion_culling::OcclusionCulling,
    renderer::{RenderAdapter, RenderDevice},
    view::NoIndirectDrawing,
};
#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum OcclusionTrial { Depth, Occlusion }
#[derive(Resource)]
struct TrialSupport(bool);
#[derive(Component)]
struct TrialDepth;
#[derive(Component)]
struct TrialOcclusion;
fn install_occlusion(app: &mut App) {
    let mode=match std::env::var("FOREST_PERF_OCCLUSION").as_deref(){
        Ok("depth")=>OcclusionTrial::Depth,
        Ok("occlusion")=>OcclusionTrial::Occlusion,
        Ok(other)=>{eprintln!("FOREST_PERF_OCCLUSION unknown mode {other}");return;},
        Err(_)=>return,
    };
    app.insert_resource(mode)
        .add_systems(Startup, check_occlusion_device)
        .add_systems(PostUpdate, apply_occlusion_trial);
}
fn check_occlusion_device(world:&mut World){
    let support=world.contains_resource::<RenderDevice>()
        && world.contains_resource::<RenderAdapter>()
        && GpuPreprocessingSupport::from_world(world).is_culling_supported();
    eprintln!("FOREST_PERF_OCCLUSION gpu_culling_supported={support}");
    world.insert_resource(TrialSupport(support));
}
fn apply_occlusion_trial(
    mut commands: Commands,
    trial: Res<OcclusionTrial>,
    support: Option<Res<TrialSupport>>,
    play: Option<Res<crate::NativeSessionPlay>>,
    cameras: Query<(Entity,&Camera,Has<DepthPrepass>,Has<DeferredPrepass>,Has<NoIndirectDrawing>,
        Has<OcclusionCulling>,Has<TrialDepth>,Has<TrialOcclusion>),
        (With<Camera3d>, Or<(With<crate::GlobalCamera>,With<crate::native_split_camera::SplitPartnerCamera>)>)>,
){
    for (id,camera,depth,deferred,no_indirect,occ,owned_depth,owned_occ) in &cameras {
        let allowed=play.is_some() && camera.is_active && !deferred && !no_indirect
            && (*trial==OcclusionTrial::Depth || support.as_ref().is_some_and(|s|s.0));
        if !allowed {
            if owned_occ {commands.entity(id).remove::<(TrialOcclusion,OcclusionCulling)>();}
            if owned_depth {commands.entity(id).remove::<(TrialDepth,DepthPrepass)>();}
            continue;
        }
        if !depth {
            commands.entity(id).insert((TrialDepth,DepthPrepass));
        }
        if *trial==OcclusionTrial::Occlusion && !occ {
            commands.entity(id).insert((TrialOcclusion,OcclusionCulling));
            eprintln!("FOREST_PERF_OCCLUSION enabled camera={id:?}");
        }
    }
}