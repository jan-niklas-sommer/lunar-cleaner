//! Opt-in screenshot and reproducible input acceptance; never active in regular play.
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    menu::widgets::WidgetKey,
    planet::grid::PlanetGrid,
    session::{GameState, LocalPlayer, Outbox, Players, Role, SnapshotEpoch, types::*},
    vehicles::fleet::Fleet,
};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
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

#[path = "e198_review.rs"]
mod e198_review;
#[path = "review_cockpit.rs"]
mod review_cockpit;
#[path = "review_shop.rs"]
mod shop_review;
#[path = "review_gate_route.rs"]
mod gate_route;
#[path = "review_progression.rs"]
mod progression;
#[path = "review_first_pair.rs"]
mod normal_pair;
#[path = "review_volume.rs"]
mod volume_review;
#[path = "review_art.rs"]
mod art_review;
#[path="review_surface.rs"] mod surface_review;
#[path="review_breath.rs"] mod breath_review;
use crate::planet::scanner_review;
#[path = "review_wear.rs"]
pub(crate) mod wear_review;
#[path = "review_wear_gpu.rs"]
mod wear_gpu;
pub(crate) fn wear_seed() -> Option<u64> { wear_review::enabled().then_some(20261226).or_else(e198_review::seed).or_else(review_cockpit::seed) }

/// Review drivers select only actual currently present native route controls.
/// No synthetic compatibility Button or direct session start is installed.
pub(crate) fn next_solo_route<'a>(widgets:impl IntoIterator<Item=(Entity,&'a WidgetKey)>)->Option<(Entity,&'static str,bool)>{
    let rows:Vec<_>=widgets.into_iter().collect();
    ["menu:OpenSolo","menu:OpenCreate","menu:CampaignSolo","menu:Solo"].into_iter().find_map(|key|{
        rows.iter().find(|(_,k)|k.0==key).map(|(e,_)|(*e,key,matches!(key,"menu:CampaignSolo"|"menu:Solo")))
    })
}
#[cfg(test)]
mod e237_review_route_tests {
    use super::*;

    #[test]
    fn e237_review_only_picks_existing_real_native_route_control() {
        let mut world = World::new();
        let open = world.spawn(WidgetKey("menu:OpenSolo".into())).id();
        let create = world.spawn(WidgetKey("menu:OpenCreate".into())).id();
        let campaign = world.spawn(WidgetKey("menu:CampaignSolo".into())).id();
        let legacy = world.spawn(WidgetKey("menu:Solo".into())).id();
        let wrong = world.spawn(WidgetKey("menu:OpenHost".into())).id();
        let pick = |ids: &[Entity]| next_solo_route(ids.iter().map(|&e| (e, world.get::<WidgetKey>(e).unwrap())));
        assert_eq!(pick(&[wrong]), None);
        assert_eq!(pick(&[wrong, open]), Some((open, "menu:OpenSolo", false)));
        assert_eq!(pick(&[create]), Some((create, "menu:OpenCreate", false)));
        assert_eq!(pick(&[campaign, legacy]), Some((campaign, "menu:CampaignSolo", true)));
        assert_eq!(pick(&[legacy]), Some((legacy, "menu:Solo", true)));
    }
}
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
/// Isolated E83/E84 fixture state. Partner mode uses host Inbox actions for an
/// explicitly synthetic guest; no claim of a network connection.
#[derive(Resource, Default)]
struct JetpackReview {
    launch: Option<Instant>,
    released: bool,
    initial_reserve: Option<f64>,
    min_reserve: f64,
    max_height: f64,
    saw_thrust: bool,
    saw_coast: bool,
    landed: Option<Instant>,
    last_thrust: f32,
}

impl JetpackReview {
    fn finished(&self) -> bool {
        self.landed
            .is_some_and(|t| t.elapsed().as_secs_f64() > 0.45)
            || self.launch.is_some_and(|t| t.elapsed().as_secs_f64() > 8.0)
    }
}

#[derive(Resource, Default)]
struct ToolReview {
    launch: Option<Instant>,
    released: bool,
    switched: bool,
    saw_active: bool,
    saw_hit: bool,
    saw_thaw: bool,
}
#[derive(Resource, Default)]
struct FirstMinuteReview {
    started: Option<Instant>,
    menu_pressed: bool,
    menu_last: Option<&'static str>,
    walking: bool,
    on_ice: bool,
    aimed: bool,
    breathing: bool,
    step_started: Option<Instant>,
    step_key: Option<KeyCode>,
    lane_right: bool,
    last_native_press: Option<Instant>,
    rearm_pending: bool,
    step_origin: Option<bevy::math::DVec3>,
    settle: Option<Instant>,
    last_income: f64,
    last_pulse: Option<Instant>,
    affordable: Option<Instant>,
    shop_open: bool,
    clicked: Option<Instant>,
    bought: Option<Instant>,
    gate: Option<gate_route::GateRoute>,
    progression: Option<progression::ProgressionRoute>,
}
#[derive(bevy::ecs::system::SystemParam)]
struct FirstMinuteScene<'w, 's> {
    players: Res<'w, Players>,
    local: Res<'w, LocalPlayer>,
    base: Res<'w, crate::game::home_base::HomeBase>,
    grid: Option<Res<'w, PlanetGrid>>,
    prefs: Res<'w, crate::preferences::Preferences>,
    ledger: Res<'w, Ledger>,
    stock: Res<'w, crate::shop::Inventory>,
    ice: Option<Res<'w, crate::planet::ice::IceWorld>>,
    held: Res<'w, ButtonInput<MouseButton>>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    window_state:
        Query<'w, 's, (&'static Window, &'static bevy::window::CursorOptions), With<PrimaryWindow>>,
    local_aim: Option<Res<'w, crate::tools::use_tool::LocalAim>>,
    normal_pair: Option<Res<'w, normal_pair::NormalPair>>,
}
fn movement_key(code: KeyCode) -> Key {
    Key::Character(
        match code {
            KeyCode::KeyA => "a",
            KeyCode::KeyD => "d",
            KeyCode::KeyS => "s",
            _ => "w",
        }
        .into(),
    )
}
fn tool_timeline() -> bool {
    std::env::var("EISPLANET_REVIEW_TOOL_PHASE").is_ok_and(|s| s == "all")
}
fn toolcase(case: &str) -> bool {
    case.starts_with("tool:") || case.starts_with("tool-partner:")
}
fn tool_pitch(values: &Balancing, key: &str) -> f64 {
    let Some(tool) = values.werkzeuge.get(key) else {
        return -63.0;
    };
    if tool.projektil.is_some() {
        -22.0
    } else {
        -values
            .bewegung
            .augenhoehe_m
            .atan2((tool.reichweite_m * 0.65).max(0.10))
            .to_degrees()
    }
}

/// This test-only localhost orchestration writes an invitation to a newly
/// created file outside the repository. Never logs the code or starts a tunnel.
/// It exists only so two actual Bevy processes can connect and rejoin without
/// reading the user's menu or personal save. Normal sessions do not install it.
fn local_pair_review(
    c: Res<Capture>,
    role: Res<Role>,
    state: Res<State<GameState>>,
    host: Res<crate::net::sync::HostInfo>,
    status: Res<crate::net::sync::NetStatus>,
    players: Res<Players>,
    mut invite_written: Local<bool>,
) {
    if (c.case == "koop-host" || c.case == "first-minute-host" || c.case == "scanner:host" || c.case.starts_with("ice-sound:mix-host:") || matches!(c.case.as_str(), "volume:grove-pair:host" | "volume:grove-pair:resume-host")) && *role == Role::Host && !*invite_written {
        if let (Some(port), Some(code), Some(path)) = (
            host.port,
            host.code.as_ref(),
            std::env::var_os("EISPLANET_REVIEW_INVITE_FILE"),
        ) {
            use std::io::Write;
            let file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(PathBuf::from(path));
            if let Ok(mut file) = file {
                if write!(file, "127.0.0.1:{port}\n{code}\n").is_ok() {
                    *invite_written = true;
                    info!("REVIEW: ephemeral local test invite ready");
                }
            }
        }
    }
    if (c.case.starts_with("koop-")||c.case=="scanner:host"||c.case=="scanner:guest"||c.case.starts_with("ice-sound:mix-")||c.case.starts_with("volume:grove-pair:")) && c.frames % 120 == 0 {
        info!(
            "REVIEW: local pair role={:?} state={:?} status={:?} connected_players={}",
            *role,
            state.get(),
            *status,
            players.0.iter().filter(|p| p.connected).count()
        );
    }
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
        if e198_review::install(app,&case,&path){return;}
        if review_cockpit::install(app,&case,&path){return;}
        shop_review::install(app, &case);
        let gate = gate_route::make(&case, &path);
        let progression = progression::make(&case, &path);
        normal_pair::install(app, &case);
        volume_review::install(app, &case);
        art_review::install(app, &case);
        surface_review::install(app,&case);
        breath_review::install(app,&case);
        scanner_review::install(app,&case);
        crate::planet::ice_review::install(app,&case);
        let target_frames = std::env::var("EISPLANET_REVIEW_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(100, 6000);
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
        .init_resource::<JetpackReview>()
        .init_resource::<ToolReview>()
        .insert_resource(FirstMinuteReview { gate, progression, ..default() })
        .add_systems(Update, gate_route::milestones)
        .add_systems(PreUpdate, scripted_input.before(InputSystems))
        .add_systems(Update, (capture, local_pair_review))
        .add_systems(PostUpdate, fixture_actions.after(crate::tools::use_tool::ToolFrame::Input));
        wear_review::install(app);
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
    mut motion: MessageWriter<MouseMotion>,
    mut first: ResMut<FirstMinuteReview>,
    scene: FirstMinuteScene,
    game: Res<State<GameState>>,
    mode: Res<crate::input::InputMode>,
    values: Res<Balancing>,
    mut jet: ResMut<JetpackReview>,
    mut tools: ResMut<ToolReview>,
    packs: Option<Res<crate::player::jetpack::Jetpacks>>,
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
    if c.case == "first-minute" {
        let bought = first.bought;
        if let (Some(bought), Some(route)) = (bought, first.progression.as_mut()) {
            progression::input(route, bought, &scene, *mode, &values, window, &mut focus, &widgets, &mut key, &mut mouse, &mut motion);
            return;
        }
        if let (Some(bought), Some(route)) = (bought, first.gate.as_mut()) {
            gate_route::input(route, bought, &scene, *mode, &mut key, &mut motion);
            return;
        }
    }
    match c.case.as_str() {
        "first-minute" | "first-minute-guest" => {
            let duo = c.case == "first-minute-guest";
            if duo && !scene.normal_pair.as_ref().is_some_and(|pair|pair.guest_ready()) { return; }
            let solo_frame = if first.gate.is_some() { 520 } else { 30 };
            if !duo && first.menu_pressed {
                key(KeyCode::Enter, Key::Enter, ButtonState::Released);
                first.menu_pressed=false;
            } else if !duo && *game.get()==GameState::Menu && c.frames>=solo_frame && c.frames%8==0 {
                if let Some((entity,route,terminal))=next_solo_route(widgets.iter()) && first.menu_last!=Some(route) {
                    focus.set(entity,FocusCause::Navigated);
                    key(KeyCode::Enter,Key::Enter,ButtonState::Pressed);
                    first.menu_pressed=true;first.menu_last=Some(route);
                    info!("REVIEW: native menu route {route} terminal={terminal}");
                }
            }
            if *game.get() == GameState::Playing {
                let elapsed = first
                    .started
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_secs_f64();
                let actor = scene.players.get(scene.local.0);
                let volume = scene.ice.as_ref().and_then(|i| i.volume());
                let (focused, grabbed) = scene
                    .window_state
                    .single()
                    .map_or((false, false), |(w, c)| {
                        (w.focused, c.grab_mode != bevy::window::CursorGrabMode::None)
                    });
                let native_play = focused && grabbed && *mode == crate::input::InputMode::Play;
                // The native route begins on the deck. Verify actual open ice
                // rather than assuming a wall-clock duration equals distance.
                if native_play
                    && elapsed >= 0.5
                    && !first.walking
                    && !first.on_ice
                    && first.affordable.is_none()
                {
                    key(
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        ButtonState::Pressed,
                    );
                    first.walking = true;
                    info!("REVIEW: normal first walk down station ramp");
                }
                if !first.on_ice
                    && first.walking
                    && actor.is_some_and(|p| {
                        let q = scene.base.local(p.pose.pos);
                        p.motion.grounded
                            && q.z < scene.base.ramp_front_z() - 1.0
                            && (p.pose.pos.length()
                                - volume
                                    .and_then(|v| {
                                        scene
                                            .grid
                                            .as_ref()
                                            .and_then(|g| v.outer_radius(g, p.pose.pos.normalize()))
                                    })
                                    .unwrap_or(scene.base.radius_m))
                            .abs()
                                < 0.15
                    })
                {
                    key(
                        KeyCode::KeyW,
                        Key::Character("w".into()),
                        ButtonState::Released,
                    );
                    first.walking = false;
                    first.on_ice = true;
                    first.settle = Some(Instant::now());
                    info!("REVIEW: native route reached actual open ice; stop on ground");
                }
                if native_play
                    && first.on_ice
                    && !first.aimed
                    && actor.is_some_and(|p| p.motion.velocity.length() < 0.08)
                {
                    let p = actor.unwrap();
                    let pitch = p
                        .pose
                        .look
                        .normalize()
                        .dot(p.pose.pos.normalize())
                        .clamp(-1., 1.)
                        .asin();
                    let intended = -85.0_f64.to_radians();
                    let delta = (pitch - intended)
                        / (crate::player::controller::SENSITIVITY
                            * scene.prefs.mouse_sensitivity as f64);
                    motion.write(MouseMotion {
                        delta: Vec2::new(0.0, delta as f32),
                    });
                    first.aimed = true;
                    first.settle = Some(Instant::now());
                    info!("REVIEW: native downward aim for short-reach breath");
                }
                if native_play
                    && first.aimed
                    && !first.breathing
                    && first.affordable.is_none()
                    && first
                        .settle
                        .is_some_and(|t| t.elapsed().as_secs_f64() > 0.25)
                {
                    mouse.write(MouseButtonInput {
                        button: MouseButton::Left,
                        state: ButtonState::Pressed,
                        window,
                    });
                    first.breathing = true;
                    first.last_native_press = Some(Instant::now());
                    first.last_pulse = Some(Instant::now());
                    info!("REVIEW: native first breath on open ice");
                }
                // Native focus loss explicitly clears the game's held mouse
                // state. Never fake focus: only create a new physical-style
                // click event after the actual focused/captured window returns.
                if first.breathing && first.affordable.is_none() && native_play {
                    let active = actor.is_some_and(|p| p.using_tool);
                    let retry_due = first
                        .last_native_press
                        .is_none_or(|t| t.elapsed().as_secs_f64() > 0.6);
                    if first.rearm_pending {
                        mouse.write(MouseButtonInput {
                            button: MouseButton::Left,
                            state: ButtonState::Pressed,
                            window,
                        });
                        first.rearm_pending = false;
                        first.last_native_press = Some(Instant::now());
                        info!("REVIEW: native breath button re-pressed after actual release");
                    } else if retry_due && (!scene.held.pressed(MouseButton::Left) || !active) {
                        if scene.held.pressed(MouseButton::Left) {
                            mouse.write(MouseButtonInput {
                                button: MouseButton::Left,
                                state: ButtonState::Released,
                                window,
                            });
                            first.rearm_pending = true;
                        } else {
                            mouse.write(MouseButtonInput {
                                button: MouseButton::Left,
                                state: ButtonState::Pressed,
                                window,
                            });
                            first.last_native_press = Some(Instant::now());
                            info!(
                                "REVIEW: native breath button recovered after focus/hold release"
                            );
                        }
                    }
                }
                // Follow native snake-like lateral rows on the actual flat
                // starter cap in Volume. Legacy retains its original W path.
                if first.breathing && first.affordable.is_none() {
                    let earned = scene.ledger.money > first.last_income + 1e-8;
                    if earned {
                        first.last_income = scene.ledger.money;
                        first.last_pulse = Some(Instant::now());
                    }
                    if first.walking
                        && (!native_play
                            || first.step_started.is_some_and(|t| {
                                t.elapsed().as_secs_f64() > 0.80
                                    || first.step_origin.zip(actor).is_some_and(|(start, p)| {
                                        p.pose.pos.distance(start) >= 0.65
                                    })
                            }))
                    {
                        let code = first.step_key.take().unwrap_or(KeyCode::KeyW);
                        key(code, movement_key(code), ButtonState::Released);
                        first.walking = false;
                        first.step_started = None;
                        first.step_origin = None;
                        first.settle = Some(Instant::now());
                    } else if native_play
                        && !first.walking
                        && (earned
                            || first
                                .last_pulse
                                .is_some_and(|t| t.elapsed().as_secs_f64() > 1.65))
                        && first
                            .settle
                            .is_none_or(|t| t.elapsed().as_secs_f64() > 0.20)
                    {
                        let code = if let (Some(v), Some(p)) = (volume, actor) {
                            let q = scene.base.local(p.pose.pos);
                            let cap = (v.relief.start_radius_m() - 4.0).max(0.5);
                            let side =
                                ((cap * cap - q.z * q.z).max(0.).sqrt() - 1.0).clamp(0.5, 10.0);
                            if p.pose.pos.normalize().distance(v.relief.start_direction())
                                * scene.base.radius_m
                                >= cap
                            {
                                // Recover toward interior using the actual
                                // station-local position, never jump/teleport.
                                if q.x.abs() > 3.0 {
                                    if q.x > 0. {
                                        KeyCode::KeyA
                                    } else {
                                        KeyCode::KeyD
                                    }
                                } else {
                                    KeyCode::KeyS
                                }
                            } else if (first.lane_right && q.x >= side)
                                || (!first.lane_right && q.x <= -side)
                            {
                                first.lane_right = !first.lane_right;
                                KeyCode::KeyW
                            } else if first.lane_right {
                                KeyCode::KeyD
                            } else {
                                KeyCode::KeyA
                            }
                        } else {
                            KeyCode::KeyW
                        };
                        key(code, movement_key(code), ButtonState::Pressed);
                        first.step_key = Some(code);
                        first.walking = true;
                        first.step_started = Some(Instant::now());
                        first.step_origin = actor.map(|p| p.pose.pos);
                        first.last_pulse = Some(Instant::now());
                    }
                }
                if c.frames % 150 == 0 {
                    if let Some(p) = actor {
                        let query_target = |player: &crate::session::PlayerState| {
                            scene
                                .grid
                                .as_ref()
                                .and_then(|g| {
                                    if let Some(ice) = scene.ice.as_ref() {
                                        crate::tools::use_tool::ground_target_world(
                                            player, &values, g, ice,
                                        )
                                    } else {
                                        crate::tools::use_tool::ground_target(
                                            player,
                                            &values,
                                            g.radius(),
                                        )
                                    }
                                })
                                .map(|t| (t.distance_m, t.hit_point.length()))
                        };
                        let target = query_target(p);
                        let local_target = scene
                            .local_aim
                            .as_ref()
                            .and_then(|aim| query_target(&aim.refresh(p)));
                        let support = volume.and_then(|v| {
                            scene
                                .grid
                                .as_ref()
                                .and_then(|g| v.outer_radius(g, p.pose.pos.normalize()))
                        });
                        let chord = volume.map(|v| {
                            p.pose.pos.normalize().distance(v.relief.start_direction())
                                * scene.base.radius_m
                        });
                        let eye_error = p.aim_from.distance(
                            p.pose.pos + p.pose.pos.normalize() * values.bewegung.augenhoehe_m,
                        );
                        info!(
                            "REVIEW: normal elapsed={elapsed:.2}s balance={:.5} open_ice={} walking={} active={} grounded={} speed={:.3} target={target:?} local_target={local_target:?} actual_feet_r={:.5} support={support:?} starter_chord={chord:?} aim_eye_error={eye_error:.3} aim={:?} focus={focused} captured={grabbed} mouse_held={} w/a/d={} {} {}",
                            scene.ledger.money,
                            first.on_ice,
                            first.walking,
                            p.using_tool,
                            p.motion.grounded,
                            p.motion.velocity.length(),
                            p.pose.pos.length(),
                            p.aim,
                            scene.held.pressed(MouseButton::Left),
                            scene.keyboard.pressed(KeyCode::KeyW),
                            scene.keyboard.pressed(KeyCode::KeyA),
                            scene.keyboard.pressed(KeyCode::KeyD)
                        );
                    }
                }
                if scene.ledger.money + 1e-8 >= values.werkzeuge["feuerstock"].preis
                    && first.affordable.is_none()
                {
                    first.affordable = Some(Instant::now());
                    let code = first.step_key.take().unwrap_or(KeyCode::KeyW);
                    key(code, movement_key(code), ButtonState::Released);
                    mouse.write(MouseButtonInput {
                        button: MouseButton::Left,
                        state: ButtonState::Released,
                        window,
                    });
                    first.walking = false;
                    first.breathing = false;
                    info!(
                        "REVIEW: normal first upgrade affordable at {:.3}s ledger={:.5}",
                        elapsed, scene.ledger.money
                    );
                }
                if let Some(ready) = first.affordable {
                    if ready.elapsed().as_secs_f64() > 0.3 && !first.shop_open {
                        key(
                            KeyCode::KeyB,
                            Key::Character("b".into()),
                            ButtonState::Pressed,
                        );
                        first.shop_open = true;
                    }
                    if first.shop_open
                        && *mode == crate::input::InputMode::Shop
                        && first.clicked.is_none()
                    {
                        key(
                            KeyCode::KeyB,
                            Key::Character("b".into()),
                            ButtonState::Released,
                        );
                        if let Some((entity, _)) =
                            widgets.iter().find(|(_, k)| k.0 == "shop:tool:feuerstock")
                        {
                            focus.set(entity, FocusCause::Navigated);
                            key(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
                            first.clicked = Some(Instant::now());
                        }
                    }
                    if first
                        .clicked
                        .is_some_and(|t| t.elapsed().as_secs_f64() > 0.1)
                    {
                        key(KeyCode::Enter, Key::Enter, ButtonState::Released);
                    }
                }
                if scene.stock.tools.contains("feuerstock") && first.bought.is_none() {
                    first.bought = Some(Instant::now());
                    info!(
                        "REVIEW: first tool purchase confirmed from normal income {:.3}s ledger={:.5}",
                        elapsed, scene.ledger.money
                    );
                }
            }
        }
        "join-invalid" => {
            if first.menu_pressed {
                key(KeyCode::Enter,Key::Enter,ButtonState::Released);first.menu_pressed=false;
            }else if c.frames>=30&&c.frames%8==0{
                let next=["menu:OpenCoop","menu:OpenJoin","field:Address"].into_iter().find_map(|route|widgets.iter().find(|(_,k)|k.0==route).map(|(e,_)|(e,route)));
                if let Some((entity,route))=next&&first.menu_last!=Some(route){
                    focus.set(entity,FocusCause::Navigated); key(KeyCode::Enter,Key::Enter,ButtonState::Pressed);
                    first.menu_pressed=true;first.menu_last=Some(route);
                    if route=="field:Address"{info!("REVIEW: invalid join submitted through native Enter");}
                }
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
            if wear_review::enabled() { return; }
            if c.frames == 75 {
                mouse.write(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Pressed,
                    window,
                });
                tools.launch = Some(Instant::now());
                info!("REVIEW: native MouseButton Left pressed");
            }
            if tool_timeline()
                && !tools.released
                && tools
                    .launch
                    .is_some_and(|t| t.elapsed().as_secs_f64() >= 2.8)
            {
                mouse.write(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Released,
                    window,
                });
                tools.released = true;
                info!("REVIEW: native MouseButton Left released");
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
            if wear_review::enabled() { return; }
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
        "jetpack:ego" => {
            if c.frames >= 75 && jet.launch.is_none() && packs.as_ref().is_some_and(|p| p.unlocked)
            {
                key(KeyCode::Space, Key::Space, ButtonState::Pressed);
                key(
                    KeyCode::KeyW,
                    Key::Character("w".into()),
                    ButtonState::Pressed,
                );
                jet.launch = Some(Instant::now());
                info!("REVIEW: native Space + W pressed");
            }
            if !jet.released
                && jet
                    .launch
                    .is_some_and(|t| t.elapsed().as_secs_f64() >= 1.05)
            {
                key(KeyCode::Space, Key::Space, ButtonState::Released);
                key(
                    KeyCode::KeyW,
                    Key::Character("w".into()),
                    ButtonState::Released,
                );
                jet.released = true;
                info!("REVIEW: native Space + W released");
            }
        }
        "shop" => {
            if c.frames == 40 {
                key(
                    KeyCode::KeyB,
                    Key::Character("b".into()),
                    ButtonState::Pressed,
                );
            }
            if c.frames == 41 {
                key(
                    KeyCode::KeyB,
                    Key::Character("b".into()),
                    ButtonState::Released,
                );
            }
        }
        "pause" => {
            if c.frames == 40 {
                key(KeyCode::Escape, Key::Escape, ButtonState::Pressed);
            }
            if c.frames == 41 {
                key(KeyCode::Escape, Key::Escape, ButtonState::Released);
            }
        }
        "walk" | "koop-guest" => {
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
fn snap_fixture_pose(world: &mut World, pose: PlayerPose) {
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world
        .resource_mut::<crate::player::controller::LocalBody>()
        .review_snap(pose, epoch);
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look: pose.look,
            enabled: true,
            ..default()
        }));
}
fn fixture_actions(world: &mut World) {
    let c = world.resource::<Capture>();
    let (frame, end, case) = (c.frames, c.target_frames, c.case.clone());
    if normal_pair::frame(world, frame, &case) {return;}
    if surface_review::pair(world, frame, &case) {return;}
    if case.starts_with("art:") { art_review::frame(world, frame, end, &case); return; }
    if case.starts_with("ice-sound:"){crate::planet::ice_review::frame(world,frame,&case);return;}
    if case.starts_with("scanner:"){scanner_review::frame(world,frame,&case);return;}
    if case.starts_with("volume:surface") { surface_review::step(world,frame,&case);return;}
    if case == "volume:breath" { breath_review::frame(world,frame);return; }
    if case == "first-minute" {
        world.resource_scope(|world, mut first: Mut<FirstMinuteReview>| {
            let ready = first.bought.is_some() && first.affordable.is_some();
            if let Some(route) = first.gate.as_mut() { gate_route::fixture(world, route, ready); }
        });
        return;
    }
    if case.starts_with("volume:coast") { crate::planet::coast::review_step(world, frame, &case); return; }
    if matches!(case.as_str(), "volume:machines" | "volume:utility") { return; }
    if case.starts_with("volume:") {
        volume_review::frame(world, frame, &case);
        return;
    }
    if matches!(case.as_str(), "jetpack:ego" | "jetpack:partner") {
        jetpack_fixture(world, frame, case.ends_with(":partner"));
        return;
    }
    if let Some(key) = case.strip_prefix("tool-partner:") {
        partner_tool_fixture(world, frame, key);
        return;
    }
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
            .unwrap_or_else(|| {
                if kind == "tool" {
                    tool_pitch(world.resource::<Balancing>(), key)
                } else {
                    -10.0
                }
            })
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
        snap_fixture_pose(
            world,
            PlayerPose {
                pos: target * radius,
                look,
            },
        );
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
    if kind == "tool" && frame >= 75 && !wear_review::enabled() {
        let switch = {
            let mut s = world.resource_mut::<ToolReview>();
            let switch = tool_timeline()
                && !s.switched
                && s.launch.is_some_and(|t| t.elapsed().as_secs_f64() >= 2.4);
            if switch {
                s.switched = true;
            }
            switch
        };
        if switch {
            let at = world.resource::<Players>().get(id).unwrap().pose.pos;
            let kind = if key == "atem" {
                ActionKind::Buy {
                    item: ItemKey {
                        category: Category::Werkzeug,
                        key: "feuerstock".into(),
                    },
                    at,
                }
            } else {
                ActionKind::SelectTool("atem".into())
            };
            world.resource_mut::<Outbox>().push(kind);
            info!("REVIEW: local tool switch while mouse held");
        }
        observe_tool(world, id, key, frame);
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
        if frame >= 90 && frame < end.saturating_sub(1) && !wear_review::enabled() {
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
/// One observed partner in an isolated solo fixture. Purchase, continuous use
/// and switch still enter the real authoritative inbox and simulation.
fn partner_tool_fixture(world: &mut World, frame: u32, key: &str) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let radius = world.resource::<PlanetGrid>().radius();
    if frame == 30 {
        let Some(p) = world.resource::<Players>().get(id) else {
            return;
        };
        let up = p.pose.pos.normalize();
        let ahead =
            (p.pose.look - up * p.pose.look.dot(up)).normalize_or(up.any_orthonormal_vector());
        let target = crate::tools::use_tool::travel(up, ahead, 42.0, radius);
        let direction =
            (ahead - target * ahead.dot(target)).normalize_or(target.any_orthonormal_vector());
        let host_look = direction * 0.96 - target * 0.28;
        let host_pose = PlayerPose {
            pos: target * radius,
            look: host_look.normalize(),
        };
        if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
            p.pose = host_pose;
            p.reset_motion(radius);
        }
        let guest_distance=if wear_review::enabled() { 2.0 } else { 3.8 };
        let guest = crate::tools::use_tool::travel(target, direction, guest_distance, radius);
        let f =
            (direction - guest * guest.dot(direction)).normalize_or(guest.any_orthonormal_vector());
        let side = guest.cross(f).normalize();
        let facing = (-f * 0.57 + side * 0.82).normalize();
        let pitch = std::env::var("EISPLANET_REVIEW_PITCH")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| tool_pitch(world.resource::<Balancing>(), key))
            .clamp(-85.0, 40.0)
            .to_radians();
        let look = facing * pitch.cos() + guest * pitch.sin();
        world.resource_mut::<Players>().join(
            PlayerId::GUEST,
            PlayerPose {
                pos: guest * radius,
                look,
            },
        );
        snap_fixture_pose(world, host_pose);
        world.resource_mut::<Ledger>().money = 1_000_000_000.;
        let kind = if key == "atem" {
            ActionKind::SelectTool(key.into())
        } else {
            ActionKind::Buy {
                item: ItemKey {
                    category: Category::Werkzeug,
                    key: key.into(),
                },
                at: guest * radius,
            }
        };
        world
            .resource_mut::<crate::session::Inbox>()
            .0
            .push(Action {
                player: PlayerId::GUEST,
                seq: frame * 4,
                kind,
            });
        info!("REVIEW: synthetic partner fixture actual purchase/select {key}");
    }
    if frame < 75 || wear_review::enabled() {
        return;
    }
    let Some(p) = world.resource::<Players>().get(PlayerId::GUEST) else {
        return;
    };
    let eye =
        p.pose.pos + p.pose.pos.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let look = p.pose.look;
    let (active, switch) = {
        let mut state = world.resource_mut::<ToolReview>();
        if state.launch.is_none() {
            state.launch = Some(Instant::now());
            info!("REVIEW: synthetic partner UseTool {key}");
        }
        let elapsed = state.launch.unwrap().elapsed().as_secs_f64();
        let switch = tool_timeline() && !state.switched && elapsed >= 2.4;
        if switch {
            state.switched = true;
        }
        if tool_timeline() && elapsed >= 2.8 {
            state.released = true;
        }
        (!state.released, switch)
    };
    let mut inbox = world.resource_mut::<crate::session::Inbox>();
    inbox.0.push(Action {
        player: PlayerId::GUEST,
        seq: frame * 4,
        kind: ActionKind::UseTool {
            active,
            from: eye,
            aim: look,
        },
    });
    if switch {
        info!("REVIEW: synthetic partner switch while held");
        let kind = if key == "atem" {
            ActionKind::Buy {
                item: ItemKey {
                    category: Category::Werkzeug,
                    key: "feuerstock".into(),
                },
                at: eye,
            }
        } else {
            ActionKind::SelectTool("atem".into())
        };
        inbox.0.push(Action {
            player: PlayerId::GUEST,
            seq: frame * 4 + 1,
            kind,
        });
    }
    drop(inbox);
    observe_tool(world, PlayerId::GUEST, key, frame);
}
fn observe_tool(world: &mut World, id: PlayerId, key: &str, frame: u32) {
    let Some(p) = world.resource::<Players>().get(id) else {
        return;
    };
    let active = p.using_tool && p.tool == key;
    let selected = p.tool.clone();
    let hit = world
        .resource::<crate::session::TickHits>()
        .0
        .iter()
        .any(|h| h.cause == Cause::Player(id));
    let thaw = world
        .resource::<crate::session::TickThaw>()
        .0
        .iter()
        .any(|h| h.cause == Cause::Player(id) && h.direct_m2 > 0.0);
    let mut state = world.resource_mut::<ToolReview>();
    state.saw_active |= active;
    state.saw_hit |= hit;
    state.saw_thaw |= thaw;
    if frame % 8 == 0 {
        info!(
            "REVIEW: tool frame={frame} actor={id:?} equipped={selected} active={active} confirmed_hit={hit} new_thaw={thaw}"
        );
    }
}

fn jetpack_fixture(world: &mut World, frame: u32, partner: bool) {
    if *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let radius = world.resource::<PlanetGrid>().radius();
    let Some(player) = world.resource::<Players>().get(id) else {
        return;
    };
    if frame == 30 {
        let up = player.pose.pos.normalize();
        let ahead = (player.pose.look - up * player.pose.look.dot(up))
            .normalize_or(up.any_orthonormal_vector());
        let target = crate::tools::use_tool::travel(up, ahead, 42.0, radius);
        let direction =
            (ahead - target * ahead.dot(target)).normalize_or(target.any_orthonormal_vector());
        let pitch = if partner { 10.0_f64 } else { -18.0_f64 }.to_radians();
        let look = direction * pitch.cos() + target * pitch.sin();
        if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
            p.pose = PlayerPose {
                pos: target * radius,
                look,
            };
            p.reset_motion(radius);
        }
        if partner {
            let guest = crate::tools::use_tool::travel(target, direction, 7.2, radius);
            let f = (direction - guest * direction.dot(guest))
                .normalize_or(guest.any_orthonormal_vector());
            let side = guest.cross(f).normalize();
            let look = (f * 0.68 + side * 0.73).normalize();
            world.resource_mut::<Players>().join(
                PlayerId::GUEST,
                PlayerPose {
                    pos: guest * radius,
                    look,
                },
            );
        }
        snap_fixture_pose(
            world,
            PlayerPose {
                pos: target * radius,
                look,
            },
        );
        world.resource_mut::<Ledger>().money = 1_000_000_000.;
        world.resource_mut::<Outbox>().push(ActionKind::Buy {
            item: ItemKey {
                category: Category::Werkzeug,
                key: "feuerstock".into(),
            },
            at: target * radius,
        });
        info!("REVIEW: isolated fixture buy first tool");
    }
    if frame == 55 {
        let at = world.resource::<Players>().get(id).unwrap().pose.pos;
        let mut out = world.resource_mut::<Outbox>();
        out.push(ActionKind::Buy {
            item: ItemKey {
                category: Category::Ausruestung,
                key: "jetpack".into(),
            },
            at,
        });
        out.push(ActionKind::SelectTool("atem".into()));
        info!("REVIEW: isolated fixture buy jetpack and select breath");
    }
    if frame < 75
        || !world
            .resource::<crate::player::jetpack::Jetpacks>()
            .unlocked
    {
        return;
    }
    if partner {
        let Some(g) = world.resource::<Players>().get(PlayerId::GUEST) else {
            return;
        };
        let look = g.pose.look;
        let (pressed, held) = {
            let mut s = world.resource_mut::<JetpackReview>();
            let pressed = s.launch.is_none();
            if pressed {
                s.launch = Some(Instant::now());
                info!("REVIEW: synthetic partner Jump + JetpackHeld through Inbox");
            }
            let held = s.launch.is_some_and(|t| t.elapsed().as_secs_f64() < 0.83);
            if !held && !s.released {
                s.released = true;
                info!("REVIEW: synthetic partner release");
            }
            (pressed, held)
        };
        let mut inbox = world.resource_mut::<crate::session::Inbox>();
        inbox.0.push(Action {
            player: PlayerId::GUEST,
            seq: frame * 4,
            kind: ActionKind::Walk(WalkIntent {
                look,
                enabled: true,
                ..default()
            }),
        });
        if pressed {
            inbox.0.push(Action {
                player: PlayerId::GUEST,
                seq: frame * 4 + 1,
                kind: ActionKind::Jump,
            });
        }
        inbox.0.push(Action {
            player: PlayerId::GUEST,
            seq: frame * 4 + 2,
            kind: ActionKind::JetpackHeld(held),
        });
    }
    let actor = if partner { PlayerId::GUEST } else { id };
    let Some(p) = world.resource::<Players>().get(actor) else {
        return;
    };
    let (grounded, height) = (p.motion.grounded, p.pose.pos.length() - radius);
    let Some(pack) = world
        .resource::<crate::player::jetpack::Jetpacks>()
        .state(actor)
        .copied()
    else {
        return;
    };
    let mut s = world.resource_mut::<JetpackReview>();
    if s.initial_reserve.is_none() {
        s.initial_reserve = Some(pack.reserve_s);
        s.min_reserve = pack.reserve_s;
    }
    s.min_reserve = s.min_reserve.min(pack.reserve_s);
    s.max_height = s.max_height.max(height);
    if pack.thrust > 0.0 && !s.saw_thrust {
        s.saw_thrust = true;
        info!(
            "REVIEW: confirmed jetpack ignition seq={} reserve={:.3}s height={:.3}m power={:.2}",
            pack.ignition_seq, pack.reserve_s, height, pack.thrust
        );
    }
    if pack.thrust <= 0.0 && s.last_thrust > 0.0 && !grounded {
        s.saw_coast = true;
        info!("REVIEW: confirmed jetpack coast height={:.3}m", height);
    }
    s.last_thrust = pack.thrust;
    if grounded && s.released && s.saw_thrust && s.landed.is_none() {
        s.landed = Some(Instant::now());
        info!(
            "REVIEW: confirmed landing, max_height={:.3}m min_reserve={:.3}s, ignition/coast={} / {}",
            s.max_height, s.min_reserve, s.saw_thrust, s.saw_coast
        );
    }
    if frame % 8 == 0 {
        info!(
            "REVIEW: jetpack frame={frame} actor={:?} height={height:.3} grounded={grounded} reserve={:.3}s thrust={:.3} seq={}",
            actor, pack.reserve_s, pack.thrust, pack.ignition_seq
        );
    }
}

fn capture(
    mut commands: Commands,
    mut c: ResMut<Capture>,
    time: Res<Time<Real>>,
    focus: Res<InputFocus>,
    widgets: Query<&WidgetKey>,
    jet: Res<JetpackReview>,
    tools: Res<ToolReview>,
    first: Res<FirstMinuteReview>,
    mode: Res<crate::input::InputMode>,
    mut last_motion_capture: Local<f64>,
    wear: Option<Res<wear_review::ReviewState>>,
    breath: Option<Res<breath_review::BreathReview>>,
    mut exit: MessageWriter<AppExit>,
) {
    c.frames += 1;
    // Ordinary duo review has its own bounded receipt/peer capture lifecycle.
    if normal_pair::matches(&c.case) { return; }
    if c.frames > 20 && !c.requested {
        c.frame_ms.push(time.delta_secs_f64() * 1000.0);
    }
    let jetcase = c.case.starts_with("jetpack:");
    let toolcase = toolcase(&c.case);
    let sequence = toolcase && tool_timeline();
    let normalcase = c.case == "first-minute";
    let route_case = normalcase && first.gate.is_some();
    let progression_case = normalcase && first.progression.is_some();
    let wear_done=wear.as_ref().is_some_and(|w|w.done);
    let final_due = (wear_done || c.frames >= c.target_frames
        || (normalcase && c.start.elapsed().as_secs() > 65)
        || (normalcase
            && first
                .bought
                .is_some_and(|t| t.elapsed().as_secs_f64() > 0.75)))
        && !c.requested
        && (wear.is_none() || wear_done)
        && (!jetcase || jet.finished() || c.start.elapsed().as_secs() > 45)
        && (!normalcase
            || first
                .bought
                .is_some_and(|t| t.elapsed().as_secs_f64() > 0.75)
            || c.start.elapsed().as_secs() > 65)
        && (!sequence
            || (tools.released
                && tools
                    .launch
                    .is_some_and(|t| t.elapsed().as_secs_f64() > 3.25))
            || c.start.elapsed().as_secs() > 45);
    let final_due = if progression_case {
        !c.requested && (first.progression.as_ref().is_some_and(|r| r.terminal()) || c.start.elapsed().as_secs() > 180)
    } else if route_case {
        !c.requested && (first.gate.as_ref().is_some_and(|r| r.terminal()) || c.start.elapsed().as_secs() > 120)
    } else { final_due };
    // Optional screenshot strip for motion analysis; separate from performance runs.
    let motioncase = c.case.starts_with("shop-review:motion");
    let movie_frame = motioncase && *mode == crate::input::InputMode::Shop && time.elapsed_secs_f64() - *last_motion_capture >= 0.030;
    if !final_due
        && (!route_case || first.gate.as_ref().is_some_and(|r| r.driving()))
        && wear.is_none()
        && !c.requested
        && c.frames >= 40
        && (movie_frame || (!motioncase && c.frames % if normalcase || c.case.starts_with("shop-review:") { 24 } else { 8 } == 0))
        && let Some(dir) = &c.sequence
    {
        let path = if motioncase {
            *last_motion_capture = time.elapsed_secs_f64();
            dir.join(format!("frame-{:05}-ms-{:08}.png", c.frames, (time.elapsed_secs_f64() * 1000.) as u64))
        } else {
            dir.join(format!("frame-{:05}.png", c.frames))
        };
        if !path.exists() {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    if final_due {
        if let Some(route) = &first.gate { route.report(); }
        if let Some(route) = &first.progression { route.report(); }
        if normalcase {
            info!(
                "REVIEW: normal sequence affordable={} bought={}",
                first.affordable.is_some(),
                first.bought.is_some()
            );
        }
        if jetcase {
            info!(
                "REVIEW: jetpack result ignition={} coast={} landing={} fuel_start={:?} min_fuel={:.3}s max_height={:.3}m",
                jet.saw_thrust,
                jet.saw_coast,
                jet.landed.is_some(),
                jet.initial_reserve,
                jet.min_reserve,
                jet.max_height
            );
        }
        if toolcase && wear.is_none() {
            info!(
                "REVIEW: tool result active={} confirmed_hit={} new_thaw={} switched={} native_or_synthetic_fixture",
                tools.saw_active, tools.saw_hit, tools.saw_thaw, tools.switched
            );
        }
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
        if progression_case && !first.progression.as_ref().is_some_and(|r| r.done()) {
            eprintln!("E111 native progression failed: earned second tool purchase not confirmed");
            exit.write(AppExit::error());
        } else if route_case && !first.gate.as_ref().is_some_and(|r| r.done()) {
            eprintln!("E155 continuous gate route failed: native purchase/entry/moving gate view not confirmed");
            exit.write(AppExit::error());
        } else if c.case == "volume:breath" && !breath.as_ref().is_some_and(|r| r.done) {
            eprintln!("E99 breath review failed: actual native normal tool melt/visual ownership not proven");
            exit.write(AppExit::error());
        } else if normalcase && (first.affordable.is_none() || first.bought.is_none()) {
            eprintln!("First-minute review failed: native purchase not confirmed");
            exit.write(AppExit::error());
        } else {
            exit.write(AppExit::Success);
        }
    } else if (wear.is_some() && (c.start.elapsed().as_secs() > 145 || c.frames > c.target_frames+900))
        || (!jetcase && !sequence && !normalcase && c.frames > c.target_frames + 900)
        || ((jetcase || sequence) && c.start.elapsed().as_secs() > 65)
        || (normalcase && c.start.elapsed().as_secs() > if progression_case { 205 } else if route_case { 145 } else { 95 })
    {
        eprintln!("UI review timed out");
        exit.write(AppExit::error());
    }
}
