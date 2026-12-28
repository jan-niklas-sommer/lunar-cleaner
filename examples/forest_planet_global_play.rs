//! E244 global, walkable streaming preview; deliberately separate from the
//! local E247 gameplay/save prototype. No legacy worlds, no fake gameplay.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_masonry.rs"]
mod global_masonry;
#[path = "../src/forest_planet/global_material_review.rs"]
mod global_material_review;
#[path = "../src/forest_planet/global_materials.rs"]
mod global_materials;
#[path = "../src/forest_planet/global_streaming_render.rs"]
mod global_streaming_render;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_global_roads.rs"]
mod preview_global_roads;
#[path = "../src/forest_planet/preview_mips.rs"]
mod preview_mips;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    input::mouse::AccumulatedMouseMotion,
    math::{DQuat, DVec3, Mat3},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow},
};
use global_streaming_render::{
    GlobalStreamBudget, GlobalStreamMaterials, GlobalStreamRender, GlobalStreamingRenderPlugin,
    GlobalStreamingRenderSet,
};
use layout::{ForestLayout, ForestLayoutSettings, VegetationKind, VillageId};
use preview_global_layout::{PatchBasis, PatchBounds, project_patch};
use preview_streaming_mesh::LocalFrame;
use preview_world_support::{DoorOpening, WorldSupport};
use std::{path::PathBuf, sync::Arc};
use terrain::ForestTerrain;
const RADIUS: f64 = 2000.;
const DECOR_RADIUS: f64 = 140.; // local presentation budget, not game balance
const DECOR_RECENTER: f64 = 60.;
#[derive(Resource)]
struct WorldView {
    terrain: Arc<ForestTerrain>,
    layout: ForestLayout,
    support: WorldSupport,
    center: Option<DVec3>,
    entities: Vec<Entity>,
    villages: Vec<VillageId>,
    woody: Vec<DVec3>,
}
#[derive(Resource)]
struct Pilot {
    dir: DVec3,
    heading: DVec3,
    pitch: f64,
    captured: bool,
    frame: LocalFrame,
    distance: f64,
}
#[derive(Resource)]
struct ViewMaterials {
    step: Handle<StandardMaterial>,
}
#[derive(Component)]
struct GlobalCamera;
#[derive(Component)]
struct GlobalHud;
#[derive(Component)]
struct BodyPose {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
    scale: Vec3,
}
impl BodyPose {
    fn from_frame(frame: LocalFrame) -> Self {
        let o = frame.origin_body();
        Self {
            origin: o,
            x: frame.local_to_body(DVec3::X) - o,
            y: frame.local_to_body(DVec3::Y) - o,
            z: frame.local_to_body(DVec3::Z) - o,
            scale: Vec3::ONE,
        }
    }
    fn transform(&self, f: LocalFrame) -> Transform {
        let m = Mat3::from_cols(
            f.vector_to_local(self.x).as_vec3(),
            f.vector_to_local(self.y).as_vec3(),
            f.vector_to_local(self.z).as_vec3(),
        );
        Transform::from_translation(f.body_to_local(self.origin).as_vec3())
            .with_rotation(Quat::from_mat3(&m))
            .with_scale(self.scale)
    }
}
#[derive(Component)]
struct DoorArt(Vec<DoorOpening>);
#[derive(Component)]
struct Opened;
#[derive(Resource)]
struct GlobalProof {
    out: Option<PathBuf>,
    home: DVec3,
    route_end: DVec3,
    phase: u8,
    time0: f64,
    started: bool,
}
fn arc(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1., 1.).acos() * RADIUS
}
fn tangent(v: DVec3, up: DVec3) -> DVec3 {
    (v - up * v.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z))
}
fn step_dir(dir: DVec3, heading: DVec3, metres: f64) -> DVec3 {
    let a = metres / RADIUS;
    (dir * a.cos() + tangent(heading, dir) * a.sin()).normalize()
}
fn main() -> AppExit {
    let root = std::env::var("FOREST_ASSET_ROOT").unwrap_or_else(|_| {
        std::env::current_dir()
            .unwrap()
            .join("runtime-assets")
            .to_string_lossy()
            .into_owned()
    });
    let proof = std::env::var_os("FOREST_GLOBAL_PROOF").map(PathBuf::from);
    if let Some(p) = &proof {
        std::fs::create_dir_all(p).expect("proof folder");
    }
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout =
        ForestLayout::new(&terrain, ForestLayoutSettings::default()).expect("actual world layout");
    let home = *layout
        .villages()
        .iter()
        .find(|v| v.is_homebase)
        .expect("home anchor");
    let endpoint = layout
        .roads()
        .iter()
        .find_map(|r| {
            if r.from == home.node {
                Some(r.end)
            } else if r.to == home.node {
                Some(r.start)
            } else {
                None
            }
        })
        .expect("home-connected road");
    let start = step_dir(home.direction, tangent(endpoint, home.direction), 10.);
    let first = terrain.ground_position(start).unwrap();
    let frame = LocalFrame::from_radial(first, start).unwrap();
    App::new()
        .insert_resource(WorldView {
            terrain,
            layout,
            support: WorldSupport::default(),
            center: None,
            entities: Vec::new(),
            villages: Vec::new(),
            woody: Vec::new(),
        })
        .insert_resource(Pilot {
            dir: start,
            heading: tangent(home.direction, start),
            pitch: -0.07,
            captured: false,
            frame,
            distance: 0.,
        })
        .insert_resource(GlobalProof {
            out: proof,
            home: home.direction,
            route_end: endpoint,
            phase: 0,
            time0: 0.,
            started: false,
        })
        .insert_resource(ClearColor(Color::srgb(0.65, 0.79, 0.87)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.9, 0.95, 1.),
            brightness: 650.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet – Waldplanet / Kugel-Streamingprobe (E244)".into(),
                        resolution: (1280, 800).into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(GlobalStreamingRenderPlugin)
        .add_plugins((
            global_materials::GlobeMaterials,
            preview_mips::CozyTextureMipsPlugin,
        ))
        .add_plugins(global_material_review::MaterialReview)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                pilot_control,
                refresh_decor,
                rebase_decor,
                open_doors,
                proof_tick.run_if(not(resource_exists::<global_material_review::Route>)),
            )
                .chain()
                .before(GlobalStreamingRenderSet),
        )
        .run()
}
fn setup(
    mut commands: Commands,
    world: Res<WorldView>,
    pilot: Res<Pilot>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    // The streamer accepts a standard handle. GlobeMaterials installs the
    // shared extended material before extraction of every new earth mesh.
    let earth = Handle::default();
    let water = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.30,
        reflectance: 0.26,
        ..default()
    });
    let step = materials.add(global_masonry::stone(&assets));
    let mut stream = GlobalStreamRender::new(
        1,
        Arc::clone(&world.terrain),
        streaming::StreamingSettings::default(),
        pilot.frame,
        GlobalStreamMaterials { earth, water },
        GlobalStreamBudget::default(),
    )
    .expect("stream setup");
    stream.set_observers(&[pilot.dir]).unwrap();
    commands.insert_resource(stream);
    commands.insert_resource(ViewMaterials { step });
    commands.spawn((
        Camera3d::default(),
        GlobalCamera,
        Transform::from_xyz(0., 1.68, 0.).looking_to(
            pilot.frame.vector_to_local(pilot.heading).as_vec3(),
            Vec3::Y,
        ),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 12500.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.75, -0.55, 0.)),
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14.),
                left: px(14.),
                padding: UiRect::all(px(14.)),
                border_radius: BorderRadius::all(px(12.)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.99, 0.93, 0.76)),
        ))
        .with_children(|p| {
            p.spawn((
                GlobalHud,
                Text::new("WALDPLANET – Kugelprobe\nLädt tatsächliches Weltlayout …"),
                TextFont::from_font_size(20.).with_font(assets.load("fonts/FiraSans-Bold.ttf")),
                TextColor(Color::srgb(0.12, 0.28, 0.27)),
            ));
        });
}
fn pilot_control(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut pilot: ResMut<Pilot>,
    world: Res<WorldView>,
    proof: Res<GlobalProof>,
    mut stream: ResMut<GlobalStreamRender>,
    mut camera: Single<&mut Transform, With<GlobalCamera>>,
) {
    if proof.out.is_none() {
        if mouse.just_pressed(MouseButton::Left) {
            pilot.captured = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        }
        if keys.just_pressed(KeyCode::Escape) {
            pilot.captured = false;
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
        }
        if pilot.captured && stream.observers_ready() {
            let angle = -(motion.delta.x as f64) * 0.0025;
            let right = pilot.heading.cross(pilot.dir).normalize();
            pilot.heading = tangent(pilot.heading * angle.cos() + right * angle.sin(), pilot.dir);
            pilot.pitch = (pilot.pitch - motion.delta.y as f64 * 0.0025).clamp(-1.35, 1.35);
            let f =
                (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32) as f64;
            let r =
                (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32) as f64;
            let move_dir = pilot.heading * f + pilot.heading.cross(pilot.dir).normalize() * r;
            if move_dir.length_squared() > 0. {
                let speed = if keys.pressed(KeyCode::ShiftLeft) {
                    6.
                } else {
                    3.5
                };
                let metres = (speed * time.delta_secs_f64()).min(0.20);
                try_move(&world, &mut pilot, move_dir, metres);
            }
        }
    }
    let foot = world
        .support
        .walkable_ground(&world.terrain, pilot.dir)
        .or_else(|| world.terrain.ground_position(pilot.dir))
        .unwrap();
    pilot.frame = LocalFrame::from_radial(foot, pilot.dir).unwrap();
    stream.set_frame(pilot.frame);
    stream.set_observers(&[pilot.dir]).unwrap();
    let forward = pilot
        .frame
        .vector_to_local(pilot.heading * pilot.pitch.cos() + pilot.dir * pilot.pitch.sin())
        .as_vec3();
    **camera = Transform::from_xyz(0., 1.68, 0.).looking_to(forward, Vec3::Y);
}
fn try_move(world: &WorldView, pilot: &mut Pilot, heading: DVec3, metres: f64) -> bool {
    let next = step_dir(pilot.dir, heading, metres);
    let Some(foot) = world.support.walkable_ground(&world.terrain, next) else {
        return false;
    };
    let old = world
        .support
        .support_radius(&world.terrain, pilot.dir)
        .unwrap_or(RADIUS);
    if (foot.length() - old).abs() > 0.28 || world.woody.iter().any(|q| arc(*q, next) < 0.55) {
        return false;
    }
    pilot.heading = tangent(pilot.heading, next);
    pilot.dir = next;
    pilot.distance += metres;
    true
}
fn vegetation_stem(k: VegetationKind, id: u64) -> &'static str {
    match k {
        VegetationKind::Conifer => {
            if id % 2 == 0 {
                "conifers/pine_a"
            } else {
                "conifers/pine_b"
            }
        }
        VegetationKind::Broadleaf => "trees/broadleaf_canopy",
        VegetationKind::Birch => {
            if id % 2 == 0 {
                "trees/birch_a"
            } else {
                "trees/birch_b"
            }
        }
        VegetationKind::Understory => "shrub-flower/fern",
        VegetationKind::Deadwood => "rocks-deadwood/fallen_log",
        VegetationKind::Meadow => "groundcover/models/grass_a",
        VegetationKind::ShorePlant => "groundcover/models/coastal_reed",
    }
}
fn scene(assets: &AssetServer, path: String) -> WorldAssetRoot {
    global_material_review::trace(&path);
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}
// A radial base can leave the downhill blades in midair. Rotate the intact
// clump around its original anchor. Use the fixed sampler, never the active
// render LOD, so reloading the same patch cannot change its orientation.
fn groundcover_tilt(terrain: &ForestTerrain, kind: VegetationKind, dir: DVec3) -> DQuat {
    if matches!(kind, VegetationKind::Meadow | VegetationKind::ShorePlant) {
        let support = terrain.sample(dir).expect("vegetation support");
        DQuat::from_rotation_arc(support.direction, support.normal)
    } else {
        DQuat::IDENTITY
    }
}

#[test]
fn groundcover_fits_the_bank_without_leaning_the_trees() {
    let terrain = ForestTerrain::new(42, RADIUS).unwrap();
    for point in [
        DVec3::new(1446.9017256407262, -10.703113103643707, -1380.8840731273206),
        DVec3::new(1542.9490385231443, -279.4715503188915, -1241.6191172360504),
    ] {
        let dir = point.normalize();
        let normal = terrain.sample(dir).unwrap().normal;
        assert!(normal.distance(dir) > 0.05);
        for kind in [VegetationKind::ShorePlant, VegetationKind::Meadow] {
            let tilt = groundcover_tilt(&terrain, kind, dir);
            assert!((tilt * dir).distance(normal) < 1e-10);
            let root = tangent(DVec3::X, dir) * 0.075;
            assert!((tilt * root).dot(normal).abs() < 1e-10);
            assert!(((tilt * root).length() - root.length()).abs() < 1e-10);
        }
        assert_eq!(
            groundcover_tilt(&terrain, VegetationKind::Birch, dir),
            DQuat::IDENTITY
        );
    }
}

fn refresh_decor(
    mut commands: Commands,
    mut world: ResMut<WorldView>,
    pilot: Res<Pilot>,
    assets: Res<AssetServer>,
    materials: Res<ViewMaterials>,
    mut painter: global_materials::Painter,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if world
        .center
        .is_some_and(|c| arc(c, pilot.dir) < DECOR_RECENTER)
    {
        return;
    }
    let basis = PatchBasis::new(pilot.dir, RADIUS).unwrap();
    let local = project_patch(
        &world.layout,
        &world.terrain,
        basis,
        PatchBounds::symmetric(DECOR_RADIUS).unwrap(),
    )
    .expect("local layout from real sphere");
    painter.habitat(&local, &world.terrain);
    let mut support = WorldSupport::default();
    let mut ids = Vec::new();
    for village in &local.villages {
        let buildings = preview_world_placements::place_village(
            &world.layout,
            &world.terrain,
            village.anchor.id,
        )
        .expect("actual authored placements");
        support
            .load(&world.terrain, &buildings)
            .expect("same actual support");
        ids.push(village.anchor.id);
    }
    for e in world.entities.drain(..) {
        commands.entity(e).try_despawn();
    }
    let mut spawned = Vec::new();
    for b in support.buildings() {
        let pose = BodyPose {
            origin: b.frame.origin,
            x: b.frame.right,
            y: b.frame.up,
            z: b.frame.back,
            scale: Vec3::ONE,
        };
        let tr = pose.transform(pilot.frame);
        let stem = format!("forest/claude/{}", b.model);
        let root = commands
            .spawn((
                Name::new(format!("Global cabin {:?}", b.id)),
                scene(&assets, format!("{stem}_lod0.glb")),
                pose,
                tr,
                DoorArt(b.door_openings().collect()),
            ))
            .id();
        spawned.push(root);
        let frost = BodyPose {
            origin: b.frame.origin,
            x: b.frame.right,
            y: b.frame.up,
            z: b.frame.back,
            scale: Vec3::ONE,
        };
        spawned.push(
            commands
                .spawn((
                    Name::new("Authored winter shell"),
                    scene(&assets, format!("{stem}_frost_lod0.glb")),
                    frost,
                    tr,
                ))
                .id(),
        );
        for step in &b.approach {
            let a = step.bounds;
            let c = DVec3::new(
                (a[0] + a[1]) * 0.5,
                (a[2] + a[3]) * 0.5,
                (a[4] + a[5]) * 0.5,
            );
            let pp = BodyPose {
                origin: b.frame.to_body(c),
                x: b.frame.right,
                y: b.frame.up,
                z: b.frame.back,
                scale: Vec3::ONE,
            };
            let size = Vec3::new(
                (a[1] - a[0]) as f32,
                (a[3] - a[2]) as f32,
                (a[5] - a[4]) as f32,
            );
            let tr = pp.transform(pilot.frame);
            spawned.push(
                commands
                    .spawn((
                        Mesh3d(meshes.add(global_masonry::step_mesh(size, c.as_vec3()))),
                        MeshMaterial3d(materials.step.clone()),
                        pp,
                        tr,
                    ))
                    .id(),
            );
        }
    }
    world.woody.clear();
    let mut plants = local.vegetation.iter().collect::<Vec<_>>();
    let plant_count = plants.len().min(500);
    plants.sort_by(|a, b| {
        arc(a.anchor.direction, pilot.dir)
            .total_cmp(&arc(b.anchor.direction, pilot.dir))
            .then_with(|| a.anchor.id.0.cmp(&b.anchor.id.0))
    });
    for v in plants.into_iter().take(500) {
        let a = v.anchor;
        let is_tree = matches!(
            a.kind,
            VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch
        );
        if is_tree {
            world.woody.push(a.direction);
        }
        let dir = a.direction;
        let orient = LocalFrame::from_radial(a.ground_position, dir).unwrap();
        let mut pose = BodyPose::from_frame(orient);
        let (si, co) = a.yaw_radians.sin_cos();
        let x = pose.x * co - pose.z * si;
        let z = pose.x * si + pose.z * co;
        let tilt = groundcover_tilt(&world.terrain, a.kind, dir);
        pose.x = tilt * x;
        pose.y = tilt * pose.y;
        pose.z = tilt * z;
        pose.scale = Vec3::splat(a.scale_hint as f32);
        let distance = arc(dir, pilot.dir);
        let lod = if distance < 16. {
            0
        } else if distance < 45. {
            1
        } else {
            2
        };
        let path = format!(
            "forest/claude/nature/{}_lod{lod}.glb",
            vegetation_stem(a.kind, a.id.0)
        );
        let tr = pose.transform(pilot.frame);
        spawned.push(
            commands
                .spawn((
                    Name::new(format!("Native vegetation {}", a.id.0)),
                    scene(&assets, path),
                    pose,
                    tr,
                ))
                .id(),
        );
    }
    let frame = pilot.frame;
    if let Some(mut mesh) =
        preview_global_roads::road_mesh(&world.terrain, &world.layout, &local, frame)
    {
        let road = painter.road(&mut mesh, frame);
        let pose = BodyPose::from_frame(frame);
        let tr = pose.transform(frame);
        spawned.push(
            commands
                .spawn((
                    Name::new("Actual spherical fieldway corridors"),
                    bevy::light::NotShadowCaster,
                    Mesh3d(meshes.add(mesh)),
                    road,
                    pose,
                    tr,
                ))
                .id(),
        );
    }
    println!(
        "E244_NATIVE_DECOR villages={} homes_and_outbuildings={} vegetation={} roads={} source_cells={}",
        ids.len(),
        support.buildings().count(),
        plant_count,
        local.roads.len(),
        local.source_cells.len()
    );
    world.support = support;
    world.villages = ids;
    world.entities = spawned;
    world.center = Some(pilot.dir);
}
fn rebase_decor(
    pilot: Res<Pilot>,
    mut objects: Query<(&BodyPose, &mut Transform), Without<GlobalCamera>>,
) {
    for (pose, mut tr) in &mut objects {
        *tr = pose.transform(pilot.frame);
    }
}
fn open_doors(
    mut commands: Commands,
    roots: Query<(Entity, &DoorArt)>,
    children: Query<&Children>,
    mut doors: Query<(&Name, &mut Transform), Without<Opened>>,
) {
    for (root, art) in &roots {
        for e in children.iter_descendants(root) {
            let Ok((name, mut tr)) = doors.get_mut(e) else {
                continue;
            };
            if let Some(d) = art.0.iter().find(|d| d.name == name.as_str()) {
                tr.rotation = Quat::from_rotation_y(d.degrees.to_radians());
                commands.entity(e).insert(Opened);
            }
        }
    }
}
fn proof_tick(
    time: Res<Time>,
    mut proof: ResMut<GlobalProof>,
    mut pilot: ResMut<Pilot>,
    world: Res<WorldView>,
    stream: Res<GlobalStreamRender>,
    mut hud: Single<&mut Text, With<GlobalHud>>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    hud.0 = format!(
        "WALDPLANET – Kugelprobe\n{} sichtbare Siedlungen / 24 gesamt  |  {} Terrainchunks\nWASD / Maus, Shift • {:.1} m gelaufen\nE244 native Vorschau, noch keine E247-Spielabnahme",
        world.villages.len(),
        stream.active_count(),
        pilot.distance
    );
    let Some(out) = proof.out.clone() else { return };
    if !proof.started {
        proof.started = true;
        proof.time0 = time.elapsed_secs_f64();
    }
    let t = time.elapsed_secs_f64() - proof.time0;
    if proof.phase == 0
        && t > 15.
        && stream.active_count() > 20
        && world.support.buildings().count() > 0
    {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(out.join("01-world-village.png")));
        println!(
            "E244_GLOBAL_NATIVE_START active={} buildings={} camera_dir={:?}",
            stream.active_count(),
            world.support.buildings().count(),
            pilot.dir
        );
        proof.phase = 1;
    } else if proof.phase == 1 && t > 17. {
        let towards = tangent(proof.route_end, pilot.dir);
        pilot.heading = towards;
        if arc(pilot.dir, proof.route_end) > 0.5 && stream.observers_ready() {
            let distance = (6. * time.delta_secs_f64()).min(0.20);
            try_move(&world, &mut pilot, towards, distance);
        }
        if pilot.distance > 20. || t > 42. {
            proof.phase = 2;
        }
    } else if proof.phase == 2 && t > 45. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(out.join("02-world-road.png")));
        println!(
            "E244_GLOBAL_NATIVE_WALK distance_m={:.3} active={} staged={} camera_dir={:?}",
            pilot.distance,
            stream.active_count(),
            stream.staged_count(),
            pilot.dir
        );
        proof.phase = 3;
    } else if proof.phase == 3 && t > 48. {
        assert!(pilot.distance > 5. && stream.active_count() > 20);
        exit.write(AppExit::Success);
        proof.phase = 4;
    }
    if t > 70. && proof.phase < 4 {
        panic!("global native proof could not render/walk in time");
    }
}
