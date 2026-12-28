//! CPU-only contracts; no runtime or legacy-save integration implied.
#![allow(dead_code)]
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
fn main() {}
