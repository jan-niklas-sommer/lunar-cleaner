//! E167 native Bevy import check: same camera and light for each original/export.
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::{PerspectiveProjection, Projection, RenderTarget},
    gltf::{GltfAssetLabel, GltfMaterialName},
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
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};

#[derive(Deserialize)]
struct Expected {
    anchors: BTreeMap<String, Vec<f32>>,
    materials: BTreeMap<String, Vec<String>>,
}
#[derive(Resource)]
struct Probe {
    asset: String,
    prefix: PathBuf,
    expected: Expected,
    tool: bool,
    ready: bool,
    warm: u32,
    ticks: u32,
    requested: bool,
    images: Vec<Handle<Image>>,
}
const VIEWS: [&str; 4] = ["front", "rear", "detail", "far"];
impl Probe {
    fn paths(&self) -> Vec<PathBuf> {
        VIEWS
            .iter()
            .map(|name| PathBuf::from(format!("{}-{name}.png", self.prefix.display())))
            .collect()
    }
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 5 || !matches!(args[0].as_str(), "tool" | "vehicle") {
        eprintln!("studio_e167 tool|vehicle ASSET_ROOT GLB_RELATIVE EXPECTED_TOML OUTPUT_PREFIX");
        return AppExit::error();
    }
    let expectation = std::fs::read_to_string(&args[3])
        .ok()
        .and_then(|s| toml::from_str::<Expected>(&s).ok());
    let Some(expected) = expectation else {
        eprintln!("Invalid expected TOML: {}", args[3]);
        return AppExit::error();
    };
    let root = std::fs::canonicalize(&args[1]).expect("Asset root");
    let probe = Probe {
        asset: args[2].clone(),
        prefix: PathBuf::from(&args[4]),
        expected,
        tool: args[0] == "tool",
        ready: false,
        warm: 0,
        ticks: 0,
        requested: false,
        images: Vec::new(),
    };
    if probe.paths().iter().any(|p| p.exists()) {
        eprintln!("Refusing to overwrite screenshots");
        return AppExit::error();
    }
    App::new()
        .insert_resource(probe)
        .insert_resource(ClearColor(Color::srgb(0.20, 0.29, 0.38)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.72, 0.83, 0.99),
            brightness: 220.,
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
            1. / 60.,
        )))
        .add_systems(Startup, setup)
        .add_systems(Update, capture)
        .run()
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut p: ResMut<Probe>,
) {
    commands
        .spawn(WorldAssetRoot(
            server.load(GltfAssetLabel::Scene(0).from_asset(p.asset.clone())),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Probe>| s.ready = true);
    let center = if p.tool {
        Vec3::new(0., 0.045, 0.)
    } else {
        Vec3::new(0., 1.16, 0.)
    };
    let scale = if p.tool { 0.24 } else { 5.5 };
    let offsets = [
        Vec3::new(1.05, 0.62, -1.45),
        Vec3::new(-1.1, 0.57, 1.35),
        Vec3::new(0.52, 0.31, -0.83),
        Vec3::new(-1.85, 1.15, -3.0),
    ];
    for offset in offsets {
        let mut im = Image::new_target_texture(900, 620, TextureFormat::Rgba8UnormSrgb, None);
        im.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let h = images.add(im);
        commands.spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 46f32.to_radians(),
                near: if p.tool { 0.002 } else { 0.03 },
                ..default()
            }),
            RenderTarget::Image(h.clone().into()),
            Transform::from_translation(center + offset * scale).looking_at(center, Vec3::Y),
        ));
        p.images.push(h);
    }
    for (pos, color, lux) in [
        (Vec3::new(-3., 4., -5.), Color::srgb(1., 0.94, 0.82), 8500.),
        (Vec3::new(4., 2., -1.), Color::srgb(0.66, 0.82, 1.), 3200.),
        (Vec3::new(2., 3., 5.), Color::srgb(0.96, 0.87, 0.74), 4200.),
    ] {
        commands.spawn((
            DirectionalLight {
                color,
                illuminance: lux,
                ..default()
            },
            Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}
fn capture(
    mut commands: Commands,
    mut p: ResMut<Probe>,
    names: Query<(&Name, &GlobalTransform)>,
    instances: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    mut exit: MessageWriter<AppExit>,
) {
    p.ticks += 1;
    if p.ticks > 900 {
        eprintln!(
            "E167 timed out: {} ready={} warm={}",
            p.asset, p.ready, p.warm
        );
        exit.write(AppExit::error());
        return;
    }
    if !p.ready {
        return;
    }
    let mut mat_names = BTreeMap::new();
    for (name, handle) in &instances {
        let Some(mat) = materials.get(&handle.0) else {
            return;
        };
        let maps = [
            ("baseColorTexture", &mat.base_color_texture),
            ("normalTexture", &mat.normal_map_texture),
            ("metallicRoughnessTexture", &mat.metallic_roughness_texture),
            ("occlusionTexture", &mat.occlusion_texture),
            ("emissiveTexture", &mat.emissive_texture),
        ];
        let mut roles = BTreeSet::new();
        for (role, h) in maps {
            if let Some(h) = h {
                let Some(im) = images.get(h) else {
                    return;
                };
                if im.width() == 0 || im.height() == 0 {
                    return;
                }
                roles.insert(role.to_owned());
            }
        }
        mat_names.insert(name.0.to_string(), roles);
    }
    let expected_mats: BTreeMap<_, _> = p
        .expected
        .materials
        .iter()
        .map(|(n, r)| (n.clone(), r.iter().cloned().collect::<BTreeSet<_>>()))
        .collect();
    if mat_names != expected_mats {
        eprintln!(
            "E167 material contract mismatch {}\nactual={mat_names:?}\nexpected={expected_mats:?}",
            p.asset
        );
        exit.write(AppExit::error());
        return;
    }
    let mut seen = BTreeSet::new();
    let mut max_error = 0f32;
    for (name, t) in &names {
        if let Some(expect) = p.expected.anchors.get(name.as_str()) {
            if !seen.insert(name.to_string()) || expect.len() != 16 {
                eprintln!("E167 invalid/duplicated anchor {name}");
                exit.write(AppExit::error());
                return;
            }
            let m = t.to_matrix().to_cols_array();
            for (a, b) in m.iter().zip(expect) {
                max_error = max_error.max((a - b).abs());
            }
        }
    }
    if seen.len() != p.expected.anchors.len() || max_error > 0.00005 {
        eprintln!("E167 anchor mismatch seen={seen:?} max_error={max_error}");
        exit.write(AppExit::error());
        return;
    }
    p.warm += 1;
    if p.warm < 35 {
        return;
    }
    if !p.requested {
        println!(
            "E167_BEVY_READY asset={} anchors={} max_matrix_error={max_error:e} materials={} texture_roles={} warm_frames={}",
            p.asset,
            seen.len(),
            mat_names.len(),
            mat_names.values().map(BTreeSet::len).sum::<usize>(),
            p.warm
        );
        for (im, file) in p.images.iter().zip(p.paths()) {
            commands
                .spawn(Screenshot::image(im.clone()))
                .observe(save_to_disk(file));
        }
        p.requested = true;
    }
    if p.paths()
        .iter()
        .all(|p| p.metadata().is_ok_and(|m| m.len() > 1024))
    {
        println!("E167_NATIVE_PASS {}", p.asset);
        exit.write(AppExit::Success);
    }
}
