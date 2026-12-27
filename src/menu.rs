//! Gemeinsame Menüschicht: Lunex übernimmt die responsive Bildschirmgeometrie;
//! native Bevy-Widgets liefern Text-/Tastatureingabe und barrierearmen Fokus.
pub mod first_steps;
pub mod freeplay_world;
pub mod freeplay_rules;
pub mod heater;
pub mod illustration;
pub mod icon_motion;
pub mod home;
pub mod markers;
pub mod options;
pub mod navigation;
pub(crate) mod world_titles;
pub mod overlay;
pub mod results;
pub mod shop;
pub mod sandbox;
pub mod widgets;
pub mod theme;

use crate::preferences::PreferencesPlugin;
use bevy::prelude::*;
use bevy_lunex::prelude::*;
pub struct MenuPlugin;
impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            UiLunexPlugins,
            PreferencesPlugin,
            widgets::WidgetsPlugin,
            illustration::IllustrationPlugin,
            icon_motion::IconMotionPlugin,
            theme::ThemePlugin,
            home::HomeMenuPlugin,
            first_steps::FirstStepsPlugin,
            freeplay_world::FreeplayWorldPlugin,
            heater::HeaterPlugin,
        ));
        sandbox::install(app);
    }
}
