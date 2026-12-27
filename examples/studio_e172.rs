//! Native E172 deterministic local renderer benchmark. No live-world inputs, saves or network.
#[path = "../src/studio/metrics/mod.rs"]
mod metrics;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    diagnostic::DiagnosticsStore,
    gltf::GltfAssetLabel,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::*;
use metrics::{
    MetricsFrame, MetricsGpuTimer, MetricsNetwork, MetricsPlugin, MetricsSettings, MetricsSnapshot,
    MetricsSystems, NetworkSample, NetworkSource, summarize,
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scene {
    Base,
    Forest,
    Machines,
}
impl Scene {
    fn label(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Forest => "forest",
            Self::Machines => "machines",
        }
    }
}
#[derive(Resource)]
struct Run {
    scene: Scene,
    visible: bool,
    cycle: bool,
    block: u32,
    out: PathBuf,
    total: u32,
    warm: u32,
    loaded: u32,
    expected: u32,
    tick: u32,
    rows: Vec<(u32, f64, MetricsSnapshot, Option<f64>)>,
    written: bool,
    quiet: u32,
    window: [u32; 2],
}
impl Run {
    fn destination(&self) -> PathBuf {
        if self.cycle {
            self.out.join(format!(
                "block-{:02}-{}",
                self.block + 1,
                if self.visible { "on" } else { "off" }
            ))
        } else {
            self.out.clone()
        }
    }
}
#[derive(Component)]
struct DemoCamera;
#[derive(Component)]
struct Worker {
    origin: Vec3,
    phase: f32,
}
fn main() -> AppExit {
    let mut a = std::env::args().skip(1);
    let scene = match a.next().as_deref() {
        Some("base") => Scene::Base,
        Some("forest") => Scene::Forest,
        Some("machines") => Scene::Machines,
        _ => panic!("scene must be base|forest|machines"),
    };
    let (visible, cycle) = match a.next().as_deref() {
        Some("on") => (true, false),
        Some("off") => (false, false),
        Some("cycle") => (false, true),
        _ => panic!("mode must be on|off|cycle"),
    };
    let out = PathBuf::from(a.next().expect("new output directory"));
    let size = a.next().unwrap_or("1280x720".to_owned());
    let (w, h) = size.split_once('x').unwrap();
    let window = [w.parse().unwrap(), h.parse().unwrap()];
    let frames = a
        .next()
        .map(|n| n.parse().expect("number of frames"))
        .unwrap_or(360_u32);
    assert!((120..=5000).contains(&frames));
    std::fs::create_dir(&out).expect("new destination only");
    let root = std::env::current_dir().unwrap().join("assets");
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.52, 0.72, 0.84)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.66, 0.79, 0.94),
            brightness: 600.,
            ..default()
        })
        .insert_resource(Run {
            scene,
            visible,
            cycle,
            block: 0,
            out,
            total: frames,
            warm: 120,
            loaded: 0,
            expected: 0,
            tick: 0,
            rows: Vec::new(),
            written: false,
            quiet: 0,
            window,
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: format!("Eisplanet · E172 / {}", scene.label()),
                        resolution: WindowResolution::new(window[0], window[1])
                            .with_scale_factor_override(1.),
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                })
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins((UiLunexPlugins, MetricsPlugin, MetricsGpuTimer))
        .insert_resource(MetricsSettings { visible, scale: 1. })
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (animate, record.after(MetricsSystems::Sample)).chain(),
        )
        .run()
}
fn model(
    commands: &mut Commands,
    server: &AssetServer,
    asset: &str,
    t: Transform,
    run: &mut Run,
    worker: Option<Worker>,
) {
    let mut ent = commands.spawn((
        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(asset.to_owned()))),
        t,
    ));
    if let Some(worker) = worker {
        ent.insert(worker);
    }
    ent.observe(|_: On<WorldInstanceReady>, mut r: ResMut<Run>| r.loaded += 1);
    run.expected += 1;
}
fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut r: ResMut<Run>,
) {
    commands.spawn((
        Camera3d::default(),
        DemoCamera,
        Transform::from_xyz(14., 9., 16.).looking_at(Vec3::new(0., 1.5, 0.), Vec3::Y),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 24_000.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(46., 60., -48.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let ground = mats.add(StandardMaterial {
        base_color: Color::srgb(0.70, 0.83, 0.88),
        base_color_texture: Some(assets.load("nature/textures/ice_color.ktx2")),
        perceptual_roughness: 0.72,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(360., 360.))),
        MeshMaterial3d(ground),
        Transform::from_xyz(0., -0.015, 0.),
    ));
    let pad = mats.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.18, 0.22),
        perceptual_roughness: 0.69,
        metallic: 0.4,
        ..default()
    });
    let rail = mats.add(StandardMaterial {
        base_color: Color::srgb(0.89, 0.52, 0.21),
        perceptual_roughness: 0.5,
        metallic: 0.25,
        ..default()
    });
    if r.scene == Scene::Base {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(19., 0.22, 15.))),
            MeshMaterial3d(pad.clone()),
            Transform::from_xyz(0., 0.10, 0.),
        ));
        for z in [-6.6, 6.6] {
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(17., 0.065, 0.16))),
                MeshMaterial3d(rail.clone()),
                Transform::from_xyz(0., 0.25, z),
            ));
        }
        let mut add = |p: &str, x, z| {
            model(
                &mut commands,
                &assets,
                p,
                Transform::from_xyz(x, 0.22, z),
                &mut r,
                None,
            )
        };
        add("models/supply/solarzelle.glb", -5., -4.);
        add("models/supply/solarzelle.glb", 3., -4.);
        add("models/supply/speicher.glb", 5., 1.5);
        add("models/transport/g_klasse.glb", -3., 2.);
        add("models/bots/grosser_roboter.glb", 2., 3.);
        add("models/supply/gasanschluss.glb", 6., -1.);
        for n in 0..7 {
            model(
                &mut commands,
                &assets,
                "nature/models/pine_b.glb",
                Transform::from_xyz((n as f32 - 3.) * 5., 0., -13.),
                &mut r,
                None,
            );
        }
    } else if r.scene == Scene::Forest {
        let mut seed = 172u64;
        let mut rand = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((seed >> 32) as u32) as f32 / u32::MAX as f32
        };
        for x in 0..20 {
            for z in 0..20 {
                let xpos = (x as f32 - 9.5) * 4.7 + (rand() - 0.5) * 2.1;
                let zpos = (z as f32 - 9.5) * 4.7 + (rand() - 0.5) * 2.1;
                let v = if rand() < 0.52 {
                    "nature/models/pine_a.glb"
                } else {
                    "nature/models/pine_b.glb"
                };
                model(
                    &mut commands,
                    &assets,
                    v,
                    Transform::from_xyz(xpos, 0., zpos)
                        .with_rotation(Quat::from_rotation_y(rand() * 6.28))
                        .with_scale(Vec3::splat(0.75 + rand() * 0.40)),
                    &mut r,
                    None,
                );
            }
        }
    } else {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(65., 0.22, 59.))),
            MeshMaterial3d(pad.clone()),
            Transform::from_xyz(0., 0.10, 0.),
        ));
        for z in 0..10 {
            for x in 0..11 {
                let origin = Vec3::new((x as f32 - 5.) * 5.4, 0.22, (z as f32 - 4.5) * 5.3);
                let moving = (z + x) % 3 != 0;
                let (name, worker) = if moving {
                    (
                        "models/bots/grosser_roboter.glb",
                        Some(Worker {
                            origin,
                            phase: (x * 3 + z) as f32 * 0.6,
                        }),
                    )
                } else {
                    ("models/supply/speicher.glb", None)
                };
                model(
                    &mut commands,
                    &assets,
                    name,
                    Transform::from_translation(origin),
                    &mut r,
                    worker,
                );
            }
        }
        for n in -5..=5 {
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.12, 0.065, 55.))),
                MeshMaterial3d(rail.clone()),
                Transform::from_xyz(n as f32 * 5.4 + 2.7, 0.25, 0.),
            ));
        }
    }
    info!(
        "E172_FIXTURE scene={} expected_imports={}",
        r.scene.label(),
        r.expected
    );
}
fn animate(
    mut r: ResMut<Run>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<MetricsSettings>,
    mut net: ResMut<MetricsNetwork>,
    mut cam: Query<&mut Transform, (With<DemoCamera>, Without<Worker>)>,
    mut workers: Query<(&Worker, &mut Transform), Without<DemoCamera>>,
) {
    if !r.cycle && keys.just_pressed(KeyCode::F3) {
        settings.visible = !settings.visible;
    }
    let now = time.elapsed_secs_f64();
    net.set(
        NetworkSample {
            rtt_ms: 32. + 6. * (r.tick as f64 * 0.031).sin(),
            tx_kib_s: Some(4.2),
            rx_kib_s: Some(9.8),
            measured_window_s: 1.,
            source: NetworkSource::Demonstration,
        },
        now,
    );
    if r.expected == 0 || r.loaded < r.expected || r.written {
        return;
    }
    r.tick += 1;
    let t = r.tick.saturating_sub(r.warm) as f32 / r.total as f32;
    if let Ok(mut c) = cam.single_mut() {
        *c = match r.scene {
            Scene::Base => {
                Transform::from_xyz(13., 8., 15.).looking_at(Vec3::new(0., 1., 0.), Vec3::Y)
            }
            Scene::Forest => Transform::from_xyz(-22. + 37. * t, 14., 28. - 48. * t)
                .looking_at(Vec3::new(-10. + 37. * t, 3., 17. - 48. * t), Vec3::Y),
            Scene::Machines => Transform::from_xyz(-22. + 32. * t, 18., 34.)
                .looking_at(Vec3::new(-12. + 16. * t, 1., -3.), Vec3::Y),
        }
    }
    for (w, mut pose) in &mut workers {
        let p = t * std::f32::consts::TAU + w.phase;
        pose.translation = w.origin + Vec3::new(p.sin() * 0.5, 0., p.cos() * 0.5);
        pose.rotation = Quat::from_rotation_y(p.sin() * 0.35);
    }
}
fn record(
    mut commands: Commands,
    mut r: ResMut<Run>,
    frame: Res<MetricsFrame>,
    time: Res<Time<Real>>,
    snap: Res<MetricsSnapshot>,
    store: Res<DiagnosticsStore>,
    mut last_gpu: Local<Option<std::time::Instant>>,
    mut settings: ResMut<MetricsSettings>,
    mut exit: MessageWriter<AppExit>,
) {
    if r.loaded < r.expected || r.expected == 0 {
        if time.elapsed_secs() > 60. {
            error!("E172 missing assets: {} of {}", r.loaded, r.expected);
            exit.write(AppExit::error());
        }
        return;
    }
    if r.written {
        r.quiet += 1;
        if r.quiet > 30 && r.destination().join("capture.png").exists() {
            if r.cycle && r.block < 3 {
                info!(
                    "E172_BLOCK_DONE scene={} block={} visible={}",
                    r.scene.label(),
                    r.block + 1,
                    r.visible
                );
                r.block += 1;
                r.visible = matches!(r.block, 1 | 2);
                settings.visible = r.visible;
                r.rows.clear();
                r.tick = 0;
                r.written = false;
                r.quiet = 0;
            } else {
                info!(
                    "E172_DONE fixture={} loaded={} blocks={}",
                    r.scene.label(),
                    r.loaded,
                    r.block + 1
                );
                exit.write(AppExit::Success);
            }
        } else if r.quiet > 500 {
            exit.write(AppExit::error());
        }
        return;
    }
    // Distinct asynchronous native WGPU observations, not duplicated four-Hz display samples.
    // The block warm-up discards old queued timestamps before collecting its fixed camera path.
    let gpu = store
        .iter()
        .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
        .and_then(|d| d.measurement())
        .and_then(|m| {
            if *last_gpu == Some(m.time) {
                return None;
            }
            *last_gpu = Some(m.time);
            (m.value.is_finite() && m.value > 0. && m.time.elapsed().as_secs_f64() < 2.)
                .then_some(m.value)
        });
    if r.tick <= r.warm {
        return;
    }
    // Same camera trajectory by measured frame index. True wall-frame time from Time<Real>.
    if let Some(v) = frame.frame_ms {
        let tick = r.tick;
        r.rows.push((tick, v, (*snap).clone(), gpu));
    }
    if r.rows.len() < r.total as usize {
        return;
    }
    let destination = r.destination();
    if r.cycle {
        std::fs::create_dir(&destination).expect("new block folder");
    }
    let mut f = BufWriter::new(File::create_new(destination.join("frames.csv")).unwrap());
    writeln!(f,"tick,frame_ms,rolling_fps,p50_ms,p95_ms,p99_ms,cpu_system_pct,cpu_process_pct,ram_process_gib,ram_system_pct,gpu_render_ms,gpu_age_s,metrics_refresh_s,gpu_fresh_graph_ms,network_kind").unwrap();
    let p = |v: Option<f64>| v.map(|x| format!("{x:0.4}")).unwrap_or_default();
    for (t, dt, s, gpu) in &r.rows {
        writeln!(
            f,
            "{t},{dt:0.5},{},{},{},{},{},{},{},{},{},{},{},{},DEMONSTRATION",
            p(s.frame.map(|v| v.fps)),
            p(s.frame.map(|v| v.p50_ms)),
            p(s.frame.map(|v| v.p95_ms)),
            p(s.frame.map(|v| v.p99_ms)),
            p(s.cpu_system_percent),
            p(s.cpu_process_percent),
            p(s.ram_process_gib),
            p(s.ram_system_percent),
            p(s.gpu_render_ms),
            p(s.gpu_age_s),
            s.refreshed_at_s,
            p(*gpu)
        )
        .unwrap();
    }
    let v: Vec<_> = r.rows.iter().map(|x| x.1).collect();
    let q = summarize(&v).unwrap();
    let mut summary = File::create_new(destination.join("summary.txt")).unwrap();
    writeln!(summary,"scene={} visible={} imported={} resolution={}x{} seed=172 warmup={} samples={} cycle={} block={} vsync=off mean_ms={:0.4} p50_ms={:0.4} p95_ms={:0.4} p99_ms={:0.4}",r.scene.label(),r.visible,r.loaded,r.window[0],r.window[1],r.warm,q.frames,r.cycle,r.block+1,q.mean_ms,q.p50_ms,q.p95_ms,q.p99_ms).unwrap();
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(destination.join("capture.png")));
    r.written = true;
}
