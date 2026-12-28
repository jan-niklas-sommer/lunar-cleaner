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
                if (slot < 3 || slot == 4 || i == HOVER) && self.nodes[slot].is_none() {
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
            step_dir(f.dir, f.heading, -p.front_z_m)
        } else {
            f.work.target(p, f.dir, f.heading)
        };
        let dir = hit.map_or(aim, |h| h.dir);
        let point = ground(dir);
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
            && outlets
                .iter()
                .flatten()
                .all(|socket| (socket.translation - point).dot(normal) > 0.);
        shape.reset(clip.then_some((point, normal)));
        let ready = if front {
            flow.front(&mut shape, &sockets, ground(aim))
        } else {
            flow.aux(&mut shape, &sockets)
        };
        if !ready {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if spread > 0. {
            flow.impact(&mut shape, front);
            for (lamp, mut pose, mut light) in &mut lamps {
                if lamp.front == front {
                    light.range = spread * 1.25 + 1.;
                    light.intensity = 620. * spread * spread;
                    pose.translation = point + normal * (spread * 0.28);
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

// A cubic centreline leaves the physical nozzle along its own axis before
// turning towards the real work point. The whole envelope travels with it.
#[derive(Clone, Copy)]
struct Path {
    start: Vec3,
    exit: Vec3,
    bend: Vec3,
    end: Vec3,
}

impl Path {
    fn at(self, u: f32) -> Vec3 {
        let v = 1. - u;
        self.start * v.powi(3)
            + self.exit * (3. * v * v * u)
            + self.bend * (3. * v * u * u)
            + self.end * u.powi(3)
    }

    fn direction(self, u: f32) -> Vec3 {
        (self.at((u + 0.002).min(1.)) - self.at((u - 0.002).max(0.))).normalize_or(Vec3::NEG_Y)
    }
}

impl Flow {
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
        let [Some(left), Some(mid), Some(right)] = nodes[..3] else {
            return false;
        };
        let side = (right.translation - left.translation).normalize_or(mid.rotation * Vec3::X);
        let half = left.translation.distance(right.translation) * 0.5;
        let width = half.min(self.radius);
        let n = if self.i == PLANE { 1 } else { 2 };
        for j in -n..=n {
            let k = j as f32 / n as f32;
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

    fn path(self, mount: Transform, sign: f32) -> Path {
        let start = mount.translation;
        let forward = mount.rotation * Vec3::NEG_Z;
        let up = mount.rotation * Vec3::Y;
        let out = mount.rotation * Vec3::X * sign;
        let end = self.point + out * (self.spread * 0.37);
        let delta = end - start;
        let length = delta.length();
        let (exit, bend) = match self.i {
            PLANE => {
                // Initial drop under the belly, then open the fan below the
                // nose wheel. At ground level the target is under the socket.
                let fall = (-delta.dot(up)).max(0.);
                (
                    start - up * (fall * 0.64),
                    end - delta.reject_from_normalized(up) * 0.37 + up * fall * 0.24,
                )
            }
            HOVER => {
                // Keep both streams outside of the cabin until ahead of
                // the skirt, even when aiming back across the centreline.
                let run = self.radius.max(length * 0.42);
                (
                    start + (forward + out * 0.32) * run,
                    end + out * (run * 0.44) + up * (run * 0.16) + forward * (run * 0.27),
                )
            }
            _ => {
                let run = self.radius.max(length * 0.38);
                (
                    start + forward * run,
                    end + up * (run * 0.81) + forward * (run * 0.23),
                )
            }
        };
        Path {
            start,
            exit,
            bend,
            end,
        }
    }

    fn plume(self, m: &mut Sculpt, mount: Transform, sign: f32) {
        let path = self.path(mount, sign);
        let length = path.start.distance(path.end);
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
        let hot = self.spread > 0.;
        let reach = if hot { 1. } else { 0.72 };
        let speed = match self.i {
            PLANE => 6.2,
            HOVER => 7.3,
            _ => 9.1,
        };
        let phase = self.t * speed + sign * 2.4;
        let root = path.at(0.18);
        self.jet(m, row, path.start, root, r * 0.32, sign, false);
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
            let swell = r * life * (0.32 + along) * pulse;
            let twist = match self.i {
                PLANE => 0.78 * (u * 6. - phase * 0.35).sin(),
                HOVER => sign * (u * TAU * 1.47 - phase * 0.53),
                _ => u * 3.2 + 0.52 * wave.cos(),
            };
            let angle = twist + arm as f32 * TAU / wings as f32;
            let radial = a * angle.cos() + b * angle.sin();
            let cross = b * angle.cos() - a * angle.sin();
            let core = arm == wings;
            let drift = (a * wave.sin() + b * (wave * 0.7).cos()) * (swell * 0.19);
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
                    radial * (swell * flare)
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
                u: radial * (size * width),
                v: cross * (size * height),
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
                let x = u * reach;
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
    fn impact(self, m: &mut Sculpt, front: bool) {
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
        let base = self.point + n * (0.03 + r * 0.03);
        let tint = if front {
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
        self.jet(m, row, base + n * r * 0.47, base, r * 0.16, 0., true);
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
                Ring {
                    center: base
                        + ray * r * (0.61 + 0.17 * u + 0.09 * wave)
                        + n * size * (0.66 + 0.75 * v),
                    u: ray * size * 1.26,
                    v: n * size * 0.66,
                    color: GOLD.lerp(tint, v).extend(fade * 0.67).to_array(),
                }
            });
            let ray = side * angle.cos() + cross * angle.sin();
            let steam = base + r * (ray * (0.48 + 0.45 * u) + n * (0.12 + u * u * 0.93));
            let s = r * life * (0.15 + u * 0.18);
            m.oval(
                steam,
                ray * s,
                n * (1.21 * s),
                n.cross(ray) * s,
                Vec3::new(0.89, 0.94, 1.).extend(0.34 * life).to_array(),
            );
            if q >= 2 {
                let drop = |x: f32| {
                    base + r
                        * (ray * (0.21 + x * 0.76)
                            + n * (0.12 + (1. + 0.42 * seed.sin()) * x * (1. - x)))
                };
                m.drop(
                    drop(u * 0.92),
                    drop(u * 0.92 + 0.07),
                    s * 0.11,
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
    fn actual_socket_directions_and_receipt_only_impacts() {
        for (i, start, radius, range) in [
            (PLANE, Vec3::new(0., 16.44, -1.68), 3., 24.),
            (2, Vec3::new(0., 4.08, -1.05), 6., 16.),
            (HOVER, Vec3::new(1.57, 2.25, -0.36), 9., 22.),
        ] {
            let mount = Transform::from_translation(start);
            let mut sockets = [None; 6];
            sockets[4] = Some(mount);
            if i == HOVER {
                sockets[3] = Some(Transform::from_xyz(-start.x, start.y, start.z));
                sockets[5] = Some(mount);
            }
            for q in 1..=3 {
                let mut count = 0;
                for hit in [false, true] {
                    let flow = Flow {
                        i,
                        t: 0.31,
                        radius,
                        point: Vec3::NEG_Z * range,
                        normal: Vec3::Y,
                        spread: if hit { radius * 0.27 } else { 0. },
                        detail: Detail { q, reduced: q == 1 },
                    };
                    let path = flow.path(mount, if i == HOVER { 1. } else { 0. });
                    assert_eq!(path.at(0.), start);
                    let axis = if i == PLANE { Vec3::NEG_Y } else { Vec3::NEG_Z };
                    assert!(path.direction(0.).dot(axis) > 0.93);
                    let mut shape = Sculpt::default();
                    flow.aux(&mut shape, &sockets);
                    flow.impact(&mut shape, false);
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
