#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
use bevy::math::DVec3;
use preview_world_support::{GlobalHomebase, WorldSupport};
fn main() {
    for seed in [42, 95, 237] {
        let t = terrain::ForestTerrain::new(seed, 2000.).unwrap();
        let l = layout::ForestLayout::new(&t, layout::ForestLayoutSettings::default()).unwrap();
        let v = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let spawn = (v.direction * 2000. + v.access_heading * 10.).normalize();
        let home = GlobalHomebase::place(&l, &t, spawn).unwrap();
        let mut support = WorldSupport::default();
        support.install_homebase(&t, &home).unwrap();
        for i in 0..=137 {
            let z = -17. + i as f64 * 0.1;
            let y = (-0.1 + i as f64 * 0.029).min(2.8);
            let p = home.frame.to_body(DVec3::new(0., y, z));
            let q = support.walkable_ground(&t, p.normalize()).unwrap();
            assert!(p.distance(q) < 0.065, "{seed} {i} {}", p.distance(q));
        }
        println!("{seed}: {:?}", home.frame.origin);
    }
}
