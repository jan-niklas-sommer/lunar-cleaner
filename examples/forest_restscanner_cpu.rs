//! CPU regression entry. The playable E247 session is launched with
//! python tools/restscanner/play.py. All imports below are production sources.
#![allow(dead_code, unused_imports)]
#[path = "../src/forest_planet/global_checkpoint.rs"]
mod global_checkpoint;
#[path = "../src/forest_planet/global_coop_adapter.rs"]
mod global_coop_adapter;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_gas_sites.rs"]
mod global_gas_sites;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_map_adapter.rs"]
mod global_map_adapter;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
#[path = "../src/forest_planet/global_session_bridge.rs"]
mod global_session_bridge;
#[path = "../src/forest_planet/global_story_adapter.rs"]
mod global_story_adapter;
#[path = "../src/forest_planet/global_story_settings.rs"]
mod global_story_settings;
#[path = "../src/forest_planet/global_supply.rs"]
mod global_supply;
#[path = "../src/forest_planet/global_tool_presentation.rs"]
mod global_tool_presentation;
#[path = "../src/forest_planet/global_vegetation_caps.rs"]
mod global_vegetation_caps;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_coop.rs"]
mod preview_coop;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_persistence.rs"]
mod preview_persistence;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/restscanner/mod.rs"]
mod restscanner;
#[cfg(test)]
#[path = "../src/forest_planet/restscanner/paged_tests.rs"]
mod paged_restscanner;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/transport.rs"]
mod transport;
#[path = "../src/forest_planet/vegetation_cap_geometry.rs"]
mod vegetation_cap_geometry;

fn main() {
    println!("cargo test --locked --example forest_restscanner_cpu -- restscanner::");
}
