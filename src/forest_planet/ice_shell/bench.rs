//! Two separate native review runs, differing only by FOREST_ICE_BENCH=off/on.
//! Never schedule in play. CSV rows pair an app frame with the most recent
//! *new* async render result. Compare distributions, not frame-by-frame deltas.
use super::{Route, SHOTS, capture};
use crate::{
    global_decor_render::ice_material::{IceMaterial, IcePalette},
    global_object_frost::IceFrostAttachment,
};
use bevy::{
    diagnostic::DiagnosticsStore, platform::time::Instant, prelude::*,
    render::renderer::RenderAdapterInfo, window::PrimaryWindow,
};
use std::{collections::HashSet, env, fs::File, io::Write};

const FRAMES: usize = 180;

pub(super) fn warmup() -> usize {
    if env::var_os("FOREST_ICE_BENCH").is_some() {
        FRAMES
    } else {
        0
    }
}

#[derive(Resource)]
struct Meter {
    start: Instant,
    last: Option<Instant>,
    shot: usize,
    rows: Vec<String>,
    header: String,
    csv: File,
}

pub(super) fn install(app: &mut App) {
    let Some(mode) = env::var_os("FOREST_ICE_BENCH") else {
        return;
    };
    assert!(
        env::var_os("FOREST_ICE_THAW").is_none(),
        "bench compares the unedited route"
    );
    let mode = match mode.to_str() {
        Some("on") => "on",
        Some("off") => {
            app.add_systems(PostStartup, |world: &mut World| {
                world
                    .remove_resource::<IcePalette>()
                    .expect("ice bench needs the native palette");
            });
            "off"
        }
        _ => panic!("FOREST_ICE_BENCH must be on or off"),
    };
    let profile = env::var("FOREST_VISUAL_PROFILE").unwrap();
    let mood = env::var("FOREST_VISUAL_MOOD").unwrap_or_else(|_| "session".into());
    let reduced = env::var("FOREST_VISUAL_REDUCED_MOTION").unwrap_or_else(|_| "0".into());
    let mut csv = File::create_new(app.world().resource::<Route>().out.join("bench.csv"))
        .expect("new bench.csv");
    writeln!(csv, "mode,profile,mood,reduced,scenes,adapter,width,height,scene,frame,frame_ms,cpu_ms,gpu_ms,opaque_ms,transparent_ms,opaque_fs,transparent_fs,opaque_vs,transparent_vs,coats,entities,meshes,vertices,materials").unwrap();
    app.add_plugins(super::super::timer::MetricsGpuTimer)
        .insert_resource(Meter {
            start: Instant::now(),
            last: None,
            shot: 0,
            rows: Vec::new(),
            header: format!("{mode},{profile},{mood},{reduced},{}", SHOTS.len()),
            csv,
        })
        .add_systems(First, |mut m: ResMut<Meter>| m.start = Instant::now())
        .add_systems(Last, measure.after(capture));
}

// Bevy stamps every diagnostic in a single render readback with the same
// Instant. Missing query support / delayed readbacks must leave empty cells.
fn counters(store: &DiagnosticsStore, last: &mut Option<Instant>) -> String {
    const PATHS: [&str; 7] = [
        "/e172_render_graph/elapsed_gpu",
        "/main_opaque_pass_3d/elapsed_gpu",
        "/main_transparent_pass_3d/elapsed_gpu",
        "/main_opaque_pass_3d/fragment_shader_invocations",
        "/main_transparent_pass_3d/fragment_shader_invocations",
        "/main_opaque_pass_3d/vertex_shader_invocations",
        "/main_transparent_pass_3d/vertex_shader_invocations",
    ];
    let mut fields: [Option<f64>; 7] = [None; 7];
    let newest = store
        .iter()
        .filter(|d| d.path().as_str().starts_with("render/"))
        .filter_map(|d| d.measurement().map(|m| m.time))
        .max();
    if let Some(time) = newest.filter(|t| Some(*t) > *last) {
        *last = Some(time);
        for d in store.iter() {
            if let Some(m) = d
                .measurement()
                .filter(|m| m.time == time && m.value.is_finite() && m.value >= 0.)
                && let Some(i) = PATHS.iter().position(|p| d.path().as_str().ends_with(*p))
            {
                fields[i] = Some(m.value);
            }
        }
    }
    fields
        .map(|v| v.map_or_else(String::new, |n| n.to_string()))
        .join(",")
}

fn measure(
    mut meter: ResMut<Meter>,
    route: Res<Route>,
    time: Res<Time<Real>>,
    store: Res<DiagnosticsStore>,
    adapter: Res<RenderAdapterInfo>,
    window: Single<&Window, With<PrimaryWindow>>,
    shells: Query<(
        &Mesh3d,
        &MeshMaterial3d<IceMaterial>,
        Has<IceFrostAttachment>,
    )>,
    assets: Res<Assets<Mesh>>,
) {
    let m = &mut *meter;
    let cpu = m.start.elapsed().as_secs_f64() * 1000.;
    let gpu = counters(&store, &mut m.last);
    if route.settled > 0 {
        let dt = time.delta_secs_f64() * 1000.;
        m.rows.push(format!("{dt:.6},{cpu:.6},{gpu}"));
        return;
    }
    // A reset without advancing the shot invalidates the entire partial
    // window. Count active resources and write only on the excluded photo frame.
    if route.index > m.shot {
        let name = SHOTS[m.shot].name;
        let mut meshes = HashSet::new();
        let mut materials = HashSet::new();
        let (mut coats, mut entities, mut vertices) = (0, 0, 0);
        for (mesh, material, near) in &shells {
            entities += 1;
            coats += usize::from(near);
            materials.insert(material.0.id());
            if meshes.insert(mesh.0.id()) {
                vertices += assets
                    .get(mesh.0.id())
                    .expect("live ice mesh")
                    .count_vertices();
            }
        }
        let sharing = format!(
            "{coats},{entities},{},{vertices},{}",
            meshes.len(),
            materials.len()
        );
        let device = format!(
            "{} {:?} {}",
            adapter.name, adapter.backend, adapter.driver_info
        )
        .replace([',', '"', '\r', '\n'], " ");
        let size = window.resolution.physical_size();
        let prefix = format!("{},{device},{},{},{name}", m.header, size.x, size.y);
        assert!(
            m.rows.len() >= FRAMES,
            "review warmup must include bench::warmup()"
        );
        let mut output = String::new();
        for (i, row) in m.rows[m.rows.len() - FRAMES..].iter().enumerate() {
            use std::fmt::Write as _;
            writeln!(output, "{prefix},{i},{row},{sharing}").unwrap();
        }
        m.csv.write_all(output.as_bytes()).expect("write bench.csv");
        println!(
            "ICE_BENCH {prefix} frames={FRAMES} coats/entities/meshes/vertices/materials={sharing}"
        );
        m.shot = route.index;
    }
    m.rows.clear();
}
