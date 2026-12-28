//! Eisplanet: Fenster, Module und Start. Spielregeln liegen in den Modulen.

// Schnittstellen werden vor ihren Nutzern angelegt; nach E29 entfernen.
#![allow(dead_code, clippy::type_complexity, clippy::too_many_arguments)]

mod audio;
mod automation;
mod balancing;
mod cozy_asset_catalog;
mod cozy_asset_preview;
mod cozy_texture_mips;
mod cozy_blockhouse;
mod cozy_tool_fx;
#[cfg(any(test, all(debug_assertions, feature = "dev-tools")))]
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
#[cfg(test)]
#[path = "../tools/station_authoring/export.rs"]
mod station_authoring_export;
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
        .add_plugins(planet::strategy_camera_runtime::StrategyCameraPlugin)
        .add_plugins(stats::ProductionStatsPlugin)
        .add_plugins(models::ModelsPlugin)
        .add_plugins(cozy_asset_preview::CozyAssetPreviewPlugin)
        .add_plugins(cozy_texture_mips::CozyTextureMipsPlugin)
        .add_plugins(cozy_blockhouse::CozyBlockhousePlugin)
        .add_plugins(menu::MenuPlugin)
        .add_plugins(studio::StudioPlugin {
            gpu_diagnostics: std::env::var_os("EISPLANET_STUDIO_GPU").is_some(),
        })
        .add_plugins(local_presentation::LocalPresentationPlugin)
        .add_plugins(e226_sky_preview::ArtSkyPreviewPlugin)
        .add_plugins(planet::daylight::review::DaylightNativeReviewPlugin)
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
        .add_plugins(cozy_tool_fx::CozyToolFxPlugin)
        .add_systems(Startup, setup);
    use_font_with_umlauts(&mut app);
    review_ui::install(&mut app);
    volume_machine_review::install(&mut app);
    review_midgame::install(&mut app);
    #[cfg(all(debug_assertions, feature = "dev-tools"))]
    dev::install(&mut app);
    if context.mode() == test_world::Mode::Sandbox
        && (std::env::var("EISPLANET_COZY_REVIEW").as_deref() == Ok("1")
            || std::env::var("EISPLANET_COZY_PLAY").as_deref() == Ok("1"))
        && std::env::var("EISPLANET_COZY_REVIEW_SWEEP").as_deref() != Ok("1")
    {
        app.add_systems(Update, start_cozy_asset_sandbox);
    }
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
    fly_camera::spawn_camera(&mut commands, Vec3::Z * (3.0 * radius), Vec3::ZERO);
}

/// Explicit local marked sandbox only. Uses the real existing mode and
/// sandbox authority to unlock all tools and free purchases; no fake ledger
/// or official progress, no changes to regular CLI or existing saves.
#[derive(Resource)]
struct CozyAssetSandboxStartAttempted;

fn start_cozy_asset_sandbox(world: &mut World) {
    if world.contains_resource::<CozyAssetSandboxStartAttempted>()
        || world
            .get_resource::<State<session::GameState>>()
            .map(|s| *s.get())
            != Some(session::GameState::Menu)
        || !matches!(
            world.get_resource::<NextState<session::GameState>>(),
            Some(NextState::Unchanged)
        )
    {
        return;
    }
    let ctx = test_world::for_world(world).clone();
    if ctx.mode() != test_world::Mode::Sandbox || !ctx.is_isolated() {
        return;
    }
    world.insert_resource(CozyAssetSandboxStartAttempted);
    let result =
        session::LocalRoundPlan::prepare_standard_mode(42, session::mode::WorldMode::Sandbox, &ctx)
            .and_then(|plan| plan.install(world, session::Role::Solo));
    match result {
        Ok(()) => info!("COZY_SANDBOX_ROUND_STARTED seed=42 mode=sandbox"),
        Err(error) => error!("COZY_SANDBOX_ROUND_FAILED {error}"),
    }
}
