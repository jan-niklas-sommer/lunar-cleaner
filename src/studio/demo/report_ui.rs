//! E189 native E187 report modal adapter. No new camera, no save or connection input.
use super::super::{
    StudioInputs,
    metrics::MetricsSnapshot,
    report::{
        self, ImageState, ReportSession, ViewClass, ViewStamp,
        ui::{ReportActionTag, ReportPanel, ReportUiPlugin, ReportUiSet},
    },
};
use super::{DemoCamera, DemoPanel, DemoPaths, DemoScene, DemoSet, DemoState};
use bevy::{input_focus::InputFocus, prelude::*};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    editing: bool,
    review: bool,
    redacted: usize,
    metrics: usize,
    image: ImageState,
    requests: u32,
    accepted: u32,
    exported: bool,
    discarded: bool,
    package: bool,
    package_image: bool,
}

/// Local combined-demo counters; never contains typed steps or screenshot pixels.
#[derive(Resource, Default)]
pub struct DemoReportAudit {
    pub opened: u32,
    pub closed: u32,
    pub exported: u32,
    pub discarded: u32,
    pub capture_requests: u32,
    pub captures_accepted: u32,
    active_scene: Option<DemoScene>,
    destination: Option<PathBuf>,
    last: Option<Stamp>,
    last_widgets: Option<(bool, usize)>,
}
impl DemoReportAudit {
    fn record(&mut self, panel: &ReportPanel) {
        let stamp = Stamp {
            editing: panel.editing(),
            review: panel.session.reviewing(),
            redacted: panel.session.steps().redacted_count(),
            metrics: panel.session.rows().len(),
            image: panel.session.image_state(),
            requests: panel.capture_requests,
            accepted: panel.captures_accepted,
            exported: panel.export_succeeded,
            discarded: panel.discarded,
            package: self.destination.as_ref().is_some_and(|p| p.is_dir()),
            package_image: self
                .destination
                .as_ref()
                .is_some_and(|p| p.join("screenshot.png").is_file()),
        };
        if self.last == Some(stamp) {
            return;
        }
        if stamp.exported && !self.last.is_some_and(|p| p.exported) {
            self.exported += 1;
        }
        if stamp.discarded && !self.last.is_some_and(|p| p.discarded) {
            self.discarded += 1;
        }
        self.capture_requests += stamp
            .requests
            .saturating_sub(self.last.map_or(0, |p| p.requests));
        self.captures_accepted += stamp
            .accepted
            .saturating_sub(self.last.map_or(0, |p| p.accepted));
        self.last = Some(stamp);
        println!(
            "E189_REPORT STATE id={} editing={} review={} redacted={} metrics={} image={:?} requests={} accepted={} exported={} discarded={} package={} package_image={}",
            self.opened,
            stamp.editing,
            stamp.review,
            stamp.redacted,
            stamp.metrics,
            stamp.image,
            stamp.requests,
            stamp.accepted,
            stamp.exported,
            stamp.discarded,
            stamp.package,
            stamp.package_image
        );
    }
}

pub struct DemoReportPlugin;
impl Plugin for DemoReportPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ReportUiPlugin>() {
            app.add_plugins(ReportUiPlugin);
        }
        app.init_resource::<DemoReportAudit>()
            .configure_sets(
                Update,
                ReportUiSet.after(DemoSet::Panels).before(DemoSet::Audit),
            )
            .add_systems(Update, lifecycle.in_set(DemoSet::Panels))
            .add_systems(Update, observe_ui.after(ReportUiSet).before(DemoSet::Audit));
    }
}

fn report_scene(scene: DemoScene) -> report::Scene {
    match scene {
        DemoScene::Ice => report::Scene::OpenIce,
        DemoScene::Forest => report::Scene::Nature,
        DemoScene::Hangar => report::Scene::HomeBase,
    }
}

fn close_report(
    panel: &mut ReportPanel,
    audit: &mut DemoReportAudit,
    images: &mut Assets<Image>,
    focus: &mut InputFocus,
    commands: &mut Commands,
) {
    panel.abort_and_release(images);
    audit.record(panel);
    audit.closed += 1;
    println!(
        "E189_REPORT CLOSE id={} exported={} discarded={} requests={} accepted={} package={}",
        audit.opened,
        panel.export_succeeded,
        panel.discarded,
        panel.capture_requests,
        panel.captures_accepted,
        audit.destination.as_ref().is_some_and(|p| p.is_dir())
    );
    audit.destination = None;
    audit.active_scene = None;
    audit.last = None;
    focus.clear();
    commands.remove_resource::<ReportPanel>();
}

fn report_destination(paths: &DemoPaths, serial: u32) -> Option<PathBuf> {
    // The audit directory is explicitly scoped by the caller. Interactive mode
    // uses a fresh local temp leaf; no package is made until a final confirm.
    let (parent, leaf) = if let Some(root) = &paths.output_dir {
        (root.clone(), format!("report-{serial:02}"))
    } else {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        (
            std::env::temp_dir(),
            format!(
                "eisplanet-studio-report-{}-{stamp}-{serial:02}",
                std::process::id()
            ),
        )
    };
    let dest = parent.join(leaf);
    (parent.is_absolute() && parent.is_dir() && !dest.exists()).then_some(dest)
}

#[allow(clippy::too_many_arguments)]
fn lifecycle(
    mut commands: Commands,
    mut state: ResMut<DemoState>,
    inputs: Res<StudioInputs>,
    paths: Res<DemoPaths>,
    camera: Query<Entity, With<DemoCamera>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    metrics: Option<Res<MetricsSnapshot>>,
    panel: Option<ResMut<ReportPanel>>,
    mut audit: ResMut<DemoReportAudit>,
    mut images: ResMut<Assets<Image>>,
    mut focus: ResMut<InputFocus>,
) {
    let requested = state.panel == DemoPanel::Report;
    let build_available = state.build_id_available && inputs.build_id.is_some();
    if let Some(mut panel) = panel {
        // Escape while editing is handled by the real E187 text editor. In any
        // other report state Escape dismisses the modal, never implicitly saving.
        let escape = keyboard.just_pressed(KeyCode::Escape) && !panel.editing();
        let changed_scene = audit.active_scene.is_some_and(|scene| scene != state.scene);
        // The native "Entwurf verwerfen" button closes the shared modal on
        // the next lifecycle tick. A saved success message remains visible until Escape.
        if !requested || escape || changed_scene || !build_available || panel.discarded {
            if requested {
                state.panel = DemoPanel::None;
            }
            close_report(
                &mut panel,
                &mut audit,
                &mut images,
                &mut focus,
                &mut commands,
            );
        }
        return;
    }
    if !requested {
        return;
    }
    let Some(build) = inputs.build_id.as_ref().filter(|_| build_available) else {
        println!("E189_REPORT UNAVAILABLE reason=build-id-missing affects=report-only");
        state.panel = DemoPanel::None;
        return;
    };
    let Ok(ui_camera) = camera.single() else {
        println!(
            "E189_REPORT UNAVAILABLE reason=shared-camera-missing-or-duplicate affects=report-only"
        );
        state.panel = DemoPanel::None;
        return;
    };
    let serial = audit.opened + 1;
    let Some(destination) = report_destination(&paths, serial) else {
        println!(
            "E189_REPORT UNAVAILABLE reason=new-local-destination-missing affects=report-only"
        );
        state.panel = DemoPanel::None;
        return;
    };
    let snapshot = metrics
        .as_deref()
        .map(report::selected_numeric_snapshot)
        .unwrap_or_default();
    let has_frame = snapshot.frame_count.is_some();
    let mut panel = ReportPanel::new(
        ReportSession::new(build.clone(), report_scene(state.scene), snapshot),
        destination.clone(),
        None,
        ui_camera,
    );
    // No proven second, isolated render-target is available in this combined
    // demo; E183's photo output is a different opt-in operation. Never borrow
    // the shared Camera3d/primary window or any diagnostic/photo image here.
    panel.set_view(ViewStamp {
        epoch: u64::from(serial),
        class: ViewClass::Unknown,
    });
    audit.opened = serial;
    audit.active_scene = Some(state.scene);
    audit.destination = Some(destination);
    audit.last = None;
    focus.clear();
    println!(
        "E189_REPORT OPEN id={} scene={:?} screenshot=blocked:no-isolated-target build={} frame_snapshot={}",
        serial,
        state.scene,
        build.commit(),
        has_frame
    );
    if paths.output_dir.is_none() {
        // Keep real account paths out of logs: only the new local leaf is shown.
        if let Some(name) = audit.destination.as_ref().and_then(|p| p.file_name()) {
            println!(
                "E189_REPORT local destination (only after confirmation): temp/{}",
                name.to_string_lossy()
            );
        }
    }
    commands.insert_resource(panel);
}

fn observe_ui(
    panel: Option<Res<ReportPanel>>,
    widgets: Query<&ReportActionTag>,
    mut audit: ResMut<DemoReportAudit>,
) {
    if let Some(p) = panel.as_deref() {
        audit.record(p);
    }
    let visible = panel.is_some();
    let count = widgets.iter().count();
    let state = (visible, count);
    if audit.last_widgets != Some(state) {
        println!("E189_REPORT WIDGETS active={} count={}", visible, count);
        audit.last_widgets = Some(state);
    }
}
