use super::*;
use crate::thaw::{
    ClearRun, CompactFrostLimits, CompactFrostSnapshot, FINE_FACE_RESOLUTION, FrostTileSnapshot,
    LARGE_FACE_RESOLUTION, SMALL_FACE_RESOLUTION, ThawDelta, compact_frost_snapshot_version,
};
use std::time::Instant;

// E289's three frozen geometry fixtures, as in E243's profile regression.
const PROFILES: [(f64, u32); 3] = [
    (1_000., SMALL_FACE_RESOLUTION),
    (2_000., FINE_FACE_RESOLUTION),
    (6_250., LARGE_FACE_RESOLUTION),
];

fn settle(scan: &mut GroundScan, surface: &FrostSurface, budget: usize) {
    while !scan.complete() && !scan.limited() {
        let start = scan.visited();
        let reads = scan.cell_reads();
        let n = scan.step(surface, budget).unwrap();
        assert!((1..=budget).contains(&n));
        assert_eq!(scan.visited() - start, n as u64);
        assert!(scan.cell_reads() - reads <= 256 * budget.div_ceil(LEAF_COST) as u64);
    }
    assert!(
        scan.complete(),
        "query unexpectedly limited after {} nodes",
        scan.visited()
    );
    assert_eq!(scan.step(surface, budget).unwrap(), 0);
}

fn scan(surface: &FrostSurface, center: DVec3, radius: f64, budget: usize) -> GroundScan {
    let mut scan = GroundScan::new(surface, center, radius).unwrap();
    settle(&mut scan, surface, budget);
    scan
}

fn invalidate(scan: &mut GroundScan, delta: &ThawDelta) {
    for t in &delta.changed_tiles {
        scan.invalidate(t.key);
    }
}

fn last_leaf(radius: f64, resolution: u32, values: Vec<u8>) -> FrostSurface {
    let side = resolution / 16;
    let end = u64::from(side).pow(2);
    let mut runs = FrostFace::ALL
        .map(|face| ClearRun {
            face,
            start_morton: 0,
            end_morton_exclusive: end,
        })
        .to_vec();
    if end == 1 {
        runs.pop();
    } else {
        runs[5].end_morton_exclusive -= 1;
    }
    let snapshot = CompactFrostSnapshot {
        version: compact_frost_snapshot_version(resolution),
        radius_m: radius,
        face_resolution: resolution,
        clear_runs: runs,
        mixed_tiles: vec![FrostTileSnapshot {
            key: FrostTileKey {
                face: FrostFace::NegZ,
                x: side - 1,
                y: side - 1,
            },
            state: FrostTileState::Mixed(values),
        }],
    };
    FrostSurface::from_compact_snapshot(
        snapshot,
        CompactFrostLimits {
            clear_runs: 6,
            mixed_tiles: 1,
            mixed_bytes: 256,
        },
    )
    .unwrap()
}

fn rows(scan: &GroundScan) -> Vec<(GroundPatch, Vec<GroundDetail>)> {
    scan.patches()
        .map(|p| (*p, scan.details(p.id).copied().collect()))
        .collect()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-10 * b.abs().max(1.), "{a} vs {b}");
}

#[test]
fn rejects_bad_inputs_and_unpairs_foreign_masks() {
    let surface = FrostSurface::new_compact(12., 32).unwrap();
    for center in [DVec3::ZERO, DVec3::NAN, DVec3::splat(f64::INFINITY)] {
        assert!(GroundScan::new(&surface, center, 1.).is_err());
    }
    for radius in [f64::NAN, 0., -1., f64::INFINITY, PI * 12. + 0.01] {
        assert!(GroundScan::new(&surface, DVec3::X, radius).is_err());
    }
    for other in [
        FrostSurface::new(12., 32).unwrap(),
        FrostSurface::new_compact(13., 32).unwrap(),
        FrostSurface::new_compact(12., 64).unwrap(),
    ] {
        let mut s = GroundScan::new(&surface, 3. * DVec3::X, 4.).unwrap();
        assert_eq!(s.center(), DVec3::X);
        assert_eq!(s.radius_m(), 4.);
        assert_eq!(s.step(&surface, 0).unwrap(), 0);
        assert!(!s.complete());
        assert_eq!(s.visited(), 0);
        settle(&mut s, &surface, 1);
        assert!(s.patches().next().is_some());
        assert!(s.step(&other, 2).is_err());
        assert!(s.patches().next().is_none());
        assert!(!s.complete());
    }
}

#[test]
fn exact_cap_matches_all_cells_at_seams_corners_pole_and_beyond_hemisphere() {
    for compact in [false, true] {
        for resolution in [1, 8, 16, 64, 128] {
            let mut frost = if compact {
                FrostSurface::new_compact(20., resolution)
            } else {
                FrostSurface::new(20., resolution)
            }
            .unwrap();
            frost.apply_disc(DVec3::ONE, 3.8, 253).unwrap();
            frost.apply_disc(DVec3::new(1., 1., 0.), 2.9, 255).unwrap();
            frost.apply_disc(DVec3::Y, 5.1, 151).unwrap();
            for (center, radius) in [
                (DVec3::ONE, 2.77),
                (DVec3::Y, 3.04),
                (DVec3::new(1., 1., 0.), 5.207),
                (DVec3::new(-1., 1., -0.8), 32.7),
                (DVec3::new(0.9, -1., 1.), 51.1),
                (DVec3::X, PI * 20.),
            ] {
                let found = scan(&frost, center, radius, 7);
                let mut expected = BTreeMap::<FrostTileKey, (u64, f64)>::new();
                let center = center.normalize();
                for face in FrostFace::ALL {
                    for y in 0..resolution {
                        for x in 0..resolution {
                            let cell = FrostCell { face, x, y };
                            let byte = frost.frost_cell(cell).unwrap();
                            if byte == 0 {
                                continue;
                            }
                            let d = frost.cell_direction(cell).unwrap();
                            let dist =
                                d.cross(center).length().atan2(d.dot(center)) * frost.radius_m();
                            if dist > radius {
                                continue;
                            }
                            let key = FrostTileKey {
                                face,
                                x: x / frost.tile_edge(),
                                y: y / frost.tile_edge(),
                            };
                            let value = expected.entry(found.query.sector(key)).or_default();
                            value.0 += 1;
                            value.1 += frost.cell_area_m2(cell).unwrap() * f64::from(byte) / 255.;
                        }
                    }
                }
                for p in found.patches() {
                    let (count, area) = expected.remove(&p.id).unwrap();
                    assert_eq!(p.cells, count);
                    close(p.area_m2, area);
                    assert!(frost.frost_cell(p.cell).unwrap() > 0);
                    let d = frost.cell_direction(p.cell).unwrap();
                    assert!(
                        d.cross(center).length().atan2(d.dot(center)) * frost.radius_m() <= radius
                    );
                }
                assert!(expected.is_empty());
            }
        }
    }
}

#[test]
fn final_scalar_on_last_morton_tile_across_e289_profiles_and_replica() {
    for (radius, resolution) in PROFILES {
        let mut values = vec![0; 256];
        values[255] = 1;
        let mut surface = last_leaf(radius, resolution, values);
        let before = surface.compact_storage().unwrap();
        let cell = FrostCell {
            face: FrostFace::NegZ,
            x: resolution - 1,
            y: resolution - 1,
        };
        let tiny = surface.cell_area_m2(cell).unwrap() / 255.;
        assert_eq!(
            crate::restscanner::areas::witness(&surface).unwrap(),
            Some(cell)
        );
        let mut replica = surface.clone();
        let begin = Instant::now();
        let mut full = scan(&surface, DVec3::X, PI * radius, 1);
        let elapsed = begin.elapsed();
        assert!(full.visited() <= 80);
        assert_eq!(full.cell_reads(), 256);
        assert_eq!(full.leaf_reads(), 1);
        assert_eq!(full.patches().count(), 1);
        let patch = *full.patches().next().unwrap();
        assert_eq!(patch.cell, cell);
        assert_eq!(patch.cells, 1);
        assert_eq!(patch.area_m2, tiny);
        assert!(patch.partial);
        assert_eq!(full.details(patch.id).next().unwrap().cell, cell);
        assert_eq!(surface.compact_storage().unwrap(), before);
        let direction = surface.cell_direction(cell).unwrap();
        let mut guest = scan(&replica, direction, 32., 1);
        assert_eq!(guest.patches().next().unwrap().cell, cell);
        assert_eq!(guest.patches().next().unwrap().area_m2, tiny);
        let budget = 0.01;
        let breath = (budget / PI).sqrt();
        let d = surface
            .apply_budgeted_disc(direction, breath, budget)
            .unwrap();
        assert_eq!(d.changed_cells, 1);
        assert_eq!(d.changed_tiles.len(), 1);
        close(d.newly_thawed_m2, tiny);
        let first_visits = full.visited();
        invalidate(&mut full, &d);
        assert!(!full.complete());
        assert!(full.patches().next().is_none());
        assert!(full.details(patch.id).next().is_none());
        settle(&mut full, &surface, 1);
        assert!(full.patches().next().is_none());
        assert_eq!(surface.first_compact_uncovered(None), Ok(None));
        assert_eq!(crate::restscanner::areas::witness(&surface).unwrap(), None);
        assert_eq!(guest.patches().count(), 1); // guest still at its confirmed frontier
        replica.merge_delta(&d).unwrap();
        replica.merge_delta(&d).unwrap();
        invalidate(&mut guest, &d);
        settle(&mut guest, &replica, 1);
        assert!(guest.patches().next().is_none());
        let again = surface
            .apply_budgeted_disc(direction, breath, budget)
            .unwrap();
        assert_eq!(again.newly_thawed_m2, 0.);
        assert_eq!(again.changed_cells, 0);
        assert!(again.changed_tiles.is_empty());
        assert_eq!(scan(&surface, DVec3::X, PI * radius, 32).visited(), 6);
        println!(
            "single final scalar: res={resolution} tiles={} nodes={first_visits} reads=256 repair={} residual={tiny:.12}m2 elapsed={elapsed:?}",
            before.clear_tiles + 1,
            full.visited() - first_visits
        );
    }
}

#[test]
fn islands_form_local_components_and_detail_cap_never_truncates_area() {
    let mut v = vec![0; 256];
    for i in (0..256).step_by(2).filter(|i| (i / 16) % 2 == 0) {
        v[i] = 255;
    }
    v[1] = 100;
    v[255] = 1;
    let s = last_leaf(1., 16, v.clone());
    let q = scan(&s, DVec3::NEG_Z, PI, 1);
    let p = *q.patches().next().unwrap();
    assert_eq!(p.cells, 66);
    assert_eq!(
        p.cell,
        FrostCell {
            face: FrostFace::NegZ,
            x: 15,
            y: 15
        }
    );
    let details = q.details(p.id).collect::<Vec<_>>();
    assert_eq!(details.len(), MAX_DETAILS);
    assert!(
        details
            .windows(2)
            .all(|pair| pair[0].area_m2 <= pair[1].area_m2)
    );
    let expected = (0..256)
        .map(|i| {
            s.cell_area_m2(FrostCell {
                face: FrostFace::NegZ,
                x: i % 16,
                y: i / 16,
            })
            .unwrap()
                * f64::from(v[i as usize])
                / 255.
        })
        .sum::<f64>();
    close(p.area_m2, expected);

    // Diagonal cells are distinct islands. Horizontal and vertical contacts
    // are one component even if their byte values differ.
    let mut simple = vec![0; 256];
    for (i, b) in [(0, 1), (1, 3), (16, 2), (18, 200)] {
        simple[i] = b;
    }
    let s = last_leaf(1., 16, simple);
    let q = scan(&s, DVec3::X, PI, 9);
    let p = q.patches().next().unwrap();
    assert_eq!(q.details(p.id).map(|d| d.cells).collect::<Vec<_>>(), [3, 1]);
    close(q.details(p.id).map(|d| d.area_m2).sum(), p.area_m2);
}

#[test]
fn dirty_repair_hides_old_hits_reuses_neighbours_and_matches_fresh_scan() {
    let mut surface = FrostSurface::new_compact(2_000., FINE_FACE_RESOLUTION).unwrap();
    let center = DVec3::new(1., 1., 0.19).normalize();
    let mut live = scan(&surface, center, 7.5, 23);
    let tangent = center.any_orthonormal_vector();
    let id = live.patches().next().unwrap().id;
    let before = live.visited();
    live.invalidate(FrostTileKey {
        face: id.face,
        x: u32::MAX,
        y: u32::MAX,
    });
    assert!(live.complete());
    assert_eq!(live.visited(), before);
    let mut gained = 0.;
    let area0 = live.patches().map(|p| p.area_m2).sum::<f64>();
    for turn in 0..5 {
        let d = (center + tangent * (f64::from(turn) * 0.07 / surface.radius_m())).normalize();
        let delta = surface
            .apply_budgeted_disc(d, (0.01 / PI).sqrt(), 0.01)
            .unwrap();
        assert!(delta.newly_thawed_m2 > 0.);
        gained += delta.newly_thawed_m2;
        let prior = rows(&live);
        let start = live.visited();
        let touched = delta
            .changed_tiles
            .iter()
            .map(|t| live.query.sector(t.key))
            .collect::<std::collections::BTreeSet<_>>();
        invalidate(&mut live, &delta);
        invalidate(&mut live, &delta);
        assert!(!live.complete());
        assert_eq!(
            rows(&live),
            prior
                .into_iter()
                .filter(|(p, _)| !touched.contains(&p.id))
                .collect::<Vec<_>>()
        );
        settle(&mut live, &surface, 3);
        assert!(live.visited() - start <= 100 * touched.len() as u64);
        let fresh = scan(&surface, center, 7.5, 1024);
        assert_eq!(rows(&live), rows(&fresh));
        close(
            area0 - live.patches().map(|p| p.area_m2).sum::<f64>(),
            gained,
        );
        let repeat = surface
            .apply_budgeted_disc(d, (0.01 / PI).sqrt(), 0.01)
            .unwrap();
        assert_eq!(repeat.newly_thawed_m2, 0.);
        invalidate(&mut live, &repeat);
        assert!(live.complete());
    }
}

#[test]
fn invalidation_during_inflight_scan_cannot_publish_stale_block() {
    let mut values = vec![0; 256];
    values[255] = 17;
    values[13] = 255;
    let mut surface = last_leaf(1_000., SMALL_FACE_RESOLUTION, values);
    let mut q = GroundScan::new(&surface, DVec3::X, PI * surface.radius_m()).unwrap();
    while q.active.is_none() && !q.complete() && !q.limited() {
        q.step(&surface, 1).unwrap();
    }
    assert!(q.active.is_some());
    let dir = surface
        .cell_direction(FrostCell {
            face: FrostFace::NegZ,
            x: SMALL_FACE_RESOLUTION - 1,
            y: SMALL_FACE_RESOLUTION - 1,
        })
        .unwrap();
    let delta = surface
        .apply_budgeted_disc(dir, (0.01 / PI).sqrt(), 0.01)
        .unwrap();
    invalidate(&mut q, &delta);
    settle(&mut q, &surface, 1);
    let fresh = scan(&surface, DVec3::X, PI * surface.radius_m(), 512);
    assert_eq!(rows(&q), rows(&fresh));
    assert_eq!(q.patches().next().unwrap().cells, 1);
}

#[test]
fn fully_frozen_world_is_analytic_and_scale_stable() {
    for (radius, resolution) in PROFILES {
        let surface = FrostSurface::new_compact(radius, resolution).unwrap();
        let full = scan(&surface, DVec3::Y, PI * radius, 64);
        assert!(full.visited() < 1000);
        assert_eq!(full.leaf_reads(), 0);
        assert_eq!(
            full.patches().map(|p| p.cells).sum::<u64>(),
            6 * u64::from(resolution).pow(2)
        );
        close(
            full.patches().map(|p| p.area_m2).sum(),
            surface.total_area_m2(),
        );
        assert!(
            full.patches()
                .all(|p| p.span_tiles() == full.span_tiles() && !p.partial)
        );
        assert_eq!(surface.stored_tiles(), 0);
    }
}

#[test]
fn adversarial_fragmentation_stops_with_explicit_incomplete_status() {
    let resolution = LARGE_FACE_RESOLUTION;
    let runs = (0..1u64 << 16)
        .step_by(2)
        .map(|start_morton| ClearRun {
            face: FrostFace::PosX,
            start_morton,
            end_morton_exclusive: start_morton + 1,
        })
        .collect::<Vec<_>>();
    let limit = CompactFrostLimits {
        clear_runs: runs.len(),
        mixed_tiles: 0,
        mixed_bytes: 0,
    };
    let mut surface = FrostSurface::from_compact_snapshot(
        CompactFrostSnapshot {
            version: compact_frost_snapshot_version(resolution),
            radius_m: 6250.,
            face_resolution: resolution,
            clear_runs: runs,
            mixed_tiles: vec![],
        },
        limit,
    )
    .unwrap();
    for edit_in_flight in [false, true] {
        let mut q = GroundScan::new(&surface, DVec3::X, PI * surface.radius_m()).unwrap();
        // +X prioritises the centre of an 8x8 sector grid. Discovery visits
        // the root, three pristine quadrants, then the path to sector (0,0).
        let discovery = 1 + 3 * (1 + 4 + 16) + 3;
        assert_eq!(q.step(&surface, discovery).unwrap(), discovery);
        assert_eq!(q.patches().count(), 3 * 16);
        let job = q.active.as_ref().unwrap();
        assert_eq!(
            job.id,
            FrostTileKey {
                face: FrostFace::PosX,
                x: 0,
                y: 0
            }
        );
        assert_eq!(job.nodes, 0);
        // Alternating clear and pristine tiles have no expensive scalar reads.
        let before_last = MAX_SECTOR_NODES - 1;
        assert_eq!(q.step(&surface, before_last).unwrap(), before_last);
        assert_eq!(q.leaf_reads(), 0);
        assert!(!q.limited());
        if edit_in_flight {
            // Restart the active repair block with a real E243 change. A
            // restart must not buy another sector's worth of traversal.
            let d = surface
                .cell_direction(FrostCell {
                    face: FrostFace::PosX,
                    x: surface.tile_edge(),
                    y: 0,
                })
                .unwrap();
            let delta = surface.apply_disc(d, 1e-6, 1).unwrap();
            assert_eq!(delta.changed_cells, 1);
            invalidate(&mut q, &delta);
            assert!(q.active.as_ref().unwrap().stack.is_empty());
        }
        assert_eq!(q.step(&surface, 128).unwrap(), 1);
        assert!(q.limited());
        assert!(!q.complete());
        assert_eq!(q.active.as_ref().unwrap().nodes, MAX_SECTOR_NODES);
        assert_eq!(q.visited(), (discovery + MAX_SECTOR_NODES) as u64);
        assert_eq!(q.step(&surface, 128).unwrap(), 0);
        println!(
            "fragmentation: dirty={edit_in_flight} discovery={discovery} sector={MAX_SECTOR_NODES} total={}",
            q.visited()
        );
    }
}

#[test]
fn sub_leaf_budgets_progress_during_discovery_and_dirty_repair() {
    let mut surface = FrostSurface::new_compact(20., 64).unwrap();
    surface.apply_disc(DVec3::X, 1.2, 154).unwrap();
    let expected = scan(&surface, DVec3::X, 3., 256);
    assert!(expected.leaf_reads() > 0);
    let mut scans = (1..LEAF_COST)
        .map(|budget| {
            let q = scan(&surface, DVec3::X, 3., budget);
            assert_eq!(rows(&q), rows(&expected));
            (budget, q)
        })
        .collect::<Vec<_>>();
    let delta = surface.apply_disc(DVec3::X, 1.2, 101).unwrap();
    assert!(delta.changed_cells > 0);
    let repaired = scan(&surface, DVec3::X, 3., 256);
    assert_ne!(rows(&expected), rows(&repaired));
    for (budget, q) in &mut scans {
        let before = q.leaf_reads();
        invalidate(q, &delta);
        assert!(!q.complete());
        settle(q, &surface, *budget);
        assert!(q.leaf_reads() > before);
        assert_eq!(rows(q), rows(&repaired));
    }
}

#[test]
fn local_budget_at_thirty_two_metres_on_real_profiles() {
    for (radius, resolution) in PROFILES {
        let mut surface = FrostSurface::new_compact(radius, resolution).unwrap();
        let center = DVec3::ONE.normalize();
        let delta = surface
            .apply_budgeted_disc(center, (0.01 / PI).sqrt(), 0.01)
            .unwrap();
        assert!((0.0099..=0.01).contains(&delta.newly_thawed_m2));
        let begin = Instant::now();
        let mut q = GroundScan::new(&surface, center, 32.).unwrap();
        let mut slices = 0;
        while !q.complete() && !q.limited() {
            let leaves = q.leaf_reads();
            let nodes = q.step(&surface, 512).unwrap();
            assert!((1..=512).contains(&nodes));
            assert!(q.leaf_reads() - leaves <= 64);
            if slices == 0 {
                // The useful local observation is available before the
                // full outer search boundary has been refined.
                let focus = surface.cell_at(center).unwrap();
                let sector = q.query.sector(FrostTileKey {
                    face: focus.face,
                    x: focus.x / surface.tile_edge(),
                    y: focus.y / surface.tile_edge(),
                });
                assert!(q.patches().any(|p| p.id == sector && p.partial));
            }
            slices += 1;
        }
        let elapsed = begin.elapsed();
        assert!(q.complete());
        assert_eq!(q.span_tiles(), 16);
        assert!(q.patches().count() < MAX_SECTORS);
        assert_eq!(
            q.patches()
                .map(|p| p.id.face)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            3
        );
        assert!(q.patches().all(|p| surface.frost_cell(p.cell).unwrap() > 0));
        let area = q.patches().map(|p| p.area_m2).sum::<f64>();
        let expected = PI * (2. * radius * (16. / radius).sin()).powi(2) - delta.newly_thawed_m2;
        // Exact by cell-centre inclusion. Difference from a continuous cap
        // is bounded by the annulus enclosing all straddling chart cells.
        let margin = SQRT_2 * 2. * radius / f64::from(resolution);
        assert!((area - expected).abs() < 4. * PI * 32. * margin);
        let blocks = q.ready.values().map(|r| r.blocks.len()).sum::<usize>();
        let detail_capacity = q
            .ready
            .values()
            .map(|r| {
                r.details.capacity() + r.blocks.iter().map(|p| p.details.capacity()).sum::<usize>()
            })
            .sum::<usize>();
        // Resident key/value and Vec payload only, not allocator or tree
        // node overhead. See complexity contract for the configured limits.
        let payload = size_of::<GroundScan>()
            + q.roots.capacity() * size_of::<ClearSquare>()
            + q.ready.len() * size_of::<(FrostTileKey, Region)>()
            + blocks * size_of::<Summary>()
            + detail_capacity * size_of::<GroundDetail>();
        println!(
            "32m three-face seam: res={resolution} nodes={} leaves={} reads={} cells={} area={area:.7}m2 sectors={} blocks={blocks} resident_payload_bytes={payload} steps512={slices} elapsed={elapsed:?}",
            q.visited(),
            q.leaf_reads(),
            q.cell_reads(),
            q.patches().map(|p| p.cells).sum::<u64>(),
            q.patches().count()
        );
    }
}

#[test]
fn aperture_just_short_of_pi_excludes_antipode() {
    let surface = FrostSurface::new_compact(1., 1).unwrap();
    let q = scan(&surface, DVec3::X, PI - 1e-10, 1);
    assert_eq!(q.patches().count(), 5);
    assert!(q.patches().all(|p| p.cell.face != FrostFace::NegX));
    assert_eq!(scan(&surface, DVec3::X, PI, 1).patches().count(), 6);
    assert_eq!(scan(&surface, DVec3::X, PI * 0.5, 1).patches().count(), 5);
    assert_eq!(
        scan(&surface, DVec3::X, PI * 0.5 - 1e-10, 1)
            .patches()
            .count(),
        1
    );
}

#[test]
fn edit_after_first_block_has_been_read_discards_its_prior_anchor() {
    let mut surface = FrostSurface::new_compact(2_000., FINE_FACE_RESOLUTION).unwrap();
    let cell = FrostCell {
        face: FrostFace::PosX,
        x: FINE_FACE_RESOLUTION / 2 + 8,
        y: FINE_FACE_RESOLUTION / 2 + 8,
    };
    let d = surface.cell_direction(cell).unwrap();
    surface.apply_disc(d, 1e-6, 254).unwrap();
    let mut q = GroundScan::new(&surface, d, 7.).unwrap();
    let key = FrostTileKey {
        face: cell.face,
        x: cell.x / surface.tile_edge(),
        y: cell.y / surface.tile_edge(),
    };
    let id = q.query.sector(key);
    while !q.complete()
        && !q.limited()
        && !q
            .active
            .as_ref()
            .is_some_and(|job| job.id == id && job.repair.blocks[0].cells > 0 && job.block > 0)
    {
        q.step(&surface, 1).unwrap();
    }
    assert_eq!(q.active.as_ref().map(|j| j.id), Some(id));
    let delta = surface
        .apply_budgeted_disc(d, (0.01 / PI).sqrt(), 0.01)
        .unwrap();
    assert_eq!(surface.frost_cell(cell), Some(0));
    invalidate(&mut q, &delta);
    settle(&mut q, &surface, 1);
    assert_eq!(rows(&q), rows(&scan(&surface, d, 7., 512)));
    assert!(q.patches().all(|p| surface.frost_cell(p.cell).unwrap() > 0));
}

#[test]
fn real_overlapping_budgeted_footprints_leave_one_quantum_then_nothing() {
    for (radius, resolution) in PROFILES {
        let mut surface = FrostSurface::new_compact(radius, resolution).unwrap();
        let cell = FrostCell {
            face: FrostFace::PosX,
            x: resolution / 2,
            y: resolution / 2,
        };
        let center = surface.cell_direction(cell).unwrap();
        let up = (DVec3::Y - center * center.y).normalize();
        let right = center.cross(up);
        // Four actual E243 discs cover the neighbours and leave only a
        // partial cell at their junction, with no imported tile fixture.
        let (sin, cos) = (0.30 / radius).sin_cos();
        for axis in [up, -up, right, -right] {
            surface
                .apply_budgeted_disc(center * cos + axis * sin, 0.299, PI * 0.299f64.powi(2))
                .unwrap();
        }
        let mut q = scan(&surface, center, 0.10, 16);
        let b = surface.frost_cell(cell).unwrap();
        assert!(b > 1 && b < FULL_FROST);
        assert_eq!(q.patches().map(|p| p.cells).sum::<u64>(), 1);
        let quantum = surface.cell_area_m2(cell).unwrap() / 255.;
        let breath = (0.01 / PI).sqrt();
        let penultimate = surface
            .apply_budgeted_disc(center, breath, (f64::from(b) - 0.5) * quantum)
            .unwrap();
        invalidate(&mut q, &penultimate);
        settle(&mut q, &surface, 1);
        assert_eq!(surface.frost_cell(cell), Some(1));
        assert_eq!(q.patches().count(), 1);
        let p = *q.patches().next().unwrap();
        assert_eq!(p.cell, cell);
        assert_eq!(p.area_m2, quantum);
        let last = surface.apply_budgeted_disc(center, breath, 0.01).unwrap();
        invalidate(&mut q, &last);
        settle(&mut q, &surface, 1);
        assert!(q.patches().next().is_none());
        assert_eq!(last.changed_cells, 1);
        close(last.newly_thawed_m2, quantum);
        let repeat = surface.apply_budgeted_disc(center, breath, 0.01).unwrap();
        assert!(repeat.changed_tiles.is_empty());
        assert_eq!(repeat.newly_thawed_m2, 0.);
        println!(
            "actual overlapping caps: res={resolution} byte={b}->1->0 last_m2={quantum:.12} repeat_m2=0"
        );
    }
}

#[test]
fn ranked_remnants_exhaust_real_worked_windows_without_crediting_a_clear_repeat() {
    use crate::{
        global_map_adapter::MapPlayerPose,
        preview_economy::ForestEconomy,
        restscanner::{
            objects::ObjectScan,
            session::NODE_BUDGET,
            survey::{List, Order, Source},
        },
    };
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let economy = ForestEconomy::load(&assets, false).unwrap();
    let (pulse, _) = economy
        .server_pulse_profile(economy.selected_index())
        .unwrap();
    let ranges = crate::restscanner::Range::load(&assets).unwrap();
    let pose = MapPlayerPose::new(DVec3::X, DVec3::Y).unwrap();
    let sum = |q: &GroundScan| q.patches().map(|p| p.area_m2).sum::<f64>();
    for ((radius, res), window) in [(PROFILES[0], ranges.near_m), (PROFILES[2], ranges.outer_m)] {
        let start = Instant::now();
        let mut frost = FrostSurface::new_compact(radius, res).unwrap();
        let mut index = scan(&frost, pose.direction, window, NODE_BUDGET);
        let full = sum(&index);
        // QA geometry only. Overlapping budgeted circles nearly cover the
        // area except at the four-way junctions. No edited tiles, synthetic
        // scan rows or "last percent" flag. All reveals go through E243.
        let spacing = 4.16;
        let brush = spacing / SQRT_2 - 0.012;
        let outer = (window / spacing).ceil() as i32 + 1;
        let mut preparatory = 0;
        for i in -outer..outer {
            for j in -outer..outer {
                let x = spacing * (f64::from(i) + 0.5);
                let y = spacing * (f64::from(j) + 0.5);
                if x.hypot(y) > window + brush + 0.1 {
                    continue;
                }
                let dir = DVec3::new(radius, x, y).normalize();
                let delta = frost
                    .apply_budgeted_disc(dir, brush, PI * brush.powi(2))
                    .unwrap();
                invalidate(&mut index, &delta);
                preparatory += 1;
            }
        }
        settle(&mut index, &frost, NODE_BUDGET);
        assert_eq!(
            rows(&index),
            rows(&scan(&frost, pose.direction, window, NODE_BUDGET))
        );
        let rest = sum(&index);
        let cells = index.patches().map(|p| p.cells).sum::<u64>();
        let sectors = index.patches().count();
        assert!(rest > 0. && rest / full < 0.02 && sectors > 1);
        let mut gained = 0.;
        let mut passes = 0;
        let mut peak_repair = 0;
        let mut repeated = 0.;
        let mut attempts = 0;
        let objects = ObjectScan::default();
        while index.patches().next().is_some() {
            let ranked = List::rank(&index, &frost, &objects, pose, Order::Remnants);
            assert!(ranked.settled && !ranked.limited && !ranked.rows.is_empty());
            for row in &ranked.rows {
                let Source::Soil(p) = row.source else {
                    unreachable!()
                };
                assert!(frost.frost_cell(p.cell).is_some_and(|v| v > 0));
            }
            // Only the test fixture follows the first suggestion. Use the
            // real selected tool dimensions, then try the identical point
            // a second time and check the complete authority receipt.
            let aim = ranked.rows[0].dir;
            let prior = sum(&index);
            let work = index.visited();
            let delta = frost
                .apply_budgeted_disc(aim, pulse.radius_m.into(), pulse.budget_m2)
                .unwrap();
            assert!(delta.newly_thawed_m2 > 0. && delta.newly_thawed_m2 <= pulse.budget_m2);
            invalidate(&mut index, &delta);
            settle(&mut index, &frost, NODE_BUDGET);
            close(prior - sum(&index), delta.newly_thawed_m2);
            gained += delta.newly_thawed_m2;
            passes += 1;
            peak_repair = peak_repair.max(index.visited() - work);
            let again = frost
                .apply_budgeted_disc(aim, pulse.radius_m.into(), pulse.budget_m2)
                .unwrap();
            attempts += 1;
            assert_eq!(again.newly_thawed_m2, 0.);
            assert_eq!(again.changed_cells, 0);
            assert!(again.changed_tiles.is_empty());
            repeated += again.newly_thawed_m2;
            assert!(passes <= cells);
        }
        close(rest, gained);
        assert_eq!(repeated, 0.);
        assert!(
            scan(&frost, pose.direction, window, NODE_BUDGET)
                .patches()
                .next()
                .is_none()
        );
        assert!(
            List::rank(&index, &frost, &objects, pose, Order::Remnants)
                .rows
                .is_empty()
        );
        println!(
            "worked window: radius_m={window} res={res} prep={preparatory} initial_m2={full:.9} residual_m2={rest:.12} cells={cells} sectors={sectors} ranked_hits={passes} gained_m2={gained:.12} repeat_hits={attempts} repeat_m2={repeated} peak_repair_nodes={peak_repair} left=0 elapsed={:?}",
            start.elapsed()
        );
    }
}
