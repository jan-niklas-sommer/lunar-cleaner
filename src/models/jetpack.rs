//! E84: fictional, decorative backpack attached to the existing winter suit.
//! Root and light-pod anchors are purely visual and never alter collision.
use super::registry::{ModelFallback, ModelSlot};
use crate::{
    balancing::Balancing,
    input::{CameraMode, InputMode},
    player::{avatar::Avatar, controller::ControllerSet, jetpack::Jetpacks},
    session::{GameState, LocalPlayer, Players, SnapshotEpoch, types::PlayerId},
};
use bevy::prelude::*;

pub const BACK_MOUNT: Vec3 = Vec3::new(0.0, 1.18, 0.29);
pub const POD_END: Vec3 = Vec3::new(0.0, -0.171, 0.0);

#[derive(Component)]
pub struct JetpackMount {
    pub player: PlayerId,
    pub power: f32,
    pub angle: f32,
    pub flash: f32,
    epoch: Option<u64>,
    ignition: Option<u32>,
}
#[derive(Resource)]
struct PackFallback {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JetpackModelSet;

pub struct JetpackModelsPlugin;
impl Plugin for JetpackModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (spawn, pose, swap_backpack)
                .chain()
                .after(ControllerSet)
                .in_set(JetpackModelSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(PackFallback {
        mesh: meshes.add(Cuboid::new(0.42, 0.46, 0.24)),
        material: materials.add(Color::srgb(0.12, 0.25, 0.31)),
    });
}

fn spawn(
    mut commands: Commands,
    packs: Res<Jetpacks>,
    avatars: Query<(Entity, &Avatar)>,
    mounts: Query<&JetpackMount>,
    art: Res<PackFallback>,
) {
    if !packs.unlocked {
        return;
    }
    for (entity, avatar) in &avatars {
        if mounts.iter().any(|m| m.player == avatar.player) {
            continue;
        }
        commands
            .spawn((
                Name::new("JetpackMount"),
                JetpackMount {
                    player: avatar.player,
                    power: 0.0,
                    angle: 0.0,
                    flash: 0.0,
                    epoch: None,
                    ignition: None,
                },
                ModelSlot::new("jetpack", "models/jetpack/jetpack.glb"),
                Transform::from_translation(BACK_MOUNT),
                Visibility::Hidden,
                ChildOf(entity),
                DespawnOnExit(GameState::Playing),
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.mesh.clone()),
                MeshMaterial3d(art.material.clone()),
                Transform::from_xyz(0.0, 0.0, 0.12),
            ));
    }
}

/// Same decorative pivot and orientation for imported nodes and attached FX.
pub fn pod_ray(side: f32, angle: f32) -> (Vec3, Vec3) {
    let rot = Quat::from_rotation_x(angle);
    (
        Vec3::new(side * 0.29, -0.06, 0.20) + rot * POD_END,
        rot * Vec3::NEG_Y,
    )
}

fn pose(
    time: Res<Time>,
    values: Res<Balancing>,
    packs: Res<Jetpacks>,
    epoch: Res<SnapshotEpoch>,
    players: Res<Players>,
    me: Res<LocalPlayer>,
    input: Res<InputMode>,
    camera: Res<CameraMode>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), Without<JetpackMount>>,
    mut mounts: Query<(Entity, &mut JetpackMount, &mut Visibility)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (root, mut mount, mut visible) in &mut mounts {
        let p = players.get(mount.player);
        let pack = packs.state(mount.player);
        let worn = p.is_some_and(|p| p.connected && p.vehicle.is_none()) && pack.is_some();
        visible.set_if_neq(if worn {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let eligible = worn
            && p.is_some_and(|p| !p.motion.grounded)
            && (mount.player != me.0 || (*input == InputMode::Play && *camera == CameraMode::Walk));
        let power = if eligible {
            pack.map_or(0.0, |p| p.thrust)
        } else {
            0.0
        };
        let seq = pack.map(|p| p.ignition_seq);
        if mount.epoch != Some(epoch.0) || !worn {
            mount.epoch = Some(epoch.0);
            mount.flash = 0.0;
            mount.angle = 0.0;
        } else if power > 0.0 && mount.ignition.is_some() && mount.ignition != seq {
            mount.flash = 1.0;
        }
        mount.ignition = seq;
        mount.power = power.clamp(0.0, 1.0);
        mount.flash = if power > 0.0 {
            (mount.flash - dt * 6.0).max(0.0)
        } else {
            0.0
        };
        let speed =
            p.map_or(0.0, |p| p.motion.velocity.length()) / values.jetpack.lufttempo_m_pro_s;
        let target = -0.24 * speed.clamp(0.0, 1.0) as f32 * mount.power;
        mount.angle += (target - mount.angle) * (1.0 - (-dt * 12.0).exp());
        for node in children.iter_descendants(root) {
            let Ok((name, mut tr)) = joints.get_mut(node) else {
                continue;
            };
            if matches!(name.as_str(), "Joint_Nozzle_R" | "Joint_Nozzle_L") {
                tr.rotation = Quat::from_rotation_x(mount.angle);
            }
        }
    }
}

/// The canvas backpack and the jetpack share the same place on the back.
fn swap_backpack(
    packs: Res<Jetpacks>,
    avatars: Query<(Entity, &Avatar)>,
    children: Query<&Children>,
    mut parts: Query<(&Name, &mut Visibility), (Without<JetpackMount>, Without<Avatar>)>,
) {
    for (root, avatar) in &avatars {
        let wanted = if packs.state(avatar.player).is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        for node in children.iter_descendants(root) {
            if let Ok((name, mut visible)) = parts.get_mut(node)
                && name.as_str() == "Rucksack"
            {
                visible.set_if_neq(wanted);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emitters_follow_the_visual_pivot() {
        for side in [-1.0, 1.0] {
            for a in [0.0, -0.12, -0.24] {
                let (start, direction) = pod_ray(side, a);
                let pivot = Vec3::new(side * 0.29, -0.06, 0.20);
                assert!(((start - pivot).length() - POD_END.length()).abs() < 1e-6);
                assert!((direction.length() - 1.0).abs() < 1e-6);
                assert!(start.z > 0.15 && direction.y < -0.95);
                assert!(((start - pivot).normalize() - direction).length() < 1e-6);
            }
        }
    }
}
