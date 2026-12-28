//! E44: import original transport models; joints follow the replicated fleet.
use crate::{
    balancing::Balancing,
    economy::research::ResearchState,
    models::registry::{ModelReady, ModelSlot, anchor},
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::types::{PlayerId, VehicleId},
    session::{GameState, LocalPlayer},
    vehicles::{
        cockpit::{self, CockpitSample},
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
    _grid: &PlanetGrid,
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
    } else {
        // Both existing transport/work articulation callers stop here for
        // actual gauges/steering. The common system below is their sole owner.
        name == "Joint_Control" || name.starts_with("Joint_Gauge_")
    }
}

/// One confirmed E134 telemetry sample per vehicle that actually has a
/// loaded gauge/control node. No per-node terrain/research/gearbox queries.
/// Can also be read by existing HUD later; no second presentation or renderer.
#[derive(Resource, Default)]
pub(crate) struct InstrumentSamples {
    values: BTreeMap<VehicleId, Option<CockpitSample>>,
    floor_queries: usize,
}
impl InstrumentSamples {
    /// Same actual per-frame sample as the physical instrument joints.
    /// No second ground ray, cap calculation or fabricated zero.
    pub(crate) fn get(&self, id: VehicleId) -> Option<CockpitSample> {
        self.values.get(&id).copied().flatten()
    }
}
fn animate_instruments(
    time: Res<Time>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    home: Option<Res<crate::game::home_base::HomeBase>>,
    research: Option<Res<ResearchState>>,
    powertrain: Option<Res<crate::vehicles::powertrain_parts::PowertrainState>>,
    road: Res<RoadGearboxes>,
    (parents, models, ready): (
        Query<&ChildOf>,
        Query<&VehicleModel>,
        Query<(Entity, &VehicleModel), With<ModelReady>>,
    ),
    mut joints: Query<(Entity, &Name, &mut Transform)>,
    mut samples: ResMut<InstrumentSamples>,
) {
    samples.values.clear();
    samples.floor_queries = 0;
    // Gate on a truly imported drawable model. Hidden pending LOD nodes may
    // receive the same cached real instrument pose before atomic activation.
    let loaded: BTreeSet<_> = ready.iter().map(|(_, m)| m.0).collect();
    let samples = &mut *samples;
    for (entity, name, mut transform) in &mut joints {
        let name = name.as_str();
        if name != "Joint_Control" && !name.starts_with("Joint_Gauge_") {
            continue;
        }
        let Some(id) = vehicle_id(entity, &parents, &models).filter(|id| loaded.contains(id))
        else {
            continue;
        };
        let Some(v) = fleet.all.get(&id) else {
            continue;
        };
        let sample = samples.values.entry(id).or_insert_with(|| {
            let floor = if matches!(v.kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
                samples.floor_queries += 1;
                cockpit::sample_ground_radius_with_station(
                    v,
                    &grid,
                    ice.as_deref(),
                    home.as_deref(),
                )
            } else {
                None
            };
            CockpitSample::from_vehicle_upgraded(
                v,
                &values,
                &road,
                research.as_deref(),
                floor,
                powertrain.as_deref(),
            )
        });
        if let Some(sample) = sample.as_ref() {
            cockpit::animate_joint(name, &mut transform, sample, time.delta_secs());
        }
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
    strategy: Option<Res<crate::planet::strategy_camera_runtime::StrategyCameraRuntime>>,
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
        let visible = if player == local.0 && cockpit.active && !strategy.as_deref().is_some_and(|r| r.claims_map()) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        wanted.insert(v.id, (player, seat, visible, v.kind));
    }
    let mut seen = BTreeSet::new();
    for (entity, pilot, mut visible) in &mut existing {
        let Some(&(player, seat, target, _)) = wanted.get(&pilot.vehicle) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        if player != pilot.player || seat != pilot.seat || !seen.insert(pilot.vehicle) {
            commands.entity(entity).try_despawn();
            continue;
        }
        visible.set_if_neq(target);
    }
    for (vehicle, (player, seat, visible, kind)) in wanted {
        if seen.contains(&vehicle) {
            continue;
        }
        let slot = if player == PlayerId::HOST {
            ModelSlot::new("fahrer_host", "models/player/host_seated.glb")
                .with_lod("models/player/host_seated_lod1.glb", 9.)
                .with_lod("models/player/host_seated_lod2.glb", 30.)
        } else {
            ModelSlot::new("fahrer_gast", "models/player/guest_seated.glb")
                .with_lod("models/player/guest_seated_lod1.glb", 9.)
                .with_lod("models/player/guest_seated_lod2.glb", 30.)
        };
        commands.spawn((
            Name::new("Fahrer"),
            SeatedDriver {
                vehicle,
                player,
                seat,
            },
            slot,
            ChildOf(seat),
            Transform::from_translation(driver_fit(kind).shift),
            visible,
        ));
    }
}

/// Purely visual fit of the winter suit to each original cab.
#[derive(Clone, Copy)]
struct DriverFit {
    /// Figure relative to the seat anchor.
    shift: Vec3,
    /// How far the rim or yoke leans away from vertical at the hands (rad).
    lean: f32,
    /// Turns both wrists inwards, away from a close door (rad).
    toe: f32,
    /// Sideways bend of the elbows; negative keeps them close to the body.
    elbow: f32,
}
fn driver_fit(kind: VehicleKind) -> DriverFit {
    let (shift, lean, toe, elbow) = match kind {
        VehicleKind::GKlasse => (Vec3::ZERO, 0.72, 0., 0.04),
        VehicleKind::Unimog => (Vec3::ZERO, 0.55, 0., 0.04),
        VehicleKind::Hovercraft => (Vec3::new(0., 0., -0.09), 0.62, 0., 0.04),
        VehicleKind::Cessna => (Vec3::new(0.05, 0., -0.05), 0., 0.75, -0.5),
        VehicleKind::Raumschiff => (Vec3::new(0., 0., -0.06), 0., 0., 0.04),
    };
    DriverFit {
        shift,
        lean,
        toe,
        elbow,
    }
}

/// Winter glove: the wrist joint sits beside the bar held by its fingers.
fn glove_on_bar(side: f32, bar: Vec3, rotation: Quat) -> Vec3 {
    bar - rotation * Vec3::new(-side * 0.039, 0., 0.008)
}

/// Solve the two rigid joints of the original suit (upper arm .31 m,
/// forearm .27 m) to an actual imported grip. Keep elbow below wrist and
/// near the torso instead of using an unconstrained pose through the doors.
/// The tiny safety margin avoids singular fully-extended arms.
fn seated_arm(side: f32, target: Vec3, elbow: f32) -> (Quat, Quat) {
    let shoulder = Vec3::new(side * 0.28, 0.45, 0.0);
    let offset = target - shoulder;
    let direction = offset.try_normalize().unwrap_or(Vec3::NEG_Z);
    let (a, b) = (0.31_f32, 0.27_f32);
    let length = offset.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
    let middle = (a * a - b * b + length * length) / (2.0 * length);
    let bend = Vec3::new(side * elbow, -1.0, 0.2);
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
        let pilot = matches!(v.driver, Some(Driver::Player(_)));
        let fit = driver_fit(v.kind);
        let (left, right, hand_l, hand_r) = {
            let read = transforms.p0();
            let (Ok(seat_tr), Ok(control_tr)) = (read.get(seat), read.get(control)) else {
                continue;
            };
            let hand = seat_tr.rotation.inverse()
                * control_tr.rotation
                * Quat::from_rotation_x(-fit.lean);
            let hand = |side: f32| hand * Quat::from_rotation_y(-side * fit.toe);
            let target = |grip: Option<Entity>, side: f32| {
                let grip = grip
                    .and_then(|e| read.get(e).ok())
                    .map_or(Vec3::new(side * 0.165, 0.0, 0.035), |t| t.translation);
                let mut relative = seat_tr.rotation.inverse()
                    * (control_tr.transform_point(grip) - seat_tr.translation);
                if pilot {
                    relative = glove_on_bar(side, relative - fit.shift, hand(side));
                }
                seated_arm(side, relative, if pilot { fit.elbow } else { 0.04 })
            };
            (
                target(grip_l, -1.0),
                target(grip_r, 1.0),
                hand(-1.0),
                hand(1.0),
            )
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
                "Joint_Hand_L" if pilot => (left.0 * left.1).inverse() * hand_l,
                "Joint_Hand_R" if pilot => (right.0 * right.1).inverse() * hand_r,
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
        app.init_resource::<InstrumentSamples>()
            .add_systems(
                Update,
                (animate, animate_instruments)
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
    fn e134_live_shared_five_vehicle_instruments_confirmed_once_per_aircraft() {
        use crate::{
            balancing::strata::WorldSeed, game::home_base::HomeBase,
            planet::volume_round::VolumeRound,
        };
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        let up = round.relief.start_direction();
        let r = round.outer_radius(&grid, up).unwrap();
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(round);
        let mut world = World::new();
        let mut fleet = Fleet::default();
        let mut road = RoadGearboxes::default();
        let mut entities = Vec::new();
        for (i, kind) in cockpit::ALL_COCKPITS.into_iter().enumerate() {
            let id = VehicleId(i as u32 + 1);
            let mut v = vehicle(kind, up * r);
            v.id = id;
            v.forward = up.any_orthonormal_vector();
            v.intent.steer = 0.6;
            v.energy = v.capacity(&values) * 0.4;
            v.working = kind.is_worker();
            v.speed = v.max_speed(&values) * 0.49;
            if matches!(kind, VehicleKind::GKlasse | VehicleKind::Unimog) {
                v.intent.throttle = 1.;
                let _ = road.step(&v, &values, 0.1);
            }
            if matches!(kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
                v.pos = up * (r + 8.);
                v.flying = true;
                if kind == VehicleKind::Raumschiff {
                    v.intent.fly = true;
                    v.working = false;
                }
            }
            fleet.all.insert(id, v);
            let root = world
                .spawn((VehicleModel(id), ModelReady, Transform::default()))
                .id();
            // Same two drawable/pending representation hierarchies. Duplicate
            // gauge nodes deliberately stress the once-per-vehicle sample.
            for _ in 0..2 {
                let container = world
                    .spawn((Name::new("LOD container"), ChildOf(root)))
                    .id();
                let control = world
                    .spawn((
                        Name::new("Joint_Control"),
                        Transform::default(),
                        ChildOf(container),
                    ))
                    .id();
                entities.push((id, "Joint_Control", control));
                for gauge in cockpit::spec(kind).gauges {
                    let name = gauge.gauge.node();
                    let e = world
                        .spawn((Name::new(name), Transform::default(), ChildOf(container)))
                        .id();
                    entities.push((id, name, e));
                }
            }
        }
        let stray = world
            .spawn((Name::new("Joint_Gauge_Speed"), Transform::default()))
            .id();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.25));
        world.insert_resource(time);
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(fleet);
        world.insert_resource(road);
        world.init_resource::<InstrumentSamples>();
        world.run_system_once(animate_instruments).unwrap();
        let samples = world.resource::<InstrumentSamples>();
        assert_eq!(samples.values.len(), 5);
        assert_eq!(samples.floor_queries, 2);
        for (id, name, e) in entities {
            let sample = samples.values[&id].as_ref().unwrap();
            let mut expected = Transform::default();
            assert!(cockpit::animate_joint(name, &mut expected, sample, 0.25));
            let actual = world.get::<Transform>(e).unwrap();
            assert!(
                actual.rotation.dot(expected.rotation).abs() > 1. - 1e-6,
                "{id:?}/{name}"
            );
        }
        assert_eq!(
            world.get::<Transform>(stray).unwrap().rotation,
            Quat::IDENTITY
        );
        for id in [VehicleId(2), VehicleId(5)] {
            let sample = samples.values[&id].unwrap();
            let actual = world.resource::<Fleet>().all[&id].pos.length();
            let floor = cockpit::sample_ground_radius(
                &world.resource::<Fleet>().all[&id],
                world.resource::<PlanetGrid>(),
                Some(world.resource::<IceWorld>()),
            )
            .unwrap();
            assert_eq!(sample.altitude_m, Some((actual - floor).max(0.)));
        }
    }

    #[test]
    fn driver_hand_reaches_the_real_steering_grip_without_overextension() {
        for side in [-1.0, 1.0] {
            for turn in [-1.05, 0.0, 1.05] {
                let target = Vec3::new(0.0, 0.30, -0.52)
                    + Quat::from_rotation_z(turn) * Vec3::new(side * 0.165, 0.0, 0.035);
                let (upper, lower) = seated_arm(side, target, 0.04);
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
