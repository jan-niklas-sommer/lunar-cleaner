//! E189 native common Studio entry. Run from repository root:
//! cargo run --example studio [--lang de|en] [--wide] [--audit <new absolute path>]
//! Audit drives the same interactive key/button adapters, not a separate renderer.
#[path = "../src/studio/mod.rs"]
mod studio;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    camera::visibility::ViewVisibility,
    ecs::system::SystemParam,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    ui::InteractionDisabled,
    ui_widgets::Activate,
    window::{PresentMode, PrimaryWindow, WindowResolution},
};
use bevy_lunex::prelude::*;
use std::path::PathBuf;
use studio::{
    StudioInputs,
    bindings::{
        model::{Alternative, Device, Slot},
        view::Action as BindingAction,
    },
    demo::{
        DemoAmbienceStatus, DemoBuild, DemoCamera, DemoPanel, DemoPaths, DemoScene, DemoState,
        DemoWorldFeed, StudioDemoPlugin,
        display_photo::DisplayPhotoState,
        interface::{InterfaceAvailability, InterfaceFixtures, InterfaceWitness},
        report_ui::DemoReportAudit,
    },
    display::Screen,
    heat_fx::HeatFxStats,
    locale::Language,
    metrics::MetricsSnapshot,
    report::{
        self, MetricGroup,
        ui::{ReportAction, ReportActionTag, ReportPanel},
    },
    visor::VisorFrame,
    weather_fx::WeatherFxStats,
};

#[derive(Clone, Debug)]
enum Act {
    None,
    Key(KeyCode),
    Hold(KeyCode, f64),
    Binding(BindingAction),
    Report(ReportAction),
    SeedReport,
    AttemptPrivateImage,
}
#[derive(Clone)]
struct Step {
    name: &'static str,
    action: Act,
    scene: DemoScene,
    panel: DemoPanel,
    capture: bool,
    hold: f64,
}
fn step(name: &'static str, action: Act, scene: DemoScene, panel: DemoPanel) -> Step {
    Step {
        name,
        action,
        scene,
        panel,
        capture: true,
        hold: 0.65,
    }
}
fn pre(name: &'static str, action: Act, scene: DemoScene, panel: DemoPanel) -> Step {
    Step {
        name,
        action,
        scene,
        panel,
        capture: false,
        hold: 0.18,
    }
}
fn plan() -> Vec<Step> {
    use DemoPanel as P;
    use DemoScene as S;
    use KeyCode as K;
    let k = Act::Key;
    vec![
        step("01-ice", k(K::F3), S::Ice, P::None),
        step("01a-storm", k(K::KeyW), S::Ice, P::None),
        step("01b-thunder", k(K::KeyJ), S::Ice, P::None),
        pre("quiet-weather", k(K::KeyW), S::Ice, P::None),
        step("01c-aurora", k(K::KeyN), S::Ice, P::None),
        pre("day-restore", k(K::KeyN), S::Ice, P::None),
        pre("visor-heater-off", k(K::KeyH), S::Ice, P::None),
        pre("visor-metrics-off", k(K::F3), S::Ice, P::None),
        Step {
            hold: 0.91,
            ..step("01d-visor-breath", k(K::KeyU), S::Ice, P::None)
        },
        pre("visor-heater-on", k(K::KeyH), S::Ice, P::None),
        pre("visor-metrics-on", k(K::F3), S::Ice, P::None),
        step("02-forest", k(K::Digit2), S::Forest, P::None),
        pre("audio-warning", k(K::KeyK), S::Forest, P::None),
        step("03-hangar", k(K::Digit3), S::Hangar, P::None),
        step("04-guide", k(K::F4), S::Hangar, P::Guide),
        step("04a-guide-result", k(K::KeyG), S::Hangar, P::Guide),
        pre("guide-close", k(K::Escape), S::Hangar, P::None),
        step("05-bindings", k(K::F5), S::Hangar, P::Bindings),
        pre(
            "binding-map-capture",
            Act::Binding(BindingAction::Capture(Slot::new(
                "map",
                Device::KeyboardMouse,
                Alternative::Primary,
            ))),
            S::Hangar,
            P::Bindings,
        ),
        step("05a-bindings-conflict", k(K::KeyB), S::Hangar, P::Bindings),
        pre(
            "binding-swap",
            Act::Binding(BindingAction::Swap),
            S::Hangar,
            P::Bindings,
        ),
        pre(
            "binding-proposal",
            Act::Binding(BindingAction::Confirm),
            S::Hangar,
            P::Bindings,
        ),
        pre("binding-back", k(K::Escape), S::Hangar, P::Bindings),
        pre(
            "binding-discard",
            Act::Binding(BindingAction::Discard),
            S::Hangar,
            P::None,
        ),
        step("06-badges", k(K::F6), S::Hangar, P::Badges),
        step("06a-badges-locked", k(K::KeyG), S::Hangar, P::Badges),
        pre("badges-close", k(K::Escape), S::Hangar, P::None),
        step("07-settings", k(K::F1), S::Hangar, P::Settings),
        pre("display-profile", k(K::KeyC), S::Hangar, P::Settings),
        pre("display-motion", k(K::KeyM), S::Hangar, P::Settings),
        pre("display-flash", k(K::KeyB), S::Hangar, P::Settings),
        step("07a-settings-preview", k(K::KeyV), S::Hangar, P::Settings),
        step("07b-settings-reverted", k(K::KeyR), S::Hangar, P::Settings),
        pre("display-close", k(K::Escape), S::Hangar, P::None),
        pre("photo-enter", k(K::F2), S::Hangar, P::Photo),
        pre("photo-move", Act::Hold(K::KeyW, 0.38), S::Hangar, P::Photo),
        pre("photo-fov", k(K::BracketLeft), S::Hangar, P::Photo),
        pre("photo-grid", k(K::KeyG), S::Hangar, P::Photo),
        pre("photo-local-save", k(K::F12), S::Hangar, P::Photo),
        step("08-photo", Act::None, S::Hangar, P::Photo),
        step("09-photo-restored", k(K::Escape), S::Hangar, P::None),
        step("10-report", k(K::F7), S::Hangar, P::Report),
        pre(
            "report-edit",
            Act::Report(ReportAction::Edit),
            S::Hangar,
            P::Report,
        ),
        pre("report-seed", Act::SeedReport, S::Hangar, P::Report),
        pre(
            "report-finish-edit",
            Act::Report(ReportAction::FinishEdit),
            S::Hangar,
            P::Report,
        ),
        pre(
            "report-metric-frame",
            Act::Report(ReportAction::Toggle(MetricGroup::Frame)),
            S::Hangar,
            P::Report,
        ),
        pre(
            "report-metric-gpu",
            Act::Report(ReportAction::Toggle(MetricGroup::Gpu)),
            S::Hangar,
            P::Report,
        ),
        pre(
            "report-private-image-negative",
            Act::AttemptPrivateImage,
            S::Hangar,
            P::Report,
        ),
        step(
            "11-report-privacy",
            Act::Report(ReportAction::Review),
            S::Hangar,
            P::Report,
        ),
        pre(
            "report-discard",
            Act::Report(ReportAction::Discard),
            S::Hangar,
            P::None,
        ),
        pre("return-ice", k(K::Digit1), S::Ice, P::None),
        step("12-weather-missing", k(K::F8), S::Ice, P::None),
        pre("restore-weather", k(K::F8), S::Ice, P::None),
        step("13-contacts-missing", k(K::F9), S::Ice, P::None),
        pre("restore-contacts", k(K::F9), S::Ice, P::None),
        step("14-audio-missing", k(K::F10), S::Ice, P::None),
        pre("restore-audio", k(K::F10), S::Ice, P::None),
        step("15-texts-missing", k(K::F11), S::Ice, P::None),
        pre("restore-texts", k(K::F11), S::Ice, P::None),
        step("16-build-missing", k(K::F12), S::Ice, P::None),
        pre("restore-build", k(K::F12), S::Ice, P::None),
        step("17-camera-missing", k(K::KeyC), S::Ice, P::None),
        step("18-restored", k(K::KeyC), S::Ice, P::None),
    ]
}
struct Pending {
    path: PathBuf,
    row: String,
}
#[derive(Resource)]
struct Audit {
    out: PathBuf,
    steps: Vec<Step>,
    index: usize,
    issued: Option<f64>,
    ready_since: Option<f64>,
    held: Option<(KeyCode, f64)>,
    pending: Option<Pending>,
    captured: bool,
    rows: Vec<String>,
    lang: Language,
    native_size: (u32, u32),
    retries: u32,
}
impl Audit {
    fn new(out: PathBuf, lang: Language, size: (u32, u32)) -> Self {
        Self {
            out,
            steps: plan(),
            index: 0,
            issued: None,
            ready_since: None,
            held: None,
            pending: None,
            captured: false,
            rows: vec![],
            lang,
            native_size: size,
            retries: 0,
        }
    }
    fn next(&mut self) {
        self.index += 1;
        self.issued = None;
        self.ready_since = None;
        self.pending = None;
        self.captured = false;
    }
}
fn main() -> AppExit {
    let mut args = std::env::args_os().skip(1);
    let mut lang = Language::De;
    let mut wide = false;
    let mut out = None;
    while let Some(a) = args.next() {
        match a.to_string_lossy().as_ref() {
            "--lang" => {
                let Some(v) = args.next() else {
                    return AppExit::error();
                };
                match Language::from_code(&v.to_string_lossy()) {
                    Ok(v) => lang = v,
                    Err(e) => {
                        eprintln!("{e}");
                        return AppExit::error();
                    }
                }
            }
            "--wide" => wide = true,
            "--audit" => {
                let Some(v) = args.next() else {
                    return AppExit::error();
                };
                let p = PathBuf::from(v);
                if !p.is_absolute() || p.exists() || std::fs::create_dir(&p).is_err() {
                    eprintln!("Use a new absolute audit directory with existing parent");
                    return AppExit::error();
                }
                out = Some(p);
            }
            _ => {
                eprintln!("Usage: studio [--lang de|en] [--wide] [--audit <new absolute dir>]");
                return AppExit::error();
            }
        }
    }
    let asset_dir = std::env::current_dir().unwrap().join("assets");
    if !asset_dir.join("studio/e169/sky.wesl").is_file() {
        eprintln!("Start from repository root");
        return AppExit::error();
    }
    let screen = if wide { Screen::Wide } else { Screen::Compact };
    let size = screen.physical_target();
    // Validated actual local checkout commit, or explicit compile-time build base
    // provided by the owning build adapter. No network, package-file path or
    // hidden recipient data. For in-progress proof the commit is the base SHA.
    let git_commit = option_env!("EISPLANET_STUDIO_BUILD_COMMIT")
        .map(str::to_owned)
        .or_else(|| {
            std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_owned())
        });
    let build = git_commit
        .as_deref()
        .and_then(|c| report::BuildId::new(env!("CARGO_PKG_VERSION"), c).ok());
    if let Some(b) = &build {
        info!("E189 BUILD base={} version={}", b.commit(), b.version());
    }
    let mut state = DemoState::default();
    state.language = lang;
    state.settings.screen = screen;
    state.build_id_available = build.is_some();
    let mut app = App::new();
    app.insert_resource(state)
        .insert_resource(DemoBuild(build))
        .insert_resource(DemoPaths {
            output_dir: out.clone(),
        })
        .insert_resource(ClearColor(Color::srgb(0.13, 0.23, 0.31)))
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: asset_dir.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet Studio · local presentation".into(),
                        resolution: WindowResolution::new(size.0, size.1)
                            .with_scale_factor_override(1.0),
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(UiLunexPlugins)
        .add_plugins(StudioDemoPlugin);
    if let Some(out) = out {
        app.insert_resource(Audit::new(out, lang, size))
            .add_systems(PreUpdate, audit_key.before(InputSystems))
            .add_systems(Last, audit_last);
    }
    app.run()
}
fn logical(code: KeyCode) -> Key {
    use KeyCode as K;
    match code {
        K::Escape => Key::Escape,
        K::Enter => Key::Enter,
        K::F1 => Key::F1,
        K::F2 => Key::F2,
        K::F3 => Key::F3,
        K::F4 => Key::F4,
        K::F5 => Key::F5,
        K::F6 => Key::F6,
        K::F7 => Key::F7,
        K::F8 => Key::F8,
        K::F9 => Key::F9,
        K::F10 => Key::F10,
        K::F11 => Key::F11,
        K::F12 => Key::F12,
        K::Digit1 => Key::Character("1".into()),
        K::Digit2 => Key::Character("2".into()),
        K::Digit3 => Key::Character("3".into()),
        K::KeyB => Key::Character("b".into()),
        K::KeyC => Key::Character("c".into()),
        K::KeyG => Key::Character("g".into()),
        K::KeyJ => Key::Character("j".into()),
        K::KeyK => Key::Character("k".into()),
        K::KeyM => Key::Character("m".into()),
        K::KeyN => Key::Character("n".into()),
        K::KeyR => Key::Character("r".into()),
        K::KeyU => Key::Character("u".into()),
        K::KeyV => Key::Character("v".into()),
        K::KeyW => Key::Character("w".into()),
        K::BracketLeft => Key::Character("[".into()),
        _ => Key::Character(" ".into()),
    }
}
fn send_key(
    keys: &mut MessageWriter<KeyboardInput>,
    window: Entity,
    code: KeyCode,
    state: ButtonState,
) {
    keys.write(KeyboardInput {
        key_code: code,
        logical_key: logical(code),
        state,
        text: None,
        repeat: false,
        window,
    });
}
fn audit_key(
    mut a: ResMut<Audit>,
    time: Res<Time<Real>>,
    world: Res<DemoWorldFeed>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if let Some((code, until)) = a.held {
        if now >= until {
            send_key(&mut keys, window, code, ButtonState::Released);
            a.held = None;
        }
        return;
    }
    if a.issued.is_some() || a.index >= a.steps.len() || !world.ready {
        return;
    }
    let code = match a.steps[a.index].action {
        Act::Key(k) => Some((k, 0.035)),
        Act::Hold(k, h) => Some((k, h)),
        _ => None,
    };
    if let Some((code, hold)) = code {
        a.issued = Some(now);
        a.held = Some((code, now + hold));
        send_key(&mut keys, window, code, ButtonState::Pressed);
        info!("E189 NATIVE_KEY {} {:?}", a.steps[a.index].name, code);
    }
}
#[derive(SystemParam)]
struct Readbacks<'w, 's> {
    state: Res<'w, DemoState>,
    world: Res<'w, DemoWorldFeed>,
    inputs: Res<'w, StudioInputs>,
    heat: Res<'w, HeatFxStats>,
    weather: Res<'w, WeatherFxStats>,
    visor: Res<'w, VisorFrame>,
    metrics: Res<'w, MetricsSnapshot>,
    audio: Res<'w, DemoAmbienceStatus>,
    iface: Res<'w, InterfaceWitness>,
    fixtures: Res<'w, InterfaceFixtures>,
    available: Res<'w, InterfaceAvailability>,
    display: Res<'w, DisplayPhotoState>,
    report: Res<'w, DemoReportAudit>,
    cameras: Query<'w, 's, (&'static Camera, Option<&'static DemoCamera>), With<Camera3d>>,
    names: Query<'w, 's, &'static Name>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    visible: Query<'w, 's, &'static ViewVisibility, With<Mesh3d>>,
}
impl Readbacks<'_, '_> {
    fn effect_counts(&self) -> [usize; 7] {
        let mut counts = [0; 7];
        for n in self.names.iter() {
            match n.as_str() {
                "Studio E169 atmosphere background" => counts[0] += 1,
                "E176 snow" | "E176 ice rain" => counts[1] += 1,
                "E176 native weather fog" => counts[2] += 1,
                "E179 shared directed spark pool" => counts[3] += 1,
                "E179 bounded contact warmth" => counts[4] += 1,
                "E177 terminal residue" => counts[5] += 1,
                "E177 visor frost" => counts[6] += 1,
                _ => {}
            }
        }
        counts
    }
    fn row(&self, name: &str) -> String {
        let s = &self.state;
        let w = &self.world;
        let i = &self.inputs;
        let counts = self.effect_counts();
        let cams = self.cameras.iter().filter(|(c, _)| c.is_active).count();
        let world_cams = self
            .cameras
            .iter()
            .filter(|(c, m)| c.is_active && m.is_some())
            .count();
        let duplicate = counts[0] != 1
            || counts[1] != 2
            || counts[2] > 1
            || counts[3] != 1
            || counts[4] != 4
            || counts[5] != 6
            || counts[6] != 3;
        let opt = |v: Option<f64>| v.map(|n| format!("{n:.6}")).unwrap_or("null".into());
        let res = self.window.single().unwrap();
        format!(
            concat!(
                "{{\"name\":\"{}\",\"scene\":\"{:?}\",\"panel\":\"{:?}\",\"language\":\"{}\",",
                "\"native_size\":[{},{}],\"camera_count\":{},\"world_camera_count\":{},\"duplicate_effects\":{},\"effect_counts\":{:?},",
                "\"models_ready\":{},\"models_expected\":{},\"generation\":{},\"tracks\":{},\"air_marks\":{},",
                "\"availability\":{{\"contacts\":{},\"weather\":{},\"audio\":{},\"texts\":{},\"build_id\":{},\"camera\":{}}},",
                "\"weather_fog\":{},\"snow\":{},\"rain\":{},\"flash\":{:.6},\"heat_particles\":{},\"heat_lights\":{},\"heat_max\":{:.6},\"visor_frost\":{:.6},\"visor_residue\":{},",
                "\"gpu_ms\":{},\"fps\":{},\"diagnostic_visible\":{},\"listener_count\":{},\"audio_sinks\":{},\"audio_started\":{},",
                "\"audio_inputs\":{},\"audio_warning_count\":{},\"audio_loaded\":{},\"audio_gain\":{:?},",
                "\"interface_roots\":{},\"inactive_tabbable\":{},\"hidden_focus\":{},\"binding_proposals\":{},",
                "\"photo_active\":{},\"photo_restored\":{},\"photos_issued\":{},\"photo_saved\":{},",
                "\"reports_opened\":{},\"report_requests\":{},\"report_accepted\":{},\"report_exported\":{},\"report_discarded\":{},",
                "\"reduced_motion\":{},\"reduced_flash\":{},\"hud_visible\":{},\"graphics\":\"{:?}\"}}"
            ),
            name,
            s.scene,
            s.panel,
            s.language.code(),
            res.physical_width(),
            res.physical_height(),
            cams,
            world_cams,
            duplicate,
            counts,
            w.models_ready,
            w.models_expected,
            w.generation,
            w.track_count,
            w.air_marks,
            i.contacts.is_some() && s.contacts_available,
            i.weather.is_some(),
            i.ambience.is_some(),
            i.language.is_some(),
            i.build_id.is_some(),
            i.camera.is_some(),
            self.weather.fog_volumes,
            self.weather.snow_quads,
            self.weather.rain_quads,
            self.weather.effective_flash,
            self.heat.particles,
            self.heat.local_lights,
            self.heat.max_heat,
            self.visor.frost_alpha,
            self.visor.visible_residue,
            opt(self.metrics.gpu_render_ms),
            opt(self.metrics.frame.map(|v| v.fps)),
            self.audio.metrics_visible,
            self.audio.listener_count,
            self.audio.native_sinks,
            self.audio.started,
            self.audio.input_available,
            self.audio.warning_count,
            self.audio.loaded_clips,
            self.audio.gain_prebus,
            self.iface.visible_roots,
            self.iface.inactive_tabbable,
            self.iface.hidden_focus,
            self.fixtures.binding_proposals,
            self.display.photo_active(),
            self.display.photo_restored(),
            self.display.issued_photos(),
            self.display.last_photo_path().is_some_and(|p| p.is_file()),
            self.report.opened,
            self.report.capture_requests,
            self.report.captures_accepted,
            self.report.exported,
            self.report.discarded,
            s.settings.access.reduce_motion,
            s.settings.access.reduce_flash,
            s.hud_visible,
            s.settings.graphics.profile,
        )
    }
    fn invariants(&self) -> Result<(), String> {
        let c = self.effect_counts();
        if c[0] != 1 || c[1] != 2 || c[2] > 1 || c[3] != 1 || c[4] != 4 || c[5] != 6 || c[6] != 3 {
            return Err(format!("duplicate or missing effects {c:?}"));
        }
        let cams = self.cameras.iter().filter(|(c, _)| c.is_active).count();
        let primary = self
            .cameras
            .iter()
            .filter(|(c, m)| c.is_active && m.is_some())
            .count();
        if cams != 1 || primary != 1 {
            return Err(format!("active cameras {cams} primary {primary}"));
        }
        if self.iface.inactive_tabbable != 0 || self.iface.hidden_focus {
            return Err(format!("inactive UI leaked {:?}", *self.iface));
        }
        if self.world.air_marks != 0 {
            return Err("air/water track mark".into());
        }
        if !(self.available.bindings && self.available.guide && self.available.badges) {
            return Err("native interface asset/catalog unavailable".into());
        }
        if !self.audio.missing_assets.is_empty() {
            return Err("missing native audio asset".into());
        }
        if self.report.capture_requests != 0
            || self.report.captures_accepted != 0
            || self.report.exported != 0
        {
            return Err("report privacy failure".into());
        }
        if !self.state.weather_available
            && (self.weather.fog_volumes
                + self.weather.snow_quads as u32
                + self.weather.rain_quads as u32
                != 0)
        {
            return Err("weather missing but active".into());
        }
        if !self.state.contacts_available
            && (self.heat.particles != 0
                || self.heat.max_heat != 0.
                || self.visor.queued_residue != 0
                || self.world.track_count != 0)
        {
            return Err("contacts missing but active".into());
        }
        if !self.state.audio_available && self.audio.input_available {
            return Err("audio feed missing but active".into());
        }
        if !self.state.texts_available
            && (self.inputs.language.is_some() || self.iface.visible_roots != 0)
        {
            return Err("text feed missing but active".into());
        }
        if !self.state.build_id_available && self.inputs.build_id.is_some() {
            return Err("build feed missing but active".into());
        }
        if !self.state.camera_available
            && (self.inputs.camera.is_some()
                || self.weather.fog_volumes != 0
                || self.heat.particles != 0
                || self.visor.frost_alpha != 0.)
        {
            return Err("camera dependent effects not cleared".into());
        }
        Ok(())
    }
}
fn ready_image(img: &Image, size: (u32, u32)) -> bool {
    let ex = img.texture_descriptor.size;
    if (ex.width, ex.height) != size {
        return false;
    }
    let Some(data) = img.data.as_ref() else {
        return false;
    };
    if data.len() != (ex.width * ex.height * 4) as usize {
        return false;
    }
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for y in (20..ex.height - 20).step_by(23) {
        for x in (20..ex.width - 20).step_by(29) {
            let at = ((y * ex.width + x) * 4) as usize;
            for i in 0..3 {
                lo[i] = lo[i].min(data[at + i]);
                hi[i] = hi[i].max(data[at + i]);
            }
        }
    }
    (0..3).map(|i| hi[i] - lo[i]).max().unwrap_or(0) > 30
}
#[allow(clippy::too_many_arguments)]
fn audit_last(
    mut commands: Commands,
    mut a: ResMut<Audit>,
    r: Readbacks,
    time: Res<Time<Real>>,
    native_bindings: Query<(Entity, &BindingAction, Option<&InteractionDisabled>)>,
    native_report: Query<(Entity, &ReportActionTag, Option<&InteractionDisabled>)>,
    mut report_panel: Option<ResMut<ReportPanel>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs_f64();
    if now > 180. {
        error!(
            "E189 TIMEOUT stage={} {:?}",
            a.index,
            a.steps.get(a.index).map(|s| s.name)
        );
        exit.write(AppExit::error());
        return;
    }
    if a.index >= a.steps.len() {
        let text = format!(
            "{{\"pass\":true,\"language\":\"{}\",\"native_size\":[{},{}],\"steps\":[{}],\"capture_retries\":{}}}\n",
            a.lang.code(),
            a.native_size.0,
            a.native_size.1,
            a.rows.join(","),
            a.retries
        );
        std::fs::write(a.out.join("audit.json"), text).unwrap();
        info!(
            "E189 PASS {} real captures; audio/visual/playtest gates completed",
            a.rows.len()
        );
        exit.write(AppExit::Success);
        return;
    }
    let step = a.steps[a.index].clone();
    if let Some(p) = a.pending.as_ref() {
        if a.captured && p.path.metadata().is_ok_and(|m| m.len() > 1024) {
            let row = p.row.clone();
            a.rows.push(row);
            a.next();
        }
        return;
    }
    if !r.world.ready
        || r.world.models_expected == 0
        || r.world.models_ready != r.world.models_expected
        || !r.visible.iter().any(|v| v.get())
    {
        a.ready_since = None;
        return;
    }
    let since = *a.ready_since.get_or_insert(now);
    if a.issued.is_none() {
        // Real UI observer path; no direct mutation of binding/guide/badge model.
        let issued = match &step.action {
            Act::None => true,
            Act::Binding(wanted) => {
                if let Some((e, _, _)) = native_bindings
                    .iter()
                    .find(|(_, a, d)| *a == wanted && d.is_none())
                {
                    commands.trigger(Activate { entity: e });
                    true
                } else {
                    false
                }
            }
            Act::Report(wanted) => {
                if let Some((e, _, _)) = native_report
                    .iter()
                    .find(|(_, a, d)| a.0 == *wanted && d.is_none())
                {
                    commands.trigger(Activate { entity: e });
                    true
                } else {
                    false
                }
            }
            Act::SeedReport => {
                if let Some(p) = report_panel.as_mut() {
                    p.replace_steps("Studio öffnen.\nEinladung: TEST-INVITE-739\nC:\\Users\\SyntheticJan\\spielstand.eis\nToken=DEMO-ONLY-781\nHangar prüfen.");
                    true
                } else {
                    false
                }
            }
            Act::AttemptPrivateImage => {
                if let Some(p) = report_panel.as_mut() {
                    p.queue(ReportAction::OfferImage);
                    p.queue(ReportAction::ConsentImage);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if issued {
            a.issued = Some(now);
            info!("E189 NATIVE_ACTION {}", step.name);
        }
        return;
    }
    if a.held.is_some()
        || now - a.issued.unwrap_or(now) < step.hold
        || now - since < if a.index == 0 { 2.0 } else { 0.25 }
        || r.state.scene != step.scene
        || r.state.panel != step.panel
        || r.display.capture_pending()
    {
        return;
    }
    if !step.capture {
        if step.name == "report-private-image-negative" {
            let Some(p) = report_panel.as_ref() else {
                return;
            };
            if p.session.image_state() != report::ImageState::Blocked
                || p.capture_requests != 0
                || p.captures_accepted != 0
            {
                error!("E189 private image path unexpectedly accepted");
                exit.write(AppExit::error());
                return;
            }
            info!(
                "E189_REPORT_NEGATIVE attempted=true requests={} accepted={} ready=false",
                p.capture_requests, p.captures_accepted
            );
        }
        a.next();
        return;
    }
    if matches!(
        step.panel,
        DemoPanel::Guide | DemoPanel::Bindings | DemoPanel::Badges
    ) && r.iface.visible_roots != 1
    {
        return;
    }
    if step.name == "01d-visor-breath"
        && (r.visor.frost_alpha < 0.08 || r.visor.visible_residue == 0)
    {
        error!(
            "E189 explicit breath did not produce visible frost/residue: {:?}",
            *r.visor
        );
        exit.write(AppExit::error());
        return;
    }
    if step.name == "08-photo"
        && (!r.display.photo_active() || !r.display.last_photo_path().is_some_and(|p| p.is_file()))
    {
        return;
    }
    if step.name == "09-photo-restored" && !r.display.photo_restored() {
        error!("E189 photo restoration failed");
        exit.write(AppExit::error());
        return;
    }
    if step.name == "11-report-privacy"
        && report_panel.as_ref().is_none_or(|p| {
            !p.session.reviewing()
                || p.session.steps().redacted_count() < 3
                || p.capture_requests != 0
                || p.captures_accepted != 0
        })
    {
        return;
    }
    if step.name == "18-restored"
        && (r.metrics.gpu_render_ms.is_none()
            || r.audio.native_sinks != 6
            || r.audio.listener_count != 1
            || !r.audio.started
            || r.fixtures.binding_proposals == 0
            || r.report.discarded == 0)
    {
        return;
    }
    if let Err(e) = r.invariants() {
        error!("E189 {} {e}", step.name);
        exit.write(AppExit::error());
        return;
    }
    let row = r.row(step.name);
    info!("E189 STEP {}", row);
    let path = a.out.join(format!("{}.png", step.name));
    let size = r
        .window
        .single()
        .map(|w| (w.physical_width(), w.physical_height()))
        .unwrap_or(a.native_size);
    let save_path = path.clone();
    let mut save = save_to_disk(save_path);
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut audit: ResMut<Audit>, timer: Res<Time<Real>>| {
            if ready_image(&event.image, size) {
                save(event);
                audit.captured = true;
            } else {
                warn!("E189 reject unready capture");
                audit.retries += 1;
                audit.pending = None;
                audit.ready_since = Some(timer.elapsed_secs_f64());
            }
        },
    );
    a.pending = Some(Pending { path, row });
}
