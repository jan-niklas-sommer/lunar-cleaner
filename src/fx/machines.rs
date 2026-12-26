//! E54 – sichtbare Maschinenzustände, ausschließlich aus Hostdaten. Keine Treffer,
//! Käufe oder Energieabrechnung in der Darstellung.
use bevy::{light::NotShadowCaster, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    models::{
        registry::ModelReady,
        transport::{VehicleArtSet, VehicleModel},
    },
    session::{GameState, ReplicateAppExt, RoundSetup, SimSet, is_authority, types::*},
    supply::{
        gas::GasFlow,
        placement::{Buildings, great_circle},
    },
    vehicles::{
        drive::VehicleVisual,
        fleet::{Fleet, Vehicle, VehicleKind},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};

/// Replizierter, flüchtiger Nachweis einer tatsächlichen Übertragung im letzten
/// Hosttick. Gas in Litern, Strom in kWh. Keine dauerhafte Speicherinformation.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MachineSupply {
    pub transferred: BTreeMap<VehicleId, f64>,
}
impl MachineSupply {
    pub fn is_transferring(&self, id: VehicleId) -> bool {
        self.transferred
            .get(&id)
            .is_some_and(|&amount| amount > 0.0)
    }
}

/// Host-interner Sammelstand bis zum Ende des Versorgungsticks.
#[derive(Resource, Default)]
pub struct MachineSupplyTick(BTreeMap<VehicleId, f64>);
impl MachineSupplyTick {
    pub fn record(&mut self, id: VehicleId, amount: f64) {
        if amount.is_finite() && amount > 0.0 {
            *self.0.entry(id).or_default() += amount;
        }
    }
}

fn reset_supply(mut tick: ResMut<MachineSupplyTick>) {
    tick.0.clear();
}
fn publish_supply(tick: Res<MachineSupplyTick>, mut supply: ResMut<MachineSupply>) {
    if supply.transferred != tick.0 {
        supply.transferred.clone_from(&tick.0);
    }
}

pub struct MachinesFxPlugin;
impl Plugin for MachinesFxPlugin {
    fn build(&self, app: &mut App) {
        app.replicate_transient::<MachineSupply>("maschinen_versorgung")
            .init_resource::<MachineSupplyTick>()
            .add_systems(RoundSetup, reset_supply)
            .add_systems(
                FixedUpdate,
                (
                    reset_supply.after(SimSet::Movement).before(SimSet::Systems),
                    publish_supply.in_set(SimSet::AfterThaw),
                )
                    .run_if(in_state(GameState::Playing).and_then(is_authority)),
            )
            .add_systems(Startup, create_assets)
            .add_systems(
                Update,
                (
                    attach_vehicle_fx,
                    animate_vehicle_fx.after(VehicleArtSet),
                    gas_pulses,
                    robot_heat,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Resource)]
struct FxAssets {
    puff: Handle<Mesh>,
    bar: Handle<Mesh>,
    vapor: Handle<StandardMaterial>,
    air: Handle<StandardMaterial>,
    heat: Handle<StandardMaterial>,
    plasma: Handle<StandardMaterial>,
    flow: Handle<StandardMaterial>,
    charge: Handle<StandardMaterial>,
    waiting: Handle<StandardMaterial>,
    empty: Handle<StandardMaterial>,
}
fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |rgb: [f32; 3], alpha: f32, power: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(rgb[0], rgb[1], rgb[2], alpha),
            emissive: LinearRgba::rgb(rgb[0] * power, rgb[1] * power, rgb[2] * power),
            alpha_mode: if alpha < 1.0 {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            unlit: true,
            perceptual_roughness: 0.7,
            ..default()
        })
    };
    commands.insert_resource(FxAssets {
        puff: meshes.add(Sphere::new(0.5).mesh().uv(8, 5)),
        bar: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        vapor: glow([0.60, 0.64, 0.69], 0.24, 0.16),
        air: glow([0.62, 0.84, 0.90], 0.20, 0.35),
        heat: glow([1.0, 0.43, 0.08], 0.52, 2.4),
        plasma: glow([0.55, 0.26, 1.0], 0.42, 2.0),
        flow: glow([1.0, 0.67, 0.12], 1.0, 1.6),
        charge: glow([0.15, 0.94, 0.77], 1.0, 1.7),
        waiting: glow([1.0, 0.62, 0.13], 1.0, 1.1),
        empty: glow([1.0, 0.20, 0.12], 1.0, 1.2),
    });
}

#[derive(Component)]
struct FxAttached;

#[derive(Clone, Copy)]
enum FxKind {
    Exhaust(u8),
    Air(u8),
    Jet(u8),
    Status(u8),
    Transfer(u8),
}

#[derive(Component)]
struct VehicleFx {
    vehicle: VehicleId,
    kind: FxKind,
}

fn attach_vehicle_fx(
    mut commands: Commands,
    fleet: Res<Fleet>,
    assets: Res<FxAssets>,
    fresh: Query<(Entity, &VehicleVisual), Without<FxAttached>>,
) {
    for (entity, visual) in &fresh {
        let Some(v) = fleet.all.get(&visual.0) else {
            continue;
        };
        let kind = v.kind;
        let id = v.id;
        commands
            .entity(entity)
            .insert(FxAttached)
            .with_children(|root| {
                let mut add = |kind, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>| {
                    root.spawn((
                        VehicleFx { vehicle: id, kind },
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(mat.clone()),
                        Transform::default(),
                        Visibility::Hidden,
                        NotShadowCaster,
                    ));
                };
                if matches!(kind, VehicleKind::GKlasse | VehicleKind::Cessna) {
                    for i in 0..4 {
                        add(FxKind::Exhaust(i), &assets.puff, &assets.vapor);
                    }
                }
                if kind == VehicleKind::Hovercraft {
                    for i in 0..6 {
                        add(FxKind::Air(i), &assets.puff, &assets.air);
                    }
                }
                if kind.is_worker() {
                    let mat = if kind == VehicleKind::Raumschiff {
                        &assets.plasma
                    } else {
                        &assets.heat
                    };
                    for i in 0..6 {
                        add(FxKind::Jet(i), &assets.puff, mat);
                    }
                    for i in 0..3 {
                        add(FxKind::Status(i), &assets.bar, &assets.waiting);
                    }
                    for i in 0..3 {
                        add(FxKind::Transfer(i), &assets.puff, &assets.charge);
                    }
                }
            });
    }
}
/// Die Betriebsanzeige codiert den Zustand mit Anzahl und Richtung der Balken:
/// 1 knapp blinkender Querbalken = leer, 2 = wartet/steht, 3 bewegte = arbeitet.
fn state(v: &Vehicle, values: &Balancing) -> u8 {
    if v.capacity(values) > 0.0 && v.energy <= 0.0 {
        1
    } else if v.working && !v.flying && !v.intent.fly {
        3
    } else {
        2
    }
}

fn animate_vehicle_fx(
    time: Res<Time>,
    fleet: Res<Fleet>,
    values: Res<Balancing>,
    assets: Res<FxAssets>,
    origin: Res<WorldOrigin>,
    supply: Res<MachineSupply>,
    camera: Query<&Transform, With<MainCamera>>,
    models: Query<(Entity, &VehicleModel, &Transform), (With<ModelReady>, Without<VehicleFx>)>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform, &InheritedVisibility), Without<VehicleFx>>,
    mut pieces: Query<
        (
            &VehicleFx,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<MainCamera>,
    >,
) {
    let t = time.elapsed_secs_wrapped();
    let eye = camera.single().ok().map(|c| origin.absolute(c.translation));
    let mut art_pose = BTreeMap::new();
    for (entity, model, root) in &models {
        let cab = children
            .iter_descendants(entity)
            .find_map(|node| {
                let (name, tr, visible) = nodes.get(node).ok()?;
                (visible.get() && name.as_str() == "Joint_Chassis").then_some(*tr)
            })
            .unwrap_or(Transform::IDENTITY);
        art_pose.insert(model.0, (*root, cab));
    }
    for (piece, mut tf, mut vis, mut material) in &mut pieces {
        let Some(v) = fleet.all.get(&piece.vehicle) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        let near = eye.is_none_or(|p| p.distance(v.pos) < 125.0);
        let width = v.width_m(&values) as f32;
        let phase = |i: u8, s: f32| ((t * s + i as f32 * 0.23) % 1.0).clamp(0.0, 1.0);
        let active = v.working && !v.flying && !v.intent.fly;
        let speed = v.speed.abs() as f32;
        let (height, where_z) = match v.kind {
            VehicleKind::Unimog => (3.13, -1.45),
            VehicleKind::Hovercraft => (2.13, -1.1),
            VehicleKind::Raumschiff => (3.36, 4.0),
            _ => (1.0, 0.0),
        };
        let visible;
        let mut next = *tf;
        next.rotation = Quat::IDENTITY;
        let mut selected = None;
        match piece.kind {
            FxKind::Exhaust(i) => {
                visible = (v.driver.is_some() || speed > 0.3) && (near || i == 0);
                let p = phase(i, 1.3);
                let (x, y, z) = if v.kind == VehicleKind::Cessna {
                    (-0.2, 0.93, -1.9)
                } else {
                    (-0.52, 0.48, 2.35)
                };
                next.translation = Vec3::new(x, y + p * 0.18, z + p * (0.5 + speed * 0.10));
                next.scale = Vec3::new(0.10 + p * 0.25, 0.10 + p * 0.25, 0.17 + p * 0.48);
            }
            FxKind::Air(i) => {
                visible = v.driver.is_some() && (near || i < 2);
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let p = phase(i, 1.6);
                next.translation =
                    Vec3::new(side * (2.45 + p * 1.25), -0.31, 1.9 - i as f32 * 0.65);
                next.scale = Vec3::new(0.45 + p * 0.45, 0.09, 0.38 + p * 0.45);
            }
            FxKind::Jet(i) => {
                // Wärmelinie wird im Fahrzeugmodul mit der echten Spurbweite dargestellt;
                // diese flüchtigen Wirbel sind nur Nahdetails und überschreiten deren Breite nicht.
                visible = active && (near || i < 2);
                let p = phase(i, 2.4);
                let spread = if near { 6.0 } else { 2.0 };
                let x = ((i as f32 + 0.5) / spread - 0.5) * width;
                let (z, y) = match v.kind {
                    VehicleKind::Unimog => (-3.4, 0.22),
                    VehicleKind::Hovercraft => (-5.0, -0.25),
                    VehicleKind::Raumschiff => (0.0, -2.5),
                    _ => (0.0, 0.0),
                };
                next.translation = Vec3::new(x, y + p * 0.20, z + (p - 0.5) * 0.24);
                next.scale = Vec3::new(
                    (width / spread * 0.36).min(0.40),
                    0.12 + p * 0.21,
                    0.19 + p * 0.2,
                );
            }
            FxKind::Status(i) => {
                let status = state(v, &values);
                visible = i < status && (status != 1 || t.mul_add(5.0, 0.0).sin() > -0.25);
                let w = if v.kind == VehicleKind::Raumschiff {
                    0.55
                } else {
                    0.22
                };

                next.scale = if status == 1 {
                    Vec3::new(w * 1.8, 0.10, 0.13)
                } else if status == 3 {
                    Vec3::new(w, 0.12 + (0.12 * (t * 5.0 + i as f32).sin()).abs(), 0.13)
                } else {
                    Vec3::new(w, 0.24, 0.13)
                };
                // Base is the actual GLB-mounted signal rail; no floating or
                // detached lights at small pulse heights. Count stays readable.
                next.translation = Vec3::new(
                    (i as f32 - (status as f32 - 1.0) * 0.5) * w * 1.4,
                    height + next.scale.y * 0.5,
                    where_z,
                );
                selected = Some(match status {
                    1 => &assets.empty,
                    3 => &assets.charge,
                    _ => &assets.waiting,
                });
            }
            FxKind::Transfer(i) => {
                visible = supply.is_transferring(v.id) && (near || i == 0);
                let p = phase(i, 1.7);
                next.translation = Vec3::new(0.0, height - 0.15 + p * 0.65, where_z + 0.4);
                next.scale = Vec3::splat(0.11 + p * 0.13);
            }
        }

        if matches!(
            piece.kind,
            FxKind::Status(_) | FxKind::Transfer(_) | FxKind::Exhaust(_)
        ) && let Some((root, cab)) = art_pose.get(&v.id)
        {
            // Body-mounted signal and outlet follow the same actual art frame.
            // Air/Jet stay in the authoritative work/ground reference, not the cab tilt.
            next.translation = root.transform_point(cab.transform_point(next.translation));
            next.rotation = root.rotation * cab.rotation;
        }
        tf.set_if_neq(next);
        vis.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(selected) = selected
            && material.0 != *selected
        {
            material.0 = selected.clone();
        }
    }
}

#[derive(Component)]
struct GasPulse(BuildingId);

/// Eine sparsame laufende Perle je tatsächlich durchströmtem Leitungssegment.
/// Kein Partikelverlauf über inaktive Leitungen; die Wellenrichtung folgt dem
/// vorhandenen Großkreis (nicht einer neuen Netzsimulation).
fn gas_pulses(
    mut commands: Commands,
    time: Res<Time>,
    buildings: Res<Buildings>,
    flow: Res<GasFlow>,
    assets: Res<FxAssets>,
    mut existing: Query<(Entity, &GasPulse, &mut AbsolutePosition, &mut Visibility)>,
) {
    let mut seen = BTreeSet::new();
    let position = |id: BuildingId| {
        let b = buildings.all.get(&id)?;
        Some(match b.kind {
            BuildKind::Pipeline { from } => {
                let a = buildings.all.get(&from)?.pos;
                let distance = (a.angle_between(b.pos) * b.pos.length()).max(0.1);
                let p = (time.elapsed_secs_f64() * 10.0 / distance).fract();
                great_circle(a, b.pos, p) * (b.pos.length() + 0.68)
            }
            BuildKind::Gasanschluss { .. } => {
                b.pos + b.pos.normalize() * (1.15 + (time.elapsed_secs_f64() * 1.25).fract() * 2.2)
            }
            _ => return None,
        })
    };
    for (entity, pulse, mut pos, mut vis) in &mut existing {
        let Some(at) = position(pulse.0) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        seen.insert(pulse.0);
        if pos.0 != at {
            pos.0 = at;
        }
        vis.set_if_neq(if flow.0.contains(&pulse.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for &id in &flow.0 {
        if seen.contains(&id) {
            continue;
        }
        if let Some(at) = position(id) {
            commands.spawn((
                GasPulse(id),
                AbsolutePosition(at),
                Mesh3d(assets.puff.clone()),
                MeshMaterial3d(assets.flow.clone()),
                Transform::from_scale(Vec3::splat(0.30)),
                Visibility::Inherited,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
        }
    }
}

#[derive(Component)]
struct RobotHeat(RobotId);

/// Wärmeflimmern der Roboter in wirklicher Spurbreite; zusätzlich zur
/// physischen Darstellung ihres Werkzeuges, ohne Sichtbarkeit im Leerlauf.
fn robot_heat(
    mut commands: Commands,
    time: Res<Time>,
    robots: Res<Robots>,
    values: Res<Balancing>,
    assets: Res<FxAssets>,
    mut effects: Query<(
        Entity,
        &RobotHeat,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let mut seen = BTreeSet::new();
    let geometry = |r: &crate::automation::robots::Robot| {
        let width = (if r.key == "grosser_roboter" {
            values.automatisierung.grosser_roboter.breite_m
        } else {
            values.automatisierung.kleiner_roboter.breite_m
        }) as f32;
        let at = r.pos + r.pos.normalize() * (0.13 + 0.02 * (time.elapsed_secs_f64() * 8.0).sin());
        let next = Transform::default()
            .looking_to(r.forward.as_vec3(), r.pos.normalize().as_vec3())
            .with_scale(Vec3::new(width, 0.15, 0.4));
        (at, next)
    };
    for (entity, heat, mut pos, mut tf, mut vis) in &mut effects {
        let Some(r) = robots.all.get(&heat.0) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        seen.insert(r.id);
        let (at, next) = geometry(r);
        if pos.0 != at {
            pos.0 = at;
        }
        tf.rotation = next.rotation;
        tf.scale = next.scale;
        vis.set_if_neq(if r.working {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for r in robots
        .all
        .values()
        .filter(|r| r.working && !seen.contains(&r.id))
    {
        let (at, next) = geometry(r);
        commands.spawn((
            RobotHeat(r.id),
            AbsolutePosition(at),
            Mesh3d(assets.puff.clone()),
            MeshMaterial3d(assets.heat.clone()),
            next,
            Visibility::Inherited,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn actual_transfer_state_publishes_positive_amounts_and_clears() {
        let mut world = World::new();
        world.init_resource::<MachineSupply>();
        world.init_resource::<MachineSupplyTick>();
        let id = VehicleId(7);
        let mut tick = world.resource_mut::<MachineSupplyTick>();
        tick.record(id, 0.0);
        tick.record(id, f64::NAN);
        tick.record(id, -2.0);
        tick.record(id, 0.25);
        tick.record(id, 0.5);
        world.run_system_once(publish_supply).unwrap();
        assert_eq!(world.resource::<MachineSupply>().transferred[&id], 0.75);
        world.run_system_once(reset_supply).unwrap();
        world.run_system_once(publish_supply).unwrap();
        assert!(!world.resource::<MachineSupply>().is_transferring(id));
    }
}
