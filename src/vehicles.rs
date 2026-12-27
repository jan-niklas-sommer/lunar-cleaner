pub mod upgrade_runtime;
pub mod passengers;
pub mod powertrain_parts;
pub mod attachments;
pub mod cockpit;
pub mod recovery;
pub mod drive;
pub mod flame;
pub mod fleet;
pub mod gearbox;
pub mod ship;
pub mod transport;
pub mod terrain_contact;

use bevy::prelude::*;

pub struct VehiclePlugins;

impl Plugin for VehiclePlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            fleet::FleetPlugin,
            gearbox::GearboxPlugin,
            drive::DrivePlugin,
            transport::TransportPlugin,
            flame::FlameVehiclesPlugin,
            ship::ShipPlugin,
            upgrade_runtime::VehicleUpgradeRuntimePlugin,
            recovery::RecoveryRuntimePlugin,
        ));
    }
}
