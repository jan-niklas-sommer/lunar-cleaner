//! Opt-in CPU-Leistungsprobe für denselben Eis- und Uploadpfad wie im Spiel.
//! Keine GPU, kein Netzwerktransport, kein künstliches Schlafen.
use super::*;
use crate::session::types::{Cause, HitShape, RobotId, SurfaceHit, VehicleId};
use std::time::Instant;

fn stats(label: &str, samples: &mut [f64]) {
    samples.sort_by(f64::total_cmp);
    let at = |q: f64| samples[((samples.len() - 1) as f64 * q).ceil() as usize];
    println!(
        "{label}: median={:.3} ms p95={:.3} ms max={:.3} ms",
        at(0.5),
        at(0.95),
        at(1.0)
    );
}

/// 90 Ticks, ein Host und ein Gast in demselben Prozess. Die 28
/// reproduzierbaren Bahnen entsprechen Werkzeugbreite und Tempo von
/// 12 kleinen + 12 großen Robotern, Unimog, Hovercraft und zwei Raumschiffen
/// (eins voll ausgebaut). Es wird nur der gemeinsame Eis-/Darstellungspfad
/// gemessen, nicht Routenentscheidung, Fahrzeugphysik oder Servertransport.
#[test]
#[ignore = "Opt-in-Stresstest: cargo test e30_ice_upload_load -- --ignored --nocapture"]
fn e30_ice_upload_load() {
    load_case(1000.0, 20_000.0, "E30");
}

#[test]
#[ignore = "Opt-in Vergleich: cargo test e90_world_load_compare -- --ignored --nocapture"]
fn e90_world_load_compare() {
    load_case(1000.0, 20_000.0, "E90-alt");
    load_case(2000.0, 10_000.0, "E90-neu");
}

fn load_case(radius: f64, target: f64, label: &str) {
    const TICKS: usize = 90;
    const ROBOTS: usize = 24;
    let start = Instant::now();
    let grid = PlanetGrid::new(radius, target);
    let grid_ms = start.elapsed().as_secs_f64() * 1_000.0;
    println!("{label}: fields={} grid_create_ms={grid_ms:.3}", grid.len());
    let eye = grid.center(HexId(0)) * (grid.radius() + 1.7);
    let mut fields: Vec<_> = grid.ids().collect();
    fields.sort_by(|&a, &b| distance(&grid, eye, a).total_cmp(&distance(&grid, eye, b)));
    let field_count = grid.len();
    let mut reach = 0.0f64;
    for hex in grid.ids() {
        for &corner in grid.corners(hex) {
            reach = reach.max(grid.to_local(hex, corner).length());
        }
    }
    let size = 2 * ((reach / PATCH_M).ceil() as usize + 1).next_multiple_of(2);
    let page_count = (MAX_PAGE_BYTES / (4 * page_words(size)))
        .clamp(1, MAX_PAGES)
        .min(grid.len());

    let mut host = IceWorld::new(&grid, 98.0);
    let mut world = World::new();
    world.insert_resource(IceWorld::new(&grid, 98.0));
    world.insert_resource(grid);
    world.insert_resource(WorldOrigin(eye));
    world.insert_resource(AimedHex::default());
    world.insert_resource(Uploads::default());
    world.spawn((MainCamera, Transform::IDENTITY));
    world.insert_resource(Surface {
        material: Handle::default(),
        fields: AssetId::default(),
        pages_buffer: AssetId::default(),
        cells: AssetId::default(),
        size,
        pages: (0..page_count).map(|_| None).collect(),
        page_of: vec![None; field_count],
        free_slots: (0..SLOTS).rev().collect(),
        waiting: fields.iter().copied().collect(),
        queue: VecDeque::new(),
        far: Vec::new(),
        near: HashMap::new(),
        near_steps: 2,
        aimed: None,
        writes: Vec::new(),
    });

    let mut schedule = Schedule::default();
    schedule.add_systems(update_ice);
    let mut apply_ms = Vec::new();
    let mut replay_ms = Vec::new();
    let mut upload_ms = Vec::new();
    let mut peak_queue = 0;
    let mut peak_bytes = 0;
    let mut total_bytes = 0;
    let mut peak_writes = 0;
    let mut last_hits = Vec::new();
    let mut host_deltas = 0;

    for tick in 0..TICKS {
        let grid = world.resource::<PlanetGrid>();
        let hits: Vec<_> = (0..ROBOTS + 4)
            .map(|i| {
                let (cause, width, speed) = if i < ROBOTS {
                    let (w, s) = if i % 2 == 0 { (1.0, 2.0) } else { (3.0, 4.0) };
                    (Cause::Robot(RobotId(i as u32)), w, s)
                } else {
                    let (w, s) = [(5.0, 8.0), (10.0, 16.0), (20.0, 10.0), (50.0, 20.0)][i - ROBOTS];
                    (Cause::Vehicle(VehicleId((i - ROBOTS) as u32)), w, s)
                };
                let point = |t: usize| {
                    let x = -30.0 + speed * t as f64 / 30.0;
                    grid.from_local(fields[i], DVec2::new(x, 0.0))
                };
                SurfaceHit {
                    cause,
                    shape: HitShape::Lane {
                        from: point(tick),
                        to: point(tick + 1),
                        width_m: width,
                    },
                    thermal: None,
                    max_area_m2: None,
                }
            })
            .collect();

        let start = Instant::now();
        let delta = host.apply(grid, &hits);
        apply_ms.push(start.elapsed().as_secs_f64() * 1_000.0);
        host_deltas += delta.len();
        // Der Host-Renderer würde dieselben Änderungen abholen. Verhindert
        // unbegrenzte Ansammlung von Dirty-Patches nur wegen dieses Testaufbaus.
        host.take_dirty();

        let start = Instant::now();
        world.resource_scope(|world, mut guest: Mut<IceWorld>| {
            guest.replay(world.resource::<PlanetGrid>(), &hits, &delta);
        });
        replay_ms.push(start.elapsed().as_secs_f64() * 1_000.0);

        let start = Instant::now();
        schedule.run(&mut world);
        upload_ms.push(start.elapsed().as_secs_f64() * 1_000.0);
        peak_queue = peak_queue.max(world.resource::<Surface>().queue.len());
        let mut uploads = world.resource_mut::<Uploads>();
        let bytes = uploads
            .writes
            .iter()
            .map(|w| 4 * w.data.len())
            .sum::<usize>();
        peak_bytes = peak_bytes.max(bytes);
        total_bytes += bytes;
        peak_writes = peak_writes.max(uploads.writes.len());
        uploads.writes.clear();
        last_hits = hits;
    }
    let mut drain = 0;
    while !world.resource::<Surface>().queue.is_empty() && drain < 30 {
        schedule.run(&mut world);
        world.resource_mut::<Uploads>().writes.clear();
        drain += 1;
    }

    assert!(
        world.resource::<Surface>().queue.is_empty(),
        "Upload-Rückstau"
    );
    assert_eq!(
        host.encode(),
        world.resource::<IceWorld>().encode(),
        "Host/Gast-Eiszustand muss bitgleich sein",
    );
    let snapshot = host.encode();
    let area = host.total_thawed_m2();
    let grid = world.resource::<PlanetGrid>();
    assert!(
        host.apply(grid, &last_hits).is_empty(),
        "Doppelte Spur darf keine Erträge erzeugen"
    );
    assert_eq!(area, host.total_thawed_m2());
    let mut reconnect = IceWorld::new(grid, 98.0);
    let start = Instant::now();
    reconnect.decode(grid, &snapshot).expect("Snapshot");
    let decode_ms = start.elapsed().as_secs_f64() * 1_000.0;
    assert_eq!(snapshot, reconnect.encode());

    println!(
        "{label}: ticks={TICKS} lanes={} deltas={host_deltas} thawed_m2={area:.3} snapshot_bytes={} snapshot_decode_ms={decode_ms:.3}",
        ROBOTS + 4,
        snapshot.len()
    );
    println!(
        "{label}: queue_peak={peak_queue} drain_frames={drain} upload_bytes_total={total_bytes} upload_peak_bytes={peak_bytes} upload_peak_writes={peak_writes} fixed_buffer_bytes={}",
        4 * (FIELD_HEADER
            + 2 * field_count
            + page_count * page_words(size)
            + SLOTS as usize * SLOT_WORDS),
    );
    stats("host apply", &mut apply_ms);
    stats("guest replay", &mut replay_ms);
    stats("view CPU", &mut upload_ms);
}
