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
mod global_session_tests {
    use super::*;
    use global_gameplay_runtime::{RuntimeInput, ShopAction};
    use global_movement::{MovementInput, MovementSettings};
    use global_save_adapter::global_save_profile;
    use global_session_bridge::*;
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
        s: &mut GlobalSessionBridge,
        ctx: &SessionStart,
        input: SessionFrameInput,
        dt: f64,
    ) -> SessionTick {
        let f = s
            .tick(
                ctx.terrain,
                ctx.support,
                input,
                dt,
                |_, _| false,
                |_, _| None,
            )
            .unwrap();
        assert!(f.authority_fault.is_none(), "{:?}", f.authority_fault);
        f
    }
    fn earn(s: &mut GlobalSessionBridge, ctx: &SessionStart) {
        let mut distance = 0.;
        let mut observed = 0;
        for _ in 0..400 {
            let f = frame(
                s,
                ctx,
                SessionFrameInput {
                    local: RuntimeInput {
                        movement: MovementInput {
                            forward: 0.2,
                            crouch: true,
                            ..Default::default()
                        },
                        heat_held: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                0.2,
            );
            distance += f.grounded_distance_m;
            observed += f.story_outcomes.len();
            let e = s.economy().unwrap();
            if e.balance() >= e.tools()[1].price {
                break;
            }
        }
        let e = s.economy().unwrap();
        assert!(
            distance > 1. && e.balance() >= e.tools()[1].price,
            "distance {distance}, balance {}, area {}, receipts {observed}",
            e.balance(),
            e.area()
        );
        assert!(observed > 1);
        let before = e.balance();
        let price = e.tools()[1].price;
        let f = frame(
            s,
            ctx,
            SessionFrameInput {
                local: RuntimeInput {
                    shop_open: true,
                    shop_allowed: true,
                    shop: Some(ShopAction::PurchaseAndSelect(1)),
                    ..Default::default()
                },
                ..Default::default()
            },
            0.,
        );
        match f.authority {
            SessionFrameAuthority::Solo(r) => assert!(r.shop.unwrap().unwrap().purchased),
            SessionFrameAuthority::Host { shop, .. } => assert!(shop.unwrap().unwrap().purchased),
            _ => panic!("guest earned money"),
        }
        let e = s.economy().unwrap();
        assert_eq!(e.selected_index(), 1);
        assert!((e.balance() - (before - price)).abs() < 1e-8);
        assert!(s.source_sequence().unwrap() > 0);
        println!(
            "SESSION_EARN role={:?} area={} sequence={} selected=1 spent={} observed={observed}",
            s.role(),
            e.area(),
            s.source_sequence().unwrap(),
            price
        );
    }
    fn sync(
        host: &mut GlobalSessionBridge,
        guest: &mut GlobalSessionBridge,
        hctx: &SessionStart,
        gctx: &SessionStart,
        min_session: u64,
    ) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            frame(host, hctx, Default::default(), 0.);
            frame(guest, gctx, Default::default(), 0.);
            if guest.guest_session().is_some_and(|s| s >= min_session)
                && host.source_sequence() == guest.source_sequence()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timeout: host {:?}, guest {:?}, session {:?}",
                host.source_sequence(),
                guest.source_sequence(),
                guest.guest_session()
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            host.surface().unwrap().snapshot(),
            guest.surface().unwrap().snapshot()
        );
        assert_eq!(
            host.area_m2().unwrap().to_bits(),
            guest.area_m2().unwrap().to_bits()
        );
    }
    // Persistence fixture from the real session's paid state, using a stable
    // actually generated cabin id. The dedicated checkpoint CPU gate already
    // reads real authored roof/tree geometry. This test proves session ownership
    // and no loss across cold start and F5, not a second heat/contact pathway.
    fn attach_checkpoint_fixture(
        ctx: &SessionStart,
        path: &Path,
        expect: global_checkpoint::CheckpointExpectation,
    ) -> global_object_frost::ObjectMarkSnapshot {
        use global_object_frost::{GlobalObjectMarks, ObjectMarkEntry, ObjectMarkSnapshot};
        let c = global_checkpoint::CheckpointContext {
            profile: ctx.profile,
            layout: ctx.layout,
            story_settings: ctx.story_settings,
            asset_root: ctx.asset_root,
            sandbox: ctx.sandbox,
        };
        let old = global_checkpoint::load_global_checkpoint(path, &c, expect).unwrap();
        let home = ctx
            .layout
            .villages()
            .iter()
            .find(|h| h.is_homebase)
            .unwrap();
        let roof = preview_world_placements::place_village(ctx.layout, ctx.terrain, home.id)
            .unwrap()
            .buildings
            .into_iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap();
        let snapshot = ObjectMarkSnapshot {
            revision: 1,
            entries: vec![ObjectMarkEntry {
                id: global_decor_stream::DecorId::Building(roof.id),
                point_m: bevy::math::Vec3::new(0.5, 2., 0.5),
                radius_m: 0.2,
            }],
        };
        let marks = GlobalObjectMarks::from_snapshot(snapshot.clone(), |_| true).unwrap();
        let replica = old.authority.replica_snapshot();
        let typed = global_checkpoint::capture_global_checkpoint_with_objects(
            &c,
            old.authority.surface(),
            &old.economy,
            &old.story,
            replica.as_ref(),
            &marks,
        )
        .unwrap();
        global_checkpoint::write_global_checkpoint(path, &c, &typed).unwrap();
        snapshot
    }
    #[test]
    fn solo_earned_purchase_atomic_resume() {
        let temp = Temp::new();
        let support = WorldSupport::default();
        let ctx = start(&temp.0, &support, 10.);
        let mut solo = GlobalSessionBridge::fresh_solo(&ctx).unwrap();
        earn(&mut solo, &ctx);
        let checkpoint = solo.capture_checkpoint(ctx.layout).unwrap();
        let path = temp.0.join("solo.forest-globe-checkpoint");
        solo.save_checkpoint(&path, ctx.layout).unwrap();
        let bytes = fs::read(&path).unwrap();
        solo.save_checkpoint(&path, ctx.layout).unwrap();
        assert_eq!(bytes, fs::read(&path).unwrap());
        let seq = checkpoint.source_sequence();
        assert!(GlobalSessionBridge::resume_solo(&ctx, &path, seq + 1).is_err());
        assert!(
            GlobalSessionBridge::resume_host(
                &ctx,
                &path,
                SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
                None,
                seq
            )
            .is_err()
        );
        drop(solo);
        let restored = GlobalSessionBridge::resume_solo(&ctx, &path, seq).unwrap();
        assert_eq!(restored.capture_checkpoint(ctx.layout).unwrap(), checkpoint);
        assert!(
            restored
                .object_marks()
                .unwrap()
                .snapshot()
                .entries
                .is_empty()
        );
        drop(restored);
        let marks = attach_checkpoint_fixture(
            &ctx,
            &path,
            global_checkpoint::CheckpointExpectation::solo(),
        );
        let restored = GlobalSessionBridge::resume_solo(&ctx, &path, seq).unwrap();
        assert_eq!(restored.object_marks().unwrap().snapshot(), marks);
        let marked = restored.capture_checkpoint(ctx.layout).unwrap();
        assert_eq!(marked.object_marks(), Some(&marks));
        assert!(marked.forest() == checkpoint.forest() && marked.story() == checkpoint.story());
        restored.save_checkpoint(&path, ctx.layout).unwrap();
        assert_eq!(restored.economy().unwrap().selected_index(), 1);
        println!(
            "SESSION_SOLO_CHECKPOINT seq={seq} bytes={} stable=true object_marks_exact=true",
            bytes.len()
        );
    }
    #[test]
    fn host_earned_purchase_guest_replica_cold_restart() {
        let temp = Temp::new();
        let support = WorldSupport::default();
        let hctx = start(&temp.0, &support, 10.);
        let gctx = start(&temp.0, &support, 2.);
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let mut host = GlobalSessionBridge::fresh_host(&hctx, address).unwrap();
        let mut guest =
            GlobalSessionBridge::join_guest(&gctx, host.join_ticket().unwrap()).unwrap();
        sync(&mut host, &mut guest, &hctx, &gctx, 1);
        assert!(host.enable_guest_pose_replication().is_err());
        guest.enable_guest_pose_replication().unwrap();
        assert!(guest.confirmed_guest_poses().is_none());
        let before_pose = frame(
            &mut guest,
            &gctx,
            SessionFrameInput {
                local: RuntimeInput {
                    movement: MovementInput {
                        crouch: true,
                        ..Default::default()
                    },
                    heat_held: true,
                    ..Default::default()
                },
                guest_intent_display_reach_m: Some(0.5),
                ..Default::default()
            },
            0.2,
        );
        assert!(matches!(
            before_pose.authority,
            SessionFrameAuthority::Guest {
                heat_request: None,
                ..
            }
        ));
        assert_eq!(host.source_sequence(), Some(0));
        earn(&mut host, &hctx);
        sync(&mut host, &mut guest, &hctx, &gctx, 1);
        assert!(guest.object_marks().is_none());
        assert!(host.object_marks().unwrap().snapshot().entries.is_empty());
        assert!(
            guest.economy().is_none()
                && guest.story().is_none()
                && guest.story_hud(gctx.spawn.direction).is_none()
        );
        let gp = temp.0.join("guest.forest-globe-checkpoint");
        assert!(guest.save_checkpoint(&gp, gctx.layout).is_err() && !gp.exists());
        let cp = host.capture_checkpoint(hctx.layout).unwrap();
        let old_world = host.network_world().unwrap();
        let old_session = guest.guest_session().unwrap();
        let seq = cp.source_sequence();
        let path = temp.0.join("host.forest-globe-checkpoint");
        host.save_checkpoint(&path, hctx.layout).unwrap();
        assert!(GlobalSessionBridge::resume_solo(&hctx, &path, seq).is_err());
        guest.disconnect_guest().unwrap();
        assert!(guest.surface().is_none());
        drop(host);
        let marks = attach_checkpoint_fixture(
            &hctx,
            &path,
            global_checkpoint::CheckpointExpectation::host(Some(old_world), seq),
        );
        let mut host =
            GlobalSessionBridge::resume_host(&hctx, &path, address, Some(old_world), seq).unwrap();
        assert_eq!(host.object_marks().unwrap().snapshot(), marks);
        let cold = host.capture_checkpoint(hctx.layout).unwrap();
        assert_eq!(cold.object_marks(), Some(&marks));
        assert!(cold.forest() == cp.forest(), "cold frost/wallet differ");
        assert!(cold.story() == cp.story(), "cold story differs");
        assert_eq!(cold.source_sequence(), seq);
        let before = cp.network().unwrap();
        let after = cold.network().unwrap();
        assert_eq!(before.world, after.world);
        assert_eq!(before.sequence, after.sequence);
        let host_before = before.peers.iter().find(|p| p.peer == 1).unwrap();
        let host_after = after.peers.iter().find(|p| p.peer == 1).unwrap();
        assert_eq!(host_after.session, host_before.session + 1);
        guest.reconnect_guest(host.join_ticket().unwrap()).unwrap();
        sync(&mut host, &mut guest, &hctx, &gctx, old_session + 1);
        let restored = host.capture_checkpoint(hctx.layout).unwrap();
        assert!(
            restored.forest() == cp.forest(),
            "restored frost/wallet differ"
        );
        assert!(restored.story() == cp.story(), "restored story differs");
        assert_eq!(restored.source_sequence(), seq);
        assert_eq!(restored.object_marks(), Some(&marks));
        assert!(guest.object_marks().is_none());
        host.save_checkpoint(&path, hctx.layout).unwrap();
        println!(
            "SESSION_HOST_CHECKPOINT seq={seq} peer_session={:?} area={} exact=true object_marks_exact=true guest_object_authority=false",
            guest.guest_session(),
            guest.area_m2().unwrap()
        );
    }
}
