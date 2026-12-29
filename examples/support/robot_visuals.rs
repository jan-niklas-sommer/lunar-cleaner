//! Display-only rig for the two E268 field robots. Runtime and the turntable
//! drive the same local joints. No targets, steering, payments or snow writes.
use bevy::{
    camera::visibility::VisibilityRange,
    gltf::{GltfAssetLabel, GltfMaterialName},
    prelude::*,
    world_serialization::{InstanceId, WorldAsset, WorldAssetRoot, WorldInstance, WorldInstanceSpawner},
};
use std::f32::consts::TAU;

#[path = "robot_visuals/footing.rs"]
pub(super) mod footing;
#[path = "robot_visuals/plume.rs"]
mod plume;
use plume::Plume;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Activity {
    Idle,
    Paused,
    WaitingSupply,
    Blocked,
    Travelling,
    Working,
    Complete,
}

#[derive(Clone, Copy)]
pub(super) struct Signal {
    pub dt_s: f32,
    /// Accepted surface displacement, independent of observer/rebase motion.
    pub travel_m: f32,
    pub activity: Activity,
    pub confirmed_m2: f64,
    pub visible: bool,
}

impl Signal {
    fn firing(self) -> bool {
        self.visible
            && self.dt_s > 0.
            && self.travel_m > 0.
            && self.activity == Activity::Working
            && self.confirmed_m2 > 0.
            && self.confirmed_m2.is_finite()
    }
}

// These are the art rig's mechanical stops. No gameplay range or speed is
// used to animate it. Geometry checks exercise the full rectangle, not just
// the much smaller region swept in normal operation.
pub(super) const PITCH_MIN: f32 = -75.;
pub(super) const PITCH_MAX: f32 = 9.;
pub(super) fn yaw_limit(large: bool) -> f32 {
    if large { 16. } else { 30. }
}

const AXLES: [&str; 6] = [
    "WheelSpin_-1_0",
    "WheelSpin_-1_1",
    "WheelSpin_-1_2",
    "WheelSpin_1_0",
    "WheelSpin_1_1",
    "WheelSpin_1_2",
];
const HEADS: [[&str; 4]; 3] = [
    ["NozzleYaw", "NozzlePivot", "Nozzle", "HeatOutlet"],
    ["NozzleYaw_2", "NozzlePivot_2", "Nozzle_2", "HeatOutlet_2"],
    ["NozzleYaw_3", "NozzlePivot_3", "Nozzle_3", "HeatOutlet_3"],
];

/// Reuse Bevy's per-view complementary dither, as in models/terrain.rs.
/// It must be put on *primitives*, not their scene parents. Corresponding
/// meshes share local origins and joint poses. The yard owns final culling.
pub(super) fn bands(large: bool) -> [VisibilityRange; 3] {
    let a = if large { 10.0..14.0 } else { 5.0..7.0 };
    let b = if large { 24.0..30.0 } else { 12.0..15.0 };
    [
        VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: a.clone(),
            use_aabb: false,
        },
        VisibilityRange {
            start_margin: a,
            end_margin: b.clone(),
            use_aabb: false,
        },
        VisibilityRange {
            start_margin: b,
            end_margin: f32::MAX..f32::MAX,
            use_aabb: false,
        },
    ]
}

/// Only an actually bound original display primitive owns one of the six
/// fixed robot LOD intervals. The marker is private to this rig, never a
/// general way to exempt arbitrary ranges from the shared E256 budget.
#[derive(Component,Clone,Copy)]
struct RobotRangePass {
    entity:Entity,mesh:AssetId<Mesh>,parent:Entity,root:Entity,owner:Entity,
    model:AssetId<WorldAsset>,instance:InstanceId,lod:usize,large:bool,
}
pub(super) fn range_owner_root(world:&World,entity:Entity)->Option<Entity>{
    let pass=world.get::<RobotRangePass>(entity)?;
    (pass.entity==entity).then_some(pass.owner)
}

#[derive(Clone)]
pub(super) struct ModelSet {
    pub(super) assets: [Handle<WorldAsset>; 3],
    large: bool,
}

impl ModelSet {
    pub(super) fn load(server: &AssetServer, large: bool) -> Self {
        let name = if large {
            "grosser_roboter"
        } else {
            "kleiner_roboter"
        };
        let assets = std::array::from_fn(|lod| {
            let path = format!("models/bots/arbeitsroboter/{name}_lod{lod}.glb");
            server.load(GltfAssetLabel::Scene(0).from_asset(path))
        });
        Self { assets, large }
    }

    pub(super) fn ready(&self, world: &World) -> bool {
        let server = world.resource::<AssetServer>();
        let scenes = world.resource::<Assets<WorldAsset>>();
        self.assets.iter().all(|asset| {
            if server.is_loaded_with_dependencies(asset.id()) {
                return scenes.get(asset).is_some();
            }
            if server.load_state(asset.id()).is_failed()
                || server
                    .recursive_dependency_load_state(asset.id())
                    .is_failed()
            {
                error_once!(
                    "Arbeitsroboter: GLB oder Material fehlt: {:?}",
                    asset.path()
                );
            }
            false
        })
    }

    /// The caller keeps this root hidden until all three instances are ready.
    pub(super) fn spawn(&self, world: &mut World, root: Entity) -> Rig {
        let roots = self.assets.each_ref().map(|asset| {
            world
                .spawn((
                    ChildOf(root),
                    WorldAssetRoot(asset.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id()
        });
        Rig {
            roots,
            large: self.large,
            bound: None,
            motion: Motion::default(),
            preview: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Joint {
    name: &'static str,
    id: Entity,
    rest: Transform,
}

impl Joint {
    fn write(self, world: &mut World, pose: Transform) -> Result<(), String> {
        let mut current = world
            .get_mut::<Transform>(self.id)
            .ok_or_else(|| format!("Arbeitsroboter: Gelenk {} verloren", self.name))?;
        if *current != pose {
            *current = pose;
        }
        Ok(())
    }
}

struct Head {
    yaw: Joint,
    pivot: Joint,
    outlet: Joint,
}

struct Tier {
    meshes: Vec<Entity>,
    wheels: Vec<Joint>,
    heads: Vec<Head>,
    body: Joint,
    eyes: [Joint; 2],
    effect: Vec3,
}

fn descendants(world: &World, parent: Entity) -> Result<Vec<Entity>, String> {
    let mut stack = vec![parent];
    let mut rows = Vec::new();
    while let Some(e) = stack.pop() {
        if rows.len() >= 8192 {
            return Err("Arbeitsroboter: GLB-Hierarchie zu groß".into());
        }
        rows.push(e);
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    Ok(rows)
}

impl Tier {
    fn bind(world: &World, root: Entity, large: bool) -> Result<Self, String> {
        let mut nodes = descendants(world, root)?;
        let meshes: Vec<_> = nodes
            .iter()
            .copied()
            .filter(|e| world.get::<Mesh3d>(*e).is_some())
            .collect();
        if meshes.is_empty() {
            return Err("Arbeitsroboter: leere GLB-Szene".into());
        }
        // Bevy names both GLTF nodes and primitive children. Never rotate
        // a single primitive in lieu of the entire mechanical assembly.
        nodes.retain(|e| world.get::<Mesh3d>(*e).is_none());
        let joint = |name: &'static str| -> Result<Joint, String> {
            let mut matching = nodes
                .iter()
                .copied()
                .filter(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == name));
            let id = matching
                .next()
                .ok_or_else(|| format!("Arbeitsroboter: {name} fehlt"))?;
            if matching.next().is_some() {
                return Err(format!("Arbeitsroboter: {name} doppelt"));
            }
            let rest = *world
                .get::<Transform>(id)
                .ok_or_else(|| format!("Arbeitsroboter: {name} ohne Pose"))?;
            if !rest.translation.is_finite()
                || !rest.rotation.is_near_identity()
                || !rest.scale.is_finite()
                || rest.scale.distance_squared(Vec3::ONE) > 1e-8
            {
                return Err(format!("Arbeitsroboter: ungültige Grundpose {name}"));
            }
            Ok(Joint { name, id, rest })
        };
        let under = |name, parent: Joint| -> Result<Joint, String> {
            let child = joint(name)?;
            if world.get::<ChildOf>(child.id).map(ChildOf::parent) != Some(parent.id) {
                return Err(format!(
                    "Arbeitsroboter: {} gehört nicht zu {}",
                    name, parent.name
                ));
            }
            Ok(child)
        };
        let ground = joint("Ground")?;
        let effect = under("Effect", ground)?.rest.translation;
        let body = under("BodySpring", ground)?;
        let eyes = [under("Blink_L", body)?, under("Blink_R", body)?];
        joint("Joint_Signal")?;
        let wheels: Vec<_> = AXLES
            .into_iter()
            .map(|name| under(name, ground))
            .collect::<Result<_, _>>()?;
        if wheels[0].rest.translation.y <= 0. || ground.rest.translation.length_squared() > 1e-8 {
            return Err("Arbeitsroboter: Radkontakt oder Ursprung fehlt".into());
        }
        let mut heads = vec![];
        for [y, p, n, o] in HEADS.into_iter().take(if large { 3 } else { 1 }) {
            let yaw = under(y, ground)?;
            let pivot = under(p, yaw)?;
            let outlet = under(o, pivot)?;
            under(n, pivot)?;
            if pivot.rest.translation.length_squared() > 1e-8
                || outlet.rest.translation.truncate().length_squared() > 1e-8
                || outlet.rest.translation.z >= 0.
                || yaw.rest.translation.y <= 0.
                || effect.z >= yaw.rest.translation.z
            {
                return Err(format!(
                    "Arbeitsroboter: {} hat keine freie Auslassachse",
                    outlet.name
                ));
            }
            heads.push(Head { yaw, pivot, outlet });
        }
        Ok(Self {
            meshes,
            wheels,
            heads,
            body,
            eyes,
            effect,
        })
    }

    fn joints(&self) -> impl Iterator<Item = Joint> + '_ {
        std::iter::once(self.body)
            .chain(self.eyes)
            .chain(self.wheels.iter().copied())
            .chain(self.heads.iter().flat_map(|h| [h.yaw, h.pivot]))
    }

    fn pose(&self, world: &mut World, motion: &Motion, scale: f32) -> Result<(), String> {
        let mut body = self.body.rest;
        body.translation.y += motion.lift * scale;
        body.rotation = Quat::from_rotation_x(motion.nod) * Quat::from_rotation_z(motion.roll);
        self.body.write(world, body)?;
        for eye in self.eyes {
            let mut t = eye.rest;
            t.scale.y = motion.blink;
            eye.write(world, t)?;
        }
        let rotation = Quat::from_rotation_x(motion.spin);
        for wheel in &self.wheels {
            wheel.write(
                world,
                Transform {
                    rotation,
                    ..wheel.rest
                },
            )?;
        }
        for (h, angle) in self.heads.iter().zip(motion.angles) {
            h.yaw.write(
                world,
                h.yaw.rest.with_rotation(Quat::from_rotation_y(angle.x)),
            )?;
            h.pivot.write(
                world,
                h.pivot.rest.with_rotation(Quat::from_rotation_x(angle.y)),
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lamp {
    Off,
    Ready,
    Drive,
    Heat,
    Alert,
}

// The six lens nodes per LOD reuse one immutable material palette across
// all instances. Only the UV matrix of the private, per-robot belt changes.
#[derive(Resource, Clone)]
struct Lenses {
    status: [Handle<StandardMaterial>; 5],
    hot: Handle<StandardMaterial>,
}

impl Lenses {
    fn from_glb(
        world: &mut World,
        source: Handle<StandardMaterial>,
        ceramic: &Handle<StandardMaterial>,
    ) -> Result<Self, String> {
        if let Some(bank) = world.get_resource::<Self>() {
            return Ok(bank.clone());
        }
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let base = materials
            .get(&source)
            .ok_or("Arbeitsroboter: Statusmaterial fehlt")?
            .clone();
        let cold = materials
            .get(ceramic)
            .ok_or("Arbeitsroboter: Keramik fehlt")?
            .clone();
        let lenses = Self {
            hot: materials.add(StandardMaterial {
                emissive: LinearRgba::rgb(3.2, 0.93, 0.15),
                ..cold
            }),
            status: [
                (Color::srgb(0.20, 0.28, 0.31), 0.0),
                (Color::srgb(0.40, 0.93, 0.85), 0.85),
                (Color::srgb(1.0, 0.72, 0.22), 1.15),
                (Color::srgb(1.0, 0.38, 0.10), 2.45),
                (Color::srgb(1.0, 0.31, 0.23), 0.8),
            ]
            .map(|(color, energy)| {
                materials.add(StandardMaterial {
                    base_color: color,
                    emissive: color.to_linear() * energy,
                    ..base.clone()
                })
            }),
        };
        world.insert_resource(lenses.clone());
        Ok(lenses)
    }
}

fn indicators(s: Signal) -> [Lamp; 3] {
    use Lamp::*;
    if s.firing() {
        return [Ready, Drive, Heat];
    }
    match s.activity {
        Activity::Blocked => [Alert, Off, Alert],
        Activity::WaitingSupply => [Drive, Off, Off],
        Activity::Paused => [Off, Drive, Off],
        Activity::Complete => [Ready; 3],
        _ if s.travel_m > 0. => [Ready, Drive, Off],
        _ => [Ready, Off, Off],
    }
}

type OpticalDistance<'a> = dyn FnMut(&World, Vec3, Vec3) -> Option<f32> + 'a;

struct Binding {
    tiers: [Tier; 3],
    tread: Handle<StandardMaterial>,
    lenses: Lenses,
    lights: Vec<(Entity, usize)>,
    coils: Vec<(Entity, Handle<StandardMaterial>)>,
    previous: Option<[Lamp; 3]>,
    jets: Vec<Plume>,
    fx_meshes: Vec<Entity>,
    dimensions: Dimensions,
}

impl Binding {
    fn new(world: &mut World, tiers: [Tier; 3], large: bool) -> Result<Self, String> {
        let dimensions = Dimensions::read(&tiers[0], large);
        let mut belts = Vec::new();
        let mut lights = Vec::new();
        let mut coils = Vec::new();
        for (tier, band) in tiers.iter().zip(bands(large)) {
            let mut count = [0; 3];
            let before = belts.len();
            let first_coil = coils.len();
            for &mesh in &tier.meshes {
                world.entity_mut(mesh).insert(band.clone());
                match world
                    .get::<GltfMaterialName>(mesh)
                    .map(|name| name.0.as_str())
                {
                    Some("Tread") => belts.push(mesh),
                    // The rear lamps also use Ceramic. Restrict hot glow to
                    // the recessed windings below the actual pitch joints.
                    Some("Ceramic")
                        if world.get::<ChildOf>(mesh).is_some_and(|p| {
                            tier.heads.iter().any(|h| h.pivot.id == p.parent())
                        }) =>
                    {
                        let cold = world
                            .get::<MeshMaterial3d<StandardMaterial>>(mesh)
                            .ok_or("Arbeitsroboter: Heizwendel ohne Material")?
                            .0
                            .clone();
                        coils.push((mesh, cold));
                    }
                    Some("Status") => {
                        let name = world
                            .get::<ChildOf>(mesh)
                            .and_then(|parent| world.get::<Name>(parent.parent()))
                            .ok_or("Arbeitsroboter: Statuslinse ohne Knoten")?;
                        let channel = match name.as_str() {
                            "Status signal_0" => 0,
                            "Status signal_1" => 1,
                            "Status signal_2" => 2,
                            _ => {
                                return Err(format!(
                                    "Arbeitsroboter: unbekannte Statuslinse {name}"
                                ));
                            }
                        };
                        count[channel] += 1;
                        lights.push((mesh, channel));
                    }
                    _ => {}
                }
            }
            if belts.len() == before || count != [2; 3] {
                return Err("Arbeitsroboter: Laufband oder Statuspaar im LOD fehlt".into());
            }
            if coils.len() - first_coil != tier.heads.len() {
                return Err("Arbeitsroboter: Heizwendel im LOD fehlt".into());
            }
        }
        let material = |mesh| {
            world
                .get::<MeshMaterial3d<StandardMaterial>>(mesh)
                .map(|m| m.0.clone())
                .ok_or("Arbeitsroboter: GLB-Material fehlt")
        };
        let lens = material(lights[0].0)?;
        let belt = material(belts[0])?;
        let lenses = Lenses::from_glb(world, lens, &coils[0].1)?;
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let template = materials
            .get(&belt)
            .ok_or("Arbeitsroboter: Laufbandmaterial fehlt")?
            .clone();
        let tread = materials.add(template);
        for mesh in belts {
            world.entity_mut(mesh).insert(MeshMaterial3d(tread.clone()));
        }

        // A single, always coincident outlet subtree for each physical
        // burner. The dither ranges only affect GLB mesh leaves, so crossfade
        // cannot duplicate or drop a plume. Its source inherits both joints.
        let mut jets = Vec::new();
        let mut fx_meshes = Vec::new();
        for head in &tiers[0].heads {
            jets.push(Plume::spawn(world, head.outlet.id, dimensions.scale));
            fx_meshes.extend(
                descendants(world, head.outlet.id)?
                    .into_iter()
                    .filter(|&e| world.get::<Mesh3d>(e).is_some()),
            );
        }
        Ok(Self {
            tiers,
            tread,
            lenses,
            lights,
            coils,
            previous: None,
            jets,
            fx_meshes,
            dimensions,
        })
    }

    fn apply(
        &mut self,
        world: &mut World,
        motion: &Motion,
        signal: Signal,
        sample: &mut OpticalDistance<'_>,
    ) -> Result<(), String> {
        for tier in &self.tiers {
            tier.pose(world, motion, self.dimensions.scale)?;
        }

        if signal.visible {
            let state = indicators(signal);
            if self.previous != Some(state) {
                let status = self
                    .lights
                    .iter()
                    .map(|&(id, channel)| (id, &self.lenses.status[state[channel] as usize]));
                let coils = self.coils.iter().map(|(id, cold)| {
                    (
                        *id,
                        if signal.firing() {
                            &self.lenses.hot
                        } else {
                            cold
                        },
                    )
                });
                for (id, target) in status.chain(coils) {
                    let mut material = world
                        .get_mut::<MeshMaterial3d<StandardMaterial>>(id)
                        .ok_or("Arbeitsroboter: Statuslinse oder Heizwendel verloren")?;
                    if material.0 != *target {
                        material.0 = target.clone();
                    }
                }
                self.previous = Some(state);
            }
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            let mut tread = materials
                .get_mut(&self.tread)
                .ok_or("Arbeitsroboter: Laufband verloren")?;
            if tread.uv_transform.translation.x != motion.tread_u {
                tread.uv_transform.translation.x = motion.tread_u;
            }
        }
        for (jet, (head, angle)) in self
            .jets
            .iter_mut()
            .zip(self.tiers[0].heads.iter().zip(motion.angles))
        {
            // Use this frame's actual local chain, never last frame's propagated
            // GlobalTransform. A freshly opened depression can already be
            // lower than the tracks. On a stage without published ground,
            // use the commissioning plane, never an old world's hit.
            let outlet = mouth(head, angle);
            let (flat, gain) = beam(outlet, motion.heat);
            let length = if gain > 0. {
                sample(world, outlet.translation, outlet.rotation * Vec3::NEG_Z).unwrap_or(flat)
            } else {
                0.
            };
            jet.update(world, gain, motion.time, length)?;
        }
        Ok(())
    }
}

fn mouth(head: &Head, angle: Vec2) -> Transform {
    head.yaw
        .rest
        .with_rotation(Quat::from_rotation_y(angle.x))
        .mul_transform(
            head.pivot
                .rest
                .with_rotation(Quat::from_rotation_x(angle.y)),
        )
        .mul_transform(head.outlet.rest)
}

fn beam(outlet: Transform, heat: f32) -> (f32, f32) {
    if heat == 0. {
        return (0., 0.);
    }
    let forward = outlet.rotation * Vec3::NEG_Z;
    // A real receipt can arrive during the turn down. Do not project a
    // horizontal or upward search pose onto the surrounding scene.
    if forward.y > -0.75 || outlet.translation.y <= 0. {
        return (0., 0.);
    }
    let fade = smooth((-forward.y - 0.75) / 0.17);
    (outlet.translation.y / -forward.y, heat * fade)
}

#[derive(Clone, Copy)]
struct Dimensions {
    large: bool,
    scale: f32,
    radius: f32,
    circuit: f32,
    depression: f32,
    trail_m: f32,
}

impl Dimensions {
    fn read(tier: &Tier, large: bool) -> Self {
        let front = tier.wheels[0].rest.translation;
        let rear = tier.wheels[2].rest.translation;
        let pivot = tier.heads[0].yaw.rest.translation;
        Self {
            large,
            // drive.py authors the axle at 17% of one hull unit. Read
            // the actual GLB scale, irrespective of active balance values.
            scale: front.y / 0.17,
            radius: front.y,
            circuit: 2. * (rear.z - front.z).abs() + TAU * front.y,
            // Effect defines the central work station, projected onto the
            // tangent plane. The wide machine has three parallel lanes.
            depression: -pivot.y.atan2(pivot.z - tier.effect.z),
            trail_m: rear.z + front.y - tier.effect.z,
        }
    }
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

fn blink(distance_s: f32, large: bool) -> f32 {
    1. - smooth(distance_s.abs() / if large { 0.14 } else { 0.11 })
}

/// All timing below shapes the visual performance only. Pose is a consumer
/// of the last accepted displacement. No distance is integrated from dt.
#[derive(Default)]
struct Motion {
    spin: f32,
    tread_u: f32,
    angles: [Vec2; 3],
    pitch_drive: [f32; 3],
    lift: f32,
    nod: f32,
    roll: f32,
    blink: f32,
    heat: f32,
    aim_hold_m: f32,
    drive: f32,
    follow: f32,
    turn: f32,
    time: f32,
    since_change: f32,
    glance_after: f32,
    glance_phase: f32,
    last: Option<(Activity, bool)>,
    visible: bool,
}

impl Motion {
    // Only the two eyes and yaw bearings wake up. Between these short
    // gestures the renderer skips the entire binding, including materials.
    fn idle_glance(&mut self, dt: f32, large: bool) -> bool {
        let waiting = self.glance_after >= 0.;
        self.glance_after -= dt;
        if self.glance_after >= 0. || dt == 0. {
            return false;
        }
        let duration = if large { 2.2 } else { 1.8 };
        let elapsed = (-self.glance_after).min(duration);
        let side = if self.glance_phase < 0.5 { -1. } else { 1. };
        if elapsed == duration {
            self.glance_phase = (self.glance_phase + 0.618_034).fract();
            self.glance_after = 11. + 12. * self.glance_phase;
            if waiting {
                return false; // a long suspended frame skipped the whole gesture
            }
        }
        self.blink = 1. - 0.88 * blink(elapsed - 0.18 * duration, large);
        for (i, angle) in self.angles.iter_mut().enumerate() {
            // The centre leads, the outer bearings follow a fraction later.
            let delay = if large && i != 1 { 0.09 } else { 0. };
            let t = (elapsed - delay) / (duration - delay);
            let envelope = smooth(t * 2.4) * smooth((1. - t) * 2.4);
            angle.x = side * yaw_limit(large).to_radians() * 0.25 * envelope;
        }
        true
    }

    /// Keep a head looking in the old direction as the chassis turns
    /// beneath it, up to the physical yaw stop. The servo then catches up.
    fn absorb_turn(&mut self, radians: f32, large: bool) {
        if !self.visible || !radians.is_finite() {
            return;
        }
        // The accepted contact takes precedence over a generous visual
        // follow-through. A hot head remains within its narrow working pan.
        let limit = yaw_limit(large).to_radians() * if self.aim_hold_m > 0. { 0.25 } else { 1. };
        for angle in &mut self.angles {
            angle.x = (angle.x - radians).clamp(-limit, limit);
        }
        self.turn = (self.turn + radians).clamp(-1., 1.);
    }

    fn step(&mut self, signal: Signal, dims: Dimensions, preview: Option<Vec2>) -> bool {
        let moving = signal.travel_m > 0.;
        let firing = signal.firing();
        let dt = signal.dt_s;
        if moving {
            // Negative X rotation rolls towards -Z. U increases towards
            // +Z along the bottom, so the band must scroll in negative U.
            self.spin = (self.spin - signal.travel_m / dims.radius) % TAU;
            self.tread_u = (self.tread_u - signal.travel_m / dims.circuit) % 1.;
        }
        let was_visible = std::mem::replace(&mut self.visible, signal.visible);
        if !signal.visible {
            self.heat = 0.;
            self.aim_hold_m = 0.;
            self.turn = 0.;
            self.last = None;
            return was_visible;
        }
        if let Some(angle) = preview {
            // Repeatable comparison at the mechanical stops, identical
            // suspension and eye pose in every forced LOD.
            self.angles = [angle; 3];
            self.pitch_drive = [angle.y; 3];
            self.lift = 0.;
            self.nod = 0.;
            self.roll = 0.;
            self.blink = 1.;
            self.heat = 0.;
            return true;
        }
        // One stretch of rolling motion can straddle intermittent dry
        // spots. Never re-trigger the whole start performance on each tick.
        let mode = if moving {
            Activity::Travelling
        } else {
            signal.activity
        };
        if self.last != Some((mode, moving)) {
            self.last = Some((mode, moving));
            self.since_change = 0.;
        } else if !moving && self.since_change >= 4. {
            return mode == Activity::Idle && self.idle_glance(dt, dims.large);
        }
        self.since_change += dt;
        self.time = (self.time + dt) % (100. * TAU);
        let t = self.time;
        let age = self.since_change;
        let awake = if moving {
            1.
        } else {
            1. - smooth((age - 1.) / 1.65)
        };
        let settled = !moving && age >= 4.;
        if settled && mode == Activity::Idle {
            // Reuse the per-resident phase. Neighbours stop and look around
            // at different times even when they were bought in one session.
            self.glance_phase = (t / TAU).fract();
            self.glance_after = 5. + 9. * self.glance_phase;
        }
        let target = if moving { 1. } else { 0. };
        let ease = |rate: f32| if settled { 1. } else { 1. - (-dt * rate).exp() };
        let mass = if dims.large { 0.76 } else { 1.0 };
        // A brief dry seam need not jerk the heavy gimbal upwards. Only
        // the *pose* coasts: heat and the amber work light stop immediately.
        // A series of single work receipts can be interleaved with already
        // clear cells. Keep the yoke aimed until the rear of the track has
        // passed the last active strip. Only accepted displacement counts.
        self.aim_hold_m = if firing {
            dims.trail_m
        } else if moving && signal.activity == Activity::Travelling {
            (self.aim_hold_m - signal.travel_m).max(0.)
        } else {
            0.
        };
        self.drive += (target - self.drive) * ease(19. * mass);
        self.follow += (target - self.follow) * ease(5. * mass);
        let transfer = ((self.drive - self.follow) * 2.).clamp(-1., 1.);
        let ripple = self.spin * 2.;
        let bounce = self.drive * ripple.sin();
        // Keep the wheels, axle mounts and outlet pivots outside BodySpring.
        // Difference of fast and slow dampers gives a brief nod on pull-away,
        // then the opposite nod at the stop, without a frame-rate derivative.
        self.nod = (transfer + 0.18 * bounce).to_radians();
        self.turn *= 1. - ease(5. * mass);
        self.roll = (self.drive * 0.43 * self.spin.sin() - self.turn * 0.70).to_radians();
        self.lift = 0.002 * bounce - 0.0015 * transfer.abs() + 0.0004 * awake * (t * 2.2).sin();

        let start = blink(age - 0.28, dims.large);
        let next = if moving {
            blink((age + 1.25) % 4.8 - 0.40, dims.large)
        } else {
            0.
        };
        let check = if mode == Activity::Blocked {
            blink(age - 0.61, dims.large)
        } else {
            0.
        };
        self.blink = 1. - 0.88 * start.max(next).max(check);

        let rate = if dims.large { 1.18 } else { 1.73 };
        let rest = match mode {
            Activity::Paused => -24.,
            Activity::WaitingSupply => -31.,
            Activity::Complete => -7.,
            Activity::Blocked => -18.,
            _ => -13.,
        };
        let limit = yaw_limit(dims.large);
        // Exact solution of two equal dampers in series. The heavy barrel
        // accelerates from rest instead of taking its largest step on the
        // very first work frame. Both stages remain between the stops.
        let step = (dt * mass * if firing { 20. } else { 12. }).min(80.);
        let decay = if settled { 0. } else { (-step).exp() };
        let pan = ease(mass * if firing { 20. } else { 8. });
        for (i, angle) in self.angles.iter_mut().enumerate() {
            // On the wide bar the centre head leads the search. During
            // work all three settle into parallel lanes with one slow pan.
            let lane = if dims.large { i as f32 - 1. } else { 0. };
            let phase = rate * t - lane * 0.67;
            let (yaw, pitch) = if self.aim_hold_m > 0. {
                (
                    0.25 * limit * (0.90 * t).sin(),
                    dims.depression.to_degrees(),
                )
            } else if moving {
                (0.82 * limit * phase.sin(), -34. + 7. * (phase * 2.).cos())
            } else {
                (
                    0.45 * limit * phase.sin() * awake,
                    rest + awake * 7. * (phase * 1.35).sin(),
                )
            };
            let goal = Vec2::new(
                yaw.clamp(-limit, limit).to_radians(),
                pitch.clamp(PITCH_MIN, PITCH_MAX).to_radians(),
            );
            angle.x += (goal.x - angle.x) * pan;
            let offset = self.pitch_drive[i] - goal.y;
            angle.y = goal.y + ((angle.y - goal.y) + step * offset) * decay;
            self.pitch_drive[i] = goal.y + offset * decay;
        }
        self.heat = if firing {
            self.heat + (1. - self.heat) * ease(22.)
        } else {
            0.
        };
        true
    }
}

pub(super) struct Rig {
    pub(super) roots: [Entity; 3],
    large: bool,
    bound: Option<Binding>,
    motion: Motion,
    preview: Option<Vec2>,
}

impl Rig {
    /// Neighbours do not search the verge in lockstep. Only the visual
    /// phase changes, never the displacement or delivery of receipts.
    pub(super) fn stagger(&mut self, ordinal: u32) {
        self.motion.time = (ordinal as f32 * 2.3999631) % TAU;
    }

    pub(super) fn heading_change(&mut self, radians: f32) {
        self.motion.absorb_turn(radians, self.large);
    }

    pub(super) fn pads(&self) -> Option<[Vec2; 6]> {
        let wheels = &self.bound.as_ref()?.tiers[0].wheels;
        Some(std::array::from_fn(|i| wheels[i].rest.translation.xz()))
    }

    /// Tilt the three display instances together. The paid parent, its
    /// heading and the contact calculation always keep their radial frame.
    pub(super) fn seat(&self, world: &mut World, correction: Transform) -> Result<(), String> {
        for root in self.roots {
            let mut pose = world
                .get_mut::<Transform>(root)
                .ok_or("Arbeitsroboter: LOD-Wurzel fehlt")?;
            pose.set_if_neq(correction);
        }
        Ok(())
    }

    pub(super) fn prepare(&mut self, world: &mut World) -> Result<bool, String> {
        // A missing root is different from a pending asynchronous import.
        // Never ask the owner to set visibility on a despawned entity.
        if self.roots.iter().any(|&e| world.get_entity(e).is_err()) {
            return Err("Arbeitsroboter: LOD-Wurzel verloren".into());
        }
        let spawner = world.resource::<WorldInstanceSpawner>();
        if !self.roots.iter().all(|root| {
            world
                .get::<WorldInstance>(*root)
                .is_some_and(|instance| spawner.instance_is_ready(**instance))
        }) {
            return Ok(false);
        }
        if self.bound.is_some() {
            return Ok(true);
        }
        let [near, mid, far] = self.roots.map(|root| Tier::bind(world, root, self.large));
        let tiers = [near?, mid?, far?];
        for tier in &tiers[1..] {
            let mismatch = tiers[0]
                .joints()
                .zip(tier.joints())
                .any(|(a, b)| a.rest != b.rest)
                || tiers[0].effect != tier.effect
                || tiers[0]
                    .heads
                    .iter()
                    .zip(&tier.heads)
                    .any(|(a, b)| a.outlet.rest != b.outlet.rest);
            if mismatch {
                return Err("Arbeitsroboter: LOD-Gelenke nicht deckungsgleich".into());
            }
        }
        let binding=Binding::new(world, tiers, self.large)?;
        self.mark_ranges(world,&binding)?;
        self.bound=Some(binding);
        Ok(true)
    }

    fn mark_ranges(&self,world:&mut World,binding:&Binding)->Result<(),String>{
        let owner=world.get::<ChildOf>(self.roots[0]).ok_or("Arbeitsroboter: LOD owner missing")?.parent();
        let expected=bands(self.large);
        for (lod,tier) in binding.tiers.iter().enumerate(){
            let root=self.roots[lod];
            if world.get::<ChildOf>(root).map(ChildOf::parent)!=Some(owner){return Err("Arbeitsroboter: foreign LOD owner".into());}
            let model=world.get::<WorldAssetRoot>(root).ok_or("Arbeitsroboter: LOD source missing")?.0.id();
            let instance=**world.get::<WorldInstance>(root).ok_or("Arbeitsroboter: LOD instance missing")?;
            for &entity in &tier.meshes{
                let mesh=world.get::<Mesh3d>(entity).ok_or("Arbeitsroboter: LOD mesh missing")?.0.id();
                let parent=world.get::<ChildOf>(entity).ok_or("Arbeitsroboter: LOD primitive parent missing")?.parent();
                if world.get::<VisibilityRange>(entity)!=Some(&expected[lod]){return Err("Arbeitsroboter: LOD interval missing".into());}
                world.entity_mut(entity).insert(RobotRangePass{entity,mesh,parent,root,owner,model,instance,lod,large:self.large});
            }
        }Ok(())
    }

    /// A constant-size private token plus a bounded ancestor chain. The
    /// native paid-row owner is checked separately by its actual presenter.
    /// No scan of the rig's full mesh list or per-frame allocation here.
    pub(super) fn owns_range(&self,world:&World,entity:Entity,range:&VisibilityRange,owner:Entity)->bool{
        let Some(pass)=world.get::<RobotRangePass>(entity)else{return false;};
        if self.bound.is_none()||pass.entity!=entity||pass.owner!=owner||pass.large!=self.large
            ||self.roots.get(pass.lod)!=Some(&pass.root)||*range!=bands(self.large)[pass.lod]
            ||world.get::<Mesh3d>(entity).is_none_or(|m|m.0.id()!=pass.mesh)
            ||world.get::<ChildOf>(entity).map(ChildOf::parent)!=Some(pass.parent)
            ||world.get::<ChildOf>(pass.root).map(ChildOf::parent)!=Some(owner)
            ||world.get::<WorldAssetRoot>(pass.root).is_none_or(|r|r.0.id()!=pass.model)
            ||world.get::<WorldInstance>(pass.root).is_none_or(|i|**i!=pass.instance)
            ||world.get_resource::<WorldInstanceSpawner>().is_none_or(|s|!s.instance_is_ready(pass.instance)){
            return false;
        }
        let mut current=pass.parent;
        for _ in 0..32{
            if current==pass.root{return true;}
            let Some(parent)=world.get::<ChildOf>(current)else{return false;};current=parent.parent();
        }false
    }

    /// Verify the actual pivot chain before a deep station handoff. A
    /// valid mesh count alone cannot detect a reparented outlet.
    #[allow(dead_code)]
    pub(super) fn outlets_current(&self, world: &World) -> bool {
        let parent = |id| world.get::<ChildOf>(id).map(ChildOf::parent);
        self.bound.as_ref().is_some_and(|b| {
            b.tiers.iter().all(|tier| {
                tier.heads.iter().all(|h| {
                    parent(h.yaw.id) == parent(tier.body.id)
                        && parent(h.pivot.id) == Some(h.yaw.id)
                        && parent(h.outlet.id) == Some(h.pivot.id)
                        && world.get::<Transform>(h.outlet.id) == Some(&h.outlet.rest)
                })
            }) && b
                .jets
                .iter()
                .zip(&b.tiers[0].heads)
                .all(|(jet, h)| jet.connected(world, h.outlet.id))
        })
    }

    pub(super) fn primitives(&self) -> impl Iterator<Item = (usize, Entity)> + '_ {
        self.bound
            .iter()
            .flat_map(|b| b.tiers.iter().enumerate())
            .flat_map(|(i, tier)| tier.meshes.iter().map(move |e| (i, *e)))
    }

    pub(super) fn effect_meshes(&self) -> impl Iterator<Item = Entity> + '_ {
        self.bound.iter().flat_map(|b| b.fx_meshes.iter().copied())
    }

    #[allow(dead_code)]
    pub(super) fn update(&mut self, world: &mut World, signal: Signal) -> Result<(), String> {
        self.update_on_surface(world, signal, |_, _, _| None)
    }

    pub(super) fn update_on_surface(
        &mut self,
        world: &mut World,
        signal: Signal,
        mut sample: impl FnMut(&World, Vec3, Vec3) -> Option<f32>,
    ) -> Result<(), String> {
        if !signal.dt_s.is_finite()
            || signal.dt_s < 0.
            || !signal.travel_m.is_finite()
            || signal.travel_m < 0.
        {
            return Err("Arbeitsroboter: ungültiger Anzeigeschritt".into());
        }
        let binding = self
            .bound
            .as_mut()
            .ok_or("Arbeitsroboter: nicht gebunden")?;
        if self.motion.step(signal, binding.dimensions, self.preview) {
            binding.apply(world, &self.motion, signal, &mut sample)?;
        }
        Ok(())
    }

    /// Diagnostic controls used exclusively by the isolated visual review.
    /// No map, input binding, command or network path in the game selects one.
    #[allow(dead_code)]
    pub(super) fn set_preview_lod(
        &mut self,
        world: &mut World,
        lod: Option<usize>,
    ) -> Result<(), String> {
        if lod.is_some_and(|i| i >= 3) {
            return Err("Ungültige LOD-Probe".into());
        }
        let ranges = bands(self.large);
        for (i, mesh) in self.primitives() {
            let mut e = world.entity_mut(mesh);
            // Bevy 0.20.1 specializes the dither shader on changed meshes
            // and materials, not on VisibilityRange removal. A rig already
            // rendered while another one loads would otherwise keep the old
            // shader with an invalid range index and discard the whole hull.
            if e.contains::<VisibilityRange>() != lod.is_none() {
                e.get_mut::<MeshMaterial3d<StandardMaterial>>()
                    .ok_or("Arbeitsroboter: LOD-Prüfung ohne Material")?
                    .set_changed();
            }
            if let Some(selected) = lod {
                e.remove::<VisibilityRange>();
                e.insert(if selected == i {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            } else {
                e.insert((ranges[i].clone(), Visibility::Inherited));
            }
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub(super) fn set_preview_angles(
        &mut self,
        yaw_deg: f32,
        pitch_deg: f32,
    ) -> Result<(), String> {
        if !yaw_deg.is_finite()
            || yaw_deg.abs() > yaw_limit(self.large)
            || !(PITCH_MIN..=PITCH_MAX).contains(&pitch_deg)
        {
            return Err("Gelenkprobe außerhalb der mechanischen Anschläge".into());
        }
        self.preview = Some(Vec2::new(yaw_deg.to_radians(), pitch_deg.to_radians()));
        Ok(())
    }

    #[allow(dead_code)]
    pub(super) fn pose_samples(&self, world: &World) -> Vec<(&'static str, Transform)> {
        self.bound
            .iter()
            .flat_map(|b| b.tiers[0].joints())
            .filter_map(|j| world.get::<Transform>(j.id).map(|pose| (j.name, *pose)))
            .collect()
    }

    #[allow(dead_code)]
    pub(super) fn tread_u(&self) -> f32 {
        self.motion.tread_u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimensions(large: bool) -> Dimensions {
        let scale = if large { 3. } else { 1. };
        Dimensions {
            large,
            scale,
            radius: 0.17 * scale,
            circuit: (1.24 + 0.17 * TAU) * scale,
            depression: -0.24f32.atan2(0.08),
            trail_m: (0.31 + 0.17 + 0.71) * scale,
        }
    }

    fn working() -> Signal {
        Signal {
            dt_s: 1. / 60.,
            travel_m: 0.02,
            activity: Activity::Working,
            confirmed_m2: 0.01,
            visible: true,
        }
    }

    #[test]
    fn intermittent_receipts_hold_the_pose_but_never_light_a_clear_cell() {
        for large in [false, true] {
            let d = dimensions(large);
            let mut motion = Motion::default();
            let dry = Signal {
                activity: Activity::Travelling,
                confirmed_m2: 0.,
                travel_m: d.trail_m / 12.,
                ..working()
            };
            for _ in 0..60 {
                motion.step(working(), d, None);
            }
            for _ in 0..10 {
                motion.step(dry, d, None);
                assert!(motion.aim_hold_m > 0. && motion.heat == 0.);
                assert!((motion.angles[0].y - d.depression).abs() < 1e-4);
            }
            for _ in 0..3 {
                motion.step(dry, d, None);
            }
            assert_eq!(motion.aim_hold_m, 0.);
            motion.step(working(), d, None);
            motion.step(
                Signal {
                    activity: Activity::Paused,
                    travel_m: 0.,
                    ..dry
                },
                d,
                None,
            );
            assert_eq!((motion.heat, motion.aim_hold_m), (0., 0.));
        }
    }

    #[test]
    fn only_a_current_visible_moving_receipt_lights_the_burner() {
        let d = dimensions(false);
        for rejected in [
            Signal {
                activity: Activity::Idle,
                ..working()
            },
            Signal {
                activity: Activity::Travelling,
                ..working()
            },
            Signal {
                activity: Activity::Paused,
                ..working()
            },
            Signal {
                activity: Activity::WaitingSupply,
                ..working()
            },
            Signal {
                activity: Activity::Blocked,
                ..working()
            },
            Signal {
                activity: Activity::Complete,
                ..working()
            },
            Signal {
                travel_m: 0.,
                ..working()
            },
            Signal {
                dt_s: 0.,
                ..working()
            },
            Signal {
                visible: false,
                ..working()
            },
            Signal {
                confirmed_m2: 0.,
                ..working()
            },
            Signal {
                confirmed_m2: f64::NAN,
                ..working()
            },
        ] {
            let mut motion = Motion::default();
            for _ in 0..305 {
                motion.step(working(), d, None);
            }
            assert!(motion.heat > 0.99);
            assert!(!rejected.firing());
            assert_ne!(indicators(rejected), indicators(working()));
            motion.step(rejected, d, None);
            assert_eq!(motion.heat, 0.);
        }
    }

    #[test]
    fn axle_and_belt_follow_metres_not_elapsed_time_then_sleep() {
        for large in [false, true] {
            let d = dimensions(large);
            let mut motion = Motion::default();
            for _ in 0..24 {
                motion.step(
                    Signal {
                        travel_m: d.circuit / 96.,
                        activity: Activity::Travelling,
                        ..working()
                    },
                    d,
                    None,
                );
            }
            assert!((motion.tread_u + 0.25).abs() < 1e-5);
            assert!((motion.spin + d.circuit * 0.25 / d.radius).abs() < 1e-5);
            let locked = (motion.spin, motion.tread_u);
            let idle = Signal {
                travel_m: 0.,
                activity: Activity::Travelling,
                ..working()
            };
            for _ in 0..300 {
                motion.step(idle, d, None);
            }
            assert_eq!(locked, (motion.spin, motion.tread_u));
            assert_eq!((motion.lift, motion.nod, motion.roll), (0., 0., 0.));
            assert!(!motion.step(idle, d, None));
            assert!(motion.step(working(), d, None));
        }
    }

    #[test]
    fn only_idle_wakes_for_staggered_glances_between_long_quiet_windows() {
        let idle = Signal {
            dt_s: 1. / 32.,
            travel_m: 0.,
            activity: Activity::Idle,
            confirmed_m2: 0.,
            visible: true,
        };
        for large in [false, true] {
            let d = dimensions(large);
            let first = [0., 2.3999631].map(|time| {
                let mut m = Motion { time, ..default() };
                for _ in 0..4 * 32 {
                    assert!(m.step(idle, d, None));
                }
                let mut starts = Vec::new();
                let mut active = false;
                let mut last = 0;
                let mut blinks = 0;
                let mut peak = 0f32;
                for frame in 0..48 * 32 {
                    let old = m.angles[0].x;
                    let blink_before = m.blink;
                    let draw = m.step(idle, d, None);
                    assert_eq!(
                        (m.spin, m.tread_u, m.heat, m.lift, m.nod, m.roll),
                        (0., 0., 0., 0., 0., 0.)
                    );
                    assert!((m.angles[0].x - old).to_degrees().abs() < 0.6);
                    assert!((m.angles[0].y.to_degrees() + 13.).abs() < 0.001);
                    if draw {
                        if !active {
                            assert!(
                                frame - last >= if starts.is_empty() { 5 * 32 } else { 10 * 32 }
                            );
                            starts.push(frame);
                        }
                        last = frame;
                        peak = peak.max(m.angles[0].x.to_degrees().abs());
                        if blink_before > 0.5 && m.blink <= 0.5 {
                            blinks += 1;
                        }
                    } else {
                        assert!(m.angles.iter().all(|angle| angle.x == 0.));
                        assert_eq!(m.blink, 1.);
                    }
                    active = draw;
                }
                assert!(starts.len() >= 2 && blinks >= 2);
                assert!((peak - 0.25 * yaw_limit(large)).abs() < 0.001);
                starts[0]
            });
            assert_ne!(first[0], first[1]);
            for activity in [
                Activity::Paused,
                Activity::Complete,
                Activity::Blocked,
                Activity::WaitingSupply,
                Activity::Travelling,
            ] {
                let mut m = Motion::default();
                let signal = Signal { activity, ..idle };
                for frame in 0..48 * 32 {
                    assert_eq!(m.step(signal, d, None), frame < 4 * 32);
                }
            }
        }
    }

    #[test]
    fn nod_blink_and_all_stops_hold_over_interruptions() {
        for large in [false, true] {
            let d = dimensions(large);
            for dt_s in [1. / 120., 1. / 24., 0.125, 0.25] {
                let mut m = Motion::default();
                for i in 0..500 {
                    let mut s = working();
                    s.dt_s = dt_s;
                    if i % 100 == 12 {
                        m.absorb_turn(std::f32::consts::FRAC_PI_2, large);
                        assert_eq!(m.angles[0].x, -yaw_limit(large).to_radians());
                    } else if i % 100 == 34 {
                        m.absorb_turn(-std::f32::consts::FRAC_PI_2, large);
                        assert_eq!(m.angles[0].x, yaw_limit(large).to_radians() * 0.25);
                    }
                    if i % 100 < 25 {
                        s.activity = Activity::Travelling;
                    }
                    if i % 100 >= 68 {
                        s.travel_m = 0.;
                        s.activity = Activity::Blocked;
                    }
                    m.step(s, d, None);
                    assert!(m.nod.to_degrees().abs() <= 1.2 && m.roll.to_degrees().abs() <= 1.2);
                    assert!(m.lift.abs() <= 0.004 && (0.12..=1.).contains(&m.blink));
                    for a in m.angles {
                        assert!(a.x.to_degrees().abs() <= yaw_limit(large));
                        assert!((PITCH_MIN..=PITCH_MAX).contains(&a.y.to_degrees()));
                    }
                }
            }
        }
    }

    #[test]
    fn pitch_accelerates_and_settles_without_frame_rate_dependence() {
        for large in [false, true] {
            let dims = dimensions(large);
            let mut reference = None::<f32>;
            for fps in [24, 60, 120] {
                let mut m = Motion::default();
                let s = Signal {
                    dt_s: 1. / fps as f32,
                    ..working()
                };
                let mut previous = 0.;
                let mut initial = 0.;
                for i in 0..fps / 4 {
                    m.step(s, dims, None);
                    let pitch = m.angles[0].y;
                    assert!((dims.depression..=previous).contains(&pitch));
                    if i == 0 {
                        initial = -pitch;
                    } else if i == 1 {
                        assert!(previous - pitch > initial);
                    }
                    previous = pitch;
                }
                assert!((*reference.get_or_insert(previous) - previous).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn outlet_direction_and_effect_station_share_the_current_local_chain() {
        let joint = |name, translation| Joint {
            name,
            id: Entity::PLACEHOLDER,
            rest: Transform::from_translation(translation),
        };
        for large in [false, true] {
            let d = dimensions(large);
            let scale = d.scale;
            for x in if large { vec![-0.8, 0., 0.8] } else { vec![0.] } {
                let origin = Vec3::new(x, 0.24 * scale, -0.63 * scale);
                let nozzle = Head {
                    yaw: joint("NozzleYaw", origin),
                    pivot: joint("NozzlePivot", Vec3::ZERO),
                    outlet: joint("HeatOutlet", Vec3::NEG_Z * 0.165 * scale),
                };
                assert_eq!(beam(mouth(&nozzle, Vec2::ZERO), 1.), (0., 0.));
                for yaw in [-0.08, 0., 0.08] {
                    let angles = Vec2::new(yaw, d.depression);
                    let (length, gain) = beam(mouth(&nozzle, angles), 1.);
                    assert!(length > 0. && gain > 0.);
                    let axis = Quat::from_rotation_y(yaw)
                        * Quat::from_rotation_x(d.depression)
                        * Vec3::NEG_Z;
                    let hit = origin + axis * (0.165 * scale + length);
                    assert!(hit.y.abs() < 1e-6);
                    if yaw == 0. {
                        assert!(hit.distance(Vec3::new(x, 0., -0.71 * scale)) < 1e-6);
                    }
                }
            }
        }
    }

    #[test]
    fn dither_uses_the_same_origin_and_complementary_margins() {
        for large in [false, true] {
            let levels = bands(large);
            for pair in levels.windows(2) {
                let range = &pair[0].end_margin;
                assert_eq!(range, &pair[1].start_margin);
                assert!(range.end > range.start);
                assert!(!pair[0].use_aabb && !pair[1].use_aabb);
            }
            for sample in 0..=400 {
                let count = levels
                    .iter()
                    .filter(|l| l.is_visible_at_all(sample as f32 / 10.))
                    .count();
                assert!((1..=2).contains(&count));
            }
        }
    }

    fn fixture(world: &mut World, source: Handle<StandardMaterial>) -> (Entity, Tier) {
        let root = world.spawn_empty().id();
        let mut node = |parent, name, translation| {
            world
                .spawn((
                    ChildOf(parent),
                    Name::new(name),
                    Transform::from_translation(translation),
                ))
                .id()
        };
        let ground = node(root, "Ground", Vec3::ZERO);
        let body = node(ground, "BodySpring", Vec3::Y * 0.39);
        node(body, "Joint_Signal", Vec3::Y * 0.12);
        node(body, "Blink_L", Vec3::NEG_X * 0.1);
        node(body, "Blink_R", Vec3::X * 0.1);
        node(ground, "Effect", Vec3::new(0., 0.06, -0.71));
        for (i, name) in AXLES.into_iter().enumerate() {
            node(
                ground,
                name,
                Vec3::new(
                    if i < 3 { -0.52 } else { 0.52 },
                    0.17,
                    0.31 * ((i % 3) as f32 - 1.),
                ),
            );
        }
        let yaw = node(ground, "NozzleYaw", Vec3::new(0., 0.24, -0.63));
        let pivot = node(yaw, "NozzlePivot", Vec3::ZERO);
        node(pivot, "Nozzle", Vec3::NEG_Z * 0.23);
        node(pivot, "HeatOutlet", Vec3::NEG_Z * 0.165);
        // A primitive can share a name with its actual GLTF node.
        world.spawn((
            ChildOf(pivot),
            Name::new("NozzlePivot"),
            Mesh3d::default(),
            MeshMaterial3d(source.clone()),
            GltfMaterialName("Ceramic".into()),
        ));
        world.spawn((
            ChildOf(body),
            Mesh3d::default(),
            MeshMaterial3d(source.clone()),
            GltfMaterialName("Ceramic".into()),
        ));
        for i in 0..6 {
            let lamp = world
                .spawn((ChildOf(body), Name::new(format!("Status signal_{}", i % 3))))
                .id();
            world.spawn((
                ChildOf(lamp),
                Mesh3d::default(),
                MeshMaterial3d(source.clone()),
                GltfMaterialName("Status".into()),
            ));
        }
        world.spawn((
            ChildOf(ground),
            Mesh3d::default(),
            MeshMaterial3d(source),
            GltfMaterialName("Tread".into()),
        ));
        let bound = Tier::bind(world, root, false).unwrap();
        assert_eq!(bound.heads[0].pivot.id, pivot);
        (root, bound)
    }

    #[test]
    fn binding_selects_the_real_gimbal_and_rejects_a_detached_outlet() {
        let mut world = World::new();
        let (root, tier) = fixture(&mut world, Handle::default());
        world
            .entity_mut(tier.heads[0].outlet.id)
            .insert(ChildOf(root));
        assert!(Tier::bind(&world, root, false).is_err());
    }

    fn ready_rig(world: &mut World) -> Rig {
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let source = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let rows: [_; 3] = std::array::from_fn(|_| fixture(world, source.clone()));
        Rig {
            roots: rows.each_ref().map(|r| r.0),
            large: false,
            bound: Some(Binding::new(world, rows.map(|r| r.1), false).unwrap()),
            motion: Motion::default(),
            preview: None,
        }
    }

    #[test]
    fn reparented_outlet_or_missing_lod_cannot_pass_handoff() {
        let mut world = World::new();
        let mut rig = ready_rig(&mut world);
        assert!(rig.outlets_current(&world));
        let tier = &rig.bound.as_ref().unwrap().tiers[1];
        let outlet = tier.heads[0].outlet.id;
        let wrong_parent = tier.body.id;
        world.entity_mut(outlet).insert(ChildOf(wrong_parent));
        assert!(!rig.outlets_current(&world));
        world.entity_mut(rig.roots[2]).despawn();
        assert!(rig.prepare(&mut world).is_err());
    }

    #[test]
    fn seating_uses_axle_pads_without_changing_parent_or_rewriting_steady_lods() {
        let mut world = World::new();
        let rig = ready_rig(&mut world);
        let parent = world.spawn(Transform::from_xyz(2., 5., -4.)).id();
        for root in rig.roots {
            world
                .entity_mut(root)
                .insert((ChildOf(parent), Transform::IDENTITY));
        }
        let pads = rig.pads().unwrap();
        let delta = footing::fit(pads, pads.map(|p| p.x * 0.03 - p.y * 0.02 + 0.01)).unwrap();
        assert_ne!(delta.rotation, Quat::IDENTITY);
        world.clear_trackers();
        rig.seat(&mut world, delta).unwrap();
        assert!(
            !world
                .entity(parent)
                .get_ref::<Transform>()
                .unwrap()
                .is_changed()
        );
        world.clear_trackers();
        rig.seat(&mut world, delta).unwrap();
        for root in rig.roots {
            let t = world.entity(root).get_ref::<Transform>().unwrap();
            assert_eq!(*t, delta);
            assert!(!t.is_changed());
        }
    }

    #[test]
    fn a_quiet_idle_window_does_not_touch_the_render_world() {
        let mut world = World::new();
        let mut rig = ready_rig(&mut world);
        let idle = Signal {
            dt_s: 0.125,
            activity: Activity::Idle,
            travel_m: 0.,
            confirmed_m2: 0.,
            visible: true,
        };
        for _ in 0..32 {
            rig.update(&mut world, idle).unwrap();
        }
        world.clear_trackers();
        for _ in 0..32 {
            rig.update(&mut world, idle).unwrap();
        }
        assert!(!world.is_resource_changed::<Assets<StandardMaterial>>());
        let mut changed = world.query_filtered::<Entity, Or<(
            Changed<Transform>,
            Changed<Visibility>,
            Changed<MeshMaterial3d<StandardMaterial>>,
        )>>();
        assert_eq!(changed.iter(&world).count(), 0);
    }

    #[test]
    fn preview_lod_respecializes_materials_only_when_changing_dither_mode() {
        let mut world = World::new();
        let mut rig = ready_rig(&mut world);
        for (lod, changed) in [(Some(0), true), (Some(1), false), (None, true)] {
            world.clear_trackers();
            rig.set_preview_lod(&mut world, lod).unwrap();
            for (_, mesh) in rig.primitives() {
                let e = world.entity(mesh);
                assert_eq!(e.contains::<VisibilityRange>(), lod.is_none());
                assert_eq!(
                    e.get_ref::<MeshMaterial3d<StandardMaterial>>()
                        .unwrap()
                        .is_changed(),
                    changed
                );
            }
        }
    }

    #[test]
    fn three_lods_share_one_jet_and_belt_but_not_another_robots_motion() {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        let source = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let assemble = |w: &mut World| {
            let tiers = std::array::from_fn(|_| fixture(w, source.clone()).1);
            Binding::new(w, tiers, false).unwrap()
        };
        let mut a = assemble(&mut world);
        let b = assemble(&mut world);
        assert_ne!(a.tread, b.tread);
        assert_eq!(a.lenses.status, b.lenses.status);
        let mut m = Motion::default();
        for _ in 0..40 {
            m.step(working(), a.dimensions, None);
        }
        a.apply(&mut world, &m, working(), &mut |_, _, _| None)
            .unwrap();
        assert_eq!(a.coils.len(), 3);
        for &(id, _) in &a.coils {
            assert_eq!(
                world.get::<MeshMaterial3d<StandardMaterial>>(id).unwrap().0,
                a.lenses.hot
            );
        }
        let jets: Vec<_> = a
            .fx_meshes
            .iter()
            .copied()
            .filter(|e| {
                world
                    .get::<Name>(*e)
                    .is_some_and(|n| n.as_str() == "HeatJet")
            })
            .collect();
        assert_eq!(jets.len(), 1);
        let jet = jets[0];
        assert_eq!(
            world.get::<ChildOf>(jet).unwrap().parent(),
            a.tiers[0].heads[0].outlet.id
        );
        assert_eq!(world.get::<Visibility>(jet), Some(&Visibility::Inherited));
        assert!(world.get::<VisibilityRange>(jet).is_none());
        for (lod, tier) in a.tiers.iter().enumerate() {
            for &mesh in &tier.meshes {
                assert!(world.get::<VisibilityRange>(mesh) == Some(&bands(false)[lod]));
                if world
                    .get::<GltfMaterialName>(mesh)
                    .is_some_and(|n| n.0 == "Tread")
                {
                    assert_eq!(
                        world
                            .get::<MeshMaterial3d<StandardMaterial>>(mesh)
                            .unwrap()
                            .0,
                        a.tread
                    );
                }
            }
        }
        let materials = world.resource::<Assets<StandardMaterial>>();
        assert_eq!(
            materials.get(&a.tread).unwrap().uv_transform.translation.x,
            m.tread_u
        );
        assert_eq!(
            materials.get(&b.tread).unwrap().uv_transform.translation.x,
            0.
        );
        let dry = Signal {
            activity: Activity::Travelling,
            confirmed_m2: 0.,
            ..working()
        };
        m.step(dry, a.dimensions, None);
        a.apply(&mut world, &m, dry, &mut |_, _, _| {
            panic!("inactive sampling")
        })
        .unwrap();
        for (id, cold) in &a.coils {
            assert_eq!(
                &world
                    .get::<MeshMaterial3d<StandardMaterial>>(*id)
                    .unwrap()
                    .0,
                cold
            );
        }
        assert_eq!(world.get::<Visibility>(jet), Some(&Visibility::Hidden));
        assert!((m.angles[0].y - a.dimensions.depression).abs() < 0.001);
    }
}
