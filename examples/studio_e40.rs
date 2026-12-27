//! Runtime acceptance probe for E40. Writes three fixed-camera PNGs into a new directory.
//! cargo run --locked --example studio_e40 -- <new-directory>
#[allow(dead_code)]
#[path = "../src/models/registry.rs"]
mod registry;
mod world_origin {
    #[derive(bevy::prelude::Component)]
    pub struct MainCamera;
}
use bevy::{
    animation::graph::AnimationNodeIndex,
    app::{AppExit, ScheduleRunnerPlugin},
    asset::{AssetId, AssetPlugin, LoadState},
    camera::RenderTarget,
    gltf::GltfAssetLabel,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::WorldAssetRoot,
};
use registry::{ModelFallback, ModelReady, ModelSlot};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
const REF: &str = "models/registry/reference.glb";
const SEAT: &str = "models/registry/seat.glb";
const NEAR: &str = "models/transport/g_klasse.glb";
const FAR: &str = "models/transport/g_klasse_lod.glb";
const MISSING: &str = "models/registry/__E40_deliberately_absent__.glb";
#[derive(Component)]
struct GameplaySentinel(u16);
#[derive(Resource)]
struct Fixture {
    out: PathBuf,
    img: Handle<Image>,
    missing: Handle<bevy::world_serialization::WorldAsset>,
    slots: [Entity; 6],
    eye: Entity,
    graph: Handle<AnimationGraph>,
    node: AnimationNodeIndex,
    frame: u32,
    step: i32,
    old_mesh: Option<Vec<(AssetId<Mesh>, AssetId<StandardMaterial>)>>,
    near_anchors: BTreeMap<String, Vec3>,
    seen_fallback: bool,
    far_seen: bool,
    back_seen: bool,
    last_source: [String; 6],
    samples: u32,
}
fn main() -> AppExit {
    let out = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("a new output directory is required"),
    );
    std::fs::create_dir(&out).expect("output directory must be new");
    let asset_dir = std::env::current_dir()
        .unwrap()
        .join("assets")
        .to_string_lossy()
        .to_string();
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: asset_dir,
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
        .add_plugins((
            ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1. / 60.)),
            registry::RegistryPlugin,
        ))
        .insert_resource(ClearColor(Color::srgb(0.045, 0.065, 0.09)))
        .insert_resource(GlobalAmbientLight {
            brightness: 360.,
            ..default()
        })
        .add_systems(Startup, move |w: &mut World| setup(w, out.clone()))
        .add_systems(Last, check)
        .run()
}
fn setup(w: &mut World, out: PathBuf) {
    let mut img = Image::new_target_texture(640, 480, TextureFormat::Rgba8UnormSrgb, None);
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let img = w.resource_mut::<Assets<Image>>().add(img);
    w.spawn((
        Camera3d::default(),
        RenderTarget::Image(img.clone().into()),
        Transform::from_xyz(1.38, 1.10, -1.92).looking_at(Vec3::new(0., 0.46, -0.16), Vec3::Y),
    ));
    for (p, lux) in [
        (Vec3::new(4., 6., -4.), 12000.),
        (Vec3::new(-4., 2., -3.), 5000.),
        (Vec3::new(0., 3., 5.), 8500.),
    ] {
        w.spawn((
            DirectionalLight {
                illuminance: lux,
                ..default()
            },
            Transform::from_translation(p).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
    let configs = [
        ModelSlot::new("reference", REF),
        ModelSlot::new("twin", REF),
        ModelSlot::new("seat", SEAT),
        ModelSlot::new("vehicle", NEAR).with_lod(FAR, 10.),
        ModelSlot::new("missing", MISSING),
        ModelSlot::new("missing-lod", REF).with_lod(MISSING, 10.),
    ];
    let mesh = w
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(0.75, 0.35, 0.55));
    let mat = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.30, 0.15),
            ..default()
        });
    let slots = configs.map(|slot| {
        let i = match slot.key {
            "reference" => 0,
            "twin" => 1,
            "seat" => 2,
            "vehicle" => 3,
            "missing" => 4,
            _ => 5,
        };
        let root = w
            .spawn((
                slot,
                Transform::from_xyz(i as f32 * 15., 0., 0.),
                GameplaySentinel(380 + i),
            ))
            .id();
        w.spawn((
            ChildOf(root),
            ModelFallback,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(0., 0.175, 0.),
        ));
        root
    });
    let eye = w
        .spawn((world_origin::MainCamera, Transform::from_xyz(45., 0., 0.)))
        .id();
    let clip = w
        .resource::<AssetServer>()
        .load(GltfAssetLabel::Animation(0).from_asset(REF));
    let (graph, node) = AnimationGraph::from_clip(clip);
    let graph = w.resource_mut::<Assets<AnimationGraph>>().add(graph);
    let missing = w
        .resource::<AssetServer>()
        .load::<bevy::world_serialization::WorldAsset>(
            GltfAssetLabel::Scene(0).from_asset(MISSING),
        );
    w.insert_resource(Fixture {
        missing,
        out,
        img,
        slots,
        eye,
        graph,
        node,
        frame: 0,
        step: -1,
        old_mesh: None,
        near_anchors: BTreeMap::new(),
        seen_fallback: false,
        far_seen: false,
        back_seen: false,
        last_source: Default::default(),
        samples: 0,
    });
}
fn children(w: &World, e: Entity) -> Vec<Entity> {
    w.get::<Children>(e)
        .map(|c| c.iter().collect())
        .unwrap_or_default()
}
fn desc(w: &World, e: Entity) -> Vec<Entity> {
    let mut found = children(w, e);
    let mut next = 0;
    while next < found.len() {
        let n = found[next];
        found.extend(children(w, n));
        next += 1;
    }
    found
}
fn imported(w: &World, slot: Entity) -> Option<Entity> {
    let roots: Vec<_> = children(w, slot)
        .into_iter()
        .filter(|e| {
            w.get::<WorldAssetRoot>(*e).is_some()
                && w.get::<Visibility>(*e) != Some(&Visibility::Hidden)
        })
        .collect();
    assert!(roots.len() <= 1, "two visible imported surfaces");
    roots.first().copied()
}
fn source(w: &World, r: Entity) -> String {
    w.resource::<AssetServer>()
        .get_path(w.get::<WorldAssetRoot>(r).unwrap().0.id())
        .unwrap()
        .path()
        .to_string_lossy()
        .replace('\\', "/")
}
fn visible_meshes(w: &World, e: Entity) -> Vec<(AssetId<Mesh>, AssetId<StandardMaterial>)> {
    let mut ret = Vec::new();
    for x in desc(w, e) {
        if let (Some(m), Some(mat)) = (
            w.get::<Mesh3d>(x),
            w.get::<MeshMaterial3d<StandardMaterial>>(x),
        ) {
            assert!(
                w.get::<InheritedVisibility>(x).is_some_and(|v| v.get()),
                "non-visible imported mesh"
            );
            ret.push((m.0.id(), mat.0.id()));
        }
    }
    ret.sort();
    assert!(!ret.is_empty());
    ret
}
fn marks(w: &World, root: Entity) -> BTreeMap<String, Vec3> {
    let base = w.get::<GlobalTransform>(root).unwrap().affine().inverse();
    let mut ret = BTreeMap::new();
    for e in desc(w, root) {
        if let (Some(n), Some(t)) = (w.get::<Name>(e), w.get::<GlobalTransform>(e)) {
            if [
                "Ground",
                "Seat_Driver",
                "Seat_Helper",
                "Camera",
                "Nozzle",
                "Effect",
                "Grip_R",
                "Grip_L",
                "NozzlePivot",
            ]
            .contains(&n.as_str())
            {
                assert!(
                    ret.insert(n.to_string(), base.transform_point3(t.translation()))
                        .is_none(),
                    "duplicate anchor {}",
                    n
                );
            }
        }
    }
    ret
}
fn approx(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 2.0e-4, "anchor moved: {a:?} != {b:?}");
}
fn path_png(s: &Fixture, step: i32) -> PathBuf {
    s.out.join(format!("reference-{step:03}.png"))
}
fn capture(w: &mut World, s: &Fixture) {
    w.spawn(Screenshot::image(s.img.clone()))
        .observe(save_to_disk(path_png(s, s.step)));
}
fn set_time(w: &mut World, root: Entity, s: &Fixture, t: f32) {
    let mut count = 0;
    for e in desc(w, root) {
        if w.get::<AnimationPlayer>(e).is_some() {
            if w.get::<AnimationGraphHandle>(e).is_none() {
                w.entity_mut(e)
                    .insert(AnimationGraphHandle(s.graph.clone()));
            }
            let mut p = w.get_mut::<AnimationPlayer>(e).unwrap();
            p.play(s.node).pause().set_seek_time(t);
            count += 1;
        }
    }
    assert!(count > 0, "GLB had no native AnimationPlayer");
}
fn check(w: &mut World) {
    let mut s = w.remove_resource::<Fixture>().unwrap();
    s.frame += 1;
    assert!(
        s.frame < 1600,
        "E40 probe timed out stage {}, sources {:?}",
        s.step,
        s.last_source
    );
    let mut roots = [None; 6];
    for (i, slot) in s.slots.into_iter().enumerate() {
        approx(
            w.get::<GlobalTransform>(slot).unwrap().translation(),
            Vec3::X * (i as f32 * 15.),
        );
        assert_eq!(w.get::<GameplaySentinel>(slot).unwrap().0, 380 + i as u16);
        let fallback = children(w, slot)
            .into_iter()
            .find(|e| w.get::<ModelFallback>(*e).is_some())
            .unwrap();
        let fallback_visible = w.get::<InheritedVisibility>(fallback).unwrap().get();
        roots[i] = imported(w, slot);
        let mut visible_import_groups = 0;
        for g in children(w, slot) {
            if w.get::<WorldAssetRoot>(g).is_some()
                && desc(w, g).into_iter().any(|e| {
                    w.get::<Mesh3d>(e).is_some()
                        && w.get::<InheritedVisibility>(e).is_some_and(|v| v.get())
                })
            {
                visible_import_groups += 1;
            }
        }
        assert_eq!(
            visible_import_groups + usize::from(fallback_visible),
            1,
            "frame {} slot {i}: rendered mesh groups not exclusive",
            s.frame
        );
        assert_eq!(
            fallback_visible,
            roots[i].is_none(),
            "frame {} slot {i}: overlap or empty frame",
            s.frame
        );
        assert_eq!(
            roots[i].is_some(),
            w.get::<ModelReady>(slot).is_some(),
            "ModelReady mismatch"
        );
        if i == 0 && fallback_visible {
            s.seen_fallback = true;
        }
        let path = roots[i]
            .map(|r| source(w, r))
            .unwrap_or_else(|| "fallback".into());
        if s.last_source[i] != path {
            println!("frame {} slot {i} -> {path}", s.frame);
            s.last_source[i] = path;
        }
    }
    // A real failed asset load, not a synthetic error event.
    let failed = matches!(
        w.resource::<AssetServer>().load_state(s.missing.id()),
        LoadState::Failed(_)
    );
    if s.step < 0 {
        if roots[0].is_none()
            || roots[1].is_none()
            || roots[2].is_none()
            || roots[3].is_none()
            || roots[5].is_none()
            || !failed
            || s.frame < 28
        {
            w.insert_resource(s);
            return;
        }
        assert!(
            roots[4].is_none()
                && s.seen_fallback
                && s.last_source[5] == REF
                && s.last_source[3] == NEAR
        );
        let a = visible_meshes(w, roots[0].unwrap());
        assert_eq!(
            a,
            visible_meshes(w, roots[1].unwrap()),
            "instance handle multiset differs"
        );
        println!(
            "{} matched mesh/material pairs across two independently instantiated references",
            a.len()
        );
        let seat = marks(w, s.slots[2]);
        approx(seat["Seat_Driver"], Vec3::new(0., 0.68, 0.));
        approx(seat["Seat_Helper"], seat["Seat_Driver"]);
        approx(seat["Camera"], Vec3::new(0., 1.42, -0.08));
        s.old_mesh = Some(visible_meshes(w, roots[3].unwrap()));
        s.near_anchors = marks(w, s.slots[3]);
        for key in [
            "Ground",
            "Seat_Driver",
            "Seat_Helper",
            "Nozzle",
            "Effect",
            "Camera",
        ] {
            assert!(s.near_anchors.contains_key(key));
        }
        w.get_mut::<Transform>(s.eye).unwrap().translation.x = 64.;
        s.step = 0;
        set_time(w, roots[0].unwrap(), &s, 0.);
        w.insert_resource(s);
        return;
    }
    if s.last_source[3] == FAR {
        if !s.far_seen {
            assert_ne!(
                s.old_mesh.as_ref().unwrap(),
                &visible_meshes(w, roots[3].unwrap())
            );
            let lod = marks(w, s.slots[3]);
            assert_eq!(s.near_anchors.len(), lod.len());
            for (k, v) in &s.near_anchors {
                approx(*v, lod[k]);
            }
            s.far_seen = true;
        }
        w.get_mut::<Transform>(s.eye).unwrap().translation.x = 45.;
    } else if s.far_seen && s.last_source[3] == NEAR {
        assert_eq!(
            s.old_mesh.as_ref().unwrap(),
            &visible_meshes(w, roots[3].unwrap())
        );
        s.back_seen = true;
    }
    assert!(failed && roots[4].is_none() && s.last_source[5] == REF);
    // Previous Last set the paused clip sample. Verify the resulting Bevy transforms
    // after animation evaluation and transform/visibility propagation, not a manual pose.
    if s.step <= 120 {
        let t = s.step as f32 / 30.;
        let key = [0.0_f32, -25., 0., 25., 0.];
        let i = (t.floor() as usize).min(3);
        let angle = (key[i] + (key[i + 1] - key[i]) * (t - i as f32)).to_radians();
        let expected = Quat::from_rotation_x(angle);
        let r = roots[0].unwrap();
        let m = marks(w, s.slots[0]);
        let pivot = Vec3::new(0., 0.66, -0.31);
        approx(m["Ground"], Vec3::ZERO);
        approx(m["Grip_R"], Vec3::new(0., 0.88, 0.15));
        approx(m["Grip_L"], Vec3::new(-0.105, 0.88, 0.15));
        approx(m["NozzlePivot"], pivot);
        approx(m["Nozzle"], pivot + expected * Vec3::new(0., 0., -0.51));
        approx(m["Effect"], pivot + expected * Vec3::new(0., 0., -0.53));
        s.samples += 1;
        if [30, 60, 90].contains(&s.step) {
            capture(w, &s);
            println!(
                "clip {:0.2}s angle {:0.1} deg, nozzle {:?}",
                t,
                angle.to_degrees(),
                m["Nozzle"]
            );
        }
        s.step += 1;
        if s.step <= 120 {
            let next = s.step as f32 / 30.;
            set_time(w, r, &s, next);
        }
    } else if [30, 60, 90]
        .iter()
        .all(|i| path_png(&s, *i).metadata().is_ok_and(|m| m.len() > 1024))
        && s.back_seen
    {
        println!(
            "PASS: {} native animation samples; {} frames monitored; actual near/far/near, fallback and handles verified",
            s.samples, s.frame
        );
        w.write_message(AppExit::Success);
    }
    w.insert_resource(s);
}
