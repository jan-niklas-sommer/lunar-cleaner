//! E180 native, standalone acoustic audition. Own scene/camera and native Bevy
//! sinks only here. Reuses the game's PCM decoder, warning and Firing Order
//! operating-point WAVs. Do not register this fixture in the game.
#[path = "../src/studio/ambience/mod.rs"]
mod ambience;
#[path = "../src/audio/pcm.rs"]
mod pcm;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
use ambience::{audition::*, *};
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    audio::{
        AddAudioSource, AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings,
        SpatialAudioSink, SpatialListener, SpatialScale, Volume,
    },
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::*;
use pcm::PcmClip;
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const SHOTS: [(&str, f64); 8] = [
    ("ice", 3.3),
    ("hangar", 8.0),
    ("hangar_engine", 11.0),
    ("forest", 16.65),
    ("forest_engine", 20.0),
    ("storm", 25.6),
    ("storm_engine", 28.6),
    ("sheltered_storm", 34.0),
];
#[derive(Component)]
struct EarCamera;
#[derive(Component)]
struct Readout;
#[derive(Component)]
struct LoopIndex(usize);
#[derive(Component)]
struct Sun;
#[derive(Resource)]
struct Session {
    output: PathBuf,
    capture_gate: bool,
    start: Option<f64>,
    start_epoch_ms: u128,
    planner: AmbiencePlanner,
    warning: Handle<PcmClip>,
    calls: [Handle<PcmClip>; 3],
    ready_assets: usize,
    expected_assets: usize,
    warm_frames: u32,
    next_shot: usize,
    warning_index: usize,
    call_index: usize,
    last_trace: f64,
    trace: BufWriter<File>,
    events: BufWriter<File>,
    started_wait: Option<f64>,
    source_errors: u32,
}
fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}
fn header() -> String {
    "t,shelter,forest,storm,warning,ice,hangar,forest_gain,storm_gain,engine_out,engine_in,camera_x,camera_y,camera_z,ice_phase,hangar_phase,forest_phase,storm_phase,cursor_ice,cursor_hangar,cursor_forest,cursor_storm,cursor_engine_out,cursor_engine_in\n".to_string()
}
fn row(t: f64, r: Route, c: [AmbienceCue; 4], cursors: [f64; 6]) -> String {
    format!(
        "{t:.6},{:.6},{:.6},{:.6},{},{:.7},{:.7},{:.7},{:.7},{:.7},{:.7},{:.4},{:.4},{:.4},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6}\n",
        r.input.shelter,
        r.input.released_forest,
        r.input.storm,
        u8::from(r.input.warning_active),
        c[0].gain,
        c[1].gain,
        c[2].gain,
        c[3].gain,
        r.engine_out,
        r.engine_in,
        r.position[0],
        r.position[1],
        r.position[2],
        c[0].resume_frame,
        c[1].resume_frame,
        c[2].resume_frame,
        c[3].resume_frame,
        cursors[0],
        cursors[1],
        cursors[2],
        cursors[3],
        cursors[4],
        cursors[5]
    )
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--trace") {
        let path = Path::new(args.get(1).expect("trace output"));
        assert!(!path.exists(), "fresh trace");
        let mut f = BufWriter::new(File::create(path).unwrap());
        write!(f, "{}", header()).unwrap();
        let mut planner = AmbiencePlanner::default();
        for n in 0..=3700 {
            let t = n as f64 / 100.0;
            let r = at(t);
            let cues = planner.update(r.input, if n == 0 { 0.0 } else { 0.01 });
            write!(f, "{}", row(t, r, cues, [t; 6])).unwrap();
        }
        f.flush().unwrap();
        return AppExit::Success;
    }
    let Some(o) = args.first() else {
        eprintln!("Usage: studio_e180 <fresh-output-dir> [--capture] or --trace <fresh.csv>");
        return AppExit::error();
    };
    let output = PathBuf::from(o);
    if output.exists() {
        eprintln!("Evidence folder must be fresh");
        return AppExit::error();
    }
    fs::create_dir_all(&output).unwrap();
    let mut trace = BufWriter::new(File::create(output.join("native-route.csv")).unwrap());
    write!(trace, "{}", header()).unwrap();
    let mut events = BufWriter::new(File::create(output.join("events.csv")).unwrap());
    writeln!(events, "kind,index,route_s,unix_ms,asset").unwrap();
    let root = std::env::current_dir().unwrap().join("assets");
    // All candidate audio paths must already be readable in this versioned tree.
    for a in LAYERS
        .map(|x| x.def().asset)
        .into_iter()
        .chain([ENGINE_OUT, ENGINE_IN, WARNING_PATH])
        .chain(CALL_PATHS)
    {
        let p = root.join(a);
        if PcmClip::from_wav(&fs::read(&p).expect("Missing PCM")).is_err() {
            eprintln!("Unusable audio {}", p.display());
            return AppExit::error();
        }
    }
    App::new()
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.65, 0.78, 0.95),
            brightness: 420.0,
            ..default()
        })
        .insert_resource(Session {
            output,
            capture_gate: args.iter().any(|a| a == "--capture"),
            start: None,
            start_epoch_ms: 0,
            planner: AmbiencePlanner::default(),
            warning: Handle::default(),
            calls: std::array::from_fn(|_| Handle::default()),
            expected_assets: 0,
            ready_assets: 0,
            warm_frames: 0,
            next_shot: 0,
            warning_index: 0,
            call_index: 0,
            last_trace: -1.0,
            trace,
            events,
            started_wait: None,
            source_errors: 0,
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet / E180 Akustikatelier".into(),
                        resolution: WindowResolution::new(1280, 720)
                            .with_scale_factor_override(1.0),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((UiLunexPlugins, StudioSkyPlugin))
        .add_audio_source::<PcmClip>()
        .insert_resource(SkyPresentation {
            enabled: true,
            input: SkyInput {
                sun_elevation_deg: 27.0,
                sun_azimuth_deg: 135.0,
                day_phase: 0.43,
                clarity: 0.8,
                aurora_intensity: 0.0,
                ..default()
            },
            ..default()
        })
        .add_systems(Startup, setup)
        .add_systems(Update, advance)
        .run()
}
fn clip(assets: &mut Assets<PcmClip>, path: &str) -> Handle<PcmClip> {
    let bytes = fs::read(Path::new("assets").join(path)).unwrap();
    assets.add(PcmClip::from_wav(&bytes).unwrap())
}
fn asset(c: &mut Commands, s: &AssetServer, session: &mut Session, path: &str, t: Transform) {
    session.expected_assets += 1;
    c.spawn((
        WorldAssetRoot(s.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned()))),
        t,
    ))
    .observe(|_: On<WorldInstanceReady>, mut session: ResMut<Session>| {
        session.ready_assets += 1;
    });
}
fn slab(
    c: &mut Commands,
    mesh: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    at: Vec3,
    size: Vec3,
) {
    c.spawn((
        Mesh3d(mesh.add(Cuboid::new(size.x, size.y, size.z))),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(at),
    ));
}
fn material(
    m: &mut Assets<StandardMaterial>,
    color: Color,
    metallic: f32,
    rough: f32,
) -> Handle<StandardMaterial> {
    m.add(StandardMaterial {
        base_color: color,
        metallic,
        perceptual_roughness: rough,
        ..default()
    })
}
fn setup(
    mut c: Commands,
    server: Res<AssetServer>,
    mut session: ResMut<Session>,
    mut pcm: ResMut<Assets<PcmClip>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let path = at(0.0);
    c.spawn((
        Camera3d::default(),
        Hdr,
        Tonemapping::AgX,
        EarCamera,
        SpatialListener::new(0.3),
        RenderLayers::default().with(sky::SKY_LAYER),
        Transform::from_xyz(path.position[0] as f32, 1.7, path.position[2] as f32)
            .looking_to(Vec3::new(0.0, -0.03, -1.0), Vec3::Y),
    ));
    c.spawn((
        DirectionalLight {
            illuminance: 22_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Sun,
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.72, -0.54, 0.0)),
    ));
    // This is a clearly named acoustic fixture, not a second homebase model.
    // Authentic project GLBs directly referenced; geometry solely represents boundaries.
    let ice = material(&mut mats, Color::srgb(0.60, 0.78, 0.87), 0.05, 0.37);
    let thaw = material(&mut mats, Color::srgb(0.26, 0.39, 0.23), 0.0, 0.94);
    let steel = material(&mut mats, Color::srgb(0.24, 0.31, 0.34), 0.55, 0.56);
    let panel = material(&mut mats, Color::srgb(0.68, 0.73, 0.72), 0.22, 0.72);
    let amber = material(&mut mats, Color::srgb(0.97, 0.49, 0.10), 0.18, 0.47);
    let lamp = mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.88, 0.62),
        emissive: LinearRgba::new(9.0, 5.1, 2.1, 1.0),
        ..default()
    });
    // Contiguous, non-overlapping terrain pads; no coplanar faces at seams.
    slab(
        &mut c,
        &mut meshes,
        &ice,
        Vec3::new(1.0, -0.15, -7.0),
        Vec3::new(38.0, 0.3, 55.0),
    );
    slab(
        &mut c,
        &mut meshes,
        &thaw,
        Vec3::new(40.0, -0.15, -7.0),
        Vec3::new(40.0, 0.3, 55.0),
    );
    slab(
        &mut c,
        &mut meshes,
        &ice,
        Vec3::new(86.0, -0.15, -7.0),
        Vec3::new(52.0, 0.3, 55.0),
    );
    // Open front acoustic enclosure with framing, insulated panels, roof, actual lamp sources.
    slab(
        &mut c,
        &mut meshes,
        &steel,
        Vec3::new(0.0, 0.055, -4.0),
        Vec3::new(10.0, 0.11, 8.0),
    );
    slab(
        &mut c,
        &mut meshes,
        &panel,
        Vec3::new(0.0, 1.90, -8.12),
        Vec3::new(10.0, 3.8, 0.24),
    );
    for x in [-5.12, 5.12] {
        slab(
            &mut c,
            &mut meshes,
            &panel,
            Vec3::new(x, 1.90, -4.0),
            Vec3::new(0.24, 3.8, 8.0),
        );
        slab(
            &mut c,
            &mut meshes,
            &steel,
            Vec3::new(x.signum() * 4.86, 1.9, -0.05),
            Vec3::new(0.3, 3.8, 0.35),
        );
        for z in [-6.4, -3.5, -1.0] {
            slab(
                &mut c,
                &mut meshes,
                &steel,
                Vec3::new(x.signum() * 4.89, 1.9, z),
                Vec3::new(0.18, 3.8, 0.20),
            );
        }
    }
    slab(
        &mut c,
        &mut meshes,
        &steel,
        Vec3::new(0.0, 3.95, -4.06),
        Vec3::new(10.56, 0.30, 8.36),
    );
    slab(
        &mut c,
        &mut meshes,
        &amber,
        Vec3::new(0.0, 3.60, 0.09),
        Vec3::new(9.4, 0.20, 0.12),
    );
    for x in [-2.4, 2.4] {
        slab(
            &mut c,
            &mut meshes,
            &lamp,
            Vec3::new(x, 3.755, -4.1),
            Vec3::new(0.13, 0.06, 5.4),
        );
        c.spawn((
            PointLight {
                intensity: 420_000.0,
                range: 12.0,
                color: Color::srgb(1.0, 0.87, 0.68),
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_xyz(x, 3.58, -4.1),
        ));
    }
    // Original nature assets and vehicle models, not illustrative stock stand-ins.
    for (i, (x, z)) in [
        (-9.0, -7.0),
        (-13.0, -13.0),
        (7.5, -8.0),
        (30.0, -15.0),
        (32.0, -5.0),
        (36.0, -10.0),
        (46.0, -5.0),
        (49.0, -12.0),
        (50.0, -18.0),
        (42.0, -16.0),
        (34.0, -20.0),
        (80.0, -12.0),
        (88.0, -4.0),
        (72.0, -9.0),
    ]
    .into_iter()
    .enumerate()
    {
        let forest = (30.0..55.0).contains(&x);
        let asset_path = if forest {
            if i % 2 == 0 {
                "nature/models/pine_a.glb"
            } else {
                "nature/models/pine_b.glb"
            }
        } else {
            "nature/models/stone_a.glb"
        };
        asset(
            &mut c,
            &server,
            &mut session,
            asset_path,
            Transform::from_xyz(x, 0.0, z).with_scale(Vec3::splat(if forest { 1.0 } else { 2.8 })),
        );
    }
    for i in 0..13 {
        let x = 28.0 + (i % 7) as f32 * 3.35;
        let z = -3.0 - (i / 7) as f32 * 3.8;
        asset(
            &mut c,
            &server,
            &mut session,
            "nature/models/bush_a.glb",
            Transform::from_xyz(x, 0.0, z),
        );
    }
    for pos in [
        Vec3::new(-1.6, 0.11, -5.2),
        Vec3::new(40.0, 0.0, -5.0),
        Vec3::new(80.0, 0.0, -5.0),
    ] {
        asset(
            &mut c,
            &server,
            &mut session,
            "models/transport/g_klasse.glb",
            Transform::from_translation(pos),
        );
    }
    for (i, path) in LAYERS
        .map(|l| l.def().asset)
        .into_iter()
        .chain([ENGINE_OUT, ENGINE_IN])
        .enumerate()
    {
        let spatial = i == 1 || i == 2;
        let settings = PlaybackSettings::LOOP
            .paused()
            .with_volume(Volume::Linear(0.0))
            .with_spatial(spatial)
            .with_spatial_scale(SpatialScale::new(0.08));
        let p = match i {
            1 => Vec3::new(1.5, 2.4, -4.0),
            2 => Vec3::new(35.0, 2.0, -3.0),
            _ => Vec3::ZERO,
        };
        c.spawn((
            LoopIndex(i),
            AudioPlayer(clip(&mut pcm, path)),
            settings,
            Transform::from_translation(p),
        ));
    }
    session.warning = clip(&mut pcm, WARNING_PATH);
    session.calls = CALL_PATHS.map(|p| clip(&mut pcm, p));
    let bold = server.load("fonts/FiraSans-Bold.ttf");
    let mono = server.load("fonts/FiraMono-Medium.ttf");
    c.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(24.),
            top: px(20.),
            padding: UiRect::all(px(15.)),
            row_gap: px(8.),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(Color::srgba(0.035, 0.083, 0.11, 0.93)),
        Pickable::IGNORE,
    ))
    .with_children(|c| {
        c.spawn((
            Text::new("EISPLANET  /  AKUSTIKATELIER  E180"),
            TextFont::from_font_size(18.).with_font(bold),
            TextColor(Color::srgb(0.51, 0.86, 0.99)),
            Pickable::IGNORE,
        ));
        c.spawn((
            Readout,
            Text::new("Loading audio and world ..."),
            TextFont::from_font_size(14.).with_font(mono),
            TextColor(Color::WHITE),
            Pickable::IGNORE,
        ));
    });
}
fn advance(
    mut c: Commands,
    time: Res<Time<Real>>,
    mut session: ResMut<Session>,
    mut loops: Query<(
        &LoopIndex,
        Option<&mut AudioSink>,
        Option<&mut SpatialAudioSink>,
    )>,
    mut cam: Query<&mut Transform, (With<EarCamera>, Without<Sun>)>,
    mut sun: Query<&mut DirectionalLight, With<Sun>>,
    mut sky: ResMut<SkyPresentation>,
    mut readout: Query<&mut Text, With<Readout>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs_f64();
    let live = loops
        .iter()
        .filter(|(_, a, b)| a.is_some() || b.is_some())
        .count();
    if session.start.is_none() {
        let since = *session.started_wait.get_or_insert(now);
        if live == 6 && session.ready_assets == session.expected_assets {
            session.warm_frames += 1;
        }
        if now - since > 32.0 {
            eprintln!(
                "Audio/world not ready: sinks {live}, scenes {}/{}",
                session.ready_assets, session.expected_assets
            );
            exit.write(AppExit::error());
            return;
        }
        if session.warm_frames < 8 {
            return;
        }
        if session.capture_gate && !session.output.join("audio.ready").exists() {
            if !session.output.join("fixture.ready").exists() {
                fs::write(
                    session.output.join("fixture.ready"),
                    format!("sinks={live}\nscenes={}\n", session.ready_assets),
                )
                .unwrap()
            }
            return;
        }
        for (_, a, b) in &mut loops {
            if let Some(a) = a {
                a.play()
            }
            if let Some(b) = b {
                b.play()
            }
        }
        session.start = Some(now);
        session.start_epoch_ms = epoch_ms();
        let e = session.start_epoch_ms;
        writeln!(session.events, "start,0,0,{e},six native loops").unwrap();
        session.events.flush().unwrap();
        println!(
            "E180_START unix_ms={e} sinks={live} scenes={}",
            session.ready_assets
        );
    }
    let t = now - session.start.unwrap();
    let r = at(t);
    let dt = time.delta_secs();
    let cue = session.planner.update(r.input, dt);
    let mut cursors = [-1.0; 6];
    for (idx, a, b) in &mut loops {
        let i = idx.0;
        let gain = if i < 4 {
            cue[i].gain * AMBIENCE_BUS_BUDGET
        } else if i == 4 {
            r.engine_out * MACHINE_BUS_BUDGET
        } else {
            r.engine_in * MACHINE_BUS_BUDGET
        };
        if let Some(mut a) = a {
            a.set_volume(Volume::Linear(gain));
            cursors[i] = a.position().as_secs_f64();
        }
        if let Some(mut b) = b {
            b.set_volume(Volume::Linear(gain));
            cursors[i] = b.position().as_secs_f64();
        }
    }
    if live != 6 {
        session.source_errors += 1;
    }
    if let Ok(mut camera) = cam.single_mut() {
        camera.translation = Vec3::new(
            r.position[0] as f32,
            r.position[1] as f32,
            r.position[2] as f32,
        );
    }
    sky.input.clarity = 0.82 - 0.64 * r.input.storm;
    sky.input.motion_phase = (t / 180.) as f32;
    if let Ok(mut light) = sun.single_mut() {
        light.illuminance = 22_000.0 - 16_000.0 * r.input.storm;
    }
    if session.warning_index < WARNINGS.len() && t >= WARNINGS[session.warning_index] {
        let i = session.warning_index;
        let gain = 0.93 * UI_BUS_BUDGET;
        c.spawn((
            AudioPlayer(session.warning.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),
        ));
        writeln!(
            session.events,
            "warning,{i},{t:.6},{},{}",
            epoch_ms(),
            WARNING_PATH
        )
        .unwrap();
        session.warning_index += 1;
    }
    if session.call_index < CALLS.len() && t >= CALLS[session.call_index].0 {
        let i = session.call_index;
        let (_, variant, pos) = CALLS[i];
        // Preserve the established E110 call and its modest local bus gain.
        c.spawn((
            AudioPlayer(session.calls[variant].clone()),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(0.38 * AMBIENCE_BUS_BUDGET))
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(0.08)),
            Transform::from_xyz(pos[0] as f32, pos[1] as f32, pos[2] as f32),
        ));
        writeln!(
            session.events,
            "forest_call,{i},{t:.6},{},{}",
            epoch_ms(),
            CALL_PATHS[variant]
        )
        .unwrap();
        session.call_index += 1;
    }
    if t - session.last_trace >= 0.045 {
        write!(session.trace, "{}", row(t, r, cue, cursors)).unwrap();
        session.last_trace = t;
    }
    if let Ok(mut text) = readout.single_mut() {
        *text = Text::new(format!(
            "{}\n{t:04.1}s / 37s | native sinks {live}/6\nICE {:>3.0}%   SHELTER {:>3.0}%   FOREST {:>3.0}%   STORM {:>3.0}%\nENGINE {:>3.0}%     {}",
            r.label,
            cue[0].gain * 100.0,
            cue[1].gain * 100.0,
            cue[2].gain * 100.0,
            cue[3].gain * 100.0,
            (r.engine_in + r.engine_out) * 100.0,
            if r.input.warning_active {
                "WARNING / UI PRIORITY"
            } else {
                "AMBIENCE"
            }
        ));
    }
    if session.next_shot < SHOTS.len() && t >= SHOTS[session.next_shot].1 {
        let (name, _) = SHOTS[session.next_shot];
        c.spawn(Screenshot::primary_window())
            .observe(save_to_disk(session.output.join(format!("{name}.png"))));
        session.next_shot += 1;
    }
    if t >= DURATION_S {
        session.trace.flush().unwrap();
        session.events.flush().unwrap();
        fs::write(session.output.join("audio.stop"), "route complete\n").unwrap();
        fs::write(session.output.join("done.txt"),format!("sinks={live}\nscene={}/{}\nwarning={}\nforest_calls={}\nshots={}\nsource_errors={}\n",session.ready_assets,session.expected_assets,session.warning_index,session.call_index,session.next_shot,session.source_errors)).unwrap();
        println!("E180_DONE time={t:.3} errors={}", session.source_errors);
        exit.write(if session.source_errors == 0 {
            AppExit::Success
        } else {
            AppExit::error()
        });
    }
}
