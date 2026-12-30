// CPU regression sources for the *same* four-corner solver run by Fleet::step.
// A height here is a physical radius sampled beneath one original wheel.
// These tests do not stand in for the native collision, wheel or co-op playtest.
use super::*;

fn original_profiles() -> crate::fleet_profiles::FleetProfiles {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    crate::fleet_profiles::FleetProfiles::load(&root).expect("original Waldflotte profile")
}

#[test]
fn road_flat_is_neutral_even_if_both_air_axes_are_held() {
    let profiles = original_profiles();
    for tier in [0, 2] {
        let c = profiles.road_suspension(tier).unwrap();
        let a = road_axles(tier).unwrap();
        let ground = [2_000.; 4];
        let mut s = RoadMotion::start(ground, &a, DVec3::NEG_Z);
        for _ in 0..180 {
            let (n, gap, yaw) = s.advance(c, &a, ground, 1., -1., 1. / 120.);
            assert_eq!(n.contact, 0b1111);
            assert_eq!(gap, 0.);
            assert_eq!(yaw, 0.);
            assert!((n.radius - 2_000.).abs() < 1e-8 && n.vertical.abs() < 1e-8);
            assert!(n.pitch.abs() < 1e-8 && n.roll.abs() < 1e-8);
            s = n;
        }
    }
    for tier in [1, 3, 4] {
        assert!(profiles.road_suspension(tier).is_none());
        assert!(road_axles(tier).is_none());
    }
}

#[test]
fn road_leaving_a_ledge_allows_attitude_but_not_vertical_thrust() {
    let profiles = original_profiles();
    for tier in [0, 2] {
        let c = profiles.road_suspension(tier).unwrap();
        let a = road_axles(tier).unwrap();
        let h = DVec3::NEG_Z;
        let dt = 1. / 120.;
        let floor = [1_999.; 4];
        let initial = RoadMotion::start([2_000.; 4], &a, h);
        let (off, clearance, _) = initial.advance(c, &a, floor, 0., 0., dt);
        assert!(clearance > 0. && off.contact == 0 && off.vertical < 0.);
        let mut up = off;
        let mut down = off;
        let mut neutral = off;
        for _ in 0..8 {
            let (u, _, right) = up.advance(c, &a, floor, 1., 1., dt);
            let (d, _, left) = down.advance(c, &a, floor, -1., -1., dt);
            let (n, _, straight) = neutral.advance(c, &a, floor, 0., 0., dt);
            assert_eq!((u.contact, d.contact, n.contact), (0, 0, 0));
            assert!(right > 0. && left < 0. && straight == 0.);
            assert!(u.pitch > n.pitch && d.pitch < n.pitch);
            assert!(u.pitch.abs() <= c.pitch_limit_rad && u.yaw_rate.abs() <= c.air_rate_limit_rad_s);
            assert!((u.vertical - n.vertical).abs() < 1e-10 && (d.radius - n.radius).abs() < 1e-10);
            (up, down, neutral) = (u, d, n);
        }
        let local_up = DVec3::new(1., 1., 0.).normalize(); // a cube-face edge, not world +Y
        let b = up.pose(local_up, h);
        assert!(b.forward.dot(local_up) > 0. && b.up.dot(local_up) > 0.);
        assert!(b.right.is_normalized() && b.forward.is_normalized() && b.up.is_normalized());
        assert!(b.forward.dot(b.up).abs() < 1e-10 && b.up.dot(b.right).abs() < 1e-10);
        let mut compressed = false;
        for _ in 0..600 {
            neutral = neutral.advance(c, &a, floor, 0., 0., dt).0;
            for (j, &(x, z)) in a.iter().enumerate() {
                let wheel = neutral.wheel[j];
                assert!(wheel.is_finite() && wheel <= c.travel_m + 1e-8 && wheel >= -c.travel_m - 1e-8);
                let up_projection = neutral.pitch.cos() * neutral.roll.cos();
                assert!(neutral.tyre_height(x, z) + wheel * up_projection >= floor[j] - 1e-7);
                compressed |= wheel > 1e-4;
            }
        }
        assert!(compressed, "landing must load the actual wheel springs");
        assert_eq!(neutral.contact, 0b1111);
        assert!((neutral.radius - floor[0]).abs() < 1e-4 && neutral.vertical.abs() < 1e-4);
    }
}

#[test]
fn road_single_wheel_bump_is_not_a_rigid_four_wheel_offset() {
    let profiles = original_profiles();
    for tier in [0, 2] {
        let c = profiles.road_suspension(tier).unwrap();
        let a = road_axles(tier).unwrap();
        let mut ground = [2_000.; 4];
        let s = RoadMotion::start(ground, &a, DVec3::NEG_Z);
        ground[0] += 0.05 * c.travel_m;
        let (n, _, _) = s.advance(c, &a, ground, 0., 0., 1. / 120.);
        assert!(n.wheel[0] > n.wheel[3] && n.pitch_rate > 0. && n.roll_rate < 0.);
    }
}

#[test]
fn road_a_smooth_convex_crest_unloads_all_four_wheels_then_lands() {
    // One continuous analytic road. The front and rear sample different points
    // of the very same hill. No step in height or initial injected launch speed.
    let profiles = original_profiles();
    let height = |x: f64| 2_000. + 4. * (-(x / 7.).powi(2)).exp();
    for tier in [0, 2] {
        let c = profiles.road_suspension(tier).unwrap();
        let speed = profiles.tiers[tier].travel_speed_m_s;
        let a = road_axles(tier).unwrap();
        let mut x = -26.;
        let sample = |x: f64| a.map(|(_, z)| height(x + z));
        let mut s = RoadMotion::start(sample(x), &a, DVec3::NEG_Z);
        let mut unsupported = false;
        let mut landed = false;
        let mut peak_gap: f64 = 0.;
        let dt = 1. / 120.;
        while x < 55. {
            x += speed * dt;
            let (n, gap, _) = s.advance(c, &a, sample(x), 0., 0., dt);
            peak_gap = peak_gap.max(gap);
            if n.contact == 0 { unsupported = true; }
            if unsupported && n.contact != 0 { landed = true; }
            s = n;
        }
        assert!(unsupported && landed && peak_gap > 0.02, "no real crest takeoff/landing for tier {tier}");
        assert_eq!(s.contact, 0b1111);
        assert!((s.radius - 2_000.).abs() < 0.01 && s.vertical.abs() < 0.05);
    }
}
