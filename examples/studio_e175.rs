// E175 native interactive model/material inspector and reproducible headless walk.
#[path = "../src/studio/nature/mod.rs"]
mod nature;
#[path = "../src/studio/preview/mod.rs"]
mod preview;
#[path = "../src/models/early/trim_mips.rs"]
mod trim_mips;

use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetId, AssetPlugin, RenderAssetUsages},
    camera::{RenderTarget, primitives::Aabb},
    gltf::{GltfAssetLabel, GltfMaterialName},
    image::ImageLoaderSettings,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    mesh::VertexAttributeValues,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui::UiTargetCamera,
    window::{ExitCondition, WindowPlugin, WindowResolution},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use nature::{NatureLibrary, Palette};
use preview::{Catalog, Channel, Item, Kind, Orbit, ViewPreset};
use std::{collections::HashMap, path::PathBuf, time::Duration};

#[derive(Resource)]
struct Viewer {
    root: PathBuf,
    catalog: Catalog,
    nature: NatureLibrary,
    selected: usize,
    coarse: bool,
    orbit: Orbit,
    light: usize,
    channel: Channel,
    tangents: bool,
    hide_ui: bool,
    owner: Option<Entity>,
    generation: u64,
    pending: bool,
    expected: usize,
    ready: usize,
    fitted: bool,
    settle: u32,
    bounds: (Vec3, Vec3),
    scale: f32,
    error: Option<String>,
    changed: bool,
    screenshot: bool,
    proof: Option<Proof>,
    frame: u32,
    output: PathBuf,
    probe_image: Option<Handle<Image>>,
    tangent_samples: usize,
    size: (u32, u32),
    keep_orbit: bool,
    reference_floor: f32,
    ready_wait: u32,
}
#[derive(Clone)]
struct Step {
    name: String,
    key: Option<KeyCode>,
}
struct Proof {
    steps: Vec<Step>,
    stage: usize,
    initiated: bool,
    capture: bool,
    release: Option<KeyCode>,
    waited: u32,
}
#[derive(Resource, Default)]
struct MaterialVariants(HashMap<(AssetId<StandardMaterial>, Channel), Handle<StandardMaterial>>);
#[derive(Resource, Default)]
struct NatureTints(HashMap<(AssetId<StandardMaterial>, Palette), Handle<StandardMaterial>>);
#[derive(Component)]
struct Imported {
    generation: u64,
    palette: Palette,
}
#[derive(Component)]
struct SurfaceOriginal(Handle<StandardMaterial>);
#[derive(Component)]
struct OrbitCamera;
#[derive(Component)]
struct StudioLight(usize);
#[derive(Component)]
struct Floor;
#[derive(Component)]
struct RulerRoot;
#[derive(Component)]
struct Hud;
#[derive(Component)]
struct MainText;
#[derive(Component)]
struct StatusText;

fn args() -> Result<
    (
        PathBuf,
        Option<PathBuf>,
        Option<String>,
        Option<String>,
        (u32, u32),
        bool,
    ),
    String,
> {
    let mut iter = std::env::args().skip(1);
    let mut root = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .join("assets");
    let (mut proof, mut item, mut model) = (None, None, None);
    let mut size = (1440, 900);
    let mut glance = false;
    while let Some(a) = iter.next() {
        let v = || format!("Argument fehlt: {a}");
        match a.as_str() {
            "--glance" => glance = true,
            "--asset-root" => root = PathBuf::from(iter.next().ok_or_else(v)?),
            "--proof" => proof = Some(PathBuf::from(iter.next().ok_or_else(v)?)),
            "--entry" => item = Some(iter.next().ok_or_else(v)?),
            "--asset" => model = Some(iter.next().ok_or_else(v)?),
            "--size" => {
                let spec = iter.next().ok_or_else(v)?;
                let (w, h) = spec.split_once('x').ok_or("Format: WIDTHxHEIGHT")?;
                let w: u32 = w.parse().map_err(|_| "Ungültige Breite")?;
                let h: u32 = h.parse().map_err(|_| "Ungültige Höhe")?;
                if !(640..=3840).contains(&w) || !(480..=2160).contains(&h) {
                    return Err("Auflösung außerhalb 640×480 bis 3840×2160".into());
                }
                size = (w, h);
            }
            _ => {
                return Err(format!(
                    "Unbekannt: {a}; studio_e175 [--entry ID | --asset RELATIVE.glb] [--proof NEW_DIR] [--asset-root ASSETS]"
                ));
            }
        }
    }
    Ok((root, proof, item, model, size, glance))
}
fn proof_steps(c: &Catalog, selected: usize, single: bool, glance: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut push = |name: String, key| steps.push(Step { name, key });
    if single {
        let id = &c.items[selected].id;
        push(format!("{id}-hero"), None);
        if glance {
            if c.items[selected].lod.is_some() {
                push(format!("{id}-lod"), Some(KeyCode::KeyL));
            }
            return steps;
        }
        if c.items[selected].kind == Kind::Wear {
            for n in ["g", "b", "a"] {
                push(format!("{id}-{n}"), Some(KeyCode::KeyM));
            }
            return steps;
        }
        for (n, k) in [
            ("front", KeyCode::Digit1),
            ("rear", KeyCode::Digit2),
            ("side", KeyCode::Digit3),
            ("underside", KeyCode::Digit4),
            ("hero-restored", KeyCode::Digit5),
            ("grazing", KeyCode::KeyK),
            ("base", KeyCode::KeyM),
            ("normal", KeyCode::KeyM),
            ("ao", KeyCode::KeyM),
            ("roughness", KeyCode::KeyM),
            ("metallic", KeyCode::KeyM),
            ("emission", KeyCode::KeyM),
        ] {
            push(format!("{id}-{n}"), Some(k));
        }
        if c.items[selected].lod.is_some() {
            push(format!("{id}-before-lod"), Some(KeyCode::KeyM));
            push(format!("{id}-lod"), Some(KeyCode::KeyL))
        }
    } else {
        for offset in 0..c.items.len() {
            let i = &c.items[(selected + offset) % c.items.len()];
            push(
                format!("{}-hero", i.id),
                if offset == 0 {
                    None
                } else {
                    Some(KeyCode::KeyN)
                },
            );
            if i.id == "vehicle-g" {
                for (n, k) in [
                    ("front", KeyCode::Digit1),
                    ("rear", KeyCode::Digit2),
                    ("under", KeyCode::Digit4),
                    ("hero-restored", KeyCode::Digit5),
                    ("orbit-input", KeyCode::KeyD),
                    ("grazing", KeyCode::KeyK),
                    ("base", KeyCode::KeyM),
                    ("normal", KeyCode::KeyM),
                    ("ao", KeyCode::KeyM),
                    ("roughness", KeyCode::KeyM),
                    ("metallic", KeyCode::KeyM),
                    ("emission", KeyCode::KeyM),
                    ("beauty", KeyCode::KeyM),
                    ("tangents", KeyCode::KeyT),
                    ("lod", KeyCode::KeyL),
                ] {
                    push(format!("{}-{n}", i.id), Some(k));
                    if n == "orbit-input" {
                        for part in ["mouse-orbit", "mouse-pan", "wheel-zoom"] {
                            push(format!("{}-{part}", i.id), None);
                        }
                        push(format!("{}-fit", i.id), Some(KeyCode::KeyF));
                        push(format!("{}-fixed-angle", i.id), Some(KeyCode::Digit5));
                    }
                    if n == "tangents" {
                        push(format!("{}-before-lod", i.id), Some(KeyCode::KeyT));
                    }
                }
            }
            if i.id == "station-decals" {
                push("station-decals-grazing".into(), Some(KeyCode::KeyK));
            }
            if i.kind == Kind::Wear {
                for n in ["g", "b", "a"] {
                    push(format!("wear-{n}"), Some(KeyCode::KeyM));
                }
            }
        }
    }
    steps
}
fn main() -> AppExit {
    let (root, proof, entry, asset, size, glance) = match args() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return AppExit::error();
        }
    };
    let root = match root.canonicalize() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Assets: {e}");
            return AppExit::error();
        }
    };
    let nature = match NatureLibrary::load(&root) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("E168: {e}");
            return AppExit::error();
        }
    };
    let mut catalog = match Catalog::load(&root) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("E175: {e}");
            return AppExit::error();
        }
    };
    let single = entry.is_some() || asset.is_some();
    let selected = if let Some(source) = asset {
        if !preview::safe_asset_relative(&source)
            || !source.to_lowercase().ends_with(".glb")
            || !root.join(&source).is_file()
        {
            eprintln!(
                "E175: GLB fehlt oder Pfad unzulässig: {source} (relativ zu {})",
                root.display()
            );
            return AppExit::error();
        }
        catalog.items.push(Item {
            id: "candidate".into(),
            title: "Lokaler Exportkandidat".into(),
            kind: Kind::Model,
            source,
            lod: None,
            note: "E188 · eigener GLB-Pfad; keine Kopie".into(),
        });
        catalog.items.len() - 1
    } else if let Some(id) = entry {
        match catalog.items.iter().position(|i| i.id == id) {
            Some(i) => i,
            None => {
                eprintln!("E175: Katalogeintrag fehlt: {id}");
                return AppExit::error();
            }
        }
    } else {
        0
    };
    let headless = proof.is_some();
    let output = proof.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("eisplanet-studio-{}", std::process::id()))
    });
    if output.exists() || std::fs::create_dir_all(&output).is_err() {
        eprintln!(
            "E175: neuer Ausgabeordner erforderlich: {}",
            output.display()
        );
        return AppExit::error();
    }
    let proof = proof.map(|_| Proof {
        steps: proof_steps(&catalog, selected, single, glance),
        stage: 0,
        initiated: false,
        capture: false,
        release: None,
        waited: 0,
    });
    let viewer = Viewer {
        root: root.clone(),
        catalog,
        nature,
        selected,
        coarse: false,
        orbit: Orbit::default(),
        light: 0,
        channel: Channel::Beauty,
        tangents: false,
        hide_ui: false,
        owner: None,
        generation: 0,
        pending: true,
        expected: 0,
        ready: 0,
        fitted: false,
        settle: 0,
        bounds: (Vec3::ZERO, Vec3::ONE),
        scale: 1.,
        error: None,
        changed: true,
        screenshot: false,
        proof,
        frame: 0,
        output,
        probe_image: None,
        tangent_samples: 0,
        size,
        keep_orbit: false,
        reference_floor: 0.,
        ready_wait: 0,
    };
    let mut app = App::new();
    app.insert_resource(viewer)
        .init_resource::<MaterialVariants>()
        .init_resource::<NatureTints>()
        .insert_resource(ClearColor(Color::srgb(0.055, 0.10, 0.145)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.78, 0.89, 1.),
            brightness: 420.,
            ..default()
        });
    let plugins = DefaultPlugins.set(AssetPlugin {
        file_path: root.to_string_lossy().into_owned(),
        ..default()
    });
    if headless {
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1. / 60.,
        )));
    } else {
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "EISPLANET · Model Studio".into(),
                        resolution: WindowResolution::new(size.0, size.1),
                        ..default()
                    }),
                    ..default()
                })
                .disable::<bevy::audio::AudioPlugin>(),
        );
    }
    app.add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                proof_input,
                controls,
                rebuild,
                watch_assets,
                fit,
                channel_update,
                view_update,
                hud,
                tangent_lines,
                proof_capture,
            )
                .chain(),
        )
        .add_systems(Update, trim_mips::prepare)
        .run()
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut r: ResMut<Viewer>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mut camera = commands.spawn((Camera3d::default(), OrbitCamera, r.orbit.transform()));
    if r.proof.is_some() {
        let mut img =
            Image::new_target_texture(r.size.0, r.size.1, TextureFormat::Rgba8UnormSrgb, None);
        img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let h = images.add(img);
        camera.insert(RenderTarget::Image(h.clone().into()));
        r.probe_image = Some(h);
    }
    let camera = camera.id();
    let floor = mats.add(StandardMaterial {
        base_color: Color::srgb(0.072, 0.118, 0.16),
        perceptual_roughness: 0.91,
        ..default()
    });
    commands.spawn((
        Floor,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1., 1.))),
        MeshMaterial3d(floor),
        Visibility::Hidden,
        Transform::default(),
    ));
    for i in 0..3 {
        commands.spawn((
            StudioLight(i),
            DirectionalLight {
                shadow_maps_enabled: i == 0,
                ..default()
            },
            Transform::default(),
        ));
    }
    let title_font: Handle<Font> = server.load("fonts/FiraSans-Bold.ttf");
    let regular: Handle<Font> = server.load("fonts/FiraSans-Regular.ttf");
    let mono: Handle<Font> = server.load("fonts/FiraMono-Medium.ttf");
    let mut top = commands.spawn((
        Hud,
        UiTargetCamera(camera),
        Node {
            position_type: PositionType::Absolute,
            left: px(18),
            right: px(18),
            top: px(14),
            padding: UiRect::axes(px(18), px(9)),
            flex_direction: FlexDirection::Column,
            row_gap: px(5),
            ..default()
        },
        BackgroundColor(Color::srgba(0.021, 0.052, 0.080, 0.94)),
    ));
    top.with_children(|p| {
        p.spawn((
            Text::new("EISPLANET   /   STUDIO   175"),
            TextFont {
                font: title_font.clone().into(),
                font_size: bevy::text::FontSize::Px(20.),
                ..default()
            },
            TextColor(Color::srgb(0.40, 0.86, 0.96)),
        ));
        p.spawn((
            MainText,
            Text::new("Modell lädt …"),
            TextFont {
                font: regular.clone().into(),
                font_size: bevy::text::FontSize::Px(20.),
                ..default()
            },
            TextColor(Color::srgb(0.90, 0.96, 1.)),
        ));
    });
    let mut bottom = commands.spawn((
        Hud,
        UiTargetCamera(camera),
        Node {
            position_type: PositionType::Absolute,
            left: px(18),
            right: px(18),
            bottom: px(14),
            padding: UiRect::axes(px(18), px(10)),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..default()
        },
        BackgroundColor(Color::srgba(0.021, 0.052, 0.080, 0.94)),
    ));
    bottom.with_children(|p|{
        p.spawn((StatusText,Text::new("Laden"),TextFont{font:mono.into(),font_size:bevy::text::FontSize::Px(15.),..default()},TextColor(Color::srgb(1.,0.72,0.34))));
        p.spawn((Text::new("N/P  Katalog     L  Detail/LOD     M  Materialkanal     K  Licht     T  Tangenten     F  Einpassen     C  Screenshot     H  UI"),TextFont{font:regular.clone().into(),font_size:bevy::text::FontSize::Px(16.),..default()},TextColor(Color::srgb(0.80,0.91,0.96))));
        p.spawn((Text::new("LMB: Orbit   RMB: Schwenken   Rad: Zoom   A/D/W/S: Winkel   Z/X: Zoom   1–5: Front / Rückseite / Seite / Unterboden / 3/4"),TextFont{font:regular.into(),font_size:bevy::text::FontSize::Px(15.),..default()},TextColor(Color::srgb(0.67,0.77,0.84))));
    });
}
fn select(r: &mut Viewer, delta: isize) {
    r.selected = (r.selected as isize + delta).rem_euclid(r.catalog.items.len() as isize) as usize;
    r.coarse = false;
    r.keep_orbit = false;
    r.channel = if r.catalog.items[r.selected].kind == Kind::Wear {
        Channel::WearR
    } else {
        Channel::Beauty
    };
    r.light = 0;
    r.tangents = false;
    r.orbit.preset(ViewPreset::ThreeQuarter);
    r.pending = true;
}
fn controls(
    mut r: ResMut<Viewer>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
) {
    let k = |key| keys.just_pressed(key);
    if k(KeyCode::KeyN) {
        select(&mut r, 1)
    }
    if k(KeyCode::KeyP) {
        select(&mut r, -1)
    }
    if k(KeyCode::KeyL) {
        if r.catalog.items[r.selected].lod.is_some() {
            r.coarse = !r.coarse;
            r.keep_orbit = true;
            r.pending = true
        } else {
            r.error = Some("Für dieses Modell liegt keine eigene LOD-Datei vor.".into())
        }
    }
    if k(KeyCode::KeyM) {
        let list: &[Channel] = if r.catalog.items[r.selected].kind == Kind::Wear {
            &Channel::WEAR
        } else {
            &Channel::MODEL
        };
        let index = list.iter().position(|c| *c == r.channel).unwrap_or(0);
        r.channel = list[(index + 1) % list.len()];
        r.changed = true;
    }
    if k(KeyCode::KeyK) {
        r.light = (r.light + 1) % 3
    }
    if k(KeyCode::KeyT) {
        r.tangents = !r.tangents
    }
    if k(KeyCode::KeyH) {
        r.hide_ui = !r.hide_ui
    }
    if k(KeyCode::KeyC) {
        r.screenshot = true
    }
    if k(KeyCode::KeyF) && r.fitted {
        let (lo, hi) = r.bounds;
        r.orbit.fit(lo, hi)
    }
    for (key, p) in [
        (KeyCode::Digit1, ViewPreset::Front),
        (KeyCode::Digit2, ViewPreset::Rear),
        (KeyCode::Digit3, ViewPreset::Side),
        (KeyCode::Digit4, ViewPreset::Under),
        (KeyCode::Digit5, ViewPreset::ThreeQuarter),
    ] {
        if k(key) {
            r.orbit.preset(p)
        }
    }
    let dx = if k(KeyCode::KeyA) {
        -24.
    } else if k(KeyCode::KeyD) {
        24.
    } else {
        0.
    };
    let dy = if k(KeyCode::KeyW) {
        24.
    } else if k(KeyCode::KeyS) {
        -24.
    } else {
        0.
    };
    r.orbit.rotate(Vec2::new(dx, dy));
    if mouse.pressed(MouseButton::Left) {
        r.orbit.rotate(motion.delta)
    }
    if mouse.pressed(MouseButton::Right) {
        r.orbit.pan(motion.delta)
    }
    if k(KeyCode::KeyZ) {
        r.orbit.zoom(1.)
    }
    if k(KeyCode::KeyX) {
        r.orbit.zoom(-1.)
    }
    if scroll.delta.y != 0. {
        r.orbit.zoom(scroll.delta.y.clamp(-4., 4.))
    }
}
fn imported(
    event: On<WorldInstanceReady>,
    import: Query<&Imported>,
    mut r: ResMut<Viewer>,
    children: Query<&Children>,
    mesh: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialName>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
    mut tints: ResMut<NatureTints>,
) {
    let Ok(tag) = import.get(event.entity) else {
        return;
    };
    if tag.generation != r.generation {
        return;
    }
    for child in children.iter_descendants(event.entity) {
        let Ok((h, n)) = mesh.get(child) else {
            continue;
        };
        let mut original = h.0.clone();
        let foliage = n.is_some_and(|n| {
            let s = n.0.to_lowercase();
            s.contains("leaves") || s.contains("grass") || s.contains("reed")
        });
        if foliage && tag.palette != Palette::Native {
            let key = (h.0.id(), tag.palette);
            if let Some(cached) = tints.0.get(&key) {
                original = cached.clone();
            } else if let Some(m) = mats.get(h.0.id()) {
                let mut v = m.clone();
                let c = v.base_color.to_linear();
                let t = tag.palette.foliage_multiplier();
                v.base_color = Color::linear_rgba(
                    (c.red * t[0]).min(1.),
                    (c.green * t[1]).min(1.),
                    (c.blue * t[2]).min(1.),
                    c.alpha,
                );
                original = mats.add(v);
                tints.0.insert(key, original.clone());
            }
        }
        commands
            .entity(child)
            .insert((MeshMaterial3d(original.clone()), SurfaceOriginal(original)));
    }
    r.ready += 1;
}
fn map(server: &AssetServer, path: String, srgb: bool) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(move |s: &mut ImageLoaderSettings| s.is_srgb = srgb)
        .load(path)
}
fn rebuild(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut r: ResMut<Viewer>,
    mut cache: ResMut<MaterialVariants>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    rulers: Query<Entity, With<RulerRoot>>,
    mut tints: ResMut<NatureTints>,
) {
    if !r.pending {
        return;
    }
    r.pending = false;
    r.fitted = false;
    r.settle = 0;
    r.ready_wait = 0;
    r.error = None;
    r.changed = true;
    r.generation += 1;
    r.ready = 0;
    r.expected = 0;
    cache.0.clear();
    tints.0.clear();
    for e in &rulers {
        commands.entity(e).try_despawn();
    }
    if let Some(e) = r.owner.take() {
        commands.entity(e).try_despawn();
    }
    let item = r.catalog.items[r.selected].clone();
    if let Err(e) = item.check(&r.root, r.coarse) {
        r.error = Some(e.clone());
        eprintln!("{e}");
        return;
    }
    let parent = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    r.owner = Some(parent);
    match item.kind {
        Kind::Model => {
            let path = item.selected_path(r.coarse).to_owned();
            commands
                .spawn((
                    ChildOf(parent),
                    WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
                    Transform::default(),
                    Imported {
                        generation: r.generation,
                        palette: Palette::Native,
                    },
                ))
                .observe(imported);
            r.expected = 1;
        }
        Kind::Nature => match r.nature.instances(&item.source, 168) {
            Ok(items) => {
                r.expected = items.len();
                let group = r
                    .nature
                    .recipes
                    .groups
                    .iter()
                    .find(|g| g.id == item.source)
                    .unwrap();
                let tris: u32 = items.iter().map(|i| i.triangles).sum();
                let max_h = items.iter().map(|i| i.height_m).fold(0., f32::max);
                assert!(items.iter().all(|i| i.anchor == "Ground"
                    && !i.key.is_empty()
                    && !i.kind.is_empty()
                    && i.canopy_radius_m > 0.));
                println!(
                    "E175 E168 {}: {} anchors, {} source triangles, max {:.2}m",
                    group.title,
                    items.len(),
                    tris,
                    max_h
                );
                for i in items {
                    let t = i
                        .transform_on_surface(Vec3::new(i.offset_xz.x, 0., i.offset_xz.y), Vec3::Y);
                    commands
                        .spawn((
                            ChildOf(parent),
                            WorldAssetRoot(
                                server.load(GltfAssetLabel::Scene(0).from_asset(i.path)),
                            ),
                            t,
                            Imported {
                                generation: r.generation,
                                palette: i.palette,
                            },
                        ))
                        .observe(imported);
                }
            }
            Err(e) => {
                r.error = Some(e.clone());
                eprintln!("{e}");
            }
        },
        Kind::Trim | Kind::Wear => {
            let backing = mats.add(StandardMaterial {
                base_color: Color::srgb(0.22, 0.30, 0.37),
                metallic: 0.4,
                perceptual_roughness: 0.62,
                ..default()
            });
            commands.spawn((
                ChildOf(parent),
                Mesh3d(meshes.add(Cuboid::new(1.70, 1.70, 0.12))),
                MeshMaterial3d(backing.clone()),
                SurfaceOriginal(backing),
                Transform::from_xyz(0., 0.86, 0.),
            ));
            let base = if item.kind == Kind::Wear {
                r.channel = Channel::WearR;
                StandardMaterial {
                    base_color_texture: Some(map(&server, item.source, false)),
                    unlit: true,
                    ..default()
                }
            } else {
                let base = map(&server, format!("{}/base_color.png", item.source), true);
                let normal = map(&server, format!("{}/normal.png", item.source), false);
                let orm = map(&server, format!("{}/orm.png", item.source), false);
                StandardMaterial {
                    base_color_texture: Some(base),
                    normal_map_texture: Some(normal),
                    metallic_roughness_texture: Some(orm.clone()),
                    occlusion_texture: Some(orm),
                    metallic: 1.,
                    perceptual_roughness: 1.,
                    ..default()
                }
            };
            let h = mats.add(base);
            // The material sheet replaces a real front surface. Backing is
            // physically recessed; no two coplanar faces or decal depth layer.
            let mut plane: Mesh = Plane3d::default().mesh().size(1.60, 1.60).build();
            let _ = plane.generate_tangents();
            commands.spawn((
                ChildOf(parent),
                Mesh3d(meshes.add(plane)),
                MeshMaterial3d(h.clone()),
                SurfaceOriginal(h),
                Transform::from_xyz(0., 0.86, -0.063).with_rotation(
                    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
                        * Quat::from_rotation_y(std::f32::consts::PI),
                ),
            ));
            r.expected = 1;
            r.ready = 1;
        }
    }
}
fn watch_assets(
    server: Res<AssetServer>,
    q: Query<(&WorldAssetRoot, &Imported)>,
    mut r: ResMut<Viewer>,
) {
    if r.error.is_some() {
        return;
    }
    for (root, tag) in &q {
        if tag.generation != r.generation {
            continue;
        }
        let err = match server.get_load_state(root.0.id()) {
            Some(bevy::asset::LoadState::Failed(e)) => Some(e.to_string()),
            _ => match server.get_recursive_dependency_load_state(root.0.id()) {
                Some(bevy::asset::RecursiveDependencyLoadState::Failed(e)) => Some(e.to_string()),
                _ => None,
            },
        };
        if let Some(err) = err {
            let msg = format!(
                "Asset oder Abhängigkeit fehlt: {} — {err}",
                r.catalog.items[r.selected].selected_path(r.coarse)
            );
            eprintln!("{msg}");
            r.error = Some(msg);
            break;
        }
    }
}
fn fit(
    mut r: ResMut<Viewer>,
    children: Query<&Children>,
    bounds: Query<(&Aabb, &GlobalTransform), With<Mesh3d>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut floor: Query<(&mut Transform, &mut Visibility), With<Floor>>,
) {
    if r.fitted || r.owner.is_none() || r.expected == 0 || r.ready != r.expected {
        return;
    }
    r.ready_wait += 1;
    if r.ready_wait < 8 {
        return;
    }
    let root = r.owner.unwrap();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut n = 0;
    for e in children.iter_descendants(root) {
        let Ok((b, t)) = bounds.get(e) else { continue };
        let c = Vec3::from(b.center);
        let h = Vec3::from(b.half_extents);
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                for z in [-1., 1.] {
                    let p = t.transform_point(c + h * Vec3::new(x, y, z));
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        n += 1;
    }
    if n == 0 || !lo.is_finite() || !hi.is_finite() {
        return;
    }
    r.bounds = (lo, hi);
    if !r.keep_orbit {
        r.orbit.fit(lo, hi);
        if matches!(r.catalog.items[r.selected].kind, Kind::Trim | Kind::Wear) {
            r.orbit.distance *= 1.17;
        }
    }
    r.fitted = true;
    r.changed = true;
    r.settle = 0;
    let ground = if r.keep_orbit {
        r.reference_floor
    } else if r.catalog.items[r.selected].kind == Kind::Nature {
        0.
    } else {
        lo.y - 0.01 * r.orbit.radius.max(0.03)
    };
    r.reference_floor = ground;
    r.keep_orbit = false;
    let rad = r.orbit.radius;
    for (mut t, mut v) in &mut floor {
        *t = Transform::from_xyz((lo.x + hi.x) * 0.5, ground, (lo.z + hi.z) * 0.5)
            .with_scale(Vec3::new(rad * 9., 1., rad * 9.));
        *v = Visibility::Visible;
    }
    let metre = if rad < 0.7 {
        0.1
    } else if rad > 10. {
        5.
    } else {
        1.
    };
    r.scale = metre;
    let p = commands
        .spawn((
            RulerRoot,
            Transform::from_xyz(
                (lo.x + hi.x) * 0.5,
                ground + 0.009 * metre,
                lo.z - 0.18 * rad,
            ),
            Visibility::Inherited,
        ))
        .id();
    let a = mats.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.88, 0.70),
        ..default()
    });
    let b = mats.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.32, 0.40),
        ..default()
    });
    let shape = meshes.add(Cuboid::new(metre * 0.098, metre * 0.016, metre * 0.09));
    for n in 0..10 {
        commands.spawn((
            ChildOf(p),
            Mesh3d(shape.clone()),
            MeshMaterial3d(if n % 2 == 0 { a.clone() } else { b.clone() }),
            Transform::from_xyz((n as f32 - 4.5) * metre * 0.1, 0., 0.),
        ));
    }
    println!(
        "E175 ready {} coarse={} meshes={} dimensions {:?}",
        r.catalog.items[r.selected].id,
        r.coarse,
        n,
        hi - lo
    );
}
fn gray(v: f32) -> Color {
    Color::linear_rgb(v, v, v)
}
fn diagnostic(
    source: &StandardMaterial,
    ch: Channel,
    images: &mut Assets<Image>,
) -> Option<StandardMaterial> {
    let mut m = source.clone();
    if ch == Channel::Beauty {
        return Some(m);
    }
    m.unlit = true;
    m.normal_map_texture = None;
    m.occlusion_texture = None;
    m.metallic_roughness_texture = None;
    m.emissive_texture = None;
    m.emissive = LinearRgba::BLACK;
    m.metallic = 0.;
    m.perceptual_roughness = 1.;
    let fallback = match ch {
        Channel::Beauty => unreachable!(),
        Channel::Base => return Some(m),
        Channel::Normal => {
            m.base_color_texture = source.normal_map_texture.clone();
            Color::srgb(0.5, 0.5, 1.)
        }
        Channel::Occlusion | Channel::Roughness | Channel::Metallic => {
            let (tex, idx, value) = match ch {
                Channel::Occlusion => (source.occlusion_texture.as_ref(), 0, 1.),
                Channel::Roughness => (
                    source.metallic_roughness_texture.as_ref(),
                    1,
                    source.perceptual_roughness,
                ),
                _ => (
                    source.metallic_roughness_texture.as_ref(),
                    2,
                    source.metallic,
                ),
            };
            m.base_color_texture = if let Some(h) = tex {
                Some(images.add(preview::scalar_image(images.get(h.id())?, idx)?))
            } else {
                None
            };
            gray(value)
        }
        Channel::Emission => {
            m.base_color_texture = source.emissive_texture.clone();
            Color::LinearRgba(source.emissive)
        }
        Channel::WearR | Channel::WearG | Channel::WearB | Channel::WearA => {
            let idx = Channel::WEAR.iter().position(|&x| x == ch).unwrap();
            m.base_color_texture = if let Some(h) = source.base_color_texture.as_ref() {
                Some(images.add(preview::scalar_image(images.get(h.id())?, idx)?))
            } else {
                None
            };
            Color::WHITE
        }
    };
    m.base_color = if ch == Channel::Normal && m.base_color_texture.is_some() {
        Color::WHITE
    } else {
        fallback
    };
    // Alpha-cut nature keeps its source silhouette in RGB diagnostic views;
    // no opaque card is substituted for missing foliage normal/ORM data.
    if matches!(source.alpha_mode, AlphaMode::Mask(_) | AlphaMode::Blend) && ch != Channel::Base {
        if ch == Channel::Normal
            || ch == Channel::Occlusion
            || ch == Channel::Roughness
            || ch == Channel::Metallic
            || ch == Channel::Emission
        {
            // Use existing base alpha, without altering the source texture.
            // Full-channel texture display remains exact on opaque trim assets.
            if let Some(base) = source.base_color_texture.as_ref() {
                let src = images.get(base.id())?;
                let d = &src.texture_descriptor;
                let bytes = (d.size.width * d.size.height * 4) as usize;
                if !matches!(
                    d.format,
                    TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
                ) {
                    return None;
                }
                let mask = src.data.as_ref()?.get(..bytes)?.to_vec();
                let (w, h) = (d.size.width, d.size.height);
                let mut out = vec![0u8; bytes];
                let constant = m.base_color.to_srgba().to_u8_array();
                let mut selected = None;
                if let Some(t) = m.base_color_texture.as_ref() {
                    let img = images.get(t.id())?;
                    let d = &img.texture_descriptor;
                    if matches!(
                        d.format,
                        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
                    ) {
                        selected = Some((
                            d.size.width,
                            d.size.height,
                            img.data
                                .as_ref()?
                                .get(..(d.size.width * d.size.height * 4) as usize)?
                                .to_vec(),
                        ));
                    }
                }
                for y in 0..h {
                    for x in 0..w {
                        let i = ((y * w + x) * 4) as usize;
                        let c = if let Some((sw, sh, data)) = selected.as_ref() {
                            let j = (((y * sh / h) * sw + x * sw / w) * 4) as usize;
                            [data[j], data[j + 1], data[j + 2]]
                        } else {
                            [constant[0], constant[1], constant[2]]
                        };
                        out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], mask[i + 3]]);
                    }
                }
                let img = Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    bevy::render::render_resource::TextureDimension::D2,
                    out,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::default(),
                );
                m.base_color_texture = Some(images.add(img));
                m.base_color = Color::WHITE;
            }
        }
    }
    Some(m)
}
fn channel_update(
    mut r: ResMut<Viewer>,
    mut cache: ResMut<MaterialVariants>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut q: Query<(&SurfaceOriginal, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !r.fitted {
        return;
    }
    r.settle += 1;
    if !r.changed || r.settle < 15 {
        return;
    }
    let channel = r.channel;
    let mut pending = false;
    for (original, mut current) in &mut q {
        if channel == Channel::Beauty {
            current.0 = original.0.clone();
            continue;
        }
        let k = (original.0.id(), channel);
        if let Some(h) = cache.0.get(&k) {
            current.0 = h.clone();
            continue;
        }
        let Some(src) = mats.get(original.0.id()).cloned() else {
            pending = true;
            continue;
        };
        let Some(m) = diagnostic(&src, channel, &mut images) else {
            pending = true;
            continue;
        };
        let h = mats.add(m);
        cache.0.insert(k, h.clone());
        current.0 = h;
    }
    r.changed = pending;
    if pending && r.settle > 250 {
        r.error = Some(format!(
            "{}: Texturkanal nicht verfügbar/Format nicht RGBA8",
            channel.label()
        ));
    }
}
fn view_update(
    mut r: ResMut<Viewer>,
    mut camera: Query<(&mut Transform, &mut Projection), With<OrbitCamera>>,
    mut lights: Query<
        (&StudioLight, &mut DirectionalLight, &mut Transform),
        (Without<OrbitCamera>, Without<Floor>),
    >,
    mut geometry: Query<&mut Visibility, Or<(With<Floor>, With<RulerRoot>)>>,
    mut commands: Commands,
    mut rulers: Query<
        &mut Transform,
        (With<RulerRoot>, Without<OrbitCamera>, Without<StudioLight>),
    >,
) {
    for (mut t, mut p) in &mut camera {
        *t = r.orbit.transform();
        if let Projection::Perspective(lens) = p.as_mut() {
            lens.near = (r.orbit.radius * 0.004).max(0.0004);
            lens.far = (r.orbit.radius * 120.).max(20.);
        }
    }
    if r.fitted {
        let center = (r.bounds.0 + r.bounds.1) * 0.5;
        let a = r.orbit.yaw;
        let rad = r.orbit.radius;
        let near = Vec3::new(a.sin(), 0., a.cos());
        let right = Vec3::new(a.cos(), 0., -a.sin());
        for mut t in &mut rulers {
            let u = center + near * rad * 0.10 - right * rad * 0.98;
            *t = Transform::from_xyz(u.x, r.reference_floor + 0.013 * r.scale, u.z)
                .with_rotation(Quat::from_rotation_y(a));
        }
    }
    let rig = match r.light {
        0 => [
            (Vec3::new(-4., 6., -5.), 12000.),
            (Vec3::new(5., 3., 1.), 3500.),
            (Vec3::new(-1., 2., 6.), 6000.),
        ],
        1 => [
            (Vec3::new(-5., 0.75, -1.), 17000.),
            (Vec3::new(5., 2., 4.), 1800.),
            (Vec3::new(0., 3., 6.), 2500.),
        ],
        _ => [
            (Vec3::new(-1., 8., -2.), 6500.),
            (Vec3::new(4., 2., -3.), 1500.),
            (Vec3::new(-5., 3., 4.), 13000.),
        ],
    };
    for (i, mut light, mut t) in &mut lights {
        let (pos, power) = rig[i.0];
        light.illuminance = power;
        light.color = if i.0 == 0 {
            Color::srgb(1., 0.93, 0.83)
        } else {
            Color::srgb(0.71, 0.87, 1.)
        };
        *t = Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y);
    }
    for mut v in &mut geometry {
        *v = if r.fitted && r.orbit.pitch >= -0.05 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if r.screenshot {
        r.screenshot = false;
        let p = r.output.join(format!("interactive-{:07}.png", r.frame));
        if !p.exists() {
            let shot = if let Some(img) = r.probe_image.clone() {
                Screenshot::image(img)
            } else {
                Screenshot::primary_window()
            };
            commands.spawn(shot).observe(save_to_disk(p));
        }
    }
}
fn hud(
    r: Res<Viewer>,
    mut overlay: Query<&mut Visibility, With<Hud>>,
    mut a: Query<&mut Text, (With<MainText>, Without<StatusText>)>,
    mut b: Query<&mut Text, (With<StatusText>, Without<MainText>)>,
) {
    for mut v in &mut overlay {
        *v = if r.hide_ui {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }
    let item = &r.catalog.items[r.selected];
    let dimensions = r.bounds.1 - r.bounds.0;
    for mut text in &mut a {
        text.0 = format!(
            "{:02} / {:02}    {}    •    {}",
            r.selected + 1,
            r.catalog.items.len(),
            item.title,
            item.note
        );
    }
    let lod = if item.lod.is_none() {
        "Original (kein LOD)"
    } else if r.coarse {
        "LOD"
    } else {
        "Detail"
    };
    let rig = ["Studio", "Streiflicht", "Kühler Kontrast"][r.light];
    let status = if let Some(e) = &r.error {
        e.clone()
    } else if !r.fitted {
        format!("Asset lädt: {}", item.selected_path(r.coarse))
    } else {
        format!(
            "{} · {} · {} · {:.2} × {:.2} × {:.2} m · Skala {:.2} m · {}",
            lod,
            r.channel.label(),
            rig,
            dimensions.x,
            dimensions.y,
            dimensions.z,
            r.scale,
            if r.tangents {
                "Tangenten/N: an"
            } else {
                "Tangenten/N: aus"
            }
        )
    };
    for mut text in &mut b {
        text.0 = status.clone();
    }
}
fn tangent_lines(
    mut r: ResMut<Viewer>,
    mut gizmos: Gizmos,
    mesh_assets: Res<Assets<Mesh>>,
    q: Query<(&Mesh3d, &GlobalTransform), With<SurfaceOriginal>>,
) {
    r.tangent_samples = 0;
    if !r.tangents {
        return;
    }
    let len = (r.orbit.radius * 0.024).max(0.008);
    let mut count = 0;
    for (h, t) in &q {
        let Some(m) = mesh_assets.get(h.0.id()) else {
            continue;
        };
        let (
            Some(VertexAttributeValues::Float32x3(p)),
            Some(VertexAttributeValues::Float32x3(n)),
            Some(VertexAttributeValues::Float32x4(tan)),
        ) = (
            m.attribute(Mesh::ATTRIBUTE_POSITION),
            m.attribute(Mesh::ATTRIBUTE_NORMAL),
            m.attribute(Mesh::ATTRIBUTE_TANGENT),
        )
        else {
            continue;
        };
        let stride = (p.len() / 20).max(1);
        for i in (0..p.len()).step_by(stride) {
            if count >= 900 {
                break;
            }
            let point = t.transform_point(Vec3::from_array(p[i]));
            let tangent = t
                .affine()
                .transform_vector3(Vec3::new(tan[i][0], tan[i][1], tan[i][2]))
                .normalize_or_zero();
            let normal = Vec3::from(
                t.affine().matrix3.inverse().transpose() * bevy::math::Vec3A::from_array(n[i]),
            )
            .normalize_or_zero();
            gizmos.line(point, point + tangent * len, Color::srgb(1., 0.62, 0.18));
            gizmos.line(point, point + normal * len, Color::srgb(0.22, 0.95, 1.));
            count += 1;
        }
        if count >= 900 {
            break;
        }
    }
    r.tangent_samples = count;
}
fn proof_input(
    mut r: ResMut<Viewer>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
) {
    r.frame += 1;
    if let Some(proof) = r.proof.as_mut() {
        mouse.release(MouseButton::Left);
        mouse.release(MouseButton::Right);
        motion.delta = Vec2::ZERO;
        scroll.delta = Vec2::ZERO;
        if let Some(key) = proof.release.take() {
            keys.release(key);
        }
        if proof.stage >= proof.steps.len() {
            return;
        }
        if !proof.initiated {
            let name = &proof.steps[proof.stage].name;
            if name.ends_with("mouse-orbit") {
                mouse.press(MouseButton::Left);
                motion.delta = Vec2::new(86., 28.);
            } else if name.ends_with("mouse-pan") {
                mouse.press(MouseButton::Right);
                motion.delta = Vec2::new(40., -21.);
            } else if name.ends_with("wheel-zoom") {
                scroll.delta = Vec2::new(0., 2.);
            }
            if let Some(key) = proof.steps[proof.stage].key {
                keys.press(key);
                proof.release = Some(key);
            }
            proof.initiated = true;
            proof.waited = 0;
        }
    }
}
fn proof_capture(mut r: ResMut<Viewer>, mut commands: Commands, mut exit: MessageWriter<AppExit>) {
    if r.proof.is_none() {
        return;
    }
    let Some(img) = r.probe_image.clone() else {
        return;
    };
    let output = r.output.clone();
    let fitted = r.fitted;
    let changed = r.changed;
    let settled = r.settle;
    let error = r.error.clone();
    let state = format!(
        "{} {:?} yaw={:.6} pitch={:.6} distance={:.6} target={:?} coarse={} lights={} tangents={}",
        r.catalog.items[r.selected].id,
        r.channel,
        r.orbit.yaw,
        r.orbit.pitch,
        r.orbit.distance,
        r.orbit.target,
        r.coarse,
        r.light,
        r.tangent_samples
    );
    let p = r.proof.as_mut().unwrap();
    if p.stage >= p.steps.len() {
        println!("E175 native capture complete: {} frames", p.steps.len());
        exit.write(AppExit::Success);
        return;
    }
    p.waited += 1;
    if error.is_some() || p.waited > 1000 {
        eprintln!("E175 failed {}: {:?}", p.steps[p.stage].name, error);
        exit.write(AppExit::error());
        return;
    }
    let target = output.join(format!("{:02}-{}.png", p.stage, p.steps[p.stage].name));
    if !p.capture && fitted && !changed && settled >= 60 && p.waited >= 30 {
        println!("E175 capture {} | {}", p.steps[p.stage].name, state);
        commands
            .spawn(Screenshot::image(img))
            .observe(save_to_disk(target.clone()));
        p.capture = true;
    }
    if p.capture && target.metadata().is_ok_and(|m| m.len() > 1024) {
        p.stage += 1;
        p.initiated = false;
        p.capture = false;
    }
}
