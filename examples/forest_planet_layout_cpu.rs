//! CPU acceptance of deterministic world-scale woodland layout.
#[path = "../src/forest_planet/layout.rs"]
mod layout;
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
