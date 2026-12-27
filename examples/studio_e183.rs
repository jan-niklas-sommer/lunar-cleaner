//! E183 native local photo-mode example (no gameplay registration).
#[path = "../src/studio/display/mod.rs"]
mod display;
#[path = "../src/studio/nature/mod.rs"]
mod nature;
#[path = "../src/studio/photo/mod.rs"]
mod photo;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
use bevy::{
    app::AppExit,
    asset::{AssetId, AssetPlugin, RenderAssetUsages},
    camera::{Exposure, Hdr, PerspectiveProjection, RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    ecs::hierarchy::ChildSpawnerCommands,
    gltf::{GltfAssetLabel, GltfMaterialName},
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::AccumulatedMouseMotion,
    },
    input_focus::{FocusCause, InputFocus},
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::{
            ColorGrading, ColorGradingGlobal,
            screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
        },
    },
    ui::{InteractionDisabled, UiTargetCamera},
    ui_widgets::{Activate, Button},
    window::{PresentMode, PrimaryWindow, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiLunexPlugins, UiSystems};
use nature::{NatureLibrary, Palette};
use photo::{CaptureGate, Intent, Limits, PhotoSession, Snapshot, Surface};
use std::{collections::HashMap, path::PathBuf};
const WORLD: usize = 7;
const SKY: usize = sky::SKY_LAYER;
const COLOR: Color = Color::srgb(0.94, 0.98, 1.);
const PANEL: Color = Color::srgba(0.023, 0.065, 0.091, 0.94);
const EDGE: Color = Color::srgb(0.23, 0.56, 0.65);
#[derive(Component)]
struct GameCam;
#[derive(Component)]
struct SafeCam;
#[derive(Component)]
struct Plant(Palette);
#[derive(Component)]
struct PlayerFixture;
#[derive(Component)]
struct GuestFixture;
#[derive(Component)]
struct GuestOrigin(Vec3);
#[derive(Component)]
struct GameHud;
#[derive(Component)]
struct PhotoHud;
#[derive(Component)]
struct Grid;
#[derive(Component)]
struct PhotoStatus;
#[derive(Component)]
struct PhotoValues;
#[derive(Component)]
struct PhotoCaption;
#[derive(Component)]
struct PanelBounds;
#[derive(Component)]
struct LunexBounds;
#[derive(Component)]
struct LunexViewport;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
enum Action {
    Enter,
    Grid,
    Hide,
    Save,
    Exit,
}
#[derive(Resource, Default)]
struct PaletteCache(HashMap<(AssetId<StandardMaterial>, Palette), Handle<StandardMaterial>>);
#[derive(Resource)]
struct Run {
    nature: NatureLibrary,
    out: PathBuf,
    lang_de: bool,
    physical: (u32, u32),
    quality: display::Graphics,
    expected: usize,
    ready: usize,
    initial: Option<Snapshot>,
    session: Option<PhotoSession>,
    gate: CaptureGate,
    target: Option<Handle<Image>>,
    surface_id: u64,
    requested: Vec<Action>,
    notice: String,
    shot: u32,
    denied: u32,
    exit_ok: bool,
    restore_hud: bool,
    restore_grid: bool,
    world_ticks: u64,
    entered_tick: u64,
    entered_player: Option<Transform>,
    guest_at_entry: Option<Transform>,
    proof: Option<Proof>,
}
struct Proof {
    start: Option<f64>,
    phase: u8,
    frame: u32,
    last_capture: f64,
    pending_frame: bool,
    keys: Vec<KeyCode>,
    last_signal: f64,
    finished: bool,
}
impl Run {
    fn l(&self, de: &'static str, en: &'static str) -> &'static str {
        if self.lang_de { de } else { en }
    }
}
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or("compact".into());
    let (w, h, pw, ph, de) = match mode.as_str() {
        "compact" => (853, 480, 1280, 720, true),
        "wide" => (1680, 720, 2520, 1080, false),
        _ => {
            eprintln!("compact|wide");
            return AppExit::error();
        }
    };
    let Some(out) = args.next().map(PathBuf::from) else {
        eprintln!("new local output directory required");
        return AppExit::error();
    };
    let interactive = args.next().as_deref() == Some("interactive");
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!("absolute new directory required");
        return AppExit::error();
    }
    let root = std::env::current_dir().unwrap().join("assets");
    let nature = NatureLibrary::load(&root).expect("E168 NatureLibrary");
    let sky_input = sky::SkyInput {
        latitude_deg: 38.,
        sun_elevation_deg: 40.,
        sun_azimuth_deg: 110.,
        day_phase: 0.66,
        motion_phase: 0.35,
        clarity: 1.,
        intensity: 1.,
        aurora_intensity: 0.,
        ..default()
    };
    let light = sky_input.lights().unwrap();
    let graphics = display::Graphics::profile(display::Profile::Quality).unwrap();
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.24, 0.61, 0.83)))
        .insert_resource(GlobalAmbientLight {
            color: Color::LinearRgba(light.ambient_color),
            brightness: 370. * light.ambient_multiplier,
            ..default()
        })
        .insert_resource(DirectionalLightShadowMap {
            size: graphics.shadow_map_px() as usize,
        })
        .insert_resource(sky::SkyPresentation {
            enabled: true,
            input: sky_input,
            reduced_motion: true,
            ..default()
        })
        .insert_resource(Run {
            nature,
            out,
            lang_de: de,
            physical: (pw, ph),
            quality: graphics,
            expected: 0,
            ready: 0,
            initial: None,
            session: None,
            gate: CaptureGate::default(),
            target: None,
            surface_id: 1,
            requested: vec![],
            notice: String::new(),
            shot: 0,
            denied: 0,
            exit_ok: false,
            restore_hud: true,
            restore_grid: false,
            world_ticks: 0,
            entered_tick: 0,
            entered_player: None,
            guest_at_entry: None,
            proof: if interactive {
                None
            } else {
                Some(Proof {
                    start: None,
                    phase: 0,
                    frame: 0,
                    last_capture: -1.,
                    pending_frame: false,
                    keys: vec![],
                    last_signal: 0.,
                    finished: false,
                })
            },
        })
        .init_resource::<InputFocus>()
        .init_resource::<PaletteCache>()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E183 — Eisplanet Photo Mode".into(),
                        resolution: WindowResolution::new(w, h),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(UiLunexPlugins)
        .add_plugins(sky::StudioSkyPlugin)
        .add_systems(Startup, setup)
        .add_systems(PreUpdate, proof_input.before(InputSystems))
        .add_systems(
            Update,
            (
                keyboard,
                photo_actions,
                photo_move,
                sync_photo,
                animate_world,
                refresh_ui,
                viewport,
            )
                .chain(),
        )
        .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute))
        .add_systems(Last, proof_record)
        .run()
}
fn coast(z: f32) -> f32 {
    6.5 + 2.6 * (z * 0.17).sin() + 0.7 * (z * 0.58).cos()
}
fn ground(x: f32, z: f32) -> f32 {
    let d = coast(z) - x;
    if d < 0. {
        -0.18 - (0.27 * (-d)).min(3.)
    } else {
        let t = (d / 5.).clamp(0., 1.);
        -0.12
            + t * (0.66
                + 0.20 * (x * 0.59 + z * 0.32).sin()
                + 0.15 * (z * 0.62 - x * 0.32).cos()
                + 1.3 * ((-x - 6.) / 18.).clamp(0., 1.)
                + 2.4 * ((-z - 9.) / 27.).clamp(0., 1.))
    }
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn surface(water: bool) -> Mesh {
    let n = if water { 201u32 } else { 151u32 };
    let mut pos = vec![];
    let mut nor = vec![];
    let mut col = vec![];
    let mut idx = vec![];
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 / (n - 1) as f32 - 0.5) * if water { 760. } else { 105. };
            let z = (j as f32 / (n - 1) as f32 - 0.5) * if water { 760. } else { 115. } - 10.;
            let d = coast(z) - x;
            let y = if water { 0.015 } else { ground(x, z) };
            let v = (0.5
                + 0.21 * (x * 0.57 + z * 0.41).sin()
                + 0.17 * (x * 0.39 - z * 0.77).cos()
                + 0.055 * (x * 6.37 - z * 5.22).sin())
            .clamp(0., 1.);
            let rgb = if water {
                mix(
                    mix(
                        [0.010, 0.26, 0.45],
                        [0.014, 0.49, 0.58],
                        (1. + d / 11.).clamp(0., 1.),
                    ),
                    [0.028, 0.43, 0.55],
                    v * 0.10,
                )
            } else {
                let lush = mix([0.027, 0.145, 0.035], [0.10, 0.34, 0.077], v);
                let sand = mix([0.38, 0.29, 0.145], [0.58, 0.45, 0.24], v);
                mix(sand, lush, ((d - 0.35) / 3.2).clamp(0., 1.))
            };
            let normal = if water {
                Vec3::Y
            } else {
                Vec3::new(
                    ground(x - 0.04, z) - ground(x + 0.04, z),
                    0.08,
                    ground(x, z - 0.04) - ground(x, z + 0.04),
                )
                .normalize()
            };
            pos.push([x, y, z]);
            nor.push(normal.to_array());
            col.push([rgb[0], rgb[1], rgb[2], 1.]);
            if i + 1 < n && j + 1 < n {
                let a = j * n + i;
                idx.extend([a, a + n, a + 1, a + 1, a + n, a + n + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}
fn waterline(z: f32) -> f32 {
    let (mut a, mut b) = (coast(z) - 5., coast(z) + 1.);
    for _ in 0..14 {
        let m = (a + b) * 0.5;
        if ground(m, z) > 0.015 { a = m } else { b = m }
    }
    (a + b) * 0.5
}
fn foam_mesh() -> Mesh {
    let mut positions = vec![];
    let mut normals = vec![];
    let mut colors = vec![];
    let mut indices = vec![];
    for i in 0..24u32 {
        let z0 = 14. - i as f32 * 2.7;
        let len = 1.5 + 0.85 * (i as f32 * 0.92).sin().abs();
        let offset = 0.25 + 0.62 * (i as f32 * 1.41).sin().abs();
        let base = positions.len() as u32;
        for k in 0..=16 {
            let t = k as f32 / 16.;
            let z = z0 + t * len;
            let x = waterline(z) + offset + 0.08 * (t * std::f32::consts::TAU).sin();
            let width = 0.10 * (t * std::f32::consts::PI).sin().max(0.025);
            let y = 0.048;
            positions.extend([[x - width, y, z], [x + width, y, z]]);
            normals.extend([[0., 1., 0.]; 2]);
            colors.extend([[0.38, 0.76, 0.79, 1.], [0.68, 0.93, 0.92, 1.]]);
            if k < 16 {
                let a = base + k * 2;
                indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}
fn certified_layers() -> RenderLayers {
    RenderLayers::from_layers(&[WORLD, SKY])
}
fn spawn_asset(
    commands: &mut Commands,
    server: &AssetServer,
    path: &str,
    transform: Transform,
    palette: Palette,
) -> Entity {
    commands
        .spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned()))),
            Plant(palette),
            transform,
            RenderLayers::layer(WORLD),
        ))
        .observe(loaded)
        .id()
}
fn loaded(
    event: On<WorldInstanceReady>,
    plant: Query<&Plant>,
    children: Query<&Children>,
    named: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<PaletteCache>,
    mut r: ResMut<Run>,
    mut commands: Commands,
) {
    let Ok(p) = plant.get(event.entity) else {
        return;
    };
    r.ready += 1;
    for child in children.iter_descendants(event.entity) {
        commands.entity(child).insert(RenderLayers::layer(WORLD));
        let Ok((name, mat)) = named.get(child) else {
            continue;
        };
        let low = name.0.to_lowercase();
        if p.0 == Palette::Native
            || !(low.contains("leaves")
                || low.contains("grass")
                || low.contains("reed")
                || low.contains("dry_tuft"))
        {
            continue;
        };
        let key = (mat.0.id(), p.0);
        let h = if let Some(h) = cache.0.get(&key) {
            h.clone()
        } else {
            let Some(base) = mats.get(mat.0.id()) else {
                continue;
            };
            let mut v = base.clone();
            let c = v.base_color.to_linear();
            let t = p.0.foliage_multiplier();
            v.base_color = Color::linear_rgba(
                (c.red * t[0]).min(1.),
                (c.green * t[1]).min(1.),
                (c.blue * t[2]).min(1.),
                c.alpha,
            );
            let h = mats.add(v);
            cache.0.insert(key, h.clone());
            h
        };
        commands.entity(child).insert(MeshMaterial3d(h));
    }
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut r: ResMut<Run>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    sky: Res<sky::SkyPresentation>,
    mut focus: ResMut<InputFocus>,
) {
    let terrain = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.91,
        ..default()
    });
    let water = mats.add(StandardMaterial {
        base_color: Color::srgb(0.90, 0.98, 1.0),
        perceptual_roughness: 0.44,
        reflectance: 0.40,
        metallic: 0.04,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(surface(false))),
        MeshMaterial3d(terrain),
        Transform::IDENTITY,
        RenderLayers::layer(WORLD),
    ));
    commands.spawn((
        Mesh3d(meshes.add(surface(true))),
        MeshMaterial3d(water),
        Transform::IDENTITY,
        RenderLayers::layer(WORLD),
    ));
    let glint = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.73,
        unlit: true,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(foam_mesh())),
        MeshMaterial3d(glint),
        Transform::IDENTITY,
        RenderLayers::layer(WORLD),
    ));
    for (group, center, seed) in [
        ("forest_clearing", Vec2::new(-8., -3.), 813u64),
        ("rocky_coast", Vec2::new(0., -29.), 278),
    ] {
        let items = r
            .nature
            .instances(group, seed)
            .expect("compositional nature group");
        for item in items {
            let p = center + item.offset_xz;
            let y = ground(p.x, p.y);
            if y < 0.24 {
                continue;
            };
            spawn_asset(
                &mut commands,
                &server,
                &item.path,
                item.transform_on_surface(Vec3::new(p.x, y, p.y), Vec3::Y),
                item.palette,
            );
            r.expected += 1;
        }
    }
    let scenery = [
        ("nature/models/stone_cluster.glb", 4.1, 6.1, 1.1),
        ("nature/models/bush_flowering.glb", -5.7, 9.3, 1.5),
        ("nature/models/pine_b.glb", -12.5, 12.4, 1.22),
        ("nature/models/stone_tall.glb", -4.9, -41., 2.2),
        ("nature/models/stone_cluster.glb", 1.1, -43., 3.1),
        ("models/transport/g_klasse.glb", -2.7, -2.5, 0.92),
        ("nature/models/bush_flowering.glb", -6.2, 6.1, 1.4),
        ("nature/models/bush_flowering.glb", 0.9, 10.8, 1.12),
        ("nature/models/pine_b.glb", -8.7, 9.5, 1.5),
        ("nature/models/pine_b.glb", -25., -17., 1.5),
        ("nature/models/pine_a.glb", -29., -22., 1.3),
        ("nature/models/birch_b.glb", -32., -25., 1.2),
        ("nature/models/pine_b.glb", -36., -18., 1.7),
        ("nature/models/pine_a.glb", -41., -31., 1.4),
        ("nature/models/pine_b.glb", -18., -35., 1.8),
        ("nature/models/birch_b.glb", -12., -41., 1.3),
    ];
    for (path, x, z, scale) in scenery {
        spawn_asset(
            &mut commands,
            &server,
            path,
            Transform::from_xyz(x, ground(x, z), z)
                .with_scale(Vec3::splat(scale))
                .with_rotation(Quat::from_rotation_y(0.52)),
            Palette::Native,
        );
        r.expected += 1;
    }
    let player_x = -1.3;
    let pz = 6.7;
    let player = Transform::from_xyz(player_x, ground(player_x, pz), pz)
        .with_rotation(Quat::from_rotation_y(0.65));
    let ent = spawn_asset(
        &mut commands,
        &server,
        "models/player/host.glb",
        player,
        Palette::Native,
    );
    commands.entity(ent).insert(PlayerFixture);
    r.expected += 1;
    let gx = 1.2;
    let gz = -7.4;
    let guest = Vec3::new(gx, ground(gx, gz), gz);
    let ent = spawn_asset(
        &mut commands,
        &server,
        "models/bots/kleiner_roboter.glb",
        Transform::from_translation(guest),
        Palette::Native,
    );
    commands
        .entity(ent)
        .insert((GuestFixture, GuestOrigin(guest)));
    r.expected += 1;
    // Synthetic diagnostic geometry only: never on the certified photo layers.
    let debug = mats.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.02, 0.75),
        unlit: true,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.35, 0.35, 0.35))),
        MeshMaterial3d(debug),
        Transform::from_xyz(3., ground(3., 5.) + 0.2, 5.),
        RenderLayers::layer(0),
    ));
    let l = sky.input.lights().unwrap();
    commands.spawn((
        DirectionalLight {
            color: Color::LinearRgba(l.sun_color),
            illuminance: 9400. * l.sun_multiplier,
            shadow_maps_enabled: r.quality.shadows_enabled(),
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
        Transform::from_translation(l.direction_to_sun * 25.).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::from_layers(&[0, WORLD]),
    ));
    let transform =
        Transform::from_xyz(-4.3, 5.9, 17.4).looking_at(Vec3::new(-0.2, 1.1, -10.), Vec3::Y);
    let lens = Projection::Perspective(PerspectiveProjection {
        fov: 58f32.to_radians(),
        near: 0.06,
        far: r.quality.sight_m as f32,
        ..default()
    });
    let exposure = Exposure { ev100: 10.8 };
    // Same native grade in the preview and photo render; not baked into assets.
    let grade = ColorGrading {
        global: ColorGradingGlobal {
            post_saturation: 1.16,
            ..default()
        },
        ..default()
    };
    let main = commands
        .spawn((
            GameCam,
            Camera3d::default(),
            Camera {
                order: 1,
                ..default()
            },
            Hdr,
            Tonemapping::AgX,
            grade.clone(),
            exposure,
            lens.clone(),
            transform,
            RenderLayers::from_layers(&[0, WORLD, SKY]),
        ))
        .id();
    let (pw, ph) = r.physical;
    let mut image = Image::new_target_texture(pw, ph, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(image);
    r.target = Some(target.clone());
    commands.spawn((
        SafeCam,
        Camera3d::default(),
        Camera {
            order: 0,
            is_active: false,
            ..default()
        },
        Hdr,
        Tonemapping::AgX,
        grade,
        exposure,
        lens,
        transform,
        RenderTarget::Image(target.into()),
        certified_layers(),
    ));
    let body = server.load("fonts/FiraSans-Regular.ttf");
    let bold = server.load("fonts/FiraSans-Bold.ttf");
    let mono: Handle<Font> = server.load("fonts/FiraMono-Medium.ttf");
    let (w, h) = (pw as f32 / 1.5, ph as f32 / 1.5);
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            Dimension::from((w, h)),
            LunexViewport,
        ))
        .with_children(|c| {
            c.spawn((
                LunexBounds,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ));
        });
    let mut entry = Entity::PLACEHOLDER;
    commands
        .spawn((
            GameHud,
            UiTargetCamera(main),
            Node {
                position_type: PositionType::Absolute,
                left: px(14.),
                bottom: px(14.),
                flex_direction: FlexDirection::Column,
                row_gap: px(5.),
                padding: UiRect::all(px(13.)),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(7.)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(EDGE),
        ))
        .with_children(|p| {
            ui_text(
                p,
                &bold,
                r.l("EISPLANET / KÜSTENVERMESSUNG", "EISPLANET / COASTAL SURVEY"),
                14.,
                Color::srgb(0.39, 0.87, 0.92),
            );
            ui_text(
                p,
                &body,
                r.l(
                    "Freigelegtes Ufer · Lokale Probe",
                    "Thawed coastline · Local fixture",
                ),
                15.,
                COLOR,
            );
            ui_text(
                p,
                &mono,
                "QA EXCLUDED UI",
                11.,
                Color::srgb(0.97, 0.48, 0.76),
            );
            entry = button(
                p,
                &bold,
                Action::Enter,
                r.l("P  Fotomodus", "P  Photo mode"),
            );
        });
    // Grid has no ordinary UI text, explicitly targeted to the primary camera.
    commands
        .spawn((
            Grid,
            UiTargetCamera(main),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                right: px(0.),
                top: px(0.),
                bottom: px(0.),
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            for f in [33.333, 66.667] {
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(f),
                        top: percent(0.),
                        width: px(1.0),
                        height: percent(100.),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.43)),
                    Pickable::IGNORE,
                ));
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(0.),
                        top: percent(f),
                        width: percent(100.),
                        height: px(1.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.43)),
                    Pickable::IGNORE,
                ));
            }
        });
    commands.spawn((PhotoHud,UiTargetCamera(main),Node{position_type:PositionType::Absolute,left:px(14.),right:px(14.),top:px(14.),bottom:px(14.),flex_direction:FlexDirection::Column,justify_content:JustifyContent::SpaceBetween,display:Display::None,..default()},Pickable::IGNORE)).with_children(|p|{
      p.spawn(Node{width:percent(100.),justify_content:JustifyContent::SpaceBetween,align_items:AlignItems::Start,..default()}).with_children(|row|{
        row.spawn((Node{padding:UiRect::all(px(12.)),row_gap:px(3.),flex_direction:FlexDirection::Column,border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(7.)),..default()},BackgroundColor(PANEL),BorderColor::all(EDGE))).with_children(|q|{ui_text(q,&bold,r.l("01 / FOTOMODUS","01 / PHOTO MODE"),16.,COLOR);ui_text(q,&mono,r.l("NUR LOKALE KAMERA","LOCAL CAMERA ONLY"),11.,Color::srgb(0.39,0.87,0.92));q.spawn((PhotoValues,Text::new(""),TextLayout::no_wrap(),TextFont::from_font_size(13.).with_font(mono.clone()),TextColor(COLOR)));});
        row.spawn((Node{padding:UiRect::all(px(10.)),border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(6.)),..default()},BackgroundColor(PANEL),BorderColor::all(EDGE))).with_children(|q|{q.spawn((PhotoStatus,Text::new(r.l("BEREIT","READY")),TextLayout::no_wrap(),TextFont::from_font_size(14.).with_font(bold.clone()),TextColor(COLOR)));});
      });
      p.spawn((PanelBounds,Node{padding:UiRect::all(px(11.)),row_gap:px(6.),flex_direction:FlexDirection::Column,border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(7.)),..default()},BackgroundColor(PANEL),BorderColor::all(EDGE))).with_children(|q|{
        ui_text(q,&body,r.l("WASD / Q E  Bewegen   ·   Pfeile / RMB  Blick   ·   [ ]  Objektiv   ·   − +  EV","WASD / Q E  Move   ·   Arrows / RMB  Look   ·   [ ]  Lens   ·   − +  EV"),12.,COLOR);
        q.spawn(Node{column_gap:px(7.),align_items:AlignItems::Center,justify_content:JustifyContent::SpaceBetween,..default()}).with_children(|buttons|{button(buttons,&bold,Action::Grid,r.l("G  Raster","G  Grid"));button(buttons,&bold,Action::Hide,r.l("H  UI aus","H  Hide UI"));button(buttons,&bold,Action::Exit,r.l("ESC  Zurück","ESC  Return"));button(buttons,&bold,Action::Save,r.l("F12  Foto speichern","F12  Save photo"));});
      });
    });
    focus.set(entry, FocusCause::Navigated);
    println!(
        "E183 scene expected {} assets quality={:?} photo target={}x{}",
        r.expected, r.quality, pw, ph
    );
}
fn ui_text(p: &mut ChildSpawnerCommands, f: &Handle<Font>, s: &str, size: f32, color: Color) {
    p.spawn((
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(f.clone()),
        TextColor(color),
    ));
}
fn button(p: &mut ChildSpawnerCommands, f: &Handle<Font>, a: Action, label: &str) -> Entity {
    p.spawn((
        a,
        Button,
        Node {
            padding: UiRect::axes(px(12.), px(7.)),
            border: UiRect::all(px(1.5)),
            border_radius: BorderRadius::all(px(5.)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.08, 0.19, 0.24)),
        BorderColor::all(EDGE),
        Outline::new(px(1.5), px(1.), Color::NONE),
    ))
    .observe(|e: On<Activate>, q: Query<&Action>, mut r: ResMut<Run>| {
        if let Ok(a) = q.get(e.entity) {
            r.requested.push(*a);
        }
    })
    .with_children(|c| ui_text(c, f, label, 14., COLOR))
    .id()
}
fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut r: ResMut<Run>,
    controls: Query<(Entity, &Action, Has<InteractionDisabled>)>,
    mut focus: ResMut<InputFocus>,
) {
    for (key, a) in [
        (KeyCode::KeyP, Action::Enter),
        (KeyCode::KeyG, Action::Grid),
        (KeyCode::KeyH, Action::Hide),
        (KeyCode::F12, Action::Save),
        (KeyCode::Escape, Action::Exit),
    ] {
        if keys.just_pressed(key) {
            r.requested.push(a);
        }
    }
    if keys.just_pressed(KeyCode::Tab) {
        let items = controls
            .iter()
            .filter(|(_, _, disabled)| !*disabled)
            .map(|(e, _, _)| e)
            .collect::<Vec<_>>();
        if !items.is_empty() {
            let i = items
                .iter()
                .position(|&e| Some(e) == focus.get())
                .unwrap_or(items.len() - 1);
            let k = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                items.len() - 1
            } else {
                1
            };
            focus.set(items[(i + k) % items.len()], FocusCause::Navigated);
        }
    }
}
fn snapshot_matches(
    a: &Snapshot,
    t: &Transform,
    p: &Projection,
    e: &Exposure,
    l: &RenderLayers,
    c: &Camera,
    focus: &InputFocus,
) -> bool {
    let (Projection::Perspective(a_lens), Projection::Perspective(b_lens)) = (&a.projection, p)
    else {
        return false;
    };
    a.transform == *t
        && a.exposure_ev100 == e.ev100
        && a.layers == *l
        && a.camera_active == c.is_active
        && a.focus == focus.get()
        && a_lens.fov == b_lens.fov
        && a_lens.near == b_lens.near
        && a_lens.far == b_lens.far
        && a_lens.aspect_ratio == b_lens.aspect_ratio
}
fn photo_actions(
    mut r: ResMut<Run>,
    mut cam: Query<
        (
            &mut Transform,
            &mut Projection,
            &mut Exposure,
            &mut RenderLayers,
            &mut Camera,
        ),
        (With<GameCam>, Without<SafeCam>),
    >,
    game_hud: Query<&Node, (With<GameHud>, Without<Grid>)>,
    grid: Query<&Node, (With<Grid>, Without<GameHud>)>,
    player: Query<
        &Transform,
        (
            With<PlayerFixture>,
            Without<GameCam>,
            Without<GuestFixture>,
            Without<SafeCam>,
        ),
    >,
    guest: Query<
        &Transform,
        (
            With<GuestFixture>,
            Without<GameCam>,
            Without<PlayerFixture>,
            Without<SafeCam>,
        ),
    >,
    mut focus: ResMut<InputFocus>,
    actions: Query<(Entity, &Action)>,
    mut commands: Commands,
) {
    let Ok((mut t, mut p, mut ev, mut layers, mut camera)) = cam.single_mut() else {
        return;
    };
    let mut requests = std::mem::take(&mut r.requested);
    requests.dedup();
    for a in requests {
        match a {
            Action::Enter if r.session.is_none() => {
                let prior = Snapshot {
                    transform: *t,
                    projection: p.clone(),
                    exposure_ev100: ev.ev100,
                    layers: layers.clone(),
                    camera_active: camera.is_active,
                    focus: focus.get(),
                    hud_visible: game_hud.single().is_ok_and(|n| n.display != Display::None),
                    grid_visible: grid.single().is_ok_and(|n| n.display != Display::None),
                };
                match PhotoSession::begin(prior.clone(), Limits::default()) {
                    Ok(s) => {
                        r.initial = Some(prior);
                        r.session = Some(s);
                        r.gate.revoke();
                        *layers = certified_layers();
                        r.entered_tick = r.world_ticks;
                        r.entered_player = player.single().ok().copied();
                        r.guest_at_entry = guest.single().ok().copied();
                        if let Some((e, _)) = actions.iter().find(|(_, a)| **a == Action::Exit) {
                            focus.set(e, FocusCause::Navigated)
                        };
                        r.notice = r.l("BEREIT · LOKAL", "READY · LOCAL").into();
                        println!(
                            "E183 ENTER camera={:?} focus_before={:?} tick={}",
                            r.initial.as_ref().unwrap().transform,
                            r.initial.as_ref().unwrap().focus,
                            r.entered_tick
                        );
                    }
                    Err(e) => {
                        eprintln!("E183 entry rejected {e}");
                    }
                }
            }
            Action::Exit if r.session.is_some() => {
                let s = r.session.take().unwrap();
                let prior = s.exit();
                r.gate.revoke();
                *t = prior.transform;
                *p = prior.projection.clone();
                ev.ev100 = prior.exposure_ev100;
                *layers = prior.layers.clone();
                camera.is_active = prior.camera_active;
                r.restore_hud = prior.hud_visible;
                r.restore_grid = prior.grid_visible;
                if let Some(e) = prior.focus {
                    focus.set(e, FocusCause::Navigated)
                } else {
                    focus.clear()
                };
                let unchanged_player = player.single().ok().copied() == r.entered_player;
                let guest_moved = guest.single().ok().copied() != r.guest_at_entry;
                let progressed = r.world_ticks > r.entered_tick;
                r.exit_ok = snapshot_matches(&prior, &t, &p, &ev, &layers, &camera, &focus)
                    && unchanged_player
                    && progressed
                    && guest_moved;
                println!(
                    "E183 EXIT restore_camera={} focus={:?} unchanged_player={unchanged_player} guest_moved={guest_moved} world_ticks_before={} after={} restored_hud={} restored_grid={}",
                    r.exit_ok,
                    focus.get(),
                    r.entered_tick,
                    r.world_ticks,
                    r.restore_hud,
                    r.restore_grid
                );
            }
            Action::Grid => {
                if let Some(s) = r.session.as_mut() {
                    s.show_grid = !s.show_grid;
                }
            }
            Action::Hide => {
                if let Some(s) = r.session.as_mut() {
                    s.show_controls = !s.show_controls;
                    if !s.show_controls {
                        focus.clear()
                    } else if let Some((e, _)) = actions.iter().find(|(_, a)| **a == Action::Exit) {
                        focus.set(e, FocusCause::Navigated)
                    }
                }
            }
            Action::Save => {
                let rr = &mut *r;
                let requested = rr.gate.request(rr.session.as_ref());
                if let (Some(ticket), Some(handle)) = (requested, rr.target.clone()) {
                    commands.spawn(Screenshot::image(handle)).observe(move |event:On<ScreenshotCaptured>,mut run:ResMut<Run>|{
              let size=event.image.texture_descriptor.size;let rr=&mut *run;
              if !rr.gate.accepts(ticket,rr.session.as_ref(),(size.width,size.height)){rr.denied+=1;println!("E183 CAPTURE revoked before save (no write)");return;}
              let Ok(img)=event.image.clone().try_into_dynamic()else{rr.denied+=1;return;};let rgb=img.to_rgb8();let mut lo=[255u8;3];let mut hi=[0u8;3];for y in (0..rgb.height()).step_by(19){for x in (0..rgb.width()).step_by(23){for k in 0..3{let v=rgb.get_pixel(x,y).0[k];lo[k]=lo[k].min(v);hi[k]=hi[k].max(v)}}}if (0..3).map(|i|hi[i]-lo[i]).max().unwrap_or(0)<24{rr.denied+=1;println!("E183 capture not rendered (no write)");return;}
              let path=rr.out.join(format!("photo-{:03}",rr.shot+1));if std::fs::create_dir(&path).is_err(){rr.denied+=1;return;}let png=path.join("photo.png");if let Err(e)=rgb.save(&png){eprintln!("E183 local PNG error {e}");rr.denied+=1;return;}
              rr.shot+=1;rr.notice=rr.l("FOTO LOKAL GESPEICHERT","PHOTO SAVED LOCALLY").into();println!("E183 SAVED isolated_target {}x{} revision={} count={} SHA external check",size.width,size.height,rr.session.as_ref().unwrap().revision(),rr.shot);
            });
                    rr.notice = rr.l("AUFNAHME…", "CAPTURING…").into();
                } else {
                    rr.denied += 1;
                    rr.notice = rr
                        .l(
                            "KEINE FREIGEGEBENE BILDQUELLE",
                            "NO CERTIFIED IMAGE SURFACE",
                        )
                        .into();
                    println!(
                        "E183 CAPTURE denied {:?} active={} (no write)",
                        rr.gate.surface(),
                        rr.session.is_some()
                    );
                }
            }
            _ => {}
        }
    }
}
fn photo_move(
    mut r: ResMut<Run>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time<Real>>,
) {
    if r.gate.pending() {
        return;
    }
    let Some(s) = r.session.as_mut() else { return };
    let dt = time.delta_secs().min(0.055);
    let axis =
        |p: KeyCode, n: KeyCode| keys.pressed(p) as i32 as f32 - keys.pressed(n) as i32 as f32;
    let m = if buttons.pressed(MouseButton::Right) {
        mouse.delta
    } else {
        Vec2::ZERO
    };
    let key_step = |p, n| keys.just_pressed(p) as i32 as f32 - keys.just_pressed(n) as i32 as f32;
    let input = Intent {
        local_delta: Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyE, KeyCode::KeyQ) * 0.43,
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ) * dt
            * 4.6,
        yaw_rad: -axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * dt * 0.30 - m.x * 0.0025,
        pitch_rad: axis(KeyCode::ArrowUp, KeyCode::ArrowDown) * dt * 0.58 - m.y * 0.0025,
        fov_delta_deg: key_step(KeyCode::BracketRight, KeyCode::BracketLeft) * 6.,
        ev_delta: key_step(KeyCode::Equal, KeyCode::Minus) * 0.45,
    };
    if input.local_delta != Vec3::ZERO
        || input.yaw_rad != 0.
        || input.pitch_rad != 0.
        || input.fov_delta_deg != 0.
        || input.ev_delta != 0.
    {
        s.adjust(input, |pos| pos.y > ground(pos.x, pos.z).max(0.015) + 1.2);
    }
}
fn sync_photo(
    mut r: ResMut<Run>,
    mut main: Query<
        (&mut Transform, &mut Projection, &mut Exposure),
        (With<GameCam>, Without<SafeCam>),
    >,
    mut safe: Query<
        (
            Entity,
            &mut Camera,
            &mut Transform,
            &mut Projection,
            &mut Exposure,
            &RenderLayers,
            &RenderTarget,
        ),
        (With<SafeCam>, Without<GameCam>),
    >,
    ui: Query<&UiTargetCamera>,
    window: Query<&Window, With<PrimaryWindow>>,
    images: Res<Assets<Image>>,
) {
    let Ok((se, mut sc, mut st, mut sp, mut sev, layers, target)) = safe.single_mut() else {
        r.gate.revoke();
        return;
    };
    let Some(s) = r.session.as_ref() else {
        sc.is_active = false;
        r.gate.revoke();
        return;
    };
    let Ok((mut t, mut p, mut ev)) = main.single_mut() else {
        r.gate.revoke();
        return;
    };
    let pose = s.pose();
    *t = pose.transform;
    if let Projection::Perspective(lens) = p.as_mut() {
        lens.fov = pose.fov_rad
    } else {
        r.gate.revoke();
        return;
    }
    *ev = s.exposure();
    *st = *t;
    *sp = p.clone();
    *sev = *ev;
    sc.is_active = true;
    let target_ok = r.target.as_ref().is_some_and(|handle| {
        target.as_image() == Some(handle)
            && images.get(handle).is_some_and(|img| {
                let a = img.texture_descriptor.size;
                (a.width, a.height) == r.physical
            })
    });
    let safe_ui = ui.iter().all(|u| u.0 != se);
    let window_matches = window
        .single()
        .is_ok_and(|w| (w.physical_width(), w.physical_height()) == r.physical);
    let view = if target_ok
        && safe_ui
        && window_matches
        && *layers == certified_layers()
        && r.ready == r.expected
        && r.expected > 0
    {
        Surface::Isolated {
            id: r.surface_id,
            width: r.physical.0,
            height: r.physical.1,
        }
    } else {
        Surface::Unknown
    };
    r.gate.set_surface(view);
}
fn animate_world(
    mut r: ResMut<Run>,
    mut guest: Query<(&GuestOrigin, &mut Transform), With<GuestFixture>>,
    time: Res<Time<Real>>,
) {
    r.world_ticks += 1;
    let clock = time.elapsed_secs();
    for (base, mut t) in &mut guest {
        let x = base.0.x + 0.38 * (clock * 0.65).sin();
        let z = base.0.z + 0.4 * (clock * 0.65).cos();
        t.translation = Vec3::new(x, ground(x, z), z);
        t.rotation = Quat::from_rotation_y(clock * 0.5);
    }
}
fn refresh_ui(
    r: Res<Run>,
    focus: Res<InputFocus>,
    mut nodes: Query<
        (&mut Node, Has<GameHud>, Has<PhotoHud>, Has<Grid>),
        Or<(With<GameHud>, With<PhotoHud>, With<Grid>)>,
    >,
    mut status: Query<&mut Text, With<PhotoStatus>>,
    mut value: Query<&mut Text, (With<PhotoValues>, Without<PhotoStatus>)>,
    mut controls: Query<(
        Entity,
        &Action,
        &mut Outline,
        &mut BackgroundColor,
        Has<InteractionDisabled>,
    )>,
    mut commands: Commands,
) {
    let active = r.session.is_some();
    let show = r.session.as_ref().is_some_and(|s| s.show_controls);
    let grid = r.session.as_ref().is_some_and(|s| s.show_grid);
    for (mut node, g, p, f) in &mut nodes {
        let visible = (g && !active && r.restore_hud)
            || (p && active && show)
            || (f && ((active && grid) || (!active && r.restore_grid)));
        let next = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != next {
            node.display = next;
        }
    }
    for mut t in &mut status {
        if t.0 != r.notice {
            t.0 = r.notice.clone();
        }
    }
    if let Some(s) = &r.session {
        let pose = s.pose();
        let v = format!(
            "FOV {:02.0}°   EV {:+.1}   {:.1} / 9 m",
            pose.fov_rad.to_degrees(),
            pose.ev100 - s.entry().exposure_ev100,
            pose.transform
                .translation
                .distance(s.entry().transform.translation)
        );
        for mut t in &mut value {
            if t.0 != v {
                t.0 = v.clone()
            }
        }
    }
    for (e, a, mut outline, mut bg, disabled) in &mut controls {
        let visible = if *a == Action::Enter {
            !active && r.restore_hud
        } else {
            active && show
        };
        if visible && disabled {
            commands.entity(e).remove::<InteractionDisabled>();
        } else if !visible && !disabled {
            commands.entity(e).insert(InteractionDisabled);
        }
        let focused = visible && focus.get() == Some(e);
        outline.color = if focused { Color::WHITE } else { Color::NONE };
        bg.0 = if focused {
            Color::srgb(0.15, 0.31, 0.39)
        } else {
            Color::srgb(0.08, 0.19, 0.24)
        };
    }
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    mut dim: Query<&mut Dimension, With<LunexViewport>>,
) {
    if let (Ok(w), Ok(mut d)) = (w.single(), dim.single_mut()) {
        **d = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(
    bounds: Query<&Dimension, With<LunexBounds>>,
    mut panel: Query<&mut Node, With<PanelBounds>>,
) {
    if let (Ok(b), Ok(mut p)) = (bounds.single(), panel.single_mut()) {
        if b.x > 100. {
            p.max_width = px(b.x.min(950.));
        }
    }
}
fn send_key(
    keys: &mut MessageWriter<KeyboardInput>,
    window: Entity,
    key: KeyCode,
    state: ButtonState,
) {
    let logical = match key {
        KeyCode::Escape => Key::Escape,
        KeyCode::F12 => Key::F12,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::KeyD => Key::Character("d".into()),
        KeyCode::KeyW => Key::Character("w".into()),
        KeyCode::KeyQ => Key::Character("q".into()),
        KeyCode::KeyP => Key::Character("p".into()),
        KeyCode::KeyG => Key::Character("g".into()),
        KeyCode::KeyH => Key::Character("h".into()),
        KeyCode::BracketLeft => Key::Character("[".into()),
        KeyCode::Minus => Key::Character("-".into()),
        _ => Key::Character(" ".into()),
    };
    keys.write(KeyboardInput {
        key_code: key,
        logical_key: logical,
        state,
        text: None,
        repeat: false,
        window,
    });
}
fn proof_input(
    mut r: ResMut<Run>,
    mut keys: MessageWriter<KeyboardInput>,
    window: Query<Entity, With<PrimaryWindow>>,
    time: Res<Time<Real>>,
) {
    let Ok(window) = window.single() else { return };
    let now = time.elapsed_secs_f64();
    let ready = r.expected > 0 && r.ready == r.expected;
    let Some(p) = r.proof.as_mut() else { return };
    if !ready || now < 4.2 {
        return;
    };
    let start = *p.start.get_or_insert(now);
    let elapsed = now - start;
    for key in p.keys.drain(..) {
        send_key(&mut keys, window, key, ButtonState::Released);
    }
    let pulse = |key, p: &mut Proof, keys: &mut MessageWriter<KeyboardInput>| {
        send_key(keys, window, key, ButtonState::Pressed);
        p.keys.push(key);
    };
    match p.phase {
        0 if elapsed >= 0.35 => {
            pulse(KeyCode::F12, p, &mut keys);
            p.phase = 1;
        }
        1 if elapsed >= 0.95 => {
            pulse(KeyCode::KeyP, p, &mut keys);
            p.phase = 2;
        }
        2 if elapsed >= 1.55 => {
            for k in [KeyCode::KeyD, KeyCode::KeyQ, KeyCode::ArrowLeft] {
                send_key(&mut keys, window, k, ButtonState::Pressed)
            }
            p.phase = 3;
        }
        3 if elapsed >= 2.35 => {
            for k in [KeyCode::KeyD, KeyCode::KeyQ, KeyCode::ArrowLeft] {
                send_key(&mut keys, window, k, ButtonState::Released)
            }
            pulse(KeyCode::BracketLeft, p, &mut keys);
            pulse(KeyCode::Minus, p, &mut keys);
            p.phase = 4;
        }
        4 if elapsed >= 2.75 => {
            pulse(KeyCode::KeyG, p, &mut keys);
            p.phase = 5;
        }
        5 if elapsed >= 3.15 => {
            pulse(KeyCode::KeyH, p, &mut keys);
            p.phase = 6;
        }
        6 if elapsed >= 3.65 => {
            pulse(KeyCode::F12, p, &mut keys);
            p.phase = 7;
        }
        7 if elapsed >= 4.36 => {
            pulse(KeyCode::KeyH, p, &mut keys);
            p.phase = 8;
        }
        8 if elapsed >= 4.80 => {
            pulse(KeyCode::KeyG, p, &mut keys);
            p.phase = 9;
        }
        9 if elapsed >= 5.35 => {
            pulse(KeyCode::Escape, p, &mut keys);
            p.phase = 10;
        }
        _ => {}
    }
}
fn proof_record(
    mut r: ResMut<Run>,
    window: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Transform, &Projection, &Exposure, &RenderLayers, &Camera), With<GameCam>>,
    focus: Res<InputFocus>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time<Real>>,
) {
    let now = time.elapsed_secs_f64();
    let actual = window
        .single()
        .ok()
        .map(|w| (w.physical_width(), w.physical_height()));
    let wanted = r.physical;
    let final_ok = r.exit_ok
        && r.shot == 1
        && r.denied >= 1
        && r.session.is_none()
        && r.initial.as_ref().is_some_and(|s| {
            cam.single()
                .is_ok_and(|(t, p, e, l, c)| snapshot_matches(s, t, p, e, l, c, &focus))
        });
    let shot = r.shot;
    let denied = r.denied;
    let restore = r.exit_ok;
    let path = r.out.clone();
    let active = r.session.is_some();
    let state = if active {
        if r.session.as_ref().unwrap().show_controls {
            "photo-controls"
        } else {
            "photo-clean"
        }
    } else {
        "game"
    };
    let Some(p) = r.proof.as_mut() else { return };
    if now > 45. {
        eprintln!("E183 proof timeout");
        exit.write(AppExit::error());
        return;
    }
    let Some(start) = p.start else { return };
    let elapsed = now - start;
    if elapsed >= 6.5 && !p.pending_frame {
        if p.phase == 10 && p.frame >= 24 && final_ok && actual == Some(wanted) {
            println!(
                "E183 PROOF PASS frames={} exact={}x{} shot={shot} denied={denied} restored={restore}",
                p.frame, wanted.0, wanted.1
            );
            exit.write(AppExit::Success);
        } else {
            eprintln!(
                "E183 PROOF FAIL frames={} restore={restore} shot={shot} denied={denied} actual={actual:?} final_ok={final_ok}",
                p.frame
            );
            exit.write(AppExit::error());
        }
        return;
    }
    if elapsed - p.last_capture < 0.091 || p.pending_frame || actual != Some(wanted) {
        return;
    }
    let f = p.frame;
    let path = path.join(format!("frame-{f:03}.png"));
    let mut save = save_to_disk(path);
    p.pending_frame = true;
    p.last_capture = elapsed;
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut run: ResMut<Run>| {
            let size = event.image.texture_descriptor.size;
            let correct = (size.width, size.height) == run.physical;
            let data = event
                .image
                .data
                .as_ref()
                .map(|v| v.iter().step_by(1013).copied().max().unwrap_or(0))
                .unwrap_or(0);
            let Some(proof) = run.proof.as_mut() else {
                return;
            };
            proof.pending_frame = false;
            if correct && data > 40 {
                save(event);
                proof.frame += 1;
                println!("E183 FRAME {f:03} t={elapsed:.4} {state}");
            }
        },
    );
}
