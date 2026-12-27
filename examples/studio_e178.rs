//! E178 standalone native route, external contacts only. No game registration.
#[path = "../src/studio/nature/mod.rs"]
mod nature;
#[path = "../src/studio/sky/mod.rs"]
mod sky;
#[path = "../src/studio/tracks/mod.rs"]
mod tracks;
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetPlugin, RenderAssetUsages},
    camera::{
        PerspectiveProjection, Projection, RenderTarget,
        visibility::{NoFrustumCulling, RenderLayers},
    },
    gltf::GltfAssetLabel,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use tracks::{Contact, MarkStyle, TrackCursor, TrackPool};
const W: u32 = 1200;
const H: u32 = 760;
const GRID: i32 = 200;
const STEP: f32 = 0.2;
const MIN: f32 = -20.;
const WALK: usize = 75;
const RUN: usize = 132;
const FLIGHT: usize = 180;
const LAND: usize = 210;
const DRIVE: usize = 390;
const MELT_SURFACE: u64 = 2;

fn height(x: f32, z: f32) -> f32 {
    (43. * 43. - x * x - z * z).max(0.).sqrt() - 43.
        + 0.065 * (x * 0.8 + z * 0.52).sin()
        + 0.045 * (z * 0.71 - x * 0.36).cos()
}
fn normal(x: f32, z: f32) -> Vec3 {
    Vec3::new(
        height(x - 0.02, z) - height(x + 0.02, z),
        0.04,
        height(x, z - 0.02) - height(x, z + 0.02),
    )
    .normalize()
}
fn hole(x: f32, z: f32) -> bool {
    x >= -11. && x < -2. && z >= -5. && z < -2.4
}
fn melt_zone(x: f32, z: f32) -> bool {
    ((x + 6.) / 1.17).powi(2) + ((z - 6.38) / 1.44).powi(2)
        <= 1. + 0.10 * (x * 9.1 - z * 6.37).sin() + 0.055 * (z * 13.4 + x * 6.8).cos()
}
/// Exact same triangulated test surface as renderer. No hidden snow mask.
fn support(x: f32, z: f32, melted: bool) -> Option<Contact> {
    if !(MIN..-MIN).contains(&x)
        || !(MIN..-MIN).contains(&z)
        || hole(x, z)
        || (melted && melt_zone(x, z))
    {
        return None;
    }
    let ax = MIN + ((x - MIN) / STEP).floor() * STEP;
    let az = MIN + ((z - MIN) / STEP).floor() * STEP;
    let u = ((x - ax) / STEP).clamp(0., 1.);
    let v = ((z - az) / STEP).clamp(0., 1.);
    let h00 = height(ax, az);
    let h10 = height(ax + STEP, az);
    let h01 = height(ax, az + STEP);
    let h11 = height(ax + STEP, az + STEP);
    let y = if u + v <= 1. {
        h00 + (h10 - h00) * u + (h01 - h00) * v
    } else {
        h11 + (h01 - h11) * (1. - u) + (h10 - h11) * (1. - v)
    };
    Some(Contact {
        position: Vec3::new(x, y, z),
        normal: normal(x, z),
        surface: if melt_zone(x, z) { MELT_SURFACE } else { 1 },
    })
}
fn terrain(melted: bool) -> Mesh {
    let mut pos = vec![];
    let mut nor = vec![];
    let mut col = vec![];
    let mut idx = vec![];
    for j in 0..=GRID {
        for i in 0..=GRID {
            let x = MIN + i as f32 * STEP;
            let z = MIN + j as f32 * STEP;
            pos.push([x, height(x, z), z]);
            nor.push(normal(x, z).to_array());
            let noise = 0.50
                + 0.20 * (x * 0.53 + z * 0.43).sin()
                + 0.16 * (x * 1.27 - z * 0.84).cos()
                + 0.055 * (x * 17.3 + z * 14.1).sin();
            let rgb = if melted && melt_zone(x, z) {
                [
                    0.10 + 0.09 * noise,
                    0.24 + 0.11 * noise,
                    0.31 + 0.12 * noise,
                    1.,
                ]
            } else {
                [
                    0.59 + 0.16 * noise,
                    0.71 + 0.14 * noise,
                    0.80 + 0.13 * noise,
                    1.,
                ]
            };
            col.push(rgb);
            if i < GRID && j < GRID && !hole(x + STEP * 0.5, z + STEP * 0.5) {
                let a = (j * (GRID + 1) + i) as u32;
                let n = (GRID + 1) as u32;
                idx.extend([a, a + n, a + 1, a + 1, a + n, a + n + 1]);
            }
        }
    }
    // Visible ice sides plus glacial bottom, not a black texture hole.
    let bottom = -2.7;
    let mut wall = |a: Vec2, b: Vec2, n: u32| {
        for k in 0..n {
            let p = a.lerp(b, k as f32 / n as f32);
            let q = a.lerp(b, (k + 1) as f32 / n as f32);
            let d = q - p;
            let normal = Vec3::new(-d.y, 0., d.x).normalize();
            let base = pos.len() as u32;
            pos.extend([
                [p.x, height(p.x, p.y), p.y],
                [q.x, height(q.x, q.y), q.y],
                [q.x, bottom, q.y],
                [p.x, bottom, p.y],
            ]);
            nor.extend([normal.to_array(); 4]);
            col.extend([
                [0.55, 0.76, 0.87, 1.],
                [0.55, 0.76, 0.87, 1.],
                [0.075, 0.29, 0.41, 1.],
                [0.075, 0.29, 0.41, 1.],
            ]);
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    };
    wall(Vec2::new(-11., -2.4), Vec2::new(-2., -2.4), 45);
    wall(Vec2::new(-2., -2.4), Vec2::new(-2., -5.), 13);
    wall(Vec2::new(-2., -5.), Vec2::new(-11., -5.), 45);
    wall(Vec2::new(-11., -5.), Vec2::new(-11., -2.4), 13);
    let b = pos.len() as u32;
    pos.extend([
        [-11., bottom, -5.],
        [-11., bottom, -2.4],
        [-2., bottom, -2.4],
        [-2., bottom, -5.],
    ]);
    nor.extend([[0., 1., 0.]; 4]);
    col.extend([[0.07, 0.24, 0.34, 1.]; 4]);
    idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}
fn frame(pos: Vec3, dir: Vec3, up: Vec3) -> Transform {
    let f = (dir - up * dir.dot(up)).normalize();
    let right = f.cross(up).normalize();
    Transform::from_translation(pos).with_rotation(Quat::from_mat3(&Mat3::from_cols(right, up, -f)))
}
fn norm_ground(x: f32, z: f32) -> Contact {
    support(x, z, false).expect("planned route ground")
}
const ANKLE: Vec3 = Vec3::new(0., -0.31, 0.);
const FOOT_VECTOR: Vec3 = Vec3::new(0., -0.173, -0.11);
fn pose_foot(target: Vec3, root: Transform, l: bool, foot_normal: Vec3) -> (f32, f32, Quat, f32) {
    // Existing rigid boot/sole/tread pieces articulate around the ankle. A
    // two-bone IK reaches the support without rotating a planted sole into snow.
    let desired = frame(target, Vec3::NEG_Z, foot_normal).rotation;
    let foot_rel = root.rotation.inverse() * desired;
    let hip_origin = Vec3::new(if l { -0.125 } else { 0.125 }, 0.86, 0.);
    let p =
        root.rotation.inverse() * (target - root.translation) - hip_origin - foot_rel * FOOT_VECTOR;
    let (a, b) = (0.4f32, 0.31f32);
    let d = Vec2::new(-p.z, -p.y).length().clamp(0.10, a + b - 0.001);
    let hip = (-p.z).atan2(-p.y)
        + ((a * a + d * d - b * b) / (2. * a * d))
            .clamp(-1., 1.)
            .acos();
    let knee = -((d * d - a * a - b * b) / (2. * a * b))
        .clamp(-1., 1.)
        .acos();
    let both = Quat::from_rotation_x(hip + knee);
    let correction = both.inverse() * foot_rel;
    let reconstructed = root.translation
        + root.rotation
            * (hip_origin
                + Quat::from_rotation_x(hip) * Vec3::new(0., -a, 0.)
                + both * ANKLE
                + foot_rel * FOOT_VECTOR);
    (hip, knee, correction, reconstructed.distance(target))
}
fn car_path(t: f32) -> (Vec2, Vec2) {
    let d = t.clamp(0., 1.);
    let a = d * 1.28;
    // Arc of 8.5 m radius, initially -Z. Continuous position & tangent.
    (
        Vec2::new(3.2 + 8.5 * (1. - a.cos()), 10. - 8.5 * a.sin())
            + Vec2::new(a.sin(), -a.cos()) * 1.42,
        Vec2::new(a.sin(), -a.cos()),
    )
}
#[derive(Resource)]
struct Run {
    out: PathBuf,
    expected: usize,
    ready: usize,
    warm: usize,
    tick: usize,
    hold: usize,
    step: usize,
    stage: u8,
    image: Option<Handle<Image>>,
    mesh: Option<Handle<Mesh>>,
    ground: Option<Handle<Mesh>>,
    roots: Vec<Entity>,
    joints: BTreeMap<String, Entity>,
    boot_parts: [Vec<(Entity, Transform)>; 2],
    max_foot_error: f32,
    pool: TrackPool,
    cursors: [TrackCursor; 4],
    planted: [bool; 2],
    melted: bool,
    film: Vec<PathBuf>,
    time: Vec<f64>,
    air_before: u64,
    air_after: u64,
    walking: u64,
    sprinting: u64,
    removed: usize,
    revision: u64,
}
#[derive(Component)]
struct Cam;
#[derive(Component)]
struct Actor(u8);
fn main() -> AppExit {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--bench") {
        bench();
        return AppExit::Success;
    }
    if args.len() != 1 {
        eprintln!("studio_e178 <NEW OUTPUT> | --bench");
        return AppExit::error();
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() || std::fs::create_dir_all(&out).is_err() {
        return AppExit::error();
    }
    let root = std::env::current_dir().unwrap().join("assets");
    App::new()
        .insert_resource(Run {
            out,
            expected: 0,
            ready: 0,
            warm: 0,
            tick: 0,
            hold: 0,
            step: 0,
            stage: 0,
            image: None,
            mesh: None,
            ground: None,
            roots: vec![],
            joints: BTreeMap::new(),
            boot_parts: std::array::from_fn(|_| vec![]),
            max_foot_error: 0.,
            pool: TrackPool::new(384).unwrap(),
            cursors: std::array::from_fn(|_| TrackCursor::new(0.265, 1.5).unwrap()),
            planted: [false; 2],
            melted: false,
            film: vec![],
            time: vec![],
            air_before: 0,
            air_after: 0,
            walking: 0,
            sprinting: 0,
            removed: 0,
            revision: 0,
        })
        .insert_resource(ClearColor(Color::srgb(0.54, 0.76, 0.92)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.77, 0.89, 1.),
            brightness: 430.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .insert_resource(sky::SkyPresentation {
            enabled: true,
            input: sky::SkyInput {
                sun_elevation_deg: 49.,
                sun_azimuth_deg: 240.,
                day_phase: 0.43,
                motion_phase: 0.12,
                aurora_intensity: 0.,
                ..default()
            },
            ..default()
        })
        .add_plugins(sky::StudioSkyPlugin)
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1. / 60.,
        )))
        .add_systems(Startup, setup)
        .add_systems(Update, review)
        .run()
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut r: ResMut<Run>,
) {
    let g = meshes.add(terrain(false));
    r.ground = Some(g.clone());
    commands.spawn((
        Mesh3d(g),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.94,
            cull_mode: None,
            ..default()
        })),
    ));
    let mh = meshes.add(r.pool.mesh());
    r.mesh = Some(mh.clone());
    commands.spawn((
        Mesh3d(mh),
        MeshMaterial3d(mats.add(tracks::material())),
        NotShadowCaster,
        NoFrustumCulling,
    ));
    for (i, p) in ["models/player/host.glb", "models/transport/g_klasse.glb"]
        .into_iter()
        .enumerate()
    {
        let e = commands
            .spawn((
                Actor(i as u8),
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(p))),
                Transform::IDENTITY,
                if i == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ))
            .observe(actor_ready)
            .id();
        r.roots.push(e);
        r.expected += 1;
    }
    commands
        .spawn((
            WorldAssetRoot(
                server.load(GltfAssetLabel::Scene(0).from_asset("models/player/host_seated.glb")),
            ),
            Transform::from_xyz(-0.34, 1.26, -0.25),
            ChildOf(r.roots[1]),
        ))
        .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Run>| s.ready += 1);
    r.expected += 1;
    // Real E168 selections, anchored on the same curved grid. Keep the route clear.
    let lib =
        nature::NatureLibrary::load(&std::env::current_dir().unwrap().join("assets")).unwrap();
    for inst in lib
        .instances("forest_clearing", 178)
        .unwrap()
        .into_iter()
        .filter(|i| i.kind == "tree" || i.kind == "rock")
    {
        let p = inst.offset_xz + Vec2::new(0., -13.);
        if p.x.abs() < 3. || p.y > -10. || p.x.abs() > 18. || p.y < -19. {
            continue;
        }
        let c = norm_ground(p.x, p.y);
        let t = inst.transform_on_surface(c.position - c.normal * 0.06, c.normal);
        commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(inst.path))),
                t,
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Run>| s.ready += 1);
        r.expected += 1;
    }
    // Sunny, soft, blue snow with a warm key. Existing original nature assets.
    commands.spawn((
        DirectionalLight {
            illuminance: 11200.,
            color: Color::srgb(1., 0.94, 0.84),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-12., 16., 7.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let mut img = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let h = images.add(img);
    r.image = Some(h.clone());
    commands.spawn((
        Cam,
        Camera3d::default(),
        RenderLayers::layer(0).with(sky::SKY_LAYER),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.78,
            near: 0.05,
            ..default()
        }),
        RenderTarget::Image(h.into()),
        Transform::from_xyz(-3., 4., 14.).looking_at(Vec3::new(-6., 0., 9.), Vec3::Y),
    ));
}
fn actor_ready(
    event: On<WorldInstanceReady>,
    actors: Query<&Actor>,
    children: Query<&Children>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
    mut r: ResMut<Run>,
) {
    let i = actors.get(event.entity).unwrap().0;
    for e in children.iter_descendants(event.entity) {
        if let Ok(name) = names.get(e) {
            if name.as_str().starts_with("Joint_") {
                r.joints.insert(format!("{i}/{}", name.as_str()), e);
            }
        }
    }
    if i == 0 {
        for (index, side) in ["L", "R"].into_iter().enumerate() {
            let knee = r.joints[&format!("0/Joint_Knee_{side}")];
            for e in children.iter_descendants(knee) {
                if let (Ok(name), Ok(tr)) = (names.get(e), transforms.get(e)) {
                    if ["Boot", "Non-slip sole", "Tread"].contains(&name.as_str()) {
                        r.boot_parts[index].push((e, *tr));
                    }
                }
            }
            assert_eq!(r.boot_parts[index].len(), 5, "actual GLB boot rig");
        }
    }
    r.ready += 1;
}
fn foot_parts(r: &Run, q: &mut Query<&mut Transform>, index: usize, correction: Quat) {
    for (e, original) in &r.boot_parts[index] {
        let mut tr = q.get_mut(*e).unwrap();
        tr.translation = ANKLE + correction * (original.translation - ANKLE);
        tr.rotation = correction * original.rotation;
    }
}
fn joint(r: &Run, q: &mut Query<&mut Transform>, actor: u8, name: &str, rotation: Quat) {
    let e = r.joints[&format!("{actor}/{name}")];
    q.get_mut(e).unwrap().rotation = rotation;
}
fn aim(q: &mut Query<&mut Transform>, cam: Entity, eye: Vec3, at: Vec3) {
    *q.get_mut(cam).unwrap() = Transform::from_translation(eye).looking_at(at, Vec3::Y);
}
fn foot_pose(r: &mut Run, q: &mut Query<&mut Transform>, cam: Entity, step: usize) {
    let d_walk = 3.5;
    let d_sprint = 7.1;
    let (z, dist, stride, lift, air) = if step < WALK {
        let t = step as f32 / WALK as f32;
        (9. - d_walk * t, d_walk * t, 0.56, 0.12, false)
    } else if step < RUN {
        let t = (step - WALK) as f32 / (RUN - WALK) as f32;
        (9. - d_walk - d_sprint * t, d_sprint * t, 0.82, 0.20, false)
    } else if step < FLIGHT {
        let t = (step - RUN) as f32 / (FLIGHT - RUN) as f32;
        (
            -1.6 - 4.7 * t,
            0.,
            0.82,
            1.65 * (std::f32::consts::PI * t).sin(),
            true,
        )
    } else {
        let t = (step - FLIGHT) as f32 / (LAND - FLIGHT) as f32;
        (-6.3 - 1.6 * t, 1.6 * t, 0.56, 0.12, false)
    };
    let x = -6.;
    let n = normal(x, z);
    let y = height(x, z);
    let crouch = if stride > 0.7 { 0.13 } else { 0.075 };
    let airborne_y = if air { lift.max(0.11) } else { 0.0 };
    let root = frame(Vec3::new(x, y - crouch + airborne_y, z), Vec3::NEG_Z, n);
    *q.get_mut(r.roots[0]).unwrap() = root;
    if step == WALK || step == FLIGHT {
        r.planted = [false; 2];
    }
    if air {
        r.planted = [false; 2];
        for (index, side) in ["L", "R"].into_iter().enumerate() {
            foot_parts(r, q, index, Quat::from_rotation_x(0.34));
            joint(
                r,
                q,
                0,
                &format!("Joint_Hip_{side}"),
                Quat::from_rotation_x(0.31),
            );
            joint(
                r,
                q,
                0,
                &format!("Joint_Knee_{side}"),
                Quat::from_rotation_x(-0.65),
            );
            joint(
                r,
                q,
                0,
                &format!("Joint_Shoulder_{side}"),
                Quat::from_rotation_x(0.42)
                    * Quat::from_rotation_z(if side == "L" { -0.28 } else { 0.28 }),
            );
        }
    } else {
        for i in 0..2 {
            let l = i == 0;
            let side = if l { "L" } else { "R" };
            let p = (dist / (2. * stride) + i as f32 * 0.5).fract();
            let stance = p < 0.5;
            let frac = (2. * p - 1.).clamp(0., 1.);
            let forward = if stance {
                stride * 0.5 - 2. * stride * p
            } else {
                -stride * 0.5 + stride * frac * frac * (3. - 2. * frac)
            };
            let foot_x = x + if l { -0.125 } else { 0.125 };
            let foot_z = z - forward - 0.11;
            let c = support(foot_x, foot_z, false);
            let target = Vec3::new(
                foot_x,
                height(foot_x, foot_z)
                    + if stance {
                        0.0
                    } else {
                        lift * (std::f32::consts::PI * frac).sin()
                    },
                foot_z,
            );
            let target = target + normal(foot_x, foot_z) * 0.004;
            let (hip, knee, correction, error) = pose_foot(target, root, l, normal(foot_x, foot_z));
            if stance && c.is_some() {
                r.max_foot_error = r.max_foot_error.max(error);
            }
            foot_parts(r, q, i, correction);
            joint(
                r,
                q,
                0,
                &format!("Joint_Hip_{side}"),
                Quat::from_rotation_x(hip),
            );
            joint(
                r,
                q,
                0,
                &format!("Joint_Knee_{side}"),
                Quat::from_rotation_x(knee),
            );
            joint(
                r,
                q,
                0,
                &format!("Joint_Shoulder_{side}"),
                Quat::from_rotation_z(if l { -0.16 } else { 0.16 })
                    * Quat::from_rotation_x(-0.46 * (std::f32::consts::TAU * p).sin()),
            );
            joint(
                r,
                q,
                0,
                &format!("Joint_Elbow_{side}"),
                Quat::from_rotation_x(0.38),
            );
            if stance && !r.planted[i] {
                if let Some(contact) = c {
                    let mut style = MarkStyle::boot(l);
                    style.width = 0.225;
                    style.length = 0.345;
                    r.pool.stamp(contact, Vec3::NEG_Z, style, &mut |p, _| {
                        support(p.x, p.z, false)
                    });
                }
            }
            r.planted[i] = stance && c.is_some();
        }
    }
    let at = root.translation + Vec3::new(0., 0.45, 0.65);
    let eye = if air || step >= FLIGHT {
        Vec3::new(-0.35, 3.8, z + 2.7)
    } else {
        at + Vec3::new(2.6, 2.4, 3.7)
    };
    aim(q, cam, eye, at);
}
fn drive_pose(r: &mut Run, q: &mut Query<&mut Transform>, cam: Entity, step: usize) {
    let t = (step - LAND) as f32 / (DRIVE - LAND - 1) as f32;
    let (p, d) = car_path(t);
    let c = norm_ground(p.x, p.y);
    let f = Vec3::new(d.x, 0., d.y);
    let root = frame(c.position + c.normal * 0.015, f, c.normal);
    *q.get_mut(r.roots[1]).unwrap() = root;
    for (i, (side, x, z, front)) in [
        ("FL", -0.99, -1.42, true),
        ("FR", 0.99, -1.42, true),
        ("RL", -0.99, 1.42, false),
        ("RR", 0.99, 1.42, false),
    ]
    .into_iter()
    .enumerate()
    {
        let w = root.translation + root.rotation * Vec3::new(x, 0., z);
        let steer = if front {
            if side == "FL" { -0.29 } else { -0.34 }
        } else {
            0.
        };
        let heading = root.rotation * Quat::from_rotation_y(steer) * Vec3::NEG_Z;
        let contact = support(w.x, w.z, false);
        if let Some(c) = contact {
            let center = c.position + c.normal * 0.43;
            let local = root.rotation.inverse() * (center - root.translation);
            let name = if front {
                format!("Joint_Steer_{side}")
            } else {
                format!("Joint_Wheel_{side}")
            };
            let e = r.joints[&format!("1/{name}")];
            q.get_mut(e).unwrap().translation.y = local.y;
        }

        r.cursors[i].advance(
            contact,
            heading,
            true,
            MarkStyle::tire(0.275),
            &mut r.pool,
            &mut |p, _| support(p.x, p.z, false),
        );
        if front {
            joint(
                r,
                q,
                1,
                &format!("Joint_Steer_{side}"),
                Quat::from_rotation_y(steer),
            );
        }
        joint(
            r,
            q,
            1,
            &format!("Joint_Wheel_{side}"),
            Quat::from_rotation_x(-t * 8.5 * 1.28 / 0.43),
        );
    }
    let at = root.translation + Vec3::Y * 0.6 - f * 1.3;
    aim(q, cam, at + Vec3::new(5.2, 5.1, 7.2), at);
}
fn capture(commands: &mut Commands, r: &mut Run, name: String) {
    let p = r.out.join(name);
    commands
        .spawn(Screenshot::image(r.image.as_ref().unwrap().clone()))
        .observe(save_to_disk(p.clone()));
    r.film.push(p);
}
fn review(
    mut commands: Commands,
    mut r: ResMut<Run>,
    camera: Query<Entity, With<Cam>>,
    mut q: Query<&mut Transform>,
    mut vis: Query<&mut Visibility>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut exit: MessageWriter<AppExit>,
) {
    r.tick += 1;
    let cam = camera.single().unwrap();
    if r.tick > 9000 {
        eprintln!("E178 timeout");
        exit.write(AppExit::error());
        return;
    }
    if r.ready < r.expected {
        return;
    }
    if r.warm < 120 {
        foot_pose(&mut r, &mut q, cam, 0); // warm the real transparent pipeline before baseline
        if r.revision != r.pool.revision() {
            *meshes.get_mut(r.mesh.as_ref().unwrap()).unwrap() = r.pool.mesh();
            r.revision = r.pool.revision();
        }
        r.warm += 1;
        return;
    }
    if r.stage == 0 {
        // same camera, turn tracks off for baseline; then start fresh
        if r.hold == 0 {
            r.pool = TrackPool::new(384).unwrap();
            r.planted = [false; 2];
            *meshes.get_mut(r.mesh.as_ref().unwrap()).unwrap() = r.pool.mesh();
            r.revision = r.pool.revision();
        }
        r.hold += 1;
        if r.hold == 15 {
            capture(&mut commands, &mut r, "baseline.png".into());
        }
        if r.hold == 26 {
            r.stage = 1;
            r.hold = 0;
            r.step = 0;
        }
        return;
    }
    if r.stage == 1 {
        if r.hold == 0 {
            let start = Instant::now();
            let step = r.step;
            if step == WALK {
                r.walking = r.pool.stats().accepted;
            }
            if step == RUN {
                r.sprinting = r.pool.stats().accepted - r.walking;
                r.air_before = r.pool.stats().accepted;
            }
            if step == FLIGHT {
                r.air_after = r.pool.stats().accepted;
                assert_eq!(r.air_before, r.air_after, "Marks in flight");
            }
            if step < LAND {
                foot_pose(&mut r, &mut q, cam, step);
            } else {
                if step == LAND {
                    *vis.get_mut(r.roots[0]).unwrap() = Visibility::Hidden;
                    *vis.get_mut(r.roots[1]).unwrap() = Visibility::Inherited;
                }
                drive_pose(&mut r, &mut q, cam, step);
            }
            if r.revision != r.pool.revision() {
                *meshes.get_mut(r.mesh.as_ref().unwrap()).unwrap() = r.pool.mesh();
                r.revision = r.pool.revision();
            }
            r.time.push(start.elapsed().as_secs_f64() * 1000.);
        }
        r.hold += 1;
        if r.step % 5 == 0 || [WALK - 1, RUN - 1, FLIGHT - 1, LAND - 1, DRIVE - 1].contains(&r.step)
        {
            if r.hold == 3 {
                let n = r.step;
                capture(&mut commands, &mut r, format!("route-{n:03}.png"));
            }
            if r.hold < 4 {
                return;
            }
        }
        r.step += 1;
        r.hold = 0;
        if r.step == DRIVE {
            r.stage = 2;
        }
        return;
    }
    if r.stage == 2 {
        // whole history, same pose and camera before/after thaw
        if r.hold == 0 {
            *vis.get_mut(r.roots[1]).unwrap() = Visibility::Hidden;
            aim(
                &mut q,
                cam,
                Vec3::new(-3.1, 3.25, 9.5),
                Vec3::new(-6., height(-6., 6.), 6.1),
            );
        }
        if r.hold == 15 {
            capture(&mut commands, &mut r, "melt-before.png".into());
        }
        if r.hold == 30 {
            let before = r.pool.stats().active;
            r.removed = r.pool.invalidate_surface(MELT_SURFACE);
            r.melted = true;
            assert_eq!(before - r.pool.stats().active, r.removed);
            assert!(r.removed > 0);
            *meshes.get_mut(r.ground.as_ref().unwrap()).unwrap() = terrain(true);
            *meshes.get_mut(r.mesh.as_ref().unwrap()).unwrap() = r.pool.mesh();
            r.revision = r.pool.revision();
        }
        if r.hold == 45 {
            capture(&mut commands, &mut r, "melt-after.png".into());
        }
        if r.hold == 65 {
            r.stage = 3;
            r.hold = 0;
        } else {
            r.hold += 1;
        }
        return;
    }
    if r.stage == 3 {
        if r.hold == 0 {
            aim(
                &mut q,
                cam,
                Vec3::new(7., 2.15, 10.6),
                Vec3::new(4.4, height(4.4, 8.), 8.),
            );
        }
        if r.hold == 15 {
            capture(&mut commands, &mut r, "tread-detail.png".into());
        }
        if r.hold == 35 {
            r.stage = 4;
            r.hold = 0;
        } else {
            r.hold += 1;
        }
        return;
    }
    if r.stage == 4
        && r.film
            .iter()
            .all(|p| p.metadata().is_ok_and(|m| m.len() > 0))
    {
        let s = r.pool.stats();
        let mut times = r.time.clone();
        times.sort_by(f64::total_cmp);
        let cpu95 = times[times.len() * 95 / 100];
        let cpu50 = times[times.len() / 2];
        assert!(
            r.pool
                .centers()
                .all(|(_, c)| support(c.position.x, c.position.z, r.melted).is_some())
        );
        let report = format!(
            "walk_accepted={} sprint_accepted={} air_before={} air_after={} melted_removed={}\nmax_stance_sole_center_error_m={:.4}\nfinal={s:?}\nframes={} CPU route update+mesh median_ms={cpu50:.4} p95_ms={cpu95:.4} (not GPU frame time)\n",
            r.walking,
            r.sprinting,
            r.air_before,
            r.air_after,
            r.removed,
            r.max_foot_error,
            r.film.len()
        );
        println!("{report}");
        std::fs::write(r.out.join("route-report.txt"), report).unwrap();
        exit.write(AppExit::Success);
    }
}
fn bench() {
    let mut pool = TrackPool::new(384).unwrap();
    let mut cursors: [TrackCursor; 6] = std::array::from_fn(|i| {
        TrackCursor::new(
            if i == 0 {
                0.56
            } else if i == 1 {
                0.82
            } else {
                0.265
            },
            1.5,
        )
        .unwrap()
    });
    let mut proj = |p: Vec3, _: Vec3| {
        Some(Contact {
            position: Vec3::new(p.x, 0., p.z),
            normal: Vec3::Y,
            surface: 1,
        })
    };
    let mut max_bytes = 0;
    let mut per = vec![];
    let mut rebuild = vec![];
    let mut old = pool.revision();
    let start = Instant::now();
    for i in 0..100_000 {
        let a = Instant::now();
        let actor = i % 6;
        let p = Vec3::new((i / 6) as f32 * 0.135, 0., actor as f32 * 1.2);
        cursors[actor].advance(
            proj(p, Vec3::Y),
            Vec3::X,
            true,
            if actor < 2 {
                MarkStyle::boot(actor == 0)
            } else {
                MarkStyle::tire(0.28)
            },
            &mut pool,
            &mut proj,
        );
        per.push(a.elapsed().as_secs_f64() * 1000.);
        if i % 100 == 0 {
            let s = pool.stats();
            assert!(s.active <= 384);
            max_bytes = max_bytes.max(s.retained_bytes);
        }
        if i % 25 == 0 && old != pool.revision() {
            let a = Instant::now();
            std::hint::black_box(pool.mesh());
            rebuild.push(a.elapsed().as_secs_f64() * 1000.);
            old = pool.revision();
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    per.sort_by(f64::total_cmp);
    rebuild.sort_by(f64::total_cmp);
    let s = pool.stats();
    assert_eq!(s.active, 384);
    assert_eq!(s.accepted - s.overwritten, 384);
    println!(
        "100000 updates elapsed={seconds:.3}s, CPU cursor+stamp p50={:.4}ms p95={:.4}ms, batch mesh build p50={:.4}ms p95={:.4}ms, max_retained_bytes={max_bytes}, final={s:?}",
        per[per.len() / 2],
        per[per.len() * 95 / 100],
        rebuild[rebuild.len() / 2],
        rebuild[rebuild.len() * 95 / 100]
    );
}
