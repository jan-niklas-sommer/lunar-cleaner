//! Actual E248 canonical balance file and native StorySettings contract.
#![allow(dead_code)]
#[path = "../src/forest_planet/fleet_profiles.rs"]
mod fleet_profiles;
#[path = "../src/forest_planet/global_story_settings.rs"]
mod global_story_settings;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_story::{PreviewStory, StorySettings};
    use progression::{
        AreaUnits, ConfirmedThawReceipt, Progression, VillageStatus, VillageThawDelta,
    };
    use std::{fs, path::PathBuf};
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FULL_FROST, FrostSurface};

    fn assets() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
    }
    fn text() -> String {
        fs::read_to_string(assets().join("balancing.toml")).unwrap()
    }
    fn parse(s: &str) -> Result<StorySettings, String> {
        global_story_settings::from_toml(s)
    }
    #[test]
    fn actual_file_produces_strict_native_story_settings_and_unchanged_fleet() {
        let source = text();
        let settings: StorySettings = global_story_settings::load(&assets()).unwrap();
        assert_eq!(settings, parse(&source).unwrap());
        assert_eq!(settings.village_region_extra_m, 0.);
        assert_eq!(settings.planet_completion_reward, 0);
        let actual: Vec<_> = settings
            .village_milestones
            .iter()
            .map(|m| (m.id, m.threshold_ppm, m.status, m.reward))
            .collect();
        assert_eq!(
            actual,
            vec![
                (8, 200000, VillageStatus::LightsOn, 0),
                (9, 600000, VillageStatus::Habitable, 0),
                (10, 980000, VillageStatus::Restored, 0)
            ]
        );
        // Separate legacy extension does not alter the actual fleet profile.
        let mut table: toml::Table = toml::from_str(&source).unwrap();
        assert!(table.remove("waldgeschichte").is_some());
        let stripped = toml::to_string(&table).unwrap();
        let a = fleet_profiles::FleetProfiles::from_toml(&source).unwrap();
        let b = fleet_profiles::FleetProfiles::from_toml(&stripped).unwrap();
        assert_eq!(
            postcard::to_stdvec(&a).unwrap(),
            postcard::to_stdvec(&b).unwrap()
        );
        assert!(parse(&stripped).is_err());
        println!(
            "STORY_BALANCE_FILE version=1 thresholds_ppm=200000/600000/980000 bonus=0 same_fleet_bytes=true"
        );
    }

    #[test]
    fn missing_malformed_wrong_order_and_bonus_story_profile_denied() {
        let source = text().replace("\r\n", "\n");
        let section = source.split_once("[waldgeschichte]").unwrap().1;
        let s = format!("[waldgeschichte]{section}");
        let mut invalid = vec![
            s.replacen("version = 1", "version = 2", 1),
            s.replacen("version = 1", "", 1),
            s.replacen(
                "village_region_extra_m = 0.0",
                "village_region_extra_m = nan",
                1,
            ),
            s.replacen(
                "village_region_extra_m = 0.0",
                "village_region_extra_m = -1.0",
                1,
            ),
            s.replacen(
                "village_region_extra_m = 0.0",
                "village_region_extra_m = \"0\"",
                1,
            ),
            s.replacen(
                "planet_completion_reward = 0",
                "planet_completion_reward = 1",
                1,
            ),
            s.replacen("planet_completion_reward = 0", "", 1),
            s.replacen("\nreward = 0\n", "\nreward = 1\n", 1),
            s.replacen("id = 9", "id = 8", 1),
            s.replacen("id = 9", "id = 0", 1),
            s.replacen("id = 9", "id = -1", 1),
            s.replacen("threshold_ppm = 600000", "threshold_ppm = 200000", 1),
            s.replacen("threshold_ppm = 980000", "threshold_ppm = 1000001", 1),
            s.replacen("threshold_ppm = 200000", "threshold_ppm = 0", 1),
            s.replacen("status = \"Habitable\"", "status = \"LightsOn\"", 1),
            s.replacen("status = \"Habitable\"", "status = \"Unknown\"", 1),
            s.replacen("status = \"Habitable\"", "status = \"Frozen\"", 1),
            s.replacen("version = 1", "version = 1\nunknown = 1", 1),
            s.replacen(
                "planet_completion_reward = 0",
                "planet_completion_reward = 0\nunknown = 1",
                1,
            ),
            s.replacen("id = 8", "id = 8\nunknown = 1", 1),
        ];
        invalid.push(
            s.rsplit_once("[[waldgeschichte.settings.village_milestones]]")
                .unwrap()
                .0
                .to_string(),
        );
        invalid.push(format!("{s}\n[[waldgeschichte.settings.village_milestones]]\nid=11\nthreshold_ppm=990000\nstatus=\"Restored\"\nreward=0\n"));
        assert!(parse(&s).is_ok());
        let shifted =
            parse(&s.replacen("threshold_ppm = 200000", "threshold_ppm = 210000", 1)).unwrap();
        assert_eq!(shifted.village_milestones[0].threshold_ppm, 210000);
        for (i, p) in invalid.iter().enumerate() {
            assert!(parse(p).is_err(), "accepted malformed profile #{}", i);
        }
        println!("STORY_BALANCE_BAD rejected={}", invalid.len());
    }

    #[test]
    fn actual_fine_layout_config_and_exact_visual_thresholds_without_bonus() {
        let settings: StorySettings = global_story_settings::load(&assets()).unwrap();
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let f = FrostSurface::new(t.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let s = PreviewStory::new(&l, &f, &settings).unwrap();
        let hud = s.hud(home.direction);
        assert_eq!(hud.villages_total, 24);
        assert_eq!(hud.nearby.unwrap().progress.status, VillageStatus::Frozen);
        let snap = s.snapshot();
        assert_eq!(
            snap.progression.config.village_milestones,
            settings.village_milestones
        );
        let restored = PreviewStory::restore(&l, &f, &settings, snap.clone()).unwrap();
        assert_eq!(restored.snapshot(), snap);
        // Unit-level threshold test using the real generated layout's exact
        // area/config; this does not assert a physical thaw or wallet payment.
        let cfg = snap.progression.config;
        let id = home.id.0;
        let total = cfg
            .villages
            .iter()
            .find(|v| v.id == id)
            .unwrap()
            .total_area
            .0;
        let mut p = Progression::new(cfg.clone()).unwrap();
        let mut last = 0;
        let mut seq = 0;
        for m in settings.village_milestones {
            let at = ((total as u128 * m.threshold_ppm as u128 + 999999) / 1000000) as u64;
            let prev_status = p.village(id).unwrap().status;
            for (target, crossing) in [(at - 1, false), (at, true)] {
                seq += 1;
                let r = p
                    .apply(ConfirmedThawReceipt {
                        world: cfg.world,
                        sequence: seq,
                        newly_thawed: AreaUnits(target - last),
                        villages: vec![VillageThawDelta {
                            id,
                            newly_thawed: AreaUnits(target - last),
                        }],
                    })
                    .unwrap();
                last = target;
                if crossing {
                    assert_eq!(p.village(id).unwrap().status, m.status);
                    assert_eq!(r.new_rewards.len(), 1);
                    assert_eq!(r.new_rewards[0].amount, 0);
                } else {
                    assert_eq!(
                        p.village(id).unwrap().status,
                        if prev_status == VillageStatus::Frozen {
                            VillageStatus::Thawing
                        } else {
                            prev_status
                        }
                    );
                    assert!(r.new_rewards.is_empty());
                }
            }
        }
        assert!(!p.planet_restored());
        assert!(last < total);
        assert!(p.earned_rewards().all(|r| r.amount == 0));
        println!(
            "STORY_BALANCE_FINE villages={} home_units={} thresholds_exact=true no_bonus=true no_planet_win_at_98_percent=true",
            hud.villages_total, total
        );
    }

    #[test]
    fn actual_frost_coarse_fixture_visual_progression_zero_reward_and_rejoin() {
        let settings: StorySettings = global_story_settings::load(&assets()).unwrap();
        let t = ForestTerrain::new(95, 2000.).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        // Actual before/after FrostSurface discs; coarser CPU fixture, not
        // production per-tool performance or gameplay thaw speed acceptance.
        let mut f = FrostSurface::new(t.radius_m(), 2048).unwrap();
        let mut s = PreviewStory::new(&l, &f, &settings).unwrap();
        for (i, (scale, status)) in [
            (0.55, VillageStatus::LightsOn),
            (0.85, VillageStatus::Habitable),
            (1.1, VillageStatus::Restored),
        ]
        .into_iter()
        .enumerate()
        {
            let (delta, before) = f
                .apply_disc_with_before(home.direction, home.clearing_radius_m * scale, FULL_FROST)
                .unwrap();
            let receipt = s
                .accept_authority(i as u64 + 1, &f, &delta, |c| before.frost_cell(c))
                .unwrap();
            assert!(receipt.authority_new_area_m2 > 0.);
            assert_eq!(s.village(home.id.0).unwrap().progress.status, status);
            assert_eq!(receipt.new_rewards.len(), 1);
            assert_eq!(receipt.new_rewards[0].amount, 0);
            let replay = s
                .accept_authority(i as u64 + 1, &f, &delta, |c| before.frost_cell(c))
                .unwrap();
            assert!(replay.replay && replay.new_rewards.is_empty());
        }
        assert!(!s.hud(home.direction).planet_restored);
        let snap = s.snapshot();
        let restored = PreviewStory::restore(&l, &f, &settings, snap.clone()).unwrap();
        assert_eq!(restored.snapshot(), snap);
        assert!(restored.earned_rewards().all(|r| r.amount == 0));
        println!(
            "STORY_BALANCE_ACTUAL_FROST seed=95 source_seq={} area_m2={:.8} restored_villages={} zero_reward=true replay_zero=true rejoin=true",
            s.last_source_sequence(),
            f.thawed_area_m2(),
            s.hud(home.direction).villages_restored
        );
    }
}
