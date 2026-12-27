//! Native E179 proof, original mounted Bunsenbrenner + steel test coupons.
//! The contact feed is explicitly scripted: it is not replayed gameplay.
#[path = "../src/studio/heat_fx/mod.rs"]
mod heat_fx;
#[path = "../src/studio/metrics/mod.rs"]
mod metrics;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/models/wear/surface.rs"]
mod wear;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{
        Hdr, PerspectiveProjection, Projection, RenderTarget,
        primitives::Aabb,
        visibility::{RenderLayers, ViewVisibility},
    },
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::DiagnosticsStore,
    gltf::{GltfAssetLabel, GltfMaterialName, GltfMeshName},
    light::CascadeShadowConfigBuilder,
    math::DVec3,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use heat_fx::*;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use wear::{HOT, HOT_UP, SurfaceOwner, WEAR, WearCache, WearKey, WearMaterial, WearState};
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const BENCH_SAMPLES: usize = 600;
const N: usize = 16;
const TOP: f32 = 0.885;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShotMode {
    Cold,
    Heat,
    Release,
    Switch,
    Existing,
    Ice,
    Reduced,
    FlashReduced,
}
#[derive(Clone)]
struct Shot {
    name: String,
    mode: HeatMode,
    action: ShotMode,
    dt: f32,
    serial: u64,
    device: u64,
    angle: f32,
    bench: bool,
    wide: bool,
}
fn shot(name: impl Into<String>, mode: HeatMode, action: ShotMode, serial: u64) -> Shot {
    Shot {
        name: name.into(),
        mode,
        action,
        dt: 1. / 24.,
        serial,
        device: 1,
        angle: 0.,
        bench: false,
        wide: false,
    }
}
fn plan() -> Vec<Shot> {
    let mut v = vec![
        shot("cold-off", HeatMode::Off, ShotMode::Cold, 0),
        shot("cold-on", HeatMode::Full, ShotMode::Cold, 0),
    ];
    // One uninterrupted time-ordered sequence; 24 actual frames per second in proof.
    // 1.5 s active load (12 contacts/s), then 1.5 s controlled release/cooling.
    for i in 0..72 {
        let mut s = shot(
            format!("motion-{i:03}"),
            HeatMode::Full,
            if i < 36 {
                ShotMode::Heat
            } else {
                ShotMode::Release
            },
            if i < 36 { 1 + i as u64 / 2 } else { 18 },
        );
        s.angle = 0.23 * (i as f32 / 71.);
        v.push(s);
    }
    let mut serial = 19;
    for (name, mode, action, cnt) in [
        ("foreign-pool", HeatMode::Full, ShotMode::Existing, 7),
        ("ice-contact", HeatMode::Full, ShotMode::Ice, 7),
        ("reduced", HeatMode::Reduced, ShotMode::Reduced, 7),
        ("reduced-flash", HeatMode::Full, ShotMode::FlashReduced, 7),
        ("warm-before-switch", HeatMode::Full, ShotMode::Heat, 13),
    ] {
        for j in 0..cnt {
            let mut s = shot(
                if j == cnt - 1 {
                    name.into()
                } else {
                    format!("{name}-pre-{j:02}")
                },
                mode,
                action,
                serial,
            );
            serial += 1;
            s.angle = 0.;
            v.push(s);
        }
    }
    let mut s = shot("switched-cold", HeatMode::Full, ShotMode::Switch, serial);
    s.device = 2;
    v.push(s);
    let mut s = shot("off-final", HeatMode::Off, ShotMode::Cold, serial);
    s.device = 2;
    v.push(s);
    // Actual same-camera load bank: warm all existing metal tags then toggle ONLY
    // E179 with zero dt. E154 baseline remains exactly unchanged.
    for j in 0..24 {
        let mut s = shot(
            if j == 23 {
                "wide-on".into()
            } else {
                format!("wide-load-pre-{j:02}")
            },
            HeatMode::Full,
            ShotMode::Heat,
            200 + j as u64 / 2,
        );
        s.wide = true;
        s.device = 3;
        v.push(s);
    }
    let mut s = shot("wide-off", HeatMode::Off, ShotMode::Heat, 211);
    s.wide = true;
    s.device = 3;
    s.dt = 0.;
    v.push(s);
    // ABBA real draw benchmark. Same model count, same camera, identical incoming
    // serials/rates/loads/contact positions. Includes all 16 overlapping owners.
    for (i, mode) in [HeatMode::Off, HeatMode::Full, HeatMode::Full, HeatMode::Off]
        .into_iter()
        .enumerate()
    {
        let mut s = shot(
            format!("perf-{}-{:?}", i + 1, mode),
            mode,
            ShotMode::Heat,
            100000,
        );
        s.bench = true;
        s.device = 4 + i as u64;
        s.dt = 1. / 60.;
        v.push(s);
    }
    v
}
#[derive(Resource)]
struct Fixture {
    root: PathBuf,
    list: Vec<Shot>,
    i: usize,
    frames: u32,
    configured: bool,
    began: f64,
    ready: usize,
    expected: usize,
    bound: usize,
    wear: Vec<WearState>,
    generation: u64,
    target: Option<Handle<Image>>,
    mask: Option<Handle<Image>>,
    pending: Option<PathBuf>,
    accepted: usize,
    rejected: usize,
    marks: String,
    gpu: Vec<f64>,
    wall: Vec<f64>,
    counts: Vec<usize>,
    drawn: Vec<usize>,
    lights: Vec<usize>,
    dropped: usize,
    spawns: usize,
    last_gpu: Option<Instant>,
}
#[derive(Component)]
struct Cam;
#[derive(Component)]
struct ToolRoot(usize);
#[derive(Component)]
struct Bound(usize, u8);
fn bench_origin(i: usize) -> Vec3 {
    // One close hero, fifteen actual matching fixtures in a bank behind it.
    if i == 0 {
        return Vec3::ZERO;
    }
    let n = i - 1;
    Vec3::new(
        (n % 5) as f32 * 0.68 - 1.36,
        0.,
        -1.0 - (n / 5) as f32 * 0.69,
    )
}
fn tool_pose(i: usize) -> Transform {
    Transform::from_translation(bench_origin(i) + Vec3::new(0., 1.105, 0.10))
        .with_rotation(Quat::from_rotation_x(-0.78))
}
fn contact(i: usize) -> Vec3 {
    let t = tool_pose(i);
    let nozzle = t.transform_point(Vec3::new(0., 0.045, -0.20));
    let forward = t.rotation * Vec3::NEG_Z;
    nozzle + forward * ((TOP - nozzle.y) / forward.y)
}
fn cam_pose(s: &Shot) -> Transform {
    if s.bench || s.wide {
        Transform::from_xyz(3.82, 3.54, 2.1).looking_at(Vec3::new(0., 0.91, -1.23), Vec3::Y)
    } else {
        let a = s.angle;
        let eye = Quat::from_rotation_y(a) * Vec3::new(0.65, 0., -0.48);
        Transform::from_translation(Vec3::new(eye.x, 1.30, eye.z - 0.03))
            .looking_at(Vec3::new(0., 0.98, -0.03), Vec3::Y)
    }
}
fn main() -> AppExit {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return AppExit::error();
    };
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!("Provide a new absolute proof folder");
        return AppExit::error();
    }
    let assets = std::env::current_dir().unwrap().join("assets");
    if !assets.join(SHADER).is_file() {
        return AppExit::error();
    }
    let mut app = App::new();
    app.insert_resource(Fixture{root:out,list:plan(),i:0,frames:0,configured:false,began:0.,ready:0,expected:0,bound:0,wear:vec![WearState::default();N],generation:1,target:None,mask:None,pending:None,accepted:0,rejected:0,
        marks:"name,mode,action,device,serial,particles,quads,lights,heat_max,hero_tag,generation,base_heat\n".into(),gpu:vec![],wall:vec![],counts:vec![],drawn:vec![],lights:vec![],dropped:0,spawns:0,last_gpu:None})
        .insert_resource(ClearColor(Color::srgb(0.15,0.24,0.36)))
        .insert_resource(GlobalAmbientLight{color:Color::srgb(0.60,0.78,1.0),brightness:270.,..default()})
        .init_resource::<WearCache>()
        .add_plugins(DefaultPlugins.set(AssetPlugin{file_path:assets.to_string_lossy().into_owned(),..default()})
            .set(WindowPlugin{primary_window:None,exit_condition:ExitCondition::DontExit,..default()})
            .disable::<WinitPlugin>().disable::<bevy::audio::AudioPlugin>())
        .add_plugins((ScheduleRunnerPlugin::run_loop(Duration::from_millis(2)),sky::StudioSkyPlugin,StudioHeatPlugin,MaterialPlugin::<WearMaterial>::default(),metrics::MetricsGpuTimer))
        .add_systems(Startup,setup)
        .add_systems(Update,(bind_wear,review).chain())
        .add_systems(PostUpdate,apply_wear.after(HeatFxSet::Advance).before(bevy::transform::TransformSystems::Propagate));
    app.run()
}
fn block(
    c: &mut Commands,
    m: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    at: Vec3,
    size: Vec3,
) {
    c.spawn((
        Mesh3d(m.add(Cuboid::new(size.x, size.y, size.z))),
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
// Closed annular/solid lathe surface with a real chamfered section, not
// overlaid cylinders. Profile walks outer bottom -> outer top -> bore -> bottom.
fn turn(profile: &[(f32, f32)]) -> Mesh {
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut uv = Vec::new();
    let mut idx = Vec::new();
    for edge in 0..profile.len() {
        let (r0, y0) = profile[edge];
        let (r1, y1) = profile[(edge + 1) % profile.len()];
        if (r1 - r0).abs() + (y1 - y0).abs() < 0.000001 {
            continue;
        }
        let dy = y1 - y0;
        let dr = r1 - r0;
        for a in 0..48 {
            let angles = [
                a as f32 / 48. * std::f32::consts::TAU,
                (a + 1) as f32 / 48. * std::f32::consts::TAU,
            ];
            let k = p.len() as u32;
            for (r, y, q) in [
                (r0, y0, angles[0]),
                (r1, y1, angles[0]),
                (r1, y1, angles[1]),
                (r0, y0, angles[1]),
            ] {
                let (si, co) = q.sin_cos();
                p.push([co * r, y, si * r]);
                n.push(Vec3::new(co * dy, -dr, si * dy).normalize().to_array());
                uv.push([
                    q / std::f32::consts::TAU,
                    (edge as f32) / profile.len() as f32,
                ]);
            }
            if r0 > 0.000001 && r1 > 0.000001 {
                idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
            } else if r0 <= 0.000001 {
                idx.extend([k, k + 1, k + 2]);
            } else {
                idx.extend([k, k + 2, k + 3]);
            }
        }
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(Indices::U32(idx));
    m
}
// Thick chamfered rectangular pedestal with an integrated foot and tapered neck.
fn pedestal() -> Mesh {
    let sections = [
        (0.066, 0.081, 0.000),
        (0.071, 0.086, 0.006),
        (0.071, 0.086, 0.014),
        (0.044, 0.052, 0.027),
        (0.036, 0.046, 0.044),
        (0.036, 0.046, 0.133),
        (0.051, 0.063, 0.147),
        (0.051, 0.063, 0.157),
        (0.047, 0.059, 0.161),
    ];
    let ring = |(x, z, y): (f32, f32, f32)| {
        let b = 0.012;
        [
            Vec3::new(x - b, y, z),
            Vec3::new(x, y, z - b),
            Vec3::new(x, y, -z + b),
            Vec3::new(x - b, y, -z),
            Vec3::new(-x + b, y, -z),
            Vec3::new(-x, y, -z + b),
            Vec3::new(-x, y, z - b),
            Vec3::new(-x + b, y, z),
        ]
    };
    let mut p = vec![];
    let mut n = vec![];
    let mut uv = vec![];
    let mut idx = vec![];
    let mut face = |q: [Vec3; 4]| {
        let normal = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Y);
        let k = p.len() as u32;
        p.extend(q.map(|v| v.to_array()));
        n.extend([normal.to_array(); 4]);
        uv.extend([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
        idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
    };
    for w in sections.windows(2) {
        let lo = ring(w[0]);
        let hi = ring(w[1]);
        for i in 0..8 {
            let j = (i + 1) % 8;
            face([lo[i], lo[j], hi[j], hi[i]]);
        }
    }
    let lo = ring(sections[0]);
    let hi = ring(*sections.last().unwrap());
    for quad in [
        [lo[7], lo[4], lo[3], lo[0]],
        [lo[3], lo[2], lo[1], lo[0]],
        [lo[7], lo[6], lo[5], lo[4]],
        [hi[0], hi[3], hi[4], hi[7]],
        [hi[0], hi[1], hi[2], hi[3]],
        [hi[4], hi[5], hi[6], hi[7]],
    ] {
        face(quad);
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    m.insert_indices(Indices::U32(idx));
    m
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut wear_mats: ResMut<Assets<WearMaterial>>,
    mut cache: ResMut<WearCache>,
    mut f: ResMut<Fixture>,
    mut sky: ResMut<sky::SkyPresentation>,
) {
    let mask = images.add(wear::build_mask(include_bytes!(
        "../assets/materials/trims/wear/wear-mask-mips.rgba8"
    )));
    f.mask = Some(mask.clone());
    let steel = material(&mut mats, Color::srgb(0.38, 0.44, 0.49), 0.70, 0.52);
    let pad = material(&mut mats, Color::srgb(0.12, 0.17, 0.22), 0.12, 0.75);
    let frame = material(&mut mats, Color::srgb(0.30, 0.45, 0.54), 0.50, 0.55);
    let enamel = material(&mut mats, Color::srgb(0.55, 0.69, 0.72), 0.34, 0.6);
    let warm = material(&mut mats, Color::srgb(0.86, 0.57, 0.22), 0.45, 0.53);
    let ground = material(&mut mats, Color::srgb(0.48, 0.65, 0.77), 0.07, 0.89);
    block(
        &mut commands,
        &mut meshes,
        &ground,
        Vec3::new(0., -0.12, -1.1),
        Vec3::new(24., 0.24, 24.),
    );
    // Open-air calibration bench: permanent steel frame, real bearing surfaces
    // and individually seated test coupons. Dimensions are preview art only.
    block(
        &mut commands,
        &mut meshes,
        &enamel,
        Vec3::new(0., 0.79, -1.10),
        Vec3::new(3.58, 0.10, 3.14),
    );
    for x in [-1.57, 1.57] {
        for z in [-2.46, 0.26] {
            block(
                &mut commands,
                &mut meshes,
                &frame,
                Vec3::new(x, 0.38, z),
                Vec3::new(0.12, 0.76, 0.12),
            );
            block(
                &mut commands,
                &mut meshes,
                &pad,
                Vec3::new(x, 0.025, z),
                Vec3::new(0.20, 0.05, 0.20),
            );
        }
    }
    for z in [-2.44, 0.24] {
        block(
            &mut commands,
            &mut meshes,
            &frame,
            Vec3::new(0., 0.70, z),
            Vec3::new(3.2, 0.07, 0.075),
        );
    }
    let steel_wear = cache
        .get(
            &steel,
            WearKey::new(HOT | HOT_UP | WEAR, 8., 0.010, 0.008),
            &mats,
            &mut wear_mats,
            &mask,
        )
        .unwrap();
    // The heated central steel plug sits in an actual bored collar. Small
    // 0.6 mm radial clearance, no duplicate top faces or fake surface overlay.
    let coupon = meshes.add(turn(&[
        (0., -0.017),
        (0.032, -0.017),
        (0.0374, -0.013),
        (0.0374, 0.013),
        (0.032, 0.018),
        (0., 0.018),
    ]));
    let collar = meshes.add(turn(&[
        (0.077, -0.0154),
        (0.084, -0.009),
        (0.084, 0.009),
        (0.078, 0.0195),
        (0.044, 0.0195),
        (0.038, 0.014),
        (0.038, -0.009),
        (0.044, -0.0154),
    ]));
    let cradle = meshes.add(pedestal());
    let bolt = meshes.add(Cylinder::new(0.013, 0.012).mesh().resolution(6));
    let ring = meshes.add(Cylinder::new(0.094, 0.012).mesh().resolution(48));
    for i in 0..N {
        let o = bench_origin(i);
        let hit = contact(i);
        commands
            .spawn((
                ToolRoot(i),
                WorldAssetRoot(
                    server.load(
                        GltfAssetLabel::Scene(0).from_asset("models/early/bunsenbrenner.glb"),
                    ),
                ),
                tool_pose(i),
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready += 1);
        f.expected += 1;
        // Actual open bore, central hot plug with a chamfer, and brass base.
        commands.spawn((
            Mesh3d(ring.clone()),
            MeshMaterial3d(warm.clone()),
            Transform::from_xyz(hit.x, 0.846, hit.z),
        ));
        commands.spawn((
            Mesh3d(collar.clone()),
            MeshMaterial3d(steel.clone()),
            Transform::from_xyz(hit.x, 0.867, hit.z),
        ));
        commands.spawn((
            Mesh3d(coupon.clone()),
            MeshMaterial3d(steel_wear.clone()),
            Transform::from_xyz(hit.x, 0.867, hit.z),
            MeshTag::with_type::<WearState>(0),
            Bound(i, HOT | HOT_UP | WEAR),
        ));
        // Original GripShell vertices yield world minimum y=1.0168266 at
        // z=0.1516385 for this exact pose. Resilient pad seats 0.07 mm into
        // that tangent contact rather than a visibly floating tool.
        commands.spawn((
            Mesh3d(cradle.clone()),
            MeshMaterial3d(frame.clone()),
            Transform::from_translation(o + Vec3::new(0., 0.84, 0.1516385)),
        ));
        block(
            &mut commands,
            &mut meshes,
            &pad,
            o + Vec3::new(0., 1.00895, 0.1516385),
            Vec3::new(0.080, 0.0159, 0.100),
        );
        for x in [-0.054, 0.054] {
            for z in [0.1516385 - 0.061, 0.1516385 + 0.061] {
                commands.spawn((
                    Mesh3d(bolt.clone()),
                    MeshMaterial3d(steel.clone()),
                    Transform::from_translation(o + Vec3::new(x, 0.856, z)),
                ));
            }
        }
    }
    // Real ambient project assets, clearly behind the proof fixture. No new asset replacement.
    for (path, pos) in [
        ("models/supply/speicher.glb", Vec3::new(-3.7, 0., 2.2)),
        ("models/supply/gasfeld.glb", Vec3::new(-5.3, 0., -2.0)),
        ("models/bots/helper.glb", Vec3::new(-2.50, 0., 0.65)),
        (
            "models/terrain/basalt_cluster.glb",
            Vec3::new(-7.3, 0., 4.7),
        ),
        (
            "models/terrain/basalt_cluster.glb",
            Vec3::new(-6.3, 0., -4.9),
        ),
    ] {
        commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                Transform::from_translation(pos),
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready += 1);
        f.expected += 1;
    }
    let mut target = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let h = images.add(target);
    f.target = Some(h.clone());
    commands.spawn((
        Cam,
        Camera3d::default(),
        Hdr,
        Tonemapping::AgX,
        Bloom {
            intensity: 0.14,
            ..Bloom::NATURAL
        },
        RenderTarget::Image(h.into()),
        Projection::Perspective(PerspectiveProjection {
            fov: 48f32.to_radians(),
            near: 0.035,
            far: 300.,
            ..default()
        }),
        RenderLayers::default().with(sky::SKY_LAYER),
        cam_pose(&shot("start", HeatMode::Off, ShotMode::Cold, 0)),
    ));
    // Soft warm morning key + cool ambient and physically local orange contact light.
    sky.enabled = true;
    sky.input = sky::SkyInput {
        radial_up: Vec3::Y,
        east_hint: Vec3::X,
        latitude_deg: 48.,
        sun_elevation_deg: 24.,
        sun_azimuth_deg: -58.,
        day_phase: 0.29,
        motion_phase: 0.2,
        intensity: 0.95,
        clarity: 1.,
        aurora_intensity: 0.0,
    };
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.90, 0.76),
            illuminance: 5100.,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.04,
            first_cascade_far_bound: 3.0,
            maximum_distance: 22.,
            ..default()
        }
        .build(),
        Transform::from_xyz(3.2, 5., -4.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
fn bind_wear(
    mut commands: Commands,
    mut f: ResMut<Fixture>,
    roots: Query<&ToolRoot>,
    parents: Query<&ChildOf>,
    parts: Query<
        (
            Entity,
            &GltfMaterialName,
            &GltfMeshName,
            &MeshMaterial3d<StandardMaterial>,
            &Aabb,
        ),
        Without<Bound>,
    >,
    source: Res<Assets<StandardMaterial>>,
    mut wear_mats: ResMut<Assets<WearMaterial>>,
    mut cache: ResMut<WearCache>,
) {
    if f.ready != f.expected || f.expected == 0 {
        return;
    }
    let Some(mask) = f.mask.as_ref().cloned() else {
        return;
    };
    for (entity, material, mesh, original, bounds) in &parts {
        let mut e = entity;
        let mut owner = None;
        for _ in 0..24 {
            if let Ok(root) = roots.get(e) {
                owner = Some(root.0);
                break;
            }
            let Ok(parent) = parents.get(e) else { break };
            e = parent.parent();
        }
        let Some(i) = owner else { continue };
        let Some(key) = wear::choose_key(
            SurfaceOwner::Tool("bunsenbrenner"),
            &material.0,
            &mesh.0,
            bounds.min().into(),
            bounds.max().into(),
        ) else {
            continue;
        };
        let Some(h) = cache.get(&original.0, key, &source, &mut wear_mats, &mask) else {
            continue;
        };
        // Actual semantic E154 source material and existing shader; no duplicate overlay.
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(h),
                MeshTag::with_type::<WearState>(0),
                Bound(i, key.flags()),
            ));
        f.bound += 1;
    }
}
fn apply_wear(f: Res<Fixture>, pool: Res<HeatFxState>, mut bound: Query<(&Bound, &mut MeshTag)>) {
    for (b, mut tag) in &mut bound {
        let baseline = f.wear[b.0].packed_for(b.1);
        let key = HeatOwner {
            source: b.0 as u64,
            device: f.generation,
        };
        let next = pool.extend_e154_tag(key, baseline, b.1);
        if tag.value != next {
            tag.value = next;
        }
    }
}
fn configure(f: &mut Fixture, p: &mut HeatPresentation, camera: &Transform, s: &Shot, tick: u32) {
    let old_device = f.generation;
    f.generation = s.device;
    if old_device != s.device || s.action == ShotMode::Switch {
        f.wear.fill(WearState::default());
    }
    p.mode = s.mode;
    p.reduce_flashes = s.action == ShotMode::FlashReduced;
    p.visual_dt_s = s.dt;
    p.camera_absolute = camera.translation.as_dvec3();
    p.camera_right_world = *camera.right();
    p.sources.clear();
    let count = if s.bench || s.wide { N } else { 1 };
    let active = matches!(
        s.action,
        ShotMode::Heat
            | ShotMode::Existing
            | ShotMode::Ice
            | ShotMode::Reduced
            | ShotMode::FlashReduced
    );
    for i in 0..N {
        if i >= count {
            f.wear[i] = WearState::default();
            continue;
        }
        // E154 continues its original, independently authorized tool state.
        // E179 receives the exact scripted contact samples and extends only fresh HOT.
        f.wear[i].tool_step(active, s.dt);
        let hit = contact(i);
        let plane = ContactPlane {
            point: hit.as_dvec3(),
            normal: Vec3::Y,
        };
        let floor = ContactPlane {
            point: DVec3::new(0., 0.84, 0.),
            normal: Vec3::Y,
        };
        let serial = if s.bench {
            s.serial + tick as u64 / 2
        } else {
            s.serial
        };
        p.sources.push(HeatSource {
            owner: HeatOwner {
                source: i as u64,
                device: s.device,
            },
            serial_floor: if s.bench {
                s.serial.saturating_sub(1)
            } else if s.action == ShotMode::Switch || s.action == ShotMode::Cold {
                serial
            } else {
                0
            },
            metal_anchor: Some(plane),
            load: if active { 1. } else { 0. },
            cooling: if s.action == ShotMode::Release {
                0.72
            } else {
                0.
            },
            contact: if active {
                Some(ConfirmedContact {
                    serial,
                    surface: if s.action == ShotMode::Ice {
                        ContactMaterial::Ice
                    } else {
                        ContactMaterial::Metal
                    },
                    spark_owner: if s.action == ShotMode::Existing {
                        SparkOwner::Existing
                    } else {
                        SparkOwner::StudioHeat
                    },
                    plane,
                    ejection: Vec3::new(0.85, 0.1, -0.45),
                    radial_up: Vec3::Y,
                    floor: Some(floor),
                })
            } else {
                None
            },
            open_light: true,
        });
    }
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
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for y in (35..HEIGHT - 35).step_by(19) {
        for x in (45..WIDTH - 45).step_by(31) {
            let k = ((y * WIDTH + x) * 4) as usize;
            for n in 0..3 {
                lo[n] = lo[n].min(data[k + n]);
                hi[n] = hi[n].max(data[k + n]);
            }
        }
    }
    (0..3).map(|i| hi[i] - lo[i]).max().unwrap_or(0) > 40
}
fn finish_bench(f: &mut Fixture, s: &Shot) {
    let g = metrics::summarize(&f.gpu).expect("GPU samples required");
    let w = metrics::summarize(&f.wall).expect("Real frame samples required");
    let data = serde_json_fallback(&g, &w, f);
    std::fs::write(f.root.join(format!("{}.json", s.name)), data).unwrap();
    let mut csv = "gpu_ms,wall_ms,particles,quads,lights\n".to_string();
    for i in 0..f.gpu.len() {
        csv.push_str(&format!(
            "{:.6},{:.6},{},{},{}\n",
            f.gpu[i], f.wall[i], f.counts[i], f.drawn[i], f.lights[i]
        ));
    }
    std::fs::write(f.root.join(format!("{}.csv", s.name)), csv).unwrap();
    info!(
        "E179 PERF {} n={} GPU p50={:.4} p95={:.4} particle max={} drawn max={}",
        s.name,
        g.frames,
        g.p50_ms,
        g.p95_ms,
        f.counts.iter().max().unwrap_or(&0),
        f.drawn.iter().max().unwrap_or(&0)
    );
}
fn serde_json_fallback(
    g: &metrics::FrameSummary,
    w: &metrics::FrameSummary,
    f: &Fixture,
) -> String {
    format!(
        "{{\"gpu_n\":{},\"gpu_p50_ms\":{:.6},\"gpu_p95_ms\":{:.6},\"wall_p50_ms\":{:.6},\"wall_p95_ms\":{:.6},\"particle_max\":{},\"visible_max\":{},\"lights_max\":{},\"spawned_observed\":{},\"budget_dropped_observed\":{}}}\n",
        g.frames,
        g.p50_ms,
        g.p95_ms,
        w.p50_ms,
        w.p95_ms,
        f.counts.iter().max().unwrap_or(&0),
        f.drawn.iter().max().unwrap_or(&0),
        f.lights.iter().max().unwrap_or(&0),
        f.spawns,
        f.dropped
    )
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
    mut cam: Single<&mut Transform, With<Cam>>,
    mut presentation: ResMut<HeatPresentation>,
    stats: Res<HeatFxStats>,
    pool: Res<HeatFxState>,
    time: Res<Time<Real>>,
    diagnostics: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
) {
    let (server, roots, vis) = readiness;
    if time.elapsed_secs_f64() > 240. {
        error!(
            "E179 timeout assets {}/{} bound={} index={}",
            f.ready, f.expected, f.bound, f.i
        );
        exit.write(AppExit::error());
        return;
    }
    if f.expected == 0
        || f.ready != f.expected
        || f.bound < N * 2
        || roots.iter().count() != f.expected
        || roots
            .iter()
            .any(|r| !server.is_loaded_with_dependencies(r.0.id()))
        || !vis.iter().any(|v| v.get())
    {
        return;
    }
    if f.i >= f.list.len() {
        std::fs::write(f.root.join("samples.csv"), &f.marks).unwrap();
        std::fs::write(f.root.join("ready.json"),format!("{{\"models_expected\":{},\"models_ready\":{},\"hot_bindings\":{},\"accepted\":{},\"rejected\":{}}}\n",f.expected,f.ready,f.bound,f.accepted,f.rejected)).unwrap();
        assert_eq!(
            f.accepted,
            f.list
                .iter()
                .filter(|s| !s.bench && !s.name.contains("-pre-"))
                .count()
        );
        info!(
            "E179 complete {} images, {} real models, {} semantic E154 bindings",
            f.accepted, f.ready, f.bound
        );
        exit.write(AppExit::Success);
        return;
    }
    let shot = f.list[f.i].clone();
    if !f.configured {
        **cam = cam_pose(&shot);
        configure(&mut f, &mut presentation, &cam, &shot, 0);
        f.configured = true;
        f.frames = 0;
        f.began = time.elapsed_secs_f64();
        f.gpu.clear();
        f.wall.clear();
        f.counts.clear();
        f.drawn.clear();
        f.lights.clear();
        f.dropped = 0;
        f.spawns = 0;
        f.last_gpu = None;
        return;
    }
    f.frames += 1;
    if shot.bench {
        let fr = f.frames;
        configure(&mut f, &mut presentation, &cam, &shot, fr);
        // Same deterministic contact cadence. Real renderer, 600 different native GPU timestamps.
        if f.frames > 120 && time.elapsed_secs_f64() - f.began > 0.6 {
            f.dropped += stats.dropped_budget;
            f.spawns += stats.spawned;
            if let Some(d) = diagnostics
                .iter()
                .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
            {
                if let Some(m) = d.measurement() {
                    if f.last_gpu != Some(m.time) && m.value.is_finite() && m.value > 0. {
                        f.last_gpu = Some(m.time);
                        f.gpu.push(m.value);
                        f.wall.push(time.delta_secs_f64() * 1000.);
                        f.counts.push(stats.particles);
                        f.drawn.push(stats.visible_quads);
                        f.lights.push(stats.local_lights);
                    }
                }
            }
        }
        if f.gpu.len() >= BENCH_SAMPLES {
            finish_bench(&mut f, &shot);
            f.i += 1;
            f.configured = false;
        } else if f.frames > 2400 {
            error!(
                "E179 missing GPU timestamp samples {}/{}",
                f.gpu.len(),
                BENCH_SAMPLES
            );
            exit.write(AppExit::error());
        }
        return;
    }
    // Capture the exact already-advanced phase, not wall-clock drift while waiting
    // for the renderer. The same still scene becomes the next motion frame.
    presentation.visual_dt_s = 0.;
    if shot.name.contains("-pre-") {
        if f.frames >= 2 {
            f.i += 1;
            f.configured = false;
        }
        return;
    }
    let warm = if f.i <= 2 {
        2.0
    } else if f.i == 5 {
        1.5
    } else {
        0.028
    };
    if f.frames < 5 || time.elapsed_secs_f64() - f.began < warm {
        return;
    }
    if let Some(path) = &f.pending {
        if path.metadata().is_ok_and(|m| m.len() > 1024) {
            let owner = HeatOwner {
                source: 0,
                device: shot.device,
            };
            let base = f.wear[0].packed_for(HOT | WEAR);
            let tag = pool.extend_e154_tag(owner, base, HOT | WEAR);
            let generation = f.generation;
            let base_heat = f.wear[0].heat;
            f.marks.push_str(&format!(
                "{},{:?},{:?},{},{},{},{},{},{:.6},{},{},{:.6}\n",
                shot.name,
                shot.mode,
                shot.action,
                shot.device,
                shot.serial,
                stats.particles,
                stats.visible_quads,
                stats.local_lights,
                stats.max_heat,
                tag,
                generation,
                base_heat
            ));
            f.pending = None;
            f.i += 1;
            f.configured = false;
        }
        return;
    }
    if shot.mode == HeatMode::Off
        || shot.mode == HeatMode::Reduced
        || shot.action == ShotMode::FlashReduced
    {
        assert_eq!(stats.particles, 0);
        assert_eq!(stats.visible_quads, 0);
        assert_eq!(stats.local_lights, 0);
    }
    if shot.mode == HeatMode::Off || shot.action == ShotMode::Switch {
        assert_eq!(stats.max_heat, 0.);
    }
    let path = f.root.join(format!("{}.png", shot.name));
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
                    fixture.rejected += 1;
                    fixture.pending = None;
                    fixture.frames = 0;
                    fixture.began = t.elapsed_secs_f64();
                    warn!("E179 rejected unready screenshot");
                }
            },
        );
    f.pending = Some(path);
}
