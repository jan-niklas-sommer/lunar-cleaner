pub mod bots;
pub mod player;
pub mod registry;
pub mod supply;

use bevy::prelude::*;
pub struct ModelsPlugin;
impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            registry::RegistryPlugin,
            player::PlayerModelsPlugin,
            bots::BotModelsPlugin,
        ));
    }
}
