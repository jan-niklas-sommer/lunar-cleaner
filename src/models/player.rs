//! E41: Materialisierte Winteranzüge und lokale gepolsterte Griffhände.
use super::registry::{ModelFallback, ModelSlot};
use crate::{
    input::{CameraMode, InputMode},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, types::PlayerId},
    world_origin::MainCamera,
};
use bevy::prelude::*;

pub fn world_slot(id: PlayerId) -> ModelSlot {
    if id == PlayerId::HOST {
        ModelSlot::new("spieler_host", "models/player/host.glb")
    } else {
        ModelSlot::new("spieler_gast", "models/player/guest.glb")
    }
}

pub const RIGHT_GRIP: Vec3 = Vec3::new(0.25, -0.28, -0.45);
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

/// Gemeinsame Griffprobe: links nur beim beidhändigen Werkzeug am zweiten
/// Griff, sonst entspannt seitlich außerhalb des Fadenkreuzes.
fn left_grip(key: &str) -> Option<Vec3> {
    Some(match key {
        "feuerstock" => Vec3::new(-0.18, 0.02, -0.04),
        "doppel_unkrautbrenner" => Vec3::new(-0.16, 0.04, -0.25),
        "flammenwerfer" => Vec3::new(-0.11, 0.02, -0.18),
        "grosser_flammenwerfer" => Vec3::new(-0.17, 0.04, -0.31),
        "lava_gun" | "lavawerfer" => Vec3::new(-0.14, 0.03, -0.23),
        "plasmagewehr" | "plasmawerfer" => Vec3::new(-0.13, 0.03, -0.24),
        _ => return None,
    })
}

fn pose_hands(
    mut commands: Commands,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    camera_entity: Query<Entity, With<MainCamera>>,
    tool_mounts: Query<(Entity, &Name), (With<ModelSlot>, Without<EgoHand>)>,
    children: Query<&Children>,
    node_names: Query<&Name>,
    packs: Option<Res<Jetpacks>>,
    prefs: Option<Res<Preferences>>,
    mut hands: Query<(Entity, &EgoHand, &ChildOf, &mut Transform, &mut Visibility)>,
) {
    let Some(camera_entity) = camera_entity.iter().next() else {
        return;
    };
    let mount = tool_mounts
        .iter()
        .find(|(_, name)| name.as_str() == "EgoToolMount")
        .map(|(e, _)| e);
    let player = players
        .get(local.0)
        .filter(|p| p.connected && p.vehicle.is_none());
    let active = *mode == InputMode::Play && *camera == CameraMode::Walk;
    for (entity, hand, parent, mut tr, mut visible) in &mut hands {
        let Some(player) = player.filter(|_| active) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        let side = if hand.0 { 1.0 } else { -1.0 };
        let thrust = if prefs.as_ref().is_some_and(|p| p.reduced_motion) || player.motion.grounded {
            0.0
        } else {
            packs
                .as_ref()
                .and_then(|p| p.state(local.0))
                .map_or(0.0, |p| p.thrust)
        };
        let relaxed = Vec3::new(
            side * (0.33 - 0.022 * thrust),
            -0.48 + 0.075 * thrust,
            -0.62 + 0.018 * thrust,
        );
        let (target, translation) = if player.tool == "atem" {
            (camera_entity, relaxed)
        } else if hand.0 {
            mount.map_or((camera_entity, RIGHT_GRIP), |e| {
                let grip = if player.tool == "feuerstock" {
                    children
                        .iter_descendants(e)
                        .find(|&n| {
                            node_names
                                .get(n)
                                .is_ok_and(|name| name.as_str() == "Joint_Strike")
                        })
                        .unwrap_or(e)
                } else {
                    e
                };
                (grip, Vec3::ZERO)
            })
        } else if let Some(left) = left_grip(&player.tool) {
            mount.map_or((camera_entity, RIGHT_GRIP + left), |e| (e, left))
        } else {
            (camera_entity, relaxed)
        };
        if parent.parent() != target {
            commands.entity(entity).insert(ChildOf(target));
        }
        tr.translation = translation;
        tr.rotation = if target == camera_entity && translation == relaxed {
            Quat::from_rotation_z(side * 0.16 * thrust) * Quat::from_rotation_x(-0.14 * thrust)
        } else {
            Quat::IDENTITY
        };
    }
}

fn pose_fingers(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    roots: Query<(Entity, &EgoHand)>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform)>,
) {
    let Some(player) = players.get(local.0) else {
        return;
    };
    for (entity, hand) in &roots {
        let side = if hand.0 { 1.0 } else { -1.0 };
        let gripping = player.tool != "atem" && (hand.0 || left_grip(&player.tool).is_some());
        for node in children.iter_descendants(entity) {
            let Ok((name, mut tr)) = joints.get_mut(node) else {
                continue;
            };
            if name.as_str().starts_with("Joint_Finger_") {
                tr.rotation = Quat::from_rotation_y(side * if gripping { -0.55 } else { -0.12 });
            }
        }
    }
}
pub struct PlayerModelsPlugin;
impl Plugin for PlayerModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (spawn_hands, pose_hands, pose_fingers)
                .chain()
                .run_if(in_state(GameState::Playing)),
        );
    }
}
