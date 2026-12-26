//! Mitspieler als farbige Kapseln. Reine Darstellung aus `Players`.

use bevy::{math::DVec3, prelude::*};

use super::controller::{ControllerSet, LocalBody, View};
use crate::{
    balancing::Balancing,
    input::CameraMode,
    planet::grid::PlanetGrid,
    session::{GameState, LocalPlayer, Players, types::*},
    world_origin::AbsolutePosition,
};

/// Host orange, Gast violett.
const COLORS: [Color; 2] = [Color::srgb(0.95, 0.45, 0.12), Color::srgb(0.62, 0.25, 0.90)];
const VISOR: Color = Color::srgb(0.08, 0.10, 0.16);
const RADIUS_M: f32 = 0.3;
/// Scheitel über den Augen
const CROWN_M: f32 = 0.15;
/// Angleichung an die 30-Hz-Posen je Sekunde
const SMOOTHING: f64 = 14.0;
/// Größere Sprünge (Aussteigen, Wiederbeitritt) nicht durchgleiten
const SNAP_M: f64 = 20.0;

pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (spawn_avatars, move_avatars)
                .chain()
                .after(ControllerSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

#[derive(Component)]
struct Avatar {
    player: PlayerId,
    view: View,
    /// Trägt das Visier und nickt mit dem Blick
    head: Entity,
}

fn spawn_avatars(
    mut commands: Commands,
    players: Res<Players>,
    values: Res<Balancing>,
    avatars: Query<&Avatar>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for player in &players.0 {
        if avatars.iter().any(|a| a.player == player.id) {
            continue;
        }
        let eye = values.bewegung.augenhoehe_m as f32;
        let height = (eye + CROWN_M).max(2.0 * RADIUS_M);
        let head = commands
            .spawn((
                Transform::from_xyz(0.0, eye, 0.0),
                Visibility::default(),
                children![(
                    Mesh3d(meshes.add(Cuboid::new(0.42, 0.16, 0.25))),
                    MeshMaterial3d(materials.add(VISOR)),
                    Transform::from_xyz(0.0, 0.0, -0.28),
                )],
            ))
            .id();
        commands
            .spawn((
                Name::new(format!("Spieler {}", player.id.0)),
                Avatar {
                    player: player.id,
                    view: View::new(player.pose.pos, player.pose.look, DVec3::ZERO),
                    head,
                },
                AbsolutePosition(player.pose.pos),
                Transform::default(),
                Visibility::Hidden,
                DespawnOnExit(GameState::Playing),
                children![(
                    Mesh3d(meshes.add(Capsule3d::new(RADIUS_M, height - 2.0 * RADIUS_M))),
                    MeshMaterial3d(materials.add(COLORS[player.id.0 as usize % COLORS.len()])),
                    Transform::from_xyz(0.0, height / 2.0, 0.0),
                )],
            ))
            .add_child(head);
    }
}

fn move_avatars(
    time: Res<Time>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    body: Res<LocalBody>,
    camera: Res<CameraMode>,
    grid: Res<PlanetGrid>,
    mut avatars: Query<(
        &mut Avatar,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
    mut heads: Query<&mut Transform, Without<Avatar>>,
) {
    let blend = 1.0 - (-SMOOTHING * time.delta_secs_f64()).exp();
    for (mut avatar, mut position, mut transform, mut visibility) in &mut avatars {
        let own = avatar.player == local.0;
        let player = players
            .get(avatar.player)
            .filter(|p| p.connected && p.vehicle.is_none() && (!own || *camera == CameraMode::Fly));
        let Some(player) = player else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let pose = own
            .then(|| body.pose(grid.radius()))
            .flatten()
            .unwrap_or(player.pose);
        let goal = View::new(pose.pos, pose.look, avatar.view.heading);
        let jump = goal.up.distance(avatar.view.up) * grid.radius() > SNAP_M;
        avatar.view = if own || jump || *visibility == Visibility::Hidden {
            goal
        } else {
            approach(&avatar.view, &goal, blend)
        };
        visibility.set_if_neq(Visibility::Inherited);

        let upright = View {
            pitch: 0.0,
            ..avatar.view
        };
        position.0 = avatar.view.up * grid.radius();
        transform.rotation = upright.rotation();
        if let Ok(mut head) = heads.get_mut(avatar.head) {
            head.rotation = Quat::from_rotation_x(avatar.view.pitch as f32);
        }
    }
}

/// Dreht auf dem kurzen Weg um die Standachse, auch bei einer Kehrtwende.
fn approach(from: &View, to: &View, blend: f64) -> View {
    let up = from.up.lerp(to.up, blend).normalize();
    let start = View::new(up, from.heading, to.heading);
    let goal = View::new(up, to.heading, from.heading);
    let angle = start
        .heading
        .cross(goal.heading)
        .dot(up)
        .atan2(start.heading.dot(goal.heading));
    let (sin, cos) = (angle * blend).sin_cos();
    View {
        up,
        heading: (start.heading * cos + up.cross(start.heading) * sin).normalize(),
        pitch: from.pitch + (to.pitch - from.pitch) * blend,
    }
}
