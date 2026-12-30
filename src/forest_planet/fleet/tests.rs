//! Short regressions on real TOML, spherical raster and shop, without a renderer.
use super::*;
impl Work {
    fn fire_test(
        &mut self,
        p: &VehicleProfile,
        at: DVec3,
        heading: DVec3,
        dt: f64,
        frost: &mut FrostSurface,
        wallet: &mut ForestEconomy,
        mut on_receipt: impl FnMut(&FrostSurface, &ThawDelta, &thaw::BeforeTiles),
        mut dry_ground: impl FnMut(DVec3) -> bool,
    ) -> Result<(), String> {
        self.pulse(p, at, heading, dt, |front, q, r, limit| {
            if !dry_ground(q) {
                return Ok(None);
            }
            let Some((hit, d, before)) = ground_disc(frost, wallet, front, q, r, limit)? else {
                return Ok(None);
            };
            on_receipt(frost, &d, &before);
            Ok(Some(hit))
        })
    }
}
fn setup() -> (FleetProfiles, ForestEconomy, FrostSurface) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let profiles = FleetProfiles::load(&root).unwrap();
    let frost = FrostSurface::new(RADIUS, profiles.face_resolution).unwrap();
    (profiles, ForestEconomy::load(&root, false).unwrap(), frost)
}

#[test]
fn shared_heat_never_exceeds_one_budget_or_pays_a_clear_disc() {
    let (cfg, mut money, mut frost) = setup();
    let p = &cfg.tiers[2];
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
            .fire_test(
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
        .fire_test(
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
fn automatic_search_and_lock_leave_both_driver_views_identical_to_off() {
    let (cfg, _, _) = setup();
    let mut f = Fleet::new(cfg, DVec3::Y, DVec3::NEG_Z, true);
    let frame = LocalFrame::from_radial(f.dir * RADIUS, f.dir).unwrap();
    let ground = |at: DVec3| at * RADIUS;
    let seat = Transform::from_xyz(0.35, 2.1, -0.8)
        .with_rotation(Quat::from_rotation_y(0.52) * Quat::from_rotation_z(-0.2));
    for i in [2, HOVER] {
        f.index = Some(i);
        for (orbit, tilt) in [(0., 0.), (1.2, -0.23), (-1.1, 0.73)] {
            f.orbit = orbit;
            f.tilt = tilt;
            f.work.switch(Mode::Off);
            f.cockpit = false;
            let chase = f.chase_view(frame, ground);
            f.cockpit = true;
            let inside = f.seat_view(seat);
            f.work.switch(Mode::Auto);
            f.work.active = true;
            for goal in [None, Some(f.dir * (RADIUS + 12.) + DVec3::X * 28.)] {
                f.work.tracker.goal = goal;
                f.work.tracker.sweeping = goal.is_none();
                f.work.tracker.camera_clearance = Some(0.5);
                f.work.aim_body = goal;
                f.work.lateral = -2.91;
                f.work.pitch = 0.7;
                f.cockpit = false;
                assert!(!f.manual_roof());
                assert_eq!(f.chase_view(frame, ground), chase);
                f.cockpit = true;
                assert!(!f.manual_roof());
                assert_eq!(f.seat_view(seat), inside);
            }
            f.work.switch(Mode::Off);
            assert_eq!(f.seat_view(seat), inside);
            assert_eq!(f.chase_view(frame, ground), chase);
            f.work.switch(Mode::Manual);
            assert!(f.manual_roof());
        }
    }
}

#[test]
fn steering_keeps_locked_world_bearings_across_the_yaw_seam() {
    let up = DVec3::Y;
    let forward = DVec3::NEG_Z;
    let mut work = Work::default();
    for mode in [Mode::Manual, Mode::Auto] {
        work.switch(mode);
        work.lateral = 178_f64.to_radians();
        work.tracker.yaw = -179_f64.to_radians();
        let goal = target::bearing(up, forward, work.tracker.yaw);
        let head = target::bearing(up, forward, work.lateral);
        work.tracker.goal = Some(up * RADIUS + goal * 15.);
        let mut heading = forward;
        for degrees in [-7_f64, 15., 90., -170., 125.] {
            let turn = degrees.to_radians();
            heading = target::bearing(up, heading, turn);
            work.compensate_turn(turn);
            assert!(target::bearing(up, heading, work.lateral).distance(head) < 1e-10);
            if mode == Mode::Auto {
                assert!(target::bearing(up, heading, work.tracker.yaw).distance(goal) < 1e-10);
            }
        }
    }
    for mode in [Mode::Off, Mode::Auto] {
        work.switch(mode);
        work.tracker.sweeping = mode == Mode::Auto;
        let parked = (work.lateral, work.tracker.yaw);
        work.compensate_turn(0.4);
        assert_eq!((work.lateral, work.tracker.yaw), parked);
    }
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
        work.altitude_m = p.work_altitude_m;
        if !p.can_heat() {
            assert!(!work.heating(pilot, 0., p));
            work.switch(Mode::Manual);
            assert!(!work.heating(pilot, 0., p));
            continue;
        }
        assert!(work.heating(Controls::default(), p.work_altitude_m, p));
        work.carry = cfg.pulse_s / 2.;
        work.switch(work.mode.next());
        assert_eq!(work.carry, 0.);
        assert!(!work.heating(Controls::default(), 0., p));
        assert!(work.heating(pilot, p.work_altitude_m, p));
        assert!(!work.heating(pilot, p.work_altitude_m + 1., p));
        let automatic = work.target(p, DVec3::Y, DVec3::X);
        work.aim(&cfg, p, pilot, cfg.pulse_s);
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
fn transport_rejects_stale_device_commands_before_frost_or_payment() {
    let (mut cfg, mut money, mut frost) = setup();
    for index in [0, PLANE] {
        let before = (money.balance(), money.area(), frost.snapshot());
        let transport = &mut cfg.tiers[index];
        // Even a stale profile with a powered front and auxiliary head cannot heat.
        transport.heat_kw = 65.;
        transport.front_share = 0.24;
        transport.work_speed_m_s = 11.;
        transport.width_m = 4.;
        assert_eq!(transport.area_m2_s(), 0.);
        assert_eq!(transport.energy_kwh(3600., true, true), transport.drive_kw);
        assert_eq!(transport.energy_kwh(3600., false, true), 0.);
        let mut device = Work::default();
        for mode in [Mode::Auto, Mode::Manual, Mode::Off] {
            device.switch(mode);
            device.active = true;
            device.carry = cfg.pulse_s;
            device.contacts.push(Contact::default());
            let keys = Controls {
                manual: true,
                ..default()
            };
            assert!(!device.heating(keys, 0., transport));
            device
                .fire_test(
                    transport,
                    DVec3::Y,
                    DVec3::X,
                    cfg.pulse_s,
                    &mut frost,
                    &mut money,
                    |_, _, _| panic!("G-Klasse erzeugt Quittung"),
                    |_| panic!("G-Klasse sucht Schneekontakt"),
                )
                .unwrap();
            assert_eq!(device.mode, Mode::Off);
            assert!(device.contacts.is_empty() && !device.active && device.carry == 0.);
        }
        assert_eq!(before, (money.balance(), money.area(), frost.snapshot()));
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
fn active_fleet_purchases_and_work_remain_paid_and_bounded_without_energy() {
    let (mut cfg, mut wallet, mut frost) = setup();
    cfg.energy_free_players=Some(true);
    let mut garage=Garage::new(&cfg,false);
    let prices=cfg.tiers.iter().map(|p|p.price).sum::<f64>();
    assert!(garage.buy(&cfg,&mut wallet,UFO).is_err());
    wallet.record_area(prices/wallet.persistence_terms().1+100.);
    let start=wallet.balance();
    for i in 0..5{
        let p=&cfg.tiers[i];
        garage.buy(&cfg,&mut wallet,i).unwrap();
        let purchased=wallet.balance();
        garage.buy(&cfg,&mut wallet,i).unwrap();
        assert_eq!(wallet.balance(),purchased);
        assert!(garage.charge(&cfg,&mut wallet,i,3600.).is_err());
        assert_eq!(wallet.balance(),purchased);
        let invalid=authority::GarageSpend{tier:i,kind:authority::GarageSpendKind::Charge{delivered_kwh:1.,elapsed_s:3600.},cost:p.price_per_kwh};
        assert!(invalid.validate(&cfg,&garage,wallet.balance()).is_err());
        assert_eq!(garage.battery,[0.;5]);
    }
    assert!((start-wallet.balance()-prices).abs()<1e-6);
    assert_eq!(garage.charge_cost,0.);
    let proof=garage.validated_normal_ledger(&cfg,cfg.version,cfg.face_resolution).unwrap();
    assert_eq!(proof.purchase_spent(),prices);
    assert_eq!(proof.charge_spent(),0.);
    assert_eq!(Garage::new(&cfg,true).battery,[0.;5]);
    // The existing one real pulse and idempotent frost receipts, not an
    // energy-free substitute area algorithm or invented payout.
    for i in [2,HOVER,UFO]{
        let p=&cfg.tiers[i];
        let mut work=Work::default();work.switch(Mode::Auto);
        let before=wallet.area();
        work.fire_test(p,DVec3::Y,DVec3::X,cfg.pulse_s,&mut frost,&mut wallet,|_,_,_|{},|_|true).unwrap();
        let gained=wallet.area()-before;
        assert!(gained>=0.&&gained<=p.area_m2_s()*cfg.pulse_s+1e-8);
        assert_eq!(cfg.player_energy_kwh(i,FleetResearchFactors::default(),cfg.pulse_s,true,true),0.);
    }
    assert_eq!(garage.battery,[0.;5]);
}

#[test]
fn vehicle_pulse_on_a_shared_surface_survives_reload() {
    let (cfg, mut money, mut frost) = setup();
    let p = &cfg.tiers[UFO];
    let mut device = Work::default();
    device.switch(Mode::Auto);
    let mut peer = FrostSurface::new(RADIUS, cfg.face_resolution).unwrap();
    device
        .fire_test(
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

#[test]
fn roofs_follow_the_operator_over_the_seam_and_on_high_ridges() {
    let (cfg, _, _) = setup();
    for i in [2, HOVER] {
        let p = &cfg.tiers[i];
        let mut work = Work::default();
        work.switch(Mode::Manual);
        let root = Transform::from_xyz(8., 3., 5.)
            .with_rotation(Quat::from_rotation_y(0.9) * Quat::from_rotation_z(-0.15));
        let pivot = Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32);
        for yaw in [
            -181_f64, -180., -179., -90., 0., 90., 179., 180., 181., 540.,
        ] {
            for pitch in [0_f64, 25., 65.] {
                let ray = Quat::from_rotation_y(-yaw.to_radians() as f32)
                    * Quat::from_rotation_x(pitch.to_radians() as f32)
                    * Vec3::NEG_Z;
                let head = joints::Head::solve(p, &root, root.transform_point(pivot + ray * 22.));
                let out = Quat::from_rotation_y(head.yaw)
                    * Quat::from_rotation_x(head.pitch)
                    * Vec3::NEG_Z;
                assert!(out.dot(ray) > 0.99999, "{i} {yaw} {pitch} {head:?}");
            }
        }
        let turn = std::f64::consts::TAU / cfg.manual_slew_rad_s;
        for _ in 0..72 {
            work.aim(
                &cfg,
                p,
                Controls {
                    lateral: 1.,
                    reach: 1.,
                    ..default()
                },
                turn / 72.,
            );
        }
        assert!(work.lateral.abs() < 1e-10);
        assert_eq!(work.pitch, p.aux_rise_limit_deg.to_radians());
        work.aim(
            &cfg,
            p,
            Controls {
                lateral: -1.,
                ..default()
            },
            turn / 4.,
        );
        assert!((work.lateral + std::f64::consts::FRAC_PI_2).abs() < 1e-10);
        work.switch(Mode::Off);
        work.aim(&cfg, p, default(), turn);
        assert_eq!((work.lateral, work.pitch), (0., 0.));
    }
}

#[test]
fn single_front_contact_stays_on_vehicle_axis_when_roof_crosses_it() {
    for i in [2, HOVER] {
        let (cfg, mut money, mut frost) = setup();
        let p = &cfg.tiers[i];
        let mut work = Work::default();
        work.switch(Mode::Manual);
        let (pos, forward) = (DVec3::Y, DVec3::NEG_Z);
        let front = work.front_target(p, pos, forward);
        assert!(arc(pos, front) > -p.front_z_m);
        assert!(tangent(front, pos).dot(forward) > 1. - 1e-8);
        let ninety = std::f64::consts::FRAC_PI_2 / cfg.manual_slew_rad_s;
        for side in [-1., 1.] {
            work.aim(
                &cfg,
                p,
                Controls {
                    lateral: side,
                    reach: -1.,
                    ..default()
                },
                ninety,
            );
            assert_eq!(front, work.front_target(p, pos, forward));
            assert_ne!(front, work.front_target(p, pos, DVec3::X));
            if side < 0. {
                let roof = work.target(p, pos, forward);
                assert!(roof.x < 0.);
                work.fire_test(
                    p,
                    pos,
                    forward,
                    cfg.pulse_s,
                    &mut frost,
                    &mut money,
                    |_, _, _| {},
                    |_| true,
                )
                .unwrap();
                let mut fixed = work.contacts.iter().filter(|hit| hit.front);
                let hit = fixed.next().expect("ein bestätigter Frontkontakt");
                assert_eq!(hit.dir, front);
                assert!(fixed.next().is_none());
                assert!(hit.area <= p.area_m2_s() * cfg.pulse_s * p.front_share + 1e-7);
                assert!(
                    work.contacts
                        .iter()
                        .any(|hit| !hit.front && hit.dir == roof)
                );
                assert!(money.area() <= p.area_m2_s() * cfg.pulse_s + 1e-7);
            }
        }
        work.switch(Mode::Off);
        assert!(work.contacts.is_empty() && !work.active);
    }
}

#[test]
fn showcase_parks_the_unlocked_vehicle_beside_the_pilot_in_boarding_range() {
    let (cfg, _, _) = setup();
    let mut demo = Fleet::new(cfg.clone(), DVec3::Y, DVec3::NEG_Z, true);
    assert!(demo.driven);
    demo.showcase_on_foot();
    assert!(!demo.driven && !demo.menu);
    assert_eq!(demo.index, Some(0));
    assert!(demo.garage.owned.into_iter().all(|owned| owned));
    let distance = arc(demo.home, demo.dir);
    assert!(distance > cfg.tiers[0].front_width_m / 2.);
    assert!(distance <= cfg.entry_radius_m + movement_settings().max_substep_distance_m);
    assert!(demo.heading.dot(demo.dir).abs() < 1e-10);
    let mut career = Fleet::new(cfg, DVec3::Y, DVec3::NEG_Z, false);
    career.showcase_on_foot();
    assert_eq!(career.index, None);
    assert!(!career.driven);
}
