//! Explicit private native V2 HD Solo slow-walk visual regression probe.
//! Uses real FieldIntent and the already admitted ordinary movement queue.
use super::*;
use bevy::diagnostic::FrameCount;
use bevy::{
    camera::{
        RenderTarget,
        visibility::{RenderLayers, VisibleEntities},
    },
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess};
use std::{
    io::{BufWriter, Write},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
const FLAG: &str = "FOREST_ROAD_WALK_PROOF";
const SLOT: &str = "fleet-v2.forest-globe-paged-extended-solo-checkpoint";
const MAX_SAMPLE_SHOTS: usize = 48;
const MAX_EVENT_SHOTS: usize = 48;
const WALK_LIMIT: f64 = 34.;
const MIN_WALK: f64 = 20.;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Gates {
    camera: bool,
    layer: bool,
    center: bool,
    ground: bool,
    snow: bool,
    objects: bool,
    foot: bool,
    road_ack: bool,
}
#[derive(Default)]
struct WalkCount {
    previous: Option<DVec3>,
    origin: Option<DVec3>,
    distance: f64,
    net: f64,
    frames: u64,
    offered: u64,
    blocked: u64,
    transitions: u64,
    inactive: u64,
    road_revisions: u64,
    last_key: Option<DecorPresentationKey>,
    last_gates: Option<Gates>,
}
impl WalkCount {
    fn frame(
        &mut self,
        body: Option<DVec3>,
        gates: Gates,
        key: Option<DecorPresentationKey>,
    ) -> Result<bool, String> {
        self.frames += 1;
        if let Some(body) = body {
            if !body.is_finite() {
                return Err("non-finite confirmed walking body".into());
            }
            if let Some(previous) = self.previous {
                let step = body.distance(previous);
                if step > 2. {
                    return Err(format!("nonordinary body step {step}"));
                }
                self.distance += step;
            }
            let start = *self.origin.get_or_insert(body);
            self.net = body.distance(start);
            self.previous = Some(body);
        }
        if self.last_key.is_some() && key != self.last_key {
            self.road_revisions += 1;
        }
        self.last_key = key;
        let changed = self.last_gates.as_ref().is_some_and(|old| *old != gates);
        if changed {
            self.transitions += 1;
        }
        if !gates.camera || !gates.layer {
            self.inactive += 1;
        }
        self.last_gates = Some(gates);
        Ok(changed)
    }
}
#[derive(Clone, Copy, Debug)]
struct PhysicalOffer {
    forward: f64,
    right: f64,
    yaw: f64,
    pitch: f64,
    sprint: bool,
    crouch: bool,
    jump: bool,
    heat: bool,
}
impl PhysicalOffer {
    fn from_input(i: &RuntimeInput) -> Self {
        let m = &i.movement;
        Self {
            forward: m.forward,
            right: m.right,
            yaw: m.yaw_rad,
            pitch: m.pitch_rad,
            sprint: m.sprint,
            crouch: m.crouch,
            jump: m.jump_pressed,
            heat: i.heat_held,
        }
    }
    fn interactive(self) -> bool {
        self.forward != 0.
            || self.right != 0.
            || self.yaw != 0.
            || self.pitch != 0.
            || self.sprint
            || self.crouch
            || self.jump
            || self.heat
    }
    fn walk(self) -> bool {
        self.forward != 0. || self.right != 0.
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CaptureReceipt {
    native_frame: u32,
    proof_frame: u64,
    path: PathBuf,
}
#[derive(Default)]
struct CaptureLedger {
    last: Option<CaptureReceipt>,
    requested: usize,
}
impl CaptureLedger {
    /// Bevy allows one request per render target in an actual frame. The
    /// local proof counter can advance within that same PostUpdate call.
    fn admit(
        &mut self,
        native_frame: u32,
        proof_frame: u64,
        path: PathBuf,
        can_request: bool,
    ) -> Option<(CaptureReceipt, bool)> {
        if let Some(old) = self
            .last
            .as_ref()
            .filter(|r| r.native_frame == native_frame)
        {
            return Some((old.clone(), false));
        }
        if !can_request {
            return None;
        }
        let receipt = CaptureReceipt {
            native_frame,
            proof_frame,
            path,
        };
        self.last = Some(receipt.clone());
        self.requested += 1;
        Some((receipt, true))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkProofMode {
    Visual,
    Trace,
}
fn proof_mode(
    value: &std::ffi::OsStr,
    product: bool,
    shipping: bool,
    _trace_build: bool,
) -> Result<WalkProofMode, String> {
    if product || shipping {
        return Err("road walk proof is explicit development-only".into());
    }
    match value.to_str() {
        Some("1") => Ok(WalkProofMode::Visual),
        // The same low-overhead walk route works in normal and diagnostic builds.
        Some("trace") => Ok(WalkProofMode::Trace),
        _ => Err("road walk proof requires explicit 1 or trace".into()),
    }
}
#[derive(Resource)]
pub(super) struct WalkProof {
    mode: WalkProofMode,
    trace_armed: bool,
    trace_route_complete: bool,
    start: Instant,
    observed_start: Option<Instant>,
    walk_start: Option<Instant>,
    last_ready_report: Instant,
    manual_frames: u64,
    manual_interaction: bool,
    queued_this: bool,
    queued_dt_s: Option<f64>,
    script_this: bool,
    physical_this: Option<PhysicalOffer>,
    raw_this: (bool, Vec2, bool),
    finished: bool,
    asked: bool,
    slot: PathBuf,
    size: String,
    log: Option<BufWriter<std::fs::File>>,
    out: PathBuf,
    route: Vec<DVec3>,
    at: usize,
    counts: WalkCount,
    capture_press: bool,
    offered_this: bool,
    enabled_this: bool,
    paused_this: bool,
    sample_shots: usize,
    event_shots: usize,
    pending: Arc<AtomicUsize>,
    complete: Arc<AtomicUsize>,
    captures: CaptureLedger,
    final_capture: Option<CaptureReceipt>,
    finishing: Option<(Instant, bool)>,
    last_sample_distance: f64,
}
fn absent(p: &Path) -> bool {
    matches!(std::fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

pub(super) fn install(app: &mut App, root: &Path, product: bool) -> Result<(), String> {
    let Some(value) = std::env::var_os(FLAG) else {
        return Ok(());
    };
    let mode = proof_mode(
        value.as_os_str(),
        product,
        cfg!(feature = "shipping"),
        cfg!(feature = "perf-chrome-trace"),
    )?;
    for flag in [
        "FOREST_STATION_NATIVE_QA",
        "FOREST_PLANET_GENERATION_V2",
        "FOREST_FIELDBOOK",
        "FOREST_FIELDBOOK_PAGED_GROUND",
    ] {
        if std::env::var(flag).as_deref() != Ok("1") {
            return Err(format!("road walk requires {flag}=1"));
        }
    }
    if std::env::var("FOREST_SESSION_NETWORK_SCOPE").as_deref() != Ok("local")
        || [
            "FOREST_SESSION_ROLE",
            "FOREST_STATION_NATIVE_AUTOPROOF",
            "FOREST_STATION_NATIVE_SAVE_CREATE",
            "FOREST_STATION_NATIVE_SAVE_RESTORE",
            "FOREST_LIFE_PROOF",
            "FOREST_GLOBAL_PROOF",
            "FOREST_BOOK_PAGED_HOST_SLOT",
            "FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT",
        ]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        return Err(
            "road walk requires isolated fresh local Fieldbook Solo without other proofs".into(),
        );
    }
    let size = std::env::var("FOREST_PLANET_SIZE").map_err(|_| "missing selected V2 size")?;
    if !matches!(size.as_str(), "small" | "medium" | "large") {
        return Err("invalid V2 size".into());
    }
    let slot = PathBuf::from(
        std::env::var_os("FOREST_BOOK_PAGED_V2_SOLO_SLOT").ok_or("missing dedicated V2 slot")?,
    );
    let out = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if slot.file_name().and_then(|v| v.to_str()) != Some(SLOT)
        || slot.parent().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&out)
        || !absent(&slot)
        || !out
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.starts_with("road-walk-"))
    {
        return Err(
            "road walk requires a new private road-walk-* run and absent exact checkpoint".into(),
        );
    }
    if !root
        .file_name()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.contains("500k"))
        || !root.join(".fleet-500k-preflight.json").is_file()
    {
        return Err("road walk requires verified private 500k asset stage".into());
    }
    let economy = ForestEconomy::load_for_extended(root, true)?;
    if economy.sandbox() || economy.persistence_terms().0.to_bits() != 500_000f64.to_bits() {
        return Err("road walk requires ordinary non-Sandbox 500k economy".into());
    }
    let log = if mode == WalkProofMode::Trace {
        let seconds = std::env::var("FOREST_PERF_BOUNDED_SECONDS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let frames = PathBuf::from(
            std::env::var_os("FOREST_PERF_FRAMES")
                .ok_or("trace walk requires explicit private frame CSV")?,
        );
        if !seconds.is_some_and(|s| (8..=12).contains(&s))
            || !frames.is_absolute()
            || frames.parent().and_then(|p| p.canonicalize().ok()).as_ref() != Some(&out)
            || !absent(&frames)
        {
            return Err("trace walk requires bounded 8..12s and absent private frame CSV".into());
        }
        None
    } else {
        let mut log = BufWriter::new(
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(out.join("walk-frames.tsv"))
                .map_err(|e| e.to_string())?,
        );
        writeln!(log,"frame\telapsed_ms\tframe_real_dt_s\tqueued_dt_s\tconfirmed_body\tconfirmed_heading\tconfirmed_camera_forward\tdistance_m\tnet_m\tinput_enabled\tinput_paused\tinput_offered\tqueue_present\tphysical_pre_script\traw_wasd_mouse_heat\tmanual_interaction\tscripted_this\tworld_camera\tworld_layer\tcenter\tground\tsnow_usable\tobject_current\towner_foot_current\troad_ack_current\tsnow_exact\tsnow_dirty\tstream_tick\tstream_active\tstream_desired\troad_worker_busy\tbridge_key\tbridge_applied\troad_applied\tother_active_cameras\troad_error").map_err(|e|e.to_string())?;
        log.flush().map_err(|e| e.to_string())?;
        Some(log)
    };
    app.insert_resource(WalkProof {
        mode,
        trace_armed: false,
        trace_route_complete: false,
        start: Instant::now(),
        observed_start: None,
        walk_start: None,
        last_ready_report: Instant::now(),
        manual_frames: 0,
        manual_interaction: false,
        queued_this: false,
        queued_dt_s: None,
        script_this: false,
        physical_this: None,
        raw_this: (false, Vec2::ZERO, false),
        finished: false,
        asked: false,
        slot,
        size,
        log,
        out,
        route: Vec::new(),
        at: 0,
        counts: default(),
        capture_press: false,
        offered_this: false,
        enabled_this: false,
        paused_this: false,
        sample_shots: 0,
        event_shots: 0,
        pending: default(),
        complete: default(),
        captures: default(),
        final_capture: None,
        finishing: None,
        last_sample_distance: -10.,
    });
    app.add_systems(
        Update,
        capture_input
            .after(native_fresh_homebase_view)
            .before(native_session_input),
    )
    .add_systems(
        Update,
        steer
            .after(native_session_input)
            .before(native_session_dispatch),
    )
    .add_systems(
        PostUpdate,
        observe
            .after(native_book::NativeBookVisibilityReady)
            .after(cozy_menu::loading::Paint)
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
    Ok(())
}

fn confirmed_pose(world: &World) -> Option<transport::BodyPose> {
    let play = world.get_resource::<NativeSessionPlay>()?;
    play.controls.hud(&play.bridge).ok()?.confirmed_local_pose
}
fn confirmed_body(world: &World) -> Option<DVec3> {
    confirmed_pose(world).map(|p| DVec3::from_array(p.foot_body))
}
fn route(world: &World, body: DVec3) -> Result<Vec<DVec3>, String> {
    let p = world.resource::<NativeSessionPlay>();
    let plan =
        native_homebase::ready_plan(world, &p.bridge).ok_or("actual Homebase plan missing")?;
    let view = world.resource::<WorldView>();
    let points = plan.access_ground();
    let nearest = points
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(body)
                .total_cmp(&b.distance_squared(body))
        })
        .map(|(i, _)| i)
        .ok_or("actual Homebase access missing")?;
    if points[nearest].distance(body) > 6. {
        return Err("actual body too far from verified access route".into());
    }
    let mut route = points[nearest..].to_vec();
    let entry = route.last().ok_or("actual access empty")?.normalize();
    let road = view
        .layout
        .roads()
        .iter()
        .find(|r| r.id == plan.access_road())
        .ok_or("actual access road missing")?;
    let end = if entry.distance(road.start.normalize()) >= entry.distance(road.end.normalize()) {
        road.start.normalize()
    } else {
        road.end.normalize()
    };
    let angle = entry.dot(end).clamp(-1., 1.).acos();
    let distance = angle * view.terrain.radius_m();
    if !distance.is_finite() || distance < 12. {
        return Err("actual access road too short for proof".into());
    }
    let tangent = (end - entry * entry.dot(end))
        .try_normalize()
        .ok_or("invalid actual road tangent")?;
    let length = distance.min(40.);
    for i in 1..=(length / 2.).floor() as usize {
        let theta = (2. * i as f64) / view.terrain.radius_m();
        let d = entry * theta.cos() + tangent * theta.sin();
        let s = view.terrain.sample(d).ok_or("missing actual road ground")?;
        let proximity = view
            .layout
            .road_proximity(road.id, d)
            .ok_or("missing actual road corridor")?;
        if s.water_surface_radius_m.is_some()
            || s.slope_radians() > 35f64.to_radians()
            || proximity.centerline_distance_m > proximity.half_width_m
        {
            return Err("actual selected road corridor is unsafe".into());
        }
        route.push(s.ground_position());
    }
    println!(
        "ROAD_WALK actual_route road={:?} access_points={} route_points={} road_length_m={length:.2}",
        road.id,
        points.len(),
        route.len()
    );
    Ok(route)
}

// One normal capture click is injected into the existing physical ButtonInput
// path only after the actual ready modal has released. It is not a heat hold,
// never changes Window.focused, Pilot.captured, controls_enabled or authority.
fn capture_input(world: &mut World) {
    let Some(proof) = world.get_resource::<WalkProof>() else {
        return;
    };
    if proof.walk_start.is_none() || proof.finishing.is_some() || proof.manual_interaction {
        return;
    }
    if world.get_resource::<Pilot>().is_none_or(|p| p.captured) {
        return;
    }
    let focused = world
        .try_query_filtered::<&Window, With<PrimaryWindow>>()
        .is_some_and(|mut q| q.single(world).is_ok_and(|w| w.focused));
    if !focused
        || native_loading::input_blocked(world)
        || !world
            .get_resource::<FieldState>()
            .is_some_and(FieldState::is_hidden)
    {
        return;
    }
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    if mouse.pressed(MouseButton::Left) {
        return;
    }
    mouse.press(MouseButton::Left);
    world.resource_mut::<WalkProof>().capture_press = true;
}
fn steer(world: &mut World) {
    let Some(proof) = world.get_resource::<WalkProof>() else {
        return;
    };
    let was_press = proof.capture_press;
    let observed = proof.observed_start.is_some() && proof.finishing.is_none();
    let raw_keys = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| {
            [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]
                .into_iter()
                .any(|key| k.pressed(key))
        });
    let raw_motion = world
        .get_resource::<AccumulatedMouseMotion>()
        .map_or(Vec2::ZERO, |m| m.delta);
    let raw_heat = !was_press
        && world
            .get_resource::<ButtonInput<MouseButton>>()
            .is_some_and(|m| m.pressed(MouseButton::Left));
    if was_press {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
    }
    let body = confirmed_body(world);
    let pilot = world
        .get_resource::<Pilot>()
        .map(|p| (p.dir, p.heading, p.captured));
    world.resource_scope(|world, mut proof: Mut<WalkProof>| {
        proof.capture_press = false;
        proof.offered_this = false;
        proof.enabled_this = false;
        proof.paused_this = true;
        proof.queued_this = false;
        proof.queued_dt_s = None;
        proof.script_this = false;
        proof.physical_this = None;
        proof.raw_this = (raw_keys, raw_motion, raw_heat);
        let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>() else {
            return;
        };
        let Some((frame, dt)) = play.queued.as_mut() else {
            if observed && (raw_keys || raw_heat) {
                proof.manual_interaction = true;
                proof.manual_frames += 1;
            }
            if observed {
                proof.counts.blocked += 1;
            }
            return;
        };
        proof.queued_this = true;
        proof.queued_dt_s = Some(*dt);
        proof.enabled_this = frame.local.controls_enabled;
        proof.paused_this = frame.simulation_paused;
        let physical = PhysicalOffer::from_input(&frame.local);
        proof.physical_this = Some(physical);
        if !observed {
            return;
        }
        // A real queued physical offer or raw held key/heat indicates user
        // interaction. Raw mouse alone may be OS capture-settle motion; keep
        // it in the evidence and never claim that it proves human input.
        if physical.interactive() || raw_keys || raw_heat {
            proof.manual_interaction = true;
            proof.manual_frames += 1;
        }
        let allowed = frame.local.controls_enabled
            && !frame.simulation_paused
            && !frame.local.shop_open
            && frame.local.shop.is_none();
        if !allowed {
            proof.counts.blocked += 1;
            return;
        }
        if proof.manual_interaction {
            proof.offered_this = physical.walk();
            if proof.offered_this {
                proof.counts.offered += 1;
            }
            return;
        }
        if proof.walk_start.is_none()
            || proof.trace_route_complete
            || (!was_press && raw_motion.length_squared() > 0. && pilot.is_some_and(|p| p.2))
        {
            return;
        }
        let (Some(body), Some((dir, ahead, _))) = (body, pilot) else {
            return;
        };
        while proof
            .route
            .get(proof.at)
            .is_some_and(|target| target.normalize().distance(dir) * body.length() < 0.65)
        {
            proof.at += 1;
        }
        let Some(target) = proof.route.get(proof.at).copied() else {
            return;
        };
        let Some(to) = (target - dir * target.dot(dir)).try_normalize() else {
            return;
        };
        let off = ahead.cross(to).dot(-dir).atan2(ahead.dot(to));
        frame.local.movement = MovementInput {
            forward: if off.abs() < 0.22 { 0.65 } else { 0. },
            yaw_rad: off.clamp(-1.5 * *dt, 1.5 * *dt),
            ..default()
        };
        frame.local.heat_held = false;
        proof.script_this = true;
        proof.offered_this = frame.local.movement.forward > 0.;
        if proof.offered_this {
            proof.counts.offered += 1;
            if proof.mode == WalkProofMode::Trace && !proof.trace_armed {
                proof.trace_armed = true;
                println!(
                    "ROAD_WALK_TRACE first_admitted_forward native_frame={:?} elapsed_ms={}",
                    world.get_resource::<FrameCount>().map(|f| f.0),
                    proof.start.elapsed().as_millis()
                );
                // The perf owner records its exact CSV frame index on Last;
                // Bevy FrameCount itself is not that CSV index.
                crate::forest_perf_probe::arm_hd_walk_capture();
            }
        }
    });
}
fn capture(world: &mut World, proof: &mut WalkProof, kind: &str) -> Option<CaptureReceipt> {
    if proof.mode != WalkProofMode::Visual {
        return None;
    }
    let Some(native_frame) = world.get_resource::<FrameCount>().map(|f| f.0) else {
        eprintln!("ROAD_WALK screenshot_unavailable reason=missing_actual_frame_count kind={kind}");
        return None;
    };
    let path = proof
        .out
        .join(format!("walk-{:06}-{kind}.png", proof.counts.frames));
    // Keep one of the bounded in-flight slots for a genuinely distinct final
    // frame. The same-frame case reuses even when all slots are occupied.
    let limit = if kind == "final" { 3 } else { 2 };
    let can_request = proof.pending.load(Ordering::Acquire) < limit && absent(&path);
    let (receipt, new) =
        proof
            .captures
            .admit(native_frame, proof.counts.frames, path, can_request)?;
    if !new {
        println!(
            "ROAD_WALK screenshot_reused native_frame={} frame={} kind={kind} existing_frame={} path={:?}",
            native_frame, proof.counts.frames, receipt.proof_frame, receipt.path
        );
        return Some(receipt);
    }
    let file = receipt.path.clone();
    let pending = proof.pending.clone();
    let complete = proof.complete.clone();
    let frame = receipt.proof_frame;
    pending.fetch_add(1, Ordering::AcqRel);
    println!(
        "ROAD_WALK screenshot_requested frame={frame} kind={kind} native_frame={native_frame}"
    );
    world.spawn(Screenshot::primary_window()).observe(move |event:On<ScreenshotCaptured>|{
        let(w,h)=(event.image.width(),event.image.height());
        let path_was_absent=absent(&file);
        if path_was_absent{save_to_disk(file.clone())(event);}
        if path_was_absent&&std::fs::metadata(&file).is_ok_and(|m|m.is_file()&&m.len()>0){
            complete.fetch_add(1,Ordering::AcqRel);
            println!("ROAD_WALK screenshot_complete frame={frame} width={w} height={h} path={file:?} native_frame={native_frame}");
        }else{eprintln!("ROAD_WALK screenshot_failed frame={frame} native_frame={native_frame} path={file:?}");}
        pending.fetch_sub(1,Ordering::AcqRel);
    });
    Some(receipt)
}
/// Called only by the actual bounded perf owner at its normal trace cutoff;
/// counters describe the actual scripted movement prefix, not visual PASS.
pub(super) fn hd_walk_trace_summary(proof: Option<&WalkProof>, reason: &str) -> bool {
    let Some(p) = proof.filter(|p| p.mode == WalkProofMode::Trace) else {
        return false;
    };
    let c = &p.counts;
    let valid_route = p.observed_start.is_some()
        && p.trace_armed
        && !p.manual_interaction
        && !p.finished
        && c.offered > 0
        && c.distance > 0.1;
    println!(
        "ROAD_WALK_TRACE RESULT reason={reason:?} observed={} armed={} route_complete={} frames={} distance_m={:.3} net_m={:.3} offers={} blocked={} gate_changes={} inactive_world_frames={} road_key_changes={} manual={} elapsed_ms={} valid_route={valid_route} visual_proof=false",
        p.observed_start.is_some(),
        p.trace_armed,
        p.trace_route_complete,
        c.frames,
        c.distance,
        c.net,
        c.offered,
        c.blocked,
        c.transitions,
        c.inactive,
        c.road_revisions,
        p.manual_interaction,
        p.start.elapsed().as_millis()
    );
    valid_route
}
fn finish(world: &mut World, proof: &mut WalkProof, ok: bool, reason: &str) {
    if proof.mode == WalkProofMode::Trace {
        // Genuine early fault/manual/source change/timeout only. A successful
        // route never exits ahead of the actual bounded trace owner cutoff.
        proof.finished = true;
        let _ = hd_walk_trace_summary(Some(proof), reason);
        world.write_message(AppExit::error());
        return;
    }
    if proof.finishing.is_some() {
        return;
    }
    let c = &proof.counts;
    println!(
        "ROAD_WALK RESULT sufficient={ok} reason={reason:?} frames={} distance_m={:.3} net_m={:.3} input_offered={} blocked={} gate_changes={} inactive_world_frames={} road_key_changes={} screenshot_completed={} manual_frames={} manual_interaction={} (visual inspection pending)",
        c.frames,
        c.distance,
        c.net,
        c.offered,
        c.blocked,
        c.transitions,
        c.inactive,
        c.road_revisions,
        proof.complete.load(Ordering::Acquire),
        proof.manual_frames,
        proof.manual_interaction
    );
    if let Some(log) = proof.log.as_mut() {
        let _ = log.flush();
    }
    proof.finishing = Some((Instant::now(), ok));
    proof.final_capture = capture(world, proof, "final");
}
fn observe(world: &mut World) {
    world.resource_scope(|world,mut proof:Mut<WalkProof>|{
        if proof.finished{return;}
        if let Some((at,ok))=proof.finishing {
            if proof.pending.load(Ordering::Acquire)==0||at.elapsed()>Duration::from_secs(8){
                let captures=proof.complete.load(Ordering::Acquire);let pending=proof.pending.load(Ordering::Acquire);
                let requested=proof.captures.requested;
                let final_saved=proof.final_capture.as_ref().is_some_and(|r|std::fs::metadata(&r.path).is_ok_and(|m|m.is_file()&&m.len()>0));
                println!("ROAD_WALK EXIT complete={captures} missing={pending} requested={requested} final_saved={final_saved}");proof.finished=true;
                world.write_message(if ok&&captures>0&&pending==0&&captures==requested&&final_saved{AppExit::Success}else{AppExit::error()});
            }return;
        }
        if !absent(&proof.slot){finish(world,&mut proof,false,"private save unexpectedly created");return;}
        if proof.start.elapsed()>Duration::from_secs(600){finish(world,&mut proof,false,"total proof deadline");return;}
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.fatal_visual||p.bridge.fault().is_some()){
            finish(world,&mut proof,false,"actual native fault");return;
        }
        if !proof.asked&&world.get_resource::<ForestBookAccess>().is_some_and(|a|!a.busy&&!a.can_continue&&a.fresh_solo.ready())
            &&world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden())&&!native_loading::input_blocked(world){
            proof.asked=true;println!("ROAD_WALK actual_start_solo_intent=true");world.write_message(FieldIntent::StartSolo);return;
        }
        let (phase,loading_epoch,active_slot)=native_book::autoproof_phase(world);
        let play=world.get_resource::<NativeSessionPlay>();
        let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>();
        let body=confirmed_body(world);
        let hidden=world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden);
        let cover=native_loading::input_blocked(world);
        let exact_solo=play.zip(owner).is_some_and(|(p,o)|p.bridge.role()==SessionRole::Solo&&p.normal_tree_tag.is_some()
            &&p.bridge.profile().selected_size().is_some_and(|s|s.version()==2&&s.size().key()==proof.size.as_str())
            &&p.bridge.station_solo_world()==Some(o.world_identity())&&!p.bridge.station_solo_pending());
        let released=phase=="released_slot"&&active_slot&&!loading_epoch&&exact_solo&&hidden&&!cover&&body.is_some();
        if proof.last_ready_report.elapsed()>Duration::from_secs(2)&&(proof.mode==WalkProofMode::Visual||proof.observed_start.is_none()){
            let save_ready=if proof.mode==WalkProofMode::Visual{if native_book::autoproof_current(world,&proof.slot,&proof.size){"true"}else{"false"}}else{"not_checked"};
            println!("ROAD_WALK readiness phase={phase} active_slot={active_slot} loading_epoch={loading_epoch} cover={cover} hidden={hidden} exact_solo={exact_solo} body={} save_ready={save_ready} observed={} scripted_route={} manual={} elapsed_ms={}",body.is_some(),proof.observed_start.is_some(),proof.walk_start.is_some(),proof.manual_interaction,proof.start.elapsed().as_millis());
            proof.last_ready_report=Instant::now();
        }
        if proof.observed_start.is_none(){
            if !released{return;}
            proof.observed_start=Some(Instant::now());
            if proof.physical_this.is_some_and(PhysicalOffer::interactive)||proof.raw_this.0||proof.raw_this.2{
                proof.manual_interaction=true;proof.manual_frames+=1;
            }
            println!("ROAD_WALK passive_frame_observation_begin");let _=capture(world,&mut proof,"before");
        }
        // Diagnostic observation continues through the very gates under test.
        if !exact_solo {finish(world,&mut proof,false,"selected Solo owner changed");return;}
        if proof.walk_start.is_none()&&!proof.manual_interaction&&released {
            if let Some(body)=body&&native_homebase::ready_plan(world,&world.resource::<NativeSessionPlay>().bridge).is_some(){
                match route(world,body){Ok(r)=>{proof.route=r;proof.walk_start=Some(Instant::now());
                    if proof.mode==WalkProofMode::Trace{println!("ROAD_WALK_TRACE route_start native_frame={:?} elapsed_ms={}",world.get_resource::<FrameCount>().map(|f|f.0),proof.start.elapsed().as_millis());}
                    else{println!("ROAD_WALK verified_route_auto_offer_begin");}},Err(e)=>{if proof.counts.frames%120==0{println!("ROAD_WALK route_wait reason={e:?}");}}}
            }
        }
        let (Some(play),Some(stream),Some(pilot),Some(view),Some(decor),Some(road))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<GlobalStreamRender>(),world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalDecorBridge>(),world.get_resource::<NativeDecorRoad>())else{finish(world,&mut proof,false,"walking owner removed");return;};
        let pose=confirmed_pose(world);let body=pose.map(|p|DVec3::from_array(p.foot_body));
        let heading=pose.map(|p|p.heading);let camera_forward=pose.map(|p|p.camera_forward);
        let real_dt=world.get_resource::<Time<bevy::time::Real>>().map(|t|t.delta_secs_f64());
        let queued_dt=proof.queued_dt_s;
        let mut cams=world.try_query::<(Entity,&Camera,Option<&RenderLayers>,Option<&RenderTarget>,Option<&Name>,Option<&VisibleEntities>,Option<&Transform>,Has<GlobalCamera>)>().expect("camera query");
        let mut world_active=false;let mut world_layer=false;let mut active=Vec::new();
        for (e,c,l,t,n,v,tr,is_world) in cams.iter(world){
            if is_world {world_active|=c.is_active;world_layer|=c.is_active&&l.is_none_or(|l|l.intersects(&RenderLayers::layer(0)));}
            if proof.mode==WalkProofMode::Visual&&(c.is_active||is_world){active.push(format!("{e:?}:{:?}:active={}:order={}:clear={:?}:target={t:?}:layers={l:?}:viewport={:?}:visible_count={:?}:camera_pose={:?}",n.map(Name::as_str),c.is_active,c.order,c.clear_color,c.physical_viewport_size(),v.map(|v|v.entities.values().map(Vec::len).sum::<usize>()),tr.map(|t|(t.translation,t.rotation))));}
        }
        let key=decor.decor().presentation_key();let applied=decor.applied_presentation();
        let gates=Gates{camera:world_active,layer:world_layer,center:view.center.is_some(),ground:native_split::primary_scene_ready(&play.bridge,stream),snow:play.scene_snow_usable(),
            objects:play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp()).is_some_and(|stamp|Some(stamp)==play.object_stamp)&&play.object_scene_frame==Some(pilot.frame)&&play.object_guest_session==play.bridge.guest_session(),
            foot:normal_foot_is_current(play,pilot,stream,Some(decor),world.get_resource(),world.get_resource()),road_ack:key.is_some()&&key==applied&&key==road.applied};
        let changed=match proof.counts.frame(body,gates.clone(),key){Ok(v)=>v,Err(e)=>{finish(world,&mut proof,false,&e);return;}};
        if proof.mode==WalkProofMode::Trace{
            if proof.manual_interaction{finish(world,&mut proof,false,"manual/mixed input in controlled trace");return;}
            if !hidden||cover{finish(world,&mut proof,false,"actual trace route left local play mode");return;}
            if proof.counts.distance>=WALK_LIMIT||(proof.walk_start.is_some()&&proof.at>=proof.route.len()){
                proof.trace_route_complete=true;
            }
            // No TSV/debug-string construction, screenshots or early normal
            // exit. Real FrameTrace records its distinct lower-overhead CSV.
            return;
        }
        let c=&proof.counts;let (frame,distance,net)=(c.frames,c.distance,c.net);let elapsed=proof.observed_start.unwrap().elapsed().as_millis();
        let (enabled,paused,offered)=(proof.enabled_this,proof.paused_this,proof.offered_this);
        let (queued,physical,raw,manual,scripted)=(proof.queued_this,proof.physical_this,proof.raw_this,proof.manual_interaction,proof.script_this);
        let write=writeln!(proof.log.as_mut().expect("visual evidence log"),"{frame}\t{elapsed}\t{real_dt:?}\t{queued_dt:?}\t{body:?}\t{heading:?}\t{camera_forward:?}\t{distance:.4}\t{net:.4}\t{enabled}\t{paused}\t{offered}\t{queued}\t{physical:?}\t{raw:?}\t{manual}\t{scripted}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{key:?}\t{applied:?}\t{:?}\t{:?}\t{:?}",gates.camera,gates.layer,gates.center,gates.ground,gates.snow,gates.objects,gates.foot,gates.road_ack,play.snow_ready,play.pending.len(),stream.stats().ticks,stream.stats().active_chunks,stream.stats().desired_chunks,road.async_mesh.busy(),road.applied,active,road.last_error);
        if write.is_err(){finish(world,&mut proof,false,"walk evidence write failed");return;}
        if frame<=10||frame%30==0{if proof.log.as_mut().expect("visual evidence log").flush().is_err(){finish(world,&mut proof,false,"walk evidence flush failed");return;}}
        if changed&&proof.event_shots<MAX_EVENT_SHOTS{proof.event_shots+=1;let _=capture(world,&mut proof,"gate-change");let _=proof.log.as_mut().expect("visual evidence log").flush();}
        else if (frame%12==0||distance-proof.last_sample_distance>=1.5)&&proof.sample_shots<MAX_SAMPLE_SHOTS{
            proof.sample_shots+=1;proof.last_sample_distance=distance;let _=capture(world,&mut proof,"sample");
        }
        let c=&proof.counts;
        if c.distance>=WALK_LIMIT||(!proof.manual_interaction&&proof.walk_start.is_some()&&proof.at>=proof.route.len())||proof.observed_start.unwrap().elapsed()>Duration::from_secs(100){
            let sufficient=c.distance>=MIN_WALK&&c.net>=MIN_WALK&&c.offered>=20&&c.road_revisions>=2;
            finish(world,&mut proof,sufficient,if sufficient&&manual{"actual manual/mixed walk; not scripted A/B"}else if sufficient{"actual scripted walk and multiple road keys observed"}else{"insufficient real walk or road-key crossings"});
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gates(active: bool) -> Gates {
        Gates {
            camera: active,
            layer: active,
            center: active,
            ground: true,
            snow: true,
            objects: true,
            foot: active,
            road_ack: active,
        }
    }
    #[test]
    fn trace_mode_accepts_both_normal_and_diagnostic_development_builds() {
        use std::ffi::OsStr;
        assert_eq!(
            proof_mode(OsStr::new("1"), false, false, false).unwrap(),
            WalkProofMode::Visual
        );
        for trace_build in [false, true] {
            assert_eq!(
                proof_mode(OsStr::new("trace"), false, false, trace_build).unwrap(),
                WalkProofMode::Trace
            );
        }
        for (product, shipping, trace_build) in [
            (true, false, true),
            (true, false, false),
            (false, true, true),
            (false, true, false),
        ] {
            assert!(proof_mode(OsStr::new("trace"), product, shipping, trace_build).is_err());
        }
        assert!(proof_mode(OsStr::new("0"), false, false, true).is_err());
    }
    #[test]
    fn one_actual_screenshot_receipt_per_native_frame_even_when_local_count_changes() {
        let mut book = CaptureLedger::default();
        let (first, new) = book.admit(41, 0, "before.png".into(), true).unwrap();
        assert!(new);
        let (reused, new) = book.admit(41, 1, "sample.png".into(), false).unwrap();
        assert!(!new);
        assert_eq!(reused, first);
        let (final_reuse, new) = book.admit(41, 1, "final.png".into(), true).unwrap();
        assert!(!new);
        assert_eq!(final_reuse, first);
        assert_eq!(book.requested, 1);
        assert!(book.admit(42, 1, "final.png".into(), false).is_none());
        assert_eq!(book.requested, 1);
        let (next, new) = book.admit(42, 2, "final.png".into(), true).unwrap();
        assert!(new);
        assert_ne!(next, first);
        assert_eq!(book.requested, 2);
    }
    #[test]
    fn queued_physical_offer_detects_look_independently_of_walk() {
        let mut i = RuntimeInput::default();
        let neutral = PhysicalOffer::from_input(&i);
        assert!(!neutral.interactive());
        assert!(!neutral.walk());
        i.movement.yaw_rad = 0.1;
        let look = PhysicalOffer::from_input(&i);
        assert!(look.interactive());
        assert!(!look.walk());
        i.movement.right = 0.5;
        assert!(PhysicalOffer::from_input(&i).walk());
    }
    #[test]
    fn only_actual_body_steps_count_distance_and_gate_edges() {
        let mut c = WalkCount::default();
        assert!(!c.frame(Some(DVec3::ZERO), gates(true), None).unwrap());
        assert!(c.frame(Some(DVec3::X), gates(false), None).unwrap());
        assert_eq!(c.inactive, 1);
        assert!(!c.frame(Some(DVec3::X), gates(false), None).unwrap());
        assert_eq!(c.distance, 1.);
        assert!(c.frame(Some(DVec3::X * 2.), gates(true), None).unwrap());
        assert_eq!(c.transitions, 2);
        assert_eq!(c.net, 2.);
        assert!(c.frame(Some(DVec3::X * 10.), gates(true), None).is_err());
    }
}
