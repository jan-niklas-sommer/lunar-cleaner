//! CPU-only contracts; no runtime or legacy-save integration implied.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_coop.rs"]
mod preview_coop;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_micro_contour.rs"]
mod preview_micro_contour;
#[path = "../src/forest_planet/preview_persistence.rs"]
mod preview_persistence;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/transport.rs"]
mod transport;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
fn main() {}
