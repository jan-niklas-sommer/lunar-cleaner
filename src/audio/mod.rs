//! Lokaler Audiograph. Erzeugt aus bestätigten Weltobjekten Quellen –
//! keine Audiodaten oder Lautstärkeeinstellungen im Netz.
pub mod engines;
pub mod events;
pub mod ice_layers;
pub mod jetpack;
pub mod menu;
pub mod mixer;
pub mod motion;
mod pcm;
pub mod rewards;
pub mod studio_ambience;
pub mod tools;
pub mod vehicle_mix;
pub mod virtualization;
pub mod world;

use bevy::prelude::*;
use events::{AudioEvents, AudioSet};

pub struct GameAudioPlugin;
impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AudioEvents>()
            .configure_sets(Update, (AudioSet::Collect, AudioSet::Mix).chain())
            .add_plugins((
                mixer::MixerPlugin,
                menu::MenuAudioPlugin,
                tools::ToolAudioPlugin,
                world::WorldAudioPlugin,
                motion::MotionAudioPlugin,
                jetpack::JetpackAudioPlugin,
                rewards::RewardAudioPlugin,
                vehicle_mix::VehicleAudioPlugin,
            ));
    }
}
