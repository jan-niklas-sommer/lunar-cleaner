//! E176 real native proof: land the existing Cessna through an externally
//! scripted storm, compare actual ground/volumetric fog and accessibility.
//! No gameplay simulation. Usage: studio_e176 <new absolute proof dir>.
#[path = "../src/studio/nature/mod.rs"]
mod nature;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/studio/weather_fx/mod.rs"]
mod weather_fx;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{
        Hdr, PerspectiveProjection, Projection, RenderTarget,
        visibility::{RenderLayers, ViewVisibility},
    },
    color::ColorToComponents,
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::{DiagnosticsStore, FrameCount},
    ecs::system::NonSendMarker,
    gltf::GltfAssetLabel,
    light::{CascadeShadowConfigBuilder, VolumetricFog, VolumetricLight},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{
            DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, resolve_encoder,
        },
        render_resource::{CommandEncoderDescriptor, TextureFormat, TextureUsages, WgpuFeatures},
        renderer::{
            PendingCommandBuffers, RenderAdapterInfo, RenderDevice, RenderGraph, RenderGraphSystems,
        },
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use nature::NatureLibrary;
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use weather_fx::{
    ShelterBox, StudioWeatherPlugin, WeatherFxStats, WeatherGeometry, WeatherInput,
    WeatherPresentation, WeatherQuality,
};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const R: f32 = 320.;
const FLIGHT_STEPS: u32 = 72;
const GPU_SAMPLES: usize = 90;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    Flight,
    Shelter,
    Interior,
}
#[derive(Clone, Debug)]
struct Shot {
    name: String,
    flight: f32,
    time: f64,
    quality: WeatherQuality,
    enabled: bool,
    exterior: bool,
    precipitation: bool,
    reduced_motion: bool,
    reduce_flash: bool,
    flash: f32,
    fog: f32,
    snow: f32,
    rain: f32,
    storm: f32,
    pose: Pose,
    bench: bool,
}
fn shot(name: impl Into<String>) -> Shot {
    Shot {
        name: name.into(),
        flight: 0.86,
        time: 4.2,
        quality: WeatherQuality::VolumeHigh,
        enabled: true,
        exterior: true,
        precipitation: true,
        reduced_motion: false,
        reduce_flash: false,
        flash: 0.,
        fog: 0.87,
        snow: 0.70,
        rain: 0.50,
        storm: 0.90,
        pose: Pose::Flight,
        bench: false,
    }
}
fn plan() -> Vec<Shot> {
    let mut list = vec![
        Shot {
            enabled: false,
            ..shot("off-before")
        },
        Shot {
            quality: WeatherQuality::GroundLow,
            precipitation: false,
            ..shot("ground-only")
        },
        Shot {
            precipitation: false,
            ..shot("volume-only")
        },
        Shot {
            quality: WeatherQuality::GroundLow,
            ..shot("low-mixed")
        },
        shot("high-mixed"),
        Shot {
            fog: 0.48,
            snow: 1.,
            rain: 0.,
            ..shot("snow-only")
        },
        Shot {
            fog: 0.48,
            snow: 0.,
            rain: 1.,
            ..shot("ice-rain-only")
        },
        shot("flash-none"),
        Shot {
            flash: 1.,
            ..shot("flash-visible")
        },
        Shot {
            flash: 1.,
            reduce_flash: true,
            ..shot("flash-reduced")
        },
        Shot {
            time: 2.,
            reduced_motion: true,
            ..shot("still-a")
        },
        Shot {
            time: 8.,
            reduced_motion: true,
            ..shot("still-b")
        },
        Shot {
            pose: Pose::Shelter,
            ..shot("outside-shelter")
        },
        Shot {
            pose: Pose::Interior,
            exterior: false,
            enabled: false,
            flash: 1.,
            ..shot("inside-off")
        },
        Shot {
            pose: Pose::Interior,
            exterior: false,
            flash: 1.,
            ..shot("inside-on")
        },
    ];
    for n in 0..=FLIGHT_STEPS {
        let t = n as f32 / FLIGHT_STEPS as f32;
        // External sample trajectory, with continuously supplied storm front
        // and a single slow optical thunder envelope, not game weather logic.
        let storm = sm(0.06, 0.67, t);
        let flash = 0.8 * ((1. - ((t - 0.64) / 0.07).abs()).max(0.)).powi(2);
        list.push(Shot {
            flight: t,
            time: 16. + t as f64 * 9.,
            fog: 0.14 + 0.74 * storm,
            storm: 0.1 + 0.82 * storm,
            snow: 0.10 + 0.65 * storm,
            rain: 0.04 + 0.46 * storm,
            flash,
            ..shot(format!("flight-{n:03}"))
        });
    }
    list.push(Shot {
        enabled: false,
        flash: 1.,
        ..shot("off-after")
    });
    list.push(Shot {
        enabled: false,
        bench: true,
        ..shot("perf-off")
    });
    list.push(Shot {
        quality: WeatherQuality::GroundLow,
        bench: true,
        ..shot("perf-low")
    });
    list.push(Shot {
        bench: true,
        ..shot("perf-high")
    });
    list.push(Shot {
        quality: WeatherQuality::GroundLow,
        bench: true,
        ..shot("perf-low-replay")
    });
    list.push(Shot {
        bench: true,
        ..shot("perf-high-replay")
    });
    list
}
fn sm(a: f32, b: f32, x: f32) -> f32 {
    let v = ((x - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}
fn floor_at(x: f32, z: f32) -> f32 {
    WeatherGeometry::default().surface_y(x, z) + 0.12
}
fn ground_world(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, R + floor_at(x, z), z)
}
fn up_at(x: f32, z: f32) -> Vec3 {
    ground_world(x, z).normalize()
}
fn flight_transform(t: f32) -> (Transform, f32, f32) {
    let z = 43. - 79. * t;
    let above = 16. * (1. - sm(0., 0.78, t));
    let pitch = -0.095 * sm(0.02, 0.18, t) * (1. - sm(0.55, 0.76, t));
    let p = ground_world(0., z) + up_at(0., z) * above;
    let q = Quat::from_rotation_arc(Vec3::Y, up_at(0., z)) * Quat::from_rotation_x(pitch);
    (Transform::from_translation(p).with_rotation(q), above, z)
}
fn camera_for(shot: &Shot, plane: Transform) -> Transform {
    match shot.pose {
        Pose::Flight => {
            let p = plane.translation + Vec3::new(-7.5, 4.0, 12.4);
            Transform::from_translation(p).looking_at(
                plane.translation + Vec3::new(0., 1.0, -5.5),
                up_at(0., plane.translation.z),
            )
        }
        Pose::Shelter => {
            let p = ground_world(3.2, -28.) + Vec3::Y * 2.7;
            Transform::from_translation(p)
                .looking_at(ground_world(14., -23.) + Vec3::Y * 2.0, Vec3::Y)
        }
        Pose::Interior => {
            let p = ground_world(14., -23.) + Vec3::Y * 1.65;
            Transform::from_translation(p)
                .looking_at(ground_world(0., -27.) + Vec3::Y * 1.6, Vec3::Y)
        }
    }
}
#[derive(Resource)]
struct Fixture {
    out: PathBuf,
    list: Vec<Shot>,
    index: usize,
    ticks: u32,
    configured: bool,
    configured_since: f64,
    expected_models: usize,
    ready: usize,
    target: Option<Handle<Image>>,
    pending: Option<PathBuf>,
    accepted: u32,
    rejected: u32,
    marks: String,
    gpu: Vec<f64>,
    cpu: Vec<f64>,
    last_gpu: Option<Instant>,
    last_fog_gpu: Option<Instant>,
    fog_gpu: Vec<f64>,
}
#[derive(Component)]
struct ProofCam;
#[derive(Component)]
struct Airframe;
#[derive(Component)]
struct ProofKey;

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
            "E176_GPU_CAPS {:?} {:?} timestamps={}",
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
        label: Some("E176 scene GPU begin"),
    });
    recorder.begin_time_span(&mut enc, "e176_scene_total".into());
    pending.push_encoder(enc, "E176 GPU begin");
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
        label: Some("E176 scene GPU end"),
    });
    recorder.end_time_span(&mut enc);
    pending.push_encoder(enc, "E176 GPU end");
}
fn main() -> AppExit {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: studio_e176 <new absolute proof dir>");
        return AppExit::error();
    };
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!("Need new absolute proof directory with existing parent");
        return AppExit::error();
    }
    let root = std::env::current_dir().unwrap().join("assets");
    if !root.join("studio/e176/precip.wesl").is_file() {
        return AppExit::error();
    }
    let mut app = App::new();
    app.insert_resource(Fixture{out,list:plan(),index:0,ticks:0,configured:false,configured_since:0.,expected_models:0,
        ready:0,target:None,pending:None,accepted:0,rejected:0,
        marks:"name,quality,enabled,exterior,precip,reduced,reduce_flash,flight,alt_m,visual_time,fog,snow,rain,storm,host_flash,volumes,steps,snow_quads,rain_quads,shelter_excluded,effective_flash\n".into(),
        gpu:vec![],cpu:vec![],last_gpu:None,last_fog_gpu:None,fog_gpu:vec![]})
        .insert_resource(ClearColor(Color::srgb(0.10,0.19,0.29)))
        .insert_resource(GlobalAmbientLight{color:Color::srgb_u8(0xa6,0xc8,0xf0),brightness:300.,..default()})
        .add_plugins(DefaultPlugins.set(AssetPlugin{file_path:root.to_string_lossy().into_owned(),..default()})
            .set(WindowPlugin{primary_window:None,exit_condition:ExitCondition::DontExit,..default()})
            .disable::<WinitPlugin>().disable::<bevy::audio::AudioPlugin>())
        .add_plugins((ScheduleRunnerPlugin::run_loop(Duration::from_millis(2)),StudioSkyPlugin,StudioWeatherPlugin,RenderDiagnosticsPlugin))
        .add_systems(Startup,setup)
        .add_systems(Update,review);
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
fn landscape_mesh() -> Mesh {
    const N: usize = 150;
    const EXT: f32 = 60.;
    let mut v = vec![];
    let mut normal = vec![];
    let mut color = vec![];
    let mut ind = vec![];
    let ice = Color::srgb_u8(0xac, 0xd1, 0xe5).to_linear().to_f32_array();
    let grass = Color::srgb_u8(0x66, 0xae, 0x88).to_linear().to_f32_array();
    let runway = Color::srgb_u8(0x81, 0xa9, 0xc2).to_linear().to_f32_array();
    let paint = Color::srgb_u8(0xf1, 0xe3, 0xba).to_linear().to_f32_array();
    for j in 0..=N {
        for i in 0..=N {
            let x = (i as f32 / N as f32 * 2. - 1.) * EXT;
            let z = (j as f32 / N as f32 * 2. - 1.) * EXT;
            let p = ground_world(x, z);
            v.push(p.to_array());
            normal.push(p.normalize().to_array());
            // Forest thawed shoulders, frozen runway in the center and distant ice.
            let side = sm(5.8, 13.0, x.abs());
            let thaw =
                side * sm(-35., -5., z) * (1. - sm(38., 55., z)) * (1. - sm(45., 60., x.abs()));
            let mut c = [1.; 4];
            let lane = (1. - sm(4.5, 5.4, x.abs())) * sm(-49., -42., z) * (1. - sm(42., 49., z));
            let dash = (1. - sm(0.31, 0.68, x.abs()))
                * sm(0.0, 0.6, (z + 64.).rem_euclid(8.))
                * (1. - sm(3.1, 3.8, (z + 64.).rem_euclid(8.)))
                * lane;
            for k in 0..3 {
                c[k] = ice[k] + thaw * (grass[k] - ice[k]);
                c[k] = c[k] + lane * (runway[k] - c[k]);
                c[k] = c[k] + dash * 0.9 * (paint[k] - c[k]);
            }
            color.push(c);
        }
    }
    let stride = N + 1;
    for j in 0..N {
        for i in 0..N {
            let a = (j * stride + i) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            ind.extend([a, c, b, b, c, d]);
        }
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, v);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normal);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, color);
    m.insert_indices(Indices::U32(ind));
    m
}
fn block(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    at: Vec3,
    size: Vec3,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(at),
    ));
}
fn canopy(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // A real open-sided, grounded proof canopy (not a replacement for E153).
    // Pillars reach actual spherical surface. Roof has thickness and crossbeams;
    // a visible amber light beneath it illuminates the indoor control view.
    let metal = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(0x4d, 0x74, 0x8c),
        metallic: 0.42,
        perceptual_roughness: 0.55,
        ..default()
    });
    let roof = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(0xd0, 0xe1, 0xe7),
        metallic: 0.66,
        perceptual_roughness: 0.47,
        ..default()
    });
    let warm = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(0xe4, 0xac, 0x51),
        emissive: LinearRgba::new(1.0, 0.48, 0.11, 1.),
        ..default()
    });
    let base = ground_world(14., -23.).y;
    let ceiling = base + 4.25;
    for x in [9.4, 18.6] {
        for z in [-27.1, -18.9] {
            let y = ground_world(x, z).y;
            block(
                commands,
                meshes,
                &metal,
                Vec3::new(x, (ceiling + y) / 2., z),
                Vec3::new(0.32, ceiling - y, 0.32),
            );
        }
    }
    for z in [-27.1, -18.9] {
        block(
            commands,
            meshes,
            &metal,
            Vec3::new(14., ceiling - 0.10, z),
            Vec3::new(9.5, 0.28, 0.36),
        );
    }
    for x in [9.4, 14., 18.6] {
        block(
            commands,
            meshes,
            &metal,
            Vec3::new(x, ceiling + 0.05, -23.),
            Vec3::new(0.26, 0.22, 8.5),
        );
    }
    for j in 0..7 {
        let x = 9.0 + j as f32 * 1.67;
        block(
            commands,
            meshes,
            &roof,
            Vec3::new(x, ceiling + 0.22, -23.),
            Vec3::new(1.65, 0.16, 9.2),
        );
    }
    block(
        commands,
        meshes,
        &metal,
        Vec3::new(14., ceiling - 0.16, -23.),
        Vec3::new(0.8, 0.24, 0.44),
    );
    block(
        commands,
        meshes,
        &warm,
        Vec3::new(14., ceiling - 0.31, -23.),
        Vec3::new(0.64, 0.08, 0.32),
    );
    commands.spawn((
        PointLight {
            color: Color::srgb(1., 0.72, 0.42),
            intensity: 3200.,
            range: 9.,
            radius: 0.24,
            ..default()
        },
        Transform::from_xyz(14., ceiling - 0.40, -23.),
    ));
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut f: ResMut<Fixture>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(R).mesh().uv(224, 112))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb_u8(0xac, 0xd1, 0xe5),
            perceptual_roughness: 0.82,
            ..default()
        })),
    ));
    commands.spawn((
        Mesh3d(meshes.add(landscape_mesh())),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.82,
            ..default()
        })),
    ));
    let library = NatureLibrary::load(&std::env::current_dir().unwrap().join("assets"))
        .expect("E168 catalog must load");
    // Authored E168 group requests with stable seeds; retain real registry paths,
    // ground anchors and scales. Clear runway and canopy keep their own space.
    for (ox, oz, seed) in [(-23., 15., 176u64), (24., 22., 427u64), (-25., -8., 792u64)] {
        for instance in library.instances("forest_clearing", seed).unwrap() {
            let x = ox + instance.offset_xz.x;
            let z = oz + instance.offset_xz.y;
            if x.abs() < 8.5 + instance.canopy_radius_m || z.abs() > 45. || x.abs() > 47. {
                continue;
            }
            // Keep canopy and its access clear.
            if (x - 14.).abs() < 7.5 + instance.canopy_radius_m
                && (z + 23.).abs() < 7.5 + instance.canopy_radius_m
            {
                continue;
            }
            let transform = instance.transform_on_surface(ground_world(x, z), up_at(x, z));
            commands
                .spawn((
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(instance.path))),
                    transform,
                ))
                .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready += 1);
            f.expected_models += 1;
        }
    }
    canopy(&mut commands, &mut meshes, &mut mats);
    f.expected_models += 1;
    commands
        .spawn((
            Airframe,
            WorldAssetRoot(
                server.load(GltfAssetLabel::Scene(0).from_asset("models/transport/cessna.glb")),
            ),
            flight_transform(0.86).0,
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready += 1);
    let mut image = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(image);
    f.target = Some(target.clone());
    commands.spawn((
        ProofCam,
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
        RenderLayers::default()
            .with(sky::SKY_LAYER)
            .with(weather_fx::WEATHER_LAYER),
        camera_for(&shot("start"), flight_transform(0.86).0),
    ));
    commands.spawn((
        ProofKey,
        DirectionalLight {
            color: Color::srgb_u8(0xff, 0xe6, 0xca),
            illuminance: 8500.,
            shadow_maps_enabled: true,
            ..default()
        },
        VolumetricLight,
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 16.,
            maximum_distance: 120.,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_xyz(-4., 6., 5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
fn build_input(s: &Shot, camera: &Transform) -> WeatherInput {
    let floor = floor_at(14., -23.);
    WeatherInput {
        origin_world: Vec3::Y * R,
        radial_up_world: Vec3::Y,
        east_hint_world: Vec3::X,
        camera_world: camera.translation,
        camera_right_world: *camera.right(),
        camera_up_world: *camera.up(),
        wind_world_mps: Vec3::new(4.2 + 5.0 * s.storm, 0., -1.6 - 2.0 * s.storm),
        visual_time_s: s.time,
        fog: s.fog,
        snow: s.snow,
        ice_rain: s.rain,
        storm: s.storm,
        thunder_flash: s.flash,
        exterior: s.exterior,
        shelters: vec![
            ShelterBox {
                center_local: Vec3::new(14., floor + 2.10, -23.),
                half_extents: Vec3::new(5.4, 2.4, 4.9),
            },
            // Existing Cessna cabin is also sheltered; its exterior wetness/
            // impingement belongs to a separate material/physics adapter.
            ShelterBox {
                center_local: flight_transform(s.flight).0.translation - Vec3::Y * R
                    + Vec3::new(0., 1.35, -0.25),
                half_extents: Vec3::new(1.0, 1.15, 1.65),
            },
        ],
    }
}
fn set_weather(s: &Shot, pose: &Transform, p: &mut WeatherPresentation, sky: &mut SkyPresentation) {
    p.enabled = s.enabled;
    p.quality = s.quality;
    p.precipitation = s.precipitation;
    p.reduced_motion = s.reduced_motion;
    p.reduce_flashes = s.reduce_flash;
    p.geometry = WeatherGeometry::default();
    p.input = build_input(s, pose);
    let o = p.optics();
    // Existing E169 optical adapter. Off/inside/reduced-flash samples neutral.
    // Key-light, ambient, exposure and all game lights stay unchanged.
    sky.enabled = true;
    sky.reduced_motion = s.reduced_motion;
    sky.input = SkyInput {
        radial_up: Vec3::Y,
        east_hint: Vec3::X,
        latitude_deg: 38.,
        sun_elevation_deg: 32.,
        sun_azimuth_deg: -48.,
        day_phase: 0.43,
        motion_phase: (s.time / 70.) as f32,
        intensity: o.sky_gain,
        clarity: o.sky_clarity,
        aurora_intensity: 0.,
    };
}
fn joint_motion(
    joints: &mut Query<(Entity, &Name, &mut Transform), (Without<ProofCam>, Without<Airframe>)>,
    base: &mut HashMap<Entity, Quat>,
    s: &Shot,
) {
    for (e, name, mut t) in joints {
        let name = name.as_str();
        if name != "Joint_Propeller" && !name.starts_with("Joint_Wheel_") {
            continue;
        }
        let initial = *base.entry(e).or_insert(t.rotation);
        if name == "Joint_Propeller" {
            t.rotation = initial
                * Quat::from_rotation_z(
                    ((if s.reduced_motion { 0. } else { s.time }) * 19.)
                        .rem_euclid(std::f64::consts::TAU) as f32,
                );
        } else {
            let roll = (s.flight - 0.78).max(0.) * 79.;
            t.rotation = initial * Quat::from_rotation_x(-roll / 0.26);
        }
    }
}
fn append_csv(f: &mut Fixture, s: &Shot, stats: WeatherFxStats) {
    let altitude = flight_transform(s.flight).1;
    f.marks.push_str(&format!("{},{:?},{},{},{},{},{},{:.5},{:.5},{:.5},{:.4},{:.4},{:.4},{:.4},{:.4},{},{},{},{},{},{:.6}\n",
        s.name,s.quality,s.enabled,s.exterior,s.precipitation,s.reduced_motion,s.reduce_flash,s.flight,altitude,s.time,
        s.fog,s.snow,s.rain,s.storm,s.flash,stats.fog_volumes,stats.fog_steps,stats.snow_quads,stats.rain_quads,stats.excluded_shelter,stats.effective_flash));
}
fn ready_image(image: &Image) -> bool {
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
    let mut low = [255u8; 3];
    let mut high = [0u8; 3];
    for y in (35..HEIGHT - 35).step_by(19) {
        for x in (45..WIDTH - 45).step_by(31) {
            let k = ((y * WIDTH + x) * 4) as usize;
            for j in 0..3 {
                low[j] = low[j].min(data[k + j]);
                high[j] = high[j].max(data[k + j]);
            }
        }
    }
    (0..3).map(|k| high[k] - low[k]).max().unwrap_or(0) > 27
}
fn percentiles(mut v: Vec<f64>) -> (f64, f64) {
    if v.is_empty() {
        return (0., 0.);
    }
    v.sort_by(|a, b| a.total_cmp(b));
    (v[v.len() / 2], v[v.len() * 95 / 100])
}
fn bench_measure(f: &mut Fixture, stats: &DiagnosticsStore, time: &Time<Real>) {
    f.cpu.push(time.delta_secs_f64() * 1000.);
    for (path, values, last) in [
        (
            "render/e176_scene_total/elapsed_gpu",
            &mut f.gpu,
            &mut f.last_gpu,
        ),
        (
            "render/volumetric_lighting/elapsed_gpu",
            &mut f.fog_gpu,
            &mut f.last_fog_gpu,
        ),
    ] {
        if let Some(d) = stats.iter().find(|d| d.path().as_str() == path) {
            if let Some(m) = d.measurement() {
                if *last != Some(m.time) && m.value.is_finite() && m.value > 0. {
                    *last = Some(m.time);
                    values.push(m.value)
                }
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn review(
    mut commands: Commands,
    mut f: ResMut<Fixture>,
    readiness: (
        Res<AssetServer>,
        Query<&WorldAssetRoot>,
        Query<&ViewVisibility, With<Mesh3d>>,
    ),
    mut cam: Single<(Entity, &mut Transform), (With<ProofCam>, Without<Airframe>)>,
    mut aircraft: Single<&mut Transform, (With<Airframe>, Without<ProofCam>)>,
    mut joints: Query<(Entity, &Name, &mut Transform), (Without<ProofCam>, Without<Airframe>)>,
    mut base: Local<HashMap<Entity, Quat>>,
    mut weather: ResMut<WeatherPresentation>,
    mut sky: ResMut<SkyPresentation>,
    stats: Res<WeatherFxStats>,
    mut key: Single<&mut DirectionalLight, With<ProofKey>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    frame: Res<FrameCount>,
    mut exit: MessageWriter<AppExit>,
) {
    let (server, roots, visible) = readiness;
    if time.elapsed_secs_f64() > 180. {
        error!(
            "E176 timeout frame={} assets={}/{} at index {}",
            frame.0, f.ready, f.expected_models, f.index
        );
        exit.write(AppExit::error());
        return;
    }
    if f.expected_models == 0
        || f.ready != f.expected_models
        || roots.iter().count() < f.expected_models
        || roots
            .iter()
            .any(|r| !server.is_loaded_with_dependencies(r.0.id()))
        || !visible.iter().any(|v| v.get())
    {
        return;
    }
    if f.index >= f.list.len() {
        std::fs::write(f.out.join("samples.csv"), &f.marks).unwrap();
        std::fs::write(
            f.out.join("ready.json"),
            format!(
                "{{\"expected_models\":{},\"ready_models\":{},\"accepted\":{},\"rejected\":{}}}\n",
                f.expected_models, f.ready, f.accepted, f.rejected
            ),
        )
        .unwrap();
        assert_eq!(
            f.accepted as usize,
            f.list.iter().filter(|s| !s.bench).count()
        );
        info!(
            "E176 review complete {} cases, {} native images, assets {}/{}",
            f.list.len(),
            f.accepted,
            f.ready,
            f.expected_models
        );
        exit.write(AppExit::Success);
        return;
    }
    let mut s = f.list[f.index].clone();
    if !f.configured {
        let (plane, _, _) = flight_transform(s.flight);
        **aircraft = plane;
        let pose = camera_for(&s, plane);
        *cam.1 = pose;
        joint_motion(&mut joints, &mut base, &s);
        set_weather(&s, &pose, &mut weather, &mut sky);
        let optical = weather.optics();
        key.illuminance = 8500. * optical.sun_key_multiplier;
        ambient.brightness = 300. * optical.ambient_multiplier;
        if !s.enabled || !s.exterior {
            assert_eq!(key.illuminance.to_bits(), 8500f32.to_bits());
            assert_eq!(ambient.brightness.to_bits(), 300f32.to_bits());
        }
        if let Some(c) = weather.fog_view() {
            commands.entity(cam.0).insert(c);
        } else {
            commands.entity(cam.0).remove::<VolumetricFog>();
        }
        f.configured = true;
        f.configured_since = time.elapsed_secs_f64();
        f.ticks = 0;
        f.gpu.clear();
        f.cpu.clear();
        f.fog_gpu.clear();
        f.last_gpu = None;
        f.last_fog_gpu = None;
        return;
    }
    f.ticks += 1;
    if s.bench {
        // Identical exogenous 60Hz visual phase progression for each quality
        // (no game time mutation). Real renderer updates each frame.
        s.time += f.ticks as f64 / 60.;
        joint_motion(&mut joints, &mut base, &s);
        set_weather(&s, &cam.1, &mut weather, &mut sky);
        if f.ticks > 120
            && time.elapsed_secs_f64() - f.configured_since > 0.6
            && f.gpu.len() < GPU_SAMPLES
        {
            bench_measure(&mut f, &diagnostics, &time);
        }
        if f.gpu.len() >= GPU_SAMPLES || f.ticks >= 800 {
            let (g50, g95) = percentiles(f.gpu.clone());
            let (c50, c95) = percentiles(f.cpu.clone());
            let (v50, v95) = percentiles(f.fog_gpu.clone());
            let raw = f
                .gpu
                .iter()
                .map(|n| format!("{n:.6}"))
                .collect::<Vec<_>>()
                .join(",");
            let data = format!(
                "{{\"gpu_samples\":{},\"gpu_p50_ms\":{g50:.6},\"gpu_p95_ms\":{g95:.6},\"fog_gpu_samples\":{},\"fog_gpu_p50_ms\":{v50:.6},\"fog_gpu_p95_ms\":{v95:.6},\"cpu_samples\":{},\"frame_p50_ms\":{c50:.6},\"frame_p95_ms\":{c95:.6},\"gpu_raw_ms\":[{raw}]}}\n",
                f.gpu.len(),
                f.fog_gpu.len(),
                f.cpu.len()
            );
            std::fs::write(f.out.join(format!("{}.json", s.name)), data).unwrap();
            info!(
                "E176 PERF {} gpu_n={} p50={g50:.4} p95={g95:.4}",
                s.name,
                f.gpu.len()
            );
            f.index += 1;
            f.configured = false;
        }
        return;
    }
    // Same foundation as the E169 ready gate: real time, dependencies and GPU
    // pixel checks. First low/high activation each has 2 s pipeline warm-up.
    let warm = if f.index <= 2 { 2.0 } else { 0.055 };
    if f.ticks < 6 || time.elapsed_secs_f64() - f.configured_since < warm {
        return;
    }
    if let Some(path) = &f.pending {
        if path.metadata().is_ok_and(|m| m.len() > 1024) {
            append_csv(&mut f, &s, *stats);
            f.pending = None;
            f.index += 1;
            f.configured = false;
        }
        return;
    }
    // Exact semantic zero states; don't hide a false positive with pixels.
    if !s.enabled || !s.exterior {
        assert_eq!(stats.fog_volumes, 0);
        assert_eq!(stats.snow_quads + stats.rain_quads, 0);
        assert_eq!(stats.effective_flash, 0.);
    }
    if s.reduce_flash {
        assert_eq!(stats.effective_flash, 0.);
    }
    if !s.precipitation {
        assert_eq!(stats.snow_quads + stats.rain_quads, 0);
    }
    let path = f.out.join(format!("{}.png", s.name));
    let mut save = save_to_disk(path.clone());
    commands
        .spawn(Screenshot::image(f.target.as_ref().unwrap().clone()))
        .observe(
            move |event: On<ScreenshotCaptured>,
                  mut fixture: ResMut<Fixture>,
                  t: Res<Time<Real>>| {
                if ready_image(&event.image) {
                    save(event);
                    fixture.accepted += 1;
                } else {
                    warn!("E176 rejected unready screenshot");
                    fixture.rejected += 1;
                    fixture.pending = None;
                    fixture.ticks = 0;
                    fixture.configured_since = t.elapsed_secs_f64();
                }
            },
        );
    f.pending = Some(path);
}
