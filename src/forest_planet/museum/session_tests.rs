//! Native bridge contract, not a second authority. Use the existing sandbox
//! shop to exercise direct heat at an actual site with production story rules.
use super::*;
use crate::{
    global_gameplay_runtime::{RuntimeInput, ShopAction},
    global_movement::{MovementInput, MovementSettings},
    global_session_bridge::{SessionFrameInput, SessionSpawn, SessionStart},
    layout::ForestLayoutSettings,
    preview_world_support::WorldSupport,
};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::Path,
    time::{Duration, Instant},
};

fn step(
    session: &mut GlobalSessionBridge,
    start: &SessionStart<'_>,
    case: &mut MuseumCase,
    local: RuntimeInput,
    dt: f64,
) -> MuseumFrame {
    let tick = session
        .tick(
            start.terrain,
            start.support,
            SessionFrameInput {
                local,
                ..Default::default()
            },
            dt,
            |_, _| false,
            |_, _| None,
        )
        .unwrap();
    let before = session.area_m2().map(f64::to_bits);
    let result = case.sync(session, Some(&tick)).unwrap();
    assert!(case.sync(session, Some(&tick)).unwrap().lifts.is_empty());
    assert_eq!(before, session.area_m2().map(f64::to_bits));
    result
}

fn converge(
    host: &mut GlobalSessionBridge,
    remote: &mut GlobalSessionBridge,
    start: &SessionStart<'_>,
    cabinet: &mut MuseumCase,
    peer: &mut MuseumCase,
) {
    let by = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(
            step(host, start, cabinet, RuntimeInput::default(), 0.)
                .lifts
                .is_empty()
        );
        assert!(
            step(remote, start, peer, RuntimeInput::default(), 0.)
                .lifts
                .is_empty()
        );
        if remote.guest_session().is_some() && host.source_sequence() == remote.source_sequence() {
            break;
        }
        assert!(Instant::now() < by, "E249 museum replication timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.area_m2(), remote.area_m2());
    assert_eq!(cabinet.confirmed(), peer.confirmed());
    assert!(remote.economy().is_none());
}

#[test]
fn museum_session_tick_checkpoint_and_guest() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let settings = MuseumProfile::load(&root).unwrap();
    let terrain = ForestTerrain::new(42, settings.radius_m()).unwrap();
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let profile = global_save_profile(&terrain, &layout, 0.15).unwrap();
    let story = crate::global_story_settings::load(&root).unwrap();
    let catalog = Museum::generate(&terrain, &layout, &settings, None).unwrap();
    let site = &catalog.sites()[0];
    let expected = CatalogueSource::Frozen(catalog.key());
    let support = WorldSupport::default();
    // Same native start fixture as forest_global_session_cpu. This module
    // remains usable by a game binary that never imports the close-up demo.
    let origin = layout.villages().iter().find(|v| v.is_homebase).unwrap();
    let end = layout
        .roads()
        .iter()
        .find_map(|r| {
            if r.from == origin.node {
                Some(r.end)
            } else if r.to == origin.node {
                Some(r.start)
            } else {
                None
            }
        })
        .unwrap();
    let axis = (end - origin.direction * origin.direction.dot(end)).normalize();
    let angle = 10.0 / terrain.radius_m();
    let direction = (origin.direction * angle.cos() + axis * angle.sin()).normalize();
    let heading = (site.direction - direction * direction.dot(site.direction)).normalize();
    let start = SessionStart {
        profile: &profile,
        terrain: &terrain,
        layout: &layout,
        support: &support,
        story_settings: &story,
        asset_root: &root,
        sandbox: true,
        spawn: SessionSpawn {
            direction,
            heading,
            pitch: -1.35,
            // Same motion fixture as forest_global_session_cpu.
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
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
    let bind = |bridge: &GlobalSessionBridge, source| {
        MuseumCase::for_session(bridge, &terrain, &layout, &settings, None, source)
    };
    for role in [SessionRole::Solo, SessionRole::Host] {
        let mut owner = match role {
            SessionRole::Solo => GlobalSessionBridge::fresh_solo(&start),
            _ => GlobalSessionBridge::fresh_host(&start, address),
        }
        .unwrap();
        let mut case = bind(&owner, CatalogueSource::NewWorld).unwrap();
        assert_eq!(case.catalog.key(), catalog.key());
        let mut peer = (role == SessionRole::Host).then(|| {
            let mut guest =
                GlobalSessionBridge::join_guest(&start, owner.join_ticket().unwrap()).unwrap();
            assert!(bind(&guest, CatalogueSource::NewWorld).is_err());
            let mut book = bind(&guest, expected).unwrap();
            assert!(book.confirmed().is_none());
            converge(&mut owner, &mut guest, &start, &mut case, &mut book);
            (guest, book)
        });
        // Real E247 start. Traverse the terrain with native movement. This
        // is the ground-only tick; the full building sweep belongs to E250.
        let distance = |camera: crate::global_movement::CameraPose| {
            terrain.radius_m() * camera.origin_body.angle_between(site.direction)
        };
        let initial_distance = distance(owner.camera());
        assert!(initial_distance > site.radius_m);
        for _ in 0..256 {
            if distance(owner.camera()) <= site.radius_m {
                break;
            }
            let motion = MovementInput {
                forward: 1.,
                sprint: true,
                ..Default::default()
            };
            let input = RuntimeInput {
                movement: motion,
                ..Default::default()
            };
            assert!(
                step(&mut owner, &start, &mut case, input, 0.1)
                    .lifts
                    .is_empty()
            );
        }
        let remaining = distance(owner.camera());
        assert!(
            remaining <= site.radius_m,
            "{initial_distance:.3} m to first clearing; {remaining:.3} m left"
        );
        println!(
            "{role:?}: E247 trail {initial_distance:.3} m to spiral, approached to {remaining:.3} m"
        );
        assert_eq!(case.book.recovered(), 0);
        let index = owner
            .economy()
            .unwrap()
            .tools()
            .iter()
            .position(|t| t.id == "grosser_flammenwerfer")
            .unwrap();
        let shop = RuntimeInput {
            shop_open: true,
            shop_allowed: true,
            shop: Some(ShopAction::PurchaseAndSelect(index)),
            ..Default::default()
        };
        assert!(
            step(&mut owner, &start, &mut case, shop, 0.)
                .lifts
                .is_empty()
        );
        assert_eq!(owner.economy().unwrap().selected_index(), index);
        let mut lifts = Vec::new();
        for _ in 0..32 {
            let frame = step(
                &mut owner,
                &start,
                &mut case,
                RuntimeInput {
                    heat_held: true,
                    ..Default::default()
                },
                0.1,
            );
            lifts.extend(frame.lifts);
            if case.book.contains(site.id) {
                break;
            }
        }
        assert_eq!(lifts, [site.id]);
        assert_eq!(case.confirmed().unwrap().recovered(), 1);
        if let Some((mut guest, mut book)) = peer.take() {
            converge(&mut owner, &mut guest, &start, &mut case, &mut book);
            guest.disconnect_guest().unwrap();
            assert_eq!(
                book.sync(&guest, None).unwrap().change,
                BookChange::Detached
            );
            assert!(book.confirmed().is_none());
            assert!(book.sync(&owner, None).is_err());
        }
        let path = std::env::temp_dir().join(format!(
            "museum-{:?}-{}-{}.forest-globe-checkpoint",
            role,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let seq = owner.source_sequence().unwrap();
        let area = owner.area_m2().unwrap();
        let world = owner.network_world();
        owner.save_new_checkpoint(&path, &layout).unwrap();
        drop(owner);
        let restored = match role {
            SessionRole::Solo => GlobalSessionBridge::resume_solo(&start, &path, seq),
            _ => GlobalSessionBridge::resume_host(&start, &path, address, world, seq),
        }
        .unwrap();
        let mut recovered = bind(&restored, expected).unwrap();
        assert_eq!(recovered.confirmed(), case.confirmed());
        assert_eq!(restored.area_m2(), Some(area));
        assert_eq!(
            recovered.sync(&restored, None).unwrap(),
            MuseumFrame::silent(BookChange::Replaced)
        );
        assert!(
            bind(
                &restored,
                CatalogueSource::Frozen(CatalogueKey::from_value(catalog.key().value() ^ 1))
            )
            .is_err()
        );
        println!(
            "{role:?}: E249 sequence {seq}, cold restore from {} bytes, single recovery",
            std::fs::metadata(&path).unwrap().len()
        );
        std::fs::remove_file(path).unwrap();
    }
}
