//! E184: native Studio example and deterministic delivery/interaction route.
//! All milestones are explicitly labelled demonstration fixtures, never a game save.
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/studio/nature/mod.rs"]
mod nature;
#[path = "../src/studio/onboarding/mod.rs"]
mod onboarding;
use bevy::{
    app::AppExit,
    asset::{AssetPlugin, LoadState, RenderAssetUsages},
    gltf::GltfAssetLabel,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    text::TextLayoutInfo,
    ui::{ComputedNode, UiGlobalTransform},
    window::{PresentMode, PrimaryWindow},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::UiLunexPlugins;
use locale::Language;
use onboarding::{model::*, view::*};
use std::path::PathBuf;
#[derive(Component)]
struct SceneCamera;
#[derive(Resource, Default)]
struct Landscape {
    expected: usize,
    ready: usize,
    moves: usize,
}
#[derive(Resource)]
struct Review {
    out: PathBuf,
    frames: u32,
    errors: usize,
    stages: Vec<String>,
    requested: Vec<PathBuf>,
    last_loading_cleared: bool,
    animation_frames: std::collections::BTreeSet<usize>,
}
fn new_state() -> Delivered {
    Delivered {
        loading: Some(Loading::Terrain),
        ..Default::default()
    }
}
fn completed() -> Delivered {
    Delivered {
        has_used_breath: true,
        first_payout_received: true,
        first_tool_purchased: true,
        ..Default::default()
    }
}
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let code = args.next().expect("de|en|--self-test");
    if code == "--self-test" {
        for l in [Language::De, Language::En] {
            let mut v = GuideView::new(Guide::from_snapshot(new_state(), false), l).unwrap();
            assert_eq!(
                v.guide().presentation(),
                Presentation::Loading(Loading::Terrain)
            );
            v.deliver(Delivered::default());
            assert_eq!(v.guide().presentation(), Presentation::Hint(Step::Breath));
            v.choose(Choice::Skip);
            assert_eq!(v.guide().presentation(), Presentation::Resume);
            v.choose(Choice::Repeat);
            assert_eq!(v.guide().presentation(), Presentation::Hint(Step::Breath));
            v.deliver(completed());
            assert_eq!(v.guide().presentation(), Presentation::Complete);
            let mut s = completed();
            s.role = Role::Guest;
            s.connected = true;
            v.deliver(s);
            assert_eq!(
                v.guide().presentation(),
                Presentation::Hint(Step::CoopGuest)
            );
            v.choose(Choice::AcknowledgeCoop);
            assert_eq!(v.guide().presentation(), Presentation::Complete);
            s.native_hint_active = true;
            v.deliver(s);
            assert_eq!(v.guide().presentation(), Presentation::Hidden);
        }
        println!(
            "E184 CPU PASS: two catalogs/state fixtures/skip-repeat/late guest/already purchased/native hint precedence"
        );
        return AppExit::Success;
    }
    let lang = Language::from_code(&code).unwrap();
    let review = args.next().map(PathBuf::from);
    let size = args.next().unwrap_or_else(|| "720".into());
    let resolution = if size == "uw" {
        (1680u32, 720u32)
    } else {
        (853u32, 480u32)
    };
    let initial = if review.is_some() {
        new_state()
    } else {
        Delivered::default()
    };
    let assets = std::env::current_dir().unwrap().join("assets");
    assert!(assets.join("studio/e184/field.png").is_file());
    let mut app = App::new();
    app.insert_resource(GuideView::new(Guide::from_snapshot(initial, false), lang).unwrap())
        .insert_resource(ClearColor(Color::srgb(0.43, 0.72, 0.89)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.81, 0.91, 1.),
            brightness: 880.,
            ..default()
        })
        .init_resource::<Landscape>()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E184 / Studio state-fixture review".into(),
                        resolution: resolution.into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((UiLunexPlugins, GuideViewPlugin))
        .add_systems(Startup, landscape)
        .add_systems(PreUpdate, drive_example.after(InputSystems));
    if let Some(out) = review {
        assert!(out.is_absolute() && out.is_dir() && !out.join("00-loading-terrain.png").exists());
        app.insert_resource(Review {
            out,
            frames: 0,
            errors: 0,
            stages: vec![],
            requested: vec![],
            last_loading_cleared: false,
            animation_frames: Default::default(),
        })
        .add_systems(PreUpdate, scripted.before(InputSystems))
        .add_systems(Last, review_frames);
    }
    app.run()
}
// A continuous, shaded terrain stage shaped around E168's anchored natural assets.
// This review-only mesh has no collision/thaw behavior and is never registered in the game.
fn review_height(x: f32, z: f32) -> f32 {
    let local = 0.15 * (x * 0.32 + z * 0.21).sin()
        + 0.16 * (z * 0.32 - x * 0.17).cos()
        + 0.4 * ((x.abs() - 3.0) / 13.).clamp(0., 1.);
    let outer = (((-z - 16.) / 27.).clamp(0., 1.)).powf(1.35);
    let ridge = 5.0 + 4.4 * (x * 0.105).sin().abs() + 2.1 * (x * 0.235 + z * 0.056).sin();
    let side = ((x.abs() - 15.) / 32.).clamp(0., 1.);
    local + outer * ridge + side * (1.8 + 1.6 * (z * 0.12).cos())
}
fn review_surface() -> Mesh {
    let n = 201usize;
    let span = 126.;
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut cols = Vec::new();
    let mut idx = Vec::new();
    for iz in 0..n {
        for ix in 0..n {
            let x = (ix as f32 / (n - 1) as f32 - 0.5) * span;
            let z = (iz as f32 / (n - 1) as f32 - 0.5) * span;
            let h = review_height(x, z);
            let dx = review_height(x + 0.07, z) - review_height(x - 0.07, z);
            let dz = review_height(x, z + 0.07) - review_height(x, z - 0.07);
            pos.push([x, h, z]);
            nor.push(Vec3::new(-dx, 0.14, -dz).normalize().to_array());
            let v = (0.50
                + 0.25 * (x * 0.46 + z * 0.24).sin()
                + 0.18 * (z * 0.63 - x * 0.18).cos()
                + 0.06 * (x * 4.3 - z * 3.1).sin())
            .clamp(0., 1.);
            let frost = (v * 1.3 - 0.28 + (h / 6.).clamp(0., 0.6)).clamp(0., 1.);
            let earth = [0.144, 0.28, 0.20];
            let snow = [0.54, 0.72, 0.76];
            let path = (1.0 - (x - 0.7 * (z * 0.34).sin()).abs() / 2.0).clamp(0., 1.)
                * (1. - (((-z - 10.) / 18.).clamp(0., 1.)));
            let col: [f32; 4] = std::array::from_fn(|i| {
                if i == 3 {
                    1.
                } else {
                    let c = earth[i] * (1. - frost) + snow[i] * frost;
                    c * (1. - path * 0.66) + [0.29, 0.31, 0.23][i] * path * 0.66
                }
            });
            cols.push(col);
            if ix + 1 < n && iz + 1 < n {
                let a = (iz * n + ix) as u32;
                let n = n as u32;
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
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, cols)
    .with_inserted_indices(Indices::U32(idx))
}
fn landscape(
    mut c: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut landscape: ResMut<Landscape>,
) {
    // Actual source asset group E168, not the live planet. Illustrated native review stage.
    let root = std::env::current_dir().unwrap().join("assets");
    let lib = nature::NatureLibrary::load(&root).expect("E168 source manifest");
    let instances = lib
        .instances("forest_clearing", 168)
        .expect("E168 composition");
    landscape.expected = instances.len();
    println!(
        "E184 E168 landscape expected={} group=forest_clearing seed=168",
        landscape.expected
    );
    c.spawn((
        Mesh3d(meshes.add(review_surface())),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.91,
            ..default()
        })),
        Transform::IDENTITY,
    ));
    for inst in instances {
        let p = inst.offset_xz;
        let radius = if inst.kind == "rock" {
            inst.canopy_radius_m * 0.82
        } else if inst.kind == "tree" {
            inst.canopy_radius_m * 0.14
        } else {
            inst.canopy_radius_m * 0.32
        };
        let mut support = review_height(p.x, p.y);
        for k in 0..16 {
            let a = std::f32::consts::TAU * k as f32 / 16.;
            support = support.min(review_height(
                p.x + a.cos() * radius,
                p.y + a.sin() * radius,
            ));
        }
        let at = Vec3::new(p.x, support - 0.032, p.y);
        c.spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(inst.path.clone()))),
            inst.transform_on_surface(at, Vec3::Y),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Landscape>| s.ready += 1);
    }
    c.spawn((
        DirectionalLight {
            illuminance: 12500.,
            color: Color::srgb(1., 0.93, 0.80),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-12., 15., 6.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    c.spawn((
        Camera3d::default(),
        SceneCamera,
        Transform::from_xyz(4.5, 6.7, 17.5).looking_at(Vec3::new(-1.3, 1.9, -9.0), Vec3::Y),
    ));
}
fn drive_example(
    mut input: MessageReader<KeyboardInput>,
    mut cam: Query<&mut Transform, With<SceneCamera>>,
    mut landscape: ResMut<Landscape>,
    mut view: ResMut<GuideView>,
) {
    for e in input.read() {
        if e.state != ButtonState::Pressed || e.repeat {
            continue;
        }
        if e.key_code == KeyCode::KeyW
            && !matches!(view.guide().presentation(), Presentation::Loading(_))
        {
            if let Ok(mut t) = cam.single_mut() {
                let direction = *t.forward();
                t.translation += direction * 0.42;
                landscape.moves += 1;
                println!("E184 nonblocking native movement count={}", landscape.moves);
            }
        } // Interactive demo fixture controls; not exposed as game progress actions.
        if matches!(
            e.key_code,
            KeyCode::Digit1
                | KeyCode::Digit2
                | KeyCode::Digit3
                | KeyCode::Digit4
                | KeyCode::Digit5
                | KeyCode::Digit6
                | KeyCode::Digit7
                | KeyCode::Digit8
        ) {
            let mut s = Delivered::default();
            match e.key_code {
                KeyCode::Digit2 => s.has_used_breath = true,
                KeyCode::Digit3 => {
                    s.has_used_breath = true;
                    s.first_payout_received = true;
                }
                KeyCode::Digit4 => s = completed(),
                KeyCode::Digit5 => {
                    s = completed();
                    s.role = Role::Guest;
                    s.connected = true;
                }
                KeyCode::Digit6 => s.loading = Some(Loading::Terrain),
                KeyCode::Digit7 => s.loading = Some(Loading::Assets),
                KeyCode::Digit8 => s.loading = Some(Loading::HostSnapshot),
                _ => {}
            }
            view.deliver(s);
            println!("E184 manual fixture {:?}", s);
        }
    }
}
fn scripted(
    mut r: ResMut<Review>,
    mut v: ResMut<GuideView>,
    w: Query<Entity, With<PrimaryWindow>>,
    buttons: Query<(Entity, &GuideButton)>,
    mut focus: ResMut<InputFocus>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    r.frames += 1;
    let f = r.frames;
    let Ok(window) = w.single() else { return };
    let mut s = v.guide().state();
    let mut changed = true;
    match f {
        180 => s.loading = None,
        340 => s.has_used_breath = true,
        380 => s.first_payout_received = true,
        420 => s.first_tool_purchased = true,
        460 => {
            s.role = Role::Guest;
            s.connected = true;
            s.reduce_motion = true;
        }
        540 => s.native_hint_active = true,
        580 => {
            s.native_hint_active = false;
            s.loading = Some(Loading::Assets);
        }
        630 => s.loading = Some(Loading::HostSnapshot),
        680 => s.loading = None,
        720 => s.mascot_enabled = false,
        _ => changed = false,
    }
    if changed {
        v.deliver(s);
        println!(
            "E184 DELIVER frame={f} fixture={s:?} presentation={:?}",
            v.guide().presentation()
        );
        if f == 680 {
            r.last_loading_cleared = !matches!(v.guide().presentation(), Presentation::Loading(_));
        }
    }
    let mut send = |key_code: KeyCode, logical_key: Key, state: ButtonState| {
        keys.write(KeyboardInput {
            key_code,
            logical_key,
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    for (at, choice) in [
        (260, Choice::Skip),
        (300, Choice::Repeat),
        (500, Choice::AcknowledgeCoop),
    ] {
        if f == at {
            if let Some((entity, _)) = buttons.iter().find(|(_, b)| b.0 == choice) {
                focus.set(entity, FocusCause::Navigated);
                println!("E184 NATIVE ACTIVATE frame={f} choice={choice:?}");
                send(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
            } else {
                r.errors += 1;
                eprintln!("E184 route unavailable {choice:?}");
            }
        } else if f == at + 1 {
            send(KeyCode::Enter, Key::Enter, ButtonState::Released);
        }
    }
    if f == 220 {
        send(
            KeyCode::KeyW,
            Key::Character("w".into()),
            ButtonState::Pressed,
        );
    }
    if f == 221 {
        send(
            KeyCode::KeyW,
            Key::Character("w".into()),
            ButtonState::Released,
        );
    }
}
#[allow(clippy::too_many_arguments)]
fn review_frames(
    mut r: ResMut<Review>,
    v: Res<GuideView>,
    l: Res<Landscape>,
    w: Query<&Window, With<PrimaryWindow>>,
    shell: Query<(&ComputedNode, &UiGlobalTransform), With<GuideShell>>,
    text: Query<(
        &GuideText,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: Query<(&GuideButton, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    mood: Query<&HeaterPose>,
    server: Res<AssetServer>,
    a: Option<Res<GuideAssets>>,
    mut c: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(win) = w.single() else { return };
    let frame = r.frames;
    let now = v.guide().presentation();
    // Immediately observe the native UI on the same host-delivery frame, not
    // only the later settled screenshot.  A view may not keep a loading card
    // around for a fade/timer after the authoritative loading state clears.
    if frame == 680 {
        let clear = now == Presentation::Complete
            && controls.iter().count() == 1
            && text
                .iter()
                .all(|(t, _, _, _)| !t.0.contains("LOADING TIP") && !t.0.contains("LADEHINWEIS"));
        r.last_loading_cleared &= clear;
        println!("E184 LOAD CLEARED native same_frame={clear}");
    }
    if frame > 40 && frame < 160 {
        for p in &mood {
            r.animation_frames.insert(p.frame);
        }
    }
    let stage = match frame {
        150 => Some((
            "00-loading-terrain",
            Presentation::Loading(Loading::Terrain),
        )),
        200 => Some(("01-new-player", Presentation::Hint(Step::Breath))),
        240 => Some(("02-movement", Presentation::Hint(Step::Breath))),
        280 => Some(("03-skipped", Presentation::Resume)),
        320 => Some(("04-repeated", Presentation::Hint(Step::Breath))),
        360 => Some(("05-payout", Presentation::Hint(Step::Payout))),
        400 => Some(("06-purchase", Presentation::Hint(Step::Purchase))),
        440 => Some(("07-purchased", Presentation::Complete)),
        480 => Some(("08-late-guest", Presentation::Hint(Step::CoopGuest))),
        520 => Some(("09-guest-ack", Presentation::Complete)),
        560 => Some(("10-native-hint-hidden", Presentation::Hidden)),
        610 => Some(("11-loading-assets", Presentation::Loading(Loading::Assets))),
        660 => Some((
            "12-loading-host",
            Presentation::Loading(Loading::HostSnapshot),
        )),
        700 => Some(("13-loading-ended", Presentation::Complete)),
        735 => Some(("14-mascot-disabled", Presentation::Complete)),
        _ => None,
    };
    if let Some((name, expected)) = stage {
        let mut errors = geometry_errors(&shell, &text, &controls, &children, win, expected);
        let loaded = a.as_ref().is_some_and(|a| {
            a.handles()
                .iter()
                .all(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
                && [&a.body, &a.bold, &a.mono]
                    .iter()
                    .all(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
        });
        if !loaded {
            errors.push("fonts/art not loaded".into());
        }
        if l.ready != l.expected || l.ready == 0 {
            errors.push(format!("E168 assets ready {}/{}", l.ready, l.expected));
        }
        if now != expected {
            errors.push(format!("wrong presentation {now:?}"));
        }
        if name == "02-movement" && l.moves != 1 {
            errors.push("native movement not received while guide visible".into());
        }
        if !v.guide().state().mascot_enabled && mood.iter().count() != 0 {
            errors.push("disabled companion still rendered".into());
        }
        if v.guide().state().reduce_motion && mood.iter().any(|m| m.frame != 0) {
            errors.push("reduced motion not static".into());
        }
        if name == "13-loading-ended" && !r.last_loading_cleared {
            errors.push("loading not removed immediately on supplied state".into());
        }
        r.errors += errors.len();
        println!(
            "E184 NATIVE stage={name} lang={} physical={}x{} state={} texts={} controls={} nature={}/{} errors={}",
            v.language().code(),
            win.physical_width(),
            win.physical_height(),
            now == expected,
            text.iter().count(),
            controls.iter().count(),
            l.ready,
            l.expected,
            errors.len()
        );
        for err in errors {
            eprintln!("E184 CHECK ERROR {err}");
        }
        let file = r.out.join(format!("{name}.png"));
        c.spawn(Screenshot::primary_window())
            .observe(save_to_disk(file.clone()));
        r.requested.push(file);
        r.stages.push(name.into());
    }
    if frame == 780 {
        if r.requested.iter().any(|p| !p.is_file()) || r.stages.len() != 15 {
            r.errors += 1;
        }
        if r.animation_frames.len() < 4 {
            r.errors += 1;
        }
        println!(
            "E184 NATIVE COMPLETE lang={} screens={} errors={} animated_distinct_frames={} movement={} no_game_writes=true",
            v.language().code(),
            r.stages.len(),
            r.errors,
            r.animation_frames.len(),
            l.moves
        );
        exit.write(if r.errors == 0 {
            AppExit::Success
        } else {
            AppExit::error()
        });
    }
}
