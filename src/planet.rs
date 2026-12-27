pub(crate) mod strategy_camera_runtime;
pub mod discovery_runtime;
pub mod strategy_camera;
pub mod reactions;
pub mod reaction_runtime;
pub mod coast;
pub mod daylight;
pub mod discoveries;
pub mod streaming;
pub mod weather;
pub mod nature_view;
pub mod biomes;
pub mod depth_store;
pub mod excavation;
pub mod generator;
pub mod grid;
pub mod ice;
pub mod overlay;
pub mod patch;
pub mod view;
pub mod relief;
pub mod regrowth;
pub mod strata;
pub mod volume_round;
pub mod smooth_surface;
pub(crate) mod smooth_edit;
pub(crate) mod rim_diagnostics;
pub mod surface_query;
pub mod volume_view;

use bevy::prelude::*;

pub struct PlanetPlugins;

impl Plugin for PlanetPlugins {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ice::IcePlugin,
            view::PlanetViewPlugin,
            overlay::OverlayPlugin,
            nature_view::NatureViewPlugin,
            coast::CoastPlugin,
            discovery_runtime::DiscoveryRuntimePlugin,
        ));
    }
}

#[path="review_scanner.rs"] pub(crate) mod scanner_review;

#[path="review_ice_layers.rs"] pub(crate) mod ice_review;
