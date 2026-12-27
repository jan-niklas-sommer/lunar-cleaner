pub mod vehicle_customization;
pub mod discoveries;
pub mod animation;
pub mod base_workshop;
pub mod bots;
pub mod early;
pub mod grip;
pub mod heavy;
pub mod home_base;
pub mod instances;
pub mod jetpack;
pub mod player;
pub mod registry;
pub mod supply;
mod tech_finish;
pub mod terrain;
pub mod transport;
pub mod wear;
pub mod work;

use bevy::prelude::*;
pub struct ModelsPlugin;
impl Plugin for ModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            registry::RegistryPlugin,
            instances::InstanceAuditPlugin,
            player::PlayerModelsPlugin,
            bots::BotModelsPlugin,
            transport::TransportModelsPlugin,
            work::WorkModelsPlugin,
            terrain::TerrainPlugin,
            early::ToolModelsPlugin,
            home_base::HomeBaseModelsPlugin,
            jetpack::JetpackModelsPlugin,
            crate::fx::jetpack::JetpackFxPlugin,
            supply::SupplyModelsPlugin,
            tech_finish::TechFinishPlugin,
            wear::WearPlugin,
        ));
        app.add_plugins((vehicle_customization::VehicleCustomizationPlugin,crate::planet::reaction_visual::ReactionVisualPlugin));
    }
}
