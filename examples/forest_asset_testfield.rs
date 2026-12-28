//! E286: permanent development-only, deterministic, walkable original-asset field.
//! Playable asset lab with real configured tool and vehicle presentation, no procedural world or saves.
#[path = "../src/forest_planet/asset_testfield_shell.rs"]
mod asset_testfield_shell;
#[path = "../src/forest_planet/asset_testfield_snow.rs"]
mod asset_testfield_snow;
#[path = "../src/forest_planet/asset_testfield_vegetation.rs"]
mod asset_testfield_vegetation;
#[path = "../src/forest_planet/homebase_life.rs"]
mod homebase_life;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;

use asset_testfield_shell::{TestShellBaseRoot, TestShellRoot};
use asset_testfield_snow::TestFieldSnowConfig;
#[path = "../src/forest_planet/asset_testfield_collision.rs"]
mod asset_testfield_collision;
#[path = "../src/forest_planet/asset_testfield_fleet.rs"]
mod asset_testfield_fleet;
use asset_testfield_collision::{TestFieldCollision, TestFieldSolidRoot};
#[path = "../src/forest_planet/asset_testfield_tools.rs"]
mod asset_testfield_tools;
#[path = "../src/studio/cozy_hud/mod.rs"]
mod cozy_hud;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/tool_vfx/runtime.rs"]
mod tool_vfx;
use asset_testfield_fleet::{FleetInput, TestFieldFleet, TestFieldVehicle};
use asset_testfield_tools::{TestFieldToolCollider, TestFieldToolInput};
use asset_testfield_vegetation::TestVegetationRoot;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    gltf::GltfAssetLabel,
    input::{
        InputSystems,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow},
    world_serialization::{WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use serde::Deserialize;
use std::path::{Component as PathComponent, Path, PathBuf};

const EYE_M: f32 = 1.68;
const WARM_INK: Color = Color::srgb(0.13, 0.26, 0.25);
const PAPER: Color = Color::srgba(1.0, 0.94, 0.80, 0.94);

#[derive(Deserialize, Resource)]
struct Catalog {
    version: u32,
    asset_source_commit: String,
    entries: Vec<Entry>,
    zones: Vec<Zone>,
    ground_bounds: [f32; 4],
    spawn: [f32; 3],
    snow_center: [f32; 2],
    lake_center: [f32; 2],
}
#[derive(Deserialize)]
struct Entry {
    path: String,
    label: String,
    category: String,
    position: [f32; 3],
    yaw: f32,
    scale: f32,
    #[serde(default)]
    frost: Option<String>,
    vegetation: bool,
}
#[derive(Deserialize)]
struct Zone {
    label: String,
    center: [f32; 3],
}
impl Catalog {
    fn load(path: &Path, root: &Path) -> Result<Self, String> {
        let txt = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c: Self = toml::from_str(&txt).map_err(|e| format!("Katalog: {e}"))?;
        let [xmin, xmax, zmin, zmax] = c.ground_bounds;
        if c.version != 1
            || c.asset_source_commit.trim().is_empty()
            || c.entries.is_empty()
            || c.zones.is_empty()
            || !c.ground_bounds.iter().all(|v| v.is_finite())
            || xmax - xmin < 10.
            || zmax - zmin < 10.
            || xmax - xmin > 4000.
            || zmax - zmin > 4000.
            || !c.spawn.iter().all(|v| v.is_finite())
        {
            return Err("unvollständiger/ungültiger Asset-Feld-Katalog".into());
        }
        let contained = |x: f32, z: f32| x >= xmin && x <= xmax && z >= zmin && z <= zmax;
        if !contained(c.spawn[0], c.spawn[2])
            || !contained(c.snow_center[0], c.snow_center[1])
            || !contained(c.lake_center[0], c.lake_center[1])
        {
            return Err("Start oder Schmelzbereich außerhalb des Testfelds".into());
        }
        let real_path = |value: &str| {
            let p = Path::new(value);
            !p.is_absolute()
                && !value.contains('\\')
                && p.components()
                    .all(|x| matches!(x, PathComponent::Normal(_)))
                && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("glb"))
                && root.join(p).is_file()
        };
        for entry in &c.entries {
            if !real_path(&entry.path)
                || entry.frost.as_deref().is_some_and(|p| !real_path(p))
                || entry.position.iter().any(|v| !v.is_finite())
                || !entry.yaw.is_finite()
                || !(entry.scale.is_finite() && entry.scale > 0.)
                || !contained(entry.position[0], entry.position[2])
                || entry.label.trim().is_empty()
                || entry.category.trim().is_empty()
            {
                return Err(format!(
                    "ungültiges oder nicht gestagtes Original: {}",
                    entry.path
                ));
            }
        }
        if c.zones.iter().any(|z| {
            z.label.trim().is_empty()
                || z.center.iter().any(|v| !v.is_finite())
                || !contained(z.center[0], z.center[2])
        }) {
            return Err("ungültiger Abschnitt".into());
        }
        Ok(c)
    }
    fn expected_roots(&self) -> usize {
        self.entries.len() + self.entries.iter().filter(|e| e.frost.is_some()).count()
    }
}

#[derive(Resource)]
struct Inspector {
    captured: bool,
    flying: bool,
    yaw: f32,
    pitch: f32,
    zone: usize,
}
impl Default for Inspector {
    fn default() -> Self {
        Self {
            captured: false,
            flying: false,
            yaw: 0.,
            pitch: -0.07,
            zone: 0,
        }
    }
}
#[derive(Component)]
struct FieldCamera;
#[derive(Component)]
struct FieldAssetRoot;
#[derive(Component)]
struct FieldHud;

fn main() -> AppExit {
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_dir()
                .expect("Arbeitsverzeichnis")
                .join("runtime-assets")
        });
    let catalog_path = std::env::var_os("FOREST_TESTFIELD_CATALOG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("testfield-catalog.toml"));
    let c = Catalog::load(&catalog_path, &root)
        .expect("vollständiger E286-Katalog; keine Ersatzmodelle");
    println!(
        "E286_TESTFIELD_CATALOG source={} entries={} roots={} zones={}",
        c.asset_source_commit,
        c.entries.len(),
        c.expected_roots(),
        c.zones.len()
    );
    let snow = TestFieldSnowConfig {
        ground_center: Vec2::from_array(c.snow_center),
        ground_bounds: c.ground_bounds,
        lake_center: Vec2::from_array(c.lake_center),
    };
    let bounds = c.ground_bounds;
    let mut app = App::new();
    app.insert_resource(c)
        .insert_resource(snow)
        .init_resource::<Inspector>()
        .insert_resource(ClearColor(Color::srgb(0.64, 0.79, 0.87)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(1., 0.97, 0.93),
            brightness: 850.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet · Asset-Testfeld · E286".into(),
                        resolution: (1440, 900).into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(homebase_life::HomebaseLifePlugin)
        .add_systems(Startup, setup)
        .add_systems(PreUpdate, controls.after(InputSystems))
        .add_systems(Update, hud);
    asset_testfield_snow::install(&mut app);
    asset_testfield_collision::install(&mut app);
    asset_testfield_shell::install(&mut app);
    asset_testfield_vegetation::install(&mut app);
    asset_testfield_fleet::install(&mut app, &root, bounds)
        .expect("aktuelle Fahrzeugprofile und Gelenke");
    asset_testfield_tools::install(&mut app, root.clone())
        .expect("original equipment, hands and HUD");
    app.run()
}
fn glb(assets: &AssetServer, path: &str) -> WorldAssetRoot {
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned())))
}
fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    catalog: Res<Catalog>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let [xmin, xmax, zmin, zmax] = catalog.ground_bounds;
    let center = Vec3::new((xmin + xmax) * 0.5, -0.1, (zmin + zmax) * 0.5);
    commands.spawn((
        Name::new("Begehbares flaches Testfeld"),
        TestFieldToolCollider,
        Mesh3d(meshes.add(Cuboid::new(xmax - xmin, 0.2, zmax - zmin))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.39, 0.48, 0.42),
            perceptual_roughness: 0.94,
            ..default()
        })),
        Transform::from_translation(center),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 13500.,
            shadow_maps_enabled: true,
            ..default()
        },
        // Two bounded, nearby cascades keep all original distant rows from
        // filling the shadow budget while still showing contact shadows.
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.1,
            first_cascade_far_bound: 18.,
            maximum_distance: 75.,
            ..default()
        }
        .build(),
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.82, -0.62, 0.)),
    ));
    let initial = Vec3::from_array(catalog.spawn);
    commands.spawn((
        Camera3d::default(),
        FieldCamera,
        Transform::from_translation(initial).looking_to(Vec3::new(0., -0.07, 1.), Vec3::Y),
    ));
    for e in &catalog.entries {
        let transform = Transform::from_translation(Vec3::from_array(e.position))
            .with_rotation(Quat::from_rotation_y(e.yaw))
            .with_scale(Vec3::splat(e.scale));
        // Identity grouping only for exact base/frost siblings. The actual
        // Homebase stays direct and retains its own authored life transforms.
        if let Some(frost) = e.frost.as_deref() {
            let parent = commands
                .spawn((
                    Name::new(format!("{} · Originalpaar", e.label)),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id();
            let mut base = commands.spawn((
                Name::new(e.label.clone()),
                FieldAssetRoot,
                TestFieldToolCollider,
                TestShellBaseRoot,
                glb(&assets, &e.path),
                transform,
                ChildOf(parent),
            ));
            if solid_building(&e.path) {
                base.insert(TestFieldSolidRoot);
            }
            if let Some(vehicle) = TestFieldVehicle::from_path(&e.path) {
                base.insert(vehicle);
            }
            if e.vegetation {
                base.insert(TestVegetationRoot {
                    path: e.path.clone(),
                });
            }
            commands.spawn((
                Name::new(format!("{} · Schnee/Eis", e.label)),
                FieldAssetRoot,
                TestFieldToolCollider,
                TestShellRoot,
                glb(&assets, frost),
                transform,
                ChildOf(parent),
            ));
        } else {
            let mut base = commands.spawn((
                Name::new(e.label.clone()),
                FieldAssetRoot,
                TestFieldToolCollider,
                glb(&assets, &e.path),
                transform,
            ));
            if solid_building(&e.path) {
                base.insert(TestFieldSolidRoot);
            }
            if let Some(vehicle) = TestFieldVehicle::from_path(&e.path) {
                base.insert(vehicle);
            }
            if e.vegetation {
                base.insert(TestVegetationRoot {
                    path: e.path.clone(),
                });
            }
        }
    }
    let font = assets.load("fonts/FiraSans-Bold.ttf");
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14.),
                left: percent(35.),
                padding: UiRect::all(px(14.)),
                border_radius: BorderRadius::all(px(11.)),
                max_width: px(460.),
                ..default()
            },
            BackgroundColor(PAPER),
        ))
        .with_children(|p| {
            p.spawn((
                FieldHud,
                Text::new("ASSET-TESTFELD\nOriginalmodelle werden geladen …"),
                TextFont::from_font_size(15.).with_font(font.clone()),
                TextColor(WARM_INK),
            ));
        });
    commands.spawn((Node {position_type:PositionType::Absolute,bottom:px(12.),left:percent(29.),right:percent(29.),
        padding:UiRect::all(px(8.)),border_radius:BorderRadius::all(px(10.)),..default()},BackgroundColor(PAPER)))
        .with_children(|p| {p.spawn((Text::new("WASD · Shift · F: Inspektionsflug · E: Fahrzeug · Maus-Rad: Werkzeug · LMT: auftauen · R: Schnee zurücksetzen
Tab: Abschnitt · N: Feinschnee (Atem) · Pos1/Ende: Start/See · T: Fahrzeuge zurücksetzen · Esc: Maus frei"),
            TextFont::from_font_size(13.).with_font(font),TextColor(WARM_INK)));});
}

fn scroll_step(delta: f32) -> i32 {
    if !delta.is_finite() || delta.abs() < 0.01 {
        0
    } else if delta > 0. {
        1
    } else {
        -1
    }
}
fn solid_building(path: &str) -> bool {
    [
        "forest/claude/villages/haeuser/",
        "forest/claude/villages/nebengebaeude/",
        "forest/claude/infrastructure/base/",
        "forest/claude/infrastructure/hangar/",
        "forest/claude/infrastructure/workshop/",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix))
}
fn controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    catalog: Res<Catalog>,
    mut inspector: ResMut<Inspector>,
    mut camera: Single<&mut Transform, With<FieldCamera>>,
    mut tool: ResMut<TestFieldToolInput>,
    mut fleet: ResMut<TestFieldFleet>,
    collision: Res<TestFieldCollision>,
    mut vehicles: Query<(Entity, &mut Transform, &mut TestFieldVehicle), Without<FieldCamera>>,
) {
    let dt = time.delta_secs().clamp(0., 0.1);
    let last_eye = camera.translation;
    let captured_click =
        mouse.just_pressed(MouseButton::Left) && !inspector.captured && window.focused;
    if captured_click {
        inspector.captured = true;
        cursor.visible = false;
        cursor.grab_mode = CursorGrabMode::Locked;
    }
    if keys.just_pressed(KeyCode::Escape) || !window.focused {
        inspector.captured = false;
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
    if window.focused && !fleet.active() && keys.just_pressed(KeyCode::KeyF) {
        inspector.flying = !inspector.flying;
        if !inspector.flying {
            camera.translation.y = camera.translation.y.max(EYE_M);
        }
    }
    const DIGITS: [KeyCode; 9] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    let mut teleport = None;
    if window.focused {
        for (i, key) in DIGITS.into_iter().enumerate() {
            if keys.just_pressed(key) && i < catalog.zones.len() {
                teleport = Some(i);
            }
        }
        if keys.just_pressed(KeyCode::End) {
            teleport = Some(catalog.zones.len() - 1);
        }
        if keys.just_pressed(KeyCode::KeyN) {
            teleport = Some(catalog.zones.len() - 2);
        }
        if keys.just_pressed(KeyCode::Tab) {
            let backwards = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            teleport = Some(if backwards {
                (inspector.zone + catalog.zones.len() - 1) % catalog.zones.len()
            } else {
                (inspector.zone + 1) % catalog.zones.len()
            });
        }
    }
    let axis =
        |positive, negative| (keys.pressed(positive) as i32 - keys.pressed(negative) as i32) as f32;
    let vehicle_frame = asset_testfield_fleet::tick(
        &mut fleet,
        &mut vehicles,
        &mut camera,
        FleetInput {
            dt_s: dt,
            enabled: inspector.captured && window.focused,
            interact: window.focused && keys.just_pressed(KeyCode::KeyE),
            drive: axis(KeyCode::KeyW, KeyCode::KeyS),
            steer: axis(KeyCode::KeyD, KeyCode::KeyA),
            climb: axis(KeyCode::Space, KeyCode::ControlLeft),
            camera_delta: motion.delta,
            leave_for_teleport: teleport.is_some() || keys.just_pressed(KeyCode::Home),
            return_home: window.focused && keys.just_pressed(KeyCode::KeyT),
            ..default()
        },
    );
    if vehicle_frame.exited {
        inspector.yaw = 0.;
        inspector.pitch = -0.07;
        inspector.flying = false;
    }
    if let Some(i) = teleport {
        inspector.zone = i;
        camera.translation = if keys.just_pressed(KeyCode::KeyN) {
            Vec3::new(catalog.snow_center[0], EYE_M, catalog.snow_center[1] - 1.)
        } else {
            Vec3::from_array(catalog.zones[i].center)
        };
        camera.translation.y = camera.translation.y.max(EYE_M);
        inspector.yaw = 0.;
        inspector.pitch = if keys.just_pressed(KeyCode::KeyN) {
            -0.85
        } else {
            -0.07
        };
    }
    if window.focused && keys.just_pressed(KeyCode::Home) {
        camera.translation = Vec3::from_array(catalog.spawn);
        inspector.yaw = 0.;
        inspector.pitch = -0.07;
    }
    let jumped = teleport.is_some()
        || (window.focused && keys.just_pressed(KeyCode::Home))
        || vehicle_frame.exited;
    if jumped {
        camera.translation = collision.safe_teleport(last_eye, camera.translation);
    }
    let walk_from = camera.translation;
    if !vehicle_frame.camera_owned && inspector.captured && window.focused {
        inspector.yaw -= motion.delta.x * 0.0025;
        inspector.pitch = (inspector.pitch - motion.delta.y * 0.0025).clamp(-1.48, 1.48);
        let yaw = inspector.yaw;
        let flat = Vec3::new(yaw.sin(), 0., yaw.cos());
        let right = flat.cross(Vec3::Y);
        let dir = (flat
            * (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32) as f32
            + right
                * (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32) as f32)
            .normalize_or_zero();
        let speed = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            12.0
        } else {
            4.0
        };
        camera.translation += dir * speed * dt;
        if inspector.flying {
            let up = keys.pressed(KeyCode::Space) as i32;
            let down =
                (keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight)) as i32;
            camera.translation.y += (up - down) as f32 * speed * dt;
        }
    }
    let [xmin, xmax, zmin, zmax] = catalog.ground_bounds;
    if !vehicle_frame.camera_owned {
        camera.translation.x = camera.translation.x.clamp(xmin + 0.6, xmax - 0.6);
        camera.translation.z = camera.translation.z.clamp(zmin + 0.6, zmax - 0.6);
        camera.translation.y = camera
            .translation
            .y
            .clamp(if inspector.flying { 0.35 } else { EYE_M }, 48.);
    }
    if !vehicle_frame.camera_owned {
        camera.translation = if inspector.flying {
            collision.resolve(walk_from, camera.translation)
        } else {
            collision.resolve_walk(walk_from, camera.translation)
        };
    }
    let pos = camera.translation;
    if let Some((i, _)) = catalog.zones.iter().enumerate().min_by(|(_, a), (_, b)| {
        let d = |z: &Zone| Vec2::new(pos.x - z.center[0], pos.z - z.center[2]).length_squared();
        d(a).total_cmp(&d(b))
    }) {
        inspector.zone = i;
    }
    let direction = Vec3::new(
        inspector.yaw.sin() * inspector.pitch.cos(),
        inspector.pitch.sin(),
        inspector.yaw.cos() * inspector.pitch.cos(),
    );
    if !vehicle_frame.camera_owned {
        camera.rotation = Transform::IDENTITY.looking_to(direction, Vec3::Y).rotation;
    }
    *tool = TestFieldToolInput {
        eye: **camera,
        equipped: inspector.captured && window.focused && !vehicle_frame.camera_owned,
        held: inspector.captured
            && window.focused
            && mouse.pressed(MouseButton::Left)
            && !captured_click
            && !vehicle_frame.camera_owned,
        reset: window.focused && keys.just_pressed(KeyCode::KeyR),
        cycle: if window.focused && !vehicle_frame.camera_owned {
            scroll_step(scroll.delta.y)
        } else {
            0
        },
        dt_s: dt,
        viewport: Vec2::new(window.width(), window.height()),
        ..default()
    };
}
fn hud(
    catalog: Res<Catalog>,
    inspector: Res<Inspector>,
    fleet: Res<TestFieldFleet>,
    camera: Single<&Transform, With<FieldCamera>>,
    instances: Query<&WorldInstance, With<FieldAssetRoot>>,
    spawner: Res<WorldInstanceSpawner>,
    mut text: Single<&mut Text, With<FieldHud>>,
) {
    let pos = camera.translation;
    let horizontal = |p: [f32; 3]| Vec2::new(pos.x - p[0], pos.z - p[2]).length();
    let nearest = catalog
        .entries
        .iter()
        .min_by(|a, b| horizontal(a.position).total_cmp(&horizontal(b.position)));
    let zone = catalog
        .zones
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| horizontal(a.center).total_cmp(&horizontal(b.center)));
    let live = instances
        .iter()
        .filter(|i| spawner.instance_is_ready(***i))
        .count();
    let (z, label) = zone.map_or((0, "Testfeld"), |(i, z)| (i + 1, z.label.as_str()));
    let selected = nearest.map_or(String::new(), |v| {
        format!(
            "\nNächstes Original: {} · {} · {:.1} m",
            v.label,
            v.category,
            horizontal(v.position)
        )
    });
    **text = Text::new(format!(
        "ASSET-TESTFELD   ·   Abschnitt {z}/{}: {label}\n{} / {} Szenen bereit   ·   {}{selected}",
        catalog.zones.len(),
        live,
        catalog.expected_roots(),
        if fleet.active() {
            fleet.status()
        } else if inspector.flying {
            "Inspektionsflug".into()
        } else {
            "Zu Fuß".into()
        }
    ));
}

#[cfg(test)]
mod input_regression {
    use super::*;
    #[test]
    fn no_mouse_event_never_cycles_tools() {
        for _ in 0..10_000 {
            assert_eq!(scroll_step(0.), 0);
            assert_eq!(scroll_step(-0.), 0);
        }
        assert_eq!(scroll_step(f32::NAN), 0);
        assert_eq!(scroll_step(1.), 1);
        assert_eq!(scroll_step(-1.), -1);
    }
}
