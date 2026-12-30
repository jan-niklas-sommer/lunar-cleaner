#![allow(dead_code)]
#[path = "../src/forest_planet/global_paged_replica.rs"]
mod global_paged_replica;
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
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
#[path = "../src/forest_planet/global_object_replica.rs"]
mod global_object_replica;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
#[path = "../src/forest_planet/global_peer_support.rs"]
mod global_peer_support;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
#[path = "../src/forest_planet/global_session_bridge.rs"]
mod global_session_bridge;
#[path = "../src/forest_planet/global_session_controls.rs"]
mod global_session_controls;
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
mod global_pose_wire_tests {
    use super::*;
    use global_coop_adapter::{body_pose_camera, body_pose_from_movement, body_pose_from_peer};
    use global_gameplay_runtime::RuntimeInput;
    use global_movement::{MovementInput, MovementSettings};
    use global_save_adapter::global_save_profile;
    use global_session_bridge::*;
    use global_session_controls::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_story::StorySettings;
    use preview_world_support::WorldSupport;
    use progression::{VillageMilestone, VillageStatus};
    use std::{
        fs,
        net::{Ipv4Addr, SocketAddrV4},
        path::{Path, PathBuf},
        sync::OnceLock,
        thread,
        time::{Duration, Instant},
    };
    use terrain::ForestTerrain;
    use transport::{BodyPose, HostPacket, SessionBinding};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "E249-session-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            let raw = std::process::Command::new("git")
                .args([
                    "-C",
                    env!("CARGO_MANIFEST_DIR"),
                    "show",
                    "HEAD:assets/balancing.toml",
                ])
                .output()
                .unwrap();
            assert!(raw.status.success());
            fs::write(path.join("balancing.toml"), raw.stdout).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            for name in [
                "balancing.toml",
                "solo.forest-globe-checkpoint",
                "host.forest-globe-checkpoint",
                "guest.forest-globe-checkpoint",
            ] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
    fn world() -> &'static (
        ForestTerrain,
        ForestLayout,
        global_save_adapter::GlobalSaveProfile,
        StorySettings,
    ) {
        static W: OnceLock<(
            ForestTerrain,
            ForestLayout,
            global_save_adapter::GlobalSaveProfile,
            StorySettings,
        )> = OnceLock::new();
        W.get_or_init(|| {
            let t = ForestTerrain::new(42, 2000.).unwrap();
            let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
            let p = global_save_profile(&t, &l, 0.15).unwrap();
            let story = StorySettings {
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
            (t, l, p, story)
        })
    }
    fn start<'a>(asset: &'a Path, support: &'a WorldSupport, metres: f64) -> SessionStart<'a> {
        let (terrain, layout, profile, story_settings) = world();
        let home = layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let end = layout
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
        let tangent = (end - home.direction * home.direction.dot(end)).normalize();
        let a = metres / 2000.;
        let direction = (home.direction * a.cos() + tangent * a.sin()).normalize();
        let heading = (end - direction * direction.dot(end)).normalize();
        SessionStart {
            profile,
            terrain,
            layout,
            support,
            story_settings,
            asset_root: asset,
            sandbox: false,
            spawn: SessionSpawn {
                direction,
                heading,
                pitch: -1.35,
                movement_settings: MovementSettings {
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
                    max_substep_distance_m: 0.10,
                    max_pitch_rad: 1.35,
                    swim: None,
                },
            },
        }
    }
    fn frame(
        c: &mut GlobalSessionControls,
        s: &mut GlobalSessionBridge,
        ctx: &SessionStart,
        input: RuntimeInput,
        dt: f64,
    ) -> ControlsTick {
        let f = c
            .tick(
                s,
                ctx.terrain,
                ctx.support,
                ControlFrame {
                    local: input,
                    simulation_paused: false,
                },
                dt,
                |_, _| false,
                |_, _| None,
            )
            .unwrap();
        assert!(
            f.session.authority_fault.is_none(),
            "{:?}",
            f.session.authority_fault
        );
        assert!(c.fault().is_none(), "{:?}", c.fault());
        f
    }
    fn assert_stationary_body(actual: BodyPose, expected: BodyPose) {
        // The wire codec itself is bit-exact below. Later stationary native
        // movement ticks can re-normalize the camera basis at f64 roundoff.
        assert_eq!(actual.foot_body, expected.foot_body);
        assert_eq!(actual.camera_origin, expected.camera_origin);
        assert_eq!(
            (actual.grounded, actual.crouched),
            (expected.grounded, expected.crouched)
        );
        for (a, b) in [
            (actual.heading, expected.heading),
            (actual.camera_forward, expected.camera_forward),
            (actual.camera_up, expected.camera_up),
            (actual.camera_right, expected.camera_right),
        ] {
            assert!(
                (bevy::math::DVec3::from_array(a) - bevy::math::DVec3::from_array(b)).length()
                    <= 1e-12
            );
        }
    }
    #[test]
    fn actual_controller_confirmed_pose_camera_avatar_rejoin() {
        let temp = Temp::new();
        let support = WorldSupport::default();
        let ctx = start(&temp.0, &support, 10.);
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let (mut hc, mut host) = GlobalSessionControls::fresh_host(&ctx, addr).unwrap();
        let ticket = hc.private_join_ticket(&host).unwrap();
        let (mut gc, mut guest) = GlobalSessionControls::join_guest(&ctx, ticket).unwrap();
        assert!(gc.presentation_camera(&guest).is_none());
        assert!(gc.hud(&guest).unwrap().confirmed_remote_pose.is_none());
        let crouch = RuntimeInput {
            movement: MovementInput {
                crouch: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            let g = frame(&mut gc, &mut guest, &ctx, crouch, 0.02);
            if g.hud.confirmed_local_pose.is_some_and(|p| p.crouched)
                && g.hud.confirmed_remote_pose.is_some()
            {
                break;
            }
            assert!(Instant::now() < deadline, "no confirmed crouch pose");
            thread::sleep(Duration::from_millis(2));
        }
        let initial = gc.hud(&guest).unwrap();
        assert_eq!(initial.guest_session, Some(1));
        assert!(initial.confirmed_pose_sequence.unwrap() >= 1);
        assert_eq!(
            gc.presentation_camera(&guest),
            Some(body_pose_camera(&initial.confirmed_local_pose.unwrap()))
        );
        assert_eq!(
            initial.confirmed_remote_pose,
            Some(body_pose_from_movement(
                host.runtime().movement(),
                host.runtime().settings()
            ))
        );
        // Both independently move; confirmed guest body comes from real host
        // peer authority, confirmed remote avatar from actual host runtime.
        let guest_move = RuntimeInput {
            movement: MovementInput {
                forward: 0.5,
                crouch: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let host_move = RuntimeInput {
            movement: MovementInput {
                right: 0.5,
                ..Default::default()
            },
            ..Default::default()
        };
        for _ in 0..35 {
            frame(&mut hc, &mut host, &ctx, host_move, 0.02);
            frame(&mut gc, &mut guest, &ctx, guest_move, 0.02);
            thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..30 {
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            frame(&mut gc, &mut guest, &ctx, crouch, 0.02);
            thread::sleep(Duration::from_millis(2));
        }
        let settled = gc.hud(&guest).unwrap();
        let actual_remote = hc.hud(&host).unwrap().authoritative_remote_pose.unwrap();
        assert_stationary_body(
            settled.confirmed_local_pose.unwrap(),
            body_pose_from_peer(&actual_remote),
        );
        assert_stationary_body(
            settled.confirmed_remote_pose.unwrap(),
            body_pose_from_movement(host.runtime().movement(), host.runtime().settings()),
        );
        assert!(actual_remote.distance_m > 0.1);
        assert_ne!(initial.confirmed_local_pose, settled.confirmed_local_pose);
        assert_ne!(initial.confirmed_remote_pose, settled.confirmed_remote_pose);
        let snapshot = *guest.confirmed_guest_poses().unwrap();
        assert!(
            snapshot.host_tick > 0
                && snapshot.guest_simulated_through > 0
                && snapshot.guest_simulated_through <= snapshot.guest_accepted_through
        );
        assert!(
            settled.confirmed_pose_sequence.unwrap() > initial.confirmed_pose_sequence.unwrap()
        );
        assert!(
            settled.confirmed_pose_sequence.unwrap() - initial.confirmed_pose_sequence.unwrap()
                <= 14,
            "10Hz pose rate"
        );
        assert_eq!(host.source_sequence(), Some(0));
        assert_eq!(host.area_m2(), Some(0.));
        assert!(settled.confirmed_balance.is_none());
        // Strict role, version, epoch/session and body basis on actual packet.
        let binding = actual_remote.binding;
        let encoded = transport::encode_host(binding, &HostPacket::PoseSnapshot(snapshot)).unwrap();
        assert!(encoded.len() <= 512);
        assert_eq!(
            transport::decode_host(binding, &encoded).unwrap(),
            HostPacket::PoseSnapshot(snapshot)
        );
        let wrong = SessionBinding::new(binding.world, binding.peer, binding.session + 1).unwrap();
        assert!(transport::decode_host(wrong, &encoded).is_err());
        let mut wrong_epoch = binding.world;
        wrong_epoch.epoch = wrong_epoch.epoch.wrapping_add(1).max(1);
        let wrong = SessionBinding::new(wrong_epoch, binding.peer, binding.session).unwrap();
        assert!(transport::decode_host(wrong, &encoded).is_err());
        let mut wrong_version = encoded.clone();
        wrong_version[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert!(transport::decode_host(binding, &wrong_version).is_err());
        let mut malformed = snapshot;
        malformed.guest.camera_up = [0., 0., 0.];
        assert!(transport::encode_host(binding, &HostPacket::PoseSnapshot(malformed)).is_err());
        // Stop host ticks entirely. A final already-queued pose may arrive
        // after that boundary on real TCP; prove >0.5s of simulated guest age
        // since the *last actual receipt*, rather than assume 8 fast polls
        // drained the worker at a particular wall-clock instant.
        let mut since_last_pose = 0.0;
        for _ in 0..32 {
            let tick = frame(&mut gc, &mut guest, &ctx, crouch, 0.1);
            let received = match &tick.session.authority {
                SessionFrameAuthority::Guest { network, .. } => network
                    .events
                    .iter()
                    .any(|e| matches!(e, preview_coop::GuestEvent::PoseConfirmed { .. })),
                _ => false,
            };
            if received {
                since_last_pose = 0.0;
            } else {
                since_last_pose += 0.1;
            }
            if since_last_pose > 0.50 + 1e-10 {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            since_last_pose > 0.50 + 1e-10,
            "old host pose queue did not become idle"
        );
        assert_eq!(gc.hud(&guest).unwrap().guest_session, initial.guest_session);
        assert!(gc.presentation_camera(&guest).is_none());
        assert!(gc.hud(&guest).unwrap().confirmed_remote_pose.is_none());
        assert_eq!(host.source_sequence(), Some(0));
        gc.disconnect_guest(&mut guest).unwrap();
        assert!(guest.confirmed_guest_poses().is_none());
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            if h.hud.phase == SessionPhase::HostWaiting {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        gc.reconnect_guest(&mut guest, ticket).unwrap();
        assert!(gc.presentation_camera(&guest).is_none());
        let deadline = Instant::now() + Duration::from_secs(8);
        let new;
        loop {
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            let g = frame(&mut gc, &mut guest, &ctx, crouch, 0.02);
            if let Some(seq) = g.hud.confirmed_pose_sequence {
                new = seq;
                assert_eq!(g.hud.guest_session, Some(2));
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(new, 1);
        assert_eq!(host.source_sequence(), Some(0));
        assert_eq!(host.area_m2(), Some(0.));
        println!(
            "E249_HOST_POSE_WIRE bytes={} pose_sequence={} host_peer_distance={:.6} exact_guest_body=true exact_host_avatar=true stale_hidden=true rejoin_sequence=1 epoch_session_version_rejected=true no_receipt=true",
            encoded.len(),
            snapshot.sequence,
            actual_remote.distance_m
        );
    }
    fn object_fixture() -> (
        std::sync::Arc<ForestTerrain>,
        std::sync::Arc<ForestLayout>,
        global_object_frost::ObjectMarkSnapshot,
        global_object_frost::ObjectMarkSnapshot,
    ) {
        use bevy::prelude::Vec3;
        use global_decor_stream::DecorId;
        use global_object_frost::{GlobalObjectMarks, ObjectMarkEntry, ObjectMarkSnapshot};
        let t = std::sync::Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let l =
            std::sync::Arc::new(ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap());
        let plant = (0..l.coarse_cell_count())
            .find_map(|i| {
                l.vegetation_for_cell(&t, layout::NodeId(i as u32))
                    .first()
                    .map(|a| DecorId::Vegetation(a.id))
            })
            .unwrap();
        let home = l.villages().iter().find(|h| h.is_homebase).unwrap();
        let v = preview_world_placements::place_village(&l, &t, home.id).unwrap();
        let house = DecorId::Building(v.buildings[0].id);
        let row = |id, p, r| ObjectMarkEntry {
            id,
            point_m: p,
            radius_m: r,
        };
        let old = GlobalObjectMarks::from_snapshot(
            ObjectMarkSnapshot {
                revision: 2,
                entries: vec![
                    row(plant, Vec3::ZERO, 0.2),
                    row(house, Vec3::new(0., -0., 0.), 0.2),
                ],
            },
            |_| true,
        )
        .unwrap()
        .snapshot();
        let new = GlobalObjectMarks::from_snapshot(
            ObjectMarkSnapshot {
                revision: 4,
                entries: vec![
                    row(plant, Vec3::ZERO, 0.2),
                    row(house, Vec3::new(0., -0., 0.), 0.8),
                    row(house, Vec3::X, 0.1),
                ],
            },
            |_| true,
        )
        .unwrap()
        .snapshot();
        (t, l, old, new)
    }
    fn wire_delta(d: &global_object_replica::ObjectReplicaDelta) -> transport::ObjectWireDelta {
        global_coop_adapter::object_delta_to_wire(
            d.base_revision,
            d.revision,
            d.edits.iter().map(|e| {
                (
                    e.index,
                    global_object_frost::ObjectMarkEntry {
                        id: e.id,
                        point_m: e.point_m,
                        radius_m: e.radius_m,
                    },
                )
            }),
        )
        .unwrap()
    }
    fn apply_wire(
        replica: &mut global_object_replica::GuestObjectReplica,
        binding: SessionBinding,
        packet: transport::ObjectHostPacket,
    ) {
        use global_object_replica::{ObjectMarkEdit, ObjectReplicaDelta};
        match packet {
            transport::ObjectHostPacket::Snapshot { sequence, snapshot } => replica
                .install_snapshot(
                    binding,
                    sequence,
                    global_coop_adapter::object_snapshot_from_wire(snapshot),
                )
                .unwrap(),
            transport::ObjectHostPacket::Delta { sequence, delta } => replica
                .apply_delta(
                    binding,
                    sequence,
                    ObjectReplicaDelta {
                        base_revision: delta.base_revision,
                        revision: delta.revision,
                        edits: delta
                            .edits
                            .into_iter()
                            .map(|e| {
                                let row = global_coop_adapter::object_mark_from_wire(e.mark);
                                ObjectMarkEdit {
                                    id: row.id,
                                    index: e.index,
                                    point_m: row.point_m,
                                    radius_m: row.radius_m,
                                }
                            })
                            .collect(),
                    },
                )
                .unwrap(),
        }
    }
    #[test]
    fn object_v4_exact_fixed_codec_and_bounds_preserve_legacy_packet_lane() {
        use transport::*;
        let (_t, _l, old, new) = object_fixture();
        let b = SessionBinding::new(
            replica::WorldIdentity {
                epoch: 42,
                profile: 88,
            },
            2,
            1,
        )
        .unwrap();
        assert_eq!(MAX_OBJECT_WIRE_MARKS, global_object_frost::MAX_OBJECT_MARKS);
        assert_eq!(
            MAX_OBJECT_WIRE_EDITS,
            global_object_replica::MAX_OBJECT_REPLICA_EDITS
        );
        let packet = ObjectHostPacket::Snapshot {
            sequence: 0,
            snapshot: global_coop_adapter::object_snapshot_to_wire(&old).unwrap(),
        };
        let encoded = encode_object_host(b, &packet).unwrap();
        assert_eq!(encoded.len(), 52 + 21 + 2 * 30);
        assert!(is_object_frame(&encoded));
        assert_eq!(decode_object_host(b, &encoded).unwrap(), packet);
        let decoded = decode_object_host(b, &encoded).unwrap();
        let ObjectHostPacket::Snapshot { snapshot, .. } = decoded else {
            panic!()
        };
        let decoded = global_coop_adapter::object_snapshot_from_wire(snapshot);
        assert_eq!(decoded, old);
        assert_eq!(decoded.entries[1].point_m.y.to_bits(), (-0.0f32).to_bits());
        assert!(decode_host(b, &encoded).is_err());
        assert!(decode_guest(b, &encoded).is_err());
        let mut wrong = b;
        wrong.session += 1;
        assert!(decode_object_host(wrong, &encoded).is_err());
        wrong = b;
        wrong.world.epoch += 1;
        assert!(decode_object_host(wrong, &encoded).is_err());
        let mut count_attack = encoded.clone();
        count_attack[69..73].copy_from_slice(&((MAX_OBJECT_WIRE_MARKS + 1) as u32).to_le_bytes());
        assert_eq!(
            decode_object_host(b, &count_attack),
            Err(WireError::Oversize)
        );
        let mut count_mismatch = encoded.clone();
        count_mismatch[69..73].copy_from_slice(&1u32.to_le_bytes());
        assert!(decode_object_host(b, &count_mismatch).is_err());
        let mut reserved = encoded.clone();
        reserved[73 + 9] = 1;
        assert!(decode_object_host(b, &reserved).is_err());
        let mut wrong_version = encoded.clone();
        wrong_version[8..12].copy_from_slice(&FOREST_WIRE_VERSION.to_le_bytes());
        assert!(decode_object_host(b, &wrong_version).is_err());
        let mut guest_write = encoded.clone();
        guest_write[12] = 1;
        assert!(decode_guest(b, &guest_write).is_err());
        let delta = wire_delta(
            &global_object_replica::ObjectReplicaDelta::between(&old, &new)
                .unwrap()
                .unwrap(),
        );
        let dp = ObjectHostPacket::Delta {
            sequence: 1,
            delta: delta.clone(),
        };
        let dbytes = encode_object_host(b, &dp).unwrap();
        assert_eq!(dbytes.len(), 52 + 29 + 2 * 32);
        assert_eq!(decode_object_host(b, &dbytes).unwrap(), dp);
        let mut malformed = delta.clone();
        malformed.edits.push(malformed.edits[0]);
        malformed.revision += 1;
        assert!(
            encode_object_host(
                b,
                &ObjectHostPacket::Delta {
                    sequence: 1,
                    delta: malformed
                }
            )
            .is_err()
        );
        let mut invalid_count = dbytes.clone();
        invalid_count[77..81].copy_from_slice(&((MAX_OBJECT_WIRE_EDITS + 1) as u32).to_le_bytes());
        assert_eq!(
            decode_object_host(b, &invalid_count),
            Err(WireError::Oversize)
        );
        let opt = encode_guest(b, &GuestRequest::EnableObjectReplication).unwrap();
        assert_eq!(
            decode_guest(b, &opt).unwrap().request(),
            &GuestRequest::EnableObjectReplication
        );
        let legacy = encode_guest(b, &GuestRequest::Resume { after_sequence: 0 }).unwrap();
        assert_eq!(
            u32::from_le_bytes(legacy[8..12].try_into().unwrap()),
            FOREST_WIRE_VERSION
        );
        assert_eq!(
            decode_guest(b, &legacy).unwrap().request(),
            &GuestRequest::Resume { after_sequence: 0 }
        );
        let pose = encode_guest(b, &GuestRequest::EnablePoseReplication).unwrap();
        assert_eq!(
            u32::from_le_bytes(pose[8..12].try_into().unwrap()),
            POSE_WIRE_VERSION
        );
        assert_eq!(
            decode_guest(b, &pose).unwrap().request(),
            &GuestRequest::EnablePoseReplication
        );
        println!(
            "E249_OBJECT_V4_CODEC snapshot_bytes={} delta_bytes={} exact_bits=true bounds_before_records=true legacy_optin_versions=1,3,4",
            encoded.len(),
            dbytes.len()
        );
    }
    #[test]
    fn object_v4_actual_tcp_opt_in_exact_snapshot_delta_and_rejoin_no_paid_area() {
        use bevy::{math::DVec3, prelude::Vec3};
        use global_object_frost::{ConfirmedObjectFrostRead, ObjectFrostSite, ObjectSurface};
        use global_object_replica::GuestObjectReplica;
        use preview_coop::{GuestEvent, HostEvent, PreviewCoopGuest, PreviewCoopHost};
        let temp = Temp::new();
        let (t, l, old, new) = object_fixture();
        let mut economy = preview_economy::ForestEconomy::load(&temp.0, false).unwrap();
        let world = replica::WorldIdentity {
            epoch: 42,
            profile: 88,
        };
        let mut host = PreviewCoopHost::bind(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world,
            thaw::FrostSurface::new(2000., thaw::FINE_FACE_RESOLUTION).unwrap(),
            &economy,
        )
        .unwrap();
        let ticket = host.join_ticket();
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        let wait = |host: &mut PreviewCoopHost,
                    guest: &mut PreviewCoopGuest,
                    economy: &mut preview_economy::ForestEconomy,
                    condition: &mut dyn FnMut(
            &PreviewCoopHost,
            &PreviewCoopGuest,
            &[GuestEvent],
        ) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                let he = host.poll(0.02, economy);
                assert!(
                    !he.iter().any(|e| matches!(e, HostEvent::Error(_))),
                    "{he:?}"
                );
                let ge = guest.poll();
                assert!(
                    !ge.iter().any(|e| matches!(e, GuestEvent::Error(_))),
                    "{ge:?}"
                );
                if condition(host, guest, &ge) {
                    break;
                }
                assert!(Instant::now() < deadline, "object lane timeout");
                thread::sleep(Duration::from_millis(2));
            }
        };
        wait(&mut host, &mut guest, &mut economy, &mut |_, g, _| {
            g.binding().is_some()
        });
        let b = guest.binding().unwrap();
        let mut replica = GuestObjectReplica::new(b, t, l).unwrap();
        assert!(!host.object_replication_requested());
        assert!(
            !host
                .publish_object_snapshot(
                    b,
                    global_coop_adapter::object_snapshot_to_wire(&old).unwrap()
                )
                .unwrap()
        );
        assert_eq!(host.object_sent_frontier(), None);
        guest.enable_object_replication().unwrap();
        guest.enable_object_replication().unwrap();
        wait(&mut host, &mut guest, &mut economy, &mut |h, _, _| {
            h.object_replication_requested()
        });
        assert!(
            host.publish_object_snapshot(
                b,
                global_coop_adapter::object_snapshot_to_wire(&old).unwrap()
            )
            .unwrap()
        );
        assert!(
            host.publish_object_snapshot(
                b,
                global_coop_adapter::object_snapshot_to_wire(&old).unwrap()
            )
            .is_err()
        );
        let receive = |r: &mut GuestObjectReplica, ev: &[GuestEvent]| {
            for e in ev {
                if let GuestEvent::ObjectPacket { binding, packet } = e {
                    apply_wire(r, *binding, packet.clone());
                }
            }
        };
        wait(&mut host, &mut guest, &mut economy, &mut |_, _, events| {
            receive(&mut replica, events);
            replica.ready()
        });
        assert_eq!(replica.snapshot(), Some(old.clone()));
        assert_eq!(guest.object_received_frontier(), Some((0, 2)));
        assert_eq!(host.object_sent_frontier(), Some((0, 2)));
        let delta = wire_delta(
            &global_object_replica::ObjectReplicaDelta::between(&old, &new)
                .unwrap()
                .unwrap(),
        );
        assert!(host.publish_object_delta(b, delta.clone()).unwrap());
        assert!(host.publish_object_delta(b, delta.clone()).is_err());
        wait(&mut host, &mut guest, &mut economy, &mut |_, _, events| {
            receive(&mut replica, events);
            replica.accepted_sequence() == Some(1)
        });
        assert_eq!(replica.snapshot(), Some(new.clone()));
        assert_eq!(guest.object_received_frontier(), Some((1, 4)));
        assert_eq!(host.object_sent_frontier(), Some((1, 4)));
        let site = ObjectFrostSite {
            id: new.entries[1].id,
            surface: ObjectSurface::BuildingShell,
            model_point: DVec3::ZERO,
            object_point_m: Vec3::new(0.6, 0., 0.),
            body_point: DVec3::X * 2000.,
        };
        assert!(replica.scalar_at(&site).unwrap() < 255);
        assert_eq!(guest.sequence(), Some(0));
        assert_eq!(host.sequence(), 0);
        assert_eq!(economy.area(), 0.);
        assert_eq!(guest.area_m2(), Some(0.));
        guest.disconnect();
        let deadline = Instant::now() + Duration::from_secs(8);
        while host.active_binding().is_some() {
            host.poll(0.02, &mut economy);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        guest.reconnect(ticket).unwrap();
        wait(&mut host, &mut guest, &mut economy, &mut |_, g, _| {
            g.binding().is_some()
        });
        let b2 = guest.binding().unwrap();
        assert!(b2.session > b.session);
        assert_eq!(host.object_sent_frontier(), None);
        assert_eq!(guest.object_received_frontier(), None);
        replica.begin_session(b2).unwrap();
        assert!(replica.read().is_none());
        assert!(
            host.publish_object_snapshot(
                b,
                global_coop_adapter::object_snapshot_to_wire(&new).unwrap()
            )
            .is_err()
        );
        guest.enable_object_replication().unwrap();
        wait(&mut host, &mut guest, &mut economy, &mut |h, _, _| {
            h.object_replication_requested()
        });
        assert!(
            host.publish_object_snapshot(
                b2,
                global_coop_adapter::object_snapshot_to_wire(&new).unwrap()
            )
            .unwrap()
        );
        wait(&mut host, &mut guest, &mut economy, &mut |_, _, events| {
            receive(&mut replica, events);
            replica.ready()
        });
        assert_eq!(replica.snapshot(), Some(new));
        assert_eq!(replica.accepted_sequence(), Some(0));
        assert_eq!(replica.revision(), 4);
        assert_eq!(host.sequence(), 0);
        assert_eq!(guest.sequence(), Some(0));
        assert_eq!(economy.area(), 0.);
        println!(
            "E249_OBJECT_TCP optin=true actual_snapshot_delta=true rejoin_session={} object_frontier=0,4 ground_frontier=0 wallet_area=0",
            b2.session
        );
    }
    #[test]
    fn object_v4_actual_authenticated_guest_cannot_send_host_object_frame() {
        use preview_coop::{HostEvent, PreviewCoopHost};
        use std::net::TcpStream;
        use tungstenite::Message;
        let temp = Temp::new();
        let mut economy = preview_economy::ForestEconomy::load(&temp.0, false).unwrap();
        let world = replica::WorldIdentity {
            epoch: 72,
            profile: 88,
        };
        let mut host = PreviewCoopHost::bind(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world,
            thaw::FrostSurface::new(2000., thaw::FINE_FACE_RESOLUTION).unwrap(),
            &economy,
        )
        .unwrap();
        let ticket = host.join_ticket();
        let client = thread::spawn(move || {
            let stream = TcpStream::connect(ticket.address).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let (mut ws, _) =
                tungstenite::client(format!("ws://{}", ticket.address), stream).unwrap();
            let hex = ticket.token_hex();
            let mut auth = b"FSTJOIN1".to_vec();
            for i in 0..16 {
                auth.push(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap());
            }
            auth.extend(ticket.world.epoch.to_le_bytes());
            auth.extend(ticket.world.profile.to_le_bytes());
            ws.send(Message::Binary(auth.into())).unwrap();
            let Message::Binary(welcome) = ws.read().unwrap() else {
                panic!("expected authenticated welcome")
            };
            let (binding, _) = transport::decode_welcome(ticket.world, &welcome).unwrap();
            let attack = transport::encode_object_host(
                binding,
                &transport::ObjectHostPacket::Snapshot {
                    sequence: 0,
                    snapshot: transport::ObjectWireSnapshot {
                        revision: 0,
                        entries: vec![],
                    },
                },
            )
            .unwrap();
            ws.send(Message::Binary(attack.into())).unwrap();
            thread::sleep(Duration::from_millis(100));
        });
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut rejected = false;
        while Instant::now() < deadline {
            let events = host.poll(0.02, &mut economy);
            if events.iter().any(|e| matches!(e, HostEvent::Error(_))) {
                rejected = true;
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        client.join().unwrap();
        assert!(rejected, "real authenticated guest write was not rejected");
        assert!(host.active_binding().is_none());
        assert_eq!(host.sequence(), 0);
        assert_eq!(economy.area(), 0.);
        println!("E249_OBJECT_TCP guest_host_frame_rejected=true no_receipt=true");
    }
    #[test]
    fn routed_host_and_authenticated_guest_actual_roof_ground_single_clock() {
        use bevy::{
            app::TaskPoolPlugin,
            asset::{AssetPlugin, RenderAssetUsages},
            ecs::system::SystemState,
            gltf::gltf,
            math::DVec3,
            mesh::{Indices, PrimitiveTopology},
            prelude::*,
            world_serialization::WorldAsset,
        };
        use global_coop_adapter::{
            GlobalCoopGuest, GlobalCoopHost, GlobalCoopWorld, GlobalRoutedHeat, HostRouteQuery,
            HostView, RoutedGuestView, RoutedHeatContact, RoutedHostFrameInput, RoutedHostView,
        };
        use global_decor_render::{
            DecorBodyPose, DecorCurrentLod, DecorMaterials, DecorScene, GlobalDecorRender,
        };
        use global_decor_stream::{DecorAnchor, DecorDelta, DecorLod, DecorResident};
        use global_movement::CameraPose;
        use global_object_frost::{
            GlobalObjectMarks, GroundWitness, ObjectContactOutcome, ObjectFrostContact,
            frost_contact_tag,
        };
        use global_object_heat::{BodyHeatAim, HeatTarget, resolve_heat_target};
        use preview_aim::AimRay;
        use preview_coop::{AcceptedObjectPulse, GuestEvent, HeatDenial, HostEvent};
        use preview_economy::{ForestEconomy, ForestTool};
        use preview_scene_contact::SceneContactQuery;
        use preview_snow_coverage::SnowCoverageMode;
        use preview_streaming_mesh::LocalFrame;
        use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
        let temp = Temp::new();
        let (terrain, layout, profile, _) = world();
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("assets"));
        let home = layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let village = preview_world_placements::place_village(layout, terrain, home.id).unwrap();
        let mut support = WorldSupport::default();
        support.load_for_layout(terrain, layout, &village).unwrap();
        let building = village
            .buildings
            .iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap()
            .clone();
        let resident = DecorResident {
            anchor: DecorAnchor::Building(building),
            lod: DecorLod::Lod0,
        };
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: assets.to_string_lossy().into_owned(),
                ..Default::default()
            },
        ));
        app.init_asset::<WorldAsset>().init_asset::<Mesh>();
        let mut render = GlobalDecorRender::default();
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: vec![resident.clone()],
                    ..Default::default()
                },
                &support,
                terrain,
                frame,
                &DecorMaterials {
                    cube: Handle::default(),
                    step: Handle::default(),
                },
                |_, _, _| Err("roads not requested".into()),
            )
            .unwrap();
        let root = render.root(resident.id()).unwrap();
        let slot = render.frost_slot(resident.id()).unwrap();
        let scene = app
            .world()
            .get::<Children>(slot)
            .unwrap()
            .iter()
            .find(|&e| {
                app.world()
                    .get::<DecorScene>(e)
                    .is_some_and(|s| s.lod == DecorLod::Lod0)
            })
            .unwrap();
        // Actual authored frost GLB roof primitive, explicitly published as visible
        // in this CPU scene (not claiming async native GLB or GPU readiness).
        let path = assets.join(app.world().get::<Name>(scene).unwrap().as_str());
        let data = gltf::Gltf::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let node = data
            .nodes()
            .find(|n| n.mesh().is_some() && n.name().is_some_and(|n| n.starts_with("Frost_Dach_")))
            .unwrap();
        let primitive = node.mesh().unwrap().primitives().next().unwrap();
        let reader = primitive.reader(|_| data.blob.as_deref());
        let positions = reader.read_positions().unwrap().collect::<Vec<_>>();
        let indices = reader
            .read_indices()
            .map(|r| r.into_u32().collect::<Vec<_>>())
            .unwrap_or_else(|| (0..positions.len() as u32).collect());
        let mut matrix = Mat4::from_cols_array_2d(&node.transform().matrix());
        let mut ni = node.index();
        while let Some(parent) = data.nodes().find(|n| n.children().any(|c| c.index() == ni)) {
            matrix = Mat4::from_cols_array_2d(&parent.transform().matrix()) * matrix;
            ni = parent.index();
        }
        let tr = Transform::from_matrix(matrix);
        let global = GlobalTransform::from(
            app.world()
                .get::<DecorBodyPose>(root)
                .unwrap()
                .transform(frame),
        );
        app.world_mut().entity_mut(root).insert((
            global,
            InheritedVisibility::VISIBLE,
            DecorCurrentLod(DecorLod::Lod0),
        ));
        app.world_mut()
            .entity_mut(slot)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        app.world_mut()
            .entity_mut(scene)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone());
        mesh.insert_indices(Indices::U32(indices.clone()));
        let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        let mesh_global = global.mul_transform(tr);
        let e = app
            .world_mut()
            .spawn((
                Mesh3d(handle),
                tr,
                mesh_global,
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                ChildOf(scene),
            ))
            .id();
        let tag = frost_contact_tag(app.world(), e, SnowCoverageMode::Opaque)
            .unwrap()
            .unwrap();
        app.world_mut().entity_mut(e).insert(tag);
        let make_view = |origin: DVec3, forward: DVec3, height: f64| {
            let up = origin.normalize();
            let right = forward
                .cross(up)
                .try_normalize()
                .unwrap_or(home.access_heading);
            RoutedHostView {
                view: HostView {
                    camera: CameraPose {
                        origin_body: origin,
                        forward: forward.normalize(),
                        up,
                        right,
                    },
                    scene_blocker_m: None,
                    controls_enabled: true,
                },
                eye_height_m: height,
            }
        };
        let mut candidates = Vec::new();
        for tri in indices.chunks_exact(3) {
            let a = Vec3::from_array(positions[tri[0] as usize]);
            let b = Vec3::from_array(positions[tri[1] as usize]);
            let c = Vec3::from_array(positions[tri[2] as usize]);
            let Some(n) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            let model_n = matrix.transform_vector3(n).normalize();
            if model_n.y.abs() < 0.25 {
                continue;
            }
            let centre = (a + b + c) / 3.;
            let point = mesh_global.transform_point(centre);
            let outward = mesh_global
                .affine()
                .transform_vector3(if model_n.y > 0. { n } else { -n })
                .normalize();
            candidates.push((point, outward));
        }
        candidates.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
        let initial_frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let economy = ForestEconomy::load(&temp.0, false).unwrap();
        let tool = economy.selected();
        let mut rays = Vec::new();
        for (p, n) in candidates.into_iter().take(1000) {
            let view = make_view(
                frame.local_to_body((p + n * 0.25).as_dvec3()),
                frame.local_to_body((-n).as_dvec3()) - frame.origin_body(),
                0.43,
            );
            let aim = BodyHeatAim {
                frame,
                origin: view.view.camera.origin_body,
                forward: view.view.camera.forward,
                eye_height_m: view.eye_height_m,
            };
            let mut state = SystemState::<SceneContactQuery>::new(app.world_mut());
            let q = state.get(app.world()).unwrap();
            if let Ok(HeatTarget::Object(hit)) =
                resolve_heat_target(app.world(), &q, terrain, &initial_frost, tool, aim, 0.15)
            {
                if hit.site.id == resident.id()
                    && rays
                        .iter()
                        .all(|(_, old): &(RoutedHostView, ObjectFrostContact)| {
                            old.site.object_point_m.distance(hit.site.object_point_m) > 0.25
                        })
                {
                    rays.push((view, hit));
                    if rays.len() == 2 {
                        break;
                    }
                }
            }
        }
        assert_eq!(rays.len(), 2, "two actual roof points must resolve");
        let (roof_guest, guest_hit) = rays[0];
        let (roof_local, _) = rays[1];
        struct Owner<'a> {
            app: App,
            frame: LocalFrame,
            terrain: &'a ForestTerrain,
            marks: GlobalObjectMarks,
            committed: usize,
            fail_resolve: bool,
        }
        impl GlobalRoutedHeat for Owner<'_> {
            fn resolve(
                &mut self,
                query: HostRouteQuery,
                frost: &FrostSurface,
                tool: &ForestTool,
            ) -> Result<Option<RoutedHeatContact>, String> {
                if self.fail_resolve {
                    return Err("test: scene unavailable after original accepted pulse".into());
                }
                let aim = BodyHeatAim {
                    frame: self.frame,
                    origin: query.view.view.camera.origin_body,
                    forward: query.view.view.camera.forward,
                    eye_height_m: query.view.eye_height_m,
                };
                let mut state = SystemState::<SceneContactQuery>::new(self.app.world_mut());
                let q = state.get(self.app.world()).unwrap();
                match resolve_heat_target(
                    self.app.world(),
                    &q,
                    self.terrain,
                    frost,
                    tool,
                    aim,
                    0.15,
                )
                .map_err(|e| format!("{e:?}"))?
                {
                    HeatTarget::Ground(g) => Ok(Some(RoutedHeatContact::Ground(g))),
                    HeatTarget::Object(o) => Ok(Some(RoutedHeatContact::Object(o))),
                    _ => Ok(None),
                }
            }
            fn commit_object(
                &mut self,
                query: HostRouteQuery,
                accepted: AcceptedObjectPulse,
                contact: ObjectFrostContact,
                frost: &FrostSurface,
            ) -> Result<bool, String> {
                assert_eq!(accepted.binding(), query.binding);
                let pulse = accepted.pulse();
                let cam = query.view.view.camera;
                let aim = AimRay::new(
                    self.frame.body_to_local(cam.origin_body).as_vec3(),
                    self.frame.vector_to_local(cam.forward).as_vec3(),
                    pulse.reach_m,
                )
                .unwrap();
                let ground = global_heat::first_ground_contact(
                    self.terrain,
                    frost,
                    0.15,
                    cam.origin_body,
                    cam.forward,
                    f64::from(pulse.reach_m),
                    None,
                );
                let witness = ground.map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
                    distance_m: g.distance_m,
                    body_point: g.point,
                });
                let mut state = SystemState::<SceneContactQuery>::new(self.app.world_mut());
                let q = state.get(self.app.world()).unwrap();
                let result = self
                    .marks
                    .confirm_reachable(
                        self.app.world(),
                        &q,
                        self.frame,
                        aim,
                        witness,
                        pulse.radius_m,
                        pulse.budget_m2,
                    )
                    .map_err(|e| format!("{e:?}"))?;
                let ObjectContactOutcome::Object(hit) = result.outcome else {
                    return Err("actual accepted object no longer reachable".into());
                };
                assert_eq!(hit.site.id, contact.site.id);
                assert!(
                    hit.site
                        .object_point_m
                        .distance(contact.site.object_point_m)
                        < 0.001
                );
                self.committed += 1;
                Ok(result.changed)
            }
        }
        let world = GlobalCoopWorld::fresh(profile, &economy).unwrap();
        let mut host = GlobalCoopHost::bind_fresh(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world.clone(),
            profile,
            terrain,
            initial_frost,
            economy,
        )
        .unwrap();
        let ticket = host.join_ticket();
        let mut guest = GlobalCoopGuest::connect(world, ticket).unwrap();
        let mut owner = Owner {
            app,
            frame,
            terrain,
            marks: GlobalObjectMarks::default(),
            committed: 0,
            fail_resolve: false,
        };
        let mut observed = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(8);
        let binding = loop {
            host.tick_routed_observed(
                terrain,
                RoutedHostFrameInput::default(),
                0.05,
                &mut owner,
                |_, _, _| {},
            )
            .unwrap();
            let events = guest.poll().events;
            if let Some(b) = events.iter().find_map(|e| {
                if let GuestEvent::Ready(b) = e {
                    Some(*b)
                } else {
                    None
                }
            }) {
                break b;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        };
        let guest_view = |b, view| RoutedGuestView {
            binding: b,
            view,
            tool_index: 0,
        };
        guest
            .request_routed_heat_hint(guest_hit.live_body_point.normalize())
            .unwrap()
            .unwrap();
        let wait_guest = |host: &mut GlobalCoopHost,
                              guest: &mut GlobalCoopGuest,
                              owner: &mut Owner<'_>,
                              view: RoutedGuestView,
                              wanted: u64,
                              observed: &mut Vec<(u64, f64)>| {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                let r = host
                    .tick_routed_observed(
                        terrain,
                        RoutedHostFrameInput {
                            guest: Some(view),
                            ..Default::default()
                        },
                        0.05,
                        owner,
                        |_, d, _| observed.push((d.sequence, d.frost.newly_thawed_m2)),
                    )
                    .unwrap();
                let _ = guest.poll();
                for e in r.network_events {
                    if let HostEvent::Heat(action) = e {
                        if action.delta.as_ref().unwrap().accepted.sequence == wanted {
                            return action;
                        }
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "routed heat request not accepted"
                );
                thread::sleep(Duration::from_millis(2));
            }
        };
        let a = wait_guest(
            &mut host,
            &mut guest,
            &mut owner,
            guest_view(binding, roof_guest),
            1,
            &mut observed,
        );
        assert!(a.accepted_object && a.object_changed);
        assert_eq!(a.credited_m2, 0.);
        assert_eq!(owner.committed, 1);
        assert_eq!(host.economy().area(), 0.);
        assert_eq!(host.surface().thawed_area_m2(), 0.);
        owner.fail_resolve = true;
        guest.retry_last_heat().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let r = host
                .tick_routed_observed(
                    terrain,
                    RoutedHostFrameInput {
                        guest: Some(guest_view(binding, roof_guest)),
                        ..Default::default()
                    },
                    0.05,
                    &mut owner,
                    |_, d, _| observed.push((d.sequence, d.frost.newly_thawed_m2)),
                )
                .unwrap();
            let _ = guest.poll();
            if r.network_events
                .iter()
                .any(|e| matches!(e, HostEvent::Duplicate { .. }))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        owner.fail_resolve = false;
        assert_eq!(owner.committed, 1);
        assert_eq!(host.sequence(), 1);
        let local = host
            .tick_routed_observed(
                terrain,
                RoutedHostFrameInput {
                    host: Some(roof_local),
                    host_heat_held: true,
                    ..Default::default()
                },
                0.05,
                &mut owner,
                |_, d, _| observed.push((d.sequence, d.frost.newly_thawed_m2)),
            )
            .unwrap()
            .local_action
            .unwrap()
            .unwrap();
        assert!(local.accepted_object && local.object_changed);
        assert_eq!(owner.committed, 2);
        assert_eq!(host.economy().area(), 0.);
        // Same host clock: a second accepted local request immediately after a
        // true object pulse cannot invoke the mark owner again.
        let local = host
            .tick_routed_observed(
                terrain,
                RoutedHostFrameInput {
                    host: Some(roof_local),
                    host_heat_held: true,
                    ..Default::default()
                },
                0.,
                &mut owner,
                |_, d, _| observed.push((d.sequence, d.frost.newly_thawed_m2)),
            )
            .unwrap()
            .local_action
            .unwrap()
            .unwrap();
        assert_eq!(local.denial, Some(HeatDenial::Cooldown));
        assert_eq!(owner.committed, 2);
        let marks = owner.marks.snapshot();
        for _ in 0..30 {
            host.tick_routed_observed(
                terrain,
                RoutedHostFrameInput::default(),
                0.1,
                &mut owner,
                |_, _, _| {},
            )
            .unwrap();
            let _ = guest.poll();
        }
        let ground = terrain.ground_position(home.direction).unwrap();
        let ground_view = make_view(ground + home.direction * 1.68, -home.direction, 1.68);
        let hint = home.direction;
        guest.request_routed_heat_hint(hint).unwrap().unwrap();
        let g = wait_guest(
            &mut host,
            &mut guest,
            &mut owner,
            guest_view(binding, ground_view),
            2,
            &mut observed,
        );
        assert!(!g.accepted_object && g.denial.is_none() && g.credited_m2 > 0.);
        assert_eq!(owner.marks.snapshot(), marks);
        assert_eq!(host.economy().area().to_bits(), g.credited_m2.to_bits());
        assert!((host.surface().thawed_area_m2() - g.credited_m2).abs() < 1e-10);
        // Actual far-roof scan must be blocked/miss, never object-heated using
        // the standing floor envelope. Also wrong and stale authenticated aim.
        for _ in 0..30 {
            host.tick_routed_observed(
                terrain,
                RoutedHostFrameInput::default(),
                0.1,
                &mut owner,
                |_, _, _| {},
            )
            .unwrap();
            let _ = guest.poll();
        }
        let far_view = make_view(
            roof_guest.view.camera.origin_body - roof_guest.view.camera.forward * 4.,
            roof_guest.view.camera.forward,
            0.43,
        );
        guest
            .request_routed_heat_hint(guest_hit.live_body_point.normalize())
            .unwrap();
        let far = wait_guest(
            &mut host,
            &mut guest,
            &mut owner,
            guest_view(binding, far_view),
            3,
            &mut observed,
        );
        assert!(!far.accepted_object && far.credited_m2 == 0. && far.denial.is_some());
        guest
            .request_routed_heat_hint(-guest_hit.live_body_point.normalize())
            .unwrap();
        let bad = wait_guest(
            &mut host,
            &mut guest,
            &mut owner,
            guest_view(binding, roof_guest),
            4,
            &mut observed,
        );
        assert_eq!(bad.denial, Some(HeatDenial::WrongAim));
        let mut stale = binding;
        stale.session += 1;
        guest
            .request_routed_heat_hint(guest_hit.live_body_point.normalize())
            .unwrap();
        let stale = wait_guest(
            &mut host,
            &mut guest,
            &mut owner,
            guest_view(stale, roof_guest),
            5,
            &mut observed,
        );
        assert_eq!(stale.denial, Some(HeatDenial::NoTrustedContact));
        assert_eq!(owner.marks.snapshot(), marks);
        assert_eq!(owner.committed, 2);
        assert_eq!(host.economy().area().to_bits(), g.credited_m2.to_bits());
        assert_eq!(observed.iter().filter(|(_, a)| *a > 0.).count(), 1);
        println!(
            "E249_ROUTED_PULSE actual_roof={:?} accepted_objects={} exact_ground_area={:.9} duplicate_no_change=true cooldown_shared=true far_wrong_stale_denied=true",
            resident.id(),
            owner.committed,
            g.credited_m2
        );
    }
}
