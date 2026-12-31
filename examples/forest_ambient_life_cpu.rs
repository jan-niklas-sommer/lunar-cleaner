//! E330-E338 headless proof of the living planet: visibility, lifecycle,
//! places on real planets, schedules, wildlife and bird flight.
//!   cargo test --offline --example forest_ambient_life_cpu
//! No window, no GPU, no assets. This is not the native acceptance (E339).
#![allow(dead_code)]
#[path = "../src/forest_planet/ambient_life/core.rs"]
mod ambient_life;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;

fn main() {
    use ambient_life::{models, settings::LifeSettings};
    let settings = LifeSettings::load(std::path::Path::new("assets")).expect("[waldleben]");
    settings.validate().expect("[waldleben]");
    println!("E330_LIFE_CPU settings=ok draft_models={}", models::ENTWURF);
}
