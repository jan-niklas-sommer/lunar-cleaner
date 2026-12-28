//! Reproducible camera path for the native globe. Only enabled inside an
//! explicit proof run. No gameplay, save, network or ordinary camera changes.
use crate::{
    GlobalHud, GlobalProof, Pilot, WorldView,
    global_streaming_render::{GlobalStreamRender, GlobalStreamingRenderSet},
    pilot_control, step_dir, tangent, try_move,
};
use bevy::{
    app::AppExit,
    diagnostic::DiagnosticsStore,
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, PrimaryWindow, WindowResolution},
};
#[path = "../studio/metrics/render_timer.rs"]
mod timer;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

static COUNT: AtomicUsize = AtomicUsize::new(0);
pub fn trace(path: &str) {
    static PROOF: OnceLock<bool> = OnceLock::new();
    if *PROOF.get_or_init(|| std::env::var_os("FOREST_GLOBAL_PROOF").is_some()) {
        println!("GLOBAL_MODEL {path}");
        COUNT.fetch_add(1, Ordering::Relaxed);
    }
}

pub struct MaterialReview;
impl Plugin for MaterialReview {
    fn build(&self, app: &mut App) {
        if std::env::var_os("FOREST_GLOBAL_PROOF").is_none()
            || std::env::var_os("FOREST_MATERIAL_GLOBE").is_none()
        {
            return;
        }
        if std::env::var("FOREST_MATERIAL_GLOBE").as_deref() == Ok("profile") {
            app.add_plugins(timer::MetricsGpuTimer)
                .insert_resource(Meter {
                    start: Instant::now(),
                    last_gpu: None,
                    frame: None,
                })
                .add_systems(
                    Startup,
                    |mut win: Single<&mut Window, With<PrimaryWindow>>| {
                        win.resolution =
                            WindowResolution::new(1920, 1080).with_scale_factor_override(1.);
                        win.present_mode = PresentMode::AutoNoVsync;
                    },
                )
                .add_systems(First, |mut m: ResMut<Meter>| m.start = Instant::now())
                .add_systems(Last, measure);
        }
        app.init_resource::<Route>()
            .add_systems(Update, pose.before(pilot_control))
            .add_systems(Update, capture.after(GlobalStreamingRenderSet));
    }
}
#[derive(Resource)]
struct Meter {
    start: Instant,
    last_gpu: Option<bevy::platform::time::Instant>,
    frame: Option<(&'static str, u32)>,
}

fn measure(
    mut meter: ResMut<Meter>,
    diagnostics: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    window: Single<&Window, With<PrimaryWindow>>,
    stream: Res<GlobalStreamRender>,
    standards: Res<Assets<StandardMaterial>>,
    meshes: Res<Assets<Mesh>>,
    images: Res<Assets<Image>>,
    instances: Query<&Mesh3d>,
    mut changed: MessageReader<AssetEvent<Mesh>>,
) {
    let edits = changed
        .read()
        .filter(|e| matches!(e, AssetEvent::Added { .. } | AssetEvent::Modified { .. }))
        .count();
    let Some((name, index)) = meter.frame.take() else {
        return;
    };
    let cpu = meter.start.elapsed().as_secs_f64() * 1000.;
    let gpu = diagnostics
        .iter()
        .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
        .and_then(|d| d.measurement())
        .filter(|m| Some(m.time) != meter.last_gpu)
        .map(|m| {
            meter.last_gpu = Some(m.time);
            m.value
        })
        .unwrap_or(-1.);
    if index == 0 {
        let size = window.resolution.physical_size();
        assert_eq!(size, UVec2::new(1920, 1080));
        println!(
            "GLOBE_SCENE {name} {}x{} {:?} meshes={} instances={} standard_materials={} cpu_images={}",
            size.x,
            size.y,
            window.present_mode,
            meshes.len(),
            instances.iter().count(),
            standards.len(),
            images.len()
        );
    }
    let stats = stream.stats();
    println!(
        "GLOBE_SAMPLE {name} {index} {:.5} {cpu:.5} {gpu:.5} {} {} {} {edits}",
        time.delta_secs_f64() * 1000.,
        stats.active_chunks,
        stats.built_this_tick,
        stats.staged_this_tick
    );
}
#[derive(Resource, Default)]
pub struct Route {
    shots: Vec<Shot>,
    index: usize,
    frame: u32,
    settle: usize,
    ticks: usize,
    travel: bool,
}
#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    dir: DVec3,
    aim: DVec3,
    pitch: f64,
    warm: bool,
    stride: f64,
    lateral: Option<DVec3>,
    frames: u32,
}
impl Shot {
    fn new(name: &'static str, dir: DVec3, aim: DVec3, pitch: f64) -> Self {
        Self {
            name,
            dir,
            aim,
            pitch,
            warm: false,
            stride: 0.,
            lateral: None,
            frames: 1,
        }
    }
    fn warm(mut self) -> Self {
        self.warm = true;
        self
    }
    fn walk(mut self, count: u32, metres: f64) -> Self {
        self.frames = count;
        self.stride = metres;
        self
    }
}
fn route(proof: &GlobalProof) -> Vec<Shot> {
    let towards = tangent(proof.route_end, proof.home);
    let at = |s| step_dir(proof.home, towards, s);
    let bay = DVec3::new(1446.9017256407262, -10.703113103643707, -1380.8840731273206).normalize();
    let across = DVec3::new(0.5487893311669549, 0.6112294229935491, 0.5702884028842768);
    let deep = DVec3::new(1542.9490385231443, -279.4715503188915, -1241.6191172360504).normalize();
    let water = DVec3::new(
        -0.2352200173197276,
        0.8438649700136848,
        -0.48224833419713337,
    );
    let cove = step_dir(bay, across, -2.8);
    let shore = DVec3::new(0.5805498034682827, -0.5823018212362404, 0.5691102834055065);
    let lake = DVec3::new(0.493108996253969, -0.3047567440839762, -0.8148416071536462);
    let dry = DVec3::new(-0.6904232312289187, -0.688693909118206, 0.221396615427841);
    let shallows = DVec3::new(
        -0.29963781958763575,
        -0.006305538574890226,
        -0.9540321887945123,
    );
    let mut seam = Shot::new("seam", dry, shallows, -0.58).walk(33, 5. / 32.);
    seam.lateral = Some(DVec3::new(
        0.6584321824244216,
        -0.7250247855947856,
        -0.20200525097395036,
    ));
    vec![
        Shot::new("village", at(10.), proof.home, -0.07),
        Shot::new("crossing", at(10.), proof.home, -0.54),
        Shot::new("road", at(30.), proof.route_end, -0.07),
        Shot::new("path", at(30.), proof.route_end, -0.73),
        Shot::new("walk", at(30.), proof.route_end, -0.38).walk(32, 0.16),
        Shot::new("mid", at(175.), proof.home, -0.08),
        Shot::new("far", at(310.), proof.home, -0.08),
        Shot::new("reeds", cove, across, -0.36),
        Shot::new("amber", cove, across, -0.36).warm(),
        Shot::new("sand", step_dir(bay, across, -1.2), across, -0.85),
        Shot::new("cove", step_dir(deep, water, -3.1), water, -0.33),
        Shot::new("bed", step_dir(deep, water, -0.5), water, -0.84).warm(),
        // The reed belt itself is classified as Wetland. A stationary camera
        // may inspect it, while the walk uses a separate dry shore.
        Shot::new("wetland", shore, lake, -0.5),
        Shot::new("reedline", shore, lake, -0.19).warm(),
        Shot::new("pebbles", step_dir(dry, shallows, -1.2), shallows, -0.86),
        Shot::new("gold", dry, shallows, -0.58).warm(),
        seam,
        Shot::new(
            "wood",
            DVec3::new(0.4444153851225295, -0.6008656533963794, 0.6644211255182485),
            DVec3::new(
                -0.8790583751732708,
                -0.14970216927833874,
                0.4525987555783697,
            ),
            -0.29,
        ),
        Shot::new(
            "fern",
            DVec3::new(-0.3777907785868866, 0.6046627896143416, 0.7011825999484846),
            DVec3::new(0.9253722508754327, 0.22123534229832104, 0.3078004558604162),
            -0.24,
        )
        .warm(),
        Shot::new("return", at(30.), proof.route_end, -0.73),
    ]
}

fn pose(
    mut commands: Commands,
    mut r: ResMut<Route>,
    proof: Res<GlobalProof>,
    mut pilot: ResMut<Pilot>,
    world: Res<WorldView>,
    meter: Option<Res<Meter>>,
    hud: Query<&ChildOf, With<GlobalHud>>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform)>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    if r.shots.is_empty() {
        r.shots = route(&proof);
        if meter.is_some() {
            r.shots.retain(|s| matches!(s.name, "walk" | "seam"));
            for s in &mut r.shots {
                s.stride *= f64::from(s.frames - 1) / 119.;
                s.frames = 120;
            }
        } else {
            // Visit the other native building families on genuine occupied plots.
            // The first home village alone does not request these LOD0 pairs.
            let mut wanted = vec![
                "huette_weber",
                "huette_baecker",
                "huette_ausguck",
                "scheune",
            ];
            for village in world.layout.villages() {
                if wanted.is_empty() {
                    break;
                }
                let site = crate::preview_world_placements::place_village(
                    &world.layout,
                    &world.terrain,
                    village.id,
                )
                .expect("actual E246 village");
                for b in site.buildings {
                    if let Some(i) = wanted.iter().position(|name| b.model.ends_with(name)) {
                        let name = wanted.remove(i);
                        let dir = step_dir(b.direction, b.front_heading, 13.);
                        let camera = Shot::new(name, dir, b.direction, 0.02);
                        let end = r.shots.len() - 1;
                        r.shots.insert(end, camera);
                    }
                }
            }
            assert!(wanted.is_empty(), "Missing village witnesses: {wanted:?}");
        }
        for p in &hud {
            commands.entity(p.parent()).insert(Visibility::Hidden);
        }
    }
    if meter.is_none() && r.index == 0 && r.ticks == 1 {
        let b = world
            .support
            .buildings()
            .find(|b| !b.approach.is_empty())
            .unwrap();
        let a = b.approach.last().unwrap().bounds;
        let target = b.frame.to_body(DVec3::new((a[0] + a[1]) * 0.5, a[3], a[4]));
        let eye = target + b.frame.right * 1.6 - b.frame.back * 2.7;
        r.shots
            .insert(2, Shot::new("steps", eye.normalize(), target, -0.38));
    }
    let Some(s) = r.shots.get(r.index).copied() else {
        return;
    };
    if r.ticks == 0 {
        pilot.dir = s.dir;
        pilot.heading = tangent(s.aim, s.dir);
        pilot.pitch = s.pitch;
        sun.0.color = if s.warm {
            Color::srgb(1., 0.74, 0.51)
        } else {
            Color::WHITE
        };
        sun.1.rotation =
            Quat::from_euler(EulerRot::XYZ, if s.warm { -0.42 } else { -0.75 }, -0.55, 0.);
        ambient.brightness = if s.warm { 540. } else { 650. };
    } else if r.travel {
        let heading = s.lateral.unwrap_or(pilot.heading);
        assert!(
            try_move(&world, &mut pilot, heading, s.stride),
            "blocked {}",
            s.name
        );
        r.travel = false;
    }
}
fn capture(
    mut commands: Commands,
    mut r: ResMut<Route>,
    proof: Res<GlobalProof>,
    pilot: Res<Pilot>,
    stream: Res<GlobalStreamRender>,
    meter: Option<ResMut<Meter>>,
    mut exit: MessageWriter<AppExit>,
) {
    let out = proof.out.as_ref().unwrap();
    let stats = stream.stats();
    assert_eq!(stats.total_errors, 0, "{:?}", stats.last_error);
    r.ticks += 1;
    let Some(s) = r.shots.get(r.index).copied() else {
        if r.ticks >= 16 {
            // Save-to-disk observers run after GPU readback.
            for s in r.shots.iter().filter(|_| meter.is_none()) {
                for i in 0..s.frames {
                    assert!(
                        out.join(format!("{}-{i:03}.png", s.name)).is_file(),
                        "{} {i}",
                        s.name
                    );
                }
            }
            assert!(pilot.distance > 4. && stats.total_released_meshes > 0);
            println!(
                "GLOBAL_MATERIAL_DONE models={}",
                COUNT.load(Ordering::Relaxed)
            );
            exit.write(AppExit::Success);
        }
        return;
    };
    assert!(r.ticks < 750, "no convergence at {} {stats:?}", s.name);
    if !stream.observers_ready()
        || (r.frame == 0
            && (stats.active_chunks < 20
                || stats.staged_chunks != 0
                || stats.active_chunks != stats.desired_chunks
                || stats.pending_logical_loads > 0
                || stats.pending_logical_lod_changes > 0))
    {
        r.settle = 0;
        return;
    }
    r.settle += 1;
    if r.frame == 0
        && r.settle
            < if r.index == 0 || meter.is_some() {
                80
            } else {
                30
            }
    {
        return;
    }
    if let Some(mut meter) = meter {
        meter.frame = Some((s.name, r.frame));
    } else {
        let grid = stream.state().grid();
        let id = grid.cell_for(pilot.dir).unwrap();
        let reference = grid
            .cell_for(r.shots.iter().find(|v| v.name == "path").unwrap().dir)
            .unwrap();
        let lod = stream.active_request(reference).map(|p| p.spec.lod);
        println!(
            "GLOBE_SHOT {} {:03} cell={} active={} staged={} reference={} lod={lod:?} builds={} released={} rebases={} walk={:.3} dir={:?}",
            s.name,
            r.frame,
            id.0,
            stats.active_chunks,
            stats.staged_chunks,
            reference.0,
            stats.total_built,
            stats.total_released_meshes,
            stats.total_rebases,
            pilot.distance,
            pilot.dir
        );
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(
                out.join(format!("{}-{:03}.png", s.name, r.frame)),
            ));
    }
    r.frame += 1;
    if r.frame == s.frames {
        r.index += 1;
        r.frame = 0;
        r.ticks = 0;
        r.settle = 0;
    } else {
        r.travel = true;
    }
}
