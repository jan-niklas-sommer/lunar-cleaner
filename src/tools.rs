pub mod thermal;
pub mod breath;
pub mod use_tool;

use bevy::prelude::*;

pub struct ToolPlugins;

impl Plugin for ToolPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((use_tool::UseToolPlugin, breath::BreathPlugin));
    }
}
