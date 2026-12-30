//! Real fieldbook roles and asset-loading path, without a GPU, desktop
//! events or access to personal saves. Only the test process sees the env.
use super::*;
use crate::{
    cozy_menu::{self as book, FieldIntent, ForestBookIntent},
    native_book::NativeBookController,
};
use bevy::{
    asset::AssetPlugin,
    image::{CompressedImageFormats, ImageLoader},
    text::FontLoader,
};

// Both Fieldbook revisions run the same real menu test. The additional
// Paged Ground parameter on E289 must stay off in this non-HD foot profile.
// This adapter is test-only. Once E289 is the baseline, the long form alone
// suffices. There is only one controller and one path through book_intents.
type Opened = Result<NativeBookController, String>;
trait FootProfile<Paging> {
    fn open_foot(self, dir: DVec3, heading: DVec3, frame: LocalFrame) -> Opened;
}

macro_rules! foot_profile {
    ($version:ty $(, $option:ty = $off:expr)?) => {
        impl<F> FootProfile<$version> for F
        where F: FnOnce(&Path, DVec3, DVec3, LocalFrame,
            Option<crate::preview_world_support::NormalHomebasePlan>,
            bool, bool, bool, bool, bool, bool, bool, bool, bool $(, $option)?) -> Opened,
        {
            fn open_foot(self, dir:DVec3, heading:DVec3, frame:LocalFrame) -> Opened {
                self(&crate::fixture_asset_root(), dir, heading, frame, None,
                    false, false, true, false, false, false, false, false, false $(, $off)?)
            }
        }
    };
}

foot_profile!(());
foot_profile!(bool, bool = false);

fn controller(dir: DVec3, heading: DVec3, frame: LocalFrame) -> Opened {
    NativeBookController::configured.open_foot(dir, heading, frame)
}

fn menu_session(ticket: &Path, host: bool) -> Session {
    // Same registered menu setup, typed intents and private-file handoff
    // as native play. Skip layout and drawing on this CPU path.
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: crate::fixture_asset_root().to_str().unwrap().to_owned(),
            ..default()
        },
    ))
    .init_asset::<Image>()
    .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
    .init_asset::<Font>()
    .init_asset_loader::<FontLoader>()
    .add_plugins(book::FieldbookPlugin);
    app.finish();
    app.cleanup();
    let w = app.world_mut();
    w.run_schedule(Startup);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !w
        .resource::<book::Art>()
        .loaded(w.resource::<AssetServer>())
    {
        assert!(Instant::now() < deadline, "fieldbook assets not ready");
        w.run_schedule(First);
        w.run_schedule(PreUpdate);
        std::thread::sleep(Duration::from_millis(4));
    }
    let source = crate::native_product::world_source().unwrap();
    let dir = source.start;
    let heading = crate::tangent(source.home.direction, dir);
    let frame = LocalFrame::from_radial(source.terrain.ground_position(dir).unwrap(), dir).unwrap();
    w.insert_resource(WorldView {
        terrain: source.terrain.clone(),
        layout: source.layout.clone(),
        support: WorldSupport::default(),
        center: Some(dir),
        entities: vec![],
        villages: vec![],
        woody: vec![],
    });

    w.insert_resource(controller(dir, heading, frame).unwrap());
    if host {
        w.resource_mut::<book::FieldState>()
            .present(book::Page::Host, "");
        w.write_message(FieldIntent::Host { port: 0 });
    } else {
        w.resource_mut::<book::FieldState>()
            .present(book::Page::Invite, "");
        w.write_message(ForestBookIntent::JoinPrivateFile {
            path: ticket.to_str().unwrap().to_owned(),
        });
    }
    w.run_system_cached(native_book::book_intents).unwrap();
    let play = w.remove_resource::<NativeSessionPlay>().unwrap_or_else(|| {
        panic!(
            "fieldbook startup failed: {}",
            w.resource::<book::FieldState>().notice
        )
    });
    assert_eq!(
        play.bridge.role(),
        if host {
            SessionRole::Host
        } else {
            SessionRole::Guest
        }
    );
    assert_eq!(w.resource::<book::FieldState>().is_hidden(), host);
    w.remove_resource::<NativeBookController>().unwrap();
    let mut world = World::new();
    let owner = w.remove_resource::<ExtendedSessionOwner>();
    assert_eq!(owner.is_some(), host);
    if let Some(owner) = owner {
        assert!(
            owner.fleet_profile().is_none()
                && owner.industry().is_none()
                && !owner.robot_power_enabled()
        );
        world.insert_resource(owner);
    }
    Session::attach_running(
        &mut world,
        play,
        &source.terrain,
        &source.layout,
        WorldSupport::default(),
        dir,
        heading,
    );
    let query = SystemState::new(&mut world);
    Session { w: world, query }
}

// Separate processes. Only the private invitation crosses their menu boundary.
// All subsequent synchronisation is via ordinary authenticated player actions.
fn round(ticket: &Path, host: bool) {
    use KeyCode::*;
    let mut s = menu_session(ticket, host);
    let deadline = Instant::now() + Duration::from_secs(60);
    let wait = |s: &mut Session, label: &str, ready: fn(&Session) -> bool| {
        while !ready(s) {
            assert!(
                Instant::now() < deadline,
                "timeout on {label}, page {:?}",
                s.page()
            );
            network_frame(|| s.frame(None));
        }
    };
    if host {
        wait(&mut s, "guest wave", |s| {
            s.page() == Some(Page::Tab)
                && s.party()
                    .is_some_and(|p| p.read.solos[1].is_some_and(|a| a.point.is_none()))
        });
        // Reply with the actual location. An acknowledgement ending this
        // round must come back from the guest on the same connection.
        for key in [KeyP, ArrowRight, ArrowRight, ArrowRight, KeyP] {
            network_frame(|| s.frame(Some(key)));
        }
        wait(&mut s, "seen by guest", |s| {
            s.party()
                .is_some_and(|p| p.read.markers[0].is_some_and(|m| m.acknowledged))
        });
        wait(&mut s, "guest leaves", |s| {
            s.party().is_none() && s.page().is_none()
        });
    } else {
        assert!(std::env::var_os("FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT").is_none());
        wait(&mut s, "V13 at original spawn", |s| {
            s.sees_unarmed_host() && s.page() == Some(Page::Tab)
        });
        for _ in 0..2 {
            network_frame(|| s.frame(Some(KeyP)));
        }
        wait(&mut s, "host meeting point", |s| {
            matches!(
                s.page(),
                Some(Page::Pin {
                    mine: false,
                    seen: false,
                    kind: Kind::Meet,
                    ..
                })
            )
        });
        network_frame(|| s.frame(Some(Enter)));
        wait(&mut s, "ack confirmed", |s| {
            s.party()
                .is_some_and(|p| p.read.markers[0].is_some_and(|m| m.acknowledged))
        });
    }
}

#[test]
fn compact_on_foot_opens_from_the_current_pack_and_never_admits_a_fleet() {
    const CASE: &str = "FOREST_GESTURE_PROFILE_CASE";
    if let Ok(case) = std::env::var(CASE) {
        if matches!(case.as_str(), "host" | "guest") {
            round(
                Path::new(&std::env::var_os("FOREST_GESTURE_TEST_TICKET").unwrap()),
                case == "host",
            );
            return;
        }
        let frame = LocalFrame::from_radial(DVec3::Y * RADIUS, DVec3::Y).unwrap();
        let result = controller(DVec3::Y, DVec3::Z, frame);
        assert!(result.err().is_some_and(|e| e.contains("E288")), "{case}");
        return;
    }
    let home = std::env::temp_dir().join(format!(
        "forest-pair-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&home).unwrap();
    struct Private(std::path::PathBuf);
    impl Drop for Private {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join("invite.txt"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let _guard = Private(home.clone());
    let host = home.join(format!(
        "host.{}",
        global_extended_checkpoint::COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION
    ));
    let ticket = home.join("invite.txt");
    let command = |case: &str| {
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("FOREST_")
            {
                cmd.env_remove(key);
            }
        }
        cmd.arg("session_tests::entry::compact_on_foot_opens_from_the_current_pack")
            .env(CASE, case)
            .env("FOREST_GESTURE_TEST_TICKET", &ticket)
            .env("FOREST_ASSET_ROOT", crate::fixture_asset_root())
            .env("RUST_MIN_STACK", "33554432")
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &home)
            .env("FOREST_FIELDBOOK_EXTENDED", "1")
            .env("FOREST_FIELDBOOK_CONFIGURED_HEAT", "1")
            .env(
                "FOREST_FIELDBOOK_INDUSTRY",
                if case == "industry" { "1" } else { "0" },
            )
            .env("FOREST_FIELDBOOK_GUEST_CONFIGURED_V10", "1")
            .env("FOREST_FIELDBOOK_HOST_BREATH_V11", "1")
            .env("FOREST_FIELDBOOK_HOST_TOOLS_V13", "1");
        match case {
            "host" => {
                cmd.env("FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT", &host)
                    .env("FOREST_BOOK_TICKET_OUT", &ticket);
            }
            "solo" => {
                cmd.env(
                    "FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT",
                    home.join("unused"),
                );
            }
            "fleet" => {
                cmd.env("FOREST_FIELDBOOK_HOST_FLEET", "1");
            }
            "power" => {
                cmd.env("FOREST_FIELDBOOK_ROBOT_POWER", "1");
            }
            _ => {}
        }
        cmd
    };
    let check = |case: &str, output: std::process::Output| {
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{case}: {text} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!host.exists(), "opening a room must not save");
    };
    for case in ["solo", "fleet", "industry", "power"] {
        check(case, command(case).output().unwrap());
    }
    let mut start = command("host");
    let server = std::thread::spawn(move || start.output().unwrap());
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ticket.is_file() && !server.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
    }
    let guest = ticket.is_file().then(|| command("guest").output());
    let response = server.join().unwrap();
    if let Some(result) = guest {
        check("guest", result.unwrap());
    }
    check("host", response);
    assert!(ticket.is_file());
}
