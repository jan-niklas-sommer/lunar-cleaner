//! Native E187 report specimen with a dedicated safe offscreen room and real E172 metrics.
//! The real game adapter remains E191; this example cannot read an actual game save or invite.
#[path = "../src/studio/metrics/mod.rs"]
mod metrics;
#[path = "../src/studio/report/mod.rs"]
mod report;
use bevy::{
    app::AppExit,
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{RenderTarget, visibility::ViewVisibility},
    gltf::GltfAssetLabel,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui_widgets::Activate,
    window::{PresentMode, PrimaryWindow, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::UiLunexPlugins;
use metrics::{MetricsGpuTimer, MetricsPlugin, MetricsSnapshot};
use report::ui::{ReportAction, ReportActionTag, ReportPanel, ReportUiPlugin};
use report::{
    BuildId, ImageState, MetricGroup, NumericMetrics, ReportSession, Scene, ViewClass, ViewStamp,
};
use std::path::PathBuf;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Benign,
    Sensitive,
    Unknown,
    Cancel,
    Stale,
    Interactive,
}
#[derive(Component)]
struct ProofGround;
#[derive(Resource)]
struct Run {
    mode: Mode,
    output: PathBuf,
    proof: PathBuf,
    commit: String,
    frame: u32,
    stage: u8,
    at: u32,
    at_s: f64,
    model_ready_at: Option<f64>,
    initialized: bool,
}
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let mode = match args.next().as_deref() {
        Some("benign") => Mode::Benign,
        Some("sensitive") => Mode::Sensitive,
        Some("unknown") => Mode::Unknown,
        Some("cancel") => Mode::Cancel,
        Some("stale") => Mode::Stale,
        Some("interactive") => Mode::Interactive,
        _ => panic!(
            "Use benign|sensitive|unknown|cancel|stale|interactive, new report path, existing proof folder, commit, logical widthxheight"
        ),
    };
    let output = PathBuf::from(args.next().expect("new absolute report directory"));
    let proof = PathBuf::from(args.next().expect("existing proof directory"));
    let commit = args.next().expect("Build commit");
    let size = args.next().unwrap_or("853x480".into());
    let (w, h) = size.split_once('x').unwrap();
    assert!(output.is_absolute() && !output.exists() && output.parent().unwrap().is_dir());
    assert!(proof.is_absolute() && proof.is_dir());
    let asset_dir = std::env::current_dir().unwrap().join("assets");
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.018, 0.036, 0.054)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.75, 0.86, 1.),
            brightness: 350.,
            ..default()
        })
        .insert_resource(Run {
            mode,
            output,
            proof,
            commit,
            frame: 0,
            stage: 0,
            at: 0,
            at_s: 0.,
            model_ready_at: None,
            initialized: false,
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: asset_dir.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E187 • Lokaler Playtestbericht".into(),
                        resolution: WindowResolution::new(w.parse().unwrap(), h.parse().unwrap()),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            UiLunexPlugins,
            MetricsPlugin,
            MetricsGpuTimer,
            ReportUiPlugin,
        ))
        .add_systems(PreStartup, setup)
        .add_systems(Last, drive)
        .run()
}
fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    run: Res<Run>,
) {
    let mut target = Image::new_target_texture(800, 450, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD;
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(target);
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.115, 0.20, 0.27)),
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        Transform::from_xyz(4.0, 2.8, -4.7).looking_at(Vec3::new(0., 0.9, 0.), Vec3::Y),
    ));
    let ui_camera = commands.spawn(Camera2d).id();
    commands.spawn((
        DirectionalLight {
            illuminance: 24_000.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4., 8., 3.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        ProofGround,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(22., 22.))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb(0.53, 0.72, 0.79),
            perceptual_roughness: 0.73,
            ..default()
        })),
    ));
    commands
        .spawn((
            WorldAssetRoot(server.load(
                GltfAssetLabel::Scene(0).from_asset("models/transport/g_klasse.glb".to_owned()),
            )),
            Transform::IDENTITY,
        ))
        .observe(
            |_: On<WorldInstanceReady>, mut run: ResMut<Run>, time: Res<Time<Real>>| {
                run.model_ready_at = Some(time.elapsed_secs_f64());
            },
        );
    let mut s = ReportSession::new(
        BuildId::new("0.1.0", &run.commit).unwrap(),
        if run.mode == Mode::Sensitive {
            Scene::Connection
        } else {
            Scene::Vehicle
        },
        NumericMetrics::default(),
    );
    // Synthetic test input only. Raw synthetic private lines are redacted before any UI creation.
    if run.mode == Mode::Sensitive {
        s.edit_steps("Verbindungsdialog öffnen.\nEinladung: TEST-INVITE-739\nC:\\Users\\SyntheticJan\\spielstand.eis\nToken=DEMO-ONLY-781\nMenü bleibt offen.");
    } else {
        s.edit_steps("Solo starten.\nFahrzeug besteigen.");
    }
    commands.insert_resource(ReportPanel::new(
        s,
        run.output.clone(),
        Some(target),
        ui_camera,
    ));
}
fn activate(
    commands: &mut Commands,
    buttons: &Query<(Entity, &ReportActionTag)>,
    action: ReportAction,
) -> bool {
    if let Some((e, _)) = buttons.iter().find(|(_, a)| a.0 == action) {
        commands.trigger(Activate { entity: e });
        true
    } else {
        false
    }
}
fn drive(
    mut run: ResMut<Run>,
    mut panel: ResMut<ReportPanel>,
    snapshot: Res<MetricsSnapshot>,
    time: Res<Time<Real>>,
    server: Res<AssetServer>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    ground: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &ViewVisibility), With<ProofGround>>,
    buttons: Query<(Entity, &ReportActionTag)>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    run.frame += 1;
    let now = time.elapsed_secs_f64();
    if now > 35. && run.mode != Mode::Interactive {
        eprintln!("E187 PROBE TIMEOUT at stage {}", run.stage);
        exit.write(AppExit::error());
        return;
    }
    // A loaded GLB isn't the same as a fully rendered frame. In an automated
    // proof, allow native shaders/mesh extraction and UI glyphs real elapsed
    // time after WorldInstanceReady; verify the floor is visible and both its
    // mesh and material, plus the real report fonts, are available. No image
    // is acquired to check readiness: E187's separate image consent is untouched.
    let age = run.model_ready_at.map_or(-1., |t| now - t);
    let warm_age = if run.mode == Mode::Interactive {
        0.25
    } else {
        5.
    };
    let warm_frames = if run.mode == Mode::Interactive {
        8
    } else {
        300
    };
    let floor_ready = ground.single().is_ok_and(|(mesh, material, visibility)| {
        visibility.get() && meshes.get(&mesh.0).is_some() && materials.get(&material.0).is_some()
    });
    let fonts_ready = [
        "fonts/FiraSans-Regular.ttf",
        "fonts/FiraSans-Bold.ttf",
        "fonts/FiraMono-Medium.ttf",
    ]
    .iter()
    .all(|path| {
        server
            .get_handle::<Font>(*path)
            .is_some_and(|h| server.is_loaded_with_dependencies(h.id()))
    });
    if !run.initialized
        && age >= warm_age
        && run.frame > warm_frames
        && floor_ready
        && fonts_ready
        && snapshot.frame.is_some()
    {
        println!(
            "E187 READY model_age_s={age:.2} frames={} floor_mesh_material_visible=true fonts_ready=true capture_requests={}",
            run.frame, panel.capture_requests
        );
        panel.replace_metrics(report::selected_numeric_snapshot(&snapshot));
        let class = match run.mode {
            Mode::Sensitive => ViewClass::Sensitive,
            Mode::Unknown => ViewClass::Unknown,
            _ => ViewClass::CertifiedIsolated,
        };
        panel.set_view(ViewStamp { epoch: 1, class });
        run.initialized = true;
        run.at = run.frame;
        run.at_s = now;
    }
    if !run.initialized
        || run.mode == Mode::Interactive
        || run.frame - run.at < 6
        || now - run.at_s < 0.10
    {
        return;
    }
    let mut next = false;
    match run.stage {
        0 => {
            next = activate(
                &mut commands,
                &buttons,
                ReportAction::Toggle(MetricGroup::Frame),
            );
        }
        1 => {
            next = activate(
                &mut commands,
                &buttons,
                ReportAction::Toggle(MetricGroup::Gpu),
            );
        }
        2 if run.mode == Mode::Benign => {
            next = activate(&mut commands, &buttons, ReportAction::Edit);
        }
        3 if run.mode == Mode::Benign => {
            if panel.editing() {
                if let Ok(w) = window.single() {
                    // Real KeyboardInput route (including a space) in the native edit control.
                    keys.write(KeyboardInput {
                        key_code: KeyCode::Space,
                        logical_key: Key::Space,
                        state: ButtonState::Pressed,
                        text: Some(" ".into()),
                        repeat: false,
                        window: w,
                    });
                    keys.write(KeyboardInput {
                        key_code: KeyCode::KeyK,
                        logical_key: Key::Character("K".into()),
                        state: ButtonState::Pressed,
                        text: Some("Kamera drehen.".into()),
                        repeat: false,
                        window: w,
                    });
                    next = true;
                }
            }
        }
        4 if run.mode == Mode::Benign => {
            if panel
                .session
                .steps()
                .text()
                .contains("besteigen. Kamera drehen.")
            {
                next = activate(&mut commands, &buttons, ReportAction::FinishEdit);
            }
        }
        2..=4 => {
            next = true;
        }
        5 => {
            if matches!(run.mode, Mode::Sensitive | Mode::Unknown) {
                // Exercise model protection even if a disabled UI control were bypassed.
                panel.queue(ReportAction::OfferImage);
                next = true;
            } else {
                next = activate(&mut commands, &buttons, ReportAction::OfferImage);
            }
        }
        6 => {
            if matches!(run.mode, Mode::Sensitive | Mode::Unknown) {
                if panel.capture_requests != 0 || panel.session.ready_ticket().is_some() {
                    exit.write(AppExit::error());
                    return;
                }
                panel.queue(ReportAction::ConsentImage);
                next = true;
            } else if panel.session.image_state() == ImageState::AwaitingConsent {
                if panel.capture_requests != 0 {
                    exit.write(AppExit::error());
                    return;
                }
                // QA screenshot of SAFE UI, never the report image. No sensitive case capture.
                if run.mode == Mode::Benign {
                    let p = run.proof.join("consent-ui.png");
                    if p.exists() {
                        exit.write(AppExit::error());
                        return;
                    }
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(p));
                }
                next = true;
            }
        }
        7 => {
            if matches!(run.mode, Mode::Sensitive | Mode::Unknown) {
                next = true;
            } else if run.mode != Mode::Benign || run.proof.join("consent-ui.png").is_file() {
                next = activate(&mut commands, &buttons, ReportAction::ConsentImage);
            }
        }
        8 => {
            if matches!(run.mode, Mode::Sensitive | Mode::Unknown) {
                if panel.capture_requests != 0
                    || panel.captures_accepted != 0
                    || panel.session.ready_ticket().is_some()
                {
                    exit.write(AppExit::error());
                    return;
                }
                next = true;
            } else if run.mode == Mode::Stale {
                panel.set_view(ViewStamp {
                    epoch: 2,
                    class: ViewClass::Sensitive,
                });
                next = true;
            } else if panel.session.image_state() == ImageState::Ready {
                next = true;
            }
        }
        9 => {
            if run.mode == Mode::Cancel {
                next = activate(&mut commands, &buttons, ReportAction::Discard);
            } else {
                next = activate(&mut commands, &buttons, ReportAction::Review);
            }
        }
        10 => {
            if run.mode == Mode::Cancel {
                if !panel.discarded || run.output.exists() {
                    exit.write(AppExit::error());
                    return;
                }
                next = true;
            } else if panel.session.reviewing() {
                if run.mode == Mode::Benign {
                    let p = run.proof.join("preview-ui.png");
                    if p.exists() {
                        exit.write(AppExit::error());
                        return;
                    }
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(p));
                }
                next = true;
            }
        }
        11 => {
            if run.mode == Mode::Cancel {
                next = true;
            } else if run.mode != Mode::Benign || run.proof.join("preview-ui.png").is_file() {
                next = activate(&mut commands, &buttons, ReportAction::ConfirmExport);
            }
        }
        12 => {
            let should_image = run.mode == Mode::Benign;
            if run.mode == Mode::Cancel {
                if !panel.discarded || run.output.exists() {
                    exit.write(AppExit::error());
                    return;
                }
            } else {
                if !panel.export_succeeded
                    || !run.output.join("report.html").is_file()
                    || run.output.join("screenshot.png").is_file() != should_image
                {
                    eprintln!("E187 PROBE export failed: {}", panel.panel_status());
                    exit.write(AppExit::error());
                    return;
                }
                let text = std::fs::read_to_string(run.output.join("report.txt")).unwrap();
                if ["TEST-INVITE", "SyntheticJan", "DEMO-ONLY", "C:\\Users"]
                    .iter()
                    .any(|needle| text.contains(needle))
                {
                    eprintln!("E187 PROBE sensitive content rejected");
                    exit.write(AppExit::error());
                    return;
                }
            }
            println!(
                "E187 PASS mode={:?} captured_requests={} accepted={} export={} discarded={} raw_input_logged=false",
                run.mode,
                panel.capture_requests,
                panel.captures_accepted,
                panel.export_succeeded,
                panel.discarded
            );
            exit.write(AppExit::Success);
            return;
        }
        _ => {}
    }
    if next {
        run.stage += 1;
        run.at = run.frame;
        run.at_s = now;
    }
}
