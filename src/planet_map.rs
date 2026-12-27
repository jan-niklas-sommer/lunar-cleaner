//! Drehbare Planetenkarte (M).
//!
//! E210 uses the actual body-space MainCamera for the continuous volume map.
//! The existing independent unit-globe remains only for legacy worlds and
//! the separately owned victory/replay view. Panels and selection are shared.
//! Alle Texte bleiben ASCII: Bevys eingebaute Schrift kennt keine Umlaute.

use crate::preferences::{LocalLanguage, Preferences};
use crate::ui::locale::{self, localized};
use crate::ui::status_icons::{self, StatusIcon, Variant as StatusVariant};
use crate::{
    automation::robots::Robots,
    game::pings::Pings,
    input::{
        InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame, GamepadConfig, InputGlyphs},
    },
    palette,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        strategy_camera::Stage,
        strategy_camera_runtime::{StrategyCameraRuntime, StrategyCameraSet},
        surface_query::{DepthSurface, RadialSurface},
    },
    session::{GameState, LocalPlayer, Players, RoundSetup, types::*},
    supply::{gas::GasNetwork, placement::Buildings},
    vehicles::fleet::Fleet,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::RenderLayers,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    input_focus::tab_navigation::TabIndex,
    light::{NotShadowCaster, NotShadowReceiver, Skybox},
    math::DVec3,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    ui_widgets::{Activate, Button as WidgetButton, ScrollArea},
    window::PrimaryWindow,
};

/// Eigene Darstellungsebene, die Spielkamera sieht nur Ebene 0.
const MAP_LAYER: usize = 7;
const CAMERA_ORDER: isize = 10;
const FOV: f32 = 45.0 * std::f32::consts::PI / 180.0;
/// Kamerahöhe über der Oberfläche in Planetenradien.
const START_ALTITUDE: f32 = 1.9;
const MIN_ALTITUDE: f32 = 0.15;
const MAX_ALTITUDE: f32 = 3.5;
const ZOOM_STEP: f32 = 0.85;
const PIXELS_PER_TICK: f32 = 40.0;
/// Ab dieser Mausbewegung ist es Ziehen statt Klicken.
const DRAG_PIXELS: f32 = 5.0;
/// Drehtempo von `focus` (1/s) und Winkel, ab dem das Ziel erreicht ist.
const FOCUS_RATE: f32 = 6.0;
const FOCUS_DONE: f32 = 0.003;
/// Fortschritt so oft mit der Anzeige vergleichen.
const REFRESH_S: f32 = 0.25;
/// Anteil des Feldes, den sein Rand einnimmt.
const BORDER: f64 = 0.1;

const UNTOUCHED: Color = palette::ICE;
const PARTIAL_LOW: Color = Color::srgb_u8(0xF5, 0xC2, 0x5C);
const PARTIAL_HIGH: Color = Color::srgb_u8(0xA8, 0x43, 0x12);
const DONE: Color = Color::srgb_u8(0x1C, 0x94, 0x7E);
const SELECTED: Color = Color::srgb_u8(0xFF, 0xF0, 0x00);
const PANEL: Color = Color::srgba(0.05, 0.07, 0.14, 0.95);
/// Stable material swatches used by both the actual globe and its legend.
/// The order is MaterialId's preserved on-disk order.
const MATERIAL_MAP_COLORS: [Color; 8] = [
    Color::srgb(0.9, 0.96, 1.),
    Color::srgb(0.55, 0.82, 0.95),
    Color::srgb(0.27, 0.57, 0.83),
    Color::srgb(0.16, 0.32, 0.89),
    Color::srgb(0.15, 0.16, 0.20),
    Color::srgb(0.67, 0.31, 0.92),
    Color::srgb(0.68, 0.47, 0.24),
    Color::srgb(0.18, 0.85, 0.36),
];
const MATERIAL_MAP_UNAVAILABLE: Color = Color::srgb(0.35, 0.38, 0.44);

/// Lokaler Kartenzustand (nicht repliziert).
#[derive(Resource, Clone, Debug, Default)]
pub struct PlanetMap {
    pub selected: Option<HexId>,
    /// Feld, das in die Mitte gedreht werden soll
    pub focus: Option<HexId>,
    /// Zusätzlich hervorgehobene Stellen, etwa Restflächen aus E18
    pub markers: Vec<DVec3>,
}

impl PlanetMap {
    pub fn focus_hex(&mut self, hex: HexId) {
        self.selected = Some(hex);
        self.focus = Some(hex);
    }
}

/// Existing map action producer runs after steer to observe the same-frame selection.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct MapSteerSet;
pub struct PlanetMapPlugin;

impl Plugin for PlanetMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlanetMap>()
            .init_resource::<MapView>()
            .add_systems(Startup, create_icon_assets)
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), leave)
            .add_systems(
                Update,
                (
                    sync_open,
                    (
                        adapt_map_layout,
                        steer.in_set(MapSteerSet).run_if(legacy_steer),
                        paint_globe,
                        sync_strategy_view,
                        place_icons,
                        write_panel,
                        controller_map_hints,
                    )
                        .chain()
                        .run_if(resource_equals(InputMode::Map)),
                )
                    .chain()
                    .after(StrategyCameraSet)
                    .run_if(in_state(GameState::Playing)),
            )
            // Nach allen Update-Systemen: Dasselbe Escape, das die Karte
            // schließt, darf nicht auch noch das Pausenmenü öffnen.
            .add_systems(PostUpdate, toggle.run_if(in_state(GameState::Playing)));
    }
}

/// Ansicht und zwischengespeicherter Globus.
#[derive(Resource)]
struct MapView {
    /// Drehung der Kartenkamera, sie blickt immer zum Mittelpunkt
    rotation: Quat,
    altitude: f32,
    /// Gedrückte Maustaste auf der Karte
    press: Option<Press>,
    /// Einmal je Runde gebaut, danach ändern sich nur die Farben
    globe: Option<Globe>,
    refresh: Timer,
    strategy: bool,
    strategy_orbit: bool,
    strategy_shell: f64,
    strategy_alpha: f32,
}

struct Press {
    start: Vec2,
    last: Vec2,
    dragged: bool,
}

struct Globe {
    mesh: Handle<Mesh>,
    /// Erster Vertex je Feld
    starts: Vec<usize>,
    /// Zuletzt gezeigte Farbstufe je Feld
    shades: Vec<u8>,
    selected: Option<HexId>,
    material_map: bool,
    material_samples: Vec<crate::ui::ice_scanner::GlobalSample>,
    material_revision: Option<(u64, u64, Option<u64>)>,
}

/// Read-only native review telemetry of the actual open globe's material
/// overlay. No map state is set by this accessor; keyboard V must toggle it.
pub(crate) fn review_material_overlay(world: &World) -> Option<(bool, usize)> {
    let globe = world.get_resource::<MapView>()?.globe.as_ref()?;
    Some((globe.material_map, globe.material_samples.len()))
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            rotation: Quat::IDENTITY,
            altitude: START_ALTITUDE,
            press: None,
            globe: None,
            refresh: Timer::from_seconds(REFRESH_S, TimerMode::Repeating),
            strategy: false,
            strategy_orbit: false,
            strategy_shell: 0.,
            strategy_alpha: 0.,
        }
    }
}

impl MapView {
    fn camera_transform(&self) -> Transform {
        Transform {
            translation: self.rotation * Vec3::Z * (1.0 + self.altitude),
            rotation: self.rotation,
            ..default()
        }
    }

    fn look_at(&mut self, dir: Vec3) {
        let up = if dir.y.abs() < 0.95 { Vec3::Y } else { Vec3::X };
        self.rotation = Transform::from_translation(dir)
            .looking_at(Vec3::ZERO, up)
            .rotation;
    }

    /// Dreht um `share` des Weges auf `dir` zu und liefert den Restwinkel.
    fn turn_towards(&mut self, dir: Vec3, share: f32) -> f32 {
        let current = self.rotation * Vec3::Z;
        let arc = Quat::from_rotation_arc(current, dir);
        self.rotation = (Quat::IDENTITY.slerp(arc, share) * self.rotation).normalize();
        current.angle_between(dir) * (1.0 - share)
    }
}

/// Alles, was mit der Karte erscheint und verschwindet.
#[derive(Component)]
struct MapEntity;

#[derive(Component)]
pub(crate) struct MapCamera;
#[derive(Component)]
struct OrbitThematic;

#[derive(Component)]
struct MapText;
#[derive(Component, Clone, Copy)]
enum MapControlText {
    Close,
    Home,
    Controls,
}
#[derive(Component)]
struct MapPadReticle;

#[derive(Component, Clone, Copy)]
enum MapResponsive {
    Panel,
    Legend,
    LegendRow,
    Spacer,
}

/// The two field-color legends are mutually exclusive. Common icons and
/// interaction controls stay available in both the progression and sample map.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum MapLegendMode {
    Progress,
    Material,
    Common,
}
impl MapLegendMode {
    fn visible(self, material: bool) -> bool {
        matches!(self, Self::Common)
            || (material && matches!(self, Self::Material))
            || (!material && matches!(self, Self::Progress))
    }
}
fn map_compact(logical_height: f32, material: bool) -> bool {
    logical_height < 640. || (material && logical_height < 900.)
}

#[derive(Component)]
struct MapCompactText {
    normal: f32,
    compact: f32,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum IconKind {
    Host,
    Guest,
    Vehicle,
    Robot,
    Storage,
    Gas,
    Marker,
    PingHost,
    PingGuest,
    Base,
}

impl IconKind {
    const ALL: [Self; 10] = [
        Self::Host,
        Self::Guest,
        Self::Vehicle,
        Self::Robot,
        Self::Storage,
        Self::Gas,
        Self::Marker,
        Self::PingHost,
        Self::PingGuest,
        Self::Base,
    ];

    fn player(id: PlayerId) -> Self {
        if id == PlayerId::HOST {
            Self::Host
        } else {
            Self::Guest
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Host => Color::srgb_u8(0x1F, 0x4F, 0xFF),
            Self::Guest => Color::srgb_u8(0xE6, 0x14, 0x8C),
            Self::Vehicle => Color::srgb_u8(0x16, 0x19, 0x26),
            Self::Robot => Color::srgb_u8(0x7B, 0x2F, 0xD0),
            Self::Storage => Color::srgb_u8(0x7D, 0xF0, 0x3A),
            Self::Gas => Color::srgb_u8(0xD8, 0x20, 0x20),
            Self::Marker => Color::srgb_u8(0x00, 0xD0, 0xFF),
            Self::PingHost => Color::srgb(1., 0.73, 0.28),
            Self::PingGuest => Color::srgb(0.7, 0.95, 1.),
            Self::Base => Color::srgb(1.0, 0.64, 0.28),
        }
    }

    /// Größe bei Kamerahöhe 1; Marken bleiben am Bildschirm gleich groß.
    fn size(self) -> f32 {
        match self {
            Self::Host | Self::Guest => 0.045,
            Self::Vehicle => 0.026,
            Self::Robot | Self::Storage | Self::Gas => 0.022,
            Self::Marker => 0.014,
            Self::PingHost | Self::PingGuest => 0.04,
            Self::Base => 0.065,
        }
    }

    /// Einheitsgroße Form, -Z ist vorn und +Y zeigt vom Planeten weg.
    fn mesh(self) -> Mesh {
        match self {
            // Pfeilspitze in Blickrichtung
            Self::Host | Self::Guest => Mesh::from(Cone::new(0.38, 1.0))
                .rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            Self::Vehicle => Cuboid::new(0.7, 0.5, 1.1).into(),
            Self::Robot => Cuboid::new(0.8, 0.8, 0.8).into(),
            Self::Storage => Cylinder::new(0.5, 0.8).into(),
            Self::Gas => Torus::new(0.25, 0.55).into(),
            Self::Marker => Sphere::new(0.5).into(),
            Self::PingHost => Mesh::from(Cuboid::new(0.65, 0.65, 0.65))
                .rotated_by(Quat::from_rotation_y(std::f32::consts::FRAC_PI_4)),
            Self::PingGuest => Torus::new(0.25, 0.55).into(),
            Self::Base => Mesh::from(Cylinder::new(0.5, 0.45)),
        }
    }
}

struct Icon {
    kind: IconKind,
    body: DVec3,
    dir: Vec3,
    heading: Vec3,
}

/// Form und Material je [`IconKind`], in der Reihenfolge von `ALL`.
#[derive(Resource)]
struct IconAssets {
    icons: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>,
    globe: Handle<StandardMaterial>,
    strategy_globe: Handle<StandardMaterial>,
}

fn unlit(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        unlit: true,
        ..default()
    }
}

fn create_icon_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(IconAssets {
        icons: IconKind::ALL
            .iter()
            .map(|kind| (meshes.add(kind.mesh()), materials.add(unlit(kind.color()))))
            .collect(),
        // Die Feldfarben stecken in den Vertices.
        globe: materials.add(unlit(Color::WHITE)),
        strategy_globe: materials.add(StandardMaterial {
            base_color: Color::srgba(1., 1., 1., 0.),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

fn reset(
    mut commands: Commands,
    mut map: ResMut<PlanetMap>,
    mut view: ResMut<MapView>,
    old: Query<Entity, With<MapEntity>>,
) {
    *map = PlanetMap::default();
    *view = MapView::default();
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

fn leave(mut mode: ResMut<InputMode>) {
    if *mode == InputMode::Map {
        *mode = InputMode::Play;
    }
}

fn toggle(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mode: ResMut<InputMode>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    results: Query<(), With<crate::victory::VictoryPanel>>,
    frame: Option<Res<ControllerFrame>>,
    strategy: Option<Res<StrategyCameraRuntime>>,
) {
    if strategy
        .as_ref()
        .is_some_and(|s| s.claims_map() || s.handled_open())
        || !results.is_empty()
    {
        return;
    }
    let open = frame
        .as_ref()
        .is_some_and(|f| f.play_context() && f.pressed(ControlAction::OpenMap));
    let back = frame
        .as_ref()
        .is_some_and(|f| f.context == ControllerContext::Map && f.pressed(ControlAction::Back));
    let next = match *mode {
        InputMode::Play if keys.just_pressed(KeyCode::KeyM) || open => InputMode::Map,
        InputMode::Map
            if keys.just_pressed(KeyCode::KeyM) || keys.just_pressed(KeyCode::Escape) || back =>
        {
            InputMode::Play
        }
        _ => return,
    };
    if next == InputMode::Play {
        mouse.reset(MouseButton::Left);
        keys.clear_just_pressed(KeyCode::Escape);
    }
    *mode = next;
}

/// Baut die Karte beim Öffnen auf und räumt sie beim Schließen weg.
fn sync_open(
    mut commands: Commands,
    mode: Res<InputMode>,
    prefs: Option<Res<Preferences>>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    assets: Res<IconAssets>,
    main_camera: Query<(Entity, &Camera), With<MainCamera>>,
    strategy: Option<Res<StrategyCameraRuntime>>,
    ice: Res<IceWorld>,
    existing: Query<Entity, With<MapEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut view: ResMut<MapView>,
) {
    let claimed = strategy.as_ref().is_some_and(|s| s.claims_map());
    let strategy_output = strategy.as_ref().and_then(|s| s.output());
    // During neutral recovery there is no orbital view, and no replacement
    // camera should flash into existence for a frame.
    let open = *mode == InputMode::Map && (!claimed || strategy_output.is_some());
    let strategy_open = open && strategy_output.is_some();
    if !open || view.strategy != strategy_open {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        view.strategy = strategy_open;
        view.strategy_orbit = false;
        view.strategy_alpha = 0.;
        view.press = None;
        if !open {
            return;
        }
    } else if !existing.is_empty() {
        return;
    }

    if let Some(player) = players.get(local.0) {
        view.look_at(player.pose.pos.normalize_or(DVec3::Z).as_vec3());
    }
    view.press = None;
    // Der erste Vergleich soll sofort laufen.
    let period = view.refresh.duration();
    view.refresh.set_elapsed(period);

    if view.globe.is_none() {
        let (mesh, starts) = globe_mesh(&grid);
        view.globe = Some(Globe {
            mesh: meshes.add(mesh),
            starts,
            shades: vec![0; grid.len()],
            selected: None,
            material_map: false,
            material_samples: Vec::new(),
            material_revision: None,
        });
    }
    let globe = view.globe.as_ref().unwrap().mesh.clone();
    if let Some(out) = strategy_output {
        let Some(volume) = ice.volume() else {
            return;
        };
        let surface = DepthSurface::new(&grid, volume);
        // A thematic grid is an explicitly coloured translucent overlay, not
        // collision or replacement terrain. Use a conservative shell above
        // every triangle's chord so it never cuts through the real planet.
        view.strategy_shell = thematic_radius(&grid, surface.radial_bounds().max_m);
        commands.spawn((
            Name::new("Orbital thematic fields"),
            MapEntity,
            OrbitThematic,
            NotShadowCaster,
            NotShadowReceiver,
            DespawnOnExit(GameState::Playing),
            AbsolutePosition(DVec3::ZERO),
            Transform::from_scale(Vec3::splat(view.strategy_shell as f32)),
            Mesh3d(globe),
            MeshMaterial3d(assets.strategy_globe.clone()),
            RenderLayers::layer(0),
            Visibility::Hidden,
        ));
        spawn_panel(
            &mut commands,
            out.binding.camera,
            local.0,
            locale::active(prefs.as_deref()),
        );
        return;
    }
    let layer = RenderLayers::layer(MAP_LAYER);
    let order = main_camera.iter().map(|(_, c)| c.order).max().unwrap_or(0) + CAMERA_ORDER;
    let camera = commands
        .spawn((
            Name::new("Kartenkamera"),
            MapEntity,
            MapCamera,
            DespawnOnExit(GameState::Playing),
            Camera3d::default(),
            Camera {
                order,
                clear_color: ClearColorConfig::Custom(palette::SPACE),
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: FOV,
                near: 0.01,
                far: 20.0,
                ..default()
            }),
            // Farben unverfälscht, kein Sternenhimmel hinter den Marken.
            Tonemapping::None,
            Skybox::default(),
            layer.clone(),
            view.camera_transform(),
        ))
        .id();
    commands.spawn((
        Name::new("Kartenglobus"),
        MapEntity,
        DespawnOnExit(GameState::Playing),
        Mesh3d(globe),
        MeshMaterial3d(assets.globe.clone()),
        layer,
    ));
    spawn_panel(
        &mut commands,
        camera,
        local.0,
        locale::active(prefs.as_deref()),
    );
}

/// Je Feld: Mitte, Innenecken, Außenecken, Innenecken noch einmal für den Rand.
/// Kein Vertex wird zwischen Feldern oder mit dem Rand geteilt, das hält die
/// Farben flach.
fn globe_mesh(grid: &PlanetGrid) -> (Mesh, Vec<usize>) {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices = Vec::new();
    let mut starts = Vec::with_capacity(grid.len());
    for hex in grid.ids() {
        let start = positions.len();
        starts.push(start);
        let center = grid.center(hex);
        let corners = grid.corners(hex);
        let sides = corners.len();
        let inner: Vec<[f32; 3]> = corners
            .iter()
            .map(|c| c.lerp(center, BORDER).normalize().as_vec3().to_array())
            .collect();
        positions.push(center.as_vec3().to_array());
        positions.extend(&inner);
        positions.extend(corners.iter().map(|c| c.as_vec3().to_array()));
        positions.extend(&inner);
        for i in 0..sides {
            let next = (i + 1) % sides;
            let fill = start + 1;
            let outer = fill + sides;
            let ring = outer + sides;
            indices.extend(
                [
                    start,
                    fill + i,
                    fill + next,
                    outer + i,
                    outer + next,
                    ring + next,
                    outer + i,
                    ring + next,
                    ring + i,
                ]
                .map(|v| v as u32),
            );
        }
    }
    let mut colors = vec![[0.0; 4]; positions.len()];
    for (hex, &start) in grid.ids().zip(&starts) {
        paint_hex(&mut colors[start..], grid.corners(hex).len(), 0, false);
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    (mesh, starts)
}

/// 0 unberührt, 1 bis 254 teilweise, 255 fertig. Jede freie Fläche ergibt mindestens 1.
fn shade(ice: &IceWorld, hex: HexId) -> u8 {
    if ice.is_complete(hex) {
        255
    } else if ice.progress(hex) > 0.0 {
        1 + (ice.progress(hex).clamp(0.0, 1.0) * 253.0) as u8
    } else {
        0
    }
}

fn paint_hex(colors: &mut [[f32; 4]], sides: usize, shade: u8, selected: bool) {
    let fill = match shade {
        0 => UNTOUCHED,
        255 => DONE,
        step => PARTIAL_LOW.mix(&PARTIAL_HIGH, (step - 1) as f32 / 253.0),
    };
    let border = if selected {
        SELECTED
    } else {
        fill.mix(&Color::BLACK, 0.45)
    };
    let (inside, ring) = colors[..1 + 3 * sides].split_at_mut(1 + sides);
    inside.fill(fill.to_linear().to_f32_array());
    ring.fill(border.to_linear().to_f32_array());
}

/// Einmal kurz nach dem Öffnen und dann einige Male pro Sekunde: nur
/// tatsächlich veränderte Felder neu färben.
fn paint_globe(
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    map: Res<PlanetMap>,
    mut view: ResMut<MapView>,
    mut meshes: ResMut<Assets<Mesh>>,
    keys: Res<ButtonInput<KeyCode>>,
    inventory: Option<Res<crate::shop::Inventory>>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    frame: Option<Res<ControllerFrame>>,
) {
    let due = view.refresh.tick(time.delta()).just_finished();
    let Some(globe) = &mut view.globe else {
        return;
    };
    let mut changed: Vec<HexId> = Vec::new();
    use crate::ui::ice_scanner as scan;
    let lvl = inventory.as_ref().map_or(1, |i| scan::level(i));
    let volume = ice.volume().filter(|_| lvl >= 5);
    let allowed = volume.is_some();
    let mut refresh_material = false;
    if allowed
        && (keys.just_pressed(KeyCode::KeyV)
            || frame.as_ref().is_some_and(|f| {
                f.context == ControllerContext::Map && f.pressed(ControlAction::MapMode)
            }))
    {
        globe.material_map = !globe.material_map;
        refresh_material = globe.material_map;
        if !globe.material_map {
            globe.material_samples.clear();
            globe.material_revision = None;
        }
        changed.extend(grid.ids());
    }
    if !allowed {
        if globe.material_map {
            changed.extend(grid.ids());
        }
        globe.material_map = false;
        globe.material_samples.clear();
        globe.material_revision = None;
    }
    if let Some(volume) = volume.filter(|_| globe.material_map) {
        let revision = (
            epoch.as_ref().map_or(0, |e| e.0),
            volume.profile.seed.0,
            volume.accounting.last_seq(),
        );
        let hard_change = globe
            .material_revision
            .is_none_or(|old| old.0 != revision.0 || old.1 != revision.1 || old.2 > revision.2);
        // Immediately on a new snapshot/profile, otherwise at map's bounded
        // refresh cadence only when authoritative volume actually changed.
        if refresh_material || hard_change || (due && globe.material_revision != Some(revision)) {
            globe.material_samples = scan::global_map(volume, &grid, lvl).unwrap_or_default();
            globe.material_revision = Some(revision);
            changed.extend(grid.ids());
        }
    }
    if globe.selected != map.selected {
        changed.extend(globe.selected);
        changed.extend(map.selected);
        globe.selected = map.selected;
    }
    if due {
        for hex in grid.ids() {
            let new = shade(&ice, hex);
            let old = &mut globe.shades[hex.0 as usize];
            if *old != new {
                *old = new;
                changed.push(hex);
            }
        }
    }
    if changed.is_empty() {
        return;
    }
    changed.sort_unstable();
    changed.dedup();
    let Some(mut mesh) = meshes.get_mut(&globe.mesh) else {
        return;
    };
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        return;
    };
    for hex in changed {
        let index = hex.0 as usize;
        // `selected` ist öffentlich und könnte aus einer alten Runde stammen.
        let Some(&start) = globe.starts.get(index) else {
            continue;
        };
        if globe.material_map && globe.material_samples.len() == scan::MAP_WIDTH * scan::MAP_HEIGHT
        {
            let d = grid.center(hex);
            let sample = scan::global_index(d)
                .and_then(|i| globe.material_samples.get(i))
                .and_then(|m| m.as_ref());
            let fill = match (volume, sample) {
                (Some(v), Some(mm)) => {
                    scan::rarest_present(v, mm).map_or(DONE, |mat| MATERIAL_MAP_COLORS[mat.index()])
                }
                _ => MATERIAL_MAP_UNAVAILABLE, // unavailable sample, not a fully thawed cell.
            };
            let sides = grid.corners(hex).len();
            let border = if globe.selected == Some(hex) {
                SELECTED
            } else {
                fill.mix(&Color::BLACK, 0.45)
            };
            let (inside, ring) = colors[start..start + 1 + 3 * sides].split_at_mut(1 + sides);
            inside.fill(fill.to_linear().to_f32_array());
            ring.fill(border.to_linear().to_f32_array());
        } else {
            paint_hex(
                &mut colors[start..],
                grid.corners(hex).len(),
                globe.shades[index],
                globe.selected == Some(hex),
            );
        }
    }
}

fn legacy_steer(runtime: Option<Res<StrategyCameraRuntime>>) -> bool {
    runtime.as_ref().is_none_or(|r| !r.claims_map())
}
fn thematic_radius(grid: &PlanetGrid, bound: f64) -> f64 {
    let half_chord = grid
        .ids()
        .flat_map(|h| grid.corners(h).iter().map(move |d| d.dot(grid.center(h))))
        .fold(1., f64::min)
        .clamp(0.5, 1.);
    bound / half_chord + (grid.radius() * 0.002).max(0.1)
}
/// Existing thematic colours, legend and sample revision remain unchanged.
/// Fade the field layer into the actual camera's far orbital view only; during
/// zoom/flight and near terrain the real scene remains entirely unobstructed.
fn sync_strategy_view(
    time: Res<Time>,
    runtime: Option<Res<StrategyCameraRuntime>>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    mut view: ResMut<MapView>,
    assets: Res<IconAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mesh: Query<(&mut Transform, &mut Visibility), With<OrbitThematic>>,
) {
    if !view.strategy {
        return;
    }
    let output = runtime.as_ref().and_then(|s| s.output());
    let mut target = 0.;
    if let Some(out) = output {
        let q = out.pose.rotation;
        view.rotation = Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32).normalize();
        view.altitude = ((out.pose.eye.length() - grid.radius()) / grid.radius()).max(0.02) as f32;
        view.strategy_orbit = out.stage == Stage::Orbit;
        let clearance = (out.pose.eye.length() - view.strategy_shell) / grid.radius();
        if view.strategy_orbit && clearance > 0.35 {
            let fade = ((clearance - 0.35) / 0.3).clamp(0., 1.) as f32;
            target = fade
                * if view.globe.as_ref().is_some_and(|g| g.material_map) {
                    0.52
                } else {
                    0.20
                };
        }
        if clearance <= 0.12 {
            view.strategy_alpha = 0.;
        }
    } else {
        view.strategy_orbit = false;
        view.strategy_alpha = 0.;
    }
    view.strategy_alpha +=
        (target - view.strategy_alpha) * (1. - (-10. * time.delta_secs().min(0.1)).exp());
    if view.strategy_alpha < 0.005 {
        view.strategy_alpha = 0.;
    }
    let color = Color::srgba(1., 1., 1., view.strategy_alpha);
    if materials
        .get(&assets.strategy_globe)
        .is_some_and(|m| m.base_color != color)
        && let Some(mut mat) = materials.get_mut(&assets.strategy_globe)
    {
        mat.base_color = color;
    }
    for (mut transform, mut visibility) in &mut mesh {
        transform.translation = render_translation(DVec3::ZERO, origin.0);
        visibility.set_if_neq(if view.strategy_alpha > 0. {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

/// Ziehen dreht, das Rad zoomt, ein Klick wählt, `focus` dreht von selbst.
fn steer(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    grid: Res<PlanetGrid>,
    camera: Single<(&Camera, &GlobalTransform, &mut Transform), With<MapCamera>>,
    panels: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &BackgroundColor,
        &InheritedVisibility,
    )>,
    mut map: ResMut<PlanetMap>,
    mut view: ResMut<MapView>,
    frame: Option<Res<ControllerFrame>>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
) {
    let (camera, global, mut transform) = camera.into_inner();
    // Sichtbar hinterlegte Flächen (eigenes Panel, E18, Knöpfe) fangen die Maus ab.
    let over_ui = window.physical_cursor_position().is_some_and(|cursor| {
        panels.iter().any(|(node, place, color, visible)| {
            visible.get() && color.0.alpha() > 0.1 && node.contains_point(*place, cursor)
        })
    });

    if !over_ui && scroll.delta.y != 0.0 {
        let ticks = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_TICK,
        };
        view.altitude = (view.altitude * ZOOM_STEP.powf(ticks)).clamp(MIN_ALTITUDE, MAX_ALTITUDE);
    }

    if let Some(cursor) = window.cursor_position() {
        if mouse.just_pressed(MouseButton::Left) && !over_ui {
            view.press = Some(Press {
                start: cursor,
                last: cursor,
                dragged: false,
            });
        }
        // Winkel je Pixel so, dass der Boden in der Bildmitte am Zeiger klebt.
        let per_pixel = 2.0 * (FOV / 2.0).tan() * view.altitude / window.height().max(1.0);
        let mut turn = None;
        if let Some(press) = &mut view.press {
            press.dragged |= press.start.distance(cursor) > DRAG_PIXELS;
            if press.dragged && cursor != press.last {
                turn = Some((cursor - press.last) * per_pixel);
                press.last = cursor;
            }
        }
        if let Some(turn) = turn {
            view.rotation =
                (view.rotation * Quat::from_rotation_y(-turn.x) * Quat::from_rotation_x(-turn.y))
                    .normalize();
            if map.focus.is_some() {
                map.focus = None;
            }
        }
    }
    if !mouse.pressed(MouseButton::Left)
        && let Some(press) = view.press.take()
        && !press.dragged
        && let Ok(ray) = camera.viewport_to_world(global, press.start)
        && let Some(dir) = sphere_hit(ray.origin.as_dvec3(), ray.direction.as_dvec3())
    {
        map.selected = Some(grid.hex_at(dir));
    }

    // The card's centre ray is the same perspective centre as the visible
    // reticle. Controller selection never depends on stale mouse coordinates.
    if let Some(frame) = frame
        .as_ref()
        .filter(|f| f.context == ControllerContext::Map && f.armed)
    {
        if frame.pressed(ControlAction::MapHome)
            && let Some(base) = base.as_ref().filter(|b| b.enabled)
        {
            map.focus_hex(grid.hex_at(base.anchor));
        } else {
            if frame.map_zoom != 0. {
                view.altitude = (view.altitude
                    * ZOOM_STEP.powf(frame.map_zoom * 8. * time.delta_secs().min(0.05)))
                .clamp(MIN_ALTITUDE, MAX_ALTITUDE);
            }
            if frame.map_pan != Vec2::ZERO {
                let t =
                    frame.map_pan * (1.65 * time.delta_secs().min(0.05) * view.altitude.max(0.25));
                view.rotation =
                    (view.rotation * Quat::from_rotation_y(t.x) * Quat::from_rotation_x(-t.y))
                        .normalize();
                map.focus = None;
                view.press = None;
            }
            if frame.pressed(ControlAction::MapSelect) {
                let t = view.camera_transform();
                if let Some(direction) =
                    sphere_hit(t.translation.as_dvec3(), t.forward().as_dvec3())
                {
                    map.selected = Some(grid.hex_at(direction));
                    map.focus = None;
                }
            }
        }
    }

    if let Some(hex) = map.focus {
        let done = (hex.0 as usize) >= grid.len() || {
            let share = 1.0 - (-FOCUS_RATE * time.delta_secs()).exp();
            view.turn_towards(grid.center(hex).as_vec3(), share) < FOCUS_DONE
        };
        if done {
            map.focus = None;
        }
    }

    transform.set_if_neq(view.camera_transform());
}

/// Vorderer Schnittpunkt eines Strahls mit der Einheitskugel im Ursprung.
fn sphere_hit(origin: DVec3, direction: DVec3) -> Option<DVec3> {
    let b = origin.dot(direction);
    let root = b * b - (origin.length_squared() - 1.0);
    let distance = -b - root.max(0.0).sqrt();
    (root >= 0.0 && distance > 0.0).then(|| origin + direction * distance)
}

fn place_icons(
    mut commands: Commands,
    view: Res<MapView>,
    map: Res<PlanetMap>,
    assets: Res<IconAssets>,
    players: Res<Players>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    origin: Res<WorldOrigin>,
    fleet: Res<Fleet>,
    robots: Res<Robots>,
    buildings: Res<Buildings>,
    gas: Res<GasNetwork>,
    pings: Option<Res<Pings>>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    mut existing: Query<(
        Entity,
        &mut IconKind,
        &mut Transform,
        &mut Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&mut AbsolutePosition>,
        &mut Visibility,
    )>,
) {
    let icon = |kind, pos: DVec3, heading: DVec3| Icon {
        kind,
        body: pos,
        dir: pos.normalize_or(DVec3::Z).as_vec3(),
        heading: heading.as_vec3(),
    };
    let mut icons: Vec<Icon> = players
        .0
        .iter()
        .filter(|p| p.connected)
        .map(|p| icon(IconKind::player(p.id), p.pose.pos, p.pose.look))
        .collect();
    // Nebeneinander stehende Spieler blieben sonst ein einziges Symbol.
    if let [a, b] = icons.as_mut_slice() {
        let room = IconKind::Host.size() * view.altitude;
        let missing = room - a.dir.distance(b.dir);
        if missing > 0.0 {
            let mut side = view.rotation * Vec3::X;
            if (b.dir - a.dir).dot(side) < 0.0 {
                side = -side;
            }
            a.dir = (a.dir - side * missing / 2.0).normalize();
            b.dir = (b.dir + side * missing / 2.0).normalize();
        }
    }
    icons.extend(
        fleet
            .all
            .values()
            .map(|v| icon(IconKind::Vehicle, v.pos, v.forward)),
    );
    icons.extend(
        robots
            .all
            .values()
            .map(|r| icon(IconKind::Robot, r.pos, r.forward)),
    );
    icons.extend(
        buildings
            .all
            .values()
            .filter(|b| b.kind == BuildKind::Speicher)
            .map(|b| icon(IconKind::Storage, b.pos, b.heading)),
    );
    icons.extend(
        gas.fields
            .iter()
            .filter(|f| f.revealed)
            .map(|f| icon(IconKind::Gas, f.pos, DVec3::ZERO)),
    );
    icons.extend(
        map.markers
            .iter()
            .map(|&pos| icon(IconKind::Marker, pos, DVec3::ZERO)),
    );

    if let Some(pings) = pings {
        icons.extend(pings.0.iter().map(|(id, p)| {
            icon(
                if *id == PlayerId::HOST {
                    IconKind::PingHost
                } else {
                    IconKind::PingGuest
                },
                p.direction,
                DVec3::ZERO,
            )
        }));
    }
    if let Some(base) = base.filter(|b| b.enabled) {
        icons.push(icon(IconKind::Base, base.origin(), base.forward));
    }
    let surface = ice.volume().map(|volume| DepthSurface::new(&grid, volume));
    let transform = |icon: &Icon| {
        let size = icon.kind.size() * view.altitude;
        let lift = match icon.kind {
            IconKind::Host | IconKind::Guest => 1.,
            _ => 0.4,
        };
        let forward = icon
            .heading
            .reject_from_normalized(icon.dir)
            .try_normalize()
            .unwrap_or_else(|| icon.dir.any_orthonormal_vector());
        let mut visible = Visibility::Visible;
        let (position, scale, absolute) = if view.strategy {
            let direction = icon.dir.as_dvec3().normalize();
            let surface_radius = surface.as_ref().and_then(|s| s.outer_radius_m(direction));
            if !view.strategy_orbit || surface_radius.is_none() {
                visible = Visibility::Hidden;
            }
            let anchor = surface_radius.unwrap_or(0.).max(icon.body.length());
            let anchor = if view.strategy_alpha > 0.005 {
                anchor.max(view.strategy_shell)
            } else {
                anchor
            };
            let size = f64::from(size) * grid.radius();
            let absolute = direction * (anchor + size * f64::from(lift));
            (
                render_translation(absolute, origin.0),
                size as f32,
                Some(absolute),
            )
        } else {
            (icon.dir * (1. + size * lift), size, None)
        };
        (
            Transform::from_translation(position)
                .looking_to(forward, icon.dir)
                .with_scale(Vec3::splat(scale)),
            absolute,
            visible,
        )
    };
    let mut wanted = icons.iter();
    for (entity, mut kind, mut place, mut mesh, mut material, absolute, mut visibility) in
        &mut existing
    {
        let Some(icon) = wanted.next() else {
            commands.entity(entity).despawn();
            continue;
        };
        if *kind != icon.kind {
            *kind = icon.kind;
            let (new_mesh, new_material) = &assets.icons[icon.kind as usize];
            mesh.0 = new_mesh.clone();
            material.0 = new_material.clone();
        }
        let (t, p, v) = transform(icon);
        place.set_if_neq(t);
        visibility.set_if_neq(v);
        if let (Some(mut a), Some(p)) = (absolute, p) {
            a.0 = p;
        }
    }
    for icon in wanted {
        let (mesh, material) = &assets.icons[icon.kind as usize];
        let (t, p, v) = transform(icon);
        let mut e = commands.spawn((
            MapEntity,
            DespawnOnExit(GameState::Playing),
            icon.kind,
            t,
            NotShadowCaster,
            NotShadowReceiver,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            RenderLayers::layer(if view.strategy { 0 } else { MAP_LAYER }),
            v,
        ));
        if let Some(p) = p {
            e.insert(AbsolutePosition(p));
        }
    }
}

fn label(text: impl Into<String>, size: f32) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::WHITE),
    )
}

/// Panel am linken Rand, rechts ist Platz für E18.
fn spawn_panel(commands: &mut Commands, camera: Entity, local: PlayerId, lang: LocalLanguage) {
    let you = |id| {
        if id == local {
            lang.text(" (du)", " (you)")
        } else {
            ""
        }
    };
    use crate::balancing::strata::MaterialId;
    use MapLegendMode::{Common, Material, Progress};
    let mut legend = vec![
        (
            UNTOUCHED,
            lang.text("Vereist", "Frozen").to_string(),
            None,
            Progress,
        ),
        (
            PARTIAL_LOW,
            lang.text("Kaum begonnen", "Just begun").into(),
            None,
            Progress,
        ),
        (
            PARTIAL_HIGH,
            lang.text("Fast frei", "Almost clear").into(),
            None,
            Progress,
        ),
        (DONE, lang.text("Fertig", "Complete").into(), None, Progress),
    ];
    // Real swatches rather than a long textual approximation of their colors.
    // Hidden until the real level-five overlay is active.
    legend.extend(MaterialId::ALL.into_iter().map(|m| {
        (
            MATERIAL_MAP_COLORS[m.index()],
            locale::material(lang, m).to_string(),
            None,
            Material,
        )
    }));
    legend.extend([
        (
            DONE,
            lang.text("Freier Boden", "Clear ground").into(),
            None,
            Material,
        ),
        (
            MATERIAL_MAP_UNAVAILABLE,
            lang.text("Keine Probe", "No sample").into(),
            None,
            Material,
        ),
        (
            SELECTED,
            lang.text("Auswahl", "Selection").into(),
            None,
            Common,
        ),
        (
            IconKind::Host.color(),
            localized!(lang, "Spieler 1{}", "Player 1{}", you(PlayerId::HOST)),
            None,
            Common,
        ),
        (
            IconKind::Guest.color(),
            localized!(lang, "Spieler 2{}", "Player 2{}", you(PlayerId::GUEST)),
            None,
            Common,
        ),
        (
            IconKind::Vehicle.color(),
            lang.text("Fahrzeug", "Vehicle").into(),
            None,
            Common,
        ),
        (
            IconKind::Robot.color(),
            lang.text("Roboter", "Robot").into(),
            None,
            Common,
        ),
        (
            IconKind::Storage.color(),
            lang.text("Speicher", "Battery bank").into(),
            None,
            Common,
        ),
        (
            IconKind::Gas.color(),
            lang.text("Gasfeld", "Gas field").into(),
            Some(StatusIcon::Gas),
            Common,
        ),
        (
            IconKind::Marker.color(),
            lang.text("Rest/Markierte Stelle", "Remainder / marked spot")
                .into(),
            None,
            Common,
        ),
        (
            IconKind::PingHost.color(),
            lang.text("[H] Host-Ping (Raute)", "[H] Host ping (diamond)")
                .into(),
            None,
            Common,
        ),
        (
            IconKind::PingGuest.color(),
            lang.text("[G] Gast-Ping (Ring)", "[G] Guest ping (ring)")
                .into(),
            None,
            Common,
        ),
        (
            IconKind::Base.color(),
            lang.text("Homebase (Scheibe)", "Home base (disc)").into(),
            Some(StatusIcon::Homebase),
            Common,
        ),
    ]);
    commands
        .spawn((
            Name::new("Kartenpanel"),
            MapEntity,
            MapResponsive::Panel,
            ScrollArea,
            DespawnOnExit(GameState::Playing),
            UiTargetCamera(camera),
            // Liegt über dem HUD, das dieselbe Ecke nutzt.
            GlobalZIndex(20),
            BackgroundColor(PANEL),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                bottom: px(0),
                width: px(310),
                padding: UiRect::all(px(18)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                overflow: Overflow::scroll_y(),
                ..default()
            },
        ))
        .with_children(|panel| {
            status_icons::label_row(panel, StatusIcon::Map, 24., label(lang.text("Planetenkarte","Planet map"),24.));
            panel.spawn((WidgetButton,TabIndex(0),Node{padding:UiRect::all(px(5.)),..default()},BackgroundColor(crate::menu::widgets::BUTTON)))
                .with_child((label(lang.text("Schließen · M / Esc","Close · M / Esc"),15.), MapCompactText { normal: 15., compact: 14. }, MapControlText::Close))
                .observe(|_:On<Activate>,mut mode:ResMut<InputMode>,mut mouse:ResMut<ButtonInput<MouseButton>>,runtime:Option<ResMut<StrategyCameraRuntime>>|{
                    if let Some(mut r)=runtime.filter(|r|r.claims_map()){r.request_close();}else{mouse.reset(MouseButton::Left);*mode=InputMode::Play;}
                });
            panel.spawn((WidgetButton, TabIndex(0), Node { padding: UiRect::all(px(5.)), align_items: AlignItems::Center, column_gap: px(7.), ..default() }, BackgroundColor(crate::menu::widgets::BUTTON)))
                .with_children(|row| {
                    if status_icons::enabled() { row.spawn(StatusIcon::Homebase.bundle(StatusVariant::Color, 18.)); }
                    row.spawn((label(lang.text("Homebase anzeigen","Show home base"),15.), MapCompactText { normal: 15., compact: 14. }, MapControlText::Home));
                })
                .observe(|_:On<Activate>,base:Res<crate::game::home_base::HomeBase>,grid:Res<PlanetGrid>,mut map:ResMut<PlanetMap>|{
                    if base.enabled {map.focus_hex(grid.hex_at(base.anchor));}
                });
            panel.spawn((label("", 16.0), MapText, MapCompactText { normal: 16., compact: 14. }));
            panel.spawn((
                label(lang.text("Legende","Legend"), 18.0),
                MapCompactText { normal: 18., compact: 15. },
                MapResponsive::Spacer,
                Node {
                    margin: UiRect::top(px(14)),
                    ..default()
                },
            ));
            panel.spawn((
                MapResponsive::Legend,
                Node {
                    display: Display::Grid, width: Val::Percent(100.), flex_shrink: 0.,
                    grid_template_columns: vec![GridTrack::flex(1.)], row_gap: px(6.), column_gap: px(6.),
                    ..default()
                },
            )).with_children(|rows| {
            for (color, text, pictogram, mode) in legend {
                rows
                    .spawn((MapResponsive::LegendRow, mode, Node {
                        display: if mode.visible(false) { Display::Flex } else { Display::None },
                        width: Val::Percent(100.), min_width: px(0.), align_items: AlignItems::Center,
                        column_gap: px(10),
                        ..default()
                    }))
                    .with_children(|row| {
                        row.spawn((
                            Node {
                                width: px(16),
                                height: px(16), flex_shrink: 0.,
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                            BackgroundColor(color),
                            BorderColor::all(Color::WHITE),
                        ));
                        // The swatch still identifies the actual 3D gas/base marker.
                        // The adjacent SVG supplements it; never replaces its color or shape.
                        if status_icons::enabled() {
                            if let Some(icon) = pictogram { row.spawn(icon.bundle(StatusVariant::Color, 16.)); }
                        }
                        row.spawn((label(text, 15.0), MapCompactText { normal: 15., compact: 12. }, Node { min_width: px(0.), flex_grow: 1., flex_basis: px(0.), flex_shrink: 1., ..default() }));
                    });
            }
            });
            panel.spawn((
                label(
                    lang.text("Ziehen: drehen\nMausrad: Zoom\nKlick: Feld anzeigen · P: Ping\nM oder Esc: Karte verlassen","Drag: rotate\nMouse wheel: zoom\nClick: inspect field · P: Ping\nM or Esc: close map"),
                    14.0,
                ),
                MapCompactText { normal: 14., compact: 12. },
                MapControlText::Controls,
                MapResponsive::Spacer,
                Node {
                    margin: UiRect::top(px(14)),
                    ..default()
                },
            ));
        });
    commands
        .spawn((
            MapEntity,
            MapPadReticle,
            Name::new("Controller map centre"),
            DespawnOnExit(GameState::Playing),
            UiTargetCamera(camera),
            Pickable::IGNORE,
            Visibility::Hidden,
            GlobalZIndex(22),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            Pickable::IGNORE,
            Node {
                width: px(16.),
                height: px(16.),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BorderColor::all(Color::WHITE),
            Outline::new(px(1.), px(1.), Color::BLACK),
        ));
}

/// Reflow the actual native map legend rather than clipping its lower entries
/// on a high-DPI 720p viewport. Two compact columns and readable physical type;
/// tall views retain the single-column legend. Scrolling over the panel stays
/// distinct from zooming the globe via steer()'s over_ui test.
fn adapt_map_layout(
    window: Single<&Window, With<PrimaryWindow>>,
    prefs: Res<crate::preferences::Preferences>,
    view: Res<MapView>,
    ice: Res<IceWorld>,
    inventory: Option<Res<crate::shop::Inventory>>,
    mut nodes: Query<(&MapResponsive, &mut Node, Option<&MapLegendMode>)>,
    mut fonts: Query<(&MapCompactText, &mut TextFont)>,
) {
    let material = ice.volume().is_some()
        && inventory
            .as_ref()
            .is_some_and(|i| crate::ui::ice_scanner::level(i) >= 5)
        && view.globe.as_ref().is_some_and(|g| g.material_map);
    let compact = map_compact(window.height() / prefs.ui_scale, material);
    for (kind, mut node, legend) in &mut nodes {
        match kind {
            MapResponsive::Panel => {
                let padding = UiRect::all(px(if compact { 10. } else { 18. }));
                let gap = px(if compact { 3. } else { 6. });
                if node.padding != padding {
                    node.padding = padding;
                }
                if node.row_gap != gap {
                    node.row_gap = gap;
                }
            }
            MapResponsive::Legend => {
                let tracks = vec![GridTrack::flex(1.); if compact || material { 2 } else { 1 }];
                let gap = px(if compact { 3. } else { 6. });
                if node.grid_template_columns != tracks {
                    node.grid_template_columns = tracks;
                }
                if node.row_gap != gap {
                    node.row_gap = gap;
                }
            }
            MapResponsive::Spacer => {
                let margin = UiRect::top(px(if compact { 5. } else { 14. }));
                if node.margin != margin {
                    node.margin = margin;
                }
            }
            MapResponsive::LegendRow => {
                let gap = px(if compact { 4. } else { 10. });
                if node.column_gap != gap {
                    node.column_gap = gap;
                }
                let show = legend.is_none_or(|m| m.visible(material));
                let display = if show { Display::Flex } else { Display::None };
                if node.display != display {
                    node.display = display;
                }
            }
        }
    }
    for (size, mut font) in &mut fonts {
        let want = if compact { size.compact } else { size.normal };
        if !matches!(font.font_size, FontSize::Px(value) if value == want) {
            font.font_size = FontSize::Px(want);
        }
    }
}

/// Schneidet auf zwei Nachkommastellen ab, damit Offenes nie fertig aussieht.
fn cut(value: f64) -> String {
    // The accumulator of an untouched volume world can be IEEE -0.0.
    let n = if value.is_finite() && value > 0.0 {
        (value * 100.0).floor() / 100.0
    } else {
        0.0
    };
    format!("{n:.2}").replace('.', ",")
}

fn percent(progress: f64, complete: bool) -> String {
    if complete {
        "100,00 %".into()
    } else if progress > 0.0 && progress < 0.0001 {
        "unter 0,01 %".into()
    } else {
        format!("{} %", cut((progress * 100.0).clamp(0.0, 99.99)))
    }
}

fn controller_map_hints(
    frame: Option<Res<ControllerFrame>>,
    cfg: Option<Res<GamepadConfig>>,
    prefs: Option<Res<Preferences>>,
    mut texts: Query<(&MapControlText, &mut Text)>,
    mut reticles: Query<&mut Visibility, With<MapPadReticle>>,
    view: Res<MapView>,
) {
    let lang = locale::active(prefs.as_deref());
    let active = frame.as_deref().zip(cfg.as_deref()).filter(|(f, _)| {
        f.context == ControllerContext::Map && matches!(f.glyphs, InputGlyphs::Controller(_))
    });
    for mut visibility in &mut reticles {
        visibility.set_if_neq(
            if active.is_some() && (!view.strategy || view.strategy_orbit) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
        );
    }
    for (kind, mut text) in &mut texts {
        let next = if let Some((f, c)) = active {
            let symbol = |a| f.ui_symbol(c, a, "");
            match kind {
                MapControlText::Close => format!(
                    "{} · {}",
                    lang.text("Schließen", "Close"),
                    symbol(ControlAction::Back)
                ),
                MapControlText::Home => format!(
                    "{} · {}",
                    lang.text("Homebase anzeigen", "Show home base"),
                    symbol(ControlAction::MapHome)
                ),
                MapControlText::Controls => format!(
                    "LS: {}\n{}/{}: Zoom\n{}: {} · {}: Ping\n{}/{}: {}",
                    lang.text("Drehen", "Rotate"),
                    symbol(ControlAction::MapZoomIn),
                    symbol(ControlAction::MapZoomOut),
                    symbol(ControlAction::MapSelect),
                    lang.text("Feld wählen", "select field"),
                    symbol(ControlAction::MapPing),
                    symbol(ControlAction::MapPrevious),
                    symbol(ControlAction::MapNext),
                    lang.text("Restfeld", "remaining field")
                ),
            }
        } else {
            match kind {
                MapControlText::Close=>lang.text("Schließen · M / Esc","Close · M / Esc").into(),
                MapControlText::Home=>lang.text("Homebase anzeigen","Show home base").into(),
                MapControlText::Controls=>lang.text("Ziehen: drehen\nMausrad: Zoom\nKlick: Feld anzeigen · P: Ping\nM oder Esc: Karte verlassen","Drag: rotate\nMouse wheel: zoom\nClick: inspect field · P: Ping\nM or Esc: close map").into(),
            }
        };
        text.set_if_neq(Text::new(next));
    }
}
fn write_panel(
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    map: Res<PlanetMap>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    view: Res<MapView>,
    inventory: Option<Res<crate::shop::Inventory>>,
    prefs: Option<Res<Preferences>>,
    mut texts: Query<&mut Text, With<MapText>>,
    frame: Option<Res<ControllerFrame>>,
    config: Option<Res<GamepadConfig>>,
) {
    let Ok(mut text) = texts.single_mut() else {
        return;
    };
    let lang = locale::active(prefs.as_deref());
    let percent = |v, c| {
        if lang == LocalLanguage::En {
            locale::numeric_de(lang, percent(v, c)).replace("unter ", "under ")
        } else {
            percent(v, c)
        }
    };
    let cut = |v| locale::numeric_de(lang, cut(v));
    let mut lines = localized!(
        lang,
        "{}: {}\nFertige Felder: {} von {}\n\n",
        "{}: {}\nCompleted fields: {} of {}\n\n",
        if ice.volume().is_some() {
            lang.text("Feldfortschritt", "Field progress")
        } else {
            lang.text("Gesamt frei", "Total thawed")
        },
        percent(ice.total_progress(), ice.all_complete()),
        ice.completed_count(),
        grid.len(),
    );
    if ice.volume().is_some()
        && inventory
            .as_ref()
            .is_some_and(|i| crate::ui::ice_scanner::level(i) >= 5)
    {
        if view.globe.as_ref().is_some_and(|g| g.material_map) {
            lines.push_str(lang.text("V: Fortschritt · 288 Stichproben\nSeltenste verbleibende Sorte je Probe. Keine globale Mengenkarte.\n\n","V: Progress · 288 samples\nRarest remaining material in each sample. Not a global quantity map.\n\n"));
        } else {
            lines.push_str(lang.text(
                "V: Vorkommen (Stichproben)\n\n",
                "V: Deposits (samples)\n\n",
            ));
        }
    }
    match map.selected.filter(|hex| (hex.0 as usize) < grid.len()) {
        None => lines.push_str(lang.text("Kein Feld angeklickt", "No field selected")),
        Some(hex) => {
            let complete = ice.is_complete(hex);
            let thawed = ice
                .volume()
                .map_or_else(|| ice.thawed_m2(hex), |v| v.field_removed_m3(hex));
            let state = if complete {
                lang.text("fertig", "complete")
            } else if thawed > 0.0 {
                lang.text("teilweise frei", "partially clear")
            } else {
                lang.text("vereist", "frozen")
            };
            lines.push_str(&localized!(
                lang,
                "Feld {}: {state}\nFortschritt: {}\nAbtrag: {}\nReferenz: {} m²",
                "Field {}: {state}\nProgress: {}\nRemoved: {}\nReference: {} m²",
                hex.0,
                percent(ice.progress(hex), complete),
                if ice.volume().is_some() {
                    locale::numeric_de(lang, crate::ui::hud::volume_amount(thawed))
                } else {
                    format!("{} m²", cut(thawed))
                },
                cut(grid.area_m2(hex)),
            ));
            if inventory
                .as_ref()
                .is_some_and(|i| crate::ui::ice_scanner::level(i) >= 5)
                && let Some(globe) = view.globe.as_ref().filter(|g| g.material_map)
                && let Some(sample) = crate::ui::ice_scanner::global_index(grid.center(hex))
                    .and_then(|i| globe.material_samples.get(i))
            {
                use crate::balancing::strata::MaterialId;
                match sample {
                    Some(mm) => {
                        let present = MaterialId::ALL
                            .into_iter()
                            .filter(|m| mm[m.index()] > 0)
                            .map(|m| format!("{} {}", locale::material(lang, m), mm[m.index()]))
                            .collect::<Vec<_>>();
                        if present.is_empty() {
                            lines.push_str(lang.text("\nProbe: frei", "\nSample: clear"));
                        } else {
                            let rows = present
                                .chunks(2)
                                .map(|items| items.join(" · "))
                                .collect::<Vec<_>>();
                            lines.push_str(&localized!(
                                lang,
                                "\nNächste Probe (mm):\n{}",
                                "\nNearest sample (mm):\n{}",
                                rows.join("\n")
                            ));
                        }
                    }
                    None => {
                        lines.push_str(lang.text("\nKeine gueltige Probe", "\nNo valid sample"))
                    }
                }
            }
            if let Some(player) = players.get(local.0) {
                let dir = player.pose.pos.normalize_or(DVec3::Z);
                if grid.hex_at(dir) == hex {
                    lines.push_str(
                        lang.text("\nEntfernung: du bist hier", "\nDistance: you are here"),
                    );
                } else {
                    let distance = dir.angle_between(grid.center(hex)) * grid.radius();
                    lines.push_str(&localized!(
                        lang,
                        "\nEntfernung: {distance:.0} m",
                        "\nDistance: {distance:.0} m"
                    ));
                }
            }
        }
    }
    if let Some((f, c)) = frame
        .as_deref()
        .zip(config.as_deref())
        .filter(|(f, _)| f.context == ControllerContext::Map)
    {
        lines = lines.replace(
            "V:",
            &format!("{}:", f.ui_symbol(c, ControlAction::MapMode, "V")),
        );
    }
    if text.0 != lines {
        text.0 = lines;
    }
}

#[cfg(test)]
mod map_legend_tests {
    use super::*;

    #[test]
    fn e121_map_real_controller_opens_pans_zooms_selects_and_closes() {
        use crate::input::gamepad::{PadControl, producer_fixture as f};
        use bevy::input::gamepad::GamepadAxis;
        use std::time::Duration;
        let mut a = f::app(crate::session::Role::Guest);
        let mut clock = Time::<()>::default();
        clock.advance_by(Duration::from_secs_f32(0.05));
        a.insert_resource(clock);
        a.insert_resource(PlanetGrid::new(300., 2000.))
            .init_resource::<PlanetMap>()
            .init_resource::<MapView>();
        a.world_mut().spawn((
            MapCamera,
            Camera::default(),
            GlobalTransform::default(),
            Transform::default(),
        ));
        a.add_systems(Update, steer.run_if(resource_equals(InputMode::Map)))
            .add_systems(PostUpdate, toggle);
        let pad = f::connect(&mut a);
        f::button(&mut a, pad, PadControl::Up, 1.);
        assert_eq!(*a.world().resource::<InputMode>(), InputMode::Map);
        f::button(&mut a, pad, PadControl::Up, 0.);
        a.update();
        let initial = a.world().resource::<MapView>().rotation;
        f::axis(&mut a, pad, GamepadAxis::LeftStickX, 0.8);
        assert_ne!(a.world().resource::<MapView>().rotation, initial);
        f::axis(&mut a, pad, GamepadAxis::LeftStickX, 0.);
        let altitude = a.world().resource::<MapView>().altitude;
        f::button(&mut a, pad, PadControl::Rt, 1.);
        assert!(a.world().resource::<MapView>().altitude < altitude);
        f::button(&mut a, pad, PadControl::Rt, 0.);
        f::button(&mut a, pad, PadControl::South, 1.);
        let view = a.world().resource::<MapView>();
        let expected = a
            .world()
            .resource::<PlanetGrid>()
            .hex_at((view.rotation * Vec3::Z).as_dvec3());
        assert_eq!(a.world().resource::<PlanetMap>().selected, Some(expected));
        f::button(&mut a, pad, PadControl::South, 0.);
        f::button(&mut a, pad, PadControl::East, 1.);
        assert_eq!(*a.world().resource::<InputMode>(), InputMode::Play);
        assert!(f::actions(&mut a).is_empty()); // local map only
    }

    #[test]
    fn e210_thematic_field_triangles_remain_outside_conservative_world_bound() {
        let grid = PlanetGrid::new(300., 2000.);
        let bound = 340.;
        let radius = thematic_radius(&grid, bound);
        for h in grid.ids() {
            let c = grid.center(h);
            let corners = grid.corners(h);
            for i in 0..corners.len() {
                // Every convex combination of the field fan lies above its
                // minimum projection on the centre normal, hence outside max.
                let a = corners[i];
                let b = corners[(i + 1) % corners.len()];
                assert!(radius * a.dot(c) >= bound && radius * b.dot(c) >= bound);
                assert!(radius * (c + a + b).length() / 3. >= bound);
            }
        }
    }

    #[test]
    fn material_legend_is_gated_and_supports_compact_720p_without_wrong_progress_swatches() {
        use MapLegendMode::*;
        assert!(Progress.visible(false) && !Material.visible(false));
        assert!(!Progress.visible(true) && Material.visible(true));
        assert!(Common.visible(false) && Common.visible(true));
        assert!(map_compact(720.0, true));
        assert!(!map_compact(720.0, false));
        assert!(map_compact(480.0, true) && map_compact(480.0, false));
        assert_eq!(
            MATERIAL_MAP_COLORS.len(),
            crate::balancing::strata::MaterialId::ALL.len()
        );
        for (i, color) in MATERIAL_MAP_COLORS.iter().enumerate() {
            assert_ne!(*color, MATERIAL_MAP_UNAVAILABLE);
            assert_ne!(*color, DONE);
            assert!(!MATERIAL_MAP_COLORS[..i].contains(color));
        }
    }

    #[test]
    fn untouched_map_formats_unsigned_zero_and_never_early_completion() {
        assert_eq!(cut(-0.0), "0,00");
        assert_eq!(percent(-0.0, false), "0,00 %");
        assert_eq!(percent(0.00005, false), "unter 0,01 %");
        assert_eq!(percent(0.999999, false), "99,99 %");
        assert_eq!(percent(1.0, true), "100,00 %");
    }
}
