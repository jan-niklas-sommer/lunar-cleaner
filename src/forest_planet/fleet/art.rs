//! Single active or parked rig and one bounded, translucent light mesh.
//! Geometry follows the receipt in body space, never a camera-space overlay.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
};
use std::f32::consts::TAU;
// Author-space contact plane of the flexible skirt in all three GLBs.
pub(super) const SKIRT_DEPTH: f64 = 0.39;
const NAMES: [&str; 5] = [
    "front/gelaendewagen",
    "front/buschflugzeug",
    "front/unimog",
    "front/hovercraft",
    "ufo/ufo",
];
#[derive(Component)]
pub(crate) struct Rig(usize, u8);
#[derive(Component)]
pub(super) struct LightSheet;
#[derive(Component)]
pub(super) struct Glow;

pub(super) fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    commands.spawn((
        Name::new("Wärme • Licht und Wasserdampf"),
        LightSheet,
        Mesh3d(meshes.add(Strip::default().mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            double_sided: true,
            ..default()
        })),
        Transform::IDENTITY,
        Visibility::Hidden,
        NotShadowCaster,
        NoFrustumCulling,
        SceneContactTag::Ignore,
    ));
    commands.spawn((
        Name::new("Glut am Kontakt"),
        Glow,
        PointLight {
            intensity: 0.,
            color: Color::srgb(1., 0.46, 0.12),
            ..default()
        },
        Transform::IDENTITY,
    ));
}

pub(super) fn present(
    mut commands: Commands,
    assets: Res<AssetServer>,
    f: Res<Fleet>,
    play: Res<GlobePlay>,
    pilot: Res<Pilot>,
    world: Res<WorldView>,
    time: Res<Time>,
    mut rigs: Query<(Entity, &Rig, &mut Transform)>,
) {
    let Some(i) = f.index else { return };
    let d = arc(f.dir, pilot.dir);
    let lod = if d < DECOR_RECENTER {
        0
    } else if d < DECOR_RADIUS {
        1
    } else {
        2
    };
    let pose = f.pose(&world, pilot.frame, &play.frost, time.elapsed_secs());
    for (e, rig, mut t) in &mut rigs {
        if rig.0 == i && rig.1 == lod {
            *t = pose;
            return;
        }
        commands.entity(e).try_despawn();
    }
    let path = format!("models/waldflotte/{}_lod{lod}.glb", NAMES[i]);
    info!(
        "WALDFLOTTE {} lod{} • {}",
        f.profiles.tiers[i].id, lod, path
    );
    commands.spawn((
        Name::new(f.profiles.tiers[i].name.clone()),
        Rig(i, lod),
        SolidSceneRoot,
        scene(&assets, path),
        pose,
        Visibility::Inherited,
    ));
}

#[derive(Default)]
struct Strip {
    v: Vec<[f32; 3]>,
    c: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
const AMBER: Vec3 = Vec3::new(1.0, 0.32, 0.045);
const ICE: Vec3 = Vec3::new(0.13, 0.86, 1.0);
const GOLD: Vec3 = Vec3::new(1.0, 0.72, 0.24);
const MINT: Vec3 = Vec3::new(0.11, 1.0, 0.64);
const ROSE: Vec3 = Vec3::new(1.0, 0.26, 0.37);
impl Strip {
    fn mesh(self) -> Mesh {
        let n = self.v.len();
        if n == 0 {
            return Mesh::from(Triangle3d::default());
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.v)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.c)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; n])
        .with_inserted_indices(Indices::U32(self.idx))
    }
    fn push(&mut self, v: Vec3, color: Vec3, alpha: f32) {
        self.v.push(v.to_array());
        self.c.push(color.extend(alpha).to_array());
    }
    fn pair(&mut self, a: Vec3, b: Vec3, ca: Vec3, cb: Vec3, alpha: f32, beta: f32, join: bool) {
        let n = self.v.len() as u32;
        self.push(a, ca, alpha);
        self.push(b, cb, beta);
        if join {
            self.idx.extend([n - 2, n - 1, n, n, n - 1, n + 1])
        }
    }
    // A soft-sided strand with two orthogonal ribbon faces. No sprites cast
    // shadows on the snow or participate in collision/contact probes.
    fn strand(&mut self, a: Vec3, b: Vec3, w: f32, col: Vec3, alpha: f32) {
        let Some(axis) = (b - a).try_normalize() else {
            return;
        };
        let u = axis.any_orthonormal_vector();
        for v in [u, axis.cross(u)] {
            for j in -1..=1 {
                let off = v * w * j as f32;
                let k = if j == 0 { alpha } else { 0. };
                self.pair(a + off, b + off, col, col, k, k * 0.68, j != -1);
            }
        }
    }
    fn beam(&mut self, source: Vec3, foot: Vec3, r: f32, t: f32) {
        // Concentric translucent frusta with a narrow apricot core, a pale
        // aurora skirt and streaming flutes down the lens. Rim softens to zero.
        for layer in 0..8 {
            let u = (layer as f32 + 1.) / 8.;
            for j in 0..=80 {
                let a = TAU * j as f32 / 80.;
                let axis = Vec3::new(a.cos(), 0., a.sin());
                let flutes = (6. * a + t * 1.6 + u * 2.).cos().powi(8);
                let tint = GOLD.lerp(ICE, u.powi(2));
                self.pair(
                    source + axis * 1.2 * u,
                    foot + axis * r * u,
                    tint,
                    AMBER.lerp(ICE, u.powi(3)),
                    0.048 + 0.15 * flutes,
                    0.022 + 0.041 * flutes,
                    j > 0,
                )
            }
        }
        for j in 0..34 {
            let k = j as f32;
            let a = k * 2.39996 + t * 0.19;
            let u = (k * 0.173 + t * 0.56).fract();
            let ray = Vec3::new(a.cos(), 0., a.sin());
            let start = source + ray * 1.16;
            let end = foot + ray * r * (0.78 + 0.16 * k.sin());
            self.strand(
                start.lerp(end, u),
                start.lerp(end, (u + 0.18).min(1.)),
                0.13,
                ICE.lerp(GOLD, u),
                0.50 * (u * std::f32::consts::PI).sin(),
            );
        }
    }
    fn device(&mut self, i: usize, src: Vec3, end: Vec3, right: Vec3, r: f32, t: f32) {
        match i {
            UFO => self.beam(src, end, r, t),
            0 => {
                for sign in [-1., 1.] {
                    let mut last = src + right * sign * 0.15;
                    for j in 1..=15 {
                        let u = j as f32 / 15.;
                        let crest = (u * std::f32::consts::PI).sin();
                        let q = src.lerp(end, u)
                            + right * sign * (0.15 + u * r * 0.52)
                            + Vec3::Y * crest * (0.5 + 0.085 * (t * 6. + u * 7.).sin());
                        self.strand(last, q, 0.085 + u * 0.16, GOLD.lerp(AMBER, u), 0.70);
                        last = q;
                    }
                }
            }
            PLANE => {
                for j in -3..=3 {
                    let u = (j + 3) as f32 / 6.;
                    self.strand(
                        src,
                        end + right * (u - 0.5) * 1.8 * r,
                        0.30,
                        [ICE, MINT, ROSE][(j + 3) as usize % 3],
                        0.33 + 0.12 * (u * 6. + t * 4.).sin(),
                    );
                }
            }
            2 => {
                for j in -3..=3 {
                    let k = j as f32 / 3.;
                    let mut last = src + right * k * 0.40;
                    for n in 1..=12 {
                        let u = n as f32 / 12.;
                        let q = src.lerp(end, u)
                            + right * k * r * u * 0.8
                            + Vec3::Y * (1. - u) * u * (8. + k * (t * 4.).cos());
                        self.strand(last, q, 0.13 + u * 0.5, AMBER.lerp(GOLD, u), 0.30);
                        last = q;
                    }
                }
            }
            _ => {
                for j in 0..5 {
                    let mut last = src;
                    for n in 1..=28 {
                        let u = n as f32 / 28.;
                        let a = t * 3. + j as f32 * TAU / 5. + u * TAU;
                        let q = src.lerp(end, u)
                            + (right * a.cos() + Vec3::Y * a.sin().abs() * 0.32) * u * r * 0.84
                            + Vec3::Y * (u * std::f32::consts::PI).sin();
                        self.strand(last, q, 0.19 + u * 0.24, MINT.lerp(ICE, u), 0.41);
                        last = q;
                    }
                }
            }
        }
    }
}
pub(super) fn effects(
    f: Res<Fleet>,
    time: Res<Time>,
    pilot: Res<Pilot>,
    play: Res<GlobePlay>,
    world: Res<WorldView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut layer: Single<(&Mesh3d, &mut Visibility), With<LightSheet>>,
    mut glow: Single<(&mut PointLight, &mut Transform), With<Glow>>,
    rig: Query<(Entity, &Transform), (With<Rig>, Without<Glow>)>,
    descendants: Query<&Children>,
    anchors: Query<(&Name, &Transform), Without<Glow>>,
) {
    let (light, location) = &mut *glow;
    light.intensity = 0.;
    let (handle, vis) = &mut *layer;
    **vis = Visibility::Hidden;
    let Some(i) = f.index.filter(|_| f.driven && !f.menu) else {
        return;
    };
    let Some((root, body)) = rig.iter().next() else {
        return;
    };
    let p = &f.profiles.tiers[i];
    let mut fx = Strip::default();
    let t = time.elapsed_secs();
    let right = body.rotation * Vec3::X;
    let ground = |dir| {
        pilot
            .frame
            .body_to_local(drive::surface(&world, &play.frost, dir))
            .as_vec3()
    };
    let ring = |fx: &mut Strip, dir: DVec3, r: f32, width: f32, col: Vec3, alpha: f32| {
        let side = tangent(f.heading, dir);
        let perp = side.cross(dir);
        for j in 0..=72 {
            let a = j as f64 * std::f64::consts::TAU / 72.;
            let ray = side * a.cos() + perp * a.sin();
            let point = |dist: f32| ground(step_dir(dir, ray, dist as f64)) + Vec3::Y * 0.08;
            fx.pair(
                point((r - width).max(0.)),
                point(r),
                col,
                col,
                alpha,
                0.,
                j > 0,
            )
        }
    };
    if f.work.mode == Mode::Manual && f.altitude <= p.work_altitude_m {
        ring(
            &mut fx,
            f.work.target(p, f.dir, f.heading),
            p.width_m as f32 / 2.,
            0.16,
            ICE,
            0.85,
        );
    }
    for hit in &f.work.contacts {
        let r = hit.radius as f32;
        let end = ground(hit.dir) + Vec3::Y * 0.09;
        let src = if hit.front {
            Vec3::new(0., p.front_y_m as f32, p.front_z_m as f32)
        } else {
            Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32)
        };
        let src = body.transform_point(src);
        if hit.front {
            let edge = descendants.iter_descendants(root).find_map(|e| {
                anchors
                    .get(e)
                    .ok()
                    .filter(|(name, _)| name.as_str() == "Heat_Front_R")
                    .map(|(_, tr)| tr.translation.z)
            });
            for j in -3..=3 {
                let u = j as f32 / 3.;
                let dx = right * r * u;
                let tip = body.rotation
                    * Vec3::Z
                    * (edge.unwrap_or(p.front_z_m as f32) - p.front_z_m as f32)
                    * u.powi(4);
                fx.strand(src + dx + tip, end + dx * 0.89, 0.15, AMBER, 0.66);
            }
        } else {
            // The cone follows the nadir continuously between two host
            // pulses. The ground ring and steam stay on the last receipt.
            let axis_end = if i == UFO {
                let below = ground(f.dir);
                Vec3::new(src.x, below.y, src.z)
            } else {
                end
            };
            fx.device(i, src, axis_end, right, r, t)
        }
        let tint = if hit.front {
            AMBER
        } else {
            [GOLD, ICE, AMBER, MINT, GOLD][i]
        };
        ring(&mut fx, hit.dir, r, r.min(0.14 + r * 0.075), tint, 0.58);
        let spread = (hit.area as f32 / std::f32::consts::PI).sqrt().min(r);
        for j in 0..if i == UFO { 42 } else { 12 } {
            let a = j as f32 * 2.39996 + t * 0.23;
            let u = (j as f32 * 0.618 + t * 0.86).fract();
            let radius = spread + (r - spread) * ((j as f32 * 0.274).fract());
            let ray = tangent(f.heading, hit.dir) * a.cos() as f64
                + f.heading.cross(hit.dir) * a.sin() as f64;
            let q = ground(step_dir(hit.dir, ray, radius as f64));
            let h = r.sqrt();
            let point = q + Vec3::Y * h * (0.06 + 0.38 * u) + right * u * u * 0.23 * h;
            fx.strand(
                point,
                point + Vec3::Y * h * 0.24,
                0.09 + 0.13 * h * u,
                tint.lerp(Vec3::ONE, u),
                0.47 * (1. - u),
            );
        }
        light.range = r * 1.25 + 1.;
        light.intensity = 620. * r * r;
        location.translation = end + Vec3::Y * r * 0.28;
    }
    if fx.v.is_empty() {
        return;
    }
    if let Some(mut mesh) = meshes.get_mut(&handle.0) {
        *mesh = fx.mesh();
        **vis = Visibility::Inherited
    }
}
