//! Freiflug-Kamera für die Entwicklung (F9; Maus umsehen, WASD fliegen,
//! Leertaste/Strg auf und ab, Mausrad Tempo). Mausfang und F9: player::controller.

use bevy::camera::Hdr;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::{
    input::{
        CameraMode, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    palette,
    player::controller::{ControllerSet, SENSITIVITY, View},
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
    time: Res<Time>,
    controller: Option<Res<ControllerFrame>>,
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
        let delta = if motion.delta != Vec2::ZERO {
            motion.delta
        } else {
            controller
                .as_deref()
                .filter(|p| p.context == ControllerContext::DeveloperFly)
                .map_or(Vec2::ZERO, |p| {
                    p.look_pixels(time.delta_secs(), SENSITIVITY)
                })
        };
        view.turn(delta);
    }
    camera.rotation = view.rotation();
}

fn fly(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    controller: Option<Res<ControllerFrame>>,
    origin: Res<WorldOrigin>,
    camera: Single<(&mut Transform, &mut FlyCam), With<MainCamera>>,
) {
    let (mut transform, mut cam) = camera.into_inner();
    let pad = controller
        .as_deref()
        .filter(|p| p.context == ControllerContext::DeveloperFly);
    let mut ticks = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_TICK,
    };
    if ticks == 0.0 {
        ticks = pad.map_or(0.0, |p| {
            p.pressed(ControlAction::FlyFaster) as i8 as f32
                - p.pressed(ControlAction::FlySlower) as i8 as f32
        });
    }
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
    } else if let Some(p) = pad {
        let d = *forward * p.move_axes.y + *right * p.move_axes.x + up * p.climb;
        if d.is_finite() {
            transform.translation += d.clamp_length_max(1.0) * cam.speed * time.delta_secs();
        }
    }
}

#[cfg(test)]
mod controller_local_camera_tests {
    use super::*;
    use crate::{
        input::gamepad::{PadControl, producer_fixture as f},
        session::Role,
    };
    use bevy::{ecs::system::RunSystemOnce, input::gamepad::GamepadAxis};
    #[test]
    fn e121_existing_development_camera_uses_real_pad_without_host_intents() {
        let mut a = f::app(Role::Guest);
        a.world_mut().insert_resource(CameraMode::Fly);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.05));
        a.world_mut().insert_resource(time);
        let cam = a
            .world_mut()
            .query_filtered::<Entity, With<MainCamera>>()
            .single(a.world())
            .unwrap();
        a.world_mut()
            .entity_mut(cam)
            .insert(FlyCam { speed: START_SPEED });
        let before = *a.world().get::<Transform>(cam).unwrap();
        let pad = f::connect(&mut a);
        f::axis(&mut a, pad, GamepadAxis::RightStickX, 0.9);
        f::axis(&mut a, pad, GamepadAxis::LeftStickY, 1.0);
        f::button(&mut a, pad, PadControl::Rb, 1.0);
        a.world_mut().run_system_once(look).unwrap();
        a.world_mut().run_system_once(fly).unwrap();
        let after = a.world().get::<Transform>(cam).unwrap();
        assert_ne!(before.rotation, after.rotation);
        assert!(after.translation.distance(before.translation) > 0.1);
        assert!(a.world().get::<FlyCam>(cam).unwrap().speed > START_SPEED);
        assert!(f::actions(&mut a).is_empty());
    }
}
