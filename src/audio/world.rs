//! E51 presentation from actual replicated motion and supply. No propulsion,
//! heat, movement, ownership or transport state is modified here.
use super::{
    events::{AudioEvent, AudioEvents, AudioSet},
    mixer::{AudioRequests, Bus},
    virtualization::Importance,
};
use crate::{
    automation::{
        drivers::Helpers,
        robots::{Robot, Robots},
    },
    fx::machines::MachineSupply,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        GameState, LocalPlayer, PlayerState, Players, Role, RoundSetup, SnapshotEpoch, types::*,
    },
    vehicles::fleet::{Driver, Fleet, Vehicle, VehicleKind},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

// Presentation envelopes only: the authoritative locomotion owns step
// distances, the robot owns route speed, and the supplying systems own flow.
// A few mm reject floating radial settle noise, a short hold spans confirmed
// motion samples, and the guest lease prevents indefinite stale transfer hum.
const ROBOT_MOVE_EPS_M: f64 = 0.005;
const ROBOT_MOTION_HOLD_S: f64 = 0.24;
const GUEST_VOLUME_LEASE_S: f64 = 0.75;

#[derive(Clone, Copy)]
struct Counters {
    step: u32,
    jump: u32,
    land: u32,
}
impl From<&MotionState> for Counters {
    fn from(m: &MotionState) -> Self {
        Self {
            step: m.step_seq,
            jump: m.jump_seq,
            land: m.land_seq,
        }
    }
}
/// Wire counters wrap. A backwards/repeated frame is not a new event; keep
/// the prior confirmed cursor so a repeated newer frame cannot replay it.
fn advance_counter(old: &mut u32, new: u32) -> bool {
    let delta = new.wrapping_sub(*old);
    if delta != 0 && delta < 0x8000_0000 {
        *old = new;
        true
    } else {
        false
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Contact {
    Step(u32),
    Jump,
    Land(f64),
}
struct ContactCursor {
    counters: Counters,
    walking: bool,
}
impl ContactCursor {
    fn baseline(p: &PlayerState, allowed: bool) -> Self {
        Self {
            counters: (&p.motion).into(),
            walking: allowed && p.vehicle.is_none(),
        }
    }
    fn observe(&mut self, p: &PlayerState, allowed: bool) -> Option<Contact> {
        let walking = allowed && p.vehicle.is_none();
        let new = Counters::from(&p.motion);
        if !walking || !self.walking {
            // Sitting, entering/exiting, camera/connection boundaries are
            // baselines, not fresh landings or replayable walk impulses.
            self.counters = new;
            self.walking = walking;
            return None;
        }
        let step = advance_counter(&mut self.counters.step, new.step);
        let jump = advance_counter(&mut self.counters.jump, new.jump);
        let land = advance_counter(&mut self.counters.land, new.land);
        // Landing is a genuine confirmed impact, not grounded=true alone.
        // If a coalesced packet also contains a buffered subsequent takeoff,
        // use one impact rather than replaying a burst of historical sounds.
        if land
            && (p.motion.grounded || jump)
            && p.motion.land_speed_m_s.is_finite()
            && p.motion.land_speed_m_s >= 0.
        {
            Some(Contact::Land(p.motion.land_speed_m_s))
        } else if jump && !p.motion.grounded {
            Some(Contact::Jump)
        } else if step && p.motion.grounded {
            Some(Contact::Step(new.step))
        } else {
            None
        }
    }
}

/// Grounded movement for an actual assigned robot is inferred from its
/// confirmed tangential pose, not from assignment/desired speed. Radial
/// support-only settling has no driving sound. No prediction of route work.
struct RobotTrail {
    goal: HexId,
    dir: DVec3,
    moving_until: f64,
}
impl RobotTrail {
    fn new(goal: HexId, dir: DVec3, now: f64) -> Self {
        Self {
            goal,
            dir,
            moving_until: now,
        }
    }
    fn observe(&mut self, goal: HexId, dir: DVec3, radius: f64, now: f64) -> bool {
        if self.goal != goal || !now.is_finite() || !radius.is_finite() || radius <= 0. {
            *self = Self::new(goal, dir, now);
            return false;
        }
        // Chord length on the unit sphere is exact and well-conditioned for
        // small motion. Keeping the last meaningful anchor accumulates tiny
        // genuine sub-frame steps; a purely radial change remains zero.
        if self.dir.distance(dir) * radius >= ROBOT_MOVE_EPS_M {
            self.dir = dir;
            self.moving_until = now + ROBOT_MOTION_HOLD_S;
        }
        now < self.moving_until
    }
}
#[derive(Clone, Debug)]
struct LoopCue {
    key: String,
    file: &'static str,
    bus: Bus,
    pos: DVec3,
    gain: f32,
    rate: f32,
    importance: Importance,
}
impl LoopCue {
    fn new(
        key: String,
        file: &'static str,
        bus: Bus,
        pos: DVec3,
        gain: f32,
        rate: f32,
        importance: Importance,
    ) -> Self {
        Self {
            key,
            file,
            bus,
            pos,
            gain,
            rate,
            importance,
        }
    }
    fn emit(&self, req: &mut AudioRequests) {
        // Keep the existing single mixer: real absolute source position,
        // virtual clock, the established bus distance horizon and ranking.
        req.virtual_loop(
            self.key.clone(),
            path(self.file),
            self.bus,
            Some(self.pos),
            self.gain,
            self.rate,
            self.importance,
            false,
            None,
        );
    }
}
#[derive(Resource, Default)]
struct WorldAudio {
    epoch: Option<u64>,
    player: BTreeMap<PlayerId, ContactCursor>,
    robots: BTreeMap<RobotId, RobotTrail>,
    active: BTreeSet<String>,
    guest_tick: Option<u64>,
    guest_tick_seen: f64,
}
/// Same actual lifecycle as the session: only solo Pause stops simulation;
/// the host may be in an ordinary menu while the partner is still playing.
/// A disconnected/staging guest retains a display snapshot but not a live
/// world-audio source. This helper may gate other already-owned collectors.
pub(super) fn confirmed_world_active(
    role: Role,
    mode: Option<InputMode>,
    status: Option<&NetStatus>,
) -> bool {
    match role {
        Role::Solo => mode != Some(InputMode::Menu),
        Role::Host => true,
        Role::Guest => matches!(status, Some(NetStatus::Connected)),
    }
}
impl WorldAudio {
    fn stop_loops(&mut self, req: &mut AudioRequests) {
        for key in std::mem::take(&mut self.active) {
            req.stop(key);
        }
        self.robots.clear();
    }
    fn stop_sources(&mut self, req: &mut AudioRequests) {
        self.stop_loops(req);
        self.player.clear();
    }
    fn reset(&mut self, req: &mut AudioRequests, epoch: Option<u64>) {
        self.stop_sources(req);
        self.epoch = epoch;
        self.guest_tick = None;
        self.guest_tick_seen = 0.;
    }
    fn guest_volume_fresh(&mut self, role: Role, tick: Option<u64>, now: f64) -> bool {
        if role != Role::Guest {
            return true;
        }
        let Some(tick) = tick else {
            return true;
        }; // unchanged legacy area path
        if !now.is_finite() {
            return false;
        }
        if self.guest_tick.is_some_and(|old| tick < old) {
            return false;
        }
        if self.guest_tick != Some(tick) {
            self.guest_tick = Some(tick);
            self.guest_tick_seen = now;
        }
        now - self.guest_tick_seen <= GUEST_VOLUME_LEASE_S
    }
    fn contact(&mut self, p: &PlayerState, allowed: bool) -> Option<Contact> {
        if !p.connected {
            self.player.remove(&p.id);
            return None;
        }
        let allowed = allowed && valid_pos(p.pose.pos);
        let cursor = self
            .player
            .entry(p.id)
            .or_insert_with(|| ContactCursor::baseline(p, allowed));
        cursor.observe(p, allowed)
    }
    fn robot_motion(&mut self, r: &Robot, radius: f64, now: f64) -> bool {
        let Some(goal) = r.hex else {
            self.robots.remove(&r.id);
            return false;
        };
        let Some(dir) = r.pos.try_normalize() else {
            self.robots.remove(&r.id);
            return false;
        };
        if !valid_pos(r.pos) {
            self.robots.remove(&r.id);
            return false;
        }
        self.robots
            .entry(r.id)
            .or_insert_with(|| RobotTrail::new(goal, dir, now))
            .observe(goal, dir, radius, now)
    }
    fn plan_loops(
        &mut self,
        players: &Players,
        local: PlayerId,
        robots: &Robots,
        fleet: &Fleet,
        helpers: Option<&Helpers>,
        supply: Option<&MachineSupply>,
        radius: f64,
        now: f64,
    ) -> Vec<LoopCue> {
        let own = players
            .get(local)
            .filter(|p| p.connected)
            .and_then(|p| p.vehicle);
        let partner = players
            .0
            .iter()
            .filter(|p| p.id != local && p.connected)
            .filter_map(|p| p.vehicle)
            .collect::<BTreeSet<_>>();
        let importance = |id| {
            if own == Some(id) {
                Importance::Own
            } else if partner.contains(&id) {
                Importance::Partner
            } else {
                Importance::Ordinary
            }
        };
        let mut out = Vec::new();
        for (&id, r) in &robots.all {
            if id != r.id {
                continue;
            }
            let moving = self.robot_motion(r, radius, now);
            if r.hex.is_none() || !valid_pos(r.pos) {
                continue;
            }
            // Recalled or assigned-but-stuck bots do not endlessly motor.
            // working is the confirmed actual accepted support/work flag.
            if moving || r.working {
                let clip = match r.key.as_str() {
                    "grosser_roboter" => "robot_large",
                    "kleiner_roboter" => "robot_small",
                    _ => continue,
                };
                out.push(LoopCue::new(
                    format!("robot/{}", id.0),
                    clip,
                    Bus::Machines,
                    r.pos,
                    0.47,
                    1.,
                    Importance::Ordinary,
                ));
                if r.working {
                    out.push(LoopCue::new(
                        format!("robot_work/{}", id.0),
                        "burner",
                        Bus::Tools,
                        r.pos,
                        0.45,
                        0.96,
                        Importance::Ordinary,
                    ));
                }
            }
        }
        self.robots.retain(|id, _| {
            robots
                .all
                .get(id)
                .is_some_and(|r| r.id == *id && r.hex.is_some() && valid_pos(r.pos))
        });
        for (&id, v) in &fleet.all {
            if id != v.id || !valid_pos(v.pos) {
                continue;
            }
            if v.kind.is_worker() && v.working && confirmed_worker(v, players, helpers) {
                // Actual absolute machine as spatial source: no remote/local
                // centre-of-head fallback from an invalid anchor.
                let clip = if v.kind == VehicleKind::Raumschiff {
                    "plasmabeam"
                } else {
                    "burner"
                };
                out.push(LoopCue::new(
                    format!("work/{}", id.0),
                    clip,
                    Bus::Tools,
                    v.pos,
                    0.69,
                    1.,
                    importance(id),
                ));
            }
            // Automatic refuelling of a safely parked unoccupied machine is
            // real supply too. It must not be gated on seat or desired input.
            if supply
                .and_then(|s| s.transferred.get(&id))
                .is_some_and(|amount| amount.is_finite() && *amount > 0.)
            {
                let clip = match v.kind {
                    VehicleKind::Raumschiff => "charge",
                    VehicleKind::Unimog | VehicleKind::Hovercraft => "gas",
                    _ => continue,
                };
                out.push(LoopCue::new(
                    format!("supply/{}", id.0),
                    clip,
                    Bus::Ambience,
                    v.pos,
                    0.58,
                    1.,
                    importance(id),
                ));
            }
        }
        out
    }
    fn publish(&mut self, cues: Vec<LoopCue>, req: &mut AudioRequests) {
        let mut live = BTreeSet::new();
        for cue in cues {
            if live.insert(cue.key.clone()) {
                cue.emit(req);
            }
        }
        for key in self.active.difference(&live) {
            req.stop(key.clone());
        }
        self.active = live;
    }
}
fn valid_pos(pos: DVec3) -> bool {
    pos.is_finite() && pos.length_squared().is_finite() && pos.length_squared() > 0.
}
fn confirmed_worker(v: &Vehicle, players: &Players, helpers: Option<&Helpers>) -> bool {
    match v.driver {
        Some(Driver::Player(id)) => players
            .get(id)
            .is_some_and(|p| p.connected && p.vehicle == Some(v.id)),
        Some(Driver::Helper) => helpers.is_some_and(|h| h.assigned.contains_key(&v.id)),
        None => false,
    }
}
fn path(key: &str) -> String {
    format!("audio/world/{key}.wav")
}
fn step_path(
    ice: &IceWorld,
    grid: &PlanetGrid,
    home: Option<&HomeBase>,
    position: DVec3,
) -> String {
    super::ice_layers::support_step(ice, grid, home, position).unwrap_or_else(|| {
        path(if ice.is_ice(grid, position.normalize_or(DVec3::Y)) {
            "step_ice"
        } else {
            "step_ground"
        })
    })
}
fn landing_mix(speed: f64) -> (f32, f32) {
    (
        (0.25 + speed.abs() as f32 * 0.08).clamp(0.25, 0.95),
        1.01 - (speed.abs() as f32 * 0.013).min(0.15),
    )
}
fn contact_sound(
    req: &mut AudioRequests,
    p: &PlayerState,
    local: PlayerId,
    contact: Contact,
    ice: &IceWorld,
    grid: &PlanetGrid,
    home: Option<&HomeBase>,
) {
    let pos = (p.id != local).then_some(p.pose.pos);
    let (clip, gain, rate) = match contact {
        Contact::Step(seq) => (
            step_path(ice, grid, home, p.pose.pos),
            0.68,
            0.94 + (seq.wrapping_mul(7) % 11) as f32 * 0.012,
        ),
        Contact::Jump => (path("jump"), 0.55, 1.),
        Contact::Land(speed) => {
            let (g, r) = landing_mix(speed);
            (path("land"), g, r)
        }
    };
    req.one_shot(clip, Bus::Ambience, pos, gain, rate);
}
fn clear_local_motion_hints(events: &mut AudioEvents) {
    // The authoritative motion counters own these sounds. No actual producer
    // currently submits Step/Jump/Land hints; do not allow a second local or
    // stale unconfirmed signal to double a real footstep. Retain UI signals.
    events.0.retain(|e| matches!(e, AudioEvent::Ui(_)));
}
fn collect(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    home: Option<Res<HomeBase>>,
    epoch: Option<Res<SnapshotEpoch>>,
    robots: Res<Robots>,
    fleet: Res<Fleet>,
    helpers: Option<Res<Helpers>>,
    supply: Option<Res<MachineSupply>>,
    context: (
        Res<Time<Real>>,
        Res<Role>,
        Option<Res<InputMode>>,
        Option<Res<NetStatus>>,
        Option<Res<CameraMode>>,
    ),
    mut state: ResMut<WorldAudio>,
    mut events: ResMut<AudioEvents>,
    mut req: ResMut<AudioRequests>,
) {
    let (time, role, mode, net, camera) = context;
    let now = time.elapsed_secs_f64();
    let e = epoch.as_ref().map_or(0, |e| e.0);
    if state.epoch != Some(e) {
        state.reset(&mut req, Some(e));
    }
    clear_local_motion_hints(&mut events);
    if !confirmed_world_active(*role, mode.as_deref().copied(), net.as_deref()) {
        state.reset(&mut req, Some(e));
        return;
    }
    if !state.guest_volume_fresh(*role, ice.volume().map(|v| v.simulation_tick), now) {
        // A quiet host may legitimately skip deltas. Preserve the last
        // confirmed player counter so its next real motion event is not
        // swallowed after idle; stop stale continuous sources only. Do not
        // reset the tick and let the same stale snapshot renew its own lease.
        state.stop_loops(&mut req);
        return;
    }
    for p in &players.0 {
        let allowed = p.id != local.0 || !camera.as_deref().is_some_and(|c| *c == CameraMode::Fly);
        if let Some(cue) = state.contact(p, allowed) {
            contact_sound(&mut req, p, local.0, cue, &ice, &grid, home.as_deref());
        }
    }
    state
        .player
        .retain(|id, _| players.get(*id).is_some_and(|p| p.connected));
    let cues = state.plan_loops(
        &players,
        local.0,
        &robots,
        &fleet,
        helpers.as_deref(),
        supply.as_deref(),
        grid.radius(),
        now,
    );
    state.publish(cues, &mut req);
    // Continuous environmental wind already belongs exclusively to E180
    // StudioAmbience; E87 handles actual speed-dependent airflow. The
    // propulsion/engine system E63–68 retains its own real driver/RPM path.
}
fn reset_round(
    mut state: ResMut<WorldAudio>,
    mut req: ResMut<AudioRequests>,
    mut events: ResMut<AudioEvents>,
) {
    state.reset(&mut req, None);
    clear_local_motion_hints(&mut events);
}
pub struct WorldAudioPlugin;
impl Plugin for WorldAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldAudio>()
            .add_systems(RoundSetup, reset_round)
            .add_systems(OnExit(GameState::Playing), reset_round)
            .add_systems(
                Update,
                collect
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::Balancing, player::jump};
    fn people() -> Players {
        let mut p = Players::default();
        for (id, pos) in [
            (PlayerId::HOST, DVec3::Y * 1000.),
            (PlayerId::GUEST, DVec3::Z * 1000.),
        ] {
            p.join(
                id,
                PlayerPose {
                    pos,
                    look: DVec3::X,
                },
            );
        }
        p
    }
    fn vehicle(
        id: u32,
        kind: VehicleKind,
        pos: DVec3,
        driver: Option<Driver>,
        working: bool,
    ) -> Vehicle {
        Vehicle {
            id: VehicleId(id),
            kind,
            pos,
            last_pos: pos,
            forward: DVec3::X,
            speed: 0.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver,
            intent: DriveIntent::default(),
            energy: 20.,
            working,
            flying: false,
        }
    }
    fn cue<'a>(cues: &'a [LoopCue], key: &str) -> Option<&'a LoopCue> {
        cues.iter().find(|c| c.key == key)
    }

    #[test]
    fn e51_actual_jump_integrator_contact_counter_is_once_and_impact_scaled() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let mut p = people();
        let player = p.get_mut(PlayerId::HOST).unwrap();
        // Joining while counters are nonzero is not a new event.
        player.motion.land_seq = 41;
        player.motion.step_seq = 17;
        player.motion.land_speed_m_s = 12.;
        let mut state = WorldAudio::default();
        assert_eq!(state.contact(player, true), None);
        let mut h = 0.;
        let mut buffer = values.bewegung.sprung_puffer_s;
        let mut jumps = 0;
        let mut lands = 0;
        let mut impact = 0.;
        for _ in 0..180 {
            h = jump::step(
                h,
                &mut player.motion,
                &mut buffer,
                1. / 60.,
                &values.bewegung,
            );
            player.pose.pos = DVec3::Y * (1000. + h);
            match state.contact(player, true) {
                Some(Contact::Jump) => jumps += 1,
                Some(Contact::Land(v)) => {
                    lands += 1;
                    impact = v;
                    assert_eq!(v, player.motion.land_speed_m_s);
                }
                Some(Contact::Step(_)) => panic!("jump generated a footstep"),
                None => {}
            }
            // Same replicated frame and stationary ground cannot repeat.
            assert_eq!(state.contact(player, true), None);
        }
        assert_eq!((jumps, lands), (1, 1));
        assert!(impact > 0.);
        assert_eq!(player.motion.land_seq, 42);
        let (quiet, high) = landing_mix(0.5);
        let (loud, low) = landing_mix(impact.max(5.));
        assert!(loud > quiet && low < high);
    }

    #[test]
    fn e51_steps_follow_only_new_authoritative_floor_distance_counter() {
        let mut p = people();
        let player = p.get_mut(PlayerId::HOST).unwrap();
        let mut state = WorldAudio::default();
        player.motion.step_seq = u32::MAX - 1;
        assert_eq!(state.contact(player, true), None);
        player.motion.step_seq = u32::MAX;
        assert_eq!(state.contact(player, true), Some(Contact::Step(u32::MAX)));
        player.motion.step_seq = 0;
        assert_eq!(state.contact(player, true), Some(Contact::Step(0)));
        // An older packet cannot move the cursor back or duplicate a step.
        player.motion.step_seq = u32::MAX;
        assert_eq!(state.contact(player, true), None);
        player.motion.step_seq = 0;
        assert_eq!(state.contact(player, true), None);
        player.motion.grounded = false;
        player.motion.step_seq = 1;
        assert_eq!(state.contact(player, true), None);
        player.motion.grounded = true;
        player.motion.land_seq = 1;
        player.motion.land_speed_m_s = 4.;
        player.motion.step_seq = 2;
        assert_eq!(state.contact(player, true), Some(Contact::Land(4.)));
        assert_eq!(state.contact(player, true), None);
        // Sitting, leaving a seat, dev free flight and real reconnect all
        // consume baseline without causing landing/step replay.
        player.vehicle = Some(VehicleId(5));
        player.motion.step_seq = 3;
        assert_eq!(state.contact(player, true), None);
        player.vehicle = None;
        player.motion.land_seq = 3;
        assert_eq!(state.contact(player, true), None);
        player.motion.step_seq = 4;
        assert_eq!(state.contact(player, false), None);
        player.motion.step_seq = 5;
        assert_eq!(state.contact(player, true), None);
        player.connected = false;
        assert_eq!(state.contact(player, true), None);
        player.connected = true;
        player.motion.land_seq = 8;
        assert_eq!(state.contact(player, true), None);
        player.motion.step_seq = 6;
        assert_eq!(state.contact(player, true), Some(Contact::Step(6)));
        let mut req = AudioRequests::default();
        state.reset(&mut req, Some(7));
        assert_eq!(state.contact(player, true), None);
    }

    #[test]
    fn e51_step_paths_use_actual_free_and_frozen_world_support() {
        let grid = PlanetGrid::new(4., 12.);
        let mut ice = IceWorld::new(&grid, 98.);
        let dir = grid.center(HexId(0));
        let pos = dir * grid.radius();
        assert_eq!(
            step_path(&ice, &grid, None, pos),
            "audio/world/step_ice.wav"
        );
        let deltas = ice.apply(
            &grid,
            &[SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.06,
                },
                max_area_m2: None,
                thermal: None,
            }],
        );
        assert!(!deltas.is_empty());
        assert!(!ice.is_ice(&grid, dir));
        assert_eq!(
            step_path(&ice, &grid, None, pos),
            "audio/world/step_ground.wav"
        );
        // The separate actual volume/deck test in ice_layers covers its
        // material-specific step_path delegation; no second terrain query.
    }

    #[test]
    fn e51_robot_motor_follows_actual_tangential_motion_and_worker_flags() {
        let p = people();
        let mut robots = Robots::default();
        let fleet = Fleet::default();
        let id = RobotId(77);
        robots.all.insert(
            id,
            Robot {
                id,
                key: "kleiner_roboter".into(),
                pos: DVec3::Y * 1000.,
                forward: DVec3::X,
                hex: Some(HexId(3)),
                working: false,
            },
        );
        let mut state = WorldAudio::default();
        assert!(
            state
                .plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.)
                .is_empty()
        );
        robots.all.get_mut(&id).unwrap().pos = DVec3::Y * 1001.; // radial resettle only
        assert!(
            state
                .plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.05)
                .is_empty()
        );
        let moved = DVec3::new(0.1, 1000., 0.).normalize() * 1001.;
        robots.all.get_mut(&id).unwrap().pos = moved;
        let cues = state.plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.1);
        assert_eq!(cue(&cues, "robot/77").unwrap().pos, moved);
        let mut req = AudioRequests::default();
        state.publish(cues, &mut req);
        assert_eq!(req.queued(), 1);
        assert_eq!(
            state
                .plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.2)
                .len(),
            1
        );
        let cues = state.plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.5);
        assert!(cues.is_empty());
        state.publish(cues, &mut req);
        assert_eq!(req.queued(), 2, "one explicit Stop on motor expiry");
        robots.all.get_mut(&id).unwrap().working = true;
        let cues = state.plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.6);
        assert_eq!(cues.len(), 2);
        assert_eq!(cue(&cues, "robot_work/77").unwrap().bus, Bus::Tools);
        robots.all.get_mut(&id).unwrap().hex = None; // recalled; even stale work flag cannot emit
        assert!(
            state
                .plan_loops(&p, PlayerId::HOST, &robots, &fleet, None, None, 1000., 0.7)
                .is_empty()
        );
        assert!(state.robots.is_empty());
    }

    #[test]
    fn e51_actual_confirmed_helper_and_supply_emit_at_real_location_and_stop() {
        let mut players = people();
        let robots = Robots::default();
        let mut fleet = Fleet::default();
        let mut helpers = Helpers::default();
        let near = VehicleId(1);
        let far = VehicleId(2);
        let charge = VehicleId(3);
        players.get_mut(PlayerId::GUEST).unwrap().vehicle = Some(near);
        let np = DVec3::new(0., 1000., 10.);
        let fp = DVec3::new(0., 1000., 250.);
        let cp = DVec3::new(5., 1000., 0.);
        fleet.all.insert(
            near,
            vehicle(
                1,
                VehicleKind::Unimog,
                np,
                Some(Driver::Player(PlayerId::GUEST)),
                true,
            ),
        );
        fleet.all.insert(
            far,
            vehicle(2, VehicleKind::Hovercraft, fp, Some(Driver::Helper), true),
        );
        fleet
            .all
            .insert(charge, vehicle(3, VehicleKind::Raumschiff, cp, None, false)); // real parked auto charge
        helpers.assigned.insert(far, HexId(1));
        let mut supply = MachineSupply::default();
        supply.transferred.insert(near, 0.2);
        supply.transferred.insert(charge, 0.03);
        let robots = robots;
        let mut state = WorldAudio::default();
        let first = state.plan_loops(
            &players,
            PlayerId::HOST,
            &robots,
            &fleet,
            Some(&helpers),
            Some(&supply),
            1000.,
            0.,
        );
        assert_eq!(first.len(), 4);
        assert_eq!(
            cue(&first, "work/1").unwrap().importance,
            Importance::Partner
        );
        assert_eq!(cue(&first, "work/2").unwrap().pos, fp);
        assert_eq!(cue(&first, "supply/1").unwrap().file, "gas");
        assert_eq!(cue(&first, "supply/3").unwrap().file, "charge");
        assert_eq!(cue(&first, "supply/3").unwrap().pos, cp);
        // Actual absolute positions feed existing distance-limited mixer;
        // no local/global fallback for a remote machine.
        let ear = DVec3::Y * 1000.;
        assert_eq!(
            super::super::virtualization::horizon(np.distance(ear), 70.),
            1.
        );
        assert_eq!(
            super::super::virtualization::horizon(fp.distance(ear), 70.),
            0.
        );
        let mut req = AudioRequests::default();
        state.publish(first, &mut req);
        assert_eq!(req.queued(), 4);
        players.get_mut(PlayerId::GUEST).unwrap().connected = false;
        helpers.assigned.clear(); // an actual recalled helper no longer owns work
        supply.transferred.clear();
        supply.transferred.insert(near, 0.);
        supply.transferred.insert(charge, f64::INFINITY);
        let cues = state.plan_loops(
            &players,
            PlayerId::HOST,
            &robots,
            &fleet,
            Some(&helpers),
            Some(&supply),
            1000.,
            0.2,
        );
        assert!(cues.is_empty());
        state.publish(cues, &mut req);
        assert!(state.active.is_empty());
        assert_eq!(
            req.queued(),
            8,
            "each actual ended source requested Stop exactly once"
        );
    }

    #[test]
    fn e51_actual_collect_system_retires_confirmed_world_requests_on_guest_loss() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        let mut players = people();
        let id = VehicleId(12);
        players.get_mut(PlayerId::HOST).unwrap().vehicle = Some(id);
        let mut fleet = Fleet::default();
        fleet.all.insert(
            id,
            vehicle(
                12,
                VehicleKind::Unimog,
                DVec3::Y * 4.,
                Some(Driver::Player(PlayerId::HOST)),
                true,
            ),
        );
        let mut supply = MachineSupply::default();
        supply.transferred.insert(id, 0.2);
        let grid = PlanetGrid::new(4., 12.);
        w.insert_resource(IceWorld::new(&grid, 98.));
        w.insert_resource(grid);
        w.insert_resource(players);
        w.insert_resource(LocalPlayer(PlayerId::GUEST));
        w.insert_resource(fleet);
        w.insert_resource(supply);
        w.init_resource::<Robots>();
        w.init_resource::<Helpers>();
        w.init_resource::<SnapshotEpoch>();
        w.init_resource::<Time<Real>>();
        w.insert_resource(Role::Guest);
        w.insert_resource(InputMode::Play);
        w.insert_resource(NetStatus::Connected);
        w.init_resource::<WorldAudio>();
        w.init_resource::<AudioEvents>();
        w.init_resource::<AudioRequests>();
        w.run_system_once(collect).unwrap();
        assert_eq!(w.resource::<AudioRequests>().queued(), 2);
        assert_eq!(w.resource::<WorldAudio>().active.len(), 2);
        // Actual guest-lost state keeps visual Fleet/supply snapshot frozen;
        // world audio must not keep either previous motor-work or gas loop.
        w.insert_resource(NetStatus::Lost("fixture".into()));
        w.insert_resource(InputMode::Menu);
        w.run_system_once(collect).unwrap();
        assert_eq!(w.resource::<AudioRequests>().queued(), 4);
        assert!(w.resource::<WorldAudio>().active.is_empty());
        w.run_system_once(collect).unwrap();
        assert_eq!(w.resource::<AudioRequests>().queued(), 4);
        assert!(w.resource::<Fleet>().all[&id].working);
        assert!(w.resource::<MachineSupply>().is_transferring(id));
    }

    #[test]
    fn e51_guest_old_world_stops_and_ui_hints_do_not_replay_contacts() {
        let mut state = WorldAudio::default();
        let mut req = AudioRequests::default();
        assert!(confirmed_world_active(
            Role::Host,
            Some(InputMode::Menu),
            None
        ));
        assert!(!confirmed_world_active(
            Role::Solo,
            Some(InputMode::Menu),
            None
        ));
        assert!(confirmed_world_active(
            Role::Solo,
            Some(InputMode::Shop),
            None
        ));
        assert!(!confirmed_world_active(
            Role::Guest,
            Some(InputMode::Play),
            Some(&NetStatus::Lost("fixture".into()))
        ));
        assert!(!confirmed_world_active(
            Role::Guest,
            Some(InputMode::Menu),
            Some(&NetStatus::Connecting)
        ));
        assert!(confirmed_world_active(
            Role::Guest,
            Some(InputMode::Menu),
            Some(&NetStatus::Connected)
        ));
        assert!(state.guest_volume_fresh(Role::Guest, Some(10), 0.));
        assert!(state.guest_volume_fresh(Role::Guest, Some(10), 0.5));
        assert!(!state.guest_volume_fresh(Role::Guest, Some(10), 0.8));
        let mut players = people();
        let player = players.get_mut(PlayerId::HOST).unwrap();
        assert_eq!(state.contact(player, true), None);
        state.stop_loops(&mut req);
        assert!(!state.guest_volume_fresh(Role::Guest, Some(10), 0.9));
        assert!(state.guest_volume_fresh(Role::Guest, Some(11), 1.0));
        player.motion.step_seq = 1;
        assert_eq!(
            state.contact(player, true),
            Some(Contact::Step(1)),
            "first real step after idle still audible"
        );
        assert!(!state.guest_volume_fresh(Role::Guest, Some(10), 1.1));
        let mut events = AudioEvents(vec![
            AudioEvent::Ui(super::super::events::UiSound::Back),
            AudioEvent::Jump {
                player: PlayerId::HOST,
                pos: DVec3::Y,
            },
        ]);
        clear_local_motion_hints(&mut events);
        assert!(matches!(&events.0[..], [AudioEvent::Ui(_)]));
    }
}
