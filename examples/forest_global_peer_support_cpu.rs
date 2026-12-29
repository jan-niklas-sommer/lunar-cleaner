//! E249 real remote host support on the same spherical world, CPU only.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
#[path = "../src/forest_planet/global_peer_support.rs"]
mod global_peer_support;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/transport.rs"]
mod transport;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
fn main() {}
#[cfg(test)]
mod integration {
    use super::*;
    use bevy::math::DVec3;
    use global_movement::MovementSettings;
    use global_peer_movement::{GlobalPeerMovement, HostSpawn, PeerMovementPolicy, SpawnSource, PeerMovementError};
    use global_peer_support::{GlobalPeerSupport, PeerSupportPolicy};
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use replica::WorldIdentity;
    use std::{collections::BTreeSet, sync::Arc};
    use terrain::{ForestTerrain, WaterKind};
    use transport::SessionBinding;
    fn settings() -> MovementSettings {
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
            max_dt_s: 0.20,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.10,
            max_pitch_rad: 1.35,
            swim: None,
        }
    }
    fn world(seed: u64) -> WorldIdentity {
        WorldIdentity {
            epoch: 100 + seed,
            profile: 500 + seed,
        }
    }
    fn binding(seed: u64, peer: u64, session: u64) -> SessionBinding {
        SessionBinding::new(world(seed), peer, session).unwrap()
    }
    fn clear(_: SessionBinding, _: DVec3, _: f64) -> bool {
        false
    }
    fn heading(q: DVec3, towards: DVec3) -> DVec3 {
        (towards - q * towards.dot(q)).normalize()
    }
    fn actual_remote(seed: u64) {
        let t = Arc::new(ForestTerrain::new(seed, 2000.).unwrap());
        let l = Arc::new(ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap());
        let home = *l.villages().iter().find(|v| v.is_homebase).unwrap();
        let far = *l
            .villages()
            .iter()
            .min_by(|a, b| {
                a.direction
                    .dot(home.direction)
                    .total_cmp(&b.direction.dot(home.direction))
            })
            .unwrap();
        let far_distance = far
            .direction
            .cross(home.direction)
            .length()
            .atan2(far.direction.dot(home.direction))
            * 2000.;
        assert!(
            far_distance > 3000.,
            "actual remote village must be far from local home"
        );
        let placed = place_village(&l, &t, far.id).unwrap();
        let mut reference = WorldSupport::default();
        reference.load_for_layout(&t, &l, &placed).unwrap();
        let room = reference
            .buildings()
            .max_by(|a, b| {
                let delta = |b: &preview_world_support::SupportedBuilding| {
                    let q = *b.route.last().unwrap();
                    reference.support_radius(&t, q).unwrap() - t.ground_radius_m(q).unwrap()
                };
                delta(a).total_cmp(&delta(b))
            })
            .unwrap();
        let q = *room.route.last().unwrap();
        let floor = reference.walkable_ground(&t, q).unwrap();
        let bare = t.ground_radius_m(q).unwrap();
        assert!(
            floor.length() - bare > 0.05,
            "need real raised interior where empty support would be wrong"
        );
        let saved_id = room.id;
        let saved_frame = room.frame;
        let saved_approach = room.approach.clone();
        let remote_spawn = HostSpawn {
            direction: q,
            heading: heading(q, room.route[room.route.len() - 2]),
            pitch: 0.,
        };
        let home_spawn = HostSpawn {
            direction: home.direction,
            heading: home.access_heading,
            pitch: 0.,
        };
        let mut movement =
            GlobalPeerMovement::new(world(seed), &t, settings(), PeerMovementPolicy::default())
                .unwrap();
        let mut support = GlobalPeerSupport::new(
            world(seed),
            t.clone(),
            l.clone(),
            PeerSupportPolicy::default(),
        )
        .unwrap();
        let a = binding(seed, 2, 1);
        let b = binding(seed, 3, 1);
        let join_a = movement
            .connect(
                a,
                &t,
                support.prepare_connect(a, home_spawn).unwrap(),
                home_spawn,
                clear,
            )
            .unwrap();
        support.finish_connect(a, &movement).unwrap();
        assert_eq!(join_a.source, SpawnSource::Fresh);
        assert_eq!(support.village_ids().collect::<Vec<_>>(), vec![home.id]);
        let join_b = movement
            .connect(
                b,
                &t,
                support.prepare_connect(b, remote_spawn).unwrap(),
                remote_spawn,
                clear,
            )
            .unwrap();
        assert_eq!(join_b.source, SpawnSource::Fresh);
        assert!(join_b.snapshot.foot_body.distance(floor) < 1e-6);
        support.finish_connect(b, &movement).unwrap();
        assert_eq!(
            support.village_ids().collect::<BTreeSet<_>>(),
            [home.id, far.id].into_iter().collect()
        );
        assert_eq!(support.stats().resident_buildings, 8);
        assert!(support.support_for(&movement, a, q).is_err());
        let union = support.support_for(&movement, b, q).unwrap();
        let build = union.buildings().find(|x| x.id == saved_id).unwrap();
        assert_eq!(build.frame, saved_frame);
        assert_eq!(build.approach, saved_approach);
        // Actual stable road endpoints and every real portal/approach/interior
        // sample from the authored village, not a fabricated remote collider.
        for p in &placed.buildings {
            let terminus = *p.entry_directions.last().unwrap();
            let road = l.road_proximity(p.road, terminus).unwrap();
            assert!(road.centerline_distance_m <= road.half_width_m + 0.02);
        }
        let mut samples = 0;
        let mut max_step = 0f64;
        for building in union.village(far.id).unwrap() {
            for seg in building.route.windows(2) {
                let n = (seg[0].distance(seg[1]) * 2000. / 0.05).ceil().max(1.) as usize;
                let mut prev: Option<f64> = None;
                for i in 0..=n {
                    let d = seg[0].lerp(seg[1], i as f64 / n as f64).normalize();
                    let p = union
                        .walkable_ground(&t, d)
                        .expect("actual remote portal must be walkable");
                    assert_eq!(t.sample(d).unwrap().water, WaterKind::Dry);
                    assert!(p.distance(reference.walkable_ground(&t, d).unwrap()) < 1e-6);
                    if let Some(old) = prev {
                        let step: f64 = (p.length() - old).abs();
                        max_step = max_step.max(step);
                        assert!(step <= 0.25 + 1e-8);
                    }
                    prev = Some(p.length());
                    samples += 1;
                }
            }
        }
        // Compare an actual wall/door collision candidate with missing support.
        let mut wall = false;
        for x in -24..=24 {
            for z in -24..=24 {
                let foot = build
                    .frame
                    .to_body(DVec3::new(x as f64 * 0.2, 0.2, z as f64 * 0.2));
                if union.blocked(foot) && !WorldSupport::default().blocked(foot) {
                    wall = true;
                    break;
                }
            }
            if wall {
                break;
            }
        }
        assert!(
            wall,
            "remote authored walls must block where empty world would not"
        );
        let before = support.stats();
        let ticks = movement
            .tick(&t, support.refresh(&movement).unwrap(), 1, 0.10, clear)
            .unwrap();
        assert_eq!(ticks.len(), 2);
        let indoor = ticks.iter().find(|x| x.snapshot.binding == b).unwrap();
        assert!(indoor.snapshot.grounded && indoor.snapshot.foot_body.distance(floor) < 1e-6);
        support.refresh(&movement).unwrap();
        assert_eq!(support.stats(), before);
        // An overlapping third observer does not duplicate village geometry;
        // cancel of unsuccessful prepared join keeps the exact current union.
        let c = binding(seed, 4, 1);
        support.prepare_connect(c, remote_spawn).unwrap();
        assert_eq!(support.stats().resident_buildings, 8);
        support.cancel_connect(c).unwrap();
        assert_eq!(support.stats(), before);
        // Disconnect eviction and actual rejoin to a raised, far-away retained
        // checkpoint while host fallback is on the other hemisphere.
        movement.disconnect(b).unwrap();
        support.disconnect(b).unwrap();
        assert_eq!(support.village_ids().collect::<Vec<_>>(), vec![home.id]);
        assert!(support.support_for(&movement, b, q).is_err());
        assert!(support.disconnect(b).is_err());
        let b2 = binding(seed, 3, 2);
        let joined = movement
            .connect(
                b2,
                &t,
                support.prepare_connect(b2, home_spawn).unwrap(),
                home_spawn,
                clear,
            )
            .unwrap();
        assert_eq!(joined.source, SpawnSource::RetainedGroundedCheckpoint);
        assert!(joined.snapshot.foot_body.distance(floor) < 1e-6);
        support.finish_connect(b2, &movement).unwrap();
        assert!(support.disconnect(b).is_err());
        assert!(support.prepare_connect(b, home_spawn).is_err());
        let loaded = support
            .support_for(&movement, b2, q)
            .unwrap()
            .buildings()
            .find(|x| x.id == saved_id)
            .unwrap();
        assert_eq!(loaded.frame, saved_frame);
        assert_eq!(loaded.approach, saved_approach);
        movement.disconnect(a).unwrap();
        support.disconnect(a).unwrap();
        assert_eq!(support.village_ids().collect::<Vec<_>>(), vec![far.id]);
        // A genuine wet fallback is rejected by canonical movement; candidate
        // support staging may not falsely make a lake/shore into dry Earth.
        let wet = (0..60)
            .flat_map(|i| {
                (0..120).map(move |j| {
                    let a = std::f64::consts::PI * (i as f64 + 0.5) / 60.;
                    let b = 2. * std::f64::consts::PI * j as f64 / 120.;
                    DVec3::new(a.sin() * b.cos(), a.cos(), a.sin() * b.sin())
                })
            })
            .find(|q| t.sample(*q).unwrap().water != WaterKind::Dry)
            .unwrap();
        let wet_spawn = HostSpawn {
            direction: wet,
            heading: heading(wet, DVec3::X),
            pitch: 0.,
        };
        let c = binding(seed, 4, 2);
        let prepared = support.prepare_connect(c, wet_spawn).unwrap();
        assert!(prepared.walkable_ground(&t, wet).is_none());
        assert!(movement.connect(c, &t, prepared, wet_spawn, clear).is_err());
        support.cancel_connect(c).unwrap();
        assert_eq!(support.village_ids().collect::<Vec<_>>(), vec![far.id]);
        movement.disconnect(b2).unwrap();
        support.disconnect(b2).unwrap();
        assert_eq!(support.stats().resident_villages, 0);
        assert_eq!(support.stats().resident_buildings, 0);
        assert_eq!(support.stats().active_observers, 0);
        support.clear();
        assert_eq!(support.stats().pending_joins, 0);
        println!(
            "E249_REMOTE_SUPPORT seed={seed} distance_m={far_distance:.3} raised_floor_m={:.6} portal_samples={samples} max_step_m={max_step:.6} stable_id={saved_id:?} loaded={} unloaded={}",
            floor.length() - bare,
            support.stats().total_loaded,
            support.stats().total_unloaded
        );
    }
    #[test]
    fn actual_far_remote_support_seed42() {
        actual_remote(42)
    }
    #[test]
    fn actual_far_remote_support_seed95() {
        actual_remote(95)
    }
    #[test]
    fn reject_foreign_profile_and_budget_before_mutation() {
        let t = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let l = Arc::new(ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap());
        let mut foreign_settings = t.settings();
        foreign_settings.moisture_wavelength_m *= 1.1;
        let foreign = Arc::new(ForestTerrain::with_settings(42, 2000., foreign_settings).unwrap());
        assert!(
            GlobalPeerSupport::new(world(42), foreign, l.clone(), PeerSupportPolicy::default())
                .is_err()
        );
        let home = *l.villages().iter().find(|v| v.is_homebase).unwrap();
        let spawn = HostSpawn {
            direction: home.direction,
            heading: home.access_heading,
            pitch: 0.,
        };
        let mut p = PeerSupportPolicy::default();
        p.max_active_peers = 1;
        p.max_known_peers = 1;
        let mut s = GlobalPeerSupport::new(world(42), t.clone(), l.clone(), p).unwrap();
        let mut movement =
            GlobalPeerMovement::new(world(42), &t, settings(), PeerMovementPolicy::default())
                .unwrap();
        let b = binding(42, 2, 1);
        assert!(s.prepare_connect(binding(95, 2, 1), spawn).is_err());
        assert!(
            s.prepare_connect(
                b,
                HostSpawn {
                    direction: DVec3::splat(f64::NAN),
                    ..spawn
                }
            )
            .is_err()
        );
        assert_eq!(s.stats().resident_villages, 0);
        movement
            .connect(b, &t, s.prepare_connect(b, spawn).unwrap(), spawn, clear)
            .unwrap();
        s.finish_connect(b, &movement).unwrap();
        let before = s.stats();
        assert!(s.prepare_connect(binding(42, 3, 1), spawn).is_err());
        assert_eq!(s.stats(), before);
        assert!(s.refresh(&movement).is_ok());
        assert!(s.support_for(&movement, b, -home.direction).is_err());
        assert!(s.support_for(&movement, b, home.direction).is_ok());
    }
    #[test]
    fn actual_bound_owner_frame_rejects_foreign_source_unknown_sweep_and_stale_pose(){
        let t=Arc::new(ForestTerrain::new(42,2000.).unwrap());
        let l=Arc::new(ForestLayout::new(&t,ForestLayoutSettings::default()).unwrap());
        let home=*l.villages().iter().find(|v|v.is_homebase).unwrap();
        let spawn=HostSpawn{direction:home.direction,heading:home.access_heading,pitch:0.};
        let b=binding(42,2,1);
        let mut movement=GlobalPeerMovement::new(world(42),&t,settings(),PeerMovementPolicy::default()).unwrap();
        let mut support=GlobalPeerSupport::new_bound(world(42),t.clone(),l.clone(),PeerSupportPolicy::default(),&movement).unwrap();
        assert!(support.matches_actual_source(world(42),&t,&l,&movement));
        let foreign=GlobalPeerMovement::new(world(42),&t,settings(),PeerMovementPolicy::default()).unwrap();
        assert!(!support.matches_actual_source(world(42),&t,&l,&foreign));
        assert!(support.prepare_authenticated_connect(&foreign,world(42),&t,&l,b,spawn).is_err());
        let separate=ForestTerrain::new(42,2000.).unwrap();
        assert!(!support.matches_actual_source(world(42),&separate,&l,&movement));
        let prepared=support.prepare_authenticated_connect(&movement,world(42),&t,&l,b,spawn).unwrap();
        movement.connect(b,&t,prepared,spawn,clear).unwrap();
        support.finish_connect(b,&movement).unwrap();
        let before=movement.snapshot(b).unwrap();
        let old_checkpoint=movement.support_read(b).unwrap().retained();
        assert_eq!(old_checkpoint.direction(),before.direction);
        assert!(support.simulate_verified_frame(&mut movement,world(42),&t,&l,1,0.10,
            |_,_,_,_|Err(PeerMovementError::Simulation("actual original external blocker coverage unknown"))).is_err());
        assert_eq!(movement.last_tick(),None);
        assert_eq!(movement.snapshot(b).unwrap(),before);
        support.simulate_verified_frame(&mut movement,world(42),&t,&l,1,0.10,|_,_,_,_|Ok(false)).unwrap();
        assert_eq!(movement.last_tick(),Some(1));
        assert!(support.support_for(&movement,b,home.direction).is_ok());
        // A genuine new neutral owner poll advances the owner tick but not the
        // simulated pose. Old support must still be rejected until refreshed.
        movement.tick(&t,support.refresh(&movement).unwrap(),2,0.,clear).unwrap();
        assert!(support.support_for(&movement,b,home.direction).is_err());
        support.refresh(&movement).unwrap();
        assert!(support.support_for(&movement,b,home.direction).is_ok());
        support.disconnect_authenticated(&mut movement,world(42),&t,&l,b).unwrap();
        let b2=binding(42,2,2);
        let retained=movement.support_checkpoint_for_reconnect(b2).unwrap().unwrap();
        assert_eq!(retained.binding(),b);
        let prepared=support.prepare_authenticated_connect(&movement,world(42),&t,&l,b2,spawn).unwrap();
        movement.connect(b2,&t,prepared,spawn,clear).unwrap();
        support.finish_connect(b2,&movement).unwrap();
        assert!(support.support_for(&movement,b2,home.direction).is_ok());
        assert!(support.support_for(&movement,b,home.direction).is_err());
    }
    #[test]
    fn actual_frozen_movement_speed_rejects_too_small_coverage_before_owner_tick(){
        let t=Arc::new(ForestTerrain::new(42,2000.).unwrap());
        let l=Arc::new(ForestLayout::new(&t,ForestLayoutSettings::default()).unwrap());
        let home=*l.villages().iter().find(|v|v.is_homebase).unwrap();
        let spawn=HostSpawn{direction:home.direction,heading:home.access_heading,pitch:0.};
        let b=binding(42,2,1);
        let mut p=PeerSupportPolicy::default();p.query_radius_m=0.5;
        let mut m=GlobalPeerMovement::new(world(42),&t,settings(),PeerMovementPolicy::default()).unwrap();
        let mut s=GlobalPeerSupport::new_bound(world(42),t.clone(),l.clone(),p,&m).unwrap();
        let prepared=s.prepare_authenticated_connect(&m,world(42),&t,&l,b,spawn).unwrap();
        m.connect(b,&t,prepared,spawn,clear).unwrap();
        s.finish_connect(b,&m).unwrap();
        let before=m.snapshot(b).unwrap();
        assert!(s.simulate_verified_frame(&mut m,world(42),&t,&l,1,0.20,|_,_,_,_|Ok(false)).is_err());
        assert_eq!(m.last_tick(),None);assert_eq!(m.snapshot(b).unwrap(),before);
    }
}
