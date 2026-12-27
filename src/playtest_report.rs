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
            ui::{
                ExtraAction, ExtraCommand, ExtraControls, ReportLanguage, ReportPanel,
                ReportUiPlugin, ReportUiSet,
            },
        },
    },
    ui::playtest_feedback::{
        self as feedback, AnnotationRect, Category, FeedbackDraft, FeedbackError, FeedbackText,
        JumpPreview, LocationSnapshot,
    },
    world_origin::MainCamera,
};
use bevy::{
    input_focus::InputFocus,
    prelude::*,
    window::{FileDragAndDrop, PrimaryWindow},
};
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

/// No fields collected on opening, no imported report retained or re-exported.
/// Each modal has its private ephemeral typed draft and one explicit import state.
#[derive(Resource, Default)]
struct ExtraHost {
    draft: FeedbackDraft,
    jump: Option<JumpPreview>,
    armed: bool,
    drop: Option<Result<PathBuf, FeedbackError>>,
    mark: Option<u8>,
}
fn extra_text(s: &str) -> Option<String> {
    FeedbackText::new(s).ok().map(|t| t.text().to_owned())
}
fn collect_feedback_drop(
    mut events: MessageReader<FileDragAndDrop>,
    host: Option<ResMut<ExtraHost>>,
    primary: Query<Entity, With<PrimaryWindow>>,
) {
    let window = primary.single().ok();
    let mut host = host;
    for ev in events.read() {
        let Some(h) = host.as_deref_mut().filter(|h| h.armed) else {
            continue;
        };
        if let FileDragAndDrop::DroppedFile {
            window: w,
            path_buf,
        } = ev
            && Some(*w) == window
        {
            h.drop = if h.drop.is_some() {
                Some(Err(FeedbackError::InvalidPayload))
            } else {
                Some(Ok(path_buf.clone()))
            };
        }
    }
}
fn update_feedback(world: &mut World) {
    let Some(mut panel) = world.remove_resource::<ReportPanel>() else {
        return;
    };
    let Some(mut host) = world.remove_resource::<ExtraHost>() else {
        world.insert_resource(panel);
        return;
    };
    let Some(extra) = panel.extra.as_mut() else {
        world.insert_resource(panel);
        return;
    };
    let actions = extra.take_commands();
    let can_import = feedback::jump_available(world) && cfg!(windows);
    let mut dirty =
        !actions.is_empty() || host.drop.is_some() || extra.import_allowed != can_import;
    let mut status = None;
    let ticket = panel.session.ready_ticket();
    if host
        .draft
        .location()
        .is_some_and(|l| !l.still_current(world))
    {
        host.draft.set_location(None);
        dirty = true;
        status = Some(FeedbackError::StaleLocation.labels());
        panel.session.cancel_review();
    }
    if host.mark.is_some() && host.draft.annotation(ticket).is_none() {
        host.mark = None;
        host.draft.clear_annotation();
        dirty = true;
        panel.session.cancel_review();
    }
    if !can_import {
        host.armed = false;
        host.jump = None;
        host.drop = None;
    }
    for action in actions {
        let result = match action {
            ExtraCommand::Text(text) => host.draft.set_text(&text),
            ExtraCommand::Action(ExtraAction::Category(i)) => {
                if let Some(c) = Category::ALL.get(i as usize).copied() {
                    host.draft
                        .set_category((host.draft.category() != Some(c)).then_some(c));
                    Ok(())
                } else {
                    Err(FeedbackError::InvalidPayload)
                }
            }
            ExtraCommand::Action(ExtraAction::ClearText) => host.draft.set_text(""),
            ExtraCommand::Action(ExtraAction::Location) => {
                if host.draft.location().is_some() {
                    host.draft.set_location(None);
                    Ok(())
                } else {
                    LocationSnapshot::from_world(world).map(|p| host.draft.set_location(Some(p)))
                }
            }
            ExtraCommand::Action(ExtraAction::Mark(i)) => {
                if i >= 9 {
                    Err(FeedbackError::InvalidAnnotation)
                } else {
                    let x = u16::from(i % 3) * 3000 + 500;
                    let y = u16::from(i / 3) * 3000 + 500;
                    AnnotationRect::new(x, y, x + 3000, y + 3000)
                        .and_then(|r| host.draft.set_annotation(ticket, Some(r)))
                        .map(|()| host.mark = Some(i))
                }
            }
            ExtraCommand::Action(ExtraAction::RemoveMark) => {
                host.mark = None;
                host.draft.clear_annotation();
                Ok(())
            }
            ExtraCommand::Action(ExtraAction::Import) => {
                if can_import {
                    host.armed = true;
                    host.jump = None;
                    host.drop = None;
                    Ok(())
                } else {
                    Err(FeedbackError::NotIsolatedReview)
                }
            }
            ExtraCommand::Action(ExtraAction::CancelImport | ExtraAction::CancelJump) => {
                host.armed = false;
                host.jump = None;
                host.drop = None;
                Ok(())
            }
            ExtraCommand::Action(ExtraAction::ConfirmJump) => {
                if let Some(preview) = host.jump.take() {
                    feedback::confirm_jump(world, preview, true).map(|()| {
                        host.draft.set_location(None);
                        status = Some((
                            "Nur lokale Freiflugkamera bewegt. Menü normal verlassen.",
                            "Only the local fly camera moved. Leave the menu normally.",
                        ));
                    })
                } else {
                    Err(FeedbackError::StaleJump)
                }
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            status = Some(e.labels());
        }
    }
    if host.armed
        && let Some(drop) = host.drop.take()
    {
        host.armed = false;
        let result = drop
            .and_then(|p| feedback::read_local_feedback(&p))
            .and_then(|file| {
                file.location()
                    .ok_or(FeedbackError::InvalidLocation)
                    .and_then(|location| feedback::prepare_jump(world, location))
            });
        match result {
            Ok(preview) => {
                host.jump = Some(preview);
                status = Some((
                    "Passendes Profil geprüft. Ziel separat bestätigen.",
                    "Matching profile verified. Confirm destination separately.",
                ));
            }
            Err(e) => {
                host.jump = None;
                status = Some(e.labels());
            }
        }
    }
    if dirty || panel.session.supplement().is_none() {
        let supplement = host.draft.prepare(ticket).and_then(|plan| match plan {
            None => Ok(None),
            Some(p) => {
                let marker = host
                    .draft
                    .annotation(ticket)
                    .zip(ticket)
                    .map(|(r, t)| (t, r.fixed()));
                report::ReportSupplement::new(
                    p.bytes().to_vec(),
                    p.preview_rows(false),
                    p.preview_rows(true),
                    marker,
                )
                .map(Some)
                .ok_or(FeedbackError::InvalidPayload)
            }
        });
        match supplement {
            Ok(s) => {
                if !panel.update_supplement(s, &mut world.resource_mut::<Assets<Image>>()) {
                    panel.session.set_supplement(None);
                    panel.session.cancel_review();
                    status = Some(FeedbackError::InvalidAnnotation.labels());
                }
            }
            Err(e) => {
                panel.session.set_supplement(None);
                panel.session.cancel_review();
                status = Some(e.labels());
            }
        }
    }
    let en = panel.language() == ReportLanguage::En;
    if let Some(extra) = panel.extra.as_mut() {
        let jump_rows = host.jump.as_ref().map(|j| {
            vec![
                (if en { "Reproduction" } else { "Reproduktion" },
                 if en { "Coordinates only; melt state not reproduced" } else { "Nur Koordinaten; Schmelzstand nicht rekonstruiert" }.to_owned()),
                (if en { "Surface (reported → current)" } else { "Oberfläche (gemeldet → aktuell)" }, j.surface_context()),
                ("Build (reported → current)", j.build_context()),
                (
                    if en {
                        "Reported camera (m)"
                    } else {
                        "Gemeldete Kamera (m)"
                    },
                    format!("{:.5}", j.requested_eye()),
                ),
                (
                    if en {
                        "Proposed camera (m)"
                    } else {
                        "Vorgeschlagene Kamera (m)"
                    },
                    format!("{:.5}", j.destination_eye()),
                ),
                (
                    if en {
                        "Ice clearance adjusted"
                    } else {
                        "Eisabstand angepasst"
                    },
                    if j.lifted_for_current_ice() {
                        if en { "Yes" } else { "Ja" }
                    } else {
                        if en { "No" } else { "Nein" }
                    }
                    .to_owned(),
                ),
            ]
        });
        dirty |= extra.jump_rows != jump_rows || extra.import_armed != host.armed;
        extra.jump_rows = jump_rows;
        extra.import_allowed = can_import;
        extra.import_armed = host.armed;
        extra.mark = host.mark;
        extra.selected_category = host
            .draft
            .category()
            .and_then(|c| Category::ALL.iter().position(|v| *v == c))
            .map(|i| i as u8);
        extra.safe_text = host
            .draft
            .text()
            .map_or_else(String::new, |t| t.text().to_owned());
        extra.location_selected = host.draft.location().is_some();
    }
    if let Some(status) = status {
        panel.set_extra_status(status);
    } else if dirty {
        panel.redraw_extra();
    }
    world.insert_resource(host);
    world.insert_resource(panel);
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
            world.remove_resource::<ExtraHost>();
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
            update_feedback(world);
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
    panel.extra = Some(ExtraControls::new(
        Category::ALL.map(Category::labels),
        extra_text,
    ));
    world.insert_resource(ExtraHost::default());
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
        app.add_message::<FileDragAndDrop>()
            .init_resource::<ReportControl>()
            .add_systems(Startup, publish_build)
            .add_systems(
                Update,
                (collect_feedback_drop, report_lifecycle)
                    .chain()
                    .before(ReportUiSet),
            );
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
    fn e198_production_adapter_starts_opt_in_and_refuses_normal_world_drop() {
        use crate::studio::report::ui::{ReportAction, process_actions};
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(State::new(GameState::Playing));
        world.insert_resource(InputMode::Menu);
        world.insert_resource(CameraMode::Walk);
        world.insert_resource(Role::Solo);
        world.insert_resource(NetStatus::Offline);
        world.insert_resource(SnapshotEpoch(4));
        world.insert_resource(Time::<Real>::default());
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(InputFocus::default());
        world.insert_resource(ReportControl {
            requested: true,
            ..default()
        });
        world.spawn(MainCamera);
        if build_id().is_none() || destination().is_none() {
            return;
        }
        report_lifecycle(&mut world);
        let p = world.resource::<ReportPanel>();
        assert!(p.session.supplement().is_none());
        assert!(world.resource::<ExtraHost>().draft.location().is_none());
        let mut p = world.resource_mut::<ReportPanel>();
        p.queue(ReportAction::Extra(ExtraAction::Open));
        p.queue(ReportAction::Extra(ExtraAction::Category(1)));
        p.queue(ReportAction::Extra(ExtraAction::Location));
        p.queue(ReportAction::Extra(ExtraAction::Import));
        p.queue(ReportAction::Review);
        drop(p);
        world.run_system_once(process_actions).unwrap();
        assert!(!world.resource::<ReportPanel>().session.reviewing());
        report_lifecycle(&mut world);
        let host = world.resource::<ExtraHost>();
        assert_eq!(host.draft.category(), Some(Category::Audio));
        assert!(host.draft.location().is_none());
        assert!(!host.armed);
        assert!(host.jump.is_none());
        assert!(
            world
                .resource::<ReportPanel>()
                .session
                .supplement()
                .is_some()
        );
        assert_eq!(world.resource::<ReportPanel>().capture_requests, 0);
        world
            .resource_mut::<ReportPanel>()
            .queue(ReportAction::Review);
        world.run_system_once(process_actions).unwrap();
        assert!(world.resource::<ReportPanel>().session.reviewing());
        world
            .resource_mut::<ReportPanel>()
            .queue(ReportAction::Extra(ExtraAction::Category(1)));
        world
            .resource_mut::<ReportPanel>()
            .queue(ReportAction::ConfirmExport);
        world.run_system_once(process_actions).unwrap();
        assert!(!world.resource::<ReportPanel>().export_succeeded);
        report_lifecycle(&mut world);
        assert!(
            world
                .resource::<ReportPanel>()
                .session
                .supplement()
                .is_none()
        );
        world.resource_mut::<SnapshotEpoch>().0 += 1;
        report_lifecycle(&mut world);
        assert!(!world.contains_resource::<ExtraHost>());
        assert!(!world.contains_resource::<ReportPanel>());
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
