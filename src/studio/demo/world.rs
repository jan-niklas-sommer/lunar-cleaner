//! Native E189 Studio-only showcase. All fixtures are local presentation inputs.
use super::super::{
    StudioInputs, heat_fx as heat,
    nature::{NatureLibrary, Palette},
    sky,
    tracks::{self, Contact, MarkStyle, TrackCursor, TrackPool},
    visor, weather_fx,
};
use super::{DemoCamera, DemoPanel, DemoScene, DemoSet, DemoState, DemoSun, DemoWorldFeed};
use bevy::{
    asset::{AssetId, RenderAssetUsages},
    camera::{
        Exposure, Hdr, PerspectiveProjection,
        visibility::{NoFrustumCulling, RenderLayers},
    },
    core_pipeline::tonemapping::Tonemapping,
    gltf::{GltfAssetLabel, GltfMaterialName},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfigBuilder, NotShadowCaster, VolumetricLight},
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::view::{ColorGrading, ColorGradingGlobal},
    ui::IsDefaultUiCamera,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use std::collections::HashMap;
const WORLD: usize = 7;
const R: f32 = 320.;
const N: u32 = 221;
const MIN: f32 = -55.;
const STEP: f32 = 0.5;
const BENCH: Vec3 = Vec3::new(3.2, 0., 0.4);
const FOREST_ANCHOR: Vec2 = Vec2::new(-8.7, 9.5);

pub struct WorldDemoPlugin;
impl Plugin for WorldDemoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fixture>()
            .init_resource::<GlobalAmbientLight>()
            .add_systems(Startup, setup_camera)
            .add_systems(
                Update,
                (load_scene, world_step).chain().in_set(DemoSet::World),
            );
    }
}
#[derive(Component)]
struct DemoModel {
    generation: u64,
    palette: Palette,
}
#[derive(Resource)]
struct Fixture {
    scene: Option<DemoScene>,
    generation: u64,
    root: Option<Entity>,
    models_ready: usize,
    models_expected: usize,
    nature: Option<NatureLibrary>,
    mesh_handles: Vec<Handle<Mesh>>,
    mats: Vec<Handle<StandardMaterial>>,
    palette: HashMap<(AssetId<StandardMaterial>, Palette), Handle<StandardMaterial>>,
    track_mesh: Option<Handle<Mesh>>,
    track_entity: Option<Entity>,
    vehicle: Option<Entity>,
    robot: Option<Entity>,
    pool: TrackPool,
    cursors: [TrackCursor; 4],
    contacts: Vec<Contact>,
    air_marks: usize,
    age: f32,
    seeded: bool,
    track_active: bool,
    track_revision: u64,
    heat_serial: u64,
    last_heat: f32,
}
impl Default for Fixture {
    fn default() -> Self {
        Self {
            scene: None,
            generation: 0,
            root: None,
            models_ready: 0,
            models_expected: 0,
            nature: NatureLibrary::load(
                &std::env::current_dir().unwrap_or_default().join("assets"),
            )
            .ok(),
            mesh_handles: vec![],
            mats: vec![],
            palette: HashMap::new(),
            track_mesh: None,
            track_entity: None,
            vehicle: None,
            robot: None,
            pool: TrackPool::new(384).unwrap(),
            cursors: std::array::from_fn(|_| TrackCursor::new(0.265, 1.5).unwrap()),
            contacts: vec![],
            air_marks: 0,
            age: 0.,
            seeded: false,
            track_active: false,
            track_revision: 0,
            heat_serial: 0,
            last_heat: -1.,
        }
    }
}
fn setup_camera(mut c: Commands) {
    c.spawn((
        DemoSun,
        DirectionalLight {
            illuminance: 9400.,
            color: Color::srgb(1., 0.94, 0.84),
            shadow_maps_enabled: true,
            ..default()
        },
        VolumetricLight,
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 8.,
            maximum_distance: 80.,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_xyz(-12., 16., 7.).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::from_layers(&[0, WORLD]),
    ));
    c.spawn((
        DemoCamera,
        Camera3d::default(),
        Camera {
            order: 1,
            ..default()
        },
        IsDefaultUiCamera,
        Hdr,
        Tonemapping::AgX,
        ColorGrading {
            global: ColorGradingGlobal {
                post_saturation: 1.13,
                ..default()
            },
            ..default()
        },
        Exposure { ev100: 10.8 },
        Projection::Perspective(PerspectiveProjection {
            fov: 58f32.to_radians(),
            near: 0.06,
            far: 900.,
            ..default()
        }),
        camera_pose(DemoScene::Ice),
        RenderLayers::from_layers(&[0, WORLD, sky::SKY_LAYER, weather_fx::WEATHER_LAYER]),
    ));
}
fn camera_pose(scene: DemoScene) -> Transform {
    match scene {
        DemoScene::Ice => {
            Transform::from_xyz(7., 4.4, 13.).looking_at(Vec3::new(0., 0.7, -8.), Vec3::Y)
        }
        DemoScene::Forest => {
            Transform::from_xyz(-4.3, 5.9, 17.4).looking_at(Vec3::new(-0.2, 1.1, -10.), Vec3::Y)
        }
        DemoScene::Hangar => {
            Transform::from_xyz(5.8, 3.8, 6.6).looking_at(Vec3::new(-1., 1.3, -4.7), Vec3::Y)
        }
    }
}
fn ice_height(x: f32, z: f32) -> f32 {
    (R * R - x * x - z * z).max(0.).sqrt() - R
        + 0.065 * (x * 0.8 + z * 0.52).sin()
        + 0.045 * (z * 0.71 - x * 0.36).cos()
}
fn ice_normal(x: f32, z: f32) -> Vec3 {
    Vec3::new(
        ice_height(x - 0.02, z) - ice_height(x + 0.02, z),
        0.04,
        ice_height(x, z - 0.02) - ice_height(x, z + 0.02),
    )
    .normalize()
}
fn snow_cell(x: f32, z: f32) -> bool {
    // An exposed blue ice ribbon is geometry/material partition, never a hidden mask.
    (x + 12. + 2.6 * (z * 0.17).sin()).abs() > 2.2
}
fn ice_grid(x: f32, z: f32) -> Option<(f32, Vec3, bool)> {
    if !(MIN..-MIN).contains(&x) || !(MIN..-MIN).contains(&z) {
        return None;
    }
    let ax = MIN + ((x - MIN) / STEP).floor() * STEP;
    let az = MIN + ((z - MIN) / STEP).floor() * STEP;
    let u = (x - ax) / STEP;
    let v = (z - az) / STEP;
    let h00 = ice_height(ax, az);
    let h10 = ice_height(ax + STEP, az);
    let h01 = ice_height(ax, az + STEP);
    let h11 = ice_height(ax + STEP, az + STEP);
    let y = if u + v <= 1. {
        h00 + (h10 - h00) * u + (h01 - h00) * v
    } else {
        h11 + (h01 - h11) * (1. - u) + (h10 - h11) * (1. - v)
    };
    Some((
        y,
        ice_normal(x, z),
        snow_cell(ax + STEP * 0.5, az + STEP * 0.5),
    ))
}
fn snow_contact(x: f32, z: f32) -> Option<Contact> {
    let (y, normal, is_snow) = ice_grid(x, z)?;
    is_snow.then_some(Contact {
        position: Vec3::new(x, y, z),
        normal,
        surface: 1,
    })
}
pub fn ground_height(scene: DemoScene, x: f32, z: f32) -> f32 {
    match scene {
        DemoScene::Ice => ice_grid(x, z)
            .map(|p| p.0)
            .unwrap_or_else(|| ice_height(x, z)),
        DemoScene::Forest => ground(x, z).max(0.015),
        DemoScene::Hangar => 0.,
    }
}
pub fn photo_clearance(scene: DemoScene, p: Vec3) -> bool {
    if !p.is_finite() || p.y - ground_height(scene, p.x, p.z) < 0.32 {
        return false;
    }
    match scene {
        DemoScene::Ice => p.x.abs() < 54.5 && p.z.abs() < 54.5,
        DemoScene::Forest => p.x.abs() < 51.5 && (-66.5..46.5).contains(&p.z),
        DemoScene::Hangar => p.x.abs() < 8.35 && p.z.abs() < 7.55 && p.y < 4.02,
    }
}
fn ice_mesh(snow: bool) -> Mesh {
    let (mut pos, mut normals, mut uv, mut cols, mut idx) =
        (vec![], vec![], vec![], vec![], vec![]);
    for j in 0..N {
        for i in 0..N {
            let x = MIN + i as f32 * STEP;
            let z = MIN + j as f32 * STEP;
            pos.push([x, ice_height(x, z), z]);
            normals.push(ice_normal(x, z).to_array());
            uv.push([x / 8., z / 8.]);
            let v =
                (0.50 + 0.20 * (x * 0.53 + z * 0.43).sin() + 0.16 * (x * 1.27 - z * 0.84).cos())
                    .clamp(0., 1.);
            cols.push(if snow {
                [0.66 + 0.14 * v, 0.77 + 0.12 * v, 0.86 + 0.10 * v, 1.]
            } else {
                [0.86, 0.98, 1., 1.]
            });
            if i + 1 < N && j + 1 < N && snow_cell(x + STEP * 0.5, z + STEP * 0.5) == snow {
                let a = j * N + i;
                idx.extend([a, a + N, a + 1, a + 1, a + N, a + N + 1]);
            }
        }
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, cols)
    .with_inserted_indices(Indices::U32(idx));
    if !snow {
        let _ = m.generate_tangents();
    }
    m
}
fn material(
    f: &mut Fixture,
    mats: &mut Assets<StandardMaterial>,
    mat: StandardMaterial,
) -> Handle<StandardMaterial> {
    let h = mats.add(mat);
    f.mats.push(h.clone());
    h
}
fn mesh(
    c: &mut Commands,
    f: &mut Fixture,
    meshes: &mut Assets<Mesh>,
    m: Mesh,
    mat: Handle<StandardMaterial>,
    t: Transform,
) -> Entity {
    let h = meshes.add(m);
    f.mesh_handles.push(h.clone());
    c.spawn((
        Mesh3d(h),
        MeshMaterial3d(mat),
        t,
        ChildOf(f.root.unwrap()),
        RenderLayers::layer(WORLD),
    ))
    .id()
}
fn solid(
    f: &mut Fixture,
    mats: &mut Assets<StandardMaterial>,
    color: Color,
    metal: f32,
    rough: f32,
) -> Handle<StandardMaterial> {
    material(
        f,
        mats,
        StandardMaterial {
            base_color: color,
            metallic: metal,
            perceptual_roughness: rough,
            ..default()
        },
    )
}
fn block(
    c: &mut Commands,
    f: &mut Fixture,
    m: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    center: Vec3,
    size: Vec3,
) {
    mesh(
        c,
        f,
        m,
        Cuboid::new(size.x, size.y, size.z).into(),
        mat.clone(),
        Transform::from_translation(center),
    );
}
fn asset(
    c: &mut Commands,
    f: &mut Fixture,
    s: &AssetServer,
    path: &str,
    t: Transform,
    palette: Palette,
    parent: Option<Entity>,
) -> Entity {
    f.models_expected += 1;
    c.spawn((
        DemoModel {
            generation: f.generation,
            palette,
        },
        WorldAssetRoot(s.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned()))),
        t,
        RenderLayers::layer(WORLD),
        ChildOf(parent.unwrap_or(f.root.unwrap())),
    ))
    .observe(model_ready)
    .id()
}
fn model_ready(
    event: On<WorldInstanceReady>,
    roots: Query<&DemoModel>,
    children: Query<&Children>,
    named: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut f: ResMut<Fixture>,
    mut c: Commands,
) {
    let Ok(p) = roots.get(event.entity) else {
        return;
    };
    if p.generation != f.generation {
        return;
    }
    f.models_ready += 1;
    for child in children.iter_descendants(event.entity) {
        c.entity(child).insert(RenderLayers::layer(WORLD));
        // Embedded GLB lights/cameras are not needed: the Studio owns the single camera and lighting rig.
        c.entity(child)
            .remove::<(Camera, Camera3d, DirectionalLight, PointLight, SpotLight)>();
        let Ok((name, mat)) = named.get(child) else {
            continue;
        };
        let low = name.0.to_lowercase();
        if p.palette == Palette::Native
            || !(low.contains("leaves")
                || low.contains("grass")
                || low.contains("reed")
                || low.contains("dry_tuft"))
        {
            continue;
        }
        let key = (mat.0.id(), p.palette);
        let h = if let Some(h) = f.palette.get(&key) {
            h.clone()
        } else {
            let Some(base) = mats.get(mat.0.id()) else {
                continue;
            };
            let mut v = base.clone();
            let b = v.base_color.to_linear();
            let t = p.palette.foliage_multiplier();
            v.base_color = Color::linear_rgba(
                (b.red * t[0]).min(1.),
                (b.green * t[1]).min(1.),
                (b.blue * t[2]).min(1.),
                b.alpha,
            );
            let h = mats.add(v);
            f.mats.push(h.clone());
            f.palette.insert(key, h.clone());
            h
        };
        c.entity(child).insert(MeshMaterial3d(h));
    }
}

fn coast(z: f32) -> f32 {
    6.5 + 2.6 * (z * 0.17).sin() + 0.7 * (z * 0.58).cos()
}
fn ground(x: f32, z: f32) -> f32 {
    let d = coast(z) - x;
    if d < 0. {
        -0.18 - (0.27 * (-d)).min(3.)
    } else {
        let t = (d / 5.).clamp(0., 1.);
        -0.12
            + t * (0.66
                + 0.20 * (x * 0.59 + z * 0.32).sin()
                + 0.15 * (z * 0.62 - x * 0.32).cos()
                + 1.3 * ((-x - 6.) / 18.).clamp(0., 1.)
                + 2.4 * ((-z - 9.) / 27.).clamp(0., 1.))
    }
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn surface(water: bool) -> Mesh {
    let n = if water { 201u32 } else { 151u32 };
    let mut pos = vec![];
    let mut nor = vec![];
    let mut col = vec![];
    let mut idx = vec![];
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 / (n - 1) as f32 - 0.5) * if water { 760. } else { 105. };
            let z = (j as f32 / (n - 1) as f32 - 0.5) * if water { 760. } else { 115. } - 10.;
            let d = coast(z) - x;
            let y = if water { 0.015 } else { ground(x, z) };
            let v = (0.5
                + 0.21 * (x * 0.57 + z * 0.41).sin()
                + 0.17 * (x * 0.39 - z * 0.77).cos()
                + 0.055 * (x * 6.37 - z * 5.22).sin())
            .clamp(0., 1.);
            let rgb = if water {
                mix(
                    mix(
                        [0.010, 0.26, 0.45],
                        [0.014, 0.49, 0.58],
                        (1. + d / 11.).clamp(0., 1.),
                    ),
                    [0.028, 0.43, 0.55],
                    v * 0.10,
                )
            } else {
                let lush = mix([0.027, 0.145, 0.035], [0.10, 0.34, 0.077], v);
                let sand = mix([0.38, 0.29, 0.145], [0.58, 0.45, 0.24], v);
                mix(sand, lush, ((d - 0.35) / 3.2).clamp(0., 1.))
            };
            let normal = if water {
                Vec3::Y
            } else {
                Vec3::new(
                    ground(x - 0.04, z) - ground(x + 0.04, z),
                    0.08,
                    ground(x, z - 0.04) - ground(x, z + 0.04),
                )
                .normalize()
            };
            pos.push([x, y, z]);
            nor.push(normal.to_array());
            col.push([rgb[0], rgb[1], rgb[2], 1.]);
            if i + 1 < n && j + 1 < n {
                let a = j * n + i;
                idx.extend([a, a + n, a + 1, a + 1, a + n, a + n + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}
fn waterline(z: f32) -> f32 {
    let (mut a, mut b) = (coast(z) - 5., coast(z) + 1.);
    for _ in 0..14 {
        let m = (a + b) * 0.5;
        if ground(m, z) > 0.015 { a = m } else { b = m }
    }
    (a + b) * 0.5
}
fn foam_mesh() -> Mesh {
    let mut positions = vec![];
    let mut normals = vec![];
    let mut colors = vec![];
    let mut indices = vec![];
    for i in 0..24u32 {
        let z0 = 14. - i as f32 * 2.7;
        let len = 1.5 + 0.85 * (i as f32 * 0.92).sin().abs();
        let offset = 0.25 + 0.62 * (i as f32 * 1.41).sin().abs();
        let base = positions.len() as u32;
        for k in 0..=16 {
            let t = k as f32 / 16.;
            let z = z0 + t * len;
            let x = waterline(z) + offset + 0.08 * (t * std::f32::consts::TAU).sin();
            let width = 0.10 * (t * std::f32::consts::PI).sin().max(0.025);
            let y = 0.048;
            positions.extend([[x - width, y, z], [x + width, y, z]]);
            normals.extend([[0., 1., 0.]; 2]);
            colors.extend([[0.38, 0.76, 0.79, 1.], [0.68, 0.93, 0.92, 1.]]);
            if k < 16 {
                let a = base + k * 2;
                indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn pose_on(scene: DemoScene, x: f32, z: f32, rot: f32, scale: f32) -> Transform {
    Transform::from_xyz(x, ground_height(scene, x, z), z)
        .with_rotation(Quat::from_rotation_y(rot))
        .with_scale(Vec3::splat(scale))
}
fn load_tex(s: &AssetServer, path: &'static str, srgb: bool, repeat: bool) -> Handle<Image> {
    s.load_builder()
        .with_settings(move |set: &mut ImageLoaderSettings| {
            set.is_srgb = srgb;
            set.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: if repeat {
                    ImageAddressMode::Repeat
                } else {
                    ImageAddressMode::ClampToEdge
                },
                address_mode_v: if repeat && !path.starts_with("materials/trims/") {
                    ImageAddressMode::Repeat
                } else {
                    ImageAddressMode::ClampToEdge
                },
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(path)
}
/// Keep a valid vertex layout for Bevy while the presentation pool is empty.
/// This triangle has zero area, zero alpha and its entity remains hidden.
/// It is not a pool sample, and never enters the track metrics.
fn track_visual_mesh(pool: &TrackPool) -> Mesh {
    if pool.stats().active != 0 {
        return pool.mesh();
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 0., 0.]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0., 0., 0., 0.]; 3])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

fn build_ice(
    c: &mut Commands,
    f: &mut Fixture,
    s: &AssetServer,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let snow = solid(f, mats, Color::WHITE, 0., 0.91);
    let ice = material(
        f,
        mats,
        StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(load_tex(s, "nature/textures/ice_color.ktx2", true, true)),
            normal_map_texture: Some(load_tex(s, "nature/textures/ice_normal.ktx2", false, true)),
            metallic_roughness_texture: Some(load_tex(
                s,
                "nature/textures/ice_metallic_roughness.ktx2",
                false,
                true,
            )),
            metallic: 0.1,
            perceptual_roughness: 0.81,
            ..default()
        },
    );
    mesh(c, f, meshes, ice_mesh(true), snow, Transform::IDENTITY);
    mesh(c, f, meshes, ice_mesh(false), ice, Transform::IDENTITY);
    let tm = material(f, mats, tracks::material());
    let th = meshes.add(track_visual_mesh(&f.pool));
    f.mesh_handles.push(th.clone());
    f.track_mesh = Some(th.clone());
    f.track_entity = Some(
        c.spawn((
            Mesh3d(th),
            MeshMaterial3d(tm),
            Transform::IDENTITY,
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
            ChildOf(f.root.unwrap()),
            NotShadowCaster,
            NoFrustumCulling,
        ))
        .id(),
    );
    for (path, x, z, rot, scale) in [
        ("models/terrain/ridge.glb", -25., -35., 0.1, 1.3),
        ("models/terrain/twin.glb", 17., -32., 0.6, 1.35),
        ("models/terrain/crescent.glb", -39., -25., 1.4, 1.25),
        ("models/terrain/basalt_cluster.glb", 7.5, -11., 0.45, 0.65),
        ("models/terrain/basalt_cluster.glb", -10., -17., 2.2, 0.88),
        ("models/player/host.glb", -1.7, 4.0, 0.62, 1.),
        ("models/supply/speicher.glb", 12., -8., 0.2, 0.8),
    ] {
        asset(
            c,
            f,
            s,
            path,
            pose_on(DemoScene::Ice, x, z, rot, scale),
            Palette::Native,
            None,
        );
    }
    f.robot = Some(asset(
        c,
        f,
        s,
        "models/bots/kleiner_roboter.glb",
        pose_on(DemoScene::Ice, -4., -5., 0.65, 1.),
        Palette::Native,
        None,
    ));
    let car = asset(
        c,
        f,
        s,
        "models/transport/g_klasse.glb",
        Transform::IDENTITY,
        Palette::Native,
        None,
    );
    f.vehicle = Some(car);
    asset(
        c,
        f,
        s,
        "models/player/host_seated.glb",
        Transform::from_xyz(-0.34, 1.26, -0.25),
        Palette::Native,
        Some(car),
    );
}
fn build_forest(
    c: &mut Commands,
    f: &mut Fixture,
    s: &AssetServer,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let terrain = solid(f, mats, Color::WHITE, 0., 0.91);
    let water = solid(f, mats, Color::srgb(0.90, 0.98, 1.), 0.04, 0.44);
    let glint = material(
        f,
        mats,
        StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            ..default()
        },
    );
    mesh(c, f, meshes, surface(false), terrain, Transform::IDENTITY);
    mesh(c, f, meshes, surface(true), water, Transform::IDENTITY);
    mesh(c, f, meshes, foam_mesh(), glint, Transform::IDENTITY);
    for (group, center, seed) in [
        ("forest_clearing", Vec2::new(-8., -3.), 813),
        ("rocky_coast", Vec2::new(0., -29.), 278),
    ] {
        let Some(lib) = f.nature.as_ref() else {
            warn!("E189 missing E168 NatureLibrary; group unavailable");
            break;
        };
        let Ok(items) = lib.instances(group, seed) else {
            warn!("E189 missing nature group {}", group);
            continue;
        };
        for item in items {
            let p = center + item.offset_xz;
            let y = ground(p.x, p.y);
            if y < 0.24 {
                continue;
            }
            asset(
                c,
                f,
                s,
                &item.path,
                item.transform_on_surface(Vec3::new(p.x, y, p.y), Vec3::Y),
                item.palette,
                None,
            );
        }
    }
    // Same accepted landscape staging and actual GLBs as the independent E183 proof.
    for (path, x, z, scale) in [
        ("nature/models/stone_cluster.glb", 4.1, 6.1, 1.1),
        ("nature/models/bush_flowering.glb", -5.7, 9.3, 1.5),
        ("nature/models/pine_b.glb", -12.5, 12.4, 1.22),
        ("nature/models/stone_tall.glb", -4.9, -41., 2.2),
        ("nature/models/stone_cluster.glb", 1.1, -43., 3.1),
        ("models/transport/g_klasse.glb", -2.7, -2.5, 0.92),
        ("nature/models/bush_flowering.glb", -6.2, 6.1, 1.4),
        ("nature/models/bush_flowering.glb", 0.9, 10.8, 1.12),
        (
            "nature/models/pine_b.glb",
            FOREST_ANCHOR.x,
            FOREST_ANCHOR.y,
            1.5,
        ),
        ("nature/models/pine_b.glb", -25., -17., 1.5),
        ("nature/models/pine_a.glb", -29., -22., 1.3),
        ("nature/models/birch_b.glb", -32., -25., 1.2),
        ("nature/models/pine_b.glb", -36., -18., 1.7),
        ("nature/models/pine_a.glb", -41., -31., 1.4),
        ("nature/models/pine_b.glb", -18., -35., 1.8),
        ("nature/models/birch_b.glb", -12., -41., 1.3),
    ] {
        asset(
            c,
            f,
            s,
            path,
            pose_on(DemoScene::Forest, x, z, 0.52, scale),
            Palette::Native,
            None,
        );
    }
    asset(
        c,
        f,
        s,
        "models/player/host.glb",
        pose_on(DemoScene::Forest, -1.3, 6.7, 0.65, 1.),
        Palette::Native,
        None,
    );
    f.robot = Some(asset(
        c,
        f,
        s,
        "models/bots/kleiner_roboter.glb",
        pose_on(DemoScene::Forest, 1.2, -7.4, 0., 1.),
        Palette::Native,
        None,
    ));
}
fn deck_mesh() -> Mesh {
    // E153 atlas row 0: exact inset UVs at metric tile length; no stretched full atlas.
    let (mut p, mut uv, mut ix) = (vec![], vec![], vec![]);
    for j in 0..52 {
        let z = -7.8 + j as f32 * 0.30;
        let n = p.len() as u32;
        p.extend([
            [-8.8, 0., z],
            [-8.8, 0., z + 0.30],
            [8.8, 0., z],
            [8.8, 0., z + 0.30],
        ]);
        uv.extend([[0., 0.03125], [0., 0.21875], [11., 0.03125], [11., 0.21875]]);
        ix.extend([n, n + 1, n + 2, n + 2, n + 1, n + 3]);
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; p.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(ix));
    let _ = m.generate_tangents();
    m
}
fn tool_pose() -> Transform {
    Transform::from_translation(BENCH + Vec3::new(0., 1.20, 0.10))
        .with_rotation(Quat::from_rotation_x(-0.78))
}
fn tool_hit() -> Vec3 {
    let t = tool_pose();
    let nozzle = t.transform_point(Vec3::new(0., 0.045, -0.20));
    let forward = t.rotation * Vec3::NEG_Z;
    nozzle + forward * ((0.98 - nozzle.y) / forward.y)
}
fn build_hangar(
    c: &mut Commands,
    f: &mut Fixture,
    s: &AssetServer,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let steel = solid(f, mats, Color::srgb(0.30, 0.40, 0.43), 0.38, 0.58);
    let panel = solid(f, mats, Color::srgb(0.58, 0.68, 0.69), 0.18, 0.74);
    let frame = solid(f, mats, Color::srgb(0.13, 0.23, 0.27), 0.55, 0.53);
    let amber = solid(f, mats, Color::srgb(0.95, 0.50, 0.13), 0.22, 0.68);
    let bed = solid(f, mats, Color::srgb(0.18, 0.25, 0.28), 0., 0.95);
    let deck = material(
        f,
        mats,
        StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(load_tex(
                s,
                "materials/trims/station/base_color.png",
                true,
                true,
            )),
            normal_map_texture: Some(load_tex(
                s,
                "materials/trims/station/normal.png",
                false,
                true,
            )),
            metallic_roughness_texture: Some(load_tex(
                s,
                "materials/trims/station/orm.png",
                false,
                true,
            )),
            occlusion_texture: Some(load_tex(s, "materials/trims/station/orm.png", false, true)),
            perceptual_roughness: 1.,
            metallic: 1.,
            ..default()
        },
    );
    block(
        c,
        f,
        meshes,
        &bed,
        Vec3::new(0., -0.13, 0.),
        Vec3::new(17.6, 0.24, 15.6),
    );
    mesh(c, f, meshes, deck_mesh(), deck, Transform::IDENTITY);
    // Continuous shell and framing, doors modeled as recessed physical panels.
    block(
        c,
        f,
        meshes,
        &panel,
        Vec3::new(0., 2.4, -7.92),
        Vec3::new(17.8, 4.8, 0.28),
    );
    for x in [-8.85, 8.85] {
        block(
            c,
            f,
            meshes,
            &panel,
            Vec3::new(x, 2.4, 0.),
            Vec3::new(0.28, 4.8, 15.6),
        );
        for z in [-6., -2., 2., 6.] {
            block(
                c,
                f,
                meshes,
                &frame,
                Vec3::new(x * 0.978, 2.4, z),
                Vec3::new(0.19, 4.8, 0.28),
            );
        }
    }
    // front is shell with central opening behind viewer, so there is no phantom closure.
    for x in [-6.65, 6.65] {
        block(
            c,
            f,
            meshes,
            &panel,
            Vec3::new(x, 2.4, 7.92),
            Vec3::new(4.4, 4.8, 0.28),
        );
    }
    block(
        c,
        f,
        meshes,
        &frame,
        Vec3::new(0., 4.48, 7.92),
        Vec3::new(9., 0.65, 0.34),
    );
    for x in [-8., -4.5, 0., 4.5, 8.] {
        block(
            c,
            f,
            meshes,
            &frame,
            Vec3::new(x, 2.4, -7.69),
            Vec3::new(0.23, 4.8, 0.20),
        );
    }
    for z in [-6., -2., 2., 6.] {
        block(
            c,
            f,
            meshes,
            &frame,
            Vec3::new(0., 4.64, z),
            Vec3::new(17.6, 0.28, 0.30),
        );
    }
    for sign in [-1., 1.] {
        mesh(
            c,
            f,
            meshes,
            Cuboid::new(8.95, 0.26, 16.18).into(),
            panel.clone(),
            Transform::from_xyz(sign * 4.44, 5.25, 0.)
                .with_rotation(Quat::from_rotation_z(-sign * 0.12)),
        );
    }
    // Three actual hanging lamps provide local illumination, no second directional sun.
    let lamp = material(
        f,
        mats,
        StandardMaterial {
            base_color: Color::srgb(0.9, 0.94, 1.),
            emissive: LinearRgba::rgb(4.5, 4.8, 5.2),
            ..default()
        },
    );
    for (x, z) in [(-4.3, -4.5), (4.5, -4.5), (0., 3.8)] {
        block(
            c,
            f,
            meshes,
            &frame,
            Vec3::new(x, 4.24, z),
            Vec3::new(2.4, 0.20, 0.48),
        );
        block(
            c,
            f,
            meshes,
            &lamp,
            Vec3::new(x, 4.11, z),
            Vec3::new(2.2, 0.06, 0.34),
        );
        c.spawn((
            PointLight {
                intensity: 175000.,
                range: 13.,
                radius: 0.4,
                color: Color::srgb(0.85, 0.93, 1.),
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(x, 4.0, z),
            RenderLayers::layer(WORLD),
            ChildOf(f.root.unwrap()),
        ));
    }
    // Actual physical loading bay opening to exterior plus grounded hazard guards.
    for x in [-4.6, 4.6] {
        block(
            c,
            f,
            meshes,
            &amber,
            Vec3::new(x, 0.45, 7.2),
            Vec3::new(0.2, 0.90, 0.24),
        );
    }
    let car = asset(
        c,
        f,
        s,
        "models/transport/g_klasse.glb",
        Transform::from_xyz(-2.2, 0., -1.).with_rotation(Quat::from_rotation_y(-0.35)),
        Palette::Native,
        None,
    );
    f.vehicle = Some(car);
    for (path, x, z, rot, scale) in [
        ("models/supply/speicher.glb", -5.4, -5.8, 0.0, 0.85),
        ("models/supply/gasanschluss.glb", 5.5, -4.4, 3.08, 0.85),
        ("models/bots/helper.glb", -4.8, 3.8, -0.35, 1.),
        ("models/player/host.glb", 1.85, 0.25, 0.65, 1.),
    ] {
        asset(
            c,
            f,
            s,
            path,
            pose_on(DemoScene::Hangar, x, z, rot, scale),
            Palette::Native,
            None,
        );
    }
    // Heat proof is an explicit mounted local bench (not player heat/authority).
    for dx in [-0.73, 0.73] {
        for dz in [-0.29, 0.29] {
            block(
                c,
                f,
                meshes,
                &frame,
                BENCH + Vec3::new(dx, 0.42, dz),
                Vec3::new(0.12, 0.84, 0.12),
            );
        }
    }
    block(
        c,
        f,
        meshes,
        &steel,
        BENCH + Vec3::new(0., 0.86, 0.),
        Vec3::new(1.7, 0.08, 0.82),
    );
    let hit = tool_hit();
    block(
        c,
        f,
        meshes,
        &steel,
        hit - Vec3::Y * 0.04,
        Vec3::new(0.19, 0.08, 0.19),
    );
    block(
        c,
        f,
        meshes,
        &frame,
        BENCH + Vec3::new(0., 0.999, 0.1516385),
        Vec3::new(0.07, 0.20, 0.10),
    );
    block(
        c,
        f,
        meshes,
        &bed,
        BENCH + Vec3::new(0., 1.10395, 0.1516385),
        Vec3::new(0.080, 0.0159, 0.100),
    );
    asset(
        c,
        f,
        s,
        "models/early/bunsenbrenner.glb",
        tool_pose(),
        Palette::Native,
        None,
    );
}
fn load_scene(
    mut c: Commands,
    s: Res<AssetServer>,
    state: Res<DemoState>,
    mut f: ResMut<Fixture>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    if f.scene == Some(state.scene) || state.panel == DemoPanel::Photo {
        return;
    }
    if let Some(root) = f.root.take() {
        c.entity(root).despawn();
    }
    for h in f.mesh_handles.drain(..) {
        meshes.remove(h.id());
    }
    for h in f.mats.drain(..) {
        mats.remove(h.id());
    }
    f.palette.clear();
    f.scene = Some(state.scene);
    f.generation = f.generation.wrapping_add(1);
    f.models_expected = 0;
    f.models_ready = 0;
    f.pool = TrackPool::new(384).unwrap();
    for cur in &mut f.cursors {
        cur.reset();
    }
    f.contacts.clear();
    f.age = 0.;
    f.air_marks = 0;
    f.seeded = false;
    f.track_active = false;
    f.track_revision = 0;
    f.track_mesh = None;
    f.track_entity = None;
    f.vehicle = None;
    f.robot = None;
    f.heat_serial = 0;
    f.last_heat = -1.;
    f.root = Some(
        c.spawn((
            Transform::IDENTITY,
            Visibility::Inherited,
            RenderLayers::layer(WORLD),
        ))
        .id(),
    );
    match state.scene {
        DemoScene::Ice => build_ice(&mut c, &mut f, &s, &mut meshes, &mut mats),
        DemoScene::Forest => build_forest(&mut c, &mut f, &s, &mut meshes, &mut mats),
        DemoScene::Hangar => build_hangar(&mut c, &mut f, &s, &mut meshes, &mut mats),
    }
    info!(
        "E189 scene {:?} generation {} model roots {}",
        state.scene, f.generation, f.models_expected
    );
}

fn route(t: f32) -> (Vec3, Vec3, bool) {
    let t = t.clamp(0., 1.);
    let x = 2.8 + 1.7 * (std::f32::consts::PI * t).sin();
    let z = 8.5 - 19. * t;
    let dir = Vec3::new(
        1.7 * std::f32::consts::PI * (std::f32::consts::PI * t).cos(),
        0.,
        -19.,
    )
    .normalize();
    let ground = ground_height(DemoScene::Ice, x, z);
    let air = (0.58..0.73).contains(&t);
    let lift = if air {
        (std::f32::consts::PI * (t - 0.58) / 0.15).sin() * 0.8
    } else {
        0.
    };
    let up = ice_normal(x, z);
    (Vec3::new(x, ground, z) + up * (0.012 + lift), dir, air)
}
fn car_pose(t: f32) -> Transform {
    let (p, dir, _) = route(t);
    Transform::from_translation(p).looking_to(dir, ice_normal(p.x, p.z))
}
fn wheels(t: f32) -> [(Vec3, Option<Contact>); 4] {
    let (_, _, air) = route(t);
    let pose = car_pose(t);
    [(-0.99, -1.42), (0.99, -1.42), (-0.99, 1.42), (0.99, 1.42)].map(|(x, z)| {
        let world = pose.transform_point(Vec3::new(x, 0., z));
        (
            world,
            if air {
                None
            } else {
                snow_contact(world.x, world.z)
            },
        )
    })
}
fn track_step(f: &mut Fixture, t: f32, available: bool, paint: bool) {
    let (_, heading, air) = route(t);
    let before = f.pool.stats().accepted;
    f.contacts.clear();
    for (i, (_, contact)) in wheels(t).into_iter().enumerate() {
        let observed = if available { contact } else { None };
        if let Some(obs) = observed {
            f.contacts.push(obs);
        }
        let mark = if paint { observed } else { None };
        f.cursors[i].advance(
            mark,
            heading,
            mark.is_some(),
            MarkStyle::tire(0.275),
            &mut f.pool,
            &mut |p, _| snow_contact(p.x, p.z),
        );
    }
    if air {
        f.air_marks += (f.pool.stats().accepted - before) as usize;
    }
}
fn heat_fixture(
    scene: DemoScene,
    f: &mut Fixture,
    state: &DemoState,
    camera: Vec3,
) -> (Vec<heat::HeatSource>, Option<visor::ConfirmedPresentation>) {
    if !matches!(scene, DemoScene::Ice | DemoScene::Hangar) {
        return (vec![], None);
    }
    let load = if state.contacts_available {
        state.machine_load.clamp(0., 1.)
    } else {
        0.
    };
    let (p, normal, metal) = match scene {
        DemoScene::Hangar => (tool_hit(), Vec3::Y, true),
        _ => {
            // The local Effect anchor is authored in the existing small robot GLB.
            let tip =
                pose_on(scene, -4., -5., 0.65, 1.).transform_point(Vec3::new(0., 0.06, -0.71));
            let p = Vec3::new(tip.x, ground_height(scene, tip.x, tip.z), tip.z);
            (p, ice_normal(p.x, p.z), false)
        }
    };
    let plane = heat::ContactPlane {
        point: p.as_dvec3(),
        normal,
    };
    let active = load > 0.01;
    let new = active && (f.last_heat < 0. || f.age - f.last_heat >= 0.32);
    if new {
        f.heat_serial = f.heat_serial.wrapping_add(1);
        f.last_heat = f.age;
    }
    let contact = (active && f.heat_serial > 0).then_some(heat::ConfirmedContact {
        serial: f.heat_serial,
        surface: if metal {
            heat::ContactMaterial::Metal
        } else {
            heat::ContactMaterial::Ice
        },
        spark_owner: if metal {
            heat::SparkOwner::StudioHeat
        } else {
            heat::SparkOwner::Existing
        },
        plane,
        ejection: Vec3::new(0.6, 0.2, 0.4),
        radial_up: Vec3::Y,
        floor: metal.then_some(heat::ContactPlane {
            point: (BENCH + Vec3::Y * 0.90).as_dvec3(),
            normal: Vec3::Y,
        }),
    });
    let visor = new.then_some(visor::ConfirmedPresentation {
        epoch: f.generation,
        sequence: f.heat_serial,
        kind: visor::ConfirmedKind::Burner,
        contact: p,
        radial_up: Vec3::Y,
        strength: load,
        viewer_distance_m: camera.distance(p),
    });
    (
        vec![heat::HeatSource {
            owner: heat::HeatOwner {
                source: 1,
                device: f.generation,
            },
            serial_floor: 0,
            metal_anchor: metal.then_some(plane),
            load,
            cooling: if metal { 0.2 } else { 0.65 },
            contact,
            open_light: metal,
        }],
        visor,
    )
}
fn world_step(
    mut f: ResMut<Fixture>,
    s: Res<DemoState>,
    time: Res<Time<Real>>,
    mut feed: ResMut<DemoWorldFeed>,
    mut inputs: ResMut<StudioInputs>,
    mut cameras: Query<&mut Transform, With<DemoCamera>>,
    mut objects: Query<(&mut Transform, Option<&Name>), Without<DemoCamera>>,
    mut track_vis: Query<&mut Visibility>,
    children: Query<&Children>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(scene) = f.scene else {
        return;
    };
    let Ok(mut cam) = cameras.single_mut() else {
        return;
    };
    if s.panel != DemoPanel::Photo {
        *cam = camera_pose(scene);
    }
    let ready = f.models_expected > 0 && f.models_ready >= f.models_expected;
    if ready && s.motion_enabled && !s.settings.access.reduce_motion {
        f.age += time.delta_secs().min(0.1);
    }
    let track_active = s.tracks_enabled && s.contacts_available;
    if scene == DemoScene::Ice {
        if f.track_active != track_active {
            if !track_active {
                f.pool = TrackPool::new(384).unwrap();
                for cur in &mut f.cursors {
                    cur.reset();
                }
                f.track_revision = 0;
            }
            f.track_active = track_active;
        }
        // Visible prerecorded fixture trajectory, not real player or simulated physics.
        if !f.seeded && ready {
            if track_active {
                for i in 0..=45 {
                    track_step(&mut f, 0.25 * i as f32 / 45., true, true);
                }
            }
            f.seeded = true;
        }
        let t = (0.25 + f.age * 0.025).min(1.);
        if let Some(entity) = f.vehicle {
            if let Ok((mut tr, _)) = objects.get_mut(entity) {
                *tr = car_pose(t);
            }
            if ready {
                let pose = car_pose(t);
                let observations = wheels(t);
                for child in children.iter_descendants(entity) {
                    if let Ok((mut tr, name)) = objects.get_mut(child) {
                        let Some(name) = name else {
                            continue;
                        };
                        let name = name.as_str();
                        for (i, side) in ["FL", "FR", "RL", "RR"].into_iter().enumerate() {
                            if name == format!("Joint_Wheel_{side}") {
                                tr.rotation = Quat::from_rotation_x(-t * 19. / 0.43);
                            }
                            let front = i < 2;
                            let mount = if front {
                                format!("Joint_Steer_{side}")
                            } else {
                                format!("Joint_Wheel_{side}")
                            };
                            if name == mount && !route(t).2 {
                                let w = observations[i].0;
                                let y = ground_height(DemoScene::Ice, w.x, w.z);
                                let center = Vec3::new(w.x, y, w.z) + ice_normal(w.x, w.z) * 0.43;
                                tr.translation.y =
                                    (pose.rotation.inverse() * (center - pose.translation)).y;
                            }
                        }
                    }
                }
            }
        }
        track_step(
            &mut f,
            t,
            ready && s.contacts_available,
            ready && track_active,
        );
        if f.track_revision != f.pool.revision() {
            if let Some(h) = f.track_mesh.as_ref() {
                if let Some(mut m) = meshes.get_mut(h) {
                    *m = track_visual_mesh(&f.pool);
                }
            }
            if let Some(entity) = f.track_entity {
                if let Ok(mut v) = track_vis.get_mut(entity) {
                    *v = if f.pool.stats().active > 0 {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
            }
            f.track_revision = f.pool.revision();
        }
    } else {
        f.contacts.clear();
    }
    let camera = cam.translation;
    let (heat_sources, visor_contact) = if ready {
        heat_fixture(scene, &mut f, &s, camera)
    } else {
        (vec![], None)
    };
    let forest = Vec3::new(
        FOREST_ANCHOR.x,
        ground(FOREST_ANCHOR.x, FOREST_ANCHOR.y) + 3.,
        FOREST_ANCHOR.y,
    );
    let hangar = Vec3::new(-5.4, 1.8, -5.8);
    *feed = DemoWorldFeed {
        ready,
        generation: f.generation,
        origin_world: Vec3::ZERO,
        radial_up_world: Vec3::Y,
        east_hint_world: Vec3::X,
        planet_radius_m: R,
        exterior: scene != DemoScene::Hangar,
        shelters: if scene == DemoScene::Hangar {
            vec![weather_fx::ShelterBox {
                center_local: Vec3::new(0., 2.55, 0.),
                half_extents: Vec3::new(8.7, 2.55, 7.8),
            }]
        } else {
            vec![]
        },
        heat_sources,
        visor_contact,
        track_count: f.pool.stats().active,
        air_marks: f.air_marks,
        models_ready: f.models_ready,
        models_expected: f.models_expected,
        forest_anchor_abs_m: (ready && scene == DemoScene::Forest)
            .then_some(forest.as_dvec3().to_array()),
        hangar_anchor_abs_m: (ready && scene == DemoScene::Hangar)
            .then_some(hangar.as_dvec3().to_array()),
        released_forest: if ready && scene == DemoScene::Forest {
            1.
        } else {
            0.
        },
        forest_distance_m: if ready && scene == DemoScene::Forest {
            camera.distance(forest)
        } else {
            1000.
        },
    };
    inputs.contacts = (ready && s.contacts_available).then(|| f.contacts.clone());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surface_contact_tracks_actual_material_partition() {
        assert!(snow_contact(0., 0.).is_some());
        assert!(snow_contact(-12., 0.).is_none());
        for x in [-4., -0.3, 1.2, 9.3] {
            for z in [-3.1, 0., 2.7] {
                let c = snow_contact(x, z).unwrap();
                assert!((c.position.y - ground_height(DemoScene::Ice, x, z)).abs() < 1e-6);
                assert!(c.normal.is_normalized());
            }
        }
    }
    #[test]
    fn air_has_no_marks() {
        let mut f = Fixture::default();
        for n in 0..=60 {
            track_step(&mut f, 0.57 * n as f32 / 60., true, true);
        }
        let first = f.pool.stats().accepted;
        assert!(first > 0);
        for n in 0..=40 {
            track_step(&mut f, 0.58 + 0.149 * n as f32 / 40., true, true);
            assert!(f.contacts.is_empty());
        }
        assert_eq!(f.pool.stats().accepted, first);
        assert_eq!(f.air_marks, 0);
    }
    #[test]
    fn bench_contact_and_clearance_use_real_planes() {
        let p = tool_hit();
        assert!((p.y - 0.98).abs() < 0.0001);
        assert!(photo_clearance(DemoScene::Hangar, Vec3::Y));
        assert!(!photo_clearance(DemoScene::Hangar, Vec3::ZERO));
        assert!(!photo_clearance(DemoScene::Hangar, Vec3::new(0., 5., 0.)));
    }
}
