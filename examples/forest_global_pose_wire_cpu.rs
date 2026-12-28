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
        // Stop host ticks entirely; guest UI must hide both former confirmed poses.
        for _ in 0..8 {
            frame(&mut gc, &mut guest, &ctx, crouch, 0.1);
            thread::sleep(Duration::from_millis(2));
        }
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
}
