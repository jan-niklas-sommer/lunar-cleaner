//! E63/E86 game-only listening route. It reuses the E134 actual native buy,
//! support/seat and camera setup; no audio/vehicle/physics production edits.
use crate::vehicles::gearbox::RoadGearboxes;
use super::*;
use crate::{audio::engines::EngineConfig, automation::drivers::Helpers};
use std::time::{SystemTime, UNIX_EPOCH};
pub(super) const CASE: &str = "e63:engine-audition";
const READY: &[u8] = b"E63_GAME_CAPTURE_READY\n";
const CSV: &str = "utc_ms,real_s,kind,id,stage,driver,cockpit,listener_dist_m,speed_m_s,rpm,load,gear,target,shift_seq,shift_remaining_s,throttle,working,energy\n";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Idle,
    Forward,
    Coast,
    Reload,
    Reverse,
    Stop,
    Chase,
    Exit,
    HelperBuy,
    HelperAssign,
    HelperNear,
    HelperFar,
    HelperRecall,
    ParkedTail,
}
pub(super) struct Audition {
    stage: Stage,
    since: Instant,
    rows: Vec<String>,
    marks: Vec<String>,
    last_sample: Option<Instant>,
    last_seq: Option<u32>,
    last_rpm: f32,
    shift: Option<(u32, f32, i8)>,
    drop_seen: bool,
    steady: Option<Instant>,
    results: BTreeSet<&'static str>,
    helper_debit: f64,
    helper_price: f64,
    near_distance: f64,
    far_distance: f64,
}
impl Default for Audition {
    fn default() -> Self {
        Self {
            stage: Stage::Idle,
            since: Instant::now(),
            rows: vec![],
            marks: vec![],
            last_sample: None,
            last_seq: None,
            last_rpm: 0.,
            shift: None,
            drop_seen: false,
            steady: None,
            results: BTreeSet::new(),
            helper_debit: 0.,
            helper_price: 0.,
            near_distance: 0.,
            far_distance: 0.,
        }
    }
}
fn utc_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("review clock")
        .as_millis()
}
fn real_s(world: &World) -> f64 {
    world.resource::<Time<Real>>().elapsed_secs_f64()
}
fn mark(world: &World, a: &mut Audition, kind: &str, id: VehicleId, name: &str) {
    let line = format!(
        "ENGINE_AUDITION_MARK utc_ms={} real_s={:.5} kind={kind} id={} stage={name}",
        utc_ms(),
        real_s(world),
        id.0
    );
    info!("{line}");
    a.marks.push(line);
}
impl Audition {
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
    fn next(&mut self, world: &World, v: &Vehicle, stage: Stage) {
        self.stage = stage;
        self.since = Instant::now();
        self.steady = None;
        mark(world, self, v.kind.key(), v.id, stage.name());
    }
    fn stable(&mut self, yes: bool, secs: f64) -> bool {
        if !yes {
            self.steady = None;
            return false;
        }
        self.steady
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64()
            >= secs
    }
}
impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Idle => "cabin_idle",
            Self::Forward => "cabin_forward",
            Self::Coast => "cabin_coast",
            Self::Reload => "cabin_reload",
            Self::Reverse => "cabin_brake_reverse",
            Self::Stop => "cabin_throttle_release",
            Self::Chase => "seated_chase_visual",
            Self::Exit => "actual_exit",
            Self::HelperBuy => "helper_purchase",
            Self::HelperAssign => "helper_assignment",
            Self::HelperNear => "exterior_helper_near",
            Self::HelperFar => "exterior_helper_far_walk",
            Self::HelperRecall => "exterior_helper_recall",
            Self::ParkedTail => "parked_engine_tail",
        }
    }
}
fn ready_path() -> Option<PathBuf> {
    std::env::var_os("EISPLANET_REVIEW_AUDIO_READY").map(PathBuf::from)
}
pub(super) fn ready() -> bool {
    ready_path().is_some_and(|p| regular(&p) && fs::read(&p).is_ok_and(|b| b == READY))
}
pub(super) fn eligible(png: &Path) -> bool {
    let Some(id) = crate::playtest_report::build_id() else {
        return false;
    };
    let Some(root) = test_world::active().root() else {
        return false;
    };
    let expected = std::env::var("EISPLANET_REVIEW_ENGINE_COMMIT").ok();
    expected.as_deref() == Some(id.commit())
        && !id.version().contains("dirty")
        && std::env::var("LUNEX_AUDIO_PROBE").as_deref() == Ok("1")
        && std::env::var("EISPLANET_VOLUME").as_deref() == Ok("1")
        && crate::review_ui::size() == (1280, 720)
        && png.parent().is_some_and(|p| p == root.join("proof"))
        && ready_path().is_some_and(|p| p == root.join("audio.ready") && (absent(&p) || ready()))
        && std::env::args_os().count() == 1
}
pub(super) fn helper_item() -> ItemKey {
    ItemKey {
        category: Category::Helfer,
        key: "fahrzeughelfer".into(),
    }
}
pub(super) fn before_entry(world: &World, r: &mut Review, v: &Vehicle) {
    if let Some(a) = r.engine.as_mut() {
        a.last_seq = None;
        a.last_rpm = 0.;
        a.shift = None;
        a.drop_seen = false;
        mark(world, a, v.kind.key(), v.id, "before_actual_seat");
    }
}
pub(super) fn chase_seated(world: &World, r: &mut Review, v: &Vehicle) {
    if let Some(a) = r.engine.as_mut() {
        mark(
            world,
            a,
            v.kind.key(),
            v.id,
            "seated_chase_visual_audio_cabin",
        );
    }
}
pub(super) fn begin_cabin(world: &World, r: &mut Review, v: &Vehicle) {
    if let Some(a) = r.engine.as_mut() {
        a.next(world, v, Stage::Idle);
    }
}
fn sample_actual(
    world: &mut World,
    r: &Review,
    a: &mut Audition,
    v: &Vehicle,
) -> Option<(crate::vehicles::gearbox::RoadTelemetry, f64)> {
    let t = *world.resource::<RoadGearboxes>().get(v.id)?;
    let (_, _, _, eye) = camera(world)?;
    let distance = eye.distance(v.pos);
    let own = seated(world, r, v);
    let cockpit = world.resource::<CockpitView>().active && own;
    if !distance.is_finite()
        || [
            t.rpm,
            t.load,
            t.speed_m_s,
            t.shift_remaining_s,
            v.intent.throttle,
        ]
        .iter()
        .any(|x| !x.is_finite())
        || !v.energy.is_finite()
    {
        return None;
    }
    let driver = if own {
        "own"
    } else if v.driver == Some(Driver::Helper) {
        "helper"
    } else {
        "none"
    };
    let changed = a.last_seq != Some(t.shift_seq);
    if changed
        || a.last_sample
            .is_none_or(|at| at.elapsed().as_secs_f64() >= 0.075)
    {
        if a.rows.len() < 3200 {
            a.rows.push(format!(
                "{},{:.6},{},{},{},{},{},{:.5},{:.5},{:.3},{:.5},{},{},{},{:.5},{:.3},{},{:.5}",
                utc_ms(),
                real_s(world),
                v.kind.key(),
                v.id.0,
                a.stage.name(),
                driver,
                cockpit,
                distance,
                t.speed_m_s,
                t.rpm,
                t.load,
                t.gear,
                t.target_gear,
                t.shift_seq,
                t.shift_remaining_s,
                v.intent.throttle,
                v.working,
                v.energy
            ));
        }
        a.last_sample = Some(Instant::now());
    }
    if changed
        && a.stage == Stage::Forward
        && own
        && t.gear > 0
        && t.target_gear > t.gear
        && t.shift_remaining_s > 0.
        && t.load.abs() < 0.01
    {
        a.shift = Some((t.shift_seq, a.last_rpm, t.target_gear));
        a.drop_seen = false;
        mark(world, a, v.kind.key(), v.id, "actual_forward_upshift_begin");
    }
    if let Some((seq, rpm, target)) = a.shift {
        if t.shift_seq == seq
            && t.gear == target
            && !t.shifting()
            && rpm - t.rpm > 35.
            && !a.drop_seen
        {
            a.drop_seen = true;
            mark(
                world,
                a,
                v.kind.key(),
                v.id,
                "actual_forward_upshift_rpm_drop",
            );
        }
    }
    a.last_seq = Some(t.shift_seq);
    a.last_rpm = t.rpm;
    Some((t, distance))
}
fn named_shot(world: &mut World, r: &mut Review, v: &Vehicle, suffix: &str) -> bool {
    shot(world, r, &format!("{}-{}.png", v.kind.key(), suffix), false)
}
/// Native observer mouse motion only, using the existing real Walk controller.
/// Keep the running actual external model in the viewing frustum during the
/// distance listen. No camera transform or player pose is written here.
fn face_external(world: &mut World, v: &Vehicle) -> bool {
    let Some((entity, transform, _, eye)) = camera(world) else {
        return false;
    };
    let target = v.pos + v.pos.normalize() * v.kind.hull_radius_m() * 0.45;
    let up = eye.normalize();
    let current = transform.forward().as_dvec3();
    let desired = (target - eye).normalize_or_zero();
    let from = (current - up * current.dot(up)).normalize_or_zero();
    let to = (desired - up * desired.dot(up)).normalize_or_zero();
    if from.length_squared() < 0.5 || to.length_squared() < 0.5 {
        return false;
    }
    let yaw = up.dot(from.cross(to)).atan2(from.dot(to));
    let pitch = current.dot(up).clamp(-1., 1.).asin() - desired.dot(up).clamp(-1., 1.).asin();
    if yaw.abs() > 0.03 || pitch.abs() > 0.03 {
        let sense = crate::player::controller::SENSITIVITY
            * world
                .resource::<crate::preferences::Preferences>()
                .mouse_sensitivity as f64;
        if sense.is_finite() && sense > 0. {
            world.write_message(MouseMotion {
                delta: Vec2::new(
                    (-yaw / sense).clamp(-220., 220.) as f32,
                    (pitch / sense).clamp(-180., 180.) as f32,
                ),
            });
        }
    }
    let Some((model, _, _)) = model(world, v.id) else {
        return false;
    };
    let Some(centre) = world.get::<GlobalTransform>(model) else {
        return false;
    };
    world
        .get::<Camera>(entity)
        .and_then(|cam| {
            cam.world_to_viewport(&transform, centre.translation())
                .ok()
                .zip(cam.logical_viewport_size())
        })
        .is_some_and(|(p, s)| p.x > 0. && p.y > 0. && p.x < s.x && p.y < s.y)
}
fn run(world: &mut World, r: &mut Review, w: Entity, a: &mut Audition) -> Result<(), String> {
    let Some(v) = current(world, r) else {
        return Ok(());
    };
    if !ready() {
        return Err("game-only capture ready marker lost".into());
    }
    if a.rows.len() >= 3200 || a.age() > 35. {
        return Err(format!("native engine phase timed out: {:?}", a.stage));
    }
    let Some((t, distance)) = sample_actual(world, r, a, &v) else {
        return Ok(());
    };
    let own = seated(world, r, &v);
    let cockpit = world.resource::<CockpitView>().active;
    if matches!(
        a.stage,
        Stage::Idle | Stage::Forward | Stage::Coast | Stage::Reload | Stage::Reverse | Stage::Stop
    ) && (!own || !cockpit)
    {
        return Err("native actor/perspective changed during cabin audition".into());
    }
    match a.stage {
        Stage::Idle => {
            if a.stable(v.speed.abs() < 0.15 && t.rpm > 100. && t.load < 0.25, 1.15)
                && named_shot(world, r, &v, "cabin-idle")
            {
                hold(world, r, w, &[KeyCode::KeyW]);
                a.next(world, &v, Stage::Forward);
            }
        }
        Stage::Forward => {
            if a.drop_seen
                && t.gear >= 2
                && v.speed > 0.75
                && v.intent.throttle > 0.5
                && cabin(world, r, &v).is_some()
                && named_shot(world, r, &v, "forward-gear")
            {
                a.results.insert(if v.kind == VehicleKind::GKlasse {
                    "g_upshift"
                } else {
                    "u_upshift"
                });
                hold(world, r, w, &[]);
                a.next(world, &v, Stage::Coast);
            }
        }
        Stage::Coast => {
            if a.stable(
                v.intent.throttle.abs() < 0.01 && t.load < 0.08 && v.speed > 0.4,
                0.65,
            ) {
                a.results.insert(if v.kind == VehicleKind::GKlasse {
                    "g_coast"
                } else {
                    "u_coast"
                });
                hold(world, r, w, &[KeyCode::KeyW]);
                a.next(world, &v, Stage::Reload);
            }
        }
        Stage::Reload => {
            if a.stable(
                v.intent.throttle > 0.5 && t.load > 0.12 && v.speed > 0.4,
                0.55,
            ) {
                a.results.insert(if v.kind == VehicleKind::GKlasse {
                    "g_reload"
                } else {
                    "u_reload"
                });
                hold(world, r, w, &[KeyCode::KeyS]);
                a.next(world, &v, Stage::Reverse);
            }
        }
        Stage::Reverse => {
            if a.stable(
                v.intent.throttle < -0.5 && t.gear < 0 && v.speed < -0.4,
                1.0,
            ) {
                a.results.insert(if v.kind == VehicleKind::GKlasse {
                    "g_reverse"
                } else {
                    "u_reverse"
                });
                hold(world, r, w, &[]);
                a.next(world, &v, Stage::Stop);
            }
        }
        Stage::Stop => {
            if a.stable(v.intent.throttle.abs() < 0.01 && v.speed.abs() < 0.25, 0.55) {
                pulse(world, r, w, KeyCode::KeyC);
                a.next(world, &v, Stage::Chase);
            }
        }
        Stage::Chase => {
            if a.stable(outside(world, r, &v) && v.speed.abs() < 0.25, 0.5) {
                pulse(world, r, w, KeyCode::KeyE);
                a.next(world, &v, Stage::Exit);
            }
        }
        Stage::Exit => {
            let stable = actor(world).is_some_and(|(_, _, ground, seat)| ground && seat.is_none())
                && v.driver.is_none()
                && !cockpit
                && *world.resource::<CameraMode>() == CameraMode::Walk;
            if a.stable(stable && v.speed.abs() < 0.15 && t.rpm < 100., 1.0) {
                mark(world, a, v.kind.key(), v.id, "actual_unseated_stopped_tail");
                if v.kind == VehicleKind::GKlasse {
                    a.results.insert("g_exit");
                    r.idx += 1;
                    r.next(Phase::Place);
                } else {
                    a.results.insert("u_exit");
                    let item = helper_item();
                    a.helper_price = catalog::price(world.resource::<Balancing>(), &item)
                        .ok_or("actual helper price missing")?;
                    a.helper_debit = world.resource::<Ledger>().money;
                    let (_, pose, _, _) = actor(world).ok_or("actual unseated player missing")?;
                    world
                        .resource_mut::<Outbox>()
                        .push(ActionKind::Buy { item, at: pose.pos });
                    a.next(world, &v, Stage::HelperBuy);
                }
            }
        }
        Stage::HelperBuy => {
            let (pid, pose, _, _) = actor(world).ok_or("actual helper purchase player missing")?;
            let Some(receipt) = world
                .resource::<PurchaseFeedback>()
                .0
                .get(&pid)
                .filter(|p| p.kind == PurchaseKind::Buy(helper_item()))
            else {
                return Ok(());
            };
            if receipt.reason.is_some()
                || receipt.seq == 0
                || world.resource::<Helpers>().owned != 1
                || ((a.helper_debit - world.resource::<Ledger>().money) - a.helper_price).abs()
                    > 1e-4
            {
                return Err("actual paid helper rejected or debit mismatched".into());
            }
            let hex = world.resource::<PlanetGrid>().hex_at(pose.pos);
            if world.resource::<IceWorld>().is_complete(hex) {
                return Err("actual field under helper owner is completed".into());
            }
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::AssignDriver {
                    vehicle: v.id,
                    hex: Some(hex),
                });
            a.next(world, &v, Stage::HelperAssign);
        }
        Stage::HelperAssign => {
            if v.driver == Some(Driver::Helper)
                && world.resource::<Helpers>().assigned.contains_key(&v.id)
                && !own
                && *world.resource::<CameraMode>() == CameraMode::Walk
            {
                a.next(world, &v, Stage::HelperNear);
            }
        }
        Stage::HelperNear => {
            let cfg = world.resource::<EngineConfig>();
            let near = cfg.near_m as f64;
            if v.driver != Some(Driver::Helper) {
                return Err("real external helper lost".into());
            }
            let moving = v.speed.abs() > 0.2
                && t.rpm > 100.
                && distance < near * 0.8
                && distance > v.kind.hull_radius_m();
            let visible = face_external(world, &v);
            if a.stable(moving && visible, 0.45) && named_shot(world, r, &v, "external-helper-near")
            {
                a.near_distance = distance;
                mark(world, a, v.kind.key(), v.id, "actual_external_near_witness");
                // The observer really walks backwards; no camera/pose teleport
                // and no second speaker. End the movement before the far take.
                hold(world, r, w, &[KeyCode::KeyS]);
                a.next(world, &v, Stage::HelperFar);
            }
        }
        Stage::HelperFar => {
            let cfg = world.resource::<EngineConfig>();
            let near = cfg.near_m as f64;
            let far = cfg.far_m as f64;
            if v.driver != Some(Driver::Helper) {
                return Err("active external source lost before the actual far take".into());
            }
            if distance > near + 3. && distance < far - 3. && distance > a.near_distance + 15. {
                hold(world, r, w, &[]);
            }
            let stopped_walk = world
                .resource::<Players>()
                .get(world.resource::<LocalPlayer>().0)
                .is_some_and(|p| p.motion.velocity.length() < 0.12);
            let visible = face_external(world, &v);
            let far_audible = visible
                && distance > near + 2.
                && distance < far - 2.
                && distance > a.near_distance + 15.
                && stopped_walk
                && t.rpm > 100.
                && v.speed.abs() > 0.2;
            if a.stable(far_audible, 0.7) && shot(world, r, "", true) {
                a.far_distance = distance;
                mark(world, a, v.kind.key(), v.id, "actual_external_far_witness");
                a.results.insert("helper_distance");
                world
                    .resource_mut::<Outbox>()
                    .push(ActionKind::AssignDriver {
                        vehicle: v.id,
                        hex: None,
                    });
                a.next(world, &v, Stage::HelperRecall);
            }
        }
        Stage::HelperRecall => {
            if v.driver.is_none()
                && !world.resource::<Helpers>().assigned.contains_key(&v.id)
                && v.intent.throttle.abs() < 0.01
                && v.speed.abs() < 0.15
                && t.rpm < 100.
            {
                a.next(world, &v, Stage::ParkedTail);
            }
        }
        Stage::ParkedTail => {
            if a.stable(
                v.driver.is_none() && v.speed.abs() < 0.15 && t.rpm < 100.,
                1.4,
            ) {
                a.results.insert("helper_recall_stop");
                mark(world, a, v.kind.key(), v.id, "actual_audition_end");
                r.idx += 1;
                r.next(Phase::Complete);
            }
        }
    }
    Ok(())
}
pub(super) fn step(world: &mut World, r: &mut Review, w: Entity) {
    let mut a = r.engine.take().expect("explicit engine audition");
    let result = run(world, r, w, &mut a);
    r.engine = Some(a);
    if let Err(e) = result {
        fail(world, r, w, &e);
    }
}
pub(super) fn complete(r: &Review) -> bool {
    r.idx == 2
        && r.accepted == 6
        && regular(&r.final_png)
        && r.engine.as_ref().is_some_and(|a| {
            [
                "g_upshift",
                "u_upshift",
                "g_coast",
                "u_coast",
                "g_reload",
                "u_reload",
                "g_reverse",
                "u_reverse",
                "g_exit",
                "u_exit",
                "helper_distance",
                "helper_recall_stop",
            ]
            .into_iter()
            .all(|k| a.results.contains(k))
                && a.near_distance.is_finite()
                && a.far_distance > a.near_distance + 15.
                && a.rows.len() > 80
        })
}
pub(super) fn finish(world: &mut World, r: &mut Review, ok: bool, reason: &str) {
    let a = r.engine.as_ref().expect("explicit engine audition");
    let id = crate::playtest_report::build_id().expect("checked build identity");
    let save_free = crate::save::mode_slots(test_world::active()).is_ok_and(|s| s.is_empty())
        && absent(&r.profile.join("Eisplanet/spielstand.eis"));
    let ok = ok && complete(r) && save_free;
    let body = format!(
        "E63_NATIVE_ENGINE_AUDITION_V1\nstatus={}\ncommit={}\nversion={}\nseed={SEED}\ncompleted={}\nshots={}\nnear_m={:.4}\nfar_m={:.4}\nno_save={}\nreason={}\n{}\n{}\n",
        if ok { "PASS" } else { "FAIL" },
        id.commit(),
        id.version(),
        r.idx,
        r.accepted,
        a.near_distance,
        a.far_distance,
        save_free,
        reason,
        r.logs.join("\n"),
        a.marks.join("\n")
    );
    let csv = format!("{CSV}{}\n", a.rows.join("\n"));
    let written = create_new(&r.proof.join("e63-telemetry.csv"), csv.as_bytes()).is_ok()
        && create_new(
            &r.proof.join(if ok { "e63.ok" } else { "e63.fail" }),
            body.as_bytes(),
        )
        .is_ok();
    info!(
        "E63_NATIVE_AUDITION_RESULT status={} telemetry_rows={} stage={:?}",
        if ok && written { "PASS" } else { "FAIL" },
        a.rows.len(),
        a.stage
    );
    world.write_message(if ok && written {
        AppExit::Success
    } else {
        AppExit::error()
    });
}
