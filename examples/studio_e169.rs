//! E169 native preview: exact same camera and real repository nature assets
//! on a spherical fixture, sampled days at equator / exact pole and a seam pan.
//! Usage: cargo run --example studio_e169 -- <new absolute proof dir>
#[path = "../src/studio/sky/mod.rs"]
mod sky;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{
        Hdr, PerspectiveProjection, Projection, RenderTarget,
        visibility::{RenderLayers, ViewVisibility},
    },
    color::ColorToComponents,
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    light::{CascadeShadowConfigBuilder, Skybox},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{
            Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
            TextureViewDimension,
        },
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin};
use std::{path::PathBuf, time::Duration};
const RADIUS: f32 = 160.;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const ASSET_COUNT: usize = 17;
const DAY_STEPS: u32 = 48;
#[derive(Clone, Debug)]
struct Shot {
    name: String,
    latitude: f32,
    day: f32,
    motion: f32,
    azimuth: f32,
    enabled: bool,
    reduced: bool,
    light_adapter: bool,
    bench: bool,
}
fn shot(name: impl Into<String>, lat: f32, day: f32) -> Shot {
    Shot {
        name: name.into(),
        latitude: lat,
        day,
        motion: day,
        azimuth: 0.,
        enabled: true,
        reduced: false,
        light_adapter: true,
        bench: false,
    }
}
fn plan() -> Vec<Shot> {
    let mut list = vec![Shot {
        enabled: false,
        light_adapter: false,
        ..shot("off-before", 0., 0.5)
    }];
    for lat in [0., 90.] {
        let site = if lat == 0. { "eq" } else { "pole" };
        for n in 0..=DAY_STEPS {
            let d = n as f32 / DAY_STEPS as f32;
            list.push(shot(format!("{site}-{n:02}"), lat, d));
        }
    }
    // Real camera rotation around identical pole position, crossing azimuth seam.
    for n in 0..=24 {
        let d = n as f32 / 24.;
        list.push(Shot {
            azimuth: d * 360.,
            reduced: true,
            ..shot(format!("pan-{n:02}"), 90., 0.5)
        });
    }
    list.push(Shot {
        reduced: true,
        motion: 0.1,
        ..shot("reduced-a", 90., 0.5)
    });
    list.push(Shot {
        reduced: true,
        motion: 0.9,
        ..shot("reduced-b", 90., 0.5)
    });
    list.push(Shot {
        enabled: false,
        light_adapter: false,
        ..shot("off-after", 0., 0.5)
    });
    list.push(Shot {
        enabled: false,
        light_adapter: false,
        bench: true,
        ..shot("perf-off", 0., 0.5)
    });
    list.push(Shot {
        enabled: true,
        light_adapter: false,
        bench: true,
        ..shot("perf-on", 0., 0.5)
    });
    list.push(Shot {
        enabled: false,
        light_adapter: false,
        bench: true,
        ..shot("perf-off-replay", 0., 0.5)
    });
    list
}
#[derive(Resource)]
struct Fixture {
    out: PathBuf,
    plan: Vec<Shot>,
    index: usize,
    ticks: u32,
    total_ticks: u32,
    ready: usize,
    configured: bool,
    configured_since: f64,
    rejected_captures: u32,
    accepted_captures: u32,
    target: Option<Handle<Image>>,
    prior_skybox: Option<Handle<Image>>,
    pending: Option<PathBuf>,
    stats: Vec<f64>,
    marks: String,
}
#[derive(Component)]
struct LandscapeRoot;
#[derive(Component)]
struct ProofCamera;
#[derive(Component)]
struct ProofSun;

fn main() -> AppExit {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: studio_e169 <new absolute proof dir>");
        return AppExit::error();
    };
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!("Proof directory must be new, absolute, parent present: {out:?}");
        return AppExit::error();
    }
    let root = std::env::current_dir().unwrap().join("assets");
    if !root.join("studio/e169/sky.wesl").is_file() {
        return AppExit::error();
    }
    App::new()
        .insert_resource(Fixture {
            out,
            plan: plan(),
            index: 0,
            ticks: 0,
            total_ticks: 0,
            ready: 0,
            configured: false,
            configured_since: 0.,
            rejected_captures: 0,
            accepted_captures: 0,
            target: None,
            prior_skybox: None,
            pending: None,
            stats: Vec::new(),
            marks: String::from(
                "name,lat,day,motion,reduced,enabled,elev,az,light_adapter,sun_lux,ambient\n",
            ),
        })
        .insert_resource(ClearColor(Color::srgb(0.063, 0.098, 0.169)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb_u8(0x90, 0xa9, 0xd0),
            brightness: 145.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins((
            ScheduleRunnerPlugin::run_loop(Duration::from_millis(2)),
            StudioSkyPlugin,
        ))
        .add_systems(Startup, setup)
        .add_systems(Update, review)
        .run()
}

/// Real sphere height of a local tangent chart. Terrain patch is the fixture
/// only; not a new game terrain implementation.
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
    // Existing skybox sentinel (the fixture's original navy baseline). The
    // E169 pass must cover it only when active and must never mutate it.
    let mut baseline_sky = Image::new(
        Extent3d {
            width: 1,
            height: 6,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![16, 25, 43, 255].repeat(6),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    baseline_sky.reinterpret_stacked_2d_as_array(6).unwrap();
    baseline_sky.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    let prior = images.add(baseline_sky);
    f.prior_skybox = Some(prior.clone());
    commands.spawn((
        ProofCamera,
        Skybox {
            image: Some(prior),
            brightness: 1000.,
            ..default()
        },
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
/// Only this sample owns ephemeris math. E126 provides all these values in
/// production. Exact pole uses explicit up/east (no global-up fallback).
fn input(shot: &Shot) -> SkyInput {
    let lat = shot.latitude.to_radians();
    let h = (shot.day - 0.5) * std::f32::consts::TAU;
    let dec = if shot.latitude == 0. {
        15f32.to_radians()
    } else {
        -17f32.to_radians()
    };
    let (sl, cl) = lat.sin_cos();
    let (sd, cd) = dec.sin_cos();
    let up = Vec3::new(0., sl, cl);
    let yy = sl * sd + cl * cd * h.cos();
    let xx = -cd * h.sin();
    let zz = cl * sd - sl * cd * h.cos();
    SkyInput {
        radial_up: up,
        east_hint: Vec3::X,
        latitude_deg: shot.latitude,
        sun_elevation_deg: yy.clamp(-1., 1.).asin().to_degrees(),
        sun_azimuth_deg: xx.atan2(zz).to_degrees(),
        day_phase: shot.day,
        motion_phase: shot.motion,
        intensity: 1.,
        clarity: 1.,
        aurora_intensity: 1.,
    }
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
fn baseline_sun(f: sky::RadialFrame) -> Vec3 {
    (f.up * 0.57 - f.east * 0.68 + f.north * 0.45).normalize()
}
fn review(
    mut commands: Commands,
    mut f: ResMut<Fixture>,
    server: Res<AssetServer>,
    assets: Query<&WorldAssetRoot>,
    visible_meshes: Query<&ViewVisibility, With<Mesh3d>>,
    mut presentation: ResMut<SkyPresentation>,
    mut root: Single<
        &mut Transform,
        (With<LandscapeRoot>, Without<ProofCamera>, Without<ProofSun>),
    >,
    mut camera: Single<
        &mut Transform,
        (With<ProofCamera>, Without<LandscapeRoot>, Without<ProofSun>),
    >,
    mut sun: Single<
        (&mut DirectionalLight, &mut Transform),
        (With<ProofSun>, Without<ProofCamera>, Without<LandscapeRoot>),
    >,
    existing_skybox: Single<&Skybox, With<ProofCamera>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    f.total_ticks += 1;
    if time.elapsed_secs_f64() > 120. {
        error!("E169 timeout; ready={}/{}", f.ready, ASSET_COUNT);
        exit.write(AppExit::error());
        return;
    }
    if f.ready != ASSET_COUNT
        || assets.iter().count() < ASSET_COUNT
        || assets
            .iter()
            .any(|a| !server.is_loaded_with_dependencies(a.0.id()))
        || !visible_meshes.iter().any(|v| v.get())
    {
        return;
    }
    if f.index >= f.plan.len() {
        std::fs::write(f.out.join("samples.csv"), &f.marks).unwrap();
        std::fs::write(f.out.join("ready.json"), format!("{{\"model_instances\":{},\"accepted_captures\":{},\"rejected_early_captures\":{},\"early_minimum_wait_s\":2.0}}\n", f.ready,f.accepted_captures,f.rejected_captures)).unwrap();
        assert_eq!(f.accepted_captures, 127);
        info!(
            "E169 complete {} cases; asset readiness {}/{}",
            f.plan.len(),
            f.ready,
            ASSET_COUNT
        );
        exit.write(AppExit::Success);
        return;
    }
    let s = f.plan[f.index].clone();
    if !f.configured {
        let i = input(&s);
        let frame = i.frame().unwrap();
        let (ct, rt) = camera_and_root(frame, s.azimuth);
        **camera = ct;
        **root = rt;
        presentation.enabled = s.enabled;
        presentation.input = i;
        presentation.reduced_motion = s.reduced;
        // Example adapter only, never the reusable sky plugin. Start/end OFF
        // explicitly use same baseline and verify its fields later unchanged.
        let mut light = baseline_sun(frame);
        let (key, fill) = (7500., 145.);
        sun.0.color = Color::srgb_u8(0xd6, 0xe6, 0xff);
        sun.0.illuminance = key;
        ambient.color = Color::srgb_u8(0x90, 0xa9, 0xd0);
        ambient.brightness = fill;
        if s.light_adapter && s.enabled {
            let sample = i.lights().unwrap();
            light = sample.direction_to_sun;
            sun.0.color = Color::LinearRgba(sample.sun_color);
            sun.0.illuminance = key * sample.sun_multiplier;
            ambient.color = Color::LinearRgba(sample.ambient_color);
            ambient.brightness = fill * sample.ambient_multiplier;
        }
        let light_up = if light.dot(frame.up).abs() > 0.999 {
            frame.north
        } else {
            frame.up
        };
        *sun.1 = Transform::from_translation(light * 10.).looking_to(-light, light_up);
        f.marks.push_str(&format!(
            "{},{},{},{},{},{},{:.6},{:.6},{},{:.6},{:.6}\n",
            s.name,
            s.latitude,
            s.day,
            s.motion,
            s.reduced,
            s.enabled,
            i.sun_elevation_deg,
            i.sun_azimuth_deg,
            s.light_adapter,
            sun.0.illuminance,
            ambient.brightness
        ));
        f.configured = true;
        f.configured_since = time.elapsed_secs_f64();
        f.ticks = 0;
        f.stats.clear();
        return;
    }
    f.ticks += 1;
    assert_eq!(
        existing_skybox.image.as_ref().map(Handle::id),
        f.prior_skybox.as_ref().map(Handle::id)
    );
    assert_eq!(existing_skybox.brightness.to_bits(), 1000f32.to_bits());
    if !s.light_adapter {
        assert_eq!(sun.0.illuminance.to_bits(), 7500f32.to_bits());
        assert_eq!(ambient.brightness.to_bits(), 145f32.to_bits());
        assert_eq!(sun.0.color, Color::srgb_u8(0xd6, 0xe6, 0xff));
        assert_eq!(ambient.color, Color::srgb_u8(0x90, 0xa9, 0xd0));
    }
    if s.bench {
        if f.ticks > 90 && f.ticks <= 210 {
            f.stats.push(time.delta_secs_f64() * 1000.);
        }
        if f.ticks >= 210 {
            f.stats.sort_by(|a, b| a.total_cmp(b));
            let p50 = f.stats[f.stats.len() / 2];
            let p95 = f.stats[f.stats.len() * 95 / 100];
            std::fs::write(f.out.join(format!("{}.json",s.name)),format!("{{\"samples\":{},\"p50_ms\":{:.6},\"p95_ms\":{:.6},\"scope\":\"headless real frame intervals incl render/CPU; no capture or GPU-only claim\"}}\n",f.stats.len(),p50,p95)).unwrap();
            f.index += 1;
            f.configured = false;
        }
        return;
    }
    // A fast headless loop can advance 120 ticks before the first actual
    // render pipeline is ready. Require real warm-up on first OFF and first
    // ON, then verify every actual screenshot before storing it.
    let early = f.index <= 1;
    let wait = if early { 2.0 } else { 0.045 };
    if f.ticks < 5 || time.elapsed_secs_f64() - f.configured_since < wait {
        return;
    }
    if let Some(path) = &f.pending {
        if path.metadata().is_ok_and(|m| m.len() > 1024) {
            f.pending = None;
            f.index += 1;
            f.configured = false;
        }
        return;
    }
    let path = f.out.join(format!("{}.png", s.name));
    let enabled = s.enabled;
    let mut save = save_to_disk(path.clone());
    commands
        .spawn(Screenshot::image(f.target.as_ref().unwrap().clone()))
        .observe(
            move |event: On<ScreenshotCaptured>,
                  mut review: ResMut<Fixture>,
                  clock: Res<Time<Real>>| {
                if captured_scene(&event.image, enabled) {
                    save(event);
                    review.accepted_captures += 1;
                } else {
                    warn!(
                        "E169 rejected not-ready screenshot; retrying same phase, no proof saved"
                    );
                    review.rejected_captures += 1;
                    review.pending = None;
                    review.ticks = 0;
                    review.configured_since = clock.elapsed_secs_f64();
                }
            },
        );
    f.pending = Some(path);
}

// A loaded WorldAssetRoot or CPU visibility alone does not guarantee a
// submitted draw. Reject real blank/partial images, not merely delayed files.
// This known 1280x720 fixture uses broad samples across terrain, and for ON
// phases across the actual sky gradient. No synthetic image is substituted.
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
