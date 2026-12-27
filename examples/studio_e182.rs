// E182 local, native Lunex display/accessibility fixture. Never saves preferences.
#[path = "../src/studio/display/mod.rs"]
mod display;
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/studio/metrics/mod.rs"]
mod metrics;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    camera::RenderTarget,
    ecs::hierarchy::ChildSpawnerCommands,
    gltf::GltfAssetLabel,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    light::DirectionalLightShadowMap,
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    text::TextLayoutInfo,
    ui::{ComputedNode, InteractionDisabled, UiGlobalTransform},
    ui_widgets::{Activate, Button},
    window::{PresentMode, PrimaryWindow, WindowResolution},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiLunexPlugins, UiSystems};
use display::{DisplayDraft, Field, Level, Palette, Profile, Screen, Settings, Status, Vision};
use locale::{Catalog, Language};
use metrics::{MetricsPlugin, MetricsSnapshot};
use std::path::PathBuf;
const SURFACE: Color = Color::srgb(0.030, 0.062, 0.090);
const PANEL: Color = Color::srgb(0.063, 0.113, 0.153);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.77, 0.81, 0.84);
const LINE: Color = Color::srgb(0.22, 0.34, 0.43);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Graphics,
    Access,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
enum Control {
    Tab(Page),
    Field(Field),
    Preview,
    Apply,
    Cancel,
    Keep,
    Revert,
}
#[derive(Resource)]
struct AppState {
    draft: DisplayDraft,
    cat: Catalog,
    lang: Language,
    page: Page,
    focus_request: Option<Control>,
    current: Settings,
    scene_loaded: usize,
    scene_expected: usize,
    motion_clock: f32,
    particle_count: usize,
    mode_request_at: Option<f64>,
    screen_verified: bool,
    out: Option<PathBuf>,
    proof: Option<Proof>,
    frame: u32,
}
impl AppState {
    fn l(&self, de: &'static str, en: &'static str) -> &'static str {
        if self.lang == Language::De { de } else { en }
    }
    fn tx(&self, k: &str) -> String {
        self.cat.text(k, self.lang).expect("existing E170 key")
    }
    fn execute(&mut self, c: Control, now: f64) {
        if self.draft.trial().is_some()
            && !matches!(c, Control::Keep | Control::Revert | Control::Cancel)
        {
            return;
        }
        if c == Control::Keep && !self.screen_verified {
            return;
        }
        let prior = self.draft.trial().is_some();
        match c {
            Control::Tab(p) => {
                self.page = p;
                self.focus_request = Some(Control::Tab(p));
            }
            Control::Field(f) => {
                self.draft.change(f, 1);
            }
            Control::Preview => {
                self.draft.preview(now);
                if self.draft.trial().is_some() {
                    self.focus_request = Some(Control::Revert)
                }
            }
            Control::Apply | Control::Keep => {
                if c == Control::Keep {
                    let observed = self.draft.effective().screen;
                    // screen_verified was populated by the actual window adapter.
                    self.draft.confirm_preview(now, observed);
                } else {
                    self.draft.apply(now);
                }
                self.focus_request = if self.draft.trial().is_some() {
                    Some(Control::Revert)
                } else {
                    Some(Control::Apply)
                };
            }
            Control::Cancel | Control::Revert => {
                self.draft.cancel();
                self.focus_request = Some(Control::Cancel);
            }
        }
        if !prior && self.draft.trial().is_some() {
            self.screen_verified = false;
        }
        println!(
            "E182 input {c:?} status={:?} committed={:?} pending={:?} effective={:?} time={now:.3}",
            self.draft.status(),
            self.draft.committed(),
            self.draft.pending(),
            self.draft.effective()
        );
    }
}
#[derive(Resource, Clone)]
struct Faces {
    body: Handle<Font>,
    bold: Handle<Font>,
    mono: Handle<Font>,
}
#[derive(Component)]
struct LunexViewport;
#[derive(Component)]
struct LunexBounds;
#[derive(Component)]
struct Shell;
#[derive(Component)]
struct Card;
#[derive(Component)]
struct PageNode(Page);
#[derive(Component)]
struct FocusButton;
#[derive(Component)]
struct FieldValue(Field);
#[derive(Component)]
struct Accent;
#[derive(Component)]
struct StatusLabel;
#[derive(Component)]
struct MetricsLabel;
#[derive(Component)]
struct PreviewLabel;
#[derive(Component)]
struct Modal;
#[derive(Component)]
struct Countdown;
#[derive(Component)]
struct Sample(usize);
#[derive(Component)]
struct ExtraSymbols;
#[derive(Component)]
struct SceneImage;
#[derive(Component)]
struct PreviewCamera;
#[derive(Component)]
struct PreviewLight;
#[derive(Component)]
struct Snow(usize, Vec3);
#[derive(Component)]
struct LayoutText;
#[derive(Component)]
struct WarningIcon;
#[derive(Clone)]
enum Step {
    Do(Control),
    Escape,
    WaitTimeout,
    Shot(&'static str),
}
struct Proof {
    steps: Vec<Step>,
    index: usize,
    age: u32,
    sent: bool,
    release: Option<KeyCode>,
    started: f64,
}
fn route() -> Vec<Step> {
    use Control::*;
    use Step::*;
    use display::Field as F;
    let mut v = vec![
        Shot("00-initial"),
        Do(Field(F::Profile)),
        Shot("01-draft-quality"),
        Do(Preview),
        Shot("02-preview-quality"),
        Do(Apply),
        Shot("03-applied-quality"),
        Do(Field(F::Profile)),
        Do(Preview),
        Shot("03a-preview-performance"),
        Escape,
        Shot("03b-performance-cancelled"),
        Do(Field(F::Shadows)),
        Do(Field(F::Fog)),
        Do(Field(F::Particles)),
        Do(Field(F::Sight)),
        Shot("03c-custom-draft"),
        Do(Preview),
        Shot("03d-custom-preview"),
        Escape,
        Shot("03e-custom-cancelled"),
        Do(Tab(Page::Access)),
        Do(Field(F::Contrast)),
    ];
    v.extend([
        Do(Field(F::Vision)),
        Do(Preview),
        Shot("04-deutan-preview"),
        Do(Field(F::Vision)),
        Do(Preview),
        Shot("04b-protan-preview"),
        Do(Field(F::Vision)),
        Do(Preview),
        Shot("04c-tritan-preview"),
        Do(Field(F::Vision)),
        Do(Field(F::Symbols)),
        Do(Field(F::Motion)),
        Do(Field(F::Flash)),
        Shot("05-mono-draft"),
        Do(Preview),
        Shot("06-mono-preview"),
        Do(Apply),
        Shot("07-access-applied"),
        Do(Field(F::Contrast)),
        Do(Preview),
        Escape,
        Shot("08-access-cancelled"),
        Do(Tab(Page::Graphics)),
        Do(Field(F::Screen)),
        Do(Apply),
        Shot("09-risk-countdown"),
        WaitTimeout,
        Shot("10-timeout-restored"),
        Do(Field(F::Screen)),
        Do(Preview),
        Shot("11-risk-cancel-countdown"),
        Escape,
        Shot("12-cancel-restored"),
        Do(Field(F::Screen)),
        Do(Apply),
        Shot("13-risk-keep-countdown"),
        Do(Keep),
        Shot("14-kept-local-mode"),
    ]);
    v
}
fn main() -> AppExit {
    let mut a = std::env::args().skip(1);
    let lang = match a.next().as_deref().unwrap_or("de") {
        "de" => Language::De,
        "en" => Language::En,
        _ => {
            eprintln!("de|en");
            return AppExit::error();
        }
    };
    let screen = match a.next().as_deref().unwrap_or("compact") {
        "compact" => Screen::Compact,
        "wide" => Screen::Wide,
        _ => {
            eprintln!("compact|wide");
            return AppExit::error();
        }
    };
    let out = a.next().map(PathBuf::from);
    if let Some(p) = &out {
        if p.exists() || std::fs::create_dir_all(p).is_err() {
            eprintln!("New proof directory required: {}", p.display());
            return AppExit::error();
        }
    }
    let proof = out.as_ref().map(|_| Proof {
        steps: route(),
        index: 0,
        age: 0,
        sent: false,
        release: None,
        started: 0.,
    });
    let root = std::env::current_dir().unwrap().join("assets");
    let (w, h) = screen.logical();
    let initial = Settings::new(screen);
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.014, 0.032, 0.054)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.75, 0.86, 1.),
            brightness: 650.,
            ..default()
        })
        .insert_resource(DirectionalLightShadowMap { size: 1024 })
        .insert_resource(AppState {
            draft: DisplayDraft::new(initial),
            cat: Catalog::proposals().expect("E170"),
            lang,
            page: Page::Graphics,
            focus_request: Some(Control::Field(Field::Profile)),
            current: initial,
            scene_loaded: 0,
            scene_expected: 0,
            motion_clock: 0.,
            particle_count: 0,
            mode_request_at: None,
            screen_verified: true,
            out,
            proof,
            frame: 0,
        })
        .init_resource::<InputFocus>()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E182 · Eisplanet Display Studio".into(),
                        resolution: WindowResolution::new(w, h),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(UiLunexPlugins)
        .add_plugins(MetricsPlugin)
        .add_systems(Startup, setup)
        .add_systems(PreUpdate, proof_input.before(InputSystems))
        .add_systems(
            Update,
            (keyboard, apply_pending, viewport, refresh_ui, focus_style).chain(),
        )
        .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute))
        .add_systems(Last, proof_capture)
        .run()
}
fn rgb(c: [u8; 3]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}
fn text(
    p: &mut ChildSpawnerCommands,
    f: &Faces,
    s: impl Into<String>,
    size: f32,
    color: Color,
    bold: bool,
) -> Entity {
    p.spawn((
        LayoutText,
        Text::new(s),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(if bold {
            f.bold.clone()
        } else {
            f.body.clone()
        }),
        TextColor(color),
        Node {
            flex_shrink: 0.,
            ..default()
        },
    ))
    .id()
}
fn button(p: &mut ChildSpawnerCommands, f: &Faces, id: Control, label: &str) -> Entity {
    p.spawn((
        id,
        FocusButton,
        Button,
        Node {
            padding: UiRect::axes(px(10.), px(6.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(5.)),
            min_height: px(30.),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::srgb(0.09, 0.17, 0.22)),
        BorderColor::all(LINE),
        Outline::new(px(1.5), px(1.), Color::NONE),
    ))
    .observe(activate)
    .with_children(|c| {
        text(c, f, label, 14., INK, true);
    })
    .id()
}
fn field(p: &mut ChildSpawnerCommands, f: &Faces, field: Field, label: &str) {
    p.spawn((
        Control::Field(field),
        FocusButton,
        Button,
        Node {
            width: percent(100.),
            min_height: px(29.),
            padding: UiRect::axes(px(8.), px(3.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(4.)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(Color::srgb(0.082, 0.145, 0.194)),
        BorderColor::all(LINE),
        Outline::new(px(1.5), px(1.), Color::NONE),
    ))
    .observe(activate)
    .with_children(|c| {
        text(c, f, label, 14., INK, true);
        c.spawn((
            LayoutText,
            FieldValue(field),
            Text::new(""),
            TextLayout::no_wrap(),
            TextFont::from_font_size(13.).with_font(f.mono.clone()),
            TextColor(INK),
            Node {
                flex_shrink: 0.,
                ..default()
            },
        ));
    });
}
fn card() -> Node {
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
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut r: ResMut<AppState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let faces = Faces {
        body: server.load("fonts/FiraSans-Regular.ttf"),
        bold: server.load("fonts/FiraSans-Bold.ttf"),
        mono: server.load("fonts/FiraMono-Medium.ttf"),
    };
    commands.insert_resource(faces.clone());
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
    ));
    let mut image = Image::new_target_texture(660, 380, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let handle = images.add(image);
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.36, 0.68, 0.86)),
            ..default()
        },
        RenderTarget::Image(handle.clone().into()),
        PreviewCamera,
        DistanceFog {
            color: Color::srgba(0.55, 0.74, 0.86, 0.),
            falloff: FogFalloff::Linear {
                start: 22.,
                end: 60.,
            },
            ..default()
        },
        Transform::from_xyz(7.5, 4.5, 13.).looking_at(Vec3::new(-0.5, 1.8, -16.), Vec3::Y),
    ));
    commands.spawn((
        PreviewLight,
        DirectionalLight {
            illuminance: 11500.,
            shadow_maps_enabled: true,
            color: Color::srgb(1., 0.93, 0.80),
            ..default()
        },
        Transform::from_xyz(-12., 9., 8.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(250., 360.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.53, 0.73, 0.80),
            perceptual_roughness: 0.93,
            ..default()
        })),
        Transform::from_xyz(0., 0., -105.),
    ));
    let instances = [
        (
            "models/transport/g_klasse.glb",
            Vec3::new(0.5, 0., 2.),
            2.15,
            1.,
        ),
        (
            "nature/models/pine_b.glb",
            Vec3::new(-5.4, 0., -4.),
            0.4,
            1.,
        ),
        (
            "nature/models/birch_b.glb",
            Vec3::new(5.0, 0., -4.),
            1.1,
            0.84,
        ),
        (
            "nature/models/stone_cluster.glb",
            Vec3::new(3.6, 0., 1.4),
            0.6,
            1.5,
        ),
        (
            "nature/models/bush_flowering.glb",
            Vec3::new(-4.3, 0., 0.),
            0.,
            1.4,
        ),
        (
            "nature/models/pine_b.glb",
            Vec3::new(-6., 0., -24.),
            0.6,
            1.35,
        ),
        (
            "nature/models/birch_b.glb",
            Vec3::new(4.0, 0., -31.),
            1.2,
            1.15,
        ),
        (
            "nature/models/pine_a.glb",
            Vec3::new(3.4, 0., -55.),
            0.6,
            1.4,
        ),
        (
            "nature/models/pine_b.glb",
            Vec3::new(-7., 0., -73.),
            1.3,
            1.5,
        ),
        (
            "nature/models/stone_tall.glb",
            Vec3::new(8., 0., -47.),
            0.7,
            2.7,
        ),
        (
            "nature/models/pine_b.glb",
            Vec3::new(-8., 0., -13.),
            0.9,
            1.08,
        ),
        (
            "nature/models/pine_a.glb",
            Vec3::new(-8.1, 0., -5.),
            1.1,
            0.84,
        ),
        (
            "nature/models/stone_cluster.glb",
            Vec3::new(5.3, 0., -2.),
            1.5,
            1.1,
        ),
        (
            "nature/models/bush_flowering.glb",
            Vec3::new(-5.6, 0., 2.2),
            0.7,
            1.5,
        ),
        (
            "nature/models/pine_b.glb",
            Vec3::new(7., 0., -19.),
            0.2,
            1.25,
        ),
        (
            "nature/models/pine_a.glb",
            Vec3::new(-5., 0., -38.),
            1.35,
            1.4,
        ),
    ];
    r.scene_expected = instances.len();
    for (path, pos, yaw, scale) in instances {
        commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                Transform::from_translation(pos)
                    .with_rotation(Quat::from_rotation_y(yaw))
                    .with_scale(Vec3::splat(scale)),
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<AppState>| s.scene_loaded += 1);
    }
    let snow_mesh = meshes.add(Sphere::new(0.065).mesh().uv(8, 4));
    let snow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.83, 0.95, 1.),
        unlit: true,
        ..default()
    });
    for i in 0..96 {
        let pos = Vec3::new(
            ((i * 97 % 139) as f32 / 139. - 0.5) * 22.,
            1. + ((i * 37 % 83) as f32 / 83.) * 6.,
            8. - ((i * 59 % 167) as f32 / 167.) * 44.,
        );
        commands.spawn((
            Snow(i, pos),
            Mesh3d(snow_mesh.clone()),
            MeshMaterial3d(snow_mat.clone()),
            Transform::from_translation(pos),
            Visibility::Hidden,
        ));
    }
    let (w, h) = r.current.screen.logical();
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            Dimension::from((w as f32, h as f32)),
            LunexViewport,
        ))
        .with_children(|p| {
            p.spawn((
                LunexBounds,
                UiLayout::boundary()
                    .pos1(Ab(12.))
                    .pos2(Rl(100.) - Ab(12.))
                    .pack(),
            ));
        });
    commands
        .spawn(Node {
            width: percent(100.),
            height: percent(100.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|root| {
            root.spawn((
                Shell,
                Node {
                    width: px(w as f32 - 24.),
                    max_height: px(h as f32 - 24.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.),
                    padding: UiRect::all(px(11.)),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(8.)),
                    ..default()
                },
                BackgroundColor(SURFACE),
                BorderColor::all(LINE),
            ))
            .with_children(|s| {
                s.spawn(Node {
                    width: percent(100.),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(1.),
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn((
                            Accent,
                            LayoutText,
                            Text::new(r.tx("settings.caption")),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(12.).with_font(faces.bold.clone()),
                            TextColor(MUTED),
                        ));
                        text(
                            c,
                            &faces,
                            r.l("Grafik & Barrierearmut", "Graphics & accessibility"),
                            22.,
                            INK,
                            true,
                        );
                    });
                    p.spawn((
                        LayoutText,
                        StatusLabel,
                        Text::new(""),
                        TextLayout::no_wrap(),
                        TextFont::from_font_size(13.).with_font(faces.mono.clone()),
                        TextColor(INK),
                    ));
                });
                s.spawn(Node {
                    column_gap: px(5.),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|p| {
                    button(
                        p,
                        &faces,
                        Control::Tab(Page::Graphics),
                        r.l("01  Grafik", "01  Graphics"),
                    );
                    button(
                        p,
                        &faces,
                        Control::Tab(Page::Access),
                        r.l("02  Barrierearm", "02  Accessibility"),
                    );
                    text(
                        p,
                        &faces,
                        r.l(
                            "Werte lokal ausprobieren · nichts gespeichert",
                            "Preview locally · no settings saved",
                        ),
                        12.,
                        MUTED,
                        false,
                    );
                });
                s.spawn(Node {
                    width: percent(100.),
                    column_gap: px(9.),
                    align_items: AlignItems::Stretch,
                    ..default()
                })
                .with_children(|p| {
                    for page in [Page::Graphics, Page::Access] {
                        p.spawn((
                            PageNode(page),
                            Card,
                            Node {
                                width: percent(50.),
                                flex_grow: 1.,
                                ..card()
                            },
                            BackgroundColor(PANEL),
                            BorderColor::all(LINE),
                        ))
                        .with_children(|c| {
                            text(
                                c,
                                &faces,
                                if page == Page::Graphics {
                                    r.l("RENDERING / ENTWURF", "RENDERING / DRAFT")
                                } else {
                                    r.l("DARSTELLUNG / ENTWURF", "ACCESSIBILITY / DRAFT")
                                },
                                14.,
                                INK,
                                true,
                            );
                            if page == Page::Graphics {
                                for (f, l) in [
                                    (Field::Profile, r.l("Qualitätsprofil", "Quality profile")),
                                    (Field::Shadows, r.l("Schatten", "Shadows")),
                                    (Field::Fog, r.l("Nebel", "Fog")),
                                    (Field::Particles, r.l("Partikel", "Particles")),
                                    (Field::Sight, r.l("Sichtweite", "View distance")),
                                    (Field::Screen, r.l("Fensterauflösung", "Window size")),
                                ] {
                                    field(c, &faces, f, l);
                                }
                                text(
                                    c,
                                    &faces,
                                    r.l(
                                        "Bildwechsel erfordert Bestätigung.",
                                        "Display changes require confirmation.",
                                    ),
                                    12.,
                                    MUTED,
                                    false,
                                );
                            } else {
                                for (f, l) in [
                                    (Field::Contrast, r.l("Hoher Kontrast", "High contrast")),
                                    (
                                        Field::Vision,
                                        r.l("Farbseh-Palette", "Color vision palette"),
                                    ),
                                    (Field::Symbols, r.l("Zusatzsymbole", "Extra markers")),
                                    (Field::Motion, r.l("Bewegung reduzieren", "Reduce motion")),
                                    (Field::Flash, r.l("Blitze reduzieren", "Reduce flashes")),
                                ] {
                                    field(c, &faces, f, l);
                                }
                                text(
                                    c,
                                    &faces,
                                    r.l(
                                        "Symbole und Namen bleiben ohne Farbe eindeutig.",
                                        "Symbols and names work without color.",
                                    ),
                                    12.,
                                    MUTED,
                                    false,
                                );
                            }
                        });
                    }
                    p.spawn((
                        Card,
                        Node {
                            width: percent(50.),
                            flex_grow: 1.,
                            ..card()
                        },
                        BackgroundColor(PANEL),
                        BorderColor::all(LINE),
                    ))
                    .with_children(|c| {
                        c.spawn((
                            Accent,
                            LayoutText,
                            Text::new(r.l("TESTFELD / LIVE", "LIVE TEST FIELD")),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(14.).with_font(faces.bold.clone()),
                            TextColor(INK),
                        ));
                        c.spawn((
                            SceneImage,
                            ImageNode::new(handle.clone()),
                            Node {
                                width: percent(100.),
                                height: px(139.),
                                border_radius: BorderRadius::all(px(4.)),
                                ..default()
                            },
                        ));
                        c.spawn((
                            LayoutText,
                            PreviewLabel,
                            Text::new(""),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(12.).with_font(faces.body.clone()),
                            TextColor(MUTED),
                            Node {
                                min_width: px(0.),
                                max_width: percent(100.),
                                ..default()
                            },
                        ));
                        c.spawn(Node {
                            column_gap: px(4.),
                            width: percent(100.),
                            ..default()
                        })
                        .with_children(|row| {
                            for (i, key, icon) in [
                                (0, "material.eis", "ice-normal"),
                                (1, "material.gletschereis", "ice-glacier"),
                                (2, "material.schwarzeis", "ice-black"),
                                (3, "", "warning"),
                            ] {
                                row.spawn((
                                    Sample(i),
                                    Node {
                                        flex_grow: 1.,
                                        flex_basis: px(0.),
                                        min_width: px(0.),
                                        min_height: px(53.),
                                        padding: UiRect::all(px(3.)),
                                        row_gap: px(1.),
                                        border: UiRect::all(px(1.)),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    BackgroundColor(PANEL),
                                    BorderColor::all(LINE),
                                ))
                                .with_children(|q| {
                                    let image = server
                                        .load(format!("ui/svg/status/raster/{icon}-snow-48.png"));
                                    let mut entity = q.spawn((
                                        ImageNode::new(image),
                                        Node {
                                            width: px(25.),
                                            height: px(25.),
                                            flex_shrink: 0.,
                                            ..default()
                                        },
                                    ));
                                    if i == 3 {
                                        entity.insert(WarningIcon);
                                    }
                                    text(
                                        q,
                                        &faces,
                                        if i == 3 {
                                            r.l("Warnung", "Warning").to_owned()
                                        } else {
                                            r.tx(key)
                                        },
                                        11.,
                                        INK,
                                        true,
                                    );
                                    q.spawn((
                                        LayoutText,
                                        ExtraSymbols,
                                        Text::new(["I", "II", "III", "!"][i]),
                                        TextLayout::no_wrap(),
                                        TextFont::from_font_size(10.).with_font(faces.mono.clone()),
                                        TextColor(INK),
                                    ));
                                });
                            }
                        });
                        c.spawn((
                            LayoutText,
                            MetricsLabel,
                            Text::new(""),
                            TextLayout::no_wrap(),
                            TextFont::from_font_size(11.).with_font(faces.mono.clone()),
                            TextColor(MUTED),
                        ));
                    });
                });
                s.spawn(Node {
                    width: percent(100.),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: px(6.),
                    ..default()
                })
                .with_children(|p| {
                    text(
                        p,
                        &faces,
                        r.l(
                            "TAB Fokus · ENTER / ← → Wert · ESC Abbruch",
                            "TAB focus · ENTER / ← → value · ESC cancel",
                        ),
                        12.,
                        MUTED,
                        false,
                    );
                    p.spawn(Node {
                        column_gap: px(5.),
                        ..default()
                    })
                    .with_children(|a| {
                        button(a, &faces, Control::Preview, r.l("Vorschau", "Preview"));
                        button(a, &faces, Control::Cancel, &r.tx("common.button.cancel"));
                        button(a, &faces, Control::Apply, &r.tx("settings.button.apply"));
                    });
                });
            });
        });
    commands.spawn((Modal,Node{position_type:PositionType::Absolute,left:px(0.),right:px(0.),top:px(0.),bottom:px(0.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,display:Display::None,..default()},
  BackgroundColor(Color::srgba(0.008,0.017,0.030,0.83)),GlobalZIndex(90))).with_children(|p|{
    p.spawn((Node{width:px(470.),max_width:percent(92.),row_gap:px(12.),padding:UiRect::all(px(20.)),flex_direction:FlexDirection::Column,border:UiRect::all(px(2.)),border_radius:BorderRadius::all(px(7.)),..default()},BackgroundColor(SURFACE),BorderColor::all(Color::WHITE))).with_children(|c|{
      text(c,&faces,r.l("Bildschirmwechsel bestätigen","Confirm window change"),22.,INK,true);
      text(c,&faces,r.l("Wenn das Bild nicht stimmt, nichts tun.\nDie alten Werte kehren automatisch zurück.","If the picture is wrong, do nothing.\nThe previous settings return automatically."),15.,INK,false);
      c.spawn((LayoutText,Countdown,Text::new(""),TextLayout::no_wrap(),TextFont::from_font_size(18.).with_font(faces.mono.clone()),TextColor(INK)));
      c.spawn(Node{column_gap:px(8.),..default()}).with_children(|b|{
        button(b,&faces,Control::Keep,r.l("Behalten","Keep changes"));button(b,&faces,Control::Revert,r.l("Zurücksetzen","Revert"));
      });
    });
 });
}
fn activate(
    e: On<Activate>,
    q: Query<&Control, Without<InteractionDisabled>>,
    mut r: ResMut<AppState>,
    time: Res<Time<Real>>,
) {
    if let Ok(c) = q.get(e.entity) {
        r.execute(*c, time.elapsed_secs_f64());
    }
}
fn visible(c: Control, r: &AppState) -> bool {
    if r.draft.trial().is_some() {
        return matches!(c, Control::Revert) || c == Control::Keep && r.screen_verified;
    }
    match c {
        Control::Keep | Control::Revert => false,
        Control::Field(f) => {
            if matches!(
                f,
                Field::Profile
                    | Field::Shadows
                    | Field::Fog
                    | Field::Particles
                    | Field::Sight
                    | Field::Screen
            ) {
                r.page == Page::Graphics
            } else {
                r.page == Page::Access
            }
        }
        _ => true,
    }
}
fn keyboard(
    mut r: ResMut<AppState>,
    k: Res<ButtonInput<KeyCode>>,
    q: Query<(Entity, &Control)>,
    mut focus: ResMut<InputFocus>,
    time: Res<Time<Real>>,
) {
    if k.just_pressed(KeyCode::Escape) {
        r.execute(Control::Cancel, time.elapsed_secs_f64());
    }
    if k.just_pressed(KeyCode::Tab) {
        let ids: Vec<_> = q.iter().filter(|(_, c)| visible(**c, &r)).collect();
        if !ids.is_empty() {
            let i = ids
                .iter()
                .position(|(e, _)| Some(*e) == focus.get())
                .unwrap_or(ids.len() - 1);
            let step = if k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight) {
                ids.len() - 1
            } else {
                1
            };
            focus.set(ids[(i + step) % ids.len()].0, FocusCause::Navigated);
        }
    }
    if k.just_pressed(KeyCode::ArrowLeft) || k.just_pressed(KeyCode::ArrowRight) {
        if let Some(Control::Field(f)) = focus.get().and_then(|e| q.get(e).ok()).map(|(_, c)| *c) {
            r.draft.change(
                f,
                if k.just_pressed(KeyCode::ArrowLeft) {
                    -1
                } else {
                    1
                },
            );
        }
    }
    if let Some(request) = r.focus_request.take() {
        if let Some((e, _)) = q.iter().find(|(_, id)| **id == request) {
            focus.set(e, FocusCause::Navigated);
        }
    }
}
fn apply_pending(
    mut r: ResMut<AppState>,
    time: Res<Time<Real>>,
    mut win: Query<&mut Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Projection, &mut DistanceFog), With<PreviewCamera>>,
    mut lights: Query<&mut DirectionalLight, With<PreviewLight>>,
    mut shadow: ResMut<DirectionalLightShadowMap>,
    mut snow: Query<(&Snow, &mut Transform, &mut Visibility)>,
) {
    let now = time.elapsed_secs_f64();
    if r.draft.tick(now) {
        println!(
            "E182 TIMEOUT at {now:.3}, restored {:?}",
            r.draft.committed()
        );
        r.focus_request = Some(Control::Field(Field::Screen));
    }
    let next = r.draft.effective();
    if r.draft.trial().is_some() && r.mode_request_at.is_some_and(|t| now - t > 0.25) {
        let (w, h) = next.screen.physical_target();
        r.screen_verified = win
            .single()
            .is_ok_and(|win| win.physical_width() == w && win.physical_height() == h);
    }
    if r.current.screen != next.screen {
        let (w, h) = next.screen.physical_target();
        if let Ok(mut window) = win.single_mut() {
            window.resolution.set_physical_resolution(w, h);
            r.mode_request_at = Some(now);
            println!("E182 WINDOW request physical {w}x{h} at {now:.3}");
        }
    }
    if r.mode_request_at.is_some_and(|t| now - t > 2.0) && r.draft.trial().is_some() {
        let (w, h) = next.screen.physical_target();
        if win
            .single()
            .is_ok_and(|win| win.physical_width() != w || win.physical_height() != h)
        {
            r.draft.backend_rejected();
            r.focus_request = Some(Control::Field(Field::Screen));
            println!("E182 backend rejected display request; restored");
            r.mode_request_at = None;
        }
    }
    if let Ok(mut light) = lights.single_mut() {
        if light.shadow_maps_enabled != next.graphics.shadows_enabled() {
            light.shadow_maps_enabled = next.graphics.shadows_enabled();
        }
    }
    if shadow.size != next.graphics.shadow_map_px() as usize {
        shadow.size = next.graphics.shadow_map_px() as usize;
    }
    if let Ok((mut projection, mut fog)) = cameras.single_mut() {
        if let Projection::Perspective(lens) = projection.as_mut() {
            lens.far = next.graphics.sight_m as f32;
        }
        fog.color = Color::srgba(
            0.54,
            0.72,
            0.84,
            if next.graphics.fog == Level::Off {
                0.
            } else {
                1.
            },
        );
        fog.falloff = match next.graphics.fog {
            Level::Off => FogFalloff::Linear {
                start: 150.,
                end: 200.,
            },
            Level::Low => FogFalloff::Linear {
                start: 28.,
                end: 88.,
            },
            Level::High => FogFalloff::Linear {
                start: 15.,
                end: 52.,
            },
        };
    }
    if !next.access.reduce_motion {
        r.motion_clock += time.delta_secs().min(0.1);
    }
    let count = next.graphics.particles_count();
    r.particle_count = count;
    for (Snow(i, base), mut t, mut visible) in &mut snow {
        *visible = if *i < count {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let phase = r.motion_clock * 0.4 + *i as f32 * 0.22;
        t.translation = *base
            + Vec3::new(
                phase.sin() * 0.32,
                -(r.motion_clock * 0.33 + *i as f32 * 0.03).rem_euclid(5.),
                phase.cos() * 0.19,
            );
    }
    if r.current != next {
        println!(
            "E182 effective {:?} shadow_map={} particles={} motion={} flash={}",
            next, shadow.size, count, !next.access.reduce_motion, !next.access.reduce_flash
        );
    }
    r.current = next;
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    mut r: Query<&mut Dimension, With<LunexViewport>>,
) {
    if let (Ok(w), Ok(mut d)) = (w.single(), r.single_mut()) {
        **d = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(
    bounds: Query<&Dimension, With<LunexBounds>>,
    mut shell: Query<&mut Node, With<Shell>>,
    mut image: Query<&mut Node, (With<SceneImage>, Without<Shell>)>,
) {
    if let (Ok(b), Ok(mut s)) = (bounds.single(), shell.single_mut()) {
        if b.x > 100. && b.y > 100. {
            s.width = px(b.x.min(1120.));
            s.max_height = px(b.y);
            if let Ok(mut img) = image.single_mut() {
                img.height = px((b.y * 0.36).clamp(128., 240.));
            }
        }
    }
}
fn level(l: Level, r: &AppState) -> String {
    match l {
        Level::Off => r.tx("settings.off"),
        Level::Low => r.l("Mittel", "Medium").into(),
        Level::High => r.l("Hoch", "High").into(),
    }
}
fn toggle(v: bool, r: &AppState) -> String {
    r.tx(if v { "settings.on" } else { "settings.off" })
}
fn field_value(f: Field, r: &AppState) -> String {
    let p = r.draft.pending();
    match f {
        Field::Profile => match p.graphics.profile {
            Profile::Performance => r.l("Leistung", "Performance"),
            Profile::Balanced => r.l("Ausgewogen", "Balanced"),
            Profile::Quality => r.l("Qualität", "Quality"),
            Profile::Custom => r.l("Individuell", "Custom"),
        }
        .into(),
        Field::Shadows => level(p.graphics.shadows, r),
        Field::Fog => level(p.graphics.fog, r),
        Field::Particles => level(p.graphics.particles, r),
        Field::Sight => format!("{} m", p.graphics.sight_m),
        Field::Screen => {
            let (w, h) = p.screen.physical_target();
            format!("{w}×{h}")
        }
        Field::Contrast => toggle(p.access.high_contrast, r),
        Field::Symbols => toggle(p.access.extra_symbols, r),
        Field::Motion => toggle(p.access.reduce_motion, r),
        Field::Flash => toggle(p.access.reduce_flash, r),
        Field::Vision => match p.access.vision {
            Vision::Standard => "Standard",
            Vision::Deutan => "Deutan",
            Vision::Protan => "Protan",
            Vision::Tritan => "Tritan",
            Vision::Monochrome => r.l("Monochrom", "Monochrome"),
        }
        .into(),
    }
}
fn refresh_ui(
    r: Res<AppState>,
    snap: Res<MetricsSnapshot>,
    time: Res<Time<Real>>,
    mut pages: Query<(&PageNode, &mut Node), Without<Modal>>,
    mut modal: Query<&mut Node, (With<Modal>, Without<PageNode>)>,
    mut texts: ParamSet<(
        Query<(&FieldValue, &mut Text)>,
        Query<&mut Text, With<StatusLabel>>,
        Query<&mut Text, With<Countdown>>,
        Query<&mut Text, With<PreviewLabel>>,
        Query<&mut Text, With<MetricsLabel>>,
    )>,
    mut extra: Query<&mut Visibility, With<ExtraSymbols>>,
    mut samples: Query<(&Sample, &mut BackgroundColor, &mut BorderColor)>,
    mut accents: Query<&mut TextColor, With<Accent>>,
    mut shells: Query<&mut BackgroundColor, (With<Shell>, Without<Sample>, Without<Card>)>,
    mut cards: Query<&mut BackgroundColor, (With<Card>, Without<Sample>, Without<Shell>)>,
    mut warning: Query<&mut ImageNode, With<WarningIcon>>,
) {
    let a = r.draft.effective().access;
    let pal = Palette::for_vision(a.vision);
    let now = time.elapsed_secs_f64();
    for (p, mut n) in &mut pages {
        n.display = if r.page == p.0 {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut n in &mut modal {
        n.display = if r.draft.trial().is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (f, mut t) in &mut texts.p0() {
        let val = format!("‹  {}  ›", field_value(f.0, &r));
        if t.0 != val {
            t.0 = val;
        }
    }
    for mut t in &mut texts.p1() {
        t.0 = match r.draft.status() {
            Status::Clean => r.l("BESTÄTIGT", "CONFIRMED"),
            Status::Draft => r.l("ENTWURF · NICHT AKTIV", "DRAFT · NOT ACTIVE"),
            Status::VisualPreview => r.l("LIVE-VORSCHAU", "LIVE PREVIEW"),
            Status::RiskyPreview => r.l("BESTÄTIGUNG NÖTIG", "CONFIRM REQUIRED"),
            Status::Applied => r.l("LOKAL ÜBERNOMMEN", "LOCALLY APPLIED"),
            Status::Cancelled => r.l("ABGEBROCHEN · WIEDERHERGESTELLT", "CANCELLED · RESTORED"),
            Status::TimedOut => r.l(
                "ZEIT ABGELAUFEN · WIEDERHERGESTELLT",
                "TIMED OUT · RESTORED",
            ),
            Status::BackendRejected => r.l(
                "NICHT VERFÜGBAR · WIEDERHERGESTELLT",
                "UNAVAILABLE · RESTORED",
            ),
        }
        .into();
    }
    for mut t in &mut texts.p2() {
        t.0 = format!(
            "{}  {:02} s",
            r.l("Automatische Rückkehr in", "Automatic revert in"),
            r.draft.remaining(now).unwrap_or(0.).ceil() as u32
        );
    }
    let g = r.draft.effective().graphics;
    for mut t in &mut texts.p3() {
        t.0 = format!(
            "{}: {} px · {}: {} · {}: {} m",
            r.l("Schatten", "Shadows"),
            if g.shadows_enabled() {
                g.shadow_map_px()
            } else {
                0
            },
            r.l("Partikel", "Particles"),
            r.particle_count,
            r.l("Sicht", "View"),
            g.sight_m
        );
    }
    for mut t in &mut texts.p4() {
        t.0 = if let Some(f) = snap.frame {
            format!("E172  {:.1} FPS / {:.1} ms  ·  local", f.fps, f.p50_ms)
        } else {
            "E172  — / —  ·  local".into()
        };
    }
    for mut v in &mut extra {
        *v = if a.extra_symbols {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (s, mut bg, mut border) in &mut samples {
        bg.0 = rgb([pal.ice, pal.glacier, pal.black_ice, pal.warning][s.0]);
        *border = BorderColor::all(if a.high_contrast { Color::WHITE } else { LINE });
    }
    for mut t in &mut accents {
        t.0 = rgb(pal.accent);
    }
    for mut bg in &mut shells {
        bg.0 = if a.high_contrast {
            Color::srgb(0.012, 0.014, 0.016)
        } else {
            SURFACE
        };
    }
    for mut bg in &mut cards {
        bg.0 = if a.high_contrast {
            Color::srgb(0.035, 0.039, 0.044)
        } else {
            PANEL
        };
    }
    for mut img in &mut warning {
        let v = display::warning_intensity(a, now);
        img.color = Color::srgb(v, v, v);
    }
}
fn focus_style(
    r: Res<AppState>,
    focus: Res<InputFocus>,
    mut q: Query<
        (
            Entity,
            &Control,
            &mut BorderColor,
            &mut BackgroundColor,
            &mut Outline,
            Has<InteractionDisabled>,
        ),
        With<FocusButton>,
    >,
    mut commands: Commands,
) {
    let a = r.draft.effective().access;
    let p = Palette::for_vision(a.vision);
    for (e, c, mut border, mut bg, mut outline, disabled) in &mut q {
        let active = visible(*c, &r);
        if active && disabled {
            commands.entity(e).remove::<InteractionDisabled>();
        } else if !active && !disabled {
            commands.entity(e).insert(InteractionDisabled);
        }
        let focused = focus.get() == Some(e) && active;
        let selected = matches!(*c,Control::Tab(page) if r.page==page);
        outline.color = if focused { Color::WHITE } else { Color::NONE };
        *border = BorderColor::all(if focused {
            Color::WHITE
        } else if a.high_contrast {
            Color::srgb(0.67, 0.67, 0.67)
        } else if selected {
            rgb(p.accent)
        } else {
            LINE
        });
        bg.0 = if focused {
            Color::srgb(0.21, 0.25, 0.29)
        } else if selected {
            Color::srgb(0.17, 0.24, 0.28)
        } else if a.high_contrast {
            Color::srgb(0.06, 0.06, 0.07)
        } else {
            Color::srgb(0.082, 0.145, 0.194)
        };
    }
}
fn proof_input(
    mut r: ResMut<AppState>,
    q: Query<(Entity, &Control, Has<InteractionDisabled>)>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut focus: ResMut<InputFocus>,
    mut keys: MessageWriter<KeyboardInput>,
    time: Res<Time<Real>>,
) {
    let Ok(window) = window.single() else { return };
    let now = time.elapsed_secs_f64();
    let ready = r.scene_loaded == r.scene_expected && r.scene_expected > 0;
    let status = r.draft.status();
    let keep_ready = r.screen_verified;
    let Some(p) = r.proof.as_mut() else { return };
    if let Some(key) = p.release.take() {
        keys.write(KeyboardInput {
            key_code: key,
            logical_key: if key == KeyCode::Escape {
                Key::Escape
            } else {
                Key::Enter
            },
            state: ButtonState::Released,
            text: None,
            repeat: false,
            window,
        });
    }
    if p.index >= p.steps.len() || !ready {
        return;
    }
    let step = p.steps[p.index].clone();
    p.age += 1;
    if !p.sent && p.age >= 4 {
        match step {
            Step::Do(c) => {
                if c == Control::Keep && !keep_ready {
                    return;
                }
                let Some((e, _, _)) = q.iter().find(|(_, id, disabled)| **id == c && !*disabled)
                else {
                    return;
                };
                focus.set(e, FocusCause::Navigated);
                keys.write(KeyboardInput {
                    key_code: KeyCode::Enter,
                    logical_key: Key::Enter,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window,
                });
                p.release = Some(KeyCode::Enter);
                p.sent = true;
                p.started = now;
            }
            Step::Escape => {
                keys.write(KeyboardInput {
                    key_code: KeyCode::Escape,
                    logical_key: Key::Escape,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window,
                });
                p.release = Some(KeyCode::Escape);
                p.sent = true;
                p.started = now;
            }
            Step::WaitTimeout => {
                if status == Status::TimedOut {
                    p.index += 1;
                    p.age = 0;
                }
            }
            Step::Shot(_) => {}
        }
    } else if matches!(step, Step::Do(_) | Step::Escape) && p.sent && now - p.started > 0.065 {
        p.index += 1;
        p.age = 0;
        p.sent = false;
    }
}
fn proof_capture(
    mut r: ResMut<AppState>,
    window: Query<&Window, With<PrimaryWindow>>,
    texts: Query<(&Text, &ComputedNode, &TextLayoutInfo, &UiGlobalTransform), With<LayoutText>>,
    controls: Query<(&Control, &ComputedNode, &UiGlobalTransform, &Children), With<FocusButton>>,
    info: Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    time: Res<Time<Real>>,
) {
    r.frame += 1;
    let now = time.elapsed_secs_f64();
    let loaded = r.scene_loaded == r.scene_expected && r.scene_expected > 0;
    let state = r.draft.status();
    let effective = r.draft.effective();
    let out = r.out.clone();
    let expected = effective.screen.physical_target();
    let count = r.particle_count;
    let committed = r.draft.committed();
    let pending = r.draft.pending();
    let risk = r.draft.trial().is_some();
    let verified = r.screen_verified;
    let Some(proof) = r.proof.as_mut() else {
        return;
    };
    if now > 90. {
        eprintln!("E182 proof timeout at {} loaded={loaded}", proof.index);
        exit.write(AppExit::error());
        return;
    }
    if proof.index >= proof.steps.len() {
        println!("E182 proof complete at {now:.3}s");
        exit.write(AppExit::Success);
        return;
    }
    let Step::Shot(name) = proof.steps[proof.index] else {
        return;
    };
    let Ok(w) = window.single() else { return };
    if !loaded
        || (name == "00-initial" && (now < 4.0 || proof.age < 180))
        || (name == "13-risk-keep-countdown" && !verified)
        || proof.age < 20
        || w.physical_width() != expected.0
        || w.physical_height() != expected.1
    {
        return;
    }
    let p = out.unwrap().join(format!("{name}.png"));
    if !proof.sent {
        let valid = match name {
            "00-initial" => {
                state == Status::Clean && effective.graphics.profile == Profile::Balanced
            }
            "01-draft-quality" => {
                state == Status::Draft
                    && pending.graphics.profile == Profile::Quality
                    && effective.graphics.profile == Profile::Balanced
            }
            "02-preview-quality" => {
                state == Status::VisualPreview
                    && effective.graphics.profile == Profile::Quality
                    && committed.graphics.profile == Profile::Balanced
            }
            "03-applied-quality" => {
                state == Status::Applied
                    && effective == committed
                    && committed.graphics.profile == Profile::Quality
            }
            "03a-preview-performance" => {
                state == Status::VisualPreview
                    && effective.graphics.profile == Profile::Performance
                    && !effective.graphics.shadows_enabled()
            }
            "03b-performance-cancelled" => {
                state == Status::Cancelled
                    && effective == committed
                    && committed.graphics.profile == Profile::Quality
            }
            "03c-custom-draft" => {
                state == Status::Draft
                    && pending.graphics.profile == Profile::Custom
                    && effective.graphics.profile == Profile::Quality
            }
            "03d-custom-preview" => {
                state == Status::VisualPreview
                    && effective.graphics.profile == Profile::Custom
                    && effective.graphics.sight_m == 35
                    && effective.graphics.particles == Level::Off
                    && effective.graphics.fog == Level::Off
                    && !effective.graphics.shadows_enabled()
            }
            "03e-custom-cancelled" => {
                state == Status::Cancelled
                    && effective == committed
                    && committed.graphics.profile == Profile::Quality
            }
            "04-deutan-preview" => effective.access.vision == Vision::Deutan,
            "04b-protan-preview" => effective.access.vision == Vision::Protan,
            "04c-tritan-preview" => effective.access.vision == Vision::Tritan,
            "05-mono-draft" => {
                state == Status::Draft
                    && pending.access.vision == Vision::Monochrome
                    && effective.access.vision == Vision::Tritan
            }
            "06-mono-preview" | "07-access-applied" => {
                effective.access.vision == Vision::Monochrome
                    && effective.access.high_contrast
                    && effective.access.extra_symbols
                    && effective.access.reduce_motion
                    && effective.access.reduce_flash
            }
            "08-access-cancelled" => {
                state == Status::Cancelled
                    && effective == committed
                    && effective.access.high_contrast
            }
            "09-risk-countdown" | "11-risk-cancel-countdown" | "13-risk-keep-countdown" => {
                state == Status::RiskyPreview && risk && effective.screen != committed.screen
            }
            "10-timeout-restored" => {
                state == Status::TimedOut && effective == committed && pending == committed && !risk
            }
            "12-cancel-restored" => state == Status::Cancelled && effective == committed && !risk,
            "14-kept-local-mode" => state == Status::Applied && effective == committed && !risk,
            _ => false,
        };
        if !valid {
            eprintln!(
                "E182 proof state unexpected for {name}: {state:?} {effective:?} / {committed:?}"
            );
            exit.write(AppExit::error());
            return;
        }
        let mut invalid = 0;
        let extent = Vec2::new(w.physical_width() as f32, w.physical_height() as f32);
        for (txt, node, layout, transform) in &texts {
            if node.size().length_squared() < 0.1 || layout.glyphs.is_empty() {
                continue;
            }
            let pos = transform.affine().translation;
            let min = pos - node.size() * 0.5;
            let max = min + node.size().max(layout.size);
            if !min.cmpge(Vec2::splat(-5.)).all() || !max.cmple(extent + Vec2::splat(5.)).all() {
                eprintln!(
                    "E182 invalid layout text={:?}, min={min:?}, max={max:?} ext={extent:?}",
                    txt.0
                );
                invalid += 1;
            }
        }
        // Each live control and its captions must fit its own actual button area,
        // not merely be visible somewhere on the overall screen.
        for (c, n, at, kids) in &controls {
            if n.size().length_squared() < 0.1 {
                continue;
            }
            let pos = at.affine().translation;
            let lo = pos - n.size() * 0.5;
            let hi = pos + n.size() * 0.5;
            if !lo.cmpge(Vec2::splat(-5.)).all() || !hi.cmple(extent + Vec2::splat(5.)).all() {
                eprintln!("E182 control out of viewport {c:?} {lo:?} {hi:?}");
                invalid += 1;
            }
            for k in kids {
                if let Ok((child, at, layout)) = info.get(*k) {
                    let p = at.affine().translation;
                    let size = layout.map_or(child.size(), |t| t.size.max(child.size()));
                    if !(p - size * 0.5).cmpge(lo - Vec2::splat(3.)).all()
                        || !(p + size * 0.5).cmple(hi + Vec2::splat(3.)).all()
                    {
                        eprintln!(
                            "E182 caption out of button {c:?}, at={p:?}, size={size:?}, lo={lo:?}, hi={hi:?}"
                        );
                        invalid += 1;
                    }
                }
            }
        }
        if invalid > 0 {
            eprintln!("E182 visible layout outside screen: {name}, {invalid} elements");
            exit.write(AppExit::error());
            return;
        }
        println!(
            "E182 CAPTURE {name} actual={}x{} logical={:.1}x{:.1} status={state:?} effective={effective:?} particles={count} layout_outside={invalid} (incl. button captions) time={now:.3}",
            w.physical_width(),
            w.physical_height(),
            w.width(),
            w.height()
        );
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(p.clone()));
        proof.sent = true;
    } else if p.metadata().is_ok_and(|m| m.len() > 1024) {
        proof.index += 1;
        proof.age = 0;
        proof.sent = false;
    }
}
