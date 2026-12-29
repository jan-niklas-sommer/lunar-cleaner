//! Exercise the real ForestSurfaceV1 authorities. No museum save, guest
//! grants or secondary wallet. Both fixtures use the E249 test globe.
use super::{BookChange, Museum, MuseumCase, MuseumProfile};
use crate::{
    global_coop_adapter::{
        GlobalCoopGuest, GlobalCoopHost, GlobalCoopWorld, HostFrameInput, HostView,
        TrustedGuestView,
    },
    global_movement::CameraPose,
    global_save_adapter::{
        GlobalSaveProfile, capture_global, global_save_profile, restore_global_snapshot,
    },
    layout::{ForestLayout, ForestLayoutSettings},
    preview_coop::{GUEST_PEER, GuestEvent, HOST_PEER, HostEvent},
    preview_economy::ForestEconomy,
    replica::{
        AuthorizedThaw, CommandId, FrostGuest, FrostHost, GuestResult, HostResult, ReplicaError,
    },
    save,
    terrain::ForestTerrain,
    thaw::{FINE_FACE_RESOLUTION, FrostSurface, ThawDelta},
};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn fixture() -> (ForestTerrain, GlobalSaveProfile, Museum, ForestEconomy) {
    let settings = MuseumProfile::load(Path::new("assets")).unwrap();
    let terrain = ForestTerrain::new(42, settings.radius_m()).unwrap();
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
    let catalog = Museum::generate(&terrain, &layout, &settings, None).unwrap();

    // Existing sandbox shop, owned direct tool with the real profile's footprint.
    let mut wallet = ForestEconomy::load(Path::new("assets"), true).unwrap();
    let tool = wallet
        .tools()
        .iter()
        .position(|t| t.id == "grosser_flammenwerfer")
        .unwrap();
    assert!(wallet.purchase(tool).unwrap() && wallet.select(tool));
    (terrain, profile, catalog, wallet)
}

fn roundtrip(
    profile: &GlobalSaveProfile,
    record: &save::ForestSave,
) -> crate::global_save_adapter::LoadedGlobal {
    let bytes = save::encode(record).unwrap();
    let decoded = save::decode_for_world(&bytes, profile.identity()).unwrap();
    restore_global_snapshot(profile, &decoded, Path::new("assets"), true).unwrap()
}

#[test]
fn replica_retry_restore() {
    let (terrain, profile, catalog, mut wallet) = fixture();
    let site = &catalog.sites()[0];
    let world = GlobalCoopWorld::fresh(&profile, &wallet).unwrap().network();
    let surface = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
    let mut host = FrostHost::new(world, surface).unwrap();
    for peer in [HOST_PEER, GUEST_PEER] {
        host.authorize_session(peer, 1).unwrap();
    }
    let mut guest = FrostGuest::join(host.snapshot()).unwrap();
    let mut book = catalog.project(host.surface()).unwrap();
    assert_eq!(book.recovered(), 0);

    let (pulse, _) = wallet
        .server_pulse_profile(wallet.selected_index())
        .unwrap();
    let mut added = Vec::new();
    let mut last = None;
    // Both actors aim at the same real find on each step. Even if the first
    // actor frees it immediately, the second gets a genuine overlapping turn.
    for sequence in 1..=32 {
        for peer in [HOST_PEER, GUEST_PEER] {
            let cmd = AuthorizedThaw {
                world,
                id: CommandId {
                    peer,
                    session: 1,
                    sequence,
                },
                center: site.direction,
                radius_m: f64::from(pulse.radius_m),
                budget_m2: pulse.budget_m2,
            };
            let HostResult::Accepted { delta, receipt } = host.apply(cmd).unwrap() else {
                panic!("new peer command was rejected")
            };
            if let Some(area) = receipt {
                wallet.record_area(area.into_area_m2());
                added.extend(
                    book.refresh(&catalog, host.surface(), &delta.frost)
                        .unwrap(),
                );
                assert!(
                    book.refresh(&catalog, host.surface(), &delta.frost)
                        .unwrap()
                        .is_empty()
                );
            }
            assert!(matches!(host.apply(cmd), Ok(HostResult::Duplicate { .. })));
            assert_eq!(guest.apply(&delta), Ok(GuestResult::Applied));
            assert_eq!(guest.apply(&delta), Ok(GuestResult::Duplicate));
            assert!(book == catalog.project(guest.surface()).unwrap());
            last = Some(cmd);
        }
        if book.contains(site.id) {
            break;
        }
    }
    assert!(added == [site.id]);
    assert_eq!(book.recovered(), 1);
    assert_eq!(wallet.area().to_bits(), host.area_m2().to_bits());

    let record = capture_global(&profile, host.surface(), &wallet).unwrap();
    let mut loaded = roundtrip(&profile, &record);
    assert_eq!(
        loaded.economy.balance().to_bits(),
        wallet.balance().to_bits()
    );
    let frontier = postcard::to_stdvec(&host.snapshot()).unwrap();
    let mut restored = FrostHost::restore(postcard::from_bytes(&frontier).unwrap()).unwrap();
    assert_eq!(restored.surface().snapshot(), loaded.frost.snapshot());
    let last = last.unwrap();
    assert!(matches!(
        restored.apply(last),
        Ok(HostResult::Duplicate { .. })
    ));
    restored.authorize_session(GUEST_PEER, 2).unwrap();
    assert!(matches!(
        restored.apply(last),
        Err(ReplicaError::StaleSession)
    ));
    let mut rejoined = FrostGuest::join(restored.snapshot()).unwrap();
    let mut resumed = catalog.project(&loaded.frost).unwrap();
    assert!(book == resumed && book == catalog.project(rejoined.surface()).unwrap());
    assert_eq!(rejoined.area_m2().to_bits(), wallet.area().to_bits());

    // A genuinely new, valid local thaw after rejoin can still earn ground
    // area in the outer ring. It may never grant the exhibit a second time.
    let repeat = AuthorizedThaw {
        id: CommandId {
            peer: GUEST_PEER,
            session: 2,
            sequence: 1,
        },
        ..last
    };
    let HostResult::Accepted { delta, receipt } = restored.apply(repeat).unwrap() else {
        panic!("fresh guest session must accept its first command")
    };
    assert!(
        resumed
            .refresh(&catalog, restored.surface(), &delta.frost)
            .unwrap()
            .is_empty()
    );
    if let Some(area) = receipt {
        loaded.economy.record_area(area.into_area_m2());
    }
    assert_eq!(rejoined.apply(&delta), Ok(GuestResult::Applied));
    assert_eq!(
        rejoined.area_m2().to_bits(),
        loaded.economy.area().to_bits()
    );
    assert!(resumed == catalog.project(rejoined.surface()).unwrap());
    assert_eq!(resumed.recovered(), 1);
}

fn exchange(
    host: &mut GlobalCoopHost,
    guest: &mut GlobalCoopGuest,
    case: &mut MuseumCase,
    terrain: &ForestTerrain,
    trusted: Option<TrustedGuestView>,
    expected: impl Fn(&GuestEvent) -> bool,
    mut observe: impl FnMut(&Museum, &FrostSurface, &ThawDelta),
) -> BookChange {
    let deadline = Instant::now() + Duration::from_secs(10);
    let change = loop {
        let input = HostFrameInput {
            guest: trusted,
            ..Default::default()
        };
        let frame = host
            .tick_observed(terrain, input, 0.20, |frost, delta, _| {
                assert_eq!(delta.accepted.peer, GUEST_PEER);
                observe(case.catalog(), frost, &delta.frost)
            })
            .unwrap();
        assert!(
            !frame
                .network_events
                .iter()
                .any(|e| matches!(e, HostEvent::Error(_)))
        );
        let frame = guest.poll();
        assert!(
            !frame
                .events
                .iter()
                .any(|e| matches!(e, GuestEvent::Error(_)))
        );
        let change = case.follow(guest.surface(), &frame.frost_update).unwrap();
        if frame.events.iter().any(&expected) {
            break change;
        }
        assert!(Instant::now() < deadline, "museum loopback timeout");
        thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(guest.sequence(), Some(host.sequence()));
    change
}

#[test]
#[ignore = "opens a localhost-only E249 WebSocket, run explicitly"]
fn localhost_rejoin() {
    let (terrain, profile, catalog, wallet) = fixture();
    let site = catalog.sites()[0].clone();
    let world = GlobalCoopWorld::fresh(&profile, &wallet).unwrap();
    let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
    let surface = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
    let mut host =
        GlobalCoopHost::bind_fresh(local, world.clone(), &profile, &terrain, surface, wallet)
            .unwrap();
    let mut guest = GlobalCoopGuest::connect(world.clone(), host.join_ticket()).unwrap();
    let mut book = catalog.project(host.surface()).unwrap();
    let mut case = MuseumCase::new(catalog, host.surface()).unwrap();
    fn no_heat(_: &Museum, _: &FrostSurface, _: &ThawDelta) {
        panic!("replayed host callback");
    }
    let ready = exchange(
        &mut host,
        &mut guest,
        &mut case,
        &terrain,
        None,
        |e| matches!(e, GuestEvent::Ready(_)),
        no_heat,
    );
    assert_eq!(ready, BookChange::Replaced);
    assert_eq!(case.confirmed(), Some(&book));
    assert_eq!(book.recovered(), 0);

    // Independent trusted pose at the immutable anchor. Only the direction
    // hint crosses the wire. A hint without a host sightline must do nothing.
    let up = site.direction;
    let ground = terrain.ground_position(up).unwrap();
    let right = up.any_orthonormal_vector();
    let origin_body = ground + up * 1.68 + right.cross(up) * 0.5;
    let view = HostView {
        camera: CameraPose {
            origin_body,
            forward: (ground - origin_body).normalize(),
            up,
            right,
        },
        scene_blocker_m: None,
        controls_enabled: true,
    };
    let tool_index = host.economy().selected_index();
    let reach = f64::from(host.economy().selected().reach_m);
    guest.send_heat_hint(up).unwrap();
    let applied = |e: &GuestEvent| matches!(e, GuestEvent::Delta { .. });
    let rejected = exchange(
        &mut host,
        &mut guest,
        &mut case,
        &terrain,
        None,
        applied,
        |_, _, delta| assert_eq!(delta.changed_cells, 0),
    );
    assert_eq!(rejected, BookChange::Unchanged);
    assert_eq!(case.confirmed(), Some(&book));
    assert_eq!(host.economy().area(), 0.);
    let mut added = Vec::new();
    for _ in 0..32 {
        guest
            .request_visible_heat(&terrain, view, reach)
            .unwrap()
            .unwrap();
        let mut expected = BookChange::Unchanged;
        let change = exchange(
            &mut host,
            &mut guest,
            &mut case,
            &terrain,
            Some(TrustedGuestView { view, tool_index }),
            applied,
            |catalog, frost, delta| {
                if !delta.changed_tiles.is_empty() {
                    expected = BookChange::Updated;
                }
                added.extend(book.refresh(catalog, frost, delta).unwrap());
            },
        );
        assert_eq!(change, expected);
        assert_eq!(case.confirmed(), Some(&book));
        if book.contains(site.id) {
            assert_eq!(change, BookChange::Updated);
            break;
        }
    }
    assert!(added == [site.id]);
    assert_eq!(
        book,
        case.catalog().project(guest.surface().unwrap()).unwrap()
    );
    let paid = host.economy().balance();
    let sequence = host.sequence();
    guest.retry_last_heat().unwrap();
    let retry = exchange(
        &mut host,
        &mut guest,
        &mut case,
        &terrain,
        None,
        |e| matches!(e, GuestEvent::Acknowledged { .. }),
        no_heat,
    );
    assert_eq!(retry, BookChange::Unchanged);
    assert_eq!(case.confirmed(), Some(&book));
    assert_eq!(host.sequence(), sequence);

    let (record, resume) = host.capture_resume(&profile).unwrap();
    let frontier = postcard::to_stdvec(&resume).unwrap();
    guest.disconnect();
    assert!(guest.surface().is_none());
    let update = guest.poll().frost_update;
    assert_eq!(
        case.follow(guest.surface(), &update),
        Ok(BookChange::Detached)
    );
    assert!(case.confirmed().is_none());
    drop(host);
    let loaded = roundtrip(&profile, &record);
    let mut restored = GlobalCoopHost::restore_resume(
        local,
        world,
        &profile,
        &terrain,
        postcard::from_bytes(&frontier).unwrap(),
        loaded,
    )
    .unwrap();
    guest.reconnect(restored.join_ticket()).unwrap();
    let rejoined = exchange(
        &mut restored,
        &mut guest,
        &mut case,
        &terrain,
        None,
        |e| matches!(e, GuestEvent::Ready(_)),
        no_heat,
    );
    assert_eq!(rejoined, BookChange::Replaced);
    assert_eq!(case.confirmed(), Some(&book));
    assert_eq!(book.recovered(), 1);
    assert_eq!(guest.session(), Some(2));
    assert_eq!(restored.sequence(), sequence);
    assert_eq!(restored.economy().balance().to_bits(), paid.to_bits());
    assert_eq!(
        book,
        case.catalog().project(guest.surface().unwrap()).unwrap()
    );
}
