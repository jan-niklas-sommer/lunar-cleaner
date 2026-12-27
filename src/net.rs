mod depth_sync;
pub(crate) mod mode_sync;
pub mod sync;
pub mod systems;
pub mod transport;
pub mod tunnel;

use bevy::prelude::*;

pub struct NetPlugins;

impl Plugin for NetPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((sync::SyncPlugin, systems::NetSystemsPlugin));
    }
}
