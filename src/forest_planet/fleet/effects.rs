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
/// Final light for this frame, derived from the exact same receipt and actual
/// outlet as before. No speculative lamp on remote/empty/blocked paths.
#[derive(Clone, Copy)]
struct LampFrame {
    color: Option<Color>,
    range: f32,
    intensity: f32,
    translation: Vec3,
}
/// Write only real changes. A dormant zero-energy lamp is also hidden from
/// Bevy's visible-light/cluster lists, not merely drawn with intensity zero.
fn apply_lamp(mut pose: Mut<Transform>, mut light: Mut<PointLight>, mut visibility: Mut<Visibility>, frame: Option<LampFrame>) {
    if let Some(frame)=frame {
        if let Some(color)=frame.color {
            if light.color!=color {light.color=color;}
        }
        if light.range!=frame.range {light.range=frame.range;}
        if light.intensity!=frame.intensity {light.intensity=frame.intensity;}
        if pose.translation!=frame.translation {pose.translation=frame.translation;}
        visibility.set_if_neq(Visibility::Inherited);
    } else {
        if light.intensity!=0. {light.intensity=0.;}
        visibility.set_if_neq(Visibility::Hidden);
    }
}
fn apply_lamps(lamps:&mut Query<(&Lamp,&mut Transform,&mut PointLight,&mut Visibility)>, frames:[Option<LampFrame>;2]) {
    for (lamp,pose,light,visibility) in lamps {
        apply_lamp(pose,light,visibility,frames[usize::from(lamp.front)]);
    }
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
            Visibility::Hidden,
        ));
    }
}

// Read the *current* transform chain after joints::animate. GlobalTransform
// would still refer to the previous frame, especially visible on fast turns.
const SOCKETS: [&str; 4] = ["Heat_Front", "Heat_Aux", "Heat_Aux_L", "Heat_Aux_R"];
type Outlets = [Option<Transform>; SOCKETS.len()];

#[derive(Default)]
struct Mounts {
    root: Option<Entity>,
    nodes: [Option<Entity>; SOCKETS.len()],
}

impl Mounts {
    fn resolve(
        &mut self,
        root: Entity,
        i: usize,
        children: &Query<&Children>,
        names: &Query<&Name>,
        transforms: &Query<(&Transform, Option<&ChildOf>), Without<Lamp>>,
    ) -> Outlets {
        if self.root != Some(root) {
            if children.get(root).is_err() {
                return [None; SOCKETS.len()];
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
                let expected = slot < 2 || i == HOVER;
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
    f: Option<Res<Fleet>>,
    remote: Option<Res<RemoteFleetArtRead>>,
    time: Res<Time>,
    pilot: Res<Pilot>,
    play: PlayRead,
    world: Res<WorldView>,
    detail: Res<Detail>,
    rigs: Query<(Entity, &Rig)>,
    children: Query<&Children>,
    names: Query<&Name>,
    transforms: Query<(&Transform, Option<&ChildOf>), Without<Lamp>>,
    mut slots: Query<(&Outlet, &Mesh3d, &mut Visibility, &mut Aabb), Without<Lamp>>,
    mut lamps: Query<(&Lamp, &mut Transform, &mut PointLight, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mounts: Local<Mounts>,
    mut shape: Local<Sculpt>,
) {
    let mut lamp_frames=[None;2];
    // Existing two reusable world-space outlets/material/meshes. Guest has
    // no actual local Fleet index and its own read-only authored rig. Never
    // start a simulated Work, Garage, physics or a second particle system.
    if f.as_deref().is_none_or(|f|f.index.is_none()){
        if let Some((profiles,row))=remote.as_deref().and_then(RemoteFleetArtRead::read){
            let i=row.rig.tier.index();let p=&profiles.tiers[i];
            let active=row.driven&&row.rig.work.active&&has_devices(i);
            // No witnessed endpoint means neither lane will render. Avoid
            // traversing the actual animated socket hierarchy for a dry remote
            // presentation with no auxiliary aim or confirmed front hit.
            let front_target=row.front.filter(|_|p.front_share>0.).filter(|_|active);
            let aux_target=row.aim.or(row.auxiliary).filter(|_|active);
            let sockets=if front_target.is_some()||aux_target.is_some(){mounts.resolve(row.root,i,&children,&names,&transforms)}else{[None;SOCKETS.len()]};
            let t=time.elapsed_secs()*if detail.reduced{0.42}else{1.};
            for(outlet,handle,mut visibility,mut bounds)in &mut slots{
                let front=outlet.front;
                // The wire carries an actual auxiliary aim and at most one
                // confirmed contact per lane. It has no live front miss
                // endpoint, paid area or impact radius. Draw only these
                // witnessed paths; never infer where a missed front jet hit.
                let target=if front{front_target}else{aux_target};
                let Some(point)=target else{visibility.set_if_neq(Visibility::Hidden);continue;};
                let radius=(if front{p.front_fan_m}else{p.width_m})as f32*0.5;
                // Same actual nozzle/device width and 3D sculpt as local
                // art; no false contact spread, ring, steam, lamp or normal.
                let flow=Flow{i,t,radius,point,normal:Vec3::Y,spread:0.,detail:*detail};
                shape.reset(None);
                let ready=if front{flow.front_at(&mut shape,&sockets,point,true)}else{flow.aux(&mut shape,&sockets)};
                if ready{upload_shape(&mut shape,handle,&mut meshes,bounds,visibility);}
                else{visibility.set_if_neq(Visibility::Hidden);}
            }
            apply_lamps(&mut lamps,lamp_frames);
            return;
        }
    }
    let (Some(f),Some(play)) = (f,play.view()) else {
        for (_, _, mut v, _) in &mut slots { v.set_if_neq(Visibility::Hidden); }
        apply_lamps(&mut lamps,lamp_frames);
        return;
    };
    let rig = f
        .index
        .filter(|&i| has_devices(i) && f.driven && !f.menu && f.work.active)
        .and_then(|i| rigs.iter().find(|(_, rig)| rig.0 == i));
    let Some((root, rig)) = rig else {
        for (_, _, mut visibility, _) in &mut slots {
            visibility.set_if_neq(Visibility::Hidden);
        }
        apply_lamps(&mut lamps,lamp_frames);
        return;
    };
    let i = rig.0;
    let p = &f.profiles.tiers[i];
    // Same channel gates as before, but evaluate before traversing the socket
    // transforms. An auto cycle with neither lane currently admitted produces
    // no mesh, no surface samples and no visible lamp.
    let front_disabled=p.front_share<=0. || (f.work.mode==Mode::Auto && !f.work.tracker.ground_ready);
    // Keep a fresh contact visible through its receipt interval even when
    // that very pulse completed the selected patch.
    let aux_disabled=f.work.mode==Mode::Auto
        && !f.work.contacts.iter().any(|h| !h.front && h.area>0.)
        && !f.work.tracker.can_emit(f.work.shot(f.dir,f.heading),&f.profiles);
    if front_disabled && aux_disabled {
        for (_,_,mut visibility,_) in &mut slots {visibility.set_if_neq(Visibility::Hidden);}
        apply_lamps(&mut lamps,lamp_frames);
        return;
    }
    let sockets = mounts.resolve(root, i, &children, &names, &transforms);
    let ground = |dir| {
        pilot
            .frame
            .body_to_local(drive::surface(&world, play.frost, dir))
            .as_vec3()
    };
    let t = time.elapsed_secs() * if detail.reduced { 0.42 } else { 1. };
    for (outlet, handle, mut visibility, mut bounds) in &mut slots {
        let front = outlet.front;
        if if front {front_disabled} else {aux_disabled} {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let hit = f
            .work
            .contacts
            .iter()
            .find(|h| h.front == front && h.area > 0.);
        // Separate the live 3D ray from the last host pulse. An elevated
        // target is an absolute body position, never a radial ground sample.
        let local = |point| pilot.frame.body_to_local(point).as_vec3();
        let target = if front {
            f.work
                .front_body
                .map(local)
                .unwrap_or_else(|| ground(f.work.front_target(p, f.dir, f.heading)))
        } else {
            f.work
                .aim_body
                .map(local)
                .unwrap_or_else(|| ground(f.work.target(p, f.dir, f.heading)))
        };
        let point = hit.map_or(target, |h| {
            h.body.map(local).unwrap_or_else(|| ground(h.dir))
        });
        let normal = hit
            .and_then(|h| {
                h.normal
                    .or_else(|| world.terrain.sample(h.dir).map(|s| s.normal))
            })
            .map(|n| {
                pilot
                    .frame
                    .vector_to_local(n)
                    .as_vec3()
                    .normalize_or(Vec3::Y)
            })
            .unwrap_or(Vec3::Y);
        // The chassis width remains a collision dimension. The fan and
        // the work ledger use the same effective full swath.
        let radius = (if front { p.front_fan_m } else { p.width_m }) as f32 * 0.5;
        let spread = hit.map_or(0., |h| {
            (h.area as f32 / PI).sqrt().min(h.radius as f32).min(radius)
        });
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
        let outlets = if front { &sockets[..1] } else { &sockets[1..] };
        let clip = spread > 0.
            && point.distance_squared(target) <= 0.001_f32.powi(2)
            && outlets
                .iter()
                .flatten()
                .all(|socket| (socket.translation - point).dot(normal) > 0.);
        shape.reset(clip.then_some((point, normal)));
        let ready = if front {
            flow.front(&mut shape, &sockets, target)
        } else {
            let mut active = flow.aimed_at(target);
            if f.work.aim_body.is_some() && f.work.aim_normal.is_none() {
                active.spread = 0.;
            }
            active.aux(&mut shape, &sockets)
        };
        if !ready {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if spread > 0. {
            flow.impact(&mut shape, front);
            lamp_frames[usize::from(front)]=Some(LampFrame {
                // Preserve auxiliary light's original color; front matches
                // the same selected authored device as before.
                color: front.then(|| if i==HOVER {Color::srgb(0.23,1.,0.72)} else {Color::srgb(1.,0.46,0.12)}),
                range: spread * 1.25 + 1.,
                intensity: 620. * spread * spread,
                translation: point + normal * (spread * 0.28),
            });
        }
        upload_shape(&mut shape,handle,&mut meshes,bounds,visibility);
    }
    apply_lamps(&mut lamps,lamp_frames);
}
fn upload_shape(shape:&mut Sculpt,handle:&Mesh3d,meshes:&mut Assets<Mesh>,mut bounds:Mut<Aabb>,mut visibility:Mut<Visibility>){
    if let Some(aabb)=shape.bounds(){
        let mut mesh=meshes.get_or_insert_with(handle.0.id(),Sculpt::mesh).expect("live fleet effect owns its mesh handle");
        shape.upload(&mut mesh);bounds.set_if_neq(aabb);
        visibility.set_if_neq(Visibility::Inherited);
    }else{visibility.set_if_neq(Visibility::Hidden);}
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

    fn front(self,m:&mut Sculpt,nodes:&Outlets,aim:Vec3)->bool{
        self.front_at(m,nodes,aim,false)
    }
    fn front_at(self,m:&mut Sculpt,nodes:&Outlets,aim:Vec3,confirmed_endpoint:bool)->bool{
        has_devices(self.i)&&nodes[0].is_some_and(|mount|self.fixed_jet(m,mount,aim,confirmed_endpoint))
    }

    // One fixed front socket. Shells share a centreline in the vehicle's
    // frame. Pressure waves and rolling highlights never steer the stream.
    fn fixed_jet(self, m: &mut Sculpt, mount: Transform, aim: Vec3, confirmed_endpoint:bool) -> bool {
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
        let thickness = (self.radius * 0.18).min(run * 0.09).max(mouth);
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
        let reach = if hot||confirmed_endpoint { 1. } else { 0.84 };
        let q = self.detail.q;
        for layer in 0..3 {
            let (width, color, alpha) = match layer {
                0 => (0.50, heart, 0.96),
                1 => (0.82, mantle, 0.65),
                _ => (1., edge, 0.36),
            };
            m.loft_surface(
                13 + 4 * q,
                16 + 8 * q,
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
                    let pulse = 1. + 0.15 * wave.cos() + 0.075 * (wave * 1.73).sin();
                    // Open from one bore into a broad oblate flow. The rim
                    // grows out to the full swept width at the snow instead
                    // of collapsing back into a point. Only thickness pulses.
                    let open = smooth((u - 0.06) / 0.94);
                    let half = width * (mouth + (self.radius - mouth) * open);
                    let height = width
                        * (mouth + smooth(v * 1.67) * (thickness * pulse - mouth))
                        * (1. - v.powi(4)).max(0.).sqrt();
                    let fade = if hot {
                        1. - 0.65 * v.powi(8)
                    } else {
                        (1. - v).sqrt()
                    };
                    Ring {
                        center,
                        u: right * half,
                        v: up * height,
                        color: color.lerp(mantle, 0.27 * v).extend(alpha * fade).to_array(),
                    }
                },
                |ring, c, _| {
                    let mut color = ring.color;
                    // Travelling flutes split the wide mantle into bright
                    // fingers without making the socket itself oscillate.
                    let u = (ring.center - start).dot(axis) / run;
                    let ripple = (9. * u - phase + 1.4 * c).sin();
                    let ridge = (c * 10. + 0.53 * ripple).cos().powi(4);
                    color[3] *= 1. - smooth(u * 2.) * (0.50 - 0.50 * ridge);
                    color
                },
            );
        }
        true
    }

    fn aux(self, m: &mut Sculpt, nodes: &Outlets) -> bool {
        if !has_devices(self.i) {
            return false;
        }
        if self.i == HOVER {
            let (Some(left), Some(right)) = (nodes[2], nodes[3]) else {
                return false;
            };
            self.plume(m, left, -1.);
            self.plume(m, right, 1.);
        } else if let Some(mount) = nodes[1] {
            self.plume(m, mount, 0.);
        } else {
            return false;
        }
        true
    }

    fn path(self, mount: Transform) -> Path {
        let start = mount.translation;
        let axis = mount.rotation * Vec3::NEG_Z;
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
        // A blocker terminates the current ray even without snow. A dry
        // stream fades at that endpoint and never adds contact geometry.
        let reach = 1.;
        // Visual aperture inside the E283 bezels.
        let aperture = match self.i {
            HOVER => Vec2::splat(0.20),
            _ => Vec2::splat(0.24),
        }
        .min(Vec2::splat(length * 0.62));
        let speed = match self.i {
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
                HOVER => sign * (u * TAU * 1.47 - phase * 0.53),
                _ => u * 3.2 + 0.52 * wave.cos(),
            };
            let angle = twist * open + arm as f32 * TAU / wings as f32;
            let radial = a * angle.cos() + b * angle.sin();
            let cross = b * angle.cos() - a * angle.sin();
            let core = arm == wings;
            let drift = (a * wave.sin() + b * (wave * 0.7).cos()) * (swell * 0.13 * open);
            let flare = match self.i {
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
    fn impact(self, m: &mut Sculpt, front: bool) {
        let r = self.spread;
        if !has_devices(self.i) || r <= 0. {
            return;
        }
        let n = self.normal;
        let side = Vec3::X
            .reject_from_normalized(n)
            .normalize_or(n.any_orthonormal_vector());
        let cross = n.cross(side);
        let q = self.detail.q;
        let base = self.point + n * (0.03 + r * 0.03);
        let tint = if front && self.i == HOVER {
            Vec3::new(0.18, 1., 0.70)
        } else if front {
            GOLD
        } else {
            match self.i {
                HOVER => Vec3::new(0.39, 1., 0.87),
                _ => AMBER,
            }
        };
        // Same turning tongues and brief hot ejecta as the hand tools.
        let row = if front { 4 } else { 7 };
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
            let steam = base + r * ray * (0.48 + 0.45 * u) + r * n * (0.12 + u * u * 0.93);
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
                    base + r * ray * (0.21 + x * 0.76)
                        + r * n * (0.12 + (1. + 0.42 * seed.sin()) * x * (1. - x))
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
    fn dormant_and_unchanged_lamps_are_noop_and_only_receipt_restores_light() {
        let mut world=World::new();
        let lamp=world.spawn((Lamp{front:true},Transform::IDENTITY,PointLight{intensity:0.,..default()},Visibility::Hidden)).id();
        let mut query=world.query::<(&mut Transform,&mut PointLight,&mut Visibility)>();
        world.clear_trackers();
        let (p,l,v)=query.get_mut(&mut world,lamp).unwrap();
        apply_lamp(p,l,v,None);
        assert!(!world.entity(lamp).get_ref::<PointLight>().unwrap().is_changed());
        assert!(!world.entity(lamp).get_ref::<Visibility>().unwrap().is_changed());
        let frame=LampFrame{color:Some(Color::srgb(0.23,1.,0.72)),range:3.,intensity:350.,translation:Vec3::new(1.,2.,3.)};
        let (p,l,v)=query.get_mut(&mut world,lamp).unwrap();
        apply_lamp(p,l,v,Some(frame));
        assert_eq!(world.get::<PointLight>(lamp).unwrap().intensity,350.);
        assert_eq!(world.get::<Visibility>(lamp),Some(&Visibility::Inherited));
        assert_eq!(world.get::<Transform>(lamp).unwrap().translation,frame.translation);
        world.clear_trackers();
        let (p,l,v)=query.get_mut(&mut world,lamp).unwrap();
        apply_lamp(p,l,v,Some(frame));
        assert!(!world.entity(lamp).get_ref::<PointLight>().unwrap().is_changed());
        assert!(!world.entity(lamp).get_ref::<Transform>().unwrap().is_changed());
        assert!(!world.entity(lamp).get_ref::<Visibility>().unwrap().is_changed());
        let (p,l,v)=query.get_mut(&mut world,lamp).unwrap();
        apply_lamp(p,l,v,None);
        let light=world.get::<PointLight>(lamp).unwrap();
        assert_eq!(light.intensity,0.);
        assert_eq!(light.color,frame.color.unwrap());
        assert_eq!(light.range,3.);
        assert_eq!(world.get::<Visibility>(lamp),Some(&Visibility::Hidden));
    }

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
            let mut sockets = [None; SOCKETS.len()];
            sockets[0] = Some(mount);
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
                let mut half_width = 0_f32;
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
                    if (travel - run).abs() < 0.0001 {
                        half_width = half_width.max(d.dot(mount.rotation * Vec3::X).abs());
                    }
                }
                assert!(at_mouth);
                assert_eq!(at_target, hot);
                if hot {
                    assert!((half_width - flow.radius).abs() < 0.001);
                }
                let mut missing = [None; SOCKETS.len()];
                missing[1] = Some(mount);
                missing[2] = Some(mount);
                assert!(!flow.front(&mut m, &missing, target));
            }
        }
    }

    #[test]
    fn transports_ignore_stale_devices_and_positive_receipts() {
        for i in [0, PLANE] {
            let flow = Flow {
                i,
                t: 0.32,
                radius: 0.52,
                point: Vec3::NEG_Z * 3.,
                normal: Vec3::Y,
                spread: 0.34,
                detail: Detail {
                    q: 1,
                    reduced: false,
                },
            };
            let mut shape = Sculpt::default();
            let sockets = [Some(Transform::IDENTITY); SOCKETS.len()];
            assert!(!has_devices(i));
            assert!(!flow.front(&mut shape, &sockets, flow.point));
            assert!(!flow.aux(&mut shape, &sockets));
            flow.impact(&mut shape, false);
            assert!(shape.bounds().is_none());
        }
    }

    #[test]
    fn actual_socket_directions_and_receipt_only_impacts() {
        for (i, start, radius, range) in [
            (2, Vec3::new(0., 4.19, -2.04), 6., 16.),
            (HOVER, Vec3::new(0., 3.84, -2.36), 9., 22.),
        ] {
            let axis = Vec3::NEG_Z;
            let target = Vec3::new(0.65 * range, 0., -0.76 * range);
            let rotation = Quat::from_rotation_arc(axis, (target - start).normalize());
            let mount = Transform::from_translation(start).with_rotation(rotation);
            let mut sockets = [None; SOCKETS.len()];
            sockets[1] = Some(mount);
            if i == HOVER {
                for (idx, dx) in [(2, -0.61), (3, 0.61)] {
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
                        let mut feedback = Sculpt::default();
                        flow.impact(&mut feedback, false);
                        assert!(feedback.bounds().is_none(), "dry impact for {i}");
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
        source.impact(&mut m, false);
        assert!(m.bounds().is_none());
        let opposite = Transform::from_translation(mount.translation)
            .looking_at(mount.translation * 2. - target, Vec3::Y);
        let dry = source.path(opposite);
        assert!(!dry.aligned);
        assert!(dry.direction(1.).dot(opposite.rotation * Vec3::NEG_Z) > 0.99999);
        assert!(dry.at(1.).distance(opposite.translation) < receipt.radius);
    }

    #[test]
    fn raised_jet_stops_at_wall_and_only_confirmed_hits_spread_on_it() {
        let target = Vec3::new(0., 8., -6.);
        let mount = Transform::from_xyz(0., 4., 0.).looking_at(target, Vec3::Y);
        let mut sockets = [None; SOCKETS.len()];
        sockets[1] = Some(mount);
        let mut flow = Flow {
            i: 2,
            t: 0.23,
            radius: 6.,
            point: target,
            normal: Vec3::Z,
            spread: 0.,
            detail: Detail {
                q: 2,
                reduced: false,
            },
        };
        let mut shape = Sculpt::default();
        assert!(flow.aux(&mut shape, &sockets));
        let path = flow.path(mount);
        assert!(path.at(1.).distance(target) < 0.0001);
        shape.reset(None);
        flow.impact(&mut shape, false);
        assert!(shape.bounds().is_none());
        flow.spread = 0.85;
        shape.reset(Some((target, flow.normal)));
        flow.impact(&mut shape, false);
        let b = shape.bounds().unwrap();
        assert!(b.center.z - b.half_extents.z >= target.z);
        assert!(b.center.y - b.half_extents.y > 6.);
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
        let mut sockets = [None; SOCKETS.len()];
        sockets[1] = Some(Transform::IDENTITY);
        let mut shape = Sculpt::default();
        flow.aux(&mut shape, &sockets);
        assert!(shape.bounds().is_none());
    }
}
