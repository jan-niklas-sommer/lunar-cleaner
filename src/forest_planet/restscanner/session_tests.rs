//! E249 ground-only bridge, with real compact authority, socket, story proof,
//! checkpoint and applied replica. Never import an editor/preview frost mask.
use super::*;
use crate::{
    global_checkpoint::COMPACT_CHECKPOINT_EXTENSION,
    global_coop_adapter::{HostView, TrustedGuestView},
    global_gameplay_runtime::RuntimeInput,
    global_movement::{MovementInput, MovementSettings},
    global_save_adapter::global_save_profile,
    global_session_bridge::{SessionFrameInput, SessionSpawn, SessionStart},
    layout::{ForestLayout, ForestLayoutSettings},
    preview_coop::{GuestEvent, HeatDenial, HostEvent, TransportScope},
    preview_world_support::WorldSupport,
    restscanner::{
        Range,
        objects::ObjectScan,
        survey::{List, Order, Source, ToolRate},
    },
    terrain::ForestTerrain,
};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn local() -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)
}

fn with_start(run: impl FnOnce(&SessionStart<'_>, f64)) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let terrain = ForestTerrain::new(42, 2000.).unwrap();
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
    let story = crate::global_story_settings::load(&assets).unwrap();
    let support = WorldSupport::default();
    // Same home road and movement fixture as forest_global_session_cpu.
    let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
    let end = layout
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
    let tangent = (end - home.direction * home.direction.dot(end)).normalize();
    let angle = 10. / terrain.radius_m();
    let direction = (home.direction * angle.cos() + tangent * angle.sin()).normalize();
    let heading = (end - direction * direction.dot(end)).normalize();
    let start = SessionStart {
        profile: &profile,
        terrain: &terrain,
        layout: &layout,
        support: &support,
        story_settings: &story,
        asset_root: &assets,
        sandbox: false,
        spawn: SessionSpawn {
            direction,
            heading,
            pitch: -1.35,
            movement_settings: MovementSettings {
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
                max_dt_s: 0.2,
                max_substep_s: 0.025,
                max_substep_distance_m: 0.1,
                max_pitch_rad: 1.35,
                swim: None,
            },
        },
    };
    run(&start, Range::load(&assets).unwrap().near_m);
}

fn host(start: &SessionStart<'_>) -> GlobalSessionBridge {
    GlobalSessionBridge::fresh_compact_host_scoped(start, local(), TransportScope::LocalOnly)
        .unwrap()
}

fn frame(
    owner: &mut GlobalSessionBridge,
    start: &SessionStart<'_>,
    input: SessionFrameInput,
) -> SessionTick {
    let tick = owner
        .tick(
            start.terrain,
            start.support,
            input,
            0.1,
            |_, _| false,
            |_, _| None,
        )
        .unwrap();
    assert!(tick.authority_fault.is_none());
    tick
}

fn until<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(Instant::now() < deadline, "E249 loopback timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn welcome(
    start: &SessionStart<'_>,
    host: &mut GlobalSessionBridge,
    guest: &mut GlobalSessionBridge,
) {
    assert!(confirmed(guest).is_none());
    until(|| {
        frame(host, start, Default::default());
        let tick = frame(guest, start, Default::default());
        guest.guest_session()?;
        let SessionFrameAuthority::Guest { network, .. } = tick.authority else {
            unreachable!()
        };
        assert_eq!(network.frost_update, GuestFrostUpdate::Full);
        Some(())
    });
    assert_eq!(guest.source_sequence(), host.source_sequence());
    assert_eq!(guest.area_m2(), host.area_m2());
    assert!(guest.economy().is_none());
}

fn settled(scan: &mut Survey, bridge: &GlobalSessionBridge, pose: MapPlayerPose) -> List {
    let before = bridge.area_m2();
    for _ in 0..2048 {
        let ground = scan.read(bridge).unwrap();
        if ground.complete() {
            let surface = confirmed(bridge).unwrap();
            let list = List::rank(
                ground,
                surface,
                &ObjectScan::default(),
                pose,
                Order::Remnants,
            );
            assert!(list.settled && !list.limited && !list.rows.is_empty());
            for row in &list.rows {
                let Source::Soil(spot) = row.source else {
                    unreachable!()
                };
                assert!(surface.frost_cell(spot.cell).unwrap() > 0);
                assert!(spot.area_m2 > 0. && spot.sector_m2.is_some_and(|a| spot.area_m2 <= a));
            }
            assert_eq!(before, bridge.area_m2());
            return list;
        }
        let work = scan.step(bridge).unwrap();
        assert!((1..=NODE_BUDGET).contains(&work));
    }
    panic!("local survey did not settle")
}

#[test]
fn same_seed_and_sequence_cannot_reuse_a_different_host_world() {
    with_start(|start, radius| {
        let a = host(start);
        let mut b = host(start);
        assert!(a.profile().identity() == b.profile().identity());
        assert_eq!(a.source_sequence(), b.source_sequence());
        assert!(a.network_world() != b.network_world());
        let mut scan = Some(Survey::new(&a, start.spawn.direction, radius).unwrap());
        assert!(scan.as_mut().unwrap().step(&a).unwrap() > 0);
        assert!(scan.as_ref().unwrap().read(&b).is_none());
        assert!(scan.as_mut().unwrap().step(&b).is_err());
        let tick = frame(&mut b, start, Default::default());
        assert!(Survey::observe(&mut scan, &b, &tick) && scan.is_none());
    });
}

fn crouch(fire: bool, forward: f64) -> SessionFrameInput {
    SessionFrameInput {
        local: RuntimeInput {
            movement: MovementInput {
                crouch: true,
                forward,
                ..Default::default()
            },
            heat_held: fire,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn changed_poll(start: &SessionStart<'_>, guest: &mut GlobalSessionBridge) -> SessionTick {
    until(|| {
        let tick = frame(guest, start, Default::default());
        let SessionFrameAuthority::Guest { network, .. } = &tick.authority else {
            unreachable!()
        };
        match &network.frost_update {
            GuestFrostUpdate::ChangedKeys(keys) => {
                assert!(!keys.is_empty());
                Some(tick)
            }
            GuestFrostUpdate::Unchanged => None,
            GuestFrostUpdate::Full => panic!("lost established guest replica"),
        }
    })
}

fn check_receipt(tick: &SessionTick, host: &GlobalSessionBridge, actor: u8, seq: u64) {
    let receipts = tick.confirmed_direct_receipts().unwrap();
    assert_eq!(receipts.len(), 1);
    let receipt = &receipts[0];
    assert_eq!((receipt.player, receipt.sequence), (actor, seq));
    assert_eq!(Some(receipt.paid_after_m2), host.area_m2());
    assert!(receipt.delta.changed_cells > 0 && receipt.delta.newly_thawed_m2 > 0.);
    let rate = ToolRate::from_owner(host.economy().unwrap()).unwrap();
    assert_eq!(
        rate.effort_s(receipt.delta.newly_thawed_m2),
        Some(rate.step_s)
    );
}

// E249 orders denials too. The scanner must accept this genuine zero-key
// advance without invalidating a tile or pretending that an area was cleared.
fn no_witness(
    start: &SessionStart<'_>,
    host: &mut GlobalSessionBridge,
    guest: &mut GlobalSessionBridge,
    local_scan: &mut Option<Survey>,
    replica: &mut Option<Survey>,
    input: SessionFrameInput,
) {
    let before = host.economy().unwrap().compact_paid_area_bits();
    let next = host.source_sequence().unwrap() + 1;
    let request = frame(guest, start, input);
    assert!(matches!(
        request.authority,
        SessionFrameAuthority::Guest {
            heat_request: Some(Ok(Some(_))),
            ..
        }
    ));
    assert!(!Survey::observe(replica, guest, &request));
    let denial = until(|| {
        let tick = frame(host, start, Default::default());
        (host.source_sequence() == Some(next)).then_some(tick)
    });
    let SessionFrameAuthority::Host { network, .. } = &denial.authority else {
        unreachable!()
    };
    assert!(
        network
            .accepted_actions()
            .any(|a| a.denial == Some(HeatDenial::NoTrustedContact))
    );
    let receipts = denial.confirmed_direct_receipts().unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].delta.newly_thawed_m2, 0.);
    assert_eq!(receipts[0].credited_euros, 0.);
    assert!(Survey::observe(local_scan, host, &denial));
    let applied = until(|| {
        let tick = frame(guest, start, Default::default());
        (guest.source_sequence() == Some(next)).then_some(tick)
    });
    let SessionFrameAuthority::Guest { network, .. } = &applied.authority else {
        unreachable!()
    };
    assert_eq!(network.frost_update, GuestFrostUpdate::Unchanged);
    assert!(Survey::observe(replica, guest, &applied));
    assert_eq!(local_scan.as_mut().unwrap().step(host).unwrap(), 0);
    assert_eq!(replica.as_mut().unwrap().step(guest).unwrap(), 0);
    assert_eq!(host.economy().unwrap().compact_paid_area_bits(), before);
    assert_eq!(guest.area_m2(), host.area_m2());
}

fn proof(
    start: &SessionStart<'_>,
    host: &mut GlobalSessionBridge,
    guest: &mut GlobalSessionBridge,
    map: &GlobalMapAdapter,
    pose: MapPlayerPose,
) -> GlobalMapFrame {
    guest.set_guest_story_interest(true).unwrap();
    until(|| {
        for owner in [&mut *host, &mut *guest] {
            frame(owner, start, Default::default());
            owner.sync_story_transport(start.terrain, start.layout);
            assert!(owner.story_wire_error().is_none());
        }
        guest.guest_story_view().map(|_| ())
    });
    let actual = map_frame(map, guest, pose).unwrap();
    assert_eq!(Some(actual.source_sequence), host.source_sequence());
    assert!(map_frame(map, host, pose).as_ref() == Some(&actual));
    actual
}

struct TestCheckpoint(PathBuf);
impl TestCheckpoint {
    fn new(start: &SessionStart<'_>, host: &GlobalSessionBridge) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "restscanner-{}-{nonce}.{COMPACT_CHECKPOINT_EXTENSION}",
            std::process::id()
        ));
        // Only own and remove a path after successful no-clobber publication.
        host.save_new_checkpoint(&path, start.layout).unwrap();
        Self(path)
    }
}
impl Drop for TestCheckpoint {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn compact_loopback_intent_applied_delta_ack_gap_checkpoint_and_rejoin() {
    with_start(|start, radius| {
        let mut host = host(start);
        let mut guest =
            GlobalSessionBridge::join_compact_guest(start, host.join_ticket().unwrap()).unwrap();
        let pose = MapPlayerPose::from_movement(host.runtime().movement()).unwrap();
        let map = GlobalMapAdapter::new(
            start.layout,
            confirmed(&host).unwrap(),
            start.story_settings,
            17,
        )
        .unwrap();
        let scan = |owner: &GlobalSessionBridge| Survey::new(owner, pose.direction, radius);
        assert!(scan(&guest).is_err() && map_frame(&map, &guest, pose).is_none());
        welcome(start, &mut host, &mut guest);
        assert!(map_frame(&map, &guest, pose).is_none());
        let mut local_scan = Some(scan(&host).unwrap());
        let mut replica = Some(scan(&guest).unwrap());
        let mut missed = Some(scan(&guest).unwrap());
        let initial = settled(local_scan.as_mut().unwrap(), &host, pose);
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), initial);
        assert_eq!(settled(missed.as_mut().unwrap(), &guest, pose), initial);
        let frozen = proof(start, &mut host, &mut guest, &map, pose);

        // Derive the witness independently on the host from the accepted spawn
        // and crouch input. The guest sends only a request, never its camera.
        let mut witness = *host.runtime().movement();
        let mut input = crouch(true, 0.);
        let settings = host.runtime().settings();
        witness
            .step(
                start.terrain,
                start.support,
                settings,
                input.local.movement,
                0.1,
                |_, _| false,
            )
            .unwrap();
        let economy = host.economy().unwrap();
        let trusted = TrustedGuestView {
            view: HostView {
                camera: witness.camera_pose(settings),
                scene_blocker_m: None,
                controls_enabled: true,
            },
            tool_index: economy.selected_index(),
        };
        input.guest_intent_display_reach_m = Some(f64::from(economy.selected().reach_m));
        let sent = frame(&mut guest, start, input);
        let SessionFrameAuthority::Guest {
            heat_request: Some(Ok(Some(command))),
            ..
        } = &sent.authority
        else {
            panic!("no guest intent")
        };
        assert!(!Survey::observe(&mut replica, &guest, &sent));
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), initial);
        assert!(map_frame(&map, &guest, pose).as_ref() == Some(&frozen));
        assert_eq!(guest.area_m2(), Some(0.));

        let accepted = until(|| {
            let tick = frame(
                &mut host,
                start,
                SessionFrameInput {
                    trusted_guest: Some(trusted),
                    ..Default::default()
                },
            );
            (host.source_sequence() == Some(1)).then_some(tick)
        });
        check_receipt(&accepted, &host, 1, 1);
        assert!(Survey::observe(&mut local_scan, &host, &accepted));
        assert!(!local_scan.as_ref().unwrap().read(&host).unwrap().complete());
        assert_eq!(guest.area_m2(), Some(0.)); // no accepted replica packet yet
        let delta = changed_poll(start, &mut guest);
        assert!(Survey::observe(&mut replica, &guest, &delta));
        assert!(missed.as_ref().unwrap().read(&guest).is_none());
        assert!(map_frame(&map, &guest, pose).is_none()); // old story proof
        let first = settled(local_scan.as_mut().unwrap(), &host, pose);
        assert_ne!(first, initial);
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), first);

        // The real duplicate gets a cumulative ACK, no new receipt or work.
        let paid = host.economy().unwrap().compact_paid_area_bits().unwrap();
        guest.retry_guest_intent().unwrap();
        let mut duplicate = false;
        until(|| {
            let tick = frame(&mut host, start, Default::default());
            assert!(!Survey::observe(&mut local_scan, &host, &tick));
            assert!(tick.confirmed_direct_receipts().unwrap().is_empty());
            let SessionFrameAuthority::Host { network, .. } = tick.authority else {
                unreachable!()
            };
            duplicate |= network.network_events.iter().any(|e|{
                matches!(e, HostEvent::Duplicate { accepted_through } if accepted_through == command)
            });
            let tick = frame(&mut guest, start, Default::default());
            assert!(!Survey::observe(&mut replica, &guest, &tick));
            let SessionFrameAuthority::Guest { network, .. } = tick.authority else {
                unreachable!()
            };
            network.events.iter().any(|e|{
                matches!(e, GuestEvent::Acknowledged { accepted_through } if accepted_through == command)
            }).then_some(())
        });
        assert!(duplicate);
        assert_eq!(host.economy().unwrap().compact_paid_area_bits(), Some(paid));
        assert_eq!(host.area_m2(), guest.area_m2());
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), first);

        // Walk to fresh ground. Deliver this real ChangedKeys poll to both
        // consumers, one of which did not observe the preceding Delta.
        for _ in 0..4 {
            let tick = frame(&mut host, start, crouch(false, 1.));
            assert!(!Survey::observe(&mut local_scan, &host, &tick));
        }
        let shot = frame(&mut host, start, crouch(true, 0.));
        check_receipt(&shot, &host, 0, 2);
        // Inspect two affected cells before and after the real guest poll.
        // One loses its last bit of frost, another keeps a thin coat.
        let after = confirmed(&host).unwrap();
        let before = confirmed(&guest).unwrap();
        let edge = after.tile_edge();
        let mut clear = None;
        let mut thin = None;
        for tile in &shot.confirmed_direct_receipts().unwrap()[0]
            .delta
            .changed_tiles
        {
            for j in 0..edge * edge {
                let cell = crate::thaw::FrostCell {
                    face: tile.key.face,
                    x: tile.key.x * edge + j % edge,
                    y: tile.key.y * edge + j / edge,
                };
                if before.frost_cell(cell) != Some(crate::thaw::FULL_FROST) {
                    continue;
                }
                let v = after.frost_cell(cell).unwrap();
                if v == 0 {
                    clear = Some(cell);
                } else if v < crate::thaw::FULL_FROST && thin.is_none_or(|(_, old)| v < old) {
                    thin = Some((cell, v));
                }
            }
        }
        let clear = clear.expect("newly cleared cell in the actual breath");
        let (thin, value) = thin.expect("partially cleared cell along the same edge");
        let aim = |viewer: &GlobalSessionBridge, scan: &Option<Survey>, cell| {
            let mut list = List::default();
            let id = list.select_cell(
                scan.as_ref()?.read(viewer)?,
                confirmed(viewer)?,
                pose,
                cell,
                true,
            )?;
            assert_eq!(list.rows.len(), 1);
            let Source::Soil(p) = list.rows[0].source else {
                panic!()
            };
            assert_eq!(p.cell, cell);
            Some((id, p.exact.unwrap(), p.sector_m2))
        };
        let target = aim(&guest, &replica, thin).unwrap();
        assert_eq!(target.1, crate::thaw::FULL_FROST);
        assert!(target.2.is_some());
        assert_eq!(
            aim(&guest, &replica, clear).unwrap().1,
            crate::thaw::FULL_FROST
        );
        assert!(Survey::observe(&mut local_scan, &host, &shot));
        assert_eq!(aim(&host, &local_scan, clear), None);
        assert_eq!(aim(&host, &local_scan, thin), Some((target.0, value, None)));
        assert_eq!(aim(&guest, &replica, thin), Some(target));
        let next = changed_poll(start, &mut guest);
        assert!(Survey::observe(&mut missed, &guest, &next) && missed.is_none());
        assert!(Survey::observe(&mut replica, &guest, &next));
        assert_eq!(aim(&guest, &replica, clear), None);
        assert_eq!(aim(&guest, &replica, thin), Some((target.0, value, None)));
        let second = settled(local_scan.as_mut().unwrap(), &host, pose);
        assert_ne!(first, second);
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), second);
        assert_eq!(settled(&mut scan(&guest).unwrap(), &guest, pose), second);
        let repaired = aim(&guest, &replica, thin).unwrap();
        assert_eq!((repaired.0, repaired.1), (target.0, value));
        assert!(repaired.2.is_some());
        assert_eq!(aim(&host, &local_scan, thin), Some(repaired));
        assert_eq!(aim(&guest, &replica, clear), None);
        println!(
            "loopback: committed host aim 255->{value}, guest stays at 255 until receipt, same ID after repair, second cell removed at 0"
        );
        no_witness(
            start,
            &mut host,
            &mut guest,
            &mut local_scan,
            &mut replica,
            input,
        );
        assert_eq!(settled(replica.as_mut().unwrap(), &guest, pose), second);
        let current = proof(start, &mut host, &mut guest, &map, pose);
        assert!(current.story.planet_thawed.0 > frozen.story.planet_thawed.0);
        assert!(current.remaining.0 < frozen.remaining.0 && current.remaining.0 > 0);

        let slot = TestCheckpoint::new(start, &host);
        let paid = host.economy().unwrap().compact_paid_area_bits();
        let world = host.network_world();
        let session = guest.guest_session();
        guest.disconnect_guest().unwrap();
        assert!(replica.as_ref().unwrap().read(&guest).is_none());
        assert!(map_frame(&map, &guest, pose).is_none());
        drop(host);
        let mut restored = GlobalSessionBridge::resume_compact_host_scoped(
            start,
            &slot.0,
            local(),
            world,
            current.source_sequence,
            TransportScope::LocalOnly,
        )
        .unwrap();
        assert_eq!(restored.economy().unwrap().compact_paid_area_bits(), paid);
        guest
            .reconnect_guest(restored.join_ticket().unwrap())
            .unwrap();
        welcome(start, &mut restored, &mut guest);
        assert!(guest.guest_session() != session);
        assert!(replica.as_ref().unwrap().read(&guest).is_none());
        assert_eq!(settled(&mut scan(&guest).unwrap(), &guest, pose), second);
        assert!(proof(start, &mut restored, &mut guest, &map, pose) == current);
        assert_eq!(restored.economy().unwrap().compact_paid_area_bits(), paid);
    });
}

#[test]
fn actual_map_pin_remaining_village_and_compact_cursor_use_distinct_confirmed_centres() {
    use crate::restscanner::areas::{Centre, Scope};
    with_start(|start, _| {
        let owner = host(start);
        let mask = confirmed(&owner).unwrap();
        let pose = MapPlayerPose::from_movement(owner.runtime().movement()).unwrap();
        let adapter = GlobalMapAdapter::new(start.layout, mask, start.story_settings, 17).unwrap();
        let frame = map_frame(&adapter, &owner, pose).unwrap();
        let pin = Some(pose.heading);
        let a = Centre::next(Scope::Here, &frame, pin, mask).unwrap();
        assert_eq!(a.scope, Scope::Pin);
        assert!(a.point.distance(pose.heading) < 1e-12);
        assert!(Centre::resolve(Scope::Pin, &frame, None, mask).is_none());
        let b = Centre::next(a.scope, &frame, pin, mask).unwrap();
        assert_eq!(
            b.scope,
            Scope::Village(frame.nearest_remaining_village.unwrap().target.0)
        );
        assert_eq!(Centre::next(Scope::Here, &frame, None, mask).unwrap(), b);
        let c = Centre::next(b.scope, &frame, pin, mask).unwrap();
        let Scope::Witness(cell) = c.scope else {
            panic!()
        };
        assert!(mask.frost_cell(cell).unwrap() > 0);
        let again = Centre::next(c.scope, &frame, pin, mask).unwrap();
        assert!(again.local());
        assert_eq!(again.point, frame.player.direction);
        assert_eq!(owner.source_sequence(), Some(0));
        assert_eq!(owner.area_m2(), Some(0.));
    });
}

#[test]
fn unrelated_confirmed_footprint_leaves_remote_chart_and_lens_frontiers_untouched() {
    with_start(|start, radius| {
        let mut h = host(start);
        let center = start.spawn.direction;
        let mut local = Some(Survey::new(&h, center, radius).unwrap());
        let mut remote = Some(Survey::new(&h, -center, radius).unwrap());
        let f = confirmed(&h).unwrap();
        for (s, point) in [(&mut local, center), (&mut remote, -center)] {
            let s = s.as_mut().unwrap();
            s.watch(f, Some((point, radius))).unwrap();
            while !s.read(&h).unwrap().complete() {
                assert!(s.step(&h).unwrap() > 0);
            }
        }
        let receipt = frame(&mut h, start, crouch(true, 0.));
        assert_eq!(h.source_sequence(), Some(1));
        assert!(Survey::observe(&mut local, &h, &receipt));
        assert!(Survey::observe(&mut remote, &h, &receipt));
        let local = local.as_mut().unwrap();
        let remote = remote.as_mut().unwrap();
        assert!(!local.read(&h).unwrap().complete());
        assert_eq!(local.lens_revision(), 1);
        assert_eq!(local.local_revision(), 1);
        assert_eq!(remote.lens_revision(), 0);
        assert_eq!(remote.local_revision(), 0);
        assert_eq!(remote.step(&h), Ok(0));
        assert!(local.step(&h).unwrap() > 0);
        assert!(local.read(&h).unwrap().complete());
        println!(
            "actual local repair: seq=1 local=changed remote=unchanged no unconfirmed samples"
        );
    });
}
