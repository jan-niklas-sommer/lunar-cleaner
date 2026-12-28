//! CPU acceptance of the actual deterministic world-scale woodland layout,
//! canonical road mesh and authored village support/entry routes. No GPU proof.
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_global_roads.rs"]
mod preview_global_roads;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
fn main() {
    let earth = terrain::ForestTerrain::new(42, 2000.).unwrap();
    let world = layout::ForestLayout::new(&earth, layout::ForestLayoutSettings::default()).unwrap();
    println!(
        "{} villages, {} roads",
        world.villages().len(),
        world.roads().len()
    );
}
