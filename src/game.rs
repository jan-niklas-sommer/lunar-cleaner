pub mod base_hangar;
pub mod home_base;
pub mod home_intro;
pub mod pings;
pub mod progression;
pub mod round;
pub mod station_runtime;
pub mod sandbox;

use bevy::prelude::*;

pub struct GamePlugins;

impl Plugin for GamePlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            round::RoundPlugin,
            progression::ProgressionPlugin,
            pings::PingPlugin,
            home_intro::HomeIntroPlugin,
            station_runtime::StationRuntimePlugin,
            sandbox::SandboxPlugin,
        ));
    }
}

#[cfg(test)] mod volume_balance_tests;

#[cfg(test)] mod industry_playtest;
