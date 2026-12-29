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
mod global_session_controls_tests {
    use super::*;
    use global_gameplay_runtime::{RuntimeInput, ShopAction};
    use global_movement::{MovementInput, MovementSettings};
    use global_save_adapter::global_save_profile;
    use global_session_bridge::*;
    use global_session_controls::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_coop::HostEvent;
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
    #[test]
    fn actual_solo_control_sweep_preserves_legacy_queries_and_blocks_real_candidate() {
        use global_session_controls::ControlObstacleActor;
        use global_session_bridge::SessionRole;
        let temp=Temp::new();let support=WorldSupport::default();let ctx=start(&temp.0,&support,10.);
        let (mut old_controls,mut old)=GlobalSessionControls::fresh_solo(&ctx).unwrap();
        let (mut sweep_controls,mut swept)=GlobalSessionControls::fresh_solo(&ctx).unwrap();
        let input=ControlFrame{local:RuntimeInput{movement:MovementInput{forward:1.,..Default::default()},..Default::default()},
            simulation_paused:false};
        let (mut old_calls,mut swept_calls)=(Vec::new(),Vec::new());
        let a=old_controls.tick(&mut old,ctx.terrain,ctx.support,input,0.06,|to,h|{
            old_calls.push((to,h));false
        },|_,_|None).unwrap();
        let b=sweep_controls.tick_with_sweep(&mut swept,ctx.terrain,ctx.support,input,0.06,|actor,_,to,h|{
            assert_eq!(actor,ControlObstacleActor::Local(SessionRole::Solo));
            swept_calls.push((to,h));false
        },|_,_|None).unwrap();
        assert_eq!(old_calls,swept_calls);assert_eq!(a.session.movement,b.session.movement);
        assert_eq!(old.runtime().movement(),swept.runtime().movement());
        let before=swept.runtime().movement().foot_body();
        let mut rejected=0;
        let blocked=sweep_controls.tick_with_sweep(&mut swept,ctx.terrain,ctx.support,input,0.06,|actor,from,to,_|{
            assert_eq!(actor,ControlObstacleActor::Local(SessionRole::Solo));
            assert!(from.distance(before)<1e-6);
            if from.distance(to)>1e-6 {rejected+=1;return true;}false
        },|_,_|None).unwrap();
        assert!(rejected>0&&blocked.session.movement.blocked);
        assert_eq!(blocked.session.movement.advanced_m,0.);
        assert!(swept.runtime().movement().foot_body().distance(before)<1e-6);
        assert_eq!(blocked.hud.confirmed_area_m2,Some(0.));
        assert!(blocked.session.authority_fault.is_none());
    }
    #[test]
    fn actual_controller_loopback_host_motion_heat_shop_checkpoint_rejoin() {
        let temp = Temp::new();
        let support = WorldSupport::default();
        let ctx = start(&temp.0, &support, 10.);
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let (mut hc, mut host) = GlobalSessionControls::fresh_host(&ctx, addr).unwrap();
        let ticket = hc.private_join_ticket(&host).unwrap();
        let (mut gc, mut guest) = GlobalSessionControls::join_guest(&ctx, ticket).unwrap();
        assert_eq!(hc.hud(&host).unwrap().phase, SessionPhase::HostWaiting);
        assert_eq!(gc.hud(&guest).unwrap().phase, SessionPhase::GuestConnecting);
        assert!(gc.private_join_ticket(&guest).is_err());
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            let g = frame(&mut gc, &mut guest, &ctx, RuntimeInput::default(), 0.02);
            if h.hud.phase == SessionPhase::HostConnected && g.hud.phase == SessionPhase::GuestReady
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        let gh = gc.hud(&guest).unwrap();
        assert_eq!(gh.confirmed_area_m2, Some(0.));
        assert!(gh.confirmed_balance.is_none() && !gh.shop_available && !gh.checkpoint_available);
        assert!(!format!("{gh:?}").contains(&ticket.token_hex()));
        let denied = frame(
            &mut gc,
            &mut guest,
            &ctx,
            RuntimeInput {
                shop_open: true,
                shop_allowed: true,
                shop: Some(ShopAction::PurchaseAndSelect(1)),
                ..Default::default()
            },
            0.02,
        );
        assert!(matches!(
            denied.session.authority,
            SessionFrameAuthority::Guest {
                shop_denied: true,
                ..
            }
        ));
        assert!(
            gc.save_checkpoint(
                &guest,
                &temp.0.join("guest.forest-globe-checkpoint"),
                ctx.layout
            )
            .is_err()
        );
        let crouch = RuntimeInput {
            movement: MovementInput {
                crouch: true,
                ..Default::default()
            },
            ..Default::default()
        };
        // Guest drives actual authenticated crouch and look; wait for host-owned camera.
        for _ in 0..20 {
            frame(&mut gc, &mut guest, &ctx, crouch, 0.02);
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            thread::sleep(Duration::from_millis(2));
        }
        let remote = hc.hud(&host).unwrap().authoritative_remote_pose.unwrap();
        assert!(remote.crouched && remote.simulated_through > 0);
        let shot = RuntimeInput {
            heat_held: true,
            ..crouch
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut guest_received = 0.;
        while guest_received == 0. {
            frame(&mut gc, &mut guest, &ctx, shot, 0.02);
            let f = frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            if let SessionFrameAuthority::Host { network, .. } = &f.session.authority {
                for e in &network.network_events {
                    if let HostEvent::Heat(a) = e {
                        guest_received += a.credited_m2;
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "no host-authenticated guest heat"
            );
            thread::sleep(Duration::from_millis(2));
        }
        assert!(guest_received > 0. && guest_received <= 0.01);
        // Host moves only from verified network input, not a received world pose.
        let start = hc
            .hud(&host)
            .unwrap()
            .authoritative_remote_pose
            .unwrap()
            .distance_m;
        let walking = RuntimeInput {
            movement: MovementInput {
                forward: 0.5,
                crouch: true,
                ..Default::default()
            },
            ..Default::default()
        };
        for _ in 0..30 {
            frame(&mut gc, &mut guest, &ctx, walking, 0.02);
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            thread::sleep(Duration::from_millis(2));
        }
        let moved = hc
            .hud(&host)
            .unwrap()
            .authoritative_remote_pose
            .unwrap()
            .distance_m
            - start;
        assert!(moved > 0.1);
        // Stop sending guest network input; host idle expiry revokes trusted aim.
        for _ in 0..5 {
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.2);
        }
        assert!(hc.hud(&host).unwrap().authoritative_remote_pose.is_some());
        assert!(hc.trusted_remote_camera().is_none());
        // Normal host gameplay earns enough for first paid catalog upgrade.
        for _ in 0..500 {
            let f = frame(
                &mut hc,
                &mut host,
                &ctx,
                RuntimeInput {
                    movement: MovementInput {
                        forward: 0.2,
                        crouch: true,
                        ..Default::default()
                    },
                    heat_held: true,
                    ..Default::default()
                },
                0.2,
            );
            assert!(f.hud.confirmed_balance.is_some());
            if host.economy().unwrap().balance() >= host.economy().unwrap().tools()[1].price {
                break;
            }
        }
        let old = host.economy().unwrap().balance();
        let price = host.economy().unwrap().tools()[1].price;
        assert!(old >= price);
        let purchase = frame(
            &mut hc,
            &mut host,
            &ctx,
            RuntimeInput {
                shop_open: true,
                shop_allowed: true,
                shop: Some(ShopAction::PurchaseAndSelect(1)),
                ..Default::default()
            },
            0.,
        );
        assert!(
            matches!(purchase.session.authority,SessionFrameAuthority::Host{shop:Some(Ok(ref s)),..} if s.purchased)
        );
        assert!((host.economy().unwrap().balance() - (old - price)).abs() < 1e-10);
        let saved = host.capture_checkpoint(ctx.layout).unwrap();
        let world = host.network_world();
        let seq = host.source_sequence().unwrap();
        let path = temp.0.join("host.forest-globe-checkpoint");
        hc.save_checkpoint(&host, &path, ctx.layout).unwrap();
        gc.disconnect_guest(&mut guest).unwrap();
        assert_eq!(
            gc.hud(&guest).unwrap().phase,
            SessionPhase::GuestDisconnected
        );
        assert!(gc.hud(&guest).unwrap().confirmed_area_m2.is_none());
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            if h.hud.phase == SessionPhase::HostWaiting {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        drop(host);
        drop(hc);
        let (mut hc, mut host) =
            GlobalSessionControls::resume_host(&ctx, &path, addr, world, seq).unwrap();
        assert_eq!(
            saved.forest(),
            host.capture_checkpoint(ctx.layout).unwrap().forest()
        );
        gc.reconnect_guest(&mut guest, hc.private_join_ticket(&host).unwrap())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            frame(&mut hc, &mut host, &ctx, RuntimeInput::default(), 0.02);
            let g = frame(&mut gc, &mut guest, &ctx, RuntimeInput::default(), 0.02);
            if g.hud.phase == SessionPhase::GuestReady && g.hud.guest_session == Some(2) {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(host.source_sequence(), Some(seq));
        assert_eq!(
            host.surface().unwrap().snapshot(),
            guest.surface().unwrap().snapshot()
        );
        assert_eq!(gc.hud(&guest).unwrap().confirmed_area_m2, host.area_m2());
        println!(
            "E249_SESSION_CONTROLS guest_heat={guest_received:.9} host_peer_distance={moved:.6} stale_aim_revoked=true paid_upgrade=true checkpoint_exact=true session=2 guest_readonly=true private_ticket_hidden=true"
        );
    }
}
