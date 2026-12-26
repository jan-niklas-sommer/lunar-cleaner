//! E46: Robotergehäuse, Bewegungssignale und ein Pilot pro Helferauftrag.
use super::registry::{ModelFallback, ModelSlot, anchor};
use crate::{
    automation::{drivers::Helpers, robots::Robots},
    session::{
        GameState,
        types::{RobotId, VehicleId},
    },
    vehicles::{
        drive::VehicleVisual,
        fleet::{Driver, Fleet, VehicleKind},
    },
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Component)]
pub struct RobotModelId(pub RobotId);

pub fn robot_slot(big: bool, width: f32) -> ModelSlot {
    let (key, path, base) = if big {
        ("grosser_roboter", "models/bots/grosser_roboter.glb", 3.0)
    } else {
        ("kleiner_roboter", "models/bots/kleiner_roboter.glb", 1.0)
    };
    ModelSlot::new(key, path).with_scale(Vec3::splat(width / base))
}

#[derive(Resource)]
struct RobotArt {
    waiting: Handle<StandardMaterial>,
    working: Handle<StandardMaterial>,
    idle: Handle<StandardMaterial>,
    pilot_mesh: Handle<Mesh>,
    pilot_mat: Handle<StandardMaterial>,
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut lamp = |c: Color| {
        materials.add(StandardMaterial {
            base_color: c,
            emissive: c.to_linear() * 0.6,
            ..default()
        })
    };
    let working = lamp(Color::srgb(0.10, 0.86, 0.45));
    let waiting = lamp(Color::srgb(1.0, 0.60, 0.06));
    let idle = lamp(Color::srgb(0.12, 0.25, 0.40));
    commands.insert_resource(RobotArt {
        working,
        waiting,
        idle,
        pilot_mesh: meshes.add(Capsule3d::new(0.18, 0.43)),
        pilot_mat: materials.add(Color::srgb(0.10, 0.58, 0.54)),
    });
}

fn animate_robots(
    time: Res<Time>,
    robots: Res<Robots>,
    art: Res<RobotArt>,
    roots: Query<(Entity, &RobotModelId)>,
    children: Query<&Children>,
    mut joints: Query<(
        &Name,
        &mut Transform,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
    )>,
) {
    for (root, id) in &roots {
        let Some(robot) = robots.all.get(&id.0) else {
            continue;
        };
        let color = if robot.working {
            &art.working
        } else if robot.hex.is_some() {
            &art.waiting
        } else {
            &art.idle
        };
        for node in children.iter_descendants(root) {
            let Ok((name, mut tr, material)) = joints.get_mut(node) else {
                continue;
            };
            if name.as_str().starts_with("NozzlePivot") {
                // Schwenkgabel ist breit genug für +/- 6 Grad Blattbewegung.
                tr.rotation = Quat::from_rotation_x(if robot.working {
                    (time.elapsed_secs() * 5.0).sin() * 0.105
                } else {
                    0.0
                });
            }
            if name.as_str() == "Status signal"
                && let Some(mut material) = material
                && material.0 != *color
            {
                material.0 = color.clone();
            }
        }
    }
}

#[derive(Component, Clone, Copy)]
struct PilotView {
    vehicle: VehicleId,
    seat: Entity,
}

// Stabile Referenz nur solange das GLB lädt; nach dem Import übernimmt der
// benannte Sitzanker, auch beim LOD-Wechsel. Maße sind lokale Art-Koordinaten.
fn loading_seat(kind: VehicleKind) -> Vec3 {
    match kind {
        VehicleKind::Unimog => Vec3::new(-0.52, 1.85, -1.50),
        VehicleKind::Hovercraft => Vec3::new(-0.60, 1.35, -1.80),
        VehicleKind::Raumschiff => Vec3::new(-0.65, 2.25, -5.20),
        _ => Vec3::ZERO,
    }
}

fn sync_pilots(
    mut commands: Commands,
    helpers: Res<Helpers>,
    fleet: Res<Fleet>,
    art: Res<RobotArt>,
    vehicles: Query<(Entity, &VehicleVisual)>,
    names: Query<(&Name, &InheritedVisibility)>,
    children: Query<&Children>,
    existing: Query<(Entity, &PilotView)>,
) {
    let mut wanted = BTreeMap::new();
    for (entity, visual) in &vehicles {
        let Some(v) = fleet.all.get(&visual.0) else {
            continue;
        };
        if !helpers.assigned.contains_key(&v.id) || !matches!(v.driver, Some(Driver::Helper)) {
            continue;
        }
        let seat = children.iter_descendants(entity).find(|&node| {
            names
                .get(node)
                .is_ok_and(|(n, visible)| visible.get() && n.as_str() == anchor::SEAT_HELPER)
        });
        let (parent, transform) = seat.map_or(
            (entity, Transform::from_translation(loading_seat(v.kind))),
            |n| (n, Transform::IDENTITY),
        );
        wanted.entry(v.id).or_insert((parent, transform));
    }
    let mut seen = BTreeSet::new();
    for (entity, pilot) in &existing {
        let Some(&(parent, tr)) = wanted.get(&pilot.vehicle) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        if !seen.insert(pilot.vehicle) {
            commands.entity(entity).try_despawn();
        } else if parent != pilot.seat {
            commands.entity(entity).insert((
                PilotView {
                    vehicle: pilot.vehicle,
                    seat: parent,
                },
                ChildOf(parent),
                tr,
            ));
        }
    }
    for (vehicle, (parent, transform)) in wanted {
        if seen.contains(&vehicle) {
            continue;
        }
        commands
            .spawn((
                Name::new("Fahrzeughelfer"),
                PilotView {
                    vehicle,
                    seat: parent,
                },
                ModelSlot::new("fahrzeughelfer", "models/bots/helper.glb"),
                ChildOf(parent),
                transform,
                Visibility::Inherited,
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.pilot_mesh.clone()),
                MeshMaterial3d(art.pilot_mat.clone()),
                Transform::from_xyz(0.0, 0.40, 0.0),
            ));
    }
}

pub struct BotModelsPlugin;
impl Plugin for BotModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (animate_robots, sync_pilots).run_if(in_state(GameState::Playing)),
        );
    }
}
