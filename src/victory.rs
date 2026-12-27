//! Restflächensuche und Sieg.
//!
//! Den Sieg stellt nur der Host fest. Suche, Peilung und Einblendung laufen
//! lokal für beide Rollen allein aus dem gemeinsamen Stand.
//! Texte kommen ohne Umlaute aus, die Standardschrift kennt nur ASCII.

pub mod timelapse;
pub(crate) mod guest_timelapse;
#[path = "ui/timelapse.rs"]
mod playback_ui;
use crate::preferences::{LocalLanguage, Preferences};
use crate::ui::locale::{self, localized};
use bevy::{
    input_focus::{
        AutoFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    light::NotShadowCaster,
    math::DVec3,
    prelude::*,
    ui_widgets::{Activate, Button, ScrollArea, observe},
};
use serde::{Deserialize, Serialize};

use crate::{
    economy::ledger::Ledger,
    input::{
        HudLines, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    menu::{
        theme::{self, ButtonCaption, ButtonStyle, TypeRole},
        widgets::{ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
    planet_map::PlanetMap,
    session::{types::*, *},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};

/// Höchstzahl der Markierungen auf der Karte
const MAX_MARKERS: usize = 150;
/// Suchraster der Peilung im Feld
const BEACON_SPACING_M: f64 = 2.0;
const MAP_REFRESH_S: f32 = 1.0;
const BEACON_REFRESH_S: f32 = 0.5;
const PILLAR_HEIGHT_M: f32 = 30.0;
const PILLAR_RADIUS_M: f32 = 0.4;
/// Näher dran würde die Säule nur die Sicht versperren.
const PILLAR_HIDE_M: f64 = 2.0;
/// Verhindert Wegklicken durch noch laufende Werkzeugklicks.

const HUD_KEY: &str = "eisrest";

const PANEL: Color = theme::SURFACE;
const TEXT: Color = theme::INK;

/// Repliziert als "sieg".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Victory {
    pub won: bool,
    /// Kontostand direkt nach der letzten Auszahlung
    pub final_money: f64,
}

/// Lokaler Stand der Suche auf der Karte.
#[derive(Resource)]
struct IceSearch {
    /// Fast fertige Felder zuerst, sonst nach Feldnummer
    by_progress: bool,
    open: Vec<HexId>,
    /// Listenplatz der letzten Auswahl, falls das Feld inzwischen fertig ist
    cursor: usize,
    /// Angeforderter Schritt aus Knopf oder Taste
    step: i32,
    toggle_sort: bool,
    /// Feld und freie Fläche, für die die Markierungen gelten
    marked: Option<(HexId, f64)>,
    refresh: Timer,
}

impl Default for IceSearch {
    fn default() -> Self {
        Self {
            by_progress: true,
            open: Vec::new(),
            cursor: 0,
            step: 0,
            toggle_sort: false,
            marked: None,
            refresh: Timer::from_seconds(MAP_REFRESH_S, TimerMode::Repeating),
        }
    }
}

impl IceSearch {
    fn rebuild(&mut self, grid: &PlanetGrid, ice: &IceWorld) {
        self.open.clear();
        self.open
            .extend(grid.ids().filter(|&hex| !ice.is_complete(hex)));
        if self.by_progress {
            // Stabil: gleicher Fortschritt bleibt nach Feldnummer sortiert.
            self.open
                .sort_by(|&a, &b| ice.progress(b).total_cmp(&ice.progress(a)));
        }
    }

    fn position(&self, hex: Option<HexId>) -> Option<usize> {
        hex.and_then(|hex| self.open.iter().position(|&h| h == hex))
    }

    /// Nächstes offenes Feld in Schrittrichtung, am Ende geht es vorn weiter.
    fn advance(&mut self, selected: Option<HexId>) -> Option<HexId> {
        let len = self.open.len();
        if len == 0 {
            return None;
        }
        self.cursor = match self.position(selected) {
            Some(i) => (i as i64 + self.step as i64).rem_euclid(len as i64) as usize,
            // Feld ist inzwischen fertig: Der Nachfolger steht auf seinem Platz.
            None if self.step > 0 => self.cursor % len,
            None => (self.cursor.min(len) + len - 1) % len,
        };
        Some(self.open[self.cursor])
    }
}

/// Lokaler Wegweiser (Taste N).
#[derive(Resource)]
struct Compass {
    active: bool,
    target: Option<Target>,
    /// Auswahl, zu der das Ziel gehört
    selected: Option<HexId>,
    refresh: Timer,
}

impl Default for Compass {
    fn default() -> Self {
        Self {
            active: false,
            target: None,
            selected: None,
            refresh: Timer::from_seconds(BEACON_REFRESH_S, TimerMode::Repeating),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    hex: HexId,
    dir: DVec3,
    /// Eisrest im Feld, sonst die Feldmitte
    rest: bool,
}

/// Siegtafel schon weggeklickt?
#[derive(Resource, Default)]
struct Dismissed(bool);

#[derive(Component)]
struct SearchPanel;

#[derive(Component)]
struct SearchText;

#[derive(Component)]
struct SortText;

#[derive(Component)]
pub(crate) struct VictoryPanel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct ReplayAvailability(bool, guest_timelapse::GuestHistoryStatus);

#[derive(Component)]
struct Pillar;

#[derive(Resource)]
struct PillarAssets {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

pub struct VictoryPlugin;

impl Plugin for VictoryPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(timelapse::HistoryPlugin)
            .replicate::<Victory>("sieg")
            .add_plugins(guest_timelapse::GuestHistoryPlugin)
            .init_resource::<IceSearch>()
            .init_resource::<Compass>()
            .init_resource::<Dismissed>()
            .init_resource::<playback_ui::PlaybackUi>()
            .add_systems(Startup, create_pillar_assets)
            .add_systems(RoundSetup, reset_local)
            .add_systems(OnExit(GameState::Playing), reset_local)
            .add_systems(OnEnter(GameState::Playing), baseline_finished)
            .add_systems(FixedUpdate, check_victory.in_set(SimSet::AfterThaw))
            .add_systems(
                Update,
                (
                    (toggle_search_panel, search_on_map).chain(),
                    (update_compass, place_pillar).chain(),
                    (show_victory,playback_ui::refresh).chain(),
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset_local(
    mut search: ResMut<IceSearch>,
    mut compass: ResMut<Compass>,
    mut dismissed: ResMut<Dismissed>,
    mut playback: Option<ResMut<playback_ui::PlaybackUi>>,
    mut map: ResMut<PlanetMap>,
    mut lines: ResMut<HudLines>,
) {
    *search = default();
    *compass = default();
    dismissed.0 = false;
    if let Some(p)=playback.as_deref_mut(){p.close();}
    map.markers.clear();
    lines.clear(HUD_KEY);
}

/// Host: Nur ein Abschluss kann den Sieg bringen. Der Bonus ist hier schon gebucht.
fn baseline_finished(victory: Res<Victory>, mut dismissed: ResMut<Dismissed>) {
    dismissed.0 = victory.won;
}

fn check_victory(
    thaw: Res<TickThaw>,
    ice: Res<IceWorld>,
    ledger: Res<Ledger>,
    mut victory: ResMut<Victory>,
) {
    if victory.won || !thaw.0.iter().any(|delta| delta.completed) || !ice.all_complete() {
        return;
    }
    *victory = Victory {
        won: true,
        final_money: ledger.money,
    };
}

// --- Karte: Restliches Eis ---

fn label(text: impl Into<String>, size: f32) -> impl Bundle {
    let role = if size >= 20. {
        TypeRole::Heading
    } else if size < 15. {
        TypeRole::Caption
    } else {
        TypeRole::Body
    };
    (
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(TEXT),
        role,
        Pickable::IGNORE,
    )
}
fn button_node() -> impl Bundle {
    (
        Button,
        TabIndex(0),
        theme::button_node(ButtonStyle::Secondary),
    )
}
fn toggle_search_panel(
    mut commands: Commands,
    mode: Res<InputMode>,
    prefs: Option<Res<Preferences>>,
    panel: Query<Entity, With<SearchPanel>>,
) {
    let lang = locale::active(prefs.as_deref());
    let open = *mode == InputMode::Map;
    if open == !panel.is_empty() {
        return;
    }
    if !open {
        for entity in &panel {
            commands.entity(entity).despawn();
        }
        return;
    }
    commands.spawn((
        SearchPanel,
        DespawnOnExit(GameState::Playing),
        GlobalZIndex(20),
        Node {
            position_type: PositionType::Absolute,
            right: px(16),
            top: percent(28),
            width: px(320),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            padding: UiRect::all(px(14)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(PANEL),
        children![
            label(lang.text("Restliches Eis", "Remaining ice"), 22.0),
            (SearchText, label("", 16.0)),
            (
                Node {
                    column_gap: px(10),
                    ..default()
                },
                children![
                    (
                        button_node(),
                        WidgetKey("ice-search:prev".into()),
                        children![(
                            label(lang.text("< Voriges", "< Previous"), 16.0),
                            ButtonCaption
                        )],
                        observe(|_: On<Activate>, mut search: ResMut<IceSearch>| search.step = -1),
                    ),
                    (
                        button_node(),
                        WidgetKey("ice-search:next".into()),
                        children![(label(lang.text("Weiter >", "Next >"), 16.0), ButtonCaption)],
                        observe(|_: On<Activate>, mut search: ResMut<IceSearch>| search.step = 1),
                    ),
                ],
            ),
            (
                button_node(),
                WidgetKey("ice-search:sort".into()),
                children![(SortText, label("", 14.0), ButtonCaption)],
                observe(|_: On<Activate>, mut search: ResMut<IceSearch>| search.toggle_sort = true),
            ),
            label(
                lang.text(
                    "Pfeiltasten links/rechts: Feld wechseln",
                    "Left / right arrows: switch field"
                ),
                13.0
            ),
            label(
                lang.text("Im Spiel N: Wegweiser an/aus", "In game N: toggle guide"),
                13.0
            ),
        ],
    ));
}

fn search_on_map(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    prefs: Option<Res<Preferences>>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    mut search: ResMut<IceSearch>,
    mut map: ResMut<PlanetMap>,
    mut info: Query<&mut Text, (With<SearchText>, Without<SortText>)>,
    mut sort: Query<&mut Text, (With<SortText>, Without<SearchText>)>,
    frame: Option<Res<ControllerFrame>>,
) {
    if *mode != InputMode::Map {
        return;
    }
    let lang = locale::active(prefs.as_deref());
    let search = &mut *search;
    let pad = frame
        .as_ref()
        .filter(|f| f.context == ControllerContext::Map);
    if keys.just_pressed(KeyCode::ArrowLeft)
        || pad.is_some_and(|f| f.pressed(ControlAction::MapPrevious))
    {
        search.step = -1;
    }
    if keys.just_pressed(KeyCode::ArrowRight)
        || pad.is_some_and(|f| f.pressed(ControlAction::MapNext))
    {
        search.step = 1;
    }
    if keys.just_pressed(KeyCode::KeyT) || search.toggle_sort {
        search.by_progress = !search.by_progress;
        search.toggle_sort = false;
        search.refresh.reset();
        search.rebuild(&grid, &ice);
    }

    let due = search.refresh.tick(time.delta()).just_finished() || mode.is_changed();
    if due || search.step != 0 {
        search.rebuild(&grid, &ice);
    }
    if search.step != 0 {
        if let Some(hex) = search.advance(map.selected) {
            map.focus_hex(hex);
        }
        search.step = 0;
    }

    // Eine Auswahl kann auch von einem Klick auf die Karte kommen.
    let selected = map.selected;
    let current = selected
        .filter(|&hex| !ice.is_complete(hex))
        .map(|hex| (hex, ice.thawed_m2(hex)));
    let other_hex = current.map(|c| c.0) != search.marked.map(|m| m.0);
    if other_hex || (due && current != search.marked) || mode.is_changed() {
        map.markers = match current {
            Some((hex, _)) => map_markers(&grid, &ice, hex),
            None => Vec::new(),
        };
        search.marked = current;
    }

    let position = search.position(selected);
    if let Some(i) = position {
        search.cursor = i;
    }
    let mut text = if search.open.is_empty() {
        lang.text("Kein Eis mehr.", "No ice remaining.").to_string()
    } else {
        localized!(
            lang,
            "{} von {} Feldern offen",
            "{} of {} fields remaining",
            search.open.len(),
            grid.len()
        )
    };
    match (selected, position) {
        (Some(hex), _) if ice.is_complete(hex) => {
            text += &localized!(lang, "\nFeld {}: fertig", "\nField {}: done", hex.0);
        }
        (Some(hex), Some(i)) => {
            text += &localized!(
                lang,
                "\nFeld {} ({}. der Liste)\n{} % frei",
                "\nField {} ({} in list)\n{} % clear",
                hex.0,
                i + 1,
                locale::numeric_de(lang, open_percent(ice.progress(hex)))
            );
        }
        _ => {}
    }
    for mut info in &mut info {
        set_text(&mut info, &text);
    }
    let order = if search.by_progress {
        lang.text(
            "Sortierung (T): fast fertige zuerst",
            "Sort (T): nearly cleared first",
        )
    } else {
        lang.text("Sortierung (T): Feldnummer", "Sort (T): field number")
    };
    for mut sort in &mut sort {
        set_text(&mut sort, order);
    }
}

fn set_text(target: &mut Mut<Text>, text: &str) {
    if target.0 != text {
        target.0 = text.to_string();
    }
}

/// Absolute Oberflächenpunkte, höchstens [`MAX_MARKERS`], über das Feld verteilt.
fn map_markers(grid: &PlanetGrid, ice: &IceWorld, hex: HexId) -> Vec<DVec3> {
    let spacing = (grid.area_m2(hex) / MAX_MARKERS as f64).sqrt();
    let points = ice.remaining_ice(grid, hex, spacing);
    let count = points.len().min(MAX_MARKERS);
    (0..count)
        .map(|i| points[i * points.len() / count] * grid.radius())
        .collect()
}

/// Abgerundet, damit ein offenes Feld nie 100 % zeigt.
fn open_percent(progress: f64) -> String {
    let hundredths = (progress * 10_000.0).floor().clamp(0.0, 9_999.0) as u32;
    format!("{},{:02}", hundredths / 100, hundredths % 100)
}

// --- Spiel: Wegweiser ---

fn create_pillar_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(PillarAssets {
        mesh: meshes.add(Cylinder::new(PILLAR_RADIUS_M, PILLAR_HEIGHT_M)),
        material: materials.add(StandardMaterial {
            base_color: palette::ACCENT_TEAL.with_alpha(0.55),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
    });
}

fn update_compass(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    prefs: Option<Res<Preferences>>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    map: Res<PlanetMap>,
    origin: Res<WorldOrigin>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    camera: Single<&Transform, With<MainCamera>>,
    mut compass: ResMut<Compass>,
    mut lines: ResMut<HudLines>,
) {
    let toggled = *mode == InputMode::Play && keys.just_pressed(KeyCode::KeyN);
    if toggled {
        compass.active = !compass.active;
    }
    if !compass.active {
        if toggled {
            compass.target = None;
            lines.clear(HUD_KEY);
        }
        return;
    }

    // Im Fahrzeug zählt dessen Standort, nicht die Verfolgerkamera.
    let pos = players
        .get(local.0)
        .filter(|player| player.vehicle.is_some())
        .map_or_else(|| origin.absolute(camera.translation), |p| p.pose.pos);
    let up = pos.normalize_or(DVec3::Z);

    let due = compass.refresh.tick(time.delta()).just_finished();
    if due || toggled || compass.selected != map.selected {
        compass.selected = map.selected;
        compass.target = find_target(&grid, &ice, map.selected, up);
    }

    let lang = locale::active(prefs.as_deref());
    let text = match compass.target {
        None => lang.text("Kein Eis mehr", "No ice remaining").to_string(),
        Some(target) => {
            let distance = up.angle_between(target.dir) * grid.radius();
            let name = if target.rest {
                lang.text("Eisrest", "Remaining ice").to_string()
            } else {
                localized!(lang, "Offenes Feld {}", "Open field {}", target.hex.0)
            };
            if distance < 1.0 {
                localized!(lang, "{name}: direkt hier", "{name}: right here")
            } else {
                let forward = camera.forward().as_dvec3();
                let side = direction(up, forward, camera.up().as_dvec3(), target.dir);
                let side = lang.text(
                    side,
                    match side {
                        "voraus" => "ahead",
                        "rechts vorn" => "front right",
                        "rechts" => "right",
                        "rechts hinten" => "back right",
                        "hinten" => "behind",
                        "links hinten" => "back left",
                        "links" => "left",
                        _ => "front left",
                    },
                );
                format!(
                    "{name}: {}, {side}",
                    locale::numeric_de(lang, format_distance(distance))
                )
            }
        }
    };
    if lines.0.get(HUD_KEY) != Some(&text) {
        lines.set(HUD_KEY, text);
    }
}

/// Ausgewähltes offenes Feld, sonst das eigene, sonst das nächste offene.
/// Im Zielfeld führt die Peilung zum nächsten Eisrest.
fn find_target(
    grid: &PlanetGrid,
    ice: &IceWorld,
    selected: Option<HexId>,
    up: DVec3,
) -> Option<Target> {
    let here = grid.hex_at(up);
    let nearer = |a: &DVec3, b: &DVec3| up.dot(*a).total_cmp(&up.dot(*b));
    if ice.all_complete() {
        return None;
    }
    let hex = [selected, Some(here)]
        .into_iter()
        .flatten()
        .find(|&hex| (hex.0 as usize) < grid.len() && !ice.is_complete(hex))
        .or_else(|| grid.nearest_where(up, |hex| !ice.is_complete(hex)))?;
    let rest = (hex == here)
        .then(|| {
            ice.remaining_ice(grid, hex, BEACON_SPACING_M)
                .into_iter()
                .max_by(nearer)
        })
        .flatten();
    Some(Target {
        hex,
        dir: rest.unwrap_or_else(|| grid.center(hex)),
        rest: rest.is_some(),
    })
}

/// Richtung zum Ziel in Achtelschritten, bezogen auf den Blick entlang des Bodens.
fn direction(up: DVec3, forward: DVec3, camera_up: DVec3, target: DVec3) -> &'static str {
    let mut ahead = forward.reject_from_normalized(up);
    if ahead.length_squared() < 1e-3 {
        // Blick senkrecht nach unten oder oben
        ahead = camera_up.reject_from_normalized(up) * -forward.dot(up).signum();
    }
    let right = ahead.cross(up);
    let angle = target.dot(right).atan2(target.dot(ahead));
    let eighth = (angle / std::f64::consts::FRAC_PI_4).round() as i32;
    [
        "voraus",
        "rechts vorn",
        "rechts",
        "rechts hinten",
        "hinten",
        "links hinten",
        "links",
        "links vorn",
    ][eighth.rem_euclid(8) as usize]
}

fn format_distance(meters: f64) -> String {
    if meters < 1_000.0 {
        format!("{meters:.0} m")
    } else {
        format!("{:.1} km", meters / 1_000.0).replace('.', ",")
    }
}

fn place_pillar(
    mut commands: Commands,
    compass: Res<Compass>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    assets: Res<PillarAssets>,
    camera: Single<&Transform, With<MainCamera>>,
    pillar: Query<(Entity, &AbsolutePosition), With<Pillar>>,
) {
    let eye = origin.absolute(camera.translation).normalize_or(DVec3::Z);
    let wanted = compass
        .target
        .filter(|t| compass.active && eye.angle_between(t.dir) * grid.radius() > PILLAR_HIDE_M)
        .map(|t| {
            (
                t.dir,
                t.dir * (grid.radius() + PILLAR_HEIGHT_M as f64 / 2.0),
            )
        });
    let Some((dir, position)) = wanted else {
        for (entity, _) in &pillar {
            commands.entity(entity).despawn();
        }
        return;
    };
    let placed = (
        AbsolutePosition(position),
        Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, dir.as_vec3().normalize())),
    );
    if let Some((entity, old)) = pillar.iter().next() {
        if old.0 != position {
            commands.entity(entity).insert(placed);
        }
    } else {
        commands.spawn((
            Pillar,
            DespawnOnExit(GameState::Playing),
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            NotShadowCaster,
            placed,
        ));
    }
}

// --- Sieg ---

/// Eine Abschlussanzeige pro Runde. Geladene fertige Welten können die
/// Bilanz über V öffnen, ohne eine neue Feier oder Auszahlung auszulösen.
fn show_victory(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut mode: ResMut<InputMode>,
    prefs: Option<Res<Preferences>>,
    victory: Res<Victory>,
    ledger: Res<Ledger>,
    ice: Res<IceWorld>,
    mut lines: ResMut<HudLines>,
    mut dismissed: ResMut<Dismissed>,
    panel: Query<(Entity,Has<playback_ui::ReplayWindow>,Option<&ReplayAvailability>), With<VictoryPanel>>,
    map_camera: Query<Entity, With<crate::planet_map::MapCamera>>,
    (grid,epoch,role,history,guest_history,frame):(Res<PlanetGrid>,Res<SnapshotEpoch>,Res<Role>,Res<timelapse::HistoryRuntime>,Option<Res<guest_timelapse::GuestHistoryView>>,Option<Res<ControllerFrame>>),
    mut playback:ResMut<playback_ui::PlaybackUi>,
    mut images:Option<ResMut<Assets<Image>>>,
) {
    if !victory.won {
        if playback.requested{playback.close();}
        for (entity,_,_) in &panel {commands.entity(entity).despawn();}
        return;
    }
    let lang = locale::active(prefs.as_deref());
    let format_money = |v| locale::numeric_de(lang, format_money(v));
    lines.set(
        "bilanz",
        lang.text("V: Gemeinsame Schlussbilanz", "V: Shared final results"),
    );
    let back=keys.just_pressed(KeyCode::Escape)||keys.just_pressed(KeyCode::KeyV)
        ||frame.as_ref().is_some_and(|f|f.context==ControllerContext::Map&&f.pressed(ControlAction::Back));
    let archive=if *role==Role::Guest {guest_history.as_deref().and_then(|view|view.archive(epoch.0))} else {history.archive(epoch.0)};
    let guest_status=if *role==Role::Guest {guest_history.as_deref().map_or(guest_timelapse::GuestHistoryStatus::Waiting,|view|view.status(epoch.0))} else {guest_timelapse::GuestHistoryStatus::Waiting};
    let can_replay=archive.is_some()&&images.is_some();
    let availability=ReplayAvailability(can_replay,guest_status);
    if archive.is_none() && playback.requested { playback.close(); }
    if let Some((entity,replay_panel,previous_availability)) = panel.iter().next() {
        if dismissed.0 || *mode != InputMode::Map {
            dismissed.0 = true;playback.close();commands.entity(entity).despawn();
        } else if replay_panel && back {
            // Return to the results panel with native Back/Escape, not to
            // gameplay or a new simulation. No duplicate panel owner.
            playback.close();commands.entity(entity).despawn();
        } else if back {
            dismissed.0=true;playback.close();commands.entity(entity).despawn();
        } else if replay_panel != playback.requested || (!replay_panel && previous_availability!=Some(&availability)) {
            commands.entity(entity).despawn();
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyV) && matches!(*mode, InputMode::Play | InputMode::Map) {
        dismissed.0 = false;
    }
    if dismissed.0 || !matches!(*mode, InputMode::Play | InputMode::Map) {
        return;
    }
    if *mode != InputMode::Map {
        *mode = InputMode::Map;
        return;
    }
    // Der Globus wird zuerst von PlanetMapPlugin aufgebaut. UI muss auf
    // derselben Kamera landen, nicht hinter dem Karten-Renderpass.
    let Ok(camera) = map_camera.single() else {
        return;
    };
    if playback.requested {
        if let (Some(a),Some(images))=(archive,images.as_deref_mut()){
            match playback.begin(epoch.0,a.clone(),&grid,images){
                Ok(())=>{playback_ui::spawn(&mut commands,camera,lang,&playback);return;}
                Err(e)=>error!("Zeitraffer-Ansicht: {e}"),
            }
        }
        playback.close();
    }
    let payout = match ledger.last_bonus {
        Some((hex, bonus)) => localized!(
            lang,
            "Letzte Auszahlung: {} (Feld {})",
            "Last payout: {} (Field {})",
            format_money(bonus),
            hex.0
        ),
        None => lang.text("Letzte Auszahlung: -", "Last payout: -").into(),
    };
    commands.spawn((
        VictoryPanel,availability,DespawnOnExit(GameState::Playing),UiTargetCamera(camera),TabGroup::modal(),GlobalZIndex(100),
        Node {position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()},
    )).with_children(|root| {
        let (mut shell,fill,border)=theme::surface_node();
        shell.max_width=px(720.);shell.row_gap=px(14.);
        root.spawn((ShellPanel,ScrollArea,shell,fill,border,BoxShadow::new(Color::srgba(0.,0.,0.,0.4),px(0.),px(7.),px(1.),px(24.))))
            .with_children(|panel| {
                theme::label(panel,lang.text("MISSION / ABGESCHLOSSEN","MISSION / COMPLETE"),TypeRole::Overline);
                theme::label_color(panel,lang.text("Der Planet ist eisfrei","The planet is ice-free"),TypeRole::Display,theme::ICE);
                theme::label(panel,lang.text("Gemeinsame Bilanz · vom Host bestätigt","Shared results · confirmed by host"),TypeRole::Body);
                panel.spawn(theme::row_node()).with_children(|metrics| {
                    for (title,value) in [
                        (lang.text("FREIGELEGT","THAWED"),format!("{} m²",format_money(ice.total_thawed_m2()))),
                        (lang.text("FELDER","FIELDS"),ice.completed_count().to_string()),
                        (lang.text("TEAMKONTO","TEAM ACCOUNT"),format_money(victory.final_money)),
                    ] {
                        metrics.spawn((Node {flex_grow:1.,flex_basis:px(155.),flex_direction:FlexDirection::Column,row_gap:px(5.),padding:px(12.).all(),border:UiRect::all(px(1.)),border_radius:BorderRadius::all(px(4.)),..default()},BackgroundColor(theme::CARD),BorderColor::all(theme::LINE)))
                            .with_children(|metric|{theme::label(metric,title,TypeRole::Overline);theme::label(metric,value,TypeRole::Heading);});
                    }
                });
                theme::label(panel,payout,TypeRole::Caption);
                theme::label(panel,localized!(lang,"Gesamtertrag: {}","Total earnings: {}",format_money(ledger.earned)),TypeRole::Metric);
                if can_replay {
                    panel.spawn((Button,TabIndex(0),WidgetKey("victory:replay".into()),theme::button_node(ButtonStyle::Secondary),observe(|_:On<Activate>,mut playback:ResMut<playback_ui::PlaybackUi>,mut signals:Option<ResMut<UiSignals>>|{
                        playback.requested=true;if let Some(s)=signals.as_deref_mut(){s.emit(UiSignal::Activate);}
                    }))).with_children(|b|theme::button_content(b,lang.text("Planeten-Zeitraffer ansehen","Watch planetary timelapse"),Some(">"),ButtonStyle::Secondary));
                } else if *role==Role::Guest && ice.volume().is_some(){
                    let note=match guest_status {
                        guest_timelapse::GuestHistoryStatus::TooLarge=>lang.text("Die bestätigte Historie ist zu groß für die geteilte Wiedergabe. Die vollständige Historie bleibt beim Host.","The confirmed history exceeds the shared preview budget. The full history is kept by the host."),
                        guest_timelapse::GuestHistoryStatus::Unavailable=>lang.text("Die bestätigte Historie ist nicht verfügbar.","The confirmed history is unavailable."),
                        _=>lang.text("Warte auf den bestätigten Zeitraffer vom Host.","Waiting for the confirmed host timelapse."),
                    };
                    theme::label(panel,note,TypeRole::Caption);
                }
                panel.spawn(theme::row_node()).with_children(|actions| {
                    actions.spawn((Button,TabIndex(0),AutoFocus,WidgetKey("victory:map".into()),theme::button_node(ButtonStyle::Primary),observe(|_:On<Activate>,mut dismissed:ResMut<Dismissed>,mut signals:Option<ResMut<UiSignals>>| {
                        dismissed.0=true;if let Some(signals)=signals.as_deref_mut(){signals.emit(UiSignal::Activate);}
                    }))).with_children(|b|theme::button_content(b,lang.text("Weiter zur Karte","Continue to map"),Some(">"),ButtonStyle::Primary));
                    actions.spawn((Button,TabIndex(0),WidgetKey("victory:play".into()),theme::button_node(ButtonStyle::Secondary),observe(|_:On<Activate>,mut dismissed:ResMut<Dismissed>,mut mode:ResMut<InputMode>,mut mouse:ResMut<ButtonInput<MouseButton>>,mut signals:Option<ResMut<UiSignals>>| {
                        dismissed.0=true;mouse.reset(MouseButton::Left);*mode=InputMode::Play;if let Some(signals)=signals.as_deref_mut(){signals.emit(UiSignal::Back);}
                    }))).with_children(|b|theme::button_content(b,lang.text("Weiter im Spiel","Continue playing"),Some(">"),ButtonStyle::Secondary));
                    actions.spawn((Button,TabIndex(0),WidgetKey("victory:menu".into()),theme::button_node(ButtonStyle::Quiet),observe(|_:On<Activate>,mut dismissed:ResMut<Dismissed>,mut mode:ResMut<InputMode>,mut signals:Option<ResMut<UiSignals>>| {
                        dismissed.0=true;*mode=InputMode::Menu;if let Some(signals)=signals.as_deref_mut(){signals.emit(UiSignal::Back);}
                    }))).with_children(|b|theme::button_content(b,lang.text("Menü","Menu"),None,ButtonStyle::Quiet));
                });
            });
    });
}

/// Deutsche Schreibweise mit Tausenderpunkten und zwei Nachkommastellen.
fn format_money(value: f64) -> String {
    let plain = format!("{:.2}", value.abs());
    let (whole, cents) = plain.split_once('.').unwrap_or((&plain, "00"));
    let mut text = String::new();
    if value < 0.0 {
        text.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            text.push('.');
        }
        text.push(digit);
    }
    format!("{text},{cents}")
}

#[cfg(test)]
mod e90_tests {
    use super::*;

    #[test]
    fn e90_restflaeche_und_letzter_abschluss() {
        let grid = PlanetGrid::new(2000.0, 10_000.0);
        let mut ice = IceWorld::new(&grid, 98.0);
        let last = HexId(grid.len() as u32 - 1);
        // Reproduzierbarer Endspiel-Vorzustand wie nach einem Hostsnapshot,
        // statt im Test die Fläche des gesamten Planeten wirklich abzuschmelzen.
        let deltas: Vec<_> = grid
            .ids()
            .filter(|&id| id != last)
            .map(|hex| ThawDelta {
                hex,
                cause: Cause::Dev,
                completed: true,
                direct_m2: grid.area_m2(hex),
                auto_m2: 0.0,
                hex_thawed_m2: grid.area_m2(hex),
            })
            .collect();
        ice.replay(&grid, &[], &deltas);
        assert_eq!(ice.completed_count(), 4841);
        let from = -grid.center(last);
        assert_eq!(
            find_target(&grid, &ice, Some(HexId(99_999)), from)
                .unwrap()
                .hex,
            last
        );
        let target = find_target(&grid, &ice, None, grid.center(last)).unwrap();
        assert_eq!(target.hex, last);
        assert!(target.rest && ice.is_ice(&grid, target.dir));
        let values = crate::balancing::Balancing::load();
        let mut ledger = Ledger::default();
        for n in 0..4841 {
            ledger.money +=
                values.wirtschaft.bonus_grundwert + n as f64 * values.wirtschaft.bonus_anstieg;
        }
        ledger.completed = 4841;
        let mut world = World::new();
        world.insert_resource(ice);
        world.insert_resource(TickThaw(deltas));
        world.insert_resource(ledger);
        world.insert_resource(Victory::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(check_victory);
        schedule.run(&mut world);
        assert!(!world.resource::<Victory>().won);
        let radius = grid
            .corners(last)
            .iter()
            .map(|&c| grid.to_local(last, c).length())
            .fold(0.0, f64::max)
            + 1.0;
        let hit = SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center: grid.center(last),
                radius_m: radius,
            },
            thermal: None,
            max_area_m2: None,
        };
        let deltas = world.resource_mut::<IceWorld>().apply(&grid, &[hit]);
        assert_eq!(
            deltas
                .iter()
                .filter(|d| d.completed)
                .map(|d| d.hex)
                .collect::<Vec<_>>(),
            vec![last]
        );
        assert!(world.resource::<IceWorld>().all_complete());
        assert!(find_target(&grid, world.resource::<IceWorld>(), None, from).is_none());
        let final_money = world.resource::<Ledger>().money
            + values.wirtschaft.bonus_grundwert
            + 4841.0 * values.wirtschaft.bonus_anstieg;
        world.resource_mut::<Ledger>().money = final_money;
        world.resource_mut::<TickThaw>().0 = deltas;
        schedule.run(&mut world);
        assert!(world.resource::<Victory>().won);
        assert_eq!(world.resource::<Victory>().final_money, final_money);
        world.resource_mut::<TickThaw>().0.clear();
        schedule.run(&mut world);
        assert_eq!(world.resource::<Victory>().final_money, final_money);
    }
}
