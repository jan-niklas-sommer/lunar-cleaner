//! E191 production version provenance and explicit offline E187 report adapter.
//! No state replication, save-file access, raw logs, connection details, screenshots or upload.
use crate::{
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    preferences::{LocalLanguage, Preferences},
    session::{GameState, LocalPlayer, Players, Role, SnapshotEpoch},
    studio::{
        StudioInputs,
        metrics::MetricsSnapshot,
        report::{
            self, BuildId, NumericMetrics, ReportSession, Scene, ViewClass, ViewStamp,
            ui::{ReportLanguage, ReportPanel, ReportUiPlugin, ReportUiSet},
        },
    },
    world_origin::MainCamera,
};
use bevy::{input_focus::InputFocus, prelude::*};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const COMMIT: &str = env!("EISPLANET_SOURCE_COMMIT");
const CLEAN: &str = env!("EISPLANET_SOURCE_CLEAN");
static NEXT_REPORT: AtomicU64 = AtomicU64::new(0);

fn version_with_state(version: &str, clean: bool) -> String {
    if clean {
        version.into()
    } else if version.contains('+') {
        format!("{version}.dirty")
    } else {
        format!("{version}+dirty")
    }
}
fn build_id_from(version: &str, commit: &str, clean: bool) -> Option<BuildId> {
    BuildId::new(&version_with_state(version, clean), commit).ok()
}
pub fn build_id() -> Option<BuildId> {
    build_id_from(VERSION, COMMIT, CLEAN == "yes")
}
pub fn build_label() -> String {
    if let Some(id) = build_id() {
        format!("v{} / {}", id.version(), &id.commit()[..12])
    } else {
        format!("v{VERSION} / Build-ID ?")
    }
}

/// The ordinary menu is the only opener. No hotkey grabs the gameplay camera.
#[derive(Resource, Default)]
pub struct ReportControl {
    pub requested: bool,
    pub open: bool,
    pub outcome: Option<ReportOutcome>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportOutcome {
    Saved(String),
    Discarded,
    Unavailable,
    Interrupted,
}

/// No E187 export may write into the actual game/save directory or create a
/// directory before explicit confirmation. Use an existing local data parent;
/// E187 independently validates actual fixed drive/no reparse/new target.
fn destination() -> Option<(PathBuf, String)> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|p| PathBuf::from(p).is_dir())
            .or_else(|| std::env::var_os("HOME"))
    }?;
    let parent = PathBuf::from(base);
    if !parent.is_absolute() || !parent.is_dir() {
        return None;
    }
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    let count = NEXT_REPORT.fetch_add(1, Ordering::Relaxed);
    let name = format!(
        "Eisplanet-Playtest-Bericht-{time}-{count}-{}",
        std::process::id()
    );
    let dest = parent.join(&name);
    (!dest.exists()).then_some((dest, name))
}
fn scene(game: GameState, mode: CameraMode, status: &NetStatus, home: bool) -> Scene {
    if game == GameState::Menu {
        Scene::Menu
    } else if matches!(
        status,
        NetStatus::Connecting | NetStatus::Lost(_) | NetStatus::Waiting
    ) {
        Scene::Connection
    } else if matches!(mode, CameraMode::Vehicle(_)) {
        Scene::Vehicle
    } else if home {
        Scene::HomeBase
    } else {
        Scene::OpenIce
    }
}
fn safe_metrics(
    snapshot: Option<&MetricsSnapshot>,
    now: f64,
    role: Role,
    status: &NetStatus,
) -> NumericMetrics {
    // Do not export the demonstrator, device names, network graph, old snapshot,
    // arbitrary diagnostics or any address. Metrics selection begins EMPTY.
    let Some(s) = snapshot.filter(|s| {
        now.is_finite()
            && s.refreshed_at_s.is_finite()
            && (0.0..=5.).contains(&(now - s.refreshed_at_s))
    }) else {
        return NumericMetrics::default();
    };
    let mut m = report::selected_numeric_snapshot(s);
    if role == Role::Solo || *status != NetStatus::Connected {
        m.net_rtt_ms = None;
        m.net_tx_kib_s = None;
        m.net_rx_kib_s = None;
    }
    m
}
#[derive(Resource)]
struct Opened {
    game: GameState,
    epoch: u64,
    status: NetStatus,
    camera: Entity,
    name: String,
}

fn publish_build(mut input: Option<ResMut<StudioInputs>>) {
    if let Some(input) = input.as_deref_mut() {
        input.build_id = build_id();
    }
}
/// Preferences already owns the active language, including changes made while
/// a report is open. Isolated headless hosts without settings retain E187's DE.
fn report_language(world: &World) -> ReportLanguage {
    match world
        .get_resource::<Preferences>()
        .map(|p| p.language)
        .unwrap_or_default()
    {
        LocalLanguage::De => ReportLanguage::De,
        LocalLanguage::En => ReportLanguage::En,
    }
}
fn report_lifecycle(world: &mut World) {
    let game = *world.resource::<State<GameState>>().get();
    let mode = *world.resource::<InputMode>();
    let status = world.resource::<NetStatus>().clone();
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |x| x.0);
    // Match the existing single world/UI MainCamera; never create a second
    // one and never certify that the current window is safe to capture.
    let mut cameras = world.query_filtered::<Entity, With<MainCamera>>();
    let camera = cameras.single(world).ok();
    if let Some(opened) = world.get_resource::<Opened>() {
        let invalid = mode != InputMode::Menu
            || game != opened.game
            || epoch != opened.epoch
            || status != opened.status
            || camera != Some(opened.camera);
        let key_escape = world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|k| k.just_pressed(KeyCode::Escape));
        let outcome = match world.get_resource::<ReportPanel>() {
            Some(panel) if panel.export_succeeded => {
                Some(ReportOutcome::Saved(opened.name.clone()))
            }
            Some(panel) if panel.discarded => Some(ReportOutcome::Discarded),
            _ if invalid => Some(ReportOutcome::Interrupted),
            Some(panel) if key_escape && !panel.editing() => Some(ReportOutcome::Discarded),
            None => Some(ReportOutcome::Interrupted),
            _ => None,
        };
        if let Some(outcome) = outcome {
            if let Some(mut panel) = world.remove_resource::<ReportPanel>() {
                panel.abort_and_release(&mut world.resource_mut::<Assets<Image>>());
            }
            world.remove_resource::<Opened>();
            if let Some(mut focus) = world.get_resource_mut::<InputFocus>() {
                focus.clear();
            }
            let mut ctl = world.resource_mut::<ReportControl>();
            ctl.open = false;
            ctl.requested = false;
            ctl.outcome = Some(outcome);
        } else {
            let language = report_language(world);
            if let Some(mut panel) = world.get_resource_mut::<ReportPanel>()
                && panel.language() != language
            {
                panel.set_language(language);
            }
        }
        return;
    }
    let wanted = {
        let mut ctl = world.resource_mut::<ReportControl>();
        std::mem::take(&mut ctl.requested)
    };
    if !wanted {
        return;
    }
    let Some((id, (path, name), camera)) = build_id()
        .zip(destination())
        .zip(camera)
        .map(|((id, d), c)| (id, d, c))
        .filter(|_| mode == InputMode::Menu)
    else {
        let mut ctl = world.resource_mut::<ReportControl>();
        ctl.open = false;
        ctl.outcome = Some(ReportOutcome::Unavailable);
        return;
    };
    let camera_mode = *world.resource::<CameraMode>();
    let role = *world.resource::<Role>();
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    let metrics = safe_metrics(world.get_resource::<MetricsSnapshot>(), now, role, &status);
    let home = world
        .get_resource::<LocalPlayer>()
        .and_then(|local| {
            world
                .get_resource::<Players>()
                .and_then(|players| players.get(local.0))
        })
        .zip(world.get_resource::<HomeBase>())
        .is_some_and(|(player, base)| base.reserves_surface(player.pose.pos, 0.0));
    let mut panel = ReportPanel::new(
        ReportSession::new(id, scene(game, camera_mode, &status, home), metrics),
        path,
        None,
        camera,
    );
    panel.set_language(report_language(world));
    // All production windows may contain unrelated UI/private invitation
    // fields. Do not offer screenshot until E183 specialist provides a truly
    // isolated render target and independent consent/revalidation at callback.
    panel.set_view(ViewStamp {
        epoch,
        class: ViewClass::Sensitive,
    });
    if let Some(mut focus) = world.get_resource_mut::<InputFocus>() {
        focus.clear();
    }
    world.insert_resource(panel);
    world.insert_resource(Opened {
        game,
        epoch,
        status,
        camera,
        name,
    });
    let mut ctl = world.resource_mut::<ReportControl>();
    ctl.open = true;
    ctl.outcome = None;
}

#[path = "e191_pair_review.rs"]
mod native_pair_review;
#[path = "e191_local_review.rs"]
mod native_review;

pub struct PlaytestReportPlugin;
impl Plugin for PlaytestReportPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ReportUiPlugin>() {
            app.add_plugins(ReportUiPlugin);
        }
        app.init_resource::<ReportControl>()
            .add_systems(Startup, publish_build)
            .add_systems(Update, report_lifecycle.before(ReportUiSet));
        native_review::install(app);
        native_pair_review::install(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_build_identity_rejects_unknown_and_marks_modified_checkout() {
        let hash = "a".repeat(40);
        let clean = build_id_from("0.1.0", &hash, true).unwrap();
        assert_eq!(clean.commit(), hash);
        assert_eq!(clean.version(), "0.1.0");
        assert_eq!(
            build_id_from("0.1.0", &hash, false).unwrap().version(),
            "0.1.0+dirty"
        );
        assert!(build_id_from("0.1.0", "unknown", true).is_none());
        assert!(build_id_from("0.1.0", "C:/private", true).is_none());
    }
    #[test]
    fn actual_adapter_blocks_images_and_discards_on_snapshot_change() {
        let mut world = World::new();
        world.insert_resource(State::new(GameState::Playing));
        world.insert_resource(InputMode::Menu);
        world.insert_resource(CameraMode::Walk);
        world.insert_resource(Role::Guest);
        world.insert_resource(NetStatus::Connected);
        world.insert_resource(SnapshotEpoch(7));
        world.insert_resource(Time::<Real>::default());
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(ReportControl {
            requested: true,
            ..default()
        });
        world.spawn(MainCamera);
        let mut prefs = Preferences::default();
        prefs.language = LocalLanguage::En;
        world.insert_resource(prefs);
        // Missing git/profile directory is a safe failure, not a fictional build.
        if build_id().is_none() || destination().is_none() {
            report_lifecycle(&mut world);
            assert_eq!(
                world.resource::<ReportControl>().outcome,
                Some(ReportOutcome::Unavailable)
            );
            assert!(!world.contains_resource::<ReportPanel>());
            return;
        }
        report_lifecycle(&mut world);
        assert!(world.resource::<ReportControl>().open);
        let panel = world.resource_mut::<ReportPanel>().into_inner();
        assert_eq!(panel.language(), ReportLanguage::En);
        assert!(panel.panel_status().starts_with("Screenshot blocked"));
        assert_eq!(panel.session.view().class, ViewClass::Sensitive);
        assert!(!panel.session.offer_image());
        assert_eq!(panel.session.scene(), Scene::OpenIce);
        panel.session.edit_steps("Walk forward, observe gate");
        assert!(!panel.session.steps().is_empty());
        world.resource_mut::<Preferences>().language = LocalLanguage::De;
        report_lifecycle(&mut world);
        let translated = world.resource::<ReportPanel>();
        assert_eq!(translated.language(), ReportLanguage::De);
        assert_eq!(
            translated.session.steps().text(),
            "Walk forward, observe gate"
        );
        assert_eq!(translated.capture_requests, 0);
        assert_eq!(translated.session.view().class, ViewClass::Sensitive);
        let name = world.resource::<Opened>().name.clone();
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .filter(|p| PathBuf::from(p).is_dir())
                .or_else(|| std::env::var_os("HOME"))
        };
        assert!(!PathBuf::from(base.unwrap()).join(name).exists());
        world.resource_mut::<SnapshotEpoch>().0 += 1;
        report_lifecycle(&mut world);
        assert!(!world.contains_resource::<ReportPanel>());
        assert!(!world.resource::<ReportControl>().open);
        assert_eq!(
            world.resource::<ReportControl>().outcome,
            Some(ReportOutcome::Interrupted)
        );
    }

    #[test]
    fn stale_metrics_and_demo_network_never_enter_report() {
        use crate::studio::metrics::{NetworkSample, NetworkSource};
        let mut s = MetricsSnapshot::default();
        s.refreshed_at_s = 9.;
        s.net = Some(NetworkSample {
            rtt_ms: 3.,
            tx_kib_s: Some(1.),
            rx_kib_s: Some(2.),
            measured_window_s: 1.,
            source: NetworkSource::Demonstration,
        });
        assert!(
            safe_metrics(Some(&s), 10., Role::Guest, &NetStatus::Connected)
                .net_rtt_ms
                .is_none()
        );
        s.net.as_mut().unwrap().source = NetworkSource::Measured;
        assert_eq!(
            safe_metrics(Some(&s), 10., Role::Guest, &NetStatus::Connected).net_rtt_ms,
            Some(3.)
        );
        assert!(
            safe_metrics(Some(&s), 10., Role::Solo, &NetStatus::Connected)
                .net_rtt_ms
                .is_none()
        );
        assert!(
            safe_metrics(
                Some(&s),
                10.,
                Role::Guest,
                &NetStatus::Lost("not exported".into())
            )
            .net_rtt_ms
            .is_none()
        );
        assert!(
            safe_metrics(Some(&s), 15., Role::Guest, &NetStatus::Connected)
                .net_rtt_ms
                .is_none()
        );
    }
}
