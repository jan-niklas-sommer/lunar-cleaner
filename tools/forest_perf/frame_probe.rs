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
