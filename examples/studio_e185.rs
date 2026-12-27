//! E185 native art sample: fixture snapshots, real focus traversal, no real awards.
#[path = "../src/studio/badges/mod.rs"]
mod badges;
#[path = "../src/studio/locale.rs"]
mod locale;
use badges::{art::ArtManifest, model::*, view::*};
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
    ui::{ComputedNode, UiGlobalTransform},
    window::{PresentMode, PrimaryWindow},
};
use bevy_lunex::prelude::UiLunexPlugins;
use locale::Language;
use std::path::PathBuf;
#[derive(Resource)]
struct Review {
    out: PathBuf,
    frames: u32,
    errors: usize,
    seen: Vec<String>,
    requested: Vec<PathBuf>,
    last_unchanged: bool,
}
fn snapshot(revision: u64, all: Option<BadgeState>, disabled: bool) -> Snapshot {
    let mixed = [
        BadgeState::Earned,
        BadgeState::Started,
        BadgeState::Earned,
        BadgeState::Locked,
        BadgeState::Started,
        BadgeState::Locked,
        BadgeState::Locked,
    ];
    Snapshot {
        revision,
        entries: Art::ALL
            .into_iter()
            .enumerate()
            .map(|(i, art)| Entry {
                art,
                state: all.unwrap_or(mixed[i]),
                detail: Some(LocalText::new(
                    "Adapter-Beispielzustand, keine Vergabe.",
                    "Adapter demonstration state; no award.",
                )),
            })
            .collect(),
        eligibility: if disabled {
            Eligibility::Disabled(LocalText::new(
                "Beispiel: In diesem Modus wird kein Fortschritt vergeben.",
                "Example: no progress is awarded in this mode.",
            ))
        } else {
            Eligibility::Eligible
        },
    }
}
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let code = args.next().expect("de|en|--self-test");
    let assets = std::env::current_dir().unwrap().join("assets");
    if code == "--self-test" {
        let m = ArtManifest::load().expect("manifest");
        for a in Art::ALL {
            for st in BadgeState::ALL {
                assert!(assets.join(m.artwork(a).svg(st)).is_file());
                for &size in &m.sizes {
                    assert!(assets.join(m.artwork(a).raster(st, size)).is_file());
                }
            }
        }
        for l in [Language::De, Language::En] {
            let mut v =
                GalleryView::new(Gallery::new(snapshot(1, None, false)).unwrap(), l).unwrap();
            v.deliver(snapshot(2, Some(BadgeState::Locked), false))
                .unwrap();
            v.deliver(snapshot(3, Some(BadgeState::Started), false))
                .unwrap();
            v.deliver(snapshot(4, Some(BadgeState::Earned), false))
                .unwrap();
            v.deliver(snapshot(5, None, true)).unwrap();
            assert_eq!(v.gallery().snapshot().revision, 5);
            assert!(
                v.gallery()
                    .snapshot()
                    .entries
                    .iter()
                    .filter(|e| e.state != BadgeState::Earned)
                    .all(|e| v.gallery().shown_state(e) == BadgeState::Locked)
            );
        }
        println!(
            "E185 CPU PASS: 7 motifs / 21 SVG / 84 PNG / valid manifest and DE-EN catalog; delivery fixtures only"
        );
        return AppExit::Success;
    }
    let lang = Language::from_code(&code).unwrap();
    let review = args.next().map(PathBuf::from);
    let size = args.next().unwrap_or_else(|| "720".into());
    let resolution = if size == "uw" {
        (1680u32, 720u32)
    } else {
        (853u32, 480u32)
    };
    let mut app = App::new();
    app.insert_resource(
        GalleryView::new(Gallery::new(snapshot(1, None, false)).unwrap(), lang).unwrap(),
    )
    .insert_resource(ClearColor(Color::srgb(0.020, 0.043, 0.066)))
    .add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: assets.to_string_lossy().into_owned(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "E185 / studio artwork fixture".into(),
                    resolution: resolution.into(),
                    present_mode: PresentMode::AutoVsync,
                    ..default()
                }),
                ..default()
            }),
    )
    .add_plugins((UiLunexPlugins, BadgeGalleryPlugin))
    .add_systems(Startup, |mut c: Commands| {
        c.spawn(Camera2d);
    })
    .add_systems(PreUpdate, manual.after(InputSystems));
    if let Some(out) = review {
        assert!(out.is_absolute() && out.is_dir() && !out.join("00-mixed.png").exists());
        app.insert_resource(Review {
            out,
            frames: 0,
            errors: 0,
            seen: vec![],
            requested: vec![],
            last_unchanged: false,
        })
        .add_systems(PreUpdate, scripted.before(InputSystems))
        .add_systems(Last, review_frames);
    }
    app.run()
}
fn manual(mut input: MessageReader<KeyboardInput>, mut v: ResMut<GalleryView>) {
    for e in input.read() {
        if e.state != ButtonState::Pressed || e.repeat {
            continue;
        }
        let fixture = match e.key_code {
            KeyCode::Digit1 => Some(snapshot(1, None, false)),
            KeyCode::Digit2 => Some(snapshot(2, Some(BadgeState::Locked), false)),
            KeyCode::Digit3 => Some(snapshot(3, Some(BadgeState::Started), false)),
            KeyCode::Digit4 => Some(snapshot(4, Some(BadgeState::Earned), false)),
            KeyCode::Digit5 => Some(snapshot(5, None, true)),
            _ => None,
        };
        if let Some(s) = fixture {
            println!("E185 manual fixture revision={}", s.revision);
            v.deliver(s).expect("valid demo delivery");
        }
    }
}
fn scripted(
    mut r: ResMut<Review>,
    mut v: ResMut<GalleryView>,
    w: Query<Entity, With<PrimaryWindow>>,
    cards: Query<(Entity, &BadgeCard)>,
    mut focus: ResMut<InputFocus>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    r.frames += 1;
    let f = r.frames;
    let Ok(window) = w.single() else { return };
    let delivered = match f {
        350 => Some(snapshot(2, Some(BadgeState::Locked), false)),
        445 => Some(snapshot(3, Some(BadgeState::Started), false)),
        535 => Some(snapshot(4, Some(BadgeState::Earned), false)),
        625 | 690 => Some(snapshot(5, None, true)),
        _ => None,
    };
    if let Some(s) = delivered {
        let before = v.gallery().snapshot().clone();
        let selected = v.gallery().selected();
        let rev = s.revision;
        v.deliver(s).expect("valid demo delivery");
        println!("E185 native delivered fixture revision={rev}");
        if f == 690 {
            r.last_unchanged =
                v.gallery().snapshot() == &before && v.gallery().selected() == selected;
        }
    }
    let mut send = |code: KeyCode, logical: Key, state: ButtonState| {
        keys.write(KeyboardInput {
            key_code: code,
            logical_key: logical,
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    if f == 150 {
        if let Some((e, _)) = cards.iter().find(|(_, c)| c.art == Art::Breath) {
            focus.set(e, FocusCause::Navigated);
        } else {
            r.errors += 1;
        }
    }
    for at in [150, 240, 250, 260, 270] {
        if f == at {
            println!("E185 NATIVE TAB frame={f}");
            send(KeyCode::Tab, Key::Tab, ButtonState::Pressed);
        } else if f == at + 1 {
            send(KeyCode::Tab, Key::Tab, ButtonState::Released);
        }
    }
    for (at, explicit) in [
        (195, None),
        (310, None),
        (400, Some(Art::Breath)),
        (490, Some(Art::Orbit)),
        (580, Some(Art::Breath)),
        (645, Some(Art::Research)),
    ] {
        if f == at {
            if let Some(want) = explicit {
                if let Some((e, _)) = cards.iter().find(|(_, c)| c.art == want) {
                    focus.set(e, FocusCause::Navigated);
                } else {
                    r.errors += 1;
                }
            }
            let art = cards
                .iter()
                .find(|(e, _)| focus.get() == Some(*e))
                .map(|(_, c)| c.art);
            println!("E185 NATIVE ACTIVATE frame={f} focused={art:?}");
            send(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
        } else if f == at + 1 {
            send(KeyCode::Enter, Key::Enter, ButtonState::Released);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn review_frames(
    mut r: ResMut<Review>,
    v: Res<GalleryView>,
    w: Query<&Window, With<PrimaryWindow>>,
    shell: Query<(&ComputedNode, &UiGlobalTransform), With<GalleryShell>>,
    text: Query<(
        &GalleryText,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: Query<(&BadgeCard, &ComputedNode, &UiGlobalTransform, &Children)>,
    children: Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    smalls: Query<(&SmallArt, &ComputedNode)>,
    details: Query<&SelectedDetail>,
    focus: Res<InputFocus>,
    cards: Query<(Entity, &BadgeCard)>,
    a: Option<Res<GalleryAssets>>,
    server: Res<AssetServer>,
    mut c: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(win) = w.single() else { return };
    let frame = r.frames;
    let selected = v.gallery().selected();
    let actual_focus = cards
        .iter()
        .find(|(e, _)| focus.get() == Some(*e))
        .map(|(_, c)| c.art);
    let rev = v.gallery().snapshot().revision;
    let stage = match frame {
        130 => Some(("00-mixed", Art::Breath, None, 1)),
        175 => Some(("01-focus-next", Art::Breath, Some(Art::Crystal), 1)),
        220 => Some(("02-selected-crystal", Art::Crystal, Some(Art::Crystal), 1)),
        290 => Some(("03-focus-orbit", Art::Crystal, Some(Art::Orbit), 1)),
        330 => Some(("04-selected-orbit", Art::Orbit, Some(Art::Orbit), 1)),
        380 => Some(("05-locked-orbit", Art::Orbit, Some(Art::Orbit), 2)),
        425 => Some(("06-locked-breath", Art::Breath, Some(Art::Breath), 2)),
        470 => Some(("07-started-breath", Art::Breath, Some(Art::Breath), 3)),
        515 => Some(("08-started-orbit", Art::Orbit, Some(Art::Orbit), 3)),
        560 => Some(("09-earned-orbit", Art::Orbit, Some(Art::Orbit), 4)),
        605 => Some(("10-earned-breath", Art::Breath, Some(Art::Breath), 4)),
        670 => Some(("11-disabled", Art::Research, Some(Art::Research), 5)),
        710 => Some(("12-idempotent", Art::Research, Some(Art::Research), 5)),
        _ => None,
    };
    if let Some((name, wanted, wanted_focus, wanted_rev)) = stage {
        let mut errors = geometry_errors(&shell, &text, &controls, &children, &smalls, win, 7);
        let ready = a.as_ref().is_some_and(|a| {
            a.images.len() == 84
                && a.images
                    .values()
                    .all(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
                && [&a.body, &a.bold, &a.mono]
                    .iter()
                    .all(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
        });
        if !ready {
            errors.push("all source raster/font handles not ready".into());
        }
        let expected = match wanted_rev {
            2 => snapshot(2, Some(BadgeState::Locked), false),
            3 => snapshot(3, Some(BadgeState::Started), false),
            4 => snapshot(4, Some(BadgeState::Earned), false),
            5 => snapshot(5, None, true),
            _ => snapshot(1, None, false),
        };
        let state_ok = selected == wanted
            && (wanted_focus.is_none() || actual_focus == wanted_focus)
            && rev == wanted_rev
            && v.gallery().snapshot() == &expected
            && details.single().is_ok_and(|d| d.0 == selected);
        if !state_ok {
            errors.push(format!("wrong fixture/selection/focus: selected={selected:?} focus={actual_focus:?} rev={rev}"));
        }
        for (_, card) in &cards {
            if let Some(entry) = expected.entries.iter().find(|e| e.art == card.art) {
                if card.displayed != v.gallery().shown_state(entry) {
                    errors.push("incorrect visual state".into());
                }
            } else {
                errors.push("unrecognized card".into());
            }
        }
        if name == "11-disabled"
            && (text.iter().any(|(t, _, _, _)| {
                t.0.contains("Adapter-Beispielzustand")
                    || t.0.contains("Adapter demonstration state")
            }) || !v.gallery().unavailable(v.gallery().selected_entry()))
        {
            errors.push("disabled mode displays live progress".into());
        }
        if name == "12-idempotent" && !r.last_unchanged {
            errors.push("redelivery changed fixture or selected art".into());
        }
        r.errors += errors.len();
        println!(
            "E185 NATIVE stage={name} lang={} physical={}x{} state={} focus={actual_focus:?} selected={selected:?} cards={} small_sizes={} loaded={} errors={}",
            v.language().code(),
            win.physical_width(),
            win.physical_height(),
            state_ok,
            controls.iter().count(),
            smalls.iter().count(),
            ready,
            errors.len()
        );
        for e in errors {
            eprintln!("E185 CHECK ERROR {e}");
        }
        let file = r.out.join(format!("{name}.png"));
        c.spawn(Screenshot::primary_window())
            .observe(save_to_disk(file.clone()));
        r.requested.push(file);
        r.seen.push(name.into());
    }
    if frame == 750 {
        if r.requested.iter().any(|p| !p.is_file()) || r.seen.len() != 13 {
            r.errors += 1;
        }
        println!(
            "E185 NATIVE COMPLETE lang={} screens={} errors={} no_awards=true",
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
