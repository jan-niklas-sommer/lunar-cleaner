//! Offscreen inspection of the shipped robot imports in a snowy forest clearing.
//! Run at the checkout root. The output directory must be new or empty.
//! cargo run --example robot_visual_review -- klein vorher target/klein-vorher 1280
//! Modes: vorher/e240/nachher (matched stills), anschlag (joint limits), lod (forced
//! levels), umlauf (grazing light), distanz (automatic LOD transitions), arbeit
//! (scripted positive/negative signal sequence), gross duo (both in real metres)
//! and planet (still photographs on actual yard and forest terrain).
//! Movies use exactly one presentation step per PNG, not one per render tick.
//! The travel input is a shot cue; it neither tests nor recreates surface melting.
//! No save, online service or authority is constructed by this fixture.
#[allow(dead_code)]
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "support/robot_visuals.rs"]
#[allow(dead_code)] // Some service states are exclusive to the real session.
mod robot_visuals;
use robot_visuals::{Activity, ModelSet, Rig, Signal};
#[allow(dead_code)]
#[path = "../src/forest_planet/vegetation_cap_geometry.rs"]
mod caps;

#[path = "support/robot_visuals/planet_review.rs"]
mod planet_review;
// The native modules address their neighbours through the example crate.
use planet_review::{
    global_decor_stream, global_supply, layout, preview_global_layout, preview_streaming_mesh,
    preview_world_placements, preview_world_support, streaming, terrain, thaw,
};

use bevy::{
    anti_alias::fxaa::Fxaa,
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, io::AssetSourceBuilder},
    camera::{Hdr, PerspectiveProjection, Projection, RenderTarget, visibility::VisibleEntities},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    math::Affine2,
    pbr::{
        DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion,
        ScreenSpaceAmbientOcclusionQualityLevel,
    },
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::{
            ColorGrading, ColorGradingGlobal, ColorGradingSection,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use std::{
    any::TypeId,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

const SKY: Color = Color::linear_rgb(0.33, 0.72, 1.16);
const FPS: u32 = 24;
const STILLS: [&str; 8] = [
    "gesamt",
    "gelenk",
    "seite",
    "heck",
    "streiflicht",
    "spiel",
    "fern",
    "lager",
];

#[derive(Resource, Clone)]
struct Plan {
    key: &'static str,
    unit: f32,
    mode: String,
    speed: f32,
    eye: f32,
    planet: Option<planet_review::Profile>,
    out: PathBuf,
    width: u32,
    height: u32,
}
impl Plan {
    fn parse() -> Self {
        let args: Vec<_> = std::env::args().skip(1).collect();
        assert!(
            (3..=4).contains(&args.len()),
            "klein|gross <mode> <empty output directory> [width]"
        );
        let key = match args[0].as_str() {
            "klein" => "kleiner_roboter",
            "gross" => "grosser_roboter",
            _ => panic!("expected klein or gross"),
        };
        let mode = args[1].clone();
        assert!(
            matches!(
                mode.as_str(),
                "vorher"
                    | "e240"
                    | "nachher"
                    | "lod"
                    | "arbeit"
                    | "planet"
                    | "anschlag"
                    | "umlauf"
                    | "distanz"
            ) || (mode == "duo" && key == "grosser_roboter"),
            "unknown mode (duo needs gross)"
        );
        let out = PathBuf::from(&args[2]);
        fs::create_dir_all(&out).expect("create output directory");
        assert!(
            out.read_dir().unwrap().next().is_none(),
            "refusing to overwrite previous evidence"
        );
        let width: u32 = args.get(3).map_or(1280, |s| s.parse().expect("width"));
        assert!((640..=3840).contains(&width) && width.is_multiple_of(16));
        let cfg: toml::Value =
            toml::from_str(&fs::read_to_string("assets/balancing.toml").unwrap()).unwrap();
        let unit = cfg["eisschichten"]["fahrwerk"]["roboter"][key]["modell_breite_m"]
            .as_float()
            .expect("model width") as f32;
        assert!(unit.is_finite() && unit > 0.);
        let speed = cfg["automatisierung"][key]["tempo_m_pro_s"]
            .as_float()
            .expect("robot speed") as f32;
        let eye = cfg["bewegung"]["augenhoehe_m"]
            .as_float()
            .expect("eye height") as f32;
        assert!(speed.is_finite() && speed > 0. && eye.is_finite() && eye > 0.);
        Self {
            key,
            unit,
            planet: (mode == "planet").then(|| planet_review::Profile::read(&cfg, key)),
            mode,
            out,
            width,
            height: width * 9 / 16,
            speed,
            eye,
        }
    }
    fn count(&self) -> usize {
        match self.mode.as_str() {
            "arbeit" | "umlauf" => 7 * FPS as usize,
            "distanz" => 5 * FPS as usize,
            "duo" => 2,
            "planet" => planet_review::NAMES.len(),
            "anschlag" => 8,
            "lod" => 3,
            _ => STILLS.len(),
        }
    }
    fn filename(&self, n: usize) -> String {
        match self.mode.as_str() {
            "vorher" | "e240" | "nachher" => format!("{n:03}-{}.png", STILLS[n]),
            "lod" => format!("lod{n}.png"),
            "planet" => format!("{n:03}-{}.png", planet_review::NAMES[n]),
            _ => format!("{n:04}.png"),
        }
    }
    fn large(&self) -> bool {
        self.key == "grosser_roboter"
    }
    fn far(&self) -> f32 {
        robot_visuals::bands(self.large())[1].end_margin.end + 2. + self.unit
    }
}

struct Subject {
    key: &'static str,
    root: Entity,
    models: Option<ModelSet>,
    rig: Option<Rig>,
    meshes: Vec<(usize, Entity)>,
}

impl Subject {
    fn prepare(&mut self, world: &mut World) -> bool {
        if !self.meshes.is_empty() {
            return true;
        }
        if let Some(models) = &self.models {
            if !models.ready(world) {
                return false;
            }
            let rig = self
                .rig
                .get_or_insert_with(|| models.spawn(world, self.root));
            if !rig.prepare(world).expect("rig binding") {
                return false;
            }
            self.meshes = rig.primitives().collect();
            world.entity_mut(self.root).insert(Visibility::Inherited);
        } else {
            if !imported(world, self.root) {
                return false;
            }
            self.meshes = descendants(world, self.root)
                .into_iter()
                .filter(|&e| world.get::<Mesh3d>(e).is_some())
                .map(|e| (0, e))
                .collect();
        }
        let mut totals = [0; 3];
        for &(lod, e) in &self.meshes {
            let mesh = world.get::<Mesh3d>(e).expect("imported primitive");
            assert!(world.resource::<Assets<Mesh>>().get(&mesh.0).is_some());
            let mat = world
                .get::<MeshMaterial3d<StandardMaterial>>(e)
                .expect("original PBR material");
            assert!(
                world
                    .resource::<Assets<StandardMaterial>>()
                    .get(&mat.0)
                    .is_some()
            );
            totals[lod] += 1;
        }
        let levels = if self.rig.is_some() { 3 } else { 1 };
        assert!(totals[..levels].iter().all(|&n| n > 0));
        let names: Vec<_> = descendants(world, self.root)
            .into_iter()
            .filter(|&e| world.get::<Mesh3d>(e).is_none())
            .filter_map(|e| world.get::<Name>(e).map(|name| name.as_str()))
            .collect();
        let count = |prefix: &str| names.iter().filter(|n| n.starts_with(prefix)).count();
        let heads = if self.key == "grosser_roboter" { 3 } else { 1 };
        assert_eq!(count("NozzlePivot"), heads * levels);
        assert_eq!(count("WheelSpin_"), 6 * levels);
        if self.rig.is_some() {
            assert_eq!(count("NozzleYaw"), heads * levels);
            assert_eq!(count("HeatOutlet"), heads * levels);
        }
        for exact in ["Ground", "Effect"] {
            assert_eq!(names.iter().filter(|&&n| n == exact).count(), levels);
        }
        println!(
            "ROBOT_IMPORT {} primitives={totals:?} pivots={} wheels={} Ground Effect",
            self.key,
            heads * levels,
            6 * levels
        );
        true
    }
}

#[derive(Resource)]
struct Session {
    subjects: Vec<Subject>,
    lod_log: BufWriter<File>,
    poses: Option<BufWriter<File>>,
    seen: [bool; 5],
    jet_log: Option<BufWriter<File>>,
    active: usize,
    beam_pixels: Vec<(String, [UVec2; 3])>,
    tested: usize,
    faintest: u8,
    applied: bool,
    props: Vec<(Entity, &'static str)>,
    snow: Handle<StandardMaterial>,
    camera: Entity,
    planet_sites: Option<[planet_review::Shots; 2]>,
    sun: Entity,
    target: Handle<Image>,
    next: usize,
    waiting: bool,
    warmup: Option<u32>,
    deadline: Instant,
    csv: BufWriter<File>,
}

fn main() -> AppExit {
    let path = std::env::current_dir().unwrap();
    let plan = Plan::parse();
    println!(
        "ROBOT_REVIEW {} {} {}x{} {FPS}fps",
        plan.key, plan.mode, plan.width, plan.height
    );
    App::new()
        .register_asset_source(
            "cozy",
            AssetSourceBuilder::platform_default(
                &path.join("art/claude-cozy").to_string_lossy(),
                None,
            ),
        )
        .insert_resource(plan)
        .insert_resource(ClearColor(SKY))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.80, 0.89, 1.0),
            brightness: 750.,
            ..default()
        })
        .insert_resource(DirectionalLightShadowMap { size: 4096 })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: path.join("assets").to_string_lossy().into_owned(),
                    ..default()
                })
                // A newly visible effect must not lose frames to shader compilation.
                .set(bevy::render::RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::gilrs::GilrsPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(8)))
        .add_systems(Startup, setup)
        .add_systems(Update, update)
        .run()
}

/// Use the original local art source directly, without staging or changing any game files.
fn snow_material(server: &AssetServer) -> StandardMaterial {
    let texture = |name: &'static str, color: bool| -> Handle<Image> {
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = color;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(name)
    };
    let orm = texture("cozy://texturen/schnee_orm.png", false);
    StandardMaterial {
        base_color_texture: Some(texture("cozy://texturen/schnee_basecolor.png", true)),
        normal_map_texture: Some(texture("cozy://texturen/schnee_normal.png", false)),
        occlusion_texture: Some(orm.clone()),
        metallic_roughness_texture: Some(orm),
        perceptual_roughness: 1.,
        reflectance: 0.18,
        metallic: 0.,
        ..default()
    }
}

fn setup(
    mut commands: Commands,
    plan: Res<Plan>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let u = plan.unit;
    let mut image =
        Image::new_target_texture(plan.width, plan.height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(image);
    let camera = commands
        .spawn((
            Camera3d::default(),
            Hdr,
            Tonemapping::AgX,
            ColorGrading::with_identical_sections(
                ColorGradingGlobal {
                    exposure: -0.26,
                    post_saturation: 1.24,
                    ..default()
                },
                ColorGradingSection {
                    contrast: 1.025,
                    ..default()
                },
            ),
            Bloom {
                intensity: 0.035,
                ..Bloom::NATURAL
            },
            Msaa::Off,
            Fxaa::default(),
            ScreenSpaceAmbientOcclusion {
                radius: u * 0.19,
                constant_object_thickness: u * 0.07,
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Ultra,
            },
            Projection::Perspective(PerspectiveProjection {
                fov: 34f32.to_radians(),
                near: 0.02,
                far: 180.,
                ..default()
            }),
            DistanceFog {
                color: SKY,
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(1.25 * u, 1.0 * u, -1.9 * u)
                .looking_at(Vec3::Y * 0.32 * u, Vec3::Y),
        ))
        .id();
    let sun = commands
        .spawn((
            DirectionalLight {
                illuminance: 10900.,
                color: Color::srgb(1., 0.93, 0.84),
                shadow_maps_enabled: true,
                shadow_depth_bias: 0.008,
                shadow_normal_bias: 1.0,
                ..default()
            },
            CascadeShadowConfigBuilder {
                num_cascades: 3,
                minimum_distance: 0.02,
                first_cascade_far_bound: 3.6 * u,
                maximum_distance: 28. * u,
                overlap_proportion: 0.20,
            }
            .build(),
            sun_pose(false),
        ))
        .id();
    for (p, color, illuminance) in [
        (
            Vec3::new(-0.48, 0.46, -1.),
            Color::srgb(0.82, 0.92, 1.),
            3300.,
        ),
        (
            Vec3::new(-0.56, 0.26, 1.),
            Color::srgb(1., 0.80, 0.57),
            4400.,
        ),
    ] {
        commands.spawn((
            DirectionalLight {
                illuminance,
                color,
                ..default()
            },
            Transform::from_translation(p).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }

    let snow = materials.add(snow_material(&server));
    let mut floor = snow_material(&server);
    floor.uv_transform = Affine2::from_scale(Vec2::splat(35.));
    floor.base_color = Color::srgb(0.81, 0.92, 1.);
    let scene = |path| WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path)));
    let mut props = Vec::new();
    let planet_sites = if let Some(profile) = &plan.planet {
        let floor = materials.add(floor);
        let mut i = 0;
        Some(planet_review::patches(&plan, profile).map(|patch| {
            for mesh in patch.ground {
                commands.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(floor.clone()),
                    Transform::from_translation(planet_review::origin(i)),
                ));
            }
            for (stem, pose) in patch.plants {
                let e = commands
                    .spawn((scene(format!("cozy://nature/{stem}_lod1.glb")), pose))
                    .id();
                props.push((e, stem));
            }
            i += 1;
            patch.shots
        }))
    } else {
        let mut plane = Plane3d::default().mesh().size(160., 160.).build();
        plane.generate_tangents().expect("snow tangents");
        commands.spawn((
            Mesh3d(meshes.add(plane)),
            MeshMaterial3d(materials.add(floor)),
        ));

        let mut place = |stem: &'static str, x, z, scale, angle| {
            let e = commands
                .spawn((
                    scene(format!("cozy://nature/{stem}_lod1.glb")),
                    Transform::from_xyz(x, -0.035, z)
                        .with_rotation(Quat::from_rotation_y(angle))
                        .with_scale(Vec3::splat(scale)),
                ))
                .id();
            props.push((e, stem));
        };
        // Keep an open approach corridor for close, eye-level and distant takes.
        for (i, (x, z)) in [
            (-8., 3.),
            (-5., 8.),
            (-2., 10.),
            (2., 11.),
            (6., 9.),
            (9., 6.),
            (-10., -3.),
            (-13., -8.),
            (11., 1.),
            (-16., 4.),
            (-16., 11.),
            (-8., 15.),
            (3., 18.),
            (12., 13.),
            (-3., -17.),
            (-9., -13.),
            (5., -20.),
        ]
        .into_iter()
        .enumerate()
        {
            let stem = ["conifers/pine_a", "conifers/pine_b", "conifers/pine_sparse"][i % 3];
            place(
                stem,
                x,
                z,
                0.68 + (i * 3 % 7) as f32 * 0.062,
                i as f32 * 2.4,
            );
        }
        let verge = (2.8 * u).max(3.65);
        place("conifers/pine_sapling", -verge, 0.8, 0.75, 0.9);
        place("conifers/pine_sapling", 0.9, verge + 1., 0.92, 2.1);
        place("rocks-deadwood/stone_cluster", -verge, 2.1, 0.65, -0.4);
        place("rocks-deadwood/stone_a", -verge, -0.8, 0.58, 0.2);
        place("rocks-deadwood/stone_b", 0.0, verge + 1., 0.8, -0.6);
        place("rocks-deadwood/fallen_log", -0.5, verge + 2., 0.82, -0.5);
        None
    };

    let mut subjects = Vec::new();
    let mut subject = |key: &'static str| {
        let comparison = match plan.mode.as_str() {
            "vorher" => Some(format!("models/bots/{key}.glb")),
            // E240 was a separate authoring candidate, not the live E268 import.
            "e240" => Some(format!("cozy://infrastructure/robots/{key}_lod0.glb")),
            _ => None,
        };
        let models = comparison
            .is_none()
            .then(|| ModelSet::load(&server, key == "grosser_roboter"));
        let root = if let Some(path) = comparison {
            commands.spawn((scene(path), Transform::IDENTITY)).id()
        } else {
            commands
                .spawn((Transform::IDENTITY, Visibility::Hidden))
                .id()
        };
        subjects.push(Subject {
            key,
            root,
            models,
            rig: None,
            meshes: vec![],
        });
    };
    subject(plan.key);
    if plan.mode == "duo" {
        subject("kleiner_roboter");
    }
    let log_file = |name: &str| BufWriter::new(File::create_new(plan.out.join(name)).unwrap());
    let mut lod_log = log_file("lod.csv");
    writeln!(
        lod_log,
        "frame,robot,camera_distance_m,lod0_candidates,lod1_candidates,lod2_candidates"
    )
    .unwrap();
    let jet_log = (plan.mode == "arbeit").then(|| {
        let mut f = log_file("jets.csv");
        writeln!(
            f,
            "frame,robot,outlet,working,visible,origin_error_m,direction_error_rad,x,y,z,dx,dy,dz,tip_height_m,camera_candidate"
        )
        .unwrap();
        f
    });
    let poses = matches!(plan.mode.as_str(), "arbeit" | "anschlag" | "lod").then(|| {
        let mut f = log_file("poses.csv");
        writeln!(f, "frame,robot,node,tx,ty,tz,qx,qy,qz,qw,sx,sy,sz,tread_u").unwrap();
        f
    });
    let mut csv = log_file("shots.csv");
    writeln!(
        csv,
        "file,model,mode,index,time_s,x,y,z,camera_x,camera_y,camera_z,qx,qy,qz,qw"
    )
    .unwrap();
    commands.insert_resource(Session {
        subjects,
        lod_log,
        poses,
        jet_log,
        active: 0,
        beam_pixels: Vec::new(),
        tested: 0,
        faintest: u8::MAX,
        seen: [false; 5],
        applied: false,
        props,
        snow,
        camera,
        planet_sites,
        sun,
        target,
        next: 0,
        waiting: false,
        warmup: None,
        deadline: Instant::now() + Duration::from_secs(150),
        csv,
    });
}

fn sun_pose(low: bool) -> Transform {
    Transform::from_xyz(1., if low { 0.245 } else { 1.17 }, 0.18).looking_at(Vec3::ZERO, Vec3::Y)
}

fn imported(world: &World, e: Entity) -> bool {
    let handle = &world.get::<WorldAssetRoot>(e).unwrap().0;
    let server = world.resource::<AssetServer>();
    assert!(
        !server.load_state(handle.id()).is_failed(),
        "missing import {handle:?}"
    );
    server.is_loaded_with_dependencies(handle.id())
        && world.get::<WorldInstance>(e).is_some_and(|i| {
            world
                .resource::<WorldInstanceSpawner>()
                .instance_is_ready(**i)
        })
}

fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut stack = vec![root];
    let mut result = Vec::new();
    while let Some(e) = stack.pop() {
        result.push(e);
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    result
}

/// Reuse the game's snow deposited on the actual upward faces of each imported tree and rock.
fn coat(world: &mut World, session: &Session) {
    for &(root, stem) in &session.props {
        let style = caps::style(stem, stem.starts_with("conifers/"), 1);
        let at = world.get::<GlobalTransform>(root).unwrap();
        let inverse = at.affine().inverse();
        let mut faces = Vec::new();
        for e in descendants(world, root) {
            if let Some(mesh) = world.get::<Mesh3d>(e) {
                let mesh = world
                    .resource::<Assets<Mesh>>()
                    .get(&mesh.0)
                    .expect("scenery mesh");
                let local = inverse * world.get::<GlobalTransform>(e).unwrap().affine();
                caps::extract(mesh, &local, style, &mut faces);
            }
        }
        let exposed = caps::exposed_faces(faces, style);
        let chosen = caps::choose_faces(&exposed, at, style);
        let surface = caps::surface(&chosen, style.depth, |_, _| 1.);
        if !surface.anchors.is_empty() {
            let mesh = caps::mesh_from_anchors(&surface.anchors, &surface.indices);
            let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
            world.spawn((Mesh3d(handle), MeshMaterial3d(session.snow.clone())));
        }
    }
}

// A fixture supplies camera moves and state transitions only. The rig consumes
// that signal through the same animated joints and beam path used by E268.
fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn cue(t: f32) -> f32 {
    // Smooth displacement curve with two stationary ends, sampled at source
    // frame boundaries. Its derivative never exceeds the configured speed.
    fn ramp(t: f32) -> f32 {
        let v = t.clamp(0., 1.);
        v * v * v * (1. - 0.5 * v) + (t - 1.).max(0.)
    }
    0.32 * (ramp(t - 0.60) - ramp(t - 5.0))
}

fn motion(plan: &Plan, n: usize) -> (Transform, Signal) {
    let dt = 1. / FPS as f32;
    let t = n as f32 * dt;
    let mut s = Signal {
        dt_s: dt,
        travel_m: 0.,
        activity: Activity::Idle,
        confirmed_m2: 0.,
        visible: true,
    };
    if plan.mode == "planet" {
        return (
            Transform::from_translation(planet_review::origin(planet_review::site(n))),
            s,
        );
    }
    if plan.mode != "arbeit" {
        return (Transform::IDENTITY, s);
    }
    // Sample a shallow bend, including its tangent, for the yaw damper.
    // The test input is the displacement between successive recorded poses.
    let path = |t: f32| {
        let d = cue(t.min(6.));
        let end = cue(6.);
        let k = std::f32::consts::PI / end;
        let (sin, cos) = (d * k).sin_cos();
        let angle = -(0.09 * k * sin).atan();
        Transform::from_translation(Vec3::new(0.09 * (1. - cos), 0., -d) * plan.speed)
            .with_rotation(Quat::from_rotation_y(angle))
    };
    let current = path(t);
    let previous = path(n.saturating_sub(1) as f32 * dt);
    s.travel_m = current.translation.distance(previous.translation);
    if (2.0..5.25).contains(&t) {
        s.activity = Activity::Working;
        s.confirmed_m2 = 1.; // Positive test input only. No amount is credited or inferred.
    } else if s.travel_m > 0. {
        s.activity = Activity::Travelling;
    }
    (current, s)
}

fn aim(target: Vec3, azimuth: f32, elevation: f32, distance: f32) -> Transform {
    let arm = Quat::from_rotation_y(-azimuth.to_radians())
        * Quat::from_rotation_x(elevation.to_radians())
        * Vec3::NEG_Z;
    Transform::from_translation(target + arm * distance).looking_at(target, Vec3::Y)
}

fn camera(plan: &Plan, n: usize, at: Vec3) -> (Transform, bool) {
    let u = plan.unit;
    let t = n as f32 / FPS as f32;
    let progress = n as f32 / (plan.count() - 1) as f32;
    let wide = Vec3::new(0., 0.267, -0.14);
    let pivot = Vec3::new(0., 0.235, -0.635);
    let view = |p: Vec3, az, el, r| aim(at + p * u, az, el, r * u);
    match plan.mode.as_str() {
        "arbeit" => {
            // A side approach keeps the socket in view while the head lowers.
            let close = smooth((t - 1.42) / 1.45) * (1. - smooth((t - 4.52) / 1.45));
            let arc = smooth(t / 5.5);
            let near = if plan.large() { 1.27 } else { 1.11 };
            let focus = wide.lerp(
                Vec3::new(if plan.large() { 0.08 } else { 0. }, 0.21, -0.612),
                close,
            );
            (
                view(
                    focus,
                    30. + 23. * close + 18. * arc,
                    17. - 10. * close - 4. * arc,
                    2.24 + (near - 2.24) * close,
                ),
                false,
            )
        }
        "umlauf" => (
            view(
                wide,
                37. + 360. * progress,
                11. + 8. * (t * 1.795).cos(),
                2.34,
            ),
            true,
        ),
        "distanz" => (
            aim(
                wide * u,
                24.,
                12.,
                (2.23 * u).lerp(plan.far(), smooth(progress)),
            ),
            false,
        ),
        "anschlag" => {
            let side = if n % 2 == 0 { 1. } else { -1. };
            let focus = if plan.large() {
                pivot + side * 0.267 * Vec3::X
            } else {
                pivot
            };
            if n < 4 {
                (view(focus, 50. * side, 6., 0.72), false)
            } else {
                (
                    view(
                        pivot,
                        -18. * side,
                        26.,
                        if plan.large() { 1.2 } else { 0.78 },
                    ),
                    false,
                )
            }
        }
        "duo" => (
            aim(
                Vec3::new(0.10, 0.735, -0.94),
                if n == 0 { 21. } else { 8. },
                if n == 0 { 14. } else { 5. },
                6.75,
            ),
            false,
        ),
        _ => {
            // Lens, camera, environment, lighting and model origin are shared
            // by each before/after pair. Do not ground-correct the older mesh.
            let shot = if plan.mode == "lod" { 0 } else { n };
            let pose = match shot {
                0 => view(Vec3::new(0., 0.252, -0.14), 37., 18., 2.035),
                1 => view(pivot, 42., 10., if plan.large() { 1.00 } else { 0.77 }),
                2 => view(Vec3::new(0., 0.258, -0.16), -90., 3., 2.12),
                3 => view(Vec3::new(0., 0.22, 0.01), 143., 17., 2.36),
                4 => view(Vec3::new(0., 0.27, -0.175), -29., 1., 1.98),
                5 => {
                    let focus = wide * u;
                    let eye = focus + Vec3::new(0.47, 0., -0.88) * (1.95 + 1.80 * u);
                    Transform::from_xyz(eye.x, plan.eye, eye.z).looking_at(focus, Vec3::Y)
                }
                6 => aim(wide * u, 24., 10., plan.far()),
                _ => view(
                    Vec3::new(if plan.large() { 0.32 } else { 0.055 }, 0.292, -0.63),
                    64.,
                    11.,
                    0.585,
                ),
            };
            (pose, shot == 4)
        }
    }
}

fn apply(world: &mut World, session: &mut Session, plan: &Plan) {
    let n = session.next;
    let (motion_pose, signal) = motion(plan, n);
    let at = motion_pose.translation;
    let planet = session
        .planet_sites
        .as_ref()
        .map(|sites| sites[planet_review::site(n)].at(n));
    let (pose, low) = match planet {
        Some((camera, _)) => (camera, false),
        None => camera(plan, n, at),
    };
    *world.get_mut::<Transform>(session.camera).unwrap() = pose;
    *world.get_mut::<Transform>(session.sun).unwrap() = sun_pose(low);
    let d = pose.translation.distance(at);
    world
        .get_mut::<DistanceFog>(session.camera)
        .unwrap()
        .falloff = FogFalloff::Linear {
        start: d + plan.unit * if plan.mode == "duo" { 1.55 } else { 1.15 },
        end: d + 15. + plan.unit * 2.7,
    };
    for (i, subject) in session.subjects.iter_mut().enumerate() {
        let body = if plan.mode == "duo" {
            if i == 0 {
                Transform::from_xyz(-0.88, 0., 0.)
            } else {
                Transform::from_xyz(2.04, 0., -1.57).with_rotation(Quat::from_rotation_y(-0.30))
            }
        } else {
            motion_pose
        };
        let old = world.get::<Transform>(subject.root).unwrap().rotation;
        *world.get_mut::<Transform>(subject.root).unwrap() = body;
        let Some(rig) = &mut subject.rig else {
            continue;
        };
        if let Some((_, correction)) = planet {
            let pads = rig.pads().expect("imported wheel anchors");
            for point in plan.planet.as_ref().unwrap().tracks {
                assert!(
                    pads.iter().any(|pad| pad.abs_diff_eq(point, 1e-5)),
                    "configured contact missing from the GLB"
                );
            }
            rig.seat(world, correction).expect("visual track support");
        }
        if signal.travel_m > 0. {
            rig.heading_change((old.inverse() * body.rotation).to_scaled_axis().y);
        }
        let fixed = match plan.mode.as_str() {
            "arbeit" => None,
            "anschlag" => {
                let yaw = robot_visuals::yaw_limit(plan.large());
                let pitch = if n % 4 < 2 {
                    robot_visuals::PITCH_MIN
                } else {
                    robot_visuals::PITCH_MAX
                };
                Some((if n % 2 == 0 { yaw } else { -yaw }, pitch))
            }
            "lod" => {
                rig.set_preview_lod(world, Some(n))
                    .expect("select a single LOD");
                Some((0., -18.))
            }
            "umlauf" => Some((-10., -35.)),
            "duo" => {
                // Both machines keep their full geometry for the scale plate.
                // The smaller one would otherwise straddle the first crossfade.
                rig.set_preview_lod(world, Some(0)).expect("scale plate");
                Some((if i == 0 { -6. } else { 12. }, -14.))
            }
            _ => Some((0., 0.)),
        };
        if let Some((yaw, pitch)) = fixed {
            rig.set_preview_angles(yaw, pitch)
                .expect("mechanical stops");
        }
        if n == 0 || matches!(plan.mode.as_str(), "arbeit" | "anschlag" | "lod") {
            // Mechanical QA compares identical rest poses across levels.
            let step = if fixed.is_some() {
                Signal { dt_s: 0., ..signal }
            } else {
                signal
            };
            rig.update(world, step).expect("presentation signal");
        }
    }
}

fn export_poses(world: &World, s: &mut Session) {
    let Some(file) = &mut s.poses else {
        return;
    };
    let subject = &s.subjects[0];
    let rig = subject.rig.as_ref().unwrap();
    let root = *world.get::<Transform>(subject.root).unwrap();
    let tread = rig.tread_u();
    let n = s.next;
    for (name, pose) in std::iter::once(("Root", root)).chain(rig.pose_samples(world)) {
        let [x, y, z] = pose.translation.to_array();
        let [qx, qy, qz, qw] = pose.rotation.to_array();
        let [sx, sy, sz] = pose.scale.to_array();
        assert!(
            pose.translation.is_finite() && pose.scale.is_finite() && pose.rotation.is_normalized()
        );
        writeln!(
            file,
            "{n},{},{name},{x},{y},{z},{qx},{qy},{qz},{qw},{sx},{sy},{sz},{tread}",
            subject.key
        )
        .unwrap();
    }
}

/// Read the propagated poses after the preparation frame, not during update().
fn verify_jets(world: &World, s: &mut Session, plan: &Plan) {
    let Some(file) = &mut s.jet_log else {
        return;
    };
    let subject = &s.subjects[0];
    let n = s.next;
    let working = motion(plan, n).1.activity == Activity::Working;
    let mut total = 0;
    let view = world.get::<VisibleEntities>(s.camera).unwrap();
    for e in subject.rig.as_ref().unwrap().effect_meshes() {
        if !world
            .get::<Name>(e)
            .is_some_and(|name| name.as_str() == "HeatJet")
        {
            continue;
        }
        let parent = world.get::<ChildOf>(e).expect("jet attachment").parent();
        let name = world.get::<Name>(parent).unwrap().as_str();
        assert!(name.starts_with("HeatOutlet"));
        let visible = world.get::<Visibility>(e) == Some(&Visibility::Inherited);
        let outlet = world.get::<GlobalTransform>(parent).unwrap();
        let jet = world.get::<GlobalTransform>(e).unwrap();
        let axis = |t: &GlobalTransform| t.affine().transform_vector3(Vec3::NEG_Z).normalize();
        let [x, y, z] = outlet.translation().to_array();
        let a = axis(outlet);
        let [dx, dy, dz] = a.to_array();
        if working && dy < -0.92 {
            assert!(visible, "missing jet at full depression, frame {n}, {name}");
        }
        let gap = outlet.translation().distance(jet.translation());
        let candidate = view.iter(TypeId::of::<Mesh3d>()).any(|&v| v == e);
        assert_eq!(candidate, visible, "jet visibility at {n}, {name}");
        let endpoint = jet.transform_point(Vec3::NEG_Z);
        let tip = endpoint.y;
        let angle = if visible {
            let camera = world.get::<Camera>(s.camera).unwrap();
            let eye = world.get::<GlobalTransform>(s.camera).unwrap();
            let point = |t| {
                camera
                    .world_to_viewport(eye, outlet.translation().lerp(endpoint, t))
                    .expect("jet in front of camera")
            };
            let size = camera
                .logical_viewport_size()
                .expect("offscreen dimensions");
            for uv in [point(0.) / size, point(1.) / size] {
                assert!(
                    uv.min_element() > 0.03 && uv.max_element() < 0.97,
                    "jet cropped at {n}, {name}"
                );
            }
            // While the arm lowers, a beam may be much thinner than a pixel.
            // Sample colour once the projected core spans at least two pixels.
            if [Vec3::X, Vec3::Y].into_iter().any(|radial| {
                let edge = jet.transform_point(Vec3::NEG_Z * 0.5 + radial * 0.4);
                camera
                    .world_to_viewport(eye, edge)
                    .unwrap()
                    .distance(point(0.5))
                    >= 1.
            }) {
                s.beam_pixels.push((
                    name.to_owned(),
                    [0.35, 0.50, 0.65].map(|t| point(t).as_uvec2()),
                ));
            }
            let b = axis(jet);
            let angle = a.cross(b).length().atan2(a.dot(b));
            assert!(
                working && gap <= 1e-5 && angle <= 1e-5 && dy < 0. && tip.abs() <= 1e-5,
                "jet mismatch in frame {n} at {name}: gap={gap}, angle={angle}, tip={tip}"
            );
            s.active += 1;
            angle
        } else {
            0.
        };
        let tip = if visible {
            tip.to_string()
        } else {
            String::new()
        };
        writeln!(
            file,
            "{n},{},{name},{working},{visible},{gap},{angle},{x},{y},{z},{dx},{dy},{dz},{tip},{candidate}",
            subject.key
        )
        .unwrap();
        total += 1;
    }
    assert_eq!(total, if plan.large() { 3 } else { 1 });
}

/// Per-camera candidates after culling, separate from the PNG pixel check.
/// A shadow pass can see more objects, so ViewVisibility alone is insufficient.
fn verify_lods(world: &World, s: &mut Session, plan: &Plan) {
    let view = world
        .get::<VisibleEntities>(s.camera)
        .expect("camera visibility");
    let eye = world
        .get::<GlobalTransform>(s.camera)
        .unwrap()
        .translation();
    for subject in &s.subjects {
        let mut count = [0; 3];
        for &(level, e) in &subject.meshes {
            if view.iter(TypeId::of::<Mesh3d>()).any(|&v| v == e) {
                count[level] += 1;
            }
        }
        let [a, b, c] = count;
        let d = eye.distance(
            world
                .get::<GlobalTransform>(subject.root)
                .unwrap()
                .translation(),
        );
        writeln!(s.lod_log, "{},{},{d},{a},{b},{c}", s.next, subject.key).unwrap();
        assert!(
            a + b + c > 0 && (a == 0 || c == 0),
            "LOD gap or non-neighbour overlap {count:?}"
        );
        if plan.mode == "lod" {
            assert_eq!(count[s.next], a + b + c);
        }
        s.seen[match (a > 0, b > 0, c > 0) {
            (true, false, false) => 0,
            (true, true, false) => 1,
            (false, true, false) => 2,
            (false, true, true) => 3,
            (false, false, true) => 4,
            _ => unreachable!(),
        }] = true;
    }
}

/// Real screen positions between the two eye pivots. Even when only a
/// machine's privately owned tread and status materials render, its camera
/// candidates and shadow can still look complete. Probe the display itself.
fn displays(world: &World, s: &Session, plan: &Plan) -> Vec<(&'static str, Vec2, Vec2)> {
    let eye = world.get::<GlobalTransform>(s.camera).unwrap();
    let camera = world.get::<Camera>(s.camera).unwrap();
    let front = match plan.mode.as_str() {
        "duo" | "lod" | "distanz" => true,
        "planet" => matches!(s.next, 0 | 2),
        "nachher" => matches!(s.next, 0 | 4 | 5 | 6),
        "arbeit" => s.next == 0 || s.next + 1 == plan.count(),
        "umlauf" => eye.translation().normalize().dot(Vec3::NEG_Z) > 0.78,
        _ => false,
    };
    if !front {
        return vec![];
    }
    s.subjects
        .iter()
        .map(|subject| {
            let poses = subject.rig.as_ref().unwrap().pose_samples(world);
            let at = |name| {
                poses
                    .iter()
                    .find(|(k, _)| *k == name)
                    .expect("display rig")
                    .1
            };
            let instance = world
                .get::<Children>(subject.root)
                .unwrap()
                .iter()
                .find(|&e| world.get::<WorldAssetRoot>(e).is_some())
                .expect("robot instance");
            let root = world.get::<GlobalTransform>(instance).unwrap();
            let body = at("BodySpring");
            let pixel = |name| {
                let p = root.transform_point(body.transform_point(at(name).translation));
                camera
                    .world_to_viewport(eye, p)
                    .expect("display projection")
            };
            (subject.key, pixel("Blink_L"), pixel("Blink_R"))
        })
        .collect()
}

fn update(world: &mut World) {
    world.resource_scope(|world, mut s: Mut<Session>| {
        let plan = world.resource::<Plan>().clone();
        if s.next == plan.count() {
            s.csv.flush().unwrap();
            s.lod_log.flush().unwrap();
            if let Some(log) = &mut s.poses {
                log.flush().unwrap();
            }
            if let Some(log) = &mut s.jet_log {
                log.flush().unwrap();
            }
            if plan.mode == "distanz" {
                assert_eq!(s.seen, [true; 5], "missed LOD band");
            }
            if plan.mode == "arbeit" {
                assert!(
                    s.tested >= 2 * FPS as usize * if plan.large() { 3 } else { 1 },
                    "missing active jets"
                );
            }
            println!(
                "ROBOT_REVIEW_COMPLETE {} {} frames={} visible_jet_samples={} pixel_tests={} min_jet_red_minus_blue={:?} lod={:?}",
                plan.key, plan.mode, s.next, s.active, s.tested, (s.tested > 0).then_some(s.faintest), s.seen
            );
            world.write_message(AppExit::Success);
            return;
        }
        assert!(
            Instant::now() < s.deadline,
            "capture timeout at frame {}",
            s.next
        );
        if s.waiting {
            return;
        }
        if s.warmup.is_none() {
            if !s.subjects.iter_mut().all(|subject| subject.prepare(world))
                || !s.props.iter().all(|(e, _)| imported(world, *e))
            {
                return;
            }
            let snow = world
                .resource::<Assets<StandardMaterial>>()
                .get(&s.snow)
                .unwrap();
            let server = world.resource::<AssetServer>();
            if [
                &snow.base_color_texture,
                &snow.normal_map_texture,
                &snow.metallic_roughness_texture,
            ]
            .into_iter()
            .any(|h| !server.is_loaded_with_dependencies(h.as_ref().unwrap().id()))
            {
                return;
            }
            coat(world, &s);
            s.warmup = Some(48);
        }
        // Separate the animation step, transform propagation and screenshot
        // readback. A slow GPU or disk cannot inject duplicate animation ticks.
        if !s.applied {
            apply(world, &mut s, &plan);
            s.applied = true;
            return;
        }
        if let Some(left) = s.warmup.as_mut()
            && *left > 0
        {
            *left -= 1;
            return;
        }
        verify_lods(world, &mut s, &plan);
        if let Some(sites)=&s.planet_sites {
            let expected=sites[planet_review::site(s.next)].at(s.next).1;
            let mut count=0;
            for child in world.get::<Children>(s.subjects[0].root).unwrap().iter() {
                if world.get::<WorldAssetRoot>(child).is_some() {
                    assert_eq!(*world.get::<Transform>(child).unwrap(),expected);
                    count+=1;
                }
            }
            assert_eq!(count,3,"all LODs must follow the same contact plane");
        }
        verify_jets(world, &mut s, &plan);
        export_poses(world, &mut s);
        let screens = displays(world, &s, &plan);
        let n = s.next;
        let path = plan.out.join(plan.filename(n));
        let (width, height) = (plan.width, plan.height);
        let pose = world.get::<Transform>(s.camera).unwrap();
        let at = world
            .get::<Transform>(s.subjects[0].root)
            .unwrap()
            .translation;
        let [x, y, z] = pose.translation.to_array();
        let [qx, qy, qz, qw] = pose.rotation.to_array();
        let t = n as f32 / FPS as f32;
        writeln!(
            s.csv,
            "{},{},{},{n},{t},{},{},{},{x},{y},{z},{qx},{qy},{qz},{qw}",
            path.file_name().unwrap().to_string_lossy(),
            plan.key,
            plan.mode,
            at.x,
            at.y,
            at.z
        )
        .unwrap();
        s.waiting = true;
        world.spawn(Screenshot::image(s.target.clone())).observe(
            move |event: On<ScreenshotCaptured>, mut s: ResMut<Session>| {
                assert_eq!(n, s.next);
                let im = &event.image;
                assert_eq!((im.width(), im.height()), (width, height));
                let rgb = im
                    .clone()
                    .try_into_dynamic()
                    .expect("readable RGBA")
                    .to_rgb8();
                let (lo, hi) = rgb
                    .as_raw()
                    .chunks_exact(3)
                    .step_by(101)
                    .map(|p| p[1])
                    .fold((255u8, 0u8), |(lo, hi), v| (lo.min(v), hi.max(v)));
                assert!(hi.saturating_sub(lo) > 24, "empty target in frame {n}");
                for &(key, left, right) in &screens {
                    let mut blue = 0;
                    let span = left.distance(right);
                    for i in -5..=5 {
                        for j in -3..=3 {
                            let p = left.lerp(right, 0.5 + i as f32 * 0.06)
                                + Vec2::Y * span * j as f32 * 0.075;
                            assert!(p.min_element() >= 0. && p.x < width as f32 && p.y < height as f32);
                            let [r, g, b] = rgb.get_pixel(p.x as u32, p.y as u32).0;
                            if r < 100 && g < 145 && b.saturating_sub(r) >= 18 {
                                blue += 1;
                            }
                        }
                    }
                    assert!(blue >= 24, "missing screen {key} at {n}, blue pixels={blue}/77");
                }
                // In this fixture each warm beam is silhouetted against cool
                // snow. Require two actual orange samples on every axis. This
                // catches GPU omissions invisible to CPU culling.
                for (outlet, points) in std::mem::take(&mut s.beam_pixels) {
                    let mut warmth = points.map(|p| {
                        let [r, _, b] = rgb.get_pixel(p.x, p.y).0;
                        r.saturating_sub(b)
                    });
                    warmth.sort_unstable();
                    assert!(
                        warmth[1] > 12,
                        "missing jet pixels at frame {n}, {outlet}: {warmth:?}"
                    );
                    s.tested += 1;
                    s.faintest = s.faintest.min(warmth[1]);
                }
                rgb.save(&path).expect("write lossless frame");
                s.next += 1;
                s.waiting = false;
                s.applied = false;
                s.deadline = Instant::now() + Duration::from_secs(60);
                s.warmup = Some(0);
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plans(mode: &str) -> [Plan; 2] {
        [("kleiner_roboter", 1.), ("grosser_roboter", 3.)].map(|(key, unit)| Plan {
            key,
            unit,
            mode: mode.into(),
            out: PathBuf::new(),
            width: 1280,
            height: 720,
            speed: 1.,
            eye: 1.7,
            planet: None,
        })
    }

    #[test]
    fn same_camera_for_each_pair() {
        for before in plans("vorher") {
            let after = Plan {
                mode: "nachher".into(),
                ..before.clone()
            };
            assert_eq!(before.count(), after.count());
            for n in 0..before.count() {
                assert_eq!(
                    camera(&before, n, Vec3::ZERO),
                    camera(&after, n, Vec3::ZERO)
                );
            }
        }
    }

    #[test]
    fn camera_path_crosses_both_fades() {
        for plan in plans("distanz") {
            let ranges = robot_visuals::bands(plan.large());
            let mut bands = Vec::new();
            for n in 0..plan.count() {
                let d = camera(&plan, n, Vec3::ZERO).0.translation.length();
                let mask = ranges.iter().enumerate().fold(0, |mask, (i, range)| {
                    mask | if range.is_visible_at_all(d) {
                        1 << i
                    } else {
                        0
                    }
                });
                if bands.last() != Some(&mask) {
                    bands.push(mask);
                }
            }
            assert_eq!(bands, [1, 3, 2, 6, 4]);
        }
    }

    #[test]
    fn motion_slate() {
        for plan in plans("arbeit") {
            let mut last = Vec3::ZERO;
            let mut work = 0;
            for n in 0..plan.count() {
                let (pose, s) = motion(&plan, n);
                let p = pose.translation;
                assert!(
                    s.travel_m <= plan.speed * s.dt_s
                        && (last.distance(p) - s.travel_m).abs() < 1e-6
                );
                if s.activity == Activity::Working {
                    assert!(s.travel_m > 0. && s.confirmed_m2 > 0.);
                    work += 1;
                }
                if s.travel_m > 1e-4 {
                    assert!((p - last).normalize().dot(pose.rotation * Vec3::NEG_Z) > 0.999);
                }
                let (cam, _) = camera(&plan, n, p);
                assert!(cam.translation.y > 0. && cam.rotation.is_normalized());
                last = p;
            }
            assert_eq!(work, 78);
        }
    }
}
