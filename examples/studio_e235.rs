//! E235 native integration proof, not a game registration. Usage: studio_e235 <new proof dir>.
//! The *actual* E169 plugin renders all authored skies. No private sky mesh, material or shader.
#[allow(dead_code)]
#[path = "../src/noise.rs"]
mod noise;
#[path = "support/sky_reference_scene.rs"]
mod reference;
#[allow(dead_code)]
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/starfield.rs"]
mod starfield;
mod palette {
    use bevy::prelude::*;
    pub const SPACE: Color = Color::srgb_u8(0x10, 0x19, 0x2b);
    pub const ACCENT_TEAL: Color = Color::srgb_u8(0x5f, 0xe3, 0xc8);
}
use SkyMood::*;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    light::Skybox,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
};
use reference::{LandscapeRoot, ProofCamera, ProofSun, ReferenceObserver};
use sky::{PaintedSky, SkyMood, SkyPresentation, StudioSkyBackground, StudioSkyPlugin};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    mood: SkyMood,
    orbit: f32,
    mode: Mode,
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Preset,
    Disabled,
    HalfWeather,
    StillA,
    StillB,
}
const fn shot(name: &'static str, mood: SkyMood, orbit: f32, mode: Mode) -> Shot {
    Shot {
        name,
        mood,
        orbit,
        mode,
    }
}
const PLAN: [Shot; 11] = [
    shot("day", ClearIceDay, 0., Mode::Preset),
    shot("dusk", ApricotEvening, 0., Mode::Preset),
    shot("snow", SnowFront, 0., Mode::Preset),
    shot("night", PolarNight, 0., Mode::Preset),
    shot("weather-mid", ClearIceDay, 0., Mode::HalfWeather),
    shot("ascent-25", ClearIceDay, 0.25, Mode::Preset),
    shot("ascent-75", ClearIceDay, 0.75, Mode::Preset),
    shot("orbit", ClearIceDay, 1., Mode::Preset),
    shot("orbit-control", ClearIceDay, 1., Mode::Disabled),
    shot("reduced-a", ApricotEvening, 0., Mode::StillA),
    shot("reduced-b", ApricotEvening, 0., Mode::StillB),
];

#[derive(Resource, Default)]
struct Fixture {
    out: PathBuf,
    target: Option<Handle<Image>>,
    skybox: Option<Handle<Image>>,
    ready: usize,
    index: usize,
    configured: bool,
    waiting: bool,
    hold: usize,
    since: f64,
    log: String,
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
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Supply a new proof directory");
        return AppExit::error();
    };
    if !out.is_absolute() || out.exists() || std::fs::create_dir(&out).is_err() {
        eprintln!(
            "Need an unused absolute directory whose parent exists: {}",
            out.display()
        );
        return AppExit::error();
    }
    let mut app = App::new();
    app.insert_resource(Fixture {
        out,
        log: "shot,ready_glbs,e169_passes,pass_visibility,original_cubemap\n".into(),
        ..default()
    })
    .insert_resource(GlobalAmbientLight {
        brightness: 224.,
        ..default()
    })
    .insert_resource(ClearIceDay.reference().1)
    .add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: std::env::current_dir()
                    .unwrap()
                    .join("assets")
                    .to_string_lossy()
                    .into_owned(),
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
    .add_plugins((
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(8)),
        starfield::StarfieldPlugin,
        StudioSkyPlugin,
    ))
    .add_systems(Startup, reference::setup::<Fixture>)
    .add_systems(Update, (watchdog, capture));
    app.run()
}
fn watchdog(t: Res<Time<Real>>, f: Res<Fixture>, mut exit: MessageWriter<AppExit>) {
    if t.elapsed_secs_f64() > 120. {
        error!(
            "Proof timed out: shot {} / {}, {} GLBs",
            f.index,
            PLAN.len(),
            f.ready
        );
        exit.write(AppExit::error());
    }
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn capture(
    mut cmd: Commands,
    mut f: ResMut<Fixture>,
    t: Res<Time<Real>>,
    mut p: ResMut<SkyPresentation>,
    mut art: ResMut<PaintedSky>,
    mut amb: ResMut<GlobalAmbientLight>,
    mut cameras: Query<
        (&mut Transform, &Skybox),
        (With<ProofCamera>, Without<LandscapeRoot>, Without<ProofSun>),
    >,
    mut ground: Single<
        &mut Transform,
        (With<LandscapeRoot>, Without<ProofCamera>, Without<ProofSun>),
    >,
    mut sun: Single<
        (&mut DirectionalLight, &mut Transform),
        (With<ProofSun>, Without<LandscapeRoot>, Without<ProofCamera>),
    >,
    passes: Query<&Visibility, With<StudioSkyBackground>>,
    mut exit: MessageWriter<AppExit>,
) {
    if f.ready != 17 {
        return;
    }
    let Ok((mut cam, skybox)) = cameras.single_mut() else {
        return;
    };
    let Some(cube) = &skybox.image else { return };
    assert_eq!(
        f.skybox.get_or_insert_with(|| cube.clone()),
        cube,
        "original cubemap was replaced"
    );
    assert_eq!(passes.iter().count(), 1, "expected one E169 background");
    if f.index == PLAN.len() {
        std::fs::write(f.out.join("checks.csv"), &f.log).expect("write proof log");
        exit.write(AppExit::Success);
        return;
    }
    let s = PLAN[f.index];
    if !f.configured {
        let (mut input, mut a) = s.mood.reference();
        input.motion_phase = match s.mode {
            Mode::StillA => 0.12,
            Mode::StillB => 0.83,
            _ => 0.19,
        };
        if s.mode == Mode::HalfWeather {
            let (storm, wet) = SnowFront.reference();
            a = a.lerp(wet, 0.5);
            input.clarity = (input.clarity + storm.clarity) * 0.5;
            input.sun_elevation_deg = (input.sun_elevation_deg + storm.sun_elevation_deg) * 0.5;
            input.sun_azimuth_deg = (input.sun_azimuth_deg + storm.sun_azimuth_deg) * 0.5;
        }
        let radial = input.frame().unwrap();
        let (mut ct, rt) = reference::camera_and_root(radial, 0.);
        // Bounded test samples supplied by the host; no autonomous flight, clock or weather.
        ct.translation += radial.up * (120. * s.orbit);
        *cam = ct;
        **ground = rt;
        a.orbit = s.orbit;
        p.input = input;
        p.enabled = s.mode != Mode::Disabled;
        p.reduced_motion = matches!(s.mode, Mode::StillA | Mode::StillB);
        *art = a;
        // E226 owns the actual lights. Mirror the approved reference rig in this fixture alone.
        let mut rig = s.mood.reference_rig();
        if s.mode == Mode::HalfWeather {
            let wet = SnowFront.reference_rig();
            rig.key_lux = (rig.key_lux + wet.key_lux) * 0.5;
            rig.fill_brightness = (rig.fill_brightness + wet.fill_brightness) * 0.5;
            rig.key_color = Color::from(
                rig.key_color
                    .to_linear()
                    .mix(&wet.key_color.to_linear(), 0.5),
            );
            rig.fill_color = Color::from(
                rig.fill_color
                    .to_linear()
                    .mix(&wet.fill_color.to_linear(), 0.5),
            );
        }
        let direction = if matches!(s.mood, PolarNight) {
            (radial.east * 0.49 + radial.up * 0.4 + radial.north * 0.73).normalize()
        } else {
            input.sun_direction(radial)
        };
        sun.0.color = rig.key_color;
        sun.0.illuminance = rig.key_lux;
        *sun.1 = Transform::from_translation(direction * 12.).looking_to(-direction, radial.up);
        amb.color = rig.fill_color;
        amb.brightness = rig.fill_brightness;
        f.hold = 0;
        f.since = t.elapsed_secs_f64();
        f.configured = true;
        return;
    }
    f.hold += 1;
    if f.hold < 16
        || t.elapsed_secs_f64() - f.since < (if f.index == 0 { 1.6 } else { 0.20 })
        || f.waiting
    {
        return;
    }
    let visible = *passes.single().unwrap();
    assert_eq!(
        visible,
        if s.mode == Mode::Disabled || s.orbit == 1. {
            Visibility::Hidden
        } else {
            Visibility::Visible
        },
        "wrong pass visibility in {}",
        s.name
    );
    let path = f.out.join(format!("{}.png", s.name));
    let target = f.target.clone().expect("offscreen target");
    f.waiting = true;
    cmd.spawn(Screenshot::image(target)).observe(
        move |event: On<ScreenshotCaptured>, mut f: ResMut<Fixture>| {
            assert_eq!(event.image.width(), reference::WIDTH);
            assert_eq!(event.image.height(), reference::HEIGHT);
            let rgba = event.image.data.as_ref().expect("GPU readback");
            assert_eq!(
                rgba.len(),
                (reference::WIDTH * reference::HEIGHT * 4) as usize
            );
            let count = f.ready;
            f.log
                .push_str(&format!("{},{},1,{visible:?},same\n", s.name, count));
            save_to_disk(path.clone())(event);
            f.index += 1;
            f.configured = false;
            f.waiting = false;
        },
    );
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    #[test]
    fn published_fixtures_are_normalized_and_reproducible() {
        for mood in [ClearIceDay, ApricotEvening, SnowFront, PolarNight] {
            let (i, a) = mood.reference();
            let frame = i.frame().unwrap();
            let u = i.sun_direction(frame);
            assert!(u.is_normalized() && u.is_finite());
            assert_eq!(PaintedSky::from_weather(i, a.cloud_cover, 0.).unwrap(), a);
            assert!(mood.reference_rig().key_lux > 0. && mood.reference_rig().fill_brightness > 0.);
        }
    }

    #[test]
    fn host_weather_has_no_clock_and_no_steps_between_samples() {
        let (mut i, d) = ClearIceDay.reference();
        let (_, n) = PolarNight.reference();
        let initial = i;
        let mut last = d;
        for step in 0..=512 {
            let t = step as f32 / 512.;
            i.sun_elevation_deg = 47. - 67. * t;
            let controls = PaintedSky::from_weather(i, 0.05 + 0.86 * t, t).unwrap();
            assert!(controls.night >= last.night && (controls.night - last.night) < 0.013);
            assert!(controls.orbit >= last.orbit && controls.orbit - last.orbit < 0.003);
            assert_eq!(
                controls,
                PaintedSky::from_weather(i, controls.cloud_cover, t).unwrap()
            );
            let blend = d.lerp(n, t);
            blend.validate().unwrap();
            last = controls;
        }
        assert_eq!(last.night, 1.);
        assert_eq!(
            d,
            PaintedSky::from_weather(initial, d.cloud_cover, 0.).unwrap()
        );
    }

    #[test]
    fn invalid_authority_cannot_make_non_finite_render_controls() {
        let (i, base) = ClearIceDay.reference();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.001] {
            for which in 0..3 {
                let mut a = base;
                match which {
                    0 => a.cloud_cover = bad,
                    1 => a.night = bad,
                    _ => a.orbit = bad,
                }
                assert!(a.validate().is_err());
            }
        }
        for up in [Vec3::ZERO, Vec3::splat(f32::NAN), Vec3::splat(f32::MAX)] {
            let bad = sky::SkyInput { radial_up: up, ..i };
            if let Ok(frame) = bad.frame() {
                assert!(
                    frame.up.is_normalized()
                        && frame.east.is_normalized()
                        && frame.north.is_normalized()
                );
                assert!(bad.sun_direction(frame).is_normalized());
            }
        }
        for v in [Vec3::Y, Vec3::splat(f32::NAN)] {
            assert!(sky::SkyInput { east_hint: v, ..i }.frame().is_err());
        }
    }
}
