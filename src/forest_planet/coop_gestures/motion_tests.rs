use super::*;

fn pair(distance: f64, step: f64) -> [Body; 2] {
    [
        Body {
            foot: DVec3::Y * 2000.,
            heading: DVec3::NEG_Z,
        },
        Body {
            foot: DVec3::new(0., 2000. + step, -distance),
            heading: DVec3::Z,
        },
    ]
}

fn world_point(body: Body, local: Vec3) -> DVec3 {
    body.foot + body.axes().unwrap() * local.as_dvec3()
}

#[test]
fn leather_palms_meet_once_without_crossing_on_tilted_ground() {
    // Includes different local up directions and a rebase to the far hemisphere.
    let turn = DMat3::from_rotation_z(2.7) * DMat3::from_rotation_x(0.9);
    for (spacing, step) in [(0.75, 0.), (0.86, 0.15), (0.90, -0.13), (1., 0.)] {
        let bodies = pair(spacing, step).map(|p| Body {
            foot: turn * p.foot,
            heading: turn * p.heading,
        });
        let contact = plan(bodies).expect("reachable winter gloves");
        let mut last_gap = f64::INFINITY;
        for frame in 0..=200 {
            let t = frame as f32 / 200.;
            let hand = |i: usize| {
                let body = bodies[i];
                let pose = sample(body, i, Move::HighFive(contact), t).unwrap();
                assert!(pose.arms[1 - i].is_none());
                let h = pose.arms[i].unwrap();
                assert_eq!(h.fingers, Fingers::HighFive);
                let axes = body.axes().unwrap();
                let mirror = side(i);
                let world = |local| world_point(body, h.wrist + h.rotation * (mirror * local));
                let support = world(SUPPORT);
                if (CLAP_PHASE..=RELEASE).contains(&t) {
                    let outward = contact.normal * f64::from(mirror.x);
                    let fingers = axes * (h.rotation * Vec3::NEG_Z).as_dvec3();
                    let n = axes * (h.rotation * (NORMAL * mirror)).as_dvec3();
                    assert!(fingers.dot(contact.up) > 0.90);
                    assert!(n.dot(outward) > 0.99999);
                    // Fixed GLB landmarks, independent of the selected plane.
                    // A change to the padded back must not satisfy this test.
                    let back = world(Vec3::new(0.10865, 0.01487, 0.00244));
                    let leather = world(Vec3::new(-0.00170, -0.01329, 0.00586));
                    assert!((leather - back).dot(outward) > 0.09);
                    assert!(leather.distance(contact.point) < 0.0001);
                    assert_eq!(pose.blend, 1.);
                    assert!(support.distance(contact.point) < 0.000_002);
                }
                support
            };
            let gap = (hand(1) - hand(0)).dot(contact.normal);
            assert!(gap >= -0.000_002);
            if t <= CLAP_PHASE {
                assert!(gap <= last_gap + 1e-6);
            } else if t >= RELEASE {
                assert!(gap >= last_gap - 1e-6);
            }
            if !(0.35..=0.69).contains(&t) {
                assert!(gap > 0.025);
            }
            last_gap = gap;
        }
    }
}

#[test]
fn no_reach_behind_the_back_through_the_hood_or_with_a_bad_frame() {
    for (distance, step) in [(0., 0.), (0.45, 0.), (2., 0.), (0.84, 0.98)] {
        assert!(plan(pair(distance, step)).is_none());
    }
    let bodies = pair(0.85, 0.);
    for heading in [DVec3::Y, DVec3::X, DVec3::Z, DVec3::ZERO, DVec3::NAN] {
        assert!(
            plan([
                Body {
                    heading,
                    ..bodies[0]
                },
                bodies[1]
            ])
            .is_none()
        );
    }
    let c = plan(bodies).unwrap();
    let body = bodies[0];
    for contact in [
        Contact {
            point: DVec3::NAN,
            ..c
        },
        Contact {
            point: body.foot,
            ..c
        },
        Contact { normal: c.up, ..c },
        Contact {
            normal: DVec3::ZERO,
            ..c
        },
    ] {
        assert!(sample(body, 0, Move::HighFive(contact), CLAP_PHASE).is_none());
    }
    assert!(sample(body, 2, Move::Wave, 0.5).is_none());
    for phase in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        assert!(sample(body, 0, Move::Cheer, phase).is_none());
    }
    assert!(sample(body, 0, Move::Point(DVec3::NAN), 0.5).is_none());
    assert!(sample(body, 0, Move::Point(body.foot + DVec3::Z), 0.5).is_none());
    let near_hood = world_point(body, Vec3::new(0.1, 2., -0.05));
    assert!(sample(body, 0, Move::Point(near_hood), 0.5).is_none());
}

#[test]
fn wave_shows_leather_and_sweeps_both_ways() {
    let body = pair(0.9, 0.)[0];
    let mut crossings = 0;
    let mut last = 0.;
    let mut spread: f32 = 0.;
    for i in 0..=200 {
        let t = i as f32 / 200.;
        let pose = sample(body, 0, Move::Wave, t).unwrap();
        let hand = pose.arms[0].unwrap();
        assert!((hand.rotation * LEATHER.normalize()).dot(Vec3::NEG_Z) > 0.64);
        assert!((hand.rotation * INDEX.normalize()).y > 0.60);
        let x = hand.wrist.x - 0.315;
        spread = spread.max(x.abs());
        if x.abs() > 0.035 {
            if x * last < 0. {
                crossings += 1;
            }
            last = x;
        }
    }
    assert_eq!(crossings, 3);
    assert!(spread > 0.09);
}

#[test]
fn pointing_follows_the_original_index_not_the_grip_or_camera_axis() {
    for (actor, body) in pair(0.90, 0.08).into_iter().enumerate() {
        for local in [
            Vec3::new(-8., 1.6, -6.),
            Vec3::new(0.1, 0., -0.05),
            Vec3::new(0.4, 2., -10.),
            Vec3::new(1.2, 1.34, -0.5),
            Vec3::new(-0.1, 1.4, -0.7),
            Vec3::new(0., 3., -1.),
        ] {
            let target = world_point(body, local);
            let arm = usize::from(local.x < 0.);
            for frame in 0..=100 {
                let p = sample(body, actor, Move::Point(target), frame as f32 / 100.).unwrap();
                let h = p.arms[arm].unwrap();
                assert!(p.arms[1 - arm].is_none());
                assert_eq!(h.fingers, Fingers::Curl([0., 0.62]));
                let base = h.wrist + h.rotation * (INDEX_BASE * side(arm));
                let tip = h.wrist + h.rotation * (Vec3::new(-0.021, 0.049, -0.116) * side(arm));
                assert!((local - base).normalize().dot((tip - base).normalize()) > 0.998);
            }
        }
    }
}

#[test]
fn every_curve_returns_control_and_has_no_unreachable_or_snapping_middle_frame() {
    let bodies = pair(0.90, 0.10);
    for (actor, &body) in bodies.iter().enumerate() {
        for kind in [
            Move::Wave,
            Move::Point(world_point(body, Vec3::new(-1., 0., -2.))),
            Move::Cheer,
            Move::Village,
            Move::Discovery,
            Move::HighFive(plan(bodies).unwrap()),
        ] {
            let mut last = sample(body, actor, kind, 0.).unwrap();
            assert_eq!(last.blend, 0.);
            for frame in 1..=240 {
                let next = sample(body, actor, kind, frame as f32 / 240.).unwrap();
                assert!(next.head.is_normalized());
                assert!((0.0..=1.0).contains(&next.blend));
                for (i, arm) in next.arms.into_iter().enumerate() {
                    let Some(hand) = arm else { continue };
                    let prior = last.arms[i].unwrap();
                    assert!(prior.wrist.distance(hand.wrist) < 0.025);
                    assert!(prior.rotation.dot(hand.rotation).abs() > 0.995);
                    assert!((prior.forearm_roll - hand.forearm_roll).abs() < 0.03);
                    if let Fingers::Curl(curl) = hand.fingers {
                        assert!(curl.iter().all(|c| (0.0..=0.621).contains(c)));
                    }
                }
                last = next;
            }
            assert_eq!(last.blend, 0.);
        }
    }
}

#[test]
fn cheers_are_complementary_and_have_distinct_silhouettes() {
    for (i, body) in pair(0.88, 0.).into_iter().enumerate() {
        let hands = |kind, t| sample(body, i, kind, t).unwrap().arms.map(Option::unwrap);
        let cheering = hands(Move::Cheer, 0.22);
        assert!(cheering[i].wrist.y > cheering[1 - i].wrist.y + 0.08);
        let width = |t| {
            let [a, b] = hands(Move::Village, t);
            a.wrist.x - b.wrist.x
        };
        assert!(width(0.68) > width(0.32) + 0.7);
        let aha = hands(Move::Discovery, 0.54);
        assert!(aha[i].wrist.y > aha[1 - i].wrist.y + 0.20);
        assert_eq!(aha[i].fingers, Fingers::Curl([0., 0.62]));
    }
}

#[test]
fn every_admitted_camera_point_survives_the_second_nudge() {
    let body = pair(1., 0.)[0];
    for meters in [
        0.2, 0.5, 0.9, 1.3, 1.6, 2., 2.5, 3., 4., 5., 8., 12., 16., 20., 24.,
    ] {
        for deg in -77i32..=77 {
            let pitch = f64::from(deg).to_radians();
            let kind = Move::Point(
                body.foot + DVec3::new(0., 1.68 + meters * pitch.sin(), -meters * pitch.cos()),
            );
            let valid = sample(body, 0, kind, 0.5).is_some();
            if meters >= 1.3 && deg <= 30 {
                assert!(valid, "normal target {meters} m at {deg} degrees");
            }
            if valid {
                for t in [0., 0.1, 0.34, 0.52, 0.63, 0.75, 0.94, 1.] {
                    assert!(
                        sample(body, 0, kind, t).is_some(),
                        "{meters} m, {deg} degrees at {t}"
                    );
                }
            }
        }
    }
}
