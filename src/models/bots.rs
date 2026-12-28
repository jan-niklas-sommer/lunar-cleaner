//! E46: Robotergehäuse, Bewegungssignale und ein Pilot pro Helferauftrag.
use super::registry::{ModelFallback, ModelSlot, anchor};
use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::Balancing,
    palette,
    session::{
        GameState, SnapshotEpoch,
        types::{RobotId, VehicleId},
    },
    vehicles::{
        drive::VehicleVisual,
        fleet::{Driver, Fleet, VehicleKind},
    },
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Component)]
pub struct RobotModelId(pub RobotId);

pub fn robot_slot(big: bool, width: f32) -> ModelSlot {
    let (slot, base) = if big {
        (
            ModelSlot::new("grosser_roboter", "models/bots/grosser_roboter.glb")
                .with_lod("models/bots/grosser_roboter_lod1.glb", 42.)
                .with_lod("models/bots/grosser_roboter_lod2.glb", 125.),
            3.0,
        )
    } else {
        (
            ModelSlot::new("kleiner_roboter", "models/bots/kleiner_roboter.glb")
                .with_lod("models/bots/kleiner_roboter_lod1.glb", 22.)
                .with_lod("models/bots/kleiner_roboter_lod2.glb", 65.),
            1.0,
        )
    };
    slot.with_scale(Vec3::splat(width / base))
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
    let working = lamp(palette::ACCENT_TEAL);
    let waiting = lamp(palette::SIGNAL_AMBER);
    let idle = lamp(Color::srgb_u8(0xBE, 0xCE, 0xD5));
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
    values: Res<Balancing>,
    epoch: Res<SnapshotEpoch>,
    mut last_epoch: Local<Option<u64>>,
    mut phases: Local<BTreeMap<RobotId, (DVec3, f32)>>,
    art: Res<RobotArt>,
    roots: Query<(Entity, &RobotModelId)>,
    children: Query<&Children>,
    mut joints: Query<(
        &Name,
        &mut Transform,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
        Option<&mut Visibility>,
    )>,
) {
    if *last_epoch != Some(epoch.0) {
        phases.clear();
        *last_epoch = Some(epoch.0);
    }
    phases.retain(|id, _| robots.all.contains_key(id));
    for (root, id) in &roots {
        let Some(robot) = robots.all.get(&id.0) else {
            continue;
        };
        let big = robot.key == "grosser_roboter";
        let model_w = if big { 3. } else { 1. };
        let real_w = if big {
            values.automatisierung.grosser_roboter.breite_m
        } else {
            values.automatisierung.kleiner_roboter.breite_m
        };
        let (old, phase) = phases.entry(id.0).or_insert((robot.pos, 0.));
        let delta = robot.pos - *old;
        if delta.length() < real_w.max(0.1) * 5. && real_w > 0. {
            *phase = (*phase + (delta.dot(robot.forward) / (0.11 * real_w)) as f32)
                .rem_euclid(std::f32::consts::TAU);
        } else {
            *phase = 0.;
        }
        *old = robot.pos;
        let color = if robot.working {
            &art.working
        } else if robot.hex.is_some() {
            &art.waiting
        } else {
            &art.idle
        };
        for node in children.iter_descendants(root) {
            let Ok((name, mut tr, material, visibility)) = joints.get_mut(node) else {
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
            if name.as_str().starts_with("WheelSpin_") {
                tr.rotation = Quat::from_rotation_x(*phase);
            }
            if let Some(i) = name
                .as_str()
                .strip_prefix("Status signal_")
                .and_then(|i| i.parse::<u8>().ok())
            {
                // Three moving bars = real work, two static bars = programmed
                // but waiting, single horizontal dash = no assignment.
                let visible = robot.working || if robot.hex.is_some() { i < 2 } else { i == 0 };
                if let Some(mut vis) = visibility {
                    vis.set_if_neq(if visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
                let (x, sx, sy) = if robot.working {
                    (
                        (i as f32 - 1.) * model_w * 0.086,
                        1.,
                        0.58 + 0.42 * (time.elapsed_secs() * 8. - i as f32 * 1.6).cos().abs(),
                    )
                } else if robot.hex.is_some() {
                    ((i as f32 - 0.5) * model_w * 0.10, 0.85, 1.)
                } else {
                    (0., 2.8, 0.24)
                };
                tr.translation.x = x;
                tr.scale = Vec3::new(sx, sy, 1.);
                if let Some(mut material) = material
                    && material.0 != *color
                {
                    material.0 = color.clone();
                }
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
    super::work::seat_anchor(kind)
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
                ModelSlot::new("fahrzeughelfer", "models/bots/helper.glb")
                    .with_lod("models/bots/helper_lod1.glb", 15.)
                    .with_lod("models/bots/helper_lod2.glb", 45.),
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
