//! Spieleranzeige aus den gemeinsamen Posen; geladene Winteranzüge ersetzen den Blockout.

use bevy::{math::DVec3, prelude::*};

use super::controller::{ControllerSet, LocalBody, View};
use crate::{
    balancing::Balancing,
    input::CameraMode,
    models::{player::world_slot, registry::ModelFallback},
    planet::{grid::PlanetGrid, ice::IceWorld},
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
            (spawn_avatars, move_avatars, animate_avatars)
                .chain()
                .after(ControllerSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

#[derive(Component)]
pub struct Avatar {
    pub player: PlayerId,
    view: View,
    /// Trägt das Visier und nickt mit dem Blick
    head: Entity,
    height: f64,
    last_pos: DVec3,
    speed: f64,
    phase: f32,
}

fn spawn_avatars(
    mut commands: Commands,
    players: Res<Players>,
    values: Res<Balancing>,
    ice: Option<Res<IceWorld>>,
    avatars: Query<&Avatar>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let volume_mode = ice.as_deref().and_then(IceWorld::volume).is_some();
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
                ModelFallback,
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
                    height: {
                        let h = player.pose.pos.length() - f64::from(values.welt.radius_m);
                        if volume_mode { h } else { h.max(0.0) }
                    },
                    last_pos: player.pose.pos,
                    speed: 0.0,
                    phase: 0.0,
                },
                world_slot(player.id),
                AbsolutePosition(player.pose.pos),
                Transform::default(),
                Visibility::Hidden,
                DespawnOnExit(GameState::Playing),
                children![(
                    ModelFallback,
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
    ice: Option<Res<IceWorld>>,
    mut avatars: Query<(
        &mut Avatar,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
    mut heads: Query<&mut Transform, Without<Avatar>>,
) {
    let blend = 1.0 - (-SMOOTHING * time.delta_secs_f64()).exp();
    let volume = ice.as_deref().and_then(IceWorld::volume);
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
        let raw_height = pose.pos.length() - grid.radius();
        let target_height = if volume.is_some() {
            raw_height
        } else {
            raw_height.max(0.0)
        };
        let dt = time.delta_secs_f64().max(1e-5);
        let moved = avatar.last_pos.normalize_or(goal.up).distance(goal.up) * grid.radius();
        avatar.last_pos = pose.pos;
        let speed = if jump { 0.0 } else { (moved / dt).min(12.0) };
        avatar.speed += (speed - avatar.speed) * blend;
        avatar.phase += (avatar.speed as f32 * time.delta_secs() * 4.5).min(1.0);
        let ground_snap = if volume.is_some() {
            player.motion.grounded
        } else {
            target_height <= 0.001
        };
        avatar.height = if own || jump || ground_snap || *visibility == Visibility::Hidden {
            target_height
        } else {
            avatar.height + (target_height - avatar.height) * blend
        };
        avatar.view = if own || jump || *visibility == Visibility::Hidden {
            goal
        } else {
            approach(&avatar.view, &goal, blend)
        };
        if let Some(volume) = volume
            && volume
                .outer_radius(&grid, avatar.view.up)
                .is_none_or(|floor| grid.radius() + avatar.height < floor - 1e-6)
        {
            // Replicated avatar/held model must not interpolate through a
            // cliff while the authorized actor is already on its safe side.
            avatar.view = goal;
            avatar.height = target_height;
        }
        visibility.set_if_neq(Visibility::Inherited);

        let upright = View {
            pitch: 0.0,
            ..avatar.view
        };
        position.0 = avatar.view.up * (grid.radius() + avatar.height);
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

/// Die exportierten Gelenkknoten liegen im gepolsterten Schulter-, Ellenbogen-
/// bzw. Kniegelenk. Hüfte und Fußrichtung bleiben am absoluten Kugelstand.
fn animate_avatars(
    players: Res<Players>,
    roots: Query<(Entity, &Avatar)>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform)>,
) {
    for (root, avatar) in &roots {
        let Some(player) = players.get(avatar.player) else {
            continue;
        };
        let stride = avatar.phase.sin() * (avatar.speed as f32 / 4.0).clamp(0.0, 1.0) * 0.43;
        let air = !player.motion.grounded;
        let tool = player.tool != "atem";
        let twohand =
            crate::models::early::model_spec(&player.tool).is_some_and(|s| s.left_grip.is_some());
        for node in children.iter_descendants(root) {
            let Ok((name, mut tr)) = joints.get_mut(node) else {
                continue;
            };
            let rot = match name.as_str() {
                "Joint_Head" => Quat::from_rotation_x(avatar.view.pitch as f32),
                "Joint_Shoulder_R" => {
                    Quat::from_rotation_z(0.16)
                        * Quat::from_rotation_x(if tool { 0.70 } else { stride })
                }
                "Joint_Shoulder_L" => {
                    Quat::from_rotation_z(-0.16)
                        * Quat::from_rotation_x(if twohand { 0.45 } else { -stride })
                }
                "Joint_Elbow_R" => Quat::from_rotation_x(if tool {
                    0.62
                } else {
                    0.23 + stride.abs() * 0.25
                }),
                "Joint_Elbow_L" => Quat::from_rotation_x(if twohand {
                    0.62
                } else {
                    0.23 + stride.abs() * 0.25
                }),
                "Joint_Hip_R" => Quat::from_rotation_x(if air { 0.24 } else { -stride }),
                "Joint_Hip_L" => Quat::from_rotation_x(if air { 0.24 } else { stride }),
                "Joint_Knee_R" => {
                    Quat::from_rotation_x(if air { -0.44 } else { -stride.max(0.0) * 0.7 })
                }
                "Joint_Knee_L" => {
                    Quat::from_rotation_x(if air { -0.44 } else { stride.min(0.0) * 0.7 })
                }
                _ => continue,
            };
            tr.rotation = rot;
        }
    }
}
