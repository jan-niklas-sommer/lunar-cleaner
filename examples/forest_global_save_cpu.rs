//! E249 stand-alone CPU integration gate using the actual globe runtime,
//! sparse frost authority, economy, existing FORESTV1 codec and replica.
//! No production save paths, renderer, window, GPU or network listeners.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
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
fn main() {}

#[cfg(test)]
mod global_save_tests {
    use super::*;
    use bevy::math::DVec3;
    use global_gameplay_runtime::RuntimeInput;
    use global_movement::{MovementInput, MovementSettings};
    use global_save_adapter::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_economy::ForestEconomy;
    use preview_world_support::WorldSupport;
    use replica::{
        AuthorizedThaw, CommandId, FrostGuest, FrostHost, HostResult, ReplicaError, WorldIdentity,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
        },
    };
    use terrain::{ForestTerrain, ForestTerrainSettings};
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    static UNIQUE: AtomicU64 = AtomicU64::new(0);
    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "E249-global-save-{}-{}",
                std::process::id(),
                UNIQUE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            fs::write(
                p.join("balancing.toml"),
                include_bytes!("../assets/balancing.toml"),
            )
            .unwrap();
            Self(p)
        }
        fn slot(&self) -> PathBuf {
            self.0.join("world.forest-globe")
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            // Delete only the explicitly created files, never a caller's world.
            for name in [
                "balancing.toml",
                "world.forest-globe",
                "legacy.forest-globe",
                "legacy.forest-preview",
            ] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
    fn world() -> &'static (ForestTerrain, ForestLayout, GlobalSaveProfile) {
        static WORLD: OnceLock<(ForestTerrain, ForestLayout, GlobalSaveProfile)> = OnceLock::new();
        WORLD.get_or_init(|| {
            let terrain = ForestTerrain::new(42, 2000.).unwrap();
            let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
            let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
            (terrain, layout, profile)
        })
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
    fn fresh_frost() -> FrostSurface {
        FrostSurface::new(world().0.radius_m(), FINE_FACE_RESOLUTION).unwrap()
    }
    fn apply(host: &mut FrostHost, economy: &mut ForestEconomy, cmd: AuthorizedThaw) -> f64 {
        match host.apply(cmd).unwrap() {
            HostResult::Accepted {
                receipt: Some(receipt),
                ..
            } => {
                let area = receipt.into_area_m2();
                economy.record_area(area);
                area
            }
            _ => 0.,
        }
    }
    fn paid_authority(root: &TempRoot) -> (FrostHost, ForestEconomy, AuthorizedThaw) {
        let (_, _, p) = world();
        let world = WorldIdentity {
            epoch: 11,
            profile: 7,
        };
        let mut host = FrostHost::new(world, fresh_frost()).unwrap();
        host.authorize_session(1, 1).unwrap();
        let mut eco = ForestEconomy::load(&root.0, false).unwrap();
        let center = DVec3::from_array(p.identity().layout.origin_direction);
        let direction = center.any_orthonormal_vector();
        let mut last = None;
        for i in 0..32_u64 {
            let pulse = eco.tick_heat(1., true, true)[0];
            let command = AuthorizedThaw {
                world,
                id: CommandId {
                    peer: 1,
                    session: 1,
                    sequence: i + 1,
                },
                center: (center + direction * (i as f64 * 0.2 / 2000.)).normalize(),
                radius_m: f64::from(pulse.radius_m),
                budget_m2: pulse.budget_m2,
            };
            assert!((0.0099..=0.01).contains(&apply(&mut host, &mut eco, command)));
            last = Some(command);
        }
        assert_eq!(eco.purchase(1), Ok(true));
        assert!(eco.select(1));
        (host, eco, last.unwrap())
    }

    #[test]
    fn actual_spherical_authority_save_readback_exact_wallet_rejoin_and_replay() {
        let root = TempRoot::new();
        let (_, _, profile) = world();
        let (host, economy, last) = paid_authority(&root);
        save_global(&root.slot(), profile, host.surface(), &economy).unwrap();
        let raw = fs::read(root.slot()).unwrap();
        assert_eq!(&raw[..8], b"FORESTV1");
        let saved = save::decode_for_world(&raw, profile.identity()).unwrap();
        let loaded = load_global(&root.slot(), profile, &root.0, false).unwrap();
        assert_eq!(loaded.frost.snapshot(), host.surface().snapshot());
        assert_eq!(
            capture_global(profile, &loaded.frost, &loaded.economy).unwrap(),
            saved
        );
        assert_eq!(
            loaded.economy.balance().to_bits(),
            economy.balance().to_bits()
        );
        assert_eq!(loaded.economy.selected().id, "feuerstock");
        let mut eco = loaded.economy;
        assert_eq!(eco.purchase(1), Ok(false));
        assert!(eco.tick_heat(0.001, true, true).is_empty());
        // Actual same-epoch replica restart requires the matching retained
        // frontier; this test pairs the in-memory frontier with the disk save.
        let frontier = host.snapshot();
        assert_eq!(frontier.frost, loaded.frost.snapshot());
        assert_eq!(
            frontier.authoritative_area_m2.to_bits(),
            eco.area().to_bits()
        );
        let mut restored = FrostHost::restore(frontier).unwrap();
        assert!(matches!(
            restored.apply(last).unwrap(),
            HostResult::Duplicate {
                accepted_through: 32
            }
        ));
        let guest = FrostGuest::join(restored.snapshot()).unwrap();
        assert_eq!(guest.surface().snapshot(), loaded.frost.snapshot());
        restored.authorize_session(1, 2).unwrap();
        assert_eq!(
            restored.apply(last).unwrap_err(),
            ReplicaError::StaleSession
        );
        let repeated = AuthorizedThaw {
            id: CommandId {
                peer: 1,
                session: 2,
                sequence: 1,
            },
            ..last
        };
        assert_eq!(apply(&mut restored, &mut eco, repeated), 0.);
        assert_eq!(eco.balance().to_bits(), economy.balance().to_bits());
        // Without matching frontier, a disk-only solo restore never resumes
        // the previous epoch. Old packets are rejected on new authority.
        let new_world = WorldIdentity {
            epoch: 12,
            profile: last.world.profile,
        };
        let mut new_host = FrostHost::new(new_world, loaded.frost).unwrap();
        new_host.authorize_session(1, 1).unwrap();
        assert_eq!(
            new_host.apply(last).unwrap_err(),
            ReplicaError::ForeignWorld
        );
        let repeated = AuthorizedThaw {
            world: new_world,
            id: CommandId {
                peer: 1,
                session: 1,
                sequence: 1,
            },
            ..last
        };
        assert_eq!(apply(&mut new_host, &mut eco, repeated), 0.);
        assert_eq!(eco.balance().to_bits(), economy.balance().to_bits());
        assert_eq!(
            capture_global(profile, new_host.surface(), &eco).unwrap(),
            saved
        );
        save_global(&root.slot(), profile, new_host.surface(), &eco).unwrap();
        assert_eq!(fs::read(root.slot()).unwrap(), raw);
        println!(
            "GLOBAL_SAVE_ROUNDTRIP area_m2={:.9} balance={:.9} selected={} old_packet=rejected duplicate_credit=0 bytes={}",
            eco.area(),
            eco.balance(),
            eco.selected().id,
            raw.len()
        );
    }

    #[test]
    fn movement_identity_not_camera_or_player_pose_and_checked_home_restart() {
        let (terrain, layout, profile) = world();
        let root = TempRoot::new();
        let frost = fresh_frost();
        let mut frost = frost;
        let mut eco = ForestEconomy::load(&root.0, false).unwrap();
        let support = WorldSupport::default();
        let home = layout.villages().iter().find(|x| x.is_homebase).unwrap();
        // Same 10m home/trail launch used by the actual globe entry.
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
        let tangent = (endpoint - home.direction * endpoint.dot(home.direction)).normalize();
        let a: f64 = 10. / terrain.radius_m();
        let spawn = (home.direction * a.cos() + tangent * a.sin()).normalize();
        let heading = (home.direction - spawn * home.direction.dot(spawn)).normalize();
        let mut runtime = restart_global_runtime(
            profile,
            terrain,
            layout,
            &support,
            spawn,
            heading,
            -0.07,
            settings(),
        )
        .unwrap();
        let first_pose = runtime.movement().direction();
        let before = profile.identity().clone();
        let step = runtime
            .tick(
                terrain,
                &support,
                &mut frost,
                &mut eco,
                RuntimeInput {
                    movement: MovementInput {
                        forward: 1.,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                0.2,
                |_, _| false,
                |_, _| None,
                |_, _| {},
            )
            .unwrap();
        assert!(step.movement.advanced_m > 0.);
        assert_ne!(runtime.movement().direction(), first_pose);
        assert_eq!(
            global_save_profile(terrain, layout, 0.15)
                .unwrap()
                .identity(),
            &before
        );
        save_global(&root.slot(), profile, &frost, &eco).unwrap();
        let loaded = load_global(&root.slot(), profile, &root.0, false).unwrap();
        assert_eq!(loaded.frost.snapshot(), frost.snapshot());
        let fresh = restart_global_runtime(
            profile,
            terrain,
            layout,
            &support,
            spawn,
            heading,
            -0.07,
            settings(),
        )
        .unwrap();
        assert_eq!(fresh.movement().direction(), first_pose);
        assert_eq!(fresh.movement().distance_m(), 0.);
        assert!(
            restart_global_runtime(
                profile,
                terrain,
                layout,
                &support,
                -spawn,
                heading,
                -0.07,
                settings()
            )
            .is_err()
        );
        let other = ForestTerrain::new(43, 2000.).unwrap();
        assert!(global_save_profile(&other, layout, 0.15).is_err());
        let altered = ForestTerrain::with_settings(
            42,
            2000.,
            ForestTerrainSettings {
                mean_elevation_m: terrain.settings().mean_elevation_m + 0.1,
                ..terrain.settings()
            },
        )
        .unwrap();
        assert!(global_save_profile(&altered, layout, 0.15).is_err());
        let thick = global_save_profile(terrain, layout, 0.16).unwrap();
        assert!(load_global(&root.slot(), &thick, &root.0, false).is_err());
    }

    #[test]
    fn identical_seed_radius_and_ground_anchors_cannot_hide_different_moisture_or_normals() {
        let (terrain, layout, profile) = world();
        let exact = global_save_profile(terrain, layout, 0.15).unwrap();
        assert_eq!(exact, *profile);
        assert!(layout.matches_terrain(terrain));
        let frozen = terrain.settings();
        // Both changes keep all actual village ground positions/dry sites
        // identical in this world, so the former anchor-only check passed.
        for changed in [
            ForestTerrainSettings {
                moisture_wavelength_m: frozen.moisture_wavelength_m * 1.01,
                ..frozen
            },
            ForestTerrainSettings {
                normal_probe_step_m: frozen.normal_probe_step_m * 1.01,
                ..frozen
            },
        ] {
            let altered =
                ForestTerrain::with_settings(terrain.seed(), terrain.radius_m(), changed).unwrap();
            assert_eq!(altered.seed(), terrain.seed());
            assert_eq!(altered.radius_m().to_bits(), terrain.radius_m().to_bits());
            for v in layout.villages() {
                let a = altered.sample(v.direction).unwrap();
                assert_eq!(
                    a.water,
                    terrain::WaterKind::Dry,
                    "former anchor check precondition"
                );
                assert!(
                    a.ground_position().distance(v.ground_position) <= 1e-8,
                    "former anchor check precondition"
                );
            }
            assert!(!layout.matches_terrain(&altered));
            assert_eq!(
                global_save_profile(&altered, layout, 0.15).unwrap_err(),
                "globe layout/terrain frozen profile mismatch"
            );
            let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
            assert!(
                restart_global_runtime(
                    profile,
                    &altered,
                    layout,
                    &WorldSupport::default(),
                    home.direction,
                    home.access_heading,
                    0.,
                    settings()
                )
                .is_err()
            );
        }
        assert_eq!(global_save_profile(terrain, layout, 0.15).unwrap(), exact);
        println!(
            "GLOBAL_SAVE_PROFILE_EXACT same_seed_radius_anchors=true moisture_mismatch=rejected normal_probe_mismatch=rejected valid_identity_unchanged=true"
        );
    }

    #[test]
    fn actual_fleet_balancing_addition_preserves_existing_normal_and_sandbox_save_profile() {
        let (_, _, profile) = world();
        // Read exact tracked TOML via the existing isolated fixture. The new
        // waldflotte section is not silently allowed to change this live
        // tool-only wallet or replace its fine frost profile.
        for sandbox in [false, true] {
            let root = TempRoot::new();
            let conf = root.0.join("balancing.toml");
            let config = fs::read_to_string(&conf).unwrap();
            let parsed: toml::Value = toml::from_str(&config).unwrap();
            let fleet = parsed.get("waldflotte").expect("current Main fleet table");
            assert_eq!(
                fleet
                    .get("tiers")
                    .and_then(toml::Value::as_array)
                    .unwrap()
                    .len(),
                5
            );
            let fleet_resolution = u32::try_from(
                fleet
                    .get("face_resolution")
                    .and_then(toml::Value::as_integer)
                    .unwrap(),
            )
            .unwrap();
            assert_ne!(fleet_resolution, FINE_FACE_RESOLUTION);
            let (without_fleet, _added) = config
                .split_once("\n[waldflotte]")
                .expect("tracked appended fleet table");
            let mut frost = fresh_frost();
            let mut economy = ForestEconomy::load(&root.0, sandbox).unwrap();
            assert!(
                capture_global(
                    profile,
                    &FrostSurface::new(world().0.radius_m(), fleet_resolution).unwrap(),
                    &economy
                )
                .is_err()
            );
            // Valid existing fine profile made with the currently staged full
            // fleet-containing config; normal earns real area, sandbox stays
            // free purchase. Snapshot comparisons use exact values/bytes.
            if sandbox {
                assert_eq!(economy.purchase(9), Ok(true));
                assert!(economy.select(9));
            }
            let pulse = economy
                .tick_heat(if sandbox { 0.05 } else { 1. }, true, true)
                .pop()
                .unwrap();
            let d = frost
                .apply_budgeted_disc(DVec3::Y, f64::from(pulse.radius_m), pulse.budget_m2)
                .unwrap();
            assert!(d.newly_thawed_m2 > 0.);
            economy.record_area(d.newly_thawed_m2);
            save_global(&root.slot(), profile, &frost, &economy).unwrap();
            let bytes = fs::read(root.slot()).unwrap();
            let original = capture_global(profile, &frost, &economy).unwrap();
            // Old config without the newly appended unrelated fleet table
            // produces the same snapshot. Re-adding exact original full table
            // is not a migration or silent wallet/frost replacement.
            // Keep the final LF: a CRLF checkout's prefix otherwise ends in a bare CR.
            fs::write(&conf, format!("{without_fleet}\n")).unwrap();
            let legacy = load_global(&root.slot(), profile, &root.0, sandbox).unwrap();
            assert_eq!(
                capture_global(profile, &legacy.frost, &legacy.economy).unwrap(),
                original
            );
            save_global(&root.slot(), profile, &legacy.frost, &legacy.economy).unwrap();
            assert_eq!(fs::read(root.slot()).unwrap(), bytes);
            fs::write(&conf, &config).unwrap();
            let restored = load_global(&root.slot(), profile, &root.0, sandbox).unwrap();
            assert_eq!(
                capture_global(profile, &restored.frost, &restored.economy).unwrap(),
                original
            );
            assert!(load_global(&root.slot(), profile, &root.0, !sandbox).is_err());
            let wrong = ForestEconomy::load(&root.0, !sandbox).unwrap();
            assert!(save_global(&root.slot(), profile, &fresh_frost(), &wrong).is_err());
            assert_eq!(fs::read(root.slot()).unwrap(), bytes);
            println!(
                "GLOBAL_SAVE_FLEET_CONFIG mode={} tiers=5 existing_mask_resolution={} fleet_raster={} byteidentical=true wrong_role=rejected",
                if sandbox { "sandbox" } else { "normal" },
                FINE_FACE_RESOLUTION,
                fleet_resolution
            );
        }
    }

    #[test]
    fn atomic_slot_keeps_foreign_legacy_and_never_regresses() {
        let root = TempRoot::new();
        let (_, _, profile) = world();
        let (host, eco, _) = paid_authority(&root);
        save_global(&root.slot(), profile, host.surface(), &eco).unwrap();
        let bytes = fs::read(root.slot()).unwrap();
        let empty = fresh_frost();
        let fresh = ForestEconomy::load(&root.0, false).unwrap();
        assert!(save_global(&root.slot(), profile, &empty, &fresh).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), bytes);
        let (t, l, _) = world();
        let other = global_save_profile(t, l, 0.16).unwrap();
        assert!(save_global(&root.slot(), &other, &empty, &fresh).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), bytes);
        let sandbox = ForestEconomy::load(&root.0, true).unwrap();
        assert!(save_global(&root.slot(), profile, &empty, &sandbox).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), bytes);
        for name in ["legacy.forest-preview", "legacy.forest-globe"] {
            let p = root.0.join(name);
            fs::write(&p, b"EISPLAN1 old save").unwrap();
            assert!(save_global(&p, profile, &empty, &fresh).is_err());
            assert!(load_global(&p, profile, &root.0, false).is_err());
            assert_eq!(fs::read(&p).unwrap(), b"EISPLAN1 old save");
        }
        let remaining: Vec<_> = fs::read_dir(&root.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(remaining.len(), 4);
        assert!(
            remaining
                .iter()
                .all(|n| !n.to_string_lossy().ends_with(".tmp"))
        );
    }

    #[test]
    fn rejects_coarse_wrong_world_underpaid_and_balancing_drift_without_mutation() {
        let root = TempRoot::new();
        let (_, _, profile) = world();
        let (host, eco, _) = paid_authority(&root);
        let saved = capture_global(profile, host.surface(), &eco).unwrap();
        assert!(capture_global(profile, &FrostSurface::new(2000., 32).unwrap(), &eco).is_err());
        let mut wrong = saved.clone();
        wrong.world.layout.recipe_digest[0] ^= 1;
        assert!(restore_global_snapshot(profile, &wrong, &root.0, false).is_err());
        assert!(restore_global_snapshot(profile, &saved, &root.0, true).is_err());
        let mut under = saved.clone();
        under.wallet.paid_area_m2 -= 0.001;
        under.wallet.balance -= 0.001 * under.wallet.money_per_m2;
        assert!(under.validate().is_ok());
        assert!(restore_global_snapshot(profile, &under, &root.0, false).is_err());
        let mut progress = saved.clone();
        progress.progression = Some(save::ForestProgression {
            schema: save::FOREST_PROGRESSION_SCHEMA,
            completed_regions: vec![],
            receipts: vec![],
        });
        assert!(progress.validate().is_ok());
        assert!(restore_global_snapshot(profile, &progress, &root.0, false).is_err());
        save_global(&root.slot(), profile, host.surface(), &eco).unwrap();
        let bytes = fs::read(root.slot()).unwrap();
        let conf = root.0.join("balancing.toml");
        let original = fs::read_to_string(&conf).unwrap();
        assert!(original.contains("geld_pro_m2 = 1.0"));
        fs::write(
            &conf,
            original.replacen("geld_pro_m2 = 1.0", "geld_pro_m2 = 2.0", 1),
        )
        .unwrap();
        assert!(load_global(&root.slot(), profile, &root.0, false).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), bytes);
        fs::write(&conf, original).unwrap();
        assert!(load_global(&root.slot(), profile, &root.0, false).is_ok());
        let mut corrupt = bytes.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 1;
        fs::write(root.slot(), &corrupt).unwrap();
        assert!(load_global(&root.slot(), profile, &root.0, false).is_err());
        assert!(save_global(&root.slot(), profile, host.surface(), &eco).is_err());
        assert_eq!(fs::read(root.slot()).unwrap(), corrupt);
    }

    #[test]
    fn sandbox_role_restores_exactly_and_never_opens_normal_slot() {
        let root = TempRoot::new();
        let (_, _, profile) = world();
        let mut frost = fresh_frost();
        let mut eco = ForestEconomy::load(&root.0, true).unwrap();
        assert_eq!(eco.purchase(9), Ok(true));
        assert!(eco.select(9));
        let pulse = eco.tick_heat(0.05, true, true).pop().unwrap();
        let delta = frost
            .apply_budgeted_disc(DVec3::Y, f64::from(pulse.radius_m), pulse.budget_m2)
            .unwrap();
        eco.record_area(delta.newly_thawed_m2);
        save_global(&root.slot(), profile, &frost, &eco).unwrap();
        let loaded = load_global(&root.slot(), profile, &root.0, true).unwrap();
        assert_eq!(loaded.economy.persistence_terms().2, 0.);
        assert_eq!(loaded.economy.balance().to_bits(), eco.balance().to_bits());
        assert_eq!(loaded.frost.snapshot(), frost.snapshot());
        assert!(load_global(&root.slot(), profile, &root.0, false).is_err());
    }
}
