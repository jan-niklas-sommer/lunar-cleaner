//! Native CPU integration. Two real extended endpoints and original streamed
//! terrain. Inject Bevy device edges into the game's own native input system.
//! Only the completed CPU draw stands in for pixels. The opt-in review renders.
use super::*;
use crate::{global_extended_owner::ExtendedSessionOwner, global_peer_movement::HostSpawn};
use crate::{
    global_session_bridge::SessionFrameAuthority,
    preview_coop::{GuestEvent, HostEvent},
};
use std::{net::Ipv4Addr, time::Duration};

#[path = "entry.rs"]
mod entry;
#[path = "review_session.rs"]
mod review_session;

const STEP_S: f64 = 1. / WORLD_TICK_HZ as f64;

// The sockets, acknowledgement window and IO worker use the real clock.
// Simulating 33 ms every 2 ms can expire an otherwise valid guest camera
// before the next packet arrives. Pace once per pair of simulated frames,
// never once per endpoint. Slow machines simply finish a frame later.
fn network_frame(f: impl FnOnce()) {
    let start = Instant::now();
    f();
    let remaining = Duration::from_secs_f64(STEP_S).saturating_sub(start.elapsed());
    if !remaining.is_zero() {
        std::thread::sleep(remaining);
    }
}

struct Session {
    w: World,
    query: ContactState,
}
impl Session {
    fn open(
        request: NativeSessionRequest,
        terrain: &Arc<ForestTerrain>,
        layout: &Arc<ForestLayout>,
        dir: DVec3,
        heading: DVec3,
    ) -> Self {
        let mut w = World::new();
        Self::attach(&mut w, request, terrain, layout, dir, heading);
        let query = SystemState::new(&mut w);
        Self { w, query }
    }

    fn attach(
        w: &mut World,
        request: NativeSessionRequest,
        terrain: &Arc<ForestTerrain>,
        layout: &Arc<ForestLayout>,
        dir: DVec3,
        heading: DVec3,
    ) {
        let support = WorldSupport::default();
        let root = crate::fixture_asset_root();
        let prepared = NativeSessionPlay::open_extended(
            request,
            &root,
            terrain,
            layout,
            &support,
            dir,
            heading,
            false,
            true,
            false,
            false,
            None,
            false,
            true,
            true,
            true,
            true,
            false,
            false,
            false,
            &native_industry_scene::IndustryRestore {
                world: w,
                home: dir,
                allow_robots: false,
            },
        )
        .expect("extended V10+11+13 endpoint");
        if let Some(owner) = prepared.owner {
            w.insert_resource(owner);
        }
        Self::attach_running(w, prepared.play, terrain, layout, support, dir, heading);
    }

    fn attach_running(
        w: &mut World,
        mut play: NativeSessionPlay,
        terrain: &Arc<ForestTerrain>,
        layout: &Arc<ForestLayout>,
        support: WorldSupport,
        dir: DVec3,
        heading: DVec3,
    ) {
        let frame = LocalFrame::from_radial(terrain.ground_position(dir).unwrap(), dir).unwrap();
        play.snow_ready = true;
        play.history_ready = true;
        w.insert_resource(play);
        w.insert_resource(Pilot {
            dir,
            heading,
            pitch: -0.07,
            captured: true,
            distance: 0.,
            frame,
        });
        w.insert_resource(WorldView {
            terrain: terrain.clone(),
            layout: layout.clone(),
            support,
            center: Some(dir),
            entities: vec![],
            villages: vec![],
            woody: vec![],
        });
        let mut visual = native_visuals::session_state(42, false, None);
        visual.active = true;
        visual.generation = 1;
        w.insert_resource(visual);
        w.insert_resource(Time::<()>::default());
        w.init_resource::<Gestures>();
        w.init_resource::<Pocket>();
        w.init_resource::<ControlSettings>();
        w.init_resource::<native_interface::NativeMapFrame>();
        w.init_resource::<ButtonInput<KeyCode>>();
        w.init_resource::<ButtonInput<MouseButton>>();
        w.init_resource::<AccumulatedMouseMotion>();
        // A focused ECS input target only. Neither endpoint opens an OS window.
        w.spawn((
            PrimaryWindow,
            Window {
                focused: true,
                visible: false,
                ..default()
            },
            CursorOptions {
                visible: false,
                grab_mode: CursorGrabMode::Locked,
                ..default()
            },
        ));
        w.init_resource::<Assets<Mesh>>();
        {
            w.init_resource::<Assets<StandardMaterial>>();
            let mut materials = w.resource_mut::<Assets<StandardMaterial>>();
            let earth = materials.add(StandardMaterial {
                base_color: Color::srgb(0.75, 0.87, 0.97),
                ..default()
            });
            let water = materials.add(StandardMaterial::default());
            let mut stream = GlobalStreamRender::new(
                1,
                terrain.clone(),
                crate::streaming::StreamingSettings {
                    near_m: 60.,
                    mid_m: 110.,
                    far_m: 175.,
                    lod_hysteresis_m: 8.,
                    retain_hysteresis_m: 20.,
                    max_resident_chunks: 80,
                    max_query_chunks: 400,
                    max_loads_per_update: 8,
                    max_lod_updates_per_update: 8,
                    ..default()
                },
                frame,
                GlobalStreamMaterials { earth, water },
                GlobalStreamBudget::default(),
            )
            .unwrap();
            stream.set_observers(&[dir]).unwrap();
            for _ in 0..50 {
                stream.tick_exclusive(w).unwrap();
                if stream.observers_ready() {
                    break;
                }
            }
            assert!(stream.observers_ready());
            assert!(stream.visible_earth_at(w, dir));
            w.insert_resource(stream);
        }
    }
    fn party(&self) -> Option<&Party> {
        self.w.resource::<Gestures>().party.as_ref()
    }
    fn page(&self) -> Option<Page> {
        self.w.resource::<Pocket>().presented.map(|s| s.page)
    }
    fn sees_unarmed_host(&self) -> bool {
        self.w
            .resource::<NativeSessionPlay>()
            .bridge
            .remote_host_tool_stamp()
            .is_some_and(|(b, stamp)| {
                self.party().is_some_and(|p| b == p.binding) && stamp.equipment().is_none()
            })
    }
    fn frame(&mut self, key: Option<KeyCode>) {
        Self::advance(&mut self.w, &mut self.query, key, false);
    }
    fn advance(w: &mut World, query: &mut ContactState, key: Option<KeyCode>, paint: bool) {
        let dt = STEP_S;
        if !paint {
            w.resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(dt));
        }
        if let Some(k) = key {
            w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        }
        let frame = w.resource::<Pilot>().frame;
        {
            let mut p = w.resource_mut::<NativeSessionPlay>();
            // No decorative objects in this streamed CPU fixture. Publish
            // only the stamp of the actual confirmed empty object read.
            p.object_stamp = p
                .bridge
                .confirmed_object_read()
                .and_then(|r| r.presentation_stamp());
            p.object_scene_frame = p.object_stamp.map(|_| frame);
            p.object_guest_session = p.bridge.guest_session();
        }
        w.run_system_cached(crate::native_session_input).unwrap();
        step(w, query);
        if !paint {
            let mut p = w.resource_mut::<Pocket>();
            if let Some(view) = p.view {
                tests::displayed(&mut p, view);
            }
        }
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        w.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        w.resource_scope(|w, mut play: Mut<NativeSessionPlay>| {
            let p = &mut *play;
            // Advance both endpoints on the same fixed cadence even when
            // the offscreen renderer needs longer for a particular shot.
            let (input, _) = p.queued.take().unwrap();
            let view = w.resource::<WorldView>();
            let result = p
                .controls
                .tick_scene(
                    &mut p.bridge,
                    w,
                    &query.get(w).unwrap().0,
                    frame,
                    &view.terrain,
                    &view.support,
                    input,
                    dt,
                    |_, _| false,
                )
                .unwrap();
            // Report the first protocol error where it occurs, before a
            // later empty page masks it as a missing gesture. Socket teardown
            // during the explicit disconnect/rejoin remains expected.
            match &result.session.authority {
                SessionFrameAuthority::Host { network, .. } => {
                    for event in &network.network_events {
                        match event {
                            HostEvent::Error(e) => panic!("host transport failed: {e}"),
                            HostEvent::Disconnected(e) => eprintln!("host disconnect: {e}"),
                            _ => (),
                        }
                    }
                }
                SessionFrameAuthority::Guest { network, .. } => {
                    for event in &network.events {
                        match event {
                            GuestEvent::Error(e) => panic!("guest transport failed: {e}"),
                            GuestEvent::Disconnected(e) => eprintln!("guest disconnect: {e}"),
                            _ => (),
                        }
                    }
                }
                SessionFrameAuthority::Solo(_) => unreachable!(),
            }
            if let Some(mut owner) = w.get_resource_mut::<ExtendedSessionOwner>() {
                owner
                    .note_direct_receipts(&p.bridge, &result.session)
                    .unwrap();
                if let Some(f) = p.bridge.extended_active_frame() {
                    owner.finish_confirmed_frame(&mut p.bridge, f).unwrap();
                }
            }
        });
    }
}

struct Two {
    host: Session,
    guest: Session,
}
impl Two {
    fn new() -> Self {
        let mut w = World::new();
        let guest = Self::join(&mut w);
        let query = SystemState::new(&mut w);
        Self {
            host: Session { w, query },
            guest,
        }
    }
    fn join(w: &mut World) -> Session {
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let layout =
            Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
        let home = layout.villages().iter().find(|h| h.is_homebase).unwrap();
        let (h, head) = (home.direction, home.access_heading);
        let g = (h + head * 0.87 / terrain.radius_m()).normalize();
        let facing = -head.reject_from_normalized(g).normalize();
        Session::attach(
            w,
            NativeSessionRequest::Host {
                scope: preview_coop::TransportScope::LocalOnly,
                address: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
                resume: None,
                ticket_out: None,
            },
            &terrain,
            &layout,
            h,
            head,
        );
        let ticket = {
            let mut p = w.resource_mut::<NativeSessionPlay>();
            p.controls
                .set_host_guest_spawn(HostSpawn {
                    direction: g,
                    heading: facing,
                    pitch: -0.49,
                })
                .unwrap();
            p.controls.private_join_ticket(&p.bridge).unwrap()
        };
        Session::open(
            NativeSessionRequest::Guest { ticket },
            &terrain,
            &layout,
            g,
            facing,
        )
    }
    fn tick(&mut self, host: Option<KeyCode>, guest: Option<KeyCode>) {
        network_frame(|| {
            self.host.frame(host);
            self.guest.frame(guest);
        });
    }
    fn reconnect(self) -> Self {
        let Self { mut host, guest } = self;
        let old = guest.party().unwrap().binding;
        let pilot = guest.w.resource::<Pilot>();
        let (dir, heading) = (pilot.dir, pilot.heading);
        drop(guest);
        for _ in 0..250 {
            network_frame(|| host.frame(None));
            if host.party().is_none() {
                break;
            }
        }
        assert!(host.party().is_none() && host.page().is_none());
        let view = host.w.resource::<WorldView>();
        let p = host.w.resource::<NativeSessionPlay>();
        let ticket = p.controls.private_join_ticket(&p.bridge).unwrap();
        let guest = Session::open(
            NativeSessionRequest::Guest { ticket },
            &view.terrain,
            &view.layout,
            dir,
            heading,
        );
        let mut next = Self { host, guest };
        next.until("new binding starts with empty papers", |h, g| {
            [h, g].into_iter().all(|s| {
                s.page() == Some(Page::Tab)
                    && s.party().is_some_and(|p| {
                        p.binding != old
                            && p.read.markers == [None; 2]
                            && p.read.pair.is_none()
                            && p.read.solos == [None; 2]
                    })
            })
        });
        next
    }
    fn until(&mut self, expected: &str, f: impl Fn(&Session, &Session) -> bool) {
        for _ in 0..250 {
            self.tick(None, None);
            if f(&self.host, &self.guest) {
                return;
            }
        }
        let status = |s: &Session| {
            let p = s.w.resource::<NativeSessionPlay>();
            let h = p.controls.hud(&p.bridge).unwrap();
            (
                h.phase,
                h.confirmed_local_pose.is_some(),
                h.confirmed_remote_pose.is_some(),
                s.party().map(|p| {
                    (
                        p.read.ready,
                        p.enabled,
                        p.read.revision,
                        p.read.note.map(|n| n.reason),
                    )
                }),
                s.page(),
                s.w.resource::<Pocket>().view.map(|v| v.can_gesture),
            )
        };
        panic!(
            "Expected {expected}, host {:?}, guest {:?}",
            status(&self.host),
            status(&self.guest)
        )
    }
}
#[test]
fn moving_tagged_mesh_interrupts_an_accepted_high_five_for_both_roles() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            use crate::preview_scene_contact::SceneContactTag;
            use KeyCode::*;
            let mut two = Two::new();
            two.until("both roles are unarmed", |h, g| {
                g.sees_unarmed_host() && [h, g].into_iter().all(|s| s.page() == Some(Page::Tab))
            });
            let door = {
                let w = &mut two.host.w;
                let mesh = w
                    .resource_mut::<Assets<Mesh>>()
                    .add(Cuboid::new(0.24, 0.84, 0.24));
                w.spawn((
                    Mesh3d(mesh),
                    GlobalTransform::from_translation(Vec3::splat(18.)),
                    InheritedVisibility::VISIBLE,
                    SceneContactTag::SolidBlocker,
                ))
                .id()
            };
            for key in [KeyP, ArrowRight, KeyP] {
                two.tick(None, Some(key));
            }
            two.until("host sees the offer", |h, _| {
                matches!(h.page(), Some(Page::Invite(Kind::HighFive, _)))
            });
            two.tick(Some(Enter), None);
            two.until("both hands moving", |h, g| {
                [h, g].into_iter().all(|s| s.page() == Some(Page::Active))
            });
            let plan = two.host.party().unwrap().read.pair.unwrap();
            let contact = plan.touch.unwrap().point;
            let w = &mut two.host.w;
            let at = w.resource::<Pilot>().frame.body_to_local(contact).as_vec3();
            // First move the solid away from the contact, then directly
            // through it. The guest receives no geometry fixture.
            w.entity_mut(door)
                .insert(GlobalTransform::from_translation(at + Vec3::Y * 4.));
            two.tick(None, None);
            assert_eq!(two.host.party().unwrap().read.pair, Some(plan));
            two.host
                .w
                .entity_mut(door)
                .insert(GlobalTransform::from_translation(at));
            two.until("the blocker ends both poses", |h, g| {
                [h, g].into_iter().all(|s| {
                    s.party().unwrap().read.pair.is_none()
                        && s.page() == Some(Page::Reply(Reason::Blocked))
                })
            });
            two.host.w.despawn(door);
            two.tick(None, None);
            assert!(two.host.party().unwrap().read.pair.is_none());
            assert!(two.guest.party().unwrap().read.pair.is_none());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn native_controls_to_both_papers_and_joint_plan_on_a_real_v10_connection() {
    // Both unoptimised native session constructors and the Bevy scene
    // queries live on one test thread. Do not rely on RUST_MIN_STACK.
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(connected_papers)
        .unwrap()
        .join()
        .unwrap();
}
fn connected_papers() {
    use KeyCode::*;
    let mut two = Two::new();
    two.until(
        "both endpoints ready including the first V13 no-prop stamp",
        |h, g| {
            g.sees_unarmed_host()
                && [h, g].into_iter().all(|s| {
                    s.page() == Some(Page::Tab)
                        && s.w.resource::<Pocket>().view.is_some_and(|v| v.can_gesture)
                })
        },
    );
    let before = two
        .host
        .w
        .resource::<NativeSessionPlay>()
        .bridge
        .economy()
        .unwrap()
        .balance();
    // Guest asks with P, Right, P. Movement and equipment use the ordinary
    // controls tick. No custom transport or direct authority command here.
    two.tick(None, Some(KeyP));
    two.tick(None, Some(ArrowRight));
    assert_eq!(
        two.guest.page(),
        Some(Page::Browse(Kind::HighFive, None, None))
    );
    two.tick(None, Some(KeyP));
    two.until("host sees the guest offer", |h, g| {
        matches!(h.page(), Some(Page::Invite(Kind::HighFive, _)))
            && matches!(g.page(), Some(Page::Waiting(_)))
    });
    assert!(two.host.party().unwrap().read.pair.unwrap().touch.is_none());
    two.tick(Some(Enter), None);
    two.until("both play the same plan", |h, g| {
        [h, g].into_iter().all(|s| s.page() == Some(Page::Active))
    });
    let plan = two.host.party().unwrap().read.pair.unwrap();
    assert!(plan.playing && plan.touch.is_some());
    assert_eq!(two.guest.party().unwrap().read.pair, Some(plan));
    two.tick(None, Some(KeyW));
    two.until("guest movement releases both", |h, g| {
        [h, g].into_iter().all(|s| {
            s.party().is_some_and(|p| p.read.pair.is_none())
                && s.page() == Some(Page::Reply(Reason::Ended))
        })
    });
    two.until("both at rest again", |h, g| {
        h.page() == Some(Page::Tab) && g.page() == Some(Page::Tab)
    });
    // Both outstretched winter coats need more room for a celebration.
    for _ in 0..10 {
        two.tick(Some(KeyS), None);
    }
    two.tick(None, None);
    for k in [KeyP, ArrowRight, ArrowRight, KeyP] {
        two.tick(Some(k), None);
    }
    two.until("guest sees the cheer", |_, g| {
        matches!(g.page(), Some(Page::Invite(Kind::Cheer, _)))
    });
    two.tick(None, Some(KeyX));
    two.until("neither actor plays after refusal", |h, g| {
        [h, g].into_iter().all(|s| {
            s.page() == Some(Page::Reply(Reason::Refused)) && s.party().unwrap().read.pair.is_none()
        })
    });
    // An actual guest camera hit on the streamed snow, followed by a
    // single acknowledgement. No target, pose or ledger write is injected.
    for k in [KeyP, ArrowLeft, ArrowLeft] {
        two.tick(None, Some(k));
    }
    assert_eq!(two.guest.page(), Some(Page::Browse(Kind::Help, None, None)));
    {
        use authority::Scene;
        let w = &two.host.w;
        let play = w.resource::<NativeSessionPlay>();
        let pose = play
            .controls
            .hud(&play.bridge)
            .unwrap()
            .authoritative_remote_pose
            .unwrap();
        let ray = play
            .controls
            .gesture_camera(pose)
            .expect("authenticated guest aim");
        assert!(
            play.controls
                .gesture_camera(crate::global_peer_movement::PeerPoseSnapshot {
                    simulated_tick: None,
                    ..pose
                })
                .is_none()
        );
        let reach = Rules::load(&play.root).unwrap().waldgesten.zielweite_m;
        let ground = crate::global_heat::first_ground_contact(
            &w.resource::<WorldView>().terrain,
            play.bridge.surface().unwrap(),
            SNOW_M,
            ray.origin_body,
            ray.forward,
            reach,
            None,
        );
        assert!(
            ground.is_some(),
            "aim pitch sine {}",
            ray.forward.dot(ray.up)
        );
        let hit = scene::Contacts {
            world: w,
            play,
            query: &mut two.host.query,
            reach,
        }
        .target(Actor::Guest);
        assert!(
            hit.is_some_and(|h| h.snow && h.ground),
            "first contact {hit:?}"
        );
    }
    let order = two.guest.party().unwrap().sequence;
    let change = two.host.party().unwrap().read.revision;
    two.tick(None, Some(KeyP));
    assert_eq!(two.guest.party().unwrap().sequence, order + 1);
    two.until("host routes the help request", |h, _| {
        h.party().unwrap().read.revision > change
    });
    let read = two.host.party().unwrap().read;
    assert!(
        read.markers[1].is_some(),
        "missing target, note {:?} at {} ready {} order {} guest {:?}",
        read.note,
        read.tick,
        read.ready,
        order,
        two.guest.page()
    );
    two.until("host sees the guest snow ping", |h, _| {
        matches!(
            h.page(),
            Some(Page::Pin {
                kind: Kind::Help,
                mine: false,
                ..
            })
        )
    });
    let m = two.host.party().unwrap().read.markers[1].unwrap();
    assert!(two.host.party().unwrap().read.solos[1].is_some_and(|s| s.point == Some(m.point)));
    two.tick(Some(Enter), None);
    two.until("both keep the acknowledged target", |h, g| {
        [h, g].into_iter().all(|s| {
            s.party().unwrap().read.markers[1]
                .is_some_and(|p| p.span.id == m.span.id && p.acknowledged)
        })
    });
    // Replace the acknowledged pin by pointing at a find. The response
    // unlocks a suggestion only. A second offer and answer are necessary.
    two.until("pointing arm back at rest", |h, g| {
        [h, g]
            .into_iter()
            .all(|s| matches!(s.page(), Some(Page::Pin { seen: true, .. })))
    });
    for k in [KeyP, ArrowLeft, KeyP] {
        two.tick(None, Some(k));
    }
    two.until("guest points out a find", |h, _| {
        matches!(
            h.page(),
            Some(Page::Pin {
                kind: Kind::Find,
                mine: false,
                seen: false,
                ..
            })
        )
    });
    two.tick(Some(Enter), None);
    two.until("both can choose to celebrate the find", |h, g| {
        [h, g].into_iter().all(|s| {
            s.page() == Some(Page::Moment(Kind::Discovery))
                && s.party().unwrap().read.pair.is_none()
        })
    });
    two.tick(Some(KeyP), None);
    two.tick(Some(KeyP), None);
    two.until("new invitation, still no performance", |h, g| {
        matches!(g.page(), Some(Page::Invite(Kind::Discovery, _)))
            && h.party().unwrap().read.pair.is_some_and(|p| !p.playing)
    });
    two.tick(None, Some(Enter));
    two.until("two friends admire the find", |h, g| {
        let pair = h.party().unwrap().read.pair;
        pair.is_some_and(|p| p.kind == Kind::Discovery && p.playing && p.touch.is_none())
            && pair == g.party().unwrap().read.pair
    });
    // Drop the socket during the shared animation. Even a rejoin at the
    // exact same spawn must not recover the pose, offer or occasion.
    let mut two = two.reconnect();
    two.until("guest has fresh hands", |_, g| {
        g.w.resource::<Pocket>().view.is_some_and(|v| v.can_gesture)
    });
    for k in [KeyP, KeyP] {
        two.tick(None, Some(k));
    }
    two.until("a new wave on the rejoined session", |h, g| {
        [h, g]
            .into_iter()
            .all(|s| s.party().unwrap().read.solos[1].is_some_and(|p| p.point.is_none()))
    });
    two.until("wave ends with no echo", |h, g| {
        [h, g]
            .into_iter()
            .all(|s| s.page() == Some(Page::Tab) && s.party().unwrap().read.solos == [None; 2])
    });
    // Both middle mouse edges go through the native input owner. Losing
    // focus must release the cursor and cancel the arm before another draw.
    for _ in 0..2 {
        two.host
            .w
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
        two.tick(None, None);
    }
    two.until("mouse wave received", |h, g| {
        [h, g]
            .into_iter()
            .all(|s| s.party().unwrap().read.solos[0].is_some())
    });
    let window = two
        .host
        .w
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(&two.host.w)
        .unwrap();
    two.host.w.get_mut::<Window>(window).unwrap().focused = false;
    two.tick(Some(KeyP), None);
    assert!(!two.host.w.resource::<Pilot>().captured);
    assert!(two.host.w.get::<CursorOptions>(window).unwrap().visible);
    assert!(two.host.page().is_none());
    two.until("unfocused host released", |h, g| {
        [h, g]
            .into_iter()
            .all(|s| s.party().unwrap().read.solos == [None; 2])
    });
    two.host.w.get_mut::<Window>(window).unwrap().focused = true;
    two.host
        .w
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    two.tick(None, None);
    assert!(two.host.w.resource::<Pilot>().captured);
    assert!(!two.host.w.get::<CursorOptions>(window).unwrap().visible);
    two.until("normal input after focus returns", |h, g| {
        h.page() == Some(Page::Tab) && g.page() == Some(Page::Tab)
    });
    assert_eq!(
        two.host
            .w
            .resource::<NativeSessionPlay>()
            .bridge
            .economy()
            .unwrap()
            .balance(),
        before
    );
}

#[test]
fn v12_resync_within_a_live_session_drops_the_duet_and_keeps_fresh_commands() {
    use KeyCode::*;
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let mut two = Two::new();
            two.until("guest can see the host", |h, g| {
                g.sees_unarmed_host() && [h, g].into_iter().all(|s| s.page() == Some(Page::Tab))
            });
            for k in [KeyP, ArrowRight, KeyP] {
                two.tick(None, Some(k));
            }
            two.until("high five offered", |h, _| {
                matches!(h.page(), Some(Page::Invite(Kind::HighFive, _)))
            });
            two.tick(Some(Enter), None);
            two.until("both arms active", |h, g| {
                [h, g].into_iter().all(|s| s.page() == Some(Page::Active))
            });
            let previous = two.host.party().unwrap();
            let (binding, grant, id) = (
                previous.binding,
                previous.generation.unwrap(),
                previous.read.pair.unwrap().span.id,
            );
            {
                let mut play = two.guest.w.resource_mut::<NativeSessionPlay>();
                play.bridge.request_gesture_test_resync().unwrap();
                assert_eq!(play.bridge.guest_session(), Some(binding.session));
                assert_eq!(play.bridge.gesture_generation(binding), None);
            }
            two.until("old consent is gone on both ends", |h, g| {
                h.party()
                    .is_some_and(|p| p.generation.is_some_and(|n| n != grant))
                    && [h, g].into_iter().all(|s| {
                        s.party().is_some_and(|p| {
                            p.binding == binding
                                && p.read.pair.is_none()
                                && p.read.note.is_some_and(|n| n.reason == Reason::Ended)
                        })
                    })
            });
            two.until("both can act on the same connection", |h, g| {
                [h, g].into_iter().all(|s| s.page() == Some(Page::Tab))
            });
            for k in [KeyP, KeyP] {
                two.tick(None, Some(k));
            }
            two.until("fresh gesture, no repeated invitation", |h, g| {
                [h, g].into_iter().all(|s| {
                    s.party().is_some_and(|p| {
                        p.binding == binding
                            && p.read.pair.is_none()
                            && p.read.solos[1].is_some_and(|w| w.span.id > id)
                    })
                })
            });
        })
        .unwrap()
        .join()
        .unwrap();
}
