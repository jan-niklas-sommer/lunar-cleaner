//! Technischer Blockout ohne Spiellogik.

mod balancing;
mod fly_camera;
mod noise;
mod palette;
mod starfield;
mod world_origin;

use balancing::Balancing;
use bevy::{math::DVec3, prelude::*, window::PresentMode};

fn main() {
    let values = Balancing::load();
    let radius = values.welt.radius_m;
    App::new()
        .insert_resource(values)
        .insert_resource(ClearColor(palette::SPACE))
        .insert_resource(GlobalAmbientLight {
            color: palette::AMBIENT,
            brightness: 350.0,
            ..default()
        })
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: format!("Eisplanet – Blockout · Radius {radius} m"),
                resolution: (1600, 900).into(),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            world_origin::WorldOriginPlugin,
            starfield::StarfieldPlugin,
            fly_camera::FlyCameraPlugin,
        ))
        .add_systems(Startup, setup)
        .run();
}

fn setup(
    mut commands: Commands,
    values: Res<Balancing>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let radius = values.welt.radius_m;
    commands.spawn((
        Name::new("Eisplanet"),
        world_origin::AbsolutePosition(DVec3::ZERO),
        Mesh3d(meshes.add(Sphere::new(radius).mesh().uv(96, 48))),
        MeshMaterial3d(materials.add(palette::ICE)),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 10_000.0,
            ..default()
        },
        Transform::from_xyz(-4.0, 6.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    fly_camera::spawn_camera(&mut commands, Vec3::Z * (3.0 * radius), Vec3::ZERO);
}
