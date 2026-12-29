//! E249 actual spherical host/guest adapter contract. No renderer, GPU, external
//! listener, legacy save or production path. Starts true local TCP/WebSocket
//! workers, uses real immutable globe terrain and trusted body-space camera.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_checkpoint.rs"]
mod global_checkpoint;
#[path = "../src/forest_planet/global_coop_adapter.rs"]
mod global_coop_adapter;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
#[path = "../src/forest_planet/global_story_adapter.rs"]
mod global_story_adapter;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_coop.rs"]
mod preview_coop;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_persistence.rs"]
mod preview_persistence;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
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
mod global_coop_tests {
    use super::*;
    use bevy::math::DVec3;
    use global_coop_adapter::*;
    use global_movement::{GlobalMovement, MovementInput, MovementSettings};
    use global_save_adapter::{global_save_profile, load_global};
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_coop::{GuestEvent, HeatDenial, HostEvent};
    use preview_economy::ForestEconomy;
    use preview_world_support::WorldSupport;
    use std::{
        fs,
        net::{Ipv4Addr, SocketAddrV4},
        path::PathBuf,
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
        thread,
        time::{Duration, Instant},
    };
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    static UNIQUE: AtomicU64 = AtomicU64::new(0);
    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "E249-global-coop-{}-{}",
                std::process::id(),
                UNIQUE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            // Exact tracked config even in a sparse worktree, never a fake wallet.
            let raw = Command::new("git")
                .args([
                    "-C",
                    env!("CARGO_MANIFEST_DIR"),
                    "show",
                    "HEAD:assets/balancing.toml",
                ])
                .output()
                .unwrap();
            assert!(raw.status.success());
            fs::write(root.join("balancing.toml"), raw.stdout).unwrap();
            Self(root)
        }
        fn economy(&self) -> ForestEconomy {
            ForestEconomy::load(&self.0, false).unwrap()
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            for path in [
                "balancing.toml",
                "world.forest-globe",
                "session.bin",
                "story.bin",
            ] {
                let _ = fs::remove_file(self.0.join(path));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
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
    fn view(player: GlobalMovement, settings: &MovementSettings) -> HostView {
        HostView {
            camera: player.camera_pose(settings),
            scene_blocker_m: None,
            controls_enabled: true,
        }
    }
    fn guest_frame(view: HostView) -> HostFrameInput {
        HostFrameInput {
            guest: Some(TrustedGuestView {
                view,
                tool_index: 0,
            }),
            ..Default::default()
        }
    }
    fn assert_events(frame: &HostFrameResult, guest: &GuestFrameResult) {
        assert!(
            !frame
                .network_events
                .iter()
                .any(|e| matches!(e, HostEvent::Error(_))),
            "host events {:?}",
            frame.network_events
        );
        assert!(
            !guest
                .events
                .iter()
                .any(|e| matches!(e, GuestEvent::Error(_))),
            "guest events {:?}",
            guest.events
        );
    }
    fn pump(
        host: &mut GlobalCoopHost,
        guest: &mut GlobalCoopGuest,
        terrain: &ForestTerrain,
        input: HostFrameInput,
        mut done: impl FnMut(
            &GlobalCoopHost,
            &GlobalCoopGuest,
            &HostFrameResult,
            &GuestFrameResult,
        ) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = host.tick(terrain, input, 0.).unwrap();
            let g = guest.poll();
            assert_events(&h, &g);
            if done(host, guest, &h, &g) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "global coop timeout host seq {}, guest session {:?} seq {:?}; {h:?} {g:?}",
                host.sequence(),
                guest.session(),
                guest.sequence()
            );
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn sync(host: &mut GlobalCoopHost, guest: &mut GlobalCoopGuest, terrain: &ForestTerrain) {
        pump(host, guest, terrain, Default::default(), |h, g, _, _| {
            g.sequence() == Some(h.sequence())
        });
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            host.surface().snapshot()
        );
        assert_eq!(
            guest.area_m2().unwrap().to_bits(),
            host.economy().area().to_bits()
        );
    }
    fn cooldown(host: &mut GlobalCoopHost, guest: &mut GlobalCoopGuest, terrain: &ForestTerrain) {
        for _ in 0..6 {
            let h = host.tick(terrain, Default::default(), 0.20).unwrap();
            let g = guest.poll();
            assert_events(&h, &g);
        }
    }
    fn host_shot(
        host: &mut GlobalCoopHost,
        guest: &mut GlobalCoopGuest,
        terrain: &ForestTerrain,
        view: HostView,
    ) -> f64 {
        let result = host
            .tick(
                terrain,
                HostFrameInput {
                    host: Some(view),
                    host_heat_held: true,
                    ..Default::default()
                },
                0.,
            )
            .unwrap();
        let receipt = result
            .local_action
            .as_ref()
            .expect("actual grounded ray")
            .as_ref()
            .unwrap();
        assert!(
            receipt.denial.is_none(),
            "host pulse denied {:?}",
            receipt.denial
        );
        assert_eq!(result.accepted_deltas().count(), 1);
        let credit = receipt.credited_m2;
        sync(host, guest, terrain);
        credit
    }
    fn await_guest_shot(
        host: &mut GlobalCoopHost,
        guest: &mut GlobalCoopGuest,
        terrain: &ForestTerrain,
        input: HostFrameInput,
    ) -> (f64, Option<HeatDenial>) {
        let seq = host.sequence() + 1;
        let mut result = None;
        pump(host, guest, terrain, input, |h, g, frame, _| {
            for e in &frame.network_events {
                if let HostEvent::Heat(action) = e {
                    assert_eq!(action.delta.as_ref().unwrap().sequence, seq);
                    result = Some((action.credited_m2, action.denial));
                }
            }
            h.sequence() == seq && g.sequence() == Some(seq) && result.is_some()
        });
        sync(host, guest, terrain);
        result.unwrap()
    }
    fn guest_shot(
        host: &mut GlobalCoopHost,
        guest: &mut GlobalCoopGuest,
        terrain: &ForestTerrain,
        view: HostView,
    ) -> f64 {
        assert!(
            guest
                .request_visible_heat(terrain, view, 0.50)
                .unwrap()
                .is_some(),
            "actual guest camera ray should meet thin snow within reach"
        );
        let (credit, denial) = await_guest_shot(host, guest, terrain, guest_frame(view));
        assert!(denial.is_none(), "guest input denied {denial:?}");
        credit
    }
    fn advance(
        player: &mut GlobalMovement,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        settings: &MovementSettings,
    ) -> f64 {
        player
            .step(
                terrain,
                support,
                settings,
                MovementInput {
                    crouch: true,
                    forward: 1.,
                    ..Default::default()
                },
                0.20,
                |_, _| false,
            )
            .unwrap()
            .advanced_m
    }
    fn step_dir(start: DVec3, end: DVec3, metres: f64) -> DVec3 {
        let heading = (end - start * start.dot(end)).normalize();
        let theta = metres / 2000.;
        (start * theta.cos() + heading * theta.sin()).normalize()
    }
    #[test]
    fn actual_movement_lane_host_owned_and_rejoin() {
        use global_peer_movement::{GlobalPeerMovement, HostSpawn, PeerMovementPolicy};
        use transport::{GuestMovementIntent, GuestRequest, SessionBinding};
        let assets = TempRoot::new();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
        let economy = assets.economy();
        let world = GlobalCoopWorld::fresh(&profile, &economy).unwrap();
        let mut host = GlobalCoopHost::bind_fresh(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world.clone(),
            &profile,
            &terrain,
            FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap(),
            economy,
        )
        .unwrap();
        let ticket = host.join_ticket();
        let mut guest = GlobalCoopGuest::connect(world.clone(), ticket).unwrap();
        let home = *layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let endpoint = layout
            .roads()
            .iter()
            .find_map(|r| {
                if r.from == home.node {
                    Some(r.end)
                } else if r.to == home.node {
                    Some(r.start)
                } else {
                    None
                }
            })
            .unwrap();
        let direction = step_dir(home.direction, endpoint, 10.);
        let spawn = HostSpawn {
            direction,
            heading: (endpoint - direction * direction.dot(endpoint)).normalize(),
            pitch: -1.20,
        };
        let support = WorldSupport::default();
        let settings = settings();
        let mut movement = GlobalPeerMovement::new(
            world.network(),
            &terrain,
            settings,
            PeerMovementPolicy::default(),
        )
        .unwrap();
        let mut binding = None;
        let mut clock = 0u64;
        let mut accepted = 0usize;
        let mut drive = |host: &mut GlobalCoopHost,
                         guest: &mut GlobalCoopGuest,
                         movement: &mut GlobalPeerMovement,
                         binding: &mut Option<SessionBinding>,
                         predicate: &mut dyn FnMut(
            &GlobalCoopGuest,
            &GuestFrameResult,
            &Option<SessionBinding>,
        ) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                let h = host.tick(&terrain, Default::default(), 0.).unwrap();
                let g = guest.poll();
                assert_events(&h, &g);
                accepted += h
                    .network_events
                    .iter()
                    .filter(|e| matches!(e, HostEvent::Movement { .. }))
                    .count();
                h.dispatch_movement(movement, binding, &terrain, &support, spawn, |_, _, _| {
                    false
                })
                .unwrap();
                clock += 1;
                movement
                    .tick(&terrain, &support, clock, 0.02, |_, _, _| false)
                    .unwrap();
                if predicate(guest, &g, binding) {
                    break;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(2));
            }
        };
        drive(
            &mut host,
            &mut guest,
            &mut movement,
            &mut binding,
            &mut |g, _, b| g.session() == Some(1) && b.is_some(),
        );
        let initial = binding.unwrap();
        let start = movement.snapshot(initial).unwrap();
        // Independent, versioned and authenticated movement lane; no pose field.
        let input = MovementInput {
            forward: 1.,
            yaw_rad: 0.01,
            ..Default::default()
        };
        for seq in 1..=4 {
            assert_eq!(guest.send_movement(input).unwrap(), seq);
        }
        assert!(guest.send_movement(input).is_err());
        guest.retry_last_movement().unwrap();
        drive(
            &mut host,
            &mut guest,
            &mut movement,
            &mut binding,
            &mut |_, g, _| {
                g.events.iter().any(|e| {
                    matches!(
                        e,
                        GuestEvent::MovementAcknowledged {
                            accepted_through: 4
                        }
                    )
                })
            },
        );
        assert_eq!(movement.snapshot(initial).unwrap().accepted_through, 4);
        assert!(movement.snapshot(initial).unwrap().distance_m > start.distance_m);
        assert_eq!(host.sequence(), 0);
        assert_eq!(host.economy().area(), 0.);
        // The guest may not turn a movement packet into a heat/pose or mixed v1 packet.
        let req = GuestRequest::Movement(GuestMovementIntent {
            sequence: 1,
            forward: 1.,
            right: 0.,
            sprint: false,
            crouch: false,
            jump_pressed: false,
            yaw_rad: 0.,
            pitch_rad: 0.,
        });
        let mut raw = transport::encode_guest(initial, &req).unwrap();
        assert!(
            transport::decode_guest(
                SessionBinding::new(initial.world, initial.peer, 2).unwrap(),
                &raw
            )
            .is_err()
        );
        raw[8..12].copy_from_slice(&1u32.to_le_bytes());
        assert!(transport::decode_guest(initial, &raw).is_err());
        let bad = GuestRequest::Movement(GuestMovementIntent {
            sequence: 2,
            forward: f64::NAN,
            right: 0.,
            sprint: false,
            crouch: false,
            jump_pressed: false,
            yaw_rad: 0.,
            pitch_rad: 0.,
        });
        assert!(transport::encode_guest(initial, &bad).is_err());
        // Heat sequence remains untouched after movement seq 4.
        assert_eq!(guest.send_heat_hint(direction).unwrap(), 1);
        drive(
            &mut host,
            &mut guest,
            &mut movement,
            &mut binding,
            &mut |g, _, _| g.sequence() == Some(1),
        );
        assert_eq!(host.economy().area(), 0.);
        guest.disconnect();
        guest.reconnect(ticket).unwrap();
        drive(
            &mut host,
            &mut guest,
            &mut movement,
            &mut binding,
            &mut |g, _, b| g.session() == Some(2) && b.is_some_and(|b| b.session == 2),
        );
        assert!(movement.snapshot(initial).is_err());
        let fresh = binding.unwrap();
        assert_eq!(guest.send_movement(input).unwrap(), 1);
        drive(
            &mut host,
            &mut guest,
            &mut movement,
            &mut binding,
            &mut |_, g, _| {
                g.events.iter().any(|e| {
                    matches!(
                        e,
                        GuestEvent::MovementAcknowledged {
                            accepted_through: 1
                        }
                    )
                })
            },
        );
        drop(drive);
        assert_eq!(accepted, 5);
        assert_eq!(movement.snapshot(fresh).unwrap().accepted_through, 1);
        assert_eq!(host.sequence(), 1);
        assert_eq!(host.economy().area(), 0.);
        println!(
            "E249_MOVEMENT_WIRE received=5 duplicate=0 backpressure=true heat_seq=1 sessions=2 old_session=denied bad_axes=denied version_mismatch=denied host_owned_distance_m={:.6}",
            movement.snapshot(fresh).unwrap().distance_m
        );
    }

    #[test]
    fn checkpoint_profile_and_frost_host_restore_exact() {
        use global_checkpoint::{
            CheckpointContext, CheckpointExpectation, LoadedAuthority, capture_global_checkpoint,
            restore_global_checkpoint,
        };
        use global_story_adapter::GlobalStoryAdapter;
        use preview_story::StorySettings;
        use progression::{VillageMilestone, VillageStatus};
        let assets = TempRoot::new();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
        let settings = StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        };
        let economy = assets.economy();
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let world = GlobalCoopWorld::fresh_with_story(&profile, &economy, &settings).unwrap();
        assert!(GlobalCoopWorld::for_network(&profile, &economy, world.network()).is_err());
        let mut wrong = settings.clone();
        wrong.planet_completion_reward += 1;
        assert!(
            GlobalCoopWorld::for_network_with_story(&profile, &economy, &wrong, world.network())
                .is_err()
        );
        let mut host = GlobalCoopHost::bind_fresh(
            address,
            world.clone(),
            &profile,
            &terrain,
            FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap(),
            economy,
        )
        .unwrap();
        let mut guest = GlobalCoopGuest::connect(
            GlobalCoopWorld::for_network_with_story(
                &profile,
                &assets.economy(),
                &settings,
                world.network(),
            )
            .unwrap(),
            host.join_ticket(),
        )
        .unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            Default::default(),
            |_, g, _, _| g.session() == Some(1),
        );
        let story = GlobalStoryAdapter::new(&layout, host.surface(), &settings).unwrap();
        let context = CheckpointContext {
            profile: &profile,
            layout: &layout,
            story_settings: &settings,
            asset_root: &assets.0,
            sandbox: false,
        };
        let checkpoint = capture_global_checkpoint(
            &context,
            host.surface(),
            host.economy(),
            &story,
            Some(&host.snapshot()),
        )
        .unwrap();
        let expected = host.snapshot();
        drop(host);
        guest.disconnect();
        let loaded = restore_global_checkpoint(
            &context,
            &checkpoint,
            CheckpointExpectation::host(Some(world.network()), 0),
        )
        .unwrap();
        let LoadedAuthority::Host(frost_host) = loaded.authority else {
            panic!("checkpoint did not return exclusively host authority")
        };
        let mut restored = GlobalCoopHost::restore_checkpoint(
            address,
            world,
            &profile,
            &terrain,
            frost_host,
            loaded.economy,
        )
        .unwrap();
        assert_eq!(restored.snapshot().frost, expected.frost);
        assert_eq!(restored.snapshot().world, expected.world);
        guest.reconnect(restored.join_ticket()).unwrap();
        pump(
            &mut restored,
            &mut guest,
            &terrain,
            Default::default(),
            |_, g, _, _| g.session() == Some(2),
        );
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            restored.surface().snapshot()
        );
        println!(
            "E249_CHECKPOINT_COOP matching_profile=true old_profile=denied changed_story=denied host_authority=true rejoin_session=2 exact_mask=true"
        );
    }

    #[test]
    fn observed_spherical_coop_exact_story_frontier_and_no_replay() {
        use global_story_adapter::GlobalStoryAdapter;
        use preview_story::StorySettings;
        use progression::{VillageMilestone, VillageStatus};
        let assets = TempRoot::new();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
        let economy = assets.economy();
        let world = GlobalCoopWorld::fresh(&profile, &economy).unwrap();
        let mut host = GlobalCoopHost::bind_fresh(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world.clone(),
            &profile,
            &terrain,
            FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap(),
            economy,
        )
        .unwrap();
        let mut guest = GlobalCoopGuest::connect(world, host.join_ticket()).unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            Default::default(),
            |_, g, _, _| g.session() == Some(1),
        );
        let story_settings = StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        };
        let mut story = GlobalStoryAdapter::new(&layout, host.surface(), &story_settings).unwrap();
        let mut witnessed = Vec::new();
        // Observe the actual host's authoritative before values, not a copied
        // later frost or a new guessed sequence. The adapter processes zero
        // accepted commands so the Story source frontier never skips them.
        let mut observed_tick = |host: &mut GlobalCoopHost, input: HostFrameInput| {
            host.tick_observed(&terrain, input, 0., |after, delta, before| {
                assert_eq!(before.len(), delta.frost.changed_tiles.len());
                let result = story
                    .accept_host_delta_with_frontier(
                        delta.sequence,
                        after,
                        &delta.frost,
                        before,
                        delta.authoritative_area_m2,
                    )
                    .unwrap();
                assert!(!result.replay);
                assert_eq!(
                    result.authority_new_area_m2.to_bits(),
                    delta.frost.newly_thawed_m2.to_bits()
                );
                witnessed.push((delta.sequence, delta.frost.newly_thawed_m2));
            })
            .unwrap()
        };
        guest.send_heat_hint(DVec3::Y).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.sequence() != Some(1) {
            let h = observed_tick(&mut host, Default::default());
            let g = guest.poll();
            assert_events(&h, &g);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        let a = *layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let endpoint = layout
            .roads()
            .iter()
            .find_map(|r| {
                if r.from == a.node {
                    Some(r.end)
                } else if r.to == a.node {
                    Some(r.start)
                } else {
                    None
                }
            })
            .unwrap();
        let support = WorldSupport::default();
        let settings = settings();
        let make = |metres: f64| {
            let start = step_dir(a.direction, endpoint, metres);
            let mut m = GlobalMovement::new(
                &terrain,
                &support,
                start,
                (endpoint - start * start.dot(endpoint)).normalize(),
                -1.20,
                &settings,
            )
            .unwrap();
            m.step(
                &terrain,
                &support,
                &settings,
                MovementInput {
                    crouch: true,
                    ..Default::default()
                },
                0.02,
                |_, _| false,
            )
            .unwrap();
            view(m, &settings)
        };
        let hv = make(10.);
        let gv = make(13.);
        assert!(
            guest
                .request_visible_heat(&terrain, gv, 0.50)
                .unwrap()
                .is_some()
        );
        thread::sleep(Duration::from_millis(40));
        let h = observed_tick(
            &mut host,
            HostFrameInput {
                host: Some(hv),
                guest: Some(TrustedGuestView {
                    view: gv,
                    tool_index: 0,
                }),
                host_heat_held: true,
            },
        );
        assert!(h.local_action.unwrap().unwrap().credited_m2 > 0.0099);
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.sequence() != Some(3) {
            let h = observed_tick(&mut host, guest_frame(gv));
            let g = guest.poll();
            assert_events(&h, &g);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        guest.retry_last_heat().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = observed_tick(&mut host, guest_frame(gv));
            let g = guest.poll();
            assert_events(&h, &g);
            if g.events
                .iter()
                .any(|e| matches!(e, GuestEvent::Acknowledged { .. }))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        drop(observed_tick);
        assert_eq!(witnessed.len(), 3);
        assert_eq!(witnessed[0], (1, 0.));
        assert_eq!(witnessed[1].0, 2);
        assert_eq!(witnessed[2].0, 3);
        assert!(witnessed[1].1 > 0.0099 && witnessed[2].1 > 0.0099);
        assert_eq!(host.sequence(), 3);
        assert_eq!(story.last_source_sequence(), 3);
        story
            .validate_confirmed_area(host.economy().area())
            .unwrap();
        let snapshot = story
            .checkpoint(host.surface(), host.economy().area())
            .unwrap();
        // Save all three real host views at the same authority frontier. This
        // adapter test uses explicit test files; the separate central atomic
        // checkpoint writer will own one durable production transaction.
        let paid = host.economy().area();
        let balance = host.economy().balance();
        let mask = host.surface().snapshot();
        let world = host.world().clone();
        let (record, resume) = host.capture_resume(&profile).unwrap();
        assert_eq!(resume.snapshot().sequence, story.last_source_sequence());
        assert_eq!(resume.wallet().paid_area_m2.to_bits(), paid.to_bits());
        let save_path = assets.0.join("world.forest-globe");
        let resume_path = assets.0.join("session.bin");
        let story_path = assets.0.join("story.bin");
        save::write_atomic(&save_path, &record).unwrap();
        fs::write(&resume_path, postcard::to_stdvec(&resume).unwrap()).unwrap();
        fs::write(&story_path, postcard::to_stdvec(&snapshot).unwrap()).unwrap();
        guest.disconnect();
        drop(host);
        drop(story);
        let loaded = load_global(&save_path, &profile, &assets.0, false).unwrap();
        let witness: GlobalCoopResume =
            postcard::from_bytes(&fs::read(&resume_path).unwrap()).unwrap();
        let restored_story = postcard::from_bytes(&fs::read(&story_path).unwrap()).unwrap();
        let mut host = GlobalCoopHost::restore_resume(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world,
            &profile,
            &terrain,
            witness,
            loaded,
        )
        .unwrap();
        let story = GlobalStoryAdapter::restore_host(
            &layout,
            host.surface(),
            &story_settings,
            restored_story,
            host.economy().area(),
        )
        .unwrap();
        guest.reconnect(host.join_ticket()).unwrap();
        let mut rejoin_callbacks = 0usize;
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.session() != Some(2) || guest.sequence() != Some(3) {
            let h = host
                .tick_observed(&terrain, Default::default(), 0., |_, _, _| {
                    rejoin_callbacks += 1
                })
                .unwrap();
            let g = guest.poll();
            assert_events(&h, &g);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        guest.request_resume().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = host
                .tick_observed(&terrain, Default::default(), 0., |_, _, _| {
                    rejoin_callbacks += 1
                })
                .unwrap();
            let g = guest.poll();
            assert_events(&h, &g);
            if g.events
                .iter()
                .any(|e| matches!(e, GuestEvent::Recovered { .. }))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(rejoin_callbacks, 0);
        assert_eq!(guest.surface().unwrap().snapshot(), mask);
        assert_eq!(host.surface().snapshot(), mask);
        assert_eq!(host.economy().area().to_bits(), paid.to_bits());
        assert_eq!(host.economy().balance().to_bits(), balance.to_bits());
        assert_eq!(
            story
                .checkpoint(host.surface(), host.economy().area())
                .unwrap(),
            snapshot
        );
        assert_eq!(story.last_source_sequence(), host.sequence());
        println!(
            "E249_GLOBAL_COOP_STORY accepted_witnesses={} denied_zero_observed=true positive_observed=2 replay_callbacks=0 story_seq={} host_seq={} paid_m2={:.9} exact_story_disk_restore=true rejoin_session=2 rejoin_recovery_callbacks={rejoin_callbacks}",
            witnessed.len(),
            story.last_source_sequence(),
            host.sequence(),
            host.economy().area()
        );
    }

    #[test]
    fn actual_spherical_global_coop_earned_wallet_duplicate_and_disk_rejoin() {
        let assets = TempRoot::new();
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
        let economy = assets.economy();
        let world = GlobalCoopWorld::fresh(&profile, &economy).unwrap();
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let mut host = GlobalCoopHost::bind_fresh(
            address,
            world.clone(),
            &profile,
            &terrain,
            FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap(),
            economy,
        )
        .unwrap();
        // Independent guest computes expected profile from tracked config, not host wallet.
        let ticket = host.join_ticket();
        let guest_world =
            GlobalCoopWorld::for_network(&profile, &assets.economy(), ticket.world).unwrap();
        assert_eq!(world, guest_world);
        let sandbox = ForestEconomy::load(&assets.0, true).unwrap();
        assert!(GlobalCoopWorld::for_network(&profile, &sandbox, ticket.world).is_err());
        let mut guest = GlobalCoopGuest::connect(guest_world, ticket).unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            Default::default(),
            |_, g, _, _| g.session() == Some(1),
        );
        sync(&mut host, &mut guest, &terrain);
        assert_eq!(host.economy().area(), 0.);
        assert!(host.purchase(1, false).is_err());
        assert!(host.purchase(1, true).is_err());

        // Actual seeded globe and route. Host simulates each camera in body space;
        // no guest packet authorizes its own pose or equipment. Empty support and
        // no blocker represent outdoor road approach; native GLB blockers remain
        // a separate binding, tested below with explicit trusted first-hit denial.
        let home = *layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let endpoint = layout
            .roads()
            .iter()
            .find_map(|r| {
                if r.from == home.node {
                    Some(r.end)
                } else if r.to == home.node {
                    Some(r.start)
                } else {
                    None
                }
            })
            .unwrap();
        let support = WorldSupport::default();
        let settings = settings();
        let a = step_dir(home.direction, endpoint, 10.);
        let b = step_dir(home.direction, endpoint, 13.);
        let mut host_player = GlobalMovement::new(
            &terrain,
            &support,
            a,
            (endpoint - a * a.dot(endpoint)).normalize(),
            -1.20,
            &settings,
        )
        .unwrap();
        let mut guest_player = GlobalMovement::new(
            &terrain,
            &support,
            b,
            (endpoint - b * b.dot(endpoint)).normalize(),
            -1.20,
            &settings,
        )
        .unwrap();
        let host_standing = view(host_player, &settings);
        let guest_standing = view(guest_player, &settings);
        // Raw guest target without trusted pose, standing out of reach, explicit
        // solid occlusion and unowned tool all remain zero authority deltas.
        guest.send_heat_hint(guest_standing.camera.up).unwrap();
        let (credit, denial) =
            await_guest_shot(&mut host, &mut guest, &terrain, Default::default());
        assert_eq!((credit, denial), (0., Some(HeatDenial::NoTrustedContact)));
        guest.send_heat_hint(guest_standing.camera.up).unwrap();
        assert_eq!(
            await_guest_shot(&mut host, &mut guest, &terrain, guest_frame(guest_standing)).0,
            0.
        );
        assert!(
            host.tick(
                &terrain,
                HostFrameInput {
                    host: Some(host_standing),
                    host_heat_held: true,
                    ..Default::default()
                },
                0.
            )
            .unwrap()
            .local_action
            .is_none()
        );
        host_player
            .step(
                &terrain,
                &support,
                &settings,
                MovementInput {
                    crouch: true,
                    ..Default::default()
                },
                0.02,
                |_, _| false,
            )
            .unwrap();
        guest_player
            .step(
                &terrain,
                &support,
                &settings,
                MovementInput {
                    crouch: true,
                    ..Default::default()
                },
                0.02,
                |_, _| false,
            )
            .unwrap();
        let gview = view(guest_player, &settings);
        let hview = view(host_player, &settings);
        let mut blocked = gview;
        blocked.scene_blocker_m = Some(0.10);
        assert!(
            guest
                .request_visible_heat(&terrain, blocked, 0.5)
                .unwrap()
                .is_none()
        );
        guest.send_heat_hint(gview.camera.up).unwrap();
        assert_eq!(
            await_guest_shot(&mut host, &mut guest, &terrain, guest_frame(blocked)).0,
            0.
        );
        guest.send_heat_hint(gview.camera.up).unwrap();
        assert_eq!(
            await_guest_shot(
                &mut host,
                &mut guest,
                &terrain,
                HostFrameInput {
                    guest: Some(TrustedGuestView {
                        view: gview,
                        tool_index: 1
                    }),
                    ..Default::default()
                }
            )
            .0,
            0.
        );
        guest.send_heat_hint(-gview.camera.up).unwrap();
        assert_eq!(
            await_guest_shot(&mut host, &mut guest, &terrain, guest_frame(gview)),
            (0., Some(HeatDenial::WrongAim))
        );
        assert_eq!(host.economy().area(), 0.);
        // Issue both heat inputs before either can be accepted: queue the real
        // WebSocket guest intent and submit the host held input with the same
        // simulated clock. With normal worker scheduling both are processed
        // in one poll; if the socket arrives later, no clock advances while
        // the guest command completes. Both independent gates earn once.
        assert!(
            guest
                .request_visible_heat(&terrain, gview, 0.50)
                .unwrap()
                .is_some()
        );
        let before_seq = host.sequence();
        thread::sleep(Duration::from_millis(40));
        let simultaneous = host
            .tick(
                &terrain,
                HostFrameInput {
                    host: Some(hview),
                    guest: Some(TrustedGuestView {
                        view: gview,
                        tool_index: 0,
                    }),
                    host_heat_held: true,
                },
                0.0,
            )
            .unwrap();
        let local = simultaneous
            .local_action
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap();
        assert!(local.denial.is_none());
        let first = local.credited_m2;
        let same_frame = simultaneous
            .network_events
            .iter()
            .any(|e| matches!(e, HostEvent::Heat(_)));
        let deltas: Vec<_> = simultaneous.accepted_deltas().collect();
        assert!(
            deltas
                .windows(2)
                .all(|p| p[0].sequence + 1 == p[1].sequence)
        );
        let mut remote = None;
        for event in &simultaneous.network_events {
            if let HostEvent::Heat(action) = event {
                assert!(action.denial.is_none());
                remote = Some(action.credited_m2);
            }
        }
        let second = match remote {
            Some(v) => {
                sync(&mut host, &mut guest, &terrain);
                v
            }
            None => {
                let (v, denial) =
                    await_guest_shot(&mut host, &mut guest, &terrain, guest_frame(gview));
                assert!(denial.is_none());
                v
            }
        };
        assert_eq!(host.sequence(), before_seq + 2);
        assert!((host.economy().area() - (first + second)).abs() < 1e-10);
        assert!((0.0099..=0.01).contains(&first));
        assert!((0.0099..=0.01).contains(&second));
        let paid = host.economy().area();
        let seq = host.sequence();
        guest.retry_last_heat().unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            guest_frame(gview),
            |_, _, _, g| {
                g.events
                    .iter()
                    .any(|e| matches!(e, GuestEvent::Acknowledged { .. }))
            },
        );
        assert_eq!(host.sequence(), seq);
        assert_eq!(host.economy().area().to_bits(), paid.to_bits());
        // The visible hit can move as snow recedes; wait for its stationary
        // fully cleared cap before claiming that a new intent paid exactly zero.
        let mut stationary_zero = false;
        for _ in 0..12 {
            cooldown(&mut host, &mut guest, &terrain);
            if guest_shot(&mut host, &mut guest, &terrain, gview) == 0. {
                stationary_zero = true;
                break;
            }
        }
        assert!(stationary_zero, "stationary guest cap did not stabilize");
        let stabilized = host.economy().area();
        let old_mask = host.surface().snapshot();
        cooldown(&mut host, &mut guest, &terrain);
        assert_eq!(guest_shot(&mut host, &mut guest, &terrain, gview), 0.);
        assert_eq!(host.economy().area().to_bits(), stabilized.to_bits());
        assert_eq!(host.surface().snapshot(), old_mask);

        // Alternate actual host-side simulated movement and host/guest breath
        // on the seeded road; no fake balance or separate peer wallet. Continue
        // until shared *earned* funds legitimately buy the first upgrade.
        let mut traveled = 0.;
        let mut host_paid = first;
        let mut guest_paid = host.economy().area() - first;
        for i in 0..80 {
            if host.economy().balance() >= 0.30 {
                break;
            }
            cooldown(&mut host, &mut guest, &terrain);
            if i % 2 == 0 {
                traveled += advance(&mut host_player, &terrain, &support, &settings);
                host_paid += host_shot(
                    &mut host,
                    &mut guest,
                    &terrain,
                    view(host_player, &settings),
                );
            } else {
                traveled += advance(&mut guest_player, &terrain, &support, &settings);
                guest_paid += guest_shot(
                    &mut host,
                    &mut guest,
                    &terrain,
                    view(guest_player, &settings),
                );
            }
        }
        assert!(traveled > 1. && host_paid > 0. && guest_paid > 0.);
        let area = host.economy().area();
        assert!(
            area >= 0.30 && host_paid < 0.30 && guest_paid < 0.30,
            "both peers must contribute to normal purchase: {host_paid} + {guest_paid}"
        );
        assert!((area - host_paid - guest_paid).abs() < 1e-10);
        assert!(host.purchase(1, true).unwrap());
        host.select_host(1, true).unwrap();
        assert_eq!(host.economy().selected().id, "feuerstock");
        let cash = host.economy().balance();
        assert!((cash - (area - 0.30)).abs() < 1e-10);
        sync(&mut host, &mut guest, &terrain);
        // The last guest cap remains a verified stationary target for restored
        // duplicate testing, independent of the host's upgraded selection.
        let final_guest_view = view(guest_player, &settings);
        for _ in 0..12 {
            cooldown(&mut host, &mut guest, &terrain);
            if guest_shot(&mut host, &mut guest, &terrain, final_guest_view) == 0. {
                break;
            }
        }
        cooldown(&mut host, &mut guest, &terrain);
        assert_eq!(
            guest_shot(&mut host, &mut guest, &terrain, final_guest_view),
            0.
        );
        let exact_area = host.economy().area();
        let exact_cash = host.economy().balance();
        let exact_seq = host.sequence();
        let exact_mask = host.surface().snapshot();
        // True global FORESTV1 save on disk; paired frontier separately persisted
        // and restored with existing codecs. No production/native pair writer is
        // claimed yet; forced mismatch is rejected *before* opening a listener.
        let (record, resume) = host.capture_resume(&profile).unwrap();
        let save_path = assets.0.join("world.forest-globe");
        let resume_path = assets.0.join("session.bin");
        save::write_atomic(&save_path, &record).unwrap();
        fs::write(&resume_path, postcard::to_stdvec(&resume).unwrap()).unwrap();
        let load = || load_global(&save_path, &profile, &assets.0, false).unwrap();
        let witness = || -> GlobalCoopResume {
            postcard::from_bytes(&fs::read(&resume_path).unwrap()).unwrap()
        };
        let mut wrong_wallet = load();
        assert!(wrong_wallet.economy.select(0));
        assert!(
            GlobalCoopHost::restore_resume(
                address,
                world.clone(),
                &profile,
                &terrain,
                witness(),
                wrong_wallet
            )
            .is_err()
        );
        // A physically valid alternative mask on the opposite cube faces has
        // equal cell solid angles. Even equal area and valid wallet cannot
        // resume it against the captured replica frontier.
        let mut wrong_mask = load();
        let mut mirrored = wrong_mask.frost.snapshot();
        use thaw::FrostFace;
        for tile in &mut mirrored.tiles {
            tile.key.face = match tile.key.face {
                FrostFace::PosX => FrostFace::NegX,
                FrostFace::NegX => FrostFace::PosX,
                FrostFace::PosY => FrostFace::NegY,
                FrostFace::NegY => FrostFace::PosY,
                FrostFace::PosZ => FrostFace::NegZ,
                FrostFace::NegZ => FrostFace::PosZ,
            };
        }
        mirrored.tiles.sort_by_key(|t| t.key);
        assert_ne!(mirrored, exact_mask);
        wrong_mask.frost = FrostSurface::from_snapshot(mirrored).unwrap();
        assert!(
            global_save_adapter::capture_global(&profile, &wrong_mask.frost, &wrong_mask.economy)
                .is_ok()
        );
        assert!(
            GlobalCoopHost::restore_resume(
                address,
                world.clone(),
                &profile,
                &terrain,
                witness(),
                wrong_mask
            )
            .is_err()
        );
        let wrong_world = GlobalCoopWorld::for_network(
            &profile,
            &assets.economy(),
            replica::WorldIdentity {
                epoch: if world.network().epoch == 1 { 2 } else { 1 },
                profile: world.network().profile,
            },
        )
        .unwrap();
        assert!(
            GlobalCoopHost::restore_resume(
                address,
                wrong_world,
                &profile,
                &terrain,
                witness(),
                load()
            )
            .is_err()
        );
        guest.disconnect();
        assert!(guest.surface().is_none());
        drop(host);
        let mut host =
            GlobalCoopHost::restore_resume(address, world, &profile, &terrain, witness(), load())
                .unwrap();
        assert_eq!(host.sequence(), exact_seq);
        assert_eq!(host.surface().snapshot(), exact_mask);
        assert_eq!(host.economy().area().to_bits(), exact_area.to_bits());
        assert_eq!(host.economy().balance().to_bits(), exact_cash.to_bits());
        assert_eq!(host.economy().selected().id, "feuerstock");
        guest.reconnect(host.join_ticket()).unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            Default::default(),
            |h, g, _, _| g.session() == Some(2) && g.sequence() == Some(h.sequence()),
        );
        sync(&mut host, &mut guest, &terrain);
        cooldown(&mut host, &mut guest, &terrain);
        assert_eq!(
            guest_shot(&mut host, &mut guest, &terrain, final_guest_view),
            0.
        );
        assert_eq!(host.economy().area().to_bits(), exact_area.to_bits());
        assert_eq!(host.surface().snapshot(), exact_mask);
        assert_eq!(host.economy().balance().to_bits(), exact_cash.to_bits());
        guest.request_resume().unwrap();
        pump(
            &mut host,
            &mut guest,
            &terrain,
            Default::default(),
            |_, _, _, g| {
                g.events
                    .iter()
                    .any(|e| matches!(e, GuestEvent::Recovered { .. }))
            },
        );
        sync(&mut host, &mut guest, &terrain);
        assert_eq!(host.economy().area().to_bits(), exact_area.to_bits());
        println!(
            "E249_GLOBAL_COOP host_first={first:.9} guest_first={second:.9} travel_m={traveled:.3} host_earned={host_paid:.9} guest_earned={guest_paid:.9} bought=feuerstock restored_area={exact_area:.9} cash={exact_cash:.9} old_seq={exact_seq} new_seq={} sessions=2 simultaneous_inputs=true same_host_frame={same_frame} duplicate=0 rejoin_repeat=0 exact_mask=true paired_wallet_mask_mismatch=denied",
            host.sequence()
        );
    }
}
