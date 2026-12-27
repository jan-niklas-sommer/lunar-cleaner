//! E191 opt-in native main-menu/settings/report acceptance. No game round,
//! network, raw logs, direct prefs/report data mutation or desktop input.
//! Synthetic native keyboard messages through InputSystems, real UI focus
//! and Activate handlers. Only fresh explicitly marked local test profile.
use super::{ReportControl, build_id, build_label};
use crate::{
    input::InputMode,
    menu::widgets::WidgetKey,
    preferences::{LocalLanguage, Preferences, WalkLayout},
    session::{GameState, Role},
    studio::{
        display::Profile,
        report::{
            ImageState, MetricGroup, Scene, ViewClass,
            ui::{ReportAction, ReportActionTag, ReportPanel},
        },
    },
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::{ComputedNode, InteractionDisabled},
    window::PrimaryWindow,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

const MARKER: &str = "EISPLANET-E191-LOCAL-REVIEW-V1";
const STEPS: &str = "E191 test report: open Settings, change language, return to menu.";
const DISCARD_STEPS: &str = "E191 test draft: intentionally discard this temporary note.";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Prepare,
    Restart,
}
impl Phase {
    fn file(self) -> &'static str {
        match self {
            Self::Prepare => "prepare.ok",
            Self::Restart => "restart.ok",
        }
    }
}
const CAPTURE_ATTEMPTS: u8 = 5;
#[derive(Debug, Clone, Copy)]
enum CaptureStatus {
    Pending,
    Retry(Instant),
    Accepted,
    Failed,
}
struct CaptureAttempt {
    path: PathBuf,
    attempt: u8,
    status: CaptureStatus,
}
/// Measure actual captured RGB pixels, independently of ECS node layout.
/// The already-checked menu text must be accompanied by visible theme/text
/// coverage in the expected panel region. A black or merely flat frame is
/// NOT evidence. The metric is a technical gate, not visual/OCR acceptance.
#[derive(Debug, Clone, Copy)]
struct CaptureCoverage {
    nonblack: f64,
    bright: f64,
    cyan: f64,
}
impl CaptureCoverage {
    fn measure(width: u32, height: u32, rgb: &[u8], main: bool) -> Option<Self> {
        let (w, h) = (width as usize, height as usize);
        if w < 400 || h < 300 || w.checked_mul(h)?.checked_mul(3)? != rgb.len() {
            return None;
        }
        let (left, right) = if main {
            (0, w * 48 / 100)
        } else {
            (w / 8, w * 7 / 8)
        };
        let (top, bottom) = (h / 10, h * 9 / 10);
        let (mut total, mut lit, mut panel, mut bright, mut cyan) = (0u64, 0u64, 0u64, 0u64, 0u64);
        // Bounded 3px sample grid; use actual RGB8 readback before file IO.
        for y in (0..h).step_by(3) {
            for x in (0..w).step_by(3) {
                let i = (y * w + x) * 3;
                let (r, g, b) = (
                    i16::from(rgb[i]),
                    i16::from(rgb[i + 1]),
                    i16::from(rgb[i + 2]),
                );
                let high = r.max(g).max(b);
                let low = r.min(g).min(b);
                total += 1;
                if high >= 32 {
                    lit += 1;
                }
                if x >= left && x < right && y >= top && y < bottom {
                    panel += 1;
                    if low >= 180 && high - low <= 45 {
                        bright += 1;
                    }
                    if b >= 120 && g >= 120 && g - r >= 28 && b - r >= 28 {
                        cyan += 1;
                    }
                }
            }
        }
        (total > 0 && panel > 0).then(|| Self {
            nonblack: lit as f64 / total as f64,
            bright: bright as f64 / panel as f64,
            cyan: cyan as f64 / panel as f64,
        })
    }
    fn ready(self) -> bool {
        self.nonblack >= 0.15 && self.bright >= 0.002 && self.cyan >= 0.0015
    }
}

#[derive(Resource)]
struct Review {
    phase: Phase,
    profile: PathBuf,
    proof: PathBuf,
    step: u8,
    from: Instant,
    since: Instant,
    frame: u32,
    released: Option<KeyCode>,
    armed: Option<(Entity, Instant)>,
    capture: Option<CaptureAttempt>,
    accepted_captures: u8,
    baseline: Option<Preferences>,
    original: Option<Vec<u8>>,
    done: bool,
}
impl Review {
    fn next(&mut self, step: u8) {
        self.step = step;
        self.since = Instant::now();
        self.armed = None;
        self.capture = None;
        info!("REVIEW E191 {:?} stage={step}", self.phase);
    }
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
}
fn local_folder(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_dir() {
        return false;
    }
    for p in path.ancestors() {
        let Ok(m) = fs::symlink_metadata(p) else {
            return false;
        };
        if m.file_type().is_symlink() {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        {
            return false;
        }
    }
    true
}
fn regular_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}
fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}
fn prepare_review(phase: Phase) -> Option<Review> {
    if std::env::args_os().count() != 1
        || std::env::vars_os().any(|(key, _)| {
            let k = key.to_string_lossy();
            ((k.starts_with("EISPLANET_REVIEW_") && k != "EISPLANET_REVIEW_SIZE")
                || k == "EISPLANET_START"
                || k == "EISPLANET_DEMO")
        })
    {
        return None;
    }
    // Parent provides an isolated fresh profile, never an existing game slot.
    let profile = PathBuf::from(std::env::var_os("EISPLANET_E191_REVIEW_PROFILE")?);
    let actual = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let proof = PathBuf::from(std::env::var_os("EISPLANET_E191_REVIEW_PROOF")?);
    if !local_folder(&profile) || !local_folder(&proof) || !local_folder(&actual) {
        return None;
    }
    let cp = profile.canonicalize().ok()?;
    let ca = actual.canonicalize().ok()?;
    let ce = proof.canonicalize().ok()?;
    // Both siblings must be inside the explicitly named NEW review root,
    // not any arbitrary marked LocalAppData or linked real game directory.
    let parent = cp.parent()?;
    if cp != ca
        || cp.file_name()?.to_str()? != "profile"
        || ce.file_name()?.to_str()? != "proof"
        || ce.parent() != Some(parent)
        || !parent.file_name()?.to_str()?.starts_with("e191-native-")
        || !local_folder(&profile.join("Eisplanet"))
    {
        return None;
    }
    let marker = profile.join("e191-review.marker");
    if !regular_file(&marker) || fs::read_to_string(marker).ok()?.trim() != MARKER {
        return None;
    }
    let failure = match phase {
        Phase::Prepare => "prepare.fail",
        Phase::Restart => "restart.fail",
    };
    if !absent(&profile.join("Eisplanet/spielstand.eis"))
        || !absent(&proof.join(phase.file()))
        || !absent(&proof.join(failure))
    {
        return None;
    }
    let prefs_path = profile.join("Eisplanet/einstellungen.toml");
    let original = match phase {
        Phase::Prepare => {
            if !reports(&profile).ok()?.is_empty() {
                return None;
            }
            if !absent(&prefs_path) {
                if !regular_file(&prefs_path) {
                    return None;
                }
                // Only authorized isolated mute preset, no real player prefs.
                let content = fs::read_to_string(&prefs_path).ok()?;
                if content.trim() != "master = 0.0" {
                    return None;
                }
                Some(content.into_bytes())
            } else {
                None
            }
        }
        Phase::Restart => {
            if !regular_file(&proof.join(Phase::Prepare.file()))
                || reports(&profile).ok()?.len() != 1
                || !regular_file(&prefs_path)
            {
                return None;
            }
            Some(fs::read(&prefs_path).ok()?)
        }
    };
    let pictures = match phase {
        Phase::Prepare => &[
            "main-de.png",
            "draft-en.png",
            "main-en.png",
            "report-review.png",
        ][..],
        Phase::Restart => &["restart-main-en.png", "restart-settings-en.png"][..],
    };
    if pictures.iter().any(|name| !absent(&proof.join(name))) {
        return None;
    }
    Some(Review {
        phase,
        profile,
        proof,
        step: if phase == Phase::Prepare { 0 } else { 30 },
        from: Instant::now(),
        since: Instant::now(),
        frame: 0,
        released: None,
        armed: None,
        capture: None,
        accepted_captures: 0,
        baseline: None,
        original,
        done: false,
    })
}
fn reports(profile: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(profile)? {
        let entry = entry?;
        let raw = entry.file_name();
        if raw
            .to_string_lossy()
            .starts_with("Eisplanet-Playtest-Bericht-")
        {
            if !entry.file_type()?.is_dir() {
                return Err(std::io::Error::other("invalid report entry"));
            }
            found.push(entry.path());
        }
    }
    Ok(found)
}
fn checked_package(profile: &Path) -> bool {
    let Ok(found) = reports(profile) else {
        return false;
    };
    if found.len() != 1 || !local_folder(&found[0]) {
        return false;
    }
    let dir = &found[0];
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let names: Option<Vec<_>> = entries
        .map(|e| {
            let e = e.ok()?;
            if !regular_file(&e.path()) {
                return None;
            }
            Some(e.file_name().to_string_lossy().into_owned())
        })
        .collect();
    let Some(mut names) = names else {
        return false;
    };
    names.sort();
    if names != ["report.html", "report.txt"] {
        return false;
    }
    let Some(build) = build_id() else {
        return false;
    };
    let (Ok(txt), Ok(html)) = (
        fs::read_to_string(dir.join("report.txt")),
        fs::read_to_string(dir.join("report.html")),
    ) else {
        return false;
    };
    let metric_rows = txt
        .split_once("Freigegebene Messwerte\n")
        .map(|(_, tail)| {
            tail.lines()
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let permitted = [
        "Frames im Fenster:",
        "Frame-Durchschnitt:",
        "Frame P95:",
        "FPS:",
    ];
    if metric_rows.len() != permitted.len()
        || !metric_rows
            .iter()
            .zip(permitted)
            .all(|(line, name)| line.starts_with(name))
    {
        return false;
    }
    txt.contains(build.commit())
        && html.contains(build.commit())
        && txt.contains(STEPS)
        && html.contains(STEPS)
        && !txt.contains(DISCARD_STEPS)
        && !html.contains(DISCARD_STEPS)
        && txt
            .lines()
            .find_map(|s| s.strip_prefix("Frames im Fenster: "))
            .and_then(|s| s.parse::<usize>().ok())
            .is_some_and(|n| n > 0)
        && txt.contains("Bild: nicht enthalten")
        && !txt.contains("RTT:")
        && !html.contains("screenshot.png")
        && html.contains("Content-Security-Policy")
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
    review: &mut Review,
    window: Entity,
    code: KeyCode,
    logical: Key,
    text: Option<&str>,
) {
    native_key(world, window, code, logical, ButtonState::Pressed, text);
    review.released = Some(code);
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
fn visible_text(world: &mut World, expected: &str) -> bool {
    let mut q = world.query::<(&Text, &ComputedNode)>();
    q.iter(world)
        .any(|(text, node)| text.0.contains(expected) && node.size().x > 0. && node.size().y > 0.)
}
fn activate(world: &mut World, review: &mut Review, window: Entity, e: Option<Entity>) -> bool {
    let Some(entity) = e else {
        return false;
    };
    if world.resource::<InputFocus>().get() != Some(entity)
        || !review.armed.is_some_and(|(id, _)| id == entity)
    {
        world
            .resource_mut::<InputFocus>()
            .set(entity, FocusCause::Navigated);
        review.armed = Some((entity, Instant::now()));
        return false;
    }
    if review
        .armed
        .is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= 0.15)
    {
        press(world, review, window, KeyCode::Enter, Key::Enter, None);
        return true;
    }
    false
}
fn menu(world: &mut World, r: &mut Review, w: Entity, key: &str, next: u8) {
    let e = menu_entity(world, key);
    if activate(world, r, w, e) {
        r.next(next);
    }
}
fn report(world: &mut World, r: &mut Review, w: Entity, a: ReportAction, next: u8) {
    let e = report_entity(world, a);
    if activate(world, r, w, e) {
        r.next(next);
    }
}
fn photo(world: &mut World, r: &mut Review, name: &str) -> bool {
    // Explicit isolated UI evidence ONLY. Actual report target remains blocked,
    // no host/join/invite route can run, no report screenshot package.
    if r.age() < 0.8 {
        return false;
    }
    let path = r.proof.join(name);
    let attempt = match &r.capture {
        None => 1,
        Some(c) if c.path == path => match c.status {
            CaptureStatus::Pending => return false,
            CaptureStatus::Accepted => return regular_file(&path),
            CaptureStatus::Failed => {
                finish(world, r, false, "screenshot conversion/write failed");
                return false;
            }
            CaptureStatus::Retry(at) => {
                if c.attempt >= CAPTURE_ATTEMPTS {
                    finish(
                        world,
                        r,
                        false,
                        "no visible rendered UI in bounded screenshot attempts",
                    );
                    return false;
                }
                if at.elapsed().as_secs_f64() < 0.65 {
                    return false;
                }
                c.attempt + 1
            }
        },
        Some(_) => {
            finish(world, r, false, "capture state mismatch");
            return false;
        }
    };
    if !absent(&path) {
        finish(world, r, false, "screenshot destination already exists");
        return false;
    }
    let step = r.step;
    let main = name.contains("main-");
    let expected_size = crate::review_ui::size();
    let rejected = r.proof.join(format!(
        "rejected-{}-{attempt:02}.png",
        name.trim_end_matches(".png")
    ));
    r.capture = Some(CaptureAttempt {
        path: path.clone(),
        attempt,
        status: CaptureStatus::Pending,
    });
    world.spawn(Screenshot::primary_window()).observe(move |event:On<ScreenshotCaptured>,mut review:ResMut<Review>|{
        // Stay in the same actual UI state until a rendered readback passes.
        if review.step!=step{return;}
        let Some(c)=review.capture.as_mut().filter(|c|c.path==path&&c.attempt==attempt&&matches!(c.status,CaptureStatus::Pending))else{return;};
        let Ok(img)=event.image.clone().try_into_dynamic()else{c.status=CaptureStatus::Failed;return;};
        let rgb=img.to_rgb8();
        let Some(coverage)=CaptureCoverage::measure(rgb.width(),rgb.height(),rgb.as_raw(),main) else {c.status=CaptureStatus::Failed;return;};
        let accepted=coverage.ready() && (rgb.width(),rgb.height())==expected_size;
        let target=if accepted{&path}else{&rejected};
        // Reject prior evidence rather than overwriting either an accepted or
        // rejected file. Saved RGB is the exact readback measured above.
        if !absent(target)||rgb.save(target).is_err(){c.status=CaptureStatus::Failed;return;}
        info!("REVIEW E191 screenshot stage={step} attempt={attempt} accepted={accepted} nonblack={:.5} bright={:.5} cyan={:.5} size={}x{} expected={:?}",coverage.nonblack,coverage.bright,coverage.cyan,rgb.width(),rgb.height(),expected_size);
        c.status=if accepted{CaptureStatus::Accepted}else{CaptureStatus::Retry(Instant::now())};
        if accepted {review.accepted_captures=review.accepted_captures.saturating_add(1); }
    });
    false
}
fn defaults(p: &Preferences) -> bool {
    p.language == LocalLanguage::De
        && p.graphics.profile == Profile::Quality
        && p.walk_layout == WalkLayout::Wasd
}
fn changed(p: &Preferences) -> bool {
    let d = Preferences::default();
    p.language == LocalLanguage::En
        && p.graphics.profile == Profile::Balanced
        && p.walk_layout == WalkLayout::Arrows
        && p.gamepad != d.gamepad
        && p.reduce_flash != d.reduce_flash
}
fn persisted(r: &Review, p: &Preferences) -> bool {
    let path = r.profile.join("Eisplanet/einstellungen.toml");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str::<Preferences>(&s).ok())
        .as_ref()
        == Some(p)
}
fn untouched(r: &Review) -> bool {
    fs::read(r.profile.join("Eisplanet/einstellungen.toml")).ok() == r.original
}
fn blocked_report(world: &mut World) -> bool {
    let Some(p) = world.get_resource::<ReportPanel>() else {
        return false;
    };
    if p.session.scene() != Scene::Menu
        || p.session.view().class != ViewClass::Sensitive
        || p.session.image_state() != ImageState::Blocked
        || p.capture_requests != 0
        || p.captures_accepted != 0
        || p.session.build() != &build_id().unwrap()
    {
        return false;
    }
    let mut q = world.query_filtered::<&ReportActionTag, With<InteractionDisabled>>();
    let blocked = q.iter(world).any(|a| a.0 == ReportAction::OfferImage);
    blocked && menu_entity(world, "menu:Report").is_none()
}
fn fresh_report(world: &mut World) -> bool {
    blocked_report(world)
        && world.get_resource::<ReportPanel>().is_some_and(|p| {
            p.session.steps().is_empty()
                && MetricGroup::ALL
                    .iter()
                    .all(|&g| !p.session.selection().contains(g))
        })
}
fn finish(world: &mut World, r: &mut Review, pass: bool, reason: &str) {
    let expected = if r.phase == Phase::Prepare { 4 } else { 2 };
    let (pass, reason) = if pass && r.accepted_captures != expected {
        (false, "incomplete accepted screenshot count")
    } else {
        (pass, reason)
    };
    r.done = true;
    info!(
        "REVIEW E191 {:?} {} stage={} reason={reason}",
        r.phase,
        if pass { "PASS" } else { "FAIL" },
        r.step
    );
    let outcome = if pass {
        let id = build_id().unwrap();
        let text = format!(
            "phase={:?}\nstatus=pass\nbuild_version={}\nbuild_commit={}\nprofile=Balanced\nlanguage=EN\nkeyboard=Arrows\nreports=1\nreport_files=2\nreport_screenshot=blocked\ndirty_draft_discarded=true\npixel_gate=passed\naccepted_screenshots={}\n",
            r.phase,
            id.version(),
            id.commit(),
            r.accepted_captures
        );
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(r.proof.join(r.phase.file()))
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all()))
            .is_ok()
    } else {
        let failure_name = match r.phase {
            Phase::Prepare => "prepare.fail",
            Phase::Restart => "restart.fail",
        };
        let text = format!(
            "phase={:?}\nstatus=fail\nstage={}\nreason={reason}\n",
            r.phase, r.step
        );
        if let Ok(mut f) = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(r.proof.join(failure_name))
        {
            let _ = f.write_all(text.as_bytes());
        }
        false
    };
    world.write_message(if outcome {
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
        if r.from.elapsed().as_secs_f64() > 100. || r.age() > 20. || r.frame > 6000 {
            finish(world, &mut r, false, "condition timeout");
            return;
        }
        let mut q = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let Ok(w) = q.single(world) else {
            return;
        };
        if let Some(code) = r.released.take() {
            let logical = match code {
                KeyCode::Enter => Key::Enter,
                KeyCode::Escape => Key::Escape,
                _ => Key::Character("a".into()),
            };
            native_key(world, w, code, logical, ButtonState::Released, None);
            return;
        }
        if *world.resource::<State<GameState>>().get() != GameState::Menu
            || *world.resource::<InputMode>() != InputMode::Menu
            || *world.resource::<Role>() != Role::Solo
        {
            if matches!(r.step, 0 | 30) && r.age() < 2. {
                return;
            }
            finish(world, &mut r, false, "review left isolated main menu");
            return;
        }
        let p = world.resource::<Preferences>().clone();
        let count = reports(&r.profile).ok().map(|dirs| dirs.len());
        match r.step {
            0 => {
                if !defaults(&p) || build_id().is_none() {
                    finish(
                        world,
                        &mut r,
                        false,
                        "default preferences or build ID unavailable",
                    );
                    return;
                }
                r.baseline = Some(p.clone());
                if visible_text(world, &build_label())
                    && visible_text(world, "Einstellungen")
                    && photo(world, &mut r, "main-de.png")
                {
                    r.next(1);
                }
            }
            1 => menu(world, &mut r, w, "menu:Options", 2),
            2 => menu(world, &mut r, w, "menu:Change(Graphics, -1)", 3),
            3 if p.graphics.profile == Profile::Balanced => {
                menu(world, &mut r, w, "menu:Change(Language, 1)", 4)
            }
            4 if p.language == LocalLanguage::En
                && p.graphics.profile == Profile::Balanced
                && visible_text(world, "Graphics profile") =>
            {
                if !untouched(&r) {
                    finish(world, &mut r, false, "draft incorrectly persisted");
                    return;
                }
                if photo(world, &mut r, "draft-en.png") {
                    r.next(5);
                }
            }
            5 => menu(world, &mut r, w, "menu:Back", 6),
            6 if r.baseline.as_ref() == Some(&p) && visible_text(world, "Einstellungen") => {
                if !untouched(&r) {
                    finish(world, &mut r, false, "cancel changed prefs file");
                    return;
                }
                menu(world, &mut r, w, "menu:Options", 7);
            }
            7 => menu(world, &mut r, w, "menu:Change(Graphics, -1)", 8),
            8 if p.graphics.profile == Profile::Balanced => {
                menu(world, &mut r, w, "menu:Change(Language, 1)", 9)
            }
            9 if p.language == LocalLanguage::En => {
                menu(world, &mut r, w, "menu:Change(WalkLayout, 1)", 10)
            }
            10 if p.walk_layout == WalkLayout::Arrows => {
                menu(world, &mut r, w, "menu:Change(Gamepad, 1)", 11)
            }
            11 if p.gamepad != r.baseline.as_ref().unwrap().gamepad => {
                menu(world, &mut r, w, "menu:Change(ReduceFlash, 1)", 12)
            }
            12 if changed(&p) => menu(world, &mut r, w, "menu:ApplyOptions", 13),
            13 if changed(&p)
                && persisted(&r, &p)
                && visible_text(world, "Report issue")
                && visible_text(world, "Settings saved.")
                && visible_text(world, &build_label()) =>
            {
                if photo(world, &mut r, "main-en.png") {
                    r.next(14);
                }
            }
            14 => menu(world, &mut r, w, "menu:Report", 15),
            15 if fresh_report(world) && count == Some(0) => {
                report(world, &mut r, w, ReportAction::Edit, 40)
            }
            // Discard a genuinely edited draft with a selected metric,
            // not an empty no-op. The reopened report must be clean.
            40 if world
                .get_resource::<ReportPanel>()
                .is_some_and(ReportPanel::editing) =>
            {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(DISCARD_STEPS),
                );
                r.next(41);
            }
            41 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| p.session.steps().text().contains(DISCARD_STEPS)) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(42);
            }
            42 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| !p.editing()) =>
            {
                report(
                    world,
                    &mut r,
                    w,
                    ReportAction::Toggle(MetricGroup::Frame),
                    43,
                )
            }
            43 if world.get_resource::<ReportPanel>().is_some_and(|p| {
                p.session.selection().contains(MetricGroup::Frame)
                    && p.session.steps().text().contains(DISCARD_STEPS)
            }) && count == Some(0) =>
            {
                report(world, &mut r, w, ReportAction::Discard, 16)
            }
            16 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && count == Some(0) =>
            {
                menu(world, &mut r, w, "menu:Report", 17)
            }
            17 if fresh_report(world) && count == Some(0) => {
                report(world, &mut r, w, ReportAction::Edit, 18)
            }
            18 if world
                .get_resource::<ReportPanel>()
                .is_some_and(ReportPanel::editing) =>
            {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(STEPS),
                );
                r.next(19);
            }
            19 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| p.session.steps().text().contains(STEPS)) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(20);
            }
            20 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| !p.editing()) =>
            {
                report(
                    world,
                    &mut r,
                    w,
                    ReportAction::Toggle(MetricGroup::Frame),
                    21,
                )
            }
            21 if world.get_resource::<ReportPanel>().is_some_and(|p| {
                p.session.selection().contains(MetricGroup::Frame) && !p.session.rows().is_empty()
            }) =>
            {
                report(world, &mut r, w, ReportAction::Review, 22)
            }
            22 if blocked_report(world)
                && world
                    .get_resource::<ReportPanel>()
                    .is_some_and(|p| p.session.reviewing())
                && count == Some(0) =>
            {
                if photo(world, &mut r, "report-review.png") {
                    r.next(23);
                }
            }
            23 => report(world, &mut r, w, ReportAction::ConfirmExport, 24),
            24 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && checked_package(&r.profile) =>
            {
                finish(
                    world,
                    &mut r,
                    true,
                    "actual cancel/apply and explicit discard/export verified",
                )
            }
            30 => {
                if !changed(&p)
                    || !persisted(&r, &p)
                    || !checked_package(&r.profile)
                    || !untouched(&r)
                {
                    finish(world, &mut r, false, "restart did not load persisted state");
                    return;
                }
                if visible_text(world, &build_label())
                    && visible_text(world, "Report issue")
                    && photo(world, &mut r, "restart-main-en.png")
                {
                    r.next(31);
                }
            }
            31 => menu(world, &mut r, w, "menu:Options", 32),
            32 if visible_text(world, "Graphics profile")
                && visible_text(world, "Balanced")
                && visible_text(world, "English")
                && visible_text(world, "Arrow keys") =>
            {
                if let Some(entity) = menu_entity(world, "menu:Change(Language, 1)") {
                    if world.resource::<InputFocus>().get() != Some(entity) {
                        world
                            .resource_mut::<InputFocus>()
                            .set(entity, FocusCause::Navigated);
                        r.since = Instant::now();
                        return;
                    }
                }
                if photo(world, &mut r, "restart-settings-en.png") {
                    r.next(33);
                }
            }
            33 => menu(world, &mut r, w, "menu:Back", 34),
            34 if changed(&p)
                && untouched(&r)
                && persisted(&r, &p)
                && checked_package(&r.profile)
                && visible_text(world, "Report issue") =>
            {
                finish(
                    world,
                    &mut r,
                    true,
                    "actual restarted local language graphics input retained",
                )
            }
            _ => {}
        }
    });
}
pub(super) fn install(app: &mut App) {
    let Ok(mode) = std::env::var("EISPLANET_E191_REVIEW") else {
        return;
    };
    let phase = match mode.as_str() {
        "prepare" => Some(Phase::Prepare),
        "restart" => Some(Phase::Restart),
        _ => None,
    };
    let Some(r) = phase.and_then(prepare_review) else {
        app.add_systems(Startup,|mut exit:MessageWriter<AppExit>|{error!("REVIEW E191 refused: explicitly marked isolated profile, fresh proof folder and no other review/start flags required");exit.write(AppExit::error());});
        return;
    };
    app.insert_resource(r)
        .add_systems(PreUpdate, frame.before(InputSystems));
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    #[test]
    fn rendered_review_gate_rejects_black_flat_world_and_missing_panel_text() {
        let (w, h) = (960u32, 540u32);
        let mut image = vec![0u8; (w * h * 3) as usize];
        let check = |bytes: &[u8]| CaptureCoverage::measure(w, h, bytes, true).unwrap().ready();
        assert!(!check(&image));
        for px in image.chunks_exact_mut(3) {
            px.copy_from_slice(&[50, 70, 100]);
        }
        assert!(!check(&image));
        // Cyan/white pixels only in scenery, not in the expected menu panel.
        for y in 90..460 {
            for x in 600..900 {
                let i = ((y * w + x) * 3) as usize;
                image[i..i + 3].copy_from_slice(if y % 6 < 3 {
                    &[240, 240, 240]
                } else {
                    &[90, 200, 220]
                });
            }
        }
        assert!(!check(&image));
        // The actual screenshot parser is exercised with both UI color types
        // in the expected panel. Synthetic input tests threshold semantics,
        // not actual UI composition (native fixture remains decisive).
        for y in 120..420 {
            for x in 75..350 {
                if y % 35 < 6 {
                    let i = ((y * w + x) * 3) as usize;
                    image[i..i + 3].copy_from_slice(if y % 70 < 35 {
                        &[240, 240, 240]
                    } else {
                        &[90, 200, 220]
                    });
                }
            }
        }
        assert!(check(&image));
        assert!(CaptureCoverage::measure(w, h, &image[..42], true).is_none());
    }
}
