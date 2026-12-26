pub mod ice_scanner;
pub mod hud;
pub mod session;

use bevy::prelude::*;

pub struct UiPlugins;

impl Plugin for UiPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((hud::HudPlugin, session::SessionMenuPlugin));
    }
}
