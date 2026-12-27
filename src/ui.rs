pub mod achievement_gallery;
pub mod achievement_runtime;
pub mod coop_gestures;
pub mod hud;
pub mod ice_scanner;
pub mod join_ready;
pub mod locale;
pub mod playtest_feedback;
pub mod production;
pub mod research;
pub mod session;
pub mod status_icons;
pub mod strategy_dispatch;

use bevy::prelude::*;

pub struct UiPlugins;

impl Plugin for UiPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            hud::HudPlugin,
            session::SessionMenuPlugin,
            status_icons::StatusIconsPlugin,
            production::ProductionUiPlugin,
            research::ResearchUiPlugin,
            join_ready::GuestPresentationPlugin,
            achievement_runtime::AchievementRuntimePlugin,
            strategy_dispatch::StrategyDispatchUiPlugin,
        ));
    }
}
