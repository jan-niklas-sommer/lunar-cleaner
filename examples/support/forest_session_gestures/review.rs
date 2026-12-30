//! Bounded, reproducible render of the real player GLBs for the two review entries.
use super::{
    joints::{Applied, Joints, Solved},
    motion,
};
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::RenderTarget,
    gltf::GltfAssetLabel,
    math::DVec3,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use motion::{Body, Move};
use std::{path::PathBuf, time::Duration};

#[derive(Component)]
struct Model(usize);
#[derive(Clone, Copy)]
struct Figure {
    root: Entity,
    joints: [Joints; 2],
    head: Entity,
}

#[derive(Clone, Copy)]
enum Angle {
    Side,
    Front,
    Aim,
    Contact,
    Ego,
    Guest,
    Oblique,
}
#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    angle: Angle,
    action: Option<Move>,
    t: f32,
}

#[derive(Resource)]
pub(super) struct Review {
    output: PathBuf,
    shots: Vec<Shot>,
    pair: [Body; 2],
    actors: [Option<Figure>; 2],
    gloves: [Option<Entity>; 4],
    camera: Entity,
    image: Handle<Image>,
    applied: Applied,
    next: usize,
    frames: u32,
    settle: u32,
    waiting: bool,
}
impl Review {
    pub(super) fn subject(&self) -> Option<&'static str> {
        self.shots.get(self.next).map(|p| p.name)
    }
    pub(super) fn aim(&self, w: &World) -> Option<(Vec2, f32, f32)> {
        let Move::Point(point) = self.shots.get(self.next)?.action? else {
            return None;
        };
        let camera = w.get::<Camera>(self.camera)?;
        let lens = w.get::<GlobalTransform>(self.camera)?;
        let local = (point - self.pair[0].foot).as_vec3();
        let screen = camera.world_to_viewport(lens, local).ok()?;
        let direction = lens.affine().inverse().transform_point3(local);
        Some((
            screen,
            local.distance(lens.translation().with_y(0.)),
            direction.x.atan2(-direction.z),
        ))
    }
}
fn subjects() -> [Body; 2] {
    [
        Body {
            foot: DVec3::Y * 2000.,
            heading: DVec3::NEG_Z,
        },
        Body {
            foot: DVec3::new(0., 2000.04, -0.87),
            heading: DVec3::Z,
        },
    ]
}
fn plan(clip: bool) -> Vec<Shot> {
    use Angle::*;
    let pair = subjects();
    let clap = Move::HighFive(motion::plan(pair).expect("reachable on the slope"));
    let point = Move::Point(pair[0].foot + DVec3::new(2., 0.15, -3.));
    let mut list = Vec::new();
    if clip {
        let text = std::fs::read_to_string("assets/balancing.toml").unwrap();
        let data = toml::from_str::<toml::Table>(&text).unwrap();
        for (name, angle, action, key) in [
            ("wave", Front, Move::Wave, "winken_s"),
            ("point", Aim, point, "zeigen_s"),
            ("five", Side, clap, "abklatschen_s"),
            ("ego", Ego, clap, "abklatschen_s"),
            ("cheer", Side, Move::Cheer, "jubel_s"),
            ("village", Side, Move::Village, "jubel_s"),
            ("find", Side, Move::Discovery, "jubel_s"),
        ] {
            let time = data["waldgesten"][key].as_float().unwrap();
            let frames = ((time * 24.).round() as usize).max(2);
            for n in 0..frames {
                list.push(Shot {
                    name,
                    angle,
                    action: Some(action),
                    t: n as f32 / (frames - 1) as f32,
                });
            }
        }
        return list;
    }
    for (name, angle, action, t) in [
        ("rest", Side, None, 0.),
        ("wave", Front, Some(Move::Wave), 0.38),
        ("point", Aim, Some(point), 0.52),
        ("lift", Side, Some(clap), 0.26),
        ("five", Side, Some(clap), 0.50),
        ("contact", Contact, Some(clap), 0.50),
        ("ego", Ego, Some(clap), 0.50),
        ("release", Side, Some(clap), 0.73),
        ("cheer", Side, Some(Move::Cheer), 0.33),
        ("village", Side, Some(Move::Village), 0.46),
        ("find", Side, Some(Move::Discovery), 0.50),
        ("clear", Side, None, 0.),
        ("selector", Side, None, 0.),
        ("first-wave", Ego, Some(Move::Wave), 0.38),
        (
            "first-point",
            Ego,
            Some(Move::Point(pair[0].foot + DVec3::new(0., 0.15, -3.))),
            0.52,
        ),
        ("first-cheer", Ego, Some(Move::Cheer), 0.33),
        ("first-find", Ego, Some(Move::Discovery), 0.50),
        ("first-village", Ego, Some(Move::Village), 0.46),
        ("guest-five", Guest, Some(clap), 0.50),
        ("oblique-five", Oblique, Some(clap), 0.50),
    ] {
        list.push(Shot {
            name,
            angle,
            action,
            t,
        });
    }
    list
}

pub(super) fn run(
    output: PathBuf,
    clip: bool,
    width: u32,
    height: u32,
    overlay: impl FnOnce(&mut App),
) -> AppExit {
    std::fs::create_dir_all(&output).unwrap();
    assert!(
        std::fs::read_dir(&output).unwrap().next().is_none(),
        "review directory is not empty"
    );
    let (mut app, camera, image) = stage(width, height);
    app.add_systems(Update, review);
    overlay(&mut app);
    let world = app.world_mut();
    world.insert_resource(Review {
        output,
        shots: plan(clip),
        pair: subjects(),
        actors: [None; 2],
        gloves: [None; 4],
        camera,
        image,
        applied: default(),
        next: 0,
        frames: 0,
        settle: 0,
        waiting: false,
    });
    let ground = world
        .resource_mut::<Assets<Mesh>>()
        .add(Plane3d::default().mesh().size(200., 200.));
    let snow = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.87, 0.97),
            perceptual_roughness: 0.87,
            ..default()
        });
    world.spawn((
        Mesh3d(ground),
        MeshMaterial3d(snow),
        Transform::from_rotation(Quat::from_rotation_x((0.04_f32 / 0.87).atan())),
    ));
    for (i, path) in [
        "host",
        "guest",
        "hand_r",
        "hand_l",
        "hand_r_gast",
        "hand_l_gast",
    ]
    .into_iter()
    .enumerate()
    {
        let handle = world
            .resource::<AssetServer>()
            .load(GltfAssetLabel::Scene(0).from_asset(format!("models/player/{path}.glb")));
        world
            .spawn((
                Model(i),
                WorldAssetRoot(handle),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .observe(loaded);
    }
    app.run()
}

pub(super) fn stage(width: u32, height: u32) -> (App, Entity, Handle<Image>) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: std::env::current_dir()
                    .unwrap()
                    .join("assets")
                    .to_string_lossy()
                    .into_owned(),
                ..default()
            })
            .set(bevy::render::RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(8)))
    .insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.82, 0.91, 1.),
        brightness: 550.,
        ..default()
    })
    .insert_resource(ClearColor(Color::srgb(0.62, 0.78, 0.88)));
    let world = app.world_mut();
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = world.resource_mut::<Assets<Image>>().add(image);
    let camera = world
        .spawn((
            Camera3d::default(),
            IsDefaultUiCamera,
            RenderTarget::Image(image.clone().into()),
            Transform::from_xyz(3., 1.4, 0.).looking_at(Vec3::Y, Vec3::Y),
        ))
        .id();
    for (i, (at, illuminance, color)) in [
        (Vec3::new(2., 4., -2.), 10500., Color::srgb(1., 0.89, 0.74)),
        (Vec3::new(-3., 3., 1.), 3500., Color::srgb(0.74, 0.85, 1.)),
        (Vec3::new(1., 0.7, 3.), 2200., Color::srgb(1., 0.96, 0.88)),
    ]
    .into_iter()
    .enumerate()
    {
        world.spawn((
            DirectionalLight {
                illuminance,
                color,
                shadow_maps_enabled: i == 0,
                ..default()
            },
            Transform::from_translation(at).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
    (app, camera, image)
}

fn loaded(
    ev: On<WorldInstanceReady>,
    roots: Query<&Model>,
    nodes: Query<&Name>,
    children: Query<&Children>,
    mut r: ResMut<Review>,
) {
    let root = ev.entity;
    let Ok(&Model(i)) = roots.get(root) else {
        return;
    };
    if i >= 2 {
        r.gloves[i - 2] = Some(root);
        return;
    }
    let find = |parent, name: &str| {
        children
            .iter_descendants(parent)
            .find(|&id| nodes.get(id).is_ok_and(|n| n.as_str() == name))
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let joints = ["R", "L"].map(|s| {
        let hand = find(root, &format!("Joint_Hand_{s}"));
        Joints {
            hand,
            shoulder: find(root, &format!("Joint_Shoulder_{s}")),
            elbow: find(root, &format!("Joint_Elbow_{s}")),
            fingers: std::array::from_fn(|j| {
                find(
                    hand,
                    &format!(
                        "Joint_Finger_{}{}",
                        j / 2 + 1,
                        if j % 2 == 1 { "_Tip" } else { "" }
                    ),
                )
            }),
        }
    });
    r.actors[i] = Some(Figure {
        root,
        joints,
        head: find(root, "Joint_Head"),
    });
}

fn show(w: &mut World, r: &mut Review, mut shot: Shot) {
    r.applied.restore(w);
    let observer = match shot.angle {
        Angle::Ego => Some(0),
        Angle::Guest => Some(1),
        _ => None,
    };
    let gloves = r.gloves.map(Option::unwrap);
    for root in gloves {
        w.entity_mut(root).insert(Visibility::Hidden);
    }
    let mut pair = r.pair;
    if matches!(shot.angle, Angle::Oblique) {
        pair[1].foot = DVec3::new(0., 1999.91, -0.82);
        pair[0].heading = DVec3::new(0.14, 0., -1.).normalize();
        pair[1].heading = DVec3::new(-0.10, 0., 1.).normalize();
        shot.action = Some(Move::HighFive(motion::plan(pair).expect("oblique reach")));
    }
    let duet = matches!(
        shot.action,
        Some(Move::Cheer | Move::Village | Move::Discovery)
    );
    if duet {
        // Leave both jackets and mittens their own space, as in play.
        if observer.is_some() {
            pair[1].foot = DVec3::new(0., 2000. + 0.04 * 2. / 0.87, -2.);
        } else {
            pair[1].foot = pair[0].foot - DVec3::X * 1.9;
            pair[0].heading = DVec3::new(-0.15, 0., -1.).normalize();
            pair[1].heading = DVec3::new(0.15, 0., -1.).normalize();
        }
    }
    for (i, figure) in r.actors.map(Option::unwrap).into_iter().enumerate() {
        let body = pair[i];
        let up = body.foot.normalize();
        let forward = body.heading.reject_from_normalized(up).normalize();
        let base = Transform::from_translation((body.foot - pair[0].foot).as_vec3())
            .looking_to(forward.as_vec3(), up.as_vec3());
        let ego = observer == Some(i);
        let visible = !(ego || i == 1 && matches!(shot.action, Some(Move::Point(_) | Move::Wave)));
        w.entity_mut(figure.root).insert((
            base,
            if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        ));
        let Some(kind) = shot.action else {
            continue;
        };
        if !visible && !ego {
            continue;
        }
        let pose = motion::sample(body, i, kind, shot.t).expect("valid pose");
        let p = Solved::from_pose(pose).expect("original joint reach");
        if ego {
            let gloves = [gloves[i * 2], gloves[i * 2 + 1]];
            for (glove, at) in gloves.into_iter().zip(p.grips(base)) {
                if let Some(at) = at {
                    w.entity_mut(glove).insert((at, Visibility::Inherited));
                }
            }
            r.applied.ego(w, gloves, p);
        } else if visible {
            r.applied.remote(w, figure.joints, figure.head, p);
        }
    }
    let (eye, target, fov) = match shot.angle {
        Angle::Side if duet => (
            Vec3::new(-0.84, 1.58, -3.35),
            Vec3::new(-0.95, 1.1, 0.),
            0.74,
        ),
        Angle::Side => (
            Vec3::new(3.45, 1.46, 0.42),
            Vec3::new(0., 1.12, (pair[1].foot.z * 0.5) as f32),
            0.72,
        ),
        Angle::Front => (Vec3::new(0.27, 1.60, -2.8), Vec3::new(0., 1.07, 0.), 0.86),
        Angle::Aim => (
            Vec3::new(2.2, 1.95, 2.45),
            Vec3::new(0.52, 1.04, -1.15),
            0.90,
        ),
        Angle::Contact => (
            Vec3::new(0.94, 1.82, -0.405),
            Vec3::new(0., 1.58, -0.435),
            0.62,
        ),
        Angle::Oblique => (
            Vec3::new(1.43, 1.77, -0.85),
            Vec3::new(0.13, 1.48, -0.41),
            0.75,
        ),
        Angle::Guest => {
            let eye = (pair[1].foot - pair[0].foot).as_vec3() + Vec3::Y * 1.68;
            (
                eye,
                eye + Vec3::new(0., -0.07, 1.),
                PerspectiveProjection::default().fov,
            )
        }
        Angle::Ego => {
            let eye = Vec3::Y * 1.68;
            let at = if let Some(Move::Point(point)) = shot.action {
                (point - r.pair[0].foot).as_vec3()
            } else {
                eye + Vec3::new(0., -0.07, -1.)
            };
            (eye, at, PerspectiveProjection::default().fov)
        }
    };
    w.entity_mut(r.camera).insert((
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
        Projection::Perspective(PerspectiveProjection {
            fov,
            near: 0.03,
            ..default()
        }),
    ));
}

fn review(w: &mut World) {
    w.resource_scope(|w, mut r: Mut<Review>| {
        r.frames += 1;
        if r.frames > 1200 + 12 * r.shots.len() as u32 {
            panic!("missing GLB or capture");
        }
        if r.waiting || r.actors.iter().any(Option::is_none) || r.gloves.contains(&None) {
            return;
        }
        if r.next == r.shots.len() {
            r.applied.restore(w);
            w.write_message(AppExit::Success);
            return;
        }
        let shot = r.shots[r.next];
        if r.settle == 0 {
            show(w, &mut r, shot);
        }
        r.settle += 1;
        if r.settle < if r.next == 0 { 24 } else { 3 } {
            return;
        }
        let path = r.output.join(if r.shots.len() > 32 {
            format!("{:04}.png", r.next)
        } else {
            format!("{:02}-{}.png", r.next, shot.name)
        });
        r.waiting = true;
        w.spawn(Screenshot::image(r.image.clone())).observe(
            move |event: On<ScreenshotCaptured>, mut r: ResMut<Review>| {
                let rgb = event.image.clone().try_into_dynamic().unwrap().to_rgb8();
                assert!(rgb.width() >= 1280 && rgb.height() >= 720);
                rgb.save(&path).unwrap();
                r.next += 1;
                r.settle = 0;
                r.waiting = false;
            },
        );
    });
}
