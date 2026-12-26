pub mod volume;
pub mod ledger;

use bevy::prelude::*;

pub struct EconomyPlugins;

impl Plugin for EconomyPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((ledger::LedgerPlugin,));
    }
}
