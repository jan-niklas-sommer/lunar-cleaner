use super::*;
use crate::transport::gesture_wire::{
    Action, Actor, Command as GestureCommand, Kind, Reason, Snapshot,
};
#[path = "authority.rs"]
mod authority;
use authority::{Authority, Frame, Hit, Scene, Standing, motion::Body, settings::Rules};

const READY: GestureCommand = GestureCommand {
    sequence: 1,
    action: Action::Ready,
};

fn configured_wallet() -> ForestEconomy {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut money = ForestEconomy::load_for_extended(&assets, true).unwrap();
    money.enable_compact_paid_area().unwrap();
    money
}

fn v10_socket(money: &mut ForestEconomy) -> (PreviewCoopHost, PreviewCoopGuest) {
    let mut host = PreviewCoopHost::bind_compact_extended_scoped(
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
        world(),
        FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap(),
        money,
        TransportScope::LocalOnly,
        true,
    )
    .unwrap();
    host.install_guest_configured_equipment(world()).unwrap();
    let ticket = host.join_ticket();
    let mut guest = PreviewCoopGuest::connect_compact(ticket, 2000., FINE_FACE_RESOLUTION).unwrap();
    guest.install_guest_configured_equipment(world()).unwrap();
    negotiate_v10(&mut host, &mut guest, money);
    (host, guest)
}

fn negotiate_v10(
    host: &mut PreviewCoopHost,
    guest: &mut PreviewCoopGuest,
    money: &mut ForestEconomy,
) {
    pump(host, guest, money, |_, g, _, _| g.binding().is_some());
    // No unsolicited new request to an old Host.
    assert!(!guest.send_gesture_command(guest.binding().unwrap(), READY));
    // Let the real V10 catalogue and the gesture greeting share the reply
    // queue. No shop permission or V8 activation subscription is supplied.
    guest.request_equipment_snapshot().unwrap();
    pump(host, guest, money, |h, _, _, _| h.equipment.is_some());
    host.commit_guest_equipment_frame(money, None).unwrap();
}

#[test]
fn v8_gestures_on_v10_socket_preserve_ledger_and_clear_on_rejoin() {
    let mut money = configured_wallet();
    let before = (
        money.persistence_terms(),
        money.balance(),
        money.compact_paid_area_bits(),
    );
    let (mut host, mut guest) = v10_socket(&mut money);
    let ticket = host.join_ticket();
    let first = guest.binding().unwrap();
    let first_grant = host.gesture_generation(first).unwrap();
    let welcome = Snapshot::welcome();
    assert!(host.publish_gestures(first, welcome));
    pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
        g.gesture_snapshot.is_some() && g.equipment_snapshot().is_some()
    });
    let equipped = guest.equipment_snapshot().unwrap().equipped;
    assert_eq!(host.guest_equipment(first), Some(equipped));
    assert_eq!(guest.take_gesture_snapshot(first), Some(welcome));
    let commands = [
        READY,
        GestureCommand {
            sequence: 2,
            action: Action::Send(Kind::Wave),
        },
        GestureCommand {
            sequence: 3,
            action: Action::Interrupt,
        },
    ];
    for command in commands {
        assert!(guest.send_gesture_command(first, command));
    }
    pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
        h.gesture_commands.len() == commands.len()
    });
    for command in commands {
        assert_eq!(host.take_gesture_command(first), Some(command));
    }
    assert_eq!(host.take_gesture_command(first), None);
    let latest = Snapshot {
        revision: 3,
        tick: 2,
        ready: true,
        ..welcome
    };
    let old = Snapshot {
        revision: 2,
        tick: 1,
        ..latest
    };
    assert!(host.publish_gestures(first, old));
    assert!(host.publish_gestures(first, latest));
    pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
        g.gesture_snapshot == Some(latest)
    });
    assert_eq!(guest.take_gesture_snapshot(first), Some(latest));
    let old_bytes = transport::encode_action_reply(first, HostActionReply::Gesture(old)).unwrap();
    assert!(guest.incoming(&old_bytes).unwrap().is_none());
    assert_eq!(guest.take_gesture_snapshot(first), None);
    assert!(guest.send_gesture_command(
        first,
        GestureCommand {
            sequence: 4,
            action: Action::Interrupt
        }
    ));
    guest.request_resume().unwrap();
    assert!(!guest.send_gesture_command(first, READY));
    pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
        !g.recovering()
    });
    assert_eq!(host.active_binding(), Some(first));
    assert_ne!(host.gesture_generation(first).unwrap(), first_grant);
    assert_eq!(host.take_gesture_command(first), None);
    assert_eq!(guest.take_gesture_snapshot(first), None);
    assert!(!host.action_requested && !guest.action_ready());
    assert_eq!(host.guest_equipment(first), Some(equipped));
    assert!(guest.configured_equipment_opted() && host.guest_configured_equipment_supported());

    // Queue an intent and lose the connection before the native Host consumes it.
    assert!(guest.send_gesture_command(
        first,
        GestureCommand {
            sequence: 5,
            action: Action::Send(Kind::HighFive)
        }
    ));
    pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
        !h.gesture_commands.is_empty()
    });
    guest.disconnect();
    assert!(!guest.send_gesture_command(first, READY));
    pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
        h.active_binding().is_none()
    });
    assert_eq!(host.take_gesture_command(first), None);
    guest.reconnect(ticket).unwrap();
    pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
        g.binding().is_some()
    });
    let current = guest.binding().unwrap();
    assert_eq!((current.peer, current.world), (first.peer, first.world));
    assert!(current.session > first.session);
    assert!(!host.publish_gestures(first, welcome));
    assert!(!guest.send_gesture_command(first, READY));
    assert!(!guest.send_gesture_command(current, READY));
    assert_eq!(host.take_gesture_command(current), None);
    assert!(guest.incoming(&old_bytes).unwrap().is_none());
    assert_eq!(guest.take_gesture_snapshot(current), None);
    assert!(host.publish_gestures(current, welcome));
    pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
        g.gesture_snapshot.is_some()
    });
    assert_eq!(guest.take_gesture_snapshot(first), None);
    assert_eq!(guest.take_gesture_snapshot(current), Some(welcome));
    assert!(guest.send_gesture_command(current, READY));
    pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
        !h.gesture_commands.is_empty()
    });
    assert_eq!(host.take_gesture_command(first), None);
    assert_eq!(host.take_gesture_command(current), Some(READY));
    assert_eq!(
        (host.sequence(), guest.sequence(), guest.next_sequence),
        (0, Some(0), 1)
    );
    assert_eq!((host.area_m2(), guest.area_m2()), (0., Some(0.)));
    assert_eq!(
        (
            money.persistence_terms(),
            money.balance(),
            money.compact_paid_area_bits()
        ),
        before
    );
}

struct Clearing;
impl Scene for Clearing {
    fn target(&mut self, _: Actor) -> Option<Hit> {
        None
    }
    fn clear(&mut self, _: DVec3, _: DVec3) -> bool {
        true
    }
}

struct LanRound {
    host: PreviewCoopHost,
    guest: PreviewCoopGuest,
    money: ForestEconomy,
    owner: Authority,
    frame: Frame,
}

impl LanRound {
    fn send_guest(&mut self, command: GestureCommand) {
        assert!(
            self.guest
                .send_gesture_command(self.guest.binding().unwrap(), command)
        );
        pump(
            &mut self.host,
            &mut self.guest,
            &mut self.money,
            |h, _, _, _| !h.gesture_commands.is_empty(),
        );
    }

    fn publish(&mut self) -> Snapshot {
        let binding = self.guest.binding().unwrap();
        let expected = self.owner.read();
        assert!(self.host.publish_gestures(binding, expected));
        pump(
            &mut self.host,
            &mut self.guest,
            &mut self.money,
            |_, g, _, _| !g.recovering() && g.gesture_snapshot == Some(expected),
        );
        let read = self.guest.take_gesture_snapshot(binding).unwrap();
        assert_eq!(read, expected);
        assert_eq!(self.guest.take_gesture_snapshot(binding), None);
        read
    }

    fn act(&mut self, actor: Actor, sequence: u64, action: Action) -> Snapshot {
        let binding = self.host.active_binding().unwrap();
        let mut command = GestureCommand { sequence, action };
        if actor == Actor::Guest {
            self.send_guest(command);
            command = self.host.take_gesture_command(binding).unwrap();
        }
        self.owner
            .command(binding, actor, command, self.frame, &mut Clearing);
        self.publish()
    }
}

#[test]
fn v10_authority_round_trip_recovers_handshake_refuses_aborts_and_finishes_after_rejoin() {
    let rules =
        Rules::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
    let mut money = configured_wallet();
    let balance = money.balance();
    let (host, guest) = v10_socket(&mut money);
    let first = guest.binding().unwrap();
    let stand = |foot: DVec3, facing: DVec3| {
        Some(Standing {
            body: Body {
                foot,
                heading: facing.reject_from_normalized(foot.normalize()).normalize(),
            },
            free_hands: true,
        })
    };
    let frame = Frame {
        tick: 100,
        min_visible_m: 0.75,
        people: [
            stand(DVec3::Y * 2000., DVec3::NEG_Z),
            stand(DVec3::new(0., 2000.09, -0.87), DVec3::Z),
        ],
    };
    let mut r = LanRound {
        host,
        guest,
        money,
        frame,
        owner: Authority::new(first, rules),
    };
    r.owner.advance(r.frame);
    let hello = r.publish();
    assert!(!hello.ready && r.guest.equipment_snapshot().is_some());

    // V12 clears a queued Ready before the native Host saw it. Only this
    // unconfirmed greeting should be readable again on the same binding.
    r.send_guest(READY);
    r.guest.request_resume().unwrap();
    assert_eq!(r.guest.take_gesture_snapshot(first), None);
    pump(&mut r.host, &mut r.guest, &mut r.money, |_, g, _, _| {
        !g.recovering()
    });
    assert_eq!(r.host.take_gesture_command(first), None);
    assert_eq!(r.guest.take_gesture_snapshot(first), Some(hello));
    assert_eq!(r.guest.take_gesture_snapshot(first), None);
    assert!(r.act(Actor::Guest, 2, Action::Ready).ready);

    let offer = r
        .act(Actor::Guest, 3, Action::Send(Kind::HighFive))
        .pair
        .unwrap();
    assert!(!offer.playing && offer.touch.is_none());
    let refused = r.act(Actor::Host, 1, Action::Decline(offer.span.id));
    assert!(refused.pair.is_none());
    assert_eq!(refused.note.unwrap().reason, Reason::Refused);

    let other = r
        .act(Actor::Host, 2, Action::Send(Kind::HighFive))
        .pair
        .unwrap();
    assert_ne!(other.span.id, offer.span.id);
    let active = r
        .act(Actor::Guest, 4, Action::Accept(other.span.id))
        .pair
        .unwrap();
    assert!(active.playing && active.touch.is_some());
    r.frame.tick += 1;
    r.frame.people[Actor::Guest.index()]
        .as_mut()
        .unwrap()
        .body
        .foot
        .x += 0.1;
    r.owner.advance(r.frame);
    // The Host ends the gesture while the Guest is recovering. Deliver
    // the same real read also through the socket to check deduplication.
    r.guest.request_resume().unwrap();
    let ended = r.owner.read();
    let bytes = transport::encode_action_reply(first, HostActionReply::Gesture(ended)).unwrap();
    assert!(r.guest.incoming(&bytes).unwrap().is_none());
    assert_eq!(r.guest.gesture_snapshot, Some(ended));
    assert_eq!(r.guest.take_gesture_snapshot(first), None);
    let stopped = r.publish();
    assert!(stopped.pair.is_none());
    assert_eq!(stopped.note.unwrap().reason, Reason::Ended);

    let ticket = r.host.join_ticket();
    r.guest.disconnect();
    pump(&mut r.host, &mut r.guest, &mut r.money, |h, _, _, _| {
        h.active_binding().is_none()
    });
    r.guest.reconnect(ticket).unwrap();
    negotiate_v10(&mut r.host, &mut r.guest, &mut r.money);
    let current = r.guest.binding().unwrap();
    assert_eq!(current.peer, first.peer);
    assert!(current.session > first.session);
    assert!(!r.host.publish_gestures(first, ended));
    assert!(r.guest.incoming(&bytes).unwrap().is_none());
    assert_eq!(r.guest.take_gesture_snapshot(current), None);
    r.owner = Authority::new(current, rules);
    r.frame.people = frame.people;
    r.owner.advance(r.frame);
    assert_eq!(r.publish(), hello);
    assert!(r.act(Actor::Guest, 1, Action::Ready).ready);
    let fresh = r
        .act(Actor::Host, 1, Action::Send(Kind::HighFive))
        .pair
        .unwrap();
    assert!(!fresh.playing);
    let shared = r
        .act(Actor::Guest, 2, Action::Accept(fresh.span.id))
        .pair
        .unwrap();
    assert!(shared.playing && shared.touch.is_some());
    r.frame.tick = shared.span.end;
    r.owner.advance(r.frame);
    let finished = r.publish();
    assert!(finished.pair.is_none() && finished.note.is_none());
    assert_eq!(
        (r.host.sequence(), r.guest.sequence(), r.money.balance()),
        (0, Some(0), balance)
    );
    assert_eq!(r.money.compact_paid_area_bits(), Some((0, 0)));
}

#[test]
fn full_action_queues_drop_gestures_without_disconnecting() {
    // No worker drains these real Link queues while backpressure is checked.
    let (link, _worker) = link_pair();
    let binding = SessionBinding::new(world(), GUEST_PEER, 1).unwrap();
    let bytes =
        transport::encode_action_request(binding, GuestActionRequest::Gesture(READY)).unwrap();
    for _ in 0..QUEUE_MESSAGES {
        assert!(link.try_send_action_subscription(1, bytes.clone()));
    }
    assert!(!link.try_send_action_subscription(1, bytes));
    let reply =
        transport::encode_action_reply(binding, HostActionReply::Gesture(Snapshot::welcome()))
            .unwrap();
    for _ in 0..ACTION_REPLY_SLOTS {
        assert!(link.try_send_action_reply(1, reply.clone()));
    }
    assert!(!link.try_send_action_reply(1, reply));
    assert_eq!(link.disconnect.load(Ordering::Acquire), 0);
    assert!(link.alive());
}

#[test]
fn local_split_peer_has_no_lan_gesture_endpoint() {
    let mut money = configured_wallet();
    let mut host = PreviewCoopHost::bind_local_split(
        world(),
        FrostSurface::new_compact(2000., FINE_FACE_RESOLUTION).unwrap(),
        &money,
    )
    .unwrap();
    host.install_guest_configured_equipment(world()).unwrap();
    // Inject the local connect edge without selecting the optional HD
    // challenge. It must be the split route itself that rejects V8.
    host.link.local_queue(NetEvent::Connected(1)).unwrap();
    let events = host.poll(0., &mut money);
    assert!(matches!(events.as_slice(), [HostEvent::Connected(_)]));
    let (connection, binding) = host.active.unwrap();
    assert!(host.industry_topology_control_ready(binding));
    assert_eq!(host.gesture_generation(binding), None);
    assert!(!host.publish_gestures(binding, Snapshot::welcome()));
    let request =
        transport::encode_action_request(binding, GuestActionRequest::Gesture(READY)).unwrap();
    host.link.local_packet(connection, request).unwrap();
    assert!(host.poll(0., &mut money).is_empty());
    assert!(host.gesture_commands.is_empty());
    assert_eq!(host.active_binding(), Some(binding));
    assert_eq!(host.sequence(), 0);
}
