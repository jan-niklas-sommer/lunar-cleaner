//! E181 interactive Studio view and native deterministic review route.
#[path = "../src/studio/bindings/mod.rs"]
mod bindings;
#[path = "../src/studio/locale.rs"]
mod locale;
use bevy::{
    app::AppExit,
    asset::{AssetPlugin, LoadState},
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    text::TextLayoutInfo,
    ui::{ComputedNode, InteractionDisabled, UiGlobalTransform},
    window::{PresentMode, PrimaryWindow},
};
use bevy_lunex::prelude::UiLunexPlugins;
use bindings::{model::*, view::*};
use locale::Language;
use std::path::PathBuf;
const KEY: Device = Device::KeyboardMouse;
const PAD: Device = Device::Controller;
fn choices() -> Vec<TokenChoice> {
    let mut list = Vec::new();
    for (code, de, en) in [
        ("KeyM", "M", "M"),
        ("KeyB", "B", "B"),
        ("MouseLeft", "Linke Maustaste", "Left mouse button"),
        ("KeyE", "E", "E"),
        ("KeyG", "G", "G"),
        ("KeyW", "W", "W"),
        ("ArrowUp", "Pfeil ↑", "Arrow ↑"),
        ("ShiftLeft", "Umschalt L", "Left Shift"),
        ("Space", "Leertaste", "Space"),
        ("KeyR", "R", "R"),
        ("KeyF", "F", "F"),
        ("KeyQ", "Q", "Q"),
        ("MouseRight", "Rechte Maustaste", "Right mouse button"),
        ("KeyH", "H", "H"),
        ("KeyT", "T", "T"),
        ("KeyX", "X", "X"),
    ] {
        list.push(TokenChoice::new(KEY, code, de, en));
    }
    for (code, de, en) in [
        ("View", "Ansicht / View", "View"),
        ("Menu", "Menü / Menu", "Menu"),
        ("RT", "RT", "RT"),
        ("East", "B / Kreis", "B / Circle"),
        ("West", "X / Quadrat", "X / Square"),
        ("LStickUp", "L-Stick ↑", "L stick ↑"),
        ("LStickClick", "L-Stick drücken", "L stick click"),
        ("South", "A / Kreuz", "A / Cross"),
        ("DPadUp", "D-Pad ↑", "D-pad ↑"),
        ("DPadDown", "D-Pad ↓", "D-pad ↓"),
        ("RB", "RB / R1", "RB / R1"),
        ("DPadLeft", "D-Pad ←", "D-pad ←"),
        ("DPadRight", "D-Pad →", "D-pad →"),
        ("LB", "LB / L1", "LB / L1"),
    ] {
        list.push(TokenChoice::new(PAD, code, de, en));
    }
    list
}
fn action(
    id: &str,
    title: &str,
    group: &str,
    scope: u64,
    key: &str,
    alt: Option<&str>,
    pad: &str,
) -> SuppliedAction {
    let defaults = [
        [Some(Token::new(KEY, key)), alt.map(|v| Token::new(KEY, v))],
        [Some(Token::new(PAD, pad)), None],
    ];
    SuppliedAction {
        spec: ActionSpec {
            id: id.into(),
            group_key: group.into(),
            label_key: title.into(),
            scope: Scope(scope),
            defaults: defaults.clone(),
            required: [true, true],
        },
        assigned: defaults,
    }
}
/// Keyboard fixture corresponds to actual readable gameplay input sites;
/// controller choices are expressly demonstration tokens, not E121 defaults.
fn supplied() -> Vec<SuppliedAction> {
    let a = "bindings.group.shared";
    let b = "bindings.group.movement";
    vec![
        action("map", "bindings.action.map", a, 3, "KeyM", None, "View"),
        action("shop", "bindings.action.shop", a, 3, "KeyB", None, "Menu"),
        action(
            "tool",
            "bindings.action.tool",
            a,
            1,
            "MouseLeft",
            None,
            "RT",
        ),
        action(
            "interact",
            "bindings.action.interact",
            a,
            3,
            "KeyE",
            None,
            "East",
        ),
        action("build", "bindings.action.build", a, 1, "KeyG", None, "West"),
        action(
            "forward",
            "bindings.action.forward",
            b,
            3,
            "KeyW",
            Some("ArrowUp"),
            "LStickUp",
        ),
        action(
            "sprint",
            "bindings.action.sprint",
            b,
            1,
            "ShiftLeft",
            None,
            "LStickClick",
        ),
        action("jump", "bindings.action.jump", b, 1, "Space", None, "South"),
        action(
            "vehicle_thaw",
            "bindings.action.vehicle_thaw",
            b,
            2,
            "Space",
            None,
            "South",
        ),
        action(
            "ascend",
            "bindings.action.ascend",
            b,
            2,
            "KeyR",
            None,
            "DPadUp",
        ),
        action(
            "descend",
            "bindings.action.descend",
            b,
            2,
            "KeyF",
            None,
            "DPadDown",
        ),
        action("mode", "bindings.action.mode", b, 2, "KeyQ", None, "RB"),
    ]
}
fn slot(action: &str, device: Device, alt: Alternative) -> Slot {
    Slot::new(action, device, alt)
}
fn code(v: &BindingView, a: &str, d: Device, alt: Alternative) -> Option<String> {
    v.editor()
        .current(&slot(a, d, alt))
        .unwrap()
        .map(|t| t.code.clone())
}
fn prime(v: &BindingView, a: &str) -> Option<String> {
    code(v, a, KEY, Alternative::Primary)
}
fn make_view(l: Language) -> BindingView {
    BindingView::new(
        BindingEditor::from_snapshot(181, supplied()).unwrap(),
        choices(),
        l,
    )
    .unwrap()
}

#[derive(Resource)]
struct Review {
    out: PathBuf,
    frames: u32,
    errors: usize,
    seen: Vec<String>,
    requested: Vec<PathBuf>,
    proposal: bool,
}
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let code = args.next().expect("de|en|--self-test");
    if code == "--self-test" {
        for l in [Language::De, Language::En] {
            let mut v = make_view(l);
            assert_eq!(v.editor().actions().len(), 12);
            v.dispatch(Action::Capture(slot("map", KEY, Alternative::Primary)));
            v.dispatch(Action::Pick(Token::new(KEY, "KeyB")));
            assert!(v.editor().pending().unwrap().can_swap);
            v.dispatch(Action::Swap);
            v.dispatch(Action::Confirm);
            assert!(
                matches!(v.take_result(),Some(ResultEvent::Proposal(p)) if p.changes.len()==2&&p.based_on_revision==181)
            );
            v.dispatch(Action::Device(PAD));
            v.dispatch(Action::Capture(slot("map", PAD, Alternative::Secondary)));
            v.dispatch(Action::Pick(Token::new(PAD, "DPadLeft")));
            assert_eq!(v.editor().propose().unwrap().changes.len(), 3);
            v.dispatch(Action::Reset);
            assert_eq!(v.editor().propose().unwrap().changes.len(), 2);
            v.dispatch(Action::Back);
            assert!(v.discard_open());
            v.dispatch(Action::Abort);
            assert!(v.editor().dirty());
            v.dispatch(Action::Back);
            v.dispatch(Action::Discard);
            assert!(!v.editor().dirty());
            assert_eq!(prime(&v, "map").as_deref(), Some("KeyM"));
        }
        println!(
            "E181 CPU: 12 supplied actions, DE/EN label validation, swap/confirm/device/reset/cancel/discard PASS"
        );
        return AppExit::Success;
    }
    let lang = Language::from_code(&code).unwrap();
    let review = args.next();
    let size = args.next().unwrap_or_else(|| "720".into());
    let resolution = if size == "uw" {
        (1680u32, 720u32)
    } else {
        (853u32, 480u32)
    };
    let view = make_view(lang);
    let assets = std::env::current_dir().unwrap().join("assets");
    assert!(assets.join("fonts/FiraSans-Regular.ttf").is_file());
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.020, 0.043, 0.066)))
        .insert_resource(view)
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E181 · native bindings review".into(),
                        resolution: resolution.into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((UiLunexPlugins, BindingViewPlugin))
        .add_systems(Startup, |mut c: Commands| {
            c.spawn(Camera2d);
        })
        .add_systems(PreUpdate, keyboard_adapter.after(InputSystems));
    if let Some(path) = review {
        let out = PathBuf::from(path);
        assert!(out.is_absolute() && out.is_dir() && !out.join("00-start.png").exists());
        app.insert_resource(Review {
            out,
            frames: 0,
            errors: 0,
            seen: Vec::new(),
            requested: Vec::new(),
            proposal: false,
        })
        .add_systems(PreUpdate, scripted.before(InputSystems))
        .add_systems(Last, review_frames);
    }
    app.run()
}
/// Demonstration keyboard adapter reads real native Bevy KeyboardInput; selecting
/// mouse/controller tokens uses the view's supplied choices, not a fictional
/// connected controller. E121's eventual adapter owns physical device mapping.
fn keyboard_adapter(
    mut events: MessageReader<KeyboardInput>,
    mut view: ResMut<BindingView>,
    mut out: MessageWriter<InputCandidate>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed || ev.repeat {
            continue;
        }
        if ev.key_code == KeyCode::Escape {
            view.dispatch(Action::Back);
            continue;
        }
        let Some(s) = view.editor().capture_slot() else {
            continue;
        };
        if s.device != KEY || view.editor().pending().is_some() {
            continue;
        }
        if matches!(
            ev.key_code,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab
        ) {
            continue;
        }
        out.write(InputCandidate(Token::new(
            KEY,
            format!("{:?}", ev.key_code),
        )));
    }
}
fn scripted(
    mut r: ResMut<Review>,
    w: Query<Entity, With<PrimaryWindow>>,
    buttons: Query<(Entity, &Action), Without<InteractionDisabled>>,
    mut focus: ResMut<InputFocus>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    r.frames += 1;
    let f = r.frames;
    let Ok(window) = w.single() else { return };
    let route = [
        (180, Action::Capture(slot("map", KEY, Alternative::Primary))),
        (260, Action::Swap),
        (300, Action::Confirm),
        (340, Action::Device(PAD)),
        (
            380,
            Action::Capture(slot("map", PAD, Alternative::Secondary)),
        ),
        (400, Action::Pick(Token::new(PAD, "DPadLeft"))),
        (440, Action::Reset),
        (480, Action::Back),
        (520, Action::Abort),
        (560, Action::Back),
        (580, Action::Discard),
        (620, Action::Device(KEY)),
        (660, Action::NextPage),
        (700, Action::NextPage),
    ];
    let mut send = |key_code: KeyCode, logical_key: Key, state: ButtonState| {
        keys.write(KeyboardInput {
            key_code,
            logical_key,
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    for (at, wanted) in route {
        if f == at {
            if let Some((entity, _)) = buttons.iter().find(|(_, a)| **a == wanted) {
                focus.set(entity, FocusCause::Navigated);
                println!(
                    "E181 NATIVE ACTIVATE frame={f} action={wanted:?} via focused button / Enter"
                );
                send(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
            } else {
                eprintln!("E181 route unavailable at {f}: {wanted:?}");
                r.errors += 1
            }
        } else if f == at + 1 {
            send(KeyCode::Enter, Key::Enter, ButtonState::Released);
        }
    }
    if f == 215 {
        println!("E181 NATIVE CAPTURE frame={f} key=KeyB");
        send(
            KeyCode::KeyB,
            Key::Character("b".into()),
            ButtonState::Pressed,
        );
    }
    if f == 216 {
        send(
            KeyCode::KeyB,
            Key::Character("b".into()),
            ButtonState::Released,
        );
    }
}
#[allow(clippy::too_many_arguments)]
fn review_frames(
    mut r: ResMut<Review>,
    mut v: ResMut<BindingView>,
    w: Query<&Window, With<PrimaryWindow>>,
    shell: Query<(&ComputedNode, &UiGlobalTransform), With<LayoutShell>>,
    text: Query<(
        &LabelCheck,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: Query<(&ControlCheck, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    server: Res<AssetServer>,
    fonts: Option<Res<Fonts>>,
    mut cmd: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(win) = w.single() else { return };
    let frame = r.frames;
    if frame == 319 {
        r.proposal = matches!(v.take_result(),Some(ResultEvent::Proposal(p)) if p.based_on_revision==181&&p.changes.len()==2);
        if !r.proposal {
            r.errors += 1;
            eprintln!("E181 expected two-change revision-181 proposal missing")
        } else {
            println!(
                "E181 proposal validated: revision=181 changed_slots=2, no application or config write"
            )
        }
    }
    let stage = match frame {
        150 => Some((
            "00-start",
            !v.editor().dirty()
                && prime(&v, "map").as_deref() == Some("KeyM")
                && prime(&v, "shop").as_deref() == Some("KeyB"),
        )),
        199 => Some((
            "01-capturing",
            v.editor().capture_slot() == Some(&slot("map", KEY, Alternative::Primary)),
        )),
        240 => Some((
            "02-conflict",
            v.editor()
                .pending()
                .is_some_and(|c| c.can_swap && c.others.len() == 1 && c.others[0].action == "shop")
                && !v.editor().dirty(),
        )),
        279 => Some((
            "03-swapped",
            v.editor().dirty()
                && prime(&v, "map").as_deref() == Some("KeyB")
                && prime(&v, "shop").as_deref() == Some("KeyM"),
        )),
        359 => Some((
            "04-controller",
            r.proposal && v.editor().active_device() == PAD && v.editor().dirty(),
        )),
        419 => Some((
            "05-controller-edit",
            code(&v, "map", PAD, Alternative::Secondary).as_deref() == Some("DPadLeft")
                && v.editor().propose().is_ok_and(|p| p.changes.len() == 3),
        )),
        459 => Some((
            "06-device-reset",
            code(&v, "map", PAD, Alternative::Secondary).is_none()
                && v.editor().propose().is_ok_and(|p| p.changes.len() == 2),
        )),
        499 => Some(("07-discard-dialog", v.discard_open() && v.editor().dirty())),
        539 => Some((
            "08-discard-canceled",
            !v.discard_open() && v.editor().dirty(),
        )),
        599 => Some((
            "09-discarded",
            !v.editor().dirty() && matches!(v.take_result(), Some(ResultEvent::Discarded)),
        )),
        639 => Some((
            "10-restored-keyboard",
            !v.editor().dirty()
                && prime(&v, "map").as_deref() == Some("KeyM")
                && prime(&v, "shop").as_deref() == Some("KeyB"),
        )),
        679 => Some((
            "11-second-page",
            !v.editor().dirty()
                && code(&v, "forward", KEY, Alternative::Secondary).as_deref() == Some("ArrowUp"),
        )),
        719 => Some((
            "12-third-page",
            !v.editor().dirty() && prime(&v, "mode").as_deref() == Some("KeyQ"),
        )),
        _ => None,
    };
    if let Some((name, state_ok)) = stage {
        let loaded = fonts.as_ref().is_some_and(|f| {
            [&f.body, &f.bold, &f.mono]
                .iter()
                .all(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
        });
        let mut errors = geometry_errors(&shell, &text, &controls, &children, win);
        if !loaded {
            errors.push("fonts not loaded".into())
        }
        if !state_ok {
            errors.push("wrong transaction state".into())
        }
        if name == "11-second-page"
            && !text
                .iter()
                .any(|(t, _, _, _)| t.0.contains("Vorwärts") || t.0.contains("forward"))
        {
            errors.push("next page was not visible".into())
        }
        if name == "12-third-page"
            && !text
                .iter()
                .any(|(t, _, _, _)| t.0.contains("Schwebemodus") || t.0.contains("hover mode"))
        {
            errors.push("third page was not visible".into());
        }
        // Verify user can still reach both fixed footer controls on every list view.
        if !v.discard_open() && v.editor().capture_slot().is_none() {
            let labels = controls
                .iter()
                .map(|(c, _, _, _)| c.0.as_str())
                .collect::<Vec<_>>();
            let back = if v.language() == Language::De {
                "Zurück"
            } else {
                "Back"
            };
            let confirm = if v.language() == Language::De {
                "Bestätigen"
            } else {
                "Confirm"
            };
            if !labels.contains(&back) || !labels.contains(&confirm) {
                errors.push("fixed back/confirm controls missing".into())
            }
        }
        r.errors += errors.len();
        println!(
            "E181 NATIVE stage={name} lang={} physical={}x{} state={} texts={} controls={} errors={}",
            v.language().code(),
            win.physical_width(),
            win.physical_height(),
            state_ok,
            text.iter().count(),
            controls.iter().count(),
            errors.len()
        );
        for e in errors {
            eprintln!("E181 CHECK ERROR {e}");
        }
        let path = r.out.join(format!("{name}.png"));
        cmd.spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.clone()));
        r.requested.push(path);
        r.seen.push(name.into());
    }
    if frame == 780 {
        if r.requested.iter().any(|p| !p.is_file()) || r.seen.len() != 13 {
            r.errors += 1;
            eprintln!("E181 native screenshot(s) missing")
        }
        println!(
            "E181 NATIVE COMPLETE lang={} screens={} errors={} no_persistence=true",
            v.language().code(),
            r.seen.len(),
            r.errors
        );
        exit.write(if r.errors == 0 {
            AppExit::Success
        } else {
            AppExit::error()
        });
    }
}
