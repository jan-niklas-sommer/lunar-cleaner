pub mod avatar;
pub mod controller;

use bevy::prelude::*;

pub struct PlayerPlugins;

impl Plugin for PlayerPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((controller::ControllerPlugin, avatar::AvatarPlugin));
    }
}
