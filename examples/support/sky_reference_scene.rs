//! Shared R3 camera, geometry, material and model placements for the two isolated sky proofs.
//! No sky renderer or lighting presets live here. Each caller installs exactly the path it tests.
use super::sky;
use bevy::{
    asset::RenderAssetUsages,
    camera::{Hdr, PerspectiveProjection, Projection, RenderTarget, visibility::RenderLayers},
    color::ColorToComponents,
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    light::CascadeShadowConfigBuilder,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

pub(super) const WIDTH: u32 = 1280;
pub(super) const HEIGHT: u32 = 720;
const RADIUS: f32 = 160.;

#[derive(Component)]
pub(super) struct LandscapeRoot;
#[derive(Component)]
pub(super) struct ProofCamera;
#[derive(Component)]
pub(super) struct ProofSun;

pub(super) trait ReferenceObserver: Resource<Mutability = bevy::ecs::component::Mutable> {
    fn model_ready(&mut self);
    fn set_target(&mut self, target: Handle<Image>);
}

// Shared geometry and identical proof-camera framing from the E169 showcase (standalone fixtures, not a second production world).
fn surface_y(x: f32, z: f32) -> f32 {
    (RADIUS * RADIUS - x * x - z * z).max(0.).sqrt() - RADIUS
}
fn terrain_patch() -> Mesh {
    // Raised sculpted thawed island on local spherical shell. Ice edge fades
    // smoothly into surrounding globe in vertex color; no coplanar overlays.
    const N: usize = 90;
    const EXT: f32 = 28.;
    let mut pos = Vec::new();
    let mut norms = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let ice = Color::srgb_u8(0x91, 0xc0, 0xd7).to_linear().to_f32_array();
    let grass = Color::srgb_u8(0x61, 0xaf, 0x8c).to_linear().to_f32_array();
    let earth = Color::srgb_u8(0xb9, 0xa0, 0x76).to_linear().to_f32_array();
    for j in 0..=N {
        for i in 0..=N {
            let x = (i as f32 / N as f32 * 2. - 1.) * EXT;
            let z = (j as f32 / N as f32 * 2. - 1.) * EXT;
            let r = (x * x + z * z).sqrt();
            let lift = 0.11 + 0.07 * (1. - (r / EXT).min(1.)); // preserve positive separation
            let y = surface_y(x, z) + lift;
            pos.push([x, y, z]);
            norms.push(Vec3::new(x, y + RADIUS, z).normalize().to_array());
            let thaw = ((x * 0.15 + 1.4).sin() * 0.16
                + (z * 0.21 + 0.2).cos() * 0.18
                + (1. - ((x + 4.).powi(2) * 0.004 + (z + 2.).powi(2) * 0.003)).max(0.))
            .clamp(0., 1.);
            let t = ((thaw - 0.18) / 0.42).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let rim = ((thaw - 0.12) / 0.10).clamp(0., 1.) * (1. - t);
            let edge = ((EXT - r) / 5.).clamp(0., 1.);
            let mut c = [1.; 4];
            for k in 0..3 {
                c[k] = ice[k] + edge * (t * (grass[k] - ice[k]) + rim * (earth[k] - ice[k]) * 0.55);
            }
            colors.push(c);
        }
    }
    let stride = N + 1;
    for j in 0..N {
        for i in 0..N {
            let a = (j * stride + i) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, norms);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
fn add_model<F: ReferenceObserver>(
    commands: &mut Commands,
    server: &AssetServer,
    root: Entity,
    name: &str,
    x: f32,
    z: f32,
    scale: f32,
    yaw: f32,
) {
    let h = server.load(GltfAssetLabel::Scene(0).from_asset(name.to_string()));
    let floor = surface_y(x, z) + 0.155;
    let e = commands
        .spawn((
            WorldAssetRoot(h),
            Transform::from_xyz(x, floor, z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(scale)),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<F>| s.model_ready())
        .id();
    commands.entity(root).add_child(e);
}
pub(super) fn setup<F: ReferenceObserver>(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut f: ResMut<F>,
) {
    let root = commands
        .spawn((
            LandscapeRoot,
            Transform::from_xyz(0., RADIUS, 0.),
            Visibility::Visible,
        ))
        .id();
    // Real globe and material colors, not a projected flat background.
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(RADIUS).mesh().uv(192, 96))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb_u8(0x91, 0xc0, 0xd7),
            perceptual_roughness: 0.85,
            ..default()
        })),
    ));
    let patch = commands
        .spawn((
            Mesh3d(meshes.add(terrain_patch())),
            MeshMaterial3d(mats.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.85,
                ..default()
            })),
            Transform::IDENTITY,
        ))
        .id();
    commands.entity(root).add_child(patch);
    let plantings = [
        ("pine_b", -7., -4., 0.95, 0.2),
        ("pine_a", -10., -9., 1.1, 1.3),
        ("pine_a", -5., -12., 0.9, 2.1),
        ("pine_b", 8., -6., 0.88, -1.2),
        ("pine_a", 12., -10., 1.07, 0.5),
        ("pine_a", 3., -17., 0.72, 1.8),
        ("pine_b", -12., -18., 0.9, -1.0),
        ("pine_a", 15., -19., 0.9, 0.9),
        ("stone_cluster", -3.7, 1.2, 0.83, 0.6),
        ("stone_a", 5., -1., 1.4, 1.2),
        ("bush_flowering", -5., 2.2, 1.1, 0.8),
        ("bush_a", 6., -1.6, 0.95, 0.4),
        ("grass_a", -2.4, 2.5, 1.1, 0.1),
        ("grass_a", 1.3, 1.8, 0.9, 1.3),
        ("plant_flowering", 2.5, -2.8, 1.25, 0.45),
        ("bush_a", -7., -7., 0.9, 1.5),
    ];
    for (name, x, z, scale, yaw) in plantings {
        add_model::<F>(
            &mut commands,
            &server,
            root,
            &format!("nature/models/{name}.glb"),
            x,
            z,
            scale,
            yaw,
        );
    }
    add_model::<F>(
        &mut commands,
        &server,
        root,
        "models/transport/g_klasse.glb",
        1.0,
        -1.7,
        0.85,
        0.85,
    );
    let mut img = Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(img);
    f.set_target(target.clone());
    // Actual production StarfieldPlugin attaches its original cubemap to this camera.
    commands.spawn((
        ProofCamera,
        Camera3d::default(),
        Hdr,
        Tonemapping::AgX,
        RenderTarget::Image(target.into()),
        Projection::Perspective(PerspectiveProjection {
            fov: 66f32.to_radians(),
            near: 0.08,
            far: 3000.,
            ..default()
        }),
        RenderLayers::default().with(sky::SKY_LAYER),
        Transform::from_xyz(0., RADIUS + 4., 11.),
    ));
    commands.spawn((
        ProofSun,
        DirectionalLight {
            color: Color::srgb_u8(0xd6, 0xe6, 0xff),
            illuminance: 7500.,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 8.,
            maximum_distance: 80.,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_xyz(-4., 6., 5.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

pub(super) fn camera_and_root(f: sky::RadialFrame, movement: f32) -> (Transform, Transform) {
    let rotation = Quat::from_mat3(&Mat3::from_cols(f.east, f.up, -f.north));
    let root = Transform::from_translation(f.up * RADIUS).with_rotation(rotation);
    // Same local camera position at both sites and throughout both days.
    let at = root.translation + rotation * Vec3::new(0., surface_y(0., 11.) + 4.25, 11.);
    let direction = Quat::from_rotation_y(-0.15 + movement.to_radians()) * Vec3::new(0., 0.15, -1.);
    let camera = Transform::from_translation(at).looking_to(rotation * direction, f.up);
    (camera, root)
}
