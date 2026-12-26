pub mod animation;
pub mod early;
pub mod heavy;
pub mod registry;
pub mod terrain;
pub mod transport;
pub mod work;

use bevy::prelude::*;
pub struct ModelsPlugin;
impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(terrain::TerrainPlugin);
        app.add_plugins(early::ToolModelsPlugin);
        app.add_plugins((
            registry::RegistryPlugin,
            transport::TransportModelsPlugin,
            work::WorkModelsPlugin,
        ));
    }
}
