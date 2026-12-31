use super::*;
use crate::{
    layout::{RoadId, VillageId},
    preview_world_placements::{Footprint, PlacementId, VillageBuildings, WorldBuilding},
    terrain::{ForestTerrainSettings, WaterKind},
};
use bevy::math::DVec2;

// Same E247 test profile as global_movement. Runtime takes its own settings.
fn walking() -> MovementSettings {
    MovementSettings {
        walk_speed_m_s: 3.5,
        sprint_speed_m_s: 6.,
        crouch_speed_m_s: 1.5,
        stand_eye_m: 1.68,
        crouch_eye_m: 0.43,
        stand_body_m: 1.74,
        crouch_body_m: 0.65,
        gravity_m_s2: 9.81,
        jump_speed_m_s: 4.5,
        step_height_m: 0.25,
        max_dt_s: 0.2,
        max_substep_s: 0.025,
        max_substep_distance_m: 0.1,
        max_pitch_rad: 1.35,
        swim: None,
    }
}

fn dry_world() -> ForestTerrain {
    ForestTerrain::with_settings(
        42,
        2000.,
        ForestTerrainSettings {
            broad_amplitude_m: 0.,
            hill_amplitude_m: 0.,
            detail_amplitude_m: 0.,
            ..Default::default()
        },
    )
    .unwrap()
}

fn walk_east(start: DVec3, east: DVec3, metres: f64, terrain: &ForestTerrain) -> DVec3 {
    let (sin, cos) = (metres / terrain.radius_m()).sin_cos();
    start * cos + east * sin
}

#[test]
fn submetre_stops_keep_source_indices_and_order_across_pole_and_cube_seam() {
    let terrain = dry_world();
    let support = WorldSupport::default();
    let settings = walking();
    for (mid, east) in [
        (DVec3::Y, DVec3::X),
        (
            (DVec3::X + DVec3::Z).normalize(),
            (DVec3::X - DVec3::Z).normalize(),
        ),
    ] {
        let at = |m| walk_east(mid, east, m, &terrain);
        let start = at(-0.005);
        let targets = [
            at(0.5),
            at(0.01),
            start,
            at(0.2),
            at(0.01),
            at(31.),
            at(24.),
        ];
        let result = plan(&terrain, &support, &settings, start, &targets);
        assert_eq!(
            result.iter().map(|l| l.target).collect::<Vec<_>>(),
            [1, 3, 0, 6]
        );
        assert!(result.iter().all(|l| l.uncertain && l.via.is_none()));
        for (leg, distance) in result.iter().zip([0.015, 0.19, 0.3, 23.5]) {
            assert!((leg.distance_m - distance).abs() < 1e-8);
        }
        assert_eq!(result, plan(&terrain, &support, &settings, start, &targets));
    }
}

#[test]
fn dry_endpoints_never_bridge_real_water_between_them() {
    // Choose a water level across an actual local dip on this seeded relief.
    // Endpoints alone could not detect the stretch of water in the middle.
    let mut profile = ForestTerrainSettings {
        broad_amplitude_m: 0.,
        hill_amplitude_m: 0.,
        detail_wavelength_m: 8.,
        wetland_height_m: 0.,
        ..Default::default()
    };
    let land = ForestTerrain::with_settings(42, 2000., profile).unwrap();
    let samples: Vec<_> = (0..64)
        .map(|n| {
            land.sample(walk_east(DVec3::Y, DVec3::X, n as f64 * 0.5, &land))
                .unwrap()
        })
        .collect();
    let dip = samples
        .windows(3)
        .find(|p| p[1].elevation_m + 0.005 < p[0].elevation_m.min(p[2].elevation_m))
        .unwrap();
    profile.lake_level_m = (dip[0].elevation_m.min(dip[2].elevation_m) + dip[1].elevation_m) * 0.5;
    let ground = ForestTerrain::with_settings(42, 2000., profile).unwrap();
    let support = WorldSupport::default();
    let (a, b) = (dip[0].direction, dip[2].direction);
    assert!(support.walkable_ground(&ground, a).is_some());
    assert!(support.walkable_ground(&ground, b).is_some());
    assert_eq!(
        ground.sample(dip[1].direction).unwrap().water,
        WaterKind::Lake
    );
    assert_eq!(plan(&land, &support, &walking(), a, &[b]).len(), 1);
    assert!(plan(&ground, &support, &walking(), a, &[b]).is_empty());
}

#[test]
fn rejected_shortcut_never_becomes_an_origin_and_missing_sweeps_stay_tentative() {
    let terrain = dry_world();
    let support = WorldSupport::default();
    let at = |m| walk_east(DVec3::Y, DVec3::X, m, &terrain);
    let settings = walking();
    let targets = [at(0.2), at(-1.), at(-2.), at(-3.)];
    let mut calls = 0;
    let route = plan_with_obstacles(
        &terrain,
        &support,
        &settings,
        at(0.),
        &targets,
        |from, to, height| {
            calls += 1;
            assert_eq!(height, settings.stand_body_m);
            assert!(from.length() > terrain.radius_m());
            assert!(
                from.x < 0.1,
                "attempt used a blocked point as its next origin"
            );
            if (-1.6..-1.4).contains(&to.x) {
                None
            } else {
                Some(to.x >= 0.1)
            }
        },
    );
    assert_eq!(
        route
            .iter()
            .map(|l| (l.target, l.uncertain))
            .collect::<Vec<_>>(),
        [(1, false), (2, true), (3, true)]
    );
    assert!(calls > 3 && calls <= MAX_STEPS * 3);
}

#[test]
fn real_authored_house_blocks_walls_and_permits_only_tested_approach_bends() {
    let terrain = dry_world();
    let center = terrain.ground_position(DVec3::Y).unwrap();
    let point = |x: f64, z: f64| (center + DVec3::new(x, 0., z)).normalize();
    let village = VillageId(0);
    let seed = terrain.seed();
    // A deterministic placement of the actual E246 forester cabin. All
    // walls, door and approach steps come from its original collider data.
    let mut support = WorldSupport::default();
    support
        .load(
            &terrain,
            &VillageBuildings {
                seed,
                village,
                homes: 1,
                outbuilding: false,
                buildings: vec![WorldBuilding {
                    id: PlacementId {
                        seed,
                        village,
                        slot: 0,
                    },
                    model: "villages/haeuser/huette_foerster",
                    direction: DVec3::Y,
                    ground_position: center,
                    front_heading: DVec3::NEG_Z,
                    footprint: Footprint {
                        min: DVec2::new(-2.72, -4.96),
                        max: DVec2::new(3.54, 2.82),
                    },
                    road: RoadId(1),
                    entry_directions: vec![point(-0.45, -6.), point(-0.45, -8.)],
                    foundation_relief_m: 0.,
                }],
            },
        )
        .unwrap();
    let settings = walking();
    let path = &support.buildings().next().unwrap().route;
    let road = path[0];
    let inside = *path.last().unwrap();
    assert_eq!(
        plan(&terrain, &support, &settings, road, &[inside]).len(),
        1
    );
    let too_high = MovementSettings {
        step_height_m: 0.01,
        ..settings
    };
    assert!(plan(&terrain, &support, &too_high, road, &[inside]).is_empty());
    let wall = point(0., 2.6);
    assert!(support.walkable_ground(&terrain, wall).is_none());
    assert!(plan(&terrain, &support, &settings, point(0., 4.), &[wall]).is_empty());
    let (from, to) = (point(-0.95, -7.), point(0.05, -7.));
    let direct = plan(&terrain, &support, &settings, from, &[to]);
    assert_eq!(direct.len(), 1);
    assert!(direct[0].via.is_none());
    // A separate scene obstacle blocks only the short approach. The planner
    // must verify both sections via an existing point, or omit the target.
    let detour = plan_with_obstacles(&terrain, &support, &settings, from, &[to], |_, foot, _| {
        Some((foot.x + 0.45).abs() < 0.1 && (foot.z + 7.).abs() < 0.1)
    });
    assert_eq!(detour.len(), 1);
    assert!(!detour[0].uncertain);
    assert!(detour[0].distance_m > direct[0].distance_m);
    let via = detour[0].via.unwrap();
    assert!(support.buildings().next().unwrap().route.contains(&via));
    assert!(
        (detour[0].distance_m
            - arc(from, via, terrain.radius_m())
            - arc(via, to, terrain.radius_m()))
        .abs()
            < 1e-9
    );
    assert!(
        plan_with_obstacles(&terrain, &support, &settings, from, &[to], |_, foot, _| {
            Some((foot.x + 0.45).abs() < 0.1)
        })
        .is_empty(),
        "a blocked bend must never be shown"
    );
}

#[test]
fn step_budget_is_shared_across_successive_legs_on_seeded_relief() {
    let t = ForestTerrain::new(42, 2000.).unwrap();
    let support = WorldSupport::default();
    let start = [
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        DVec3::NEG_X,
        DVec3::NEG_Y,
        DVec3::NEG_Z,
    ]
    .into_iter()
    .max_by(|a, b| {
        t.ground_radius_m(*a)
            .unwrap()
            .total_cmp(&t.ground_radius_m(*b).unwrap())
    })
    .unwrap();
    let east = start.any_orthonormal_vector();
    let targets = [8., 13.].map(|m| walk_east(start, east, m, &t));
    let mut settings = walking();
    assert_eq!(plan(&t, &support, &settings, start, &targets).len(), 2);
    // Both sections alone fit this finer stepping policy, but their sum
    // exceeds one request's allowance. Never return the second partial leg.
    settings.max_substep_distance_m = 0.01;
    assert_eq!(
        plan(&t, &support, &settings, targets[0], &targets[1..]).len(),
        1
    );
    let limited = plan(&t, &support, &settings, start, &targets);
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].target, 0);
    assert!((limited[0].distance_m - 8.).abs() < 1e-8);
}

#[test]
fn invalid_input_and_budget_exhaustion_never_turn_into_shortened_routes() {
    let t = dry_world();
    let support = WorldSupport::default();
    let bad = DVec3::splat(f64::NAN);
    let mut settings = walking();
    let here = DVec3::Y;
    let there = walk_east(here, DVec3::X, 2., &t);
    assert!(plan(&t, &support, &settings, bad, &[there]).is_empty());
    assert!(
        plan(
            &t,
            &support,
            &settings,
            here,
            &[bad, DVec3::ZERO, -here, here, there * 2.]
        )
        .is_empty()
    );
    let mut many = vec![bad; MAX_TARGETS];
    many.push(there);
    assert!(plan(&t, &support, &settings, here, &many).is_empty());
    settings.max_substep_distance_m = 0.00001;
    assert!(
        plan_with_obstacles(&t, &support, &settings, here, &[there], |_, _, _| panic!(
            "over budget"
        ))
        .is_empty()
    );
    settings.walk_speed_m_s = f64::NAN;
    assert!(plan(&t, &support, &settings, here, &[there]).is_empty());
}

#[test]
fn exact_scene_budget_rejects_unknown_segments_and_never_chains_from_them() {
    let t = dry_world();
    let support = WorldSupport::default();
    let at = |m| walk_east(DVec3::Y, DVec3::X, m, &t);
    let targets = [at(0.2), at(-0.2), at(-0.9)];
    let mut calls = 0;
    let legs = plan_strict_with_budget(&t, &support, &walking(), at(0.), &targets, 8,
        |from, to, _| {
            calls += 1;
            assert!(from.x < 0.1, "unknown candidate became a real origin");
            // Actual missing collision coverage, even if terrain alone is dry.
            if to.x > 0. { None } else { Some(false) }
        });
    assert_eq!(legs.iter().map(|l| l.target).collect::<Vec<_>>(), [1]);
    assert!(!legs[0].uncertain);
    assert!(calls > 0 && calls <= 8 * 3);
    assert!(plan_strict_with_budget(&t, &support, &walking(), at(0.), &targets, 0,
        |_, _, _| panic!("zero budget must not query collision")).is_empty());
}
