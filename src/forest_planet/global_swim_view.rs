//! Presentation of bodies in lakes: joints of the authored winter figure, the
//! yellow buoyancy ring, the own first-person view and a few surface rings.
//! Reads accepted poses only; never moves a player or decides what is water.
use crate::{
    global_swim_pose::{self as pose, ANCHOR, Pose},
    global_swim_settings::SwimProfile,
    preview_streaming_mesh::LocalFrame,
    terrain::ForestTerrain,
};
use bevy::{
    asset::RenderAssetUsages,
    gltf::GltfAssetLabel,
    light::{NotShadowCaster, NotShadowReceiver},
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use std::f32::consts::{PI, TAU};

pub const RING_ASSET: &str = "models/player/schwimmring.glb";
const RIPPLES: usize = 16;
const RIPPLE_LIFE_S: f32 = 1.7;
/// Beyond this a pose is a new place, not a movement.
const TELEPORT_M: f64 = 4.;

/// One accepted body of this frame, own or partner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub foot: DVec3,
    pub heading: DVec3,
    pub grounded: bool,
    pub crouched: bool,
}

/// Same answer on host and guest without an extra wire field: the figure has
/// no ground, the bed is deeper than the ring floats and the feet are down.
pub fn floats(terrain: &ForestTerrain, profile: &SwimProfile, body: &Body) -> bool {
    let Some(sample) = body.foot.try_normalize().and_then(|d| terrain.sample(d)) else {
        return false;
    };
    let Some(water) = sample.water_surface_radius_m else {
        return false;
    };
    !body.grounded
        && water - sample.ground_radius_m > profile.schwimmtiefe_m
        && body.foot.length() < water - profile.schwimmtiefe_m + 0.25
}

/// Continuous phases between accepted poses. Purely cosmetic state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    foot: Option<DVec3>,
    pub shown_foot: DVec3,
    speed: f32,
    time: f32,
    pub phase: f32,
    walk_phase: f32,
    walk: f32,
    crouch: f32,
    pub stroke: f32,
    /// 0 on land, 1 carried by the filled ring.
    pub wet: f32,
}
impl Motion {
    /// `smooth_s` hides the coarser cadence of a partner's network poses.
    pub fn advance(&mut self, profile: &SwimProfile, body: &Body, swims: bool, smooth_s: f32, dt: f32) {
        let dt = dt.clamp(0., 0.1);
        let before = self.foot.replace(body.foot);
        let moved = before.map_or(0., |b| b.distance(body.foot));
        if before.is_none() || moved > TELEPORT_M || self.shown_foot.distance(body.foot) > TELEPORT_M {
            *self = Self {
                foot: self.foot,
                shown_foot: body.foot,
                wet: f32::from(swims),
                ..default()
            };
            return;
        }
        if dt <= 0. {
            return;
        }
        let near = |tau: f32| if tau > 0. { 1. - (-dt / tau).exp() } else { 1. };
        self.shown_foot = self.shown_foot.lerp(body.foot, f64::from(near(smooth_s)));
        let up = body.foot.normalize();
        let step = before.map_or(DVec3::ZERO, |b| body.foot - b);
        let along = (step - up * step.dot(up)).length() as f32 / dt;
        self.speed += (along - self.speed) * near(0.18);
        self.time = (self.time + dt) % 3600.;
        let fill = dt / profile.aufblasen_s as f32;
        self.wet = (self.wet + if swims { fill } else { -fill }).clamp(0., 1.);
        let effort = (self.speed / (0.6 * profile.schwimmtempo_m_pro_s as f32)).clamp(0., 1.);
        let target = effort * f32::from(swims);
        self.stroke += (target - self.stroke) * near(0.28);
        let cycles = (1. - self.stroke) / profile.treibzyklus_s as f32
            + self.stroke * self.speed / profile.zuglaenge_m as f32;
        self.phase = (self.phase + TAU * cycles * dt) % (2. * TAU);
        let on_foot = f32::from(body.grounded) * (self.speed / 1.2).clamp(0., 1.);
        self.walk += (on_foot - self.walk) * near(0.12);
        self.walk_phase =
            (self.walk_phase + PI * self.speed * dt / profile.schrittlaenge_m as f32) % TAU;
        self.crouch += (f32::from(body.crouched) - self.crouch) * near(0.09);
    }
    fn wetness(&self) -> f32 {
        self.wet * self.wet * (3. - 2. * self.wet)
    }
    pub fn pose(&self, profile: &SwimProfile) -> Pose {
        self.pose_over(pose::walk(self.walk_phase, self.walk, self.crouch), profile)
    }
    fn pose_over(&self, land: Pose, profile: &SwimProfile) -> Pose {
        if self.wet <= 0. {
            return land;
        }
        pose::blend(
            land,
            pose::swim(self.phase, self.stroke, leans(profile)),
            self.wetness(),
        )
    }
    /// Gentle swell about the ring centre for body and ring alike.
    fn swell(&self, profile: &SwimProfile) -> Transform {
        let a = self.time * TAU / (profile.treibzyklus_s as f32 * 0.8);
        let w = self.wetness();
        let (at, rotation) = pose::about_anchor(
            Quat::from_rotation_z(0.035 * w * (a * 0.73).sin())
                * Quat::from_rotation_x(0.022 * w * (a * 0.57 + 1.).sin()),
        );
        Transform::from_translation(at + Vec3::Y * profile.wippen_m as f32 * w * a.sin())
            .with_rotation(rotation)
    }
}
fn leans(profile: &SwimProfile) -> [f32; 2] {
    [
        profile.neigung_treiben_grad.to_radians() as f32,
        profile.neigung_schwimmen_grad.to_radians() as f32,
    ]
}

/// Figure space into the active render frame.
pub fn body_transform(frame: LocalFrame, foot: DVec3, heading: DVec3) -> Option<Transform> {
    let up = foot.try_normalize()?;
    let ahead = (heading - up * up.dot(heading)).try_normalize()?;
    let at = frame.body_to_local(foot).as_vec3();
    at.is_finite().then(|| {
        Transform::from_translation(at).looking_to(
            frame.vector_to_local(ahead).as_vec3(),
            frame.vector_to_local(up).as_vec3(),
        )
    })
}
/// An empty ring lies flat around the hip and rises as it fills.
fn ring_transform(at: Vec3, lean: f32, wet: f32) -> Transform {
    Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_x(-lean))
        .with_scale(Vec3::new(1., 0.12 + 0.88 * wet, 1.))
}

#[derive(Component)]
struct Loaded;
fn loaded(
    ready: On<WorldInstanceReady>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
    ego: Query<(), With<EgoPart>>,
    mut commands: Commands,
) {
    let own_view = ego.contains(ready.entity);
    let mut drawable = false;
    for child in children.iter_descendants(ready.entity) {
        if meshes.contains(child) {
            drawable = true;
            if own_view {
                commands.entity(child).insert(NotShadowCaster);
            }
        }
    }
    if drawable {
        commands.entity(ready.entity).insert(Loaded);
    } else {
        error!("Schwimmring: Modell ohne sichtbares Netz");
    }
}
#[derive(Component)]
struct EgoPart;

fn spawn(world: &mut World, name: &'static str, path: &'static str, ego: bool) -> Entity {
    let scene = world
        .resource::<AssetServer>()
        .load(GltfAssetLabel::Scene(0).from_asset(path));
    let mut entity = world.spawn((
        Name::new(name),
        WorldAssetRoot(scene),
        Transform::default(),
        Visibility::Hidden,
    ));
    if ego {
        entity.insert(EgoPart);
    }
    entity.observe(loaded).id()
}
fn show(world: &mut World, entity: Entity, at: Option<Transform>) {
    let ready = world.get::<Loaded>(entity).is_some();
    if let Ok(mut e) = world.get_entity_mut(entity) {
        let visible = if at.is_some() && ready {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(at) = at {
            e.insert(at);
        }
        e.insert(visible);
    }
}

#[derive(Clone, Copy)]
struct Joints {
    root: Entity,
    head: Entity,
    shoulders: [Entity; 2],
    elbows: [Entity; 2],
    hands: [Entity; 2],
    hips: [Entity; 2],
    knees: [Entity; 2],
    /// Authored elbows and hands, for an owner that never moves them.
    rest: [Transform; 4],
}
impl Joints {
    fn find(world: &World, root: Entity) -> Option<Self> {
        let mut found = std::collections::HashMap::new();
        let mut open = vec![root];
        while let Some(e) = open.pop() {
            if let Some(name) = world.get::<Name>(e) {
                if name.as_str().starts_with("Joint_") {
                    found.entry(name.as_str().to_owned()).or_insert(e);
                }
            }
            if let Some(children) = world.get::<Children>(e) {
                open.extend(children.iter());
            }
        }
        let one = |name: &str| found.get(name).copied();
        let pair = |name: &str| Some([one(&format!("{name}_R"))?, one(&format!("{name}_L"))?]);
        let (elbows, hands) = (pair("Joint_Elbow")?, pair("Joint_Hand")?);
        let rest = |e: Entity| world.get::<Transform>(e).copied();
        Some(Self {
            root,
            rest: [
                rest(elbows[0])?,
                rest(elbows[1])?,
                rest(hands[0])?,
                rest(hands[1])?,
            ],
            head: one("Joint_Head")?,
            shoulders: pair("Joint_Shoulder")?,
            elbows,
            hands,
            hips: pair("Joint_Hip")?,
            knees: pair("Joint_Knee")?,
        })
    }
    /// The land pose another owner has just written to this body.
    fn read(&self, world: &World) -> Pose {
        let turn = |e: Entity| world.get::<Transform>(e).map_or(Quat::IDENTITY, |t| t.rotation);
        let arm = |i: usize| pose::Arm {
            shoulder: turn(self.shoulders[i]),
            elbow: self.rest[i].rotation,
            hand: self.rest[2 + i].rotation,
            hand_at: self.rest[2 + i].translation,
        };
        Pose {
            head: turn(self.head),
            arms: [arm(0), arm(1)],
            hips: self.hips.map(turn),
            knees: self.knees.map(turn),
            lean: 0.,
            ring_lean: 0.,
            drop_m: 0.,
        }
    }
    fn apply(&self, world: &mut World, pose: &Pose) {
        let mut turn = |e: Entity, rotation: Quat, at: Option<Vec3>| {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.rotation = rotation;
                if let Some(at) = at {
                    t.translation = at;
                }
            }
        };
        turn(self.head, pose.head, None);
        for i in 0..2 {
            turn(self.shoulders[i], pose.arms[i].shoulder, None);
            turn(self.elbows[i], pose.arms[i].elbow, None);
            turn(self.hands[i], pose.arms[i].hand, Some(pose.arms[i].hand_at));
            turn(self.hips[i], pose.hips[i], None);
            turn(self.knees[i], pose.knees[i], None);
        }
    }
}

/// Who places the figure and moves it on land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Here,
    /// Another presenter rewrites place and gait every frame before this one.
    Elsewhere,
}

/// A visible third-person body: animates an already placed figure root and
/// keeps its own ring next to it.
#[derive(Default)]
pub struct Figure {
    pub motion: Motion,
    joints: Option<Joints>,
    ring: Option<Entity>,
    was_wet: bool,
}
impl Figure {
    /// Dispose only our ring and cosmetic state. The figure's root and joints
    /// belong to its avatar presenter, which may be a different owner.
    pub fn clear(&mut self, world: &mut World) {
        if let Some(ring) = self.ring.take() {
            let _ = world.despawn(ring);
        }
        *self = Self::default();
    }

    /// `root` is the loaded figure, already placed for this frame by its
    /// owner. Without a visible root the ring disappears with the body.
    pub fn present(
        &mut self,
        world: &mut World,
        profile: &SwimProfile,
        frame: LocalFrame,
        heading: DVec3,
        root: Option<Entity>,
        owner: Owner,
    ) {
        let root = root.filter(|&e| {
            world
                .get::<Visibility>(e)
                .is_some_and(|v| *v != Visibility::Hidden)
        });
        let base = body_transform(frame, self.motion.shown_foot, heading);
        let (Some(root), Some(base)) = (root, base) else {
            if let Some(ring) = self.ring {
                show(world, ring, None);
            }
            return;
        };
        if self.joints.is_none_or(|j| j.root != root || world.get_entity(j.head).is_err()) {
            self.joints = Joints::find(world, root);
        }
        let Some(joints) = self.joints else { return };
        let wet = self.motion.wet > 0.;
        let pose = match owner {
            Owner::Here => self.motion.pose(profile),
            Owner::Elsewhere if wet || self.was_wet => {
                self.motion.pose_over(joints.read(world), profile)
            }
            Owner::Elsewhere => return,
        };
        self.was_wet = wet;
        joints.apply(world, &pose);
        let base = base * self.motion.swell(profile);
        let (at, rotation) = pose::about_anchor(Quat::from_rotation_x(-pose.lean));
        if let Some(mut t) = world.get_mut::<Transform>(root) {
            let own = base
                * Transform::from_translation(at - Vec3::Y * pose.drop_m).with_rotation(rotation);
            // Another owner's place is left and reached without a jump.
            let share = match owner {
                Owner::Here => 1.,
                Owner::Elsewhere => self.motion.wetness(),
            };
            t.translation = t.translation.lerp(own.translation, share);
            t.rotation = t.rotation.slerp(own.rotation, share);
        }
        if self.motion.wet > 0. && self.ring.is_none() {
            self.ring = Some(spawn(world, "Schwimmring", RING_ASSET, false));
        }
        if let Some(ring) = self.ring {
            let at = (self.motion.wet > 0.)
                .then(|| base * ring_transform(ANCHOR, pose.ring_lean, self.motion.wetness()));
            show(world, ring, at);
        }
    }
}

/// Own ring, jacket and paddling gloves for the first-person camera.
#[derive(Default)]
pub struct EgoView {
    parts: Option<[Entity; 4]>,
    guest: bool,
}
impl EgoView {
    /// These are exclusively first-person presentation roots.
    pub fn clear(&mut self, world: &mut World) {
        if let Some(parts) = self.parts.take() {
            for part in parts {
                let _ = world.despawn(part);
            }
        }
        *self = Self::default();
    }

    fn select_role(&mut self, world: &mut World, guest: bool) {
        if self.guest != guest {
            self.clear(world);
            self.guest = guest;
        }
    }

    fn ensure_parts(&mut self, world: &mut World) {
        if self.parts.is_none() {
            let (chest, right, left) = if self.guest {
                (
                    "models/player/schwimmbauch_gast.glb",
                    "models/player/hand_r_gast.glb",
                    "models/player/hand_l_gast.glb",
                )
            } else {
                (
                    "models/player/schwimmbauch.glb",
                    "models/player/hand_r.glb",
                    "models/player/hand_l.glb",
                )
            };
            self.parts = Some([
                spawn(world, "Eigener Schwimmring", RING_ASSET, true),
                spawn(world, "Eigene Jacke im Ring", chest, true),
                spawn(world, "Eigene rechte Schwimmhand", right, true),
                spawn(world, "Eigene linke Schwimmhand", left, true),
            ]);
        }
    }

    /// Borrow the two existing original grips on dry land. The swim pass
    /// remains their owner and hides both on the next ordinary dry frame.
    pub(crate) fn land_grips(
        &mut self,
        world: &mut World,
        poses: [Option<Transform>; 2],
    ) -> Option<[Entity; 2]> {
        self.ensure_parts(world);
        let [_, _, right, left] = self.parts?;
        let grips = [right, left];
        if !grips.iter().all(|&e| world.get::<Loaded>(e).is_some()) {
            return None;
        }
        for (root, pose) in grips.into_iter().zip(poses) {
            show(world, root, pose);
        }
        Some(grips)
    }

    pub fn present(
        &mut self,
        world: &mut World,
        profile: &SwimProfile,
        frame: LocalFrame,
        body: &Body,
        motion: &Motion,
        look_pitch: f32,
        guest: bool,
        visible: bool,
    ) {
        self.select_role(world, guest);
        let base = body_transform(frame, body.foot, body.heading)
            .filter(|_| visible && motion.wet > 0.);
        if base.is_some() {
            self.ensure_parts(world);
        }
        let Some(parts) = self.parts else { return };
        let Some(base) = base else {
            for part in parts {
                show(world, part, None);
            }
            return;
        };
        let wet = motion.wetness();
        // Rises into view with the filling ring.
        let base = base
            * motion.swell(profile)
            * Transform::from_xyz(0., -0.45 * (1. - wet), 0.);
        let ego = pose::ego(motion.phase, motion.stroke, look_pitch, leans(profile));
        let (at, rotation) = pose::about_anchor(Quat::from_rotation_x(-ego.lean));
        let chest = Transform::from_translation(at + ego.shift * Vec3::new(1., 0., 1.))
            .with_rotation(rotation);
        let hand = |i: usize| {
            Transform::from_translation(ego.hands[i].0).with_rotation(ego.hands[i].1)
        };
        let places = [
            ring_transform(ANCHOR + ego.shift, ego.ring_lean, wet),
            chest,
            hand(0),
            hand(1),
        ];
        for (part, place) in parts.into_iter().zip(places) {
            show(world, part, Some(base * place));
        }
    }
}

struct Ripple {
    entity: Entity,
    material: Handle<StandardMaterial>,
    at: DVec3,
    age: f32,
    strength: f32,
}
/// Bounded pool of soft circles on the water where hands dip and bodies enter.
#[derive(Default)]
pub struct Ripples {
    pool: Vec<Ripple>,
    next: usize,
}
fn ripple_mesh() -> Mesh {
    const N: u32 = 48;
    let (mut positions, mut colors, mut indices) = (vec![], vec![], vec![]);
    for i in 0..=N {
        let (s, c) = (TAU * i as f32 / N as f32).sin_cos();
        for (r, a) in [(0.72, 0.), (0.90, 1.), (1., 0.)] {
            positions.push([r * c, 0., -r * s]);
            colors.push([1., 1., 1., a]);
        }
        if i < N {
            let k = i * 3;
            for j in 0..2 {
                indices.extend([k + j, k + j + 1, k + j + 4, k + j, k + j + 4, k + j + 3]);
            }
        }
    }
    let count = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}
impl Ripples {
    /// Remove all old water effects (including hidden pooled entities). Their
    /// material and mesh handles are released with their owners.
    pub fn clear(&mut self, world: &mut World) {
        for ripple in self.pool.drain(..) {
            let _ = world.despawn(ripple.entity);
        }
        self.next = 0;
    }

    fn drop_at(&mut self, world: &mut World, at: DVec3, strength: f32) {
        if self.pool.is_empty() {
            let mesh = world.resource_mut::<Assets<Mesh>>().add(ripple_mesh());
            for _ in 0..RIPPLES {
                let material =
                    world
                        .resource_mut::<Assets<StandardMaterial>>()
                        .add(StandardMaterial {
                            base_color: Color::srgba(0.90, 0.97, 1., 0.),
                            alpha_mode: AlphaMode::Blend,
                            perceptual_roughness: 0.6,
                            // Always drawn after the lake it lies on.
                            depth_bias: 200.,
                            ..default()
                        });
                let entity = world
                    .spawn((
                        Name::new("Wasserring"),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::default(),
                        Visibility::Hidden,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ))
                    .id();
                self.pool.push(Ripple { entity, material, at, age: RIPPLE_LIFE_S, strength: 0. });
            }
        }
        let slot = self.next % self.pool.len();
        self.next = self.next.wrapping_add(1);
        let r = &mut self.pool[slot];
        (r.at, r.age, r.strength) = (at, 0., strength);
    }

    /// Emits from a figure's own motion between two frames.
    pub fn follow(
        &mut self,
        world: &mut World,
        profile: &SwimProfile,
        body: &Body,
        before: &Motion,
        now: &Motion,
    ) {
        let (Some(up), true) = (body.foot.try_normalize(), now.wet > 0.) else { return };
        let ahead = (body.heading - up * up.dot(body.heading)).normalize_or_zero();
        let right = ahead.cross(up);
        let surface = up * (body.foot.length() + profile.schwimmtiefe_m + 0.02);
        if before.wet <= 0. {
            for (k, strength) in [1.5, 1., 0.7].into_iter().enumerate() {
                self.drop_at(world, surface + ahead * 0.12 * k as f64, strength);
            }
            return;
        }
        let passed = |mark: f32| {
            let turn = |p: f32| ((p - mark) / TAU).floor();
            turn(now.phase) != turn(before.phase) && (now.phase - before.phase).abs() < 1.5
        };
        if now.stroke > 0.35 {
            // Each hand dips once per cycle, half a cycle apart.
            for (side, mark) in [(1., 0.75 * PI), (-1., 1.75 * PI)] {
                if passed(mark) {
                    let at = surface + right * 0.60 * side + ahead * 0.45;
                    self.drop_at(world, at, 0.45 + 0.35 * now.stroke);
                }
            }
        } else if passed(0.) {
            self.drop_at(world, surface, 0.55);
        }
    }

    pub fn present(&mut self, world: &mut World, frame: LocalFrame, dt: f32) {
        for r in &mut self.pool {
            let alive = r.age < RIPPLE_LIFE_S;
            r.age += dt;
            let t = (r.age / RIPPLE_LIFE_S).min(1.);
            if let Ok(mut e) = world.get_entity_mut(r.entity) {
                e.insert(if alive { Visibility::Inherited } else { Visibility::Hidden });
                if alive {
                    let up = frame.vector_to_local(r.at.normalize()).as_vec3();
                    e.insert(
                        Transform::from_translation(frame.body_to_local(r.at).as_vec3())
                            .with_rotation(Quat::from_rotation_arc(Vec3::Y, up))
                            .with_scale(Vec3::splat(
                                0.14 + (0.35 + 0.55 * r.strength) * (1. - (1. - t).powi(2)),
                            )),
                    );
                }
            }
            if alive {
                if let Some(mut m) = world
                    .resource_mut::<Assets<StandardMaterial>>()
                    .get_mut(&r.material)
                {
                    m.base_color = m
                        .base_color
                        .with_alpha(0.42 * r.strength.min(1.) * (1. - t).powi(2) * (t * 12.).min(1.));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> SwimProfile {
        SwimProfile::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap()
    }
    fn body(x: f64, grounded: bool) -> Body {
        Body {
            foot: DVec3::new(x, 2000., 0.),
            heading: DVec3::X,
            grounded,
            crouched: false,
        }
    }
    #[test]
    fn lifecycle_clear_despawns_owned_roots_and_preserves_foreign_figure() {
        let mut world = World::new();
        let foreign = world.spawn_empty().id();
        let joint = world.spawn(ChildOf(foreign)).id();
        let ring = world.spawn_empty().id();
        let ring_child = world.spawn(ChildOf(ring)).id();
        let mut figure = Figure {
            motion: Motion { wet: 1., ..default() },
            joints: Some(Joints {
                root: foreign, head: joint, shoulders: [joint; 2], elbows: [joint; 2],
                hands: [joint; 2], hips: [joint; 2], knees: [joint; 2],
                rest: [Transform::IDENTITY; 4],
            }),
            ring: Some(ring), was_wet: true,
        };
        let parts = std::array::from_fn(|_| world.spawn_empty().id());
        let mut ego = EgoView { parts: Some(parts), guest: false };
        let water = world.spawn_empty().id();
        let mut ripples = Ripples { pool: vec![Ripple {
            entity: water, material: Handle::default(), at: DVec3::Y, age: 0., strength: 1.,
        }], next: 7 };
        figure.clear(&mut world);
        ego.clear(&mut world);
        ripples.clear(&mut world);
        // Re-running on a menu frame must not despawn unrelated objects.
        figure.clear(&mut world);
        ego.clear(&mut world);
        ripples.clear(&mut world);
        for old in [ring, ring_child, water].into_iter().chain(parts) {
            assert!(world.get_entity(old).is_err());
        }
        assert!(world.get_entity(foreign).is_ok() && world.get_entity(joint).is_ok());
        assert!(figure.joints.is_none() && figure.ring.is_none() && !figure.was_wet);
        assert_eq!(figure.motion.wet, 0.);
        assert!(ego.parts.is_none() && ripples.pool.is_empty());
        assert_eq!(ripples.next, 0);
    }

    #[test]
    fn ego_role_change_releases_old_parts_but_same_role_preserves_them() {
        let mut world = World::new();
        let parts = std::array::from_fn(|_| world.spawn_empty().id());
        let mut ego = EgoView { parts: Some(parts), guest: false };
        ego.select_role(&mut world, false);
        assert_eq!(ego.parts, Some(parts));
        ego.select_role(&mut world, true);
        assert!(ego.guest && ego.parts.is_none());
        assert!(parts.into_iter().all(|e| world.get_entity(e).is_err()));
        let guest_parts = std::array::from_fn(|_| world.spawn_empty().id());
        ego.parts = Some(guest_parts);
        ego.select_role(&mut world, false);
        assert!(!ego.guest && ego.parts.is_none());
        assert!(guest_parts.into_iter().all(|e| world.get_entity(e).is_err()));
    }

    #[test]
    fn paddling_floating_and_leaving_the_water_blend_without_jumps() {
        let p = profile();
        let mut m = Motion::default();
        m.advance(&p, &body(0., true), false, 0., 0.016);
        assert_eq!((m.wet, m.stroke), (0., 0.));
        let (mut x, mut last) = (0., m);
        let mut run = |m: &mut Motion, seconds: f32, speed: f64, swims: bool| {
            for _ in 0..(seconds / 0.016) as usize {
                x += speed * 0.016;
                m.advance(&p, &body(x, !swims), swims, 0., 0.016);
                assert!((m.wet - last.wet).abs() < 0.05 && (m.stroke - last.stroke).abs() < 0.08);
                last = *m;
            }
        };
        run(&mut m, 2., p.schwimmtempo_m_pro_s, true);
        assert!(m.wet == 1. && m.stroke > 0.95, "{m:?}");
        run(&mut m, 2., 0., true);
        assert!(m.wet == 1. && m.stroke < 0.05, "{m:?}");
        run(&mut m, 1., 3., false);
        assert!(m.wet == 0. && m.walk > 0.9, "{m:?}");
    }
    #[test]
    fn network_cadence_paddles_like_a_local_body_and_a_rejoin_snaps() {
        let p = profile();
        let (mut local, mut wire) = (Motion::default(), Motion::default());
        let speed = p.schwimmtempo_m_pro_s;
        for i in 0..400 {
            let t = f64::from(i) * 0.016;
            local.advance(&p, &body(t * speed, false), true, 0., 0.016);
            let received = (t / 0.05).floor() * 0.05;
            wire.advance(&p, &body(received * speed, false), true, 0.08, 0.016);
        }
        assert!((local.stroke - wire.stroke).abs() < 0.1);
        assert!(local.shown_foot.distance(wire.shown_foot) < 0.35);
        wire.advance(&p, &body(500., true), false, 0.08, 0.016);
        assert_eq!((wire.shown_foot.x, wire.wet), (500., 0.));
    }
}
