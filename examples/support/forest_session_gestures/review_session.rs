//! An opt-in real negotiation rendered through the ordinary native owners.
//! Only the Host is drawn. The Guest is the same CPU endpoint as the test.
use super::*;
use crate::native_visuals::remote_player;
use bevy::{
    app::AppExit,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

#[derive(Resource)]
struct Round {
    guest: Session,
    camera: Entity,
    image: Handle<Image>,
    dir: PathBuf,
    frame: usize,
    start: Option<usize>,
    waiting: bool,
    shot: usize,
}

#[test]
#[ignore = "offscreen V10, set FOREST_GESTURE_REVIEW to a new directory"]
fn connected_high_five_through_original_presenters() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let dir =
                PathBuf::from(std::env::var_os("FOREST_GESTURE_REVIEW").expect("output directory"));
            std::fs::create_dir_all(&dir).unwrap();
            assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
            let (mut app, camera, image) = review::stage(1280, 720);
            review_hud::add_book(&mut app, 1280, 720, Language::De);
            let guest = Two::join(app.world_mut());
            app.world_mut().entity_mut(camera).insert(GlobalCamera);
            app.init_resource::<native_swim::SwimScene>()
                .insert_resource(Round {
                    guest,
                    camera,
                    image,
                    dir,
                    frame: 0,
                    start: None,
                    waiting: false,
                    shot: 0,
                });
            remote_player::install(&mut app);
            app.add_systems(
                Update,
                (
                    simulate
                        .before(cozy_hud::FieldHudContentSet)
                        .before(remote_player::present)
                        .before(native_swim::present),
                    native_swim::present,
                    native_swim::present_partner
                        .after(remote_player::present)
                        .after(native_swim::present),
                    posing::present
                        .after(held_tools::present)
                        .after(native_swim::present),
                    photograph.after(posing::present).after(fieldbook::draw),
                ),
            );
            assert!(matches!(app.run(), AppExit::Success));
        })
        .unwrap()
        .join()
        .unwrap();
}

fn simulate(w: &mut World, mut state: Local<Option<ContactState>>) {
    use KeyCode::*;
    w.resource_scope(|w, mut round: Mut<Round>| {
        round.frame += 1;
        assert!(
            round.frame < 520,
            "capture stalled at {} with Host {:?} and Guest {:?}",
            round.shot,
            w.resource::<Pocket>().presented.map(|s| s.page),
            round.guest.page(),
        );
        let query = state.get_or_insert_with(|| SystemState::new(w));
        let page = w.resource::<Pocket>().presented.map(|s| s.page);
        if round.start.is_none()
            && page == Some(Page::Tab)
            && round.guest.page() == Some(Page::Tab)
            && round.guest.sees_unarmed_host()
            && round
                .guest
                .w
                .resource::<Pocket>()
                .view
                .is_some_and(|v| v.can_gesture)
            && w.resource::<Pocket>().view.is_some_and(|v| v.can_gesture)
            && w.resource::<Gestures>()
                .party
                .as_ref()
                .is_some_and(|p| p.grips_loaded)
            && w.resource::<Presentation>().active.is_some()
            && round.frame > 32
        {
            round.start = Some(round.frame);
        }
        let since = round.start.map(|f| round.frame - f);
        let guest_key = match since {
            Some(3 | 5) => Some(KeyP),
            Some(4) => Some(ArrowRight),
            _ => None,
        };
        let host_key = match (round.shot, page, round.waiting) {
            (2, Some(Page::Invite(Kind::HighFive, _)), false) => Some(Enter),
            (3, Some(Page::Active), false) => Some(KeyX),
            _ => None,
        };
        Session::advance(w, query, host_key, true);
        round.guest.frame(guest_key);
        if since == Some(4) {
            assert_eq!(
                round.guest.page(),
                Some(Page::Browse(Kind::HighFive, None, None)),
                "aligned, free hands before the guest presses send"
            );
        }
        let play = w.resource::<NativeSessionPlay>();
        let sight = play.controls.presentation_camera(&play.bridge).unwrap();
        let f = w.resource::<Pilot>().frame;
        *w.get_mut::<Transform>(round.camera).unwrap() =
            Transform::from_translation(f.body_to_local(sight.origin_body).as_vec3()).looking_to(
                f.vector_to_local(sight.forward).as_vec3(),
                f.vector_to_local(sight.up).as_vec3(),
            );
    });
}

fn photograph(w: &mut World) {
    w.resource_scope(|w, mut r: Mut<Round>| {
        if r.waiting || r.start.is_none() {
            return;
        }
        let Some(p) = w.resource::<Gestures>().party.as_ref() else {
            return;
        };
        let page = w.resource::<Pocket>().presented.map(|s| s.page);
        let name = match (r.shot, page) {
            (0, Some(Page::Tab)) => "00-rest",
            (1, Some(Page::Invite(Kind::HighFive, _))) => "01-invite",
            (2, Some(Page::Active))
                if p.read.pair.is_some_and(|pair| {
                    pair.playing
                        && pair
                            .span
                            .phase(p.phase)
                            .is_some_and(|t| (motion::CLAP_PHASE..=motion::RELEASE).contains(&t))
                }) =>
            {
                "02-contact"
            }
            (3, Some(Page::Reply(Reason::Ended))) => "03-withdraw",
            (4, _) => {
                w.write_message(AppExit::Success);
                return;
            }
            _ => return,
        };
        let resident = w.resource::<Presentation>().active.unwrap();
        let body = w.get::<AvatarReady>(resident.root).unwrap();
        assert!(body.arms.is_some());
        // The guest raises the left hand. The other shoulder must remain
        // on its normal pose, also during invitation and withdrawal.
        for shoulder in &body.joints[1..=2] {
            let joint = w.get::<Name>(shoulder.entity).unwrap().as_str();
            let now = w.get::<Transform>(shoulder.entity).unwrap().rotation;
            assert_eq!(
                now.dot(shoulder.rotation).abs() < 0.99,
                r.shot == 2 && joint == "Joint_Shoulder_L",
                "{joint} on {name}"
            );
        }
        if r.shot == 2 {
            assert_eq!(
                p.sound.contact,
                p.read.pair.unwrap().span.id,
                "both gloves loaded"
            );
        }
        let output = r.dir.join(format!("{name}.png"));
        r.waiting = true;
        w.spawn(Screenshot::image(r.image.clone())).observe(
            move |ev: On<ScreenshotCaptured>, mut r: ResMut<Round>| {
                ev.image
                    .clone()
                    .try_into_dynamic()
                    .unwrap()
                    .to_rgb8()
                    .save(&output)
                    .unwrap();
                r.shot += 1;
                r.waiting = false;
            },
        );
    });
}
