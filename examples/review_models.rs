//! Headless GPU review of an actual imported GLB. No game state, no UI, no audio.
//! cargo run --example review_models -- models/family/key.glb output-prefix [anchor]
#[path = "../src/models/early/trim_mips.rs"]
mod trim_mips;

use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::{RenderTarget, primitives::Aabb},
    gltf::GltfAssetLabel,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use std::{path::PathBuf, time::Duration};

#[derive(Resource)]
struct Review {
    asset: String,
    prefix: PathBuf,
    anchor: Option<String>,
    ready: bool,
    frames: u32,
    fitted: Option<u32>,
    requested: bool,
    images: Vec<Handle<Image>>,
    trim_azimuth: Option<f32>,
}
#[derive(Component)]
struct ReviewCamera(usize);
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let Some(asset) = args.next() else {
        eprintln!("GLB asset path required");
        return AppExit::error();
    };
    let Some(prefix) = args.next().map(PathBuf::from) else {
        eprintln!("Output prefix required");
        return AppExit::error();
    };
    let anchor = args.next();
    // Opt-in comparison. 1/front also works for the simple documented invocation;
    // turns use an explicit angle token, e.g. angle:145 (degrees).
    let trim_azimuth = std::env::var("EISPLANET_REVIEW_TRIM")
        .ok()
        .and_then(|v| match v.as_str() {
            "1" | "front" => Some(-118.0_f32),
            "rear" => Some(54.0),
            "side" => Some(0.0),
            _ => v
                .strip_prefix("angle:")
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite()),
        })
        .map(f32::to_radians);
    let r = Review {
        asset,
        trim_azimuth,
        prefix,
        anchor,
        ready: false,
        frames: 0,
        fitted: None,
        requested: false,
        images: Vec::new(),
    };
    if paths(&r).iter().any(|p| p.exists()) {
        eprintln!("Refusing to overwrite review images");
        return AppExit::error();
    }
    let root = std::env::current_dir()
        .unwrap()
        .join("assets")
        .to_string_lossy()
        .into_owned();
    App::new()
        .insert_resource(r)
        .insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.11)))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: if trim_azimuth.is_some() { 215.0 } else { 450.0 },
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root,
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
        .add_systems(Update, trim_mips::prepare)
        .add_systems(Update, review)
        .run()
}
fn paths(r: &Review) -> [PathBuf; 2] {
    let names = if r.trim_azimuth.is_some() {
        ["grazing", "far"]
    } else {
        ["overview", "detail"]
    };
    names.map(|suffix| PathBuf::from(format!("{}-{suffix}.png", r.prefix.display())))
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<Review>,
) {
    commands
        .spawn(WorldAssetRoot(server.load(
            GltfAssetLabel::Scene(0).from_asset(state.asset.clone()),
        )))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Review>| {
            s.ready = true;
        });
    for i in 0..2 {
        let mut image = Image::new_target_texture(1050, 760, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        commands.spawn((
            Camera3d::default(),
            RenderTarget::Image(handle.clone().into()),
            ReviewCamera(i),
            Transform::from_xyz(3., 2., 4.).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        state.images.push(handle);
    }
    let rig = if state.trim_azimuth.is_some() {
        [
            (Vec3::new(0.8, 0.3, -6.0), 14500.),
            (Vec3::new(-2., 4., 1.), 2800.),
            (Vec3::new(3., 1., 5.), 3600.),
        ]
    } else {
        [
            (Vec3::new(4., 8., 5.), 15000.),
            (Vec3::new(-8., 3., 1.), 6500.),
            (Vec3::new(2., 2., -7.), 9000.),
        ]
    };
    for (pos, intensity) in rig {
        commands.spawn((
            DirectionalLight {
                illuminance: intensity,
                ..default()
            },
            Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}
fn review(
    mut commands: Commands,
    mut s: ResMut<Review>,
    meshes: Query<(&Aabb, &GlobalTransform), With<Mesh3d>>,
    names: Query<(&Name, &GlobalTransform)>,
    mut cameras: Query<(&ReviewCamera, &mut Transform)>,
    mut exit: MessageWriter<AppExit>,
) {
    s.frames += 1;
    if s.frames > 900 {
        eprintln!(
            "Timed out: {} ready={} fitted={:?}",
            s.asset, s.ready, s.fitted
        );
        exit.write(AppExit::error());
        return;
    }
    if !s.ready {
        return;
    }
    if s.fitted.is_none() {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut n = 0;
        for (bounds, world) in &meshes {
            let c = Vec3::from(bounds.center);
            let h = Vec3::from(bounds.half_extents);
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    for z in [-1., 1.] {
                        let p = world.transform_point(c + h * Vec3::new(x, y, z));
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            n += 1;
        }
        if n == 0 || !lo.is_finite() || !hi.is_finite() {
            return;
        }
        let center = (lo + hi) * 0.5;
        let radius = ((hi - lo) * 0.5).length().max(0.04);
        let focus = s.anchor.as_ref().and_then(|a| {
            names
                .iter()
                .find(|(name, _)| name.as_str() == a)
                .map(|(_, t)| t.translation())
        });
        for (id, mut t) in &mut cameras {
            let (at, dist, dir) = if let Some(a) = s.trim_azimuth {
                let locked_direction = Vec3::new(a.cos(), 0.42, a.sin());
                if id.0 == 0 {
                    (focus.unwrap_or(center), radius * 2.85, locked_direction)
                } else {
                    (center, radius * 14.25, locked_direction)
                }
            } else if id.0 == 0 {
                (center, radius * 3.1, Vec3::new(1.3, 0.8, 1.8))
            } else if let Some(focus) = focus {
                (focus, (radius * 2.25).max(0.08), Vec3::new(-1., 0.6, -1.3))
            } else {
                (center, radius * 3.1, Vec3::new(-1.6, 0.45, -1.5))
            };
            *t = Transform::from_translation(at + dir.normalize() * dist).looking_at(at, Vec3::Y);
        }
        println!(
            "Asset {} imported with {} mesh bounds: {:?}..{:?}; detail anchor found={}",
            s.asset,
            n,
            lo,
            hi,
            focus.is_some()
        );
        s.fitted = Some(s.frames);
        return;
    }
    if !s.requested && s.frames > s.fitted.unwrap() + 45 {
        let ps = paths(&s);
        for i in 0..2 {
            commands
                .spawn(Screenshot::image(s.images[i].clone()))
                .observe(save_to_disk(ps[i].clone()));
        }
        s.requested = true;
    }
    if s.requested
        && paths(&s)
            .iter()
            .all(|p| p.metadata().is_ok_and(|m| m.len() > 1024))
    {
        println!("Rendered both GPU review images");
        exit.write(AppExit::Success);
    }
}
