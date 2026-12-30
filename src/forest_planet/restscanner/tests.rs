use super::*;

#[test]
fn existing_scanner_ranges_are_validated_without_loading_volume() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let range = Range::load(&root).unwrap();
    assert!(range.near_m > 0. && range.outer_m >= range.near_m);
    for invalid in ["0.0", "-1.0", "inf", "nan"] {
        let s = format!(
            "[eisschichten]\nscanner_reichweite_m = {invalid}\nscanner_ader_radius_m = 0.1"
        );
        assert!(
            Range::parse(&s)
                .unwrap_err()
                .contains("scanner_reichweite_m")
        );
    }
    assert!(
        Range::parse("[eisschichten]\nscanner_reichweite_m = 1.0\nscanner_ader_radius_m = 2.0")
            .unwrap_err()
            .contains("scanner_ader_radius_m")
    );
}

use super::{
    areas::{Centre, Scope},
    ground::GroundScan,
    objects::ObjectScan,
    survey::{List, Order, Source, ToolRate, arc_m, direction, relative},
};
use crate::{
    global_map_adapter::MapPlayerPose,
    thaw::{
        FULL_FROST, FrostCell, FrostFace, FrostSurface, FrostTileKey, FrostTileSnapshot,
        FrostTileState,
    },
};
use bevy::math::{DVec2, DVec3};

#[test]
fn no_cost_or_time_is_inferred_from_invalid_rates_or_empty_cells() {
    assert!(ToolRate::new(-1., 1.).is_none());
    assert!(ToolRate::new(1., f64::NAN).is_none());
    assert!(ToolRate::new(1., 0.).is_none());
    let rate = ToolRate::new(0.125, 0.2).unwrap();
    assert_eq!(rate.effort_s(0.), None);
    assert_eq!(rate.effort_s(0.125), Some(0.2));
    assert_eq!(rate.effort_s(0.12500000001), Some(0.4));
    assert_eq!(rate.effort_s(f64::NAN), None);
    assert_eq!(rate.effort_s(f64::INFINITY), None);
    assert_eq!(rate.effort_s(1e-9), Some(0.2));
}

#[test]
fn chart_round_trips_at_poles_across_seams_and_with_remote_pins() {
    for d in [DVec3::X, DVec3::Y, DVec3::NEG_Y, DVec3::ONE.normalize()] {
        let pose = MapPlayerPose::new(d, d.any_orthonormal_vector()).unwrap();
        for other in [d, -d, pose.heading, DVec3::new(3., 4., 5.).normalize()] {
            let view = Centre {
                scope: Scope::Pin,
                point: other,
            }
            .projection(pose)
            .unwrap();
            assert!(view.direction.distance(other) < 1e-13);
            assert!(view.heading.is_normalized() && view.heading.dot(other).abs() < 1e-12);
            for offset in [
                DVec2::ZERO,
                DVec2::new(0., -0.0001),
                DVec2::new(31.3, -4.5),
                DVec2::new(-8., 12.),
            ] {
                let target = direction(view, offset, 6250.);
                assert!(relative(view, target, 6250.).distance(offset) < 1e-9);
            }
        }
    }
}

#[test]
fn strongest_priority_is_not_always_nearest_and_one_sector_has_one_row() {
    let mut snap = FrostSurface::new(1000., 2048).unwrap().snapshot();
    let mut mask = vec![0; 256];
    mask[0] = FULL_FROST;
    mask[15] = 1;
    let key = FrostTileKey {
        face: FrostFace::PosX,
        x: 64,
        y: 64,
    };
    snap.tiles.push(FrostTileSnapshot {
        key,
        state: FrostTileState::Mixed(mask),
    });
    let f = FrostSurface::from_snapshot(snap).unwrap();
    let near = FrostCell {
        face: key.face,
        x: 1024,
        y: 1024,
    };
    let small = FrostCell {
        face: key.face,
        x: 1039,
        y: 1024,
    };
    let pose = MapPlayerPose::new(f.cell_direction(near).unwrap(), DVec3::Y).unwrap();
    let mut scan = GroundScan::new(&f, pose.direction, 19.).unwrap();
    while !scan.complete() {
        assert!(scan.step(&f, 512).unwrap() > 0);
    }
    let before = scan.visited();
    let objects = ObjectScan::default();
    let list = List::rank(&scan, &f, &objects, pose, Order::Remnants);
    let next = List::rank(&scan, &f, &objects, pose, Order::Nearest);
    assert_eq!(list.rows[0].key(), next.rows[0].key());
    let Source::Soil(t) = list.rows[0].source else {
        panic!()
    };
    let Source::Soil(n) = next.rows[0].source else {
        panic!()
    };
    assert_eq!((t.cell, n.cell), (small, near));
    assert_eq!(t.area_m2, f.cell_area_m2(small).unwrap() / 255.);
    assert!(t.sector_m2.is_some_and(|a| a > t.area_m2));
    assert!(next.rows[0].distance_m < 1e-8);
    assert_eq!(
        list.rows
            .iter()
            .filter(|row| row.key() == next.rows[0].key())
            .count(),
        1
    );
    assert!(
        List::rank(&scan, &f, &objects, pose, Order::Objects)
            .rows
            .is_empty()
    );
    assert_eq!(scan.visited(), before);
    assert!(scan.invalidate(key));
    assert!(
        List::rank(&scan, &f, &objects, pose, Order::Remnants)
            .rows
            .iter()
            .all(|row| row.key() != list.rows[0].key())
    );
}

#[test]
fn remote_rank_reports_actor_distance_and_rejects_an_unrelated_dirty_face() {
    let surface = FrostSurface::new_compact(2000., crate::thaw::FINE_FACE_RESOLUTION).unwrap();
    let pose = MapPlayerPose::new(DVec3::X, DVec3::Y).unwrap();
    let mut scan = GroundScan::new(&surface, DVec3::Z, 6.).unwrap();
    while !scan.complete() {
        assert!(scan.step(&surface, 512).unwrap() > 0);
    }
    let not_here = FrostTileKey {
        face: FrostFace::NegZ,
        x: 0,
        y: 0,
    };
    assert!(!scan.invalidate(not_here));
    assert_eq!(scan.step(&surface, 512), Ok(0));
    let local = List::rank(
        &scan,
        &surface,
        &ObjectScan::default(),
        pose,
        Order::Remnants,
    );
    assert!(local.rows.is_empty());
    let areas = List::ground(&scan, &surface, pose, Order::Remnants);
    let remote = areas.combine(
        &scan,
        &surface,
        &ObjectScan::default(),
        pose,
        Order::Remnants,
        false,
    );
    assert!(!remote.rows.is_empty());
    for row in remote.rows {
        assert_eq!(
            row.distance_m,
            arc_m(pose.direction, row.dir, surface.radius_m())
        );
        assert!(row.distance_m > 3000.);
        assert!(arc_m(DVec3::Z, row.dir, surface.radius_m()) <= 6.);
    }
}

#[test]
fn the_loupe_can_aim_across_all_three_faces_and_never_resurrect_a_clear_cell() {
    use super::{
        chart::{SIDE, View},
        page::{DIAMETER, MAP, Page, fit},
    };
    use bevy::math::Vec2;
    use std::collections::BTreeSet;

    let mut surface = FrostSurface::new_compact(2000., crate::thaw::FINE_FACE_RESOLUTION).unwrap();
    let at = DVec3::ONE.normalize();
    let focus = surface.cell_at(at).unwrap();
    let pose = MapPlayerPose::new(at, DVec3::Y).unwrap();
    let view = View::new(pose, 6., &surface, Some((focus, 3))).unwrap();
    let mut scan = GroundScan::new(&surface, at, 0.5).unwrap();
    while !scan.complete() {
        assert!(scan.step(&surface, 128).unwrap() > 0);
    }
    let mut page = Page {
        map: true,
        open: true,
        detail: true,
        chart: true,
        ..Default::default()
    };
    let mut faces = BTreeSet::new();
    let mut selected = List::ground(&scan, &surface, pose, Order::Remnants);
    let initial_sectors = selected.sectors;
    let before = scan.visited();
    for size in [Vec2::new(1280., 720.), Vec2::new(3440., 1440.)] {
        for scale in [0.75, 1., 1.5, 2.] {
            let (origin, z) = fit(size / scale);
            for offset in [DVec3::X, DVec3::Y, DVec3::Z] {
                let d = (at + offset * 0.00005).normalize();
                let cell = surface.cell_at(d).unwrap();
                let center = surface.cell_direction(cell).unwrap();
                let pixel = view.point(center);
                let paper = MAP + (pixel / SIDE as f32 - Vec2::splat(0.5)) * DIAMETER;
                let physical = (origin + z * paper) * scale;
                let under = page.lens_pixel(size / scale, physical / scale).unwrap();
                assert_eq!(view.lens_cell(&surface, under), Some(cell));
                faces.insert(cell.face);
                let id = selected
                    .select_cell(&scan, &surface, pose, cell, true)
                    .unwrap();
                let mut hits = selected.rows.iter().filter(|t| t.key() == id);
                let Source::Soil(site) = hits.next().unwrap().source else {
                    panic!()
                };
                assert!(hits.next().is_none());
                assert_eq!(site.cell, cell);
                assert_eq!(site.exact, Some(FULL_FROST));
                assert_eq!(site.cells, 1);
                assert!((site.area_m2 - surface.cell_area_m2(cell).unwrap()).abs() < 1e-14);
                assert_eq!(selected.sectors, initial_sectors);
            }
        }
    }
    assert_eq!(faces.len(), 3);
    assert_eq!(scan.visited(), before);
    assert!(view.lens_cell(&surface, Vec2::ZERO).is_none());
    assert!(view.lens_cell(&surface, Vec2::NAN).is_none());
    assert!(
        scan.point(&surface, surface.cell_at(-at).unwrap())
            .is_none()
    );
    page.chart = false;
    assert!(page.lens_pixel(Vec2::new(1280., 720.), MAP).is_none());
    let aim = surface.cell_direction(focus).unwrap();
    let delta = surface
        .apply_budgeted_disc(aim, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
        .unwrap();
    assert_eq!(surface.frost_cell(focus), Some(0));
    for tile in &delta.changed_tiles {
        scan.invalidate(tile.key);
    }
    let keep = selected.clone();
    assert!(
        selected
            .select_cell(&scan, &surface, pose, focus, true)
            .is_none()
    );
    while !scan.complete() {
        assert!(scan.step(&surface, 128).unwrap() > 0);
    }
    assert!(
        selected
            .select_cell(&scan, &surface, pose, focus, true)
            .is_none()
    );
    assert_eq!(selected, keep);
    println!("lens: 3 cube faces, 2 viewports x 4 scales, clear aim rejected before/after repair");
}

#[test]
fn pinned_cell_survives_adjacent_and_partial_repairs_without_reusing_sector_work() {
    // Actual E243 discs on a small cap. A second actor can change an
    // adjacent part of the very same tile while the player is using the lens.
    let resolution = crate::thaw::FINE_FACE_RESOLUTION;
    let mut surface = FrostSurface::new_compact(2000., resolution).unwrap();
    let cell = FrostCell {
        face: FrostFace::PosX,
        x: resolution / 2 + 2,
        y: resolution / 2 + 2,
    };
    let adjacent = FrostCell {
        x: cell.x + 10,
        ..cell
    };
    let center = surface.cell_direction(cell).unwrap();
    let pose = MapPlayerPose::new(center, DVec3::Y).unwrap();
    let mut scan = GroundScan::new(&surface, center, 6.).unwrap();
    while !scan.complete() {
        assert!(scan.step(&surface, 512).unwrap() > 0);
    }
    let id = scan.point(&surface, cell).unwrap().0.id;
    let original = scan.point(&surface, cell).unwrap().0.area_m2;
    let key = super::survey::Key::Ground(id);
    let pin = |scan: &GroundScan, surface: &FrostSurface, amount: u8, repaired: bool| {
        let mut list = List::ground(scan, surface, pose, Order::Remnants);
        let sectors = list.sectors;
        let got = list.select_cell(scan, surface, pose, cell, true);
        assert_eq!(list.sectors, sectors);
        if amount == 0 {
            assert_eq!(got, None);
            assert!(
                !list
                    .rows
                    .iter()
                    .any(|t| matches!(t.source,Source::Soil(p) if p.cell == cell))
            );
            return;
        }
        assert_eq!(got, Some(key));
        let mut rows = list.rows.iter().filter(|r| r.key() == key);
        let Source::Soil(p) = rows.next().unwrap().source else {
            panic!()
        };
        assert!(rows.next().is_none());
        assert_eq!((p.cell, p.cells, p.exact), (cell, 1, Some(amount)));
        assert_eq!(p.sector_m2.is_some(), repaired);
        assert_eq!(scan.point(surface, cell).is_some(), repaired);
        let weight = surface.cell_area_m2(cell).unwrap() * f64::from(amount) / 255.;
        assert!((weight - p.area_m2).abs() < 1e-14);
    };
    pin(&scan, &surface, FULL_FROST, true);
    let breath = (0.01 / std::f64::consts::PI).sqrt();
    let other = surface.cell_direction(adjacent).unwrap();
    let delta = surface.apply_budgeted_disc(other, breath, 0.01).unwrap();
    assert_eq!(surface.frost_cell(adjacent), Some(0));
    assert_eq!(surface.frost_cell(cell), Some(FULL_FROST));
    for t in &delta.changed_tiles {
        scan.invalidate(t.key);
    }
    pin(&scan, &surface, FULL_FROST, false);
    assert_eq!(scan.step(&surface, 1).unwrap(), 1);
    pin(&scan, &surface, FULL_FROST, false);
    while !scan.complete() {
        assert!(scan.step(&surface, 128).unwrap() > 0);
    }
    pin(&scan, &surface, FULL_FROST, true);
    assert!(scan.point(&surface, cell).unwrap().0.area_m2 < original);
    // Reduce just the cell at the centre, then remove its last quantum.
    let q = surface.cell_area_m2(cell).unwrap() / 255.;
    for (budget, expected) in [(254.5 * q, 1), (0.01, 0)] {
        let delta = surface.apply_budgeted_disc(center, breath, budget).unwrap();
        assert_eq!(surface.frost_cell(cell), Some(expected));
        for t in &delta.changed_tiles {
            scan.invalidate(t.key);
        }
        pin(&scan, &surface, expected, false);
        while !scan.complete() {
            assert!(scan.step(&surface, 128).unwrap() > 0);
        }
        pin(&scan, &surface, expected, true);
    }
    println!("confirmed pin: adjacent edit retained 255, partial edit retained 1, removed at 0");
}
