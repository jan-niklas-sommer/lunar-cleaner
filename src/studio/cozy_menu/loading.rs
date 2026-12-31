//! E341 fieldbook loading cover. This owns a presentation epoch, never a world or slot.
mod planet;
use super::{Art,FieldState,ForestBookLanguage,brand,image,pos,text};
use bevy::render::{
    Extract, ExtractSchedule, Render, RenderApp, RenderSystems, sync_world::MainEntity,
    view::window::ExtractedWindow,
};
use bevy::{
    camera::{ClearColorConfig, visibility::RenderLayers},
    prelude::*,
    ui::UiTargetCamera,
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

const NIGHT: Color = brand::EDGE;
const INK: Color = brand::INK;
const OCHRE: Color = brand::COPPER;
const PALE: Color = brand::MUTED;
// Responsive, foreground wait budgets: failure only, never permission to reveal.
const COVER_WAIT_LIMIT_S: f32 = 30.;
const WORLD_WAIT_LIMIT_S: f32 = 180.;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    New,
    Continue,
    Host,
    Guest,
    Split,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct Gates {
    pub session: bool,
    pub terrain: bool,
    pub snow: bool,
    pub near_objects: bool,
    pub collision_spawn: bool,
    pub cameras: bool,
}
impl Gates {
    fn ordered(self) -> [bool; 6] {
        [
            self.session,
            self.terrain,
            self.snow,
            self.near_objects,
            self.collision_spawn,
            self.cameras,
        ]
    }
    pub fn all(self) -> bool {
        self.ordered().iter().all(|&b| b)
    }
}
// Strings are presentation-only. Never pass a private source path, invitation or socket error to the UI.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    Session,
    Scene,
    Source,
    SplitDevice,
    CoverTimeout,
    WorldTimeout,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Off,
    Building,
    Revealing,
    Failed(Problem),
}
#[derive(Resource)]
pub struct LoadingScreen {
    epoch: u64,
    route: Route,
    phase: Phase,
    render_available: bool,
    gates: Gates,
    opacity: f32,
    back: bool,
    fresh_reveal: bool,
    waited_s: f32,
    waiting_for_cover: bool,
    last_foreground: bool,
    submitted: Arc<AtomicU64>,
}
impl Default for LoadingScreen {
    fn default() -> Self {
        Self {
            epoch: 0,
            route: Route::New,
            phase: Phase::Off,
            render_available: false,
            gates: Gates::default(),
            opacity: 1.,
            back: false,
            fresh_reveal: false,
            waited_s: 0.,
            waiting_for_cover: true,
            last_foreground: false,
            submitted: default(),
        }
    }
}
impl LoadingScreen {
    /// Called once per accepted entry BEFORE starting work. A delayed result must echo this epoch.
    pub fn begin(&mut self, route: Route) -> Option<u64> {
        if !self.render_available || self.phase != Phase::Off {
            return None;
        }
        self.epoch = self.epoch.checked_add(1)?;
        self.route = route;
        self.gates = default();
        self.phase = Phase::Building;
        self.opacity = 1.;
        self.back = false;
        self.fresh_reveal = false;
        self.waited_s = 0.;
        self.waiting_for_cover = true;
        self.last_foreground = false;
        Some(self.epoch)
    }
    pub fn epoch(&self) -> Option<u64> {
        (self.phase != Phase::Off).then_some(self.epoch)
    }
    pub fn route(&self) -> Route {
        self.route
    }
    pub fn pending(&self) -> bool {
        matches!(self.phase, Phase::Building | Phase::Revealing)
    }
    pub fn blocks_input(&self) -> bool {
        self.phase != Phase::Off
    }
    /// Presentation receipt, not a sleep or proof of scene readiness.
    pub fn cover_submitted(&self, id: u64) -> bool {
        self.epoch() == Some(id) && self.submitted.load(Ordering::Acquire) == id
    }
    pub fn observe(&mut self, id: u64, actual: Gates) {
        if self.epoch() != Some(id) || !self.pending() {
            return;
        }
        self.gates = actual;
        if actual.all() && self.cover_submitted(id) {
            self.fresh_reveal |= self.phase != Phase::Revealing;
            self.phase = Phase::Revealing;
        } else {
            self.phase = Phase::Building;
            self.fresh_reveal = false;
            self.opacity = 1.;
        }
    }
    pub fn fail(&mut self, id: u64, cause: Problem) {
        if self.epoch() == Some(id) {
            self.phase = Phase::Failed(cause);
            self.opacity = 1.;
        }
    }
    pub fn dismiss(&mut self, id: u64) {
        if self.epoch() == Some(id) {
            self.phase = Phase::Off;
            self.back = false;
        }
    }
    /// Owner consumes and performs its OWN real cleanup/return. Never merely hide an active session.
    pub fn take_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }
    pub fn request_back(&mut self) {
        if self.blocks_input() {
            self.back = true;
        }
    }
    /// Count only responsive visible/focused foreground frames. A minimized
    /// window, focus gap, or one synchronous stall is not a falsely elapsed budget.
    fn watchdog(&mut self, dt: f32, foreground: bool) {
        if self.phase != Phase::Building {
            self.last_foreground = false;
            return;
        }
        let cover = !self.cover_submitted(self.epoch);
        if cover != self.waiting_for_cover {
            self.waiting_for_cover = cover;
            self.waited_s = 0.;
            self.last_foreground = false;
        }
        if foreground && self.last_foreground && dt.is_finite() {
            self.waited_s += dt.clamp(0., 1.);
        }
        self.last_foreground = foreground;
        let limit = if cover {
            COVER_WAIT_LIMIT_S
        } else {
            WORLD_WAIT_LIMIT_S
        };
        if self.waited_s >= limit {
            self.fail(
                self.epoch,
                if cover {
                    Problem::CoverTimeout
                } else {
                    Problem::WorldTimeout
                },
            );
        }
    }
    fn step(&mut self, dt: f32, quiet: bool) {
        if self.phase != Phase::Revealing {
            return;
        }
        // A time delta from the expensive BUILD frame must not erase the fade.
        let first = std::mem::take(&mut self.fresh_reveal);
        self.opacity = if quiet {
            0.
        } else if first || !dt.is_finite() {
            self.opacity
        } else {
            (self.opacity - dt.clamp(0., 0.05) / 0.18).max(0.)
        };
        if self.opacity <= 0. {
            self.dismiss(self.epoch);
        }
    }
}

#[derive(Component)]
struct CoverCamera;
#[derive(Component)]
struct Backdrop;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Meter;
#[derive(Component)]
struct Tint(Color);
#[derive(Component)]
struct Back;
#[derive(Component, Clone, Copy)]
enum CopyLine {
    Title,
    Section,
    Hint,
    Return,
}
#[derive(Component)]
struct Ink(Color);

/// A UI-only camera has no scene layers, listener, world or viewport; covers both split views.
pub struct LoadingPlugin;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Paint;
impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadingScreen>()
            .init_resource::<NativeWindowRead>()
            .add_systems(PostStartup, spawn)
            .add_systems(
                PostUpdate,
                (native_window_read, motion, paint)
                    .chain()
                    .in_set(Paint)
                    .before(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Prepare),
            )
            .add_observer(click_back);
        let render_available = app.get_sub_app(RenderApp).is_some();
        app.world_mut()
            .resource_mut::<LoadingScreen>()
            .render_available = render_available;
        if render_available {
            app.add_systems(PostStartup, planet::spawn.after(spawn))
                .add_systems(Update, planet::rotate)
                .add_systems(PostUpdate, planet::update.after(paint).in_set(Paint)
                    .before(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Prepare));
        }
        if let Some(renderer) = app.get_sub_app_mut(RenderApp) {
            renderer
                .add_systems(ExtractSchedule, extract_cover)
                .add_systems(
                    Render,
                    arm_cover
                        .after(RenderSystems::Prepare)
                        .before(RenderSystems::Render),
                )
                .add_systems(
                    Render,
                    ack_cover
                        .after(RenderSystems::Render)
                        .before(RenderSystems::Cleanup),
                );
        }
    }
}
/// Winit callbacks and native window handles belong to the main thread. The actual
/// OS state, not the renderer's clamped minimum 1x1 extent, detects minimized/hidden windows.
/// No secondary OS window is created. If a port cannot report visibility/minimization,
/// a live focused real window is required instead.
#[derive(Resource, Default)]
struct NativeWindowRead(Option<(u64, Entity, UVec2)>, bool);
fn native_window_read(
    _main: bevy::ecs::system::NonSendMarker,
    screen: Res<LoadingScreen>,
    win: Query<(Entity, &Window), With<bevy::window::PrimaryWindow>>,
    mut read: ResMut<NativeWindowRead>,
) {
    read.0 = None;
    read.1 = false;
    if !screen.pending() {
        return;
    }
    let Ok((id, w)) = win.single() else {
        return;
    };
    let size = bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
        let native = windows.get_window(id)?;
        if native.is_minimized().unwrap_or(!w.focused) || !native.is_visible().unwrap_or(w.focused)
        {
            return None;
        }
        let size = native.inner_size();
        let size = UVec2::new(size.width, size.height);
        (size.x > 0 && size.y > 0 && size == UVec2::new(w.physical_width(), w.physical_height()))
            .then_some(size)
    });
    read.0 = size.map(|size| (screen.epoch, id, size));
    read.1 = read.0.is_some() && w.focused;
}

#[derive(Resource)]
struct RenderReceipt {
    epoch: u64,
    root: Entity,
    camera: Entity,
    window: Entity,
    size: UVec2,
    acquired: bool,
    sent: Arc<AtomicU64>,
}
fn extract_cover(
    mut c: Commands,
    screen: Extract<Res<LoadingScreen>>,
    root: Extract<Query<Entity, With<Backdrop>>>,
    cam: Extract<Query<Entity, With<CoverCamera>>>,
    win: Extract<Res<NativeWindowRead>>,
) {
    if screen.pending()
        && !screen.cover_submitted(screen.epoch)
        && let (Ok(root), Ok(camera), Some((epoch, window, size))) =
            (root.single(), cam.single(), win.0)
        && epoch == screen.epoch
    {
        c.insert_resource(RenderReceipt {
            epoch: screen.epoch,
            root,
            camera,
            window,
            size,
            acquired: false,
            sent: screen.submitted.clone(),
        });
    } else {
        c.remove_resource::<RenderReceipt>();
    }
}
// The same render pass must actually acquire a surface. A retained TextureView
// on its own can be stale. Require a matching extracted camera, full UI root,
// prepared view/phase and compiled cover pipeline as well. This is a conservative
// render SUBMISSION receipt, not a readback of scanout/pixels.
fn arm_cover(
    receipt: Option<ResMut<RenderReceipt>>,
    nodes: Option<Res<bevy::ui_render::ExtractedUiNodes>>,
    phases: Option<
        Res<bevy::render::render_phase::ViewSortedRenderPhases<bevy::ui_render::TransparentUi>>,
    >,
    pipelines: Option<Res<bevy::render::render_resource::PipelineCache>>,
    windows: Query<(&MainEntity, &ExtractedWindow)>,
    cameras: Query<(
        Entity,
        &MainEntity,
        &bevy::render::camera::ExtractedCamera,
        &bevy::render::view::ViewTarget,
        &bevy::ui_render::UiCameraView,
    )>,
    ui_views: Query<(
        &bevy::render::view::ExtractedView,
        &bevy::ui_render::UiViewTarget,
    )>,
    batches: Query<&bevy::ui_render::UiBatch>,
) {
    let (Some(mut r), Some(nodes), Some(phases), Some(pipelines)) =
        (receipt, nodes, phases, pipelines)
    else {
        return;
    };
    r.acquired = false;
    let Some((id, _, _, _, ui)) = cameras.iter().find(|(_, id, camera, _, _)| {
        id.id() == r.camera
            && camera.viewport.is_none()
            && camera.physical_viewport_size == Some(r.size)
            && camera.physical_target_size == Some(r.size)
            && matches!(&camera.target,
        Some(bevy::camera::NormalizedRenderTarget::Window(w)) if w.entity()==r.window)
    }) else {
        return;
    };
    let root = MainEntity::from(r.root);
    let Some((camera_id, items)) = nodes.uinodes.get(&root) else {
        return;
    };
    if *camera_id != id
        || !items.values().any(|n| match &n.item {
            bevy::ui_render::ExtractedUiItem::Node {
                color,
                rect,
                node_type,
                ..
            } => {
                color.alpha >= 0.999
                    && n.clip.is_none()
                    && matches!(node_type, bevy::ui_render::NodeType::Rect)
                    && (rect.size() - r.size.as_vec2()).abs().max_element() <= 1.
            }
            _ => false,
        })
    {
        return;
    }
    let Ok((ui_view, target)) = ui_views.get(ui.0) else {
        return;
    };
    if target.0 != id {
        return;
    }
    let Some(phase) = phases.get(&ui_view.retained_view_entity) else {
        return;
    };
    let drawable = phase.items.values().any(|item| {
        item.entity.1 == root
            && item.batch_range.start < item.batch_range.end
            && batches
                .get(item.entity.0)
                .is_ok_and(|batch| batch.range.start < batch.range.end)
            && pipelines.get_render_pipeline(item.pipeline).is_some()
    });
    if !drawable {
        return;
    }
    r.acquired = windows.iter().any(|(id, w)| {
        id.id() == r.window
            && w.physical_width == r.size.x
            && w.physical_height == r.size.y
            && w.swap_chain_texture_view.is_some()
            && w.swap_chain_texture.is_some()
    });
}
fn ack_cover(receipt: Option<Res<RenderReceipt>>, windows: Query<(&MainEntity, &ExtractedWindow)>) {
    let Some(r) = receipt.filter(|r| r.acquired) else {
        return;
    };
    if windows.iter().any(|(id, w)| {
        id.id() == r.window
            && w.physical_width == r.size.x
            && w.physical_height == r.size.y
            && w.swap_chain_texture_view.is_some()
            && w.swap_chain_texture.is_none()
    }) {
        r.sent.fetch_max(r.epoch, Ordering::Release);
    }
}
fn click_back(
    mut ev: On<bevy::picking::events::PointerClick>,
    q: Query<(), With<Back>>,
    mut screen: ResMut<LoadingScreen>,
) {
    if q.contains(ev.entity) && ev.button == bevy::picking::pointer::PointerButton::Primary {
        ev.propagate(false);
        screen.request_back();
    }
}
fn spawn(mut c: Commands, art: Res<Art>) {
    let camera = c
        .spawn((
            CoverCamera,
            Name::new("E341 fieldbook overlay only"),
            Camera2d,
            Camera {
                order: 10_000,
                is_active: false,
                clear_color: ClearColorConfig::Custom(NIGHT),
                output_mode: bevy::camera::CameraOutputMode::Write {
                    blend_state: Some(
                        bevy::render::render_resource::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                    ),
                    clear_color: ClearColorConfig::None,
                },
                ..default()
            },
            Msaa::Off,
            RenderLayers::none(),
        ))
        .id();
    let root = c
        .spawn((
            Backdrop,
            Name::new("E341 full-window ice cover"),
            UiTargetCamera(camera),
            GlobalZIndex(10_000),
            Visibility::Hidden,
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(NIGHT),
            Tint(NIGHT),
        ))
        .id();
    let sheet = c
        .spawn((
            ChildOf(root),
            Sheet,
            art.img("alw-sheet"),
            Node {
                width: px(600),
                height: px(704),
                flex_shrink: 0.,
                ..default()
            },
        ))
        .id();
    // The title image is the approved original V1, displayed undistorted at 2:1.
    let logo=image(&mut c,sheet,&art,"alw-logo",127.,135.,346.,173.);
    c.entity(logo).insert(LoadingArt);
    for (line, x, y, w, font, bold) in [
        (CopyLine::Section, 82., 100., 335., 20., true),
        (CopyLine::Title, 82., 310., 440., 38., true),
        (CopyLine::Hint, 83., 389., 435., 22., false),
    ] {
        let e = text(&mut c, sheet, &art, "", x, y, w, font, bold, INK);
        c.entity(e).insert((line, Ink(INK)));
    }
    let track = c
        .spawn((
            ChildOf(sheet),
            pos(82., 477., 436., 19.),
            Tint(PALE),
            BackgroundColor(PALE),
            Pickable::IGNORE,
        ))
        .id();
    c.spawn((
        ChildOf(track),
        Meter,
        Node {
            width: percent(0),
            height: percent(100),
            border_radius: BorderRadius::all(px(8)),
            ..default()
        },
        Tint(OCHRE),
        BackgroundColor(OCHRE),
        Pickable::IGNORE,
    ));
    let back = c
        .spawn((
            ChildOf(sheet),
            Back,
            Name::new("Return to fieldbook"),
            art.img("button-rest"),
            pos(152., 540., 296., 48.),
        ))
        .id();
    let e = text(&mut c, back, &art, "", 22., 9., 250., 20., true, INK);
    c.entity(e).insert((CopyLine::Return, Ink(INK)));
}
fn motion(
    time: Res<Time<Real>>,
    s: Option<Res<FieldState>>,
    window: Res<NativeWindowRead>,
    mut model: ResMut<LoadingScreen>,
) {
    let foreground = window.1 && window.0.is_some_and(|(epoch, _, _)| epoch == model.epoch);
    model.watchdog(time.delta_secs(), foreground);
    model.step(time.delta_secs(), s.as_ref().is_some_and(|s| s.quiet));
}
#[derive(bevy::ecs::system::SystemParam)]
struct Parts<'w, 's> {
    root: Query<'w, 's, &'static mut Visibility, With<Backdrop>>,
    camera: Query<'w, 's, &'static mut Camera, With<CoverCamera>>,
    sheet: Query<'w, 's, &'static mut UiTransform, With<Sheet>>,
    meter: Query<'w, 's, &'static mut Node, With<Meter>>,
    bg: Query<'w, 's, (&'static Tint, &'static mut BackgroundColor)>,
    images: Query<'w, 's, &'static mut ImageNode, Or<(With<Sheet>, With<Back>, With<LoadingArt>)>>,
    lines: Query<
        'w,
        's,
        (
            &'static CopyLine,
            &'static Ink,
            &'static mut Text,
            &'static mut TextColor,
        ),
    >,
}
#[derive(Component)]
struct LoadingArt;
fn paint(
    model: Res<LoadingScreen>,
    lang: Option<Res<ForestBookLanguage>>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Res<UiScale>,
    mut ui: Parts,
) {
    let on = model.blocks_input();
    if let Ok(mut root) = ui.root.single_mut() {
        root.set_if_neq(if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if let Ok(mut camera) = ui.camera.single_mut() {
        if camera.is_active != on {
            camera.is_active = on;
        }
        let expected = if model.opacity >= 1. {
            NIGHT
        } else {
            Color::NONE
        };
        if !matches!(camera.clear_color,ClearColorConfig::Custom(c) if c==expected) {
            camera.clear_color = ClearColorConfig::Custom(expected);
        }
    }
    if !on {
        return;
    }
    if let (Ok(w), Ok(mut sheet)) = (window.single(), ui.sheet.single_mut()) {
        let zoom = (w.width() / scale.0 / 640.)
            .min(w.height() / scale.0 / 744.)
            .clamp(0.1, 2.4);
        sheet.set_if_neq(UiTransform::from_scale(Vec2::splat(zoom)));
    }
    let a = model.opacity;
    for (base, mut bg) in &mut ui.bg {
        bg.set_if_neq(BackgroundColor(base.0.with_alpha(a)));
    }
    for mut img in &mut ui.images {
        let color = Color::WHITE.with_alpha(a);
        if img.color != color {
            img.color = color;
        }
    }
    let lang = lang.as_ref().map(|l| l.0).unwrap_or_default();
    let tr = |de, en| lang.text(de, en);
    let g = model.gates.ordered();
    let count = g.iter().filter(|&&b| b).count();
    if let Ok(mut meter) = ui.meter.single_mut() {
        let w = percent(count as f32 * 100. / g.len() as f32);
        if meter.width != w {
            meter.width = w;
        }
    }
    let fail = matches!(model.phase, Phase::Failed(_));
    let section = match model.route {
        Route::New => tr("Feldbuch · Neue Reise", "Fieldbook · New journey"),
        Route::Continue => tr("Feldbuch · Heimkehr", "Fieldbook · Coming home"),
        Route::Host => tr("Feldbuch · Lager eröffnen", "Fieldbook · Open camp"),
        Route::Guest => tr("Feldbuch · Gemeinsam reisen", "Fieldbook · Travel together"),
        Route::Split => tr("Feldbuch · Zwei Entdecker", "Fieldbook · Two explorers"),
    };
    let stages = [
        tr("Deine Reise wird vorbereitet …", "Preparing your journey…"),
        tr(
            "Die Startregion nimmt Gestalt an …",
            "Shaping the landing area…",
        ),
        tr("Eis und Schnee legen sich …", "Settling ice and snow…"),
        tr(
            "Wald und Häuser werden sichtbar …",
            "Unfolding the forest and village…",
        ),
        tr("Sicheren Boden finden …", "Finding safe footing…"),
        tr("Die Aussicht öffnet sich …", "Framing the view…"),
    ];
    let detail = match model.phase {
        Phase::Failed(Problem::Session) => tr(
            "Die Verbindung zur Welt ist unterbrochen.",
            "The world connection was interrupted.",
        ),
        Phase::Failed(Problem::Source) => tr(
            "Die gewählte Welt konnte nicht geöffnet werden.",
            "The selected world could not be opened.",
        ),
        Phase::Failed(Problem::SplitDevice) => tr(
            "Ein zugewiesener Controller fehlt. Bitte lokal neu zuordnen.",
            "An assigned controller disconnected. Reassign local players.",
        ),
        Phase::Failed(Problem::CoverTimeout) => tr(
            "Der Ladebildschirm konnte nicht bereitgestellt werden. Bitte erneut versuchen.",
            "The loading screen did not become ready. Please retry.",
        ),
        Phase::Failed(Problem::WorldTimeout) => tr(
            "Die Startregion wurde nicht rechtzeitig bereit. Bitte erneut versuchen.",
            "The landing area did not become ready in time. Please retry.",
        ),
        Phase::Failed(Problem::Scene) => tr(
            "Die Startregion konnte nicht aufgebaut werden.",
            "The landing area could not be prepared.",
        ),
        _ => g
            .iter()
            .position(|&b| !b)
            .map_or(tr("Die Welt ist bereit.", "The world is ready."), |i| {
                stages[i]
            }),
    };
    for (line, ink, mut label, mut color) in &mut ui.lines {
        let s = match line {
            CopyLine::Title if fail => tr("Reise unterbrochen", "Journey interrupted"),
            CopyLine::Title => tr("Welt wird geladen …", "Loading world…"),
            CopyLine::Section => section,
            CopyLine::Hint => detail,
            CopyLine::Return => tr("Zurück zum Feldbuch", "Return to fieldbook"),
        };
        if label.0 != s {
            label.0 = s.to_owned();
        }
        color.set_if_neq(TextColor(ink.0.with_alpha(a)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready() -> Gates {
        Gates {
            session: true,
            terrain: true,
            snow: true,
            near_objects: true,
            collision_spawn: true,
            cameras: true,
        }
    }
    #[test]
    fn absent_renderer_refuses_a_lifetime_instead_of_waiting_forever() {
        let mut screen = LoadingScreen::default();
        assert!(screen.begin(Route::New).is_none());
        assert!(!screen.blocks_input());
    }
    #[test]
    fn no_timer_can_reveal_a_world_or_replace_the_render_receipt() {
        let mut s = LoadingScreen {
            render_available: true,
            ..default()
        };
        let id = s.begin(Route::Guest).unwrap();
        s.observe(id, ready());
        s.step(18_000., false);
        assert!(s.blocks_input());
        assert_eq!(s.phase, Phase::Building);
        s.submitted.store(id, Ordering::Release);
        s.observe(
            id,
            Gates {
                cameras: false,
                ..ready()
            },
        );
        s.step(18_000., false);
        assert_eq!(s.phase, Phase::Building);
        s.observe(id, ready());
        s.step(0.06, false);
        assert_eq!(s.phase, Phase::Revealing);
        assert!(s.opacity > 0.);
        s.observe(
            id,
            Gates {
                near_objects: false,
                ..ready()
            },
        );
        assert_eq!(s.phase, Phase::Building);
        assert_eq!(s.opacity, 1.);
        s.observe(id, ready());
        s.step(0., true);
        assert!(!s.blocks_input());
    }
    #[test]
    fn foreground_watchdogs_fail_closed_and_never_count_hidden_time() {
        let mut screen = LoadingScreen {
            render_available: true,
            ..default()
        };
        let id = screen.begin(Route::New).unwrap();
        for _ in 0..100 {
            screen.watchdog(1000., false);
        }
        assert_eq!(screen.phase, Phase::Building);
        screen.watchdog(99., true);
        assert_eq!(screen.waited_s, 0.);
        for _ in 0..30 {
            screen.watchdog(1., true);
        }
        assert_eq!(screen.phase, Phase::Failed(Problem::CoverTimeout));
        assert!(screen.blocks_input());
        screen.dismiss(id);
        let id = screen.begin(Route::Split).unwrap();
        screen.submitted.store(id, Ordering::Release);
        for _ in 0..180 {
            screen.watchdog(1., true);
        }
        assert_eq!(screen.phase, Phase::Building);
        screen.watchdog(1., true);
        assert_eq!(screen.phase, Phase::Failed(Problem::WorldTimeout));
        assert!(screen.blocks_input());
    }
    #[test]
    fn first_reveal_cannot_consume_a_stalled_build_delta() {
        let mut screen = LoadingScreen {
            render_available: true,
            ..default()
        };
        let id = screen.begin(Route::New).unwrap();
        screen.submitted.store(id, Ordering::Release);
        screen.observe(id, ready());
        screen.step(5., false);
        assert_eq!(screen.phase, Phase::Revealing);
        assert_eq!(screen.opacity, 1.);
        screen.step(5., false);
        assert!(screen.opacity > 0.);
        assert!(screen.opacity < 1.);
    }
    #[test]
    fn errors_and_resubmits_are_bound_to_the_actual_request() {
        let mut s = LoadingScreen {
            render_available: true,
            ..default()
        };
        let first = s.begin(Route::New).unwrap();
        assert!(s.begin(Route::Split).is_none());
        s.request_back();
        assert!(s.take_back());
        assert!(!s.take_back());
        assert!(s.blocks_input());
        s.dismiss(first);
        let second = s.begin(Route::Continue).unwrap();
        s.submitted.store(first, Ordering::Release);
        s.observe(first, ready());
        s.fail(first, Problem::Scene);
        s.dismiss(first);
        assert_eq!(s.epoch(), Some(second));
        assert!(!s.cover_submitted(second));
        s.fail(second, Problem::Session);
        s.observe(second, ready());
        s.step(1000., false);
        assert!(s.blocks_input());
        assert_eq!(s.phase, Phase::Failed(Problem::Session));
    }
}
