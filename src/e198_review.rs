//! Isolated E198 native *review* route. Uses ordinary Solo/F9/Escape, current
//! visible widget focus + synthetic Bevy keyboard events, and the actual OS
//! FileDragAndDrop message. No direct report-draft/pose/world state mutations,
//! no normal profiles, saves, real desktop events or report screenshot consent.
use crate::{
    economy::ledger::Ledger,
    input::{CameraMode, InputMode},
    menu::widgets::WidgetKey,
    net::sync::NetStatus,
    planet::ice::IceWorld,
    playtest_report::{self, ReportControl},
    session::{GameState, LocalPlayer, Players, Role, SnapshotEpoch, types::PlayerPose},
    studio::report::{
        ImageState, MetricGroup, ViewClass,
        ui::{ExtraAction, ReportAction, ReportActionTag, ReportPanel},
    },
    test_world::{self, Mode},
    ui::playtest_feedback::{
        Category, FILE_NAME, FeedbackError, FeedbackFile, FeedbackLocation, LocationSnapshot,
    },
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    app::AppExit,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::{ComputedNode, InteractionDisabled},
    window::{FileDragAndDrop, PrimaryWindow},
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};
const CASE: &str = "e198:feedback";
const SEED: u64 = 42;
const LEGACY_STEPS: &str = "E198 acceptance baseline: open the local report.";
const FEEDBACK: &str =
    "Observe the ice rim in the isolated review.\ninvite code: SYNTHETIC-E198-REDACT";
const SECRET: &str = "SYNTHETIC-E198-REDACT";
const SAFE_FEEDBACK: &str = "Observe the ice rim in the isolated review.";
const REDACTED: &str = "[Vertraulicher Inhalt entfernt]";
const MAX_REPORT_BYTES: u64 = 64 * 1024;
const MAX_AGE_S: f64 = 180.;
const MAX_STEP_S: f64 = 25.;
const TOL_M: f64 = 0.005;

pub(super) fn seed() -> Option<u64> {
    (std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok(CASE)
        && test_world::active().mode() == Mode::Review
        && test_world::active().root().is_some())
    .then_some(SEED)
}
#[derive(Clone, Copy, Debug)]
struct CameraWitness {
    entity: Entity,
    eye: DVec3,
    look: DVec3,
}
fn camera(world: &mut World) -> Option<CameraWitness> {
    let mut query = world.query_filtered::<(Entity, &GlobalTransform), With<MainCamera>>();
    let (entity, tr) = query.single(world).ok()?;
    let eye = world
        .get_resource::<WorldOrigin>()?
        .absolute(tr.translation());
    let look = tr.forward().as_dvec3().try_normalize()?;
    (eye.is_finite() && look.is_finite()).then_some(CameraWitness { entity, eye, look })
}
impl CameraWitness {
    fn unchanged(self, b: Self) -> bool {
        self.entity == b.entity
            && self.eye.distance(b.eye) < TOL_M
            && self.look.dot(b.look) > 1. - 1e-6
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct WorldWitness {
    pose: PlayerPose,
    epoch: u64,
    tick: u64,
    money: f64,
    earned: f64,
    completed: u32,
    removed_m3: f64,
}
fn world_witness(world: &World) -> Option<WorldWitness> {
    let local = world.resource::<LocalPlayer>().0;
    let p = world.resource::<Players>().get(local)?;
    if !p.connected || p.vehicle.is_some() {
        return None;
    }
    let v = world.resource::<IceWorld>().volume()?;
    let l = world.resource::<Ledger>();
    Some(WorldWitness {
        pose: p.pose,
        epoch: world.resource::<SnapshotEpoch>().0,
        tick: v.simulation_tick,
        money: l.money,
        earned: l.earned,
        completed: l.completed,
        removed_m3: v.removed_m3(),
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureStatus {
    Pending,
    Retry,
    Accepted,
    Failed,
}
#[derive(Resource)]
struct Review {
    profile: PathBuf,
    proof: PathBuf,
    final_png: PathBuf,
    stage: u8,
    from: Instant,
    since: Instant,
    frame: u32,
    release: Option<(KeyCode, Key)>,
    held: Option<(KeyCode, Key)>,
    armed: Option<(Entity, Instant)>,
    done: bool,
    capture: Option<(PathBuf, u8, CaptureStatus)>,
    accepted: usize,
    base_camera: Option<CameraWitness>,
    reported: Option<FeedbackLocation>,
    expected: Option<FeedbackLocation>,
    report_path: Option<PathBuf>,
    wrong_seed: Option<PathBuf>,
    wrong_profile: Option<PathBuf>,
    moved: Option<CameraWitness>,
    before_jump: Option<WorldWitness>,
    jump_distance_m: f64,
    returned_error_m: f64,
    baseline_verified: bool,
    legacy_path: Option<PathBuf>,
    checksum: Option<u64>,
}
impl Review {
    fn next(&mut self, stage: u8) {
        self.stage = stage;
        self.since = Instant::now();
        self.armed = None;
    }
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
}
fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && not_reparse(&m))
}
fn regular(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && not_reparse(&m))
}
fn not_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        true
    }
}
fn create_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
fn read_small(path: &Path) -> Option<Vec<u8>> {
    if !regular(path) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file() || !not_reparse(&m) || m.len() > MAX_REPORT_BYTES {
        return None;
    }
    let mut b = Vec::new();
    file.take(MAX_REPORT_BYTES + 1).read_to_end(&mut b).ok()?;
    (b.len() <= MAX_REPORT_BYTES as usize).then_some(b)
}
fn report_dirs(profile: &Path) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(profile).ok()? {
        let e = entry.ok()?;
        if e.file_name()
            .to_string_lossy()
            .starts_with("Eisplanet-Playtest-Bericht-")
        {
            let path = e.path();
            if !plain_dir(&path) {
                return None;
            }
            files.push(path);
        }
    }
    files.sort();
    Some(files)
}
fn names(dir: &Path) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for e in fs::read_dir(dir).ok()? {
        let e = e.ok()?;
        if !regular(&e.path()) {
            return None;
        }
        names.push(e.file_name().into_string().ok()?);
    }
    names.sort();
    Some(names)
}
fn report_path(profile: &Path, prior: Option<&Path>) -> Option<PathBuf> {
    let mut created = report_dirs(profile)?
        .into_iter()
        .filter(|p| prior.is_none_or(|old| p != old));
    let path = created.next()?;
    if created.next().is_some() {
        return None;
    }
    Some(path)
}
fn baseline_valid(path: &Path) -> bool {
    if names(path) != Some(vec!["report.html".to_owned(), "report.txt".to_owned()]) {
        return false;
    }
    let Some(txt) = read_small(&path.join("report.txt")) else {
        return false;
    };
    let Some(html) = read_small(&path.join("report.html")) else {
        return false;
    };
    let Ok(txt) = std::str::from_utf8(&txt) else {
        return false;
    };
    let Ok(html) = std::str::from_utf8(&html) else {
        return false;
    };
    txt.contains(LEGACY_STEPS)
        && html.contains(LEGACY_STEPS)
        && !txt.contains(FILE_NAME)
        && !html.contains(FILE_NAME)
        && txt.contains("Bild: nicht enthalten")
        && !html.contains("screenshot.png")
}
fn package_valid(path: &Path, expected: &FeedbackLocation) -> Option<(FeedbackLocation, Vec<u8>)> {
    if names(path)
        != Some(vec![
            FILE_NAME.to_owned(),
            "report.html".to_owned(),
            "report.txt".to_owned(),
        ])
    {
        return None;
    }
    let b = read_small(&path.join(FILE_NAME))?;
    let file = FeedbackFile::decode(&b).ok()?;
    let point = file.location()?.clone();
    if file.category() != Some(Category::Visual)
        || file.annotation().is_some()
        || file.free_text() != Some(format!("{SAFE_FEEDBACK}\n{REDACTED}").as_str())
        || point != *expected
    {
        return None;
    }
    for name in ["report.txt", "report.html"] {
        let data = read_small(&path.join(name))?;
        let raw = std::str::from_utf8(&data).ok()?;
        if !raw.contains(SAFE_FEEDBACK)
            || !raw.contains(REDACTED)
            || !raw.contains(FILE_NAME)
            || raw.contains(SECRET)
            || raw.contains("screenshot.png")
        {
            return None;
        }
    }
    if std::str::from_utf8(&b).ok()?.contains(SECRET) {
        return None;
    }
    Some((point, b))
}
fn wrong_file(
    proof: &Path,
    folder: &str,
    bytes: &[u8],
    key: &str,
    value: String,
) -> Option<PathBuf> {
    let mut t: toml::Value = toml::from_str(std::str::from_utf8(bytes).ok()?).ok()?;
    t.get_mut("location")?
        .as_table_mut()?
        .insert(key.to_owned(), toml::Value::String(value));
    let bytes = toml::to_string(&t).ok()?.into_bytes();
    FeedbackFile::decode(&bytes).ok()?;
    let dir = proof.join(folder);
    fs::create_dir(&dir).ok()?;
    let path = dir.join(FILE_NAME);
    create_new(&path, &bytes).ok()?;
    Some(path)
}
fn wrong_digest(s: &str) -> String {
    let mut v: Vec<_> = s.chars().collect();
    v[0] = if v[0] == '0' { '1' } else { '0' };
    v.into_iter().collect()
}
fn fresh(world: &World) -> bool {
    world.get_resource::<ReportPanel>().is_some_and(|p| {
        p.session.steps().is_empty()
            && p.session.supplement().is_none()
            && p.session.view().class == ViewClass::Sensitive
            && p.session.image_state() == ImageState::Blocked
            && p.capture_requests == 0
            && p.captures_accepted == 0
            && MetricGroup::ALL
                .iter()
                .all(|g| !p.session.selection().contains(*g))
            && p.extra.as_ref().is_some_and(|e| {
                !e.location_selected && e.selected_category.is_none() && e.safe_text.is_empty()
            })
    })
}
fn blocked(world: &World) -> bool {
    world.get_resource::<ReportPanel>().is_some_and(|p| {
        p.session.view().class == ViewClass::Sensitive
            && p.session.image_state() == ImageState::Blocked
            && p.capture_requests == 0
            && p.captures_accepted == 0
    })
}
fn native_key(
    world: &mut World,
    window: Entity,
    code: KeyCode,
    logical: Key,
    state: ButtonState,
    text: Option<&str>,
) {
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: logical,
        state,
        text: text.map(Into::into),
        repeat: false,
        window,
    });
}
fn press(
    world: &mut World,
    r: &mut Review,
    window: Entity,
    code: KeyCode,
    logical: Key,
    text: Option<&str>,
) {
    native_key(
        world,
        window,
        code,
        logical.clone(),
        ButtonState::Pressed,
        text,
    );
    r.release = Some((code, logical));
}
fn hold(world: &mut World, r: &mut Review, window: Entity, code: KeyCode, logical: Key) {
    native_key(
        world,
        window,
        code,
        logical.clone(),
        ButtonState::Pressed,
        None,
    );
    r.held = Some((code, logical));
}
fn unhold(world: &mut World, r: &mut Review, window: Entity) {
    if let Some((code, logical)) = r.held.take() {
        native_key(world, window, code, logical, ButtonState::Released, None);
    }
}
fn menu_entity(world: &mut World, key: &str) -> Option<Entity> {
    let mut q =
        world.query_filtered::<(Entity, &WidgetKey, &ComputedNode), Without<InteractionDisabled>>();
    q.iter(world)
        .find(|(_, k, n)| k.0 == key && n.size().x > 0. && n.size().y > 0.)
        .map(|(e, _, _)| e)
}
fn report_entity(world: &mut World, action: ReportAction) -> Option<Entity> {
    let mut q = world
        .query_filtered::<(Entity, &ReportActionTag, &ComputedNode), Without<InteractionDisabled>>(
        );
    q.iter(world)
        .find(|(_, k, n)| k.0 == action && n.size().x > 0. && n.size().y > 0.)
        .map(|(e, _, _)| e)
}
fn text_visible(world: &mut World, expected: &str) -> bool {
    let mut q = world.query::<(&Text, &ComputedNode)>();
    q.iter(world)
        .any(|(t, n)| t.0.contains(expected) && n.size().x > 0. && n.size().y > 0.)
}
fn activate(world: &mut World, r: &mut Review, w: Entity, e: Option<Entity>, next: u8) {
    let Some(e) = e else { return };
    if world.resource::<InputFocus>().get() != Some(e) || !r.armed.is_some_and(|(id, _)| id == e) {
        world
            .resource_mut::<InputFocus>()
            .set(e, FocusCause::Navigated);
        r.armed = Some((e, Instant::now()));
        return;
    }
    if r.armed
        .is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= 0.1)
    {
        press(world, r, w, KeyCode::Enter, Key::Enter, None);
        r.next(next);
    }
}
fn menu(world: &mut World, r: &mut Review, w: Entity, key: &str, next: u8) {
    let e = menu_entity(world, key);
    activate(world, r, w, e, next)
}
fn report(world: &mut World, r: &mut Review, w: Entity, action: ReportAction, next: u8) {
    let e = report_entity(world, action);
    activate(world, r, w, e, next)
}
fn extra(world: &mut World, r: &mut Review, w: Entity, action: ExtraAction, next: u8) {
    report(world, r, w, ReportAction::Extra(action), next)
}
fn dropped(world: &mut World, w: Entity, path: PathBuf) {
    world.write_message(FileDragAndDrop::DroppedFile {
        window: w,
        path_buf: path,
    });
}
fn still_camera(world: &mut World, r: &Review) -> bool {
    r.moved
        .zip(camera(world))
        .is_some_and(|(a, b)| a.unchanged(b))
}
fn inside_menu(world: &World) -> bool {
    *world.resource::<InputMode>() == InputMode::Menu
        && *world.resource::<CameraMode>() == CameraMode::Fly
}
fn status(world: &mut World, message: &str) -> bool {
    world
        .get_resource::<ReportPanel>()
        .is_some_and(|p| p.panel_status() == message)
        && text_visible(world, message)
}
fn cap_coverage(width: u32, height: u32, rgb: &[u8], paper_required: bool) -> bool {
    let (w, h) = (width as usize, height as usize);
    if w < 640 || h < 480 || w.checked_mul(h).and_then(|v| v.checked_mul(3)) != Some(rgb.len()) {
        return false;
    }
    let (mut count, mut lit, mut center, mut paper, mut dark) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for y in (0..h).step_by(3) {
        for x in (0..w).step_by(3) {
            let i = (y * w + x) * 3;
            let (r, g, b) = (
                i16::from(rgb[i]),
                i16::from(rgb[i + 1]),
                i16::from(rgb[i + 2]),
            );
            count += 1;
            lit += u64::from(r.max(g).max(b) >= 32);
            if x > w / 5 && x < w * 4 / 5 && y > h / 5 && y < h * 4 / 5 {
                center += 1;
                paper += u64::from(r >= 195 && g >= 170 && b >= 120 && r - g >= 3 && g - b >= 8);
                dark += u64::from(r.max(g).max(b) <= 120);
            }
        }
    }
    lit as f64 / count as f64 >= 0.12
        && (!paper_required
            || (paper as f64 / center as f64 >= 0.015 && dark as f64 / center as f64 >= 0.005))
}
fn capture(
    world: &mut World,
    r: &mut Review,
    filename: &str,
    paper: bool,
    final_frame: bool,
) -> bool {
    if r.age() < 0.45 {
        return false;
    }
    let path = if final_frame {
        r.final_png.clone()
    } else {
        r.proof.join(filename)
    };
    let attempt = match &r.capture {
        Some((p, a, s)) if p == &path => match s {
            CaptureStatus::Accepted => return regular(&path),
            CaptureStatus::Pending => return false,
            CaptureStatus::Failed => return false,
            CaptureStatus::Retry if *a < 3 => a + 1,
            _ => return false,
        },
        _ => 1,
    };
    if !absent(&path) {
        r.capture = Some((path, attempt, CaptureStatus::Failed));
        return false;
    }
    r.capture = Some((path.clone(), attempt, CaptureStatus::Pending));
    let expected = crate::review_ui::size();
    world.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut review: ResMut<Review>| {
            let Some((target, a, status)) = review.capture.as_mut() else {
                return;
            };
            if *target != path || *a != attempt || *status != CaptureStatus::Pending {
                return;
            }
            let Ok(img) = event.image.clone().try_into_dynamic() else {
                *status = CaptureStatus::Failed;
                return;
            };
            let rgb = img.to_rgb8();
            if (rgb.width(), rgb.height()) != expected
                || !cap_coverage(rgb.width(), rgb.height(), rgb.as_raw(), paper)
            {
                *status = CaptureStatus::Retry;
                return;
            }
            if !absent(&path) || rgb.save(&path).is_err() {
                *status = CaptureStatus::Failed;
                return;
            }
            *status = CaptureStatus::Accepted;
            review.accepted += 1;
            info!(
                "REVIEW E198 native capture accepted stage={} size={}x{}",
                review.stage,
                rgb.width(),
                rgb.height()
            );
        },
    );
    false
}
fn finish(world: &mut World, r: &mut Review, pass: bool, reason: &str) {
    r.done = true;
    let ok = pass
        && r.accepted == 5
        && r.baseline_verified
        && r.report_path.is_some()
        && r.checksum.is_some()
        && r.returned_error_m < TOL_M
        && r.jump_distance_m > 8.;
    let receipt = if ok { "e198.ok" } else { "e198.fail" };
    let build =
        playtest_report::build_id().map_or_else(|| "unknown".into(), |b| b.commit().to_owned());
    let body = format!(
        "status={}\nreason={reason}\nstage={}\nbuild={build}\nseed={SEED}\naccepted_screenshots={}\nlegacy_no_attachment={}\nreport_count={}\nreport_checksum={}\nwrong_seed_and_profile_denied={}\nmatching_coordinates_only_preview={}\ncancel_unchanged={}\ncamera_jump_m={:.8}\nreturned_error_m={:.8}\nworld_state_unchanged={}\n",
        if ok { "pass" } else { "fail" },
        r.stage,
        r.accepted,
        r.baseline_verified,
        report_dirs(&r.profile).map_or(0, |d| d.len()),
        r.checksum.map_or("none".into(), |v| format!("{v:016x}")),
        r.stage >= 38,
        r.stage >= 41,
        r.stage >= 44,
        r.jump_distance_m,
        r.returned_error_m,
        r.stage >= 48
    );
    let written = create_new(&r.proof.join(receipt), body.as_bytes()).is_ok();
    info!(
        "REVIEW E198 {} stage={} reason={reason}",
        if ok && written { "PASS" } else { "FAIL" },
        r.stage
    );
    world.write_message(if ok && written {
        AppExit::Success
    } else {
        AppExit::error()
    });
}

fn frame(world: &mut World) {
    world.resource_scope(|world, mut r: Mut<Review>| {
        if r.done {
            return;
        }
        r.frame += 1;
        let mut q = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let Ok(w) = q.single(world) else { return };
        if r.from.elapsed().as_secs_f64() > MAX_AGE_S
            || r.age() > MAX_STEP_S
            || r.frame > 15000
            || r.capture.as_ref().is_some_and(|(_, a, s)| {
                *s == CaptureStatus::Failed || (*s == CaptureStatus::Retry && *a >= 3)
            })
        {
            unhold(world, &mut r, w);
            finish(world, &mut r, false, "condition/capture timeout or failed");
            return;
        }
        if let Some((code, key)) = r.release.take() {
            native_key(world, w, code, key, ButtonState::Released, None);
            return;
        }
        let ctx = test_world::for_world(world);
        if ctx.mode() != Mode::Review
            || ctx.data_root() != Some(r.profile.as_path())
            || *world.resource::<Role>() != Role::Solo
            || *world.resource::<NetStatus>() != NetStatus::Offline
        {
            finish(world, &mut r, false, "left isolated offline Solo");
            return;
        }
        let game = *world.resource::<State<GameState>>().get();
        let mode = *world.resource::<InputMode>();
        let camera_mode = *world.resource::<CameraMode>();
        if r.stage >= 2 && game != GameState::Playing {
            finish(world, &mut r, false, "left actual playing review round");
            return;
        }
        let count = report_dirs(&r.profile).map(|d| d.len());
        if count.is_none() {
            finish(world, &mut r, false, "unexpected report directory");
            return;
        }
        match r.stage {
            0 if game == GameState::Menu && mode == InputMode::Menu && count == Some(0) => {
                let next={let mut q=world.query::<(Entity,&WidgetKey)>();crate::review_ui::next_solo_route(q.iter(world))};
                if let Some((_,key,terminal))=next{menu(world,&mut r,w,key,if terminal{1}else{0});}
            }
            1 if game == GameState::Playing
                && mode == InputMode::Play
                && world
                    .get_resource::<IceWorld>()
                    .and_then(|i| i.volume())
                    .is_some_and(|v| v.profile.seed.0 == SEED)
                && camera(world).is_some() =>
            {
                press(world, &mut r, w, KeyCode::F9, Key::F9, None);
                r.next(2);
            }
            2 if camera_mode == CameraMode::Fly && mode == InputMode::Play => {
                if let Some(c) = camera(world) {
                    r.base_camera = Some(c);
                    hold(world, &mut r, w, KeyCode::Space, Key::Character(" ".into()));
                    r.next(3);
                }
            }
            3 if r
                .base_camera
                .zip(camera(world))
                .is_some_and(|(a, b)| b.eye.length() - a.eye.length() > 10.) =>
            {
                unhold(world, &mut r, w);
                r.next(4);
            }
            4 if r.age() > 0.15 => {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(5);
            }
            5 if inside_menu(world) => menu(world, &mut r, w, "menu:Report", 6),
            6 if fresh(world) && count == Some(0) => {
                report(world, &mut r, w, ReportAction::Edit, 7)
            }
            7 if world.resource::<ReportPanel>().editing() => {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(LEGACY_STEPS),
                );
                r.next(8);
            }
            8 if world.resource::<ReportPanel>().session.steps().text() == LEGACY_STEPS => {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(9);
            }
            9 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| !p.editing()) =>
            {
                report(world, &mut r, w, ReportAction::Review, 10)
            }
            10 if blocked(world)
                && world.resource::<ReportPanel>().session.reviewing()
                && count == Some(0) =>
            {
                report(world, &mut r, w, ReportAction::ConfirmExport, 11)
            }
            11 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && count == Some(1) =>
            {
                if let Some(path) = report_path(&r.profile, None)
                    && baseline_valid(&path)
                {
                    r.legacy_path = Some(path);
                    r.baseline_verified = true;
                    r.next(12);
                } else {
                    finish(
                        world,
                        &mut r,
                        false,
                        "legacy report had implicit attachment or invalid bytes",
                    );
                }
            }
            12 if inside_menu(world) => menu(world, &mut r, w, "menu:Report", 13),
            13 if fresh(world) && count == Some(1) => {
                extra(world, &mut r, w, ExtraAction::Open, 14)
            }
            14 if text_visible(world, "Freiwilliger Fundort / Feedback") => {
                extra(world, &mut r, w, ExtraAction::Category(0), 15)
            }
            15 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.selected_category == Some(0)) =>
            {
                extra(world, &mut r, w, ExtraAction::EditText, 16)
            }
            16 if world.resource::<ReportPanel>().editing() => {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(FEEDBACK),
                );
                r.next(17);
            }
            17 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.safe_text == format!("{SAFE_FEEDBACK}\n{REDACTED}")) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(18);
            }
            18 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| !e.location_selected)
                && !world.resource::<ReportPanel>().editing() =>
            {
                if r.expected.is_none() {
                    r.expected = LocationSnapshot::from_world(world)
                        .ok()
                        .map(|x| x.location().clone());
                }
                if r.expected.is_some() {
                    extra(world, &mut r, w, ExtraAction::Location, 19);
                }
            }
            19 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.location_selected)
                && blocked(world)
                && count == Some(1) =>
            {
                report(world, &mut r, w, ReportAction::Review, 20)
            }
            20 if world.resource::<ReportPanel>().session.reviewing()
                && text_visible(world, "Freiwilliger Fundort / Feedback")
                && text_visible(world, "Absolute Kamera (m)")
                && text_visible(world, SAFE_FEEDBACK)
                && !text_visible(world, SECRET)
                && count == Some(1) =>
            {
                if capture(world, &mut r, "feedback-preview.png", true, false) {
                    r.next(21);
                }
            }
            21 => report(world, &mut r, w, ReportAction::ConfirmExport, 22),
            22 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && count == Some(2) =>
            {
                let Some(path) = report_path(&r.profile, r.legacy_path.as_deref()) else {
                    finish(world, &mut r, false, "second report path missing");
                    return;
                };
                let Some((point, b)) = r.expected.as_ref().and_then(|x| package_valid(&path, x))
                else {
                    finish(
                        world,
                        &mut r,
                        false,
                        "E198 exact local package or selected location invalid",
                    );
                    return;
                };
                r.checksum = Some(crate::save::depth::checksum(&b));
                r.wrong_seed = wrong_file(
                    &r.proof,
                    "wrong-seed",
                    &b,
                    "seed_hex",
                    format!("{:016x}", point.seed().0.wrapping_add(1)),
                );
                r.wrong_profile = wrong_file(
                    &r.proof,
                    "wrong-profile",
                    &b,
                    "profile_postcard_fnv1a64",
                    wrong_digest(point.profile_fingerprint()),
                );
                if r.wrong_seed.is_none() || r.wrong_profile.is_none() {
                    finish(world, &mut r, false, "negative fixture creation failed");
                    return;
                }
                r.reported = Some(point);
                r.report_path = Some(path);
                r.next(23);
            }
            23 if inside_menu(world) => {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(24);
            }
            24 if mode == InputMode::Play && camera_mode == CameraMode::Fly => {
                hold(world, &mut r, w, KeyCode::KeyD, Key::Character("d".into()));
                r.next(25);
            }
            25 if r
                .reported
                .as_ref()
                .zip(camera(world))
                .is_some_and(|(a, b)| a.eye().distance(b.eye) > 12.) =>
            {
                unhold(world, &mut r, w);
                r.next(26);
            }
            26 if r.age() > 0.2 => {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(27);
            }
            27 if inside_menu(world) => {
                r.moved = camera(world);
                r.before_jump = world_witness(world);
                if r.moved.is_some() && r.before_jump.is_some() {
                    menu(world, &mut r, w, "menu:Report", 28);
                }
            }
            28 if fresh(world) && count == Some(2) => {
                extra(world, &mut r, w, ExtraAction::Open, 29)
            }
            29 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_allowed)
                && still_camera(world, &r) =>
            {
                extra(world, &mut r, w, ExtraAction::Import, 30)
            }
            30 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_armed) =>
            {
                extra(world, &mut r, w, ExtraAction::CancelImport, 31)
            }
            31 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| !e.import_armed && e.jump_rows.is_none())
                && still_camera(world, &r) =>
            {
                extra(world, &mut r, w, ExtraAction::Import, 32)
            }
            32 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_armed) =>
            {
                dropped(world, w, r.wrong_seed.clone().unwrap());
                r.next(33);
            }
            33 if status(world, FeedbackError::WrongSeed.labels().0)
                && still_camera(world, &r)
                && report_entity(world, ReportAction::Extra(ExtraAction::ConfirmJump))
                    .is_none() =>
            {
                if capture(world, &mut r, "wrong-seed-denied.png", true, false) {
                    r.next(34);
                }
            }
            34 => extra(world, &mut r, w, ExtraAction::Import, 35),
            35 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_armed) =>
            {
                dropped(world, w, r.wrong_profile.clone().unwrap());
                r.next(36);
            }
            36 if status(world, FeedbackError::WrongProfile.labels().0)
                && still_camera(world, &r)
                && report_entity(world, ReportAction::Extra(ExtraAction::ConfirmJump))
                    .is_none() =>
            {
                if capture(world, &mut r, "wrong-profile-denied.png", true, false) {
                    r.next(37);
                }
            }
            37 => extra(world, &mut r, w, ExtraAction::Import, 38),
            38 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_armed) =>
            {
                dropped(world, w, r.report_path.as_ref().unwrap().join(FILE_NAME));
                r.next(39);
            }
            39 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.jump_rows.is_some())
                && text_visible(world, "Nur Koordinaten; Schmelzstand nicht rekonstruiert")
                && text_visible(world, "Gemeldete Kamera (m)")
                && text_visible(world, "Vorgeschlagene Kamera (m)")
                && still_camera(world, &r)
                && world_witness(world) == r.before_jump =>
            {
                if capture(
                    world,
                    &mut r,
                    "matching-coordinate-only-preview.png",
                    true,
                    false,
                ) {
                    r.next(40);
                }
            }
            40 => extra(world, &mut r, w, ExtraAction::CancelJump, 41),
            41 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.jump_rows.is_none())
                && still_camera(world, &r)
                && world_witness(world) == r.before_jump =>
            {
                extra(world, &mut r, w, ExtraAction::Import, 42)
            }
            42 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.import_armed) =>
            {
                dropped(world, w, r.report_path.as_ref().unwrap().join(FILE_NAME));
                r.next(43);
            }
            43 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.jump_rows.is_some())
                && text_visible(world, "Nur Koordinaten; Schmelzstand nicht rekonstruiert")
                && text_visible(world, "Eisabstand angepasst: Nein")
                && still_camera(world, &r)
                && world_witness(world) == r.before_jump =>
            {
                extra(world, &mut r, w, ExtraAction::ConfirmJump, 44)
            }
            44 if world
                .resource::<ReportPanel>()
                .extra
                .as_ref()
                .is_some_and(|e| e.jump_rows.is_none() && !e.location_selected)
                && status(
                    world,
                    "Nur lokale Freiflugkamera bewegt. Menü normal verlassen.",
                ) =>
            {
                if let Some(actual) = camera(world) {
                    let target = r.reported.as_ref().unwrap();
                    let before = r.moved.unwrap();
                    let delta = before.eye.distance(actual.eye);
                    let error = target.eye().distance(actual.eye);
                    if error < TOL_M
                        && delta > 8.
                        && target.direction().dot(actual.look) > 1. - 1e-6
                        && actual.entity == before.entity
                        && world_witness(world) == r.before_jump
                        && inside_menu(world)
                        && count == Some(2)
                        && blocked(world)
                    {
                        r.jump_distance_m = delta;
                        r.returned_error_m = error;
                        r.next(45);
                    } else if r.age() > 0.5 {
                        finish(
                            world,
                            &mut r,
                            false,
                            "confirmed jump changed wrong camera/world or mismatched coordinates",
                        );
                    }
                }
            }
            45 => report(world, &mut r, w, ReportAction::Discard, 46),
            46 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && inside_menu(world)
                && world_witness(world) == r.before_jump
                && count == Some(2) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(47);
            }
            47 if mode == InputMode::Play
                && camera_mode == CameraMode::Fly
                && r.reported
                    .as_ref()
                    .zip(camera(world))
                    .is_some_and(|(a, b)| a.eye().distance(b.eye) < TOL_M)
                && count == Some(2) =>
            {
                if capture(world, &mut r, "returned-camera.png", false, true) {
                    r.next(48);
                }
            }
            48 => {
                let consistent = r
                    .report_path
                    .as_ref()
                    .and_then(|p| read_small(&p.join(FILE_NAME)))
                    .is_some_and(|b| Some(crate::save::depth::checksum(&b)) == r.checksum)
                    && r.legacy_path.as_ref().is_some_and(|p| baseline_valid(p))
                    && report_dirs(&r.profile).is_some_and(|d| d.len() == 2)
                    && absent(&r.profile.join("Eisplanet/spielstand.eis"));
                finish(
                    world,
                    &mut r,
                    consistent,
                    "actual E187/E198 report readback and native local camera-only roundtrip",
                );
            }
            _ => {}
        }
    });
}

/// The ordinary Review PNG preflight already validated the exact output path.
/// No extra arbitrary file override; all derivative fixture files are created
/// under its existing marked fresh proof parent, never uploaded/forwarded.
pub(super) fn install(app: &mut App, case: &str, png: &Path) -> bool {
    if case != CASE {
        return false;
    }
    let ctx = test_world::active();
    let eligible = ctx.mode() == Mode::Review
        && ctx.root().is_some()
        && cfg!(windows)
        && ctx.data_root().is_some_and(plain_dir)
        && png.parent().is_some_and(plain_dir)
        && absent(png);
    if !eligible {
        eprintln!(
            "E198 requires explicitly marked fresh Windows Review profile and local proof path"
        );
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::error());
        });
        return true;
    }
    let profile = ctx.data_root().unwrap().to_path_buf();
    let proof = png.parent().unwrap().to_path_buf();
    if report_dirs(&profile) != Some(Vec::new())
        || !absent(&proof.join("e198.ok"))
        || !absent(&proof.join("e198.fail"))
    {
        eprintln!("E198 refuses pre-existing reports or receipts");
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::error());
        });
        return true;
    }
    app.insert_resource(Review {
        profile,
        proof,
        final_png: png.to_owned(),
        stage: 0,
        from: Instant::now(),
        since: Instant::now(),
        frame: 0,
        release: None,
        held: None,
        armed: None,
        done: false,
        capture: None,
        accepted: 0,
        base_camera: None,
        reported: None,
        expected: None,
        report_path: None,
        wrong_seed: None,
        wrong_profile: None,
        moved: None,
        before_jump: None,
        jump_distance_m: 0.,
        returned_error_m: f64::INFINITY,
        baseline_verified: false,
        legacy_path: None,
        checksum: None,
    })
    .add_systems(PreUpdate, frame.before(InputSystems));
    true
}
