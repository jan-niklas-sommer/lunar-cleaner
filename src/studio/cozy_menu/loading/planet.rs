//! One prelit mesh, isolated from the world, sunlight and split-screen cameras.
use super::{FieldState, LoadingArt, LoadingScreen, Sheet, pos};
use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    prelude::*,
    render::render_resource::TextureFormat,
};

#[derive(Component)]
pub(super) struct Turntable;
#[derive(Component)]
pub(super) struct Portrait;
#[derive(Component)]
pub(super) struct View;

pub(super) fn spawn(
    mut commands: Commands,
    sheet: Query<Entity, With<Sheet>>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(parent) = sheet.single() else { return };
    let layer = RenderLayers::layer(61);
    let target = images.add(Image::new_target_texture(
        448,
        448,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let mesh = server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset("ui/winterwald.glb"),
    );
    commands.spawn((
        Name::new("Winterwald"),
        Turntable,
        Mesh3d(mesh),
        layer.clone(),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            ..default()
        })),
    ));
    commands.spawn((
        Name::new("Fieldbook miniature"),
        View,
        Camera3d::default(),
        Camera {
            order: -51,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        Tonemapping::None,
        layer,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.56,
            ..default()
        }),
        Transform::from_xyz(0., 1.45, 6.05).looking_at(Vec3::ZERO, Vec3::Y),
        Msaa::Off,
    ));
    commands.spawn((
        ChildOf(parent),
        Portrait,
        LoadingArt,
        Pickable::IGNORE,
        ImageNode::new(target),
        pos(208., 125., 184., 184.),
    ));
}

pub(super) fn rotate(
    model: Res<LoadingScreen>,
    settings: Option<Res<FieldState>>,
    time: Res<Time<Real>>,
    mut world: Query<&mut Transform, With<Turntable>>,
    mut epoch: Local<Option<u64>>,
) {
    if !model.blocks_input() {
        return;
    }
    let Ok(mut pose) = world.single_mut() else {
        return;
    };
    if *epoch != model.epoch() || settings.is_some_and(|s| s.quiet) {
        *epoch = model.epoch();
        pose.rotation = Quat::IDENTITY;
    } else {
        // Presentation animation only. Never catch up a blocked world-build frame.
        pose.rotate_y(time.delta_secs().min(0.05) * std::f32::consts::TAU / 16.);
    }
}

// The session samples readiness after transform and visibility propagation.
// Switch the artwork during UI layout without imposing a second propagation.
pub(super) fn update(
    model: Res<LoadingScreen>,
    meshes: Res<Assets<Mesh>>,
    world: Query<&Mesh3d, With<Turntable>>,
    mut camera: Query<&mut Camera, With<View>>,
    mut artwork: Query<(&mut Node, Has<Portrait>), With<LoadingArt>>,
) {
    let (Ok(mesh), Ok(mut view)) = (world.single(), camera.single_mut()) else {
        return;
    };
    let active = model.blocks_input() && meshes.contains(mesh.id());
    if view.is_active != active {
        view.is_active = active;
    }
    if model.blocks_input() {
        for (mut node, planet) in &mut artwork {
            let display = if planet == active {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
    }
}
