//! CPU-only foundation for ForestSurfaceV1. No gameplay or renderer override.
//! cargo test --example forest_planet_cpu --locked --offline
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;

use bevy::math::DVec3;
use terrain::ForestTerrain;
use thaw::FrostSurface;

const RADIUS: f64 = 2000.0;
const RESOLUTION: u32 = 4096;
fn probe() -> (f64, usize, usize) {
    let earth = ForestTerrain::new(42, RADIUS).unwrap();
    let mut frost = FrostSurface::new(RADIUS, RESOLUTION).unwrap();
    let aim = DVec3::new(1.0, 0.1, 0.99).normalize(); // Near cube-face seam.
    let probes = [aim, DVec3::Y, DVec3::NEG_Y, DVec3::X, DVec3::NEG_Z];
    let before = probes.map(|p| earth.sample(p).unwrap());
    assert_eq!(frost.stored_tiles(), 0);
    assert_eq!(frost.frost_at(aim), Some(255));
    let first = frost.apply_disc(aim, 20.0, 255).unwrap();
    assert!(first.newly_thawed_m2 > 1000.0 && first.newly_thawed_m2 < 1500.0);
    assert_eq!(frost.frost_at(aim), Some(0));
    assert_eq!(frost.frost_at(-aim), Some(255));
    assert!(frost.stored_tiles() > 0);
    let second = frost.apply_disc(aim, 20.0, 255).unwrap();
    assert_eq!(second.newly_thawed_m2, 0.0);
    let restored = FrostSurface::from_snapshot(frost.snapshot()).unwrap();
    assert_eq!(restored.frost_at(aim), Some(0));
    assert_eq!(
        restored.thawed_area_m2().to_bits(),
        frost.thawed_area_m2().to_bits()
    );
    let after = probes.map(|p| earth.sample(p).unwrap());
    assert_eq!(before, after, "fixed Earth cannot move when frost thaws");
    (
        first.newly_thawed_m2,
        frost.stored_tiles() as usize,
        frost.allocated_frost_bytes() as usize,
    )
}
fn main() {
    let (area, tiles, bytes) = probe();
    println!(
        "FOREST_SURFACE_V1 radius={RADIUS} res={RESOLUTION} thawed_m2={area:.3} sparse_tiles={tiles} allocated_frost_bytes={bytes} exact_earth_unchanged=true duplicate_m2=0"
    );
}
#[test]
fn actual_planet_radius_seam_thaw_does_not_move_earth_or_pay_twice() {
    let (_, tiles, bytes) = probe();
    assert!(
        tiles <= 100 && bytes <= 100 * 1024,
        "sparse patch unexpectedly large: {tiles} tiles {bytes} bytes"
    );
}

#[test]
fn full_thaw_leaves_the_fixed_seeded_planet_sampler_bit_identical() {
    for seed in [42, 95, 237] {
        let earth = ForestTerrain::new(seed, RADIUS).unwrap();
        let probes = [
            DVec3::X,
            DVec3::NEG_X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::Z,
            DVec3::NEG_Z,
            DVec3::new(1., 1., 1.).normalize(),
            DVec3::new(-1., 1., -1.).normalize(),
        ];
        let before = probes.map(|p| earth.sample(p).unwrap());
        let mut frost = FrostSurface::new(RADIUS, 32).unwrap();
        frost
            .apply_disc(DVec3::X, RADIUS * std::f64::consts::PI, 255)
            .unwrap();
        assert!((frost.thawed_area_m2() / frost.total_area_m2() - 1.).abs() < 1e-10);
        assert_eq!(before, probes.map(|p| earth.sample(p).unwrap()));
        assert_eq!(frost.allocated_frost_bytes(), 0);
    }
}
