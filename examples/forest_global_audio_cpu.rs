//! E270 standalone focused CPU/ECS mixer harness, no GPU/audio output.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_preview_audio.rs"]
mod global_preview_audio;
#[path = "../src/audio/pcm.rs"]
mod pcm;
#[path = "../src/forest_planet/preview_audio.rs"]
mod preview_audio;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}
