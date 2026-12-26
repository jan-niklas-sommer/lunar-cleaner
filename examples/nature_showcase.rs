//! Headless E92 material review, using the same actual Bevy loader and importer
//! as ModelRegistry, with real shadow-map occlusion and a metre-scale glove.
//! cargo run --example nature_showcase -- <absolute-output-prefix>
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::RenderTarget,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine2,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use serde::Deserialize;
use std::{path::PathBuf, time::Duration};

#[derive(Deserialize)]
struct Manifest {
    models: Vec<ModelEntry>,
    textures: Vec<TextureEntry>,
    unique_texture_gpu_bytes: u64,
}
#[derive(Deserialize)]
struct ModelEntry {
    key: String,
    path: String,
    source_id: String,
}
#[derive(Deserialize)]
struct TextureEntry {
    path: String,
    source_id: String,
    color_space: String,
    width: u32,
    height: u32,
    mip_levels: u32,
    gpu_rgba8_bytes: u64,
}
#[derive(Resource)]
struct Review {
    manifest: Manifest,
    prefix: PathBuf,
    frames: u32,
    ready: usize,
    audit: bool,
    lit_at: Option<u32>,
    sun_requested: bool,
    shaded_at: Option<u32>,
    shade_requested: bool,
    targets: Vec<Handle<Image>>,
}
#[derive(Component)]
struct ShadowWall;

fn main() -> AppExit {
    let Some(prefix) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("Output prefix required");
        return AppExit::error();
    };
    let root = std::env::current_dir().unwrap().join("assets");
    let mut manifest: Manifest =
        toml::from_str(&std::fs::read_to_string(root.join("nature/manifest.toml")).unwrap())
            .unwrap();
    // Default is the exact original E92 library review; optional original
    // E107 region forms use the same metre ruler, camera and sunlight/shadow.
    let originals = std::env::args().nth(2).as_deref() == Some("biomes");
    manifest
        .models
        .retain(|m| (m.source_id == "E107_original") == originals);
    if originals {
        manifest.textures.retain(|t| t.source_id == "Ice002_1K-PNG");
        manifest.unique_texture_gpu_bytes =
            manifest.textures.iter().map(|t| t.gpu_rgba8_bytes).sum();
    }
    let state = Review {
        manifest,
        prefix,
        frames: 0,
        ready: 0,
        audit: false,
        lit_at: None,
        sun_requested: false,
        shaded_at: None,
        shade_requested: false,
        targets: vec![],
    };
    if [false, true]
        .into_iter()
        .any(|shade| paths(&state, shade).iter().any(|p| p.exists()))
    {
        eprintln!("Refusing to overwrite review images");
        return AppExit::error();
    }
    App::new()
        .insert_resource(state)
        .insert_resource(ClearColor(Color::srgb(0.10, 0.145, 0.20)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb_u8(0x90, 0xA9, 0xD0),
            brightness: 650.,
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
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .add_systems(Startup, setup)
        .add_systems(Update, review)
        .run()
}
fn paths(r: &Review, shade: bool) -> [PathBuf; 2] {
    let label = if shade { "shade" } else { "sun" };
    [
        PathBuf::from(format!("{}-{}-overview.png", r.prefix.display(), label)),
        PathBuf::from(format!("{}-{}-detail.png", r.prefix.display(), label)),
    ]
}
fn model_location(key: &str) -> (f32, f32, f32) {
    // All transforms are 1:1 metres; only layout and deterministic yaw change.
    match key {
        "pine_a" => (-7.0, -4.5, 0.2),
        "pine_b" => (-2.0, -5.0, -0.5),
        "birch_a" => (3.4, -5.2, 0.4),
        "birch_b" => (7.5, -4.6, -0.2),
        "pine_sapling" => (-5.9, -0.8, 0.9),
        "pine_sparse" => (0.6, -0.8, 0.4),
        "stone_tall" => (5.0, -0.7, -0.5),
        "stone_cluster" => (8.3, 1.3, 0.8),
        "bush_a" => (-7.9, 2.1, 0.7),
        "bush_flowering" => (-4.2, 2.1, -0.6),
        "plant_flowering" => (-2.3, 3.8, 0.4),
        "stone_a" => (3.7, 2.2, -0.8),
        "stone_b" => (6.2, 3.7, 0.7),
        "grass_a" => (-1.0, 4.0, 0.2),
        "grass_sparse" => (-0.2, 4.3, 0.5),
        "moss_patch_a" => (1.1, 4.1, -0.7),
        "fungus_spire" => (-3.0, -2.0, 0.3),
        "fungus_canopy" => (2.1, -2.3, -0.5),
        "fungus_cluster" => (-2.0, 2.2, 0.2),
        "basalt_spire" => (5.0, -0.7, -0.5),
        "basalt_cluster" => (3.4, 2.2, -0.8),
        "dry_tuft" => (-0.8, 4.0, 0.2),
        "coastal_reed" => (1.0, 4.3, -0.7),
        _ => panic!("New model lacks showcase arrangement: {key}"),
    }
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<Review>,
) {
    for entry in &state.manifest.models {
        let (x, z, yaw) = model_location(&entry.key);
        commands
            .spawn((
                WorldAssetRoot(
                    server.load(GltfAssetLabel::Scene(0).from_asset(entry.path.clone())),
                ),
                Transform::from_xyz(x, 0., z).with_rotation(Quat::from_rotation_y(yaw)),
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Review>| s.ready += 1);
    }
    commands
        .spawn((
            WorldAssetRoot(
                server.load(GltfAssetLabel::Scene(0).from_asset("models/player/hand_r.glb")),
            ),
            Transform::from_xyz(0.25, 0.09, 4.65).with_rotation(
                Quat::from_rotation_y(0.8) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Review>| s.ready += 1);
    // Flat neutral review floor. Ice detail strip uses actual three maps and
    // a known 1m repeat, permitting direct seam/repetition judgement.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(27., 20.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.39, 0.43, 0.43),
            perceptual_roughness: 0.94,
            ..default()
        })),
        Transform::from_xyz(0., -0.01, 0.),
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
    let mut ice_plane: Mesh = Plane3d::default().mesh().size(11., 2.8).build();
    ice_plane
        .generate_tangents()
        .expect("ice review plane UV tangents");
    commands.spawn((
        Mesh3d(meshes.add(ice_plane)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(ice_handle("color", true)),
            normal_map_texture: Some(ice_handle("normal", false)),
            metallic_roughness_texture: Some(ice_handle("metallic_roughness", false)),
            metallic: 0.,
            perceptual_roughness: 1.,
            uv_transform: Affine2::from_scale(Vec2::new(11., 2.8)),
            ..default()
        })),
        Transform::from_xyz(0., 0.005, 6.65),
    ));
    // 1 m ruler (ten segments of 10 cm), glove is model's unchanged size.
    let ruler_colors = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.85, 0.88, 0.92),
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.20, 0.25),
            ..default()
        }),
    ];
    let segment = meshes.add(Cuboid::new(0.10, 0.017, 0.12));
    for n in 0..10 {
        commands.spawn((
            Mesh3d(segment.clone()),
            MeshMaterial3d(ruler_colors[n % 2].clone()),
            Transform::from_xyz(n as f32 * 0.10 - 0.5, 0.015, 5.02),
        ));
    }
    commands.spawn((
        ShadowWall,
        Visibility::Hidden,
        Mesh3d(meshes.add(Cuboid::new(0.20, 24., 30.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.28, 0.32, 0.36),
            ..default()
        })),
        Transform::from_xyz(-12.4, 12., 0.),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 7500.,
            color: Color::srgb_u8(0xD6, 0xE6, 0xFF),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-30., 18., 0.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (width, height, at, focus) in [
        (
            1680,
            1050,
            Vec3::new(0., 9.2, 19.5),
            Vec3::new(0., 2.0, -0.8),
        ),
        (
            1280,
            920,
            Vec3::new(0.0, 1.35, 6.85),
            Vec3::new(0.0, 0.21, 4.48),
        ),
    ] {
        let mut image =
            Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        commands.spawn((
            Camera3d::default(),
            RenderTarget::Image(handle.clone().into()),
            Transform::from_translation(at).looking_at(focus, Vec3::Y),
        ));
        state.targets.push(handle);
    }
}

fn review(
    mut commands: Commands,
    mut r: ResMut<Review>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut wall: Query<&mut Visibility, With<ShadowWall>>,
    mut exit: MessageWriter<AppExit>,
) {
    r.frames += 1;
    if r.frames > 900 {
        eprintln!(
            "Review timed out: ready={} expected={} audit={}",
            r.ready,
            r.manifest.models.len() + 1,
            r.audit
        );
        exit.write(AppExit::error());
        return;
    }
    if r.ready != r.manifest.models.len() + 1 {
        return;
    }
    if !r.audit {
        let mut lines = Vec::new();
        let mut bytes = 0u64;
        for entry in &r.manifest.textures {
            let Some(handle) = server.get_handle::<Image>(entry.path.clone()) else {
                return;
            };
            let Some(image) = images.get(handle.id()) else {
                return;
            };
            let d = &image.texture_descriptor;
            let expected = if entry.color_space == "srgb" {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            };
            let count = d.mip_level_count;
            if d.size.width != entry.width
                || d.size.height != entry.height
                || count != entry.mip_levels
                || d.format != expected
            {
                eprintln!(
                    "Texture audit FAILED {}: {}x{} mip={} {:?}",
                    entry.path, d.size.width, d.size.height, count, d.format
                );
                exit.write(AppExit::error());
                return;
            }
            let actual = (0..count)
                .map(|i| (d.size.width >> i).max(1) as u64 * (d.size.height >> i).max(1) as u64 * 4)
                .sum::<u64>();
            if actual != entry.gpu_rgba8_bytes {
                eprintln!("Memory audit FAILED {}", entry.path);
                exit.write(AppExit::error());
                return;
            }
            bytes += actual;
            lines.push(format!(
                "{}: {}x{}, {:?}, {} mip levels, {} RGBA8 bytes",
                entry.path, d.size.width, d.size.height, d.format, count, actual
            ));
        }
        if bytes != r.manifest.unique_texture_gpu_bytes {
            exit.write(AppExit::error());
            return;
        }
        for line in lines {
            println!("{line}")
        }
        println!(
            "Imported {} unique model scenes + gameplay glove; GPU texture descriptors agree: {} bytes",
            r.manifest.models.len(),
            bytes
        );
        r.audit = true;
        r.lit_at = Some(r.frames);
    }
    if !r.sun_requested && r.frames > r.lit_at.unwrap() + 240 {
        for (i, p) in paths(&r, false).into_iter().enumerate() {
            commands
                .spawn(Screenshot::image(r.targets[i].clone()))
                .observe(save_to_disk(p));
        }
        r.sun_requested = true;
    }
    let complete = |state: &Review, shade| {
        paths(state, shade)
            .iter()
            .all(|p| p.metadata().is_ok_and(|m| m.len() > 1024))
    };
    if r.sun_requested && r.shaded_at.is_none() && complete(&r, false) {
        for mut v in &mut wall {
            *v = Visibility::Visible
        }
        r.shaded_at = Some(r.frames);
    }
    if !r.shade_requested && r.shaded_at.is_some_and(|f| r.frames > f + 120) {
        for (i, p) in paths(&r, true).into_iter().enumerate() {
            commands
                .spawn(Screenshot::image(r.targets[i].clone()))
                .observe(save_to_disk(p));
        }
        r.shade_requested = true;
    }
    if r.shade_requested && complete(&r, true) {
        println!("Rendered overview and glove/ice close-up in sunlight and actual shadow.");
        exit.write(AppExit::Success);
    }
}
