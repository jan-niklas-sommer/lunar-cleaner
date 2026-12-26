pub mod home_base;
pub mod pings;
pub mod progression;
pub mod round;

use bevy::prelude::*;

pub struct GamePlugins;

impl Plugin for GamePlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            round::RoundPlugin,
            progression::ProgressionPlugin,
            pings::PingPlugin,
        ));
    }
}
