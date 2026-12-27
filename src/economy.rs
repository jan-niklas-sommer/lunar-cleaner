pub mod volume;
pub mod ledger;
pub mod geology_income;
pub mod research;

use bevy::prelude::*;

pub struct EconomyPlugins;

impl Plugin for EconomyPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((ledger::LedgerPlugin,));
    }
}
