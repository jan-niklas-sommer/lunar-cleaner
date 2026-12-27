//! Native art-only comparative fixture: unchanged game starfield, E169 and painted cloud relief.
//! No window, no change to the actual game's pipeline or ownership of weather and lighting.
#[allow(dead_code)]
#[path = "../src/noise.rs"]
mod noise;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/starfield.rs"]
mod starfield;
// Two colors of the game palette required by the unmodified starfield plugin.
// Standalone fixture doesn't pull gameplay/authority just to use those constants.
mod palette {
    use bevy::prelude::*;
    pub const SPACE: Color = Color::srgb_u8(0x10, 0x19, 0x2b);
    pub const ACCENT_TEAL: Color = Color::srgb_u8(0x5f, 0xe3, 0xc8);
}
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{
        Hdr, PerspectiveProjection, Projection, RenderTarget,
        visibility::{NoFrustumCulling, RenderLayers, ViewVisibility},
    },
    color::ColorToComponents,
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::DiagnosticsStore,
    ecs::system::NonSendMarker,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver, Skybox},
    material::OpaqueRendererMethod,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{
            DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, resolve_encoder,
        },
        render_resource::{
            AsBindGroup, CommandEncoderDescriptor, TextureFormat, TextureUsages, WgpuFeatures,
        },
        renderer::{
            PendingCommandBuffers, RenderAdapterInfo, RenderDevice, RenderGraph, RenderGraphSystems,
        },
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    shader::ShaderRef,
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const RADIUS: f32 = 160.;
const SHADER: &str = "studio/skybox-probe/painted.wesl";
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Painted {
    #[uniform(0)]
    east: Vec4,
    #[uniform(0)]
    up: Vec4,
    #[uniform(0)]
    north: Vec4,
    #[uniform(0)]
    sun: Vec4,
    #[uniform(0)]
    art: Vec4,
    #[uniform(0)]
    time: Vec4,
    #[texture(1)]
    #[sampler(2)]
    relief: Handle<Image>,
}
impl Material for Painted {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn opaque_render_method(&self) -> OpaqueRendererMethod {
        OpaqueRendererMethod::Forward
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}
#[derive(Clone, Copy)]
struct Take {
    name: &'static str,
    style: u8,
    roll: f32,
    phase: f32,
    az: f32,
    bench: bool,
}
fn take(name: &'static str, style: u8, az: f32) -> Take {
    Take {
        name,
        style,
        roll: 0.,
        phase: 0.19,
        az,
        bench: false,
    }
}
fn plan() -> Vec<Take> {
    vec![
        take("00-game-starfield", 0, 0.),
        take("01-studio-e169", 1, 0.),
        take("02-packed-ice-day", 2, 0.),
        take("03-apricot-hour", 3, 0.),
        take("04-snow-bearing", 4, 0.),
        take("05-polar-veil", 5, 0.),
        take("06-wrap-minus", 2, -179.8),
        take("07-wrap-plus", 2, 180.2),
        Take {
            phase: 0.,
            ..take("08-cycle-zero", 2, 0.)
        },
        Take {
            phase: 1.,
            ..take("09-cycle-one", 2, 0.)
        },
        take("10-pan-minus", 2, -181.0),
        take("11-pan-cross", 2, -180.0),
        take("12-pan-plus", 2, -179.0),
        Take {
            phase: 0.501,
            ..take("13-drift-a", 2, 0.)
        },
        Take {
            phase: 0.502,
            ..take("14-drift-b", 2, 0.)
        },
        Take {
            bench: true,
            ..take("bench-e169-a", 1, 0.)
        },
        Take {
            bench: true,
            ..take("bench-painted-a", 2, 0.)
        },
        Take {
            bench: true,
            ..take("bench-painted-b", 2, 0.)
        },
        Take {
            bench: true,
            ..take("bench-e169-b", 1, 0.)
        },
    ]
}
#[derive(Resource, Default)]
struct Fixture {
    out: PathBuf,
    list: Vec<Take>,
    idx: usize,
    ticks: u32,
    ready: usize,
    target: Option<Handle<Image>>,
    pending: Option<PathBuf>,
    since: f64,
    configured: bool,
    accepted: u32,
    retry: u32,
    frames: Vec<f64>,
    gpu: Vec<f64>,
    last_gpu: Option<Instant>,
    csv: String,
}
#[derive(Component)]
struct LandscapeRoot;
#[derive(Component)]
struct ProofCamera;
#[derive(Component)]
struct ProofSun;
#[derive(Component)]
struct Brush;

#[derive(Resource, Default)]
struct BracketThread(Option<std::thread::ThreadId>);
fn capable(d: &RenderDevice) -> bool {
    d.features()
        .contains(WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS)
}
fn bracket_start(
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
            "Sky probe_GPU_CAPS {:?} {:?} timestamps={}",
            adapter.backend,
            adapter.name,
            capable(&device)
        );
        *reported = true;
    }
    if !capable(&device) {
        return;
    }
    thread.0 = Some(std::thread::current().id());
    let mut enc = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Sky probe scene GPU begin"),
    });
    recorder.begin_time_span(&mut enc, "sky_probe_scene".into());
    pending.push_encoder(enc, "Sky probe GPU begin");
}
fn bracket_end(
    _main: NonSendMarker,
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut thread: ResMut<BracketThread>,
) {
    let Some(caller) = thread.0.take() else {
        return;
    };
    assert_eq!(caller, std::thread::current().id());
    let mut enc = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Sky probe scene GPU end"),
    });
    recorder.end_time_span(&mut enc);
    pending.push_encoder(enc, "Sky probe GPU end");
}

fn main() -> AppExit {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Supply a new absolute evidence directory");
        return AppExit::error();
    };
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!("Need new absolute directory; parent must exist: {out:?}");
        return AppExit::error();
    }
    let mut app = App::new();
    app.insert_resource(Fixture{out,list:plan(),csv:"test,count_frames,frame_p50_ms,frame_p95_ms,count_gpu,gpu_scene_p50_ms,gpu_scene_p95_ms\n".into(),..default()})
 .insert_resource(GlobalAmbientLight{brightness:224.,..default()})
 .add_plugins(DefaultPlugins.set(AssetPlugin{file_path:std::env::current_dir().unwrap().join("assets").to_string_lossy().into_owned(),..default()}).set(WindowPlugin{primary_window:None,exit_condition:ExitCondition::DontExit,..default()}).disable::<WinitPlugin>().disable::<bevy::audio::AudioPlugin>())
 .add_plugins((ScheduleRunnerPlugin::run_loop(Duration::from_millis(2)),starfield::StarfieldPlugin,StudioSkyPlugin,MaterialPlugin::<Painted>::default(),RenderDiagnosticsPlugin))
 .add_systems(Startup,(setup,spawn_paint)).add_systems(Update,review);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.init_resource::<BracketThread>().add_systems(
            RenderGraph,
            (
                bracket_start.in_set(RenderGraphSystems::Begin),
                bracket_end
                    .after(RenderGraphSystems::Render)
                    .before(resolve_encoder)
                    .before(RenderGraphSystems::Submit),
            ),
        );
    }
    app.run()
}
fn spawn_paint(
    mut cmd: Commands,
    srv: Res<AssetServer>,
    mut mesh: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<Painted>>,
) {
    let relief = srv
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::ClampToEdge,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load("studio/skybox-probe/cloud-relief.png");
    let mat = mats.add(Painted {
        east: Vec3::X.extend(0.),
        up: Vec3::Y.extend(0.),
        north: Vec3::NEG_Z.extend(0.),
        sun: Vec4::Y,
        art: Vec4::ZERO,
        time: Vec4::ZERO,
        relief,
    });
    let mut tri = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    tri.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-1., -1., 0.], [3., -1., 0.], [-1., 3., 0.]],
    );
    cmd.spawn((
        Name::new("Studio only: sculpted cloud relief"),
        Brush,
        Mesh3d(mesh.add(tri)),
        MeshMaterial3d(mat),
        Transform::IDENTITY,
        Visibility::Hidden,
        RenderLayers::layer(sky::SKY_LAYER),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

// Shared geometry and identical proof-camera framing from the E169 showcase (standalone fixtures, not a second production world).
fn surface_y(x: f32, z: f32) -> f32 {
    (RADIUS * RADIUS - x * x - z * z).max(0.).sqrt() - RADIUS
}
fn terrain_patch() -> Mesh {
    // Raised sculpted thawed island on local spherical shell. Ice edge fades
    // smoothly into surrounding globe in vertex color; no coplanar overlays.
    const N: usize = 90;
    const EXT: f32 = 28.;
    let mut pos = Vec::new();
    let mut norms = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let ice = Color::srgb_u8(0x91, 0xc0, 0xd7).to_linear().to_f32_array();
    let grass = Color::srgb_u8(0x61, 0xaf, 0x8c).to_linear().to_f32_array();
    let earth = Color::srgb_u8(0xb9, 0xa0, 0x76).to_linear().to_f32_array();
    for j in 0..=N {
        for i in 0..=N {
            let x = (i as f32 / N as f32 * 2. - 1.) * EXT;
            let z = (j as f32 / N as f32 * 2. - 1.) * EXT;
            let r = (x * x + z * z).sqrt();
            let lift = 0.11 + 0.07 * (1. - (r / EXT).min(1.)); // preserve positive separation
            let y = surface_y(x, z) + lift;
            pos.push([x, y, z]);
            norms.push(Vec3::new(x, y + RADIUS, z).normalize().to_array());
            let thaw = ((x * 0.15 + 1.4).sin() * 0.16
                + (z * 0.21 + 0.2).cos() * 0.18
                + (1. - ((x + 4.).powi(2) * 0.004 + (z + 2.).powi(2) * 0.003)).max(0.))
            .clamp(0., 1.);
            let t = ((thaw - 0.18) / 0.42).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let rim = ((thaw - 0.12) / 0.10).clamp(0., 1.) * (1. - t);
            let edge = ((EXT - r) / 5.).clamp(0., 1.);
            let mut c = [1.; 4];
            for k in 0..3 {
                c[k] = ice[k] + edge * (t * (grass[k] - ice[k]) + rim * (earth[k] - ice[k]) * 0.55);
            }
            colors.push(c);
        }
    }
    let stride = N + 1;
    for j in 0..N {
        for i in 0..N {
            let a = (j * stride + i) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, norms);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
fn add_model(
    commands: &mut Commands,
    server: &AssetServer,
    root: Entity,
    name: &str,
    x: f32,
    z: f32,
    scale: f32,
    yaw: f32,
) {
    let h = server.load(GltfAssetLabel::Scene(0).from_asset(name.to_string()));
    let floor = surface_y(x, z) + 0.155;
    let e = commands
        .spawn((
            WorldAssetRoot(h),
            Transform::from_xyz(x, floor, z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(scale)),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready += 1)
        .id();
    commands.entity(root).add_child(e);
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut f: ResMut<Fixture>,
) {
    let root = commands
        .spawn((
            LandscapeRoot,
            Transform::from_xyz(0., RADIUS, 0.),
            Visibility::Visible,
        ))
        .id();
    // Real globe and material colors, not a projected flat background.
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(RADIUS).mesh().uv(192, 96))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb_u8(0x91, 0xc0, 0xd7),
            perceptual_roughness: 0.85,
            ..default()
        })),
    ));
    let patch = commands
        .spawn((
            Mesh3d(meshes.add(terrain_patch())),
            MeshMaterial3d(mats.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.85,
                ..default()
            })),
            Transform::IDENTITY,
        ))
        .id();
    commands.entity(root).add_child(patch);
    let plantings = [
        ("pine_b", -7., -4., 0.95, 0.2),
        ("pine_a", -10., -9., 1.1, 1.3),
        ("pine_a", -5., -12., 0.9, 2.1),
        ("pine_b", 8., -6., 0.88, -1.2),
        ("pine_a", 12., -10., 1.07, 0.5),
        ("pine_a", 3., -17., 0.72, 1.8),
        ("pine_b", -12., -18., 0.9, -1.0),
        ("pine_a", 15., -19., 0.9, 0.9),
        ("stone_cluster", -3.7, 1.2, 0.83, 0.6),
        ("stone_a", 5., -1., 1.4, 1.2),
        ("bush_flowering", -5., 2.2, 1.1, 0.8),
        ("bush_a", 6., -1.6, 0.95, 0.4),
        ("grass_a", -2.4, 2.5, 1.1, 0.1),
        ("grass_a", 1.3, 1.8, 0.9, 1.3),
        ("plant_flowering", 2.5, -2.8, 1.25, 0.45),
        ("bush_a", -7., -7., 0.9, 1.5),
    ];
    for (name, x, z, scale, yaw) in plantings {
        add_model(
            &mut commands,
            &server,
            root,
            &format!("nature/models/{name}.glb"),
            x,
            z,
            scale,
            yaw,
        );
    }
    add_model(
        &mut commands,
        &server,
        root,
        "models/transport/g_klasse.glb",
        1.0,
        -1.7,
        0.85,
        0.85,
    );
    let mut img = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(img);
    f.target = Some(target.clone());
    // Actual production StarfieldPlugin attaches its original cubemap to this camera.
    commands.spawn((
        ProofCamera,
        Camera3d::default(),
        Hdr,
        Tonemapping::AgX,
        RenderTarget::Image(target.into()),
        Projection::Perspective(PerspectiveProjection {
            fov: 66f32.to_radians(),
            near: 0.08,
            far: 3000.,
            ..default()
        }),
        RenderLayers::default().with(sky::SKY_LAYER),
        Transform::from_xyz(0., RADIUS + 4., 11.),
    ));
    commands.spawn((
        ProofSun,
        DirectionalLight {
            color: Color::srgb_u8(0xd6, 0xe6, 0xff),
            illuminance: 7500.,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 8.,
            maximum_distance: 80.,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_xyz(-4., 6., 5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn camera_and_root(f: sky::RadialFrame, movement: f32) -> (Transform, Transform) {
    let rotation = Quat::from_mat3(&Mat3::from_cols(f.east, f.up, -f.north));
    let root = Transform::from_translation(f.up * RADIUS).with_rotation(rotation);
    // Same local camera position at both sites and throughout both days.
    let at = root.translation + rotation * Vec3::new(0., surface_y(0., 11.) + 4.25, 11.);
    let direction = Quat::from_rotation_y(-0.15 + movement.to_radians()) * Vec3::new(0., 0.15, -1.);
    let camera = Transform::from_translation(at).looking_to(rotation * direction, f.up);
    (camera, root)
}

fn percentiles(mut v: Vec<f64>) -> (f64, f64) {
    if v.is_empty() {
        return (0., 0.);
    }
    v.sort_by(|a, b| a.total_cmp(b));
    (v[v.len() / 2], v[v.len() * 95 / 100])
}

#[allow(clippy::too_many_arguments)]
fn review(
    mut cmd: Commands,
    mut f: ResMut<Fixture>,
    server: Res<AssetServer>,
    meshes: Query<&ViewVisibility, With<Mesh3d>>,
    mut pres: ResMut<SkyPresentation>,
    mut painted: ResMut<Assets<Painted>>,
    mut brush: Single<(&MeshMaterial3d<Painted>, &mut Visibility), With<Brush>>,
    mut camera: Single<
        (&mut Transform, &Skybox),
        (With<ProofCamera>, Without<LandscapeRoot>, Without<ProofSun>),
    >,
    mut root: Single<
        &mut Transform,
        (With<LandscapeRoot>, Without<ProofCamera>, Without<ProofSun>),
    >,
    mut direct: Single<
        (&mut DirectionalLight, &mut Transform),
        (With<ProofSun>, Without<LandscapeRoot>, Without<ProofCamera>),
    >,
    mut ambient: ResMut<GlobalAmbientLight>,
    time: Res<Time<Real>>,
    diag: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs_f64();
    if now > 190. {
        error!(
            "timeout ready={} idx={} rejected={}",
            f.ready, f.idx, f.retry
        );
        exit.write(AppExit::error());
        return;
    }
    if f.ready != 17 || camera.1.image.is_none() || !meshes.iter().any(|v| v.get()) {
        return;
    }
    if f.idx == f.list.len() {
        std::fs::write(f.out.join("timings.csv"), &f.csv).unwrap();
        std::fs::write(
            f.out.join("capture.txt"),
            format!(
                "1280x720; 17 real repository GLB instances; accepted {}, early rejects {}.\n",
                f.accepted, f.retry
            ),
        )
        .unwrap();
        exit.write(AppExit::Success);
        return;
    }
    let s = f.list[f.idx];
    if !f.configured {
        let (elev, az, cloud, night, clarity, key, fill, key_col, amb_col) = match s.style {
            3 => (
                6.,
                -17.,
                0.05,
                0.,
                0.97,
                7500.,
                2400.,
                [255, 173, 116],
                [207, 183, 211],
            ),
            4 => (
                22.,
                -28.,
                0.91,
                0.,
                0.52,
                1700.,
                3000.,
                [223, 234, 244],
                [190, 215, 233],
            ),
            5 => (
                -20.,
                -22.,
                0.,
                1.,
                0.99,
                750.,
                780.,
                [139, 179, 217],
                [145, 181, 208],
            ),
            _ => (
                47.,
                -38.,
                0.05,
                0.,
                0.98,
                10500.,
                3200.,
                [255, 232, 191],
                [196, 222, 239],
            ),
        };
        let i = SkyInput {
            latitude_deg: 68.,
            sun_elevation_deg: elev,
            sun_azimuth_deg: az,
            day_phase: if s.style == 5 {
                0.02
            } else if s.style == 3 {
                0.76
            } else {
                0.53
            },
            motion_phase: s.phase,
            clarity,
            radial_up: Vec3::Y,
            east_hint: Vec3::X,
            ..default()
        };
        let fr = i.frame().unwrap();
        let lights = i.lights().unwrap();
        let key_dir = lights.direction_to_sun;
        let (ct, rt) = camera_and_root(fr, s.az);
        *camera.0 = ct;
        **root = rt;
        pres.enabled = s.style == 1;
        pres.input = i;
        pres.reduced_motion = false;
        let mut mat = painted.get_mut(&brush.0.0).unwrap();
        if !server.is_loaded_with_dependencies(mat.relief.id()) {
            return;
        }
        mat.east = fr.east.extend(0.);
        mat.up = fr.up.extend(0.);
        mat.north = fr.north.extend(0.);
        mat.sun = key_dir.extend(elev);
        mat.art = Vec4::new(cloud, night, i.latitude_deg, i.intensity);
        let phase = i.motion_phase.rem_euclid(1.) * std::f32::consts::TAU;
        mat.time = Vec4::new(phase.sin(), phase.cos(), s.roll, 0.);
        *brush.1 = if s.style >= 2 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        direct.0.illuminance = key;
        direct.0.color = Color::srgb_u8(key_col[0], key_col[1], key_col[2]);
        // Night uses a cool, low fill key instead of trying to light terrain from below the horizon.
        let to_light = if s.style == 5 {
            (fr.east * 0.49 + fr.up * 0.40 + fr.north * 0.73).normalize()
        } else {
            key_dir
        };
        *direct.1 = Transform::from_translation(to_light * 12.).looking_to(-to_light, fr.up);
        ambient.color = Color::srgb_u8(amb_col[0], amb_col[1], amb_col[2]);
        ambient.brightness = fill;
        f.ticks = 0;
        f.frames.clear();
        f.gpu.clear();
        f.last_gpu = None;
        f.since = now;
        f.configured = true;
        return;
    }
    f.ticks += 1;
    if s.bench {
        if f.ticks > 90 && f.ticks <= 310 {
            f.frames.push(time.delta_secs_f64() * 1000.);
            if let Some(m) = diag
                .iter()
                .find(|d| d.path().as_str() == "render/sky_probe_scene/elapsed_gpu")
                .and_then(|d| d.measurement())
            {
                if Some(m.time) != f.last_gpu && m.value.is_finite() && m.value > 0. {
                    f.last_gpu = Some(m.time);
                    f.gpu.push(m.value);
                }
            }
        }
        if f.ticks >= 310 {
            let a = percentiles(f.frames.clone());
            let b = percentiles(f.gpu.clone());
            let row = format!(
                "{},{},{:.4},{:.4},{},{:.4},{:.4}\n",
                s.name,
                f.frames.len(),
                a.0,
                a.1,
                f.gpu.len(),
                b.0,
                b.1
            );
            f.csv.push_str(&row);
            f.idx += 1;
            f.configured = false;
        }
        return;
    }
    if f.ticks < 10 || now - f.since < if f.idx < 3 { 2.1 } else { 0.15 } {
        return;
    }
    if let Some(path) = &f.pending {
        if path.metadata().is_ok_and(|m| m.len() > 4096) {
            f.pending = None;
            f.idx += 1;
            f.configured = false;
        }
        return;
    }
    let path = f.out.join(format!("{}.png", s.name));
    let mut save = save_to_disk(path.clone());
    cmd.spawn(Screenshot::image(f.target.as_ref().unwrap().clone()))
        .observe(
            move |event: On<ScreenshotCaptured>, mut f: ResMut<Fixture>, t: Res<Time<Real>>| {
                if captured_scene(&event.image, s.style != 0) {
                    save(event);
                    f.accepted += 1;
                } else {
                    f.retry += 1;
                    f.pending = None;
                    f.ticks = 0;
                    f.since = t.elapsed_secs_f64();
                    warn!("Rejected blank or unready sky shot {}", s.name);
                }
            },
        );
    f.pending = Some(path);
}

fn captured_scene(image: &Image, enabled: bool) -> bool {
    let size = image.texture_descriptor.size;
    if size.width != WIDTH || size.height != HEIGHT {
        return false;
    }
    let Some(data) = image.data.as_ref() else {
        return false;
    };
    if data.len() != (WIDTH * HEIGHT * 4) as usize {
        return false;
    }
    let range = |x0: u32, x1: u32, xstep: usize, y0: u32, y1: u32, ystep: usize| {
        let mut min = [255u8; 3];
        let mut max = [0u8; 3];
        for y in (y0..y1).step_by(ystep) {
            for x in (x0..x1).step_by(xstep) {
                let at = ((y * WIDTH + x) * 4) as usize;
                for k in 0..3 {
                    min[k] = min[k].min(data[at + k]);
                    max[k] = max[k].max(data[at + k]);
                }
            }
        }
        (0..3).map(|k| max[k] - min[k]).max().unwrap_or(0)
    };
    range(80, 1200, 29, 575, 710, 11) >= 15
        && (!enabled || range(40, WIDTH - 40, 47, 15, 280, 13) >= 12)
}
