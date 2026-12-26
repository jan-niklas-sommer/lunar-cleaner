//! E41: Materialisierte Winteranzüge und lokale gepolsterte Griffhände.
use super::{
    animation::ToolMotion,
    early::{ToolModelSet, ToolMount, model_spec},
    grip::{arm_pose, ego_origin, hand_grip},
    registry::{ModelFallback, ModelSlot},
};
use crate::{
    input::{CameraMode, InputMode},
    player::{avatar::Avatar, jetpack::Jetpacks},
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, types::PlayerId},
    world_origin::{AbsolutePosition, MainCamera},
};
use bevy::{prelude::*, transform::TransformSystems};

pub fn world_slot(id: PlayerId) -> ModelSlot {
    if id == PlayerId::HOST {
        ModelSlot::new("spieler_host", "models/player/host.glb")
    } else {
        ModelSlot::new("spieler_gast", "models/player/guest.glb")
    }
}

#[derive(Component)]
struct EgoHand(bool);

#[derive(Resource)]
struct HandFallback {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(HandFallback {
        mesh: meshes.add(Capsule3d::new(0.055, 0.09)),
        material: materials.add(Color::srgb(0.12, 0.22, 0.27)),
    });
}

fn spawn_hands(
    mut commands: Commands,
    camera: Query<Entity, With<MainCamera>>,
    existing: Query<&EgoHand>,
    art: Res<HandFallback>,
) {
    let Some(camera) = camera.iter().next() else {
        return;
    };
    for right in [true, false] {
        if existing.iter().any(|hand| hand.0 == right) {
            continue;
        }
        let (key, path) = if right {
            ("ego_hand_r", "models/player/hand_r.glb")
        } else {
            ("ego_hand_l", "models/player/hand_l.glb")
        };
        commands
            .spawn((
                EgoHand(right),
                ModelSlot::new(key, path),
                Transform::default(),
                Visibility::Hidden,
                ChildOf(camera),
                DespawnOnExit(GameState::Playing),
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.mesh.clone()),
                MeshMaterial3d(art.material.clone()),
                Transform::from_xyz(if right { 0.05 } else { -0.05 }, -0.025, 0.03),
            ));
    }
}

/// Hands remain permanent children of the camera, so replacing a tool scene
/// cannot despawn or leave a stale hand. Tool and gloves use the same pose.
fn pose_hands(
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    motion: Res<ToolMotion>,
    packs: Option<Res<Jetpacks>>,
    prefs: Option<Res<Preferences>>,
    mut hands: Query<(&EgoHand, &mut Transform, &mut Visibility)>,
) {
    let player = players
        .get(local.0)
        .filter(|p| p.connected && p.vehicle.is_none());
    let active = *mode == InputMode::Play && *camera == CameraMode::Walk;
    for (hand, mut tr, mut visible) in &mut hands {
        let Some(player) = player.filter(|_| active) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        let side = if hand.0 { 1.0 } else { -1.0 };
        let animation = motion.pose(local.0);
        let grip = model_spec(&player.tool)
            .and_then(|spec| hand_grip(&player.tool, spec, hand.0, animation));
        if let Some(grip) = grip {
            tr.translation = ego_origin(&player.tool, animation) + animation.rotate * grip.local;
            tr.rotation = animation.rotate;
        } else {
            let thrust =
                if prefs.as_ref().is_some_and(|p| p.reduced_motion) || player.motion.grounded {
                    0.0
                } else {
                    packs
                        .as_ref()
                        .and_then(|p| p.state(local.0))
                        .map_or(0.0, |p| p.thrust)
                };
            tr.translation = Vec3::new(
                side * (0.33 - 0.022 * thrust),
                -0.48 + 0.075 * thrust,
                -0.62 + 0.018 * thrust,
            );
            tr.rotation =
                Quat::from_rotation_z(side * 0.16 * thrust) * Quat::from_rotation_x(-0.14 * thrust);
        }
    }
}

fn curl_fingers(
    root: Entity,
    right: bool,
    curl: f32,
    children: &Query<&Children>,
    joints: &mut Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    let side = if right { 1.0 } else { -1.0 };
    for node in children.iter_descendants(root) {
        let Ok((name, mut tr)) = joints.get_mut(node) else {
            continue;
        };
        if name.as_str().starts_with("Joint_Finger_") {
            let angle = if name.as_str().ends_with("_Tip") {
                curl * 0.76
            } else {
                curl
            };
            tr.rotation = Quat::from_rotation_y(-side * angle);
        }
    }
}

fn pose_fingers(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    motion: Res<ToolMotion>,
    roots: Query<(Entity, &EgoHand)>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    let Some(player) = players.get(local.0) else {
        return;
    };
    for (entity, hand) in &roots {
        let curl = model_spec(&player.tool)
            .and_then(|spec| hand_grip(&player.tool, spec, hand.0, motion.pose(local.0)))
            .map_or(0.12, |p| p.curl);
        curl_fingers(entity, hand.0, curl, &children, &mut joints);
    }
}

/// World actors carry props in front of their torso using padded two-bone
/// arm poses. Both view and prop use the same smoothed Avatar transform.
fn pose_partner_grips(
    players: Res<Players>,
    motion: Res<ToolMotion>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), Without<Avatar>>,
    avatars: Query<(Entity, &Avatar, &AbsolutePosition, &Transform), Without<ToolMount>>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    for (root, avatar, body_pos, body) in &avatars {
        let Some(player) = players.get(avatar.player) else {
            continue;
        };
        let prop = mounts
            .iter()
            .find(|(m, _, _)| !m.ego && m.player == avatar.player && m.key == player.tool);
        let spec = model_spec(&player.tool);
        let anim = motion.pose(avatar.player);
        for right in [true, false] {
            let side = if right { "R" } else { "L" };
            let grip = spec.and_then(|s| hand_grip(&player.tool, s, right, anim));
            let (arm, curl) = if let Some(((_, prop_pos, tool), grip)) = prop.zip(grip) {
                let relative = body.rotation.inverse() * tool.rotation;
                let origin = body.rotation.inverse() * (prop_pos.0 - body_pos.0).as_vec3();
                (
                    Some(arm_pose(right, origin + relative * grip.local, relative)),
                    grip.curl,
                )
            } else {
                (None, 0.12)
            };
            let shoulder_name = format!("Joint_Shoulder_{side}");
            let elbow_name = format!("Joint_Elbow_{side}");
            let hand_name = format!("Joint_Hand_{side}");
            let mut hand_root = None;
            for entity in children.iter_descendants(root) {
                let Ok((name, mut tr)) = joints.get_mut(entity) else {
                    continue;
                };
                if name.as_str() == shoulder_name {
                    if let Some(a) = arm {
                        tr.rotation = a.shoulder;
                    }
                } else if name.as_str() == elbow_name {
                    if let Some(a) = arm {
                        tr.rotation = a.elbow;
                    }
                } else if name.as_str() == hand_name {
                    tr.rotation = arm
                        .map_or(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), |a| {
                            a.hand
                        });
                    hand_root = Some(entity);
                }
            }
            if let Some(root) = hand_root {
                curl_fingers(root, right, curl, &children, &mut joints);
            }
        }
    }
}

pub struct PlayerModelsPlugin;
impl Plugin for PlayerModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, spawn_hands.run_if(in_state(GameState::Playing)))
            .add_systems(
                PostUpdate,
                (pose_hands, pose_fingers, pose_partner_grips)
                    .chain()
                    .after(ToolModelSet)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
