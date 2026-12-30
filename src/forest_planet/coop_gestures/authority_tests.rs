use super::*;
use crate::{
    replica::WorldIdentity,
    transport::{self, GuestActionRequest, HostActionReply},
};
use std::path::Path;

struct Sight {
    blocked: bool,
    hit: Option<Hit>,
    picks: usize,
}
impl Scene for Sight {
    fn target(&mut self, _: Actor) -> Option<Hit> {
        self.picks += 1;
        self.hit
    }
    fn clear(&mut self, _: DVec3, _: DVec3) -> bool {
        !self.blocked
    }
}
fn binding(session: u64) -> SessionBinding {
    SessionBinding::new(
        WorldIdentity {
            epoch: 5,
            profile: 77,
        },
        2,
        session,
    )
    .unwrap()
}
fn rules() -> Rules {
    Rules::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap()
}
fn frame() -> Frame {
    let stand = |foot: DVec3, dir: DVec3| {
        Some(Standing {
            body: Body {
                foot,
                heading: dir.reject_from_normalized(foot.normalize()).normalize(),
            },
            free_hands: true,
        })
    };
    Frame {
        tick: 100,
        min_visible_m: 0.75,
        people: [
            stand(DVec3::Y * 2000., DVec3::NEG_Z),
            stand(DVec3::new(0., 2000.09, -0.87), DVec3::Z),
        ],
    }
}
struct Round {
    auth: Authority,
    sight: Sight,
    frame: Frame,
    seq: [u64; 2],
}
impl Round {
    fn new() -> Self {
        let mut s = Self {
            auth: Authority::new(binding(4), rules()),
            sight: Sight {
                blocked: false,
                hit: Some(Hit {
                    point: DVec3::new(0., 2000., -3.),
                    snow: true,
                    ground: true,
                }),
                picks: 0,
            },
            frame: frame(),
            seq: [0; 2],
        };
        s.step(0);
        s.send(Actor::Guest, Action::Ready);
        s
    }
    fn step(&mut self, delta: u64) {
        self.frame.tick += delta;
        self.auth.advance(self.frame);
        self.auth.read().validate().unwrap();
    }
    fn stand_back(&mut self) {
        let body = &mut self.frame.people[1].as_mut().unwrap().body;
        body.foot.z = -2.;
        // A real move also transports the heading into the new tangent plane.
        body.heading = DVec3::Z
            .reject_from_normalized(body.foot.normalize())
            .normalize();
    }
    fn send(&mut self, a: Actor, action: Action) -> Command {
        self.seq[a.index()] += 1;
        let command = Command {
            sequence: self.seq[a.index()],
            action,
        };
        self.auth
            .command(binding(4), a, command, self.frame, &mut self.sight);
        self.auth.read().validate().unwrap();
        command
    }
    fn offer(&mut self, kind: Kind) -> u64 {
        self.send(Actor::Host, Action::Send(kind));
        let p = self.auth.read().pair.unwrap();
        assert!(!p.playing && p.touch.is_none());
        p.span.id
    }
}

#[test]
fn high_five_requires_matching_partner_token_then_expires_without_more_traffic() {
    let mut r = Round::new();
    let id = r.offer(Kind::HighFive);
    let pending = r.auth.read();
    r.send(Actor::Host, Action::Accept(id));
    r.send(Actor::Guest, Action::Accept(id + 1));
    r.step(2);
    assert_eq!(r.auth.read(), pending);
    let c = r.send(Actor::Guest, Action::Accept(id));
    let now = r.auth.read();
    let p = now.pair.unwrap();
    assert!(p.playing && p.touch.is_some());
    assert_eq!(p.span.start, r.frame.tick);
    for a in Actor::BOTH {
        assert_eq!(now.involved(a), Some(p.span));
    }
    let bytes = transport::encode_action_reply(binding(4), HostActionReply::Gesture(now)).unwrap();
    assert!(bytes.len() <= transport::MAX_ACTION_HOST_WIRE_BYTES);
    assert_eq!(
        transport::decode_action_reply(binding(4), &bytes).unwrap(),
        HostActionReply::Gesture(now)
    );
    assert!(transport::decode_action_reply(binding(5), &bytes).is_err());
    r.auth
        .command(binding(4), Actor::Guest, c, r.frame, &mut r.sight);
    r.step(1);
    assert_eq!(r.auth.read(), now);
    r.step(p.span.end - r.frame.tick);
    assert!(r.auth.read().pair.is_none());
    r.send(Actor::Guest, Action::Accept(id));
    assert!(r.auth.read().pair.is_none());
}

#[test]
fn rejection_expiry_and_simultaneous_withdrawal_are_final() {
    for cancel in [
        Action::Decline(1),
        Action::Cancel(1),
        Action::Interrupt,
        Action::Ready,
    ] {
        let mut r = Round::new();
        r.stand_back();
        let id = r.offer(Kind::Cheer);
        match cancel {
            Action::Decline(_) => {
                r.send(Actor::Guest, Action::Decline(id));
            }
            Action::Cancel(_) => {
                r.send(Actor::Guest, Action::Accept(id));
                r.send(Actor::Host, Action::Cancel(id));
            }
            Action::Interrupt => {
                r.send(Actor::Guest, Action::Interrupt);
            }
            _ => r.step(ticks(r.auth.rules.waldgesten.einladung_s)),
        }
        assert!(r.auth.read().pair.is_none());
        assert!(r.auth.read().note.is_some());
        r.send(Actor::Guest, Action::Accept(id));
        assert!(r.auth.read().pair.is_none());
    }
}

#[test]
fn movement_teleport_seat_airborne_tool_or_a_closed_door_releases_both() {
    for actor in Actor::BOTH {
        for playing in [false, true] {
            for mode in 0..5 {
                let mut r = Round::new();
                let id = r.offer(Kind::HighFive);
                if playing {
                    r.send(Actor::Guest, Action::Accept(id));
                }
                let p = &mut r.frame.people[actor.index()];
                match mode {
                    0 => p.as_mut().unwrap().body.foot.x += 0.1,
                    1 => p.as_mut().unwrap().body.foot.z += 10.,
                    2 => *p = None,
                    3 => p.as_mut().unwrap().free_hands = false,
                    _ => p.as_mut().unwrap().body.heading = DVec3::X,
                }
                r.step(1);
                assert!(r.auth.read().pair.is_none());
                assert_eq!(r.auth.read().solos, [None; 2]);
            }
        }
    }
    let mut r = Round::new();
    let id = r.offer(Kind::HighFive);
    r.sight.blocked = true;
    r.send(Actor::Guest, Action::Accept(id));
    assert!(r.auth.read().pair.is_none());
    assert_eq!(r.auth.read().note.unwrap().reason, Reason::Blocked);
}

#[test]
fn turning_either_raised_shoulder_into_the_gap_requires_realignment() {
    let mut r = Round::new();
    let original = r.frame.people;
    let range = r.auth.rules.bewegung.interaktion_m;
    for (actor, angle) in [(0, 0.52), (1, -0.52)] {
        let body = &mut r.frame.people[actor].as_mut().unwrap().body;
        body.heading =
            bevy::math::DQuat::from_axis_angle(body.foot.normalize(), angle) * body.heading;
        assert_eq!(
            r.frame.pairing(Kind::HighFive, range).unwrap_err(),
            Reason::FaceEachOther
        );
        r.frame.people = original;
    }
    assert!(r.frame.pairing(Kind::HighFive, range).is_ok());
}

#[test]
fn mirrored_high_five_checks_the_guests_left_shoulder_even_for_a_guest_offer() {
    struct Door;
    impl Scene for Door {
        fn target(&mut self, _: Actor) -> Option<Hit> {
            None
        }
        fn clear(&mut self, from: DVec3, _: DVec3) -> bool {
            // Only the guest's raised side, clear of the line between heads.
            !(from.z < -0.8 && from.x > 0.25)
        }
    }
    let mut r = Round::new();
    r.send(Actor::Guest, Action::Send(Kind::HighFive));
    let id = r.auth.read().pair.unwrap().span.id;
    r.send(Actor::Host, Action::Accept(id));
    assert!(r.auth.read().pair.unwrap().playing);
    r.auth.recheck_path(r.frame, &mut Door);
    assert!(r.auth.read().pair.is_none());
    assert_eq!(r.auth.read().note.unwrap().reason, Reason::Blocked);
}

#[test]
fn a_new_blocker_during_the_duet_ends_it_once_without_moving_the_contact() {
    for kind in [Kind::HighFive, Kind::Cheer, Kind::Village, Kind::Discovery] {
        let mut r = Round::new();
        if kind != Kind::HighFive {
            r.stand_back();
            r.auth.occasion(kind);
        }
        let id = r.offer(kind);
        r.send(Actor::Guest, Action::Accept(id));
        let plan = r.auth.read();
        assert!(plan.pair.is_some_and(|p| p.playing));
        r.step(1);
        r.auth.recheck_path(r.frame, &mut r.sight);
        assert_eq!(r.auth.read(), plan);
        r.sight.blocked = true;
        r.auth.recheck_path(r.frame, &mut r.sight);
        let ended = r.auth.read();
        assert!(ended.pair.is_none());
        assert_eq!(ended.note.unwrap().reason, Reason::Blocked);
        r.sight.blocked = false;
        r.auth.recheck_path(r.frame, &mut r.sight);
        r.send(Actor::Guest, Action::Accept(id));
        assert_eq!(r.auth.read(), ended);
    }
}

#[test]
fn no_rejoin_replay_even_when_the_new_offer_has_the_same_local_token() {
    let mut old = Round::new();
    let id = old.offer(Kind::HighFive);
    let late = old.send(Actor::Guest, Action::Accept(id));
    let mut new = Authority::new(binding(5), rules());
    assert_eq!(new.read(), Snapshot::welcome());
    new.advance(old.frame);
    new.command(
        binding(5),
        Actor::Guest,
        Command {
            sequence: 1,
            action: Action::Ready,
        },
        old.frame,
        &mut old.sight,
    );
    new.command(
        binding(5),
        Actor::Host,
        Command {
            sequence: 1,
            action: Action::Send(Kind::HighFive),
        },
        old.frame,
        &mut old.sight,
    );
    let before = new.read();
    assert_eq!(before.pair.unwrap().span.id, id);
    new.command(binding(4), Actor::Guest, late, old.frame, &mut old.sight);
    assert_eq!(new.read(), before);
    new.command(binding(5), Actor::Guest, late, old.frame, &mut old.sight);
    assert!(new.read().pair.unwrap().playing);
}

#[test]
fn ping_uses_real_contact_once_is_replaceable_and_only_partner_can_acknowledge() {
    let mut r = Round::new();
    let c = r.send(Actor::Host, Action::Send(Kind::Find));
    let marker = r.auth.read().markers[0].unwrap();
    assert_eq!(marker.point, r.sight.hit.unwrap().point);
    assert_eq!(r.auth.read().solos[0].unwrap().point, Some(marker.point));
    r.auth
        .command(binding(4), Actor::Host, c, r.frame, &mut r.sight);
    r.send(Actor::Host, Action::Ack(marker.span.id));
    assert_eq!(r.auth.read().markers[0], Some(marker));
    assert_eq!(r.sight.picks, 1);
    r.send(Actor::Guest, Action::Ack(marker.span.id));
    assert_eq!(r.auth.read().moment.unwrap().kind, Kind::Discovery);
    let ack = r.auth.read();
    assert!(ack.markers[0].unwrap().acknowledged);
    r.send(Actor::Guest, Action::Ack(marker.span.id));
    assert_eq!(r.auth.read(), ack);
    r.step(ticks(r.auth.rules.waldgesten.pause_s));
    r.send(Actor::Host, Action::Send(Kind::Meet));
    let next = r.auth.read().markers[0].unwrap();
    assert_ne!(next.span.id, marker.span.id);
    assert_eq!(next.point, r.frame.people[0].unwrap().body.foot);
    r.send(Actor::Guest, Action::Ack(marker.span.id));
    assert_eq!(r.auth.read().markers[0], Some(next));
    r.step(ticks(r.auth.rules.waldgesten.markierung_s));
    assert_eq!(r.auth.read().markers, [None; 2]);
}

#[test]
fn invalid_targets_and_spam_never_relabel_an_old_mark_or_invent_a_hit() {
    let mut r = Round::new();
    r.frame.people[0].as_mut().unwrap().free_hands = false;
    r.send(Actor::Host, Action::Send(Kind::Help));
    let mark = r.auth.read().markers[0].unwrap();
    assert!(r.auth.read().solos[0].is_none());
    for _ in 0..20 {
        r.send(Actor::Host, Action::Send(Kind::Find));
    }
    assert_eq!(r.sight.picks, 1);
    for hit in [
        None,
        Some(Hit {
            point: DVec3::NAN,
            snow: true,
            ground: true,
        }),
        Some(Hit {
            point: mark.point,
            snow: false,
            ground: false,
        }),
    ] {
        r.sight.hit = hit;
        r.step(ticks(r.auth.rules.waldgesten.pause_s));
        r.send(Actor::Host, Action::Send(Kind::Help));
        assert_eq!(r.auth.read().markers[0], Some(mark));
        assert_eq!(r.auth.read().note.unwrap().reason, Reason::NoTarget);
    }
}

#[test]
fn real_occasions_only_suggest_a_scene_and_never_consent_on_behalf_of_either_actor() {
    let mut r = Round::new();
    r.stand_back();
    r.send(Actor::Guest, Action::Send(Kind::Village));
    assert!(r.auth.read().pair.is_none());
    r.auth.occasion(Kind::Village);
    r.step(1);
    assert_eq!(r.auth.read().moment.unwrap().kind, Kind::Village);
    assert!(r.auth.read().pair.is_none());
    let id = r.offer(Kind::Village);
    r.send(Actor::Guest, Action::Accept(id));
    assert!(r.auth.read().pair.unwrap().playing);
    r.step(ticks(r.auth.rules.waldgesten.jubel_s));
    r.send(Actor::Guest, Action::Send(Kind::Wave));
    assert!(r.auth.read().solos[1].is_some());
    assert!(r.auth.read().solos[0].is_none());
    r.frame.people[1] = None;
    r.step(1);
    assert_eq!(r.auth.read().solos, [None; 2]);
}

#[test]
fn bounded_v8_packets_cannot_authorize_heat_or_switch_binding() {
    let cmd = Command {
        sequence: u64::MAX,
        action: Action::Accept(u64::MAX),
    };
    let bytes =
        transport::encode_action_request(binding(7), GuestActionRequest::Gesture(cmd)).unwrap();
    assert!(bytes.len() <= transport::MAX_ACTION_GUEST_WIRE_BYTES);
    assert!(transport::decode_action_request(binding(8), &bytes).is_err());
    assert!(transport::decode_action_reply(binding(7), &bytes).is_err());
    assert!(
        transport::encode_action_request(
            binding(7),
            GuestActionRequest::Gesture(Command {
                sequence: 1,
                action: Action::Accept(0)
            })
        )
        .is_err()
    );
    let proof = transport::decode_action_request(binding(7), &bytes).unwrap();
    assert!(
        proof
            .authorize(transport::HostHeatGrant {
                center: DVec3::Y,
                radius_m: 1.,
                budget_m2: 1.
            })
            .is_err()
    );
    let span = Window {
        id: u64::MAX,
        start: u64::MAX - 100,
        end: u64::MAX,
    };
    let mark = Marker {
        span,
        kind: Kind::Help,
        point: DVec3::Y * 2000.,
        acknowledged: true,
    };
    let state = Snapshot {
        revision: u64::MAX,
        tick: span.start,
        ready: true,
        markers: [Some(mark); 2],
        solos: [Some(Solo {
            span,
            point: Some(mark.point),
        }); 2],
        note: Some(Note {
            span,
            to: Some(Actor::Guest),
            reason: Reason::Busy,
        }),
        moment: Some(Moment {
            span,
            kind: Kind::Discovery,
        }),
        pair: None,
    };
    let large =
        transport::encode_action_reply(binding(7), HostActionReply::Gesture(state)).unwrap();
    assert!(large.len() <= transport::MAX_ACTION_HOST_WIRE_BYTES);
    let mut bad = state;
    bad.markers[1].as_mut().unwrap().point = DVec3::NAN;
    assert!(transport::encode_action_reply(binding(7), HostActionReply::Gesture(bad)).is_err());
}

#[test]
fn settings_name_bad_fields_instead_of_falling_back() {
    let mut s = rules().waldgesten;
    s.einladung_s = f64::INFINITY;
    assert!(s.validate().unwrap_err().contains("waldgesten.einladung_s"));
    s = rules().waldgesten;
    s.zielweite_m = 61.;
    assert!(s.validate().unwrap_err().contains("waldgesten.zielweite_m"));
}

#[test]
fn acknowledged_help_guides_until_real_ground_clears_and_suggests_only_once() {
    let mut r = Round::new();
    r.send(Actor::Host, Action::Send(Kind::Help));
    let m = r.auth.read().markers[0].unwrap();
    r.send(Actor::Guest, Action::Ack(m.span.id));
    r.step(ticks(r.auth.rules.waldgesten.hinweis_s));
    assert_eq!(r.auth.read().markers[0].unwrap().span, m.span);
    r.auth.ground_progress(|_| None);
    r.auth.ground_progress(|_| Some(1));
    assert!(r.auth.read().moment.is_none());
    r.auth.ground_progress(|dir| {
        assert!(dir.distance(m.point.normalize()) < 1e-10);
        Some(0)
    });
    let cleared = r.auth.read();
    cleared.validate().unwrap();
    assert!(cleared.markers[0].is_none());
    assert_eq!(cleared.moment.unwrap().kind, Kind::Cheer);
    assert!(cleared.pair.is_none());
    r.auth
        .ground_progress(|_| panic!("cleared target revisited"));
    assert_eq!(r.auth.read(), cleared);

    let mut object = Round::new();
    object.sight.hit.as_mut().unwrap().ground = false;
    object.send(Actor::Host, Action::Send(Kind::Help));
    object
        .auth
        .ground_progress(|_| panic!("cannot use the ground behind a house"));
    assert!(object.auth.read().moment.is_none());
}

#[test]
fn tight_space_is_reserved_for_the_planned_contact_only() {
    let mut r = Round::new();
    let range = r.auth.rules.bewegung.interaktion_m;
    assert!(r.frame.pairing(Kind::HighFive, range).unwrap().1.is_some());
    for kind in [Kind::Cheer, Kind::Village, Kind::Discovery] {
        assert_eq!(r.frame.pairing(kind, range).unwrap_err(), Reason::StepBack);
    }
    r.send(Actor::Host, Action::Send(Kind::Cheer));
    assert_eq!(r.auth.read().note.unwrap().reason, Reason::StepBack);
    assert!(r.auth.read().pair.is_none());
    r.stand_back();
    assert_eq!(
        r.frame.pairing(Kind::HighFive, range).unwrap_err(),
        Reason::TooFar
    );
    assert!(r.frame.pairing(Kind::Cheer, range).unwrap().1.is_none());
    let b = &mut r.frame.people[1].as_mut().unwrap().body;
    b.heading = -b.heading;
    assert_eq!(
        r.frame.pairing(Kind::HighFive, range).unwrap_err(),
        Reason::FaceEachOther
    );
}
