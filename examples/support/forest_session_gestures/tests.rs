use super::*;

#[test]
fn greeting_uses_the_action_retry_interval_and_leaves_old_guests_alone() {
    let t = Instant::now();
    let d = preview_coop::ACTION_SUBSCRIBE_INTERVAL;
    let mut h = Handshake::default();
    assert!(h.repeat_hello(t));
    for i in 0..3 {
        let now = t + d * i;
        assert!(h.repeat_hello(now));
        h.last = Some(now);
        h.hellos += 1;
        assert!(!h.repeat_hello(now + d / 2));
    }
    assert!(!h.repeat_hello(t + d * 100));
    assert!(h.due(t + d * 100));
}

#[test]
fn readiness_follows_the_real_meter_and_swim_constants() {
    let rules = Rules::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
    assert!(rules.bewegung.interaktion_m > native_swim::INSIDE_PARTNER_M);
}

#[test]
fn restored_village_offers_a_party_only_on_the_current_confirmed_transition() {
    use crate::{
        preview_story::{StoryHud, VillagePresentation},
        progression::{AreaUnits, ProgressWorldId, VillageStatus, VillageView},
    };
    let mut before = StoryHud {
        world: ProgressWorldId {
            seed: 42,
            layout_version: 1,
            layout_fingerprint: 2,
        },
        planet_thawed: AreaUnits(500),
        planet_total: AreaUnits(1000),
        planet_fraction_ppm: 500_000,
        villages_total: 2,
        villages_restored: 0,
        planet_restored: false,
        nearby: Some(VillagePresentation::from(VillageView {
            id: 1,
            thawed_area: AreaUnits(1),
            total_area: AreaUnits(100),
            fraction_ppm: 10_000,
            status: VillageStatus::Thawing,
        })),
    };
    let mut current = before;
    current.nearby.as_mut().unwrap().warm_lights = true;
    assert_eq!(milestone(before, current), Some(Kind::Cheer));
    current.nearby.as_mut().unwrap().progress.id = 2;
    assert_eq!(milestone(before, current), None);
    current.villages_restored = 1;
    assert_eq!(milestone(before, current), Some(Kind::Village));
    assert_eq!(milestone(current, current), None);
    before.world.seed += 1;
    assert_eq!(milestone(before, current), None);
}

#[test]
fn late_guest_clock_never_rewinds_the_contact_or_runs_through_a_stall() {
    let binding = SessionBinding::new(
        crate::replica::WorldIdentity {
            epoch: 1,
            profile: 7,
        },
        2,
        3,
    )
    .unwrap();
    let rules = Rules::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
    let mut party = Party::new(binding, Actor::Guest, rules);
    let clock = crate::global_world_time::WorldTimeSnapshot {
        version: 1,
        authority_profile: 7,
        confirmed_frame: 80,
        phase_tick: 120,
        carry_bits: 0.25_f64.to_bits(),
    };
    party.read.tick = 121;
    party.time(clock, 0.01);
    assert_eq!(party.phase, 121.);
    for _ in 0..400 {
        party.time(clock, 0.01);
    }
    assert_eq!(party.phase, 124.);
    party.time(
        crate::global_world_time::WorldTimeSnapshot {
            confirmed_frame: 81,
            phase_tick: 123,
            ..clock
        },
        0.01,
    );
    assert_eq!(party.phase, 124.);
    // The V8 event can overtake a coalesced WorldTime update. Its tick is
    // already confirmed, so do not spend the duet catching up to its start.
    party.read.tick = 133;
    party.time(
        crate::global_world_time::WorldTimeSnapshot {
            confirmed_frame: 81,
            phase_tick: 123,
            ..clock
        },
        0.,
    );
    assert_eq!(party.phase, 133.);
}
