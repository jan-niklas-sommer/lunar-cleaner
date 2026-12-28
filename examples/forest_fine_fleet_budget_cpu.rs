//! E247/E267 CPU probe. cargo run --locked --release --example forest_fine_fleet_budget_cpu
//! Reads live work profiles but always starts a new fine surface. No game save I/O.
//! --sync runs synchronous compatibility calls, --sustain adds held and moving
//! UFO tracks. --long-track checks longer traversals at three orientations.
//! --baseline tolerates explicit work-cap errors on the historical
//! source only (see docs/abnahme/E267-fine-frost.md).
#[allow(dead_code)]
#[path = "../src/forest_planet/preview_economy.rs"]
mod economy;
#[allow(dead_code)]
#[path = "../src/forest_planet/fleet_profiles.rs"]
mod fleet_profiles;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[allow(dead_code)]
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../src/forest_planet/transport.rs"]
mod transport;

use bevy::{math::DVec3, prelude::default};
use serde::Deserialize;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    f64::consts::PI,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};
use thaw::{FINE_FACE_RESOLUTION, FrostSurface};

// Requested live Rust heap, including BTreeMap nodes, cache, witness and delta.
// Single-threaded probe only. No allocator overhead, stack or process RSS.
struct Meter;
#[global_allocator]
static METER: Meter = Meter;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn added(bytes: usize) {
    PEAK.fetch_max(LIVE.fetch_add(bytes, Relaxed) + bytes, Relaxed);
}

// SAFETY: all allocation operations forward the original pointer and layout to
// System. The counters never allocate or dereference any returned pointer.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(p, layout) };
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let next = unsafe { System.realloc(p, layout, size) };
        if !next.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            added(size);
        }
        next
    }
}

#[derive(Deserialize)]
struct Balance {
    welt: World,
}
#[derive(Deserialize)]
struct World {
    radius_m: f64,
}
// Benchmark scheduling only. Work size changes yield points, never heat.
const SLICE: usize = 16;

fn run_disc(
    surface: &mut FrostSurface,
    center: DVec3,
    radius: f64,
    budget: f64,
    work: usize,
    mut report: impl FnMut(f64),
) -> Result<(thaw::ThawDelta, thaw::BeforeTiles), String> {
    let mut start = Instant::now();
    if work == 0 {
        let result = surface.apply_budgeted_disc_with_before(center, radius, budget);
        report(start.elapsed().as_secs_f64() * 1000.);
        return result;
    }
    surface.begin_budgeted_disc_with_before(center, radius, budget)?;
    loop {
        let result = surface.advance_budgeted_disc(work)?;
        report(start.elapsed().as_secs_f64() * 1000.);
        if let Some(done) = result {
            return Ok(done);
        }
        start = Instant::now();
    }
}

fn sample(surface: &mut FrostSurface, label: &str, center: DVec3, radius: f64, budget: f64) -> f64 {
    let work = if std::env::args().any(|a| a == "--sync") {
        0
    } else {
        SLICE
    };
    let mut max_ms = 0.0_f64;
    let mut slices = 0;
    let mut over_ms = 0;
    let start = LIVE.load(Relaxed);
    PEAK.store(start, Relaxed);
    let timer = Instant::now();
    let result = run_disc(surface, center, radius, budget, work, |ms| {
        slices += 1;
        if ms > 1.0 {
            over_ms += 1;
        }
        max_ms = max_ms.max(ms);
    });
    let elapsed = timer.elapsed().as_secs_f64() * 1e3;
    let peak = PEAK.load(Relaxed) - start;
    let (d, before) = match result {
        Ok(receipt) => receipt,
        Err(e) if std::env::args().any(|a| a == "--baseline") && e.contains("work cap") => {
            println!(
                "{label} r={radius:.3}m budget={budget:.9}m2 ms={elapsed:.3} peak_B={peak} rejected={e}"
            );
            return 0.;
        }
        Err(e) => panic!("{label}: {e}"),
    };
    assert_eq!(before.len(), d.changed_tiles.len());
    let area = d.newly_thawed_m2;
    assert!((0.0..=budget).contains(&area));
    let cells = d.changed_cells;
    let tiles = d.changed_tiles.len();
    // Count encoded bytes outside the timed interval, without a second buffer.
    let wire = postcard::experimental::serialized_size(&d).unwrap();
    drop((d, before));
    let retained = LIVE.load(Relaxed) as i64 - start as i64;
    println!(
        "{label} r={radius:.3}m budget={budget:.9}m2 new={area:.9}m2 cells={cells} tiles={tiles} ms={elapsed:.3} slices={slices} max_ms={max_ms:.4} over_1ms={over_ms} peak_B={peak} retained_delta_B={retained} delta_B={wire} stored_tiles={} mixed_B={}",
        surface.stored_tiles(),
        surface.allocated_frost_bytes()
    );
    area
}

fn asset_root() -> PathBuf {
    std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
}

fn saved_area(surface: &FrostSurface, paid: f64) {
    let start = Instant::now();
    let measured = surface.thawed_area_m2();
    let ms = start.elapsed().as_secs_f64() * 1e3;
    let error = (measured - paid).abs();
    let tolerance = (measured.abs() * 2e-12).clamp(1e-10, 1e-4);
    println!(
        "ledger_paid={paid:.12} measured={measured:.12} error={error:.3e} tolerance={tolerance:.3e} reconstruct_ms={ms:.3}"
    );
    assert!(error <= tolerance);
}

fn main() {
    let root = asset_root();
    let world = world_radius();
    let fresh = || FrostSurface::new(world, FINE_FACE_RESOLUTION).unwrap();
    let fleet = fleet_profiles::FleetProfiles::load(&root).expect("waldflotte");
    let dt = fleet.pulse_s;
    println!("face_resolution={FINE_FACE_RESOLUTION} radius_m={world} pulse_s={dt}");
    let economy = economy::ForestEconomy::load(&root, false).unwrap();
    let (breath, _) = economy.server_pulse_profile(0).expect("atem");
    let budget = breath.budget_m2;
    let radius = f64::from(breath.radius_m);
    let mut surface = fresh();
    for label in ["atem", "atem/repeat"] {
        sample(&mut surface, label, DVec3::Y, radius, budget);
    }

    // Dry ground, fixed heading. The actual work controller issues the
    // front fan and only offers the unused area to the main device.
    for p in &fleet.tiers {
        if !p.can_heat() {
            println!("{} transport_only", p.id);
            continue;
        }
        let mut surface = fresh();
        let mut emitter = work::Work {
            altitude_m: p.work_altitude_m,
            ..Default::default()
        };
        let mut paid = 0.;
        let stride = p.work_speed_m_s * dt;
        for (case, distance) in [("fresh", 0.), ("repeat", 0.), ("move", stride)] {
            let dir = step_dir(DVec3::Y, DVec3::X, distance);
            let heading = dir.cross(DVec3::Z).normalize();
            emitter
                .pulse(p, dir, heading, dt, |front, at, radius, limit| {
                    let outlet = if front { "front" } else { "main" };
                    let label = format!("{}/{case}/{outlet}", p.id);
                    let area = sample(&mut surface, &label, at, radius, limit);
                    paid += area;
                    Ok((area > 0.).then_some(work::Contact {
                        area,
                        dir: at,
                        front,
                        radius,
                        ..default()
                    }))
                })
                .unwrap();
            assert!(emitter.last_m2 <= p.area_m2_s() * dt);
        }
        saved_area(&surface, paid);
    }

    let ufo = fleet.tiers.iter().find(|p| p.id == "ufo").unwrap();
    let radius = ufo.width_m / 2.;
    let offer = dt * ufo.area_m2_s();
    let long = std::env::args().any(|a| a == "--long-track");
    if long || std::env::args().any(|a| a == "--sustain") {
        // Long, held and moving pulses, including the last fractional ring.
        let count = (PI * radius * radius / offer).ceil() as usize + 1;
        let cases = if long {
            [
                ("slope-track", DVec3::new(0.66, -0.74, 0.323), true),
                ("edge-track", DVec3::new(1.0, 1.0, 0.002), true),
                ("corner-track", DVec3::ONE, true),
            ]
        } else {
            [
                ("held", DVec3::Y, false),
                ("corner-held", DVec3::ONE, false),
                ("corner-track", DVec3::ONE, true),
            ]
        };
        for (case, p, moving) in cases {
            let p = p.normalize();
            let tangent = p.any_orthonormal_vector();
            let mut s = fresh();
            let mut paid = 0.;
            let count = if long {
                64
            } else if moving {
                count.max(24)
            } else {
                count
            };
            for i in 0..count {
                let arc = if moving {
                    i as f64 * ufo.work_speed_m_s * dt / world
                } else {
                    0.
                };
                let dir = (p * arc.cos() + tangent * arc.sin()).normalize();
                let new = sample(&mut s, &format!("ufo/{case}/{i}"), dir, radius, offer);
                paid += new;
                if moving && (i + 1) % 4 == 0 {
                    saved_area(&s, paid);
                }
                if !moving && i + 1 == count {
                    assert_eq!(new, 0.);
                }
            }
            saved_area(&s, paid);
        }
    }

    for (name, dir) in [
        ("axis", DVec3::Y),
        ("edge", DVec3::X + DVec3::Y),
        ("corner", DVec3::ONE),
    ] {
        if name != "axis" {
            let mut s = fresh();
            let paid = sample(&mut s, &format!("ufo/{name}"), dir, radius, offer);
            saved_area(&s, paid);
        }
        // Saturation stress case, deliberately more heat than one work pulse.
        let mut surface = fresh();
        let full = PI * radius * radius;
        let area = sample(&mut surface, &format!("ufo/{name}/full"), dir, radius, full);
        assert!(area > 0.99 * full);
        saved_area(&surface, area);
        assert_eq!(
            sample(
                &mut surface,
                &format!("ufo/{name}/full/repeat"),
                dir,
                radius,
                full
            ),
            0.
        );
    }
}

#[allow(dead_code)]
#[path = "../src/forest_planet/fleet/work.rs"]
mod work;

use {
    economy::ForestEconomy,
    fleet_profiles::{FleetProfiles, VehicleProfile},
    thaw::ThawDelta,
};

// Work's only render-module input is the authored contact plane in the
// hovercraft GLB. Keep this CPU fixture tied to the source below.
mod art {
    pub(super) const SKIRT_DEPTH: f64 = 0.39;
}

// Work also owns the graphical scene's auto-aim tracker. The fixed-heading
// probe supplies contacts directly and must fail if it ever requests a scan.
mod target {
    #[derive(Debug, Default)]
    pub(super) struct Tracker;
    impl Tracker {
        pub(super) fn advance(
            &mut self,
            _: &mut f64,
            _: &mut f64,
            _: &super::FleetProfiles,
            _: f64,
        ) {
            unreachable!("fixed-heading frost probe cannot query a live 3D scene")
        }
    }
}

// Same helpers as forest_planet_global_play, at the tracked world radius.
fn tangent(v: DVec3, up: DVec3) -> DVec3 {
    (v - up * v.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z))
}

fn step_dir(dir: DVec3, heading: DVec3, metres: f64) -> DVec3 {
    let a = metres / world_radius();
    (dir * a.cos() + tangent(heading, dir) * a.sin()).normalize()
}

fn world_radius() -> f64 {
    static WORLD: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *WORLD.get_or_init(|| {
        let cfg: Balance =
            toml::from_str(&std::fs::read_to_string(asset_root().join("balancing.toml")).unwrap())
                .unwrap();
        cfg.welt.radius_m
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::{
        AuthorizedThaw, CommandId, FrostGuest, FrostHost, GuestResult, HostResult, WorldIdentity,
    };

    #[test]
    fn cpu_fixture_tracks_hovercraft_contact_plane() {
        let source = include_str!("../src/forest_planet/fleet/art.rs");
        let value: f64 = source
            .lines()
            .find_map(|line| line.split_once("const SKIRT_DEPTH: f64 = "))
            .unwrap()
            .1
            .trim_end_matches(';')
            .parse()
            .unwrap();
        assert_eq!(art::SKIRT_DEPTH, value);
    }

    #[test]
    fn actual_fleet_work_and_tool_share_one_fine_ledger() {
        let root = asset_root();
        let fleet = FleetProfiles::load(&root).unwrap();
        let mut economy = ForestEconomy::load(&root, false).unwrap();
        let mut surface = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        let dir = DVec3::Y;
        let heading = DVec3::X;
        let (breath, _) = economy.server_pulse_profile(0).unwrap();
        let first = surface
            .apply_budgeted_disc(dir, breath.radius_m.into(), breath.budget_m2)
            .unwrap();
        economy.record_area(first.newly_thawed_m2);
        let mut paid = first.newly_thawed_m2;
        let mut state = work::Work::default();
        for p in &fleet.tiers {
            state.altitude_m = p.work_altitude_m;
            let old = surface.snapshot();
            state
                .pulse(
                    p,
                    dir,
                    heading,
                    fleet.pulse_s,
                    |front, at, radius, limit| {
                        let Some((contact, delta, before)) = work::ground_disc(
                            &mut surface,
                            &mut economy,
                            front,
                            at,
                            radius,
                            limit,
                        )?
                        else {
                            return Ok(None);
                        };
                        assert_eq!(surface.face_resolution(), FINE_FACE_RESOLUTION);
                        assert_eq!(before.len(), delta.changed_tiles.len());
                        assert_eq!(contact.area.to_bits(), delta.newly_thawed_m2.to_bits());
                        assert_eq!(
                            radius,
                            if front {
                                p.front_fan_m / 2.
                            } else {
                                p.width_m / 2.
                            }
                        );
                        paid += delta.newly_thawed_m2;
                        Ok(Some(contact))
                    },
                )
                .unwrap();
            if p.can_heat() {
                assert!(state.last_m2 > 0. && state.last_m2 <= p.area_m2_s() * fleet.pulse_s);
            } else {
                assert_eq!(state.last_m2, 0.);
                assert_eq!(surface.snapshot(), old);
            }
            assert_eq!(economy.area().to_bits(), paid.to_bits());
        }
        let repeat = surface
            .apply_budgeted_disc(dir, breath.radius_m.into(), breath.budget_m2)
            .unwrap();
        assert_eq!(repeat.newly_thawed_m2, 0.);
        saved_area(&surface, paid);
    }

    fn deliver_delta(
        guest: &mut FrostGuest,
        binding: transport::SessionBinding,
        delta: &replica::ReplicaDelta,
    ) -> usize {
        let packet = transport::HostPacket::Delta(delta.clone());
        let bytes = transport::encode_host(binding, &packet).unwrap();
        let transport::HostPacket::Delta(received) =
            transport::decode_host(binding, &bytes).unwrap()
        else {
            panic!("expected delta")
        };
        assert_eq!(guest.apply(&received).unwrap(), GuestResult::Applied);
        assert_eq!(guest.apply(delta).unwrap(), GuestResult::Duplicate);
        bytes.len()
    }

    fn restart_and_rejoin(
        host: &mut FrostHost,
        guest: &mut FrostGuest,
        binding: transport::SessionBinding,
        last: AuthorizedThaw,
    ) -> Result<usize, transport::WireError> {
        let saved = postcard::to_stdvec(&host.snapshot()).unwrap();
        *host = FrostHost::restore(postcard::from_bytes(&saved).unwrap()).unwrap();
        assert!(matches!(
            host.apply(last).unwrap(),
            HostResult::Duplicate { .. }
        ));
        assert_eq!(guest.surface().snapshot(), host.surface().snapshot());
        let welcome = transport::welcome_packet(host, binding).unwrap();
        let bytes = transport::encode_host(binding, &welcome)?;
        let transport::HostPacket::Welcome(snapshot) =
            transport::decode_host(binding, &bytes).unwrap()
        else {
            panic!("expected welcome")
        };
        *guest = FrostGuest::join(snapshot).unwrap();
        assert_eq!(guest.surface().snapshot(), host.surface().snapshot());
        assert_eq!(guest.area_m2().to_bits(), host.area_m2().to_bits());
        Ok(bytes.len())
    }

    #[test]
    fn fine_fleet_replay_restart_and_duplicate_do_not_pay_twice() {
        let fleet = FleetProfiles::load(&asset_root()).unwrap();
        let p = fleet.tiers.iter().find(|p| p.id == "ufo").unwrap();
        let world = WorldIdentity {
            epoch: 1,
            profile: 247,
        };
        let mut sliced = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        let mut host = FrostHost::new(world, sliced.clone()).unwrap();
        host.authorize_session(1, 1).unwrap();
        let mut guest = FrostGuest::join(host.snapshot()).unwrap();
        let binding = transport::SessionBinding::new(world, 1, 1).unwrap();
        let mut wallet = ForestEconomy::load(&asset_root(), false).unwrap();
        let start = DVec3::new(1., 1., 0.).normalize();
        let moved = step_dir(start, DVec3::Z, p.work_speed_m_s * fleet.pulse_s);
        for (i, center) in [start, start, moved].into_iter().enumerate() {
            let cmd = AuthorizedThaw {
                world,
                id: CommandId {
                    peer: 1,
                    session: 1,
                    sequence: i as u64 + 1,
                },
                center,
                radius_m: p.width_m / 2.,
                budget_m2: p.area_m2_s() * fleet.pulse_s,
            };
            let (d, before) = run_disc(
                &mut sliced,
                center,
                cmd.radius_m,
                cmd.budget_m2,
                [1, 37, 103][i],
                |_| {},
            )
            .unwrap();
            assert!(d.newly_thawed_m2 <= cmd.budget_m2 && d.newly_thawed_m2 > 0.99 * cmd.budget_m2);
            assert!(
                d.changed_tiles
                    .iter()
                    .any(|t| t.state == thaw::FrostTileState::Clear)
            );
            assert_eq!(before.len(), d.changed_tiles.len());
            // Every changed tile must expose *all* old scalars, including
            // untouched cells on the rim and already paid interior pixels.
            let mut cells = 0;
            for tile in &d.changed_tiles {
                let edge = sliced.tile_edge();
                for i in 0..edge * edge {
                    let c = thaw::FrostCell {
                        face: tile.key.face,
                        x: tile.key.x * edge + i % edge,
                        y: tile.key.y * edge + i / edge,
                    };
                    let prior = before.frost_cell(c).unwrap();
                    assert_eq!(Some(prior), guest.surface().frost_cell(c));
                    let after = sliced.frost_cell(c).unwrap();
                    assert!(after <= prior);
                    cells += u64::from(after != prior);
                }
            }
            assert_eq!(cells, d.changed_cells);
            let HostResult::Accepted {
                delta,
                receipt: Some(receipt),
            } = host.apply(cmd).unwrap()
            else {
                panic!()
            };
            assert_eq!(
                postcard::to_stdvec(&d).unwrap(),
                postcard::to_stdvec(&delta.frost).unwrap()
            );
            wallet.record_area(receipt.into_area_m2());
            deliver_delta(&mut guest, binding, &delta);
            assert_eq!(guest.surface().snapshot(), sliced.snapshot());
            assert_eq!(guest.area_m2().to_bits(), wallet.area().to_bits());
            restart_and_rejoin(&mut host, &mut guest, binding, cmd).unwrap();
            assert_eq!(guest.surface().snapshot(), sliced.snapshot());
            saved_area(guest.surface(), wallet.area());
        }
    }

    // Opt in to the long, memory-intensive transport run. These checkpoints
    // straddle the existing welcome-packet limit on the slope-track profile.
    #[test]
    #[ignore = "extended UFO track with near-million-tile rejoin snapshots"]
    fn ufo_long_rejoin_transport_boundary() {
        let fleet = FleetProfiles::load(&asset_root()).unwrap();
        let p = fleet.tiers.iter().find(|p| p.id == "ufo").unwrap();
        let world = WorldIdentity {
            epoch: 1,
            profile: 247,
        };
        let surface = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        let mut host = FrostHost::new(world, surface).unwrap();
        host.authorize_session(1, 1).unwrap();
        let binding = transport::SessionBinding::new(world, 1, 1).unwrap();
        let mut guest = FrostGuest::join(host.snapshot()).unwrap();
        let mut wallet = ForestEconomy::load(&asset_root(), false).unwrap();
        let start = DVec3::new(0.66, -0.74, 0.323).normalize();
        let heading = start.any_orthonormal_vector();
        let mut largest = 0;
        for sequence in 1..=187 {
            let arc = (sequence - 1) as f64 * p.work_speed_m_s * fleet.pulse_s / world_radius();
            let cmd = AuthorizedThaw {
                world,
                id: CommandId {
                    peer: 1,
                    session: 1,
                    sequence,
                },
                center: (start * arc.cos() + heading * arc.sin()).normalize(),
                radius_m: p.width_m / 2.,
                budget_m2: p.area_m2_s() * fleet.pulse_s,
            };
            let (
                HostResult::Accepted {
                    delta,
                    receipt: Some(receipt),
                },
                Some(before),
            ) = host.apply_with_before(cmd).unwrap()
            else {
                panic!("missing paid witness")
            };
            assert_eq!(before.len(), delta.frost.changed_tiles.len());
            wallet.record_area(receipt.into_area_m2());
            largest = largest.max(deliver_delta(&mut guest, binding, &delta));
            assert_eq!(guest.area_m2().to_bits(), wallet.area().to_bits());
            if sequence % 32 == 0 || matches!(sequence, 176 | 186 | 187) {
                let tiles = host.surface().stored_tiles();
                saved_area(host.surface(), wallet.area());
                let result = restart_and_rejoin(&mut host, &mut guest, binding, cmd);
                println!(
                    "pulse={sequence} tiles={tiles} largest_delta_B={largest} welcome_B={result:?}"
                );
                // A later transport extension may also allow the last
                // checkpoint. A rejection before it would be a regression.
                if let Err(error) = result {
                    assert_eq!(sequence, 187);
                    assert_eq!(error, transport::WireError::Oversize);
                }
            }
        }
    }

    #[test]
    fn corner_receipts_partition_and_credit_each_region_once() {
        use receipt_regions::{RegionAccumulator, RegionPartition, RegionTerritory};
        let fleet = FleetProfiles::load(&asset_root()).unwrap();
        let p = fleet.tiers.iter().find(|p| p.id == "ufo").unwrap();
        let mut s = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        let dir = DVec3::ONE.normalize();
        let budget = p.area_m2_s() * fleet.pulse_s;
        // Put a region border inside the first paid disc, across three faces.
        let partition = RegionPartition::from_territories(
            42,
            1,
            &s,
            vec![RegionTerritory {
                id: 1,
                direction: dir,
                radius_m: (budget / PI).sqrt() / 2.,
            }],
        )
        .unwrap();
        let mut regions = RegionAccumulator::new(partition);
        for sequence in 1..=2 {
            let (delta, before) =
                run_disc(&mut s, dir, p.width_m / 2., budget, SLICE, |_| {}).unwrap();
            let start = Instant::now();
            let split = regions
                .partition()
                .partition_delta(&s, &delta, |c| before.frost_cell(c))
                .unwrap();
            println!(
                "partition_only_ms={:.3} cells={}",
                start.elapsed().as_secs_f64() * 1000.,
                delta.changed_cells
            );
            assert_eq!(split.changed_cells(), delta.changed_cells);
            assert_eq!(
                split.canonical_area_m2().to_bits(),
                delta.newly_thawed_m2.to_bits()
            );
            if sequence == 1 {
                assert_eq!(split.regional_areas().count(), 2);
            }
            assert!(
                regions
                    .apply(sequence, split.clone())
                    .unwrap()
                    .progression_receipt
                    .is_some()
            );
            let saved = regions.snapshot();
            regions =
                RegionAccumulator::restore(regions.partition().clone(), saved.clone()).unwrap();
            let duplicate = regions.apply(sequence, split).unwrap();
            assert!(duplicate.replay && duplicate.progression_receipt.is_none());
            assert_eq!(regions.snapshot(), saved);
        }
    }

    #[test]
    fn moving_corner_track_closes_mixed_tiles_within_save_tolerance() {
        // At pulse 20 the four-corner areas cross a floating-point exponent
        // boundary. Summing only the last cells instead of settling each
        // completed tile against its marker used to fail the save check.
        let fleet = FleetProfiles::load(&asset_root()).unwrap();
        let p = fleet.tiers.iter().find(|p| p.id == "ufo").unwrap();
        let start = DVec3::ONE.normalize();
        let heading = start.any_orthonormal_vector();
        let mut s = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        let mut paid = 0.;
        for i in 0..24 {
            let arc = f64::from(i) * p.work_speed_m_s * fleet.pulse_s / world_radius();
            let dir = (start * arc.cos() + heading * arc.sin()).normalize();
            let (d, before) = run_disc(
                &mut s,
                dir,
                p.width_m / 2.,
                p.area_m2_s() * fleet.pulse_s,
                SLICE,
                |_| {},
            )
            .unwrap();
            assert!(d.changed_cells > 0);
            assert_eq!(before.len(), d.changed_tiles.len());
            paid += d.newly_thawed_m2;
            if (i + 1) % 4 == 0 {
                saved_area(&s, paid);
            }
            if i == 19 {
                let wire = postcard::to_stdvec(&s.snapshot()).unwrap();
                s = FrostSurface::from_snapshot(postcard::from_bytes(&wire).unwrap()).unwrap();
                saved_area(&s, paid);
            }
        }
    }

    #[test]
    fn separate_fleet_save_keeps_its_geometry() {
        let mut legacy = FrostSurface::new(world_radius(), 32_768).unwrap();
        let d = legacy.apply_budgeted_disc(DVec3::ONE, 0.5, 0.1).unwrap();
        let bytes = postcard::to_stdvec(&legacy.snapshot()).unwrap();
        let restored = FrostSurface::from_snapshot(postcard::from_bytes(&bytes).unwrap()).unwrap();
        assert_eq!(restored.snapshot(), legacy.snapshot());
        let mut fine = FrostSurface::new(world_radius(), FINE_FACE_RESOLUTION).unwrap();
        assert!(fine.merge_delta(&d).is_err());
        assert_eq!(fine.stored_tiles(), 0);
    }
}
