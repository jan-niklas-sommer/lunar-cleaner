//! E44: import original transport models; joints follow the replicated fleet.
use crate::{
    balancing::Balancing,
    models::registry::{ModelReady, ModelSlot, anchor},
    planet::grid::PlanetGrid,
    session::types::{PlayerId, VehicleId},
    session::{GameState, LocalPlayer},
    vehicles::{
        drive::{CockpitView, DriveCameraSet},
        fleet::{Driver, Fleet, Vehicle, VehicleKind},
        gearbox::RoadGearboxes,
    },
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// A visual-only ancestor of the imported nodes; never part of replicated simulation.
#[derive(Component, Clone, Copy)]
pub struct VehicleModel(pub VehicleId);

pub fn slot(vehicle: &Vehicle) -> impl Bundle {
    let model = match vehicle.kind {
        VehicleKind::GKlasse => ModelSlot::new("g_klasse", "models/e226/gelaendewagen_lod0.glb")
            .with_lod("models/e226/gelaendewagen_lod1.glb", 32.)
            .with_lod("models/e226/gelaendewagen_lod2.glb", 95.),
        // The wing struts and tricycle landing gear need more distance than the car.
        VehicleKind::Cessna => ModelSlot::new("cessna", "models/e226/buschflugzeug_lod0.glb")
            .with_lod("models/e226/buschflugzeug_lod1.glb", 72.)
            .with_lod("models/e226/buschflugzeug_lod2.glb", 215.),
        _ => unreachable!("transport model must be a transport"),
    };
    (
        model,
        VehicleModel(vehicle.id),
        Transform::default(),
        Visibility::default(),
    )
}

/// Descendant lookup supports both LODs and the registry's scene container.
pub(super) fn vehicle_id(
    entity: Entity,
    parents: &Query<&ChildOf>,
    models: &Query<&VehicleModel>,
) -> Option<VehicleId> {
    let mut entity = entity;
    for _ in 0..24 {
        if let Ok(model) = models.get(entity) {
            return Some(model.0);
        }
        entity = parents.get(entity).ok()?.parent();
    }
    None
}

/// Visual articulation completes before the driver's camera samples its anchor.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VehicleArtSet;

/// Gauge and cabin articulation shared by both vehicle model families.
/// Visual movement only: no wheel position / host thaw plane is changed.
pub(super) fn animate_cabin(
    name: &str,
    transform: &mut Transform,
    v: &Vehicle,
    values: &Balancing,
    road: &RoadGearboxes,
    grid: &PlanetGrid,
    dt: f32,
) -> bool {
    let fraction = (v.speed.abs() / v.max_speed(values).max(0.001)).clamp(0.0, 1.0) as f32;
    if name == "Joint_Chassis" {
        // Gently compress the apparent suspension under real drive/brake effort and turn.
        // Wheel axles remain rooted in the ground-contact frame. The sampled clearance
        // envelope of the fenders permits this small independent cab tilt.
        let effort = road.get(v.id).map_or(0.0, |t| t.load);
        let braking = v.speed.abs() > 0.1 && v.intent.throttle as f64 * v.speed < 0.0;
        let pitch = if braking {
            -0.014
        } else {
            effort * 0.014 * v.speed.signum() as f32
        };
        let lean = v.intent.steer * fraction * 0.013;
        let target = Quat::from_rotation_z(lean) * Quat::from_rotation_x(pitch);
        transform.rotation = transform.rotation.slerp(target, 1.0 - (-8.0 * dt).exp());
        true
    } else if name == "Joint_Control" {
        let target = Quat::from_rotation_z(-v.intent.steer * 1.05);
        transform.rotation = transform.rotation.slerp(target, 1.0 - (-14.0 * dt).exp());
        true
    } else if let Some(kind) = name.strip_prefix("Joint_Gauge_") {
        let ratio = match kind {
            "Speed" => fraction,
            "Load" => road
                .get(v.id)
                .and_then(|t| {
                    values
                        .strassenantrieb
                        .get(v.kind.key())
                        .map(|p| t.rpm / p.max_rpm as f32)
                })
                .unwrap_or(0.0),
            "Energy" => (v.energy / v.capacity(values).max(0.001)).clamp(0.0, 1.0) as f32,
            "Height" => ((v.pos.length() - grid.radius()).max(0.0)
                / v.settings(values).flughoehe_m.unwrap_or(1.0).max(1.0))
            .clamp(0.0, 1.0) as f32,
            "Work" => {
                if v.working {
                    1.0
                } else {
                    0.0
                }
            }
            _ => return false,
        }
        .clamp(0.0, 1.0);
        let target = Quat::from_rotation_z((0.5 - ratio) * 1.5 * std::f32::consts::PI);
        // Initial orientation is neutral (0); the needle rapidly converges to actual state.
        transform.rotation = transform.rotation.slerp(target, 1.0 - (-14.0 * dt).exp());
        true
    } else {
        false
    }
}

#[derive(Component)]
struct SeatedDriver {
    vehicle: VehicleId,
    player: PlayerId,
    seat: Entity,
}

// Fleet is the sole seat owner. Standing avatars already omit seated players;
// this visual uses the same original suit rig, now in a real seated pose.
fn sync_drivers(
    mut commands: Commands,
    fleet: Res<Fleet>,
    local: Res<LocalPlayer>,
    cockpit: Res<CockpitView>,
    roots: Query<(Entity, &VehicleModel), With<ModelReady>>,
    children: Query<&Children>,
    names: Query<(&Name, &InheritedVisibility)>,
    mut existing: Query<(Entity, &SeatedDriver, &mut Visibility)>,
) {
    let mut wanted = BTreeMap::new();
    for (root, model) in &roots {
        let Some(v) = fleet.all.get(&model.0) else {
            continue;
        };
        let Some(Driver::Player(player)) = v.driver else {
            continue;
        };
        let Some(seat) = children.iter_descendants(root).find(|node| {
            names.get(*node).is_ok_and(|(name, visibility)| {
                visibility.get() && name.as_str() == anchor::SEAT_DRIVER
            })
        }) else {
            continue;
        };
        let visible = if player == local.0 && cockpit.active {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        wanted.insert(v.id, (player, seat, visible));
    }
    let mut seen = BTreeSet::new();
    for (entity, pilot, mut visible) in &mut existing {
        let Some(&(player, seat, target)) = wanted.get(&pilot.vehicle) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        if player != pilot.player || seat != pilot.seat || !seen.insert(pilot.vehicle) {
            commands.entity(entity).try_despawn();
            continue;
        }
        visible.set_if_neq(target);
    }
    for (vehicle, (player, seat, visible)) in wanted {
        if seen.contains(&vehicle) {
            continue;
        }
        let (key, path) = if player == PlayerId::HOST {
            ("fahrer_host", "models/player/host_seated.glb")
        } else {
            ("fahrer_gast", "models/player/guest_seated.glb")
        };
        commands.spawn((
            Name::new("Fahrer"),
            SeatedDriver {
                vehicle,
                player,
                seat,
            },
            ModelSlot::new(key, path),
            ChildOf(seat),
            Transform::IDENTITY,
            visible,
        ));
    }
}

/// Solve the two rigid joints of the original suit (upper arm .31 m,
/// forearm .27 m) to an actual imported grip. Keep elbow below wrist and
/// near the torso instead of using an unconstrained pose through the doors.
/// The tiny safety margin avoids singular fully-extended arms.
fn seated_arm(side: f32, target: Vec3) -> (Quat, Quat) {
    let shoulder = Vec3::new(side * 0.28, 0.45, 0.0);
    let offset = target - shoulder;
    let direction = offset.try_normalize().unwrap_or(Vec3::NEG_Z);
    let (a, b) = (0.31_f32, 0.27_f32);
    let length = offset.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
    let middle = (a * a - b * b + length * length) / (2.0 * length);
    let bend = Vec3::new(side * 0.04, -1.0, 0.2);
    let plane = (bend - direction * bend.dot(direction))
        .try_normalize()
        .unwrap_or(Vec3::X);
    let elbow = direction * middle + plane * (a * a - middle * middle).max(0.0).sqrt();
    let upper = Quat::from_rotation_arc(Vec3::NEG_Y, elbow.normalize());
    let lower = Quat::from_rotation_arc(Vec3::NEG_Y, (direction * length - elbow).normalize());
    (upper, upper.inverse() * lower)
}

fn animate_seated_arms(
    fleet: Res<Fleet>,
    roots: Query<(Entity, &VehicleModel), With<ModelReady>>,
    children: Query<&Children>,
    names: Query<(&Name, &InheritedVisibility)>,
    mut transforms: ParamSet<(Query<&Transform>, Query<&mut Transform>)>,
) {
    for (root, model) in &roots {
        let Some(v) = fleet.all.get(&model.0) else {
            continue;
        };
        let seat_name = match v.driver {
            Some(Driver::Player(_)) => anchor::SEAT_DRIVER,
            Some(Driver::Helper) => anchor::SEAT_HELPER,
            None => continue,
        };
        let find = |label: &str| {
            children.iter_descendants(root).find(|node| {
                names
                    .get(*node)
                    .is_ok_and(|(name, visibility)| visibility.get() && name.as_str() == label)
            })
        };
        let (Some(seat), Some(control)) = (find(seat_name), find("Joint_Control")) else {
            continue;
        };
        let grip_l = find("ControlGrip_L");
        let grip_r = find("ControlGrip_R");
        // Both seat and control are siblings under the original cab articulation.
        // Coordinates below are therefore pelvis-relative and independent of world origin.
        let (left, right) = {
            let read = transforms.p0();
            let (Ok(seat_tr), Ok(control_tr)) = (read.get(seat), read.get(control)) else {
                continue;
            };
            let target = |grip: Option<Entity>, side: f32| {
                let grip = grip
                    .and_then(|e| read.get(e).ok())
                    .map_or(Vec3::new(side * 0.165, 0.0, 0.035), |t| t.translation);
                let relative = seat_tr.rotation.inverse()
                    * (control_tr.transform_point(grip) - seat_tr.translation);
                seated_arm(side, relative)
            };
            (target(grip_l, -1.0), target(grip_r, 1.0))
        };
        let mut write = transforms.p1();
        for joint in children.iter_descendants(seat) {
            let Ok((name, _)) = names.get(joint) else {
                continue;
            };
            let orientation = match name.as_str() {
                "Joint_Shoulder_L" => left.0,
                "Joint_Elbow_L" => left.1,
                "Joint_Shoulder_R" => right.0,
                "Joint_Elbow_R" => right.1,
                _ => continue,
            };
            if let Ok(mut transform) = write.get_mut(joint) {
                transform.rotation = orientation;
            }
        }
    }
}

pub struct TransportModelsPlugin;
impl Plugin for TransportModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            animate
                .in_set(VehicleArtSet)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            Update,
            (sync_drivers, animate_seated_arms)
                .chain()
                .after(DriveCameraSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn animate(
    time: Res<Time>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    road: Res<RoadGearboxes>,
    parents: Query<&ChildOf>,
    models: Query<&VehicleModel>,
    mut joints: Query<(Entity, &Name, &mut Transform)>,
) {
    for (entity, name, mut transform) in &mut joints {
        let name = name.as_str();
        if !name.starts_with("Joint_") {
            continue;
        }
        let Some(v) = vehicle_id(entity, &parents, &models).and_then(|id| fleet.all.get(&id))
        else {
            continue;
        };
        let radius = match v.kind {
            VehicleKind::GKlasse => 0.48,
            VehicleKind::Cessna => {
                // Visual tyre radii of the imported model, not terrain collision radii.
                if name.ends_with("_N") { 0.30 } else { 0.37 }
            }
            _ => continue,
        };
        if animate_cabin(
            name,
            &mut transform,
            v,
            &values,
            &road,
            &grid,
            time.delta_secs(),
        ) {
            continue;
        }
        if name.starts_with("Joint_Wheel_") {
            if v.kind != VehicleKind::Cessna || !v.flying {
                transform.rotate_local_x((-v.speed as f32 / radius) * time.delta_secs());
            }
        } else if name.starts_with("Joint_Steer_") {
            let turn = if v.kind == VehicleKind::Cessna && v.flying {
                0.0
            } else {
                v.intent.steer
            };
            transform.rotation = Quat::from_rotation_y(-turn * 0.42);
        } else if name == "Joint_Propeller"
            && v.kind == VehicleKind::Cessna
            && (v.driver.is_some() || v.flying)
        {
            transform.rotate_local_z(-(12.0 + v.speed.abs() as f32 * 0.4) * time.delta_secs());
        }
    }
}

#[cfg(test)]
mod cockpit_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{point, values, vehicle};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn plane_uses_three_authored_lods_and_keeps_its_game_id() {
        let airplane = vehicle(VehicleKind::Cessna, point(1_000.0, 0.0));
        let mut world = World::new();
        let entity = world.spawn(slot(&airplane));
        assert_eq!(
            entity.get::<ModelSlot>(),
            Some(
                &ModelSlot::new("cessna", "models/e226/buschflugzeug_lod0.glb")
                    .with_lod("models/e226/buschflugzeug_lod1.glb", 72.)
                    .with_lod("models/e226/buschflugzeug_lod2.glb", 215.)
            ),
        );
        assert_eq!(entity.get::<VehicleModel>().unwrap().0, airplane.id);
    }

    #[test]
    fn driver_hand_reaches_the_real_steering_grip_without_overextension() {
        for side in [-1.0, 1.0] {
            for turn in [-1.05, 0.0, 1.05] {
                let target = Vec3::new(0.0, 0.30, -0.52)
                    + Quat::from_rotation_z(turn) * Vec3::new(side * 0.165, 0.0, 0.035);
                let (upper, lower) = seated_arm(side, target);
                let shoulder = Vec3::new(side * 0.28, 0.45, 0.0);
                let elbow = shoulder + upper * Vec3::NEG_Y * 0.31;
                let wrist = elbow + upper * lower * Vec3::NEG_Y * 0.27;
                assert!(((elbow - shoulder).length() - 0.31).abs() < 1e-5);
                assert!(((wrist - elbow).length() - 0.27).abs() < 1e-5);
                assert!(
                    wrist.distance(target) < 0.035,
                    "grip gap {} for {side} {turn}",
                    wrist.distance(target)
                );
            }
        }
    }

    #[test]
    fn exact_fleet_driver_visible_to_other_player_and_hidden_in_own_cockpit() {
        let mut world = World::new();
        let b = values();
        let mut v = vehicle(VehicleKind::GKlasse, point(b.welt.radius_m as f64, 0.0));
        v.driver = Some(Driver::Player(PlayerId::HOST));
        let id = v.id;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        world.insert_resource(fleet);
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        world.init_resource::<CockpitView>();
        let root = world
            .spawn((
                VehicleModel(id),
                ModelReady,
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        let seat = world
            .spawn((
                Name::new(anchor::SEAT_DRIVER),
                Transform::default(),
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                ChildOf(root),
            ))
            .id();
        world.run_system_once(sync_drivers).unwrap();
        let mut q = world.query::<(&SeatedDriver, &Visibility)>();
        assert_eq!(q.iter(&world).count(), 1);
        assert!(q.iter(&world).all(|(p, vis)| p.player == PlayerId::HOST
            && p.seat == seat
            && *vis == Visibility::Inherited));
        world.resource_mut::<CockpitView>().active = true;
        world.run_system_once(sync_drivers).unwrap();
        assert!(q.iter(&world).all(|(_, vis)| *vis == Visibility::Hidden));
        world
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .driver = Some(Driver::Player(PlayerId::GUEST));
        world.run_system_once(sync_drivers).unwrap();
        assert_eq!(q.iter(&world).count(), 1);
        assert!(
            q.iter(&world)
                .all(|(p, vis)| p.player == PlayerId::GUEST && *vis == Visibility::Inherited)
        );
        world
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .driver = None;
        world.run_system_once(sync_drivers).unwrap();
        assert_eq!(q.iter(&world).count(), 0);
    }
}
