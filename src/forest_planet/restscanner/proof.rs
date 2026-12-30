//! Explicit native development-example run only. Real E247 fieldbook, one
//! Compact Solo owner, normal input/action dispatch and renderer. No remote
//! input, host, user saves, camera writes, positioning or mask mutation.
use crate::*;
use bevy::render::view::screenshot::ScreenshotCaptured;
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess, Page};
use std::time::{Duration, Instant};
use std::{env, fs};
use thaw::{FULL_FROST, FrostCell};

#[path = "approach.rs"]
mod approach;
#[path = "recording.rs"]
mod recording;

type Check<T> = Result<T, &'static str>;

fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

pub(super) fn install(app: &mut App) -> Result<(), String> {
    let Some(value) = env::var_os("RESTSCANNER_PROOF") else {
        return Ok(());
    };
    let out = PathBuf::from(value);
    #[cfg(windows)]
    if !matches!(out.components().next(),Some(std::path::Component::Prefix(p))
        if matches!(p.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("RESTSCANNER_PROOF requires a local drive".into());
    }
    if !out.is_absolute() || out.file_name().is_none() || !absent(&out) {
        return Err("RESTSCANNER_PROOF requires a new absolute directory".into());
    }
    if env::var("FOREST_FIELDBOOK").as_deref() != Ok("1")
        || env::var("FOREST_FIELDBOOK_COMPACT_SOLO").as_deref() != Ok("1")
        || [
            "FOREST_SESSION_RESUME",
            "FOREST_SESSION_ROLE",
            "FOREST_BOOK_TICKET_OUT",
            "FOREST_SESSION_TICKET_IN",
            "FOREST_SESSION_TICKET_OUT",
        ]
        .iter()
        .any(|key| env::var_os(key).is_some())
        || app.world().contains_resource::<NativeSessionPlay>()
        || !app
            .world()
            .contains_resource::<native_book::NativeBookController>()
    {
        return Err("proof requires a fresh, isolated development Compact Solo fieldbook".into());
    }
    let slot = env::var_os("FOREST_BOOK_COMPACT_SOLO_SLOT").ok_or("missing private Solo slot")?;
    let slot = private_join_path(Path::new(&slot)).map_err(|_| "invalid private Solo slot")?;
    if slot.extension().and_then(|v| v.to_str())
        != Some(global_checkpoint::COMPACT_CHECKPOINT_EXTENSION)
        || !absent(&slot)
    {
        return Err("proof refuses an existing or foreign checkpoint".into());
    }
    let width = match env::var_os("RESTSCANNER_WIDE") {
        None => 1280,
        Some(s) if s == "0" => 1280,
        Some(s) if s == "1" => 1720,
        _ => return Err("RESTSCANNER_WIDE must be 0 or 1".into()),
    };
    let size = (width, 720);
    let world = app.world_mut();
    let mut windows = world.query_filtered::<(&mut Window, &CursorOptions), With<PrimaryWindow>>();
    let (mut window, cursor) = windows
        .single_mut(world)
        .map_err(|_| "proof needs one primary window")?;
    window.resolution.set_scale_factor_override(Some(1.));
    window.resolution.set_physical_resolution(size.0, size.1);
    let initial = (cursor.grab_mode, cursor.visible);
    fs::create_dir(&out).map_err(|_| "cannot create exclusive proof directory")?;
    let frames = matches!(env::var("RESTSCANNER_RECORD").as_deref(), Ok("1"))
        .then(|| recording::Frames::new(&out))
        .transpose()?;
    app.insert_resource(Proof {
        out,
        frames,
        walk: approach::Walk::from_env()?,
        follow_cell: env::var("RESTSCANNER_CELL").as_deref() == Ok("1"),
        second_base: None,
        slot,
        size,
        initial,
        logical: initial,
        start: Instant::now(),
        since: Instant::now(),
        step: Step::Home,
        stable: 0,
        waiting: None,
        bad: None,
        key: None,
        left: false,
        pointer: None,
        sight: None,
        aim: None,
        paid: None,
        timings: Vec::new(),
        report: format!(
            "entry=E247 fieldbook=CompactSolo width={} height={}\n",
            size.0, size.1
        ),
    })
    .add_systems(
        PreUpdate,
        drive
            .after(bevy::input::InputSystems)
            .before(super::input)
            .before(native_book::book_intents),
    )
    .add_systems(PostUpdate, shield_pointer);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Home,
    Loading,
    Acquire,
    Panorama,
    Approach,
    ObjectPulse,
    ObjectPage,
    Look,
    Before,
    Press,
    Hold,
    Receipt,
    PulseKey,
    PulseView,
    MapKey,
    Atlas,
    OpenPage,
    Overview,
    ZoomKey,
    Detail,
    ClearClick,
    AimClick,
    InspectPoint,
    CloseLens,
    Bearing,
    Follow,
    UnzoomKey,
    RequestRoute,
    Route,
    NearKey,
    Near,
    Select,
    Resolve,
    AreaKey,
    Remote,
    Back,
    Closed,
    Finish,
    Stopped,
}

#[derive(Clone, Copy)]
struct Aim {
    camera: CameraPose,
    cell: FrostCell,
    budget: f64,
    seq: u64,
}

#[derive(Resource)]
struct Proof {
    out: PathBuf,
    slot: PathBuf,
    size: (u32, u32),
    initial: (CursorGrabMode, bool),
    logical: (CursorGrabMode, bool),
    start: Instant,
    since: Instant,
    step: Step,
    stable: u32,
    waiting: Option<&'static str>,
    bad: Option<&'static str>,
    key: Option<KeyCode>,
    left: bool,
    pointer: Option<Vec2>,
    sight: Option<FrostCell>,
    aim: Option<Aim>,
    paid: Option<f64>,
    follow_cell: bool,
    second_base: Option<f64>,
    frames: Option<recording::Frames>,
    walk: Option<approach::Walk>,
    timings: Vec<u128>,
    report: String,
}

// Carry through only the capture the real input owner decided. Undo that
// cursor request before Winit's Last, so QA cannot grab or hide the OS cursor.
// Window.focused and Pilot.captured are never forced by this driver.
fn shield_pointer(
    mut proof: ResMut<Proof>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if let Ok(mut c) = cursor.single_mut() {
        proof.logical = (c.grab_mode, c.visible);
        c.grab_mode = proof.initial.0;
        c.visible = proof.initial.1;
    }
}

pub(super) fn start(world: &World) -> Option<Instant> {
    world.contains_resource::<Proof>().then(Instant::now)
}
pub(super) fn end(world: &mut World, start: Option<Instant>) {
    if let Some(start) = start {
        let micros = start.elapsed().as_micros();
        let mut p = world.resource_mut::<Proof>();
        if p.timings.len() < 8192 {
            p.timings.push(micros);
        }
    }
}

/// Only the opt-in proof driver supplies logical cursor coordinates.
pub(super) fn pointer(world: &World) -> Option<Vec2> {
    world
        .get_resource::<Proof>()
        .map(|p| p.pointer.unwrap_or(Vec2::splat(-1.)))
}

fn drive(world: &mut World) {
    world.resource_scope(|world, mut p: Mut<Proof>| {
        if p.step == Step::Stopped {
            return;
        }
        let result = p.advance(world);
        if result.is_ok() {
            recording::request(world, &mut p);
        }
        if let Err(reason) = result {
            p.release(world);
            let line = format!("result=failed step={:?} reason={reason}\n", p.step);
            eprintln!("RESTSCANNER_QA {line}");
            p.report.push_str(&line);
            let _ = p.write_report();
            p.step = Step::Stopped;
            world.write_message(AppExit::error());
        }
    });
}

fn ready(world: &World, p: &NativeSessionPlay) -> bool {
    let Some(pilot) = world.get_resource::<Pilot>() else {
        return false;
    };
    let stamp = p
        .bridge
        .confirmed_object_read()
        .and_then(|m| m.presentation_stamp());
    stamp.is_some()
        && p.object_stamp == stamp
        && p.object_scene_frame == Some(pilot.frame)
        && p.history_ready
        && p.snow_ready
        && !p.shop
        && p.map_adapter.is_some()
        && world.resource::<FieldState>().is_hidden()
        && world.resource::<WorldView>().center.is_some()
        && world.resource::<GlobalStreamRender>().observers_ready()
        && p.controls
            .hud(&p.bridge)
            .ok()
            .is_some_and(|h| h.confirmed_local_pose.is_some())
}

// Geometry is only a prediction of which confirmed cell the upcoming normal
// action must affect. The actual scene owner still performs all blocker tests.
fn aim(world: &World, p: &NativeSessionPlay) -> Check<Aim> {
    let economy = p.bridge.economy().ok_or("missing Solo wallet")?;
    // E247's ForestEconomy constructor calls purchase(0) for the real start
    // tool; never re-buy it or give the player a synthetic balance.
    let index = economy.selected_index();
    if economy.sandbox()
        || economy.area() != 0.
        || !economy.is_owned(index)
        || economy.selected().id != "atem"
    {
        return Err("expected real first purchase and zero area");
    }
    let (pulse, _) = economy
        .server_pulse_profile(index)
        .ok_or("no owned breath profile")?;
    let camera = p.bridge.camera();
    let movement = p.bridge.runtime().movement();
    if !movement.grounded() || movement.crouched() || movement.swimming() {
        return Err("expected standing pose");
    }
    let reach = global_heat::standing_ground_reach(
        "atem",
        f64::from(pulse.reach_m),
        camera.origin_body.distance(movement.foot_body()),
        camera.origin_body,
        camera.forward,
    );
    let surface = p.bridge.surface().ok_or("missing confirmed mask")?;
    let target = global_heat::first_ground_contact(
        &world.resource::<WorldView>().terrain,
        surface,
        p.bridge.runtime().snow_depth_m(),
        camera.origin_body,
        camera.forward,
        reach,
        None,
    )
    .ok_or("no ground under the standing breath ray")?;
    let cell = surface
        .cell_at(target.direction)
        .ok_or("invalid ground cell")?;
    if !surface.is_compact()
        || surface.stored_tiles() != 0
        || surface.frost_cell(cell) != Some(FULL_FROST)
    {
        return Err("expected a pristine new compact mask");
    }
    Ok(Aim {
        cell,
        camera,
        budget: pulse.budget_m2,
        seq: p.bridge.source_sequence().ok_or("no confirmed source")?,
    })
}

impl Proof {
    fn transition(&mut self, step: Step) {
        self.step = step;
        self.stable = 0;
        self.since = Instant::now();
        eprintln!("RESTSCANNER_QA step={step:?}");
    }
    fn stable(&mut self, condition: bool, frames: u32) -> bool {
        self.stable = if condition { self.stable + 1 } else { 0 };
        self.stable >= frames
    }
    fn write_report(&self) -> Check<()> {
        fs::File::create_new(self.out.join("proof.txt"))
            .and_then(|mut file| file.write_all(self.report.as_bytes()))
            .map_err(|_| "cannot write proof manifest")
    }
    fn press(&mut self, world: &mut World, key: KeyCode, next: Step) {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        self.key = Some(key);
        self.transition(next);
    }
    fn lens_pointer(&self, world: &World, cell: FrostCell) -> Check<Vec2> {
        use crate::restscanner::page::{DIAMETER, MAP, fit};
        let scanner = world.resource::<super::Scanner>();
        let view = scanner
            .chart
            .as_ref()
            .filter(|v| v.ready())
            .ok_or("no current lens")?
            .view;
        let f = world
            .resource::<NativeSessionPlay>()
            .bridge
            .surface()
            .ok_or("no surface")?;
        let pixel = view.point(f.cell_direction(cell).ok_or("invalid probe cell")?);
        if view.lens_cell(f, pixel) != Some(cell) {
            return Err("lens failed cell round trip");
        }
        let scale = world.resource::<UiScale>().0;
        let (origin, z) = fit(Vec2::new(self.size.0 as f32, self.size.1 as f32) / scale);
        let point = MAP + (pixel / restscanner::chart::SIDE as f32 - Vec2::splat(0.5)) * DIAMETER;
        Ok((origin + z * point) * scale)
    }
    fn click(&mut self, world: &mut World, next: Step) {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        self.left = true;
        self.transition(next);
    }
    fn release(&mut self, world: &mut World) {
        if let Some(key) = self.key.take() {
            world.resource_mut::<ButtonInput<KeyCode>>().release(key);
        }
        if std::mem::take(&mut self.left) {
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
        }
    }
    fn take(&mut self, world: &mut World, name: &'static str, next: Step) {
        self.waiting = Some(name);
        if let Some(clip) = &mut self.frames {
            let ms = match next {
                Step::ZoomKey | Step::UnzoomKey | Step::NearKey => 1450,
                Step::Select | Step::Back | Step::MapKey => 900,
                _ => 540,
            };
            clip.hold = Some(Instant::now() + Duration::from_millis(ms));
        }
        let s = super::status(world);
        self.report.push_str(&format!("frame={name} pulse={} map={} local={} settled={} chart={} rows={} detail={} route={} visible={}\n",
            s.pulse,s.map_open,s.local,s.settled,s.chart,s.rows,s.detail,s.route,s.visible));
        world.spawn(Screenshot::primary_window()).observe(
            move |evt: On<ScreenshotCaptured>, mut proof: ResMut<Proof>| {
                if proof.waiting != Some(name) || proof.step == Step::Stopped {
                    return;
                }
                proof.waiting = None;
                let path = proof.out.join(name);
                let Ok(image) = evt.image.clone().try_into_dynamic() else {
                    proof.bad = Some("render readback unavailable");
                    return;
                };
                let rgb = image.to_rgb8();
                if rgb.dimensions() != proof.size {
                    proof.bad = Some("wrong native capture dimensions");
                    return;
                }
                let mut min = u8::MAX;
                let mut max = 0;
                for pixel in rgb.as_raw().chunks_exact(3).step_by(31) {
                    let l = *pixel.iter().max().expect("RGB");
                    min = min.min(l);
                    max = max.max(l);
                }
                if max.saturating_sub(min) < 16 {
                    proof.bad = Some("blank native capture");
                    return;
                }
                if !absent(&path) || rgb.save(path).is_err() {
                    proof.bad = Some("native screenshot output refused");
                }
            },
        );
        self.transition(next);
    }

    fn advance(&mut self, world: &mut World) -> Check<()> {
        use Step::*;
        if let Some(reason) = self.bad {
            return Err(reason);
        }
        if self.start.elapsed() > Duration::from_secs(360) {
            return Err("overall QA deadline");
        }
        let limit = match self.step {
            Home | Loading => 180,
            Overview | Detail => 90,
            _ => 40,
        };
        if self.since.elapsed() > Duration::from_secs(limit) {
            return Err(if self.waiting.is_some() {
                "screenshot deadline"
            } else {
                "native action deadline"
            });
        }
        let mut windows =
            world.query_filtered::<(&Window, &mut CursorOptions), With<PrimaryWindow>>();
        let (window, mut cursor) = windows
            .single_mut(world)
            .map_err(|_| "missing primary window")?;
        if !window.focused {
            if self.step == Home {
                self.stable = 0;
                return Ok(());
            }
            return Err("native window lost focus");
        }
        cursor.grab_mode = self.logical.0;
        cursor.visible = self.logical.1;
        // Only the explicit QA example consumes scripted Bevy motion. Raw
        // desktop movement cannot disturb the paired before/after camera.
        world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO;
        if self.step != Hold {
            self.release(world);
        }
        if world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape)
        {
            return Err("proof cancelled");
        }
        if self.waiting.is_some()
            || self
                .frames
                .as_ref()
                .and_then(|f| f.hold)
                .is_some_and(|until| Instant::now() < until)
        {
            return Ok(());
        }

        if self.step == Home {
            let access = world.resource::<ForestBookAccess>();
            let state = world.resource::<FieldState>();
            if self.stable(
                state.page == Page::Home
                    && !state.is_hidden()
                    && !access.busy
                    && access.fresh_solo.ready(),
                4,
            ) {
                if !absent(&self.slot) || world.contains_resource::<NativeSessionPlay>() {
                    return Err("not a fresh Home");
                }
                world
                    .write_message(FieldIntent::StartSolo)
                    .ok_or("missing FieldIntent owner")?;
                self.transition(Loading);
            }
            return Ok(());
        }
        let play = world
            .get_resource::<NativeSessionPlay>()
            .ok_or("fresh Solo start rejected")?;
        if play.bridge.role() != SessionRole::Solo
            || play.bridge.fault().is_some()
            || play.fatal_visual
        {
            return Err("Solo authority or visual fault");
        }
        if play.map_adapter.is_none() {
            return Err("missing original E265 map adapter");
        }
        if !ready(world, play) {
            if self.step == Hold {
                return Err("scene unavailable on breath frame");
            }
            self.stable = 0;
            return Ok(());
        }
        let seq = play
            .bridge
            .source_sequence()
            .ok_or("no current authority source")?;
        let area = play.bridge.area_m2().ok_or("no confirmed area")?;
        if let Some(aim) = self.aim {
            let camera = play.bridge.camera();
            if camera.origin_body.distance(aim.camera.origin_body) > 1e-5
                || self.step != Follow && camera.forward.distance(aim.camera.forward) > 1e-6
            {
                return Err("paired camera changed");
            }
            if let Some(paid) = self.paid {
                if area.to_bits() != paid.to_bits() || seq != aim.seq + 1 {
                    return Err("scanner changed confirmed progress");
                }
            } else if self.step != Receipt
                && (area != self.second_base.unwrap_or(0.) || seq != aim.seq)
            {
                return Err("unexpected pre-breath operation");
            }
        }
        let s = super::status(world);
        let captured =
            world.resource::<Pilot>().captured && self.logical.0 == CursorGrabMode::Locked;
        let local = s.map_open && s.local && s.visible && s.chart && s.settled && s.rows > 0;
        match self.step {
            Loading => {
                if self.stable(area == 0. && !s.map_open, 12) {
                    self.click(world, Acquire);
                }
            }
            Acquire => {
                if self.stable(captured, 3) {
                    self.transition(Panorama);
                }
            }
            Panorama => {
                // Warm the actual material and ground pipelines before the
                // paired captures. Record the normal player perspective too.
                if self.stable(captured, 100) && self.since.elapsed() > Duration::from_secs(3) {
                    self.take(
                        world,
                        "00-einstieg.png",
                        if self.walk.is_some() { Approach } else { Look },
                    );
                }
            }
            Approach => {
                if !captured {
                    return Err("no ordinary foot control for approach");
                }
                approach::step(self, world)?;
            }
            ObjectPulse => {
                if let Some((distance, coverage)) = approach::contact(self, world)
                    && s.visible
                    && s.pulse
                    && self.since.elapsed() > Duration::from_millis(650)
                {
                    self.report.push_str(&format!(
                        "object_first_hit_m={distance:.6} coverage={coverage:.9}\n"
                    ));
                    self.take(world, "10-objektpuls.png", MapKey);
                } else if self.since.elapsed() > Duration::from_secs(5) {
                    return Err("no confirmed object focus during pulse");
                }
            }
            ObjectPage => {
                if self.stable(
                    local
                        && world.resource::<super::Page>().order == super::Order::Objects
                        && approach::contact(self, world).is_some(),
                    6,
                ) {
                    self.take(world, "11-objektkarte.png", Back);
                }
            }
            Look => {
                if !captured {
                    return Err("lost native mouse lease");
                }
                if play.bridge.runtime().movement().pitch()
                    > -movement_settings().max_pitch_rad + 1e-6
                    && aim(world, play).is_err()
                {
                    world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(0., 120.);
                } else {
                    self.transition(Before);
                }
            }
            Before => {
                if self.stable(captured && !s.map_open, 25) {
                    let a = aim(world, play)?;
                    self.report.push_str(&format!("tool=atem start_purchase=owned source_before={} area_before_m2=0 cell={:?}/{}/{} frost_before={} pulse_budget_m2={:.12}\n",a.seq,a.cell.face,a.cell.x,a.cell.y,FULL_FROST,a.budget));
                    self.aim = Some(a);
                    self.take(world, "01-vorher.png", Press);
                }
            }
            Press => {
                if captured {
                    self.click(world, Hold);
                }
            }
            Hold => {
                let buttons = world.resource::<ButtonInput<MouseButton>>();
                if !captured
                    || !buttons.pressed(MouseButton::Left)
                    || buttons.just_pressed(MouseButton::Left)
                {
                    return Err("expected one actual held breath input");
                }
                // The normal native_session_input consumes exactly this held
                // frame. The next PreUpdate releases the button before input.
                self.transition(Receipt);
            }
            Receipt => {
                let a = self.aim.ok_or("missing paired reference")?;
                let byte = play
                    .bridge
                    .surface()
                    .and_then(|surface| surface.frost_cell(a.cell))
                    .ok_or("lost original ground cell")?;
                if let Some(base) = self.second_base {
                    let delta = area - base;
                    let scanner = world.resource::<super::Scanner>();
                    let marked = world.resource::<super::pulse::Echo>().marked();
                    if seq != a.seq + 1
                        || !(delta > 0. && delta <= a.budget + f64::EPSILON)
                        || byte != 0
                    {
                        eprintln!(
                            "RESTSCANNER_QA target receipt cell={byte} seq={seq} delta={delta}"
                        );
                        return Err("target not cleared by the additional real input");
                    }
                    if scanner.point.is_some() || !scanner.point_cleared || marked || s.map_open {
                        return Err("stale pin or guide after verified clear cell");
                    }
                    if self.stable(s.pulse && s.visible, 6) {
                        self.paid = Some(area);
                        self.report.push_str(&format!(
                            "source_after_target={seq} area_change_m2={delta:.12} frost_after_target={byte} bearing=false paired_camera=true\n"
                        ));
                        self.take(world, "14-zelle-frei.png", Finish);
                    }
                    return Ok(());
                }
                if seq != a.seq + 1 || !(area > 0. && area <= a.budget) || byte >= FULL_FROST {
                    return Err("missing single confirmed breath or target mismatch");
                }
                if self.stable(true, 30) {
                    self.report.push_str(&format!("source_after={seq} area_after_m2={area:.12} frost_after={byte} paired_camera=true\n"));
                    self.paid = Some(area);
                    self.take(world, "02-hauch.png", PulseKey);
                }
            }
            PulseKey => self.press(world, KeyCode::KeyV, PulseView),
            PulseView => {
                let elapsed = world.resource::<super::Scanner>().pulse.unwrap_or_default();
                if self.stable(
                    s.pulse && s.visible && !s.map_open && s.rows > 0 && elapsed >= 0.58,
                    2,
                ) {
                    self.take(world, "03-puls.png", MapKey);
                }
            }
            MapKey => self.press(world, KeyCode::KeyM, Atlas),
            Atlas => {
                if self.stable(s.map_open && !s.local, 4) {
                    self.take(world, "03-weltkarte.png", OpenPage);
                }
            }
            OpenPage => self.press(world, KeyCode::KeyV, Overview),
            Overview => {
                if self.stable(local && !s.detail, 6) {
                    if self.walk.is_some() {
                        let after =
                            if world.resource::<super::Page>().order == super::Order::Remnants {
                                Overview
                            } else {
                                ObjectPage
                            };
                        self.press(world, KeyCode::Tab, after);
                    } else {
                        self.take(world, "04-feldbuch.png", ZoomKey);
                    }
                }
            }
            ZoomKey => self.press(world, KeyCode::KeyZ, Detail),
            Detail => {
                if self.stable(local && s.detail, 6) {
                    self.take(world, "05-lupe.png", ClearClick);
                }
            }
            ClearClick => {
                let clear = self.aim.ok_or("no cleared reference")?.cell;
                let scanner = world.resource::<super::Scanner>();
                let Some(super::Source::Soil(p)) = scanner.focus().map(|t| t.source) else {
                    return Err("target not grounded");
                };
                if play.bridge.surface().and_then(|f| f.frost_cell(clear)) != Some(0) {
                    return Err("paired reference not clear");
                }
                self.sight = Some(p.cell);
                self.pointer = Some(self.lens_pointer(world, clear)?);
                self.click(world, AimClick);
            }
            AimClick => {
                let scanner = world.resource::<super::Scanner>();
                let Some(super::Source::Soil(p)) = scanner.focus().map(|t| t.source) else {
                    return Err("lost aim on free cell");
                };
                if scanner.point.is_some()
                    || self.sight != Some(p.cell)
                    || world
                        .resource::<super::GlobalMapUi>()
                        .local_ping()
                        .is_some()
                {
                    return Err("clear cell click changed target or map");
                }
                self.pointer = Some(self.lens_pointer(world, p.cell)?);
                self.click(world, InspectPoint);
            }
            InspectPoint => {
                let scanner = world.resource::<super::Scanner>();
                if self.stable(local && s.detail && scanner.point == self.sight, 6) {
                    let Some(super::Source::Soil(p)) = scanner.focus().map(|t| t.source) else {
                        return Err("cell aim lost");
                    };
                    let scalar = play
                        .bridge
                        .surface()
                        .and_then(|f| f.frost_cell(p.cell))
                        .filter(|&v| v > 0)
                        .ok_or("empty cell aim")?;
                    if p.exact != Some(scalar)
                        || p.cells != 1
                        || Some(p.cell) != self.sight
                        || world
                            .resource::<super::GlobalMapUi>()
                            .local_ping()
                            .is_some()
                    {
                        return Err("cell pointer did not resolve exactly or leaked to E265");
                    }
                    self.report.push_str(&format!(
                        "lens_clear=ignored lens_hit={scalar} cell_count=1 local_ping=false\n"
                    ));
                    self.take(
                        world,
                        "05-ziel.png",
                        if self.follow_cell {
                            CloseLens
                        } else {
                            UnzoomKey
                        },
                    );
                }
            }
            CloseLens => {
                self.pointer = None;
                self.press(world, KeyCode::KeyM, Bearing);
            }
            Bearing | Follow => {
                if s.map_open {
                    return Ok(());
                }
                if !captured {
                    // The click belongs to the existing mouse lease only.
                    if self.step == Bearing && self.stable(!self.left, 5) {
                        self.click(world, Bearing);
                    }
                    return Ok(());
                }
                let scanner = world.resource::<super::Scanner>();
                let t = scanner.focus().ok_or("lost target after closing lens")?;
                let super::Source::Soil(p) = t.source else {
                    return Err("unexpected contact after lens");
                };
                let f = play.bridge.surface().ok_or("lost selected surface")?;
                if !s.pulse
                    || !s.visible
                    || !world.resource::<super::pulse::Echo>().marked()
                    || scanner.point != Some(p.cell)
                    || self.sight != Some(p.cell)
                    || p.exact.is_none()
                    || p.exact != f.frost_cell(p.cell)
                {
                    return Err("lens bearing does not match the confirmed cell");
                }
                let Some(at) = world.resource::<super::pulse::Echo>().ground_contact() else {
                    if self.since.elapsed() > Duration::from_secs(3) {
                        return Err("no ground sight for selected cell");
                    }
                    return Ok(());
                };
                if self.step == Bearing {
                    if self.stable(true, 5) {
                        self.take(world, "12-peilung.png", Follow);
                    }
                } else {
                    // Opt-in close-up QA only. Supply relative look events to
                    // the original movement system, keeping the player still.
                    let body = play.bridge.runtime().movement();
                    let eye = play.bridge.camera();
                    let offset = restscanner::survey::arc_m(t.dir, at.normalize(), f.radius_m());
                    let v = (at - eye.origin_body).normalize();
                    let yaw = v.dot(eye.right).atan2(v.dot(body.heading()));
                    let pitch = v.dot(eye.up).clamp(-1., 1.).asin() - body.pitch();
                    if yaw.abs() > 0.0005 || pitch.abs() > 0.0005 {
                        world.resource_mut::<AccumulatedMouseMotion>().delta =
                            Vec2::new(yaw as f32, -pitch as f32) / 0.0025;
                    } else if self.stable(true, 4) {
                        let budget = self.aim.ok_or("missing first pulse")?.budget;
                        self.aim = Some(Aim {
                            cell: p.cell,
                            camera: eye,
                            budget,
                            seq,
                        });
                        self.report
                            .push_str(&format!("first_ground_guide_offset_m={offset:.9}\n"));
                        self.second_base = Some(area);
                        self.paid = None;
                        self.report.push_str(&format!(
                            "source_before_target={seq} area_before_target_m2={area:.12} cell={:?}/{}/{} frost_before_target={} cell_work_m2={:.12} bearing=true\n",
                            p.cell.face,p.cell.x,p.cell.y,p.exact.unwrap(),p.area_m2
                        ));
                        self.take(world, "13-zelle-im-visier.png", Press);
                    }
                }
            }
            UnzoomKey => {
                self.pointer = None;
                self.press(world, KeyCode::KeyZ, RequestRoute);
            }
            RequestRoute => {
                if self.stable(local && !s.detail, 5) {
                    if s.rows < 2 {
                        self.report
                            .push_str("route=not_requested reason=insufficient_targets\n");
                        self.transition(Route);
                    } else {
                        self.press(world, KeyCode::KeyR, Route);
                    }
                }
            }
            Route => {
                if !s.map_open || !s.local || s.detail {
                    return Err("lost current local map");
                }
                if self.stable(local && s.route > 0, 6) {
                    self.take(world, "06-route.png", NearKey);
                } else if local
                    && (s.rows < 2
                        || (s.route == 0 && self.since.elapsed() > Duration::from_secs(8)))
                {
                    if s.rows >= 2 {
                        self.report.push_str("route=not_observed\n");
                    }
                    self.transition(NearKey);
                }
            }
            NearKey => self.press(world, KeyCode::KeyN, Near),
            Near => {
                if self.stable(local && world.resource::<super::Page>().near, 6) {
                    self.take(world, "07-nah.png", Select);
                }
            }
            Select => self.press(world, KeyCode::ArrowDown, Resolve),
            Resolve => {
                if self.stable(local && world.resource::<super::Page>().selected == 1, 3) {
                    self.transition(AreaKey);
                }
            }
            AreaKey => self.press(world, KeyCode::KeyO, Remote),
            Remote => {
                let changed = world.resource::<super::Page>().scope != super::Scope::Here;
                if self.stable(changed && local, 6) {
                    self.take(world, "08-gebiet.png", Back);
                }
            }
            Back => self.press(world, KeyCode::KeyM, Closed),
            Closed => {
                if self.stable(!s.map_open && s.pulse && s.visible, 5) {
                    self.transition(Finish);
                }
            }
            Finish => {
                if !absent(&self.slot) {
                    return Err("unexpected checkpoint write");
                }
                if self.walk.is_some() {
                    if seq != 0 || area != 0. || self.paid.is_some() {
                        return Err("approach affected authority");
                    }
                } else if self.paid.is_none() || self.follow_cell != self.second_base.is_some() {
                    return Err("missing confirmed paid frontier");
                }
                if let Some(clip) = &self.frames {
                    if clip.pending {
                        return Ok(());
                    }
                    clip.finish(&self.out)?;
                }
                let mut samples = std::mem::take(&mut self.timings);
                samples.sort_unstable();
                if !samples.is_empty() {
                    let n = samples.len();
                    self.report.push_str(&format!(
                        "native_projection_only frames={n} median_us={} p95_us={} max_us={}\n",
                        samples[n / 2],
                        samples[(n * 95 / 100).min(n - 1)],
                        samples[n - 1]
                    ));
                }
                self.report.push_str(&format!("source_final={seq} area_final_m2={area:.12} slot_untouched=true result=recorded visual_review=pending\n"));
                self.write_report()?;
                self.transition(Stopped);
                world.write_message(AppExit::Success);
            }
            Home | Stopped => unreachable!(),
        }
        Ok(())
    }
}
