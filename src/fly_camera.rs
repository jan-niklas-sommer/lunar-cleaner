//! Freiflug-Kamera für die Entwicklung (F9; Maus umsehen, WASD fliegen,
//! Leertaste/Strg auf und ab, Mausrad Tempo). Mausfang und F9: player::controller.

use bevy::camera::Hdr;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::{
    input::{CameraMode, InputMode},
    palette,
    player::controller::{ControllerSet, View},
    session::GameState,
    world_origin::{MainCamera, WorldOrigin},
};

const START_SPEED: f32 = 60.0;
const SPEED_STEP: f32 = 1.6;
const PIXELS_PER_TICK: f32 = 40.0;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlyCameraSet;

pub struct FlyCameraPlugin;

impl Plugin for FlyCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (look, fly)
                .chain()
                .after(ControllerSet)
                .in_set(FlyCameraSet)
                .run_if(active),
        );
    }
}

#[derive(Component)]
pub struct FlyCam {
    speed: f32,
}

pub fn spawn_camera(commands: &mut Commands, position: Vec3, looking_at: Vec3) {
    let mut camera = commands.spawn((
        Name::new("Freiflug-Kamera"),
        Camera3d::default(),
        MainCamera,
        Hdr,
        Tonemapping::AgX,
        Projection::Perspective(PerspectiveProjection {
            fov: palette::VIEW_FOV_Y_DEG.to_radians(),
            near: 0.05,
            far: (position.distance(looking_at) * 5.0).max(50_000.0),
            ..default()
        }),
        Transform::from_translation(position).looking_at(looking_at, Vec3::Y),
        FlyCam { speed: START_SPEED },
    ));
    if palette::review_effects_enabled() {
        camera.insert(palette::camera_bloom());
    }
}

fn active(state: Res<State<GameState>>, camera: Res<CameraMode>, mode: Res<InputMode>) -> bool {
    *state.get() == GameState::Playing && *camera == CameraMode::Fly && *mode == InputMode::Play
}

/// Oben ist wie beim Laufen die lokale Kugelnormale.
fn look(
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    origin: Res<WorldOrigin>,
    mut camera: Single<&mut Transform, (With<MainCamera>, With<FlyCam>)>,
) {
    let forward = camera.forward().as_dvec3();
    let up = origin.absolute(camera.translation);
    // Beim Blick senkrecht nach unten zeigt der Bildrand oben nach vorn.
    let edge = camera.up().as_dvec3() * -forward.dot(up).signum();
    let mut view = View::new(up, forward, edge);
    if cursor.grab_mode != CursorGrabMode::None {
        view.turn(motion.delta);
    }
    camera.rotation = view.rotation();
}

fn fly(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    origin: Res<WorldOrigin>,
    camera: Single<(&mut Transform, &mut FlyCam), With<MainCamera>>,
) {
    let (mut transform, mut cam) = camera.into_inner();
    let ticks = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_TICK,
    };
    if ticks != 0.0 {
        cam.speed = (cam.speed * SPEED_STEP.powf(ticks.signum())).clamp(2.0, 4_000.0);
    }
    let mut direction = Vec3::ZERO;
    let forward = transform.forward();
    let right = transform.right();
    let up = origin
        .absolute(transform.translation)
        .normalize_or(DVec3::Y)
        .as_vec3();
    if keys.pressed(KeyCode::KeyW) {
        direction += *forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        direction -= *forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        direction += *right;
    }
    if keys.pressed(KeyCode::KeyA) {
        direction -= *right;
    }
    if keys.pressed(KeyCode::Space) {
        direction += up;
    }
    if keys.pressed(KeyCode::ControlLeft) {
        direction -= up;
    }
    if let Some(direction) = direction.try_normalize() {
        transform.translation += direction * cam.speed * time.delta_secs();
    }
}
