//! Standalone interactive visual Studio. Nothing here is an actual host/game adapter.
pub mod ambient;
pub use ambient::DemoAmbienceStatus;
pub mod display_photo;
mod effects;
pub mod interface;
pub mod report_ui;
pub mod world;
use super::{StudioInputs, StudioPlugin, StudioSet, display, heat_fx, locale, visor, weather_fx};
use bevy::{input_focus::InputFocus, prelude::*};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DemoScene {
    #[default]
    Ice,
    Forest,
    Hangar,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DemoPanel {
    #[default]
    None,
    Settings,
    Photo,
    Bindings,
    Guide,
    Badges,
    Report,
}
#[derive(SystemSet, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum DemoSet {
    Input,
    World,
    Feeds,
    Panels,
    Audit,
}
#[derive(Component)]
pub struct DemoCamera;
#[derive(Component)]
pub struct DemoSun;
#[derive(Resource, Default)]
pub struct DemoPaths {
    pub output_dir: Option<PathBuf>,
}
#[derive(Resource)]
pub struct DemoState {
    pub scene: DemoScene,
    pub panel: DemoPanel,
    pub language: locale::Language,
    pub hud_visible: bool,
    pub grid_visible: bool,
    pub settings: display::Settings,
    pub texts_available: bool,
    pub metrics_visible: bool,
    pub tracks_enabled: bool,
    pub motion_enabled: bool,
    pub contacts_available: bool,
    pub weather_available: bool,
    pub audio_available: bool,
    pub camera_available: bool,
    pub build_id_available: bool,
    pub machine_load: f32,
    pub warning_sequence: u64,
    pub breath_sequence: u64,
    pub storm_preview: bool,
    pub night_preview: bool,
    pub lightning_at: Option<f64>,
}
impl Default for DemoState {
    fn default() -> Self {
        Self {
            scene: DemoScene::Ice,
            panel: DemoPanel::None,
            language: locale::Language::De,
            hud_visible: true,
            grid_visible: false,
            settings: display::Settings {
                graphics: display::Graphics::profile(display::Profile::Quality).unwrap(),
                ..display::Settings::new(display::Screen::Compact)
            },
            texts_available: true,
            metrics_visible: false,
            tracks_enabled: true,
            motion_enabled: true,
            contacts_available: true,
            weather_available: true,
            audio_available: true,
            camera_available: true,
            build_id_available: true,
            machine_load: 0.80,
            warning_sequence: 0,
            breath_sequence: 0,
            storm_preview: false,
            night_preview: false,
            lightning_at: None,
        }
    }
}
impl DemoState {
    pub fn storm_strength(&self) -> f32 {
        if !self.weather_available {
            return 0.;
        }
        if self.storm_preview {
            0.86
        } else if self.scene == DemoScene::Ice {
            0.17
        } else {
            0.03
        }
    }
    pub fn wind_strength(&self) -> f32 {
        if !self.weather_available {
            return 0.;
        }
        if self.storm_preview {
            0.88
        } else if self.scene == DemoScene::Ice {
            0.45
        } else {
            0.22
        }
    }
}
/// Filled only by actual native world fixture, including contacts/anchors and
/// readiness. None is not silently replaced with a synthetic game hit.
#[derive(Resource, Clone, Debug)]
pub struct DemoWorldFeed {
    pub ready: bool,
    pub generation: u64,
    pub origin_world: Vec3,
    pub radial_up_world: Vec3,
    pub east_hint_world: Vec3,
    pub planet_radius_m: f32,
    pub exterior: bool,
    pub shelters: Vec<weather_fx::ShelterBox>,
    pub heat_sources: Vec<heat_fx::HeatSource>,
    pub visor_contact: Option<visor::ConfirmedPresentation>,
    pub track_count: usize,
    pub air_marks: usize,
    pub models_ready: usize,
    pub models_expected: usize,
    pub forest_anchor_abs_m: Option<[f64; 3]>,
    pub hangar_anchor_abs_m: Option<[f64; 3]>,
    pub released_forest: f32,
    pub forest_distance_m: f32,
}
impl Default for DemoWorldFeed {
    fn default() -> Self {
        Self {
            ready: false,
            generation: 0,
            origin_world: Vec3::ZERO,
            radial_up_world: Vec3::Y,
            east_hint_world: Vec3::X,
            planet_radius_m: 320.,
            exterior: true,
            shelters: vec![],
            heat_sources: vec![],
            visor_contact: None,
            track_count: 0,
            air_marks: 0,
            models_ready: 0,
            models_expected: 0,
            forest_anchor_abs_m: None,
            hangar_anchor_abs_m: None,
            released_forest: 0.,
            forest_distance_m: 1000.,
        }
    }
}
#[derive(Resource, Clone)]
pub struct DemoBuild(pub Option<super::report::BuildId>);
impl Default for DemoBuild {
    fn default() -> Self {
        Self(None)
    }
}
pub struct StudioDemoPlugin;
impl Plugin for StudioDemoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DemoState>()
            .init_resource::<DemoPaths>()
            .init_resource::<DemoBuild>()
            .init_resource::<DemoWorldFeed>()
            .init_resource::<InputFocus>()
            .configure_sets(
                Update,
                (
                    DemoSet::Input,
                    DemoSet::World,
                    DemoSet::Feeds,
                    DemoSet::Panels,
                    DemoSet::Audit,
                )
                    .chain(),
            )
            .configure_sets(
                Update,
                StudioSet::ApplyInputs
                    .after(DemoSet::Feeds)
                    .before(DemoSet::Panels),
            )
            .add_plugins(StudioPlugin {
                gpu_diagnostics: true,
            })
            .add_plugins((
                world::WorldDemoPlugin,
                interface::InterfaceDemoPlugin,
                display_photo::DisplayPhotoPlugin,
                ambient::DemoAmbiencePlugin,
                report_ui::DemoReportPlugin,
            ))
            .add_systems(Startup, setup_shell)
            .add_systems(Update, controls.in_set(DemoSet::Input))
            .add_systems(Update, effects::feed_visual.in_set(DemoSet::Feeds))
            .add_systems(
                Update,
                effects::apply_rig
                    .after(StudioSet::ApplyInputs)
                    .before(DemoSet::Panels),
            )
            .add_systems(
                Update,
                effects::apply_visor_camera
                    .after(visor::VisorSystems::Advance)
                    .before(DemoSet::Panels),
            )
            .add_systems(Update, shell.in_set(DemoSet::Audit));
    }
}
fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut s: ResMut<DemoState>,
    mut focus: ResMut<InputFocus>,
) {
    // Active modal owns every ordinary key, including text/capture Escape.
    if s.panel != DemoPanel::None {
        if keys.just_pressed(KeyCode::Escape)
            && matches!(s.panel, DemoPanel::Guide | DemoPanel::Badges)
        {
            s.panel = DemoPanel::None;
            focus.clear();
        }
        return;
    }
    let panel = if keys.just_pressed(KeyCode::F1) {
        Some(DemoPanel::Settings)
    } else if keys.just_pressed(KeyCode::F2) && s.camera_available {
        Some(DemoPanel::Photo)
    } else if keys.just_pressed(KeyCode::F4) && s.texts_available {
        Some(DemoPanel::Guide)
    } else if keys.just_pressed(KeyCode::F5) && s.texts_available {
        Some(DemoPanel::Bindings)
    } else if keys.just_pressed(KeyCode::F6) && s.texts_available {
        Some(DemoPanel::Badges)
    } else if keys.just_pressed(KeyCode::F7) && s.build_id_available {
        Some(DemoPanel::Report)
    } else {
        None
    };
    if let Some(panel) = panel {
        s.panel = panel;
        if !matches!(panel, DemoPanel::Settings | DemoPanel::Photo) {
            focus.clear();
        }
        return;
    }
    if keys.just_pressed(KeyCode::Digit1) {
        s.scene = DemoScene::Ice;
    }
    if keys.just_pressed(KeyCode::Digit2) {
        s.scene = DemoScene::Forest;
    }
    if keys.just_pressed(KeyCode::Digit3) {
        s.scene = DemoScene::Hangar;
    }
    if keys.just_pressed(KeyCode::KeyL) {
        s.language = match s.language {
            locale::Language::De => locale::Language::En,
            locale::Language::En => locale::Language::De,
        };
    }
    if keys.just_pressed(KeyCode::F3) {
        s.metrics_visible = !s.metrics_visible;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        s.tracks_enabled = !s.tracks_enabled;
    }
    if keys.just_pressed(KeyCode::KeyM) {
        s.motion_enabled = !s.motion_enabled;
    }
    if keys.just_pressed(KeyCode::KeyW) {
        s.storm_preview = !s.storm_preview;
    }
    if keys.just_pressed(KeyCode::KeyJ) {
        s.lightning_at = Some(time.elapsed_secs_f64());
    }
    if keys.just_pressed(KeyCode::KeyN) {
        s.night_preview = !s.night_preview;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        s.machine_load = if s.machine_load > 0.01 { 0. } else { 0.8 };
    }
    if keys.just_pressed(KeyCode::KeyK) {
        s.warning_sequence = s.warning_sequence.wrapping_add(1).max(1);
    }
    if keys.just_pressed(KeyCode::KeyU) {
        s.breath_sequence = s.breath_sequence.saturating_add(1);
    }
    if keys.just_pressed(KeyCode::F8) {
        s.weather_available = !s.weather_available;
    }
    if keys.just_pressed(KeyCode::F9) {
        s.contacts_available = !s.contacts_available;
    }
    if keys.just_pressed(KeyCode::F10) {
        s.audio_available = !s.audio_available;
    }
    if keys.just_pressed(KeyCode::F11) {
        s.texts_available = !s.texts_available;
    }
    if keys.just_pressed(KeyCode::F12) {
        s.build_id_available = !s.build_id_available;
    }
    if keys.just_pressed(KeyCode::KeyC) {
        s.camera_available = !s.camera_available;
    }
}
#[derive(Component)]
struct Shell;
#[derive(Component)]
struct ShellTitle;
#[derive(Component)]
struct ShellStatus;
#[derive(Component)]
struct ShellHelp;
fn setup_shell(mut c: Commands, assets: Res<AssetServer>) {
    let sans = assets.load("fonts/FiraSans-Regular.ttf");
    let bold = assets.load("fonts/FiraSans-Bold.ttf");
    c.spawn((
        Shell,
        Name::new("Studio local fixture HUD"),
        Node {
            position_type: PositionType::Absolute,
            left: px(18),
            right: px(18),
            top: px(14),
            align_items: AlignItems::Start,
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..default()
        },
        GlobalZIndex(2),
        Pickable::IGNORE,
    ))
    .with_children(|c| {
        c.spawn((
            ShellTitle,
            Text::new("EISPLANET / STUDIO"),
            TextFont::from_font_size(23.).with_font(bold),
            TextColor(Color::srgb(0.89, 0.97, 1.0)),
            BackgroundColor(Color::srgba(0.035, 0.075, 0.11, 0.92)),
            Node {
                padding: UiRect::axes(px(12), px(6)),
                ..default()
            },
            Pickable::IGNORE,
        ));
        c.spawn((
            ShellStatus,
            Text::new(""),
            TextFont::from_font_size(15.).with_font(sans.clone()),
            TextColor(Color::srgb(0.70, 0.88, 0.94)),
            BackgroundColor(Color::srgba(0.035, 0.075, 0.11, 0.91)),
            Node {
                padding: UiRect::axes(px(12), px(5)),
                ..default()
            },
            Pickable::IGNORE,
        ));
        c.spawn((
            ShellHelp,
            Text::new(""),
            TextFont::from_font_size(13.).with_font(sans),
            TextColor(Color::srgb(0.93, 0.96, 0.97)),
            BackgroundColor(Color::srgba(0.035, 0.075, 0.11, 0.88)),
            Node {
                padding: UiRect::axes(px(12), px(6)),
                max_width: px(1000),
                ..default()
            },
            Pickable::IGNORE,
        ));
    });
}
fn shell(
    state: Res<DemoState>,
    feed: Res<DemoWorldFeed>,
    inputs: Res<StudioInputs>,
    mut root: Single<&mut Node, With<Shell>>,
    mut title: Single<&mut Text, (With<ShellTitle>, Without<ShellStatus>, Without<ShellHelp>)>,
    mut status: Single<&mut Text, (With<ShellStatus>, Without<ShellTitle>, Without<ShellHelp>)>,
    mut help: Single<&mut Text, (With<ShellHelp>, Without<ShellStatus>, Without<ShellTitle>)>,
) {
    root.display = if state.hud_visible && state.panel == DemoPanel::None && state.texts_available {
        Display::Flex
    } else {
        Display::None
    };
    let de = state.language == locale::Language::De;
    let scene = match (state.scene, de) {
        (DemoScene::Ice, true) => "Eisfläche",
        (DemoScene::Forest, true) => "Freigelegter Wald",
        (DemoScene::Hangar, true) => "Hangar",
        (DemoScene::Ice, false) => "Ice field",
        (DemoScene::Forest, false) => "Thawed forest",
        (DemoScene::Hangar, false) => "Hangar",
    };
    let yn = |v: bool| {
        if v {
            if de { "an" } else { "on" }
        } else {
            if de { "aus" } else { "off" }
        }
    };
    title.0 = format!("EISPLANET / STUDIO   ·   {scene}");
    status.0 = format!(
        "{} {}/{}     {}: {}   ·   {}: {}   ·   {}: {}   ·   {}: {}",
        if de {
            "Originalmodelle"
        } else {
            "Original models"
        },
        feed.models_ready,
        feed.models_expected,
        if de { "Wetter" } else { "Weather" },
        yn(inputs.weather.is_some()),
        if de { "Kontakte" } else { "Contacts" },
        yn(state.contacts_available),
        "Audio",
        yn(inputs.ambience.is_some()),
        "Build",
        yn(inputs.build_id.is_some())
    );
    help.0 = if de {
        "1–3 Szenen · L Sprache · F1 Grafik · F2 Foto · F3 Leistung · F4 Guide · F5 Tasten · F6 Abzeichen · F7 Bericht\nW Sturm · N Nacht · T Spuren · M Bewegung · H Last · U Atemprobe · K Warnung · F8–F12 Eingaben ab/anschalten · C Kamerafeed".into()
    } else {
        "1–3 Scenes · L Language · F1 Display · F2 Photo · F3 Metrics · F4 Guide · F5 Bindings · F6 Badges · F7 Report\nW Storm · N Night · T Tracks · M Motion · H Load · U Breath test · K Warning · F8–F12 Toggle feeds · C Camera feed".into()
    };
}
