//! E174 standalone native camera sweep and hysteresis verification (not game registration).
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    asset::AssetPlugin,
    camera::{PerspectiveProjection, Projection, RenderTarget},
    gltf::GltfAssetLabel,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{ExitCondition, WindowPlugin},
    winit::WinitPlugin,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};
use serde::Deserialize;
use std::{path::PathBuf, time::Duration};
const W: u32 = 900;
const H: u32 = 620;
const FOV: f32 = 0.80285145;
const SWEEP: usize = 88;
#[derive(Deserialize)]
struct Config {
    kind: String,
    span: f32,
    center: [f32; 3],
    stages: Vec<String>,
    switch_px: Vec<f32>,
    return_px: Vec<f32>,
    seat_world: Option<[f32; 16]>,
}
impl Config {
    fn valid(&self) -> bool {
        self.span.is_finite()
            && self.span > 0.0
            && self.stages.len() >= 2
            && self.switch_px.len() + 1 == self.stages.len()
            && self.return_px.len() == self.switch_px.len()
            && self
                .switch_px
                .iter()
                .zip(&self.return_px)
                .all(|(a, b)| a.is_finite() && b.is_finite() && *a > 0.0 && *b > *a)
            && self.switch_px.windows(2).all(|w| w[0] > w[1])
            && self.return_px.windows(2).all(|w| w[0] > w[1])
    }
}
/// Projected model-size policy (hysteresis; no gameplay distance assumptions).
fn choose(mut stage: usize, px: f32, down: &[f32], up: &[f32]) -> usize {
    while stage < down.len() && px < down[stage] {
        stage += 1;
    }
    while stage > 0 && px > up[stage - 1] {
        stage -= 1;
    }
    stage
}
#[derive(Component)]
struct Stage(usize);
#[derive(Component)]
struct ReviewCam;
#[derive(Component)]
struct DriverProof;
#[derive(Resource)]
struct Run {
    c: Config,
    out: PathBuf,
    roots: Vec<Entity>,
    driver: Option<Entity>,
    loaded: usize,
    warm: u32,
    ticks: u32,
    image: Option<Handle<Image>>,
    step: usize,
    hold: u32,
    stage: usize,
    compare: usize,
    sweep_start: bool,
    last_switch: usize,
    saved: Vec<PathBuf>,
    switches: usize,
    complete: bool,
    px: f32,
    cam_ok: bool,
}
fn main() -> AppExit {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        eprintln!("studio_e174 ASSET_ROOT VIEWER_TOML NEW_OUTPUT");
        return AppExit::error();
    }
    let root = std::fs::canonicalize(&args[0]).expect("Asset root");
    let config = std::fs::read_to_string(&args[1])
        .ok()
        .and_then(|s| toml::from_str::<Config>(&s).ok());
    let Some(c) = config.filter(Config::valid) else {
        eprintln!("Invalid viewer config");
        return AppExit::error();
    };
    let out = PathBuf::from(&args[2]);
    if out.exists() || std::fs::create_dir_all(&out).is_err() {
        eprintln!("New output directory required");
        return AppExit::error();
    }
    App::new()
        .insert_resource(Run {
            c,
            out,
            roots: vec![],
            driver: None,
            loaded: 0,
            warm: 0,
            ticks: 0,
            image: None,
            step: 0,
            hold: 0,
            stage: 0,
            compare: 0,
            sweep_start: false,
            last_switch: 0,
            saved: vec![],
            switches: 0,
            complete: false,
            px: 0.0,
            cam_ok: false,
        })
        .insert_resource(ClearColor(Color::srgb(0.52, 0.70, 0.82)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.78, 0.88, 1.0),
            brightness: 240.,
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
    let paths = r.c.stages.clone();
    for (i, p) in paths.into_iter().enumerate() {
        let e = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(p))),
                Stage(i),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Run>| s.loaded += 1)
            .id();
        r.roots.push(e);
    }
    if let Some(seat) = r.c.seat_world {
        let tf = Transform::from_matrix(Mat4::from_cols_array(&seat));
        let e = commands
            .spawn((
                WorldAssetRoot(
                    server.load(GltfAssetLabel::Scene(0).from_asset("qa/host_seated.glb")),
                ),
                DriverProof,
                tf,
                Visibility::Inherited,
            ))
            .observe(|_: On<WorldInstanceReady>, mut s: ResMut<Run>| s.loaded += 1)
            .id();
        r.driver = Some(e);
    }
    let mut image = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let h = images.add(image);
    let center = Vec3::from_array(r.c.center);
    let span = r.c.span;
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            near: 0.01,
            ..default()
        }),
        RenderTarget::Image(h.clone().into()),
        ReviewCam,
        Transform::from_translation(center + Vec3::new(1.0, 0.48, -1.7) * span)
            .looking_at(center, Vec3::Y),
    ));
    r.image = Some(h);
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(span * 320., span * 320.))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb(0.72, 0.80, 0.83),
            perceptual_roughness: 0.92,
            ..default()
        })),
        Transform::from_xyz(center.x, 0., center.z),
    ));
    for (pos, color, lux, shadows) in [
        (
            Vec3::new(-4., 6., -5.),
            Color::srgb(1., 0.92, 0.76),
            10000.,
            true,
        ),
        (
            Vec3::new(3., 4., 1.),
            Color::srgb(0.67, 0.84, 1.),
            1800.,
            false,
        ),
        (
            Vec3::new(1., 2., 6.),
            Color::srgb(0.93, 0.97, 1.),
            2200.,
            false,
        ),
    ] {
        commands.spawn((
            DirectionalLight {
                color,
                illuminance: lux,
                shadow_maps_enabled: shadows,
                ..default()
            },
            Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}
fn stage_visibility<'a>(
    stage: usize,
    mut query: impl Iterator<Item = (usize, Mut<'a, Visibility>)>,
) {
    for (i, mut v) in &mut query {
        *v = if i == stage {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
fn pose_at(c: &Config, projected_px: f32, angle: f32) -> Transform {
    let focal = H as f32 / (2. * (FOV * 0.5).tan());
    let dist = c.span * focal / projected_px;
    let center = Vec3::from_array(c.center);
    let angle = if c.kind == "vehicle" { -angle } else { angle };
    let direction = Vec3::new(angle.sin(), 0.33, -angle.cos()).normalize();
    Transform::from_translation(center + direction * dist).looking_at(center, Vec3::Y)
}
fn seat_anchors(
    root: Entity,
    children: &Query<&Children>,
    named: &Query<(&Name, &GlobalTransform)>,
    seats: &mut Vec<Mat4>,
) {
    if let Ok((name, tf)) = named.get(root) {
        if name.as_str() == "Seat_Driver" {
            seats.push(tf.to_matrix());
        }
    }
    if let Ok(cs) = children.get(root) {
        for c in cs.iter() {
            seat_anchors(c, children, named, seats);
        }
    }
}
fn matrix_delta(a: &[f32; 16], b: &[f32; 16]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0., f32::max)
}
fn verify_seat(
    r: &Run,
    children: &Query<&Children>,
    named: &Query<(&Name, &GlobalTransform)>,
    driver: &Query<&GlobalTransform, With<DriverProof>>,
) -> Result<f32, String> {
    let Some(expect) = r.c.seat_world else {
        return Ok(0.);
    };
    let mut err = 0.0_f32;
    for root in &r.roots {
        let mut seats = Vec::new();
        seat_anchors(*root, children, named, &mut seats);
        if seats.len() != 1 {
            return Err(format!("expected seat on every stage; got {}", seats.len()));
        }
        err = err.max(matrix_delta(&seats[0].to_cols_array(), &expect));
    }
    let tf = driver
        .get(r.driver.ok_or("driver proof missing")?)
        .map_err(|_| "driver not loaded")?;
    err = err.max(matrix_delta(&tf.to_matrix().to_cols_array(), &expect));
    if err > 0.00005 {
        Err(format!("root-relative seat/driver moved by {err}"))
    } else {
        Ok(err)
    }
}
fn save(r: &mut Run, commands: &mut Commands, name: String) {
    let p = r.out.join(name);
    commands
        .spawn(Screenshot::image(r.image.as_ref().unwrap().clone()))
        .observe(save_to_disk(p.clone()));
    r.saved.push(p);
}
fn review(
    mut commands: Commands,
    mut r: ResMut<Run>,
    mut stages: Query<(&Stage, &mut Visibility)>,
    mut camera: Query<&mut Transform, With<ReviewCam>>,
    children: Query<&Children>,
    named: Query<(&Name, &GlobalTransform)>,
    driver: Query<&GlobalTransform, With<DriverProof>>,
    mut exit: MessageWriter<AppExit>,
) {
    r.ticks += 1;
    if r.ticks > 1800 {
        eprintln!("E174 timeout loaded={} step={}", r.loaded, r.step);
        exit.write(AppExit::error());
        return;
    }
    if r.loaded != r.c.stages.len() + usize::from(r.driver.is_some()) {
        return;
    }
    r.warm += 1;
    if r.warm < 36 {
        return;
    }
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    let err = match verify_seat(&r, &children, &named, &driver) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("E174 seat proof failed: {e}");
            exit.write(AppExit::error());
            return;
        }
    };
    if !r.cam_ok {
        println!(
            "E174 native scenes ready={} seat_matrix_delta={err:e} actual_original_avatar={}",
            r.loaded,
            r.driver.is_some()
        );
        r.cam_ok = true;
    }
    if r.complete {
        if r.saved
            .iter()
            .all(|p| p.metadata().is_ok_and(|m| m.len() > 1024))
        {
            if r.switches != 2 * (r.c.stages.len() - 1) || r.stage != 0 {
                eprintln!("Missing hysteresis crossing: {}", r.switches);
                exit.write(AppExit::error());
                return;
            }
            println!(
                "E174_NATIVE_PASS {} switches={} images={} seat_error={err:e}",
                r.c.kind,
                r.switches,
                r.saved.len()
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    // Same camera for each stage, independently of actual switching: inspect defects up close.
    if r.compare < r.c.stages.len() {
        let i = r.compare;
        if r.hold == 0 {
            stage_visibility(i, stages.iter_mut().map(|(s, v)| (s.0, v)));
            *cam = pose_at(&r.c, 340., 0.62);
        }
        r.hold += 1;
        if r.hold >= 110 {
            save(&mut r, &mut commands, format!("compare-{i}.png"));
            r.compare += 1;
            r.hold = 0;
        }
        return;
    }
    let far = r.c.switch_px.last().copied().unwrap() * 0.54;
    let half = SWEEP / 2;
    let frac = if r.step <= half {
        r.step as f32 / half as f32
    } else {
        (SWEEP - r.step) as f32 / (SWEEP - half) as f32
    };
    let px = 360. * (far / 360.).powf(frac);
    if r.hold == 0 {
        if !r.sweep_start {
            r.stage = 0;
            r.sweep_start = true;
            println!("E174 sweep start");
        }
        let old = r.stage;
        let s = choose(old, px, &r.c.switch_px, &r.c.return_px);
        r.last_switch = if old != s {
            r.switches += 1;
            println!(
                "E174_SWITCH step={} from={old} to={s} projected_px={px:0.3} seat_error={err:e}",
                r.step
            );
            r.step
        } else {
            usize::MAX
        };
        r.stage = s;
        r.px = px;
        stage_visibility(s, stages.iter_mut().map(|(s, v)| (s.0, v)));
        let angle = 0.52 + 1.12 * frac;
        *cam = pose_at(&r.c, px, angle);
    }
    r.hold += 1;
    if r.hold >= 3 {
        if r.step % 3 == 0 || r.step == SWEEP || r.last_switch == r.step {
            let name = format!(
                "sweep-{:03}-lod{}-px{:03}.png",
                r.step,
                r.stage,
                r.px.round() as u32
            );
            save(&mut r, &mut commands, name);
        }
        if r.step == SWEEP {
            r.complete = true;
        } else {
            r.step += 1;
            r.hold = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_flicker_in_hysteresis_band() {
        let down = [180., 65.];
        let up = [225., 81.25];
        assert_eq!(choose(0, 200., &down, &up), 0);
        assert_eq!(choose(0, 179., &down, &up), 1);
        assert_eq!(choose(1, 200., &down, &up), 1);
        assert_eq!(choose(1, 226., &down, &up), 0);
        assert_eq!(choose(1, 64., &down, &up), 2);
        assert_eq!(choose(2, 70., &down, &up), 2);
        assert_eq!(choose(2, 82., &down, &up), 1);
    }
    #[test]
    fn exact_threshold_and_jump() {
        assert_eq!(choose(0, 180., &[180., 60.], &[225., 75.]), 0);
        assert_eq!(choose(0, 40., &[180., 60.], &[225., 75.]), 2);
        assert_eq!(choose(2, 300., &[180., 60.], &[225., 75.]), 0);
    }
}
