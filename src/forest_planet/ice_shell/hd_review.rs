//! Read-only camera check of the selected HD bank. The fieldbook must open a
//! new Normal Solo session through its ordinary StartSolo intent. Never issue
//! a save, join, inventory, movement or heat command on this path.
use super::*;
use crate::{
    NativeSessionPlay, cozy_menu::FieldIntent, global_decor_stream::DecorId,
    global_object_frost::IceFrostAttachment, global_streaming_render::GlobalStreamingRenderSet,
    native_book::NativeBookController,
};

#[derive(Resource)]
struct Check {
    out: PathBuf,
    basis: LocalFrame,
    shot: usize,
    ticks: usize,
    ready: usize,
}
// A cut changes photography only. The actual observer, streaming and HD
// collider stay with the native Normal player at the spawn.
const VIEWS: &[Shot] = &[SHOTS[0], SHOTS[1], SHOTS[3], SHOTS[5], SHOTS[9]];

pub(super) fn install(app: &mut App, out: PathBuf) {
    let slot = std::env::var_os("FOREST_BOOK_NORMAL_SOLO_SLOT")
        .map(PathBuf::from)
        .expect("ice HD review requires a fresh, explicit private Solo slot");
    assert!(
        app.world().contains_resource::<NativeBookController>()
            && std::env::var("FOREST_FIELDBOOK_NORMAL_WORLD").as_deref() == Ok("1")
            && std::env::var("FOREST_OWNER_TREE_BANK").as_deref() == Ok("1")
            && std::env::var_os("FOREST_ICE_BENCH").is_none()
            && std::env::var_os("FOREST_ICE_THAW").is_none()
            && std::env::var_os("FOREST_ICE_FRAMES").is_none()
            && !slot.exists()
            && out.is_absolute()
            && !out.exists(),
        "ice HD review needs isolated fresh output and a clean Normal Solo session"
    );
    std::fs::create_dir_all(&out).expect("ice HD output");
    let world = app.world_mut();
    let home = world
        .resource::<WorldView>()
        .layout
        .villages()
        .iter()
        .find(|v| v.is_homebase)
        .unwrap();
    let basis = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
    let mut window = world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .unwrap();
    window.resolution = WindowResolution::new(1920, 1080).with_scale_factor_override(1.);
    window.visible = false;
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(Check {
            out,
            basis,
            shot: 0,
            ticks: 0,
            ready: 0,
        })
        .add_systems(Update, look.after(GlobalStreamingRenderSet))
        .add_systems(Last, photo);
}
fn look(
    check: Res<Check>,
    pilot: Res<Pilot>,
    mut camera: Single<(&mut Transform, &mut Projection), With<GlobalCamera>>,
) {
    let Some(s) = VIEWS.get(check.shot) else {
        return;
    };
    let local = |v| {
        pilot
            .frame
            .body_to_local(check.basis.local_to_body(DVec3::from_array(v)))
            .as_vec3()
    };
    *camera.0 = Transform::from_translation(local(s.eye)).looking_at(local(s.aim), Vec3::Y);
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = s.fov.to_radians();
    }
}
fn photo(
    mut commands: Commands,
    mut check: ResMut<Check>,
    mut intent: MessageWriter<FieldIntent>,
    play: Option<Res<NativeSessionPlay>>,
    pilot: Res<Pilot>,
    stream: Res<GlobalStreamRender>,
    bridge: Option<Res<GlobalDecorBridge>>,
    visuals: Option<Res<NativeObjectVisuals>>,
    shells: Query<&IceFrostAttachment>,
    mut exit: MessageWriter<AppExit>,
) {
    check.ticks += 1;
    if check.ticks == 12 {
        intent.write(FieldIntent::StartSolo);
    }
    assert!(
        check.ticks < 1700,
        "HD Normal Solo did not publish the scene"
    );
    let Some(s) = VIEWS.get(check.shot) else {
        if VIEWS
            .iter()
            .all(|v| check.out.join(format!("{}.png", v.name)).is_file())
        {
            println!("ICE_HD_DONE photos={}", VIEWS.len());
            exit.write(AppExit::Success);
        }
        return;
    };
    let (Some(play), Some(bridge), Some(visuals)) = (play, bridge, visuals) else {
        return;
    };
    let stats = stream.stats();
    let ready = play.snow_ready
        && play.object_scene_frame == Some(pilot.frame)
        && stream.observers_ready()
        && stats.staged_chunks == 0
        && stats.active_chunks == stats.desired_chunks
        && bridge.decor().pending_scenes() == 0
        && visuals.last_error.is_none();
    assert!(!play.fatal_visual && stats.total_errors == 0);
    if !ready {
        check.ready = 0;
        return;
    }
    check.ready += 1;
    if check.ready < 70 {
        return;
    }
    let selected = shells
        .iter()
        .find(|t| matches!(t.id,DecorId::Vegetation(v) if v.0==23199745))
        .expect("actual HD pine on current active scene");
    assert_eq!(selected.produced_frame, pilot.frame);
    println!(
        "ICE_HD_PHOTO {} current_frame=true id={:?} lod={:?} surfaces={} caps_roofs_icicles={:?}",
        s.name,
        selected.id,
        bridge.decor().presence(selected.id).unwrap().visible,
        shells.iter().count(),
        visuals.last_counts
    );
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(check.out.join(format!("{}.png", s.name))));
    check.ready = 0;
    check.shot += 1;
}
