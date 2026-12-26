//! CPU-only E91 comparison. Reuses the real PlanetGrid and production sampler.
//! cargo run --locked --features planet-engine-comparison --example planet_compare -- <output-directory>
//! Both providers receive exactly the same world seed, directions and hex paths.
//! The output TSV is for a technical height/edge image; this is not GPU rendering.
#[cfg(not(test))]
mod session {
    pub mod types {
        // Same identifier as session/types.rs. The existing grid implementation
        // is imported verbatim rather than rebuilding the reference hex geometry.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct HexId(pub u32);
    }
}
#[path = "../src/planet/generator.rs"]
mod generator;
#[cfg(not(test))]
#[path = "../src/planet/grid.rs"]
mod grid;
#[cfg(not(test))]
mod probe {
    use super::{generator, grid, session};
    use bevy::{
        math::{DVec2, DVec3},
        prelude::Dir3,
    };
    use bevy_planet_engine::{Body, Preset, SurfaceSampler};
    use std::{
        fs,
        hint::black_box,
        io::{BufWriter, Write},
        path::PathBuf,
        time::Instant,
    };

    use generator::{GeneratorSettings, TerrainGenerator, seed32};
    use grid::PlanetGrid;
    use session::types::HexId;

    const RADIUS: f64 = 2000.0;
    const TARGET_M2: f64 = 10_000.0;
    const WORLD_SEED: u64 = 42;
    const GENERATOR_SEED: u64 = WORLD_SEED; // E91 fixture, no save or decorative seed.
    const AMPLITUDE_M: f64 = 0.03 * RADIUS;
    const SETTINGS: GeneratorSettings = GeneratorSettings {
        relief_frequency: 6.0,
        moisture_frequency: 3.0,
        detail_frequency: 72.0,
        detail_weight: 0.18,
    };
    const N: usize = 180;
    const QUERIES: usize = 50_000;

    fn engine() -> SurfaceSampler {
        let mut world = Preset::Frozen.world(seed32(GENERATOR_SEED) as u32);
        // Keep this public Frozen preset, including its relief, sea level and
        // roughness. Signed bed elevation, not water-clipped visible radius.
        world.profile.water.radius_m = RADIUS as f32;
        world.sampler(Body::Planet)
    }
    fn noise() -> TerrainGenerator {
        TerrainGenerator::new(GENERATOR_SEED, SETTINGS)
    }
    fn engine_m(s: &SurfaceSampler, dir: DVec3) -> f64 {
        let direction = Dir3::new(dir.normalize().as_vec3()).expect("unit direction");
        f64::from(s.site(direction).elevation) * RADIUS
    }
    fn noise_m(s: &TerrainGenerator, dir: DVec3) -> f64 {
        s.sample(dir).relief_unit * AMPLITUDE_M
    }
    fn measure<T>(make: impl Fn() -> T, query: impl Fn(&T, DVec3) -> f64, dirs: &[DVec3]) {
        let mut init = Vec::new();
        for _ in 0..1000 {
            let start = Instant::now();
            black_box(make());
            init.push(start.elapsed().as_nanos());
        }
        init.sort_unstable();
        let sampler = make();
        let mut values = Vec::new();
        let mut sum = 0.0;
        for _ in 0..5 {
            let start = Instant::now();
            for &dir in dirs {
                sum += black_box(query(&sampler, black_box(dir)));
            }
            values.push(start.elapsed().as_nanos() as f64 / dirs.len() as f64);
        }
        values.sort_by(f64::total_cmp);
        println!(
            "init/drop median={} ns p95={} ns, query median={:.1} ns min={:.1} max={:.1} ns checksum={:.8}",
            init[500],
            init[950],
            values[2],
            values[0],
            values[4],
            black_box(sum)
        );
    }

    pub fn run() -> std::io::Result<()> {
        let out = PathBuf::from(std::env::args_os().nth(1).expect("output-directory"));
        fs::create_dir_all(&out)?;
        let start = Instant::now();
        let grid = PlanetGrid::new(RADIUS, TARGET_M2);
        println!(
            "radius={RADIUS} target_m2={TARGET_M2} world_seed={WORLD_SEED} provider_seed32={} hex_count={} grid_init={:.3}ms",
            seed32(GENERATOR_SEED),
            grid.len(),
            start.elapsed().as_secs_f64() * 1000.
        );
        let known = HexId(20);
        let next = grid.neighbors(known)[0];
        let a = grid.center(known);
        let b = grid.center(next);
        let edge = (grid.corners(known)[0] + grid.corners(known)[1]).normalize();
        let (_, north) = grid.basis(known);
        let forward = (b - edge * b.dot(edge)).normalize();
        let across = edge.cross(forward).normalize();
        println!(
            "known_hex={} direction={a:?}, neighbour={} centre={b:?}, shared_edge={edge:?}, camera_forward={forward:?}, cross={across:?}",
            known.0, next.0
        );

        let local_route: Vec<_> = (0..1000)
            .map(|i| (a + (b - a) * (i as f64 / 999.0)).normalize())
            .collect();
        let dirs: Vec<_> = (0..QUERIES)
            .map(|i| {
                if i % 2 == 0 {
                    local_route[i % local_route.len()]
                } else {
                    // Spread around the actual grid centres and their local charts.
                    let id = HexId(((i as u64 * 2621) % grid.len() as u64) as u32);
                    grid.from_local(id, DVec2::new((i % 41) as f64 - 20., (i % 29) as f64 - 14.))
                }
            })
            .collect();

        print!("PlanetEngine 0.1.1: ");
        measure(engine, engine_m, &dirs);
        print!("FastNoiseLite 1.1.1: ");
        measure(noise, noise_m, &dirs);

        let pe = engine();
        let fnl = noise();
        for (name, dir) in [
            ("Known centre", a),
            ("North pole", DVec3::Y),
            ("South pole", DVec3::NEG_Y),
            ("Known shared edge", edge),
        ] {
            assert_eq!(engine_m(&pe, dir), engine_m(&engine(), dir));
            assert_eq!(noise_m(&fnl, dir), noise_m(&noise(), dir));
            println!(
                "{name}: hex={} engine={:.6}m fnl={:.6}m",
                grid.hex_at(dir).0,
                engine_m(&pe, dir),
                noise_m(&fnl, dir)
            );
        }

        // Same physical shared edge, reconstructed independently in both adjacent
        // Lambert charts. Exhaust all edges exactly once, including pentagons.
        let mut max_dir: f64 = 0.0;
        let (mut max_engine, mut max_fnl): (f64, f64) = (0., 0.);
        let mut edges = 0;
        let mut sample_count = 0;
        for id in grid.ids() {
            for (i, &other) in grid.neighbors(id).iter().enumerate() {
                if id >= other {
                    continue;
                }
                edges += 1;
                let ca = grid.corners(id)[i];
                let cb = grid.corners(id)[(i + 1) % grid.corners(id).len()];
                for step in 0..=4 {
                    let d = (ca + (cb - ca) * (step as f64 / 4.)).normalize();
                    let da = grid.from_local(id, grid.to_local(id, d));
                    let db = grid.from_local(other, grid.to_local(other, d));
                    max_dir = max_dir.max(da.distance(db));
                    max_engine = max_engine.max((engine_m(&pe, da) - engine_m(&pe, db)).abs());
                    max_fnl = max_fnl.max((noise_m(&fnl, da) - noise_m(&fnl, db)).abs());
                    sample_count += 1;
                }
            }
        }
        println!(
            "edge_pairs={edges} reconstructed_samples={sample_count} max_dir_delta={max_dir:.9e} max_height_delta_engine_m={max_engine:.9e} fnl_m={max_fnl:.9e}"
        );
        assert!(max_dir < 1e-10);
        assert!(
            max_engine < 0.005 && max_fnl < 0.005,
            "no visible chart seam"
        );

        let mut map = BufWriter::new(fs::File::create(out.join("near-surface.tsv"))?);
        writeln!(map, "x\ty\thex\tengine_m\tfnl_m")?;
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        let mut mean = [0.; 2];
        let mut previous = [[0.; 2]; N];
        let mut max_step: [f64; 2] = [0.; 2];
        // Identical 180m x 180m tangent-camera footprint centred on the shared
        // edge, one metre per pixel; same fixed height scale in the visualization.
        for y in 0..N {
            let mut left = [0.; 2];
            for x in 0..N {
                let dx = x as f64 + 0.5 - N as f64 / 2.;
                let dy = y as f64 + 0.5 - N as f64 / 2.;
                let dir = (edge + (forward * dx + across * dy) / RADIUS).normalize();
                let h = [engine_m(&pe, dir), noise_m(&fnl, dir)];
                for p in 0..2 {
                    min[p] = min[p].min(h[p]);
                    max[p] = max[p].max(h[p]);
                    mean[p] += h[p];
                    if x > 0 {
                        max_step[p] = max_step[p].max((h[p] - left[p]).abs());
                    }
                    if y > 0 {
                        max_step[p] = max_step[p].max((h[p] - previous[x][p]).abs());
                    }
                }
                writeln!(
                    map,
                    "{x}\t{y}\t{}\t{:.9}\t{:.9}",
                    grid.hex_at(dir).0,
                    h[0],
                    h[1]
                )?;
                previous[x] = h;
                left = h;
            }
        }
        println!(
            "map range engine={:.3}..{:.3}m mean={:.3} max_1m_step={:.3}; fnl={:.3}..{:.3}m mean={:.3} max_1m_step={:.3}",
            min[0],
            max[0],
            mean[0] / (N * N) as f64,
            max_step[0],
            min[1],
            max[1],
            mean[1] / (N * N) as f64,
            max_step[1]
        );
        let mut path = BufWriter::new(fs::File::create(out.join("route.tsv"))?);
        writeln!(path, "distance_m\thex\tengine_m\tfnl_m")?;
        let mut transitions = Vec::new();
        let mut last_id = None;
        for d in local_route {
            let id = grid.hex_at(d);
            if last_id != Some(id) {
                transitions.push(id.0);
                last_id = Some(id);
            }
            let distance = a.angle_between(d) * RADIUS;
            writeln!(
                path,
                "{distance:.9}\t{}\t{:.9}\t{:.9}",
                id.0,
                engine_m(&pe, d),
                noise_m(&fnl, d)
            )?;
        }
        println!(
            "route_hex_transitions={transitions:?}, length_m={:.6}",
            a.angle_between(b) * RADIUS
        );
        assert_eq!(transitions, vec![known.0, next.0]);
        // No geometry or renderer-dependent changes. Pole and all 12 pentagons.
        assert!(north.is_finite());
        for id in grid.ids().take(12) {
            let dir = grid.center(id);
            assert!(engine_m(&pe, dir).is_finite());
            assert!(noise_m(&fnl, dir).is_finite());
            assert_eq!(grid.corners(id).len(), 5);
        }
        Ok(())
    }
}
#[cfg(not(test))]
fn main() -> std::io::Result<()> {
    probe::run()
}
