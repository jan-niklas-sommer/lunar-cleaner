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
    edit_buffer: String,
    dirty: bool,
    status: &'static str,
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
            edit_buffer: String::new(),
            dirty: true,
            status: "Nur ausgewählte Daten bleiben im lokalen Bericht.",
            capture_requests: 0,
            captures_accepted: 0,
            export_succeeded: false,
            discarded: false,
        }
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
            self.status = "Bild gesperrt: sensible oder nicht geprüfte Ansicht.";
        }
        self.dirty = true;
    }
    pub fn editing(&self) -> bool {
        self.editing
    }
    pub fn panel_status(&self) -> &'static str {
        self.status
    }
    /// A host can detach this modal at any time. Explicitly discard any unconfirmed
    /// draft, cancel pending image tickets, and release the preview image before removal.
    /// A successful export remains closed/saved; never remove its local package.
    pub fn abort_and_release(&mut self, images: &mut Assets<Image>) {
        if !self.session.is_closed() {
            self.session.discard();
            self.discarded = true;
            self.status = "Entwurf verworfen. Kein Berichtspaket erstellt.";
        }
        release_image(self, images);
        self.actions.clear();
        self.editing = false;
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
            next.push_str(t);
        } else {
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
fn process_actions(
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
                panel.session.cancel_review();
                focus.clear();
                panel.status = "Bearbeiten: tippen, Rücktaste, Enter; Esc beendet. Strg+A leert.";
            }
            ReportAction::FinishEdit => {
                panel.editing = false;
                focus.clear();
                panel.status =
                    "Vorschau aktualisiert. Potenziell vertrauliche Zeilen sind entfernt.";
            }
            ReportAction::ClearSteps => {
                panel.edit_buffer.clear();
                panel.replace_steps("");
                panel.status = "Schritte geleert.";
            }
            ReportAction::Toggle(group) => {
                panel.session.toggle_metric(group);
                panel.status = "Freigabe der Messwerte aktualisiert.";
            }
            ReportAction::OfferImage => {
                release_image(&mut panel, &mut images);
                if panel.target.is_some() && panel.session.offer_image() {
                    panel.status =
                        "Bild ist optional. Erst separat bestätigen, dann wird aufgenommen.";
                } else {
                    panel.status = "Bild gesperrt: keine geprüfte, sensible-freie Ansicht.";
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
                        panel.status = "Freigegebenes Bild wird lokal im Speicher erfasst.";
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
                                panel.captures_accepted+=1;panel.status="Bild freigegeben. Vorschau prüfen oder Bild entfernen.";
                            }else{
                                panel.status="Bild verworfen: Ansicht oder Einwilligung nicht mehr gültig.";
                            }
                            panel.dirty=true;
                        });
                    }
                } else {
                    panel.status = "Keine separate gültige Bildfreigabe.";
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
                panel.status = "Bild entfernt. Bericht bleibt ohne Bild.";
            }
            ReportAction::Review => {
                panel.editing = false;
                panel.status = if panel.session.request_review() {
                    "Berichtsvorschau prüfen. Erst Bestätigung schreibt lokale Dateien."
                } else {
                    "Schritte eingeben und offene Bildentscheidung abschließen."
                };
            }
            ReportAction::CancelReview => {
                panel.session.cancel_review();
                panel.status = "Speichern abgebrochen. Entwurf bleibt lokal im Speicher.";
            }
            ReportAction::ConfirmExport => {
                if let Some(plan) = panel.session.confirm_export() {
                    let wanted = plan.image_ticket();
                    let approved = panel
                        .captured
                        .as_ref()
                        .filter(|c| Some(c.ticket) == wanted)
                        .map(|c| (c.ticket, c.image.clone()));
                    let destination = panel.destination.clone();
                    let result = export_local(
                        &mut panel.session,
                        plan,
                        &destination,
                        approved.map(|(t, img)| {
                            (t, move |path: &std::path::Path| {
                                let pixels = img
                                    .try_into_dynamic()
                                    .map_err(|_| "Bildformat ungültig".to_owned())?;
                                pixels
                                    .to_rgb8()
                                    .save(path)
                                    .map_err(|_| "PNG konnte nicht gespeichert werden".to_owned())
                            })
                        }),
                    );
                    if result.is_ok() {
                        release_image(&mut panel, &mut images);
                        panel.export_succeeded = true;
                        panel.status = "Bericht gespeichert. Lokal, ohne Upload.";
                    } else {
                        panel.status = "Bericht nicht gespeichert. Ziel oder Freigabe prüfen.";
                    }
                } else {
                    panel.status = "Keine gültige Abschlussbestätigung.";
                }
            }
            ReportAction::Discard => {
                panel.session.discard();
                release_image(&mut panel, &mut images);
                panel.editing = false;
                panel.edit_buffer.clear();
                panel.discarded = true;
                panel.status = "Entwurf verworfen. Kein Berichtspaket erstellt.";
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
    let mut b = p.spawn((
        Button,
        TabIndex(0),
        ReportActionTag(action),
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
    commands.spawn((PanelRoot,GlobalZIndex(100),UiTargetCamera(p.ui_camera),TabGroup::default(),Node{width:percent(100.),height:percent(100.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()})).with_children(|root|{
        root.spawn((Shell,Node{width:px(825.),max_height:px(452.),height:auto(),padding:UiRect::all(px(12.)),row_gap:px(7.),flex_direction:FlexDirection::Column,
                border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(10.)),..default()},BackgroundColor(SURFACE),BorderColor::all(LINE))).with_children(|shell|{
            shell.spawn(row()).with_children(|top|{
                top.spawn(Node{flex_grow:1.,..col()}).with_children(|heading|{
                    mono(heading,&f,"EISPLANET  /  LOKALER PLAYTEST",12.,ICE);
                    text(heading,&f,if p.export_succeeded{"Bericht gespeichert"}else if p.discarded{"Entwurf verworfen"}else{"Fehlerbericht"},25.,INK,true);
                });
                top.spawn((Text::new("OFFLINE / PRIVAT"),TextLayout::no_wrap(),TextFont::from_font_size(11.).with_font(f.mono.clone()),TextColor(WARM),Node{flex_shrink:0.,..default()}));
            });
            if s.is_closed(){
                shell.spawn((card_node(),BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|c|{
                    text(c,&f,p.status,19.,INK,true);
                    text(c,&f,if p.export_succeeded{"Der freigegebene Bericht kann lokal geöffnet werden."}else{"Keine Daten wurden in einen Berichtsordner geschrieben."},15.,MUTED,false);
                });
                return;
            }
            mono(shell,&f,format!("Build {}  /  {}  |  {}",s.build().version(),s.build().commit(),s.scene().label()),12.,MUTED);
            shell.spawn(Node{width:percent(100.),column_gap:px(8.),flex_direction:FlexDirection::Row,min_height:px(0.),flex_shrink:1.,..default()}).with_children(|body|{
                body.spawn((Node{flex_grow:1.55,flex_basis:px(0.),..card_node()},BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|left|{
                    left.spawn(row()).with_children(|title|{
                        title.spawn(Node{flex_grow:1.,..col()}).with_children(|a|text(a,&f,"Reproduzierbare Schritte",17.,INK,true));
                        button(title,&f,if p.editing{"Fertig"}else{"Bearbeiten"},if p.editing{ReportAction::FinishEdit}else{ReportAction::Edit},false,false);
                        if p.editing{button(title,&f,"Leeren",ReportAction::ClearSteps,false,false);}
                    });
                    left.spawn((ScrollArea,Node{width:percent(100.),height:px(77.),min_height:px(70.),max_height:px(112.),overflow:Overflow::scroll_y(),padding:UiRect::all(px(8.)),flex_direction:FlexDirection::Column,align_items:AlignItems::Stretch,flex_shrink:0.,
                        border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(5.)),..default()},
                        BackgroundColor(SURFACE),BorderColor::all(if p.editing{ICE}else{LINE}))).with_children(|area|{
                        let steps=s.steps().text();
                        let show=if steps.is_empty(){"Schritte eingeben …".to_owned()}else if p.editing{format!("{steps} ▌")}else{steps};
                        // A width-constrained column avoids Taffy's zero-width scroll child.
                        // Separate rows keep the manually entered safe lines visible and reviewable.
                        for line in show.lines() {
                            area.spawn((Text::new(line),TextFont::from_font_size(14.).with_font(f.body.clone()),TextColor(if s.steps().is_empty(){MUTED}else{INK}),Node{width:percent(100.),flex_shrink:0.,..default()}));
                        }
                    });
                    if s.steps().redacted_count()>0 {text(left,&f,format!("{} vertrauliche Zeile(n) entfernt.",s.steps().redacted_count()),12.,ALERT,true);}
                    text(left,&f,"Messwerte freiwillig auswählen",16.,INK,true);
                    left.spawn(Node{flex_direction:FlexDirection::Row,flex_wrap:FlexWrap::Wrap,column_gap:px(4.),row_gap:px(4.),..default()}).with_children(|buttons|{
                        for group in MetricGroup::ALL{
                            let selected=s.selection().contains(group);
                            let name=format!("{} {}",if selected{"[x]"}else{"[ ]"},group.label());
                            button(buttons,&f,&name,ReportAction::Toggle(group),selected,false);
                        }
                    });
                    left.spawn((ScrollArea,Node{height:px(89.),min_height:px(89.),overflow:Overflow::scroll_y(),flex_direction:FlexDirection::Column,row_gap:px(1.),flex_shrink:0.,..default()})).with_children(|stats|{
                        let rows=s.rows();
                        if rows.is_empty(){text(stats,&f,"Keine Messwerte ausgewählt.",13.,MUTED,false);}
                        for(k,v)in rows{mono(stats,&f,format!("{k}: {v}"),12.,ICE);}
                    });
                });
                body.spawn((Node{flex_grow:1.,flex_basis:px(0.),..card_node()},BackgroundColor(CARD),BorderColor::all(LINE))).with_children(|right|{
                    text(right,&f,"Freiwilliger Screenshot",17.,INK,true);
                    let ready=p.captured.as_ref().filter(|c|s.ready_ticket()==Some(c.ticket));
                    if let Some(c)=ready {
                        right.spawn((ImageNode::new(c.preview.clone()),Node{width:percent(100.),height:px(120.),flex_shrink:0.,..default()}));
                        text(right,&f,"Separat freigegeben · geprüft",13.,ICE,true);
                        button(right,&f,"Bild entfernen",ReportAction::RemoveImage,false,false);
                    }else{
                        right.spawn((Node{height:px(96.),width:percent(100.),padding:UiRect::all(px(10.)),flex_direction:FlexDirection::Column,align_items:AlignItems::Stretch,justify_content:JustifyContent::Center,flex_shrink:0.,border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(5.)),..default()},
                            BackgroundColor(SURFACE),BorderColor::all(LINE))).with_children(|photo|{
                            let note=match s.image_state(){ImageState::Pending=>"Aufnahme im Speicher …",ImageState::AwaitingConsent=>"Erst nach separater Zustimmung wird ein Bild aufgenommen.",ImageState::Blocked=>"Gesperrt: vertrauliche oder unbekannte Ansicht.",_=>"Kein Bild aufgenommen."};
                            photo.spawn((Text::new(note),TextLayout::justify(Justify::Center),TextFont::from_font_size(14.).with_font(f.body.clone()),TextColor(MUTED),Node{width:percent(100.),flex_shrink:0.,..default()}));
                        });
                        match s.image_state(){
                            ImageState::AwaitingConsent=>{button(right,&f,"Bild separat bestätigen",ReportAction::ConsentImage,true,false);button(right,&f,"Ohne Bild",ReportAction::RemoveImage,false,false);}
                            ImageState::Pending=>{button(right,&f,"Aufnahme abbrechen",ReportAction::RemoveImage,false,false);}
                            _=>{
                                let unsafe_view=s.view().class!=ViewClass::CertifiedIsolated||p.target.is_none();
                                button(right,&f,if unsafe_view{"Bild gesperrt"}else{"Bild hinzufügen"},ReportAction::OfferImage,false,unsafe_view);
                            }
                        }
                    }
                    right.spawn((Text::new("Keine Codes, Adressen, vollständigen Saves oder Tokens. Keine automatische Übertragung."),TextFont::from_font_size(12.).with_font(f.body.clone()),TextColor(MUTED),Node{width:percent(100.),flex_shrink:0.,..default()}));
                });
            });
            text(shell,&f,p.status,13.,if s.reviewing(){WARM}else{ICE},false);
            shell.spawn(Node{flex_wrap:FlexWrap::Wrap,..row()}).with_children(|foot|{
                if s.reviewing(){
                    button(foot,&f,"Lokal speichern bestätigen",ReportAction::ConfirmExport,true,false);
                    button(foot,&f,"Zurück zur Vorschau",ReportAction::CancelReview,false,false);
                }else{
                    button(foot,&f,"Bericht prüfen",ReportAction::Review,true,p.editing);
                }
                button(foot,&f,"Entwurf verwerfen",ReportAction::Discard,false,false);
                foot.spawn(Node{flex_grow:1.,..col()}).with_children(|c|mono(c,&f,"KEIN UPLOAD",11.,MUTED));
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
