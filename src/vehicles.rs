pub mod drive;
pub mod flame;
pub mod fleet;
pub mod ship;
pub mod transport;

use bevy::prelude::*;

pub struct VehiclePlugins;

impl Plugin for VehiclePlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            fleet::FleetPlugin,
            drive::DrivePlugin,
            transport::TransportPlugin,
            flame::FlameVehiclesPlugin,
            ship::ShipPlugin,
        ));
    }
}
