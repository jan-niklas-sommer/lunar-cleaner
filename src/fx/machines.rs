//! E54 – sichtbare Maschinenzustände, ausschließlich aus Hostdaten. Keine Treffer,
//! Käufe oder Energieabrechnung in der Darstellung.
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    models::{
        registry::{ModelReady, ModelSlot},
        transport::{VehicleArtSet, VehicleModel},
        wear::WearPipeOwner,
    },
    session::{GameState, ReplicateAppExt, RoundSetup, SimSet, is_authority, types::*},
    supply::{gas::GasFlow, placement::Buildings},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum GasSignal {
    Core,
    Surface,
}
#[derive(Component)]
struct GasPulse(BuildingId, GasSignal);

/// The exact *rendered* finite pipe cylinder: placement already created these
/// roots using its checked connection path, fitted normals, and chord gaps.
/// Read its absolute centre, rotation and scale, not a second great-circle or
/// ground-height approximation. `rohr_muffe` includes the real joint sleeves.
#[derive(Clone, Copy, Debug)]
struct BuiltTube {
    center: DVec3,
    axis: DVec3,
    half_m: f64,
    radius_m: f64,
    collar: bool,
}
impl BuiltTube {
    fn from_rendered(slot: &ModelSlot, at: &AbsolutePosition, tf: &Transform) -> Option<Self> {
        let collar = match slot.key {
            "rohr_segment" => false,
            "rohr_muffe" => true,
            _ => return None,
        };
        let center = at.0;
        let axis = (tf.rotation * Vec3::Y).as_dvec3().try_normalize()?;
        let half_m = f64::from(tf.scale.y) * 0.5;
        let radius_m = f64::from(tf.scale.x.min(tf.scale.z));
        if !center.is_finite()
            || center.length_squared() <= 0.
            || !half_m.is_finite()
            || !radius_m.is_finite()
            || half_m <= 0.
            || radius_m <= 0.
        {
            return None;
        }
        Some(Self {
            center,
            axis,
            half_m,
            radius_m,
            collar,
        })
    }
    fn ends(self) -> (DVec3, DVec3) {
        (
            self.center - self.axis * self.half_m,
            self.center + self.axis * self.half_m,
        )
    }
    /// A ball of this radius fits entirely in this finite cylinder, including
    /// cap clearance. Negative means the point isn't within this actual part.
    fn ball_clearance(self, at: DVec3) -> f64 {
        let rel = at - self.center;
        let along = rel.dot(self.axis);
        let off = (rel - self.axis * along).length();
        (self.half_m - along.abs()).min(self.radius_m - off)
    }
    fn surface_signal(self, at: DVec3) -> Option<GasPose> {
        let along = (at - self.center)
            .dot(self.axis)
            .clamp(-self.half_m, self.half_m);
        let center = self.center + self.axis * along;
        // Opaque coated pipe art can hide an internal light completely. This
        // is a separate narrow surface-light dash, not a second tube or an
        // indicator floating above the ground. Its centre sits directly on
        // the actual shell; only a millimetre of render offset avoids z-fight.
        let up = center.try_normalize()?;
        let radial = (up - self.axis * up.dot(self.axis)).try_normalize()?;
        let side = self.axis.cross(radial).try_normalize()?;
        let length = (2. * (self.half_m - along.abs())).min(0.65 * self.radius_m);
        if length <= 0.002 {
            return None;
        }
        let at = center + radial * (self.radius_m + 0.001);
        let rotation = Quat::from_mat3(&Mat3::from_cols(
            side.as_vec3(),
            self.axis.as_vec3(),
            radial.as_vec3(),
        ));
        let scale = Vec3::new((0.16 * self.radius_m) as f32, length as f32, 0.002);
        Some(GasPose {
            at,
            rotation,
            scale,
        })
    }
}
#[derive(Clone, Copy, Debug)]
struct GasPose {
    at: DVec3,
    rotation: Quat,
    scale: Vec3,
}
struct BuiltPipePath {
    points: Vec<DVec3>,
    tubes: Vec<BuiltTube>,
    length: f64,
}
impl BuiltPipePath {
    fn new(from: DVec3, to: DVec3, tubes: Vec<BuiltTube>) -> Option<Self> {
        let from_dir = from.try_normalize()?;
        let direction = (to - from).try_normalize()?;
        let mut segments = tubes
            .iter()
            .copied()
            .filter(|x| !x.collar)
            .collect::<Vec<_>>();
        // Placement roots' positive local Y follows source->destination. Sort
        // by angular distance along the real spherical line; slope heights
        // must not change the order. The tie uses finite actual positions.
        segments.sort_by(|a, b| {
            from_dir
                .angle_between(a.center)
                .total_cmp(&from_dir.angle_between(b.center))
                .then(a.center.x.total_cmp(&b.center.x))
                .then(a.center.y.total_cmp(&b.center.y))
                .then(a.center.z.total_cmp(&b.center.z))
        });
        let first = *segments.first()?;
        let oriented = |part: BuiltTube| {
            let (a, b) = part.ends();
            if part.axis.dot(direction) >= 0. {
                (a, b)
            } else {
                (b, a)
            }
        };
        let (start, mut end) = oriented(first);
        let mut points = vec![start, end];
        for part in segments.into_iter().skip(1) {
            let (next_start, next_end) = oriented(part);
            // Every intentional gap must be covered by the actual finite
            // sleeve. Its convex cylinder contains both endpoints and the
            // collar centre, so no guessed arc or floating bridge is needed.
            if end.distance(next_start) > 1e-6 {
                let join = (end + next_start) * 0.5;
                let collar = tubes
                    .iter()
                    .copied()
                    .filter(|t| {
                        t.collar
                            && t.ball_clearance(end) >= -1e-5
                            && t.ball_clearance(next_start) >= -1e-5
                    })
                    .min_by(|a, b| {
                        a.center
                            .distance_squared(join)
                            .total_cmp(&b.center.distance_squared(join))
                    })?;
                points.push(collar.center);
                points.push(next_start);
            }
            points.push(next_end);
            end = next_end;
        }
        let length = points.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>();
        if !length.is_finite() || length <= 1e-6 {
            return None;
        }
        Some(Self {
            points,
            tubes,
            length,
        })
    }
    fn position(&self, distance: f64) -> Option<DVec3> {
        if !distance.is_finite() {
            return None;
        }
        let mut rest = distance.rem_euclid(self.length);
        for pair in self.points.windows(2) {
            let span = pair[0].distance(pair[1]);
            if span <= 1e-9 {
                continue;
            }
            if rest <= span {
                return Some(pair[0].lerp(pair[1], (rest / span).clamp(0., 1.)));
            }
            rest -= span;
        }
        self.points.last().copied()
    }
    fn signals(&self, distance: f64) -> Option<(Option<GasPose>, Option<GasPose>)> {
        let at = self.position(distance)?;
        let (tube, clearance) = self
            .tubes
            .iter()
            .copied()
            .map(|t| (t, t.ball_clearance(at)))
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        // At an exposed finite cap the ball shrinks/hides; a joint sleeve
        // supplies the real containment across the shortened-cylinder gaps.
        // Even a malformed/disappearing render path cannot float the core.
        if clearance < 0. {
            return None;
        }
        let ball_radius = (tube.radius_m * 0.75).min(clearance * 0.95);
        let core = (ball_radius > 0.001).then(|| GasPose {
            at,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat((2. * ball_radius) as f32),
        });
        Some((core, tube.surface_signal(at)))
    }
}

/// One real per-pipe core light (and separate opaque-shell surface signal)
/// follows the built model transforms. No transfer or geometry synthesis;
/// absent/invalid render parts or zero flow fail closed without radial fallback.
fn gas_pulses(
    mut commands: Commands,
    time: Res<Time>,
    buildings: Res<Buildings>,
    flow: Res<GasFlow>,
    assets: Res<FxAssets>,
    rendered: Query<(&WearPipeOwner, &ModelSlot, &AbsolutePosition, &Transform), Without<GasPulse>>,
    mut existing: Query<
        (
            Entity,
            &GasPulse,
            &mut AbsolutePosition,
            &mut Transform,
            &mut Visibility,
        ),
        Without<WearPipeOwner>,
    >,
) {
    let mut parts: BTreeMap<BuildingId, Vec<BuiltTube>> = BTreeMap::new();
    for (owner, slot, at, tf) in &rendered {
        if !flow.0.contains(&owner.0) {
            continue;
        }
        if let Some(part) = BuiltTube::from_rendered(slot, at, tf) {
            parts.entry(owner.0).or_default().push(part);
        }
    }
    let t = time.elapsed_secs_f64();
    let mut poses = BTreeMap::new();
    for &id in &flow.0 {
        let Some(b) = buildings.all.get(&id) else {
            continue;
        };
        match b.kind {
            BuildKind::Pipeline { from } => {
                let Some(parent) = buildings.all.get(&from) else {
                    continue;
                };
                let Some(tubes) = parts.remove(&id) else {
                    continue;
                };
                let Some(path) = BuiltPipePath::new(parent.pos, b.pos, tubes) else {
                    continue;
                };
                if let Some((core, surface)) = path.signals(t * 10.) {
                    if let Some(p) = core {
                        poses.insert((id, GasSignal::Core), p);
                    }
                    if let Some(p) = surface {
                        poses.insert((id, GasSignal::Surface), p);
                    }
                }
            }
            BuildKind::Gasanschluss { .. } => {
                let at = b.pos + b.pos.normalize() * (1.15 + (t * 1.25).fract() * 2.2);
                poses.insert(
                    (id, GasSignal::Core),
                    GasPose {
                        at,
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(0.30),
                    },
                );
            }
            _ => {}
        }
    }
    for (entity, pulse, mut at, mut tf, mut vis) in &mut existing {
        if !buildings.all.contains_key(&pulse.0) {
            commands.entity(entity).try_despawn();
            continue;
        }
        if let Some(p) = poses.remove(&(pulse.0, pulse.1)) {
            if at.0 != p.at {
                at.0 = p.at;
            }
            let mut next = *tf;
            next.rotation = p.rotation;
            next.scale = p.scale;
            tf.set_if_neq(next);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
    for ((id, signal), pose) in poses {
        commands.spawn((
            GasPulse(id, signal),
            AbsolutePosition(pose.at),
            Mesh3d(match signal {
                GasSignal::Core => assets.puff.clone(),
                GasSignal::Surface => assets.bar.clone(),
            }),
            MeshMaterial3d(assets.flow.clone()),
            Transform::from_rotation(pose.rotation).with_scale(pose.scale),
            Visibility::Inherited,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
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

#[cfg(test)]
mod pipe_feedback_tests {
    use super::*;
    use crate::{
        economy::ledger::{Ledger, LedgerPlugin},
        game::round::RoundPlugin,
        input::{HudLines, Toasts},
        planet::{
            grid::PlanetGrid,
            ice::{IcePlugin, IceWorld},
        },
        session::{Outbox, Players, SessionPlugin, TickHits, TickVolume},
        supply::{
            gas::{GasNetwork, GasPlugin},
            placement::{PlacementPlugin, connection_ground_path},
        },
        vehicles::{fleet::tangent, terrain_contact::VolumeContact},
        volume_machine_review::{utility_setup_hits, utility_site},
    };
    use bevy::{
        ecs::system::RunSystemOnce,
        gizmos::{AppGizmoBuilder, config::DefaultGizmoConfigGroup},
        state::app::StatesPlugin,
    };
    use std::time::Duration;

    #[derive(Resource, Default)]
    struct TestHeat(Vec<SurfaceHit>);
    fn add_heat(mut prep: ResMut<TestHeat>, mut hits: ResMut<TickHits>) {
        hits.0.append(&mut prep.0);
    }
    #[derive(Resource, Default)]
    struct TestDemand(Option<DVec3>, f64);
    fn actual_request(
        mut req: ResMut<TestDemand>,
        time: Res<Time>,
        mut gas: ResMut<GasNetwork>,
        buildings: Res<Buildings>,
        values: Res<Balancing>,
    ) {
        if let Some(at) = req.0.take() {
            req.1 = gas.bypass_change_detection().request_at(
                &buildings,
                &values,
                at,
                1.,
                time.delta_secs_f64(),
                true,
            );
        }
    }
    fn tick(w: &mut World) {
        w.resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / 30.));
        w.run_schedule(FixedUpdate);
    }
    fn place(w: &mut World, kind: BuildKind, dir: DVec3, heading: DVec3) {
        let d = dir.normalize();
        let radius = w.resource::<PlanetGrid>().radius();
        let floor = w
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .outer_radius(w.resource::<PlanetGrid>(), d)
            .unwrap();
        let mut players = w.resource_mut::<Players>();
        let p = players.get_mut(PlayerId::HOST).unwrap();
        // Controlled test stand beside a genuine surveyed construction site.
        p.pose = PlayerPose {
            pos: d * floor,
            look: tangent(heading, d),
        };
        p.reset_motion(floor);
        w.resource_mut::<Outbox>().push(ActionKind::Place {
            kind,
            at: d * radius,
            heading,
        });
        tick(w);
    }

    #[test]
    fn e231_actual_built_depression_pipe_light_stays_on_finite_geometry_and_hides_without_flow() {
        // Start real authority, E97/E101, normal building-PlacementPlugin and
        // actual renderer entity-spawn systems without a RenderApp/GPU. The
        // scene is the E109 genuine surveyed solid-bed depression, not hand-
        // drawn fake transform samples or injected GasFlow.
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            SessionPlugin,
            LedgerPlugin,
            IcePlugin,
            RoundPlugin,
            GasPlugin,
            PlacementPlugin,
        ))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<WorldOrigin>()
        .init_resource::<HudLines>()
        .init_resource::<Toasts>()
        .init_resource::<TestHeat>()
        .init_resource::<TestDemand>()
        .init_gizmo_group::<DefaultGizmoConfigGroup>()
        .add_systems(FixedUpdate, add_heat.in_set(SimSet::Tools))
        .add_systems(FixedUpdate, actual_request.in_set(SimSet::Systems));
        a.finish();
        a.cleanup();
        let w = a.world_mut();
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata
            .unwrap()
            .freeze(crate::balancing::strata::WorldSeed(42), &values.welt)
            .unwrap();
        crate::session::begin_volume_session(
            w,
            crate::session::Role::Solo,
            PlayerId::HOST,
            values,
            profile,
        )
        .unwrap();
        w.run_schedule(StateTransition);
        let site = utility_site(w).expect("E109 genuine natural gas depression survey");
        let hits = utility_setup_hits(w, site);
        w.resource_mut::<TestHeat>().0 = hits;
        tick(w);
        assert!(w.resource::<TickVolume>().receipt.is_some());
        assert!(w.resource::<Ledger>().earned > 0.);
        assert!(
            w.resource::<GasNetwork>()
                .fields
                .iter()
                .any(|f| f.id == site.field && f.revealed)
        );
        place(
            w,
            BuildKind::Gasanschluss { field: site.field },
            site.from,
            site.heading,
        );
        let source = w
            .resource::<Buildings>()
            .all
            .values()
            .find(|b| b.kind == BuildKind::Gasanschluss { field: site.field })
            .expect("real paid gas source")
            .clone();
        place(
            w,
            BuildKind::Pipeline { from: source.id },
            site.to,
            site.heading,
        );
        let pipe = w
            .resource::<Buildings>()
            .all
            .values()
            .find(|b| b.kind == BuildKind::Pipeline { from: source.id })
            .expect("real paid pipeline")
            .clone();
        let contact =
            VolumeContact::new(w.resource::<PlanetGrid>(), Some(w.resource::<IceWorld>())).unwrap();
        let supports = connection_ground_path(&contact, source.pos, pipe.pos, false)
            .expect("actual clear checked supports");
        let depression = supports[0].length().min(supports.last().unwrap().length())
            - supports
                .iter()
                .map(|p| p.length())
                .fold(f64::INFINITY, f64::min);
        assert!(depression > 0.035, "real surveyed depression: {depression}");
        w.spawn((MainCamera, Transform::default()));
        w.run_schedule(Startup);
        w.run_system_once(create_assets).unwrap();
        w.run_schedule(Update); // actual PlacementPlugin.draw_buildings ECS roots
        let mut q = w.query::<(&WearPipeOwner, &ModelSlot, &AbsolutePosition, &Transform)>();
        let tubes = q
            .iter(w)
            .filter(|(owner, _, _, _)| owner.0 == pipe.id)
            .filter_map(|(_, slot, pos, tf)| BuiltTube::from_rendered(slot, pos, tf))
            .collect::<Vec<_>>();
        let segments = tubes.iter().filter(|t| !t.collar).count();
        assert_eq!(
            segments,
            supports.len() - 1,
            "must use exact existing rendered segments"
        );
        let route = BuiltPipePath::new(source.pos, pipe.pos, tubes.clone())
            .expect("actual joined finite rendered path");
        assert!(route.length > 1.);
        w.resource_mut::<TestDemand>().0 = Some(pipe.pos);
        tick(w);
        assert!(w.resource::<TestDemand>().1 > 0.);
        assert!(
            w.resource::<GasFlow>().0.contains(&pipe.id)
                && w.resource::<GasFlow>().0.contains(&source.id)
        );
        let cash = w.resource::<Ledger>().money;
        let mut core_frames = 0;
        let mut surface_frames = 0;
        for _ in 0..96 {
            w.resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(route.length / 960.));
            w.run_system_once(gas_pulses).unwrap();
            let mut pulse_q = w.query::<(&GasPulse, &AbsolutePosition, &Transform, &Visibility)>();
            for (p, at, tf, vis) in pulse_q
                .iter(w)
                .filter(|(p, _, _, vis)| p.0 == pipe.id && **vis != Visibility::Hidden)
            {
                let _ = vis;
                match p.1 {
                    GasSignal::Core => {
                        core_frames += 1;
                        let radius = f64::from(tf.scale.x) * 0.5;
                        assert!(
                            tubes
                                .iter()
                                .any(|part| part.ball_clearance(at.0) + 1e-7 >= radius),
                            "complete moving light must fit existing finite pipe/sleeve: {at:?} radius={radius}"
                        );
                    }
                    GasSignal::Surface => {
                        surface_frames += 1;
                        assert!(
                            tubes.iter().any(|part| {
                                let v = at.0 - part.center;
                                let h = v.dot(part.axis);
                                let radial = (v - part.axis * h).length();
                                h.abs() <= part.half_m + 1e-5
                                    && (radial - part.radius_m - 0.001).abs() < 1e-5
                            }),
                            "separate dash not on actual shell: {at:?}"
                        );
                        assert!(tf.scale.z <= 0.0021);
                    }
                }
            }
        }
        assert!(core_frames > 0 && surface_frames > 0);
        assert_eq!(
            w.resource::<Ledger>().money,
            cash,
            "FX cannot book anything"
        );
        tick(w); // real reset + no demand, no artificial GasFlow mutation
        assert!(w.resource::<GasFlow>().0.is_empty());
        w.run_system_once(gas_pulses).unwrap();
        let mut q = w.query::<(&GasPulse, &Visibility)>();
        assert!(q.iter(w).all(|(_, v)| *v == Visibility::Hidden));
        // Actual flow again, but remove only this pipeline's rendered root
        // entities to represent missing visual geometry. Never radial fallback.
        w.resource_mut::<TestDemand>().0 = Some(pipe.pos);
        tick(w);
        let mut roots = w.query::<(Entity, &WearPipeOwner)>();
        let remove = roots
            .iter(w)
            .filter(|(_, owner)| owner.0 == pipe.id)
            .map(|(e, _)| e)
            .collect::<Vec<_>>();
        assert!(!remove.is_empty());
        for e in remove {
            w.despawn(e);
        }
        w.run_system_once(gas_pulses).unwrap();
        let mut q = w.query::<(&GasPulse, &Visibility)>();
        assert!(
            q.iter(w)
                .all(|(p, v)| p.0 != pipe.id || *v == Visibility::Hidden)
        );
        println!(
            "E231 actual paid pipe id={} supports={} rendered_spans={segments} depression_m={depression:.6} actual_centerline_m={:.6} visible_core_samples={core_frames} visible_surface_samples={surface_frames} flow_stop_and_missing_geometry_hidden=true",
            pipe.id.0,
            supports.len(),
            route.length
        );
    }
}
