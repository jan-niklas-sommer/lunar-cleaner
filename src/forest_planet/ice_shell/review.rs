//! Opt-in photo route in the actual seed-42 streamed, paired Solo world.
//! The observer follows each shot. No private save, networking or second camera.
use crate::{
    GlobalCamera, GlobalDecorBridge, GlobalGameplayRuntime, GlobalHudPanel, GlobalStreamRender,
    GlobeCrosshair, GlobePlay, NativeObjectVisuals, Pilot, SNOW_M, WorldView,
    global_object_frost::ConfirmedObjectFrostRead, movement_settings, native_foot_dispatch,
    pilot_control, preview_streaming_mesh::LocalFrame, tangent,
};
use bevy::{
    app::AppExit,
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{PresentMode, PrimaryWindow, WindowResolution},
    winit::WinitSettings,
};
use std::path::PathBuf;
#[path = "bench.rs"]
mod bench;
#[path = "hd_review.rs"]
mod hd_review;
#[path = "heat.rs"]
mod heat;
use heat::Phase;

// Camera marks in home village coordinates, in metres. Slots 1 (forester)
// and 3 (fisher), pine 23199745 and stone 23199753 are original placements.
#[derive(Clone, Copy)]
struct Shot {
    name: &'static str,
    eye: [f64; 3],
    aim: [f64; 3],
    fov: f32,
    edit: Option<heat::Edit>,
    state: Option<Phase>,
}

const fn shot(name: &'static str, eye: [f64; 3], aim: [f64; 3], fov: f32) -> Shot {
    Shot {
        name,
        eye,
        aim,
        fov,
        edit: None,
        state: None,
    }
}
impl Shot {
    fn file(self) -> String {
        let phase = self.edit.map(|e| e.phase).or(self.state);
        if let Some(state) = phase {
            format!("{}-{state:?}", self.name).to_ascii_lowercase()
        } else {
            self.name.to_string()
        }
    }
}
const SHOTS: &[Shot] = &[
    shot("grove", [-34.6, 4.22, -22.55], [-23.8, 4.38, -13.4], 48.),
    shot("pine", [-31.2, 3.8, -18.0], [-27.73, 4.67, -19.94], 61.),
    shot("bark", [-28.85, 3.56, -19.45], [-27.73, 3.61, -19.94], 43.),
    shot("bough", [-29.8, 4.64, -18.65], [-27.73, 4.7, -19.94], 37.),
    shot("rock", [-29.06, 2.41, -15.76], [-28.27, 2.16, -15.22], 41.),
    shot("cabin", [-1.3, 3.32, 7.68], [-13.4, 2.33, 7.36], 46.),
    shot("logs", [-9.35, 1.56, 9.78], [-13.396, 1.45, 7.356], 50.),
    shot("eaves", [-7.72, 2.1, 4.0], [-11.7, 2.33, 6.65], 39.),
    shot("facade", [-11.42, 1.92, 1.42], [-12.6, 1.37, 5.1], 41.),
    shot("distance", [4.2, 3.2, 1.9], [-13.396, 1.85, 7.356], 40.),
    shot("return", [-34.6, 4.22, -22.55], [-23.8, 4.38, -13.4], 48.),
];
#[derive(Resource)]
struct Route {
    out: PathBuf,
    basis: LocalFrame,
    index: usize,
    settled: usize,
    ticks: usize,
    placed: bool,
    shots: Vec<Shot>,
    fired: bool,
    wall: Option<heat::wall::Wall>,
    revisit: Option<heat::Revisit>,
    film: bool,
    dolly: bool,
    frame: usize,
}

const TRAVEL: usize = 151;
const RETREAT: usize = 25;
fn dolly_shot(index: usize) -> Shot {
    let t = (index as f64 / (TRAVEL - 1) as f64).clamp(0., 1.);
    let distance = 4.4 + 22. * t * t * (3. - 2. * t);
    shot(
        "dolly",
        [
            -27.731 - 0.859 * distance,
            3.95 + 0.07 * distance,
            -19.941 - 0.512 * distance,
        ],
        [-27.731, 4.66, -19.941],
        60.,
    )
}

pub(super) fn install(app: &mut App) {
    let Some(out) = std::env::var_os("FOREST_ICE_REVIEW").map(PathBuf::from) else {
        return;
    };
    if !app.world().contains_resource::<GlobePlay>() {
        return hd_review::install(app, out);
    }
    let world = app.world_mut();
    let play = world
        .get_resource::<GlobePlay>()
        .expect("ice review needs a disposable Solo world");
    assert!(
        play.economy.sandbox()
            && !world.contains_resource::<crate::fleet::Fleet>()
            && !world.contains_resource::<crate::GameplayProof>()
            && std::env::var_os("FOREST_VISUAL_PROFILE").is_some(),
        "ice review requires FOREST_SANDBOX=1 and FOREST_VISUAL_PROFILE without other proof modes"
    );
    let thaw = std::env::var("FOREST_ICE_THAW").ok();
    let film = std::env::var("FOREST_ICE_FRAMES").as_deref() == Ok("1");
    let dolly = film && thaw.is_none();
    assert!(
        !film || std::env::var_os("FOREST_ICE_BENCH").is_none(),
        "keep GPU timing separate from frame readback"
    );
    let view = world.resource::<WorldView>();
    let home = view
        .layout
        .villages()
        .iter()
        .find(|v| {
            if thaw.as_deref() == Some("trio") {
                v.id.0 == 13822
            } else {
                v.is_homebase
            }
        })
        .unwrap();
    let basis = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
    assert!(
        out.is_absolute() && !out.exists(),
        "use a new absolute output directory"
    );
    std::fs::create_dir_all(&out).expect("ice review output");
    let mut window = world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .unwrap();
    window.resolution = WindowResolution::new(1920, 1080).with_scale_factor_override(1.);
    window.present_mode = PresentMode::AutoNoVsync;
    window.visible = false;
    let shots = match thaw {
        Some(which) => heat::sequence(&which),
        None if dolly => vec![dolly_shot(0)],
        None => SHOTS.to_vec(),
    };
    // Keep the witness frames at the same simulation time with and without
    // PNG readback. A fast build can draw 20 frames before a 0.34 s retreat
    // has settled. The A/B timing route always uses the real wall clock.
    if film || std::env::var_os("FOREST_ICE_THAW").is_some() {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        ));
    }
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(Route {
            out,
            basis,
            shots,
            fired: false,
            wall: None,
            revisit: None,
            film,
            dolly,
            frame: 0,
            index: 0,
            settled: 0,
            ticks: 0,
            placed: false,
        })
        .add_systems(Update, place.before(pilot_control))
        .add_systems(Update, pose.after(native_foot_dispatch))
        .add_systems(Last, (heat::heat, capture).chain());
    bench::install(app);
}

fn place(mut r: ResMut<Route>, view: Res<WorldView>, mut play: ResMut<GlobePlay>) {
    if r.placed {
        return;
    }
    let Some(s) = r.shots.get(r.index).copied() else {
        return;
    };
    let eye = r.basis.local_to_body(DVec3::from_array(s.eye));
    let target = r.basis.local_to_body(DVec3::from_array(s.aim));
    let dir = eye.normalize();
    play.runtime = GlobalGameplayRuntime::new(
        &view.terrain,
        &view.support,
        dir,
        tangent(target - eye, dir),
        0.,
        movement_settings(),
        SNOW_M,
    )
    .expect("real review observer");
    play.object_scene_frame = None;
    r.placed = true;
}
fn pose(
    r: Res<Route>,
    pilot: Res<Pilot>,
    mut camera: Single<(&mut Transform, &mut Projection), With<GlobalCamera>>,
    mut hud: Query<&mut Visibility, Or<(With<GlobalHudPanel>, With<GlobeCrosshair>)>>,
) {
    for mut visibility in &mut hud {
        *visibility = Visibility::Hidden;
    }
    let Some(s) = r.shots.get(r.index).copied() else {
        return;
    };
    let local = |v| {
        pilot
            .frame
            .body_to_local(r.basis.local_to_body(DVec3::from_array(v)))
            .as_vec3()
    };
    let s = if r.dolly {
        dolly_shot(r.frame)
    } else if r.fired && r.wall.is_some() && heat::wall::FAR.contains(&r.settled) {
        shot("far-wall", [0.20, 4.0, -17.4], [-13.396, 1.52, 7.356], 22.)
    } else {
        s
    };
    *camera.0 = Transform::from_translation(local(s.eye)).looking_at(local(s.aim), Vec3::Y);
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = s.fov.to_radians();
    }
}
fn capture(
    mut commands: Commands,
    mut r: ResMut<Route>,
    play: Res<GlobePlay>,
    pilot: Res<Pilot>,
    stream: Res<GlobalStreamRender>,
    decor: Res<GlobalDecorBridge>,
    visuals: Res<NativeObjectVisuals>,
    ice: Query<(&crate::global_object_frost::IceFrostAttachment, &Mesh3d)>,
    meshes: Res<Assets<Mesh>>,
    mut exit: MessageWriter<AppExit>,
) {
    r.ticks += 1;
    let Some(s) = r.shots.get(r.index).copied() else {
        if r.ticks >= 16
            && r.shots
                .iter()
                .all(|s| r.out.join(format!("{}.png", s.file())).is_file())
        {
            println!("ICE_REVIEW_DONE photos={}", r.shots.len());
            exit.write(AppExit::Success);
        }
        assert!(r.ticks < 500, "screenshot readback");
        return;
    };
    let stats = stream.stats();
    assert!(
        r.ticks < 1000 && !play.fatal_visual && stats.total_errors == 0,
        "review {}: {} {:?} {:?}",
        s.name,
        play.status,
        visuals.last_error,
        stats.last_error
    );
    if r.ticks % 100 == 0 {
        println!(
            "ICE_REVIEW_WAIT {} {} {} {} {} {:?} {}",
            s.name,
            r.ticks,
            play.snow_ready,
            stream.observers_ready(),
            decor.decor().pending_scenes(),
            visuals.last_error,
            stats.staged_chunks
        );
    }
    if !r.placed
        || !stream.observers_ready()
        || !play.snow_ready
        || stats.staged_chunks != 0
        || stats.active_chunks != stats.desired_chunks
        || decor.decor().pending_scenes() != 0
        || play.object_scene_frame != Some(pilot.frame)
    {
        r.settled = 0;
        return;
    }
    r.settled += 1;
    if r.film && (r.fired || r.dolly && r.settled >= 80) {
        let count = if r.dolly { TRAVEL } else { RETREAT };
        if r.frame < count {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(r.out.join(format!(
                    "{}-{:03}.png",
                    s.file(),
                    r.frame
                ))));
            r.frame += 1;
            return;
        }
    }
    let hold = if r.index == 0 {
        80
    } else if r.fired {
        64
    } else {
        30
    };
    if r.settled < hold + bench::warmup() {
        return;
    }
    heat::Revisit::check(&mut r.revisit, &s.file(), &play, &decor, &ice, &meshes);
    println!(
        "ICE_PHOTO {} revision={} area={} wallet={} caps_roofs_icicles={:?} rebases={}",
        s.file(),
        play.object_marks.revision(),
        play.economy.area(),
        play.economy.balance(),
        visuals.last_counts,
        stats.total_rebases
    );
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(r.out.join(format!("{}.png", s.file()))));
    r.index += 1;
    r.ticks = 0;
    r.placed = false;
    r.settled = 0;
    r.fired = false;
    r.frame = 0;
}
