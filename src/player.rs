pub mod coop_gestures;
pub mod avatar;
pub mod camera_motion;
pub mod controller;
pub mod jetpack;
pub mod jump;
pub mod locomotion;

use bevy::prelude::*;

pub struct PlayerPlugins;

impl Plugin for PlayerPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            controller::ControllerPlugin,
            avatar::AvatarPlugin,
            jetpack::JetpackPlugin,
        ));
    }
}
