//! E168 - two nature compositions shown natively, at overview and eye level.
//! cargo run --example studio_e168 -- <fresh-output-directory>
#[path = "../src/studio/nature/mod.rs"]
mod nature;

use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetId, AssetPlugin, RenderAssetUsages},
    camera::{RenderTarget, visibility::RenderLayers},
    gltf::{GltfAssetLabel, GltfMaterialName},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use nature::{NatureLibrary, Palette};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Resource)]
struct Run {
    library: NatureLibrary,
    output: PathBuf,
    expected: usize,
    ready: usize,
    frames: u32,
    settled: u32,
    stage: u8,
    targets: Vec<(String, Handle<Image>)>,
}
#[derive(Resource, Default)]
struct VariantCache(HashMap<(AssetId<StandardMaterial>, Palette), Handle<StandardMaterial>>);
#[derive(Component)]
struct Plant(Palette);
#[derive(Component)]
struct ShadowBlock;
#[derive(Component)]
struct Sun;
#[derive(Component)]
struct WalkCam {
    coast: bool,
    base: f32,
}

fn main() -> AppExit {
    let Some(output) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: studio_e168 <fresh-output-directory>");
        return AppExit::error();
    };
    if output.exists() {
        eprintln!("Output folder already exists: {}", output.display());
        return AppExit::error();
    }
    let Ok(root) = std::env::current_dir().map(|p| p.join("assets")) else {
        return AppExit::error();
    };
    let library = match NatureLibrary::load(&root) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Nature: {e}");
            return AppExit::error();
        }
    };
    if let Err(e) = std::fs::create_dir_all(&output) {
        eprintln!("Output: {e}");
        return AppExit::error();
    }
    App::new()
        .insert_resource(Run {
            library,
            output,
            expected: 0,
            ready: 0,
            frames: 0,
            settled: 0,
            stage: 0,
            targets: vec![],
        })
        .init_resource::<VariantCache>()
        .insert_resource(ClearColor(Color::srgb(0.43, 0.72, 0.89)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.81, 0.91, 1.),
            brightness: 880.,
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

/// Two showcase-only continuous surfaces. Ground function doubles as exact
/// anchor sampling. Water and shoreline here are composition, no gameplay.
fn coastline(z: f32) -> f32 {
    3.6 + 1.25 * (z * 0.39).sin() + 0.5 * (0.72 * z).cos()
}
fn ground(coast: bool, x: f32, z: f32) -> f32 {
    if coast {
        let d = coastline(z) - x;
        let inland = (d / 4.0).clamp(0., 1.);
        let dunes = 0.16 * (0.45 * x + 0.32 * z).sin() + 0.13 * (0.63 * z - 0.1 * x).cos();
        if d < 0. {
            -0.10 - (0.22 * (-d)).min(1.65)
        } else {
            -0.1 + 1.10 * inland
                + (dunes
                    + 1.9 * ((-x - 5.0) / 14.0).clamp(0., 1.)
                    + 0.65 * ((-z - 7.0) / 10.0).clamp(0., 1.))
                    * inland
        }
    } else {
        0.14 * (x * 0.32 + z * 0.21).sin()
            + 0.20 * (z * 0.32 - 0.17 * x).cos()
            + 0.65 * ((x.abs() - 3.5) / 10.0).clamp(0., 1.)
            + 1.6 * ((-z - 5.0) / 13.0).clamp(0., 1.).powi(2)
    }
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn surface_color(coast: bool, x: f32, z: f32) -> [f32; 4] {
    let v = (0.5 + 0.24 * (x * 0.58 + z * 0.47).sin() + 0.18 * (x * 0.39 - z * 0.87).cos())
        .clamp(0., 1.);
    let fine = 0.065 * (x * 6.1 + z * 4.7).sin() * (x * 3.8 - z * 7.4).cos();
    let lush = mix(
        [0.037, 0.16, 0.065],
        [0.12, 0.31, 0.12],
        (v + fine).clamp(0., 1.),
    );
    let path = (2.0 - (x - 0.7 * (z * 0.34).sin()).abs()).clamp(0., 1.);
    let rgb = if coast {
        let wet = mix([0.18, 0.28, 0.22], [0.48, 0.42, 0.25], v);
        let d = coastline(z) - x;
        mix(wet, lush, ((d - 0.6) / 2.8).clamp(0., 1.))
    } else {
        mix(lush, [0.24, 0.23, 0.12], path * 0.66)
    };
    [rgb[0], rgb[1], rgb[2], 1.]
}
fn surface(coast: bool) -> Mesh {
    let n = 141u32;
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 / (n - 1) as f32 - 0.5) * 48.;
            let z = (j as f32 / (n - 1) as f32 - 0.5) * 45.;
            let y = ground(coast, x, z);
            let dx = ground(coast, x + 0.03, z) - ground(coast, x - 0.03, z);
            let dz = ground(coast, x, z + 0.03) - ground(coast, x, z - 0.03);
            pos.push([x, y, z]);
            nor.push(Vec3::new(-dx, 0.06, -dz).normalize().to_array());
            col.push(surface_color(coast, x, z));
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

fn setup(
    mut commands: Commands,
    mut r: ResMut<Run>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let earth = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.98,
        ..default()
    });
    let water = mats.add(StandardMaterial {
        base_color: Color::srgb(0.018, 0.44, 0.65),
        perceptual_roughness: 0.36,
        reflectance: 0.5,
        ..default()
    });
    let shadow_m = mats.add(StandardMaterial {
        base_color: Color::srgb(0.30, 0.44, 0.47),
        ..default()
    });
    let bar_m = [
        mats.add(StandardMaterial {
            base_color: Color::srgb(0.96, 0.92, 0.78),
            ..default()
        }),
        mats.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.28, 0.33),
            ..default()
        }),
    ];
    let segment = meshes.add(Cuboid::new(0.098, 0.016, 0.12));
    let glove = server.load(GltfAssetLabel::Scene(0).from_asset("models/player/hand_r.glb"));
    let groups = [
        (
            "forest_clearing",
            -250.,
            false,
            Vec3::new(5.5, 11.6, 18.1),
            Vec3::new(-1.3, 0.9, -4.4),
            Vec3::new(-2.5, 2.1, 7.7),
            Vec3::new(-5.3, 1.2, 1.5),
            Vec2::new(-3.5, 4.2),
        ),
        (
            "rocky_coast",
            250.,
            true,
            Vec3::new(12.1, 11.7, 17.4),
            Vec3::new(-3.1, 0.9, -4.1),
            Vec3::new(-4.3, 2.25, 10.6),
            Vec3::new(0.3, 1.0, 4.2),
            Vec2::new(-1.9, 8.1),
        ),
    ];
    for (name, base, coast, overview, overview_at, detail, detail_at, ruler) in groups {
        let offset = Vec3::new(base, 0., 0.);
        let instances = r
            .library
            .instances(name, 168)
            .expect("validated E168 group");
        let tris: u32 = instances.iter().map(|x| x.triangles).sum();
        let title = r
            .library
            .recipes
            .groups
            .iter()
            .find(|g| g.id == name)
            .unwrap()
            .title
            .as_str();
        let max_height = instances.iter().map(|x| x.height_m).fold(0., f32::max);
        assert!(instances.iter().all(|x| x.anchor == "Ground"
            && x.canopy_radius_m > 0.
            && !x.kind.is_empty()
            && !x.key.is_empty()));
        println!("E168 {title}: maximum authored height {max_height:.2} m");
        println!(
            "E168 {name}: {} E92 instances, {tris} source triangles",
            instances.len()
        );
        r.expected += instances.len() + 1;
        commands.spawn((
            Mesh3d(meshes.add(surface(coast))),
            MeshMaterial3d(earth.clone()),
            Transform::from_translation(offset),
        ));
        if coast {
            // The plane crosses the continuous sloped bed; no raised ribbon,
            // overlapping coplanar edge or floating boundary.
            commands.spawn((
                Mesh3d(meshes.add(Plane3d::default().mesh().size(35., 54.))),
                MeshMaterial3d(water.clone()),
                Transform::from_translation(offset + Vec3::new(10., -0.065, 0.)),
            ));
        }
        for inst in instances {
            let p = inst.offset_xz;
            // Sample the sloped support ring, especially wide downhill rock feet.
            // Ground pivot stays authoritative; only this fixture computes its
            // contact height. Anchor is embedded, not left hovering at center.
            let surface_radius = if inst.kind == "rock" {
                inst.canopy_radius_m * 0.82
            } else if inst.kind == "tree" {
                inst.canopy_radius_m * 0.14
            } else {
                inst.canopy_radius_m * 0.32
            };
            let mut support = ground(coast, p.x, p.y);
            for k in 0..16 {
                let t = std::f32::consts::TAU * k as f32 / 16.;
                support = support.min(ground(
                    coast,
                    p.x + t.cos() * surface_radius,
                    p.y + t.sin() * surface_radius,
                ));
            }
            let xyz = offset + Vec3::new(p.x, support - 0.032, p.y);
            commands
                .spawn((
                    WorldAssetRoot(
                        server.load(GltfAssetLabel::Scene(0).from_asset(inst.path.clone())),
                    ),
                    Plant(inst.palette),
                    inst.transform_on_surface(xyz, Vec3::Y),
                ))
                .observe(paint);
        }
        commands
            .spawn((
                WorldAssetRoot(glove.clone()),
                Transform::from_translation(
                    offset + Vec3::new(ruler.x, ground(coast, ruler.x, ruler.y) + 0.08, ruler.y),
                )
                .with_rotation(
                    Quat::from_rotation_y(0.65)
                        * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                ),
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Run>| s.ready += 1);
        for n in 0..10 {
            let x = ruler.x - 0.45 + n as f32 * 0.1;
            let z = ruler.y + 0.22;
            commands.spawn((
                Mesh3d(segment.clone()),
                MeshMaterial3d(bar_m[n % 2].clone()),
                Transform::from_translation(offset + Vec3::new(x, ground(coast, x, z) + 0.016, z)),
            ));
        }
        // Opaque shadow caster is outside camera frusta; actual sun occlusion.
        commands.spawn((
            ShadowBlock,
            RenderLayers::layer(1),
            Visibility::Hidden,
            Mesh3d(meshes.add(Cuboid::new(45., 0.22, 38.))),
            MeshMaterial3d(shadow_m.clone()),
            Transform::from_translation(offset + Vec3::new(-22., 17., 9.5)),
        ));
        for (s, w, h, eye, target) in [
            ("overview", 1600, 1000, overview, overview_at),
            ("detail", 1280, 800, detail, detail_at),
        ] {
            let mut img = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
            img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            let handle = images.add(img);
            let mut camera = commands.spawn((
                Camera3d::default(),
                RenderTarget::Image(handle.clone().into()),
                Transform::from_translation(offset + eye).looking_at(offset + target, Vec3::Y),
            ));
            if s == "detail" {
                camera.insert(WalkCam { coast, base });
            }
            r.targets.push((format!("{name}-{s}"), handle));
        }
    }
    commands.spawn((
        Sun,
        RenderLayers::layer(0).with(1),
        DirectionalLight {
            illuminance: 12_500.,
            color: Color::srgb(1., 0.93, 0.80),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-26., 20., 11.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
fn paint(
    event: On<WorldInstanceReady>,
    mut state: ResMut<Run>,
    plant: Query<&Plant>,
    children: Query<&Children>,
    materials_at: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<VariantCache>,
    mut commands: Commands,
) {
    let palette = plant.get(event.entity).unwrap().0;
    state.ready += 1;
    if palette == Palette::Native {
        return;
    }
    for child in children.iter_descendants(event.entity) {
        let Ok((name, material)) = materials_at.get(child) else {
            continue;
        };
        let lower = name.0.to_lowercase();
        if !(lower.contains("leaves")
            || lower.contains("grass")
            || lower.contains("reed")
            || lower.contains("dry_tuft"))
        {
            continue;
        }
        let k = (material.0.id(), palette);
        let h = if let Some(h) = cache.0.get(&k) {
            h.clone()
        } else {
            let Some(m) = materials.get(material.0.id()) else {
                continue;
            };
            let mut v = m.clone();
            let c = v.base_color.to_linear();
            let t = palette.foliage_multiplier();
            v.base_color = Color::linear_rgba(
                (c.red * t[0]).min(1.),
                (c.green * t[1]).min(1.),
                (c.blue * t[2]).min(1.),
                c.alpha,
            );
            let h = materials.add(v);
            cache.0.insert(k, h.clone());
            h
        };
        commands.entity(child).insert(MeshMaterial3d(h));
    }
}
fn path(output: &Path, name: &str, shade: bool) -> PathBuf {
    output.join(format!(
        "{}-{}.png",
        name,
        if shade { "shade" } else { "sun" }
    ))
}
fn capture(
    mut commands: Commands,
    mut r: ResMut<Run>,
    mut wall: Query<&mut Visibility, With<ShadowBlock>>,
    cache: Res<VariantCache>,
    mut walking: Query<(&WalkCam, &mut Transform)>,
    mut exit: MessageWriter<AppExit>,
) {
    r.frames += 1;
    if r.frames > 1800 {
        eprintln!(
            "E168 timeout ready {} / {} stage {}",
            r.ready, r.expected, r.stage
        );
        exit.write(AppExit::error());
        return;
    }
    if r.ready != r.expected {
        return;
    }
    r.settled += 1;
    let complete = |r: &Run, shade| {
        r.targets.iter().all(|(name, _)| {
            path(&r.output, name, shade)
                .metadata()
                .is_ok_and(|m| m.len() > 1024)
        })
    };
    if r.stage == 0 && r.settled >= 120 {
        for (s, h) in &r.targets {
            commands
                .spawn(Screenshot::image(h.clone()))
                .observe(save_to_disk(path(&r.output, s, false)));
        }
        r.stage = 1;
    } else if r.stage == 1 && complete(&r, false) {
        for mut v in &mut wall {
            *v = Visibility::Visible;
        }
        r.stage = 2;
        r.settled = 0;
    } else if r.stage == 2 && r.settled >= 120 {
        for (s, h) in &r.targets {
            commands
                .spawn(Screenshot::image(h.clone()))
                .observe(save_to_disk(path(&r.output, s, true)));
        }
        r.stage = 3;
    } else if r.stage == 3 && complete(&r, true) {
        for mut v in &mut wall {
            *v = Visibility::Hidden;
        }
        r.stage = 4;
        r.settled = 0;
    } else if r.stage == 4 {
        let travel = ((r.settled.saturating_sub(40)) as f32 / 160.).clamp(0., 1.);
        for (c, mut t) in &mut walking {
            let (x, z, tx, tz) = if c.coast {
                (
                    -4.65 + travel * 0.32,
                    10.8 - travel * 6.6,
                    0.2 + travel * 0.1,
                    5.3 - travel * 8.0,
                )
            } else {
                (
                    -2.0 + 1.25 * travel,
                    8. - travel * 7.,
                    -4.9 + 2.7 * travel,
                    0.5 - travel * 7.0,
                )
            };
            let eye = Vec3::new(c.base + x, ground(c.coast, x, z) + 1.62, z);
            let target = Vec3::new(c.base + tx, ground(c.coast, tx, tz) + 1.02, tz);
            *t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        }
        // Capture at native frame boundaries with actual camera updates.
        // Capture occurs two frames after a sample boundary to allow settling.
        if r.settled >= 45 && r.settled <= 205 && (r.settled - 45) % 40 == 0 {
            let n = (r.settled - 45) / 40;
            for (name, h) in r
                .targets
                .iter()
                .filter(|(name, _)| name.ends_with("-detail"))
            {
                let out = r.output.join(format!("{name}-walk-{n:02}.png"));
                commands
                    .spawn(Screenshot::image(h.clone()))
                    .observe(save_to_disk(out));
            }
        }
        if r.settled > 250
            && r.targets
                .iter()
                .filter(|(name, _)| name.ends_with("-detail"))
                .all(|(name, _)| {
                    (0..5).all(|n| {
                        r.output
                            .join(format!("{name}-walk-{n:02}.png"))
                            .metadata()
                            .is_ok_and(|m| m.len() > 1024)
                    })
                })
        {
            r.stage = 5;
        }
    } else if r.stage == 5 {
        println!(
            "E168 complete: {} imported instances, {} cached tint-materials, eight light/shade frames + ten native walkthrough frames",
            r.ready,
            cache.0.len()
        );
        exit.write(AppExit::Success);
    }
}
