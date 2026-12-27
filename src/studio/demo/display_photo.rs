//! E189 local display/photo adapters. No world/player state writes or persistent second camera.
use super::{DemoCamera, DemoPanel, DemoPaths, DemoSet, DemoState, DemoWorldFeed};
use crate::studio::{
    display::{self, DisplayDraft, Field, Palette, Profile, Settings, Status, Vision},
    locale::Language,
    photo::{self, CaptureGate, PhotoSession, Snapshot, Surface, Ticket},
};
use bevy::{
    camera::{Exposure, Hdr, RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    ecs::hierarchy::ChildSpawnerCommands,
    input::mouse::AccumulatedMouseMotion,
    input_focus::{FocusCause, InputFocus},
    light::VolumetricFog,
    pbr::DistanceFog,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::{
            ColorGrading,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
    ui::{InteractionDisabled, IsDefaultUiCamera, UiTargetCamera},
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::path::PathBuf;
const BG: Color = Color::srgba(0.028, 0.065, 0.096, 0.98);
const CARD: Color = Color::srgb(0.063, 0.115, 0.153);
const TEXT: Color = Color::srgb(0.94, 0.97, 0.99);
const DIM: Color = Color::srgb(0.77, 0.85, 0.89);
const EDGE: Color = Color::srgb(0.23, 0.42, 0.49);
#[derive(Component)]
struct SettingsRoot;
#[derive(Component)]
struct RiskRoot;
#[derive(Component)]
struct PhotoRoot;
#[derive(Component)]
struct GridRoot;
#[derive(Component)]
struct Shell;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct StateText;
#[derive(Component)]
struct HelpText;
#[derive(Component)]
struct Countdown;
#[derive(Component)]
struct LensText;
#[derive(Component)]
struct NoticeText;
#[derive(Component)]
struct FieldValue(Field);
#[derive(Component)]
struct Sample(usize);
#[derive(Component)]
struct ExtraSymbol;
#[derive(Component)]
struct WarningGlyph;
#[derive(Component)]
struct SettingsSurface;
#[derive(Component)]
struct CardSurface;
#[derive(Component)]
struct Caption(Label);
#[derive(Component)]
struct PhotoRenderCam;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
enum Action {
    Change(Field),
    Preview,
    Apply,
    Cancel,
    Keep,
    Revert,
    PhotoGrid,
    PhotoHud,
    PhotoSave,
    PhotoExit,
}
#[derive(Clone, Copy, Debug)]
enum Label {
    SettingsTitle,
    Graphics,
    Access,
    Field(Field),
    Action(Action),
    Ice(usize),
    PhotoTitle,
    PhotoHelp,
    RiskTitle,
    RiskHelp,
}
#[derive(Resource, Default)]
pub struct DisplayPhotoState {
    draft: Option<DisplayDraft>,
    prior_focus: Option<Entity>,
    last_panel: Option<DemoPanel>,
    screen_request_at: Option<f64>,
    screen_verified: bool,
    applied: Option<Settings>,
    original_pixel_size: Option<(u32, u32)>,
    photo: Option<PhotoSession>,
    photo_generation: u64,
    gate: CaptureGate,
    job: Option<CaptureJob>,
    nonce: u64,
    shot_count: u32,
    notice: String,
    actions: Vec<Action>,
    restored: bool,
    request_capture: bool,
    last_photo_path: Option<PathBuf>,
}
struct CaptureJob {
    camera: Entity,
    image: Handle<Image>,
    ticket: Option<Ticket>,
    generation: u64,
    created: f64,
    requested: bool,
    target: (u32, u32),
    root: PathBuf,
}
impl DisplayPhotoState {
    pub fn photo_active(&self) -> bool {
        self.photo.is_some()
    }
    pub fn current_draft(&self) -> Option<&DisplayDraft> {
        self.draft.as_ref()
    }
    pub fn issued_photos(&self) -> u32 {
        self.shot_count
    }
    pub fn photo_restored(&self) -> bool {
        self.restored
    }
    pub fn capture_pending(&self) -> bool {
        self.job.is_some()
    }
    pub fn photo_notice(&self) -> &str {
        &self.notice
    }
    pub fn last_photo_path(&self) -> Option<&std::path::Path> {
        self.last_photo_path.as_deref()
    }
}
pub struct DisplayPhotoPlugin;
impl Plugin for DisplayPhotoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DisplayPhotoState>()
            .add_systems(
                Update,
                (
                    spawn_ui,
                    lifecycle,
                    keyboard,
                    actions,
                    display_effective,
                    photo_motion,
                    photo_capture,
                    refresh_ui,
                    update_viewport,
                )
                    .chain()
                    .in_set(DemoSet::Panels),
            )
            .add_systems(PostUpdate, apply_lunex_shell.after(UiSystems::Compute));
    }
}
fn de(state: &DemoState) -> bool {
    state.language == Language::De
}
fn l(state: &DemoState, ger: &'static str, eng: &'static str) -> &'static str {
    if de(state) { ger } else { eng }
}
fn label(state: &DemoState, id: Label) -> &'static str {
    match id {
        Label::SettingsTitle => l(state, "Grafik & Barrierearmut", "Graphics & accessibility"),
        Label::Graphics => l(state, "DARSTELLUNG / ENTWURF", "RENDERING / DRAFT"),
        Label::Access => l(state, "BARRIEREARM / ENTWURF", "ACCESSIBILITY / DRAFT"),
        Label::Field(f) => match f {
            Field::Profile => l(state, "Qualitätsprofil", "Quality profile"),
            Field::Shadows => l(state, "Schatten", "Shadows"),
            Field::Fog => l(state, "Nebel", "Fog"),
            Field::Particles => l(state, "Partikel", "Particles"),
            Field::Sight => l(state, "Sichtweite", "View distance"),
            Field::Screen => l(state, "Fensterauflösung", "Window size"),
            Field::Contrast => l(state, "Hoher Kontrast", "High contrast"),
            Field::Vision => l(state, "Farbseh-Palette", "Color vision"),
            Field::Symbols => l(state, "Zusatzsymbole", "Extra markers"),
            Field::Motion => l(state, "Bewegung reduzieren", "Reduce motion"),
            Field::Flash => l(state, "Blitze reduzieren", "Reduce flashes"),
        },
        Label::Action(a) => match a {
            Action::Change(_) => "",
            Action::Preview => l(state, "V  Vorschau", "V  Preview"),
            Action::Apply => l(state, "A  Übernehmen", "A  Apply"),
            Action::Cancel => l(state, "ESC  Schließen", "ESC  Close"),
            Action::Keep => l(state, "K  Behalten", "K  Keep"),
            Action::Revert => l(state, "R  Zurücksetzen", "R  Revert"),
            Action::PhotoGrid => l(state, "G  Raster", "G  Grid"),
            Action::PhotoHud => l(state, "H  UI aus", "H  Hide UI"),
            Action::PhotoSave => l(state, "F12  Foto speichern", "F12  Save photo"),
            Action::PhotoExit => l(state, "ESC  Zurück", "ESC  Return"),
        },
        Label::Ice(i) => [
            l(state, "Eis", "Ice"),
            l(state, "Gletscher", "Glacier"),
            l(state, "Schwarzeis", "Black ice"),
            l(state, "Warnung", "Warning"),
        ][i],
        Label::PhotoTitle => l(state, "FOTOMODUS · LOKAL", "PHOTO MODE · LOCAL"),
        Label::PhotoHelp => l(
            state,
            "WASD / Q E Bewegen · Pfeile / RMB Blick · [ ] Objektiv · − + EV",
            "WASD / Q E Move · Arrows / RMB Look · [ ] Lens · − + EV",
        ),
        Label::RiskTitle => l(
            state,
            "Bildschirmwechsel bestätigen",
            "Confirm window change",
        ),
        Label::RiskHelp => l(
            state,
            "Ohne Bestätigung kehren die alten Werte zurück.",
            "The previous settings return without confirmation.",
        ),
    }
}
fn text(p: &mut ChildSpawnerCommands, face: &Handle<Font>, s: &str, size: f32, color: Color) {
    p.spawn((
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(face.clone()),
        TextColor(color),
    ));
}
fn caption(p: &mut ChildSpawnerCommands, face: &Handle<Font>, id: Label, size: f32, color: Color) {
    p.spawn((
        Caption(id),
        Text::new(""),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(face.clone()),
        TextColor(color),
    ));
}
fn action_button(p: &mut ChildSpawnerCommands, font: &Handle<Font>, action: Action) -> Entity {
    p.spawn((
        action,
        Button,
        Node {
            padding: UiRect::axes(px(10.), px(7.)),
            border: UiRect::all(px(1.5)),
            border_radius: BorderRadius::all(px(5.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgb(0.08, 0.18, 0.24)),
        BorderColor::all(EDGE),
        Outline::new(px(1.5), px(1.), Color::NONE),
    ))
    .observe(
        |ev: On<Activate>, q: Query<&Action>, mut r: ResMut<DisplayPhotoState>| {
            if let Ok(a) = q.get(ev.entity) {
                r.actions.push(*a)
            }
        },
    )
    .with_children(|c| caption(c, font, Label::Action(action), 14., TEXT))
    .id()
}
fn field(p: &mut ChildSpawnerCommands, face: &Handle<Font>, mono: &Handle<Font>, f: Field) {
    p.spawn((
        Action::Change(f),
        Button,
        Node {
            width: percent(100.),
            min_height: px(29.),
            padding: UiRect::axes(px(8.), px(3.)),
            border: UiRect::all(px(1.5)),
            border_radius: BorderRadius::all(px(4.)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgb(0.08, 0.16, 0.21)),
        BorderColor::all(EDGE),
        Outline::new(px(1.5), px(1.), Color::NONE),
    ))
    .observe(
        |ev: On<Activate>, q: Query<&Action>, mut r: ResMut<DisplayPhotoState>| {
            if let Ok(a) = q.get(ev.entity) {
                r.actions.push(*a)
            }
        },
    )
    .with_children(|c| {
        caption(c, face, Label::Field(f), 13., TEXT);
        c.spawn((
            FieldValue(f),
            Text::new(""),
            TextLayout::no_wrap(),
            TextFont::from_font_size(13.).with_font(mono.clone()),
            TextColor(TEXT),
        ));
    });
}
fn panel() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(5.),
        padding: UiRect::all(px(9.)),
        border: UiRect::all(px(1.)),
        border_radius: BorderRadius::all(px(6.)),
        min_width: px(0.),
        ..default()
    }
}
fn spawn_ui(
    mut commands: Commands,
    cam: Query<Entity, With<DemoCamera>>,
    existing: Query<Entity, With<SettingsRoot>>,
    server: Res<AssetServer>,
    window: Query<&Window, With<PrimaryWindow>>,
) {
    if !existing.is_empty() {
        return;
    }
    let Ok(cam) = cam.single() else { return };
    let Ok(w) = window.single() else { return };
    commands.entity(cam).insert(IsDefaultUiCamera);
    let body = server.load("fonts/FiraSans-Regular.ttf");
    let bold = server.load("fonts/FiraSans-Bold.ttf");
    let mono = server.load("fonts/FiraMono-Medium.ttf");
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            Dimension::from((w.width(), w.height())),
            Viewport,
        ))
        .with_children(|p| {
            p.spawn((
                Bounds,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ));
        });
    let full = || Node {
        position_type: PositionType::Absolute,
        left: px(0.),
        right: px(0.),
        top: px(0.),
        bottom: px(0.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        display: Display::None,
        ..default()
    };
    commands
        .spawn((
            SettingsRoot,
            UiTargetCamera(cam),
            full(),
            BackgroundColor(Color::srgba(0.005, 0.016, 0.027, 0.78)),
            GlobalZIndex(55),
        ))
        .with_children(|root| {
            root.spawn((
                Shell,
                SettingsSurface,
                Node {
                    width: px((w.width() - 28.).min(940.)),
                    row_gap: px(8.),
                    padding: UiRect::all(px(12.)),
                    flex_direction: FlexDirection::Column,
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(8.)),
                    ..default()
                },
                BackgroundColor(BG),
                BorderColor::all(EDGE),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    caption(row, &bold, Label::SettingsTitle, 21., TEXT);
                    row.spawn((
                        StateText,
                        Text::new(""),
                        TextLayout::no_wrap(),
                        TextFont::from_font_size(12.).with_font(mono.clone()),
                        TextColor(TEXT),
                    ));
                });
                p.spawn(Node {
                    column_gap: px(8.),
                    align_items: AlignItems::Stretch,
                    width: percent(100.),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        CardSurface,
                        Node {
                            width: percent(50.),
                            flex_grow: 1.,
                            ..panel()
                        },
                        BackgroundColor(CARD),
                        BorderColor::all(EDGE),
                    ))
                    .with_children(|left| {
                        caption(left, &bold, Label::Graphics, 14., TEXT);
                        for f in [
                            Field::Profile,
                            Field::Shadows,
                            Field::Fog,
                            Field::Particles,
                            Field::Sight,
                            Field::Screen,
                        ] {
                            field(left, &bold, &mono, f)
                        }
                    });
                    row.spawn((
                        CardSurface,
                        Node {
                            width: percent(50.),
                            flex_grow: 1.,
                            ..panel()
                        },
                        BackgroundColor(CARD),
                        BorderColor::all(EDGE),
                    ))
                    .with_children(|right| {
                        caption(right, &bold, Label::Access, 14., TEXT);
                        for f in [
                            Field::Contrast,
                            Field::Vision,
                            Field::Symbols,
                            Field::Motion,
                            Field::Flash,
                        ] {
                            field(right, &bold, &mono, f)
                        }
                        right
                            .spawn(Node {
                                width: percent(100.),
                                column_gap: px(3.),
                                ..default()
                            })
                            .with_children(|row| {
                                for (i, icon) in
                                    ["ice-normal", "ice-glacier", "ice-black", "warning"]
                                        .iter()
                                        .enumerate()
                                {
                                    row.spawn((
                                        Sample(i),
                                        Node {
                                            flex_grow: 1.,
                                            flex_basis: px(0.),
                                            flex_direction: FlexDirection::Column,
                                            padding: UiRect::all(px(2.)),
                                            row_gap: px(1.),
                                            align_items: AlignItems::Center,
                                            border: UiRect::all(px(1.)),
                                            ..default()
                                        },
                                        BackgroundColor(CARD),
                                        BorderColor::all(EDGE),
                                    ))
                                    .with_children(|q| {
                                        let mut ent = q.spawn((
                                            ImageNode::new(server.load(format!(
                                                "ui/svg/status/raster/{icon}-snow-48.png"
                                            ))),
                                            Node {
                                                width: px(19.),
                                                height: px(19.),
                                                ..default()
                                            },
                                        ));
                                        if i == 3 {
                                            ent.insert(WarningGlyph);
                                        }
                                        caption(q, &bold, Label::Ice(i), 10., TEXT);
                                        q.spawn((
                                            ExtraSymbol,
                                            Text::new(["I", "II", "III", "!"][i]),
                                            TextLayout::no_wrap(),
                                            TextFont::from_font_size(10.).with_font(mono.clone()),
                                            TextColor(TEXT),
                                        ));
                                    });
                                }
                            });
                    });
                });
                p.spawn((
                    HelpText,
                    Text::new(""),
                    TextLayout::no_wrap(),
                    TextFont::from_font_size(12.).with_font(body.clone()),
                    TextColor(DIM),
                ));
                p.spawn(Node {
                    column_gap: px(7.),
                    justify_content: JustifyContent::End,
                    ..default()
                })
                .with_children(|buttons| {
                    action_button(buttons, &bold, Action::Cancel);
                    action_button(buttons, &bold, Action::Preview);
                    action_button(buttons, &bold, Action::Apply);
                });
            });
        });
    commands
        .spawn((
            RiskRoot,
            UiTargetCamera(cam),
            full(),
            BackgroundColor(Color::srgba(0.008, 0.014, 0.023, 0.86)),
            GlobalZIndex(65),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(470.),
                    padding: UiRect::all(px(19.)),
                    row_gap: px(10.),
                    flex_direction: FlexDirection::Column,
                    border: UiRect::all(px(2.)),
                    border_radius: BorderRadius::all(px(8.)),
                    ..default()
                },
                BackgroundColor(BG),
                BorderColor::all(Color::WHITE),
            ))
            .with_children(|p| {
                caption(p, &bold, Label::RiskTitle, 20., TEXT);
                caption(p, &body, Label::RiskHelp, 14., TEXT);
                p.spawn((
                    Countdown,
                    Text::new(""),
                    TextLayout::no_wrap(),
                    TextFont::from_font_size(18.).with_font(mono.clone()),
                    TextColor(TEXT),
                ));
                p.spawn(Node {
                    column_gap: px(8.),
                    ..default()
                })
                .with_children(|q| {
                    action_button(q, &bold, Action::Keep);
                    action_button(q, &bold, Action::Revert);
                });
            });
        });
    commands
        .spawn((
            GridRoot,
            UiTargetCamera(cam),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                right: px(0.),
                top: px(0.),
                bottom: px(0.),
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(50),
        ))
        .with_children(|q| {
            for f in [33.333, 66.667] {
                q.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(f),
                        top: percent(0.),
                        width: px(1.),
                        height: percent(100.),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.44)),
                    Pickable::IGNORE,
                ));
                q.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(0.),
                        top: percent(f),
                        width: percent(100.),
                        height: px(1.),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1., 1., 1., 0.44)),
                    Pickable::IGNORE,
                ));
            }
        });
    commands
        .spawn((
            PhotoRoot,
            UiTargetCamera(cam),
            Node {
                position_type: PositionType::Absolute,
                left: px(14.),
                right: px(14.),
                top: px(14.),
                bottom: px(14.),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(60),
        ))
        .with_children(|p| {
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Start,
                ..default()
            })
            .with_children(|row| {
                row.spawn((panel(), BackgroundColor(BG), BorderColor::all(EDGE)))
                    .with_children(|q| {
                        caption(q, &bold, Label::PhotoTitle, 16., TEXT);
                        q.spawn((
                            LensText,
                            Text::new(""),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(13.).with_font(mono.clone()),
                            TextColor(TEXT),
                        ));
                    });
                row.spawn((panel(), BackgroundColor(BG), BorderColor::all(EDGE)))
                    .with_children(|q| {
                        q.spawn((
                            NoticeText,
                            Text::new(""),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(13.).with_font(bold.clone()),
                            TextColor(TEXT),
                        ));
                    });
            });
            p.spawn((panel(), BackgroundColor(BG), BorderColor::all(EDGE)))
                .with_children(|q| {
                    caption(q, &body, Label::PhotoHelp, 12., TEXT);
                    q.spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(7.),
                        ..default()
                    })
                    .with_children(|buttons| {
                        for a in [
                            Action::PhotoGrid,
                            Action::PhotoHud,
                            Action::PhotoExit,
                            Action::PhotoSave,
                        ] {
                            action_button(buttons, &bold, a);
                        }
                    });
                });
        });
}
fn safe_layers() -> RenderLayers {
    RenderLayers::from_layers(&[7, 28, 29])
}
fn focus_action(q: &Query<(Entity, &Action)>, f: &mut InputFocus, a: Action) {
    if let Some((e, _)) = q.iter().find(|(_, id)| **id == a) {
        f.set(e, FocusCause::Navigated)
    }
}
fn restore_focus(f: &mut InputFocus, e: Option<Entity>) {
    if let Some(e) = e {
        f.set(e, FocusCause::Navigated)
    } else {
        f.clear()
    }
}
fn remove_capture(r: &mut DisplayPhotoState, commands: &mut Commands) {
    r.gate.revoke();
    r.request_capture = false;
    if let Some(job) = r.job.take() {
        commands.entity(job.camera).despawn();
    }
}
fn restore_photo_state(
    r: &mut DisplayPhotoState,
    state: &mut DemoState,
    focus: &mut InputFocus,
    cam: &mut Query<
        (
            &mut Transform,
            &mut Projection,
            &mut Exposure,
            &mut RenderLayers,
            &mut Camera,
        ),
        (With<DemoCamera>, Without<PhotoRenderCam>),
    >,
    commands: &mut Commands,
) {
    remove_capture(r, commands);
    let Some(s) = r.photo.take() else { return };
    let prior = s.exit();
    state.hud_visible = prior.hud_visible;
    state.grid_visible = prior.grid_visible;
    restore_focus(focus, prior.focus);
    r.restored = false;
    if let Ok((mut t, mut p, mut ev, mut layers, mut camera)) = cam.single_mut() {
        *t = prior.transform;
        *p = prior.projection.clone();
        ev.ev100 = prior.exposure_ev100;
        *layers = prior.layers.clone();
        camera.is_active = prior.camera_active;
        r.restored = *t == prior.transform
            && ev.ev100 == prior.exposure_ev100
            && *layers == prior.layers
            && camera.is_active == prior.camera_active
            && focus.get() == prior.focus
            && match (&*p, &prior.projection) {
                (Projection::Perspective(a), Projection::Perspective(b)) => {
                    a.fov == b.fov
                        && a.near == b.near
                        && a.far == b.far
                        && a.aspect_ratio == b.aspect_ratio
                }
                _ => false,
            };
    }
    println!(
        "E189 PHOTO_EXIT restored={} focus={:?} hud={} grid={}",
        r.restored,
        focus.get(),
        state.hud_visible,
        state.grid_visible
    );
}
fn lifecycle(
    mut r: ResMut<DisplayPhotoState>,
    mut state: ResMut<DemoState>,
    feed: Res<DemoWorldFeed>,
    mut focus: ResMut<InputFocus>,
    mut cam: Query<
        (
            &mut Transform,
            &mut Projection,
            &mut Exposure,
            &mut RenderLayers,
            &mut Camera,
        ),
        (With<DemoCamera>, Without<PhotoRenderCam>),
    >,
    window: Query<&Window, With<PrimaryWindow>>,
    q: Query<(Entity, &Action)>,
    mut commands: Commands,
) {
    if r.photo.is_some()
        && (state.panel != DemoPanel::Photo
            || r.photo_generation != feed.generation
            || !state.camera_available
            || !feed.ready)
    {
        restore_photo_state(&mut r, &mut state, &mut focus, &mut cam, &mut commands);
        if state.panel == DemoPanel::Photo {
            state.panel = DemoPanel::None;
        }
    }
    if r.last_panel == Some(DemoPanel::Settings) && state.panel != DemoPanel::Settings {
        if let Some(d) = r.draft.as_mut() {
            d.cancel();
        }
        restore_focus(&mut focus, r.prior_focus.take());
    }
    if state.panel == DemoPanel::Settings && r.last_panel != Some(DemoPanel::Settings) {
        r.prior_focus = focus.get();
        r.draft = Some(DisplayDraft::new(state.settings));
        r.applied = Some(state.settings);
        r.original_pixel_size = window
            .single()
            .ok()
            .map(|w| (w.physical_width(), w.physical_height()));
        r.screen_request_at = None;
        r.screen_verified = true;
        focus_action(&q, &mut focus, Action::Change(Field::Profile));
        println!("E189 SETTINGS_ENTER {:?}", state.settings);
    }
    if state.panel == DemoPanel::Photo && r.photo.is_none() {
        if !state.camera_available || !feed.ready {
            state.panel = DemoPanel::None;
            println!("E189 PHOTO unavailable: world/camera not ready");
        } else if let Ok((t, p, ev, mut layers, camera)) = cam.single_mut() {
            let prior = Snapshot {
                transform: *t,
                projection: p.clone(),
                exposure_ev100: ev.ev100,
                layers: layers.clone(),
                camera_active: camera.is_active,
                focus: focus.get(),
                hud_visible: state.hud_visible,
                grid_visible: state.grid_visible,
            };
            match PhotoSession::begin(
                prior,
                photo::Limits {
                    local_up: feed.radial_up_world,
                    ..default()
                },
            ) {
                Ok(s) => {
                    r.restored = false;
                    r.photo = Some(s);
                    r.photo_generation = feed.generation;
                    r.gate.revoke();
                    *layers = safe_layers();
                    state.hud_visible = false;
                    state.grid_visible = true;
                    r.notice = l(&state, "BEREIT · LOKAL", "READY · LOCAL").into();
                    focus_action(&q, &mut focus, Action::PhotoExit);
                    println!(
                        "E189 PHOTO_ENTER generation={} focus={:?}",
                        feed.generation,
                        r.photo.as_ref().and_then(|s| s.entry().focus)
                    );
                }
                Err(e) => {
                    state.panel = DemoPanel::None;
                    println!("E189 PHOTO rejected {e}");
                }
            }
        } else {
            state.panel = DemoPanel::None;
        }
    }
    r.last_panel = Some(state.panel);
}
fn action_enabled(a: Action, state: &DemoState, r: &DisplayPhotoState) -> bool {
    match state.panel {
        DemoPanel::Settings => {
            if r.draft.as_ref().is_some_and(|d| d.trial().is_some()) {
                match a {
                    Action::Revert => true,
                    Action::Keep => r.screen_verified,
                    _ => false,
                }
            } else {
                matches!(
                    a,
                    Action::Change(_) | Action::Preview | Action::Apply | Action::Cancel
                )
            }
        }
        DemoPanel::Photo => {
            r.photo.as_ref().is_some_and(|s| s.show_controls)
                && matches!(
                    a,
                    Action::PhotoGrid | Action::PhotoHud | Action::PhotoSave | Action::PhotoExit
                )
        }
        _ => false,
    }
}
fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<DemoState>,
    mut r: ResMut<DisplayPhotoState>,
    q: Query<(Entity, &Action)>,
    mut focus: ResMut<InputFocus>,
) {
    if state.panel == DemoPanel::Settings {
        for (k, a) in [
            (KeyCode::KeyC, Action::Change(Field::Profile)),
            (KeyCode::KeyM, Action::Change(Field::Motion)),
            (KeyCode::KeyB, Action::Change(Field::Flash)),
            (KeyCode::KeyS, Action::Change(Field::Screen)),
            (KeyCode::KeyV, Action::Preview),
            (KeyCode::KeyA, Action::Apply),
            (KeyCode::KeyR, Action::Revert),
            (KeyCode::KeyK, Action::Keep),
            (KeyCode::Escape, Action::Cancel),
        ] {
            if keys.just_pressed(k) {
                r.actions.push(a)
            }
        }
        if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::ArrowRight) {
            if let Some(Action::Change(f)) =
                focus.get().and_then(|e| q.get(e).ok()).map(|(_, a)| *a)
            {
                if let Some(d) = r.draft.as_mut() {
                    d.change(
                        f,
                        if keys.just_pressed(KeyCode::ArrowLeft) {
                            -1
                        } else {
                            1
                        },
                    );
                }
            }
        }
    } else if state.panel == DemoPanel::Photo {
        for (k, a) in [
            (KeyCode::KeyG, Action::PhotoGrid),
            (KeyCode::KeyH, Action::PhotoHud),
            (KeyCode::F12, Action::PhotoSave),
            (KeyCode::Escape, Action::PhotoExit),
        ] {
            if keys.just_pressed(k) {
                r.actions.push(a)
            }
        }
    }
    if matches!(state.panel, DemoPanel::Photo | DemoPanel::Settings)
        && keys.just_pressed(KeyCode::Tab)
    {
        let items = q
            .iter()
            .filter(|(_, a)| action_enabled(**a, &state, &r))
            .map(|(e, _)| e)
            .collect::<Vec<_>>();
        if !items.is_empty() {
            let i = items
                .iter()
                .position(|&e| Some(e) == focus.get())
                .unwrap_or(items.len() - 1);
            let k = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                items.len() - 1
            } else {
                1
            };
            focus.set(items[(i + k) % items.len()], FocusCause::Navigated);
        }
    }
}
fn actions(
    mut r: ResMut<DisplayPhotoState>,
    mut state: ResMut<DemoState>,
    mut cam: Query<
        (
            &mut Transform,
            &mut Projection,
            &mut Exposure,
            &mut RenderLayers,
            &mut Camera,
        ),
        (With<DemoCamera>, Without<PhotoRenderCam>),
    >,
    mut focus: ResMut<InputFocus>,
    q: Query<(Entity, &Action)>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_f64();
    let todo = std::mem::take(&mut r.actions);
    for a in todo {
        if state.panel == DemoPanel::Settings {
            let risk = r.draft.as_ref().is_some_and(|d| d.trial().is_some());
            if risk && !matches!(a, Action::Keep | Action::Revert | Action::Cancel) {
                continue;
            }
            let verified = r.screen_verified;
            let Some(d) = r.draft.as_mut() else { continue };
            match a {
                Action::Change(f) => {
                    d.change(f, 1);
                }
                Action::Preview => {
                    d.preview(now);
                }
                Action::Apply => {
                    d.apply(now);
                }
                Action::Keep if verified => {
                    let screen = d.effective().screen;
                    d.confirm_preview(now, screen);
                    focus_action(&q, &mut focus, Action::Apply);
                }
                Action::Revert => {
                    d.cancel();
                    focus_action(&q, &mut focus, Action::Change(Field::Screen));
                }
                Action::Cancel => {
                    d.cancel();
                    state.panel = DemoPanel::None;
                }
                _ => {}
            }
            let started = !risk && d.trial().is_some();
            let state_text = format!("{:?}", d.status());
            let effective = d.effective();
            if started {
                r.screen_verified = false;
                r.screen_request_at = None;
                focus_action(&q, &mut focus, Action::Revert)
            }
            println!("E189 DISPLAY action={a:?} status={state_text} effective={effective:?}");
        } else if state.panel == DemoPanel::Photo {
            match a {
                Action::PhotoExit => {
                    restore_photo_state(&mut r, &mut state, &mut focus, &mut cam, &mut commands);
                    state.panel = DemoPanel::None;
                }
                Action::PhotoGrid => {
                    if let Some(s) = r.photo.as_mut() {
                        s.show_grid = !s.show_grid;
                        state.grid_visible = s.show_grid
                    }
                }
                Action::PhotoHud => {
                    if let Some(s) = r.photo.as_mut() {
                        s.show_controls = !s.show_controls;
                        if !s.show_controls {
                            focus.clear()
                        } else {
                            focus_action(&q, &mut focus, Action::PhotoExit)
                        }
                    }
                }
                Action::PhotoSave => {
                    if r.job.is_none() && r.photo.is_some() {
                        r.request_capture = true;
                    }
                }
                _ => {}
            }
        }
    }
}
fn display_effective(
    mut r: ResMut<DisplayPhotoState>,
    mut state: ResMut<DemoState>,
    mut window: Query<&mut Window, With<PrimaryWindow>>,
    time: Res<Time<Real>>,
    q: Query<(Entity, &Action)>,
    mut focus: ResMut<InputFocus>,
) {
    let now = time.elapsed_secs_f64();
    let Some(d) = r.draft.as_mut() else { return };
    let timeout = d.tick(now);
    if timeout {
        println!(
            "E189 DISPLAY_TIMEOUT restored {:?} at {now:.3}",
            d.committed()
        );
        focus_action(&q, &mut focus, Action::Change(Field::Screen));
    }
    let next = d.effective();
    let trial = d.trial().is_some();
    let changed = r.applied != Some(next);
    let screen_changed = r.applied.is_some_and(|s| s.screen != next.screen);
    if changed || state.panel == DemoPanel::Settings {
        state.settings = next;
    }
    if screen_changed {
        if let Ok(mut w) = window.single_mut() {
            let dims = next.screen.physical_target();
            w.resolution.set_physical_resolution(dims.0, dims.1);
            r.screen_request_at = Some(now);
            r.screen_verified = false;
            println!(
                "E189 DISPLAY_WINDOW request={}x{} t={now:.3}",
                dims.0, dims.1
            );
        }
    }
    if trial && r.screen_request_at.is_some_and(|t| now - t > 0.25) {
        let dims = next.screen.physical_target();
        r.screen_verified = window
            .single()
            .is_ok_and(|w| (w.physical_width(), w.physical_height()) == dims);
        if r.screen_request_at.is_some_and(|t| now - t > 2.0) && !r.screen_verified {
            if let Some(d) = r.draft.as_mut() {
                d.backend_rejected();
                state.settings = d.effective();
            }
            println!("E189 DISPLAY_BACKEND_REJECTED");
        }
    }
    if !trial {
        r.screen_verified = true;
    }
    r.applied = Some(next);
}
fn photo_motion(
    mut r: ResMut<DisplayPhotoState>,
    state: Res<DemoState>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time<Real>>,
    mut cam: Query<
        (&mut Transform, &mut Projection, &mut Exposure),
        (With<DemoCamera>, Without<PhotoRenderCam>),
    >,
) {
    if state.panel != DemoPanel::Photo || r.job.is_some() {
        return;
    }
    let Some(s) = r.photo.as_mut() else { return };
    let Ok((mut t, mut p, mut ev)) = cam.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(0.05);
    let axis = |p, n| keys.pressed(p) as i32 as f32 - keys.pressed(n) as i32 as f32;
    let step = |p, n| keys.just_pressed(p) as i32 as f32 - keys.just_pressed(n) as i32 as f32;
    let m = if buttons.pressed(MouseButton::Right) {
        mouse.delta
    } else {
        Vec2::ZERO
    };
    let input = photo::Intent {
        local_delta: Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyE, KeyCode::KeyQ) * 0.43,
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ) * dt
            * 4.6,
        yaw_rad: -axis(KeyCode::ArrowRight, KeyCode::ArrowLeft) * dt * 0.55 - m.x * 0.0025,
        pitch_rad: axis(KeyCode::ArrowUp, KeyCode::ArrowDown) * dt * 0.55 - m.y * 0.0025,
        fov_delta_deg: step(KeyCode::BracketRight, KeyCode::BracketLeft) * 6.,
        ev_delta: step(KeyCode::Equal, KeyCode::Minus) * 0.45,
    };
    if input.local_delta != Vec3::ZERO
        || input.yaw_rad != 0.
        || input.pitch_rad != 0.
        || input.fov_delta_deg != 0.
        || input.ev_delta != 0.
    {
        s.adjust(input, |pos| super::world::photo_clearance(state.scene, pos));
    }
    let pose = s.pose();
    *t = pose.transform;
    if let Projection::Perspective(lens) = p.as_mut() {
        lens.fov = pose.fov_rad
    }
    *ev = s.exposure();
}
fn photo_capture(
    mut r: ResMut<DisplayPhotoState>,
    state: Res<DemoState>,
    feed: Res<DemoWorldFeed>,
    paths: Res<DemoPaths>,
    window: Query<&Window, With<PrimaryWindow>>,
    main: Query<
        (
            Entity,
            &Transform,
            &Projection,
            &Exposure,
            &Camera,
            &RenderLayers,
            Option<&ColorGrading>,
            Option<&DistanceFog>,
            Option<&VolumetricFog>,
        ),
        With<DemoCamera>,
    >,
    default_ui: Query<Entity, (With<Camera>, With<IsDefaultUiCamera>)>,
    targets: Query<&UiTargetCamera>,
    safe: Query<(&Camera, &RenderTarget, &RenderLayers), With<PhotoRenderCam>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    time: Res<Time<Real>>,
) {
    let now = time.elapsed_secs_f64();
    if state.panel != DemoPanel::Photo
        || r.photo.is_none()
        || !feed.ready
        || !state.camera_available
        || r.photo_generation != feed.generation
    {
        if r.job.is_some() || r.request_capture {
            remove_capture(&mut r, &mut commands)
        }
        return;
    }
    let Ok((main_entity, t, p, ev, c, layers, grade, fog, vol)) = main.single() else {
        remove_capture(&mut r, &mut commands);
        return;
    };
    let current_window = window
        .single()
        .ok()
        .map(|w| (w.physical_width(), w.physical_height()));
    let owner_ok = default_ui.single().is_ok_and(|e| e == main_entity)
        && *layers == safe_layers()
        && c.is_active;
    if std::mem::take(&mut r.request_capture) && r.job.is_none() {
        let Some(root) = paths
            .output_dir
            .as_ref()
            .filter(|p| p.is_absolute() && p.is_dir())
            .cloned()
        else {
            r.notice = l(
                &state,
                "KEIN LOKALER AUSGABEORDNER",
                "NO LOCAL OUTPUT DIRECTORY",
            )
            .into();
            println!("E189 PHOTO_DENIED no local output");
            return;
        };
        let Some((w, h)) =
            current_window.filter(|(w, h)| *w > 0 && *h > 0 && *w <= 7680 && *h <= 4320)
        else {
            return;
        };
        if !owner_ok {
            r.notice = l(&state, "KEINE SICHERE BILDQUELLE", "NO CERTIFIED SURFACE").into();
            return;
        }
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let image = images.add(image);
        let mut e = commands.spawn((
            PhotoRenderCam,
            Camera3d::default(),
            Camera {
                order: -10,
                is_active: true,
                clear_color: c.clear_color.clone(),
                ..default()
            },
            Hdr,
            Tonemapping::AgX,
            *ev,
            p.clone(),
            *t,
            RenderTarget::Image(image.clone().into()),
            safe_layers(),
        ));
        if let Some(g) = grade {
            e.insert(g.clone());
        }
        if let Some(f) = fog {
            e.insert(f.clone());
        }
        if let Some(v) = vol {
            e.insert(*v);
        }
        let camera = e.id();
        r.nonce = r.nonce.wrapping_add(1);
        r.gate.revoke();
        r.job = Some(CaptureJob {
            camera,
            image,
            ticket: None,
            generation: feed.generation,
            created: now,
            requested: false,
            target: (w, h),
            root,
        });
        r.notice = l(&state, "AUFNAHME…", "CAPTURING…").into();
        println!("E189 PHOTO_CAPTURE_BEGIN isolated {}x{}", w, h);
        return;
    }
    let Some(job) = r.job.as_ref() else { return };
    let target_dims = job.target;
    let job_camera = job.camera;
    let handle = job.image.clone();
    let generation = job.generation;
    let created = job.created;
    let requested = job.requested;
    let actual_safe = owner_ok
        && current_window == Some(target_dims)
        && generation == feed.generation
        && safe.get(job_camera).is_ok_and(|(cam, rt, ls)| {
            cam.is_active && rt.as_image() == Some(&handle) && *ls == safe_layers()
        })
        && targets.iter().all(|target| target.0 != job_camera)
        && images.get(&handle).is_some_and(|im| {
            let s = im.texture_descriptor.size;
            (s.width, s.height) == target_dims
        });
    if !actual_safe && now - created > 0.25 {
        r.notice = l(
            &state,
            "BILDQUELLE NICHT FREIGEGEBEN",
            "SURFACE NOT CERTIFIED",
        )
        .into();
        remove_capture(&mut r, &mut commands);
        println!("E189 PHOTO_CAPTURE_DENIED unsafe target");
        return;
    }
    if now - created > 4.0 {
        r.notice = l(&state, "AUFNAHME NICHT BEREIT", "CAPTURE NOT READY").into();
        remove_capture(&mut r, &mut commands);
        return;
    }
    if !actual_safe || requested || now - created < 0.65 {
        return;
    }
    let nonce = r.nonce;
    r.gate.set_surface(Surface::Isolated {
        id: nonce,
        width: target_dims.0,
        height: target_dims.1,
    });
    let rr = &mut *r;
    let Some(ticket) = rr.gate.request(rr.photo.as_ref()) else {
        return;
    };
    let job = rr.job.as_mut().unwrap();
    job.ticket = Some(ticket);
    job.requested = true;
    commands.spawn(Screenshot::image(handle)).observe(
        move |event: On<ScreenshotCaptured>,
              mut run: ResMut<DisplayPhotoState>,
              state: Res<DemoState>,
              feed: Res<DemoWorldFeed>,
              mut commands: Commands| {
            let rr = &mut *run;
            let Some(job) = rr.job.as_ref() else { return };
            if job.camera != job_camera || job.ticket != Some(ticket) {
                return;
            }
            let root = job.root.clone();
            let size = event.image.texture_descriptor.size;
            let allowed = state.panel == DemoPanel::Photo
                && state.camera_available
                && feed.ready
                && feed.generation == generation
                && rr
                    .gate
                    .accepts(ticket, rr.photo.as_ref(), (size.width, size.height));
            let mut saved = None;
            if allowed {
                if let Ok(img) = event.image.clone().try_into_dynamic() {
                    let rgb = img.to_rgb8();
                    let mut lo = [255u8; 3];
                    let mut hi = [0u8; 3];
                    for y in (0..rgb.height()).step_by(19) {
                        for x in (0..rgb.width()).step_by(23) {
                            for k in 0..3 {
                                let v = rgb.get_pixel(x, y).0[k];
                                lo[k] = lo[k].min(v);
                                hi[k] = hi[k].max(v)
                            }
                        }
                    }
                    if (0..3).map(|k| hi[k] - lo[k]).max().unwrap_or(0) > 24 {
                        for n in 1..=999 {
                            let dir = root.join(format!("photo-{n:03}"));
                            match std::fs::create_dir(&dir) {
                                Ok(()) => {
                                    let path = dir.join("photo.png");
                                    if rgb.save(&path).is_ok() {
                                        saved = Some(path)
                                    }
                                    break;
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                                Err(_) => break,
                            }
                        }
                    }
                }
            }
            if let Some(path) = saved {
                rr.shot_count += 1;
                rr.last_photo_path = Some(path);
                rr.notice = l(&state, "FOTO LOKAL GESPEICHERT", "PHOTO SAVED LOCALLY").into();
                println!(
                    "E189 PHOTO_SAVED isolated={}x{} count={}",
                    size.width, size.height, rr.shot_count
                );
            } else {
                rr.notice = l(&state, "FOTO NICHT GESPEICHERT", "PHOTO NOT SAVED").into();
                println!("E189 PHOTO_CAPTURE_REJECTED stale or blank");
            }
            remove_capture(rr, &mut commands);
        },
    );
}
fn level(s: &DemoState, lvl: display::Level) -> &'static str {
    match lvl {
        display::Level::Off => l(s, "Aus", "Off"),
        display::Level::Low => l(s, "Mittel", "Medium"),
        display::Level::High => l(s, "Hoch", "High"),
    }
}
fn toggle(s: &DemoState, on: bool) -> &'static str {
    if on {
        l(s, "Ein", "On")
    } else {
        l(s, "Aus", "Off")
    }
}
fn value(s: &DemoState, p: Settings, f: Field) -> String {
    let v = match f {
        Field::Profile => match p.graphics.profile {
            Profile::Performance => l(s, "Leistung", "Performance"),
            Profile::Balanced => l(s, "Ausgewogen", "Balanced"),
            Profile::Quality => l(s, "Qualität", "Quality"),
            Profile::Custom => l(s, "Individuell", "Custom"),
        }
        .into(),
        Field::Shadows => level(s, p.graphics.shadows).into(),
        Field::Fog => level(s, p.graphics.fog).into(),
        Field::Particles => level(s, p.graphics.particles).into(),
        Field::Sight => format!("{} m", p.graphics.sight_m),
        Field::Screen => {
            let (a, b) = p.screen.physical_target();
            format!("{a}×{b}")
        }
        Field::Contrast => toggle(s, p.access.high_contrast).into(),
        Field::Vision => match p.access.vision {
            Vision::Standard => "Standard",
            Vision::Deutan => "Deutan",
            Vision::Protan => "Protan",
            Vision::Tritan => "Tritan",
            Vision::Monochrome => l(s, "Monochrom", "Monochrome"),
        }
        .into(),
        Field::Symbols => toggle(s, p.access.extra_symbols).into(),
        Field::Motion => toggle(s, p.access.reduce_motion).into(),
        Field::Flash => toggle(s, p.access.reduce_flash).into(),
    };
    format!("‹  {v}  ›")
}
fn replace_text(t: &mut Text, v: String) {
    if t.0 != v {
        t.0 = v;
    }
}
fn refresh_ui(
    state: Res<DemoState>,
    r: Res<DisplayPhotoState>,
    focus: Res<InputFocus>,
    time: Res<Time<Real>>,
    mut roots: Query<
        (
            &mut Node,
            Has<SettingsRoot>,
            Has<RiskRoot>,
            Has<PhotoRoot>,
            Has<GridRoot>,
        ),
        Or<(
            With<SettingsRoot>,
            With<RiskRoot>,
            With<PhotoRoot>,
            With<GridRoot>,
        )>,
    >,
    mut text_q: ParamSet<(
        Query<(&Caption, &mut Text)>,
        Query<(&FieldValue, &mut Text)>,
        Query<&mut Text, With<StateText>>,
        Query<&mut Text, With<HelpText>>,
        Query<&mut Text, With<Countdown>>,
        Query<&mut Text, With<LensText>>,
        Query<&mut Text, With<NoticeText>>,
    )>,
    mut controls: Query<(
        Entity,
        &Action,
        &mut Outline,
        &mut BackgroundColor,
        &mut BorderColor,
        Has<InteractionDisabled>,
    )>,
    mut samples: Query<
        (&Sample, &mut BackgroundColor, &mut BorderColor),
        (
            Without<Action>,
            Without<CardSurface>,
            Without<SettingsSurface>,
        ),
    >,
    mut cards: Query<
        &mut BackgroundColor,
        (
            With<CardSurface>,
            Without<Action>,
            Without<Sample>,
            Without<SettingsSurface>,
        ),
    >,
    mut shells: Query<
        &mut BackgroundColor,
        (
            With<SettingsSurface>,
            Without<Action>,
            Without<Sample>,
            Without<CardSurface>,
        ),
    >,
    mut extra: Query<&mut Visibility, With<ExtraSymbol>>,
    mut warning: Query<&mut ImageNode, With<WarningGlyph>>,
    mut commands: Commands,
) {
    let risk =
        state.panel == DemoPanel::Settings && r.draft.as_ref().is_some_and(|d| d.trial().is_some());
    let photo = state.panel == DemoPanel::Photo && r.photo.is_some();
    let show = photo && r.photo.as_ref().is_some_and(|s| s.show_controls);
    for (mut node, g, t, p, f) in &mut roots {
        let on = (g && state.panel == DemoPanel::Settings)
            || (t && risk)
            || (p && show)
            || (f && photo && state.grid_visible);
        let d = if on { Display::Flex } else { Display::None };
        if node.display != d {
            node.display = d;
        }
    }
    let effective = state.settings;
    let pending = r
        .draft
        .as_ref()
        .map(DisplayDraft::pending)
        .unwrap_or(effective);
    let access = effective.access;
    for (c, mut t) in &mut text_q.p0() {
        replace_text(&mut t, label(&state, c.0).into())
    }
    for (f, mut t) in &mut text_q.p1() {
        replace_text(&mut t, value(&state, pending, f.0))
    }
    let status = match r
        .draft
        .as_ref()
        .map(|d| d.status())
        .unwrap_or(Status::Clean)
    {
        Status::Clean => l(&state, "BESTÄTIGT", "CONFIRMED"),
        Status::Draft => l(&state, "ENTWURF · NICHT AKTIV", "DRAFT · NOT ACTIVE"),
        Status::VisualPreview => l(&state, "LIVE-VORSCHAU", "LIVE PREVIEW"),
        Status::RiskyPreview => l(&state, "BESTÄTIGUNG NÖTIG", "CONFIRM REQUIRED"),
        Status::Applied => l(&state, "LOKAL ÜBERNOMMEN", "LOCALLY APPLIED"),
        Status::Cancelled => l(&state, "WIEDERHERGESTELLT", "RESTORED"),
        Status::TimedOut => l(&state, "ZEIT ABGELAUFEN · ZURÜCK", "TIMED OUT · RESTORED"),
        Status::BackendRejected => l(&state, "NICHT VERFÜGBAR · ZURÜCK", "UNAVAILABLE · RESTORED"),
    };
    for mut t in &mut text_q.p2() {
        replace_text(&mut t, status.into())
    }
    for mut t in &mut text_q.p3() {
        replace_text(
            &mut t,
            l(
                &state,
                "C Profil · M Bewegung · B Blitze · S Bildschirm · TAB / ← → Wert",
                "C profile · M motion · B flashes · S screen · TAB / ← → value",
            )
            .into(),
        )
    }
    for mut t in &mut text_q.p4() {
        replace_text(
            &mut t,
            format!(
                "{}  {:02} s",
                l(&state, "Automatische Rückkehr in", "Automatic revert in"),
                r.draft
                    .as_ref()
                    .and_then(|d| d.remaining(time.elapsed_secs_f64()))
                    .unwrap_or(0.)
                    .ceil() as u32
            ),
        )
    }
    if let Some(s) = &r.photo {
        let pose = s.pose();
        for mut t in &mut text_q.p5() {
            replace_text(
                &mut t,
                format!(
                    "FOV {:02.0}°   EV {:+.1}   {:.1} / 9 m",
                    pose.fov_rad.to_degrees(),
                    pose.ev100 - s.entry().exposure_ev100,
                    pose.transform
                        .translation
                        .distance(s.entry().transform.translation)
                ),
            )
        }
    }
    for mut t in &mut text_q.p6() {
        replace_text(&mut t, r.notice.clone())
    }
    let pal = Palette::for_vision(access.vision);
    let rgb = |v: [u8; 3]| Color::srgb_u8(v[0], v[1], v[2]);
    for (e, a, mut outline, mut bg, mut border, disabled) in &mut controls {
        let enabled = action_enabled(*a, &state, &r);
        if enabled && disabled {
            commands.entity(e).remove::<InteractionDisabled>();
        } else if !enabled && !disabled {
            commands.entity(e).insert(InteractionDisabled);
        }
        let focused = enabled && focus.get() == Some(e);
        outline.color = if focused { Color::WHITE } else { Color::NONE };
        *border = BorderColor::all(if focused {
            Color::WHITE
        } else if access.high_contrast {
            Color::srgb(0.65, 0.65, 0.65)
        } else {
            EDGE
        });
        bg.0 = if focused {
            Color::srgb(0.17, 0.24, 0.30)
        } else if access.high_contrast {
            Color::srgb(0.045, 0.045, 0.05)
        } else {
            Color::srgb(0.08, 0.16, 0.21)
        };
    }
    for (c, mut bg, mut border) in &mut samples {
        bg.0 = rgb([pal.ice, pal.glacier, pal.black_ice, pal.warning][c.0]);
        *border = BorderColor::all(if access.high_contrast {
            Color::WHITE
        } else {
            EDGE
        });
    }
    for mut bg in &mut cards {
        bg.0 = if access.high_contrast {
            Color::srgb(0.035, 0.039, 0.044)
        } else {
            CARD
        };
    }
    for mut bg in &mut shells {
        bg.0 = if access.high_contrast {
            Color::srgb(0.012, 0.014, 0.016)
        } else {
            BG
        };
    }
    for mut v in &mut extra {
        *v = if access.extra_symbols {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut e in &mut warning {
        let v = display::warning_intensity(access, time.elapsed_secs_f64());
        e.color = Color::srgb(v, v, v);
    }
}
fn update_viewport(
    window: Query<&Window, With<PrimaryWindow>>,
    mut dim: Query<&mut Dimension, With<Viewport>>,
) {
    if let (Ok(w), Ok(mut d)) = (window.single(), dim.single_mut()) {
        **d = Vec2::new(w.width(), w.height());
    }
}
fn apply_lunex_shell(
    bounds: Query<&Dimension, With<Bounds>>,
    mut shell: Query<&mut Node, With<Shell>>,
) {
    if let (Ok(b), Ok(mut n)) = (bounds.single(), shell.single_mut()) {
        if b.x > 100. {
            n.width = px(b.x.min(940.));
            n.max_height = px(b.y);
        }
    }
}
