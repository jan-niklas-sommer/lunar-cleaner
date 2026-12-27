//! Reusable, opt-in Bevy/Lunex local report panel and image consent adapter.
//! The host supplies its UI camera, destination, privacy classification and an isolated
//! image target that MUST never display secret/user/private overlays, even while pending.
use super::data::*;
use bevy::{
    asset::RenderAssetUsages,
    ecs::hierarchy::ChildSpawnerCommands,
    input::{ButtonState, keyboard::KeyboardInput},
    input_focus::{
        InputFocus,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::{GlobalZIndex, InteractionDisabled, UiTargetCamera},
    ui_widgets::{Activate, Button, ScrollArea},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

// An asynchronous capture must never land in a reopened, different report session.
static NEXT_PANEL: AtomicU64 = AtomicU64::new(1);

const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const ICE: Color = Color::srgb(0.49, 0.86, 0.96);
const WARM: Color = Color::srgb(1.0, 0.69, 0.34);
const MUTED: Color = Color::srgb(0.65, 0.77, 0.81);
const SURFACE: Color = Color::srgb(0.035, 0.075, 0.105);
const CARD: Color = Color::srgb(0.065, 0.13, 0.17);
const LINE: Color = Color::srgb(0.22, 0.37, 0.43);
const ALERT: Color = Color::srgb(1.0, 0.73, 0.48);
const COZY_INK: Color = Color::srgb(0.09, 0.24, 0.26);
const COZY_PAPER: Color = Color::srgb(1., 0.945, 0.812);
const COZY_ACCENT: Color = Color::srgb(0.28, 0.41, 0.38);

/// Presentation only. Standalone E187 users keep German until a host selects another language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportLanguage {
    #[default]
    De,
    En,
}

impl ReportLanguage {
    fn text<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::De => de,
            Self::En => en,
        }
    }
    fn scene(self, scene: super::data::Scene) -> &'static str {
        use super::data::Scene::*;
        self.text(
            scene.label(),
            match scene {
                Menu => "Main menu",
                HomeBase => "Home base / hangar",
                OpenIce => "Open ice",
                Vehicle => "Vehicle",
                Shop => "Mobile catalogue",
                Nature => "Nature / coast",
                Machines => "Machines",
                Connection => "Connection dialog",
            },
        )
    }
    fn group(self, group: MetricGroup) -> &'static str {
        self.text(
            group.label(),
            match group {
                MetricGroup::Frame => "Frame",
                MetricGroup::Gpu => "GPU",
                MetricGroup::Cpu => "CPU",
                MetricGroup::Ram => "RAM",
                MetricGroup::Network => "Network",
            },
        )
    }
    /// The privacy layer is the sole formatter / numeric allowlist. Translate only
    /// its existing field names and sentinel, never recalculate or add a metric.
    fn metric_line(self, key: &str, value: &str) -> String {
        let label = self.text(
            key,
            match key {
                "Frames im Fenster" => "Frames in window",
                "Frame-Durchschnitt" => "Mean frame time",
                "Frame P95" => "Frame P95",
                "FPS" => "FPS",
                "GPU Rendergraph (nicht Auslastung)" => "GPU render graph (not utilization)",
                "CPU Prozess" => "Process CPU",
                "RAM Prozess" => "Process RAM",
                "RTT (gemessen)" => "RTT (measured)",
                "Netz Senden" => "Network sent",
                "Netz Empfangen" => "Network received",
                other => other,
            },
        );
        let value = if value == "nicht verfügbar" {
            self.text(value, "not available")
        } else {
            value
        };
        format!("{label}: {value}")
    }
    fn steps_for_display(self, steps: &SafeSteps) -> String {
        let text = steps.text();
        if self == Self::De || steps.redacted_count() == 0 {
            return text;
        }
        // Match only the sanitizer's *whole-line* placeholder, not a substring
        // inside user-authored text. Do not write display copy into the editor.
        text.lines()
            .map(|line| {
                if line == "[Vertraulicher Inhalt entfernt]" {
                    "[Sensitive content removed]"
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraAction {
    Open,
    Back,
    Category(u8),
    EditText,
    ClearText,
    Location,
    Mark(u8),
    RemoveMark,
    Import,
    CancelImport,
    ConfirmJump,
    CancelJump,
}
#[derive(Clone, Debug)]
pub(crate) enum ExtraCommand {
    Action(ExtraAction),
    Text(String),
}
/// Host-installed only. The standalone E187 panel has no extra controls.
pub(crate) struct ExtraControls {
    pub(crate) selected_category: Option<u8>,
    pub(crate) category_labels: [(&'static str, &'static str); 8],
    pub(crate) safe_text: String,
    pub(crate) location_selected: bool,
    pub(crate) import_allowed: bool,
    pub(crate) import_armed: bool,
    pub(crate) jump_rows: Option<Vec<(&'static str, String)>>,
    pub(crate) mark: Option<u8>,
    pub(crate) sanitize: fn(&str) -> Option<String>,
    commands: VecDeque<ExtraCommand>,
    page: bool,
}
impl ExtraControls {
    pub(crate) fn new(
        labels: [(&'static str, &'static str); 8],
        sanitize: fn(&str) -> Option<String>,
    ) -> Self {
        Self {
            selected_category: None,
            category_labels: labels,
            safe_text: String::new(),
            location_selected: false,
            import_allowed: false,
            import_armed: false,
            jump_rows: None,
            mark: None,
            sanitize,
            commands: VecDeque::new(),
            page: false,
        }
    }
    pub(crate) fn take_commands(&mut self) -> VecDeque<ExtraCommand> {
        std::mem::take(&mut self.commands)
    }
    fn pending(&self) -> bool {
        !self.commands.is_empty()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportAction {
    Edit,
    FinishEdit,
    ClearSteps,
    Toggle(MetricGroup),
    OfferImage,
    ConsentImage,
    RemoveImage,
    Review,
    ConfirmExport,
    CancelReview,
    Discard,
    Extra(ExtraAction),
}
#[derive(Component, Clone, Copy)]
pub struct ReportActionTag(pub ReportAction);
#[derive(Component)]
struct PanelRoot;
#[derive(Component)]
struct Shell;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Viewport;
#[derive(Resource, Clone)]
struct Faces {
    body: Handle<Font>,
    bold: Handle<Font>,
    mono: Handle<Font>,
}

struct Captured {
    ticket: CaptureTicket,
    image: Image,
    preview: Handle<Image>,
}
#[derive(Resource)]
pub struct ReportPanel {
    instance: u64,
    pub session: ReportSession,
    destination: PathBuf,
    target: Option<Handle<Image>>,
    ui_camera: Entity,
    actions: VecDeque<ReportAction>,
    captured: Option<Captured>,
    editing: bool,
    editing_extra: bool,
    pub(crate) extra: Option<ExtraControls>,
    edit_buffer: String,
    dirty: bool,
    language: ReportLanguage,
    status: (&'static str, &'static str),
    pub capture_requests: u32,
    pub captures_accepted: u32,
    pub export_succeeded: bool,
    pub discarded: bool,
}
impl ReportPanel {
    pub fn new(
        session: ReportSession,
        destination: PathBuf,
        target: Option<Handle<Image>>,
        ui_camera: Entity,
    ) -> Self {
        Self {
            instance: NEXT_PANEL.fetch_add(1, Ordering::Relaxed),
            session,
            destination,
            target,
            ui_camera,
            actions: VecDeque::new(),
            captured: None,
            editing: false,
            editing_extra: false,
            extra: None,
            edit_buffer: String::new(),
            dirty: true,
            language: ReportLanguage::default(),
            status: (
                "Nur ausgewählte Daten bleiben im lokalen Bericht.",
                "Only the data you select is included in this local report.",
            ),
            capture_requests: 0,
            captures_accepted: 0,
            export_succeeded: false,
            discarded: false,
        }
    }
    pub(crate) fn set_extra_status(&mut self, status: (&'static str, &'static str)) {
        self.status = status;
        self.dirty = true;
    }
    pub(crate) fn redraw_extra(&mut self) {
        self.dirty = true;
    }
    pub(crate) fn update_supplement(
        &mut self,
        next: Option<ReportSupplement>,
        images: &mut Assets<Image>,
    ) -> bool {
        if self.session.supplement() == next.as_ref() {
            return true;
        }
        // Preview the EXACT same RGB8 copy that the exporter will encode.
        if let Some(c) = self.captured.as_mut() {
            let mut img = c.image.clone();
            if let Some(extra) = next.as_ref().filter(|x| x.has_marker()) {
                let Ok(dynamic) = c.image.clone().try_into_dynamic() else {
                    return false;
                };
                let mut rgb = dynamic.to_rgb8();
                let (w, h) = (rgb.width(), rgb.height());
                if extra.paint(c.ticket, w, h, rgb.as_mut()).is_err() {
                    return false;
                }
                use bevy::render::render_resource::{TextureDimension, TextureFormat};
                let rgba = rgb
                    .into_raw()
                    .chunks_exact(3)
                    .flat_map(|x| [x[0], x[1], x[2], 255])
                    .collect();
                img = Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    rgba,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
                );
            }
            let preview = images.add(img);
            images.remove(c.preview.id());
            c.preview = preview;
        }
        if !self.session.set_supplement(next) {
            return false;
        }
        self.dirty = true;
        true
    }
    pub fn queue(&mut self, action: ReportAction) {
        self.actions.push_back(action);
    }
    pub fn replace_steps(&mut self, steps: &str) {
        self.session.edit_steps(steps);
        self.dirty = true;
    }
    pub fn replace_metrics(&mut self, values: NumericMetrics) {
        self.session.replace_metrics(values);
        self.dirty = true;
    }
    pub fn set_view(&mut self, stamp: ViewStamp) {
        self.session.set_view(stamp);
        if stamp.class != ViewClass::CertifiedIsolated {
            self.status = (
                "Bild gesperrt: sensible oder nicht geprüfte Ansicht.",
                "Screenshot blocked: sensitive or unverified view.",
            );
        }
        self.dirty = true;
    }
    pub fn editing(&self) -> bool {
        self.editing
    }
    pub fn language(&self) -> ReportLanguage {
        self.language
    }
    /// Changing the presentation must not invalidate draft revision, consent,
    /// review confirmation, capture identity or the destination.
    pub fn set_language(&mut self, language: ReportLanguage) {
        if self.language != language {
            self.language = language;
            self.dirty = true;
        }
    }
    pub fn panel_status(&self) -> &'static str {
        self.language.text(self.status.0, self.status.1)
    }
    /// A host can detach this modal at any time. Explicitly discard any unconfirmed
    /// draft, cancel pending image tickets, and release the preview image before removal.
    /// A successful export remains closed/saved; never remove its local package.
    pub fn abort_and_release(&mut self, images: &mut Assets<Image>) {
        if !self.session.is_closed() {
            self.session.discard();
            self.discarded = true;
            self.status = (
                "Entwurf verworfen. Kein Berichtspaket erstellt.",
                "Draft discarded. No report was created.",
            );
        }
        release_image(self, images);
        self.actions.clear();
        self.editing = false;
        self.editing_extra = false;
        self.extra = None;
        self.edit_buffer.clear();
        self.dirty = true;
    }
}
/// Allows an embedding host to update modal/session visibility before native widgets.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReportUiSet;
#[derive(Default)]
pub struct ReportUiPlugin;
impl Plugin for ReportUiPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        app.add_systems(Startup, setup)
            .add_systems(
                Update,
                (keyboard, process_actions, redraw, viewport)
                    .chain()
                    .in_set(ReportUiSet),
            )
            .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute));
    }
}
fn setup(mut commands: Commands, asset: Res<AssetServer>) {
    commands.insert_resource(Faces {
        body: asset.load("fonts/FiraSans-Regular.ttf"),
        bold: asset.load("fonts/FiraSans-Bold.ttf"),
        mono: asset.load("fonts/FiraMono-Medium.ttf"),
    });
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            Dimension::from((853., 480.)),
            Viewport,
        ))
        .with_children(|c| {
            c.spawn((
                Bounds,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ));
        });
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    mut root: Query<&mut Dimension, With<Viewport>>,
) {
    if let (Ok(w), Ok(mut r)) = (w.single(), root.single_mut()) {
        **r = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(bounds: Query<&Dimension, With<Bounds>>, mut shell: Query<&mut Node, With<Shell>>) {
    if let (Ok(b), Ok(mut s)) = (bounds.single(), shell.single_mut()) {
        if b.x > 100. && b.y > 100. {
            s.width = px(b.x.min(1020.));
            s.max_height = px(b.y);
        }
    }
}
fn keyboard(
    mut input: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    panel: Option<ResMut<ReportPanel>>,
) {
    let Some(mut panel) = panel else {
        // Do not replay old keyboard input on opening a new modal.
        for _ in input.read() {}
        return;
    };
    for ev in input.read() {
        if ev.state != ButtonState::Pressed || !panel.editing {
            continue;
        }
        let mut next = panel.edit_buffer.clone();
        if ev.key_code == KeyCode::Escape {
            panel.queue(ReportAction::FinishEdit);
            continue;
        }
        if ev.key_code == KeyCode::Backspace {
            next.pop();
        } else if ev.key_code == KeyCode::Enter {
            next.push('\n');
        } else if ev.key_code == KeyCode::KeyA
            && (keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight))
        {
            next.clear();
        } else if let Some(t) = &ev.text {
            if keys.pressed(KeyCode::ControlLeft)
                || keys.pressed(KeyCode::ControlRight)
                || keys.pressed(KeyCode::AltLeft)
                || keys.pressed(KeyCode::AltRight)
            {
                continue;
            }
            // After a line was redacted, discard further characters on that
            // same line until explicit newline or clear. Do not retain a suffix
            // of a password/invitation after a sanitizer replaces its prefix.
            if panel.editing_extra && next.ends_with("[Vertraulicher Inhalt entfernt]") {
                continue;
            }
            next.push_str(t);
        } else {
            continue;
        }
        if panel.editing_extra {
            if let Some(extra) = panel.extra.as_mut() {
                if let Some(safe) = (extra.sanitize)(&next) {
                    extra.safe_text = safe.clone();
                    // Each keystroke has already been sanitized; no raw buffer retained.
                    extra.commands.push_back(ExtraCommand::Text(safe.clone()));
                    panel.session.cancel_review();
                    let trailing: String = next
                        .chars()
                        .rev()
                        .take_while(|c| c.is_whitespace())
                        .take(10)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    panel.edit_buffer = safe;
                    if panel.edit_buffer.len() < 4096
                        && (!panel
                            .edit_buffer
                            .ends_with("[Vertraulicher Inhalt entfernt]")
                            || trailing.contains('\n'))
                    {
                        panel.edit_buffer.push_str(&trailing);
                    }
                    panel.dirty = true;
                }
            }
            continue;
        }
        panel.replace_steps(&next);
        let trailing: String = next
            .chars()
            .rev()
            .take_while(|c| c.is_whitespace())
            .take(10)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        panel.edit_buffer = panel.session.steps().text();
        if panel.session.steps().redacted_count() == 0 && panel.edit_buffer.len() < 4096 {
            panel.edit_buffer.push_str(&trailing);
        }
    }
}
fn release_image(panel: &mut ReportPanel, images: &mut Assets<Image>) {
    if let Some(old) = panel.captured.take() {
        images.remove(old.preview.id());
    }
}
pub(crate) fn process_actions(
    mut commands: Commands,
    panel: Option<ResMut<ReportPanel>>,
    mut images: ResMut<Assets<Image>>,
    mut focus: ResMut<InputFocus>,
) {
    let Some(mut panel) = panel else { return };
    if panel
        .captured
        .as_ref()
        .is_some_and(|c| panel.session.ready_ticket() != Some(c.ticket))
    {
        release_image(&mut panel, &mut images);
        panel.dirty = true;
    }
    while let Some(action) = panel.actions.pop_front() {
        if panel.session.is_closed() {
            continue;
        }
        panel.dirty = true;
        match action {
            ReportAction::Edit => {
                panel.edit_buffer = panel.session.steps().text();
                panel.editing = true;
                panel.editing_extra = false;
                panel.session.cancel_review();
                focus.clear();
                panel.status = (
                    "Bearbeiten: tippen, Rücktaste, Enter; Esc beendet. Strg+A leert.",
                    "Type to edit. Enter starts a new line; Esc finishes. Ctrl+A clears the steps.",
                );
            }
            ReportAction::FinishEdit => {
                panel.editing = false;
                panel.editing_extra = false;
                panel.edit_buffer.clear();
                focus.clear();
                panel.status = (
                    "Vorschau aktualisiert. Potenziell vertrauliche Zeilen sind entfernt.",
                    "Preview updated. Potentially sensitive lines have been removed.",
                );
            }
            ReportAction::ClearSteps => {
                panel.edit_buffer.clear();
                panel.replace_steps("");
                panel.status = ("Schritte geleert.", "Steps cleared.");
            }
            ReportAction::Toggle(group) => {
                panel.session.toggle_metric(group);
                panel.status = (
                    "Freigabe der Messwerte aktualisiert.",
                    "Metric selection updated.",
                );
            }
            ReportAction::OfferImage => {
                release_image(&mut panel, &mut images);
                if panel.target.is_some() && panel.session.offer_image() {
                    panel.status = (
                        "Bild ist optional. Erst separat bestätigen, dann wird aufgenommen.",
                        "Screenshots are optional. Confirm separately before an image is captured.",
                    );
                } else {
                    panel.status = (
                        "Bild gesperrt: keine geprüfte, sensible-freie Ansicht.",
                        "Screenshot blocked: no verified, privacy-safe view.",
                    );
                    let _ = panel.session.offer_image();
                    if panel.target.is_none() {
                        panel.session.remove_image();
                    }
                }
            }
            ReportAction::ConsentImage => {
                if let (Some(ticket), Some(target)) =
                    (panel.session.consent_image(), panel.target.clone())
                {
                    if panel.session.capture_still_authorized(ticket) {
                        panel.capture_requests += 1;
                        panel.status = (
                            "Freigegebenes Bild wird lokal im Speicher erfasst.",
                            "Capturing the approved screenshot in memory on this device.",
                        );
                        let instance = panel.instance;
                        commands.spawn(Screenshot::image(target)).observe(move |event:On<ScreenshotCaptured>,panel:Option<ResMut<ReportPanel>>,mut images:ResMut<Assets<Image>>|{
                            let Some(mut panel) = panel else { return };
                            if panel.instance != instance { return; }
                            if panel.session.accept_image(ticket){
                                release_image(&mut panel,&mut images);
                                let mut img=event.image.clone();
                                img.asset_usage=RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD;
                                let preview=images.add(img.clone());
                                panel.captured=Some(Captured{ticket,image:img,preview});
                                panel.captures_accepted+=1;panel.status=("Bild freigegeben. Vorschau prüfen oder Bild entfernen.", "Screenshot approved. Check the preview or remove the image.");
                            }else{
                                panel.status=("Bild verworfen: Ansicht oder Einwilligung nicht mehr gültig.", "Screenshot discarded: the view or consent is no longer valid.");
                            }
                            panel.dirty=true;
                        });
                    }
                } else {
                    panel.status = (
                        "Keine separate gültige Bildfreigabe.",
                        "Separate screenshot consent is missing or no longer valid.",
                    );
                    if panel.session.view().class == ViewClass::CertifiedIsolated {
                        panel.session.remove_image();
                    } else {
                        let _ = panel.session.offer_image();
                    }
                }
            }
            ReportAction::RemoveImage => {
                panel.session.remove_image();
                release_image(&mut panel, &mut images);
                panel.status = (
                    "Bild entfernt. Bericht bleibt ohne Bild.",
                    "Screenshot removed. The report has no image.",
                );
            }
            ReportAction::Review => {
                panel.editing = false;
                panel.editing_extra = false;
                panel.status = if !panel
                    .extra
                    .as_ref()
                    .is_some_and(|x| x.pending() || x.import_armed || x.jump_rows.is_some())
                    && panel.session.request_review()
                {
                    if panel.session.supplement().is_some() {
                        if let Some(extra) = panel.extra.as_mut() {
                            extra.page = true;
                        }
                    }
                    (
                        "Berichtsvorschau prüfen. Erst Bestätigung schreibt lokale Dateien.",
                        "Check the preview. No files are written until you confirm.",
                    )
                } else {
                    (
                        "Schritte eingeben und offene Bildentscheidung abschließen.",
                        "Enter the steps and finish the screenshot decision first.",
                    )
                };
            }
            ReportAction::CancelReview => {
                panel.session.cancel_review();
                panel.status = (
                    "Speichern abgebrochen. Entwurf bleibt lokal im Speicher.",
                    "Save cancelled. Your draft is still in memory on this device.",
                );
            }
            ReportAction::ConfirmExport => {
                if panel
                    .extra
                    .as_ref()
                    .is_some_and(|x| x.pending() || x.import_armed || x.jump_rows.is_some())
                {
                    panel.session.cancel_review();
                    continue;
                }
                if let Some(plan) = panel.session.confirm_export() {
                    let wanted = plan.image_ticket();
                    let approved = panel
                        .captured
                        .as_ref()
                        .filter(|c| Some(c.ticket) == wanted)
                        .map(|c| (c.ticket, c.image.clone()));
                    let destination = panel.destination.clone();
                    let supplement = plan.supplement().cloned();
                    let result = export_local(
                        &mut panel.session,
                        plan,
                        &destination,
                        approved.map(|(t, img)| {
                            (t, move |path: &std::path::Path| {
                                let pixels = img
                                    .try_into_dynamic()
                                    .map_err(|_| "Bildformat ungültig".to_owned())?;
                                let mut rgb = pixels.to_rgb8();
                                let (w, h) = (rgb.width(), rgb.height());
                                if let Some(extra) = supplement.as_ref() {
                                    extra.paint(t, w, h, rgb.as_mut())?;
                                }
                                rgb.save(path)
                                    .map_err(|_| "PNG konnte nicht gespeichert werden".to_owned())
                            })
                        }),
                    );
                    if result.is_ok() {
                        release_image(&mut panel, &mut images);
                        panel.export_succeeded = true;
                        panel.status = (
                            "Bericht gespeichert. Lokal, ohne Upload.",
                            "Report saved on this device. Nothing was uploaded.",
                        );
                    } else {
                        panel.status = (
                            "Bericht nicht gespeichert. Ziel oder Freigabe prüfen.",
                            "Report not saved. Check the destination and your confirmation.",
                        );
                    }
                } else {
                    panel.status = (
                        "Keine gültige Abschlussbestätigung.",
                        "No valid final confirmation.",
                    );
                }
            }
            ReportAction::Extra(action) => {
                if panel.extra.is_none() {
                    continue;
                }
                panel.session.cancel_review();
                match action {
                    ExtraAction::Open => {
                        panel.extra.as_mut().unwrap().page = true;
                    }
                    ExtraAction::Back => {
                        let extra = panel.extra.as_mut().unwrap();
                        extra.page = false;
                        extra
                            .commands
                            .push_back(ExtraCommand::Action(ExtraAction::CancelImport));
                        panel.editing = false;
                        panel.editing_extra = false;
                        panel.edit_buffer.clear();
                        focus.clear();
                    }
                    ExtraAction::EditText => {
                        panel.edit_buffer = panel.extra.as_ref().unwrap().safe_text.clone();
                        panel.editing = true;
                        panel.editing_extra = true;
                        focus.clear();
                    }
                    ExtraAction::ClearText => {
                        panel.edit_buffer.clear();
                        panel.extra.as_mut().unwrap().safe_text.clear();
                        panel
                            .extra
                            .as_mut()
                            .unwrap()
                            .commands
                            .push_back(ExtraCommand::Action(ExtraAction::ClearText));
                    }
                    action => {
                        panel
                            .extra
                            .as_mut()
                            .unwrap()
                            .commands
                            .push_back(ExtraCommand::Action(action));
                    }
                }
            }
            ReportAction::Discard => {
                panel.session.discard();
                release_image(&mut panel, &mut images);
                panel.editing = false;
                panel.editing_extra = false;
                panel.extra = None;
                panel.edit_buffer.clear();
                panel.discarded = true;
                panel.status = (
                    "Entwurf verworfen. Kein Berichtspaket erstellt.",
                    "Draft discarded. No report was created.",
                );
            }
        }
    }
}
fn row() -> Node {
    Node {
        width: percent(100.),
        flex_direction: FlexDirection::Row,
        column_gap: px(7.),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn col() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(5.),
        min_width: px(0.),
        ..default()
    }
}
fn text(
    p: &mut ChildSpawnerCommands,
    f: &Faces,
    s: impl Into<String>,
    size: f32,
    color: Color,
    bold: bool,
) {
    p.spawn((
        Text::new(s),
        TextFont::from_font_size(size).with_font(if bold {
            f.bold.clone()
        } else {
            f.body.clone()
        }),
        TextColor(color),
        Node {
            min_width: px(0.),
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn mono(p: &mut ChildSpawnerCommands, f: &Faces, s: impl Into<String>, size: f32, color: Color) {
    p.spawn((
        Text::new(s),
        TextFont::from_font_size(size).with_font(f.mono.clone()),
        TextColor(color),
        Node {
            min_width: px(0.),
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn button(
    p: &mut ChildSpawnerCommands,
    f: &Faces,
    label: &str,
    action: ReportAction,
    primary: bool,
    disabled: bool,
) {
    button_named(p, f, label, label, action, primary, disabled);
}
fn button_named(
    p: &mut ChildSpawnerCommands,
    f: &Faces,
    label: &str,
    accessible: &str,
    action: ReportAction,
    primary: bool,
    disabled: bool,
) {
    let mut b = p.spawn((
        Button,
        TabIndex(0),
        ReportActionTag(action),
        bevy::ui::prelude::AccessibleLabel::new(accessible),
        Node {
            padding: UiRect::axes(px(9.), px(6.)),
            min_height: px(31.),
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::all(px(5.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(if disabled {
            SURFACE
        } else if primary {
            WARM
        } else {
            CARD
        }),
        BorderColor::all(if primary && !disabled { WARM } else { LINE }),
    ));
    if disabled {
        b.insert(InteractionDisabled);
    } else {
        b.observe(move |_: On<Activate>, panel: Option<ResMut<ReportPanel>>| {
            if let Some(mut panel) = panel {
                panel.queue(action);
            }
        });
    }
    b.with_children(|c| {
        c.spawn((
            Text::new(label),
            TextFont::from_font_size(13.).with_font(if primary {
                f.bold.clone()
            } else {
                f.body.clone()
            }),
            TextLayout::no_wrap(),
            TextColor(if disabled {
                MUTED
            } else if primary {
                SURFACE
            } else {
                INK
            }),
            Node {
                flex_shrink: 0.,
                ..default()
            },
        ));
    });
}
fn card_node() -> Node {
    Node {
        padding: UiRect::all(px(10.)),
        border: UiRect::all(px(1.)),
        border_radius: BorderRadius::all(px(8.)),
        flex_direction: FlexDirection::Column,
        row_gap: px(6.),
        min_width: px(0.),
        ..default()
    }
}
fn redraw(
    mut commands: Commands,
    panel: Option<ResMut<ReportPanel>>,
    f: Option<Res<Faces>>,
    roots: Query<Entity, With<PanelRoot>>,
) {
    let Some(mut panel) = panel else {
        // A combined studio does not create report controls until a report is opened.
        for e in &roots {
            commands.entity(e).despawn();
        }
        return;
    };
    let Some(f) = f else { return };
    if !panel.dirty {
        return;
    }
    panel.dirty = false;
    for e in &roots {
        commands.entity(e).despawn();
    }
    let p = &*panel;
    let s = &p.session;
    let lang = p.language();
    let tr = |de: &'static str, en: &'static str| lang.text(de, en);
    commands.spawn((PanelRoot,GlobalZIndex(100),UiTargetCamera(p.ui_camera),TabGroup::default(),Node{width:percent(100.),height:percent(100.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()})).with_children(|root|{
        root.spawn((Shell,Node{width:px(825.),max_height:px(452.),height:auto(),padding:UiRect::all(px(12.)),row_gap:px(7.),flex_direction:FlexDirection::Column,
                border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(10.)),..default()},BackgroundColor(SURFACE),BorderColor::all(LINE))).with_children(|shell|{
            shell.spawn(row()).with_children(|top|{
                top.spawn(Node{flex_grow:1.,..col()}).with_children(|heading|{
                    mono(heading,&f,tr("EISPLANET  /  LOKALER PLAYTEST", "EISPLANET  /  LOCAL PLAYTEST"),12.,ICE);
                    text(heading,&f,if p.export_succeeded{tr("Bericht gespeichert", "Report saved")}else if p.discarded{tr("Entwurf verworfen", "Draft discarded")}else{tr("Fehlerbericht", "Bug report")},25.,INK,true);
                });
                top.spawn((Text::new(tr("OFFLINE / PRIVAT", "OFFLINE / PRIVATE")),TextLayout::no_wrap(),TextFont::from_font_size(11.).with_font(f.mono.clone()),TextColor(WARM),Node{flex_shrink:0.,..default()}));
            });
            if s.is_closed(){
                shell.spawn((card_node(),BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|c|{
                    text(c,&f,p.panel_status(),19.,INK,true);
                    text(c,&f,if p.export_succeeded{tr("Der freigegebene Bericht kann lokal geöffnet werden.", "You can open the approved report on this device.")}else{tr("Keine Daten wurden in einen Berichtsordner geschrieben.", "No data was written to a report folder.")},15.,MUTED,false);
                });
                return;
            }
            mono(shell,&f,format!("Build {}  /  {}  |  {}",s.build().version(),s.build().commit(),lang.scene(s.scene())),12.,MUTED);
            if let Some(extra)=p.extra.as_ref().filter(|x|x.page) {
                shell.spawn((ScrollArea,Node{height:px(260.),min_height:px(90.),width:percent(100.),overflow:Overflow::scroll_y(),flex_direction:FlexDirection::Column,row_gap:px(7.),..card_node()},BackgroundColor(COZY_PAPER),BorderColor::all(COZY_ACCENT))).with_children(|body|{
                    text(body,&f,tr("Freiwilliger Fundort / Feedback", "Optional location / feedback"),18.,COZY_INK,true);
                    if !s.reviewing(){
                        body.spawn(Node{flex_wrap:FlexWrap::Wrap,..row()}).with_children(|r|{
                            for (i,(de,en)) in extra.category_labels.iter().enumerate(){let on=extra.selected_category==Some(i as u8);let label=format!("{} {}",if on{"[x]"}else{"[ ]"},lang.text(de,en));button(r,&f,&label,ReportAction::Extra(ExtraAction::Category(i as u8)),on,false);}
                        });
                        body.spawn(Node{flex_wrap:FlexWrap::Wrap,..row()}).with_children(|r|{
                            button(r,&f,if p.editing{tr("Fertig","Done")}else{tr("Freitext bearbeiten","Edit feedback")},if p.editing{ReportAction::FinishEdit}else{ReportAction::Extra(ExtraAction::EditText)},false,false);
                            button(r,&f,tr("Leeren","Clear"),ReportAction::Extra(ExtraAction::ClearText),false,false);
                            button(r,&f,if extra.location_selected{tr("Fundort entfernen","Remove location")}else{tr("Aktuellen Fundort beifügen","Include current location")},ReportAction::Extra(ExtraAction::Location),extra.location_selected,false);
                        });
                        if p.editing && p.editing_extra {text(body,&f,tr("Tippen; Enter = Zeile, Esc = fertig, Strg+A = leeren.","Type; Enter = new line, Esc = finish, Ctrl+A = clear."),12.,COZY_ACCENT,false);}
                        if s.ready_ticket().is_some(){
                            if let Some(c)=p.captured.as_ref(){body.spawn((ImageNode::new(c.preview.clone()),Node{width:px(250.),height:px(140.),flex_shrink:0.,..default()}));}
                            text(body,&f,tr("Bildbereich markieren (bereits freigegebenes Bild)","Mark an area (already-approved image)"),13.,COZY_INK,false);
                            for y in 0..3{body.spawn(row()).with_children(|r|{for x in 0..3{let i=y*3+x;button(r,&f,&format!("{}{}",["A","B","C"][y as usize],x+1),ReportAction::Extra(ExtraAction::Mark(i)),extra.mark==Some(i),false);}});}
                            button(body,&f,tr("Markierung entfernen","Remove marker"),ReportAction::Extra(ExtraAction::RemoveMark),false,false);
                        }
                    }
                    if let Some(sup)=s.supplement(){for (k,v) in sup.rows(lang==ReportLanguage::En){text(body,&f,format!("{k}: {v}"),13.,COZY_INK,false);}}else{text(body,&f,tr("Nichts zusätzlich ausgewählt.","Nothing additionally selected."),13.,COZY_ACCENT,false);}
                    if s.reviewing(){
                        if let Some(c)=p.captured.as_ref().filter(|c|s.ready_ticket()==Some(c.ticket)){body.spawn((ImageNode::new(c.preview.clone()),Node{width:px(250.),height:px(140.),flex_shrink:0.,..default()}));}
                        text(body,&f,tr("Diese Angaben werden lokal zusätzlich in fundort.toml gespeichert.","These fields are additionally saved locally in fundort.toml."),13.,COZY_INK,true);
                    }else if extra.import_allowed {
                        if let Some(rows)=&extra.jump_rows {for(k,v)in rows{text(body,&f,format!("{}: {}",k,v),13.,COZY_INK,true);}body.spawn(row()).with_children(|r|{button(r,&f,tr("Nur Kamera springen","Move camera only"),ReportAction::Extra(ExtraAction::ConfirmJump),true,false);button(r,&f,tr("Abbrechen","Cancel"),ReportAction::Extra(ExtraAction::CancelJump),false,false);});}
                        else if extra.import_armed {text(body,&f,tr("Eine lokale fundort.toml in dieses Fenster ziehen. Noch kein Sprung.","Drop one local fundort.toml onto this window. No jump yet."),13.,COZY_INK,true);button(body,&f,tr("Import abbrechen","Cancel import"),ReportAction::Extra(ExtraAction::CancelImport),false,false);}
                        else {button(body,&f,tr("Fundort in Testkopie öffnen","Open location in test copy"),ReportAction::Extra(ExtraAction::Import),false,false);}
                    }
                });
            }else{
            shell.spawn(Node{width:percent(100.),column_gap:px(8.),flex_direction:FlexDirection::Row,min_height:px(0.),flex_shrink:1.,..default()}).with_children(|body|{
                body.spawn((Node{flex_grow:1.55,flex_basis:px(0.),..card_node()},BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|left|{
                    left.spawn(row()).with_children(|title|{
                        title.spawn(Node{flex_grow:1.,..col()}).with_children(|a|text(a,&f,tr("Reproduzierbare Schritte", "Steps to reproduce"),17.,INK,true));
                        button(title,&f,if p.editing{tr("Fertig", "Done")}else{tr("Bearbeiten", "Edit")},if p.editing{ReportAction::FinishEdit}else{ReportAction::Edit},false,false);
                        if p.editing{button(title,&f,tr("Leeren", "Clear"),ReportAction::ClearSteps,false,false);}
                    });
                    left.spawn((ScrollArea,Node{width:percent(100.),height:px(77.),min_height:px(70.),max_height:px(112.),overflow:Overflow::scroll_y(),padding:UiRect::all(px(8.)),flex_direction:FlexDirection::Column,align_items:AlignItems::Stretch,flex_shrink:0.,
                        border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(5.)),..default()},
                        BackgroundColor(SURFACE),BorderColor::all(if p.editing{ICE}else{LINE}))).with_children(|area|{
                        let steps=lang.steps_for_display(s.steps());
                        let show=if steps.is_empty(){tr("Schritte eingeben …", "Enter steps …").to_owned()}else if p.editing{format!("{steps} ▌")}else{steps};
                        // A width-constrained column avoids Taffy's zero-width scroll child.
                        // Separate rows keep the manually entered safe lines visible and reviewable.
                        for line in show.lines() {
                            area.spawn((Text::new(line),TextFont::from_font_size(14.).with_font(f.body.clone()),TextColor(if s.steps().is_empty(){MUTED}else{INK}),Node{width:percent(100.),flex_shrink:0.,..default()}));
                        }
                    });
                    if s.steps().redacted_count()>0 {text(left,&f,format!("{} {}",s.steps().redacted_count(),if s.steps().redacted_count()==1 {
                        tr("vertrauliche Zeile entfernt.", "sensitive line removed.")
                    }else{tr("vertrauliche Zeilen entfernt.", "sensitive lines removed.")}),12.,ALERT,true);}
                    text(left,&f,tr("Messwerte freiwillig auswählen", "Optional metrics"),16.,INK,true);
                    left.spawn(Node{flex_direction:FlexDirection::Row,flex_wrap:FlexWrap::Wrap,column_gap:px(4.),row_gap:px(4.),..default()}).with_children(|buttons|{
                        for group in MetricGroup::ALL{
                            let selected=s.selection().contains(group);
                            let name=format!("{} {}",if selected{"[x]"}else{"[ ]"},lang.group(group));
                            let spoken=format!("{}: {}",lang.group(group),if selected{tr("ausgewählt","selected")}else{tr("nicht ausgewählt","not selected")});
                            button_named(buttons,&f,&name,&spoken,ReportAction::Toggle(group),selected,false);
                        }
                    });
                    left.spawn((ScrollArea,Node{height:px(89.),min_height:px(89.),overflow:Overflow::scroll_y(),flex_direction:FlexDirection::Column,row_gap:px(1.),flex_shrink:0.,..default()})).with_children(|stats|{
                        let rows=s.rows();
                        if rows.is_empty(){text(stats,&f,tr("Keine Messwerte ausgewählt.", "No metrics selected."),13.,MUTED,false);}
                        for(k,v)in rows{mono(stats,&f,lang.metric_line(k,&v),12.,ICE);}
                    });
                });
                body.spawn((Node{flex_grow:1.,flex_basis:px(0.),..card_node()},BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|right|{
                    text(right,&f,tr("Freiwilliger Screenshot", "Optional screenshot"),17.,INK,true);
                    let ready=p.captured.as_ref().filter(|c|s.ready_ticket()==Some(c.ticket));
                    if let Some(c)=ready {
                        right.spawn((ImageNode::new(c.preview.clone()),Node{width:percent(100.),height:px(120.),flex_shrink:0.,..default()}));
                        text(right,&f,tr("Separat freigegeben · geprüft", "Approved separately · verified"),13.,ICE,true);
                        button(right,&f,tr("Bild entfernen", "Remove screenshot"),ReportAction::RemoveImage,false,false);
                    }else{
                        right.spawn((Node{height:px(96.),width:percent(100.),padding:UiRect::all(px(10.)),flex_direction:FlexDirection::Column,align_items:AlignItems::Stretch,justify_content:JustifyContent::Center,flex_shrink:0.,border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(5.)),..default()},
                            BackgroundColor(SURFACE),BorderColor::all(LINE))).with_children(|photo|{
                            let note=match s.image_state(){ImageState::Pending=>tr("Aufnahme im Speicher …", "Capturing in memory …"),ImageState::AwaitingConsent=>tr("Erst nach separater Zustimmung wird ein Bild aufgenommen.", "No image is captured until you consent separately."),ImageState::Blocked=>tr("Gesperrt: vertrauliche oder unbekannte Ansicht.", "Blocked: sensitive or unverified view."),_=>tr("Kein Bild aufgenommen.", "No screenshot taken.")};
                            photo.spawn((Text::new(note),TextLayout::justify(Justify::Center),TextFont::from_font_size(14.).with_font(f.body.clone()),TextColor(MUTED),Node{width:percent(100.),flex_shrink:0.,..default()}));
                        });
                        match s.image_state(){
                            ImageState::AwaitingConsent=>{button(right,&f,tr("Bild separat bestätigen", "Confirm screenshot separately"),ReportAction::ConsentImage,true,false);button(right,&f,tr("Ohne Bild", "Continue without image"),ReportAction::RemoveImage,false,false);}
                            ImageState::Pending=>{button(right,&f,tr("Aufnahme abbrechen", "Cancel capture"),ReportAction::RemoveImage,false,false);}
                            _=>{
                                let unsafe_view=s.view().class!=ViewClass::CertifiedIsolated||p.target.is_none();
                                button(right,&f,if unsafe_view{tr("Bild gesperrt", "Screenshot blocked")}else{tr("Bild hinzufügen", "Add screenshot")},ReportAction::OfferImage,false,unsafe_view);
                            }
                        }
                    }
                    right.spawn((Text::new(tr("Keine Codes, Adressen, vollständigen Saves oder Tokens. Keine automatische Übertragung.", "No codes, addresses, full saves or tokens. Nothing is sent automatically.")),TextFont::from_font_size(12.).with_font(f.body.clone()),TextColor(MUTED),Node{width:percent(100.),flex_shrink:0.,..default()}));
                });
            });
            }
            text(shell,&f,p.panel_status(),13.,if s.reviewing(){WARM}else{ICE},false);
            shell.spawn(Node{flex_wrap:FlexWrap::Wrap,..row()}).with_children(|foot|{
                if s.reviewing(){
                    button(foot,&f,tr("Lokal speichern bestätigen", "Confirm local save"),ReportAction::ConfirmExport,true,false);
                    button(foot,&f,tr("Zurück zur Vorschau", "Back to preview"),ReportAction::CancelReview,false,false);
                }else{
                    button(foot,&f,tr("Bericht prüfen", "Review report"),ReportAction::Review,true,p.editing);
                }
                if let Some(extra)=&p.extra{button(foot,&f,if extra.page{tr("Schritte / Messwerte","Steps / metrics")}else{tr("Fundort / Feedback","Location / feedback")},ReportAction::Extra(if extra.page{ExtraAction::Back}else{ExtraAction::Open}),false,p.editing);}
                button(foot,&f,tr("Entwurf verwerfen", "Discard draft"),ReportAction::Discard,false,false);
                foot.spawn(Node{flex_grow:1.,..col()}).with_children(|c|mono(c,&f,tr("KEIN UPLOAD", "NO UPLOAD"),11.,MUTED));
            });
        });
    });
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    fn panel() -> ReportPanel {
        ReportPanel::new(
            ReportSession::new(
                BuildId::new("0.1.0", &"a".repeat(40)).unwrap(),
                super::super::data::Scene::HomeBase,
                NumericMetrics::default(),
            ),
            PathBuf::from("unused-test-destination"),
            None,
            Entity::PLACEHOLDER,
        )
    }

    #[test]
    fn report_controls_relabel_live_without_releasing_data_or_capture() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::ui::prelude::AccessibleLabel;
        fn strings(world: &mut World) -> Vec<String> {
            world
                .query::<&Text>()
                .iter(world)
                .map(|t| t.0.clone())
                .collect()
        }
        let mut world = World::new();
        let camera = world.spawn_empty().id();
        let mut panel = panel();
        panel.ui_camera = camera;
        assert_eq!(panel.language(), ReportLanguage::De);
        panel.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::Sensitive,
        });
        panel.replace_steps("Open gate\ninvite: DO-NOT-SHOW");
        // This fixture is actually written by ConfirmExport, *only* after Review.
        // Never point a CPU test at a user's profile or preexisting report.
        let destination = std::env::temp_dir().join(format!(
            "eisplanet-locale-report-{}-{}",
            std::process::id(),
            panel.instance
        ));
        assert!(!destination.exists());
        panel.destination = destination.clone();
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(InputFocus::default());
        world.insert_resource(Faces {
            body: default(),
            bold: default(),
            mono: default(),
        });
        world.insert_resource(panel);
        world.run_system_once(redraw).unwrap();
        assert!(strings(&mut world).iter().any(|s| s == "Fehlerbericht"));
        let original_instance = world.resource::<ReportPanel>().instance;
        let p = &mut *world.resource_mut::<ReportPanel>();
        p.set_language(ReportLanguage::En);
        assert!(p.panel_status().starts_with("Screenshot blocked"));
        for g in MetricGroup::ALL {
            p.queue(ReportAction::Toggle(g));
        }
        p.queue(ReportAction::Review);
        world.run_system_once(process_actions).unwrap();
        world.run_system_once(redraw).unwrap();
        let labels = strings(&mut world);
        for expected in [
            "Bug report",
            "Steps to reproduce",
            "Open gate",
            "[Sensitive content removed]",
            "1 sensitive line removed.",
            "Frames in window: not available",
            "GPU render graph (not utilization): not available",
            "Process CPU: not available",
            "Process RAM: not available",
            "RTT (measured): not available",
            "Network received: not available",
            "Confirm local save",
            "NO UPLOAD",
            "Screenshot blocked",
        ] {
            assert!(
                labels.iter().any(|s| s == expected),
                "{expected} not in {labels:?}"
            );
        }
        assert!(!labels.iter().any(|s| s.contains("DO-NOT-SHOW")
            || s.contains("Fehlerbericht")
            || s.contains("Vertraulicher Inhalt entfernt")));
        let mut q = world.query::<(
            &ReportActionTag,
            &AccessibleLabel,
            Option<&InteractionDisabled>,
        )>();
        assert!(
            q.iter(&world)
                .any(|(tag, label, off)| tag.0 == ReportAction::OfferImage
                    && label.0 == "Screenshot blocked"
                    && off.is_some())
        );
        assert!(q.iter(&world).any(|(tag, label, _)| tag.0
            == ReportAction::Toggle(MetricGroup::Network)
            && label.0 == "Network: selected"));
        let p = &mut *world.resource_mut::<ReportPanel>();
        let rows_before = p.session.rows();
        p.set_language(ReportLanguage::De);
        assert_eq!(original_instance, p.instance);
        assert!(!destination.exists() && p.session.reviewing());
        assert_eq!(p.capture_requests, 0);
        assert_eq!(p.session.view().class, ViewClass::Sensitive);
        assert_eq!(p.session.rows(), rows_before);
        assert_eq!(
            p.session.steps().text(),
            "Open gate\n[Vertraulicher Inhalt entfernt]"
        );
        world.run_system_once(redraw).unwrap();
        assert!(
            strings(&mut world)
                .iter()
                .any(|s| s == "Lokal speichern bestätigen")
        );
        // Export same consented selection with either presentation language. Neither
        // text nor HTML is localized, and no new file type or private input leaks.
        let second_destination = destination.with_extension("second");
        assert!(!second_destination.exists());
        let mut second = panel_for_export(&world, second_destination.clone(), ReportLanguage::De);
        second.queue(ReportAction::ConfirmExport);
        let first = &mut *world.resource_mut::<ReportPanel>();
        first.set_language(ReportLanguage::En);
        first.queue(ReportAction::ConfirmExport);
        world.run_system_once(process_actions).unwrap();
        assert!(world.resource::<ReportPanel>().export_succeeded);
        world.insert_resource(second);
        world.run_system_once(process_actions).unwrap();
        assert!(world.resource::<ReportPanel>().export_succeeded);
        for file in ["report.txt", "report.html"] {
            let en = std::fs::read(destination.join(file)).unwrap();
            let de = std::fs::read(second_destination.join(file)).unwrap();
            assert_eq!(en, de);
            let text = std::str::from_utf8(&de).unwrap();
            assert!(
                text.contains("Vertraulicher Inhalt entfernt") && !text.contains("DO-NOT-SHOW")
            );
            std::fs::remove_file(destination.join(file)).unwrap();
            std::fs::remove_file(second_destination.join(file)).unwrap();
        }
        for directory in [destination, second_destination] {
            std::fs::remove_dir(directory).unwrap(); // fails if any image or extra file exists
        }
    }

    fn panel_for_export(world: &World, dest: PathBuf, language: ReportLanguage) -> ReportPanel {
        let session = world.resource::<ReportPanel>().session.clone();
        let mut panel = ReportPanel::new(session, dest, None, Entity::PLACEHOLDER);
        panel.set_language(language);
        panel
    }

    #[test]
    fn detached_draft_releases_preview_and_reopened_instance_differs() {
        let mut old = panel();
        let mut images = Assets::<Image>::default();
        old.session.edit_steps("Open gate");
        old.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::CertifiedIsolated,
        });
        assert!(old.session.offer_image());
        let ticket = old.session.consent_image().unwrap();
        assert!(old.session.accept_image(ticket));
        let image = Image::default();
        let preview = images.add(image.clone());
        let id = preview.id();
        old.captured = Some(Captured {
            ticket,
            image,
            preview,
        });
        old.editing = true;
        old.edit_buffer.push_str("Unconfirmed");
        old.queue(ReportAction::ConfirmExport);
        old.abort_and_release(&mut images);
        assert!(old.session.is_closed() && old.discarded && !old.export_succeeded);
        assert!(old.session.ready_ticket().is_none() && old.captured.is_none());
        assert!(images.get(id).is_none());
        assert!(!old.editing && old.edit_buffer.is_empty() && old.actions.is_empty());
        let reopened = panel();
        assert_ne!(old.instance, reopened.instance);
        assert!(reopened.session.ready_ticket().is_none() && !reopened.session.is_closed());
    }
}
