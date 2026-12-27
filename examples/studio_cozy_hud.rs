//! Native Bevy/Lunex vertical slice. Digits 1–3 select recorded/illustrative
//! display fixtures; 0 simulates a modal suppressing all HUD. No gameplay writes.
#[path = "../src/studio/cozy_hud/mod.rs"]
mod hud;
#[path = "support/sky_reference_scene.rs"]
mod reference;
#[allow(dead_code, unused_imports)]
#[path = "../src/studio/sky/mod.rs"]
mod sky;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::RenderTarget,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    window::{ExitCondition, PrimaryWindow, WindowPlugin, WindowRef, WindowResolution},
    winit::WinitPlugin,
};
use bevy_lunex::prelude::UiLunexPlugins;
use hud::*;
use reference::{LandscapeRoot, ProofCamera, ProofSun, ReferenceObserver};
use sky::{PaintedSky, SkyMood, SkyPresentation, StudioSkyPlugin};
use std::{path::PathBuf, time::Duration};

#[derive(Resource, Default)]
struct Fixture {
    out: Option<PathBuf>,
    target: Option<Handle<Image>>,
    ready: usize,
    step: usize,
    frames: u32,
    waiting: bool,
    checks: Vec<String>,
    icons: Vec<Handle<Image>>,
}
impl ReferenceObserver for Fixture {
    fn model_ready(&mut self) {
        self.ready += 1;
    }
    fn set_target(&mut self, h: Handle<Image>) {
        self.target = Some(h);
    }
}
const NAMES: [&str; 4] = [
    "00-world-only",
    "01-unterwegs",
    "02-bodenprobe",
    "03-fahrzeug",
];
const ICONS: [&str; 4] = [
    "studio/cozy/icons/equipment/raster/atem-48.png",
    "studio/cozy/icons/equipment/raster/feuerzeug-48.png",
    "studio/cozy/icons/equipment/raster/g_klasse-48.png",
    "studio/cozy/icons/status/raster/ice-crystal-48.png",
];
/// These small display samples are not a second economy, unlock or scan system.
/// The two early currency values are formatted receipts from E111; other values
/// explicitly demonstrate screen states rather than claim a natural playthrough.
fn display(index: usize) -> HudSnapshot {
    if index == 0 {
        return HudSnapshot::default();
    }
    let mut v = HudSnapshot {
        active: true,
        wallet: Some(["0,00", "0,30", "2,40", "24,16"][index].into()),
        radio: Some(
            if index == 1 {
                "Solo unterwegs"
            } else {
                "Zu zweit"
            }
            .into(),
        ),
        reticle: index != 3,
        ..default()
    };
    match index {
        1 => {
            v.next_goal = Some("Ziel: Feuerstein und Stahl".into());
            v.device = Some(DeviceView {
                category: "WERKZEUG".into(),
                name: "Atem".into(),
                icon: ICONS[0].into(),
                meter: Some(MeterView {
                    label: "Feld · 16 % frei".into(),
                    fraction: 0.16,
                }),
            })
        }
        2 => {
            v.device = Some(DeviceView {
                category: "WERKZEUG".into(),
                name: "Feuerzeug".into(),
                icon: ICONS[1].into(),
                meter: Some(MeterView {
                    label: "Feld · 63 % frei".into(),
                    fraction: 0.63,
                }),
            });
            v.scan = Some(ScanView {
                title: "BODENPROBE  /  042".into(),
                material: "Kristalleis".into(),
                detail: "Resttiefe · 1,70 m".into(),
                icon: Some(ICONS[3].into()),
            })
        }
        3 => {
            v.device = Some(DeviceView {
                category: "FAHRZEUG  /  BODEN".into(),
                name: "G-Klasse".into(),
                icon: ICONS[2].into(),
                meter: Some(MeterView {
                    label: "Tank · 18 %".into(),
                    fraction: 0.18,
                }),
            });
            v.notice = Some(NoticeView {
                id: 37,
                text: "Feld 42 ist wieder eisfrei.".into(),
            });
        }
        _ => {}
    }
    v
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let out = match args.as_slice() {
        [] => None,
        [flag, dir] if flag == "--proof" => {
            let p = PathBuf::from(dir);
            if !p.is_absolute() || p.exists() {
                eprintln!("Provide a new absolute output directory");
                return AppExit::error();
            }
            std::fs::create_dir(&p).expect("create output");
            Some(p)
        }
        _ => {
            eprintln!("studio_cozy_hud [--proof NEW_ABSOLUTE_DIR]");
            return AppExit::error();
        }
    };
    let proof = out.is_some();
    let root = std::env::var_os("EISPLANET_COZY_HUD_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let mut app = App::new();
    let plugins = DefaultPlugins
        .set(AssetPlugin {
            file_path: root.to_string_lossy().into(),
            ..default()
        })
        .set(WindowPlugin {
            primary_window: (!proof).then(|| Window {
                title: "Feldtasche | HUD-Studio · 1/2/3 Situationen · 0 Aus".into(),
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
    app.add_plugins((UiLunexPlugins, StudioSkyPlugin, FieldHudPlugin))
        .insert_resource(SkyMood::ClearIceDay.reference().1)
        .insert_resource(Fixture { out, ..default() })
        .insert_resource(display(if proof { 0 } else { 1 }))
        .insert_resource(GlobalAmbientLight {
            brightness: 224.,
            ..default()
        })
        .add_systems(Startup, reference::setup::<Fixture>)
        .add_systems(PostStartup, configure)
        .add_systems(Update, (control, proof_frames));
    app.run()
}
#[allow(clippy::too_many_arguments)]
fn configure(
    mut c: Commands,
    mut f: ResMut<Fixture>,
    server: Res<AssetServer>,
    mut cam: Single<(Entity, &mut Transform), With<ProofCamera>>,
    mut land: Single<&mut Transform, (With<LandscapeRoot>, Without<ProofCamera>)>,
    mut sun: Single<
        (&mut DirectionalLight, &mut Transform),
        (With<ProofSun>, Without<ProofCamera>, Without<LandscapeRoot>),
    >,
    mut p: ResMut<SkyPresentation>,
    mut art: ResMut<PaintedSky>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    let mood = SkyMood::ClearIceDay;
    let (mut input, paint) = mood.reference();
    input.motion_phase = 0.19;
    let frame = input.frame().unwrap();
    let (_, tile) = reference::camera_and_root(frame, 0.);
    **land = tile;
    *cam.1 = Transform::from_translation(tile.transform_point(Vec3::new(1.0, 2.1, 7.7)))
        .looking_at(tile.transform_point(Vec3::new(-1.0, 1.2, -2.8)), frame.up);
    let rig = mood.reference_rig();
    let dir = input.sun_direction(frame);
    p.enabled = true;
    p.input = input;
    p.reduced_motion = true;
    *art = paint;
    ambient.color = rig.fill_color;
    ambient.brightness = rig.fill_brightness;
    sun.0.color = rig.key_color;
    sun.0.illuminance = rig.key_lux;
    *sun.1 = Transform::from_translation(dir * 12.).looking_to(-dir, frame.up);
    c.entity(cam.0).insert(IsDefaultUiCamera);
    if f.out.is_none() {
        c.entity(cam.0)
            .insert(RenderTarget::Window(WindowRef::Primary));
    }
    f.icons = ICONS.iter().map(|&name| server.load(name)).collect();
}
fn control(
    keys: Res<ButtonInput<KeyCode>>,
    f: Res<Fixture>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut view: ResMut<HudViewport>,
    mut snap: ResMut<HudSnapshot>,
) {
    if let Ok(w) = window.single() {
        view.set_if_neq(HudViewport(Vec2::new(w.width(), w.height())));
    }
    if f.out.is_some() {
        return;
    }
    for (i, key) in [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key) {
            snap.set_if_neq(display(i));
        }
    }
}
fn proof_frames(
    mut c: Commands,
    mut f: ResMut<Fixture>,
    t: Res<Time<Real>>,
    s: Res<AssetServer>,
    art: Option<Res<HudArt>>,
    mut snap: ResMut<HudSnapshot>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(out) = f.out.clone() else { return };
    if t.elapsed_secs() > 110. {
        error!(
            "HUD proof timed out at stage {} (GLBs {}). No receipt.",
            f.step, f.ready
        );
        exit.write(AppExit::error());
        return;
    }
    if f.step == NAMES.len() {
        std::fs::write(out.join("readback.tsv"), f.checks.join("\n") + "\n").unwrap();
        exit.write(AppExit::Success);
        return;
    }
    if f.waiting
        || f.ready != 17
        || !art.is_some_and(|a| a.loaded(&s))
        || !f
            .icons
            .iter()
            .all(|h| s.is_loaded_with_dependencies(h.id()))
    {
        return;
    }
    f.frames += 1;
    if f.frames == 1 {
        snap.set_if_neq(display(f.step));
    }
    if f.frames < 12 || (f.step == 0 && t.elapsed_secs() < 2.4) {
        return;
    }
    let name = NAMES[f.step];
    let target = f.target.clone().unwrap();
    f.waiting = true;
    c.spawn(Screenshot::image(target)).observe(
        move |ev: On<ScreenshotCaptured>, mut f: ResMut<Fixture>| {
            let im = &ev.image;
            assert_eq!((im.width(), im.height()), (1280, 720));
            let data = im.data.as_deref().expect("mapped native frame");
            assert_eq!(data.len(), 1280 * 720 * 4);
            let sample = |x: usize, y: usize| &data[(y * 1280 + x) * 4..][..3];
            let sky = sample(1000, 90);
            let purse = sample(187, 39);
            if !sky.iter().any(|&v| v > 100)
                || (f.step > 0 && !(purse[0] > 170 && purse[1] > 148 && purse[2] > 85))
            {
                f.waiting = false;
                f.frames = 0;
                return;
            }
            let glbs = f.ready;
            f.checks.push(format!(
                "{name}\t1280x720\t{glbs} GLB instances\t4 shared catalog icons loaded\t{:?}\t{:?}",
                sky, purse
            ));
            save_to_disk(out.join(format!("{name}.png")))(ev);
            f.step += 1;
            f.frames = 0;
            f.waiting = false;
        },
    );
}
