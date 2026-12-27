//! Eisplanet: Fenster, Module und Start. Spielregeln liegen in den Modulen.

// Schnittstellen werden vor ihren Nutzern angelegt; nach E29 entfernen.
#![allow(dead_code, clippy::type_complexity, clippy::too_many_arguments)]

mod audio;
mod automation;
mod balancing;
#[cfg(any(test, all(debug_assertions, feature = "dev")))]
mod dev;
mod e226_sky_preview;
mod economy;
mod fly_camera;
mod fx;
mod game;
mod heat_tools;
mod input;
mod local_presentation;
mod menu;
mod models;
mod net;
mod noise;
mod palette;
mod planet;
mod planet_map;
mod player;
mod playtest_report;
mod preferences;
mod projectiles;
mod review_midgame;
mod review_ui;
mod save;
mod session;
mod shop;
mod starfield;
mod stats;
mod studio;
mod studio_core;
mod studio_weather_adapter;
mod supply;
mod surface_tracks;
mod test_world;
mod tools;
mod ui;
mod vehicles;
mod victory;
mod volume_machine_review;
mod world_origin;

use balancing::Balancing;
use bevy::{prelude::*, window::PresentMode};

fn main() {
    let context = match test_world::bootstrap() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    let test_label = context
        .label()
        .map_or_else(String::new, |s| format!(" | {s}"));
    let values = Balancing::load();
    let radius = values.welt.radius_m;
    // Review pixel gates must use the requested physical resolution, not OS DPI.
    // Normal, demo and sandbox windows retain the existing scale behavior.
    let mut resolution: bevy::window::WindowResolution = review_ui::size().into();
    if context.mode() == test_world::Mode::Review {
        resolution = resolution.with_scale_factor_override(1.0);
    }
    let mut app = App::new();
    app.insert_resource(context.clone())
        .insert_resource(values)
        .insert_resource(ClearColor(palette::SPACE))
        .insert_resource(palette::ambient_light())
        .add_plugins(
            DefaultPlugins
                .set(bevy::asset::AssetPlugin {
                    // Balancing und alle Render-Assets aus demselben Projektordner laden.
                    // Das funktioniert auch bei ausgelagertem CARGO_TARGET_DIR.
                    file_path: std::env::current_dir()
                        .expect("Projektordner fehlt")
                        .join("assets")
                        .to_string_lossy()
                        .into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: format!("Eisplanet ÔÇô Blockout ┬À Radius {radius} m{test_label}"),
                        resolution,
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            palette::LightingPlugin,
            world_origin::WorldOriginPlugin,
            starfield::StarfieldPlugin,
            fly_camera::FlyCameraPlugin,
            input::InputPlugin,
            session::SessionPlugin,
        ))
        .add_plugins((
            planet::PlanetPlugins,
            economy::EconomyPlugins,
            player::PlayerPlugins,
            tools::ToolPlugins,
            heat_tools::HeatToolsPlugin,
            projectiles::ProjectilesPlugin,
            net::NetPlugins,
            ui::UiPlugins,
            shop::ShopPlugin,
            planet_map::PlanetMapPlugin,
            victory::VictoryPlugin,
            supply::SupplyPlugins,
            vehicles::VehiclePlugins,
            automation::AutomationPlugins,
            game::GamePlugins,
        ))
        .add_plugins(stats::ProductionStatsPlugin)
        .add_plugins(models::ModelsPlugin)
        .add_plugins(menu::MenuPlugin)
        .add_plugins(studio::StudioPlugin {
            gpu_diagnostics: std::env::var_os("EISPLANET_STUDIO_GPU").is_some(),
        })
        .add_plugins(local_presentation::LocalPresentationPlugin)
        .add_plugins(e226_sky_preview::ArtSkyPreviewPlugin)
        .add_plugins(studio_core::StudioCorePlugin)
        .add_plugins(playtest_report::PlaytestReportPlugin)
        .add_plugins(fx::studio_bridge::StudioConfirmedFxPlugin)
        .add_plugins(audio::studio_ambience::StudioAmbiencePlugin)
        .add_plugins(surface_tracks::SurfaceTrackPlugin)
        .add_plugins((
            audio::GameAudioPlugin,
            audio::ice_layers::IceLayerAudioPlugin,
            fx::ice_layers::LayerFxPlugin,
        ))
        .add_plugins((
            fx::ice::IceFxPlugin,
            fx::rewards::RewardFxPlugin,
            fx::machines::MachinesFxPlugin,
            fx::speed::SpeedFxPlugin,
        ))
        .add_plugins(fx::tools::ToolFxPlugin)
        .add_systems(Startup, setup);
    use_font_with_umlauts(&mut app);
    review_ui::install(&mut app);
    volume_machine_review::install(&mut app);
    review_midgame::install(&mut app);
    #[cfg(all(debug_assertions, feature = "dev"))]
    dev::install(&mut app);
    app.run();
}

/// Bevys eingebaute Schrift enth├ñlt nur ASCII. Fira Sans kann auch ├ñ, ┬▓, ┬À und ÔåÆ.
fn use_font_with_umlauts(app: &mut App) {
    let font = Font::from_bytes(include_bytes!("../assets/fonts/FiraSans-Regular.ttf").to_vec());
    app.world_mut()
        .resource_mut::<Assets<Font>>()
        .insert(AssetId::default(), font)
        .expect("Standardschrift konnte nicht gesetzt werden");
}

fn setup(mut commands: Commands, values: Res<Balancing>) {
    let radius = values.welt.radius_m;
    // Review pixel gates must use the requested physical resolution, not OS DPI.
    // Normal, demo and sandbox windows retain the existing scale behavior.
    let mut resolution: bevy::window::WindowResolution = review_ui::size().into();
    if context.mode() == test_world::Mode::Review {
        resolution = resolution.with_scale_factor_override(1.0);
    }
    fly_camera::spawn_camera(&mut commands, Vec3::Z * (3.0 * radius), Vec3::ZERO);
}
