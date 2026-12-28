//! Life inside the log house: hearth fire, simmering soup and the resident cat.
//! Purely cosmetic and local. It attaches to every loaded homebase scene, never
//! owns gameplay state and is no contact blocker (no SceneContactTag).
//! Coordinates are the authored metres of `homebase_lod0.glb`, -Z is the entrance.
use bevy::{
    animation::AnimationPlayer,
    camera::visibility::NoFrustumCulling,
    gltf::{Gltf, GltfAssetLabel},
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::VertexAttributeValues,
    prelude::*,
    world_serialization::WorldAssetRoot,
};
use std::f32::consts::{PI, TAU};

const HOUSE: &str = "base/models/homebase_lod0.glb";
const CAT: &str = "forest/claude/tiere/katze_lod0.glb";
const BASKET: &str = "forest/claude/tiere/koerbchen_lod0.glb";
const FIRE_ATLAS: &str = "forest/claude/effekte/kaminfeuer.png";
const STEAM_ATLAS: &str = "forest/claude/effekte/dampf.png";
const FLOOR: f32 = 2.8;
const HEARTH: Vec3 = Vec3::new(0., 2.86, 4.28);
const POT: Vec3 = Vec3::new(-2.26, 3.90, 6.22);
const BED: Vec2 = Vec2::new(0.95, 3.02);
/// Nothing in here is visible beyond the doorway from this far away.
const AWAKE_M: f32 = 70.;
const FIRE_FPS: f32 = 16.;
const FIRE_FRAMES: usize = 24;
const STEAM_FRAMES: usize = 16;
const HEARTH_LUMENS: f32 = 42_000.;

pub struct HomebaseLifePlugin;
impl Plugin for HomebaseLifePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Day(Tour::new()))
            .add_systems(Update, (move_in, wake, burn, simmer, prowl).chain())
            .add_systems(
                PostUpdate,
                follow_house.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[derive(Resource)]
struct Day(Tour);
#[derive(Component)]
struct Inhabited;
/// Separate root, so the winter tint and thaw contact of the house stay out of it.
#[derive(Component)]
struct Life {
    house: Entity,
}
#[derive(Component)]
struct Clips {
    gltf: Handle<Gltf>,
    names: &'static [&'static str],
}
#[derive(Component)]
struct Playing(Vec<AnimationNodeIndex>);
#[derive(Component)]
struct Cat;
#[derive(Component)]
struct Flame {
    phase: f32,
    speed: f32,
    frames: Vec<Handle<Mesh>>,
}
#[derive(Component)]
struct Ember(f32);
#[derive(Component)]
struct FireGlow;
#[derive(Component)]
struct Steam {
    phase: f32,
    frames: Vec<Handle<Mesh>>,
}

/// One upright card per atlas cell, origin at the painted pivot.
fn cells(meshes: &mut Assets<Mesh>, columns: usize, rows: usize, pivot: f32) -> Vec<Handle<Mesh>> {
    (0..columns * rows)
        .map(|i| {
            let mut card = Mesh::from(Rectangle::new(1., 1.))
                .translated_by(Vec3::Y * (pivot - 0.5));
            if let Some(VertexAttributeValues::Float32x2(uvs)) =
                card.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for uv in uvs {
                    uv[0] = (uv[0] + (i % columns) as f32) / columns as f32;
                    uv[1] = (uv[1] + (i / columns) as f32) / rows as f32;
                }
            }
            meshes.add(card)
        })
        .collect()
}

fn move_in(
    mut commands: Commands,
    houses: Query<(Entity, &WorldAssetRoot, &Transform), Without<Inhabited>>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (house, scene, place) in &houses {
        let Some(path) = scene.0.path() else {
            continue;
        };
        if !path.path().to_string_lossy().replace('\\', "/").ends_with(HOUSE) {
            continue;
        }
        commands.entity(house).insert((
            Inhabited,
            Clips {
                gltf: assets.load(path.without_label().into_owned()),
                names: &["Leben"],
            },
        ));
        let mut painted = |atlas: &'static str, color: LinearRgba| {
            materials.add(StandardMaterial {
                base_color: color.into(),
                base_color_texture: Some(assets.load(atlas)),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        };
        let fire = painted(FIRE_ATLAS, LinearRgba::rgb(1.35, 1.2, 1.1));
        let steam = painted(STEAM_ATLAS, LinearRgba::new(1., 0.98, 0.95, 0.30));
        let spark = materials.add(StandardMaterial {
            base_color: LinearRgba::rgb(2.4, 1.1, 0.28).into(),
            unlit: true,
            ..default()
        });
        let fire_cells = cells(&mut meshes, 6, 4, 0.955);
        let steam_cells = cells(&mut meshes, 4, 4, 0.85);
        let dot = meshes.add(Sphere::new(1.).mesh().ico(1).unwrap());
        let model = |path: &'static str| {
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
        };
        let flat = (NotShadowCaster, NotShadowReceiver);
        commands
            .spawn((
                Name::new("Homebase life"),
                Life { house },
                *place,
                Visibility::Inherited,
            ))
            .with_children(|room| {
                // Three depths with different tempo, so no loop is ever seen.
                for (offset, size, phase, speed) in [
                    (Vec3::new(0.03, 0.02, 0.16), Vec2::new(1.12, 0.98), 0.35, 0.83),
                    (Vec3::ZERO, Vec2::new(-1.00, 0.90), 0., 1.),
                    (Vec3::new(-0.05, -0.01, -0.13), Vec2::new(0.74, 0.56), 0.62, 1.16),
                ] {
                    room.spawn((
                        Flame { phase, speed, frames: fire_cells.clone() },
                        Mesh3d(fire_cells[0].clone()),
                        MeshMaterial3d(fire.clone()),
                        Transform::from_translation(HEARTH + offset).with_scale(size.extend(1.)),
                        flat.clone(),
                    ));
                }
                for i in 0..9 {
                    room.spawn((
                        Ember(i as f32 * 0.618),
                        Mesh3d(dot.clone()),
                        MeshMaterial3d(spark.clone()),
                        Transform::from_scale(Vec3::ZERO),
                        flat.clone(),
                    ));
                }
                room.spawn((
                    FireGlow,
                    PointLight {
                        color: Color::srgb(1., 0.66, 0.36),
                        intensity: HEARTH_LUMENS,
                        range: 6.5,
                        radius: 0.2,
                        ..default()
                    },
                    Transform::from_translation(HEARTH + Vec3::new(0., 0.45, -0.55)),
                ));
                for i in 0..5 {
                    room.spawn((
                        Steam { phase: i as f32 / 5., frames: steam_cells.clone() },
                        Mesh3d(steam_cells[0].clone()),
                        MeshMaterial3d(steam.clone()),
                        Transform::from_translation(POT),
                        flat.clone(),
                    ));
                }
                room.spawn((
                    Name::new("Cat basket"),
                    model(BASKET),
                    Transform::from_xyz(BED.x, FLOOR, BED.y),
                ));
                room.spawn((
                    Name::new("Homebase cat"),
                    Cat,
                    Clips { gltf: assets.load(CAT), names: &CLIPS },
                    model(CAT),
                    Transform::from_xyz(BED.x, FLOOR, BED.y),
                ));
            });
    }
}

/// Scenes arrive asynchronously. Bind the clips once their players exist.
fn wake(
    mut commands: Commands,
    waiting: Query<(Entity, &Clips, Has<Cat>)>,
    children: Query<&Children>,
    names: Query<&Name>,
    meshes: Query<(), With<Mesh3d>>,
    mut players: Query<&mut AnimationPlayer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    for (root, clips, cat) in &waiting {
        let Some(gltf) = gltfs.get(&clips.gltf) else {
            continue;
        };
        let parts: Vec<Entity> = children.iter_descendants(root).collect();
        if !parts.iter().any(|e| players.contains(*e)) {
            continue;
        }
        let found: Option<Vec<_>> = clips
            .names
            .iter()
            .map(|n| gltf.named_animations.get(*n).cloned())
            .collect();
        commands.entity(root).remove::<Clips>();
        let Some(found) = found else {
            error!("HOMEBASE_LIFE missing clip, expected {:?}", clips.names);
            continue;
        };
        let (graph, nodes) = AnimationGraph::from_clips(found);
        let graph = graphs.add(graph);
        for e in parts {
            if let Ok(mut player) = players.get_mut(e) {
                for node in &nodes {
                    let active = player.play(*node);
                    if cat {
                        active.pause();
                    } else {
                        active.repeat();
                    }
                }
                commands
                    .entity(e)
                    .insert((AnimationGraphHandle(graph.clone()), Playing(nodes.clone())));
            }
            if cat && meshes.contains(e) {
                // The curled body leaves the bounds of its standing bind pose.
                commands.entity(e).insert(NoFrustumCulling);
            }
            // The painted fire replaces the solid preview flames of the model.
            if !cat && names.get(e).is_ok_and(|n| n.starts_with("Kaminfeuer_Flamme_")) {
                commands.entity(e).insert(Visibility::Hidden);
            }
        }
        info!("HOMEBASE_LIFE_READY {:?}", clips.names);
    }
}

fn follow_house(
    mut commands: Commands,
    mut lives: Query<(Entity, &Life, &mut Transform, &mut Visibility)>,
    houses: Query<&Transform, Without<Life>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
) {
    for (e, life, mut tr, mut visible) in &mut lives {
        let Ok(house) = houses.get(life.house) else {
            commands.entity(e).despawn();
            continue;
        };
        tr.set_if_neq(*house);
        let near = cameras
            .iter()
            .any(|c| c.translation().distance(house.translation) < AWAKE_M);
        visible.set_if_neq(if near {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Yaw that turns a card's +Z towards the camera, in house space.
fn facing(life: &Transform, camera: Vec3, at: Vec3) -> f32 {
    let d = life.rotation.inverse() * (camera - life.translation) - at;
    d.x.atan2(d.z)
}

/// Unsteady, but smooth and without any shared random state.
fn flicker(t: f32) -> f32 {
    1. + 0.10 * (t * 7.3).sin() + 0.07 * (t * 12.7 + 1.3).sin() + 0.05 * (t * 23.1 + 0.4).sin()
}

fn burn(
    time: Res<Time>,
    lives: Query<(&Life, &Transform, &InheritedVisibility)>,
    parents: Query<&ChildOf>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut flames: Query<(Entity, &Flame, &mut Mesh3d, &mut Transform), Without<Life>>,
    mut embers: Query<(&Ember, &mut Transform), (Without<Flame>, Without<Life>)>,
    mut glow: Query<
        (&mut PointLight, &mut Transform),
        (With<FireGlow>, Without<Ember>, Without<Flame>, Without<Life>),
    >,
) {
    if !lives.iter().any(|(_, _, seen)| seen.get()) {
        return;
    }
    let t = time.elapsed_secs_wrapped();
    let camera = cameras.iter().next().map(GlobalTransform::translation);
    for (e, flame, mut mesh, mut tr) in &mut flames {
        let frame = ((t * flame.speed * FIRE_FPS) + flame.phase * FIRE_FRAMES as f32) as usize;
        let next = &flame.frames[frame % FIRE_FRAMES];
        if mesh.0 != *next {
            mesh.0 = next.clone();
        }
        let life = parents.get(e).ok().and_then(|p| lives.get(p.parent()).ok());
        if let (Some(camera), Some((_, life, _))) = (camera, life) {
            // Turned towards the viewer, but never out through the brickwork.
            let yaw = facing(life, camera, tr.translation) - PI;
            let yaw = (yaw + PI).rem_euclid(TAU) - PI;
            tr.rotation = Quat::from_rotation_y(PI + yaw.clamp(-0.38, 0.38));
        }
    }
    for (ember, mut tr) in &mut embers {
        *tr = spark(t, ember.0);
    }
    for (mut light, mut tr) in &mut glow {
        light.intensity = HEARTH_LUMENS * flicker(t);
        tr.translation.x = HEARTH.x + 0.05 * (t * 5.1).sin();
    }
}

fn spark(t: f32, seed: f32) -> Transform {
    let clock = t / (1.5 + 0.9 * seed.fract()) + seed;
    let (life, turn) = (clock.fract(), clock.floor());
    let side = (turn * 12.9898 + seed * 78.233).sin();
    let drift = 0.05 * (life * 9. + seed * 6.).sin() * life;
    let at = Vec3::new(side * 0.26 * (1. - 0.4 * life) + drift, 0.12 + 0.82 * life, -0.10);
    Transform::from_translation(HEARTH + at)
        .with_scale(Vec3::splat(0.0065 * (1. - life) * (life * 12.).min(1.)))
}

fn simmer(
    time: Res<Time>,
    lives: Query<(&Transform, &InheritedVisibility), With<Life>>,
    parents: Query<&ChildOf>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut clouds: Query<(Entity, &Steam, &mut Mesh3d, &mut Transform), Without<Life>>,
) {
    let t = time.elapsed_secs_wrapped();
    let Some(camera) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (e, steam, mut mesh, mut tr) in &mut clouds {
        let Some((life, seen)) = parents.get(e).ok().and_then(|p| lives.get(p.parent()).ok())
        else {
            continue;
        };
        if !seen.get() {
            continue;
        }
        let clock = t / 3.4 + steam.phase;
        let (age, turn) = (clock.fract(), clock.floor());
        let next = &steam.frames[(age * STEAM_FRAMES as f32) as usize % STEAM_FRAMES];
        if mesh.0 != *next {
            mesh.0 = next.clone();
        }
        let side = ((turn + steam.phase * 7.) * 2.4).sin() * 0.07;
        let at = POT + Vec3::new(side + 0.05 * age * age, 0.34 * age - 0.02, 0.4 * side);
        let mirror = if (turn as i32) % 2 == 0 { 1. } else { -1. };
        let size = 0.20 + 0.22 * age;
        *tr = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(facing(life, camera, at)))
            .with_scale(Vec3::new(size * mirror, size, 1.));
    }
}

// ---------------------------------------------------------------------------
// The cat's day: a closed round through the house as a pure function of time.
// Same clock, same cat. A later co-op clock only has to replace `Time`.

const CLIPS: [&str; 5] = ["Gehen", "Stehen", "Sitzen", "Putzen", "Schlafen"];
/// Clip lengths and stride written by art/claude-cozy/tiere/katze.py.
const LENGTH: [f32; 5] = [0.84, 6., 12., 5.2, 4.4];
const STRIDE_M: f32 = 0.2581;
const WALK: usize = 0;
const SLEEP: usize = 4;
const TURN_RAD_S: f32 = 2.4;
/// Paws keep stepping while the cat turns on the spot.
const TURN_STEP_M: f32 = 0.11;

struct Stop {
    /// Way from the previous stop, ending at this one.
    way: &'static [(f32, f32)],
    /// Viewing direction, a point in the room.
    look: (f32, f32),
    acts: &'static [(usize, f32)],
}
const ROUND: &[Stop] = &[
    // In front of the fire
    Stop {
        way: &[(0.95, 3.02), (0.86, 2.50), (0.42, 2.38), (0.05, 2.72), (-0.05, 3.02)],
        look: (0., 4.3),
        acts: &[(2, 20.), (3, 10.4), (2, 6.)],
    },
    // On the kitchen rug, waiting for the soup
    Stop {
        way: &[
            (-0.05, 3.02), (-0.55, 2.86), (-1.15, 3.20), (-1.85, 3.32),
            (-2.32, 3.80), (-2.36, 4.60), (-2.20, 5.32),
        ],
        look: (-2.26, 6.22),
        acts: &[(1, 5.), (2, 18.)],
    },
    // Washing beside the round carpet
    Stop {
        way: &[(-2.20, 5.32), (-2.36, 4.60), (-2.28, 3.50), (-2.20, 2.20), (-2.12, 0.75)],
        look: (-1.2, -3.6),
        acts: &[(2, 5.), (3, 15.6)],
    },
    // Looking out of the open front door
    Stop {
        way: &[(-2.12, 0.75), (-2.22, -0.60), (-2.10, -2.10), (-1.20, -3.35), (0.10, -3.75)],
        look: (0.10, -9.),
        acts: &[(2, 24.)],
    },
    // Past the armchairs
    Stop {
        way: &[(0.10, -3.75), (1.20, -3.40), (2.08, -2.30), (2.40, -0.90), (3.05, 0.10), (3.60, 0.36)],
        look: (4.75, 0.36),
        acts: &[(1, 6.), (2, 9.)],
    },
    // Back into the basket
    Stop {
        way: &[(3.60, 0.36), (3.00, 1.05), (2.10, 1.75), (1.25, 2.10), (0.98, 2.50), (0.95, 3.02)],
        look: (0.35, 2.0),
        acts: &[(SLEEP, 80.)],
    },
];

struct Part {
    start: f32,
    seconds: f32,
    clip: usize,
    /// Metres of steps taken before this part, for a seamless gait.
    stepped: f32,
    steps: f32,
    motion: Motion,
}
enum Motion {
    Walk(Vec<Vec2>),
    Still { at: Vec2, from: f32, by: f32 },
}
struct Tour {
    parts: Vec<Part>,
    seconds: f32,
}
#[derive(Clone, Copy, Debug)]
struct Pose {
    at: Vec2,
    lift: f32,
    /// Rotation about +Y for a model that looks along -Z.
    yaw: f32,
    /// (clip, clip time, weight); weights add up to one.
    clips: [(usize, f32, f32); 2],
}
fn heading(d: Vec2) -> f32 {
    (-d.x).atan2(-d.y)
}
fn shortest(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
fn ease(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
/// Rounded way through all points, resampled to equal steps.
fn rounded(way: &[(f32, f32)]) -> Vec<Vec2> {
    let p: Vec<Vec2> = way.iter().map(|&(x, z)| Vec2::new(x, z)).collect();
    let get = |i: isize| p[i.clamp(0, p.len() as isize - 1) as usize];
    let mut fine = vec![p[0]];
    for i in 0..p.len() as isize - 1 {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for k in 1..=40 {
            let t = k as f32 / 40.;
            fine.push(
                0.5 * (2. * b
                    + (c - a) * t
                    + (2. * a - 5. * b + 4. * c - d) * t * t
                    + (3. * b - a - 3. * c + d) * t * t * t),
            );
        }
    }
    let total: f32 = fine.windows(2).map(|w| w[0].distance(w[1])).sum();
    let n = (total / 0.04).ceil() as usize;
    let (mut out, mut i, mut done) = (vec![fine[0]], 0, 0.);
    for k in 1..n {
        let want = total * k as f32 / n as f32;
        while done + fine[i].distance(fine[i + 1]) < want {
            done += fine[i].distance(fine[i + 1]);
            i += 1;
        }
        let l = fine[i].distance(fine[i + 1]);
        out.push(fine[i].lerp(fine[i + 1], (want - done) / l));
    }
    out.push(*fine.last().unwrap());
    out
}
/// Over the rim onto the cushion.
fn cushion(at: Vec2) -> f32 {
    let d = at.distance(BED);
    0.062 * (1. - ease((d - 0.16) / 0.26)) + 0.035 * (-((d - 0.27) / 0.08).powi(2)).exp()
}
impl Tour {
    fn new() -> Self {
        let ways: Vec<_> = ROUND.iter().map(|s| rounded(s.way)).collect();
        let speed = STRIDE_M / LENGTH[WALK];
        let (mut parts, mut clock, mut stepped) = (Vec::new(), 0., 0.);
        let mut push = |clip, seconds: f32, steps: f32, motion| {
            parts.push(Part { start: clock, seconds, clip, stepped, steps, motion });
            clock += seconds;
            stepped += steps;
        };
        let ends = |way: &Vec<Vec2>| {
            let n = way.len();
            (heading(way[3] - way[0]), heading(way[n - 1] - way[n - 4]))
        };
        for (i, stop) in ROUND.iter().enumerate() {
            let way = &ways[i];
            let length: f32 = way.windows(2).map(|w| w[0].distance(w[1])).sum();
            let at = *way.last().unwrap();
            let (_, arrive) = ends(way);
            let view = heading(Vec2::from(stop.look) - at);
            let (leave, _) = ends(&ways[(i + 1) % ways.len()]);
            push(WALK, length / speed, length, Motion::Walk(way.clone()));
            let by = shortest(view - arrive);
            push(
                WALK,
                by.abs() / TURN_RAD_S + 0.05,
                by.abs() * TURN_STEP_M,
                Motion::Still { at, from: arrive, by },
            );
            for &(clip, seconds) in stop.acts {
                push(clip, seconds, 0., Motion::Still { at, from: view, by: 0. });
            }
            let by = shortest(leave - view);
            push(
                WALK,
                by.abs() / TURN_RAD_S + 0.05,
                by.abs() * TURN_STEP_M,
                Motion::Still { at, from: view, by },
            );
        }
        Self { parts, seconds: clock }
    }
    fn pose(&self, t: f32) -> Pose {
        let t = t.rem_euclid(self.seconds);
        let i = self.parts.partition_point(|p| p.start <= t).saturating_sub(1);
        let part = &self.parts[i];
        let into = t - part.start;
        let u = (into / part.seconds).clamp(0., 1.);
        let (at, yaw) = match &part.motion {
            Motion::Walk(way) => {
                let on = |u: f32| {
                    let x = u.clamp(0., 1.) * (way.len() - 1) as f32;
                    let i = (x as usize).min(way.len() - 2);
                    way[i].lerp(way[i + 1], x - i as f32)
                };
                // Look a little ahead, but match the turns at both ends.
                let k = 3. / (way.len() - 1) as f32;
                let a = (u - k * 0.5).clamp(0., 1. - k);
                (on(u), heading(on(a + k) - on(a)))
            }
            Motion::Still { at, from, by } => (*at, from + by * ease(u)),
        };
        // Fade from the last different clip. Settling down to sleep takes longer.
        let mut before = i;
        let mut since = into;
        let n = self.parts.len();
        for _ in 0..n {
            let j = (before + n - 1) % n;
            before = j;
            if self.parts[j].clip != part.clip {
                break;
            }
            since += self.parts[j].seconds;
        }
        let last = &self.parts[before];
        let fade = if part.clip == SLEEP || last.clip == SLEEP { 1.5 } else { 0.55 };
        let w = ease(since / fade);
        let phase = |p: &Part, into: f32, u: f32| {
            let l = LENGTH[p.clip];
            if p.clip == WALK {
                ((p.stepped + p.steps * u) / STRIDE_M).fract() * l
            } else {
                into.rem_euclid(l)
            }
        };
        Pose {
            at,
            lift: cushion(at),
            yaw,
            clips: [
                (part.clip, phase(part, into, u), w),
                (last.clip, phase(last, last.seconds, 1.), 1. - w),
            ],
        }
    }
}

fn prowl(
    time: Res<Time>,
    day: Res<Day>,
    mut cats: Query<(Entity, &mut Transform, &InheritedVisibility), With<Cat>>,
    children: Query<&Children>,
    mut players: Query<(&Playing, &mut AnimationPlayer)>,
    mut offset: Local<Option<f32>>,
) {
    // Native review only: start the round at a given second.
    let offset = *offset.get_or_insert_with(|| {
        std::env::var("FOREST_CAT_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.)
    });
    let now = (time.elapsed_secs_f64() + offset as f64) % day.0.seconds as f64;
    for (cat, mut tr, seen) in &mut cats {
        if !seen.get() {
            continue;
        }
        let pose = day.0.pose(now as f32);
        tr.translation = Vec3::new(pose.at.x, FLOOR + pose.lift, pose.at.y);
        tr.rotation = Quat::from_rotation_y(pose.yaw);
        for e in children.iter_descendants(cat) {
            let Ok((nodes, mut player)) = players.get_mut(e) else {
                continue;
            };
            for (i, node) in nodes.0.iter().enumerate() {
                let Some(active) = player.animation_mut(*node) else {
                    continue;
                };
                let used = pose.clips.iter().find(|c| c.0 == i && c.2 > 0.);
                active.set_weight(used.map_or(0., |c| c.2));
                if let Some(c) = used {
                    active.set_seek_time(c.1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_round_is_closed_and_never_jumps() {
        let tour = Tour::new();
        for pair in ROUND.windows(2) {
            assert_eq!(pair[0].way.last(), pair[1].way.first());
        }
        assert_eq!(ROUND.last().unwrap().way.last(), ROUND[0].way.first());
        let (dt, walk) = (1. / 60., STRIDE_M / LENGTH[WALK]);
        let mut old = tour.pose(-dt);
        for i in 0..=(tour.seconds / dt) as usize + 2 {
            let new = tour.pose(i as f32 * dt);
            let t = i as f32 * dt;
            assert!(old.at.distance(new.at) < walk * dt * 1.6, "jump at {t}");
            assert!((old.lift - new.lift).abs() < 0.008, "hop at {t}");
            assert!(shortest(new.yaw - old.yaw).abs() < 0.16, "spin at {t}: {old:?} {new:?}");
            assert!((new.clips[0].2 + new.clips[1].2 - 1.).abs() < 1e-5);
            assert!(new.clips.iter().all(|c| (0. ..=LENGTH[c.0]).contains(&c.1)));
            old = new;
        }
    }

    #[test]
    fn a_new_clip_always_fades_in_from_the_previous_one() {
        let tour = Tour::new();
        let weight = |p: Pose, clip| {
            p.clips.iter().filter(|c| c.0 == clip).map(|c| c.2).sum::<f32>()
        };
        for i in 0..(tour.seconds * 60.) as usize {
            let (a, b) = (tour.pose(i as f32 / 60.), tour.pose((i + 1) as f32 / 60.));
            for clip in 0..CLIPS.len() {
                assert!((weight(a, clip) - weight(b, clip)).abs() < 0.06, "{i} {clip}");
            }
        }
    }

    #[test]
    fn sparks_stay_inside_the_hearth() {
        for i in 0..4000 {
            let s = spark(i as f32 * 0.05, (i % 9) as f32 * 0.618);
            let p = s.translation;
            assert!(p.x.abs() < 0.5 && p.y < 3.85 && (4.0..4.5).contains(&p.z), "{p}");
            assert!(s.scale.x >= 0.);
        }
    }
}
