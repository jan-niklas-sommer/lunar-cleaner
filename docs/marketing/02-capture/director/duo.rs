//! E311 / E314. Input and observations for two independent V12 or V17/V19 clients.
//! Keep the real queued frame, dispatch, camera, contact tests and replication.
use crate::*;
use crate::global_session_controls::{SessionHud, SessionPhase};
use std::hash::{DefaultHasher, Hash, Hasher};
mod firesteel;

type Check<T> = Result<T, &'static str>;

/// Empty timing marks only. Both clients keep polling the game while waiting.
struct Slate {
    dir: PathBuf,
    role: &'static str,
    peer: &'static str,
    written: Option<u32>,
}

impl Slate {
    fn new(host: bool) -> Check<Self> {
        let dir = PathBuf::from(std::env::var_os("FILM_SYNC").ok_or("missing_sync_dir")?);
        if !dir.is_absolute() || !dir.is_dir() {
            return Err("invalid_sync_dir");
        }
        let (role, peer) = if host { ("host", "guest") } else { ("guest", "host") };
        let mut slate = Self { dir, role, peer, written: None };
        // A second use of this directory cannot consume a previous take.
        slate.mark(0)?;
        Ok(slate)
    }

    fn mark(&mut self, n: u32) -> Check<bool> {
        let mark = |who| self.dir.join(format!("duo-{who}-{n:03}.cue"));
        if self.written != Some(n) {
            std::fs::File::create_new(mark(self.role)).map_err(|_| "sync_not_fresh_or_unwritable")?;
            self.written = Some(n);
        }
        match std::fs::symlink_metadata(mark(self.peer)) {
            Ok(meta) if meta.is_file() && meta.len() == 0 => Ok(true),
            Ok(_) => Err("invalid_sync_mark"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err("sync_read"),
        }
    }
}

fn metres(a: DVec3, b: DVec3, radius: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius
}

/// Diagnostic fingerprints are comparable within this same executable.
/// Do not print a session ID, network address, invitation, or a full HUD.
fn fingerprint(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn ice_fingerprint(surface: &thaw::FrostSurface) -> Option<u64> {
    let mut h = DefaultHasher::new();
    (surface.radius_m().to_bits(), surface.face_resolution()).hash(&mut h);
    for r in surface.compact_clear_run_rows()? {
        (0u8, r.face as u8, r.start_morton, r.end_morton_exclusive).hash(&mut h);
    }
    for (k, bytes) in surface.compact_mixed_rows()? {
        (1u8, k.face as u8, k.x, k.y, bytes).hash(&mut h);
    }
    Some(h.finish())
}

#[derive(Clone, Copy)]
struct Read {
    hud: SessionHud,
    id: replica::WorldIdentity,
    here: DVec3,
    there: DVec3,
    eye: DVec3,
    other_foot: DVec3,
    heading: DVec3,
    pitch: f64,
    radius: f64,
    speed: f64,
    breath: bool,
    parka: bool,
    v12: bool,
}

impl Read {
    fn distance(self, q: DVec3) -> f64 { metres(self.here, q, self.radius) }

    fn partner_pitch(self) -> f64 {
        let aim = self.other_foot + self.there * 0.95 - self.eye;
        aim.dot(self.here).atan2(aim.cross(self.here).length())
    }

    fn score_ready(self) -> bool {
        if self.v12 && self.hud.role == SessionRole::Guest {
            // Direct V12 only replicates the paid surface and source frontier.
            self.hud.confirmed_area_m2.is_some() && self.hud.source_sequence.is_some()
                && self.hud.confirmed_pose_sequence.is_some()
        } else {
            self.hud.confirmed_balance.is_some()
        }
    }

    fn report(self, world: &World, role: &str, clock: u64, cue: &str) -> Check<()> {
        let ice = world.resource::<NativeSessionPlay>().bridge.surface().ok_or("missing_ice")?;
        let mask = ice_fingerprint(ice).ok_or("missing_compact_ice")?;
        let key = fingerprint((self.id.epoch, self.id.profile));
        let seq = self.hud.source_sequence.ok_or("missing_source")?;
        let area = self.hud.confirmed_area_m2.ok_or("missing_area")?;
        let absent = if self.v12 && self.hud.role == SessionRole::Guest { "host_only" } else { "pending" };
        let wallet = self.hud.confirmed_balance.map_or_else(|| absent.to_owned(), |v| format!("{v:.8}"));
        let bearing = tangent(self.there, self.here);
        let off = bearing.dot(self.heading.cross(self.here)).atan2(bearing.dot(self.heading));
        println!(
            "DUO CHECK role={role} clock={clock} cue={cue} world={key:016x} seq={seq} mask={mask:016x} area_m2={area:.10} wallet={wallet} gap_m={:.3} parka={} bearing_deg={:.2} pitch_deg={:.2} dir={:.8},{:.8},{:.8} peer={:.8},{:.8},{:.8}",
            self.distance(self.there), self.parka, off.to_degrees(), self.pitch.to_degrees(),
            self.here.x, self.here.y, self.here.z, self.there.x, self.there.y, self.there.z
        );
        Ok(())
    }
}

fn read(world: &mut World, host: bool) -> Check<Option<Read>> {
    let camera = world.query_filtered::<&Camera, With<GlobalCamera>>()
        .single(world).is_ok_and(|c| c.is_active);
    let Some(p) = world.get_resource::<NativeSessionPlay>() else { return Ok(None) };
    if p.fatal_visual || p.bridge.fault().is_some() || p.controls.fault().is_some() {
        return Err("native_fault");
    }
    if p.bridge.role() != (if host { SessionRole::Host } else { SessionRole::Guest })
        || p.bridge.local_split_selected() || p.bridge.economy().is_some_and(|e| e.sandbox())
    {
        return Err("wrong_role");
    }
    if !camera || p.bridge.hd_network_quarantined() || !p.history_ready || !p.snow_ready
        || p.shop || p.queued.as_ref().is_none_or(|(f, _)| f.simulation_paused || f.local.shop_open || f.local.shop.is_some())
        || world.get_resource::<cozy_menu::FieldState>().is_none_or(|s| !s.is_hidden())
        || world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m| m.blocks_input())
    {
        return Ok(None);
    }
    let v12 = p.bridge.compact_network_selected() && p.bridge.compact_tool_only_profile().is_some();
    if !v12 && p.bridge.hd_combined_network_terms().is_none() {
        return Err("wrong_profile");
    }
    let hud = p.controls.hud(&p.bridge).map_err(|_| "hud")?;
    if !matches!(hud.phase, SessionPhase::HostConnected | SessionPhase::GuestReady)
        || hud.guest_session.is_none() || hud.source_sequence.is_none()
        || hud.confirmed_area_m2.is_none() || p.bridge.surface().is_none()
    {
        return Ok(None);
    }
    let (Some(me), Some(peer)) = (hud.confirmed_local_pose, hud.confirmed_remote_pose) else { return Ok(None) };
    if me.crouched || peer.crouched { return Err("crouch"); }
    let here = DVec3::from_array(me.foot_body).normalize();
    let other_foot = DVec3::from_array(peer.foot_body);
    let there = other_foot.normalize();
    let heading = tangent(DVec3::from_array(me.heading), here);
    let pitch = DVec3::from_array(me.camera_forward).dot(here).clamp(-1., 1.).asin();
    let breath = if host {
        p.bridge.economy().is_some_and(|e| e.selected().id == "atem")
    } else if v12 {
        // Presentation readiness only. A Host receipt must prove each paid action.
        p.controls.guest_idle_tool(&p.bridge).is_some_and(|t| t.id == "atem")
    } else {
        p.controls.guest_equipped_tool(&p.bridge).is_some_and(|(_, t, _)| t.id == "atem")
    };
    let parka = native_visuals::remote_player::foot_body(world).flatten()
        .is_some_and(|root| world.get::<Visibility>(root) == Some(&Visibility::Inherited));
    Ok(Some(Read {
        hud, id: p.bridge.network_world().ok_or("world")?, here, there, heading, pitch,
        eye: DVec3::from_array(me.camera_origin), other_foot, breath, parka, v12,
        radius: world.resource::<WorldView>().terrain.radius_m(),
        speed: p.bridge.runtime().settings().walk_speed_m_s,
    }))
}

/// Only directions. Every point must still be reached on foot by the game.
#[derive(Clone, Copy)]
struct Walk {
    bank: DVec3,
    trail: DVec3,
    step: DVec3,
    end: DVec3,
}

#[derive(Clone, Copy)]
struct Blocking {
    door: DVec3,
    paths: [Walk; 2],
    travel: f64,
    model: &'static str,
    slot: u8,
}

fn open_segment(view: &WorldView, a: DVec3, b: DVec3) -> bool {
    let n = (metres(a, b, view.terrain.radius_m()) / 0.24).ceil().max(1.) as usize;
    (0..=n).all(|i| {
        let q = a.lerp(b, i as f64 / n as f64).normalize();
        view.support.walkable_ground(&view.terrain, q).is_some()
    })
}

fn choose(view: &WorldView, shot: Read, host: bool) -> Option<Blocking> {
    // Both clients use the same confirmed, stationary pair in Host/Guest order.
    let start = if host { [shot.here, shot.there] } else { [shot.there, shot.here] };
    choose_from(view, shot, start)
}

fn choose_from(view: &WorldView, shot: Read, start: [DVec3; 2]) -> Option<Blocking> {
    let home = view.layout.villages().iter().find(|v| v.is_homebase)?;
    let mut best: Option<(f64, Blocking)> = None;
    for b in view.support.village(home.id)? {
        if !b.model.starts_with("villages/haeuser/") || b.route.len() < 4 { continue; }
        let door = b.route[b.route.len() - 3];
        let at = |x: f64, depth: f64| {
            (door * shot.radius + b.frame.right * x - b.frame.back * depth).normalize()
        };
        for side in [-1., 1.] {
            let paths = [0usize, 1].map(|i| {
                let lane = if i == 0 { side } else { -side };
                Walk {
                    bank: at(lane * 2.1, 4.8),
                    trail: at(lane * 1.62, 3.65),
                    step: at(lane * 1.14, 1.75),
                    end: if i == 0 { at(lane * 1.15, 4.55) } else { at(lane * 0.27, 1.28) },
                }
            });
            let [a, b_len] = [0usize, 1].map(|i| metres(start[i], paths[i].bank, shot.radius));
            let longest = a.max(b_len);
            let score = longest + (a - b_len).abs() * 0.22 + (4. - longest).max(0.) * 2.;
            if best.is_some_and(|(s, _)| score >= s) { continue; }
            // Avoid crossing the other actor's track on the way in.
            if (0..=20).any(|i| {
                let q = [0usize, 1].map(|j| start[j].lerp(paths[j].bank, i as f64 / 20.).normalize());
                metres(q[0], q[1], shot.radius) < 1.14
            }) { continue; }
            if paths.iter().enumerate().any(|(i, w)| {
                [start[i], w.bank, w.trail, w.step, w.end].windows(2)
                    .any(|s| !open_segment(view, s[0], s[1]))
            }) { continue; }
            best = Some((score, Blocking {
                door, paths, model: b.model, slot: b.id.slot,
                travel: (longest / (shot.speed * 0.68) + 1.5).max(3.5),
            }));
        }
    }
    best.map(|(_, p)| p)
}

const CUES: [&str; 8] = [
    "preroll", "first_breath", "lift", "two_paths", "two_patches", "meet", "pull_back", "doorway",
];

/// V12 binds both real bodies to the same spawn. Plan two marks from the
/// common road, then actually sidestep to them before rolling either camera.
fn v12_marks(view: &WorldView, s: Read, host: bool) -> Option<(DVec3, Blocking)> {
    let home = view.layout.villages().iter().find(|v| v.is_homebase)?;
    let center = (s.here + s.there).try_normalize()?;
    let road = tangent(home.direction, center);
    let across = road.cross(center);
    for spread in [1.50, 1.15] {
        for angle in [0.0_f64, 0.65, -0.65, std::f64::consts::FRAC_PI_2] {
            let arm = (across * angle.cos() + road * angle.sin()) * spread;
            let marks = [(center * s.radius - arm).normalize(), (center * s.radius + arm).normalize()];
            if !marks.iter().all(|&q| open_segment(view, center, q)) { continue; }
            if let Some(plan) = choose_from(view, s, marks) {
                return Some((marks[if host { 0 } else { 1 }], plan));
            }
        }
    }
    None
}

#[derive(Default)]
struct CompactTake {
    opening: Option<(DVec3, Blocking)>,
    moving: bool,
    motion_s: f64,
    still_s: f64,
    yaw_rate: f64,
    pitch_rate: f64,
    watching_s: f64,
}

impl CompactTake {
    /// Smooth the mouse deltas, preserving the intended world-space stick
    /// direction. Nothing writes to the native camera or either body.
    fn ease(&mut self, input: &mut RuntimeInput, dt: f64) {
        let ease_axis = |rate: &mut f64, requested: f64| {
            let desired = (requested / dt).clamp(-1.55, 1.55);
            let limit = if desired.abs() < rate.abs() { 8.5 } else { 5.2 };
            *rate += (desired - *rate).clamp(-limit * dt, limit * dt);
            *rate * dt
        };
        let m = &mut input.movement;
        let yaw = ease_axis(&mut self.yaw_rate, m.yaw_rad);
        m.pitch_rad = ease_axis(&mut self.pitch_rate, m.pitch_rad);
        let (sin, cos) = (yaw - m.yaw_rad).sin_cos();
        (m.forward, m.right) = (m.forward * cos + m.right * sin, m.right * cos - m.forward * sin);
        m.yaw_rad = yaw;
    }

    fn sidestep(&mut self, s: Read, mark: DVec3, dt: f64) -> Check<RuntimeInput> {
        let left = s.distance(mark);
        let mut m = MovementInput::default();
        if left > 0.085 {
            self.still_s = 0.;
            self.motion_s += dt;
            if self.motion_s > 8. { return Err("compact_opening_blocked"); }
            let stride = tangent(mark, s.here);
            let axis = (left / 0.40).min(1.05).min(self.motion_s * 2.8) / s.speed;
            m.forward = stride.dot(s.heading) * axis;
            m.right = stride.dot(s.heading.cross(s.here)) * axis;
        } else {
            self.still_s += dt;
        }
        Ok(RuntimeInput { movement: m, controls_enabled: true, ..default() })
    }

    fn watch(&mut self, s: Read, host: bool, clock: u64, dt: f64, t: f64) {
        let window = if host { 5.5..7.5 } else { 0.75..2.3 };
        if window.contains(&t) && s.parka
            && tangent(s.there, s.here).dot(s.heading) > 0.978
            && (s.partner_pitch() - s.pitch).abs() < 0.16
        {
            if self.watching_s == 0. {
                println!("DUO WATCH role={} clock={clock} cue=two_patches", if host { "host" } else { "guest" });
            }
            self.watching_s += dt;
        }
    }
}

#[derive(Resource, Default)]
struct Director {
    slate: Option<Slate>,
    plan: Option<Blocking>,
    binding: Option<(replica::WorldIdentity, u64)>,
    cue: usize,
    elapsed: f64,
    wait: u64,
    start_area: f64,
    patch_area: f64,
    finished: bool,
    compact: CompactTake,
}

fn queue(world: &mut World, input: RuntimeInput) {
    let mut p = world.resource_mut::<NativeSessionPlay>();
    if let Some((frame, _)) = p.queued.as_mut() {
        // Sole gameplay write. Never replace dt, pause, bridge or world.
        frame.local = input;
    }
}

/// A small proportional controller for ordinary stick axes and mouse deltas.
/// The guest steers on confirmed poses, allowing for the native packet cadence.
fn controls(
    s: Read, dt: f64, host: bool, look: DVec3, pitch: f64,
    walk: Option<(DVec3, f64)>, hold: bool,
) -> RuntimeInput {
    let towards = tangent(look, s.here);
    let right = s.heading.cross(s.here);
    let angle = towards.dot(right).atan2(towards.dot(s.heading));
    let turn = |d: f64| {
        let rate = if host { 5.6 } else { 3.6 };
        if d.abs() < 0.004 { 0. } else { (d * rate).clamp(-1.75, 1.75) * dt }
    };
    let mut m = MovementInput { yaw_rad: turn(angle), pitch_rad: turn(pitch - s.pitch), ..default() };
    let gap = s.distance(s.there);
    if let Some((q, seconds)) = walk {
        let left = s.distance(q);
        let stride = tangent(q, s.here);
        let closing = stride.dot(tangent(s.there, s.here));
        if left > 0.085 && !(gap > 6.5 && closing < 0.2) && !(gap < 1.15 && closing > 0.25) {
            let speed = (left / seconds.max(0.42)).min(s.speed * 0.9);
            let forward = s.heading * m.yaw_rad.cos() + right * m.yaw_rad.sin();
            m.forward = stride.dot(forward) * speed / s.speed;
            m.right = stride.dot(forward.cross(s.here)) * speed / s.speed;
        }
    }
    RuntimeInput {
        movement: m,
        controls_enabled: true,
        heat_held: hold && s.breath && gap < 7.5 && s.pitch < -1.02,
        ..default()
    }
}

impl Director {
    fn wait_for(&mut self, role: &str, clock: u64, reason: &str) -> Check<()> {
        self.wait += 1;
        if self.wait == 1 || self.wait % 150 == 0 {
            println!("DUO WAIT role={role} clock={clock} cue={} reason={reason}", CUES[self.cue]);
        }
        if self.wait > 5400 { return Err("cue_timeout"); }
        Ok(())
    }

    fn advance(&mut self, world: &mut World, clock: u64, host: bool) -> Check<()> {
        if self.slate.is_none() { self.slate = Some(Slate::new(host)?); }
        let role = if host { "host" } else { "guest" };
        let Some(s) = read(world, host)? else {
            return self.wait_for(role, clock, "native_ready");
        };
        let dt = world.resource::<Time>().delta_secs_f64();
        if dt <= 0. { return Ok(()); }
        let bound = (s.id, s.hud.guest_session.ok_or("session")?);
        if *self.binding.get_or_insert(bound) != bound { return Err("binding_changed"); }
        if s.distance(s.there) > 8.5 { return Err("out_of_formation"); }
        let area = s.hud.confirmed_area_m2.ok_or("area")?;

        if self.plan.is_none() {
            let view = world.resource::<WorldView>();
            let plan = if s.v12 {
                if self.compact.opening.is_none() {
                    if s.distance(s.there) > 0.25 { return Err("unexpected_compact_spawn"); }
                    self.compact.opening = Some(v12_marks(view, s, host).ok_or("no_cabin_route")?);
                    println!("DUO PROFILE role={role} clock={clock} profile=V12 wallet=host_only");
                }
                let (mark, plan) = self.compact.opening.ok_or("missing_opening")?;
                // Both must finish planning before either leaves the shared spawn.
                if !self.compact.moving {
                    self.compact.moving = self.slate.as_mut().ok_or("slate")?.mark(9)?;
                    if !self.compact.moving {
                        queue(world, RuntimeInput { controls_enabled: true, ..default() });
                        return self.wait_for(role, clock, "compact_start");
                    }
                    self.wait = 0;
                }
                let move_input = self.compact.sidestep(s, mark, dt)?;
                if self.compact.still_s < 0.70 || s.distance(s.there) < 1.65
                    || !self.slate.as_mut().ok_or("slate")?.mark(10)?
                {
                    queue(world, move_input);
                    return self.wait_for(role, clock, "compact_sidestep");
                }
                self.wait = 0;
                plan
            } else {
                choose(view, s, host).ok_or("no_cabin_route")?
            };
            println!("DUO PLAN role={role} clock={clock} model={} slot={} travel_s={:.3}",
                plan.model, plan.slot, plan.travel);
            self.plan = Some(plan);
        }
        let plan = self.plan.ok_or("route")?;
        let path = plan.paths[if host { 0 } else { 1 }];
        let lengths = if s.v12 {
            [3.2, 3.6, 2.0, plan.travel, 7.7, 3.9, 3.5, 4.0]
        } else {
            [2.8, 3.0, 1.9, plan.travel, 7.0, 3.9, 3.5, 4.0]
        };
        let cue = self.cue;
        let over = self.elapsed - lengths[cue];
        let settled = match cue {
            0 => s.parka && s.breath && s.score_ready(),
            3 => s.distance(path.bank) < 0.38,
            4 => s.distance(path.trail) < 0.4,
            5 => s.distance(path.step) < 0.38,
            6 => s.distance(path.end) < 0.32,
            7 => s.parka && s.score_ready()
                && tangent(s.there, s.here).dot(s.heading) > 0.99
                && (s.partner_pitch() - s.pitch).abs() < 0.09,
            _ => true,
        };
        if over >= 0. && settled {
            // Timing rendezvous at shot boundaries. Waiting only queues rest.
            if self.slate.as_mut().ok_or("slate")?.mark((cue + 1) as u32)? {
                self.wait = 0;
                if cue == 0 {
                    self.start_area = area;
                    println!("DUO START role={role} clock={clock}");
                }
                if cue == 3 { self.patch_area = area; }
                if cue == 4 && s.v12 {
                    println!("DUO COVERAGE role={role} clock={clock} opposite_s={:.3}", self.compact.watching_s);
                    if self.compact.watching_s < 0.35 { return Err("no_opposite_view"); }
                }
                if cue == 7 {
                    s.report(world, role, clock, "final")?;
                    if area <= self.start_area || area <= self.patch_area {
                        return Err("no_confirmed_patch_progress");
                    }
                    println!("DUO END role={role} clock={clock} gained_m2={:.10} patches_m2={:.10}",
                        area - self.start_area, area - self.patch_area);
                    self.finished = true;
                    return Ok(());
                }
                self.cue += 1;
                self.elapsed = 0.;
                println!("DUO TAKE role={role} clock={clock} cue={}", CUES[self.cue]);
            } else {
                self.wait_for(role, clock, "partner_clock")?;
            }
        } else if over >= 0. {
            self.wait_for(role, clock, "marks")?;
            if over > 6. && cue != 0 { return Err("missed_mark"); }
        } else {
            self.wait = 0;
        }

        let i = self.cue;
        let t = self.elapsed;
        let left = lengths[i] - t;
        let partner = (s.there, s.partner_pitch());
        let snow = (plan.door, -1.20);
        let house = (plan.door, -0.035);
        let ((look, pitch), walk, hold) = match i {
            // Begin on the Host's first pulse. The Guest watches, then joins.
            0 => (if host { snow } else { partner }, None, false),
            1 => {
                let join = host || t >= if s.v12 { 0.85 } else { 0.45 };
                (if join { snow } else { partner }, None, join && left > 0.18)
            }
            2 => (house, None, false),
            3 if s.v12 && !host && left <= 1.8 => (partner, Some((path.bank, left - 0.65)), false),
            3 => (house, Some((path.bank, left - 0.65)), false),
            // Offset the looks so each player sees the other at work.
            4 if s.v12 => {
                self.compact.watch(s, host, clock, dt, t);
                let (begin, finish) = if host { (0., 4.6) } else { (2.3, 7.55) };
                let work = (begin..finish).contains(&t);
                let walk = (t > begin + 0.95).then_some((path.trail, finish - t - 0.18));
                (if work { snow } else { partner }, walk, work)
            }
            4 => {
                let begin = if host { 0. } else { 1.8 };
                let finish = if host { 4.95 } else { 6.95 };
                let work = (begin..finish).contains(&t);
                let walk = (t > begin + 0.85).then_some((path.trail, finish - t - 0.15));
                (if work { snow } else { partner }, walk, work)
            }
            5 => (partner, Some((path.step, left - 0.65)), false),
            6 => (partner, Some((path.end, left - 0.75)), false),
            _ => (partner, None, false),
        };
        if t == 0. || clock % 30 == 0 {
            s.report(world, role, clock, CUES[i])?;
        }
        let mut input = controls(s, dt, host, look, pitch, walk, hold);
        if s.v12 { self.compact.ease(&mut input, dt); }
        queue(world, input);
        self.elapsed += dt;
        Ok(())
    }
}

pub(super) fn step(world: &mut World, clock: u64, mode: &str) {
    let host = match mode { "host" => true, "guest" => false, _ => return };
    if !world.contains_resource::<NativeSessionPlay>() { return; }
    if std::env::var("FILM_DUO_FIRESTEEL").as_deref() == Ok("1") {
        return firesteel::step(world, clock, host);
    }
    world.init_resource::<Director>();
    world.resource_scope(|world, mut d: Mut<Director>| {
        if !d.finished {
            if let Err(code) = d.advance(world, clock, host) {
                println!("DUO BLOCK role={mode} clock={clock} cue={} code={code}", CUES[d.cue]);
                d.finished = true;
            }
        }
        if d.finished {
            // Leave both live clients connected until the caller stops recording.
            let mut p = world.resource_mut::<NativeSessionPlay>();
            if let Some((frame, _)) = p.queued.as_mut()
                && !frame.simulation_paused && !frame.local.shop_open && frame.local.shop.is_none()
            {
                frame.local = RuntimeInput::default();
            }
        }
    });
}
