//! Native (headless Bevy/Vulkan) controlled vehicle material QA; not a new game
//! cycle or gameplay camera. Actual day/night rigs, Camera anchor, pass-bys,
//! identical LOD distance, paint-only recolor; no game state is ever changed.
//! cargo run --example review_vehicle_trim -- models/transport/g_klasse.glb output-prefix
#[path = "../src/models/early/trim_mips.rs"]
mod trim_mips;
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
use std::{path::PathBuf, time::Duration};
const VIEWS: [&str; 4] = ["eye", "pass-front", "pass-side", "lod-distance"];
#[derive(Resource)]
struct Fixture {
    asset: String,
    prefix: PathBuf,
    ready: bool,
    phase: usize,
    ticks: u32,
    requested: bool,
    images: Vec<Handle<Image>>,
    fitted: bool,
    allow_paint: bool,
    low: bool,
    sweep: usize,
    sweep_pending: bool,
    warm: u32,
}
impl Fixture {
    fn phase_name(&self) -> &'static str {
        ["day", "night", "paint"][self.phase]
    }
    fn paths(&self) -> Vec<PathBuf> {
        VIEWS
            .iter()
            .map(|name| {
                PathBuf::from(format!(
                    "{}-{}-{}.png",
                    self.prefix.display(),
                    self.phase_name(),
                    name
                ))
            })
            .collect()
    }
    fn sweep_path(&self) -> PathBuf {
        PathBuf::from(format!(
            "{}-{}-motion-{:02}.png",
            self.prefix.display(),
            self.phase_name(),
            self.sweep
        ))
    }
    fn front(&self, angle: f32) -> Transform {
        let (center, scale, _) = self.view_scale();
        let direction = Quat::from_rotation_y(angle) * Vec3::new(-1.3, 0.57, -1.7).normalize();
        Transform::from_translation(center + direction * scale * 1.30).looking_at(center, Vec3::Y)
    }
    fn view_scale(&self) -> (Vec3, f32, f32) {
        // Fixed identical camera fit for full and reduced models. Distances
        // equal registry's nominal 100 m/140 m hysteresis center, not invented.
        if self.asset.contains("g_klasse") {
            (Vec3::new(0., 1.24, 0.), 4.7, 100.)
        } else if self.asset.contains("cessna") {
            (Vec3::new(0., 1.55, 0.55), 8.0, 100.)
        } else if self.asset.contains("unimog") {
            (Vec3::new(0., 1.52, -0.25), 6.2, 140.)
        } else if self.asset.contains("hovercraft") {
            (Vec3::new(0., 1.05, -0.65), 8.7, 140.)
        } else {
            (Vec3::new(0., 1.7, 0.), 16.8, 140.)
        }
    }
}
#[derive(Component)]
struct View(usize);
#[derive(Component)]
struct Rig(usize);
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let Some(asset) = args.next() else {
        return AppExit::error();
    };
    let Some(prefix) = args.next().map(PathBuf::from) else {
        return AppExit::error();
    };
    let low = asset.ends_with("_lod.glb");
    let allow_paint = args.any(|a| a == "--paint");
    let root = std::env::current_dir()
        .unwrap()
        .join("assets")
        .to_string_lossy()
        .into_owned();
    for phase in ["day", "night", "paint"] {
        for v in VIEWS {
            if PathBuf::from(format!("{}-{phase}-{v}.png", prefix.display())).exists() {
                eprintln!("Refuse to overwrite prior captures");
                return AppExit::error();
            }
        }
    }
    App::new()
        .insert_resource(Fixture {
            asset,
            prefix,
            ready: false,
            phase: 0,
            ticks: 0,
            requested: false,
            images: vec![],
            fitted: false,
            allow_paint,
            low,
            sweep: 0,
            sweep_pending: false,
            warm: 0,
        })
        .insert_resource(ClearColor(Color::srgb(0.075, 0.115, 0.17)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.57, 0.665, 0.815),
            brightness: 145.,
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
            1. / 60.,
        )))
        .add_systems(Startup, setup)
        .add_systems(Update, (trim_mips::prepare, capture))
        .run()
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut f: ResMut<Fixture>,
) {
    commands
        .spawn(WorldAssetRoot(
            server.load(GltfAssetLabel::Scene(0).from_asset(f.asset.clone())),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Fixture>| s.ready = true);
    for id in 0..4 {
        let mut im = Image::new_target_texture(1050, 760, TextureFormat::Rgba8UnormSrgb, None);
        im.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let h = images.add(im);
        commands.spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 60f32.to_radians(),
                near: 0.025,
                ..default()
            }),
            RenderTarget::Image(h.clone().into()),
            View(id),
            Transform::from_xyz(0., 2., 6.).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        f.images.push(h);
    }
    for (i, p) in [
        Vec3::new(-4.3, 4.0, -6.8),
        Vec3::new(5., 2., -2.),
        Vec3::new(2., 2., 7.),
    ]
    .into_iter()
    .enumerate()
    {
        commands.spawn((
            Rig(i),
            DirectionalLight::default(),
            Transform::from_translation(p).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}
fn lights(
    phase: usize,
    ambient: &mut GlobalAmbientLight,
    clear: &mut ClearColor,
    rig: &mut Query<(&Rig, &mut DirectionalLight)>,
) {
    let (a, c, levels) = if phase == 1 {
        (
            95.,
            Color::srgb(0.018, 0.035, 0.063),
            [
                (Color::srgb(0.43, 0.58, 0.86), 280.),
                (Color::srgb(1., 0.72, 0.44), 1100.),
                (Color::srgb(0.36, 0.52, 0.78), 300.),
            ],
        )
    } else {
        (
            145.,
            Color::srgb(0.075, 0.115, 0.17),
            [
                (Color::srgb(0.84, 0.9, 1.), 7500.),
                (Color::srgb(0.58, 0.68, 0.94), 1250.),
                (Color::srgb(0.88, 0.9, 1.), 1800.),
            ],
        )
    };
    ambient.brightness = a;
    clear.0 = c;
    for (id, mut l) in rig {
        let (color, lux) = levels[id.0];
        l.color = color;
        l.illuminance = lux;
    }
}
fn capture(
    mut commands: Commands,
    mut f: ResMut<Fixture>,
    names: Query<(&Name, &GlobalTransform)>,
    mut cameras: Query<(&View, &mut Transform)>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    mut rig: Query<(&Rig, &mut DirectionalLight)>,
    material_instances: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    mut exit: MessageWriter<AppExit>,
) {
    f.ticks += 1;
    if f.ticks > 1200 {
        eprintln!("Timed out: {} ready={} phase={}", f.asset, f.ready, f.phase);
        exit.write(AppExit::error());
        return;
    }
    if !f.ready {
        return;
    }
    if !f.fitted {
        let Some((_, anchor)) = names.iter().find(|(n, _)| n.as_str() == "Camera") else {
            return;
        };
        let eye = anchor.translation();
        let (center, scale, distance) = f.view_scale();
        for (v, mut t) in &mut cameras {
            *t = match v.0 {
                0 => Transform::from_translation(eye)
                    .looking_to(Vec3::new(0., -0.31, -0.95), Vec3::Y),
                1 => Transform::from_translation(
                    center + Vec3::new(-1.3, 0.57, -1.7).normalize() * scale * 1.30,
                )
                .looking_at(center, Vec3::Y),
                2 => Transform::from_translation(
                    center + Vec3::new(-1., 0.24, 0.31).normalize() * scale * 1.27,
                )
                .looking_at(center, Vec3::Y),
                _ => Transform::from_translation(
                    center + Vec3::new(-1., 0.23, -1.3).normalize() * distance,
                )
                .looking_at(center, Vec3::Y),
            };
        }
        let count = material_instances.iter().count();
        println!(
            "{} anchor {:?}, {} tagged primitives, same LOD nominal distance {}m",
            f.asset, eye, count, distance
        );
        lights(f.phase, &mut ambient, &mut clear, &mut rig);
        f.fitted = true;
        f.ticks = 0;
        return;
    }
    if !f.requested {
        // Scene readiness is not the same as GPU material readiness. Wait
        // until every imported material and all selected trim maps really
        // exist with all five mips; then allow a long consecutive render
        // warm-up so pipeline compilation can settle. Never use an early
        // frame with transiently invisible textured faces as visual proof.
        let ready = material_instances.iter().all(|(name, handle)| {
            let Some(mat) = materials.get(&handle.0) else {
                return false;
            };
            if !name.0.contains("Vehicle ") || !name.0.contains("Trim ") {
                return true;
            }
            [
                &mat.base_color_texture,
                &mat.normal_map_texture,
                &mat.metallic_roughness_texture,
                &mat.occlusion_texture,
            ]
            .into_iter()
            .all(|h| {
                h.as_ref()
                    .and_then(|h| images.get(h))
                    .is_some_and(|im| im.texture_descriptor.mip_level_count == 5)
            })
        });
        if ready {
            f.warm += 1;
        } else {
            f.warm = 0;
        }
        let threshold = if f.phase == 0 { 128 } else { 45 };
        if f.warm < threshold {
            return;
        }
        println!(
            "{} {} material ready, {} consecutive warm-up frames",
            f.asset,
            f.phase_name(),
            f.warm
        );
        for (i, p) in f.paths().into_iter().enumerate() {
            commands
                .spawn(Screenshot::image(f.images[i].clone()))
                .observe(save_to_disk(p));
        }
        f.requested = true;
    }
    if f.requested
        && f.paths()
            .iter()
            .all(|p| p.metadata().is_ok_and(|m| m.len() > 1024))
    {
        // The extra close, regularly spaced actual render samples show the
        // evolving grille and silhouette during a camera pass. Preserve the
        // initial frame separately for the identical-camera paint A/B.
        if f.allow_paint && !f.low && f.phase < 2 && f.sweep < 5 {
            if !f.sweep_pending {
                for (v, mut t) in &mut cameras {
                    if v.0 == 1 {
                        *t = f.front((f.sweep + 1) as f32 * -4.5_f32.to_radians());
                    }
                }
                f.sweep_pending = true;
                f.ticks = 0;
                return;
            }
            if f.ticks == 10 {
                commands
                    .spawn(Screenshot::image(f.images[1].clone()))
                    .observe(save_to_disk(f.sweep_path()));
            }
            if f.ticks > 10 && f.sweep_path().metadata().is_ok_and(|m| m.len() > 1024) {
                f.sweep += 1;
                f.sweep_pending = false;
            }
            return;
        }
        println!(
            "{} {} four native views saved; {} pass samples",
            f.asset,
            f.phase_name(),
            f.sweep
        );
        if f.phase == 2 || (f.phase == 1 && (!f.allow_paint || f.low)) {
            exit.write(AppExit::Success);
            return;
        }
        f.phase += 1;
        f.ticks = 0;
        f.requested = false;
        f.sweep = 0;
        f.sweep_pending = false;
        f.warm = 0;
        for (v, mut t) in &mut cameras {
            if v.0 == 1 {
                *t = f.front(0.);
            }
        }

        lights(f.phase, &mut ambient, &mut clear, &mut rig);
        if f.phase == 2 {
            use std::collections::HashSet;
            let ids: HashSet<_> = material_instances
                .iter()
                .filter(|(name, _)| name.0.starts_with("Vehicle Exterior Paint "))
                .map(|(_, m)| m.0.id())
                .collect();
            let protected: HashSet<_> = material_instances
                .iter()
                .filter(|(name, _)| !name.0.starts_with("Vehicle Exterior Paint "))
                .map(|(_, m)| m.0.id())
                .collect();
            if ids.is_empty() || !ids.is_disjoint(&protected) {
                eprintln!("Paint semantic test failed");
                exit.write(AppExit::error());
                return;
            }
            for id in &ids {
                if let Some(mut m) = materials.get_mut(*id) {
                    m.base_color = Color::srgb(0.66, 0.27, 0.15);
                } else {
                    exit.write(AppExit::error());
                    return;
                }
            }
            println!(
                "Paint-only native recolor: {} IDs changed; {} protected IDs untouched",
                ids.len(),
                protected.len()
            );
        }
    }
}
