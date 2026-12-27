//! E177 standalone native reference stage. Existing aim/primary effect functions
//! are reproduced as visual fixtures only; no gameplay or actual host simulation.
#[path = "../src/studio/metrics/mod.rs"]
mod metrics;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/studio/visor/mod.rs"]
mod visor;
use bevy::{
    app::AppExit,
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::DiagnosticsStore,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    math::Affine2,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::*;
use metrics::{MetricsFrame, MetricsGpuTimer, MetricsPlugin, MetricsSettings, MetricsSystems};
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};
use visor::*;
const EYE: Vec3 = Vec3::new(0., 1.36, 0.12);
const CONTACT: Vec3 = Vec3::new(0., 0.981222, -0.479732);
const BURNER_GRIP: Vec3 = Vec3::new(0.29, 1.07, -0.32);
const SHOTS: [(&str, f32); 12] = [
    ("idle", 0.60),
    ("primary", 1.14),
    ("terminal", 1.72),
    ("frost", 2.69),
    ("burner", 3.28),
    ("explosion", 4.18),
    ("before_vehicle", 5.11),
    ("vehicle_settled", 5.67),
    ("menu_settled", 6.79),
    ("camera_disabled", 7.72),
    ("frost_disabled", 8.42),
    ("final_clear", 8.96),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    On,
    Off,
    Reduced,
}
#[derive(Resource)]
struct Fixture {
    mode: Mode,
    output: PathBuf,
    film: bool,
    ready: u32,
    expected: u32,
    start: Option<f64>,
    phase: f32,
    next_event: usize,
    next_shot: usize,
    last_breath: f32,
    last_burner: f32,
    last_blast: f32,
    context: ViewContext,
    frames: Vec<String>,
    last_film: f32,
    film_frames: u32,
    finished: bool,
}
impl Fixture {
    fn active(&self) -> bool {
        self.start.is_some() && !self.finished
    }
}
#[derive(Resource)]
struct IceTargetMaterial(Handle<StandardMaterial>);
#[derive(Component)]
struct IceTarget;
#[derive(Component)]
struct GripHand;
#[derive(Component)]
struct DemoCamera;
#[derive(Component)]
struct Primary(usize);
#[derive(Component)]
struct BurnerModel;
#[derive(Component)]
struct BurnerFlame;
#[derive(Component)]
struct BlastFog;
#[derive(Component)]
struct BlastLight;
#[derive(Component)]
struct DemoPhase;
fn base_pose() -> Transform {
    Transform::from_translation(EYE).looking_at(CONTACT, Vec3::Y)
}
fn tool_pose() -> Transform {
    let direction = (CONTACT - BURNER_GRIP).normalize();
    Transform::from_translation(BURNER_GRIP)
        .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, direction))
}
fn main() -> AppExit {
    let mut a = std::env::args().skip(1);
    let mode = match a.next().as_deref() {
        Some("on") => Mode::On,
        Some("off") => Mode::Off,
        Some("reduced") => Mode::Reduced,
        _ => panic!("mode must be on|off|reduced"),
    };
    let output = PathBuf::from(a.next().expect("new output folder"));
    let size = a.next().unwrap_or("1280x720".to_owned());
    let (w, h) = size.split_once('x').unwrap();
    let resolution = (w.parse().unwrap(), h.parse().unwrap());
    let film = a.any(|x| x == "--film");
    std::fs::create_dir(&output).expect("fresh output folder");
    if film {
        std::fs::create_dir(output.join("sequence")).unwrap();
    }
    let root = std::env::current_dir().unwrap().join("assets");
    App::new()
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.60, 0.78, 0.94),
            brightness: 450.,
            ..default()
        })
        .insert_resource(Fixture {
            mode,
            output,
            film,
            ready: 0,
            expected: 0,
            start: None,
            phase: 0.,
            next_event: 0,
            next_shot: 0,
            last_breath: -100.,
            last_burner: -100.,
            last_blast: -100.,
            context: ViewContext::Menu,
            frames: Vec::new(),
            last_film: -1.,
            film_frames: 0,
            finished: false,
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet E177 / Visier".into(),
                        resolution: WindowResolution::new(resolution.0, resolution.1)
                            .with_scale_factor_override(1.),
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                })
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins((
            UiLunexPlugins,
            MetricsPlugin,
            MetricsGpuTimer,
            StudioSkyPlugin,
            VisorPlugin,
        ))
        .insert_resource(MetricsSettings {
            visible: false,
            scale: 1.,
        })
        .insert_resource(SkyPresentation {
            enabled: true,
            input: SkyInput {
                sun_elevation_deg: 27.,
                sun_azimuth_deg: 135.,
                day_phase: 0.43,
                clarity: 0.80,
                aurora_intensity: 0.,
                ..default()
            },
            ..default()
        })
        .insert_resource(match mode {
            Mode::On => VisorSettings::default(),
            Mode::Reduced => VisorSettings {
                reduced_motion: true,
                ..default()
            },
            Mode::Off => VisorSettings {
                frost: false,
                camera_reaction: false,
                residue: false,
                ..default()
            },
        })
        .add_systems(Startup, setup)
        .add_systems(Update, drive.before(VisorSystems::Advance))
        .add_systems(Update, render_base.after(VisorSystems::Draw))
        .add_systems(
            Update,
            record.after(render_base).after(MetricsSystems::Sample),
        )
        .run()
}
fn asset(
    commands: &mut Commands,
    server: &AssetServer,
    fixture: &mut Fixture,
    path: &str,
    t: Transform,
    burner: bool,
) {
    let mut ent = commands.spawn((
        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned()))),
        t,
    ));
    if burner {
        ent.insert((BurnerModel, Visibility::Hidden));
    }
    if path == "models/player/hand_r.glb" {
        ent.insert(GripHand);
    }
    if path == "nature/models/stone_a.glb" {
        ent.insert(IceTarget);
    }
    ent.observe(
        |event: On<WorldInstanceReady>,
         mut f: ResMut<Fixture>,
         targets: Query<(), With<IceTarget>>,
         hand: Query<(), With<GripHand>>,
         mut joints: Query<(&Name, &mut Transform)>,
         children: Query<&Children>,
         mut surfaces: Query<&mut MeshMaterial3d<StandardMaterial>>,
         ice: Res<IceTargetMaterial>| {
            if targets.get(event.entity).is_ok() {
                for child in children.iter_descendants(event.entity) {
                    if let Ok(mut mat) = surfaces.get_mut(child) {
                        mat.0 = ice.0.clone();
                    }
                }
            }
            if hand.get(event.entity).is_ok() {
                for child in children.iter_descendants(event.entity) {
                    if let Ok((name, mut t)) = joints.get_mut(child) {
                        if name.as_str().starts_with("Joint_Finger_") {
                            t.rotation =
                                Quat::from_rotation_y(if name.as_str().ends_with("_Tip") {
                                    -0.52 * 0.76
                                } else {
                                    -0.52
                                });
                        }
                    }
                }
            }
            f.ready += 1;
        },
    );
    fixture.expected += 1;
}
fn primary_card() -> Mesh {
    // Exact existing primary visual ring profile from tools/breath.rs; not a new aim ray.
    let rings = [(0., 0.82), (0.28, 0.70), (0.63, 0.30), (1., 0.)];
    let mut pos = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut idx = Vec::new();
    for (r, (radius, alpha)) in rings.into_iter().enumerate() {
        for n in 0..20 {
            let a = std::f32::consts::TAU * n as f32 / 20.;
            pos.push([a.cos() * radius, a.sin() * radius, 0.]);
            normals.push([0., 0., 1.]);
            colors.push([1., 1., 1., alpha]);
            if r > 0 {
                let b = ((r - 1) * 20 + n) as u32;
                let next = ((r - 1) * 20 + (n + 1) % 20) as u32;
                idx.extend([b, b + 20, next, b + 20, next + 20, next]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(idx))
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut f: ResMut<Fixture>,
) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Tonemapping::AgX,
        DemoCamera,
        RenderLayers::default().with(sky::SKY_LAYER),
        base_pose(),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 17_000.,
            color: Color::srgb(1., 0.88, 0.75),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(7., 10., 4.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let ice_handle = |kind: &str, srgb: bool| -> Handle<Image> {
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("nature/textures/ice_{kind}.ktx2"))
    };
    let ice_color = ice_handle("color", true);
    let ice_normal = ice_handle("normal", false);
    let ground = mats.add(StandardMaterial {
        base_color: Color::srgb(0.79, 0.89, 0.95),
        base_color_texture: Some(ice_color.clone()),
        perceptual_roughness: 0.66,
        uv_transform: Affine2::from_scale(Vec2::splat(35.)),
        ..default()
    });
    // Native original rock topology, with the original project ice material;
    // a display-only frost-covered test boulder, never changes gameplay material.
    let ice = mats.add(StandardMaterial {
        base_color: Color::srgb(0.63, 0.83, 0.95),
        base_color_texture: Some(ice_color),
        normal_map_texture: Some(ice_normal),
        perceptual_roughness: 0.34,
        reflectance: 0.49,
        ..default()
    });
    commands.insert_resource(IceTargetMaterial(ice));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(110., 110.))),
        MeshMaterial3d(ground),
        Transform::from_xyz(0., -0.015, -10.),
    ));
    // Authentic local rock and conifers, no synthetic event footage.
    asset(
        &mut commands,
        &server,
        &mut f,
        "nature/models/stone_a.glb",
        Transform::from_xyz(0.07, 0.116, -0.77).with_scale(Vec3::new(0.88, 1.10, 0.90)),
        false,
    );
    for (i, (x, z)) in [
        (-4.3, -9.),
        (-3., -17.),
        (3.9, -8.),
        (7., -17.),
        (-9., -21.),
        (11., -24.),
    ]
    .into_iter()
    .enumerate()
    {
        asset(
            &mut commands,
            &server,
            &mut f,
            if i % 2 == 0 {
                "nature/models/pine_b.glb"
            } else {
                "nature/models/pine_a.glb"
            },
            Transform::from_xyz(x, 0., z).with_rotation(Quat::from_rotation_y(i as f32 * 1.35)),
            false,
        );
    }
    asset(
        &mut commands,
        &server,
        &mut f,
        "nature/models/stone_cluster.glb",
        Transform::from_xyz(-3., 0., -7.),
        false,
    );
    asset(
        &mut commands,
        &server,
        &mut f,
        "models/early/bunsenbrenner.glb",
        tool_pose(),
        true,
    );
    asset(
        &mut commands,
        &server,
        &mut f,
        "models/player/hand_r.glb",
        {
            let mut p = tool_pose();
            p.translation += p.rotation * Vec3::new(0.039, -0.035, -0.008);
            p
        },
        true,
    );
    let primary = meshes.add(primary_card());
    for i in 0..3 {
        let mat = mats.add(StandardMaterial {
            base_color: Color::NONE,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Primary(i),
            Mesh3d(primary.clone()),
            MeshMaterial3d(mat),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
    let flame = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(server.load("studio/e177/burner_reference.png")),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        BurnerFlame,
        Mesh3d(meshes.add(Rectangle::new(1., 1.))),
        MeshMaterial3d(flame),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));
    let blast = mats.add(StandardMaterial {
        base_color: Color::NONE,
        base_color_texture: Some(server.load("studio/e177/steam.png")),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        BlastFog,
        Mesh3d(meshes.add(Rectangle::new(1., 1.))),
        MeshMaterial3d(blast),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));
    commands.spawn((
        BlastLight,
        PointLight {
            intensity: 0.,
            color: Color::srgb(1., 0.5, 0.20),
            range: 2.,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(CONTACT + Vec3::Z * 0.12),
    ));
    let mono: Handle<Font> = server.load("fonts/FiraMono-Medium.ttf");
    let bold: Handle<Font> = server.load("fonts/FiraSans-Bold.ttf");
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14),
                left: px(14),
                padding: UiRect::all(px(14)),
                width: px(240),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(Color::srgba(0.028, 0.063, 0.094, 0.92)),
            GlobalZIndex(5),
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                Text::new("EISPLANET  /  TESTFELD"),
                TextFont::from_font_size(15.).with_font(bold.clone()),
                TextColor(Color::srgb(0.50, 0.86, 0.96)),
                Pickable::IGNORE,
            ));
            c.spawn((
                Text::new("KONTAKT / BEST\u{00c4}TIGT"),
                TextFont::from_font_size(13.).with_font(mono.clone()),
                TextColor(Color::WHITE),
                Pickable::IGNORE,
            ));
            c.spawn((
                Text::new("BEREIT"),
                DemoPhase,
                TextFont::from_font_size(13.).with_font(mono.clone()),
                TextColor(Color::srgb(1., 0.69, 0.34)),
                Pickable::IGNORE,
            ));
        });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(14),
                right: px(14),
                padding: UiRect::all(px(12)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.028, 0.063, 0.094, 0.92)),
            GlobalZIndex(5),
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                Text::new("VISIER  /  TESTANSICHT"),
                TextFont::from_font_size(13.).with_font(mono.clone()),
                TextColor(Color::WHITE),
                Pickable::IGNORE,
            ));
        });
    // Reticle stays on the exact same pixels in every state and does not rotate.
    for (x, y, w, h) in [
        (-9., -1., 6., 2.),
        (3., -1., 6., 2.),
        (-1., -9., 2., 6.),
        (-1., 3., 2., 6.),
    ] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                margin: UiRect {
                    left: px(x),
                    top: px(y),
                    ..default()
                },
                width: px(w),
                height: px(h),
                ..default()
            },
            BackgroundColor(Color::srgb(0.25, 1., 0.88)),
            GlobalZIndex(10),
            Pickable::IGNORE,
        ));
    }
}
const EVENTS: [(f32, u8); 15] = [
    (0.85, 0),
    (1.85, 0),
    (3.02, 1),
    (4.12, 2),
    (4.90, 0),
    (5.20, 3),
    (5.75, 4),
    (6., 0),
    (6.32, 5),
    (6.92, 4),
    (7.20, 0),
    (7.55, 6),
    (7.65, 2),
    (8.20, 7),
    (8.35, 2),
];
fn drive(
    time: Res<Time<Real>>,
    mut f: ResMut<Fixture>,
    mut input: ResMut<VisorInput>,
    mut settings: ResMut<VisorSettings>,
    mut exit: MessageWriter<AppExit>,
) {
    if f.ready != f.expected || f.expected == 0 {
        if time.elapsed_secs() > 55. {
            exit.write(AppExit::error());
        }
        return;
    }
    let now = time.elapsed_secs_f64();
    if f.start.is_none() {
        f.start = Some(now + 0.35);
        input.reset_epoch(177, Some(0));
        input.context(ViewContext::OnFoot);
        input.viewer(Some(EYE));
        f.context = ViewContext::OnFoot;
        info!("E177_NATIVE mode={:?} loaded={}", f.mode, f.ready);
    }
    let t = (now - f.start.unwrap()) as f32;
    if t < 0. || f.finished {
        return;
    }
    f.phase = t;
    while f.next_event < EVENTS.len() && t >= EVENTS[f.next_event].0 {
        let (scheduled, act) = EVENTS[f.next_event];
        let seq = f.next_event as u64 + 1;
        f.next_event += 1;
        match act {
            0 | 1 | 2 => {
                let kind = match act {
                    0 => {
                        f.last_breath = scheduled;
                        ConfirmedKind::Breath
                    }
                    1 => {
                        f.last_burner = scheduled;
                        ConfirmedKind::Burner
                    }
                    _ => {
                        f.last_blast = scheduled;
                        ConfirmedKind::NearbyExplosion
                    }
                };
                let p = if act == 2 {
                    CONTACT + Vec3::new(-0.17, 0.03, -0.05)
                } else {
                    CONTACT
                };
                let accepted = input.submit(ConfirmedPresentation {
                    epoch: 177,
                    sequence: seq,
                    kind,
                    contact: p,
                    radial_up: Vec3::Y,
                    strength: 1.,
                    viewer_distance_m: 1.0,
                });
                assert!(accepted);
                info!("E177_CONFIRMED {:?} seq={} actual_t={:0.3}", kind, seq, t);
            }
            3 => {
                f.context = ViewContext::Vehicle;
                input.context(f.context);
                f.last_breath = -100.;
            }
            4 => {
                f.context = ViewContext::OnFoot;
                input.context(f.context);
            }
            5 => {
                f.context = ViewContext::Menu;
                input.context(f.context);
                f.last_breath = -100.;
            }
            6 => {
                settings.camera_reaction = false;
            }
            7 => {
                if f.mode != Mode::Off {
                    settings.camera_reaction = true;
                    settings.frost = false;
                }
            }
            _ => {}
        }
    }
}
fn render_base(
    f: Res<Fixture>,
    feedback: Res<VisorFrame>,
    mut camera: Query<
        &mut Transform,
        (
            With<DemoCamera>,
            Without<Primary>,
            Without<BurnerFlame>,
            Without<BlastFog>,
        ),
    >,
    mut primary: Query<
        (
            &Primary,
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (
            Without<DemoCamera>,
            Without<BurnerFlame>,
            Without<BlastFog>,
            Without<BurnerModel>,
        ),
    >,
    mut burner: Query<
        &mut Visibility,
        (
            With<BurnerModel>,
            Without<Primary>,
            Without<BurnerFlame>,
            Without<BlastFog>,
        ),
    >,
    mut flame: Query<
        (&mut Transform, &mut Visibility),
        (
            With<BurnerFlame>,
            Without<Primary>,
            Without<BlastFog>,
            Without<DemoCamera>,
            Without<BurnerModel>,
        ),
    >,
    mut blast: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (
            With<BlastFog>,
            Without<Primary>,
            Without<BurnerFlame>,
            Without<DemoCamera>,
            Without<BurnerModel>,
        ),
    >,
    mut light: Query<&mut PointLight, With<BlastLight>>,
    mut phase: Query<&mut Text, With<DemoPhase>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !f.active() {
        return;
    }
    let t = f.phase;
    if let Ok(mut c) = camera.single_mut() {
        *c = feedback.render_copy(base_pose());
    }
    let mouth = EYE + Vec3::new(0., -0.11, -0.18);
    for (Primary(i), mut tr, mut vis, mat) in &mut primary {
        let age = t - f.last_breath - *i as f32 * 0.055;
        if !(0. ..0.60).contains(&age)
            || f.context != ViewContext::OnFoot
            || (f.mode == Mode::Reduced && *i != 0)
        {
            *vis = Visibility::Hidden;
            continue;
        }
        let p = age / 0.60;
        let advance = if f.mode == Mode::Reduced {
            1.
        } else {
            (p * 3.2).min(1.)
        };
        tr.translation = mouth.lerp(
            CONTACT + (EYE - CONTACT).normalize() * 0.022 + Vec3::Y * 0.02,
            advance,
        ) + Vec3::Y * 0.06 * p;
        tr.rotation = Quat::from_rotation_arc(Vec3::Z, (EYE - tr.translation).normalize_or_zero());
        let size = 0.118 * (0.32 + 0.7 * p);
        tr.scale = Vec3::new(size * 1.18, size * 0.86, size);
        *vis = Visibility::Visible;
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.base_color = Color::srgb(0.9, 0.97, 1.)
                .with_alpha((if f.mode == Mode::Reduced { 0.25 } else { 0.38 }) * (1. - p));
        }
    }
    let b = t - f.last_burner;
    for mut vis in &mut burner {
        *vis = if (0. ..0.52).contains(&b) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if let Ok((mut tr, mut vis)) = flame.single_mut() {
        if (0. ..0.46).contains(&b) {
            let pose = tool_pose();
            let nozzle = pose.translation + pose.rotation * Vec3::new(0., 0.045, -0.2);
            let target = CONTACT + (EYE - CONTACT).normalize() * 0.015;
            let delta = target - nozzle;
            let right = delta.normalize();
            let center = nozzle + delta * 0.5;
            let eye = (EYE - center).normalize();
            let normal = (eye - right * right.dot(eye)).normalize();
            let up = normal.cross(right).normalize();
            tr.translation = center;
            tr.rotation = Quat::from_mat3(&Mat3::from_cols(right, up, normal));
            tr.scale = Vec3::new(delta.length(), 0.105 + 0.009 * (b * 32.).sin(), 1.);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }
    let age = t - f.last_blast;
    if let Ok((mut tr, mut vis, m)) = blast.single_mut() {
        if (0. ..0.55).contains(&age) {
            let p = age / 0.55;
            tr.translation = CONTACT + Vec3::new(-0.18, 0.10 + 0.10 * p, 0.14);
            tr.rotation = Quat::from_rotation_arc(Vec3::Z, (EYE - tr.translation).normalize());
            tr.scale = Vec3::splat(0.21 + 0.24 * p);
            *vis = Visibility::Visible;
            if let Some(mut mat) = materials.get_mut(&m.0) {
                mat.base_color = Color::srgba(0.98, 0.65, 0.26, 0.52 * (1. - p));
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if let Ok(mut l) = light.single_mut() {
        l.intensity = if (0. ..0.24).contains(&age) {
            150. * (1. - age / 0.24)
        } else {
            0.
        };
    }
    let label = if f.context == ViewContext::Vehicle {
        "FAHRZEUG / VISIER AUS"
    } else if f.context == ViewContext::Menu {
        "MEN\u{00dc} / VISIER AUS"
    } else if b < 0.6 {
        "BRENNER / WARM"
    } else if age < 0.6 {
        "NAHER IMPULS"
    } else if t - f.last_breath < 1.4 {
        "ATEM / DAMPF"
    } else {
        "BEREIT"
    };
    for mut x in &mut phase {
        if x.0 != label {
            x.0 = label.into();
        }
    }
}
fn record(
    mut commands: Commands,
    time: Res<Time<Real>>,
    metrics: Res<MetricsFrame>,
    store: Res<DiagnosticsStore>,
    feedback: Res<VisorFrame>,
    settings: Res<VisorSettings>,
    mut f: ResMut<Fixture>,
    camera: Query<&Transform, With<DemoCamera>>,
    mut last_gpu: Local<Option<std::time::Instant>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !f.active() {
        return;
    }
    let start = f.start.unwrap();
    if time.elapsed_secs_f64() < start {
        return;
    }
    let t = f.phase;
    if let Ok(c) = camera.single() {
        let orig = base_pose();
        let aim = (c.rotation * Vec3::NEG_Z - orig.rotation * Vec3::NEG_Z).length();
        let drift = (c.translation - orig.translation).length();
        let gpu = store
            .iter()
            .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
            .and_then(|d| d.measurement())
            .and_then(|m| {
                if *last_gpu == Some(m.time) {
                    None
                } else {
                    *last_gpu = Some(m.time);
                    (m.value.is_finite() && m.value > 0.).then_some(m.value)
                }
            });
        if let Some(dt) = metrics.frame_ms {
            let context = f.context;
            f.frames.push(format!(
                "{t:0.6},{dt:0.5},{:0.5},{:0.7},{},{},{aim:0.9},{drift:0.9},{:?},{},{},{},{},{}",
                feedback.frost_alpha,
                feedback.roll_rad,
                feedback.visible_residue,
                feedback.queued_residue,
                context,
                settings.frost,
                settings.camera_reaction,
                settings.reduced_motion,
                settings.residue,
                gpu.map(|x| format!("{x:0.5}")).unwrap_or_default()
            ));
        }
    }
    if f.next_shot < SHOTS.len() && t >= SHOTS[f.next_shot].1 {
        let (n, _) = SHOTS[f.next_shot];
        f.next_shot += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(f.output.join(format!("{n}.png"))));
        info!(
            "E177_CAPTURE {} at {:0.4} frost={:0.4} roll={:0.6} residue={}",
            n, t, feedback.frost_alpha, feedback.roll_rad, feedback.visible_residue
        );
    }
    if f.film && t >= f.last_film + 1. / 15. && t < 9.0 {
        let idx = f.film_frames;
        f.film_frames += 1;
        f.last_film = t;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(
                f.output
                    .join("sequence")
                    .join(format!("{idx:04}-{:0.0}.png", t * 1000.)),
            ));
    }
    if t > 9.55 && f.next_shot == SHOTS.len() {
        let mut file = BufWriter::new(File::create_new(f.output.join("samples.csv")).unwrap());
        writeln!(file,"time_s,frame_ms,frost_alpha,roll_rad,residue_visible,residue_queued,aim_delta,position_delta,context,frost_enabled,camera_enabled,reduced,residue_enabled,gpu_fresh_ms").unwrap();
        for row in &f.frames {
            writeln!(file, "{row}").unwrap();
        }
        f.finished = true;
        info!(
            "E177_DONE mode={:?} native_frames={} film={} imported={}",
            f.mode,
            f.frames.len(),
            f.film_frames,
            f.ready
        );
        exit.write(AppExit::Success);
    }
}
