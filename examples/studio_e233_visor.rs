//! Native Studio-only A/B: same camera, bounded E177 effect, real core floating
//! origin, manual time. The old fixed-origin input/no-anchor bridge reproduces
//! the pre-E233 behavior; "fixed" samples the origin and binds render roots.
//! No changes to the game registration, renderer, simulation, or core files.
#[path = "../src/studio/visor/mod.rs"]
mod visor;
#[path = "../src/world_origin.rs"]
mod world_origin;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    math::DVec3,
    prelude::*,
    render::{
        RenderPlugin,
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    time::TimeUpdateStrategy,
    window::{PresentMode, WindowResolution},
};
use std::{path::PathBuf, time::Duration};
use visor::*;
use world_origin::{
    AbsolutePosition, MainCamera, WorldOrigin, WorldOriginPlugin, render_translation,
};

const POINT: DVec3 = DVec3::new(1000.20, 1.24, -0.02);
#[derive(Resource)]
struct Trial {
    fixed: bool,
    out: PathBuf,
    tick: u32,
    warm: u32,
    pipeline_ready: bool,
    started: std::time::Instant,
    elapsed: u32,
    ready: Vec<Handle<Image>>,
    rows: String,
    accepted: u32,
    worst: f64,
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || !(args[0] == "fixed" || args[0] == "legacy") {
        eprintln!("Usage: studio_e233_visor legacy|fixed NEW_OUTPUT_DIR");
        return AppExit::error();
    }
    let out = PathBuf::from(&args[1]);
    if std::fs::create_dir(&out).is_err() {
        eprintln!("Output must be a new directory");
        return AppExit::error();
    }
    App::new()
        .insert_resource(Trial {
            fixed: args[0] == "fixed",
            out,
            tick: 0,
            warm: 0,
            pipeline_ready: false,
            started: std::time::Instant::now(),
            elapsed: 0,
            ready: vec![],
            rows: "tick,eye_abs_x,origin_x,visible_slots,world_anchor_error_m,accepted_events\n"
                .into(),
            accepted: 0,
            worst: 0.,
        })
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 60.,
        )))
        .insert_resource(ClearColor(Color::srgb(0.055, 0.12, 0.17)))
        .insert_resource(VisorSettings {
            frost: false,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: std::env::current_dir()
                        .unwrap()
                        .join("assets")
                        .to_string_lossy()
                        .into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E233 native visor origin probe".into(),
                        resolution: WindowResolution::new(960, 540).with_scale_factor_override(1.),
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((VisorPlugin, WorldOriginPlugin))
        .add_systems(Startup, setup)
        .add_systems(Update, drive.before(VisorSystems::Advance))
        .add_systems(Update, (bind_anchors, capture).after(VisorSystems::Draw))
        .add_systems(Last, verify)
        .run()
}
fn setup(
    mut cmd: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut t: ResMut<Trial>,
) {
    let ice: Handle<Image> = assets.load("nature/textures/ice_color.ktx2");
    t.ready = vec![ice.clone(), assets.load("studio/e177/steam.png")];
    let slab = mats.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.39, 0.49),
        base_color_texture: Some(ice),
        perceptual_roughness: 0.6,
        ..default()
    });
    let seam = mats.add(StandardMaterial {
        base_color: Color::srgb(0.13, 0.22, 0.27),
        perceptual_roughness: 0.8,
        ..default()
    });
    let insert = mats.add(StandardMaterial {
        base_color: Color::srgb(0.88, 0.45, 0.10),
        ..default()
    });
    let mut placed = |p: DVec3, size: Vec3, mat: Handle<StandardMaterial>| {
        cmd.spawn((
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(mat),
            AbsolutePosition(p),
            Transform::from_translation(p.as_vec3()),
        ));
    };
    placed(DVec3::new(1000., 1.4, -0.23), Vec3::new(8., 3., 0.38), slab);
    for x in [-2., -1., 0.5, 1.5, 2.5] {
        placed(
            DVec3::new(1000. + x, 1.4, -0.034),
            Vec3::new(0.012, 3., 0.004),
            seam.clone(),
        );
    }
    // Corner brackets mark the fixed physical target; the native mist stays between them.
    for sign in [-1., 1.] {
        placed(
            POINT + DVec3::new(sign * 0.24, -0.16, 0.008),
            Vec3::new(0.07, 0.018, 0.018),
            insert.clone(),
        );
        placed(
            POINT + DVec3::new(sign * 0.266, -0.13, 0.008),
            Vec3::new(0.018, 0.075, 0.018),
            insert.clone(),
        );
    }
    cmd.spawn((
        DirectionalLight {
            illuminance: 8500.,
            ..default()
        },
        Transform::from_xyz(3., 4., 5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    cmd.spawn((
        Camera3d::default(),
        MainCamera,
        Transform::from_xyz(999.2, 1.28, 1.65).looking_at(POINT.as_vec3(), Vec3::Y),
    ));
}
fn eye(tick: u32) -> DVec3 {
    DVec3::new(
        999.2 + f64::from(tick.saturating_sub(49).min(7)) * 0.30,
        1.28,
        1.65,
    )
}
fn drive(
    mut t: ResMut<Trial>,
    assets: Res<AssetServer>,
    o: Res<WorldOrigin>,
    mut c: Single<&mut Transform, With<MainCamera>>,
    mut input: ResMut<VisorInput>,
) {
    t.elapsed += 1;
    if t.ready
        .iter()
        .all(|h| assets.is_loaded_with_dependencies(h.id()))
    {
        t.warm += 1;
    }
    if t.warm < 35 || !t.pipeline_ready {
        return;
    }
    t.tick += 1;
    let eye = eye(t.tick);
    let local = render_translation(eye, o.0);
    let target = render_translation(POINT, o.0);
    **c = Transform::from_translation(local).looking_at(target, Vec3::Y);
    if t.tick == 1 {
        input.reset_epoch(4, Some(0));
        input.context(ViewContext::OnFoot);
    }
    if t.fixed {
        input.viewer_in_frame(local, o.0);
    } else {
        input.viewer(Some(local));
    }
    // The host keeps publishing the latest snapshot; replay exactly zero times.
    let ok = input.submit(ConfirmedPresentation {
        epoch: 4,
        sequence: 1,
        kind: ConfirmedKind::Breath,
        contact: target,
        radial_up: Vec3::Y,
        strength: 1.,
        viewer_distance_m: eye.distance(POINT) as f32,
    });
    t.accepted += u32::from(ok);
}
fn bind_anchors(
    mut cmd: Commands,
    t: Res<Trial>,
    mut roots: Query<(Entity, &VisorWorldAnchor, Option<&mut AbsolutePosition>)>,
) {
    if !t.fixed {
        return;
    }
    for (entity, a, abs) in &mut roots {
        if let Some(mut p) = abs {
            if p.0 != a.0 {
                p.0 = a.0;
            }
        } else {
            cmd.entity(entity).insert(AbsolutePosition(a.0));
        }
    }
}
// Reject clear-color-only images at both warmup and capture. CPU readiness
// alone is not evidence that the actual geometry was ever rendered.
fn drawn(img: &Image) -> bool {
    let (w, h) = (img.width(), img.height());
    let Some(data) = img.data.as_ref() else {
        return false;
    };
    if (w, h) != (960, 540) || data.len() != (w * h * 4) as usize {
        return false;
    }
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for y in (h / 8..7 * h / 8).step_by(9) {
        for x in (w / 8..7 * w / 8).step_by(11) {
            let at = ((y * w + x) * 4) as usize;
            for k in 0..3 {
                lo[k] = lo[k].min(data[at + k]);
                hi[k] = hi[k].max(data[at + k]);
            }
        }
    }
    (0..3).any(|k| hi[k] - lo[k] > 45)
}
fn capture(mut cmd: Commands, t: Res<Trial>) {
    if !t.pipeline_ready && t.warm >= 35 && t.elapsed % 24 == 0 {
        cmd.spawn(Screenshot::primary_window()).observe(
            |shot: On<ScreenshotCaptured>, mut t: ResMut<Trial>| {
                if drawn(&shot.image) {
                    t.pipeline_ready = true;
                }
            },
        );
    }
    if let Some(name) = match t.tick {
        50 => Some("before"),
        52 => Some("crossing"),
        54 => Some("after"),
        _ => None,
    } {
        let mut save = save_to_disk(t.out.join(format!("{name}.png")));
        cmd.spawn(Screenshot::primary_window()).observe(
            move |shot: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                if drawn(&shot.image) {
                    save(shot);
                } else {
                    eprintln!("Rejected blank/unready visual capture: {name}");
                    exit.write(AppExit::error());
                }
            },
        );
    }
}
fn verify(
    mut t: ResMut<Trial>,
    o: Res<WorldOrigin>,
    f: Res<VisorFrame>,
    roots: Query<(&VisorWorldAnchor, &GlobalTransform, &Visibility)>,
    mut exit: MessageWriter<AppExit>,
) {
    if t.started.elapsed() > Duration::from_secs(60) {
        eprintln!("Assets/captures did not become ready");
        exit.write(AppExit::error());
        return;
    }
    if (49..=55).contains(&t.tick) {
        let max = roots
            .iter()
            .filter(|(_, _, v)| **v == Visibility::Visible)
            .map(|(a, g, _)| (o.0 + g.translation().as_dvec3() - a.0).length())
            .fold(0., f64::max);
        t.worst = t.worst.max(max);
        let row = format!(
            "{},{:.3},{:.3},{},{:.8},{}\n",
            t.tick,
            eye(t.tick).x,
            o.0.x,
            f.visible_residue,
            max,
            t.accepted
        );
        t.rows.push_str(&row);
        if f.visible_residue != 3
            || t.accepted != 1
            || (t.tick == 52
                && (o.0.x < 1000. || (t.fixed && max > 0.001) || (!t.fixed && max < 999.)))
        {
            eprintln!("MISMATCH {row}");
            exit.write(AppExit::error());
        }
    }
    if t.tick > 85
        && ["before", "crossing", "after"]
            .iter()
            .all(|s| t.out.join(format!("{s}.png")).is_file())
    {
        std::fs::write(t.out.join("trajectory.csv"), &t.rows).unwrap();
        println!(
            "E233_VISOR fixed={} accepted={} worst_world_error_m={:.8}",
            t.fixed, t.accepted, t.worst
        );
        exit.write(AppExit::Success);
    }
}
