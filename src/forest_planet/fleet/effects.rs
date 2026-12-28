//! World-space heaters. Share the hand tool geometry, shader and impact
//! language without installing the first-person tool controller in the globe.
use super::*;
use bevy::camera::primitives::Aabb;
use std::f32::consts::PI;

#[path = "../tool_vfx/flames.rs"]
mod flames;
#[path = "../tool_vfx/library.rs"]
mod library;
#[path = "../tool_vfx/volume.rs"]
mod volume;
use library::Paint;
use volume::{Jet, Ring, Sculpt};

// The shared volume tests also exercise the other hand-tool families.
#[cfg(test)]
#[path = "../tool_vfx/mist.rs"]
mod mist;
#[cfg(test)]
#[path = "../tool_vfx/molten.rs"]
mod molten;
#[cfg(test)]
const IDS: [usize; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];

#[derive(Component)]
struct Outlet {
    front: bool,
}
#[derive(Component)]
struct Lamp {
    front: bool,
}
#[derive(Resource, Clone, Copy)]
struct Detail {
    q: usize,
    reduced: bool,
}

pub(super) fn install(app: &mut App) {
    let reduced = std::env::var("FOREST_TOOL_REDUCED").as_deref() == Ok("1");
    let q = match std::env::var("FOREST_TOOL_VFX").as_deref() {
        Ok("off") | Ok("low") => 1,
        Ok("medium") => 2,
        _ => 3,
    };
    // Even the lowest setting keeps the outlet and confirmed impact visible.
    app.insert_resource(Detail {
        q: if reduced { 1 } else { q },
        reduced,
    })
    .add_plugins(MaterialPlugin::<Paint>::default())
    .add_systems(Startup, setup)
    .add_systems(Update, draw.after(super::effects));
}

fn setup(mut commands: Commands, meshes: Res<Assets<Mesh>>, mut materials: ResMut<Assets<Paint>>) {
    let material = materials.add(Paint {
        tone: Vec4::new(0.61, 1.32, 0.54, 0.10),
        liquid: 0,
    });
    for front in [true, false] {
        commands.spawn((
            Name::new(if front {
                "Frontheizung"
            } else {
                "Wärmeaufsatz"
            }),
            Outlet { front },
            Mesh3d(meshes.reserve_handle()),
            MeshMaterial3d(material.clone()),
            Aabb::default(),
            Visibility::Hidden,
            NotShadowCaster,
            SceneContactTag::Ignore,
        ));
        commands.spawn((
            Lamp { front },
            PointLight {
                intensity: 0.,
                color: Color::srgb(1., 0.46, 0.12),
                ..default()
            },
            Transform::IDENTITY,
        ));
    }
}

// Read the *current* transform chain after joints::animate. GlobalTransform
// would still refer to the previous frame, especially visible on fast turns.
const SOCKETS: [&str; 6] = [
    "Heat_Front_L",
    "Heat_Front",
    "Heat_Front_R",
    "Heat_Aux_L",
    "Heat_Aux",
    "Heat_Aux_R",
];

#[derive(Default)]
struct Mounts {
    root: Option<Entity>,
    nodes: [Option<Entity>; 6],
}

impl Mounts {
    fn resolve(
        &mut self,
        root: Entity,
        i: usize,
        children: &Query<&Children>,
        names: &Query<&Name>,
        transforms: &Query<(&Transform, Option<&ChildOf>), Without<Lamp>>,
    ) -> [Option<Transform>; 6] {
        if self.root != Some(root) {
            if children.get(root).is_err() {
                return [None; 6];
            }
            self.root = Some(root);
            self.nodes.fill(None);
            for e in children.iter_descendants(root) {
                let Ok(name) = names.get(e) else { continue };
                if let Some(slot) = SOCKETS.iter().position(|&s| s == name.as_str()) {
                    self.nodes[slot] = Some(e);
                }
            }
            for (slot, &name) in SOCKETS.iter().enumerate() {
                let expected = match slot {
                    0 | 2 => i == PLANE,
                    3 | 5 => i == HOVER,
                    _ => true,
                };
                if expected && self.nodes[slot].is_none() {
                    error!("E284 {} lacks GLB node {name}", NAMES[i]);
                }
            }
        }
        self.nodes.map(|node| {
            let mut e = node?;
            let mut pose = Transform::IDENTITY;
            loop {
                let (local, parent) = transforms.get(e).ok()?;
                pose = local.mul_transform(pose);
                if e == root {
                    return Some(pose);
                }
                e = parent?.parent();
            }
        })
    }
}

fn draw(
    f: Res<Fleet>,
    time: Res<Time>,
    pilot: Res<Pilot>,
    play: Res<GlobePlay>,
    world: Res<WorldView>,
    detail: Res<Detail>,
    rigs: Query<(Entity, &Rig)>,
    children: Query<&Children>,
    names: Query<&Name>,
    transforms: Query<(&Transform, Option<&ChildOf>), Without<Lamp>>,
    mut slots: Query<(&Outlet, &Mesh3d, &mut Visibility, &mut Aabb)>,
    mut lamps: Query<(&Lamp, &mut Transform, &mut PointLight)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mounts: Local<Mounts>,
    mut shape: Local<Sculpt>,
) {
    for (_, _, mut light) in &mut lamps {
        light.intensity = 0.;
    }
    let rig = f
        .index
        .filter(|&i| matches!(i, PLANE | 2 | HOVER) && f.driven && !f.menu && f.work.active)
        .and_then(|i| rigs.iter().find(|(_, rig)| rig.0 == i));
    let Some((root, rig)) = rig else {
        for (_, _, mut visibility, _) in &mut slots {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let i = rig.0;
    let p = &f.profiles.tiers[i];
    let sockets = mounts.resolve(root, i, &children, &names, &transforms);
    let ground = |dir| {
        pilot
            .frame
            .body_to_local(drive::surface(&world, &play.frost, dir))
            .as_vec3()
    };
    let t = time.elapsed_secs() * if detail.reduced { 0.42 } else { 1. };
    for (outlet, handle, mut visibility, mut bounds) in &mut slots {
        let front = outlet.front;
        if front && p.front_share <= 0. {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let hit = f
            .work
            .contacts
            .iter()
            .find(|h| h.front == front && h.area > 0.);
        let aim = if front {
            f.work.front_target(p, f.dir, f.heading)
        } else {
            f.work.target(p, f.dir, f.heading)
        };
        // A receipt can lag behind a turn by a whole host pulse. Never
        // steer or clip the current outlet against that previous position.
        let target = ground(aim);
        let dir = hit.map_or(aim, |h| h.dir);
        let point = if dir == aim { target } else { ground(dir) };
        let normal = world
            .terrain
            .sample(dir)
            .map(|s| pilot.frame.vector_to_local(s.normal).as_vec3())
            .unwrap_or(Vec3::Y)
            .normalize_or(Vec3::Y);
        let radius = if front { p.front_width_m } else { p.width_m } as f32 * 0.5;
        let radius = hit.map_or(radius, |h| h.radius as f32);
        let spread = hit.map_or(0., |h| (h.area as f32 / PI).sqrt().min(radius));
        let flow = Flow {
            i,
            t,
            radius,
            point,
            normal,
            spread,
            detail: *detail,
        };
        // Plane clipping belongs to confirmed contact only. On a slope, an
        // extended tangent plane at a distant hit may cross the outlet.
        let outlets = if front { &sockets[..3] } else { &sockets[3..] };
        let clip = spread > 0.
            && (front && i == PLANE || dir == aim)
            && outlets
                .iter()
                .flatten()
                .all(|socket| (socket.translation - point).dot(normal) > 0.);
        shape.reset(clip.then_some((point, normal)));
        let ready = if front {
            flow.front(&mut shape, &sockets, target)
        } else {
            flow.aimed_at(target).aux(&mut shape, &sockets)
        };
        if !ready {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if spread > 0. {
            // On the runway the lens is very close to the receipt. Keep
            // vapour and recoil beneath it without shrinking the footprint.
            let height = if !front && i == PLANE {
                sockets[4].map_or(spread, |socket| {
                    ((socket.translation - point).dot(normal) * 0.65).clamp(0., spread)
                })
            } else {
                spread
            };
            flow.impact(&mut shape, front, height);
            for (lamp, mut pose, mut light) in &mut lamps {
                if lamp.front == front {
                    if front {
                        light.color = if i == HOVER {
                            Color::srgb(0.23, 1., 0.72)
                        } else {
                            Color::srgb(1., 0.46, 0.12)
                        };
                    }
                    light.range = spread * 1.25 + 1.;
                    light.intensity = 620. * spread * spread;
                    pose.translation = point + normal * (height * 0.28);
                }
            }
        }
        if let Some(aabb) = shape.bounds() {
            let mut mesh = meshes
                .get_or_insert_with(handle.0.id(), Sculpt::mesh)
                .expect("live fleet effect owns its mesh handle");
            shape.upload(&mut mesh);
            *bounds = aabb;
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
}

#[derive(Clone, Copy)]
struct Flow {
    i: usize,
    t: f32,
    radius: f32,
    point: Vec3,
    normal: Vec3,
    spread: f32,
    detail: Detail,
}

// The inner part of the jet is coaxial with the articulated socket. Once
// both hover jets have cleared their parallel nozzles they converge gradually.
// Only the transverse component needs easing. An aligned shot stays straight.
#[derive(Clone, Copy)]
struct Path {
    start: Vec3,
    axis: Vec3,
    forward: f32,
    lateral: Vec3,
    aligned: bool,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Path {
    const THROAT: f32 = 0.18;

    fn at(self, u: f32) -> Vec3 {
        let v = (u - Self::THROAT) / (1. - Self::THROAT);
        self.start + self.axis * (self.forward * u) + self.lateral * smooth(v)
    }

    fn direction(self, u: f32) -> Vec3 {
        let v = ((u - Self::THROAT) / (1. - Self::THROAT)).clamp(0., 1.);
        let slope = 6. * v * (1. - v) / (1. - Self::THROAT);
        (self.axis * self.forward + self.lateral * slope).normalize_or(self.axis)
    }
}

impl Flow {
    // All steam, ejecta and lamps are still drawn by the original flow at
    // the receipt. Moving beyond it leaves a free jet until the next pulse.
    fn aimed_at(self, target: Vec3) -> Self {
        let on_snow = target.distance_squared(self.point) <= self.spread * self.spread;
        Self {
            point: target,
            spread: if on_snow { self.spread } else { 0. },
            ..self
        }
    }

    fn jet(
        self,
        m: &mut Sculpt,
        row: usize,
        start: Vec3,
        end: Vec3,
        radius: f32,
        phase: f32,
        contact: bool,
    ) {
        let Some(dir) = (end - start).try_normalize() else {
            return;
        };
        let side = dir
            .cross(Vec3::Y)
            .normalize_or(dir.any_orthonormal_vector());
        let hot = contact && self.spread > 0.;
        flames::emit(
            m,
            &Jet {
                row,
                start,
                end,
                dir,
                side,
                up: side.cross(dir),
                radius,
                age: self.t + phase,
                alpha: if self.detail.reduced { 0.74 } else { 0.94 },
                quality: self.detail.q as u8,
                reduced: self.detail.reduced,
                normal: hot.then_some(self.normal),
                hot,
                flash: if hot { 1. } else { 0. },
            },
        );
    }

    fn front(self, m: &mut Sculpt, nodes: &[Option<Transform>; 6], aim: Vec3) -> bool {
        if matches!(self.i, 2 | HOVER) {
            return nodes[1].is_some_and(|mount| self.fixed_jet(m, mount, aim));
        }
        let [Some(left), Some(mid), Some(right)] = nodes[..3] else {
            return false;
        };
        let side = (right.translation - left.translation).normalize_or(mid.rotation * Vec3::X);
        let half = left.translation.distance(right.translation) * 0.5;
        let width = half.min(self.radius);
        for j in -1..=1 {
            let k = j as f32;
            let edge = if j < 0 { left } else { right };
            let start = mid.translation.lerp(edge.translation, k.abs());
            // Front heat follows the moving bumper. Only the recorded contact
            // stays where it was on the last completed host pulse.
            let end = aim + side * (k * width * 0.93);
            let fire = if self.spread > 0. { 1. } else { 0.61 };
            self.jet(
                m,
                4,
                start,
                start.lerp(end, fire),
                width * 0.15,
                k * 0.57,
                false,
            );
        }
        true
    }

    // One fixed front socket. Shells share a centreline in the vehicle's
    // frame. Pressure waves and rolling highlights never steer the stream.
    fn fixed_jet(self, m: &mut Sculpt, mount: Transform, aim: Vec3) -> bool {
        let start = mount.translation;
        let axis = mount.rotation * Vec3::NEG_Z;
        let side = mount.rotation * Vec3::X;
        let delta = aim - start;
        let run = delta.dot(axis);
        if run <= 0.001 {
            return false;
        }
        let drop = delta - axis * run;
        let hover = self.i == HOVER;
        // E283 clear bore radii 82/120 mm. Leave the metal lip exposed.
        let mouth = if hover { 0.103 } else { 0.071 };
        let swell = (self.radius * 0.32).min(run * 0.11).max(mouth);
        let (heart, mantle, edge) = if hover {
            (
                Vec3::new(0.82, 1., 0.93),
                Vec3::new(0.16, 1., 0.68),
                Vec3::new(0.04, 0.64, 0.78),
            )
        } else {
            (
                Vec3::new(1.05, 0.98, 0.68),
                GOLD,
                Vec3::new(1., 0.22, 0.026),
            )
        };
        let phase = self.t * if hover { 8.3 } else { 10.1 };
        let hot = self.spread > 0.;
        let reach = if hot { 1. } else { 0.84 };
        let q = self.detail.q;
        for layer in 0..3 {
            let (width, color, alpha) = match layer {
                0 => (0.50, heart, 0.96),
                1 => (0.82, mantle, 0.65),
                _ => (1., edge, 0.36),
            };
            m.loft_surface(
                13 + 4 * q,
                8 + 2 * q,
                |v| {
                    let u = v * reach;
                    // Straight barrel exit followed by a smooth fall into the
                    // live front target. No reference to the roof head or cursor.
                    let bend = ((u - Path::THROAT) / (1. - Path::THROAT)).max(0.);
                    let center = start + axis * (u * run) + drop * (bend * bend);
                    let tangent =
                        (axis * run + drop * (2. * bend / (1. - Path::THROAT))).normalize_or(axis);
                    let up = side.cross(tangent).normalize_or(mount.rotation * Vec3::Y);
                    let right = tangent.cross(up);
                    let wave = 17. * u - phase + 0.72 * layer as f32;
                    let twist = if hover {
                        wave * 0.42
                    } else {
                        0.35 * wave.sin()
                    };
                    let (s, c) = twist.sin_cos();
                    let pulse = 1. + 0.15 * wave.cos() + 0.075 * (wave * 1.73).sin();
                    let expansion = smooth(v * 1.67) * (swell * pulse - mouth);
                    let taper = (1. - v.powi(4)).max(0.).sqrt();
                    let r = width * (mouth + expansion) * taper;
                    let fade = if hot { 1. - v.powi(8) } else { (1. - v).sqrt() };
                    Ring {
                        center,
                        u: (right * c + up * s) * r,
                        v: (up * c - right * s) * (r * (1. - 0.09 * bend)),
                        color: color.lerp(mantle, 0.27 * v).extend(alpha * fade).to_array(),
                    }
                },
                |ring, c, s| {
                    let mut color = ring.color;
                    // Raised, turning filaments on a single continuous mantle.
                    let ridge = (c * c - s * s).powi(4);
                    color[3] *= if layer == 0 { 1. } else { 0.68 + 0.32 * ridge };
                    color
                },
            );
        }
        true
    }

    fn aux(self, m: &mut Sculpt, nodes: &[Option<Transform>; 6]) -> bool {
        if self.i == HOVER {
            let (Some(left), Some(right)) = (nodes[3], nodes[5]) else {
                return false;
            };
            self.plume(m, left, -1.);
            self.plume(m, right, 1.);
        } else if let Some(mount) = nodes[4] {
            self.plume(m, mount, 0.);
        } else {
            return false;
        }
        true
    }

    fn path(self, mount: Transform) -> Path {
        let start = mount.translation;
        let axis = mount.rotation
            * if self.i == PLANE {
                Vec3::NEG_Y
            } else {
                Vec3::NEG_Z
            };
        let delta = self.point - start;
        let forward = delta.dot(axis);
        let lateral = delta - axis * forward;
        // A head still slewing through a large error may emit at the socket,
        // but must never bend a jet back through the vehicle to suggest a hit.
        let aligned = forward > 0. && lateral.length_squared() <= (forward * 0.36).powi(2);
        Path {
            start,
            axis,
            forward: if aligned {
                forward
            } else {
                delta.length().min(self.radius * 0.21)
            },
            lateral: if aligned { lateral } else { Vec3::ZERO },
            aligned,
        }
    }

    fn plume(self, m: &mut Sculpt, mount: Transform, sign: f32) {
        let path = self.path(mount);
        let length = path.forward;
        if length < 0.001 {
            return;
        }
        let (row, scale, wings, base, tip) = match self.i {
            PLANE => (
                3,
                0.25,
                2,
                Vec3::new(0.25, 0.64, 1.08),
                Vec3::new(1.0, 0.41, 0.77),
            ),
            HOVER => (
                5,
                0.086,
                2,
                Vec3::new(0.03, 0.52, 0.83),
                Vec3::new(0.12, 1.0, 0.62),
            ),
            _ => (
                8,
                0.17,
                3,
                Vec3::new(1.0, 0.56, 0.12),
                Vec3::new(0.98, 0.12, 0.03),
            ),
        };
        let r = (self.radius * scale).min(length * 0.16);
        let q = self.detail.q;
        let hot = self.spread > 0. && path.aligned;
        let reach = if hot { 1. } else { 0.86 };
        // Visual aperture inside the E283 bezels, in local X and the other
        // transverse axis. Keep the belly lens readable even on the runway.
        let aperture = match self.i {
            PLANE => Vec2::new(0.18, 0.081),
            HOVER => Vec2::splat(0.20),
            _ => Vec2::splat(0.24),
        }
        .min(Vec2::splat(length * 0.62));
        let speed = match self.i {
            PLANE => 6.2,
            HOVER => 7.3,
            _ => 9.1,
        };
        let phase = self.t * speed + sign * 2.4;
        let root = path.at(Path::THROAT);
        self.jet(m, row, path.start, root, r * 0.28, sign, false);
        let right = mount.rotation * Vec3::X;
        let frame = |u: f32| {
            let axis = path.direction(u);
            let a = right
                .reject_from_normalized(axis)
                .normalize_or(axis.any_orthonormal_vector());
            (a, axis.cross(a))
        };
        let ring = |u: f32, arm: usize| {
            let (a, b) = frame(u);
            let wave = u * 15. - phase;
            let pulse = 1. + 0.16 * wave.sin() + 0.09 * (wave * 1.61).cos();
            let along = u / reach;
            let life = (PI * along).sin().max(0.);
            let open = smooth((u - Path::THROAT) * 4.);
            let swell = r * life * (0.32 + along) * pulse;
            let twist = match self.i {
                PLANE => 0.78 * (u * 6. - phase * 0.35).sin(),
                HOVER => sign * (u * TAU * 1.47 - phase * 0.53),
                _ => u * 3.2 + 0.52 * wave.cos(),
            };
            let angle = twist * open + arm as f32 * TAU / wings as f32;
            let radial = a * angle.cos() + b * angle.sin();
            let cross = b * angle.cos() - a * angle.sin();
            let core = arm == wings;
            let drift = (a * wave.sin() + b * (wave * 0.7).cos()) * (swell * 0.13 * open);
            let flare = match self.i {
                PLANE => 1.58 * along,
                HOVER => 0.87,
                _ => 0.56 + 0.38 * (angle * 2. - phase * 0.31).sin().abs(),
            };
            let center = path.at(u)
                + drift
                + if core {
                    Vec3::ZERO
                } else {
                    radial * (swell * flare * open)
                };
            let size = (r * (0.14 + 0.10 * along) + swell) * (1. - along.powi(6));
            let (width, height) = if core {
                (0.58, 0.47)
            } else {
                match self.i {
                    PLANE => (0.88, 0.18),
                    HOVER => (0.45, 0.22),
                    _ => (0.56, 0.47),
                }
            };
            let mouth = aperture * if core { 0.57 } else { 1. };
            let section = mouth.lerp(Vec2::new(width, height) * size, smooth(along * 2.6));
            let color = if core {
                Vec3::new(1.05, 0.99, 0.77).lerp(GOLD, along)
            } else {
                base.lerp(tip, along).lerp(GOLD, 0.16 * pulse)
            };
            let opacity = if core { 0.93 } else { 0.56 };
            let fade = if hot {
                1. - along.powi(8)
            } else {
                (1. - along).sqrt()
            };
            Ring {
                center,
                u: radial * section.x,
                v: cross * section.y,
                color: color.extend(opacity * fade).to_array(),
            }
        };
        for arm in 0..=wings {
            m.loft(15 + 5 * q, 5 + 2 * q, |u| ring(u * reach, arm));
        }
        if q > 1 {
            for j in 0..q * 5 {
                let seed = j as f32 * 2.39996;
                let u = (seed + phase * 0.127).fract();
                let life = (PI * u).sin();
                let x = Path::THROAT + u * (reach - Path::THROAT);
                let (a, b) = frame(x);
                let drift = (a * seed.cos() + b * seed.sin()) * r * life * (0.73 + u);
                let at = path.at(x) + drift;
                let tail = at - path.direction(x) * (life * r * 0.61);
                m.line(
                    tail,
                    at,
                    life * r * 0.054,
                    tip.lerp(GOLD, u).extend(life * 0.92).to_array(),
                );
            }
        }
    }

    // Fresh area controls the boiling footprint and light. The manual aiming
    // ring remains independent and shows the maximum available working disc.
    fn impact(self, m: &mut Sculpt, front: bool, height: f32) {
        let r = self.spread;
        if r <= 0. {
            return;
        }
        let n = self.normal;
        let side = Vec3::X
            .reject_from_normalized(n)
            .normalize_or(n.any_orthonormal_vector());
        let cross = n.cross(side);
        let q = self.detail.q;
        let lift = 0.03 + r * 0.03;
        let base = self.point
            + n * if height < r {
                lift.min(height * 0.24)
            } else {
                lift
            };
        let tint = if front && self.i == HOVER {
            Vec3::new(0.18, 1., 0.70)
        } else if front {
            GOLD
        } else {
            match self.i {
                PLANE => ICE,
                HOVER => Vec3::new(0.39, 1., 0.87),
                _ => AMBER,
            }
        };
        // Same turning tongues and brief hot ejecta as the hand tools.
        let row = if front {
            4
        } else if self.i == PLANE {
            3
        } else {
            7
        };
        self.jet(
            m,
            row,
            base + n * height * 0.47,
            base,
            height * 0.16,
            0.,
            true,
        );
        let rolls = 3 + q;
        for j in 0..rolls {
            let seed = j as f32 * 2.39996;
            let u = (self.t * 0.91 + seed).fract();
            let life = (PI * u).sin().max(0.);
            let angle = j as f32 * TAU / rolls as f32 + 0.28 * self.t;
            // Uneven scallops peel off the snow and cool from gold to vapour.
            m.loft(7 + 2 * q, 5 + q, |v| {
                let a = angle + (v - 0.5) * TAU / rolls as f32;
                let ray = side * a.cos() + cross * a.sin();
                let fade = (PI * v).sin().max(0.);
                let wave = (a * 4. - self.t * 6.7).sin();
                let size = r * fade * (0.13 + 0.047 * wave);
                let rise = size * height / r;
                Ring {
                    center: base
                        + ray * r * (0.61 + 0.17 * u + 0.09 * wave)
                        + n * rise * (0.66 + 0.75 * v),
                    u: ray * size * 1.26,
                    v: n * rise * 0.66,
                    color: GOLD.lerp(tint, v).extend(fade * 0.67).to_array(),
                }
            });
            let ray = side * angle.cos() + cross * angle.sin();
            let steam = base + r * ray * (0.48 + 0.45 * u) + height * n * (0.12 + u * u * 0.93);
            let s = r * life * (0.15 + u * 0.18);
            m.oval(
                steam,
                ray * s,
                n * (1.21 * s * height / r),
                n.cross(ray) * s,
                Vec3::new(0.89, 0.94, 1.).extend(0.34 * life).to_array(),
            );
            if q >= 2 {
                let drop = |x: f32| {
                    base + r * ray * (0.21 + x * 0.76)
                        + height * n * (0.12 + (1. + 0.42 * seed.sin()) * x * (1. - x))
                };
                m.drop(
                    drop(u * 0.92),
                    drop(u * 0.92 + 0.07),
                    s * 0.11 * height / r,
                    tint.lerp(Vec3::ONE, 0.58).extend(life * 0.87).to_array(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn fixed_front_uses_only_the_central_socket_and_reaches_the_live_target() {
        for (i, start, run, opening) in [
            (2, Vec3::new(0., 1.045, -3.31), 3., 0.082),
            (HOVER, Vec3::new(0., 0.98, -3.91), 3.5, 0.120),
        ] {
            let mount = Transform::from_translation(start)
                .with_rotation(Quat::from_rotation_y(0.75) * Quat::from_rotation_x(-0.13));
            let axis = mount.rotation * Vec3::NEG_Z;
            let target = mount.transform_point(Vec3::new(0., -start.y, -run));
            let mut sockets = [None; 6];
            sockets[1] = Some(mount);
            let mut m = Sculpt::default();
            for hot in [false, true] {
                let flow = Flow {
                    i,
                    t: 0.34,
                    radius: 1.2,
                    point: Vec3::X * 5.,
                    normal: Vec3::Y,
                    spread: if hot { 0.5 } else { 0. },
                    detail: Detail {
                        q: 3,
                        reduced: false,
                    },
                };
                m.reset(None);
                assert!(flow.front(&mut m, &sockets, target));
                let mut mesh = Sculpt::mesh();
                m.upload(&mut mesh);
                let Some(VertexAttributeValues::Float32x3(vertices)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("no fixed jet")
                };
                let mut at_target = false;
                let mut at_mouth = false;
                for &v in vertices {
                    let p = Vec3::from_array(v);
                    let d = p - start;
                    let travel = d.dot(axis);
                    assert!(travel >= -0.0001 && travel <= run + 0.0001);
                    if travel.abs() < 0.0001 {
                        assert!(d.length() < opening);
                        at_mouth = true;
                    }
                    at_target |= p.distance(target) < 0.0001;
                }
                assert!(at_mouth);
                assert_eq!(at_target, hot);
                let mut missing = [None; 6];
                missing[0] = Some(mount);
                missing[2] = Some(mount);
                assert!(!flow.front(&mut m, &missing, target));
            }
        }
    }

    #[test]
    fn cessna_front_still_requires_three_sockets() {
        let flow = Flow {
            i: PLANE,
            t: 0.32,
            radius: 0.52,
            point: Vec3::ZERO,
            normal: Vec3::Y,
            spread: 0.34,
            detail: Detail {
                q: 1,
                reduced: false,
            },
        };
        let mut m = Sculpt::default();
        let mut sockets = [None; 6];
        let aim = Vec3::NEG_Z * 2.94;
        sockets[1] = Some(Transform::from_xyz(0., 0.88, -2.94));
        assert!(!flow.front(&mut m, &sockets, aim));
        sockets[0] = Some(Transform::from_xyz(-0.52, 0.88, -2.85));
        sockets[2] = Some(Transform::from_xyz(0.52, 0.88, -2.85));
        assert!(flow.front(&mut m, &sockets, aim));
        assert!(m.bounds().unwrap().half_extents.x > 0.5);
    }

    #[test]
    fn actual_socket_directions_and_receipt_only_impacts() {
        for (i, start, radius, range) in [
            (PLANE, Vec3::new(0., 16.36, -1.73), 3., 24.),
            (2, Vec3::new(0., 4.19, -2.04), 6., 16.),
            (HOVER, Vec3::new(0., 3.84, -2.36), 9., 22.),
        ] {
            let axis = if i == PLANE { Vec3::NEG_Y } else { Vec3::NEG_Z };
            let target = Vec3::new(0.65 * range, 0., -0.76 * range);
            let rotation = Quat::from_rotation_arc(axis, (target - start).normalize());
            let mount = Transform::from_translation(start).with_rotation(rotation);
            let mut sockets = [None; 6];
            sockets[4] = Some(mount);
            if i == HOVER {
                for (idx, dx) in [(3, -0.61), (5, 0.61)] {
                    sockets[idx] = Some(mount.mul_transform(Transform::from_xyz(dx, 0., 0.)));
                }
            }
            for q in 1..=3 {
                let mut count = 0;
                for hit in [false, true] {
                    let flow = Flow {
                        i,
                        t: 0.31,
                        radius,
                        point: target,
                        normal: Vec3::Y,
                        spread: if hit { radius * 0.27 } else { 0. },
                        detail: Detail { q, reduced: q == 1 },
                    };
                    for socket in sockets.iter().flatten() {
                        let path = flow.path(*socket);
                        assert!(path.aligned);
                        assert_eq!(path.at(0.), socket.translation);
                        let forward = socket.rotation * axis;
                        assert!(path.direction(Path::THROAT).dot(forward) > 0.99999);
                        assert!(
                            path.at(Path::THROAT).distance(
                                socket.translation + forward * (path.forward * Path::THROAT)
                            ) < 0.00001
                        );
                        assert!(path.at(1.).distance(target) < 0.00001);
                    }
                    let mut shape = Sculpt::default();
                    flow.aux(&mut shape, &sockets);
                    flow.impact(&mut shape, false, flow.spread);
                    let bounds = shape.bounds().unwrap();
                    assert!(bounds.half_extents.min_element() > 0.);
                    let mut mesh = Sculpt::mesh();
                    shape.upload(&mut mesh);
                    let Some(VertexAttributeValues::Float32x3(vertices)) =
                        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("no 3D stream")
                    };
                    assert!(vertices.len() > count && vertices.len() < 16384);
                    assert!(vertices.iter().flatten().all(|v| v.is_finite()));
                    if !hit {
                        assert!(vertices.iter().all(|v| v[1] > 0.), "dry impact for {i}");
                    }
                    count = vertices.len();
                }
            }
        }
    }

    #[test]
    fn slewing_tracks_live_aim_without_moving_an_old_receipt() {
        let receipt = Flow {
            i: 2,
            t: 0.3,
            radius: 6.,
            point: Vec3::new(0., 0., -16.),
            normal: Vec3::Y,
            spread: 1.5,
            detail: Detail {
                q: 2,
                reduced: false,
            },
        };
        let target = Vec3::new(8., 0., -12.);
        let mount = Transform::from_xyz(0., 4.3, -2.).looking_at(target, Vec3::Y);
        let source = receipt.aimed_at(target);
        let path = source.path(mount);
        for u in [0., 0.18, 0.5, 0.8, 1.] {
            assert!(path.at(u).distance(mount.translation.lerp(target, u)) < 0.00001);
        }
        assert_eq!(source.spread, 0.);
        assert_eq!(receipt.point, Vec3::new(0., 0., -16.));
        assert_eq!(receipt.spread, 1.5);
        let mut m = Sculpt::default();
        source.impact(&mut m, false, source.spread);
        assert!(m.bounds().is_none());
        let opposite = Transform::from_translation(mount.translation)
            .looking_at(mount.translation * 2. - target, Vec3::Y);
        let dry = source.path(opposite);
        assert!(!dry.aligned);
        assert!(dry.direction(1.).dot(opposite.rotation * Vec3::NEG_Z) > 0.99999);
        assert!(dry.at(1.).distance(opposite.translation) < receipt.radius);
    }

    #[test]
    fn runway_jet_starts_inside_the_lens_and_stays_below_it() {
        for height in [0.05, 0.292] {
            let mount = Transform::from_xyz(0., height, -1.605);
            let flow = Flow {
                i: PLANE,
                t: 0.23,
                radius: 3.,
                point: Vec3::new(0., 0., -1.605),
                normal: Vec3::Y,
                spread: 1.5,
                detail: Detail {
                    q: 3,
                    reduced: false,
                },
            };
            let mut m = Sculpt::default();
            m.reset(Some((flow.point, flow.normal)));
            flow.plume(&mut m, mount, 0.);
            let mut mesh = Sculpt::mesh();
            m.upload(&mut mesh);
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("no belly plume")
            };
            assert!(
                vertices
                    .iter()
                    .any(|v| (v[1] - height).abs() < 0.0001 && v[0].abs() > height * 0.35)
            );
            assert!(
                vertices
                    .iter()
                    .all(|v| v[1] <= height + 0.0001 && v[1] >= 0.)
            );
            m.reset(Some((flow.point, flow.normal)));
            flow.impact(&mut m, false, height * 0.65);
            let bounds = m.bounds().unwrap();
            assert!(bounds.center.y + bounds.half_extents.y < height);
        }
    }

    #[test]
    fn hover_never_uses_the_cabin_centre_as_nozzle() {
        let flow = Flow {
            i: HOVER,
            t: 0.,
            radius: 9.,
            point: Vec3::NEG_Z * 22.,
            normal: Vec3::Y,
            spread: 0.,
            detail: Detail {
                q: 1,
                reduced: false,
            },
        };
        let mut sockets = [None; 6];
        sockets[4] = Some(Transform::IDENTITY);
        let mut shape = Sculpt::default();
        flow.aux(&mut shape, &sockets);
        assert!(shape.bounds().is_none());
    }
}
