//! Playable delivery of the approved expedition fieldbook; never registers anything in the production game.
//! Run with no arguments for mouse/keyboard, or --proof <new output directory>
//! for a short GPU capture. No network, rounds, preferences or save writes.
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/forest_planet/control_settings.rs"]
mod control_settings;
#[path = "../src/studio/cozy_menu/mod.rs"]
mod book;
#[path = "support/sky_reference_scene.rs"]
mod reference;
#[allow(dead_code, unused_imports)]
#[path = "../src/studio/sky/mod.rs"]
mod sky;
use bevy::ui::InteractionDisabled;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::RenderTarget,
    input_focus::{InputFocus, tab_navigation::TabNavigationPlugin},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    window::{ExitCondition, WindowPlugin, WindowRef, WindowResolution},
    winit::WinitPlugin,
};
use bevy_lunex::prelude::UiLunexPlugins;
use reference::{LandscapeRoot, ProofCamera, ProofSun, ReferenceObserver};
use sky::{PaintedSky, SkyMood, SkyPresentation, StudioSkyPlugin};
use std::{path::PathBuf, time::Duration};

#[derive(Resource, Default)]
struct Fixture {
    out: Option<PathBuf>,
    target: Option<Handle<Image>>,
    ready: usize,
    step: usize,
    hold: usize,
    waiting: bool,
    log: Vec<String>,
}
impl ReferenceObserver for Fixture {
    fn model_ready(&mut self) {
        self.ready += 1;
    }
    fn set_target(&mut self, target: Handle<Image>) {
        self.target = Some(target);
    }
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let out = match args.as_slice() {
        [] => None,
        [flag, dir] if flag == "--proof" => {
            let p = PathBuf::from(dir);
            if !p.is_absolute() || p.exists() {
                eprintln!("Provide a new absolute proof directory");
                return AppExit::error();
            }
            std::fs::create_dir(&p).expect("create output directory");
            Some(p)
        }
        _ => {
            eprintln!("Usage: studio_cozy_menu [--proof <new absolute directory>]");
            return AppExit::error();
        }
    };
    let proof = out.is_some();
    let catalog: toml::Value =
        toml::from_str(include_str!("../assets/balancing.toml")).expect("committed game tuning");
    let tools = &catalog["werkzeuge"];
    let catalog = [
        (
            "feuerstock",
            "Feuerstock",
            "Zwei raue Kanten. Ein Funke reicht, wenn das Eis noch dünn ist.",
        ),
        (
            "feuerzeug",
            "Feuerzeug",
            "Die kleine Flamme hält. Auch wenn der Wind um die Station zieht.",
        ),
        (
            "sturmfeuerzeug",
            "Sturmfeuerzeug",
            "Im Windschutz brennt die Flamme dort, wo sie gebraucht wird.",
        ),
    ]
    .into_iter()
    .map(|(id, name, caption)| {
        let v = &tools[id]["preis"];
        let price = v
            .as_float()
            .or_else(|| v.as_integer().map(|n| n as f64))
            .expect("live catalog price");
        // No session started => no host ledger. Never claim affordability or simulate a debit.
        book::CatalogItem {
            id: id.into(),
            name: name.into(),
            caption: caption.into(),
            illustration: format!("studio/cozy/icons/equipment/raster/{id}-96.png"),
            price_label: format!("Preis  ·  {:.2}", price).replace('.', ","),
            action_label:book::CatalogActionLabel::PurchaseRequest,
            available: false,
            live:None,
            availability_label: "Nur Ansicht · kein Rundenguthaben verbunden".into(),
        }
    })
    .collect();

    let mut app = App::new();
    let plugins = DefaultPlugins
        .set(AssetPlugin {
            file_path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .to_string_lossy()
                .into(),
            ..default()
        })
        .set(WindowPlugin {
            primary_window: (!proof).then(|| Window {
                title: "Eisplanet · Glütchens Feldbuch".into(),
                resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.),
                ..default()
            }),
            exit_condition: if proof {
                ExitCondition::DontExit
            } else {
                ExitCondition::OnPrimaryClosed
            },
            ..default()
        })
        .disable::<bevy::audio::AudioPlugin>();
    if proof {
        app.add_plugins(plugins.disable::<WinitPlugin>())
            .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(12)));
    } else {
        app.add_plugins(plugins);
    }
    app.insert_resource(book::BookViewport(proof.then_some(Vec2::new(1280., 720.))))
        .insert_resource(book::BookData {
            catalog,
            port_suggestion: "0".into(),
            check_join: Some(demo_invite_syntax),
        })
        .add_plugins((
            UiLunexPlugins,
            TabNavigationPlugin,
            StudioSkyPlugin,
            book::FieldbookPlugin,
        ))
        .insert_resource(SkyMood::ClearIceDay.reference().1)
        .insert_resource(Fixture { out, ..default() })
        .insert_resource(GlobalAmbientLight {
            brightness: 224.,
            ..default()
        })
        .add_systems(Startup, reference::setup::<Fixture>)
        .add_systems(PostStartup, configure_scene)
        .add_systems(Update, (preview_intents, lighting, proof_flow));
    app.run()
}
// A strictly local adapter for demonstrating command handoff. No actual session or settings are changed.
fn demo_invite_syntax(address: &str, _: &str) -> bool {
    // Restrict demo to a local address; the real adapter delegates to the existing transport validator.
    matches!(address, "localhost" | "127.0.0.1") || address.parse::<std::net::SocketAddr>().is_ok()
}
fn preview_intents(mut r: MessageReader<book::FieldIntent>, mut s: ResMut<book::FieldState>) {
    use book::{FieldIntent as I, Page};
    for i in r.read() {
        match i {
            I::StartSolo => s.present(Page::Camp, "Solo-Vorschau · keine Spielrunde gestartet"),
            I::Host { .. } => s.present(Page::Camp, "Host-Vorschau · keine Verbindung geöffnet"),
            I::Join { .. } => s.present(Page::Camp, "Einladung formal gültig · lokale Vorschau"),
            I::Resume => s.present(Page::Camp, "Lichtung an der Basis"),
            I::Purchase { .. } => s.notice = "Anfrage übergeben; hier erfolgt kein Kauf.".into(),
            I::ReducedMotion(_) => {}
        }
    }
}
fn configure_scene(
    mut commands: Commands,
    fixture: Res<Fixture>,
    mut cam: Single<(Entity, &mut Transform), With<ProofCamera>>,
    mut land: Single<&mut Transform, (With<LandscapeRoot>, Without<ProofCamera>)>,
    server: Res<AssetServer>,
) {
    let frame = SkyMood::ClearIceDay.reference().0.frame().unwrap();
    let (_, tile) = reference::camera_and_root(frame, 0.);
    **land = tile;
    // Frame the scout and spring clearing on the right, with a near bank to the left.
    *cam.1 = Transform::from_translation(tile.transform_point(Vec3::new(1.9, 2.85, 8.0)))
        .looking_at(tile.transform_point(Vec3::new(-1.9, 2.3, -1.7)), frame.up);
    let mut grade = bevy::render::view::ColorGrading::default();
    grade.global.post_saturation = 1.20;
    grade.midtones.contrast = 1.12;
    grade.shadows.contrast = 1.04;
    commands
        .entity(cam.0)
        .insert((IsDefaultUiCamera, book::FieldbookCamera, grade));
    if fixture.out.is_none() {
        commands
            .entity(cam.0)
            .insert(RenderTarget::Window(WindowRef::Primary));
    }
    let root = commands
        .spawn((Name::new("Feldbuch · Lichtung"), tile, Visibility::Visible))
        .id();
    for (name, x, z, size, yaw) in [
        ("birch_b", 5.5, -5.3, 1.35, -0.5),
        ("birch_a", 6.3, -8.4, 1.1, 2.2),
        ("pine_b", 10.3, -13.1, 1.8, 0.2),
        ("bush_flowering", 3.9, 3.8, 1.7, -0.4),
        ("grass_a", 3.05, 3.4, 1.35, 1.2),
        ("plant_flowering", 2.5, 3.5, 1.5, -1.1),
        ("bush_a", 6., 0.8, 1.45, -1.4),
        ("plant_flowering", 1.3, 2.6, 1.2, 0.9),
        ("moss_patch_a", 2.3, 1.2, 1.0, 0.4),
        ("plant_flowering", -2.3, 1.5, 1.5, 1.3),
        ("birch_a", -5., -6., 1.4, -1.3),
        ("grass_a", -2.9, 1.3, 1.3, 2.1),
    ] {
        let floor = (160f32.powi(2) - x * x - z * z).sqrt() - 160. + 0.16;
        commands
            .spawn((
                ChildOf(root),
                bevy::world_serialization::WorldAssetRoot(
                    server.load(
                        bevy::gltf::GltfAssetLabel::Scene(0)
                            .from_asset(format!("nature/models/{name}.glb")),
                    ),
                ),
                Transform::from_xyz(x, floor, z)
                    .with_scale(Vec3::splat(size))
                    .with_rotation(Quat::from_rotation_y(yaw)),
            ))
            .observe(
                |_: On<bevy::world_serialization::WorldInstanceReady>, mut s: ResMut<Fixture>| {
                    s.ready += 1
                },
            );
    }
}
fn lighting(
    state: Res<book::FieldState>,
    mut p: ResMut<SkyPresentation>,
    mut paint: ResMut<PaintedSky>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<ProofSun>>,
) {
    if !state.is_changed() {
        return;
    }
    let mood = if state.dusk {
        SkyMood::ApricotEvening
    } else {
        SkyMood::ClearIceDay
    };
    let (mut input, art) = mood.reference();
    input.motion_phase = 0.19;
    let f = input.frame().unwrap();
    let dir = input.sun_direction(f);
    let rig = mood.reference_rig();
    p.enabled = true;
    p.input = input;
    p.reduced_motion = state.quiet;
    *paint = art;
    sun.0.color = rig.key_color;
    sun.0.illuminance = rig.key_lux;
    *sun.1 = Transform::from_translation(dir * 12.).looking_to(-dir, f.up);
    ambient.color = rig.fill_color;
    ambient.brightness = rig.fill_brightness;
}
#[allow(clippy::too_many_arguments)]
fn proof_flow(
    mut cmd: Commands,
    mut s: ResMut<Fixture>,
    t: Res<Time<Real>>,
    state: Res<book::FieldState>,
    focus: Res<InputFocus>,
    btn: Query<(Entity, &book::Action, Has<InteractionDisabled>)>,
    mut field: Query<(Entity, &mut bevy::text::EditableText), With<book::Code>>,
    art: Option<Res<book::Art>>,
    server: Res<AssetServer>,
    images: Query<&ImageNode>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(out) = s.out.clone() else { return };
    if t.elapsed_secs() > 95. {
        error!("Proof timed out: {} loaded, step {}", s.ready, s.step);
        exit.write(AppExit::error());
        return;
    }
    let Some(art) = art else { return };
    if s.ready != 29
        || !art.loaded(&server)
        || s.waiting
        || images.iter().any(|img| {
            img.image != Handle::<Image>::default()
                && !server.is_loaded_with_dependencies(img.image.id())
        })
    {
        return;
    }
    s.hold += 1;
    if s.hold < (if s.step == 0 { 48 } else { 14 }) || (s.step == 0 && t.elapsed_secs() < 2.3) {
        return;
    }
    use book::{Action as A, Page};
    let click = |cmd: &mut Commands, key: A| {
        let (e, _, off) = btn
            .iter()
            .find(|(_, a, _)| **a == key)
            .expect("native route");
        assert!(!off);
        cmd.trigger(bevy::ui_widgets::Activate { entity: e });
    };
    let frame = match s.step {
        0 => {
            assert_eq!(state.page, Page::Home);
            "01-feldbuch"
        }
        1 => {
            click(&mut cmd, A::Invite);
            ""
        }
        2 => {
            let (_, mut input) = field.single_mut().unwrap();
            input.queue_edit(bevy::text::TextEdit::Insert("ABCD".into()));
            ""
        }
        3 => {
            let (e, input) = field.single_mut().unwrap();
            assert_eq!(input.value().to_string(), "ABCD");
            assert_eq!(focus.get(), Some(e));
            assert!(btn.iter().any(|(_, a, off)| *a == A::Join && off));
            "02-einladung"
        }
        4 => {
            click(&mut cmd, A::Back);
            ""
        }
        5 => {
            click(&mut cmd, A::Settings);
            ""
        }
        6 => {
            click(&mut cmd, A::Dusk);
            ""
        }
        7 => {
            assert!(state.dusk);
            assert_eq!(state.page, Page::Settings);
            "03-einstellungen"
        }
        8 => {
            click(&mut cmd, A::Back);
            ""
        }
        9 => {
            click(&mut cmd, A::Host);
            ""
        }
        10 => {
            assert_eq!(state.page, Page::Host);
            "04-funkstation"
        }
        11 => {
            click(&mut cmd, A::StartHost);
            ""
        }
        12 => {
            assert_eq!(state.page, Page::Camp);
            click(&mut cmd, A::Radio);
            ""
        }
        13 => {
            assert_eq!(state.page, Page::Pause);
            "05-pause"
        }
        14 => {
            click(&mut cmd, A::Notes);
            ""
        }
        15 => {
            assert_eq!(state.page, Page::Journal);
            "06-feldnotizen"
        }
        16 => {
            click(&mut cmd, A::Back);
            ""
        }
        17 => {
            click(&mut cmd, A::Shelf);
            ""
        }
        18 => {
            assert_eq!(state.page, Page::Shop);
            click(&mut cmd, A::Browse);
            ""
        }
        19 => {
            assert!(btn.iter().any(|(_, a, off)| *a == A::Order && off));
            "07-werkbank"
        }
        20 => {
            click(&mut cmd, A::Back);
            ""
        }
        21 => {
            assert_eq!(state.page, Page::Pause);
            click(&mut cmd, A::Resume);
            ""
        }
        22 => {
            assert_eq!(state.page, Page::Camp);
            "08-lichtung"
        }
        _ => {
            std::fs::write(out.join("framebuffer.tsv"), s.log.join("\n") + "\n").unwrap();
            exit.write(AppExit::Success);
            return;
        }
    };
    s.hold = 0;
    if frame.is_empty() {
        s.step += 1;
        return;
    }
    let path = out.join(format!("{frame}.png"));
    let target = s.target.clone().unwrap();
    s.waiting = true;
    cmd.spawn(Screenshot::image(target)).observe(
        move |ev: On<ScreenshotCaptured>, mut s: ResMut<Fixture>| {
            assert_eq!((ev.image.width(), ev.image.height()), (1280, 720));
            assert_eq!(ev.image.data.as_ref().unwrap().len(), 1280 * 720 * 4);
            let data = ev.image.data.as_ref().unwrap();
            let paper = &data[(150 * 1280 + 100) * 4..][..3];
            let sky = &data[(85 * 1280 + 930) * 4..][..3];
            if !paper.iter().any(|c| *c > 140) || !sky.iter().any(|c| *c > 100) {
                s.waiting = false;
                s.hold = 0;
                return;
            }
            let ready = s.ready;
            s.log.push(format!(
                "{frame}\t1280x720\tGLB instances={ready}\tGPU readback"
            ));
            save_to_disk(path.clone())(ev);
            s.step += 1;
            s.waiting = false;
        },
    );
}
