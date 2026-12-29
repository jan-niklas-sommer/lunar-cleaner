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
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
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
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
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
        sync::{Arc, OnceLock},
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
        Arc<ForestTerrain>,
        Arc<ForestLayout>,
        global_save_adapter::GlobalSaveProfile,
        StorySettings,
    ) {
        static W: OnceLock<(
            Arc<ForestTerrain>,
            Arc<ForestLayout>,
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
            (Arc::new(t), Arc::new(l), p, story)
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
    fn sync_object(
        host: &mut GlobalSessionBridge,
        guest: &mut GlobalSessionBridge,
        hctx: &SessionStart,
        gctx: &SessionStart,
    ) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            frame(host, hctx, Default::default(), 0.);
            frame(guest, gctx, Default::default(), 0.);
            if guest.confirmed_object_snapshot().is_some()
                && guest.confirmed_object_snapshot() == host.confirmed_object_snapshot()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "object wire timeout: host {:?}, guest {:?}, error {:?}",
                host.host_object_sent_frontier(),
                guest.guest_object_generation(),
                guest.object_wire_error()
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert!(guest.object_marks().is_none());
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
        let (terrain_arc, layout_arc, _, _) = world();
        guest
            .enable_guest_object_replication(terrain_arc.clone(), layout_arc.clone())
            .unwrap();
        assert!(guest.confirmed_object_read().is_none());
        sync(&mut host, &mut guest, &hctx, &gctx, 1);
        sync_object(&mut host, &mut guest, &hctx, &gctx);
        let empty = guest.confirmed_object_snapshot().unwrap();
        assert_eq!(empty.revision, 0);
        assert!(empty.entries.is_empty());
        let generation = guest.guest_object_generation().unwrap();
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
        assert!(guest.confirmed_object_read().is_none());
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
        assert!(guest.confirmed_object_snapshot().is_none());
        sync(&mut host, &mut guest, &hctx, &gctx, old_session + 1);
        sync_object(&mut host, &mut guest, &hctx, &gctx);
        assert_eq!(guest.confirmed_object_snapshot(), Some(marks.clone()));
        assert!(guest.confirmed_object_read().is_some());
        assert!(guest.guest_object_generation().unwrap() > generation);
        assert_eq!(host.host_object_sent_frontier(), Some((0, marks.revision)));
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

#[cfg(test)]
mod real_scene_tests {
    use super::*;
    use bevy::{
        app::TaskPoolPlugin,
        asset::{AssetPlugin, RenderAssetUsages},
        ecs::system::SystemState,
        gltf::gltf,
        math::DVec3,
        mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
        prelude::*,
        world_serialization::WorldAsset,
    };
    use global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorFrostSlot, DecorMaterials, DecorScene,
        GlobalDecorRender,
    };
    use global_decor_stream::{DecorAnchor, DecorDelta, DecorId, DecorLod, DecorResident};
    use global_gameplay_runtime::{GlobalGameplayRuntime as Runtime, RuntimeInput, ShopAction};
    use global_movement::{MovementInput, MovementSettings};
    use global_object_frost::*;
    use global_object_heat::*;
    use global_save_adapter::global_save_profile;
    use global_session_bridge::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_economy::ForestEconomy;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_snow_coverage::SnowCoverageMode;
    use preview_story::StorySettings;
    use preview_streaming_mesh::LocalFrame;
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use progression::{VillageMilestone, VillageStatus};
    use std::{fs, path::PathBuf};
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    fn assets() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("assets"))
    }
    fn runtime_settings() -> MovementSettings {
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
    fn root_global(world: &mut World, root: Entity, frame: LocalFrame) -> GlobalTransform {
        let pose = *world.get::<DecorBodyPose>(root).unwrap();
        let g = GlobalTransform::from(pose.transform(frame));
        world
            .entity_mut(root)
            .insert((g, InheritedVisibility::VISIBLE));
        g
    }
    fn install_actual_scene(
        world: &mut World,
        root: Entity,
        lod: DecorLod,
        frame: LocalFrame,
        frost_shell: bool,
    ) -> (Entity, Vec<Entity>, usize) {
        let slot = world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .find(|&e| {
                if frost_shell {
                    world.get::<DecorFrostSlot>(e).is_some()
                } else {
                    world.get::<DecorBaseSlot>(e).is_some()
                }
            })
            .unwrap();
        let scene = world
            .get::<Children>(slot)
            .unwrap()
            .iter()
            .find(|&e| world.get::<DecorScene>(e).is_some_and(|s| s.lod == lod))
            .unwrap();
        let path = world.get::<Name>(scene).unwrap().as_str().to_owned();
        let data = gltf::Gltf::open(assets().join(&path)).unwrap();
        let global = root_global(world, root, frame);
        world.entity_mut(root).insert(DecorCurrentLod(lod));
        world
            .entity_mut(slot)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        world
            .entity_mut(scene)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        let mut count = 0;
        let mut entities = Vec::new();
        for node in data.nodes() {
            let Some(mesh) = node.mesh() else {
                continue;
            };
            let parent_of = |child| {
                data.nodes()
                    .find(|n| n.children().any(|c| c.index() == child))
            };
            let mut mat = Mat4::from_cols_array_2d(&node.transform().matrix());
            let mut ni = node.index();
            while let Some(parent) = parent_of(ni) {
                mat = Mat4::from_cols_array_2d(&parent.transform().matrix()) * mat;
                ni = parent.index();
            }
            let tr = Transform::from_matrix(mat);
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                };
                let r = primitive.reader(|_| data.blob.as_deref());
                let Some(pos) = r.read_positions().map(|p| p.collect::<Vec<_>>()) else {
                    continue;
                };
                count += pos.len();
                let indices = r
                    .read_indices()
                    .map(|i| i.into_u32().collect())
                    .unwrap_or_else(|| (0..pos.len() as u32).collect());
                let mut m = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::MAIN_WORLD,
                );
                m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
                m.insert_indices(Indices::U32(indices));
                let handle = world.resource_mut::<Assets<Mesh>>().add(m);
                let e = world
                    .spawn((
                        Mesh3d(handle),
                        Name::new(node.name().unwrap_or("actual node").to_owned()),
                        tr,
                        global.mul_transform(tr),
                        Visibility::Inherited,
                        InheritedVisibility::VISIBLE,
                        ChildOf(scene),
                        SceneContactTag::SolidBlocker,
                    ))
                    .id();
                if frost_shell {
                    let tag = frost_contact_tag(world, e, SnowCoverageMode::Opaque)
                        .unwrap()
                        .unwrap();
                    world.entity_mut(e).insert(tag);
                }
                entities.push(e);
            }
        }
        println!(
            "E278_ACTUAL_SCENE {path} vertices={count} primitives={}",
            entities.len()
        );
        assert!(count > 100);
        (scene, entities, count)
    }
    fn triangle_sites(world: &World, entities: &[Entity], frame: LocalFrame) -> Vec<DVec3> {
        let mut result = Vec::new();
        for &e in entities {
            let g = world.get::<GlobalTransform>(e).unwrap();
            let mesh = world
                .resource::<Assets<Mesh>>()
                .get(&world.get::<Mesh3d>(e).unwrap().0)
                .unwrap();
            let VertexAttributeValues::Float32x3(p) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                continue;
            };
            let indices = mesh.indices().unwrap().iter().collect::<Vec<_>>();
            let stride = (indices.len() / 3 / 18).max(1);
            for tri in indices.chunks_exact(3).step_by(stride).take(18) {
                let a = Vec3::from_array(p[tri[0]]);
                let b = Vec3::from_array(p[tri[1]]);
                let c = Vec3::from_array(p[tri[2]]);
                let q = g.transform_point((a + b + c) / 3.);
                result.push(frame.local_to_body(q.as_dvec3()));
            }
        }
        result
    }
    /// Search actual supported nearby standing camera poses, not an invented
    /// airborne aim or caller-provided hit. Resolve actual shared first hit.
    fn standing_target(
        world: &mut World,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frame: LocalFrame,
        frost: &FrostSurface,
        eco: &ForestEconomy,
        id: DecorId,
        sites: &[DVec3],
    ) -> Runtime {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let scene = state.get(world).unwrap();
        for &p in sites {
            let radial = p.normalize();
            let base = LocalFrame::from_radial(p, radial).unwrap();
            let x = base.local_to_body(DVec3::X) - p;
            let z = base.local_to_body(DVec3::Z) - p;
            for d in [3., 5., 7.] {
                for i in 0..8 {
                    let angle = i as f64 * std::f64::consts::TAU / 8.;
                    let tangent = x * angle.cos() + z * angle.sin();
                    let q = (radial + tangent * d / 2000.).normalize();
                    let Some(foot) = support.walkable_ground(terrain, q) else {
                        continue;
                    };
                    if support.blocked(foot) {
                        continue;
                    }
                    let eye = foot + q * 1.68;
                    let forward = (p - eye).normalize();
                    let pitch = forward.dot(q).asin();
                    if pitch.abs() > 1.35 {
                        continue;
                    }
                    let Some(heading) = (forward - q * forward.dot(q)).try_normalize() else {
                        continue;
                    };
                    let Ok(r) = Runtime::new(
                        terrain,
                        support,
                        q,
                        heading,
                        pitch,
                        runtime_settings(),
                        0.15,
                    ) else {
                        continue;
                    };
                    let camera = r.camera();
                    let aim = BodyHeatAim {
                        frame,
                        origin: camera.origin_body,
                        forward: camera.forward,
                        eye_height_m: 0.,
                    };
                    if let Ok(HeatTarget::Object(hit)) = resolve_heat_target(
                        world,
                        &scene,
                        terrain,
                        frost,
                        eco.selected(),
                        aim,
                        0.15,
                    ) {
                        if hit.site.id == id {
                            return r;
                        }
                    }
                }
            }
        }
        panic!("no real reachable object camera for {id:?}");
    }
    fn scene_frame(
        s: &mut GlobalSessionBridge,
        w: &mut World,
        frame: LocalFrame,
        ctx: &SessionStart,
        input: RuntimeInput,
        dt: f64,
    ) -> SessionSceneTick {
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let query = state.get(w).unwrap();
        let out = s
            .tick_solo_scene(
                w,
                &query,
                frame,
                ctx.terrain,
                ctx.support,
                SessionFrameInput {
                    local: input,
                    ..Default::default()
                },
                dt,
                |_, _| false,
            )
            .unwrap();
        assert!(
            out.session.authority_fault.is_none(),
            "{:?}",
            out.session.authority_fault
        );
        out
    }
    #[test]
    fn real_solo_roof_scene_heat_and_ground_share_checkpoint_authority() {
        let t = std::sync::Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let layout =
            std::sync::Arc::new(ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap());
        let profile = global_save_profile(&t, &layout, 0.15).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let village = place_village(&layout, &t, home.id).unwrap();
        let mut support = WorldSupport::default();
        support.load_for_layout(&t, &layout, &village).unwrap();
        let b = village
            .buildings
            .iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap()
            .clone();
        let building = DecorResident {
            anchor: DecorAnchor::Building(b),
            lod: DecorLod::Lod0,
        };
        let id = building.id();
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: assets().to_string_lossy().into_owned(),
                ..default()
            },
        ));
        app.init_asset::<WorldAsset>().init_asset::<Mesh>();
        let mats = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut render = GlobalDecorRender::default();
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: vec![building],
                    ..default()
                },
                &support,
                &t,
                frame,
                &mats,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        let root = render.root(id).unwrap();
        let _ = install_actual_scene(app.world_mut(), root, DecorLod::Lod0, frame, false);
        let (_, roof_nodes, _) =
            install_actual_scene(app.world_mut(), root, DecorLod::Lod0, frame, true);
        let roof_nodes = roof_nodes
            .into_iter()
            .filter(|&e| {
                app.world()
                    .get::<Name>(e)
                    .is_some_and(|n| n.as_str().starts_with("Frost_Dach"))
            })
            .collect::<Vec<_>>();
        assert!(!roof_nodes.is_empty());
        let sites = triangle_sites(app.world(), &roof_nodes, frame);
        let asset_root = assets();
        let mut catalog = ForestEconomy::load(&asset_root, true).unwrap();
        catalog.purchase(8).unwrap();
        catalog.select(8);
        let fresh = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let candidate = standing_target(
            app.world_mut(),
            &t,
            &support,
            frame,
            &fresh,
            &catalog,
            id,
            &sites,
        );
        let m = candidate.movement();
        let spawn = SessionSpawn {
            direction: m.direction(),
            heading: m.heading(),
            pitch: m.pitch(),
            movement_settings: runtime_settings(),
        };
        drop(catalog);
        drop(fresh);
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
        let ctx = SessionStart {
            profile: &profile,
            terrain: &t,
            layout: &layout,
            support: &support,
            spawn,
            story_settings: &story,
            asset_root: &asset_root,
            sandbox: true,
        };
        let mut solo = GlobalSessionBridge::fresh_solo(&ctx).unwrap();
        let buy = scene_frame(
            &mut solo,
            app.world_mut(),
            frame,
            &ctx,
            RuntimeInput {
                shop_open: true,
                shop_allowed: true,
                shop: Some(ShopAction::PurchaseAndSelect(8)),
                ..Default::default()
            },
            0.,
        );
        assert!(
            matches!(buy.session.authority,SessionFrameAuthority::Solo(r) if r.shop.as_ref().unwrap().as_ref().unwrap().purchased)
        );
        let before = solo.surface().unwrap().snapshot();
        let wallet = solo.economy().unwrap().balance();
        let mut consumed = 0;
        let mut changed = 0;
        let hold = RuntimeInput {
            heat_held: true,
            ..Default::default()
        };
        for _ in 0..7 {
            let r = scene_frame(&mut solo, app.world_mut(), frame, &ctx, hold, 0.2);
            assert!(r.session.story_outcomes.is_empty());
            assert!(
                matches!(r.session.authority,SessionFrameAuthority::Solo(ref s) if s.heat.receipts.is_empty() && s.heat.rejected.is_none())
            );
            consumed += r.consumed_pulses;
            assert_eq!(r.consumed_pulses, r.object_outcomes.len());
            for o in r.object_outcomes {
                if let ObjectContactOutcome::Object(h) = o.outcome {
                    assert_eq!(h.site.id, id);
                }
                if o.changed {
                    changed += 1;
                }
            }
        }
        assert!(consumed >= 20 && changed > 0 && changed < consumed);
        let marks = solo.confirmed_object_snapshot().unwrap();
        assert_eq!(marks.revision, changed as u64);
        assert_eq!(solo.surface().unwrap().snapshot(), before);
        assert_eq!(solo.economy().unwrap().balance(), wallet);
        assert_eq!(solo.area_m2(), Some(0.));
        assert_eq!(solo.source_sequence(), Some(0));
        let path = std::env::temp_dir().join(format!(
            "E249-scene-solo-{}-{}.forest-globe-checkpoint",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        solo.save_checkpoint(&path, &layout).unwrap();
        let saved = solo.capture_checkpoint(&layout).unwrap();
        let bytes = fs::read(&path).unwrap();
        drop(solo);
        let mut solo = GlobalSessionBridge::resume_solo(&ctx, &path, 0).unwrap();
        assert_eq!(solo.capture_checkpoint(&layout).unwrap(), saved);
        assert_eq!(solo.confirmed_object_snapshot(), Some(marks.clone()));
        let repeat = scene_frame(&mut solo, app.world_mut(), frame, &ctx, hold, 0.2);
        assert!(repeat.consumed_pulses > 0 && repeat.object_outcomes.iter().all(|o| !o.changed));
        assert_eq!(solo.confirmed_object_snapshot(), Some(marks.clone()));
        solo.save_checkpoint(&path, &layout).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        scene_frame(
            &mut solo,
            app.world_mut(),
            frame,
            &ctx,
            RuntimeInput {
                shop_open: true,
                shop_allowed: true,
                shop: Some(ShopAction::Select(0)),
                ..Default::default()
            },
            0.,
        );
        // Move physically away from the same real roof, then point down. No
        // standalone runtime/new wallet; the existing Solo session keeps both.
        for _ in 0..6 {
            let out = scene_frame(
                &mut solo,
                app.world_mut(),
                frame,
                &ctx,
                RuntimeInput {
                    movement: MovementInput {
                        forward: -1.,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                0.2,
            );
            assert_eq!(out.consumed_pulses, 0);
        }
        let pitch = solo.runtime().movement().pitch();
        let mut paid = 0.;
        let mut observed = 0;
        for i in 0..12 {
            let out = scene_frame(
                &mut solo,
                app.world_mut(),
                frame,
                &ctx,
                RuntimeInput {
                    heat_held: true,
                    movement: MovementInput {
                        pitch_rad: if i == 0 { -1.30 - pitch } else { 0. },
                        forward: -0.2,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                0.2,
            );
            observed += out.session.story_outcomes.len();
            if let SessionFrameAuthority::Solo(r) = out.session.authority {
                paid += r.heat.newly_thawed_m2();
            } else {
                panic!("not solo")
            }
        }
        assert!(
            paid >= 0.0099 && observed > 0,
            "paid={paid} observed={observed}"
        );
        assert_eq!(solo.area_m2(), Some(paid));
        assert_eq!(solo.source_sequence(), Some(observed as u64));
        assert_eq!(solo.confirmed_object_snapshot(), Some(marks));
        assert!(solo.economy().unwrap().balance() > wallet);
        solo.save_checkpoint(&path, &layout).unwrap();
        let cp = solo.capture_checkpoint(&layout).unwrap();
        let restored = GlobalSessionBridge::resume_solo(&ctx, &path, observed as u64).unwrap();
        assert_eq!(restored.capture_checkpoint(&layout).unwrap(), cp);
        fs::remove_file(&path).unwrap();
        println!(
            "E249_SOLO_REAL_SCENE object_consumed={consumed} changed={changed} object_paid=0 ground={paid:.9} story={observed} atomic_exact=true"
        );
        // Same measured GLB scene, same actual shared session bridge. This
        // is not a fabricated checkpoint mark: host's accepted network pulse
        // is the only writer and the authenticated guest consumes real delta.
        use std::{
            net::{Ipv4Addr, SocketAddrV4, TcpListener},
            thread,
            time::{Duration, Instant},
        };
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let socket = TcpListener::bind(address).unwrap();
        let address = match socket.local_addr().unwrap() {
            std::net::SocketAddr::V4(a) => a,
            _ => unreachable!(),
        };
        drop(socket);
        let mut host = GlobalSessionBridge::fresh_host(&ctx, address).unwrap();
        let mut guest = GlobalSessionBridge::join_guest(&ctx, host.join_ticket().unwrap()).unwrap();
        guest
            .enable_guest_object_replication(t.clone(), layout.clone())
            .unwrap();
        let host_frame =
            |host: &mut GlobalSessionBridge, w: &mut World, input: RuntimeInput, dt: f64| {
                let mut query_state = SystemState::<SceneContactQuery>::new(w);
                let q = query_state.get(w).unwrap();
                let f = host
                    .tick_host_scene(
                        w,
                        &q,
                        frame,
                        &t,
                        &support,
                        SessionFrameInput {
                            local: input,
                            ..Default::default()
                        },
                        dt,
                        |_, _| false,
                        None,
                    )
                    .unwrap();
                assert!(f.authority_fault.is_none(), "{:?}", f.authority_fault);
                f
            };
        let sync_host =
            |host: &mut GlobalSessionBridge, guest: &mut GlobalSessionBridge, w: &mut World| {
                let deadline = Instant::now() + Duration::from_secs(8);
                loop {
                    host_frame(host, w, Default::default(), 0.);
                    guest
                        .tick(
                            &t,
                            &support,
                            Default::default(),
                            0.,
                            |_, _| false,
                            |_, _| None,
                        )
                        .unwrap();
                    if guest.confirmed_object_snapshot().is_some()
                        && guest.confirmed_object_snapshot() == host.confirmed_object_snapshot()
                    {
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "host {:?} guest error {:?}",
                        host.host_object_sent_frontier(),
                        guest.object_wire_error()
                    );
                    thread::sleep(Duration::from_millis(2));
                }
            };
        sync_host(&mut host, &mut guest, app.world_mut());
        assert_eq!(guest.confirmed_object_snapshot().unwrap().revision, 0);
        let f = host_frame(
            &mut host,
            app.world_mut(),
            RuntimeInput {
                shop_open: true,
                shop_allowed: true,
                shop: Some(ShopAction::PurchaseAndSelect(8)),
                ..Default::default()
            },
            0.,
        );
        assert!(
            matches!(f.authority,SessionFrameAuthority::Host{shop:Some(Ok(ref x)),..} if x.purchased)
        );
        let host_wallet = host.economy().unwrap().balance();
        let host_ground = host.surface().unwrap().snapshot();
        for _ in 0..14 {
            host_frame(&mut host, app.world_mut(), hold, 0.2);
            guest
                .tick(
                    &t,
                    &support,
                    Default::default(),
                    0.,
                    |_, _| false,
                    |_, _| None,
                )
                .unwrap();
        }
        sync_host(&mut host, &mut guest, app.world_mut());
        let live_marks = host.confirmed_object_snapshot().unwrap();
        assert!(live_marks.revision > 0 && live_marks.entries.iter().all(|e| e.id == id));
        assert_eq!(guest.confirmed_object_snapshot(), Some(live_marks.clone()));
        assert!(host.host_object_sent_frontier().unwrap().0 > 0);
        assert_eq!(host.area_m2(), Some(0.));
        assert_eq!(host.surface().unwrap().snapshot(), host_ground);
        assert_eq!(host.economy().unwrap().balance(), host_wallet);
        assert!(guest.object_marks().is_none() && guest.economy().is_none());
        let game_source = host.source_sequence().unwrap();
        let old_world = host.network_world().unwrap();
        let generation = guest.guest_object_generation().unwrap();
        let host_path = path.with_file_name(format!(
            "E249-host-scene-{}.forest-globe-checkpoint",
            std::process::id()
        ));
        host.save_checkpoint(&host_path, &layout).unwrap();
        let cp = host.capture_checkpoint(&layout).unwrap();
        guest.disconnect_guest().unwrap();
        assert!(guest.confirmed_object_read().is_none());
        drop(host);
        let mut host = GlobalSessionBridge::resume_host(
            &ctx,
            &host_path,
            address,
            Some(old_world),
            game_source,
        )
        .unwrap();
        assert_eq!(host.confirmed_object_snapshot(), Some(live_marks.clone()));
        assert_eq!(
            host.capture_checkpoint(&layout).unwrap().forest(),
            cp.forest()
        );
        assert_eq!(
            host.capture_checkpoint(&layout).unwrap().story(),
            cp.story()
        );
        guest.reconnect_guest(host.join_ticket().unwrap()).unwrap();
        assert!(guest.confirmed_object_read().is_none());
        sync_host(&mut host, &mut guest, app.world_mut());
        assert_eq!(guest.confirmed_object_snapshot(), Some(live_marks.clone()));
        assert!(guest.guest_object_generation().unwrap() > generation);
        assert_eq!(
            host.host_object_sent_frontier(),
            Some((0, live_marks.revision))
        );
        fs::remove_file(host_path).unwrap();
        println!(
            "E249_HOST_REAL_SCENE marks_rev={} source={} object_paid=0 tcp_delta_rejoin=true",
            live_marks.revision, game_source
        );
    }
}
