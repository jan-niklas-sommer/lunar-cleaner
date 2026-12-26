//! Opt-in screenshot and reproducible input acceptance; never active in regular play.
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    menu::widgets::WidgetKey,
    planet::grid::PlanetGrid,
    session::{GameState, LocalPlayer, Outbox, Players, Role, SnapshotEpoch, types::*},
    vehicles::fleet::Fleet,
};
use bevy::input::mouse::MouseButtonInput;
use bevy::{
    app::AppExit,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PrimaryWindow,
};
use std::{path::PathBuf, time::Instant};

#[derive(Resource)]
struct Capture {
    path: PathBuf,
    frames: u32,
    target_frames: u32,
    requested: bool,
    case: String,
    start: Instant,
    frame_ms: Vec<f64>,
    sequence: Option<PathBuf>,
}
pub fn size() -> (u32, u32) {
    let configured = std::env::var("EISPLANET_REVIEW_SIZE").ok();
    configured
        .as_deref()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|&(w, h)| w >= 640 && w <= 4000 && h >= 480 && h <= 2500)
        .unwrap_or((1600, 900))
}
pub fn install(app: &mut App) {
    if let Some(path) = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from) {
        if path.exists() {
            eprintln!("Review path already exists; no capture");
            return;
        }
        let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
        let target_frames = std::env::var("EISPLANET_REVIEW_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(100, 1800);
        let sequence = std::env::var_os("EISPLANET_REVIEW_SEQUENCE")
            .map(PathBuf::from)
            .filter(|dir| dir.is_dir());
        app.insert_resource(Capture {
            path,
            frames: 0,
            target_frames,
            requested: false,
            case,
            start: Instant::now(),
            frame_ms: Vec::new(),
            sequence,
        })
        .add_systems(PreUpdate, scripted_input.before(InputSystems))
        .add_systems(Update, capture)
        .add_systems(PostUpdate, fixture_actions);
    }
}
/// Synthetic native keyboard messages go through InputSystems, native focus and
/// actual menu validation. An explicit focus setup is not a mouse interaction.
fn scripted_input(
    c: Res<Capture>,
    mut focus: ResMut<InputFocus>,
    widgets: Query<(Entity, &WidgetKey)>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut mouse: MessageWriter<MouseButtonInput>,
) {
    let Ok(window) = window.single() else { return };
    let mut key = |code: KeyCode, logical: Key, state: ButtonState| {
        keys.write(KeyboardInput {
            key_code: code,
            logical_key: logical,
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    match c.case.as_str() {
        "join-invalid" => {
            if c.frames == 30 {
                if let Some((entity, _)) = widgets.iter().find(|(_, k)| k.0 == "field:Address") {
                    focus.set(entity, FocusCause::Navigated);
                    info!("REVIEW: focus on join address");
                } else {
                    // New split navigation uses a named join action.
                    if let Some((entity, _)) = widgets.iter().find(|(_, k)| k.0 == "menu:OpenJoin")
                    {
                        focus.set(entity, FocusCause::Navigated);
                        key(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
                    }
                }
            }
            if c.frames == 31 {
                key(KeyCode::Enter, Key::Enter, ButtonState::Released);
            }
            if c.frames == 50 {
                if let Some((entity, _)) = widgets.iter().find(|(_, k)| k.0 == "field:Address") {
                    focus.set(entity, FocusCause::Navigated);
                    key(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
                    info!("REVIEW: invalid join submitted through native Enter");
                }
            }
            if c.frames == 51 {
                key(KeyCode::Enter, Key::Enter, ButtonState::Released);
            }
        }
        "focus-tab" => {
            if matches!(c.frames, 30 | 45 | 60) {
                key(KeyCode::Tab, Key::Tab, ButtonState::Pressed);
            }
            if matches!(c.frames, 31 | 46 | 61) {
                key(KeyCode::Tab, Key::Tab, ButtonState::Released);
            }
        }
        case if case.starts_with("tool:") => {
            if c.frames == 75 {
                mouse.write(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Pressed,
                    window,
                });
            }
            if c.frames == c.target_frames.saturating_sub(1) {
                mouse.write(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Released,
                    window,
                });
            }
        }
        "map" => {
            if c.frames == 40 {
                key(
                    KeyCode::KeyM,
                    Key::Character("m".into()),
                    ButtonState::Pressed,
                );
            }
            if c.frames == 41 {
                key(
                    KeyCode::KeyM,
                    Key::Character("m".into()),
                    ButtonState::Released,
                );
            }
        }
        case if case.starts_with("vehicle:") => {
            if std::env::var("EISPLANET_REVIEW_COCKPIT").is_ok_and(|v| v == "1") {
                if c.frames == 105 {
                    key(
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        ButtonState::Pressed,
                    );
                }
                if c.frames == 106 {
                    key(
                        KeyCode::KeyC,
                        Key::Character("c".into()),
                        ButtonState::Released,
                    );
                }
            }
        }
        "walk" => {
            if c.frames == 40 {
                key(
                    KeyCode::KeyW,
                    Key::Character("w".into()),
                    ButtonState::Pressed,
                );
            }
            if c.frames == c.target_frames.saturating_sub(8) {
                key(
                    KeyCode::KeyW,
                    Key::Character("w".into()),
                    ButtonState::Released,
                );
            }
        }
        _ => {}
    }
}
/// Isolated synthetic late-game fixture; only enabled with explicit capture path
/// and a local SOLO game. Buy/enter/drive are real authoritative actions rather
/// than rendered mock-ups. The regular economy/session are unchanged.
fn fixture_actions(world: &mut World) {
    let c = world.resource::<Capture>();
    let (frame, end, case) = (c.frames, c.target_frames, c.case.clone());
    if !case.starts_with("tool:") && !case.starts_with("vehicle:") {
        return;
    }
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let Some(player) = world.resource::<Players>().get(id) else {
        return;
    };
    let (kind, key) = case.split_once(':').unwrap();
    if frame == 30 {
        // Start on clear approach away from the station, align camera and
        // seed a separate test budget. Never write a player's normal save.
        let radius = world.resource::<PlanetGrid>().radius();
        let up = player.pose.pos.normalize();
        let forward = (player.pose.look - up * player.pose.look.dot(up))
            .normalize_or(up.any_orthonormal_vector());
        let target = crate::tools::use_tool::travel(up, forward, 42.0, radius);
        let direction =
            (forward - target * forward.dot(target)).normalize_or(target.any_orthonormal_vector());
        let pitch = std::env::var("EISPLANET_REVIEW_PITCH")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|p| p.is_finite())
            .unwrap_or(if kind == "tool" { -63.0 } else { -10.0 })
            .clamp(-85.0, 40.0)
            .to_radians();
        let look = direction * pitch.cos() + target * pitch.sin();
        if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
            p.pose = PlayerPose {
                pos: target * radius,
                look,
            };
            p.reset_motion(radius);
        }
        let epoch = world.resource::<SnapshotEpoch>().0;
        world.resource_mut::<SnapshotEpoch>().0 = epoch.wrapping_add(1);
        world.resource_mut::<Ledger>().money = 1_000_000_000.;
        let item = ItemKey {
            category: if kind == "tool" {
                Category::Werkzeug
            } else {
                Category::Fahrzeug
            },
            key: key.into(),
        };
        world.resource_mut::<Outbox>().push(ActionKind::Buy {
            item,
            at: target * radius,
        });
        info!("REVIEW: isolated fixture buy {kind}:{key}");
    }
    if kind == "vehicle" {
        if frame == 65 {
            if let Some(vehicle) = world
                .resource::<Fleet>()
                .all
                .values()
                .find(|v| v.kind.key() == key)
                .map(|v| v.id)
            {
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::EnterVehicle(vehicle));
            }
        }
        if frame >= 90 && frame < end.saturating_sub(1) {
            // The very same host drive intent as a local driver's input.
            let throttle = if case.ends_with(":g_klasse") && frame > end.saturating_sub(45) {
                -1.0
            } else {
                1.0
            };
            let work = std::env::var("EISPLANET_REVIEW_WORK").is_ok_and(|v| v == "1");
            let climb = std::env::var("EISPLANET_REVIEW_CLIMB")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or_default()
                .clamp(-1., 1.);
            let fly = std::env::var("EISPLANET_REVIEW_FLY").is_ok_and(|v| v == "1");
            if work && frame == 90 {
                // Isolated fixture provisions the tank, then normal simulation consumes it.
                let cap = world.resource::<Balancing>().clone();
                if let Some(v) = world
                    .resource_mut::<Fleet>()
                    .all
                    .values_mut()
                    .find(|v| v.kind.key() == key)
                {
                    v.energy = v.capacity(&cap);
                }
            }
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::Drive(DriveIntent {
                    throttle,
                    steer: 0.14,
                    climb,
                    work,
                    fly,
                }));
        }
    }
    if frame >= 90 && frame % 15 == 0 && kind == "vehicle" {
        if let Some(v) = world
            .resource::<Fleet>()
            .all
            .values()
            .find(|v| v.kind.key() == key)
        {
            info!(
                "REVIEW: frame={frame} speed_m_s={:.3} flying={} working={}",
                v.speed, v.flying, v.working
            );
        }
    }
    if frame == end.saturating_sub(3) {
        if let Some(p) = world.resource::<Players>().get(id) {
            info!(
                "REVIEW: player tool={} active={} vehicle={:?}, radial_pos={:.3}m money={:.2}",
                p.tool,
                p.using_tool,
                p.vehicle,
                p.pose.pos.length(),
                world.resource::<Ledger>().money
            );
            if let Some(v) = p
                .vehicle
                .and_then(|id| world.resource::<Fleet>().all.get(&id))
            {
                info!(
                    "REVIEW: vehicle={} speed_m_s={:.3}, pos={:?}",
                    v.kind.key(),
                    v.speed,
                    v.pos
                );
            }
        }
    }
}
fn capture(
    mut commands: Commands,
    mut c: ResMut<Capture>,
    time: Res<Time<Real>>,
    focus: Res<InputFocus>,
    widgets: Query<&WidgetKey>,
    mut exit: MessageWriter<AppExit>,
) {
    c.frames += 1;
    if c.frames > 20 && !c.requested {
        c.frame_ms.push(time.delta_secs_f64() * 1000.0);
    }
    // Optional screenshot strip for motion analysis; separate from performance runs.
    if !c.requested
        && c.frames >= 40
        && c.frames % 8 == 0
        && let Some(dir) = &c.sequence
    {
        let path = dir.join(format!("frame-{:05}.png", c.frames));
        if !path.exists() {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    if c.frames >= c.target_frames && !c.requested {
        let path = c.path.clone();
        c.frame_ms.sort_by(f64::total_cmp);
        let len = c.frame_ms.len();
        if len > 0 {
            let p50 = c.frame_ms[len / 2];
            let p95 = c.frame_ms[(len * 95 / 100).min(len - 1)];
            info!(
                "REVIEW: case={} frames={} p50_ms={p50:.3} p95_ms={p95:.3} elapsed_s={:.3} focus={:?}",
                c.case,
                c.frames,
                c.start.elapsed().as_secs_f64(),
                focus
                    .get()
                    .and_then(|e| widgets.get(e).ok())
                    .map(|key| key.0.as_str())
            );
        }
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
        c.requested = true;
    }
    if c.requested && c.path.metadata().is_ok_and(|m| m.len() > 1024) {
        exit.write(AppExit::Success);
    } else if c.frames > c.target_frames + 900 {
        eprintln!("UI review timed out");
        exit.write(AppExit::error());
    }
}
