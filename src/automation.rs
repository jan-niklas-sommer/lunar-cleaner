pub mod dispatch;
pub mod drivers;
pub mod robots;
pub mod routes;

use bevy::prelude::*;

pub struct AutomationPlugins;

impl Plugin for AutomationPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            robots::RobotsPlugin,
            drivers::DriversPlugin,
            dispatch::DispatchPlugin,
        ));
    }
}
