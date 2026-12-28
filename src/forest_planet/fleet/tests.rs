//! Short regressions on real TOML, spherical raster and shop, without a renderer.
use super::*;
fn setup() -> (FleetProfiles, ForestEconomy, FrostSurface) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let profiles = FleetProfiles::load(&root).unwrap();
    let frost = FrostSurface::new(RADIUS, profiles.face_resolution).unwrap();
    (profiles, ForestEconomy::load(&root, false).unwrap(), frost)
}

#[test]
fn shared_heat_never_exceeds_one_budget_or_pays_a_clear_disc() {
    let (cfg, mut money, mut frost) = setup();
    let p = &cfg.tiers[0];
    let mut device = Work::default();
    device.switch(Mode::Auto);
    let at = DVec3::Y;
    let heading = DVec3::X;
    let grid =
        streaming::ChunkGrid::new(streaming::StreamingSettings::default().graph_face_side).unwrap();
    let mut chunks = BTreeSet::new();
    let start = money.balance();
    for _ in 0..10 {
        let before = money.area();
        device
            .pulse(
                p,
                at,
                heading,
                cfg.pulse_s,
                &mut frost,
                &mut money,
                |s, d, _| {
                    remember(&mut chunks, s, grid, &d.changed_tiles).unwrap();
                },
                |_| true,
            )
            .unwrap();
        assert!(money.area() - before <= p.area_m2_s() * cfg.pulse_s + 1e-8);
    }
    assert!(chunks.contains(&grid.cell_for(device.target(p, at, heading)).unwrap()));
    assert!(device.contacts.is_empty());
    assert_eq!(device.last_m2, 0.);
    assert!(money.balance() > start);
    assert!((money.area() - frost.thawed_area_m2()).abs() < 1e-7);
    let paid = money.balance();
    device.switch(Mode::Manual);
    device
        .pulse(
            p,
            at,
            heading,
            cfg.pulse_s,
            &mut frost,
            &mut money,
            |_, _, _| panic!("duplicate"),
            |_| true,
        )
        .unwrap();
    assert_eq!(money.balance(), paid);
}

#[test]
fn seat_mode_and_beam_axis_are_independent_of_camera() {
    let (cfg, _, _) = setup();
    let mut work = Work::default();
    let pilot = Controls {
        manual: true,
        lateral: 1.,
        reach: -1.,
        ..default()
    };
    for p in &cfg.tiers {
        work.switch(Mode::Off);
        assert!(!work.heating(pilot, 0., p));
        work.switch(work.mode.next());
        assert!(work.heating(Controls::default(), p.work_altitude_m, p));
        work.carry = cfg.pulse_s / 2.;
        work.switch(work.mode.next());
        assert_eq!(work.carry, 0.);
        assert!(!work.heating(Controls::default(), 0., p));
        assert!(work.heating(pilot, p.work_altitude_m, p));
        assert!(!work.heating(pilot, p.work_altitude_m + 1., p));
        let automatic = work.target(p, DVec3::Y, DVec3::X);
        work.aim(&cfg, pilot, cfg.pulse_s);
        let aimed = work.target(p, DVec3::Y, DVec3::X);
        if p.id == "ufo" {
            assert_eq!(aimed, DVec3::Y)
        } else {
            assert_ne!(aimed, automatic)
        }
        work.switch(work.mode.next());
        assert_eq!(work.mode, Mode::Off);
    }
}

#[test]
fn garage_never_skips_an_upgrade_or_refills_a_repeat_purchase() {
    let (cfg, mut money, _) = setup();
    let mut g = Garage::new(&cfg, false);
    let p = &cfg.tiers[0];
    assert!(g.buy(&cfg, &mut money, UFO).is_err());
    assert!(g.charge(&cfg, &mut money, 0, 1.).is_err());
    money.record_area(p.price / money.persistence_terms().1 + 100.);
    let start = money.balance();
    g.buy(&cfg, &mut money, 0).unwrap();
    g.battery[0] -= p.energy_kwh(1., true, true);
    let old = g.battery[0];
    g.buy(&cfg, &mut money, 0).unwrap();
    assert_eq!(old, g.battery[0]);
    assert_eq!(money.balance(), start - p.price);
    g.charge(&cfg, &mut money, 0, 1.).unwrap();
    assert!(g.battery[0] > old);
    assert!(
        (start - money.balance() - p.price - (g.battery[0] - old) * p.price_per_kwh).abs() < 1e-7
    );
}

#[test]
fn vehicle_pulse_on_a_shared_surface_survives_reload() {
    let (cfg, mut money, mut frost) = setup();
    let p = &cfg.tiers[UFO];
    let mut device = Work::default();
    device.switch(Mode::Auto);
    let mut peer = FrostSurface::new(RADIUS, cfg.face_resolution).unwrap();
    device
        .pulse(
            p,
            DVec3::X,
            DVec3::Y,
            cfg.pulse_s,
            &mut frost,
            &mut money,
            |_, d, _| {
                peer.merge_delta(d).unwrap();
                peer.merge_delta(d).unwrap();
            },
            |_| true,
        )
        .unwrap();
    let loaded = FrostSurface::from_snapshot(frost.snapshot()).unwrap();
    assert_eq!(loaded.snapshot(), peer.snapshot());
    assert!((money.area() - loaded.thawed_area_m2()).abs() < 1e-6);
    assert!(money.area() > 0. && money.area() <= p.area_m2_s() * cfg.pulse_s + 1e-7);
}
