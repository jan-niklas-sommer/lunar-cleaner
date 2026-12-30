//! Explicit opt-in; production field HUD and gestures over the GLB fixture.
//! No player profile, language preference, real-world input or audio device.
use super::*;
use crate::{
    cozy_hud::{DeviceView, FieldHudPlugin, HudSnapshot, HudViewport},
    locale::Language,
};
use bevy_lunex::prelude::UiLunexPlugins;

fn fixture(w: &mut World) {
    let subject = w.resource::<review::Review>().subject();
    let mut view = fieldbook::View {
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
    };
    match subject {
        Some("rest") => {
            view.invite = Some(Kind::HighFive);
            view.invite_id = Some(19);
        }
        Some("point" | "first-point") => {
            let Some((screen, meters, bearing)) = w.resource::<review::Review>().aim(w) else {
                return;
            };
            view.ping = Some(fieldbook::Marker {
                id: 20,
                kind: Kind::Help,
                mine: false,
                acknowledged: false,
                meters,
                bearing,
                screen: Some(screen),
            });
        }
        Some(
            "lift" | "five" | "contact" | "ego" | "guest-five" | "oblique-five" | "release"
            | "first-wave" | "first-cheer",
        ) => view.active = true,
        Some("cheer") => view.moment = Some(Kind::Cheer),
        Some("village") => view.moment = Some(Kind::Village),
        Some("find") => view.moment = Some(Kind::Discovery),
        _ => {}
    }
    if subject == Some("selector") {
        fieldbook::review_selection(w, view);
    } else {
        fieldbook::update(w, Some(view));
    }
}

#[test]
#[ignore = "off-screen GPU inspection, set FOREST_GESTURE_REVIEW to a new directory"]
fn original_fieldbook_and_rigs() {
    let path = PathBuf::from(std::env::var_os("FOREST_GESTURE_REVIEW").expect("output directory"));
    let wide = std::env::var_os("FOREST_GESTURE_WIDE").is_some();
    let (width, height) = if wide { (2560, 1080) } else { (1280, 720) };
    let locale = if wide { Language::En } else { Language::De };
    let status = review::run(path, false, width, height, |app| {
        add_book(app, width, height, locale);
        app.add_systems(Update, fixture.before(cozy_hud::FieldHudContentSet));
    });
    assert!(matches!(status, bevy::app::AppExit::Success));
}

pub(super) fn add_book(app: &mut App, width: u32, height: u32, locale: Language) {
    app.add_plugins((UiLunexPlugins, FieldHudPlugin))
        .insert_resource(HudViewport(Vec2::new(width as f32, height as f32)))
        .insert_resource(HudSnapshot {
            active: true,
            reticle: true,
            device: Some(DeviceView {
                category: locale.text("WERKZEUG", "TOOL").into(),
                name: locale.text("Atem", "Breath").into(),
                icon: "studio/cozy/icons/equipment/raster/atem-48.png".into(),
                meter: None,
            }),
            ..default()
        })
        .insert_resource(cozy_menu::ForestBookLanguage(locale))
        .init_resource::<native_interface::NativeMapFrame>()
        .init_resource::<ControlSettings>();
    fieldbook::install(app);
}
