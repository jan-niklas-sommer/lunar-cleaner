//! Opt-in wall-clock instrumentation for the actual native entry. No simulation writes.
//! File schema and interpretation: docs/abnahme/performance-sprint/benchmark.md.
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    time::Instant,
};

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
    let Some(path) = std::env::var_os("FOREST_PERF_FRAMES") else {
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
