//! Opt-in, local native GLB inspection, separate from gameplay and saves.
use crate::{
    cozy_asset_catalog::ENTRIES,
    input::InputMode,
    session::GameState,
    test_world::{Context, Mode},
    world_origin::MainCamera,
};
use bevy::{
    camera::{Hdr, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    input::InputSystems,
    prelude::*,
    ui::{IsDefaultUiCamera, UiSystems, UiTargetCamera},
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady},
};

const LAYER: usize = 31;
const FLAG: &str = "EISPLANET_COZY_REVIEW";

pub struct CozyAssetPreviewPlugin;
impl Plugin for CozyAssetPreviewPlugin {
    fn build(&self, app: &mut App) {
        let allowed = app.world().get_resource::<Context>().is_some_and(|c| {
            matches!(c.mode(), Mode::Sandbox | Mode::Review)
                && c.root().is_some()
                && c.data_root().is_some()
        });
        if !allowed || std::env::var(FLAG).as_deref() != Ok("1") || ENTRIES.is_empty() {
            return;
        }
        app.init_resource::<Preview>()
            .add_systems(Startup, setup)
            .add_systems(
                PreUpdate,
                controls.after(InputSystems).before(UiSystems::Focus),
            )
            .add_systems(Update, (reload, show, sweep_advance).chain())
            .add_observer(instance_ready);
    }
}

#[derive(Component)]
struct ViewerCamera;
#[derive(Component)]
struct ViewerHud;
#[derive(Component)]
struct ViewerModel;
#[derive(Resource)]
struct Preview {
    active: bool,
    previous_input: Option<InputMode>,
    previous_game_state: Option<GameState>,
    owned_ui: Option<Entity>,
    index: usize,
    lod: usize,
    current: Option<Entity>,
    changed: bool,
    yaw: f32,
    pitch: f32,
    distance: f32,
    elapsed: f32,
    status: String,
    complete: bool,
    success: bool,
    sweep: bool,
    sweep_done: usize,
    sweep_failed: usize,
    sweep_wait: f32,
}
impl Default for Preview {
    fn default() -> Self {
        let sweep = std::env::var("EISPLANET_COZY_REVIEW_SWEEP").as_deref() == Ok("1");
        let index = if sweep {
            0
        } else {
            std::env::var("EISPLANET_COZY_REVIEW_INDEX")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(ENTRIES.len().saturating_sub(1))
        };
        Self {
            active: true,
            previous_input: None,
            previous_game_state: None,
            owned_ui: None,
            index,
            lod: 0,
            current: None,
            changed: true,
            yaw: 0.65,
            pitch: 0.25,
            distance: 4.0,
            elapsed: 0.0,
            status: "Lade native Szene ...".into(),
            complete: false,
            success: false,
            sweep,
            sweep_done: 0,
            sweep_failed: 0,
            sweep_wait: 0.0,
        }
    }
}

fn setup(mut commands: Commands) {
    let camera = commands
        .spawn((
            Name::new("Cozy Asset Review Camera"),
            ViewerCamera,
            Camera3d::default(),
            Hdr,
            Tonemapping::AgX,
            Camera {
                order: 100,
                clear_color: ClearColorConfig::Custom(Color::srgb(0.10, 0.14, 0.18)),
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: 45_f32.to_radians(),
                near: 0.015,
                far: 100.0,
                ..default()
            }),
            Transform::from_xyz(2.4, 1.1, 3.1).looking_at(Vec3::ZERO, Vec3::Y),
            RenderLayers::layer(LAYER),
        ))
        .id();
    for (position, illuminance, color) in [
        (
            Vec3::new(4.0, 7.0, 5.0),
            16_000.0,
            Color::srgb(1.0, 0.95, 0.86),
        ),
        (
            Vec3::new(-4.0, 2.0, -3.0),
            7_000.0,
            Color::srgb(0.77, 0.9, 1.0),
        ),
    ] {
        commands.spawn((
            Name::new("Cozy Asset Review Light"),
            RenderLayers::layer(LAYER),
            DirectionalLight {
                illuminance,
                color,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(position).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
    commands.spawn((
        ViewerHud,
        Name::new("Cozy Asset Review HUD"),
        Node {
            position_type: PositionType::Absolute,
            left: px(14.0),
            top: px(12.0),
            max_width: percent(96.0),
            padding: UiRect::all(px(14.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.025, 0.055, 0.08, 0.94)),
        Text::new("COZY ASSET REVIEW"),
        TextFont::from_font_size(17.0),
        TextColor(Color::WHITE),
        UiTargetCamera(camera),
        GlobalZIndex(1000),
        Pickable::IGNORE,
    ));
}

// Own the review keys before gameplay (notably its existing F9 fly toggle).
fn controls(world: &mut World) {
    let Some(mut review) = world.remove_resource::<Preview>() else {
        return;
    };
    let toggle = world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::F9);
    if toggle {
        review.active = !review.active;
        review.sweep = false;
        review.changed = true;
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::F9);
    }
    if review.active {
        if review.previous_input.is_none() {
            let old = *world.resource::<InputMode>();
            review.previous_input = Some(old);
            review.previous_game_state = world.get_resource::<State<GameState>>().map(|s| *s.get());
        }
        // Photo is local input suppression, not a new game mode or network state.
        *world.resource_mut::<InputMode>() = InputMode::Photo;
        if review
            .owned_ui
            .is_some_and(|e| world.get_entity(e).is_err())
        {
            review.owned_ui = None;
        }
        if review.owned_ui.is_none() {
            let mut defaults = world.query_filtered::<Entity, With<IsDefaultUiCamera>>();
            if defaults.iter(world).next().is_none() {
                let mut main = world.query_filtered::<Entity, With<MainCamera>>();
                if let Some(owner) = main.iter(world).next() {
                    world.entity_mut(owner).insert(IsDefaultUiCamera);
                    review.owned_ui = Some(owner);
                }
            }
        }
        let dt = world.resource::<Time>().delta_secs().min(0.1);
        let k = world.resource::<ButtonInput<KeyCode>>();
        let mut next = review.index;
        let count = ENTRIES.len();
        if k.just_pressed(KeyCode::ArrowRight) {
            next = (next + 1) % count;
        }
        if k.just_pressed(KeyCode::ArrowLeft) {
            next = (next + count - 1) % count;
        }
        if k.just_pressed(KeyCode::ArrowUp) {
            next = group_step(next, 1);
        }
        if k.just_pressed(KeyCode::ArrowDown) {
            next = group_step(next, -1);
        }
        if next != review.index {
            review.sweep = false;
            review.index = next;
            review.lod = 0;
            review.changed = true;
        }
        for (i, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3]
            .into_iter()
            .enumerate()
        {
            if k.just_pressed(key) && review.lod != i {
                review.sweep = false;
                review.lod = i;
                review.changed = true;
            }
        }
        review.yaw +=
            ((k.pressed(KeyCode::KeyD) as i32 - k.pressed(KeyCode::KeyA) as i32) as f32) * dt * 1.6;
        review.pitch = (review.pitch
            + ((k.pressed(KeyCode::KeyW) as i32 - k.pressed(KeyCode::KeyS) as i32) as f32)
                * dt
                * 1.4)
            .clamp(-1.45, 1.45);
        review.distance = (review.distance
            * (1.7_f32).powf(
                ((k.pressed(KeyCode::KeyE) as i32 - k.pressed(KeyCode::KeyQ) as i32) as f32)
                    * dt
                    * 1.7,
            ))
        .clamp(0.12, 12.0);
        // I zooms into the geometry; Q/E offers fine control, R returns to overview.
        if k.just_pressed(KeyCode::KeyI) {
            review.distance = 0.28;
            review.pitch = 0.0;
        }
        if k.just_pressed(KeyCode::KeyR) {
            review.distance = 4.0;
            review.yaw = 0.65;
            review.pitch = 0.25;
        }
        let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
        for key in [
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::KeyI,
            KeyCode::KeyR,
            KeyCode::KeyA,
            KeyCode::KeyD,
            KeyCode::KeyW,
            KeyCode::KeyS,
            KeyCode::KeyQ,
            KeyCode::KeyE,
            KeyCode::F10,
        ] {
            keys.clear_just_pressed(key);
        }
    } else {
        if let Some(old) = review.previous_input.take() {
            if *world.resource::<InputMode>() == InputMode::Photo {
                let entered_play = review.previous_game_state == Some(GameState::Menu)
                    && world
                        .get_resource::<State<GameState>>()
                        .is_some_and(|s| *s.get() == GameState::Playing);
                *world.resource_mut::<InputMode>() =
                    if entered_play { InputMode::Play } else { old };
            }
        }
        review.previous_game_state = None;
        if let Some(owner) = review.owned_ui.take() {
            if let Ok(mut e) = world.get_entity_mut(owner) {
                e.remove::<IsDefaultUiCamera>();
            }
        }
    }
    world.insert_resource(review);
}

fn group_step(index: usize, delta: isize) -> usize {
    let n = ENTRIES.len();
    let current = ENTRIES[index].group;
    // Select first entry of the next/previous distinct contiguous group.
    for i in 1..n {
        let j = ((index as isize + i as isize * delta).rem_euclid(n as isize)) as usize;
        if ENTRIES[j].group != current {
            let group = ENTRIES[j].group;
            return ENTRIES.iter().position(|e| e.group == group).unwrap_or(j);
        }
    }
    index
}

fn reload(mut commands: Commands, mut review: ResMut<Preview>, server: Res<AssetServer>) {
    if !review.changed {
        return;
    }
    review.changed = false;
    if let Some(old) = review.current.take() {
        commands.entity(old).try_despawn();
    }
    review.elapsed = 0.0;
    review.complete = false;
    review.success = false;
    review.sweep_wait = 0.0;
    if !review.active {
        return;
    }
    let entry = &ENTRIES[review.index];
    let Some(path) = entry.paths[review.lod] else {
        review.status = "LOD nicht vorhanden – 1, 2 oder 3 wählen".into();
        review.complete = true;
        return;
    };
    let handle: Handle<WorldAsset> = server.load(GltfAssetLabel::Scene(0).from_asset(path));
    let scale = 2.0 / entry.extent.max(0.001);
    review.current = Some(
        commands
            .spawn((
                Name::new(entry.label),
                ViewerModel,
                WorldAssetRoot(handle),
                Transform {
                    translation: -Vec3::from_array(entry.center) * scale,
                    scale: Vec3::splat(scale),
                    ..default()
                },
                Visibility::Hidden,
                RenderLayers::layer(LAYER),
            ))
            .id(),
    );
    review.status = "Lade native Szene ...".into();
}

fn instance_ready(
    ready: On<WorldInstanceReady>,
    roots: Query<(), With<ViewerModel>>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>)>,
    mut commands: Commands,
    mut review: ResMut<Preview>,
) {
    if review.current != Some(ready.entity) || roots.get(ready.entity).is_err() {
        return;
    }
    let mut count = 0;
    for node in children.iter_descendants(ready.entity) {
        commands.entity(node).insert(RenderLayers::layer(LAYER));
        if meshes.get(node).is_ok() {
            count += 1;
        }
    }
    review.complete = true;
    let entry = &ENTRIES[review.index];
    if count == 0 {
        review.status = "FEHLER: native Szene enthält kein PBR-Mesh".into();
        warn!("COZY_ASSET_PREVIEW_EMPTY {} LOD{}", entry.label, review.lod);
        return;
    }
    review.success = true;
    commands.entity(ready.entity).insert(Visibility::Inherited);
    review.status = format!(
        "Native Szene bereit | {count} Mesh-Knoten | Originalgröße ~{:.2} m",
        entry.extent
    );
    info!(
        "COZY_ASSET_PREVIEW_READY {} LOD{} meshes={} path={}",
        entry.label,
        review.lod,
        count,
        entry.paths[review.lod].unwrap_or("?")
    );
}

fn show(
    time: Res<Time>,
    mut review: ResMut<Preview>,
    mut camera: Query<(&mut Camera, &mut Transform), With<ViewerCamera>>,
    mut hud: Query<(&mut Text, &mut Visibility), With<ViewerHud>>,
) {
    if let Ok((mut cam, mut transform)) = camera.single_mut() {
        cam.is_active = review.active;
        let horizontal = review.pitch.cos();
        let pos = Vec3::new(
            review.yaw.sin() * horizontal,
            review.pitch.sin(),
            review.yaw.cos() * horizontal,
        ) * review.distance;
        *transform = Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y);
    }
    if let Ok((mut text, mut visibility)) = hud.single_mut() {
        *visibility = if review.active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if review.active {
            if !review.complete {
                review.elapsed += time.delta_secs();
                if review.elapsed > 25.0 {
                    review.status =
                        "FEHLER: native Instanz nach 25 s nicht bereit (Datei/Import prüfen)"
                            .into();
                    review.complete = true;
                    warn!(
                        "COZY_ASSET_PREVIEW_TIMEOUT {} LOD{}",
                        ENTRIES[review.index].label, review.lod
                    );
                }
            }
            let e = &ENTRIES[review.index];
            **text = format!(
                "ASSET-INSPEKTION  |  {}/{}  |  {}\n{}  ·  LOD {}  |  {}\n{}\n← / → Modelle    ↑ / ↓ Gruppen    1 / 2 / 3 Detailstufe\nWASD Drehen    Q / E Zoom    I Nahansicht / innen    R Übersicht    F9 zurück zum Spiel",
                review.index + 1,
                ENTRIES.len(),
                e.group,
                e.label,
                review.lod,
                e.paths[review.lod].unwrap_or("nicht vorhanden"),
                review.status
            );
        }
    }
}

// Deliberate opt-in QA only. Wait for actual instance proof (or timeout), keep
// each completed scene visible for a frame, and test LOD0 once in catalog order.
fn sweep_advance(time: Res<Time>, mut review: ResMut<Preview>) {
    if !review.active || !review.sweep || !review.complete || review.changed {
        return;
    }
    review.sweep_wait += time.delta_secs();
    if review.sweep_wait < 0.20 {
        return;
    }
    review.sweep_done += 1;
    if !review.success {
        review.sweep_failed += 1;
    }
    if review.sweep_done == ENTRIES.len() {
        info!(
            "COZY_ASSET_PREVIEW_SWEEP_DONE passed={} failed={} total={}",
            review.sweep_done - review.sweep_failed,
            review.sweep_failed,
            review.sweep_done
        );
        review.sweep = false;
        review.index = 0;
    } else {
        review.index += 1;
    }
    review.lod = 0;
    review.changed = true;
}
