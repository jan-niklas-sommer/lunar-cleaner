use super::*;
use crate::control_settings::{BindingDevice, CaptureOutcome, ControlCommand, InputMethod};
use global_pad_input::NativePadFrame;

fn ready() -> View {
    View {
        invite: None,
        invite_id: None,
        own_offer: None,
        moment: None,
        active: false,
        can_gesture: true,
        gap: [None; 2],
        ping: None,
        feedback: None,
        peer_ready: true,
    }
}
fn marker() -> Marker {
    Marker {
        id: 8,
        kind: Kind::Help,
        mine: false,
        acknowledged: false,
        meters: 4.2,
        bearing: 0.,
        screen: None,
    }
}
fn defaults() -> Shortcuts {
    Shortcuts::resolve(&ControlSettings::default())
}
fn key(k: KeyCode) -> Edges {
    let mut keys = ButtonInput::default();
    keys.press(k);
    controls(defaults(), &keys, &default(), None, 0.)
}
fn mouse(b: MouseButton) -> Edges {
    let mut mouse = ButtonInput::default();
    mouse.press(b);
    controls(defaults(), &default(), &mouse, None, 0.)
}
fn pad(b: GamepadButton) -> Edges {
    let mut pad = Gamepad::default();
    pad.digital_mut().press(b);
    let frame = NativePadFrame {
        back: b == GamepadButton::East,
        ..default()
    };
    controls(defaults(), &default(), &default(), Some((&pad, frame)), 0.)
}
pub(super) fn displayed(p: &mut Pocket, v: View) {
    // Represent a completed HUD presentation, not a received network request.
    p.presented = p.page(v).map(|page| Stamp {
        page,
        device: p.device,
        bindings: p.bindings.map_or_else(defaults, |(_, b)| b),
        lang: Language::De,
        can_gesture: v.can_gesture,
    });
}

enum Physical {
    Key(KeyCode),
    Mouse(MouseButton),
    Button(GamepadButton),
}
fn rebind(s: &mut ControlSettings, action: ControlAction, input: Physical) {
    let device = if matches!(input, Physical::Button(_)) {
        BindingDevice::Gamepad
    } else {
        BindingDevice::KeyboardMouse
    };
    s.apply(ControlCommand::BeginCapture { action, device })
        .unwrap();
    let mut keys = ButtonInput::default();
    let mut mouse = ButtonInput::default();
    let mut pad = Gamepad::default();
    s.observe_capture(&keys, &mouse, Some(&pad), true);
    match input {
        Physical::Key(key) => keys.press(key),
        Physical::Mouse(b) => mouse.press(b),
        Physical::Button(b) => pad.digital_mut().press(b),
    }
    assert_eq!(
        s.observe_capture(&keys, &mouse, Some(&pad), true),
        CaptureOutcome::Applied
    );
    for _ in 0..2 {
        s.observe_capture(&default(), &default(), Some(&Gamepad::default()), true);
    }
    assert!(!s.blocked());
}

#[test]
fn foot_and_preseat_keys_and_mouse_get_first_choice_and_hints_follow_the_free_keys() {
    use ControlAction as A;
    use Physical::{Key, Mouse};
    let mut s = ControlSettings::default();
    for (action, binding) in [
        (A::Forward, Key(KeyCode::KeyP)),
        (A::FleetBoard, Key(KeyCode::Enter)),
        (A::Sprint, Key(KeyCode::KeyX)),
        (A::OpenShop, Key(KeyCode::ArrowLeft)),
        (A::OpenMap, Key(KeyCode::ArrowRight)),
        (A::Heat, Mouse(MouseButton::Middle)),
        (A::FleetGarage, Mouse(MouseButton::Right)),
    ] {
        rebind(&mut s, action, binding);
    }
    let b = Shortcuts::resolve(&s);
    let profile = s.to_toml().unwrap();
    assert_eq!(
        b,
        Shortcuts::resolve(&ControlSettings::from_toml(&profile).unwrap())
    );
    assert_eq!(ControlAction::ALL.len(), 48);
    let k = b.keys.unwrap();
    let mut keys = ButtonInput::default();
    let mut mouse = ButtonInput::default();
    for key in [
        KeyCode::KeyP,
        KeyCode::Enter,
        KeyCode::KeyX,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::Space,
    ] {
        keys.press(key);
    }
    mouse.press(MouseButton::Middle);
    mouse.press(MouseButton::Right);
    let ignored = controls(b, &keys, &mouse, None, 0.);
    assert!(!ignored.open && !ignored.send && !ignored.respond && !ignored.back);
    assert_eq!(ignored.step, 0);
    for action in [
        A::Forward,
        A::FleetBoard,
        A::Sprint,
        A::OpenShop,
        A::OpenMap,
        A::Heat,
        A::FleetGarage,
        A::Jump,
    ] {
        assert!(s.just_pressed(action, &keys, &mouse));
    }
    for code in [k.open, k.yes, k.back, k.prev, k.next] {
        assert!(s.foot_key_free(KeyboardBinding::Key(code)));
        let mut edge = ButtonInput::default();
        edge.press(code);
        let actual = controls(b, &edge, &default(), None, 0.);
        assert_eq!(actual.open, code == k.open);
        assert_eq!(actual.respond, code == k.yes);
        assert_eq!(actual.back, code == k.back);
        assert_eq!(
            actual.step,
            i8::from(code == k.next) - i8::from(code == k.prev)
        );
    }
    for lang in [Language::De, Language::En] {
        let s = Stamp {
            page: Page::Invite(Kind::HighFive, 7),
            device: Device::Keys,
            bindings: b,
            lang,
            can_gesture: true,
        };
        let h = s.hints().unwrap();
        assert_eq!(h.open, key_tag(k.open, lang));
        assert_eq!(h.yes, key_tag(k.yes, lang));
        assert_eq!(h.back, key_tag(k.back, lang));
        let line = &s.letter().lines[3];
        assert!(line.contains(&h.yes) && line.contains(&h.back));
    }
}

#[test]
fn remapped_pad_uses_real_back_without_frame_flag_and_cycles_even_with_two_spare_buttons() {
    use ControlAction as A;
    use GamepadButton as B;
    let mut s = ControlSettings::default();
    s.apply(ControlCommand::SetInputMethod(InputMethod::Gamepad))
        .unwrap();
    for (action, button) in [
        (A::Back, B::DPadDown),
        (A::Crouch, B::DPadLeft),
        (A::Interact, B::North),
        (A::OpenJournal, B::East),
    ] {
        rebind(&mut s, action, Physical::Button(button));
    }
    let b = Shortcuts::resolve(&s);
    assert_eq!(b.keys, None);
    let layout = b.pad.unwrap();
    assert_eq!(
        (layout.next, layout.yes, layout.back, layout.prev),
        (B::RightThumb, B::LeftTrigger2, B::DPadDown, None)
    );
    let edge = |button| {
        let mut pad = Gamepad::default();
        pad.digital_mut().press(button);
        controls(
            b,
            &default(),
            &default(),
            Some((&pad, NativePadFrame::default())),
            0.,
        )
    };
    let mut p = Pocket {
        bindings: Some((s.revision(), b)),
        device: Device::Pad,
        ..default()
    };
    for button in [B::North, B::DPadLeft, B::East, B::West] {
        let e = edge(button);
        assert!(!e.open && !e.back && !e.respond && !e.send && e.step == 0);
    }
    let v = ready();
    p.step(v, edge(layout.next));
    p.step(v, edge(layout.next));
    displayed(&mut p, v);
    assert_eq!(
        p.step(v, edge(layout.yes)),
        Some(Choice::Send(Kind::HighFive))
    );
    let invite = View {
        invite: Some(Kind::HighFive),
        invite_id: Some(1),
        ..v
    };
    displayed(&mut p, invite);
    assert_eq!(p.presented.unwrap().hints().unwrap().back, "↓");
    assert_eq!(p.step(invite, edge(B::DPadDown)), Some(Choice::Decline));
    // Two newly independent pre-seat reservations leave no free pair.
    rebind(&mut s, A::FleetGarage, Physical::Button(B::RightThumb));
    rebind(&mut s, A::FleetRecall, Physical::Button(B::LeftTrigger2));
    let unavailable = Shortcuts::resolve(&s);
    assert_eq!(unavailable.pad, None);
    let letter = Stamp {
        bindings: unavailable,
        ..p.presented.unwrap()
    }
    .letter();
    assert!(letter.lines[3].contains("freigeben"));
}

#[test]
fn selected_method_capture_and_native_neutral_gate_cannot_leak_an_old_press() {
    let mut s = ControlSettings::default();
    let mut keys = ButtonInput::default();
    let mut mouse = ButtonInput::default();
    keys.press(KeyCode::Enter);
    mouse.press(MouseButton::Middle);
    s.apply(ControlCommand::SetInputMethod(InputMethod::Gamepad))
        .unwrap();
    let ignored = controls(Shortcuts::resolve(&s), &keys, &mouse, None, -1.);
    assert!(
        !ignored.respond
            && !ignored.open
            && !ignored.send
            && ignored.step == 0
            && ignored.device.is_none()
    );
    s.apply(ControlCommand::SetInputMethod(InputMethod::KeyboardMouse))
        .unwrap();
    let mut pad = Gamepad::default();
    pad.digital_mut().press(GamepadButton::North);
    let sample = NativePadFrame {
        back: true,
        wants_capture: true,
        ..default()
    };
    let ignored = controls(
        Shortcuts::resolve(&s),
        &default(),
        &default(),
        Some((&pad, sample)),
        0.,
    );
    assert!(!ignored.respond && !ignored.back && ignored.device.is_none());
    let mut gate = NativeControlGate::default();
    assert!(!input_ready(&s, Some(&gate)));
    gate.revision = s.revision();
    assert!(input_ready(&s, Some(&gate)));
    gate.invalidate();
    assert!(!input_ready(&s, Some(&gate)));
    s.apply(ControlCommand::BeginCapture {
        action: ControlAction::Jump,
        device: BindingDevice::KeyboardMouse,
    })
    .unwrap();
    assert!(!input_ready(&s, None));
    assert_eq!(Shortcuts::resolve(&s).keys, None);
}

#[test]
fn keyboard_mouse_and_accepted_pad_use_the_same_selector_without_stealing_movement() {
    let v = ready();
    for (open, forward, send, close) in [
        (
            key(KeyCode::KeyP),
            key(KeyCode::ArrowRight),
            key(KeyCode::KeyP),
            key(KeyCode::KeyX),
        ),
        (
            mouse(MouseButton::Middle),
            controls(defaults(), &default(), &default(), None, -1.),
            mouse(MouseButton::Middle),
            mouse(MouseButton::Right),
        ),
        (
            pad(GamepadButton::DPadDown),
            pad(GamepadButton::DPadDown),
            pad(GamepadButton::North),
            pad(GamepadButton::East),
        ),
    ] {
        let mut p = Pocket::default();
        for (i, &kind) in BASIC.iter().enumerate() {
            assert_eq!(p.step(v, open), None);
            for _ in 0..i {
                assert_eq!(p.step(v, forward), None);
            }
            assert_eq!(p.selected, Some(kind));
            displayed(&mut p, v);
            assert_eq!(p.step(v, send), Some(Choice::Send(kind)));
            assert_eq!(p.selected, None);
        }
        p.step(v, open);
        assert_eq!(p.step(v, close), None);
        assert_eq!(p.selected, None);
    }
    let mut p = Pocket::default();
    for edge in [
        key(KeyCode::KeyW),
        key(KeyCode::Space),
        mouse(MouseButton::Left),
        pad(GamepadButton::South),
        pad(GamepadButton::West),
        pad(GamepadButton::DPadRight),
        pad(GamepadButton::DPadUp),
        pad(GamepadButton::RightTrigger2),
        pad(GamepadButton::Select),
    ] {
        assert_eq!(p.step(v, edge), None);
        assert_eq!(p.selected, None);
    }
}

#[test]
fn no_accept_on_arrival_replacement_or_rejoin_and_decline_wins() {
    let mut world = World::new();
    world.init_resource::<Pocket>();
    let mut v = View {
        invite: Some(Kind::HighFive),
        invite_id: Some(71),
        ping: Some(marker()),
        ..ready()
    };
    let yes = key(KeyCode::Enter);
    {
        let mut p = world.resource_mut::<Pocket>();
        assert_eq!(p.step(v, yes), None);
        displayed(&mut p, v);
        assert_eq!(p.step(v, key(KeyCode::KeyP)), None);
        assert_eq!(p.step(v, yes), Some(Choice::Accept));
        v.invite_id = Some(72);
        assert_eq!(p.step(v, mouse(MouseButton::Middle)), None);
        displayed(&mut p, v);
        assert_eq!(
            p.step(v, Edges { back: true, ..yes }),
            Some(Choice::Decline)
        );
        assert_eq!(p.step(v, pad(GamepadButton::East)), Some(Choice::Decline));
        let busy = View {
            can_gesture: false,
            ..v
        };
        assert_eq!(p.step(busy, yes), None);
        displayed(&mut p, busy);
        assert_eq!(p.step(v, yes), None);
        assert_eq!(
            p.step(
                View {
                    peer_ready: false,
                    ..v
                },
                yes
            ),
            None
        );
    }
    clear(&mut world);
    let mut p = world.resource_mut::<Pocket>();
    assert_eq!(p.step(v, pad(GamepadButton::North)), None);
    displayed(&mut p, v);
    assert_eq!(p.step(v, pad(GamepadButton::North)), Some(Choice::Accept));
}

#[test]
fn celebration_needs_a_deliberate_choice_and_an_expired_card_cannot_send_another_action() {
    for k in [Kind::Cheer, Kind::Village, Kind::Discovery] {
        let mut p = Pocket::default();
        let v = View {
            moment: Some(k),
            ..ready()
        };
        let open = key(KeyCode::KeyP);
        assert_eq!(p.step(v, default()), None);
        displayed(&mut p, v);
        assert_eq!(p.step(v, open), None);
        assert_eq!(p.selected, Some(k));
        displayed(&mut p, v);
        assert_eq!(p.step(ready(), open), None);
        p = Pocket::default();
        p.step(v, open);
        displayed(&mut p, v);
        assert_eq!(p.step(v, open), Some(Choice::Send(k)));
        for state in [
            View {
                own_offer: Some(k),
                ..ready()
            },
            View {
                active: true,
                ..ready()
            },
        ] {
            displayed(&mut p, state);
            assert_eq!(
                p.step(state, mouse(MouseButton::Right)),
                Some(Choice::Cancel)
            );
        }
    }
}

#[test]
fn delaying_is_local_and_never_takes_away_an_action_or_an_unrelated_moment() {
    let mut p = Pocket::default();
    let v = View {
        moment: Some(Kind::Cheer),
        ..ready()
    };
    assert_eq!(count(v.moment), BASIC.len());
    displayed(&mut p, v);
    assert_eq!(p.step(v, key(KeyCode::KeyX)), None);
    assert_eq!(p.page(v), Some(Page::Tab));
    p.step(v, pad(GamepadButton::DPadDown));
    assert_eq!(p.selected, Some(Kind::Wave));
    for _ in 0..2 {
        p.step(v, pad(GamepadButton::DPadDown));
    }
    assert_eq!(p.selected, Some(Kind::Cheer));
    p.step(v, pad(GamepadButton::East));
    // The discoverer may still be pointing when the partner acknowledges.
    let find = View {
        moment: Some(Kind::Discovery),
        ..ready()
    };
    p.step(
        View {
            active: true,
            ..find
        },
        default(),
    );
    p.step(find, default());
    assert_eq!(p.page(find), Some(Page::Moment(Kind::Discovery)));
    assert_eq!(count(find.moment), BASIC.len() + 1);
    assert!(matches!(
        p.page(View {
            ping: Some(marker()),
            ..find
        }),
        Some(Page::Pin { .. })
    ));
}

#[test]
fn marker_identity_survives_motion_but_not_ack_replacement_or_owner_swap() {
    let mut p = Pocket::default();
    let pin = |m| View {
        ping: Some(m),
        can_gesture: false,
        ..ready()
    };
    let moving = Marker {
        meters: 3.1,
        bearing: -1.,
        ..marker()
    };
    displayed(&mut p, pin(marker()));
    let ack = mouse(MouseButton::Middle);
    assert_eq!(p.step(pin(Marker { id: 9, ..moving }), ack), None);
    assert_eq!(p.step(pin(moving), ack), Some(Choice::Ack));
    let mine = pin(Marker {
        mine: true,
        ..moving
    });
    assert_eq!(p.step(mine, key(KeyCode::KeyX)), None);
    displayed(&mut p, mine);
    assert_eq!(p.step(mine, key(KeyCode::KeyX)), Some(Choice::Cancel));
    let seen = pin(Marker {
        acknowledged: true,
        ..moving
    });
    displayed(&mut p, seen);
    assert_eq!(p.step(seen, key(KeyCode::Enter)), None);
    for angle in [f32::INFINITY, f32::NAN] {
        assert_eq!(
            Marker {
                bearing: angle,
                ..moving
            }
            .page(),
            None
        );
    }
    for (bearing, expected) in [(0., 0), (90., 2), (-90., 6), (180., 4), (-180., 4)] {
        let m = Marker {
            bearing: f32::to_radians(bearing),
            ..moving
        };
        assert!(matches!(m.page(), Some(Page::Pin { sector, .. }) if sector == expected));
    }
}

#[test]
fn projected_pin_never_covers_reticle_or_fakes_an_offscreen_position() {
    for (w, h) in [(1280., 720.), (2560., 1080.)] {
        let viewport = Vec2::new(w, h);
        let mid = viewport * 0.5;
        let pin = |p| pin_origin(p, viewport, viewport - Vec2::splat(28.), Dock::Letter);
        for invalid in [
            Vec2::NAN,
            Vec2::ZERO,
            viewport,
            mid + Vec2::X * w,
            Vec2::new(110., 110.),
            Vec2::new(mid.x, h - 40.),
        ] {
            assert!(pin(invalid).is_none());
        }
        let reticle = Rect::from_center_size(mid, Vec2::splat(23.));
        for dy in -60..=90 {
            let top = pin(mid + Vec2::Y * dy as f32).unwrap();
            assert!(
                reticle
                    .intersect(Rect::from_corners(top, top + Vec2::splat(PIN)))
                    .is_empty()
            );
        }
    }
}

#[test]
fn fieldbook_cards_stay_in_the_lunex_gap_and_both_locales_explain_disabled_gestures() {
    for (w, h) in [(1280., 720.), (2560., 1080.), (890., 720.), (800., 600.)] {
        let viewport = Vec2::new(w, h);
        let safe = viewport - Vec2::splat(28.);
        for dock in [Dock::Tab, Dock::Letter] {
            let at = dock.origin(viewport, safe);
            let end = at + dock.size();
            assert!(at.y > h / 2. + 12. && end.y <= h - 14.);
            assert!(end.y < h - 113. || at.x >= 272. && end.x <= w - 259.);
        }
    }
    for lang in [Language::De, Language::En] {
        let mut p = Pocket {
            selected: Some(Kind::Wave),
            ..default()
        };
        let v = View {
            can_gesture: false,
            ..ready()
        };
        displayed(&mut p, v);
        let letter = Stamp {
            lang,
            ..p.presented.unwrap()
        }
        .letter();
        assert_eq!(letter.lines[2], hands(lang));
        assert_eq!(p.step(v, key(KeyCode::KeyP)), None);
        p.selected = Some(Kind::Help);
        displayed(&mut p, v);
        assert_eq!(
            p.step(v, key(KeyCode::KeyP)),
            Some(Choice::Send(Kind::Help))
        );
    }
}

#[test]
fn line_up_hint_must_turn_into_a_visible_offer_before_sending() {
    let mut pocket = Pocket {
        selected: Some(Kind::HighFive),
        ..default()
    };
    let mut view = ready();
    for problem in [
        Reason::StepBack,
        Reason::FaceEachOther,
        Reason::TooFar,
        Reason::FreeHands,
    ] {
        view.gap[0] = Some(problem);
        displayed(&mut pocket, view);
        let letter = pocket.presented.unwrap().letter();
        assert_eq!(letter.lines[2], feedback(problem, Language::De).1);
        assert!(!letter.lines[3].contains("Einladen"));
        assert_eq!(pocket.step(view, key(KeyCode::KeyP)), None);
    }
    assert_eq!(pocket.step(ready(), key(KeyCode::KeyP)), None);
    displayed(&mut pocket, ready());
    assert_eq!(
        pocket.step(ready(), key(KeyCode::KeyP)),
        Some(Choice::Send(Kind::HighFive))
    );
}
