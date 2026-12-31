//! Focused real-world CPU contract for the E249 host-owned peer movement bridge.
//! No native GPU or socket/wire claims; uses the existing real ForestSurfaceV1
//! terrain, authored model support, SessionBinding and GlobalMovement.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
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
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use global_movement::{MovementInput, MovementSettings};
    use global_peer_movement::{
        GlobalPeerMovement, HostSpawn, IntentAcceptance, PeerMovementError as E,
        PeerMovementIntent, PeerMovementPolicy, SpawnSource,
    };
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use replica::WorldIdentity;
    use terrain::{ForestTerrain, WaterKind};
    use transport::SessionBinding;

    const RADIUS: f64 = 2000.;
    fn settings() -> MovementSettings {
        // Same settings as the native forest_planet_global_play entry point.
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
    fn binding(seed: u64, session: u64) -> SessionBinding {
        SessionBinding::new(world(seed), 2, session).unwrap()
    }
    fn actual(seed: u64) -> (ForestTerrain, ForestLayout, HostSpawn) {
        let t = ForestTerrain::new(seed, RADIUS).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let h = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let spawn = HostSpawn {
            direction: h.direction,
            heading: h.access_heading,
            pitch: 0.,
        };
        (t, l, spawn)
    }
    fn arc(a: DVec3, b: DVec3) -> f64 {
        a.cross(b).length().atan2(a.dot(b)) * RADIUS
    }
    fn tangent(q: DVec3, up: DVec3) -> DVec3 {
        (q - up * q.dot(up)).normalize()
    }
    fn step_dir(q: DVec3, h: DVec3, m: f64) -> DVec3 {
        let a = m / RADIUS;
        (q * a.cos() + h * a.sin()).normalize()
    }
    fn intent(sequence: u64, movement: MovementInput) -> PeerMovementIntent {
        PeerMovementIntent { sequence, movement }
    }
    fn forward(sprint: bool) -> MovementInput {
        MovementInput {
            forward: 1.,
            sprint,
            ..Default::default()
        }
    }
    fn clear(_: SessionBinding, _: DVec3, _: f64) -> bool {
        false
    }
    fn assert_camera(c: global_movement::CameraPose) {
        assert!(
            c.origin_body.is_finite()
                && c.forward.is_finite()
                && c.right.is_finite()
                && c.up.is_finite()
        );
        assert!(
            (c.forward.length() - 1.).abs() < 1e-10
                && (c.right.length() - 1.).abs() < 1e-10
                && (c.up.length() - 1.).abs() < 1e-10
        );
        assert!(c.right.dot(c.forward).abs() < 1e-10 && c.right.dot(c.up).abs() < 1e-10);
    }

    #[test]
    fn actual_arch_guest_crouch_matches_solo_and_elevated_retain_reproves_floor() {
        use global_movement::GlobalMovement;
        use preview_world_support::{AridRockSupport, BuildingFrame};
        use terrain::{ForestTerrainSettings, SelectedPlanetRecipe};
        let cfg = settings();
        // Actual selected terrain and original measured arch collision bank:
        // a flat dry test site isolates the movement from noise and wetland.
        let recipe = SelectedPlanetRecipe {
            size_id:1, version:1, face_resolution:262_144, graph_face_side:56,
            village_count:24, additional_links:5, vegetation_subdivisions:8,
            biome_version:terrain::biome::BIOME_RECIPE_VERSION,
        };
        let terrain = ForestTerrain::with_selected_recipe(42, RADIUS,
            ForestTerrainSettings {
                broad_amplitude_m:0., hill_amplitude_m:0., detail_amplitude_m:0.,
                mean_elevation_m:8., ..Default::default()
            }, recipe).unwrap();
        let frame = BuildingFrame {
            origin:terrain.ground_position(DVec3::Y).unwrap(),
            right:DVec3::X, up:DVec3::Y, back:DVec3::Z,
        };
        let scale=f64::from(0.9_f32);
        let arch=AridRockSupport::from_original_pose(&terrain,frame,scale).unwrap();
        let mut support=WorldSupport::default();
        support.publish_arid_rock_support([(7,arch)].into_iter().collect());
        let initial=(frame.origin-DVec3::Z*2.).normalize();
        let heading=tangent(DVec3::Z,initial);
        let spawn=HostSpawn{direction:initial,heading,pitch:0.};
        let binding1=binding(42,1);
        let mut guest=GlobalPeerMovement::new(world(42),&terrain,cfg,PeerMovementPolicy::default()).unwrap();
        guest.connect(binding1,&terrain,&support,spawn,clear).unwrap();
        let mut solo=GlobalMovement::new(&terrain,&support,initial,heading,0.,&cfg).unwrap();
        let crouch=MovementInput{forward:1.,crouch:true,..Default::default()};
        let mut witnessed=false;
        for tick in 1..=16 {
            solo.step_with_sweep(&terrain,&support,&cfg,crouch,0.1,|_,_,_|false).unwrap();
            guest.submit(binding1,intent(tick,crouch)).unwrap();
            let step=guest.tick(&terrain,&support,tick,0.1,clear).unwrap()[0];
            assert!(step.snapshot.foot_body.distance(solo.foot_body())<1e-8);
            let foot=step.snapshot.foot_body;
            if support.movement_blocked(foot,foot,cfg.stand_body_m,0.) {
                assert!(!support.movement_blocked(foot,foot,cfg.crouch_body_m,0.));
                assert!(step.trusted_camera.is_some());
                witnessed=true;
            }
        }
        assert!(witnessed,"actual low arch must reject standing but admit crouched aim");
        // Real outer crown surface: top of the original measured last stratum.
        // Its support is absent from the legacy terrain/cabin-only query.
        let crown=(frame.origin+frame.right*(0.25*scale)).normalize();
        let radius=(frame.origin.dot(frame.up)+2.47*scale)/crown.dot(frame.up);
        assert!(radius-support.support_radius(&terrain,crown).unwrap()>2.);
        let retained=GlobalMovement::new_at_retained_support(
            &terrain,&support,crown,tangent(DVec3::Z,crown),0.,radius,0.05,&cfg).unwrap();
        assert!(retained.grounded());
        assert!((retained.foot_body().length()-radius).abs()<1e-8);
        // Removing the actual support must reject the retained elevated foot,
        // never quietly restore it down onto Earth at this direction.
        assert!(GlobalMovement::new_at_retained_support(
            &terrain,&WorldSupport::default(),crown,tangent(DVec3::Z,crown),0.,radius,0.05,&cfg).is_err());
    }

    #[test]
    fn ordered_authenticated_intent_host_clock_freshness_and_no_packet_motion() {
        let (t, _l, spawn) = actual(42);
        let s = WorldSupport::default();
        let b = binding(42, 1);
        let mut h =
            GlobalPeerMovement::new(world(42), &t, settings(), PeerMovementPolicy::default())
                .unwrap();
        let start = h.connect(b, &t, &s, spawn, clear).unwrap();
        assert_eq!(start.source, SpawnSource::Fresh);
        assert!(h.camera_for_aim(b).is_none()); // no frame/sequence witness yet
        let foreign = SessionBinding::new(world(95), 2, 1).unwrap();
        assert_eq!(
            h.submit(foreign, intent(1, forward(true))),
            Err(E::ForeignWorld)
        );
        let other = SessionBinding::new(world(42), 7, 1).unwrap();
        assert_eq!(
            h.submit(other, intent(1, forward(true))),
            Err(E::UnknownPeer)
        );
        assert_eq!(
            h.submit(binding(42, 2), intent(1, forward(true))),
            Err(E::StaleSession)
        );
        assert_eq!(
            h.submit(b, intent(2, forward(true))),
            Err(E::SequenceGap { expected: 1 })
        );
        assert_eq!(
            h.submit(b, intent(1, forward(true))).unwrap(),
            IntentAcceptance::Queued {
                accepted_through: 1
            }
        );
        assert_eq!(
            h.submit(b, intent(1, forward(true))),
            Err(E::Replay {
                accepted_through: 1
            })
        );
        let mut bad = forward(true);
        bad.forward = f64::NAN;
        assert_eq!(h.submit(b, intent(2, bad)), Err(E::InvalidIntent));
        bad.forward = 2.;
        assert_eq!(h.submit(b, intent(2, bad)), Err(E::InvalidIntent));
        for seq in 2..=10 {
            h.submit(b, intent(seq, forward(true))).unwrap();
        }
        let before = h.snapshot(b).unwrap();
        assert_eq!(before.foot_body, start.snapshot.foot_body);
        assert_eq!(before.distance_m, 0.);
        assert_eq!(before.simulated_through, 0);
        // A zero-dt tick doesn't grant movement, look or a fresh camera.
        let zero = h.tick(&t, &s, 1, 0., clear).unwrap()[0];
        assert_eq!(zero.movement.advanced_m, 0.);
        assert!(zero.trusted_camera.is_none());
        let first = h.tick(&t, &s, 2, 0.1, clear).unwrap()[0];
        assert!(!first.movement.blocked && (first.movement.advanced_m - 0.6).abs() < 1e-10);
        let c = first.trusted_camera.unwrap();
        assert_eq!(c.binding(), b);
        assert_eq!(c.host_tick(), 2);
        assert_eq!(c.simulated_through(), 10);
        assert_camera(c.pose());
        assert_eq!(h.camera_for_aim(b), Some(c));
        assert_eq!(h.validate_camera_witness(c), Some(c.pose()));
        assert_eq!(c.pose(), first.snapshot.camera);
        assert_eq!(h.tick(&t, &s, 2, 0.1, clear), Err(E::StaleHostTick));
        assert_eq!(h.tick(&t, &s, 3, f64::NAN, clear), Err(E::InvalidHostTime));
        assert_eq!(h.snapshot(b).unwrap(), first.snapshot);
        let second = h.tick(&t, &s, 3, 0.1, clear).unwrap()[0];
        assert!(h.validate_camera_witness(c).is_none());
        assert!((second.movement.advanced_m - 0.6).abs() < 1e-10);
        let third = h.tick(&t, &s, 4, 0.1, clear).unwrap()[0];
        assert!((third.movement.advanced_m - 0.3).abs() < 1e-10);
        assert!(third.trusted_camera.is_none());
        assert!((third.snapshot.distance_m - 1.5).abs() < 1e-10);
        let idle = h.tick(&t, &s, 5, 0.1, clear).unwrap()[0];
        assert_eq!(idle.movement.advanced_m, 0.);
        // Healthy packet after inactivity re-enables movement, but cannot
        // reuse the previous pose until the host actually simulates it.
        h.submit(b, intent(11, forward(false))).unwrap();
        assert!(h.camera_for_aim(b).is_none());
        let recovered = h.tick(&t, &s, 6, 0.1, clear).unwrap()[0];
        assert!((recovered.movement.advanced_m - 0.35).abs() < 1e-10);
        assert!(recovered.trusted_camera.is_some());
        h.submit(b, intent(12, forward(true))).unwrap();
        assert!(
            h.validate_camera_witness(recovered.trusted_camera.unwrap())
                .is_none()
        );
        // A stalled host cannot consume excessive elapsed time as a sprint.
        let stall = h.tick(&t, &s, 20, 10., clear).unwrap()[0];
        assert_eq!(stall.movement.advanced_m, 0.);
        assert!(stall.movement.simulated_dt_s <= settings().max_dt_s + 1e-10);
        assert!(stall.trusted_camera.is_none());
        let mut foreign_settings = t.settings();
        foreign_settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(42, RADIUS, foreign_settings).unwrap();
        assert_eq!(h.tick(&foreign, &s, 21, 0.1, clear), Err(E::ForeignTerrain));
        assert_eq!(h.last_tick(), Some(20));
        println!(
            "PEER_AUTH coalesced=10 host_distance_m={:.8} expired_at_s=0.25 stalled_distance_m={:.8} replay_gap_stale=true",
            third.snapshot.distance_m, stall.movement.advanced_m
        );
    }

    #[test]
    fn bounded_look_one_shot_jump_and_flood_neutralization() {
        let (t, _l, spawn) = actual(42);
        let s = WorldSupport::default();
        let b = binding(42, 1);
        let policy = PeerMovementPolicy {
            max_intents_per_tick: 2,
            ..Default::default()
        };
        let mut h = GlobalPeerMovement::new(world(42), &t, settings(), policy).unwrap();
        let start = h.connect(b, &t, &s, spawn, clear).unwrap().snapshot;
        let look = MovementInput {
            yaw_rad: std::f64::consts::PI,
            pitch_rad: std::f64::consts::PI,
            ..Default::default()
        };
        h.submit(b, intent(1, look)).unwrap();
        h.submit(b, intent(2, look)).unwrap();
        let yaw = h.tick(&t, &s, 1, 0.05, clear).unwrap()[0];
        let turn = start
            .heading
            .cross(yaw.snapshot.heading)
            .length()
            .atan2(start.heading.dot(yaw.snapshot.heading));
        let pitch = yaw
            .snapshot
            .camera
            .forward
            .dot(yaw.snapshot.direction)
            .asin();
        assert!(turn > 0. && turn.hypot(pitch) <= policy.max_look_rate_rad_s * 0.05 + 1e-10);
        let after = h.tick(&t, &s, 2, 0.05, clear).unwrap()[0];
        assert!(after.snapshot.heading.distance(yaw.snapshot.heading) < 1e-10);
        assert!(
            after
                .snapshot
                .camera
                .forward
                .distance(yaw.snapshot.camera.forward)
                < 1e-10
        );
        // Third ordered packet in one tick neutralizes that over-rate batch but
        // consumes the validated sequence without a permanent wire gap.
        h.submit(b, intent(3, forward(true))).unwrap();
        h.submit(b, intent(4, forward(true))).unwrap();
        assert_eq!(
            h.submit(b, intent(5, forward(true))).unwrap(),
            IntentAcceptance::Throttled {
                accepted_through: 5
            }
        );
        assert_eq!(
            h.submit(b, intent(6, forward(true))).unwrap(),
            IntentAcceptance::Throttled {
                accepted_through: 6
            }
        );
        assert_eq!(
            h.submit(b, intent(5, forward(true))),
            Err(E::Replay {
                accepted_through: 6
            })
        );
        let throttled = h.tick(&t, &s, 3, 0.1, clear).unwrap()[0];
        assert_eq!(throttled.movement.advanced_m, 0.);
        assert!(throttled.trusted_camera.is_none());
        h.submit(
            b,
            intent(
                7,
                MovementInput {
                    jump_pressed: true,
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        h.submit(
            b,
            intent(
                8,
                MovementInput {
                    jump_pressed: true,
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        let jump = h.tick(&t, &s, 4, 0.05, clear).unwrap()[0];
        assert!(jump.movement.jumped && !jump.snapshot.grounded);
        let mut lands = 0;
        for i in 0..30 {
            h.submit(
                b,
                intent(
                    9 + i,
                    MovementInput {
                        jump_pressed: true,
                        ..Default::default()
                    },
                ),
            )
            .unwrap();
            let tick = h.tick(&t, &s, 5 + i, 0.05, clear).unwrap()[0];
            assert!(!tick.movement.jumped, "held jump must not replay");
            lands += usize::from(tick.movement.landed);
        }
        assert_eq!(lands, 1);
        assert!(h.snapshot(b).unwrap().grounded);
        h.submit(b, intent(39, MovementInput::default())).unwrap();
        h.submit(
            b,
            intent(
                40,
                MovementInput {
                    jump_pressed: true,
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        assert!(h.tick(&t, &s, 35, 0.05, clear).unwrap()[0].movement.jumped);
        println!(
            "PEER_CADENCE bounded_look_rad={:.8} rate_limit_no_motion=true jump_edges=2 held_replay=0",
            turn.hypot(pitch)
        );
    }

    #[test]
    fn two_authenticated_peers_are_independent_and_camera_witnesses_are_session_scoped() {
        let (t, _l, spawn) = actual(42);
        let support = WorldSupport::default();
        let a = binding(42, 1);
        let b = SessionBinding::new(world(42), 3, 1).unwrap();
        let mut h = GlobalPeerMovement::new(
            world(42),
            &t,
            settings(),
            PeerMovementPolicy {
                max_known_peers: 2,
                ..Default::default()
            },
        )
        .unwrap();
        let bdir = step_dir(spawn.direction, spawn.heading, 5.);
        let bspawn = HostSpawn {
            direction: bdir,
            heading: tangent(spawn.heading, bdir),
            pitch: 0.,
        };
        h.connect(a, &t, &support, spawn, clear).unwrap();
        h.connect(b, &t, &support, bspawn, clear).unwrap();
        h.submit(a, intent(1, forward(false))).unwrap();
        h.submit(
            b,
            intent(
                1,
                MovementInput {
                    right: 1.,
                    crouch: true,
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        let result = h.tick(&t, &support, 1, 0.1, clear).unwrap();
        assert_eq!(result.len(), 2);
        let x = result[0];
        let y = result[1];
        assert_eq!(x.snapshot.binding, a);
        assert_eq!(y.snapshot.binding, b);
        assert!(
            (x.snapshot.distance_m - 0.35).abs() < 1e-10
                && (y.snapshot.distance_m - 0.15).abs() < 1e-10
        );
        assert!(!x.snapshot.crouched && y.snapshot.crouched);
        assert!((x.snapshot.camera.origin_body.distance(x.snapshot.foot_body) - 1.68).abs() < 1e-8);
        assert!((y.snapshot.camera.origin_body.distance(y.snapshot.foot_body) - 0.43).abs() < 1e-8);
        let ax = x.trusted_camera.unwrap();
        let by = y.trusted_camera.unwrap();
        assert_eq!(h.validate_camera_witness(ax), Some(ax.pose()));
        assert_eq!(h.validate_camera_witness(by), Some(by.pose()));
        // Duplicate intent from peer A cannot alter B, and closing A's socket
        // only revokes A's camera witness.
        assert_eq!(
            h.submit(a, intent(1, forward(true))),
            Err(E::Replay {
                accepted_through: 1
            })
        );
        h.disconnect(a).unwrap();
        assert_eq!(h.active_count(), 1);
        assert!(h.validate_camera_witness(ax).is_none());
        assert_eq!(h.validate_camera_witness(by), Some(by.pose()));
        let third = SessionBinding::new(world(42), 4, 1).unwrap();
        assert_eq!(
            h.connect(third, &t, &support, spawn, clear),
            Err(E::Capacity)
        );
        h.connect(binding(42, 2), &t, &support, spawn, clear)
            .unwrap();
        assert_eq!(h.disconnect(a), Err(E::StaleSession));
        assert!(h.validate_camera_witness(ax).is_none());
        assert_eq!(h.snapshot(b).unwrap(), y.snapshot);
        println!(
            "PEER_TWO independent_distances_m={:.8}/{:.8} camera_revoke_scoped=true",
            x.snapshot.distance_m, y.snapshot.distance_m
        );
    }
    #[test]
    fn authenticated_rejoin_retains_grounded_checkpoint_or_safe_host_fallback() {
        let (t, _l, spawn) = actual(42);
        let s = WorldSupport::default();
        let b1 = binding(42, 1);
        let b2 = binding(42, 2);
        let b3 = binding(42, 3);
        let policy = PeerMovementPolicy {
            max_known_peers: 1,
            ..Default::default()
        };
        let mut h = GlobalPeerMovement::new(world(42), &t, settings(), policy).unwrap();
        h.connect(b1, &t, &s, spawn, clear).unwrap();
        assert_eq!(h.connect(b1, &t, &s, spawn, clear), Err(E::StaleSession));
        h.submit(b1, intent(1, forward(false))).unwrap();
        let grounded = h.tick(&t, &s, 1, 0.1, clear).unwrap()[0].snapshot;
        h.submit(
            b1,
            intent(
                2,
                MovementInput {
                    jump_pressed: true,
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        let jumping = h.tick(&t, &s, 2, 0.1, clear).unwrap()[0].snapshot;
        assert!(!jumping.grounded && jumping.foot_body.length() > grounded.foot_body.length());
        h.disconnect(b1).unwrap();
        assert_eq!(h.active_count(), 0);
        assert!(h.camera_for_aim(b1).is_none());
        let rejoin = h.connect(b2, &t, &s, spawn, clear).unwrap();
        assert_eq!(rejoin.source, SpawnSource::RetainedGroundedCheckpoint);
        assert!(
            rejoin.snapshot.grounded
                && rejoin.snapshot.foot_body.distance(grounded.foot_body) < 1e-7
        );
        assert_eq!(rejoin.snapshot.accepted_through, 0);
        assert!(h.camera_for_aim(b2).is_none());
        assert_eq!(
            h.submit(b1, intent(3, forward(false))),
            Err(E::StaleSession)
        );
        assert_eq!(h.disconnect(b1), Err(E::StaleSession));
        let blocked_checkpoint = grounded.direction;
        let fallback = h
            .connect(b3, &t, &s, spawn, |_, foot, _| {
                arc(foot.normalize(), blocked_checkpoint) < 0.08
            })
            .unwrap();
        assert_eq!(fallback.source, SpawnSource::HostFallback);
        assert!(fallback.snapshot.direction.distance(spawn.direction) < 1e-10);
        // A failed new session must not erase the existing active peer/pose.
        assert_eq!(
            h.connect(binding(42, 4), &t, &s, spawn, |_, _, _| true),
            Err(E::InvalidSpawn)
        );
        assert_eq!(h.snapshot(b3).unwrap(), fallback.snapshot);
        h.disconnect(b3).unwrap();
        let other = SessionBinding::new(world(42), 9, 1).unwrap();
        assert_eq!(h.connect(other, &t, &s, spawn, clear), Err(E::Capacity));
        assert_eq!(h.connect(b2, &t, &s, spawn, clear), Err(E::StaleSession));
        println!(
            "PEER_REJOIN grounded_checkpoint_error_m={:.9} airborne_discarded=true safe_fallback=true stale_session_denied=true",
            rejoin.snapshot.foot_body.distance(grounded.foot_body)
        );
    }

    fn face(d: DVec3) -> usize {
        let a = d.abs();
        if a.x >= a.y && a.x >= a.z {
            if d.x >= 0. { 0 } else { 1 }
        } else if a.y >= a.z {
            if d.y >= 0. { 2 } else { 3 }
        } else if d.z >= 0. {
            4
        } else {
            5
        }
    }
    fn orient_toward(
        h: &mut GlobalPeerMovement,
        b: SessionBinding,
        t: &ForestTerrain,
        s: &WorldSupport,
        target: DVec3,
        seq: &mut u64,
        tick: &mut u64,
    ) {
        for _ in 0..8 {
            let p = h.snapshot(b).unwrap();
            if arc(p.direction, target) < 1e-6 {
                return;
            }
            let desire = tangent(target, p.direction);
            let right = p.heading.cross(p.direction).normalize();
            let yaw = desire.dot(right).atan2(desire.dot(p.heading));
            if yaw.abs() < 1e-9 {
                return;
            }
            *seq += 1;
            h.submit(
                b,
                intent(
                    *seq,
                    MovementInput {
                        yaw_rad: yaw,
                        ..Default::default()
                    },
                ),
            )
            .unwrap();
            *tick += 1;
            h.tick(t, s, *tick, 0.1, clear).unwrap();
        }
        let p = h.snapshot(b).unwrap();
        let desire = tangent(target, p.direction);
        assert!(p.heading.dot(desire) > 1. - 1e-9, "failed host-rate turn");
    }
    fn walk_to(
        h: &mut GlobalPeerMovement,
        b: SessionBinding,
        t: &ForestTerrain,
        s: &WorldSupport,
        target: DVec3,
        seq: &mut u64,
        tick: &mut u64,
    ) -> bool {
        orient_toward(h, b, t, s, target, seq, tick);
        for _ in 0..10000 {
            let p = h.snapshot(b).unwrap();
            let left = arc(p.direction, target);
            if left < 1e-5 {
                return true;
            }
            let dt = (left / settings().walk_speed_m_s).min(0.1);
            *seq += 1;
            h.submit(b, intent(*seq, forward(false))).unwrap();
            *tick += 1;
            let r = h.tick(t, s, *tick, dt, clear).unwrap()[0];
            assert!(r.movement.advanced_m <= settings().walk_speed_m_s * dt + 1e-9);
            assert_camera(r.snapshot.camera);
            if r.movement.blocked {
                return false;
            }
            assert!(
                r.trusted_camera.is_some(),
                "host pose lost freshness while walking"
            );
            assert_eq!(
                t.sample(r.snapshot.direction).unwrap().water,
                WaterKind::Dry
            );
            assert!(!s.blocked(r.snapshot.foot_body));
        }
        panic!("bounded route walk failed to converge");
    }
    #[test]
    fn actual_three_seed_cube_seam_and_authored_door_round_trip() {
        for seed in [42, 95, 237] {
            let (t, l, spawn) = actual(seed);
            let mut s = WorldSupport::default();
            let b = binding(seed, 1);
            let r = l
                .roads()
                .iter()
                .find(|r| face(r.start) != face(r.end))
                .unwrap();
            let mut h =
                GlobalPeerMovement::new(world(seed), &t, settings(), PeerMovementPolicy::default())
                    .unwrap();
            h.connect(
                b,
                &t,
                &s,
                HostSpawn {
                    direction: r.start,
                    heading: tangent(r.end, r.start),
                    pitch: 0.,
                },
                clear,
            )
            .unwrap();
            let (mut seq, mut tick) = (0, 0);
            assert!(walk_to(&mut h, b, &t, &s, r.end, &mut seq, &mut tick));
            let seam = h.snapshot(b).unwrap();
            assert_eq!(face(seam.direction), face(r.end));
            assert!((seam.distance_m - r.length_m).abs() < 1e-5);
            // Actual authored collision/foundation/stairs from the home village.
            let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
            let v = place_village(&l, &t, home.id).unwrap();
            s.load_for_layout(&t, &l, &v).unwrap();
            let building = s
                .buildings()
                .find(|b| b.model.starts_with("villages/haeuser/"))
                .unwrap();
            let route = building.route.clone();
            let interior = *route.last().unwrap();
            let right = building.frame.right;
            let back = building.frame.back;
            // New independent session/world bridge, no guest teleport from seam.
            let mut h =
                GlobalPeerMovement::new(world(seed), &t, settings(), PeerMovementPolicy::default())
                    .unwrap();
            h.connect(
                b,
                &t,
                &s,
                HostSpawn {
                    direction: route[0],
                    heading: tangent(route[1], route[0]),
                    pitch: spawn.pitch,
                },
                clear,
            )
            .unwrap();
            let (mut seq, mut tick) = (0, 0);
            for &target in route.iter().skip(1) {
                assert!(
                    walk_to(&mut h, b, &t, &s, target, &mut seq, &mut tick),
                    "entry blocked seed{seed} model{}",
                    building.model
                );
            }
            assert!(arc(h.snapshot(b).unwrap().direction, interior) < 1e-5);
            // Walk from the real interior toward an actual authored collider,
            // not a fabricated rectangular obstacle. Find one real solid wall
            // sample along a building-local tangent axis.
            let wall = [right, -right, back, -back]
                .into_iter()
                .find_map(|axis| {
                    let heading = tangent(axis, interior);
                    (1..=100)
                        .map(|i| step_dir(interior, heading, i as f64 * 0.1))
                        .find(|d| {
                            t.sample(*d).is_some_and(|g| g.water == WaterKind::Dry)
                                && s.support_radius(&t, *d).is_some_and(|r| s.blocked(*d * r))
                        })
                })
                .expect("actual authored cabinet/wall collision");
            assert!(
                !walk_to(&mut h, b, &t, &s, wall, &mut seq, &mut tick),
                "could walk through authored wall"
            );
            assert!(!s.blocked(h.snapshot(b).unwrap().foot_body));
            assert!(walk_to(&mut h, b, &t, &s, interior, &mut seq, &mut tick));
            for &target in route.iter().rev().skip(1) {
                assert!(
                    walk_to(&mut h, b, &t, &s, target, &mut seq, &mut tick),
                    "exit blocked seed{seed}"
                );
            }
            let end = h.snapshot(b).unwrap();
            assert!(arc(end.direction, route[0]) < 1e-5);
            println!(
                "PEER_WORLD seed={seed} seam_m={:.6} seam_faces={}->{} model={} portal_round_trip_m={:.6} wall_blocked=true ticks={tick}",
                seam.distance_m,
                face(r.start),
                face(r.end),
                building.model,
                end.distance_m
            );
        }
    }

    fn actual_water_boundary(t: &ForestTerrain) -> (DVec3, DVec3) {
        // Deterministic real Earth samples (not an invented planar waterline).
        for i in 0..4096 {
            let y = 1. - 2. * (i as f64 + 0.5) / 4096.;
            let phi = i as f64 * 2.399963229728653;
            let r = (1. - y * y).sqrt();
            let q = DVec3::new(r * phi.cos(), y, r * phi.sin());
            if t.sample(q).unwrap().water != WaterKind::Dry {
                continue;
            }
            let east = tangent(
                if q.dot(DVec3::Z).abs() > 0.99 {
                    DVec3::X
                } else {
                    DVec3::Z
                },
                q,
            );
            for h in [east, -east, q.cross(east), -q.cross(east)] {
                let other = step_dir(q, h, 30.);
                if t.sample(other).unwrap().water == WaterKind::Dry {
                    continue;
                }
                let (mut dry, mut wet) = (q, other);
                for _ in 0..24 {
                    let m = (dry + wet).normalize();
                    if t.sample(m).unwrap().water == WaterKind::Dry {
                        dry = m
                    } else {
                        wet = m
                    }
                }
                let back = tangent(q, dry);
                let a = step_dir(dry, back, 0.07);
                if t.sample(a).unwrap().water == WaterKind::Dry {
                    return (a, wet);
                }
            }
        }
        panic!("real terrain lacked sampled dry/wet boundary");
    }
    #[test]
    fn actual_waterline_and_native_obstacle_callback_fail_closed() {
        let (t, _l, spawn) = actual(95);
        let s = WorldSupport::default();
        let b = binding(95, 1);
        let (a, wet) = actual_water_boundary(&t);
        assert_eq!(t.sample(a).unwrap().water, WaterKind::Dry);
        assert_ne!(t.sample(wet).unwrap().water, WaterKind::Dry);
        let mut h =
            GlobalPeerMovement::new(world(95), &t, settings(), PeerMovementPolicy::default())
                .unwrap();
        assert_eq!(
            h.connect(
                b,
                &t,
                &s,
                HostSpawn {
                    direction: wet,
                    heading: tangent(a, wet),
                    pitch: 0.
                },
                clear
            ),
            Err(E::InvalidSpawn)
        );
        h.connect(
            b,
            &t,
            &s,
            HostSpawn {
                direction: a,
                heading: tangent(wet, a),
                pitch: 0.,
            },
            clear,
        )
        .unwrap();
        h.submit(b, intent(1, forward(true))).unwrap();
        let denied = h.tick(&t, &s, 1, 0.1, clear).unwrap()[0];
        assert!(denied.movement.blocked && denied.movement.advanced_m < 0.6);
        assert_eq!(
            t.sample(denied.snapshot.direction).unwrap().water,
            WaterKind::Dry
        );
        // A trusted native scene predicate can independently exclude a body
        // on this real road; it is not a guest-controlled obstruction flag.
        let mut h =
            GlobalPeerMovement::new(world(95), &t, settings(), PeerMovementPolicy::default())
                .unwrap();
        h.connect(b, &t, &s, spawn, clear).unwrap();
        h.submit(b, intent(1, forward(false))).unwrap();
        let denied2 = h
            .tick(&t, &s, 1, 0.1, |_, foot, _| {
                arc(spawn.direction, foot.normalize()) > 0.16
            })
            .unwrap()[0];
        assert!(denied2.movement.blocked && denied2.movement.advanced_m <= 0.16 + 1e-8);
        assert!(denied2.trusted_camera.is_some());
        // If a resident obstruction invalidates the current pose itself, never
        // hand the stale camera to Coop contact authorization.
        let badpose = h.tick(&t, &s, 2, 0.1, |_, _, _| true).unwrap()[0];
        assert!(badpose.trusted_camera.is_none());
        assert!(h.camera_for_aim(b).is_none());
        println!(
            "PEER_OBSTACLE wet_boundary_m={:.6} stopped_before_water=true native_blocked_m={:.6} invalid_pose_no_camera=true",
            arc(a, wet),
            denied2.movement.advanced_m
        );
    }
}
