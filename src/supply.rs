pub mod trailer;
pub mod gas;
pub mod gas_pulse;
pub mod placement;
pub mod solar;

use bevy::prelude::*;

pub struct SupplyPlugins;

impl Plugin for SupplyPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            placement::PlacementPlugin,
            gas::GasPlugin,
            solar::SolarPlugin,
        ));
    }
}
